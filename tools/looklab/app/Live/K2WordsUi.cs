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
        var cut = new SortedDictionary<string, string>(StringComparer.Ordinal); int seen = 0;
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
        tree.Root.Size = Least; await Frames(3);
        foreach (string workspace in frame.Workspaces.Order)
        {
            frame.SelectWorkspace(workspace); await Look(workspace);
            if (workspace != frame.Workspaces.Order[0]) continue;
            foreach (DockSide side in Enum.GetValues<DockSide>())
                foreach (string panel in frame.Model.Docks[side].Panels.ToArray()) { frame.Model.RevealDock(side, panel, frame.Folds(side)); await Look(panel); }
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
        if (cut.Count > 0) throw new Exception($"{K2NumbersUi.Mode}: {cut.Count} texts are cut; the first: {cut.First().Key}: {cut.First().Value}");
        GD.Print($"LOOKLAB_K2_WORDS_PASS texts={seen} caps={caps}");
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
            if (broken) yield return $"\"{word.Value}\" stands on two lines";
            if (shown > Hair && hidden > Hair) cutAt ??= $"{word.Value} ({hidden:0.0} px of {hidden + shown:0.0}; {left:0} {right:0} of {box}; keeper {NumberKeeper.Window(control)}, first {Places(control, whole)(whole.IndexOf(word.Value, StringComparison.Ordinal) is var k and > 0 ? k : 0)}, now {place(word.Index)})";
        }
        if (cutAt != null) yield return $"\"{cutAt}\" is cut";
        if (!some) yield break;
        bool shorter = Flat(drawn) != Flat(whole);
        if (less && !drawn.Contains('…') && cutAt == null) yield return "words are out of sight without a sign";
        // What one scrolled away to the left has no sign.
        if (shorter && !drawn.Contains('…') && !Flat(whole).EndsWith(Flat(drawn), StringComparison.Ordinal)) yield return "a part is left out without a sign";
        // The first word of a line keeps its letters.
        foreach (Match end in Regex.Matches(drawn, @"[\w'’]+(?=…)")) if (!Words.Matches(whole).Any(word => word.Value == end.Value) && Words.Matches(drawn.Split('\n').First(line => line.Contains(end.Value + "…", StringComparison.Ordinal))).Count > 1) yield return $"\"{end.Value}…\" ends within a word";
        if ((shorter || less) && !Flat(Tip(control)).Contains(Flat(whole), StringComparison.Ordinal)) yield return "its tooltip has not the whole";
    }

    private static readonly Regex Words = new(@"[\w'’]+");
    private static string Flat(string text) => Regex.Replace(text, @"[\s\u00a0]+", " ").Trim();

    // Where each letter of what is drawn stands, in the control's own pixels.
    private static Func<int, Rect2> Places(Control control, string text)
    {
        if (control is Label label) return label.GetCharacterBounds;
        Font font = control.GetThemeFont("font"); int size = control.GetThemeFontSize("font_size"); StyleBox style = control.GetThemeStylebox("normal");
        float Wide(string part) => font.GetStringSize(part, HorizontalAlignment.Left, -1, size).X;
        string[] lines = text.Split('\n');
        float from = style.GetMargin(Side.Left), room = control.Size.X - style.GetMinimumSize().X, high = font.GetHeight(size), above = (control.Size.Y - high * lines.Length) / 2; HorizontalAlignment side = HorizontalAlignment.Left;
        if (control is Button button)
        {
            side = button.Alignment; room = button.Size.X - button.GetMinimumSize().X; if (!NumberKeeper.Clips(button)) room += lines.Max(Wide);
            if (button.Icon is { } icon) from += (button.GetThemeConstant("icon_max_width") is > 0 and var most ? Math.Min(most, icon.GetWidth()) : icon.GetWidth()) + button.GetThemeConstant("h_separation");
        }
        return i =>
        {
            int line = text[..i].Count(sign => sign == '\n'), begin = line == 0 ? 0 : text.LastIndexOf('\n', i - 1) + 1; string own = lines[line];
            float at = Wide(own[..(i - begin)]), to = Wide(own[..Math.Min(own.Length, i - begin + 1)]), spare = Math.Max(0, room - Wide(own)) * side switch { HorizontalAlignment.Center => .5f, HorizontalAlignment.Right => 1, _ => 0 };
            return to > room + Hair && NumberKeeper.Clips(control) ? new Rect2() : new Rect2(from + spare + at, above + line * high, to - at, high);
        };
    }
}
