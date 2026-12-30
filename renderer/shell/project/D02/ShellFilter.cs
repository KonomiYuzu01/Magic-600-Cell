using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// The panel of the solve's own filter (K2 P5): what the applied one shows and keeps, the ways to another one (a preset, the
/// two conditions, a saved one, its text), and the count that is applied. <see cref="SolveFilter"/> has the rules; this class
/// draws them and hands over what was pressed. The controls stand from the start and only change, so the keyboard's place is
/// kept. Tab goes through them, the arrows walk through the orbits, Enter in a field does what its button does, and Escape
/// takes back the question, then the marks, then the focus.
/// </summary>
internal sealed partial class ShellFilter : VBoxContainer
{
    // Words: what stands on the panel beside the numbers, the solver's own names and what the host says.
    private const string AllWord = "Show everything", EditWord = "Edit", OrbitWord = "Orbit", UnsolvedWord = "Unsolved", TurnedWord = "Misoriented",
        WorkingWord = "Working orbit", NearWord = "Near cell", AroundWord = "Layer around cell", CountWord = "Count", LoadWord = "Load", TextWord = "Expression", ApplyWord = "Apply",
        AgainWord = "Count again", NameWord = "Name", SaveWord = "Save", ReplaceWord = "Replace", KeepWord = "Keep it", MoreWord = "More pieces", RestWord = "Rest";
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
    private readonly Func<string> _way;
    private readonly OwnedChoice _orbit = new("FilterWorkingOrbit", "");
    private readonly ScrollContainer _scroll = new() { Name = "FilterScroll", FollowFocus = true, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
    private readonly VBoxContainer _rows = new() { Name = "FilterRows" };
    private readonly Label _applied = Line("FilterApplied", "CodeLabel"), _state = Line("FilterState"), _working = Line("FilterWorking"), _counted = Line("FilterCounted", "CodeLabel"),
        _question = Line("FilterQuestion"), _said = Line("FilterSaid"), _listed = Line("FilterListed");
    private readonly Dictionary<(string Of, string Set), OwnedButton> _numbers = new();
    private readonly HFlowContainer _presets = new() { Name = "FilterPresets" };
    private readonly OwnedButton _all = new("FilterAll", AllWord, ""), _edit = new("FilterEdit", EditWord, ""), _count = new("FilterCount", CountWord, ""),
        _load = new("FilterLoad", LoadWord, ""), _apply = new("FilterApply", ApplyWord, ""), _again = new("FilterAgain", AgainWord, ""), _save = new("FilterSave", SaveWord, ""),
        _replace = new("FilterReplace", ReplaceWord, "Put the applied focus layer in the place of the saved one"), _keep = new("FilterKeep", KeepWord, "Leave the saved focus layer as it is (Escape)"),
        _more = new("FilterMore", MoreWord, "Name the next pieces");
    private readonly OwnedChoice _saved = new("FilterSaved", "The saved focus layers");
    private readonly OwnedChoice _depth = new("FilterDepth", "How many faces to cross from the cell: L0 is the cell itself");
    private readonly OwnedButton _layer = new("FilterLayer", CountWord, "");
    private readonly OwnedChoice _rest = new("FilterRest", FilterRest.Tip);
    private readonly LineEdit _around = Field("FilterAround", AroundWord), _near = Field("FilterNear", NearWord), _text = Field("FilterText", TextWord), _name = Field("FilterName", NameWord);
    private readonly TextEdit _names = new() { Name = "FilterNames", Editable = false, CustomMinimumSize = new Vector2(0, 120), WrapMode = TextEdit.LineWrappingMode.Boundary };
    private readonly OrbitGrid _orbits;
    // The count that the Apply button stands at, as it was drawn last: a press applies this one or nothing.
    private string? _drawn;

    public ShellFilter(SolveFilter filter, Func<TokenSet> tokens, Action<Action<IFilterHost>> press, Action<int?> work, Func<string> rest, Action<string> setRest)
    {
        (_filter, _tokens, _press, _way, Name) = (filter, tokens, press, rest, "SolveFilter");
        foreach (string way in FilterRest.Words) _rest.AddItem(RestWord + " " + way);
        _rest.ItemSelected += at => setRest(FilterRest.Words[(int)at]);
        (SizeFlagsVertical, SizeFlagsHorizontal) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        _scroll.SizeFlagsVertical = SizeFlags.ExpandFill; _rows.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        _orbits = new OrbitGrid(orbit => { _filter.Choose(orbit); Refresh(); });
        AddChild(_scroll); _scroll.AddChild(_rows);
        // What is applied: its text, its numbers, and what shows although it is left out.
        Add(_applied, _state, Numbers("applied", "work", "reference", "left_out"), Numbers("applied", "protected", "preview", "blocked", "selected"), Row(_all, _edit, _rest), new HSeparator());
        // The ways to another one.
        Add(_presets, _orbits, Row(_working, _orbit), Row(_near, _count), Row(_around, _depth, _layer), Row(_saved, _load), _text, new HSeparator());
        // What was counted.
        Add(_counted, Numbers("count", "visible", "added", "removed", "matched", "work", "reference_only", "mandatory_overlays"), Row(_apply, _again), _said, Row(_name, _save), _question, Row(_replace, _keep), new HSeparator());
        Add(_listed, _names, _more);
        // The orbits by number: no orbit is put forward. None is no choice: an orbit is left by a switch to another one.
        for (int orbit = 0; orbit < SolveFilter.OrbitCount; orbit++) _orbit.AddItem(OrbitAtlas.Name(orbit));
        _working.SizeFlagsHorizontal = SizeFlags.ShrinkBegin; _working.AutowrapMode = TextServer.AutowrapMode.Off;
        // K2 gap package 5: the rail asks what the switch lets go and sends the row. The list shows the host's orbit all the while.
        _orbit.ItemSelected += at => { if (!ShellAdapters.Rail.Switch((int)at)) work((int)at); Refresh(); };
        _all.Pressed += () => _press(_filter.Everything);
        _edit.Pressed += () => { _filter.Edit(); Refresh(); _text.GrabFocus(); };
        _count.Pressed += () => _press(_filter.CountConditions);
        for (int steps = 0; steps < SolveFilter.Layers; steps++) _depth.AddItem("L" + steps);
        _depth.ItemSelected += steps => { _filter.SetDepth((int)steps); Refresh(); };
        _around.TextChanged += cell => { _filter.SetAround(cell); Refresh(); };
        _around.TextSubmitted += _ => _press(_filter.CountLayer);
        _layer.Pressed += () => _press(_filter.CountLayer);
        _load.Pressed += Load;
        _apply.Pressed += Apply;
        _again.Pressed += () => _press(_filter.Again);
        _save.Pressed += Save;
        _replace.Pressed += () => _press(host => _filter.Replace(host, true));
        _keep.Pressed += () => _press(host => _filter.Replace(host, false));
        _more.Pressed += () => _press(_filter.More);
        _near.TextChanged += cell => { _filter.SetNear(cell); Refresh(); };
        _near.TextSubmitted += _ => _press(_filter.CountConditions);
        _text.TextChanged += text => { _filter.SetText(text); Refresh(); };
        _text.TextSubmitted += _ => _press(_filter.CountText);
        _name.TextSubmitted += _ => Save();
        _saved.ItemSelected += _ => Refresh();
        Escapes(_rows);
        Refresh();
    }

    /// <summary>The field that the row filter.open goes to.</summary>
    public Control First => _text;

    /// <summary>The count that is on the screen, or null while the panel does not show one.</summary>
    public string? Drawn => IsVisibleInTree() ? _drawn : null;

    /// <summary>Applies the count that the button stands at.</summary>
    public void Apply()
    {
        if (_drawn is { } count) _press(host => _filter.Apply(host, count));
    }

    private void Save() => _press(host => _filter.Save(host, _name.Text));

    private string? Chosen => _saved.Selected >= 0 && _saved.Selected < _saved.ItemCount ? _saved.GetItemText(_saved.Selected) : null;

    private void Load()
    {
        if (Chosen is { } name) _press(host => _filter.Load(host, name));
    }

    /// <summary>Says what is so now.</summary>
    public void Refresh()
    {
        bool asked = _replace.HasFocus() || _keep.HasFocus();
        FilterState? now = _filter.Now;
        bool jumbled = now?.Jumble == true;
        string? closed = _filter.Closed ?? (_filter.Busy ? "It still works on the last press" : null);
        _applied.Text = jumbled ? "" : now?.Filter?.Text ?? ""; _applied.Visible = _applied.Text.Length > 0;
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
        Can(_all, closed ?? _filter.NoEverything, "Count and apply the focus layer of every piece"); Can(_edit, closed ?? _filter.NoEdit, "Write the applied focus layer into the line below");
        _rest.Select(FilterRest.Words.ToList().IndexOf(_way()));
        Presets(now?.Presets ?? Array.Empty<string>(), closed ?? _filter.NoPreset);
        _orbits.Show(_filter.Orbits);
        Say(_working, WorkingWord, "text.dim"); _orbit.Select(now?.WorkingOrbit ?? -1);
        if (jumbled) _orbit.Select(-1);
        Can(_orbit, closed, "The orbit that you work on. The focus layer's orbits stay");
        if (_near.Text != _filter.Near) _near.Text = _filter.Near;
        if (now == null && _name.Text.Length > 0) _name.Text = "";
        if (_text.Text != _filter.Text) _text.Text = _filter.Text;
        Can(_count, closed ?? _filter.NoConditions, "Count the pieces of the chosen orbits on the cells that share a face with this one, or of one condition alone (Enter in the field)");
        if (_around.Text != _filter.Around) _around.Text = _filter.Around;
        _depth.Select(_filter.Depth ?? -1);
        Can(_layer, closed ?? _filter.NoLayer, "Count the places of this layer, with the pieces that are in them now (Enter in the field). For the pieces whose home is there, type home_layer(C##, L#) as the expression");
        Names(now?.Saved.Select(one => one.Name).ToArray() ?? Array.Empty<string>()); _saved.Visible = _load.Visible = _saved.ItemCount > 0;
        Can(_load, closed ?? RowWords.Plain(_filter.NoLoad(Chosen)), "Count this saved focus layer");
        // The count, and the one button that applies it.
        _drawn = _filter.Applicable;
        Say(_counted, _filter.AskedText is { } counted ? counted + (_drawn != null || _filter.Counted is { Fresh: true } ? "" : _filter.Busy ? ": counting" : ": of an earlier state") : null, _drawn == null && !_filter.Busy ? "state.stale" : "text");
        Can(_apply, _drawn != null ? null : closed ?? "Count first", "Apply this count"); _again.Visible = _filter.Repeats; Can(_again, closed, "Count the same for the present state");
        Say(_said, _filter.Problem ?? _filter.Done, _filter.Problem != null ? "severity.error" : "text.dim");
        Can(_save, closed ?? _filter.NoSave, "Save the applied focus layer under this name (Enter in the field)");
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

    private void Names(IReadOnlyList<string> saved)
    {
        if (saved.SequenceEqual(Enumerable.Range(0, _saved.ItemCount).Select(at => _saved.GetItemText(at)))) return;
        string? chosen = Chosen; _saved.Clear();
        foreach (string name in saved) _saved.AddItem(name);
        if (chosen != null && saved.ToList().IndexOf(chosen) is >= 0 and var at) _saved.Select(at);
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

    // The orbits as toggles, by number. Tab comes to one of them and leaves the grid; the arrows walk from it.
    private sealed partial class OrbitGrid : HFlowContainer
    {
        private readonly OwnedButton[] toggles = new OwnedButton[SolveFilter.OrbitCount];
        private int at;

        public OrbitGrid(Action<int> press)
        {
            Name = "FilterOrbits";
            for (int orbit = 0; orbit < toggles.Length; orbit++)
            {
                int own = orbit;
                var toggle = toggles[orbit] = new OwnedButton("FilterOrbit" + orbit, OrbitAtlas.Name(orbit), "Take this orbit into the focus layer, or out of it. The working orbit stays (arrows: the next one)", true);
                toggle.FocusMode = orbit == 0 ? FocusModeEnum.All : FocusModeEnum.Click;
                toggle.Pressed += () => { Stand(own); press(own); };
                toggle.GuiInput += input => Walk(input); AddChild(toggle);
            }
        }

        public void Show(IReadOnlyCollection<int> chosen)
        {
            for (int orbit = 0; orbit < toggles.Length; orbit++) toggles[orbit].SetPressedNoSignal(chosen.Contains(orbit));
        }

        private void Stand(int orbit)
        {
            toggles[at].FocusMode = FocusModeEnum.Click; at = orbit; toggles[at].FocusMode = FocusModeEnum.All;
        }

        private void Walk(InputEvent input)
        {
            if (input is not InputEventKey { Pressed: true } key) return;
            int to = key.Keycode switch { Key.Left => at - 1, Key.Right => at + 1, Key.Up => Row(-1), Key.Down => Row(1), _ => -2 };
            if (to == -2) return;
            AcceptEvent();
            if (to < 0 || to >= toggles.Length) return;
            Stand(to); toggles[at].GrabFocus();
        }

        // The nearest toggle of the row above or below, as wide as the panel is now.
        private int Row(int way)
        {
            Vector2 own = toggles[at].Position;
            return Enumerable.Range(0, toggles.Length).Where(one => Math.Sign(toggles[one].Position.Y - own.Y) == way)
                .OrderBy(one => Math.Abs(toggles[one].Position.Y - own.Y)).ThenBy(one => Math.Abs(toggles[one].Position.X - own.X)).DefaultIfEmpty(at).First();
        }
    }
}
