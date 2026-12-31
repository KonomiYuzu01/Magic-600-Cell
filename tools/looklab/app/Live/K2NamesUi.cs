using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Q3.1, in the engine: the short names below the icon buttons, driven by a pointer over the real controls. A name that is known by now
// stays while the pointer is there, also where the press made the buttons or the whole frame anew; a line without the room for its names
// shows icons and never a part of a name; and a name is drawn in the ink of its button's state.
internal static class K2NamesUi
{
    public const string Mode = "k2-names";

    private static string? NameOf(Button button) => IconMark.Of(button) is { Shown: true } mark ? mark.Word : null;
    private static Color InkOf(Button button) => IconMark.Of(button)?.Drawn ?? default;

    private sealed class Draft : IDraftSource
    {
        public event Action? Changed;
        public DraftView? View => new(null, false, "Core", null, SolveDraft.Names.Select(name => new DraftPhaseView(name, name == "Core", name == "Core", "", "", null, false, false, Array.Empty<string>())).ToArray(), null, null, null);
        public (string Text, bool Whole) Field(string phase) => ("word[+1, -12]", true);
        public void Type(string phase, string text) { }
        public void Now() => Changed?.Invoke();
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode);
        if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int seen = 0;
        var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame;
        Vector2 away = new(800, 420);
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) { wrong.Add(what); GD.Print("LOOKLAB_K2_NAMES_WRONG " + what); } }
        async Task Point(Vector2 at) { Input.ParseInputEvent(new InputEventMouseMotion { Position = at, GlobalPosition = at }); Input.FlushBufferedEvents(); await Frames(3); }
        async Task Click(Button button)
        {
            Vector2 at = button.GetGlobalRect().GetCenter(); await Point(at); Hold(true, at); Hold(false, at); await Frames(3);
        }
        void Hold(bool down, Vector2 at) { Input.ParseInputEvent(new InputEventMouseButton { ButtonIndex = MouseButton.Left, ButtonMask = down ? MouseButtonMask.Left : 0, Pressed = down, Position = at, GlobalPosition = at }); Input.FlushBufferedEvents(); }
        // The solver drags the edge of the right panel by so many pixels.
        async Task Drag(float wider)
        {
            Vector2 at = frame.FindChildren("*", nameof(Control), true, false).OfType<DockGrip>().Last().GetGlobalRect().GetCenter(), to = at - new Vector2(wider, 0);
            await Point(at); Hold(true, at); Input.ParseInputEvent(new InputEventMouseMotion { Position = to, GlobalPosition = to, Relative = to - at, ButtonMask = MouseButtonMask.Left }); Input.FlushBufferedEvents(); await Frames(2); Hold(false, to); await Frames(3); await Point(away);
        }
        Button[] All(Node of) => of.FindChildren("*", nameof(Button), true, false).OfType<Button>().Where(button => button.IsVisibleInTree()).ToArray();
        Button Row(Node of, string row) => All(of).First(button => button.HasMeta(ChromeIcons.RowMeta) && button.GetMeta(ChromeIcons.RowMeta).AsString() == row);
        ButtonNames names = frame.Tokens.ButtonNames; ulong began = Time.GetTicksMsec();
        void Took(string what) { GD.Print($"LOOKLAB_K2_NAMES_TIME {what} {Time.GetTicksMsec() - began} ms"); began = Time.GetTicksMsec(); }
        var bare = new HashSet<string>(StringComparer.Ordinal);
        // Every name on the screen is a whole word of its table, and all of it is seen.
        void Whole(string where, bool over = false)
        {
            if (frame.FindChild("RailWords", true, false) is Label line && line.IsVisibleInTree())
            {
                float needs = line.GetThemeFont("font").GetStringSize(line.Text, HorizontalAlignment.Left, -1, line.GetThemeFontSize("font_size")).X;
                Check(line.Size.X >= needs - .5f && line.GetGlobalRect().Position.X + needs <= frame.Size.X, $"{where}: the orbit rail's words need {needs} px and have {line.Size.X}");
            }
            foreach (Button button in All(frame))
            {
                // An icon alone on a button has its name ready, but for the arrows that fold a list, which stand before its words, and the
                // specimens of the gallery.
                if (frame.Workspace != "gallery" && IconMark.Of(button) == null && button.Text.Length == 1 && button.Text[0] >= '\ue000' && button.GetMeta("icon", "").AsString() is var icon && !icon.StartsWith("fold.", StringComparison.Ordinal) && bare.Add(icon + button.TooltipText))
                    Check(false, $"{where}: the button {button.Name} with the icon {icon} has no name: \"{button.TooltipText}\"");
                if (NameOf(button) is not { } name) continue;
                seen++; Rect2 box = button.GetGlobalRect();
                float wide = button.GetThemeFont("font", "MicroLabel").GetStringSize(name, HorizontalAlignment.Left, -1, button.GetThemeFontSize("font_size", "MicroLabel")).X;
                Check(wide <= box.Size.X + .5f, $"{where}: \"{name}\" is {wide} px wide on a button of {box.Size.X}");
                Check(over || box.Position.X >= -1 && box.End.X <= frame.Size.X + 1, $"{where}: \"{name}\" stands at {box.Position.X} to {box.End.X} in a window of {frame.Size.X}");
                Rect2 text = new(box.GetCenter().X - wide / 2, box.Position.Y, wide, box.Size.Y);
                for (Node? at = button.GetParent(); at != null; at = at.GetParent())
                    if (at is ScrollContainer { ScrollHorizontal: 0 } clip && clip.GetGlobalRect() is var room && (text.Position.X < room.Position.X - 1 || text.End.X > room.End.X + 1))
                        Check(false, $"{where}: \"{name}\" at {text.Position.X} to {text.End.X} is cut by {clip.Name}, {room.Position.X} to {room.End.X}");
                string tip = button.TooltipText; Check(!(name.Length == RowFaces.MaxShort && tip.StartsWith(name, StringComparison.Ordinal) && tip.Length > name.Length && char.IsLetter(tip[name.Length])), $"{where}: \"{name}\" is a part of \"{tip}\"");
            }
        }

        tree.Root.Size = new Vector2I(1920, 1080); await Point(away); await Frames(3);
        GD.Print("LOOKLAB_K2_NAMES_FONT " + ChromeIcons.Installed);

        if (fault == "k2-names-cut")
        {
            // A name that somebody shows without the room for it.
            var narrow = new ScrollContainer { Position = new Vector2(700, 300), Size = new Vector2(20, 60), Theme = frame.Theme }; Button cut = SessionWidgets.FaceTool("session.undo.partial", "Step back", frame.Tokens, () => { });
            narrow.AddChild(cut); frame.AddChild(narrow); await Frames(3); IconMark.Of(cut)!.Show(true); await Frames(2); Whole("a cut name");
            throw new Exception(wrong.Any(line => line.Contains("is cut by", StringComparison.Ordinal)) ? fault : "the cut name was not seen");
        }
        // 1. The dock makes its buttons anew with every press.
        frame.Model.RevealDock(DockSide.Right, "history", frame.Folds(DockSide.Right)); await Frames(4);
        var history = (HistoryPanel)frame.FindChild("HistoryPanel", true, false);
        await Drag(200);
        Check(NameOf(Row(history, "session.redo")) == "Redo", "Redo in the History dock has no name at first");
        float redo = Row(history, "session.redo").GetGlobalRect().Position.X;
        for (int press = 1; press <= ButtonNames.KnownAfter; press++) { await Click(Row(history, "session.undo")); names.SetCount("session.undo", press); history.Refresh(); await Frames(3); }
        Check(names.StepOf("session.undo") == FaceStep.Quiet, "Undo is not known after five uses");
        Check(NameOf(Row(history, "session.undo")) == "Undo", "the name below Undo goes away under the pointer");
        Check(Math.Abs(Row(history, "session.redo").GetGlobalRect().Position.X - redo) < .5f, $"Redo moves from {redo} to {Row(history, "session.redo").GetGlobalRect().Position.X} while the pointer is on Undo");
        await Point(away);
        Check(NameOf(Row(history, "session.undo")) == null && NameOf(Row(history, "session.redo")) == "Redo", "the pointer left and Undo has its name still, or Redo lost it");

        Took("start and dock");
        // 2. A press on the rail makes the whole frame anew.
        Button Rail() => (Button)frame.FindChild("DockRail_inspector", true, false);
        Check(NameOf(Rail()) == "Inspector", "the rail has no names in a window of 1600 px");
        Rect2 stood = Rail().GetGlobalRect();
        for (int press = 0; press < ButtonNames.KnownAfter; press++) await Click(Rail());
        Check(names.Count("workspace.set@dock.inspector") == ButtonNames.KnownAfter, "five presses on the rail count as " + names.Count("workspace.set@dock.inspector"));
        Check(NameOf(Rail()) == "Inspector" && Rail().GetGlobalRect().Position.DistanceTo(stood.Position) < .5f, $"the rail's button had its name at {stood} and stands at {Rail().GetGlobalRect()} with \"{NameOf(Rail())}\" under the pointer");
        await Point(away); Check(NameOf(Rail()) == null, "the pointer left and the rail's button has its name still");

        Took("rail");
        // The words of the orbit rail's bars go by the same rule, and none of its cells moves under the pointer.
        Label Words() => (Label)frame.FindChild("RailWords", true, false); var orbits = frame.FindChildren("*", nameof(Control), true, false).OfType<OrbitRail>().First(one => one.IsVisibleInTree());
        Check(Words().IsVisibleInTree() && Words().Text.StartsWith(OrbitRailWords.BarWords, StringComparison.Ordinal), $"the orbit rail's words \"{Words().Text}\" do not show at first");
        float above = orbits.GlobalPosition.Y; await Point(orbits.GetGlobalRect().Position + new Vector2(30, 12)); names.SetCount(OrbitRailWords.Row, ButtonNames.KnownAfter); await Frames(3);
        Check(Words().IsVisibleInTree() && Math.Abs(orbits.GlobalPosition.Y - above) < .5f, "the orbit rail's words go away under the pointer, or the rail moves");
        await Point(away); Check(!Words().IsVisibleInTree(), "the pointer left and the orbit rail's words stand still"); names.SetCount(OrbitRailWords.Row, 0); await Frames(3);
        // 3. The ink of the state, whenever the state came.
        string[] states = { "off", "lit", "at rest", "refused" }; Button probe = SessionWidgets.FaceTool("session.redo", "Redo", frame.Tokens, () => { }, toggle: true);
        var stand = new HBoxContainer { Position = new Vector2(700, 300), ZIndex = 100, Theme = frame.Theme }; stand.AddChild(probe); frame.AddChild(stand); await Frames(3);
        foreach (string state in states)
        {
            probe.Disabled = state == "off"; probe.SetPressedNoSignal(state == "lit");
            if (state == "refused") probe.AddThemeColorOverride("font_color", frame.Tokens.C("text.off"));
            await Frames(3); Color ink = probe.GetThemeColor(state == "off" ? "font_disabled_color" : state == "lit" ? "font_pressed_color" : "font_color");
            Check(NameOf(probe) == "Redo" && InkOf(probe).IsEqualApprox(ink), $"{state}: the name \"{NameOf(probe)}\" is drawn in {InkOf(probe)}, its button in {ink}");
        }
        probe.RemoveThemeColorOverride("font_color"); await Point(probe.GetGlobalRect().GetCenter());
        Check(InkOf(probe).IsEqualApprox(probe.GetThemeColor("font_hover_color")), "the name under the pointer has not its ink"); await Point(away); stand.Free();

        Took("ink");
        // The buttons beside a piece: the row that cannot run now is grey, name and icon, and where no place has the room for the names the
        // icons stand there alone.
        var pieces = new PieceButtons(); var strip = new PieceButtonsUi(pieces, () => frame.Tokens, (id, _) => id == PieceButton.Pin ? "it cannot now" : null, (_, _) => { }) { Position = new Vector2(700, 300), ZIndex = 100, Theme = frame.Theme };
        frame.AddChild(strip); await Frames(3); bool on = false; double now = 0; for (int i = 0; i < 4; i++) on |= pieces.Follow((7, 1), 0, false, true, now += 1, () => strip.Placed(room => new PieceBox(700, 300, room.X, room.Y)));
        strip.Show(pieces.Box); await Frames(3); Button[] five = All(strip), four = five.Where(button => button.HasMeta("icon")).ToArray();
        Check(four.Length == 4 && five.Length == PieceButtons.All.Count && five.Except(four).All(button => button.Text.Length > 0) && four.All(button => NameOf(button) != null), $"{four.Length} of {five.Length} buttons beside the piece with the names " + string.Join(", ", four.Select(button => NameOf(button) ?? "-")));
        foreach (Button button in four) Check(InkOf(button).IsEqualApprox(button.Name == "PiecePin" ? frame.Tokens.C("text.off") : button.GetThemeColor("font_color")), $"{button.Name} is drawn in {InkOf(button)}");
        float wideAs = strip.Room.X; strip.Placed(room => room.X >= wideAs ? null : new PieceBox(700, 300, room.X, room.Y)); await Frames(3);
        Check(strip.Room.X < wideAs && All(strip).All(button => NameOf(button) == null), "beside a piece without the room the names stay, or no button stands there"); strip.Free();
        // 4. The draft of a live solve: each of its lines has its own room.
        var draft = new Draft(); var line = new DraftLine(draft, () => frame.Tokens);
        var pane = new ScrollContainer { Position = new Vector2(500, 200), ZIndex = 100, Theme = frame.Theme, Size = new Vector2(420, 400) }; line.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill; pane.AddChild(line); frame.AddChild(pane); draft.Now(); await Frames(4);
        foreach (string name in new[] { "Save", "Empty", "Write", "Drop" })
            foreach (Button button in line.FindChildren(name, nameof(Button), true, false).OfType<Button>().Where(button => button.IsVisibleInTree())) Check(NameOf(button) != null, $"{name} of the draft has no name in a pane of {pane.Size.X} px");
        string[] acts = All(line).Where(button => button.Name == "Empty" || button.Name == "Drop").Select(button => NameOf(button) ?? "").Distinct().ToArray();
        Check(acts.Length != 1, "to empty a phase and to drop a word have one name: " + string.Join(", ", acts));
        foreach (int wide in new[] { 330, 240, 170, 120 }) { pane.Size = new Vector2(wide, 400); await Frames(4); Whole($"the draft in {wide} px"); }
        pane.Free();

        Took("draft");
        // 5. The whole window, small and with large text.
        frame.Model.RevealDock(DockSide.Right, "appearance", frame.Folds(DockSide.Right)); await Frames(4);
        var panel = frame.FindChildren("*", nameof(ScrollContainer), true, false).OfType<AppearancePanel>().First();
        // What the names take from a window, against the same window without them.
        async Task Layout(string where)
        {
            await Frames(4); float wide = frame.GetChild<Control>(0).GetCombinedMinimumSize().X; bool over = wide > frame.Size.X + 1;
            if (over)
            {
                names.SetMode("never"); frame.Invalidate(); await Frames(4); float bare = frame.GetChild<Control>(0).GetCombinedMinimumSize().X;
                Check(wide <= bare + .5f, $"{where}: with its names the window needs {wide} px, without them {bare}, and has {frame.Size.X}");
                names.SetMode("until"); frame.Invalidate(); await Frames(4);
            }
            Whole(where, over);
            GD.Print($"LOOKLAB_K2_NAMES_SHOWN {where}: " + string.Join(" ", All(frame).GroupBy(b => IconMark.Of(b) == null ? "-" : NameOf(b) == null ? "off" : "on").Select(g => g.Key + (g.Key == "on" ? " " + string.Join(",", g.Select(b => NameOf(b)).Distinct()) : " " + g.Count()))));
        }
        foreach ((Vector2I size, double text, bool all) in new (Vector2I, double, bool)[] { (new(1600, 900), 1, false), (new(1280, 720), 1, false), (new(960, 600), 1, true), (new(960, 600), 1.5, false), (new(1600, 900), 1.5, true) })
        {
            tree.Root.Size = size; panel.Edit(look => look.SetDisplayScale(text), true, false); await Frames(2);
            foreach (string workspace in all ? frame.Workspaces.Order : new[] { "solve", "script" })
            {
                string where = $"{size.X} x {size.Y}, text {text}, {workspace}";
                frame.SelectWorkspace(workspace); await Layout(where);
                if (workspace is not ("solve" or "script")) continue;
                foreach (string id in new[] { "history", "inspector", "scripts" })
                {
                    DockSide side = id == "scripts" ? DockSide.Left : DockSide.Right;
                    frame.Model.RevealDock(side, id, frame.Folds(side)); await Layout($"{where}, {id}");
                }
            }
            Took($"{size.X} x {size.Y}, text {text}");
        }
        // 6. A window that nobody touches fits no name again.
        await Frames(6); long fitted = NameGroup.Fitted; await Frames(20); Check(NameGroup.Fitted == fitted, $"a window at rest fitted its names {NameGroup.Fitted - fitted} times in 20 frames");
        foreach (string one in wrong) GD.Print("LOOKLAB_K2_NAMES_WRONG " + one);
        if (wrong.Count > 0) throw new Exception($"{Mode}: {wrong.Count} are wrong; the first: {wrong[0]}");
        GD.Print($"LOOKLAB_K2_NAMES_PASS names={seen}");
    }
}
