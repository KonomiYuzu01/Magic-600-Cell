using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// The panel of the solve's own filter (K2 P5; owner, 31 December 2026, Q12.4). At the top stands one sentence, which says what is
/// applied until the solver changes a word (<see cref="FilterSentenceView"/>), with the one button that applies it. Below are its
/// one-press starts, the host's presets and the stored sentences, then the numbers, and the line for an expression that the sentence
/// does not say. <see cref="SolveFilter"/> has the rules; this class draws them and hands over what was pressed. The controls stand
/// from the start and only change, so the keyboard's place is kept. Enter in a field does what its button does, and Escape takes back
/// the question, then the open list, then the marks, then the focus.
/// </summary>
internal sealed partial class ShellFilter : VBoxContainer
{
    // Words: what stands on the panel beside the numbers, the solver's own names and what the host says.
    private const string AllWord = "Show everything", EditWord = "Edit", OrbitWord = "Orbit", UnsolvedWord = "Unsolved", TurnedWord = "Misoriented", LayerWord = "Layer",
        WorkingWord = "Working orbit", TextWord = "Expression", ApplyWord = "Apply", BackWord = "Back to the applied",
        AgainWord = "Count again", NameWord = "Name", SaveWord = "Save", ReplaceWord = "Replace", KeepWord = "Keep it", MoreWord = "More pieces";
    // End of the words.
    private static readonly Dictionary<string, (string Word, string Tip)> PresetWords = new()
    {
        ["orbit"] = (OrbitWord, "Every piece of the chosen orbit"),
        ["unsolved-in-orbit"] = (UnsolvedWord, "The pieces of the chosen orbit that are not solved"),
        ["orientation-wrong-in-orbit"] = (TurnedWord, "The pieces of the chosen orbit that are in place and turned"),
    };

    private readonly SolveFilter _filter;
    private readonly Func<TokenSet> _tokens;
    private readonly Action<Action<IFilterHost>> _press;
    private readonly OwnedChoice _orbit = new("FilterWorkingOrbit", "");
    private readonly ScrollContainer _scroll = new() { Name = "FilterScroll", FollowFocus = true, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly VBoxContainer _rows = new() { Name = "FilterRows" };
    private readonly Label _other = Line("FilterOther", "CodeLabel"), _state = Line("FilterState"), _working = Line("FilterWorking"),
        _question = Line("FilterQuestion"), _said = Line("FilterSaid"), _listed = Line("FilterListed");
    private readonly Dictionary<(string Of, string Set), OwnedButton> _numbers = new();
    private readonly HFlowContainer _presets = new() { Name = "FilterPresets" }, _stored = new() { Name = "FilterStored" };
    private readonly OwnedButton _all = new("FilterAll", AllWord, ""), _edit = new("FilterEdit", EditWord, ""), _layer = new("FilterLayer", LayerWord, "A new sentence of one layer around a cell"), _back = new("FilterBack", BackWord, "Take the sentence of what the views show"),
        _apply = new("FilterApply", ApplyWord, ""), _again = new("FilterAgain", AgainWord, ""), _save = new("FilterSave", SaveWord, ""),
        _replace = new("FilterReplace", ReplaceWord, "Put the applied focus layer in the place of the saved one"), _keep = new("FilterKeep", KeepWord, "Leave the saved focus layer as it is (Escape)"),
        _more = new("FilterMore", MoreWord, "Name the next pieces");
    private readonly FilterSentenceView _sentence;
    private readonly LineEdit _text = Field("FilterText", TextWord), _name = Field("FilterName", NameWord);
    private readonly TextEdit _names = new() { Name = "FilterNames", Editable = false, CustomMinimumSize = new Vector2(0, 120), WrapMode = TextEdit.LineWrappingMode.Boundary };
    // The count that the Apply button stands at, as it was drawn last: a press applies this one or nothing.
    private string? _drawn;

    public ShellFilter(SolveFilter filter, Func<TokenSet> tokens, Action<Action<IFilterHost>> press, Action<int?> work, Func<string> rest, Action<string> setRest)
    {
        (_filter, _tokens, _press, Name) = (filter, tokens, press, "SolveFilter");
        (SizeFlagsVertical, SizeFlagsHorizontal) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        _scroll.SizeFlagsVertical = SizeFlags.ExpandFill; _rows.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        _sentence = new FilterSentenceView(filter, tokens, press, rest, setRest, _other, Row(_apply, _again, _back, _all), _said);
        AddChild(_scroll); _scroll.AddChild(_rows);
        // The sentence, and the ways to start another one.
        Add(_sentence, Row(_presets, _layer), _stored, Row(_name, _save), _question, Row(_replace, _keep), new HSeparator());
        // What was counted, what is applied, and what shows although it is left out.
        Add(Numbers("count", "visible", "added", "removed", "matched", "work", "reference_only", "mandatory_overlays"), _state, Numbers("applied", "work", "reference", "left_out"), Numbers("applied", "protected", "preview", "blocked", "selected"), new HSeparator());
        Add(Row(_working, _orbit), _text, _edit);
        Add(_listed, _names, _more);
        // The orbits by number: no orbit is put forward. None is no choice: an orbit is left by a switch to another one.
        for (int orbit = 0; orbit < SolveFilter.OrbitCount; orbit++) _orbit.AddItem(OrbitAtlas.Name(orbit));
        _working.SizeFlagsHorizontal = SizeFlags.ShrinkBegin; _working.AutowrapMode = TextServer.AutowrapMode.Off;
        // K2 gap package 5: the rail asks what the switch lets go and sends the row. The list shows the host's orbit all the while.
        _orbit.ItemSelected += at => { if (!ShellAdapters.Rail.Switch((int)at)) work((int)at); Refresh(); };
        _all.Pressed += () => _press(_filter.Everything);
        _edit.Pressed += () => { _filter.Edit(); Refresh(); _text.GrabFocus(); };
        _layer.Pressed += _sentence.Layer;
        _back.Pressed += () => _press(_ => _filter.Back());
        _apply.Pressed += Apply;
        _again.Pressed += () => _press(_filter.Again);
        _save.Pressed += Save;
        _replace.Pressed += () => _press(host => _filter.Replace(host, true));
        _keep.Pressed += () => _press(host => _filter.Replace(host, false));
        _more.Pressed += () => _press(_filter.More);
        _text.TextChanged += text => { _filter.SetText(text); Refresh(); };
        _text.TextSubmitted += _ => _press(_filter.CountText);
        _name.TextChanged += _filter.SetName;
        _name.TextSubmitted += _ => Save();
        _text.TooltipText = "What the sentence does not say, as in rank > 3 or home_layer(C##, L#), which is the pieces whose home is there (Enter counts it)";
        Escapes(_rows);
        Refresh();
    }

    /// <summary>Where the row filter.open goes to.</summary>
    public Control First => _sentence.First;
    /// <summary>The field that the row filter.edit writes.</summary>
    public Control Expression => _text;

    /// <summary>The count that is on the screen, or null while the panel does not show one.</summary>
    public string? Drawn => IsVisibleInTree() ? _drawn : null;

    /// <summary>Applies the count that the button stands at.</summary>
    public void Apply()
    {
        if (_drawn is { } count) _press(host => _filter.Apply(host, count));
    }

    private void Save() => _press(_filter.Store);

    /// <summary>Says what is so now.</summary>
    public void Refresh()
    {
        bool asked = _replace.HasFocus() || _keep.HasFocus();
        FilterState? now = _filter.Now;
        bool jumbled = now?.Jumble == true;
        string? closed = _filter.Closed ?? (_filter.Busy ? "It still works on the last press" : null);
        _other.Text = _filter.Sentence.Other ?? ""; _other.Visible = _other.Text.Length > 0;
        (string text, string token, string more) = _filter.Sign ?? ("Every piece shows", "text.dim", "");
        Say(_state, now == null || jumbled ? closed : text, token); _state.TooltipText = jumbled ? "" : more;
        // A control that is hidden loses the keyboard, so only a number that is gone is hidden.
        FilterNumber[] numbers = _filter.ShownNumbers().Concat(_filter.KeptNumbers()).Concat(_filter.CountNumbers()).ToArray();
        foreach (var ((of, set), button) in _numbers) button.Visible = numbers.Any(one => one.Of == of && one.Set == set);
        foreach (FilterNumber number in numbers)
        {
            OwnedButton button = _numbers[(number.Of, number.Set)];
            button.Text = number.Word + " " + number.Pair.Pieces.ToString("N0", CultureInfo.InvariantCulture); button.SetPressedNoSignal(number.On);
            button.AddThemeColorOverride("font_pressed_color", _tokens().C("lamp.active"));
            Can(button, number.Not, number.Pair.Slots.ToString("N0", CultureInfo.InvariantCulture) + " stickers. Press: both views mark these pieces");
        }
        Can(_all, closed ?? _filter.NoEverything, "Count and apply the focus layer of every piece"); Can(_edit, closed ?? _filter.NoEdit, "Write the applied focus layer into the line above");
        _sentence.Refresh();
        Presets(now?.Presets ?? Array.Empty<string>(), closed ?? _filter.NoPreset);
        Stored(now?.Saved ?? Array.Empty<SavedLayer>(), closed);
        Say(_working, WorkingWord, "text.dim"); _orbit.Select(now?.WorkingOrbit ?? -1);
        if (jumbled) _orbit.Select(-1);
        Can(_orbit, closed, "The orbit that you work on. The focus layer's orbits stay");
        if (_name.Text != _filter.Name) _name.Text = _filter.Name;
        if (_text.Text != _filter.Text) _text.Text = _filter.Text;
        // The count, and the one button that applies it.
        _drawn = _filter.Applicable;
        Can(_apply, _drawn != null ? null : closed ?? "Choose a word of the sentence first", "Show the pieces that the sentence says"); _again.Visible = _filter.Repeats; Can(_again, closed, "Count the sentence for the present state"); _back.Visible = _filter.Differs;
        Say(_said, _filter.Problem ?? _filter.Done, _filter.Problem != null ? "severity.error" : "text.dim");
        Can(_save, _filter.NoStore, "Save the applied sentence under this name (Enter in the field)");
        Say(_question, _filter.Replaces is { } name ? "A focus layer is saved as " + name : null, "severity.warning"); _replace.Visible = _keep.Visible = _filter.Replaces != null;
        // The question is answered: the keyboard goes on from the button that raised it.
        if (asked && _filter.Replaces == null && _save.IsVisibleInTree()) _save.GrabFocus();
        // The pieces of the pressed number.
        FilterMarks? marks = _filter.Marks;
        Say(_listed, marks == null ? null : marks.List == null ? "Both views mark them. The session does not list them." : marks.Names.Count.ToString("N0", CultureInfo.InvariantCulture) + " of " + marks.Total.ToString("N0", CultureInfo.InvariantCulture), "text.dim");
        _names.Visible = marks is { List: not null }; _more.Visible = marks is { List: not null } && marks.Names.Count < marks.Total;
        string names = marks == null ? "" : string.Join("\n", marks.Names); if (_names.Text != names) _names.Text = names;
    }

    // Escape takes back the last thing that is open here. A key comes to the control that has the keyboard and to no other, so
    // each of them asks.
    private void Escapes(Node of)
    {
        if (of is BaseButton or LineEdit or TextEdit) ((Control)of).GuiInput += Escape;
        foreach (Node inner in of.GetChildren()) Escapes(inner);
    }

    private void Escape(InputEvent input)
    {
        if (input is not InputEventKey { Pressed: true, Echo: false, Keycode: Key.Escape }) return;
        AcceptEvent();
        if (_filter.Replaces != null) _press(host => _filter.Replace(host, false));
        else if (_sentence.Close()) { }
        else if (_filter.Marks != null) _press(_ => _filter.Unmark());
        else GetViewport().GuiReleaseFocus();
    }

    // A control that is off says why.
    private static void Can(BaseButton button, string? not, string tip)
    {
        button.Disabled = not != null; button.TooltipText = not ?? tip;
    }

    private void Say(Label line, string? text, string token)
    {
        line.Visible = text is { Length: > 0 }; line.Text = text ?? "";
        if (token == "text") line.RemoveThemeColorOverride("font_color"); else line.AddThemeColorOverride("font_color", _tokens().C(token));
    }

    // The host's presets in the host's order.
    private void Presets(IReadOnlyList<string> presets, string? not)
    {
        if (!presets.SequenceEqual(_presets.GetChildren().Select(one => one.GetMeta("preset").AsString())))
        {
            SessionWidgets.Clear(_presets);
            foreach (string preset in presets)
            {
                var button = new OwnedButton("FilterPreset_" + preset, PresetWords.TryGetValue(preset, out var known) ? known.Word : preset, "");
                button.SetMeta("preset", preset); button.Pressed += () => _press(host => _filter.Preset(host, preset)); Escapes(button); _presets.AddChild(button);
            }
        }
        foreach (OwnedButton button in _presets.GetChildren().OfType<OwnedButton>()) Can(button, not, PresetWords.TryGetValue(button.GetMeta("preset").AsString(), out var known) ? known.Tip : "Count this preset");
    }

    // The stored sentences: one press counts and applies.
    private void Stored(IReadOnlyList<SavedLayer> saved, string? not)
    {
        if (!saved.Select(one => one.Name).SequenceEqual(_stored.GetChildren().Select(one => one.GetMeta("stored").AsString())))
        {
            SessionWidgets.Clear(_stored);
            foreach (SavedLayer one in saved)
            {
                string name = one.Name;
                var button = new OwnedButton("FilterStored" + _stored.GetChildCount(), name, "") { ClipText = true, TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis, SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(96, 0) };
                button.SetMeta("stored", name); button.Pressed += () => _press(host => _filter.Show(host, name)); Escapes(button); _stored.AddChild(button);
            }
        }
        foreach (var (button, layer) in _stored.GetChildren().OfType<OwnedButton>().Zip(saved)) Can(button, not ?? RowWords.Plain(layer.Why), "Show the pieces of " + layer.Name);
    }

    private void Add(params Control[] rows) { foreach (Control row in rows) _rows.AddChild(row); }

    private static HFlowContainer Row(params Control[] controls)
    {
        var row = new HFlowContainer();
        foreach (Control control in controls) row.AddChild(control);
        return row;
    }

    private HFlowContainer Numbers(string of, params string[] sets)
    {
        var row = new HFlowContainer { Name = "FilterNumbers_" + of + "_" + sets[0] };
        foreach (string set in sets)
        {
            var number = new OwnedButton("FilterNumber_" + of + "_" + set, "", "", true) { Visible = false };
            number.Pressed += () => _press(host => _filter.Press(host, of, set)); _numbers[(of, set)] = number; row.AddChild(number);
        }
        return row;
    }

    private static Label Line(string name, string variation = "MicroLabel")
    {
        Label line = ChromeWidgets.Text("", variation);
        (line.Name, line.AutowrapMode, line.SizeFlagsHorizontal, line.MouseFilter) = (name, TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill, MouseFilterEnum.Pass);
        return line;
    }

    private static LineEdit Field(string name, string word) =>
        new PlainField { OwnWords = name == "FilterName", Name = name, PlaceholderText = word, TooltipText = word, FocusMode = FocusModeEnum.All, SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(96, 0) };
}
