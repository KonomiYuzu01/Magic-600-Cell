using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// G1c of the styles, the half that needs a window: what is a list, a sheet or a page in `graphite`, with the real parts and rows of a host, beside the same parts in
// `plain`. What must never happen: a word or a stop of the keyboard that another style takes away or moves to another place, a row lower than a finger needs, a word
// that is cut, a control that is made anew because only the choice changed, and a picture that is drawn at rest.
internal static class K2GraphiteListsUi
{
    public const string Mode = "k2-graphite-lists";
    private const string Id = "graphite";

    // The roles of an open solve as the strip has them: one named with a short fact, one with a long one, one not named, one that cannot be.
    private sealed class Strip : IStripSource, IStripRoles, IStripNext
    {
        public event Action? Changed;
        public void Turn() => Changed?.Invoke();
        public IReadOnlyList<StripCell> Cells() => new[] { new StripCell("target", "Target", "O33.C22.ab", "", "set"), new StripCell("wanted", "Wanted", "O33.C7.dq", "at O33.C600.abc", "set"), new StripCell("buffer_a", "Buffer A", "not named", "", "unset"), new StripCell("buffer_b", "Buffer B", "O33.C600.abd", "holds O33.C118.abe", "invalid") };
        public IReadOnlyList<TupleProblem> Problems() => Array.Empty<TupleProblem>();
        public string? Pressed => "wanted";
        IStripRoles? IStripSource.Roles => this; IStripNext? IStripSource.Bookmark => this;
        public void Use(string slot) { } public void TypeName(string slot, string name) { } public void Swap() { } public void Clear() { }
        public NameChoices Names(string slot, string typed) => new(Array.Empty<string>(), 0);
        public bool KeepsNext => true; public StripNext? Next => null; public string NextWords => "none kept"; public PressQuestion? Question => null;
        public void KeepNext() { } public void ActivateNext() { } public void AnswerNext(bool yes) { } public void ClearNext() { }
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null;
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest(string what) { await Frames(6); for (int i = 0; Baker.Now.IsProcessing(); i++) { Check(i < 2000, what + ": the baker does not come to rest"); await Frames(1); } await Frames(6); }
        if (card) { GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() })); DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); }
        Node place = host; SubViewport? port = null; if (card) { port = new SubViewport { Size = new Vector2I(1920, 1080), RenderTargetUpdateMode = SubViewport.UpdateMode.Always, GuiEmbedSubwindows = true }; host.AddChild(port); place = port; } else tree.Root.Size = new Vector2I(1920, 1080);
        var session = new LiveSession(root, folder); place.AddChild(session); if (session.FindChild("SampleTaskClock", true, false) is Godot.Timer runs) runs.Stop(); await Frames(60); ChromeFrame frame = session.Frame; var said = new List<string>(); Safe.Reset();
        DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); MotionTable motions = MotionTable.Parse(File.ReadAllText(Path.Combine(design, "motion.json")), system);
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray();
        TokenSet Tokens(double text = 1, string? density = null) => new(system, themes.First(one => one.Id == Id), density ?? system.ShippedDensity, text, null, null, false);
        var styles = new StyleResolver(design, system, themes, motions) { Report = said.Add }; Controls.Into(styles); PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); Baker.Folder = Path.Combine(design, "styles/materials"); frame.PlansOf = style => PlanSet.Load(Path.Combine(design, "styles", style.Name, "plans.json"));
        var on = new StyleOn(styles, said.Add); Viewport eye = place as Viewport ?? tree.Root;
        async Task Shot(string name) { if (!card) return; await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = eye.GetTexture().GetImage(); image.SavePng(Path.Combine(folder, name + ".png")); }

        // The parts on two grounds, a well and the block, each as wide as its seat in the room Solve is.
        var board = new Control { Name = "Board", MouseFilter = Control.MouseFilterEnum.Stop }; var block = new ColorRect { MouseFilter = Control.MouseFilterEnum.Ignore }; board.AddChild(block); var wells = new List<ColorRect>(); var all = new List<Control>();
        Control Well(Control part) { var well = new ColorRect { ClipContents = true }; board.AddChild(well); wells.Add(well); well.AddChild(part); all.Add(part); return well; }
        var roles = new Strip(); RelationStrip? strip = null; var column = new VBoxContainer { Name = "StepsColumn" }; column.AddChild(strip = new RelationStrip(roles, () => frame.Tokens, _ => 0)); var model = new StepsModel(new AdrP1Ui.Closed()); var steps = new StepsRowView(model, () => frame.Tokens, () => (false, null)); column.AddChild(steps);
        var solve = new P5LocksUi.Solve(); LockLayers locks = solve.Locks = new LockLayers(solve); PiecePages pages = solve.Pages = new PiecePages(solve, new PieceSight(_ => null, _ => false, slot => slot)); var panel = new LocksPanel(locks, () => frame.Tokens, () => pages.Meant().What, () => pages.Group); var page = new PiecePageView(pages, () => frame.Tokens, (_, _) => { }, (_, _) => { });
        var reader = new K2HistoryUi.Reader(root); CommandReceipt receipt = reader.Receipt(); var history = new SolveHistory(); history.Take(receipt); history.Step(reader, false); var past = new SolveHistoryPanel(history, () => frame.Tokens, row => row switch { "protection.orbit.set" => "Protect orbit", "macro.save" => "Save macro", _ => null });
        Well(column); Well(panel); Well(page); Well(past); frame.AddChild(board); panel.Shown(true); page.Shown(true); steps.Shown(true);
        void Lay() { Vector2 size = eye.GetVisibleRect().Size; double scale = frame.Tokens.DisplayScale; board.Size = size; block.Size = size; block.Color = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "ground.body")); float wide = (size.X - 60) / 4; for (int i = 0; i < wells.Count; i++) { (wells[i].Position, wells[i].Size, wells[i].Color) = (new Vector2(12 + i * (wide + 12), 12), new Vector2(wide, size.Y - 24), ChromeBody.Engine(PartStyles.Now.Ink(Parts.Steps, "ground.read"))); (all[i].Position, all[i].Size) = (new Vector2(10, 10), wells[i].Size - new Vector2(20, 20)); } }
        async Task Wear(string id, TokenSet tokens) { frame.ApplyTokens(tokens, true); if (on.Id == id) on.Follow(tokens); else Check(on.Put(id, tokens), id + " is refused: " + string.Join("; ", said)); strip!.Recolour(); past.Refresh(); await Frames(2); Lay(); await Rest(id); Lay(); await Rest(id); Check(Safe.Log.All(one => !card && one.Contains("material", StringComparison.Ordinal)), id + ": " + string.Join("; ", Safe.Log)); }
        var step = new P5LocksUi.Each(() => { panel.Step(); locks.Step(true, false); pages.Step(true, false); }); board.AddChild(step); await Wear(PlainStyle.Id, Tokens());
        foreach (string name in new[] { "Ring", "Layer 3 around C22" }) solve.Layers.Add(new P5LocksUi.Kept(solve.Layers.Count + 1) { Name = name, On = name == "Ring" });
        solve.Tell(); pages.Choose(7, null); await Frames(3); locks.ProtectPiece(7); await Rest("filled");

        // What somebody hears of the parts, and where the keyboard stops, in its order. Of a list whose rows are made as they come into sight, as many as fit: they are not counted.
        IEnumerable<Control> Whole() => all.SelectMany(part => part.FindChildren("*", nameof(Control), true, false).OfType<Control>()).Where(one => one.IsVisibleInTree()); IEnumerable<Control> Firm() => Whole().Where(one => !past.List.IsAncestorOf(one));
        string[] Words() => Firm().SelectMany(one => one switch { Button button => new[] { "key " + (button.Text.Length > 0 ? button.Text : button.TooltipText) }, Label { Text.Length: > 0 } label => label.Text.Split(" \u00b7 "), LineEdit field => new[] { "field " + field.PlaceholderText }, PartLines rows => new[] { "rows " + rows.Name }, _ => Array.Empty<string>() }).Where(one => one.Length > 0).ToArray();
        string[] Order() => Firm().Where(one => one.FocusMode == Control.FocusModeEnum.All).Select(one => one.GetClass() + " " + (one is Button button ? button.Text.Length > 0 ? button.Text : button.TooltipText : one.Name.ToString().StartsWith('@') ? "" : one.Name)).ToArray();
        void Same(string[] was, string[] now, string what) => Check(was.Order(StringComparer.Ordinal).SequenceEqual(now.Order(StringComparer.Ordinal)), $"{what}: {string.Join(" | ", now.Except(was).Take(6))} for {string.Join(" | ", was.Except(now).Take(6))}");
        // A word is cut where its label gives it less room than it takes and no tip says it whole.
        IEnumerable<string> Cut() => Whole().Select(one => one switch
        {
            Label { AutowrapMode: TextServer.AutowrapMode.Off, Text.Length: > 0 } label when label.GetThemeFont("font").GetStringSize(label.Text, HorizontalAlignment.Left, -1, label.GetThemeFontSize("font_size")).X > label.Size.X + 1 && !label.TooltipText.Contains(label.Text, StringComparison.Ordinal) => label.Text,
            Label label when label.GetParent() is Control { ClipContents: true } holder && label.GetMinimumSize().X > holder.Size.X + 1 => label.Text,
            Button { Text.Length: > 0, ClipText: false } button when button.GetGlobalRect().End.X > button.GetParent<Control>().GetGlobalRect().End.X + 1 => button.Text, _ => "",
        }).Where(one => one.Length > 0);

        // The sheets: the finder with a word, a menu at the pointer and the sheet of the keys. Each says the same as in `plain`, comes at once by the keyboard, and hides no word of its own.
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/command-table.json"))); foreach (string more in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" }) registry.AddRows(File.ReadAllText(Path.Combine(design, more)));
        var finder = (CommandPalette)frame.Overlays.FindChild("CommandPalette", true, false); var keys = (ShortcutSheet)frame.Overlays.FindChild("ShortcutSheet", true, false); var menu = new ContextMenuOverlay(registry, (row, _) => row == "session.redo" ? "nothing to redo" : null, () => frame.Tokens); frame.Overlays.AddChild(menu);
        var offers = new ContextMenu(new RadialMenu("menu.piece", "O33.C22.ab", new[] { "session.undo", "session.redo", "command.find", "help.open" }.Where(registry.Commands.ContainsKey).Select(row => new RadialEntry(row, null, null)).ToArray()), 2);
        async Task<Dictionary<string, string[]>> Sheets(string style, string at)
        {
            board.Visible = false; var told = new Dictionary<string, string[]>();
            async Task One(string name, ChromeOverlay sheet, Action opens)
            {
                opens(); await Rest(name); Check(sheet.IsOpen && sheet.Modulate.A > .999f, at + name + " does not stand at once"); Control[] own = sheet.FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(one => one.IsVisibleInTree()).ToArray();
                told[name] = own.Select(one => one is Button button ? "key " + (button.Text.Length > 0 ? button.Text : button.TooltipText) : one is Label label ? label.Text : "").Where(one => one.Trim().Length > 0).ToArray(); await Shot($"{style}-{name}");
                Rect2 window = eye.GetVisibleRect(); foreach (Label label in own.OfType<Label>().Where(one => one.AutowrapMode == TextServer.AutowrapMode.Off && !one.ClipText && !own.OfType<ScrollContainer>().Any(scroll => scroll.IsAncestorOf(one)))) Check(window.Encloses(label.GetGlobalRect().Grow(-1)), $"{at}{name}: \"{label.Text}\" stands outside the window"); sheet.Close(); await Frames(2);
            }
            await One("finder", finder, () => { finder.Open(true); finder.Type("prot"); }); await One("menu", menu, () => menu.Open(offers, keys.Keymap, new Vector2(500, 300), true)); await One("keys", keys, () => { keys.Open(); keys.Open(true); }); board.Visible = true; return told;
        }
        var sheets = await Sheets(PlainStyle.Id, "plain: "); Check(sheets.Values.All(one => one.Length > 4), "the fixture: a sheet is empty");

        // What is written and read: a script with its margin and the console. In `plain` the field is as it was before it had one.
        var page_ = new ColorRect { Visible = false }; var written = new VBoxContainer { Size = new Vector2(900, 620), Position = new Vector2(12, 12) }; page_.AddChild(written); frame.AddChild(page_);
        var code = new CodeEdit { GuttersDrawLineNumbers = true, CustomMinimumSize = new Vector2(0, 260), Text = string.Join("\n", Enumerable.Range(1, 9).Select(line => $"let line{line} = count(pieces(O33));")) }; written.AddChild(code); code.SetCaretLine(3); page_.Visible = true; await Frames(3); int bare = code.GetTotalGutterWidth();
        ScriptMargin margin = ScriptMargin.On(code, line => line == 5 ? PartStates.Wrong : line < 3 ? PartStates.Locked : PartStates.Rest); await Frames(3); int before = code.GetTotalGutterWidth(); Check(before == bare && !code.HighlightCurrentLine && margin.Wide == 0, $"the margin is there in plain: {before} for {bare}");
        page_.Visible = false; var heard = new FeedbackModel(); var console = new FeedbackPanel(heard, FeedbackPanel.Kind.Console, () => frame.Tokens) { SizeFlagsVertical = Control.SizeFlags.ExpandFill }; written.AddChild(console);
        foreach (var (kind, text) in new[] { (ConsoleKind.Typed, "layers(O33, C22)"), (ConsoleKind.Result, "Table: 8 rows, 4 columns"), (ConsoleKind.Typed, "ring(3)"), (ConsoleKind.Error, "Line 4: preview is not in the effects"), (ConsoleKind.Lock, "O33.C22 is locked"), (ConsoleKind.Echo, "Undo") }) heard.Log(ConsoleRows.Write(kind, text));
        // The record of the program in a narrow place.
        var rows = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json"))); var told = new FeedbackModel { Clock = () => "20:54:26" }; string find = rows.Commands.First(one => one.Value.Label == "Close innermost transient").Key;
        told.Log(ConsoleRows.Write(ConsoleKind.Echo, CallLine.Echo(find, null))); var record = new FeedbackPanel(told, FeedbackPanel.Kind.Console, () => frame.Tokens) { Registry = rows, Size = new Vector2(224, 300), Position = new Vector2(920, 12) }; page_.AddChild(record);
        string[] Lines() => console.FindChildren("*", nameof(Label), true, false).OfType<Label>().Where(one => one.IsVisibleInTree() && one.Text.Length > 0).Select(one => one.Text).ToArray();
        async Task Written(string style, string at, string[]? was)
        {
            (page_.Visible, board.Visible, page_.Size, page_.Color) = (true, false, eye.GetVisibleRect().Size, ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "ground.read"))); console.Refresh(); await Rest("written"); await Shot(style + "-written"); if (was != null) Same(was, Lines(), at + "the console says something else");
            int wide = code.GetTotalGutterWidth(); Check(style == PlainStyle.Id ? wide == bare && !code.HighlightCurrentLine : code.IsGutterDrawn(0) && code.GetGutterWidth(0) == margin.Wide && wide > bare && margin.Wide > 0 && code.HighlightCurrentLine, $"{at}the margins are {wide} wide, {bare} without the strip of {margin.Wide}");
            // A button that has the keyboard is read as it is at rest.
            if (style != PlainStyle.Id) foreach (string type in new[] { "Button", "ToolButton", ControlSlots.MainButton, ControlSlots.MainTool, ControlSlots.SmallKey }) { Color held = frame.GetThemeColor("font_focus_color", type), rest = frame.GetThemeColor("font_color", type); Check(held == rest, $"{at}the words of a {type} that has the keyboard are {held} and not {rest}"); }
            // A field with nothing in it that takes no letter has neither strip nor line; given back, it has both.
            if (style != PlainStyle.Id) { string held = code.Text; (code.Text, code.Editable) = ("no script is open", false); await Frames(4); Check(!code.IsGutterDrawn(0) && !code.HighlightCurrentLine, at + "an empty field has a margin"); (code.Text, code.Editable) = (held, true); code.SetCaretLine(3); await Frames(4); Check(code.IsGutterDrawn(0) && code.HighlightCurrentLine, at + "the margin does not come back"); await Rest("given back"); }
            // Before an answer stands nothing, and what went wrong has its sign at the end of its line.
            foreach (HBoxContainer line in console.List.FindChildren("*", nameof(HBoxContainer), true, false).OfType<HBoxContainer>().Where(one => one.HasMeta("console"))) { var kind = (ConsoleKind)(int)line.GetMeta("console"); Label[] parts = line.GetChildren().OfType<Label>().Where(one => one.Visible).ToArray(); if (style != PlainStyle.Id) Check(kind switch { ConsoleKind.Typed or ConsoleKind.Echo => parts.Length == 2 && parts[0].Text.Length == 0, ConsoleKind.Result => parts.Length == 1, _ => parts.Length == 2 && parts[1].Text.Length == 0 }, $"{at}the line {kind} has its sign elsewhere"); }
            foreach (float room in new[] { 224f, 340f })
            {
                record.Size = new Vector2(room, 300); record.Refresh(); await Frames(5); Label words = record.FindChildren("RecordWords", nameof(Label), true, false).OfType<Label>().Last(); double word = words.Text.Split(' ').Max(one => words.GetThemeFont("font").GetStringSize(one, HorizontalAlignment.Left, -1, words.GetThemeFontSize("font_size")).X);
                if (style == PlainStyle.Id) Check(words.GetParent() is HBoxContainer { } line && line.GetChildCount() == 5, $"{at}a line of the record is built otherwise"); else Check(words.Size.X >= word && (room < 300 || !((BoxContainer)words.GetParent()).Vertical), FormattableString.Invariant($"{at}in {room} px the words of the record are {words.Size.X:0} wide, and one of them is {word:0}"));
            }
            await Shot(style + "-record"); int again = 0; void count() => again++; code.Draw += count; console.List.Draw += count; await Frames(60); code.Draw -= count; console.List.Draw -= count; Check(again == 0, $"{at}{again} drawings at rest of what is written"); (page_.Visible, board.Visible) = (false, true);
        }
        await Written(PlainStyle.Id, "plain: ", null); page_.Visible = true; console.Refresh(); await Frames(2); string[] spoken = Lines(); page_.Visible = false; Check(spoken.Length == 6, "the fixture: " + string.Join(" | ", spoken));

        string[] words = Words(), order = Order(); Check(words.Length > 25 && order.Length > 10, $"the fixture: {words.Length} words, {order.Length} stops"); await Shot("plain"); int drawn = 0; var rowsOf = (PartLines)panel.FindChild("LocksRows", true, false); var stepsOf = (PartLines)page.FindChild("PieceRows", true, false);
        foreach ((string density, double least, double text, Vector2I size) in new[] { (system.Densities[0], 24.0, 1.25, new Vector2I(1920, 1080)), (system.Densities[0], 24.0, 1.0, new Vector2I(1280, 720)), (system.Densities[1], 28.0, 1.0, new Vector2I(1920, 1080)) })
        {
            string at = $"at {size}, {density}, {text}: "; if (port != null) port.Size = size; else tree.Root.Size = size; await Wear(Id, Tokens(text, density)); locks.Step(true, false); await Frames(2);
            Same(words, Words(), at + "other words"); Check(order.SequenceEqual(Order()), at + "the keyboard goes another way: " + string.Join(", ", Order().Except(order)));
            await Shot($"graphite-{size.X}-{density}"); string[] cut = Cut().Distinct().ToArray(); Check(cut.Length == 0, at + "cut: " + string.Join(" | ", cut.Take(8)));
            // No row is lower than the page says, and the keys within the rows are lower than they are.
            foreach (string key in new[] { "lock/1", "lock/2" }) Check(rowsOf.Of(key) is { } row && row.Size.Y >= Math.Round(least * text) - .5, $"{at}the row {key} is {rowsOf.Of(key)?.Size.Y} high and not {least * text}");
            foreach (Control row in strip!.FindChildren("Strip_*", "", true, false).OfType<Control>()) Check(row.Size.Y >= least * text, $"{at}{row.Name} is {row.Size.Y} high");
            foreach (string key in new[] { "RoleSwap", "RoleClear", "NextKeep", "StepsLast", "StepsBack" }) { var button = (Button)column.FindChild(key, true, false); Check(button.Size.Y <= 26 * text + .5 && button.Size.Y >= 22 * text, $"{at}the key {key} is {button.Size.Y} high"); }
        }

        foreach ((double text, Vector2I size) in new[] { (1.25, new Vector2I(1920, 1080)), (1.0, new Vector2I(1280, 720)) })
        {
            if (port != null) port.Size = size; else tree.Root.Size = size; await Wear(Id, Tokens(text)); foreach (var (name, was) in sheets) Same(was, (await Sheets(Id + "-" + size.X, $"{size}: "))[name], name + " says something else"); await Written(Id, $"{size}: ", spoken);
        }

        // The choice goes through the rows, and nothing is made anew for it; then nothing is drawn.
        if (port != null) port.Size = new Vector2I(1920, 1080); else tree.Root.Size = new Vector2I(1920, 1080); await Wear(Id, Tokens(1.25)); ulong[] had = Whole().Select(one => one.GetInstanceId()).ToArray(); rowsOf.GrabFocus(); rowsOf.Choose("lock/2"); await Rest("chosen"); await Shot("graphite-chosen");
        stepsOf.GrabFocus(); stepsOf.Choose(stepsOf.Row?.Key ?? PieceRows.Of(pages, pages.Front)[^3].Key); roles.Turn(); await Rest("turned"); Check(had.SequenceEqual(Whole().Select(one => one.GetInstanceId())), "a choice makes controls anew");
        void count() => drawn++; Control[] still = Whole().ToArray(); foreach (Control one in still) one.Draw += count; await Frames(120); foreach (Control one in still) one.Draw -= count; Check(drawn == 0 && !Baker.Now.IsProcessing(), drawn + " drawings at rest");
        await Shot("graphite-page"); board.Visible = false; foreach (string room in System.Environment.GetEnvironmentVariable("M600_LOOK") == null ? Array.Empty<string>() : frame.Workspaces.Order) { frame.SelectWorkspace(room); await Rest(room); await Shot("room-" + room.Replace('.', '-')); } frame.Model.RevealDock(DockSide.Right, LabFrame.Look, frame.Folds(DockSide.Right)); await Rest("settings"); await Shot("room-settings"); board.Visible = true;

        await Wear(PlainStyle.Id, Tokens()); await Shot("plain-back"); await Written(PlainStyle.Id, "after the way back: ", spoken); Same(words, Words(), "the words after the way back"); Check(order.SequenceEqual(Order()), "the order after the way back"); Check(said.Count == 0, "said: " + string.Join("; ", said));
        GD.Print($"LOOKLAB_K2_GRAPHITE_LISTS {words.Length} words, {order.Length} stops"); GD.Print("LOOKLAB_K2_GRAPHITE_LISTS_PASS"); session.QueueFree(); await Frames(3);
    }
}
