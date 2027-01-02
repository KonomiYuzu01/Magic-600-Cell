using System;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The appearance settings as a dock panel: theme family, density, display scale, high contrast, scene look and
// the family's tuning knobs (ADR-D01.35, ADR-D01.45, ADR-D01.49, ADR-D01.50). It edits an Appearance and
// reports what the host has to redo; it holds no colour or size of its own.
public sealed partial class AppearancePanel : ScrollContainer
{
    public Appearance Look { get; private set; }
    // rebuild: sizes, faces or the family changed; scene: the scene look to apply changed.
    public event Action<bool, bool>? Changed;
    public Label Issues { get; } = new() { ThemeTypeVariation = "MicroLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly VBoxContainer column = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    // ADR-D03.9 (A19): with the marks on, each control whose value differs from its default carries the mark, the
    // controls that had a row to themselves share it with their mark, and Rewards has its control here. The host gives
    // the family the window started with, where it follows the system. Off, the panel is as it was.
    public bool DefaultMarks { get => marks; set { if (marks == value) return; marks = value; Refresh(); } }
    public string? StartTheme { get; set; }
    private bool marks;
    // W4.9: whose settings these are, in a practice copy (CopyWords), under the panel's title; null elsewhere.
    public string? Copy { get => copy; set { if (copy == value) return; copy = value; Refresh(); } }
    private string? copy;
    public const string CopyName = "AppearanceCopy";
    public const string MarkPrefix = "Changed_";

    public AppearancePanel(Appearance look)
    {
        Look = look; Name = "AppearancePanel"; HorizontalScrollMode = ScrollMode.Disabled;
        var margin = new MarginContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; AddChild(margin);
        foreach (string side in new[] { "margin_left", "margin_right", "margin_top", "margin_bottom" }) margin.AddThemeConstantOverride(side, 8);
        margin.AddChild(column);
        Refresh();
    }

    public void Show(Appearance look) { Look = look; Refresh(); }

    // Every control of the panel goes through here; a refused value leaves the appearance as it was.
    public bool Edit(Action<Appearance> change, bool rebuild, bool scene)
    {
        try { change(Look); }
        catch (FormatException ex) { Issues.Text = ex.Message; return false; }
        if (rebuild) Refresh(); else { Report(); Mark(); }
        Safe.Raise(Changed, rebuild, scene);
        return true;
    }

    private void Report()
    {
        var issues = Look.Resolve().ContrastIssues();
        Issues.Text = issues.Count == 0 ? (Look.Tuned ? "Tuned. Every contrast pair passes." : "Shipped values. Every contrast pair passes.") : "Low contrast: " + string.Join("; ", issues);
    }

    internal static string Title(string id) => SettingsList.Title(id);

    // A control that has a row to itself; with the marks on it shares the row with its mark.
    private void Place(Control control)
    {
        if (!marks) { column.AddChild(control); return; }
        var row = new HBoxContainer(); control.SizeFlagsHorizontal = SizeFlags.ExpandFill; row.AddChild(control); column.AddChild(row);
    }

    // The mark beside a control whose value differs from its default; the tooltip says the default.
    internal static Label MarkOf(Setting setting, TokenSet tokens)
    {
        Label mark = ChromeWidgets.Text(SettingsList.Mark, "MicroLabel"); mark.Name = MarkPrefix + setting.Control;
        mark.TooltipText = setting.DefaultLine; mark.MouseFilter = MouseFilterEnum.Stop;
        mark.AddThemeColorOverride("font_color", tokens.C("accent.strong"));
        return mark;
    }

    // Draws the marks again: one beside each of this panel's controls whose setting differs.
    private void Mark()
    {
        if (!marks) return;
        foreach (Node old in column.FindChildren(MarkPrefix + "*", "Label", true, false)) { old.GetParent().RemoveChild(old); old.QueueFree(); }
        TokenSet tokens = Look.Resolve();
        foreach (Setting setting in SettingsList.Of(Look, null, false, StartTheme))
            if (setting.Differs && setting.Panel == SettingsList.AppearancePanel && column.FindChild(setting.Control, true, false) is Control control && control.GetParent() is HBoxContainer row)
                row.AddChild(MarkOf(setting, tokens));
        if (Look.ButtonNames.Mode != ButtonNameMode.UntilKnown && column.FindChild(SettingsList.ChoiceControl("Names of buttons"), true, false) is Control namesControl && namesControl.GetParent() is HBoxContainer namesRow)
            namesRow.AddChild(MarkOf(new Setting("appearance.names", SettingsList.AppearanceArea, "Names of buttons", SettingsList.AppearancePanel, SettingsList.ChoiceControl("Names of buttons"), ButtonNames.ModeLabels[Array.IndexOf(ButtonNames.Modes, ButtonNames.Word(Look.ButtonNames.Mode))], ButtonNames.ModeLabels[0]), tokens));
    }

    private Control Row(string label, Control control)
    {
        var row = new HBoxContainer();
        Label name = ChromeWidgets.Text(label, "DimLabel"); name.CustomMinimumSize = new Vector2(96, 0); row.AddChild(name);
        control.SizeFlagsHorizontal = SizeFlags.ExpandFill; row.AddChild(control);
        column.AddChild(row);
        return control;
    }

    private OptionButton Choice(string label, string[] ids, string[] names, string current, Action<string> chosen)
    {
        var choice = new OptionButton { Name = SettingsList.ChoiceControl(label), FitToLongestItem = false, ClipText = true };
        foreach (string name in names) choice.AddItem(name);
        choice.Select(Array.IndexOf(ids, current));
        choice.ItemSelected += index => chosen(ids[(int)index]);
        Row(label, choice);
        return choice;
    }

    private void Refresh()
    {
        foreach (Node child in column.GetChildren()) { column.RemoveChild(child); if (child != Issues) child.QueueFree(); }
        if (copy != null) column.AddChild(new Label { Name = CopyName, Text = copy, ThemeTypeVariation = "DimLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart });
        string[] families = Look.Themes.Select(t => t.Id).ToArray();
        Choice("Theme", families, Look.Themes.Select(t => t.Name).ToArray(), Look.Theme, id => Edit(a => a.SetTheme(id), true, true));
        string[] densities = Look.Resolve().System.Densities.ToArray();
        Choice("Density", densities, densities.Select(Title).ToArray(), Look.Density, id => Edit(a => a.SetDensity(id), true, false));
        var scale = new HSlider { Name = "ScaleSlider", MinValue = .75, MaxValue = 2, Step = .25, Value = Look.DisplayScale, TickCount = 6, TicksOnBorders = true };
        Label scaleValue = ChromeWidgets.Text(Look.DisplayScale.ToString("0.00", CultureInfo.InvariantCulture) + "x", "DimLabel");
        scale.ValueChanged += v => scaleValue.Text = v.ToString("0.00", CultureInfo.InvariantCulture) + "x";
        // The frame is rebuilt at the new scale when the drag ends, not under the pointer.
        scale.DragEnded += changed => { if (changed) Edit(a => a.SetDisplayScale(scale.Value), true, false); };
        Row("Display scale", scale); scale.GetParent().AddChild(scaleValue);
        var contrast = new CheckButton { Name = "HighContrast", Text = "High contrast", ButtonPressed = Look.HighContrast };
        contrast.Toggled += on => Edit(a => a.HighContrast = on, false, false);
        Place(contrast);
        var character = new CheckButton { Name = "OtherCharacter", Text = Look.Family.Character == "lines" ? "Draw with tone steps" : "Draw with lines", ButtonPressed = Look.OtherCharacter,
            TooltipText = "The comparison character: this family drawn the other family's way" };
        character.Toggled += on => Edit(a => a.OtherCharacter = on, true, false);
        Place(character);
        var reduced = new CheckButton { Name = "ReducedMotion", Text = "Reduced motion", ButtonPressed = Look.ReducedMotion, TooltipText = "Every motion shows its static equivalent at once" };
        reduced.Toggled += on => Edit(a => a.ReducedMotion = on, false, false);
        Place(reduced);
        Choice(MovementWords.Setting, MovementWords.Each.Select(way => way.ToString()).ToArray(), MovementWords.Each.Select(MovementWords.Of).ToArray(), Look.Movements.ToString(), id => Edit(a => a.Movements = Enum.Parse<Movements>(id), true, false));
        Choice("Names of buttons", ButtonNames.Modes, ButtonNames.ModeLabels, ButtonNames.Word(Look.ButtonNames.Mode), id => Edit(a => a.ButtonNames.SetMode(id), true, false));
        Button showAgain = ChromeWidgets.Tool("Show them again", "Set every button's use count back to zero so its short name shows again");
        showAgain.Name = "ButtonNamesReset"; showAgain.FocusMode = FocusModeEnum.All;
        showAgain.Pressed += () => Edit(a => a.ButtonNames.Reset(), true, false);
        Place(showAgain);
        if (marks)
        {
            // K2 SM-01: one switch for all the small marks and one for each occasion; the row reward.set sets the same.
            var rewards = new CheckButton { Name = SettingsList.RewardsControl, Text = "Rewards", ButtonPressed = Look.Rewards, TooltipText = "A completion's moment is drawn; off, its place stays" };
            rewards.Toggled += on => Edit(a => a.Rewards = on, true, false);
            Place(rewards);
            foreach (var (occasion, label) in Occasions.Each)
            {
                var mark = new CheckButton { Name = SettingsList.MarkControl(occasion), Text = "    " + label, ButtonPressed = Look.MarkOn(occasion), Disabled = !Look.Rewards, TooltipText = "The small mark of this moment; the history keeps its entry" };
                mark.Toggled += on => Edit(a => a.SetMark(occasion, on), true, false);
                Place(mark);
            }
            var buttons = new CheckButton { Name = SettingsList.ButtonsControl, Text = "Buttons beside a piece", ButtonPressed = Look.PieceButtons, TooltipText = "Turn, target, follow, pin and protect stand beside the selected piece" };
            buttons.Toggled += on => Edit(a => a.PieceButtons = on, true, false);
            Place(buttons);
            var signs = new CheckButton { Name = SettingsList.SignsControl, Text = EdgeSigns.Setting, ButtonPressed = Look.EdgeSigns, TooltipText = "A marked piece that a view does not show has an arrow at its edge, with its cell and how many cells away that is" };
            signs.Toggled += on => Edit(a => a.EdgeSigns = on, true, false);
            Place(signs);
            Choice(SettingsList.CheckListLabel, CheckList.Each.Select(when => when.ToString()).ToArray(), CheckList.Each.Select(CheckList.Words).ToArray(), Look.CheckList.ToString(), id => Edit(a => a.CheckList = Enum.Parse<CheckListOpens>(id), true, false));
        }
        string[] looks = ThemeFamily.SceneLooks.ToArray();
        Choice("Scene look", looks, looks.Select(Title).ToArray(), Look.SceneLook, id => Edit(a => a.SetSceneLook(id), false, true));
        column.AddChild(new HSeparator());
        var head = new HBoxContainer(); column.AddChild(head);
        Label title = ChromeWidgets.Text("TUNE " + Look.Family.Name.ToUpperInvariant(), "MicroLabel"); title.SizeFlagsHorizontal = SizeFlags.ExpandFill; head.AddChild(title);
        Button reset = ChromeWidgets.Tool("Reset", "Return this family's knobs to their shipped values"); reset.Name = "KnobReset";
        reset.Pressed += () => Edit(a => a.ResetKnobs(), true, false); head.AddChild(reset);
        foreach (string id in ThemeFamily.KnobIds)
        {
            Knob knob = Look.Family.Knobs[id];
            HSlider slider = KnobSlider(id, knob, Look.Knob(id)); slider.Name = id + "Knob";
            Label value = KnobValue(knob, Look.Knob(id));
            // A knob moves colours only, so the frame is recoloured in place while it is dragged.
            slider.ValueChanged += v => { if (Edit(a => a.SetKnob(id, Math.Clamp(v, knob.Min, knob.Max)), false, false)) value.Text = KnobText(knob, Look.Knob(id)); };
            Row(Title(id), slider); slider.GetParent().AddChild(value);
        }
        column.AddChild(Issues);
        Report();
        Mark();
    }

    // One seed knob's slider and its value, shared with the tuning panel (ADR-D01.50, ADR-D02.47).
    internal static string KnobText(Knob knob, double value) => SettingsList.KnobText(knob, value);

    internal static HSlider KnobSlider(string id, Knob knob, double value) => new()
    {
        MinValue = knob.Min, MaxValue = knob.Max, Step = (knob.Max - knob.Min) / 240, Value = value,
        TooltipText = $"{Title(id)}: {knob.Min.ToString(CultureInfo.InvariantCulture)} to {knob.Max.ToString(CultureInfo.InvariantCulture)}, shipped {knob.Default.ToString(CultureInfo.InvariantCulture)}",
    };

    internal static Label KnobValue(Knob knob, double value)
    {
        Label label = ChromeWidgets.Text(KnobText(knob, value), "DimLabel"); label.CustomMinimumSize = new Vector2(44, 0);
        label.HorizontalAlignment = HorizontalAlignment.Right;
        return label;
    }
}
