using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P3, the host that its tests run against: it answers as renderer/bridge/host/src/services.rs does.
internal static partial class Program
{
    private static readonly UserEvent K2P3Press = UserEvent.Click("palette");
    private static readonly string K2P3Folder = Path.Combine(Path.GetTempPath(), "k2p3", "solves"), K2P3Other = Path.Combine(Path.GetTempPath(), "k2p3", "other", "solves");
    private static readonly Lazy<CommandRegistry> K2P3Registry = new(LabRegistry);
    private static string K2P3Hash(string text) => Document.Hash(Encoding.UTF8.GetBytes(text));

    // An open document of the store: its bytes, the number of this opening of it and that of its text. One counter gives both,
    // so a text that comes back has another number (documents.rs, DocumentStore::number).
    private sealed class K2P3Doc
    {
        public static readonly UTF8Encoding Strict = new(false, true);
        public required string Kind { get; init; }
        public required long Number { get; init; }
        public string? File, Saved;
        // K2 P4-30 (documents/links.rs): the whole path of a file that it does not have now, and why it has none or none with its text.
        public string? Link, Note;
        public byte[] Bytes = Array.Empty<byte>();
        public long Edit;
        public string Text => Encoding.UTF8.GetString(Bytes);
        public string Hash => Document.Hash(Bytes);
        public bool Dirty => File == null || Note != null || Saved != Hash;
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
    // table, and what it says that the solver saw against what is here. What a test puts between two calls has the call's name:
    // "prepare", "documents", "document <id>", "edit <id>", "invoke <row>" and the others as Calls lists them.
    private sealed class K2P3Host : ISessionHost, IServiceHost
    {
        // Asks: nobody said that a file which is there may go (SharedDocuments::asking).
        private sealed class Job { public string Row = "", Command = ""; public JsonElement Args; public bool Ran, Asks; public object? Value; public K2P3Refusal? Error; }
        // A result that the host keeps, of whatever session: the newest one of a command, a request and a digest is the answer.
        private sealed record Kept(ulong Job, string Row, string Command, string Digest, string Opening, object? Value);
        private static readonly Dictionary<string, string[]> Table = Rows();
        private readonly int cursor, length;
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
        private int untitled, openings;
        private long numbers, commands;
        private string? sessionFile, sessionSaved, capture, active;
        private string[] back = Array.Empty<string>();
        // The scripts that each solve opens with, by their ids and files (the walk over the sequences has them).
        private readonly Func<string, (string Id, string File)[]>? starts;
        // The live session's own log, where no file was chosen for it, and the unsaved texts that the last exit wrote into it.
        public string? Own { get; private set; }
        public string[] Logged { get; private set; } = Array.Empty<string>();
        // The same with their names and bytes, as the next start of the program reads them from that log.
        public IReadOnlyList<(string Id, string Kind, byte[] Bytes)> Exited { get; private set; } = Array.Empty<(string, string, byte[])>();
        public string Opening => "o" + openings;
        public string Name => session.Name;
        public readonly SortedDictionary<string, K2P3Doc> Docs = new(StringComparer.Ordinal);
        public readonly K2P3Disk Disk = new();
        public readonly Dictionary<string, string> Folders = new(), Absent = new(), Unplayable = new();
        // The recordings of the open solve by their steps, and the folders that do not open now.
        public SortedDictionary<string, int> Recordings => recorded.TryGetValue(session.Name, out var own) ? own : recorded[session.Name] = new(StringComparer.Ordinal);
        public readonly HashSet<string> Gone = new();
        // Sent: the rows that were for the session as it is. Calls: the exports. Said: the window's words. Did: what the host did, in the window's words.
        public readonly List<string> Sent = new(), Calls = new(), Said = new(), Further = new(), Did = new();
        // Why the layer refuses each row, and why the store refuses each edit. Once: the next of either is refused.
        public string? Refuses, NoEdit;
        public bool Once;
        // How many of the next answers do not read, though the host did what was asked; below 0 none does any more. Blind: the
        // host compares nothing that a call says (no host does; the walk has to find it).
        public int Crash;
        public bool Blind;
        // Why the log of a name cannot be written, or nothing in the solve's own folder ("saves"), and whether the session has Jumble on,
        // which converts to no log.
        public readonly Dictionary<string, string> Unwritable = new();
        public bool Quick, Jumble;
        /// <summary>What the host says of the log that it cannot make while Jumble stands here for a log that is too large.</summary>
        public object? NoLog;
        // A session that converts to no log, in a folder that takes nothing: it can keep no text, and refuses the exit that would need it to.
        public void Refuse() => (Jumble, Unwritable["saves"]) = (true, "the disk is full");
        // What happens once after the next job is admitted and before it runs, within the call or later.
        public Action? Admitted;
        public SessionFeed Feed { get; } = new(K2P3Registry.Value, () => "10:00");
        public SessionGate Gate { get; }
        public SessionServices Services { get; }
        public DocumentSet Set => Services.Set;
        public SolveTexts Solve { get; }

        // Moved: each solve has a step to undo and one to redo. Log: what the last exit left in the log of the solve that opens.
        // Places: what stands beside its texts of their files, and Gone: the folders that do not open.
        public K2P3Host(bool open = true, bool moved = false, Func<string, (string Id, string File)[]>? starts = null, Action<K2P3Disk>? files = null, IReadOnlyList<(string Id, string Kind, byte[] Bytes)>? log = null,
            IReadOnlyDictionary<string, (string Path, string? Saved)>? places = null, params string[] gone)
        {
            (cursor, length) = moved ? (1, 2) : (0, 0); session = new K2P1Session(cursor, length); this.starts = starts; files?.Invoke(Disk); Gone.UnionWith(gone);
            Files = new FileChoice((question, folder, taken) => { (Dialog, DialogFolder, answer) = (question, folder, taken); Dialogs++; return null; });
            Gate = new SessionGate(K2P3Registry.Value, Feed, this);
            Feed.Said += (text, _) => Said.Add(text);
            if (open) Begins();
            Restores(log, places);
            Open = open;
            Read();
            Services = new SessionServices(SessionServices.Documents(), Feed, this);
            Solve = new SolveTexts(Services);
            Gate.Guard = Services.Field.Held;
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
        private bool Crashes() { if (Crash > 0) { Crash--; return true; } return Crash < 0; }
        private bool Refused() { bool once = Once; Once = false; return once; }

        // The input on its way, by a name and what it does: a key that opens a solve, as an undo may, or another part of the window.
        // The host answers it inside its next call, whatever that is but an edit (Turns::settle), and only the next read of the
        // receipts tells the window.
        public readonly Queue<(string Name, Action Does)> Posted = new();
        public void Key(string solve) => Posted.Enqueue((solve, () => Opens(solve)));
        private void Drain() { while (Posted.TryDequeue(out var one)) one.Does(); }
        // A long act that runs beside the calls (keys.rs, long): no call waits for it, and each that needs the session is refused.
        public string? Act;
        public bool Waits => Act != null;
        public string? Prepare()
        {
            Calls.Add("prepare");
            if (Failing("prepare") is { } why) return why;
            if (Act != null) return "KN7:busy.lane_full: the session is still busy with " + Act;
            Drain(); Take(); Then("prepare"); return null;
        }
        public void SettleKeys() => Prepare();

        public bool Open { get; private set; }
        // The command of the last row, as the answer of its call names it, that answer, and what the call said that the solver saw.
        public string? Command { get; private set; }
        public string? Answer { get; private set; }
        public string? Saw { get; private set; }
        public string? Recover() => null;
        public (bool, bool, string?) Cancel(SessionJob stopped) { End(stopped.Job, "cancelled"); return (true, true, null); }
        // An answer that does not read is asked for again: the receipts after the newest one that the window has.
        private void Take()
        {
            if (receipts.Count == 0) return;
            if (Crashes()) { Feed.Take("{"); return; }
            foreach (string receipt in receipts.ToArray()) { receipts.Remove(receipt); Feed.Take(receipt); }
        }
        // The receipts, and then the jobs, whose list answers the keys on their way first.
        public void Read() { Take(); Drain(); Take(); Feed.Jobs.Take(List()); }
        // A receipt that the host no longer has when the window asks.
        public void Lose() => receipts.RemoveAt(0);
        private string List() => K2P1Jobs(live.Select(one => K2P1Job("session", (int)one.Key, one.Value.Row)).ToArray(), done.Select(one =>
            (object)new { owner = "session", job = one.Job, command = one.Command, request = "r", row = one.Row, type = "document", digest = one.Digest, state_digest = "s", stale = false, dropped = one.Value == null }).ToArray());

        // The receipt that P1's session writes, with what the host's own has besides: the opening, the command, the document it was
        // about and a job's result.
        private string Whole(string answer, string? command, object? document = null, object? result = null, string? row = null)
        {
            JsonNode root = JsonNode.Parse(answer)!, receipt = root["receipts"]![0]!;
            receipt["opening"] = Opening; if (command != null) receipt["command"] = command;
            receipt["document"] = JsonSerializer.SerializeToNode(document); receipt["result"] = JsonSerializer.SerializeToNode(result);
            root["receipts"]![0] = Made("receipt " + row, receipt.DeepClone());
            return root.ToJsonString();
        }
        private void Begins()
        {
            openings++; receipts.Add(Whole(session.Open(), null));
            foreach (var (id, file) in starts?.Invoke(session.Name) ?? Array.Empty<(string, string)>()) { Folders["solves"] = K2P3Folder; byte[] bytes = Bytes(file); Insert(id, "script", file, bytes, Document.Hash(bytes)); active ??= id; }
        }

        // Another session, or the same one opened again: nothing of the store is the earlier one's, and the numbers of its jobs,
        // commands and documents start again. A solve gets the unsaved documents back that its last opening had, by their names
        // and without a file.
        public void Opens(string name)
        {
            (drafts[session.Name], linked[session.Name]) = (Docs.Where(one => one.Value.Dirty).Select(one => (one.Key, one.Value.Kind, one.Value.Bytes)).ToList(), Places());
            session = session.Next(name, cursor, length);
            Docs.Clear(); Folders.Clear(); Further.Clear(); live.Clear(); (job, untitled, numbers, commands, sessionFile, sessionSaved, capture, active) = (0, 0, 0, 0, null, null, null, null);
            Begins();
            Restores(drafts.GetValueOrDefault(name), linked.GetValueOrDefault(name));
        }
        // saves/places.json, and every text of the session as it lies beside it (links.rs, generation.rs).
        private readonly Dictionary<string, IReadOnlyDictionary<string, (string Path, string? Saved)>> linked = new();
        public IReadOnlyDictionary<string, (string Path, string? Saved)> Places() => Docs.Where(one => (one.Value.File ?? one.Value.Link) != null).ToDictionary(one => one.Key, one => (one.Value.Link ?? Place(one.Value.File!), one.Value.Saved));
        public IReadOnlyList<(string Id, string Kind, byte[] Bytes)> Texted => Docs.Select(one => (one.Key, one.Value.Kind, one.Value.Bytes)).ToArray();
        private void Restores(IReadOnlyList<(string Id, string Kind, byte[] Bytes)>? kept, IReadOnlyDictionary<string, (string Path, string? Saved)>? places)
        {
            foreach (var (id, kind, bytes) in kept ?? Array.Empty<(string, string, byte[])>())
            {
                Insert(id, kind, null, bytes, null);
                if (places == null || !places.TryGetValue(id, out var place)) continue;
                K2P3Doc doc = Docs[id]; (doc.Link, doc.Saved, doc.Note) = (place.Path, place.Saved, "folder"); string folder = Path.GetDirectoryName(place.Path)!;
                if (Gone.Any(gone => Same(gone, folder))) continue;
                string file = Granted(folder) + "/" + Path.GetFileName(place.Path); if (Holder(place.Path) != null) doc.Note = "held"; else Attach(doc, file);
            }
            back = (kept ?? Array.Empty<(string Id, string Kind, byte[] Bytes)>()).Select(one => one.Id).ToArray();
        }
        public void Switch(string name) { Opens(name); Read(); Services.Settle(); }

        // A job's thread reads what it needs when it runs, and the layer takes its answer later.
        public void Runs(ulong id)
        {
            Job one = live[id]; if (one.Ran) return;
            one.Ran = true;
            try { one.Value = Answered(one.Row, one.Args, one.Asks); } catch (K2P3Refusal refusal) { one.Error = refusal; }
        }
        public void Finish(ulong id) { End(id, "committed"); Read(); Services.Settle(); }

        // A job's own receipt has the source "job" and the command that started it, also when it ended before the call returned
        // (turns.rs, Open::step). A stopped job publishes nothing.
        private void End(ulong id, string outcome)
        {
            if (outcome == "committed") Runs(id);
            live.Remove(id, out Job? ended); string? digest = null;
            if (outcome == "committed" && ended!.Error == null) done.Add(new Kept(id, ended.Row, ended.Command, digest = K2P3Hash(JsonSerializer.Serialize(ended.Value)), Opening, ended.Value));
            receipts.Add(Whole(session.Did(ended!.Row, null, outcome: ended.Error == null ? outcome : "refused", source: "job", args: ended.Args, code: ended.Error?.Code, message: ended.Error?.Message, job: id),
                ended.Command, result: digest == null ? null : new { type = "document", digest }, row: ended.Row));
        }
        // The host drops a result's value, and keeps its name.
        public void Drops() => done[^1] = done[^1] with { Value = null };

        // Rows that another part of the window sent, whose receipts come in one answer. Beside: nobody has read them yet, and
        // the window's words are not about them.
        public void Beside(params (string Row, string Args)[] rows)
        {
            int own = Did.Count;
            foreach (var (row, args) in rows) { JsonElement given = JsonDocument.Parse(args).RootElement; object? told = Do(row, given); receipts.Add(Whole(session.Did(row, null, args: given), null, told, row: row)); }
            Did.RemoveRange(own, Did.Count - own);
        }
        public void Elsewhere(params (string Row, string Args)[] rows) { Beside(rows); Read(); Services.Settle(); }
        // Another part of the window gives a document this text. Change: no receipt says so. Put: one does, and the window reads it.
        public void Writes(string id, string text) => (Held(id).Bytes, Docs[id].Edit) = (Encoding.UTF8.GetBytes(text), ++numbers);
        public void Tells(string id) => receipts.Add(Whole(session.Did("file.document.save", null, outcome: "no_effect", args: new { document = id }), null, Told(id)));
        public void Put(string id, string text) { Writes(id, text); Tells(id); Read(); Services.Settle(); }

        private static bool Exclusive(string row) => row is "file.document.compile" or "file.log.check" or "file.log.export";

        // Every answer of a call is written with its fields in the order of their names (json.rs, canonical).
        private static JsonNode? Ordered(JsonNode? node) => node switch
        {
            JsonObject fields => new JsonObject(fields.OrderBy(field => field.Key, StringComparer.Ordinal).Select(field => KeyValuePair.Create(field.Key, Ordered(field.Value)))),
            JsonArray items => new JsonArray(items.Select(Ordered).ToArray()), _ => node?.DeepClone(),
        };
        private static string Canonical(object answer) => Ordered(JsonSerializer.SerializeToNode(answer))!.ToJsonString();

        // The two rows that write to a file which they name, and whether a call of one says that the file which is there may go.
        private static bool Writing(string? row) => row is "file.document.save_as" or "file.log.export";
        private static bool Asking(string row, string expect) => Writing(row) && !JsonDocument.Parse(expect).RootElement.TryGetProperty("replace", out _);

        // What a call said that the solver saw, against what is here (services.rs, expectation and compare): the stale answer, or
        // null. The form is the row's own, with exactly its fields.
        private string? Stale(string expect, string? row)
        {
            JsonElement seen = JsonDocument.Parse(expect).RootElement; string? of = row == "app.exit" ? "unsaved" : row is null or "file.document.save" or "file.document.save_as" or "file.document.compile" or "file.document.close" ? "document" : null;
            bool replaces = Writing(row) && seen.TryGetProperty("replace", out JsonElement said) && said.ValueKind == JsonValueKind.True;
            Sequence(seen.EnumerateObject().Select(field => field.Name), new[] { "opening", of, replaces ? "replace" : null }.OfType<string>(), $"{row} says that the solver saw {expect}");
            object? Mark(string id) => id == "session" ? new { document = id, number = (long?)null, edit = (long?)null, sha256 = (string?)null, file = sessionFile ?? "session.c600log" }
                : Docs.TryGetValue(id, out K2P3Doc? doc) ? new { document = id, number = doc.Number, edit = doc.Edit, sha256 = doc.Hash, file = doc.File } : null;
            object? here = of == "document" ? Mark(seen.GetProperty(of).GetProperty("document").GetString()!) : of == null ? null : Docs.Where(one => one.Value.Dirty).Select(one => new { document = one.Key, number = one.Value.Number, edit = one.Value.Edit });
            return Blind || seen.GetProperty("opening").GetString() == Opening &&(of == null || seen.GetProperty(of).GetRawText() == JsonSerializer.Serialize(here)) ? null
                : Canonical(new { code = "KN5:stale.revision_changed", current = here, opening = Opening });
        }

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) => throw new Exception(row + " went without what the solver saw");

        public (bool Taken, ulong Job, string? Why) InvokeOn(string row, string args, string expect)
        {
            Drain(); Command = Answer = null; Saw = expect; JsonElement given = JsonDocument.Parse(args).RootElement; string call = "invoke " + row;
            string[] takes = row.StartsWith("tool.", StringComparison.Ordinal) ? Array.Empty<string>() : Table[row];
            foreach (JsonProperty field in given.EnumerateObject()) Check(takes.Contains(field.Name) || takes.Contains(field.Name + "?"), $"{row} does not take {field.Name}");
            foreach (string needed in takes.Where(name => !name.EndsWith('?') && name is not "token")) Check(given.TryGetProperty(needed, out _), $"{row} needs {needed}");
            if (Stale(expect, row) is { } stale) { bool reads = !Crashes(); Check(ServiceAnswers.IsStale(stale), "the answer of a stale call"); Answer = reads ? stale : "{"; return (!reads, 0, reads ? SessionGate.Changed : null); }
            if (Failing(call) is { } lost) return (false, 0, lost);
            Sent.Add(row + " " + args); string command = "i" + ++commands; object? told; bool asks = Asking(row, expect); Command = Crashes() ? null : command;
            // The answer of a call that was taken (Receipt::to_json): its document, and of a refusal whether the file that it names is there.
            void Answers(object status, object? document, bool exists = false)
            {
                var whole = new Dictionary<string, object?> { ["command"] = command, ["request"] = "r", ["job"] = null, ["status"] = status, ["opening"] = Opening };
                if (document != null) whole["document"] = document; if (exists) whole["exists"] = true;
                Answer = Command == null ? "{" : Made("answer " + row, JsonNode.Parse(Canonical(whole)))!.ToJsonString();
            }
            try
            {
                if (Refused()) throw new K2P3Refusal("KN7:busy.lane_full", "refused once");
                if (Refuses is { } why) throw new K2P3Refusal("KN7:busy.lane_full", why);
                if (Exclusive(row) && live.Values.Any(one => Exclusive(one.Row))) throw new K2P3Refusal("KN7:busy.lane_full", "the exclusive lane holds a job");
                told = Do(row, given, asks);
            }
            catch (K2P3Refusal refusal)
            {
                // A refusal of the layer is a receipt of the command, and the call was taken (m6h_invoke).
                object? of = row == "app.exit" ? Told("session", made: false) : row.StartsWith("file.document.", StringComparison.Ordinal) && !Exclusive(row) ? Refused(given) : null;
                // A document's own file is no question of a yes (services.rs, own).
                bool mine = row == "file.document.save_as" && Docs.TryGetValue(given.GetProperty("document").GetString()!, out K2P3Doc? saving) && saving.File == given.GetProperty("destination").GetString();
                Answers(new { name = "refused", error = new { code = refusal.Code, detail = refusal.Message } }, of, asks && !mine && refusal.Code == ServiceAnswers.Confirm);
                receipts.Add(Whole(session.Did(row, null, outcome: "refused", args: given, code: refusal.Code, message: refusal.Message), command, of, row: row));
                Then(call); return (true, 0, null);
            }
            bool runs = Exclusive(row) || row == "recording.play"; Answers(runs ? new { name = "running", job = job + 1 } : (object)new { name = "completed" }, told);
            if (!runs) { receipts.Add(Whole(session.Did(row, null, args: given), command, told, row: row)); Then(call); return (true, 0, null); }
            ulong id = ++job; live[id] = new Job { Row = row, Args = given, Command = command, Asks = asks };
            Action? meanwhile = Admitted; Admitted = null; meanwhile?.Invoke();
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
        // P7: the box (shelves.rs). Strange: a kind of a later version. Seen: what the last look found there, by the file.
        public readonly SortedDictionary<string, (string Shelf, bool Pinned)> Box = new(StringComparer.Ordinal); public readonly Dictionary<string, string> Strange = new(); public readonly Dictionary<string, bool> Seen = new(); public bool Looks; public int Looked;
        public readonly Dictionary<string, object[]> Pictured = new();
        private object Boxed(string file, (string Shelf, bool Pinned) at) => new { file, kind = Strange.GetValueOrDefault(file) ?? Kind(file), shelf = at.Shelf, pinned = at.Pinned, document = Docs.FirstOrDefault(one => one.Value.File == file).Key, there = Seen.TryGetValue(file, out bool there) ? (bool?)there : null, pictures = Pictured.GetValueOrDefault(file) };
        public (bool, string, string) LookAtBox() => Give("box", "documents", () => { Looked++; Looks = true; return new { version = 1, looking = true }; });
        private void SetBox(JsonElement args)
        {
            string named = args.GetProperty("document").GetString()!, file = Box.ContainsKey(named) ? named : (Docs.FirstOrDefault(one => one.Value.File == named).Value ?? Docs.GetValueOrDefault(named) ?? throw K2P3Refusal.Form($"`{named}` is neither open nor in the box")).File ?? throw K2P3Refusal.Form("Save it first. A document without a file has no place in the box.");
            var now = Box.TryGetValue(file, out var had) ? had : (Shelf: "notes", Pinned: false); if (args.TryGetProperty("shelf", out JsonElement shelf)) { if (shelf.GetString() == "") { Box.Remove(file); return; } now.Shelf = shelf.GetString()!; }
            if (args.TryGetProperty("pinned", out JsonElement pinned)) now.Pinned = pinned.GetBoolean(); Box[file] = now;
        }
        private static string? Kind(string file) => file.EndsWith(".c600log", StringComparison.Ordinal) ? "log" : file.EndsWith(".6cs", StringComparison.Ordinal) ? "script" : file.EndsWith(".6nb", StringComparison.Ordinal) ? "notebook" : null;
        // The document whose file lies there, the session's own log among them, and a write that would go over it.
        // Gives a document its file again: its text stays, and it is saved where the file has it or what the document read or saved last.
        private void Attach(K2P3Doc doc, string file)
        {
            string? found = Disk.Raw.TryGetValue(Place(file), out byte[]? there) ? Document.Hash(there) : null;
            (doc.File, doc.Link, doc.Note) = (file, null, found == null ? "file" : found == doc.Hash || found == doc.Saved ? null : "changed"); if (doc.Note == null) doc.Saved = found;
        }
        private string? Holder(string at) => sessionFile != null && Place(sessionFile) == at ? "session" : Docs.FirstOrDefault(one => one.Value.File is { } file && Place(file) == at).Key;
        private void Free(string? document, string file) { if (Holder(Place(file)) is { } holder && holder != document) throw K2P3Refusal.Form($"`{file}` is the file of another open document"); }
        // A file that is there and not the document's own stays, where the solver is asked first (documents.rs, unused).
        private void Unused(string? own, string file, bool asks)
        {
            if (asks && Disk.ContainsKey(Place(file)) && (own == null || Place(own) != Place(file))) throw new K2P3Refusal(ServiceAnswers.Confirm, $"`{file}` is there already, and nobody said that it is to be replaced");
        }
        private K2P3Doc Held(string id) => Docs.TryGetValue(id, out K2P3Doc? doc) ? doc : throw K2P3Refusal.Form($"no open document `{id}`");
        private void Insert(string id, string kind, string? file, byte[] bytes, string? saved) { long number = ++numbers; Docs[id] = new K2P3Doc { Kind = kind, File = file, Bytes = bytes, Saved = saved, Number = number, Edit = number }; }

        // What every answer says of a document (DocumentStore::told): of the live session its file alone, and null for what is
        // not known. Made: whether the row made it, which only a row's own answer says.
        private Dictionary<string, object?> Told(string? id, string? file = null, bool? made = null)
        {
            bool own = id == "session"; K2P3Doc? doc = id != null && !own ? Docs.GetValueOrDefault(id) : null;
            var told = new Dictionary<string, object?>
            {
                ["document"] = id, ["number"] = doc?.Number, ["kind"] = own ? "log" : (id == null ? null : Strange.GetValueOrDefault(id)) ?? doc?.Kind ?? (file == null ? null : Kind(file)), ["file"] = file ?? (own ? sessionFile ?? "session.c600log" : doc?.File),
                ["dirty"] = doc?.Dirty, ["sha256"] = doc?.Hash, ["edit"] = doc?.Edit, ["readable"] = doc?.Readable,
            };
            if (made is { } new_) told["made"] = new_;
            return told;
        }
        // What the list and a document's own reading say more: where its file is, where that is not as it was (DocumentStore::listed).
        private Dictionary<string, object?> Listed(string id)
        {
            Dictionary<string, object?> told = Told(id); K2P3Doc doc = Docs[id]; if (doc.Link != null) told["detached"] = Path.GetFileName(doc.Link);
            if (doc.Note != null) told["place"] = new { state = doc.Note, path = doc.Link };
            if (doc.File != null && Box.TryGetValue(doc.File, out var place)) (told["shelf"], told["pinned"]) = (place.Shelf, place.Pinned); return told;
        }
        private object Refused(JsonElement args)
        {
            string? Arg(string name) => args.TryGetProperty(name, out JsonElement given) ? given.GetString() : null;
            return Told(Arg("document"), Arg("file") ?? Arg("destination"), false);
        }

        // What the live session's log has when it is written: the documents and their bytes at that moment.
        private string Snapshot() => "the session" + string.Concat(Docs.Select(one => $"\n{one.Key}{(one.Value.Dirty ? "*" : "")} {one.Value.Text}"));

        // With Jumble on the session converts to no log: its save and its exit keep the open texts with the solve and name no file, and
        // one that cannot keep them is refused (documents.rs, save_session and exit).
        private Dictionary<string, object?> Keeps()
        {
            if (Docs.Values.Any(doc => doc.Dirty) && Unwritable.TryGetValue("saves", out string? why)) throw new K2P3Refusal("KN5:resource_limit.disk_full", why);
            Remembers(); Dictionary<string, object?> told = Told("session", made: false); (told["file"], told["sha256"], told["dirty"]) = (null, null, null); if (NoLog != null) told["no_log"] = NoLog; return told;
        }
        private void Remembers()
        {
            Logged = Docs.Values.Where(doc => doc.Dirty).Select(doc => doc.Text).ToArray();
            Exited = Docs.Where(one => one.Value.Dirty).Select(one => (one.Key, one.Value.Kind, one.Value.Bytes)).ToArray();
        }

        // The live session's log, in the file that the solver chose or in the session's own files.
        private object Write(string? file)
        {
            if (Jumble && file == null) return Keeps();
            if (file != null) Disk[Place(file)] = Snapshot(); else Own = Snapshot();
            sessionSaved = K2P3Hash(Snapshot()); return Log(file ?? "session.c600log", false);
        }
        private object Log(string file, bool dirty) { Dictionary<string, object?> told = Told("session", file, false); (told["sha256"], told["dirty"]) = (K2P3Hash(Snapshot()), dirty); return told; }

        // What a row does at once, and the document it was about. A job does nothing yet, but an export has its file from here on.
        private object? Do(string row, JsonElement args, bool asks = false)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!; Dictionary<string, object?> told;
            switch (row)
            {
                case "file.document.new":
                    string made; do made = "untitled-" + ++untitled; while (Docs.ContainsKey(made));
                    Insert(made, Arg("kind"), null, Encoding.UTF8.GetBytes(Arg("kind") == "log" ? "a good log" : ""), null); active = made; told = Told(made, made: true); told["untitled"] = true; return told;
                case "file.document.open":
                    string file = Arg("file"), kind = Kind(file) ?? throw K2P3Refusal.Form($"`{file}` is not a log or a script"); Did.Add("opened " + Path.GetFileName(file));
                    // One file is one document: the open one is the answer.
                    if (Holder(Place(file)) is { } open) { active = open; return open == "session" ? Log(sessionFile!, sessionSaved != K2P3Hash(Snapshot())) : Told(open, made: false); }
                    if (Docs.FirstOrDefault(one => one.Value.Link is { } link && Same(link, Place(file))) is { Key: { } detached } one) { Attach(one.Value, file); active = detached; return Told(detached, made: false); }
                    byte[] bytes = Bytes(file); string id = starts?.Invoke(session.Name).FirstOrDefault(one => one.File == file).Id ?? file;
                    for (int n = 2; Docs.ContainsKey(id); n++) id = file + "-" + n;
                    Insert(id, kind, file, bytes, Document.Hash(bytes)); active = id; return Told(id, made: true);
                case "file.document.save" when Arg("document") == "session": return Write(sessionFile);
                case "file.document.save": return Save(Arg("document"), Held(Arg("document")).File ?? throw K2P3Refusal.Form("an untitled document is saved with `save_as`"));
                case "file.document.save_as":
                    bool own = Arg("document") == "session"; string to = Arg("destination");
                    if (Kind(to) != (own ? "log" : Held(Arg("document")).Kind)) throw K2P3Refusal.Form(own ? "the live session is saved as a `.c600log`" : "the destination names another kind of document");
                    if (!own && Held(Arg("document")) is { Link: { } was } back && Same(was, Place(to))) Attach(back, to);
                    Free(Arg("document"), to); Unused(own ? sessionFile : Held(Arg("document")).File, to, asks);
                    if (!own) return Save(Arg("document"), to, Held(Arg("document")).File == to);
                    Place(to); return Write(sessionFile = to);
                case "file.log.export": Free(null, Arg("destination")); Unused(null, Arg("destination"), asks); break;
                case "file.document.close" when Arg("document") == "session": throw K2P3Refusal.Form("the live session does not close");
                case "file.document.close":
                    K2P3Doc closing = Held(Arg("document")); bool discards = args.TryGetProperty("discard", out JsonElement discard) && discard.GetBoolean();
                    if (closing.Dirty && !discards) throw new K2P3Refusal("KN5:input.confirmation_required", "a document with unsaved changes closes only with `discard`");
                    Dictionary<string, object?> went = Told(Arg("document"), made: false); went["discarded"] = closing.Dirty && discards;
                    Docs.Remove(Arg("document")); Did.Add("closed " + Path.GetFileName(closing.File)); return went;
                case "session.resume":
                    // A solve with unsaved documents does not end (lifecycle.rs).
                    if (Docs.Values.Any(doc => doc.Dirty)) throw new K2P3Refusal("KN5:input.confirmation_required", "documents are unsaved");
                    Opens(Arg("session")); break;
                case "recording.start": if (capture != null) throw new K2P3Refusal("EV4:input.recording_state", $"`{capture}` is being recorded"); capture = Arg("name"); break;
                case "recording.stop": if (capture != Arg("recording")) throw new K2P3Refusal("EV4:input.recording_state", $"no recording named `{Arg("recording")}` is being recorded"); Recordings[capture!] = 5; capture = null; break;
                case "recording.play" or "recording.convert":
                    if (!Recordings.TryGetValue(Arg("recording"), out int steps)) throw new K2P3Refusal("KN2:input.named_object_invalid", $"no recording named `{Arg("recording")}`");
                    if (args.TryGetProperty("from", out JsonElement from) && from.GetInt64() >= steps) throw new K2P3Refusal("EV4:input.recording_state", "`from` must name a step of the recording (0 <= from < steps)");
                    if (row == "recording.play" && Unplayable.TryGetValue(Arg("recording"), out string? unplayable)) throw new K2P3Refusal("EV4:input.recording_state", unplayable);
                    break;
                case "file.box.set": SetBox(args); break;
                case "view.close": Further.Remove(Arg("view")); break;
                case "app.exit": return Exits();
            }
            return null;
        }

        // An exit writes the session's own log and the one that the solver chose, with every unsaved document. While nothing is
        // unsaved one of the two is enough. With Jumble on there is none.
        private object Exits()
        {
            int unsaved = Docs.Values.Count(doc => doc.Dirty); const string own = "session.c600log"; Dictionary<string, object?> told;
            if (Jumble) { told = Keeps(); (told["documents"], told["unwritten"]) = (Docs.Count, null); return told; }
            string[] logs = sessionFile == null ? new[] { own } : new[] { own, sessionFile }, failed = logs.Where(Unwritable.ContainsKey).ToArray();
            foreach (string log in logs.Except(failed)) Write(log == own ? null : log);
            if (failed.Length == logs.Length || failed.Length > 0 && unsaved > 0) throw new K2P3Refusal("KN5:resource_limit.disk_full", Unwritable[failed[^1]]);
            Remembers();
            told = (Dictionary<string, object?>)Log(logs.Except(failed).Last(), false);
            (told["documents"], told["unwritten"]) = (Docs.Count, failed.Length == 0 ? null : new { code = "KN5:resource_limit.disk_full", file = failed[0], message = Unwritable[failed[0]] });
            return told;
        }

        // What a job answers, at the bytes that are there when its worker reads.
        private object Answered(string row, JsonElement args, bool asks)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!;
            switch (row)
            {
                case "file.document.compile":
                    K2P3Doc doc = Held(Arg("document")); bool passed = doc.Text.Contains("good", StringComparison.Ordinal);
                    object[] problems = passed ? Array.Empty<object>() : doc.Kind == "log" ? new object[] { new { code = "LG:final_hash", gate = "final_hash", at = "/hash", message = "the final hash does not match" } } : Array.Empty<object>();
                    return new { document = Arg("document"), kind = doc.Kind, sha256 = doc.Hash, edit = doc.Edit, passed, bound = passed && doc.Kind == "log", state = passed && doc.Kind == "log" ? "st" : null, problems };
                case "file.log.check": byte[] read = Bytes(Arg("file")); return new { file = Arg("file"), sha256 = Document.Hash(read), format = "c600log", passed = true, state = "st", problems = Array.Empty<object>() };
                case "file.log.export": Unused(null, Arg("destination"), asks); Disk[Place(Arg("destination"))] = Snapshot(); return new { format = Arg("format"), file = Arg("destination"), sha256 = K2P3Hash(Snapshot()) };
                default: return new { };
            }
        }

        // The files that another program holds: they are there and do not read.
        public readonly HashSet<string> Locked = new();
        // Reads a document's own file, and says in the document how it stands to it (links.rs, present).
        private (string Digest, string? Text)? Present(K2P3Doc doc)
        {
            if (doc.File == null) return null;
            if (Locked.Contains(Place(doc.File))) throw K2P3Refusal.Form($"`{doc.File}` does not read: access denied");
            Attach(doc, doc.File); if (!Disk.Raw.TryGetValue(Place(doc.File), out byte[]? there)) return null;
            try { return (Document.Hash(there), K2P3Doc.Strict.GetString(there)); } catch (DecoderFallbackException) { return (Document.Hash(there), null); }
        }
        private Dictionary<string, object?> Whole(string id) { K2P3Doc doc = Held(id); Dictionary<string, object?> told = Listed(id); (told["version"], told["opening"], told["contents"]) = (1, Opening, doc.Readable ? doc.Text : null); return told; }
        public (bool, string, string) DocumentFile(string document) => Give("file " + document, "documents", () =>
        {
            var found = Present(Held(document)); Dictionary<string, object?> told = Whole(document); told["disk"] = found is { } there ? new { contents = there.Text, sha256 = there.Digest } : null; return told;
        });
        // One of the two texts, for the document and the file that the window showed; no file is written (links.rs, choose).
        public (bool, string, string) Choose(string expect, string digest, string version)
        {
            string id = JsonDocument.Parse(expect).RootElement.GetProperty("document").GetProperty("document").GetString()!;
            return Give("choose " + version + " " + id, "documents", () =>
            {
                if (Stale(expect, null) is { } stale) return JsonNode.Parse(stale);
                K2P3Doc doc = Held(id); var found = Present(doc);
                if (doc.Note != "changed" || found is not { } there || there.Digest != digest) return new { code = "KN5:stale.revision_changed", opening = Opening, current = new { document = id } };
                if (there.Text == null) throw K2P3Refusal.Form("the file is no text that could be shown");
                if (version == "file") Writes(id, there.Text); else Equal(version, "text", "the version chosen");
                (doc.Saved, doc.Note) = (there.Digest, null); return Whole(id);
            });
        }
        private object Save(string id, string file, bool looks = true)
        {
            K2P3Doc doc = Held(id);
            // Bytes that are neither its text nor what it read or saved last are another's (links.rs, changed).
            if (looks && Disk.Raw.TryGetValue(Place(file), out byte[]? there) && Document.Hash(there) is { } found && found != doc.Hash && found != doc.Saved)
            {
                doc.Note = "changed"; throw new K2P3Refusal(ServiceAnswers.Confirm, $"`{file}` changed on disk since this document read or saved it");
            }
            Disk.Raw[Place(file)] = doc.Bytes; (doc.File, doc.Saved, doc.Link, doc.Note) = (file, doc.Hash, null, null); Did.Add("saved " + Path.GetFileName(file)); return Told(id, made: false);
        }

        // An export of services.rs: without a session, or without the service, it gives the reason after its code.
        private (bool, string, string) Give(string call, string? service, Func<object?> answer, bool drains = true)
        {
            if (drains) Drain();
            Calls.Add(call);
            if (!Open) return (false, "", "no session is open");
            if (service != null && Absent.TryGetValue(service, out string? why)) return (false, "", "KN5:resource_limit.engine_lost: " + why);
            if (Failing(call) is { } lost) return (false, "", "KN5:resource_limit.engine_lost: " + lost);
            try { string said = Made(call, answer())?.ToJsonString() ?? "null"; Then(call); return (true, Crashes() ? "{" : said, ""); } catch (K2P3Refusal refusal) { return (false, "", refusal.Code + ": " + refusal.Message); }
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
            return new { version = 1, folder = Granted(folder) };
        });
        private string Granted(string folder)
        {
            if (Folders.FirstOrDefault(one => Same(one.Value, folder)).Key is { } known) return known;
            // The disk's own spelling of the path.
            string full = Disk.Raw.Keys.Select(file => Path.GetDirectoryName(file)!).FirstOrDefault(one => Same(one, folder)) ?? Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder)), own = Path.GetFileName(full), name = own;
            for (int n = 2; Folders.ContainsKey(name); n++) name = own + "-" + n;
            Folders[name] = full; return name;
        }
        public (bool, string, string) Documents() => Give("documents", "documents", () => new
        {
            version = 1, opening = Opening, session = session.Name, epoch = 1, moved = false, folders = Folders.Keys.Order(StringComparer.Ordinal), session_file = sessionFile ?? "session.c600log", active = active == "session" || active != null && Docs.ContainsKey(active) ? active : null,
            documents = Docs.Keys.Select(Listed).ToArray(), box = Box.Select(one => (object)Boxed(one.Key, one.Value)).ToArray(), looking = Looks, drafts = new { back, kept = Array.Empty<string>(), unread = (object?)null }, keeping = stuck == null ? null : new { code = "KN4:resource_limit.disk_full", message = "KN4:resource_limit.disk_full: " + stuck },
            recordings = Absent.ContainsKey("recording") ? null : Recordings.Select(one => new { name = one.Key, steps = one.Value, playable = !Unplayable.ContainsKey(one.Key), why = Unplayable.TryGetValue(one.Key, out string? why) ? new { code = "EV4:input.recording_state", message = why } : null }).ToArray(),
        });
        (bool, string, string) IServiceHost.Document(string document) => Give("document " + document, "documents", () =>
        Whole(document));
        // The host writes the unsaved texts by itself (keeper.rs): why it cannot now, and a number that grows when it has that to tell.
        // AskedFor: the texts that the session had each time the window asked for it at once.
        private string? stuck;
        private ulong news;
        public readonly List<string> AskedFor = new();
        public void Sticks(string? why) => (stuck, news) = (why, news + 1);
        ulong IServiceHost.KeepTexts(bool now) { if (now) AskedFor.Add(Texts); return news; }
        // An edit answers no key: with one on its way it does nothing.
        public (bool, string, string) Edit(string expect, string contents)
        {
            string id = JsonDocument.Parse(expect).RootElement.GetProperty("document").GetProperty("document").GetString()!;
            return Give("edit " + id, "documents", () =>
            {
                if (Posted.Count > 0 || Act != null) return new { code = "KN7:busy.lane_full", opening = Opening };
                if (Refused()) throw K2P3Refusal.Form("refused once");
                if (NoEdit is { } why) throw K2P3Refusal.Form(why);
                if (Stale(expect, null) is { } stale) return JsonNode.Parse(stale);
                Writes(id, contents); Dictionary<string, object?> told = Told(id); (told["version"], told["opening"]) = (1, Opening); return told;
            }, false);
        }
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
                version = 1, owner = "session", job = kept.Job, command, request, row = kept.Row, type = "document", digest, state_digest = "s", opening = kept.Opening, stale = false, dropped = kept.Value == null, value = kept.Value,
            });
        }
        public SentCall Send(string row, string args, UserEvent? asked, string expect) => Gate.Send(row, args, asked, expect);

        // K2 P4-30: the window's file dialog. It stands until the test answers it, and the window goes on meanwhile. Dialogs: how many opened.
        private Action<IReadOnlyList<string>, int>? answer;
        public FileChoice Files { get; }
        public FileQuestion? Dialog { get; private set; }
        public string? DialogFolder { get; private set; }
        public int Dialogs { get; private set; }
        // The solver closes the window (ServicesAdapter.Leaves): whether it goes at once, and how often it went on by itself later.
        // Closes: how often the dialog was asked to close. DialogUp: whether its window is there to be asked. Tick: a tenth of a second.
        public int Closes { get; private set; }
        public int Went { get; private set; }
        public bool DialogUp = true;
        private readonly Queue<Action> later = new();
        public bool Shuts() => Files.Leaves(() => Went++, () => { if (DialogUp) Closes++; return DialogUp; }, later.Enqueue);
        public void Tick(int times = 1) { for (; times > 0; times--) for (int due = later.Count; due > 0; due--) later.Dequeue()(); }
        // A row as the solver runs it in the window (ServicesAdapter.Execute). Why nothing happened, or null.
        public string? Picks(string row, string? argument = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            if (Services.Choose(row, argument, K2P3Registry.Value.Commands[row].Label) is var (question, chosen)) return Files.Ask(question, paths => chosen(paths[0]));
            Services.Run(row, argument, K2P3Press); return null;
        }
        public void Picked(string? path, int kind = 0) { Dialog = null; answer!(path == null ? Array.Empty<string>() : new[] { path }, kind); }

        // A row as the palette runs it: its reason first.
        public string? Run(string row, string? argument, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        // The solver closes the window, and decides on the last question: what stands in the window then, or nothing where it goes.
        public Parting? Question { get; private set; }
        public string Leaves(params Loss[] others) => Asks(null, others);
        public string Decides(params Loss[] others) => Asks(Question, others);
        private string Asks(Parting? decided, Loss[] others)
        {
            Question = Services.Leave(UserEvent.Click("window close"), others, decided); if (Question.Goes) Question = null;
            return Question == null ? "" : string.Join(" | ", Question.Words.Concat(Question.Losses.Select(loss => (loss.Saved ? "saved: " : "") + loss.Words + (loss.SaveAs != null ? " [save as " + loss.SaveAs + "]" : "") + (loss.Copies ? " [copy]" : ""))));
        }
        // The file that the window asks about, and the solver's yes. A question about leaving comes over it, and any other answer is no.
        public Replacing? Asked { get; private set; }
        public string? Asks() { if (Question != null) No(); return (Asked = Question != null ? null : Asked ?? Services.TakeQuestion())?.File; }
        public void Yes() { Replacing file = Asked!; No(); Services.Replace(file, K2P3Press); }
        public void No() { if (Asked is { } file) Services.Left(file); Asked = null; }
        public int Count(string call) => Calls.Count(one => one == call);
        public int Rows(string row) => Sent.Count(one => one.StartsWith(row + " ", StringComparison.Ordinal));
        public string Texts => string.Join("|", Docs.Values.Select(doc => doc.Text));
        public string Tabs => string.Join(", ", Set.Documents.Select(document => document.Name + (document.Dirty ? "*" : "")));
        public string Unsaved => string.Join(", ", Set.Documents.Where(document => document.Dirty).Select(document => document.Name));
        public Document Doc(string id) => Set.Documents.Single(document => document.Id == id);
        public void Show(string id) => Equal(Services.Select(id), null, "the tab " + id);
        public string File(string name, string text, string? folder = null) { string path = Path.Combine(folder ?? K2P3Folder, name); Disk[path] = text; return path; }
        public string Opened(string name, string text) { string path = File(name, text); Equal(Run("file.document.open", path), null, "the opening of " + name); return path; }
        // Everything of the host that a later step can meet.
        public string Picture => $"{Opening}{Name}{numbers}[{string.Join(' ', Docs.Select(one => $"{one.Key}:{one.Value.Number}.{one.Value.Edit}.{one.Value.Text}.{one.Value.File}.{one.Value.Dirty}"))}][{string.Join(' ', Disk.Raw.OrderBy(one => one.Key, StringComparer.Ordinal).Select(one => Path.GetFileName(one.Key) + "=" + Encoding.UTF8.GetString(one.Value)))}]"
            + $"[{string.Join(' ', Logged)}][{string.Join(' ', Posted.Select(one => one.Name))}]{Crash}{Once}{receipts.Count}{active}";
    }

    // The editor's code field as EditorPanel has it: it has one form of line end and a history of its own, and it tells of a change in
    // the same event or, as the engine's own does, at the end of the step.
    private sealed class K2P3Box
    {
        private readonly K2P3Host host;
        public string Text { get; private set; } = "";
        // What the field was last given, and how often that was of another script.
        public ScriptView? View { get; private set; }
        public int Others { get; private set; }
        // What the ways back and forward in the field lead to, each with the script that the field showed then (Others).
        private readonly Stack<(string Text, int Of)> back = new(), ahead = new();
        public bool Editable => View?.Unavailable == null;
        public K2P3Box(K2P3Host host)
        {
            this.host = host;
            host.Services.Field.Code = new CodeText(() => Text, Show, "");
        }
        // As EditorPanel.Show: a text that is set is a step of the history too, and the view says whether the history ends.
        private void Show(ScriptView view)
        {
            var (sets, anew) = view.Over(Text); unchecked_ |= anew; if (view.Other) Found = null;
            if (sets) { back.Push((Text, Others)); ahead.Clear(); Text = view.Text.Replace("\r\n", "\n").Replace('\r', '\n'); }
            View = view; if (view.Other) Others++; if (anew) { back.Clear(); ahead.Clear(); }
        }
        // The check that EditorPanel.Sync makes in the next step, of a text that takes a change: the text that it was made of.
        private bool unchecked_ = true;
        public string? Found { get; private set; }
        public void Step() { if (unchecked_ && Editable) (unchecked_, Found) = (false, Text); }
        private void Set(string text, bool told) { Text = text; unchecked_ = true; if (told) host.Services.Field.Typed(); }
        public void Type(string text, bool told = true) { if (!Editable) return; back.Push((Text, Others)); ahead.Clear(); Set(text, told); }
        // One step back in the history or, where there is none, one forward: null where nothing is left or the field takes no change,
        // else whether the text is one of the script that the field shows.
        public bool? Back(bool told = true)
        {
            var (from, to) = back.Count > 0 ? (back, ahead) : (ahead, back); if (!Editable || from.Count == 0) return null;
            var (text, of) = from.Pop(); to.Push((Text, Others)); Set(text, told); return of == Others;
        }
        public string History => $"{string.Join(',', back.Select(one => one.Text + (one.Of == Others)))}/{string.Join(',', ahead.Select(one => one.Text + (one.Of == Others)))}";
    }
}
