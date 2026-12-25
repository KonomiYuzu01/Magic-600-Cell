using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What <see cref="SessionServices"/> asks of the host: the exports of renderer/bridge/host/src/services.rs, the value
/// of a finished job (m6h_job_result), and a row's send. A call that was not taken gives its reason. The rules are behind it, so
/// they are tested without a host (tools/looklab/tests/K2P3Tests.cs), and <see cref="ServiceAnswers"/> reads what it answers.</summary>
internal interface IServiceHost
{
    /// <summary>Answers the keys on their way, one of which may open another session, and takes the receipts: why it did not, or
    /// null. Every call below answers them too, and its caller learns nothing of it. So this goes before each one, and
    /// nothing comes between the two.</summary>
    string? Prepare();
    (bool Taken, string Answer, string Why) Services();
    (bool Taken, string Answer, string Why) OpenFolder(string folder);
    (bool Taken, string Answer, string Why) Documents();
    (bool Taken, string Answer, string Why) Document(string document);
    (bool Taken, string Answer, string Why) Edit(string document, string contents);
    (bool Taken, string Answer, string Why) ActiveModule(string module, string digest);
    (bool Taken, string Answer, string Why) Views();
    (bool Taken, string Answer, string Why) Result(string command, string request, string digest);
    SentCall Send(string row, string args, UserEvent? asked);
}

/// <summary>
/// The session's documents, recorder and views in the window (K2 wiring package P3). The host holds them; this keeps the
/// window's <see cref="DocumentSet"/> equal to the session's store, sends the rows, and takes the answers of compile, check
/// and export when their jobs end. No call here waits for a job.
///
/// What the solver asks for is of the session, the document and the text that the window shows at that moment (<see cref="Act"/>).
/// Every call of the host goes through <see cref="Fence"/>, so none reaches a session that was opened since. A row acts on the
/// document that its own answer names, and the texts that the solver typed go to the session before a row that takes them
/// (<see cref="Ready"/>). They are <see cref="PendingTexts"/>'s, and only <see cref="Adopt"/> gives them to the session.
/// </summary>
internal sealed class SessionServices
{
    private const string New = "file.document.new", Open = "file.document.open", Save = "file.document.save",
        SaveAs = "file.document.save_as", Compile = "file.document.compile", Close = "file.document.close",
        Export = "file.log.export", Check = "file.log.check",
        Start = "recording.start", Stop = "recording.stop", Play = RecordingCall.Row, Convert = "recording.convert",
        OpenView = "view.open", CloseView = "view.close", Exit = "app.exit";
    private const string Discard = "discard";
    private const int LongestPause = 64;
    // How long the solver has had the words of a leave before leaving again is their answer to them, in seconds. A double
    // click on the window's close is no answer.
    private const double Reads = 1;
    /// <summary>The live session's name among the documents.</summary>
    public const string SessionId = "session";
    public const string NoPath = "give a path", NoName = "give the recording a name", NoTarget = "choose draft or source",
        OtherSession = "another session is open now", Changed = "the session changed meanwhile";

    /// <summary>The store and the compiler of the window's document set outside sample mode. The host reads, writes and
    /// compiles, so nothing is read here, and a write or a compile that came here would be a mistake.</summary>
    private sealed class HostsOwn : IDocumentStore, IDocumentCompiler
    {
        public byte[]? Read(string path) => null;
        public void Write(string path, byte[] bytes) => throw new InvalidOperationException("the session writes its documents");
        public CompileResult Script(int number, string digest, string text) => throw new InvalidOperationException("the session compiles its documents");
        public CompileResult Log(int number, string digest, string text) => Script(number, digest, text);
    }

    // Where the session was: the opening, and a number that rises with each opening, each close and each receipt that was lost.
    private readonly record struct Mark(long Stamp, Opening? Of);

    // What became of a row. Why: it did not do what was asked. Said: the solver has been told that already.
    private readonly record struct Did(string? Why, bool Said = false, SentCall? Call = null, ToldDocument? Told = null);

    // A job of this opening whose answer is awaited, and what it was asked for: the document and its bytes, or the file and the
    // folder that its name stood for. Quiet: the window asked, not the solver. End: its last receipt, which names the answer.
    private sealed record Awaited(string Row, ulong Job, Document? Document, string? Digest, string? File, string? Folder, string? Format, bool Quiet)
    {
        public CommandReceipt? End { get; set; }
    }

    // A folder that the solver opened, as they spelled it last, and its name in the open session, or null where it did not open.
    private sealed class Grant
    {
        public required string Folder { get; set; }
        public string? Name { get; set; }
    }

    private readonly SessionFeed _feed;
    private readonly IServiceHost _host;
    private readonly Dictionary<string, string> _absent = new(StringComparer.Ordinal);
    // The folders the solver opened, in the order of their first opening, and the modules' active versions: a session starts
    // with none, so each opening gets them again. The host gives the names in that order, so a folder keeps its place.
    private readonly List<Grant> _grants = new();
    private readonly Dictionary<string, string> _versions = new(StringComparer.Ordinal);
    // The folder that each name was last given for, in any session. A name that the host gives to another folder at an
    // opening is off until the solver opens that folder again.
    private readonly Dictionary<string, Grant> _given = new(StringComparer.Ordinal);
    private readonly HashSet<string> _off = new(StringComparer.Ordinal);
    private readonly List<Awaited> _awaited = new();
    // The logs just opened: a log is compiled once when it opens.
    private readonly Queue<Document> _logs = new();
    private readonly HashSet<string> _views = new(StringComparer.Ordinal);
    // The ids of the documents that were closed in this opening.
    private readonly HashSet<string> _closed = new(StringComparer.Ordinal);
    private IReadOnlyList<ToldRecording>? _recordings;
    private string? _recording;
    private ScriptField? _field;

    private Opening? _at;
    private long _stamp, _seen;
    // What of the session is still to be read, and why the last reading of the documents failed. The next one waits for as many
    // steps as _waits says, unless a row needs it.
    private bool _begin, _first, _unread, _viewsUnread, _gap, _changed;
    private string? _refused;
    private int _pause, _waits;
    // The document that a row opened, which comes into view once the session's documents are read.
    private (string Document, string Instance)? _wanted;
    // The text that goes with the document that is being closed: this one and no newer.
    private (PendingText Text, long Revision)? _discarding;
    // What the solver was told that a leave does not keep, of which texts, and when.
    private (string Words, string Texts, double At)? _left;

    public SessionServices(DocumentSet set, PendingTexts texts, SessionFeed feed, IServiceHost host)
    {
        (Set, Texts, _feed, _host) = (set, texts, feed, host);
        _seen = (long)feed.Latest;
        Forget();
        if (feed.Last is { } last)
        {
            Enter(ServiceAnswers.Of(last));
        }
        feed.Received += Follow;
        feed.Closed += Closed;
    }

    /// <summary>The set that <see cref="Set"/> starts as: the session alone, whose recorder is off. A document's text is what the
    /// solver typed over it, for as long as <paramref name="texts"/> has that.</summary>
    public static DocumentSet Documents(PendingTexts texts)
    {
        var own = new HostsOwn();
        var set = new DocumentSet(own, own) { Pending = document => texts.Of(document)?.Text };
        set.Record(false);
        return set;
    }

    /// <summary>The open documents of the session's store, as the window shows them.</summary>
    public DocumentSet Set { get; }

    /// <summary>What the solver typed that the session has not said it has.</summary>
    public PendingTexts Texts { get; }

    /// <summary>The editor's code field, or null without one. What was typed in it stays when it goes.</summary>
    public ScriptField? Field
    {
        get => _field;
        set
        {
            _field?.Capture();
            _field = value;
        }
    }

    /// <summary>The open documents with text that is in no file, then the texts that no open document has.</summary>
    public IReadOnlyList<Document> Unsaved => Texts.Unsaved(Set);

    /// <summary>The opening of the session, or null while none is open.</summary>
    public Opening? At => _at;

    /// <summary>Why the session's documents could not be read, for as long as that is so. What the window shows of them may then
    /// be older than they are.</summary>
    public string? Unread => _refused;

    /// <summary>Whether this opening of the session had a document with this id, which was closed, and has none now.</summary>
    public bool HasClosed(string id) => _closed.Contains(id) && Find(id) == null;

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
        if (Absent(command) is { } absent)
        {
            return absent;
        }
        if (!OnDocument(command))
        {
            return Refuses(command, argument, null);
        }
        var (document, rest) = Target(command, argument);
        return document == null ? $"no open document `{rest}`" : Refuses(command, rest, document);
    }

    // The session, or the service that the row needs, is not there.
    private string? Absent(string command) => _at == null ? SessionRows.NoSession
        : _absent.GetValueOrDefault(command.StartsWith("recording.", StringComparison.Ordinal) ? "recording" : command.StartsWith("view.", StringComparison.Ordinal) ? "views" : "documents");

    private static bool OnDocument(string command) => command is Save or SaveAs or Compile or Close;

    private string? Refuses(string command, string? argument, Document? document)
    {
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
                return string.IsNullOrWhiteSpace(argument) ? NoName : RecordingCall.Read(argument, out var unclear) == null ? unclear : null;
            case Convert:
                var (name, target) = Last(argument);
                return name.Length == 0 ? NoName : target is "draft" or "source" ? null : NoTarget;
            // The renderer has no surface for a further view; one that a program opened can be closed.
            case OpenView:
                return RowWords.NotBuilt;
            case CloseView:
                return argument != null && _views.Contains(argument.Trim()) ? null : RowWords.NotBuilt;
            // The host says whether a path is free. Its store saves the session's own log too, which a set with a store of its
            // own does not.
            case SaveAs:
                return string.IsNullOrWhiteSpace(argument) ? NoPath : null;
            case Save when document!.Kind == DocumentKind.Session:
                return null;
            default:
                return document != null ? Set.Unavailable(document, command, argument) : Set.Unavailable(command, argument);
        }
    }

    /// <summary>Whether the open row's argument names no file but matches open documents: the window then opens its
    /// searchable list with it.</summary>
    public bool Searches(string? argument) =>
        !string.IsNullOrWhiteSpace(argument) && !IsPath(argument) && Tab(argument) == null && Set.Search(argument).Count > 0;

    /// <summary>Runs a row, or says why it does not run. A refusal of the host is said from its receipt.</summary>
    public void Run(string command, string? argument, UserEvent? asked)
    {
        if (Act(command, argument, asked) is { Why: { } why, Said: false })
        {
            Tell(command, why, true);
        }
        Settle();
        Field?.Bind();
        _changed = true;
    }

    /// <summary>Runs one of the rows of a document, for a part of the window that needs the outcome: why it did not do what was
    /// asked, or null.</summary>
    public string? Done(string command, string argument, UserEvent? asked)
    {
        var why = Act(command, argument, asked).Why;
        Settle();
        Field?.Bind();
        _changed = true;
        return why;
    }

    /// <summary>Shows another open document. Why not, or null: the session must have what was typed first.</summary>
    public string? Select(string id)
    {
        var mark = Now;
        var target = Find(id);
        Field?.Capture();
        if ((Texts.All.Any(Here) ? Fence(mark) ?? Refresh(true) ?? Ready(mark, _ => true, null) : null) is { } why)
        {
            return why;
        }
        if (target == null || !Set.Documents.Contains(target))
        {
            return target == null ? $"no open document `{id}`" : Gone(target);
        }
        _wanted = null;
        Set.Activate(id);
        Field?.Bind();
        _changed = true;
        return null;
    }

    /// <summary>Gives the session every text that the solver typed in its solve. Why it does not have one, or null: what was to
    /// follow, such as a close or another document or session, then does not.</summary>
    public string? HandOver()
    {
        Field?.Capture();
        if (!Texts.All.Any(Here))
        {
            return null;
        }
        var mark = Now;
        return _at == null ? SessionRows.NoSession : Fence(mark) ?? Refresh(true) ?? Ready(mark, _ => true, null);
    }

    /// <summary>The solver leaves: the session gets what they typed, and writes itself with every unsaved document into its log,
    /// from where its next opening brings them back (app.exit). The answer is what the solver has to know first, or null where
    /// they can go. Leaving again, once they had the words, says that what the words name may stay behind: only the session's
    /// journal is certain then.</summary>
    /// <param name="now">The time, in seconds.</param>
    public string? Leave(UserEvent asked, double now)
    {
        var held = HandOver();
        // Without its documents the session writes no log, and has none that is unsaved.
        var did = _at == null || Refresh(true) == null && Absent(New) != null ? default : Send(Now, Exit, new { }, asked);
        var told = did.Why == null ? ServiceAnswers.Exited(did.Call?.Receipt) : null;
        if (did is { Why: null, Call: not null } && told == null)
        {
            did = Unknown();
        }
        // A text that the session does not have is in no log, and neither is any other where none was written.
        var left = Unsaved.Where(document => did.Why != null || document.Held == null || document.Typed != null).ToArray();
        var closed = left.Any(document => Texts.Named(document.Id) is { Solve: { } solve } && solve != _at?.Session);
        var why = new[] { held, did.Why, told?.Unwritten is { } file ? $"`{file}` was not written: {told.Why}" : null, closed ? SolveTexts.OfAClosedSolve : null }.Where(one => one != null).Distinct().ToList();
        if (left.Length == 0 && why.Count == 0)
        {
            _left = null;
            return null;
        }
        if (left.Length > 0)
        {
            why.Insert(0, "not kept: " + string.Join(", ", left.Select(document => document.Name)));
        }
        var words = string.Join(" · ", why.Append(left.Length > 0 ? "close again to leave without it" : "close again to leave"));
        var texts = string.Join('\n', left.Select(document => (document.Id, document.Held?.Instance, document.Held?.Edit, Texts.Of(document)?.Revision ?? Texts.Named(document.Id)?.Revision)).Prepend(($"{_at}", null, null, null)));
        if (_left is not { } before || (before.Words, before.Texts) != (words, texts))
        {
            _left = (words, texts, now);
            return words;
        }
        return now - before.At < Reads ? words : null;
    }

    /// <summary>Gives the session each text of its solve that it was not offered yet: once for each change of the text and each
    /// opening, so that a text that was refused is not offered at every step. Why it does not have one, or null.</summary>
    public string? Try()
    {
        // What the texts go over is known once the documents are.
        if (_begin)
        {
            return null;
        }
        string? why = null;
        foreach (var text in Texts.All.Where(text => Here(text) && !text.Unanswered && text.Tried != (text.Revision, _stamp)).ToArray())
        {
            why = Adopt(text, Now) ?? why;
        }
        return why;
    }

    /// <summary>One step of the window: a new session's services, the documents that a command changed, and the answers
    /// whose jobs ended. It asks the host only after a receipt or a result that calls for it.</summary>
    public void Settle()
    {
        if (_at == null)
        {
            return;
        }
        Refresh(false);
        TakeResults();
        if (_unread || _begin)
        {
            return;
        }
        if (_logs.Count > 0 && _awaited.Count == 0 && _logs.Dequeue() is { Lamp: CompileLamp.NotCompiled } log && Set.Documents.Contains(log))
        {
            Await(Now, Compile, new { document = log.Id }, null, log, log.Path, null, true);
        }
        // The editor's field does this, and says what came of it in its own place.
        if (Field == null && Try() is { } why)
        {
            Tell(New, why, true);
        }
    }

    /// <summary>The solver activated a version of a module of their own (m6e_activate).</summary>
    public void Activated(string module, string digest)
    {
        _versions[module] = digest;
        if (_at != null)
        {
            Ask(Now, () => _host.ActiveModule(module, digest));
            // Whether a recording plays depends on it.
            _unread = true;
        }
    }

    /// <summary>The main views that the window draws changed: the session's views, and whether they still follow it, are read
    /// again.</summary>
    public void ViewsChanged()
    {
        if (_at != null)
        {
            ReadServices(Now);
            _viewsUnread = true;
        }
    }

    // The receipts.

    private void Follow(CommandReceipt receipt)
    {
        var of = ServiceAnswers.Of(receipt);
        var lost = _seen > 0 && receipt.Sequence != _seen + 1;
        _seen = receipt.Sequence;
        if (receipt.Opens || _at != of)
        {
            Retire();
            Enter(of);
        }
        else if (lost)
        {
            // What the lost ones did is not known, so all of it is read again.
            _stamp++;
            _unread = _viewsUnread = _gap = true;
        }
        if (receipt.Opens)
        {
            return;
        }
        if (receipt.Job is { } job && _awaited.Find(one => one.Job == job && one.Row == receipt.Row) is { } awaited)
        {
            awaited.End = receipt;
            if (!Ran(receipt))
            {
                _awaited.Remove(awaited);
            }
        }
        // Another part of the window may send these rows too, so they are followed whatever sent them.
        if (receipt.Row is not { } row || !Ran(receipt) && receipt.Outcome != CommandOutcome.Unknown)
        {
            return;
        }
        _unread |= row.StartsWith("file.document.", StringComparison.Ordinal) && row != Compile || row.StartsWith("recording.", StringComparison.Ordinal);
        _viewsUnread |= row.StartsWith("view.", StringComparison.Ordinal);
        if (!Ran(receipt))
        {
            return;
        }
        if (row == Close && ServiceAnswers.Outcome(receipt) is { } closed)
        {
            Went(closed);
        }
        if (row is Start or Stop)
        {
            _recording = row == Start ? ServiceAnswers.Given(receipt, "name") : null;
            Set.Record(_recording != null);
            _changed = true;
        }
    }

    // A document closed: this opening of it, and not one that has its name now. What was typed over it goes with it where the
    // solver discarded that text; any other stays.
    private void Went(ToldDocument closed)
    {
        _closed.Add(closed.Id);
        if (Texts.Over(closed.Id, closed.Instance) is { } text)
        {
            if (_discarding == (text, text.Revision))
            {
                Texts.End(text, TextState.Dropped);
            }
            else
            {
                Texts.Detach(text);
            }
        }
        if (Find(closed.Id) is { Held: { } held } && held.Instance == closed.Instance)
        {
            Set.Close(closed.Id, true);
            _changed = true;
        }
    }

    private static bool Ran(CommandReceipt receipt) => receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    private void Closed() => Retire();

    // The session is over. What was typed last in it is taken while it is still known, and no text goes over a document of it
    // any more, also when the same solve opens again.
    private void Retire()
    {
        Field?.Capture();
        _stamp++;
        var left = Texts.Leave();
        _at = null;
        Forget();
        foreach (var text in left)
        {
            Tell(New, $"the text typed in {text.Name} waits for its session");
        }
    }

    private void Enter(Opening at)
    {
        _at = at;
        _begin = _first = _unread = _viewsUnread = _changed = true;
        Texts.Opened(at.Session);
    }

    // The session's documents, folder names, jobs and recorder are not the next one's.
    private void Forget()
    {
        _begin = _first = _unread = _viewsUnread = _gap = false;
        (_refused, _pause, _waits, _wanted, _discarding, _recordings, _recording) = (null, 0, 0, null, null, null, null);
        _absent.Clear();
        _off.Clear();
        _awaited.Clear();
        _logs.Clear();
        _views.Clear();
        _closed.Clear();
        foreach (var grant in _grants)
        {
            grant.Name = null;
        }
        Set.Hold(Array.Empty<HeldDocument>());
        Set.Record(false);
        _changed = true;
    }

    // The calls of the host.

    private Mark Now => new(_stamp, _at);

    // Goes before every call of the host: why the call is not made, or null. The call then answers no key, because this has
    // answered them all and nothing comes between.
    private string? Fence(Mark mark) => _host.Prepare() is { } unread ? ServiceAnswers.Plain(unread) : Moved(mark);

    private string? Moved(Mark mark) => mark.Stamp == _stamp ? null : _at == null ? SessionRows.NoSession : _at != mark.Of ? OtherSession : Changed;

    private (bool Taken, string Answer, string Why) Ask(Mark mark, Func<(bool Taken, string Answer, string Why)> call)
    {
        if (Fence(mark) is { } why)
        {
            return (false, "", why);
        }
        var (taken, answer, refused) = call();
        return (taken, answer, ServiceAnswers.Plain(refused));
    }

    // Sends a row. The feed says a refusal from its receipt; a call that did not reach the session has none.
    private Did Send(Mark mark, string row, object args, UserEvent? asked)
    {
        if (Fence(mark) is { } moved)
        {
            return new Did(moved);
        }
        var call = _host.Send(row, JsonSerializer.Serialize(args), asked);
        if (call.State == SentState.NotSent)
        {
            return new Did(ServiceAnswers.Plain(call.Why));
        }
        if (_at != mark.Of)
        {
            return new Did(Moved(mark));
        }
        if (call.State == SentState.Running)
        {
            return new Did(null, Call: call);
        }
        if (call.Receipt is not { } receipt)
        {
            return Unknown();
        }
        return Ran(receipt) ? new Did(null, Call: call, Told: ServiceAnswers.Outcome(receipt))
            : receipt.Outcome == CommandOutcome.Unknown ? Unknown(true) : new Did(RowWords.Plain(receipt.Message) ?? "refused", true);
    }

    // Nobody knows what the row did: the documents are read again, and the row is not sent again.
    private Did Unknown(bool said = false)
    {
        _unread = true;
        return new Did(SessionFeed.OutcomeUnknown, said);
    }

    // Reads what a receipt called for: why not, or null when the documents are read. Now: something waits for it. Otherwise a
    // reading that failed is tried again after a pause, which grows.
    private string? Refresh(bool now)
    {
        if (!_begin && !_unread && !_viewsUnread)
        {
            return null;
        }
        if (!now && _waits > 0)
        {
            _waits--;
            return _refused;
        }
        var mark = Now;
        var why = (_begin ? Begin(mark) : null) ?? (_unread ? ReadDocuments(mark) : null);
        var views = why == null && _viewsUnread ? ReadViews(mark) : null;
        if (Moved(mark) is { } moved)
        {
            return moved;
        }
        _changed |= _refused != why;
        _refused = why;
        (_waits, _pause) = why == null && views == null ? (0, 0) : (_pause, Math.Clamp(_pause * 2, 1, LongestPause));
        return why;
    }

    // What a new session gets: the folders in their order, and the modules' versions.
    private string? Begin(Mark mark)
    {
        if (ReadServices(mark) is { } why)
        {
            return why;
        }
        foreach (var grant in _absent.ContainsKey("documents") ? Array.Empty<Grant>() : _grants.ToArray())
        {
            var (taken, answer, _) = Ask(mark, () => _host.OpenFolder(grant.Folder));
            if (Moved(mark) is { } moved)
            {
                return moved;
            }
            if (!taken || ServiceAnswers.Folder(answer) is not { } name)
            {
                continue;
            }
            grant.Name = name;
            if (!_given.TryAdd(name, grant) && _given[name] != grant)
            {
                _off.Add(name);
            }
        }
        foreach (var (module, digest) in _versions.ToArray())
        {
            Ask(mark, () => _host.ActiveModule(module, digest));
            if (Moved(mark) is { } moved)
            {
                return moved;
            }
        }
        _begin = false;
        return null;
    }

    private string? ReadServices(Mark mark)
    {
        var (taken, answer, why) = Ask(mark, _host.Services);
        if (!taken || ServiceAnswers.Services(answer) is not { } absent)
        {
            return taken ? ServiceAnswers.Unreadable : why;
        }
        // The folders are opened to the documents' service once it is there.
        _begin |= _absent.ContainsKey("documents") && !absent.ContainsKey("documents");
        _unread |= _begin;
        _absent.Clear();
        foreach (var (service, reason) in absent)
        {
            _absent[service] = reason;
        }
        return null;
    }

    // All of the documents, from one answer, or none: what the window has stays until every part of the answer is read.
    private string? ReadDocuments(Mark mark)
    {
        if (_absent.ContainsKey("documents"))
        {
            _unread = false;
            return null;
        }
        var (taken, answer, why) = Ask(mark, _host.Documents);
        if (!taken)
        {
            return why;
        }
        if (ServiceAnswers.Inventory(answer) is not { } told || told.Of != mark.Of)
        {
            return ServiceAnswers.Unreadable;
        }
        var held = new List<HeldDocument>();
        foreach (var one in told.Documents)
        {
            // The text is read only when its bytes changed.
            if (Find(one.Id)?.Held is { } had && (had.Instance, had.Edit, had.Digest) == (one.Instance, one.Edit, one.Digest))
            {
                held.Add(had with { File = one.File, Dirty = one.Dirty });
                continue;
            }
            if (Read(one.Id, mark, out var unread) is not { } read)
            {
                return unread;
            }
            if (read.Document != one)
            {
                return ServiceAnswers.Unreadable;
            }
            held.Add(Held(one, read.Text));
        }
        _unread = false;
        // The receipt of a close may be one of those that were lost.
        _closed.UnionWith(Set.Documents.Where(had => had.Held != null && told.Documents.All(one => one.Id != had.Id)).Select(had => had.Id));
        Set.Hold(held);
        _recordings = told.Recordings;
        foreach (var text in Texts.All.ToArray())
        {
            Texts.Heard(text, text.Base is { } over ? told.Documents.FirstOrDefault(one => (one.Id, one.Instance) == (over.Document, over.Instance)) : null);
        }
        if (_first && told.Active is { } active)
        {
            Set.Activate(active);
        }
        _first = false;
        Comes();
        _changed = true;
        return null;
    }

    // The document that a row opened is read, and comes into view.
    private void Comes()
    {
        if (_wanted is not var (id, instance))
        {
            return;
        }
        _wanted = null;
        if (Find(id) is not { } opened || (opened.Held?.Instance ?? "") != instance)
        {
            return;
        }
        Set.Activate(id);
        // One that was just made has nothing to check yet.
        if (opened is { Kind: DocumentKind.Log, Path: not null })
        {
            _logs.Enqueue(opened);
        }
        Tell(Open, "opened " + opened.Name);
    }

    private (ToldDocument Document, string? Text)? Read(string id, Mark mark, out string why)
    {
        (var taken, var answer, why) = Ask(mark, () => _host.Document(id));
        if (!taken)
        {
            return null;
        }
        if (ServiceAnswers.Contents(answer) is { } read && read.Document.Id == id)
        {
            return read;
        }
        why = ServiceAnswers.Unreadable;
        return null;
    }

    private static HeldDocument Held(ToldDocument told, string? text) => new(told.Id, told.Kind, told.File, text, told.Digest, told.Dirty)
    {
        Instance = told.Instance, Edit = told.Edit, Unreadable = told.Readable ? null : ServiceAnswers.NoText,
    };

    private string? ReadViews(Mark mark)
    {
        var (taken, answer, why) = _absent.ContainsKey("views") ? (true, "", "") : Ask(mark, _host.Views);
        var views = answer.Length > 0 ? ServiceAnswers.Views(answer) : Array.Empty<string>();
        if (!taken || views == null)
        {
            return taken ? ServiceAnswers.Unreadable : why;
        }
        _viewsUnread = false;
        _views.Clear();
        _views.UnionWith(views);
        return null;
    }

    // The solver's texts.

    // Whether a text is of the solve that is open, or was begun while none is.
    private bool Here(PendingText text) => text.Solve == _at?.Session;

    // Gives the session the texts of its solve, oldest first. The answer is why it does not have one that is needed, or that
    // another session is open now. Except: a text that the solver discards with its document.
    private string? Ready(Mark mark, Func<PendingText, bool> needed, PendingText? except)
    {
        string? held = null;
        foreach (var (text, needs) in Texts.All.Where(text => Here(text) && text != except).Select(text => (text, needed(text))).ToArray())
        {
            var why = Adopt(text, mark);
            if (Moved(mark) is { } moved)
            {
                return moved;
            }
            held ??= needs ? why : null;
        }
        return held;
    }

    // Gives the session one text: into the document that it goes over, while that still has the text that it was typed over, and
    // else into a script of its own. Nothing here believes a call's own status: the text is the session's when a reading of the
    // document has its bytes. Why it is not, or null.
    private string? Adopt(PendingText text, Mark mark)
    {
        // The document may turn out to be gone or changed, and then a second round makes the script.
        for (var round = 0; round < 2 && text.State == TextState.Pending; round++)
        {
            text.Tried = (text.Revision, _stamp);
            if (Absent(New) is { } absent)
            {
                return absent;
            }
            if ((text.Base == null ? Make(text, mark) : null) is { } refused)
            {
                return refused;
            }
            if (Look(text, mark) is { } unread)
            {
                return unread;
            }
            if (text.Base is not { } over || text.State != TextState.Pending)
            {
                continue;
            }
            if (over.Digest == text.Digest)
            {
                Texts.End(text, TextState.Taken);
                break;
            }
            if (Fence(mark) is { } moved)
            {
                return moved;
            }
            text.Sent = (text.Revision, text.Digest);
            var (taken, _, why) = _host.Edit(over.Document, text.Text);
            _changed = true;
            if (!taken)
            {
                return ServiceAnswers.Plain(why);
            }
            if (Look(text, mark) is { } unseen)
            {
                return unseen;
            }
        }
        if (text.State != TextState.Taken || text.Base is not { } place || Find(place.Document) is not { } script)
        {
            return Changed;
        }
        // The field shows the script of the window, and the solver goes on in the text that they typed.
        if (Field?.Shows(text) == true && Set.Active.Kind == DocumentKind.Script)
        {
            Set.Activate(script.Id);
        }
        if (text.Apart)
        {
            Tell(New, $"the text typed in {text.Name} is in {script.Name}");
        }
        return null;
    }

    // Makes a script for a text that has none: the one that the row's own answer names. Where nobody knows whether it was made,
    // only the solver has it asked for again.
    private string? Make(PendingText text, Mark mark)
    {
        var did = Send(mark, New, new { kind = "script" }, null);
        if (did.Why == null && did.Told is { Made: true, Kind: DocumentKind.Script, File: null } made)
        {
            (text.Base, text.Unanswered) = (TextBase.Of(made), false);
            return Moved(mark);
        }
        if (did.Why is null or SessionFeed.OutcomeUnknown)
        {
            text.Unanswered = true;
            return Unknown().Why;
        }
        return did.Why;
    }

    // Reads the document that a text goes over, and tells the texts' owner what it has now. Why it could not, or null.
    private string? Look(PendingText text, Mark mark)
    {
        var over = text.Base!;
        if (Read(over.Document, mark, out var why) is { } read)
        {
            Set.Hold(Held(read.Document, read.Text));
            Texts.Heard(text, read.Document);
            _changed = true;
            return null;
        }
        // It may be closed, and only the list of the documents says so.
        _unread = true;
        return Moved(mark) ?? Refresh(true) ?? (text.Base == over && text.State == TextState.Pending ? why : null);
    }

    // The rows.

    // Does what the solver asked for, in the session and with the document and the text that the window showed them. Where one of
    // them is another one by now, nothing is done.
    private Did Act(string command, string? argument, UserEvent? asked)
    {
        var mark = Now;
        Field?.Capture();
        if (Reason(command, argument) is { } no)
        {
            return new Did(no);
        }
        var (target, rest) = OnDocument(command) ? Target(command, argument)
            : (null, !string.IsNullOrWhiteSpace(argument) ? argument : command == Check ? Set.Active.Path : command == Stop ? _recording : argument);
        var typed = target != null ? Texts.Of(target) : null;
        var (over, revision) = (typed?.Base, typed?.Revision ?? 0);
        bool Apart() => typed != null && (typed.Base?.Document, typed.Base?.Instance) != (over!.Document, over.Instance);
        if (Fence(mark) is { } moved)
        {
            return new Did(moved);
        }
        // Whether a recording plays can change without a receipt of its own.
        _unread |= command == Play;
        var unread = Refresh(true);
        if (Moved(mark) is { } other)
        {
            return new Did(other);
        }
        if (unread != null && command.StartsWith("file.", StringComparison.Ordinal) && command != Check)
        {
            return new Did(unread);
        }
        if (target != null && !Set.Documents.Contains(target))
        {
            return new Did(Gone(target));
        }
        // A row of one document needs the text of that one, a close that discards it needs none, and what writes the session's
        // log or shows another document needs them all.
        var discards = command == Close && rest == Discard && typed != null && !Apart();
        var takes = DocumentSet.Handles(command) || command == Export;
        if (takes && Ready(mark, text => target is null or { Kind: DocumentKind.Session } || text == typed, discards ? typed : null) is { } held)
        {
            return new Did(held);
        }
        // The document has not the text that the solver saw in it. That is in a script of its own now, as was said.
        if (Apart())
        {
            return new Did(Changed, true);
        }
        if ((Absent(command) ?? Refuses(command, rest, target)) is { } refused)
        {
            return new Did(refused);
        }
        switch (command)
        {
            case New:
                var made = Send(mark, command, new { kind = rest }, asked);
                return made.Why != null ? made : made.Told is { Made: true, File: null } told && told.Kind == (rest == "log" ? DocumentKind.Log : DocumentKind.Script) ? Shows(made) : Unknown();
            case Open:
                return OpenFile(mark, rest!, asked);
            case Save:
                return Saved(target!, Send(mark, command, new { document = target!.Id }, asked), command);
            case SaveAs:
                var (destination, unnamed) = FileOf(mark, rest!);
                return destination == null ? new Did(unnamed) : Saved(target!, Send(mark, command, new { document = target!.Id, destination }, asked), command);
            case Compile:
                return Await(mark, command, new { document = target!.Id }, asked, target, target.Path, null, false);
            case Close:
                _discarding = discards ? (typed!, revision) : null;
                var closed = Send(mark, command, rest == Discard ? new { document = target!.Id, discard = true } : new { document = target!.Id }, asked);
                _discarding = null;
                if (closed.Why != null || !Of(closed.Told, target))
                {
                    return closed.Why != null ? closed : Unknown();
                }
                Tell(command, "closed " + target.Name);
                return closed;
            case Check:
                var (read, unopened) = FileOf(mark, rest!);
                return read == null ? new Did(unopened) : Await(mark, command, new { file = read }, asked, null, read, null, false);
            case Export:
                var (format, named) = Destination(rest);
                var (written, unplaced) = FileOf(mark, named);
                return written == null ? new Did(unplaced) : Await(mark, command, new { history = SessionId, format, destination = written }, asked, null, written, format, false);
            case Start:
                return Send(mark, command, new { name = rest!.Trim() }, asked);
            case Stop:
                return Send(mark, command, new { recording = rest!.Trim() }, asked);
            case Play:
                var call = RecordingCall.Read(rest!, out _)!;
                if (Unplayable(call) is { } silent)
                {
                    return new Did(silent);
                }
                return Send(mark, command, call.From is { } from ? new { recording = call.Name, from } : new { recording = call.Name }, asked);
            case Convert:
                var (source, form) = Last(rest);
                return Send(mark, command, new { recording = source, target = form }, asked);
            default:
                return Send(mark, command, new { view = rest!.Trim() }, asked);
        }
    }

    // Whether an answer is of this opening of a document, at the text that the window has of it.
    private static bool Of(ToldDocument? told, Document target) =>
        told != null && told.Id == target.Id && (target.Held is not { } held || (told.Instance, told.Edit) == (held.Instance, held.Edit));

    private static string Gone(Document document) => $"`{document.Name}` was closed";

    // The document that the row's own answer names comes into view once the session's documents are read.
    private Did Shows(Did did)
    {
        _wanted = (did.Told!.Id, did.Told.Instance);
        _unread = true;
        Refresh(true);
        return did;
    }

    private Did OpenFile(Mark mark, string argument, UserEvent? asked)
    {
        // A word that is no path names a tab. What a path means is the host's to say.
        if (!IsPath(argument) && Tab(argument) is { } tab)
        {
            _wanted = null;
            Set.Activate(tab.Id);
            Tell(Open, "opened " + tab.Name);
            return default;
        }
        var (file, why) = FileOf(mark, argument);
        if (file == null)
        {
            return new Did(why);
        }
        var did = Send(mark, Open, new { file }, asked);
        // The document that has the file may have another name of it, and it may be the session's own log.
        return did.Why != null ? did : did.Told != null ? Shows(did) : Unknown();
    }

    private Did Saved(Document target, Did did, string row)
    {
        if (did.Why != null || !Of(did.Told, target))
        {
            return did.Why != null ? did : Unknown();
        }
        Refresh(true);
        Tell(row, "saved " + (target.Kind == DocumentKind.Session ? target.Name : Path.GetFileName(did.Told!.File)));
        return did;
    }

    // Why the session's list says that a recording does not play as asked. One that is not listed is the host's to refuse.
    private string? Unplayable(RecordingCall call) =>
        _recordings?.FirstOrDefault(one => one.Name == call.Name) is not { } recording ? null
        : call.From is { } from ? from < recording.Steps ? null : $"`{call.Name}` has no step {from}; its steps are counted from 0" : recording.Why;

    private Did Await(Mark mark, string row, object args, UserEvent? asked, Document? document, string? file, string? format, bool quiet)
    {
        var (digest, folder) = (document?.Digest, FolderOf(file));
        var did = Send(mark, row, args, asked);
        if (did.Why == null && did.Call is { Job: { } job } call)
        {
            _awaited.Add(new Awaited(row, job, document, digest, file, folder, format, quiet) { End = call.State == SentState.Ended ? call.Receipt : null });
        }
        return did;
    }

    private void TakeResults()
    {
        if (_gap)
        {
            // The last receipt of a job that runs no more may be among the lost ones.
            _gap = false;
            foreach (var job in _awaited.Where(job => job.End == null && _feed.Jobs.Live.All(live => live.Job != job.Job)).ToArray())
            {
                _awaited.Remove(job);
                Unanswered(job);
            }
        }
        foreach (var job in _awaited.Where(job => job.End != null).ToArray())
        {
            // Another answer may have opened another session.
            if (_awaited.Remove(job))
            {
                TakeResult(job, Now);
            }
        }
    }

    // The answer that the job's last receipt names, once. One that is not wholly that job's is none.
    private void TakeResult(Awaited job, Mark mark)
    {
        if (job.End is not { Command: { } command, Request: { } request, Result: var (type, digest) })
        {
            Unanswered(job);
            return;
        }
        var (taken, answer, _) = Ask(mark, () => _host.Result(command, request, digest));
        if (Moved(mark) != null)
        {
            return;
        }
        if (!taken || ServiceAnswers.Result(answer) is not { Value: { } value } result
            || (result.Owner, result.Job, result.Row, result.Command, result.Request, result.Type, result.Digest) != (SessionId, job.Job, job.Row, command, request, type, digest)
            || result.Of != mark.Of || !Take(job, value))
        {
            Unanswered(job);
        }
    }

    private void Unanswered(Awaited job)
    {
        if (!job.Quiet)
        {
            Tell(job.Row, SessionFeed.OutcomeUnknown, true);
        }
    }

    // One answer: whether it is of what was asked for. Where the document or the folder is another one by now, it says nothing.
    private bool Take(Awaited job, JsonElement value)
    {
        if (job.Row == Export)
        {
            if (ServiceAnswers.Exported(value) != (job.Format!, job.File!))
            {
                return false;
            }
            if (SameFolder(job.Folder, FolderOf(job.File)))
            {
                Tell(job.Row, "saved " + Path.GetFileName(job.File));
            }
            return true;
        }
        if (ServiceAnswers.Found(value, job.Row == Check ? "file" : "document") is not var (of, digest, state, problems, gates) || of != (job.Row == Check ? job.File : job.Document!.Id))
        {
            return false;
        }
        if (job.Row == Check)
        {
            if (SameFolder(job.Folder, FolderOf(job.File)))
            {
                // The file may have changed since its check read it, so the message names the bytes.
                var found = problems.Concat(gates.Select(gate => gate.Detail)).FirstOrDefault() ?? CompileLamp.Clean.Word();
                Tell(job.Row, $"{job.File} as read · {digest} · {found}");
            }
            return true;
        }
        if (digest != job.Digest || !Set.Compiled(job.Document!, digest, problems, gates, state))
        {
            return true;
        }
        _changed = true;
        if (!job.Quiet)
        {
            var compiled = job.Document!;
            Tell(job.Row, (compiled == Set.Active ? "" : (compiled.Path ?? compiled.Name) + " · ") + compiled.Lamp.Word());
        }
        return true;
    }

    // The arguments.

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

    // The host's name of a file, or null and why there is none. A full path opens its folder to the session first; any other goes
    // as it was typed, and the host says what it means.
    private (string? File, string? Why) FileOf(Mark mark, string typed)
    {
        var path = typed.Trim().Trim('"');
        if (!Path.IsPathFullyQualified(path))
        {
            return _off.Contains(path.Split('/')[0]) ? (null, $"the folder of `{path}` is not open") : (path, null);
        }
        if (Path.GetDirectoryName(path) is not { Length: > 0 } folder || Path.GetFileName(path) is not { Length: > 0 } file)
        {
            return (null, NoPath);
        }
        var (taken, answer, why) = Ask(mark, () => _host.OpenFolder(folder));
        if (!taken || ServiceAnswers.Folder(answer) is not { } name)
        {
            return (null, taken ? ServiceAnswers.Unreadable : why);
        }
        // The same folder may be spelled in two ways, and the host gives it one name. A folder that is named again keeps its place.
        var grant = _grants.Find(one => one.Name == name) ?? _grants.Find(one => SameFolder(one.Folder, folder));
        if (grant == null)
        {
            _grants.Add(grant = new Grant { Folder = folder });
        }
        (grant.Folder, grant.Name) = (folder, name);
        _given[name] = grant;
        _off.Remove(name);
        return (name + "/" + file, null);
    }

    // The folder that a file's name stands for now, or null.
    private string? FolderOf(string? file) => file != null ? _grants.Find(one => one.Name == file.Split('/')[0])?.Folder : null;

    private static bool SameFolder(string? one, string? other)
    {
        static string? Plain(string? folder) => folder == null ? null : Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder));
        return string.Equals(Plain(one), Plain(other), OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);
    }

    private void Tell(string row, string words, bool refused = false) => Safe.Raise(Said, refused ? row : null, words);
}
