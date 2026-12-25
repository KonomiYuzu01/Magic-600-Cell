using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P3, the shell's half: the window's documents, recorder and views are the session's own. The rules are
// renderer/shell/project/SessionServices.cs, run here behind the shell's own gate and feed against a host that answers as
// renderer/bridge/host/src/services.rs does. The window's own wiring is read from its source, because the lab does not
// build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P3Tests() => new (string, Action)[]
    {
        ("K2P3TheWindowShowsTheSessionsOwnDocuments", K2P3TheWindowShowsTheSessionsOwnDocuments),
        ("K2P3AFileIsNamedByItsFolder", K2P3AFileIsNamedByItsFolder),
        ("K2P3EachRowSendsWhatTheTableTakes", K2P3EachRowSendsWhatTheTableTakes),
        ("K2P3AnAbsentServiceGivesTheHostsReason", K2P3AnAbsentServiceGivesTheHostsReason),
        ("K2P3AJobIsAwaitedAndNotWaitedFor", K2P3AJobIsAwaitedAndNotWaitedFor),
        ("K2P3AJobThatEndsAtOnceIsTaken", K2P3AJobThatEndsAtOnceIsTaken),
        ("K2P3ACancelledJobLeavesNoAnswer", K2P3ACancelledJobLeavesNoAnswer),
        ("K2P3AnAnswerForOtherBytesIsDropped", K2P3AnAnswerForOtherBytesIsDropped),
        ("K2P3AnAnswerOfAnEarlierSessionIsDropped", K2P3AnAnswerOfAnEarlierSessionIsDropped),
        ("K2P3AnAnswerOfAnotherFolderIsDropped", K2P3AnAnswerOfAnotherFolderIsDropped),
        ("K2P3UnsavedTextIsKnown", K2P3UnsavedTextIsKnown),
        ("K2P3ANewSessionGetsItsFoldersAndVersionsAgain", K2P3ANewSessionGetsItsFoldersAndVersionsAgain),
        ("K2P3TheRecorderIsTheSessions", K2P3TheRecorderIsTheSessions),
        ("K2P3AFurtherViewCanBeClosed", K2P3AFurtherViewCanBeClosed),
        ("K2P3TheCodeFieldIsAScriptOfTheSession", K2P3TheCodeFieldIsAScriptOfTheSession),
        ("K2P3AChangeStaysWithItsScript", K2P3AChangeStaysWithItsScript),
        ("K2P3AChangeNeverCrossesASession", K2P3AChangeNeverCrossesASession),
        ("K2P3OneFileIsOneDocument", K2P3OneFileIsOneDocument),
        ("K2P3AnUnknownDocumentIsRefusedByName", K2P3AnUnknownDocumentIsRefusedByName),
        ("K2P3TheFieldsTextIsUnsavedUntilTheSessionHasIt", K2P3TheFieldsTextIsUnsavedUntilTheSessionHasIt),
        ("K2P3ARowTakesTheFieldsTextAlong", K2P3ARowTakesTheFieldsTextAlong),
        ("K2P3AFoldersNameStaysWithItsFolder", K2P3AFoldersNameStaysWithItsFolder),
        ("K2P3AClosedDocumentTakesItsPaneWithIt", K2P3AClosedDocumentTakesItsPaneWithIt),
        ("K2P3ACheckSpeaksOfTheFileAsItWasRead", K2P3ACheckSpeaksOfTheFileAsItWasRead),
        ("K2P3ARecordingIsNamedApartFromItsStep", K2P3ARecordingIsNamedApartFromItsStep),
        ("K2P3AResultNamesItsDocument", K2P3AResultNamesItsDocument),
        ("K2P3OpeningDuringHandover", K2P3OpeningDuringHandover),
        ("K2P3OnlyTheReturnedInstanceIsUsed", K2P3OnlyTheReturnedInstanceIsUsed),
        ("K2P3AnEditNeedsItsOwnAcknowledgment", K2P3AnEditNeedsItsOwnAcknowledgment),
        ("K2P3EveryConsumerHasTheText", K2P3EveryConsumerHasTheText),
        ("K2P3RecoverySurvivesHandoverAndDetach", K2P3RecoverySurvivesHandoverAndDetach),
        ("K2P3UnreadableIsNotThePreviousScript", K2P3UnreadableIsNotThePreviousScript),
        ("K2P3AKeyOnItsWayStopsEveryRow", K2P3AKeyOnItsWayStopsEveryRow),
        ("K2P3AnAnswerThatIsNoneIsNotActedOn", K2P3AnAnswerThatIsNoneIsNotActedOn),
        ("K2P3EveryRowWaitsForTheText", K2P3EveryRowWaitsForTheText),
        ("K2P3AListedTextIsSavedOrDropped", K2P3AListedTextIsSavedOrDropped),
        ("K2P3AResultIsWhollyItsJobs", K2P3AResultIsWhollyItsJobs),
        ("K2P3TheWindowLeavesWithNothingLost", K2P3TheWindowLeavesWithNothingLost),
        ("K2P3TheWindowAsksForTheTextFirst", K2P3TheWindowAsksForTheTextFirst),
        ("K2P3TheRowsScriptSaysWhatTheSessionSays", K2P3TheRowsScriptSaysWhatTheSessionSays),
        ("K2P3TheHostIsCalledInOnePlace", K2P3TheHostIsCalledInOnePlace),
        ("K2P3NoSampleOutsideSampleMode", K2P3NoSampleOutsideSampleMode),
    };

    private static readonly UserEvent K2P3Press = UserEvent.Click("palette");
    private static readonly string K2P3Folder = Path.Combine(Path.GetTempPath(), "k2p3", "solves"), K2P3Other = Path.Combine(Path.GetTempPath(), "k2p3", "other", "solves");
    private static string K2P3Hash(string text) => Document.Hash(Encoding.UTF8.GetBytes(text));

    // An open document of the store: its bytes, the number of this opening of it and that of its text. One counter gives both,
    // so a text that comes back has another number (documents.rs, DocumentStore::number).
    private sealed class K2P3Doc
    {
        private static readonly UTF8Encoding Strict = new(false, true);
        public required string Kind { get; init; }
        public required long Number { get; init; }
        public string? File, Saved;
        public byte[] Bytes = Array.Empty<byte>();
        public long Edit;
        public string Text => Encoding.UTF8.GetString(Bytes);
        public string Hash => Document.Hash(Bytes);
        public bool Dirty => Saved != Hash;
        public bool Readable { get { try { Strict.GetString(Bytes); return true; } catch (DecoderFallbackException) { return false; } } }
    }

    // The files, by their full paths: Raw has the bytes, and the index reads and writes them as a text.
    private sealed class K2P3Disk
    {
        public readonly Dictionary<string, byte[]> Raw = new();
        public string this[string path] { get => Encoding.UTF8.GetString(Raw[path]); set => Raw[path] = Encoding.UTF8.GetBytes(value); }
        public bool ContainsKey(string path) => Raw.ContainsKey(path);
    }

    // A refusal of the layer: a receipt has the code and the words apart, the last error has them in one.
    private sealed class K2P3Refusal : Exception
    {
        public string Code { get; }
        public K2P3Refusal(string code, string words) : base(words) => Code = code;
        public static K2P3Refusal Form(string words) => new("KN5:input.argument_form", words);
    }

    // The host as services.rs, turns.rs, results.rs, documents.rs and playback.rs have it: a store that belongs to the open
    // session, folders by name, and jobs that end when the test says so. A row's arguments are checked against the command
    // table. What a test puts between two calls has the call's name: "prepare", "documents", "document <id>", "edit <id>",
    // "invoke <row>" and the others as Calls lists them.
    private sealed class K2P3Host : ISessionHost, IServiceHost
    {
        private sealed class Job { public string Row = "", Command = ""; public JsonElement Args; public bool Ran; public object? Value; public K2P3Refusal? Error; }
        // A result that the host keeps, of whatever session: the newest one of a command, a request and a digest is the answer.
        private sealed record Kept(ulong Job, string Row, string Command, string Digest, string Session, int Epoch, object? Value);
        private static readonly Dictionary<string, string[]> Table = Rows();
        private K2P1Session session;
        private readonly List<string> receipts = new();
        private readonly Dictionary<ulong, Job> live = new();
        // Every result since the start, oldest first: those of an earlier session stay, whose jobs and commands had the same numbers.
        private readonly List<Kept> done = new();
        // What a solve keeps from one opening to the next: its unsaved documents, which its log holds, and its recordings.
        private readonly Dictionary<string, List<(string Id, string Kind, byte[] Bytes)>> drafts = new();
        private readonly Dictionary<string, SortedDictionary<string, int>> recorded = new();
        private readonly List<(string Call, string Why)> fails = new();
        private readonly List<(string Call, Action Then)> after = new();
        private readonly List<(string Call, Action<JsonNode> Make)> changes = new();
        private ulong job;
        private int untitled, epoch;
        private long numbers, commands;
        private string? sessionFile, sessionSaved, capture, active;
        private string[] back = Array.Empty<string>();
        // The live session's own log, where no file was chosen for it.
        public string? Own { get; private set; }
        public readonly SortedDictionary<string, K2P3Doc> Docs = new(StringComparer.Ordinal);
        public readonly K2P3Disk Disk = new();
        public readonly Dictionary<string, string> Folders = new(), Versions = new(), Absent = new(), Unplayable = new();
        // The recordings of the open solve by their steps, and the folders that do not open now.
        public SortedDictionary<string, int> Recordings => recorded.TryGetValue(session.Name, out var own) ? own : recorded[session.Name] = new(StringComparer.Ordinal);
        public readonly HashSet<string> Gone = new();
        public readonly List<string> Sent = new(), Calls = new(), Said = new(), Further = new();
        // Why the layer refuses each row, and why the store refuses each edit.
        public string? Refuses, NoEdit;
        // Why the log of a name cannot be written; whether the session has Jumble on, which converts to no log; and whether the
        // window has the session's services.
        public readonly Dictionary<string, string> Unwritable = new();
        public bool Quick, Jumble, Attached = true;
        public SessionFeed Feed { get; } = new(LabRegistry(), () => "10:00");
        public SessionGate Gate { get; }
        public SessionServices Services { get; }
        public PendingTexts Pending { get; } = new();
        public DocumentSet Set => Services.Set;
        public SolveTexts Solve { get; }

        public K2P3Host(bool open = true, K2P1Session? from = null)
        {
            session = from ?? new K2P1Session();
            Gate = new SessionGate(LabRegistry(), Feed, this);
            Feed.Said += (text, _) => Said.Add(text);
            if (open) Begins(session.Open());
            Open = open;
            Read();
            Services = new SessionServices(SessionServices.Documents(Pending), Pending, Feed, this);
            Solve = new SolveTexts(Pending, Services.Set, () => Attached ? Services : null);
            Gate.Guard = Services.HandOver;
            Services.Said += (refused, words) => Said.Add(refused == null ? words : "refused: " + words);
            Services.Settle();
        }

        private static Dictionary<string, string[]> Rows()
        {
            using JsonDocument table = JsonDocument.Parse(Repo("docs/progress/1.0/command-table.json"));
            return table.RootElement.GetProperty("commands").EnumerateArray().Where(row => row.TryGetProperty("arguments", out JsonElement given) && given.ValueKind == JsonValueKind.Object)
                .ToDictionary(row => row.GetProperty("id").GetString()!, row => row.GetProperty("arguments").EnumerateObject().Select(field => field.Name + (field.Value.GetString()!.EndsWith('?') ? "?" : "")).ToArray());
        }

        // The next call of this name fails; after the next one something happens; and its answer, or its row's receipt, says something else.
        public void Fail(string call, string why = "the store is busy") => fails.Add((call, why));
        public void After(string call, Action then) => after.Add((call, then));
        public void Change(string call, Action<JsonNode> make) => changes.Add((call, make));
        private string? Failing(string call) { int at = fails.FindIndex(one => one.Call == call); if (at < 0) return null; string why = fails[at].Why; fails.RemoveAt(at); return why; }
        private void Then(string call) { int at = after.FindIndex(one => one.Call == call); if (at < 0) return; Action then = after[at].Then; after.RemoveAt(at); then(); }
        private JsonNode? Made(string call, object? answer)
        {
            JsonNode? node = JsonSerializer.SerializeToNode(answer); int at = changes.FindIndex(one => one.Call == call);
            if (at >= 0) { Action<JsonNode> make = changes[at].Make; changes.RemoveAt(at); make(node!); }
            return node;
        }

        // The keys on their way, each of which opens a solve, as an undo may. The host answers them inside its next call, whatever
        // that is (Turns::settle), and only the next read of the receipts tells the window.
        public readonly Queue<string> Posted = new();
        private void Drain() { while (Posted.TryDequeue(out string? name)) Opens(name); }
        public string? Prepare()
        {
            Calls.Add("prepare");
            if (Failing("prepare") is { } why) return why;
            Drain(); Take(); Then("prepare"); return null;
        }
        public void SettleKeys() => Prepare();

        public bool Open { get; private set; }
        // The command of the last row, as the answer of its call names it.
        public string? Command { get; private set; }
        public string? Recover() => null;
        public (bool, bool, string?) Cancel(SessionJob stopped) { End(stopped.Job, "cancelled"); return (true, true, null); }
        private void Take() { foreach (string receipt in receipts.ToArray()) { receipts.Remove(receipt); Feed.Take(receipt); } }
        // The receipts, and then the jobs, whose list answers the keys on their way first.
        public void Read() { Take(); Drain(); Take(); Feed.Jobs.Take(List()); }
        // A receipt that the host no longer has when the window asks.
        public void Lose() => receipts.RemoveAt(0);
        private string List() => K2P1Jobs(live.Select(one => K2P1Job("session", (int)one.Key, one.Value.Row)).ToArray(), done.Select(one =>
            (object)new { owner = "session", job = one.Job, command = one.Command, request = "r", row = one.Row, type = "document", digest = one.Digest, state_digest = "s", stale = false, dropped = one.Value == null }).ToArray());

        // The receipt that P1's session writes, with what the host's own has besides: the command, the document it was about and a job's result.
        private string Whole(string answer, string? command, object? document = null, object? result = null, string? row = null)
        {
            JsonNode root = JsonNode.Parse(answer)!, receipt = root["receipts"]![0]!;
            if (command != null) receipt["command"] = command;
            receipt["document"] = JsonSerializer.SerializeToNode(document); receipt["result"] = JsonSerializer.SerializeToNode(result);
            root["receipts"]![0] = Made("receipt " + row, receipt.DeepClone());
            return root.ToJsonString();
        }
        private void Begins(string answer)
        {
            epoch = JsonNode.Parse(answer)!["receipts"]![0]!["after"]!["epoch"]!.GetValue<int>(); receipts.Add(answer);
        }

        // Another session, or the same one opened again: nothing of the store is the earlier one's, and the numbers of its jobs,
        // commands and documents start again. A solve gets the unsaved documents back that its last opening had, by their names
        // and without a file.
        private void Opens(string name)
        {
            drafts[session.Name] = Docs.Where(one => one.Value.Dirty).Select(one => (one.Key, one.Value.Kind, one.Value.Bytes)).ToList();
            session = session.Next(name); Begins(session.Open());
            Docs.Clear(); Folders.Clear(); Versions.Clear(); Further.Clear(); live.Clear(); (job, untitled, numbers, commands, sessionFile, sessionSaved, capture, active) = (0, 0, 0, 0, null, null, null, null);
            foreach (var (id, kind, bytes) in drafts.GetValueOrDefault(name) ?? new()) Insert(id, kind, null, bytes, null);
            back = Docs.Keys.ToArray();
        }
        public void Switch(string name) { Opens(name); Read(); Services.Settle(); }

        // A job's thread reads what it needs when it runs, and the layer takes its answer later.
        public void Runs(ulong id)
        {
            Job one = live[id]; if (one.Ran) return;
            one.Ran = true;
            try { one.Value = Answer(one.Row, one.Args); } catch (K2P3Refusal refusal) { one.Error = refusal; }
        }
        public void Finish(ulong id) { End(id, "committed"); Read(); Services.Settle(); }

        // A job's own receipt has the source "job" and the command that started it, also when it ended before the call returned
        // (turns.rs, Open::step). A stopped job publishes nothing.
        private void End(ulong id, string outcome)
        {
            if (outcome == "committed") Runs(id);
            live.Remove(id, out Job? ended); string? digest = null;
            if (outcome == "committed" && ended!.Error == null) done.Add(new Kept(id, ended.Row, ended.Command, digest = K2P3Hash(JsonSerializer.Serialize(ended.Value)), session.Name, epoch, ended.Value));
            receipts.Add(Whole(session.Did(ended!.Row, null, outcome: ended.Error == null ? outcome : "refused", source: "job", args: ended.Args, code: ended.Error?.Code, message: ended.Error?.Message, job: id),
                ended.Command, result: digest == null ? null : new { type = "document", digest }, row: ended.Row));
        }
        // The host drops a result's value, and keeps its name.
        public void Drops() => done[^1] = done[^1] with { Value = null };

        // Rows that another part of the window sent, whose receipts come in one answer; Beside: nobody has read them yet.
        public void Beside(params (string Row, string Args)[] rows)
        {
            foreach (var (row, args) in rows) { JsonElement given = JsonDocument.Parse(args).RootElement; object? told = Do(row, given); receipts.Add(Whole(session.Did(row, null, args: given), null, told, row: row)); }
        }
        public void Elsewhere(params (string Row, string Args)[] rows) { Beside(rows); Read(); Services.Settle(); }
        // Another part of the window gives a document this text, and its receipt says that something was done.
        public void Put(string id, string text) => Put(id, Encoding.UTF8.GetBytes(text));
        public void Put(string id, byte[] bytes)
        {
            Held(id).Bytes = bytes; Docs[id].Edit = ++numbers;
            receipts.Add(Whole(session.Did("file.document.save", null, outcome: "no_effect", args: new { document = id }), null, Told(id))); Read(); Services.Settle();
        }

        private static bool Exclusive(string row) => row is "file.document.compile" or "file.log.check" or "file.log.export";

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args)
        {
            Drain();
            JsonElement given = JsonDocument.Parse(args).RootElement; string call = "invoke " + row;
            Sent.Add(row + " " + args);
            string[] takes = Table[row];
            foreach (JsonProperty field in given.EnumerateObject()) Check(takes.Contains(field.Name) || takes.Contains(field.Name + "?"), $"{row} does not take {field.Name}");
            foreach (string needed in takes.Where(name => !name.EndsWith('?') && name is not "token")) Check(given.TryGetProperty(needed, out _), $"{row} needs {needed}");
            if (Failing(call) is { } lost) { Command = null; return (false, 0, lost); }
            string command = Command = "i" + ++commands; object? told;
            try
            {
                if (Refuses is { } why) throw new K2P3Refusal("KN7:busy.lane_full", why);
                if (Exclusive(row) && live.Values.Any(one => Exclusive(one.Row))) throw new K2P3Refusal("KN7:busy.lane_full", "the exclusive lane holds a job");
                told = Do(row, given);
            }
            catch (K2P3Refusal refusal)
            {
                // A refusal of the layer is a receipt of the command, and the call was taken (m6h_invoke).
                receipts.Add(Whole(session.Did(row, null, outcome: "refused", args: given, code: refusal.Code, message: refusal.Message), command, row == "app.exit" ? Told("session", made: false) : row.StartsWith("file.document.", StringComparison.Ordinal) && !Exclusive(row) ? Refused(given) : null, row: row));
                Then(call); return (true, 0, null);
            }
            if (!Exclusive(row) && row != "recording.play") { receipts.Add(Whole(session.Did(row, null, args: given), command, told, row: row)); Then(call); return (true, 0, null); }
            ulong id = ++job; live[id] = new Job { Row = row, Args = given, Command = command };
            if (Quick) End(id, "committed");
            Then(call); return (true, id, null);
        }

        // Where a name leads (Folders::named, FsFiles::path): `folder/path`, spelled as the disk has it.
        private string Place(string file)
        {
            string[] parts = file.Split('/', 2);
            if (parts.Length < 2 || parts[1].Length == 0 || file.Contains('\\')) throw K2P3Refusal.Form($"`{file}` is not a file of an open folder");
            if (!Folders.TryGetValue(parts[0], out string? folder)) throw new K2P3Refusal("LG3:capability.not_granted", $"the folder of `{file}` is not open");
            if (parts[1].Split('/').Contains("..")) throw K2P3Refusal.Form($"`{parts[1]}` is not a relative file name");
            string at = Path.Combine(folder, Path.Combine(parts[1].Split('/')));
            if (Disk.Raw.Keys.FirstOrDefault(one => string.Equals(one, at, StringComparison.OrdinalIgnoreCase)) is { } real && real != at)
                throw K2P3Refusal.Form($"`{parts[1]}` is named `{Path.GetRelativePath(folder, real).Replace('\\', '/')}`");
            return at;
        }
        private byte[] Bytes(string file) => Disk.Raw.TryGetValue(Place(file), out byte[]? bytes) ? bytes : throw K2P3Refusal.Form($"`{file.Split('/', 2)[1]}` does not read: not found");
        private static string? Kind(string file) => file.EndsWith(".c600log", StringComparison.Ordinal) ? "log" : file.EndsWith(".6cs", StringComparison.Ordinal) ? "script" : null;
        // The document whose file lies there, the session's own log among them, and a write that would go over it.
        private string? Holder(string at) => sessionFile != null && Place(sessionFile) == at ? "session" : Docs.FirstOrDefault(one => one.Value.File is { } file && Place(file) == at).Key;
        private void Free(string? document, string file) { if (Holder(Place(file)) is { } holder && holder != document) throw K2P3Refusal.Form($"`{file}` is the file of another open document"); }
        private K2P3Doc Held(string id) => Docs.TryGetValue(id, out K2P3Doc? doc) ? doc : throw K2P3Refusal.Form($"no open document `{id}`");
        private void Insert(string id, string kind, string? file, byte[] bytes, string? saved) { long number = ++numbers; Docs[id] = new K2P3Doc { Kind = kind, File = file, Bytes = bytes, Saved = saved, Number = number, Edit = number }; }

        // What every answer says of a document (DocumentStore::told): of the live session its file alone, and null for what is
        // not known. Made: whether the row made it, which only a row's own answer says.
        private Dictionary<string, object?> Told(string? id, string? file = null, bool? made = null)
        {
            bool own = id == "session"; K2P3Doc? doc = id != null && !own ? Docs.GetValueOrDefault(id) : null;
            var told = new Dictionary<string, object?>
            {
                ["document"] = id, ["number"] = doc?.Number, ["kind"] = own ? "log" : doc?.Kind ?? (file == null ? null : Kind(file)), ["file"] = file ?? (own ? sessionFile ?? "session.c600log" : doc?.File),
                ["dirty"] = doc?.Dirty, ["sha256"] = doc?.Hash, ["edit"] = doc?.Edit, ["readable"] = doc?.Readable,
            };
            if (made is { } new_) told["made"] = new_;
            return told;
        }
        private object Refused(JsonElement args)
        {
            string? Arg(string name) => args.TryGetProperty(name, out JsonElement given) ? given.GetString() : null;
            return Told(Arg("document"), Arg("file") ?? Arg("destination"), false);
        }

        // What the live session's log has when it is written: the documents and their bytes at that moment.
        private string Snapshot() => "the session" + string.Concat(Docs.Select(one => $"\n{one.Key}{(one.Value.Dirty ? "*" : "")} {one.Value.Text}"));

        // The live session's log, in the file that the solver chose or in the session's own files.
        private object Write(string? file)
        {
            if (file != null) Disk[Place(file)] = Snapshot(); else Own = Snapshot();
            sessionSaved = K2P3Hash(Snapshot()); return Log(file ?? "session.c600log", false);
        }
        private object Log(string file, bool dirty) { Dictionary<string, object?> told = Told("session", file, false); (told["sha256"], told["dirty"]) = (K2P3Hash(Snapshot()), dirty); return told; }

        // What a row does at once, and the document it was about. A job does nothing yet.
        private object? Do(string row, JsonElement args)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!; Dictionary<string, object?> told;
            switch (row)
            {
                case "file.document.new":
                    string made; do made = "untitled-" + ++untitled; while (Docs.ContainsKey(made));
                    Insert(made, Arg("kind"), null, Encoding.UTF8.GetBytes(Arg("kind") == "log" ? "a good log" : ""), null); active = made; told = Told(made, made: true); told["untitled"] = true; return told;
                case "file.document.open":
                    string file = Arg("file"), kind = Kind(file) ?? throw K2P3Refusal.Form($"`{file}` is not a log or a script");
                    // One file is one document: the open one is the answer.
                    if (Holder(Place(file)) is { } open) { active = open; return open == "session" ? Log(sessionFile!, sessionSaved != K2P3Hash(Snapshot())) : Told(open, made: false); }
                    byte[] bytes = Bytes(file); string id = file;
                    for (int n = 2; Docs.ContainsKey(id); n++) id = file + "-" + n;
                    Insert(id, kind, file, bytes, Document.Hash(bytes)); active = id; return Told(id, made: true);
                case "file.document.save" when Arg("document") == "session": return Write(sessionFile);
                case "file.document.save": return Save(Arg("document"), Held(Arg("document")).File ?? throw K2P3Refusal.Form("an untitled document is saved with `save_as`"));
                case "file.document.save_as":
                    bool own = Arg("document") == "session"; string to = Arg("destination");
                    if (Kind(to) != (own ? "log" : Held(Arg("document")).Kind)) throw K2P3Refusal.Form(own ? "the live session is saved as a `.c600log`" : "the destination names another kind of document");
                    Free(Arg("document"), to);
                    if (!own) return Save(Arg("document"), to);
                    Place(to); return Write(sessionFile = to);
                case "file.document.close" when Arg("document") == "session": throw K2P3Refusal.Form("the live session does not close");
                case "file.document.close":
                    K2P3Doc closing = Held(Arg("document")); bool discards = args.TryGetProperty("discard", out JsonElement discard) && discard.GetBoolean();
                    if (closing.Dirty && !discards) throw new K2P3Refusal("KN5:input.confirmation_required", "a document with unsaved changes closes only with `discard`");
                    Dictionary<string, object?> went = Told(Arg("document"), made: false); went["discarded"] = closing.Dirty && discards;
                    Docs.Remove(Arg("document")); return went;
                case "recording.start": if (capture != null) throw new K2P3Refusal("EV4:input.recording_state", $"`{capture}` is being recorded"); capture = Arg("name"); break;
                case "recording.stop": if (capture != Arg("recording")) throw new K2P3Refusal("EV4:input.recording_state", $"no recording named `{Arg("recording")}` is being recorded"); Recordings[capture!] = 5; capture = null; break;
                case "recording.play" or "recording.convert":
                    if (!Recordings.TryGetValue(Arg("recording"), out int steps)) throw new K2P3Refusal("KN2:input.named_object_invalid", $"no recording named `{Arg("recording")}`");
                    if (args.TryGetProperty("from", out JsonElement from) && from.GetInt64() >= steps) throw new K2P3Refusal("EV4:input.recording_state", "`from` must name a step of the recording (0 <= from < steps)");
                    if (row == "recording.play" && Unplayable.TryGetValue(Arg("recording"), out string? unplayable)) throw new K2P3Refusal("EV4:input.recording_state", unplayable);
                    break;
                case "view.close": Further.Remove(Arg("view")); break;
                case "app.exit": return Exits();
            }
            return null;
        }

        // An exit writes the session's own log and the one that the solver chose, with every unsaved document. While nothing is
        // unsaved one of the two is enough. With Jumble on there is no log (documents.rs, exit).
        private object Exits()
        {
            int unsaved = Docs.Values.Count(doc => doc.Dirty); const string own = "session.c600log"; Dictionary<string, object?> told;
            if (Jumble && unsaved > 0) throw new K2P3Refusal("KN5:input.confirmation_required", $"this session has no log to keep unsaved documents ({unsaved}): save or close them first");
            if (Jumble) { told = Told("session", made: false); (told["file"], told["documents"], told["unwritten"]) = (null, Docs.Count, null); return told; }
            string[] logs = sessionFile == null ? new[] { own } : new[] { own, sessionFile }, failed = logs.Where(Unwritable.ContainsKey).ToArray();
            foreach (string log in logs.Except(failed)) Write(log == own ? null : log);
            if (failed.Length == logs.Length || failed.Length > 0 && unsaved > 0) throw new K2P3Refusal("KN5:resource_limit.disk_full", Unwritable[failed[^1]]);
            told = (Dictionary<string, object?>)Log(logs.Except(failed).Last(), false);
            (told["documents"], told["unwritten"]) = (Docs.Count, failed.Length == 0 ? null : new { code = "KN5:resource_limit.disk_full", file = failed[0], message = Unwritable[failed[0]] });
            return told;
        }
        // The solver leaves the window.
        public string? Leaves(double now) => Services.Leave(UserEvent.Click("window close"), now);

        // What a job answers, at the bytes that are there when its worker reads.
        private object Answer(string row, JsonElement args)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!;
            switch (row)
            {
                case "file.document.compile":
                    K2P3Doc doc = Held(Arg("document")); bool passed = doc.Text.Contains("good", StringComparison.Ordinal);
                    object[] problems = passed ? Array.Empty<object>() : doc.Kind == "log" ? new object[] { new { code = "LG:final_hash", gate = "final_hash", at = "/hash", message = "the final hash does not match" } } : Array.Empty<object>();
                    return new { document = Arg("document"), kind = doc.Kind, sha256 = doc.Hash, passed, bound = passed && doc.Kind == "log", state = passed && doc.Kind == "log" ? "st" : null, problems };
                case "file.log.check": byte[] read = Bytes(Arg("file")); return new { file = Arg("file"), sha256 = Document.Hash(read), format = "c600log", passed = true, state = "st", problems = Array.Empty<object>() };
                case "file.log.export": Free(null, Arg("destination")); Disk[Place(Arg("destination"))] = Snapshot(); return new { format = Arg("format"), file = Arg("destination"), sha256 = K2P3Hash(Snapshot()) };
                default: return new { };
            }
        }

        private object Save(string id, string file)
        {
            K2P3Doc doc = Held(id); Disk.Raw[Place(file)] = doc.Bytes; (doc.File, doc.Saved) = (file, doc.Hash); return Told(id, made: false);
        }

        // An export of services.rs: without a session, or without the service, it gives the reason after its code.
        private (bool, string, string) Give(string call, string? service, Func<object?> answer)
        {
            Drain(); Calls.Add(call);
            if (!Open) return (false, "", "no session is open");
            if (service != null && Absent.TryGetValue(service, out string? why)) return (false, "", "KN5:resource_limit.engine_lost: " + why);
            if (Failing(call) is { } lost) return (false, "", "KN5:resource_limit.engine_lost: " + lost);
            try { string said = Made(call, answer())?.ToJsonString() ?? "null"; Then(call); return (true, said, ""); } catch (K2P3Refusal refusal) { return (false, "", refusal.Code + ": " + refusal.Message); }
        }

        (bool, string, string) IServiceHost.Services() => Give("services", null, () => new
        {
            version = 1, services = new[] { "documents", "modules", "provenance", "recording", "views" }.ToDictionary(name => name, name => Absent.TryGetValue(name, out string? why) ? (object)new { code = "KN5:resource_limit.engine_lost", message = why } : null),
        });
        // A folder keeps its name for the session, however its path is spelled; another one of that name gets a number (Folders::grant).
        private static bool Same(string one, string other) => string.Equals(Path.TrimEndingDirectorySeparator(Path.GetFullPath(one)), Path.TrimEndingDirectorySeparator(Path.GetFullPath(other)), StringComparison.OrdinalIgnoreCase);
        public (bool, string, string) OpenFolder(string folder) => Give("folder " + folder, "documents", () =>
        {
            if (Gone.Any(gone => Same(gone, folder))) throw K2P3Refusal.Form("the folder does not open: not found");
            if (Folders.FirstOrDefault(one => Same(one.Value, folder)).Key is { } known) return new { version = 1, folder = known };
            // The disk's own spelling of the path.
            string full = Disk.Raw.Keys.Select(file => Path.GetDirectoryName(file)!).FirstOrDefault(one => Same(one, folder)) ?? Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder)), own = Path.GetFileName(full), name = own;
            for (int n = 2; Folders.ContainsKey(name); n++) name = own + "-" + n;
            Folders[name] = full; return new { version = 1, folder = name };
        });
        public (bool, string, string) Documents() => Give("documents", "documents", () => new
        {
            version = 1, session = session.Name, epoch, folders = Folders.Keys.Order(StringComparer.Ordinal), session_file = sessionFile ?? "session.c600log", active = active == "session" || active != null && Docs.ContainsKey(active) ? active : null,
            documents = Docs.Keys.Select(id => Told(id)).ToArray(), drafts = new { back, kept = Array.Empty<string>(), unread = (object?)null },
            recordings = Absent.ContainsKey("recording") ? null : Recordings.Select(one => new { name = one.Key, steps = one.Value, playable = !Unplayable.ContainsKey(one.Key), why = Unplayable.TryGetValue(one.Key, out string? why) ? new { code = "EV4:input.recording_state", message = why } : null }).ToArray(),
        });
        (bool, string, string) IServiceHost.Document(string document) => Give("document " + document, "documents", () =>
        {
            K2P3Doc doc = Held(document); Dictionary<string, object?> told = Told(document); (told["version"], told["contents"]) = (1, doc.Readable ? doc.Text : null); return told;
        });
        public (bool, string, string) Edit(string document, string contents) => Give("edit " + document, "documents", () =>
        {
            if (NoEdit is { } why) throw K2P3Refusal.Form(why);
            K2P3Doc doc = Held(document); (doc.Bytes, doc.Edit) = (Encoding.UTF8.GetBytes(contents), ++numbers); return Told(document);
        });
        public (bool, string, string) ActiveModule(string module, string digest) => Give("module " + module, null, () => { Versions[module] = digest; return null; });
        public (bool, string, string) Views() => Give("views", "views", () => new
        {
            version = 1, views = new[] { "main.global", "main.local" }.Select(name => (object)new { view = name, source = (string?)null, drawn = true, status = "current" })
                .Concat(Further.Select(name => new { view = name, source = (string?)"state", drawn = false, status = "current" })),
        });
        public (bool, string, string) Result(string command, string request, string digest)
        {
            Kept? kept = done.LastOrDefault(one => one.Command == command && request == "r" && one.Digest == digest);
            return Give("result " + (kept?.Job.ToString() ?? "none"), null, () => kept == null ? null : new
            {
                version = 1, owner = "session", job = kept.Job, command, request, row = kept.Row, type = "document", digest, state_digest = "s", session = kept.Session, epoch = kept.Epoch, stale = false, dropped = kept.Value == null, value = kept.Value,
            });
        }
        public SentCall Send(string row, string args, UserEvent? asked) => Gate.Send(row, args, asked);

        // A row as the palette runs it: its reason first.
        public string? Run(string row, string? argument, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        public int Count(string call) => Calls.Count(one => one == call);
        public int Rows(string row) => Sent.Count(one => one.StartsWith(row + " ", StringComparison.Ordinal));
        public string Texts => string.Join("|", Docs.Values.Select(doc => doc.Text));
        public string Tabs => string.Join(", ", Set.Documents.Select(document => document.Name + (document.Dirty ? "*" : "")));
        public string Unsaved => string.Join(", ", Services.Unsaved.Select(document => document.Name));
        public Document Doc(string id) => Set.Documents.Single(document => document.Id == id);
        public string File(string name, string text, string? folder = null) { string path = Path.Combine(folder ?? K2P3Folder, name); Disk[path] = text; return path; }
        public string Opened(string name, string text) { string path = File(name, text); Equal(Run("file.document.open", path), null, "the opening of " + name); return path; }
    }

    // The editor's code field as EditorPanel has it. A change raises TextChanged, also one that the field was given, and the next
    // frame follows it; the field has one form of line end.
    private sealed class K2P3Box
    {
        private readonly K2P3Host host; private readonly ScriptField field; private bool edited;
        public string Text { get; private set; }
        // What the field was last given.
        public ScriptView? View { get; private set; }
        public bool Editable => View?.Unavailable == null;
        public K2P3Box(K2P3Host host, string typed = "starter") { this.host = host; Text = typed; field = new ScriptField(host.Services, new CodeText(() => Text, view => { View = view; Text = view.Text.Replace("\r\n", "\n"); field!.Capture(); }, "starter")); Frame(); }
        public void Type(string text) { if (!Editable) return; Text = text; edited = true; field.Capture(); }
        public string? Frame() { string? why = field.Follow(edited); edited = false; return why; }
        public string? HandOver() => host.Services.HandOver();
        public string? Typed(string text) { Type(text); return Frame(); }
        // The editor goes, and its field with it.
        public void Gone() => host.Services.Field = null;
    }
    // Item 1: the tabs are the store's documents, whoever opened them, and a document that stays keeps its tab.
    private static void K2P3TheWindowShowsTheSessionsOwnDocuments()
    {
        var host = new K2P3Host();
        Equal(host.Tabs, "Session", "a new session's documents");
        Equal(host.Run("file.document.new", "script"), null); Equal(host.Tabs, "Session, Untitled script 1*", "a new script");
        Equal((host.Set.Active.Id, host.Said[^1]), ("untitled-1", "opened Untitled script 1"), "the new script is not the one shown");
        host.Run("file.document.new", "log"); Equal(host.Doc("untitled-2").Text, "a good log", "the log's text is not the store's");
        Equal(host.Doc("untitled-2").Kind, DocumentKind.Log, "the kind");
        Document script = host.Doc("untitled-1"); host.Set.Pin("untitled-1"); host.Set.Activate("untitled-1");
        host.Elsewhere(("file.document.new", """{"kind":"script"}"""));
        Equal(host.Tabs, "Session, Untitled script 1*, Untitled log 2*, Untitled script 3*", "a document that another part of the window made has no tab");
        Check(ReferenceEquals(host.Doc("untitled-1"), script) && script.Pinned && host.Set.Active == script, "a document that stayed lost its tab");
        int reads = host.Calls.Count(call => call.StartsWith("document ", StringComparison.Ordinal));
        host.Elsewhere(("file.document.close", """{"document":"untitled-3","discard":true}"""));
        Equal(host.Tabs, "Session, Untitled script 1*, Untitled log 2*", "a closed document keeps its tab");
        Equal(host.Calls.Count(call => call.StartsWith("document ", StringComparison.Ordinal)), reads, "text that did not change is read again");
        int calls = host.Calls.Count; host.Services.Settle(); host.Services.Settle(); Equal(host.Calls.Count, calls, "a step asks the host with nothing new");
        host.Refuses = "the lane is full"; host.Run("file.document.new", "script");
        Check(host.Tabs.EndsWith("Untitled log 2*", StringComparison.Ordinal) && host.Said[^1].EndsWith("the lane is full", StringComparison.Ordinal), "a refusal: " + host.Said[^1]);
    }

    // Item 1: a full path opens its folder and is named by it; a log is compiled once when it opens.
    private static void K2P3AFileIsNamedByItsFolder()
    {
        var host = new K2P3Host(); string path = host.File("mid.c600log", "a good log");
        Equal(host.Run("file.document.open", '"' + path + '"'), null);
        Equal(host.Folders["solves"], K2P3Folder, "the folder"); Equal(host.Sent[0], """file.document.open {"file":"solves/mid.c600log"}""", "the call");
        Equal(host.Set.Active.Id, "solves/mid.c600log", "the document shown"); Equal(host.Set.Active.Name, "mid.c600log");
        Equal(host.Sent[1], """file.document.compile {"document":"solves/mid.c600log"}""", "the log's compile"); Check(!host.Set.Active.Dirty, "an opened file is unsaved");
        Check(host.Set.Active is { ReadOnly: true, Reason: "not compiled yet" }, "a log is verified before its check");
        host.Finish(1);
        Check(host.Set.Active is { Verified: true, Binding: "saved", Lamp: CompileLamp.Clean, Reason: null, Facts: null }, "the checked log is not bound to its state");
        Equal(host.Set.Active.Signature(null, false).Tip, "compiled clean", "the tab says more than the host found");
        int sent = host.Sent.Count; host.Set.Activate("session"); host.Run("file.document.open", "solves/mid.c600log");
        Equal((host.Docs.Count, host.Sent.Count, host.Set.Active.Name), (1, sent + 1, "mid.c600log"), "an open document is opened or compiled twice");
        host.Set.Activate("session"); host.Run("file.document.open", "mid.c600log"); Equal((host.Sent.Count, host.Set.Active.Name), (sent + 1, "mid.c600log"), "a name on the row of tabs");
        host.File("bad.c600log", "a broken log"); host.Run("file.document.open", "solves/bad.c600log"); host.Finish(2);
        Equal(host.Set.Active.Reason, "the final hash does not match", "the host's reason"); Equal(host.Set.Problems().Single().Text, "the final hash does not match");
        Check(host.Services.Searches("mid") && !host.Services.Searches("mid.c600log") && !host.Services.Searches("solves/m"), "the searchable list");
    }

    // The arguments are those of the command table (the host checks each send), and an echoed call can be typed again.
    private static void K2P3EachRowSendsWhatTheTableTakes()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); string full = Path.Combine(K2P3Folder, "a.6cs");
        Equal(host.Run("file.document.save", null), "never saved · use Save as"); Equal(host.Run("file.document.save_as", " "), "give a path");
        Equal(host.Run("file.document.save_as", full), null); Equal(host.Sent[^1], """file.document.save_as {"document":"untitled-1","destination":"solves/a.6cs"}""");
        Equal(host.Said[^1], "saved a.6cs"); Equal(host.Tabs, "Session, a.6cs");
        host.Set.Activate("session"); host.Run("file.document.save", "untitled-1"); Equal(host.Sent[^1], """file.document.save {"document":"untitled-1"}""", "a document that the argument names");
        host.Run("file.document.save", null); Equal(host.Sent[^1], """file.document.save {"document":"session"}""", "the session's own log");
        host.Run("file.document.close", "untitled-1:true"); Equal(host.Sent[^1], """file.document.close {"document":"untitled-1","discard":true}""");
        Equal(host.Run("file.document.close", null), "the session stays open"); Equal(host.Run("file.document.new", null), "choose log or script");
        Equal(host.Run("file.document.disk", "keep"), RowWords.NotBuilt);
        ulong jobs = 0;
        foreach (var (typed, format) in new[] { ("b.c600log", "c600log"), ("b.c600.json", "c600"), ("b.c600.json.gz", "c600"), ("b.log", "mpult"), ("b", "c600log") })
        {
            Equal(host.Run("file.log.export", Path.Combine(K2P3Folder, typed)), null);
            Equal(host.Sent[^1], $$"""file.log.export {"history":"session","format":"{{format}}","destination":"solves/{{typed}}"}"""); host.Finish(++jobs); Equal(host.Said[^1], "saved " + typed, "an export's end");
        }
        host.Run("file.log.export", "session:mpult:solves/c.txt"); Equal(host.Sent[^1], """file.log.export {"history":"session","format":"mpult","destination":"solves/c.txt"}""", "an echoed export"); host.Finish(++jobs);
        Equal(host.Run("file.log.export", null), "give a path"); Equal(host.Run("file.log.check", null), "give a path");
        host.File("m.c600log", "a good log"); host.Run("file.log.check", "solves/m.c600log"); Equal(host.Sent[^1], """file.log.check {"file":"solves/m.c600log"}"""); host.Finish(++jobs);
    }

    // Item 2: a service that is absent gives its own reason and no code; the others work. Without a session none does.
    private static void K2P3AnAbsentServiceGivesTheHostsReason()
    {
        var host = new K2P3Host(); host.Absent["documents"] = "the folder of the documents does not open"; host.Absent["recording"] = "the recorder does not open"; host.Absent["views"] = "the views do not open";
        host.Switch("s2"); int sent = host.Sent.Count;
        foreach (string row in new[] { "file.document.new", "file.document.open", "file.document.save", "file.document.compile", "file.document.close", "file.log.export", "file.log.check" })
            Equal(host.Run(row, "script"), "the folder of the documents does not open", row);
        foreach (string row in new[] { "recording.start", "recording.stop", "recording.play", "recording.convert" }) Equal(host.Run(row, "a"), "the recorder does not open", row);
        foreach (string row in new[] { "view.open", "view.close" }) Equal(host.Run(row, "a"), "the views do not open", row);
        Equal(host.Sent.Count, sent, "a row of an absent service was sent"); Check(!host.Set.Documents[0].Records, "an absent recorder runs");
        host.Absent.Remove("recording"); host.Services.ViewsChanged(); Equal(host.Run("recording.start", "a"), null, "the other services wait for the absent one");
        host.Feed.End(); Equal(host.Services.Reason("file.document.new", "script"), "no session is open"); Equal(host.Tabs, "Session");
        Equal(new K2P3Host(false).Services.Reason("recording.start", "a"), "no session is open", "before any session");
    }

    // Item 3: the row returns while its job runs, and the answer is asked for only when the job's result is there.
    private static void K2P3AJobIsAwaitedAndNotWaitedFor()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Put("untitled-1", "good");
        Equal(host.Run("file.document.compile", null), null); Equal(host.Feed.Jobs.Live.Count, 1, "the job does not run on");
        host.Services.Settle(); Check(!host.Calls.Any(call => call.StartsWith("result", StringComparison.Ordinal)), "a job that runs is asked for its result");
        Equal(host.Set.Active.Lamp, CompileLamp.NotCompiled, "a lamp before the answer");
        host.Finish(1); Equal((host.Set.Active.Lamp, host.Said[^1]), (CompileLamp.Clean, "compiled clean"), "the answer");
        host.Services.Settle(); Equal(host.Calls.Count(call => call == "result 1"), 1, "an answer is taken twice");
        host.Put("untitled-1", "poor"); host.Run("file.document.compile", null); host.Finish(2);
        Equal(host.Set.Active.Lamp, CompileLamp.Problems, "a script that did not pass and names no problem reads as clean");
    }

    // Item 3: a short job has ended when its call returns, and only its receipt names it, whose source is the job's (P3-09).
    private static void K2P3AJobThatEndsAtOnceIsTaken()
    {
        var host = new K2P3Host { Quick = true }; host.Run("file.document.new", "log");
        host.Run("file.document.compile", null); Equal((host.Set.Active.Lamp, host.Said[^1]), (CompileLamp.Clean, "compiled clean"), "the answer of a compile that ended at once is lost");
        host.Run("file.log.check", host.File("m.c600log", "a good log")); Check(host.Said[^1].Contains("m.c600log", StringComparison.Ordinal), "the answer of a check that ended at once is lost: " + host.Said[^1]);
        host.Run("file.log.export", "solves/x.c600log"); Equal(host.Said[^1], "saved x.c600log", "the answer of an export that ended at once is lost");
        Equal(host.Calls.Count(call => call.StartsWith("result", StringComparison.Ordinal)), 3, "an answer is taken twice");
    }

    // Item 3: a job that is stopped by the session's own stop leaves nothing, and the next one is taken.
    private static void K2P3ACancelledJobLeavesNoAnswer()
    {
        // The host still has the answer of an earlier session's job of the same number and row.
        var host = new K2P3Host(); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Finish(1);
        host.Switch("s2"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null);
        Equal(host.Gate.Run(SessionRows.Stop, null, K2P3Press, (row, argument) => host.Feed.Why(row, argument)), null, "the stop"); host.Services.Settle();
        Equal((host.Feed.Jobs.Live.Count, host.Set.Active.Lamp), (0, CompileLamp.NotCompiled), "a stopped compile left an answer");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the compile after a stop");
    }

    // Item 3: an answer is of the bytes it was asked for, and of an open document.
    private static void K2P3AnAnswerForOtherBytesIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Put("untitled-1", "good");
        host.Run("file.document.compile", null); host.Runs(1); host.Put("untitled-1", "good and more"); int said = host.Said.Count; host.Finish(1);
        Equal((host.Set.Active.Lamp, host.Set.Active.Compile, host.Said.Count), (CompileLamp.NotCompiled, null, said), "an answer for the earlier text was taken");
        host.Run("file.document.compile", null); host.Runs(2); host.Run("file.document.close", "discard"); host.Finish(2); Equal(host.Tabs, "Session", "an answer for a closed document");
    }

    // Item 3: the next session gives the same names and job numbers again, with the same bytes.
    private static void K2P3AnAnswerOfAnEarlierSessionIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); int calls = host.Calls.Count(call => call == "result 1");
        host.Switch("s2"); Equal(host.Tabs, "Session", "the earlier session's documents stay");
        host.Run("file.document.new", "log"); Equal(host.Set.Active.Id, "untitled-1", "the same name");
        host.Run("file.log.export", Path.Combine(K2P3Folder, "x.c600log")); host.Finish(1);
        Equal(host.Set.Active.Lamp, CompileLamp.NotCompiled, "the export's job was taken for the earlier session's compile"); Equal(host.Said[^1], "saved x.c600log"); Equal(host.Calls.Count(call => call == "result 1"), calls + 1);
        // The host still lists the export of s2 and, once it is compiled, the log of s3, when s4 asks for the same again.
        host.Switch("s3"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Finish(1); Equal(host.Set.Active.Lamp, CompileLamp.Clean);
        host.Switch("s4"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Services.Settle();
        Equal(host.Set.Active.Lamp, CompileLamp.NotCompiled, "an earlier session's answer was taken for a job that still runs");
        host.Finish(1); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the session's own answer is lost");
    }

    // Item 3: a file's name stands for the folder it was granted with. When the name stands for another folder, an answer
    // that was asked for under it is dropped. The host keeps its names for a whole session, so the test takes them away.
    private static void K2P3AnAnswerOfAnotherFolderIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.log.check", host.File("m.c600log", "a good log")); host.Runs(1); int said = host.Said.Count;
        host.Folders.Clear(); host.Run("file.document.open", host.File("n.6cs", "one", K2P3Other)); Equal(host.Folders["solves"], K2P3Other, "the name's folder now");
        host.Finish(1); Check(!host.Said.Skip(said).Any(line => line.Contains("m.c600log", StringComparison.Ordinal)), "an answer of the earlier folder was said: " + host.Said[^1]);
    }

    // Item 4: what a close asks about, from the store's own word.
    private static void K2P3UnsavedTextIsKnown()
    {
        var host = new K2P3Host(); string Unsaved() => host.Unsaved;
        Equal(Unsaved(), ""); string path = host.File("a.6cs", "one"); host.Run("file.document.open", path); Equal(Unsaved(), "", "a file just opened");
        host.Put("solves/a.6cs", "two"); Equal((Unsaved(), host.Docs["solves/a.6cs"].Text), ("a.6cs", "two"), "changed text");
        Equal(host.Doc("solves/a.6cs").SavedDigest, K2P3Hash("one"), "what the file has"); Equal(host.Disk[path], "one", "a change was written to the file");
        Equal(host.Run("file.document.close", null), "unsaved changes · save or discard before closing");
        host.Run("file.document.new", "script"); Equal(Unsaved(), "a.6cs, Untitled script 1", "a document that is in no file");
        host.Run("file.document.save", "solves/a.6cs"); Equal(Unsaved(), "Untitled script 1", "after the save");
        host.Run("file.document.close", "discard"); Equal(Unsaved(), "");
        // The same from the field, and for a document that is not open.
        var box = new K2P3Box(host); host.Set.Activate("solves/a.6cs"); box.Frame(); Equal(box.Typed("three"), null); Equal((Unsaved(), host.Docs["solves/a.6cs"].Text, host.Disk[path]), ("a.6cs", "three", "two"), "typed text");
        Equal(host.Services.Done("file.document.save", "gone", K2P3Press), "no open document `gone`", "a document that is not open"); Equal((host.Services.Done("file.document.save", "solves/a.6cs", K2P3Press), Unsaved(), host.Disk[path]), (null, "", "three"));
    }

    // The folders the solver opened and the modules' versions belong to a session: each opening gets them again.
    private static void K2P3ANewSessionGetsItsFoldersAndVersionsAgain()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("b.6cs", "two", K2P3Other));
        host.Services.Activated("mine", new string('a', 64)); host.Services.Activated("mine", new string('b', 64));
        host.Switch("s2");
        Equal((host.Folders["solves"], host.Folders["solves-2"]), (K2P3Folder, K2P3Other), "the folders' names"); Equal(host.Versions["mine"], new string('b', 64), "the active version");
        Equal(host.Tabs, "Session", "a document came with its folder"); Equal(host.Run("file.document.open", "solves-2/b.6cs"), null); Equal(host.Set.Active.Text, "two");
    }

    // Item 1: the lamp and the session's tab follow the recorder, whoever started it; a new session's is off.
    private static void K2P3TheRecorderIsTheSessions()
    {
        var host = new K2P3Host(); DocumentSignature Tab() => host.Set.Documents[0].Signature(null, false);
        Equal((Tab().Recording, Tab().Tip), (false, "Recording is off"), "a recorder that was not started"); Equal(host.Run("recording.start", null), "give the recording a name"); Equal(host.Run("recording.stop", null), "Recording is off");
        host.Services.Run("recording.start", "a", null); Check(!Tab().Recording && host.Said[^1].Contains(SessionGate.SolverOnly, StringComparison.Ordinal), "a recording started without the solver");
        host.Run("recording.start", "corner"); Equal((Tab().Recording, Tab().Tip, host.Services.Recording), (true, "recording", "corner")); Check(host.Services.TakeChange(), "the lamp is not told");
        host.Run("recording.stop", null); Equal(host.Sent[^1], """recording.stop {"recording":"corner"}"""); Check(!Tab().Recording, "a stopped recorder runs");
        host.Elsewhere(("recording.start", """{"name":"b"}""")); Check(Tab().Recording, "a recording that another part of the window started has no lamp"); host.Switch("s2"); Check(!Tab().Recording, "a new session records"); host.Recordings["corner"] = 5;
        host.Run("recording.play", K2P3Call("""recording.play("corner",3);""")); Equal(host.Sent[^1], """recording.play {"recording":"corner","from":3}"""); host.Finish(1); host.Run("recording.play", "corner"); Equal(host.Sent[^1], """recording.play {"recording":"corner"}""");
        Equal(host.Run("recording.convert", null), "give the recording a name"); Equal(host.Run("recording.convert", "corner"), "choose draft or source");
        host.Run("recording.convert", "corner:source"); Equal(host.Sent[^1], """recording.convert {"recording":"corner","target":"source"}""");
        host.Refuses = "a recording runs"; host.Run("recording.start", "c"); Check(!Tab().Recording, "a refused start records");
        Check(DocumentSetOfSample().Documents[0].Signature(null, false).Recording, "the sample's session no longer records");
    }
    private static DocumentSet DocumentSetOfSample() => new(new MemoryDocumentStore(), new SampleDocumentCompiler("m", Array.Empty<SolvingState>()));

    // The renderer has no surface for a further view, so none is opened; one that a program opened can be closed.
    private static void K2P3AFurtherViewCanBeClosed()
    {
        var host = new K2P3Host(); Equal(host.Run("view.open", "chart:state"), RowWords.NotBuilt); Equal(host.Run("view.close", "main.global"), RowWords.NotBuilt);
        host.Further.Add("chart"); host.Services.ViewsChanged(); host.Services.Settle(); Equal(host.Run("view.close", "chart"), null); Equal(host.Sent.Single(), """view.close {"view":"chart"}""");
        Equal(host.Run("view.close", "chart"), RowWords.NotBuilt, "a view that is closed");
    }

    // Items 1 and 4: the editor's field has the script's text, and each change is in the session at once.
    private static void K2P3TheCodeFieldIsAScriptOfTheSession()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host);
        Equal((box.Frame(), box.Text), (null, "starter"), "the field before any change"); Equal(host.Docs.Count, 0, "the starter text is a document");
        Equal(box.Typed("typed"), null); Equal(host.Docs["untitled-1"].Text, "typed", "the first change makes no script");
        Equal(host.Set.Active.Id, "session", "typing changes what the window shows"); Equal(host.Unsaved, "Untitled script 1");
        box.Typed("typed more"); Equal((host.Docs.Count, host.Docs["untitled-1"].Text), (1, "typed more"), "the second change");
        host.Opened("a.6cs", "one\r\ntwo\r\n"); box.Frame(); Equal(box.Text, "one\ntwo\n", "the script the window shows");
        int edits = host.Calls.Count; box.Frame(); box.Frame(); Equal(host.Calls.Count, edits, "a step asks the host with nothing new");
        box.Typed("one\nthree\n"); Equal(host.Docs["solves/a.6cs"].Text, "one\r\nthree\r\n", "the file's line ends"); Equal(box.Text, "one\nthree\n");
        host.Edit("solves/a.6cs", "another's"); host.Elsewhere(("file.document.save", """{"document":"solves/a.6cs"}""")); box.Frame(); Equal(box.Text, "another's", "a change from elsewhere");
        host.Set.Activate("session"); box.Frame(); Equal(box.Text, "another's", "the session has no text for the field");
        host.Switch("s2"); box.Frame(); Equal(box.Text, "starter", "the earlier session's text stays in the field"); Equal(host.Docs.Count, 0);
        host.Feed.End(); box.Frame(); Equal(box.Typed("late"), "no session is open", "a change that no session has"); Equal((box.Frame(), box.Text), (null, "late"), "the reason is said at each step");
        host.Switch("s3"); box.Frame(); Equal(host.Docs["untitled-1"].Text, "late", "the change did not reach the session that opened");
        Equal(new K2P3Box(new K2P3Host(false), "early") is { } early ? early.HandOver() : null, "no session is open", "a change from before the services is not known");
    }

    // P3-01: a change is of one script at the bytes the field showed. Where that script was closed and opened again, or its
    // text is another one now, the change becomes a script of its own and the message names it.
    private static void K2P3AChangeStaysWithItsScript()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); string path = host.Opened("a.6cs", "one"); box.Frame();
        host.Disk[path] = "new bytes"; box.Type("one, typed");
        host.Elsewhere(("file.document.close", """{"document":"solves/a.6cs"}"""), ("file.document.open", """{"file":"solves/a.6cs"}"""));
        box.Frame(); Equal(host.Docs["solves/a.6cs"].Text, "new bytes", "the change went over a script that was opened again");
        Equal(host.Docs["untitled-1"].Text, "one, typed", "the change is lost"); Equal(host.Said[^1], "the text typed in a.6cs is in Untitled script 1", "what became of it");
        host.Set.Activate("solves/a.6cs"); box.Frame(); Equal(box.Text, "new bytes");
        // Another part of the window writes the text, and no receipt says so.
        box.Type("typed again"); host.Edit("solves/a.6cs", "another's"); box.Frame();
        Equal((host.Docs["solves/a.6cs"].Text, host.Docs["untitled-2"].Text), ("another's", "typed again"), "the change went over a newer text"); Equal(host.Said[^1], "the text typed in a.6cs is in Untitled script 2", "what became of it");
        Equal((box.Text, host.Set.Active.Id), ("typed again", "untitled-2"), "the solver's own text left the field"); box.Typed("typed on"); Equal((host.Docs.Count, host.Docs["untitled-2"].Text), (3, "typed on"), "the next change");
        // Opened again with the same bytes, it is another document all the same.
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("one, typed");
        host.Elsewhere(("file.document.close", """{"document":"solves/a.6cs"}"""), ("file.document.open", """{"file":"solves/a.6cs"}""")); box.Frame();
        Equal((host.Docs["solves/a.6cs"].Text, host.Docs["untitled-1"].Text), ("one", "one, typed"), "the change went into the document that was opened after");
    }

    // P3-01: a change never goes into another session, not even into a script of the same name. It waits for its own.
    private static void K2P3AChangeNeverCrossesASession()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); box.Typed("mine"); box.Type("mine, typed");
        host.Switch("s2"); host.Elsewhere(("file.document.new", """{"kind":"script"}""")); box.Frame();
        Equal(host.Texts, "", "a change of the earlier session is in this one"); Equal(host.Said[^1], "the text typed in Untitled script 1 waits for its session", "what became of it");
        // Both have the name that they were typed under, and the one that no document has says its number.
        Equal((box.Text, host.Unsaved), ("starter", "Untitled script 1, Untitled script 1 (text-2)"), "the change is lost"); box.Typed("theirs"); Equal(host.Docs["untitled-2"].Text, "theirs", "the field in the new session");
        // The solve has its unsaved script again, as its log had it. The text goes into a script of its own, and both stay.
        host.Switch("s1"); box.Frame(); Equal((host.Docs["untitled-1"].Text, host.Docs["untitled-2"].Text), ("mine", "mine, typed"), "the change did not come back with its session"); Equal(host.Said[^1], "the text typed in Untitled script 1 is in Untitled script 2", "what became of it");
        Equal(host.Docs.Count, 2); box.Frame(); Equal((host.Docs.Count, host.Unsaved), (2, "Untitled script 1, Untitled script 2"), "the change comes back twice");
    }

    // P3-02: the host says which file a path means. One file is one document, however its path is spelled, and the document
    // shown is the host's.
    private static void K2P3OneFileIsOneDocument()
    {
        var host = new K2P3Host(); string old = host.Opened("a.6cs", "one"); host.Run("file.document.save_as", "solves/b.6cs"); Equal(host.Set.Active.Path, "solves/b.6cs"); string path = Path.Combine(K2P3Folder, "b.6cs");
        foreach (string typed in new[] { path, '"' + path + '"', " solves/b.6cs " })
        {
            host.Set.Activate("session"); host.Run("file.document.open", typed);
            Equal((host.Docs.Count, host.Set.Active.Path, host.Said[^1]), (1, "solves/b.6cs", "opened b.6cs"), "the open document of " + typed);
        }
        // The document's id is its first file's name, and that file is another one now.
        host.Run("file.document.open", "solves/a.6cs"); Equal((host.Docs.Count, host.Set.Active.Path, host.Set.Active.Text), (2, "solves/a.6cs", "one"), "the file of the first name");
        host.Run("file.document.open", old.ToUpperInvariant().Replace("SOLVES", "solves", StringComparison.Ordinal)); Check(host.Said[^1].Contains("is not a log or a script", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        host.Run("file.document.open", "solves\\b.6cs"); Check(host.Said[^1].EndsWith("`solves\\b.6cs` is not a file of an open folder", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        // A save over the file of another document is the host's to refuse, by either spelling.
        host.Run("file.document.new", "script"); host.Put(host.Set.Active.Id, "other");
        foreach (string typed in new[] { path, "solves/b.6cs" })
        {
            Equal(host.Run("file.document.save_as", typed), null, "the shell compares paths"); Check(host.Said[^1].EndsWith("`solves/b.6cs` is the file of another open document", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        }
        Equal((host.Disk[path], host.Set.Active.Path), ("one", null), "a refused save wrote");
        // The session's own log is a document of its file too.
        host.Set.Activate("session"); host.Run("file.document.save_as", "solves/s.c600log"); host.Run("file.document.new", "log"); host.Run("file.document.open", Path.Combine(K2P3Folder, "s.c600log"));
        Equal(host.Set.Active.Id, "session", "the session's own log is opened beside it");
        // The folder above gives the file a second name, and the session's log too. The host's answer names the document that has it.
        int open = host.Docs.Count; host.Run("file.document.open", host.File("n.6cs", "two", Path.GetDirectoryName(K2P3Folder))); host.Run("file.document.open", "k2p3/solves/b.6cs");
        Equal((host.Docs.Count, host.Set.Active.Path, host.Said[^1]), (open + 1, "solves/b.6cs", "opened b.6cs"), "one file has two documents");
        host.Run("file.document.open", "k2p3/solves/s.c600log"); Equal((host.Docs.Count, host.Set.Active.Id, host.Said[^1]), (open + 1, "session", "opened Session"), "the session's own log by its second name");
    }

    // P3-03: a document that the argument names and that is not open is refused by its name; only no name is the one shown.
    private static void K2P3AnUnknownDocumentIsRefusedByName()
    {
        var host = new K2P3Host(); string path = host.Opened("a.6cs", "one"); host.Put("solves/a.6cs", "two"); int sent = host.Sent.Count; string tabs = host.Tabs;
        foreach (var (row, typed) in new[] { ("save", "gone.6cs"), ("save", "solves/gone.6cs"), ("compile", "untitled-9"), ("close", "untitled-9"), ("close", "untitled-9:true"), ("close", "untitled-9:discard"), ("save_as", "untitled-9:solves/x.6cs") })
        {
            string? why = host.Run("file.document." + row, typed); string id = typed.Split(':')[0];
            Equal((why, host.Sent.Count, host.Tabs, host.Disk[path]), ($"no open document `{id}`", sent, tabs, "one"), row + " " + typed);
        }
        host.Set.Activate("session"); Equal(host.Run("file.document.close", "solves/a.6cs"), "unsaved changes · save or discard before closing", "a document that the argument names");
        Equal(host.Run("file.document.save", "solves/a.6cs"), null); Equal(host.Disk[path], "two"); host.Run("file.document.save_as", "solves/a.6cs:solves/c.6cs"); Equal(host.Sent[^1], """file.document.save_as {"document":"solves/a.6cs","destination":"solves/c.6cs"}""");
        host.Set.Activate("solves/a.6cs"); host.Put("solves/a.6cs", "three"); host.Run("file.document.close", "discard"); Equal(host.Tabs, "Session", "the document shown");
    }

    // P3-04: the field's text is unsaved until the session has it. What was refused stays, and is tried again when it changes
    // or a row asks for it.
    private static void K2P3TheFieldsTextIsUnsavedUntilTheSessionHasIt()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Refuses = "the lane is full";
        Check(box.Typed("typed")?.EndsWith("the lane is full", StringComparison.Ordinal) == true, "why the change is in no script"); Equal(host.Unsaved, "Untitled script (text-1)", "the only copy of the text is not unsaved");
        int sent = host.Sent.Count; box.Frame(); box.Frame(); Equal(host.Sent.Count, sent, "each step tries again"); Equal(box.Text, "typed");
        host.Refuses = null; box.Typed("typed on"); Equal((host.Docs["untitled-1"].Text, host.Unsaved), ("typed on", "Untitled script 1"), "the next change");
        host.Set.Activate("untitled-1"); host.NoEdit = "the store is busy"; Equal(box.Typed("typed more"), "the store is busy"); Equal((host.Doc("untitled-1").Text, host.Unsaved), ("typed more", "Untitled script 1"), "the refused text");
        string file = Path.Combine(K2P3Folder, "a.6cs"); sent = host.Sent.Count;
        foreach (var (row, typed) in new[] { ("save_as", file), ("compile", null), ("new", "script"), ("open", host.File("b.6cs", "b")) })
        {
            host.Run("file.document." + row, typed); Equal(host.Sent.Count, sent, row + " went on without the text"); Equal(host.Said[^1], "refused: the store is busy", row);
        }
        Check(!host.Disk.ContainsKey(file), "the earlier text was saved"); host.NoEdit = null; host.Run("file.document.save_as", file); Equal(host.Disk[file], "typed more", "the save did not take the text along"); Equal((host.Unsaved, host.Docs.Count), ("", 1));
        host.NoEdit = "the store is busy"; box.Typed("typed last"); Equal(host.Unsaved, "a.6cs", "a script whose file has another text than the field"); Equal(host.Tabs, "Session, a.6cs*", "its tab");
    }

    // P3-04: a row that comes between a change and the next frame acts on the text that the field shows.
    private static void K2P3ARowTakesTheFieldsTextAlong()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); string path = host.Opened("a.6cs", "one"); box.Frame();
        box.Type("good two"); host.Run("file.document.save", null); Equal((host.Disk[path], host.Said[^1]), ("good two", "saved a.6cs"), "the save is of the text before the change");
        box.Type("good three"); host.Run("file.document.compile", null); host.Finish(1); Equal(host.Docs["solves/a.6cs"].Text, "good three", "the compile is of the text before the change"); Equal(host.Set.Active.Lamp, CompileLamp.Clean);
        box.Type("good four"); Equal(host.Unsaved, "a.6cs", "a change that no frame has seen"); host.Run("file.document.close", null); Equal(host.Tabs, "Session, a.6cs*", "the change went with the document");
        host.Opened("b.6cs", "b"); Equal(host.Docs["solves/a.6cs"].Text, "good four", "the change is not in its script when another is shown"); box.Frame(); Equal(box.Text, "b");
        box.Type("b2"); Equal(box.HandOver(), null); Equal(host.Docs["solves/b.6cs"].Text, "b2", "a switch of the tab, which the window makes");
        // The solver discards the document with the change in it, also when the store does not take the change.
        host.NoEdit = "the store is busy"; box.Type("b3"); host.Run("file.document.close", "discard"); box.Frame(); Equal((host.Docs.Count, box.Text, host.Unsaved), (1, "good four", "a.6cs"), "a discarded change comes back");
    }

    // P3-05: a folder's name stays tied to the folder it was given for.
    private static void K2P3AFoldersNameStaysWithItsFolder()
    {
        var host = new K2P3Host(); string path = host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("a.6cs", "the other's", K2P3Other)); Equal(host.Folders["solves-2"], K2P3Other);
        host.Gone.Add(K2P3Folder); host.Switch("s2"); Equal(host.Folders["solves"], K2P3Other, "the host gives the name to the other folder");
        host.Run("file.document.open", "solves/a.6cs"); Equal((host.Docs.Count, host.Said[^1]), (0, "refused: the folder of `solves/a.6cs` is not open"), "the name leads into the other folder");
        host.Run("file.document.new", "script"); host.Run("file.document.save_as", "solves/a.6cs"); Equal(host.Disk[Path.Combine(K2P3Other, "a.6cs")], "the other's", "the name writes into the other folder");
        host.Run("file.log.export", "solves/x.c600log"); Check(host.Said[^1].EndsWith("the folder of `solves/x.c600log` is not open", StringComparison.Ordinal), host.Said[^1]);
        // The solver names the folder again: the name is the host's of now.
        host.Run("file.document.open", Path.Combine(K2P3Other, "a.6cs")); Equal((host.Set.Active.Path, host.Set.Active.Text), ("solves/a.6cs", "the other's"));
        host.Gone.Clear(); host.Run("file.document.open", path); Equal((host.Set.Active.Path, host.Set.Active.Text), ("solves-2/a.6cs", "one"), "the first folder again");
        host.Set.Activate("session"); host.Run("file.document.open", "solves/a.6cs"); Equal(host.Set.Active.Text, "the other's", "a name that the solver gave again");
        // R8 (P3-20): a folder that is named again keeps its place, so each name leads to its first folder in every later opening.
        host = new K2P3Host(); path = host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("a.6cs", "the other's", K2P3Other)); host.Run("file.document.open", path); host.Run("file.document.open", Path.Combine(K2P3Folder.ToUpperInvariant(), ".", "a.6cs"));
        host.Switch("s2"); Equal((host.Folders["solves"], host.Folders["solves-2"]), (K2P3Folder, K2P3Other), "the folders changed names");
        host.Run("file.document.open", "solves/a.6cs"); Equal(host.Set.Active.Text, "one", "the first name"); host.Run("file.document.open", "solves-2/a.6cs"); Equal(host.Set.Active.Text, "the other's", "the second name");
    }

    // P3-06: a document that was closed is not the one that takes its name, and its pane's body goes with it. The window's own
    // part is read from its source.
    private static void K2P3AClosedDocumentTakesItsPaneWithIt()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "one"); Document first = host.Doc("solves/a.6cs");
        host.Elsewhere(("file.document.close", """{"document":"solves/a.6cs"}"""), ("file.document.open", """{"file":"solves/a.6cs"}""")); Check(!ReferenceEquals(host.Doc("solves/a.6cs"), first), "a document that was opened again is the closed one");
        host.Run("file.document.new", "script"); Document mine = host.Set.Active; host.Switch("s2"); host.Run("file.document.new", "script"); Check(host.Set.Active.Id == mine.Id && !ReferenceEquals(host.Set.Active, mine), "a document of the next session is the earlier one's");
        string documents = Repo("renderer/shell/project/D02/ShellDocuments.cs"), refresh = documents.Split("internal static void Refresh(bool forward)")[1].Split("\n    }\n")[0];
        Check(refresh.IndexOf("DropClosed(frame, set);", StringComparison.Ordinal) is >= 0 and var drops && drops < refresh.IndexOf("ShowActive(frame, set);", StringComparison.Ordinal), "the bodies of closed documents stay");
        string drop = documents.Split("private static bool DropClosed(")[1].Split("\n    }\n")[0];
        foreach (string word in new[] { "set.Documents.Contains(", "frame.RemovePane(pane)", "Bodies.Remove(pane", "Views.Remove(pane)", ".QueueFree()" }) Check(drop.Contains(word, StringComparison.Ordinal), "a closed document's pane keeps something: " + word);
    }

    // P3-07: a check is of the file as it was read, in its folder.
    private static void K2P3ACheckSpeaksOfTheFileAsItWasRead()
    {
        var host = new K2P3Host(); string path = host.File("m.c600log", "a good log"); host.Run("file.log.check", path); host.Runs(1); host.Disk[path] = "a broken log"; host.Finish(1);
        Equal(host.Said[^1], $"solves/m.c600log as read · {K2P3Hash("a good log")} · compiled clean", "the message of a file that changed since");
        host.Run("file.log.check", host.File("m.c600log", "a good log", K2P3Other)); host.Finish(2); Equal(host.Said[^1], $"solves-2/m.c600log as read · {K2P3Hash("a good log")} · compiled clean", "the same name in another folder");
        // R9: a compile is of the opening of the document that it was asked for, also where the same bytes are opened again.
        host = new K2P3Host(); path = host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Runs(1);
        host.Elsewhere(("file.document.close", """{"document":"solves/a.6cs"}"""), ("file.document.open", """{"file":"solves/a.6cs"}""")); int said = host.Said.Count; host.Finish(1);
        Equal((host.Doc("solves/a.6cs").Lamp, host.Said.Count), (CompileLamp.NotCompiled, said), "the answer of a closed document is at the one that was opened after it");
    }

    private static string? K2P3Call(string line) => CallLine.Read(line, LabRegistry())!.Argument;

    // R7 (P3-08, P3-18): a recording's name and the step to play from are two arguments from the call to the host and back.
    private static void K2P3ARecordingIsNamedApartFromItsStep()
    {
        Check(K2P3Call("""recording.play("corner",3);""") != K2P3Call("""recording.play("corner:3");"""), "the step of one recording reads as the name of another");
        CommandRegistry registry = LabRegistry(); var palette = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (_, _) => null);
        var host = new K2P3Host(); ulong job = 0; const string play = RecordingCall.Row;
        foreach (string name in new[] { "corner", "corner:3", "corner:03", ":7", "b:c", "a corner, twice", "say \"hi\"", "\"hi\"", "back\\slash", "(a)", "a;", " a ", "{\"recording\":\"x\"}", "null", "7", "ecke \u00fc" })
        {
            // Another part of the window may give any name.
            host.Elsewhere(("recording.start", JsonSerializer.Serialize(new { name })), ("recording.stop", JsonSerializer.Serialize(new { recording = name })));
            foreach (long? step in new long?[] { null, 0, 4 })
            {
                var call = new RecordingCall(name, step); string line = call.Line, args = JsonSerializer.Serialize(step == null ? (object)new { recording = name } : new { recording = name, from = step });
                Equal((CallLine.Read(line, registry)?.Argument, RecordingCall.Read(call.Argument, out _)), (call.Argument, call), "the call " + line);
                PaletteRow row = palette.Find(line).Single(); Equal((row.Command, row.Argument), (play, call.Argument), "the palette's row of " + line);
                Equal(host.Run(row.Command, row.Argument), null, line); Equal(host.Sent[^1], play + " " + args, "what is sent for " + line);
                host.Finish(++job); Equal(host.Feed.Console.Console[^1], line, "the echo");
            }
        }
        // What is no step, and a call that an older window echoed, which may mean either: nothing is sent.
        int sent = host.Sent.Count;
        foreach (string step in new[] { "-1", "x", "1.5", "99999999999999999999" }) Equal(host.Run(play, K2P3Call($"recording.play(\"corner\",{step});")), RecordingCall.NoStep, step);
        foreach (string line in new[] { """recording.play("corner:3");""", "> recording.play corner:3" })
            Equal(host.Run(play, K2P3Call(line)), """write recording.play("corner",3); or recording.play("corner:3",null);""", line);
        Equal(CallLine.Read("""recording.play("corner",3,4);""", registry), null, "a call with three words");
        Equal(host.Run(play, K2P3Call("""recording.play("corner",5);""")), null); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: `corner` has no step 5; its steps are counted from 0"), "a step after the last");
        // The other rows take the exact name too.
        Equal(host.Run("recording.start", "corner:3"), null, "a name may end in a colon and a number"); Equal(host.Run("recording.stop", null), null); Equal(host.Sent[^1], """recording.stop {"recording":"corner:3"}""");
        Equal(K2P3Call(host.Feed.Console.Console[^1]), "corner:3", "the stop's echo"); Equal(host.Run("recording.convert", "corner:3:draft"), null); Equal(host.Sent[^1], """recording.convert {"recording":"corner:3","target":"draft"}""");
        // Whether a recording plays is the session's to say, at each call and in each opening.
        host.Unplayable["corner"] = "a module that it names is not active"; sent = host.Sent.Count; host.Run(play, "corner"); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: a module that it names is not active"), "a recording that does not play");
        host.Switch("s2"); host.Run(play, "corner"); Check(host.Said[^1].EndsWith("no recording named `corner`", StringComparison.Ordinal), "a recording of another solve: " + host.Said[^1]);
        host.Switch("s1"); sent = host.Sent.Count; host.Run(play, "corner"); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: a module that it names is not active"), "after the return");
        host.Unplayable.Clear(); host.Run(play, "corner"); Equal(host.Sent[^1], """recording.play {"recording":"corner"}""", "a recording that plays again without a receipt of its own");
    }

    // P3-10: an answer that comes while another document is shown names its own.
    private static void K2P3AResultNamesItsDocument()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Run("file.document.open", host.File("a.6cs", "good", K2P3Other)); host.Finish(1);
        Equal((host.Said[^1], host.Doc("solves/a.6cs").Lamp, host.Set.Active.Path, host.Set.Active.Lamp), ("solves/a.6cs · compiled clean", CompileLamp.Clean, "solves-2/a.6cs", CompileLamp.NotCompiled), "the answer over another document");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Said[^1], "compiled clean", "the answer of the document shown");
    }

    // Two solves that each have an unsaved script of the same name, opening and bytes; the first is open and its script shown.
    private static (K2P3Host Host, K2P3Box Box) K2P3Twins()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); box.Typed("mine"); host.Switch("s2"); box.Frame(); box.Typed("mine"); host.Switch("s1"); box.Frame();
        host.Set.Activate("untitled-1"); box.Frame(); Equal((box.Text, host.Texts), ("mine", "mine"), "the twins"); return (host, box);
    }

    // R1 (P3-13): a row and a text belong to the opening that the solver acted on. A key on its way may open another solve, or
    // the same one again, inside the host's next call: nothing then reaches that opening, and the text stays.
    private static void K2P3OpeningDuringHandover()
    {
        foreach (string to in new[] { "s2", "s1" })
        {
            var (host, box) = K2P3Twins(); int sent = host.Sent.Count; box.Type("mine, typed"); host.Posted.Enqueue(to); string? why = box.HandOver();
            Equal((host.Texts, why, host.Sent.Count), ("mine", "another session is open now", sent), "before the first call, " + to); Check(host.Unsaved.EndsWith("Untitled script 1 (text-3)", StringComparison.Ordinal), "the text is lost: " + host.Unsaved);
            (host, box) = K2P3Twins(); box.Type("mine, typed"); host.After("document untitled-1", () => host.Posted.Enqueue(to)); Equal(box.Frame(), "another session is open now", "a key inside the read, " + to); host.Services.Settle(); box.Frame();
            Check(host.Docs["untitled-1"].Text == "mine", "after the read, " + to); Check(host.Texts == "mine|mine, typed" == (to == "s1") && (to == "s1" || host.Unsaved.EndsWith("Untitled script 1 (text-3)", StringComparison.Ordinal)), "the text after it, " + to + ": " + host.Texts + " / " + host.Unsaved);
        }
    }

    // R2 (P3-02, P3-12): a row's own answer says which document it was about. No inventory is compared with an earlier one, and
    // one that does not come changes nothing.
    private static void K2P3OnlyTheReturnedInstanceIsUsed()
    {
        // The inventory does not come after New: the text has its one script all the same.
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Fail("documents"); box.Typed("typed"); host.Services.Settle(); box.Frame(); Check(!box.Editable && box.Text == "", "a list that did not come leaves the field open"); host.Services.Settle(); box.Frame(); Equal((box.Editable, box.Text), (true, "typed"), "the field after the list came"); box.Typed("typed on"); box.Frame();
        Equal((host.Rows("file.document.new"), host.Texts), (1, "typed on"), "a script for each try");
        // Another script, which nobody has read of, is there before the solver's own.
        host = new K2P3Host(); host.Beside(("file.document.new", """{"kind":"script"}""")); host.Run("file.document.new", "script"); Equal(host.Set.Active.Id, "untitled-2", "another part's script is shown for the solver's");
        // The document comes into view once the inventory has it.
        host = new K2P3Host(); host.Fail("documents"); host.Run("file.document.open", host.File("a.6cs", "one")); for (int step = 0; step < 4; step++) host.Services.Settle();
        Equal((host.Set.Active.Id, host.Said[^1], host.Rows("file.document.open")), ("solves/a.6cs", "opened a.6cs", 1), "an open whose inventory came later");
    }

    // R3 (P3-04, P3-14): a text is the window's until the session says that it has these bytes.
    private static void K2P3AnEditNeedsItsOwnAcknowledgment()
    {
        // The edit is taken and the read after it is not: the text stays unsaved and its script stays the same.
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one\r\ntwo\r\n"); box.Frame(); host.After("edit solves/a.6cs", () => host.Fail("document solves/a.6cs"));
        box.Typed("one\nthree\n"); Equal((host.Docs["solves/a.6cs"].Text, host.Unsaved), ("one\r\nthree\r\n", "a.6cs"), "a text that the session has not said it has");
        box.Typed("one\nthree\nfour\n"); Equal((host.Docs.Count, host.Docs["solves/a.6cs"].Text, host.Count("edit solves/a.6cs")), (1, "one\r\nthree\r\nfour\r\n", 2), "the next text");
        // Another part of the window edits the script and brings the first bytes back: that is no longer the text that the solver typed over.
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("one, typed"); host.Edit("solves/a.6cs", "another's"); host.Edit("solves/a.6cs", "one"); box.Frame();
        Equal(host.Texts, "one|one, typed", "the text went over another's edit");
        // The read fails twice after an edit: the text is read for again, and is not sent again. Its bytes are UTF-8 with the file's line ends.
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one\r\n"); box.Frame(); host.After("edit solves/a.6cs", () => { host.Fail("document solves/a.6cs"); host.Fail("document solves/a.6cs"); }); Equal(box.Typed("\u00e9\n\u4e2d\ud83d\ude00\n"), "the store is busy", "why"); Equal(host.Unsaved, "a.6cs");
        Equal(box.HandOver(), null); Equal((host.Count("edit solves/a.6cs"), host.Docs["solves/a.6cs"].Hash, host.Pending.All.Count), (1, K2P3Hash("\u00e9\r\n\u4e2d\ud83d\ude00\r\n"), 0), "the text was sent again");
        // The call says that it was done, and another part of the window has put its own text there at once.
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); host.After("edit solves/a.6cs", () => host.Edit("solves/a.6cs", "another's")); Equal(box.Typed("typed"), null); Equal(host.Texts, "another's|typed", "a call's own status was believed");
        // A refused text does not go into the next session, and a script of its own takes it when its solve is open again.
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); host.NoEdit = "the store is busy"; Equal(box.Typed("typed"), "the store is busy"); host.Switch("s2"); host.NoEdit = null; box.Frame(); box.Typed("theirs"); Equal((host.Texts, host.Unsaved), ("theirs", "Untitled script 1, a.6cs (text-1)"), "a refused text in the next session");
        host.Switch("s1"); box.Frame(); Equal((host.Texts, host.Said[^1]), ("typed", "the text typed in a.6cs is in Untitled script 1"), "its own session");
    }

    // R4 (P3-04, P3-14, P3-17): whatever takes the documents along has the text that the solver typed, or does not run.
    private static void K2P3EveryConsumerHasTheText()
    {
        foreach (var (row, argument) in new[] { ("file.log.export", "session:c600log:solves/x.c600log"), ("file.document.save", "session") })
        {
            var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); host.Run("file.document.save_as", "session:solves/x.c600log"); box.Frame(); string log = Path.Combine(K2P3Folder, "x.c600log");
            if (row == "file.log.export") { host.Switch("s1"); host.Run("file.document.open", "solves/a.6cs"); box.Frame(); }
            host.Quick = true; box.Type("typed"); host.Run(row, argument); Check(host.Disk[log].Contains("solves/a.6cs* typed", StringComparison.Ordinal), row + " wrote the documents without the text: " + host.Disk[log]);
            int sent = host.Sent.Count; string had = host.Disk[log]; host.NoEdit = "the store is busy"; box.Type("typed on"); host.Run(row, argument);
            Equal((host.Sent.Count, host.Disk[log], host.Said[^1]), (sent, had, "refused: the store is busy"), row + " ran without the text");
        }
    }

    // R5 (P3-15): a text whose solve is not open has its own name, survives the field, and goes into a script of its own as soon
    // as its solve is asked for it.
    private static void K2P3RecoverySurvivesHandoverAndDetach()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); box.Typed("mine"); box.Type("mine, typed"); host.Switch("s2"); box.Frame(); host.Switch("s1");
        Equal((box.HandOver(), host.Texts), (null, "mine|mine, typed"), "the first handover after the return does not bring the text");
        // Without the field.
        host = new K2P3Host(); box = new K2P3Box(host); box.Typed("mine"); box.Type("mine, typed"); host.Switch("s2"); box.Frame(); box.Gone(); Equal(host.Unsaved, "Untitled script 1 (text-2)", "the text went with the field");
    }

    // R6 (P3-16): the script that is shown decides what the field has, also when its bytes are no text.
    private static void K2P3UnreadableIsNotThePreviousScript()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); Equal(box.Text, "one");
        string path = Path.Combine(K2P3Folder, "b.6cs"); host.Disk.Raw[path] = new byte[] { 0x6F, 0xFF, 0xFE }; host.Run("file.document.open", path); box.Frame(); Equal(host.Set.Active.Id, "solves/b.6cs");
        Equal(box.Text, "", "the field has the text of the script before"); box.Typed("typed"); Equal((host.Docs["solves/a.6cs"].Text, host.Docs.Count), ("one", 2), "typing went into the script before");
        Equal(box.View, new ScriptView("", ServiceAnswers.NoText, true), "what the field shows for it"); int sent = host.Sent.Count; Equal((box.HandOver(), host.Sent.Count), (null, sent));
        // The session's tab brings the script before back, and a new text of the unreadable one is a text.
        host.Services.Select("session"); box.Frame(); Equal((box.Text, box.Editable), ("one", true), "the field beside the session"); host.Put("solves/b.6cs", "two"); host.Services.Select("solves/b.6cs"); box.Frame(); Equal((box.Text, box.Editable, box.View!.Other), ("two", true, true), "a text that reads now");
        // A script with no text in it is one.
        host.Run("file.document.open", host.File("c.6cs", "")); box.Frame(); Equal((box.Text, box.Editable), ("", true), "an empty script"); box.Typed("c"); Equal(host.Docs["solves/c.6cs"].Text, "c");
        // The documents could not be read: what was typed stays, and comes back with them.
        host.NoEdit = "the store is busy"; box.Typed("c, typed"); host.Fail("documents"); host.Elsewhere(("file.document.new", """{"kind":"script"}""")); box.Frame(); Equal((box.Text, box.View, host.Unsaved), ("", new ScriptView("", "the store is busy", true), "b.6cs, c.6cs"), "while the documents are not read");
        host.NoEdit = null; for (int step = 0; step < 3; step++) host.Services.Settle(); box.Frame(); Equal((box.Text, box.Editable, box.HandOver(), host.Docs["solves/c.6cs"].Text), ("c, typed", true, null, "c, typed"), "after they are");
    }

    // R1: a key that opens another solve, or the same one again, waits while a row is asked for. The row reaches no session, and
    // it is not sent later. A job that began before the key is the earlier session's.
    private static void K2P3AKeyOnItsWayStopsEveryRow()
    {
        foreach (string to in new[] { "s2", "s1" })
        {
            foreach (var (row, argument) in new (string, string?)[] { ("file.document.new", "script"), ("file.document.open", "solves/b.6cs"), ("file.document.save", null), ("file.document.save_as", "solves/c.6cs"), ("file.document.compile", null),
                ("file.document.close", "discard"), ("file.log.export", "solves/x.c600log"), ("file.log.check", "solves/b.c600log"), ("recording.start", "a"), ("recording.play", "corner"), ("recording.convert", "corner:draft") })
            {
                var host = new K2P3Host(); var box = new K2P3Box(host); string path = host.Opened("a.6cs", "one"); host.File("b.6cs", "b"); host.Recordings["corner"] = 5; box.Frame(); box.Type("typed"); int sent = host.Sent.Count;
                host.Posted.Enqueue(to); host.Run(row, argument); string what = row + " before " + to;
                Equal((host.Sent.Count, host.Said[^1], host.Disk[path], host.Feed.Jobs.Live.Count, host.Unsaved), (sent, "refused: another session is open now", "one", 0, "a.6cs (text-1)"), what);
                host.Services.Settle(); host.Services.Settle(); Equal((host.Sent.Count, host.Texts), (sent, ""), what + " was sent later");
            }
            // Inside the call that makes the text's script: the text does not follow into the session that opened.
            var made = new K2P3Host(); var field = new K2P3Box(made); made.After("invoke file.document.new", () => made.Posted.Enqueue(to)); Equal(field.Typed("mine"), "another session is open now", "a key inside New, " + to);
            Equal((made.Texts, made.Unsaved), ("", "Untitled script (text-1)"), "after it, " + to); made.Services.Settle(); field.Frame();
            Equal((made.Texts, made.Rows("file.document.new")), to == "s1" ? ("|mine", 2) : ("", 1), "the text's own solve, " + to);
            // Between the read of the script and what follows it, and inside the edit.
            foreach (string call in new[] { "document untitled-1", "edit untitled-1" })
            {
                (made, field) = K2P3Twins(); field.Type("mine, typed"); made.After(call, () => made.Posted.Enqueue(to)); made.Run("file.document.save_as", Path.Combine(K2P3Folder, "a.6cs")); made.Services.Settle(); field.Frame();
                Check(made.Rows("file.document.save_as") == 0 && !made.Disk.ContainsKey(Path.Combine(K2P3Folder, "a.6cs")), "a save went to the session that opened inside " + call + ", " + to);
                Check(to == "s1" ? made.Texts.Contains("mine, typed", StringComparison.Ordinal) : made.Texts == "mine", "the texts after a key inside " + call + ", " + to + ": " + made.Texts);
            }
            made = new K2P3Host(); made.Opened("a.6cs", "good"); made.After("invoke file.document.compile", () => made.Posted.Enqueue(to)); made.Run("file.document.compile", null); Equal(made.Said[^1], "refused: another session is open now", "a compile of the earlier session");
            made.Run("file.document.new", "log"); made.Run("file.log.export", "solves/x.c600log"); made.Services.Settle(); Equal(made.Calls.Count(call => call.StartsWith("result", StringComparison.Ordinal)), 0, "a job of the earlier session is awaited");
        }
        // The keys are not answered: nothing goes on, and the text stays.
        var one = new K2P3Host(); var box1 = new K2P3Box(one); string file = one.Opened("a.6cs", "one"); box1.Frame(); box1.Type("typed"); int before = one.Sent.Count;
        one.Fail("prepare", "KN5:resource_limit.engine_lost: the keys are not answered"); one.Run("file.document.save", null); Equal((one.Sent.Count, one.Disk[file], one.Said[^1], one.Unsaved), (before, "one", "refused: the keys are not answered", "a.6cs"), "a save without the keys");
        one.Fail("prepare", "KN5:resource_limit.engine_lost: the keys are not answered"); Equal((box1.HandOver(), one.Count("edit solves/a.6cs")), ("the keys are not answered", 0), "a handover without the keys"); Equal((box1.HandOver(), one.Docs["solves/a.6cs"].Text), (null, "typed"), "the next one");
    }

    // R2: an answer that is missing, that is of something else or that does not agree with itself is none. Nothing is shown, edited
    // or said to be done for it, and nothing is asked for again by itself.
    private static void K2P3AnAnswerThatIsNoneIsNotActedOn()
    {
        var wrong = new Action<JsonNode>[] { one => one["document"] = null, one => one["document"]!["kind"] = "log", one => one["document"]!["made"] = false, one => one["document"]!["number"] = null, one => one["document"]!["file"] = "solves/z.6cs", one => one["command"] = "another" };
        for (int at = 0; at <= wrong.Length; at++)
        {
            // The last one: the receipt itself is gone when the window asks.
            void Breaks(K2P3Host one) { if (at < wrong.Length) one.Change("receipt file.document.new", wrong[at]); else one.After("invoke file.document.new", one.Lose); }
            var host = new K2P3Host(); var box = new K2P3Box(host); Breaks(host); Equal(box.Typed("typed"), SessionFeed.OutcomeUnknown, "the answer " + at); for (int step = 0; step < 3; step++) { host.Services.Settle(); box.Frame(); }
            Equal((host.Rows("file.document.new"), host.Texts, host.Count("edit untitled-1"), host.Unsaved, box.Text), (1, "", 0, "Untitled script 1, Untitled script (text-1)", "typed"), "a script whose answer is none, " + at);
            // The next receipt shows that one was lost, and what waits for an answer then is asked for once more.
            if (at == wrong.Length) Equal(box.HandOver(), "the session changed meanwhile", "a gap in the receipts");
            Equal((box.HandOver(), host.Texts, host.Rows("file.document.new")), (null, "|typed", 2), "the solver asks for it again, " + at);
            host = new K2P3Host(); Breaks(host); host.Run("file.document.new", "script"); Equal((host.Set.Active.Id, host.Said[^1], host.Tabs), ("session", "refused: its outcome is unknown", "Session, Untitled script 1*"), "New, " + at);
        }
        // A save and a close of another opening or another text of the document.
        foreach (string field in new[] { "number", "edit" })
        {
            var host = new K2P3Host(); host.Opened("a.6cs", "one"); host.Change("receipt file.document.save", one => one["document"]![field] = 99); host.Run("file.document.save", null); Equal(host.Said[^1], "refused: its outcome is unknown", "a save, " + field);
            host.Change("receipt file.document.close", one => one["document"]![field] = 99); host.Run("file.document.close", null); Equal((host.Said[^1], host.Tabs), ("refused: its outcome is unknown", "Session"), "a close, " + field);
        }
        // The list of the documents: the window keeps what it has until a whole one comes, and no row goes on meanwhile.
        static JsonNode Twin(JsonNode list, string? name) { JsonNode twin = list["documents"]![0]!.DeepClone(); if (name != null) twin["document"] = name; else twin["number"] = 98; return twin; }
        foreach (var (what, make) in new (string, Action<JsonNode>)[] { ("two of a name", list => list["documents"]!.AsArray().Add(Twin(list, null))), ("two of a number", list => list["documents"]!.AsArray().Add(Twin(list, "z"))), ("another session", list => list["session"] = "s9"),
            ("another epoch", list => list["epoch"] = 99), ("another version", list => list["version"] = 2), ("another kind", list => list["documents"]![0]!["kind"] = "x"), ("no digest", list => list["documents"]![0]!["sha256"] = "x"), ("no active document", list => list.AsObject().Remove("active")),
            ("another text than the document's own answer", list => list["documents"]![1]!["edit"] = 99) })
        {
            var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); host.Change("documents", make); host.Elsewhere(("file.document.new", """{"kind":"script"}""")); box.Frame();
            Equal((host.Services.Unread, host.Tabs, box.Editable), (ServiceAnswers.Unreadable, "Session, a.6cs", false), "a list with " + what); int sent = host.Sent.Count; host.Change("documents", make); host.Run("file.document.save", null); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: " + ServiceAnswers.Unreadable), "a save over a list with " + what);
            for (int step = 0; step < 4; step++) host.Services.Settle(); box.Frame(); Equal((host.Services.Unread, host.Tabs, box.Editable, box.Text), (null, "Session, a.6cs, Untitled script 1*", true, "one"), "the next list after " + what);
        }
        var last = new K2P3Host(); last.Change("document untitled-1", one => one["contents"] = null); last.Elsewhere(("file.document.new", """{"kind":"script"}""")); Equal(last.Tabs, "Session", "a text that is none and says that it reads");
        // Another part of the window makes a script directly after the solver's own.
        last = new K2P3Host(); last.After("invoke file.document.new", () => last.Beside(("file.document.new", """{"kind":"script"}"""))); last.Run("file.document.new", "script"); Equal((last.Set.Active.Id, last.Docs.Count), ("untitled-1", 2), "the later receipt of the same row was taken");
    }

    // R4: each row that takes the documents along has what was typed, also before a frame has seen it, or it does not run. So have a
    // tab, and the ways back in the history.
    private static void K2P3EveryRowWaitsForTheText()
    {
        foreach (var (row, argument) in new (string, string?)[] { ("file.document.new", "script"), ("file.document.open", "solves/b.6cs"), ("file.document.save", null), ("file.document.save_as", "solves/c.6cs"), ("file.document.compile", null),
            ("file.log.export", "c600log:solves/x.c600log"), ("file.log.export", "c600:solves/x.c600.json"), ("file.log.export", "mpult:solves/x.log") })
        {
            var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); host.File("b.6cs", "b"); box.Frame(); box.Type("typed"); host.NoEdit = "the store is busy"; int sent = host.Sent.Count; string files = string.Join("|", host.Disk.Raw.Keys);
            Equal(host.Run(row, argument), null, row); Equal((host.Sent.Count, host.Said[^1], string.Join("|", host.Disk.Raw.Keys), host.Set.Active.Id, host.Unsaved), (sent, "refused: the store is busy", files, "solves/a.6cs", "a.6cs"), row + " " + argument + " ran without the text");
            host.NoEdit = null; Equal(host.Run(row, argument), null, row); Check(host.Sent.Count == sent + 1 && host.Docs["solves/a.6cs"].Text == "typed", row + " " + argument + " went before the text");
        }
        // Another tab.
        var one = new K2P3Host(); var field = new K2P3Box(one); one.Opened("a.6cs", "one"); field.Frame(); field.Type("typed"); one.NoEdit = "the store is busy"; Equal((one.Services.Select("session"), one.Set.Active.Id), ("the store is busy", "solves/a.6cs"), "a tab without the text");
        one.NoEdit = null; Equal((one.Services.Select("session"), one.Set.Active.Id, one.Docs["solves/a.6cs"].Text), (null, "session", "typed"), "a tab"); Equal(one.Services.Select("gone"), "no open document `gone`");
        // A close that the session refuses keeps the text that the solver discards, and so does one while they typed on.
        field.Frame(); one.Services.Select("solves/a.6cs"); one.NoEdit = "the store is busy"; field.Type("typed on"); one.Refuses = "the lane is full"; one.Run("file.document.close", "discard"); field.Frame();
        Equal((field.Text, one.Unsaved, one.Tabs), ("typed on", "a.6cs", "Session, a.6cs*"), "a refused close"); one.Refuses = one.NoEdit = null; one.After("invoke file.document.close", () => field.Type("typed later")); one.Run("file.document.close", "discard"); field.Frame();
        Equal((one.Texts, one.Unsaved, field.Text), ("typed later", "Untitled script 1", "typed later"), "a text that is newer than the close");
        // The history, by the window's row and by a send of its own.
        foreach (string row in new[] { SessionRows.Undo, SessionRows.Redo })
        {
            var host = new K2P3Host(from: new K2P1Session(1, 2)); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); host.NoEdit = "the store is busy"; string? Runs() => host.Gate.Run(row, null, K2P3Press, (command, argument) => host.Feed.Why(command, argument));
            int sent = host.Sent.Count; Equal((Runs(), host.Sent.Count), ("the store is busy", sent), row + " ran without the text"); Equal(host.Gate.Send(row, host.Feed.Args(row)!, K2P3Press), new SentCall(SentState.NotSent, Why: "the store is busy"), row + " was sent without the text");
            host.NoEdit = null; Equal((Runs(), host.Rows(row), host.Docs["solves/a.6cs"].Text), (null, 1, "typed"), row);
        }
        foreach (string row in new[] { "session.rollback", "tool.mine.shown" }) { one.NoEdit = "the store is busy"; field.Type("typed " + row); Equal(one.Gate.Send(row, "{}", K2P3Press), new SentCall(SentState.NotSent, Why: "the store is busy"), row); }
        Check(!SessionGate.Takes("view.close") && !SessionGate.Takes("twist.apply"), "a row that reads no text waits for one");
    }

    // R5: what a switch of the solve and a close list (P2's part asks here), and what the solver's answer to one text does. It is
    // about the text that was listed, needs no editor, and never reaches another solve.
    private static void K2P3AListedTextIsSavedOrDropped()
    {
        string Names(K2P3Host one) => string.Join(", ", one.Solve.Unsaved.Select(text => $"{text.Document.Name} {text.Session ?? "-"}")); SolveText Text(K2P3Host one, string name) => one.Solve.Unsaved.Single(text => text.Document.Name == name);
        var host = new K2P3Host(); var box = new K2P3Box(host); string path = host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); Equal(Names(host), "a.6cs s1", "the list"); Check(ReferenceEquals(host.Solve.Unsaved[0], host.Solve.Unsaved[0]), "a text that did not change is another one in the next list");
        SolveText listed = Text(host, "a.6cs"); Equal((listed.Document.Text, listed.Epoch), ("typed", "1"), "the picture"); box.Type("typed on");
        Equal((host.Solve.Save(listed, K2P3Press), host.Solve.DropRefusal(listed), host.Solve.Drop(listed, K2P3Press), host.Disk[path], host.Unsaved), (SolveTexts.Stale, SolveTexts.Stale, SolveTexts.Stale, "one", "a.6cs"), "an answer about an earlier text");
        host.NoEdit = "the store is busy"; Equal((host.Solve.Save(Text(host, "a.6cs"), K2P3Press), host.Disk[path]), ("the store is busy", "one"), "a save without the text"); host.NoEdit = null; Equal((host.Solve.Save(Text(host, "a.6cs"), K2P3Press), host.Disk[path], Names(host)), (null, "typed on", ""), "a save");
        host.Run("file.document.new", "script"); Equal((host.Solve.Save(Text(host, "Untitled script 1"), K2P3Press), host.Rows("file.document.save")), (SolveTexts.NeverSaved, 1), "a save without a file");
        listed = Text(host, "Untitled script 1"); host.Put("untitled-1", "made"); Equal((listed.Document.Text, Text(host, "Untitled script 1").Document.Text), ("", "made"), "the picture of a text that the session has"); listed = Text(host, "Untitled script 1"); host.Refuses = "the lane is full"; Equal((host.Solve.DropRefusal(listed), host.Solve.Drop(listed, K2P3Press), Names(host)), (null, "the lane is full", "Untitled script 1 s1"), "a refused close"); host.Refuses = null; Equal((host.Solve.Drop(listed, K2P3Press), Names(host), host.Docs.Count), (null, "", 1), "a drop");
        // A text that the session refused is dropped with its document all the same.
        host.Services.Select("solves/a.6cs"); box.Frame(); host.NoEdit = "the store is busy"; box.Type("typed last"); Equal((host.Solve.HandOver(), host.Solve.Drop(Text(host, "a.6cs"), K2P3Press), Names(host), host.Disk[path]), ("the store is busy", null, "", "typed on"), "a drop of a refused text");

        // Two solves with a script of the same name; each text is of its own solve, and waits for it.
        host = new K2P3Host(); box = new K2P3Box(host); foreach (string solve in new[] { "s2", "s3" }) { box.Typed("saved"); box.Type("mine in " + host.Services.At!.Value.Session); host.Switch(solve); box.Frame(); }
        Equal((Names(host), host.Texts), ("Untitled script 1 (text-2) -, Untitled script 1 (text-4) -", ""), "the texts of two solves");
        SolveText first = Text(host, "Untitled script 1 (text-2)"), second = Text(host, "Untitled script 1 (text-4)"); Equal((first.Document.Text, second.Document.Text), ("mine in s1", "mine in s2"));
        Equal((host.Solve.Save(first, K2P3Press), host.Solve.HandOver(), host.Rows("file.document.save")), (SolveTexts.OfAClosedSolve, null, 0), "a save while its solve is closed");
        Equal((host.Solve.Drop(second, null), Names(host).Contains("text-4", StringComparison.Ordinal)), (SessionGate.SolverOnly, true), "a drop without the solver"); Equal((host.Solve.Drop(second, K2P3Press), Names(host)), (null, "Untitled script 1 (text-2) -"), "a drop while its solve is closed");
        // The field goes and comes back, and the session's services too. The text stays, and does not show in the field of another solve.
        box.Gone(); host.Attached = false; Equal((host.Solve.HandOver(), Names(host), host.Solve.Save(first, K2P3Press)), (null, "Untitled script 1 (text-2) -", SolveTexts.OfAClosedSolve), "without the services"); host.Attached = true; box = new K2P3Box(host); Equal(box.Text, "starter", "a new field");
        host.Switch("s2"); Equal((box.HandOver(), host.Texts), (null, "saved"), "the solve whose text was dropped"); host.Switch("s1"); Equal((box.HandOver(), host.Texts, Names(host)), (null, "saved|mine in s1", "Untitled script 1 s1, Untitled script 2 s1"), "the solve whose text waited");
        // The solve is open again and refuses the text: it stays its own, and can be dropped.
        host = new K2P3Host(); box = new K2P3Box(host); box.Typed("saved"); box.Type("mine"); host.Switch("s2"); host.Switch("s1"); host.NoEdit = "the store is busy"; Equal((box.HandOver(), host.Texts), ("the store is busy", "saved|"), "a text that its own solve refuses");
        Check(Names(host).EndsWith("Untitled script 2 s1", StringComparison.Ordinal), "its place: " + Names(host)); Equal((host.Solve.Drop(host.Solve.Unsaved[^1], K2P3Press), host.Texts), (null, "saved"), "its drop");
        // What the solve's folder is to have: every document as the window has it, also a saved one, and none that does not read.
        string Kept(K2P3Host one) => string.Join("|", one.Solve.Kept.Select(text => $"{text.Document.Id}{(text.Document.Dirty ? "*" : "")} {text.Document.Text} {text.Session} {text.Epoch}")) + " > " + (one.Solve.Active ?? "-");
        host = new K2P3Host(); box = new K2P3Box(host); Equal(Kept(host), " > -", "a solve without documents"); host.Opened("a.6cs", "one"); host.Opened("b.6cs", "two"); box.Frame(); box.Type("typed"); Equal(Kept(host), "solves/a.6cs one s1 1|solves/b.6cs* typed s1 1 > solves/b.6cs", "the documents");
        host.Services.Select("session"); Equal(host.Solve.Active, null, "the session in front"); host.Put("solves/a.6cs", new byte[] { 0x6F, 0xFF }); Equal(Kept(host), "solves/b.6cs* typed s1 1 > -", "a document that does not read"); Check(!host.Solve.Gone("solves/a.6cs"), "it is not closed");
        host.Run("file.document.close", "solves/b.6cs:discard"); Equal((Kept(host), host.Solve.Gone("solves/b.6cs"), host.Solve.Gone("solves/z.6cs")), (" > -", true, false), "a closed document"); host.Run("file.document.open", "solves/b.6cs"); Check(!host.Solve.Gone("solves/b.6cs"), "a document that is open again");
        host.After("invoke file.document.close", host.Lose); host.Run("file.document.close", "solves/b.6cs"); host.Elsewhere(("file.document.new", """{"kind":"script"}""")); host.Services.Settle(); Check(host.Solve.Gone("solves/b.6cs") && host.Solve.Kept.Count == 1, "a close whose receipt was lost");
        host.Switch("s2"); Equal((host.Solve.Gone("solves/b.6cs"), Kept(host)), (false, " > -"), "another solve"); host.Attached = false; Equal((host.Solve.Gone("solves/b.6cs"), Kept(host)), (false, " > -"), "without the services");
        // Typed while no solve is open.
        host = new K2P3Host(false); box = new K2P3Box(host); box.Type("early"); Equal((host.Solve.HandOver(), Names(host), host.Solve.Save(host.Solve.Unsaved[0], K2P3Press)), (null, "Untitled script (text-1) -", SessionRows.NoSession), "a text of no solve");
    }

    // R9: a result is taken once, for the job, the opening and the bytes that it names. Any other says nothing, and the solver hears that
    // the outcome is unknown.
    private static void K2P3AResultIsWhollyItsJobs()
    {
        foreach (var (what, make) in new (string, Action<JsonNode>)[] { ("owner", one => one["owner"] = "view"), ("job", one => one["job"] = 9), ("row", one => one["row"] = "file.log.check"), ("command", one => one["command"] = "x"), ("request", one => one["request"] = "x"), ("type", one => one["type"] = "x"),
            ("digest", one => one["digest"] = "x"), ("session", one => one["session"] = "s9"), ("epoch", one => one["epoch"] = 9), ("version", one => one["version"] = 2), ("dropped", one => (one["dropped"], one["value"]) = (true, null)), ("document", one => one["value"]!["document"] = "solves/b.6cs") })
        {
            var host = new K2P3Host(); host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Change("result 1", make); host.Finish(1); host.Services.Settle(); host.Services.Settle();
            Equal((host.Set.Active.Lamp, host.Said[^1], host.Count("result 1")), (CompileLamp.NotCompiled, "refused: its outcome is unknown", 1), "a result of another " + what);
        }
        foreach (var (field, other) in new[] { ("file", "solves/y.c600log"), ("format", "c600") })
        {
            var host = new K2P3Host(); host.Run("file.log.export", Path.Combine(K2P3Folder, "x.c600log")); host.Change("result 1", one => one["value"]![field] = other); host.Finish(1); Equal(host.Said[^1], "refused: its outcome is unknown", "an export of another " + field);
        }
        // The value that the host dropped before the window asked, and a receipt that never came.
        var last = new K2P3Host { Quick = true }; last.After("invoke file.document.compile", last.Drops); last.Opened("a.6cs", "good"); last.Run("file.document.compile", null); Equal((last.Set.Active.Lamp, last.Said[^1]), (CompileLamp.NotCompiled, "refused: its outcome is unknown"), "a dropped value");
    }

    // The window closes when the session has written itself with every unsaved document, or when the solver leaves again after they
    // read what that does not keep. Nothing is dropped by it.
    private static void K2P3TheWindowLeavesWithNothingLost()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); Equal((host.Leaves(0), host.Sent[^1], host.Own), (null, "app.exit {}", "the session\nsolves/a.6cs* typed"), "an exit");
        host.Switch("s1"); Equal(host.Texts, "typed", "the solve's next opening"); Equal((new K2P3Host().Leaves(0), new K2P3Host(false).Leaves(0)), (null, null), "nothing is unsaved, or no solve is open");
        // Why the session does not have the text or does not write it: once, and while it stays so.
        const string again = " · close again to leave without it";
        foreach (var (what, make, words) in new (string, Action<K2P3Host>, string)[] { ("a refused text", one => one.NoEdit = "the store is busy", "the store is busy"), ("a refused exit", one => one.Refuses = "the lane is full", "the lane is full"),
            ("Jumble", one => one.Jumble = true, "this session has no log to keep unsaved documents (1): save or close them first"), ("a log that is not written", one => one.Unwritable["session.c600log"] = "the disk is full", "the disk is full") })
        {
            host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); make(host); Equal(host.Leaves(10), "not kept: a.6cs · " + words + again, what); Equal(host.Leaves(10.4), "not kept: a.6cs · " + words + again, "a double click, " + what);
            box.Type("typed on"); Equal(host.Leaves(20), "not kept: a.6cs · " + words + again, "another text than the one that the words were of, " + what); Equal((host.Leaves(22), host.Unsaved, box.Text), (null, "a.6cs", "typed on"), "the solver leaves again, " + what);
            // They stay instead, and save it.
            (host.NoEdit, host.Refuses, host.Jumble) = (null, null, false); host.Unwritable.Clear(); host.Run("file.document.save", null); Equal((host.Leaves(30), host.Unsaved, host.Disk[Path.Combine(K2P3Folder, "a.6cs")]), (null, "", "typed on"), "the solver stays, " + what);
        }
        foreach (var (what, make, words) in new (string, Action<K2P3Host>, string)[] { ("the keys", one => one.Fail("prepare", "the keys are not answered"), "the keys are not answered"), ("the call", one => one.Fail("invoke app.exit", "the engine is lost"), "the engine is lost"),
            ("the receipt", one => one.After("invoke app.exit", one.Lose), SessionFeed.OutcomeUnknown), ("an answer that is none", one => one.Change("receipt app.exit", receipt => receipt["document"]!["documents"] = null), SessionFeed.OutcomeUnknown), ("no answer", one => one.Change("receipt app.exit", receipt => receipt["document"] = null), SessionFeed.OutcomeUnknown) })
        {
            host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); make(host); Equal(host.Leaves(0), "not kept: a.6cs · " + words + again, what); Equal((host.Leaves(0.1), host.Own), (null, "the session\nsolves/a.6cs* typed"), "the next exit, " + what);
        }
        // The log that the solver chose: with nothing unsaved the session's own is enough, and they hear of the other.
        host = new K2P3Host(); host.Run("file.document.save_as", Path.Combine(K2P3Folder, "x.c600log")); host.Unwritable["solves/x.c600log"] = "the disk is full"; Equal((host.Leaves(0), host.Leaves(2)), ("`solves/x.c600log` was not written: the disk is full · close again to leave", null), "the chosen log");
        // A text of a closed solve, and a key on its way that closes the solve of one.
        const string closed = SolveTexts.OfAClosedSolve; host = new K2P3Host(); box = new K2P3Box(host); box.Typed("mine"); box.Type("mine, typed"); host.Switch("s2"); box.Frame(); Equal((host.Leaves(0), host.Rows("app.exit")), ($"not kept: Untitled script 1 (text-2) · {closed}{again}", 1), "a text of a closed solve");
        host.Switch("s1"); Equal((host.Leaves(5), host.Own), (null, "the session\nuntitled-1* mine\nuntitled-2* mine, typed"), "its solve is open again");
        host = new K2P3Host(); box = new K2P3Box(host); host.Opened("a.6cs", "one"); box.Frame(); box.Type("typed"); host.Posted.Enqueue("s2"); Equal((host.Leaves(0), host.Texts), ($"not kept: a.6cs (text-1) · another session is open now · {closed}{again}", ""), "a key that opens another solve");
        // Without a session, and without its documents.
        host = new K2P3Host(false); box = new K2P3Box(host); box.Type("early"); Equal((host.Leaves(0), host.Leaves(2), host.Sent.Count), ("not kept: Untitled script (text-1) · no session is open" + again, null, 0), "a text of no solve");
        host = new K2P3Host(); host.Absent["documents"] = "the folder of the documents does not open"; host.Switch("s2"); Equal((host.Leaves(0), host.Sent.Count), (null, 0), "a session without its documents");
    }

    // The window's own part of all this, which the lab does not build: what comes before what.
    private static void K2P3TheWindowAsksForTheTextFirst()
    {
        static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        static void InOrder(string body, string what, params string[] words)
        {
            int at = -1; foreach (string word in words) { int next = body.IndexOf(word, at + 1, StringComparison.Ordinal); Check(next > at, $"{what}: `{word}` is not there in its place"); at = next; }
        }
        string shell = Repo("renderer/shell/project/Shell.cs"), results = Repo("renderer/shell/project/Shell.Results.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs"), editor = Repo("renderer/shell/project/Editor/EditorPanel.cs");
        InOrder(Body(shell, "private void BeginClose()"), "a close of the window", "ShellAdapters.Services.Leave(Seconds()) is { } left", "return;", "_closeBegun = true;", "GetTree().Quit();", "HideWindow();", "library.CloseSession(");
        InOrder(Body(shell, "private void CloseSession()"), "a quit of the shell's own", "if (!_closeBegun)", "?.Leave(Seconds())", "library.KeyDrain(_host)", "library.CloseSession("); InOrder(shell, "the window's close is the shell's", "if (ControlOnClose || ShellAdapters.Services.Missing is null)", "GetTree().AutoAcceptQuit = false;");
        InOrder(Body(shell, "private void SendTurn("), "a key of the history or of a macro", "SessionRows.HostBinds(Magic600.Chrome.SessionRows.Undo, chord)", "SessionRows.HostBinds(Magic600.Chrome.SessionRows.Redo, chord)", "chord == Editor.EditorPanel.Key", "ShellAdapters.Services.HandOver() is { } held", "return;", ".KeyPost(");
        InOrder(Body(results, "private void AttachResults("), "the rows of the window", "Gate.Guard = ShellAdapters.Services.HandOver;", "Prepare = ((ISessionHost)this).Prepare", "adapter.Attach(seat)");
        InOrder(Body(editor, "private void Invoke(int index)"), "a macro's row", "Held() is { } held", "return;", "Context.Host.Invoke("); InOrder(Body(editor, "private void Check()"), "a check of the macro", "Held() is { } held", "return;", "_library.Check("); InOrder(Body(editor, "private void Activate()"), "an activation", "Held() is { } held", "return;", "_library.Activate(");
        foreach (string row in new[] { "private void Complete()", "private void Sync()" }) Check(Body(editor, row).Contains("_unavailable != null", StringComparison.Ordinal), row + " reads a field that has no text to edit");
        InOrder(Body(editor, "private void Show(ScriptView view)"), "another text in the field", "_code.Text = view.Text;", "_code.ClearUndoHistory();", "_code.Editable = view.Unavailable == null;", "_checked = null;", "_diagnostics.Clear();"); Check(editor.Contains("_code.TextChanged += ShellAdapters.Services.Typed;", StringComparison.Ordinal), "a change is not taken when it is made");
        InOrder(Body(adapter, "public void Detach()"), "the end of the services", "services.Field = null;", "_services = null;"); InOrder(Repo("renderer/shell/project/D02/ShellDocuments.cs"), "another tab", "tabs.Activated += id =>", "ShellAdapters.Services.Select(id) is { } why", "ShowActive(frame, set);");
    }

    // The window script d03-d-document-rows runs on a session with Jumble on. What its steps expect to read (renderer/shell/d03_d.py) is
    // what the rows say here.
    private static void K2P3TheRowsScriptSaysWhatTheSessionSays()
    {
        var host = new K2P3Host { Jumble = true }; string expected = Repo("renderer/shell/d03_d.py"); CommandRegistry registry = LabRegistry(); var said = new List<string>(); using JsonDocument script = JsonDocument.Parse(Repo("renderer/shell/d02_scripts/d03-d-document-rows.json"));
        foreach (JsonElement step in script.RootElement.GetProperty("steps").EnumerateArray())
        {
            if (!step.TryGetProperty("command", out JsonElement row)) { foreach (ulong job in host.Feed.Jobs.Live.Select(live => live.Job).ToArray()) host.Finish(job); said.Add(host.Said.LastOrDefault() ?? ""); continue; }
            string? why = host.Run(row.GetString()!, step.TryGetProperty("argument", out JsonElement argument) ? argument.GetString() : null); string label = registry.Commands[row.GetString()!].Label + ": ";
            said.Add(why != null ? label + why : host.Said[^1].Replace("refused: ", label, StringComparison.Ordinal));
        }
        Sequence(said, new[] { "", "opened Untitled log 1", "Open document: `census.6cs` is not a file of an open folder", "Save document: never saved · use Save as", "Save document as: the destination names another kind of document", said[5], "compiled clean",
            "Close document: unsaved changes · save or discard before closing", "closed Untitled log 1" }, "what the rows say: " + string.Join(" | ", said));
        foreach (string line in said.Skip(1).Where((_, at) => at != 4)) Check(expected.Contains('"' + line.Split(": ", 2)[^1].Replace("·", "\\u00b7", StringComparison.Ordinal) + '"', StringComparison.Ordinal), "the script's expectation has not: " + line);
        Equal((host.Tabs, host.Leaves(0)), ("Session", null), "the end of the script");
    }
    private static void K2P3TheHostIsCalledInOnePlace()
    {
        string[] calls = { "Services(_host)", "OpenFolder(_host", "Documents(_host)", "Document(_host", "EditDocument(_host", "ActiveModule(_host", "Views(_host)", "JobResult(_host" };
        string shell = Path.Combine(Root, "renderer", "shell", "project");
        foreach (string file in Directory.EnumerateFiles(shell, "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(Path.DirectorySeparatorChar + "obj" + Path.DirectorySeparatorChar, StringComparison.Ordinal)))
        {
            string text = File.ReadAllText(file); bool adapter = Path.GetFileName(file) == "ShellAdapters.Services.cs";
            foreach (string call in calls) Equal(Regex.Matches(text, Regex.Escape("_library." + call)).Count, adapter ? 1 : 0, Path.GetFileName(file) + " " + call);
            if (Path.GetFileName(file) is not "HostLibrary.Services.cs" and not "ShellAdapters.Services.cs") Check(!Regex.IsMatch(text, "\"m6h_(services|open_folder|documents|document|edit_document|active_module|views)\""), Path.GetFileName(file) + " names an export of the services");
        }
        // P3-11: two exports give a status alone. Their calls read no answer, which would be another call's.
        string host = Repo("renderer/shell/project/ShellAdapters.Services.cs").Split("private sealed class ServiceHost")[1]; Equal(Regex.Matches(host, @"_library\.Answer\(").Count, 1, "the places that read an answer");
        foreach (string call in new[] { "m6h_edit_document", "m6h_active_module" }) Check(host.Contains("Done(\"" + call + "\"", StringComparison.Ordinal), call + " reads an answer that it does not give");
        Check(!host.Split("Done(string call, int code)")[1].Split("\n        }\n")[0].Contains("_library.Answer(", StringComparison.Ordinal), "a call without an answer reads one");
        string editor = Repo("renderer/shell/project/Editor/EditorPanel.cs"), activate = editor.Split("private void Activate()")[1].Split("\n    }\n")[0];
        Check(activate.IndexOf("_library.Activate(", StringComparison.Ordinal) < activate.IndexOf("ShellAdapters.Services.Activated(candidate.Module, candidate.Candidate);", StringComparison.Ordinal), "the active version does not reach the session");
        Check(editor.Split("public void OnFrame(")[1].IndexOf("FollowScript();", StringComparison.Ordinal) is > 0 and var follows && follows < editor.Split("public void OnFrame(")[1].IndexOf("Sync();", StringComparison.Ordinal), "the field is checked before the session has its text");
    }

    // Item 1: the sample's store and compiler are made for the sample's set alone, and the sample keeps them.
    private static void K2P3NoSampleOutsideSampleMode()
    {
        string documents = Repo("renderer/shell/project/D02/ShellDocuments.cs"), sample = documents.Split("private static DocumentSet SampleSet(")[1].Split("\n    }\n")[0], rest = documents.Replace(sample, "", StringComparison.Ordinal);
        foreach (string word in new[] { "SampleDocuments.Store(", "new SampleDocumentCompiler(", "SampleDocuments.ExitInventory(" }) Check(sample.Contains(word, StringComparison.Ordinal) && !rest.Contains(word, StringComparison.Ordinal), word + " is made outside the sample's set");
        Check(!rest.Contains("new MemoryDocumentStore", StringComparison.Ordinal) && rest.Contains("demo != null ? SampleSet(frame, demo.States) : ShellAdapters.Services.Set;", StringComparison.Ordinal), "the window's documents are not the session's");
        DocumentSet set = SessionServices.Documents(new PendingTexts()); Equal(set.Open("census.6cs"), null, "a sample file is there"); set.New(DocumentKind.Log);
        try { set.CompileDocument(set.Active.Id); throw new Exception("a sample compiler answered"); } catch (InvalidOperationException) { }
    }
}
