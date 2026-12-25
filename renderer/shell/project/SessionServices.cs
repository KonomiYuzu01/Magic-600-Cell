using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What <see cref="SessionServices"/> asks of the host: the exports of renderer/bridge/host/src/services.rs, the
/// finished jobs' results (m6h_jobs) with the value of one (m6h_job_result), and a row's send. A call that was not taken
/// gives its reason. The rules are behind it, so they are tested without a host (tools/looklab/tests/K2P3Tests.cs).</summary>
internal interface IServiceHost
{
    (bool Taken, string Answer, string Why) Services();
    (bool Taken, string Answer, string Why) OpenFolder(string folder);
    (bool Taken, string Answer, string Why) Documents();
    (bool Taken, string Answer, string Why) Document(string document);
    (bool Taken, string Answer, string Why) Edit(string document, string contents);
    (bool Taken, string Answer, string Why) ActiveModule(string module, string digest);
    (bool Taken, string Answer, string Why) Views();
    (bool Taken, string Answer, string Why) Jobs();
    (bool Taken, string Answer, string Why) Result(string command, string request, string digest);
    SentCall Send(string row, string args, UserEvent? asked);
}

/// <summary>
/// The session's documents, recorder and views in the window (K2 wiring package P3). The host holds them; this keeps the
/// window's <see cref="DocumentSet"/> equal to the session's store, sends the rows, and takes the answers of compile, check
/// and export when their jobs end. No call here waits for a job. An answer is taken only while the session, the document's
/// bytes and the folder that it was asked for are still the same; any other is dropped.
/// </summary>
internal sealed class SessionServices
{
    private const string New = "file.document.new", Open = "file.document.open", Save = "file.document.save",
        SaveAs = "file.document.save_as", Compile = "file.document.compile", Close = "file.document.close",
        Export = "file.log.export", Check = "file.log.check",
        Start = "recording.start", Stop = "recording.stop", Play = "recording.play", Convert = "recording.convert",
        OpenView = "view.open", CloseView = "view.close";
    private const string Discard = "discard", SessionId = "session";
    public const string NoPath = "give a path", NoName = "give the recording a name", NoTarget = "choose draft or source",
        NoStepName = "a recording's name cannot end in a colon and a number", OpenAlready = "that path is already open";
    // The code before a reason of the host, which is no word for the screen.
    private static readonly Regex Code = new(@"\A(?:[A-Z]{2}\d+:)?[a-z_]+(?:\.[a-z_]+)+:\s*", RegexOptions.CultureInvariant);

    /// <summary>The store and the compiler of the window's document set outside sample mode. The host reads, writes and
    /// compiles, so nothing is read here, and a write or a compile that came here would be a mistake.</summary>
    private sealed class HostsOwn : IDocumentStore, IDocumentCompiler
    {
        public byte[]? Read(string path) => null;
        public void Write(string path, byte[] bytes) => throw new InvalidOperationException("the session writes its documents");
        public CompileResult Script(int number, string digest, string text) => throw new InvalidOperationException("the session compiles its documents");
        public CompileResult Log(int number, string digest, string text) => Script(number, digest, text);
    }

    // A job whose answer is awaited: the document and the bytes it was asked for, or the file with the folder that its
    // name stood for. Quiet: the window asked, not the solver. Ended: its receipt is there, and its result is kept.
    private sealed record Awaited(string Row, ulong Job, string? Document, string? Digest, string? File, string? Folder, bool Quiet)
    {
        public bool Ended { get; set; }
    }

    private readonly SessionFeed _feed;
    private readonly IServiceHost _host;
    private readonly Dictionary<string, string> _absent = new(StringComparer.Ordinal);
    // The folders the solver opened, in order, and the modules' active versions: a session starts with none, so each
    // opening gets them again. The names are the open session's.
    private readonly List<string> _folders = new();
    private readonly Dictionary<string, string> _versions = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _names = new(StringComparer.Ordinal);
    // The folder that each name was last given for, in any session. A name that the host gives to another folder at an
    // opening is off until the solver opens that folder again.
    private readonly Dictionary<string, string> _given = new(StringComparer.Ordinal);
    private readonly HashSet<string> _off = new(StringComparer.Ordinal);
    // The recordings that ended while the session was open. The host lists none.
    private readonly HashSet<string> _recorded = new(StringComparer.Ordinal);
    private readonly List<Awaited> _awaited = new();
    // The logs just opened: a log is compiled once when it opens.
    private readonly Queue<string> _logs = new();
    private readonly HashSet<string> _views = new(StringComparer.Ordinal);
    private bool _open, _opened, _unread, _viewsUnread, _changed;
    private string? _sending, _recording, _sessionFile;
    private int _openings;
    private CommandReceipt? _receipt;

    public SessionServices(DocumentSet set, SessionFeed feed, IServiceHost host)
    {
        (Set, _feed, _host) = (set, feed, host);
        Forget();
        feed.Received += Follow;
        feed.Closed += Closed;
        _opened = feed.Last != null;
    }

    /// <summary>The set that <see cref="Set"/> starts as: the session alone, whose recorder is off.</summary>
    public static DocumentSet Documents()
    {
        var own = new HostsOwn();
        var set = new DocumentSet(own, own);
        set.Record(false);
        return set;
    }

    /// <summary>The open documents of the session's store, as the window shows them.</summary>
    public DocumentSet Set { get; }

    /// <summary>The editor's code field, or null without one.</summary>
    public ScriptField? Field { get; set; }

    /// <summary>The open documents with text that is in no file, then the texts of the editor's field that no open document
    /// has.</summary>
    public IReadOnlyList<Document> Unsaved
    {
        get
        {
            var apart = Field?.Apart() ?? Array.Empty<Document>();
            return Set.Documents.Where(document => document.Dirty).Concat(apart).ToArray();
        }
    }

    /// <summary>The open session, or null.</summary>
    public string? Session => _open ? _feed.Last?.Session : null;

    /// <summary>The number of the open session's opening, or 0 while none is open: a session that is opened again has another
    /// one.</summary>
    public int Opening => _open ? _openings : 0;

    /// <summary>The recording that runs, or null.</summary>
    public string? Recording => _recording;

    /// <summary>What a row came to, where its receipt does not say it: the row that did not run and why, or null and the
    /// words of one that did.</summary>
    public event Action<string?, string>? Said;

    /// <summary>Whether something that the window shows changed since the last question.</summary>
    public bool TakeChange()
    {
        var changed = _changed;
        _changed = false;
        return changed;
    }

    public static bool Handles(string command) =>
        DocumentSet.Handles(command) || command is Export or Check or Start or Stop or Play or Convert or OpenView or CloseView;

    /// <summary>Why a row cannot run now, or null. It asks the host nothing.</summary>
    public string? Reason(string command, string? argument)
    {
        if (!_open)
        {
            return SessionRows.NoSession;
        }
        var service = command.StartsWith("recording.", StringComparison.Ordinal) ? "recording"
            : command.StartsWith("view.", StringComparison.Ordinal) ? "views" : "documents";
        if (_absent.TryGetValue(service, out var absent))
        {
            return absent;
        }
        switch (command)
        {
            // Only the restore at a start finds a file that changed on disk, and the session's store has none.
            case DiskChoice.Row:
                return RowWords.NotBuilt;
            case Open:
                return string.IsNullOrWhiteSpace(argument) ? NoPath : null;
            case Export:
                return string.IsNullOrWhiteSpace(Destination(argument).File) ? NoPath : null;
            case Check:
                return string.IsNullOrWhiteSpace(argument) && Set.Active is not { Kind: DocumentKind.Log, Path: not null } ? NoPath : null;
            case Start:
                return string.IsNullOrWhiteSpace(argument) ? NoName : Step(argument) != null ? NoStepName : null;
            case Stop:
                return string.IsNullOrWhiteSpace(argument) && _recording == null ? Document.NotRecording : null;
            case Play:
                return string.IsNullOrWhiteSpace(argument) ? NoName
                    : Step(argument) is var (of, _) && _recorded.Contains(of) && _recorded.Contains(argument.Trim())
                        ? $"`{argument.Trim()}` names a recording and a step of `{of}`" : null;
            case Convert:
                var (name, target) = Last(argument);
                return name.Length == 0 ? NoName : target is "draft" or "source" ? null : NoTarget;
            // The renderer has no surface for a further view; one that a program opened can be closed.
            case OpenView:
                return RowWords.NotBuilt;
            case CloseView:
                return argument != null && _views.Contains(argument.Trim()) ? null : RowWords.NotBuilt;
            case New:
                return Set.Unavailable(command, argument);
        }
        var (document, rest) = Target(command, argument);
        if (document == null)
        {
            return $"no open document `{rest}`";
        }
        // The host says whether a path is free. Its store saves the session's own log too, which a set with a store of its
        // own does not.
        return command == SaveAs ? string.IsNullOrWhiteSpace(rest) ? NoPath : null
            : command == Save && document.Kind == DocumentKind.Session ? null : Set.Unavailable(document, command, rest);
    }

    /// <summary>Whether the open row's argument names no file but matches open documents: the window then opens its
    /// searchable list with it.</summary>
    public bool Searches(string? argument) =>
        !string.IsNullOrWhiteSpace(argument) && !IsPath(argument) && Tab(argument) == null && Set.Search(argument).Count > 0;

    /// <summary>Hands the text of the editor's field to the session, where the solver changed it. Why it is not there, or
    /// null: what was to follow, such as a close or another document or session, then does not.</summary>
    public string? HandOver() => Field?.HandOver();

    /// <summary>Runs a row, or says why it cannot run. A refusal of the host is said from its receipt.</summary>
    public void Run(string command, string? argument, UserEvent? asked)
    {
        // The documents may have changed since the row was offered.
        Settle();
        if ((Unwritten(command, argument) ?? Reason(command, argument)) is { } why)
        {
            Tell(command, why, true);
            _changed = true;
            return;
        }
        switch (command)
        {
            case New:
                if (Made(argument!, asked).Document is { } made)
                {
                    Set.Activate(made.Id);
                    Tell(command, "opened " + made.Name);
                }
                break;
            case Open:
                OpenFile(argument!, asked);
                break;
            case Save:
            case SaveAs:
            case Compile:
            case Close:
                var (document, rest) = Target(command, argument);
                OfDocument(command, document!, rest, asked);
                break;
            case Check:
                if (FileOf(command, string.IsNullOrWhiteSpace(argument) ? Set.Active.Path! : argument) is { } read)
                {
                    Await(command, new { file = read }, asked, null, read, false);
                }
                break;
            case Export:
                var (format, typed) = Destination(argument);
                if (FileOf(command, typed) is { } written)
                {
                    Await(command, new { history = SessionId, format, destination = written }, asked, null, written, false);
                }
                break;
            case Start:
                Send(command, new { name = argument!.Trim() }, asked);
                break;
            case Stop:
                Send(command, new { recording = string.IsNullOrWhiteSpace(argument) ? _recording : argument.Trim() }, asked);
                break;
            case Play:
                // The row takes the step beside the name. A name that is a recording's as it stands is that recording.
                var call = argument!.Trim();
                Send(command, !_recorded.Contains(call) && Step(call) is var (recording, step) && long.TryParse(step, out var from) ? (object)new { recording, from } : new { recording = call }, asked);
                break;
            case Convert:
                var (source, target) = Last(argument);
                Send(command, new { recording = source, target }, asked);
                break;
            case CloseView:
                Send(command, new { view = argument!.Trim() }, asked);
                break;
        }
        Settle();
        _changed = true;
    }

    /// <summary>One step of the window: a new session's services, the documents that a command changed, and the answers
    /// whose jobs ended. It asks the host only after a receipt or a result that calls for it.</summary>
    public void Settle()
    {
        if (_opened)
        {
            Begin();
        }
        if (!_open)
        {
            return;
        }
        if (_unread)
        {
            ReadDocuments();
        }
        if (_viewsUnread)
        {
            ReadViews();
        }
        TakeResults();
        if (_logs.Count > 0 && _awaited.All(job => job.Ended) && Find(_logs.Dequeue()) is { Lamp: CompileLamp.NotCompiled } log)
        {
            Await(Compile, new { document = log.Id }, null, log, log.Path, true);
        }
    }

    /// <summary>Makes <paramref name="contents"/> the text of an open document. Why not, or null.</summary>
    public string? Write(string document, string contents)
    {
        if (Reason(New, "script") is { } reason)
        {
            return reason;
        }
        var (taken, _, why) = _host.Edit(document, contents);
        _changed = true;
        if (!taken)
        {
            return Plain(why);
        }
        if (Read(document) is { } now)
        {
            Set.Hold(now);
        }
        return null;
    }

    /// <summary>A new script of the session, or why there is none. It is not brought into view.</summary>
    public (Document? Script, string? Why) NewScript()
    {
        Settle();
        return Made("script", null);
    }

    /// <summary>Whether <paramref name="document"/> is open and the host has it at these bytes. Newer ones are taken into the
    /// set.</summary>
    public bool Holds(Document document, string? digest)
    {
        if (!Set.Documents.Contains(document) || Read(document.Id) is not { } now)
        {
            return false;
        }
        if (now.Digest != document.Digest)
        {
            Set.Hold(now);
            _changed = true;
        }
        return now.Digest == digest;
    }

    /// <summary>The solver activated a version of a module of their own (m6e_activate).</summary>
    public void Activated(string module, string digest)
    {
        _versions[module] = digest;
        if (_open)
        {
            _host.ActiveModule(module, digest);
        }
    }

    /// <summary>The main views that the window draws changed: the session's views, and whether they still follow it, are read
    /// again.</summary>
    public void ViewsChanged()
    {
        if (_open)
        {
            ReadServices();
            _viewsUnread = true;
        }
    }

    private void Follow(CommandReceipt receipt)
    {
        if (receipt.Opens)
        {
            Forget();
            _opened = true;
            return;
        }
        // A job's own receipt comes from the job, also when it ended before the call returned.
        if (_sending != null && receipt.Row == _sending && (receipt.Source == "invoke" || receipt.Source == "job" && _awaited.All(one => one.Job != receipt.Job)))
        {
            _receipt = receipt;
        }
        if (receipt.Job is { } job && _awaited.Find(one => one.Job == job && one.Row == receipt.Row) is { } awaited)
        {
            awaited.Ended = true;
            if (!Ran(receipt))
            {
                _awaited.Remove(awaited);
            }
        }
        // Another part of the window may send these rows too, so they are followed whatever sent them.
        if (receipt.Row is not { } row || !Ran(receipt))
        {
            return;
        }
        _unread |= row.StartsWith("file.document.", StringComparison.Ordinal);
        _viewsUnread |= row.StartsWith("view.", StringComparison.Ordinal);
        // A document that takes the name of a closed one is another document.
        if (row == Close && Given(receipt.Args, "document") is { } closed)
        {
            Set.Close(closed, true);
            _changed = true;
        }
        if (row is Start or Stop)
        {
            if (row == Stop && Given(receipt.Args, "recording") is { } ended)
            {
                _recorded.Add(ended);
            }
            _recording = row == Start ? Given(receipt.Args, "name") : null;
            Set.Record(_recording != null);
            _changed = true;
        }
    }

    private static bool Ran(CommandReceipt receipt) => receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    private static string? Given(string? args, string name)
    {
        if (args == null)
        {
            return null;
        }
        using var document = JsonDocument.Parse(args);
        return document.RootElement.TryGetProperty(name, out var given) ? given.GetString() : null;
    }

    private void Closed()
    {
        Forget();
        _opened = false;
    }

    // The session is over: its documents, folder names, jobs and recorder are not the next one's.
    private void Forget()
    {
        _open = _unread = _viewsUnread = false;
        _absent.Clear();
        _names.Clear();
        _off.Clear();
        _recorded.Clear();
        _awaited.Clear();
        _logs.Clear();
        _views.Clear();
        _recording = _sessionFile = null;
        Set.Hold(Array.Empty<HeldDocument>());
        Set.Record(false);
        _changed = true;
    }

    private void Begin()
    {
        _opened = false;
        _open = true;
        _openings++;
        ReadServices();
        if (!_absent.ContainsKey("documents"))
        {
            foreach (var folder in _folders)
            {
                if (Ask(folder, out _) is not { } name)
                {
                    continue;
                }
                if (_given.TryAdd(name, folder) || _given[name] == folder)
                {
                    _names[name] = folder;
                }
                else
                {
                    _off.Add(name);
                }
            }
            _unread = true;
        }
        foreach (var (module, digest) in _versions)
        {
            _host.ActiveModule(module, digest);
        }
        _viewsUnread = true;
        _changed = true;
    }

    private void ReadServices()
    {
        _absent.Clear();
        var (taken, answer, why) = _host.Services();
        if (!taken)
        {
            foreach (var name in new[] { "documents", "recording", "views" })
            {
                _absent[name] = Plain(why);
            }
            return;
        }
        using var document = JsonDocument.Parse(answer);
        foreach (var service in document.RootElement.GetProperty("services").EnumerateObject())
        {
            if (service.Value.ValueKind == JsonValueKind.Object)
            {
                _absent[service.Name] = Plain(service.Value.GetProperty("message").GetString() ?? "");
            }
        }
    }

    private void ReadDocuments()
    {
        _unread = false;
        var (taken, answer, _) = _host.Documents();
        if (!taken)
        {
            return;
        }
        var held = new List<HeldDocument>();
        using var document = JsonDocument.Parse(answer);
        foreach (var row in document.RootElement.GetProperty("documents").EnumerateArray())
        {
            var now = One(row, null);
            // The text is read only when its bytes changed.
            held.Add(Find(now.Id)?.Held is { } had && had.Digest == now.Digest ? now with { Text = had.Text } : Read(now.Id) ?? now);
        }
        Set.Hold(held);
        _sessionFile = document.RootElement.GetProperty("session_file").GetString();
        _changed = true;
    }

    private HeldDocument? Read(string id)
    {
        var (taken, answer, _) = _host.Document(id);
        if (!taken)
        {
            return null;
        }
        using var document = JsonDocument.Parse(answer);
        return One(document.RootElement, document.RootElement.GetProperty("contents").GetString());
    }

    private static HeldDocument One(JsonElement row, string? text) => new(row.GetProperty("document").GetString()!,
        row.GetProperty("kind").GetString() == "log" ? DocumentKind.Log : DocumentKind.Script, row.GetProperty("file").GetString(), text,
        row.GetProperty("sha256").GetString()!, row.GetProperty("dirty").GetBoolean());

    private void ReadViews()
    {
        _viewsUnread = false;
        _views.Clear();
        var (taken, answer, _) = _absent.ContainsKey("views") ? default : _host.Views();
        if (!taken)
        {
            return;
        }
        using var document = JsonDocument.Parse(answer);
        // Global and Local have no source and always stay.
        foreach (var view in document.RootElement.GetProperty("views").EnumerateArray())
        {
            if (view.GetProperty("source").ValueKind != JsonValueKind.Null)
            {
                _views.Add(view.GetProperty("view").GetString()!);
            }
        }
    }

    private Document? Find(string id) => Set.Documents.FirstOrDefault(document => document.Id == id);

    // What a row acts on, and the rest of its argument: the open document that the argument names by its id, or the one shown
    // where it names none. The console echoes a call as id:rest, so a call that is typed again names its document. With no
    // document, the rest is the id that no open document has.
    private (Document? Document, string? Argument) Target(string command, string? argument)
    {
        var text = argument?.Trim() ?? "";
        if (text.Length == 0)
        {
            return (Set.Active, null);
        }
        if (command == SaveAs)
        {
            var colon = Path.IsPathFullyQualified(text.Trim('"')) ? -1 : text.IndexOf(':');
            return colon >= 0 ? Named(text[..colon], text[(colon + 1)..])
                : !IsPath(text) && Find(text) is { } alone ? (alone, null) : (Set.Active, text);
        }
        if (command != Close)
        {
            return Named(text, null);
        }
        var (id, word) = Last(text);
        return text == Discard ? (Set.Active, Discard) : word is Discard or "true" ? Named(id, Discard) : Named(text, null);

        (Document?, string?) Named(string name, string? rest) => Find(name) is { } named ? (named, rest) : (null, name);
    }

    // Why the text of the editor's field is not in the session, before a row that acts on a document or shows another one; or
    // null. A close that discards the script of that text takes the text with it.
    private string? Unwritten(string command, string? argument) =>
        command is not (New or Open or Save or SaveAs or Compile or Close) ? null
        : Field?.HandOver(command == Close && Target(command, argument) is ({ } discarded, Discard) ? discarded : null);

    private static bool IsPath(string text) => text.IndexOfAny(new[] { '/', '\\' }) >= 0;

    // The one open document that a word on the row of tabs names, or null.
    private Document? Tab(string word)
    {
        var name = word.Trim();
        var named = Set.Documents.Where(document => document.Id == name || string.Equals(document.Name, name, StringComparison.OrdinalIgnoreCase)).ToArray();
        return named.Length == 1 ? named[0] : null;
    }

    // A name and the word after its last colon.
    private static (string Name, string Word) Last(string? argument)
    {
        var text = (argument ?? "").Trim();
        var cut = text.LastIndexOf(':');
        return cut < 0 ? (text, "") : (text[..cut], text[(cut + 1)..]);
    }

    // A recording's name and the step after its last colon, or null where no number ends the text.
    private static (string Name, string From)? Step(string? argument)
    {
        var (name, word) = Last(argument);
        return word.Length > 0 && word.All(char.IsAsciiDigit) ? (name, word) : null;
    }
    // An export's format and file: [session:][format:]file. The file's name says the format when the argument does not.
    private static (string Format, string File) Destination(string? argument)
    {
        var file = (argument ?? "").Trim();
        if (file.StartsWith(SessionId + ":", StringComparison.Ordinal))
        {
            file = file[(SessionId.Length + 1)..];
        }
        foreach (var format in new[] { "c600log", "c600", "mpult" })
        {
            if (file.StartsWith(format + ":", StringComparison.Ordinal))
            {
                return (format, file[(format.Length + 1)..]);
            }
        }
        bool Ends(string end) => file.TrimEnd('"').EndsWith(end, StringComparison.OrdinalIgnoreCase);
        return (Ends(".c600.json") || Ends(".c600.json.gz") ? "c600" : Ends(".log") ? "mpult" : "c600log", file);
    }

    // The host's name of a file: a full path opens its folder to the session first; any other goes as it was typed, and the
    // host says what it means. Null: it was refused, and the row says why.
    private string? FileOf(string row, string typed)
    {
        var path = typed.Trim().Trim('"');
        if (!Path.IsPathFullyQualified(path))
        {
            if (!_off.Contains(path.Split('/')[0]))
            {
                return path;
            }
            Tell(row, $"the folder of `{path}` is not open", true);
            return null;
        }
        if (Path.GetDirectoryName(path) is not { Length: > 0 } folder || Path.GetFileName(path) is not { Length: > 0 } file)
        {
            Tell(row, NoPath, true);
            return null;
        }
        if (Ask(folder, out var why) is not { } name)
        {
            Tell(row, why, true);
            return null;
        }
        // The same folder may be typed in two ways, and the host gives it one name: the list keeps the last.
        if (_names.TryGetValue(name, out var before))
        {
            _folders.Remove(before);
        }
        _folders.Remove(folder);
        _folders.Add(folder);
        _names[name] = _given[name] = folder;
        _off.Remove(name);
        return name + "/" + file;
    }

    // Opens a folder to the session: the host's name of it, or null and why.
    private string? Ask(string folder, out string why)
    {
        var (taken, answer, reason) = _host.OpenFolder(folder);
        why = Plain(reason);
        if (!taken)
        {
            return null;
        }
        using var document = JsonDocument.Parse(answer);
        return document.RootElement.GetProperty("folder").GetString();
    }
    // The folder that a file's name stands for now, or null.
    private string? FolderOf(string? file) => file != null && _names.TryGetValue(file.Split('/')[0], out var folder) ? folder : null;

    private (Document? Document, string? Why) Made(string kind, UserEvent? asked)
    {
        var before = Set.Documents;
        if (Send(New, new { kind }, asked).Why is { } why)
        {
            return (null, why);
        }
        Settle();
        return Set.Documents.FirstOrDefault(document => !before.Contains(document)) is { } made ? (made, null) : (null, SessionFeed.OutcomeUnknown);
    }

    private void OpenFile(string argument, UserEvent? asked)
    {
        // A word that is no path names a tab. What a path means is the host's to say.
        if (!IsPath(argument) && Tab(argument) is { } tab)
        {
            Set.Activate(tab.Id);
            Tell(Open, "opened " + tab.Name);
            return;
        }
        var before = Set.Documents;
        if (FileOf(Open, argument) is not { } file || Send(Open, new { file }, asked).Why != null)
        {
            return;
        }
        // Read before the log below is compiled, so that it is compiled at the bytes it has.
        ReadDocuments();
        // The host answers the document, but only a job's answer reaches the window: it is a new one, or else the one, the
        // session among them, whose file has this name. A file may have a second name through another folder.
        var opened = Set.Documents.FirstOrDefault(document => !before.Contains(document))
            ?? Set.Documents.FirstOrDefault(document => document.Path == file) ?? (file == _sessionFile ? Set.Documents[0] : null);
        if (opened == null)
        {
            Tell(Open, OpenAlready, true);
            return;
        }
        Set.Activate(opened.Id);
        if (opened.Kind == DocumentKind.Log)
        {
            _logs.Enqueue(opened.Id);
        }
        Tell(Open, "opened " + opened.Name);
    }
    private void OfDocument(string command, Document document, string? rest, UserEvent? asked)
    {
        if (command == Compile)
        {
            Await(command, new { document = document.Id }, asked, document, document.Path, false);
            return;
        }
        var destination = command == SaveAs ? FileOf(command, rest!) : null;
        if (command == SaveAs && destination == null)
        {
            return;
        }
        object args = destination != null ? new { document = document.Id, destination }
            : command == Close && rest == Discard ? new { document = document.Id, discard = true } : new { document = document.Id };
        if (Send(command, args, asked).Why != null)
        {
            return;
        }
        if (command == Close)
        {
            Field?.Closed(document);
        }
        Settle();
        Tell(command, (command == Close ? "closed " : "saved ") + document.Name);
    }

    // Sends a row. Why: it did not run; else it ran, or runs on as a job. The feed says a refusal from its receipt; a call
    // that did not reach the session has none.
    private (string? Why, ulong? Job, bool Ended) Send(string row, object args, UserEvent? asked)
    {
        (_sending, _receipt) = (row, null);
        try
        {
            var call = _host.Send(row, JsonSerializer.Serialize(args), asked);
            if (call.State == SentState.NotSent)
            {
                var why = Plain(call.Why ?? "");
                Tell(row, why, true);
                return (why, null, true);
            }
            if (call.State == SentState.Running)
            {
                return (null, call.Job, false);
            }
            // A job that ended before the call returned is named by its receipt alone.
            return _receipt is { } receipt && Ran(receipt) ? (null, receipt.Job, true) : (RowWords.Plain(_receipt?.Message) ?? SessionFeed.OutcomeUnknown, null, true);
        }
        finally
        {
            _sending = null;
        }
    }

    private void Await(string row, object args, UserEvent? asked, Document? document, string? file, bool quiet)
    {
        var (digest, folder) = (document?.Digest, FolderOf(file));
        if (Send(row, args, asked) is (null, { } job, var ended))
        {
            _awaited.Add(new Awaited(row, job, document?.Id, digest, file, folder, quiet) { Ended = ended });
        }
    }
    private void TakeResults()
    {
        foreach (var job in _awaited.Where(job => job.Ended).ToArray())
        {
            _awaited.Remove(job);
            if (Newest(job) is not var (command, request, made) || _host.Result(command, request, made) is not (true, var answer, _))
            {
                continue;
            }
            using var document = JsonDocument.Parse(answer);
            var root = document.RootElement;
            // Another job's answer, or none that is kept.
            if (root.ValueKind != JsonValueKind.Object || root.GetProperty("job").GetUInt64() != job.Job || root.GetProperty("value").ValueKind != JsonValueKind.Object)
            {
                continue;
            }
            Take(job, root.GetProperty("value"));
        }
    }

    // The name of an ended job's result. The host keeps the results of earlier sessions too, whose jobs and commands had the
    // same numbers, oldest first. It keeps a result before the job's receipt, so once the receipt is there the last result
    // of that number is this session's; the feed's list may be older than the receipt.
    private (string Command, string Request, string Digest)? Newest(Awaited job)
    {
        if (_host.Jobs() is not (true, var answer, _))
        {
            return null;
        }
        using var document = JsonDocument.Parse(answer);
        (string, string, string)? newest = null;
        foreach (var one in document.RootElement.GetProperty("results").EnumerateArray())
        {
            if (one.GetProperty("owner").GetString() == SessionId && one.GetProperty("job").GetUInt64() == job.Job && one.GetProperty("row").GetString() == job.Row)
            {
                newest = (one.GetProperty("command").GetString()!, one.GetProperty("request").GetString()!, one.GetProperty("digest").GetString()!);
            }
        }
        return newest;
    }

    // One answer. It is of the session that is open, because an opening forgets the jobs it awaited.
    private void Take(Awaited job, JsonElement value)
    {
        if (job.Folder != FolderOf(job.File))
        {
            return;
        }
        if (job.Row == Export)
        {
            Tell(job.Row, "saved " + Path.GetFileName(job.File));
            return;
        }
        var (problems, gates) = Problems(value);
        if (job.Row == Check)
        {
            if (value.GetProperty("file").GetString() == job.File)
            {
                var found = problems.Concat(gates.Select(gate => gate.Detail)).FirstOrDefault() ?? CompileLamp.Clean.Word();
                // The file may have changed since its check read it.
                Tell(job.Row, job.File + " as read · " + found);
            }
            return;
        }
        var digest = value.GetProperty("sha256").GetString()!;
        if (digest != job.Digest || value.GetProperty("document").GetString() != job.Document || !Set.Compiled(job.Document!, digest, problems, gates, value.GetProperty("state").GetString()))
        {
            return;
        }
        _changed = true;
        if (!job.Quiet)
        {
            var compiled = Find(job.Document!)!;
            Tell(job.Row, (compiled == Set.Active ? "" : (compiled.Path ?? compiled.Name) + " · ") + compiled.Lamp.Word());
        }
    }

    // The host's problems: those of a log name the check that found them. An answer that did not pass says so even when it
    // names none.
    private static (IReadOnlyList<string> Problems, IReadOnlyList<LogGate> Gates) Problems(JsonElement value)
    {
        var problems = new List<string>();
        var gates = new List<LogGate>();
        foreach (var problem in value.GetProperty("problems").EnumerateArray())
        {
            var message = Plain(problem.GetProperty("message").GetString() ?? "");
            if (problem.TryGetProperty("gate", out var gate))
            {
                gates.Add(new LogGate(gate.GetString()!, false, message));
            }
            else
            {
                problems.Add(message);
            }
        }
        if (problems.Count + gates.Count == 0 && !value.GetProperty("passed").GetBoolean())
        {
            problems.Add(CompileLamp.Problems.Word());
        }
        return (problems, gates);
    }

    private static string Plain(string why) => Code.Replace(why, "");

    private void Tell(string row, string words, bool refused = false) => Safe.Raise(Said, refused ? row : null, words);
}

/// <summary>The editor's code field: what it has now, how it takes a text, and what it shows with no script open.</summary>
internal sealed record CodeText(Func<string> Typed, Action<string> Show, string Empty);

/// <summary>
/// The editor's code field as an open script of the session: its text comes from the session's store and each change goes
/// there, so that unsaved text is the store's and not the field's alone. The field shows the script that the window shows,
/// and keeps it while a log or the session is shown. With none open, the first change makes one.
/// A change belongs to the session, the open script and the bytes that the field showed when it was typed. It counts as
/// unsaved until the session has it, and it never goes into another script by itself: where one of the three is no longer
/// true, it becomes a new script of its own session.
/// </summary>
internal sealed class ScriptField
{
    private const string Unnamed = "Untitled script";

    // A change that the session does not have yet. From: the script it was typed in, once it goes into one of its own.
    private sealed class Change
    {
        public string Text = "";
        public string? Session, Digest, From;
        public Document? Script;
        public bool Taken;
    }

    private readonly SessionServices _services;
    private readonly CodeText _field;
    // The changes of sessions that are not open.
    private readonly List<Change> _kept = new();
    private Change? _waiting;
    // What the field shows: the script at these bytes, of this session, and its text as the field has it.
    private Document? _shown;
    private string? _digest, _session;
    private string _text;
    private int _opening;

    public ScriptField(SessionServices services, CodeText field)
    {
        // What the solver typed before the session's services were there is a change of the text that the field began with.
        (_services, _field, _text) = (services, field, field.Empty);
        services.Field = this;
    }

    /// <summary>One step. <paramref name="edited"/>: the solver changed the field since the last one. The answer is what became
    /// of a change that is not in the script it was typed in, or null. A change that was refused is tried again when it
    /// changes, when a session opens or when <see cref="HandOver"/> asks.</summary>
    public string? Follow(bool edited)
    {
        string? why = null;
        if (edited || _opening != _services.Opening || _waiting == null && Due().Changed)
        {
            why = HandOver();
            foreach (var change in _kept.Where(change => change.Session == _services.Session).ToArray())
            {
                why = Give(change) ?? why;
                if (change.Taken)
                {
                    _kept.Remove(change);
                }
            }
        }
        if (_waiting != null)
        {
            return why;
        }
        if (Due() is (var script, true))
        {
            Show(script);
        }
        _session = _services.Session;
        return why;
    }

    /// <summary>Gives the session the text of the field, where the solver changed it. Why the session does not have it in the
    /// script that the field showed, or null. A change of the script <paramref name="discarded"/> stays where it is.</summary>
    public string? HandOver(Document? discarded = null)
    {
        Read();
        _services.Settle();
        _opening = _services.Opening;
        if (_waiting is not { } change || discarded != null && change.Script == discarded)
        {
            return null;
        }
        if (change.Session != null && change.Session != _services.Session)
        {
            (_waiting, change.From, change.Script) = (null, change.Script?.Name ?? change.From ?? Unnamed, null);
            _kept.Add(change);
            Show(null);
            return $"the text typed in {change.From} waits for its session";
        }
        var why = Give(change);
        if (change.Taken)
        {
            (_waiting, _shown, _digest, _session) = (null, change.Script, change.Script!.Digest, _services.Session);
            // The field shows the script of the window, and the solver goes on in the text they typed.
            if (change.From != null && _services.Set.Active.Kind == DocumentKind.Script)
            {
                _services.Set.Activate(change.Script.Id);
            }
        }
        return why;
    }

    /// <summary>The solver closed a document, and discarded the change of its text that the session did not have.</summary>
    public void Closed(Document document)
    {
        if (_waiting?.Script == document)
        {
            _waiting = null;
        }
    }

    /// <summary>The changes that no open document has: of a script that was refused, or that was closed, or of an earlier
    /// session.</summary>
    public IReadOnlyList<Document> Apart()
    {
        Read();
        var open = _services.Set.Documents;
        return (_waiting is { } waiting ? _kept.Append(waiting) : _kept).Where(change => change.Script == null || !open.Contains(change.Script))
            .Select(change => new Document("", DocumentKind.Script, change.Script?.Name ?? change.From ?? Unnamed) { Waiting = change.Text }).ToArray();
    }

    // Takes a change of the field, which is of what the field shows.
    private void Read()
    {
        var text = _field.Typed();
        if (text == _text)
        {
            return;
        }
        _text = text;
        _waiting ??= new Change { Session = _session, Script = _shown, Digest = _digest };
        _waiting.Text = text;
        if (_waiting.Script is { } script)
        {
            script.Waiting = Lines(script, text);
        }
        else if (_waiting.From == null && text == _field.Empty)
        {
            _waiting = null;
        }
    }

    private string? Give(Change change)
    {
        if (_services.Reason("file.document.new", "script") is { } reason)
        {
            return reason;
        }
        if (change.Script is { } shown && !_services.Holds(shown, change.Digest))
        {
            (shown.Waiting, change.From, change.Script) = (null, shown.Name, null);
        }
        if (change.Script == null)
        {
            var (made, refused) = _services.NewScript();
            if (made == null)
            {
                return refused;
            }
            (change.Script, change.Digest) = (made, made.Digest);
        }
        var script = change.Script;
        script.Waiting = Lines(script, change.Text);
        if (_services.Write(script.Id, script.Waiting) is { } why)
        {
            return why;
        }
        script.Waiting = null;
        change.Taken = true;
        return change.From is { } from ? $"the text typed in {from} is in {script.Name}" : null;
    }

    // A text field has one form of line end; the file keeps its own.
    private static string Lines(Document script, string text) =>
        script.Held?.Text?.Contains("\r\n", StringComparison.Ordinal) == true ? text.Replace("\n", "\r\n", StringComparison.Ordinal) : text;

    // The script that the field has to show, and whether that is another text than it shows.
    private (Document? Script, bool Changed) Due()
    {
        var set = _services.Set;
        var script = set.Active is { Kind: DocumentKind.Script, Held.Text: not null } active ? active
            : _shown != null && set.Documents.Contains(_shown) ? _shown : null;
        return (script, script != _shown || script?.Digest != _digest);
    }

    private void Show(Document? script)
    {
        (_shown, _digest, _session) = (script, script?.Digest, _services.Session);
        _field.Show(script?.Text ?? _field.Empty);
        // As the field has it, which is with its own line ends.
        _text = _field.Typed();
    }
}