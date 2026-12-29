using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// K2 package C5, the window half: what no customisation changes (ADR-D01.4), held against an overlay that reaches for it. The
// host's half is the module `never` of renderer/bridge/host/tests/overlay.rs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2C5Tests() => new (string, Action)[]
    {
        ("K2C5AColourKeepsTheMeaningMarked", K2C5AColourKeepsTheMeaningMarked),
        ("K2C5NoKeyOfAnOverlayConfirms", K2C5NoKeyOfAnOverlayConfirms),
        ("K2C5ADrawingSaysWhoseItIs", K2C5ADrawingSaysWhoseItIs),
        ("K2C5ADrawingLeadsToItsLine", K2C5ADrawingLeadsToItsLine),
        ("K2C5TheScriptFrameStaysVisible", K2C5TheScriptFrameStaysVisible),
        ("K2C5AnotherWindowsChangeIsNotLost", K2C5AnotherWindowsChangeIsNotLost),
        ("K2C5AFrameSaysWhatTheFileHasNot", K2C5AFrameSaysWhatTheFileHasNot),
    };

    /// <summary>One colour for every status, so that no colour says any more which one it is, in the family that is in use.</summary>
    private static K2C1Custom K2C5OneColour(Appearance look) => new('g')
    {
        Look = look.System.Roles.Keys.Where(role => role.StartsWith("state.", StringComparison.Ordinal)).ToDictionary(role => "override.graphite." + role, _ => "0.8 0.02 90"),
    };

    // Items 5, 7 and 8: the views say that the colours are not the program's own, and what else says a status or helps to read it
    // is the solver's setting still.
    private static void K2C5AColourKeepsTheMeaningMarked()
    {
        Appearance shipped = K2C1Product().Look; string[] mine = { "theme", "density", "scale", "scene", "character", "knob", "override" };
        string[] Others(Appearance look) => look.Store().Split('\n').Where(line => !mine.Contains(line.Split('.', '=')[0])).ToArray();
        // From the start, and by a script's change.
        foreach (bool start in new[] { true, false })
        {
            var window = new K2C1Window(start ? new K2C1Host(K2C5OneColour(shipped)) : new K2C1Host());
            window.Tune(look => (look.HighContrast, look.ReducedMotion) = (true, true)); string[] before = Others(window.Look);
            Check(before.Contains("contrast=high") && before.Contains("motion=reduced"), "the settings of the test");
            if (!start) { Check(!window.Look.Resolve().NonStandardColours, "the program's own colours are marked"); window.Script(K2C5OneColour(shipped)); window.Apply(); }
            TokenSet tokens = window.Look.Resolve();
            Check(tokens.NonStandardColours, "nothing says that the colours of the states are changed, " + (start ? "at the start" : "by a script: " + window.Notice));
            Equal(ColourMark.BorderMarks(tokens, "Global").Single().Words, "non-standard colours");
            Sequence(Others(window.Look), before, "an overlay changes a setting that it has no field for");
            Check(tokens.HighContrast && tokens.ReducedMotion, "an overlay turns high contrast or reduced motion off");
        }
    }

    // Item 4: the host's word of the author makes the frame, and nothing that a script says does.
    private static void K2C5ADrawingSaysWhoseItIs()
    {
        OwnDrawing By(string author) => OwnDrawing.Parse(1, K2V1Answer(new[] { K2V1Mark(3, .5, .5) }).Replace("\"author\":\"own\"", $"\"author\":\"{author}\""));
        Equal((By("own").By, By("forked_built_in").By, By("built_in").By, By("package").By, By("").By),
            (AuthorClass.Own, AuthorClass.Own, AuthorClass.Other, AuthorClass.Other, AuthorClass.Other), "whose a drawing is");
        string panel = File.ReadAllText(Path.Combine(Root, "renderer/shell/project/D02/ShellOwnView.cs")).Replace("\r\n", "\n");
        string refresh = K2P4Body(panel, "public void Refresh()");
        K2P4InOrder(refresh, "the frame", "_view.Drawing?.By", "ScriptFrames.Apply(this, by)", "ScriptFrames.Tip(by, _view.Drawing!.Name)");
        Check(panel.Contains("class ShellOwnView : PanelContainer") && panel.Contains("ChromeIcons.Apply(_mark, \"script.mark\""), "the drawing has no frame or no mark");
        Check(panel.Contains("ScriptFrames.Pattern(this, by, _tokens())"), "a drawing of another author has no pattern");
    }

    // Item 4: one key and one button lead from the drawing to the line that drew it, or say why they do not.
    private static void K2C5ADrawingLeadsToItsLine()
    {
        const string plot = "edition \"6cs-1\";\nmodule plot requires [];\n\nexport command draw() -> Unit {\n  let x = 1;\n  return publish_view(x);\n}\n";
        static OwnDrawing Of(string text) => OwnDrawing.Parse(1, K2V1Answer(new[] { K2V1Mark(3, .5, .5) }).Replace(K2V1Source, Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(text))).ToLowerInvariant()));
        OwnDrawing drawing = Of(plot);
        string Pick(int line, string text) => $$"""{"version":1,"generation":1,"row":3,"source":{"line":{{line}},"column":3,"last":{{line}},"text":"{{text}}"},"attribution":"executed_site"}""";
        string other = plot.Replace("module plot", "module plots"), comment = "// module plot requires [];\n" + other;
        Equal(OwnView.Where(drawing, null, new[] { other, comment }), null, "a script of another module is opened");
        Equal(OwnView.Where(drawing, null, new[] { other, plot }), (1, 4, 1), "without a mark in focus: where the program begins");
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { other, plot }), (1, 6, 3), "the line that drew the mark");
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { plot.Replace("\n", "\r\n") }), (0, 6, 3), "a text with Windows line ends");
        // Two open scripts of one module that both have the line: the one whose text the run was of, wherever its tab stands.
        string twin = plot.Replace("let x = 1", "let x = 2");
        foreach (string[] tabs in new[] { new[] { twin, plot }, new[] { plot, twin } })
        {
            Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), tabs), (Array.IndexOf(tabs, plot), 6, 3), "of two scripts the one that drew");
            Equal(OwnView.Where(drawing, null, tabs), (Array.IndexOf(tabs, plot), 4, 1), "of two scripts the one that drew, without a mark");
        }
        // The version that drew is not open: nothing is gone to, not even a line that reads the same, and the words say why.
        foreach (string edited in new[] { twin, "\n" + plot, plot.Replace("draw", "paint"), plot + "\n" })
        {
            Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { other, edited }), null, "another version is gone to: " + edited);
            Equal(OwnView.Where(drawing, null, new[] { other, edited }), null, "another version is gone to, without a mark: " + edited);
            Equal(OwnView.NotOpen(drawing, new[] { other, edited }), "The open script is not the version that drew this: run it again first", "why");
        }
        Equal(OwnView.NotOpen(drawing, new[] { other, comment }), "Its script is not open: open the file of the module plot first", "why, without a script of the module");
        Equal(OwnView.Where(drawing, """{"version":1,"generation":1,"row":3,"source":null,"attribution":"declaration"}""", new[] { plot }), (0, 4, 1), "a mark without a place in the text");

        string Read(string name) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", name)).Replace("\r\n", "\n");
        string panel = Read("D02/ShellOwnView.cs"), adapter = Read("ShellAdapters.Views.cs");
        Check(panel.Contains("Add(_source, source)") && panel.Contains("Keycode: Key.F12"), "no button or no key leads to the source");
        K2P4InOrder(K2P4Body(adapter, "private void Source()"), "the way to the source", "seat.Prepare()", "OwnViewPick(", "LastError(", "ShellDocuments.Open(", "Frame.Say(");
        string open = K2P4Body(Read("D02/ShellDocuments.cs"), "internal static string? Open(OwnDrawing drawing, string? pick)");
        K2P4InOrder(open, "a version that is not open is told before a tab is shown", "OwnView.Where(", "return OwnView.NotOpen(", "Open(new Problem(");
    }

    // Item 4: the frame of a script stays a frame, whatever two colours an overlay makes the same.
    private static void K2C5TheScriptFrameStaysVisible()
    {
        foreach (bool high in new[] { false, true })
            foreach (ThemeFamily theme in Themes())
            {
                double Edge(IReadOnlyDictionary<string, Oklch>? own) { var t = new TokenSet(Design, theme, "compact", 1, null, own, high); return Oklch.Contrast(t.Colour("script.frame"), t.Colour("surface.panel")); }
                double shipped = Edge(null); Check(shipped >= TokenSet.LeastEdge, $"the shipped frame of {theme.Id} has no edge: {shipped}");
                foreach (Oklch ground in new[] { new Oklch(0, 0, 0), new Oklch(.165, .012, 255), new Oklch(.5, .1, 20), new Oklch(.7, 0, 0), new Oklch(1, 0, 0) })
                {
                    Check(Edge(new Dictionary<string, Oklch> { ["script.frame"] = ground, ["surface.panel"] = ground }) >= TokenSet.LeastEdge, $"{theme.Id}, high contrast {high}: the frame on its own colour {ground}");
                    Check(Edge(new Dictionary<string, Oklch> { ["surface.panel"] = ground }) >= TokenSet.LeastEdge, $"{theme.Id}, high contrast {high}: the shipped frame on {ground}");
                }
                // A colour that can be seen stays the solver's.
                var seen = new Oklch(theme.Scheme == "dark" ? .8 : .3, .1, 145);
                Equal(new TokenSet(Design, theme, "compact", 1, null, new Dictionary<string, Oklch> { ["script.frame"] = seen }, high).Colour("script.frame"), seen.ToSrgb(), "an own colour of the frame");
            }
    }

    // A change is made of the file that the window read. Another window that writes in between, as a practice copy does, loses
    // nothing: this one is refused in plain words, and then both stand.
    private static void K2C5AnotherWindowsChangeIsNotLost()
    {
        K2C1Custom theirs = new('o') { Keys = new() { ["F9"] = "help.open" } };
        foreach (K2C1Custom? had in new[] { null, new K2C1Custom('e') { Keys = new() { ["F8"] = "help.open" } } })
        {
            const string density = "comfortable"; var host = new K2C1Host(had); var window = new K2C1Window(host); window.Tune(look => look.SetDensity(density));
            host.BeforePreview = () => host.Foreign(theirs); window.Keep();
            Equal((host.File.Keys.GetValueOrDefault("F9"), host.File.Look.ContainsKey("density")), ("help.open", false), "the other window's key: " + host.File.Text);
            Check(window.Warned && window.Notice.Contains("another window changed your customisations"), "nothing says why: " + window.Notice);
            Equal((window.Look.Density, window.Overlay.NotKept.Any(change => change.Place == "theme.density")), (density, true), "the change is still here, and not kept");
            window.Keep();
            Equal((host.File.Keys.GetValueOrDefault("F9"), host.File.Look.GetValueOrDefault("density"), window.Row("F9")), ("help.open", density, "help.open"), "both stand: " + window.Notice + "; " + host.File.Text);
        }
    }

    // The digest names the file's settings. A frame drawn with others says so, until they are kept or gone.
    private static void K2C5AFrameSaysWhatTheFileHasNot()
    {
        // What the number in the bar goes by is asked for whenever the frame is built or painted again.
        static bool Unkept(K2C1Window window) { _ = window.Own; return window.Overlay.Differs; }
        var host = new K2C1Host(); var window = new K2C1Window(host); Check(!Unkept(window), "a start without changes");
        string? digest = window.Overlay.Digest; window.Tune(look => look.SetDensity("comfortable"));
        Equal((window.Overlay.Digest, Unkept(window)), (digest, true), "tuned, and not kept"); window.Keep();
        Check(!Unkept(window) && window.Overlay.Digest != digest, "kept: " + window.Notice);
        window.Tune(look => look.SetDensity("compact")); Check(Unkept(window), "tuned again"); window.Tune(look => look.SetDensity("comfortable")); Check(!Unkept(window), "as the file has it again");
        // The undo that failed: the file has one row on the key, and the window another.
        (host, window) = K2C1Three(); Check(!Unkept(window), "before the undo"); K2C1UndoFails(host, window);
        Check(window.Row("F9") != host.File.Keys["F9"] && Unkept(window), "after an undo that failed");
        string Read(string name) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", name));
        Check(Read("ShellAdapters.Overlay.cs").Contains("seat.Frame.Rebuilt += Count;") && Read("ShellAdapters.Overlay.cs").Contains("seat.Frame.Recoloured += Count;"), "nobody asks again");
    }

    // Items 1 and 2: the gate to the session takes no confirmation from a press that answers no question, whatever row and
    // argument an overlay gives the key.
    private static void K2C5NoKeyOfAnOverlayConfirms()
    {
        var (_, _, registry, _) = K2C1Product(); string[] rows = registry.Commands.Values.Where(row => row.Kind != "commit").Select(row => row.Id).ToArray();
        string[] keys = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".SelectMany(key => new[] { "Alt+", "Alt+Shift+", "Ctrl+Alt+Shift+", "Ctrl+Alt+", "Ctrl+Shift+" }.Select(held => held + key)).ToArray();
        var bound = rows.Zip(keys, (row, key) => (row, key)).ToDictionary(at => at.key, at => at.row + "|confirm|Yes");
        var host = new K2C1Host(new K2C1Custom('k') { Keys = bound }); var window = new K2C1Window(host);
        int calls = host.Calls.Count; var held = 0;
        foreach (string key in bound.Keys)
        {
            if (window.Keys.Resolve(key, new[] { "global" }) is not { Argument: "confirm" } binding) continue;
            held++;
            SentCall sent = window.Send(binding.Command, "{\"confirm\":true,\"orbits\":[]}", UserEvent.Key(key));
            Equal((sent.State, sent.Why), (SentState.NotSent, SessionGate.NotConfirmed), binding.Command + " is confirmed by one press of " + key);
        }
        Check(held > 100, "the overlay's keys are not in force: " + held);
        Equal(host.Calls.Count, calls, "a confirmation that nobody gave reached the host");
    }
}
