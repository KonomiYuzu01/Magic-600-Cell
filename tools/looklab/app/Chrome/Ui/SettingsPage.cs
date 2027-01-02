using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Callbacks connecting SettingsPageView to the host window without coupling the view to shell internals.
public sealed record SettingsActions(
    Func<Appearance> Look,
    WindowSettings Window,
    LookHold Hold,
    Action<string, Action<Appearance>, bool, bool> EditLook,
    Func<string> ActiveStyle,
    Func<IReadOnlyList<string>> StyleIds,
    Action<string> SetStyle,
    Func<string, IReadOnlyDictionary<string, IReadOnlyList<string>>> OfferedSwaps,
    Action<bool> SetRerun,
    Action<bool> SetRerunPaused,
    Func<bool> Rerun,
    Func<bool?> HandOver,
    Action<bool> SetHandOver,
    Action<int> SetPinnedCap,
    Func<bool> ShowAllParts,
    Action<bool> SetShowAllParts,
    Action ForgetSecondWindow,
    Action<string> HearSound,
    Func<IReadOnlyList<SettingsLayoutItem>> Layouts,
    Func<string> CurrentLayout,
    Func<string, string> PaneTitle,
    Action<string> SelectLayout,
    Func<IReadOnlyList<OwnChange>> OwnChangesList,
    Action<string, string?> AskOwnChange,
    Action<string> CopySixCs,
    Action<string, string?> AskKeys,
    Func<Tuning?> TuningModel,
    Action<string, string?> RunTuning,
    Action OpenOwnChanges);

// P11.1 to P11.9, P11.49: the unified Settings page (Parts.Settings), replacing the old Appearance, Tuning and Key map docks.
// Areas stand in a column at the left; one searchable list stands at the right. '/' focuses search, Up/Down selects lines,
// Delete resets the chosen setting or takes back the chosen consent, and Escape clears search.
public sealed partial class SettingsPageView : VBoxContainer, IPartControl, IOwnKeys
{
    public const string NodeName = "SettingsPage", CopyName = "SettingsCopy", SearchName = "SettingsSearch", AreasName = "SettingsAreas", ListName = "SettingsList";
    public const string AllAreas = "All";

    private readonly SettingsPage page;
    private readonly SettingsActions actions;
    private readonly Func<TokenSet> tokens;
    private readonly Label titleLabel, copyLabel, noticeLabel, outsideLabel;
    private readonly PlainField searchField;
    private readonly VBoxContainer areasBox = new() { Name = AreasName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer listBox = new() { Name = ListName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly ScrollContainer areaScroll, listScroll;
    private readonly SplitContainer split = new() { Name = "SettingsSplit", SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private float line = 24;
    private bool narrow;
    private readonly BoxContainer head;
    // What the page scrolls in: the page itself is never narrower than its widest row.
    private ScrollContainer? room;

    // In a narrow dock the areas stand over the list, a few lines high, or the list would be a word wide.
    private void Lays()
    {
        float wide = room is { } seen && IsInstanceValid(seen) ? seen.Size.X : Size.X;
        bool was = narrow; narrow = wide > 0 && wide < line * 16; split.Vertical = head.Vertical = narrow;
        areaScroll.CustomMinimumSize = narrow ? new Vector2(0, line * 5) : new Vector2(line * 5, 0);
        areaScroll.SizeFlagsVertical = narrow ? SizeFlags.Fill : SizeFlags.ExpandFill;
        if (was != narrow && on) Callable.From(Refresh).CallDeferred();
    }
    private readonly Dictionary<string, Control> lineControls = new(StringComparer.Ordinal);
    private string? copy;
    private string? selectedArea;
    private bool on, due = true, advancedRoles, dragging;

    public SettingsPageView(SettingsPage page, SettingsActions actions, Func<TokenSet> tokens)
    {
        this.page = page;
        this.actions = actions;
        this.tokens = tokens;
        Name = NodeName;
        SizeFlagsHorizontal = SizeFlags.ExpandFill;
        SizeFlagsVertical = SizeFlags.ExpandFill;
        HelpTopics.Mark(this, "settings");

        head = new BoxContainer { Name = "SettingsHead" };
        titleLabel = ChromeWidgets.Text("Settings", "HeadingLabel");
        titleLabel.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        head.AddChild(titleLabel);

        searchField = new PlainField
        {
            Name = SearchName,
            PlaceholderText = "Search settings (/)",
            ClearButtonEnabled = true,
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
            AccessibilityName = "Search settings",
            TooltipText = "Find a setting by name or explanation (/)",
        };
        PlainField.Search(searchField);
        searchField.TextChanged += text =>
        {
            page.Query = text;
            RebuildList();
        };
        head.AddChild(searchField);
        AddChild(head);

        // P11.49: under the title stands whose settings these are in a practice copy.
        copyLabel = new Label
        {
            Name = CopyName,
            ThemeTypeVariation = "DimLabel",
            AutowrapMode = TextServer.AutowrapMode.WordSmart,
            Visible = false,
        };
        AddChild(copyLabel);

        noticeLabel = new Label
        {
            Name = "SettingsNotice",
            ThemeTypeVariation = "MicroLabel",
            AutowrapMode = TextServer.AutowrapMode.WordSmart,
            Visible = false,
        };
        AddChild(noticeLabel);

        outsideLabel = new Label
        {
            Name = "SettingsOutside",
            ThemeTypeVariation = "DimLabel",
            AutowrapMode = TextServer.AutowrapMode.WordSmart,
            Visible = false,
        };
        AddChild(outsideLabel);

        areaScroll = new ScrollContainer
        {
            Name = "SettingsAreaScroll",
            HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled,
            FollowFocus = true,
            SizeFlagsVertical = SizeFlags.ExpandFill,
        };
        areaScroll.AddChild(areasBox);
        split.AddChild(areaScroll);

        listScroll = new ScrollContainer
        {
            Name = "SettingsListScroll",
            HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled,
            FollowFocus = true,
            SizeFlagsVertical = SizeFlags.ExpandFill,
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
        };
        listScroll.AddChild(listBox);
        split.AddChild(listScroll);
        AddChild(split);
        Resized += Lays;
        TreeEntered += () =>
        {
            for (Node? up = GetParent(); up != null && room == null; up = up.GetParent()) room = up as ScrollContainer;
            if (room != null) room.Resized += Lays;
        };
        TreeExiting += () =>
        {
            if (room != null && IsInstanceValid(room)) room.Resized -= Lays;
            room = null;
        };

        page.Changed += OnModelChanged;
        PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what)
    {
        if (what == NotificationPredelete)
        {
            page.Changed -= OnModelChanged;
            PartStyles.Changed -= Dress;
        }
        else if (what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut)
        {
            actions.Hold.FocusLost();
        }
    }

    // P11.49: practice copy header line under title; null outside a copy.
    public string? Copy
    {
        get => copy;
        set
        {
            if (copy == value) return;
            copy = value;
            if (!IsInstanceValid(copyLabel)) return;
            copyLabel.Text = copy ?? "";
            copyLabel.Visible = !string.IsNullOrEmpty(copy);
        }
    }

    // IPartControl
    public Control Body => this;
    public string Id => Parts.Settings;
    public string Title => "Settings";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() => actions.Hold.End();
    public bool Home() => true;
    public bool On => on;

    public void Shown(bool now)
    {
        on = now;
        if (!now) actions.Hold.End();
        else if (due) Refresh();
    }

    public void MarkDirty()
    {
        due = true;
        if (on && !dragging && IsInstanceValid(this)) Refresh();
    }

    // Opens the page on the search field (id == null) or jumps straight to one setting's control.
    public void Reveal(string? settingId)
    {
        if (string.IsNullOrWhiteSpace(settingId))
        {
            Refresh();
            FocusSearch();
            return;
        }
        selectedArea = null;
        page.Area = null;
        if (searchField.Text.Length > 0)
        {
            searchField.Text = "";
            page.Query = "";
        }
        if (settingId.StartsWith("tuning.role.", StringComparison.Ordinal)) advancedRoles = true;
        Refresh();
        page.Choose(settingId);
        if (lineControls.TryGetValue(settingId, out Control? target) && IsInstanceValid(target))
        {
            Callable.From(() =>
            {
                if (!IsInstanceValid(target) || !target.IsVisibleInTree()) return;
                listScroll.EnsureControlVisible(target);
                target.GrabFocus();
            }).CallDeferred();
        }
        else FocusSearch();
    }

    // The window lays a page that it opens a step later, so the field is offered the keys until it is seen.
    public void FocusSearch() => FocusSearch(20);
    private void FocusSearch(int again) => Callable.From(() =>
    {
        if (!IsInstanceValid(this) || !IsInsideTree()) return;
        if (!searchField.IsVisibleInTree())
        {
            if (again > 0) GetTree().CreateTimer(.02).Timeout += () => FocusSearch(again - 1);
            return;
        }
        searchField.GrabFocus();
        searchField.CaretColumn = searchField.Text.Length;
    }).CallDeferred();

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is not InputEventKey { Pressed: true, Echo: false } key) return;
        Control? owner = GetViewport()?.GuiGetFocusOwner();
        bool inText = owner is LineEdit or TextEdit;

        // P11.1: '/' puts the caret into the search field.
        if (key.Keycode == Key.Slash && !key.CtrlPressed && !key.AltPressed && !inText)
        {
            FocusSearch();
            AcceptEvent();
            return;
        }
        if (key.Keycode == Key.Escape && searchField.Text.Length > 0)
        {
            searchField.Text = "";
            page.Query = "";
            RebuildList();
            AcceptEvent();
            return;
        }
        if (inText) return;
        if (key.Keycode is Key.Up or Key.Down)
        {
            MoveSelection(key.Keycode == Key.Up ? -1 : 1);
            AcceptEvent();
            return;
        }
        // P11.2 / P11.9: Delete sets the chosen setting back or takes back the chosen consent.
        if (key.Keycode == Key.Delete && page.Chosen != null)
        {
            page.Back(UserEvent.Click("settings"));
            Refresh();
            AcceptEvent();
        }
    }

    private void MoveSelection(int delta)
    {
        IReadOnlyList<SettingsLine> lines = page.Lines();
        if (lines.Count == 0) return;
        int at = page.Chosen == null ? -1 : lines.ToList().FindIndex(one => one.Id == page.Chosen);
        int next = at < 0 ? 0 : Math.Clamp(at + delta, 0, lines.Count - 1);
        page.Choose(lines[next].Id);
        if (lineControls.TryGetValue(lines[next].Id, out Control? target) && IsInstanceValid(target))
        {
            listScroll.EnsureControlVisible(target);
            target.GrabFocus();
        }
    }

    private void OnModelChanged()
    {
        if (!IsInstanceValid(this)) return;
        noticeLabel.Text = page.Line ?? "";
        noticeLabel.Visible = !string.IsNullOrEmpty(page.Line);
        UpdateOutside();
    }

    private void UpdateOutside()
    {
        string? note = page.Outside;
        outsideLabel.Text = note ?? "";
        outsideLabel.Visible = !string.IsNullOrEmpty(note);
    }

    private void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        int gap = PartStyles.Stands ? PartStyles.Now.Of(Parts.Settings).Gap : t.Px("space.1");
        AddThemeConstantOverride("separation", gap);
        areasBox.AddThemeConstantOverride("separation", gap);
        listBox.AddThemeConstantOverride("separation", gap);
        line = t.Px("control.height"); Lays();
        if (on) Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        due = false;
        string? focusedId = null;
        if (GetViewport()?.GuiGetFocusOwner() is { } focusOwner && listBox.IsAncestorOf(focusOwner))
        {
            foreach (var (id, ctrl) in lineControls)
                if (IsInstanceValid(ctrl) && (ctrl == focusOwner || ctrl.IsAncestorOf(focusOwner))) { focusedId = id; break; }
        }
        copyLabel.Text = copy ?? "";
        copyLabel.Visible = !string.IsNullOrEmpty(copy);
        RebuildAreas();
        RebuildList();
        if (focusedId != null && lineControls.TryGetValue(focusedId, out Control? restored) && IsInstanceValid(restored))
            restored.GrabFocus();
    }

    private IReadOnlyList<string> AreaOrder()
    {
        var areas = new List<string> { AllAreas };
        foreach (string area in page.Areas)
            if (!areas.Contains(area)) areas.Add(area);
        if (!areas.Contains(SettingsList.RoomsArea)) areas.Add(SettingsList.RoomsArea);
        if (!areas.Contains(SettingsList.OwnChangesArea)) areas.Add(SettingsList.OwnChangesArea);
        if (!areas.Contains(SettingsPage.ConsentArea)) areas.Add(SettingsPage.ConsentArea);
        return areas;
    }

    private void RebuildAreas()
    {
        SessionWidgets.Clear(areasBox);
        string? savedArea = page.Area;
        string savedQuery = page.Query;
        page.Area = null;
        page.Query = "";
        IReadOnlyList<SettingsLine> every = page.Lines();
        page.Area = savedArea;
        page.Query = savedQuery;

        foreach (string name in AreaOrder())
        {
            string? target = name == AllAreas ? null : name;
            int changed = target == null
                ? every.Count(one => one.Marked)
                : target == SettingsList.OwnChangesArea
                    ? actions.OwnChangesList().Count
                    : every.Count(one => one.Area == target && one.Marked);
            string label = changed > 0 ? $"{name} ({changed})" : name;
            var btn = new OwnedButton("Area_" + name.Replace(' ', '_'), label, "Show " + name, toggle: true)
            {
                Alignment = HorizontalAlignment.Left,
                SizeFlagsHorizontal = SizeFlags.ExpandFill,
                AccessibilityName = name,
            };
            btn.SetPressedNoSignal(selectedArea == target);
            btn.Pressed += () =>
            {
                selectedArea = target;
                page.Area = target is SettingsList.RoomsArea or SettingsList.OwnChangesArea ? null : target;
                RebuildAreas();
                RebuildList();
            };
            areasBox.AddChild(btn);
        }
    }

    private void RebuildList()
    {
        SessionWidgets.Clear(listBox);
        lineControls.Clear();
        TokenSet t = tokens();
        string[] words = WordSearch.Of(page.Query);

        if (selectedArea == SettingsList.RoomsArea)
        {
            AddRoomsSection(t, words);
            UpdateOutside();
            return;
        }
        if (selectedArea == SettingsList.OwnChangesArea)
        {
            AddOwnChangesSection(t, words);
            UpdateOutside();
            return;
        }
        if (selectedArea == SettingsPage.ConsentArea)
        {
            AddConsentsSection(t, page.Lines().Where(one => one.Consent != null).ToArray());
            UpdateOutside();
            return;
        }

        IReadOnlyList<SettingsLine> lines = page.Lines();
        var grouped = lines.GroupBy(one => one.Area, StringComparer.Ordinal).ToArray();
        foreach (IGrouping<string, SettingsLine> group in grouped)
        {
            if (group.Key == SettingsPage.ConsentArea)
            {
                AddConsentsSection(t, group.ToArray());
                continue;
            }
            listBox.AddChild(SectionHeading(group.Key));
            if (group.Key == SettingsList.TuningArea) AddTuningTools(t);

            bool hasRoles = false;
            foreach (SettingsLine line in group)
            {
                if (line.Setting is { } s && SettingsList.RoleOf(s) != null)
                {
                    if (!hasRoles)
                    {
                        hasRoles = true;
                        var advToggle = new CheckButton
                        {
                            Name = "SettingsAdvancedRoles",
                            Text = "Advanced colour roles",
                            ButtonPressed = advancedRoles || words.Length > 0,
                            FocusMode = FocusModeEnum.All,
                            AccessibilityName = "Advanced colour roles",
                            TooltipText = "Show individual colour role overrides with plain names",
                        };
                        advToggle.Toggled += state => { advancedRoles = state; RebuildList(); };
                        listBox.AddChild(advToggle);
                    }
                    if (!advancedRoles && words.Length == 0) continue;
                }
                AddSettingRow(line, t);
            }
        }

        // In "All" view (or when search matches room/layout/own changes terms), include Rooms & layouts and Own changes too.
        if (selectedArea == null)
        {
            if (words.Length == 0 || WordSearch.Has(words, SettingsList.RoomsArea, "rooms", "layouts", "arrangements", "picture"))
                AddRoomsSection(t, words);
            if (words.Length == 0 || WordSearch.Has(words, SettingsList.OwnChangesArea, "own", "changes", ".6cs", "clipboard"))
                AddOwnChangesSection(t, words);
            if (grouped.All(g => g.Key != SettingsPage.ConsentArea) && (words.Length == 0 || WordSearch.Has(words, SettingsPage.ConsentArea, "consents", "packages")))
                AddConsentsSection(t, Array.Empty<SettingsLine>());
        }

        if (listBox.GetChildCount() == 0)
            listBox.AddChild(ChromeWidgets.Text("No matching settings", "DimLabel", true));
        UpdateOutside();
    }

    private Control SectionHeading(string text)
    {
        var box = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        box.AddChild(new HSeparator());
        Label heading = ChromeWidgets.Text(text, "MicroLabel", true);
        heading.AccessibilityName = text + " section";
        box.AddChild(heading);
        return box;
    }

    private void AddSettingRow(SettingsLine line, TokenSet t)
    {
        if (line.Setting is not { } setting) return;
        var card = new PanelContainer
        {
            Name = "Row_" + setting.Id.Replace('.', '_'),
            ThemeTypeVariation = page.Chosen == line.Id ? "RowSelected" : "Row",
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
        };
        card.GuiInput += e =>
        {
            if (e is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left })
                page.Choose(line.Id);
        };

        var col = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        card.AddChild(col);

        var top = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        col.AddChild(top);

        // P11.2: mark beside each setting that is not at its default; pressing it sets that one setting back.
        if (line.Marked)
        {
            var mark = new OwnedButton("Mark_" + setting.Id.Replace('.', '_'), SettingsList.Mark,
                $"Set {setting.Label} back to default ({setting.Default}) (Delete)")
            {
                AccessibilityName = $"Reset {setting.Label} to default {setting.Default}",
            };
            if (PartStyles.Stands) mark.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Settings, "accent.line"));
            mark.Pressed += () =>
            {
                page.Choose(line.Id);
                page.Back(UserEvent.Click("settings"));
                Refresh();
            };
            top.AddChild(mark);
        }

        Label name = ChromeWidgets.Text(setting.Label, "", true);
        name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        name.TooltipText = setting.Explanation.Length > 0 ? setting.Explanation : setting.Label;
        top.AddChild(name);

        Control? editor = BuildControl(setting, t);
        BoxContainer acts = top;
        if (narrow) { acts = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; col.AddChild(acts); }
        if (editor != null)
        {
            if (narrow) editor.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            acts.AddChild(editor);
            lineControls[setting.Id] = editor;
        }

        // P11.3: "Hold to see the old look" on look settings; writes nothing while held, restores on release or focus loss.
        if (LookHold.IsLookSetting(setting.Id) && line.Marked)
        {
            var holdBtn = new OwnedButton("Hold_" + setting.Id.Replace('.', '_'), LookHold.Label,
                "Hold to draw the shipped value; release to return without writing anything")
            {
                AccessibilityName = $"{LookHold.Label} for {setting.Label}",
            };
            holdBtn.ButtonDown += () => actions.Hold.Begin(setting.Id);
            holdBtn.ButtonUp += () => actions.Hold.End();
            holdBtn.FocusExited += () => actions.Hold.End();
            acts.AddChild(holdBtn);
        }

        // Explanation + default text line (P11.1 & P11.2)
        string detailText = string.IsNullOrEmpty(setting.Explanation)
            ? line.Detail
            : $"{setting.Explanation} {line.Detail}.";
        Label detail = ChromeWidgets.Text(detailText, "DimLabel", true);
        col.AddChild(detail);

        // Live ramp strip for seed knobs (migrated from TuningPanel)
        if (setting.Id.StartsWith("tuning.knob.", StringComparison.Ordinal))
        {
            string knobId = setting.Id["tuning.knob.".Length..];
            var strip = new HBoxContainer { Name = "SettingsStrip_" + knobId, MouseFilter = MouseFilterEnum.Ignore };
            strip.AddThemeConstantOverride("separation", 1);
            strip.CustomMinimumSize = new Vector2(0, Math.Max(4, t.Px("space.2")));
            Appearance look = actions.Look();
            string rampName = knobId == "accentHue" ? "accent" : "neutral";
            IReadOnlyDictionary<string, double> knobMap = ThemeFamily.KnobIds.ToDictionary(k => k, look.Knob);
            for (int step = 0; step < ThemeFamily.Steps; step++)
            {
                Rgb rgb = look.Family.Step(rampName, step, knobMap).ToSrgb();
                strip.AddChild(new ColorRect
                {
                    Color = ChromeBody.Engine(rgb),
                    SizeFlagsHorizontal = SizeFlags.ExpandFill,
                    MouseFilter = MouseFilterEnum.Ignore,
                });
            }
            col.AddChild(strip);
        }

        listBox.AddChild(card);
    }

    private Control? BuildControl(Setting setting, TokenSet t)
    {
        Appearance look = actions.Look();
        string id = setting.Id;
        string activeStyle = actions.ActiveStyle();

        if (id == SettingsList.StyleSettingId)
        {
            string[] ids = actions.StyleIds().ToArray();
            return Choice(id, setting.Label, ids, ids.Select(SettingsList.StyleTitle).ToArray(), activeStyle, chosen =>
            {
                actions.SetStyle(chosen);
                Refresh();
            });
        }
        if (id.StartsWith(SettingsList.EffectPrefix, StringComparison.Ordinal))
        {
            string kind = id[SettingsList.EffectPrefix.Length..];
            int current = look.Effect(activeStyle, kind);
            var box = new HBoxContainer();
            var slider = new HSlider
            {
                Name = "Slider_" + kind,
                MinValue = Appearance.EffectMin,
                MaxValue = Appearance.EffectMax,
                Step = 5,
                Value = current,
                CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = setting.Label,
            };
            Label readout = ChromeWidgets.Text(current.ToString(CultureInfo.InvariantCulture) + "%", "DimLabel");
            slider.DragStarted += () => dragging = true;
            slider.ValueChanged += v =>
            {
                int pct = (int)Math.Round(v);
                readout.Text = pct.ToString(CultureInfo.InvariantCulture) + "%";
                if (!dragging) { actions.EditLook(id, a => a.SetEffect(activeStyle, kind, pct), false, true); Refresh(); }
            };
            slider.DragEnded += changed =>
            {
                dragging = false;
                if (!changed) { if (due) Refresh(); return; }
                int pct = (int)Math.Round(slider.Value);
                actions.EditLook(id, a => a.SetEffect(activeStyle, kind, pct), false, true);
                Refresh();
            };
            box.AddChild(slider);
            box.AddChild(readout);
            return box;
        }
        if (id.StartsWith(SettingsList.SwapPrefix, StringComparison.Ordinal))
        {
            string part = id[SettingsList.SwapPrefix.Length..];
            IReadOnlyList<string> offered = actions.OfferedSwaps(activeStyle).GetValueOrDefault(part) ?? Array.Empty<string>();
            string[] ids = offered.Prepend("").ToArray();
            string[] labels = offered.Select(SettingsList.StyleTitle).Prepend("Own").ToArray();
            string current = look.Swap(activeStyle, part) ?? "";
            return Choice(id, setting.Label, ids, labels, current, chosen =>
            {
                actions.EditLook(id, a => a.SetSwap(activeStyle, part, string.IsNullOrEmpty(chosen) ? null : chosen), true, false);
                Refresh();
            });
        }
        if (id == "appearance.theme")
        {
            string[] ids = look.Themes.Select(th => th.Id).ToArray();
            return Choice(id, setting.Label, ids, look.Themes.Select(th => th.Name).ToArray(), look.Theme, chosen =>
            {
                actions.EditLook(id, a => a.SetTheme(chosen), true, true);
                Refresh();
            });
        }
        if (id == "appearance.density")
        {
            string[] ids = look.System.Densities.ToArray();
            return Choice(id, setting.Label, ids, ids.Select(SettingsList.Title).ToArray(), look.Density, chosen =>
            {
                actions.EditLook(id, a => a.SetDensity(chosen), true, false);
                Refresh();
            });
        }
        if (id == "appearance.scale")
        {
            var box = new HBoxContainer();
            var slider = new HSlider
            {
                Name = "ScaleSlider",
                MinValue = 0.75,
                MaxValue = 2.0,
                Step = 0.05,
                Value = look.DisplayScale,
                CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Display scale",
            };
            Label readout = ChromeWidgets.Text(SettingsList.Scale(look.DisplayScale), "DimLabel");
            slider.DragStarted += () => dragging = true;
            slider.ValueChanged += v =>
            {
                readout.Text = SettingsList.Scale(v);
                if (!dragging) { actions.EditLook(id, a => a.SetDisplayScale(Math.Round(v, 2)), true, false); Refresh(); }
            };
            slider.DragEnded += changed =>
            {
                dragging = false;
                if (!changed) { if (due) Refresh(); return; }
                actions.EditLook(id, a => a.SetDisplayScale(Math.Round(slider.Value, 2)), true, false);
                Refresh();
            };
            box.AddChild(slider);
            box.AddChild(readout);
            foreach (var (presetId, presetLabel, presetScale) in WindowSettings.TypeScalePresets)
            {
                var pBtn = new OwnedButton("Scale_" + presetId.Replace("%", ""), presetLabel, "Set text size to " + presetLabel, toggle: true)
                {
                    AccessibilityName = "Text size " + presetLabel,
                };
                pBtn.SetPressedNoSignal(Math.Abs(look.DisplayScale - presetScale) < 0.01);
                double targetScale = presetScale;
                pBtn.Pressed += () =>
                {
                    actions.EditLook(id, a => a.SetDisplayScale(targetScale), true, false);
                    Refresh();
                };
                box.AddChild(pBtn);
            }
            return box;
        }
        if (id == "appearance.scene")
        {
            string[] ids = ThemeFamily.SceneLooks.ToArray();
            return Choice(id, setting.Label, ids, ids.Select(SettingsList.Title).ToArray(), look.SceneLook, chosen =>
            {
                actions.EditLook(id, a => a.SetSceneLook(chosen), false, true);
                Refresh();
            });
        }
        if (id == "appearance.checklist")
        {
            string[] ids = CheckList.Each.Select(when => when.ToString()).ToArray();
            return Choice(id, setting.Label, ids, CheckList.Each.Select(CheckList.Words).ToArray(), look.CheckList.ToString(), chosen =>
            {
                actions.EditLook(id, a => a.CheckList = Enum.Parse<CheckListOpens>(chosen), true, false);
                Refresh();
            });
        }
        if (id == SettingsList.NamesSettingId)
        {
            var box = new HBoxContainer();
            box.AddChild(Choice(id, setting.Label, ButtonNames.Modes.ToArray(), ButtonNames.ModeLabels.ToArray(), ButtonNames.Word(look.ButtonNames.Mode), chosen =>
            {
                actions.EditLook(id, a => a.ButtonNames.SetMode(chosen), true, false);
                Refresh();
            }));
            var again = new OwnedButton("SettingsButtonNamesReset", "Show them again", "Set every button's use count back to zero")
            {
                AccessibilityName = "Show button names again",
            };
            again.Pressed += () =>
            {
                actions.EditLook(id, a => a.ButtonNames.Reset(), true, false);
                Refresh();
            };
            box.AddChild(again);
            return box;
        }
        if (id == "motion.movements")
        {
            string[] ids = MovementWords.Each.Select(way => way.ToString()).ToArray();
            return Choice(id, setting.Label, ids, MovementWords.Each.Select(MovementWords.Of).ToArray(), look.Movements.ToString(), chosen =>
            {
                actions.EditLook(id, a => a.Movements = Enum.Parse<Movements>(chosen), true, false);
                Refresh();
            });
        }
        if (id == SettingsList.SoundLevelId)
        {
            var box = new HBoxContainer();
            var slider = new HSlider
            {
                Name = "SoundLevelSlider",
                MinValue = 0,
                MaxValue = SoundChoice.Loudest,
                Step = 1,
                Value = look.Sound.Level ?? SoundHear.DefaultLevel,
                CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Sound level",
            };
            Label readout = ChromeWidgets.Text(look.Sound.Level?.ToString(CultureInfo.InvariantCulture) ?? "as shipped", "DimLabel");
            slider.DragStarted += () => dragging = true;
            slider.ValueChanged += v =>
            {
                int level = (int)Math.Round(v);
                readout.Text = level.ToString(CultureInfo.InvariantCulture);
                if (!dragging) { actions.EditLook(id, a => a.Sound.Level = level, false, false); Refresh(); }
            };
            slider.DragEnded += changed =>
            {
                dragging = false;
                if (!changed) { if (due) Refresh(); return; }
                int level = (int)Math.Round(slider.Value);
                actions.EditLook(id, a => a.Sound.Level = level, false, false);
                Refresh();
            };
            box.AddChild(slider);
            box.AddChild(readout);
            return box;
        }
        // P11.5: per-sound cue switch + "Hear it" button
        if (id.StartsWith(SettingsList.SoundCuePrefix, StringComparison.Ordinal))
        {
            string cue = id[SettingsList.SoundCuePrefix.Length..];
            var box = new HBoxContainer();
            var sw = new CheckButton
            {
                Name = "Switch_" + cue.Replace('.', '_'),
                ButtonPressed = SettingsList.GetSwitch(look, id) == true,
                FocusMode = FocusModeEnum.All,
                AccessibilityName = setting.Label,
            };
            sw.Toggled += state =>
            {
                actions.EditLook(id, a => SettingsList.SetSwitch(a, id, state), false, false);
                Refresh();
            };
            var hear = new OwnedButton("Hear_" + cue.Replace('.', '_'), "Hear it", "Play this sound in the current style")
            {
                AccessibilityName = "Hear " + setting.Label,
            };
            hear.Pressed += () => actions.HearSound(cue);
            box.AddChild(sw);
            box.AddChild(hear);
            return box;
        }
        // Any Appearance boolean switch (contrast, character, rewards/marks, buttons, signs, reduced motion, sound.all)
        if (SettingsList.GetSwitch(look, id) is { } swValue)
        {
            var sw = new CheckButton
            {
                Name = "Switch_" + id.Replace('.', '_'),
                ButtonPressed = swValue,
                Disabled = SettingsList.SwitchDisabled(look, id),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = setting.Label,
            };
            bool rebuild = id is "appearance.character" or "appearance.rewards" or "appearance.buttons" or "appearance.signs" || id.StartsWith("appearance.rewards.", StringComparison.Ordinal);
            sw.Toggled += state =>
            {
                actions.EditLook(id, a => SettingsList.SetSwitch(a, id, state), rebuild, false);
                Refresh();
            };
            return sw;
        }
        // P11.4: write.rerun + pause all cells
        if (id == SettingsList.RerunSettingId)
        {
            var box = new HBoxContainer();
            var sw = new CheckButton
            {
                Name = "Switch_write_rerun",
                ButtonPressed = actions.Rerun(),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Re-run notebook cells",
            };
            sw.Toggled += state => { actions.SetRerun(state); Refresh(); };
            var pause = new OwnedButton("PauseAllCells", actions.Window.RerunPaused ? "Resume cells" : "Pause all cells",
                "Pause or resume automatic re-running for all notebook cells", toggle: true)
            {
                AccessibilityName = "Pause all notebook cells",
            };
            pause.SetPressedNoSignal(actions.Window.RerunPaused);
            pause.Pressed += () => { actions.SetRerunPaused(!actions.Window.RerunPaused); Refresh(); };
            box.AddChild(sw);
            box.AddChild(pause);
            return box;
        }
        // P11.4: hand-over sheet on/off
        if (id == SettingsList.HandOverSettingId)
        {
            bool? current = actions.HandOver();
            var sw = new CheckButton
            {
                Name = "Switch_solving_handover",
                ButtonPressed = current ?? true,
                Disabled = current == null,
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Hand-over sheet",
                TooltipText = current == null ? "Open a solve to change the hand-over sheet" : "Show the hand-over sheet after a finished orbit",
            };
            sw.Toggled += state => { actions.SetHandOver(state); Refresh(); };
            return sw;
        }
        // P11.4: pinned piece pages cap 1..8
        if (id == SettingsList.PinnedCapSettingId)
        {
            var spin = new SpinBox
            {
                Name = "PinnedCapSpin",
                MinValue = WindowSettings.MinPinnedCap,
                MaxValue = WindowSettings.MaxPinnedCap,
                Step = 1,
                Rounded = true,
                Value = actions.Window.PinnedCap,
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Pinned piece pages",
            };
            PlainField.Keep(spin.GetLineEdit());
            spin.ValueChanged += v =>
            {
                actions.SetPinnedCap(Math.Clamp((int)Math.Round(v), WindowSettings.MinPinnedCap, WindowSettings.MaxPinnedCap));
                Refresh();
            };
            return spin;
        }
        // P11.4: Show all parts
        if (id == SettingsList.ShowAllPartsSettingId)
        {
            var sw = new CheckButton
            {
                Name = "Switch_show_all_parts",
                ButtonPressed = actions.ShowAllParts(),
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Show all parts",
            };
            sw.Toggled += state => { actions.SetShowAllParts(state); Refresh(); };
            return sw;
        }
        // P11.4: Second window place with "Forget it"
        if (id == SettingsList.SecondPlaceSettingId)
        {
            var box = new HBoxContainer();
            bool hasPlace = !string.IsNullOrWhiteSpace(actions.Window.SecondWindowPlace);
            box.AddChild(ChromeWidgets.Text(hasPlace ? actions.Window.SecondWindowPlace! : SettingsList.None, "DimLabel"));
            var forget = new OwnedButton("ForgetSecondWindow", "Forget it",
                "Clear the remembered place of the second window (used by P12)")
            {
                Disabled = !hasPlace,
                AccessibilityName = "Forget place of the second window",
            };
            forget.Pressed += () => { actions.ForgetSecondWindow(); Refresh(); };
            box.AddChild(forget);
            return box;
        }
        // P11.4: review.summary
        if (id == SettingsList.SummarySetting)
        {
            var sw = new CheckButton
            {
                Name = "Switch_review_summary",
                ButtonPressed = actions.Window.ReviewSummary,
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "Summary first",
            };
            sw.Toggled += state => { actions.Window.ReviewSummary = state; Refresh(); };
            return sw;
        }
        // Keys settings (migrated from KeyMapPanel header)
        if (id == "keys.set")
        {
            var box = new HBoxContainer();
            var next = new OwnedButton("SettingsKeySet", setting.Value, "Switch to the next shipped key set")
            {
                AccessibilityName = "Key set " + setting.Value,
            };
            next.Pressed += () => { actions.AskKeys("keymap.preset.set", null); Refresh(); };
            var open = new OwnedButton("SettingsOpenKeyMap", "Open Key map", "Open the keyboard map")
            {
                AccessibilityName = "Open Key map",
            };
            open.Pressed += () => actions.AskKeys("help.open", HelpCatalog.Keys);
            box.AddChild(next);
            box.AddChild(open);
            return box;
        }
        if (id == "keys.disclosure")
        {
            var sw = new CheckButton
            {
                Name = "Switch_keys_disclosure",
                ButtonPressed = setting.Value == "on",
                FocusMode = FocusModeEnum.All,
                AccessibilityName = "New-key marks",
            };
            sw.Toggled += state => { actions.AskKeys(KeyDisclosure.Row, state ? "on" : "off"); Refresh(); };
            return sw;
        }
        if (id == "keys.own")
        {
            var reset = new OwnedButton("SettingsKeysOwnReset", setting.Value, KeyMapPanel.OwnHelp)
            {
                Disabled = setting.Value == SettingsList.None,
                AccessibilityName = "Own key bindings",
            };
            reset.Pressed += () => { actions.AskKeys("keymap.defaults", null); Refresh(); };
            return reset;
        }
        // Tuning seed knobs
        if (id.StartsWith("tuning.knob.", StringComparison.Ordinal))
        {
            string knobId = id["tuning.knob.".Length..];
            Knob knob = look.Family.Knobs[knobId];
            var box = new HBoxContainer();
            HSlider slider = AppearancePanel.KnobSlider(knobId, knob, look.Knob(knobId));
            slider.Name = "SettingsKnob_" + knobId;
            slider.CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0);
            slider.FocusMode = FocusModeEnum.All;
            slider.AccessibilityName = setting.Label;
            Label value = AppearancePanel.KnobValue(knob, look.Knob(knobId));
            slider.DragStarted += () => dragging = true;
            slider.ValueChanged += v =>
            {
                double clamped = Math.Clamp(v, knob.Min, knob.Max);
                actions.EditLook(id, a => a.SetKnob(knobId, clamped), false, false);
                value.Text = SettingsList.KnobText(knob, look.Knob(knobId));
            };
            slider.DragEnded += _ => { dragging = false; Refresh(); };
            box.AddChild(slider);
            box.AddChild(value);
            return box;
        }
        // Tuning role override (P11.8 plain name, OkLCH editor)
        if (SettingsList.RoleOf(setting) is { } role)
        {
            var box = new HBoxContainer();
            var field = new PlainField
            {
                Name = "RoleField_" + role.Replace('.', '_'),
                Text = look.Overrides.TryGetValue(role, out Oklch cur) ? SettingsList.RoleText(cur) : "",
                PlaceholderText = "L C h",
                CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0),
                AccessibilityName = setting.Label,
            };
            field.TextSubmitted += text =>
            {
                if (string.IsNullOrWhiteSpace(text)) actions.RunTuning("token.override.reset", role);
                else actions.RunTuning("token.override.set", role + "=" + text.Trim());
                Refresh();
            };
            box.AddChild(field);
            return box;
        }
        return ChromeWidgets.Text(setting.Value, "DimLabel");
    }

    private void AddTuningTools(TokenSet t)
    {
        if (actions.TuningModel() is not { } tuning) return;
        var row = new HFlowContainer { Name = "SettingsTuningTools", SizeFlagsHorizontal = SizeFlags.ExpandFill };
        void AddBtn(string name, string text, string tip, Action press, bool disabled = false)
        {
            var btn = new OwnedButton(name, text, tip) { Disabled = disabled, AccessibilityName = text };
            btn.Pressed += () => { press(); Refresh(); };
            row.AddChild(btn);
        }
        AddBtn("SettingsTuningResetKnobs", "Reset knobs", "Return this family's knobs to shipped values", () => actions.EditLook("tuning.reset", a => a.ResetKnobs(), true, false));
        AddBtn("SettingsTuningSetA", "Set A", "Store the live tuning in slot A", () => actions.RunTuning("tuning.slot.set", "A"));
        AddBtn("SettingsTuningSetB", "Set B", "Store the live tuning in slot B", () => actions.RunTuning("tuning.slot.set", "B"));
        AddBtn("SettingsTuningSwap", "Swap A/B", "Swap between slots A and B", () => actions.RunTuning("tuning.slot.swap", null));

        var holdSlot = new OwnedButton("SettingsTuningHoldSlot", "Hold other slot", "Hold to compare with the other tuning slot") { AccessibilityName = "Hold other slot" };
        holdSlot.ButtonDown += () => actions.RunTuning("tuning.compare.hold", "on");
        holdSlot.ButtonUp += () => actions.RunTuning("tuning.compare.hold", "off");
        holdSlot.FocusExited += () => { if (tuning.Holding) actions.RunTuning("tuning.compare.hold", "off"); };
        row.AddChild(holdSlot);

        if (tuning.Presets.Count > 0)
        {
            string[] ids = tuning.Presets.Select(p => p.Id).ToArray();
            string[] names = tuning.Presets.Select(p => p.Name).ToArray();
            string current = tuning.Preset ?? ids[0];
            row.AddChild(Choice("tuning.preset", "Tuning preset", ids, names, current, chosen => { actions.RunTuning("tuning.preset.apply", chosen); Refresh(); }));
        }
        AddBtn("SettingsTuningSavePreset", "Save preset", "Save tuning after contrast and vision checks", () => actions.RunTuning("tuning.preset.save", null));
        AddBtn("SettingsTuningExport", "Export difference", "Write the tuning's difference file", () => actions.RunTuning("tuning.diff.export", null));
        if (tuning.Pending) AddBtn("SettingsTuningRevert", "Revert", "Revert the pending live tuning change", () => actions.RunTuning("tuning.selector.revert", null));

        string[] sims = ColourMetric.Simulations.ToArray();
        row.AddChild(Choice("tuning.sim", "Vision simulation", sims, sims.Select(s => s == "contrast" ? "Contrast" : SettingsList.Title(s)).ToArray(), tuning.Simulation, chosen =>
        {
            tuning.HoldSimulation(chosen);
            tuning.ReleaseSimulation();
            Refresh();
        }));
        var simHold = new OwnedButton("SettingsTuningSimulate", "Hold to simulate", "Hold to preview under the chosen vision simulation") { AccessibilityName = "Hold to simulate vision" };
        simHold.ButtonDown += () => actions.RunTuning("tuning.simulate.hold", tuning.Simulation);
        simHold.ButtonUp += () => actions.RunTuning("tuning.simulate.hold", "off");
        simHold.FocusExited += () => { if (tuning.Simulating != null) actions.RunTuning("tuning.simulate.hold", "off"); };
        row.AddChild(simHold);
        listBox.AddChild(row);
    }

    // P11.6: Rooms and stored arrangements chosen from small schematic pictures drawn by LayoutPreviewSheet.
    private void AddRoomsSection(TokenSet t, string[] words)
    {
        listBox.AddChild(SectionHeading(SettingsList.RoomsArea));
        IReadOnlyList<SettingsLayoutItem> items = actions.Layouts();
        string current = actions.CurrentLayout();
        var grid = new HFlowContainer { Name = "SettingsLayoutGrid", SizeFlagsHorizontal = SizeFlags.ExpandFill };
        float miniHeight = t.Px("control.height") * 4;
        float cardWidth = t.Px("control.height") * 7;

        foreach (SettingsLayoutItem item in items)
        {
            if (words.Length > 0 && !WordSearch.Has(words, item.Name, item.IsRoom ? "room" : "stored layout arrangement", SettingsList.RoomsArea))
                continue;
            bool active = string.Equals(item.Id, current, StringComparison.OrdinalIgnoreCase);
            var card = new PanelContainer
            {
                Name = "LayoutCard_" + item.Id.Replace(' ', '_'),
                ThemeTypeVariation = active ? "RowSelected" : "Row",
                CustomMinimumSize = new Vector2(cardWidth, 0),
            };
            var box = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            card.AddChild(box);
            Control mini = LayoutPreviewSheet.Miniature(item.Boxes, actions.PaneTitle, tokens, height: miniHeight);
            mini.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            box.AddChild(mini);

            string caption = active ? item.Name + " (in use)" : item.Name;
            var pick = new OwnedButton("ChooseLayout_" + item.Id.Replace(' ', '_'), caption,
                item.IsRoom ? $"Switch to the {item.Name} room" : $"Use stored arrangement {item.Name}", toggle: true)
            {
                SizeFlagsHorizontal = SizeFlags.ExpandFill,
                AccessibilityName = caption,
            };
            pick.SetPressedNoSignal(active);
            string layoutId = item.Id;
            pick.Pressed += () => { actions.SelectLayout(layoutId); Refresh(); };
            box.AddChild(pick);
            grid.AddChild(card);
        }
        listBox.AddChild(grid);
    }

    // P11.7: Own changes embedded in Settings with "Copy as .6cs" on moved layouts.
    private void AddOwnChangesSection(TokenSet t, string[] words)
    {
        listBox.AddChild(SectionHeading(SettingsList.OwnChangesArea));
        var headerRow = new HBoxContainer();
        IReadOnlyList<OwnChange> changes = actions.OwnChangesList();
        headerRow.AddChild(ChromeWidgets.Text(changes.Count == 0 ? "No own changes" : OwnChanges.Count(changes.Count), "DimLabel", true));
        var openSheet = new OwnedButton("SettingsOpenOwnChanges", "Open sheet", OwnChanges.OpenHelp)
        {
            Disabled = changes.Count == 0,
            AccessibilityName = "Open own changes sheet",
        };
        openSheet.Pressed += () => actions.OpenOwnChanges();
        headerRow.AddChild(openSheet);
        listBox.AddChild(headerRow);

        foreach (OwnChange change in changes)
        {
            if (words.Length > 0 && !WordSearch.Has(words, change.Name, change.Now, change.Before, change.Note, SettingsList.OwnChangesArea, ".6cs"))
                continue;
            var row = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            Label info = ChromeWidgets.Text($"{change.Name}: {change.Now} (was {change.Before})" + (change.Note == null ? "" : " · " + change.Note), "", true);
            info.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            row.AddChild(info);

            if (OwnChanges.AsSixCs(change) is { } sixCs)
            {
                var copyBtn = new OwnedButton("SettingsCopySixCs_" + change.Place.Replace('.', '_'), OwnChanges.CopySixCs, OwnChanges.CopySixCsHelp)
                {
                    AccessibilityName = OwnChanges.CopySixCs + " for " + change.Name,
                };
                copyBtn.Pressed += () => actions.CopySixCs(sixCs);
                row.AddChild(copyBtn);
            }
            if (change.Waits)
            {
                var keepBtn = new OwnedButton("SettingsKeep_" + change.Place.Replace('.', '_'), OwnChanges.Keep, OwnChanges.KeepHelp)
                {
                    AccessibilityName = "Keep " + change.Name,
                };
                keepBtn.Pressed += () => { actions.AskOwnChange(OwnChanges.KeepRow, change.Place); Refresh(); };
                row.AddChild(keepBtn);
            }
            var backBtn = new OwnedButton("SettingsBack_" + change.Place.Replace('.', '_'), OwnChanges.Back, OwnChanges.BackHelp)
            {
                AccessibilityName = "Put back " + change.Name,
            };
            backBtn.Pressed += () => { actions.AskOwnChange(OwnChanges.BackRow, change.Place); Refresh(); };
            row.AddChild(backBtn);
            listBox.AddChild(row);
        }
    }

    // P11.9: "Packages of others" lists each active consent with "Take back".
    private void AddConsentsSection(TokenSet t, IReadOnlyList<SettingsLine> consents)
    {
        listBox.AddChild(SectionHeading(SettingsPage.ConsentArea));
        if (page.ConsentsNote is { } note)
        {
            listBox.AddChild(ChromeWidgets.Text(note, "DimLabel", true));
            return;
        }
        if (consents.Count == 0)
        {
            listBox.AddChild(ChromeWidgets.Text("No packages of others have active consent.", "DimLabel", true));
            return;
        }
        foreach (SettingsLine line in consents)
        {
            if (line.Consent is not { } consent) continue;
            var card = new PanelContainer
            {
                Name = "Consent_" + consent.Digest[..Math.Min(12, consent.Digest.Length)],
                ThemeTypeVariation = page.Chosen == line.Id ? "RowSelected" : "Row",
                SizeFlagsHorizontal = SizeFlags.ExpandFill,
            };
            card.GuiInput += e =>
            {
                if (e is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left })
                    page.Choose(line.Id);
            };
            var row = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            card.AddChild(row);
            var textCol = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            textCol.AddChild(ChromeWidgets.Text(line.Text, "", true));
            Label detail = ChromeWidgets.Text(line.Detail, "DimLabel", true);
            textCol.AddChild(detail);
            row.AddChild(textCol);

            var takeBack = new OwnedButton("TakeBack_" + consent.Digest[..Math.Min(12, consent.Digest.Length)],
                SettingsPage.TakeBack, "Withdraw consent so this package stops at once; nothing is deleted (Delete)")
            {
                AccessibilityName = "Take back consent for " + consent.Module,
            };
            takeBack.Pressed += () =>
            {
                page.Choose(line.Id);
                page.Back(UserEvent.Click("settings"));
                Refresh();
            };
            row.AddChild(takeBack);
            lineControls[line.Id] = takeBack;
            listBox.AddChild(card);
        }
    }

    private OwnedChoice Choice(string id, string label, string[] ids, string[] names, string current, Action<string> chosen)
    {
        var choice = new OwnedChoice("Choice_" + id.Replace('.', '_'), label)
        {
            FitToLongestItem = false,
            ClipText = true,
            AccessibilityName = label,
        };
        foreach (string name in names) choice.AddItem(name);
        int idx = Array.IndexOf(ids, current);
        if (idx >= 0) choice.Select(idx);
        choice.ItemSelected += index =>
        {
            int i = (int)index;
            if (i >= 0 && i < ids.Length) chosen(ids[i]);
        };
        return choice;
    }
}
