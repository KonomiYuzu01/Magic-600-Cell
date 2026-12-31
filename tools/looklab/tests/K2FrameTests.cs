using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// The owner's answers of 31 December 2026 in the window's frame: Q1.4 (the band of special states), Q2.2 (the pane that has the keyboard
// and the row of key caps) and Q2.1 (the drawer of a side panel). What only the controls can show runs in Live/K2FrameUi.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FrameTests() => new (string, Action)[]
    {
        (nameof(K2FrameTheBandHasOnlyWhatIsOn), K2FrameTheBandHasOnlyWhatIsOn), (nameof(K2FrameEachStateHasItsWayOut), K2FrameEachStateHasItsWayOut),
        (nameof(K2FrameTheTwoWaysOfJumbleReadApart), K2FrameTheTwoWaysOfJumbleReadApart), (nameof(K2FrameTheBandSaysTheStep), K2FrameTheBandSaysTheStep),
        (nameof(K2FrameThePointerTakesNoKeys), K2FrameThePointerTakesNoKeys), (nameof(K2FrameARailCellKeepsTheChoice), K2FrameARailCellKeepsTheChoice),
        (nameof(K2FrameTheRowIsFewAndTheFirstFirst), K2FrameTheRowIsFewAndTheFirstFirst), (nameof(K2FrameTheRowFollowsTheHeldKeys), K2FrameTheRowFollowsTheHeldKeys),
        (nameof(K2FrameTheRowSaysOnlyWhatAKeyDoes), K2FrameTheRowSaysOnlyWhatAKeyDoes), (nameof(K2FrameTheRowNamesTheTurningKeys), K2FrameTheRowNamesTheTurningKeys),
        (nameof(K2FrameTheRowNeverCutsAWord), K2FrameTheRowNeverCutsAWord),
        (nameof(K2FrameADrawerCanBeRead), K2FrameADrawerCanBeRead), (nameof(K2FrameADrawerGoesAndTheLayoutStays), K2FrameADrawerGoesAndTheLayoutStays),
        (nameof(K2FrameWidthsAreOfAWorkspaceAndAPanel), K2FrameWidthsAreOfAWorkspaceAndAPanel), (nameof(K2FrameWidthsAndPinsComeBack), K2FrameWidthsAndPinsComeBack),
        (nameof(K2FrameADamagedWidthIsNoWidth), K2FrameADamagedWidthIsNoWidth),
        (nameof(K2FrameOneDrawerAtATime), K2FrameOneDrawerAtATime), (nameof(K2FrameAPinnedPanelComesBack), K2FrameAPinnedPanelComesBack),
        (nameof(K2FrameAPanelPinnedAsADrawerComesBack), K2FrameAPanelPinnedAsADrawerComesBack),
        (nameof(K2FrameEscPutsTheDrawerAwayFirst), K2FrameEscPutsTheDrawerAwayFirst), (nameof(K2FrameTheChoiceOutlivesADrawer), K2FrameTheChoiceOutlivesADrawer),
    };

    // ----- Q1.4 -----

    // Never: a band without a state, a state said twice, or one that stays after its end.
    private static void K2FrameTheBandHasOnlyWhatIsOn()
    {
        var band = new StateBand(); int told = 0; band.Changed += () => told++;
        band.Say(Special.Recording, StateBand.Recording(false)); band.Say(Special.Filter, StateBand.Filter(null)); band.Say(Special.Drawing, StateBand.Drawing(null));
        Equal((band.Shown.Count, told), (0, 0), "nothing is special, and the band has something");
        band.Say(Special.Past, StateBand.Past(true, "After step 3 of 9")); band.Say(Special.SafeMode, StateBand.SafeMode(true, "Safe mode: your own changes are off")); band.Say(Special.Practice, StateBand.Practice(true, false, true).State);
        Sequence(band.Shown.Select(state => state.Id), new[] { Special.SafeMode, Special.Practice, Special.Past }, "the order is not the same each time");
        Equal(told, 3); band.Say(Special.Practice, StateBand.Practice(true, false, true).State); Equal(told, 3, "the band is drawn again for nothing");
        band.Say(Special.Past, StateBand.Past(true, "After step 4 of 9")); Equal((told, band.Shown[^1].Words), (4, "The past: after step 4 of 9"));
        band.Say(Special.Practice, null); band.Say(Special.Practice, null); Check(!band.Has(Special.Practice) && told == 5, "the copy was left and the band still says it");
    }

    // Never: a state with no way out, or a button that ends another one.
    private static void K2FrameEachStateHasItsWayOut()
    {
        var jumble = new JumbleState(true, false, null, 5, JumbleSessionKind.Solving);
        var all = new[]
        {
            StateBand.SafeMode(true, "Safe mode: your own changes are off"), StateBand.Practice(true, true, false).State, StateBand.Recording(true), StateBand.Jumble(jumble), StateBand.Explore(true),
            StateBand.Filter(("Filter: 30 pieces", "severity.warning", "more")), StateBand.Past(true, "After step 3 of 9"), StateBand.Unread(true, "Preview not readable", "more", "severity.error"), StateBand.Drawing("the state changed"),
        }.Select(state => state!).ToArray();
        Sequence(all.Select(state => state.Id), Enum.GetValues<Special>(), "a state has no words");
        TokenSet tokens = SettingsLook().Resolve();
        foreach (BandState state in all) { Check(state.Words.Length > 0 && state.Exit.Length > 0, state.Id + " has no words or no way out"); Check(tokens.Colours.ContainsKey(state.Colour), state.Id + ": no colour " + state.Colour); }
        Equal(all.Select(state => state.Exit).Distinct().Count(), all.Length, "two buttons say the same");
        var band = new StateBand(); var left = new List<Special>(); foreach (BandState state in all) band.Say(state.Id, state, () => { left.Add(state.Id); band.Say(state.Id, null); });
        foreach (BandState state in all) { Check(band.Leave(state.Id), "the button does nothing"); Check(!band.Leave(state.Id), "a second press runs again"); }
        Sequence(left, all.Select(state => state.Id));
        // The way back from a practice copy is the one of the window that it is open in.
        Equal((StateBand.Practice(true, true, false).Row, StateBand.Practice(true, false, true).Row, StateBand.Practice(true, false, false).Row), ("app.exit", "session.practice", "session.resume"));
    }

    // B-25: on the lattice and off it were one word apart.
    private static void K2FrameTheTwoWaysOfJumbleReadApart()
    {
        string Words(bool lattice) => StateBand.Jumble(new JumbleState(true, lattice, null, 5, JumbleSessionKind.Solving))!.Words;
        string[] on = Words(true).Split(' '), off = Words(false).Split(' ');
        Check(off.Except(on).Count() > 1 && on.Except(off).Count() > 1, $"\"{Words(true)}\" and \"{Words(false)}\" are read as one");
        Equal(StateBand.Jumble(JumbleState.Off(5)), null);
    }

    private static void K2FrameTheBandSaysTheStep()
    {
        Equal(StateBand.Past(true, "After step 12 of 30")!.Words, "The past: after step 12 of 30"); Equal(StateBand.Past(false, "After step 12 of 30"), null);
    }

    // ----- Q2.2 -----

    private static string? K2FrameSays(Keymap keys, ViewChoice views, string key) => keys.Resolve(key, Keymap.Chain(null, ViewChoice.Context(views.Chosen)))?.Command;

    // Never: a key that goes to the view under the pointer.
    private static void K2FrameThePointerTakesNoKeys()
    {
        Keymap keys = K2Keys(K2KeysRegistry()); var views = new ViewChoice(); views.Take(ViewChoice.Global);
        Equal((K2FrameSays(keys, views, "L"), K2FrameSays(keys, views, "G")), ("view.local", null)); views.Take(ViewChoice.Local);
        Equal((K2FrameSays(keys, views, "L"), K2FrameSays(keys, views, "G")), (null, "view.global"));
        views.End(); Equal(keys.Resolve("R", Keymap.Chain(null, ViewChoice.Context(views.Chosen))), null, "a letter runs with no view chosen");
        // No file that routes a key asks where the pointer is.
        foreach (string file in new[] { "app/Chrome/Ui/ChromeFrame.cs", "app/Chrome/Model/Commands.cs", "app/Chrome/Model/InputRoutes.cs" })
            Check(!Read(file).Contains("HoveredView", StringComparison.Ordinal) && !Read(file).Contains("focusedContext", StringComparison.Ordinal), file + " routes a key by the pointer");
    }

    private static void K2FrameARailCellKeepsTheChoice()
    {
        Check(InputRoutes.PressKeepsChoice(railCell: true, band: false), "a click on an orbit takes the choice from the view"); Check(InputRoutes.PressKeepsChoice(railCell: false, band: true), "a button of the band takes the choice");
        Check(!InputRoutes.PressKeepsChoice(railCell: false, band: false), "a click on another panel leaves the keys in the view");
    }

    private static readonly string[] K2FrameGlobal = { "global-view", Keymap.Global };
    private static IReadOnlyList<KeyHint> K2FrameRow(string[] contexts, bool waits = false, bool ctrl = false, bool shift = false, string[]? turns = null, Func<Binding, bool>? can = null) =>
        KeyRow.Of(K2Keys(K2KeysRegistry()), contexts, waits, ctrl, false, shift, turns, can);

    private static void K2FrameTheRowIsFewAndTheFirstFirst()
    {
        var row = K2FrameRow(K2FrameGlobal); Check(row.Count is >= 5 and <= KeyRow.Most, $"the row has {row.Count} keys");
        Equal((row[0].Keys, row[0].Words), ("Ctrl+Enter", "commit"), "the most useful key is not the first"); Equal(row[^1].Words, KeyRow.AllKeys, "the way to every key has no place");
        Equal(row.Select(hint => hint.Keys).Distinct().Count(), row.Count, "a key is there twice"); Check(row.All(hint => hint.Words.Length is > 0 and <= 24), "a sentence in the row");
        // While a preview waits, its own keys come first.
        var preview = K2FrameRow(new[] { "preview", "global-view", Keymap.Global }); Equal((preview[1].Keys, preview[1].Words), ("Escape", "cancel the preview"));
    }

    private static void K2FrameTheRowFollowsTheHeldKeys()
    {
        var plain = K2FrameRow(K2FrameGlobal); var ctrl = K2FrameRow(K2FrameGlobal, ctrl: true); var shift = K2FrameRow(K2FrameGlobal, shift: true);
        Check(ctrl.SkipLast(1).All(hint => hint.Keys.StartsWith("Ctrl+", StringComparison.Ordinal)) && ctrl.Count > 2, "with Ctrl held: " + string.Join(", ", ctrl.Select(hint => hint.Keys)));
        Check(shift.SkipLast(1).All(hint => hint.Keys.StartsWith("Shift+", StringComparison.Ordinal)), "with Shift held: " + string.Join(", ", shift.Select(hint => hint.Keys))); Check(!plain.SequenceEqual(ctrl) && !plain.SequenceEqual(shift), "the row does not change");
        // Another pane, another row.
        bool OfAView(Binding binding) => binding.Command.StartsWith("view.", StringComparison.Ordinal); var local = K2FrameRow(new[] { "local-view", Keymap.Global }, can: OfAView);
        var global = K2FrameRow(K2FrameGlobal, can: OfAView);
        Check(global.All(hint => hint.Keys != "G") && local.Contains(new KeyHint("G", "choose Global")), "Local says what Global does: " + string.Join(", ", local) + " / " + string.Join(", ", global));
        Check(global.Contains(new KeyHint("R", "reset the view")) && local.Contains(new KeyHint("R", "reset the view")), "R resets the view that is chosen, in both");
    }

    // Never: a cap for a key that does nothing now.
    private static void K2FrameTheRowSaysOnlyWhatAKeyDoes()
    {
        var waits = K2FrameRow(new[] { Keymap.Global }, waits: true); Check(waits.All(hint => !InputRoutes.Single(hint.Keys)), "a letter that waits for a view: " + string.Join(", ", waits.Select(hint => hint.Keys)));
        Sequence(waits.Take(2).Select(hint => hint.Words), new[] { "choose Global", "choose Local" }, "with no view chosen the row does not say how to choose one");
        var refused = K2FrameRow(K2FrameGlobal, can: binding => binding.Command is not ("session.undo" or "operation.execute")); Check(refused.All(hint => hint.Words is not ("undo" or "commit")), "a row that is refused has a cap");
        // A key that the window answers itself says what the window does with it, whatever the row of the key map would.
        var own = KeyRow.Of(K2Keys(K2KeysRegistry()), K2FrameGlobal, false, false, false, false, null, binding => binding.Command != "target.current.set", new Dictionary<string, string> { ["E"] = "Set Target" });
        Check(own.Contains(new KeyHint("E", "set Target")), "E: " + string.Join(", ", own));
        Keymap keys = K2Keys(K2KeysRegistry());
        foreach (KeyHint hint in K2FrameRow(K2FrameGlobal).SkipLast(1)) Check(keys.Resolve(hint.Keys, K2FrameGlobal) != null, hint.Keys + " runs nothing in Global");
    }

    // B-34: which keys turn the named grip now, and no row's cap for one of them.
    private static void K2FrameTheRowNamesTheTurningKeys()
    {
        var row = K2FrameRow(K2FrameGlobal, turns: new[] { "J", "K", "L" }); Check(row.Contains(new KeyHint("J K L", KeyRow.Turn)), string.Join(", ", row));
        Check(row.All(hint => hint.Words == KeyRow.Turn || hint.Keys is not ("J" or "K" or "L")), "a key has two caps");
        Check(K2FrameRow(K2FrameGlobal, shift: true, turns: new[] { "Shift+J", "Shift+K" }).Contains(new KeyHint("J K", KeyRow.TurnBack)), "with Shift held the row does not say that the turn goes back");
        Equal(K2FrameRow(K2FrameGlobal, turns: Enumerable.Range(0, 10).Select(i => i.ToString()).ToArray()).First(hint => hint.Words == KeyRow.Turn).Keys.Split(' ').Length, KeyRow.TurnKeys, "a row of digits");
    }

    private static void K2FrameTheRowNeverCutsAWord()
    {
        int[] widths = { 100, 100, 100, 60 }; Equal(KeyRow.Fits(widths, 10, 1000), 3); Equal(KeyRow.Fits(widths, 10, 280), 2, "the last one, the way to every key, keeps its place"); Equal(KeyRow.Fits(widths, 10, 100), 0); Equal(KeyRow.Fits(Array.Empty<int>(), 10, 100), 0);
    }

    // ----- Q2.1 -----

    // B-04: a panel that is opened in a small window was 100 to 135 pixels wide.
    private static void K2FrameADrawerCanBeRead()
    {
        foreach (int token in new[] { 184, 230, 276 }) // the dock's width at a text size of 1, 1.25 and 1.5
        {
            Check(FrameFit.Readable(token) >= 300, "a readable width of " + FrameFit.Readable(token));
            foreach (int window in new[] { 960, 1280, 1440 })
            {
                Check(FrameFit.SideDockFolds(token, window, 600, FrameFit.ReferenceWidth), "the fixture");
                Equal(FrameFit.Drawer(window, 77, token, 0), FrameFit.Readable(token), $"{window} px, token {token}"); Equal(FrameFit.Drawer(window, 77, token, 60), FrameFit.Readable(token), "it is dragged too narrow to read");
                Check(FrameFit.Drawer(window, 77, token, 5000) <= window - 77 - FrameFit.MinViewWidth, "nothing of the views is left to click");
            }
        }
        Equal(FrameFit.Drawer(960, 77, 230, 420), 420, "a drawer keeps no width that it was dragged to");
    }

    // Never: a click back into the puzzle that changes the solver's own arrangement.
    private static void K2FrameADrawerGoesAndTheLayoutStays()
    {
        var model = new FrameModel(); foreach (string panel in new[] { "history", "slot.1" }) model.AddDockPanel(DockSide.Right, panel); model.ShowDock(DockSide.Right, "history");
        DockState right = model.Docks[DockSide.Right]; Equal(right.Shown(true), null); Check(model.PressRail(DockSide.Right, "slot.1", true) && right.Shown(true) == "slot.1", "the fixture");
        var kept = model.Arranged(); int told = 0; model.Changed += () => told++;
        Check(model.PutAway(DockSide.Right), "the drawer does not close"); Equal((right.Shown(true), right.Shown(false), told), (null, "slot.1", 1), "in a wider window the panel is not beside the views"); Equal(model.Arranged(), kept, "the arrangement is another");
        Check(!model.PutAway(DockSide.Right) && told == 1, "a drawer closes twice"); Check(model.PressRail(DockSide.Right, "slot.1", true) && right.Shown(true) == "slot.1", "it does not open again");
    }

    private static FrameModel K2FrameDocks()
    {
        var model = new FrameModel(); foreach (string panel in new[] { "library", "scripts" }) model.AddDockPanel(DockSide.Left, panel); foreach (string panel in new[] { "history", "slot.1" }) model.AddDockPanel(DockSide.Right, panel);
        return model;
    }

    // Never: a drawer that gave way to the other side's and is laid over the views unasked when that one closes.
    private static void K2FrameOneDrawerAtATime()
    {
        foreach (bool rail in new[] { true, false })
        {
            FrameModel model = K2FrameDocks(); DockState left = model.Docks[DockSide.Left], right = model.Docks[DockSide.Right];
            bool Open(DockSide side, string id) => rail ? model.PressRail(side, id, true) : model.RevealDock(side, id, true);
            Check(Open(DockSide.Left, "library") && Open(DockSide.Right, "history"), "the fixture"); Equal((left.Shown(true), right.Shown(true)), (null, "history"), "two drawers");
            Check(model.PutAway(DockSide.Right), "the drawer does not close"); Equal((left.Shown(true), right.Shown(true)), (null, null), "a drawer came back unasked");
            // The arrangement has both, for a window with room.
            Equal((left.Shown(false), right.Shown(false)), ("library", "history")); Check(Open(DockSide.Left, "library") && left.Shown(true) == "library", "it does not open again");
        }
    }

    // Never: a pinned panel that is gone from beside the views because another one of its side was looked at.
    private static void K2FrameAPinnedPanelComesBack()
    {
        FrameModel model = K2FrameDocks(); string? pin = "library"; model.Pinned = id => id == pin; DockState left = model.Docks[DockSide.Left];
        Check(model.ShowDock(DockSide.Left, "library"), "the fixture"); string kept = model.Arranged();
        Check(model.PressRail(DockSide.Left, "scripts", true) && left.Shown(true) == "scripts", "the fixture");
        Check(model.PutAway(DockSide.Left), "the drawer does not close"); Equal((left.Open, left.Revealed), ("library", null), "the pinned panel is gone"); Equal(model.Arranged(), kept, "the arrangement lost it");
        // So it does when a drawer of the other side takes the place.
        Check(model.PressRail(DockSide.Left, "scripts", true) && model.PressRail(DockSide.Right, "history", true), model.Refusal ?? ""); Equal((left.Open, model.Docks[DockSide.Right].Shown(true)), ("library", "history"));
        // What was pinned while it lay over the other one stays; and nothing that has no pin comes back.
        model.PutAway(DockSide.Right); Check(model.PressRail(DockSide.Left, "scripts", true), model.Refusal ?? ""); pin = "scripts"; model.PutAway(DockSide.Left); Equal(left.Open, "scripts", "the panel that was pinned gave way");
        pin = null; Check(model.PressRail(DockSide.Left, "library", true) && model.PutAway(DockSide.Left), "the fixture"); Equal(left.Open, "library");
    }

    // Never: a panel that was opened as a drawer, pinned there and lost once another one of its side was looked at.
    private static void K2FrameAPanelPinnedAsADrawerComesBack()
    {
        foreach (string? before in new[] { null, "library" })
        {
            FrameModel model = K2FrameDocks(); var pins = new HashSet<string>(); model.Pinned = pins.Contains; DockState left = model.Docks[DockSide.Left];
            if (before != null) model.ShowDock(DockSide.Left, before);
            Check(model.PressRail(DockSide.Left, "scripts", true), model.Refusal ?? ""); pins.Add("scripts");
            foreach (bool rail in new[] { true, false })
            {
                Check((rail ? model.PressRail(DockSide.Left, "library", true) : model.RevealDock(DockSide.Left, "library", true)) && left.Shown(true) == "library" && model.PutAway(DockSide.Left), "the fixture");
                Equal((left.Open, left.Revealed), ("scripts", null), $"the pinned panel is gone; before it {before ?? "nothing"} was open");
            }
        }
        // Its pin comes off, which opens it as a drawer again: the pinned panel under it is still the one that comes back.
        FrameModel two = K2FrameDocks(); var both = new HashSet<string> { "library" }; two.Pinned = both.Contains; two.ShowDock(DockSide.Left, "library");
        Check(two.PressRail(DockSide.Left, "scripts", true) && both.Add("scripts") && two.RevealDock(DockSide.Left, "scripts", true) && both.Remove("scripts") && two.PutAway(DockSide.Left), "the fixture");
        Equal(two.Docks[DockSide.Left].Open, "library", "the panel whose pin came off took the pinned one with it");
    }

    // Never: Esc that drops a pending preview while a drawer lies over the views.
    private static void K2FrameEscPutsTheDrawerAwayFirst()
    {
        Equal(EscOrder.Next(false, false, true, false, true, true, true, true), EscAct.Drawer, "a drawer lies over all of it"); Check(EscOrder.BeforePreview(false, false, true, false) && !EscOrder.BeforePreview(false, false, false, false), "the preview's key takes the drawer's Esc");
        Equal(EscOrder.Next(false, false, false, false, true, true, true, true), EscAct.Preview, "the next Esc"); Equal(EscOrder.Next(true, false, true, false, true, false, false, false), EscAct.PopUp, "what lies over the drawer");
    }

    // Never: keys that go nowhere after the drawer closed, or a view that nobody chose.
    private static void K2FrameTheChoiceOutlivesADrawer()
    {
        var choice = new ViewChoice(); Check(!choice.Ever, "nobody chose a view yet"); choice.Take(ViewChoice.Local); choice.End(); Check(choice.Ever && choice.Chosen == null, "the fixture");
        Equal(choice.Back(false, false), ViewChoice.Local, "the view that was chosen before is not chosen again"); Equal(choice.Back(true, false), null, "something else has the keyboard");
    }

    private static void K2FrameWidthsAreOfAWorkspaceAndAPanel()
    {
        var sizes = new SideSizes(); int told = 0; sizes.Changed += () => told++;
        sizes.Drag("solve", "slot.1", 420); sizes.Drag("solve", "slot.1", 420); sizes.Pin("solve", "library", true); sizes.Pin("solve", "library", true); Equal(told, 2, "the settings are written again for nothing");
        Equal((sizes.Width("solve", "slot.1"), sizes.Width("script", "slot.1"), sizes.Width("solve", "history")), (420, 0, 0), "a width is another panel's"); Equal((sizes.Pinned("solve", "library"), sizes.Pinned("script", "library")), (true, false));
        // The name of a layout of the solver's own can hold what separates the names here.
        sizes.Drag("my/lay:out", "a", 333); Equal((sizes.Width("my/lay:out", "a"), sizes.Width("my", "a")), (333, 0)); Check(sizes.Kept().All(one => one.Path.Count(c => c == '/') == 1), "a name makes a place of its own in the file");
        sizes.Forget("solve"); Equal((sizes.Width("solve", "slot.1"), sizes.Pinned("solve", "library"), sizes.Width("my/lay:out", "a")), (0, false, 333), "Reset takes another layout's widths, or leaves its own");
    }

    // B-48: a width that was dragged was gone with the next start.
    private static void K2FrameWidthsAndPinsComeBack()
    {
        using var folder = new TestFolder(); Appearance look = SettingsLook(); var sizes = new SideSizes(); var own = new OwnSettings(folder.Path) { Sides = sizes }; own.Lay(look);
        sizes.Drag("solve", "slot.1", 420); sizes.Pin("my/own", "library", true); Equal(own.Keep(look), null);
        var after = new SideSizes(); own = new OwnSettings(folder.Path) { Sides = after }; look = SettingsLook(); own.Lay(look); Equal((after.Width("solve", "slot.1"), after.Pinned("my/own", "library")), (420, true), "the next start has another width");
        // Reset takes them out of the file too, and what else the file has stays.
        look.HighContrast = true; after.Forget("solve"); Equal(own.Keep(look), null); Check(!File.ReadAllText(SettingsFile(folder)).Contains("slot.1", StringComparison.Ordinal), "the file keeps a width that was reset");
        var last = new SideSizes(); look = SettingsLook(); new OwnSettings(folder.Path) { Sides = last }.Lay(look); Equal((last.Width("solve", "slot.1"), last.Pinned("my/own", "library"), look.HighContrast), (0, true, true));
    }

    // Never: a start that fails, or a panel of no width, for a file that something else wrote.
    private static void K2FrameADamagedWidthIsNoWidth()
    {
        foreach (var (place, damage) in new (string, string)[] { ("panel_width", "{\"solve:a\": -4}"), ("panel_width", "{\"solve:a\": 10001}"), ("panel_width", "{\"solve:a\": \"wide\"}"), ("panel_width", "7"), ("panel_pin", "{\"solve:a\": 3}"), ("panel_pin", "3") })
        {
            using var folder = new TestFolder(); var first = new OwnSettings(folder.Path) { Sides = new SideSizes() }; Appearance look = SettingsLook(); first.Lay(look); look.HighContrast = true; Equal(first.Keep(look), null);
            var file = SettingsJson(folder); file[place] = System.Text.Json.Nodes.JsonNode.Parse(damage); File.WriteAllText(SettingsFile(folder), file.ToJsonString());
            var sizes = new SideSizes(); new OwnSettings(folder.Path) { Sides = sizes }.Lay(SettingsLook()); Equal((sizes.Width("solve", "a"), sizes.Pinned("solve", "a")), (0, false), place + " " + damage);
        }
    }
}
