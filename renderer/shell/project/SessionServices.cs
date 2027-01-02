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
    /// null.</summary>
    string? Prepare();
    (bool Taken, string Answer, string Why) Services();
    (bool Taken, string Answer, string Why) OpenFolder(string folder);
    (bool Taken, string Answer, string Why) Documents();
    (bool Taken, string Answer, string Why) Document(string document);
    /// <summary>The document with what its file has now, which is read for it.</summary>
    (bool Taken, string Answer, string Why) DocumentFile(string document);
    /// <summary>The document of <paramref name="expect"/> goes on with one of its two texts, <paramref name="version"/>
    /// ("text", its own, or "file"), where its file is still the one with <paramref name="digest"/>. No file is written.</summary>
    (bool Taken, string Answer, string Why) Choose(string expect, string digest, string version);
    /// <summary>Changes the text of the document that <paramref name="expect"/> names, where the session has it as that says.</summary>
    (bool Taken, string Answer, string Why) Edit(string expect, string contents);
    (bool Taken, string Answer, string Why) Views();
    (bool Taken, string Answer, string Why) Result(string command, string request, string digest);
    /// <summary>Sends a row for the session that <paramref name="expect"/> says the solver saw (<see cref="Expect"/>).</summary>
    SentCall Send(string row, string args, UserEvent? asked, string expect);
    /// <summary>Whether a key or an act is on its way, so that a text that waits would only be refused once more.</summary>
    bool Waits => false;
    /// <summary>The host writes the unsaved documents by itself; <paramref name="now"/>: at once. Another number than before says that
    /// <see cref="Documents"/> has something new to tell of it. It waits for nothing.</summary>
    ulong KeepTexts(bool now) => 0;
    /// <summary>Begins a look at the disk for the files in the box. What it finds is in <see cref="Documents"/> once that says it looks no more.</summary>
    (bool Taken, string Answer, string Why) LookAtBox() => (false, "", "");
}

/// <summary>One thing that would be lost when the window closes, by its name. SaveAs: the document that can be saved before, by
/// its id. Copies: it is the field's refused text, which can be copied. Saved: the yes to the question loses nothing of it, since the
/// session writes it into its log then. Of: exactly what is lost, its text or how far it has come, where the name does not say it: a
/// yes to a question is for that and for nothing that has the same name later. Written: text that the solver wrote outside the
/// editor's documents (such as an unsaved claim), so a measured run ends as unsaved without offering the editor's Copy button.</summary>
internal sealed record Loss(string Words, string? SaveAs = null, bool Copies = false, bool Saved = false, string Of = "", bool Written = false)
{
    public const string Lost = "This would be lost:", Kept = "This would be saved:";
    /// <summary>Whether it is a text that the solver wrote or a file takes, so that a unit that closes over it ends as unsaved. A word
    /// that only stands typed, a record's words and a recording are asked for in the window and change no exit code: the judge takes a
    /// unit's end for whole only at 0.</summary>
    public bool Text => SaveAs != null || Copies || Saved || Written;

    /// <summary>The things of a question, each under the heading that says what the yes does with it.</summary>
    public static IEnumerable<(string Heading, IReadOnlyList<Loss> Things)> Under(IReadOnlyList<Loss> things) =>
        new[] { (Lost, false), (Kept, true) }.Select(part => (part.Item1, (IReadOnlyList<Loss>)things.Where(one => one.Saved == part.Item2).ToArray())).Where(part => part.Item2.Count > 0);

    /// <summary>The lines of a question's losses: each heading once above its items.</summary>
    public static IEnumerable<string> Lines(IReadOnlyList<Loss> things) =>
        Under(things).SelectMany(part => part.Things.Select(one => one.Words).Prepend(part.Heading));

    /// <summary>Whether <paramref name="line"/> is one of the loss headings (<see cref="Lost"/> or <see cref="Kept"/>).</summary>
    public static bool IsHeading(string line) => line == Lost || line == Kept;

    /// <summary>Drops heading items in <paramref name="rows"/> whose heading already appears in <paramref name="above"/>, so a heading never appears twice.</summary>
    public static IEnumerable<T> WithoutRepeatHeadings<T>(IEnumerable<string> above, IEnumerable<T> rows, Func<T, string?> headingOf)
    {
        var seen = new HashSet<string>(above.Where(IsHeading), StringComparer.Ordinal);
        foreach (var one in rows)
        {
            if (headingOf(one) is { } heading && IsHeading(heading) && !seen.Add(heading)) continue;
            yield return one;
        }
    }
}

/// <summary>What the window has that a close of it or a switch of its solve would lose, beside the documents. Both ask about it, and
/// here is the one place that says what it is.</summary>
internal static class AtStake
{
    public const string Preview = "A preview that is not committed", Job = "A running job: ";
    // The owner of the jobs that end with the solve.
    private const string Solve = "session";

    /// <summary>The open preview by its number, the typed words and the running jobs: a view's job makes only a picture, and a switch
    /// ends the solve's own jobs alone. <paramref name="window"/>: what else a close loses, or null for a switch.</summary>
    public static IReadOnlyList<Loss> Of(ulong? preview, IEnumerable<Loss> typed, IEnumerable<SessionJob> jobs, Func<string, string?> label, IEnumerable<Loss>? window = null)
    {
        var lost = new List<Loss>();
        if (preview is { } number) lost.Add(new Loss(Preview, Of: $"{Solve} {number}"));
        lost.AddRange(typed);
        lost.AddRange(jobs.Where(job => window == null ? job.Owner == Solve : job.Owner != "view")
            .Select(job => new Loss(Job + (job.Row is { } row && label(row) is { } word ? word : $"{job.Owner} job {job.Job}"), Of: $"{job.Owner} {job.Job}")));
        lost.AddRange(window ?? Array.Empty<Loss>());
        return lost;
    }

    /// <summary>What the import of a log loses of <paramref name="drops"/>, a switch's losses. The solve goes on with it, but the
    /// preview is of the state before, and a recording that plays stops.</summary>
    public static IReadOnlyList<Loss> OfAnImport(IReadOnlyList<Loss> drops, IEnumerable<SessionJob> jobs) =>
        drops.Where(loss => loss.Words == Preview || jobs.Any(job => job.Row == RecordingCall.Play && loss.Of == $"{job.Owner} {job.Job}")).ToArray();

    /// <summary>Whether the yes to <paramref name="agreed"/> is one to all of <paramref name="now"/>. What ended since is no question,
    /// and neither is the preview that an agreed job made: it has the job's number.</summary>
    public static bool Covers(IReadOnlyList<Loss> agreed, IReadOnlyList<Loss> now) =>
        now.All(one => agreed.Contains(one) || one.Words == Preview && agreed.Any(job => job.Of == one.Of && job.Words.StartsWith(Job, StringComparison.Ordinal)));
}

/// <summary>A file that is there, and that a Save As or an export did not write over: the solver is asked once, and only their yes
/// sends the row again. Of: the document at the text that they saw or, for an export, the session. Format: the export's. A
/// document's own file that changed is no such question: the solver sees its text and chooses (<see cref="DiskChoice"/>).</summary>
internal sealed record Replacing(string Row, HeldDocument Of, string File, string? Format, string? Payload = null)
{
    public string Words => $"{File} is there already.";
}

/// <summary>What the solver has to know before they leave. Neither words nor losses: they can go. Of: the opening that the question is
/// about. Mark: the documents that it is about, where the exit was asked for already and a yes needs none any more. Next: what the exit
/// says after a yes, where the session was for another state than they were shown and has kept nothing yet.</summary>
internal sealed record Parting(IReadOnlyList<string> Words, IReadOnlyList<Loss> Losses, string? Mark, ToldUnsaved? Next = null, string? Of = null)
{
    public static readonly Parting None = new(Array.Empty<string>(), Array.Empty<Loss>(), null);
    public bool Goes => Words.Count + Losses.Count == 0;
}

/// <summary>
/// The session's documents, recorder and views in the window (K2 wiring package P3). The host owns them; this keeps the
/// window's <see cref="DocumentSet"/> equal to the session's store, sends the rows, and takes the answers of compile, check
/// and export when their jobs end. No call here waits for a job.
///
/// Every call about a document or the session carries what the window showed of it when the solver acted (<see cref="Expect"/>),
/// and the host does nothing where it is another one by now. So nothing is read anew to make a call fit, and no text is kept
/// here: the field has at most the one that the session refused (<see cref="ScriptField"/>).
/// </summary>
internal sealed class SessionServices
{
    private const string New = "file.document.new", Open = "file.document.open", Save = "file.document.save",
        SaveAs = "file.document.save_as", Compile = "file.document.compile", Close = "file.document.close",
        Export = "file.log.export", Check = "file.log.check", Import = LogImport.Row,
        MacroExport = MacroFiles.ExportRow, MacroCheck = MacroFiles.CheckRow, MacroImport = MacroFiles.ImportRow, Certificate = MacroChecks.CertificateRow,
        Start = RecordingCall.Start, Stop = RecordingCall.Stop, Play = RecordingCall.Play, Convert = RecordingCall.Convert,
        OpenView = "view.open", CloseView = "view.close", Exit = "app.exit";
    private const string Discard = "discard";
    private const int LongestPause = 64;
    /// <summary>The live session's name among the documents.</summary>
    public const string SessionId = "session";
    internal static string? StartFolder { get; set; }
    public const string NoPath = "give a path", NoName = "give the recording a name", NoTarget = "choose draft or source",
        NoStep = "a step is a whole number, counted from 0", BusyWords = Unsent.Busy,
        OtherNow = "nothing was done: the file was chosen for another solve or a closed document";
    private const string LogEnd = ".c600log", ScriptEnd = ".6cs", NotebookEnd = ".6nb", BoxRow = FileBox.Row, MacroEnd = MacroFiles.Extension, CertificateEnd = ".json";

    /// <summary>The store and the compiler of the window's document set outside sample mode. The host reads, writes and
    /// compiles, so nothing is read here, and a write or a compile that came here would be a mistake.</summary>
    private sealed class HostsOwn : IDocumentStore, IDocumentCompiler
    {
        public byte[]? Read(string path) => null;
        public void Write(string path, byte[] bytes) => throw new InvalidOperationException("the session writes its documents");
        public CompileResult Script(int number, string digest, string text) => throw new InvalidOperationException("the session compiles its documents");
        public CompileResult Log(int number, string digest, string text) => Script(number, digest, text);
    }

    // What became of a row. Why: it did not do what was asked. Said: the solver has been told that already. Told: the document
    // that its own receipt names. Call: the call itself, also where nothing was done.
    private readonly record struct Did(string? Why, bool Said = false, SentCall? Call = null, ToldRow? Told = null);

    // A job of this opening whose answer is awaited, and what it was asked for: the document at the text that was shown, or the
    // file and the folder that its name stood for. Quiet: the window asked, not the solver. End: its last receipt, which names
    // the answer.
    private sealed record Awaited(string Row, ulong Job, HeldDocument? Of, string? File, string? Folder, string? Format, bool Quiet)
    {
        public CommandReceipt? End { get; set; }
        // The log whose import waits for this check of its file.
        public HeldDocument? For { get; init; }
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
    // The folders the solver opened, in the order of their first opening: a session starts with none, so each opening gets them
    // again. The host gives the names in that order, so a folder keeps its place.
    private readonly List<Grant> _grants = new();
    // The folder that each name was last given for, in any session. A name that the host gives to another folder at an
    // opening is off until the solver opens that folder again.
    private readonly Dictionary<string, Grant> _given = new(StringComparer.Ordinal);
    private readonly HashSet<string> _off = new(StringComparer.Ordinal);
    private readonly List<Awaited> _awaited = new();
    // The logs just opened: a log is compiled once when it opens.
    private readonly Queue<HeldDocument> _logs = new();
    private readonly HashSet<string> _views = new(StringComparer.Ordinal);
    private IReadOnlyList<ToldRecording>? _recordings;

    // The opening of the session that the receipts show, or null while none is open, and the live session's own log in it.
    private string? _opening;
    private HeldDocument _session = ServiceAnswers.Session("", null);
    // The newest receipt, and how many of them left the documents to be read again.
    private long _seen, _moved;
    // What of the session is still to be read, and why the last reading of the documents failed. The next one waits for as many
    // steps as _waits says, unless a row needs it.
    private bool _begin, _first, _unread, _viewsUnread, _gap, _changed;
    // What the host's writing of the unsaved documents last had to tell, why it cannot write them now, and the two lines about them
    // that wait for their turn (TakeLine).
    private ulong _news;
    private string? _keeping, _stuck, _brought;
    private string? _failed;
    private int _pause, _waits;
    // The document that a row opened, which comes into view once the session's documents are read.
    private HeldDocument? _wanted;
    // The files that are there and that a row of this opening did not write over, in the order of their questions (Asking).
    private readonly List<Replacing> _there = new();
    // The one of them that the solver is being asked about.
    private Replacing? _asked;

    public SessionServices(DocumentSet set, SessionFeed feed, IServiceHost host, LogImport? question = null, Unsent? unsent = null)
    {
        (Set, _feed, _host, Question, Unsent) = (set, feed, host, question ?? new LogImport(), unsent ?? new Unsent());
        Notebooks = new NotebookField(this);
        Field = new ScriptField(this);
        _seen = (long)feed.Latest;
        Enter(feed.Last?.Opening);
        feed.Received += Follow;
        feed.Closed += () => Enter(null);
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

    /// <summary>The question of a log's import, on the log's pane, and the checks that it rests on.</summary>
    public LogImport Question { get; }

    public MacroFiles Macros { get; } = new();
    /// <summary>W4.12: the folder of the open solve where it is a practice copy, or null.</summary>
    public Func<string?>? Copy { get; set; }

    /// <summary>P7: the files of the box as the session last listed them. They are the open solve's alone.</summary>
    public IReadOnlyList<BoxFile> Box { get; private set; } = Array.Empty<BoxFile>();
    /// <summary>The opening of the session that the window is in, or null.</summary>
    public string? Opening => _opening;
    /// <summary>The notebook that the solver made as a note, until its page has the text that it begins with.</summary>
    public HeldDocument? Note { get; set; }
    // A look at the disk goes on beside the window: the list is read again every so many steps until it says that none does.
    private const int LookSteps = 12;
    private int _looks;
    private bool _looking;
    // The open documents that the window does not show, whose names it said.
    private IReadOnlyList<string> _strange = Array.Empty<string>();

    /// <summary>Asks for a look at the disk for the files of the box. What it finds comes with a later list.</summary>
    public void LookAtBox()
    {
        if (_opening != null && !_absent.ContainsKey("documents") && _host.LookAtBox().Taken) (_looking, _looks) = (true, LookSteps);
    }

    /// <summary>Sends the row of the box for a press of the solver's. Why it was not done, or null.</summary>
    public string? SetBox(string args, UserEvent by)
    {
        if (Absent(New) is { } no) return no;
        using var given = JsonDocument.Parse(args);
        return Send(BoxRow, given.RootElement, by, Expect.Opening(_opening!)).Why is var why && why == null ? RefreshAfter() : why;

        string? RefreshAfter() { Settle(); return null; }
    }

    /// <summary>The folders in which a practice copy has files of its own, by their names: those in its `files`, and none where that does not read.</summary>
    internal static string[] CopyFolders(string? copy)
    {
        try { return copy != null && Path.Combine(copy, "files") is var own && Directory.Exists(own) ? Directory.GetDirectories(own).Select(folder => Path.GetFileName(folder)).Order(StringComparer.Ordinal).ToArray() : []; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
    }
    public Func<(IReadOnlyList<SolveMacro> Macros, string? Why)>? ExportTargets { get; set; }
    public Func<(SolveMacro? Macro, string? Why)>? Certified { get; set; }
    private SolveMacro? _certified;
    public Func<IEnumerable<string>>? KnownMacros { get; set; }
    private bool JumbleOn => _feed.Last?.Moment is { Mode: not "jumble_off" };

    /// <summary>The editor's code field.</summary>
    public ScriptField Field { get; }

    /// <summary>P7: the open notebooks.</summary>
    public NotebookField Notebooks { get; }

    // What was typed goes to its documents: first from the field, which may have a cell of a notebook, then the notebooks themselves.
    private void ReadTexts()
    {
        Field.Read();
        Notebooks.Read();
    }

    // What the window shows is what the session has: the notebook first, whose cell the field may have.
    private void BindTexts()
    {
        Field.Read();
        Notebooks.Bind();
        Field.Bind();
    }

    private string? Holds(Document document) => Field.Held(document) ?? Notebooks.Held(document);

    /// <summary>The solver's texts that wait for the session, the field's among them.</summary>
    public Unsent Unsent { get; }

    /// <summary>Everything that was typed goes to the session now, as far as that takes it, before a question that is about all
    /// texts.</summary>
    public void Give()
    {
        Gather?.Invoke();
        ReadTexts();
        Unsent.Go();
    }

    /// <summary>What the window's own controls have not told of yet, each wherever it stands, also in the middle of an input method,
    /// goes to its document (<see cref="Surfaces.Settle"/>): before a question that is about all texts.</summary>
    public Action? Gather { get; set; }

    /// <summary>The open documents with text that is in no file, as the window shows them.</summary>
    public IReadOnlyList<HeldDocument> Unsaved => Set.Documents.Where(document => document.Dirty).Select(document => document.Held!).ToArray();

    /// <summary>What the window calls a document.</summary>
    public string Name(HeldDocument of) => Find(of.Id)?.Name ?? of.Id;

    /// <summary>The ids of the documents that came back with the solve, and the files that keep what could not.</summary>
    public IReadOnlyList<string> Back { get; private set; } = Array.Empty<string>();
    public IReadOnlyList<string> Kept { get; private set; } = Array.Empty<string>();

    /// <summary>The window loses the front: what was typed is written into the solve's folder now. A text in the middle of an input
    /// method stays where it is.</summary>
    public void KeepNow()
    {
        if (_opening == null)
        {
            return;
        }
        if (!_host.Waits)
        {
            ReadTexts();
            Unsent.Go();
        }
        _host.KeepTexts(true);
    }

    /// <summary>The next line about the unsaved documents that nobody asked for, or null: that they cannot be written now, once for each
    /// time that it begins, or that they came back with this opening. The window says it when no other line stands.</summary>
    public string? TakeLine()
    {
        var line = _stuck ?? _brought;
        if (_stuck != null)
        {
            _stuck = null;
        }
        else
        {
            _brought = null;
        }
        return line;
    }

    private const int NamesShown = 3;

    // The documents that came back and are in no file as they are, by their names.
    private string? Brought()
    {
        var names = Set.Documents.Where(document => document.Dirty && Back.Contains(document.Id)).Select(document => document.Name).ToArray();
        return names.Length == 0 ? null : "Brought back, still unsaved: " + string.Join(", ", names.Take(NamesShown)) + (names.Length > NamesShown ? $" and {names.Length - NamesShown} more" : "");
    }

    // Only the beginning is told. Where it ends before its line had a turn, there is nothing to say.
    private void Keeps(string? why)
    {
        if (why == null)
        {
            _stuck = null;
        }
        else if (_keeping == null)
        {
            _stuck = $"Unsaved text is not on the disk yet, and this is tried again: {why}";
        }
        _keeping = why;
    }

    /// <summary>Why the window has no documents of a session, or may show them as they were, or null.</summary>
    public string? Unread => Absent(New) ?? _failed;

    /// <summary>The recording that runs, or null.</summary>
    public string? Recording { get; private set; }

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
        DocumentSet.Handles(command) || command is Export or Check or Import or MacroExport or MacroCheck or MacroImport or Certificate or Start or Stop or Play or Convert or OpenView or CloseView;

    /// <summary>Why a row cannot run now, or null. It reads nothing of the host.</summary>
    public string? Reason(string command, string? argument)
    {
        // A row of the documents would replace the field's refused text, or leave it out.
        if ((Absent(command) ?? (DocumentSet.Handles(command) || command == Export ? Field.Held() : null)) is { } no)
        {
            return no;
        }
        if (!OnDocument(command))
        {
            return Refuses(command, argument, null);
        }
        var (document, rest) = Target(command, argument);
        return document == null ? $"no open document `{rest}`" : Holds(document) ?? Refuses(command, rest, document);
    }

    /// <summary>The document whose unsaved text a close would drop, where the row says nothing of it, or null: the solver is asked
    /// then, and a program is refused.</summary>
    public HeldDocument? Closing(string command, string? argument) =>
        command == Close && Absent(command) == null && Field.Held() == null && Target(command, argument) is ({ Dirty: true } document, null) && Holds(document) == null
            ? document.Held : null;

    /// <summary>The solver's yes to dropping this text (<see cref="Closing"/>). Where the document has another unsaved text by now,
    /// that one stays and is given back, for a question of its own.</summary>
    public HeldDocument? Drop(HeldDocument text, UserEvent asked)
    {
        if (Closing(Close, text.Id) is { } now && now != text)
        {
            return now;
        }
        Run(Close, text.Id + ":" + Discard, asked);
        return null;
    }

    // The session, or the service that the row needs, is not there.
    private string? Absent(string command) => _opening == null ? SessionRows.NoSession
        : _absent.GetValueOrDefault(command.StartsWith("recording.", StringComparison.Ordinal) ? "recording" : command.StartsWith("view.", StringComparison.Ordinal) ? "views" : "documents");

    private static bool OnDocument(string command) => command is Save or SaveAs or Compile or Close or DiskChoice.Row;

    // Whether the solver ran a row of files and named none: the file dialog asks for it (Choose).
    private bool Unnamed(string command, string? argument) => command switch
    {
        Open or Export or MacroExport or MacroCheck or Certificate => string.IsNullOrWhiteSpace(argument),
        SaveAs => string.IsNullOrWhiteSpace(Target(command, argument).Argument),
        // With a log shown the row is about that one.
        Import => LogImport.Word(argument) == null && Set.Active.Kind != DocumentKind.Log,
        MacroImport => MacroFiles.Word(argument) == null,
        _ => false,
    };

    // Whether an import's row names a file. Any other word is for its question.
    private static bool Names(string command, string? argument) => (command == Import ? LogEnd : command == MacroImport ? MacroEnd : null) is { } end
        && argument?.Trim().TrimEnd('"').EndsWith(end, StringComparison.OrdinalIgnoreCase) == true;

    /// <summary>What the file dialog asks where the solver ran a row of files and named none, and what its answer does: the row, for
    /// the solve and the document that they ran it on. Null where the row runs as it is.</summary>
    public (FileQuestion Question, Action<string> Chosen)? Choose(string command, string? argument, string title, Func<bool>? dialogAsked = null)
    {
        if (!Unnamed(command, argument) || Reason(command, argument) != null)
        {
            return null;
        }
        var of = command == SaveAs ? Target(command, argument).Document : null;
        // The certificate is of the macro that was chosen when the solver asked for it, whatever they choose while the dialog stands.
        var certified = command == Certificate ? Certified?.Invoke().Macro : null;
        var (opening, held) = (_opening, of?.Held);
        var kind = command is MacroExport or MacroCheck or MacroImport ? new FileKind("Macro sets", MacroEnd)
            : command == Certificate ? new FileKind("Certificates of macros", CertificateEnd)
            : of?.Kind == DocumentKind.Script ? new FileKind("Scripts", ScriptEnd) : of?.Kind == DocumentKind.Notebook ? new FileKind("Notebooks", NotebookEnd) : new FileKind("Logs", LogEnd);
        var name = command == MacroExport ? "macros" + MacroEnd : command == Certificate ? certified?.Name + " certificate" + CertificateEnd : of == null || of.Kind == DocumentKind.Session ? SessionId : of.Name;
        name = name.EndsWith(kind.Endings[0], StringComparison.OrdinalIgnoreCase) ? name : name + kind.Endings[0];
        FileQuestion question = command switch
        {
            Open => new(FileAsk.Open, title, null, new FileKind("Logs, scripts and notebooks", LogEnd, ScriptEnd, NotebookEnd)),
            Import or MacroCheck or MacroImport => new(FileAsk.Open, title, null, kind),
            Export => new(FileAsk.Save, title, name, kind, new FileKind("Logs of version 0.4", ".c600.json")),
            _ => new(FileAsk.Save, title, name, kind),
        };
        return (question, path =>
        {
            // The window went on while the dialog stood.
            if (_opening != opening || held != null && !(Find(held.Id) is { } now && held.Is(now.Held)))
            {
                Tell(command, OtherNow, true);
                return;
            }
            var asked = UserEvent.Click("file dialog");
            _certified = certified;
            Report(command, command is Import or MacroImport ? Imports(command, path, asked) : Act(command, of == null ? path : of.Id + ":" + path, asked, dialogAsked?.Invoke() == true));
            _certified = null;
        });
    }

    private string? Refuses(string command, string? argument, Document? document)
    {
        switch (command)
        {
            // The solver has both texts here before a word chooses; with none of the file's there is nothing to choose.
            case DiskChoice.Row:
                return document!.DiskText == null ? document.Held?.PlaceNote ?? DiskChoice.LiveNotChanged
                    : argument is DiskChoice.ShowWord or DiskChoice.KeepWord or DiskChoice.FileWord ? null : DiskChoice.Words;
            // Without a file the dialog asks for one (Choose), so these rows can run.
            case Open:
                return null;
            case Export:
                return string.IsNullOrWhiteSpace(argument) || Destination(argument).File.Trim().Length > 0 ? null : NoPath;
            case Check:
                return string.IsNullOrWhiteSpace(argument) && Set.Active is not { Kind: DocumentKind.Log, Path: not null } ? NoPath : null;
            // A log comes into the retained puzzle alone, so with Jumble on the solver is told before they are asked.
            case Import:
                return (Unnamed(command, argument) || Names(command, argument) ? null : Question.LiveReason(Set.Active, argument))
                    ?? (LogImport.Word(argument) != null && !Names(command, argument) ? null
                        : _feed.Last?.Moment is { Mode: not "jumble_off" } ? LogImport.JumbleOn
                        : _awaited.Exists(job => job.For is { } log && log.Is(Set.Active.Held)) ? LogImport.Checking : null);
            case MacroExport:
                return JumbleOn ? MacroFiles.JumbleOn : ExportTargets?.Invoke() is { Why: { } why } ? why : ExportTargets == null || ExportTargets().Macros.Count == 0 ? SolveMacros.NeedsMacro : null;
            case Certificate:
                return JumbleOn ? MacroFiles.JumbleOn : Certified?.Invoke() is not { } certified ? SolveMacros.NeedsMacro : certified.Macro == null && _certified == null ? certified.Why ?? SolveMacros.NeedsMacro : null;
            case MacroCheck:
                return JumbleOn ? MacroFiles.JumbleOn : Macros.Checking ? MacroFiles.CheckingWords : null;
            case MacroImport:
                return Names(command, argument) ? Refuses(MacroCheck, argument, document) : MacroFiles.Word(argument) switch
                {
                    null => JumbleOn ? MacroFiles.JumbleOn : Macros.Checking ? MacroFiles.CheckingWords : null,
                    MacroFiles.CancelWord => Macros.Shown != null ? null : MacroFiles.NeedsCheck,
                    MacroFiles.ConfirmWord => Macros.ImportReason(JumbleOn),
                    _ => LogImport.Words,
                };
            case Stop when string.IsNullOrEmpty(argument):
                return Recording == null ? Document.NotRecording : null;
            case Start or Stop or Play or Convert:
                if (argument == null || RecordingCall.Of(argument) is not { Name.Length: > 0 } call)
                {
                    return NoName;
                }
                return command == Play && call.Beside != null && call.Step == null ? NoStep
                    : command == Convert && call.Beside is not ("draft" or "source") ? $"{NoTarget}: {(call with { Beside = "draft" }).Line(Convert)}" : null;
            // The renderer has no surface for a further view (a past state is History's); one that a program opened can be closed.
            case OpenView:
                return HistoryViews.NeedsEntry;
            case CloseView:
                return argument != null && _views.Contains(argument.Trim()) ? null : HistoryViews.NoSuchView;
            // The host says whether a path is free. Its store saves the session's own log too, which a set with a store of its
            // own does not.
            case SaveAs:
                return null;
            case Save when document!.Kind == DocumentKind.Session:
                return null;
            case Save when document!.DiskText != null:
                return DiskChoice.LiveChooseFirst;
            default:
                return document != null ? Set.Unavailable(document, command, argument) : Set.Unavailable(command, argument);
        }
    }

    /// <summary>Whether the open row's argument names no file but matches open documents: the window then opens its
    /// searchable list with it.</summary>
    public bool Searches(string? argument) =>
        !string.IsNullOrWhiteSpace(argument) && !IsPath(argument) && Tab(argument) == null && Set.Search(argument).Count > 0;

    /// <summary>Runs a row, or says why it does not run. A refusal of the host is said from its receipt.</summary>
    public void Run(string command, string? argument, UserEvent? asked) => Report(command, Act(command, argument, asked));

    private void Report(string command, Did did)
    {
        if (did is { Why: { } why, Said: false })
        {
            Tell(command, why, true);
        }
        Settle();
    }

    /// <summary>Runs one of the rows of a document, for a part of the window that needs the outcome: why it did not do what was
    /// asked, or null.</summary>
    public string? Done(string command, string argument, UserEvent? asked)
    {
        var why = Act(command, argument, asked).Why;
        Settle();
        return why;
    }

    /// <summary>Whether a file waits for the solver's word.</summary>
    public bool Asks => _there.Count > 0;

    /// <summary>The next file that the solver is asked about, once each, or null.</summary>
    public Replacing? TakeQuestion()
    {
        if (_there.Count == 0) return null;
        _asked = _there[0];
        _there.RemoveAt(0);
        return _asked;
    }

    /// <summary>The question about the file ended, whatever the answer was.</summary>
    public void Left(Replacing file)
    {
        if (ReferenceEquals(_asked, file)) _asked = null;
    }

    // The solver is asked about one document and one file once: a newer question takes the place of the one that waits, and with it
    // the text that they saw last.
    private void Asking(Replacing file)
    {
        var waits = _there.FindIndex(one => (one.Of.Id, one.File) == (file.Of.Id, file.File));
        if (waits < 0)
        {
            _there.Add(file);
        }
        else
        {
            _there[waits] = file;
        }
    }

    /// <summary>The solver said yes: the row goes again, for the file, the text and the opening that they were asked about. Where the
    /// session has something else by now, the host does nothing.</summary>
    public void Replace(Replacing file, UserEvent asked)
    {
        if ((Absent(file.Row) ?? (Find(file.Of.Id) is { } document ? Holds(document) : Field.Held())) is { } no)
        {
            Tell(file.Row, no, true);
        }
        else if (Write(file, asked, true) is { Why: { } why, Said: false })
        {
            Tell(file.Row, why, true);
        }
        Settle();
    }

    /// <summary>Shows another open document. Why not, or null: the field may have a text that the solver has to decide on.</summary>
    public string? Select(string id)
    {
        if (Field.Held() is { } held)
        {
            return held;
        }
        _wanted = null;
        if (!Set.Activate(id))
        {
            return $"no open document `{id}`";
        }
        Question.Shown(Set.Active);
        BindTexts();
        _changed = true;
        // A file that did not open when it was looked at may do so now.
        _unread |= Set.Active.Held is { Place: HeldDocument.Changed, Disk: null };
        Places();
        return null;
    }

    // The document that came into view has no file, or none that has its text: it says why.
    private void Places()
    {
        if (Set.Active.PlaceNote is { } note)
        {
            Tell(Open, Set.Active.Name + " · " + note);
        }
    }

    /// <summary>The field's change of a script: the session gets it at once, against the text that the field showed. The document
    /// as it is then, or why the session did not say that it has the text. Busy: it has done nothing with it, and the same edit may
    /// go again.</summary>
    public (HeldDocument? Made, string? Why, bool Busy) Edit(HeldDocument shown, string text)
    {
        var expect = Expect.Document(shown);
        var (taken, answer, why) = _host.Edit(expect, text);
        var told = taken ? ServiceAnswers.Edited(answer) : null;
        if (told is { Code: ServiceAnswers.Busy })
        {
            // Keys are on their way. They are answered once, and the same edit goes again: still against what the field showed. No call
            // waits for an act that takes long, and Prepare says which one that is.
            var keeps = _host.Prepare();
            (taken, answer, why) = _host.Edit(expect, text);
            told = taken ? ServiceAnswers.Edited(answer) : null;
            if (told is { Code: ServiceAnswers.Busy })
            {
                return (null, keeps == null ? BusyWords : ServiceAnswers.Plain(keeps), true);
            }
        }
        _changed = true;
        if (told?.Made is { Unreadable: null } made && made.Is(shown) && made.Digest == ServiceAnswers.Hash(text) && _opening == shown.Opening)
        {
            made = shown.At(made, text);
            Set.Hold(made);
            return (made, null, false);
        }
        // What the window shows may be no more.
        _unread = true;
        return (null, !taken ? ServiceAnswers.Plain(why) : told?.Code == ServiceAnswers.Stale ? SessionGate.Changed : SessionFeed.OutcomeUnknown, false);
    }

    /// <summary>The solver gives the field's refused text up: the field shows what the session has now.</summary>
    public void Take()
    {
        _unread = true;
        Refresh(true);
        Field.Take();
        _changed = true;
    }

    /// <summary>Asks the session for its documents, for a question that is about all of them.</summary>
    public void Look()
    {
        Gather?.Invoke();
        _host.Prepare();
        _unread = _opening != null;
        Refresh(true);
    }

    /// <summary>The solver leaves. First they are asked about what the exit cannot keep: the field's refused text and the losses of the
    /// window's other parts. Nothing is sent before their yes, so a no has changed nothing. Then the session writes itself with every
    /// unsaved document into its log, from where its next opening brings them back (app.exit), for exactly the unsaved documents that
    /// the window shows. <paramref name="decided"/> is the question that they decided on: they go while it named all that would be lost,
    /// and are asked anew otherwise. An exit for another state than the session's does nothing: they see what would be lost now, and
    /// their yes asks for the exit again, for exactly what that question named.</summary>
    public Parting Leave(UserEvent asked, IReadOnlyList<Loss> others, Parting? decided = null)
    {
        var words = new List<string>();
        var losses = new List<Loss>();
        Give();
        // A yes is for the solve that it was asked about. The exit of a question that has its own says that itself.
        if (decided is { Next: null } && decided.Of != _opening) decided = null;
        if (decided is { Mark: { } about })
        {
            // The decision is for nothing that came since, so the session is asked for its documents once more.
            _unread = _opening != null;
            Refresh(true);
            if (about == State() && Agreed(decided, others)) return Parting.None;
        }
        if (!UnitEnd.Closes && !Agreed(decided, others))
        {
            return new Parting(Unwritten().ToArray(), Rest(others).ToArray(), null, Of: _opening);
        }
        bool unitExitFailed = false;
        if (_opening is { } opening && !_absent.ContainsKey("documents"))
        {
            var shown = decided?.Next ?? new ToldUnsaved(opening, Unsaved.Select(UnsavedMark.Of).ToArray());
            Exits?.Invoke();
            var did = Send(Exit, new { }, asked, Expect.Unsaved(shown.Opening, shown.Documents));
            var told = did.Why == null ? ServiceAnswers.Exited(did.Call?.Receipt) : null;
            // The solver sees what the session has now, and decides on that.
            Refresh(true);
            if (told == null || told.Documents < shown.Documents.Count)
            {
                words.Add($"The session was not saved: {did.Why ?? SessionFeed.OutcomeUnknown}");
                if (ServiceAnswers.Unsaved(did.Call?.Answer) is { } now)
                {
                    losses.AddRange(now.Documents.Select(mark => Find(mark.Document) is { } document ? new Loss(document.Name, document.Id, Saved: true) : new Loss(mark.Document, Saved: true)));
                    losses.AddRange(Rest(others));
                    words.AddRange(Unwritten());
                    var retry = new Parting(words, losses, null, now, now.Opening);
                    if (UnitEnd.Closes && decided is null) return Leave(asked, others, retry);
                    if (UnitEnd.Closes) return UnitLeaveFallback(true, now.Documents.Count > 0 || shown.Documents.Count > 0, others);
                    return retry;
                }
                if (_failed is { } failed)
                {
                    words.Add($"Its documents cannot be read, and more may be unsaved: {failed}");
                }
                losses.AddRange(Set.Documents.Where(document => document.Dirty).Select(document => new Loss(document.Name, document.Id)));
                unitExitFailed = true;
            }
            else
            {
                if (told.Unwritten is { } file)
                {
                    words.Add($"`{file}` was not written: {told.Why}");
                    unitExitFailed = true;
                }
                if (told.NoLog is { } none) words.Add($"The solve itself is saved; {none}");
                if (told.Unconfirmed) words.Add((told.File is { } kept ? $"`{kept}` was written and read back" : "The open texts were written and read back") + ServiceAnswers.Unconfirmed);
            }
            if (UnitEnd.Closes) return UnitLeaveFallback(unitExitFailed, shown.Documents.Count > 0, others);
        }
        if (UnitEnd.Closes) return UnitLeaveFallback(false, false, others);
        // The session has kept every text, and the solver agreed to the rest.
        if (words.Count == 0 && Agreed(decided, others)) return Parting.None;
        losses.AddRange(Rest(others));
        words.AddRange(Unwritten());
        return new Parting(words, losses, State(), Of: _opening);
    }

    // How often a run that asks nobody tries the exit again: the session may have changed on the way.
    private const int Tries = 3;

    /// <summary>The same where nobody may be there to answer. What <paramref name="passes"/> lets pass counts as the solver's yes, so the
    /// session still writes itself and its clock stops.</summary>
    public Parting Leave(UserEvent asked, IReadOnlyList<Loss> others, Parting? decided, Func<Parting, bool> passes)
    {
        var parting = Leave(asked, others, decided);
        for (int tried = 0; !parting.Goes; tried++)
        {
            // No exit keeps these texts any more.
            if (tried == Tries) parting = parting with { Losses = parting.Losses.Select(loss => loss with { Saved = false }).ToArray(), Next = null, Mark = "" };
            if (!passes(parting)) return parting;
            if (parting.Mark != null) return Parting.None;
            parting = Leave(asked, others, parting);
        }
        return parting;
    }

    /// <summary>What a switch of the solve would lose beside the documents (<see cref="AtStake"/>).</summary>
    public Func<IReadOnlyList<Loss>> Drops { get; set; } = () => Array.Empty<Loss>();
    private IReadOnlyList<Loss> _named = Array.Empty<Loss>();

    /// <summary>Runs right before the exit goes out, which stops the solve's clock.</summary>
    public Action? Exits { get; set; }

    private Parting UnitLeaveFallback(bool exitFailed, bool hadUnsaved, IReadOnlyList<Loss> others)
    {
        if (exitFailed)
        {
            foreach (var doc in Set.Documents.Where(d => d.Dirty)) UnitEnd.Keeps(doc.Text);
            // The session has texts that nobody here can read.
            if (hadUnsaved && _failed != null) UnitEnd.Loses();
        }
        if (Field.Kept is { } kept) UnitEnd.Keeps(kept.Text);
        foreach (var (_, text) in Notebooks.Kept) UnitEnd.Keeps(text);
        if (others.Any(l => l.Text)) UnitEnd.Unentered();
        return new Parting(Array.Empty<string>(), Array.Empty<Loss>(), null);
    }

    // What the session cannot keep: the field's refused text and the other parts' losses.
    private IEnumerable<Loss> Rest(IReadOnlyList<Loss> others) =>
        (Field.Kept is { } text ? new[] { new Loss($"{text.Name}: the text that the session did not take", Copies: true, Of: text.Text) } : Array.Empty<Loss>())
        .Concat(Notebooks.Kept.Select(one => new Loss($"{one.Name}: the text that the session did not take", Copies: true, Of: one.Text))).Concat(others);

    // The files that wait for the solver's yes, such as one that they chose while the window was closing. The question of the close takes
    // the place of the one about a file.
    private IEnumerable<string> Unwritten() =>
        (_asked is { } asked ? _there.Prepend(asked) : _there).Select(file => $"`{file.File}` was not written: it is there already").Distinct();

    // Whether the solver's yes covers all that the exit does not keep now: at once, where that is nothing.
    private bool Agreed(Parting? decided, IReadOnlyList<Loss> others) =>
        Unwritten().All(line => decided?.Words.Contains(line) == true) && AtStake.Covers(decided?.Losses ?? Array.Empty<Loss>(), Rest(others).ToArray());

    // The documents as the window shows them, and whether it knows of a change that it has not read.
    private string State() => JsonSerializer.Serialize(new { _opening, _moved, _unread, unsaved = Expect.Unsaved("", Unsaved.Select(UnsavedMark.Of)) });

    /// <summary>One step of the window: a new session's services, the documents that a command changed, and the answers
    /// whose jobs ended. It asks the host only after a receipt or a result that calls for it.</summary>
    public void Settle()
    {
        // What waited goes before anything is read anew.
        if (Unsent.Why != null && !_host.Waits)
        {
            ReadTexts();
            Unsent.Go();
        }
        if (_opening != null)
        {
            if (_host.KeepTexts(false) is var news && news != _news)
            {
                (_news, _unread) = (news, true);
            }
            if (_looking && --_looks <= 0) (_looks, _unread) = (LookSteps, true);
            Refresh(false);
            TakeResults();
            if (!_unread && !_begin && _logs.Count > 0 && _awaited.Count == 0 && _logs.Dequeue() is var log && Set.Documents.Any(document => document.Held == log && document.Lamp == CompileLamp.NotCompiled))
            {
                Await(Compile, new { document = log.Id }, null, log, log.File, null, true);
            }
        }
        // Another document, or other bytes of the log: the question was about what is shown no more.
        Question.Shown(Set.Active);
        BindTexts();
    }

    /// <summary>The host took a version of a module of the solver's own (m6h_set_program), which is the session's active one from
    /// then on. Whether a recording plays depends on it.</summary>
    public void Activated() => _unread |= _opening != null;

    /// <summary>Whether the window has the documents of the open session as they are now.</summary>
    public bool Read => _opening != null && !_begin && !_unread;

    /// <summary>The main views that the window draws changed: the session's views, and whether they still follow it, are read
    /// again.</summary>
    public void ViewsChanged()
    {
        if (_opening != null)
        {
            ReadServices();
            _viewsUnread = true;
        }
    }

    // The receipts.

    private void Follow(CommandReceipt receipt)
    {
        var lost = _seen > 0 && receipt.Sequence != _seen + 1;
        _seen = receipt.Sequence;
        if (receipt.Opening != (_opening ?? ""))
        {
            Enter(receipt.Opening);
        }
        else if (lost)
        {
            // What the lost ones did is not known, so all of it is read again.
            _moved++;
            _unread = _viewsUnread = _gap = true;
        }
        if (receipt.Opens)
        {
            return;
        }
        var ran = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;
        if (receipt.Job is { } job && _awaited.Find(one => one.Job == job && one.Row == receipt.Row) is { } awaited)
        {
            awaited.End = receipt;
            if (!ran)
            {
                _awaited.Remove(awaited);
                // The file came to be there after the export was admitted.
                if (awaited is { Row: Export or MacroExport or Certificate, File: { } file } && Meets(receipt))
                {
                    Asking(awaited.Row != Export ? new Replacing(awaited.Row, _session, file, null, Payload: awaited.Format) : new Replacing(Export, _session, file, awaited.Format));
                }
                if (awaited.Row == MacroCheck) Macros.EndCheck(job);
            }
        }
        Macros.Follow(receipt);
        // Another part of the window may send these rows too, so they are followed whatever sent them.
        if (receipt.Row is not { } row || !ran && receipt.Outcome != CommandOutcome.Unknown)
        {
            return;
        }
        if (row.StartsWith("file.document.", StringComparison.Ordinal) && row != Compile || RecordingCall.Is(row) || row == BoxRow)
        {
            _moved++;
            _unread = true;
        }
        _viewsUnread |= row.StartsWith("view.", StringComparison.Ordinal);
        if (ran && row is Start or Stop)
        {
            Recording = row == Start ? ServiceAnswers.Given(receipt, "name") : null;
            Set.Record(Recording != null);
            _changed = true;
        }
    }

    // Another opening of a session, or none. The documents, folder names, jobs and recorder of the earlier one are not its own.
    private void Enter(string? opening)
    {
        _opening = string.IsNullOrEmpty(opening) ? null : opening;
        _session = ServiceAnswers.Session(_opening ?? "", null);
        _moved++;
        _begin = _first = _unread = _viewsUnread = _opening != null;
        (_gap, _failed, _pause, _waits, _wanted, _recordings, Recording) = (false, null, 0, 0, null, null, null);
        Back = Kept = Array.Empty<string>();
        (Box, Note, _looking, _strange) = (Array.Empty<BoxFile>(), null, false, Array.Empty<string>());
        (_news, _keeping, _stuck, _brought) = (0, null, null, null);
        _absent.Clear();
        _off.Clear();
        _awaited.Clear();
        _logs.Clear();
        _there.Clear();
        _asked = null;
        _views.Clear();
        Question.Forget();
        Macros.Forget();
        foreach (var grant in _grants)
        {
            grant.Name = null;
        }
        Set.Hold(Array.Empty<HeldDocument>());
        Set.Record(false);
        _changed = true;
    }

    // The calls of the host.

    // Sends a row for what the window showed. The feed says a refusal from its receipt; a call that was not taken has none.
    private Did Send(string row, object args, UserEvent? asked, string expect)
    {
        var call = _host.Send(row, JsonSerializer.Serialize(args), asked, expect);
        var did = call switch
        {
            { State: SentState.Running } => new Did(null, Call: call),
            { State: SentState.NotSent } => new Did(ServiceAnswers.Plain(call.Why), Call: call),
            { Receipt: null } => Unknown(),
            { Receipt.Outcome: CommandOutcome.Unknown } => Unknown(true),
            { Receipt: { Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect } receipt } => new Did(null, Call: call, Told: ServiceAnswers.Row(receipt)),
            _ => new Did(RowWords.Plain(call.Receipt.Message) ?? "refused", true, call),
        };
        // What the window shows may be no more.
        _unread |= did.Why != null;
        return did;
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
        if (_opening == null || !_begin && !_unread && !_viewsUnread)
        {
            return null;
        }
        if (!now && _waits > 0)
        {
            _waits--;
            return _failed;
        }
        var why = (_begin ? Begin() : null) ?? (_unread ? ReadDocuments() : null);
        var views = why == null && _viewsUnread ? ReadViews() : null;
        _changed |= _failed != why;
        _failed = why;
        (_waits, _pause) = why == null && views == null ? (0, 0) : (_pause, Math.Clamp(_pause * 2, 1, LongestPause));
        return why;
    }

    // What a new session gets: the folders in their order, and the modules' versions.
    private string? Begin()
    {
        if (ReadServices() is { } why) return why;
        if (StartFolder is { Length: > 0 } start && Directory.Exists(start) && !_grants.Any(one => SameFolder(one.Folder, start)))
            _grants.Add(new Grant { Folder = start });
        foreach (var grant in _absent.ContainsKey("documents") ? Array.Empty<Grant>() : _grants.ToArray())
        {
            var (taken, answer, _) = _host.OpenFolder(grant.Folder);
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
        // The session opened the folders of its own documents first, so a name may be another folder's than it was here.
        _off.UnionWith(_given.Where(one => one.Value.Name != one.Key).Select(one => one.Key));
        _begin = false;
        return null;
    }

    private string? ReadServices()
    {
        var (taken, answer, why) = _host.Services();
        if (!taken || ServiceAnswers.Services(answer) is not { } absent)
        {
            return taken ? ServiceAnswers.Unreadable : ServiceAnswers.Plain(why);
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
    private string? ReadDocuments()
    {
        if (_absent.ContainsKey("documents"))
        {
            _unread = false;
            return null;
        }
        var (taken, answer, why) = _host.Documents();
        if (!taken || ServiceAnswers.Inventory(answer) is not { } told)
        {
            return taken ? ServiceAnswers.Unreadable : ServiceAnswers.Plain(why);
        }
        // Another session is open by now, and its receipt is on its way.
        if (told.Session.Opening != _opening)
        {
            return SessionGate.Changed;
        }
        var held = new List<HeldDocument>();
        foreach (var one in told.Documents)
        {
            // The text is read only when it is another one.
            if (one.Place != HeldDocument.Changed && Find(one.Id)?.Held is { } had && had.Is(one) && (had.Edit, had.Digest) == (one.Edit, one.Digest))
            {
                held.Add(one with { Text = had.Text });
                continue;
            }
            // The file's text too, where it is another one: the solver chooses between the two. A file that does not read keeps nothing back.
            if (one.Place == HeldDocument.Changed && _host.DocumentFile(one.Id) is (true, var both, _) && ServiceAnswers.WithFile(both, one) is { } looked)
            {
                held.Add(looked);
                continue;
            }
            (taken, answer, why) = _host.Document(one.Id);
            if (!taken || ServiceAnswers.Contents(answer, one) is not { } read)
            {
                return taken ? ServiceAnswers.Unreadable : ServiceAnswers.Plain(why);
            }
            held.Add(read);
        }
        _unread = false;
        Set.CopyFolders = CopyFolders(Copy?.Invoke());
        Set.Hold(held);
        foreach (var document in Set.Documents) document.Pinned = told.Pinned.GetValueOrDefault(document.Id, document.Pinned);
        (_session, _recordings, Back, Kept) = (told.Session, told.Recordings, told.Back, told.Kept);
        (Box, _looking) = (told.Box, told.Looking);
        if (told.Unknown.Except(_strange).Any())
        {
            Tell(Open, "of a kind that this version does not know, and not shown: " + string.Join(", ", told.Unknown), true);
        }
        _strange = told.Unknown;
        if (_first && told.Active is { } active)
        {
            Set.Activate(active);
            Places();
        }
        if (_first && told.Unread is { } unread)
        {
            Tell(Open, "the last exit's texts were not read: " + unread, true);
        }
        if (_first)
        {
            _brought = Brought();
        }
        Keeps(told.Keeping);
        _first = false;
        Comes();
        _changed = true;
        return null;
    }

    // The document that a row opened is read, and comes into view.
    private void Comes()
    {
        var wanted = _wanted;
        _wanted = null;
        if (wanted == null || Find(wanted.Id) is not { } opened || opened.Kind != DocumentKind.Session && !wanted.Is(opened.Held))
        {
            return;
        }
        Set.Activate(opened.Id);
        // One that was just made has nothing to check yet.
        if (opened is { Kind: DocumentKind.Log, Path: not null })
        {
            _logs.Enqueue(opened.Held!);
        }
        Tell(Open, "opened " + opened.Name);
    }

    private string? ReadViews()
    {
        var (taken, answer, why) = _absent.ContainsKey("views") ? (true, "", "") : _host.Views();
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

    // The rows.

    // Does what the solver asked for, in the session and with the document and the text that the window shows them.
    private Did Act(string command, string? argument, UserEvent? asked, bool replace = false)
    {
        if (Reason(command, argument) is { } no)
        {
            return new Did(no);
        }
        if (Unnamed(command, argument))
        {
            // No dialog asked for it: a program ran the row, or this system has none.
            return new Did(command == Import ? LogImport.NeedsLog : NoPath);
        }
        if (Names(command, argument))
        {
            return Imports(command, argument!, asked);
        }
        var (target, rest) = OnDocument(command) ? Target(command, argument)
            : (null, !string.IsNullOrEmpty(argument) ? argument : command == Check ? Set.Active.Path : command == Stop ? Recording : argument);
        var shown = target?.Held ?? _session;
        var expect = target != null ? Expect.Document(shown) : Expect.Opening(_opening!);
        var recording = RecordingCall.Is(command) ? RecordingCall.Of(rest!) : new RecordingCall("");
        switch (command)
        {
            case New:
                var made = Send(command, new { kind = rest == DocumentSet.NoteWord ? "notebook" : rest }, asked, expect);
                if (made.Why != null || made.Told is not { Made: true, Of: { File: null } of } || of.Kind != DocumentSet.KindOf(rest))
                {
                    return made.Why != null ? made : Unknown();
                }
                Note = rest == DocumentSet.NoteWord ? of : null;
                return Shows(made);
            case Open:
                return OpenFile(rest!, asked, expect);
            case Save:
                return Saved(shown, Send(command, new { document = shown.Id }, asked, expect), command, shown.File);
            case DiskChoice.Row:
                return Choice(target!, shown, rest!);
            case SaveAs:
                var (destination, unnamed) = FileOf(rest!);
                return destination == null ? new Did(unnamed) : Write(new Replacing(command, shown, destination, null), asked, replace);
            case Compile:
                return Await(command, new { document = shown.Id }, asked, shown, shown.File, null, false);
            case Close:
                var closed = Send(command, rest == Discard ? new { document = shown.Id, discard = true } : new { document = shown.Id }, asked, expect);
                if (closed.Why != null || !Of(closed.Told, shown) || closed.Told!.Discarded != shown.Dirty)
                {
                    return closed.Why != null ? closed : Unknown();
                }
                Tell(command, "closed " + target!.Name);
                return closed;
            case Check:
                // The file of the log shown has its name from the session.
                var (read, unopened) = string.IsNullOrWhiteSpace(argument) ? (rest, null) : FileOf(rest!);
                return read == null ? new Did(unopened) : Await(command, new { file = read }, asked, null, read, null, false, expect);
            case Import:
                return Imported(LogImport.Word(argument), asked, expect);
            case Export:
                var (format, named) = Destination(rest);
                var (written, unplaced) = FileOf(named);
                return written == null ? new Did(unplaced) : Write(new Replacing(command, _session, written, format), asked, replace);
            case MacroExport:
                var (targets, exportWhy) = ExportTargets?.Invoke() ?? (Array.Empty<SolveMacro>(), SolveMacros.NeedsMacro);
                if (exportWhy != null || targets.Count == 0) return new Did(exportWhy ?? SolveMacros.NeedsMacro);
                var (mDest, mWhy) = FileOf(rest!);
                return mDest == null ? new Did(mWhy) : Write(new Replacing(command, _session, mDest, null, Payload: JsonSerializer.Serialize(targets.Select(m => new { record = m.Record, version = m.Version }))), asked, replace);
            case Certificate:
                var (macro, notWhy) = _certified is { } kept ? (kept, null) : Certified?.Invoke() ?? (null, SolveMacros.NeedsMacro);
                _certified = null;
                if (macro == null) return new Did(notWhy ?? SolveMacros.NeedsMacro);
                var (place, noPlace) = FileOf(rest!);
                return place == null ? new Did(noPlace) : Write(new Replacing(command, _session, place, null, Payload: macro.Reference), asked, replace);
            case MacroCheck:
                var (mFile, chkWhy) = FileOf(rest!);
                if (mFile == null) return new Did(chkWhy);
                var chkDid = Await(command, new { file = mFile }, asked, null, mFile, null, false, expect);
                if (chkDid.Why == null && chkDid.Call is { Job: { } chkJob }) Macros.BeginCheck(chkJob, mFile, _opening!);
                return chkDid;
            case MacroImport:
                return ImportMacros(MacroFiles.Word(argument), asked, expect);
            case Start:
                return Send(command, new { name = recording.Name }, asked, expect);
            case Stop:
                return Send(command, new { recording = recording.Name }, asked, expect);
            case Play:
                // Whether a recording plays can change without a receipt of its own.
                _unread = true;
                Refresh(true);
                return Unplayable(recording) is { } silent ? new Did(silent)
                    : Send(command, recording.Step is { } from ? new { recording = recording.Name, from } : new { recording = recording.Name }, asked, expect);
            case Convert:
                return Send(command, new { recording = recording.Name, target = recording.Beside }, asked, expect);
            default:
                return Send(command, new { view = rest!.Trim() }, asked, expect);
        }
    }

    // The solver looks at the other text of a document whose file changed, or goes on with one of the two. The host does it where the
    // document and the file are still what the window shows, and writes no file: a save does.
    private Did Choice(Document of, HeldDocument shown, string word)
    {
        if (word == DiskChoice.ShowWord)
        {
            Set.Disk(of.Id, word);
        }
        else
        {
            var disk = shown.Disk!;
            var takes = word == DiskChoice.FileWord;
            var (taken, answer, why) = _host.Choose(Expect.Document(shown), disk.Digest, takes ? "file" : "text");
            var told = taken ? ServiceAnswers.Chosen(answer) : null;
            // What the session has unsaved is another list by now, also where nobody knows what was done.
            _moved++;
            if (told?.Made is not { Place: null } made || !made.Is(shown) || made.Digest != (takes ? disk.Digest : shown.Digest))
            {
                _unread = true;
                return new Did(!taken ? ServiceAnswers.Plain(why) : told?.Code == ServiceAnswers.Stale ? DiskChoice.Moved : SessionFeed.OutcomeUnknown);
            }
            Set.Hold(made);
            if (takes && made.Kind == DocumentKind.Log)
            {
                _logs.Enqueue(made);
            }
        }
        _changed = true;
        Tell(DiskChoice.Row, DiskChoice.Said(word, of));
        return default;
    }

    // An import from a file opens its log first. That one is shown by then, and the row asks about it as ever.
    private Did Imports(string command, string path, UserEvent? asked) => command == MacroImport ? Act(MacroCheck, path, asked)
        : Act(Open, path, asked) is { Why: not null } not ? not : Act(Import, null, asked);

    // The bar of an import names what goes with it. Its Confirm is for these things, and for nothing that came since.
    private IReadOnlyList<Loss> Replaced() => AtStake.OfAnImport(Drops(), _feed.Jobs.Live);

    private void AskImport(Document log)
    {
        _named = Replaced();
        Tell(Import, Question.AskLive(log, _named.Count == 0 ? "" : $" {Loss.Lost} {string.Join("; ", _named.Select(loss => loss.Words))}."));
    }

    // The import of the log shown: the check of its file, the question on its pane, and the bar's answer. The host makes one entry
    // of it and keeps the solve from before; nothing else is sent, and the receipt brings the new state as any commit's does.
    private Did Imported(string? word, UserEvent? asked, string expect)
    {
        var log = Set.Active;
        if (word == LogImport.CancelWord)
        {
            Question.Close();
            Tell(Import, LogImport.CancelledLine(log));
            return default;
        }
        if (word == null)
        {
            if (!Question.Stands(log))
            {
                return Await(Check, new { file = log.Held!.File }, asked, null, log.Held.File, null, false, expect, log.Held);
            }
            AskImport(log);
            return default;
        }
        if (LogImport.IsBarPress(asked) && Question.AskingOf(log) && !AtStake.Covers(_named, Replaced()))
        {
            AskImport(log);
            return default;
        }
        if (Question.Take(log, asked) is not { } told)
        {
            return new Did(LogImport.SolversOwn);
        }
        var did = Send(Import, new { @checked = new { file = told.File, sha256 = told.Digest }, confirm = true }, asked! with { Confirms = true }, expect);
        if (did.Why == null && did.Call is not { Receipt.Outcome: CommandOutcome.Committed })
        {
            did = Unknown();
        }
        if (did.Why != null)
        {
            // The file or the solve may be another one by now: the next question comes from a new check.
            Question.Drop(told.File, told.Digest);
            return did;
        }
        Tell(Import, LogImport.DoneLine(log, LogImport.Kept(did.Call!.Answer)) + (TreeWords.LeftOut(did.Call!.Answer) is { } left ? ". " + left : ""));
        return did;
    }

    // A check of a file ended. One that passed stands for an import of these bytes; an import that waits for it asks, where its log
    // is still the document shown at these bytes.
    private void Checked(Awaited job, ToldFinding found, string answer)
    {
        var passes = found is { State: not null, Problems.Count: 0 } && found.Gates.All(gate => gate.Passed);
        if (passes)
        {
            Question.Pass(found.Of, found.Digest);
            // What the moves alone leave behind stays in the file: the engine's own sentence, before the yes and after it (P3.23).
            if (TreeWords.LeftOut(answer) is { } left) Question.Says(found.Of, found.Digest, left);
        }
        if (job.For is not { } asked || Find(asked.Id) is not { } log || !asked.Is(log.Held) || log.Held!.Edit != asked.Edit)
        {
            return;
        }
        if (found.Digest != asked.Digest)
        {
            Tell(Import, LogImport.OtherFile, true);
            return;
        }
        Set.Compiled(asked, found.Problems, found.Gates, found.State);
        _changed = true;
        if (!passes)
        {
            Tell(Import, LogImport.Failed(log), true);
        }
        else if (log == Set.Active)
        {
            AskImport(log);
        }
    }

    private Did ImportMacros(string? word, UserEvent? asked, string expect)
    {
        if (word == MacroFiles.CancelWord) { Macros.Close(); return default; }
        if (!MacroFiles.IsSheetPress(asked)) return new Did(MacroFiles.SolversOwn);
        if (Macros.Take(asked, JumbleOn) is not { } plan) return new Did(Macros.ImportReason(JumbleOn) ?? MacroFiles.NeedsCheck);
        var payload = new Dictionary<string, object> { ["checked"] = new { file = plan.File, sha256 = plan.Sha256, check = plan.Check }, ["confirm"] = true };
        if (plan.LeaveOut.Count > 0) payload["leave_out"] = plan.LeaveOut;
        if (plan.Rename.Count > 0) payload["rename"] = plan.Rename;
        try
        {
            var did = Send(MacroImport, payload, asked! with { Confirms = true }, expect);
            if (did.Why == null && did.Call is not { Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect }) did = Unknown();
            if (did.Why == null) Tell(MacroImport, MacroFiles.DoneLine(plan));
            return did;
        }
        finally { Macros.EndImport(); }
    }

    // A Save As or an export. A file that is there stays until the solver says that it goes (replace), and they are asked.
    private Did Write(Replacing file, UserEvent? asked, bool replace)
    {
        var did = file.Row == Export
            ? Await(Export, new { history = SessionId, format = file.Format, destination = file.File, notebooks = false }, asked, null, file.File, file.Format, false, Expect.Opening(file.Of.Opening, replace))
            : file.Row == MacroExport
                ? Await(MacroExport, new { macros = JsonDocument.Parse(file.Payload!).RootElement, destination = file.File }, asked, null, file.File, file.Payload, false, Expect.Opening(file.Of.Opening, replace))
            : file.Row == Certificate
                ? Await(Certificate, new { macro = JsonDocument.Parse(file.Payload!).RootElement, destination = file.File }, asked, null, file.File, file.Payload, false, Expect.Opening(file.Of.Opening, replace))
                : Saved(file.Of, Send(SaveAs, new { document = file.Of.Id, destination = file.File }, asked, Expect.Document(file.Of, replace)), SaveAs, file.File);
        // The call itself says so, or the job that it started and that was over before it returned: the file came in between.
        if (did.Said && (ServiceAnswers.IsThere(did.Call?.Answer) || did.Call is { Job: not null, Receipt: { } end } && Meets(end)))
        {
            Asking(file);
        }
        return did;
    }

    // Whether a job ended because the file that it was to write is there.
    private static bool Meets(CommandReceipt end) => end is { Outcome: CommandOutcome.Refused, Code: ServiceAnswers.Confirm };

    // Whether a row's own receipt is of the document at the text that the window showed.
    private static bool Of(ToldRow? told, HeldDocument shown) => told != null && told.Of.Is(shown) && told.Of.Edit == shown.Edit && (shown.Kind == DocumentKind.Session || told.Of.Digest == shown.Digest);

    // The document that the row's own receipt names comes into view once the session's documents are read.
    private Did Shows(Did did)
    {
        (_wanted, _unread) = (did.Told!.Of, true);
        Refresh(true);
        return did;
    }

    private Did OpenFile(string argument, UserEvent? asked, string expect)
    {
        // A word that is no path names a tab. What a path means is the host's to say.
        if (!IsPath(argument) && Tab(argument) is { } tab)
        {
            _wanted = null;
            Set.Activate(tab.Id);
            _changed = true;
            Tell(Open, "opened " + tab.Name);
            return default;
        }
        var (file, why) = FileOf(argument);
        if (file == null)
        {
            return new Did(why);
        }
        var did = Send(Open, new { file }, asked, expect);
        // The document that has the file may have another name of it, and it may be the session's own log.
        return did.Why != null ? did : did.Told != null ? Shows(did) : Unknown();
    }

    // The receipt of a save names the file that has the text now. The session's own log has a name of its own until one is chosen.
    // A session of which no log can be made has no file: its save keeps the open texts with the solve, or is refused.
    private Did Saved(HeldDocument shown, Did did, string row, string? file)
    {
        if (did.Why == null && row == Save && shown.Kind == DocumentKind.Session && Of(did.Told, shown) && did.Told!.Of is { File: null, Digest: "", Dirty: false })
        {
            Tell(row, "the open texts are saved with the solve, for its next opening" + did.Told.Without);
            return did;
        }
        if (did.Why != null || !Of(did.Told, shown) || did.Told!.Of is not { File: { } saved, Digest.Length: > 0 } of || saved != (file ?? saved) || shown.Kind == DocumentKind.Session && of.Dirty)
        {
            return did.Why != null ? did : Unknown();
        }
        Tell(row, "saved " + (shown.Kind == DocumentKind.Session ? Set.Documents[0].Name : Path.GetFileName(saved)) + did.Told.Without + (row == SaveAs ? Set.SameNameNote(shown, saved) : ""));
        return did;
    }

    // Why the session's list says that a recording does not play as asked. One that is not listed is the host's to refuse.
    private string? Unplayable(RecordingCall call) =>
        _recordings?.FirstOrDefault(one => one.Name == call.Name) is not { } recording ? null
        : recording.Why ?? (call.Step >= recording.Steps ? $"`{call.Name}` has no step {call.Step}; its steps are counted from 0" : null);

    private Did Await(string row, object args, UserEvent? asked, HeldDocument? of, string? file, string? format, bool quiet, string? expect = null, HeldDocument? import = null)
    {
        var folder = FolderOf(file);
        var did = Send(row, args, asked, expect ?? Expect.Document(of!));
        if (did.Why == null && did.Call is { Job: { } job } call)
        {
            _awaited.Add(new Awaited(row, job, of, file, folder, format, quiet) { End = call.State == SentState.Ended ? call.Receipt : null, For = import });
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
            _awaited.Remove(job);
            // The answer that the job's last receipt names, once. One that is not wholly that job's is none.
            if (job.End is not { Command: { } command, Request: { } request, Result: var (type, digest) } || _host.Result(command, request, digest) is not (true, var answer, _)
                || ServiceAnswers.Result(answer) is not { Value: { } value } result
                || (result.Owner, result.Job, result.Row, result.Command, result.Request, result.Type, result.Digest, result.Opening) != (SessionId, job.Job, job.Row, command, request, type, digest, _opening)
                || !Take(job, value))
            {
                Unanswered(job);
            }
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
        if (job.Row is Export or MacroExport or Certificate)
        {
            if (ServiceAnswers.Exported(value) != (job.Row == MacroExport ? "c600-macro-set" : job.Row == Certificate ? "c600-macro-certificate" : job.Format!, job.File!))
            {
                return false;
            }
            if (SameFolder(job.Folder, FolderOf(job.File)))
            {
                Tell(job.Row, "saved " + Path.GetFileName(job.File) + ServiceAnswers.Without(value) + (job.Row == MacroExport ? "; " + MacroFiles.NoSockets.TrimEnd('.') : ""));
            }
            return true;
        }
        if (job.Row == MacroCheck)
        {
            if (MacroFiles.ReadCheck(value, _opening!, _feed.Last?.Moment) is not { } check || check.File != job.File) return false;
            Macros.TakeCheck(job.Job, check, KnownMacros?.Invoke()); return true;
        }
        if (ServiceAnswers.Found(value, job.Row == Check ? "file" : "document") is not { } found || found.Of != (job.Of?.Id ?? job.File))
        {
            return false;
        }
        if (job.Of is not { } asked)
        {
            Checked(job, found, value.GetRawText());
            if (job.For == null && SameFolder(job.Folder, FolderOf(job.File)))
            {
                // The file may have changed since its check read it, so the message names the bytes.
                Tell(job.Row, $"{job.File} as read · {found.Digest} · {found.Problems.Concat(found.Gates.Select(gate => gate.Detail)).FirstOrDefault() ?? CompileLamp.Clean.Word()}");
            }
            return true;
        }
        if ((found.Edit, found.Digest) != (asked.Edit, asked.Digest) || Set.Compiled(asked, found.Problems, found.Gates, found.State) is not { } compiled)
        {
            return found.Edit != null;
        }
        _changed = true;
        if (!job.Quiet)
        {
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
        var cut = text.LastIndexOf(':');
        if (command == DiskChoice.Row)
        {
            return cut >= 0 ? Named(text[..cut], text[(cut + 1)..]) : (Set.Active, text);
        }
        if (command != Close)
        {
            return Named(text, null);
        }
        return text == Discard ? (Set.Active, Discard) : cut >= 0 && text[(cut + 1)..] is Discard or "true" ? Named(text[..cut], Discard) : Named(text, null);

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

    /// <summary>The path for a row of files that the solver typed where no dialog shows, or why there is none: in a unit inside its
    /// `files` folder, and elsewhere a full one.</summary>
    public static (string? Path, string? Why) Typed(string typed, bool there)
    {
        if (StartFolder is not { Length: > 0 } start)
        {
            return FileChoice.ResolveTyped(null, null, typed, false, there);
        }
        var prefix = Path.GetFileName(Path.TrimEndingDirectorySeparator(start));
        var (_, inside, why) = FileChoice.ResolveIn(start, typed, prefix, there);
        return (inside == null ? null : prefix + "/" + inside, why);
    }

    // The host's name of a file, or null and why there is none. In a unit (`StartFolder` set), every path stays strictly
    // inside the unit's `files` folder. Outside a unit, a full path opens its folder to the session first.
    private (string? File, string? Why) FileOf(string typed)
    {
        if (StartFolder is { Length: > 0 } start)
        {
            var prefix = Path.GetFileName(Path.TrimEndingDirectorySeparator(start));
            var (_, rel, bad) = FileChoice.ResolveIn(start, typed, prefix);
            return rel == null ? (null, bad) : _off.Contains(prefix) ? (null, $"the folder of `{prefix}/{rel}` is not open") : (prefix + "/" + rel, null);
        }
        var path = typed.Trim().Trim('"');
        if (!Path.IsPathFullyQualified(path))
        {
            return _off.Contains(path.Split('/')[0]) ? (null, $"the folder of `{path}` is not open") : (path, null);
        }
        if (Path.GetDirectoryName(path) is not { Length: > 0 } folder || Path.GetFileName(path) is not { Length: > 0 } file)
        {
            return (null, NoPath);
        }
        var (taken, answer, why) = _host.OpenFolder(folder);
        if (!taken || ServiceAnswers.Folder(answer) is not { } name)
        {
            return (null, taken ? ServiceAnswers.Unreadable : ServiceAnswers.Plain(why));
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
