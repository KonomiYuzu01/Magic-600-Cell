using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// K2 wiring package P4: the readings of the open solve. The answers are the host's own, which the Rust test
// the_tracked_answers_are_this_modules (renderer/bridge/host/src/readings/tests.rs) writes and checks. Program.cs registers
// this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ReadingsTests() => new (string, Action)[]
    {
        (nameof(K2ReadThePagesOfTheHistory), K2ReadThePagesOfTheHistory),
        (nameof(K2ReadPagesSkipAndRepeatNothing), K2ReadPagesSkipAndRepeatNothing),
        (nameof(K2ReadAnotherSolvesAnswerIsRefused), K2ReadAnotherSolvesAnswerIsRefused),
        (nameof(K2ReadAFailedReadingIsNoEmptyList), K2ReadAFailedReadingIsNoEmptyList),
        (nameof(K2ReadAnActionIsAskedForByTheEntrysNumber), K2ReadAnActionIsAskedForByTheEntrysNumber),
        (nameof(K2ReadAHintsCodeHasWords), K2ReadAHintsCodeHasWords),
        (nameof(K2ReadAMacroThatCannotBeUsedSaysWhy), K2ReadAMacroThatCannotBeUsedSaysWhy),
        (nameof(K2ReadThePhasesOfTheDraft), K2ReadThePhasesOfTheDraft),
        (nameof(K2ReadTheShellReadsThroughThisFile), K2ReadTheShellReadsThroughThisFile),
    };

    // One answer of the file: the request that it is to, the moment that the solve stood at, and the answer's text.
    private static (string Request, SolveMoment Present, string Answer) K2ReadCase(string name)
    {
        using JsonDocument file = JsonDocument.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"));
        JsonElement one = file.RootElement.GetProperty("cases").EnumerateArray().Single(of => of.GetProperty("name").GetString() == name);
        SolveMoment? present = SolveMoment.Of("o1", one.GetProperty("revision").GetRawText());
        return (one.GetProperty("request").GetRawText(), present ?? throw new Exception("the revision does not read"), one.GetProperty("answer").GetRawText());
    }

    private static string K2ReadRevision(string name) => JsonNode.Parse(K2ReadCase(name).Answer)!["revision"]!.ToJsonString();

    // The value of that answer to the request that the window writes, which is the one that the host was asked.
    private static T K2ReadTold<T>(string name, SolveRequest<T> request) where T : class
    {
        (string asked, SolveMoment present, string answer) = K2ReadCase(name);
        Check(JsonNode.DeepEquals(JsonNode.Parse(asked), JsonNode.Parse(request.Json)), name + ": the window asks " + request.Json);
        return request.Read(answer, present) switch
        {
            SolveTold<T> told when told.Of == present => told.Value,
            SolveUntold<T> untold => throw new Exception(name + ": " + untold.Reason),
            _ => throw new Exception(name + ": told of another moment"),
        };
    }

    private static SolveRefusal K2ReadUntold<T>(SolveAnswer<T> answer, string code, string what) where T : class
    {
        Check(answer is SolveUntold<T>, what + " was taken");
        SolveRefusal reason = ((SolveUntold<T>)answer).Reason;
        Equal(reason.Code, code, what);
        Check(reason.Why.Length > 0, what + " says nothing");
        return reason;
    }

    private static SolveHistoryPage K2ReadFirst() => K2ReadTold("history first", SolveRequests.History(false, 4));

    private static void K2ReadThePagesOfTheHistory()
    {
        SolveHistoryPage first = K2ReadFirst(), next = K2ReadTold("history next", SolveRequests.History(false, 4, first));
        SolveHistoryPage all = first.With(next) ?? throw new Exception("the pages do not follow each other");
        Sequence(all.Entries.Select(entry => entry.Entry), new long[] { 9, 8, 7, 6, 5, 4, 3, 2 }, "the newest entry first");
        Equal((all.At, first.Entries[0].State, first.Entries[1].State), (8L, "undone", "applied"));
        Check(first.Undo.Can && first.Redo.Can && first.Start!.Can, "the head says what can be done");
        SolveEntry macro = first.Entries[1], saved = all.Entries.First(entry => entry.Row == "macro.save");
        Equal((macro.Class, macro.Letters, macro.Utc), ("word", 6L, "2026-12-25T11:03:04Z"));
        Check(macro.Witness is { Literal: not null } && saved.Witness == null, "a word has a witness and a saved macro none");
        Equal(all.Entries.Single(entry => entry.Entry == 2).Origin?.Kind, "typed");
        SolveHistoryPage layout = K2ReadTold("history layout", SolveRequests.History(true, 4));
        Check(layout is { Layout: true, Entries.Count: 0, Next: null, Start: null } && !layout.Undo.Can, "the layout has no step");
        Equal(K2ReadTold("history empty", SolveRequests.History(false, 4)).Entries.Count, 0, "a new solve has no entry");
    }

    // A page is joined only to the one that it was asked for after, and a page whose own rows are out of order is none.
    private static void K2ReadPagesSkipAndRepeatNothing()
    {
        SolveHistoryPage first = K2ReadFirst(), next = K2ReadTold("history next", SolveRequests.History(false, 4, first));
        SolveHistoryPage third = next with { Before = next.Next, Entries = next.Entries.Select(entry => entry with { Entry = entry.Entry - 4 }).ToArray() };
        Check(first.With(third) == null, "a page was skipped");
        Check(first.With(first) == null && first.With(next)!.With(next) == null, "a page was repeated");
        Check(first.With(next with { Reading = "{}" }) == null && first.With(next with { Layout = true }) == null, "a page of another reading was joined");
        (_, SolveMoment present, string answer) = K2ReadCase("history first");
        foreach (var change in new Action<JsonArray>[] { entries => entries.Insert(1, entries[0]!.DeepClone()), entries => entries.RemoveAt(entries.Count - 1), entries => { JsonNode top = entries[0]!; entries.RemoveAt(0); entries.Insert(1, top); } })
        {
            JsonNode changed = JsonNode.Parse(answer)!; change(changed["value"]!["entries"]!.AsArray());
            K2ReadUntold(SolveRequests.History(false, 4).Read(changed.ToJsonString(), present), SolveRequests.Unread, "a page out of order");
        }
        SolveLibraryPage macros = K2ReadTold("library first", SolveRequests.Library(3)), rest = K2ReadTold("library next", SolveRequests.Library(3, macros));
        Sequence(macros.With(rest)!.Macros.Select(macro => macro.Name), new[] { "cycle", "damaged", "old", "turns of the menu" });
        Check(macros.With(macros) == null && macros.With(rest with { After = "macro/cycle" }) == null && rest.With(macros) == null, "the library was joined wrongly");
        // A turn in between: the page behind the cursor is refused in words.
        foreach (SolveRefusal stale in new[]
        {
            K2ReadUntold(SolveRequests.History(false, 4, first).Read(K2ReadCase("history stale").Answer, K2ReadCase("history stale").Present), SolveRequests.Stale, "a stale cursor"),
            K2ReadUntold(SolveRequests.Library(3, macros).Read(K2ReadCase("library stale").Answer, K2ReadCase("library stale").Present), SolveRequests.Stale, "a stale cursor of the library"),
        })
            Equal(stale.Why, SolveRequests.Changed, "the host's words and the window's");
    }

    // An answer of another opening, session, epoch or revision is refused, field by field, and so is one to another request.
    private static void K2ReadAnotherSolvesAnswerIsRefused()
    {
        (_, SolveMoment present, string answer) = K2ReadCase("history first");
        var request = SolveRequests.History(false, 4);
        Check(request.Read(answer, present) is SolveTold<SolveHistoryPage>, "the present answer is taken");
        foreach (SolveMoment other in new[]
        {
            present with { Opening = "o2" }, present with { Session = "another" }, present with { Epoch = present.Epoch + 1 }, present with { Identity = "another" }, present with { Mode = "jumble_on" },
            present with { Head = "e2" }, present with { State = present.State + 1 }, present with { Workspace = present.Workspace + 1 }, present with { Protection = present.Protection + 1 }, present with { Digest = "another" },
        })
        {
            K2ReadUntold(request.Read(answer, other), SolveRequests.Stale, "the answer of another moment, " + other);
            K2ReadUntold(SolveRequests.Phases.Read(K2ReadCase("phases").Answer, other), SolveRequests.Stale, "the phases of another moment");
        }
        // The refusal of an earlier moment is no answer of the present one either.
        K2ReadUntold(request.Read(answer, K2ReadCase("history empty").Present), SolveRequests.Stale, "an earlier solve");
        foreach (var asked in new[] { SolveRequests.History(false, 5), SolveRequests.History(true, 4) })
            K2ReadUntold(asked.Read(answer, present), SolveRequests.Foreign, "the answer to another request");
        K2ReadUntold(SolveRequests.Selected.Read(answer, present), SolveRequests.Foreign, "the answer to another reading");
        Check(SolveMoment.Of("o1", "{}") == null && SolveMoment.Of("o1", "") == null && SolveMoment.Of("", K2ReadRevision("history first")) == null, "no revision is no moment");
        // The present moment is what the newest receipt says of the solve after its command.
        const string side = "{\"before\":null,\"after\":{\"cursor\":0,\"length\":0},\"undo\":null,\"redo\":null}";
        CommandReceipt Receipt(string opening, string revision) => CommandReceipt.Read("{\"version\":1,\"receipts\":[{\"version\":1,\"sequence\":1,\"opening\":" + opening + ",\"source\":\"session\",\"ticket\":null,\"row\":null,\"args\":null,\"letters\":null,\"outcome\":\"committed\",\"code\":null,"
            + "\"message\":null,\"preview\":null,\"job\":null,\"before\":null,\"after\":" + revision + ",\"display\":{\"state\":\"current\",\"engine_revision\":1},\"history\":{\"changed\":\"none\",\"how\":null,\"steps\":0,\"mechanical\":" + side + ",\"workspace\":" + side + "}}]}").Single();
        Equal(Receipt("\"o1\"", K2ReadRevision("history first")).Moment, present, "the receipt's moment is the reading's");
        Check(Receipt("null", K2ReadRevision("history first")).Moment == null, "a receipt without an opening names no moment");
    }

    // Whatever goes wrong, there is no value: a text that does not read, a field that is missing anywhere, a call that failed.
    private static void K2ReadAFailedReadingIsNoEmptyList()
    {
        (_, SolveMoment present, string answer) = K2ReadCase("library first");
        var request = SolveRequests.Library(3);
        foreach (string broken in new[] { "", "null", "[]", "{}", answer[..^1], answer.Replace("\"version\":1", "\"version\":2", StringComparison.Ordinal) })
            K2ReadUntold(request.Read(broken, present), SolveRequests.Unread, "an answer that does not read");
        void Without<T>(string name, SolveRequest<T> asked, Func<JsonNode, JsonNode> of, params string[] may) where T : class
        {
            (_, SolveMoment at, string whole) = K2ReadCase(name);
            foreach (string field in of(JsonNode.Parse(whole)!).AsObject().Select(pair => pair.Key).Except(may).ToArray())
            {
                JsonNode cut = JsonNode.Parse(whole)!; of(cut).AsObject().Remove(field);
                K2ReadUntold(asked.Read(cut.ToJsonString(), at), SolveRequests.Unread, name + " without " + field);
            }
        }
        Without("library first", request, root => root, "read");
        // An empty list's own fields too: one that is missing is not the empty list.
        foreach (string library in new[] { "library first", "library empty" }) Without(library, request, root => root["value"]!);
        Without("history empty", SolveRequests.History(false, 4), root => root["value"]!, "history", "reading", "revision", "version");
        Without("selected none", SolveRequests.Selected, root => root["value"]!);
        Without("library first", request, root => root["value"]!["macros"]![1]!, "effect", "note", "origin", "pending", "saved", "tile", "ways");
        Without("history first", SolveRequests.History(false, 4), root => root["value"]!, "history", "reading", "revision", "version");
        Without("history first", SolveRequests.History(false, 4), root => root["value"]!["entries"]![0]!, "aids", "caller", "event");
        Without("phases changed", SolveRequests.Phases, root => root["value"]!["phases"]![1]!);
        Without("selected", SolveRequests.Selected, root => root["value"]!);
        (_, SolveMoment there, string full) = K2ReadCase("history first");
        JsonNode emptied = JsonNode.Parse(full)!; emptied["value"]!["entries"] = new JsonArray(); emptied["value"]!["next"] = null;
        K2ReadUntold(SolveRequests.History(false, 4).Read(emptied.ToJsonString(), there), SolveRequests.Unread, "no entries where the solve has some");
        SolveRefusal failed = K2ReadUntold(request.Failed("no session is open"), SolveRequests.Unread, "a call that failed");
        Equal(failed.Why, "no session is open");
        K2ReadUntold(request.Failed(""), SolveRequests.Unread, "a call that failed without a reason");
        Equal(K2ReadTold("library empty", request).Macros.Count, 0, "an empty library is told as one");
    }

    private static void K2ReadAnActionIsAskedForByTheEntrysNumber()
    {
        SolveHistoryPage first = K2ReadFirst(); long undone = first.Entries[0].Entry, head = first.Entries[1].Entry;
        SolveAction redo = K2ReadTold("action redo", SolveRequests.Action(first, undone, "redo")), undo = K2ReadTold("action undo", SolveRequests.Action(first, head, "undo"));
        Equal((redo.Row, redo.Args, redo.Confirm), ("session.redo", "{\"hint\":{\"order\":10,\"target\":9}}", false));
        Equal((undo, first.Undo), (first.Entries[1].Actions["undo"], undo), "the page and the head say the same");
        SolveAction copy = K2ReadTold("action copy", SolveRequests.Action(first, head, "copy")), preview = K2ReadTold("action preview", SolveRequests.Action(first, head, "preview"));
        Check(copy is { Can: true, Row: null } && copy.Recipe!.Contains("[3,-7,12,5]", StringComparison.Ordinal), "a copy is the word");
        Check(preview is { Can: true, Row: "operation.preview" } && preview.Args!.Contains(copy.Recipe!, StringComparison.Ordinal), "a preview is a draft of the word");
        Check(first.Entries[0].Actions["undo"] is { Can: false, Row: null } && first.Entries.SelectMany(entry => entry.Actions.Values).All(action => action.Can || action.Refusal!.Why.Length > 0), "what cannot be done says why");
        SolveAction save = K2ReadTold("action save", SolveRequests.Action(first, head, "save"));
        Check(save is { Can: true, Row: "macro.save", Confirm: true } && save.Args == "{\"word\":{\"history\":{\"first\":8,\"last\":8}}}", "saving an entry names it for macro.save, which asks for the name");
        Check(SolveRequests.Action(first, head, "partial", 2).Json.EndsWith(",\"entry\":8,\"action\":\"partial\",\"move\":2}", StringComparison.Ordinal), "a partial undo names the turns that stay");
    }

    // The codes are the layer's: one that is renamed there is found here.
    private static void K2ReadAHintsCodeHasWords()
    {
        string codes = Repo("rust/c600-command/src/receipt.rs") + Repo("rust/c600-kernel/src/lib.rs");
        foreach (var (code, words) in SolveAction.Words)
        {
            Check(codes.Contains("\"" + code + "\"", StringComparison.Ordinal), "the layer has no " + code);
            Equal(SolveAction.Hint(code), new SolveRefusal(code, words));
        }
        Equal(SolveAction.Hint("KN5:input.unknown_row"), new SolveRefusal("KN5:input.unknown_row", SolveAction.NotNow), "a code is no word for the screen");
        Equal(SolveAction.Hint("Saving a history entry as a macro is not built.").Why, "Saving a history entry as a macro is not built.");
    }

    private static void K2ReadAMacroThatCannotBeUsedSaysWhy()
    {
        SolveLibraryPage first = K2ReadTold("library first", SolveRequests.Library(3)), next = K2ReadTold("library next", SolveRequests.Library(3, first));
        SolveMacro[] macros = first.With(next)!.Macros.ToArray();
        Check(macros[0] is { Name: "cycle", Version: 2, Refusal: null, Word: { Alphabet: "full", Length: 4 } }, "a macro that the draft takes");
        Equal(macros[0].Reference, "{\"record\":\"macro/cycle\",\"version\":2}", "what macro.select takes");
        Check(macros[1] is { Word: null } && macros[1].Refusal!.Why.Contains("damaged", StringComparison.Ordinal), "a damaged macro");
        Check(macros[2] is { Word: null } && macros[2].Refusal!.Why.Contains("another version", StringComparison.Ordinal), "a macro of another version");
        Check(macros[3] is { Word.Alphabet: "menu" } && macros[3].Refusal!.Why.Contains("Jumble on", StringComparison.Ordinal), "a macro of the other alphabet");
        // A macro that gives no word and no reason does not read, and nothing of the page is then taken.
        (_, SolveMoment present, string answer) = K2ReadCase("library first");
        JsonNode silent = JsonNode.Parse(answer)!; silent["value"]!["macros"]![1]!["refusal"] = null;
        K2ReadUntold(SolveRequests.Library(3).Read(silent.ToJsonString(), present), SolveRequests.Unread, "a macro without a reason");
        Equal(K2ReadTold("selected", SolveRequests.Selected).Macro, macros[0], "the chosen macro is the library's");
        Check(K2ReadTold("selected none", SolveRequests.Selected) is { Macro: null, Gone: null }, "none is chosen");
        Check(K2ReadTold("selected changed", SolveRequests.Selected) is { Macro: null } gone && gone.Gone!.Why.Contains("changed", StringComparison.Ordinal), "the chosen one changed");
    }

    private static void K2ReadThePhasesOfTheDraft()
    {
        SolvePhases phases = K2ReadTold("phases", SolveRequests.Phases), changed = K2ReadTold("phases changed", SolveRequests.Phases);
        Sequence(phases.Prepare.Letters!, new[] { 1, -2 }); Sequence(phases.Prepare.Parts!.Single().Letters!, new[] { 1, -2 });
        Equal((phases.Core.Turns, phases.Core.Parts!.Single().Record, phases.Core.Parts!.Single().Version), (4L, "macro/cycle", 2L));
        Check(phases.Cleanup is { Turns: 0, Parts.Count: 0, Refusal: null, Notice: null }, "an empty phase");
        Check(changed.Core is { Turns: null, Letters: null, Parts.Count: 1 } && changed.Core.Refusal!.Why.Contains("changed", StringComparison.Ordinal), "a phase whose macro changed says so");
        (_, SolveMoment present, string answer) = K2ReadCase("phases");
        foreach (string field in new[] { "parts", "letters" })
        {
            // Too long to list: null and said so. Null alone is not whole.
            JsonNode cut = JsonNode.Parse(answer)!; JsonNode core = cut["value"]!["phases"]![1]!; core[field] = null;
            K2ReadUntold(SolveRequests.Phases.Read(cut.ToJsonString(), present), SolveRequests.Unread, "a phase without its " + field);
            core["notice"] = "This phase is too long to list.";
            Check(SolveRequests.Phases.Read(cut.ToJsonString(), present) is SolveTold<SolvePhases> { Value.Core: { Turns: 4, Notice: not null } }, "a phase that is too long");
        }
    }

    // The shell has one way to these answers, and it goes through the refusals above.
    private static void K2ReadTheShellReadsThroughThisFile()
    {
        string binding = Repo("renderer/shell/project/HostLibrary.Readings.cs");
        Check(binding.Contains("== Ok ? request.Read(Answer(host), present) : request.Failed(LastError(host));", StringComparison.Ordinal), "an answer is read only for the present solve");
        Equal(binding.Split("\"m6h_solve_read\"").Length, 3, "the export is named in the list and in one call");
    }
}
