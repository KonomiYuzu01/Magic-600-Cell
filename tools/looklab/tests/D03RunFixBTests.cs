using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The acceptance run of 8 December 2026, items A8 and A14: their console tests. Program.cs registers this list once,
// after the tracks' lists. What needs Godot (the slot's buttons, the bars' fields) is pinned in its source here and
// checked in the product window by the run.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03RunFixBTests() => new (string, Action)[]
    {
        ("D03RunFixBRowHelpIsPlainWords", D03RunFixBRowHelpIsPlainWords),
        ("D03RunFixBLateRowTakesItsHelp", D03RunFixBLateRowTakesItsHelp),
        ("D03RunFixBCoreIsTheOneName", D03RunFixBCoreIsTheOneName),
        ("D03RunFixBFillIsOffBeforeThePress", D03RunFixBFillIsOffBeforeThePress),
        ("D03RunFixBSlotButtonsSayWhatTheyDo", D03RunFixBSlotButtonsSayWhatTheyDo),
        ("D03RunFixBCommitLineStays", D03RunFixBCommitLineStays),
        ("D03RunFixBEnterIsSpentByTheSave", D03RunFixBEnterIsSpentByTheSave),
        ("D03RunFixBSampleSignaturesMoveNoProtectedOrbit", D03RunFixBSampleSignaturesMoveNoProtectedOrbit),
        ("D03RunFixBSampleWordIsNothingToSave", D03RunFixBSampleWordIsNothingToSave),
    };

    // A spec id: two capitals or more with a digit (LQ8, PHS.53), a capital-and-digit id with a dot or hyphen (JI.11,
    // T-24, ADR-D03.62, D03-P-16), a capital-and-digit id before a colon (H5:), or one capital with digits (A6).
    private static readonly Regex D03RunFixBSpecId =
        new(@"\b(?:[A-Z]{2,}[A-Z0-9]*\d|[A-Z][A-Z0-9]*[.-][A-Z0-9]*\d|[A-Z]+\d+(?=:)|[A-Z]\d+[a-z]?\b)", RegexOptions.CultureInvariant);

    private static string D03RunFixBTable => File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json"));

    // Look Lab's registry, in LabFrame's order: the table, the draft rows, the setup, History and palette rows, then
    // the display words.
    private static CommandRegistry D03RunFixBLabRegistry()
    {
        CommandRegistry registry = CommandRegistry.FromTable(D03RunFixBTable);
        registry.AddRows(Read("data/design/command-rows-draft.json"));
        SetupRows.AddDrafts(registry, Read("data/design/command-rows-d02.json"));
        HistoryRows.AddDrafts(registry, Read("data/design/command-rows-d03.json"));
        PaletteRows.AddDrafts(registry, Read("data/design/command-rows-d03.json"));
        registry.Relabel(Read("data/design/command-labels.json"));
        return registry;
    }

    // The product shell's registry with D02 on in sample mode, in ShellChrome's order: the display words are read after
    // D02's rows, and D03's and the sample's draft rows are added after them.
    private static CommandRegistry D03RunFixBShellRegistry()
    {
        CommandRegistry registry = CommandRegistry.FromTable(D03RunFixBTable);
        string d02 = Read("data/design/command-rows-d02.json");
        registry.AddRows(d02);
        GripFrame.AddDraftRows(registry, d02);
        registry.Relabel(Read("data/design/command-labels.json"));
        registry.AddRows(Read("data/design/command-rows-d03.json"));
        registry.AddRows(Read("data/design/command-rows-draft.json"));
        SetupRows.AddDrafts(registry, d02);
        ResearchRows.AddDrafts(registry, d02);
        return registry;
    }

    // Every row id of the table and the three draft files, wherever the file lists it.
    private static HashSet<string> D03RunFixBKnownRows()
    {
        var known = new HashSet<string>(StringComparer.Ordinal);
        void Walk(JsonElement e)
        {
            if (e.ValueKind == JsonValueKind.Object)
            {
                if (e.TryGetProperty("id", out JsonElement id) && id.ValueKind == JsonValueKind.String && e.TryGetProperty("kind", out _)) known.Add(id.GetString()!);
                foreach (JsonProperty p in e.EnumerateObject()) Walk(p.Value);
            }
            else if (e.ValueKind == JsonValueKind.Array)
                foreach (JsonElement item in e.EnumerateArray()) Walk(item);
        }
        foreach (string text in new[] { D03RunFixBTable, Read("data/design/command-rows-d02.json"), Read("data/design/command-rows-draft.json"), Read("data/design/command-rows-d03.json") })
        {
            using JsonDocument d = JsonDocument.Parse(text);
            Walk(d.RootElement);
        }
        return known;
    }

    // A14 (and A8): a row's help is plain words in both hosts, with no spec id, and "Check full effect" does not speak
    // of the Jumble's menu word. Every plain help names a row the table or a draft file holds.
    private static void D03RunFixBRowHelpIsPlainWords()
    {
        foreach ((string host, CommandRegistry registry) in new[] { ("Look Lab", D03RunFixBLabRegistry()), ("the shell", D03RunFixBShellRegistry()) })
        {
            string[] spec = registry.Order.Where(id => D03RunFixBSpecId.IsMatch(registry.Commands[id].Help)).ToArray();
            Check(spec.Length == 0, host + ": rows whose help shows spec text: " + string.Join(", ", spec.Take(12)));
            string check = registry.Commands["operation.check"].Help;
            Check(check.Length > 0 && !check.Contains("menu word", StringComparison.OrdinalIgnoreCase) && !check.Contains("solver-supplied", StringComparison.OrdinalIgnoreCase),
                host + ": Check full effect's help speaks of the Jumble's menu word: " + check);
        }
        using JsonDocument labels = JsonDocument.Parse(Read("data/design/command-labels.json"));
        HashSet<string> known = D03RunFixBKnownRows();
        string[] stray = labels.RootElement.GetProperty("help").EnumerateObject().Select(p => p.Name).Where(id => !known.Contains(id)).ToArray();
        Check(stray.Length == 0, "plain help for rows no file holds: " + string.Join(", ", stray));
    }

    // A14: the display words' help reaches a row the host adds after it read them, and an empty help is refused.
    private static void D03RunFixBLateRowTakesItsHelp()
    {
        var registry = new CommandRegistry();
        registry.Add(new ChromeCommand("view.early", "Early", "view", new[] { "any" }, "T-1: early row"));
        registry.Relabel("{\"labels\": {}, \"help\": {\"view.early\": \"Shows the early row.\", \"view.late\": \"Shows the late row.\"}}");
        Equal(registry.Commands["view.early"].Help, "Shows the early row.", "a row already added kept its table help");
        registry.Add(new ChromeCommand("view.late", "Late", "view", new[] { "any" }, "H5: late row"));
        Equal(registry.Commands["view.late"].Help, "Shows the late row.", "a row added later kept its table help");
        Equal(registry.Commands["view.late"].Label, "Late", "the help changed the label");
        Refuse(() => new CommandRegistry().Relabel("{\"labels\": {}, \"help\": {\"view.empty\": \" \"}}"), "view.empty");
    }

    // A8: the draft line says Core, and so does every label and help of the solving rows: no "Macro phase", "After
    // Macro" or "Macro body" in either host. The row that adds a Library macro names the active phase it fills.
    private static void D03RunFixBCoreIsTheOneName()
    {
        string[] old = { "Macro phase", "After Macro", "Macro body" };
        foreach ((string host, CommandRegistry registry) in new[] { ("Look Lab", D03RunFixBLabRegistry()), ("the shell", D03RunFixBShellRegistry()) })
        {
            string[] named = registry.Order.Where(id => old.Any(word => registry.Commands[id].Label.Contains(word, StringComparison.Ordinal) || registry.Commands[id].Help.Contains(word, StringComparison.Ordinal))).ToArray();
            Check(named.Length == 0, host + ": rows that still name the Macro phase: " + string.Join(", ", named));
            Check(registry.Commands["macro.add"].Label.Contains("active phase", StringComparison.Ordinal) && registry.Commands["macro.add"].Help.Contains("Core", StringComparison.Ordinal),
                host + ": the macro row does not name the active phase and Core: " + registry.Commands["macro.add"].Label);
            Check(registry.Commands["view.forecast.select"].Label.Contains("After Core", StringComparison.Ordinal) && registry.Commands["view.effect.scope"].Label.Contains("Core", StringComparison.Ordinal),
                host + ": the forecast or effect scope row does not say Core");
        }
        Check(OperationDraft.Phases[1] == "Core", "the draft's middle phase is not Core");
    }

    // A8: the slot reads why the draft takes no row before any press, and the press gives the same reason. Each reason
    // is the fill button's tooltip under the palette's "Unavailable: " words; a fill the draft takes has its own tip.
    private static void D03RunFixBFillIsOffBeforeThePress()
    {
        var search = new SetupSearch(); search.Run(SetupState(1, true), null);
        Check(search.Current is { Rows.Count: >= 2 }, "the sample at p0001 gives fewer than two rows");
        var draft = new OperationDraft();
        string? empty = search.FillReason(draft);
        Check(empty != null && empty.Contains("Core is empty", StringComparison.Ordinal), "an empty Core is not a reason before the press: " + empty);
        Equal(SetupSearch.FillTip(1, empty), RowGate.Prefix + empty, "the off button's tooltip");
        Equal(search.Fill("1", draft, UserEvent.Click(SetupSearch.FillTitle(1))), empty, "the press gave another reason than the button showed");
        draft.SelectPhase("Core"); draft.Append("twist(cell 3, axis 1, +1)");
        Check(search.FillReason(draft) == null, "a draft with Core reads off");
        Equal(SetupSearch.FillTip(2, null), "Prepare and Cleanup around your Core: row 2 and its inverse (setup.row.use 2)", "the ready button's tooltip");
        Check(search.Fill("1", draft, UserEvent.Click(SetupSearch.FillTitle(1))) == null && search.FillReason(draft) == null, "a row's own fill keeps the next row off");
        draft.Edit("prepare: twist(cell 11, axis 0, +1)");
        Check(search.FillReason(draft) is { } own && own.Contains("your own twists", StringComparison.Ordinal), "the solver's own Prepare is not a reason before the press");
        draft.Edit("prepare: "); draft.Edit("cleanup: "); draft.SetRoute("direct");
        Check(search.FillReason(draft) is { } direct && direct.Contains("Direct", StringComparison.Ordinal), "Direct is not a reason before the press");
        // The slot follows the draft; the solving surface hands it the sample's draft; both hosts' palette gate reads it.
        string slot = Read("app/Chrome/Ui/SetupSlotView.cs");
        Check(slot.Contains("string? why = draft is { } d ? Search.FillReason(d) : null;", StringComparison.Ordinal)
            && slot.Contains("fill.Disabled = why != null; fill.TooltipText = SetupSearch.FillTip(row, why);", StringComparison.Ordinal)
            && slot.Contains("if (draft != null) draft.Changed += follow;", StringComparison.Ordinal), "the slot does not follow the draft's reason");
        Check(Read("app/Chrome/Ui/SolvingSurface.cs").Contains("slot.Draft = Demo.Draft;", StringComparison.Ordinal), "the solving surface does not hand the slot its draft");
        Check(Read("app/Live/SampleMount.cs").Contains("SetupSearch.Use => Solve.Setup.FillReason(Solve.Draft),", StringComparison.Ordinal)
            && Read("app/Live/LabFrame.cs").Contains("SetupSearch.Use => Solves.TryGetValue(frame, out LabSolve? filling) ? filling.Setup.FillReason(filling.Draft) : NotInSample,", StringComparison.Ordinal),
            "a host's palette gate does not read the fill's reason");
    }

    // A8: each of the slot's buttons has a title of its own that says what it does with its row.
    private static void D03RunFixBSlotButtonsSayWhatTheyDo()
    {
        string[] titles = Enumerable.Range(1, 6).SelectMany(row => new[] { SetupSearch.FillTitle(row), SetupSearch.AloneTitle(row) }).ToArray();
        Check(titles.Distinct(StringComparer.Ordinal).Count() == titles.Length, "two of the slot's buttons share a title");
        Check(titles.All(title => title.Length <= 20 && title is not ("Fill" or "Alone")), "a title is long, or a bare Fill or Alone");
        Equal(SetupSearch.FillTitle(3), "Row 3 around Core"); Equal(SetupSearch.AloneTitle(3), "Row 3 alone");
        string slot = Read("app/Chrome/Ui/SetupSlotView.cs");
        Check(slot.Contains("ChromeWidgets.Tool(SetupSearch.FillTitle(i + 1), SetupSearch.FillTip(i + 1, null));", StringComparison.Ordinal)
            && slot.Contains("ChromeWidgets.Tool(SetupSearch.AloneTitle(i + 1), ", StringComparison.Ordinal)
            && !slot.Contains("ChromeWidgets.Tool(\"Fill\"", StringComparison.Ordinal) && !slot.Contains("ChromeWidgets.Tool(\"Alone\"", StringComparison.Ordinal),
            "the slot's buttons do not take their titles");
    }

    // A8: a commit keeps its line on the commit bar, where the preview was, until the next preview; both of the sample's
    // commits (the preview's and Direct's) hand the bar the line the frame says.
    private static void D03RunFixBCommitLineStays()
    {
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        Check(panels.Contains("public void Committed(string? line) { LastCommit = string.IsNullOrWhiteSpace(line) ? null : line; Refresh(); }", StringComparison.Ordinal)
            && panels.Contains("if (p != null) LastCommit = null;", StringComparison.Ordinal)
            && panels.Contains("Label done = ChromeWidgets.Text(LastCommit, \"DimLabel\", true); done.Name = CommittedName;", StringComparison.Ordinal),
            "the commit bar does not keep the commit's line");
        string demo = Read("app/Live/LabDemo.cs");
        int said = demo.IndexOf("frame.Say($\"Committed {entry.Id}: ", StringComparison.Ordinal), direct = demo.IndexOf("frame.Say($\"Direct: committed {entry.Id}: ", StringComparison.Ordinal);
        Check(said >= 0 && direct >= 0 && Regex.Matches(demo, Regex.Escape("Bar.Committed(frame.Message);")).Count == 2
            && demo.IndexOf("Bar.Committed(frame.Message);", said, StringComparison.Ordinal) > said
            && demo.IndexOf("Bar.Committed(frame.Message);", direct, StringComparison.Ordinal) > direct, "a sample commit does not hand the bar its line");
    }

    // A14: one Enter in a name field saves, and the key goes no further (no Command bar); both name fields spend it.
    private static void D03RunFixBEnterIsSpentByTheSave()
    {
        string panels = Read("app/Chrome/Ui/SessionPanels.cs");
        Check(panels.Contains("public static bool Spends(InputEvent e) => e is InputEventKey { Pressed: true, Keycode: Key.Enter or Key.KpEnter };", StringComparison.Ordinal)
            && panels.Contains("if (!Spends(e)) return;", StringComparison.Ordinal) && panels.Contains("if (e.IsEcho()) return;", StringComparison.Ordinal)
            && panels.IndexOf("field.AcceptEvent();", panels.IndexOf("if (!Spends(e)) return;", StringComparison.Ordinal), StringComparison.Ordinal)
               < panels.IndexOf("if (e.IsEcho()) return;", StringComparison.Ordinal),
            "a name field does not spend Enter before it saves");
        Equal(Regex.Matches(panels, Regex.Escape("field.GuiInput += e => NameFieldKeys.SubmitLater(field, e, SubmitName);")).Count, 2, "name fields that spend Enter");
    }

    // A14: the sample's free orbits are drawn on rail orbits no protection holds in the mid-solve or the fresh state, so a
    // Library macro's signature never moves a protected orbit; the locked sample orbit stays on an orbit locked whole.
    // Each drawn orbit has the sample orbit's piece count.
    private static void D03RunFixBSampleSignaturesMoveNoProtectedOrbit()
    {
        var demo = new SolvingDemo(Atlas);
        SolvingState mid = demo.States[0], fresh = demo.States[2];
        Equal(mid.Id, "mid"); Equal(fresh.Id, "fresh");
        for (int i = 0; i < SampleCheck.RailOrbits.Count; i++)
        {
            int orbit = SampleCheck.RailOrbits[i];
            Equal(SampleCheck.Totals[i], Atlas.Orbits[orbit].Pieces, OrbitAtlas.Name(orbit) + "'s piece count");
            if (i == SampleCheck.Locked) Check(mid.Residuals[orbit].Lock == OrbitLock.Whole, "the locked sample orbit is drawn on an orbit the mid-solve state does not lock");
            else Check(mid.Residuals[orbit].Protection == ProtectionKinds.None && fresh.Residuals[orbit].Protection == ProtectionKinds.None,
                OrbitAtlas.Name(orbit) + " is protected, and a free sample orbit is drawn on it");
        }
        IReadOnlyList<int> order = OrbitRailModel.Order(Atlas, false);
        LibraryRecord[] macros = new LibraryModel().Records.Where(r => r.IsMacro).ToArray();
        Check(macros.Length >= 3, "fewer than three sample macros");
        foreach (LibraryRecord m in macros)
        {
            int[] moved = LibraryModel.Signature(m.Word, order).Slots.Where(s => s.Mark == SignatureMark.Moved).Select(s => s.Orbit).ToArray();
            Check(moved.Length > 0, m.Name + " moves nothing");
            foreach (SolvingState state in new[] { mid, fresh })
                Check(moved.All(o => state.Residuals[o].Protection == ProtectionKinds.None),
                    m.Name + " moves a protected orbit in the " + state.Name + " state: " + string.Join(", ", moved.Select(OrbitAtlas.Name)));
        }
    }

    // A14: a preview a sample staged has nothing of the solver's to save; a preview the solver made after it does.
    private static void D03RunFixBSampleWordIsNothingToSave()
    {
        var model = new PreviewModel(); var staging = new SampleStaging();
        Check(staging.SaveReason(model.Pending) == null && !staging.Holds(null), "no preview read as a sample's");
        PreviewSample s = PreviewSamples.All[0]; PreviewCheck check = s.Check();
        staging.Staged(model.Show(Origin.Solver, s.Statement, s.Source, s.Moves, check.Status, check.Reason, check.Effects, check.Protection, 0));
        Check(staging.Holds(model.Pending) && staging.SaveReason(model.Pending) == SampleStaging.NothingToSave, "a sample's preview could be saved");
        PreviewCheck own = SampleCheck.Check(new[] { "twist(cell 3, axis 1, +1)" });
        model.Show(Origin.Solver, "preview operation { prepare {  } core { twist(cell 3, axis 1, +1) } cleanup {  } }", "draft", new[] { "twist(cell 3, axis 1, +1)" },
            own.Status, own.Reason, own.Effects, own.Protection, 10);
        Check(!staging.Holds(model.Pending) && staging.SaveReason(model.Pending) == null, "the solver's own preview read as the sample's");
        string solve = Read("app/Live/LabSolve.cs");
        int sample = solve.IndexOf("{ } fromSample when session.SampleShown.Holds(fromSample) => SampleStaging.NothingToSave,", StringComparison.Ordinal);
        Check(sample > solve.IndexOf("{ Moves.Count: 0 } => LibraryModel.NoWord,", StringComparison.Ordinal) && sample < solve.IndexOf("{ Status: not PreviewStatus.Ready } unready => NotReady(unready),", StringComparison.Ordinal),
            "the save does not refuse a sample's preview, in its place");
        Check(Read("app/Live/LabDemo.cs").Contains("SampleShown.Staged(Preview.Show(Origin.Solver, s.Statement, s.Source, s.Moves, ", StringComparison.Ordinal), "the sample session does not note what a sample staged");
    }
}
