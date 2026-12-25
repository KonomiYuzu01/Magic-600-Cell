using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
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
        ("K2P3ARecordingsNameIsNotAStep", K2P3ARecordingsNameIsNotAStep),
        ("K2P3AResultNamesItsDocument", K2P3AResultNamesItsDocument),
        ("K2P3TheHostIsCalledInOnePlace", K2P3TheHostIsCalledInOnePlace),
        ("K2P3NoSampleOutsideSampleMode", K2P3NoSampleOutsideSampleMode),
    };

    private static readonly UserEvent K2P3Press = UserEvent.Click("palette");
    private static readonly string K2P3Folder = Path.Combine(Path.GetTempPath(), "k2p3", "solves"), K2P3Other = Path.Combine(Path.GetTempPath(), "k2p3", "other", "solves");
    private static string K2P3Hash(string text) => Document.Hash(Encoding.UTF8.GetBytes(text));

    private sealed record K2P3Doc(string Kind, string? File, string Text, string? Saved);

    // A refusal of the layer: a receipt has the code and the words apart, the last error has them in one.
    private sealed class K2P3Refusal : Exception
    {
        public string Code { get; }
        public K2P3Refusal(string code, string words) : base(words) => Code = code;
        public static K2P3Refusal Form(string words) => new("KN5:input.argument_form", words);
    }

    // The host as services.rs, documents.rs and playback.rs have it: a store that belongs to the open session, folders by
    // name, and jobs that end when the test says so. A row's arguments are checked against the command table.
    private sealed class K2P3Host : ISessionHost, IServiceHost
    {
        private sealed class Job { public string Row = ""; public JsonElement Args; public bool Ran; public object? Value; public K2P3Refusal? Error; }
        private static readonly Dictionary<string, string[]> Table = Rows();
        private K2P1Session session = new();
        private readonly List<string> receipts = new();
        private readonly Dictionary<ulong, Job> live = new();
        // Every result since the start, oldest first: the host keeps those of an earlier session, whose jobs had the same numbers.
        private readonly List<(ulong Job, string Row, object Value)> done = new();
        private ulong job;
        private int untitled;
        private string? sessionFile, capture;
        public readonly SortedDictionary<string, K2P3Doc> Docs = new(StringComparer.Ordinal);
        public readonly Dictionary<string, string> Disk = new(), Folders = new(), Versions = new(), Absent = new();
        // The recordings by their steps, and the folders that do not open now.
        public readonly Dictionary<string, int> Recordings = new();
        public readonly HashSet<string> Gone = new();
        public readonly List<string> Sent = new(), Calls = new(), Said = new(), Further = new();
        // Why the layer refuses each row, and why the store refuses each edit.
        public string? Refuses, NoEdit;
        public bool Quick;
        public SessionFeed Feed { get; } = new(LabRegistry(), () => "10:00");
        public SessionGate Gate { get; }
        public SessionServices Services { get; }
        public DocumentSet Set => Services.Set;

        public K2P3Host(bool open = true)
        {
            Gate = new SessionGate(LabRegistry(), Feed, this);
            Feed.Said += (text, _) => Said.Add(text);
            if (open) receipts.Add(session.Open());
            Open = open;
            Read();
            Services = new SessionServices(SessionServices.Documents(), Feed, this);
            Services.Said += (refused, words) => Said.Add(refused == null ? words : "refused: " + words);
            Services.Settle();
        }

        private static Dictionary<string, string[]> Rows()
        {
            using JsonDocument table = JsonDocument.Parse(Repo("docs/progress/1.0/command-table.json"));
            return table.RootElement.GetProperty("commands").EnumerateArray().Where(row => row.TryGetProperty("arguments", out JsonElement given) && given.ValueKind == JsonValueKind.Object)
                .ToDictionary(row => row.GetProperty("id").GetString()!, row => row.GetProperty("arguments").EnumerateObject().Select(field => field.Name + (field.Value.GetString()!.EndsWith('?') ? "?" : "")).ToArray());
        }

        public bool Open { get; private set; }
        public void SettleKeys() { }
        public string? Recover() => null;
        public (bool, bool, string?) Cancel(SessionJob stopped) { End(stopped.Job, "cancelled"); return (true, true, null); }
        public void Read()
        {
            foreach (string receipt in receipts.ToArray()) { receipts.Remove(receipt); Feed.Take(receipt); }
            Feed.Jobs.Take(List());
        }
        private string List() => K2P1Jobs(live.Select(one => K2P1Job("session", (int)one.Key, one.Value.Row)).ToArray(), done.Select((one, at) =>
            (object)new { owner = "session", job = one.Job, command = "result " + at, request = "r", row = one.Row, type = "document", digest = "d", state_digest = "s", stale = false, dropped = false }).ToArray());
        public (bool, string, string) Jobs() { Calls.Add("jobs"); return (true, List(), ""); }

        // Another session, or the same one opened again: nothing of the store is the earlier one's, and the numbers of its jobs
        // start again.
        public void Switch(string name)
        {
            session = session.Next(name); receipts.Add(session.Open());
            Docs.Clear(); Folders.Clear(); Versions.Clear(); Further.Clear(); Recordings.Clear(); live.Clear(); (job, untitled, sessionFile, capture) = (0, 0, null, null);
            Read(); Services.Settle();
        }

        // A job's thread reads what it needs when it runs, and the layer takes its answer later.
        public void Runs(ulong id)
        {
            Job one = live[id]; if (one.Ran) return;
            one.Ran = true;
            try { one.Value = Answer(one.Row, one.Args); } catch (K2P3Refusal refusal) { one.Error = refusal; }
        }
        public void Finish(ulong id) { End(id, "committed"); Read(); Services.Settle(); }

        // A job's own receipt has the source "job", also when it ended before the call returned (turns.rs, Open::step). A
        // stopped job publishes nothing.
        private void End(ulong id, string outcome)
        {
            if (outcome == "committed") Runs(id);
            live.Remove(id, out Job? ended);
            if (outcome == "committed" && ended!.Error == null) done.Add((id, ended.Row, ended.Value!));
            receipts.Add(session.Did(ended!.Row, null, outcome: ended.Error == null ? outcome : "refused", source: "job", args: ended.Args, code: ended.Error?.Code, message: ended.Error?.Message, job: id));
        }

        // Rows that another part of the window sent, whose receipts come in one answer.
        public void Elsewhere(params (string Row, string Args)[] rows)
        {
            foreach (var (row, args) in rows) { JsonElement given = JsonDocument.Parse(args).RootElement; Do(row, given); receipts.Add(session.Did(row, null, args: given)); }
            Read(); Services.Settle();
        }

        private static bool Exclusive(string row) => row is "file.document.compile" or "file.log.check" or "file.log.export";

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args)
        {
            JsonElement given = JsonDocument.Parse(args).RootElement;
            Sent.Add(row + " " + args);
            string[] takes = Table[row];
            foreach (JsonProperty field in given.EnumerateObject()) Check(takes.Contains(field.Name) || takes.Contains(field.Name + "?"), $"{row} does not take {field.Name}");
            foreach (string needed in takes.Where(name => !name.EndsWith('?'))) Check(given.TryGetProperty(needed, out _), $"{row} needs {needed}");
            try
            {
                if (Refuses is { } why) throw new K2P3Refusal("KN7:busy.lane_full", why);
                if (Exclusive(row) && live.Values.Any(one => Exclusive(one.Row))) throw new K2P3Refusal("KN7:busy.lane_full", "the exclusive lane holds a job");
                Do(row, given);
            }
            catch (K2P3Refusal refusal)
            {
                receipts.Add(session.Did(row, null, outcome: "refused", args: given, code: refusal.Code, message: refusal.Message));
                return (true, 0, null);
            }
            if (!Exclusive(row) && row != "recording.play") { receipts.Add(session.Did(row, null, args: given)); return (true, 0, null); }
            live[++job] = new Job { Row = row, Args = given };
            if (Quick) End(job, "committed");
            return (true, job, null);
        }

        // Where a name leads (Folders::named, FsFiles::path): `folder/path`, spelled as the disk has it.
        private string Place(string file)
        {
            string[] parts = file.Split('/', 2);
            if (parts.Length < 2 || parts[1].Length == 0 || file.Contains('\\')) throw K2P3Refusal.Form($"`{file}` is not a file of an open folder");
            if (!Folders.TryGetValue(parts[0], out string? folder)) throw new K2P3Refusal("LG3:capability.not_granted", $"the folder of `{file}` is not open");
            if (parts[1].Split('/').Contains("..")) throw K2P3Refusal.Form($"`{parts[1]}` is not a relative file name");
            string at = Path.Combine(folder, Path.Combine(parts[1].Split('/')));
            if (Disk.Keys.FirstOrDefault(one => string.Equals(one, at, StringComparison.OrdinalIgnoreCase)) is { } real && real != at)
                throw K2P3Refusal.Form($"`{parts[1]}` is named `{Path.GetRelativePath(folder, real).Replace('\\', '/')}`");
            return at;
        }
        private string Bytes(string file) => Disk.TryGetValue(Place(file), out string? text) ? text : throw K2P3Refusal.Form($"`{file.Split('/', 2)[1]}` does not read: not found");
        private static string? Kind(string file) => file.EndsWith(".c600log", StringComparison.Ordinal) ? "log" : file.EndsWith(".6cs", StringComparison.Ordinal) ? "script" : null;
        // The document whose file lies there, the session's own log among them, and a write that would go over it.
        private string? Holder(string at) => sessionFile != null && Place(sessionFile) == at ? "session" : Docs.FirstOrDefault(one => one.Value.File is { } file && Place(file) == at).Key;
        private void Free(string? document, string file) { if (Holder(Place(file)) is { } holder && holder != document) throw K2P3Refusal.Form($"`{file}` is the file of another open document"); }
        private K2P3Doc Held(string id) => Docs.TryGetValue(id, out K2P3Doc? doc) ? doc : throw K2P3Refusal.Form($"no open document `{id}`");

        // What a row does at once. A job does nothing yet.
        private void Do(string row, JsonElement args)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!;
            switch (row)
            {
                case "file.document.new": Docs[$"untitled-{++untitled}"] = new K2P3Doc(Arg("kind"), null, Arg("kind") == "log" ? "a good log" : "", null); break;
                case "file.document.open":
                    string file = Arg("file"), kind = Kind(file) ?? throw K2P3Refusal.Form($"`{file}` is not a log or a script");
                    // One file is one document: the open one is the answer, which the receipt does not carry.
                    if (Holder(Place(file)) != null) break;
                    string text = Bytes(file), id = file;
                    for (int n = 2; Docs.ContainsKey(id); n++) id = file + "-" + n;
                    Docs[id] = new K2P3Doc(kind, file, text, K2P3Hash(text)); break;
                case "file.document.save" when Arg("document") == "session": if (sessionFile != null) Disk[Place(sessionFile)] = "the session"; break;
                case "file.document.save": Save(Arg("document"), Held(Arg("document")).File ?? throw K2P3Refusal.Form("an untitled document is saved with `save_as`")); break;
                case "file.document.save_as":
                    bool own = Arg("document") == "session"; string to = Arg("destination");
                    if (Kind(to) != (own ? "log" : Held(Arg("document")).Kind)) throw K2P3Refusal.Form(own ? "the live session is saved as a `.c600log`" : "the destination names another kind of document");
                    Free(Arg("document"), to);
                    if (own) { sessionFile = to; Disk[Place(to)] = "the session"; } else Save(Arg("document"), to);
                    break;
                case "file.document.close" when Arg("document") == "session": throw K2P3Refusal.Form("the live session does not close");
                case "file.document.close":
                    K2P3Doc closing = Held(Arg("document"));
                    if (closing.Saved != K2P3Hash(closing.Text) && !(args.TryGetProperty("discard", out JsonElement discard) && discard.GetBoolean()))
                        throw new K2P3Refusal("KN5:input.confirmation_required", "a document with unsaved changes closes only with `discard`");
                    Docs.Remove(Arg("document")); break;
                case "recording.start": if (capture != null) throw new K2P3Refusal("EV4:input.recording_state", $"`{capture}` is being recorded"); capture = Arg("name"); break;
                case "recording.stop": if (capture != Arg("recording")) throw new K2P3Refusal("EV4:input.recording_state", $"no recording named `{Arg("recording")}` is being recorded"); Recordings[capture!] = 5; capture = null; break;
                case "recording.play" or "recording.convert":
                    if (!Recordings.TryGetValue(Arg("recording"), out int steps)) throw new K2P3Refusal("KN2:input.named_object_invalid", $"no recording named `{Arg("recording")}`");
                    if (args.TryGetProperty("from", out JsonElement from) && from.GetInt32() >= steps) throw new K2P3Refusal("EV4:input.recording_state", "`from` must name a step of the recording (0 <= from < steps)");
                    break;
                case "view.close": Further.Remove(Arg("view")); break;
            }
        }

        // What a job answers.
        private object Answer(string row, JsonElement args)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!;
            switch (row)
            {
                case "file.document.compile":
                    K2P3Doc doc = Held(Arg("document")); bool passed = doc.Text.Contains("good", StringComparison.Ordinal);
                    object[] problems = passed ? Array.Empty<object>() : doc.Kind == "log" ? new object[] { new { code = "LG:final_hash", gate = "final_hash", at = "/hash", message = "the final hash does not match" } } : Array.Empty<object>();
                    return new { document = Arg("document"), kind = doc.Kind, sha256 = K2P3Hash(doc.Text), passed, bound = passed && doc.Kind == "log", state = passed && doc.Kind == "log" ? "st" : null, problems };
                case "file.log.check": string read = Bytes(Arg("file")); return new { file = Arg("file"), sha256 = K2P3Hash(read), format = "c600log", passed = true, state = "st", problems = Array.Empty<object>() };
                case "file.log.export": Free(null, Arg("destination")); Disk[Place(Arg("destination"))] = "the session"; return new { format = Arg("format"), file = Arg("destination"), sha256 = "0" };
                default: return new { };
            }
        }

        private void Save(string id, string file)
        {
            Disk[Place(file)] = Docs[id].Text; Docs[id] = Docs[id] with { File = file, Saved = K2P3Hash(Docs[id].Text) };
        }

        // An export of services.rs: without a session, or without the service, it gives the reason after its code.
        private (bool, string, string) Give(string call, string? service, Func<object?> answer)
        {
            Calls.Add(call);
            if (!Open) return (false, "", "no session is open");
            if (service != null && Absent.TryGetValue(service, out string? why)) return (false, "", "KN5:resource_limit.engine_lost: " + why);
            try { return (true, JsonSerializer.Serialize(answer()), ""); } catch (K2P3Refusal refusal) { return (false, "", refusal.Code + ": " + refusal.Message); }
        }

        private object One(string id, bool contents)
        {
            K2P3Doc doc = Held(id); string sha256 = K2P3Hash(doc.Text); bool dirty = doc.Saved != sha256;
            return contents ? new { version = 1, document = id, kind = doc.Kind, file = doc.File, sha256, dirty, contents = doc.Text } : new { document = id, kind = doc.Kind, file = doc.File, sha256, dirty };
        }

        (bool, string, string) IServiceHost.Services() => Give("services", null, () => new
        {
            version = 1, services = new[] { "documents", "modules", "provenance", "recording", "views" }.ToDictionary(name => name, name => Absent.TryGetValue(name, out string? why) ? (object)new { code = "KN5:resource_limit.engine_lost", message = why } : null),
        });
        // A folder keeps its name for the session; another one of that name gets a number (Folders::grant).
        public (bool, string, string) OpenFolder(string folder) => Give("folder " + folder, "documents", () =>
        {
            if (Gone.Contains(folder)) throw K2P3Refusal.Form("the folder does not open: not found");
            string own = Path.GetFileName(folder), name = Folders.FirstOrDefault(one => one.Value == folder).Key ?? own;
            for (int n = 2; Folders.TryGetValue(name, out string? held) && held != folder; n++) name = own + "-" + n;
            Folders[name] = folder; return new { version = 1, folder = name };
        });
        public (bool, string, string) Documents() => Give("documents", "documents", () => new { version = 1, folders = Folders.Keys.Order(StringComparer.Ordinal), session_file = sessionFile ?? "session.c600log", documents = Docs.Keys.Select(id => One(id, false)) });
        (bool, string, string) IServiceHost.Document(string document) => Give("document " + document, "documents", () => One(document, true));
        public (bool, string, string) Edit(string document, string contents) => Give("edit " + document, "documents", () =>
        {
            if (NoEdit is { } why) throw K2P3Refusal.Form(why);
            Docs[document] = Held(document) with { Text = contents }; return null;
        });
        public (bool, string, string) ActiveModule(string module, string digest) => Give("module " + module, null, () => { Versions[module] = digest; return null; });
        public (bool, string, string) Views() => Give("views", "views", () => new
        {
            version = 1, views = new[] { "main.global", "main.local" }.Select(name => (object)new { view = name, source = (string?)null, drawn = true, status = "current" })
                .Concat(Further.Select(name => new { view = name, source = (string?)"state", drawn = false, status = "current" })),
        });
        public (bool, string, string) Result(string command, string request, string digest)
        {
            var (number, row, value) = done[int.Parse(command.Split(' ')[1])];
            return Give("result " + number, null, () => new { version = 1, owner = "session", job = number, command, request, row, type = "document", digest, stale = false, dropped = false, value });
        }
        public SentCall Send(string row, string args, UserEvent? asked) => Gate.Send(row, args, asked);

        // A row as the palette runs it: its reason first.
        public string? Run(string row, string? argument, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        public string Tabs => string.Join(", ", Set.Documents.Select(document => document.Name + (document.Dirty ? "*" : "")));
        public string Unsaved => string.Join(", ", Services.Unsaved.Select(document => document.Name));
        public Document Doc(string id) => Set.Documents.Single(document => document.Id == id);
        public string File(string name, string text, string? folder = null) { string path = Path.Combine(folder ?? K2P3Folder, name); Disk[path] = text; return path; }
        public string Opened(string name, string text) { string path = File(name, text); Equal(Run("file.document.open", path), null, "the opening of " + name); return path; }
    }

    // The editor's code field as EditorPanel has it. A change raises TextChanged, and the next frame follows it; the field has
    // one form of line end.
    private sealed class K2P3Box
    {
        private readonly K2P3Host host; private readonly ScriptField field; private bool edited;
        public string Text { get; private set; }
        public K2P3Box(K2P3Host host, string typed = "starter") { this.host = host; Text = typed; field = new ScriptField(host.Services, new CodeText(() => Text, text => Text = text.Replace("\r\n", "\n"), "starter")); Frame(); }
        public void Type(string text) { Text = text; edited = true; }
        public string? Frame() { string? why = field.Follow(edited); edited = false; return why; }
        public string? HandOver() => host.Services.HandOver();
        public string? Typed(string text) { Type(text); return Frame(); }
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
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Services.Write("untitled-1", "good");
        Equal(host.Run("file.document.compile", null), null); Equal(host.Feed.Jobs.Live.Count, 1, "the job does not run on");
        host.Services.Settle(); Check(!host.Calls.Any(call => call.StartsWith("result", StringComparison.Ordinal)), "a job that runs is asked for its result");
        Equal(host.Set.Active.Lamp, CompileLamp.NotCompiled, "a lamp before the answer");
        host.Finish(1); Equal((host.Set.Active.Lamp, host.Said[^1]), (CompileLamp.Clean, "compiled clean"), "the answer");
        host.Services.Settle(); Equal(host.Calls.Count(call => call == "result 1"), 1, "an answer is taken twice");
        host.Services.Write("untitled-1", "poor"); host.Run("file.document.compile", null); host.Finish(2);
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
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Services.Write("untitled-1", "good");
        host.Run("file.document.compile", null); host.Runs(1); host.Services.Write("untitled-1", "good and more"); int said = host.Said.Count; host.Finish(1);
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
        Equal(host.Services.Write("solves/a.6cs", "two"), null); Equal((Unsaved(), host.Docs["solves/a.6cs"].Text), ("a.6cs", "two"), "changed text");
        Equal(host.Doc("solves/a.6cs").SavedDigest, K2P3Hash("one"), "what the file has"); Equal(host.Disk[path], "one", "a change was written to the file");
        Equal(host.Run("file.document.close", null), "unsaved changes · save or discard before closing");
        host.Run("file.document.new", "script"); Equal(Unsaved(), "a.6cs, Untitled script 1", "a document that is in no file");
        host.Run("file.document.save", "solves/a.6cs"); Equal(Unsaved(), "Untitled script 1", "after the save");
        host.Run("file.document.close", "discard"); Equal(Unsaved(), "");
        Equal(host.Services.Write("gone", "x"), "no open document `gone`", "text for a document that is not open");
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
        host.Run("recording.play", "corner:3"); Equal(host.Sent[^1], """recording.play {"recording":"corner","from":3}"""); host.Finish(1); host.Run("recording.play", "corner"); Equal(host.Sent[^1], """recording.play {"recording":"corner"}""");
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
        string? why = box.Frame(); Equal(host.Docs["solves/a.6cs"].Text, "new bytes", "the change went over a script that was opened again");
        Equal(host.Docs["untitled-1"].Text, "one, typed", "the change is lost"); Check(why?.Contains("Untitled script 1", StringComparison.Ordinal) == true, "the message does not name it: " + why);
        host.Set.Activate("solves/a.6cs"); box.Frame(); Equal(box.Text, "new bytes");
        // Another part of the window writes the text, and no receipt says so.
        box.Type("typed again"); host.Edit("solves/a.6cs", "another's"); why = box.Frame();
        Equal((host.Docs["solves/a.6cs"].Text, host.Docs["untitled-2"].Text), ("another's", "typed again"), "the change went over a newer text"); Check(why?.Contains("Untitled script 2", StringComparison.Ordinal) == true, "the message does not name it: " + why);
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
        host.Switch("s2"); host.Elsewhere(("file.document.new", """{"kind":"script"}""")); string? why = box.Frame();
        Equal(string.Join("|", host.Docs.Values.Select(doc => doc.Text)), "", "a change of the earlier session is in this one"); Check(why?.Contains("Untitled script 1", StringComparison.Ordinal) == true, "the message does not name it: " + why);
        Equal((box.Text, host.Unsaved), ("starter", "Untitled script 1, Untitled script 1"), "the change is lost"); box.Typed("theirs"); Equal(host.Docs["untitled-2"].Text, "theirs", "the field in the new session");
        host.Switch("s1"); why = box.Frame(); Equal(host.Docs["untitled-1"].Text, "mine, typed", "the change did not come back with its session"); Check(why?.Contains("Untitled script 1", StringComparison.Ordinal) == true, "the message does not name it: " + why);
        Equal(host.Docs.Count, 1); box.Frame(); Equal(host.Docs.Count, 1, "the change comes back twice");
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
        host.Run("file.document.new", "script"); host.Services.Write(host.Set.Active.Id, "other");
        foreach (string typed in new[] { path, "solves/b.6cs" })
        {
            Equal(host.Run("file.document.save_as", typed), null, "the shell compares paths"); Check(host.Said[^1].EndsWith("`solves/b.6cs` is the file of another open document", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        }
        Equal((host.Disk[path], host.Set.Active.Path), ("one", null), "a refused save wrote");
        // The session's own log is a document of its file too.
        host.Set.Activate("session"); host.Run("file.document.save_as", "solves/s.c600log"); host.Run("file.document.new", "log"); host.Run("file.document.open", Path.Combine(K2P3Folder, "s.c600log"));
        Equal(host.Set.Active.Id, "session", "the session's own log is opened beside it");
        // The folder above gives the file a second name. The host answers its document, and no call says which that is.
        int open = host.Docs.Count; host.Run("file.document.open", host.File("n.6cs", "two", Path.GetDirectoryName(K2P3Folder))); host.Run("file.document.open", "k2p3/solves/b.6cs");
        Equal((host.Docs.Count, host.Said[^1]), (open + 1, "refused: that path is already open"), "one file has two documents");
    }

    // P3-03: a document that the argument names and that is not open is refused by its name; only no name is the one shown.
    private static void K2P3AnUnknownDocumentIsRefusedByName()
    {
        var host = new K2P3Host(); string path = host.Opened("a.6cs", "one"); host.Services.Write("solves/a.6cs", "two"); int sent = host.Sent.Count; string tabs = host.Tabs;
        foreach (var (row, typed) in new[] { ("save", "gone.6cs"), ("save", "solves/gone.6cs"), ("compile", "untitled-9"), ("close", "untitled-9"), ("close", "untitled-9:true"), ("close", "untitled-9:discard"), ("save_as", "untitled-9:solves/x.6cs") })
        {
            string? why = host.Run("file.document." + row, typed); string id = typed.Split(':')[0];
            Equal((why, host.Sent.Count, host.Tabs, host.Disk[path]), ($"no open document `{id}`", sent, tabs, "one"), row + " " + typed);
        }
        host.Set.Activate("session"); Equal(host.Run("file.document.close", "solves/a.6cs"), "unsaved changes · save or discard before closing", "a document that the argument names");
        Equal(host.Run("file.document.save", "solves/a.6cs"), null); Equal(host.Disk[path], "two"); host.Run("file.document.save_as", "solves/a.6cs:solves/c.6cs"); Equal(host.Sent[^1], """file.document.save_as {"document":"solves/a.6cs","destination":"solves/c.6cs"}""");
        host.Set.Activate("solves/a.6cs"); host.Services.Write("solves/a.6cs", "three"); host.Run("file.document.close", "discard"); Equal(host.Tabs, "Session", "the document shown");
    }

    // P3-04: the field's text is unsaved until the session has it. What was refused stays, and is tried again when it changes
    // or a row asks for it.
    private static void K2P3TheFieldsTextIsUnsavedUntilTheSessionHasIt()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Refuses = "the lane is full";
        Check(box.Typed("typed")?.EndsWith("the lane is full", StringComparison.Ordinal) == true, "why the change is in no script"); Equal(host.Unsaved, "Untitled script", "the only copy of the text is not unsaved");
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
        Equal(host.Said[^1], "solves/m.c600log as read · compiled clean", "the message of a file that changed since");
        host.Run("file.log.check", host.File("m.c600log", "a good log", K2P3Other)); host.Finish(2); Equal(host.Said[^1], "solves-2/m.c600log as read · compiled clean", "the same name in another folder");
    }

    // P3-08: a recording's name that reads as a name and a step is refused at the start. An exact name wins, and a call with
    // two readings is refused.
    private static void K2P3ARecordingsNameIsNotAStep()
    {
        var host = new K2P3Host(); int sent = host.Sent.Count;
        foreach (string name in new[] { "corner:3", " corner:03 ", ":7" }) { Check(host.Run("recording.start", name) != null, "a recording was started as " + name); Equal(host.Sent.Count, sent, name); }
        foreach (string name in new[] { "corner", "b:c" }) { Equal(host.Run("recording.start", name), null, name); host.Run("recording.stop", name); Equal(host.Sent[^1], $$"""recording.stop {"recording":"{{name}}"}"""); }
        host.Run("recording.play", "corner:3"); Equal(host.Sent[^1], """recording.play {"recording":"corner","from":3}""", "a step"); host.Finish(1);
        host.Run("recording.play", "b:c"); Equal(host.Sent[^1], """recording.play {"recording":"b:c"}""", "a name with a colon"); host.Finish(2);
        // Another part of the window may have given such a name.
        host.Elsewhere(("recording.start", """{"name":"x:1"}"""), ("recording.stop", """{"recording":"x:1"}""")); host.Run("recording.play", "x:1"); Equal(host.Sent[^1], """recording.play {"recording":"x:1"}""", "the exact name"); host.Finish(3);
        host.Elsewhere(("recording.start", """{"name":"corner:3"}"""), ("recording.stop", """{"recording":"corner:3"}""")); sent = host.Sent.Count; string? why = host.Run("recording.play", "corner:3");
        Equal(host.Sent.Count, sent, "a call with two readings was sent"); Check(why?.Contains("`corner:3`", StringComparison.Ordinal) == true, "the refusal: " + why); host.Run("recording.play", "corner:4"); Equal(host.Sent[^1], """recording.play {"recording":"corner","from":4}""");
    }

    // P3-10: an answer that comes while another document is shown names its own.
    private static void K2P3AResultNamesItsDocument()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Run("file.document.open", host.File("a.6cs", "good", K2P3Other)); host.Finish(1);
        Equal((host.Said[^1], host.Doc("solves/a.6cs").Lamp, host.Set.Active.Path, host.Set.Active.Lamp), ("solves/a.6cs · compiled clean", CompileLamp.Clean, "solves-2/a.6cs", CompileLamp.NotCompiled), "the answer over another document");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Said[^1], "compiled clean", "the answer of the document shown");
    }
    // The host may still change an export, so each call is in the one adapter file and its declarations.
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
        DocumentSet set = SessionServices.Documents(); Equal(set.Open("census.6cs"), null, "a sample file is there"); set.New(DocumentKind.Log);
        try { set.CompileDocument(set.Active.Id); throw new Exception("a sample compiler answered"); } catch (InvalidOperationException) { }
    }
}
