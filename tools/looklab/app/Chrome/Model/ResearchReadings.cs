using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2, gap 16: the research window on the real archive. The host runs research in a session of its own, beside the solving
// session, and each of its calls answers at once: an opening, a file and a row are jobs, whose end a later status tells. So
// nothing here waits. ResearchDesk is the window's hold of that session: it asks for the status only while something is on
// its way, sends one row at a time and keeps the folder, the files and the words. LiveResearch is what one opening has read;
// the next opening gets another one, so no answer of a closed session can reach it. Neither knows the solving session, and
// no path of the user's disk leaves this file: Clean takes them out of the host's words.

/// <summary>What a call of the host gave: its answer, or why it was not taken.</summary>
public readonly record struct ResearchReply(string? Answer, string? Error);

/// <summary>The host's research session (renderer/bridge/host/src/research.rs). No call waits for a job.</summary>
public interface IResearchHost
{
    /// <summary>Whether the folder holds a research session, or null when there is no such folder.</summary>
    bool? Session(string folder);
    ResearchReply Open(string folder, bool again);
    ResearchReply Close();
    ResearchReply Grant(string name, string path, bool write);
    ResearchReply Palette();
    ResearchReply Invoke(string row, string args);
    ResearchReply Read(string command, string request);
    ResearchReply Status();
    ResearchReply Cancel(ulong job);
}

public enum DeskPhase { Closed, Opening, Open, Closing }

/// <summary>A button of the session itself. It is no row: the window's dialogs and the desk carry it out.</summary>
public sealed record DeskControl(string Label, string Action, string Tip, string? Why = null);

/// <summary>A file that the session may read or write, by its name in the archive.</summary>
public sealed record ResearchFile(string Name, string Shown, bool Writes, ulong Job, string State, string? Sha256 = null, string? Why = null)
{
    public string Line => Shown + " · " + (State == "error" ? "not added: " + Why : State == "ready" && Writes ? "to write" : State) + (Sha256 is { } sha ? " · sha256 " + sha : "");
}

public sealed class ResearchDesk : IClaimHost
{
    public const string OpenAction = "open", LastAction = "last", FilesAction = "files", ImportAction = "import", CloseAction = "close", AgainAction = "again", StopAction = "stop", AllAction = "all";
    public const string Word = "evidence.word", Import = "research.archive.import";
    public const string OpenRow = "research.folder.open", FilesRow = "research.files.add";
    public static readonly IReadOnlyList<ChromeCommand> WindowRows = Array.AsReadOnly(new[]
    {
        new ChromeCommand(OpenRow, "Open research folder", "file", new[] { "any" }, "Opens a research folder, or starts a new one in an empty folder. It asks for the folder, or type > " + OpenRow + " and its path."),
        new ChromeCommand(FilesRow, "Add research files", "file", new[] { "any" }, "Adds a file for reading in the open research session. It asks for the files, or type > " + FilesRow + " and the path of one."),
    });
    public static bool IsPathRow(string row) => row is OpenRow or FilesRow or Import;
    public static string? RowOfAction(string action) => action switch { OpenAction => OpenRow, FilesAction => FilesRow, ImportAction => Import, _ => null };
    /// <summary>What stands before the names in the folder's list.</summary>
    public static DeskControl All => new("All", AllAction, "Add every file of this list");
    public const string NotOpen = "open a research folder in Analyse first", Busy = "another research job runs", Stopped = "stopped", Choose = "choose it in Research", AlreadyOpen = "close the open research folder first";
    private const string LaneFull = "KN7:busy.lane_full", ByUser = "KN7:cancelled.by_user";
    /// <summary>How often the host is asked while something is on its way, in seconds.</summary>
    public const double Every = .2;
    /// <summary>The longest wait before a busy host is asked for the same row again, in seconds.</summary>
    public const double Rest = 5;
    public static readonly IReadOnlyList<string> Rows = Array.AsReadOnly(new[] { ResearchRows.Records, ResearchRows.Claims, ResearchRows.CheckReport, Word, ResearchRows.Runs,
        ResearchRows.Obligations, Import, ResearchRows.CheckRun, ResearchRows.Reproduce, ResearchRows.Save, ResearchRows.ExportObligation });
    // The rows that compute or write, with the word for it, and the reading that tells what one of them found.
    private static readonly IReadOnlyDictionary<string, (string Doing, string Result)> Works = new Dictionary<string, (string, string)>
    {
        [Import] = ("importing", ResearchRows.Records), [ResearchRows.Save] = ("exporting", ""), [ResearchRows.ExportObligation] = ("exporting", ResearchRows.Obligations),
        [ResearchRows.CheckRun] = ("checking", ResearchRows.Runs), [ResearchRows.Reproduce] = ("reproducing", ResearchRows.Runs),
    };

    // Args takes the name of the file that the row Needs, which may change until the row goes out.
    // Told is of a row that the claims sent (IClaimHost): its end goes there, once, and nowhere into the pane's lists.
    private sealed record Ask(string Row, Func<string?, string> Args, string Key, string? Needs = null, Action<ClaimTold>? Told = null);
    private sealed record Sent(Ask Ask, string Command, string Request, ulong Job, double Since);

    private readonly IResearchHost host;
    private readonly Action<string, bool> say;
    private readonly Action<string>? copy;
    private readonly List<Ask> queue = new();
    private readonly Dictionary<string, string> paths = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Name, string Sha256, string Field), string> digests = new();
    private readonly HashSet<string> known = new(StringComparer.Ordinal);
    // The names of before, each with the one that the archive gave the file since.
    private readonly Dictionary<string, string> renamed = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string?> palette = new(StringComparer.Ordinal);
    private readonly Dictionary<ulong, TaskState> ends = new();
    private Sent? running;
    // At a close: the claims that had a row on its way, and that row.
    private (ClaimPages Of, Sent At, Action<ClaimTold> Told)? parting;
    // Where the pictures lie that claims were given, by their digest: no path leaves the window.
    private readonly Dictionary<string, string> shots = new(StringComparer.Ordinal);
    private string folder = "", root = "";
    private ulong opening;
    private double now, next, again;
    private int busy;
    private bool more, taught;

    public ResearchDesk(IResearchHost host, Action<string, bool> say, Action<string>? copy = null) { this.host = host; this.say = say; this.copy = copy; }

    public DeskPhase Phase { get; private set; }
    /// <summary>Why the last session did not open, or ended by itself.</summary>
    public string? Why { get; private set; }
    /// <summary>The place of the session that was open last. The window keeps it and shows it nowhere.</summary>
    public string? LastFolder { get; set; }
    /// <summary>In a unit, typed paths resolve strictly inside the unit's `files` folder.</summary>
    public bool UnitMode { get; set; }
    public string? UnitRoot { get; set; }
    public LiveResearch? Model { get; private set; }
    /// <summary>The claims that are typed in and not saved, by their folder: of the session that is open, and of each one that this
    /// window closed. They are in the window alone, so it asks before it ends while there is any.</summary>
    public IReadOnlyList<(string Folder, IReadOnlyList<string> Claims)> Unsaved =>
        Typed.Select(one => (one.Folder, (IReadOnlyList<string>)one.Texts.Keys.ToArray())).ToArray();
    /// <summary>The same for the question at the window's end: a line for each folder by its own name, and exactly what is lost, so that
    /// a yes is for these texts and for no later one.</summary>
    public IReadOnlyList<(string Words, string Of)> Losing => Typed.Select(one => ($"{(one.Texts.Count == 1 ? "1 claim" : one.Texts.Count + " claims")} not saved in {Own(one.Folder)}",
        JsonSerializer.Serialize(one.Texts.Select(text => new { id = text.Key, text = text.Value.Text.Against(ClaimText.Of("")), origin = text.Value.Origin?.Words })))).ToArray();
    private IEnumerable<(string Folder, IReadOnlyDictionary<string, ClaimTyping> Texts)> Typed =>
        kept.Select(one => (one.Key, one.Value)).Concat(Claims is { } open ? [(folder, open.NotSavedYet)] : []).Where(one => one.Item2.Count > 0);
    /// <summary>The solver's own claims of the open session, or null.</summary>
    public ClaimPages? Claims { get; private set; }
    // What the solver typed in the claims of a folder and did not save: it is there again when that folder is.
    private readonly Dictionary<string, IReadOnlyDictionary<string, ClaimTyping>> kept = new(StringComparer.OrdinalIgnoreCase);
    private long sent;
    public IReadOnlyList<ResearchFile> Files { get; private set; } = Array.Empty<ResearchFile>();
    /// <summary>Files in the opened folder (or the unit's `files`), shown by bare name only while the session is open.</summary>
    public IReadOnlyList<FolderFile> FolderFiles { get; private set; } = Array.Empty<FolderFile>();
    public event Action? Changed;
    public event Action<string>? Opened;

    private string? BrowseRoot => UnitMode ? UnitRoot : string.IsNullOrEmpty(folder) ? null : folder;
    /// <summary>Whether every file of the folder's list has been added, so that the list has nothing left to give.</summary>
    public bool FolderTaken => FolderFiles.Count > 0 && !Left().Any();
    private bool Loading => Files.Any(f => f.State == "loading");
    public bool Awaits => Phase is DeskPhase.Opening or DeskPhase.Closing || Phase == DeskPhase.Open && (more || running != null || queue.Count > 0 || Loading);

    public string Line => Phase switch
    {
        DeskPhase.Closed => Why is { } why ? "not open: " + why : "",
        DeskPhase.Opening => "opening " + Own(folder),
        DeskPhase.Closing => "closing",
        _ => Own(folder) + (Files.Count > 0 ? " · files " + Files.Count : "") + (busy > 1 ? " · the host is busy" : running is { } at ? $" · {(Works.TryGetValue(at.Ask.Row, out var work) ? work.Doing : "reading")} · {(long)(now - at.Since)} s" : Loading ? " · adding files" : Why is { } refused ? " · " + refused : ""),
    };

    public IReadOnlyList<DeskControl> Controls()
    {
        var controls = new List<DeskControl>();
        if (Phase == DeskPhase.Closed) controls.Add(new("Open…", OpenAction, "Open a research folder, or start one in an empty folder"));
        if (Phase == DeskPhase.Closed && LastFolder != null) controls.Add(new("Last", LastAction, "Open the last research folder again"));
        if (Phase == DeskPhase.Open)
        {
            controls.Add(new("Files…", FilesAction, "Add files for reading"));
            controls.Add(new("Import…", ImportAction, "Choose a manifest and import the added files", Files.Any(Readable) ? Unavailable(Import) : "add files first"));
            controls.Add(new("Close", CloseAction, "Close the research session"));
            if (Model!.IsStale(ResearchRows.RowOf(Model.Tab))) controls.Add(new("Read again", AgainAction, "Read this list again"));
        }
        if (Phase == DeskPhase.Opening || Phase == DeskPhase.Open && (running != null || Loading || busy > 1)) controls.Add(new("Stop", StopAction, "Stop what runs"));
        return controls;
    }

    private static bool Readable(ResearchFile file) => file.State == "ready" && !file.Writes && file.Sha256 != null && !file.Name.StartsWith(PictureName, StringComparison.Ordinal);

    // --- the session ---------------------------------------------------------------------------------------------------

    /// <summary>Opens the folder; <paramref name="again"/> says that a session is in it already. A failure leaves the desk
    /// closed, with its reason and the same two ways to open.</summary>
    public void Open(string place, bool again)
    {
        if (Phase != DeskPhase.Closed) { Refuse(AlreadyOpen); return; }
        folder = place;
        ResearchReply told = host.Open(place, again);
        if ((Why = told.Error is { } error ? Clean(error) : null) == null) { opening = Started(told); Phase = DeskPhase.Opening; next = 0; }
        Raise();
    }

    public bool OpenTyped(string? typed, Func<string, bool>? isLink = null)
    {
        if (Unavailable(OpenRow) is { } busyWhy) { Refuse(busyWhy); return false; }
        var (full, why) = FileChoice.ResolveTyped(UnitRoot, null, typed, UnitMode, false, isLink);
        if (full == null) { Refuse(why!); return false; }
        Open(full, host.Session(full) == true);
        return Phase != DeskPhase.Closed;
    }

    public bool AddTyped(string? typed, Func<string, bool>? isLink = null)
    {
        if (Unavailable(FilesRow) is { } why) { Refuse(why); return false; }
        var (full, bad) = PathOf(typed, true, isLink);
        if (full == null) { Refuse(bad!); return false; }
        Add(new[] { full });
        return true;
    }

    /// <summary>The whole path for a typed one, or why there is none. A file that must be there may be named as the folder's list shows it.</summary>
    public (string? Path, string? Why) PathOf(string? typed, bool there) => PathOf(typed, there, null);
    private (string? Path, string? Why) PathOf(string? typed, bool there, Func<string, bool>? isLink) =>
        FileChoice.ResolveTyped(UnitRoot, BrowseRoot, there ? Listed(typed) : typed, UnitMode, there, isLink);

    /// <summary>Adds what is left of the folder's list.</summary>
    public void AddAll() =>
        Add(Left().Select(file => FileChoice.ResolveTyped(UnitRoot, BrowseRoot, file.Relative, UnitMode, true).Full).OfType<string>().ToArray());

    private IEnumerable<FolderFile> Left()
    {
        if (BrowseRoot is not { } from) return Array.Empty<FolderFile>();
        var added = Files.Where(f => !f.Writes && f.State != "error").Select(f => Path.GetFullPath(paths[f.Name])).ToHashSet(StringComparer.OrdinalIgnoreCase);
        return FolderFiles.Where(f => !added.Contains(Path.GetFullPath(Path.Combine(from, f.Relative))));
    }

    // The list shows a file by its name alone, so the name of one of its files is that file. A name that two have is none.
    private string? Listed(string? typed)
    {
        FolderFile[] named = FolderFiles.Where(f => f.Name == typed?.Trim()).ToArray();
        return named.Length == 1 ? named[0].Relative : typed;
    }

    // What an added file says under this name, where that is a digest: a certificate states what it starts from. It is read once.
    internal string Digest(string name, string field)
    {
        if (Files.FirstOrDefault(f => f.Name == name && Readable(f)) is not { } file) return "";
        if (!digests.TryGetValue((name, file.Sha256!, field), out string? found))
        {
            if (!FileChoice.TryDigest(paths[name], field, out found)) return "";
            digests[(name, file.Sha256!, field)] = found;
        }
        return found;
    }

    public bool ImportTyped(string? typed, Func<string, bool>? isLink = null)
    {
        if (Unavailable(Import) is { } why) { Refuse(why); return false; }
        var (full, bad) = PathOf(typed, true, isLink);
        if (full == null) { Refuse(bad!); return false; }
        ImportBy(full);
        return true;
    }

    private void Refuse(string why)
    {
        Why = Clean(why);
        Model?.MarkEarlier();
        say("Research: " + Why, true);
        Raise();
    }

    /// <summary>Opens the last session again, and never starts another one where it was.</summary>
    public void OpenLast()
    {
        if (Phase != DeskPhase.Closed || LastFolder is not { } last) return;
        if (host.Session(last) == true) Open(last, true);
        else { Why = "the last folder is not there, choose another"; Raise(); }
    }

    /// <summary>The pane is empty at once. The host's call waits for its worker, so it comes when no job is left.</summary>
    public void Close()
    {
        if (Phase is DeskPhase.Closed or DeskPhase.Closing) return;
        var (of, at) = (Claims, running);
        Halt(); Forget(); Phase = DeskPhase.Closing; next = 0;
        if (of != null && at?.Ask.Told is { } told) parting = (of, at, told);
        Raise();
    }

    /// <summary>The program's end: nothing is drawn after it, so the host's call, which stops what runs, may wait.</summary>
    public void Shut()
    {
        if (Phase != DeskPhase.Closed) host.Close();
        End(null);
    }

    /// <summary>Stops the opening, or the row and the files that are on their way.</summary>
    public void Halt()
    {
        var jobs = Files.Where(f => f.State == "loading").Select(f => f.Job).ToList();
        if (Phase == DeskPhase.Opening) jobs.Add(opening);
        if (running is { } at) jobs.Add(at.Job);
        foreach (ulong job in jobs) if (host.Cancel(job).Error is { } why) say("Research: " + Clean(why), true);
        Ask[] left = queue.ToArray();
        Why = null; queue.Clear(); more = true; next = 0; busy = 0; again = 0;
        foreach (Ask ask in left) ask.Told?.Invoke(new ClaimTold(null, Stopped, true));
    }

    private void Forget() { if (Claims is { } claims) kept[folder] = claims.Unsaved(); Claims = null; Model = null; running = null; more = taught = false; busy = 0; again = 0; queue.Clear(); digests.Clear(); Files = Array.Empty<ResearchFile>(); FolderFiles = Array.Empty<FolderFile>(); known.Clear(); renamed.Clear(); palette.Clear(); root = ""; }

    // What a claim had on its way at the close came to its end, or the stop was in time. It is read before the session goes, as
    // nobody can ask later: a claim that was written would be made a second time. An end that does not read leaves the text in doubt.
    private void Part()
    {
        if (parting is not { } left) return;
        parting = null;
        if (host.Read(left.At.Command, left.At.Request).Answer is not { } answer) return;
        using JsonDocument document = J.Parse(answer);
        JsonElement reading = document.RootElement; string state = J.Text(reading, "state"); string? code = Optional(reading, "code");
        try
        {
            if (state is "current" or "stale") Told(left.Told, left.At.Ask.Row, reading, state == "stale");
            else if (state != "loading") left.Told(new ClaimTold(null, state == "busy" || code == ByUser ? Stopped : Told(reading, "detail") ?? "no reason given", state == "busy" || code == ByUser));
        }
        catch (Exception e) when (e is FormatException or JsonException or InvalidOperationException or KeyNotFoundException) { }
        kept[folder] = left.Of.Unsaved();
    }

    private void End(string? why) { Why = why; Forget(); parting = null; folder = ""; Phase = DeskPhase.Closed; paths.Clear(); }

    /// <summary>One look at the host, at most every <see cref="Every"/> seconds, and none while nothing is on its way.</summary>
    public void Step(double seconds)
    {
        now = seconds;
        if (!Awaits || seconds < next) return;
        next = seconds + Every;
        ResearchReply told = host.Status();
        // The host's worker is gone: a close only takes the session out of the host.
        if (told.Error is { } gone) { host.Close(); End(Clean(gone)); Raise(); return; }
        using JsonDocument document = J.Parse(told.Answer!);
        JsonElement status = document.RootElement;
        string state = J.Text(status, "state");
        if (Phase == DeskPhase.Closing)
        {
            if (state == "loading" || status.GetProperty("live_jobs").GetInt64() > 0) return;
            if (state == "open") { Part(); host.Close(); }
            End(null); Raise(); return;
        }
        if (Phase == DeskPhase.Opening)
        {
            if (state == "loading") return;
            ends[opening] = state == "open" ? TaskState.Ok : state == "cancelled" ? TaskState.Cancelled : TaskState.Failed;
            if (state != "open") { End(Told(status, "message") ?? Stopped); Raise(); return; }
            Phase = DeskPhase.Open; LastFolder = folder; Model = new LiveResearch(this, copy);
            Claims = new ClaimPages(this, kept.Remove(folder, out var texts) ? texts : null);
            // A picture is given to one opening, so those of the unsaved texts are given to this one too.
            foreach (string digest in Claims.UnsavedPictures) if (shots.TryGetValue(digest, out string? shot)) Grant(PictureName + digest, shot, false);
            FolderFiles = FileChoice.ListFiles(BrowseRoot);
            Safe.Raise(Opened, folder);
            Read(ResearchRows.RowOf(Model.Tab));
        }
        more = false;
        TakeFiles(status.GetProperty("grants"));
        Model!.Move(status.GetProperty("revision").GetRawText(), J.Text(status, "research"));
        Claims!.Moved(status.GetProperty("revision").GetRawText() + J.Text(status, "research"));
        if (running is { } at) Settle(at);
        if (taught && running == null && !Loading) Rename();
        if (running == null && now < again) more = true;
        else if (running == null && TakePalette()) { if (queue.Count == 0) busy = 0; Next(); }
        Raise();
    }

    private void Raise() => Safe.Raise(Changed);

    /// <summary>How a job of the research ended, for the window's list of tasks, which may ask before the next look.</summary>
    public TaskState? EndOf(ulong job)
    {
        if (!ends.ContainsKey(job)) { next = 0; Step(now); }
        return ends.TryGetValue(job, out TaskState end) ? end : null;
    }

    // --- the files -----------------------------------------------------------------------------------------------------

    /// <summary>Gives the session these files for reading. One that the archive names has that name, and tells where the
    /// archive lies, so that the others beside it are named as in the archive too; any other has its own file name. What the
    /// archive names is learnt from the host: by a manifest that is granted, and by the readings (Knows).</summary>
    public void Add(IEnumerable<string> files)
    {
        if (Phase != DeskPhase.Open) return;
        Why = null;
        foreach (string file in files.OrderBy(f => known.Contains(Named(f)) ? 0 : 1).ToArray()) Grant(Free(file), file, false);
        Raise();
    }

    // The host pairs an import's files with the manifest by their names, so once more names are known the files that came
    // before are granted again by theirs. One that the archive does not know keeps its own.
    private void Rename()
    {
        taught = false;
        foreach (ResearchFile file in Files.Where(Readable).OrderBy(f => known.Contains(Named(paths[f.Name])) ? 0 : 1).ToArray())
        {
            string path = paths[file.Name], name = Named(path);
            if (name == file.Name || !known.Contains(name) && !name.Contains('/')) continue;
            Files = Files.Where(f => f.Name != file.Name).ToArray();
            for (int i = 0; i < queue.Count; i++) if (queue[i].Needs == file.Name) queue[i] = queue[i] with { Needs = name };
            foreach (string was in renamed.Where(r => r.Value == file.Name).Select(r => r.Key).ToArray()) renamed[was] = name;
            renamed[file.Name] = name;
            Grant(name, path, false);
        }
    }

    // The file's name, with a number when another file of this name stands beside it: neither takes the other's place.
    private string Free(string file)
    {
        string name = Named(file), free = name; int dot = name.IndexOf('.', name.LastIndexOf('/') + 2);
        for (int n = 2; !known.Contains(name) && Files.Any(f => f.Name == free) && paths[free] != file; n++) free = dot < 0 ? $"{name} ({n})" : $"{name[..dot]} ({n}){name[dot..]}";
        return free;
    }

    /// <summary>Imports what was added, by the manifest in this file.</summary>
    public void ImportBy(string file)
    {
        if (Refused(Import)) return;
        Why = null;
        string name = Free(file);
        if (Grant(name, file, false))
            queue.Add(new Ask(Import, manifest => JsonSerializer.Serialize(new { manifest, members = Files.Where(f => Readable(f) && f.Name != manifest).Select(f => f.Name) }), Import, name));
        Raise();
    }

    /// <summary>Asks the solver whether a file that is there goes, with these words, and does the second where they say so.</summary>
    public Action<string, Action>? Replaces { get; set; }

    /// <summary>Writes a record's check bundle, or an obligation, to this file. The host writes over one that is there, so the solver is
    /// asked first unless the file dialog already asked (<paramref name="replace"/>), and with nobody to ask it stays.</summary>
    public void Export(string row, string subject, string file, bool replace = false)
    {
        if (Refused(row)) return;
        if (replace || !File.Exists(file)) { Write(row, subject, file); return; }
        string there = Own(file) + " is there already.";
        LiveResearch? of = Model;
        if (Replaces is { } ask) ask(there, () => { if (ReferenceEquals(Model, of) && !Refused(row)) Write(row, subject, file); });
        else say("Research: " + there, true);
    }

    private void Write(string row, string subject, string file)
    {
        Why = null;
        string destination = "out/" + Own(file);
        object args = row == ResearchRows.Save ? new { records = new[] { subject }, destination } : new { statement = subject, destination };
        if (Grant(destination, file, true)) queue.Add(new Ask(row, _ => JsonSerializer.Serialize(args), row, destination));
        Raise();
    }

    // What a dialog gave may come when the row cannot run any more.
    private bool Refused(string row)
    {
        if (Unavailable(row) is not { } why) return false;
        say("Research: " + why, true);
        return true;
    }

    private bool Grant(string name, string file, bool writes)
    {
        if (Files.Any(f => f.Name == name) && paths.GetValueOrDefault(name) != file) say($"{Own(file)}: in place of the earlier file of this name", true);
        string? prior = paths.GetValueOrDefault(name);
        paths[name] = file;
        ResearchReply told = host.Grant(name, file, writes);
        string? why = told.Error is { } error ? Clean(error) : null;
        if (why != null)
        {
            if (prior != null) paths[name] = prior; else paths.Remove(name);
            Why = why;
            Model?.MarkEarlier();
        }
        var added = new ResearchFile(name, known.Contains(name) ? name : Own(name), writes, why == null ? Started(told) : 0, why == null ? "loading" : "error", null, why);
        Files = Files.Where(f => f.Name != name).Append(added).ToArray();
        if (why != null) say($"{Own(file)}: {why}", true);
        more = true;
        return why == null;
    }

    private void TakeFiles(JsonElement grants)
    {
        ResearchFile Now(ResearchFile file)
        {
            if (file.State != "loading" || !grants.TryGetProperty(file.Name, out JsonElement grant) || Job(grant) != file.Job) return file;
            string state = J.Text(grant, "state");
            if (state == "loading") return file;
            ends[file.Job] = state == "ready" ? TaskState.Ok : state == "cancelled" ? TaskState.Cancelled : TaskState.Failed;
            string? why = state == "error" ? Told(grant, "detail") : null;
            if (why != null) { Why = why; Model?.MarkEarlier(); say($"{Own(file.Shown)}: {why}", true); }
            if (state == "ready" && grant.TryGetProperty("lists", out JsonElement lists)) Knows(lists.EnumerateArray().Select(n => n.GetString()!));
            return file with { State = state, Sha256 = state == "ready" ? Optional(grant, "sha256") : null, Why = why };
        }
        Files = Files.Select(Now).ToArray();
    }

    // The longest end of the path that the archive names, else the path below the archive's place, else the file's name.
    private string Named(string file)
    {
        string[] parts = file.Replace('\\', '/').Split('/', StringSplitOptions.RemoveEmptyEntries);
        for (int i = 0; i < parts.Length; i++)
            if (string.Join('/', parts[i..]) is var name && known.Contains(name)) { root = string.Join('/', parts[..i]) + "/"; return name; }
        string whole = string.Join('/', parts);
        return root.Length > 1 && whole.StartsWith(root, StringComparison.OrdinalIgnoreCase) ? whole[root.Length..] : parts[^1];
    }

    /// <summary>The added file that these words name: its whole name, or an end of it that only one has.</summary>
    public string FileOf(string words)
    {
        string[] fits = Files.Where(f => Readable(f) && (f.Name == words || f.Name.EndsWith("/" + words, StringComparison.Ordinal))).Select(f => f.Name).ToArray();
        return fits.Contains(words) || fits.Length != 1 ? words : fits[0];
    }

    /// <summary>What a file is called now that had this name when the solver pressed.</summary>
    public string NameNow(string name) => FileOf(Files.Any(f => f.Name == name) ? name : renamed.GetValueOrDefault(name, name));

    internal void Knows(IEnumerable<string> names) { int had = known.Count; known.UnionWith(names); taught |= known.Count > had; }

    // --- the rows ------------------------------------------------------------------------------------------------------

    /// <summary>Whether the row is the live window's: the folder/file rows, one of the eleven, a claim row, or an opening or a copy of a research object.</summary>
    public static bool Handles(string row, string? argument) =>
        row is OpenRow or FilesRow || Rows.Contains(row) || ClaimRows.All.Contains(row) || row is ResearchRows.Open or ResearchRows.Copy && ResearchModel.Handles(row, argument);

    /// <summary>Why the row cannot run now, or null: no session, a job that computes already, or the host's own reason.</summary>
    public string? Unavailable(string row) => row == OpenRow ? (Phase == DeskPhase.Closed ? null : AlreadyOpen)
        : Phase != DeskPhase.Open ? NotOpen
        : row == FilesRow ? null
        : Works.ContainsKey(row) && queue.Select(q => q.Row).Append(running?.Ask.Row ?? "").Any(Works.ContainsKey) ? Busy
        : palette.TryGetValue(row, out string? code) && code != null ? Words(code) : null;

    /// <summary>Reads a list anew; what stands on the screen stays until the answer is there.</summary>
    public void Read(string row) { if (Phase == DeskPhase.Open && !Reads(row)) { Why = null; queue.Insert(0, new Ask(row, _ => "{}", row)); more = true; next = 0; Raise(); } }

    public bool Reads(string key) => running?.Ask.Key == key || queue.Any(q => q.Key == key);

    /// <summary>Sends a row with its arguments, or says why not.</summary>
    public (bool Done, string Words) Do(string row, object args, string key) => Do(row, () => args, key);

    /// <summary>The same with arguments that are made when the row goes out: the files' names may change until then.</summary>
    public (bool Done, string Words) Do(string row, Func<object> args, string key)
    {
        if (Unavailable(row) is { } why) return (false, why);
        Why = null;
        if (!Reads(key)) queue.Add(new Ask(row, _ => JsonSerializer.Serialize(args()), key));
        more = true; next = 0; Raise();
        return (true, "Research: " + (Works.TryGetValue(row, out var work) ? work.Doing : "reading"));
    }

    // --- the claims ----------------------------------------------------------------------------------------------------

    private const string PictureName = "picture/";

    string? IClaimHost.Send(string row, Func<object> args, Action<ClaimTold> told)
    {
        if (!ClaimRows.All.Contains(row)) throw new ArgumentException("no row of a claim: " + row);
        if (Unavailable(row) is { } why) return why;
        queue.Add(new Ask(row, _ => JsonSerializer.Serialize(args()), row + " #" + ++sent, Told: told));
        more = true; next = 0; Raise();
        return null;
    }

    string? IClaimHost.Show(string digest, string file)
    {
        if (Phase != DeskPhase.Open) return NotOpen;
        bool granted = Grant(PictureName + digest, file, false); if (granted) shots[digest] = file; Raise();
        return granted ? null : Why;
    }

    bool IClaimHost.Has(string digest) => Files.Any(f => f.Name == PictureName + digest && f.State is "ready" or "loading");

    void IClaimHost.Look() { more = true; }

    /// <summary>The digest that a certificate says its check starts from, or nothing where the checker is not known here.</summary>
    public string StartOf(string checker, string certificate) => LiveResearch.StartField(checker) is { } field ? Digest(FileOf(certificate), field) : "";

    /// <summary>A picture of a claim, from the folder of the session, or null where it is not there as it was put in. It reads a
    /// file of up to 16 MiB, so the window asks beside its own thread.</summary>
    public byte[]? Picture(string digest)
    {
        if (Phase != DeskPhase.Open || digest.Length != 64 || !digest.All(char.IsAsciiHexDigitLower)) return null;
        try
        {
            var file = new FileInfo(Path.Combine(folder, "research", "pictures", digest + ".png"));
            byte[]? bytes = file.Exists && file.Length <= ClaimLimits.PictureBytes ? File.ReadAllBytes(file.FullName) : null;
            return bytes != null && ClaimLimits.Digest(bytes) == digest ? bytes : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    // False says that the host is busy and is asked later.
    private bool TakePalette()
    {
        ResearchReply told = host.Palette();
        if (told.Error?.Contains(LaneFull, StringComparison.Ordinal) == true) { Later(); return false; }
        if (told.Error != null) return true;
        using JsonDocument document = J.Parse(told.Answer!);
        foreach (JsonElement entry in document.RootElement.GetProperty("entries").EnumerateArray())
            palette[J.Text(entry, "row")] = entry.GetProperty("available").GetBoolean() ? null : Optional(entry, "code") ?? RowWords.NotBuilt;
        return true;
    }

    private void Next()
    {
        while (queue.Count > 0)
        {
            Ask ask = queue[0];
            ResearchFile? needs = ask.Needs == null ? null : Files.FirstOrDefault(f => f.Name == ask.Needs);
            // An import and a check go out when every file has the archive's name, and a claim when its pictures are given.
            if ((ask.Needs != null || ask.Row is ResearchRows.CheckRun or ClaimRows.Make or ClaimRows.Edit) && Loading) return;
            ResearchReply told = needs is { State: not "ready" } ? new(null, needs.Why ?? Stopped) : host.Invoke(ask.Row, ask.Args(ask.Needs));
            if (told.Error?.Contains(LaneFull, StringComparison.Ordinal) == true) { Later(); return; }
            queue.RemoveAt(0);
            if (told.Error is { } error) { busy = 0; Failed(ask, Clean(error), error); continue; }
            using JsonDocument receipt = J.Parse(told.Answer!);
            running = new Sent(ask, J.Text(receipt.RootElement, "command"), J.Text(receipt.RootElement, "request"), Job(receipt.RootElement), now);
            return;
        }
    }

    // The host is busy with its own work: the same row goes out again, each time after a longer wait.
    private void Later() { more = true; again = now + Math.Min(Rest, Every * (1 << Math.Min(++busy, 5))); }

    private void Settle(Sent at)
    {
        ResearchReply told = host.Read(at.Command, at.Request);
        using JsonDocument? document = told.Answer is { } answer ? J.Parse(answer) : null;
        JsonElement reading = document?.RootElement ?? default;
        string state = document == null ? "error" : J.Text(reading, "state");
        if (state == "loading") return;
        running = null; more = true;
        if (state == "busy") { queue.Insert(0, at.Ask); Later(); return; }
        busy = 0;
        bool stopped = document != null && Optional(reading, "code") == ByUser;
        ends[at.Job] = state != "error" ? TaskState.Ok : stopped ? TaskState.Cancelled : TaskState.Failed;
        if (state == "error") { Failed(at.Ask, stopped ? Stopped : document == null ? Clean(told.Error!) : Told(reading, "detail") ?? "no reason given", Optional(reading, "code")); return; }
        try { if (at.Ask.Told is { } end) Told(end, at.Ask.Row, reading, state == "stale"); else Model!.Take(at.Ask.Row, at.Ask.Key, reading, state == "stale"); }
        catch (Exception e) when (e is FormatException or JsonException or InvalidOperationException or KeyNotFoundException) { Failed(at.Ask, "the answer does not read"); return; }
        if (!Works.TryGetValue(at.Ask.Row, out var work)) return;
        JsonElement found = reading.GetProperty("answer").GetProperty("answer");
        if (work.Doing == "exporting") Files = Files.Select(f => f.Name == at.Ask.Needs ? f with { State = "written", Sha256 = Optional(found, "sha256") } : f).ToArray();
        long Total(string of) => found.GetProperty("totals").GetProperty(of).GetInt64();
        if (at.Ask.Row == Import) say($"Research: imported {Total("present")} · missing {Total("missing")} · unlisted {Total("unlisted")}", Total("unlisted") > 0);
        else say($"Research: {work.Doing} ended", false);
        foreach (string row in new[] { work.Result, ResearchRows.RowOf(Model!.Tab) }.Where(r => r.Length > 0).Distinct()) Read(row);
    }

    private static void Told(Action<ClaimTold> end, string row, JsonElement reading, bool stale)
    {
        JsonElement envelope = reading.GetProperty("answer");
        if (J.Text(envelope, "row") != row) throw J.Error(row, "the answer names another row");
        end(new ClaimTold(envelope.GetProperty("answer").Clone(), Earlier: stale));
    }

    private void Failed(Ask ask, string why, string? code = null)
    {
        if (ask.Told is { } end) end(new ClaimTold(null, why, why == Stopped, Changed: code?.Contains(ClaimTold.RevisionChanged, StringComparison.Ordinal) == true));
        else if (!Works.ContainsKey(ask.Row)) Model!.Fail(ask.Key, why);
        say("Research: " + why, !why.Equals(Stopped, StringComparison.Ordinal));
    }

    // --- words ---------------------------------------------------------------------------------------------------------

    private static string? Optional(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
    private static ulong Job(JsonElement of) => of.TryGetProperty("job", out JsonElement job) && job.ValueKind == JsonValueKind.Number ? job.GetUInt64() : 0;
    private static ulong Started(ResearchReply told) { using JsonDocument document = J.Parse(told.Answer!); return Job(document.RootElement); }
    private string? Told(JsonElement of, string field) => Optional(of, field) is { } said ? Clean(said) : Optional(of, "code") is { } code ? Words(code) : null;

    // The host's codes in the pane's own words; one without them keeps its code.
    private static string Words(string code) => code switch
    {
        "LG3:capability.not_granted" => "add its files first", LaneFull => Busy, ByUser => Stopped, "KN4:busy.session_locked" => "another window has it open",
        "KN5:input.row_not_built" => RowWords.NotBuilt, _ => code,
    };

    private static string Own(string path) => path[(path.LastIndexOfAny(new[] { '/', '\\' }) + 1)..];

    // What starts at a drive, a share or a root and has a second part, up to a mark that ends it in the host's sentences.
    private static readonly Regex Place = new(@"(?<![\w#.])(?:[A-Za-z]:[\\/]|\\\\|/(?=[^/\s`]+/))[^`""\r\n:*?<>|]*", RegexOptions.CultureInvariant);

    private static readonly Regex Code = new(@"^(?:[A-Z]+\d|m6h):[\w.]+: ", RegexOptions.CultureInvariant);

    /// <summary>The host's words without its code and without a place of the user's disk: of every path the last name stays.</summary>
    public string Clean(string words)
    {
        words = Code.Replace(words.Replace(@"\\?\", "", StringComparison.Ordinal), "");
        words = Place.Replace(words, found => Own(found.Value.TrimEnd('/', '\\')));
        return paths.Keys.Where(n => !known.Contains(n) && n.Contains('/')).Aggregate(words, (said, name) => said.Replace(name, Own(name), StringComparison.Ordinal));
    }
}

/// <summary>What one opening of the research session has read. Each list and each word stays until its next answer is there,
/// and says when the session has moved on since.</summary>
public sealed class LiveResearch : ResearchModel
{
    private sealed record Held(string Revision, string Research, bool Stale, IReadOnlyList<string> Lines);
    internal static readonly IReadOnlyList<(string Field, string Hint)> Fields = Array.AsReadOnly(new[] { ("checker", "checker"), ("certificate", "file"),
        ("inputs", "role=file, role=file"), ("digest", "64 hex digits"), ("level", "poses or labels"), ("puzzle", "jumbling or full") });

    public const string InputsField = "inputs=";
    // What a checker takes, in its own words (its page in rust/c600-checkers/src/archive), and where the claim's files say the same:
    // the role that the archive gives the file, or none, and the certificate's own name for the digest that the check starts from.
    private static readonly IReadOnlyList<(string Role, string? Of)> Macro = Array.AsReadOnly(new (string, string?)[] { ("table", "start_table"), ("jams", "catalogue"), ("menu", null) });
    private static readonly IReadOnlyDictionary<string, (IReadOnlyList<(string Role, string? Of)> Roles, string Digest)> Takes =
        new[] { "s15.macro", "s16.macro", "s17.macro" }.ToDictionary(id => id, _ => (Macro, "table_digest"), StringComparer.Ordinal);

    // The certificate's own name for the digest that this checker starts from, or null.
    internal static string? StartField(string checker) => Takes.TryGetValue(checker, out var its) ? its.Digest : null;

    private readonly ResearchDesk desk;
    private readonly Dictionary<string, (string Role, string File)[]> takes = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Held> held = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> failed = new(StringComparer.Ordinal), checkers = new(StringComparer.Ordinal);

    public LiveResearch(ResearchDesk desk, Action<string>? copy) : base(copy) => this.desk = desk;

    public override bool Live => true;

    // --- the answers ---------------------------------------------------------------------------------------------------

    internal void Take(string row, string key, JsonElement reading, bool stale)
    {
        JsonElement envelope = reading.GetProperty("answer");
        J.Keys(envelope, row, AnswerKeys.ToArray());
        if (J.Text(envelope, "row") != row) throw J.Error(row, "the answer names another row");
        JsonElement answer = envelope.GetProperty("answer").Clone();
        IReadOnlyList<string> lines = Array.Empty<string>();
        if (row == ResearchRows.Claims) Presets(answer);
        if (ResearchRows.TabOf(row) != null) Put(row, answer);
        else if (row == ResearchDesk.Word) lines = WordLines(answer);
        else if (row == ResearchRows.CheckReport) lines = ReportLines(answer);
        else return;
        if (row == ResearchRows.Records) desk.Knows(Records.Select(r => r.Name));
        failed.Remove(key);
        held[key] = new Held(reading.GetProperty("current_revision").GetRawText(), J.Text(reading, "current_research"), stale, lines);
        Raise();
    }

    internal void Fail(string key, string why) { failed[key] = why; Raise(); }

    // The session is at this state now: whatever was read at another one is of an earlier state, and stays so.
    internal void Move(string revision, string research)
    {
        string[] old = held.Where(h => !h.Value.Stale && (h.Value.Revision != revision || h.Value.Research != research)).Select(h => h.Key).ToArray();
        foreach (string key in old) held[key] = held[key] with { Stale = true };
        if (old.Length > 0) Raise();
    }

    // A refused file or opening marks earlier answers so prior claims never stand as if they came from the refused file.
    internal void MarkEarlier()
    {
        string[] old = held.Where(h => !h.Value.Stale).Select(h => h.Key).ToArray();
        foreach (string key in old) held[key] = held[key] with { Stale = true };
        if (old.Length > 0) Raise();
    }

    // The names of the archive's files, and the one checker of a check that is ready, with the files that it takes. The roles that
    // it takes are not in the answer, since the preflight's are others: Takes knows them.
    private void Presets(JsonElement claims)
    {
        foreach (JsonElement row in claims.GetProperty("rows").EnumerateArray())
        {
            string claim = ClaimRef + J.Text(row, "group");
            JsonElement preflight = row.GetProperty("preflight"); bool ready = J.Text(preflight, "kind") == "ready";
            JsonElement[] files = preflight.GetProperty(ready ? "inputs" : "dependencies").EnumerateArray().Where(i => i.TryGetProperty("path", out _)).ToArray();
            desk.Knows(files.Select(i => J.Text(i, "path")).Append(claim[(claim.IndexOf(':') + 1)..].Split('#')[0]));
            if (!ready) continue;
            JsonElement[] ids = preflight.GetProperty("checkers").EnumerateArray().ToArray();
            if (ids.Length != 1) continue;
            string id = checkers[claim] = J.Text(ids[0], "id");
            if (Takes.TryGetValue(id, out var its))
                takes[claim] = its.Roles.Select(r => (r.Role, files.Where(i => J.Text(i, "role") == r.Of).Select(i => J.Text(i, "path")).ToArray() is { Length: 1 } one ? one[0] : "")).ToArray();
        }
    }

    private static IReadOnlyList<string> WordLines(JsonElement answer) => answer.GetProperty("rows").EnumerateArray().Select(row => row.GetProperty("word") is var word
        && word.TryGetProperty("display", out JsonElement display) ? $"word: {display.GetString()} · {J.Text(word, "scope_phrase")}" : "word: none · " + J.Text(word, "code")).ToArray();

    private static IReadOnlyList<string> ReportLines(JsonElement answer)
    {
        var lines = new List<string> { $"{J.Text(answer.GetProperty("checker"), "id")} · {J.Text(answer, "outcome")}" };
        if (answer.GetProperty("report") is not { ValueKind: JsonValueKind.Object } report) { lines.Add("no report"); return lines; }
        lines.Add("verdict: " + J.Text(report.GetProperty("verdict"), "kind").Replace('_', ' '));
        lines.AddRange(report.GetProperty("trace").EnumerateArray().Select(t => $"{J.Text(t, "claim")} · {(t.GetProperty("held").GetBoolean() ? "holds" : "does not hold")} · {t.GetProperty("computed").GetString()}"));
        return lines;
    }

    // --- what it says --------------------------------------------------------------------------------------------------

    protected override void Ask(string row) { if (!held.TryGetValue(row, out Held? had) || had.Stale) desk.Read(row); }
    public override void Committed() { }
    public override bool IsStale(string row) => held.TryGetValue(row, out Held? had) && had.Stale;

    public override string AnswerLine()
    {
        string row = ResearchRows.RowOf(Tab);
        string? state = !held.TryGetValue(row, out Held? had) ? null : had.Stale ? ResearchWords.Earlier : "current";
        string? news = desk.Reads(row) ? "reading" : failed.TryGetValue(row, out string? why) ? "not read: " + why : null;
        return string.Join(" · ", new[] { state, news }.OfType<string>().DefaultIfEmpty("not read yet"));
    }

    public override string HeadLine() => Tab == ResearchTab.Claims && held.ContainsKey(ResearchRows.Claims) ? CountsLine() + " · " + AnswerLine() : AnswerLine();
    public override string Nothing => held.ContainsKey(ResearchRows.RowOf(Tab)) ? base.Nothing : "";

    protected override void Below(List<ResearchLine> lines, string reference)
    {
        foreach (string key in new[] { ResearchDesk.Word + " " + reference }.Concat(Enumerable.Range(0, RunOf(reference)?.CheckItems.Count ?? 0).Select(i => ReportKey(reference, i))))
        {
            if (failed.TryGetValue(key, out string? why)) lines.Add(new ResearchLine(ResearchLineKind.Detail, "not read: " + why, reference, 1));
            if (!held.TryGetValue(key, out Held? had)) continue;
            if (had.Stale) lines.Add(new ResearchLine(ResearchLineKind.Detail, ResearchWords.Earlier + ":", reference, 1));
            lines.AddRange(had.Lines.Select(line => new ResearchLine(ResearchLineKind.Detail, line, reference, 1)));
        }
        if (reference.StartsWith(ClaimRef, StringComparison.Ordinal)) lines.Add(new ResearchLine(ResearchLineKind.Declare, "check", reference, 1, CheckRefusal(reference) ?? "ready"));
    }

    protected override void After(List<ResearchLine> lines, ResearchTab tab)
    {
        if (tab != ResearchTab.Records || desk.Files.Count == 0) return;
        lines.Add(new ResearchLine(ResearchLineKind.Stage, "Files · " + desk.Files.Count));
        lines.AddRange(desk.Files.Select(file => new ResearchLine(ResearchLineKind.Detail, file.Line, null, 1)));
    }

    // --- its controls --------------------------------------------------------------------------------------------------

    private static string ReportKey(string run, int check) => ResearchRows.CheckReport + " " + run + "@" + check;
    private string Field(string claim, string field) => Typed(claim, field + "=")?.Trim()
        ?? field switch { "checker" => checkers.GetValueOrDefault(claim, ""), "certificate" => claim[(claim.IndexOf(':') + 1)..].Split('#')[0], "level" => "poses", "puzzle" => "jumbling",
            "inputs" => string.Join(", ", takes.GetValueOrDefault(claim, Array.Empty<(string Role, string File)>()).Select(i => i.Role + "=" + Short(i.File))),
            "digest" => Takes.TryGetValue(Field(claim, "checker"), out var its) ? desk.Digest(desk.FileOf(Field(claim, "certificate")), its.Digest) : "", _ => "" };

    // The file's name alone, where that is enough to know it by.
    private string Short(string file) => file[(file.LastIndexOf('/') + 1)..] is var name && desk.FileOf(name) == file ? name : file;

    private string? CheckRefusal(string claim) => Fields.FirstOrDefault(f => Field(claim, f.Field).Length == 0 && f.Field != "inputs").Field is { } missing ? "fill in " + missing
        : Inputs(claim).FirstOrDefault(i => i.File.Length == 0).Role is { } role ? $"Inputs: name a file for {role}" : desk.Unavailable(ResearchRows.CheckRun);

    private IEnumerable<(string Role, string File)> Inputs(string claim) => Field(claim, "inputs").Split(',', StringSplitOptions.RemoveEmptyEntries)
        .Select(pair => pair.Split('=', 2)).Where(pair => pair.Length == 2).Select(pair => (pair[0].Trim(), pair[1].Trim()));

    public override IReadOnlyList<ResearchControl> Controls(ResearchLine line)
    {
        if (line.Ref is not { } reference) return Array.Empty<ResearchControl>();
        ResearchControl Control(string label, string row, string? argument = null) => new(label, row, argument ?? reference, Why: row == ResearchRows.Copy ? null : desk.Unavailable(row));
        switch (line.Kind)
        {
            case ResearchLineKind.Declare:
                return Fields.Select(f => new ResearchControl(char.ToUpperInvariant(f.Field[0]) + f.Field[1..], ResearchRows.CheckRun, f.Field + "=", true) { Value = Field(reference, f.Field), Hint = f.Hint })
                    .Append(new ResearchControl("Check", ResearchRows.CheckRun, reference, Why: CheckRefusal(reference))).ToArray();
            case ResearchLineKind.Row: return new[] { new ResearchControl(line.Text, ResearchRows.Open, reference) };
            case ResearchLineKind.Actions when reference.StartsWith(ClaimRef, StringComparison.Ordinal): return new[] { Control("Word", ResearchDesk.Word), Control("Copy", ResearchRows.Copy) };
            case ResearchLineKind.Actions when RunOf(reference) is { } run:
                return new[] { Control("Reproduce", ResearchRows.Reproduce) }.Concat(run.CheckItems.Select((_, i) => Control(run.CheckItems.Count == 1 ? "Report" : "Report " + (i + 1), ResearchRows.CheckReport, reference + "@" + i)))
                    .Append(Control("Copy", ResearchRows.Copy)).ToArray();
            case ResearchLineKind.Actions when reference.StartsWith(RecordRef, StringComparison.Ordinal): return new[] { Control("Copy", ResearchRows.Copy), Control("Save", ResearchRows.Save) };
            case ResearchLineKind.Actions: return new[] { Control("Copy", ResearchRows.Copy), Control("Export", ResearchRows.ExportObligation) };
            default: return Array.Empty<ResearchControl>();
        }
    }

    /// <summary>What an export takes of the object and the file name it proposes, or null when the object is not there.</summary>
    public (string Subject, string File)? Exported(string row, string? reference) =>
        row == ResearchRows.Save && Records.FirstOrDefault(r => Ref(r) == reference) is { } record ? (record.Name, BundleFile(record))
        : row == ResearchRows.ExportObligation && Obligations.FirstOrDefault(o => Ref(o) == reference) is { } open ? (open.Statement, "obligation.lean") : null;

    public override (bool Done, string Words) Execute(string row, string? argument)
    {
        if (row == ResearchRows.Claims && argument?.Trim() is { Length: > 0 } name) return OpenClaim(name);
        if (ResearchRows.TabOf(row) is { } tab) { Select(tab); return (true, "Research: " + tab); }
        if (row is ResearchRows.Open or ResearchRows.Copy) return base.Execute(row, argument);
        string reference = argument ?? "";
        if (row == ResearchRows.CheckRun && Fields.FirstOrDefault(f => reference.StartsWith(f.Field + "=", StringComparison.Ordinal)).Field is { } field && Open != null)
        {
            Hold(Open, field + "=", reference[(field.Length + 1)..].Trim()); Raise();
            return (true, "check: " + field + " set");
        }
        if (row == ResearchRows.CheckRun && Claims.Any(c => Ref(c) == reference)) return CheckRefusal(reference) is { } why ? (false, why) : desk.Do(row, CheckArgs(reference), row);
        if (row == ResearchDesk.Word && Claims.Any(c => Ref(c) == reference)) return desk.Do(row, new { group = reference[ClaimRef.Length..] }, row + " " + reference);
        if (row == ResearchRows.Reproduce && RunOf(reference) is { } run) return desk.Do(row, new { run = run.Run }, row);
        int at = reference.LastIndexOf('@');
        if (row == ResearchRows.CheckReport && at > 0 && RunOf(reference[..at]) is { } of && int.TryParse(reference[(at + 1)..], out int check)) return desk.Do(row, new { run = of.Run, check }, ReportKey(reference[..at], check));
        return (false, ResearchDesk.Choose);
    }

    // Opens the claim that these words name: its group, the name that its line shows, or its path or an end of it.
    private (bool Done, string Words) OpenClaim(string name)
    {
        ResearchClaim[] fits = Claims.Where(c => c.Group == name || Shown(c) == name || c.Path == name || c.Path.EndsWith("/" + name, StringComparison.Ordinal)).ToArray();
        if (fits.Length > 1 && fits.Where(c => c.Group == name).ToArray() is { Length: 1 } whole) fits = whole;
        if (fits.Length != 1) return (false, fits.Length == 0 ? "no claim has that name" : $"{fits.Length} claims have that name: type more of the path");
        Select(ResearchTab.Claims);
        if (Open != Ref(fits[0])) base.Execute(ResearchRows.Open, Ref(fits[0]));
        return (true, "opened " + Shown(fits[0]));
    }

    // What the form has at the press, with each file by its name of then; the names are those of the moment in which it goes out.
    private Func<object> CheckArgs(string claim)
    {
        string At(string field) => Field(claim, field);
        string group = claim[ClaimRef.Length..], checker = At("checker"), certificate = desk.FileOf(At("certificate")), level = At("level"), digest = At("digest"), puzzle = At("puzzle");
        var files = Inputs(claim).GroupBy(i => i.Role).ToDictionary(i => i.Key, i => desk.FileOf(i.First().File));
        return () => new { group, checker, certificate = desk.NameNow(certificate), inputs = files.ToDictionary(i => i.Key, i => desk.NameNow(i.Value)), level, digest, puzzle };
    }
}
