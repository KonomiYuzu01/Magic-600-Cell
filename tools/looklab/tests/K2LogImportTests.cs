using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 17: a checked log comes into the solve. The rules are LogImport's and SessionServices', run here behind the
// window's own gate and feed. The window's wiring is read from its source, because the lab does not build it.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LogImportTests() => new Action[]
    {
        K2LogTheFileIsCheckedAndThenTheBarAsks, K2LogTheBarSaysWhatWillHappen, K2LogOneEntryIsMadeAndToldByItsReceipt, K2LogALogThatDidNotPassGetsNoBar,
        K2LogOtherBytesAreNeverImported, K2LogAQuestionThatWasLeftCommitsNothing, K2LogOnlyThePressOnTheBarImports, K2LogTwoPressesMakeOneEntry,
        K2LogNothingElseChangesAndUndoLeadsBack, K2LogAnImportEarnsNoFinish, K2LogTheCheckpointIsToldByTheHostAlone, K2LogWhatCannotComeInSaysWhy,
        K2LogTheTurnsAreThoseOfTheSavedState, K2LogTheWindowsPartKeepsTheOrder,
    }.Select(run => (run.Method.Name, run));

    private const string K2LogRow = "file.log.import", K2LogCheck = "file.log.check", K2LogKept = "session.checkpoint-1.c600log";
    private static readonly UserEvent K2LogBar = UserEvent.Click(LogImport.BarInput);

    // A log as c600-log writes it (rust/c600-log/src/log.rs), with the fields that the window reads: three commits, one of them on a
    // line that was left, and a part of the last one that was undone. Its saved state is `state`.
    private static string K2LogText(string state, bool sound = true) => JsonSerializer.Serialize(new
    {
        format = "c600-log-draft", version = 1, sound,
        payload = new
        {
            log = new
            {
                history = new
                {
                    moves = new object[]
                    {
                        new { id = "1", kind = "commit", parent = (string?)null, primitive_count = "200" }, new { id = "2", kind = "commit", parent = "1", primitive_count = "7" },
                        new { id = "3", kind = "cursor", action = "undo", to = "1" }, new { id = "4", kind = "workspace", parent = "1", what = "note" },
                        new { id = "5", kind = "commit", parent = "4", primitive_count = "30" }, new { id = "6", kind = "partial_undo", parent = "4", entry = "5", keep = "14" },
                    },
                },
                saved = new { moves = "6", state },
            },
        },
    });

    // The host of one solve with a folder of logs, as services.rs and the layer's import (documents.rs) have it: a check stands for a
    // file and a digest, an import needs one that passed and the same bytes, writes its checkpoint and then commits one entry.
    private sealed class K2LogHost : ISessionHost, IServiceHost
    {
        private sealed record Doc(long Number, string? File, byte[] Bytes, bool Dirty) { public long Edit { get; init; } = 1; public string Kind { get; init; } = "log"; }
        private readonly List<string> receipts = new(), states = new() { "[5]" };
        private readonly Dictionary<ulong, (string Row, string Command, JsonElement Args)> live = new();
        private readonly Dictionary<ulong, object> results = new();
        private readonly Dictionary<(string File, string Digest), bool> checks = new();
        private readonly SortedDictionary<string, Doc> docs = new(StringComparer.Ordinal);
        private K2P1Session session = new();
        private ulong job;
        private long numbers;
        private int openings = 1, commands, cursor;

        public readonly Dictionary<string, string> Files = new();
        public readonly List<string> Sent = new(), Said = new(), Saves = new();
        // What no import may change: the preferences, the locks and the unsaved text.
        public string Preferences = "unusual", Locks = "orbit 3";
        public bool Jumble, Names = true, Lost;
        public string? Refuses;
        public SessionFeed Feed { get; } = new(K2P3Registry.Value);
        public SessionGate Gate { get; }
        public SessionServices Services { get; }
        public LogImport Question => Services.Question;
        public DocumentSet Set => Services.Set;
        public string State => states[cursor];
        public int Entries => states.Count - 1;
        public string Opening => "o" + openings;
        public bool Open => true;
        public string? Command { get; private set; }
        public string? Answer { get; private set; }

        public K2LogHost()
        {
            Gate = new SessionGate(K2P3Registry.Value, Feed, this);
            Feed.Said += (text, _) => Said.Add(text);
            Begins(); Read();
            Services = new SessionServices(SessionServices.Documents(), Feed, this);
            Services.Said += (refused, words) => Said.Add(refused == null ? words : "refused: " + words);
            Services.Settle();
        }

        private void Begins() => Tells(session.Open(), null);
        private void Tells(string answer, string? command, object? document = null, string? digest = null)
        {
            JsonNode root = JsonNode.Parse(answer)!, receipt = root["receipts"]![0]!;
            (receipt["opening"], receipt["after"]!["mode"], receipt["document"]) = (Opening, Jumble ? "jumble_on" : "jumble_off", JsonSerializer.SerializeToNode(document));
            // The host counts these three; the shared receipts have texts there, and a moment is read only from a whole revision.
            foreach (string count in new[] { "state", "workspace", "protection" }) receipt["after"]![count] = 1;
            if (command != null) receipt["command"] = command;
            if (digest != null) receipt["result"] = new JsonObject { ["type"] = "document", ["digest"] = digest };
            receipts.Add(root.ToJsonString());
        }

        // Another solve opens under the window.
        public void Switch() { docs.Clear(); checks.Clear(); live.Clear(); openings++; session = session.Next("s2"); Begins(); Read(); Services.Settle(); }
        public void Mode(bool jumble) { Jumble = jumble; Tells(session.Did(jumble ? "jumble.on" : "jumble.off", "step"), null); Read(); Services.Settle(); }

        public string? Run(string row, string? argument = null, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        // A log is opened and shown, and its first check, which the window asks for itself, is over.
        public Document Shows(string file, string text) { Files[file] = text; Run("file.document.open", file); Ends(); return Set.Active; }
        // Every job that runs ends, one after the other.
        public void Ends() { while (live.Count > 0) { End(live.Keys.First()); Read(); Services.Settle(); } }
        // The solver asks for the import, and the check that it needs is over.
        public string? Asks() { string? why = Run(K2LogRow); Ends(); return why; }
        public void Undo() { cursor--; Tells(session.Undo("invoke"), null); Read(); Services.Settle(); }
        public string[] Imports => Sent.Where(call => call.StartsWith(K2LogRow, StringComparison.Ordinal)).ToArray();
        public int Checks => Sent.Count(call => call.StartsWith(K2LogCheck, StringComparison.Ordinal));
        public void Script(string id, string text) { docs[id] = new Doc(++numbers, null, Encoding.UTF8.GetBytes(text), true) { Kind = "script" }; Tells(session.Did("file.document.new", null, args: new { kind = "script" }), null, Told(id)); Read(); Services.Settle(); }

        private static string Hash(byte[] bytes) => Document.Hash(bytes);
        private byte[] Bytes(string file) => Encoding.UTF8.GetBytes(Files[file]);
        private Dictionary<string, object?> Told(string id) => new()
        {
            ["document"] = id, ["number"] = docs[id].Number, ["kind"] = docs[id].Kind, ["file"] = docs[id].File, ["dirty"] = docs[id].Dirty, ["sha256"] = Hash(docs[id].Bytes), ["edit"] = docs[id].Edit, ["readable"] = true, ["made"] = true,
        };

        private void End(ulong id)
        {
            live.Remove(id, out var one); string file = one.Args.TryGetProperty("file", out JsonElement named) ? named.GetString()! : one.Args.GetProperty("document").GetString()!;
            byte[] bytes = one.Row == K2LogCheck ? Bytes(file) : docs[file].Bytes; bool passed = !Encoding.UTF8.GetString(bytes).Contains("\"sound\":false", StringComparison.Ordinal);
            var found = new Dictionary<string, object?>
            {
                ["sha256"] = Hash(bytes), ["passed"] = passed, ["state"] = passed ? "st" : null,
                ["problems"] = passed ? Array.Empty<object>() : new object[] { new { code = "PS1:input.digest_mismatch", gate = "format", at = "payload.seal", message = "the record's content differs from its seal" } },
            };
            if (one.Row == K2LogCheck) { found["file"] = file; checks[(file, Hash(bytes))] = passed; } else { found["document"] = file; found["edit"] = docs[file].Edit; }
            results[id] = new { version = 1, owner = "session", job = id, row = one.Row, command = one.Command, request = "r", type = "document", digest = "d" + id, opening = Opening, dropped = false, value = found };
            Tells(session.Did(one.Row, null, source: "job", args: one.Args, job: id), one.Command, digest: "d" + id);
        }

        // The layer's import, in its order. Null: it is committed.
        private (string Code, string Words)? Import(JsonElement args)
        {
            Check(args.EnumerateObject().Select(field => field.Name).SequenceEqual(new[] { "checked", "confirm" }) && args.GetProperty("confirm").GetBoolean(), "the import's arguments: " + args.GetRawText());
            string file = args.GetProperty("checked").GetProperty("file").GetString()!, digest = args.GetProperty("checked").GetProperty("sha256").GetString()!;
            if (Jumble) return ("LG2:input.retained_tool_needs_jumble_off", "the retained workflow needs Jumble off");
            if (!checks.TryGetValue((file, digest), out bool passed)) return ("KN7:input.result_gone", "no check of this file and digest");
            if (!passed) return ("PS1:input.digest_mismatch", "the file's check did not pass: payload.seal: the record's content differs from its seal");
            if (Hash(Bytes(file)) != digest) return ("PS1:input.digest_mismatch", "the file's bytes changed since its check");
            if (Refuses is { } why) return ("KN2:protection.orbit_would_move", why);
            Saves.Add($"session.checkpoint-{Saves.Count + 1}.c600log");
            states.RemoveRange(cursor + 1, Entries - cursor); states.Add(JsonDocument.Parse(Files[file]).RootElement.GetProperty("payload").GetProperty("log").GetProperty("saved").GetProperty("state").GetString()!); cursor++;
            return null;
        }

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) => throw new Exception(row + " went without what the solver saw");
        public (bool Taken, ulong Job, string? Why) InvokeOn(string row, string args, string expect)
        {
            JsonElement given = JsonDocument.Parse(args).RootElement; string command = Command = "i" + ++commands; Answer = null;
            if (JsonDocument.Parse(expect).RootElement.GetProperty("opening").GetString() != Opening) { Answer = JsonSerializer.Serialize(new { code = ServiceAnswers.Stale, current = (object?)null, opening = Opening }); return (false, 0, SessionGate.Changed); }
            Sent.Add(row + " " + args); object? document = null; object status = new { name = "completed" }; (string Code, string Words)? refused = null; string? way = null; ulong id = 0;
            switch (row)
            {
                case "file.document.open":
                    string file = given.GetProperty("file").GetString()!; docs.TryAdd(file, new Doc(++numbers, file, Bytes(file), false)); document = Told(file); break;
                case "file.document.close": string gone = given.GetProperty("document").GetString()!; Dictionary<string, object?> closed = Told(gone); closed["discarded"] = false; closed["made"] = false; document = closed; docs.Remove(gone); break;
                case "file.document.compile" or K2LogCheck: live[id = ++job] = (row, command, given); status = new { name = "running", job }; break;
                case K2LogRow: refused = Import(given); way = refused == null ? "step" : null; break;
                default: throw new Exception("the window sent " + row);
            }
            if (refused is { } no) status = new { name = "refused", error = new { code = no.Code, detail = no.Words } };
            var answer = new Dictionary<string, object?> { ["command"] = command, ["request"] = "r", ["status"] = status, ["opening"] = Opening };
            if (row == K2LogRow && refused == null && Names) answer["checkpoint"] = Saves[^1];
            Answer = JsonSerializer.Serialize(answer);
            if (id == 0) Tells(session.Did(row, way, outcome: refused == null ? "committed" : "refused", args: given, code: refused?.Code, message: refused?.Words), Lost ? "lost" : command, document);
            Lost = false; return (true, id, null);
        }
        public (bool, bool, string?) Cancel(SessionJob stopped) => (true, true, null);
        public string? Recover() => null;
        public void SettleKeys() { }
        public void Read() { foreach (string receipt in receipts.ToArray()) { receipts.Remove(receipt); Feed.Take(receipt); } Feed.Jobs.Take(K2P1Jobs(live.Select(one => K2P1Job("session", (int)one.Key, one.Value.Row)).ToArray())); }

        string? IServiceHost.Prepare() { Read(); return null; }
        (bool, string, string) IServiceHost.Services() => (true, """{"version":1,"services":{"documents":null,"modules":null,"provenance":null,"recording":null,"views":null}}""", "");
        (bool, string, string) IServiceHost.OpenFolder(string folder) => (true, """{"version":1,"folder":"logs"}""", "");
        (bool, string, string) IServiceHost.Documents() => (true, JsonSerializer.Serialize(new { version = 1, session = "s", epoch = 1, folders = new[] { "logs" }, session_file = "session.c600log", active = (string?)null, documents = docs.Keys.Select(Told), drafts = new { back = Array.Empty<string>(), kept = Array.Empty<string>(), unread = (object?)null }, moved = Array.Empty<string>(), recordings = Array.Empty<object>(), opening = Opening }), "");
        (bool, string, string) IServiceHost.Document(string id) { Dictionary<string, object?> told = Told(id); (told["version"], told["opening"], told["contents"]) = (1, Opening, Encoding.UTF8.GetString(docs[id].Bytes)); return (true, JsonSerializer.Serialize(told), ""); }
        (bool, string, string) IServiceHost.DocumentFile(string id) => throw new Exception("no file here has another text");
        (bool, string, string) IServiceHost.Choose(string expect, string digest, string version) => throw new Exception("no file here has another text");
        (bool, string, string) IServiceHost.Edit(string expect, string contents) => throw new Exception("the window edited a document");
        (bool, string, string) IServiceHost.Views() => (true, """{"version":1,"views":[]}""", "");
        (bool, string, string) IServiceHost.Result(string command, string request, string digest) => results.FirstOrDefault(one => "d" + one.Key == digest) is { Value: { } value } ? (true, JsonSerializer.Serialize(value), "") : (false, "", "no such result");
        SentCall IServiceHost.Send(string row, string args, UserEvent? asked, string expect) => Gate.Send(row, args, asked, expect);
    }

    // A good log is shown, and its import is asked for.
    private static K2LogHost K2LogAsked() { var host = new K2LogHost(); host.Shows("logs/a.c600log", K2LogText("[1, 2]")); Equal(host.Asks(), null, "the import is not taken"); return host; }

    // Wanted 1: the row checks the saved file once, and the bar asks when the check passed. A check that stands is not run again.
    private static void K2LogTheFileIsCheckedAndThenTheBarAsks()
    {
        var host = new K2LogHost(); Equal(host.Run(K2LogRow), null); Check(host.Said[^1].EndsWith(LogImport.NeedsLog, StringComparison.Ordinal), "the import on the Session tab, without a dialog: " + host.Said[^1]);
        Document log = host.Shows("logs/a.c600log", K2LogText("[1, 2]"));
        Equal(host.Run(K2LogRow), null); Equal((host.Sent[^1], host.Question.Asking), (K2LogCheck + """ {"file":"logs/a.c600log"}""", null), "it asks before the check is over");
        Equal(host.Run(K2LogRow), LogImport.Checking, "asked again while the check runs");
        host.Ends(); Check(host.Question.AskingOf(log), "the bar does not ask"); Equal((host.Checks, host.Said[^1]), (1, "Import a.c600log? Confirm on the log's pane"), "what is said");
        // Asked again, the same question comes into view again: its pane may have been closed.
        int raised = 0; host.Question.Asked += () => raised++; Equal(host.Run(K2LogRow), null, "asked again while the bar asks"); Equal((raised, host.Checks, host.Question.AskingOf(log)), (1, 1, true), "the question that stands");
        host.Run(K2LogRow, "cancel"); Equal((host.Question.Asking, host.Said[^1]), (null, "Import cancelled: a.c600log"), "Cancel");
        Equal(host.Run(K2LogRow), null); Equal((host.Checks, host.Question.AskingOf(log)), (1, true), "a check of these bytes stands and is run again");
        // The solver's own check of the same file stands too.
        host = new K2LogHost(); log = host.Shows("logs/a.c600log", K2LogText("[1, 2]")); host.Run(K2LogCheck, "logs/a.c600log"); host.Ends();
        Equal((host.Question.Asking, host.Run(K2LogRow), host.Checks), (null, null, 1), "the solver's own check"); Check(host.Question.AskingOf(log), "the solver's own check does not stand");
        Equal(host.Entries, 0, "something was imported");
    }

    // Wanted 2: one line says how long the log is, that one entry is made, that one undo leads back and what stays.
    private static void K2LogTheBarSaysWhatWillHappen()
    {
        K2LogHost host = K2LogAsked();
        Equal(host.Question.Line, "Import this log of 214 turns as one entry? One undo leads back. The layout, the view and the settings stay as they are.", "the bar's line");
        host.Run(K2LogRow, "cancel"); Equal(host.Question.Line, null, "a question that was answered has a line");
        host = new K2LogHost(); host.Shows("logs/b.c600log", "no list of moves"); host.Asks();
        Equal(host.Question.Line, "Import this log as one entry? One undo leads back. The layout, the view and the settings stay as they are.", "a log whose length is not known");
    }

    // Wanted 3: the call has the check's own digest and the confirmation, and its receipt says what became of it.
    private static void K2LogOneEntryIsMadeAndToldByItsReceipt()
    {
        K2LogHost host = K2LogAsked(); string digest = Document.Hash(Encoding.UTF8.GetBytes(K2LogText("[1, 2]")));
        Equal(host.Run(K2LogRow, "confirm", K2LogBar), null);
        Equal(host.Imports.Single(), $$"""{{K2LogRow}} {"checked":{"file":"logs/a.c600log","sha256":"{{digest}}"},"confirm":true}""", "the call");
        Equal((host.State, host.Entries, host.Question.Asking, host.Set.Active.Id), ("[1, 2]", 1, null, "logs/a.c600log"), "the solve and the log's tab after it");
        Equal(host.Said[^1], "Imported a.c600log as one entry. Your solve before the import is kept as " + K2LogKept, "what is said");
        // A refusal is its receipt's, once, and the check does not stand any more.
        host = K2LogAsked(); host.Refuses = "orbit 3 is protected"; int said = host.Said.Count; host.Run(K2LogRow, "confirm", K2LogBar);
        Equal((string.Join("|", host.Said.Skip(said)), host.State, host.Question.Asking), ("Import a checked log: orbit 3 is protected", "[5]", null), "a refusal");
        host.Refuses = null; host.Asks(); Equal(host.Checks, 2, "after a refusal the file is not checked again");
        // Nobody knows what became of it: that is said, and nothing is sent again.
        host = K2LogAsked(); host.Lost = true; host.Run(K2LogRow, "confirm", K2LogBar); host.Services.Settle();
        Equal((host.Said[^1], host.Imports.Length, host.Question.Asking), ("refused: " + SessionFeed.OutcomeUnknown, 1, null), "an outcome that nobody knows");
    }

    // Wanted 1: a log that did not pass has no bar. The pane has the check's own reason.
    private static void K2LogALogThatDidNotPassGetsNoBar()
    {
        const string reason = "the record's content differs from its seal";
        var host = new K2LogHost(); Document log = host.Shows("logs/bad.c600log", K2LogText("[1, 2]", false));
        Equal((host.Asks(), host.Question.Asking, host.Checks), ("the file check did not pass: " + reason, null, 0), "a log whose lamp says so already");
        Equal((log.Lamp, log.Reason), (CompileLamp.Problems, reason), "the pane");
        // Its lamp says nothing yet: the check says it, and the pane has its reason.
        host = new K2LogHost(); host.Files["logs/bad.c600log"] = K2LogText("[1, 2]", false); host.Run("file.document.open", "logs/bad.c600log"); log = host.Set.Active; Equal(log.Lamp, CompileLamp.NotCompiled);
        host.Asks(); Equal((host.Question.Asking, log.Lamp, log.Reason, host.Said[^1]), (null, CompileLamp.Problems, reason, "refused: the file check did not pass: " + reason), "the check's reason");
        Equal((host.Run(K2LogRow, "confirm", K2LogBar), host.Imports.Length), (LogImport.NotAsked, 0), "a log that did not pass is imported");
    }

    // Never 1: the bytes changed after the check, or are other ones than the log shown.
    private static void K2LogOtherBytesAreNeverImported()
    {
        K2LogHost host = K2LogAsked(); host.Files["logs/a.c600log"] = K2LogText("[9]"); host.Run(K2LogRow, "confirm", K2LogBar);
        Equal((host.State, host.Saves.Count, host.Said[^1]), ("[5]", 0, "Import a checked log: the file's bytes changed since its check"), "changed under the bar");
        // The file is another one now: its check passes, and it is not the check of the log shown.
        host.Asks(); Equal((host.Question.Asking, host.Said[^1], host.Checks), (null, "refused: " + LogImport.OtherFile, 2), "a check of other bytes asks");
        host = new K2LogHost(); Document log = host.Shows("logs/a.c600log", K2LogText("[1, 2]")); host.Files["logs/a.c600log"] = K2LogText("[9]", false); host.Asks();
        Equal((host.Question.Asking, log.Lamp), (null, CompileLamp.Clean), "the check of other bytes is on the lamp of this text");
        host = new K2LogHost(); log = host.Shows("logs/bad.c600log", K2LogText("[1, 2]", false)); host.Files["logs/bad.c600log"] = K2LogText("[9]"); host.Run(K2LogCheck, "logs/bad.c600log"); host.Ends();
        Equal(log.Lamp, CompileLamp.Problems, "a passed check of other bytes is on the lamp of this text"); Check(host.Asks() != null && host.Question.Asking == null, "a passed check of other bytes stands");
        // Another text of the log shown: the question is gone with the old one, and the lamp says nothing of it.
        host = K2LogAsked(); HeldDocument held = host.Set.Active.Held!; host.Set.Hold(held with { Text = "other", Digest = Document.Hash(Encoding.UTF8.GetBytes("other")), Edit = 2, Dirty = true }); host.Services.Settle();
        Equal((host.Question.Asking, host.Set.Active.Lamp, host.Run(K2LogRow)), (null, CompileLamp.NotCompiled, LogImport.SaveFirst), "a changed text keeps the old answer");
        // The same bytes in a log that was closed and opened again are asked about anew.
        host = K2LogAsked(); host.Run("file.document.close", "logs/a.c600log"); host.Shows("logs/a.c600log", K2LogText("[1, 2]")); Equal((host.Question.Asking, host.Run(K2LogRow, "confirm", K2LogBar)), (null, LogImport.NotAsked), "the question of a log that was closed");
    }

    // Never 2: Cancel (Escape runs the same row, K2LogTheWindowsPartKeepsTheOrder), another tab, another solve or a second log end the question.
    private static void K2LogAQuestionThatWasLeftCommitsNothing()
    {
        void Gone(string how, Action<K2LogHost> leave)
        {
            K2LogHost host = K2LogAsked(); leave(host);
            Equal((host.Question.Asking, host.Run(K2LogRow, "confirm", K2LogBar), host.Imports.Length, host.State), (null, LogImport.NotAsked, 0, "[5]"), how);
        }
        Gone("Cancel", host => host.Run(K2LogRow, "cancel"));
        Gone("another tab", host => host.Services.Select("session"));
        Gone("another tab and back", host => { host.Services.Select("session"); host.Services.Select("logs/a.c600log"); });
        Gone("a second log", host => host.Shows("logs/b.c600log", K2LogText("[7]")));
        Gone("another solve", host => host.Switch());
        Gone("another solve with the same log", host => { host.Switch(); host.Shows("logs/a.c600log", K2LogText("[1, 2]")); });
        // The check ends when another tab is shown: no question comes up behind it, nor for the document shown.
        var late = new K2LogHost(); late.Shows("logs/a.c600log", K2LogText("[1, 2]")); late.Run(K2LogRow); late.Services.Select("session"); late.Ends(); Equal(late.Question.Asking, null, "a check that ended behind another tab asks");
        late = new K2LogHost(); late.Shows("logs/a.c600log", K2LogText("[1, 2]")); late.Run(K2LogRow); late.Switch(); Equal((late.Question.Asking, late.Imports.Length), (null, 0), "a check of the earlier solve asks");
        // A check stands in its own solve alone: the next one checks the same file and the same bytes anew.
        K2LogHost next = K2LogAsked(); next.Switch(); next.Shows("logs/a.c600log", K2LogText("[1, 2]")); next.Asks(); next.Run(K2LogRow, "confirm", K2LogBar); Equal((next.Checks, next.State), (2, "[1, 2]"), "a check of the earlier solve stands");
        // The second log's own question commits the second log.
        K2LogHost second = K2LogAsked(); second.Shows("logs/b.c600log", K2LogText("[7]")); second.Asks(); second.Run(K2LogRow, "confirm", K2LogBar); Equal((second.State, second.Entries), ("[7]", 1), "the second log's question");
    }

    // Never 3: only the solver's press on the bar imports.
    private static void K2LogOnlyThePressOnTheBarImports()
    {
        K2LogHost host = K2LogAsked();
        foreach (UserEvent? asked in new[] { UserEvent.Click("palette"), UserEvent.Key("Enter"), UserEvent.Key(LogImport.BarInput), UserEvent.Click("palette") with { Confirms = true } })
        {
            Equal(host.Run(K2LogRow, "confirm", asked), null); Equal((host.Said[^1], host.Imports.Length), ("refused: " + LogImport.SolversOwn, 0), asked.ToString());
        }
        host.Services.Run(K2LogRow, "confirm", null); Equal((host.Said[^1], host.Imports.Length, host.State), ("refused: " + LogImport.SolversOwn, 0, "[5]"), "a script confirms");
        Check(host.Question.AskingOf(host.Set.Active), "a refused confirmation ends the question");
        // The console's echo of an import that is typed again, and a word that is none.
        foreach (string typed in new[] { """{"file":"logs/a.c600log","sha256":"0"}""", "yes", "true" }) Equal(host.Run(K2LogRow, typed), LogImport.Words, typed);
        // The bar's press before anything is asked.
        host = new K2LogHost(); host.Shows("logs/a.c600log", K2LogText("[1, 2]")); Equal((host.Run(K2LogRow, "confirm", K2LogBar), host.Imports.Length), (LogImport.NotAsked, 0), "a press without a question");
    }

    // Never 4: the first press takes the question, also where its outcome is not known.
    private static void K2LogTwoPressesMakeOneEntry()
    {
        K2LogHost host = K2LogAsked(); host.Run(K2LogRow, "confirm", K2LogBar); Equal(host.Run(K2LogRow, "confirm", K2LogBar), LogImport.NotAsked, "the second press");
        host.Services.Run(K2LogRow, "confirm", K2LogBar); Equal((host.Imports.Length, host.Entries), (1, 1), "two presses");
        host = K2LogAsked(); host.Lost = true; host.Run(K2LogRow, "confirm", K2LogBar); host.Services.Run(K2LogRow, "confirm", K2LogBar); Equal((host.Imports.Length, host.Entries), (1, 1), "a second press after an outcome that nobody knows");
        // The press reaches the row while the first call is still out: the question went before the call.
        host = K2LogAsked(); bool again = false; host.Feed.Received += receipt => { if (receipt.Row == K2LogRow && !again) { again = true; host.Services.Run(K2LogRow, "confirm", K2LogBar); } };
        host.Run(K2LogRow, "confirm", K2LogBar); Equal((again, host.Imports.Length, host.Entries), (true, 1, 1), "a press within the first call");
    }

    // Never 5: the import is one row and nothing beside it, so what it does not name stays; undo gives back the state before.
    private static void K2LogNothingElseChangesAndUndoLeadsBack()
    {
        K2LogHost host = K2LogAsked(); host.Script("untitled-1", "my unsaved text"); host.Services.Select("logs/a.c600log"); host.Asks();
        string[] tabs = host.Set.Documents.Select(one => $"{one.Id} {one.Text} {one.Dirty}").ToArray(); int sent = host.Sent.Count;
        host.Run(K2LogRow, "confirm", K2LogBar); host.Services.Settle(); host.Services.Settle();
        Equal(host.Sent.Count, sent + 1, "the import sends something beside itself: " + string.Join(" | ", host.Sent.Skip(sent)));
        Sequence(host.Set.Documents.Select(one => $"{one.Id} {one.Text} {one.Dirty}"), tabs, "an unsaved text or a tab changed");
        Equal((host.Preferences, host.Locks, host.State), ("unusual", "orbit 3", "[1, 2]"));
        Equal(host.Feed.Last!.Moves.Cursor, 1, "the import is not one entry"); host.Undo(); Equal((host.State, host.Feed.Last!.Moves.Cursor), ("[5]", 0), "one undo does not lead back");
        // The window's part of it reaches no layout, view or setting.
        string import = Repo("renderer/shell/project/SessionServices.cs").Split("private Did Imported(")[1].Split("\n    }\n")[0];
        foreach (string word in new[] { "Preferences", "Layout", "Set.Hold", "Views", "_host." }) Check(!import.Contains(word, StringComparison.Ordinal), "the import touches " + word);
    }

    // Never 6: the host gives the step its own kind, and nothing in the window judges the state that came in.
    private static void K2LogAnImportEarnsNoFinish()
    {
        K2LogHost host = K2LogAsked(); var heard = new List<string>(); var stream = new SolveEvents(); host.Feed.Received += stream.Take; using var sounds = new ReceiptSounds(stream, SmTable(), () => false);
        sounds.Happened += step => heard.AddRange(step.Events); host.Run(K2LogRow, "confirm", K2LogBar);
        Check(heard.Count > 0, "the import was not heard at all");
        Check(!heard.Contains(SoundTable.Solved) && !heard.Contains(SoundTable.Orbit), "an import sounds like a finish: " + string.Join(" ", heard));
        foreach (string file in new[] { "SessionServices.cs", "ShellAdapters.Services.cs", "D02/ShellDocuments.cs" })
            foreach (string word in new[] { "solve.completion", "solve.finished", "SoundTable", "Celebrat" }) Check(!Repo("renderer/shell/project/" + file).Contains(word, StringComparison.Ordinal), $"{file} judges a finish: {word}");
        Check(Repo("rust/c600-command/src/layer/completion.rs").Contains("LOG_IMPORT_ROW => Some(StepKind::Import),", StringComparison.Ordinal), "the layer gives the import no kind of its own");
    }

    // Never 7: the checkpoint is named only by the answer of an import that was committed.
    private static void K2LogTheCheckpointIsToldByTheHostAlone()
    {
        K2LogHost host = K2LogAsked(); Check(!host.Said.Concat(new[] { host.Question.Line! }).Any(line => line.Contains("kept", StringComparison.Ordinal)), "the question promises a checkpoint");
        host.Run(K2LogRow, "confirm", K2LogBar); Equal(host.Said.Count(line => line.Contains(K2LogKept, StringComparison.Ordinal)), 1, "how often the checkpoint is told");
        host = K2LogAsked(); host.Names = false; host.Run(K2LogRow, "confirm", K2LogBar); Equal(host.Said[^1], "Imported a.c600log as one entry", "a host that names no checkpoint");
        host = K2LogAsked(); host.Refuses = "orbit 3 is protected"; host.Run(K2LogRow, "confirm", K2LogBar); Check(!host.Said.Any(line => line.Contains("kept", StringComparison.Ordinal)), "a refusal names a checkpoint");
        host = K2LogAsked(); host.Lost = true; host.Run(K2LogRow, "confirm", K2LogBar); Check(!host.Said.Any(line => line.Contains("kept", StringComparison.Ordinal)), "an unknown outcome names a checkpoint");
    }

    // What is built and cannot act says why: a text in no file, and a solve with Jumble on.
    private static void K2LogWhatCannotComeInSaysWhy()
    {
        var host = new K2LogHost(); host.Script("untitled-1", "x"); host.Services.Select("untitled-1"); Equal(host.Run(K2LogRow), null); Check(host.Said[^1].EndsWith(LogImport.NeedsLog, StringComparison.Ordinal), "a script: " + host.Said[^1]);
        host.Shows("logs/a.c600log", K2LogText("[1, 2]")); host.Mode(true); Equal((host.Run(K2LogRow), host.Checks), (LogImport.JumbleOn, 0), "with Jumble on");
        host.Mode(false); Equal(host.Asks(), null, "with Jumble off again"); host.Jumble = true; host.Run(K2LogRow, "confirm", K2LogBar);
        Equal((host.State, host.Saves.Count), ("[5]", 0), "Jumble came on under the bar");
        host.Feed.End(); Equal(host.Services.Reason(K2LogRow, null), SessionRows.NoSession, "without a solve");
    }

    // The turns on the line to the saved state: a line that was left does not count, and of a part that was undone the rest does.
    private static void K2LogTheTurnsAreThoseOfTheSavedState()
    {
        Equal(LogImport.Turns(K2LogText("s")), 214L); Equal(LogImport.Turns(K2LogText("s").Replace("\"moves\":\"6\"", "\"moves\":null", StringComparison.Ordinal)), 0L, "a log that was saved at its start");
        foreach (string? text in new[] { null, "", "{", "[]", "{}", K2LogText("s").Replace("\"moves\":\"6\"", "\"moves\":\"77\"", StringComparison.Ordinal), K2LogText("s").Replace("\"200\"", "\"many\"", StringComparison.Ordinal), K2LogText("s").Replace("\"parent\":\"1\"", "\"parent\":\"6\"", StringComparison.Ordinal) })
            Equal(LogImport.Turns(text), null, "a text that does not say it: " + text);
    }

    // The window's own part: who answers for the row, how the bar gets its line, what Escape does and what a switch drops.
    private static void K2LogTheWindowsPartKeepsTheOrder()
    {
        static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        static void InOrder(string body, string what, params string[] words)
        {
            int at = 0; foreach (string word in words) { int next = body.IndexOf(word, at, StringComparison.Ordinal); Check(next >= 0, $"{what}: no `{word}` in its place"); at = next + word.Length; }
        }
        Check(SessionServices.Handles(K2LogRow), "the session's services do not answer for the row"); Check(!SampleRows.Has(K2LogRow), "the row is a sample's");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs"), documents = Repo("renderer/shell/project/D02/ShellDocuments.cs");
        // Never 2: Escape closes the question that stands, and nothing else then, once no overlay is open.
        InOrder(adapter, "Escape", "bool IShellAdapter.Handles(string command, string? argument) => Handles(command, argument) || Escapes(command);", "command == KeyMapModel.StopRow && Question.Asking != null && _seat?.Frame.OpenOverlay == null");
        InOrder(Body(adapter, "public void Execute("), "Escape's row", "if (Escapes(command))", "(command, argument) = (LogImport.Row, LogImport.CancelWord);", "services.Run(command, argument, asked);");
        InOrder(Body(Repo("renderer/shell/project/SessionServices.cs"), "private void Enter(string? opening)"), "a switch of the solve", "_awaited.Clear();", "Question.Forget();");
        InOrder(Body(documents, "public static void Load("), "one question for the window", "imports = sampleOn ? new LogImport() : ShellAdapters.Services.Question;", "gate.Asked -= AskImport;", "gate.Asked += AskImport;");
        InOrder(Body(documents, "private static void ShowImport()"), "the bar", "body.Value.AskImport(", "gate.Line is { } line", "ImportGateBar.BarName", ".Text = line;");
        InOrder(Body(documents, "private static void AskImport()"), "a question that opens", "ShowImport();", "!sampleOn && imports?.Asking != null", "frame.Model.Bring(pane);");
        InOrder(documents, "the press on the bar", "body.ImportAnswered += word => Run?.Invoke(LogImport.Row, word, UserEvent.Click(LogImport.BarInput));");
    }
}
