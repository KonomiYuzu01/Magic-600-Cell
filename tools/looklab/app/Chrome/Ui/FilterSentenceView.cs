using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

/// <summary>The sentence of the Focus layer panel (<see cref="FilterSentence"/>): each word that can be another one is a button, and
/// the words that it can be stand below while it is pressed. A choice is counted at once, and the list stays, so nothing moves under
/// the pointer. What the panel does with the sentence stands between the two.</summary>
public sealed partial class FilterSentenceView : VBoxContainer
{
    private const int More = FilterSentence.AndWord, Rest = FilterSentence.RestWord;
    private readonly SolveFilter filter;
    private readonly Func<TokenSet> tokens;
    private readonly Action<Action<IFilterHost>> press;
    private readonly Func<string> rest;
    private readonly HFlowContainer line = new() { Name = "FilterSentence" }, states = new() { Name = "FilterStates" }, places = new() { Name = "FilterPlaces" },
        layers = new() { Name = "FilterLayers" }, ways = new() { Name = "FilterWays" };
    private readonly OwnedButton[] words = new OwnedButton[Rest + 1];
    private readonly OwnedButton and = new("FilterAnd", "and", "Add a condition that the pieces fit too", true), none = new("FilterAny", "", "", true),
        not = new("FilterNot", "not", "The condition that is chosen next is one that the pieces do not fit", true), several = new("FilterSeveral", "several", "Each orbit that is pressed joins the others or leaves them", true);
    private readonly Label number = ChromeWidgets.Text("");
    private readonly PlainField cell = new() { Name = "FilterCell", PlaceholderText = "Cell", TooltipText = "The cell of the place, as in C58 (Enter: the place that stands in the sentence, by this cell)", CustomMinimumSize = new Vector2(72, 0) };
    private readonly List<(OwnedButton Button, string Kind, int Layer)> conditions = new();
    private readonly List<OwnedButton> restWays = new();
    private readonly OrbitGrid orbits;
    // The word whose list stands open, or null.
    private int? open;

    public FilterSentenceView(SolveFilter filter, Func<TokenSet> tokens, Action<Action<IFilterHost>> press, Func<string> rest, Action<string> setRest, params Control[] between)
    {
        (this.filter, this.tokens, this.press, this.rest, Name) = (filter, tokens, press, rest, "FilterSentenceView");
        (string Before, string Name, string Tip)[] slots =
        {
            ("Show", "FilterWhich", "Which pieces"), ("pieces of", "FilterOf", "Of which orbits"), ("", "FilterWhere", "Where the pieces are"),
            ("", "FilterAnd1", "And what they fit too"), ("", "FilterAnd2", "And what they fit too"), ("", "FilterAnd3", "And what they fit too"), ("", "FilterAnd4", "And what they fit too"),
            (", the rest", "FilterRest", FilterRest.Tip),
        };
        for (int word = 0; word < slots.Length; word++)
        {
            int own = word;
            // The place for one more condition is the last of them.
            if (word == Rest) line.AddChild(and);
            if (slots[word].Before.Length > 0) line.AddChild(ChromeWidgets.Text(slots[word].Before));
            words[word] = new OwnedButton(slots[word].Name, "", slots[word].Tip, true); words[word].Pressed += () => Open(own); line.AddChild(words[word]);
        }
        line.AddChild(number); number.Name = "FilterPieces";
        and.Pressed += () => Open(More + filter.Sentence.More.Count);
        foreach (var (kind, said) in FilterCondition.States) Condition(states, kind, 0, said);
        foreach (var (kind, said) in FilterCondition.Places.Where(place => place.Kind != FilterCondition.InLayer)) Condition(places, kind, 0, said.Replace(" {0}", "", StringComparison.Ordinal));
        layers.AddChild(ChromeWidgets.Text("in layer", "MicroLabel"));
        for (int layer = 1; layer < SolveFilter.Layers; layer++) Condition(layers, FilterCondition.InLayer, layer, layer.ToString(CultureInfo.InvariantCulture));
        for (int way = 0; way < FilterRest.Words.Count; way++)
        {
            string word = FilterRest.Words[way]; var button = new OwnedButton("FilterWay_" + word, FilterRest.Says[way], FilterRest.Tip, true);
            button.Pressed += () => { setRest(word); Refresh(); }; restWays.Add(button); ways.AddChild(button);
        }
        orbits = new OrbitGrid(orbit => Choose(host => filter.Word(host, filter.Sentence.Of(orbit, several.ButtonPressed))));
        none.Pressed += () => { int word = open ?? 0; Choose(host => filter.Word(host, word == FilterSentence.OrbitsWord ? filter.Sentence with { Orbits = Array.Empty<int>() } : filter.Sentence.With(word, null))); if (Added(word)) and.GrabFocus(); };
        cell.TextChanged += filter.SetCell; cell.TextSubmitted += _ => Again();
        var choice = new HFlowContainer { Name = "FilterChoice" }; foreach (Control part in new Control[] { none, not, several, cell }) choice.AddChild(part);
        AddChild(line);
        foreach (Control part in between.Concat(new Control[] { choice, states, places, layers, orbits, ways })) AddChild(part);
        Refresh();
    }

    /// <summary>The first word, where the keyboard comes to.</summary>
    public Control First => words[0];

    /// <summary>Closes the open list. False: none was open.</summary>
    public bool Close()
    {
        if (open is not { } was) return false;
        open = null; Refresh(); (words[was].Visible ? words[was] : and).GrabFocus();
        return true;
    }

    /// <summary>A new sentence of one layer: its list stands open.</summary>
    public void Layer()
    {
        press(_ => filter.Anew());
        if (open == FilterSentence.WhereWord) open = null;
        Open(FilterSentence.WhereWord);
    }

    private void Open(int word)
    {
        if (open == word) { Close(); return; }
        (open, not.ButtonPressed) = (word, filter.Sentence.At(word)?.Not == true);
        if (word == FilterSentence.OrbitsWord) several.ButtonPressed = filter.Orbits.Count > 1;
        if (filter.Sentence.At(word) is { Place: true } place) { filter.SetCell(CapNaming.Cell(place.Cell)); }
        Refresh();
        Control to = word == Rest ? restWays[0] : word == FilterSentence.OrbitsWord ? orbits.Stand : Placed(word) && cell.Text.Length == 0 ? cell : none.Disabled ? conditions[0].Button : none;
        to.GrabFocus();
    }

    // The words that take a place, and those that take a state.
    private static bool Placed(int? word) => word is FilterSentence.WhereWord || Added(word);
    private static bool Added(int? word) => word is >= More and < Rest;

    private void Condition(HFlowContainer list, string kind, int layer, string said)
    {
        var button = new OwnedButton("FilterTo_" + kind + (layer > 0 ? layer.ToString(CultureInfo.InvariantCulture) : ""), said, layer > 0 ? $"As many faces from the cell: L{layer}, with the pieces that are there now" : "", true);
        button.Pressed += () => Choose(host =>
        {
            if (open is not { } word) return;
            if (FilterCondition.IsPlace(kind)) filter.Place(host, word, kind, layer, Added(word) && not.ButtonPressed);
            else filter.Word(host, filter.Sentence.With(word, new FilterCondition(kind, Not: Added(word) && not.ButtonPressed)));
        });
        conditions.Add((button, kind, layer)); list.AddChild(button);
    }

    // Enter at the cell: the place in the sentence is by this cell now.
    private void Again() => Choose(host =>
    {
        if (open is { } word && filter.Sentence.At(word) is { Place: true } place) filter.Place(host, word, place.Kind, place.Layer, place.Not); else filter.Refuse("Choose on, near or a layer for this cell");
    });

    private void Choose(Action<IFilterHost> act) { press(act); Refresh(); }

    public void Refresh()
    {
        FilterSentence said = filter.Sentence;
        if (Added(open) && open - More > said.More.Count) open = null;
        for (int word = 0; word < words.Length; word++)
        {
            words[word].Text = word == Rest ? rest() : (word >= More ? "and " : "") + said.Word(word); words[word].SetPressedNoSignal(open == word);
            words[word].Visible = !Added(word) && (said.Other == null || word is 0 or Rest) || said.At(word) != null;
        }
        and.Visible = said.More.Count < FilterSentence.MostAnds && said.Other == null; and.SetPressedNoSignal(Added(open) && said.At(open!.Value) == null);
        // Between the pieces and the orbits the sentence reads on only while it has these words.
        if (words[1].GetIndex() is > 0 and var at && line.GetChild(at - 1) is Label of) of.Visible = said.Other == null;
        number.Text = filter.Amount is { Length: > 0 } pieces ? "- " + pieces : "";
        number.AddThemeColorOverride("font_color", tokens().C(filter.Differs && filter.Applicable == null ? "state.stale" : "text"));
        // The line keeps the height that it had while a list is open below it.
        line.CustomMinimumSize = new Vector2(0, open == null ? 0 : Math.Max(line.CustomMinimumSize.Y, line.Size.Y));
        FilterCondition? own = open is { } now ? said.At(now) : null;
        bool nothing = open == FilterSentence.OrbitsWord ? said.Orbits.Count == 0 : own == null;
        (none.Visible, none.Disabled) = (open != null && open != Rest, Added(open) && nothing); none.SetPressedNoSignal(nothing && !Added(open));
        none.Text = Added(open) ? "take away" : open == FilterSentence.WhichWord ? "all" : open == FilterSentence.OrbitsWord ? "every orbit" : "anywhere";
        none.TooltipText = none.Disabled ? "Nothing is added yet" : Added(open) ? "The sentence without this condition" : "No condition at this word";
        not.Visible = Added(open); several.Visible = orbits.Visible = open == FilterSentence.OrbitsWord; cell.Visible = places.Visible = layers.Visible = Placed(open);
        states.Visible = open == FilterSentence.WhichWord || Added(open); ways.Visible = open == Rest;
        foreach (var (button, kind, layer) in conditions) button.SetPressedNoSignal(own is { } condition && condition.Kind == kind && condition.Layer == layer);
        for (int way = 0; way < restWays.Count; way++) restWays[way].SetPressedNoSignal(restWays[way].Text == rest());
        orbits.Show(said.Orbits);
        if (cell.Text != filter.Cell) cell.Text = filter.Cell;
    }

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
                var toggle = toggles[orbit] = new OwnedButton("FilterOrbit" + orbit, OrbitAtlas.Name(orbit), "The pieces of this orbit. The working orbit stays (arrows: the next one)", true);
                toggle.FocusMode = orbit == 0 ? FocusModeEnum.All : FocusModeEnum.Click;
                toggle.Pressed += () => { Go(own); press(own); };
                toggle.GuiInput += input => Walk(input); AddChild(toggle);
            }
        }

        public Control Stand => toggles[at];

        public void Show(IReadOnlyCollection<int> chosen)
        {
            for (int orbit = 0; orbit < toggles.Length; orbit++) toggles[orbit].SetPressedNoSignal(chosen.Contains(orbit));
        }

        private void Go(int orbit)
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
            Go(to); toggles[at].GrabFocus();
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
