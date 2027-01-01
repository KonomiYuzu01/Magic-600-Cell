using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;
using Dummy = LookLab.App.Live.K0SeatsUi.Dummy;

namespace LookLab.App.Live;

// K0 in the engine: the ends of a part's life in the window that no package may have to think of. A part that says why it stays, one that cannot
// come home yet, one that comes home where nobody sees it, a control round a view that is gone, a room that focus mode is left in, and a stored
// arrangement that names a pane which the window has no more.
internal static class K0LifeUi
{
    public const string Mode = "k0-life", KeysFault = "k0-life-keys";
    private const string Words = "first line\nsecond line\nthird line";

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        async Task To(string room) { frame.SelectWorkspace(room); await Rest(); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_K0_LIFE_WRONG " + what); } }
        tree.Root.Size = new Vector2I(1920, 1080); string first = frame.Workspace;
        Dummy help = new(Parts.Help), steps = new(Parts.Steps), notebook = new(Parts.Notebook), box = new(Parts.Box); foreach (Dummy part in new[] { help, steps, notebook, box }) frame.Put(part); await Frames(4); frame.Choice = new ViewChoice();
        var surfaces = new Surfaces(); var aside = new K0SeatsUi.Aside(tree); surfaces.Window = aside; frame.Surfaces = surfaces; string? said = null; frame.RowCommand += (row, argument) => { if (Surfaces.Handles(row) && surfaces.Run(row, argument) is { } line) { said = line; frame.Say(line, true); } };
        void Begin(Dummy part) { part.Line.Text = "half a name"; part.Text.Text = Words; part.List.ScrollVertical = 700; part.Text.GrabFocus(); part.Text.SetCaretLine(1); part.Text.SetCaretColumn(3); part.Text.Select(1, 0, 1, 6); }
        bool Whole(Dummy part) => part.Text.Text == Words && part.Text.GetCaretLine() == 1 && part.Text.GetSelectedText() == "second" && part.List.ScrollVertical == 700;
        string Of(Dummy part) => $"\"{part.Text.GetSelectedText()}\" chosen, the caret in line {part.Text.GetCaretLine()}, the list at {part.List.ScrollVertical}";
        string Keys(Viewport there) => there.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";

        PlanSet plain = PlanSet.Load(Path.Combine(root, "tools/looklab/data/design/styles/plain/plans.json")); frame.PlansOf = style => style.Name == "graphite" ? plain : null;
        foreach (string style in new[] { "plain", "graphite" })
        {
            PartStyles.Put(style == "plain" ? new PlainStyle(frame.Tokens, null) : new K0SeatsUi.Dress(style, frame.Tokens, false)); await To(first); Check(style == "plain" == (frame.Places == null), style + ": the plans");
            foreach ((Dummy part, Dummy? with) in new[] { (help, (Dummy?)null), (notebook, box) })
            {
                string unit = Parts.UnitOf(part.Id)!.Id, where = $"{style}, {part.Id}"; if (part == notebook) await To("script"); frame.ShowPart(part.Id); await Frames(4); if (!part.Body.IsVisibleInTree()) { Check(false, where + " does not come"); continue; }
                // A part that cannot tell of its text yet says why, and stays in the window where it stands.
                const string why = "The name is half written: finish it first"; Begin(part); await Frames(2); part.Stays = why; Check(surfaces.Show(unit) == why && frame.IsAncestorOf(part.Body) && aside.Open == null && port.GuiGetFocusOwner() == part.Text, where + ": a part that says why it stays goes");
                part.Stays = null; surfaces.Show(unit); await Frames(3); if (aside.Open is not { } window) { Check(false, where + ": no second window"); continue; }
                part.Stays = why; said = null; frame.FindChildren(LeavingSeat.BackButton, "", true, false).OfType<Button>().First(back => back.IsVisibleInTree()).EmitSignal(BaseButton.SignalName.Pressed); await Frames(3);
                Check(said == why && surfaces.Second == unit && window.IsAncestorOf(part.Body) && window.GuiGetFocusOwner() == part.Text && Whole(part), $"{where}: a part that stays in the second window: \"{said}\", {Of(part)}, the keys at {Keys(window)}"); part.Stays = null;
                // One that cannot come home yet, by itself or for the other of its unit, has its keyboard and its selection in the second window as before.
                foreach (Dummy no in new[] { part, with }.OfType<Dummy>())
                {
                    no.Comes = false; surfaces.Home(SurfaceEnd.Asked); await Frames(3); Check(surfaces.Second == unit && window.IsAncestorOf(part.Body) && window.GuiGetFocusOwner() == part.Text && Whole(part), $"{where}: {no.Id} does not come home, and there is {Of(part)}, the keys at {Keys(window)}"); no.Comes = true; Begin(part); await Frames(1);
                }
                surfaces.Home(SurfaceEnd.Asked); await Frames(4); Check(surfaces.Second == null && part.Body.IsVisibleInTree() && port.GuiGetFocusOwner() == part.Text && Whole(part), $"{where}: at home again: {Of(part)}, the keys at {Keys(port)}");

                // Home where nobody sees it: in another room, or in a drawer that is shut. The keyboard is where the solver sees it, no view takes the
                // letters that were meant for a text, and one line says where the part is.
                foreach (SurfaceEnd end in new[] { SurfaceEnd.Asked, SurfaceEnd.ScreenGone })
                {
                    if (part == notebook) await To("script"); else await To(first); frame.ShowPart(part.Id); await Frames(3); Begin(part); await Frames(1); surfaces.Show(unit); await Frames(3); foreach (string room in frame.Workspaces.Order) { await To(room); frame.CloseDrawer(); await Frames(2); if (!Seen(part)) break; }
                    if (Seen(part)) { Check(false, where + ": the fixture: it is seen in every room"); continue; }
                    port.GuiReleaseFocus(); frame.Choose(ViewChoice.Global); frame.Say("before"); string title = Parts.Of(part.Id)!.Name, line = ""; void Hear(string text, bool warning) { if (!text.EndsWith(SampleInspect.SampleTask, StringComparison.Ordinal)) line = text; }
                    frame.Spoke += Hear; string? told = surfaces.Home(end); if (told != null) frame.Say(told, true); await Rest(); frame.Spoke -= Hear; // A task of the sample session ends when it likes, and its line may take the place of this one.
                    if (fault == KeysFault) port.GuiReleaseFocus();
                    Check(surfaces.Second == null && frame.Choice.Chosen == null && port.GuiGetFocusOwner() is { } owner && owner.IsVisibleInTree() && !part.Body.IsAncestorOf(owner) && owner is Button { Name: var way } brings && (Parts.OfStored(way.ToString().Split('_', 2).Last()) == part.Id || style == "plain" && brings.GetMeta("workspace", "").AsString() == (part == help ? frame.Workspace : "script")), $"{where}, {end}, unseen in {frame.Workspace}: the keys are at {Keys(port)}, the view {frame.Choice.Chosen}");
                    Check(line.Contains(title + " is back in the main window", StringComparison.Ordinal) && line.Split(". ").Length == 2 && (told == null || line.StartsWith(told, StringComparison.Ordinal)), $"{where}, {end}, unseen in {frame.Workspace}: \"{line}\""); GD.Print($"LOOKLAB_K0_LIFE_LINE {where}, {end}: {line} | {Keys(port)}");
                    // Its own place has it as it was, when it is shown.
                    frame.ShowPart(part.Id); await Frames(4); if (!part.Body.IsVisibleInTree()) { if (part == notebook) await To("script"); frame.ShowPart(part.Id); await Frames(4); } Check(part.Body.IsVisibleInTree() && part.Text.Text == Words && part.List.ScrollVertical == 700, $"{where}, {end}: shown after it came home unseen: {Of(part)}");
                }
                foreach (string what in aside.Wrong) Check(false, where + ": " + what); aside.Wrong.Clear(); frame.CloseDrawer(); await Frames(2);
            }

            // A control round a view: F7 goes there, and when it is freed without a word its strip is the view's again.
            await To(first); Rect2 was = frame.Global.Slot.GetGlobalRect();
            foreach (bool later in new[] { false, true })
            {
                var ring = new Button { Name = "DummyRing", FocusMode = Control.FocusModeEnum.All }; frame.RoundView(Parts.Global, ring, 28); await Frames(3); Check(frame.Global.Slot.GetGlobalRect().IsEqualApprox(was.Grow(-28)), style + ": no ring");
                frame.Choose(ViewChoice.Global); port.GuiReleaseFocus(); bool there = false; for (int i = 0; i < 40 && !there; i++) { frame.Press(SeatSteps.On); await Frames(2); there = port.GuiGetFocusOwner() == ring; if (port.GuiGetFocusOwner() == null) break; } Check(there, style + ": F7 does not go to what stands round a view");
                Vector2 strip = new(was.GetCenter().X, was.Position.Y + 14); if (later) ring.QueueFree(); else ring.Free(); await Frames(4);
                Check(frame.Global.Slot.GetGlobalRect().IsEqualApprox(was) && !frame.OnGround(strip) && frame.OwnerAt(strip).On == PressOn.View, $"{style}: the ring was freed {(later ? "with the frame" : "at once")}, and the view has {frame.Global.Slot.GetGlobalRect()} of {was}, its strip {frame.OwnerAt(strip).On}");
                frame.Invalidate(); await Rest(); Check(frame.Global.Slot.GetGlobalRect().IsEqualApprox(was), style + ": the next layout has the strip again"); frame.RoundView(Parts.Global, null); await Frames(2);
            }
        }

        // Focus mode that is left in another room than it was entered in: each room has its own parts in front and its own drawer.
        string Stand() => string.Join("; ", frame.Seating.Now.Where(seat => seat.Front != null).Select(seat => $"{seat.Key} {seat.Open} {seat.Front}")); var own = new Dictionary<string, string>(); var shows = new Queue<string>(new[] { Parts.Help, Parts.Steps, Parts.Notebook });
        foreach (string room in new[] { first, "script", "analyse" }) { await To(room); frame.CloseDrawer(); await Frames(2); frame.ShowPart(shows.Dequeue()); await Frames(3); own[room] = Stand(); }
        foreach (string room in own.Keys) { await To(room); Check(Stand() == own[room], $"{room} was {own[room]} and is {Stand()}"); } Check(own.Values.Any(stand => stand.Contains(".drawer True", StringComparison.Ordinal)), "the fixture: no room has its drawer open: " + string.Join(" | ", own.Values));
        foreach (string entered in own.Keys) foreach (string left in own.Keys)
        {
            await To(entered); frame.Model.SetFocusMode(true); await Rest(); await To(left); frame.Model.SetFocusMode(false); await Rest(); Check(Stand() == own[left], $"focus mode from {entered} to {left}: it was {own[left]} and is {Stand()}");
            await To(entered); Check(Stand() == own[entered], $"back in {entered} after focus mode: it was {own[entered]} and is {Stand()}");
        }
        await To(first); frame.Model.SetFocusMode(true); await Rest(); await To("finish-"); frame.Model.SetFocusMode(false); await Rest(); Check(frame.Seating.Drawer == null, "a room that was seen for the first time has the drawer of another one open: " + frame.Seating.Drawer);

        // An arrangement from before, with a tab and a whole group that the window has no more: it opens with the rest, and it is stored as it was.
        PartStyles.Put(new PlainStyle(frame.Tokens, null)); await To(first); frame.RemovePane("canvas"); frame.RemovePane("tune"); await Frames(2); var old = new FrameModel(); string kept = frame.Model.Arranged();
        foreach (bool active in new[] { false, true })
        {
            frame.Model.Apply(kept); frame.Model.Drop("reference", FrameModel.Pair, DropZone.Right); frame.Model.Apply(frame.Model.Arranged().Replace("\"reference\"", active ? "\"canvas\",\"reference\"" : "\"reference\",\"canvas\"")); await Rest(); string with = frame.Model.Arranged(); Check(with.Contains("\"canvas\"", StringComparison.Ordinal), "the fixture: no arrangement with the old tab: " + with);
            string[] Lines() => frame.FindChildren("*", "", true, false).OfType<Control>().Where(one => one.IsVisibleInTree()).Select(one => one is Label label ? label.Text : one is Button button ? button.Text : "").ToArray();
            Check(!Lines().Any(line => line.Contains("not open", StringComparison.Ordinal) || line == "Canvas") && help.Body.IsVisibleInTree(), $"the old tab {(active ? "before" : "behind")} another one: {string.Join(", ", Lines().Where(line => line.Contains("open", StringComparison.Ordinal) || line == "Canvas"))}, Help is {(help.Body.IsVisibleInTree() ? "there" : "not there")}"); Check(frame.Model.Arranged() == with, "the old tab is stored no more");
            frame.Model.Apply(with.Replace("\"reference\",", "").Replace(",\"reference\"", "")); await Rest(); Check(!Lines().Any(line => line.Contains("not open", StringComparison.Ordinal) || line == "Canvas") && frame.Model.Arranged().Contains("\"canvas\"", StringComparison.Ordinal), "a group of the old tab alone: " + string.Join(", ", Lines().Where(line => line.Contains("open", StringComparison.Ordinal))));
        }
        frame.Model.Apply(kept); await Frames(2);

        session.QueueFree(); await Frames(2); bool Seen(Dummy part) => part.Body.IsVisibleInTree() && frame.IsAncestorOf(part.Body) || frame.FindChildren("Leaving_" + part.Body.Name, "", true, false).OfType<Control>().Any(seat => seat.IsVisibleInTree());
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_K0_LIFE_PASS looked={looked}");
    }
}
