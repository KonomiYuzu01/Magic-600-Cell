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
    public const string NoPath = "give a path", NoName = "give the recording a name", NoTarget = "choose draft or source";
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
    private readonly List<Awaited> _awaited = new();
    // The logs just opened: a log is compiled once when it opens.
    private readonly Queue<string> _logs = new();
    private readonly HashSet<string> _views = new(StringComparer.Ordinal);
    private bool _open, _opened, _unread, _viewsUnread, _changed;
    private string? _sending, _recording;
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

    /// <summary>The open documents with text that is in no file.</summary>
    public IReadOnlyList<Document> Unsaved => Set.Documents.Where(document => document.Dirty).ToArray();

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
                return string.IsNullOrWhiteSpace(argument) ? NoName : null;
            case Stop:
                return string.IsNullOrWhiteSpace(argument) && _recording == null ? Document.NotRecording : null;
            case Play:
                return string.IsNullOrWhiteSpace(argument) ? NoName : null;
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
        // The store saves the session's own log too, which a set with a store of its own does not.
        return document.Kind == DocumentKind.Session && command is Save or SaveAs
            ? command == SaveAs && string.IsNullOrWhiteSpace(rest) ? NoPath : null
            : Set.Unavailable(document, command, rest);
    }

    /// <summary>Whether the open row's argument names no file but matches open documents: the window then opens its
    /// searchable list with it.</summary>
    public bool Searches(string? argument) =>
        !string.IsNullOrWhiteSpace(argument) && argument.IndexOfAny(new[] { '/', '\\' }) < 0 && Set.Named(argument) == null && Set.Search(argument).Count > 0;

    /// <summary>Runs a row, or says why it cannot run. A refusal of the host is said from its receipt.</summary>
    public void Run(string command, string? argument, UserEvent? asked)
    {
        // A program may have changed the documents since the row was offered.
        Settle();
        if (Reason(command, argument) is { } why)
        {
            Tell(command, why, true);
            return;
        }
        switch (command)
        {
            case New:
                if (Made(argument!, asked) is { } made)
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
                OfDocument(command, document, rest, asked);
                break;
            case Check:
                if (FileOf(string.IsNullOrWhiteSpace(argument) ? Set.Active.Path! : argument) is { } read)
                {
                    Await(command, new { file = read }, asked, null, read, false);
                }
                break;
            case Export:
                var (format, typed) = Destination(argument);
                if (FileOf(typed) is { } written)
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
                var (recording, step) = Last(argument);
                Send(command, ulong.TryParse(step, out var from) ? (object)new { recording, from } : new { recording = argument!.Trim() }, asked);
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
        if (!taken)
        {
            return Plain(why);
        }
        if (Read(document) is { } now)
        {
            Set.Hold(now);
        }
        _changed = true;
        return null;
    }

    /// <summary>A new script of the session, or null when the host refused it. It is not brought into view.</summary>
    public Document? NewScript()
    {
        Settle();
        return Made("script", null);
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
        if (_sending != null && receipt.Row == _sending && receipt.Source == "invoke")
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
        // A program may send these rows too, so they are followed whatever sent them.
        if (receipt.Row is not { } row || !Ran(receipt))
        {
            return;
        }
        _unread |= row.StartsWith("file.document.", StringComparison.Ordinal);
        _viewsUnread |= row.StartsWith("view.", StringComparison.Ordinal);
        if (row is Start or Stop)
        {
            _recording = row == Start ? Name(receipt.Args) : null;
            Set.Record(_recording != null);
            _changed = true;
        }
    }

    private static bool Ran(CommandReceipt receipt) => receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    private static string? Name(string? args)
    {
        if (args == null)
        {
            return null;
        }
        using var document = JsonDocument.Parse(args);
        return document.RootElement.TryGetProperty("name", out var name) ? name.GetString() : null;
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
        _awaited.Clear();
        _logs.Clear();
        _views.Clear();
        _recording = null;
        Set.Hold(Array.Empty<HeldDocument>());
        Set.Record(false);
        _changed = true;
    }

    private void Begin()
    {
        _opened = false;
        _open = true;
        ReadServices();
        if (!_absent.ContainsKey("documents"))
        {
            foreach (var folder in _folders)
            {
                Grant(folder, out _);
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

    // What a row acts on: the open document that its argument names first, by its id, or the one shown; and the rest of the
    // argument. The console echoes a call as id:rest, so a call that is typed again names its document.
    private (Document Document, string? Argument) Target(string command, string? argument)
    {
        if (argument == null)
        {
            return (Set.Active, null);
        }
        var cut = argument.IndexOf(':');
        if (Find(cut < 0 ? argument : argument[..cut]) is { } named)
        {
            var rest = cut < 0 ? null : argument[(cut + 1)..];
            return (named, command == Close && rest == "true" ? Discard : rest);
        }
        return (Set.Active, argument);
    }

    // A name and the word after its last colon.
    private static (string Name, string Word) Last(string? argument)
    {
        var text = (argument ?? "").Trim();
        var cut = text.LastIndexOf(':');
        return cut < 0 ? (text, "") : (text[..cut], text[(cut + 1)..]);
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

    // The host's name of a file: a full path opens its folder to the session first; any other is folder/path already.
    private string? FileOf(string typed)
    {
        var path = typed.Trim().Trim('"');
        if (!Path.IsPathFullyQualified(path))
        {
            return path.Replace('\\', '/');
        }
        if (Path.GetDirectoryName(path) is not { Length: > 0 } folder || Path.GetFileName(path) is not { Length: > 0 } name)
        {
            Tell(Open, NoPath, true);
            return null;
        }
        if (Grant(folder, out var why) is { } granted)
        {
            return granted + "/" + name;
        }
        Tell(Open, why, true);
        return null;
    }

    private string? Grant(string folder, out string why)
    {
        var (taken, answer, reason) = _host.OpenFolder(folder);
        why = Plain(reason);
        if (!taken)
        {
            return null;
        }
        using var document = JsonDocument.Parse(answer);
        var name = document.RootElement.GetProperty("folder").GetString()!;
        _names[name] = folder;
        if (!_folders.Contains(folder))
        {
            _folders.Add(folder);
        }
        return name;
    }

    // The folder that a file's name stands for now, or null.
    private string? FolderOf(string? file) => file != null && _names.TryGetValue(file.Split('/')[0], out var folder) ? folder : null;

    private Document? Made(string kind, UserEvent? asked)
    {
        var before = Set.Documents.Select(document => document.Id).ToHashSet();
        if (!Send(New, new { kind }, asked).Sent)
        {
            return null;
        }
        Settle();
        return Set.Documents.FirstOrDefault(document => !before.Contains(document.Id));
    }

    private void OpenFile(string argument, UserEvent? asked)
    {
        if (Set.Named(argument) is { } already)
        {
            Set.Activate(already.Id);
            Tell(Open, "opened " + already.Name);
            return;
        }
        if (FileOf(argument) is not { } file || !Send(Open, new { file }, asked).Sent)
        {
            return;
        }
        // Read before the log below is compiled, so that it is compiled at the bytes it has.
        ReadDocuments();
        if (Find(file) is not { } opened)
        {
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
        var destination = command == SaveAs ? FileOf(rest!) : null;
        if (command == SaveAs && destination == null)
        {
            return;
        }
        object args = destination != null ? new { document = document.Id, destination }
            : command == Close && rest == Discard ? new { document = document.Id, discard = true } : new { document = document.Id };
        if (!Send(command, args, asked).Sent)
        {
            return;
        }
        Settle();
        Tell(command, (command == Close ? "closed " : "saved ") + document.Name);
    }

    // Sends a row. Sent: it ran, or runs on as a job. The feed says a refusal from its receipt; a call that did not reach the
    // session has none.
    private (bool Sent, ulong? Job, bool Ended) Send(string row, object args, UserEvent? asked)
    {
        (_sending, _receipt) = (row, null);
        try
        {
            var call = _host.Send(row, JsonSerializer.Serialize(args), asked);
            if (call.State == SentState.NotSent)
            {
                Tell(row, Plain(call.Why ?? ""), true);
                return (false, null, true);
            }
            // A job that ended before the call returned is named by its receipt alone.
            return call.State == SentState.Running ? (true, call.Job, false) : (_receipt is { } receipt && Ran(receipt), _receipt?.Job, true);
        }
        finally
        {
            _sending = null;
        }
    }

    private void Await(string row, object args, UserEvent? asked, Document? document, string? file, bool quiet)
    {
        var (digest, folder) = (document?.Digest, FolderOf(file));
        if (Send(row, args, asked) is (true, { } job, var ended))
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
                Tell(job.Row, Path.GetFileName(job.File) + " · " + found);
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
            Tell(job.Row, Find(job.Document!)!.Lamp.Word());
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

/// <summary>
/// The editor's code field as an open script of the session: its text comes from the session's store and each change goes
/// there, so that unsaved text is the store's and not the field's alone. The field shows the script that the window shows,
/// and keeps it while a log or the session is shown. With none open, the first change makes one.
/// </summary>
internal sealed class ScriptField
{
    private readonly SessionServices _services;
    private string? _shown, _digest, _waiting;

    public ScriptField(SessionServices services) => _services = services;

    /// <summary>One step. <paramref name="edited"/> is the field's text when the solver changed it, else null;
    /// <paramref name="empty"/> is what the field shows with no script open. The answer is the text the field must take, or
    /// null to leave it, and why a change did not reach the session.</summary>
    public (string? Text, string? Why) Follow(string? edited, string empty)
    {
        string? why = null;
        _waiting = edited ?? _waiting;
        if (_waiting is { } text)
        {
            // Without a session or its documents the change waits in the field, and the reason is said once.
            if (_services.Reason("file.document.new", "script") is { } reason)
            {
                return (null, edited == null ? null : reason);
            }
            _waiting = null;
            if ((Shown() ?? _services.NewScript()) is not { } script)
            {
                return (null, null);
            }
            // A text field has one form of line end; the file keeps its own.
            why = _services.Write(script.Id, script.Text.Contains("\r\n", StringComparison.Ordinal) ? text.ReplaceLineEndings("\r\n") : text);
            _shown = script.Id;
            _digest = Shown()?.Digest;
        }
        var active = _services.Set.Active;
        if ((active is { Kind: DocumentKind.Script, Held.Text: not null } ? active : Shown()) is not { } now)
        {
            var closed = _shown != null;
            _shown = _digest = null;
            return (closed ? empty : null, why);
        }
        if (now.Id == _shown && now.Digest == _digest)
        {
            return (null, why);
        }
        (_shown, _digest) = (now.Id, now.Digest);
        return (now.Text, why);
    }

    private Document? Shown() => _services.Set.Documents.FirstOrDefault(document => document.Id == _shown);
}
