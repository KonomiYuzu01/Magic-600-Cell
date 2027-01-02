using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// S6.12: the sheet of all signs in all styles, at 12, 16, 20, 24 and 32 pixels, at rest, chosen and off, on the program's own buttons. What the
// drawings say is in tests/K2StyleS6Tests.cs; here they are seen, and each button is asked whether it has its sign and its room. The pictures go into
// the folder of the run and never into the repository. Without a card (--headless) the same pages are built and drawn, and nothing is photographed.
internal static class K2SignsUi
{
    public const string Mode = "k2-signs";
    private static readonly int[] Sizes = { 12, 16, 20, 24, 32 };
    private static readonly PartStates[] States = { PartStates.Rest, PartStates.Chosen, PartStates.Disabled };
    private const int Wide = 1600, High = 900, Column = 530, Row = 38;

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); Directory.CreateDirectory(folder); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null, stays = (System.Environment.GetEnvironmentVariable("M600_BENCH") ?? "").Contains("show=1", StringComparison.Ordinal);
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        Safe.Reset(); ChromeFonts.SetRoots(LabFrame.PackageFolders(root)); IconSet icons = IconSet.Load(Path.Combine(design, "icons.json")); ChromeIcons.Use(icons, design); DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json"));
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray();
        // A family that has its signs already and no file of its look yet stands with the look of plain.
        string[] all = Directory.GetDirectories(Path.Combine(design, "styles")).Where(one => File.Exists(Path.Combine(one, "icons.json")) || File.Exists(Path.Combine(one, "style.json"))).Select(one => Path.GetFileName(one)!).OrderBy(id => id != PlainStyle.Id).ThenBy(id => id, StringComparer.Ordinal).ToArray();
        string? open(string path) => Path.Combine(design, "styles", path) is var at && File.Exists(at) ? File.ReadAllText(at) : path.EndsWith("/style.json", StringComparison.Ordinal) && all.Contains(path.Split('/')[0]) ? $"{{\"format\": \"magic600-style\", \"version\": 1, \"id\": \"{path.Split('/')[0]}\", \"family\": [\"graphite\", \"paper\"], \"scheme\": [\"dark\", \"light\"]}}" : null;
        var styles = new StyleResolver(design, system, themes) { Open = open }; PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); host.GetWindow().Size = new Vector2I(Wide, High); await Frames(5);

        int seen = 0, pages = 0;
        foreach (string style in all) foreach (ThemeFamily theme in themes)
        {
            Check(styles.Why(style) == null, $"the style {style} cannot be used: {styles.Why(style)}"); StyleLook look = styles.Look(style, new TokenSet(system, theme, system.Densities[0], 1, null, null, false)); if (look.Tokens.Theme.Id != theme.Id) continue;
            PartStyles.Put(look); TokenSet t = look.Tokens; string[] meanings = icons.Icons.Keys.ToArray(); int down = (High - 44) / Row, most = Wide / Column * down;
            for (int from = 0; from < meanings.Length; from += most)
            {
                var page = new ColorRect { Color = t.C("surface.window"), Size = new Vector2(Wide, High), Theme = ChromeTheme.Build(t) }; host.AddChild(page); var buttons = new List<(Button Button, string Meaning, int Size, PartStates State)>();
                Label head = ChromeWidgets.Text($"{style} in {theme.Id}: at rest, chosen and off"); head.Position = new Vector2(8, 4); page.AddChild(head); var lamps = new HBoxContainer { Position = new Vector2(700, 4) }; page.AddChild(lamps);
                foreach (SignLamp lamp in Enum.GetValues<SignLamp>()) { lamps.AddChild(new LampSign(lamp, 10, () => t.C("text.primary"))); lamps.AddChild(ChromeWidgets.Text(SignLamps.Word(lamp), "MicroLabel")); }
                for (int i = 0; i < most && from + i < meanings.Length; i++)
                {
                    string meaning = meanings[from + i]; var line = new HBoxContainer { Position = new Vector2(8 + i / down * Column, 36 + i % down * Row) }; line.AddThemeConstantOverride("separation", 1); page.AddChild(line);
                    foreach (PartStates state in States) foreach (int size in Sizes)
                    {
                        Button button = ChromeWidgets.Tool("", meaning, true); ChromeIcons.Apply(button, meaning, size); button.SetPressedNoSignal(state == PartStates.Chosen); button.Disabled = state == PartStates.Disabled; button.SizeFlagsVertical = Control.SizeFlags.ShrinkCenter; line.AddChild(button); buttons.Add((button, meaning, size, state));
                    }
                    line.AddChild(ChromeWidgets.Text(meaning, "MicroLabel"));
                }
                if (fault == "k2-signs-empty") buttons[3].Button.Icon = null;
                await Frames(3);
                foreach (var (button, meaning, size, state) in buttons)
                {
                    Check(button.Icon is SignIcon sign && sign.Meaning == meaning && sign.Own == size && button.Text.Length == 0 || button.Icon == null && button.Text.Length > 0, $"{meaning} of {style} at {size} pixels, {state}: neither its sign nor its label");
                    Check(button.Size.X >= size && button.Size.Y >= size && button.AccessibilityName.Length + button.Text.Length > 0, $"{meaning} of {style} at {size} pixels has {button.Size} and the name \"{button.AccessibilityName}\""); seen++;
                }
                if (card)
                {
                    await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = tree.Root.GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); image.SavePng(Path.Combine(folder, $"{style}-{theme.Id}-{from / most + 1}.png"));
                    foreach (var (button, meaning, size, state) in buttons)
                    {
                        // The middle of the button against its own ground: a sign covers more points than a side of it has.
                        Rect2I at = new((Vector2I)(button.GetGlobalRect().GetCenter() - new Vector2(size, size) / 2).Floor(), new Vector2I(size, size)); if (at.End.X > Wide || at.End.Y > High) continue; float ground = image.GetPixel(at.Position.X - 1, at.Position.Y - 1).Luminance; int inked = 0;
                        for (int y = 0; y < size; y++) for (int x = 0; x < size; x++) if (Math.Abs(image.GetPixel(at.Position.X + x, at.Position.Y + y).Luminance - ground) > .04) inked++;
                        Check(inked >= size * .8, $"{meaning} of {style} in {theme.Id} at {size} pixels, {state}, shows {inked} points");
                    }
                }
                if (stays) { head.Text += "; a key shows the next page"; bool next = false; void Next(InputEvent e) { if (e is InputEventKey { Pressed: true } or InputEventMouseButton { Pressed: true }) next = true; } tree.Root.WindowInput += Next; while (!next) await Frames(1); tree.Root.WindowInput -= Next; }
                host.RemoveChild(page); page.Free(); pages++;
            }
        }
        // A meaning that nobody has drawn: its label, or the name itself, and never an empty square.
        Button bare = ChromeWidgets.Tool("", ""); ChromeIcons.Apply(bare, "no.such.sign", 16); Check(bare.Icon == null && bare.Text == "no.such.sign", $"a meaning without a drawing shows \"{bare.Text}\""); ChromeIcons.Apply(bare, "lock", 16); Check(bare.Icon is SignIcon && bare.Text == "", "a sign does not come back"); ChromeIcons.Bare(bare); Check(bare.Icon == null && !bare.HasMeta("icon"), "a sign does not go"); bare.Free();
        Label word = ChromeWidgets.Text(""); host.AddChild(word); ChromeIcons.Apply(word, "severity.error", 14); await Frames(2); Check(word.Size == new Vector2(14, 14) && word.AccessibilityName.Length > 0, $"a label with a sign of 14 pixels has {word.Size}"); word.Free();
        // What works has its lamp going round, and nobody is asked any more when it is at rest.
        Button works = ChromeWidgets.Tool("", ""); int drawn = 0; works.Draw += () => drawn++; host.AddChild(works); ChromeIcons.Apply(works, "script.run", 20); ControlStates.Tell(works, PartStates.Busy); await host.ToSignal(tree.CreateTimer(1.2), SceneTreeTimer.SignalName.Timeout); int moved = drawn;
        ControlStates.Tell(works, PartStates.Rest); await host.ToSignal(tree.CreateTimer(.4), SceneTreeTimer.SignalName.Timeout); int rests = drawn; await host.ToSignal(tree.CreateTimer(.8), SceneTreeTimer.SignalName.Timeout); Check(moved is >= 4 and <= 10 && drawn == rests, $"a button at work was drawn {moved} times in 1.2 s, and {drawn - rests} times at rest"); works.Free();
        Check(Safe.Failures == 0, $"{Safe.Failures} faults were reported while the signs were drawn");
        GD.Print($"PASS: {Mode}: {seen} buttons on {pages} pages in {all.Length} styles" + (card ? ", with pictures" : ", without a card"));
    }
}
