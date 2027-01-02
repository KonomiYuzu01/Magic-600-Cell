using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Row S4 in the engine: the shared controls take their boxes from the style that is on. What a style's file says of them is in tests/K2StyleS4Tests.cs;
// here they are seen: every control in every state with its picture and told apart in grey, Godot's own controls under the pointer and the keys, text
// size 1.5, a style put on and taken off again, a theme built anew many times, a material that does not compile, and the numbers. The style is this
// check's own and stands in no folder of the styles. Without a card (--headless) the same controls stand in flat ink, with the same marks.
internal static class K2ControlsUi
{
    public const string Mode = "k2-controls";
    private static readonly string[] Elements = { "el.button", "el.button.main", "el.button.sign", "el.chip", "el.switch", "el.choice", "el.slider", "el.field", "el.number", "el.text", "el.list", "el.row", "el.table", "el.form", "el.scroll", "el.progress", "el.empty", "el.line", "el.menu",
        "el.sheet", "el.question", "el.finder", "el.shortcuts", "el.tip", "el.notice", "el.radial" };

    // Small, and with each way in which a style can speak of a control: by numbers, by a mark, by its own pieces, and by nothing but its material.
    private static string Style(string id, string shader) => JsonSerializer.Serialize(new Dictionary<string, object>
    {
        ["format"] = "magic600-style", ["version"] = 1, ["id"] = id, ["family"] = new[] { "graphite", "paper" }, ["scheme"] = new[] { "dark", "light" },
        ["materials"] = new { slab = new { shader, tone = "ground.control", width = 2, rise = .6, grain = .3, corner = 3 } },
        ["forms"] = Elements.ToDictionary(element => element, element => element switch
        {
            "el.button" or "el.button.main" or "el.button.sign" => (object)new
            {
                kind = "nine", material = "slab", with = new { room = new[] { 9, 4, 9, 4 }, shade = new { rise = 2.5, strength = .45 }, tone = element == "el.button.main" ? "accent.fill" : "ground.control", words = element == "el.button.main" ? "accent.text" : "ink.primary" },
                states = new { hover = new { tone = "ground.raised", width = 3.5, shade = new { rise = 4 } }, chosen = new { mark = new { bottom = 3, bottom_ink = "accent.line" } }, disabled = new { words = "ink.off" } },
            },
            "el.slider" => new { kind = "nine", material = "slab", with = new { high = 6, grip = new { wide = 10, high = 20, tone = "ground.raised" } } }, "el.field" or "el.number" => new { kind = "nine", material = "slab", with = new { tone = "ground.field", rise = -.5, room = new[] { 7, 4, 7, 4 } } },
            // Its picture is that of no other control, for the check of a late one.
            "el.radial" => new { kind = "nine", material = "slab", with = new { corner = 9, width = 4 } }, _ => new { kind = "nine", material = "slab" },
        }),
    });

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null;
        foreach (string file in Directory.GetFiles(Path.Combine(design, "styles/materials"))) File.Copy(file, Path.Combine(folder, Path.GetFileName(file)));
        File.WriteAllText(Path.Combine(folder, "broken.gdshader"), File.ReadAllText(Path.Combine(folder, "edge.gdshader")) + "\nvoid wrong( {\n"); Baker.Folder = folder; Safe.Reset();
        ChromeFonts.SetRoots(LabFrame.PackageFolders(root)); ChromeIcons.Use(IconSet.Load(Path.Combine(design, "icons.json")), design); DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); MotionTable motions = MotionTable.Parse(File.ReadAllText(Path.Combine(design, "motion.json")), system);
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray(); BenchParts parts = BenchParts.Read(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/k2-style-parts.json")));
        var files = new Dictionary<string, string> { ["own/style.json"] = Style("own", "edge"), ["torn/style.json"] = Style("torn", "broken"), ["empty/style.json"] = Style("empty", "edge")[..200] };
        var styles = new StyleResolver(design, system, themes, motions) { Open = path => files.TryGetValue(path, out string? text) ? text : Path.Combine(design, "styles", path) is var at && File.Exists(at) ? File.ReadAllText(at) : null }; Controls.Into(styles);
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest(string what) { await Frames(3); for (int i = 0; Baker.Now.IsProcessing(); i++) { Check(i < 2000, what + ": the baker does not come to rest"); await Frames(1); } await Frames(3); }
        TokenSet Tokens(double text, ThemeFamily? family = null) => new(system, family ?? themes[0], system.Densities[0], text, null, null, false);
        StyleLook Wear(string id, double text = 1, ThemeFamily? family = null) { StyleLook look = styles.Look(id, Tokens(text, family)); PartStyles.Put(look); return look; }
        var clock = Stopwatch.StartNew(); double Ms() => clock.Elapsed.TotalMilliseconds; int checks = 0;
        if (card) { GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() })); DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); }
        host.GetWindow().Size = new Vector2I(1600, 900); await Frames(20);
        Viewport eye = tree.Root; async Task<Image> Seen() { await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); Image image = eye.GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); return image; }
        // How many points of two equal places differ in grey, so that no state is told by its colour alone.
        int Other(Image image, Rect2I a, Rect2I b, Image? second = null, double from = .05)
        {
            int count = 0; for (int y = 0; y < a.Size.Y; y++) for (int x = 0; x < a.Size.X; x++) if (Math.Abs(image.GetPixel(a.Position.X + x, a.Position.Y + y).Luminance - (second ?? image).GetPixel(b.Position.X + x, b.Position.Y + y).Luminance) > from) count++; return count;
        }

        // ---- every element in every state at its least size and at the one that it wants: each has its picture, and no two look alike in grey.
        PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); int looked = 0, least = int.MaxValue; string near = "";
        foreach (string style in new[] { "own", "torn" }.Concat(styles.Ids.Where(id => id != PlainStyle.Id))) foreach (ThemeFamily family in themes.Where(one => styles.Look("own", Tokens(1, one)).Tokens.Theme.Id == one.Id)) foreach (double text in new[] { 1, 1.5 })
        {
            Wear(style, text, family); var ground = new ColorRect { Color = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "ground.body")), Size = new Vector2(1600, 900) }; host.AddChild(ground); var all = new List<K2ControlsPart>(); float x = 12, y = 12, row = 0;
            async Task Look()
            {
                await Rest(style); Check(!card || style == "torn" || ControlForm.Stand, "a control has no picture"); if (!card) { Check(all.All(one => one.Drawn > 0), "a control is not drawn"); foreach (K2ControlsPart one in all) one.Free(); all.Clear(); return; }
                using Image image = await Seen(); image.SavePng(Path.Combine(folder, $"{style}-{family.Id}-{text}-{looked}.png"));
                foreach (var same in all.GroupBy(one => (one.Element, one.Size)))
                {
                    K2ControlsPart[] these = same.ToArray(); Rect2I at(K2ControlsPart one) => (Rect2I)one.GetRect().Grow(5);
                    for (int i = 0; i < these.Length; i++) for (int j = 0; j < i; j++)
                    {
                        int other = Other(image, at(these[i]), at(these[j])); if (fault == "k2-controls-state" && i == 1) other = 0; if (other < least) { least = other; near = $"{same.Key.Element} {these[j].States} and {these[i].States} at {text} in {style}"; }
                        Check(other >= 8, $"{same.Key.Element} at {text} in {style}, {family.Id}: {these[i].States} and {these[j].States} differ in {other} points of grey");
                    }
                }
                foreach (K2ControlsPart one in all) one.Free(); all.Clear();
            }
            foreach (string element in Elements)
            {
                BenchPart part = parts.Some(new[] { element }).Single(); if (PartStyles.Now.Form(element) is not IControlForm) { Check(style is not ("own" or "torn"), element + " has no form"); continue; } foreach (PartSize size in part.Sizes(text).Take(2).Select(one => new PartSize(Math.Min(one.Width, 380), Math.Min(one.Height, 200))).Distinct())
                {
                    if (y + (size.Height + 16) * (part.States.Count * (size.Width + 16) / 1560 + 1) + row > 880) { await Look(); x = y = 12; row = 0; }
                    foreach (PartStates state in part.States)
                    {
                        if (x + size.Width > 1588) { x = 12; y += row + 16; row = 0; } var one = new K2ControlsPart(element, state) { Position = new Vector2(x, y), Size = new Vector2(size.Width, size.Height) }; ground.AddChild(one); all.Add(one); x += size.Width + 16; row = Math.Max(row, size.Height); looked++;
                    }
                }
            }
            await Look(); ground.Free();
        }
        if (card) GD.Print($"LOOKLAB_K2_CONTROLS states: {looked} seen in the style and with a material that does not compile; the two nearest differ in {least} points of grey: {near}"); checks++;
        string[] odd = Safe.Log.Where(line => !line.Contains("broken", StringComparison.Ordinal) && !line.Contains("no graphics device", StringComparison.Ordinal)).ToArray(); Check(odd.Length == 0, "the forms said: " + string.Join(" | ", odd.Take(3))); string[] torn = Safe.Log.Where(line => line.Contains("broken", StringComparison.Ordinal)).ToArray(); Check(!card || torn.Length == 1, "a material that does not compile is said in " + torn.Length + " lines"); Safe.Reset();

        // ---- Godot's own controls in the theme. Nobody names a style where they are made.
        ThemeFamily first = themes.First(one => styles.Look("own", Tokens(1, one)).Tokens.Theme.Id == one.Id); Wear(PlainStyle.Id); var page = new K2ControlsPage { Size = new Vector2(1600, 900), Theme = ChromeTheme.Build(Tokens(1, first)) };
        // In a viewport of its own, where nobody but this check moves the pointer.
        var port = new SubViewport { Size = new Vector2I(1600, 900), Disable3D = true, RenderTargetUpdateMode = SubViewport.UpdateMode.Always }; host.AddChild(port); port.AddChild(page); port.NotifyMouseEntered(); eye = port; page.AddChild(new ColorRect { Color = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "ground.read")), Size = page.Size, MouseFilter = Control.MouseFilterEnum.Ignore }); page.Fill(); await Rest("plain");
        string Of(Theme theme) => string.Join('\n', theme.GetStyleboxTypeList().Order(StringComparer.Ordinal).SelectMany(type => theme.GetStyleboxList(type).Order(StringComparer.Ordinal).Select(name => $"{type}.{name} {Told(theme.GetStylebox(name, type))}")))
            + string.Join('\n', theme.GetColorTypeList().Order(StringComparer.Ordinal).SelectMany(type => theme.GetColorList(type).Order(StringComparer.Ordinal).Select(name => $"{type}.{name} {theme.GetColor(name, type)}"))) + string.Join('\n', theme.GetIconTypeList().Order(StringComparer.Ordinal).SelectMany(type => theme.GetIconList(type).Order(StringComparer.Ordinal).Select(name => $"{type}.{name}")))
            + string.Join('\n', theme.GetFontSizeTypeList().Order(StringComparer.Ordinal).SelectMany(type => theme.GetFontSizeList(type).Order(StringComparer.Ordinal).Select(name => $"{type}.{name} {theme.GetFontSize(name, type)}"))) + string.Join('\n', theme.GetTypeList().Order(StringComparer.Ordinal).Select(type => $"{type} is {theme.GetTypeVariationBase(type)}")) + theme.DefaultFontSize;
        static string Told(StyleBox box) => box.GetType().Name + " " + string.Join(' ', box.GetPropertyList().Where(one => (one["usage"].AsInt32() & (int)PropertyUsageFlags.Storage) != 0 && one["name"].AsString() is not ("resource_name" or "script" or "resource_scene_unique_id")).Select(one => one["name"].AsString() + "=" + box.Get(one["name"].AsString())));
        int Own(Theme theme) => theme.GetStyleboxTypeList().Sum(type => theme.GetStyleboxList(type).Count(name => theme.GetStylebox(name, type) is ControlBox)) + theme.GetIconTypeList().Sum(type => theme.GetIconList(type).Count(name => theme.GetIcon(name, type) is ControlSign));
        for (double from = Ms(); Ms() - from < 300;) await Frames(1); string plain = Of(page.Theme); Check(Own(page.Theme) == 0 && ControlForm.Live == 0, $"plain has {Own(page.Theme)} boxes and {ControlForm.Live} forms of a style"); Image? before = card ? await Seen() : null; Vector2[] sizes = page.Shown.Select(one => one.GetCombinedMinimumSize()).ToArray();

        // The style is put on; the theme that stands follows by itself, the same object. Then it goes again, and nothing of it is left.
        Theme stands = page.Theme; GC.Collect(); GC.WaitForPendingFinalizers(); Wear("own"); double put = Ms(); await Frames(1); put = Ms() - put; await Rest("own"); Check(ReferenceEquals(page.Theme, stands) && Own(stands) == ControlSlots.All.Count(slot => Elements.Contains(slot.Element)), $"the theme has {Own(stands)} boxes of the style");
        int held = Baker.Now.Book.Count, forms = ControlForm.Live; Check(forms > 10 && (!card || held > 20), $"{forms} forms with {held} pictures"); if (card) { using Image now = await Seen(); now.SavePng(Path.Combine(folder, "controls-own.png")); foreach (Control one in page.Shown) Check(Other(before!, (Rect2I)one.GetGlobalRect(), (Rect2I)one.GetGlobalRect(), now, .002) > 20, one.Name + " looks as in plain"); }
        Wear("empty"); await Rest("a broken file"); Check(Of(stands) == plain, "a style whose file is broken leaves boxes of the last one"); Check(Safe.Log.Any(line => line.Contains("empty", StringComparison.Ordinal)), "nobody says that the file is broken"); Safe.Reset(); Wear("own"); await Rest("own again");
        Wear(PlainStyle.Id); await Rest("plain again"); tree.CreateTimer(.2); for (double from = Ms(); Ms() - from < 300;) await Frames(1); await Rest("plain again"); string again = Of(stands); if (fault == "k2-controls-left") again += "x";
        Check(again == plain, "the theme is not as it was before the style: " + again.Split('\n').Except(plain.Split('\n')).FirstOrDefault()); Check(ControlForm.Live == 0, $"{ControlForm.Live} forms of the style are left"); Check(page.Shown.Select(one => one.GetCombinedMinimumSize()).SequenceEqual(sizes), "a control has another size than before");
        if (card) { using Image now = await Seen(); now.SavePng(Path.Combine(folder, "controls-plain.png")); int other = Other(before!, new Rect2I(0, 0, 1600, 900), new Rect2I(0, 0, 1600, 900), now, 0); Check(other == 0, $"plain looks different in {other} points after a style was on"); before!.Dispose(); } checks++;

        // ---- a theme that is built anew many times, as at each change of the text size, leaves no old box, form or picture alive.
        Wear("own"); await Rest("before the building"); int pictures = Baker.Now.Book.Count; forms = ControlForm.Live;
        for (int i = 0; i < 30; i++) { Wear("own", i % 2 == 0 ? 1.5 : 1); page.Theme = ChromeTheme.Build(Tokens(i % 2 == 0 ? 1.5 : 1, first)); await Frames(3); }
        for (double from = Ms(); Ms() - from < 300;) await Frames(1); GC.Collect(); GC.WaitForPendingFinalizers(); await Rest("after the building"); Check(ControlForm.Live <= forms, $"{ControlForm.Live} forms after 30 themes, and {forms} before"); Check(Baker.Now.Book.Count <= pictures, $"{Baker.Now.Book.Count} pictures after 30 themes, and {pictures} before"); Check(ControlWear.Themes <= 3, $"{ControlWear.Themes} themes are kept"); checks++;

        // ---- text size 1.5: every size of the style grows with it, in the theme that is built and in the pictures.
        Vector2 Grip(Theme theme) => theme.GetIcon("grabber", "HSlider").GetSize(); float Pad(Theme theme) => theme.GetStylebox("normal", "Button").GetMargin(Side.Left); Check(Grip(page.Theme) == new Vector2(10, 20) && Pad(page.Theme) == 9, $"at 1 the grip is {Grip(page.Theme)} and the margin {Pad(page.Theme)}");
        Wear("own", 1.5); page.Theme = ChromeTheme.Build(Tokens(1.5, first)); await Rest("text 1.5"); Check(Grip(page.Theme) == new Vector2(15, 30) && Pad(page.Theme) == 14, $"at 1.5 the grip is {Grip(page.Theme)} and the margin {Pad(page.Theme)}"); if (card) { using Image now = await Seen(); now.SavePng(Path.Combine(folder, "controls-own-1.5.png")); }
        Wear("own"); page.Theme = ChromeTheme.Build(Tokens(1, first)); await Rest("text 1"); checks++;

        // ---- the pointer and the keys on Godot's own controls: each state is seen, and the words of a control never move.
        if (card)
        {
            async Task Point(Vector2 at, bool? down = null)
            {
                InputEvent e = down is { } pressed ? new InputEventMouseButton { Position = at, GlobalPosition = at, ButtonIndex = MouseButton.Left, Pressed = pressed, ButtonMask = pressed ? MouseButtonMask.Left : 0 } : new InputEventMouseMotion { Position = at, GlobalPosition = at }; port.PushInput(e, true); await Rest("the pointer");
            }
            async Task<Image> Shot(Control one) { await Rest(one.Name); using Image image = await Seen(); return image.GetRegion((Rect2I)one.GetGlobalRect().Grow(4)); }
            foreach (Control one in page.Shown.Where(one => one is BaseButton or LineEdit or Slider))
            {
                var had = new List<(string Name, Image Image)>(); Vector2 away = new(1590, 890), middle = one.GetGlobalRect().GetCenter(); Vector2 least0 = one.GetCombinedMinimumSize(); async Task Take(string name) { had.Add((name, await Shot(one))); Check(one.GetCombinedMinimumSize() == least0, $"{one.Name} has another size when it is {name}"); }
                one.ReleaseFocus(); await Point(away); await Take("at rest"); await Point(middle); await Take("under the pointer");
                if (one is BaseButton button)
                {
                    bool opens = one is OptionButton or MenuButton; if (!opens) { await Point(middle, true); await Take("pressed"); await Point(away); await Point(away, false); one.ReleaseFocus(); } await Point(away);
                    if (button.ToggleMode && !opens) { button.SetPressedNoSignal(true); await Take("on"); await Point(middle); await Take("on, under the pointer"); await Point(away); button.Disabled = true; await Take("on and off duty"); button.Disabled = false; button.SetPressedNoSignal(false); }
                    button.Disabled = true; await Take("disabled"); button.Disabled = false; button.GrabFocus(); await Take("with the keys on it"); button.ReleaseFocus();
                }
                else if (one is LineEdit entry) { await Point(away); entry.Editable = false; await Take("disabled"); entry.Editable = true; ControlStates.Tell(entry, PartStates.Wrong); await Take("wrong"); ControlStates.Tell(entry, PartStates.Rest); entry.GrabFocus(); entry.CaretBlink = false; await Take("with the keys on it"); entry.ReleaseFocus(); }
                else if (one is Slider slider) { await Point(away); slider.Editable = false; await Take("disabled"); slider.Editable = true; slider.GrabFocus(); await Take("with the keys on it"); slider.ReleaseFocus(); }
                for (int i = 0; i < had.Count; i++) for (int j = 0; j < i; j++) { var all = new Rect2I(Vector2I.Zero, had[i].Image.GetSize()); int other = Other(had[i].Image, all, all, had[j].Image); Check(other >= 8, $"{one.Name} {had[i].Name} looks as {had[j].Name}: {other} points of grey"); }
                using (Image last = await Shot(one)) { var all = new Rect2I(Vector2I.Zero, last.GetSize()); Check(Other(last, all, all, had[0].Image) == 0, one.Name + " does not come back to rest"); } foreach (var (_, image) in had) image.Dispose();
            }
            checks++;

            // ---- a box whose picture comes late draws its own control again and no other one, and the window is not laid out again.
            {
                BakeBook book = Baker.Now.Book; long budget = book.Budget; var near1 = new K2ControlsCount { Text = "one", Position = new Vector2(1300, 700), Size = new Vector2(120, 30), ThemeTypeVariation = "RadialButton" }; var other = new K2ControlsCount { Text = "two", Position = new Vector2(1300, 740), Size = new Vector2(120, 30) }; page.AddChild(other); await Rest("another");
                var room = new Baked(); room.Ask(new BakeWish("edge", 512, 512)); await Rest("the room"); book.Budget = book.Bytes + 64; page.AddChild(near1); await Frames(6); int drawn = near1.Drawn, others = other.Drawn, laid = 0; page.ThemeChanged += () => laid++; Check(book.Pictures.Any(one => one.Blocked), "nothing waits for room, and this check saw nothing"); book.Budget = budget; room.Dispose(); await Frames(2); await Rest("late");
                GD.Print($"LOOKLAB_K2_CONTROLS late: the box is drawn {near1.Drawn - drawn} times more, another one {other.Drawn - others} times, and the theme gave {laid} words"); Check(near1.Drawn > drawn, "a control whose picture came late is not drawn again"); Check(other.Drawn == others, "a control that waited for nothing is drawn again"); Check(laid == 0, "a late picture lays out the whole window again");
                // The same for a baked box that stands on a control without a form between them: the control is drawn again, and the box gives no word, which a theme would pass on to everybody.
                var bare = new K2ControlsCount { Text = "three", Position = new Vector2(1300, 780), Size = new Vector2(120, 30) }; room = new Baked(); room.Ask(new BakeWish("edge", 512, 512)); await Rest("the room"); book.Budget = book.Bytes + 64; var box = new BakedBox((w, h) => BakeForms.Edge(w, h, 11, 3, new Rgb(.2, .4, .3), PartStates.Rest, 1)); bare.AddThemeStyleboxOverride("normal", box); page.AddChild(bare); await Frames(6);
                int told = 0, first1 = bare.Drawn; box.Changed += () => told++; book.Budget = budget; room.Dispose(); await Frames(2); await Rest("late"); Check(bare.Drawn > first1 && told == 0, $"a baked box gives {told} words, and its control is drawn {bare.Drawn - first1} times more"); bare.Free(); box.Dispose();
                near1.Free(); other.Free(); await Rest("late gone"); Check(Safe.Log.All(line => line.Contains("fill their", StringComparison.Ordinal)), "the late one said: " + string.Join(" | ", Safe.Log)); Safe.Reset(); checks++;
            }
        }

        // ---- one that draws pictures by hand: however often it is drawn, it has the same ears, and they go with it.
        {
            var hand = new K2ControlsHand { Size = new Vector2(60, 30) }; host.AddChild(hand); await Rest("by hand"); int ears() => hand.GetSignalConnectionList(CanvasItem.SignalName.VisibilityChanged).Count + hand.GetSignalConnectionList(Node.SignalName.TreeExiting).Count + hand.GetSignalConnectionList(Node.SignalName.TreeEntered).Count;
            int once = ears(), count = Baker.Now.Book.Count; for (int i = 0; i < 20; i++) { hand.QueueRedraw(); await Frames(1); } Check(hand.Drawn > 15 && ears() == once, $"{ears()} ears after {hand.Drawn} drawings, and {once} at first"); hand.Free(); await Frames(2); await Rest("the hand is gone"); Check(!card || Baker.Now.Book.Count == count - 1, $"{Baker.Now.Book.Count} pictures are left of {count}"); checks++;
        }

        // ---- many of one element on one canvas, as the switches of the locks: open, shut, shut and wrong, and not known. All four are told apart without colour.
        if (card)
        {
            var locks = new K2ControlsLocks { Position = new Vector2(40, 700), Size = new Vector2(400, 40) }; page.AddChild(locks); await Rest("locks"); using Image image = await Seen(); image.GetRegion((Rect2I)locks.GetGlobalRect()).SavePng(Path.Combine(folder, "locks.png"));
            for (int i = 0; i < 4; i++) for (int j = 0; j < i; j++) { int other = Other(image, new Rect2I(40 + i * 100, 700, 60, 30), new Rect2I(40 + j * 100, 700, 60, 30)); Check(other >= 60, $"the locks {i} and {j} differ in {other} points of grey"); } locks.Free(); checks++;
        }

        // ---- the whole window in the style and back again, for the eye and the clock: nobody in it knows of the style.
        if (card)
        {
            eye = tree.Root; string state = Path.Combine(folder, "frame"); Directory.CreateDirectory(state); var session = new LiveSession(root, state); host.AddChild(session); await Frames(90); ChromeFrame frame = session.Frame; Func<TokenSet, MotionTable?, IPartStyle> file = PartStyles.Plain; TokenSet on = Tokens(1, first);
            PartStyles.Put(styles.Look(PlainStyle.Id, on)); frame.ApplyTokens(on, true); foreach (Node view in session.FindChildren("*", nameof(SubViewport), true, false)) ((SubViewport)view).RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled; await Frames(40);
            string Words() => string.Join('\n', session.FindChildren("*", nameof(Button), true, false).Cast<Button>().Select(one => $"{one.Name} {one.Text}").Concat(session.FindChildren("*", nameof(Label), true, false).Cast<Label>().Select(one => $"{one.Name} {one.Text}")));
            using Image flat = await Seen(); string words = Words(); int pictures0 = Baker.Now.Book.Count; long bytes0 = Baker.Now.Book.Bytes; double from = Ms(), last = from, worst = 0; PartStyles.Put(styles.Look("own", on)); int frames = 0; do { await Frames(1); frames++; double now = Ms(); worst = Math.Max(worst, now - last); last = now; } while (frames < 3 || Baker.Now.IsProcessing()); double all = last - from; await Frames(30);
            using Image worn = await Seen(); worn.SavePng(Path.Combine(folder, "window-own.png")); flat.SavePng(Path.Combine(folder, "window-plain.png")); Check(Words() == words, "the style changes a word of the window"); var full = new Rect2I(0, 0, flat.GetWidth(), flat.GetHeight()); Check(Other(flat, full, full, worn) > 2000, "the window does not wear the style");
            GD.Print($"LOOKLAB_K2_CONTROLS window: the style stands after {all:0.0} ms in {frames} frames, the longest {worst:0.0} ms; {Baker.Now.Book.Count - pictures0} pictures with {(Baker.Now.Book.Bytes - bytes0) / 1048576.0:0.00} MB for the window's own text size");
            PartStyles.Put(styles.Look(PlainStyle.Id, on)); for (double until = Ms() + 400; Ms() < until;) await Frames(1); await Rest("the window in plain"); using Image back = await Seen(); int other = Other(flat, full, full, back, .01); Check(other < 400, $"the window in plain is another picture in {other} points after the style"); Check(ControlForm.Live == 0, "forms of the style are left in the window"); session.QueueFree(); await Frames(3); eye = port; Wear("own"); await Rest("the page again"); checks++;
        }

        // ---- the numbers.
        {
            var many = new List<Button>(); var grid = new Control(); page.AddChild(grid); for (int i = 0; i < 400; i++) { var one = new Button { Text = "Turn", Position = new Vector2(i % 20 * 70, 500 + i / 20 * 20), Size = new Vector2(64, 18) }; grid.AddChild(one); many.Add(one); }
            async Task<double> Drawn() { await Rest("many"); double from = Ms(); for (int i = 0; i < 60; i++) { foreach (Button one in many) one.QueueRedraw(); await Frames(1); } double all = (Ms() - from) / 60; from = Ms(); for (int i = 0; i < 200; i++) await Frames(1); return all - (Ms() - from) / 200; }
            double own = await Drawn(); double bytes = Baker.Now.Book.Bytes / 1048576.0; int count = Baker.Now.Book.Count; async Task<(double Mean, double Worst)> Still() { double last = Ms(), from = last, worst = 0; for (int i = 0; i < 300; i++) { await Frames(1); double now = Ms(); worst = Math.Max(worst, now - last); last = now; } return ((last - from) / 300, worst); }
            var still = await Still(); double to = Ms(); Wear(PlainStyle.Id); double put1 = Ms() - to; await Frames(2); double back = Ms() - to; double flat = await Drawn(); var calm = await Still(); to = Ms(); Wear("own"); double put2 = Ms() - to; await Frames(2); double on = Ms() - to; double stood = Ms(); await Rest("put on"); stood = Ms() - to;
            GD.Print($"LOOKLAB_K2_CONTROLS cost: 400 buttons drawn anew {own:0.000} ms in the style and {flat:0.000} ms in plain; a frame at rest {still.Mean:0.000} ms (longest {still.Worst:0.00}) and {calm.Mean:0.000} ms (longest {calm.Worst:0.00}); {count} pictures with {bytes:0.00} MB");
            GD.Print($"LOOKLAB_K2_CONTROLS change: the style is on after two frames in {on:0.0} ms, all its pictures stand after {stood:0.0} ms; back to plain in {back:0.0} ms; the first time {put:0.0} ms"); grid.Free();
        }
        string[] said = Safe.Log.Where(line => !line.Contains("no graphics device", StringComparison.Ordinal)).ToArray(); Check(said.Length == 0, "the controls said: " + string.Join(" | ", said.Take(3)));
        GD.Print($"LOOKLAB_K2_CONTROLS_PASS card={(card ? "real" : "none")} checks={checks} states={looked}"); port.Free(); await Frames(2);
    }
}

// An element by its form alone, without words.
internal sealed partial class K2ControlsPart : Control
{
    public readonly string Element; public readonly PartStates States; public int Drawn; private readonly double[] amounts = { .4 };
    public K2ControlsPart(string element, PartStates states) { Element = element; States = states; }
    public override void _Draw() { if (PartStyles.Now.Form(Element) is not IDrawnForm form) return; Drawn++; form.Draw(this, new PartLook(new PartSize((int)Size.X, (int)Size.Y), States, amounts, 1)); }
}

internal sealed partial class K2ControlsLocks : Control
{
    public static readonly PartStates[] All = { PartStates.Rest, PartStates.Locked, PartStates.Locked | PartStates.Wrong, PartStates.Waiting };
    public override void _Draw() { if (PartStyles.Now.Form("el.switch") is IDrawnForm form) for (int i = 0; i < 4; i++) { DrawSetTransform(new Vector2(4 + i * 100, 4)); form.Draw(this, new PartLook(new PartSize(40, 20), All[i], Array.Empty<double>(), 1)); } DrawSetTransform(Vector2.Zero); }
}

// One picture, drawn by hand through BakedOn.
internal sealed partial class K2ControlsHand : Control
{
    public int Drawn;
    public override void _Draw() { Drawn++; BakeWish wish = BakeForms.Edge(Size.X, Size.Y, 7, 3, new Rgb(.2, .5, .4), PartStates.Rest, 1).Wish with { Nine = null }; BakedOn.Of(this, 0).Draw(GetCanvasItem(), wish, new Rect2(Vector2.Zero, Size)); }
}

internal sealed partial class K2ControlsCount : Button
{
    public int Drawn;
    public override void _Draw() => Drawn++;
}

// Godot's own controls as the window makes them, without a word of a style.
internal sealed partial class K2ControlsPage : Control
{
    public readonly List<Control> Shown = new();
    public void Fill()
    {
        var table = new Tree { Columns = 2, HideRoot = true }; TreeItem root = table.CreateItem(); for (int i = 1; i < 5; i++) { TreeItem row = table.CreateItem(root); row.SetText(0, "Row " + i); row.SetText(1, (i * 37).ToString(System.Globalization.CultureInfo.InvariantCulture)); if (i == 2) row.Select(0); }
        var list = new ItemList(); for (int i = 1; i < 5; i++) list.AddItem("Entry " + i); list.Select(1); var choice = new OptionButton(); choice.AddItem("Preview"); PanelContainer panel(string type) { var box = new PanelContainer { ThemeTypeVariation = type }; box.AddChild(new Label { Text = type }); return box; }
        var menu = new Panel(); menu.ThemeTypeVariation = "OverlayBox"; int number = 0;
        foreach (var (name, control, wide, high) in new (string, Control, int, int)[]
        {
            ("Button", new Button { Text = "Preview" }, 120, 32), ("Main", new Button { Text = "Commit", ThemeTypeVariation = ControlSlots.MainButton }, 120, 32), ("Key", new Button { Text = "Tune", ToggleMode = true, ThemeTypeVariation = "ToolButton" }, 90, 32), ("Toggle", new Button { Text = "Lock", ToggleMode = true }, 90, 32), ("Choice", choice, 140, 32),
            ("Check", new CheckBox { Text = "Show" }, 120, 32), ("Switch", new CheckButton { Text = "Keep" }, 160, 32), ("Field", new LineEdit { Text = "1204" }, 160, 32), ("Number", new Button { Text = "0.75", ThemeTypeVariation = "FieldValue" }, 90, 32), ("Slider", new HSlider { Value = 40 }, 200, 32), ("Upright", new VSlider { Value = 40 }, 32, 120),
            ("Progress", new ProgressBar { Value = 40, ShowPercentage = false }, 200, 12), ("Line", new HSeparator(), 200, 8), ("Scroll", new VScrollBar { MaxValue = 100, Page = 30, Value = 20 }, 10, 120), ("Text", new TextEdit { Text = "let a = turn(3)" }, 220, 90), ("List", list, 200, 120), ("Table", table, 240, 120),
            ("Chip", panel("Chip"), 90, 28), ("Row", panel("Row"), 160, 28), ("RowOn", panel("RowSelected"), 160, 28), ("Sheet", panel("OverlayBox"), 200, 100), ("Empty", panel("EmptyState"), 180, 90),
        })
        {
            control.Name = name; control.Position = new Vector2(20 + number % 6 * 260, 20 + number / 6 * 140); control.Size = new Vector2(wide, high); number++; AddChild(control); Shown.Add(control);
        }
        menu.Free();
    }
}
