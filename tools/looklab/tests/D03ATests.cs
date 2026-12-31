using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// ADR-D03, track A (registry and reach): its console tests. Program.cs registers this list once (build step A0); the
// track adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03ATests() => new (string, Action)[]
    {
        ("D03DraftRowsAbsentFromTable", D03DraftRowsAbsentFromTable),
        ("D03A1RowsReadBeforeThePress", D03A1RowsReadBeforeThePress),
        ("D03A3EveryRowListedByItsLabel", D03A3EveryRowListedByItsLabel),
        ("D03A4RankingReadsOnlyOwnUse", D03A4RankingReadsOnlyOwnUse),
        ("D03A8KeyDisclosure", D03A8KeyDisclosure),
        ("D03A5CheckChipWords", D03A5CheckChipWords),
        ("D03A7KeymapFileIsOneLayoutStep", D03A7KeymapFileIsOneLayoutStep),
        ("D03A6LongListsBuildTheRowsInView", D03A6LongListsBuildTheRowsInView),
        (nameof(D03AFixRadialTipIsTheEntryLabel), D03AFixRadialTipIsTheEntryLabel),
        (nameof(D03AFixTypedHintNamesTheCap), D03AFixTypedHintNamesTheCap),
        (nameof(D03A9PaletteReadsACall), D03A9PaletteReadsACall),
        (nameof(D03A10AKeyReportsItself), D03A10AKeyReportsItself),
        (nameof(D03A11EscArmsThenStops), D03A11EscArmsThenStops),
        (nameof(D03A13LayoutKeysLeaveWorkspaceSet), D03A13LayoutKeysLeaveWorkspaceSet),
        (nameof(D03A14TheCoreLoopsKeys), D03A14TheCoreLoopsKeys),
        (nameof(D03A14SeatKeysAndTextKeepTheirKeys), D03A14SeatKeysAndTextKeepTheirKeys),
        (nameof(D03A14TheTargetStepPassesTheBuffers), D03A14TheTargetStepPassesTheBuffers),
        (nameof(D03A14XOnAHoveredRailCell), D03A14XOnAHoveredRailCell),
        (nameof(D03A14AViewKeyOnARailCellBeforeAnyHover), D03A14AViewKeyOnARailCellBeforeAnyHover),
        (nameof(D03P24TheCommitKeys), D03P24TheCommitKeys),
        (nameof(D03A15TheGripFramePaths), D03A15TheGripFramePaths),
        (nameof(D03A15TheRadialInSectors), D03A15TheRadialInSectors),
        (nameof(D03A16TheElevenTwists), D03A16TheElevenTwists),
        (nameof(D03A16TheTwistRadial), D03A16TheTwistRadial),
        (nameof(D03A17RadialEdits), D03A17RadialEdits),
        (nameof(D03A17TheKeymapFileCarriesTheRadials), D03A17TheKeymapFileCarriesTheRadials),
        (nameof(D03A18EveryDragHasAKeyboardTwin), D03A18EveryDragHasAKeyboardTwin),
        (nameof(D03A19EverySetting), D03A19EverySetting),
        (nameof(D03A19TheSettingsGroup), D03A19TheSettingsGroup),
        (nameof(D03A22ThePaletteListsTheRowsOfItsSelection), D03A22ThePaletteListsTheRowsOfItsSelection),
        (nameof(D03A23TheOrbitJumpAsARow), D03A23TheOrbitJumpAsARow),
        (nameof(D03A20AThemeByItsFamilyAndALayoutFile), D03A20AThemeByItsFamilyAndALayoutFile),
        (nameof(D03A21AShortenedLabelsFullText), D03A21AShortenedLabelsFullText),
    };

    // A21 (ADR-D01.7; D03-P-13): a label drawn shortened gives its full text, on one line; a label that fits gives
    // none. The status line shows a key's notice first, then that full text, then the line the view composes.
    private static void D03A21AShortenedLabelsFullText()
    {
        Equal(FullText.Of("Corner block, first pass", 180, 120), "Corner block, first pass", "a label 60 px short of its text");
        Equal(FullText.Of("Corner block", 120, 120), null, "a label that fits exactly");
        Equal(FullText.Of("Corner block", 120.4, 120), null, "a label under half a pixel short");
        Equal(FullText.Of("Corner block", 120.6, 120), "Corner block", "a label over half a pixel short");
        Equal(FullText.Of("Corner block", 90, 120), null, "a label with room to spare");
        Equal(FullText.Of("", 10, 0), null, "an empty label"); Equal(FullText.Of("   ", 10, 0), null, "a blank label"); Equal(FullText.Of(null, 10, 0), null, "no label");
        Equal(FullText.Of("  Corner block  ", 200, 100), "Corner block", "the text without its outer spaces");
        Equal(FullText.Of("first line\n  second line\r\n\nthird", 200, 100), "first line second line third", "a text of several lines is one line");
        Equal(FullText.Of("Corner block", 200, -4), "Corner block", "a label drawn in no width");
        // The status line: a key's notice, then the full text, then the composed line.
        string composed = StatusLine.Compose(null, new[] { "drag turns" }, null);
        Equal(FullText.Line(null, null, composed), composed, "with neither, the view's own line");
        Equal(FullText.Line(null, "Corner block, first pass", composed), "Corner block, first pass", "the full text takes the line's place");
        Equal(FullText.Line("E: Next block member", "Corner block, first pass", composed), "E: Next block member", "a key's notice comes first");
        Equal(FullText.Line("E: Next block member", null, composed), "E: Next block member", "a key's notice alone");
        // The full text is not cut at the status line's cap: the line wraps (ADR-D03 C6).
        string wide = new string('w', StatusLine.Cap + 40);
        Equal(FullText.Line(null, FullText.Of(wide, 2000, 100), composed).Length, StatusLine.Cap + 40, "a full text past the cap");
    }

    // A20 (ADR-D01.2; D03-P-02): rows that load a theme and a layout file. theme.select with a family's id selects
    // that family and with none (or the key map's "next") steps to the next, as before; an id that names no family is
    // refused. A layout file's layouts become saved layouts, written as Save as writes them, and the file's first
    // layout is the one shown; the file is read whole first, so a damaged file loads nothing.
    private static void D03A20AThemeByItsFamilyAndALayoutFile()
    {
        string[] families = Themes().Select(theme => theme.Id).ToArray();
        Sequence(families, new[] { "graphite", "paper" }, "the theme families");
        foreach (string? fine in new[] { null, "next", "preset.next", "graphite", "paper" }) Equal(ThemeRows.Reason(families, fine), null, "theme.select " + (fine ?? "with no argument"));
        Equal(ThemeRows.Reason(families, "slate"), "no theme family is named slate; the families are graphite, paper", "a family that is not there");
        Equal(ThemeRows.Reason(families, "Paper"), "no theme family is named Paper; the families are graphite, paper", "a family's id in another case");
        Equal(ThemeRows.Family(families, "graphite", "paper"), "paper", "a family by its id");
        Equal(ThemeRows.Family(families, "paper", "paper"), "paper", "the family in use by its id");
        Equal(ThemeRows.Family(families, "paper", "graphite"), "graphite", "the other family by its id");
        Equal(ThemeRows.Family(families, "graphite", null), "paper", "no argument steps to the next family");
        Equal(ThemeRows.Family(families, "paper", null), "graphite", "the step wraps");
        Equal(ThemeRows.Family(families, "paper", "next"), "graphite", "the key map's argument steps as before");
        Equal(ThemeRows.Family(families, "graphite", "slate"), "paper", "an argument that names no family steps, where no reason refused it");
        // The appearance takes the family the row gives, and the row is the table's own.
        var look = new Appearance(Design, Themes());
        look.SetTheme(ThemeRows.Family(families, look.Theme, "paper")); Equal(look.Theme, "paper", "the appearance after theme.select paper");
        look.SetTheme(ThemeRows.Family(families, look.Theme, null)); Equal(look.Theme, "graphite", "the appearance after a step");
        Equal(ThemeRows.Row, "theme.select", "the theme row's id");
        using (var table = JsonDocument.Parse(File.ReadAllText(Path.Combine(Root, "docs", "progress", "1.0", "command-table.json"))))
        {
            JsonElement row = table.RootElement.GetProperty("commands").EnumerateArray().Single(r => r.GetProperty("id").GetString() == ThemeRows.Row);
            Equal(row.GetProperty("arguments").GetProperty("family").GetString(), "ThemeFamilyId?", "the table's argument of theme.select");
        }

        // The layout file. The sample file holds two layouts; the desk stands in the Solve layout, rearranged.
        var desk = new LayoutDesk();
        var files = LayoutKeeps.SampleFiles(desk.Presets);
        Check(desk.Select("solve") && desk.Model.SetFocusMode(true) && desk.Rearranged, "the fixture: the desk is not in a rearranged Solve layout");
        string edited = desk.Model.Store();
        var (said, refused) = desk.Load(LayoutKeeps.SampleFile, files[LayoutKeeps.SampleFile]);
        Equal(refused, null, "the sample file's load");
        Equal(said, "Loaded 2 layouts from sample-layouts.json; showing Wide views", "what the load says");
        Sequence(desk.Keeps.Saved, new[] { "user:Wide views", "user:Plain" }, "the saved layouts after the load");
        Check(desk.Layout == "user:Wide views" && !desk.Rearranged && desk.Keeps.Writes == 2, $"the frame does not show the file's first layout as it was saved: {desk.Layout}, writes {desk.Keeps.Writes}");
        var (read, _) = LayoutKeeps.Read(files[LayoutKeeps.SampleFile], desk.PresetNames);
        foreach (var (name, arrangement) in read)
        {
            var own = new FrameModel(); var kept = new FrameModel();
            Check(own.Apply(arrangement) && kept.Apply(desk.Keeps.Stored("user:" + name)!) && own.Store() == kept.Store(), name + " is not the arrangement the file holds");
        }
        Equal(desk.Keeps.Working("solve"), edited, "the layout that was left keeps its edits");
        // A damaged file loads nothing: the store, the layout shown and its arrangement are as they were.
        string shown = desk.Model.Store();
        (said, refused) = desk.Load(LayoutKeeps.DamagedFile, files[LayoutKeeps.DamagedFile]);
        Equal(refused, "damaged-layouts.json is refused whole: Editor over views: the stored arrangement tabs a pane over the Global and Local views", "the damaged file's refusal");
        Check(said == null && desk.Keeps.Writes == 2 && desk.Keeps.Saved.Count == 2 && desk.Layout == "user:Wide views" && desk.Model.Store() == shown, "a damaged file loaded something");
        // A file of no layout is refused, and so is one that names a preset.
        const string none = "{\"format\":\"magic600-layouts\",\"version\":1,\"layouts\":[]}";
        Equal(desk.Load("empty.json", none), ((string?)null, (string?)"empty.json holds no layout"), "a file of no layout");
        string preset = "{\"format\":\"magic600-layouts\",\"version\":1,\"layouts\":[{\"name\":\"Solve\",\"arrangement\":" + desk.Presets.Stored["solve"] + "}]}";
        Check(desk.Load("preset.json", preset).Refused is { } named && named.StartsWith("preset.json is refused whole: ", StringComparison.Ordinal) && named.Contains("preset's name", StringComparison.Ordinal),
            "a file that names a preset was loaded");
        Check(desk.Keeps.Writes == 2, "a refused file wrote the store");
        // Loading again writes over both, whatever the case, and the layout in use shows what the file holds.
        Check(desk.Model.SetFocusMode(true) && desk.Rearranged, "the fixture: the loaded layout was not edited");
        string again = files[LayoutKeeps.SampleFile].Replace("\"Wide views\"", "\"wide views\"", StringComparison.Ordinal);
        (said, refused) = desk.Load("again.json", again);
        Equal(said, "Loaded 2 layouts from again.json, 2 saved over; showing wide views", "what a load over saved layouts says");
        Check(refused == null && desk.Layout == "user:wide views" && !desk.Rearranged && desk.Model.Store() == shown && desk.Keeps.Saved.Count == 2 && desk.Keeps.Writes == 4,
            $"a load over the layout in use does not show the file's arrangement: {desk.Layout}, writes {desk.Keeps.Writes}");
        // The reasons before the file is read: a name, and a file of that name.
        Equal(LayoutKeeps.CheckReason(null, false), LayoutKeeps.NoPath, "the row without a file name");
        Equal(LayoutKeeps.CheckReason("none.json", false), "no file is named none.json", "the row with no such file");
        Equal(LayoutKeeps.ApplyStep, "Layout file", "the layout-history step's name");

        // The row: one draft row beside its two sisters, with its request and no key.
        Equal(LayoutKeeps.ApplyRow, "file.layout.apply", "the row's id");
        using var drafts = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        JsonElement[] rows = drafts.RootElement.GetProperty("commands").EnumerateArray().Where(r => r.GetProperty("id").GetString() == LayoutKeeps.ApplyRow).ToArray();
        Check(rows.Length == 1 && rows[0].GetProperty("label").GetString() == "Apply layout file" && rows[0].GetProperty("kind").GetString() == "workspace"
            && rows[0].GetProperty("request").GetString() == "CR-D03-25" && !rows[0].TryGetProperty("key", out _), "the load is not one draft row with its request and no key");
        Check(!Read("data/design/keymap-d03.json").Contains(LayoutKeeps.ApplyRow, StringComparison.Ordinal), "the D03 key overlay binds the layout file's row");
    }

    // A23 (ADR-D01.19, .64; D03-L-09): the typed orbit jump as a row. The row arms the jump that the rail's held key
    // holds: two digits name the working orbit and the armed jump lets go, a pair that names no orbit is dropped and
    // lets go too, and letting go (Esc) selects nothing. The held key keeps its own hold over many pairs, and its
    // release ends either. The row is one draft row with its request and no key.
    private static void D03A23TheOrbitJumpAsARow()
    {
        var jump = new OrbitJump(); var armed = new ArmedJump(jump);
        Check(!armed.Armed && !jump.Held, "a new jump is armed");
        Equal(armed.Digit(1), null, "a digit with nothing armed");
        Equal(jump.Typed, "", "a digit with nothing armed was kept");
        armed.Arm();
        Check(armed.Armed && jump.Held && jump.Typed == "", "the row did not arm the jump");
        Equal(armed.Digit(1), null, "the first digit");
        Check(armed.Armed && jump.Typed == "1", "the first digit let go, or was not kept: " + jump.Typed);
        Equal(armed.Digit(2), 12, "the second digit names the orbit");
        Check(!armed.Armed && !jump.Held && jump.Typed == "", "the armed jump did not let go after its second digit");
        // A pair that names no orbit selects nothing and lets go as well.
        Check(OrbitAtlas.Count <= 99, "the atlas has an orbit 99");
        armed.Arm(); armed.Digit(9);
        Equal(armed.Digit(9), null, "a pair past the atlas");
        Check(!armed.Armed && !jump.Held, "a dropped pair left the jump armed");
        // Letting go: nothing is selected, and the digit typed is forgotten.
        armed.Arm(); armed.Digit(3); armed.LetGo();
        Check(!armed.Armed && !jump.Held && jump.Typed == "", "letting go left the jump held");
        armed.LetGo();
        Check(!jump.Held, "letting go with nothing armed");
        // Arming again starts the pair again.
        armed.Arm(); armed.Digit(0); armed.Arm();
        Check(armed.Armed && jump.Typed == "", "arming again kept the digit");
        Equal(armed.Digit(0), null, "after arming again, the first digit");
        Equal(armed.Digit(7), 7, "after arming again, the second digit");
        // A value that is no digit changes nothing.
        armed.Arm();
        Equal(armed.Digit(12), null, "a value past 9"); Equal(armed.Digit(-1), null, "a value under 0");
        Check(armed.Armed && jump.Typed == "", "a value that is no digit let go, or was kept");
        // The held key: its hold takes the armed one's place and stays over many pairs, until the key comes up.
        armed.Hold();
        Check(!armed.Armed && jump.Held, "the held key did not take the armed jump's place");
        Equal(armed.Digit(0), null, "held: the first digit"); Equal(armed.Digit(4), 4, "held: the second digit");
        Check(jump.Held, "a held jump let go after a pair");
        armed.Digit(3);
        Equal(armed.Digit(4), 34, "held: a second pair");
        armed.Release();
        Check(!jump.Held && !armed.Armed, "the key's release left the jump held");
        // The key's release ends an armed jump too, and so does a release from elsewhere.
        armed.Arm(); armed.Release();
        Check(!armed.Armed && !jump.Held, "the key's release left the jump armed");
        armed.Arm(); jump.Release();
        Check(!armed.Armed, "a release elsewhere left the row's jump armed");

        // The row's reasons: it takes no argument, and it needs the rail on screen, where an armed jump is said.
        Equal(ArmedJump.Reason(null, true), null, "the row with the rail shown");
        Equal(ArmedJump.Reason("O12", true), ArmedJump.NoArgument, "the row with an argument");
        Equal(ArmedJump.Reason("O12", false), ArmedJump.NoArgument, "the row with an argument and no rail");
        Equal(ArmedJump.Reason(null, false), ArmedJump.NotShown, "the row with the rail hidden");
        // The row: one draft row of ADR-D03's list, named by the model, with its request and no key.
        Equal(ArmedJump.Row, "orbit.jump", "the row's id");
        using var drafts = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        JsonElement[] rows = drafts.RootElement.GetProperty("commands").EnumerateArray().Where(r => r.GetProperty("id").GetString() == ArmedJump.Row).ToArray();
        Check(rows.Length == 1 && rows[0].GetProperty("label").GetString() == "Jump to orbit by number" && rows[0].GetProperty("kind").GetString() == "workspace"
            && rows[0].GetProperty("request").GetString() == "CR-D03-24" && !rows[0].TryGetProperty("key", out _) && !rows[0].TryGetProperty("arguments", out _),
            "the jump is not one draft row with its request, no argument and no key");
        Check(!Read("data/design/keymap-d03.json").Contains(ArmedJump.Row, StringComparison.Ordinal), "the D03 key overlay binds the jump's row");
        Check(!Read("data/design/keymap.json").Contains("\"" + ArmedJump.Row + "\"", StringComparison.Ordinal), "the default key map binds the jump's row");
    }

    // A22 (ADR-D01.18; D03-L-08): opened over a selection, the palette lists the rows the command table types for it,
    // each with the selection as the host spells it; "Show all" lists every row again; typed mode is never filtered;
    // and the order is the list's own. The sample's selections are an orbit of the rail and a Library macro or block.
    private static void D03A22ThePaletteListsTheRowsOfItsSelection()
    {
        CommandRegistry registry = LabRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        string? Gate(string command, string? argument) => command is "orbit.switch" or "macro.select" or "operation.preview" or "macro.save" ? null : "not in this sample";
        var palette = new PaletteModel(registry, keys, Gate);
        int all = palette.Rows("").Count;
        Check(palette.Selection == null && !palette.ShowAll && !palette.Filtering && all > 100, "a palette with no selection");
        palette.SetShowAll(true);
        Check(!palette.ShowAll && palette.Rows("").Count == all, "Show all turned on with no selection");

        // What each kind takes is read from the table's typed arguments, the required ones only.
        var orbit = SampleSelections.Orbit(12);
        Check(orbit is { Kind: PaletteSelection.Orbit, Reference: "O12", Name: "orbit O12" }, "the orbit selection");
        foreach ((string kind, string[] valid, string[] invalid) in new[]
        {
            (PaletteSelection.Orbit, new[] { "orbit.switch", "protection.orbit.set", "protection.orbit.unlock", "view.residuals", "object.inspect", "object.locate" }, new[] { "command.find", "macro.select", "session.undo", "history.copy", "palette.show_all" }),
            (PaletteSelection.Macro, new[] { "macro.select", "operation.preview", "operation.check", "macro.compare", "macro.save", "reference.set" }, new[] { "orbit.switch", "object.inspect", "command.find", "macro.filter" }),
            (PaletteSelection.Block, new[] { "view.recommendations", "block.reference.set" }, new[] { "macro.select", "object.inspect", "block.add_current" }),
            (PaletteSelection.Piece, new[] { "object.inspect", "object.locate", "target.current.set", "grip.anchor.set" }, new[] { "orbit.switch", "macro.select", "command.find" }),
        })
        {
            var selection = new PaletteSelection(kind, "x", kind + " x");
            Check(valid.All(id => selection.ValidFor(registry.Commands[id])), "a row the table types for a " + kind + " is not valid for it");
            Check(invalid.All(id => !selection.ValidFor(registry.Commands[id])), "a row the table does not type for a " + kind + " is valid for it");
        }
        Check(!new PaletteSelection("cell", "c5", "cell c5").ValidFor(registry.Commands["object.inspect"]), "a kind the palette does not know takes a row");
        Check(registry.Commands["command.find"].Arguments.Any(a => a.Kind == "CanonicalObjectRef?"), "the fixture: the finder no longer takes an object as an option");

        // Over an orbit: the valid rows only, each once, in the list's own order. A row the sample carries out with the
        // orbit takes it; another says so, unless it is unavailable for a reason of its own.
        palette.Over(orbit);
        IReadOnlyList<PaletteRow> over = palette.Rows("");
        Check(palette.Filtering && over.Count > 5 && over.Count < 30 && over.Select(r => r.Command).Distinct().Count() == over.Count
            && over.All(r => orbit.ValidFor(registry.Commands[r.Command])), "the list over an orbit is not its valid rows");
        Check(over.Select(r => r.Command).SequenceEqual(registry.Order.Where(id => orbit.ValidFor(registry.Commands[id]))), "the list over an orbit is not in the list's own order");
        PaletteRow go = over.Single(r => r.Command == "orbit.switch"), lockIt = over.Single(r => r.Command == "protection.orbit.set"), inspect = over.Single(r => r.Command == "object.inspect");
        Check(go is { Argument: "O12", Unavailable: null } && go.Label == registry.Commands["orbit.switch"].Label && go.Id == "orbit.switch|O12", "the orbit switch does not take the orbit");
        Check(lockIt is { Argument: "O12", Unavailable: "not in this sample" }, "a row the host does not carry out lost its own reason");
        Check(inspect is { Argument: null, Unavailable: "not in this sample" }, "a row the sample does not give the selection");
        // A search is over the filtered list, and typed mode is never filtered.
        Check(palette.Find("switch").Select(r => r.Command).SequenceEqual(new[] { "orbit.switch" }) && palette.Find("undo").Count == 0, "a search over a selection is not of its rows");
        Check(palette.Find("> session.undo").Single().Command == "session.undo" && palette.Find("> session.un").Any(r => r.Command == "session.undo")
            && palette.Find("> orbit.switch O05").Single() is { Command: "orbit.switch", Argument: "O05" }, "typed mode is filtered by the selection");
        // The solver's own use ranks the filtered list as it ranks every list.
        palette.Used(lockIt);
        Check(palette.Rows("")[0].Id == lockIt.Id, "recency does not rank the filtered list");
        palette.Pin(inspect, true);
        Check(palette.Rows("")[0].Command == "object.inspect" && palette.Rows("")[1].Id == lockIt.Id, "a pin does not lead the filtered list");
        palette.Pin(inspect, false);

        // Show all: every row again, as with no selection, and back.
        palette.SetShowAll(true);
        Check(palette.ShowAll && !palette.Filtering && palette.Selection == orbit && palette.Rows("").Count == all && palette.Rows("").All(r => r.Unavailable != PaletteSelection.NotTaken), "Show all does not list every row");
        palette.SetShowAll(false);
        Check(palette.Filtering && palette.Rows("").Count == over.Count, "Show all did not turn off");
        // A new selection starts filtered, and none ends it.
        palette.SetShowAll(true); palette.Over(orbit);
        Check(palette.Filtering, "a selection opened with Show all on");
        palette.Over(null);
        Check(!palette.Filtering && palette.Selection == null && palette.Rows("").Count == all, "the list outlived its selection");

        // Over a Library macro: its preview takes "macro:<name>", its selection the bare name. A row with no reason of
        // its own that the sample cannot give the macro says so. A block is a selection that no sample row takes.
        var library = new LibraryModel();
        LibraryRecord macro = library.Records.First(r => r.IsMacro), block = library.Records.First(r => r.Kind == LibraryKind.Block), tool = library.Records.First(r => r.Kind == LibraryKind.BuiltInTool);
        PaletteSelection named = SampleSelections.Record(macro)!;
        Check(named.Kind == PaletteSelection.Macro && named.Reference == "macro:" + macro.Name && named.Name == "macro " + macro.Name, "the macro selection");
        palette.Over(named);
        IReadOnlyList<PaletteRow> forMacro = palette.Rows("");
        Check(forMacro.Single(r => r.Command == "macro.select") is { Unavailable: null } select && select.Argument == macro.Name, "macro.select does not take the macro's name");
        Check(forMacro.Single(r => r.Command == "operation.preview") is { Unavailable: null } preview && preview.Argument == LibraryModel.PreviewRequest(macro.Name), "operation.preview does not take macro:<name>");
        Check(forMacro.Single(r => r.Command == "macro.save") is { Argument: null, Unavailable: PaletteSelection.NotTaken }, "a row the sample cannot give the macro does not say so");
        Check(forMacro.Single(r => r.Command == "operation.check") is { Argument: null, Unavailable: "not in this sample" }, "a row with its own reason lost it");
        PaletteSelection blocked = SampleSelections.Record(block)!;
        palette.Over(blocked);
        Check(blocked.Kind == PaletteSelection.Block && palette.Rows("").Count == 2 && palette.Rows("").All(r => r.Argument == null && r.Unavailable != null), "a block's rows");
        Check(SampleSelections.Record(tool) == null && SampleSelections.Record(null) == null, "a built-in tool is a selection");
        palette.Over(null);

        // The finder's argument names a selection: an orbit as the rail spells it, a record as its preview spells it.
        Check(SampleSelections.Of("O12", library) is { Kind: PaletteSelection.Orbit, Reference: "O12" } && SampleSelections.Of(" O00 ", library)?.Reference == "O00"
            && SampleSelections.Of("O34", library) != null && SampleSelections.Of("O35", library) == null && SampleSelections.Of("O", library) == null && SampleSelections.Of("O-1", library) == null,
            "an orbit's name does not read as its selection");
        Check(SampleSelections.Of("macro:" + macro.Name, library)?.Reference == named.Reference && SampleSelections.Of("macro:" + macro.Name.ToUpperInvariant(), library)?.Kind == PaletteSelection.Macro
            && SampleSelections.Of("macro:" + block.Name, library)?.Kind == PaletteSelection.Block && SampleSelections.Of("macro:" + tool.Name, library) == null
            && SampleSelections.Of("macro:No such record", library) == null && SampleSelections.Of(macro.Name, library) == null && SampleSelections.Of(null, library) == null && SampleSelections.Of("", library) == null,
            "a record's reference does not read as its selection");
        Check(SampleSelections.Of(orbit.Reference, library)?.Name == orbit.Name && SampleSelections.Of(named.Reference, library)?.Name == named.Name, "a selection's own reference does not name it again");

        // The switch's row: a draft row of ADR-D03's file with no key, taken by the lab's registry, label-only.
        ChromeCommand row = registry.Commands[PaletteSelection.ShowAllRow];
        Check(row.Label == "Show all commands" && row.Kind == "app" && row.Arguments.Count == 0 && keys.KeysFor(PaletteSelection.ShowAllRow, null) == "", "the Show all row");
        PaletteRows.AddDrafts(registry, Read("data/design/command-rows-d03.json"));
        Check(registry.Order.Count(id => id == PaletteSelection.ShowAllRow) == 1, "the Show all row was added twice");
        Check(CommandIcons.Parse(Read("data/design/command-icons.json")).Missing(new[] { PaletteSelection.ShowAllRow }).Count == 0, "the Show all row has neither an icon nor the label-only mark");
        Refuse(() => PaletteRows.AddDrafts(LabRegistry(), Read("data/design/command-rows-d03.json").Replace("\"palette.show_all\"", "\"palette.show_none\"")), "palette.show_all");
    }

    // A0 (build framework, part 1, section 5): every ADR-D03 draft row is absent from the command table, carries no key,
    // names its request and repeats no id of the other draft files (the registry refuses a repeated id). A row is deleted
    // from command-rows-d03.json the day this test fails because the table gained its id.
    private static void D03DraftRowsAbsentFromTable()
    {
        using var table = JsonDocument.Parse(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        var tableIds = table.RootElement.GetProperty("commands").EnumerateArray().Select(row => row.GetProperty("id").GetString()).ToHashSet();
        var otherIds = new HashSet<string?>();
        foreach (string other in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json" })
        {
            using var file = JsonDocument.Parse(Read(other));
            otherIds.UnionWith(file.RootElement.GetProperty("commands").EnumerateArray().Select(row => row.GetProperty("id").GetString()));
        }
        using var rows = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        Equal(rows.RootElement.GetProperty("format").GetString(), "magic600-design-command-rows");
        var commands = rows.RootElement.GetProperty("commands").EnumerateArray().ToArray();
        var ids = commands.Select(row => row.GetProperty("id").GetString()).ToArray();
        Sequence(ids, new[] { "appearance.high_contrast.set", "camera.link", "learn.card.open", "learn.level.try", "layout.focus.toggle", "layout.maximise.toggle", "script.bar",
            "target.block.next", "grip.frame.path", "grip.frame.radial", "twist.radial", "settings.show", "view.local.plan.default", "view.preset.radial", "view.committed", "view.compare.flip", "pane.move",
            "file.layout.export", "file.layout.check", "file.log.layout", "file.log.compare", "file.document.disk", "history.copy", "palette.show_all", "session.timer.toggle", "orbit.jump", "file.layout.apply", "appearance.piece_buttons.set", "program.again", "orbit.unfinished.next", "filter.rest.set", "jumble.pose_tree", "view.mark.next" }, "the D03 draft rows differ");
        Equal(ids.Distinct().Count(), ids.Length, "a D03 draft row is repeated");
        foreach (var row in commands)
        {
            string id = row.GetProperty("id").GetString()!;
            Check(!tableIds.Contains(id), id + " is in the command table: delete its draft row");
            Check(!otherIds.Contains(id), id + " repeats a row of another draft file");
            Check(!row.TryGetProperty("key", out _) && !row.TryGetProperty("keys", out _), id + " carries a key");
            Check(row.TryGetProperty("request", out var request) && request.GetString() is { Length: > 0 }, id + " names no request");
            Check(row.GetProperty("label").GetString() is { Length: > 0 }, id + " has no label");
        }
        // No default key: the default keymap binds none of them.
        string keymap = Read("data/design/keymap.json");
        foreach (string? id in ids) Check(!keymap.Contains("\"" + id + "\"", StringComparison.Ordinal), id + " has a default key");
    }

    // A1 (D03-P-29, D03-P-27, D03-P-24; ADR-D01.17): a control reads its row's state before the press, in the palette's
    // and the context menu's words; the commit bar commits through the table's operation.execute, and the default keymap
    // is unchanged (PV-7).
    private static void D03A1RowsReadBeforeThePress()
    {
        Check(Magic600.Chrome.RowGate.Why(null, "macro.save", null) == null && Magic600.Chrome.RowGate.Tip(null, "macro.save", null) == null, "a control without a host is off");
        Func<string, string?, string?> host = (command, argument) => command == "macro.save" ? "not in this build yet" : argument == null && command == "history.entry.toggle" ? "it needs the id of an entry" : null;
        Equal(Magic600.Chrome.RowGate.Tip(host, "macro.save", null), "Unavailable: not in this build yet");
        Equal(Magic600.Chrome.RowGate.Tip(host, "history.entry.toggle", null), "Unavailable: it needs the id of an entry");
        Check(Magic600.Chrome.RowGate.Tip(host, "history.entry.toggle", "E3") == null && Magic600.Chrome.RowGate.Why(host, "session.redo", null) == null, "an available row reads unavailable");
        Check(Read("app/Chrome/Ui/CommandPalette.cs").Contains("$\"Unavailable: {row.Unavailable}", StringComparison.Ordinal), "the palette's word for an unavailable row changed");
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        string bar = panels.Substring(panels.IndexOf("public sealed partial class CommitBar", StringComparison.Ordinal));
        bar = bar.Substring(0, bar.IndexOf("public sealed partial class PreviewPanel", StringComparison.Ordinal));
        Check(bar.Contains("Safe.Raise(Command, \"operation.execute\", null)", StringComparison.Ordinal) && !bar.Contains("\"operation.preview.commit\"", StringComparison.Ordinal), "the bar does not commit through operation.execute");
        string keymap = Read("data/design/keymap.json");
        Check(keymap.Contains("\"operation.execute\"", StringComparison.Ordinal) && !keymap.Contains("\"operation.preview.commit\"", StringComparison.Ordinal), "the default keymap binds the one-press row (PV-7, D03-P-24)");
        Check(Read("app/Live/LabDemo.cs").Contains("case \"operation.execute\":", StringComparison.Ordinal), "the sample host does not commit through operation.execute");
    }

    // A3 (D03-P-07; ADR-D01.4, ADR-D01.17): keyboard reach through the palette. Every row of the registry the shell builds
    // with D02 on (the table's, the draft files' and ADR-D03's) is listed by a palette query for its own label, with the
    // host's unavailable reason where it has one; high contrast is among them, by the Appearance panel's own word.
    private static void D03A3EveryRowListedByItsLabel()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string file in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-d03.json", "data/design/command-rows-draft.json" })
            registry.AddRows(Read(file));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Func<string, string?, string?> unavailable = (command, argument) => command.StartsWith("session.", StringComparison.Ordinal) ? "not in this build yet" : null;
        var palette = new PaletteModel(registry, keys, unavailable);
        Check(registry.Order.Count > 250, "the registry lost rows");
        foreach (string id in registry.Order)
        {
            ChromeCommand row = registry.Commands[id];
            Check(row.Label.Trim().Length > 0, id + " has no label");
            PaletteRow? listed = palette.Rows(row.Label).FirstOrDefault(r => r.Command == id && r.Argument == null);
            Check(listed != null, id + " is not listed by a query for its label: " + row.Label);
            Check(listed!.Unavailable == unavailable(id, null), id + " does not carry its unavailable reason");
        }
        Check(Read("app/Chrome/Ui/AppearancePanel.cs").Contains("Text = \"High contrast\"", StringComparison.Ordinal), "the Appearance panel's word changed");
        PaletteRow contrast = palette.Rows("High contrast").Single(r => r.Command == "appearance.high_contrast.set");
        Check(contrast.Keys.Length == 0 && contrast.Unavailable == null, "high contrast carries a key or is unavailable (PV-9)");
    }

    // A4 (D03-L-08; ADR-D01.4, ADR-D01.18): the palette ranks by the solver's own recency, frequency and pins, held for the
    // session, and by nothing of the puzzle. The model takes no state to rank by; a change of what is unavailable (which
    // follows the puzzle) never moves a row; a use or a pin does, and the session's store keeps the order.
    private static void D03A4RankingReadsOnlyOwnUse()
    {
        var parameters = typeof(PaletteModel).GetConstructors().Single().GetParameters().Select(p => p.ParameterType).ToArray();
        Sequence(parameters.Select(t => t.Name), new[] { nameof(CommandRegistry), nameof(Keymap), typeof(Func<string, string?, string?>).Name }, "the palette takes something to rank by");
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        bool solved = false;
        // A stand-in for puzzle state: which rows are unavailable flips with it.
        var palette = new PaletteModel(registry, keys, (command, argument) => solved == command.StartsWith("operation.", StringComparison.Ordinal) ? "not in this build yet" : null);
        string[] Order() => palette.Rows("").Select(r => r.Id).ToArray();
        string[] start = Order();
        solved = true;
        Sequence(Order(), start, "a change of what is unavailable moved a row");
        Check(palette.Pins.Count == 0 && palette.UseCounts.Count == 0, "a new palette holds uses or pins");
        PaletteRow undo = palette.Rows("").First(r => r.Command == "session.undo" && r.Argument == null);
        PaletteRow find = palette.Rows("").First(r => r.Command == "command.find");
        palette.Used(find); palette.Used(find); palette.Used(undo);
        string[] used = Order();
        Check(used[0] == undo.Id && used[1] == find.Id, "the most recent own use is not first");
        Equal(palette.UseCounts[find.Id], 2); Equal(palette.UseCounts[undo.Id], 1);
        solved = false;
        Sequence(Order(), used, "a change of what is unavailable moved a used row");
        palette.Pin(find, true);
        Check(Order()[0] == find.Id && palette.Pins.Single() == find.Id, "a pin is not first");
        var again = new PaletteModel(registry, keys, (_, _) => "not in this build yet");
        again.Restore(palette.Store());
        Sequence(again.Rows("").Select(r => r.Id), Order(), "the session's store does not keep the order");
    }

    // A8 (D03-L-04; the learning sequence's rule R1; PV-3): the sixth key state. A key a level opened and the solver has
    // not used reads disclosed; keyboard.disclosure.set turns disclosure off, which shows every key at once, and on again;
    // the key's first use quietens it. To disclose never grants: the keymap and its bindings are untouched.
    private static void D03A8KeyDisclosure()
    {
        Equal(Enum.GetValues<KeyCapState>().Length, 7);
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(registry.Commands.ContainsKey(KeyDisclosure.Row), "the disclosure row is not in the table");
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        string[] here = { Keymap.Global };
        IReadOnlyList<IReadOnlyList<KeyCap>> Caps(IReadOnlyCollection<string> down) => KeyMapModel.Caps(keys, registry, here, false, false, false, down);
        var none = Array.Empty<string>();
        KeyCap Cap(IReadOnlyList<IReadOnlyList<KeyCap>> caps, string key) => caps.SelectMany(row => row).Single(c => c.Key == key);
        var all = Caps(none);
        var disclosure = new KeyDisclosure();
        Check(!disclosure.On && ReferenceEquals(KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure), all), "disclosure changes the map before any level opened a key");
        // Q3.2 adds Ctrl+K beside Space on command.find; Space is its unshifted key cap.
        Binding find = keys.Bindings.Single(b => b.Command == "command.find" && b.Context == Keymap.Global && b.Argument == null && b.Key == "Space");
        Check(Cap(all, find.Key).State == KeyCapState.Bound, "the find key is not bound here");
        // Another key bound here, as the map resolves it.
        Binding other = all.SelectMany(row => row).Where(c => c.State == KeyCapState.Bound && c.Context == Keymap.Global && c.Key != find.Key)
            .Select(c => keys.Resolve(c.Key, here)).First(b => b != null && b.Command != find.Command && !KeyMapModel.IsTwist(b.Command))!;
        int bindings = keys.Bindings.Count;
        // Rule 1: a level opens a key: it reads disclosed. A12 (ADR-D03.46): a key no level opened shows its label as it is.
        disclosure.Open(new[] { find.Command });
        var shown = KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure);
        Check(disclosure.On && Cap(shown, find.Key).State == KeyCapState.Disclosed && Cap(shown, find.Key).Label == Cap(all, find.Key).Label, "an opened key is not disclosed");
        Check(Cap(shown, other.Key) == Cap(all, other.Key) && Cap(shown, other.Key) is { State: KeyCapState.Bound, Label: not null }, other.Key + " acts and does not show its label");
        // No key that acts is drawn as unbound: under disclosure every cap keeps its state unless it gains the mark.
        foreach (KeyCap cap in all.SelectMany(row => row))
            Check(Cap(shown, cap.Key).State == cap.State || (cap.State == KeyCapState.Bound && Cap(shown, cap.Key).State == KeyCapState.Disclosed), cap.Key + " changed state under disclosure");
        Check(keys.Bindings.Count == bindings && keys.Resolve(other.Key, here)?.Command == other.Command, "disclosure changed a binding");
        Check(Cap(KeyMapModel.Disclose(Caps(new[] { find.Key }), keys, here, false, false, false, disclosure), find.Key).State == KeyCapState.Held, "a held key is not held");
        // Rule 2: off shows every key at once; on again, and the solver's choice stands when a level opens more.
        disclosure.Set("off");
        Check(!disclosure.On && ReferenceEquals(KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure), all), "off does not show every key");
        disclosure.Open(new[] { other.Command });
        Check(!disclosure.On, "a level's opening overrode the solver's choice");
        disclosure.Set(null);
        Check(disclosure.On && Cap(KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure), other.Key).State == KeyCapState.Disclosed, "on again does not disclose");
        Check(KeyDisclosure.Unavailable("maybe") != null && KeyDisclosure.Unavailable("on") == null && KeyDisclosure.Unavailable(null) == null, "the row's argument");
        int version = disclosure.Version; disclosure.Set("maybe");
        Check(disclosure.On && disclosure.Version == version, "an argument the row does not take changed the state");
        // Rule 3: the first use quietens the key to bound.
        disclosure.Use(find.Key);
        Check(Cap(KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure), find.Key).State == KeyCapState.Bound, "a used key is still disclosed");
        Check(Cap(KeyMapModel.Disclose(all, keys, here, false, false, false, disclosure), other.Key).State == KeyCapState.Disclosed, "a use quietened another key");
        Equal(KeyDisclosure.Word, "new");
        // A12: the used keys are kept as text and restored; a restored key is quiet at once.
        var again = new KeyDisclosure(); again.Open(new[] { find.Command }); again.Restore(disclosure.Store());
        Check(again.Used.Contains(find.Key) && again.State(find.Command, find.Key) == KeyCapState.Bound && again.Store() == disclosure.Store(), "the used keys are not kept");
    }

    // A5 (D03-S-08; R4's ADR-D01.65): the commit bar's check-mode chip names the mode in force with that mode's result,
    // never one "safe" lamp, and its tip gives both modes, in the draft line's words; with no result it reads unchecked.
    private static void D03A5CheckChipWords()
    {
        Equal(CheckChipWords.Text(CheckChipWords.None), "Net \u00b7 unchecked");
        Equal(CheckChipWords.Colour(CheckChipWords.None), "text.dim");
        var split = (Mode: CheckMode.Strict, Net: CheckResult.Passed, Strict: CheckResult.Failed);
        Equal(CheckChipWords.Text(split), "Strict \u00b7 failed");
        Equal(CheckChipWords.Colour(split), "state.invalid");
        Equal(CheckChipWords.Tip(split), "Check mode. Net: passed. Strict: failed. A word can pass Net and fail Strict.");
        Equal(CheckChipWords.Colour((CheckMode.Net, CheckResult.Passed, CheckResult.Failed)), "chip.check_mode.net");
        Check(!CheckChipWords.Text((CheckMode.Net, CheckResult.Passed, CheckResult.Passed)).Contains("safe", StringComparison.OrdinalIgnoreCase), "the chip says safe");
        Equal(new OperationDraft().Mode, CheckChipWords.None.Mode);
        string line = Read("app/Chrome/Ui/DraftLine.cs");
        Check(line.Contains("TooltipText = $\"Check mode. Net: ", StringComparison.Ordinal) && line.Contains("A word can pass Net and fail Strict.", StringComparison.Ordinal), "the draft line's chip words changed");
    }

    // A7 (D03-P-02; ADR-D01.14): file.keymap.apply on the sample keymap file. The file is a key set over the defaults, a
    // name it does not hold is refused in the key sets' words, and applying it is one layout-history step named "Key
    // bindings", which an undo puts back.
    private static void D03A7KeymapFileIsOneLayoutStep()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(registry.Commands.ContainsKey("file.keymap.apply"), "the row is not in the table");
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var sets = new KeySets(defaults, new[] { ("left-hand", Read("data/design/keymaps/left-hand.json")) }, registry);
        Check(sets.Names.Contains("left-hand") && KeySets.Unavailable(sets.Names, "left-hand") == null && KeySets.Unavailable(sets.Names, "right-hand") != null, "the sample keymap file is not a key set");
        var room = new Arrangement();
        room.Parts[4] = KeySets.Default;
        LayoutTracker tracker = room.Tracker();
        tracker.Run("Key bindings", () => { sets.Choose("left-hand"); room.Parts[4] = sets.Name; });
        Sequence(tracker.Layout.Steps.Select(step => step.Name), new[] { "Opened", "Key bindings" }, "applying the file is not one layout step");
        Check(!ReferenceEquals(sets.Keys, defaults), "the key set did not change the keys");
        Check(tracker.Execute("layout.undo", null) == null && room.Parts[4] == KeySets.Default, "an undo did not put the key set back");
        // Where no layout history runs yet, the key set applies at once and records nothing; a history records one step.
        int applied = 0;
        KeySets.AsLayoutStep(null, () => applied++);
        Check(applied == 1, "with no layout history the key set was not applied");
        // A key set that changes the keys records one step; one that changes nothing records none (the history keeps
        // no step equal to the one before it).
        var otherRoom = new Arrangement(); LayoutTracker other = otherRoom.Tracker();
        KeySets.AsLayoutStep(other, () => applied++);
        Check(applied == 2 && other.Layout.Steps.Count == 1, "a key set that changed nothing recorded a step");
        KeySets.AsLayoutStep(other, () => { applied++; otherRoom.Parts[4] = "keys:2"; });
        Check(applied == 3 && other.Layout.Steps.Count == 2 && other.Layout.Steps[^1].Name == KeySets.Step, "the key set is not one layout step");
        // The key set's part of the layout state, and which restored parts apply another key set.
        Equal(KeySets.LayoutPart(sets, true), "left-hand"); Equal(KeySets.LayoutPart(sets, false), ""); Equal(KeySets.LayoutPart(null, true), "");
        Check(KeySets.Restores(sets, true, KeySets.Default) && !KeySets.Restores(sets, true, "left-hand") && !KeySets.Restores(sets, true, "")
            && !KeySets.Restores(sets, false, KeySets.Default) && !KeySets.Restores(null, true, KeySets.Default), "a restored part applied the wrong key set");
    }

    // A6 (D03-P-41, D03-E-04; ADR-D01.33): the row range of the long lists. The palette's window holds the highlighted
    // row, never runs past the list and never builds more than its shown rows; History builds every entry up to
    // LongLists.From and past it only the entries in view, which follow the scroll.
    private static void D03A6LongListsBuildTheRowsInView()
    {
        foreach (int rows in new[] { 0, 1, 5, 12, 13, 40, 5000 })
            for (int selected = 0; selected < Math.Max(1, rows); selected += Math.Max(1, rows / 17))
            {
                int first = LongLists.PaletteFirst(selected, rows, 12);
                Check(first >= 0 && first <= Math.Max(0, rows - 12) && (rows == 0 || (selected >= first && selected < first + 12)), $"palette window {rows}/{selected}: {first}");
            }
        Check(LongLists.History(LongLists.From, 24, 0, 600) == (0, LongLists.From), "a history up to the threshold is not built whole");
        Check(LongLists.History(0, 24, 0, 600) == (0, 0), "an empty history builds rows");
        // Before the dock's first layout (no height) a long history still builds a full window, never a handful.
        (int First, int Count) unlaid = LongLists.History(5000, 24, 0, 0);
        Check(unlaid.First == 0 && unlaid.Count >= LongLists.Unlaid && unlaid.Count <= LongLists.Unlaid + 5, $"a long history before its first layout builds {unlaid.Count} rows");
        // The rollback cursor line shows with its entry: built exactly when that entry's place is in the window.
        (int First, int Count) deepWindow = LongLists.History(5000, 24, 24 * 3000, 600);
        Check(LongLists.Built(3000, deepWindow) && !LongLists.Built(10, deepWindow) && LongLists.Built(10, LongLists.History(5000, 24, 0, 600)), "the cursor's entry is not built when it is in view");
        (int First, int Count) top = LongLists.History(5000, 24, 0, 600), deep = LongLists.History(5000, 24, 24 * 3000, 600);
        Check(top.First == 0 && top.Count <= 600 / 24 + 5 && top.Count >= 600 / 24, "the top of a long history");
        Check(deep.First <= 3000 && deep.First + deep.Count > 3000 + 600 / 24 && deep.Count <= 600 / 24 + 5, "a long history scrolled deep does not build the rows in view");
        // The palette's typed line takes D2's one expansion.
        string line = "> orbit.switch \\" + SixCsService.Symbols.Keys.First();
        SymbolEdit? edit = SymbolInput.Expand(line, line.Length);
        Check(edit != null && !edit.Apply(line).Contains('\\') && edit.Apply(line).StartsWith("> orbit.switch ", StringComparison.Ordinal), "the expansion does not take the typed line's backslash name");
        Check(Read("app/Chrome/Ui/CommandPalette.cs").Contains("SymbolKeys.Attach(Query);", StringComparison.Ordinal), "the palette's typed line has no backslash input");
    }

    // Reduced run, defect 2: a radial entry with its own label shows that label as its tooltip, not its command's note;
    // an entry without one keeps the command's help.
    private static void D03AFixRadialTipIsTheEntryLabel()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        RadialEntry[] workspaces = keys.Radials["radial.workspace"].Entries.ToArray();
        Check(workspaces.Length == 6 && workspaces.All(e => e.Label != null), "the workspace radial's entries carry their own labels");
        foreach (RadialEntry e in workspaces)
        {
            Equal(registry.TipOf(e), e.Label!, "the tooltip of " + e.Argument);
            Check(registry.TipOf(e) != registry.Commands[e.Command].Help, "the tooltip of " + e.Argument + " is the command's note");
        }
        Equal(workspaces.Select(registry.TipOf).Distinct().Count(), 6, "the workspace items' tooltips are told apart");
        RadialEntry plain = keys.Radials["radial.view"].Entries.First(e => e.Label == null);
        Equal(registry.TipOf(plain), registry.Commands[plain.Command].Help, "an entry with no label keeps the command's help");
    }

    // Fix 5: the Local view's frozen hint (ADR-D02.12) typed as written, "jumble.cap.name C92" without ">", lists the row
    // that "> jumble.cap.name C92" lists, and that row names cap 91 (C92). Every other filter is a search (integrator's option a).
    private static void D03AFixTypedHintNamesTheCap()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, argument) => null);
        using var words = JsonDocument.Parse(Read("data/design/jumble-words.json"));
        string hint = words.RootElement.GetProperty("sentences").EnumerateArray().Single(w => w.GetProperty("id").GetString() == "local.empty").GetProperty("text").GetString()!;
        string filter = hint.Substring(hint.IndexOf("\u203a ", StringComparison.Ordinal) + 2).Replace("<id>", "C92", StringComparison.Ordinal);
        Equal(filter, "jumble.cap.name C92", "the hint's phrase");
        // If the search ever matches the hint's phrase, the phrase stays a search and this test fails: that is the check.
        Equal(model.Rows(filter).Count, 0, "the search matches the hint's phrase");
        Equal(model.AsTyped(filter), "> jumble.cap.name C92", "the phrase does not read as typed mode");
        IReadOnlyList<PaletteRow> shown = model.Find(filter), typed = model.Find("> " + filter);
        Check(shown.Count == 1 && typed.Count == 1 && shown[0] == typed[0], "the list does not show typed mode's row");
        Check(shown[0].Command == "jumble.cap.name" && shown[0].Argument == "C92", "the row is not jumble.cap.name with C92");
        Equal(CapNaming.Typed(shown[0].Argument), (int?)91, "the row does not name cap 91");
        // Searches stay searches: another first word, a filter the search matches, a bare or partial id, and ">" itself.
        foreach (string search in new[] { "cap 91", "name a cap 91", "workspace.set Learn", "jumble.cap.name", "jumble.cap 91", "jumble.cap.name  " })
        {
            Equal(model.AsTyped(search), null, "a search read as typed mode: " + search);
            Check(model.Find(search).SequenceEqual(model.Rows(search)), "a search's list changed: " + search);
        }
        Check(model.Rows("workspace.set Learn").Count > 0, "the search no longer matches workspace.set Learn");
        Equal(model.AsTyped("> jumble.cap.name C92"), null, "typed mode is read twice");
    }

    // A9 (ADR-D03.52; T5-Q9): a line is a call only when it begins with a whole command id. A call's several arguments
    // are read bare, quoted or in the call form the program itself echoes, and reach the row as one argument joined by
    // ":", the form the rows already take ("B:p3599"). A label word with an argument stays a search.
    private static void D03A9PaletteReadsACall()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        registry.Relabel(Read("data/design/command-labels.json"));
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, argument) => null);
        // The run's finding: a role and a position were read as one argument, and the echoed call form was refused.
        foreach (string line in new[] { "> buffer.assign B p3599", "> buffer.assign B:p3599", "buffer.assign B p3599", "buffer.assign(\"B\", \"p3599\")",
            "buffer.assign(\"B:p3599\");", "> buffer.assign(B, p3599)", "> buffer.assign \"B\" \"p3599\"" })
        {
            IReadOnlyList<PaletteRow> found = model.Find(line);
            Check(found.Count == 1 && found[0].Command == "buffer.assign" && found[0].Argument == "B:p3599", "not one buffer.assign row with B:p3599: " + line);
        }
        // The same reader on the sample demo: the row's handler takes what the palette hands it.
        var demo = new SolvingDemo(Atlas); Equal(demo.AssignBuffer(model.Find("> buffer.assign B p3599")[0].Argument), null, "the handler refuses the read argument");
        Equal(demo.State.BufferB, (int?)3599, "Buffer B is not p3599");
        // A call with no argument, as the program echoes it; one free-text argument keeps its spaces and its colon.
        Check(model.Find("orbit.switch();") is { Count: 1 } bare && bare[0].Command == "orbit.switch" && bare[0].Argument == null, "orbit.switch(); is not the row with no argument");
        Check(model.Find("> workspace.set layout:analyse") is { Count: 1 } layout && layout[0].Argument == "layout:analyse", "workspace.set layout:analyse changed");
        Check(model.Find("> jumble.cap.name C92") is { Count: 1 } cap && cap[0].Argument == "C92", "jumble.cap.name C92 changed");
        // A label word with an argument is a search, never a call; so is a partial id. This model has no argument forms:
        // since the acceptance run of 8 December 2026 (A1 b) a host that gives them (PaletteModel.Forms) lists "orbit O14"
        // and "assign B p3599" as their rows with the argument (D03RunFixTests), and the list is still no call.
        foreach (string search in new[] { "orbit O14", "assign B p3599", "buffer B", "buffer.assign", "buffer.ass B p3599" })
            Check(model.AsTyped(search) == null && model.Find(search).SequenceEqual(model.Rows(search)), "a search read as a call: " + search);
        // An unclosed call form or quote is no call.
        Equal(model.AsTyped("buffer.assign(\"B\", \"p3599\""), null, "an unclosed call form read as a call");
        // The strip's words find their rows (the run's friction: nothing for "wanted" or "position").
        foreach ((string word, string row) in new[] { ("wanted", "target.current.set"), ("position", "buffer.assign"), ("role", "buffer.assign"), ("bookmark", "target.next.set") })
            Check(model.Rows(word).Any(r => r.Command == row), $"\"{word}\" does not find {row}");
    }

    // A10 (ADR-D03.43; T4-Q6): a key that runs a command writes one line with the key, the label, the argument and the
    // result, in labels and in about twelve words.
    private static void D03A10AKeyReportsItself()
    {
        Equal(KeyNotice.Line("P", "Select phase", null, null), "P \u00b7 Select phase", "a key with no result");
        Equal(KeyNotice.Line("A", "Assign Buffer A or B", "A", "Wanted is c117"), "A \u00b7 Assign Buffer A or B \u00b7 A \u00b7 Wanted is c117", "a key with an argument and a result");
        // The handler's own "label: why" is not said twice; saying only the label adds nothing.
        Equal(KeyNotice.Line("E", "Set Target", null, "Set Target: no unfinished position is listed in this orbit"),
            "E \u00b7 Set Target \u00b7 no unfinished position is listed in this orbit", "the label is repeated");
        Equal(KeyNotice.Line("N", "Activate Next", null, "Activate Next"), "N \u00b7 Activate Next", "the label alone is a result");
        // About twelve words: a long result is cut, and at least one word of it stays.
        string longest = KeyNotice.Line("Ctrl+Alt+Z", "Undo layout change", "layout:analyse", string.Join(" ", Enumerable.Repeat("word", 40)));
        Check(KeyNotice.Count(longest) <= KeyNotice.Words && longest.EndsWith("\u2026", StringComparison.Ordinal), "a long result is not cut to the budget: " + longest);
        string tight = KeyNotice.Line("K", string.Join(" ", Enumerable.Repeat("label", KeyNotice.Words)), null, "one two three");
        Check(tight.EndsWith(" \u00b7 one\u2026", StringComparison.Ordinal), "a full head leaves no word of the result: " + tight);
        // In labels: every row of the default keymap reports without a call form, with its own label or the binding's.
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        Keymap keymap = Keymap.Parse(Read("data/design/keymap.json"), registry);
        foreach (Binding binding in keymap.Bindings)
        {
            string line = KeyNotice.Line(binding.Key, binding.Label ?? registry.Commands[binding.Command].Label, binding.Label == null ? binding.Argument : null, null);
            Check(KeyNotice.InLabels(line) && !line.Contains(binding.Command, StringComparison.Ordinal) && KeyNotice.Count(line) <= KeyNotice.Words, "not in labels or too long: " + line);
        }
        Check(!KeyNotice.InLabels("buffer.assign(\"B:p3599\");"), "a .6cs line passes as labels");
    }

    // A11 (ADR-D03.53; T5-Q11 (2), T1-K1, T5-K2): with nothing open and a job running, the first Esc arms the stop and
    // stops nothing; any other input lets the arm go; the second Esc stops the armed job. The host calls Press only when
    // its Esc closed nothing, so an Esc that closed something neither arms nor stops.
    private static void D03A11EscArmsThenStops()
    {
        var feedback = new FeedbackModel { ArmsFirst = true };
        Equal(EscArm.Press(feedback), EscStep.Nothing, "Esc with no job running");
        TaskItem job = feedback.Start("census.orbits", "script", true);
        Equal(EscArm.Press(feedback), EscStep.Armed, "the first Esc");
        Check(feedback.Armed == job.Id && feedback.Running == 1, "the first Esc stopped the job or armed nothing");
        // Any other input disarms: the next Esc arms again and still stops nothing.
        feedback.Disarm();
        Check(feedback.Armed == null && feedback.Running == 1, "other input did not let the arm go");
        Equal(EscArm.Press(feedback), EscStep.Armed, "Esc after other input");
        Equal(feedback.Running, 1, "Esc after other input stopped the job");
        Equal(EscArm.Press(feedback), EscStep.Stopped, "the second Esc");
        Check(feedback.Running == 0 && feedback.Armed == null && feedback.Tasks[0].State == TaskState.Cancelled, "the second Esc did not stop the armed job");
        Equal(EscArm.Press(feedback), EscStep.Nothing, "Esc after the stop");
        // A job that ends by itself lets its arm go; a job started later is the one the next Esc arms.
        TaskItem second = feedback.Start("sweep.ring", "script", false);
        Equal(EscArm.Press(feedback), EscStep.Armed, "arming the second job"); feedback.Finish(second.Id, true);
        Equal(feedback.Armed, (int?)null, "a finished job stays armed");
        TaskItem third = feedback.Start("census.orbits", "script", true); EscArm.Press(feedback);
        TaskItem fourth = feedback.Start("sweep.ring", "script", false);
        Equal(EscArm.Press(feedback), EscStep.Armed, "Esc with a newer job"); Check(feedback.Armed == fourth.Id && feedback.Running == 2, "the newer job was not armed, or a job stopped");
        Check(third.Id != fourth.Id && EscArm.ArmedWords(fourth).Contains("sweep.ring", StringComparison.Ordinal) && EscArm.StoppedWords(fourth).Contains("sweep.ring", StringComparison.Ordinal), "the notice does not name the job");
        // The key map's cap of the stop key reads armed while a stop is armed, and nothing else changes.
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap keymap = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Binding stop = keymap.Bindings.Single(b => b.Command == KeyMapModel.StopRow);
        IReadOnlyList<IReadOnlyList<KeyCap>> caps = new IReadOnlyList<KeyCap>[] { new[]
        {
            new KeyCap(stop.Key, "Esc", 1f, KeyCapState.Bound, false, "Close", stop.Context), new KeyCap("Space", "Space", 1f, KeyCapState.Bound, false, "Find", Keymap.Global),
        } };
        var contexts = new[] { Keymap.Global };
        Check(ReferenceEquals(KeyMapModel.Arm(caps, keymap, contexts, false, false, false, false), caps), "the caps change with no stop armed");
        var armed = KeyMapModel.Arm(caps, keymap, contexts, false, false, false, true);
        Check(armed[0][0].State == KeyCapState.Armed && armed[0][0].Label == "Close" && armed[0][1].State == KeyCapState.Bound, "the stop key's cap does not read armed, or another cap changed");
    }

    // A13 (ADR-D03.7, .50, .51; T5-Q7, T5-Q8): the D03 key overlay over the default keys. No key and no radial entry runs
    // workspace.set, whose undo class is the session's: the layout keys run work.layout.set and the two toggle rows, whose
    // class is the layout's. T and D are let go, so theme and density have no single key, and the finder has one key.
    private static void D03A13LayoutKeysLeaveWorkspaceSet()
    {
        string tableText = File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json"));
        CommandRegistry registry = CommandRegistry.FromTable(tableText);
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        Check(keys.Bindings.All(b => b.Command != "workspace.set") && keys.Radials.Values.SelectMany(r => r.Entries).All(e => e.Command != "workspace.set"),
            "a key or a radial entry still runs workspace.set");
        // Each layout key keeps its key; a named layout keeps its argument and label.
        Binding[] layoutKeys = defaults.Bindings.Where(b => b.Command == "workspace.set").ToArray();
        Check(layoutKeys.Length == 7, "the default layout keys changed: review the overlay");
        foreach (Binding was in layoutKeys)
        {
            Binding now = keys.Bindings.Single(b => b.Key == was.Key && b.Context == was.Context);
            if (was.Argument == "layout:focus") Check(now.Command == "layout.focus.toggle" && now.Argument == null, was.Key + " is not the focus toggle");
            else if (was.Argument == "layout:maximise") Check(now.Command == "layout.maximise.toggle" && now.Argument == null, was.Key + " is not the maximise toggle");
            else Check(now.Command == "work.layout.set" && now.Argument == was.Argument && now.Label == was.Label, was.Key + " is not work.layout.set with its layout");
        }
        Sequence(keys.Radials["radial.workspace"].Entries.Select(e => e.Argument), defaults.Radials["radial.workspace"].Entries.Select(e => e.Argument), "the layout radial's entries changed");
        // The undo classes, from the frozen table: the layout history for the one, the session for the other.
        using (JsonDocument table = JsonDocument.Parse(tableText))
        {
            string Undo(string id) => table.RootElement.GetProperty("commands").EnumerateArray().Single(row => row.GetProperty("id").GetString() == id).GetProperty("undo").GetString()!;
            Equal(Undo("work.layout.set"), "layout", "the undo class of work.layout.set"); Equal(Undo("workspace.set"), "workspace", "the undo class of workspace.set");
        }
        // T and D are let go; theme and density have no single key; the finder has exactly one.
        string[] here = { Keymap.Global };
        Check(keys.Resolve("T", here) == null && keys.Resolve("D", here) == null, "T or D is still bound");
        Check(keys.Bindings.All(b => b.Command != "density.preset.set") && keys.KeysFor("theme.select", "next").Length == 0, "theme or density still has a single key");
        Check(keys.Bindings.Count(b => b.Command == "command.find") == 2 && keys.KeysFor("command.find", null) == "Space, Ctrl+K", "the finder does not have Space and Ctrl+K");
        // Every other default binding stands as it was.
        foreach (Binding was in defaults.Bindings)
            if (was.Command != "workspace.set" && !(was.Context == Keymap.Global && (was.Key == "T" || was.Key == "D")))
                Check(keys.Bindings.Contains(was), "the overlay changed " + was.Key + " in " + was.Context);
    }

    // A14 beside ADR-D02.42 (after the read of block 2). C, X and S are seat keys too. While a seat is held, a plain
    // seat key is the seat's and runs no keymap row; with a modifier, or with no seat held, the view's row runs. A key
    // that types runs no row while a text field holds the focus. The frame's key path asks both before a binding.
    private static void D03A14SeatKeysAndTextKeepTheirKeys()
    {
        string tableText = File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json"));
        CommandRegistry registry = CommandRegistry.FromTable(tableText);
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        string defaultsText = Read("data/design/keymap.json");
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(defaultsText, registry));
        SeatKeys seats = SeatKeys.Read(defaultsText) ?? throw new InvalidOperationException("the default keymap has no seat keys");
        string[] seatKeys = seats.Held.Select(seat => seat.Key).ToArray();
        Sequence(seatKeys, new[] { "Z", "X", "C", "S" }, "the placeholder seat keys changed: review A14's keys");
        // The overlap: over a view, C and X carry the block and protection rows.
        foreach (string view in new[] { "global-view", "local-view" })
        {
            Equal(keys.Resolve("C", new[] { view, Keymap.Global })?.Command, BlockKeys.AddRow, "C over " + view);
            Equal(keys.Resolve("X", new[] { view, Keymap.Global })?.Command, BlockKeys.ProtectRow, "X over " + view);
        }
        // Off the views the letters run nothing.
        foreach (string key in new[] { "C", "X", "Shift+C", "Shift+X", "Shift+E" })
            Equal(keys.Resolve(key, new[] { Keymap.Global })?.Command, (string?)null, key + " off the views");
        // A held seat takes its four plain keys; a modifier makes another key; no held seat takes none.
        foreach (string key in seatKeys)
        {
            Check(KeyMapModel.SeatTakes(seats, true, key), "a held seat does not take " + key);
            Check(!KeyMapModel.SeatTakes(seats, false, key), "a seat key is taken with no seat held: " + key);
            Check(!KeyMapModel.SeatTakes(seats, true, "Shift+" + key), "a held seat takes Shift+" + key);
        }
        Check(!KeyMapModel.SeatTakes(seats, true, "E") && !KeyMapModel.SeatTakes(null, true, "X"), "a key that is no seat key is taken");
        // A key that types: a printing character with no Ctrl, Alt or Meta. Function keys, Escape and chords still act.
        Check(KeyMapModel.TypesText(false, false, false, 'x') && KeyMapModel.TypesText(false, false, false, 'X') && KeyMapModel.TypesText(false, false, false, ' '), "a typed key");
        Check(!KeyMapModel.TypesText(true, false, false, 'z') && !KeyMapModel.TypesText(false, true, false, 'x') && !KeyMapModel.TypesText(false, false, true, 'x'), "a chord types");
        Check(!KeyMapModel.TypesText(false, false, false, 0) && !KeyMapModel.TypesText(false, false, false, 27), "a key with no printing character types");
        // The frame's key path: a held-back key is neither claimed nor run, and a typed key is left to a text field.
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        Check(frame.Contains("public Func<string, bool>? KeyHeldBack { get; set; }", StringComparison.Ordinal)
            && frame.Contains("return KeyHeldBack?.Invoke(key) != true && Keys?.Resolve(key, KeyContexts()) is { } binding && (can == null || can(binding));", StringComparison.Ordinal)
            && frame.Contains("if (KeyHeldBack?.Invoke(key) == true) return false;", StringComparison.Ordinal), "the frame does not hold a key back");
        Check(frame.Contains("public bool TextFocusKeepsKeys { get; set; }", StringComparison.Ordinal)
            && frame.Contains("if (TextFocusKeepsKeys && KeyMapModel.TypesText(key.CtrlPressed, key.AltPressed, key.MetaPressed, key.Unicode)", StringComparison.Ordinal),
            "the frame does not leave a typed key to a text field");
        // The shell holds the seat keys back while the Jumble host holds a seat, and turns the text rule on.
        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        Check(shell.Contains("frame.KeyHeldBack = seatKey => KeyMapModel.SeatTakes(keyMap?.Seats, ShellJumble.Host?.SeatHeld == true, seatKey);", StringComparison.Ordinal),
            "the shell does not hold the seat keys back");
        Check(shell.Contains("frame.TextFocusKeepsKeys = true;", StringComparison.Ordinal), "the shell does not turn the text rule on");
        Check(Read("app/Chrome/Ui/JumbleHost.cs").Contains("public bool SeatHeld => seat.Held;", StringComparison.Ordinal), "the Jumble host does not say a seat is held");
        // The mounted frame's own check presses the keys (the d03-ui lane).
        string ui = Read("app/Live/D03UiA.cs");
        Check(ui.Contains("SeatAndTextKeysOnTheFramesKeyPath(host, frame, fault);", StringComparison.Ordinal), "the d03-ui lane does not press the keys");
    }

    // A14 (ADR-D03.30, ADR-D03.36; the read of block 3): the contexts a key is resolved in. As it was: the host's, the
    // hovered view's, the view hovered last, the global context. Where the host names the routed view's context and no
    // view is hovered and none was, that context stands in, so X resolves to its row on a rail cell from the first
    // press; a hovered view, or the view hovered last, still comes first.
    private static void D03A14AViewKeyOnARailCellBeforeAnyHover()
    {
        static string Chain(IEnumerable<string>? host, string? hovered, string? focused, string? routed = null) => string.Join(" ", Keymap.Chain(host, hovered, focused, routed));
        Equal(Chain(null, null, null), "global", "the chain with nothing hovered");
        Equal(Chain(new[] { "editor" }, "local-view", "global-view"), "editor local-view global-view global", "the chain as it was");
        Equal(Chain(null, "global-view", "global-view"), "global-view global", "a view hovered now and last is named once");
        Equal(Chain(null, null, null, "global-view"), "global-view global", "the routed view stands in");
        Equal(Chain(new[] { "editor" }, null, null, "global-view"), "editor global-view global", "the host's contexts still come first");
        Equal(Chain(null, "local-view", null, "global-view"), "local-view global", "a hovered view comes before the routed one");
        Equal(Chain(null, null, "local-view", "global-view"), "local-view global", "the view hovered last comes before the routed one");

        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry));
        Check(keys.Resolve("X", Keymap.Chain(null, null, null)) == null, "X runs a row with no view context");
        Equal(keys.Resolve("X", Keymap.Chain(null, null, null, "global-view"))?.Command, BlockKeys.ProtectRow, "X with the routed view standing in");
        // No key means one thing in the global context and another over Global, so the stand-in changes no key's row.
        foreach (Binding binding in keys.Bindings.Where(b => b.Context == "global-view"))
            Check(keys.Bindings.All(other => other.Key != binding.Key || other.Context != Keymap.Global), binding.Key + " is bound in the global context and over Global");
    }

    // A14 (ADR-D03.30; D03-S-07, part): on a hovered rail cell X is that orbit's lock. It runs the table's
    // protection.orbit.set where the orbit has no whole lock and protection.orbit.unlock where it has one. Away from
    // the rail, with an argument, or for another row, the key keeps its own row. A position the solver protected keeps
    // its mark through the orbit's lock and unlock.
    private static void D03A14XOnAHoveredRailCell()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string row in new[] { BlockKeys.OrbitSetRow, BlockKeys.OrbitUnlockRow })
            Check(registry.Commands.ContainsKey(row) && BlockKeys.Handles(row), row + " is not a row of the table that the keys carry");
        Equal((BlockKeys.OrbitSetRow, BlockKeys.OrbitUnlockRow), ("protection.orbit.set", "protection.orbit.unlock"), "the table's orbit rows");

        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int working = state.Orbit;
        var set = new BlockSet(state.Atlas); var locks = new PositionLocks(); string said = "";
        string? Do(string command, string? argument = null) => BlockKeys.Run(command, argument, demo, set, locks, null, out said);
        int open = state.Atlas.StageOrder.First(o => o != working && !state.Residuals[o].Protection.HasFlag(ProtectionKinds.Orbit));
        ProtectionKinds given = state.Residuals[open].Protection; string name = OrbitAtlas.Name(open);

        // The key's row on the rail: by what the hovered orbit has now.
        Equal(BlockKeys.OnRail(BlockKeys.ProtectRow, null, open, state), (BlockKeys.OrbitSetRow, name), "X on an unlocked cell");
        Equal(BlockKeys.OnRail(BlockKeys.ProtectRow, null, null, state), null, "X away from the rail");
        Equal(BlockKeys.OnRail(BlockKeys.ProtectRow, "p0003", open, state), null, "X with a position");
        Equal(BlockKeys.OnRail(BlockKeys.ReleaseRow, null, open, state), null, "Shift+X on a cell");
        Equal(BlockKeys.OnRail(BlockKeys.AddRow, null, open, state), null, "C on a cell");
        Equal(Do(BlockKeys.OrbitSetRow, name), null, "the lock");
        Equal(said, $"Locked {name}: whole orbit", "the lock's words");
        Check(state.Residuals[open].Protection == (given | ProtectionKinds.Orbit) && state.Residuals[open].Lock == OrbitLock.Whole, "the orbit is not locked whole");
        Equal(Do(BlockKeys.OrbitSetRow, name), name + " is already locked", "the lock twice");
        Equal(BlockKeys.OnRail(BlockKeys.ProtectRow, null, open, state), (BlockKeys.OrbitUnlockRow, name), "X on a locked cell");
        Equal(Do(BlockKeys.OrbitUnlockRow, name), null, "the unlock");
        Equal(said, $"Unlocked {name}: {Protections.Words(given)}", "the unlock's words");
        Equal(state.Residuals[open].Protection, given, "the orbit's protection after the unlock");
        Equal(Do(BlockKeys.OrbitUnlockRow, name), name + " is not locked", "the unlock twice");

        // Arguments: an orbit of the atlas, and nothing else.
        Equal(BlockKeys.ArgumentReason(BlockKeys.OrbitSetRow, null), BlockKeys.BadOrbit, "no orbit");
        Equal(BlockKeys.ArgumentReason(BlockKeys.OrbitUnlockRow, "p0003"), BlockKeys.BadOrbit, "a position for an orbit");
        Equal(BlockKeys.ArgumentReason(BlockKeys.OrbitSetRow, "O35"), BlockKeys.BadOrbit, "an orbit outside the atlas");
        Equal(BlockKeys.ArgumentReason(BlockKeys.OrbitSetRow, "O07"), null, "an orbit");

        // A position the solver protected keeps its mark through the orbit's lock and unlock, and the lock keeps its
        // own through a release.
        Equal(demo.SetTarget(OrbitAtlas.Position(state.Unfinished()[0])), null, "the Target");
        state.Residual.Protection = ProtectionKinds.Block; string home = OrbitAtlas.Name(working);
        Equal(Do(BlockKeys.ProtectRow), null, "X on the Target");
        Equal(Do(BlockKeys.OrbitSetRow, home), null, "the working orbit's lock");
        Equal(state.Residual.Protection, ProtectionKinds.Block | ProtectionKinds.Position | ProtectionKinds.Orbit, "the working orbit's protection, locked");
        Equal(Do(BlockKeys.OrbitUnlockRow, home), null, "the working orbit's unlock");
        Equal(state.Residual.Protection, ProtectionKinds.Block | ProtectionKinds.Position, "the protected position after the unlock");
        Equal(Do(BlockKeys.OrbitSetRow, home), null, "the working orbit's lock again");
        Equal(Do(BlockKeys.ReleaseRow), null, "Shift+X under the lock");
        Equal(state.Residual.Protection, ProtectionKinds.Block | ProtectionKinds.Orbit, "the lock after the release");
        Equal(Do(BlockKeys.OrbitUnlockRow, home), null, "the last unlock");
        Equal(state.Residual.Protection, ProtectionKinds.Block, "the working orbit's protection at the end");

        // Only a key on a hovered cell is redirected: the solving surface asks the rail (LabSolve.KeyRow, which the
        // d03-ui lane drives), the sample mount hands that on, and the shell asks it on its key path alone, so the key's
        // notice names the row that ran.
        Check(Read("app/Live/LabSolve.cs").Contains("BlockKeys.OnRail(binding.Command, binding.Argument, Rail.Hovered, Demo.State) is { } onRail", StringComparison.Ordinal), "the solving surface does not ask the rail");
        Check(Read("app/Live/SampleMount.cs").Contains("public Binding KeyRow(Binding binding) => Solve.KeyRow(binding);", StringComparison.Ordinal), "the sample mount does not ask the solving surface");
        string shellKeys = Repo("renderer/shell/project/ShellChrome.cs");
        Equal(shellKeys.Split("KeyRow(").Length - 1, 1, "the shell asks the rail off its key path");
        Check(shellKeys.Contains("Binding row = sample?.KeyRow(binding) ?? binding;\n            RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));", StringComparison.Ordinal), "the shell's key path does not ask the rail");
    }

    // D03-P-24 (ADR-D03.32; PV-7): the commit keys. Ctrl+Enter outside the editor raises the table's operation.execute,
    // and inside the editor Ctrl+Shift+Enter does, where Ctrl+Enter previews. operation.preview.commit has no default
    // key, as its frozen row says. A run never shares a key with either commit row (ADR-D01.58).
    private static void D03P24TheCommitKeys()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        registry.Add(new ChromeCommand("script.sweep.ring", "sweep.6cs: ring", "query", new[] { "any" }, ""));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        foreach (Keymap map in new[] { defaults, keys })
        {
            Equal(map.Resolve("Ctrl+Enter", new[] { Keymap.Global })?.Command, "operation.execute", "Ctrl+Enter outside the editor");
            Equal(map.Resolve("Ctrl+Enter", new[] { "global-view", Keymap.Global })?.Command, "operation.execute", "Ctrl+Enter over a view");
            Equal(map.Resolve("Ctrl+Enter", new[] { "editor", Keymap.Global })?.Command, "operation.preview", "Ctrl+Enter in the editor");
            Equal(map.Resolve("Ctrl+Shift+Enter", new[] { "editor", Keymap.Global })?.Command, "operation.execute", "Ctrl+Shift+Enter in the editor");
            Check(map.Resolve("Ctrl+Shift+Enter", new[] { Keymap.Global }) == null, "Ctrl+Shift+Enter is bound outside the editor");
            Check(map.Bindings.All(b => b.Command != "operation.preview.commit"), "operation.preview.commit has a default key");
            Equal(map.KeysFor(KeyRules.Commit, null), "Ctrl+Enter, Ctrl+Shift+Enter", "the commit bar's key hint");
            Equal(KeyRules.RunCommitClashes(map).Count, 0, "a shipped key both runs and commits");
        }
        Equal(KeyRules.Commit, "operation.execute", "the commit row");
        Check(KeyRules.Commits("operation.execute") && KeyRules.Commits("operation.preview.commit") && !KeyRules.Commits("operation.preview"), "the commit rows");
        // A solver's own key on the one-press row is a commit key too, and a run on either commit key is seen.
        const string head = "{ \"format\": \"magic600-design-keymap\", \"version\": 1, \"radials\": {}, \"bindings\": [";
        Keymap own = Keymap.Parse(head + "{ \"key\": \"F9\", \"context\": \"global\", \"command\": \"operation.preview.commit\" }, { \"key\": \"F9\", \"context\": \"editor\", \"command\": \"script.sweep.ring\" } ] }", registry, defaults);
        Sequence(KeyRules.RunCommitClashes(own), new[] { "F9 in editor" }, "a run on the one-press row's key");
        Keymap clash = Keymap.Parse(head + "{ \"key\": \"Ctrl+Shift+Enter\", \"context\": \"editor\", \"command\": \"script.sweep.ring\" }, { \"key\": \"Ctrl+Shift+Enter\", \"context\": \"global\", \"command\": \"operation.execute\" } ] }", registry, defaults);
        Sequence(KeyRules.RunCommitClashes(clash), new[] { "Ctrl+Shift+Enter in editor" }, "a run on the commit key");

        // The hosts: the bar's hint, the editor's commit key and the shell's preview keys all name the commit row.
        foreach (string file in new[] { "app/Live/LabDemo.cs", "app/Live/LabFrame.cs", "app/Live/SampleMount.cs" })
            Check(Read(file).Contains("KeysFor(KeyRules.Commit, null)", StringComparison.Ordinal) && !Read(file).Contains("KeysFor(\"operation.preview.commit\"", StringComparison.Ordinal), file + " hints the one-press row's keys");
        Check(Read("app/Live/LabScripts.cs").Contains("Editor.CommitKey += () => run(KeyRules.Commit, null);", StringComparison.Ordinal), "the editor's commit key raises another row");
        Check(Read("app/Live/LabScripts.cs").Contains("KeyRules.Commits(b.Command)", StringComparison.Ordinal), "a run may be bound on a commit key");
        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        Equal(shell.Split("KeysFor(KeyRules.Commit, null)").Length - 1, 2, "the shell's commit bar hints");
        Check(!shell.Contains("KeysFor(\"operation.preview.commit\"", StringComparison.Ordinal), "the shell hints the one-press row's keys");
        // The frame decides which key a pending preview takes (ChromeFrame.PreviewKey, which the d03-ui lane drives);
        // the shell names the rows.
        Check(shell.Contains("internal static bool PreviewRow(string command) => ShellPreview.Handles(command) || command == RowsA.CommitRow;", StringComparison.Ordinal)
            && shell.Contains("if (Frame.PreviewKey(name, PreviewRow) is not { } binding) return false;", StringComparison.Ordinal), "the shell's preview keys do not take the commit key");
    }

    // A14 (ADR-D03.30; T3-M2-2): E steps the Target to the next unfinished position and passes Buffer A and Buffer B,
    // as Shift+E does, so the step never makes an ill-formed tuple. Naming a buffer's position outright is the
    // solver's own act: its ill-formed tuple is kept and shown, never corrected. K2 P0 (R3): the step runs by its name,
    // the argument "next", and with no argument Set Target names nothing (K2P0Tests).
    private static void D03A14TheTargetStepPassesTheBuffers()
    {
        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State;
        IReadOnlyList<int> open = state.Unfinished();
        int[] free = open.Where(p => p != state.BufferA && p != state.BufferB).ToArray();
        Check(free.Length >= 2 && free.Length == open.Count - 2, "the sample's two buffers are not among its unfinished positions");
        var seen = new List<int>();
        for (int i = 0; i < free.Length; i++)
        {
            int from = state.Target!.Value;
            Equal(demo.SetTarget("next"), null, "E");
            Equal(state.Target, free.Where(p => p > from).DefaultIfEmpty(free[0]).First(), "E's step from " + OrbitAtlas.Position(from));
            Equal(state.Problems().Count, 0, "E left an ill-formed tuple");
            seen.Add(state.Target!.Value);
        }
        Sequence(seen.OrderBy(p => p), free, "one round of E");

        // The solver names a buffer's position: the tuple is ill-formed and stays so until the solver acts. E is such
        // an act, and it goes on from there to a position that is no buffer.
        int a = state.BufferA!.Value;
        Equal(demo.SetTarget(OrbitAtlas.Position(a)), null, "naming Buffer A's position");
        Equal(state.Problems().Single().Text, "Target and Buffer A are one position", "the named Target's tuple");
        Equal(demo.SetTarget("next"), null, "E from a buffer");
        Equal(state.Target, free.Where(p => p > a).DefaultIfEmpty(free[0]).First(), "E's step from Buffer A");
        Equal(state.Problems().Count, 0, "E from a buffer left an ill-formed tuple");

        // With every unfinished position a buffer the step says so, and the Target stays.
        Check(demo.Show("endgame"), "the endgame state");
        state = demo.State; open = state.Unfinished();
        Equal(open.Count, 2, "the endgame's unfinished positions");
        int home = Enumerable.Range(0, state.Facts.Pieces).First(p => !open.Contains(p));
        (state.Target, state.BufferA, state.BufferB) = (home, open[0], open[1]);
        Equal(demo.SetTarget("next"), "every unfinished position in this orbit is a buffer", "E with only buffers left");
        Equal(state.Target, home, "a refused step moved the Target");
        state.BufferB = null;
        Equal(demo.SetTarget("next"), null, "E with one buffer cleared");
        Equal(state.Target, open[1], "E's step to the one free position");
    }

    // A14 (ADR-D03.30; T3-Q4 (A); D03-S-01, S-07 (part), S-10): the core loop's remaining keys. The D03 key overlay
    // binds five keys in the two view contexts and nowhere else, and S stays unbound. On sample data, Shift+E steps the
    // Target through the active block's members in the solver's own order, C and Shift+C add the piece at the Target to
    // the active block and remove it, and X and Shift+X protect and release a position. No key moves a piece.
    private static void D03A14TheCoreLoopsKeys()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        var bound = new[] { ("Shift+E", BlockKeys.NextRow), ("C", BlockKeys.AddRow), ("Shift+C", BlockKeys.RemoveRow), ("X", BlockKeys.ProtectRow), ("Shift+X", BlockKeys.ReleaseRow) };
        foreach ((string key, string row) in bound)
        {
            foreach (string view in new[] { "global-view", "local-view" })
                Equal(keys.Resolve(key, new[] { view, Keymap.Global })?.Command, row, key + " in " + view);
            Check(keys.Resolve(key, new[] { Keymap.Global }) == null && keys.Resolve(key, new[] { "editor", Keymap.Global }) == null, key + " is bound outside the views");
            Check(defaults.Bindings.All(b => b.Key != key), key + " was a default key");
            Check(BlockKeys.Handles(row) && registry.Commands.ContainsKey(row), row + " is not a row of the registry");
        }
        Check(keys.Bindings.All(b => b.Key != "S" && !b.Key.EndsWith("+S", StringComparison.Ordinal)), "S is bound");
        Check(!BlockKeys.Handles("target.current.set") && !BlockKeys.Handles("setup.search"), "the keys carry another row");

        var demo = new SolvingDemo(Atlas); SolvingState state = demo.State; int orbit = state.Orbit;
        IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
        Check(displaced.Count > 0, "the sample state has no displaced piece");
        (int Key, int Value)[] before = displaced.OrderBy(pair => pair.Key).Select(pair => (pair.Key, pair.Value)).ToArray();
        KeyValuePair<int, int> moved = displaced.First(); int away = moved.Value, at = moved.Key;
        int[] still = Enumerable.Range(0, state.Facts.Pieces).Where(piece => !displaced.ContainsKey(piece) && !displaced.Values.Contains(piece)).Take(3).ToArray();
        Equal(still.Length, 3, "the sample orbit's pieces at home");
        var set = new BlockSet(state.Atlas); var locks = new PositionLocks(); string said = "";
        // The sample's buffers are set aside until the step that passes them.
        state.BufferA = null; state.BufferB = null;
        string? Do(string command, string? selected = null, string? argument = null) => BlockKeys.Run(command, argument, demo, set, locks, selected, out said);
        void Aim(int position) => Equal(demo.SetTarget(OrbitAtlas.Position(position)), null, "the Target");
        Block home = set.Home(orbit);

        // An empty block has no member to step to.
        Equal(Do(BlockKeys.NextRow), home.Name + " has no piece yet", "the step through an empty block");
        // C adds the piece at the Target to the active block: by default the working orbit's Home block.
        Aim(still[0]);
        Equal(Do(BlockKeys.AddRow), null, "C");
        Equal(said, $"{OrbitAtlas.Piece(still[0])} added to {home.Name}: 1 piece", "C's words");
        Equal(Do(BlockKeys.AddRow), $"{OrbitAtlas.Piece(still[0])} is already in {home.Name}", "C twice");
        // The piece at the Target, not the position's own: a displaced position holds another piece.
        Aim(at);
        Equal(Do(BlockKeys.AddRow), null, "C on a displaced position");
        Sequence(home.Members, new[] { still[0], away }, "the Home block's members");
        Equal(said, $"{OrbitAtlas.Piece(away)} added to {home.Name}: 2 pieces", "C's count");

        // Shift+E: the member after the piece at the Target, in the order they were added, round to the first; the
        // Target goes to the position that holds the member now.
        Equal(Do(BlockKeys.NextRow), null, "Shift+E");
        Equal(state.Target, still[0], "the step from the last member");
        Equal(said, $"Target: {OrbitAtlas.Position(still[0])}, which holds {OrbitAtlas.Piece(still[0])} of {home.Name}", "Shift+E's words");
        Equal(Do(BlockKeys.NextRow), null, "Shift+E again");
        Equal(state.Target, at, "the step to a displaced member");
        Aim(still[1]);
        Equal(Do(BlockKeys.NextRow), null, "Shift+E from a piece outside the block");
        Equal(state.Target, still[0], "the step from outside the block");
        // A member on Buffer A or Buffer B is passed: a Target there would be no Target. With every member on a
        // buffer the step says so and the Target stays.
        state.BufferA = still[0]; Aim(still[1]);
        Equal(Do(BlockKeys.NextRow), null, "Shift+E past Buffer A");
        Equal(state.Target, at, "the step past a member on Buffer A");
        Equal(state.Problems().Count, 0, "the step left an ill-formed tuple");
        state.BufferB = at; Aim(still[1]);
        Equal(Do(BlockKeys.NextRow), $"every piece of {home.Name} sits on a buffer", "Shift+E with every member on a buffer");
        Equal(state.Target, still[1], "a refused step moved the Target");
        state.BufferA = null; state.BufferB = null;

        // The Library's selected block is the active one: C and Shift+C change it, and the Home block stays.
        Block corner = set.Define("Corner block", orbit, still[2]);
        Aim(still[1]);
        Equal(Do(BlockKeys.AddRow, "Corner block"), null, "C with a block selected");
        Sequence(corner.Members, new[] { still[2], still[1] }, "the selected block's members");
        Sequence(home.Members, new[] { still[0], away }, "the Home block changed");
        Equal(Do(BlockKeys.RemoveRow, "Corner block"), null, "Shift+C");
        Equal(said, $"{OrbitAtlas.Piece(still[1])} removed from Corner block: 1 piece", "Shift+C's words");
        Equal(Do(BlockKeys.RemoveRow, "Corner block"), $"{OrbitAtlas.Piece(still[1])} is not in Corner block", "Shift+C twice");
        // A block of another orbit is refused in the block's own words, and nothing changes.
        int other = state.Atlas.StageOrder.First(id => id != orbit);
        Block far = set.Define("Far block", other, 0);
        Check(Do(BlockKeys.NextRow, "Far block") is { } step && step.Contains("is a block of " + OrbitAtlas.Name(other), StringComparison.Ordinal), "the step into another orbit's block");
        Check(Do(BlockKeys.AddRow, "Far block") is { } add && add.Contains("is a block of " + OrbitAtlas.Name(other), StringComparison.Ordinal), "C on another orbit's block");
        Sequence(far.Members, new[] { 0 }, "another orbit's block changed");

        // X and Shift+X: the position at the Target, or the one the argument names. The orbit keeps the kinds its
        // sample state gave it, and holds the position kind while a position is protected.
        ProtectionKinds given = state.Residual.Protection;
        Aim(at);
        Equal(Do(BlockKeys.ProtectRow), null, "X");
        Equal(said, $"Protected {OrbitAtlas.Position(at)} in {OrbitAtlas.Name(orbit)}: 1 position protected", "X's words");
        Equal(Do(BlockKeys.ProtectRow), OrbitAtlas.Position(at) + " is already protected", "X twice");
        Equal(Do(BlockKeys.ProtectRow, null, OrbitAtlas.Position(still[0])), null, "X with a position");
        Sequence(locks.Held(state, orbit), new[] { at, still[0] }.OrderBy(position => position), "the protected positions");
        Equal(state.Residual.Protection, given | ProtectionKinds.Position, "the orbit's protection while a position is held");
        Equal(Do(BlockKeys.ReleaseRow, null, OrbitAtlas.Position(still[1])), OrbitAtlas.Position(still[1]) + " is not a position you protected", "Shift+X on a free position");
        Equal(Do(BlockKeys.ReleaseRow), null, "Shift+X");
        Equal(said, $"Released {OrbitAtlas.Position(at)} in {OrbitAtlas.Name(orbit)}: 1 position protected", "Shift+X's words");
        Equal(Do(BlockKeys.ReleaseRow, null, OrbitAtlas.Position(still[0])), null, "Shift+X with a position");
        Equal(state.Residual.Protection, given, "the orbit's protection after the last release");
        Equal(locks.Held(state, orbit).Count, 0, "the protected positions after the last release");

        // The rows: the table's own for C, Shift+C, X and Shift+X; the step is the one request.
        Equal((BlockKeys.AddRow, BlockKeys.RemoveRow, BlockKeys.ProtectRow, BlockKeys.ReleaseRow),
            ("block.add_current", "block.remove", "protection.position.protect", "protection.position.release"), "the table's rows");
        // Arguments: the block rows take none; a protection row takes a position of the working orbit.
        Equal(BlockKeys.ArgumentReason(BlockKeys.AddRow, "pc0001"), "nothing to do for pc0001", "an argument to C");
        Equal(BlockKeys.ArgumentReason(BlockKeys.ProtectRow, "seven"), BlockKeys.BadPosition, "a bad position");
        Equal(BlockKeys.ArgumentReason(BlockKeys.ProtectRow, "p0003"), null, "a position");
        Equal(Do(BlockKeys.ProtectRow, null, OrbitAtlas.Position(state.Facts.Pieces)), $"{OrbitAtlas.Name(orbit)} has no position {OrbitAtlas.Position(state.Facts.Pieces)}", "a position outside the orbit");
        // With no Target, C, Shift+C, X and Shift+X say so; Shift+E starts at the block's first member.
        state.Target = null;
        foreach (string row in new[] { BlockKeys.AddRow, BlockKeys.RemoveRow, BlockKeys.ProtectRow, BlockKeys.ReleaseRow })
            Equal(Do(row), BlockKeys.NoTarget, row + " with no Target");
        Equal(Do(BlockKeys.NextRow), null, "Shift+E with no Target");
        Equal(state.Target, still[0], "the step with no Target");
        // No key moved a piece.
        Sequence(state.Displaced(orbit).OrderBy(pair => pair.Key).Select(pair => (pair.Key, pair.Value)), before, "a key moved a piece");
    }

    // The 12 Grip frames of a cap with corners a, b, c, d: the even orders of the four corners, in a list order that
    // follows no path order (the frame numbers are shuffled on purpose).
    private static GripOrder[] D03A15Orders(params int[] corners)
    {
        var orders = new List<GripOrder>();
        int[] at = { 0, 1, 2, 3 };
        foreach (int a in at) foreach (int b in at) foreach (int c in at) foreach (int d in at)
        {
            int[] order = { a, b, c, d };
            if (order.Distinct().Count() != 4) continue;
            int inversions = 0;
            for (int i = 0; i < 4; i++) for (int j = i + 1; j < 4; j++) if (order[i] > order[j]) inversions++;
            if (inversions % 2 != 0) continue;
            orders.Add(new GripOrder((orders.Count * 7 + 3) % 12,
                order.Select((corner, i) => new GripMark(i + 1, (i + 1).ToString(), corners[corner], new double[4])).ToArray(), Array.Empty<GripKey>()));
        }
        return orders.ToArray();
    }

    // A15 (ADR-D03.47; T5-Q4 (1); D03-L-10 (part), D03-C-16): the Grip frame radial's two-key paths. The first key is
    // the present mark of the corner that takes mark 1; the second counts the three other present marks in ascending
    // order and names the one whose corner takes mark 2. The 12 paths reach the 12 frames once each, a path resolves
    // through the corners and not through a list position, and the present frame's path says it is already set.
    private static void D03A15TheGripFramePaths()
    {
        var grip = new GripFrame();
        Equal(grip.Paths().Count, 0, "paths with no grip");
        Equal(grip.PathReason("1 2"), GripFrame.NeedsSession);
        Check(grip.Radial() == null && grip.Selection("1 2") == null, "a radial with no grip");
        GripOrder[] orders = D03A15Orders(7, 9, 11, 13);
        Equal(orders.Length, 12); Equal(orders.Select(order => order.Frame).Distinct().Count(), 12, "the frames' numbers");
        foreach (GripOrder present in orders)
        {
            Check(grip.Set(150, present.Frame, orders) || grip.Frame == present.Frame, "set frame " + present.Frame);
            IReadOnlyList<GripPath> paths = grip.Paths();
            Sequence(paths.Select(path => (path.First, path.Second)), new[] { 1, 2, 3, 4 }.SelectMany(first => new[] { 1, 2, 3 }.Select(second => (first, second))), "the paths' keys");
            // Once each: the 12 paths name the 12 frames.
            Sequence(paths.Select(path => path.Frame!.Value).OrderBy(frame => frame), Enumerable.Range(0, 12), "the paths do not reach each frame once, from frame " + present.Frame);
            foreach (GripPath path in paths)
            {
                // The second key counts the other three marks upward.
                int[] others = new[] { 1, 2, 3, 4 }.Where(mark => mark != path.First).ToArray();
                Equal(path.MarkTwo, others[path.Second - 1]);
                // Through the group: the frame's marks 1 and 2 sit on the corners that carry the two named marks now.
                GripOrder to = orders.Single(order => order.Frame == path.Frame);
                Equal(to.Marks[0].Corner, present.Marks[path.First - 1].Corner);
                Equal(to.Marks[1].Corner, present.Marks[path.MarkTwo - 1].Corner);
                Equal(path.Present, to.Frame == present.Frame);
                string keys = path.First + " " + path.Second;
                Equal(grip.Selection(keys), path.Present ? null : ((int, int)?)(150, to.Frame));
                Equal(grip.PathReason(keys), path.Present ? GripFrame.AlreadySet : null);
            }
            // The present frame is the path 1 1: mark 1 stays, and the lowest other mark, 2, stays.
            Check(paths.Single(path => path.Present) is { First: 1, Second: 1, MarkTwo: 2 }, "the present frame's path");
        }
        // The same keys name another frame once the frame changes: the digits follow the present frame.
        Check(grip.Set(orders[0].Frame) || grip.Frame == orders[0].Frame, "back to the first frame");
        (int Cap, int Frame) before = grip.Selection("3 2")!.Value;
        Check(grip.Set(before.Frame), "the path 3 2 was set");
        Check(grip.Selection("3 2") != before, "the path 3 2 names the same frame from another frame");
        // A frame the cap does not take: its path stays in its place and says why.
        var some = new GripFrame();
        Check(some.Set(150, orders[0].Frame, orders.Take(5).ToArray()), "a cap with five frames");
        Equal(some.Paths().Count, 12); Equal(some.Paths().Count(path => path.Frame != null), 5);
        GripPath missing = some.Paths().First(path => path.Frame == null);
        Equal(some.PathReason(missing.First + " " + missing.Second), GripFrame.NotTaken);
        Equal(some.Selection(missing.First + " " + missing.Second), null);
        // The argument is two digits.
        foreach (string bad in new[] { "", "3", "5 1", "1 4", "0 1", "1 0", "12", "1 2 3", "a b" }) Equal(grip.PathReason(bad), GripFrame.BadPath, bad);
        Equal(grip.PathReason(null), GripFrame.BadPath);
    }

    // A15: the radial is four sectors of three entries. Each entry runs the path row with its two keys, and a menu in
    // sectors is laid out in four stacks, chosen by a path of two keys or by the entry nearest the pointer.
    private static void D03A15TheRadialInSectors()
    {
        var grip = new GripFrame();
        GripOrder[] orders = D03A15Orders(7, 9, 11, 13);
        Check(grip.Set(150, orders[4].Frame, orders), "set the grip");
        RadialMenu menu = grip.Radial()!;
        Equal(menu.Id, GripFrame.RadialRow); Sequence(menu.Sectors!, new[] { 3, 3, 3, 3 }, "the sectors"); Equal(menu.Entries.Count, 12);
        Check(menu.InSectors, "the menu's sectors do not hold its entries");
        Check(menu.Entries.All(entry => entry.Command == GripFrame.PathRow && entry.Label != null), "an entry is not the path row with a label");
        Sequence(menu.Entries.Select(entry => entry.Argument), grip.Paths().Select(path => path.First + " " + path.Second), "the entries' paths");
        Equal(menu.Entries[0].Label, "Set now: 1 and 2 stay");
        Equal(menu.Entries[7].Label, "Mark 3 to 1, 2 to 2");
        // A path's two keys name an entry: the sector, then the entry in it.
        int[] four = { 3, 3, 3, 3 };
        Equal(RadialHold.Entry(1, 1, four), 0); Equal(RadialHold.Entry(3, 2, four), 7); Equal(RadialHold.Entry(4, 3, four), 11);
        foreach ((int first, int second) in new[] { (0, 1), (5, 1), (1, 0), (1, 4) }) Equal(RadialHold.Entry(first, second, four), -1);
        Equal(RadialHold.Where(7, four), (2, 1)); Equal(RadialHold.Where(12, four), (-1, -1)); Equal(RadialHold.Where(-1, four), (-1, -1));
        Equal(RadialHold.Digits(7, four), "32"); Equal(RadialHold.Digits(7, null), "8");
        Equal(RadialHold.PathHint(3, four), "3, then 1 to 3");
        // The four stacks: up, right, down and left, each of three rows; no entry meets another or the hub.
        RadialLayout layout = RadialHold.Layout(four, 182, 39.2, 42);
        Equal(layout.Places.Count, 12);
        Check(layout.Places.Take(3).All(place => place.X == 0 && place.Y < 0) && layout.Places.Skip(3).Take(3).All(place => place.X > 0)
            && layout.Places.Skip(6).Take(3).All(place => place.X == 0 && place.Y > 0) && layout.Places.Skip(9).All(place => place.X < 0), "the stacks' directions");
        for (int s = 0; s < 4; s++) Check(layout.Places[3 * s].Y < layout.Places[3 * s + 1].Y && layout.Places[3 * s + 1].Y < layout.Places[3 * s + 2].Y, "a stack's rows");
        D03A15NothingMeets(layout, 182, 39.2, 42);
        // The ring is the smallest of its steps: one step in, something meets.
        Check(layout.Radius > 42 + 39.2 && layout.ReachX >= layout.Radius + 91 && layout.ReachY > layout.Radius * .8, "the ring's reach");
        // The pointer names the nearest entry, and none inside the hub.
        for (int i = 0; i < 12; i++) Equal(RadialHold.Nearest(layout.Places[i].X + 3, layout.Places[i].Y - 2, layout.Places, 42), i);
        Equal(RadialHold.Nearest(5, 5, layout.Places, 42), -1);
        Equal(RadialHold.Nearest(50, 50, Array.Empty<(double, double)>(), 30), -1);
        // A plain menu is as it was.
        var plain = new RadialMenu("radial.view", "View", Array.Empty<RadialEntry>());
        Check(plain.Sectors == null && !plain.InSectors, "a plain menu has sectors");
        Check(!new RadialMenu("x", "X", menu.Entries, new[] { 3, 3 }).InSectors && !new RadialMenu("x", "X", menu.Entries, new[] { 12, 0 }).InSectors, "sectors that do not hold the entries");
        Equal(RadialHold.Direction(0, 6), (0.0, -0.8));
    }

    private static void D03A15NothingMeets(RadialLayout layout, double width, double height, double dead)
    {
        for (int i = 0; i < layout.Places.Count; i++)
        {
            (double x, double y) = layout.Places[i];
            double nearX = Math.Max(Math.Abs(x) - width / 2, 0), nearY = Math.Max(Math.Abs(y) - height / 2, 0);
            Check(nearX * nearX + nearY * nearY >= dead * dead, $"entry {i + 1} meets the hub");
            for (int j = i + 1; j < layout.Places.Count; j++)
                Check(Math.Abs(x - layout.Places[j].X) >= width || Math.Abs(y - layout.Places[j].Y) >= height, $"entries {i + 1} and {j + 1} meet");
        }
    }

    // A16 (ADR-D03.48; T5-Q5 (2)): the 11 twists of the gripped cap. The eight third-turns stand in inverse pairs, by
    // the mark each pair leaves in place; the three half-turns stand apart. Together with the turn that moves nothing
    // they are the 12 even orders of the four marks, each once.
    private static void D03A16TheElevenTwists()
    {
        var grip = new GripFrame();
        Equal(grip.Twists().Count, 0, "twists with no grip");
        Check(grip.TwistRadial() == null, "a twist radial with no grip");
        GripOrder[] orders = D03A15Orders(7, 9, 11, 13);
        Check(grip.Set(150, orders[4].Frame, orders), "set the grip");
        IReadOnlyList<GripTwist> twists = grip.Twists();
        Sequence(twists.Select(twist => twist.Cycle), new[] { "(234)", "(243)", "(134)", "(143)", "(124)", "(142)", "(123)", "(132)", "(12)(34)", "(13)(24)", "(14)(23)" }, "the twists");
        Sequence(twists.Select(twist => twist.Fixed), new[] { 1, 1, 2, 2, 3, 3, 4, 4, 0, 0, 0 }, "the marks that stay");
        Check(twists.Take(8).All(twist => !twist.Half) && twists.Skip(8).All(twist => twist.Half), "the half-turns are not apart");
        // Each cycle as a map of the marks: where 1, 2, 3 and 4 go.
        int[] Map(string cycle)
        {
            int[] to = { 1, 2, 3, 4 };
            foreach (string part in cycle.Trim('(', ')').Split(")(")) for (int i = 0; i < part.Length; i++) to[part[i] - '1'] = part[(i + 1) % part.Length] - '0';
            return to;
        }
        var maps = twists.Select(twist => Map(twist.Cycle)).ToArray();
        // A pair is a twist and its inverse; a half-turn is its own.
        for (int pair = 0; pair < 4; pair++) for (int mark = 1; mark <= 4; mark++) Equal(maps[2 * pair + 1][maps[2 * pair][mark - 1] - 1], mark);
        for (int half = 8; half < 11; half++) for (int mark = 1; mark <= 4; mark++) Equal(maps[half][maps[half][mark - 1] - 1], mark);
        // The 11 are the even orders that move something, each once: the orders the cap's 12 frames give.
        var even = orders.Select(order => string.Concat(order.Marks.Select(mark => Array.IndexOf(new[] { 7, 9, 11, 13 }, mark.Corner) + 1))).ToHashSet();
        Equal(even.Count, 12);
        Equal(maps.Select(map => string.Concat(map)).Distinct().Count(), 11, "a twist is repeated");
        Check(maps.All(map => even.Contains(string.Concat(map)) && string.Concat(map) != "1234"), "a twist is not an even order that moves something");
        // The same cycle names another rotation in another frame, so the Draft's text carries the frame.
        Equal(grip.TwistText(twists[6]), $"twist(cap 150, frame {orders[4].Frame}, (123))");
        Check(grip.Set(orders[0].Frame), "another frame");
        Equal(grip.TwistText(grip.Twists()[6]), $"twist(cap 150, frame {orders[0].Frame}, (123))");
    }

    // A16: the twist radial is offered in Draft only. Each entry runs the table's append row, as a twist key does, with
    // its twist; the menu is five sectors, a pair for each mark that stays and the half-turns, and nothing meets.
    private static void D03A16TheTwistRadial()
    {
        var grip = new GripFrame();
        Equal(grip.TwistRadialReason(true, null), GripFrame.NeedsSession);
        GripOrder[] orders = D03A15Orders(7, 9, 11, 13);
        Check(grip.Set(150, orders[0].Frame, orders), "set the grip");
        Equal(grip.TwistRadialReason(null, null), GripFrame.NeedsDraft);
        Equal(grip.TwistRadialReason(false, null), GripFrame.DraftOnly);
        Equal(grip.TwistRadialReason(true, "now"), "nothing to do for now");
        Equal(grip.TwistRadialReason(true, null), null);
        RadialMenu menu = grip.TwistRadial()!;
        Equal(menu.Id, GripFrame.TwistRadialRow); Check(menu.InSectors, "the twist radial's sectors do not hold its entries");
        Sequence(menu.Sectors!, new[] { 2, 2, 2, 2, 3 }, "the twist radial's sectors");
        Check(menu.Entries.All(entry => entry.Command == GripFrame.AppendRow), "an entry does not run the table's append row");
        Check(CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json"))).Commands.ContainsKey(GripFrame.AppendRow), "the append row is not the table's");
        Sequence(menu.Entries.Select(entry => entry.Argument), grip.Twists().Select(grip.TwistText), "the entries' twists");
        Equal(menu.Entries[0].Label, "Third-turn (234)"); Equal(menu.Entries[10].Label, "Half-turn (14)(23)");
        // In the Draft an entry's twist joins the active phase, as the row's argument does from a key; in Direct nothing joins.
        var draft = new OperationDraft();
        Check(draft.Append(menu.Entries[6].Argument!) && draft.Count == 1, "the entry's twist did not join the active phase");
        Check(draft.SetRoute("direct") == null && !draft.Append(menu.Entries[7].Argument!) && draft.Count == 1, "a twist joined the Draft in Direct");
        // The paths: 1 to 4 then 1 or 2 for the pairs, 5 then 1 to 3 for the half-turns.
        Equal(RadialHold.Entry(4, 2, menu.Sectors!), 7); Equal(RadialHold.Entry(5, 3, menu.Sectors!), 10); Equal(RadialHold.Entry(4, 3, menu.Sectors!), -1); Equal(RadialHold.Entry(6, 1, menu.Sectors!), -1);
        Equal(RadialHold.Digits(8, menu.Sectors), "51"); Equal(RadialHold.PathHint(5, menu.Sectors!), "5, then 1 to 3"); Equal(RadialHold.PathHint(2, menu.Sectors!), "2, then 1 to 2");
        RadialLayout layout = RadialHold.Layout(menu.Sectors!, 182, 39.2, 42);
        Equal(layout.Places.Count, 11);
        D03A15NothingMeets(layout, 182, 39.2, 42);
        for (int i = 0; i < 11; i++) Equal(RadialHold.Nearest(layout.Places[i].X - 2, layout.Places[i].Y + 3, layout.Places, 42), i);
    }

    // A17 (ADR-D03.49; T5-Q6): radial.edit, the table's row. Its argument names a radial of the keymap and one edit; an
    // entry is a command with its argument; a menu keeps two to eight entries; nothing changes the keymap it reads.
    private static void D03A17RadialEdits()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Check(registry.Commands.ContainsKey(RadialEdits.Row), "radial.edit is not the table's row");
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        RadialMenu view = keys.Radials["radial.view"], spaces = keys.Radials["radial.workspace"];
        string? Edit(string? argument, out RadialMenu? menu, out string said) => RadialEdits.Apply(keys, registry, argument, out menu, out said);
        // Add: the row joins the menu, last.
        Equal(Edit(RadialEdits.Add("radial.view", "help.open", null), out RadialMenu? added, out string said), null);
        Sequence(added!.Entries, view.Entries.Append(new RadialEntry("help.open", null, null)), "the added entry");
        Equal(said, $"{view.Label}: added {registry.Commands["help.open"].Label} ({view.Entries.Count + 1} entries)");
        Check(added.Id == view.Id && added.Label == view.Label && added.Sectors == null, "the edit changed more than the entries");
        Check(keys.Radials["radial.view"].Entries.Count == view.Entries.Count, "the edit changed the keymap it read");
        // An argument makes the entry's label, as a keymap entry with an argument needs one.
        Equal(Edit("radial.view add workspace.set layout:solve", out added, out said), null);
        Equal(added!.Entries[^1], new RadialEntry("workspace.set", "layout:solve", registry.Commands["workspace.set"].Label + ": layout:solve"));
        // Remove and move count from 1.
        Equal(Edit(RadialEdits.Remove("radial.view", 2), out RadialMenu? removed, out said), null);
        Sequence(removed!.Entries, view.Entries.Where((_, i) => i != 1), "the removed entry");
        Equal(Edit(RadialEdits.Move("radial.view", 1, 3), out RadialMenu? moved, out said), null);
        Sequence(moved!.Entries, new[] { view.Entries[1], view.Entries[2], view.Entries[0] }.Concat(view.Entries.Skip(3)), "the moved entry");
        Equal(said, $"{view.Label}: {RadialEdits.LabelOf(registry, view.Entries[0])} moved to place 3");
        // Refusals, each in words.
        foreach (string? bad in new[] { null, "", "radial.view", "radial.view add", "radial.view turn 1 2", "radial.view remove x", "radial.view move 1", "radial.view move 1 2 3" })
            Equal(Edit(bad, out RadialMenu? none, out _), RadialEdits.Usage, bad ?? "no argument");
        Equal(Edit("radial.gone add help.open", out _, out _), "no radial menu is named radial.gone");
        Equal(Edit("grip.frame.radial add help.open", out _, out _), "no radial menu is named grip.frame.radial");
        Equal(Edit("radial.view add no.such.row", out _, out _), "no command is named no.such.row");
        Equal(Edit("radial.view add radial.view", out _, out _), "a radial menu does not hold itself");
        Equal(Edit(RadialEdits.Add("radial.view", view.Entries[0].Command, view.Entries[0].Argument), out _, out _), view.Label + " already holds that entry");
        Equal(Edit("radial.view add workspace.set a|b", out _, out _), "an entry's argument holds no | and no line break");
        Equal(Edit(RadialEdits.Remove("radial.view", view.Entries.Count + 1), out _, out _), $"{view.Label} has no entry {view.Entries.Count + 1}");
        Equal(Edit(RadialEdits.Move("radial.view", 1, 9), out _, out _), $"{view.Label} has no place 9");
        Equal(Edit(RadialEdits.Move("radial.view", 2, 2), out _, out _), "entry 2 is already there");
        // Two to eight: a full menu takes no more, and a menu of two gives none up.
        var own = new KeymapOverrides();
        Keymap grown = keys; int count = spaces.Entries.Count;
        foreach (string row in new[] { "help.open", "command.find", "view.reset", "workspace.reset" }.Take(RadialEdits.Most - count))
        {
            Equal(RadialEdits.Apply(grown, registry, RadialEdits.Add("radial.workspace", row, null), out RadialMenu? more, out _), null);
            own.SetRadial(more!); grown = own.Over(keys, registry);
        }
        Equal(grown.Radials["radial.workspace"].Entries.Count, RadialEdits.Most);
        Equal(RadialEdits.Apply(grown, registry, RadialEdits.Add("radial.workspace", "transient.close", null), out _, out _), RadialEdits.Bounds);
        Keymap shrunk = grown;
        while (shrunk.Radials["radial.workspace"].Entries.Count > RadialEdits.Least)
        {
            Equal(RadialEdits.Apply(shrunk, registry, RadialEdits.Remove("radial.workspace", 1), out RadialMenu? less, out _), null);
            own.SetRadial(less!); shrunk = own.Over(keys, registry);
        }
        Equal(RadialEdits.Apply(shrunk, registry, RadialEdits.Remove("radial.workspace", 1), out _, out _), RadialEdits.Bounds);
    }

    // A17: the keymap file carries the user's radials. The override file holds each edited menu whole, reads back the
    // same, and applies over the defaults; a menu nobody edited is not in it. An edit is one layout-history step,
    // because the layout state holds the override file, and an undo puts the menu back.
    private static void D03A17TheKeymapFileCarriesTheRadials()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var own = new KeymapOverrides();
        string empty = own.ToJson();
        Check(empty.Contains("\"radials\": {},", StringComparison.Ordinal), "an override file with no radial changed its form");
        Equal(RadialEdits.Apply(defaults, registry, "radial.view add workspace.set layout:solve", out RadialMenu? edited, out _), null);
        own.SetRadial(edited!); own.Bind("F6", "global", "help.open");
        string file = own.ToJson();
        Keymap applied = own.Over(defaults, registry);
        Sequence(applied.Radials["radial.view"].Entries, edited!.Entries, "the file's radial over the defaults");
        Sequence(applied.Radials["radial.workspace"].Entries, defaults.Radials["radial.workspace"].Entries, "a radial nobody edited");
        KeymapOverrides back = KeymapOverrides.Parse(file, registry, defaults);
        Equal(back.ToJson(), file);
        Sequence(back.Radials.Keys, new[] { "radial.view" }, "the radials the file carries");
        Equal(back.Bindings.Count, 1);
        // The same file is a key set file: file.keymap.apply's form (A7).
        var sets = new KeySets(defaults, new[] { ("mine", file) }, registry);
        Sequence(sets.Choose("mine").Radials["radial.view"].Entries, edited.Entries, "the key set's radial");
        // One layout step, named for the radial, and undo puts the menu back.
        var room = new Arrangement(); room.Parts[4] = empty;
        LayoutTracker tracker = room.Tracker();
        var kept = new KeymapOverrides();
        tracker.Run(RadialEdits.Step, () => { kept.SetRadial(edited); room.Parts[4] = kept.ToJson(); });
        Sequence(tracker.Layout.Steps.Select(step => step.Name), new[] { "Opened", RadialEdits.Step }, "a radial edit is not one layout step");
        Check(tracker.Execute("layout.undo", null) == null && room.Parts[4] == empty, "an undo did not put the radial back");
        Check(KeymapOverrides.Parse(room.Parts[4], registry, defaults).Radials.Count == 0, "the restored file still carries the radial");
        Check(tracker.Execute("layout.redo", null) == null && KeymapOverrides.Parse(room.Parts[4], registry, defaults).Radials.ContainsKey("radial.view"), "a redo did not bring the radial back");
        // Dropping the own bindings drops the own radials with them.
        own.Clear();
        Equal(own.ToJson(), empty);
    }

    // A18 (ADR-D03.49; T5-Q6 (2)): the radial drag editor's gestures. A drag of an entry to another place, out of the
    // ring, and of a row into it; each has a keyboard twin that asks for the same radial.edit. Each gesture is one
    // edit, so one layout step, and the selection follows the entry.
    private static void D03A18EveryDragHasAKeyboardTwin()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var own = new KeymapOverrides(); Keymap keys = defaults;
        var editor = new RadialEditorModel("radial.view", () => keys);
        int edits = 0;
        void Run(string? argument)
        {
            Check(argument != null, "a gesture asked for nothing");
            Equal(RadialEdits.Apply(keys, registry, argument, out RadialMenu? edited, out _), null);
            own.SetRadial(edited!); keys = own.Over(defaults, registry); editor.After(argument!); edits++;
        }
        RadialMenu at = editor.Menu!; int n = at.Entries.Count;
        var directions = Enumerable.Range(0, n).Select(i => RadialHold.Direction(i, n)).ToArray();
        (double X, double Y) Toward(int entry, double far) => (directions[entry].X * far, directions[entry].Y * far);
        Equal(editor.Selected, 0);
        Check(editor.Left() == null && editor.Right() == RadialEdits.Move("radial.view", 1, 2), "the first entry's twins");
        // The drag of entry 1 onto entry 3's place and its twin, two moves right, end the same.
        (double x, double y) = Toward(2, 100);
        string? drag = editor.DropEntry(0, x, y, directions, 20, 200);
        Equal(drag, RadialEdits.Move("radial.view", 1, 3));
        RadialEdits.Apply(keys, registry, drag, out RadialMenu? dragged, out _);
        Run(editor.Right()); Run(editor.Right());
        Sequence(editor.Menu!.Entries, dragged!.Entries, "two moves right and the drag differ");
        Equal(editor.Selected, 2); Equal(edits, 2);
        // Left is the same drag back by one place.
        Equal(editor.Left(), editor.DropEntry(2, Toward(1, 100).X, Toward(1, 100).Y, directions, 20, 200));
        // Released in the hub or on its own place, an entry stays.
        Check(editor.DropEntry(2, 3, 3, directions, 20, 200) == null && editor.DropEntry(2, x, y, directions, 20, 200) == null, "an entry moved without a place");
        Check(editor.DropEntry(9, x, y, directions, 20, 200) == null, "an entry the menu does not have moved");
        // Out: released beyond the ring's reach, and its twin.
        Equal(editor.DropEntry(2, 300, 0, directions, 20, 200), RadialEdits.Remove("radial.view", 3));
        Equal(editor.Out(), RadialEdits.Remove("radial.view", 3));
        Run(editor.Out());
        Equal(editor.Menu!.Entries.Count, n - 1); Equal(editor.Selected, 2);
        // In: a row released within the ring's reach, and its twin from the list.
        Equal(editor.DropRow("help.open", null, 50, 50, 200), RadialEdits.Add("radial.view", "help.open", null));
        Check(editor.DropRow("help.open", null, 500, 50, 200) == null, "a row released away from the ring joined it");
        Equal(editor.In("help.open", null), RadialEdits.Add("radial.view", "help.open", null));
        Run(editor.In("help.open", null));
        Equal(editor.Menu!.Entries[^1].Command, "help.open"); Equal(editor.Selected, editor.Menu.Entries.Count - 1);
        Check(editor.Right() == null, "the last entry moved right");
        Equal(edits, 4);
        // The row with the radial alone opens the editor; with an edit it does not.
        Equal(RadialEdits.Opens(keys, "radial.view", out string? why), "radial.view"); Equal(why, null);
        Equal(RadialEdits.Opens(keys, "radial.gone", out why), "radial.gone"); Equal(why, "no radial menu is named radial.gone");
        Check(RadialEdits.Opens(keys, "radial.view remove 1", out _) == null && RadialEdits.Opens(keys, null, out _) == null, "an edit opened the editor");
        // A menu that is gone leaves nothing selected.
        var gone = new RadialEditorModel("radial.gone", () => keys);
        Check(gone.Menu == null && gone.Selected == -1 && gone.Left() == null && gone.Right() == null && gone.Out() == null, "a missing menu's twins");
    }

    // ADR-D03.9 (A19; T1-Q5 (a); D03-F-16): every setting of appearance, motion, keys and tuning is one list, each with
    // the panel and the control that hold it, its value and its default.
    private static void D03A19EverySetting()
    {
        Appearance look = TuningLook();
        IReadOnlyList<Setting> plain = SettingsList.Of(look);
        Sequence(plain.Select(s => s.Id), new[] { "appearance.theme", "appearance.density", "appearance.scale", "appearance.contrast", "appearance.character", "appearance.scene",
            "appearance.rewards", "appearance.rewards.first_insertion", "appearance.rewards.first_block", "appearance.rewards.orbit", "appearance.rewards.whole", "appearance.buttons", "appearance.signs", "appearance.checklist", "motion.reduced", "tuning.knob.tone", "tuning.knob.contrast", "tuning.knob.blackLevel", "tuning.knob.accentHue", "tuning.knob.gridIntensity" }, "the settings without keys or tuning");
        Check(plain.All(s => !s.Differs), "a new appearance has a setting that differs: " + string.Join(", ", plain.Where(s => s.Differs).Select(s => s.Id)));
        Check(plain.All(s => s.Panel == SettingsList.AppearancePanel), "without the tuning panel the Appearance panel holds every control");
        Equal(plain.First(s => s.Id == "tuning.knob.tone").Control, "toneKnob", "the knob's control in the Appearance panel");
        // A choice's control is named from its label, as the panel names it: the words run together, with their case.
        Equal(SettingsList.ChoiceControl("Scene look"), "ScenelookChoice", "the name of the scene look's choice");
        Sequence(new[] { "appearance.theme", "appearance.density", "appearance.scene" }.Select(id => plain.First(s => s.Id == id).Control), new[] { "ThemeChoice", "DensityChoice", "ScenelookChoice" }, "the choices' controls");
        Sequence(plain.Select(s => s.Area).Distinct(), new[] { "Appearance", "Motion", "Tuning" }, "the areas without keys");
        Equal(SettingsList.Title("blackLevel"), "Black level", "an id in words");

        // Each control's change shows as its setting's difference, with the default kept.
        look.SetDensity(look.System.Densities.First(d => d != look.System.ShippedDensity)); look.SetDisplayScale(1.25); look.HighContrast = true; look.OtherCharacter = true;
        look.SetSceneLook(ThemeFamily.SceneLooks[1]); look.Rewards = false; look.SetMark(Occasions.Orbit, false); look.PieceButtons = false; look.ReducedMotion = true;
        Knob tone = look.Family.Knobs["tone"]; look.SetKnob("tone", tone.Default == tone.Max ? tone.Min : tone.Max);
        if (look.Themes.Count > 1) look.SetTheme(look.Themes[1].Id);
        IReadOnlyList<Setting> changed = SettingsList.Of(look);
        Sequence(changed.Where(s => s.Differs).Select(s => s.Id), new[] { "appearance.theme", "appearance.density", "appearance.scale", "appearance.contrast", "appearance.character",
            "appearance.scene", "appearance.rewards", "appearance.rewards.orbit", "appearance.buttons", "motion.reduced" }.Skip(look.Themes.Count > 1 ? 0 : 1), "what differs after the changes");
        Setting scale = changed.First(s => s.Id == "appearance.scale");
        Equal(scale.Line, "Display scale: 1.25x", "the scale's line"); Equal(scale.Default, "1.00x", "the scale's default");
        Equal(scale.DefaultLine, "Changed. Default: 1.00x", "the mark's tooltip"); Equal(changed.First(s => s.Id == "tuning.knob.accentHue").DefaultLine, "At its default", "an unchanged knob");
        Equal(changed.First(s => s.Id == "appearance.rewards").Value, "off", "rewards off"); Equal(changed.First(s => s.Id == "appearance.rewards").Default, "on", "rewards are on by default");
        // The knobs belong to a family: the second family's tone is its own, at its default.
        Check(look.Themes.Count < 2 || !changed.First(s => s.Id == "tuning.knob.tone").Differs, "the other family's tone knob reads changed");

        // Where the host follows the system, the family it started with is the default.
        if (look.Themes.Count > 1)
            Check(!SettingsList.Of(look, null, false, look.Themes[1].Id).First(s => s.Id == "appearance.theme").Differs, "the family the window started with reads changed");

        // Keys: the key set, the new-key marks and, where the host keeps them, the solver's own bindings.
        IReadOnlyList<Setting> keyed = SettingsList.Of(TuningLook(), new KeySettings(KeySets.Default, true, true));
        Sequence(keyed.Where(s => s.Area == SettingsList.KeysArea).Select(s => s.Id + "=" + s.Value + (s.Differs ? "*" : "")), new[] { "keys.set=default", "keys.disclosure=on" }, "the keys' settings without a store");
        IReadOnlyList<Setting> own = SettingsList.Of(TuningLook(), new KeySettings("left-hand", false, true, true, 2, 1));
        Sequence(own.Where(s => s.Area == SettingsList.KeysArea).Select(s => s.Id + "=" + s.Value + (s.Differs ? "*" : "")),
            new[] { "keys.set=left-hand*", "keys.disclosure=off*", "keys.own=2 keys, 1 radial menu*" }, "the keys' settings with a store");
        Equal(new KeySettings(KeySets.Default, false, false, true).Own, "none", "no binding of the solver's own");
        Equal(new KeySettings(KeySets.Default, false, false, true, 0, 2).Own, "2 radial menus", "radial menus alone");
        Check(own.Where(s => s.Area == SettingsList.KeysArea).All(s => s.Panel == SettingsList.KeysPanel), "the key map holds the keys' controls");
        // The disclosure's default follows the levels: off before any level opens keys, on after.
        var disclosure = new KeyDisclosure();
        Check(!disclosure.Default && !disclosure.On, "disclosure is on before a level opens keys");
        disclosure.Open(new[] { "view.reset" });
        Check(disclosure.Default && disclosure.On, "a level's keys do not turn disclosure on");
        disclosure.Set("off");
        Check(disclosure.Default && !disclosure.On, "the solver's choice changes the default");

        // Tuning: with the panel, it holds the knobs and every role of the family; an override differs.
        Appearance tuned = TuningLook(); string role = tuned.Family.Roles.Keys.First();
        IReadOnlyList<Setting> withPanel = SettingsList.Of(tuned, null, true);
        Equal(withPanel.Count(s => SettingsList.RoleOf(s) != null), tuned.Family.Roles.Count, "a setting for every role");
        Equal(withPanel.First(s => s.Id == "tuning.knob.tone").Control, "TuningKnob_tone", "the knob's control in the tuning panel");
        Equal(withPanel.First(s => s.Id == "tuning.knob.tone").Panel, Tuning.PanelId, "the knob's panel");
        Check(withPanel.All(s => !s.Differs), "a shipped family has a role that differs");
        tuned.SetOverride(role, new Oklch(.5, .1, 200));
        Setting overridden = SettingsList.Of(tuned, null, true).First(s => SettingsList.RoleOf(s) == role);
        Check(overridden.Differs, "an overridden role does not differ"); Equal(overridden.Value, "0.5 0.1 200", "the override as the panel writes it");
        Equal(overridden.Control, SettingsList.RoleControl(role), "the role's row"); Equal(overridden.Default, "shipped", "the role's default");

        // settings.show: its argument names a setting.
        Equal(SettingsList.Reason(plain, null), SettingsList.NeedsSetting, "no argument"); Equal(SettingsList.Reason(plain, " "), SettingsList.NeedsSetting, "a blank argument");
        Equal(SettingsList.Reason(plain, "appearance.colour"), "no setting is named appearance.colour", "an unknown setting");
        Equal(SettingsList.Reason(plain, "appearance.density"), null, "a setting"); Equal(SettingsList.Reason(null, "appearance.density"), "no setting is named appearance.density", "no settings here");
        Equal(SettingsList.Named(plain, "motion.reduced")?.Control, "ReducedMotion", "the setting by its id");
    }

    // The palette's "Settings" group: every setting is a row after the commands, found by its label, its value, its
    // area, the group's name and the word "changed"; without the host's settings, or its row, the palette is as it was.
    private static void D03A19TheSettingsGroup()
    {
        var registry = CommandRegistry.FromTable(File.ReadAllText(System.IO.Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Appearance look = TuningLook();
        var bare = new PaletteModel(registry, keys, (_, _) => null) { Settings = () => SettingsList.Of(look) };
        int before = bare.Rows("").Count;
        Check(bare.Rows("").All(r => !SettingsList.IsRow(r)), "the table has no settings.show row, and the palette lists settings");
        registry.AddRows(Read("data/design/command-rows-d03.json"));
        var none = new PaletteModel(registry, keys, (_, _) => null);
        Check(none.Rows("").All(r => !SettingsList.IsRow(r)), "a host without settings has settings rows");

        var palette = new PaletteModel(registry, keys, (command, argument) => command == SettingsList.Row ? SettingsList.Reason(SettingsList.Of(look), argument) : null) { Settings = () => SettingsList.Of(look) };
        IReadOnlyList<PaletteRow> all = palette.Rows("");
        int first = all.ToList().FindIndex(SettingsList.IsRow);
        Equal(all.Count - first, 20, "the settings of the group"); Check(first > 0 && all.Skip(first).All(SettingsList.IsRow), "the group does not follow the commands whole");
        Check(all.Take(first).Any(r => r.Command == SettingsList.Row && r.Argument == null && r.Unavailable == SettingsList.NeedsSetting), "the row itself, without a setting, is not listed as unavailable");
        Sequence(all.Skip(first).Take(3).Select(r => r.Label + " | " + r.Location), new[] { "Theme: " + look.Family.Name + " | Settings: Appearance", "Density: " + SettingsList.Title(look.Density) + " | Settings: Appearance",
            "Display scale: 1.00x | Settings: Appearance" }, "a settings row's label and location");
        Check(all.Skip(first).All(r => r.Unavailable == null && !r.Changed), "a settings row is unavailable or marked at the defaults");

        // The search: a label, a value, an area, the group's name and "changed".
        Sequence(palette.Rows("density").Where(SettingsList.IsRow).Select(r => r.Argument), new[] { "appearance.density" }, "found by its label");
        Sequence(palette.Rows("motion").Where(SettingsList.IsRow).Select(r => r.Argument), new[] { "motion.reduced" }, "found by its area");
        Equal(palette.Rows("settings").Count(SettingsList.IsRow), 20, "found by the group's name");
        Equal(palette.Rows("tuning").Count(SettingsList.IsRow), 5, "the tuning knobs");
        Equal(palette.Rows("changed").Count(SettingsList.IsRow), 0, "nothing is changed yet");
        look.SetDisplayScale(1.5); look.ReducedMotion = true;
        Sequence(palette.Rows("changed").Where(SettingsList.IsRow).Select(r => r.Argument + (r.Changed ? "*" : "")), new[] { "appearance.scale*", "motion.reduced*" }, "every value that differs");
        Sequence(palette.Rows("1.50x").Where(SettingsList.IsRow).Select(r => r.Label), new[] { "Display scale: 1.50x" }, "found by its value, read when the palette lists");
        Check(palette.Rows("scale").First(SettingsList.IsRow).Help.Contains("Default: 1.00x"), "the help does not say the default");

        // A pin takes a setting to the pins; use orders the group among itself and never lifts it over a command.
        PaletteRow motion = palette.Rows("reduced motion").First(SettingsList.IsRow);
        palette.Used(motion);
        IReadOnlyList<PaletteRow> used = palette.Rows("");
        Equal(used.ToList().FindIndex(SettingsList.IsRow), first, "a used setting moved the group");
        Equal(used[first].Argument, "motion.reduced", "the used setting leads the group");
        palette.Pin(motion, true);
        Equal(palette.Rows("")[0].Argument, "motion.reduced", "a pinned setting is with the pins");
        palette.Pin(palette.Rows("")[0], false);

        // A setting in a radial menu is one row, the setting's own.
        var overrides = new KeymapOverrides();
        Equal(RadialEdits.Apply(keys, registry, "radial.view add settings.show appearance.density", out RadialMenu? edited, out _), null, "a setting joins a radial menu");
        overrides.SetRadial(edited!);
        palette.Keymap = overrides.Over(keys, registry);
        Check(palette.Keymap.Radials["radial.view"].Entries.Any(e => e.Command == SettingsList.Row && e.Argument == "appearance.density"), "the radial menu does not hold the setting");
        Equal(palette.Rows("").Count(r => r.Command == SettingsList.Row && r.Argument == "appearance.density"), 1, "the setting is listed twice");
        Equal(palette.Rows("density").First(SettingsList.IsRow).Label, "Density: " + SettingsList.Title(look.Density), "the radial entry's label replaced the setting's");
        Check(before > 0, "the bare palette is empty");
    }
}
