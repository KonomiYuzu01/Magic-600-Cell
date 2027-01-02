using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The host's pictures, as the window asks for them (renderer/bridge/host/src/pictures.rs). Make and Bytes may run on any thread; each picture that
/// was made or given out is freed once.</summary>
internal interface IPictureCalls
{
    IntPtr Make(byte[] bytes);
    byte[] Bytes(IntPtr picture);
    void Free(IntPtr picture);
    /// <summary>The ticket, or why it was refused at once.</summary>
    (ulong Ticket, string? Why) Read(string request);
    (ulong Ticket, string? Why) Add(string request, IntPtr picture);
    (string? Answer, IntPtr Picture) Take();
}

/// <summary>
/// K2 P7.22: the pictures of the open notebooks. One that a cell names is asked for when it is first looked at, and decoded beside the window. New ones come
/// one after the other: the file is read beside the window, the host puts the cell into the notebook's text, and the page then does the same as a step of
/// its own way back. What was typed goes to the session before that, and while it cannot the answer waits.
/// </summary>
internal sealed class NotebookPictures(IPictureCalls host, NotebookField field, Func<byte[], object?> decode, Action<string, bool> say)
{
    public const long Most = 16L << 20;
    public const string Coming = "loading", Changed = "another picture has its name now", Unread = "it cannot be read", NoPicture = "it is no picture that this window can show";
    public static readonly string[] Ends = [".png", ".jpg", ".jpeg", ".webp", ".bmp"];

    private sealed record Key(string Opening, string Document, long Number, string Name, string Sha256);
    private sealed class Shown { public object? Picture; public string? Why = Coming; }
    private sealed class New(NotebookField.Sheet sheet, string name, Task<(IntPtr Picture, string? Why)> load, string? after)
    {
        public readonly NotebookField.Sheet Sheet = sheet;
        public readonly string Name = name;
        public readonly Task<(IntPtr Picture, string? Why)> Load = load;
        public string? After = after;
        public ulong Ticket;
    }

    private readonly Dictionary<Key, Shown> _shown = new();
    private readonly Dictionary<ulong, Key> _reads = new();
    private readonly List<(Key Key, Task<object?> Picture)> _decodes = new();
    private readonly List<New> _news = new();
    private bool _waits;

    /// <summary>A picture is there, or is known not to be.</summary>
    public event Action? Came;

    /// <summary>Why the session's texts are not whole yet, or null.</summary>
    public string? Waits => _news.Count == 0 ? null : $"{_news[0].Name} is on its way into {_news[0].Sheet.Name}";

    // ----- a picture of a cell -----

    public (object? Picture, string? Why) Look(NotebookField.Sheet sheet, PageCell cell)
    {
        var key = new Key(sheet.Of.Opening, sheet.Of.Id, sheet.Of.Number, cell.Name, cell.Sha256);
        if (_shown.TryGetValue(key, out var shown)) return (shown.Picture, shown.Why);
        _shown[key] = shown = new Shown();
        var (ticket, why) = host.Read(JsonSerializer.Serialize(new { opening = key.Opening, document = key.Document, number = key.Number, name = key.Name, sha256 = key.Sha256 }));
        if (why != null) shown.Why = ServiceAnswers.Plain(why); else (_reads[ticket], _waits) = (key, true);
        return (shown.Picture, shown.Why);
    }

    /// <summary>What was not there is looked for again: its file may be back.</summary>
    public void Again()
    {
        foreach (var key in _shown.Where(one => one.Value is { Picture: null } shown && shown.Why != Coming).Select(one => one.Key).ToArray()) _shown.Remove(key);
    }

    // ----- a new one -----

    /// <summary>These files come into the notebook, from this place on, in their order.</summary>
    public void Add(NotebookField.Sheet sheet, int at, IReadOnlyList<string> files)
    {
        string? after = at > 0 && sheet.Page.Cells.Count > 0 ? sheet.Page.Cells[Math.Min(at, sheet.Page.Cells.Count) - 1].Id : null;
        foreach (string file in files)
        {
            string name = Path.GetFileName(file);
            if (!Ends.Contains(Path.GetExtension(file), StringComparer.OrdinalIgnoreCase)) { say($"{name} is no picture that a notebook takes: {string.Join(", ", Ends)}.", true); continue; }
            _news.Add(new New(sheet, name, Task.Run(() => Load(file)), after));
        }
    }

    private (IntPtr, string?) Load(string file)
    {
        try
        {
            long size = new FileInfo(file).Length;
            if (size > Most) return (0, $"it has {(Math.Ceiling(size / 104857.6) / 10).ToString("0.0", System.Globalization.CultureInfo.InvariantCulture)} MiB, and a picture of a notebook has at most 16");
            return (host.Make(File.ReadAllBytes(file)), null);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.Security.SecurityException) { return (0, error is FileNotFoundException or DirectoryNotFoundException ? "its file is not there" : "its file cannot be read"); }
    }

    private void Asks()
    {
        while (_news.Count > 0 && _news[0] is { Ticket: 0, Load.IsCompleted: true } first)
        {
            var (picture, why) = first.Load.Result;
            if (why == null)
            {
                if (first.Sheet.Dropped) why = "the notebook was closed";
                // The cell it follows is the host's too: the page's text is there first.
                else if (first.Sheet.Stops || Typed(first.Sheet)) return;
                else
                {
                    var of = first.Sheet.Of;
                    (first.Ticket, why) = host.Add(JsonSerializer.Serialize(new { opening = of.Opening, document = of.Id, number = of.Number, name = first.Name, caption = "", after = first.After }), picture);
                }
                host.Free(picture);
            }
            if (why == null) { _waits = true; return; }
            Refused(first, why);
        }
    }

    private bool Typed(NotebookField.Sheet sheet) { field.Read(); return field.Waits(sheet); }

    private void Refused(New one, string why)
    {
        _news.Remove(one);
        say($"{one.Name} did not come into {one.Sheet.Name}: {ServiceAnswers.Plain(why)}.", true);
    }

    // ----- each frame -----

    public void Step()
    {
        Asks();
        for (int i = _decodes.Count - 1; i >= 0; i--)
        {
            if (!_decodes[i].Picture.IsCompleted) continue;
            var (key, task) = _decodes[i];
            _decodes.RemoveAt(i);
            Tell(key, task.IsCompletedSuccessfully ? task.Result : null, NoPicture);
        }
        while (_waits)
        {
            // The answer to an add changes the notebook's text in the call itself.
            if (_news.Count > 0 && _news[0] is { Ticket: not 0, Sheet: { Stops: false, Dropped: false } sheet } && Typed(sheet)) return;
            var (answer, picture) = host.Take();
            if (answer == null) { if (picture != 0) host.Free(picture); return; }
            using JsonDocument told = JsonDocument.Parse(answer);
            JsonElement root = told.RootElement;
            _waits = root.GetProperty("waits").GetBoolean();
            if (root.GetProperty("ticket").ValueKind == JsonValueKind.Null) { if (picture != 0) host.Free(picture); return; }
            ulong ticket = root.GetProperty("ticket").GetUInt64();
            string? why = root.GetProperty("code").ValueKind == JsonValueKind.Null ? null : root.GetProperty("message").GetString() ?? "the session refused it";
            if (_reads.Remove(ticket, out var key)) Read(key, root, why, picture);
            else if (picture != 0) host.Free(picture);
            if (_news.Count > 0 && _news[0].Ticket == ticket && _news[0] is var one)
            {
                if (why != null) Refused(one, why);
                else
                {
                    _news.RemoveAt(0);
                    JsonElement cell = root.GetProperty("cell");
                    string? made = field.Landed(one.Sheet, root.GetProperty("edited").GetRawText(), root.GetProperty("at").GetInt32(), cell.GetProperty("name").GetString()!, cell.GetProperty("sha256").GetString()!, cell.GetProperty("bytes").GetInt64());
                    // The next one of the same files follows it.
                    foreach (New next in _news.Where(next => next.Sheet == one.Sheet && next.After == one.After)) next.After = made ?? next.After;
                }
                Asks();
            }
        }
    }

    private void Read(Key key, JsonElement root, string? why, IntPtr picture)
    {
        if (picture == 0)
        {
            Tell(key, null, why ?? root.GetProperty("state").GetString() switch { "missing" => NotebookDesk.MissingPicture, "changed" => Changed, "whole" => NoPicture, _ => Unread });
            return;
        }
        _decodes.Add((key, Task.Run(() => { byte[] bytes; try { bytes = host.Bytes(picture); } finally { host.Free(picture); } return decode(bytes); })));
    }

    private void Tell(Key key, object? picture, string why)
    {
        if (_shown.TryGetValue(key, out var shown)) (shown.Picture, shown.Why) = (picture, picture == null ? why : null);
        Came?.Invoke();
    }

    /// <summary>The window ends: what was made here is freed, and nothing comes any more.</summary>
    public void Close()
    {
        foreach (New one in _news.Where(one => one.Ticket == 0)) one.Load.ContinueWith(load => { if (load.Result.Picture != 0) host.Free(load.Result.Picture); }, TaskContinuationOptions.OnlyOnRanToCompletion);
        _news.Clear(); _shown.Clear(); _reads.Clear(); _decodes.Clear();
        _waits = false;
    }
}
