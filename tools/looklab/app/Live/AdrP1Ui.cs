using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The round of the ADR changes, P1: the steps in a mounted frame. The window's tests have no frame, and the real window once had the steps in
// a drawer while each of its layouts opened them as a tab (1 January 2027). StepsRowView.Place makes that tab, and the shell calls it as here.
internal static class AdrP1Ui
{
    public const string Mode = "p1-steps", DrawerFault = "p1-steps-drawer";

    // No solve is open: what is asked for here is the place of the part and the ring.
    internal sealed class Closed : IStepsSession
    {
        public string? Prepare() => SessionRows.NoSession;
        public SentCall Send(string row, string args, UserEvent? asked) => new(SentState.NotSent, Why: SessionRows.NoSession);
        public string? Run(string row, UserEvent asked) => SessionRows.NoSession;
        public HostPreview? Preview() => null;
        public string? Result(ulong preview) => null;
        public (string Name, long? Turns)? Macro(string record) => null;
        public string Letter(int item) => "";
        public void Say(string row, string why) { }
        public void Tell(string words) { }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => request.Failed(SessionRows.NoSession);
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { looked++; if (!good) { wrong.Add(what); GD.Print("LOOKLAB_P1_STEPS_WRONG " + what); } }
        // The tab as a layout of the program opens it (SolvingSteps.Show), at the right of the two views.
        void Open(string tab) => frame.Model.Itself(() => frame.Model.Drop(tab, FrameModel.Pair, DropZone.Right));
        bool NotOpen(string tab) => frame.FindChildren("*", nameof(Label), true, false).OfType<Label>().Any(words => words.IsVisibleInTree() && words.Text == frame.PaneName(tab) + ChromeFrame.PaneNotOpen);
        int Told(string tab) => Safe.Log.Count(line => line.Contains("opens the tab " + frame.PaneName(tab), StringComparison.Ordinal));
        tree.Root.Size = new Vector2I(1280, 720); await Frames(4);

        // ----- the place of the part -----
        var model = new StepsModel(new Closed()); var view = new StepsRowView(model, () => frame.Tokens, () => (false, null));
        if (fault != DrawerFault) StepsRowView.Place(frame);
        frame.Put(view, "command.bar"); Open(Parts.Steps); await Frames(4);
        Check(view.IsVisibleInTree() && !NotOpen(Parts.Steps), "the steps do not stand in the tab that the layouts open"); Check(Told(Parts.Steps) == 0, "the steps stand elsewhere than their tab");
        foreach (string room in frame.Workspaces.Order.Append(frame.Workspaces.Order[0])) { frame.SelectWorkspace(room); await Frames(2); if (!frame.Model.IsOpen(Parts.Steps)) Open(Parts.Steps); await Frames(3); Check(view.IsVisibleInTree() && !NotOpen(Parts.Steps), "the steps do not stand in " + room); }
        frame.Model.Itself(() => frame.Model.Close(Parts.Steps)); await Frames(3); Check(!view.IsVisibleInTree(), "closed steps are seen"); Open(Parts.Steps); await Frames(3); view.Take(); await Frames(2);
        Check(view.IsVisibleInTree() && frame.GetViewport().GuiGetFocusOwner() is { } owner && view.IsAncestorOf(owner), "the steps that were opened again do not take the keys");
        // Each change of the row makes another picture of it, and the frame then lays itself out again: the keys stay where the solver has them.
        frame.Invalidate(); frame.Flush(); await Frames(2); Check(frame.GetViewport().GuiGetFocusOwner() == view.List, "the keys leave the steps when the frame lays itself out again");

        // A part that stands in a drawer while a layout opens its tab is heard of, once.
        var astray = new K0SeatsUi.Dummy(Parts.Piece); frame.Put(astray); Open(Parts.Piece); await Frames(3); frame.Invalidate(); frame.Flush(); await Frames(2);
        Check(NotOpen(Parts.Piece) && Told(Parts.Piece) == 1, $"a part that is not where a layout opens it is told of {Told(Parts.Piece)} times"); frame.Model.Itself(() => frame.Model.Close(Parts.Piece)); await Frames(2);

        // ----- the ring by keys -----
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" }) registry.AddRows(File.ReadAllText(Path.Combine(root, "tools/looklab/data/design", rows)));
        var ring = new RadialOverlay(registry, (_, _) => null, () => frame.Tokens); frame.Overlays.AddChild(ring);
        var chosen = new List<string?>(); ring.Chosen += entry => chosen.Add(entry.Argument); RadialMenu menu = TurnRing.Menu(17); PieceBox pane = new(0, 0, 900, 700), keep = new(400, 300, 60, 60);
        void Stand(UserEvent asked, int? item) => ring.OpenBeside(menu, pane, keep, TurnRing.First(asked, item));
        foreach (int arrows in new[] { 0, 1, 8 })
        {
            chosen.Clear(); Stand(UserEvent.Click("command palette"), null); await Frames(2); for (int i = 0; i < arrows; i++) ring.Key("Right");
            Check(ring.Pointed == arrows, $"the ring of the finder marks {ring.Pointed} after {arrows} arrows"); ring.Key("Enter"); await Frames(1); Check(!ring.IsOpen && chosen.Count == 1, "Enter puts no turn");
            if (chosen.Count != 1) continue;
            int item = TurnRing.Read(chosen[0])!.Value.Item; Stand(UserEvent.Click("radial menu"), item); await Frames(2); Check(ring.Pointed == arrows, $"the ring stands again on {ring.Pointed} and not on {arrows}");
            ring.Key("Enter"); await Frames(1); Check(chosen.Count == 2 && chosen[1] == chosen[0], "the second Enter is for another turn");
        }
        Stand(UserEvent.Click(TurnRing.ByPointer), null); await Frames(2); Check(ring.Pointed == -1, "the ring that the pointer opened marks an entry by itself"); ring.Close();
        if (wrong.Count > 0) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + string.Join("; ", wrong.Take(6)));
        GD.Print($"LOOKLAB_P1_STEPS_PASS looked={looked}");
    }
}
