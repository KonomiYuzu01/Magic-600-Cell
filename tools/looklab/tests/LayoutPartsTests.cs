using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// W15 (run 2, M2): each stored arrangement tells the private record what it changed. Never: a part that changed and is not told, a part
// told that did not change, a press of an earlier arrangement given to a later one, and a word of it in the public log.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> PartsTests() => new (string, Action)[]
    {
        (nameof(PartsOfEveryPaneMember), PartsOfEveryPaneMember),
        (nameof(PartsOfEveryStoredPart), PartsOfEveryStoredPart),
        (nameof(PartsOfOneChangeEach), PartsOfOneChangeEach),
        (nameof(PartsOfTheWayBack), PartsOfTheWayBack),
        (nameof(PartsOfWhatTheWindowLays), PartsOfWhatTheWindowLays),
        (nameof(PartsThatWaited), PartsThatWaited),
        (nameof(PartsThatNoStoreHas), PartsThatNoStoreHas),
        (nameof(PartsStayInThePrivateRecord), PartsStayInThePrivateRecord),
    };

    private const LayoutParts PartsBack = LayoutParts.Back | LayoutParts.Panels;

    // A window whose record listens. A change is made while its input is at work, and the frame is laid out again after it.
    private sealed class PartsHand
    {
        public readonly K2C1Window Window;
        public bool Busy;
        private readonly List<(long, LayoutParts)> told = new();
        private long now;
        public PartsHand(K2C1Host? host = null)
        {
            Window = HandWindow(host ?? new K2C1Host(), () => Busy);
            Window.Overlay.PressNow = () => now; Window.Overlay.TellsStore = (by, parts) => told.Add((by, parts));
            Window.Model.Changed += Window.Overlay.LayoutChangesNow;
        }
        public void At(long press, Action change)
        {
            if (press != 0) Window.Overlay.LayoutInput(UserEvent.Click("press " + press));
            now = press; change(); now = 0;
        }
        public void Laid() { Window.Tracker.Record(); Window.Overlay.LayoutTaken(); Window.Frame(); }
        public void Does(long press, Action change) { At(press, change); Laid(); }
        public void Pull(double ratio) => Window.Model.SetPairArrangement(Window.Model.PairArrangement, ratio);
        public void Names() { Window.Labels = !Window.Labels; Window.Overlay.LayoutChangesNow(); }
        // ShellAdapters.LayoutBack.
        public void Back() { Window.ResetLayout(Window.Layout); Window.Overlay.LayoutBack(); }
        public void Tells(string when, params (long, LayoutParts)[] parts) { string said = string.Join(" ", told); told.Clear(); Equal(said, string.Join(" ", parts), when); }
    }

    // Each member of the frame's model, of a group of panes and of a dock is either of the arrangement, and a change of it is told as the
    // panels, or stands below as one that no stored arrangement has. A new member is red until somebody says which it is.
    private static void PartsOfEveryPaneMember()
    {
        static object? Shown(object? value) => value switch
        {
            PaneNode node => (node.Horizontal, node.Ratio, node.Active, string.Join(",", node.Panes())),
            IReadOnlyDictionary<DockSide, DockState> docks => string.Join(",", docks.Values.Select(dock => dock.Open)),
            IEnumerable<string> tabs => string.Join(",", tabs), _ => value,
        };
        static PaneNode Group(FrameModel m) => m.Centre.B!;
        static DockState Left(FrameModel m) => m.Docks[DockSide.Left];
        void Each(Type of, Func<FrameModel, object> at, Dictionary<string, Action<FrameModel>> changes, params string[] none)
        {
            string[] members = of.GetProperties(BindingFlags.Public | BindingFlags.Instance).Select(one => one.Name).Order(StringComparer.Ordinal).ToArray();
            Equal(string.Join(" ", members), string.Join(" ", changes.Keys.Concat(none).Order(StringComparer.Ordinal)), of.Name + " has a member of which nobody said whether it is a part of the arrangement");
            foreach (var (name, change) in changes)
            {
                var hand = new PartsHand(); FrameModel model = hand.Window.Model;
                // The pair, and beside it a group of two panes.
                hand.Does(1, () => { model.Drop("editor", FrameModel.Pair, DropZone.Right); model.Drop("console", "editor", DropZone.Tab); });
                hand.Tells("the panes before " + name, (1, LayoutParts.Panels));
                object? was = Shown(of.GetProperty(name)!.GetValue(at(model)));
                hand.Does(2, () => change(model));
                Check(!Equals(was, Shown(of.GetProperty(name)!.GetValue(at(model)))), $"{of.Name}.{name} did not change");
                hand.Tells($"{of.Name}.{name}", (2, LayoutParts.Panels));
            }
        }
        Each(typeof(FrameModel), m => m, new()
        {
            [nameof(FrameModel.Docks)] = m => m.ToggleDock(DockSide.Left, "scripts"), [nameof(FrameModel.Centre)] = m => m.Close("console"),
            [nameof(FrameModel.PairArrangement)] = m => m.SetPairArrangement("stacked", m.PairRatio), [nameof(FrameModel.PairRatio)] = m => m.SetPairArrangement(m.PairArrangement, .6),
            [nameof(FrameModel.PairPlace)] = m => m.SetPairPlace("corner"), [nameof(FrameModel.PairPlaced)] = m => m.SetPairPlace("main"),
            [nameof(FrameModel.FocusMode)] = m => m.SetFocusMode(true), [nameof(FrameModel.PairMaximised)] = m => m.SetPairMaximised(true),
        },
        // What follows from the others.
        nameof(FrameModel.Seen), nameof(FrameModel.Corner), nameof(FrameModel.Missing), nameof(FrameModel.OnlyPairShown), nameof(FrameModel.PairLeast),
        // What the window says to the model, and what the model says of its last change.
        nameof(FrameModel.Gone), nameof(FrameModel.Pinned), nameof(FrameModel.ByItself), nameof(FrameModel.Refusal), nameof(FrameModel.Asked), nameof(FrameModel.LastFree), nameof(FrameModel.Brought));
        Each(typeof(PaneNode), Group, new()
        {
            [nameof(PaneNode.Tabs)] = m => m.Close("console"), [nameof(PaneNode.Active)] = m => m.Activate("editor"),
            // The group is divided by a third pane.
            [nameof(PaneNode.A)] = m => m.Drop("notes", "editor", DropZone.Bottom), [nameof(PaneNode.B)] = m => m.Drop("notes", "editor", DropZone.Bottom), [nameof(PaneNode.IsSplit)] = m => m.Drop("notes", "editor", DropZone.Bottom),
            [nameof(PaneNode.Horizontal)] = m => m.Drop("notes", "editor", DropZone.Right), [nameof(PaneNode.Ratio)] = m => m.Drop("notes", "editor", DropZone.Right),
        });
        Each(typeof(DockState), Left, new()
        {
            [nameof(DockState.Open)] = m => m.ShowDock(DockSide.Left, null), [nameof(DockState.Missing)] = m => m.Apply(m.Plain().Replace("\"left\":\"library\"", "\"left\":\"of another build\"")),
        },
        // The panels that this build has, and a drawer that lies over the views for a while.
        nameof(DockState.Panels), nameof(DockState.Revealed), nameof(DockState.Beneath));
        // A divider that is pulled.
        var pulled = new PartsHand();
        pulled.Does(1, () => pulled.Window.Model.Drop("editor", FrameModel.Pair, DropZone.Right)); pulled.Does(2, () => pulled.Window.Model.Resize(pulled.Window.Model.Centre, .7));
        pulled.Tells("a divider", (1, LayoutParts.Panels), (2, LayoutParts.Panels));
    }

    // The parts of a step as the frame gives them (FrameLayout.State), and each line of the look.
    private static void PartsOfEveryStoredPart()
    {
        string given = Repo("tools/looklab/app/Chrome/Ui/FrameLayout.cs").Split("() => new[] { ")[1].Split(" };")[0];
        string[] parts = given.Split(", ");
        LayoutParts[] says = { LayoutParts.Look, LayoutParts.Layout, LayoutParts.Panels, LayoutParts.Names, LayoutParts.Keys, LayoutParts.Panels };
        Equal(parts.Length, says.Length, "a new part of the arrangement has no part of the sum: " + given);
        var w = new PartsHand().Window; string[] now = w.Tracker.Capture().Split(LayoutTracker.Cut);
        string With(int at, string part) => string.Join(LayoutTracker.Cut, now.Select((one, i) => i == at ? part : one));
        Equal(LayoutTracker.Changed(With(0, now[0]), With(0, now[0])), LayoutParts.None, "the same arrangement");
        for (int i = 0; i < parts.Length; i++)
            Equal(LayoutTracker.Changed(With(i, now[i]), With(i, i == 2 ? now[2].Replace("\"focus\":false", "\"focus\":true") : now[i] + "x")), says[i], parts[i]);
        for (int i = parts.Length; i < now.Length; i++) Equal(LayoutTracker.Changed(With(i, now[i]), With(i, now[i] + "x")), LayoutParts.None, "the mark of the customisations");
        string[] look = w.Look.Store().Split('\n'); Check(look.Any(line => line.StartsWith("density=", StringComparison.Ordinal)), "the look has no lines");
        for (int i = 0; i < look.Length; i++)
            Equal(LayoutTracker.Changed(With(0, string.Join("\n", look)), With(0, string.Join("\n", look.Select((line, at) => at == i ? line + "x" : line)))), LayoutParts.Look, look[i]);
        // The same panes, written with other spaces.
        Equal(LayoutTracker.Changed(With(2, now[2]), With(2, now[2].Replace(":", ": "))), LayoutParts.None, "the same panes in other words");
        Equal(string.Join(" ", Enum.GetValues<LayoutParts>().Select(part => (int)part)), "0 1 2 4 8 16 32", "the judge's numbers");
    }

    private static void PartsOfOneChangeEach()
    {
        var hand = new PartsHand(); var w = hand.Window;
        hand.Does(1, () => w.Look.SetDensity("comfortable")); hand.Tells("a density", (0, LayoutParts.Look));
        hand.Does(2, hand.Names); hand.Tells("the names in the views", (2, LayoutParts.Names));
        hand.Does(3, () => w.UseKeySet("left-hand")); hand.Tells("the keys", (0, LayoutParts.Keys));
        hand.Does(4, () => hand.Pull(.6)); hand.Tells("the panels", (4, LayoutParts.Panels));
        hand.Does(5, () => w.Model.SetPairMaximised(true)); hand.Tells("the enlarged pair", (5, LayoutParts.Panels));
        hand.Does(6, () => w.SaveAs("Mine")); hand.Tells("a layout that is saved under a name, as it stands", (0, LayoutParts.Layout));
        hand.Does(7, () => w.Pick("reference")); hand.Tells("another layout with other panels", (7, LayoutParts.Layout | LayoutParts.Panels));
        hand.Does(8, () => { hand.Pull(.7); hand.Names(); }); hand.Tells("two at once", (8, LayoutParts.Panels | LayoutParts.Names));
        // The theme is the person's own and in no solve's arrangement, so nothing is stored, and the next one has no word of it.
        hand.Does(9, () => w.Look.HighContrast = true); hand.Tells("the contrast");
        hand.Does(10, () => hand.Pull(.65)); hand.Tells("the panels after it", (10, LayoutParts.Panels));
        // What the window shows by itself is in no arrangement of the solver's.
        hand.Does(11, () => w.Model.Bring("editor")); hand.Tells("a pane that the window brings");
        hand.Does(12, hand.Names); hand.Tells("the names beside that pane", (12, LayoutParts.Names));
    }

    private static void PartsOfTheWayBack()
    {
        var hand = new PartsHand(); var w = hand.Window;
        hand.Does(1, () => hand.Pull(.6)); hand.Does(2, hand.Back); hand.Does(3, () => hand.Pull(.6));
        hand.Tells("a pull, the way back, a pull", (1, LayoutParts.Panels), (2, PartsBack), (3, LayoutParts.Panels));
        // The same place by a pull is no way back.
        hand.Does(4, () => hand.Pull(.5)); hand.Tells("the stored place by a pull", (4, LayoutParts.Panels));
        // It brings nothing back, and the next press is not taken for it.
        hand.Does(5, hand.Back); hand.Does(6, () => hand.Pull(.6)); hand.Tells("a way back from nowhere", (6, LayoutParts.Panels));
        // Both before the frame is laid out again: the later press made what stands.
        hand.At(7, hand.Back); hand.At(8, () => hand.Pull(.7)); hand.Laid(); hand.Tells("a pull after the way back", (8, LayoutParts.Panels));
        hand.At(9, () => hand.Pull(.8)); hand.At(10, hand.Back); hand.Laid(); hand.Tells("the way back after a pull", (10, PartsBack));
        // Of a way back that no known input asked for the earlier press is not named.
        hand.Does(11, () => hand.Pull(.6)); hand.At(12, () => hand.Pull(.7)); hand.At(0, hand.Back); hand.Laid();
        hand.Tells("a way back by nobody", (11, LayoutParts.Panels), (0, PartsBack));
        // The press holds on while the turn runs, and the frame is laid out twice meanwhile.
        hand.Does(13, () => hand.Pull(.6)); hand.Busy = true; hand.Does(14, hand.Back); hand.Laid(); hand.Busy = false; w.Frame();
        hand.Tells("a way back that waited", (13, LayoutParts.Panels), (14, PartsBack));
        // The same press can change something else after it, and was the way back all the same.
        hand.Does(15, () => hand.Pull(.6)); hand.Does(16, () => { hand.Back(); hand.Names(); });
        hand.Tells("the way back and more by one press", (15, LayoutParts.Panels), (16, PartsBack | LayoutParts.Names));
        // The rows, and nobody else who lays the stored arrangement: a file of layouts, a customisation and Put back.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Overlay.cs"), rows = Repo("renderer/shell/project/D03/RowsC.cs"), chrome = Repo("renderer/shell/project/ShellChrome.cs");
        K2P4InOrder(adapter, "the way back", "internal static void LayoutBack(ChromeFrame frame, string? layout)", "if (frame.ResetWorkspace(layout) && (layout ?? frame.Workspace) == frame.Workspace) Overlay.Session.LayoutBack();", "void IOverlayWindow.ResetLayout(string id) => Frame.ResetWorkspace(id);");
        K2P4InOrder(rows, "the row", "if (command == LayoutResetRow)", "ShellAdapters.LayoutBack(framed, LayoutKeeps.ResetLayout(argument));");
        Check(chrome.Contains("case \"workspace.reset\": ShellAdapters.LayoutBack(frame, null); break;", StringComparison.Ordinal), "the older row");
        Check(!Regex.IsMatch(rows + chrome, @"\.ResetWorkspace\("), "a row goes back and tells nobody");
    }

    // What the window lays by itself is what the next arrangement is told against, and is told as no change of the solver's.
    private static void PartsOfWhatTheWindowLays()
    {
        var host = new K2C1Host(); var hand = new PartsHand(host); var w = hand.Window;
        // A script's step is stored too. Its undo and its redo have the window write its record again.
        hand.Does(1, () => hand.Pull(.6)); hand.Does(2, () => w.RunLook(a => a.SetDensity("comfortable")));
        hand.Tells("a script", (1, LayoutParts.Panels), (0, LayoutParts.Look));
        hand.Does(3, () => w.Press(K2C1Undo)); Equal(w.Look.Density, "compact"); hand.Tells("its undo", (0, LayoutParts.None));
        hand.Does(4, hand.Names); hand.Tells("the names after the undo", (4, LayoutParts.Names));
        hand.Does(5, () => w.Press(K2C1Redo)); Equal(w.Look.Density, "comfortable"); hand.Tells("its redo", (0, LayoutParts.None));
        hand.Does(6, () => hand.Pull(.7)); hand.Tells("the panels after the redo", (6, LayoutParts.Panels));
        // A customisation goes by a row of its own.
        hand.At(7, () => { w.Script(K2C1Studio); w.Apply(); }); hand.Laid(); Equal(w.Shows, K2C1InStudio); hand.Tells("a customisation");
        hand.Does(8, () => hand.Pull(.7)); hand.Tells("the panels after the customisation", (8, LayoutParts.Panels));
        // A layout that was saved here goes into the file of the customisations, and stays the same one.
        hand.Does(9, () => w.SaveAs("Mine")); hand.Tells("a saved layout", (0, LayoutParts.Layout)); hand.Does(10, () => w.Keep()); hand.Does(11, hand.Names);
        hand.Tells("the names after it was kept", (11, LayoutParts.Names)); hand.Does(12, hand.Names); hand.Tells("the names again", (12, LayoutParts.Names));
        // An opening lays what the solve kept.
        var next = new PartsHand(host.Reopened()); next.Laid(); next.Tells("an opening");
        next.Does(1, next.Names); next.Tells("the names after the opening", (1, LayoutParts.Names));
    }

    private static void PartsThatWaited()
    {
        var hand = new PartsHand(); var w = hand.Window;
        // Each of two has its own, though the window stores them together.
        hand.Busy = true; hand.Does(1, hand.Names); hand.Does(2, () => hand.Pull(.6)); hand.Does(3, hand.Back); hand.Busy = false; w.Frame();
        hand.Tells("three that waited", (1, LayoutParts.Names), (2, LayoutParts.Panels), (3, PartsBack));
        // One press that goes on, as a drag does: what stands at its end counts, against what stood before it.
        hand.Busy = true; hand.Does(4, () => hand.Pull(.6)); hand.Names(); hand.Laid(); hand.Busy = false; w.Frame();
        hand.Tells("one press in two frames", (4, LayoutParts.Panels | LayoutParts.Names));
        hand.Busy = true; hand.Does(5, () => hand.Pull(.7)); hand.Pull(.6); hand.Laid(); hand.Busy = false; w.Frame();
        hand.Tells("a pull there and back", (5, LayoutParts.None));
        // A script's step that waits takes what the hand arranges over it, and the row has the later press.
        hand.Busy = true; hand.Does(6, () => w.RunLook(a => a.SetDensity("comfortable"))); hand.Does(7, () => hand.Pull(.65)); hand.Busy = false; w.Frame();
        hand.Tells("a pull over a script's step", (7, LayoutParts.Look | LayoutParts.Panels));
    }

    // What no store has is told with the next one that the solve keeps.
    private static void PartsThatNoStoreHas()
    {
        var host = new K2C1Host(); var hand = new PartsHand(host); var w = hand.Window;
        host.StoreFails = "not now"; hand.Does(1, () => hand.Pull(.6)); host.StoreFails = null; Equal(w.Model.PairRatio, .6);
        hand.Does(2, hand.Names); hand.Tells("after a refusal", (1, LayoutParts.Panels), (2, LayoutParts.Panels | LayoutParts.Names));
        // A script's step that is refused is taken back, so nothing of it stands.
        host.StoreFails = "not now"; hand.Does(3, () => w.RunLook(a => a.SetDensity("comfortable"))); host.StoreFails = null; Equal(w.Look.Density, "compact");
        hand.Does(4, hand.Names); hand.Tells("after a refused script", (0, LayoutParts.Look), (4, LayoutParts.Names));
        // Before the first input of a solve nothing is stored.
        w.Switch(); hand.Does(0, () => hand.Pull(.7)); hand.Tells("before any input");
        hand.Does(5, hand.Names); hand.Tells("the first input", (5, LayoutParts.Panels | LayoutParts.Names));
    }

    private static void PartsStayInThePrivateRecord()
    {
        string evidence = Repo("renderer/shell/project/Shell.Evidence.cs");
        K2P4InOrder(evidence, "what the record hears", "if (_evidence is not { } library) return;", "layouts.TellsStore = (by, parts) => library.Evidence(17, by, (ulong)parts);");
        string shell = System.IO.Path.Combine(Root, "renderer", "shell", "project");
        string[] says = System.IO.Directory.GetFiles(shell, "*.cs", System.IO.SearchOption.AllDirectories).Where(file => Regex.IsMatch(System.IO.File.ReadAllText(file), @"LayoutParts|TellsStore|layout_parts")).Select(file => System.IO.Path.GetFileName(file)).Order(StringComparer.Ordinal).ToArray();
        Sequence(says, new[] { "OverlaySession.Layout.cs", "Shell.Evidence.cs" }, "another file of the window speaks of it: " + string.Join(", ", says));
        // Neither the lines of the window nor what the session stores has a word more than without the record.
        string[] Lines(bool record)
        {
            var hand = new PartsHand(); if (!record) hand.Window.Overlay.TellsStore = null;
            hand.Does(1, () => hand.Pull(.6)); hand.Does(2, hand.Back);
            return hand.Window.Host.Calls.Append(hand.Window.Host.Now!).Concat(hand.Window.Said.Select(said => said.Text)).ToArray();
        }
        Sequence(Lines(true), Lines(false), "the record is told in another place too");
    }
}
