using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2, gap 16, the research window on the real archive. What must never happen, each with its test: a sample answer in a live
// window or a live one in the sample; an answer of an earlier state, another folder or a closed session as the present one;
// anything of research through the solving session; a wait in the frame, or a failed opening without another try; a place of
// the user's disk in the pane or in a line; a result that is offered to the solve. The host's answers are its own:
// renderer/bridge/editor/tests/research_answers.rs wrote the file. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ResearchTests() => new (string, Action)[]
    {
        ("K2ResearchTheSampleAndTheLiveNeverMix", K2ResearchTheSampleAndTheLiveNeverMix),
        ("K2ResearchAnEarlierStateSaysSo", K2ResearchAnEarlierStateSaysSo),
        ("K2ResearchNothingOfAClosedSessionComesBack", K2ResearchNothingOfAClosedSessionComesBack),
        ("K2ResearchIsNoPartOfTheSolve", K2ResearchIsNoPartOfTheSolve),
        ("K2ResearchAFrameWaitsForNothing", K2ResearchAFrameWaitsForNothing),
        ("K2ResearchAFailedOpeningCanBeTriedAgain", K2ResearchAFailedOpeningCanBeTriedAgain),
        ("K2ResearchNoPlaceOfTheDiskIsShown", K2ResearchNoPlaceOfTheDiskIsShown),
        ("K2ResearchOffersTheSolveNothing", K2ResearchOffersTheSolveNothing),
        ("K2ResearchTheElevenRowsGoOutAsTheHostTakesThem", K2ResearchTheElevenRowsGoOutAsTheHostTakesThem),
        ("K2ResearchARunIsShownStoppedAndReadAgain", K2ResearchARunIsShownStoppedAndReadAgain),
        ("K2ResearchAFirstImportFindsTheArchivesNames", K2ResearchAFirstImportFindsTheArchivesNames),
        ("K2ResearchWhatStandsInABoxIsTheValue", K2ResearchWhatStandsInABoxIsTheValue),
        ("K2ResearchALastFolderThatIsGoneSaysSo", K2ResearchALastFolderThatIsGoneSaysSo),
        ("K2ResearchWhatADialogAskedTooLateIsSaid", K2ResearchWhatADialogAskedTooLateIsSaid),
        ("K2ResearchABusyHostIsAskedMoreSlowly", K2ResearchABusyHostIsAskedMoreSlowly),
    };

    private const string ResearchR01 = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
    private const string ResearchClaimR01 = ResearchModel.ClaimRef + "15/macro:" + ResearchR01 + "#", ResearchHome = @"C:\Users\Ada O'Neil\";
    private static JsonObject ResearchCases() => JsonNode.Parse(Read("tests/host_research_answers.json"))!.AsObject();

    // The recorded host: a row ends with the case that Reads names for it, once Ends lets it. The state of the session is
    // the recorded opening's with the names of a revision and of the data that a test sets. As in the host, the inventory is
    // empty until an import has ended (Imported), a manifest that is granted lists its names, and an import counts by them.
    private sealed class ResearchPlay : IResearchHost
    {
        public readonly JsonObject Cases = ResearchCases();
        public readonly List<string> Calls = new();
        public readonly List<(string Row, string Args)> Sent = new();
        public readonly Dictionary<string, string> Reads = new()
        {
            [ResearchRows.Claims] = "claims, ready", [ResearchRows.Records] = "inventory", [ResearchRows.Runs] = "runs, checked", [ResearchRows.Obligations] = "obligations",
            [ResearchDesk.Import] = "import", [ResearchDesk.Word] = "word", [ResearchRows.CheckRun] = "check", [ResearchRows.CheckReport] = "report", [ResearchRows.Reproduce] = "reproduced",
            [ResearchRows.Save] = "export", [ResearchRows.ExportObligation] = "export",
        };
        public string Opening = "open", Data = "data 1", Off = "";
        public string? Refuses, Code;
        public bool Ends = true, Files = true, Imported, Lane, Again;
        public bool? Holds = true;
        public bool Occupied;
        public int Live;
        private readonly JsonObject grants = new();
        private readonly Dictionary<string, string> rows = new();
        private readonly HashSet<string> stopped = new();
        private ulong job = 200;

        private ResearchReply Told(string call, JsonNode? answer) { Calls.Add(call); return new(answer!.ToJsonString(), null); }
        public string[] Lists => Cases["manifest, granted"]!["lists"]!.AsArray().Select(n => (string)n!).ToArray();
        public bool? Session(string folder) => Holds;
        public ResearchReply Open(string folder, bool again) { Again = again; return Refuses is { } why ? new(null, why) : Told("open", new JsonObject { ["job"] = ++job }); }
        public ResearchReply Close() { Check(Live == 0, "the close waits for a job"); return Told("close", new JsonObject()); }
        public ResearchReply Cancel(ulong of) { stopped.Add("c" + of); return Told("cancel " + of, new JsonObject()); }

        public ResearchReply Grant(string name, string path, bool write)
        {
            grants[name] = new JsonObject { ["job"] = ++job, ["name"] = name, ["state"] = "loading", ["sha256"] = write ? null : new string('a', 64) };
            if (path.EndsWith("MANIFEST.json", StringComparison.Ordinal)) grants[name]!["lists"] = Cases["manifest, granted"]!["lists"]!.DeepClone();
            Data = "data " + job;
            return Told("grant " + name, new JsonObject { ["job"] = job });
        }

        public ResearchReply Palette()
        {
            JsonNode palette = Cases["palette"]!.DeepClone();
            foreach (JsonNode? entry in palette["entries"]!.AsArray().Where(e => (string)e!["row"]! == Off)) { entry!["available"] = false; entry["code"] = Code; }
            return Told("palette", palette);
        }

        public ResearchReply Invoke(string row, string args)
        {
            if (Lane) { Calls.Add("invoke " + row); return new(null, "KN7:busy.lane_full: a job runs"); }
            Sent.Add((row, args)); rows["c" + ++job] = row;
            return Told("invoke " + row, new JsonObject { ["command"] = "c" + job, ["request"] = "r", ["job"] = job });
        }

        public ResearchReply Read(string command, string request)
        {
            string row = rows[command], ended = row == ResearchRows.Records && !Imported ? "inventory, empty" : Reads[row];
            JsonNode reading = Cases[stopped.Contains(command) ? "import, stopped" : Ends ? ended : "claims, stale"]!.DeepClone();
            if (!Ends && !stopped.Contains(command)) reading["state"] = "loading";
            else if (Occupied) { reading["state"] = "busy"; reading["code"] = "KN7:busy.lane_full"; reading["answer"] = null; }
            else if (ended == "import")
            {
                string[] members = JsonNode.Parse(Sent.Last(s => s.Row == row).Args)!["members"]!.AsArray().Select(n => (string)n!).ToArray();
                JsonNode totals = reading["answer"]!["answer"]!["totals"]!; int present = members.Intersect(Lists).Count();
                (totals["present"], totals["missing"], totals["unlisted"], Imported) = (present, Lists.Length - present, members.Length - present, true);
            }
            reading["current_research"] = Data; reading["current_revision"] = Cases["open"]!["revision"]!.DeepClone();
            return Told("read " + command, reading);
        }

        public ResearchReply Status()
        {
            JsonNode status = Cases[Opening]!.DeepClone();
            if (Files) foreach (var (_, grant) in grants) grant!["state"] = "ready";
            status["grants"] = grants.DeepClone(); status["live_jobs"] = Live;
            if (Opening == "open") status["research"] = Data;
            return Told("status", status);
        }
    }

    private sealed class ResearchWindow
    {
        public readonly ResearchPlay Host = new();
        public readonly List<string> Said = new(), Copied = new();
        public readonly ResearchDesk Desk;
        public double Now;
        public ResearchWindow() => Desk = new ResearchDesk(Host, (words, _) => Said.Add(words), Copied.Add);
        public LiveResearch Model => Desk.Model ?? throw new InvalidOperationException("no research is open: " + Desk.Why);
        public ResearchWindow Step(int times = 40) { for (int i = 0; i < times; i++) Desk.Step(Now += 1); return this; }
        public ResearchWindow Open() { Desk.Open(ResearchHome + "first", false); return Step(); }
        public void Run(string row, string? argument, bool done = true) { var told = Model.Execute(row, argument); Equal(told.Done, done, row + " " + argument + ": " + told.Words); Said.Add(told.Words); }
        public IEnumerable<ResearchControl> Controls() => Model.Lines().SelectMany(line => Model.Controls(line));

        // Every word that the pane draws and every line that was said, for each tab with its first row open.
        public string Screen()
        {
            var words = new List<string>(Said) { Desk.Line };
            words.AddRange(Desk.Controls().SelectMany(c => new[] { c.Label, c.Tip, c.Why ?? "" }));
            if (Desk.Model is not { } model) return string.Join("\n", words);
            words.AddRange(new[] { model.HeadLine(), model.TransferLine() });
            words.AddRange(model.Lines().SelectMany(l => new[] { l.Text, l.Verdict ?? "" }.Concat(model.Controls(l).SelectMany(c => new[] { c.Label, c.Why ?? "", c.Value ?? "", c.Hint ?? "" }))));
            return string.Join("\n", words);
        }

        public string Everything()
        {
            string all = Screen();
            foreach (var (tab, row) in ResearchRows.Tabs)
            {
                Model.Execute(row, null); Step();
                if (Model.Lines().FirstOrDefault(l => l.Kind == ResearchLineKind.Row)?.Ref is { } first && Model.Open != first) Model.Execute(ResearchRows.Open, first);
                Equal(Model.Tab, tab); all += "\n" + Screen();
            }
            return all;
        }
    }

    // Never 1.
    private static void K2ResearchTheSampleAndTheLiveNeverMix()
    {
        var window = new ResearchWindow().Open(); window.Host.Imported = true;
        string all = window.Everything();
        Check(!Regex.IsMatch(all, "synthetic|sample|evidence:|seed|budget", RegexOptions.IgnoreCase), "a live window has the sample's words: " + Regex.Match(all, ".*(synthetic|sample|evidence:|seed|budget).*", RegexOptions.IgnoreCase));
        foreach (string draft in ResearchRows.Drafts.Append(ResearchRows.Name))
        {
            Check(!ResearchDesk.Handles(draft, "x") && window.Controls().All(c => c.Row != draft), draft + " is offered live and the host has no such row");
            window.Run(draft, ResearchClaimR01, false);
        }
        ResearchModel sample = ResearchSample();
        Check(!sample.Live && sample.HeadLine().Contains("evidence: synthetic") && sample.Lines().Count > 0, "the sample does not say what it is");
        sample.Execute(ResearchRows.Runs, null);
        Check(sample.Lines().Any(l => l.Kind == ResearchLineKind.Declare) && sample.Lines().All(l => !l.Text.StartsWith("Files", StringComparison.Ordinal)), "the sample's Runs tab changed");
        // The adapter makes the live window only where no sample is.
        string adapter = System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "renderer/shell/project/ShellAdapters.Research.cs"));
        Check(adapter.Contains("if (ShellChrome.SampleOn ||"), "sample mode gets the live window");
        foreach (string file in new[] { "renderer/shell/project/ResearchLive.cs", "tools/looklab/app/Chrome/Model/ResearchReadings.cs" })
            Check(!System.IO.File.ReadAllText(System.IO.Path.Combine(Root, file)).Contains("SampleResearch"), file + " reads the sample");
    }

    // Never 2, the state: what was read before the session moved says so until it is read again, by one control.
    private static void K2ResearchAnEarlierStateSaysSo()
    {
        var window = new ResearchWindow().Open(); LiveResearch model = window.Model;
        Equal(model.AnswerLine(), "current"); int claims = model.Claims.Count; Check(claims > 0, "no claims were read");
        Check(window.Desk.Controls().All(c => c.Action != ResearchDesk.AgainAction), "a present answer has the control that reads it again");
        window.Run(ResearchRows.Open, ResearchClaimR01); window.Run(ResearchDesk.Word, ResearchClaimR01); window.Step();
        window.Desk.Add(new[] { ResearchHome + "x.json" }); window.Step();
        Equal(model.AnswerLine(), ResearchWords.Earlier); Equal(model.Claims.Count, claims, "the earlier answer left the screen");
        Check(model.HeadLine().Contains(ResearchWords.Earlier) && model.Lines().Any(l => l.Text == ResearchWords.Earlier + ":"), "an earlier word or count stands as the present one");
        window.Run(ResearchRows.Copy, ResearchClaimR01); Check(window.Copied[^1].EndsWith(ResearchWords.Earlier, StringComparison.Ordinal), "a copy of an earlier answer does not say so");
        Equal(window.Desk.Controls().Count(c => c.Action == ResearchDesk.AgainAction), 1, "the controls that read again");
        // While the new answer is on its way the earlier one stays, and stays marked.
        window.Host.Ends = false; window.Desk.Read(ResearchRows.Claims); window.Step(3);
        Equal(model.AnswerLine(), ResearchWords.Earlier + " · reading");
        window.Host.Ends = true; window.Step(); Equal(model.AnswerLine(), "current");
        // An answer that the host itself calls stale is not a present one either.
        window.Host.Reads[ResearchRows.Claims] = "claims, stale"; window.Desk.Read(ResearchRows.Claims); window.Step(); Equal(model.AnswerLine(), ResearchWords.Earlier);
        // A list that was never read says that, and no count of nothing.
        window.Host.Ends = false; window.Run(ResearchRows.Runs, null); Equal(model.HeadLine(), "reading"); Equal(model.Nothing, "");
        // A reading that fails leaves the earlier one marked, with the reason.
        window.Host.Reads[ResearchRows.Claims] = "import, not granted"; window.Host.Ends = true; window.Step(); window.Run(ResearchRows.Claims, null); window.Step();
        Check(model.AnswerLine().StartsWith(ResearchWords.Earlier + " · not read: ", StringComparison.Ordinal) && model.Claims.Count > 0, model.AnswerLine());
    }

    // Never 2, the session: a closed one's answers do not come back, in the pane or in the next folder's.
    private static void K2ResearchNothingOfAClosedSessionComesBack()
    {
        var window = new ResearchWindow().Open(); LiveResearch first = window.Model;
        window.Host.Ends = false; window.Run(ResearchRows.Runs, null); window.Step(2);
        int changes = 0; window.Host.Live = 1; window.Desk.Close();
        Equal(window.Desk.Model, null, "the pane keeps a closed session"); Equal(window.Desk.Line, "closing");
        first.Changed += () => changes++;
        window.Host.Calls.Clear(); window.Step(3);
        Check(window.Host.Calls.All(c => c == "status"), "a closing session is read: " + string.Join(", ", window.Host.Calls));
        window.Host.Ends = true; window.Host.Live = 0; window.Step(3);
        Equal(window.Desk.Phase, DeskPhase.Closed); Equal(changes, 0, "an answer after the close changed the pane"); Equal(first.Runs.Count, 0);
        Equal(window.Desk.Why, null); Check(!window.Said.Any(s => s.Contains("ended")), "a closed session's run is said");
        window.Host.Ends = false; window.Open();
        Check(!ReferenceEquals(window.Model, first) && window.Model.Claims.Count == 0 && window.Desk.Files.Count == 0, "the next session starts with the closed one's answers");
        Equal(window.Model.HeadLine(), "reading");
    }

    // Never 3.
    private static void K2ResearchIsNoPartOfTheSolve()
    {
        string At(string file) => string.Join("\n", System.IO.File.ReadAllLines(System.IO.Path.Combine(Root, "renderer/shell/project", file)).Where(l => !l.TrimStart().StartsWith("//", StringComparison.Ordinal)));
        string live = At("ResearchLive.cs"), adapter = At("ShellAdapters.Research.cs");
        Equal(string.Join(",", Regex.Matches(live, @"_seat\.(\w+)").Select(m => m.Groups[1].Value).Distinct().Order()), "Follow,Frame,Run", "what the live window uses of the seat");
        Equal(string.Join(",", Regex.Matches(live, "_seat.Run\\(\"([^\"]+)\"").Select(m => m.Groups[1].Value)), "workspace.set", "the rows that it runs");
        Equal(string.Join(",", Regex.Matches(adapter, @"seat\.(\w+)").Select(m => m.Groups[1].Value).Distinct().Order()), "Feed,Library", "what the adapter uses of the seat");
        Equal(Regex.Matches(adapter, @"seat\.Feed\.[\w.]+").Select(m => m.Value).Single(), "seat.Feed.Jobs.ResearchEnd");
        Check(Regex.Matches(live, @"_library\.(\w+)").Select(m => m.Groups[1].Value).All(c => c.Contains("Research") || c is "Answer" or "LastError" or "CancelJob"), "a call that is not the research session's");
        // No row of research is the solve's, a commit's or a preview's, so its refusal stops no turn and no preview.
        foreach (string row in ResearchDesk.Rows) Check(!SessionRows.Handles(row) && !Presses.OfPreview(row) && !Presses.OfPicture(row, null), row + " is one of the solve's");
        var closed = new ResearchWindow();
        foreach (string row in ResearchDesk.Rows) Equal(closed.Desk.Unavailable(row), ResearchDesk.NotOpen);
        Equal(closed.Host.Calls.Count, 0, "a refused row reached a host");
        // A commit of the solve is no change of the research.
        var window = new ResearchWindow().Open(); int changes = 0; window.Model.Changed += () => changes++;
        window.Model.Committed(); Equal(changes, 0); Equal(window.Model.AnswerLine(), "current");
    }

    // Never 4: a frame asks once, at most every fifth of a second, and nothing at all while nothing is on its way.
    private static void K2ResearchAFrameWaitsForNothing()
    {
        var window = new ResearchWindow(); ResearchPlay host = window.Host;
        window.Step(); Equal(host.Calls.Count, 0, "a window without research asks the host");
        host.Opening = "loading"; window.Desk.Open(ResearchHome + "first", false);
        for (int frame = 0; frame < 120; frame++) window.Desk.Step(window.Now + frame / 120.0);
        Check(host.Calls.Count is > 1 and <= 7, "an opening is asked for in every frame: " + host.Calls.Count); Equal(window.Desk.Line, "opening first");
        Equal(string.Join(",", window.Desk.Controls().Select(c => c.Label)), "Stop");
        host.Opening = "open"; window.Step(); host.Calls.Clear(); window.Step(); Equal(host.Calls.Count, 0, "an open session at rest is asked: " + string.Join(", ", host.Calls));
        // A row on its way: each look answers at once and nothing ends it but the host.
        host.Ends = false; window.Run(ResearchRows.Runs, null); window.Step(1); host.Calls.Clear(); window.Step(5);
        Equal(string.Join(",", host.Calls.Select(c => c.Split(' ')[0]).Distinct()), "status,read"); Equal(host.Calls.Count, 10);
        Check(Regex.IsMatch(window.Desk.Line, "^first · reading · [0-9]+ s$"), window.Desk.Line);
        // The host's close waits for its worker (Close above fails a test that calls it too early).
        host.Live = 1; window.Desk.Close(); window.Step(5); Check(!host.Calls.Contains("close"), "the close waits in the frame");
        host.Live = 0; window.Step(2); Equal(host.Calls.Count(c => c == "close"), 1);
    }

    // Never 4: the same two ways to open are there after each failure, and the reason.
    private static void K2ResearchAFailedOpeningCanBeTriedAgain()
    {
        var window = new ResearchWindow(); ResearchDesk desk = window.Desk;
        void Tries(string why)
        {
            Equal(desk.Phase, DeskPhase.Closed); Equal(desk.Line, "not open: " + why);
            Check(desk.Controls().Any(c => c.Action == ResearchDesk.OpenAction && c.Why == null), "no way to try again after: " + why);
        }
        window.Host.Refuses = "the customisation overlay is not installed"; desk.Open(ResearchHome + "a", false); Tries("the customisation overlay is not installed");
        window.Host.Refuses = null; window.Host.Opening = "failed"; window.Open(); Tries("the session folder is not empty"); Equal(desk.LastFolder, null, "a folder that did not open is remembered");
        window.Host.Opening = "loading"; desk.Open(ResearchHome + "b", false); desk.Halt(); window.Host.Opening = "closed"; window.Step(); Tries(ResearchDesk.Stopped);
        window.Host.Opening = "open"; string? kept = null; desk.Opened += folder => kept = folder; window.Open();
        Equal(desk.Phase, DeskPhase.Open); Equal(kept, ResearchHome + "first"); desk.Close(); window.Step();
        Equal(string.Join(",", desk.Controls().Select(c => c.Label)), "Open…,Last");
    }

    // Never 5.
    private static void K2ResearchNoPlaceOfTheDiskIsShown()
    {
        var window = new ResearchWindow(); ResearchDesk desk = window.Desk;
        window.Host.Opening = "failed, a file"; desk.Open(ResearchHome + @"sessions\taken\letter.txt", false); window.Step();
        Equal(desk.Line, "not open: `letter.txt` is not a plain folder");
        window.Host.Opening = "open"; window.Open();
        desk.Add(new[] { ResearchHome + "archive/" + ResearchR01.Replace('/', '\\'), ResearchHome + @"archive\private notes\menu.json", ResearchHome + @"letters\y.json" }); window.Step();
        Equal(string.Join(",", desk.Files.Select(f => f.Name)), ResearchR01 + ",private notes/menu.json,y.json", "the names in the archive");
        Equal(string.Join(",", desk.Files.Select(f => f.Shown)), ResearchR01 + ",menu.json,y.json", "the names in the pane");
        Equal(desk.Files[1].Line, "menu.json · ready · sha256 " + new string('a', 64));
        foreach (var (said, clean) in new[]
        {
            (@"LG4:evidence.gone: `C:\Users\Ada O'Neil\sessions\first\objects\ab` does not read", "`ab` does not read"),
            (@"unfinished session creation: a creation in `\\?\C:\Users\Ada O'Neil\sessions\.new-1` was not finished", "unfinished session creation: a creation in `.new-1` was not finished"),
            (@"\\server\Ada\x.json: gone", "x.json: gone"), ("`/home/ada/runs/x.json` is not a file", "`x.json` is not a file"), ("`private notes/menu.json` is not granted", "`menu.json` is not granted"),
            ("the row `research.runs` wants 15/macro:research/jumbling/a.json#/q11", "the row `research.runs` wants 15/macro:research/jumbling/a.json#/q11"),
        }) Equal(desk.Clean(said), clean, said);
        window.Host.Reads[ResearchRows.Runs] = "import, not granted"; window.Host.Imported = true;
        string all = window.Everything();
        Check(!Regex.IsMatch(all, @"Ada|Users|O'Neil|\\|private notes|letters|[A-Z]:/"), "a place of the disk is shown: " + Regex.Match(all, @".*(Ada|Users|O'Neil|\\|private notes|letters|[A-Z]:/).*"));
        // The window gives a path to the host and to its own file, and to no line and no log.
        string live = System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "renderer/shell/project/ResearchLive.cs"));
        Check(!Regex.IsMatch(live, @"GD\.|Log\b|PushError|PushWarning|e\.Message"), "the live window writes a log or an exception's words");
    }

    // Never 6: what the pane can send is the eleven rows, an opening in place and a copy; a copy says that the solve refuses it.
    private static void K2ResearchOffersTheSolveNothing()
    {
        var window = new ResearchWindow().Open(); var rows = new HashSet<string>(); window.Host.Imported = true;
        foreach (var (_, row) in ResearchRows.Tabs)
        {
            window.Run(row, null); window.Step();
            window.Run(ResearchRows.Open, window.Model.Lines().First(l => l.Kind == ResearchLineKind.Row).Ref); rows.UnionWith(window.Controls().Select(c => c.Row));
        }
        Check(rows.Count > 6 && rows.All(r => ResearchDesk.Rows.Contains(r) || r is ResearchRows.Open or ResearchRows.Copy), "the pane sends " + string.Join(", ", rows));
        foreach (string row in new[] { "operation.preview", "operation.execute", "macro.add", "script.run", "list.row.copy" }) Check(!ResearchDesk.Handles(row, "word"), "research answers " + row);
        window.Run(ResearchRows.Claims, null); window.Run(ResearchRows.Copy, ResearchClaimR01);
        Equal(window.Model.Transfer!.Origin, Origin.Research); Check(window.Model.TransferLine().EndsWith(ResearchWords.CopyNote, StringComparison.Ordinal), window.Model.TransferLine());
        Equal(PreviewRequest.Of(ResearchClaimR01).Refusal, PreviewAdmission.ResearchRefused, "a preview takes a research object");
    }

    private static void K2ResearchTheElevenRowsGoOutAsTheHostTakesThem()
    {
        var window = new ResearchWindow().Open(); ResearchPlay host = window.Host; string archive = ResearchHome + @"archive\";
        void SentAs(string name) => Check(JsonNode.DeepEquals(JsonNode.Parse(host.Sent.Last(s => s.Row == Asked[name]).Args), JsonNode.Parse((string)host.Cases[name]!)), name + ": " + host.Sent.Last(s => s.Row == Asked[name]).Args);
        Equal(window.Desk.Controls().Single(c => c.Action == ResearchDesk.ImportAction).Why, "add files first");
        window.Desk.Add(new[] { archive + ResearchR01.Replace('/', '\\'), archive + ResearchR01.Replace("R01", "R01-check").Replace('/', '\\') }); window.Step();
        window.Desk.ImportBy(archive + @"work\experiments\language-lx\envelope-facts\MANIFEST.json"); window.Step(); SentAs("import, asked");
        window.Run(ResearchRows.Records, null); window.Step(); Check(window.Model.Records.Any(r => r.Name == ResearchR01), "the inventory was not read");
        // The check's form: what the claim names is there, the rest is the solver's to fill in.
        window.Desk.Add(new[] { archive + @"research\jumbling\restoration\16-six-jams\jams.json", archive + @"research\jumbling\restoration\13-tutorial-runner\runs\dev\d2-s7302\component-checkpoint\tables\00021.json", ResearchHome + "wj-I_a.menu.json" }); window.Step();
        window.Run(ResearchRows.Claims, null); window.Step(); window.Run(ResearchRows.Open, ResearchClaimR01);
        window.Run(ResearchRows.CheckRun, ResearchClaimR01, false); Equal(window.Said[^1], "fill in digest");
        window.Run(ResearchRows.CheckRun, "digest=2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472");
        window.Run(ResearchRows.CheckRun, "inputs=table=00021.json, menu=wj-I_a.menu.json, jams=jams.json");
        window.Run(ResearchRows.CheckRun, ResearchClaimR01); window.Step(); SentAs("check, asked");
        // What it found is read again when it ends: the runs, and the list that is shown.
        Sequence(host.Sent.TakeLast(2).Select(s => s.Row).Order(), new[] { ResearchRows.Claims, ResearchRows.Runs }, "the lists after a check");
        window.Run(ResearchRows.Runs, null); window.Step(); string run = ResearchModel.Ref(window.Model.Runs.Single()); window.Run(ResearchRows.Open, run);
        window.Run(ResearchRows.CheckReport, run + "@0"); window.Step(); SentAs("report, asked");
        Check(window.Model.Lines().Any(l => l.Text == "verdict: pass") && window.Model.Lines().Any(l => l.Text == "jam · holds · 7302"), "the report is not under its run");
        host.Reads[ResearchRows.Runs] = "runs, reproduced"; window.Run(ResearchRows.Reproduce, run); window.Step();
        Equal((string)JsonNode.Parse(host.Sent.Last(s => s.Row == ResearchRows.Reproduce).Args)!["run"]!, run[ResearchModel.RunRef.Length..]);
        Check(window.Model.Lines().Any(l => l.Text == ResearchWords.BytesEqual), "the reproduction is not under its run");
        window.Run(ResearchRows.Claims, null); window.Step(); window.Run(ResearchRows.Open, ResearchClaimR01); window.Run(ResearchDesk.Word, ResearchClaimR01); window.Step();
        Check(window.Model.Lines().Any(l => l.Text == "word: open · on one instance"), "the word is not under its claim");
        // The two exports name a file that the session writes, and its digest stands with the files.
        window.Run(ResearchRows.Records, null); window.Step(); var record = window.Model.Exported(ResearchRows.Save, ResearchModel.RecordRef + ResearchR01)!.Value;
        window.Desk.Export(ResearchRows.Save, record.Subject, ResearchHome + record.File); window.Step(); SentAs("export, asked");
        Check(Regex.IsMatch(window.Desk.Files[^1].Line, "^R01.check-bundle.zip · written · sha256 [0-9a-f]{64}$"), window.Desk.Files[^1].Line);
        window.Run(ResearchRows.Obligations, null); window.Step(); var open = window.Model.Exported(ResearchRows.ExportObligation, ResearchModel.Ref(window.Model.Obligations[0]))!.Value;
        window.Desk.Export(ResearchRows.ExportObligation, open.Subject, ResearchHome + "a.lean"); window.Step();
        Equal(host.Sent.Last(s => s.Row == ResearchRows.ExportObligation).Args, $"{{\"statement\":\"{window.Model.Obligations[0].Statement}\",\"destination\":\"out/a.lean\"}}");
        Sequence(host.Sent.Select(s => s.Row).Distinct().Order(), ResearchDesk.Rows.Order(), "the rows that went out");
    }

    private static readonly IReadOnlyDictionary<string, string> Asked = new Dictionary<string, string>
    {
        ["import, asked"] = ResearchDesk.Import, ["check, asked"] = ResearchRows.CheckRun, ["report, asked"] = ResearchRows.CheckReport, ["export, asked"] = ResearchRows.Save,
    };

    private static void K2ResearchARunIsShownStoppedAndReadAgain()
    {
        var window = new ResearchWindow().Open(); ResearchPlay host = window.Host; ResearchDesk desk = window.Desk;
        window.Run(ResearchRows.Runs, null); window.Step(); string run = ResearchModel.Ref(window.Model.Runs[0]); window.Run(ResearchRows.Open, run);
        host.Ends = false; window.Run(ResearchRows.Reproduce, run); window.Step(4);
        Check(Regex.IsMatch(desk.Line, "^first · reproducing · [1-9][0-9]* s$"), desk.Line); Check(desk.Controls().Any(c => c.Action == ResearchDesk.StopAction), "a run has no stop");
        // One job computes at a time, and the control says so.
        Equal(window.Controls().First(c => c.Row == ResearchRows.Reproduce).Why, ResearchDesk.Busy); window.Run(ResearchRows.Reproduce, run, false);
        ulong job = ulong.Parse(host.Calls.Last(c => c.StartsWith("read", StringComparison.Ordinal))["read c".Length..]);
        desk.Halt(); window.Step(); Equal(window.Said[^1], "Research: stopped"); Equal(desk.EndOf(job), TaskState.Cancelled); Equal(window.Model.AnswerLine(), "current", "a stopped run takes the last answer away");
        Check(desk.Controls().All(c => c.Action != ResearchDesk.StopAction), "a stop stays when nothing runs");
        // The host's reason in the pane's words; a code without them stands as it is.
        host.Ends = true; (host.Off, host.Code) = (ResearchRows.Reproduce, "LG3:capability.not_granted"); window.Run(ResearchRows.Runs, null); desk.Read(ResearchRows.Runs); window.Step();
        Equal(window.Controls().First(c => c.Row == ResearchRows.Reproduce).Why, "add its files first");
        host.Code = "XX1:other"; desk.Read(ResearchRows.Runs); window.Step(); Equal(desk.Unavailable(ResearchRows.Reproduce), "XX1:other");
        // An opening and a file end in the list of tasks too, and an unknown job has no end that is made up.
        Equal(desk.EndOf(201), TaskState.Ok); Equal(desk.EndOf(9999), null);
        host.Files = false; desk.Add(new[] { ResearchHome + "z.json" }); window.Step(2); Equal(desk.Line, "first · files 1 · adding files"); Check(desk.Awaits, "a file on its way is not followed");
    }

    // In a new folder nothing is known of the archive: the manifest says the names, wherever it lies beside the files.
    private static void K2ResearchAFirstImportFindsTheArchivesNames()
    {
        const string one = "research/jumbling/restoration/16-six-jams/README.md", other = "research/jumbling/restoration/17-routing-in-driver/README.md";
        string place = ResearchHome + @"archive\";
        string[] files = { place + one.Replace('/', '\\'), place + other.Replace('/', '\\'), ResearchHome + @"notes\x.json", ResearchHome + @"letters\x.json" };
        foreach (var (manifest, name) in new[] { (place + @"work\experiments\language-lx\envelope-facts\MANIFEST.json", "work/experiments/language-lx/envelope-facts/MANIFEST.json"), (place + "MANIFEST.json", "MANIFEST.json"), (ResearchHome + @"Downloads\MANIFEST.json", "MANIFEST.json") })
            foreach (bool together in new[] { false, true })
            {
                var window = new ResearchWindow(); ResearchPlay host = window.Host; ResearchDesk desk = window.Desk;
                Check(host.Lists.Contains(one) && host.Lists.Contains(other), "the recorded manifest does not list the two files");
                host.Reads[ResearchRows.Claims] = "claims"; window.Open(); window.Run(ResearchRows.Records, null); window.Step(); Equal(window.Model.Records.Count, 0);
                desk.Add(together ? files.Append(manifest) : files); window.Step(); desk.ImportBy(manifest); window.Step();
                JsonNode sent = JsonNode.Parse(host.Sent.Single(s => s.Row == ResearchDesk.Import).Args)!;
                Equal(string.Join(", ", sent["members"]!.AsArray().Select(m => (string)m!).Order(StringComparer.Ordinal)), string.Join(", ", one, other, "x (2).json", "x.json"), "the members beside " + manifest[ResearchHome.Length..]);
                Equal((string)sent["manifest"]!, name);
                Equal(window.Said.Last(s => s.StartsWith("Research: import", StringComparison.Ordinal)), $"Research: imported 2 · missing {host.Lists.Length - 2} · unlisted 2");
                Check(window.Model.Records.Count > 0 && desk.Files.Count(f => f.State == "ready") == 5, "the inventory or the files after the import");
                Check(!Regex.IsMatch(window.Screen(), @"Ada|notes|letters|Downloads"), "a place of the disk is shown");
            }
        // A name that the check's form takes is one file's: the second of two is typed with its number.
        var two = new ResearchWindow().Open(); two.Desk.Add(files); two.Step();
        Equal(two.Desk.FileOf("x.json"), "x.json"); Equal(two.Desk.FileOf("x (2).json"), "x (2).json");
        // The same file again, and another copy of one member, are no third file.
        two.Desk.ImportBy(place + "MANIFEST.json"); two.Step(); int count = two.Desk.Files.Count;
        two.Desk.Add(new[] { files[3], ResearchHome + @"copy\" + one.Replace('/', '\\') }); two.Step(); Equal(two.Desk.Files.Count, count);
        Check(two.Said.Contains("README.md: in place of the earlier file of this name"), "a member's other copy came in without a word");
    }

    // A form's boxes are made anew by every change of the pane, so the model has what stands in them, and it is the value.
    private static void K2ResearchWhatStandsInABoxIsTheValue()
    {
        const string digest = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
        (ResearchLine Line, ResearchControl Box) Box(ResearchModel model, ResearchLineKind kind, string label)
        {
            ResearchLine line = model.Lines().First(l => l.Kind == kind && model.Controls(l).Any(c => c.TakesText && c.Label == label));
            return (line, model.Controls(line).First(c => c.Label == label));
        }
        void Types(ResearchModel model, ResearchLineKind kind, string label, string text) { var (line, box) = Box(model, kind, label); model.Type(line, box, text); }
        string Stands(ResearchModel model, ResearchLineKind kind, string label) { var (line, box) = Box(model, kind, label); return model.Text(line, box); }

        var window = new ResearchWindow().Open(); LiveResearch live = window.Model; const ResearchLineKind form = ResearchLineKind.Declare;
        window.Run(ResearchRows.Open, ResearchClaimR01); Equal(Stands(live, form, "Certificate"), ResearchR01);
        Types(live, form, "Digest", digest); Types(live, form, "Inputs", "jams=jams.json ");
        // Another field's button, an answer that arrives, another line opened and this one again.
        window.Run(ResearchRows.CheckRun, "level=labels"); window.Desk.Read(ResearchRows.Claims); window.Step(); window.Run(ResearchRows.Open, ResearchClaimR01); window.Run(ResearchRows.Open, ResearchClaimR01);
        Equal(Stands(live, form, "Digest"), digest, "the typed digest"); Equal(Stands(live, form, "Inputs"), "jams=jams.json ", "the typed inputs"); Equal(Stands(live, form, "Level"), "labels");
        // The check takes what stands there, without a button for each field.
        window.Run(ResearchRows.CheckRun, ResearchClaimR01); window.Step(); JsonNode sent = JsonNode.Parse(window.Host.Sent.Last(s => s.Row == ResearchRows.CheckRun).Args)!;
        Equal((string)sent["digest"]!, digest); Equal((string)sent["level"]!, "labels"); Equal((string)sent["inputs"]!["jams"]!, "jams.json");
        Types(live, form, "Digest", ""); window.Run(ResearchRows.CheckRun, ResearchClaimR01, false); Equal(window.Said[^1], "fill in digest");
        // Another claim has its own form.
        string another = ResearchModel.Ref(live.Claims.First(c => ResearchModel.Ref(c) != ResearchClaimR01)); Types(live, form, "Digest", digest); window.Run(ResearchRows.Open, another); Equal(Stands(live, form, "Digest"), "");

        // The sample's declaration is drawn by the same code: a box that names no seed of the pool declares none.
        ResearchModel sample = ResearchSample(); sample.Execute(ResearchRows.Runs, null);
        Types(sample, form, "Budget", "4096"); Types(sample, form, "Depth", "40"); Types(sample, form, "Seed", "9"); sample.Execute(ResearchRows.Runs, null);
        Equal(Stands(sample, form, "Seed"), "9", "the typed seed"); Equal(sample.StartRefusal(), SeedPool.Words(9)); Equal(sample.Declared.Seed, null);
        Types(sample, form, "Seed", "7430"); Equal(sample.StartRefusal(), null); Equal(sample.Declared, new RunDeclaration(7430, 40, new RunBudget(4096)));
        Types(sample, form, "Seed", ""); Check(sample.StartRefusal() != null, "an empty box declares the earlier seed");
        Check(sample.Execute(ResearchRows.Declare, "seed=7431").Done, "the row declares no seed"); Equal(Stands(sample, form, "Seed"), "7431", "the box after the row");
        // The name of a record: what is typed stays until it is set.
        sample.Execute(ResearchRows.Records, null); sample.Execute(ResearchRows.Open, ResearchModel.Ref(sample.Records[0]));
        Types(sample, ResearchLineKind.Actions, "Name", "mine"); sample.Execute(ResearchRows.Copy, ResearchModel.Ref(sample.Records[0])); Equal(Stands(sample, ResearchLineKind.Actions, "Name"), "mine", "the typed name");
        var name = Box(sample, ResearchLineKind.Actions, "Name"); Check(sample.Rename(name.Line.Ref!, " mine "), "no name was given"); Equal(Stands(sample, ResearchLineKind.Actions, "Name"), "mine");

        // The pane makes every box in one place, which reads the model, tells it each stroke and gives the focus back.
        string pane = Read("app/Chrome/Ui/ResearchPane.cs"); Equal(Regex.Matches(pane, "new PlainField").Count, 1, "the places where a box is made");
        foreach (string part in new[] { "Text = model.Text(line, control)", "box.TextChanged += text => { model.Type(line, control, text);", "GuiGetFocusOwner()", ".GrabFocus()", ".CaretColumn = " }) Check(pane.Contains(part, StringComparison.Ordinal), "the pane's box lacks " + part);
    }

    private static void K2ResearchALastFolderThatIsGoneSaysSo()
    {
        var window = new ResearchWindow().Open(); ResearchDesk desk = window.Desk; desk.Close(); window.Step();
        foreach (bool? holds in new bool?[] { null, false })
        {
            window.Host.Holds = holds; window.Host.Calls.Clear(); desk.OpenLast(); window.Step();
            Check(!window.Host.Calls.Contains("open"), "a new session was started where the last one was"); Equal(desk.Phase, DeskPhase.Closed);
            Equal(desk.Line, "not open: the last folder is not there, choose another"); Check(desk.Controls().Any(c => c.Action == ResearchDesk.OpenAction && c.Why == null), "no folder can be chosen");
        }
        window.Host.Holds = true; desk.OpenLast(); window.Step(); Equal(desk.Phase, DeskPhase.Open); Check(window.Host.Again, "the last session was not opened again");
        // The window asks its host for the folder, and opens the last one by the desk alone.
        string live = System.IO.File.ReadAllText(System.IO.Path.Combine(Root, "renderer/shell/project/ResearchLive.cs"));
        Check(live.Contains("Desk.OpenLast()") && live.Contains("Directory.Exists(folder)"), "the window opens the last folder another way");
    }

    // A file dialog may stand open while another job begins.
    private static void K2ResearchWhatADialogAskedTooLateIsSaid()
    {
        var window = new ResearchWindow().Open(); ResearchDesk desk = window.Desk; window.Host.Imported = true;
        window.Run(ResearchRows.Runs, null); window.Step(); window.Host.Ends = false; window.Run(ResearchRows.Reproduce, ResearchModel.Ref(window.Model.Runs[0])); window.Step(2);
        foreach (Action chosen in new Action[] { () => desk.Export(ResearchRows.Save, ResearchR01, ResearchHome + "a.zip"), () => desk.ImportBy(ResearchHome + "MANIFEST.json") })
        {
            window.Said.Clear(); int files = desk.Files.Count; chosen();
            Equal(string.Join("|", window.Said), "Research: " + ResearchDesk.Busy); Equal(desk.Files.Count, files);
        }
    }

    private static void K2ResearchABusyHostIsAskedMoreSlowly()
    {
        foreach (bool lane in new[] { false, true })
        {
            var window = new ResearchWindow().Open(); ResearchPlay host = window.Host; ResearchDesk desk = window.Desk;
            void Minute() { host.Calls.Clear(); for (int i = 0; i < 600; i++) desk.Step(window.Now += .1); }
            (host.Lane, host.Occupied) = (lane, !lane); window.Run(ResearchRows.Runs, null); Minute();
            int asked = host.Calls.Count(c => c.StartsWith("invoke", StringComparison.Ordinal)); Check(asked is > 5 and < 25, "a busy host is asked " + asked + " times in a minute");
            Equal(desk.Line, "first · the host is busy"); Check(desk.Controls().Any(c => c.Action == ResearchDesk.StopAction), "no way to stop the asking");
            // It answers when the host is free again, and Stop ends the asking.
            (host.Lane, host.Occupied) = (false, false); Minute(); Equal(desk.Line, "first"); Equal(window.Model.Runs.Count, 1);
            (host.Lane, host.Occupied) = (lane, !lane); desk.Read(ResearchRows.Runs); Minute(); desk.Halt(); Minute();
            Check(!host.Calls.Any(c => c.StartsWith("invoke", StringComparison.Ordinal)), "a stopped reading is still asked for"); Equal(desk.Line, "first");
        }
    }
}
