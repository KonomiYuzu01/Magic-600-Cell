using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The window test of 31 December 2026: in the smallest window controls stood outside of what is seen. This walk opens every layout, panel,
// pane and sheet of the lab's frame at 960x600, at the text sizes 1 and 1.5, and looks at every button and field that stands there: it lies
// within the window and within all that clips it. What a list scrolls up and down is in sight, as its bar says that there is more; what
// stands beyond the side is not. The measure knows no names, so that it can fail for a control nobody thought of. It runs within the mode k2-numbers.
internal static class K2SightUi
{
    private const float Hair = 1.5f;
    private static readonly Vector2I Least = new(960, 600), Wide = new(1920, 1080);

    // A solve that was just opened: its clock stands and waits for the first act.
    private sealed class Clock : ISolveTimeHost
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class =>
            request.Read($"{{\"version\":1,\"read\":\"solve.time\",\"request\":{request.Json},\"opening\":\"o1\",\"revision\":{K2SmallUi.Revision},\"reading\":{{\"state\":0,\"workspace\":0}},\"refused\":null,\"value\":{{\"seconds\":0,\"running\":false,\"since\":null,\"interrupted\":false}}}}", present);
        public SentCall Send(string row, string args, UserEvent? asked, string expect) => new(SentState.NotSent);
        public void Say(string words, bool warns) { }
        public void Unsay(Func<string, bool> match) { }
    }

    public static async Task Run(ChromeFrame frame)
    {
        SceneTree tree = frame.GetTree(); Vector2I was = tree.Root.Size; var away = new SortedDictionary<string, string>(StringComparer.Ordinal); int seen = 0, places = 0;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Look(string place, Node? within = null)
        {
            await Frames(4); places++;
            // What is wider or higher than the window takes everything in it along.
            if (frame.GetChildOrNull<Control>(0) is { } whole && (whole.Size.X > frame.Size.X + Hair || whole.Size.Y > frame.Size.Y + Hair)) away.TryAdd("the frame", $"{place}: {whole.Size.X:0}x{whole.Size.Y:0} in a window of {frame.Size.X:0}x{frame.Size.Y:0}");
            foreach (Control control in (within ?? tree.Root).FindChildren("*", nameof(Control), true, false).OfType<Control>())
            {
                if (!Presses(control) || OfTheLab(control)) continue;
                seen++;
                if (Away(control) is { } why) away.TryAdd(Regex.Replace(tree.Root.GetPathTo(control).ToString(), @"@(\w+)@\d+", "$1") + " " + Words(control), place + ": " + why);
            }
        }
        if (frame.FindChild("AppearancePanel", true, false) == null) { frame.Model.RevealDock(DockSide.Right, LabFrame.Look, frame.Folds(DockSide.Right)); await Frames(3); }
        var look = (AppearancePanel)frame.FindChild("AppearancePanel", true, false); double scale = look.Look.DisplayScale;

        // The bar of an open solve, as the shell fills it: the clock, the readouts, Undo and Redo, and not the lab's own two.
        var time = new SolveTime(new Clock(), TimeZoneInfo.Utc); time.Take(K2SmallUi.Receipt()); time.Step(0, false);
        var clock = new TimerCell(new SessionTimer(), () => frame.Tokens, () => 0); clock.Bind(time);
        var steps = new StepButtons(() => frame.Tokens, undo => undo ? "Undo" : "Redo", _ => null, _ => { });
        Control[] lab = new[] { "ThemeButton", "SampleChip" }.Select(name => frame.BarTools.GetNodeOrNull<Control>(name)).OfType<Control>().ToArray(); foreach (Control part in lab) part.Visible = false;
        frame.BarTools.AddChild(clock); frame.BarTools.MoveChild(clock, 0); frame.BarTools.AddChild(steps);
        // The editor's find bar, in a pane as narrow as one is there: the same row with the same parts.
        static Button Press(string text) => new() { Text = text };
        var find = new BarRow { Name = "FindRow" }; var field = new HBoxContainer(); field.AddChild(new LineEdit { Text = "turn", SizeFlagsHorizontal = Control.SizeFlags.ExpandFill }); field.AddChild(new Label { Text = "1 of 3" });
        find.Grows(field); foreach (string text in new[] { "Prev", "Next", "Close" }) find.AddChild(Press(text));
        var pane = new ScrollContainer { Name = "NarrowPane", Size = new Vector2(FrameFit.FreePaneMinWidth - 16, 200), VerticalScrollMode = ScrollContainer.ScrollMode.Disabled }; find.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill; pane.AddChild(find);

        try
        {
            foreach (double text in new[] { 1, 1.5 })
            {
                // The small window comes after a wide one, which leaves nothing wide behind.
                look.Edit(a => a.SetDisplayScale(text), true, false); string at = $"text {text}"; tree.Root.Size = Wide; await Frames(4); tree.Root.Size = Least; await Frames(4);
                if (!time.Waiting) away.TryAdd("the fixture", "the clock does not wait");
                frame.AddChild(pane); await Look(at + ", the find bar", pane); frame.RemoveChild(pane);
                // A question in a pane: its sentence has the pane's width, or all that it needs.
                foreach (int wide in new[] { 260, 900 })
                {
                    var gate = new ImportGateBar { Asked = true, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill }; var narrow = new ScrollContainer { Size = new Vector2(wide, 300) }; narrow.AddChild(gate); frame.AddChild(narrow);
                    await Look($"{at}, a question in {wide}", narrow); var ask = (Label)gate.GetChild(0); float whole = ask.GetThemeFont("font").GetStringSize(ask.Text, HorizontalAlignment.Left, -1, ask.GetThemeFontSize("font_size")).X;
                    if (ask.Size.X < Math.Min(whole, wide) - 12) away.TryAdd("a question's sentence", $"{at}: it has {ask.Size.X:0} of {wide}, and needs {whole:0}");
                    frame.RemoveChild(narrow); narrow.QueueFree();
                }
                foreach (string workspace in frame.Workspaces.Order)
                {
                    frame.SelectWorkspace(workspace); await Look($"{at}, {workspace}");
                    if (workspace != frame.Workspaces.Order[0]) continue;
                    string arranged = frame.Model.PairArrangement; double ratio = frame.Model.PairRatio;
                    foreach (string arrangement in FrameModel.PairArrangements) { frame.Model.SetPairArrangement(arrangement, ratio); await Look($"{at}, the pair {arrangement}"); }
                    frame.Model.SetPairArrangement(arranged, ratio);
                    foreach (DockSide side in Enum.GetValues<DockSide>())
                        foreach (string panel in frame.Model.Docks[side].Panels.ToArray()) { frame.Model.RevealDock(side, panel, frame.Folds(side)); await Look($"{at}, {panel}"); }
                    foreach (string one in frame.PaneIds)
                    {
                        if (!frame.Model.IsOpen(one)) frame.Model.Drop(one, FrameModel.Pair, DropZone.Right);
                        await Look($"{at}, {one}"); frame.Model.Close(one);
                    }
                }
                frame.SelectWorkspace(frame.Workspaces.Order[0]); await Frames(3);
                foreach (ChromeOverlay sheet in frame.Overlays.GetChildren().OfType<ChromeOverlay>().ToArray())
                {
                    if (sheet is RadialOverlay or ContextMenuOverlay or LayoutPreviewSheet) continue;
                    sheet.Open(); await Look($"{at}, {sheet.Name}", sheet); if (sheet.IsOpen) sheet.Close(); await Frames(2);
                }
            }
        }
        finally
        {
            foreach (Control part in lab) part.Visible = true;
            frame.BarTools.RemoveChild(clock); clock.QueueFree(); frame.BarTools.RemoveChild(steps); steps.QueueFree(); if (pane.GetParent() != null) frame.RemoveChild(pane); pane.QueueFree();
            look.Edit(a => a.SetDisplayScale(scale), true, false); tree.Root.Size = was; await Frames(3);
        }
        foreach ((string where, string what) in away) GD.Print($"LOOKLAB_K2_SIGHT_AWAY {where} | {what}".Replace('\n', '/'));
        if (away.Count > 0) throw new Exception($"{K2NumbersUi.Mode}: {away.Count} controls are out of sight; the first: {away.First().Key}: {away.First().Value}");
        GD.Print($"LOOKLAB_K2_SIGHT_PASS places={places} controls={seen}");
    }

    private static string Words(Control control) => control switch { Button { Text.Length: > 0 } button => $"\"{button.Text}\"", LineEdit field => $"[{(field.Text.Length > 0 ? field.Text : field.PlaceholderText)}]", _ => "" };

    // The lab's own pages stand in the same frame, and no solve of the program has them: the parts' page (WorkspaceSet.Parts), the greybox,
    // the sample's editor and its strip as a row (an open solve's is a column), and the lab's parameters. What stands around them is measured with them.
    private static bool OfTheLab(Node control)
    {
        for (Node? at = control; at != null; at = at.GetParent())
            if (at is ComponentGallery or SixCsEditor or LL4.GreyboxCanvas || at is HBoxContainer && at.GetParent() is RelationStrip || at.Name == "PanelState_" + LabFrame.Tune) return true;
        return false;
    }

    // What the solver presses or writes in. The bar of a list is the list's own.
    private static bool Presses(Control control) =>
        control is BaseButton or LineEdit or Slider or SpinBox && control.IsVisibleInTree() && control.MouseFilter != Control.MouseFilterEnum.Ignore && control.Size.X > 1 && control.Size.Y > 1;

    // Why a control is not in sight, or null.
    private static string? Away(Control control)
    {
        Rect2 box = control.GetGlobalRect(); float top = box.Position.Y, end = box.End.Y;
        for (Node? at = control.GetParent(); at != null; at = at.GetParent())
        {
            if (at is not Control { } up || up is not ScrollContainer && !up.ClipContents) continue;
            Rect2 seen = up.GetGlobalRect();
            if (box.Position.X < seen.Position.X - Hair || box.End.X > seen.End.X + Hair) return $"{box.Position.X:0} to {box.End.X:0} across in {up.Name}, which shows {seen.Position.X:0} to {seen.End.X:0}";
            if (up is ScrollContainer { VerticalScrollMode: not (ScrollContainer.ScrollMode.Disabled or ScrollContainer.ScrollMode.ShowNever) }) { (top, end) = (Math.Max(top, seen.Position.Y), Math.Min(end, seen.End.Y)); if (end < top) (top, end) = (seen.Position.Y, seen.Position.Y); continue; }
            if (top < seen.Position.Y - Hair || end > seen.End.Y + Hair) return $"{top:0} to {end:0} down in {up.Name}, which shows {seen.Position.Y:0} to {seen.End.Y:0}";
        }
        Vector2 window = control.GetViewportRect().Size;
        return box.Position.X < -Hair || box.End.X > window.X + Hair ? $"{box.Position.X:0} to {box.End.X:0} across in a window of {window.X:0}" : top < -Hair || end > window.Y + Hair ? $"{top:0} to {end:0} down in a window of {window.Y:0}" : null;
    }
}
