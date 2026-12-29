using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// K2 gap package 7b: the draft line's field, the key of the preview and the narrow preview pane, with the real controls in Godot. Track B
// of the d03-ui mode calls it once on the mounted frame. The rules behind them are tested in tools/looklab/tests/K2DraftTests.cs.
internal static class K2DraftUi
{
    // At 1,280 px beside the steps a view is about 270 px wide and the preview 330.
    private const float View = 270, Pane = 330;

    private sealed class Source : IDraftSource
    {
        public event Action? Changed;
        public bool Whole = true;
        public DraftView? View => new(null, false, "Core", null, SolveDraft.Names.Select(name => new DraftPhaseView(name, name == "Core", name == "Core", "", "", null, false, false, Array.Empty<string>())).ToArray(), null, null, null);
        public (string Text, bool Whole) Field(string phase) => (Whole ? "word[+1, -12]" : "word[+1, -12, +5 … 50,000 characters in all", Whole);
        public void Now(bool whole) { Whole = whole; Changed?.Invoke(); }
    }

    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        if (frame.OpenOverlay is { } standing) standing.Close();
        Func<string, bool>? held = frame.KeyHeldBack; bool typed = frame.TextFocusKeepsKeys; var rows = new List<string>(); void Ran(Binding row) => rows.Add(row.Key + " " + row.Command);
        var source = new Source(); var line = new DraftLine(source, () => frame.Tokens); var text = new TextEdit(); var other = new LineEdit(); host.AddChild(line); host.AddChild(text); host.AddChild(other);
        void Push(string name)
        {
            string[] parts = name.Split('+'); var key = new InputEventKey { Keycode = OS.FindKeycodeFromString(parts[^1]), CtrlPressed = parts.Contains("Ctrl"), ShiftPressed = parts.Contains("Shift"), AltPressed = parts.Contains("Alt"), Pressed = true };
            if (name.Length == 1) key.Unicode = char.ToLowerInvariant(name[0]);
            host.GetViewport().PushInput(key); key = (InputEventKey)key.Duplicate(); key.Pressed = false; host.GetViewport().PushInput(key);
        }
        frame.KeyCommand += Ran;
        try
        {
            // The window's rules for the keys, with the draft's own.
            frame.TextFocusKeepsKeys = true; frame.KeyHeldBack = key => DraftLine.InText(frame, key);
            var field = (LineEdit)line.FindChild("WordCore", true, false);
            // Never 5: the field that only shows the beginning of a long word takes every key; so does one that is not edited after Esc.
            source.Now(false); line.FocusField(); Require(field.HasFocus() && !field.Editable && field.Text.Contains('…'), fault, "the fixture: the long word's field");
            foreach (string name in new[] { "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Enter", "Shift+Enter", "Enter", "J", "U", "N", "1", "Space", "Left", "Alt+N", "Delete" }) { Push(name); Require(rows.Count == 0 && field.HasFocus(), fault, $"{name} in the long word's field ran " + string.Join(", ", rows)); }
            // A function key and the other Ctrl keys are the window's there, as they are in a field that is edited.
            foreach (string name in new[] { "F12", "Ctrl+F12", "Ctrl+S" })
            {
                int ran = 0; frame.HostKeys.TryGetValue(name, out Action? stood); frame.HostKeys[name] = () => ran++;
                try { Push(name); Require(ran == 1 && field.HasFocus(), fault, $"{name} in the long word's field does not reach the window"); }
                finally { if (stood == null) frame.HostKeys.Remove(name); else frame.HostKeys[name] = stood; }
            }
            source.Now(true);
            foreach (bool edited in new[] { true, false })
                foreach (string name in new[] { "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Enter", "Shift+Enter", "J", "U", "Delete" })
                {
                    line.FocusField(); if (edited) field.Edit(); else field.Unedit();
                    Push(name); Require(rows.Count == 0, fault, $"{name} in the field, edited: {edited}, ran " + string.Join(", ", rows)); field.Text = "word[+1, -12]";
                }
            // Never 3: the key of the preview in the editor, or in any other text.
            Require(frame.Keys?.Resolve("Shift+Enter", frame.KeyContexts())?.Command == SolveDraft.PreviewRow, fault, "the fixture: the key of the preview");
            foreach (Control at in new Control[] { text, other }) { at.GrabFocus(); Push("Shift+Enter"); Require(rows.Count == 0 && DraftLine.InText(frame, "Shift+Enter") && !DraftLine.InText(frame, "Ctrl+Enter"), fault, $"the key of the preview in a {at.GetType().Name} ran " + string.Join(", ", rows)); }
            other.ReleaseFocus(); Require(!DraftLine.InText(frame, "Shift+Enter"), fault, "the key of the preview runs nowhere");
        }
        finally
        {
            frame.KeyCommand -= Ran; frame.KeyHeldBack = held; frame.TextFocusKeepsKeys = typed;
            foreach (Node made in new Node[] { line, text, other }) { host.RemoveChild(made); made.QueueFree(); }
        }
        Narrow(host, frame, fault);
    }

    // Nothing in the preview's pane or in a view's foot is wider than its room at 1,280 px, so no bar to scroll sideways stands there.
    private static void Narrow(Node host, ChromeFrame frame, string fault)
    {
        var model = new PreviewModel { Head = () => 1 }; var panel = new PreviewPanel(model, () => frame.Tokens, drawn: true) { Flips = true, Theme = frame.Theme }; host.AddChild(panel);
        foreach (int total in new[] { 0, 12_000 })
        {
            model.Show(Origin.Solver, "a word of 12,286 letters", "Typed word", Enumerable.Range(1, 12_286).Select(step => "letter " + step).ToArray(), PreviewStatus.Ready, null,
                Enumerable.Range(1, 12).Select(orbit => new OrbitEffect("Orbit " + orbit, 10_800, total)).ToArray(), "Protected and not moved: orbit 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11", 0, wholeOnly: true, movedTotal: 259_800);
            Require(panel.GetCombinedMinimumSize().X <= Pane, fault, $"the preview needs {panel.GetCombinedMinimumSize().X} px of {Pane}");
        }
        host.RemoveChild(panel); panel.QueueFree();
        const string words = "3,094 moved pieces are not in this view; this view shows only a part of the puzzle, and moved pieces can lie outside it";
        var view = new ViewFrame("Global", frame.Tokens) { Theme = frame.Theme }; host.AddChild(view); PanelContainer note = SessionWidgets.Chip(words, frame.Tokens.C("severity.warning"), words); view.Tools.AddChild(note);
        float whole = ((Control)view.Tools.GetParent()).GetCombinedMinimumSize().X; ChromeWidgets.Shorten(note, frame.Tokens.Px("dock.width") / 2); float cut = ((Control)view.Tools.GetParent()).GetCombinedMinimumSize().X;
        Require(whole > View && cut <= View && note.TooltipText == words, fault, $"the note of a view needs {cut} px of {View}, and {whole} whole"); host.RemoveChild(view); view.QueueFree();
        GD.Print("LOOKLAB_K2_DRAFT_UI_PASS");
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui") + ": the draft: " + message);
    }
}
