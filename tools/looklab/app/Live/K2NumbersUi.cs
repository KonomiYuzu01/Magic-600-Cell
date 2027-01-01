using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// F33: a part of a number's digits reads as another number. The mode k2-numbers shows every panel, pane and layout of the lab's frame in
// two window sizes and at each end of what scrolls sideways, and measures every number that a label or a button draws there, against its
// own edges and those of all that clips it; for a field, by the ink that the engine last drew it with. It has a measure of its own, so that it can also fail for a control nobody thought of. With an injected fault the keeper is
// away, and the check must fail.
internal static class K2NumbersUi
{
    public const string Mode = "k2-numbers";
    private static readonly Vector2I[] Sizes = { new(1280, 720), new(1000, 640) };
    // What an edge may take of a digit before it counts as hidden, and what may still show of one that is.
    private const float Hair = 1.5f;
    // How clear the ink was in which the engine drew each field: the last time, and the clearest since the check last asked.
    private static readonly Dictionary<ulong, (float Last, float Least)> Inks = new();

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode);
        if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree();
        // Before the keeper: a field then says here what the engine has just drawn, and not what the keeper makes of it.
        tree.NodeAdded += node =>
        {
            if (node is not LineEdit field || !Inks.TryAdd(field.GetInstanceId(), (1, 1))) return;
            field.Draw += () => { float ink = field.GetThemeColor(field.Editable ? "font_color" : "font_uneditable_color").A; Inks[field.GetInstanceId()] = (ink, Math.Min(ink, Inks[field.GetInstanceId()].Least)); };
        };
        var session = new LiveSession(root, folder); host.AddChild(session);
        ChromeFrame frame = session.Frame;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        var broken = new SortedDictionary<string, string>(StringComparer.Ordinal); int seen = 0;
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
                    foreach ((string number, bool whole) in Numbers(control))
                    {
                        seen++;
                        if (!whole) broken.TryAdd(control.GetClass() + " " + Regex.Replace(frame.GetPathTo(control).ToString(), @"@(\w+)@\d+", "$1"), $"{place}{(end == 1 ? ", scrolled" : "")}: \"{number}\" of \"{Text(control)}\", drawn \"{control.Atr(Text(control))}\"");
                    }
                foreach (ScrollContainer scroll in wide) if (GodotObject.IsInstanceValid(scroll)) scroll.ScrollHorizontal = 0;
            }
        }
        tree.Root.Size = Sizes[0]; await Frames(3);
        if (fault.Length == 0) { await K2SightUi.Run(frame); await K2TipUi.Run(frame, fault); await K2HistoryUi.Run(frame, root); await K2DockUi.Run(frame); await K2FrameUi.Run(frame); await K2WordsUi.Run(frame); await K2EdgeUi.Run(frame); await K2SmallUi.Run(frame, root); await Kept(frame, Frames); }
        else foreach (Node keeper in frame.GetChildren(true).OfType<NumberKeeper>()) keeper.Free();
        foreach (Vector2I size in Sizes)
        {
            tree.Root.Size = size; await Frames(3);
            foreach (string workspace in frame.Workspaces.Order)
            {
                frame.SelectWorkspace(workspace); await Look($"{size.X} px, {workspace}");
                if (workspace != frame.Workspaces.Order[0]) continue;
                foreach (DockSide side in Enum.GetValues<DockSide>())
                    foreach (string panel in frame.Model.Docks[side].Panels.ToArray())
                    {
                        frame.Model.RevealDock(side, panel, frame.Folds(side)); await Look($"{size.X} px, {workspace}, {panel}");
                    }
                foreach (string pane in frame.PaneIds)
                {
                    if (!frame.Model.IsOpen(pane)) frame.Model.Drop(pane, FrameModel.Pair, DropZone.Right);
                    await Look($"{size.X} px, {workspace}, {pane}"); frame.Model.Close(pane);
                }
            }
        }
        // As the solver had it: Global pulled narrow, with the counts of the grip beside its name.
        tree.Root.Size = Sizes[0]; frame.SelectWorkspace(frame.Workspaces.Order[0]); await Frames(3);
        for (double share = .5; share > .2; share -= .03)
        {
            frame.Model.SetPairArrangement("side", share); await Frames(2);
            var counts = new HBoxContainer(); foreach (string words in new[] { "off grip 2398", "on grip 1", "Left out 172,440" }) counts.AddChild(ChromeWidgets.Text(words, "MicroLabel"));
            frame.Global.Tools.AddChild(counts); await Look($"Global {frame.Global.Size.X} px wide");
        }
        foreach ((string where, string what) in broken) GD.Print($"LOOKLAB_K2_NUMBER_CUT {where} | {what}");
        if (broken.Count > 0) throw new Exception((fault.Length > 0 ? fault : Mode) + $": {broken.Count} controls show a part of a number's digits; the first: {broken.First().Key} at {broken.First().Value}");
        GD.Print($"LOOKLAB_K2_FACES packaged={(ChromeFonts.Installed(frame.Tokens.System.Type["ui"]) ? 1 : 0)}");
        GD.Print($"LOOKLAB_K2_NUMBERS_PASS sizes={Sizes.Length} numbers={seen}");
    }

    // What a field, a choice's list and a held width show in the first frame after each change.
    private static async Task Kept(ChromeFrame frame, Func<int, Task> frames)
    {
        var wrong = new List<string>();
        void Check(bool good, string what) { if (!good) wrong.Add(what); }
        const string Long = "word 1510, 1511";
        foreach (bool editable in new[] { true, false })
        {
            var field = new LineEdit { Text = Long, Editable = editable, Position = new Vector2(400, 300), Size = new Vector2(70, 30), ZIndex = 100 }; frame.AddChild(field); field.Size = new Vector2(70, 30);
            string kind = editable ? "a field" : "a field that is only read"; ulong id = field.GetInstanceId();
            void Short(string when) => Check(Inks[id].Last == 0 && NumberKeeper.Line(field) is { } line && line != field.Text && Numbers(field).All(number => number.Whole), $"{kind} {when}: the engine's ink {Inks[id].Last}, shown \"{NumberKeeper.Line(field)}\"");
            void Own(string when) => Check(Inks[id].Last == 1 && NumberKeeper.Line(field) == null, $"{kind} {when}: the engine's ink {Inks[id].Last}, shown \"{NumberKeeper.Line(field)}\"");
            await frames(1); Short("at first");
            Inks[id] = (0, 1); field.GrabFocus(); Check(field.GetThemeColor(editable ? "font_color" : "font_uneditable_color").A == 1, kind + " with the focus has no ink yet");
            await frames(1); Own("with the focus");
            if (editable)
            {
                foreach (bool down in new[] { true, false }) frame.GetViewport().PushInput(new InputEventKey { Keycode = Key.Key7, PhysicalKeycode = Key.Key7, Unicode = '7', Pressed = down });
                await frames(1); Own("that one types in"); Check(field.Text.Length == Long.Length + 1, "the field took no key: " + field.Text);
            }
            Check(Inks[id].Least == 1, kind + " with the focus lost its ink while it was drawn");
            field.ReleaseFocus(); await frames(1); Short("that the focus left");
            field.Text = "15"; await frames(1); Own("whose new text fits");
            field.Text = Long; await frames(1); Short("whose new text is too long");
            field.Size = new Vector2(300, 30); await frames(1); Own("that grew");
            field.Free();
        }
        var choice = new OptionButton { ClipText = true, FitToLongestItem = false, Position = new Vector2(400, 300), ZIndex = 100 }; choice.AddItem("1510 pieces in the case"); frame.AddChild(choice); choice.Size = new Vector2(50, 30);
        await frames(3); string item = choice.GetItemText(0); Check(choice.Atr(item) != item, "a choice too narrow for its number says all of it"); Check(choice.GetPopup().Atr(item) == item, "the list of a choice says " + choice.GetPopup().Atr(item));
        choice.Free();
        var edge = new Control { ClipContents = true, Position = new Vector2(400, 300), Size = new Vector2(15, 30), ZIndex = 100 }; var row = new HBoxContainer(); Label label = ChromeWidgets.Text("1510 pieces in the case", ""); row.AddChild(label); edge.AddChild(row); frame.AddChild(edge);
        await frames(3); Check(label.Atr(label.Text) != label.Text && label.CustomMinimumSize.X > 50, "a label that an edge cuts says " + label.Atr(label.Text));
        label.Text = "in"; await frames(3); Check(label.CustomMinimumSize.X == 0, $"a label with a short text is still {label.CustomMinimumSize.X} px wide");
        edge.Free();
        // Wholly beyond the edge when it is drawn, and wholly within it after one step: no edge ever goes through these.
        var yard = new ScrollContainer { Position = new Vector2(400, 300), Size = new Vector2(120, 60), ZIndex = 100 }; var walk = new HBoxContainer(); walk.AddThemeConstantOverride("separation", 0); yard.AddChild(walk);
        var late = new LineEdit { Text = "15", CustomMinimumSize = new Vector2(50, 0) }; var lines = new Label { Text = "of 15", AutowrapMode = TextServer.AutowrapMode.WordSmart, CustomMinimumSize = new Vector2(50, 0) };
        foreach (Control part in new Control[] { new() { CustomMinimumSize = new Vector2(130, 0) }, late, lines, new() { CustomMinimumSize = new Vector2(200, 0) } }) walk.AddChild(part);
        frame.AddChild(yard); yard.Size = new Vector2(120, 60); await frames(3); Check(NumberKeeper.Window(late).Right < 0, "the field is not beyond the edge");
        yard.ScrollHorizontal = 125; await frames(3); Check(NumberKeeper.Window(late) is { Left: < 0, Right: > 50 } && NumberKeeper.Window(lines) is { Left: < 0, Right: >= 50 }, $"one step does not bring both into view: {NumberKeeper.Window(late)}, {NumberKeeper.Window(lines)}");
        Check(Inks[late.GetInstanceId()].Last == 1 && NumberKeeper.Line(late) == null, $"a field that one step brings into view: the engine's ink {Inks[late.GetInstanceId()].Last}");
        Check(lines.Atr(lines.Text) == lines.Text, "a label that one step brings into view says " + lines.Atr(lines.Text));
        yard.Free();
        foreach (string what in wrong) GD.Print("LOOKLAB_K2_NUMBER_KEPT " + what);
        if (wrong.Count > 0) throw new Exception($"{Mode}: {wrong.Count} are not kept right; the first: {wrong[0]}");
    }

    private static string Text(Control control) => control switch { Label label => label.Text, Button button => button.Text, LineEdit field => field.Text, _ => "" };

    // Each number that the control draws, and whether all of it or nothing of it shows.
    private static IEnumerable<(string Number, bool Whole)> Numbers(Control control)
    {
        bool clear = control is LineEdit && Inks[control.GetInstanceId()].Last == 0;
        string text = control is LineEdit edit ? clear ? NumberKeeper.Line(edit) ?? "" : edit.Text : control.Atr(Text(control));
        if (clear && text.Length == 0 && control.IsVisibleInTree()) yield return (Text(control), false);
        if (!text.Any(char.IsAsciiDigit) || !control.IsVisibleInTree() || control.GetGlobalRect() is not { Size: { X: > 1, Y: > 1 } } box) yield break;
        (float left, float right, float top, float bottom) = (float.NegativeInfinity, float.PositiveInfinity, float.NegativeInfinity, float.PositiveInfinity);
        for (Node? at = control; at is Control part; at = at.GetParent())
        {
            if (!(part.ClipContents || part is ScrollContainer || ReferenceEquals(part, control) && Clips(control))) continue;
            Rect2 clip = part.GetGlobalRect(); (left, right, top, bottom) = (Math.Max(left, clip.Position.X), Math.Min(right, clip.End.X), Math.Max(top, clip.Position.Y), Math.Min(bottom, clip.End.Y));
        }
        Rect2 window = control.GetViewport().GetVisibleRect(); (left, right) = (Math.Max(left, window.Position.X), Math.Min(right, window.End.X));
        if (right <= left || bottom <= top) yield break;
        Func<int, Rect2> place; int drawn = text.Length;
        if (control is Label label) place = label.GetCharacterBounds;
        else if (control is LineEdit field)
        {
            Font font = field.GetThemeFont("font"); StyleBox style = field.GetThemeStylebox("normal");
            float Wide(int count) => font.GetStringSize(text[..count], HorizontalAlignment.Left, -1, field.GetThemeFontSize("font_size")).X;
            place = i => Wide(i + 1) > field.Size.X - style.GetMinimumSize().X + Hair ? new Rect2() : new Rect2(style.GetMargin(Side.Left) + Wide(i), 0, Wide(i + 1) - Wide(i), field.Size.Y);
        }
        else
        {
            var button = (Button)control; Font font = button.GetThemeFont("font"); int size = button.GetThemeFontSize("font_size");
            float Wide(int count) => font.GetStringSize(text[..count], HorizontalAlignment.Left, -1, size).X;
            StyleBox style = button.GetThemeStylebox("normal"); float room = button.Size.X - button.GetMinimumSize().X, from = style.GetMargin(Side.Left);
            if (!Clips(button)) room += Wide(text.Length);
            // The engine itself ends a clipped text where the room ends.
            while (Clips(button) && drawn > 0 && Wide(drawn) > room + Hair) drawn--;
            from += Math.Max(0, room - Wide(drawn)) * button.Alignment switch { HorizontalAlignment.Center => .5f, HorizontalAlignment.Right => 1, _ => 0 };
            place = i => i >= drawn ? new Rect2() : new Rect2(from + Wide(i), 0, Wide(i + 1) - Wide(i), button.Size.Y);
        }
        foreach (Match number in Regex.Matches(text, @"\d+(?:[.,:]\d+)*"))
        {
            float shown = 0, hidden = 0;
            for (int i = number.Index; i < number.Index + number.Length; i++)
            {
                Rect2 at = place(i); float x = box.Position.X + at.Position.X, y = box.Position.Y + at.GetCenter().Y;
                if (at.Size.X <= 0) { hidden += 9; continue; }
                if (y < top || y > bottom) continue;
                float open = Math.Clamp(Math.Min(right, x + at.Size.X) - Math.Max(left, x), 0, at.Size.X);
                shown += open; hidden += at.Size.X - open;
            }
            yield return (number.Value, shown <= Hair || hidden <= Hair);
        }
    }

    private static bool Clips(Control control) => control switch
    {
        Label label => label.ClipText || label.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming,
        Button button => button.ClipText || button.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming,
        _ => false,
    };
}
