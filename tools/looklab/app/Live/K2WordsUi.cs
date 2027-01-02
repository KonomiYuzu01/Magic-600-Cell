using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The words that run 1 saw cut (A-23 to A-31), in the engine: every panel, pane and layout of the lab's frame at 1280x720, and each word that a
// label, a button or a field shows there. A word is whole or not there; where a part of the text is left out the text ends with "…", and the
// tooltip has all of it. The measure is its own, so that it can fail for a control nobody thought of. It runs within the mode k2-numbers.
internal static class K2WordsUi
{
    private const float Hair = 1.5f;
    private static readonly Vector2I Least = new(1280, 720);

    public static async Task Run(ChromeFrame frame)
    {
        SceneTree tree = frame.GetTree(); Vector2I was = tree.Root.Size;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        var cut = new SortedDictionary<string, string>(StringComparer.Ordinal); int seen = 0, panels = 0;
        async Task Look(string place)
        {
            await Frames(3);
            foreach (int end in new[] { 0, 1 })
            {
                ScrollContainer[] wide = frame.FindChildren("*", nameof(ScrollContainer), true, false).OfType<ScrollContainer>().Where(s => s.IsVisibleInTree() && s.GetHScrollBar() is { } bar && bar.MaxValue > bar.Page + 1).ToArray();
                if (end == 1 && wide.Length == 0) break;
                foreach (ScrollContainer scroll in wide) scroll.ScrollHorizontal = end * 37;
                await Frames(3);
                foreach (Control control in frame.FindChildren("*", nameof(Control), true, false).OfType<Control>())
                {
                    if (!control.IsVisibleInTree() || Text(control).Trim().Length < 2) continue;
                    seen++;
                    foreach (string what in Faults(control)) cut.TryAdd(control.GetClass() + " " + Regex.Replace(frame.GetPathTo(control).ToString(), @"@(\w+)@\d+", "$1") + " " + Text(control), $"{place}{(end == 1 ? ", scrolled" : "")}: {what}: \"{Text(control)}\", drawn \"{Drawn(control)}\", tip \"{Tip(control)}\"");
                }
                foreach (ScrollContainer scroll in wide) if (GodotObject.IsInstanceValid(scroll)) scroll.ScrollHorizontal = 0;
            }
        }
        // A panel that was opened and shows no word was not looked at.
        void Read(string panel)
        {
            PanelStateBox? box = frame.FindChildren("*", nameof(VBoxContainer), true, false).OfType<PanelStateBox>().FirstOrDefault(box => box.Id == panel && box.IsVisibleInTree());
            if (box?.FindChildren("*", nameof(Control), true, false).OfType<Control>().Any(control => control.IsVisibleInTree() && Text(control).Trim().Length > 1) == true) panels++;
            else cut.TryAdd($"panel {panel}", box == null ? "it is not on the screen" : "it shows no word");
        }
        tree.Root.Size = Least; await Frames(3);
        foreach (string workspace in frame.Workspaces.Order)
        {
            frame.SelectWorkspace(workspace); await Look(workspace);
            if (workspace != frame.Workspaces.Order[0]) continue;
            foreach (DockSide side in Enum.GetValues<DockSide>())
                foreach (string panel in frame.Model.Docks[side].Panels.ToArray()) { frame.Model.RevealDock(side, panel, frame.Folds(side)); await Look(panel); Read(panel); }
            foreach (string pane in frame.PaneIds)
            {
                if (!frame.Model.IsOpen(pane)) frame.Model.Drop(pane, FrameModel.Pair, DropZone.Right);
                await Look(pane); frame.Model.Close(pane);
            }
        }
        frame.SelectWorkspace(frame.Workspaces.Order[0]); await Frames(3);
        void Wrong(string where, string what) => cut.TryAdd(where, what);
        int caps = await Caps(frame, Frames, Wrong); await Alone(frame, Frames, Wrong); await Again(frame, Frames, Wrong);
        tree.Root.Size = was; await Frames(3);
        foreach ((string where, string what) in cut) GD.Print($"LOOKLAB_K2_WORD_CUT {where} | {what}".Replace('\n', '/'));
        if (cut.Count > 0) throw new Exception($"{K2NumbersUi.Mode}: {cut.Count} texts are cut or missing; the first: {cut.First().Key}: {cut.First().Value}");
        GD.Print($"LOOKLAB_K2_WORDS_PASS panels={panels}/{Enum.GetValues<DockSide>().Sum(side => frame.Model.Docks[side].Panels.Count)} texts={seen} caps={caps}");
    }

    // A-23: two caps that do different things do not read alike, in any place where the keys mean something.
    private static async Task<int> Caps(ChromeFrame frame, Func<int, Task> frames, Action<string, string> wrong)
    {
        var map = (KeyMapPanel)frame.Overlays.FindChild("KeyMap", false, false); int seen = 0;
        map.Shown.Pin(true);
        foreach (string context in frame.Keys!.Bindings.Select(binding => binding.Context).Distinct())
        {
            map.ContextsOverride = new[] { context, "global" }; map.Refresh(); await frames(2);
            seen += map.Legends().Count();
            // A key that a level opened has its mark before its words.
            foreach (string mark in new[] { "", KeyDisclosure.Word + " · " })
                foreach (var alike in map.Legends(mark).GroupBy(cap => cap.Shown).Where(alike => alike.Select(cap => cap.Words).Distinct().Count() > 1))
                    wrong($"key map, {context}: {string.Join(" and ", alike.Select(cap => cap.Key))}", $"read alike: \"{alike.Key}\"");
            foreach (var cap in map.Legends()) if (!Flat(cap.Shown).Contains('…') && Flat(cap.Shown) != Flat(cap.Words)) wrong($"key map, {context}: {cap.Key}", $"\"{cap.Words}\" is cut without a sign: \"{cap.Shown}\"");
        }
        map.ContextsOverride = null; map.Shown.Pin(false); await frames(2);
        return seen;
    }

    private sealed class Steps : ISetupSource
    {
        public bool Opened => true;
        private readonly StripWays list = new(17, new[] { 115, 237 }, new[] { new StripWay("row", new[] { 1151, 372, 25, 1151 }) }, "What the program's table covers.", null);
        public StripWays? Ways => list;
        public string? Head => "Ways to the place of the wanted piece"; public string? Reason => null; public string? NoUse => "Buffer B is not named, and position 431 holds the wanted piece";
        public void Search(string named) { } public void Preview(StripWay way) { } public void Use(StripWay way) { }
    }

    private sealed class Reader : ICardReader
    {
        public string Name => "now";
        public IReadOnlyList<CardField> Read(PinnedCard card) => new CardField[] { new("N_c", "undefined"), new("undefined covers", "C151 C372") };
    }

    // A-24, A-26, A-27 and A-29: parts that only a solve or the product shows, in a dock as narrow as one is at this window.
    private static async Task Alone(ChromeFrame frame, Func<int, Task> frames, Action<string, string> wrong)
    {
        var cards = new PinnedCards(); cards.Pin(17); var card = new PinnedCardsPanel(cards, () => new Reader(), () => frame.Tokens);
        var parts = new (string Name, Control Part)[] { ("steps", new SetupWaysView(new Steps(), () => frame.Tokens)), ("cards", card), ("cap map", new CapMapPanel(new ChromeSettings(), () => frame.Tokens, "Cap map")) };
        foreach ((string name, Control part) in parts)
            foreach (int wide in new[] { 81, 184, 420 })
            {
                var dock = new ScrollContainer { ZIndex = 100, Theme = frame.Theme }; part.CustomMinimumSize = new Vector2(92, 0); part.SizeFlagsHorizontal = Control.SizeFlags.ExpandFill;
                dock.AddChild(part); frame.AddChild(dock); (dock.Position, dock.Size) = (new Vector2(300, 100), new Vector2(wide, 400)); await frames(4);
                int texts = 0;
                foreach (Control control in part.FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(control => control.IsVisibleInTree() && Text(control).Trim().Length > 1))
                { texts++; foreach (string what in Faults(control)) wrong($"{name}, {wide} px: {Text(control)}", $"{what}, drawn \"{Drawn(control)}\", tip \"{Tip(control)}\""); }
                if (texts < 4) wrong($"{name}, {wide} px", $"only {texts} texts are there");
                dock.RemoveChild(part); dock.Free();
            }
        foreach ((string _, Control part) in parts) part.Free();
        // The map of the orbits follows its model while it stands in no room, and comes back where the letters are larger: its cells are as wide as the
        // words there. GitHub's run of 1 January 2027 found one that was not.
        var map = new OrbitMapPane(LabFrame.SolveOf(frame).Rail!, frame, _ => { }); var large = (Theme)frame.Theme.Duplicate();
        foreach (Button cell in map.FindChildren("OrbitMap*", nameof(Button), true, false).OfType<Button>().Take(1)) large.SetFontSize("font_size", cell.ThemeTypeVariation.IsEmpty ? "Button" : cell.ThemeTypeVariation, 26);
        var place = new PanelContainer { ZIndex = 100, Theme = frame.Theme, Position = new Vector2(40, 60) }; place.AddChild(map); frame.AddChild(place); place.Size = new Vector2(880, 500); await frames(4);
        place.RemoveChild(map); place.Theme = large; map.Refresh(); place.AddChild(map); await frames(4);
        int orbits = 0;
        foreach (Button cell in map.FindChildren("OrbitMap*", nameof(Button), true, false).OfType<Button>()) 
        {
            orbits++; foreach (string what in Faults(cell)) wrong($"the map's cell in large letters: {Text(cell)}", what);
            if (cell.Size.X > FrameFit.FreePaneMinWidth - 40) wrong($"the map's cell in large letters: {Text(cell)}", $"{cell.Size.X} px wide, more than the narrowest pane shows");
        }
        if (orbits < 35) wrong("the map in large letters", $"only {orbits} cells are there");
        place.Free();
        // A number with what belongs to it, in every room from none to all of it.
        string[] numbers = { "1.25x", "14.22ms", "1,510th", "-0.5", "3/5", "c362.4+", "12 moves", "2026-12-29 10:52", "10^6 steps", "gap 0.30x, shrink 0.55x" };
        var narrow = new VBoxContainer { ZIndex = 100, Theme = frame.Theme, Position = new Vector2(300, 60) }; frame.AddChild(narrow);
        foreach (string number in numbers)
        {
            narrow.AddChild(ChromeWidgets.Text(number, "", true)); narrow.AddChild(new Button { Text = number, ClipText = true, Alignment = HorizontalAlignment.Left });
            narrow.AddChild(new Label { Text = number, AutowrapMode = TextServer.AutowrapMode.WordSmart }); var field = new LineEdit { Text = number }; field.AddThemeConstantOverride("minimum_character_width", 0); narrow.AddChild(field);
        }
        for (int wide = 6; wide < 190; wide += 4)
        {
            narrow.Size = new Vector2(wide, 0); await frames(3);
            foreach (Control control in narrow.GetChildren().OfType<Control>()) foreach (string what in Numbers(Text(control), Drawn(control))) wrong($"a {control.GetClass()} of {wide} px: {Text(control)}", $"{what}, drawn \"{Drawn(control)}\"");
        }
        narrow.Free();
        // A label that was made to be clipped and then wraps stands in the height of its lines.
        var lines = new VBoxContainer { ZIndex = 100, Theme = frame.Theme, Position = new Vector2(300, 60) }; frame.AddChild(lines); lines.Size = new Vector2(140, 0);
        Label both = ChromeWidgets.Text("Jumble on · the solve is not finished, and its record is read", "", true); both.AutowrapMode = TextServer.AutowrapMode.WordSmart; lines.AddChild(both); await frames(4);
        if (both.GetLineCount() < 2 || both.Size.Y < both.GetLineCount() * both.GetLineHeight()) wrong("a label that clips and wraps", $"it is {both.Size.Y} px high for {both.GetLineCount()} lines");
        lines.Free();
        // A run without a blank that is wider than its lines goes on in the next one, with every sign of it.
        foreach (string run in new[] { "二十四胞体の長い名前と覚え書き二十四胞体の長い名前と覚え書き", "sessions/solve-of-the-week/checkpoints/before_the_last_orbit.6cs", "3fa95c0be17724d1a8e6b2f40c9d5e7718a3b6c4d2e1f09587a6b5c4d3e2f1a0", "log 172,440 of sessions_without_any_blank_in_their_names_172,440_and_so_on" })
            foreach (int wide in new[] { 81, 184 })
            {
                var note = new Label { Text = run, AutowrapMode = TextServer.AutowrapMode.WordSmart, ZIndex = 100, Theme = frame.Theme, Position = new Vector2(300, 60) }; frame.AddChild(note); note.Size = new Vector2(wide, 0); await frames(3);
                if (string.Concat(Drawn(note).Where(sign => !char.IsWhiteSpace(sign))) != string.Concat(run.Where(sign => !char.IsWhiteSpace(sign))) || note.GetLineCount() < 2) wrong($"a run in a label of {wide} px: {run}", $"{note.GetLineCount()} lines, drawn \"{Drawn(note)}\"");
                foreach (Match number in Regex.Matches(string.Concat(Drawn(note).Where(sign => sign != '\n')), "172,440"))
                    if (Enumerable.Range(0, Drawn(note).Length).Where(i => Drawn(note)[i] != '\n').Skip(number.Index).Take(7).Select(i => note.GetCharacterBounds(i).Position.Y).Distinct().Count() > 1) wrong($"a number in a label of {wide} px: {run}", $"it stands on two lines: \"{Drawn(note)}\"");
                if (Tip(note).Length > 0) wrong($"a run in a label of {wide} px: {run}", $"all of it stands there, and its tooltip says \"{Tip(note)}\"");
                note.Free();
            }
        // A cap has no room for a word in two parts: it ends with its sign.
        foreach (float wide in new[] { 40f, 60f })
            if (NumberKeeper.Flow(frame.GetThemeFont("font"), 11, "Orientation-of-everything", wide, 2) is var cap && (Regex.IsMatch(cap, @"\w\n\w") || wide < 50 && !cap.Split('\n')[0].EndsWith('…'))) wrong($"a word on a cap of {wide} px", $"it is drawn \"{cap}\"");
        // What a view says before a commit can be read to its end in the least view.
        foreach (string? words in new[] { HiddenEffect.Line(0, true), HiddenEffect.Line(3094, false), HiddenEffect.Line(3094, true) })
        {
            var view = new ViewFrame("Global", frame.Tokens) { Theme = frame.Theme, ZIndex = 100 }; frame.AddChild(view);
            PanelContainer note = SessionWidgets.Chip(words!, frame.Tokens.C("severity.warning"), words!); NumberKeeper.Wrap(note, frame.Tokens.Px("dock.width") / 2f);
            view.Tools.AddChild(SessionWidgets.Chip("preview pending", frame.Tokens.C("state.pending"))); view.Tools.AddChild(note); (view.Position, view.Size) = (new Vector2(300, 100), new Vector2(FrameFit.MinViewWidth, 400)); await frames(4);
            Label label = note.GetChild<Label>(0); Rect2 at = label.GetGlobalRect(), whole = view.GetGlobalRect();
            if (view.Size.X > FrameFit.MinViewWidth + .5f || Drawn(label).Contains('…') || Flat(Drawn(label)) != Flat(words!) || !whole.Encloses(at) || Faults(label).Any())
                wrong($"a view of {view.Size.X} px: {words}", $"drawn \"{Drawn(label)}\" at {at} of {whole}: {string.Join("; ", Faults(label))}");
            for (Node? node = label.GetParent(); node is Control around; node = node.GetParent()) if (around is ScrollContainer && at.End.Y > around.GetGlobalRect().End.Y + 1) wrong($"the foot of a view: {words}", $"{at} ends below {around.GetGlobalRect()}");
            view.Free();
        }
    }

    // A-31: what was cut is whole again once its edge gives it the room, and is drawn in the new ink after a change of the theme, without a pointer on it.
    private static async Task Again(ChromeFrame frame, Func<int, Task> frames, Action<string, string> wrong)
    {
        const string Long = "Start of the session, and more words"; Theme Of(Color ink) { var theme = new Theme(); theme.SetColor("font_color", "LineEdit", ink); return theme; }
        Color first = frame.Tokens.C("severity.error"), second = frame.Tokens.C("accent.base");
        var edge = new Control { ClipContents = true, ZIndex = 100, Theme = Of(first) }; var row = new VBoxContainer { Size = new Vector2(300, 90) };
        var field = new LineEdit { Text = Long }; Label label = ChromeWidgets.Text(Long, ""); var button = new Button { Text = Long, Alignment = HorizontalAlignment.Left };
        row.AddChild(field); row.AddChild(label); row.AddChild(button); edge.AddChild(row); frame.AddChild(edge); edge.Position = new Vector2(300, 100);
        foreach (int wide in new[] { 120, 700, 90, 700 })
        {
            edge.Size = new Vector2(wide, 90); row.Size = new Vector2(600, 90); await frames(4);
            foreach (Control control in new Control[] { field, label, button }) if ((Drawn(control) == Long) != (wide == 700)) wrong($"{control.GetClass()} at an edge of {wide} px", $"drawn \"{Drawn(control)}\"");
            if (field.GetThemeColor("font_color") != (wide == 700 ? first : first with { A = 0 })) wrong($"a field at an edge of {wide} px", $"its ink is {field.GetThemeColor("font_color")}");
        }
        // The pointer stays where it is while the text changes, or its room.
        foreach (Control control in new Control[] { field, label, button })
        {
            void Now(string text) { if (control is Label words) words.Text = text; else if (control is Button press) press.Text = text; else ((LineEdit)control).Text = text; }
            void Says(string when, string has, string not) { string tip = control.GetTooltip(); if (has.Length > 0 && !tip.Contains(has, StringComparison.Ordinal) || not.Length > 0 && tip.Contains(not, StringComparison.Ordinal)) wrong($"{control.GetClass()} under the pointer, {when}", $"its tooltip is \"{tip}\""); }
            const string Other = "Cap 151 of 600 turns with it, and more words"; control.TooltipText = "Its own."; edge.Size = new Vector2(700, 90); await frames(4);
            control.EmitSignal(Control.SignalName.MouseEntered); Says("whole", "Its own.", Long);
            edge.Size = new Vector2(120, 90); await frames(4); Says("cut there", Long, ""); Says("cut there", "Its own.", "");
            Now(Other); await frames(4); Says("with another text", Other, Long); Says("with another text", "Its own.", "");
            Now("in"); await frames(4); Says("with a short text", "Its own.", Other);
            Now(Long); await frames(4); Says("cut again", Long, Other); control.EmitSignal(Control.SignalName.MouseExited); if (control.TooltipText != "Its own.") wrong($"{control.GetClass()} without the pointer", $"its tooltip is \"{control.TooltipText}\"");
        }
        edge.Size = new Vector2(120, 90); await frames(4); edge.Theme = Of(second); await frames(3);
        if (field.GetMeta("number_keeperfont_color", first).AsColor() != second || field.GetThemeColor("font_color").A != 0) wrong("a cut field in another theme", $"its ink is {field.GetMeta("number_keeperfont_color", first)}, the engine's {field.GetThemeColor("font_color")}");
        edge.Size = new Vector2(700, 90); await frames(4); if (field.GetThemeColor("font_color") != second) wrong("a field that is whole again in another theme", $"its ink is {field.GetThemeColor("font_color")}");
        edge.Free();
    }

    private static string Text(Control control) => control switch { Label label => label.Text, Button button => button.Text, LineEdit field => field.Text.Length > 0 ? field.Text : field.PlaceholderText, _ => "" };
    private static string Drawn(Control control) => control is LineEdit field ? field.Text.Length > 0 ? NumberKeeper.Line(field) ?? field.Text : field.Atr(field.PlaceholderText) : control.Atr(Text(control));

    // What the engine would show as the tooltip there, once the pointer is on it.
    private static string Tip(Control control)
    {
        while (control.MouseFilter == Control.MouseFilterEnum.Ignore && control.GetParentControl() is { } around) control = around;
        control.EmitSignal(Control.SignalName.MouseEntered);
        try { return Found(control); } finally { control.EmitSignal(Control.SignalName.MouseExited); }
    }

    private static string Found(Control control)
    {
        for (Control? at = control; at != null; at = at.GetParentControl())
        {
            if (at.GetTooltip() is { Length: > 0 } words) return words;
            if (at.TopLevel || at.MouseFilter == Control.MouseFilterEnum.Stop) break;
        }
        return "";
    }

    private static IEnumerable<string> Faults(Control control)
    {
        string whole = Text(control), drawn = Drawn(control);
        if (control.GetGlobalRect() is not { Size: { X: > 1, Y: > 1 } } box) yield break;
        (float left, float right, float top, float bottom) = (float.NegativeInfinity, float.PositiveInfinity, float.NegativeInfinity, float.PositiveInfinity);
        for (Node? at = control; at is Control part; at = at.GetParent())
        {
            if (!(part.ClipContents || part is ScrollContainer || ReferenceEquals(part, control) && (NumberKeeper.Clips(control) || control is LineEdit))) continue;
            Rect2 clip = part.GetGlobalRect(); (left, right, top, bottom) = (Math.Max(left, clip.Position.X), Math.Min(right, clip.End.X), Math.Max(top, clip.Position.Y), Math.Min(bottom, clip.End.Y));
        }
        Rect2 window = control.GetViewport().GetVisibleRect(); (left, right) = (Math.Max(left, window.Position.X), Math.Min(right, window.End.X));
        if (right - left <= Hair || bottom <= top || box.Position.X >= right - Hair || box.End.X <= left + Hair) yield break;
        Func<int, Rect2> place = Places(control, drawn);
        bool some = false, less = false; string? cutAt = null;
        foreach (Match word in Words.Matches(drawn))
        {
            float shown = 0, hidden = 0, line = float.NaN; bool broken = false;
            for (int i = word.Index; i < word.Index + word.Length; i++)
            {
                Rect2 at = place(i); float x = box.Position.X + at.Position.X, y = box.Position.Y + at.GetCenter().Y;
                if (at.Size.X <= 0) { hidden += 9; continue; }
                if (y < top || y > bottom) continue;
                broken |= Math.Abs(line - y) > 3; line = y;
                float open = Math.Clamp(Math.Min(right, x + at.Size.X) - Math.Max(left, x), 0, at.Size.X);
                shown += open; hidden += at.Size.X - open;
            }
            some |= shown > Hair; less |= hidden > Hair && shown <= Hair && box.Position.X + place(word.Index).Position.X > left;
            // A name that is wider than its line goes on in the next one.
            if (broken && shown + hidden <= box.Size.X) yield return $"\"{word.Value}\" stands on two lines";
            if (shown > Hair && hidden > Hair) cutAt ??= $"{word.Value} ({hidden:0.0} px of {hidden + shown:0.0}; {left:0} {right:0} of {box}; keeper {NumberKeeper.Window(control)}, first {Places(control, whole)(whole.IndexOf(word.Value, StringComparison.Ordinal) is var k and > 0 ? k : 0)}, now {place(word.Index)})";
        }
        if (cutAt != null) yield return $"\"{cutAt}\" is cut";
        if (!some) yield break;
        bool shorter = Bare(drawn) != Bare(whole);
        if (less && !drawn.Contains('…') && cutAt == null) yield return "words are out of sight without a sign";
        // What one scrolled away to the left has no sign.
        if (shorter && !drawn.Contains('…') && !Flat(whole).EndsWith(Flat(drawn), StringComparison.Ordinal)) yield return "a part is left out without a sign";
        // The first word of a line keeps its letters.
        foreach (Match end in Words.Matches(drawn).Where(word => word.Index + word.Length < drawn.Length && drawn[word.Index + word.Length] == '…')) if (!Words.Matches(whole).Any(word => word.Value == end.Value) && Words.Matches(drawn.Split('\n').First(line => line.Contains(end.Value + "…", StringComparison.Ordinal))).Count > 1) yield return $"\"{end.Value}…\" ends within a word";
        foreach (string what in Numbers(whole, drawn)) yield return what;
        if ((shorter || less) && !Flat(Tip(control)).Contains(Flat(whole), StringComparison.Ordinal)) yield return "its tooltip has not the whole";
    }

    // A number is read up to the next blank, with its sign and its unit: before "…" and at the left end none stands in part.
    private static IEnumerable<string> Numbers(string whole, string drawn)
    {
        int from = 0; string all = Flat(whole);
        foreach (string row in drawn.Split('\n'))
        {
            string line = Flat(row), kept = line.Split('…')[0].TrimEnd(); int at = kept.Length == 0 ? -1 : all.IndexOf(kept, from, StringComparison.Ordinal);
            if (at < 0) continue;
            from = at + kept.Length; string last = Regex.Match(kept, @"\S+$").Value, first = Regex.Match(kept, @"^\S+").Value, rest = all[from..];
            if (line.Contains('…') && last.Any(char.IsDigit) && Regex.IsMatch(rest, @"^([\w%°+×⁰-⁹]|[.,:/^×–−-]{1,2}\d)")) yield return $"\"{last}…\" is a part of a number";
            if (row.StartsWith('\u00a0') && at > 0 && first.Any(char.IsDigit) && Regex.IsMatch(all[..at], @"([\d+−-]|\d[.,:/^×–−-]{1,2})$")) yield return $"\"{first}\" is the end of a number";
        }
    }

    // As FullText reads them: "_" stands between two words of a command's name, and the name may end there.
    private static readonly Regex Words = new(@"[\w'’-[_]]+");
    private static string Flat(string text) => Regex.Replace(text, @"[\s\u00a0]+", " ").Trim();
    private static string Bare(string text) => Regex.Replace(text, @"[\s\u00a0]+", "");

    // The lines of a text as they stand, each with the place of its first letter: broken where the text says so, and with a room in pixels at its words too.
    private static (int Begin, string Own)[] Rows(string text, float? room, Font font, int size)
    {
        if (room is not { } wide) { int at = 0; return text.Split('\n').Select(own => { int begin = at; at += own.Length + 1; return (begin, own); }).ToArray(); }
        using var rows = new TextParagraph { Width = wide, BreakFlags = TextServer.LineBreakFlag.Mandatory | TextServer.LineBreakFlag.WordBound };
        rows.AddString(text, font, size);
        var found = Enumerable.Range(0, rows.GetLineCount()).Select(rows.GetLineRange).Select(row => (row.X, text[row.X..Math.Min(row.Y, text.Length)].TrimEnd('\n'))).ToArray();
        return found.Length == 0 ? new[] { (0, text) } : found;
    }

    // Where each letter of what is drawn stands, in the control's own pixels.
    private static Func<int, Rect2> Places(Control control, string text)
    {
        if (control is Label label) return label.GetCharacterBounds;
        Font font = control.GetThemeFont("font"); int size = control.GetThemeFontSize("font_size"); StyleBox style = control.GetThemeStylebox("normal");
        float Wide(string part) => font.GetStringSize(part, HorizontalAlignment.Left, -1, size).X;
        float from = style.GetMargin(Side.Left), room = control.Size.X - style.GetMinimumSize().X, high = font.GetHeight(size); HorizontalAlignment side = HorizontalAlignment.Left;
        (int Begin, string Own)[] lines = Rows(text, control is Button { AutowrapMode: not TextServer.AutowrapMode.Off } ? room : null, font, size); float above = (control.Size.Y - high * lines.Length) / 2;
        if (control is Button button)
        {
            side = button.Alignment;
            if (button.AutowrapMode == TextServer.AutowrapMode.Off) { room = button.Size.X - button.GetMinimumSize().X; if (!NumberKeeper.Clips(button)) room += lines.Max(line => Wide(line.Own)); }
            if (button.Icon is { } icon) from += (button.GetThemeConstant("icon_max_width") is > 0 and var most ? Math.Min(most, icon.GetWidth()) : icon.GetWidth()) + button.GetThemeConstant("h_separation");
        }
        return i =>
        {
            int line = Array.FindLastIndex(lines, row => row.Begin <= i); (int begin, string own) = lines[line];
            float at = Wide(own[..(i - begin)]), to = Wide(own[..Math.Min(own.Length, i - begin + 1)]), spare = Math.Max(0, room - Wide(own)) * side switch { HorizontalAlignment.Center => .5f, HorizontalAlignment.Right => 1, _ => 0 };
            return to > room + Hair && NumberKeeper.Clips(control) ? new Rect2() : new Rect2(from + spare + at, above + line * high, to - at, high);
        };
    }
}
