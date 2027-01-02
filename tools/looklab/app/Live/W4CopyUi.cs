using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// W4 in the engine: the lines of a practice copy under Local, the sheet with the five switches by keys alone, the line and the list of what came
// along, and in the copy the band and the two places that say whose settings they change. At three sizes, each part whole. With a real display and
// M600_W4_PICTURES, each state is kept as a picture there.
internal static class W4CopyUi
{
    public const string Mode = "w4-copy", RememberedFault = "w4-copy-remembered", Pictures = "M600_W4_PICTURES";

    // A solve with everything in it, and what does not come from it, by the host's own form.
    private const string Things = """
        {"came":[{"count":12,"kind":"macro"},{"count":2,"kind":"set"},{"count":3,"kind":"saved_filter"},{"count":41,"kind":"key_binding"},{"count":4,"kind":"named_layout"},{"count":2,"kind":"script"},{"count":2,"kind":"active_script"}],
         "stayed":[{"count":1,"kind":"script","names":["scripts/three ring search.6cs"],"reason":"unusable","why":"its file is not there"},
                   {"count":2,"kind":"untitled_script","names":["untitled-1","untitled-2"],"reason":"unusable","why":"they are in no file yet"},
                   {"count":1,"kind":"boxed_file","names":[],"reason":"of_the_solve","why":"it belongs to the solve"}]}
        """;

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0, shots = 0; string? kept = DisplayServer.GetName() == "headless" ? null : System.Environment.GetEnvironmentVariable(Pictures);
        tree.Root.Size = new Vector2I(1280, 720); var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport(); Safe.Reset(); string at = "";
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.25), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_W4_COPY_WRONG " + at + what); } }
        async Task Shot(string name)
        {
            shots++; if (string.IsNullOrEmpty(kept)) return;
            await Rest(); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = tree.Root.GetTexture().GetImage();
            Directory.CreateDirectory(kept); image.SavePng(Path.Combine(kept, $"{tree.Root.Size.X}-{name}.png"));
        }
        async Task Press(Key key, bool shift = false) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, ShiftPressed = shift }); await Frames(3); }
        static Control Box(ChromeOverlay sheet) => sheet.GetChildren().OfType<PanelContainer>().First();
        string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";
        // Each text that a part draws stands whole inside it, and the part inside the window.
        void Whole(Control part, string what)
        {
            Rect2 room = port.GetVisibleRect(); Check(part.IsVisibleInTree() && room.Encloses(part.GetGlobalRect()), $"{what} stands at {part.GetGlobalRect()}");
            foreach (Control one in part.FindChildren("*", "", true, false).OfType<Control>().Where(one => one is Label or Godot.Button && one.IsVisibleInTree()))
                if (one is Label { AutowrapMode: TextServer.AutowrapMode.Off, TextOverrunBehavior: TextServer.OverrunBehavior.NoTrimming } or Godot.Button && one.Size.X + .5f < one.GetCombinedMinimumSize().X || one is Label text && text.GetVisibleLineCount() < text.GetLineCount())
                    Check(false, $"{what}: \"{(one as Label)?.Text ?? (one as Godot.Button)?.Text}\" is cut");
        }

        using JsonDocument told = JsonDocument.Parse("{\"things\":" + Things + "}"); CameAlong along = CameAlong.Read(told.RootElement)!;
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/command-table.json"))); registry.AddRows(File.ReadAllText(Path.Combine(root, "tools/looklab/data/design/command-rows-d03.json")));
        var asked = new List<string?>(); string? refuses = null; bool open = false;
        var choice = new TakeAlongSheet(() => frame.Tokens); var list = new CameAlongSheet(() => frame.Tokens); frame.Overlays.AddChild(choice); frame.Overlays.AddChild(list);
        choice.Asked += left => { asked.Add(TakeAlong.Argument(left)); if (refuses == null) { choice.Close(); open = true; Lines(); } else choice.Tell(refuses); };
        void Lines()
        {
            Control readouts = frame.Local.Readouts; const string tries = "Try it on a practice copy", shows = "The practice copy is open: show its window", again = "Open the last practice copy again";
            CopyLines.Way(readouts, CopyLines.ButtonName, open ? shows : tries, null, () => { });
            CopyLines.Way(readouts, CopyLines.ChooseName, open ? null : TakeAlong.Title, null, () => choice.Open(), true);
            CopyLines.Way(readouts, CopyLines.LineName, open ? along.Line : null, null, () => list.Show(along));
            CopyLines.Way(readouts, CopyLines.ListName, open ? CameAlong.Title : null, null, () => list.Show(along), true);
            CopyLines.Way(readouts, CopyLines.AgainName, open ? null : again, null, () => { });
        }
        frame.Rebuilt += Lines; frame.SelectWorkspace("solve"); Lines(); await Rest();
        // The pictures are of the parts; the two views keep the picture that they have, which a software driver draws slowly.
        foreach (Node view in session.FindChildren("*", nameof(SubViewport), true, false)) (((SubViewport)view).RenderTargetUpdateMode, ((SubViewport)view).Disable3D) = (SubViewport.UpdateMode.Disabled, true);
        Godot.Button Way(string name) => frame.Local.Readouts.GetNode<Godot.Button>(name);

        foreach (Vector2I size in new[] { new Vector2I(960, 600), new Vector2I(1280, 720), new Vector2I(1920, 1080) })
        {
            at = $"{size.X}x{size.Y}: "; tree.Root.Size = size; open = false; frame.States.Say(Special.Practice, null); await Rest(); Lines(); await Rest();
            bool seen = frame.Local.Readouts.IsVisibleInTree(); GD.Print($"LOOKLAB_W4_COPY {at}Local's lines {(seen ? "are seen" : "are not seen")}");
            if (seen) { Check(Way(CopyLines.ChooseName).IsVisibleInTree() && !Way(CopyLines.LineName).Visible, "the button of the sheet"); Whole(Way(CopyLines.ChooseName), "the button"); }
            await Shot("1-lines");

            // By keys alone: Tab through the switches and the two answers, Space switches, Enter makes the copy with just these.
            asked.Clear(); choice.Open(); await Frames(4); if (fault == RememberedFault) { ((CheckButton)choice.FindChild(TakeAlongSheet.SwitchName + "macros", true, false)).ButtonPressed = false; }
            Check(choice.Left.Count == 0, "the sheet opens with a switch off"); Whole(Box(choice), "the sheet"); await Shot("2-choose");
            var way = new List<string> { Keys() }; for (int i = 0; i < 6; i++) { await Press(Key.Tab); way.Add(Keys()); }
            Check(way.SequenceEqual(TakeAlong.Switches.Select(one => TakeAlongSheet.SwitchName + one.Kind).Append(TakeAlongSheet.MakeName).Append(TakeAlongSheet.CancelName)), "Tab goes " + string.Join(", ", way));
            for (int i = 0; i < 5; i++) await Press(Key.Tab, true); Check(Keys() == TakeAlongSheet.SwitchName + "filters", "Shift+Tab goes to " + Keys()); await Press(Key.Space); Check(choice.Left.SequenceEqual(new[] { "filters" }), "Space on the filters leaves " + string.Join(",", choice.Left));
            for (int i = 0; i < 3; i++) await Press(Key.Tab); await Press(Key.Space); Check(choice.Left.SequenceEqual(new[] { "filters", "scripts" }) && asked.Count == 0, "two switches are off: " + string.Join(",", choice.Left));
            refuses = "the disk is full"; await Press(Key.Enter); Check(choice.IsOpen && asked.SequenceEqual(new[] { "without filters,scripts" }) && choice.Left.Count == 2, $"a refusal: open {choice.IsOpen}, asked {string.Join("; ", asked)}"); Whole(Box(choice), "the sheet with a refusal"); await Shot("3-refused");
            await Press(Key.Escape); Check(!choice.IsOpen && asked.Count == 1, "Escape makes a copy"); choice.Open(); await Frames(3); Check(choice.Left.Count == 0, "the last choice is remembered");
            await Press(Key.Tab, true); Check(Keys() == TakeAlongSheet.CancelName, "the way back from the first switch is " + Keys()); foreach (Key leave in new[] { Key.Enter, Key.Space }) { await Press(leave); Check(!choice.IsOpen && asked.Count == 1, leave + " on Cancel makes a copy"); choice.Open(); await Frames(3); await Press(Key.Tab, true); }
            await Press(Key.Tab); refuses = null; await Press(Key.Enter); Check(!choice.IsOpen && asked.Count == 2 && asked[1] == null && open, "Enter with all switches on"); await Rest();

            // While the copy is open, its line and its list.
            if (seen) { Whole(Way(CopyLines.LineName), "the line"); Check(Way(CopyLines.LineName).Text == along.Line && Way(CopyLines.ListName).IsVisibleInTree() && !Way(CopyLines.ChooseName).Visible, "the lines over an open copy"); }
            await Shot("4-line"); Way(CopyLines.ListName).EmitSignal(BaseButton.SignalName.Pressed); await Frames(4);
            Check(list.IsOpen && list.FindChildren("*", "VBoxContainer", true, false).Count(one => one.HasMeta(CameAlongSheet.RowMeta)) == along.Rows.Count, "the list has not every row"); Whole(Box(list), "the list"); await Shot("5-list"); await Press(Key.Tab); Check(Keys() == CameAlongSheet.CloseName, "Tab leaves the list for " + Keys()); ScrollContainer rows = Box(list).FindChildren("*", "ScrollContainer", true, false).OfType<ScrollContainer>().First();
            await Press(Key.Pagedown); Check(rows.ScrollVertical > 0 == (rows.GetVScrollBar().MaxValue > rows.GetVScrollBar().Page + .5), "Page Down in the list"); await Press(Key.Escape); Check(!list.IsOpen, "Escape leaves the list");

            // In the copy: the band, and whose settings the panels change.
            foreach (bool? own in new bool?[] { true, false })
            {
                frame.States.Say(Special.Practice, StateBand.Practice(true, true, false, own).State); await Frames(4); var band = (Control)frame.FindChild("StateBandScroll", true, false); Check(band.IsVisibleInTree() && port.GetVisibleRect().Encloses(band.GetGlobalRect()), "the band");
                Check(band.FindChild("UnderPractice", true, false) is Label { Visible: true } == (own == true), "the band's second sentence"); await Shot(own == true ? "6-band-own" : "7-band-account");
            }
            frame.Reveal(DockSide.Right, "appearance"); await Rest();
            if (frame.FindChild("AppearancePanel", true, false) is AppearancePanel look && look.IsVisibleInTree())
            {
                look.Copy = CopyWords.Here; await Frames(3); Check(look.FindChild(AppearancePanel.CopyName, true, false) is Label { Text: CopyWords.Here } whose && whose.IsVisibleInTree(), "Appearance"); await Shot("8-appearance");
                look.Copy = null; await Frames(2); Check(look.FindChild(AppearancePanel.CopyName, true, false) == null, "Appearance in a solve");
            }
            else Check(false, "the panel Appearance does not show");
            if (frame.DrawerOpen) frame.CloseDrawer();
            string? whoseKeys = CopyWords.Outside; var map = new KeyMapPanel(frame, registry) { Copy = () => whoseKeys }; frame.Overlays.AddChild(map); map.Shown.Pin(true); map.Refresh(); await Rest();
            Check(map.FindChild(KeyMapPanel.CopyName, true, false) is Label { Text: CopyWords.Outside } keysOf && keysOf.IsVisibleInTree(), "the key map"); await Shot("9-key-map");
            whoseKeys = null; map.Refresh(); await Frames(2); Check(map.FindChild(KeyMapPanel.CopyName, true, false) is Label { Visible: false }, "the key map in a solve"); map.QueueFree(); await Frames(2);
            var sheet = new OwnChangesSheet(() => frame.Tokens); frame.Overlays.AddChild(sheet); sheet.Show(new[] { new OwnChange("keymap.global.F8", "Key F8", "Show the map", "unbound", false, true, null) }, null, CopyWords.Outside); await Frames(4);
            Check(sheet.FindChild(OwnChangesSheet.CopyName, true, false) is Label { Text: CopyWords.Outside }, "the own changes"); Whole(Box(sheet), "the own changes"); await Shot("10-own-changes"); sheet.Close(); sheet.QueueFree(); await Frames(2);
        }
        foreach (string line in wrong) GD.Print("LOOKLAB_W4_COPY_WRONG " + line);
        if (wrong.Count > 0) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + wrong[0]);
        GD.Print($"LOOKLAB_W4_COPY_PASS looked={looked} pictures={shots}");
    }
}
