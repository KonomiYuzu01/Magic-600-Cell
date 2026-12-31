using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>A version that was active in the solve: the open script that it came from by its id then, its exact text, the digests of the
/// text and of its closure, whose it was, the identity of the puzzle that it was checked for, and its commands. It is no authority: the text
/// goes the whole way of a check and an activation again (<see cref="ScriptsBack"/>).</summary>
internal sealed record ActiveScript(string Module, string? Script, string Text, string Digest, string Closure, string Author, string Identity, IReadOnlyList<string> Entries)
{
    /// <summary>What the host compares the new check with (m6h_restore_program). script: the open script that it is of now, or null.</summary>
    public string Kept(string? script) => JsonSerializer.Serialize(new { text = Digest, closure = Closure, author = Author, script });
}

/// <summary>Values of a command's controls under a name of the solver's.</summary>
internal sealed record InputSet(string Name, IReadOnlyList<long> Values);

/// <summary>
/// What the window keeps of the solver's scripts in the folder of the open solve, as it keeps the contact classes there
/// (<see cref="D02.SolveClasses"/>): which versions are active (the owner's pick Q9.9 a) and the named values of their controls (Q9.3 a). A
/// file that is not there, or that does not read, stops nothing. A damaged one is kept beside the new one, and one that cannot be read or has
/// a later form is left as it is.
/// </summary>
internal sealed class SolveScripts
{
    public const string Name = "scripts.json", Damaged = Name + ".damaged";
    private const string Format = "magic600-solve-scripts";
    private const int Version = 1;
    private readonly List<ActiveScript> _active = new();
    private readonly SortedDictionary<string, List<InputSet>> _sets = new(StringComparer.Ordinal);
    private string? _path;

    /// <summary>The active versions, in the order in which their rows came.</summary>
    public IReadOnlyList<ActiveScript> Active => _active;

    /// <summary>The row that has the editor's own key, or null: after a restart the key runs that one or none.</summary>
    public string? Key { get; private set; }

    /// <summary>The solve in this folder is open from now on, or none (null). The answer is what the window has to say, or null.</summary>
    public string? Open(string? folder)
    {
        Clear();
        _path = string.IsNullOrEmpty(folder) ? null : Path.Combine(folder, Name);
        if (_path == null)
        {
            return null;
        }
        try
        {
            if (File.Exists(_path))
            {
                Read(File.ReadAllText(_path));
            }
            return null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or NotSupportedException)
        {
            // What is in it is not lost by a file that takes its place.
            _path = null;
            return $"{Name} {(error is NotSupportedException ? "is of a later version" : "cannot be read")}: activate your scripts again";
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException or KeyNotFoundException or FormatException or ArgumentException)
        {
            Clear();
            return $"{Name} is damaged{(Aside() is { } kept ? $" and was kept as {kept}" : string.Empty)}: activate your scripts again";
        }
    }

    private void Clear()
    {
        _active.Clear();
        _sets.Clear();
        Key = null;
    }

    // Under a name that no other file has: what an earlier one holds may be the only copy of a script. The name, or null where it stays.
    private string? Aside()
    {
        var folder = Path.GetDirectoryName(_path)!;
        var name = Enumerable.Range(2, int.MaxValue - 2).Select(at => $"{Damaged}.{at}").Prepend(Damaged).First(one => !Path.Exists(Path.Combine(folder, one)));
        try
        {
            File.Move(_path!, Path.Combine(folder, name));
            return name;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _path = null;
            return null;
        }
    }

    private void Read(string text)
    {
        using var document = JsonDocument.Parse(text);
        var root = document.RootElement;
        if (root.GetProperty("format").GetString() != Format)
        {
            throw new FormatException("another format");
        }
        if (root.GetProperty("version").GetInt32() > Version)
        {
            throw new NotSupportedException("a later version");
        }
        static string Text(JsonElement one) => one.GetString() ?? throw new FormatException("a text is missing");
        static string Of(JsonElement one, string name) => Text(one.GetProperty(name));
        foreach (var one in root.GetProperty("active").EnumerateArray())
        {
            _active.Add(new ActiveScript(Of(one, "module"), one.GetProperty("script").GetString(), Of(one, "text"), Of(one, "digest"), Of(one, "closure"),
                Of(one, "author"), one.GetProperty("identity").GetRawText(), one.GetProperty("entries").EnumerateArray().Select(Text).ToArray()));
        }
        Key = root.GetProperty("key").GetString();
        foreach (var command in root.GetProperty("sets").EnumerateObject())
        {
            _sets[command.Name] = command.Value.EnumerateArray()
                .Select(one => new InputSet(Of(one, "name"), one.GetProperty("values").EnumerateArray().Select(value => value.GetInt64()).ToArray())).ToList();
        }
    }

    /// <summary>A version became active by the solver's own press. It has the place of the module's earlier one. key: the row that has the
    /// editor's own key now. The answer is why it is not kept, or null.</summary>
    public string? Activated(ActiveScript version, string? key)
    {
        Key = key;
        var at = _active.FindIndex(one => one.Module == version.Module);
        // Its earlier version is not active any more either. The others are kept as ever.
        if (!Reads(version.Identity))
        {
            _active.RemoveAll(one => one.Module == version.Module);
            return (_path == null ? null : Write()) ?? "the identity of its puzzle does not read";
        }
        if (at < 0)
        {
            _active.Add(version);
        }
        else
        {
            _active[at] = version;
        }
        // Without a folder there is no solve that could be opened again, or the opening has said why its file is left alone.
        return _path == null ? null : Write();
    }

    private static bool Reads(string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            return true;
        }
        catch (JsonException)
        {
            return false;
        }
    }

    /// <summary>The named values of a command, in the order in which they were kept.</summary>
    public IReadOnlyList<InputSet> Sets(ScriptControls command) =>
        _sets.TryGetValue(command.Asks, out var sets) ? sets.Where(set => set.Values.Count == command.Inputs.Count
            && set.Values.Zip(command.Inputs, (value, input) => input.Holds(value)).All(holds => holds)).ToArray() : Array.Empty<InputSet>();

    /// <summary>Keeps what the controls show under a name, in the place of the values that had it. Holds: whether they have it now. Why: why not, or why
    /// they do not have it after a restart, or null.</summary>
    public (bool Holds, string? Why) Keep(ScriptControls command, string name)
    {
        name = name.Trim();
        if (name.Length == 0)
        {
            return (false, "write a name for these values first");
        }
        if (command.Inputs.FirstOrDefault(input => input.Value == null) is { } open)
        {
            return (false, $"{open.Name} is not set yet");
        }
        var set = new InputSet(name, command.Values.Select(value => value!.Value).ToArray());
        var sets = _sets.TryGetValue(command.Asks, out var had) ? had : _sets[command.Asks] = new List<InputSet>();
        var at = sets.FindIndex(one => one.Name == name);
        if (at < 0)
        {
            sets.Add(set);
        }
        else
        {
            sets[at] = set;
        }
        return (true, Write());
    }

    /// <summary>The name has no values any more. Why it has them again after a restart, or null.</summary>
    public string? Remove(ScriptControls command, string name)
    {
        if (_sets.TryGetValue(command.Asks, out var sets) && sets.RemoveAll(one => one.Name == name) > 0 && sets.Count == 0)
        {
            _sets.Remove(command.Asks);
        }
        return _path == null ? null : Write();
    }

    private string? Write()
    {
        if (_path is not { } file)
        {
            return $"{Name} is not written here";
        }
        var root = new JsonObject
        {
            ["format"] = Format,
            ["version"] = Version,
            ["active"] = new JsonArray(_active.Select(one => (JsonNode)new JsonObject
            {
                ["module"] = one.Module, ["script"] = one.Script, ["text"] = one.Text, ["digest"] = one.Digest, ["closure"] = one.Closure, ["author"] = one.Author,
                ["identity"] = JsonNode.Parse(one.Identity), ["entries"] = new JsonArray(one.Entries.Select(entry => (JsonNode)entry).ToArray()),
            }).ToArray()),
            ["key"] = Key,
            ["sets"] = new JsonObject(_sets.Select(command => KeyValuePair.Create(command.Key, (JsonNode?)new JsonArray(command.Value.Select(set =>
                (JsonNode)new JsonObject { ["name"] = set.Name, ["values"] = new JsonArray(set.Values.Select(value => (JsonNode)value).ToArray()) }).ToArray())))),
        };
        try
        {
            WholeFile.Write(file, root.ToJsonString());
            return null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Safe.Report(error);
            return $"{Name} cannot be written";
        }
    }
}

/// <summary>What <see cref="ScriptsBack"/> asks of the host, on the frame's thread.</summary>
internal interface IScriptsBackHost
{
    /// <summary>Whose the text with this digest is by the host's own record, and the identity of the open puzzle, or null while the host does not
    /// say it.</summary>
    (string Author, string Lineage, string Identity)? Known(string digest);
    /// <summary>What stands in the place of the built-in modules now, for a text that imports some (<see cref="ScriptImports.Ask"/>), or empty.</summary>
    string Stands(string text);
    /// <summary>Whether a version of the module is active: the solver was faster.</summary>
    bool Active(string module);
    /// <summary>Makes the checked program the active version. Why not, or null.</summary>
    string? Restore(string program, ActiveScript kept);
}

/// <summary>How a kept version came back: Why is null where it is active again.</summary>
internal sealed record ScriptBack(ActiveScript Of, string? Why);

/// <summary>
/// Makes the versions active again that were active when the solve was closed (K2, the owner's pick Q9.9 a). Each text goes the whole way of a
/// check and an activation in a library handle of its own, on that one's thread, one after the other; the opening waits for none of it. What
/// must never happen: a text, a closure, a class or a puzzle other than the kept one becomes active; a script runs; a version that the solver
/// activated meanwhile is replaced; what belongs to one opening goes on in another. The rows, and the keys that customisations give them, come
/// only after a frame has shown that the scripts are active again (<see cref="Shown"/>).
/// </summary>
internal sealed class ScriptsBack
{
    private readonly TextChecks _checks;
    private readonly Queue<ActiveScript> _left = new();
    private readonly List<ScriptBack> _done = new();
    private (ActiveScript Of, TextAsk Ask)? _now;
    private ulong? _told;

    /// <param name="read">Checks one text and activates it in a library handle that nothing else uses: the program is in Checked, or why there is
    /// none in Refused. It runs on another thread.</param>
    public ScriptsBack(Func<TextAsk, TextFound> read) => _checks = new TextChecks(read);

    /// <summary>Another solve is open: what was on its way for the one before goes.</summary>
    public void Begin(IEnumerable<ActiveScript> kept)
    {
        (_now, _told) = (null, null);
        _left.Clear();
        _done.Clear();
        foreach (var one in kept)
        {
            _left.Enqueue(one);
        }
    }

    /// <summary>Once a frame. The answer has every kept version once, when the last of them is through, and is null otherwise.</summary>
    public IReadOnlyList<ScriptBack>? Step(IScriptsBackHost host)
    {
        if (_now is { } now)
        {
            if (_checks.Take(now.Ask).LastOrDefault() is not { } found)
            {
                return null;
            }
            _now = null;
            if (!host.Active(now.Of.Module))
            {
                _done.Add(new ScriptBack(now.Of, Through(host, now.Of, found)));
            }
        }
        while (_now == null && _left.TryPeek(out var next))
        {
            if (host.Active(next.Module))
            {
                _left.Dequeue();
                continue;
            }
            if (host.Known(next.Digest) is not { } known)
            {
                return null;
            }
            _left.Dequeue();
            if (Other(next, known) is { } why)
            {
                _done.Add(new ScriptBack(next, why));
                continue;
            }
            var ask = new TextAsk(next.Text, next.Digest, known.Author, known.Lineage, Candidate: true, Modules: ScriptImports.With(known.Identity, host.Stands(next.Text)));
            _now = (next, ask);
            _checks.Ask(ask);
        }
        if (_now != null || _done.Count == 0)
        {
            return null;
        }
        var done = _done.ToArray();
        _done.Clear();
        return done;
    }

    // Why the kept version is not even checked, or null.
    private static string? Other(ActiveScript kept, (string Author, string Lineage, string Identity) known) =>
        ServiceAnswers.Hash(kept.Text) != kept.Digest ? "its kept text is damaged"
        : !Alike(kept.Identity, known.Identity) ? "it was active for the other puzzle"
        : kept.Author != known.Author ? "whose script it is has changed" : null;

    private static bool Alike(string one, string other)
    {
        using var first = JsonDocument.Parse(one);
        using var second = JsonDocument.Parse(other);
        return JsonElement.DeepEquals(first.RootElement, second.RootElement);
    }

    private static string? Through(IScriptsBackHost host, ActiveScript kept, TextFound found)
    {
        if (found.Checked is not { } program)
        {
            return found.Failed ?? found.Refused ?? "it was not checked";
        }
        using var answer = JsonDocument.Parse(program);
        string? Of(string name) => answer.RootElement.GetProperty(name).GetString();
        return Of("closure") != kept.Closure ? "what it imports has another text now" : Of("module") != kept.Module ? "its kept text is damaged" : host.Restore(program, kept);
    }

    /// <summary>What the frame says of them, in one line.</summary>
    public static string Line(IReadOnlyList<ScriptBack> done)
    {
        var back = done.Where(one => one.Why == null).Select(one => one.Of.Module).ToArray();
        var not = done.Where(one => one.Why != null).ToArray();
        var active = back.Length == 0 ? null : $"Active again: {string.Join(", ", back)}";
        var left = not.Length switch
        {
            0 => null,
            1 => $"{not[0].Of.Module} is not active any more: {not[0].Why}. Activate it again",
            _ => $"{not.Length} scripts are not active any more: the Console says why",
        };
        return string.Join(". ", new[] { active, left }.OfType<string>());
    }

    /// <summary>What the Console says of each.</summary>
    public static IEnumerable<string> Lines(IEnumerable<ScriptBack> done) =>
        done.Select(one => one.Why == null ? $"{one.Of.Module} is active again: the version of {one.Of.Digest[..12]}" : $"{one.Of.Module} is not active any more: {one.Why}");

    /// <summary>The frame has said it; the next frame after <paramref name="frame"/> shows it.</summary>
    public void Told(ulong frame) => _told = frame;

    /// <summary>A frame stands on the screen. Whether it is the first one that shows what was told: the rows come now.</summary>
    public bool Shown(ulong frame)
    {
        if (_told is not { } told || frame <= told)
        {
            return false;
        }
        _told = null;
        return true;
    }

    /// <summary>Nothing more is checked, and the read that runs ends first.</summary>
    public void End() => _checks.End();
}
