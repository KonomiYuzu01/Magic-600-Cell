using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// K2 wiring package P4, the view and the lost focus (P4-09): Reset view, what the window lets go of when it loses the focus,
// what still goes to the session then, and the words of an undo with nothing to take back. The rules are run here; that the
// shell uses them is read from its source, because the lab does not build the classes that take Godot's events. Program.cs
// registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P4ViewTests() => new (string, Action)[]
    {
        ("K2P4ResetNamesOneView", K2P4ResetNamesOneView),
        ("K2P4ResetRunsInEveryStart", K2P4ResetRunsInEveryStart),
        ("K2P4ResetPutsTheOpeningPictureBack", K2P4ResetPutsTheOpeningPictureBack),
        ("K2P4ResetChangesNothingElse", K2P4ResetChangesNothingElse),
        ("K2P4AHeldKeyIsNobodysAfterTheReturn", K2P4AHeldKeyIsNobodysAfterTheReturn),
        ("K2P4AGestureEndsWithoutItsRelease", K2P4AGestureEndsWithoutItsRelease),
        ("K2P4AFinishedPressIsStillSent", K2P4AFinishedPressIsStillSent),
        ("K2P4AHeldPressSendsNothing", K2P4AHeldPressSendsNothing),
        ("K2P4TheWindowLetsEverythingGo", K2P4TheWindowLetsEverythingGo),
        ("K2P4AnUndoNamesItsHistory", K2P4AnUndoNamesItsHistory),
    };

    // A member of a class in the shell's source, from its head to its end, and the words it must hold in this order.
    private static string K2P4Body(string text, string head)
    {
        string[] parts = text.Split(head);
        Check(parts.Length == 2, $"`{head}` stands {parts.Length - 1} times in the source");
        return parts[1].Split("\n    }\n")[0];
    }

    private static void K2P4InOrder(string text, string what, params string[] words)
    {
        int at = -1;
        foreach (string word in words)
        {
            int next = text.IndexOf(word, at + 1, StringComparison.Ordinal);
            Check(next > at, $"{what}: `{word}` is not there in its place"); at = next;
        }
    }

    private static void K2P4ResetNamesOneView()
    {
        foreach (var (argument, view) in new (string?, string?)[] { (null, null), ("", null), ("global", ViewPresets.Global), ("Local", ViewPresets.Local) })
        {
            Equal(CameraRows.ResetReason(argument, localDrawn: true), null, $"`{argument}`");
            Equal(CameraRows.Resets(argument, ViewPresets.Global), view ?? ViewPresets.Global, $"`{argument}`");
            Equal(CameraRows.Resets(argument, ViewPresets.Local), view ?? ViewPresets.Local, $"`{argument}` with the keys at Local");
        }
        foreach (string other in new[] { "both", "global local", "cell:3", "1" }) Equal(CameraRows.ResetReason(other, true), CameraRows.ResetForm, other);
        Equal(CameraRows.ResetReason("local", localDrawn: false), ViewPanes.NotDrawn, "a reset of a view that is not drawn");
        Equal(CameraRows.ResetReason(null, localDrawn: false), null);
        // Linked views turn with one camera, so the line names both; the zoom and the pan are the named view's alone.
        Equal(CameraRows.Opened(ViewPresets.Global, linked: false), "Global: the opening view is back");
        Equal(CameraRows.Opened(ViewPresets.Local, linked: true), "Local: the opening view is back, and Global turned with it");
        Equal(LabRegistry().Commands[CameraRows.ResetRow].Kind, "view", "Reset view is no command of the history");
    }

    private static void K2P4ResetRunsInEveryStart()
    {
        // A product solve starts without the D02 switch, and the D03 rows answer with it only: the window answers itself.
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");
        string gate = Body(chrome, "string? Unavailable(string command, string? argument) => command switch", "_ => NotHere,");
        string run = Body(chrome, "void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)", "// K2 P2: whichever call of the host");
        K2P4InOrder(gate, "the gate", "CameraRows.ResetRow when parent is Shell => CameraRows.ResetReason(argument, frame.LocalDrawn),", "_ when ShellRows.Answers(command, argument)");
        K2P4InOrder(run, "the run", "case CameraRows.ResetRow when parent is Shell", "case var d03 when ShellRows.Handles(d03, argument)");
        foreach (string line in (gate + run).Split('\n').Where(line => line.Contains("CameraRows.ResetRow", StringComparison.Ordinal)))
            Check(!line.Contains("ShellJumble.On", StringComparison.Ordinal), "Reset view asks for the D02 switch: " + line.Trim());
        // With no reason the key is the window's, with a session open as without one. A reason would hand R to the session,
        // whose own R names a grip (rust/c600-command/tests/keymap.rs, HELD).
        Sequence(Keymap.Parse(Read("data/design/keymap.json"), LabRegistry()).Bindings.Where(b => b.Command == CameraRows.ResetRow).Select(b => b.Key + " " + b.Context), new[] { "R global-view", "R local-view" });
        foreach (bool session in new[] { true, false })
            Check(SessionRows.ChromeTakes(CameraRows.ResetRow, CameraRows.ResetReason(null, false), session, false, "KeyR"), "R in Global goes to the session's router");
    }

    private static void K2P4ResetPutsTheOpeningPictureBack()
    {
        string reset = K2P4Body(Repo("renderer/shell/project/Shell.cs"), "internal bool ResetView(string view)\n    {");
        K2P4InOrder(reset, "the reset", "EndGestures();", "camera.Reset();", "D02.ShellJumble.Zoom.Reset(core);", "D02.ShellJumble.Pan.Reset(core);", "D02.ShellPick.DropClicks();");
        // The 4D turn and the 3D spin both go back, and the frame that comes sends them.
        string turn = K2P4Body(Repo("renderer/shell/project/D02/ShellCamera.cs"), "public void Reset()\n    {");
        foreach (string word in new[] { "CopyTo(Q, 0)", "CopyTo(Spin, 0)", "Dirty = true;" }) Check(turn.Contains(word, StringComparison.Ordinal), "the camera's reset has no " + word);
        // A view without an easing is at its opening zoom, so the reset ends a running one and starts none.
        string zoom = Repo("renderer/shell/project/D02/ShellZoom.cs");
        Check(zoom.Contains("if (_views.Remove(view)) _dirty.Add(view);", StringComparison.Ordinal), "the zoom's reset eases or is not sent");
        Check(zoom.Contains("_views.TryGetValue(view, out var ease) ? ease.Drawn : 1;", StringComparison.Ordinal), "a view without an easing is not at its opening zoom");
    }

    private static void K2P4ResetChangesNothingElse()
    {
        string reset = K2P4Body(Repo("renderer/shell/project/Shell.cs"), "internal bool ResetView(string view)\n    {");
        foreach (string word in new[] { "Invoke", "KeyPost", "KeyUp", "Clear", "Select", "Filter", "Layout", "Link(", "ShellScene", "ViewFields", "Preview", "library" })
            Check(!reset.Contains(word, StringComparison.Ordinal), "Reset view also touches " + word);
        // The clicks of the old camera go; what they chose before stays.
        string drop = K2P4Body(Repo("renderer/shell/project/D02/ShellPick.cs"), "public static void DropClicks()\n    {");
        Check(!drop.Contains("Selection", StringComparison.Ordinal) && !drop.Contains("Hover =", StringComparison.Ordinal), "the reset drops the selection or the hover");
    }

    private const long K2P4J = 74, K2P4Ctrl = 4194326, K2P4Left = -1;

    private static void K2P4AHeldKeyIsNobodysAfterTheReturn()
    {
        var held = new HeldInput();
        Check(held.Counts(K2P4J, true, false) && held.Counts(K2P4J, true, true), "a press or its repeat does not count");
        Check(held.Counts(K2P4Ctrl, true, false), "a second key does not count");
        held.LetGo();
        // The platform goes on with repeats while the key stays down. None is a press, and the release ends the matter.
        for (int i = 0; i < 3; i++) Check(!held.Counts(K2P4J, true, true), "a key that is still down counts after the return");
        Check(!held.Counts(K2P4J, false, false), "the release of a key let go at the loss counts");
        Check(held.Counts(K2P4J, true, false) && held.Counts(K2P4J, true, true) && held.Counts(K2P4J, false, false), "a new press does not count after the key was let go once");
        // A key let go in another window: its next press is no repeat, so it is new.
        Check(held.Counts(K2P4Ctrl, true, false), "a press after a release elsewhere does not count");
        // A key that went down in another window arrives with a repeat first.
        var other = new HeldInput();
        Check(!other.Counts(K2P4J, true, true) && !other.Counts(K2P4J, false, false) && other.Counts(K2P4J, true, false), "a key pressed in another window acts here");
        // An event that names no key is text of an input method, and passes.
        held.LetGo(); Check(held.Counts(0, true, true) && held.Counts(0, false, false), "an input method's text was held back");
    }

    private static void K2P4AGestureEndsWithoutItsRelease()
    {
        var held = new HeldInput();
        Check(held.Counts(K2P4Left, true, false) && held.Counts(K2P4J, true, false), "a press does not count");
        // Reset view ends the gestures; the keys go on, for the window still has the focus.
        held.LetGoOfPointer();
        Check(!held.Counts(K2P4Left, false, false), "the release of a gesture that a reset ended is a click");
        Check(held.Counts(K2P4J, true, true) && held.Counts(K2P4J, false, false), "a reset let a key go");
        Check(held.Counts(K2P4Left, true, false) && held.Counts(K2P4Left, false, false), "the next click does not count");
        held.Counts(K2P4Left, true, false); held.LetGo();
        Check(!held.Counts(K2P4Left, false, false), "the release of a gesture that the lost focus ended is a click");

        string shell = Repo("renderer/shell/project/Shell.cs");
        string input = K2P4Body(shell, "public override void _Input(InputEvent @event)\n    {");
        K2P4InOrder(input, "an input", "FollowSolve();", "if (!Counts(@event))", "if (@event is InputEventKey)", "SetInputAsHandled();", "return;", "_chrome?.SawInput(@event);", "menuPointer |= let;", "FollowGripInput(", "Turn(@event) | Pan(@event)", "D02.ShellPick.Click(");
        string end = K2P4Body(shell, "private void EndGestures()\n    {");
        foreach (string word in new[] { "_held.LetGoOfPointer();", "_gripPress = null;", "_camera.LetGo();", "D02.ShellLocal.Own.LetGo();", "D02.ShellJumble.Pan.LetGo();", "_viewDrag.Release()", "_contextMenuPress = false;" })
            Check(end.Contains(word, StringComparison.Ordinal), "a gesture stays: " + word);
        K2P4InOrder(K2P4Body(Repo("renderer/shell/project/D02/ShellCamera.cs"), "public void LetGo()\n    {"), "the camera", "Armed = DragKind.None;", "Dragging = false;");
        K2P4InOrder(K2P4Body(Repo("renderer/shell/project/D02/ShellPan.cs"), "public void LetGo()\n    {"), "the pan", "_view = null;", "Dragging = false;");
    }

    private static MotionKey[] K2P4Tap(string code, long at) => new MotionKey[] { new(code, code, true, false, at, AtPuzzle), new(code, code, false, false, at + 1) };

    private static void K2P4AFinishedPressIsStillSent()
    {
        // ADR-D01.55: the solver pressed and let go; only the running turn held the key back. It goes out, in its order.
        var queue = new MotionQueue(); queue.StartSweep(.22, .11);
        MotionKey[] taps = K2P4Tap("KeyJ", 1).Concat(new MotionKey[] { new("KeyK", "KeyK", true, false, 3, AtPuzzle), new("KeyK", "KeyK", true, true, 4, AtPuzzle), new("KeyK", "KeyK", false, false, 5) }).ToArray();
        Check(taps.All(key => queue.TryQueue(key, .11)), "a key passed the running turn");
        var sent = new List<MotionKey>();
        queue.DropUnfinished(); queue.Flush(sent.Add);
        Sequence(sent, taps, "a finished press was lost or changed");
        // The release of a key whose press went out before is sent as well: the session holds that key.
        queue = new MotionQueue();
        queue.TryQueue(new("KeyJ", "KeyJ", true, false, 1, AtPuzzle), .11); queue.StartSweep(.22, .11);
        var release = new MotionKey("KeyJ", "KeyJ", false, false, 2);
        Check(queue.TryQueue(release, .11), "the release overtook its press");
        sent.Clear(); queue.DropUnfinished(); queue.Flush(sent.Add); Sequence(sent, new[] { release });
    }

    private static void K2P4AHeldPressSendsNothing()
    {
        var queue = new MotionQueue(); queue.StartSweep(.22, .11);
        MotionKey[] tap = K2P4Tap("KeyJ", 1);
        // J again, and this time it stays down with its repeats; Ctrl+Enter behind it is down too.
        MotionKey[] down = { new("KeyJ", "KeyJ", true, false, 3, AtPuzzle), new("KeyJ", "KeyJ", true, true, 4, AtPuzzle), new("Enter", OutsideCommit, true, false, 5, AtPuzzle) };
        Check(tap.Concat(down).All(key => queue.TryQueue(key, .11)), "a key passed the running turn");
        var sent = new List<MotionKey>();
        queue.DropUnfinished();
        Equal(queue.Count, 2, "a press that is still held waits on");
        queue.Flush(sent.Add); Sequence(sent, tap, "a key that is only held was sent at the loss of the focus");
        // Without the rule both would turn the puzzle: that is what Flush alone sends, for a row that settles the motion first.
        foreach (MotionKey key in down) { if (queue.Active is null) queue.StartSweep(.22, .11); queue.TryQueue(key, .11); }
        sent.Clear(); queue.Flush(sent.Add); Sequence(sent, down);

        string shell = Repo("renderer/shell/project/Shell.cs");
        K2P4InOrder(K2P4Body(shell, "public override void _Notification(int what)\n    {"), "the loss", "D02.ShellMotion.Keys.DropUnfinished();", "FlushMotion();", "D02.ShellMotion.Keys.ReleaseHeldKeys();", "LetGo();");
    }

    private static void K2P4TheWindowLetsEverythingGo()
    {
        var owners = new KeyOwners();
        Check(owners.Window(K2P4J, true, false, () => true), "the window did not take its key");
        owners.LetGo();
        Check(!owners.Window(K2P4J, false, false, () => true), "a key has an owner after the loss");

        string shell = Repo("renderer/shell/project/Shell.cs"), chrome = Repo("renderer/shell/project/ShellChrome.cs");
        string loss = K2P4Body(shell, "private void LetGo()\n    {");
        K2P4InOrder(loss, "the loss", "EndGestures();", "_held.LetGo();", "_chrome?.LetGo();", "library.FocusLost(_host);");
        Check(loss.Contains("GuiCancelDrag()", StringComparison.Ordinal), "a drag of the window goes on");
        // Only the loss itself lets go, with the D02 switch and without it.
        string notified = K2P4Body(shell, "public override void _Notification(int what)\n    {");
        Check(notified.Contains("if (what == NotificationWMWindowFocusOut) LetGo();", StringComparison.Ordinal), "the loss lets nothing go without the D02 switch");
        string held = K2P4Body(chrome, "internal void LetGo()\n    {");
        foreach (string word in new[] { "_owners.LetGo();", "_previewKeys.Clear();", "_typed.End();", "_stray.Clear();", "Frame.EndCapture();" })
            Check(held.Contains(word, StringComparison.Ordinal), "the chrome keeps " + word);
        // Panels that follow keys or a drag themselves hear the same loss.
        foreach (var (file, word) in new[] { ("KeyMapPanel", "down.Clear();"), ("PaneDrag", "End(false);"), ("RadialEditor", "dragEntry = -1; dragRow = null;"), ("OrbitRail", "Armed.Release();"), ("KeyHold", "Release();") })
        {
            string heard = K2P4Body(Read($"app/Chrome/Ui/{file}.cs"), "public override void _Notification(int what)\n    {");
            Check(heard.Contains("NotificationWMWindowFocusOut", StringComparison.Ordinal) && heard.Contains(word, StringComparison.Ordinal), file + " keeps what is held");
        }
    }

    private static void K2P4AnUndoNamesItsHistory()
    {
        // The window has two histories, and the layout's own words say "layout".
        foreach (string words in new[] { SessionRows.NothingToUndo, SessionRows.NothingToRedo })
            Check(words.Contains("move history", StringComparison.Ordinal), $"`{words}` does not say which history");
        Check(SessionRows.NothingToUndo.EndsWith("nothing to undo", StringComparison.Ordinal) && SessionRows.NothingToRedo.EndsWith("nothing to redo", StringComparison.Ordinal), "the two do not say which way");
        Check(Read("app/Chrome/Model/LayoutTracker.cs").Contains("No layout change to ", StringComparison.Ordinal), "the layout's history does not name itself");
    }
}
