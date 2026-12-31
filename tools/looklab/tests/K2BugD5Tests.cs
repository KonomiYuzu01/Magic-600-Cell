using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2, bug round 2, package D5: panels, settings and the palette. What must never happen, each with its test: a count that still runs is
// given up; a refusal is asked for ever, or covers another message; a word that was sent is lost or sent twice; a press goes on with a
// text that is not the one that was pressed; a question's first answer closes the window; a setting is lost without a word.
// Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2BugD5Tests() => new Action[]
    {
        K2D5ACountIsWaitedForWhileItRuns, K2D5ARefusedPieceIsAskedOnce, K2D5AFailedShowEverythingIsNoCount, K2D5AQuestionIsSeenWhileATurnPlays, K2D5AStepNamesThePaneThatMoved,
        K2D5APressEndsWithItsReason, K2D5SentWordsComeBackByHand, K2D5ABusyHostShutsNoSolve, K2D5APausedHostIsLookedAtAgain, K2D5ACheckHasTheFilesPresentNames,
        K2D5ANothingLeavesTheArrangement, K2D5AResetOfTheWindowsPanesSaysSo, K2D5ALostSettingSaysSo, K2D5AnUndoWithNothingToChangeAnswers, K2D5TheKeyboardStaysWhereOneTypes,
    }.Select(run => (run.Method.Name, run));

    // 1. The host lists the counts that wait or run, and such a one is waited for by the clock of the window's own frames.
    private static void K2D5ACountIsWaitedForWhileItRuns()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2); panel.Choose(30); panel.Choose(34);
        host.Goes("counting"); ulong job = host.State["counting"]![0]!["job"]!.GetValue<ulong>(); host.Goes("nothing"); panel.Follow(host, 2);
        host.Answers = _ => K2P5Answered("preview, sent") with { Job = job }; panel.CountConditions(host); Check(panel.Busy, "nothing is counted: " + panel.Problem);
        void Frames(int count, long each) { for (int i = 0; i < count; i++) { host.Now += each; panel.Follow(host, 2); } }
        host.Goes("counting"); Frames(8_000, 4); Check(panel.Busy && panel.Problem == null, "a count that runs is given up: " + panel.Problem);
        // The host does not list it any more. The window's own frames count, however many there are in a second, and a stall is no waiting.
        host.Goes("nothing"); Frames(2_000, 4); Check(panel.Busy, "it is given up by the number of the frames"); Frames(10, 60_000); Check(panel.Busy, "a window that stood still has waited");
        Frames(300, 4); Equal((panel.Busy, panel.Problem), (false, "Nobody knows how it ended."), "it is waited for without an end");
    }

    // 2. A refusal is an answer: it is said once, beside no other message, and goes once the host has the piece.
    private static void K2D5ARefusedPieceIsAskedOnce()
    {
        (K2P5Host inner, SolveFilter panel) = K2P5Applied(); var host = new K2D5ContextHost(inner) { Refuses = "KN4:object.unknown: no such piece" };
        for (int i = 0; i < 500; i++) panel.Select(host, 5); Equal(host.Asked, 1, "a refusal is asked again and again"); string? said = panel.Problem; Check(said != null && !panel.Told(5), "nothing is said of it");
        // Another state may have the piece.
        host.Refuses = null; inner.Twist(); panel.Follow(inner, 2); panel.Select(host, 5); Equal((host.Asked, panel.Problem), (2, null), "what was said stays"); Check(panel.Told(5), "the piece is not told");
        // A message that a press was given stands, and is not taken away.
        (inner, panel) = K2P5Applied(); host = new K2D5ContextHost(inner) { Refuses = "KN4:object.unknown: no such piece" }; inner.Answers = _ => new SentCall(SentState.NotSent, Why: "the log is full"); panel.Everything(inner); string? press = panel.Problem; Check(press != null, "the press failed without a word");
        panel.Select(host, 5); Equal(panel.Problem, press, "it covers another message"); host.Refuses = null; inner.Number++; panel.Follow(inner, 2); panel.Select(host, 5); Equal(panel.Problem, press, "it takes another message away");
    }

    private sealed class K2D5ContextHost(K2P5Host inner) : IFilterHost
    {
        public string? Refuses;
        public int Asked;
        public bool Serial(out ulong serial) => inner.Serial(out serial);
        public string Opening => inner.Opening;
        public long Now => inner.Now;
        public long Press { get; set; }
        public string? Filters() => inner.Filters();
        public (string? Answer, string? Why) Prepare(string request) => inner.Prepare(request);
        public (string? Answer, string? Why) Members(string request) => inner.Members(request);
        public (ulong? Revision, string? Why) Mask(string request, byte[] mask) => inner.Mask(request, mask);
        public (string? Answer, string? Why) Context(string request) { Asked++; return Refuses is not { } why ? inner.Context(request) : (new JsonObject { ["opening"] = "o4", ["version"] = 1, ["refused"] = new JsonObject { ["code"] = why.Split(": ")[0], ["message"] = why } }.ToJsonString(), null); }
        public SentCall Send(string row, string args, string expect) => inner.Send(row, args, expect);
    }

    // 3. "Count again" would count every piece and leave it there. The button of the press does it once more.
    private static void K2D5AFailedShowEverythingIsNoCount()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); host.Answers = _ => new SentCall(SentState.NotSent, Why: "the log is full");
        panel.Everything(host); Check(panel.Problem != null && !panel.Repeats, "Count again stands for Show everything"); int sent = host.Sent.Count; panel.Again(host); Equal(host.Sent.Count, sent, "it counts every piece");
        panel.Everything(host); Check(host.Sent.Count > sent, "the button does nothing more");
    }

    // 4. The panel draws the question at once, whatever the puzzle does.
    private static void K2D5AQuestionIsSeenWhileATurnPlays()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived); history.Watch(true); history.Press("session.rollback", "history:0", host); string yes = history.Asked!.Argument;
        history.Step(host, waits: true); Check(history.Asked is { Drawn: true }, "it is not seen while a turn plays"); Check(history.Press("session.rollback", yes, host) is { Row: "session.rollback", Confirms: true }, "a quick yes is refused");
        history.Watch(false); history.Press("session.rollback", "history:0", host); history.Step(host, waits: true); Check(history.Asked is { Drawn: false }, "a list out of sight shows a question");
    }

    // 5. The step has the name of the pane that the hand moved, or of none where that is not known.
    private static void K2D5AStepNamesThePaneThatMoved()
    {
        var model = new FrameModel(); foreach (string pane in new[] { "log", "steps", "editor" }) model.Drop(pane, FrameModel.Pair, DropZone.Right);
        var history = new LayoutHistory(); var tracker = new LayoutTracker(id => id, () => { }, history, id => id) { Last = () => model.LastFree };
        tracker.Track(() => new[] { "look", "solve", model.Store(), "off", "keys", LayoutTracker.MaximisedPart(model) }, parts => LayoutTracker.ApplyPanes(model, parts));
        foreach (string pane in new[] { "log", "editor", "steps", "log" }) { model.MoveToEdge(pane, DropZone.Bottom); tracker.Record(); Equal(history.Steps[^1].Name, "Move " + pane); model.MoveToEdge(pane, DropZone.Left); tracker.Record(); Equal(history.Steps[^1].Name, "Move " + pane); }
        // Two that change places are both the one that moved: the last one is known, and without it nobody is named.
        tracker.Last = null; model.MoveToEdge("editor", DropZone.Left); tracker.Record(); Check(history.Steps[^1].Name is "Move editor" or "Arrange panes", "a neighbour is named: " + history.Steps[^1].Name);
    }

    // 6 and 8. The press that waited is over with its true reason, and the frame makes no new one of the newer text.
    private static void K2D5APressEndsWithItsReason()
    {
        var press = new ActivatePress(); TextAsk one = K2EditorText("one"); object here = ("a", 1), there = ("a", 2);
        press.Step(here, one, null, false); Check(press.Waits, "the press does not wait for the check");
        Equal(press.Why(here, K2EditorText("two")), EditorWords.ChangedUnchecked); Equal(press.Why(there, one), EditorWords.OtherSolve); Equal(press.Why(here, one with { Modules = "pick_2" }), EditorWords.OtherUses); Equal(press.Why(here, one with { Author = "somebody else" }), EditorWords.OtherUses);
        string panel = Repo(SettingsWindow + "Editor/EditorPanel.cs");
        K2P4InOrder(panel, "the frame", "if (free && _press.Waits && !_checks.Busy)", "SyncNow();", "if (_press.Waits)", "Activate();"); K2P4InOrder(panel, "a newer text", "if (_press.Waits && !_press.For(ask))", "Say(_press.Why(Here, ask));", "_press.Ends();");
    }

    // 7. The host has the words that were sent, whatever is typed before they are read again.
    private static void K2D5SentWordsComeBackByHand()
    {
        var host = new K2RecHost(); RecordModel model = host.Model; model.Type("Mine"); model.Save(); Equal(host.Sent.Count, 1);
        model.Type("Mine."); Equal(model.Unsaved.Count, 1); model.Type("Mine"); Equal((model.Text, model.Unsaved.Count), ("Mine", 0), "a letter that is taken back brings older words"); model.Save(); Equal(host.Sent.Count, 1, "the same words are sent twice");
        model.Type("Mine too"); host.Step(); Equal((model.Text, model.Unsaved.Count), ("Mine too", 1), "a reading takes what is typed"); model.Save(); Equal(host.Sent.Count, 2); host.Step(); Equal((model.Text, model.Unsaved.Count), ("Mine too", 0));
        // Back to what stood before the words that were sent: that is a change, and it goes out.
        model.Type("Three"); model.Save(); model.Type("Mine too"); Equal(model.Unsaved.Count, 1, "the words of before are taken for the present ones"); model.Save(); host.Step(); Equal((host.Sent.Count, model.Text), (4, "Mine too"), "they are not sent"); host.Step(); Equal((model.Text, model.Unsaved.Count), ("Mine too", 0));
    }

    private static SolveTold<SolveHistoryPage> K2D5Paused(SolveTold<SolveHistoryPage> head) => head with { Value = head.Value with { Undo = new SolveAction(null, null, false, null, new SolveRefusal("KN5:capability.commits_paused", "commits are paused")) } };

    // 19 and 20. A host that cannot be asked now says nothing of the solve; and a question's first answer, which has the keyboard, closes no window.
    private static void K2D5ABusyHostShutsNoSolve()
    {
        // The commit ran on beside the frames, and its receipt is lost.
        var (host, mix, life) = K2LongActMix(); SolveTold<SolveHistoryPage>? head = null; host.Heads = () => head; host.Bends = (_, step) => { step["state"]!["end"] = null; return step; }; host.Ends(receipt: false);
        void Looks() { for (int n = 0; n < 30; n++) { host.Now += .3; mix.Step(); } }
        Looks(); Equal((mix.At, mix.Shut), (MixAt.Unknown, false), "a busy host shuts the solve"); Sequence(life.Mixing!.Answers, new[] { SessionLifecycle.CloseWord }, "the answers");
        head = K2D5Paused(K2LeftHead(K2JScramble, state: 1)); Looks(); Equal((mix.At, mix.Shut), (MixAt.Unknown, false), "paused commits shut the solve");
        head = K2LeftHead(K2JScramble, state: 1, undo: false); Looks(); Check(mix.Shut, "a solve that can only be read is not told"); SolveQuestion asked = life.Mixing!; Equal((asked.Answers[0], asked.Stays), (SessionLifecycle.CloseWord, SessionLifecycle.CloseWord), "Enter or Esc closes the window");
        Check(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Contains("question.Stays", StringComparison.Ordinal), "leaving the question gives its last answer");
    }

    // 21 and 22. An opening whose commits are paused is looked at until they are not; and a jumbled scramble that stands staged is named.
    private static void K2D5APausedHostIsLookedAtAgain()
    {
        (_, SessionLifecycle life) = K2P2Open(); SolveTold<SolveHistoryPage> head = K2LeftHead(K2JScramble, state: 1); bool paused = true; var host = new K2JMixHost("mixed") { Heads = () => paused ? K2D5Paused(head) : head }; host.Staged(); life.Mixer = host;
        for (int n = 0; n < 50; n++) { life.StepMix(); host.Now += .1; } Equal(life.Mix, null, "it is asked while the host takes no step"); paused = false; for (int n = 0; n < 50; n++) { life.StepMix(); host.Now += .1; } Sequence(life.Mixing?.Lines ?? Array.Empty<string>(), new[] { "A scramble is staged." }, "what stands");
        Equal((life.Mixing!.Answers[^1], life.Mixing!.Stays), (SessionLifecycle.CloseWord, SessionLifecycle.CloseWord));
    }

    // D-134. A file gets the archive's name while the check waits: the check has the name that the host knows.
    private static void K2D5ACheckHasTheFilesPresentNames()
    {
        const string one = "research/jumbling/restoration/16-six-jams/README.md"; string place = ResearchHome + @"archive\"; var window = new ResearchWindow(); ResearchPlay host = window.Host; ResearchDesk desk = window.Desk; host.Reads[ResearchRows.Claims] = "claims"; window.Open();
        desk.Add(new[] { place + one.Replace('/', '\\') }); window.Step(); string was = desk.Files.Single().Name; Check(was != one, "the archive's name is known before the manifest");
        host.Files = false; desk.Add(new[] { place + "MANIFEST.json" }); Equal(desk.Do(ResearchRows.CheckRun, () => new { certificate = desk.NameNow(was) }, "check").Done, true); window.Step(); Equal(host.Sent.Count(sent => sent.Row == ResearchRows.CheckRun), 0, "a check goes out while files load");
        host.Files = true; window.Step(); Equal((string)JsonNode.Parse(host.Sent.Single(sent => sent.Row == ResearchRows.CheckRun).Args)!["certificate"]!, one, "the check has a name that is gone"); Equal(desk.NameNow("another.json"), "another.json");
        Check(Read("app/Chrome/Model/ResearchReadings.cs").Contains("private Func<object> CheckArgs(string claim)", StringComparison.Ordinal), "the form's names are fixed at the press");
    }

    // D-142. A change of the window's own that turns out to be none leaves the arrangement as it is stored.
    private static void K2D5ANothingLeavesTheArrangement()
    {
        var model = new FrameModel(); model.Drop("editor", FrameModel.Pair, DropZone.Right); string before = model.Store(), inside = ""; model.Itself(() => { model.Activate("editor"); inside = model.Store(); }); Equal((inside, model.Store()), (before, before), "it is another arrangement while nothing changes");
        model.Bring("log"); string brought = model.Store(); Check(brought != before, "a pane that the window brings is not stored"); Equal((FrameModel.ArrangedIn(brought), FrameModel.ArrangedIn(before)), (before, before), "the solver's part");
    }

    // D-143. With the window's own panes alone in it, a layout is not at its preset, and there is nothing of the solver's to reset.
    private static void K2D5AResetOfTheWindowsPanesSaysSo()
    {
        var keeps = new LayoutKeeps(); var model = new FrameModel(); string own = model.Store(); string? Why(string? argument, bool rearranged = false, bool brought = false) => keeps.ResetReason(argument, "solve", rearranged, _ => true, id => id, _ => true, brought);
        model.Bring("log"); keeps.Keep("study", model.Store(), own); Equal(Why("layout:study"), "study" + LayoutKeeps.NothingOfYours); model.Drop("editor", FrameModel.Pair, DropZone.Left); keeps.Keep("study", model.Store(), own); Equal(Why("layout:study"), null, "a rearranged layout cannot be reset");
        keeps.Keep("study", own, own); Equal(Why("layout:study"), "study is at its preset already"); Equal((Why(null), Why(null, brought: true), Why(null, rearranged: true, brought: true)), ("solve is at its preset already", "solve" + LayoutKeeps.NothingOfYours, null), "the layout in use");
        // 14: what the window opens for a row is no step of the solver's.
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"); K2P4InOrder(K2P4Body(frame, "public void RevealAndFocus(DockSide side, string id, Control target)"), "RevealAndFocus", "Model.Itself(", "Model.RevealDock(side, id, Folds(side) && !Sizes.Pinned(Workspace, id))", "if (!opened) return;"); Check(frame.Contains("Model.Plain() != Model.Arranged()", StringComparison.Ordinal), "the frame does not say whose panes stand");
    }

    // D-146 and 16. A file that is damaged while the program runs, one of a later version, and one that could not be written.
    private static void K2D5ALostSettingSaysSo()
    {
        using var folder = new TestFolder(); Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path); own.Lay(look); look.HighContrast = true; own.Keep(look); File.WriteAllText(SettingsFile(folder), "{");
        look.ReducedMotion = true; Equal(own.Keep(look), "settings.json is damaged. It was kept as settings.set-aside-1.json.", "it is put aside without a word"); Check((bool)SettingsJson(folder)["high_contrast"]! && (bool)SettingsJson(folder)["reduced_motion"]! && own.Why == null, "the new file has not every setting"); Equal(own.Keep(look), null, "it is said twice");
        // What a later version does not take stays; all else is written, forth and back.
        using var later = new TestFolder(); File.WriteAllText(SettingsFile(later), """{"format":"magic600-own-settings","version":4,"marks":"few"}"""); look = SettingsLook(); own = new OwnSettings(later.Path); own.Lay(look); look.SetMark(Occasions.Orbit, false); look.HighContrast = true;
        Check(own.Keep(look)!.StartsWith(OwnChanges.NotKept + ": ", StringComparison.Ordinal), "nothing says what is not kept"); Check((bool)SettingsJson(later)["high_contrast"]!, "the rest is not written"); look.HighContrast = false; Equal(own.Keep(look), null, "the same is said again");
        Check(!(bool)SettingsJson(later)["high_contrast"]! && (string)SettingsJson(later)["marks"]! == "few", "a setting that goes back is lost: " + File.ReadAllText(SettingsFile(later)));
        // A slider that is still held as the window closes, and a file that could not be written, have one more try.
        K2P4InOrder(Repo(SettingsWindow + "D03/RowsSettings.cs"), "the close", "frame.TreeExiting += () =>", "tree.ProcessFrame -= Rests;", "if ((waits || own.Why != null) && own.Keep(appearance.Look) is { } line)");
    }

    // 16. A solve brings no theme back (owner, 28 December 2026), so the undo of an earlier sitting's theme has nothing to show: it says that.
    private static void K2D5AnUndoWithNothingToChangeAnswers()
    {
        using var folder = new TestFolder(); var host = new K2C1Host(); K2C1Window w = HandWindow(host, settings: folder); w.Tune(a => a.SetTheme("paper")); w.Frame(); w.Overlay.Settings!.Keep(w.Look); w.Arrange(.6); w.Frame();
        w = HandWindow(host.Reopened(), settings: folder); w.Press(K2C1Undo); Check(!w.Notice.Contains(OverlaySession.NothingHere, StringComparison.Ordinal) && w.Model.PairRatio == .5, "an undo that shows says so: " + w.Notice);
        w.Press(K2C1Undo); Equal((w.Look.Theme, w.Notice, w.Warned), ("paper", "Appearance: theme paper" + OverlaySession.NothingHere, false), "nothing happens, and nothing says so"); w.Press(K2C1Redo); Equal(w.Notice, "Appearance: theme paper" + OverlaySession.NothingHere);
    }

    // 10, 11 and D-170. Names and paths take an input method; a find from the editor leaves the keyboard there; Tab stops at nothing that is hidden.
    private static void K2D5TheKeyboardStaysWhereOneTypes()
    {
        foreach (string row in new[] { ResearchDesk.OpenRow, ResearchDesk.FilesRow, ResearchDesk.Import }) Check(PaletteModel.TakesOwnWords("> " + row + " C:/档案", false, false), "a path takes no input method: " + row);
        string pane = Read("app/Chrome/Ui/ResearchPane.cs"); K2P4InOrder(pane, "the hidden line", "aside.AddChild(Line(t, model, lines[line]));", "void Passed() => hidden.FocusMode = FocusModeEnum.None;"); Check(pane.Contains("\"ResearchFieldCertificate\" or \"ResearchFieldInputs\"", StringComparison.Ordinal), "the certificate and the inputs take no input method");
        Check(K2P4Body(Read("app/Chrome/Ui/RadialEditor.cs"), "private void BuildRows()").Contains("PaletteModel.TakesOwnWords(Filter.Text, false, false)", StringComparison.Ordinal), "the radial menu's finder takes no alias");
        string find = Repo(SettingsWindow + "ShellAdapters.Find.cs"); K2P4InOrder(find, "the find", "_typing = asked is { Input: \"command palette\" }", "Editor.EditorPlace.Pane", "Choice?.Back(_typing ||");
    }
}
