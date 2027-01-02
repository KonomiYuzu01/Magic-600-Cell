using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P4: the macro library of the open solve and the draft. The recorded answers of the host (K2ReadingsTests.cs)
// say how it answers; K2MacHost answers in the same form for a library of any size that changes under the window. Program.cs
// registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2MacroTests() => new (string, Action)[]
    {
        (nameof(K2MacTheListIsTheHostsLibrary), K2MacTheListIsTheHostsLibrary),
        (nameof(K2MacAPressIsForTheVersionOfItsRow), K2MacAPressIsForTheVersionOfItsRow),
        (nameof(K2MacTheProgramChoosesNothing), K2MacTheProgramChoosesNothing),
        (nameof(K2MacAPressIsAPreviewAtMost), K2MacAPressIsAPreviewAtMost),
        (nameof(K2MacNothingOfAnotherSolveStays), K2MacNothingOfAnotherSolveStays),
        (nameof(K2MacNoMacroAndNoAnswerAreNotAlike), K2MacNoMacroAndNoAnswerAreNotAlike),
        (nameof(K2MacANameThatExistsIsAskedFor), K2MacANameThatExistsIsAskedFor),
        (nameof(K2MacOnlyWhatWasSavedLooksSaved), K2MacOnlyWhatWasSavedLooksSaved),
        (nameof(K2MacThePhaseThatWasShownIsSaved), K2MacThePhaseThatWasShownIsSaved),
        (nameof(K2MacWhatTheHostDoesNotSayIsNotKnown), K2MacWhatTheHostDoesNotSayIsNotKnown),
        (nameof(K2MacThousandsAreReadAPageAFrame), K2MacThousandsAreReadAPageAFrame),
        (nameof(K2MacTheDraftAndItsPreview), K2MacTheDraftAndItsPreview),
        (nameof(K2MacEveryWayIsTheSameWay), K2MacEveryWayIsTheSameWay),
        (nameof(K2MacWhatWasOffIsOnOnceItIsRead), K2MacWhatWasOffIsOnOnceItIsRead),
        (nameof(K2MacADoubleClickReplacesNothing), K2MacADoubleClickReplacesNothing),
        (nameof(K2MacEnterTakesTheChoiceThatStands), K2MacEnterTakesTheChoiceThatStands),
        (nameof(K2MacAListLowerThanARowStillShowsOne), K2MacAListLowerThanARowStillShowsOne),
        (nameof(K2MacTheQuestionFollowsTheTypedName), K2MacTheQuestionFollowsTheTypedName),
        (nameof(K2MacARestThatFailedIsNotStillRead), K2MacARestThatFailedIsNotStillRead),
    };

    // A host with a library, a draft and a choice. Each change of them is one of the workspace, as the layer counts it.
    private sealed class K2MacHost : ISolveReader
    {
        public readonly SortedDictionary<string, (long Version, int Length, string Alphabet, string? Refusal)> Library = new(StringComparer.Ordinal);
        public readonly Dictionary<string, List<(string? Record, long Version, int[]? Letters)>> Draft = new() { ["Prepare"] = new(), ["Core"] = new(), ["Cleanup"] = new() };
        public (string Name, long Version)? Chosen;
        // What the host says of a macro beside its word, field by field, where it is not what a macro that was typed has.
        public readonly Dictionary<string, JsonObject> Told = new();
        // The turns of a macro, where a test needs them told apart.
        public readonly Dictionary<string, int[]> Words = new();
        private int[] Word(string name) => Words.GetValueOrDefault(name) ?? Enumerable.Repeat(1, Library[name].Length).ToArray();
        public string Opening = "o1", Mode = "jumble_off";
        public string? Fails;
        public int Workspace, State, Order, Generation = 1, Reads;
        // The time that the window sees, in milliseconds.
        public long Now = 10_000;
        // What happens under a reading.
        public Action? Meanwhile;
        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        private JsonObject Reading => new() { ["session"] = "solve", ["epoch"] = 1, ["order"] = Order, ["generation"] = Generation };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;

        public CommandReceipt Receipt(CommandOutcome outcome = CommandOutcome.Committed, string? message = null) =>
            new(1, "invoke", null, null, null, Array.Empty<Letter>(), outcome, null, message, "solve", true, HistoryChange.None, null, 0, new HistoryPlace(null, null, 0, 0, null, null), new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = Moment };
        public CommandReceipt Turn() { State++; Order++; Generation++; return Receipt(); }
        public CommandReceipt Writes(Action change) { change(); Workspace++; Order++; Generation++; return Receipt(); }

        private JsonNode Macro(string name)
        {
            var held = Library[name];
            var macro = new JsonObject
            {
                ["origin"] = JsonNode.Parse("""{"kind":"typed","phase":null,"entries":null,"label":null}"""), ["saved"] = null, ["ways"] = new JsonArray(), ["tile"] = null, ["note"] = "", ["sockets"] = new JsonArray(), ["effect"] = JsonNode.Parse("[[0,1,1]]"), ["pending"] = false,
                ["reference"] = new JsonObject { ["record"] = "macro/" + name, ["version"] = held.Version }, ["name"] = name,
                ["word"] = new JsonObject { ["alphabet"] = held.Alphabet, ["length"] = held.Length, ["literal"] = name + held.Version },
                ["refusal"] = held.Refusal == null ? null : new JsonObject { ["code"] = "KN2:input.named_object_invalid", ["message"] = held.Refusal },
            };
            if (Told.TryGetValue(name, out JsonObject? told)) foreach ((string field, JsonNode? value) in told) macro[field] = value?.DeepClone();
            return macro;
        }

        private JsonNode Phase(string name)
        {
            var parts = Draft[name]; bool old = parts.Any(part => part.Record != null && (!Library.TryGetValue(part.Record, out var held) || held.Version != part.Version));
            int[] letters = parts.SelectMany(part => part.Letters ?? (old ? Array.Empty<int>() : Word(part.Record!))).ToArray();
            return new JsonObject
            {
                ["phase"] = name, ["record"] = "solving/draft/" + name.ToLowerInvariant(), ["notice"] = null, ["turns"] = old ? null : letters.Length,
                ["letters"] = old ? null : JsonSerializer.SerializeToNode(letters), ["refusal"] = old ? new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "a macro changed since it was added" } : null,
                ["parts"] = new JsonArray(parts.Select(part => (JsonNode)(part.Letters != null ? new JsonObject { ["letters"] = JsonSerializer.SerializeToNode(part.Letters) }
                    : new JsonObject { ["record"] = "macro/" + part.Record, ["version"] = part.Version, ["digest"] = "d" })).ToArray()),
            };
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++;
            Action? meanwhile = Meanwhile; Meanwhile = null; meanwhile?.Invoke();
            if (Fails != null) return request.Failed(Fails);
            JsonNode asked = JsonNode.Parse(request.Json)!; JsonNode? value = null, refused = null;
            string read = (string)asked["read"]!;
            if (read == "macro.selected")
                value = Chosen is not { } chosen ? new JsonObject { ["macro"] = null, ["refusal"] = null }
                    : Library.TryGetValue(chosen.Name, out var held) && held.Version == chosen.Version ? new JsonObject { ["macro"] = Macro(chosen.Name), ["refusal"] = null }
                    : new JsonObject { ["macro"] = null, ["refusal"] = new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "the macro `" + chosen.Name + "` changed since it was chosen" } };
            else if (read == "draft.phases") value = new JsonObject { ["phases"] = new JsonArray(Draft.Keys.Select(Phase).ToArray()) };
            else if (read == "macro.word")
            {
                string name = ((string)asked["macro"]!["record"]!)["macro/".Length..]; int from = (int)asked["after"]!, most = (int)asked["limit"]!; int[] word = Word(name);
                if (Library[name].Version != (long)asked["macro"]!["version"]!) refused = new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "`macro/" + name + "` changed" };
                else value = new JsonObject
                {
                    ["macro"] = asked["macro"]!.DeepClone(), ["alphabet"] = "full", ["length"] = word.Length, ["literal"] = name, ["next"] = from + most < word.Length ? from + most : null,
                    ["turns"] = new JsonArray(word.Skip(from).Take(most).Select(letter => (JsonNode)new JsonObject { ["letter"] = letter, ["cell"] = Math.Abs(letter) - 1, ["turn"] = letter > 0 ? "(0 1 2)" : "(0 2 1)" }).ToArray()),
                };
            }
            else if (asked["at"] is { } at && !JsonNode.DeepEquals(at, Reading)) refused = new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = SolveRequests.Changed };
            else
            {
                string after = (string?)asked["after"] ?? ""; int limit = (int)asked["limit"]!;
                string[] rest = Library.Keys.Where(name => string.CompareOrdinal("macro/" + name, after) > 0).Take(limit + 1).ToArray(), page = rest.Take(limit).ToArray();
                value = new JsonObject { ["macros"] = new JsonArray(page.Select(Macro).ToArray()), ["next"] = rest.Length > limit ? "macro/" + page[^1] : null };
            }
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = Reading, ["refused"] = refused, ["value"] = value }.ToJsonString(), present);
        }
    }

    private static K2MacHost K2MacHolds(params (string Name, long Version, int Length)[] macros)
    {
        var host = new K2MacHost();
        foreach ((string name, long version, int length) in macros) host.Library[name] = (version, length, "full", null);
        return host;
    }

    private static void K2MacFrames(SolveMacros macros, ISolveReader host, int frames = 8) { for (int i = 0; i < frames; i++) macros.Step(host, seen: true, waits: false); }
    private static SolveMacros K2MacOpen(K2MacHost host, int limit = SolveMacros.PageSize)
    {
        var macros = new SolveMacros(limit, () => host.Now); macros.Take(host.Receipt()); K2MacFrames(macros, host);
        Check(macros.List.Stands && macros.Chosen.Stands && macros.Draft.Stands, "the library is not shown: " + macros.List.Untold);
        return macros;
    }

    private static string[] K2MacNames(SolveMacros macros) => macros.Rows.Select(macro => macro.Name).ToArray();
    private static void K2MacArgs(MacroPress press, string row, string args)
    {
        Equal((press.Row, press.Why), (row, (string?)null)); Check(JsonNode.DeepEquals(JsonNode.Parse(press.Args!), JsonNode.Parse(args)), "sent " + press.Args);
    }
    private static void K2MacNotSent(MacroPress press, string? why, string what) { Check(press is { Row: null, Args: null }, what + " was sent: " + press.Args); Equal(press.Why, why, what); }

    private static void K2MacTheListIsTheHostsLibrary()
    {
        var macros = new SolveMacros(3); var host = new K2HistHost { Now = new[] { "library first", "library next", "selected", "phases committed" } }; SolvePhases drafted = K2ReadTold("phases", SolveRequests.Phases);
        macros.Take(K2HistReceipt("library first")); K2MacFrames(macros, host);
        Sequence(K2MacNames(macros), new[] { "cycle", "damaged", "old", "turns of the menu" }, "the library in the host's order"); Check(macros.List.Whole, "the library goes on");
        Equal(SolveMacroWords.Detail(macros.Rows[0], drafted), "typed \u00b7 4 turns \u00b7 saved " + SolveHistoryWords.Time(macros.Rows[0].Saved, TimeZoneInfo.Local) + " \u00b7 version 2 \u00b7 in the steps: the act");
        foreach (SolveMacro macro in macros.Rows)
        {
            string detail = SolveMacroWords.Detail(macro, null); Check(detail.Contains("version " + macro.Version, StringComparison.Ordinal), detail);
            Check(macro.Refusal == null || detail.EndsWith(macro.Refusal.Why, StringComparison.Ordinal), "a macro that the draft does not take does not say why: " + detail);
        }
        Check(SolveMacroWords.Detail(macros.Rows[3], null).Contains("1 turn of the Jumble menu", StringComparison.Ordinal), "the other puzzle's word looks like one of this one");
        Check(macros.IsChosen(macros.Rows[0]) && macros.Rows.Count(macros.IsChosen) == 1, "the chosen macro is not the host's");
        string Phases(SolvePhases of) => string.Join(" | ", new[] { of.Prepare, of.Core, of.Cleanup }.Select(SolveMacroWords.Holds));
        Equal((Phases(drafted), Phases(macros.Draft.Shown!)), ("2 turns: 2 turns | 4 turns: cycle, version 2 | empty", "empty | empty | empty"), "the draft, and the one that was committed");
        macros.SetFilter(" MENU "); Sequence(K2MacNames(macros), new[] { "turns of the menu" }, "a search by a part of the name"); macros.SetFilter(""); Equal(macros.Rows.Count, 4);
    }

    // Never 1: another version, another alphabet or another word than the row shows, or a macro that changed or went.
    private static void K2MacAPressIsForTheVersionOfItsRow()
    {
        K2MacHost host = K2MacHolds(("cycle", 2, 4), ("swap", 1, 6)); SolveMacros macros = K2MacOpen(host);
        string row = SolveMacros.Of(macros.Rows[0]); Equal(row, "macro:2:cycle");
        K2MacArgs(macros.Press(SolveMacros.SelectRow, row), "macro.select", """{"macro":{"record":"macro/cycle","version":2}}""");
        K2MacArgs(macros.Press(SolveMacros.AddRow, row), "macro.add", """{"macro":{"record":"macro/cycle","version":2},"phase":"Core"}""");
        // It was saved again. Till the library is read, nothing is asked of its rows; then the row that was pressed is an older one.
        macros.Take(host.Writes(() => host.Library["cycle"] = (3, 8, "full", null)));
        foreach (string pressed in new[] { SolveMacros.SelectRow, SolveMacros.AddRow }) K2MacNotSent(macros.Press(pressed, row), SolveMacros.Again, "a row of the library before");
        K2MacFrames(macros, host); Equal(macros.Refused, null, "a press that came too early is refused for ever"); K2MacNotSent(macros.Press(SolveMacros.AddRow, row), SolveRequests.Changed, "a macro that changed"); Equal(macros.Refused, SolveRequests.Changed, "the refusal is not shown");
        K2MacArgs(macros.Press(SolveMacros.AddRow, "macro:3:cycle"), "macro.add", """{"macro":{"record":"macro/cycle","version":3},"phase":"Core"}""");
        // The chosen one changed, or went: the host says so, and it is not added.
        macros.Take(host.Writes(() => host.Chosen = ("swap", 1))); K2MacFrames(macros, host); Check(macros.IsChosen(macros.Rows[1]), "the choice is not shown");
        K2MacArgs(macros.Press(SolveMacros.AddRow, null), "macro.add", """{"macro":{"record":"macro/swap","version":1},"phase":"Core"}""");
        macros.Take(host.Writes(() => host.Library.Remove("swap"))); K2MacNotSent(macros.Press(SolveMacros.AddRow, null), SolveMacros.Again, "the choice before a change");
        K2MacFrames(macros, host); K2MacNotSent(macros.Press(SolveMacros.AddRow, null), "the macro `swap` changed since it was chosen", "a chosen macro that is gone");
        K2MacNotSent(macros.Press(SolveMacros.AddRow, "macro:1:swap"), SolveMacros.NoMacro, "a macro that is gone"); Equal(macros.Rows.Count, 1);
        // The chosen one may stand on a page that is not read: it is the host's choice, with its version.
        K2MacHost far = K2MacHolds(Enumerable.Range(0, 40).Select(i => ($"m{i:00}", 1L, 2)).ToArray()); far.Chosen = ("m39", 1); SolveMacros part = K2MacOpen(far, 2); Check(!part.List.Whole, "the whole library is read");
        K2MacArgs(part.Press(SolveMacros.AddRow, null), "macro.add", """{"macro":{"record":"macro/m39","version":1},"phase":"Core"}"""); K2MacNotSent(part.Press(SolveMacros.AddRow, "m39"), SolveMacros.NamesUnread, "a name that is not read");
        // The other puzzle's word is not for this draft.
        macros.Take(host.Writes(() => host.Library["menu"] = (1, 1, "menu", "`menu` is a word of the twist menu"))); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(SolveMacros.AddRow, "macro:1:menu"), "`menu` is a word of the twist menu", "a word of another alphabet");
        // Jumble goes on: the rows are of the other puzzle until they are read again.
        host.Mode = "jumble_on"; macros.Take(host.Turn()); K2MacNotSent(macros.Press(SolveMacros.AddRow, "macro:3:cycle"), SolveMacros.Again, "a row of the puzzle before");
        // The draft holds an older version than the library: the host refuses its word, and it is not saved as another one.
        K2MacFrames(macros, host); macros.Take(host.Writes(() => host.Draft["Core"].Add(("cycle", 2, null)))); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core"), "a macro changed since it was added", "a phase with a macro that changed");
        // A receipt comes under the reading: the answer is of the library before it.
        macros = K2MacOpen(host); macros.Take(host.Writes(() => { })); macros.Step(host, true, false); macros.Step(host, true, false);
        host.Meanwhile = () => macros.Take(host.Writes(() => host.Library["cycle"] = (4, 2, "full", null)));
        macros.Step(host, true, false); Check(!macros.List.Stands, "a page of before the change stands"); K2MacFrames(macros, host); Equal(macros.Rows[0].Version, 4L);
    }

    // Never 2: the program chooses a macro, or puts them in an order of its own.
    private static void K2MacTheProgramChoosesNothing()
    {
        K2MacHost host = K2MacHolds(("b long", 1, 900), ("B", 9, 1), ("a", 3, 40), ("c", 1, 2)); SolveMacros macros = K2MacOpen(host);
        Sequence(K2MacNames(macros), new[] { "B", "a", "b long", "c" }, "an order that is not the library's");
        Equal((macros.Chosen.Shown!.Macro, macros.ChosenRow), ((SolveMacro?)null, (string?)null), "a macro is chosen by nobody"); K2MacNotSent(macros.Press(SolveMacros.AddRow, null), SolveMacros.NeedsMacro, "a macro that nobody chose");
        K2MacNotSent(macros.Press(SolveMacros.SelectRow, null), SolveMacros.NeedsMacro, "a choice of nothing");
        macros.SetFilter("b"); Sequence(K2MacNames(macros), new[] { "B", "b long" }, "a search has an order of its own"); Equal(macros.ChosenRow, null, "a search chooses its first row");
        // The arrow keys go from row to row; they are the solver's.
        Equal(macros.Beside(1), "macro:9:B"); macros.Take(host.Writes(() => host.Chosen = ("B", 9))); K2MacFrames(macros, host);
        Sequence(new[] { macros.Beside(1), macros.Beside(-1), macros.ChosenRow }, new[] { "macro:1:b long", "macro:9:B", "macro:9:B" });
        macros.SetFilter("long"); Equal((macros.ChosenRow, macros.IsChosen(macros.Rows[0])), ((string?)null, false), "Enter adds a macro that the search hides"); macros.SetFilter("nothing"); Equal(macros.Beside(1), null);
        // No receipt, turn or reading changes the choice, and nothing in these files sorts.
        macros.SetFilter(""); macros.Take(host.Turn()); K2MacFrames(macros, host); Equal(macros.Chosen.Shown!.Macro!.Name, "B");
        foreach (string path in K2MacFiles) Check(!Regex.IsMatch(Repo(path), @"OrderBy|\.Sort\(|MaxBy|MinBy|\bRank|Recommend|Suggest"), path + " puts macros in an order");
    }

    private static readonly string[] K2MacFiles = { "tools/looklab/app/Chrome/Model/SolveMacros.cs", "tools/looklab/app/Chrome/Ui/ShelfView.cs", "renderer/shell/project/ShellAdapters.Macros.cs",
        "tools/looklab/app/Chrome/Ui/ShelfTiles.cs", "tools/looklab/app/Chrome/Ui/ShelfPages.cs", "tools/looklab/app/Chrome/Ui/MacroWindow.cs", "tools/looklab/app/Chrome/Model/MacroDesk.cs" };

    // Never 3: a macro on the puzzle without a preview that the solver commits.
    private static void K2MacAPressIsAPreviewAtMost()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Draft["Core"].Add(("cycle", 1, null)); host.Chosen = ("cycle", 1); SolveMacros macros = K2MacOpen(host); CommandRegistry registry = LabRegistry();
        var sent = new List<string>();
        foreach (string row in registry.Commands.Keys)
            foreach (string? argument in new[] { null, "macro:1:cycle", "cycle", "phase:Core", "phase:Core:0:new", "empty:Core", "Core" })
            {
                if (!SolveMacros.Handles(row, argument) || row is SolveMacros.OpenRow or SolveMacros.PhaseRow) continue;
                K2MacFrames(macros, host, 1); if (macros.Press(row, argument).Row is { } pressed) sent.Add(pressed);
            }
        Sequence(sent.Distinct().OrderBy(row => row, StringComparer.Ordinal), new[] { "macro.add", "macro.save", "macro.select", "operation.phase.edit", "operation.preview" }, "the rows of a press: " + string.Join(", ", sent.Distinct()));
        foreach (string row in sent) { Check(registry.Commands[row].Kind != "commit", row + " commits"); Check(!Presses.Commits(row), row + " is a commit's key"); }
        // The program alone cannot send one that writes, and nothing of the shelf takes a drop. A tile can be dragged, and where it is let go it is a step at the end or a preview.
        var feed = new SessionFeed(registry); feed.Take(new K2P1Session().Open()); var gate = new SessionGate(registry, feed, new K2P1Host());
        foreach (string row in new[] { "macro.add", "macro.save", "operation.phase.edit" }) Equal(gate.Send(row, "{}", null).Why, SessionGate.SolverOnly, row + " by nobody");
        foreach (string path in K2MacFiles) Check(!Regex.IsMatch(Repo(path), @"_DropData|SetDragForwarding|operation\.execute|commit"""), path + " takes a drop or commits");
        string steps = Repo("tools/looklab/app/Chrome/Ui/StepsRowView.cs"); Check(steps.Contains("private void Let(Variant data) { if (Takes(data)) Said(Drops!(data.AsString(), UserEvent.Click(\"steps\"))); }", StringComparison.Ordinal) && Repo(K2MacFiles[2]).Contains("public string? Drop(string tile, UserEvent by) => Model?.Lifted(tile) is { } macro ? Add(macro, by)", StringComparison.Ordinal), "a tile that is let go over the steps does more than to be added");
        SolveMacros shelf = K2MacOpen(host); K2MacFrames(shelf, host); Equal((shelf.Lifted("macro:1:cycle")?.Name, shelf.Lifted("macro:2:cycle"), shelf.Lifted("cycle")), ((string?)"cycle", null, null), "a tile of before is added");
    }

    // Never 4: a macro of another solve in the list.
    private static void K2MacNothingOfAnotherSolveStays()
    {
        K2MacHost host = K2MacHolds(("cycle", 2, 4)); host.Chosen = ("cycle", 2); host.Draft["Prepare"].Add(("cycle", 2, null)); SolveMacros macros = K2MacOpen(host);
        macros.Activate("Prepare"); macros.Press(LibraryModel.SaveRow, "phase:Prepare"); Check(macros.Asked != null, "no question");
        K2MacHost other = K2MacHolds(("cycle", 2, 9)); other.Opening = "o2"; int drawn = 0; macros.Changed += () => drawn++;
        macros.Take(other.Receipt());
        Equal((macros.Rows.Count, macros.List.Shown, macros.Chosen.Shown, macros.Draft.Shown, macros.Asked, macros.Active, drawn), (0, null, null, null, null, "Core", 1), "something of the solve before");
        K2MacNotSent(macros.Press(SolveMacros.AddRow, "macro:2:cycle"), SolveMacros.Again, "a row of the solve before"); K2MacFrames(macros, other); Equal(macros.Rows[0].Word!.Length, 9L);
        // Another one is opened under a reading: its answer is of the one before.
        macros.Take(other.Writes(() => { })); macros.Step(other, true, false); macros.Step(other, true, false); host.Opening = "o3"; other.Meanwhile = () => macros.Take(host.Receipt());
        macros.Step(other, true, false); Equal((macros.Rows.Count, macros.List.Shown), (0, null), "a page of the solve before"); K2MacFrames(macros, host); Equal(macros.Rows[0].Word!.Length, 4L);
        macros.Close(); Equal((macros.Rows.Count, macros.Present, macros.Chosen.Shown), (0, null, null), "a closed solve"); Equal(macros.Why(SolveMacros.AddRow, "macro:2:cycle"), SessionRows.NoSession);
    }

    // Never 4: "reading", "none yet", "no match" and "cannot be read" say what they are.
    private static void K2MacNoMacroAndNoAnswerAreNotAlike()
    {
        var host = new K2MacHost(); var macros = new SolveMacros(2); var words = new List<string?> { SolveMacroWords.Nothing(macros) };
        macros.Take(host.Receipt()); words.Add(SolveMacroWords.Nothing(macros)); K2MacFrames(macros, host); words.Add(SolveMacroWords.Nothing(macros));
        host.Fails = "the store is busy"; macros.Take(host.Writes(() => { })); K2MacFrames(macros, host); words.Add(SolveMacroWords.Nothing(macros));
        Sequence(words, new[] { SolveMacroWords.NoSolve, SolveMacroWords.Reading, SolveMacroWords.None, "The library cannot be read: the store is busy" }, string.Join(" | ", words));
        Equal((macros.Chosen.Untold!.Why, macros.Draft.Untold!.Why, macros.Draft.Shown, macros.Why(SolveMacros.EmptyRow, "empty:Core")), ("the store is busy", "the store is busy", null, "the store is busy"), "a reading that failed");
        int reads = host.Reads; K2MacFrames(macros, host); Equal(host.Reads, reads, "a reading that failed is asked for each frame");
        host.Fails = null; macros.ReadAgain(); K2MacFrames(macros, host); Equal((SolveMacroWords.Nothing(macros), macros.Draft.Stands), (SolveMacroWords.None, true), "Read again");
        // The rest fails: the rows that are the library's stay, and it is not whole.
        foreach (string name in new[] { "a", "b", "c", "d", "e" }) host.Library[name] = (1, 1, "full", null);
        macros.Take(host.Writes(() => { })); K2MacFrames(macros, host, 3); Sequence(K2MacNames(macros), new[] { "a", "b" }); host.Fails = "the store is busy"; macros.SetFilter("e");
        Equal(SolveMacroWords.Nothing(macros), SolveMacroWords.Searching, "a library that is not read to its end has no such macro"); K2MacFrames(macros, host);
        Equal((macros.List.Shown!.Macros.Count, macros.List.Untold!.Why, macros.List.Whole), (2, "the store is busy", false)); K2MacNotSent(macros.Press(SolveMacros.AddRow, "e"), SolveMacros.NamesUnread, "a name that is not read");
        host.Fails = null; macros.ReadAgain(); K2MacFrames(macros, host); Sequence(K2MacNames(macros), new[] { "e" }); macros.SetFilter("x"); Equal(SolveMacroWords.Nothing(macros), SolveMacroWords.NoMatch);
        // A receipt that does not say where the solve stands.
        macros.Take(host.Receipt() with { Moment = null }); Check(macros.Rows.Count == 0 && macros.List.Untold != null, "rows of nobody knows when");
    }

    // The naming question for the phase, seen by a frame, with the whole library read.
    private static SolveMacros K2MacNaming(K2MacHost host, string phase = "Core")
    {
        SolveMacros macros = K2MacOpen(host, 2); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:" + phase), null, "a save without a name");
        K2MacFrames(macros, host); Check(macros.List.Whole && macros.Asked is { Drawn: true }, "no question");
        return macros;
    }

    // Never 5: a save under a name that exists replaces it unasked.
    private static void K2MacANameThatExistsIsAskedFor()
    {
        K2MacHost host = K2MacHolds(("a", 1, 1), ("b", 1, 1), ("c", 1, 1), ("cycle", 7, 4)); host.Draft["Core"].Add((null, 0, new[] { 3, -7 }));
        SolveMacros macros = K2MacNaming(host); Equal(macros.Asked!.Text, "Save the act, 2 turns, as a macro");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked.Argument(" cycle ")), null, "a save over a macro"); Equal(macros.Asked!.Text, "This makes version 8 of cycle. Save the act, 2 turns?");
        // A press before a frame drew that question agrees to nothing.
        string agreed = macros.Asked.Argument("cycle"); Equal(agreed, "phase:Core:7:cycle"); K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), null, "a double press"); K2MacFrames(macros, host, 1); host.Now += SolveMacros.Deliberate;
        MacroPress press = macros.Press(LibraryModel.SaveRow, agreed); K2MacArgs(press, "macro.save", """{"word":{"record":"solving/draft/core"},"name":"cycle","confirm":true}"""); Check(press.Confirms, "it is no confirmation");
        // The macro changed after the question: its new version is asked for.
        macros.Take(host.Writes(() => host.Library["cycle"] = (8, 5, "full", null))); K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), SolveMacros.Again, "a save by the names of before"); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), null, "an agreement to version 7"); Check(macros.Asked!.Text.Contains("version 9", StringComparison.Ordinal), macros.Asked.Text);
        // Another name is a new one. An agreement that names no question counts for nothing.
        K2MacFrames(macros, host, 1); K2MacArgs(macros.Press(LibraryModel.SaveRow, macros.Asked.Argument("fresh")), "macro.save", """{"word":{"record":"solving/draft/core"},"name":"fresh","confirm":true}""");
        macros.Stay(); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core:0:fresh"), SolveMacros.NotAsked, "a save without a question");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, null), SolveMacros.NeedsPhase, "a save of no phase");
        // Till every name is read nobody knows whether it exists.
        for (int i = 0; i < 9; i++) host.Library["z" + i] = (1, 1, "full", null);
        macros = K2MacOpen(host, 2); macros.Press(LibraryModel.SaveRow, "phase:Core"); macros.Step(host, true, false);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core:0:cycle"), SolveMacros.NamesUnread, "a name that may exist"); K2MacFrames(macros, host);
        foreach ((string name, string why) in new[] { ("", LibraryModel.NoName), ("-x", LibraryModel.NameRule), ("a/b", LibraryModel.NameRule), (new string('a', 41), LibraryModel.NameRule) })
            K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument(name)), why, "the name " + name);
    }

    // Never 5: a save that failed looks saved.
    private static void K2MacOnlyWhatWasSavedLooksSaved()
    {
        K2MacHost host = new(); host.Draft["Core"].Add((null, 0, new[] { 3, -7 })); SolveMacros macros = K2MacNaming(host);
        MacroPress press = macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("cycle")); Check(press.Row != null, "not sent: " + press.Why);
        foreach ((SentCall sent, string? why) in new[]
        {
            (new SentCall(SentState.NotSent, Why: "the store is busy"), "the store is busy"), (new SentCall(SentState.NotSent), SessionRows.NoSession), (new SentCall(SentState.Ended), SessionFeed.OutcomeUnknown),
            (new SentCall(SentState.Running, 4), null), (new SentCall(SentState.Ended) { Receipt = host.Receipt(CommandOutcome.Refused, "the disk is full") }, "the disk is full"),
            (new SentCall(SentState.Ended) { Receipt = host.Receipt(CommandOutcome.Unknown) }, SessionFeed.OutcomeUnknown), (new SentCall(SentState.Ended) { Receipt = host.Receipt(CommandOutcome.NoEffect) }, SessionFeed.OutcomeUnknown),
        })
        {
            macros.Take(host.Receipt()); Equal(macros.Sent(press, sent), null, sent.State + " says that it is saved"); Equal(macros.Refused, why, "a save that failed: " + sent.State); Check(macros.Asked != null, "the question went with a save that failed");
        }
        macros.Take(host.Writes(() => host.Library["cycle"] = (1, 2, "full", null)));
        Equal(macros.Sent(press, new SentCall(SentState.Ended) { Receipt = host.Receipt() }), "Saved cycle on the shelf"); Equal((macros.Asked, macros.Refused), (null, null), "a question after the save");
        // The row comes from the library alone.
        Equal(macros.Rows.Count, 0, "a row of the window's own"); K2MacFrames(macros, host); Sequence(K2MacNames(macros), new[] { "cycle" });
        // Another press that ran says nothing of its own.
        Equal(macros.Sent(macros.Press(SolveMacros.AddRow, "cycle"), new SentCall(SentState.Ended) { Receipt = host.Receipt() }), null);
    }

    // Never 5: the word that is saved is not the phase that was shown.
    private static void K2MacThePhaseThatWasShownIsSaved()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Draft["Core"].Add(("cycle", 1, null)); SolveMacros macros = K2MacNaming(host); string argument = macros.Asked!.Argument("new");
        // A turn, or a change beside it, leaves the phase as it is.
        macros.Take(host.Turn()); Check(macros.Press(LibraryModel.SaveRow, argument).Row != null, "a turn ends the question"); macros.Take(host.Writes(() => host.Draft["Prepare"].Add((null, 0, new[] { 9 })))); K2MacFrames(macros, host);
        Check(macros.Press(LibraryModel.SaveRow, argument).Row != null, "a change of another phase ends the question: " + macros.Refused);
        // The phase itself changed, also to as many turns.
        macros.Take(host.Writes(() => host.Draft["Core"] = new() { (null, 0, new[] { 1, 2, 3, 4 }) })); K2MacNotSent(macros.Press(LibraryModel.SaveRow, argument), SolveMacros.Again, "a phase that is read again"); K2MacFrames(macros, host);
        Equal((macros.Asked, macros.Refused), (null, SolveMacros.DraftMoved), "a question about a phase of before"); K2MacNotSent(macros.Press(LibraryModel.SaveRow, argument), SolveMacros.NotAsked, "a phase that changed");
        // The question is for one phase; an empty one, or one without a word, has none.
        macros.Press(LibraryModel.SaveRow, "phase:Core"); K2MacFrames(macros, host); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Prepare:0:new"), SolveMacros.NotAsked, "another phase than the one asked for");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Cleanup"), SolveMacros.Empty, "an empty phase"); macros.Take(host.Writes(() => host.Draft["Core"] = new() { ("cycle", 9, null) })); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core"), "a macro changed since it was added", "a phase without a word");
    }

    // Never 6: something about a macro that the host did not give.
    private static void K2MacWhatTheHostDoesNotSayIsNotKnown()
    {
        Sequence(typeof(SolveMacro).GetProperties().Select(one => one.Name).Where(name => name != "EqualityContract"), new[] { "Record", "Version", "Name", "Reference", "Word", "Refusal", "Origin", "Saved", "Tile", "Note", "Effect", "Pending", "Sockets" }, "the host says more of a macro now: show it");
        // Nothing of the sample's library, which measures an effect itself, comes to these files.
        foreach (string path in K2MacFiles) Check(!Regex.IsMatch(Repo(path), @"SampleRows|SampleCheck|LibraryRecord|LibraryModel\.Signature"), path + " says something of an effect that the host did not");
        Equal(SolveMacroWords.Detail(new SolveMacro("macro/x", 1, "x", "{}", new("full", 2, "l"), null), null), "2 turns \u00b7 version 1", "a time or an origin that nobody told");
        var damaged = new SolveMacro("macro/x", 1, "x", "{}", null, new SolveRefusal("KN2:input.named_object_invalid", "the macro is damaged")); Equal(SolveMacroWords.Detail(damaged, null), "version 1 \u00b7 the macro is damaged", "a length of a word that nobody read");
        Equal(SolveMacroWords.Holds(new SolvePhase("Core", "solving/draft/core", null, 90000, null, null, "too long to list")), "90000 turns", "the parts of a phase that is not listed");
    }

    // Never 7: a library of thousands stops the frame.
    private static void K2MacThousandsAreReadAPageAFrame()
    {
        var host = new K2MacHost(); for (int i = 0; i < 5000; i++) host.Library[$"m{i:0000}"] = (1, i + 1, "full", null);
        var macros = new SolveMacros(); int drawn = 0; macros.Changed += () => drawn++; macros.Take(host.Receipt()); drawn = 0;
        for (int i = 0; i < 50; i++) { macros.Step(host, seen: false, waits: false); macros.Step(host, seen: true, waits: true); }
        Equal(host.Reads, 0, "it is read out of sight, or while a turn moves");
        for (int i = 1; i <= 3; i++) { K2MacFrames(macros, host, 1); Equal(host.Reads, i, "readings of one frame"); }
        K2MacFrames(macros, host, 100); Equal((host.Reads, macros.Rows.Count), (3, SolveMacros.PageSize), "pages that nobody looks at");
        macros.Seen(45); K2MacFrames(macros, host, 100); Equal((host.Reads, macros.Rows.Count), (4, 100), "the next page as the solver comes to it");
        // A search reads to the end, a page a frame, and draws the rows once for it.
        drawn = 0; macros.SetFilter("m4999"); for (int i = 0; i < 98; i++) { int before = host.Reads; K2MacFrames(macros, host, 1); Equal(host.Reads, before + 1, "pages of one frame"); }
        Equal((drawn, macros.List.Whole), (2, true), "the rows are drawn for each page"); Sequence(K2MacNames(macros), new[] { "m4999" });
        // A turn changes no macro: nothing is read again but the choice, and the rows stand. A change reads as much as is seen.
        int reads = host.Reads; macros.Take(host.Turn()); Check(macros.List.Whole, "a turn puts the library aside"); K2MacFrames(macros, host, 20); Equal(host.Reads, reads + 1, "the library is read for a turn");
        macros.SetFilter(""); macros.Seen(120); reads = host.Reads; macros.Take(host.Writes(() => { })); K2MacFrames(macros, host, 40); Equal((host.Reads - reads, macros.Rows.Count), (5, 150), "the pages after a change");
        // The solver turns on while they search: the page after a turn begins again, and that is no failure.
        macros.SetFilter("m3"); for (int i = 0; i < 40; i++) { macros.Take(host.Turn()); K2MacFrames(macros, host, 3); } Equal(macros.List.Untold, null, "a search fails for the solver's turns"); K2MacFrames(macros, host, 120); Equal(macros.Rows.Count, 1000);
        // As many rows are built as fit, whatever the library's size.
        Check(VirtualRows.Range(5000, 40, 90000, 800).Count <= 25, "rows out of sight are built"); string tiles = Repo(K2MacFiles[3]);
        Check(tiles.Contains("Item item = items[i]; if (item.Box.End.Y < from || item.Box.Position.Y > to) continue;", StringComparison.Ordinal) && !Regex.IsMatch(tiles[tiles.IndexOf("private void Lay()", StringComparison.Ordinal)..tiles.IndexOf("public override void _Draw()", StringComparison.Ordinal)], @"AddChild\("), "the shelf draws other tiles than those in view, or has a control for each");
    }

    private static void K2MacTheDraftAndItsPreview()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); SolveMacros macros = K2MacOpen(host);
        K2MacNotSent(macros.Press(SolveMacros.EmptyRow, "empty:Core"), SolveMacros.Empty, "an empty phase");
        macros.Activate("Cleanup"); K2MacArgs(macros.Press(SolveMacros.AddRow, "cycle"), "macro.add", """{"macro":{"record":"macro/cycle","version":1},"phase":"Cleanup"}""");
        macros.Activate(null); Equal(macros.Active, "Prepare", "the phases go round"); Equal((macros.Why(SolveMacros.PhaseRow, "Core"), macros.Why(SolveMacros.PhaseRow, "Macro")), (null, SolveMacros.NoPhase));
        macros.Take(host.Writes(() => host.Draft["Cleanup"].Add(("cycle", 1, null)))); K2MacNotSent(macros.Press(SolveMacros.EmptyRow, "empty:Cleanup"), SolveMacros.Again, "a draft that is read again"); K2MacFrames(macros, host);
        K2MacArgs(macros.Press(SolveMacros.EmptyRow, "empty:Cleanup"), "operation.phase.edit", """{"phase":"Cleanup","word":{"recipe":[]}}""");
        Sequence(macros.Menu("macro:1:cycle").Select(entry => (entry.Command, entry.Argument, entry.Label)), new (string, string?, string?)[] { ("macro.select", "macro:1:cycle", "Choose"), ("macro.add", "macro:1:cycle", "Add to the way there"), ("operation.preview", "macro:1:cycle", "Preview this macro alone") });
        // Only what works is in the menu.
        macros.Take(host.Writes(() => { host.Library["cycle"] = (2, 4, "full", "the macro is damaged"); host.Draft["Cleanup"].Clear(); })); K2MacFrames(macros, host); Sequence(macros.Menu("macro:2:cycle").Select(entry => entry.Command), new[] { "macro.select", "operation.preview" }); Equal(macros.Menu("macro:1:cycle").Count, 0);
        // With the dock out of sight nothing is read, and a row opens it.
        macros.Take(host.Writes(() => host.Library["cycle"] = (3, 4, "full", null))); macros.Step(host, seen: false, waits: false);
        Equal((macros.Why(SolveMacros.AddRow, null), macros.Why(LibraryModel.SaveRow, "phase:Core"), macros.Why(SolveMacros.OpenRow, null)), (null, null, null));
        Equal((macros.Opens(SolveMacros.AddRow, null), macros.Opens(LibraryModel.SaveRow, "phase:Core"), macros.Opens(SolveMacros.OpenRow, null), macros.Opens(SolveMacros.PhaseRow, "Core")), (true, true, false, false));
    }

    // The read of 25 December 2026, a: a control that is drawn while a reading is due is off, and the panel draws again only when
    // something changed. It has to be drawn again when the reading ends, also where the answer is the one of before.
    private static void K2MacWhatWasOffIsOnOnceItIsRead()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Chosen = ("cycle", 1); SolveMacros macros = K2MacOpen(host); string? off = "not drawn"; int drawn = 0;
        void Draw() { off = macros.Why(SolveMacros.AddRow, null); drawn++; }
        macros.Changed += Draw;
        // P with the dock closed, a turn, and the dock is opened: it is drawn before the first reading.
        macros.Step(host, seen: false, waits: false); macros.Activate(null); macros.Take(host.Turn()); Draw(); Equal(off, null, "a row opens the Library"); K2MacFrames(macros, host); Equal(off, null, "the button of the chosen macro stays off after the dock was opened");
        // A refusal, and a turn, which takes it from the screen.
        macros.Refuse("no"); macros.Take(host.Turn()); Equal(off, SolveMacros.Again); K2MacFrames(macros, host); Equal(off, null, "the button of the chosen macro stays off after a turn");
        // A turn that found nothing drawn as off draws nothing.
        drawn = 0; macros.Take(host.Turn()); K2MacFrames(macros, host); Equal(drawn, 0, "each turn draws the library anew");
    }

    // The read, d: the button of the question stands where Save stood. The second click of a double click, or a second Enter, is
    // not the solver's agreement, however many frames lie between.
    private static void K2MacADoubleClickReplacesNothing()
    {
        K2MacHost host = K2MacHolds(("cycle", 7, 4)); host.Draft["Core"].Add((null, 0, new[] { 3, -7 })); SolveMacros macros = K2MacNaming(host);
        macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("cycle")); string agreed = macros.Asked!.Argument("cycle"); K2MacFrames(macros, host, 30);
        // Three more clicks, each within the double-click time of the one before.
        for (int i = 0; i < 3; i++) { host.Now += SolveMacros.Deliberate - 100; K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), SolveMacros.NotAsked, "a save by click " + (i + 2) + " of one sequence"); K2MacFrames(macros, host, 1); }
        Equal(macros.Asked?.Argument("cycle"), agreed, "the question went with a click"); host.Now += SolveMacros.Deliberate; Check(macros.Press(LibraryModel.SaveRow, agreed) is { Row: "macro.save", Confirms: true }, "a deliberate press does not save: " + macros.Refused);
        // The time counts from the frame that drew the question, so a frame that took long is no time to read it.
        macros.Stay(); macros.Press(LibraryModel.SaveRow, "phase:Core"); K2MacFrames(macros, host); macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("cycle")); host.Now += 5000; K2MacFrames(macros, host, 1);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), SolveMacros.NotAsked, "a click behind a long frame"); Check(SolveMacros.Deliberate >= 900, "Windows lets a double click take 900 ms");
        // A new name needs no such wait.
        Check(macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("fresh")).Row != null, "a new name waits: " + macros.Refused);
    }

    // The read, e: Down and Enter in one frame. The choice went to the host and is not read yet, so Enter has none to add.
    private static void K2MacEnterTakesTheChoiceThatStands()
    {
        K2MacHost host = K2MacHolds(("a", 1, 2), ("b", 1, 3)); host.Chosen = ("a", 1); SolveMacros macros = K2MacOpen(host); Equal((macros.ChosenRow, macros.ChosenWhy), ("macro:1:a", (string?)null));
        host.Chosen = ("b", 1); macros.Take(host.Receipt()); Equal((macros.ChosenRow, macros.ChosenWhy), (null, SolveMacros.Again), "Enter adds the macro that was chosen before"); K2MacFrames(macros, host); Equal(macros.ChosenRow, "macro:1:b");
        macros.SetFilter("a"); Equal((macros.ChosenRow, macros.ChosenWhy), (null, SolveMacros.NeedsMacro)); string shelf = Repo(K2MacFiles[1]);
        // Enter on the shelf is for the tile that stands under the keys, and says it where there is none.
        Check(shelf.Contains("case \"Enter\" or \"Kp Enter\": Put(desk.Shelf.At, by); break;", StringComparison.Ordinal) && shelf.Contains("kept = tile == null ? SolveMacroWords.NoneChosen : window.Add(tile.Macro, by);", StringComparison.Ordinal), "Enter says another reason");
    }

    // The read, f: a dock so low that the list has less than one row.
    private static void K2MacAListLowerThanARowStillShowsOne()
    {
        foreach ((double offset, int row, double view, double to) in new[] { (0d, 3, 100d, 60d), (500, 3, 100, 120), (100, 3, 100, 100), (0, 3, 10, 120), (500, 3, 10, 120), (0, 0, 0, 0), (90, 2, 0, 80) })
            Equal(VirtualRows.Into(offset, row, 40, view), to, FormattableString.Invariant($"row {row} from {offset} in a list of {view}"));
        // The tiles stand under the heads of their orbits, so what is brought in sight is the tile with its head, also when the room under it grows.
        string tiles = Repo(K2MacFiles[3]); Check(tiles.Contains("Scroll.Resized += () => { QueueRedraw(); Callable.From(Into).CallDeferred(); };", StringComparison.Ordinal) && tiles.Contains("now.Box.Position.Y - High(Face(TextRole.Label))", StringComparison.Ordinal), "the chosen tile goes out of sight as the page below it opens");
        Check(Repo(K2MacFiles[1]).Contains("Math.Min(below.GetCombinedMinimumSize().Y, most)", StringComparison.Ordinal), "a page leaves no room for the tiles");
    }

    // The read, i: the question and its button are for the name that stands in the field.
    private static void K2MacTheQuestionFollowsTheTypedName()
    {
        K2MacHost host = K2MacHolds(("cycle", 7, 4)); host.Draft["Core"].Add((null, 0, new[] { 3, -7 })); SolveMacros macros = K2MacNaming(host); macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("cycle")); MacroNaming asked = macros.Asked!;
        foreach ((string typed, string yes, string argument) in new[] { ("cycle", "Save next version", "phase:Core:7:cycle"), (" cycle ", "Save next version", "phase:Core:7:cycle"), ("cycles", "Save", "phase:Core:0:cycles"), ("", "Save", "phase:Core:0:") })
            Equal((asked.For(typed).Yes, asked.For(typed).Text.Contains("cycle", StringComparison.Ordinal), asked.Argument(typed)), (yes, yes != "Save", argument), "the question for the name " + typed);
        string shelf = Repo(K2MacFiles[1]); Check(shelf.Contains("naming.Field.TextChanged += _ => Mark();", StringComparison.Ordinal) && shelf.Contains("MacroNaming shown = ask.For(naming.Text);", StringComparison.Ordinal), "the shelf does not follow the field");
    }

    // The read, b: a search whose rest cannot be read is not read any more.
    private static void K2MacARestThatFailedIsNotStillRead()
    {
        K2MacHost host = K2MacHolds(Enumerable.Range(0, 40).Select(i => ($"m{i:00}", 1L, 2)).ToArray()); SolveMacros macros = K2MacOpen(host, 2); macros.SetFilter("m39"); Equal(SolveMacroWords.Nothing(macros), SolveMacroWords.Searching);
        host.Fails = "the store is busy"; K2MacFrames(macros, host); Equal((SolveMacroWords.Nothing(macros), macros.List.Untold?.Why), (SolveMacroWords.NoMatchSoFar, "the store is busy"));
        host.Fails = null; macros.ReadAgain(); Equal(SolveMacroWords.Nothing(macros), SolveMacroWords.Searching); K2MacFrames(macros, host, 40); Sequence(K2MacNames(macros), new[] { "m39" });
    }

    // A press in the dock, a key, the palette and a row's menu come to one place, and the history and the preview keep their rows.
    private static void K2MacEveryWayIsTheSameWay()
    {
        foreach ((string row, string? argument, bool own) in new[] { ("operation.preview", null, false), ("operation.preview", "macro:4:x", true), ("operation.preview", "history:4", false), ("operation.preview", PreviewWords.First(2), false), ("operation.phase.edit", null, false), ("operation.phase.edit", "empty:Core", true),
            ("macro.save", null, true), ("macro.compose", null, false), ("macro.replace", "cycle", false), ("operation.execute", null, false), ("macro.base.open", null, true) }) Equal(SolveMacros.Handles(row, argument), own, row + " " + argument);
        CommandRegistry registry = LabRegistry(); foreach (string row in new[] { SolveMacros.OpenRow, SolveMacros.SelectRow, SolveMacros.AddRow, SolveMacros.PhaseRow, SolveMacros.EmptyRow, LibraryModel.SaveRow, PreviewWords.BuildRow }) Check(registry.Commands.ContainsKey(row), "no row " + row);
        string adapter = Repo(K2MacFiles[2]), chrome = Repo("renderer/shell/project/ShellChrome.cs"), adapters = Repo("renderer/shell/project/ShellAdapters.cs");
        Equal((Regex.Matches(adapter, @"macros\.Press\(").Count, Regex.Matches(adapter, @"window\.Step\(").Count, Regex.Matches(adapter, @"(desk|Desk|macros|Model)!?\.Step\(").Count), (1, 1, 0), "another place reads or presses"); Equal(Regex.Matches(adapter, @"seat\.Send\(").Count, 2, "another place sends than the rows of the table and those of the desk"); Check(adapter.Contains("public void Run(string row, string? argument, UserEvent by) => _seat?.Run(row, argument, by);", StringComparison.Ordinal), "the shelf has a way of its own");
        Check(adapter.IndexOf("seat.Prepare()", StringComparison.Ordinal) is > 0 and var prepared && prepared < adapter.IndexOf("macros.Press(", StringComparison.Ordinal), "a press goes before the keys on their way");
        Check(Regex.IsMatch(adapter, @"library\.SolveRead\(seat\.Host, request, present\);\s*return seat\.Follow\(\) \? request\.Failed\(SessionRows\.OtherSession\) : answer;"), "the window uses an answer before it follows the host");
        Check(adapters.Contains("new IShellAdapter[] { History, Preview, Steps, Draft, Macros, ", StringComparison.Ordinal), "the library's rows go to another package"); Check(!chrome.Contains("Macros.Dock", StringComparison.Ordinal) && Repo("renderer/shell/project/ShellParts.cs").Contains("new(Parts.Shelf, chrome => ShellAdapters.Macros.Shelf(chrome.Frame, chrome.Registry)", StringComparison.Ordinal), "the program's shelf is not the solve's");
    }
}
