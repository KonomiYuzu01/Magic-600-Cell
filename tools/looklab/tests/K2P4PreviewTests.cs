using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// K2 wiring package P4-05: the preview that the window shows is the one that the host holds. The tests follow the list "what
// must never happen" of the package, line by line. The rules are run here against the host's answers, which it
// wrote itself (K2P4AnswerTests); that the shell uses them, and in which order, is read from its source, as in K2P4WindowTests.
// Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P4PreviewTests() => new (string, Action)[]
    {
        ("K2P4ACommitNeedsAPresentedPreview", K2P4ACommitNeedsAPresentedPreview),
        ("K2P4ACommitTakesThePreviewThatIsShown", K2P4ACommitTakesThePreviewThatIsShown),
        ("K2P4OnePressCommitsOnce", K2P4OnePressCommitsOnce),
        ("K2P4ARefusalIsSaidAtTheHand", K2P4ARefusalIsSaidAtTheHand),
        ("K2P4AnOldPreviewLooksOld", K2P4AnOldPreviewLooksOld),
        ("K2P4TheOutlineComesFirst", K2P4TheOutlineComesFirst),
        ("K2P4AHiddenEffectIsSaid", K2P4AHiddenEffectIsSaid),
        ("K2P4APartIsItsOwnPreview", K2P4APartIsItsOwnPreview),
        ("K2P4TheCommitDoesNotJump", K2P4TheCommitDoesNotJump),
        ("K2P4AWordAtWorkIsNotReady", K2P4AWordAtWorkIsNotReady),
        ("K2P4EscEndsTheWorkFirst", K2P4EscEndsTheWorkFirst),
        ("K2P4APreviewStaysInItsSolve", K2P4APreviewStaysInItsSolve),
        ("K2P4OnlyTheSolverCommits", K2P4OnlyTheSolverCommits),
        ("K2P4APreviewPaneLiesInTheWindow", K2P4APreviewPaneLiesInTheWindow),
        ("K2P4ACancelledRepairLetsItsRowGo", K2P4ACancelledRepairLetsItsRowGo),
        ("K2P4TheProtectionLineIsReadWhole", K2P4TheProtectionLineIsReadWhole),
    };

    private const string K2P4PreviewSource = K2P4Shell + "D02/ShellPreview.cs";
    private static string K2P4Between(string text, string from, string to) => text.Split(from)[1].Split(to)[0];
    private static string K2P4Method(string head) => K2P4Between(Repo(K2P4PreviewSource), head, "\n        }\n");

    // A staged repair as preview 7, over a host whose answer the test sets.
    private sealed class K2P4Preview
    {
        // The session's state at which the host builds the staged word's preview.
        public string Host, Layer = "null";
        public int Head = 300, Changes;
        public readonly PreviewModel Model;
        public readonly RepairPreview Preview;
        public readonly RepairStage Stage;
        private readonly Action stage;
        // The staged word's preview is number `own`.
        public K2P4Preview(ulong own = 7)
        {
            Host = K2P4State(own, true);
            var ledger = new BoundaryLedger(); var (list, steps) = RepairAt150(ledger);
            Stage = new RepairStage(ledger, () => true); Model = new PreviewModel { Head = () => Head };
            Preview = new RepairPreview(Stage, ledger, Model, () => 0, word => PreviewFacts(own, word.Count) with
                { LayerRevision = Layer, MenuLetters = word.Select(l => "{\"item\":" + l.Item + "}").ToArray() }, wordCommit: () => null);
            Model.Truth = () => HostPreview.Refusal(HostPreview.Read(Host), Preview.Facts?.Id ?? 0);
            stage = () => Stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver);
            stage(); Model.Changed += () => Changes++;
        }
        public void StageAgain() => stage();
        public string? Refusal => Preview.CommitRefusal(UserEvent.Key("Ctrl+Enter"));
        public bool Follow(string state) { Host = state; return Preview.Follow(HostPreview.Read(state)!); }
    }

    // Line 1: a commit of something that the solver did not see.
    private static void K2P4ACommitNeedsAPresentedPreview()
    {
        var run = new K2P4Preview();
        Equal(run.Refusal, null, "a preview that a frame showed");
        run.Host = K2P4State(7); Equal(run.Refusal, HostPreview.NotShown, "a preview that no frame showed");
        run.Host = K2P4State(7, true, 40); Equal(run.Refusal, PreviewModel.JustChanged, "the host's settle interval"); Check(run.Model.Settling(1e9), "the window's own clock ends the interval");
        // The window's own interval of 400 ms says nothing here: the clock stands at the staging.
        run.Host = K2P4State(7, true); Check(!run.Model.Settling(0), "the window's own clock holds a commit back");
        run.Host = "nothing that reads"; Equal(run.Refusal, HostPreview.Unread, "an answer that does not read"); Equal(HostPreview.Read("[]"), null); Equal(HostPreview.Read("{}"), null);
        string truth = Repo(K2P4PreviewSource);
        Check(truth.Contains("Model.Truth = () => waits() ? HostPreview.KeysFirst : HostPreview.Refusal(HostNow(), preview.Facts?.Id ?? 0, Away());", StringComparison.Ordinal), "a commit is not judged by the host");
        Check(truth.Contains("library.PreviewState(host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(host)) : null;", StringComparison.Ordinal), "the host's answer is not read anew");
        foreach (string words in new[] { HostPreview.NotShown, HostPreview.Unread, HostPreview.KeysFirst, HostPreview.OutOfDate, HostPreview.Committed, HostPreview.WorkEnded, HostPreview.AtWork(500), HiddenEffect.Line(3, true)!, HiddenEffect.Line(0, true)! })
            Equal(RowWords.Plain(words), words, "the window's words");
    }

    // Line 2: a commit of another preview than the one shown, or of an older state's.
    private static void K2P4ACommitTakesThePreviewThatIsShown()
    {
        var run = new K2P4Preview();
        run.Host = K2P4State(8, true); Equal(run.Refusal, Presses.Replaced, "another number");
        run.Host = K2P4State(null); Equal(run.Refusal, Presses.Gone, "no preview at the host");
        run.Host = K2P4State(7, true, end: K2P4End(7, "stale")); Equal(run.Refusal, HostPreview.OutOfDate, "an older state's");
        run.Host = K2P4State(7, true); run.Head = 301; Equal(run.Refusal, PreviewModel.HeadMoved, "an older head's");
        // The call names the shown preview's number and digest, or it is the host's own call of a word that the window did not stage.
        run = new K2P4Preview();
        using (JsonDocument args = JsonDocument.Parse(run.Preview.CommitArgs()!)) Equal((args.RootElement.GetProperty("preview").GetUInt64(), args.RootElement.GetProperty("post").GetString()), (7UL, "after"));
        Equal(run.Preview.CommitRow, WordCommit.Row);
        run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!);
        Equal((run.Preview.CommitRow, run.Preview.CommitArgs(), run.Preview.Facts!.AfterDigest), ("operation.execute", "{\"preview\":9}", K2P4Cases()["program"]!["result"]!["value"]!["end"]!.GetValue<string>()));
        run.Host = K2P4State(7, true); Equal(run.Refusal, Presses.Replaced, "the earlier preview is committed for the shown one"); run.Host = K2P4State(9, true); Equal(run.Refusal, null);
        run.Preview.Take(HostWord.Read(K2P4MenuResult(9), 9)!); Equal((run.Preview.CommitRow, run.Preview.CommitArgs()), (WordCommit.Row, JsonDocument.Parse(K2P4MenuResult(9)).RootElement.GetProperty("value").GetProperty("commit_args").GetRawText()), "the host's own call");
        // A result of another preview, an old one and one that is gone say nothing of this preview.
        Equal(HostWord.Read(K2P4Result(8), 9), null); Equal(HostWord.Read(K2P4Result(9, ("stale", true)), 9), null); Equal(HostWord.Read("null", 9), null);
        foreach (string part in new[] { "value.id", "effect.preview" }) Equal(HostWord.Read(K2P4Result(9, (part, 8)), 9), null, "one half of another preview: " + part);
        // A word that would move a protected orbit is shown and not committed.
        run.Preview.Take(HostWord.Read(K2P4Result(9, ("effect.conflicts", new[] { 3 })), 9)!); Check(run.Refusal!.Contains("orbit 3", StringComparison.Ordinal), "a conflict that the host found is committed");
        K2P4InOrder(K2P4Method("private void Commit(UserEvent? asked)"), "a commit", "preview.CommitRefusal(asked)", "CommitWord(preview.CommitArgs(), asked)", "facts.AfterDigest.Length > 0 && actual != facts.AfterDigest");
    }

    // Line 3: a second commit from one press: an echo, a double click, a key and a button together, a press that waited.
    private static void K2P4OnePressCommitsOnce()
    {
        var run = new K2P4Preview(); int commits = 0;
        void Press() { if (run.Refusal != null) return; commits++; run.Model.MarkDone(); }
        Press(); Press(); Equal(commits, 1, "a double click"); Equal(run.Refusal, HostPreview.Committed);
        run.Host = K2P4State(null, end: K2P4End(7, "committed")); Equal(run.Refusal, HostPreview.Committed, "after the host's answer");
        // The mark goes with its preview: the next one can be committed.
        run.StageAgain(); run.Host = K2P4State(7, true); Equal((run.Model.Done, run.Refusal), (false, null), "the next preview");
        // A press that waited, or the button beside the key, is for a preview that is not there any more.
        var host = new K2P4Host(); Presses presses = host.Presses; RowPress waited = presses.Take("operation.execute", null);
        host.Session = host.Screen with { Revision = 21, Preview = 0 }; Check(presses.Refusal(waited) is { Length: > 0 }, "a press that waited commits again");
        string take = Repo(K2P4Shell + "ShellChrome.cs").Split("internal bool TakePreviewKey(InputEventKey key)")[1].Split("\n    }\n")[0];
        K2P4InOrder(take, "a held key", "if (_previewKeys.ContainsKey(key.PhysicalKeycode)) return true;", "_previewKeys.Add(key.PhysicalKeycode, binding);", "if (!key.Echo) _ownKey?.Invoke(key, name, binding);");
        string commit = K2P4Method("private void Commit(UserEvent? asked)");
        Equal(System.Text.RegularExpressions.Regex.Matches(Repo(K2P4PreviewSource), @"\bCommitWord\(").Count, 2, "a commit is sent from two places"); K2P4InOrder(commit, "a commit", "CommitWord(", "Model.MarkDone();");
        foreach (string end in new[] { WordCommit.Runs, WordCommit.Lost }) Check(end.Contains("the history shows it", StringComparison.Ordinal), "an end that nobody knows");
        Check(commit.Contains("Model.MarkStale(error);", StringComparison.Ordinal), "a commit without an answer can be sent again");
    }

    // Line 4: every refused commit, cancel and scrub says what and why where the hand was.
    private static void K2P4ARefusalIsSaidAtTheHand()
    {
        var run = new K2P4Preview(); UserEvent left = UserEvent.Key("Left"), right = UserEvent.Key("Right");
        Equal(run.Preview.Scrub("forward", right), RepairPreview.AtTheEnd); Equal(run.Preview.Scrub("back", left), null); Equal(run.Model.Scrub, 2);
        Equal(run.Preview.Scrub("start", left), null); Equal(run.Preview.Scrub("back", left), RepairPreview.AtTheStart); Equal(run.Preview.Scrub("end", right), null);
        run.Model.MarkStale("the core refused it"); Equal(run.Preview.Scrub("back", left), "the core refused it", "a scrub of an old preview");
        run.Preview.Cancel(); Equal(run.Preview.Scrub("back", left), RepairPreview.NoPreview);
        run.StageAgain(); run.Model.MarkDone(); Equal(run.Preview.Scrub("back", left), HostPreview.Committed, "a scrub moves the picture after the commit");
        // The words stand at the preview until it changes.
        int said = 0; run.Model.Refusing += () => said++; run.Model.Refuse("Commit: no"); Equal((run.Model.Refused, said), ("Commit: no", 1)); run.StageAgain(); Equal(run.Model.Refused, null, "an old refusal stands at a new preview");
        string panels = Read("app/Chrome/Ui/SessionPanels.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), preview = Repo(K2P4PreviewSource);
        Equal(System.Text.RegularExpressions.Regex.Matches(panels, @"model\.Refusing \+= ").Count, 2, "the commit bar and the preview's panel do not both say it");
        Check(panels.Contains("Commit.Disabled = refusal != null && refusal != HostPreview.KeysFirst;", StringComparison.Ordinal), "a click beside a key on its way is lost without a word");
        string route = chrome.Split("void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)")[1].Split("// The console's echo of a call")[0];
        K2P4InOrder(route, "a refused press", "if ((turns?.Held(command) ?? presses.Old(press)) is { } old)", "preview?.Refused(command, old);", "if (gated(command, argument) is { } why)", "preview?.Refused(command, why);");
        Check(preview.Contains("case ScrubRow when asked != null: if (preview.Scrub(argument, asked) is { } still) Refuse(ScrubRow, still); break;", StringComparison.Ordinal), "a scrub that does nothing is silent");
        K2P4InOrder(K2P4Method("private void Changed()"), "a cancel that the host refuses", "!leaves && !Clear()", "Refuse(CancelRow,");
        Check(K2P4Method("internal void Tick()").Contains("Model.MarkStale(RowWords.Plain(library.LastError(host)) ?? HostPreview.OutOfDate);", StringComparison.Ordinal), "a scrub that the host refuses is silent");
    }

    // Line 5: an out-of-date, dropped or committed preview that still looks like the pending one.
    private static void K2P4AnOldPreviewLooksOld()
    {
        var run = new K2P4Preview(); Check(!run.Follow(K2P4State(7, true)) && run.Changes == 0, "a preview that stands changes");
        run.Follow(K2P4State(7, true, end: K2P4End(7, "stale"))); Equal((run.Model.Pending!.Status, run.Model.Pending.Reason), (PreviewStatus.Stale, HostPreview.OutOfDate));
        int changes = run.Changes; run.Follow(K2P4State(7, true, end: K2P4End(7, "stale"))); Equal(run.Changes, changes, "an old preview is marked at every frame");
        run = new K2P4Preview(); run.Follow(K2P4State(null, end: K2P4End(7, "dropped"))); Equal(run.Model.Pending, null, "a dropped preview stays");
        run = new K2P4Preview(); run.Follow(K2P4State(null)); Equal(run.Model.Pending!.Status, PreviewStatus.Stale, "a preview that the host does not have");
        run = new K2P4Preview(); run.Follow(K2P4State(null, end: K2P4End(7, "committed"))); Check(run.Model.Done, "a preview that a key of the session committed");
        // Another preview of the host takes its place: its result is asked for, and the staged word's preview is not pending any more.
        run = new K2P4Preview(); Check(run.Follow(K2P4State(9)), "the host's own preview is not shown"); Equal((run.Model.Pending!.Status, run.Model.Pending.Reason), (PreviewStatus.Stale, Presses.Replaced), "the replaced preview still looks pending until the new one is read"); run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!);
        Equal((run.Preview.Facts!.Id, run.Model.Pending!.Moves.Count, run.Model.Pending.MovedTotal, run.Model.Pending.WholeOnly, run.Model.Scrub), (9UL, 500, (int?)4371, true, 500));
        Equal((run.Model.Pending.Effects.Count, run.Model.Pending.Effects.Sum(e => e.Moved)), (35, 4371), "the whole effect"); Sequence(run.Model.Pending.Effects.Take(2).Select(e => (e.Orbit, e.Moved)), new[] { ("Orbit 0", 6), ("Orbit 1", 29) }, "the host's own rows");
        Check(!run.Follow(K2P4State(9, true)), "the host's preview is taken again"); run.Stage.Word.Clear(); Equal(run.Preview.Facts?.Id, 9UL, "the end of the staged word takes another preview along");
        run.Preview.Cancel(); Equal((run.Preview.Facts, run.Model.Pending), ((RepairPreviewFacts?)null, (Preview?)null), "the host's preview cannot be dropped");
        // The script of the word got another text: the bar says so beside the source as long as that is so, and once.
        run = new K2P4Preview(); run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!); string made = run.Model.Pending!.Source, older = K2P4State(9, true).Insert(1, "\"older\":true,");
        changes = run.Changes; for (int i = 0; i < 3; i++) Check(!run.Follow(older), "the same preview"); Equal((run.Model.Pending!.Source, run.Model.Pending.Since, run.Model.Pending.Status, run.Changes), (made, HostPreview.TextChanged, PreviewStatus.Ready, changes + 1), "an older text's word");
        Equal(run.Refusal, null, "it is the word that stands there, so it still commits"); run.Follow(K2P4State(9, true)); Equal(run.Model.Pending.Since, "", "the text is back");
        run.Follow(older.Replace("\"preview\":9", "\"preview\":10", StringComparison.Ordinal)); Equal(run.Model.Pending.Since, "", "what is said of another preview");
        // What the views and the bar call it.
        run = new K2P4Preview(); Equal(PreviewWords.Of(run.Model).Text, "Preview ready"); run.Model.Work(new WordAtWork(9, 500)); Equal(PreviewWords.Of(run.Model).Text, "Older preview");
        run.Model.Work(null); run.Model.MarkDone(); Equal(PreviewWords.Of(run.Model).Text, "Preview committed"); run = new K2P4Preview(); run.Model.MarkStale("old"); Equal(PreviewWords.Of(run.Model).Text, "Preview out of date");
        string dress = K2P4Method("private void Dress()"); Check(dress.Contains("PreviewWords.Of(Model)", StringComparison.Ordinal) && !dress.Contains("\"Preview ready\"", StringComparison.Ordinal), "the views call an old preview pending");
        K2P4InOrder(K2P4Method("internal void Tick()"), "a frame", "if (!waits() && HostNow() is { } now) Take(now);", "bar.FollowSettle();", "library.ScrubPreview(");
        Check(Read("app/Chrome/Ui/SessionPanels.cs").Contains("if (Model.Pending is not { Status: PreviewStatus.Ready }) yield break;", StringComparison.Ordinal), "an old preview keeps its picture");
    }

    // Line 6: the result before the outline, or either of them worked out by the window.
    private static void K2P4TheOutlineComesFirst()
    {
        var order = new PreviewOrder(); Check(!order.Result, "a result with no outline");
        order.Frame(); Check(!order.Result, "a frame without the outline counts"); order.Outline(); Check(!order.Result, "the result comes with the outline"); order.Frame(); Check(order.Result, "the result does not come");
        order.Begin(); Check(!order.Result, "the next preview's result comes before its outline"); order.Frame(); Check(!order.Result, "an older frame counts for it");
        string source = Repo(K2P4PreviewSource), shell = Repo(K2P4Shell + "Shell.cs");
        K2P4InOrder(K2P4Method("internal IEnumerable<PaneSpec> Openings(int mainPanes)"), "the panes", "if (!order.Result) yield break;", "panel.DrawnOpenings()");
        K2P4InOrder(K2P4Method("private void SetOverlay(bool movementChanged = true)"), "the outline", "library.PreviewMoved(host, facts.Id, mask) == HostLibrary.Ok", "order.Outline();");
        K2P4InOrder(shell, "a frame", "repairPreview?.Tick();", "PreviewOpenings(global, area, layout)", "D02.ShellStatus.Apply(library, _host,", "library.Frame(_host, out var frame)", "repairPreview?.Follow();");
        Equal(System.Text.RegularExpressions.Regex.Matches(source, @"\bmoved = mask\b").Count, 1, "the moved pieces come from two places");
        // The effect is the host's own rows, whole; a word that changes nothing says so.
        string none = K2P4Result(9, ("effect.moved.orbits", Array.Empty<int>()), ("effect.moved.pieces", 0));
        Equal(HostWord.Read(none, 9)!.Facts.Effects.Sum(e => e.Moved), 0); Equal(HostWord.Read(none, 9)!.Facts.Effects.Count, 1, "a word without an effect cannot be shown");
        Equal(HostWord.Read(K2P4Result(9).Replace("\"effect\":{", "\"other\":{"), 9), null, "a preview without its effect is shown");
    }

    // Line 7: an effect that a filter, a slice, a crop or the viewport hides without saying so.
    private static void K2P4AHiddenEffectIsSaid()
    {
        Equal(HiddenEffect.Line(0, false), null); Equal(HiddenEffect.Line(1, false), "1 moved piece is not in this view"); Equal(HiddenEffect.Line(12345, false), "12,345 moved pieces are not in this view");
        Check(HiddenEffect.Line(0, true) is { Length: > 0 } && HiddenEffect.Line(2, true)!.StartsWith("2 moved pieces are not in this view", StringComparison.Ordinal), "a slice says nothing");
        string preview = Repo(K2P4PreviewSource), tint = Repo(K2P4Shell + "D02/ShellTint.cs");
        string hides = K2P4Method("internal static void Hides(JumbleHost host, FocusLayers? global, FocusLayers? local)");
        K2P4InOrder(hides, "what is hidden", "current.moved", "JumbleOverlay.Hidden(null, layers, host.FocusMember(layers), moving, ShellStatus.Conflict)", "ShellStyle.SliceSent", "current.Dress();");
        Check(K2P4Between(tint, "public static void RefreshFocus()", "\n    }\n").Contains("ShellPreview.Hides(host, global, local);", StringComparison.Ordinal), "a changed filter leaves the old number");
        Check(K2P4Method("internal void Tick()").Contains("if (moved != null && sliced != ShellStyle.SliceSent) ShellTint.RefreshFocus();", StringComparison.Ordinal), "a slice that starts later says nothing");
        // The preview's own panes leave nothing out: their style slot has no filter and no slice (line 14 for the slot).
        string style = Repo(K2P4Shell + "D02/ShellStyle.cs"); string own = style.Split("PreviewStyle(Rgb")[1].Split("\n    }")[0];
        Check(!own.Contains("Slice", StringComparison.Ordinal) && !own.Contains("Hide", StringComparison.Ordinal), "the preview's panes take a filter or a slice");
    }

    // Line 8: a commit up to step k that takes another part than the one shown, or one that the host did not check as a word of
    // its own. The host cuts the first letters into a preview of its own (operation.preview's part), with its own number, check
    // and picture. So the cut commits nothing, and the commit always takes the whole of what is shown.
    private static void K2P4APartIsItsOwnPreview()
    {
        var run = new K2P4Preview(); run.Model.SetScrub(1);
        Equal(run.Preview.PartRefusal(1), RepairPreview.WholeRepair, "a part of a repair"); Check(!run.Model.AtPrefix, "the commit takes a part of a repair");
        run.Host = K2P4State(7); Equal(run.Refusal, HostPreview.NotShown, "a commit at a part takes the whole word");
        run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!); run.Host = K2P4State(9, true); run.Model.SetScrub(100);
        Check(run.Model.Pending!.WholeOnly && !run.Model.AtPrefix, "the commit takes a part that nobody checked"); Equal(run.Preview.CommitArgs(), "{\"preview\":9}", "the commit names a part");
        // The part is the one on the screen, of the preview on the screen.
        Equal(run.Preview.PartRefusal(100), null); Equal(run.Preview.PartArgs(100), "{\"draft\":{\"part\":{\"first\":100,\"preview\":9}}}");
        Equal(run.Preview.PartRefusal(99), RepairPreview.OtherPart, "a press for another part than the one shown"); run.Model.SetScrub(0); Equal(run.Preview.PartRefusal(0), RepairPreview.NoPart); run.Model.SetScrub(500); Equal(run.Preview.PartRefusal(500), RepairPreview.NoPart, "the whole word is a part");
        run.Model.SetScrub(100); run.Model.Work(new WordAtWork(12, 40)); Equal(run.Preview.PartRefusal(100), HostPreview.AtWork(40), "a part of an older preview"); run.Model.Work(null);
        run.Model.MarkDone(); Equal(run.Preview.PartRefusal(100), HostPreview.Committed); run.Model.MarkStale("old"); Equal(run.Preview.PartRefusal(100), "old"); run.Preview.Leave(); Equal(run.Preview.PartRefusal(100), RepairPreview.NoPreview);
        Equal((PreviewWords.FirstOf(PreviewWords.First(100)), PreviewWords.FirstOf("macro:first:3"), PreviewWords.FirstOf("first:-3"), PreviewWords.FirstOf(null)), ((int?)100, (int?)null, (int?)null, (int?)null));
        // The cut is one call with the solver behind it, and it commits nothing.
        string cut = K2P4Method("private void Cut(string? argument, UserEvent? asked)"); K2P4InOrder(cut, "a cut", "if (asked == null)", "return;", "if (preview.PartRefusal(first) is { } why)", "return;", "send(PreviewWords.BuildRow, preview.PartArgs(first), asked)");
        Check(!cut.Contains("Commit(", StringComparison.Ordinal) && !cut.Contains("CommitWord", StringComparison.Ordinal), "the cut commits");
        // A cut changes nothing in the puzzle, so it ends well as committed or as no effect; any other end is said at the hand.
        SentCall Ended(string outcome) => new(SentState.Ended) { Receipt = K2P4Told(outcome) };
        foreach (string good in new[] { "committed", "no_effect" }) Equal(PreviewWords.NotBuilt(Ended(good)), null, good); Equal(PreviewWords.NotBuilt(new SentCall(SentState.Running, 4)), null, "a part that is still built");
        foreach (string bad in new[] { "refused", "cancelled", "unknown" }) Check(PreviewWords.NotBuilt(Ended(bad)) is { Length: > 0 }, bad + " says nothing");
        Equal(PreviewWords.NotBuilt(null), WordCommit.NotOpen); Equal(PreviewWords.NotBuilt(new SentCall(SentState.NotSent, Why: SessionRows.NoSession)), SessionRows.NoSession); Check(PreviewWords.NotBuilt(new SentCall(SentState.Ended)) is { Length: > 0 }, "a cut without an answer says nothing");
        Check(cut.Contains("PreviewWords.NotBuilt(sent) is { } error", StringComparison.Ordinal), "a refused cut is silent");
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"); Equal(System.Text.RegularExpressions.Regex.Matches(chrome, @"ShellPreview\.Cuts\(").Count, 2, "the cut's gate or its handler is missing");
        Check(Read("app/Chrome/Ui/SessionPanels.cs").Contains("Send(PreviewWords.BuildRow, PreviewWords.First(Model.Scrub))", StringComparison.Ordinal), "the bar's button takes another part than the one shown");
    }

    // Line 9: the first frame after the commit differs from the last frame of the preview's end.
    private static void K2P4TheCommitDoesNotJump()
    {
        var run = new K2P4Preview(); run.Model.MarkDone();
        Equal((run.Model.Pending!.Status, run.Model.Done), (PreviewStatus.Ready, true), "the preview's picture goes at the commit"); run.Head = 301; run.Model.Follow(); Equal(run.Model.Pending!.Status, PreviewStatus.Ready, "the new head takes the picture away before its own is drawn");
        run.Follow(K2P4State(null, end: K2P4End(7, "committed"))); Check(run.Model.Pending != null, "the host's answer takes the picture away before the new one is drawn");
        run.Model.SetScrub(1); Equal(run.Model.Scrub, 3, "the picture leaves the preview's end");
        string commit = K2P4Method("private void Commit(UserEvent? asked)"), follow = K2P4Method("internal void Follow()");
        K2P4InOrder(commit, "a commit", "preview.Close();", "return;", "Model.MarkDone();", "closing = revision;"); Check(!commit.Split("Model.MarkDone();")[1].Contains("Close()", StringComparison.Ordinal), "the pane goes at the commit"); K2P4InOrder(follow, "the frame after it", "closing is { } awaited && revision() >= awaited", "leaves = true;", "preview.Close();", "leaves = false;");
        Check(K2P4Method("internal void Tick()").Contains("if (Model.Done ||", StringComparison.Ordinal), "a scrub is drawn after the commit");
        Check(K2P4Between(Repo(K2P4PreviewSource), "internal static StatusPatterns.PreviewFeed StatusAt(ulong revision)", ";").Contains("current.Model.Done && (ulong)done.Head != revision ? default", StringComparison.Ordinal), "the new state's first frame marks the moved pieces as out of date");
    }

    // Line 10: a long word shown as ready, or an older preview shown as the new one, while the host works a word out.
    private static void K2P4AWordAtWorkIsNotReady()
    {
        HostPreview now = HostPreview.Read(K2P4State(7, true, computing: K2P4Work(9, 500)))!; Equal(now.Working, new WordAtWork(9, 500)); Equal(now.Id, 7UL);
        var run = new K2P4Preview(); Check(!run.Follow(K2P4State(7, true, computing: K2P4Work(9, 500))), "a word at work is taken as a preview");
        Equal(run.Model.Working, new WordAtWork(9, 500), "the window does not see the work"); Equal(HostPreview.Refusal(now, 7), HostPreview.AtWork(500), "the host's own answer at work");
        Equal(run.Refusal, HostPreview.AtWork(500)); Check(HostPreview.AtWork(500).Contains("500 turns", StringComparison.Ordinal) && !HostPreview.AtWork(500).Contains('%'), "the words at work"); Equal(run.Model.Pending!.Id, 1, "the older preview goes");
        int changes = run.Changes; run.Follow(run.Host); Equal(run.Changes, changes, "the bar is made again at every frame");
        // With no older preview the bar still says it, and nothing can be committed.
        var alone = new PreviewModel(); int told = 0; alone.Changed += () => told++; alone.Work(new WordAtWork(9, 500)); alone.Work(new WordAtWork(9, 500)); Equal((told, alone.CommitRefusal(0)), (1, HostPreview.AtWork(500)));
        Equal(PreviewWords.Of(alone).Text, "Working out 500 turns"); Equal(HostPreview.AtWork(1).Contains("1 turn ", StringComparison.Ordinal), true);
        // Once it is there it is a preview like any other, which a frame has to show first.
        Check(run.Follow(K2P4State(9)), "the finished word is not shown"); Equal(run.Model.Working, null);
        string panels = Read("app/Chrome/Ui/SessionPanels.cs"); K2P4InOrder(panels, "the bar and the panel both say it, in one way", "Said(Preview p) => Said(Model, p);", "Said(PreviewModel model, Preview p) => model.Working != null || model.Done ? PreviewWords.Of(model)", "= Said(p);", "public sealed partial class PreviewPanel", "= CommitBar.Said(Model, p);");
    }

    // Line 11: a first Esc that does not visibly end the working out, or that takes something else along.
    private static void K2P4EscEndsTheWorkFirst()
    {
        const string cancel = "operation.preview.cancel";
        var host = new K2P4Host(); Presses presses = host.Presses; host.Screen = host.Session = new Sight(10, 20, 7) { Working = 9 };
        RowPress press = presses.Take(cancel, null); Equal(presses.Refusal(press), null, "the first Esc");
        host.Session = new Sight(10, 20, 7); Equal(presses.Refusal(press), HostPreview.WorkEnded, "an Esc for a work that has ended drops the older preview");
        host.Session = new Sight(10, 20, 9); Equal(presses.Refusal(press), HostPreview.WorkEnded, "an Esc for the work drops the finished preview");
        host.Screen = new Sight(10, 20, 0) { Working = 9 }; Equal(presses.Refusal(presses.Take(cancel, null)), HostPreview.WorkEnded, "the same with no older preview");
        host.Screen = new Sight(10, 20, 7); host.Session = host.Screen with { Working = 9 }; Equal(presses.Refusal(presses.Take(cancel, null)), Presses.Replaced, "an Esc for the older preview ends a work that nobody saw");
        host.Session = host.Screen; Equal(presses.Refusal(presses.Take(cancel, null)), null, "the second Esc");
        Equal(PreviewWords.Named(9), "{\"preview\":9}");
        string source = Repo(K2P4PreviewSource), end = K2P4Method("private void EndWork(WordAtWork word, UserEvent? asked)");
        K2P4InOrder(source, "the cancel row", "case CancelRow when Model.Working is { } word: EndWork(word, asked); break;", "case CancelRow: if (preview.Cancel() is");
        K2P4InOrder(end, "the end of a work", "send(CancelRow, PreviewWords.Named(word.Id), asked)", "Take(now)", "frame.Say("); Check(!end.Contains("ClearPreview", StringComparison.Ordinal) && !end.Contains(".Cancel()", StringComparison.Ordinal), "the first Esc drops the older preview");
        // The host's clear drops the word at work along with the preview, so it is called in one place, which says so.
        Equal(System.Text.RegularExpressions.Regex.Matches(source, @"\.ClearPreview\(").Count, 1, "a clear that ends a work without a word"); K2P4InOrder(K2P4Method("private bool Clear()"), "a clear", "Model.Working", "library.ClearPreview(host)", "frame.Say(HostPreview.EndedToo(");
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"), seen = Repo(K2P4Shell + "Shell.Presses.cs");
        Check(chrome.Contains("if (_preview is not { Holds: true }) return false;", StringComparison.Ordinal), "Esc closes something else while a word is worked out"); Check(source.Contains("frame.Contexts = () => Holds ?", StringComparison.Ordinal), "the preview's keys are not read then");
        K2P4InOrder(seen, "what the solver sees", "internal Sight Seen()", "Working = repairPreview?.Stage.Working?.Id ?? 0", "internal Sight Stands()", "HostPreview.Read(library.Answer(_host))", "Working = pending?.Working?.Id ?? 0");
    }

    // Line 12: a preview, a computation or a commit of one solve that acts in another.
    private static void K2P4APreviewStaysInItsSolve()
    {
        var host = new K2P4Host(); Presses presses = host.Presses;
        foreach (string row in new[] { "operation.execute", "operation.preview.cancel", "view.preview.scrub" })
        {
            host.Session = host.Screen; RowPress press = presses.Take(row, null); host.Session = host.Screen with { Opening = 11 }; Equal(presses.Refusal(press), SessionRows.OtherSession, row);
        }
        // The switch takes the preview and the word at work off the window, and tells the solve that is open now nothing.
        var run = new K2P4Preview(); run.Model.Work(new WordAtWork(9, 500)); run.Model.Refuse("no"); run.Preview.Forget(); Equal((run.Model.Pending, run.Model.Working, run.Model.Refused, run.Preview.Facts), ((Preview?)null, (WordAtWork?)null, (string?)null, (RepairPreviewFacts?)null));
        // A staged word that a program's preview has replaced goes too, and does not come back in the next solve.
        run = new K2P4Preview(); run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!); Check(run.Stage.Word.Letters.Count > 0, "the staged word"); run.Preview.Forget(); Equal((run.Stage.Word.Letters.Count, run.Preview.Foreign), (0, (HostWord?)null), "the earlier solve's staged word stays");
        string switched = Repo(K2P4Shell + "Shell.Results.cs").Split("private void Switched(ulong revision)")[1].Split("\n    }")[0]; K2P4InOrder(switched, "a switch", "repairPreview?.Forget();", "_openRevision = revision;");
        Check(!switched.Contains("Run?.Invoke(", StringComparison.Ordinal), "the switch asks the solve that is open now to drop a preview");
        string forget = K2P4Method("internal void Forget()"); K2P4InOrder(forget, "the end of a solve", "leaves = true;", "preview.Forget();", "leaves = false;", "unread = 0;", "closing = null;");
        Check(K2P4Method("private void Changed()").Contains("if (!leaves && !Clear())", StringComparison.Ordinal), "the earlier solve's end drops a preview of this one");
        // The numbers of the previews start again in each solve: the host answers for the solve that is open, so nothing of an earlier one is kept.
        foreach (string kept in new[] { @"\bmade\s*=", @"\.Received\b", @"\bDigest\)\?" }) Check(!System.Text.RegularExpressions.Regex.IsMatch(Repo(K2P4PreviewSource), kept), "a result of the earlier solve can be shown for this one's preview: " + kept);
    }

    // F29: after Esc the views still outlined the moving set of the picked row, for its focus outlived its preview.
    private static void K2P4ACancelledRepairLetsItsRowGo()
    {
        var run = new K2P4Preview(); int left = 0; run.Preview.Left += () => left++;
        run.StageAgain(); Equal(left, 0, "another pick lets the row go");
        run.Preview.Cancel(); Equal(left, 1, "the cancel keeps the row"); run.Preview.Cancel(); Equal(left, 1, "no preview to cancel");
        // The preview of another word was no row's; its cancel brings the staged repair back.
        run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!); run.Preview.Cancel(); Equal(left, 1, "a program's word");
        run.StageAgain(); run.Preview.Take(HostWord.Read(K2P4Result(9), 9)!); run.Preview.Cancel(); Equal((left, run.Model.Pending?.WholeOnly), (1, true), "the staged repair is shown again");
        run.Preview.Leave(); Equal(left, 2, "the closed pane keeps the row");
        Check(Repo(K2P4PreviewSource).Contains("preview.Left += jumble.LeaveRepair;", StringComparison.Ordinal) && Read("app/Chrome/Ui/JumbleHost.cs").Contains("public void LeaveRepair() => Scrub.ClearFocus(Repair);", StringComparison.Ordinal), "the list does not hear it");
    }

    // F26: the orbits stand last in the protection line, and the line was cut before them. It wraps.
    private static void K2P4TheProtectionLineIsReadWhole()
    {
        string panels = Read("app/Chrome/Ui/SessionPanels.cs"), line = K2P4Between(panels, "Label protection = ", "Effects.AddChild(guard);");
        Check(line.StartsWith("ChromeWidgets.Text(p.Protection);", StringComparison.Ordinal) && line.Contains("protection.AutowrapMode = TextServer.AutowrapMode.WordSmart; protection.SizeFlagsHorizontal = SizeFlags.ExpandFill;", StringComparison.Ordinal), "the line is cut");
        // F33 in this file: a button that is cut ends at a word with a mark, so that no number loses a part of its digits.
        Equal(panels.Split("ClipText = true;").Length, panels.Split("ClipText = true; read.TextOverrunBehavior = TextServer.OverrunBehavior.TrimWordEllipsisForce;").Length, "a button is cut without a mark");
    }

    // Line 13: the program commits, chooses, ranks or steps by itself.
    private static void K2P4OnlyTheSolverCommits()
    {
        var run = new K2P4Preview(); Equal(run.Preview.CommitRefusal(null), "Commit needs the solver's action."); int at = run.Model.Scrub;
        Check(run.Preview.Scrub("back", null) is { Length: > 0 } && run.Model.Scrub == at, "the program steps by itself");
        foreach (string state in new[] { K2P4State(7, true), K2P4State(null), K2P4State(9), K2P4State(7, true, computing: K2P4Work(9, 5)) }) run.Follow(state); Equal(run.Model.Done, false, "following the host commits");
        // The preview says where its word came from, by the host's own name for it. A word from a source that the window does not
        // know, such as a research run, is shown and not committed.
        foreach (var (origin, name) in new[] { (null, "Unnamed source"), (K2P4Origin("turn"), "Turn"), (K2P4Origin("typed"), "Typed word"), (K2P4Origin("script"), "Program"), (K2P4Origin("macro"), "Saved macro"),
            (K2P4Origin("repair"), RepairPreview.Repairs), (K2P4Origin("import"), "Import"), (K2P4Origin("part", "script"), "First 3 of 7, Program") })
        {
            HostWord word = HostWord.Read(K2P4Result(9, ("effect.origin", origin)), 9)!; Equal((word.Source, word.Refusal), (name, (string?)null)); run.Preview.Take(word); Equal(run.Model.Pending!.Source, name, "the preview's source");
        }
        // The host has no name for a research run. Should it ever give one, or preview a step of the workspace, the window commits nothing of it.
        JsonNode research = K2P4Origin("typed"), part = K2P4Origin("part", "typed"); research["kind"] = "research"; part["from"]!["kind"] = "research";
        foreach (JsonNode origin in new[] { research, part, K2P4Origin("workspace"), K2P4Origin("part", "workspace") })
        {
            run = new K2P4Preview { Host = K2P4State(9, true) }; run.Preview.Take(HostWord.Read(K2P4Result(9, ("effect.origin", origin)), 9)!); Equal(run.Refusal, HostWord.UnknownSource, origin.ToJsonString()); Equal(run.Preview.PartRefusal(run.Model.Scrub), HostWord.UnknownSource, origin.ToJsonString());
        }
        Equal(HostWord.Read(K2P4Result(9).Replace("\"origin\"", "\"other\""), 9), null, "a word without a source is shown as if it had one"); run.Preview.Take(HostWord.Read(K2P4Result(9, ("effect.origin", K2P4Origin("repair"))), 9)!); run.Model.SetScrub(1); Equal(run.Preview.PartRefusal(1), RepairPreview.WholeRepair, "a part of a repair that the host previewed");
        string source = Repo(K2P4PreviewSource);
        foreach (string method in new[] { "internal void Tick()", "internal void Follow()", "private void Take(HostPreview now)", "private void Changed()", "internal void Forget()" })
            foreach (string act in new[] { "send(", "CommitWord(", "Commit(", "SetScrub(", "BuildPreview(", ".Invoke(" }) Check(!K2P4Method(method).Contains(act, StringComparison.Ordinal), method + " acts by itself: " + act);
        Check(K2P4Method("private void Commit(UserEvent? asked)").TrimStart().StartsWith("{\n            if (asked == null)", StringComparison.Ordinal), "a commit without the solver");
        K2P4InOrder(K2P4Method("private void EndWork(WordAtWork word, UserEvent? asked)"), "the end of a work", "if (asked == null)", "return;", "send(");
    }

    // Line 14: a preview pane without style slot 4, or outside the viewport.
    private static void K2P4APreviewPaneLiesInTheWindow()
    {
        var window = new PaneRect(0, 0, 1920, 1080);
        foreach (PaneRect inside in new[] { new PaneRect(0, 0, 1920, 1080), new PaneRect(1500, 700, 420, 380) }) Check(ViewPanes.Inside(window, inside), "inside: " + inside);
        foreach (PaneRect outside in new[] { new PaneRect(-1, 0, 10, 10), new PaneRect(0, -1, 10, 10), new PaneRect(1911, 0, 10, 10), new PaneRect(0, 1071, 10, 10), new PaneRect(5, 5, 0, 10) }) Check(!ViewPanes.Inside(window, outside), "outside: " + outside);
        string source = Repo(K2P4PreviewSource), openings = K2P4Between(source, "private (Rect2I Area, PaneLayout? Layout) PreviewOpenings(", "\n        }\n"), set = K2P4Between(source, "private void SetPreviewPanes(", "\n        }\n");
        K2P4InOrder(openings, "the preview's panes", "DisplayServer.WindowGetSize()", "ViewPanes.Inside(room, p.Rect)", "preview.Room(fits);", "if (!fits) return (area, main);", "ViewPanes.Layout(");
        Check(set.Contains("rect.X, rect.Y, (uint)rect.Width, (uint)rect.Height, PreviewSlot)", StringComparison.Ordinal) && source.Contains("private const uint PreviewSlot = 4;", StringComparison.Ordinal), "a preview's pane has another style");
        Check(Repo(K2P4Shell + "D02/ShellStyle.cs").Contains("library.SetViewStyle(host, 4, PreviewStyle(", StringComparison.Ordinal), "style slot 4 is not the preview's");
        // The host has no picture between a commit and the first frame of the new state: the pane is left out and asked again, and the step goes on.
        K2P4InOrder(set, "a pane without a picture", "library.SetPaneFlags(_host, first, flags) != HostLibrary.Ok", "library.ClearPane(_host, first)", "previewWaits = true;");
        Check(!set.Contains("Require(library, \"m6h_set_pane_flags\"", StringComparison.Ordinal), "a refused picture ends the step");
        K2P4InOrder(K2P4Between(Repo(K2P4Shell + "Shell.cs"), "private void SetPanes(", "\n    }\n"), "the panes stand", "panedPreview.SequenceEqual(previewPanes))", "if (previewWaits) SetPreviewPanes(library, previewFirst);", "return;");
        Check(Repo(K2P4Shell + "Shell.Unit.cs").Contains("bool hasAfter = !previewWaits && panedPreview.Any(", StringComparison.Ordinal), "an empty pane counts as a shown preview");
        // A long word's list of letters shows a part around the place, and says how many it leaves out.
        Equal(PreviewWords.Rows(3, 3), (0, 3)); Equal(PreviewWords.Rows(500, 500), (460, 500)); Equal(PreviewWords.Rows(500, 0), (0, 40)); Equal(PreviewWords.Rows(500, 100), (80, 120));
    }
}
