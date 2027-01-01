using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 macro export, check and import in the window: the six "must never happen" invariants, plus export marks,
// conflict resolution, Jumble-on reasons, and shell wiring checks.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2MacroFilesTests() => new Action[]
    {
        K2MfNever1OtherFileSolveOrChangedLibraryCannotImport,
        K2MfNever2NoImportWithoutYesOrTwiceOrWhileRunning,
        K2MfNever3ImportedLabelEverywhereAndNeverOnOwn,
        K2MfNever4ExistingFileAsksAndFailedExportSaysWhy,
        K2MfNever5UntrustedPathAndNameAreSafeSingleLine,
        K2MfNever6ThousandMacrosBuildOnlyVisibleRows,
        K2MfExportMarksConflictsAndJumbleOn,
    }.Select(run => (run.Method.Name, run));

    private static readonly UserEvent K2MfSheet = UserEvent.Click(MacroFiles.SheetInput);

    // Minimal host for SessionServices + MacroFiles: supports file.macro.export, file.macro.check, file.macro.import.
    private sealed class K2MfHost : ISessionHost, IServiceHost
    {
        private readonly List<string> receipts = new();
        private readonly Dictionary<ulong, (string Row, string Command, JsonElement Args)> live = new();
        private readonly Dictionary<ulong, object> results = new();
        private K2P1Session session = new();
        private ulong job;
        private int openings = 1, commands, workspace = 1, checkSeq;

        public readonly HashSet<string> Existing = new(StringComparer.Ordinal);
        public readonly Dictionary<string, JsonObject> CheckResults = new(StringComparer.Ordinal);
        public readonly List<string> Sent = new(), Said = new();
        public readonly List<SolveMacro> ExportList = new();
        public bool Jumble, FailExport, FailExportAsync;
        public string? ExportWhy { get; set; }
        public int Imported;
        public Action? DuringImport;

        public SessionFeed Feed { get; } = new(K2P3Registry.Value);
        public SessionGate Gate { get; }
        public SessionServices Services { get; }
        public MacroFiles Macros => Services.Macros;
        public string Opening => "o" + openings;
        public bool Open => true;
        public string? Command { get; private set; }
        public string? Answer { get; private set; }

        public K2MfHost()
        {
            Gate = new SessionGate(K2P3Registry.Value, Feed, this);
            Feed.Said += (text, _) => Said.Add(text);
            Begins(); Read();
            Services = new SessionServices(SessionServices.Documents(), Feed, this);
            Services.ExportTargets = () => ExportWhy != null ? (Array.Empty<SolveMacro>(), ExportWhy)
                : ExportList.Count > 0 ? (ExportList.ToArray(), null) : (Array.Empty<SolveMacro>(), SolveMacros.NeedsMacro);
            Services.Said += (refused, words) => Said.Add(refused == null ? words : "refused: " + words);
            Services.Settle();
        }

        private void Begins() => Tells(session.Open(), null);
        private void Tells(string answer, string? command, string? digest = null, string? changed = null)
        {
            JsonNode root = JsonNode.Parse(answer)!, receipt = root["receipts"]![0]!;
            (receipt["opening"], receipt["after"]!["mode"]) = (Opening, Jumble ? "jumble_on" : "jumble_off");
            receipt["after"]!["state"] = 1; receipt["after"]!["workspace"] = workspace; receipt["after"]!["protection"] = 1;
            if (changed != null) receipt["history"]!["changed"] = changed;
            if (command != null) receipt["command"] = command;
            if (digest != null) receipt["result"] = new JsonObject { ["type"] = "document", ["digest"] = digest };
            receipts.Add(root.ToJsonString());
        }

        public void Switch() { live.Clear(); openings++; workspace = 1; session = session.Next("s" + openings); Begins(); Read(); Services.Settle(); }
        public void ChangeLibrary() { workspace++; Tells(session.Did("macro.save", "step"), null, changed: "workspace"); Read(); Services.Settle(); }
        public void Mode(bool jumble) { Jumble = jumble; Tells(session.Did(jumble ? "jumble.on" : "jumble.off", "step"), null); Read(); Services.Settle(); }
        public string? Run(string row, string? argument = null, UserEvent? asked = null)
        {
            if (Services.Reason(row, argument) is { } why) return why;
            Services.Run(row, argument, asked ?? K2P3Press); return null;
        }
        public ulong LastJob => job;
        public void End(ulong id)
        {
            if (!live.Remove(id, out var one)) return;
            if (one.Row == MacroFiles.ExportRow)
            {
                if (FailExportAsync)
                {
                    Tells(session.Did(one.Row, null, source: "job", outcome: "refused", args: one.Args, job: id, code: "PS1:io.write_failed", message: "disk full"), one.Command);
                    Read(); Services.Settle(); return;
                }
                string dest = one.Args.GetProperty("destination").GetString()!;
                Existing.Add(dest);
                var ans = new { format = "c600-macro-set", file = dest, sha256 = new string('a', 64), macros = one.Args.GetProperty("macros").GetArrayLength() };
                results[id] = new { version = 1, owner = "session", job = id, row = one.Row, command = one.Command, request = "r", type = "document", digest = "d" + id, opening = Opening, dropped = false, value = ans };
                Tells(session.Did(one.Row, null, source: "job", args: one.Args, job: id), one.Command, digest: "d" + id);
                Read(); Services.Settle(); return;
            }
            string file = one.Args.GetProperty("file").GetString()!;
            JsonObject chk = (JsonObject)CheckResults[file].DeepClone();
            chk["file"] = file;
            chk["check"] = $"{openings}:{++checkSeq}";
            results[id] = new { version = 1, owner = "session", job = id, row = one.Row, command = one.Command, request = "r", type = "document", digest = "d" + id, opening = Opening, dropped = false, value = chk };
            Tells(session.Did(one.Row, null, source: "job", args: one.Args, job: id), one.Command, digest: "d" + id);
            Read(); Services.Settle();
        }
        public void Ends() { while (live.Count > 0) End(live.Keys.First()); }

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args) => throw new Exception(row + " went without expect");
        public (bool Taken, ulong Job, string? Why) InvokeOn(string row, string args, string expect)
        {
            JsonElement given = JsonDocument.Parse(args).RootElement, exp = JsonDocument.Parse(expect).RootElement;
            string command = Command = "i" + ++commands; Answer = null;
            if (exp.GetProperty("opening").GetString() != Opening)
            {
                Answer = JsonSerializer.Serialize(new { code = ServiceAnswers.Stale, current = (object?)null, opening = Opening });
                return (false, 0, SessionGate.Changed);
            }
            Sent.Add(row + " " + args);
            bool replace = exp.TryGetProperty("replace", out JsonElement rep) && rep.ValueKind == JsonValueKind.True;
            object status = new { name = "completed" };
            (string Code, string Words)? refused = null;
            bool exists = false;
            ulong id = 0;
            if (row == MacroFiles.ExportRow)
            {
                string dest = given.GetProperty("destination").GetString()!;
                if (FailExport) refused = ("PS1:io.write_failed", "disk is full");
                else if (Existing.Contains(dest) && !replace) { refused = (ServiceAnswers.Confirm, "file already exists"); exists = true; }
                else { live[id = ++job] = (row, command, given); status = new { name = "running", job }; }
            }
            else if (row == MacroFiles.CheckRow)
            {
                live[id = ++job] = (row, command, given); status = new { name = "running", job };
            }
            else if (row == MacroFiles.ImportRow)
            {
                DuringImport?.Invoke();
                Imported++;
                workspace++;
            }
            else throw new Exception("unexpected row " + row);
            if (refused is { } no) status = new { name = "refused", error = new { code = no.Code, detail = no.Words } };
            var answer = new Dictionary<string, object?> { ["command"] = command, ["request"] = "r", ["status"] = status, ["opening"] = Opening };
            if (exists) answer["exists"] = true;
            Answer = JsonSerializer.Serialize(answer);
            if (id == 0) Tells(session.Did(row, refused == null ? "step" : null, outcome: refused == null ? "committed" : "refused", args: given, code: refused?.Code, message: refused?.Words), command, changed: row == MacroFiles.ImportRow && refused == null ? "workspace" : null);
            return (true, id, null);
        }
        public (bool, bool, string?) Cancel(SessionJob stopped) => (true, true, null);
        public string? Recover() => null;
        public void SettleKeys() { }
        public void Read() { foreach (string r in receipts.ToArray()) { receipts.Remove(r); Feed.Take(r); } Feed.Jobs.Take(K2P1Jobs(live.Select(o => K2P1Job("session", (int)o.Key, o.Value.Row)).ToArray())); }
        string? IServiceHost.Prepare() { Read(); return null; }
        (bool, string, string) IServiceHost.Services() => (true, """{"version":1,"services":{"documents":null,"modules":null,"provenance":null,"recording":null,"views":null}}""", "");
        (bool, string, string) IServiceHost.OpenFolder(string folder) => (true, """{"version":1,"folder":"macros"}""", "");
        (bool, string, string) IServiceHost.Documents() => (true, JsonSerializer.Serialize(new { version = 1, session = "s", epoch = openings, folders = new[] { "macros" }, session_file = "session.c600log", active = (string?)null, documents = Array.Empty<object>(), drafts = new { back = Array.Empty<string>(), kept = Array.Empty<string>() }, moved = Array.Empty<string>(), recordings = Array.Empty<object>(), opening = Opening }), "");
        (bool, string, string) IServiceHost.Document(string id) => (false, "", "none");
        (bool, string, string) IServiceHost.DocumentFile(string id) => (false, "", "none");
        (bool, string, string) IServiceHost.Choose(string expect, string digest, string version) => (false, "", "none");
        (bool, string, string) IServiceHost.Edit(string expect, string contents) => (false, "", "none");
        (bool, string, string) IServiceHost.Views() => (true, """{"version":1,"views":[]}""", "");
        (bool, string, string) IServiceHost.Result(string command, string request, string digest) => results.FirstOrDefault(o => "d" + o.Key == digest) is { Value: { } value } ? (true, JsonSerializer.Serialize(value), "") : (false, "", "no such result");
        SentCall IServiceHost.Send(string row, string args, UserEvent? asked, string expect) => Gate.Send(row, args, asked, expect);
    }

    private static JsonObject K2MfCheckJson(string sha, bool passed, params JsonObject[] macros) => new()
    {
        ["file"] = "macros/a.c600macros",
        ["format"] = "c600-macro-set",
        ["sha256"] = sha,
        ["check"] = "1:1",
        ["library"] = new string('b', 64),
        ["passed"] = passed,
        ["problems"] = passed ? new JsonArray() : new JsonArray(new JsonObject { ["at"] = "macros/a.c600macros", ["code"] = "PS1:input.format_invalid", ["message"] = "damaged" }),
        ["macros"] = new JsonArray(macros),
    };

    private static JsonObject K2MfRow(string name, string action = "new", long turns = 2, string who = "own", string? import = null, string? problem = null)
    {
        var row = new JsonObject { ["action"] = action, ["name"] = name };
        if (action != "damaged")
        {
            row["turns"] = turns; row["who"] = who; row["note"] = ""; row["tile"] = null;
            row["effect"] = new JsonObject { ["moved_pieces"] = 4 };
            row["problem"] = null;
            if (import != null) row["import"] = import;
        }
        else row["problem"] = new JsonObject { ["code"] = "PS1:input.digest_mismatch", ["message"] = problem ?? "bad digest" };
        return row;
    }

    private static SolveMacro K2MfMacro(string name, long version = 1, SolveMacroOrigin? origin = null, string? import = null) =>
        new("macro/" + name, version, name, $"{{\"record\":\"macro/{name}\",\"version\":{version}}}", new("full", 2, "lit"), null, origin, null, null, "", null, false);

    // Never 1: The sheet shows the check of another file, of the solve before, or of a library that has changed since, and its button imports.
    private static void K2MfNever1OtherFileSolveOrChangedLibraryCannotImport()
    {
        // (a) Another file: check #1 is superseded by check #2; late completion of #1 must not replace #2 or show #1.
        var host = new K2MfHost();
        host.CheckResults["macros/one.c600macros"] = K2MfCheckJson(new string('1', 64), true, K2MfRow("first"));
        host.CheckResults["macros/two.c600macros"] = K2MfCheckJson(new string('2', 64), true, K2MfRow("second"));
        Equal(host.Run(MacroFiles.CheckRow, "macros/one.c600macros"), null, "check one");
        ulong job1 = host.LastJob;
        host.End(job1);
        Check(host.Macros.Shown != null && host.Macros.Shown.File == "macros/one.c600macros", "first check did not open");
        Equal(host.Run(MacroFiles.CheckRow, "macros/two.c600macros"), null, "check two");
        Check(host.Macros.Shown == null, "sheet still shows first file while checking second");
        host.End(host.LastJob);
        Check(host.Macros.Shown != null && host.Macros.Shown.File == "macros/two.c600macros", "second check did not open");
        // Late check #1 arriving after check #2 started must be ignored.
        var lateCheck = MacroFiles.ReadCheck(JsonDocument.Parse(host.CheckResults["macros/one.c600macros"].ToJsonString()).RootElement, host.Opening, host.Feed.Last?.Moment);
        Check(lateCheck != null, "ReadCheck returned null");
        Check(!host.Macros.TakeCheck(job1, lateCheck!), "stale check of earlier file was accepted");
        Equal(host.Macros.Shown!.File, "macros/two.c600macros", "sheet switched back to earlier file");

        // (b) Solve before: switching solves closes the sheet and refuses import.
        host.Switch();
        Check(host.Macros.Shown == null, "sheet kept check of earlier solve");
        Check(host.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet) != null, "imported after solve switch");
        Equal(host.Imported, 0, "import ran after solve switch");

        // (c) Library changed since check: invalidates the check and refuses import.
        host.Run(MacroFiles.CheckRow, "macros/two.c600macros"); host.Ends();
        Check(host.Macros.Shown != null, "check before library change");
        host.ChangeLibrary();
        Check(host.Macros.Shown == null || host.Macros.ImportReason() != null, "check still importable after library changed");
        Check(host.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet) != null, "imported after library changed");
        Equal(host.Imported, 0, "import ran after library changed");
    }

    // Never 2: An import without the solver's yes, or twice by a double press; a second yes while the first runs.
    private static void K2MfNever2NoImportWithoutYesOrTwiceOrWhileRunning()
    {
        var host = new K2MfHost();
        host.CheckResults["macros/a.c600macros"] = K2MfCheckJson(new string('3', 64), true, K2MfRow("alpha"));
        host.Run(MacroFiles.CheckRow, "macros/a.c600macros"); host.Ends();
        Check(host.Macros.Shown != null, "check did not open");

        // Without the solver's sheet press: script (null), palette, key, even palette with Confirms=true must be refused.
        foreach (UserEvent? bad in new UserEvent?[] { null, UserEvent.Click("palette"), UserEvent.Key("Enter"), UserEvent.Click("palette") with { Confirms = true } })
        {
            host.Services.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, bad);
            Equal(host.Imported, 0, "imported without sheet yes: " + bad);
            Check(host.Said[^1].Contains(MacroFiles.SolversOwn, StringComparison.Ordinal), "missing refusal for: " + bad);
        }
        Check(host.Macros.Shown != null, "refused non-sheet press dropped the open sheet");

        // Second yes while first runs (re-entrant during InvokeOn) + double press after: must import exactly once.
        bool reentered = false;
        host.DuringImport = () => { if (!reentered) { reentered = true; host.Services.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet); } };
        Equal(host.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet), null, "first sheet yes failed");
        Check(reentered, "re-entrant press did not run");
        Equal(host.Imported, 1, "second yes while first ran imported twice");
        Check(host.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet) != null, "double press was not refused");
        Equal(host.Imported, 1, "double press imported twice");
    }

    // Never 3: An imported macro stands anywhere without its label; an own one with it.
    private static void K2MfNever3ImportedLabelEverywhereAndNeverOnOwn()
    {
        // (a) Preview: HostWord.Read
        string PreviewJson(string? import, string originKind = "macro")
        {
            var effect = new JsonObject
            {
                ["preview"] = 9, ["moved"] = new JsonObject { ["pieces"] = 2, ["orbits"] = new JsonArray() },
                ["protected"] = new JsonArray(), ["conflicts"] = new JsonArray(),
                ["origin"] = new JsonObject { ["kind"] = originKind }, ["source"] = null,
            };
            if (import != null) effect["import"] = import;
            return new JsonObject
            {
                ["stale"] = false,
                ["value"] = new JsonObject { ["id"] = 9, ["steps"] = 2, ["post"] = "st" },
                ["effect"] = effect,
            }.ToJsonString();
        }
        HostWord wholePrev = HostWord.Read(PreviewJson("whole"), 9)!;
        HostWord partsPrev = HostWord.Read(PreviewJson("parts", "typed"), 9)!;
        HostWord ownPrev = HostWord.Read(PreviewJson(null, "typed"), 9)!;
        HostWord unkPrev = HostWord.Read(PreviewJson("alien", "macro"), 9)!;
        Check(wholePrev.Source.Contains("imported", StringComparison.Ordinal) && !wholePrev.Source.Contains("partly", StringComparison.Ordinal), "preview whole: " + wholePrev.Source);
        Check(partsPrev.Source.Contains("partly imported", StringComparison.Ordinal), "preview parts: " + partsPrev.Source);
        Check(!ownPrev.Source.Contains("imported", StringComparison.OrdinalIgnoreCase), "own preview carries imported label: " + ownPrev.Source);
        Check(unkPrev.Source.Contains("source unknown", StringComparison.Ordinal), "preview unknown import: " + unkPrev.Source);

        // (b) History: SolveRequests.History + SolveHistoryWords.Detail
        SolveEntry MakeEntry(string? import)
        {
            var entry = new JsonObject
            {
                ["entry"] = 5, ["class"] = "word", ["row"] = "operation.execute", ["state"] = "applied", ["ended_by"] = null,
                ["letters"] = 2, ["utc"] = "2026-12-28T10:00:00Z", ["origin"] = new JsonObject { ["kind"] = "macro", ["record"] = "macro/m", ["version"] = 1 },
                ["witness"] = null, ["partial"] = null, ["actions"] = new JsonObject(),
            };
            if (import != null) entry["import"] = import;
            var moment = new SolveMoment("o1", "s", 1, "id", "jumble_off", "e5", 5, 1, 0, "d");
            var page = new JsonObject
            {
                ["version"] = 1, ["request"] = JsonNode.Parse(SolveRequests.History(false, 10).Json), ["opening"] = "o1",
                ["revision"] = JsonNode.Parse(moment.Revision()), ["reading"] = "1", ["refused"] = null,
                ["value"] = new JsonObject
                {
                    ["entries"] = new JsonArray(entry), ["next"] = null, ["rollback"] = null, ["unrecorded"] = null,
                    ["head"] = new JsonObject { ["entry"] = 5, ["inside"] = null, ["undo"] = new JsonObject { ["unavailable"] = "no" }, ["redo"] = new JsonObject { ["unavailable"] = "no" }, ["start"] = new JsonObject { ["unavailable"] = "no" } },
                },
            };
            return ((SolveTold<SolveHistoryPage>)SolveRequests.History(false, 10).Read(page.ToJsonString(), moment)).Value.Entries[0];
        }
        string hWhole = SolveHistoryWords.Detail(MakeEntry("whole"), TimeZoneInfo.Utc);
        string hParts = SolveHistoryWords.Detail(MakeEntry("parts"), TimeZoneInfo.Utc);
        string hOwn = SolveHistoryWords.Detail(MakeEntry(null), TimeZoneInfo.Utc);
        string hUnk = SolveHistoryWords.Detail(MakeEntry("mystery"), TimeZoneInfo.Utc);
        Check(hWhole.Contains("imported", StringComparison.Ordinal) && !hWhole.Contains("partly", StringComparison.Ordinal), "history whole: " + hWhole);
        Check(hParts.Contains("partly imported", StringComparison.Ordinal), "history parts: " + hParts);
        Check(!hOwn.Contains("imported", StringComparison.OrdinalIgnoreCase), "own history carries imported label: " + hOwn);
        Check(hUnk.Contains("source unknown", StringComparison.Ordinal), "history unknown: " + hUnk);

        // (c) Library: SolveRequests.Library + SolveMacroWords.Detail
        SolveMacro MakeLibMacro(string kind, string? originImport, string? rowImport = null)
        {
            var origin = new JsonObject { ["kind"] = kind, ["phase"] = null, ["entries"] = null, ["label"] = null };
            if (originImport != null) origin["import"] = originImport;
            var mac = new JsonObject
            {
                ["reference"] = new JsonObject { ["record"] = "macro/x", ["version"] = 1 }, ["name"] = "x",
                ["word"] = new JsonObject { ["alphabet"] = "full", ["length"] = 2, ["literal"] = "l" },
                ["refusal"] = null, ["origin"] = origin, ["saved"] = "2026-12-28T10:00:00Z", ["ways"] = new JsonArray(),
                ["tile"] = null, ["note"] = "", ["sockets"] = new JsonArray(), ["effect"] = null, ["pending"] = false,
            };
            if (rowImport != null) mac["import"] = rowImport;
            var moment = new SolveMoment("o1", "s", 1, "id", "jumble_off", "e1", 1, 1, 0, "d");
            var page = new JsonObject
            {
                ["version"] = 1, ["request"] = JsonNode.Parse(SolveRequests.Library(10).Json), ["opening"] = "o1",
                ["revision"] = JsonNode.Parse(moment.Revision()), ["reading"] = "1", ["refused"] = null,
                ["value"] = new JsonObject { ["macros"] = new JsonArray(mac), ["next"] = null },
            };
            return ((SolveTold<SolveLibraryPage>)SolveRequests.Library(10).Read(page.ToJsonString(), moment)).Value.Macros[0];
        }
        string lWhole = SolveMacroWords.Detail(MakeLibMacro("imported", "whole"), null, TimeZoneInfo.Utc);
        string lParts = SolveMacroWords.Detail(MakeLibMacro("phase", "parts"), null, TimeZoneInfo.Utc);
        string lRow = SolveMacroWords.Detail(MakeLibMacro("typed", null, "whole"), null, TimeZoneInfo.Utc);
        string lOwn = SolveMacroWords.Detail(MakeLibMacro("typed", null), null, TimeZoneInfo.Utc);
        string lUnk = SolveMacroWords.Detail(MakeLibMacro("typed", "weird"), null, TimeZoneInfo.Utc);
        Check(lWhole.Contains("imported", StringComparison.Ordinal) && !lWhole.Contains("partly", StringComparison.Ordinal), "library whole: " + lWhole);
        Check(lParts.Contains("partly imported", StringComparison.Ordinal), "library parts: " + lParts);
        Check(lRow.Contains("imported", StringComparison.Ordinal), "library row import: " + lRow);
        Check(!lOwn.Contains("imported", StringComparison.OrdinalIgnoreCase), "own library macro carries imported label: " + lOwn);
        Check(lUnk.Contains("source unknown", StringComparison.Ordinal), "library unknown: " + lUnk);

        // (d) Check sheet row: MacroFiles.WhoLabel
        Check(MacroFiles.WhoLabel("imported", "whole").Contains("imported", StringComparison.Ordinal), "who imported");
        Check(MacroFiles.WhoLabel("own", "parts").Contains("partly imported", StringComparison.Ordinal), "who parts");
        Check(!MacroFiles.WhoLabel("own", null).Contains("imported", StringComparison.OrdinalIgnoreCase), "who own");
        Check(MacroFiles.WhoLabel("unknown", null).Contains("source unknown", StringComparison.Ordinal), "who unknown");
        Check(MacroFiles.WhoLabel("own", "bad").Contains("source unknown", StringComparison.Ordinal), "who unknown import");
    }

    // Never 4: A file that is there is replaced without the question; a failed export says nothing.
    private static void K2MfNever4ExistingFileAsksAndFailedExportSaysWhy()
    {
        var host = new K2MfHost();
        host.ExportList.Add(K2MfMacro("alpha", 1));
        host.Existing.Add("macros/pack.c600macros");
        Equal(host.Run(MacroFiles.ExportRow, "macros/pack.c600macros"), null, "export onto existing file");
        Check(host.Services.Asks, "existing file did not raise replace question");
        Replacing? question = host.Services.TakeQuestion();
        Check(question != null && question.Row == MacroFiles.ExportRow && question.File == "macros/pack.c600macros", "wrong replace question");
        // Only after solver's Replace does it resend with replace:true and succeed.
        int saidBefore = host.Said.Count;
        host.Services.Replace(question!, UserEvent.Click("replace file"));
        host.Ends();
        Check(host.Said.Skip(saidBefore).Any(line => line.Contains("pack.c600macros", StringComparison.Ordinal)), "replaced export said nothing");

        // Sync failed export says why (never silent).
        host.FailExport = true;
        saidBefore = host.Said.Count;
        host.Run(MacroFiles.ExportRow, "macros/fail1.c600macros");
        Check(host.Said.Skip(saidBefore).Any(line => line.Contains("disk is full", StringComparison.Ordinal)), "sync failed export said nothing");

        // Async failed export says why (never silent).
        host.FailExport = false; host.FailExportAsync = true;
        saidBefore = host.Said.Count;
        host.Run(MacroFiles.ExportRow, "macros/fail2.c600macros");
        host.Ends();
        Check(host.Said.Skip(saidBefore).Any(line => line.Contains("disk full", StringComparison.Ordinal)), "async failed export said nothing");
    }

    // Never 5: A path, or a name out of the file, is taken as markup or breaks a row: 200 characters, line breaks, right-to-left marks.
    private static void K2MfNever5UntrustedPathAndNameAreSafeSingleLine()
    {
        string evil = "[b]" + new string('A', 200) + "\r\nline2\t\u202E\u200F\u2067\u061Cend";
        string safe = MacroFiles.SafeText(evil);
        Check(safe.Length <= 81, "200-char name was not bounded: len=" + safe.Length);
        Check(!safe.Contains('\n') && !safe.Contains('\r') && !safe.Contains('\t'), "line break survived in SafeText");
        foreach (char bidi in new[] { '\u200E', '\u200F', '\u202A', '\u202B', '\u202C', '\u202D', '\u202E', '\u2066', '\u2067', '\u2068', '\u2069', '\u061C' })
            Check(!safe.Contains(bidi), $"bidi char U+{(int)bidi:X4} survived in SafeText");
        // Sheet must never use RichTextLabel (markup parsing) and must sanitize paths and names via SafeText.
        string sheet = Repo("tools/looklab/app/Chrome/Ui/MacroFilesSheet.cs");
        Check(!sheet.Contains("RichTextLabel", StringComparison.Ordinal), "MacroFilesSheet uses RichTextLabel");
        Check(sheet.Contains("MacroFiles.SafeText(", StringComparison.Ordinal), "MacroFilesSheet does not sanitize text");
    }

    // Never 6: A list of 1,000 macros makes a row for each one at once.
    private static void K2MfNever6ThousandMacrosBuildOnlyVisibleRows()
    {
        var (first, count) = MacroFiles.VisibleRange(1000, 28, 0, 280);
        Check(first == 0 && count > 0 && count < 30, $"1,000 macros built {count} rows at once");
        var (midFirst, midCount) = MacroFiles.VisibleRange(1000, 28, 14000, 280);
        Check(midFirst > 400 && midCount > 0 && midCount < 30, $"scrolled 1,000 macros built {midCount} rows");
        string sheet = Repo("tools/looklab/app/Chrome/Ui/MacroFilesSheet.cs");
        Check(sheet.Contains("MacroFiles.VisibleRange(", StringComparison.Ordinal) || sheet.Contains("VirtualRows.Range(", StringComparison.Ordinal), "MacroFilesSheet does not virtualize rows");
        Check(sheet.Contains("RowsAbove", StringComparison.Ordinal) && sheet.Contains("RowsBelow", StringComparison.Ordinal), "MacroFilesSheet lacks virtualization spacers");
    }

    // Feature checks: export marks, conflict resolution (leave_out & rename), Jumble-on refusal in engine words.
    private static void K2MfExportMarksConflictsAndJumbleOn()
    {
        // Export marks: three marked rows go out; with nothing marked the selected macro goes out.
        K2MacHost libHost = K2MacHolds(("one", 1, 2), ("two", 1, 3), ("three", 1, 4), ("four", 1, 5));
        libHost.Chosen = ("two", 1); SolveMacros lib = K2MacOpen(libHost);
        Sequence(lib.ExportTargets().Macros.Select(m => m.Name), new[] { "two" }, "unmarked fallback to selected");
        lib.ToggleMark("macro/one"); lib.ToggleMark("macro/three"); lib.ToggleMark("macro/four");
        Equal(lib.MarkedCount, 3, "three marked");
        Sequence(lib.ExportTargets().Macros.Select(m => m.Name), new[] { "four", "one", "three" }, "marked export targets");
        lib.ToggleMark("macro/one"); Equal(lib.MarkedCount, 2, "unmark one");

        // Conflict resolution: Import stays off until every conflict is left out or renamed to a valid non-colliding name.
        var host = new K2MfHost();
        host.CheckResults["macros/mix.c600macros"] = K2MfCheckJson(new string('4', 64), true,
            K2MfRow("alpha", "new"), K2MfRow("beta", "conflict"), K2MfRow("gamma", "same"));
        host.Run(MacroFiles.CheckRow, "macros/mix.c600macros"); host.Ends();
        Check(host.Macros.ImportReason() != null, "unresolved conflict allowed import");
        // Rename to colliding name still refused.
        host.Macros.SetRename("beta", "alpha");
        Check(host.Macros.ImportReason() != null, "colliding rename allowed import");
        // Rename to valid unique name enables import.
        host.Macros.SetRename("beta", "beta_in");
        Equal(host.Macros.ImportReason(), null, "valid rename did not enable import");
        // Leave out also enables import.
        host.Macros.ToggleLeaveOut("beta");
        Equal(host.Macros.ImportReason(), null, "leave out did not enable import");
        Equal(host.Run(MacroFiles.ImportRow, MacroFiles.ConfirmWord, K2MfSheet), null, "resolved import failed");
        Check(host.Sent[^1].Contains("\"leave_out\":[\"beta\"]", StringComparison.Ordinal), "import args missing leave_out: " + host.Sent[^1]);

        // Jumble on: both Export and Import refuse in the engine's exact words.
        host.Mode(true);
        Equal(host.Services.Reason(MacroFiles.ExportRow, null), MacroFiles.JumbleOn, "export with Jumble on");
        Equal(host.Services.Reason(MacroFiles.ImportRow, null), MacroFiles.JumbleOn, "import with Jumble on");
    }
}
