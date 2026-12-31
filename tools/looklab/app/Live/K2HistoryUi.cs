using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The owner's picks of 31 December 2026 on taking back, with the real controls: the words of the two step buttons with and without
// room (Q6.2), the compare button at each row of the History dock (Q6.3), and one press back to the stored layout after a dragged
// edge (Q2.3). It runs within the mode k2-numbers; the rules are tested in tools/looklab/tests/K2UndoTests.cs.
internal static class K2HistoryUi
{
    // A solve of the host's own record: 58 entries, of which the solver stands at entry 55.
    private sealed class Reader : ISolveReader
    {
        private readonly JsonNode told;
        public Reader(string root) => told = JsonNode.Parse(File.ReadAllText(Path.Combine(root, "renderer/bridge/host/tests/data/solve-readings.json")))!["cases"]!.AsArray().Single(one => (string)one!["name"]! == "lived first")!;
        public CommandReceipt Receipt()
        {
            SolveMoment at = SolveMoment.Of((string)told["answer"]!["opening"]!, told["revision"]!.ToJsonString())!;
            var moves = new HistoryPlace(55, 58, 55, 58, "{\"order\":64,\"target\":55}", "{\"order\":64,\"target\":56}");
            return new CommandReceipt(1, "invoke", null, null, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, at.Session, true, HistoryChange.None, null, 0, moves, new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = at.Opening, Moment = at };
        }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class =>
            JsonNode.DeepEquals(JsonNode.Parse(request.Json), told["request"]) ? request.Read(told["answer"]!.ToJsonString(), present) : request.Failed("not in the record");
    }

    public static async Task Run(ChromeFrame frame, string root)
    {
        SceneTree tree = frame.GetTree(); Vector2I was = tree.Root.Size; var sent = new List<string>();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Size(int wide, int high) { tree.Root.Size = new Vector2I(wide, high); await Frames(4); }
        void Check(bool good, string what) { if (!good) throw new Exception("history: " + what); }
        static string? Label(string row) => row switch { "protection.orbit.set" => "Protect orbit", "macro.save" => "Save macro", _ => null };
        var reader = new Reader(root); CommandReceipt receipt = reader.Receipt(); var history = new SolveHistory(); var next = new NextSteps(() => (long)Engine.GetFramesDrawn());
        history.Take(receipt); next.Take(receipt, Label); history.Step(reader, false); next.Step(reader, receipt.Moment, history.Moves.Shown);
        string undoes = next.Words(true, Label), redoes = next.Words(false, Label);
        Check(history.Moves.Stands && undoes.StartsWith("Undo: ", StringComparison.Ordinal) && redoes.StartsWith("Redo: ", StringComparison.Ordinal), $"the fixture: {undoes}, {redoes}");

        // The top bar. The words need a wide window; there they change and nothing moves, and in a narrow one they are the tooltip.
        var steps = new StepButtons(() => frame.Tokens, undo => next.Words(undo, Label), _ => null, row => sent.Add(row)); frame.BarTools.AddChild(steps);
        Button back = steps.GetChild<Button>(0), forth = steps.GetChild<Button>(1);
        await Size(960, 600); IconMark? named = IconMark.Of(back); bool shown = named is { Shown: true, Word: "Undo" };
        Check((shown ? back.Text.Length == 0 && back.Size.X >= named!.Room(true).X : back.Text.Length > 0 && !back.Text.Contains("Undo", StringComparison.Ordinal)) && back.HasMeta("icon") && back.Size.X < 60 && back.TooltipText.StartsWith(undoes, StringComparison.Ordinal) && forth.TooltipText.StartsWith(redoes, StringComparison.Ordinal), $"narrow: \"{back.Text}\", named {shown}, {back.Size.X} wide, {back.TooltipText}");
        await Size(1920, 1080); Check(back.Text == undoes && forth.Text == redoes && IconMark.Of(back) == null && IconMark.Of(forth) == null && !back.HasThemeFontOverride("font") && !back.HasMeta("icon"), $"wide: \"{back.Text}\" and \"{forth.Text}\""); float wide = back.Size.X, at = forth.GlobalPosition.X;
        next.Take(receipt with { Moves = receipt.Moves with { Undo = null } }, Label); steps.Refresh(); await Frames(3); Check(back.Text == "Undo" && back.Size.X == wide && forth.GlobalPosition.X == at, "the buttons move with their words");
        next.Take(receipt, Label); steps.Refresh(); await Frames(2); back.EmitSignal(BaseButton.SignalName.Pressed); forth.EmitSignal(BaseButton.SignalName.Pressed);
        Check(sent.SequenceEqual(new[] { SessionRows.Undo, SessionRows.Redo }), "the presses: " + string.Join(", ", sent)); frame.BarTools.RemoveChild(steps); steps.QueueFree();

        // The dock: the words stand there at every width, and each row in view has one press that compares it with the present state.
        var panel = new SolveHistoryPanel(history, () => frame.Tokens, Label) { Next = undo => next.Words(undo, Label) }; sent.Clear(); panel.Command += (row, argument) => sent.Add(row + " " + argument);
        frame.AddDockPanel(DockSide.Right, "check.history", "History", "panel.history", panel);
        Button[] Compares() => panel.List.FindChildren("Compare", nameof(Button), true, false).OfType<Button>().Where(one => one.IsVisibleInTree()).ToArray();
        Button Of(long entry) => panel.List.GetChildren().OfType<Control>().Single(row => row.HasMeta("entry") && (long)row.GetMeta("entry") == entry).FindChildren("Compare", nameof(Button), true, false).OfType<Button>().Single();
        if (frame.FindChild("AppearancePanel", true, false) == null) { frame.Model.RevealDock(DockSide.Right, LabFrame.Look, frame.Folds(DockSide.Right)); await Frames(3); }
        var look = (AppearancePanel)frame.FindChild("AppearancePanel", true, false); double scale = look.Look.DisplayScale;
        foreach ((int across, int high, double text) in new[] { (960, 600, 1.5), (960, 600, scale), (1280, 720, scale) })
        {
            Vector2I size = new(across, high); look.Edit(a => a.SetDisplayScale(text), true, false); await Size(size.X, size.Y); frame.Model.RevealDock(DockSide.Right, "check.history", frame.Folds(DockSide.Right)); await Frames(4); panel.Refresh(); await Frames(3); Rect2 room = panel.GetGlobalRect();
            Label[] words = new[] { "HistoryUndoes", "HistoryRedoes" }.Select(name => (Label)panel.FindChild(name, true, false)).ToArray();
            Check(words.Select(one => one.Text).SequenceEqual(new[] { undoes, redoes }) && words.All(one => one.IsVisibleInTree() && one.GetGlobalRect().End.X <= room.End.X + 1), $"the words in the dock at {size}, text {text}: " + string.Join("; ", words.Select(one => one.Text)));
            Check(Compares().Length >= (text > 1 ? 2 : 5) && Compares().All(one => one.GetGlobalRect().End.X <= room.End.X + 1 && one.FocusMode == Control.FocusModeEnum.All && one.TooltipText.StartsWith("Compare", StringComparison.Ordinal)), $"the compare buttons at {size}, text {text}: {Compares().Length}");
        }
        sent.Clear(); Of(57).GrabFocus(); Of(57).EmitSignal(BaseButton.SignalName.Pressed); history.Compare(57); await Frames(2); Check(Of(57).ButtonPressed && !Of(56).ButtonPressed, "the row that is compared does not show it"); Check(Of(57).HasFocus(true), "the keys leave the row that they pressed"); Of(57).ReleaseFocus();
        Of(56).EmitSignal(BaseButton.SignalName.Pressed); history.Compare(56); await Frames(2); Of(56).EmitSignal(BaseButton.SignalName.Pressed); history.Compare(null); await Frames(2);
        Check(sent.SequenceEqual(new[] { HistoryViews.OpenRow + " " + PastView.Argument(57), HistoryViews.OpenRow + " " + PastView.Argument(56), HistoryViews.CloseRow + " " }) && Compares().All(one => !one.ButtonPressed), "the presses: " + string.Join("; ", sent));

        // A dragged edge is a change of the layout too: one press at its button brings the stored one back, and then none stands there.
        await Size(1280, 720); frame.ResetWorkspace(); await Frames(3); Button? Reset() => frame.FindChildren("WorkspaceReset", nameof(Button), true, false).OfType<Button>().FirstOrDefault(one => one.IsVisibleInTree());
        frame.Model.RevealDock(DockSide.Right, "check.history", frame.Folds(DockSide.Right)); await Frames(3); frame.MarkBaseline(); frame.Invalidate(); await Frames(3); Check(Reset() == null, "a layout as it was stored has a way back"); float before = panel.Size.X;
        var edge = frame.FindChildren("RightDockEdge", "", true, false).OfType<Control>().First(part => part.IsVisibleInTree()); Vector2 from = edge.GetGlobalRect().GetCenter(), to = from - new Vector2(80, 0); Viewport port = frame.GetViewport();
        port.PushInput(new InputEventMouseMotion { Position = from, GlobalPosition = from }); port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, Position = from, GlobalPosition = from });
        port.PushInput(new InputEventMouseMotion { Position = to, GlobalPosition = to, Relative = to - from, ButtonMask = MouseButtonMask.Left }); await Frames(2); port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false, Position = to, GlobalPosition = to }); await Frames(3);
        Check(panel.Size.X > before + 40 && Reset() is { TooltipText: var says } && says.EndsWith("as it was stored", StringComparison.Ordinal), $"after a drag of 80 px: {panel.Size.X - before} px, {Reset()?.TooltipText}");
        Check(frame.ResetWorkspace(), "the way back does nothing"); await Frames(3); frame.Model.RevealDock(DockSide.Right, "check.history", frame.Folds(DockSide.Right)); await Frames(3); Check(Math.Abs(panel.Size.X - before) < 2, $"the width is not as it was: {panel.Size.X}, {before}");
        tree.Root.Size = was; await Frames(3);
        GD.Print("LOOKLAB_K2_HISTORY_PASS");
    }
}
