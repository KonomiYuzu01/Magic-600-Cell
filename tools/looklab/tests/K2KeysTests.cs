using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P2, keys and pointer as the owner picked them (B1.3, B1.5, B1.6, B1.7, H2.1 and H2.4 of 25 December
// 2026). The table of InputRoutes.cs is run row by row, then what must never happen. That the window asks the table is read
// from its source, because the lab does not build the classes that take Godot's events. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2KeysTests() => new (string, Action)[]
    {
        ("K2KeysWhereTheKeyboardIs", K2KeysWhereTheKeyboardIs),
        ("K2KeysWhatIsALetterOrADigit", K2KeysWhatIsALetterOrADigit),
        ("K2KeysInAChosenView", K2KeysInAChosenView),
        ("K2KeysNowhere", K2KeysNowhere),
        ("K2KeysOnAControlOfAPanel", K2KeysOnAControlOfAPanel),
        ("K2KeysOnAPanelWithItsOwnKeys", K2KeysOnAPanelWithItsOwnKeys),
        ("K2KeysInAFieldAndInTheEditor", K2KeysInAFieldAndInTheEditor),
        ("K2KeysInAMenuOfTheView", K2KeysInAMenuOfTheView),
        ("K2KeysInADialog", K2KeysInADialog),
        ("K2KeysOneReceiverFromPressToRelease", K2KeysOneReceiverFromPressToRelease),
        ("K2KeysAHeldKeyActsOnce", K2KeysAHeldKeyActsOnce),
        ("K2KeysNoKeyIsLostWithoutAWord", K2KeysNoKeyIsLostWithoutAWord),
        ("K2KeysAViewIsChosenAndGivenUp", K2KeysAViewIsChosenAndGivenUp),
        ("K2KeysAMeasuredRunKeepsItsKeys", K2KeysAMeasuredRunKeepsItsKeys),
        ("K2KeysTheKeyMapSaysWhatIsChosen", K2KeysTheKeyMapSaysWhatIsChosen),
        ("K2KeysF2AndF3ChooseAView", K2KeysF2AndF3ChooseAView),
        ("K2PointerADragBelongsToItsPress", K2PointerADragBelongsToItsPress),
        ("K2PointerAnotherButtonIsNobodys", K2PointerAnotherButtonIsNobodys),
        ("K2PointerWhatALeftDragIs", K2PointerWhatALeftDragIs),
        ("K2PointerAPieceDroppedOnLocal", K2PointerAPieceDroppedOnLocal),
        ("K2PointerLocalStaysWithThePieceThatATurnMoves", K2PointerLocalStaysWithThePieceThatATurnMoves),
        ("K2EscOneThingFromTheInsideOut", K2EscOneThingFromTheInsideOut),
        ("K2EscStopsOnlyWhatWasSeenReady", K2EscStopsOnlyWhatWasSeenReady),
        ("K2EscAnyOtherKeyEndsTheReadiness", K2EscAnyOtherKeyEndsTheReadiness),
        ("K2CapSevenGripsAndTheirStops", K2CapSevenGripsAndTheirStops),
        ("K2CapLettingGo", K2CapLettingGo),
        ("K2CapAnotherStateEndsTheDrag", K2CapAnotherStateEndsTheDrag),
        ("K2CapByTheKeyboard", K2CapByTheKeyboard),
        ("K2KeysTheWindowAsksTheTable", K2KeysTheWindowAsksTheTable),
        ("K2PointerTheWindowAsksTheTable", K2PointerTheWindowAsksTheTable), ("K2PointerNobodyAsksByBoxes", K2PointerNobodyAsksByBoxes),
        ("K2EscTheWindowFollowsTheOrder", K2EscTheWindowFollowsTheOrder),
    };

    private static readonly KeyAsk K2Letter = new(Single: true, Means: true), K2Enter = new(Single: false, Accept: true, ViewOnly: true, Means: true),
        K2ViewKey = new(Single: false, ViewOnly: true, Means: true), K2Other = new(Single: false, Means: true);
    private static readonly KeyRoute K2ToWindow = new(InputTo.Window), K2SaidNobody = new(InputTo.Nobody, Say: true);

    // One row of the table: a letter or a digit, Enter, a key bound in the views alone, and every other key.
    private static void K2Row(InputPlace place, KeyRoute letter, KeyRoute enter, KeyRoute viewKey, KeyRoute other)
    {
        Equal(InputRoutes.Of(place, K2Letter), letter, $"a letter, {place}");
        Equal(InputRoutes.Of(place, K2Enter), enter, $"Enter, {place}");
        Equal(InputRoutes.Of(place, K2ViewKey), viewKey, $"a key of the views, {place}");
        Equal(InputRoutes.Of(place, K2Other), other, $"another key, {place}");
    }

    private static void K2KeysWhereTheKeyboardIs()
    {
        // dialog, menu, editor, field, a panel's own keys, view, panel: the first that is there.
        InputPlace[] order = { InputPlace.Dialog, InputPlace.Menu, InputPlace.Editor, InputPlace.Field, InputPlace.OwnPanel, InputPlace.View, InputPlace.Panel };
        for (int set = 0; set < 1 << order.Length; set++)
        {
            bool[] on = Enumerable.Range(0, order.Length).Select(i => (set >> i & 1) != 0).ToArray();
            int first = Array.IndexOf(on, true);
            Equal(InputRoutes.Place(on[0], on[1], on[2], on[3], on[4], on[5], on[6]), first < 0 ? InputPlace.Nowhere : order[first], $"set {set}");
        }
        Sequence(Enum.GetValues<InputPlace>().Where(InputRoutes.EndsChoice),
            new[] { InputPlace.Panel, InputPlace.OwnPanel, InputPlace.Field, InputPlace.Editor, InputPlace.Dialog }, "what gives up the chosen view");
    }

    private static void K2KeysWhatIsALetterOrADigit()
    {
        foreach (string key in new[] { "A", "J", "Z", "0", "7", "Kp 4" }) Check(InputRoutes.Single(false, false, false, key, null), key);
        foreach (string key in new[] { "Enter", "Escape", "F2", "Space", "Left", "Kp Enter", "Slash", "" }) Check(!InputRoutes.Single(false, false, false, key, null), key);
        // On another layout the letter goes by its place, as the twist keys do.
        Check(InputRoutes.Single(false, false, false, "Semicolon", "KeyM") && InputRoutes.Single(false, false, false, "Ampersand", "Digit1"), "a key by its place");
        Check(!InputRoutes.Single(true, false, false, "Z", "KeyZ") && !InputRoutes.Single(false, true, false, "N", "KeyN") && !InputRoutes.Single(false, false, true, "Q", "KeyQ"), "a chord is no letter");
        Check(InputRoutes.Single("E") && InputRoutes.Single("Shift+E") && InputRoutes.Single("3"), "a name of the key map");
        Check(!InputRoutes.Single("Ctrl+E") && !InputRoutes.Single("Ctrl+Shift+E") && !InputRoutes.Single("F6") && !InputRoutes.Single("Shift+Slash") && !InputRoutes.Single(""), "a name of another key");
    }

    private static void K2KeysInAChosenView() => K2Row(InputPlace.View, K2ToWindow, K2ToWindow, K2ToWindow, K2ToWindow);

    private static void K2KeysNowhere() => K2Row(InputPlace.Nowhere, K2SaidNobody, K2SaidNobody, K2SaidNobody, K2ToWindow);

    // Enter presses the focused control. A letter does nothing there but say what to do.
    private static void K2KeysOnAControlOfAPanel() => K2Row(InputPlace.Panel, K2SaidNobody, new(InputTo.Panel), K2SaidNobody, K2ToWindow);

    private static void K2KeysOnAPanelWithItsOwnKeys() => K2Row(InputPlace.OwnPanel, new(InputTo.Panel), K2ToWindow, K2ToWindow, K2ToWindow);

    // Never: a letter typed in a field turns the puzzle.
    private static void K2KeysInAFieldAndInTheEditor()
    {
        foreach (var (place, to) in new[] { (InputPlace.Field, InputTo.Field), (InputPlace.Editor, InputTo.Editor) })
            K2Row(place, new(to), new(to), new(to), new(to));
    }

    private static void K2KeysInAMenuOfTheView()
    {
        KeyRoute menu = new(InputTo.Menu); K2Row(InputPlace.Menu, menu, menu, menu, menu);
        Check(!InputRoutes.EndsChoice(InputPlace.Menu), "a menu of the view gives up the view");
    }

    private static void K2KeysInADialog()
    {
        KeyRoute dialog = new(InputTo.Dialog); K2Row(InputPlace.Dialog, dialog, dialog, dialog, dialog);
        Check(InputRoutes.EndsChoice(InputPlace.Dialog), "a dialog leaves a view chosen");
    }

    // Never: a key reaches two receivers.
    private static void K2KeysOneReceiverFromPressToRelease()
    {
        foreach (InputPlace pressed in Enum.GetValues<InputPlace>())
            foreach (InputPlace later in Enum.GetValues<InputPlace>())
                foreach (KeyAsk key in new[] { K2Letter, K2Enter, K2ViewKey, K2Other })
                {
                    var routes = new InputRoutes(); InputPlace place = pressed; int asked = 0;
                    KeyRoute Ask(bool down, bool echo) => routes.Key(7, down, echo, () => { asked++; return (place, key); });
                    InputTo got = Ask(true, false).To; place = later;
                    foreach (bool echo in new[] { true, true })
                        Check(Ask(true, echo).To is var repeat && (repeat == got || (repeat == InputTo.Nobody && key.Single && got == InputTo.Window)), $"{pressed} to {later}: a repeat goes elsewhere");
                    Equal(Ask(false, false).To, got, $"{pressed} to {later}: the release goes elsewhere");
                    Equal(asked, 1, "the receiver was asked for again");
                    Equal(Ask(true, false).To, InputRoutes.Of(later, key).To, "the next press");
                }
        // The lost focus leaves no key with a receiver.
        var let = new InputRoutes(); let.Key(7, true, false, () => (InputPlace.Dialog, K2Letter)); let.LetGo();
        Equal(let.Key(7, false, false, () => throw new Exception("a release asks")), K2ToWindow);
    }

    // Never: a held key repeats a turn.
    private static void K2KeysAHeldKeyActsOnce()
    {
        var routes = new InputRoutes(); int acted = 0;
        void Send(bool down, bool echo, KeyAsk key) { if (routes.Key(7, down, echo, () => (InputPlace.View, key)).To == InputTo.Window && down) acted++; }
        Send(true, false, K2Letter); for (int i = 0; i < 20; i++) Send(true, true, K2Letter); Send(false, false, K2Letter);
        Equal(acted, 1, "a held letter");
        Send(true, false, K2Letter); Equal(acted, 2, "the same letter pressed again");
        // A key that steps, such as an arrow, still repeats where it did.
        acted = 0; routes = new(); Send(true, false, K2Other); Send(true, true, K2Other); Equal(acted, 2, "a held arrow");
    }

    // Never: a key is swallowed without a word where a command exists and cannot act.
    private static void K2KeysNoKeyIsLostWithoutAWord()
    {
        foreach (InputPlace place in Enum.GetValues<InputPlace>())
            foreach (bool single in new[] { true, false }) foreach (bool accept in new[] { true, false }) foreach (bool only in new[] { true, false }) foreach (bool means in new[] { true, false })
            {
                KeyRoute route = InputRoutes.Of(place, new(single, accept, only, means));
                if (route.To == InputTo.Nobody) Equal(route.Say, means || only, $"{place}: a key that nobody gets");
                else Check(!route.Say, $"{place}: words over a key that has a receiver");
            }
        var routes = new InputRoutes();
        Check(routes.Key(7, true, false, () => (InputPlace.Nowhere, K2Letter)).Say && !routes.Key(7, true, true, () => (InputPlace.Nowhere, K2Letter)).Say, "a held key says it again");
        Equal(ViewChoice.First("F2", "F3"), "Choose a view first: click it, or press F2 for Global or F3 for Local");
        Equal(ViewChoice.First("F2", null), "Choose a view first: click it, or press F2 for Global");
        Equal(ViewChoice.First("", "F9"), "Choose a view first: click it, or press F9 for Local");
        Equal(ViewChoice.First(null, null), "Choose a view first: click it");
    }

    private static void K2KeysAViewIsChosenAndGivenUp()
    {
        var views = new ViewChoice(); int told = 0; views.Changed += () => told++;
        Equal(views.Chosen, null, "a window starts with a view chosen"); Equal(views.Last, ViewChoice.Global);
        views.End(); Equal(told, 0);
        views.Take(ViewChoice.Local); views.Take(ViewChoice.Local);
        Equal((views.Chosen, views.Last, told), (ViewChoice.Local, ViewChoice.Local, 1));
        views.End(); Equal((views.Chosen, views.Last, told), ((string?)null, ViewChoice.Local, 2), "the view chosen last stays known");
        views.Take(ViewChoice.Global); Equal((views.Chosen, views.Last, told), (ViewChoice.Global, ViewChoice.Global, 3));
        Equal(ViewChoice.Context(null), null); Equal(ViewChoice.Context(ViewChoice.Global), "global-view"); Equal(ViewChoice.Context(ViewChoice.Local), "local-view");
        // With no view chosen the key map's chain holds no view, wherever the pointer is.
        Sequence(Keymap.Chain(null, ViewChoice.Context(null)), new[] { Keymap.Global });
        Sequence(Keymap.Chain(null, ViewChoice.Context(ViewChoice.Local)), new[] { "local-view", Keymap.Global });
    }

    private static void K2KeysAMeasuredRunKeepsItsKeys()
    {
        var views = new ViewChoice(kept: true); Equal(views.Chosen, ViewChoice.Global);
        views.End(); Equal(views.Chosen, ViewChoice.Global, "a run with nobody before it lost its view");
        views.Take(ViewChoice.Local); views.End(); Equal(views.Chosen, ViewChoice.Local);
        // Its keys go to the view that is chosen, as in every window (Q2.2), and choosing moves no focus.
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        Check(frame.Contains("if (!choice.Kept && IsInsideTree()) GetViewport().GuiReleaseFocus();", StringComparison.Ordinal), "a measured run's focus moved");
    }

    private static Keymap K2Keys(CommandRegistry registry) => Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry));

    private static void K2KeysTheKeyMapSaysWhatIsChosen()
    {
        CommandRegistry registry = K2KeysRegistry(); Keymap keys = K2Keys(registry);
        string[] none = { Keymap.Global }, local = { "local-view", Keymap.Global }, preview = { "preview", Keymap.Global };
        Equal(KeyMapModel.ChosenPlace(null, none), "no view is chosen"); Equal(KeyMapModel.ChosenPlace("Local", local), "Local is chosen");
        Equal(KeyMapModel.ChosenPlace(null, preview), "no view is chosen, a preview is open");
        Check(KeyMapModel.Header("default", none, false, false, false, null, KeyMapModel.ChosenPlace(null, none)).StartsWith("Key set: default · no view is chosen · ", StringComparison.Ordinal), "the header");
        var caps = KeyMapModel.Caps(keys, registry, none, false, false, false, new HashSet<string>(), new Dictionary<string, string>());
        KeyCap Cap(IReadOnlyList<IReadOnlyList<KeyCap>> board, string key) => board.SelectMany(row => row).First(cap => cap.Key == key);
        var waiting = KeyMapModel.Waiting(caps, false, false);
        Equal(Cap(caps, "F").State, KeyCapState.Bound); Equal(Cap(waiting, "F").State, KeyCapState.OutOfContext, "a letter that waits for a view");
        foreach (KeyCap cap in caps.SelectMany(row => row).Where(cap => !InputRoutes.Single(cap.Key))) Equal(Cap(waiting, cap.Key), cap, "another key changed");
        Sequence(KeyMapModel.Waiting(caps, true, false).SelectMany(row => row), caps.SelectMany(row => row), "a chord waits for a view");
    }

    private static CommandRegistry K2KeysRegistry()
    {
        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json"));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" }) registry.AddRows(Read("data/design/" + rows));
        return registry;
    }

    private static void K2KeysF2AndF3ChooseAView()
    {
        Keymap keys = K2Keys(K2KeysRegistry());
        foreach (string[] contexts in new[] { new[] { Keymap.Global }, new[] { "global-view", Keymap.Global }, new[] { "local-view", Keymap.Global }, new[] { "preview", Keymap.Global } })
        {
            Binding global = keys.Resolve("F2", contexts)!, local = keys.Resolve("F3", contexts)!;
            Equal((global.Command, global.Argument, global.Label), (ViewChoice.GlobalRow, (string?)null, "Choose Global"));
            Equal((local.Command, local.Argument, local.Label), (ViewPanes.LocalRow, ViewChoice.Choose, "Choose Local"));
        }
        Equal(ViewChoice.LocalRow, ViewPanes.LocalRow); Check(!InputRoutes.Single("F2") && !InputRoutes.Single("F3"), "a view's key needs a view");
    }

    // Never: a drag that began in a panel ends in the view.
    private static void K2PointerADragBelongsToItsPress()
    {
        foreach (PressOn on in Enum.GetValues<PressOn>())
        {
            var routes = new InputRoutes(); bool view = on == PressOn.View;
            // The view lies under every one of them: only the press on its own picture is the view's.
            Equal(routes.Press(1, on, ViewChoice.Global, false), view, $"a press on {on}");
            Equal(routes.Dragging, view, $"a drag from {on}"); Equal(routes.Release(1), view ? ViewChoice.Global : null, $"a release after a press on {on}");
            Equal(routes.Dragging, false); Equal(routes.Release(1), null, "a release without its press");
        }
        var ended = new InputRoutes(); ended.Press(1, PressOn.View, ViewChoice.Local, false); ended.EndDrag();
        Check(!ended.Dragging && ended.Release(1) == null, "a drag that was ended goes on");
        ended.Press(1, PressOn.View, ViewChoice.Local, false); ended.LetGo(); Equal(ended.Release(1), null, "the lost focus leaves a drag");
    }

    private static void K2PointerAnotherButtonIsNobodys()
    {
        var routes = new InputRoutes(); routes.Press(1, PressOn.View, ViewChoice.Global, false);
        Check(!routes.Press(2, PressOn.View, ViewChoice.Global, others: true) && routes.Dragging, "the second button takes the drag");
        Equal(routes.Release(2), null, "the second button clicks"); Equal(routes.Release(1), ViewChoice.Global, "the first button lost its press");
        // A release that never came, in another window, does not hold the next press back.
        routes.Press(1, PressOn.Panel, null, false);
        Check(routes.Press(2, PressOn.View, ViewChoice.Global, others: false) && routes.Release(2) == ViewChoice.Global, "a lost release holds the pointer");
    }

    // B1.5 and B1.6: from the selected piece its reference, elsewhere a turn of the view, with Ctrl always a pan.
    private static void K2PointerWhatALeftDragIs()
    {
        string? piece = ViewDrag.Reference(4, 4, 90);
        Check(piece != null && ViewDrag.Reference(4, 5, 90) == null && ViewDrag.Reference(null, 4, 90) == null && ViewDrag.Reference(4, null, null) == null, "a reference from elsewhere");
        var drag = new ViewDrag();
        Check(drag.Press(piece, false, 0, 0) && drag.Move(1, 1) == null && drag.Move(4, 0) == piece && drag.Release(), "the selected piece does not come along");
        Check(!drag.Press(null, false, 0, 0) && drag.Move(9, 9) == null && !drag.Release(), "a drag from elsewhere is no turn of the view");
        Check(!drag.Press(piece, true, 0, 0) && drag.Move(9, 9) == null, "Ctrl and drag does not pan from the selected piece");
        Check(!CapDrag.Begins(ctrl: true, 3), "Ctrl and drag does not pan from the held cap");
        string pan = Repo("renderer/shell/project/D02/ShellPan.cs"), camera = Repo("renderer/shell/project/D02/ShellCamera.cs");
        Check(pan.Contains("_view = button.CtrlPressed ? viewAt(button.Position) : null;", StringComparison.Ordinal), "the pan is not Ctrl's");
        Check(camera.Contains("CtrlPressed", StringComparison.Ordinal), "the camera does not leave Ctrl to the pan");
    }

    // H2.4, its first part: the selected piece dropped on Local is what Local frames, whatever was named or switched off.
    private static void K2PointerAPieceDroppedOnLocal()
    {
        var plan = new LocalPlan(jumble: true);
        plan.Follow(null, 0, 7); plan.Follow(12, 0, 7); Equal(plan.Framed, 12, "a cap named after the pick");
        plan.Aim(7); Equal(plan.Follow(12, 0, 7), 7, "the drop"); Check(plan.BySelection, "the drop frames no selection");
        Equal(plan.Follow(13, 0, 7), 13, "the next name goes by the rule");
        plan = new LocalPlan(jumble: false) { AutoFrame = false };
        Equal(plan.Follow(null, null, 7), 0); plan.Aim(7); Equal(plan.Follow(null, null, 7), 7, "with auto-framing off");
        Equal(plan.Follow(null, null, 9), 0, "a later pick with auto-framing off"); Equal(plan.Follow(null, null, null), 0);
    }

    // F17: after a turn Local fell back to C1, though the selected piece still had a cell. A turn moves the piece and is no new pick.
    private static void K2PointerLocalStaysWithThePieceThatATurnMoves()
    {
        object pick = "a pick", later = "a later pick";
        var plan = new LocalPlan(jumble: false);
        Equal(plan.Follow(null, null, 27, pick), 27); Equal(plan.Follow(null, null, null, pick, awaited: true), 27, "Local jumps while the host is asked where the piece is");
        Equal(plan.Follow(null, null, 27, pick), 27, "the turn left the piece in its cell"); Equal(plan.Follow(null, null, 40, pick), 40, "the turn took the piece to another cell");
        Equal(plan.Follow(null, null, null, pick), 0, "a piece off the lattice has no cell"); Equal(plan.Follow(null, null, 41, pick), 41, "it is back on the lattice"); Equal(plan.Follow(null, null, null), 0, "the selection is cleared");
        // A cap that was named after the pick stays, whatever a turn does to the piece; the next pick takes Local, in the same cell too.
        plan = new LocalPlan(jumble: true); plan.Follow(null, 0, 27, pick); Equal(plan.Follow(91, 91, 27, pick), 91); Equal(plan.Follow(91, 91, null, pick, awaited: true), 91); Equal(plan.Follow(91, 91, 40, pick), 91, "a turn takes Local from the named cap");
        Equal(plan.Follow(91, 91, 40, later), 40, "a new pick");
        plan = new LocalPlan(jumble: false) { AutoFrame = false }; plan.Follow(null, null, 7, pick); plan.Aim(7, pick); Equal(plan.Follow(null, null, 7, pick), 7, "the drop");
        // The three places that ask where the selected piece is now ask in one way.
        string local = Repo(K2P4Shell + "D02/ShellLocal.cs"), grip = Repo(K2P4Shell + "D02/ShellGrip.cs"), rows = Repo(K2P4Shell + "D03/RowsD.cs");
        Check(local.Contains("ShellPick.NowAt((ulong)ShellJumble.Feed.State.Revision)?.Cell", StringComparison.Ordinal) && grip.Contains("if (ShellPick.NowAt(_adopted()) is not { } selection)", StringComparison.Ordinal)
            && rows.Contains("ShellPick.NowAt((ulong)ShellJumble.Feed.State.Revision) is { } picked", StringComparison.Ordinal), "a place of another state is compared by its revision");
    }

    private static void K2EscOneThingFromTheInsideOut()
    {
        // What is there, from the inside out, and what the Esc then does.
        for (int set = 0; set < 256; set++)
        {
            bool popUp = (set & 1) != 0, map = (set & 2) != 0, tuning = (set & 4) != 0, preview = (set & 8) != 0, job = (set & 16) != 0, seen = (set & 32) != 0, frame = (set & 64) != 0, drawer = (set & 128) != 0;
            EscAct want = popUp ? EscAct.PopUp : map ? EscAct.KeyMap : drawer ? EscAct.Drawer : tuning ? EscAct.Tuning : preview ? EscAct.Preview : job && seen ? EscAct.Stop : job ? EscAct.Ready : frame ? EscAct.Frame : EscAct.Nothing;
            Equal(EscOrder.Next(popUp, map, drawer, tuning, preview, job, seen, frame), want, $"set {set}");
            Equal(EscOrder.BeforePreview(popUp, map, drawer, tuning), popUp || map || drawer || tuning, $"set {set}");
        }
        // A pop-up over a preview over a job: four presses, and only the fourth stops the job.
        Sequence(new[] { EscOrder.Next(true, false, false, false, true, true, false, false), EscOrder.Next(false, false, false, false, true, true, false, false),
            EscOrder.Next(false, false, false, false, false, true, false, false), EscOrder.Next(false, false, false, false, false, true, true, false) },
            new[] { EscAct.PopUp, EscAct.Preview, EscAct.Ready, EscAct.Stop });
    }

    // Never: Esc stops a job that the solver did not see being readied.
    private static void K2EscStopsOnlyWhatWasSeenReady()
    {
        var ready = new ReadiedStop(); var jobs = new FeedbackModel { ArmsFirst = true };
        int id = jobs.Start("Search", "test", false).Id;
        Check(!ready.Seen(jobs.Armed, 100), "a job is ready by itself");
        Equal(EscArm.Press(jobs), EscStep.Armed); ready.Readied(jobs.Armed, 100);
        Check(!ready.Seen(jobs.Armed, 100), "seen before a frame was drawn"); Check(ready.Seen(jobs.Armed, 101), "not seen after a frame");
        jobs.Disarm(); Check(!ready.Seen(jobs.Armed, 102), "a readiness that ended is still seen");
        // Another job became the latest: its stop was never ready.
        int other = jobs.Start("Replay", "test", false).Id; Check(!ready.Seen(other, 103) && other != id, "another job's stop");
        Equal(EscArm.Press(jobs), EscStep.Armed, "the first Esc after that stops a job");
    }

    private static void K2EscAnyOtherKeyEndsTheReadiness()
    {
        string saw = K2P4Body(Repo(K2P4Shell + "ShellChrome.cs"), "internal void SawInput(InputEvent input)\n    {");
        K2P4InOrder(saw, "what ends the readiness", "InputEventMouseButton { Pressed: true }) { jobs.Disarm(); return; }", "InputEventKey { Pressed: true, Echo: false } key) return;",
            "if (Frame.OpenOverlay != null || Routes.BeforePreview) { jobs.Disarm(); return; }", "!= KeyMapModel.StopRow) jobs.Disarm();");
        Check(!saw.Contains("Key.Shift", StringComparison.Ordinal), "a modifier between two Esc leaves the stop ready");
        Check(K2P4Body(Repo(K2P4Shell + "ShellChrome.cs"), "internal void LetGo()\n    {").Contains("_stopArm?.Disarm();", StringComparison.Ordinal), "the lost focus leaves the stop ready");
    }

    // The stops of the corners and the edges of a cap, as a source would name them. Only the named ones exist.
    private sealed class K2Stops : ICapStops
    {
        public readonly Dictionary<int, CapStop[]> Of = new(); public bool Known = true;
        public IReadOnlyList<CapStop>? Stops(int cap, int grip, ulong revision) => !Known ? null : cap == 5 && Of.TryGetValue(grip, out CapStop[]? stops) ? stops : Array.Empty<CapStop>();
    }
    private static K2Stops K2Corner() { var stops = new K2Stops(); stops.Of[2] = new CapStop[] { new(41, 120), new(42, -120) }; stops.Of[5] = new CapStop[] { new(77, 180) }; return stops; }

    private static void K2CapSevenGripsAndTheirStops()
    {
        Equal((CapDrag.Corners, CapDrag.Edges, CapDrag.Grips), (4, 3, 7));
        var drag = new CapDrag(K2Corner());
        foreach (int grip in new[] { -1, 7, 99 }) Check(!drag.Press(5, grip, 1, 0) && !drag.Holds, $"grip {grip}");
        for (int grip = 0; grip < 7; grip++)
        {
            Check(CapDrag.Begins(false, grip) && drag.Press(5, grip, 1, 10), $"grip {grip}");
            Sequence(drag.Stops.Select(s => s.Item), grip == 2 ? new ulong[] { 41, 42 } : grip == 5 ? new ulong[] { 77 } : Array.Empty<ulong>(), $"the stops of grip {grip}");
        }
        Check(!CapDrag.Begins(false, null), "a drag from the cap's middle");
        // Unknown stops and a stop at rest are no stops.
        var unknown = K2Corner(); unknown.Known = false; drag = new(unknown); drag.Press(5, 2, 1, 0); drag.Move(120, 1); Check(drag.Stops.Count == 0 && drag.On == null && drag.Release(1) == null, "a stop that nobody named");
        var rest = new K2Stops(); rest.Of[2] = new CapStop[] { new(1, 0), new(2, 360), new(3, double.NaN) }; drag = new(rest); drag.Press(5, 2, 1, 0); Equal(drag.Stops.Count, 0, "a stop at rest");
    }

    private static CapDrop? K2Turned(double from, params double[] through)
    {
        var drag = new CapDrag(K2Corner()); drag.Press(5, 2, 9, from);
        foreach (double angle in through) drag.Move(angle, 9);
        CapDrop? drop = drag.Release(9); Check(!drag.Holds && drag.Turned == 0 && drag.Release(9) == null, "the drag goes on after its release");
        return drop;
    }

    // Letting go on a stop names that one turn for a preview. Elsewhere nothing. No answer commits.
    private static void K2CapLettingGo()
    {
        Equal(K2Turned(0, 60, 120), new CapDrop(5, new(41, 120), 9)); Equal(K2Turned(0, -60, -120), new CapDrop(5, new(42, -120), 9));
        Equal(K2Turned(0, 60, 120 - CapDrag.Reach)?.Stop.Item, 41ul); Equal(K2Turned(0, 60, 120 + CapDrag.Reach)?.Stop.Item, 41ul);
        Equal(K2Turned(0, 60, 119 - CapDrag.Reach), null, "before the stop"); Equal(K2Turned(0, 60, 121 + CapDrag.Reach), null, "past the stop");
        Equal(K2Turned(0), null, "a click on a grip"); Equal(K2Turned(0, 60, 120, 60, 0), null, "the hand went back");
        // Over the seam of the angle, and the long way round to the same place.
        Equal(K2Turned(170, -130, -70)?.Stop.Item, 41ul); Equal(K2Turned(0, 90, 180, -120)?.Stop.Item, 42ul);
        Equal(K2Turned(0, 60, double.NaN, 120)?.Stop.Item, 41ul, "a pointer without a direction");
        // CapDrop holds the cap, the stop and the revision, and CapDrag has no other answer.
        Sequence(typeof(CapDrop).GetProperties().Select(p => p.Name).Where(n => n != "EqualityContract").OrderBy(n => n, StringComparer.Ordinal), new[] { "Cap", "Revision", "Stop" });
        string model = Read("app/Chrome/Model/CapDrag.cs");
        Check(!model.Contains("Commit(", StringComparison.Ordinal) && !model.Contains("Execute", StringComparison.Ordinal), "the drag runs something");
    }

    private static void K2CapAnotherStateEndsTheDrag()
    {
        var drag = new CapDrag(K2Corner()); drag.Press(5, 2, 9, 0); drag.Move(120, 9); Equal(drag.On?.Item, 41ul);
        Equal(drag.Release(10), null, "a turn of a state that is gone");
        drag.Press(5, 2, 9, 0); drag.Move(60, 9); drag.Move(120, 10); Check(!drag.Holds && drag.Release(9) == null, "the drag outlives its state");
        drag.Press(5, 2, 9, 0); drag.Move(120, 9); drag.LetGo(); Equal(drag.Release(9), null, "Esc or the lost focus");
        drag.Press(5, 2, 9, 0); drag.Move(120, 9); Check(!drag.Press(5, 8, 9, 0) && drag.Release(9) == null, "a press beside the grips leaves the drag before it");
    }

    private static void K2CapByTheKeyboard()
    {
        var drag = new CapDrag(K2Corner()); Check(!drag.Step(1, 9), "a step without a grip");
        drag.Press(5, 1, 9, 0); Check(!drag.Step(1, 9) && drag.Turned == 0, "a step to a stop that is not there");
        drag.NextGrip(1); Equal(drag.Grip, 2); Check(drag.Step(1, 9), "right"); Equal(drag.On?.Item, 41ul);
        Check(drag.Step(1, 9), "right again"); Equal(drag.On?.Item, 42ul); Check(drag.Step(-1, 9) && drag.Step(-1, 9), "back to rest"); Near(drag.Turned, 0, 1e-9); Equal(drag.On, null);
        Check(drag.Step(-1, 9), "left"); Equal(drag.On?.Item, 42ul); drag.NextGrip(1); Equal((drag.Grip, drag.Turned), (3, 0d), "Tab keeps the turn of the grip before");
        drag.NextGrip(-1); drag.NextGrip(-1); drag.NextGrip(-1); drag.NextGrip(-1); Equal(drag.Grip, 6, "Tab goes round");
        drag.NextGrip(-1); drag.Step(1, 9); Equal(drag.Release(9)?.Stop.Item, 77ul, "Enter lets go on the stop");
        drag.Press(5, 2, 9, 0); Check(!drag.Step(1, 10) && !drag.Holds, "a step at another state");
    }

    private static void K2KeysTheWindowAsksTheTable()
    {
        string shell = Repo(K2P4Shell + "Shell.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), routes = Repo(K2P4Shell + "Shell.Input.cs"), frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        string input = K2P4Body(shell, "public override void _Input(InputEvent @event)\n    {");
        // Nobody's key is stopped before the preview, the frame and the session can get it.
        K2P4InOrder(input, "a key", "_chrome?.SawInput(@event);", "_chrome?.NobodyTakes(previewKey) == true", "_chrome?.TakePreviewKey(previewKey) == true", "SetInputAsHandled();", "return;", "FollowGripInput(", "chrome.Takes(turn)");
        string nobody = K2P4Body(routes, "internal bool NobodyTakes(InputEventKey key, bool typed)\n    {");
        K2P4InOrder(nobody, "nobody's key", "if (Views.Kept", "_routes.Key(", "Follow();", "return (Place(), Ask(key));", "if (route.To != InputTo.Nobody) return false;", "if (route.Say && !typed) SayFirst(", "return true;");
        // The choice ends with the focus, a dialog, a press elsewhere and a step in which something else has the keyboard.
        Check(K2P4Body(chrome, "internal void LetGo()\n    {").Contains("Routes.LetGo();", StringComparison.Ordinal) && K2P4Body(routes, "internal void LetGo()\n    {").Contains("Views.End();", StringComparison.Ordinal), "the lost focus keeps a view");
        Check(K2P4Body(chrome, "internal void FrameBegan()\n    {").Contains("Routes.Follow();", StringComparison.Ordinal), "nothing looks where the keyboard went");
        Check(K2P4Body(routes, "internal void Follow()\n    {").Contains("InputRoutes.EndsChoice(Place())", StringComparison.Ordinal), "a text keeps the view");
        // The frame's rows, its border and its notices follow the choice; a letter that a panel left is not run either.
        K2P4InOrder(K2P4Body(frame, "public bool Press(string key)\n    {"), "a letter that a panel left", "bool waits = OpenOverlay == null && KeysWait && InputRoutes.Single(key);", "if (!waits && ", "HostKeys.TryGetValue(",
            "if (waits) { KeyWaits?.Invoke(key); return false; }", "Keys?.Resolve(key, KeyContexts())");
        Check(frame.Contains("ViewChoice.Context(choice.Chosen))", StringComparison.Ordinal) && frame.Contains("view.SetFocused(choice.Chosen == view.ViewName);", StringComparison.Ordinal), "the frame does not follow the choice");
        Check(chrome.Contains("Routes = new WindowInput(frame, () => keyMap, () => Tuning, WindowInput.Measured);", StringComparison.Ordinal), "the window has no choice");
        K2P4InOrder(chrome, "the rows", "case ViewChoice.GlobalRow: Routes.Choose(ViewChoice.Global); break;", "case ViewPanes.LocalRow when argument == ViewChoice.Choose: frame.LocalHide.Set(false); Routes.Choose(ViewChoice.Local); break;", "case ViewPanes.LocalRow: frame.LocalHide.Toggle();");
    }

    private static void K2PointerTheWindowAsksTheTable()
    {
        string shell = Repo(K2P4Shell + "Shell.cs"), routes = Repo(K2P4Shell + "Shell.Input.cs");
        string input = K2P4Body(shell, "public override void _Input(InputEvent @event)\n    {");
        K2P4InOrder(input, "the pointer", "menuPointer |= let;", "menuPointer |= RoutePointer(@event, let);", "FollowGripInput(@event, menuPointer);", "FollowViewDrag(@event)", "Turn(@event) | Pan(@event)",
            "if (D02.ShellJumble.On && _session && !menuPointer)", "D02.ShellJumble.Zoom.Follow(@event, ViewAt)");
        string route = K2P4Body(routes, "private bool RoutePointer(InputEvent input, bool let)\n    {");
        K2P4InOrder(route, "the gate", "gate.See(input, at => ViewAt(at)", "PointerWord.Drop", "DropOnLocal(", "PointerWord.Cut", "EndGestures();", "PointerWord.Away", "ShellPick.Point(null);", "_menuPointer |= others;", "return others;");
        string gate = Read("app/Chrome/Ui/PointerGate.cs");
        K2P4InOrder(gate, "the gate's words", "MouseButton.WheelUp", "frame.Over(wheel.Position) != null ? PointerWord.No", "{ Pressed: true } down:", "Press(down, drawn(down.Position))", "routes.Release(", "if (From == null || let) return PointerWord.No;", "frame.Over(up.Position) != null ? PointerWord.Cut",
            "InputEventMouseMotion { ButtonMask: not 0 }:", "routes.Dragging ?", "frame.Over(move.Position) != null ? PointerWord.Away");
        foreach (string head in new[] { "private bool Turn(InputEvent input)\n    {", "private ulong? ViewAt(Vector2 point)\n    {" })
            Check(K2P4Body(shell, head).Contains("if (_menuPointer)", StringComparison.Ordinal), head + " does not ask the gate");
        Check(K2P4Body(shell, "private void EndGestures()\n    {").Contains("_chrome?.Routes.EndDrag();", StringComparison.Ordinal), "a drag that was ended goes on");
        // Never: a drag moves the puzzle's state. The pointer's half sends nothing to the session.
        foreach (string call in new[] { "SendTurn", "PostKey", "Execute", "RunAsked", "_hostLibrary", "SessionGate", "Gate." }) Check(!routes.Contains(call, StringComparison.Ordinal) && !gate.Contains(call, StringComparison.Ordinal), "the pointer's half calls " + call);
    }

    // K0: whose a point of an opening is, one place says (ChromeFrame.OwnerAt), which goes by what stands on the screen. Nobody asks a part where it
    // lies: each part that was asked so was forgotten once. What the program draws over the views stands in Frame.OnViews, below all that may cover it.
    private static void K2PointerNobodyAsksByBoxes()
    {
        foreach (string file in new[] { "renderer/shell/project", "tools/looklab/app/Chrome/Ui" }.SelectMany(folder => Directory.EnumerateFiles(Path.Combine(Root, folder), "*.cs", SearchOption.AllDirectories)).Where(file => !file.Contains(Path.DirectorySeparatorChar + ".godot")))
            foreach (Match old in Regex.Matches(Regex.Replace(File.ReadAllText(file), @"//[^\n]*", ""), @"\b(OverlayAt|OnBand|OnDrawer|OnSeatDrawer|OverViews|OnCheckList|OnRecord|Besides)\("))
                Check(false, $"{Path.GetFileName(file)} asks a part where it lies: {old.Value}");
        foreach (string part in new[] { "Piece", "Signs", "Find", "Strip", "Marks" }) Check(Repo(K2P4Shell + $"ShellAdapters.{part}.cs").Contains("Frame.OnViews.AddChild(", StringComparison.Ordinal), part + " draws over what covers the views");
        foreach (string pane in new[] { "Past", "Own" }) Check(Regex.IsMatch(Repo(K2P4Shell + $"ShellAdapters.{pane}.cs"), @"private bool In" + pane + @"\(Vector2 point\)[^;]*_chrome\?\.Frame\.Over\(point\) is null;"), "a press on what lies over the pane turns it: " + pane);
    }

    private static void K2EscTheWindowFollowsTheOrder()
    {
        string chrome = Repo(K2P4Shell + "ShellChrome.cs");
        string close = chrome.Split("case \"transient.close\":\n")[1].Split("break;\n")[0];
        K2P4InOrder(close, "Esc", "if (frame.OpenOverlay is { } open) open.Close();", "Shown.Pinned: true", "Tuning.Escape()", "else if (_preview is { Pending: true }) ExecuteAt(ShellPreview.CancelRow, null, null, asked);", "EscStops(", "FocusMode", "PairMaximised");
        // The preview's own Esc waits for what lies nearer, by whichever way the key came.
        Check(chrome.Contains("if (binding.Command == ShellPreview.CancelRow && Routes.BeforePreview) return false;", StringComparison.Ordinal), "the preview's key goes before a pop-up");
        Check(chrome.Contains("if (binding.Command == ShellPreview.CancelRow && Routes.BeforePreview) binding = binding with { Command = KeyMapModel.StopRow, Label = null };", StringComparison.Ordinal), "the frame's key goes before a pop-up");
        K2P4InOrder(chrome, "a stop", "if (Routes.TooSoon(feedback.Armed)) return true;", "switch (EscArm.Press(feedback))", "case EscStep.Armed: Routes.Readied(feedback.Armed);");
    }
}
