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
    private const string Revision = """{"session":"solve","epoch":1,"identity":"full","mode":"jumble_off","head":"e0","state":0,"workspace":0,"protection":0,"digest":"d0"}""";

    // The host of one orbit with five places that are not finished.
    private sealed class Places : IRailHost
    {
        public readonly List<string> Said = new();
        public string? Prepare() => null;
        public SentCall Send(string row, string args, bool confirms) => new(SentState.NotSent);
        public void Say(string row, string why) => Said.Add(why);
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            string rows = string.Join(",", new[] { (115, 77), (237, 237), (431, 512), (512, 431), (600, 115) }.Select(one => $"{{\"position\":{one.Item1},\"occupant\":{one.Item2},\"issue\":\"{(one.Item1 == one.Item2 ? "turned" : "moved")}\"}}"));
            return request.Read($"{{\"version\":1,\"read\":\"solve.unfinished\",\"request\":{request.Json},\"opening\":\"o1\",\"revision\":{Revision},\"reading\":{{\"state\":0,\"workspace\":0}},\"refused\":null,\"value\":{{\"positions\":[{rows}],\"left\":5,\"next\":null}}}}", present);
        }
    }

    private static CommandReceipt Receipt(string opening = "o1", string revision = Revision)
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

        // A role is pressed by Enter and by Space, so the session has neither from it.
        var role = new StripCellView(new StripCell("target", "Target", "364", "", "set"), () => frame.Tokens, true); frame.AddChild(role); role.Reached(); await Frames(2); role.GrabFocus(); await Frames(1);
        foreach (string key in new[] { "Enter", "Kp Enter", "Space", "Tab" }) Check(frame.Claims(key, None), key + " on a role goes to the session"); role.QueueFree(); await Frames(1);

        // The name for a macro: another question leaves what was typed; let go, it is gone.
        var macros = new SolveMacros(clock: () => 0); macros.Take(Receipt()); var library = new SolveMacrosPanel(macros, () => frame.Tokens) { Size = new Vector2(500, 500) }; frame.AddChild(library); await Frames(3);
        Check(macros.NameWord("word[+1]") == null, "the fixture: no question"); await Frames(3); Check(library.NameField.Text == "" && library.NameField.HasFocus(), "the first question has a name, or no keyboard"); library.NameField.Text = "my swap";
        macros.NameWord("word[+8]"); await Frames(3); Check(library.NameField.Text == "my swap", $"another question leaves \"{library.NameField.Text}\" of a typed name");
        Check(library.FindChildren("*", nameof(Label), true, false).OfType<Label>().Any(line => line.Text.Contains("word[+8]", StringComparison.Ordinal)), "the question is still the first one's");
        macros.Stay(); await Frames(3); macros.NameWord("word[+1]"); await Frames(3); Check(library.NameField.Text == "", $"a name that was let go stands there again: \"{library.NameField.Text}\"");
        // A question about entries goes by itself after a turn, and what was typed waits for the next one. In another solve nothing of it is left.
        macros.Name("""{"word":{"history":{"first":1,"last":2}}}""", 2); await Frames(3); library.NameField.Text = "two turns"; macros.Take(Receipt(revision: Revision.Replace("e0", "e1", StringComparison.Ordinal))); await Frames(3);
        Check(macros.Asked == null && macros.Refused != null, "the fixture: a turn leaves the question"); macros.NameWord("word[+1]"); await Frames(3); Check(library.NameField.Text == "two turns", $"a question that went took the typed name along: \"{library.NameField.Text}\"");
        library.Visible = false; macros.Take(Receipt("o2")); macros.NameWord("word[+1]"); library.Visible = true; await Frames(3); Check(library.NameField.Text == "", $"a name of the solve before stands in this one: \"{library.NameField.Text}\""); library.QueueFree(); await Frames(1);

        // What lies over the rail or the band has the press, whatever is beneath it.
        void Point(Vector2 at) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
        frame.States.Say(Special.Recording, StateBand.Recording(true)); await Frames(3);
        RailCells rail = frame.FindChildren("*", nameof(Control), true, false).OfType<RailCells>().First(cells => cells.IsVisibleInTree()); var band = (Control)frame.FindChild("StateBandScroll", true, false);
        foreach ((string name, Control part) in new[] { ("a rail cell", (Control)rail), ("the band", band) })
        {
            Vector2 at = part.GetGlobalRect().GetCenter(); Point(at); await Frames(1); Check(frame.Keyless(at), $"a press on {name} takes the choice from the view");
            var over = new Panel { Position = at - new Vector2(40, 40), Size = new Vector2(80, 80) }; frame.Overlays.AddChild(over); await Frames(2); Point(at + Vector2.One); await Frames(1);
            Check(!frame.Keyless(at + Vector2.One), $"a press on a window over {name} is one on {name}"); over.QueueFree(); await Frames(1);
        }
        Vector2 free = frame.Global.Slot.GetGlobalRect().GetCenter(); Point(free); await Frames(1); Check(!frame.Keyless(free), "a press on the picture of a view has no view"); frame.States.Say(Special.Recording, null); await Frames(2);
        // Esc closes the whole message in Problems, and the row that it came from has the keyboard.
        var faults = new FeedbackModel(); faults.Report(Severity.Error, "`unit` is not bound", "Untitled script 1", 3);
        var problems = new FeedbackPanel(faults, FeedbackPanel.Kind.Problems, () => frame.Tokens) { Size = new Vector2(700, 200) }; frame.AddChild(problems); problems.Refresh(); await Frames(2);
        Button all = problems.FindChildren("*", nameof(Button), true, false).OfType<Button>().First(button => button.Text == "Show all"); var whole = (Control)problems.FindChild("WholeProblem", true, false);
        all.EmitSignal(BaseButton.SignalName.Pressed); await Frames(1); Check(whole.Visible && whole.HasFocus(), "the fixture: no whole message"); await Push(Key.Escape); Check(!whole.Visible && all.HasFocus(), "Esc leaves the whole message, and the keyboard with " + Where());
        Check(!problems.CloseWhole(), "a box that is closed is closed again"); all.EmitSignal(BaseButton.SignalName.Pressed); port.GuiReleaseFocus(); Check(problems.CloseWhole() && !whole.Visible && !all.HasFocus(), "closed from elsewhere it takes the keyboard"); problems.QueueFree(); await Frames(1);

        await Sheets(frame, root, Frames, Check);
        if (bad.Count > 0) throw new Exception("the small repairs: " + string.Join("; ", bad));
        GD.Print("LOOKLAB_K2_SMALL_PASS");
    }

    // Every sheet, question, menu and finder there is: while it is open the keyboard goes round inside it, and no key reaches a control
    // behind it. They are found as what derives from ChromeOverlay, so a new one is in the walk, or stops it, by itself.
    private static async Task Sheets(ChromeFrame frame, string root, Func<int, Task> frames, Action<bool, string> check)
    {
        Viewport port = frame.GetViewport(); int pressed = 0;
        void Strike(Key key, bool shift = false, char sign = '\0') { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, ShiftPressed = shift, Unicode = sign, Pressed = down }); }
        async Task Push(Key key, bool shift = false, char sign = '\0') { Strike(key, shift, sign); await frames(1); }
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/command-table.json"))); Keymap keymap = frame.Keys!;
        Func<string, string?, string?> may = (_, _) => null;
        object Give(Type type) => type == typeof(Func<TokenSet>) ? () => frame.Tokens : type == typeof(CommandRegistry) ? registry : type == typeof(Keymap) ? keymap : type == typeof(Func<Keymap>) ? () => keymap
            : type == may.GetType() ? may : type == typeof(Func<int?>) ? () => (int?)null : type == typeof(Func<string?>) ? () => (string?)null : type == typeof(PaletteModel) ? new PaletteModel(registry, keymap, may)
            : type == typeof(CapPrompt) ? new CapPrompt(CapMapModel.Pending, _ => null) : Activator.CreateInstance(type)!;
        void Opens(ChromeOverlay sheet) { if (sheet is ContextMenuOverlay menu) menu.Open(new ContextMenu(new RadialMenu("walk", "Walk", new RadialEntry[] { new("command.find", null, null), new("session.undo", null, null) }), null), keymap, new Vector2(600, 200)); else sheet.Open(); }
        var behind = new Button { Name = "behind", Text = "behind", FocusMode = Control.FocusModeEnum.All, Position = new Vector2(500, 300) }; behind.Pressed += () => pressed++;
        var box = new LineEdit { Name = "box", Position = new Vector2(560, 340), Size = new Vector2(200, 30) }; frame.AddChild(behind); frame.AddChild(box); frame.MoveChild(behind, 1); frame.MoveChild(box, 2);
        Type[] kinds = typeof(ChromeOverlay).Assembly.GetTypes().Where(type => type.IsSubclassOf(typeof(ChromeOverlay)) && !type.IsAbstract).ToArray(); check(kinds.Length > 9, "the walk finds too few overlays: " + kinds.Length);
        foreach (Type kind in kinds)
        {
            ChromeOverlay? stood = frame.Overlays.GetChildren().OfType<ChromeOverlay>().FirstOrDefault(one => one.GetType() == kind);
            ChromeOverlay sheet = stood ?? (ChromeOverlay)kind.GetConstructors()[0].Invoke(kind.GetConstructors()[0].GetParameters().Select(one => Give(one.ParameterType)).ToArray());
            if (stood == null) frame.Overlays.AddChild(sheet);
            Button first = new() { Name = "first", Text = "first", FocusMode = Control.FocusModeEnum.All, Position = new Vector2(300, 400) }, last = new() { Name = "last", Text = "last", FocusMode = Control.FocusModeEnum.All, Position = new Vector2(400, 400) };
            sheet.AddChild(first); sheet.AddChild(last);
            bool Inside() => port.GuiGetFocusOwner() is { } owner && sheet.IsAncestorOf(owner);
            string Where() => $"{kind.Name}: {port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing"} has the keyboard";
            // A control behind it still has the keyboard, or gets it while the sheet is open: no key is its.
            async Task Behind(Control has, Key key, char sign = '\0') { if (!sheet.IsOpen) Opens(sheet); await frames(1); has.GrabFocus(); await Push(key, sign: sign); check(!has.HasFocus(), $"{key} leaves the keyboard behind the sheet; {Where()}"); }
            await Behind(behind, Key.Enter); await Behind(behind, Key.Space, ' '); await Behind(behind, Key.Down); await Behind(box, Key.A, 'a');
            check(pressed == 0 && box.Text.Length == 0, $"{kind.Name}: a key went to what lies behind it ({pressed} presses, \"{box.Text}\")"); pressed = 0; box.Text = "";
            sheet.Close(); await frames(1); check(box.HasFocus(), "closed, it does not give the keyboard back; " + Where());
            foreach (bool back in new[] { false, true })
            {
                if (!sheet.IsOpen) Opens(sheet); await frames(1); behind.GrabFocus(); await Push(Key.Tab, back); check(Inside(), $"{(back ? "Shift+Tab" : "Tab")} from behind the sheet; {Where()}");
                first.GrabFocus(); bool round = false, other = false;
                for (int i = 0; i < 2000 && !round; i++) { Strike(Key.Tab, back); if (!Inside()) break; round = first.HasFocus(); other |= last.HasFocus(); }
                check(round && other, $"{(back ? "Shift+Tab" : "Tab")} does not go round; {Where()}");
            }
            foreach (Control from in new[] { first, last })
                foreach (Key arrow in new[] { Key.Left, Key.Right, Key.Up, Key.Down }) { from.GrabFocus(); for (int i = 0; i < 4; i++) { Strike(arrow); check(Inside(), $"{arrow} leaves the sheet; {Where()}"); } }
            sheet.Close(); first.QueueFree(); last.QueueFree(); if (stood == null) sheet.QueueFree(); await frames(1);
        }
        behind.QueueFree(); box.QueueFree(); await frames(1);
        GD.Print($"LOOKLAB_K2_SHEETS walked={kinds.Length}");
    }
}
