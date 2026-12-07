using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track C (canvas and views): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiC
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        PaneMarksRepeatGlobalsFrameWideMarks(frame, fault);
        StateArrowFollowsTheCase(frame, fault);
        LocalPlanIsOneNamedPreset(frame, fault);
    }

    // C11 (ADR-D03.15): the scripts shape Local through one plan. The sample entry sets the working orbit's plan
    // through the scripts' own queue; Local's frame then carries the plan's mark, which says what the plan sets, and
    // Global's carries none; the default plan takes the mark away. The frame is left as it was.
    private static void LocalPlanIsOneNamedPreset(ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        Require(scripts.Plans is { AtDefault: true, Mark: null }, fault, "Look Lab's Local does not open in the default plan");
        LocalPlans plans = scripts.Plans!;
        (Control Chip, ViewMark Mark)[] Marked(ViewFrame view) =>
            view.Shown.Where(shown => shown.Mark.Glyph == LocalPlans.Glyph && shown.Mark.Words.StartsWith("plan: ", StringComparison.Ordinal)).ToArray();
        Require(Marked(frame.Local).Length == 0 && Marked(frame.Global).Length == 0, fault, "a view carries a plan's mark under the default plan");
        try
        {
            scripts.Start("script.layout.orbit_plan"); scripts.Drain();
            string orbit = OrbitAtlas.Name(solve.Demo.State.Orbit);
            Require(plans.Current.Name == "Orbit study" && plans.Current is { AutoFrame: false, Pending: false } && plans.Current.Orbit == orbit && !plans.AtDefault, fault,
                "the sample entry did not set the working orbit's plan: " + plans.Current.Name + ", " + plans.Current.Orbit);
            var local = Marked(frame.Local);
            Require(local.Length == 1 && local[0].Mark.Words == "plan: Orbit study" && Marked(frame.Global).Length == 0, fault,
                "the plan's mark is not on Local alone: " + local.Length + " on Local, " + Marked(frame.Global).Length + " on Global");
            Require(local[0].Mark.Tooltip.Contains("cells at 40%; axes at 20%; " + orbit + " highlighted", StringComparison.Ordinal), fault,
                "the mark's tooltip does not say what the plan sets: " + local[0].Mark.Tooltip);
            // The entry again keeps the one mark; the default plan takes it away.
            scripts.Start("script.layout.orbit_plan"); scripts.Drain();
            Require(Marked(frame.Local).Length == 1, fault, "the plan set again shows " + Marked(frame.Local).Length + " marks");
            Require(plans.Restore() == null && plans.AtDefault && Marked(frame.Local).Length == 0, fault, "the default plan left the plan's mark on Local");
        }
        finally { plans.Restore(); }
    }

    // C10 (ADR-D03.24, .25): a main view draws the state arrow once its host describes the view, by the case of the
    // view's own two points; Look Lab describes none and draws none. The check describes Global with two points of its
    // own, reads what the layer draws for each case, and leaves the frame as it was.
    private static void StateArrowFollowsTheCase(ChromeFrame frame, string fault)
    {
        LabSolve solve = LabFrame.SolveOf(frame);
        Require(solve.GlobalArrow is { Visible: false } && solve.LocalArrow is { Visible: false }, fault, "Look Lab has no arrow layers, or shows one");
        ArrowLayer global = solve.GlobalArrow!;
        Require(global.Shown() == null && global.MouseFilter == Control.MouseFilterEnum.Ignore && global.GetChildCount() == 0, fault, "the arrow layer draws with no view described, takes the mouse or holds a child");
        Require(solve.GlobalBlocks!.GetIndex() < global.GetIndex() && global.GetIndex() < solve.GlobalAnchors!.GetIndex(), fault, "the arrow layer is not over the block map and under the anchors");
        SolvingState state = solve.Demo.State;
        Require(state.Target is int && state.WantedAt is int && state.WantedAt != state.Target && state.Problems().Count == 0 && !solve.Strip.Undefined, fault,
            "the sample tuple is not a valid tuple with the Wanted piece away from the Target");
        // The check runs before the frame's first layout, when the layer has no size yet: it is given one for the
        // check, off its anchors, and put back on them afterwards.
        bool sized = global.Size.X > 0 && global.Size.Y > 0;
        if (!sized) { global.SetAnchorsPreset(Control.LayoutPreset.TopLeft); global.Size = new Vector2(800, 600); }
        float min = ArrowLayer.MinLength(frame.Tokens);
        Require(min > 0 && min * 4 < global.Size.X, fault, $"L_min is {min} px in a layer {global.Size.X} px wide");
        SeenPoint wanted = new(PlaceKind.Placed, .25, .5, 5), target = new(PlaceKind.Placed, .75, .5, 5);
        string chart = "chain";
        solve.DrawArrows(new LabSolve.ArrowView((orbit, position) => position == state.Target ? target : position == state.WantedAt ? wanted : SeenPoint.None, () => chart), null);
        try
        {
            Require(global.Visible && !solve.LocalArrow!.Visible, fault, "describing Global did not show Global's arrow alone");
            // (b) Apart: the arrow from the Wanted piece's place to the Target, drawn as derived under Home.
            Require(global.Shown() is { Case: ArrowCase.Apart, Mark: null } apart && apart.Tail == (.25, .5) && apart.Head == (.75, .5) && apart.Derived == state.WantedDerived, fault,
                "two ends apart do not draw the arrow: " + global.Shown());
            // (c) Overlapping: under L_min, the overlap mark at the Target, signed toward where the Target is nearer.
            target = new SeenPoint(PlaceKind.Placed, .25 + min * .5 / global.Size.X, .5, 4);
            Require(global.Shown() is { Case: ArrowCase.Overlapping, Mark: StateArrow.OverlapToward, HasArrow: false } over && over.MarkAt == (target.X, target.Y), fault,
                "two ends under L_min do not draw the overlap mark: " + global.Shown());
            // The band: a little over L_min the view stays in (c), and a change of chart clears that memory.
            target = new SeenPoint(PlaceKind.Placed, .25 + min * 1.1 / global.Size.X, .5, 5);
            Require(global.Shown() is { Case: ArrowCase.Overlapping, Mark: StateArrow.OverlapUnsigned }, fault, "inside the band the view left (c): " + global.Shown());
            chart = "rings";
            Require(global.Shown() is { Case: ArrowCase.Apart }, fault, "a change of chart kept the memory of (c): " + global.Shown());
            // (d) One end outside the pane: the arrow runs to the edge, and the outside end carries the directed mark.
            target = new SeenPoint(PlaceKind.Outside, 1.5, .5, 5);
            Require(global.Shown() is { Case: ArrowCase.OutsidePane, Mark: StateArrow.OutsideDirected } off && off.Tail == (.25, .5) && off.Head == (1, .5) && off.MarkAt == off.Head, fault,
                "an end outside the pane: " + global.Shown());
            // (e) One end with no projection: the undirected mark at the placed end, and no arrow.
            target = SeenPoint.None;
            Require(global.Shown() is { Case: ArrowCase.NoProjection, Mark: StateArrow.OutsideUndirected, HasArrow: false } lost && lost.MarkAt == (.25, .5), fault,
                "an end with no projection: " + global.Shown());
            // Where the strip shows numeral.undefined, nothing is drawn.
            target = new SeenPoint(PlaceKind.Placed, .75, .5, 5);
            solve.Strip.SetUndefined(true);
            Require(global.Shown() is { Case: ArrowCase.NoRelation, Mark: null, HasArrow: false }, fault, "the strip shows undefined numerals and the arrow is drawn: " + global.Shown());
            solve.Strip.SetUndefined(false);
            Require(global.Shown() is { Case: ArrowCase.Apart }, fault, "the arrow did not come back with the numerals");
        }
        finally
        {
            solve.Strip.SetUndefined(false); solve.DrawArrows(null, null);
            if (!sized) global.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
        }
        Require(!global.Visible && global.Shown() == null, fault, "the arrow stays after the view's description is taken away");

        // A layer whose view draws in a part of it places the arrow in that part, as Local's does in its opening.
        var holder = new Control { Size = new Vector2(400, 300) };
        var layer = new ArrowLayer(() => frame.Tokens, () => new ArrowDrawing(ArrowCase.Apart, (0, 0), (1, 1), null, null, false), () => new Rect2(100, 75, 200, 150));
        holder.AddChild(layer); frame.AddChild(holder);
        try
        {
            layer.SetAnchorsPreset(Control.LayoutPreset.TopLeft); layer.Size = holder.Size;
            Require(layer.Shown() is { } inside && inside.Tail == (.25, .25) && inside.Head == (.75, .75), fault, "an arrow in a part of its layer: " + layer.Shown());
        }
        finally { frame.RemoveChild(holder); holder.Free(); }
    }

    // C4 (D03-F-13, D03-S-16, D03-F-20 part): a free pane's head repeats the frame-wide marks Global shows (Explore, the
    // practice copy, non-standard colours), by their slot, and no other mark; it draws them with the views' own mark
    // control and words. The check removes the marks it added.
    private static void PaneMarksRepeatGlobalsFrameWideMarks(ChromeFrame frame, string fault)
    {
        ViewFrame global = frame.Global;
        Control explore = global.AddMark("follow.pause", "explore: commits paused", "severity.warning", "Explore state: commits are paused.");
        explore.SetMeta("slot", ExploreState.Slot);
        Control practice = global.AddMark(PracticeMark.Slot, "practice copy", PracticeMark.Slot, "This is a practice copy.");
        practice.SetMeta("slot", PracticeMark.Slot);
        Control committed = global.AddMark("mark.committed", "committed", "state.committed", "This view shows the committed state.");
        try
        {
            var words = frame.PaneMarks().Select(mark => mark.Words).ToArray();
            Require(words.Contains("explore: commits paused") && words.Contains("practice copy"), fault,
                "a free pane's head lacks a frame-wide mark: " + string.Join(", ", words));
            Require(!words.Contains("committed"), fault, "a free pane's head repeats a mark that is not frame-wide");
            Require(Array.IndexOf(words, "explore: commits paused") < Array.IndexOf(words, "practice copy"), fault,
                "a free pane's head does not keep Global's order");
            PanelContainer chip = ViewFrame.MarkChip(frame.Tokens, true, frame.PaneMarks().First(mark => mark.Words == "practice copy"));
            bool spelled = chip.FindChildren("*", "Label", true, false).OfType<Label>().Any(label => label.Text == "practice copy");
            chip.Free();
            Require(spelled, fault, "the pane head's mark does not show the view mark's words");
        }
        finally
        {
            foreach (Control chip in new[] { explore, practice, committed }) chip.QueueFree();
        }
        Require(!frame.PaneMarks().Any(mark => mark.Words is "explore: commits paused" or "practice copy"), fault,
            "a removed mark stays on the free panes' heads");
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui C") + ": " + message);
    }
}
