using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

public enum DocumentKind { Session, Log, Script, Notebook }
// In order: empty ring, solid, solid with an outer ring.
public enum CompileLamp { NotCompiled, Clean, Problems }

public static class CompileLampWords
{
    public static string Word(this CompileLamp lamp) => lamp switch
    {
        CompileLamp.NotCompiled => "not compiled",
        CompileLamp.Clean => "compiled clean",
        CompileLamp.Problems => "compiled with problems",
        _ => throw new ArgumentOutOfRangeException(nameof(lamp)),
    };
}

public sealed record LogGate(string Name, bool Passed, string Detail);
public sealed record LogFacts(int Moves, string Time, string ModelIdentity, SolvingState Saved);
// State: the digest of the saved state that the host's check bound a log to (K2 P3); the sample compiler gives Facts instead.
public sealed record CompileResult(int Number, string Digest, IReadOnlyList<string> Problems, IReadOnlyList<LogGate> Gates, LogFacts? Facts, string? State = null)
{
    public bool Passed => Problems.Count == 0 && Gates.All(gate => gate.Passed);
}

public interface IDocumentStore
{
    byte[]? Read(string path);
    void Write(string path, byte[] bytes);
}

public sealed class MemoryDocumentStore : IDocumentStore
{
    private readonly Dictionary<string, byte[]> files = new(StringComparer.OrdinalIgnoreCase);
    public int Writes { get; private set; }
    public byte[]? Read(string path) => files.TryGetValue(path, out byte[]? bytes) ? bytes.ToArray() : null;
    public void Write(string path, byte[] bytes)
    {
        files[path] = bytes.ToArray();
        Writes++;
    }
}

public interface IDocumentCompiler
{
    CompileResult Script(int number, string digest, string text);
    CompileResult Log(int number, string digest, string text);
}

public sealed class SampleDocumentCompiler(string modelIdentity, IReadOnlyList<SolvingState> states) : IDocumentCompiler
{
    public CompileResult Script(int number, string digest, string text) => new(number, digest,
        SixCs.Diagnose(text).Where(d => d.Severity == Severity.Error)
            .Select(d => FormattableString.Invariant($"line {d.Line} · {d.Text}")).ToArray(),
        Array.Empty<LogGate>(), null);

    public CompileResult Log(int number, string digest, string text)
    {
        CompileResult BadFormat(string detail) => new(number, digest, Array.Empty<string>(), new[] { new LogGate("format", false, detail) }, null);
        try
        {
            using JsonDocument json = JsonDocument.Parse(text);
            JsonElement log = json.RootElement;
            if (log.ValueKind != JsonValueKind.Object || Value(log, "format") != SampleDocuments.LogFormat)
                return BadFormat("expected the " + SampleDocuments.LogFormat + " format");
            string? stateId = Value(log, "state");
            SolvingState? saved = states.FirstOrDefault(state => state.Id == stateId);
            if (saved == null) return BadFormat("the sample log names an unknown state");
            string? time = Value(log, "time");
            if (time == null || !Regex.IsMatch(time, @"\A[0-9]{2}:[0-5][0-9]:[0-5][0-9]\z"))
                return BadFormat("the sample log needs a time in hh:mm:ss");

            bool matches = Value(log, "model") == modelIdentity;
            string[]? moves = null;
            if (log.TryGetProperty("moves", out JsonElement list) && list.ValueKind == JsonValueKind.Array &&
                list.EnumerateArray().All(move => move.ValueKind == JsonValueKind.String))
                moves = list.EnumerateArray().Select(move => move.GetString()!).ToArray();
            bool hashMatches = moves != null && string.Equals(SampleDocuments.LogHash(saved.Id, moves), Value(log, "hash"),
                StringComparison.OrdinalIgnoreCase);
            var gates = new[]
            {
                new LogGate("format", true, "sample log format and state recognised"),
                new LogGate("model_match", matches, matches ? "model identity matches" : "model identity does not match"),
                new LogGate("moves", moves != null, moves == null ? "the sample move list must contain strings" :
                    "the sample counts moves. LP4's compiler replays each move with its legal witness"),
                new LogGate("final_hash", hashMatches, hashMatches ? "final hash matches" :
                    moves == null ? "final hash unchecked because the move list is invalid" : "final hash does not match"),
                new LogGate("scripts", true, "none embedded"),
            };
            LogFacts? facts = matches && moves != null && hashMatches ? new LogFacts(moves.Length, time, modelIdentity, saved) : null;
            return new CompileResult(number, digest, Array.Empty<string>(), gates, facts);
        }
        catch (JsonException)
        {
            return BadFormat("the sample log is not valid JSON");
        }
    }

    private static string? Value(JsonElement log, string key) =>
        log.TryGetProperty(key, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
}

public static class SampleDocuments
{
    public const string LogExtension = ".sample-log"; // The sample extension. LP4 names the real one.
    public const string MidLogPath = "mid" + LogExtension;
    public const string EndgameLogPath = "endgame" + LogExtension;
    public const string BadLogPath = "bad-hash" + LogExtension;
    // ADR-D03 D11: the sample logs that carry a layout, in a store that is given one: a log of this model, and a log
    // of another model's identity.
    public const string LayoutLogPath = "with-layout" + LogExtension;
    public const string OtherModelLogPath = "other-model" + LogExtension;
    public const string OtherModel = "another model's sample";
    internal const string LogFormat = "magic600-sample-log/1";

    public static string LogText(string modelIdentity, SolvingState state, IReadOnlyList<string> moves, string time, string? layout = null) =>
        WriteLog(modelIdentity, state.Id, moves, time, LogHash(state.Id, moves), layout);

    public static MemoryDocumentStore Store(string modelIdentity, IReadOnlyList<SolvingState> states, IReadOnlyDictionary<string, string> scripts, string? layout = null)
    {
        var store = new MemoryDocumentStore();
        void Put(string path, string text) => store.Write(path, Encoding.UTF8.GetBytes(text));
        string[] moves = { "C01 R01", "C02 R02" };
        Put(MidLogPath, LogText(modelIdentity, states[0], moves, "00:12:34"));
        // ADR-D03 D12: the endgame log is a later log of the same solve: its history goes on from the mid log's.
        Put(EndgameLogPath, LogText(modelIdentity, states[1], moves.Append("C03 R03").ToArray(), "01:23:45"));
        Put(BadLogPath, WriteLog(modelIdentity, states[0].Id, moves, "00:12:34", new string('0', 64)));
        if (layout != null)
        {
            Put(LayoutLogPath, LogText(modelIdentity, states[0], moves, "00:12:34", layout));
            Put(OtherModelLogPath, LogText(OtherModel, states[0], moves, "00:12:34", layout));
        }
        foreach ((string path, string text) in scripts) Put(path, text);
        return store;
    }

    /// <summary>The documents the sample session had open at its last exit, in their order.</summary>
    public static readonly IReadOnlyList<string> OpenAtExit = new[] { MidLogPath, EndgameLogPath, BadLogPath, "census.6cs", "sweep.6cs" };

    /// <summary>D3 (D03-E-13, rev6 R-3): the sample's exit inventory, for the restore at start. The sample session
    /// had <see cref="OpenAtExit"/> open, the session active, nothing dirty; since that exit the file
    /// <paramref name="changed"/> changed on disk (one more line break at its end), so its tab says so and keeps both
    /// versions. Sample data, not a record of a real exit.</summary>
    public static string ExitInventory(MemoryDocumentStore store, IDocumentCompiler compiler, string changed)
    {
        var set = new DocumentSet(store, compiler);
        foreach (string path in OpenAtExit) set.Open(path);
        set.Activate("session");
        string inventory = set.ExitInventory();
        if (store.Read(changed) is { } bytes) store.Write(changed, bytes.Concat(new[] { (byte)'\n' }).ToArray());
        return inventory;
    }

    internal static string LogHash(string stateId, IReadOnlyList<string> moves) =>
        Document.Hash(Encoding.UTF8.GetBytes(stateId + "\n" + string.Join("\n", moves)));

    // A log's layout is the last field, in the form the frame's own store writes one.
    private static string WriteLog(string model, string state, IReadOnlyList<string> moves, string time, string hash, string? layout = null)
    {
        string log = JsonSerializer.Serialize(new { format = LogFormat, model, state, moves, time, hash });
        return layout == null ? log : log.Substring(0, log.Length - 1) + ",\"" + LogLayout.Field + "\":" + layout + "}";
    }
}

// ADR-D03 D3 (D03-E-20): what file.document.open does with its argument. A document already open (by path, then
// by id or name) is activated; a file the store holds is read into a tab; an argument that names neither but matches
// open documents opens the searchable list with it as the query (the palette's route to the overflow list).
public enum OpenRoute { Activate, Read, List, Missing }

// ADR-D03 D3 (D03-E-15): one compile problem as the shared Problems tab lists it: its document and its line (0 when
// the problem has none, such as a log's failed gate).
public sealed record DocumentFeedback(string Source, int Line, string Text);

// K2 gap package 11: one mistake that the live editor found in a text, its place counted from 1 (0 where it names none) and its code; and all that one
// check found, of the text at this digest.
public sealed record TextFinding(string Text, int Line, int Column, string? Code = null);
public sealed record TextCheck(int Number, string Digest, IReadOnlyList<TextFinding> Findings);

// K2 wiring package P3: an open document as the session's own store holds it (renderer/bridge/host/src/services.rs,
// m6h_documents and m6h_document), and so what the window showed of it, which every call about it carries back (Expect).
// File is the host's name of its file, or null while it was never saved; Text is null when its bytes are no text, and
// Unreadable then says so. The digest and whether it is saved are the host's word. Opening is the session's, Number this
// opening of the document, so one that takes its name later is another, and Edit the number of its text. The live session's
// log has a file alone.
public sealed record HeldDocument(string Id, DocumentKind Kind, string? File, string? Text, string Digest, bool Dirty)
{
    public const string Changed = "changed";
    public string Opening { get; init; } = "";
    public long Number { get; init; }
    public long Edit { get; init; }
    public string? Unreadable { get; init; }
    // K2 P4-30: why it has no file, or none that has its text, for a reason outside the program: the host's word for it
    // (DocumentStore::listed), or null. Where: the whole path of a file that it does not have now, for the tab's tip alone.
    // Detached: the name of the file that it had.
    public string? Place { get; init; }
    public string? Where { get; init; }
    public string? Detached { get; init; }
    // K2 A-01: what its file had when the host last read it, where that is not what the document read or saved there (Place is
    // changed); null too where the file did not read.
    public DiskVersion? Disk { get; init; }
    public string? PlaceWords => Place switch
    {
        null => null,
        "folder" => "its folder does not open",
        "file" => "its file does not open",
        Changed => Disk switch
        {
            null => "its file changed on disk and does not open now",
            { Text: null } => "its file changed on disk and is no text",
            _ => "its file changed on disk",
        },
        "held" => "its file is in use by another document",
        _ => "its folder is not open",
    };
    // What the solver can do about it, or null where a save writes the file again.
    public string? PlaceAct => Place == null ? null : File == null ? "open the file again or use Save as"
        : Place != Changed ? null : Disk is { Text: not null } ? DiskChoice.Choose : "use Save as";
    // What the document says of it, with what the solver can do.
    public string? PlaceNote => PlaceWords is not { } words ? null : words + " · the text here is the session's" + (PlaceAct is { } act ? " · " + act : "");
    // This document with what an answer without its place (an edit's) says of its text.
    public HeldDocument At(HeldDocument now, string? text) => now with { Text = text, Place = Place, Where = Where, Detached = Detached, Disk = Disk };
    // The same opening of the same document, at whatever text.
    public bool Is(HeldDocument? other) => other != null && (Opening, Id, Number, Kind) == (other.Opening, other.Id, other.Number, other.Kind);
}

// K2 A-01: a file's bytes as the host read them: their digest, and their text, or null where they are no text.
public sealed record DiskVersion(string Digest, string? Text);

public sealed record DocumentSignature(IReadOnlyList<RailCell>? Ticks, CompileLamp? Lamp, bool Recording, string Tip);
public sealed record DocumentProblem(string DocumentId, int Number, string Text, bool Dimmed);

public sealed class Document
{
    public string Id { get; }
    public DocumentKind Kind { get; }
    public string Name { get; internal set; }
    public string? Path { get; internal set; }
    public string? PathMark => Kind != DocumentKind.Session && Path == null ? "never saved" : null;
    public string Text { get; internal set; } = "";
    public string? SavedDigest { get; internal set; }
    public bool Pinned { get; internal set; }
    public CompileResult? Compile { get; internal set; }
    // K2 gap package 11: the live editor's last check of this document. Where it is of other bytes than Compile, it is the newer one.
    public TextCheck? Check { get; internal set; }
    public string? DiskText { get; internal set; }
    // Whether its file has another text than the document knows of, so that its tab carries the mark.
    public bool DiskChanged => DiskText != null || Held?.Place == HeldDocument.Changed;
    // ADR-D03 D16: the digest of the file's bytes read at the restore, and whether the pane shows the file on disk
    // in place of the contents at exit while both versions are kept (DiskChoice).
    internal string? DiskDigest { get; set; }
    public bool ShowsDisk { get; internal set; }
    public string Shown => ShowsDisk && DiskText != null ? DiskText : Text;
    public string? PlaceNote => ShowsDisk && DiskText != null && Held is { } held
        ? held.PlaceWords + " · " + DiskChoice.ShowsFile + " · " + DiskChoice.Choose : Held?.PlaceNote;
    // K2 P3: what the session's store last said of this document, or null for a document of a set with a store of its own.
    internal HeldDocument? Held { get; set; }
    // K2 P3: whether the session's recorder runs, as the session's tab and the lamp show it. The sample's always does.
    public bool Records { get; internal set; } = true;
    public const string NotRecording = "Recording is off";

    internal Document(string id, DocumentKind kind, string name)
    {
        Id = id;
        Kind = kind;
        Name = name;
    }

    public string Digest => Held?.Digest ?? Hash(Encoding.UTF8.GetBytes(Text));
    public bool Dirty => Kind != DocumentKind.Session && (Held?.Dirty ?? (SavedDigest == null ? Text.Length > 0 : SavedDigest != Digest));
    private CompileResult? CurrentCompile => Compile is { } result && result.Digest == Digest ? result : null;
    private LogFacts? VerifiedFacts => Kind == DocumentKind.Log && CurrentCompile is { Passed: true } result ? result.Facts : null;
    private TextCheck? ScriptCheck => Kind == DocumentKind.Script && Check is { } read && read.Digest == Digest ? read : null;
    public CompileLamp Lamp => ScriptCheck is { } check ? (check.Findings.Count == 0 ? CompileLamp.Clean : CompileLamp.Problems) : CurrentCompile switch
    {
        null => CompileLamp.NotCompiled,
        { Passed: true } => CompileLamp.Clean,
        _ => CompileLamp.Problems,
    };
    public bool Verified => VerifiedFacts != null || Kind == DocumentKind.Log && CurrentCompile is { Passed: true, State: not null };
    // What a passed check found of a log at the bytes it has now, or null (ADR-D03 D10: what an import takes).
    public LogFacts? Facts => VerifiedFacts;
    // Whether a named gate of the log's check passed at the bytes it has now (ADR-D03 D11: model_match alone).
    public bool Passes(string gate) => Kind == DocumentKind.Log && CurrentCompile is { } result && result.Gates.Any(g => g.Name == gate && g.Passed);
    // K2 P4-30: "saved" stands only where the text is in its file.
    public string? Binding => Verified && Held is null or { File: not null, Dirty: false } ? "saved" : null;
    public bool ReadOnly => Kind == DocumentKind.Log && !Verified || Held?.Unreadable != null;
    public string? Reason
    {
        get
        {
            if (Held?.Unreadable is { } unreadable) return unreadable;
            if (Kind != DocumentKind.Log) return null;
            CompileResult? result = CurrentCompile;
            if (result == null) return "not compiled yet";
            if (Verified) return null;
            return result.Gates.FirstOrDefault(gate => !gate.Passed)?.Detail ?? result.Problems.FirstOrDefault() ?? "no verified state";
        }
    }

    public DocumentSignature Signature(SolvingState? live, bool byId)
    {
        if (Kind == DocumentKind.Session)
            return new DocumentSignature(live == null ? null : OrbitRailModel.Cells(live, byId), null, Records, Records ? "recording" : NotRecording);

        string DiskNote(string tip) => Held?.PlaceWords is { } place ? tip + " · " + place + (Held.Where is { } where ? ": " + where : "")
            : DiskText == null ? tip : tip + " · changed on disk since; both versions kept";
        if (VerifiedFacts is { } facts)
        {
            string tip = FormattableString.Invariant($"{facts.Moves} moves · {facts.Time} · {facts.ModelIdentity}");
            return new DocumentSignature(OrbitRailModel.Cells(facts.Saved, byId), null, false, DiskNote(tip));
        }
        CompileLamp lamp = Lamp;
        string words = ScriptCheck is { } check ? (check.Findings.Count == 0 ? "checked clean" : "checked with problems") : lamp.Word();
        return new DocumentSignature(null, lamp, false, DiskNote(words));
    }

    internal static string Hash(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
}

// ADR-D03 D16 (ADR-D01.79, revision 6's R-3; D03-E-13): the words of the choice a document offers when its file
// changed on disk since the exit. The document holds both versions, the contents at exit and the file on disk,
// until the solver chooses with the one row: show, keep or file (DocumentSet.Disk).
public static class DiskChoice
{
    public const string Row = "file.document.disk";
    public const string ShowWord = "show", KeepWord = "keep", FileWord = "file";
    public const string Words = "choose show, keep or file";
    public const string NotChanged = "its file has not changed on disk since the exit";
    public const string ChooseFirst = "its file changed on disk since the exit · choose a version first";
    // The same, of a document that the row names beside the one shown.
    public static string ChooseFirstOf(Document document) => document.Name + " changed on disk since the exit · choose a version first";
    public const string Notice = "Changed on disk since the last exit";
    public const string ShowsKept = "showing the contents at exit", ShowsFile = "showing the file on disk";
    public const string KeepLabel = "Keep exit contents", FileLabel = "Use file on disk";
    public const string ShowTip = "Show the other version in this pane. Nothing changes.";
    public const string KeepTip = "Keep the contents at exit. The file on disk is not written until Save.";
    public const string FileTip = "Take the file on disk. The contents at exit are dropped.";
    // The source of the user event a button of the bar gives its row.
    public const string BarInput = "disk choice bar";
    // K2 A-01: the words for a document of a live solve. Its file may change while the solve is open as well as between two
    // openings, so they name the session's text and no exit.
    public const string Choose = "choose a version first";
    public const string LiveNotice = "Changed on disk", LiveChooseFirst = "its file changed on disk · " + Choose, LiveNotChanged = "its file has not changed on disk";
    public const string ShowsText = "showing the session's text", LiveKeepLabel = "Keep session's text";
    public const string LiveKeepTip = "Keep the session's text. The file on disk is not written until Save.";
    public const string LiveFileTip = "Take the file on disk. The session's text is dropped.";
    // The host did nothing: what the solver chose between is not what is there now.
    public const string Moved = "nothing was chosen: the document or its file changed again";
    private static bool Live(Document document) => document.Held != null;
    private static string Shows(Document document) => document.ShowsDisk ? ShowsFile : Live(document) ? ShowsText : ShowsKept;
    public static string ShowLabel(Document document) => !document.ShowsDisk ? "Show file on disk" : Live(document) ? "Show session's text" : "Show exit contents";
    public static (string Label, string Tip) Keep(Document document) => Live(document) ? (LiveKeepLabel, LiveKeepTip) : (KeepLabel, KeepTip);
    public static (string Label, string Tip) Take(Document document) => (FileLabel, Live(document) ? LiveFileTip : FileTip);
    public static string Line(Document document) => (Live(document) ? LiveNotice : Notice) + " · " + Shows(document);
    // What the frame says after the row ran with a word.
    public static string Said(string word, Document document) => word switch
    {
        ShowWord => Shows(document) + " · " + document.Name,
        KeepWord => (Live(document) ? "kept the session's text · " : "kept the contents at exit · ") + document.Name + " is not written until Save",
        _ when Live(document) => "took the file on disk · the session's text of " + document.Name + " is dropped",
        _ => "took the file on disk · the contents at exit of " + document.Name + " are dropped",
    };
}

public sealed class DocumentSet
{
    private const string NewRow = "file.document.new", OpenRow = "file.document.open", SaveRow = "file.document.save",
        SaveAsRow = "file.document.save_as", CompileRow = "file.document.compile", CloseRow = "file.document.close";
    private const string DiskRow = DiskChoice.Row;
    private const string InventoryFormat = "magic600-document-inventory/1";
    private const string UntitledPrefix = "untitled-";
    private static readonly JsonSerializerOptions InventoryJson = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };
    private sealed record Inventory(string Format, InventoryDocument[] Documents, string Active);
    private sealed record InventoryDocument(string Id, string Kind, string? Path, string? Mark, string? SavedDigest, string Text, bool Pinned);

    private readonly IDocumentStore store;
    private readonly IDocumentCompiler compiler;
    private readonly List<Document> opened = new();
    private int untitledNumber, compileNumber, checkNumber;

    public DocumentSet(IDocumentStore store, IDocumentCompiler compiler)
    {
        this.store = store;
        this.compiler = compiler;
        Active = new Document("session", DocumentKind.Session, "Session");
        opened.Add(Active);
    }

    public IReadOnlyList<Document> Documents => opened.Take(1).Concat(opened.Skip(1).OrderByDescending(doc => doc.Pinned)).ToArray();
    public Document Active { get; private set; }

    // W4.12: in a practice copy, the names of the folders that it has files of its own in. Its files are called as the solve's are.
    public IReadOnlyCollection<string> CopyFolders { get; set; } = Array.Empty<string>();
    public const string CopyTip = "The practice copy's own file: a save does not touch the solve's", CopyUnread = "Open a script of this copy to see its other files";
    public bool OfCopy(Document document) => document.Path is { } path && CopyFolders.Contains(path.Split('/')[0]);
    // The host lists such a folder only once one of its files is open.
    public string? CopyNote => CopyFolders.Count > 0 && !opened.Any(OfCopy) ? CopyUnread : null;

    public bool Activate(string id)
    {
        if (Find(id) is not { } doc) return false;
        Active = doc;
        return true;
    }

    public Document New(DocumentKind kind)
    {
        if (kind is not (DocumentKind.Log or DocumentKind.Script or DocumentKind.Notebook)) throw new ArgumentOutOfRangeException(nameof(kind));
        // The outside review's B-3: a file may be named as a new tab's id would be, and an opened file's id is its
        // path. A new document takes the next number whose id no open document has.
        string id;
        do id = UntitledPrefix + (++untitledNumber).ToString(CultureInfo.InvariantCulture);
        while (Find(id) != null);
        var doc = new Document(id, kind, UntitledName(id, kind));
        opened.Add(doc);
        return Active = doc;
    }

    /// <summary>An open document named by the argument: its path first, then its id or its name.</summary>
    public Document? Named(string argument)
    {
        string name = (argument ?? "").Trim();
        if (name.Length == 0) return null;
        return opened.FirstOrDefault(doc => SamePath(doc.Path, name))
            ?? opened.FirstOrDefault(doc => string.Equals(doc.Id, name, StringComparison.OrdinalIgnoreCase) ||
                                            string.Equals(doc.Name, name, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>What file.document.open does with this argument (D3): see OpenRoute.</summary>
    public OpenRoute Route(string? argument)
    {
        if (string.IsNullOrWhiteSpace(argument)) return OpenRoute.Missing;
        if (opened.Any(doc => SamePath(doc.Path, argument.Trim()))) return OpenRoute.Activate;
        if (store.Read(NormalPath(argument)) != null) return OpenRoute.Read;
        if (Named(argument) != null) return OpenRoute.Activate;
        return Search(argument).Count > 0 ? OpenRoute.List : OpenRoute.Missing;
    }

    public Document? Open(string path)
    {
        if (string.IsNullOrWhiteSpace(path)) return null;
        if (opened.FirstOrDefault(doc => SamePath(doc.Path, path)) is { } alreadyOpen) return Active = alreadyOpen;
        // A file is read under the one spelling of its path, which is then the document's path and its identity.
        if (store.Read(NormalPath(path)) is not { } bytes) return Named(path) is { } named ? Active = named : null;
        path = NormalPath(path);

        DocumentKind kind = path.EndsWith(".6cs", StringComparison.OrdinalIgnoreCase) ? DocumentKind.Script : path.EndsWith(".6nb", StringComparison.OrdinalIgnoreCase) ? DocumentKind.Notebook : DocumentKind.Log;
        // A saved document's identity is its path (ADR-D01.80, rev 6 R-3); a path reused after Save as gets a suffix.
        string id = path;
        for (int n = 2; Find(id) != null; n++) id = path + "#" + n.ToString(CultureInfo.InvariantCulture);
        var doc = new Document(id, kind, Path.GetFileName(path))
        {
            Path = path, Text = Encoding.UTF8.GetString(bytes), SavedDigest = Document.Hash(bytes),
        };
        if (kind == DocumentKind.Log) Compile(doc);
        opened.Add(doc);
        return Active = doc;
    }

    public string? Edit(string id, string text)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (doc.Kind == DocumentKind.Session) return "the session records live";
        if (doc.ReadOnly) return "log is read-only · " + doc.Reason;
        doc.Text = text;
        return null;
    }

    public string? Save(string id)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (Unavailable(doc, SaveRow, null) is { } reason) return reason;
        Write(doc, doc.Path!);
        return null;
    }

    public string? SaveAs(string id, string path)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (Unavailable(doc, SaveAsRow, path) is { } reason) return reason;
        Write(doc, path);
        return null;
    }

    private void Write(Document doc, string path)
    {
        path = NormalPath(path);
        byte[] bytes = Encoding.UTF8.GetBytes(doc.Text);
        string digest = Document.Hash(bytes);
        string name = Path.GetFileName(path);
        store.Write(path, bytes);
        doc.Path = path;
        doc.Name = name;
        doc.SavedDigest = digest;
        Settle(doc);
    }

    private static void Settle(Document doc)
    {
        doc.DiskText = null; doc.DiskDigest = null; doc.ShowsDisk = false;
    }

    // ADR-D03 D16 (ADR-D01.79, revision 6's R-3): the choice between the two versions of a document whose file
    // changed on disk since the exit. "show" flips the version the pane shows. "keep" keeps the contents at exit:
    // the document is then compared with the file as it is on disk, so it reads unsaved until the solver saves.
    // "file" takes the file's bytes, and a log is checked again. Nothing is written to the file.
    public string? Disk(string id, string? word)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (Unavailable(doc, DiskRow, word) is { } reason) return reason;
        if (word == DiskChoice.ShowWord)
        {
            doc.ShowsDisk = !doc.ShowsDisk;
            return null;
        }
        if (word == DiskChoice.FileWord) doc.Text = doc.DiskText!;
        doc.SavedDigest = doc.DiskDigest ?? Document.Hash(Encoding.UTF8.GetBytes(doc.DiskText!));
        Settle(doc);
        if (word == DiskChoice.FileWord && doc.Kind == DocumentKind.Log) Compile(doc);
        return null;
    }

    public string? CompileDocument(string id)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (Unavailable(doc, CompileRow, null) is { } reason) return reason;
        Compile(doc);
        return null;
    }

    private void Compile(Document doc)
    {
        int number = ++compileNumber;
        doc.Compile = doc.Kind == DocumentKind.Script ? compiler.Script(number, doc.Digest, doc.Text) : compiler.Log(number, doc.Digest, doc.Text);
    }

    public string? Close(string id, bool discard)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (Unavailable(doc, CloseRow, discard ? "discard" : null) is { } reason) return reason;
        opened.Remove(doc);
        if (Active == doc) Active = opened[^1];
        return null;
    }

    public string? Pin(string id)
    {
        if (Find(id) is not { } doc) return "no such document";
        if (doc.Kind == DocumentKind.Session) return "the session is always first";
        doc.Pinned = !doc.Pinned;
        return null;
    }

    /// <summary>K2 P3: these are the open documents of the session's store, in its order, and no other is open. A document
    /// that stays keeps its tab, its pin and its last compile; one that is gone closes, also where another has its name now.</summary>
    public void Hold(IReadOnlyList<HeldDocument> held)
    {
        opened.RemoveAll(doc => doc.Kind != DocumentKind.Session && !held.Any(one => one.Is(doc.Held)));
        if (!opened.Contains(Active)) Active = opened[^1];
        foreach (HeldDocument one in held) Hold(one);
    }

    /// <summary>K2 P3: what the session's store says of one document now.</summary>
    public void Hold(HeldDocument held)
    {
        if (Find(held.Id) is { } before && !held.Is(before.Held)) opened.Remove(before);
        if (Find(held.Id) is not { } doc) opened.Add(doc = new Document(held.Id, held.Kind, held.Id));
        doc.Held = held;
        doc.Name = (held.File ?? held.Detached) is { } file ? Path.GetFileName(file)
            : held.Id.StartsWith(UntitledPrefix, StringComparison.Ordinal) ? UntitledName(held.Id, held.Kind) : held.Id;
        doc.Path = held.File;
        doc.Text = held.Text ?? "";
        // K2 A-01: both versions, while its file has another text.
        (doc.DiskText, doc.DiskDigest) = (held.Disk?.Text, held.Disk?.Digest);
        doc.ShowsDisk &= doc.DiskText != null;
        if (held.File == null) doc.SavedDigest = null;
        else if (!held.Dirty) doc.SavedDigest = held.Digest;
        if (!opened.Contains(Active)) Active = doc;
    }

    /// <summary>K2 P3: the session's recorder started or stopped.</summary>
    public void Record(bool on) => opened[0].Records = on;

    /// <summary>X-3: note for Save As when another open script already carries the same file name.</summary>
    public string SameNameNote(HeldDocument of, string saved)
    {
        if (of.Kind != DocumentKind.Script) return "";
        string name = Path.GetFileName(saved);
        return opened.Any(other => other.Kind == DocumentKind.Script && !of.Is(other.Held) && string.Equals(other.Name, name, StringComparison.OrdinalIgnoreCase))
            ? " · another open script also has this name" : "";
    }

    /// <summary>K2 P3: takes the host's compile of a document at the text that it was asked for. Null when that document is
    /// closed, also where another has its name now, or has another text, though of the same bytes: the answer is then
    /// dropped.</summary>
    public Document? Compiled(HeldDocument asked, IReadOnlyList<string> problems, IReadOnlyList<LogGate> gates, string? state)
    {
        if (Find(asked.Id) is not { } doc || !asked.Is(doc.Held) || doc.Held!.Edit != asked.Edit) return null;
        doc.Compile = new CompileResult(++compileNumber, asked.Digest, problems, gates, null, state);
        if (doc.Check?.Digest != asked.Digest) doc.Check = null;
        return doc;
    }

    public IReadOnlyList<DocumentProblem> Problems()
    {
        var rows = new List<DocumentProblem>();
        foreach (Document doc in Documents)
        {
            // K2 P4-30: a file that is not where it was is the document's to say, whatever its check found.
            if (doc.PlaceNote is { } place) rows.Add(new DocumentProblem(doc.Id, 0, place, false));
            if (doc.Compile is not { } result) continue;
            bool dimmed = result.Digest != doc.Digest;
            foreach (string problem in result.Problems.Concat(result.Gates.Where(g => !g.Passed).Select(g => g.Detail)))
            {
                string line = dimmed ? FormattableString.Invariant($"{problem} · compile {result.Number}") : problem;
                rows.Add(new DocumentProblem(doc.Id, result.Number, line, dimmed));
            }
        }
        return rows;
    }

    /// <summary>D3 (D03-E-15): the compile problems as the shared Problems tab lists them, each under its document's
    /// name, with the line a script problem names ("line N · ..."). A stale problem keeps its compile number.</summary>
    public IReadOnlyList<DocumentFeedback> Feedback() => Problems().Select(problem =>
    {
        string source = Find(problem.DocumentId)?.Name ?? problem.DocumentId;
        Match line = Regex.Match(problem.Text, @"\Aline ([0-9]+) · ");
        return line.Success
            ? new DocumentFeedback(source, int.Parse(line.Groups[1].Value, CultureInfo.InvariantCulture), problem.Text.Substring(line.Length))
            : new DocumentFeedback(source, 0, problem.Text);
    }).ToArray();

    /// <summary>K2 gap package 11: takes what the live editor found in the text that this document has now.</summary>
    public void Checked(Document of, IReadOnlyList<TextFinding> found)
    {
        if (opened.Contains(of)) of.Check = new TextCheck(++checkNumber, of.Digest, found.OrderBy(one => one.Line).ThenBy(one => one.Column).ToArray());
    }

    /// <summary>K2 gap package 11: the live window's Problems of the open texts, document by document: what a document says of its file, what the
    /// editor found from the first line on, and what a compile found beside that. The newest check of a text counts. While the text has other
    /// bytes than it had then, its rows are dim and say which check it was.</summary>
    public IReadOnlyList<Problem> Rows()
    {
        var rows = new List<Problem>();
        foreach (Document doc in Documents)
        {
            string now = doc.Digest, name = Documents.Count(one => one.Name == doc.Name) > 1 ? doc.Path ?? doc.Name : doc.Name;
            void Row(Severity severity, TextFinding found, string digest, string check) =>
                rows.Add(new Problem(0, severity, digest == now ? found.Text : found.Text + " · " + check, name, found.Line, null, 1) { At = new TextPlace(doc, digest, found.Column, digest != now, found.Code) });
            if (doc.PlaceNote is { } place) Row(Severity.Warning, new TextFinding(place, 0, 0), now, "");
            foreach (TextFinding found in doc.Check?.Findings ?? Array.Empty<TextFinding>()) Row(Severity.Error, found, doc.Check!.Digest, FormattableString.Invariant($"check {doc.Check.Number}"));
            if (doc.Compile is not { } result || doc.Check is { } check && check.Digest != result.Digest) continue;
            foreach (string problem in result.Problems.Concat(result.Gates.Where(gate => !gate.Passed).Select(gate => gate.Detail)))
                if (doc.Check?.Findings.Any(found => found.Text == problem) != true) Row(Severity.Error, new TextFinding(problem, 0, 0), result.Digest, FormattableString.Invariant($"compile {result.Number}"));
        }
        return rows;
    }

    /// <summary>The width that each tab gets in a strip of this width, or null for a tab that stands behind More…, whose own width
    /// is <paramref name="more"/>. The session and the active document always show, however narrow the strip is, and then the first tabs that
    /// fit.</summary>
    public static float?[] Strip(IReadOnlyList<float> tabs, int active, float width, float separation, float more)
    {
        var strip = new float?[tabs.Count];
        bool all = tabs.Count < 2 || tabs.Sum() + separation * (tabs.Count - 1) <= width;
        float left = Math.Max(0, width - (all ? 0 : more));
        void Give(int at, float wide) { strip[at] = Math.Clamp(left, 0, wide); left -= strip[at]!.Value + separation; }
        if (active > 0) Give(active, Math.Min(tabs[active], Math.Max(left * 2 / 3, left - separation - tabs[0])));
        Give(0, tabs[0]);
        for (int at = 1; at < tabs.Count; at++)
        {
            if (at == active) continue;
            if (tabs[at] > left) break;
            Give(at, tabs[at]);
        }
        return strip;
    }

    public IReadOnlyList<Document> Search(string query)
    {
        string term = query.Trim();
        return Documents.Where(doc => doc.Name.Contains(term, StringComparison.OrdinalIgnoreCase) ||
            (doc.Path?.Contains(term, StringComparison.OrdinalIgnoreCase) ?? false)).ToArray();
    }

    public string ExitInventory() => JsonSerializer.Serialize(new Inventory(InventoryFormat, opened.Skip(1).Select(doc =>
        new InventoryDocument(doc.Id, KindWord(doc.Kind), doc.Path, doc.PathMark, doc.SavedDigest, doc.Text, doc.Pinned)).ToArray(), Active.Id), InventoryJson);

    public static DocumentSet Restore(string inventory, IDocumentStore store, IDocumentCompiler compiler)
    {
        Inventory? saved = JsonSerializer.Deserialize<Inventory>(inventory, InventoryJson);
        if (saved?.Format != InventoryFormat) throw new FormatException("unknown document inventory format");

        var set = new DocumentSet(store, compiler);
        var renamed = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (InventoryDocument entry in saved.Documents)
        {
            DocumentKind kind = entry.Kind switch
            {
                "log" => DocumentKind.Log,
                "script" => DocumentKind.Script,
                _ => throw new FormatException("unknown document kind in the inventory"),
            };
            if (entry.Id.StartsWith(UntitledPrefix, StringComparison.Ordinal) &&
                int.TryParse(entry.Id.AsSpan(UntitledPrefix.Length), NumberStyles.None, CultureInfo.InvariantCulture, out int number))
                set.untitledNumber = Math.Max(set.untitledNumber, number);
            // An inventory written before a path had one spelling still restores: a saved document takes the one
            // spelling of its path, and an identity that was its path takes it too, so a later open finds it.
            string id = entry.Id;
            string? at = entry.Path;
            if (at != null && NormalPath(at) is { Length: > 0 } one && one != at)
            {
                if (id == at) id = one;
                else if (id.StartsWith(at + "#", StringComparison.Ordinal)) id = one + id[at.Length..];
                at = one;
            }
            string unique = id;
            for (int n = 2; set.Find(unique) != null; n++) unique = id + "#" + n.ToString(CultureInfo.InvariantCulture);
            // A hand-edited inventory may give two documents one id: the active id names the first of them.
            renamed.TryAdd(entry.Id, unique);
            string name = at == null ? UntitledName(entry.Id, kind) : Path.GetFileName(at);
            var doc = new Document(unique, kind, name)
            {
                Path = at, Text = entry.Text, SavedDigest = entry.SavedDigest, Pinned = entry.Pinned,
            };
            if (at is { } path)
            {
                if (store.Read(path) is { } bytes && Document.Hash(bytes) is { } onDisk && onDisk != doc.SavedDigest)
                {
                    doc.DiskText = Encoding.UTF8.GetString(bytes);
                    doc.DiskDigest = onDisk;
                }
                if (kind == DocumentKind.Log) set.Compile(doc);
            }
            set.opened.Add(doc);
        }
        set.Activate(renamed.GetValueOrDefault(saved.Active, saved.Active));
        return set;
    }

    public static bool Handles(string command) => command is NewRow or OpenRow or SaveRow or SaveAsRow or CompileRow or CloseRow or DiskRow;

    public string? Unavailable(string command, string? argument) => Unavailable(Active, command, argument);

    internal string? Unavailable(Document doc, string command, string? argument) => command switch
    {
        NewRow when argument is not ("log" or "script" or "notebook" or NoteWord) => "choose log, script or notebook",
        SaveRow or SaveAsRow when doc.Kind == DocumentKind.Session => "the session is saved at exit without a prompt",
        OpenRow or SaveAsRow when string.IsNullOrWhiteSpace(argument) => "give a path",
        SaveAsRow when NormalPath(argument!).Length == 0 => "give a path",
        SaveRow when doc is { Path: null, Held.PlaceWords: { } place } => place + " · use Save as",
        SaveRow when doc.Path == null => "never saved · use Save as",
        SaveAsRow when opened.Any(other => other != doc && SamePath(other.Path, argument!)) => "that path is already open",
        // ADR-D03 D16: while both versions are kept, a save does not write over the file on disk.
        SaveRow when doc.DiskText != null => DiskChoice.ChooseFirst,
        SaveAsRow when doc.DiskText != null && SamePath(doc.Path, argument!) => DiskChoice.ChooseFirst,
        DiskRow when doc.DiskText == null => DiskChoice.NotChanged,
        DiskRow when argument is not (DiskChoice.ShowWord or DiskChoice.KeepWord or DiskChoice.FileWord) => DiskChoice.Words,
        CompileRow when doc.Kind == DocumentKind.Session => "the session records live",
        CloseRow when doc.Kind == DocumentKind.Session => "the session stays open",
        CloseRow when doc.Dirty && argument != "discard" => "unsaved changes · save or discard before closing",
        // The outside review's B-2: a document clean at exit whose file changed since holds two versions and reads
        // as saved, so closing it dropped the contents at exit. The solver chooses first, or discards by name.
        CloseRow when doc.DiskText != null && argument != "discard" => DiskChoice.ChooseFirst,
        _ when !Handles(command) => "unknown document command",
        _ => null,
    };

    public string Execute(string command, string? argument)
    {
        if (Unavailable(command, argument) is { } reason) return reason;
        Document doc = Active;
        switch (command)
        {
            case NewRow:
                return "opened " + New(KindOf(argument)).Name;
            case OpenRow:
                Document? file = Open(argument!);
                if (file == null) return "file missing · " + argument;
                return file.Reason is { } detail ? $"opened {file.Name} read-only · {detail}" : "opened " + file.Name;
            case SaveRow:
                return Save(doc.Id) ?? "saved " + doc.Name;
            case SaveAsRow:
                return SaveAs(doc.Id, argument!) ?? "saved " + doc.Name;
            case CompileRow:
                return CompileDocument(doc.Id) ?? doc.Lamp.Word();
            case CloseRow:
                return Close(doc.Id, argument == "discard") ?? "closed " + doc.Name;
            case DiskRow:
                return Disk(doc.Id, argument) ?? DiskChoice.Said(argument!, doc);
            default:
                return "unknown document command";
        }
    }

    private Document? Find(string id) => opened.FirstOrDefault(doc => doc.Id == id);

    /// <summary>The outside review's B-5: a document's id as a dump may name it. A saved document's id is its path,
    /// which on a real store is a folder of the solver's machine and is on no screen. An id with a folder or a drive
    /// in it reads as its file's name and eight hex digits of the id's SHA-256, so two files of one name stay apart
    /// and no folder is named. Any other id (the session's, an unsaved document's, a file at the store's root) reads
    /// as it is.</summary>
    public static string ScreenId(string id)
    {
        string spelled = id.Replace('\\', '/');
        int cut = spelled.LastIndexOfAny(new[] { '/', ':' });
        if (cut < 0) return id;
        return spelled[(cut + 1)..] + "~" + Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(id)))[..8].ToLowerInvariant();
    }
    private static bool SamePath(string? left, string right) => left != null && string.Equals(NormalPath(left), NormalPath(right), StringComparison.OrdinalIgnoreCase);

    // One spelling of a document's path: no outer spaces, "/" between its parts, no "." part, and ".." taken with
    // the part before it. Two spellings of one file compare as the same path, and a save writes under the one.
    // The one spelling of a path. Its root stays as spelled: the double slash before a server's name with the server
    // and its share, one leading slash, or a drive's letter with its slash. Three slashes or more at the start are
    // one slash and name no server. After the root every empty part and every "." goes, and ".." takes the part
    // before it but never climbs above a root, a server's share included. A path that names nothing below its root
    // is empty.
    internal static string NormalPath(string path)
    {
        string text = path.Trim().Replace('\\', '/');
        string root = "";
        int held = 0;   // the parts after the root's slashes that belong to the root: a server and its share
        if (text.StartsWith("//", StringComparison.Ordinal) && !text.StartsWith("///", StringComparison.Ordinal)) { root = "//"; held = 2; }
        else if (text.StartsWith('/')) root = "/";
        else if (text.Length >= 2 && char.IsAsciiLetter(text[0]) && text[1] == ':') root = text.Length > 2 && text[2] == '/' ? text[..3] : text[..2];

        var parts = new List<string>();
        foreach (string part in text[root.Length..].Split('/'))
        {
            if (part.Length == 0 || part == ".") continue;
            if (part != "..") parts.Add(part);
            else if (parts.Count > held && parts[^1] != "..") parts.RemoveAt(parts.Count - 1);
            else if (!root.EndsWith('/')) parts.Add(part);
        }
        return parts.Count <= held ? "" : root + string.Join("/", parts);
    }
    // P7.2: a new note is a notebook that begins with a text.
    public const string NoteWord = "note";
    public static DocumentKind KindOf(string? word) => word switch { "log" => DocumentKind.Log, "notebook" or NoteWord => DocumentKind.Notebook, _ => DocumentKind.Script };
    private static string KindWord(DocumentKind kind) => kind switch { DocumentKind.Log => "log", DocumentKind.Notebook => "notebook", _ => "script" };
    /// <summary>K2 gap package 11: the name of the script with this id while it has no file, or null for any other id.</summary>
    public static string? UntitledScript(string? id) => id?.StartsWith(UntitledPrefix, StringComparison.Ordinal) == true ? UntitledName(id, DocumentKind.Script) : null;

    private static string UntitledName(string id, DocumentKind kind) => $"Untitled {KindWord(kind)} {id[UntitledPrefix.Length..]}";
}
