using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// k2-b-finder: Q3.3 (in-place argument forms, prerequisite actions, CallLine round-trip across the table)
// and Q3.2 (one unified finder opened by Ctrl+K everywhere, fixed kind order, 4 per kind + "more", no solve ranking).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FinderTests() => new (string, Action)[]
    {
        (nameof(K2FinderCallLineRoundTripsEveryTableRow), K2FinderCallLineRoundTripsEveryTableRow),
        (nameof(K2FinderInlineFormFieldsAndNavigation), K2FinderInlineFormFieldsAndNavigation),
        (nameof(K2FinderInlineFormValidationCompletionAndRefusal), K2FinderInlineFormValidationCompletionAndRefusal),
        (nameof(K2FinderInlineFormFileFieldUsesFileChoice), K2FinderInlineFormFileFieldUsesFileChoice),
        (nameof(K2FinderPrerequisiteRowOffersFirstAction), K2FinderPrerequisiteRowOffersFirstAction),
        (nameof(K2FinderUnifiedSearchKindsOrderLimitAndMore), K2FinderUnifiedSearchKindsOrderLimitAndMore),
        (nameof(K2FinderCtrlKBoundAndFreeInEditor), K2FinderCtrlKBoundAndFreeInEditor),
        (nameof(K2FinderShellFindUsesOneSearchAndOpensPalette), K2FinderShellFindUsesOneSearchAndOpensPalette),
        (nameof(K2FinderAFirstNeverChangesThePuzzle), K2FinderAFirstNeverChangesThePuzzle),
        (nameof(K2FinderARowStandsByItsId), K2FinderARowStandsByItsId),
        (nameof(K2FinderNamesAreFoundByTheirBeginning), K2FinderNamesAreFoundByTheirBeginning),
        (nameof(K2FinderAKeyCostsNoWalkOfThePuzzle), K2FinderAKeyCostsNoWalkOfThePuzzle),
        (nameof(K2FinderMoreSaysHowMany), K2FinderMoreSaysHowMany),
        (nameof(K2FinderAFieldGetsOnlyNamesItTakes), K2FinderAFieldGetsOnlyNamesItTakes),
        (nameof(K2FinderAFormKeepsWhatWasTyped), K2FinderAFormKeepsWhatWasTyped),
        (nameof(K2FinderEachWordKeepsItsPlace), K2FinderEachWordKeepsItsPlace),
        (nameof(K2FinderAFileFieldHasTheLinesRule), K2FinderAFileFieldHasTheLinesRule),
        (nameof(K2FinderAScriptRowOpensItsTab), K2FinderAScriptRowOpensItsTab),
    };

    private static string K2FinderExampleFor(CommandArgument arg)
    {
        string kind = arg.Kind.TrimEnd('?');
        if (kind.Contains('|'))
        {
            string[] parts = kind.Split('|').Select(p => p.Trim()).ToArray();
            if (!parts.All(p => p.EndsWith("Ref", StringComparison.Ordinal))) return parts[0];
        }
        return kind switch
        {
            "PositionId" => "p0012",
            "PieceId" => "pc0012",
            "CanonicalObjectRef" => "pc0012",
            "OrbitId" => "O05",
            "OrbitIds" => "O05,O06",
            "CapId" or "CellId" => "C15",
            "Bool" => "on",
            "Nat" or "ActionNumber" or "PositiveNat" or "Seed" or "WordPosition" => "7",
            "DisplayScale" or "DisplayRotation" => "1.25",
            "FileRef" or "CheckedFileRef" or "FileDigestRef" => "folder/my \"file\"\\a.6cs",
            "Text" => "my note with spaces and \"quotes\"",
            _ => "sample-value",
        };
    }

    // Q3.3: every row of the command table round-trips through CallLine.Echo -> CallLine.Read -> PaletteModel.Find.
    private static void K2FinderCallLineRoundTripsEveryTableRow()
    {
        string tableText = File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json"));
        CommandRegistry registry = CommandRegistry.FromTable(tableText);
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var model = new PaletteModel(registry, keys, (_, _) => null);
        Check(registry.Order.Count >= 200, "command table too small");
        foreach (string id in registry.Order)
        {
            ChromeCommand cmd = registry.Commands[id];
            // Bare call (no argument).
            string bareEcho = CallLine.Echo(id, null);
            TypedCall? bareRead = CallLine.Read(bareEcho, registry);
            Check(bareRead != null && bareRead.Command == id && bareRead.Argument == null, $"bare round-trip failed for {id}: {bareEcho}");
            IReadOnlyList<PaletteRow> bareFound = model.Find(bareEcho);
            Check(bareFound.Count == 1 && bareFound[0].Command == id && bareFound[0].Argument == null, $"palette Find failed on bare echo for {id}: {bareEcho}");

            // Example argument call for every row that has non-token arguments.
            CommandArgument[] real = cmd.Arguments.Where(a => a.Kind is not ("ActionHint" or "Revision" or "RevisionRef" or "StateRef" or "SessionRef" or "ProvenanceBlock")).ToArray();
            if (real.Length == 0) continue;
            string example = RecordingCall.Is(id)
                ? (id == RecordingCall.Play ? new RecordingCall("my rec", "3").Argument
                    : id == RecordingCall.Convert ? new RecordingCall("my rec", "draft").Argument
                    : new RecordingCall("my rec").Argument)
                : string.Join(CallLine.Join, real.Select(K2FinderExampleFor));
            string echoed = CallLine.Echo(id, example);
            TypedCall? parsed = CallLine.Read(echoed, registry);
            Check(parsed != null && parsed.Command == id && parsed.Argument == example,
                $"CallLine round-trip failed for {id}: echoed={echoed}, parsed={parsed?.Command}|{parsed?.Argument}, expected={example}");
            IReadOnlyList<PaletteRow> found = model.Find(echoed);
            Check(found.Count == 1 && found[0].Command == id && found[0].Argument == example,
                $"PaletteModel.Find failed on echoed call for {id}: echoed={echoed}, got={string.Join(",", found.Select(r => r.Id))}");
        }
        // Quoted empty string and escaped characters also round-trip.
        string emptyEcho = CallLine.Echo("solve.record.note", "");
        TypedCall? emptyRead = CallLine.Read(emptyEcho, registry);
        Check(emptyRead != null && emptyRead.Command == "solve.record.note" && emptyRead.Argument == "", $"empty string round-trip failed: {emptyEcho}");
    }

    private static CommandRegistry K2FinderRegistry()
    {
        CommandRegistry registry = LabRegistry();
        registry.AddRows(Read("data/design/command-rows-d02.json"));
        return registry;
    }

    // Q3.3: inline form classifies argument kinds (number, choice, piece, cap, orbit, file, text),
    // pre-fills partial typed arguments, and preserves the query. Tab and the other keys: D03UiA.K2FinderUiChecks.
    private static void K2FinderInlineFormFieldsAndNavigation()
    {
        CommandRegistry registry = K2FinderRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var model = new PaletteModel(registry, keys, (cmd, arg) =>
            cmd == "session.rollback" && arg == null ? "it needs an action number" :
            cmd == "file.document.open" && arg == null ? "it needs a file" :
            cmd == "jumble.cap.name" && arg == null ? "it needs a cap" : null)
        { Forms = SampleArguments.Form };

        // Number field (session.rollback takes ActionNumber).
        PaletteRow rollback = model.Rows("session.rollback").Single();
        Check(model.OpensForm(rollback), "session.rollback should open inline form");
        PaletteForm numForm = model.OpenForm(rollback, "rollback") ?? throw new Exception("no form for session.rollback");
        Equal(numForm.QueryKept, "rollback");
        Check(numForm.Fields.Any(f => f.FieldKind == ArgumentFieldKind.Number), "session.rollback lacks number field");

        // Choice + Piece fields (buffer.assign takes A|B and PositionId).
        PaletteRow buf = model.All("").First(r => r.Command == "buffer.assign" && r.Argument == null);
        Check(model.OpensForm(buf), "buffer.assign should open inline form");
        PaletteForm bufForm = model.OpenForm(buf, "buffer b") ?? throw new Exception("no form for buffer.assign");
        Equal(bufForm.Fields.Count, 2, "buffer.assign field count");
        Equal(bufForm.Fields[0].FieldKind, ArgumentFieldKind.Choice, "role field kind");
        Sequence(bufForm.Fields[0].Choices, new[] { "A", "B" }, "role choices");
        Equal(bufForm.Fields[1].FieldKind, ArgumentFieldKind.Piece, "position field kind");
        // Partial typed role "b" pre-fills field 0 and focuses field 1.
        Equal(bufForm.Values[0], "B", "pre-filled role");
        Equal(bufForm.ActiveField, 1, "active field advances to missing field");


        // Cap field (jumble.cap.name).
        PaletteRow cap = model.Rows("jumble.cap.name").Single();
        PaletteForm capForm = model.OpenForm(cap, "name a cap") ?? throw new Exception("no form for jumble.cap.name");
        Equal(capForm.Fields[0].FieldKind, ArgumentFieldKind.Cap, "cap field kind");

        // File field (file.document.open).
        PaletteRow open = model.Rows("file.document.open").Single();
        PaletteForm fileForm = model.OpenForm(open, "open doc") ?? throw new Exception("no form for file.document.open");
        Equal(fileForm.Fields[0].FieldKind, ArgumentFieldKind.File, "file field kind");
    }

    // Q3.3: validation, completion for piece/cap/orbit, keeping typed values on refusal with per-field reason,
    // and canonical CallPreview matching CallLine.Read.
    private static void K2FinderInlineFormValidationCompletionAndRefusal()
    {
        CommandRegistry registry = K2FinderRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var model = new PaletteModel(registry, keys, (_, _) => null)
        {
            Forms = LiveArguments.Form,
            Complete = (field, prefix) => field.FieldKind == ArgumentFieldKind.Piece
                ? new[] { "O30.C1.bad", "O30.C2.abc", "@O30.C1.bad" }.Where(n => n.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)).ToArray()
                : Array.Empty<string>(),
        };

        // Piece completion & validation.
        PaletteRow locate = model.Rows("object.locate").Single();
        PaletteForm locForm = model.OpenForm(locate, "locate") ?? throw new Exception("no form for object.locate");
        Sequence(locForm.Completions(0, model.Complete), new[] { "O30.C1.bad", "O30.C2.abc", "@O30.C1.bad" });
        locForm.SetValue(0, "not-a-piece");
        var (badArg, badOk) = locForm.Validate();
        Check(!badOk && badArg == null, "invalid piece should be refused");
        Equal(locForm.Values[0], "not-a-piece", "typed value must stay after refusal");
        Check(!string.IsNullOrWhiteSpace(locForm.Errors[0]), "reason must appear below field 0");

        locForm.SetValue(0, "O30.C1.bad");
        var (goodArg, goodOk) = locForm.Validate();
        Check(goodOk && goodArg == "O30.C1.bad", "valid piece should pass");
        Equal(locForm.CallPreview(), "object.locate(\"O30.C1.bad\");", "form preview must match CallLine.Echo");
        Check(CallLine.Read(locForm.CallPreview(), registry) is { Command: "object.locate", Argument: "O30.C1.bad" }, "preview must parse back");

        // Cap completion in cap-id order.
        PaletteRow capRow = model.Rows("jumble.cap.name").Single();
        PaletteForm capForm = model.OpenForm(capRow, "cap") ?? throw new Exception("no form for jumble.cap.name");
        capForm.SetValue(0, "C15");
        var capHits = capForm.Completions(0);
        Check(capHits.Count > 1 && capHits[0] == "C15" && capHits[1] == "C150", "cap completion order: " + string.Join(",", capHits));

        // Host refusal keeps typed values and maps reason below the field it concerns.
        PaletteRow bufRow = model.All("").First(r => r.Command == "buffer.assign" && r.Argument == null);
        PaletteForm bufForm = model.OpenForm(bufRow, "buffer") ?? throw new Exception("no form for buffer.assign");
        bufForm.SetValue(0, "B");
        bufForm.SetValue(1, "@O30.C1.bad");
        bufForm.ApplyRefusal(registry.Commands["buffer.assign"].Label, "Assign Buffer A or B: place @O30.C1.bad is already the Target");
        Equal(bufForm.Values[0], "B", "field 0 kept after host refusal");
        Equal(bufForm.Values[1], "@O30.C1.bad", "field 1 kept after host refusal");
        Check(bufForm.Errors[0] == null && bufForm.Errors[1] != null && bufForm.Errors[1]!.Contains("Target", StringComparison.Ordinal),
            $"refusal should land below field 1: err0={bufForm.Errors[0]}, err1={bufForm.Errors[1]}");
    }

    // Q3.3: file argument field validates through FileChoice (refusing traversal, device names, missing files) and keeps typed input.
    private static void K2FinderInlineFormFileFieldUsesFileChoice()
    {
        using var folder = new TestFolder();
        string goodPath = Path.Combine(folder.Path, "demo.6cs");
        File.WriteAllText(goodPath, "edition \"6cs-1\";\n");

        CommandRegistry registry = LabRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        var model = new PaletteModel(registry, keys, (cmd, arg) => cmd == "file.document.open" && arg == null ? "it needs a file" : null);
        PaletteRow openRow = model.Rows("file.document.open").Single();
        PaletteForm form = model.OpenForm(openRow, "open") ?? throw new Exception("no form for file.document.open");

        (string? Path, string? Why) Resolve(string typed, bool mustExist) => FileChoice.ResolveTyped(folder.Path, folder.Path, typed, unitMode: true, mustExist: mustExist);

        form.SetValue(0, "../escape.6cs");
        var (_, okEscape) = form.Validate(Resolve);
        Check(!okEscape && form.Values[0] == "../escape.6cs" && form.Errors[0] != null, "traversal must be refused by FileChoice and keep text");

        form.SetValue(0, "CON.6cs");
        var (_, okDev) = form.Validate(Resolve);
        Check(!okDev && form.Errors[0] != null, "device name must be refused by FileChoice");

        form.SetValue(0, "demo.6cs");
        var (arg, okGood) = form.Validate(Resolve);
        Check(okGood && arg == Path.GetFullPath(goodPath) && form.Errors[0] == null, $"valid file should pass: ok={okGood}, err={form.Errors[0]}");
    }

    // Q3.3: when something must be done elsewhere first (e.g. History must be open), the row says so and offers a button that does it.
    private static void K2FinderPrerequisiteRowOffersFirstAction()
    {
        CommandRegistry registry = LabRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        bool historyOpen = false;
        var model = new PaletteModel(registry, keys, (cmd, _) => cmd == HistoryViews.CloseRow && !historyOpen ? HistoryViews.NotOpen : null);

        PaletteRow closeHistory = model.Rows("view.close").Single();
        PalettePrerequisite? pre = model.NeedsFirst(closeHistory);
        Check(pre != null && pre.ButtonLabel == "Open History first" && pre.Command == HistoryViews.OpenRow,
            $"expected Open History first prerequisite, got: {pre}");
        Check(!model.OpensForm(closeHistory), "prerequisite row should offer its button, not an argument form");

        // Running the prerequisite clears the block.
        historyOpen = true;
        Equal(model.NeedsFirst(closeHistory), null, "prerequisite clears once History is open");
        Equal(model.Why(closeHistory), null, "row is now available");

        // Explore mode blocking a commit row offers "Leave Explore first".
        var exploreModel = new PaletteModel(registry, keys, (cmd, _) => cmd == "operation.execute" ? ExploreState.CommitRefusal : null);
        PaletteRow commit = exploreModel.Rows("operation.execute").Single();
        PalettePrerequisite? expPre = exploreModel.NeedsFirst(commit);
        Check(expPre != null && expPre.Command == "explore.set" && expPre.Argument == "off" && expPre.ButtonLabel.Contains("Explore", StringComparison.Ordinal),
            $"expected Explore prerequisite, got: {expPre}");
    }

    // Q3.2: unified finder finds commands, pieces, places, caps, scripts, macros, and help topics;
    // each row begins with its kind; fixed kind order; at most 4 per kind before "more"; expanding "more" keeps query; no solve ranking.
    private static void K2FinderUnifiedSearchKindsOrderLimitAndMore()
    {
        CommandRegistry registry = K2FinderRegistry();
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        HelpCatalog help = HelpCatalog.Load(
            Path.Combine(Root, "docs/progress/1.0/glossary/terms.json"),
            FileAt("data/design/help-figures.json"),
            registry);
        string[] pieces = { "O30.C1.bad", "O30.C1.bac", "O30.C1.ba", "O30.C1.b", "O30.C1.bcd", "O30.C1.bca" };
        var scripts = new (string Word, string Name)[] { ("cell_scan.6cs", "cell_scan.6cs"), ("cap_check.6cs", "cap_check.6cs") };
        string[] macros = { "corner_comm", "cap_turn", "cycle_3", "cell_swap", "cleanup_pair" };

        var model = new PaletteModel(registry, keys, (_, _) => null)
        {
            Finder = (q, wanted) => FinderSources.Search(q, wanted, K2FinderNames(pieces), c => CapNaming.Cell(c), scripts, macros, help),
        };

        // Query "C1" matches Commands (if any), Pieces (6 -> 4 + more), Places (6 -> 4 + more), Caps (C1, C10..C19, C100.. -> 4 + more).
        IReadOnlyList<PaletteRow> hits = model.Find("C1");
        Check(hits.Any(r => r.KindTag == "Piece"), "missing Piece hits");
        Check(hits.Any(r => r.KindTag == "Place"), "missing Place hits");
        Check(hits.Any(r => r.KindTag == "Cap"), "missing Cap hits");

        // Fixed order of kinds.
        int[] kindIndices = hits.Select(r => PaletteModel.KindOrder.ToList().IndexOf(r.KindTag)).ToArray();
        Check(kindIndices.All(i => i >= 0), "every row must have a known KindTag");
        for (int i = 1; i < kindIndices.Length; i++)
            Check(kindIndices[i] >= kindIndices[i - 1], $"kind order violated at {i}: {hits[i - 1].KindTag} before {hits[i].KindTag}");

        // At most 4 items of a kind before a "more" row.
        foreach (string kind in new[] { "Piece", "Place", "Cap" })
        {
            PaletteRow[] group = hits.Where(r => r.KindTag == kind).ToArray();
            Equal(group.Count(r => !r.IsMore), PaletteModel.KindLimit, $"{kind} must cap at 4 before more");
            Equal(group.Count(r => r.IsMore), 1, $"{kind} must have one more row");
            Check(group[^1].IsMore && group[^1].Argument == kind, $"{kind} more row must be last in group");
        }
        // Caps come in cap-id order (C1, C10, C11, C12), never ranked by solve helpfulness.
        Sequence(hits.Where(r => r.KindTag == "Cap" && !r.IsMore).Select(r => r.Argument), new[] { "C1", "C10", "C11", "C12" }, "cap order");

        // Expanding "more" shows all items of that kind and keeps other kinds capped.
        model.ExpandKind("Piece");
        IReadOnlyList<PaletteRow> expanded = model.Find("C1");
        Equal(expanded.Count(r => r.KindTag == "Piece" && !r.IsMore), 6, "expanded Piece shows all 6");
        Equal(expanded.Count(r => r.KindTag == "Piece" && r.IsMore), 0, "expanded Piece has no more row");
        Equal(expanded.Count(r => r.KindTag == "Cap" && !r.IsMore), 4, "unexpanded Cap stays capped at 4");

        // Query "cap" finds Commands, Scripts ("cap_check.6cs"), Macros ("cap_turn"), and Help topics ("cap").
        IReadOnlyList<PaletteRow> capAll = model.Find("cap");
        Check(capAll.Any(r => r.KindTag == "Command"), "cap finds commands");
        Check(capAll.Any(r => r.KindTag == "Script" && r.Label.Contains("cap_check.6cs", StringComparison.Ordinal)), "cap finds scripts");
        Check(capAll.Any(r => r.KindTag == "Macro" && r.Label == "cap_turn"), "cap finds macros");
        Check(capAll.Any(r => r.KindTag == "Help"), "cap finds help topics");
        // Changing query resets expansion.
        Check(!model.IsExpanded("Piece"), "new query resets expanded kinds");
    }

    // Q3.2: Ctrl+K opens command.find everywhere in keymap.json, Space stays bound, and Ctrl+K is free in editor keys.
    private static void K2FinderCtrlKBoundAndFreeInEditor()
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" })
            registry.AddRows(Read(rows));
        Keymap defaults = Keymap.Parse(Read("data/design/keymap.json"), registry);
        Keymap overlaid = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, defaults);
        foreach (Keymap km in new[] { defaults, overlaid })
        {
            Equal(km.Resolve("Ctrl+K", new[] { Keymap.Global })?.Command, "command.find", "Ctrl+K in global");
            Equal(km.Resolve("Ctrl+K", new[] { "editor", Keymap.Global })?.Command, "command.find", "Ctrl+K in editor");
            Equal(km.Resolve("Space", new[] { Keymap.Global })?.Command, "command.find", "Space still opens finder");
        }
        // Ctrl+K is not claimed as a typing character or a text field key so ChromeFrame routes it even when TextEdit/CodeEdit has focus.
        Check(!KeyMapModel.TypesText(true, false, false, 'k'), "Ctrl+K must not be treated as plain text");
        Check(!KeyMapModel.FieldKeeps("Ctrl+K"), "Ctrl+K must reach window from text/code fields");
        // Editor's own key handlers do not steal Ctrl+K.
        foreach (string editorFile in new[] { "renderer/shell/project/Editor/EditorRunKey.cs", "renderer/shell/project/Editor/EditorPanel.cs", "tools/looklab/app/Chrome/Ui/ScriptPanels.cs" })
            Check(!Regex.IsMatch(Repo(editorFile), @"Key\.K\b|Ctrl\+K\b"), $"{editorFile} conflicts with Ctrl+K");
    }

    // Q3.2: ShellAdapters.Find.cs is the one piece/place search, wires the unified finder on CommandPalette, and its old FindField opens this one.
    // Note: ShellAdapters.Find.cs is in renderer/shell/project (compiled by build_shell.py, not LookLab.Tests), so wiring is checked here by source + build_shell.py.
    private static void K2FinderShellFindUsesOneSearchAndOpensPalette()
    {
        string find = Repo("renderer/shell/project/ShellAdapters.Find.cs");
        Check(find.Contains("palette.Model.Finder =", StringComparison.Ordinal), "FindAdapter does not wire unified Finder on palette");
        Check(find.Contains("FinderSources.Search(", StringComparison.Ordinal), "FindAdapter does not delegate to FinderSources.Search");
        Check(find.Contains("PlainField.Asks(field, (text, byKeyboard) => OpenUnified(seat, text, byKeyboard));", StringComparison.Ordinal), "FindField does not open the unified palette on a click or Enter alone");
        // No run without a host reaches these lines; what each of them does is held by a run elsewhere.
        K2P4InOrder(find, "what the shell gives the palette", "palette.Model.Finder = (query, wanted) => FinderSources.Search(query, wanted, PlaceNames.Beginning,", "FinderSources.Names(field, typed, PlaceNames.Beginning);",
            "palette.ResolveFile = SessionServices.Typed;", "palette.Files = FileDialogs.Files;", "palette.Notices = () => (seat.Frame.Said, seat.Frame.Message, seat.Frame.MessageWarns);");
        Check(!find.Contains("PlaceNames.Known", StringComparison.Ordinal) && !find.Contains("CorePlaces.Pieces", StringComparison.Ordinal), "the finder walks the whole puzzle at a key");
        Check(!find.Contains("field.TextSubmitted += name => seat.Run(Found.Row", StringComparison.Ordinal), "old separate FindField direct search still remains");
        Equal(Regex.Matches(find, @"SolveFind\s+_find\s*=\s*new\b|new\s+SolveFind\b").Count, 1, "must keep exactly one SolveFind");
    }

    private static Func<string, int, (IReadOnlyList<string> Names, int Total)> K2FinderNames(params string[] pieces) => (text, most) =>
    {
        string[] all = pieces.Where(p => text.Length > 0 && (p.StartsWith(text, StringComparison.OrdinalIgnoreCase) || p[(p.IndexOf('.') + 1)..].StartsWith(text, StringComparison.OrdinalIgnoreCase))).ToArray();
        return (all.Take(most).ToArray(), all.Length);
    };

    private static PaletteModel K2FinderModel(Func<string, string?, string?>? why = null)
    {
        CommandRegistry registry = K2FinderRegistry();
        return new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), why ?? ((_, _) => null)) { Forms = LiveArguments.Form };
    }

    // Never: "... first" that commits. Enter on the row and Enter again runs it, and it had turned Jumble on or made a new solve.
    private static void K2FinderAFirstNeverChangesThePuzzle()
    {
        string[] reasons =
        {
            HistoryViews.NotOpen, "there is no history", ExploreState.CommitRefusal, "commits are paused in Explore", LiveSeatHold.NoCap, "no cap is named",
            SolveRail.JumbleOff, "these rows need Jumble on", SessionRows.NoSession, "no solve is open", SolveMacros.NeedsMacro,
        };
        string reason = ""; PaletteModel model = K2FinderModel((_, _) => reason); CommandRegistry registry = K2FinderRegistry();
        string Kind(string command) => registry.Commands[command].Kind;
        IReadOnlyList<PaletteRow> rows = model.All(""); Check(rows.Count > 200 && registry.Commands.Values.Count(c => c.Kind == "commit") >= 20, "the test does not see the whole table");
        var offered = new HashSet<string>(StringComparer.Ordinal);
        foreach (string one in reasons)
        {
            reason = one;
            foreach (PaletteRow row in rows)
                if (model.NeedsFirst(row, one) is { } first) { offered.Add(first.Command); Check(Kind(first.Command) is "view" or "query" or "workspace", $"\"{one}\" on {row.Id} offers {first.Command}, a {Kind(first.Command)} row"); }
        }
        Check(offered.Contains("explore.set") && offered.Contains(SolveMacros.OpenRow), "the rows that lead somewhere are offered still: " + string.Join(", ", offered));
        foreach (string one in new[] { SolveRail.JumbleOff, SessionRows.NoSession }) Equal(model.NeedsFirst(rows[0], one), null, "the reason alone is said: " + one);
        // The rule stands whoever offers the row, the host too.
        foreach (ChromeCommand command in registry.Commands.Values)
        {
            model.Prerequisite = (_, why) => new PalettePrerequisite(why ?? "", "Do it first", command.Id);
            Equal(model.NeedsFirst(rows[0], "no") != null, command.Kind is "view" or "query" or "workspace", $"the host offers {command.Id}, a {command.Kind} row");
        }
    }

    // Never: a form, or a refusal, under another row's name. A run ranks the rows anew, so the row's number is another row's.
    private static void K2FinderARowStandsByItsId()
    {
        PaletteModel model = K2FinderModel(); IReadOnlyList<PaletteRow> before = model.Find("set"); Check(before.Count > 14, "few rows");
        PaletteRow row = before[^1]; model.Used(row);
        IReadOnlyList<PaletteRow> after = model.Find("set"); Check(after[before.Count - 1].Id != row.Id, "the run did not rank the rows anew");
        var (rows, at) = PaletteModel.Standing(after, row);
        Equal((rows[at].Id, rows.Count), (row.Id, after.Count)); int first = LongLists.PaletteFirst(at, rows.Count, 4); Check(at >= first && at < first + 4, "the row is not in the rows that are built");
        PaletteRow gone = model.Typed("orbit.switch", "O05")!; (rows, at) = PaletteModel.Standing(after, gone);
        Equal((rows[at].Id, at, rows.Count), (gone.Id, 0, after.Count + 1), "a row that the search has no more");
    }

    // Never: a name that the finder leaves out or makes up. Every beginning is held against the names of all the pieces.
    private static void K2FinderNamesAreFoundByTheirBeginning()
    {
        Equal(PlaceNames.Beginning("C64.d", 4).Total, 0, "there are no places yet");
        PlaceNames.Take(StripPlaces.Load(Path.Combine(Root, "assets")));
        try
        {
            string[] all = Enumerable.Range(0, CorePlaces.Pieces).Select(piece => PlaceNames.Known(piece)!).ToArray();
            // A centre has no orbit in its name.
            string Cell(string name) => name[0] == 'O' ? name[(name.IndexOf('.') + 1)..] : name;
            foreach (string text in new[] { "O33.C64.d", "o33.c64.d", "C64.d", "C64.", "C64", "C6", "C600.ab", "O0", "O3", "O03.", "O30.C", "O30.C1", "O30.C1.", "O30.C1.ba", "O00.C1.a", "C1.0" })
            {
                bool orbit = text.StartsWith("O", StringComparison.OrdinalIgnoreCase);
                string[] want = all.Where(name => (orbit ? name : Cell(name)).StartsWith(text, StringComparison.OrdinalIgnoreCase)).ToArray();
                var (names, total) = PlaceNames.Beginning(text, 100000 * 2);
                Equal(total, want.Length, "how many begin as " + text); Check(names.ToHashSet().SetEquals(want), "not the names that begin as " + text);
                Check(PlaceNames.Beginning(text, 3) is var few && few.Total == total && few.Names.SequenceEqual(names.Take(3)), "the first of " + text);
            }
            Equal(PlaceNames.Beginning("C64.d", 1).Names[0], "O33.C64.d", "a whole name comes before the longer ones");
        }
        finally { PlaceNames.Take(null); }
    }

    // Never: a walk over every piece at a key. What it makes is counted, since a clock says another number each time.
    private static void K2FinderAKeyCostsNoWalkOfThePuzzle()
    {
        PlaceNames.Take(StripPlaces.Load(Path.Combine(Root, "assets")));
        try
        {
            long Made(Action act) { act(); long at = GC.GetAllocatedBytesForCurrentThread(); act(); return GC.GetAllocatedBytesForCurrentThread() - at; }
            foreach (string text in new[] { "set target", "cap", "jumble", "o", "c", "macro", "C601", "C0", "O99", "C64.x", "help" })
                Check(PlaceNames.Beginning(text, 4).Total == 0 && Made(() => PlaceNames.Beginning(text, 4)) < 60_000, "a text that begins no name costs " + text);
            foreach (string text in new[] { "O3", "C1", "C1.a", "O30.C1.b" }) { long made = Made(() => PlaceNames.Beginning(text, 4)); Check(made < 120_000, $"\"{text}\" makes {made} bytes"); }
            // "c" names every cap: only the rows that are shown are made.
            int labels = 0; string Label(int cap) { labels++; return CapNaming.Cell(cap); }
            FinderFound found = FinderSources.Search("c", _ => 4, PlaceNames.Beginning, Label);
            Equal((labels, found.Entries.Count(e => e.Kind == "Cap"), found.Totals["Cap"]), (4, 4, CapLayout.Caps));
        }
        finally { PlaceNames.Take(null); }
    }

    // Never: "1 more" where thousands match, or "Show all 5" of them.
    private static void K2FinderMoreSaysHowMany()
    {
        PlaceNames.Take(StripPlaces.Load(Path.Combine(Root, "assets")));
        try
        {
            PaletteModel model = K2FinderModel(); model.Finder = (q, wanted) => FinderSources.Search(q, wanted, PlaceNames.Beginning);
            int total = PlaceNames.Beginning("O30.C", 0).Total; Check(total > 1000, "few pieces: " + total);
            PaletteRow More() => model.Find("O30.C").Single(row => row.IsMore && row.KindTag == "Piece"); int Shown() => model.Find("O30.C").Count(row => !row.IsMore && row.KindTag == "Piece");
            Equal((Shown(), More().Label), (4, FormattableString.Invariant($"More pieces ({total - 4:N0} more)"))); Check(!More().Help.Contains("all", StringComparison.Ordinal), More().Help);
            model.ExpandKind("Piece"); Equal((Shown(), More().Label), (4 + PaletteModel.KindStep, FormattableString.Invariant($"More pieces ({total - 4 - PaletteModel.KindStep:N0} more)")));
            Check(!More().Keeps && !model.Find("O30.C").First(row => row.KindTag == "Piece").Keeps && model.Find("jumble").First().Keeps, "a pin on what the list does not have by itself");
        }
        finally { PlaceNames.Take(null); }
    }

    // Never: a completion that the field then refuses.
    private static void K2FinderAFieldGetsOnlyNamesItTakes()
    {
        CommandRegistry registry = K2FinderRegistry(); var names = K2FinderNames("O30.C1.bad", "O30.C1.bac");
        IReadOnlyList<string> Of(string command, Func<string, ArgumentForm?> forms, int field, string typed) => FinderSources.Names(PaletteForm.FieldsOf(registry.Commands[command], forms(command))[field], typed, names);
        Sequence(Of(Found.Row, LiveArguments.Form, 0, "O30.C1"), new[] { "O30.C1.bad", "O30.C1.bac" }); Sequence(Of(Found.Row, LiveArguments.Form, 0, "@C1.bac"), new[] { "@O30.C1.bac" }, "the place that was begun");
        Sequence(Of(SolveStrip.BufferRow, LiveArguments.Form, 1, "C1.bac"), new[] { "@O30.C1.bac" }, "a buffer is a place");
        foreach (var (command, field) in new[] { (SolveStrip.BufferRow, 1), ("target.next.set", 0), ("target.next.set", 1), ("grip.rebind", 0) }) Equal(Of(command, _ => null, field, "O30.C1").Count, 0, "a field for a number: " + command);
    }

    // Never: typed values that go because the solver looked at another row, and never one row's under another.
    private static void K2FinderAFormKeepsWhatWasTyped()
    {
        PaletteModel model = K2FinderModel(); PaletteRow Row(string command) => model.All("").First(r => r.Command == command && r.Argument == null);
        PaletteForm form = model.OpenForm(Row("target.next.set"), "next")!; form.SetValue(0, "pc0012"); model.Keep(form);
        PaletteForm again = model.OpenForm(Row("target.next.set"), "next")!; Sequence(again.Values, new[] { "pc0012", "" }); Equal(again.ActiveField, 1, "the first empty field");
        Check(model.OpenForm(Row("protection.position.protect"), "p")!.Values.All(value => value.Length == 0), "another row has them");
        // A word that the query gives now comes before the one of the last time.
        PaletteForm buffer = model.OpenForm(Row(SolveStrip.BufferRow), "buffer a")!; buffer.SetValue(1, "@O30.C1.b"); Equal(buffer.Values[0], "A"); model.Keep(buffer);
        Sequence(model.OpenForm(Row(SolveStrip.BufferRow), "buffer b")!.Values, new[] { "B", "@O30.C1.b" });
        var typed = model.Kept; model.ForgetForms(); Check(model.OpenForm(Row("target.next.set"), "next")!.Values.All(value => value.Length == 0), "kept after the palette closed");
        model.KeepAll(typed); Equal(model.OpenForm(Row("target.next.set"), "next")!.Values[0], "pc0012", "a refused run gives them back");
    }

    // Never: a word that moves into the place of an empty one, or a path that is cut at its drive.
    private static void K2FinderEachWordKeepsItsPlace()
    {
        PaletteModel model = K2FinderModel(); PaletteForm Of(string command, string? argument = null) => model.OpenForm(model.Typed(command, argument)!, "")!;
        PaletteForm rollback = Of("session.rollback"); Check(rollback.Fields.All(field => field.Optional) && rollback.Fields.Count == 3, "the row's fields");
        rollback.SetValue(1, "3"); Equal(rollback.Validate(), (null, false)); Check(rollback.Errors[0] != null && rollback.Errors[1] == null && rollback.ActiveField == 0, "the empty field before it says nothing"); Check(rollback.CallPreview().Contains('\u2026'), rollback.CallPreview());
        rollback.SetValue(0, "g1"); Equal(rollback.Validate(), ("g1:3", true), "an empty field at the end is left out");
        (string?, string?) Take(string typed, bool there) => (typed, null);
        PaletteForm export = Of("file.solve.record.export"); export.SetValue(0, "r1"); export.SetValue(1, @"C:\records\one.json"); export.SetValue(2, "on"); Equal(export.Validate(Take), (@"r1:C:\records\one.json:on", true), "a path has its drive");
        export.SetValue(0, "a:b"); Equal(export.Validate(Take), (null, false)); Equal(export.Errors[0], PaletteForm.NoColon);
        PaletteForm given = PaletteForm.Open(model.Typed("file.solve.record.export", null)!, K2FinderRegistry().Commands["file.solve.record.export"], null, "", @"r1:C:\records\one.json:on")!; Sequence(given.Values, new[] { "r1", @"C:\records\one.json", "on" }, "read as it is written");
    }

    // Never: a file that a unit's line takes and the form refuses, or the other way round; and what a row writes need not be there.
    private static void K2FinderAFileFieldHasTheLinesRule()
    {
        using var folder = new TestFolder(); string files = Directory.CreateDirectory(Path.Combine(folder.Path, "files")).FullName; File.WriteAllText(Path.Combine(files, "x.6cs"), "");
        PaletteModel model = K2FinderModel(); string? kept = Magic600.Shell.SessionServices.StartFolder;
        (string? Argument, string? Error) Of(string command, string typed)
        {
            PaletteForm form = model.OpenForm(model.Typed(command, null)!, "")!; int at = form.Fields.ToList().FindIndex(field => field.FieldKind == ArgumentFieldKind.File);
            for (int i = 0; i < form.Fields.Count; i++) form.SetValue(i, i == at ? typed : form.Fields[i].FieldKind == ArgumentFieldKind.Choice ? form.Fields[i].Choices[0] : "w");
            return (form.Validate(Magic600.Shell.SessionServices.Typed).Argument, form.Errors[at]);
        }
        try
        {
            Magic600.Shell.SessionServices.StartFolder = files;
            Equal(Of("file.document.open", "files/x.6cs"), ("files/x.6cs", null)); Equal(Of("file.document.open", "x.6cs"), ("files/x.6cs", null));
            foreach (string bad in new[] { "../x.6cs", Path.Combine(folder.Path, "y.6cs"), "files/none.6cs" }) Check(Of("file.document.open", bad) is { Argument: null, Error: not null }, "a unit's form takes " + bad);
            Equal(Of("file.log.check", "files/none.log").Argument, null, "a file that is read is there"); Equal(Of("file.document.save_as", "files/new.6cs"), ("w:files/new.6cs", null)); Equal(Of("file.session.backup", "files/new.c600").Argument, "files/new.c600", "a file that is written");
            Magic600.Shell.SessionServices.StartFolder = null;
            string whole = Path.Combine(files, "x.6cs"); Equal(Of("file.document.open", whole), (whole, null)); Check(Of("file.document.open", "x.6cs").Error != null, "a part of a path outside a unit");
        }
        finally { Magic600.Shell.SessionServices.StartFolder = kept; }
    }

    // Never: a script that comes up past the row's own refusal. The found script is the row that opens a file, with its tab's word.
    private static void K2FinderAScriptRowOpensItsTab()
    {
        const string held = "the text that is typed is not sent yet"; string? why = held;
        PaletteModel model = K2FinderModel((command, argument) => command == "file.document.open" && argument == "d7" ? why : null);
        model.Finder = (q, wanted) => FinderSources.Search(q, wanted, scripts: new[] { ("d7", "cap_scan.6cs") });
        PaletteRow row = model.Find("cap_scan").Single(r => r.KindTag == "Script"); Equal((row.Command, row.Argument, row.Label, row.Unavailable), ("file.document.open", "d7", "cap_scan.6cs", held));
        why = null; Equal(model.Why(row), null);
    }
}
