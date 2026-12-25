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
        ("K2P3TheHostIsCalledInOnePlace", K2P3TheHostIsCalledInOnePlace),
        ("K2P3NoSampleOutsideSampleMode", K2P3NoSampleOutsideSampleMode),
    };

    private static readonly UserEvent K2P3Press = UserEvent.Click("palette");
    private static readonly string K2P3Folder = Path.Combine(Path.GetTempPath(), "k2p3", "solves");
    private static string K2P3Hash(string text) => Document.Hash(Encoding.UTF8.GetBytes(text));

    private sealed record K2P3Doc(string Kind, string? File, string Text, string? Saved);

    // The host as services.rs, documents.rs and playback.rs have it: a store that belongs to the open session, folders by
    // name, and jobs that end when the test says so. A row's arguments are checked against the command table.
    private sealed class K2P3Host : ISessionHost, IServiceHost
    {
        private static readonly Dictionary<string, string[]> Table = Rows();
        private K2P1Session session = new();
        private readonly List<string> receipts = new();
        private readonly Dictionary<ulong, (string Row, string Args, object Value)> live = new();
        // Every result since the start, oldest first: the host keeps those of an earlier session, whose jobs had the same numbers.
        private readonly List<(ulong Job, string Row, object Value)> done = new();
        private ulong job;
        private int untitled;
        public readonly SortedDictionary<string, K2P3Doc> Docs = new(StringComparer.Ordinal);
        public readonly Dictionary<string, string> Disk = new(), Folders = new(), Versions = new(), Absent = new();
        public readonly List<string> Sent = new(), Calls = new(), Said = new(), Further = new();
        public string? Refuses;
        public bool Quick, Late;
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
            (object)new { owner = "session", job = one.Job, command = "result " + at, request = "r", row = one.Row, type = "report", digest = "d", state_digest = "s", stale = false, dropped = false }).ToArray());
        public (bool, string, string) Jobs() { Calls.Add("jobs"); return (true, List(), ""); }

        // Another session: nothing of the store is the earlier one's, and the numbers of its jobs start again.
        public void Switch(string name)
        {
            session = session.Next(name); receipts.Add(session.Open());
            Docs.Clear(); Folders.Clear(); Versions.Clear(); Further.Clear(); live.Clear(); (job, untitled) = (0, 0);
            Read(); Services.Settle();
        }

        public void Finish(ulong id, string outcome = "committed") { End(id, outcome); Read(); Services.Settle(); }

        private void End(ulong id, string outcome)
        {
            live.Remove(id, out var ended);
            if (outcome == "committed" || Late) done.Add((id, ended.Row, ended.Value));
            receipts.Add(session.Did(ended.Row, null, outcome: outcome, args: JsonDocument.Parse(ended.Args).RootElement, job: id));
        }

        // A program's row changes the store without the window.
        public void Program(string row, string args) { Do(row, JsonDocument.Parse(args).RootElement); receipts.Add(session.Did(row, null, source: "job", args: JsonDocument.Parse(args).RootElement)); Read(); Services.Settle(); }

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args)
        {
            JsonElement given = JsonDocument.Parse(args).RootElement;
            Sent.Add(row + " " + args);
            string[] takes = Table[row];
            foreach (JsonProperty field in given.EnumerateObject()) Check(takes.Contains(field.Name) || takes.Contains(field.Name + "?"), $"{row} does not take {field.Name}");
            foreach (string needed in takes.Where(name => !name.EndsWith('?'))) Check(given.TryGetProperty(needed, out _), $"{row} needs {needed}");
            if (Refuses is { } why) { receipts.Add(session.Did(row, null, outcome: "refused", args: given, message: why)); return (true, 0, null); }
            object? value = Do(row, given);
            if (value == null) { receipts.Add(session.Did(row, null, args: given)); return (true, 0, null); }
            live[++job] = (row, args, value);
            if (Quick) End(job, "committed");
            return (true, job, null);
        }

        private string Path(string file)
        {
            string[] parts = file.Split('/', 2);
            Check(parts.Length == 2 && Folders.ContainsKey(parts[0]), "the folder of `" + file + "` is not open");
            return System.IO.Path.Combine(Folders[parts[0]], parts[1]);
        }

        // What a row does, and a job's value, which is of the bytes at its start.
        private object? Do(string row, JsonElement args)
        {
            string Arg(string name) => args.GetProperty(name).GetString()!;
            switch (row)
            {
                case "file.document.new": Docs[$"untitled-{++untitled}"] = new K2P3Doc(Arg("kind"), null, Arg("kind") == "log" ? "a good log" : "", null); return null;
                case "file.document.open": string text = Disk[Path(Arg("file"))]; Docs[Arg("file")] = new K2P3Doc(Arg("file").EndsWith(".6cs", StringComparison.Ordinal) ? "script" : "log", Arg("file"), text, K2P3Hash(text)); return null;
                case "file.document.save" when Arg("document") == "session": return null;
                case "file.document.save": Save(Arg("document"), Docs[Arg("document")].File!); return null;
                case "file.document.save_as": Save(Arg("document"), Arg("destination")); return null;
                case "file.document.close": Docs.Remove(Arg("document")); return null;
                case "file.document.compile":
                    K2P3Doc doc = Docs[Arg("document")]; bool passed = doc.Text.Contains("good", StringComparison.Ordinal);
                    object[] problems = passed ? Array.Empty<object>() : doc.Kind == "log" ? new object[] { new { code = "LG:final_hash", gate = "final_hash", at = "/hash", message = "the final hash does not match" } } : Array.Empty<object>();
                    return new { document = Arg("document"), kind = doc.Kind, sha256 = K2P3Hash(doc.Text), passed, bound = passed && doc.Kind == "log", state = passed && doc.Kind == "log" ? "st" : null, problems };
                case "file.log.check": string read = Disk[Path(Arg("file"))]; return new { file = Arg("file"), sha256 = K2P3Hash(read), format = "c600log", passed = true, state = "st", problems = Array.Empty<object>() };
                case "file.log.export": return new { format = Arg("format"), file = Arg("destination"), sha256 = "0" };
                case "recording.play": return new { };
                case "view.close": Further.Remove(Arg("view")); return null;
                default: return null;
            }
        }

        private void Save(string id, string file)
        {
            Disk[Path(file)] = Docs[id].Text; Docs[id] = Docs[id] with { File = file, Saved = K2P3Hash(Docs[id].Text) };
        }

        private (bool, string, string) Give(string call, string? service, object? answer)
        {
            Calls.Add(call);
            if (!Open) return (false, "", "no session is open");
            return service != null && Absent.TryGetValue(service, out string? why) ? (false, "", "KN5:resource_limit.engine_lost: " + why) : (true, JsonSerializer.Serialize(answer), "");
        }

        private object One(string id, bool contents)
        {
            K2P3Doc doc = Docs[id]; string sha256 = K2P3Hash(doc.Text); bool dirty = doc.Saved != sha256;
            return contents ? new { version = 1, document = id, kind = doc.Kind, file = doc.File, sha256, dirty, contents = doc.Text } : new { document = id, kind = doc.Kind, file = doc.File, sha256, dirty };
        }

        (bool, string, string) IServiceHost.Services() => Give("services", null, new
        {
            version = 1, services = new[] { "documents", "modules", "provenance", "recording", "views" }.ToDictionary(name => name, name => Absent.TryGetValue(name, out string? why) ? (object)new { code = "KN5:resource_limit.engine_lost", message = why } : null),
        });
        public (bool, string, string) OpenFolder(string folder)
        {
            string? name = Folders.FirstOrDefault(one => one.Value == folder).Key;
            if (name == null) { name = System.IO.Path.GetFileName(folder); for (int n = 2; Folders.ContainsKey(name); n++) name = System.IO.Path.GetFileName(folder) + "-" + n; }
            if (Open && !Absent.ContainsKey("documents")) Folders[name] = folder;
            return Give("folder " + folder, "documents", new { version = 1, folder = name });
        }
        public (bool, string, string) Documents() => Give("documents", "documents", new { version = 1, folders = Folders.Keys, session_file = "session.c600log", documents = Docs.Keys.Select(id => One(id, false)) });
        (bool, string, string) IServiceHost.Document(string document) => Docs.ContainsKey(document) ? Give("document " + document, "documents", One(document, true)) : (false, "", "KN5:input.argument_form: no open document `" + document + "`");
        public (bool, string, string) Edit(string document, string contents)
        {
            if (!Docs.TryGetValue(document, out K2P3Doc? doc)) return (false, "", "KN5:input.argument_form: no open document `" + document + "`");
            Docs[document] = doc with { Text = contents }; return Give("edit " + document, "documents", null);
        }
        public (bool, string, string) ActiveModule(string module, string digest) { Versions[module] = digest; return Give("module " + module, null, null); }
        public (bool, string, string) Views() => Give("views", "views", new
        {
            version = 1, views = new[] { "main.global", "main.local" }.Select(name => (object)new { view = name, source = (string?)null, drawn = true, status = "current" })
                .Concat(Further.Select(name => new { view = name, source = (string?)"state", drawn = false, status = "current" })),
        });
        public (bool, string, string) Result(string command, string request, string digest)
        {
            var (number, row, value) = done[int.Parse(command.Split(' ')[1])];
            return Give("result " + number, null, new { version = 1, owner = "session", job = number, command, request, row, type = "report", digest, stale = false, dropped = false, value });
        }
        public SentCall Send(string row, string args, UserEvent? asked) => Gate.Send(row, args, asked);

        // A row as the palette runs it: its reason first.
        public string? Run(string row, string? argument, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        public string Tabs => string.Join(", ", Set.Documents.Select(document => document.Name + (document.Dirty ? "*" : "")));
        public Document Doc(string id) => Set.Documents.Single(document => document.Id == id);
        public string File(string name, string text) { string path = System.IO.Path.Combine(K2P3Folder, name); Disk[path] = text; return path; }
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
        host.Program("file.document.new", """{"kind":"script"}""");
        Equal(host.Tabs, "Session, Untitled script 1*, Untitled log 2*, Untitled script 3*", "a program's document has no tab");
        Check(ReferenceEquals(host.Doc("untitled-1"), script) && script.Pinned && host.Set.Active == script, "a document that stayed lost its tab");
        int reads = host.Calls.Count(call => call.StartsWith("document ", StringComparison.Ordinal));
        host.Program("file.document.close", """{"document":"untitled-3"}""");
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
        Equal((host.Sent.Count, host.Set.Active.Name), (sent, "mid.c600log"), "an open document is opened twice");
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
        foreach (var (typed, format) in new[] { ("b.c600log", "c600log"), ("b.c600.json", "c600"), ("b.c600.json.gz", "c600"), ("b.log", "mpult"), ("b", "c600log") })
        {
            Equal(host.Run("file.log.export", Path.Combine(K2P3Folder, typed)), null);
            Equal(host.Sent[^1], $$"""file.log.export {"history":"session","format":"{{format}}","destination":"solves/{{typed}}"}""");
        }
        host.Run("file.log.export", "session:mpult:solves/c.txt"); Equal(host.Sent[^1], """file.log.export {"history":"session","format":"mpult","destination":"solves/c.txt"}""", "an echoed export");
        Equal(host.Run("file.log.export", null), "give a path"); Equal(host.Run("file.log.check", null), "give a path");
        host.File("m.c600log", "a good log"); host.Run("file.log.check", "solves/m.c600log"); host.Finish(7); Equal(host.Said[^1], "m.c600log · compiled clean", "a check's end");
        host.Finish(1); Equal(host.Said[^1], "saved b.c600log", "an export's end");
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

    // Item 3: a short job has ended when its call returns, and only its receipt names it.
    private static void K2P3AJobThatEndsAtOnceIsTaken()
    {
        var host = new K2P3Host { Quick = true }; host.Run("file.document.new", "log");
        host.Run("file.document.compile", null); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the answer of a job that ended at once is lost"); Equal(host.Said[^1], "compiled clean");
    }

    // Item 3: a job that is stopped by the session's own stop leaves nothing, and the next one is taken.
    private static void K2P3ACancelledJobLeavesNoAnswer()
    {
        var host = new K2P3Host { Late = true }; host.Run("file.document.new", "log"); host.Run("file.document.compile", null);
        // The host may have the answer already when the stop comes: the stop stands.
        Equal(host.Gate.Run(SessionRows.Stop, null, K2P3Press, (row, argument) => host.Feed.Why(row, argument)), null, "the stop"); host.Services.Settle();
        Equal((host.Feed.Jobs.Live.Count, host.Set.Active.Lamp), (0, CompileLamp.NotCompiled), "a stopped compile left an answer");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the compile after a stop");
    }

    // Item 3: an answer is of the bytes it was asked for, and of an open document.
    private static void K2P3AnAnswerForOtherBytesIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Services.Write("untitled-1", "good");
        host.Run("file.document.compile", null); host.Services.Write("untitled-1", "good and more"); int said = host.Said.Count; host.Finish(1);
        Equal((host.Set.Active.Lamp, host.Set.Active.Compile, host.Said.Count), (CompileLamp.NotCompiled, null, said), "an answer for the earlier text was taken");
        host.Run("file.document.compile", null); host.Run("file.document.close", "discard"); host.Finish(2); Equal(host.Tabs, "Session", "an answer for a closed document");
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
    // that was asked for under it is dropped.
    private static void K2P3AnAnswerOfAnotherFolderIsDropped()
    {
        var host = new K2P3Host(); string first = host.File("m.c600log", "a good log"), other = Path.Combine(Path.GetTempPath(), "k2p3", "other", "solves");
        host.Run("file.log.check", first); int said = host.Said.Count;
        host.Folders.Clear(); host.Disk[Path.Combine(other, "n.c600log")] = "a good log"; host.Run("file.document.open", Path.Combine(other, "n.c600log")); Equal(host.Folders["solves"], other, "the name's folder now");
        host.Finish(1); Check(!host.Said.Skip(said).Any(line => line.StartsWith("m.c600log", StringComparison.Ordinal)), "an answer of the earlier folder was said: " + host.Said[^1]);
    }

    // Item 4: what a close asks about, from the store's own word.
    private static void K2P3UnsavedTextIsKnown()
    {
        var host = new K2P3Host(); string Unsaved() => string.Join(", ", host.Services.Unsaved.Select(document => document.Name));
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
        var host = new K2P3Host(); string other = Path.Combine(Path.GetTempPath(), "k2p3", "other", "solves");
        host.Run("file.document.open", host.File("a.6cs", "one")); host.Disk[Path.Combine(other, "b.6cs")] = "two"; host.Run("file.document.open", Path.Combine(other, "b.6cs"));
        host.Services.Activated("mine", new string('a', 64)); host.Services.Activated("mine", new string('b', 64));
        host.Switch("s2");
        Equal((host.Folders["solves"], host.Folders["solves-2"]), (K2P3Folder, other), "the folders' names"); Equal(host.Versions["mine"], new string('b', 64), "the active version");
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
        host.Program("recording.start", """{"name":"b"}"""); Check(Tab().Recording, "a program's recording has no lamp"); host.Switch("s2"); Check(!Tab().Recording, "a new session records");
        host.Run("recording.play", "corner:3"); Equal(host.Sent[^1], """recording.play {"recording":"corner","from":3}"""); host.Run("recording.play", "corner"); Equal(host.Sent[^1], """recording.play {"recording":"corner"}""");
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
        var host = new K2P3Host(); var field = new ScriptField(host.Services);
        Equal(field.Follow(null, "starter"), (null, null), "the field before any change"); Equal(host.Docs.Count, 0, "the starter text is a document");
        Equal(field.Follow("typed", "starter"), (null, null)); Equal(host.Docs["untitled-1"].Text, "typed", "the first change makes no script");
        Equal(host.Set.Active.Id, "session", "typing changes what the window shows"); Equal(host.Services.Unsaved.Single().Name, "Untitled script 1");
        field.Follow("typed more", "starter"); Equal((host.Docs.Count, host.Docs["untitled-1"].Text), (1, "typed more"), "the second change");
        host.Run("file.document.open", host.File("a.6cs", "one\r\ntwo\r\n")); Equal(field.Follow(null, "starter").Text, "one\r\ntwo\r\n", "the script the window shows"); Equal(field.Follow(null, "starter").Text, null);
        field.Follow("one\nthree\n", "starter"); Equal(host.Docs["solves/a.6cs"].Text, "one\r\nthree\r\n", "the file's line ends");
        host.Docs["solves/a.6cs"] = host.Docs["solves/a.6cs"] with { Text = "a program's" }; host.Program("file.document.save", """{"document":"solves/a.6cs"}"""); Equal(field.Follow(null, "starter").Text, "a program's", "a change from elsewhere");
        host.Set.Activate("session"); Equal(field.Follow(null, "starter").Text, null, "the session has no text for the field");
        host.Switch("s2"); Equal(field.Follow(null, "starter").Text, "starter", "the earlier session's text stays in the field"); Equal(host.Docs.Count, 0);
        host.Feed.End(); Equal(field.Follow("late", "starter").Why, "no session is open", "a change that no session has"); Equal(field.Follow(null, "starter"), (null, null), "the reason is said at each step");
        host.Switch("s3"); field.Follow(null, "starter"); Equal(host.Docs["untitled-1"].Text, "late", "the change did not reach the session that opened");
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
