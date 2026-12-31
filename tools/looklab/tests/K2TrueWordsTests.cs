using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// k2-truewords (A-40 to A-45): tests for each "what must never happen" rule.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2TrueWordsTests() => new (string, Action)[]
    {
        (nameof(K2TrueWordsNoDoneBeforeReceipt), K2TrueWordsNoDoneBeforeReceipt),
        (nameof(K2TrueWordsNoCountBesideOtherRequest), K2TrueWordsNoCountBesideOtherRequest),
        (nameof(K2TrueWordsNoLongerLinesOnScreen), K2TrueWordsNoLongerLinesOnScreen),
        (nameof(K2TrueWordsNoNewWordForNamedThing), K2TrueWordsNoNewWordForNamedThing),
    };

    private sealed class K2TrueWordsStripHost : IRailHost
    {
        public string Opening = "o1";
        public int Workspace;
        public ulong? AsyncJob;
        public bool DropReceipt;
        public CommandOutcome SyncOutcome = CommandOutcome.Committed;
        public readonly List<string> Sent = new(), Said = new(), Told = new();
        public SolveStrip Strip = null!;

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = "jumble_off", ["head"] = "e0", ["state"] = 0, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d0" };
        public CommandReceipt Receipt(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, ulong? job = null, string? message = null) =>
            new K2MacHost().Receipt(outcome, message) with { Moment = SolveMoment.Of(Opening, Revision.ToJsonString())!, Row = row, Job = job };
        public void Frames(int count = 4) { for (int i = 0; i < count; i++) Strip.Step(seen: true, waits: false); }

        public string? Prepare() => null;
        public void Say(string row, string why) => Said.Add(row + ": " + why);
        public void Tell(string row, string words) => Told.Add(row + ": " + words);

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!;
            JsonNode value = read == "object.find"
                ? new JsonObject { ["object"] = new JsonObject { ["kind"] = ((string)asked["text"]!).StartsWith('@') ? "position" : "piece", ["id"] = 13070, ["name"] = ((string)asked["text"]!).StartsWith('@') ? "@O34.C40.b" : "O34.C40.b" }, ["places"] = null }
                : new JsonObject { ["orbit"] = 34, ["target"] = null, ["buffers"] = new JsonObject { ["a"] = null, ["b"] = null }, ["certified"] = new JsonArray(), ["locked"] = new JsonArray(), ["policy"] = "net" };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject(), ["refused"] = null, ["value"] = value }.ToJsonString(), present);
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args);
            if (AsyncJob is { } job) return new SentCall(SentState.Running, job);
            if (DropReceipt) return new SentCall(SentState.Ended);
            if (SyncOutcome == CommandOutcome.Committed) Workspace++;
            CommandReceipt receipt = Receipt(SyncOutcome, row);
            Strip.Take(receipt);
            return new SentCall(SentState.Ended) { Receipt = receipt };
        }
    }

    // Never 1 (A-44): a sentence that says something is done before its receipt; once on commit/no_effect, never on refusal, cancellation or solve switch.
    private static void K2TrueWordsNoDoneBeforeReceipt()
    {
        static K2TrueWordsStripHost Open(ulong? asyncJob = null)
        {
            var host = new K2TrueWordsStripHost { AsyncJob = asyncJob };
            host.Strip = new SolveStrip(host, _ => 34);
            host.Strip.Take(host.Receipt());
            host.Frames();
            return host;
        }
        // Running call: nothing is said before the receipt arrives; unrelated receipts do not trigger it; its own receipt says it once.
        K2TrueWordsStripHost host = Open(asyncJob: 7);
        host.Strip.Type(SolveStrip.TargetRow, "O34.C50.a");
        Equal(host.Sent.Count, 1);
        Equal(host.Told.Count, 0, "alias line said while call still runs");
        host.Strip.Take(host.Receipt(CommandOutcome.Committed, "twist.apply", job: 99));
        Equal(host.Told.Count, 0, "alias line said for another call's receipt");
        host.Workspace++;
        host.Strip.Take(host.Receipt(CommandOutcome.Committed, SolveStrip.TargetRow, job: 7));
        Sequence(host.Told, new[] { "target.current.set: O34.C50.a is O34.C40.b" }, "alias line not said with receipt");
        host.Strip.Take(host.Receipt(CommandOutcome.Committed, SolveStrip.TargetRow, job: 7));
        Equal(host.Told.Count, 1, "alias line said twice");

        // NoEffect on the same state moment still says it once.
        host = Open(asyncJob: 8);
        host.Strip.Type(SolveStrip.BufferRow, "A:@O34.C50.a");
        Equal(host.Told.Count, 0, "buffer alias line said before receipt");
        host.Strip.Take(host.Receipt(CommandOutcome.NoEffect, SolveStrip.BufferRow, job: 8));
        Sequence(host.Told, new[] { "buffer.assign: @O34.C50.a is @O34.C40.b" }, "alias line missed on no_effect receipt");

        // Refused, cancelled or unknown receipt: never said.
        foreach (CommandOutcome bad in new[] { CommandOutcome.Refused, CommandOutcome.Cancelled, CommandOutcome.Unknown })
        {
            host = Open(asyncJob: 9);
            host.Strip.Type(SolveStrip.TargetRow, "O34.C50.a");
            host.Strip.Take(host.Receipt(bad, SolveStrip.TargetRow, job: 9, message: "no"));
            Equal(host.Told.Count, 0, "alias line said on " + bad);
        }

        // Solve switch or close before receipt: forgotten and never said.
        host = Open(asyncJob: 10);
        host.Strip.Type(SolveStrip.TargetRow, "O34.C50.a");
        host.Opening = "o2";
        host.Strip.Take(host.Receipt(CommandOutcome.Committed, SolveStrip.TargetRow, job: 10));
        Equal(host.Told.Count, 0, "alias line survived a solve switch");

        // Ended without a receipt (unknown outcome): never said.
        host = Open();
        host.DropReceipt = true;
        host.Strip.Type(SolveStrip.TargetRow, "O34.C50.a");
        Equal(host.Told.Count, 0, "alias line said without a receipt");
    }

    // Never 2 (A-43): a count beside words of another request; while a new count is being made, no old number stands beside the new words.
    private static void K2TrueWordsNoCountBesideOtherRequest()
    {
        MethodInfo? movedSummary = typeof(RepairPreview).GetMethod("MovedSummary", BindingFlags.Public | BindingFlags.Static, null, new[] { typeof(Preview) }, null);
        Check(movedSummary != null, "RepairPreview.MovedSummary(Preview) is missing");
        string? Summary(Preview? preview) => (string?)movedSummary!.Invoke(null, new object?[] { preview });

        var run = new K2P4Preview(70);
        // Whole 5-turn word: count is paired with "all 5 turns".
        HostWord whole = HostWord.Read(K2P4Real("typed", "result", ("value.primitive_count", 5), ("effect.moved.pieces", 4364)), K2P4Number("typed"))!;
        run.Preview.Take(whole);
        Equal(Summary(run.Model.Pending), "4,364 pieces moved, all 5 turns", "whole 5-turn preview count");

        // Scrubbing to turn 4 does not change the count's words: 4,364 is still for all 5 turns.
        run.Model.SetScrub(4);
        Equal(Summary(run.Model.Pending), "4,364 pieces moved, all 5 turns", "scrubbing put another turn's words beside the old count");

        // While "First 4 only" is being worked out, the older preview's count stays paired with its own "all 5 turns", never "through turn 4".
        run.Model.Work(new WordAtWork(99, 4));
        Equal(Summary(run.Model.Pending), "4,364 pieces moved, all 5 turns", "working on a cut put new words beside the old count");
        run.Model.Work(null);

        // Once the cut preview ("First 4 of 5, Typed word") arrives, both count and "through turn 4" come from that same request.
        HostWord cut = HostWord.Read(K2P4Real("cut", "result", ("value.primitive_count", 4), ("effect.origin.first", 4), ("effect.origin.of", 5), ("effect.moved.pieces", 3091)), K2P4Number("cut"))!;
        run.Preview.Take(cut);
        Equal(Summary(run.Model.Pending), "3,091 pieces moved, through turn 4", "cut 4-turn preview count");

        // Scrubbing inside the cut preview keeps "through turn 4" beside 3,091 (never "through turn 2").
        run.Model.SetScrub(2);
        Equal(Summary(run.Model.Pending), "3,091 pieces moved, through turn 4", "scrubbing inside cut changed scope of count");

        // Stale preview shows no count; 1-turn whole and 1-turn cut keep plain grammar.
        run.Model.MarkStale("old");
        Equal(Summary(run.Model.Pending), null, "stale preview showed a count");
        HostWord one = HostWord.Read(K2P4Real("typed", "result", ("value.primitive_count", 1), ("effect.moved.pieces", 1)), K2P4Number("typed"))!;
        run.Preview.Take(one);
        Equal(Summary(run.Model.Pending), "1 piece moved, 1 turn", "1-turn whole preview");
        HostWord oneCut = HostWord.Read(K2P4Real("cut", "result", ("value.primitive_count", 1), ("effect.origin.first", 1), ("effect.origin.of", 5), ("effect.moved.pieces", 12)), K2P4Number("cut"))!;
        run.Preview.Take(oneCut);
        Equal(Summary(run.Model.Pending), "12 pieces moved, through turn 1", "1-turn cut preview");

        // PreviewPanel.Refresh uses RepairPreview.MovedSummary(p) alone and never reads Model.Scrub or Model.Working for PreviewRange.
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        string rangeBlock = K2P4Between(panels, "if (Model.Range() is { } range && p.Status == PreviewStatus.Ready)", "Effects.AddChild(touched);");
        Check(rangeBlock.Contains("RepairPreview.MovedSummary(p)", StringComparison.Ordinal), "PreviewRange does not use RepairPreview.MovedSummary");
        Check(!rangeBlock.Contains("Model.Scrub", StringComparison.Ordinal) && !rangeBlock.Contains("Model.Working", StringComparison.Ordinal), "PreviewRange mixes another request's scrub or work with the count");
    }

    // Never 3 (A-40, A-41, A-45): no line longer than before on the screen (count words before and after), no duplicate safe mode in the bar,
    // no untrue "No solve yet." while one is open, and revision tooltip says "counted since this opening".
    private static void K2TrueWordsNoLongerLinesOnScreen()
    {
        static int Words(string text) => text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries).Length;

        // A-41, as Q1.4 changes it: safe mode is said once, by the band above the views, and its line is in Console.
        foreach (bool asked in new[] { true, false })
        {
            var host = new K2C1Host(K2C1Studio) { Safe = !asked };
            var window = new K2C1Window(host, safeMode: asked);
            Equal(window.Said.Count, 0, "safe mode is said a second time in the top bar notice");
            Check(window.Overlay.SafeMode && window.Overlay.Off == OverlaySession.SafeModeLine, "safe mode state");
            Check(window.Logged(OverlaySession.SafeModeLine), "safe mode line left Console");
        }
        string overlayAdapter = Repo("renderer/shell/project/ShellAdapters.Overlay.cs");
        Check(overlayAdapter.Contains("StateBand.SafeMode(Session.SafeMode, OverlaySession.SafeModeLine)", StringComparison.Ordinal), "the band does not say safe mode");
        Check(StateBand.SafeMode(true, OverlaySession.SafeModeLine) is { } safe && safe.Words == OverlaySession.SafeModeLine && !safe.Tip.Contains(safe.Words, StringComparison.Ordinal), "the band says safe mode twice");

        // A-40: Resume says "No other solve in this folder." while a solve is open elsewhere, and "No solve yet." only when none is open.
        var empty = new SolveFolders(); empty.Look(); empty.Take(K2SolvesPage(empty, 0));
        Equal(empty.State, "No solve yet.", "fresh window with no solve");
        var open = new SolveFolders(); open.Stands(@"D:\elsewhere\s1"); open.Look(); open.Take(K2SolvesPage(open, 0));
        Equal(open.State, "No other solve in this folder.", "open solve elsewhere still says No solve yet.");
        open.Stands(null);
        Equal(open.State, "No solve yet.", "closed solve should revert to No solve yet.");
        open.Stands(@"D:\elsewhere\s1"); open.Stands(@"D:\elsewhere\s2"); open.Look(); open.Take(K2SolvesPage(open, 0));
        Equal(open.State, null, "another solve in Elsewhere hides empty state");
        // No second "No solve yet." anywhere in Chrome or Shell.
        foreach (string dir in new[] { "tools/looklab/app/Chrome", "renderer/shell/project" })
            foreach (string file in Directory.GetFiles(Path.Combine(Root, dir), "*.cs", SearchOption.AllDirectories))
                if (!file.EndsWith("SolveList.cs", StringComparison.Ordinal))
                    Check(!File.ReadAllText(file).Contains("No solve yet.", StringComparison.Ordinal), "second No solve yet. in " + Path.GetFileName(file));

        // A-45: only the tooltip changes to say "counted since this opening", no longer in words than before (6 words).
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");
        Match rev = Regex.Match(chrome, @"_revision = new Readout\(""RevisionReadout"", ""readout\.revision"", ""([^""]+)"", \(\) => frame\.Tokens\);");
        Check(rev.Success, "RevisionReadout line not found");
        string tip = rev.Groups[1].Value;
        Check(tip.Contains("counted since this opening", StringComparison.Ordinal), "revision tooltip does not say counted since this opening: " + tip);
        Check(Words(tip) <= Words("Engine revision the core last showed"), "revision tooltip grew longer in words: " + tip);
    }

    // Never 4 (A-42): no new word for a thing that has a name already ("turn 1", not "letter 1", in every place of the preview).
    private static void K2TrueWordsNoNewWordForNamedThing()
    {
        var run = new K2P4Preview(70);
        HostWord word = HostWord.Read(K2P4Real("typed", "result", ("value.primitive_count", 5)), K2P4Number("typed"))!;
        run.Preview.Take(word);
        Sequence(run.Model.Pending!.Moves, new[] { "turn 1", "turn 2", "turn 3", "turn 4", "turn 5" }, "preview steps still name turns as letters");
        Equal(run.Model.Pending.Statement, "a word of 5 turns", "preview statement still calls turns letters");
        Check(run.Model.Pending.Moves[0].Length < "letter 1".Length, "turn 1 is not shorter than letter 1");
        Check(!RepairPreview.NoPart.Contains("letter", StringComparison.Ordinal) && !RepairPreview.OtherPart.Contains("letter", StringComparison.Ordinal), "RepairPreview part refusals still say letter");

        // Second places: PreviewPlace.Away (HostPreview.cs), SessionPanels.cs cut tooltip, and K2DraftUi.cs.
        string away = new PreviewPlace(true, true, PreviewSide.After, false, 2, 4).Away!;
        Check(away.Contains("turn 2 of 4", StringComparison.Ordinal) && !away.Contains("letter", StringComparison.Ordinal), "PreviewPlace.Away still says letter: " + away);
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        Check(panels.Contains("Preview only the turns up to here", StringComparison.Ordinal) && !panels.Contains("Preview only the letters", StringComparison.Ordinal), "SessionPanels cut tooltip still says letters");
        Check(!Read("app/Live/K2DraftUi.cs").Contains("\"letter \"", StringComparison.Ordinal), "K2DraftUi still names preview steps letter");

        // The word that is being worked out, its refusals and its end; the host's refusal is held by the crate's own test.
        foreach (string said in new[] { HostPreview.AtWork(1), HostPreview.AtWork(12286), HostPreview.WorkingOut(12286), HostPreview.Ended(12286), HostPreview.EndedToo(2) })
            Check(said.Contains(" turn", StringComparison.Ordinal) && !said.Contains("letter", StringComparison.Ordinal), "a word at work still counts letters: " + said);
        Equal(HostPreview.WorkingOut(12286), "Working out 12,286 turns", "the count of a word at work");
        Check(panels.Contains("{p.Moves.Count} turns ·", StringComparison.Ordinal), "the place in the preview still counts moves");

        // Every domain term used in the six repairs is already in docs/progress/1.0 and existing chrome words.
        string docs = Repo("docs/progress/1.0/k2-first-feel.md") + "\n" + Repo("docs/progress/1.0/glossary/terms.json");
        foreach (string term in new[] { "turn", "revision", "opening", "pieces" })
            Check(docs.Contains(term, StringComparison.OrdinalIgnoreCase), "invented term not in docs/progress/1.0: " + term);
    }
}
