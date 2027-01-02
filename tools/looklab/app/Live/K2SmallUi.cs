using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Small repairs of group B in the engine, on the real controls: the opened orbit's list has its keys and Tab reaches it and leaves it, a name
// that was typed survives another question for one, and a press on what lies over the rail or the band is none on them. The shell asks the frame
// the same questions before a key or a press goes to the session. It runs within the mode k2-numbers.
internal static class K2SmallUi
{
    internal const string Revision = """{"session":"solve","epoch":1,"identity":"full","mode":"jumble_off","head":"e0","state":0,"workspace":0,"protection":0,"digest":"d0"}""";

    // The host of one orbit with five places that are not finished.
    private sealed class Places : IRailHost
    {
        public readonly List<string> Said = new();
        // Nothing is left to do in the orbit.
        public bool Done;
        public string? Prepare() => null;
        public SentCall Send(string row, string args, bool confirms) => new(SentState.NotSent);
        public void Say(string row, string why) => Said.Add(why);
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            string rows = Done ? "" : string.Join(",", new[] { (115, 77), (237, 237), (431, 512), (512, 431), (600, 115) }.Select(one => $"{{\"position\":{one.Item1},\"occupant\":{one.Item2},\"issue\":\"{(one.Item1 == one.Item2 ? "turned" : "moved")}\"}}"));
            return request.Read($"{{\"version\":1,\"read\":\"solve.unfinished\",\"request\":{request.Json},\"opening\":\"o1\",\"revision\":{Revision},\"reading\":{{\"state\":0,\"workspace\":0}},\"refused\":null,\"value\":{{\"positions\":[{rows}],\"left\":{(Done ? 0 : 5)},\"next\":null}}}}", present);
        }
    }

    internal static CommandReceipt Receipt(string opening = "o1", string revision = Revision)
    {
        var none = new HistoryPlace(null, null, 0, 0, null, null);
        return new CommandReceipt(1, "invoke", null, null, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, "solve", true, HistoryChange.None, null, 0, none, none, null, null, PictureState.Current, 1, false)
            { Opening = opening, Moment = SolveMoment.Of(opening, revision) };
    }

    public static async Task Run(ChromeFrame frame, string root)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport(); var bad = new List<string>();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) bad.Add(what); }
        async Task Push(Key key, bool shift = false) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, ShiftPressed = shift, Pressed = down }); await Frames(1); }

        // The list of the opened orbit, between two buttons.
        var host = new Places(); var page = new SolveOrbit(SeedTable.Load(Path.Combine(root, "assets", "seed_atlas.json")), host, (_, _, _) => { });
        page.Take(Receipt()); page.Open(33); for (int i = 0; i < 4; i++) page.Step(seen: true, waits: false);
        var view = new OrbitPageView(page, () => frame.Tokens, _ => { }); page.Changed += view.Refresh;
        Button Beside(string name) => new() { Name = name, Text = name, FocusMode = Control.FocusModeEnum.All };
        Button before = Beside("before"), after = Beside("after"); var column = new VBoxContainer { Size = new Vector2(700, 400) }; foreach (Control part in new Control[] { before, view, after }) column.AddChild(part);
        frame.AddChild(column); await Frames(3);
        var lines = (Control)view.FindChild(OrbitPageView.LinesName, true, false); Check(page.Lines?.Count == 5, "the fixture has no list: " + page.Count);
        string Where() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";
        static bool None(Binding _) => false;

        before.GrabFocus(); await Frames(1); foreach (string key in new[] { "Tab", "Shift+Tab" }) Check(frame.Claims(key, None), key + " on a button goes to the session");
        await Push(Key.Tab); Check(lines.HasFocus(), "Tab does not reach the list, but " + Where());
        lines.GrabFocus(); await Frames(1);
        foreach (string key in new[] { "Up", "Down", "Left", "Right", "Home", "End", "Enter", "Kp Enter", "Tab", "Shift+Tab" }) Check(frame.Claims(key, None), key + " on the list goes to the session");
        foreach (string key in new[] { "J", "5", "Space", "Ctrl+Z", "Shift+Up", "Ctrl+Left", "Alt+Home", "Shift+Enter", "Ctrl+Enter", "Escape", "F6", "PageDown" }) Check(!frame.Claims(key, None), "the list keeps " + key);
        // A preview that waits has its keys everywhere else; in the list the list goes first.
        Func<IEnumerable<string>>? contexts = frame.Contexts; frame.Contexts = () => new[] { "preview" };
        Check(frame.PreviewKey("Left", _ => true) == null && frame.PreviewKey("Right", _ => true) == null, "a waiting preview takes Left and Right from the list");
        Check(frame.PreviewKey("Escape", _ => true) != null, "the list keeps Esc from the preview"); after.GrabFocus(); await Frames(1); Check(frame.PreviewKey("Left", _ => true) != null, "Left on another control is not the preview's");
        frame.Contexts = contexts; lines.GrabFocus(); await Frames(1);
        foreach ((Key key, int? place) in new (Key, int?)[] { (Key.Down, 115), (Key.Right, 237), (Key.End, 600), (Key.Up, 512), (Key.Left, 431), (Key.Home, 115), (Key.Enter, null), (Key.KpEnter, 115) })
        { await Push(key); Check(page.Chosen?.Position == place && lines.HasFocus(), $"{key} on the list chooses {page.Chosen?.Position.ToString() ?? "nothing"} and {Where()} has the keyboard"); }
        await Push(Key.Down, shift: true); Check(page.Chosen?.Position == 115, "Shift+Down moves in the list");
        await Push(Key.Tab); Check(after.HasFocus(), "Tab does not leave the list, but goes to " + Where()); await Push(Key.Tab, shift: true); Check(lines.HasFocus(), "Shift+Tab does not go back to the list, but to " + Where());
        await Push(Key.Tab, shift: true); Check(before.HasFocus(), "Shift+Tab does not leave the list, but goes to " + Where());
        port.GuiReleaseFocus(); await Frames(1); foreach (string key in new[] { "Up", "Enter", "Tab" }) Check(!frame.Claims(key, None), key + " is a control's, and none has the keyboard");
        column.QueueFree(); await Frames(1);

        // The page of an orbit has the keyboard from its opening on, also with nothing unfinished: its keys do nothing there, and no key of
        // it goes to the camera. Escape is the page's while the keyboard is in it or nowhere. A view that was chosen keeps its keys.
        ViewChoice kept = frame.Choice; frame.Choice = new ViewChoice();
        foreach (bool done in new[] { true, false })
        {
            string of = done ? "the finished orbit" : "the unfinished orbit";
            page = new SolveOrbit(SeedTable.Load(Path.Combine(root, "assets", "seed_atlas.json")), new Places { Done = done }, (_, _, _) => { }); page.Take(Receipt()); page.Open(33); for (int i = 0; i < 4; i++) page.Step(seen: true, waits: false);
            var opened = new OrbitPageView(page, () => frame.Tokens, _ => { }) { Size = new Vector2(700, 400) }; page.Changed += opened.Refresh; frame.AddChild(opened); await Frames(3);
            Check(page.Lines?.Count == (done ? 0 : 5), "the fixture: " + page.Count); var list = (Control)opened.FindChild(OrbitPageView.LinesName, true, false);
            port.GuiReleaseFocus(); await Frames(1); Check(opened.HasEscape(frame), of + ": Escape leaves the page while nobody has the keyboard");
            opened.TakeKeyboard(frame); await Frames(1); Check(list.HasFocus() && opened.HasEscape(frame), $"{of}: its page has not the keyboard, but {Where()}");
            foreach (string key in new[] { "Left", "Right", "Up", "Down", "Home", "End", "Enter" }) Check(frame.Claims(key, None), $"{of}: {key} goes to the camera");
            foreach (Key key in new[] { Key.Right, Key.Right, Key.End, Key.Home, Key.Enter, Key.Right }) await Push(key); Check(list.HasFocus() && (done ? page.Chosen == null : page.Chosen?.Position == 237), $"{of}: its keys leave {page.Chosen?.Position.ToString() ?? "nothing"} chosen and the keyboard at {Where()}");
            // A press anywhere on the list's place gives the page the keyboard.
            port.GuiReleaseFocus(); var low = (Control)opened.FindChild("OrbitScroll", true, false); Vector2 blank = low.GetGlobalRect().End - new Vector2(30, 6);
            port.PushInput(new InputEventMouseMotion { Position = blank, GlobalPosition = blank }); foreach (bool down in new[] { true, false }) port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = blank, GlobalPosition = blank }); await Frames(1);
            Check(list.HasFocus(), $"{of}: a press on its list leaves the keyboard at {Where()}");
            port.GuiReleaseFocus(); frame.Choice.Take(ViewChoice.Local); opened.TakeKeyboard(frame); await Frames(1); Check(!list.HasFocus() && !opened.HasEscape(frame), of + ": its page takes the keys of a view that was chosen"); frame.Choice.End();
            var typing = new LineEdit(); frame.AddChild(typing); typing.GrabFocus(); opened.TakeKeyboard(frame); await Frames(1); Check(typing.HasFocus() && !opened.HasEscape(frame), of + ": its page takes the keys of a text"); typing.QueueFree(); opened.QueueFree(); await Frames(1);
        }
        frame.Choice = kept;

        // A role is pressed by Enter and by Space, so the session has neither from it.
        var role = new StripCellView(new StripCell("target", "Target", "364", "", "set"), () => frame.Tokens, true); frame.AddChild(role); role.Reached(); await Frames(2); role.GrabFocus(); await Frames(1);
        foreach (string key in new[] { "Enter", "Kp Enter", "Space", "Tab" }) Check(frame.Claims(key, None), key + " on a role goes to the session"); role.QueueFree(); await Frames(1);

        // The name for a macro: another question leaves what was typed; let go, it is gone.
        var solve = new P6Solve(StripPlaces.Load(Path.Combine(root, "assets"))); var shelves = solve.Shelves(() => frame.Tokens); SolveMacros macros = shelves.Desk.Macros; macros.Take(Receipt()); ShelfView library = shelves.Shelf; library.Size = new Vector2(500, 500); frame.AddChild(library); var step = new P5LocksUi.Each(() => { if (GodotObject.IsInstanceValid(library)) library.Step(); }); frame.AddChild(step); await Frames(3);
        Check(macros.NameWord("word[+1]") == null, "the fixture: no question"); await Frames(3); Check(library.NameField.Text == "" && library.NameField.HasFocus(), "the first question has a name, or no keyboard"); library.NameField.Text = "my swap";
        macros.NameWord("word[+8]"); await Frames(3); Check(library.NameField.Text == "my swap", $"another question leaves \"{library.NameField.Text}\" of a typed name");
        Check(library.FindChildren("*", nameof(Label), true, false).OfType<Label>().Any(line => line.Text.Contains("word[+8]", StringComparison.Ordinal)), "the question is still the first one's");
        macros.Stay(); await Frames(3); macros.NameWord("word[+1]"); await Frames(3); Check(library.NameField.Text == "", $"a name that was let go stands there again: \"{library.NameField.Text}\"");
        // A question about entries goes by itself after a turn, and what was typed waits for the next one. In another solve nothing of it is left.
        macros.Name("""{"word":{"history":{"first":1,"last":2}}}""", 2); await Frames(3); library.NameField.Text = "two turns"; macros.Take(Receipt(revision: Revision.Replace("e0", "e1", StringComparison.Ordinal))); await Frames(3);
        Check(macros.Asked == null && macros.Refused != null, "the fixture: a turn leaves the question"); macros.NameWord("word[+1]"); await Frames(3); Check(library.NameField.Text == "two turns", $"a question that went took the typed name along: \"{library.NameField.Text}\"");
        library.Visible = false; macros.Take(Receipt("o2")); macros.NameWord("word[+1]"); library.Visible = true; await Frames(3); Check(library.NameField.Text == "", $"a name of the solve before stands in this one: \"{library.NameField.Text}\""); step.QueueFree(); library.QueueFree(); shelves.Source.Free(); await Frames(1);

        // What lies over the rail or the band has the press, whatever is beneath it.
        void Point(Vector2 at) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
        frame.States.Say(Special.Recording, StateBand.Recording(true)); await Frames(3);
        RailCells rail = frame.FindChildren("*", nameof(Control), true, false).OfType<RailCells>().First(cells => cells.IsVisibleInTree()); var band = (Control)frame.FindChild("StateBandScroll", true, false);
        foreach ((string name, Control part) in new[] { ("a rail cell", (Control)rail), ("the band", band) })
        {
            Vector2 at = part.GetGlobalRect().GetCenter(); Point(at); await Frames(1); Check(frame.OwnerAt(at).On == PressOn.Keyless, $"a press on {name} takes the choice from the view");
            var over = new Panel { Position = at - new Vector2(40, 40), Size = new Vector2(80, 80) }; frame.Overlays.AddChild(over); await Frames(2); Point(at + Vector2.One); await Frames(1);
            Check(frame.OwnerAt(at + Vector2.One).On != PressOn.Keyless, $"a press on a window over {name} is one on {name}"); over.QueueFree(); await Frames(1);
        }
        Vector2 free = frame.Global.Slot.GetGlobalRect().GetCenter(); Point(free); await Frames(1); Check(frame.OwnerAt(free).On == PressOn.View, "a press on the picture of a view has no view"); frame.States.Say(Special.Recording, null); await Frames(2);
        if (bad.Count > 0) throw new Exception("the small repairs: " + string.Join("; ", bad));
        GD.Print("LOOKLAB_K2_SMALL_PASS");
    }
}
