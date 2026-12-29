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
        OwnDrawing drawing = OwnDrawing.Parse(1, K2V1Answer(new[] { K2V1Mark(3, .5, .5) }));
        string Pick(int line, string text) => $$"""{"version":1,"generation":1,"row":3,"source":{"line":{{line}},"column":3,"last":{{line}},"text":"{{text}}"},"attribution":"executed_site"}""";
        string other = plot.Replace("module plot", "module plots"), comment = "// module plot requires [];\n" + other;
        Equal(OwnView.Where(drawing, null, new[] { other, comment }), null, "a script of another module is opened");
        Equal(OwnView.Where(drawing, null, new[] { other, plot }), (1, 4, 1), "without a mark in focus: where the program begins");
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { other, plot }), (1, 6, 3), "the line that drew the mark");
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { plot.Replace("\n", "\r\n") }), (0, 6, 3), "a text with Windows line ends");
        // Two open scripts of one module: the one that has the line. A line that is another one by now is not gone to.
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { plot.Replace("(x)", "(y)"), plot }), (1, 6, 3), "of two scripts the one that drew");
        Equal(OwnView.Where(drawing, Pick(6, "return publish_view(x);"), new[] { "\n" + plot }), (0, 0, 0), "a line that moved");
        Equal(OwnView.Where(drawing, Pick(60, "return publish_view(x);"), new[] { plot }), (0, 0, 0), "a line that the text does not have");
        Equal(OwnView.Where(drawing, null, new[] { plot.Replace("draw", "paint") }), (0, 0, 0), "a program that has another name by now");
        Equal(OwnView.Where(drawing, """{"version":1,"generation":1,"row":3,"source":null,"attribution":"declaration"}""", new[] { plot }), (0, 4, 1), "a mark without a place in the text");

        string Read(string name) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", name)).Replace("\r\n", "\n");
        string panel = Read("D02/ShellOwnView.cs"), adapter = Read("ShellAdapters.Views.cs");
        Check(panel.Contains("Add(_source, source)") && panel.Contains("Keycode: Key.F12"), "no button or no key leads to the source");
        K2P4InOrder(K2P4Body(adapter, "private void Source()"), "the way to the source", "seat.Prepare()", "OwnViewPick(", "LastError(", "ShellDocuments.Open(", "Frame.Say(");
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
