using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 7: the draft of the open solve. Each "never" of its brief has its test here. K2DraftHost answers as the layer
// does (solving.rs, routes in the host's lib.rs); the history and the preview are the host's recorded answers, in which a test
// changes fields that they have. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2DraftTests() => new (string, Action)[]
    {
        (nameof(K2DraftWhatIsShownIsWhatTheHostHolds), K2DraftWhatIsShownIsWhatTheHostHolds),
        (nameof(K2DraftACutWordSaysThatItIsCut), K2DraftACutWordSaysThatItIsCut),
        (nameof(K2DraftAnInvertedPartSaysSo), K2DraftAnInvertedPartSaysSo),
        (nameof(K2DraftAKeyInTheFieldIsAKeyOfTheField), K2DraftAKeyInTheFieldIsAKeyOfTheField),
        (nameof(K2DraftEnterWritesOnceIntoItsPhaseAndSolve), K2DraftEnterWritesOnceIntoItsPhaseAndSolve),
        (nameof(K2DraftATypedWordStaysUntilTheHostTookIt), K2DraftATypedWordStaysUntilTheHostTookIt),
        (nameof(K2DraftOnlyWordBracketsAreAdded), K2DraftOnlyWordBracketsAreAdded),
        (nameof(K2DraftTheSwitchIsTheRouteOfTheNextKey), K2DraftTheSwitchIsTheRouteOfTheNextKey),
        (nameof(K2DraftARefusedTurnOffersTheDraftAndOnlyThat), K2DraftARefusedTurnOffersTheDraftAndOnlyThat),
        (nameof(K2DraftPassedIsOfThisDraftPolicyAndLocks), K2DraftPassedIsOfThisDraftPolicyAndLocks),
        (nameof(K2DraftAPolicyIsAskedForOnce), K2DraftAPolicyIsAskedForOnce),
        (nameof(K2DraftTheWindowSendsNothingByItself), K2DraftTheWindowSendsNothingByItself),
        (nameof(K2DraftWithJumbleOnItIsOffAndSaysWhy), K2DraftWithJumbleOnItIsOffAndSaysWhy),
        (nameof(K2DraftWithJumbleOnThePolicyWorks), K2DraftWithJumbleOnThePolicyWorks),
        (nameof(K2CheckAPressSendsACheckAndNothingElse), K2CheckAPressSendsACheckAndNothingElse),
        (nameof(K2CheckTheMarkSaysWhatTheHostSaid), K2CheckTheMarkSaysWhatTheHostSaid),
        (nameof(K2CheckTheMarkOutlivesNoChange), K2CheckTheMarkOutlivesNoChange),
        (nameof(K2DraftALongWordNeverStandsInTheFieldWhole), K2DraftALongWordNeverStandsInTheFieldWhole),
        (nameof(K2DraftARefusalStandsAtItsPhase), K2DraftARefusalStandsAtItsPhase),
        (nameof(K2DraftTheNextUndoIsNamedBefore), K2DraftTheNextUndoIsNamedBefore),
        (nameof(K2DraftOnePhaseIsTheActiveOneEverywhere), K2DraftOnePhaseIsTheActiveOneEverywhere),
        (nameof(K2DraftSavingIsTheLibrarys), K2DraftSavingIsTheLibrarys),
        (nameof(K2DraftItReadsOnceForAState), K2DraftItReadsOnceForAState),
        (nameof(K2DraftTheStepsComeOnceIntoAChangedLayout), K2DraftTheStepsComeOnceIntoAChangedLayout),
        (nameof(K2DraftThePreviewHasItsRoomBesideTheSteps), K2DraftThePreviewHasItsRoomBesideTheSteps),
        (nameof(K2DraftTheWindowKeepsToTheRules), K2DraftTheWindowKeepsToTheRules),
        (nameof(K2DraftThePressPreviewsWhatTheStepsShow), K2DraftThePressPreviewsWhatTheStepsShow),
        (nameof(K2DraftNoPressAndNoKeyCommits), K2DraftNoPressAndNoKeyCommits),
        (nameof(K2DraftTheKeyOfThePreviewIsNoKeyInAText), K2DraftTheKeyOfThePreviewIsNoKeyInAText),
        (nameof(K2DraftTheSearchNamesTheKeyOfItsPlace), K2DraftTheSearchNamesTheKeyOfItsPlace),
        (nameof(K2DraftACloseNamesATypedWordAndNothingElse), K2DraftACloseNamesATypedWordAndNothingElse),
        (nameof(K2DraftALongWordsFieldLetsNoKeyThrough), K2DraftALongWordsFieldLetsNoKeyThrough),
        (nameof(K2DraftTheStepsOfAPreviewAreTheDraftsTurns), K2DraftTheStepsOfAPreviewAreTheDraftsTurns),
        (nameof(K2DraftAnInputMethodTakesNoKeyOfAWord), K2DraftAnInputMethodTakesNoKeyOfAWord),
    };

    private static JsonNode K2DraftRecorded(string name) => JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"))!["cases"]!.AsArray().Single(one => (string)one!["name"]! == name)!["answer"]!["value"]!.DeepClone();
    private static JsonNode K2DraftPreview(string name) => JsonNode.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(Lab, "tests/host_preview_answers.json")))![name]!["result"]!.DeepClone();

    // The host and the layer behind it, as far as the draft sees them.
    private sealed class K2DraftHost : IDraftHost
    {
        public static readonly string[] Names = { "Prepare", "Core", "Cleanup" };
        public readonly Dictionary<string, List<JsonObject>> Phases = Names.ToDictionary(name => name, _ => new List<JsonObject>());
        public string Opening = "o1", Mode = "jumble_off", PolicyName = "net";
        public int State, Workspace, Protection, At = 1, Entry = 8, Reads;
        public bool ToDraft;
        public string? Busy, Fails, Refuses, NamingWhy;
        public ulong? Preview;
        public string? Answer;
        // How many turns were just committed from the draft (solving.rs, just_committed), and the phases as they stood then.
        public long? Committed;
        private Dictionary<string, List<JsonObject>> committed = new();
        // The host works a preview out; a phase that does not read; the drafts that it was asked to preview.
        public bool Works;
        public string? Broken;
        public readonly List<string> Previewed = new();
        // The entry that the head stands at, by the recorded page's number, and what else a test changes in a page.
        public int Head = 8;
        public Action<JsonNode>? Page;
        public Action? OnPrepare, Meanwhile, OnSend;
        public SolveDraft Line = null!;
        public readonly List<string> Sent = new(), Said = new(), Asked = new(), Library = new();

        public K2DraftHost() { Line = new SolveDraft(this, row => row); Line.Take(Receipt()); Settle(); }

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = Protection, ["digest"] = "d" + State };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;
        public CommandReceipt Receipt(string? row = null, CommandOutcome outcome = CommandOutcome.Committed, string? message = null, string? code = null) =>
            new K2MacHost().Receipt(outcome, message) with { Moment = Moment, Opening = Opening, Row = row, Code = code };
        public void Settle(int steps = 8) { for (int i = 0; i < steps; i++) Line.Step(true, false); }
        public DraftView View => Line.View!;
        public DraftPhaseView Phase(string name) => View.Phases.Single(phase => phase.Name == name);

        public static JsonObject Turns(params int[] letters) => new() { ["letters"] = JsonSerializer.SerializeToNode(letters) };
        public static JsonObject Kept(string record, bool inverse = false) { var part = new JsonObject { ["record"] = record, ["version"] = 2, ["digest"] = "x" }; if (inverse) part["inverse"] = true; return part; }
        // Something else changed the draft or the puzzle.
        public void Writes(string phase, params JsonObject[] parts) { Phases[phase] = parts.ToList(); Committed = null; Workspace++; Line.Take(Receipt()); }
        public void Turn() { State++; Line.Take(Receipt(SolveDraft.TurnRow)); }
        // The solver commits the draft's preview: the layer empties the phases with it.
        public void Commits()
        {
            committed = Names.ToDictionary(name => name, name => Phases[name]); Committed = Names.Sum(name => Letters(Phases[name]).Length);
            foreach (string name in Names) Phases[name] = new();
            State++; Preview = null; Line.Take(Receipt(PreviewWords.CommitRow));
        }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) => Said.Add(row + ": " + why);
        public readonly List<string> Told = new();
        public void Tell(string words) => Told.Add(words);
        public int Route() => At + (ToDraft ? 4 : 0);
        HostPreview? IDraftHost.Preview() => new(Preview, true, 0, null, Works ? new WordAtWork(99, 5000) : null);
        private int[] Letters(IEnumerable<JsonObject> parts) => parts.SelectMany(part => part["letters"] is JsonArray turns ? turns.Select(one => (int)one!) : new[] { 1, 2, 3, 4 }).ToArray();
        public string? Result(ulong preview) => Answer;

        // The checks: the job of the newest one, and the host's typed result for its command, its request and its digest.
        public ulong Job = 50;
        public JsonObject? CheckAnswer;
        string? IDraftHost.Checked(string command, string request, string digest) => (command, request, digest) == ("c" + Job, "r" + Job, "d" + Job) ? CheckAnswer?.ToJsonString() : null;
        public string? Mark => Line.Mark?.Text;
        // The check that runs ends, as its job's receipt tells.
        public void Ends(CommandOutcome outcome = CommandOutcome.NoEffect, ulong? job = null, params int[] moves)
        {
            CheckAnswer = new JsonObject { ["type"] = "check", ["stale"] = false, ["dropped"] = false, ["value"] = new JsonObject {
                ["verdict"] = moves.Length == 0 ? "clear" : "moves", ["mode"] = PolicyName, ["letters"] = 4, ["first_refused_prefix"] = PolicyName == "strict" && moves.Length > 0 ? 3 : null, ["source"] = null,
                ["conflicts"] = new JsonArray(moves.Select(orbit => (JsonNode)new JsonObject { ["orbit"] = orbit, ["pieces"] = 1, ["stickers"] = 1 }).ToArray()) } };
            Line.Take(Receipt(SolveDraft.CheckRow, outcome) with { Job = job ?? Job, Command = "c" + Job, Request = "r" + Job, Result = outcome == CommandOutcome.NoEffect ? ("check", "d" + Job) : null });
        }
        void IDraftHost.Library(string phase, bool quiet) => Library.Add(phase + (quiet ? " quietly" : ""));
        public void OpenLibrary() => Library.Add("open");
        public string? Naming(string phase) { if (NamingWhy == null) Library.Add("name " + phase); return NamingWhy; }

        // The layer's own reading of a typed word: word[...] with whole numbers between commas, and nothing else (parser.rs).
        private static int[]? Letters(string text)
        {
            Match word = Regex.Match(text, @"\Aword\[(.*)\]\z", RegexOptions.Singleline); if (!word.Success) return null;
            if (word.Groups[1].Value.Trim().Length == 0) return Array.Empty<int>();
            int[] letters = word.Groups[1].Value.Split(',').Select(one => int.TryParse(one.Trim(), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out int n) && n != 0 && Math.Abs(n) <= 1200 ? n : 0).ToArray();
            return letters.Contains(0) ? null : letters;
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add($"{row} {args}{(confirms ? " confirmed" : "")}");
            Action? then = OnSend; OnSend = null; then?.Invoke();
            JsonNode of = JsonNode.Parse(args)!; string? why = Refuses; Refuses = null; bool writes = false;
            if (why == null)
                switch (row)
                {
                    case SolveDraft.RouteRow: ToDraft = (string)of["destination"]! == "draft"; break;
                    case SolveDraft.PhaseRow: At = Array.IndexOf(Names, (string)of["phase"]!) + 1; break;
                    case SolveDraft.PolicyRow: if (!confirms) why = "the policy is changed by a confirmed press"; else { PolicyName = (string)of["policy"]!; Protection++; writes = true; } break;
                    case SolveDraft.CleanupRow: if (Phases["Prepare"].Count == 0) why = "Prepare is empty, so there is nothing that Cleanup could undo"; else { Phases["Cleanup"] = new() { Turns(9) }; writes = true; } break;
                    case SolveDraft.EditRow when (string?)of["word"]!["record"] == "solving/draft":
                        if (Committed == null) why = "no steps of the draft were just committed"; else { foreach (string name in Names) Phases[name] = committed[name]; writes = true; }
                        break;
                    case SolveDraft.EditRow:
                        int[]? letters = of["word"]!["text"] is { } text ? Letters((string)text!) : Array.Empty<int>();
                        if (letters == null) why = "the word does not read: word[...] with whole numbers between commas";
                        else { Phases[(string)of["phase"]!] = letters.Length == 0 ? new() : new() { Turns(letters) }; writes = true; }
                        break;
                    // Its own draft, as it stands now. The answer comes later, as a job's receipt (Previews).
                    case SolveDraft.PreviewRow: Equal(args, SolveDraft.DraftRecord); Previewed.Add(string.Join(" | ", Names.Select(name => string.Join(",", Letters(Phases[name]))))); break;
                    case SolveDraft.CheckRow: Job++; return new SentCall(SentState.Running, Job);
                    default: throw new InvalidOperationException("the draft sent " + row);
                }
            if (writes) { Workspace++; Entry++; Committed = null; }
            CommandReceipt receipt = Receipt(row, why != null ? CommandOutcome.Refused : writes ? CommandOutcome.Committed : CommandOutcome.NoEffect, why);
            Line.Take(receipt);
            return new SentCall(SentState.Ended) { Receipt = receipt };
        }

        // The recorded page: entry 8 is the head and 9 stands undone over it. The numbers have gaps, as in a solve with steps of the
        // layout and undos between them, and the host knows no page from a number that is no entry (history.rs, history_page).
        private JsonNode? History(JsonNode asked)
        {
            JsonNode page = K2DraftRecorded("history first"); long? before = (long?)asked["before"];
            JsonNode[] all = page["entries"]!.AsArray().Select(row => row!.DeepClone()).ToArray(); foreach (JsonNode row in all) row["entry"] = 10 * (long)row["entry"]!;
            if (before != null && all.All(row => (long)row["entry"]! != before)) return null;
            JsonNode[] left = all.Where(row => before == null || (long)row["entry"]! < before).ToArray(), rows = left.Take((int)asked["limit"]!).ToArray();
            page["entries"] = new JsonArray(rows); page["next"] = rows.Length == left.Length ? null : (long)rows[^1]["entry"]!; page["head"]!["entry"] = 10 * Head; Page?.Invoke(page);
            return page;
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++; JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; Asked.Add(read);
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            if (Fails != null) return request.Failed(Fails);
            if (read == "history.page" && History(asked) == null) return request.Failed("no such entry");
            JsonNode value = read switch
            {
                "solve.roles" => new JsonObject { ["policy"] = PolicyName },
                "history.page" => History(asked)!,
                _ => new JsonObject
                {
                    ["committed"] = Committed, ["phases"] = new JsonArray(Names.Select(name =>
                    {
                        // More than the host lists comes back as its length alone (readings.rs, PHASE_BYTES).
                        int[] letters = Letters(Phases[name]); bool whole = letters.Length <= 4000;
                        if (Broken == name) return new JsonObject { ["phase"] = name, ["record"] = "solving/draft/" + name.ToLowerInvariant(), ["refusal"] = new JsonObject { ["code"] = "KN5:missing.record", ["message"] = "its macro is gone" }, ["turns"] = null, ["notice"] = null, ["letters"] = null, ["parts"] = new JsonArray() };
                        return (JsonNode)new JsonObject
                        {
                            ["phase"] = name, ["record"] = "solving/draft/" + name.ToLowerInvariant(), ["refusal"] = null, ["turns"] = letters.Length, ["notice"] = whole ? null : "This phase is too long to list.",
                            ["letters"] = whole ? JsonSerializer.SerializeToNode(letters) : null, ["parts"] = whole ? new JsonArray(Phases[name].Select(part => part.DeepClone()).ToArray()) : null,
                        };
                    }).ToArray()),
                },
            };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision,
                ["reading"] = new JsonObject(), ["refused"] = null, ["value"] = value }.ToJsonString(), present);
        }

        // The draft was previewed: the host's recorded answer, for this moment, this policy and this number.
        public void Previews(string recorded = "typed", ulong id = 21, string args = SolveDraft.DraftRecord)
        {
            JsonNode answer = K2DraftPreview(recorded), of = answer["value"]!["deps"]!;
            (of["epoch"], of["identity"], of["mode"], of["state"], of["protection"]) = (1, "full", Mode, State, Protection);
            answer["value"]!["id"] = id; answer["effect"]!["preview"] = id; answer["effect"]!["policy"] = PolicyName;
            (Preview, Answer) = (id, answer.ToJsonString());
            Line.Take(Receipt(PreviewWords.BuildRow, CommandOutcome.NoEffect) with { Args = args, Preview = id, Source = "job" });
        }
        public void Changes(Action<JsonNode> change) { JsonNode answer = JsonNode.Parse(Answer!)!; change(answer); Answer = answer.ToJsonString(); }
        public string Chip => View.Check is { } check ? CheckChipWords.Text(check) : "none";
        public void Types(string phase, string text) => Line.Type(phase, text);
        public void Enters(string phase) => Line.Press(SolveDraft.EditRow, SolveDraft.Enters + phase);
    }

    // Never 1: what is shown is not what would be previewed.
    private static void K2DraftWhatIsShownIsWhatTheHostHolds()
    {
        var host = new K2DraftHost(); Sequence(host.View.Phases.Select(phase => $"{phase.Name} {phase.Counts} [{phase.Holds}]"), new[] { "Prepare empty []", "Core empty []", "Cleanup empty []" });
        host.Writes("Core", K2DraftHost.Turns(3, -7), K2DraftHost.Kept("macro/cycle"));
        // The host has another draft now: until it is read, the one that stands says that it is the earlier one.
        Equal(host.View.Note, SolveDraft.EarlierState, "the draft of before"); host.Settle(); Equal(host.View.Note, null);
        Equal((host.Phase("Core").Counts, host.Phase("Core").Holds), ("6 turns", "+3, -7 · cycle"));
        // A reading that failed leaves nothing of the draft that stood.
        host.Fails = "the session does not answer"; host.Writes("Core", K2DraftHost.Turns(1)); host.Settle();
        Equal((host.View.Note, host.Phase("Core").Counts, host.Phase("Core").Holds, host.Phase("Core").Filled), ("the session does not answer", "", "", false));
        host.Fails = null; host.Writes("Core", K2DraftHost.Turns(1)); host.Settle(); Equal(host.Phase("Core").Holds, "+1");
        // Another solve: nothing of the one before, not even as an earlier state.
        host.Opening = "o2"; host.Phases["Core"].Clear(); host.Line.Take(host.Receipt()); Equal((host.View.Note, host.Phase("Core").Counts), (SolveDraft.NotRead, "")); host.Settle(); Equal(host.Phase("Core").Counts, "empty");
        // A draft that changes under its reading is not taken for the one of now.
        host.Writes("Core", K2DraftHost.Turns(5)); host.Meanwhile = () => host.Writes("Core", K2DraftHost.Turns(6)); host.Line.Step(true, false); Check(host.View.Note != null, "an older draft looks like the one of now"); host.Settle(); Equal((host.View.Note, host.Phase("Core").Holds), (null, "+6"));
        // A live solve's line has no draft of the sample.
        Check(((IDraftSource)host.Line).Sample == null, "the sample's draft in a live solve");
    }

    private static void K2DraftACutWordSaysThatItIsCut()
    {
        var host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(Enumerable.Range(1, SolveDraft.LettersShown).ToArray())); host.Settle();
        Check(!host.Phase("Core").Holds.Contains('…'), "a whole word looks cut");
        host.Writes("Core", K2DraftHost.Turns(Enumerable.Range(1, SolveDraft.LettersShown + 5).ToArray())); host.Settle();
        Check(host.Phase("Core").Holds.EndsWith("+12 … and 5 more", StringComparison.Ordinal) && host.Phase("Core").Counts == "17 turns", "a cut word: " + host.Phase("Core").Holds);
        host.Writes("Core", Enumerable.Range(0, SolveDraft.PartsShown + 1).Select(_ => K2DraftHost.Kept("macro/swap")).ToArray()); host.Settle();
        Check(host.Phase("Core").Holds.EndsWith("swap … and 1 more part", StringComparison.Ordinal), "a cut list: " + host.Phase("Core").Holds);
        host.Writes("Core", Enumerable.Range(0, SolveDraft.PartsShown + 3).Select(_ => K2DraftHost.Kept("macro/swap")).ToArray()); host.Settle();
        Check(host.Phase("Core").Holds.EndsWith("swap … and 3 more parts", StringComparison.Ordinal), "a cut list: " + host.Phase("Core").Holds);
        host.Writes("Core", K2DraftHost.Turns(Enumerable.Repeat(-7, 12286).ToArray())); host.Settle(); Equal((host.Phase("Core").Counts, host.Phase("Core").Holds), ("12286 turns", SolveDraft.TooLong));
    }

    private static void K2DraftAnInvertedPartSaysSo()
    {
        var host = new K2DraftHost(); host.Writes("Cleanup", K2DraftHost.Kept("macro/cycle", true), K2DraftHost.Kept("macro/cycle")); host.Settle();
        Equal(host.Phase("Cleanup").Holds, "cycle inverted · cycle");
        // The host's recorded answer has a part of each kind (tests.rs writes it).
        JsonNode[] parts = K2DraftRecorded("phases inverted")["phases"]!.AsArray().SelectMany(phase => phase!["parts"]!.AsArray()).ToArray()!;
        Check(parts.Any(part => (bool?)part["inverse"] == true) && parts.Any(part => part["record"] != null && part["inverse"] == null), "the recorded answer has no inverted part");
    }

    // Never 2: a key in the field turns the puzzle, runs a shortcut or is added to a phase.
    private static void K2DraftAKeyInTheFieldIsAKeyOfTheField()
    {
        // The routes give every key to a field that has the focus (InputRoutes), and the word stands in a field of that kind.
        Equal(InputRoutes.Place(false, false, false, true, false, true, true), InputPlace.Field);
        string line = Read("app/Chrome/Ui/DraftLine.cs"), adapter = Repo(K2P4Shell + "ShellAdapters.Draft.cs");
        Check(line.Contains("var field = new PlainField {", StringComparison.Ordinal), "the field is no text field");
        // Enter is the field's too, an echo writes nothing, and the focus stays: no key after it goes to the puzzle.
        Check(line.Contains("NameFieldKeys.SubmitLater(field, e, _ => Send(e is InputEventKey { ShiftPressed: true } ? SolveDraft.PreviewRow : SolveDraft.EditRow, SolveDraft.Enters + name))", StringComparison.Ordinal) && !line.Contains("ReleaseFocus", StringComparison.Ordinal), "Enter leaves the field");
        // Only a press that opens a field goes on in it, and it takes the keyboard in one place (K2TidyAnOpenedFieldTakesTheKeys).
        Equal(Regex.Matches(line, "GrabFocus").Count, 1); Check(adapter.Contains("if (_model?.Takes(command, argument) is { } phase && _line is { } line", StringComparison.Ordinal), "another press takes the keys away from the turns");
        // Typing sends nothing at all.
        var host = new K2DraftHost(); foreach (string text in new[] { "w", "word[", "word[+1", "word[+1]" }) { host.Types("Core", text); host.Settle(2); }
        Sequence(host.Sent, Array.Empty<string>()); Equal(host.Phases["Core"].Count, 0);
    }

    // Never 3: Enter writes twice, into another phase than the one opened, or after the solve was switched.
    private static void K2DraftEnterWritesOnceIntoItsPhaseAndSolve()
    {
        var host = new K2DraftHost(); host.Line.Press(SolveDraft.PhaseRow, "open:Core"); host.Sent.Clear();
        host.Types("Core", "+1, -12"); host.Enters("Core"); host.Enters("Core");
        Sequence(host.Sent, new[] { """operation.phase.edit {"phase":"Core","word":{"text":"word[\u002B1, -12]"}}""" }, string.Join(" | ", host.Sent)); Equal(host.Phase("Core").Refusal, SolveDraft.Same);
        // The layer's reading of it stands there, in the field too.
        host.Settle(); Equal((host.Phase("Core").Holds, host.Line.Field("Core").Text), ("+1, -12", "word[+1, -12]"));
        // A key makes another phase the active one while a word is typed: Enter writes where the field stands.
        host.Types("Core", "word[5]"); host.At = 3; host.Line.Take(host.Receipt(SolveDraft.PhaseRow, CommandOutcome.NoEffect)); Equal(host.View.Active, "Cleanup");
        host.Sent.Clear(); host.Enters("Core"); host.Settle(); Equal((host.Phase("Core").Holds, host.Phase("Cleanup").Counts, host.Sent.Count), ("+5", "empty", 1));
        // Another solve opens under the key: nothing is written, there or here.
        host.Types("Core", "word[7]"); host.Sent.Clear(); host.OnPrepare = () => { host.Opening = "o2"; host.Phases["Core"].Clear(); host.Line.Take(host.Receipt()); };
        host.Enters("Core"); Sequence(host.Sent, Array.Empty<string>()); Check(host.Said[^1].EndsWith(SessionRows.OtherSession, StringComparison.Ordinal), "no word of the other solve: " + host.Said[^1]);
        host.Settle(); host.Enters("Core"); Sequence(host.Sent, Array.Empty<string>(), "a word of the solve before"); Equal(host.Line.Field("Core").Text, "");
        host.Types("Core", "word[7]"); host.Line.Close(); host.Line.Take(host.Receipt()); host.Enters("Core"); Sequence(host.Sent, Array.Empty<string>(), "a word of the closed solve");
    }

    // Never 4: a typed word is lost by a failed check, a click elsewhere or a late answer.
    private static void K2DraftATypedWordStaysUntilTheHostTookIt()
    {
        var host = new K2DraftHost(); host.Line.Press(SolveDraft.PhaseRow, "open:Core"); host.Types("Core", "word[1, x]"); string Text() => host.Line.Field("Core").Text;
        host.Enters("Core"); Equal((Text(), host.Phase("Core").Refusal), ("word[1, x]", "the word does not read: word[...] with whole numbers between commas"));
        // A late answer, a turn, a change of the draft by another hand, another phase, and the field closed and opened again.
        host.Settle(); host.Turn(); host.Writes("Core", K2DraftHost.Turns(8)); Equal(Text(), "word[1, x]"); host.Settle(); Equal((Text(), host.Phase("Core").Holds, host.Phase("Core").Typed), ("word[1, x]", "+8", true));
        host.Line.Press(SolveDraft.PhaseRow, "open:Prepare"); Equal((host.Phase("Core").Open, host.Phase("Prepare").Open, Text()), (false, true, "word[1, x]")); host.Line.Press(SolveDraft.PhaseRow, "open:Core"); Equal((host.Phase("Core").Open, Text()), (true, "word[1, x]"));
        // The reason goes with the next change of the word, not before.
        Check(host.Phase("Core").Refusal != null, "the reason went by itself"); host.Types("Core", "word[1, 2]"); Equal(host.Phase("Core").Refusal, null);
        // The session does not answer, or a key on its way fails: the word stays.
        host.Busy = "a key has no answer yet"; host.Enters("Core"); Equal((Text(), host.Phase("Core").Refusal), ("word[1, 2]", "a key has no answer yet")); host.Busy = null;
        host.Line.Take(host.Receipt() with { Moment = null }); Equal(Text(), "word[1, 2]", "a receipt that does not read"); host.Line.Take(host.Receipt()); host.Settle(); Equal(Text(), "word[1, 2]");
        // A word that changed while the host took the one before is not thrown away with it.
        host.OnSend = () => host.Types("Core", "word[1, 2, 3]"); host.Enters("Core"); host.Settle(); Equal((Text(), host.Phase("Core").Holds), ("word[1, 2, 3]", "+1, +2"));
        host.Line.Press(SolveDraft.EditRow, "drop:Core"); Equal((Text(), host.Phase("Core").Typed), ("word[+1, +2]", false));
        // A phase with a macro has an empty field: its letters alone would lose the macro.
        host.Writes("Core", K2DraftHost.Kept("macro/cycle")); host.Settle(); Equal(Text(), "");
    }

    private static void K2DraftOnlyWordBracketsAreAdded()
    {
        foreach ((string text, string? word) in new (string, string?)[] { ("1,-2", "word[1,-2]"), (" +1, -12 ", "word[+1, -12]"), ("word[3]", "word[3]"), ("1 2", "word[1 2]"), ("cycle", "cycle"), ("1; 2", "1; 2"), ("[1]", "[1]"), ("+", "+"), ("", null), ("  ", null) }) Equal(SolveDraft.Word(text), word, text);
        var host = new K2DraftHost(); host.Types("Core", " "); host.Enters("Core"); Equal((host.Sent.Count, host.Phase("Core").Refusal), (0, SolveDraft.NoWord));
        // Two numbers without a comma are the host's to refuse.
        host.Types("Core", "1 2"); host.Enters("Core"); Check(host.Phase("Core").Refusal != null && host.Line.Field("Core").Text == "1 2", "a guess");
    }

    // Never 5: the switch shows one route and the keys take the other.
    private static void K2DraftTheSwitchIsTheRouteOfTheNextKey()
    {
        var host = new K2DraftHost(); Equal((host.View.Drafts, host.View.Active), (false, "Prepare"));
        host.Line.Press(SolveDraft.RouteRow, null); Equal((host.View.Drafts, host.Sent[^1]), (true, """input.destination.set {"destination":"draft"}"""));
        // The host goes back to live by itself (a committed scramble, another solve): with a receipt or without one.
        host.ToDraft = false; host.State++; host.Line.Take(host.Receipt()); Equal(host.View.Drafts, false, "after a receipt");
        host.ToDraft = true; host.At = 3; host.Line.Step(true, true); Equal((host.View.Drafts, host.View.Active), (true, "Cleanup"), "while a key is on its way");
        host.Opening = "o2"; host.ToDraft = false; host.At = 1; host.Line.Take(host.Receipt()); Equal((host.View.Drafts, host.View.Active), (false, "Prepare"), "another solve");
        // A press that the host refuses, or that never went, changes nothing.
        host.Refuses = "not now"; host.Line.Press(SolveDraft.RouteRow, "draft"); Equal(host.View.Drafts, false, "a refused switch"); host.Busy = "a key has no answer yet"; host.Line.Press(SolveDraft.RouteRow, "draft"); Equal(host.View.Drafts, false); host.Busy = null;
        // The press is for what stood on the switch, also where a key on its way turns the route.
        host.OnPrepare = () => host.ToDraft = true; host.Line.Press(SolveDraft.RouteRow, null); Equal((host.View.Drafts, host.Sent[^1]), (true, """input.destination.set {"destination":"draft"}"""));
        // The number is the one that a key press carries itself, from the same call of the host.
        string adapter = Repo(K2P4Shell + "ShellAdapters.Draft.cs"); Check(adapter.Contains("library.KeyFacts(seat.Host, out var facts) == HostLibrary.Ok ? (int)facts.Route : 0", StringComparison.Ordinal) && !Read("app/Chrome/Model/SolveDraft.cs").Contains("input.route", StringComparison.Ordinal), "the switch reads another route than the keys");
        Equal((int)K2DraftConst("RoutePrepare"), 1); Equal((int)K2DraftConst("RouteDraft"), 4);
    }

    private static uint K2DraftConst(string name) => uint.Parse(Regex.Match(Repo(K2P4Shell + "HostLibrary.cs"), name + @" = (\d+)").Groups[1].Value, CultureInfo.InvariantCulture);

    private static void K2DraftARefusedTurnOffersTheDraftAndOnlyThat()
    {
        var host = new K2DraftHost(); void Refused(string code) => host.Line.Take(host.Receipt(SolveDraft.TurnRow, CommandOutcome.Refused, "the turn would move the locked orbit 3", code));
        Refused("KN2:input.other"); Equal(host.View.Offer, null, "another refusal"); Refused(SolveDraft.LockRefusal);
        Check(host.View.Offer is { Words: "the turn would move the locked orbit 3", Row: SolveDraft.RouteRow, Argument: "draft", No: null }, "no offer: " + host.View.Offer);
        host.Line.Press(host.View.Offer!.Row, host.View.Offer.Argument); Sequence(host.Sent, new[] { """input.destination.set {"destination":"draft"}""" }, "more than the switch"); Equal((host.View.Offer, host.Phases.Values.Sum(parts => parts.Count)), (null, 0));
        // It goes with the next turn that lands, and with the solve.
        Refused(SolveDraft.LockRefusal); host.Turn(); Equal(host.View.Offer, null); Refused(SolveDraft.LockRefusal); host.Opening = "o2"; host.Line.Take(host.Receipt()); Equal(host.View.Offer, null);
    }

    // Never 6: "passed" for a preview of another draft, another policy or other locks.
    private static void K2DraftPassedIsOfThisDraftPolicyAndLocks()
    {
        K2DraftHost Passed() { var one = new K2DraftHost(); one.Writes("Core", K2DraftHost.Turns(1, -2, 3, 4)); one.Settle(); Equal(one.Chip, "Net · unchecked"); one.Previews(); one.Settle(); Equal(one.Chip, "Net · passed"); return one; }
        void Gone(string what, Action<K2DraftHost> change) { K2DraftHost of = Passed(); change(of); Check(!of.Chip.Contains("passed", StringComparison.Ordinal), what + ", at once: " + of.Chip); of.Settle(); Check(!of.Chip.Contains("passed", StringComparison.Ordinal), what + ": " + of.Chip); }
        Gone("another draft", of => { of.Changes(answer => answer["stale"] = true); of.Writes("Core", K2DraftHost.Turns(5)); });
        Gone("another policy", of => { of.PolicyName = "strict"; of.Protection++; of.Workspace++; of.Line.Take(of.Receipt()); });
        Gone("other locks", of => { of.Protection++; of.Workspace++; of.Line.Take(of.Receipt()); });
        Gone("a turn", of => of.Turn());
        Gone("another solve", of => { of.Opening = "o2"; of.Line.Take(of.Receipt()); });
        // One that the solver previewed elsewhere, one that went, and one that took its place.
        Gone("a preview of another word", of => of.Previews(id: 22, args: """{"draft":{"recipe":[]}}"""));
        void Later(string what, Action<K2DraftHost> change) { K2DraftHost of = Passed(); change(of); of.Settle(); Equal(of.Chip, "Net · unchecked", what); }
        Later("a dropped preview", of => of.Preview = null); Later("a preview of the window's own", of => of.Preview = 40);
        // The answer itself is of another number, policy or state.
        foreach ((string what, Action<JsonNode> change) in new (string, Action<JsonNode>)[] { ("number", a => a["value"]!["id"] = 5), ("policy", a => a["effect"]!["policy"] = "strict"), ("locks", a => a["value"]!["deps"]!["protection"] = 7), ("state", a => a["value"]!["deps"]!["state"] = 7), ("puzzle", a => a["value"]!["deps"]!["mode"] = "jumble_on"), ("nothing", a => a.AsObject().Remove("effect")) })
        {
            var of = new K2DraftHost(); of.Previews(); of.Changes(change); of.Settle(); Equal(of.Chip, "Net · unchecked", "an answer of another " + what);
        }
        // The host's own refusal is "failed", by each of its signs; a chip never says that something is safe.
        var held = new K2DraftHost(); held.Previews("against the protection"); held.Settle(); Equal(held.Chip, "Net · failed");
        var strict = new K2DraftHost { PolicyName = "strict" }; strict.Workspace++; strict.Protection++; strict.Line.Take(strict.Receipt()); strict.Previews(); strict.Changes(a => a["effect"]!["first_refused_prefix"] = 2); strict.Settle(); Equal(strict.Chip, "Strict · failed");
        Equal(strict.View.Check!.Value.Net, CheckResult.Unchecked, "the other policy was not checked");
        // The draft is previewed with the record that the receipt is compared with, here and after a change of a copy's blocks.
        Equal(SolveDraft.DraftRecord, """{"draft":{"record":"solving/draft"}}"""); foreach (string path in new[] { "SolveDraft", "MacroBlocks" }) Check(Regex.IsMatch(Read($"app/Chrome/Model/{path}.cs"), @"\((PreviewRow|PreviewWords\.BuildRow), (SolveDraft\.)?DraftRecord\)"), path + ": the preview of the draft has other arguments");
    }

    private static void K2DraftAPolicyIsAskedForOnce()
    {
        var host = new K2DraftHost(); host.Line.Press(SolveDraft.PolicyRow, null); Sequence(host.Sent, Array.Empty<string>(), "a change without a question"); Check(host.View.Offer is { Yes: "Strict", No: "Stay" }, "no question");
        // The same press again is no answer.
        host.Line.Press(SolveDraft.PolicyRow, null); Sequence(host.Sent, Array.Empty<string>()); host.Line.Press(SolveDraft.PolicyRow, host.View.Offer!.NoArgument); Equal((host.View.Offer, host.Sent.Count), (null, 0));
        host.Line.Press(SolveDraft.PolicyRow, "yes:strict"); Equal((host.Sent.Count, host.Said[^1]), (0, SolveDraft.PolicyRow + ": " + SolveDraft.Moved), "an answer to no question");
        // A question goes with its state.
        host.Line.Press(SolveDraft.PolicyRow, "strict"); host.Turn(); Equal(host.View.Offer, null); host.Line.Press(SolveDraft.PolicyRow, "strict"); host.Line.Press(host.View.Offer!.Row, host.View.Offer.Argument);
        Sequence(host.Sent, new[] { """protection.policy.set {"policy":"strict","confirm":true} confirmed""" }); host.Settle(); Equal((host.Chip, host.View.Offer), ("Strict · unchecked", null));
        host.Line.Press(SolveDraft.PolicyRow, "strict"); Equal((host.Sent.Count, host.View.Offer), (1, null), "the policy in force");
    }

    // Never 7: the window fills a phase by itself, proposes a macro or commits.
    private static void K2DraftTheWindowSendsNothingByItself()
    {
        var host = new K2DraftHost(); host.Writes("Prepare", K2DraftHost.Turns(1)); host.Settle(); host.Previews(); host.Settle(); host.Turn(); host.Types("Core", "word[1]"); host.Settle();
        host.Line.Take(host.Receipt(SolveDraft.TurnRow, CommandOutcome.Refused, "no", SolveDraft.LockRefusal)); host.Settle(); Sequence(host.Sent, Array.Empty<string>());
        Equal((host.Phase("Core").Counts, host.Phase("Cleanup").Counts), ("empty", "empty"));
        // Every press, each once, and what each of them sends: one row of the draft and no commit, and no preview but by its own press.
        foreach (string press in new[] { "input.destination.set draft", "operation.phase.select open:Core", "operation.phase.edit typed:Core", "operation.cleanup.from_prepare", "operation.phase.edit clear:Core", "macro.save draft:Prepare", "protection.policy.set strict", "protection.policy.set yes:strict", "operation.preview" })
        { int before = host.Sent.Count; string[] of = press.Split(' '); host.Line.Press(of[0], of.Length > 1 ? of[1] : null); Check(host.Sent.Count - before <= 1, press + " sent more than one row"); }
        Sequence(host.Sent.Select(sent => sent.Split(' ')[0]).Distinct(), new[] { SolveDraft.RouteRow, SolveDraft.PhaseRow, SolveDraft.EditRow, SolveDraft.CleanupRow, SolveDraft.PolicyRow, SolveDraft.PreviewRow });
        string model = Read("app/Chrome/Model/SolveDraft.cs"); foreach (string row in new[] { "operation.execute", "macro.add", "macro.select", "session.undo" }) Check(!model.Contains(row, StringComparison.Ordinal), "the draft knows " + row);
    }

    // Never 8: with Jumble on the line pretends to work.
    private static void K2DraftWithJumbleOnItIsOffAndSaysWhy()
    {
        var host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(1)); host.Previews(); host.Settle(); host.Types("Core", "word[2]"); host.Mode = "jumble_on"; host.State++; host.Line.Take(host.Receipt()); int reads = host.Reads; host.Settle();
        Equal((host.View.Off, host.Chip, host.View.Undo, host.View.Offer, host.Reads, host.View.NoPreview), (SolveDraft.JumbleOff, "Net · unchecked", null, null, reads + 1, SolveDraft.JumbleOff)); Check(host.View.Phases.All(phase => phase is { Counts: "", Holds: "", Open: false, Filled: false }), "a phase still shows its turns");
        foreach ((string row, string? argument) in new (string, string?)[] { (SolveDraft.RouteRow, "draft"), (SolveDraft.PhaseRow, "open:Core"), (SolveDraft.EditRow, "typed:Core"), (SolveDraft.CleanupRow, null), (SolveDraft.CheckRow, null), (SolveDraft.SaveRow, "draft:Core"), (SolveDraft.PreviewRow, null), (SolveDraft.PreviewRow, "typed:Core") })
        { Equal(host.Line.Why(row, argument), SolveDraft.JumbleOff, row); host.Line.Press(row, argument); Check(host.Said[^1].EndsWith(SolveDraft.JumbleOff, StringComparison.Ordinal), row + " says nothing"); }
        Sequence(host.Sent, Array.Empty<string>()); host.Mode = "jumble_off"; host.State++; host.Line.Take(host.Receipt()); host.Settle(); Equal((host.View.Off, host.Phase("Core").Holds, host.Line.Field("Core").Text), (null, "+1", "word[2]"), "after Jumble");
    }

    // The layer opens the policy with Jumble on too, so the line names it there, asks for the change and sends it.
    private static void K2DraftWithJumbleOnThePolicyWorks()
    {
        var host = new K2DraftHost(); host.Mode = "jumble_on"; host.State++; host.Line.Take(host.Receipt()); int reads = host.Reads; host.Settle(40); Equal((host.Chip, host.Reads), ("Net · unchecked", reads + 1), "the policy is not named, or it is read in each frame");
        Equal((host.Line.Why(SolveDraft.PolicyRow, null), host.Line.Why(SolveDraft.PolicyRow, "loud")), (null, SolveDraft.NoPolicy)); host.Line.Press(SolveDraft.PolicyRow, null); Check(host.View.Offer is { Yes: "Strict", No: "Stay" } && host.Sent.Count == 0, "no question");
        host.Line.Press(host.View.Offer!.Row, host.View.Offer.Argument); Sequence(host.Sent, new[] { """protection.policy.set {"policy":"strict","confirm":true} confirmed""" }); host.Settle(); Equal((host.Chip, host.View.Offer, host.View.Off), ("Strict · unchecked", null, SolveDraft.JumbleOff));
        // A press before the reading reads it itself, and a question goes with its state.
        host = new K2DraftHost(); host.Mode = "jumble_on"; host.State++; host.Line.Take(host.Receipt()); host.Line.Press(SolveDraft.PolicyRow, "strict"); Check(host.View.Offer != null, "no question"); host.Mode = "jumble_off"; host.State++; host.Line.Take(host.Receipt()); Equal(host.View.Offer, null);
    }

    private static K2DraftHost K2Checked(params int[] moves)
    {
        var host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(1, -2, 3, 4)); host.Settle(); Equal(host.Mark, "Draft · unchecked");
        host.Line.Press(SolveDraft.CheckRow, null); Equal(host.Mark, "Draft · checking"); host.Ends(moves: moves); host.Settle();
        return host;
    }

    // K2 gap package 15, never 1 and 5: a check opens a preview, or the window asks for one by itself.
    private static void K2CheckAPressSendsACheckAndNothingElse()
    {
        var host = new K2DraftHost(); Equal(host.Mark, null, "there is no draft"); host.Line.Press(SolveDraft.CheckRow, null); Equal((host.Sent.Count, host.Said[^1]), (0, SolveDraft.CheckRow + ": " + SolveMacros.NoDraft));
        host.Writes("Core", K2DraftHost.Turns(1, 2)); host.Settle(); Equal(host.Sent.Count, 0, "the window asked for a check by itself");
        host.Line.Press(SolveDraft.CheckRow, null);
        Equal(host.Sent.Single(), SolveDraft.CheckRow + " {\"draft\":{\"record\":\"solving/draft\"},\"snapshot\":" + host.Moment.Revision() + ",\"fields\":[\"first_refused_prefix\"],\"max_chunk\":250}");
        Equal(SolveMoment.Of(host.Opening, host.Moment.Revision()), host.Moment, "the snapshot is another moment"); Equal((host.Previewed.Count, host.Chip), (0, "Net · unchecked"));
        // One at a time: the second press says why.
        host.Line.Press(SolveDraft.CheckRow, null); Equal((host.Sent.Count, host.Said[^1]), (1, SolveDraft.CheckRow + ": " + SolveDraft.Checking));
        // The host holds no preview of it, and none that the check could commit.
        host.Ends(); host.Settle(); Equal((host.Mark, host.Preview, host.Sent.Count), ("Draft · checked: clear", null, 1));
        // A preview that is worked out holds no check back, and a typed word does, since it would be in none.
        host.Works = true; host.Settle(); Equal(host.Line.Why(SolveDraft.CheckRow, null), null); host.Works = false; host.Settle(); host.Types("Core", "word[9]");
        Equal(host.Line.Why(SolveDraft.CheckRow, null), "Core: " + SolveDraft.NotEntered);
    }

    // Never 2: the mark says "clear" where the host said something else, or nothing.
    private static void K2CheckTheMarkSaysWhatTheHostSaid()
    {
        var clear = K2Checked(); Equal((clear.Mark, clear.Chip, clear.Line.Mark!.Value.Colour), ("Draft · checked: clear", "Net · passed", "chip.check_mode.net"));
        var moves = K2Checked(7); Equal((moves.Mark, moves.Chip, moves.Line.Mark!.Value.Colour), ("Draft · checked: moves O07", "Net · failed", "state.invalid"));
        Equal(K2Checked(7, 20, 33).Mark, "Draft · checked: moves O07, O20, O33"); Equal(K2Checked(1, 2, 3, 4, 5).Mark, "Draft · checked: moves O01, O02, O03 and 2 more");
        var strict = new K2DraftHost { PolicyName = "strict" }; strict.Protection++; strict.Writes("Core", K2DraftHost.Turns(1, 2, -1, -2)); strict.Settle(); strict.Line.Press(SolveDraft.CheckRow, null); strict.Ends(moves: 7); strict.Settle();
        Equal((strict.Mark, strict.Chip), ("Draft · checked: moves O07", "Strict · failed")); Check(strict.Line.Mark!.Value.Tip.Contains("Turn 3 is the first", StringComparison.Ordinal), strict.Line.Mark!.Value.Tip);
        foreach ((string what, Action<JsonObject> change) in new (string, Action<JsonObject>)[] { ("two verdicts", a => a["value"]!["verdict"] = "moves"), ("no policy", a => a["value"]!["mode"] = "none"), ("no value", a => a["value"] = null), ("an old state", a => a["stale"] = true) })
        {
            var of = K2Checked(); of.Line.Press(SolveDraft.CheckRow, null); of.Ends(); change(of.CheckAnswer!); of.Settle(); Equal((of.Mark, of.Chip), ("Draft · unchecked", "Net · unchecked"), "an answer with " + what);
        }
        foreach (CommandOutcome outcome in new[] { CommandOutcome.Cancelled, CommandOutcome.Refused, CommandOutcome.Unknown })
        {
            var of = K2Checked(); of.Line.Press(SolveDraft.CheckRow, null); of.Ends(outcome); of.Settle(); Equal(of.Mark, "Draft · unchecked", "a check that ended as " + outcome);
        }
        // The end of an older check is not the one of the check that runs.
        var two = K2Checked(); two.Line.Press(SolveDraft.CheckRow, null); two.Ends(CommandOutcome.Cancelled, two.Job - 1); two.Settle(); Equal(two.Mark, "Draft · checking");
    }

    // Never 3: the mark outlives a change of anything that it depends on. The host says for each whether the answer is still of now.
    private static void K2CheckTheMarkOutlivesNoChange()
    {
        void Gone(string what, Action<K2DraftHost> change)
        {
            K2DraftHost of = K2Checked(); change(of); Equal(of.Mark, "Draft · unchecked", what + ", at once"); of.CheckAnswer!["stale"] = true; of.Settle(); Equal((of.Mark, of.Chip.Split(' ')[^1]), ("Draft · unchecked", "unchecked"), what);
            // Taken back, and even if the host called the old answer fresh again: it is forgotten.
            of.CheckAnswer["stale"] = false; of.Workspace++; of.Line.Take(of.Receipt()); of.Settle(); Equal(of.Mark, "Draft · unchecked", what + ", there and back");
        }
        void Told(K2DraftHost of) { of.Workspace++; of.Line.Take(of.Receipt()); }
        Gone("another draft", of => of.Writes("Core", K2DraftHost.Turns(5))); Gone("a turn", of => of.Turn()); Gone("the locks", of => { of.Protection++; Told(of); }); Gone("the policy", of => { (of.PolicyName, of.Protection) = ("strict", 1); Told(of); });
        // Another solve has none, nor has the same one that is opened again.
        var other = K2Checked(); other.Opening = "o2"; other.Line.Take(other.Receipt()); other.Settle(); Equal(other.Mark, "Draft · unchecked", "another opening");
        var closed = K2Checked(); closed.Line.Close(); Equal(closed.Mark, null); var jumble = K2Checked(); jumble.Mode = "jumble_on"; jumble.State++; jumble.Line.Take(jumble.Receipt()); jumble.Settle(); Equal(jumble.Mark, null, "with Jumble on");
        // What is typed and not entered is no part of what was checked.
        var typed = K2Checked(); typed.Types("Core", "word[9]"); Equal((typed.Mark, typed.Chip), ("Draft · unchecked", "Net · unchecked")); typed.Line.Press(SolveDraft.EditRow, "drop:Core"); Equal(typed.Mark, "Draft · checked: clear");
        // A write beside the draft takes the mark for the moment, and the host gives the answer again. The line need not be in sight.
        var beside = K2Checked(); Told(beside); Equal(beside.Mark, "Draft · unchecked"); beside.Line.Step(false, false); Equal(beside.Mark, "Draft · checked: clear");
    }

    // Never 9: a word of 12,286 letters stops the frames. The measured times are in the package's report.
    private static void K2DraftALongWordNeverStandsInTheFieldWhole()
    {
        var host = new K2DraftHost(); string text = string.Join(",", Enumerable.Range(0, 12286).Select(i => (i % 2 == 0 ? "" : "-") + (1 + i % 1200))); int drawn = 0; host.Line.Changed += () => drawn++;
        host.Types("Core", text); (string shown, bool whole) = host.Line.Field("Core"); Check(!whole && shown.Length < 100 && shown.Contains($"… {text.Length} characters in all", StringComparison.Ordinal) && text.StartsWith(shown[..SolveDraft.FieldHead], StringComparison.Ordinal), "the long word: " + shown);
        // The short form that the field shows is not taken for the word.
        host.Types("Core", shown); host.Enters("Core"); Check(host.Sent[^1].Length > text.Length && host.Sent[^1].Contains("word[1,-2,", StringComparison.Ordinal), "a cut word went to the host"); host.Settle();
        Equal((host.Phase("Core").Counts, host.Phase("Core").Holds, host.Line.Field("Core").Text, host.Phase("Core").Typed), ("12286 turns", SolveDraft.TooLong, "", false)); Check(host.Phase("Core").Holds.Length < 200, "the line draws the whole word");
        // A wrong one stays too, with its reason, and can be thrown away.
        host.Types("Core", text + ",x"); host.Enters("Core"); Check(host.Phase("Core") is { Typed: true, Refusal: not null }, "a wrong long word went"); host.Line.Press(SolveDraft.EditRow, "drop:Core"); Equal((host.Line.Field("Core").Text, host.Phase("Core").Typed), ("", false));
        // The longest word that the host lists is shown by its first letters.
        host.Writes("Core", K2DraftHost.Turns(Enumerable.Repeat(-1200, 3000).ToArray())); host.Settle(); Check(host.Phase("Core").Holds.EndsWith("and 2988 more", StringComparison.Ordinal) && host.Line.Field("Core") == ("", true), "a listed long word");
    }

    // Package 4's and package 3's refusals: the host's words, at the phase, with its clear button beside them.
    private static void K2DraftARefusalStandsAtItsPhase()
    {
        const string scramble = "Prepare holds a scramble, which stays apart from other turns; clear Prepare first";
        var host = new K2DraftHost(); host.Writes("Prepare", K2DraftHost.Turns(1, 2)); host.Settle(); host.ToDraft = true; host.Line.Step(true, false);
        host.Line.Take(host.Receipt(SolveDraft.AppendRow, CommandOutcome.Refused, scramble)); Equal((host.Phase("Prepare").Refusal, host.Phase("Prepare").Filled, host.Phase("Core").Refusal), (scramble, true, null));
        // It stands where the scramble is, also while another phase is the active one.
        host.Line.Press(SolveDraft.EditRow, "drop:Prepare"); host.At = 3; host.Line.Take(host.Receipt(SolveDraft.AppendRow, CommandOutcome.Refused, scramble)); Equal((host.Phase("Prepare").Refusal, host.Phase("Cleanup").Refusal), (scramble, null));
        host.Line.Press(SolveDraft.EditRow, "clear:Prepare"); host.Settle(); Equal((host.Sent[^1], host.Phase("Prepare").Refusal, host.Phase("Prepare").Counts), ("""operation.phase.edit {"phase":"Prepare","word":{"recipe":[]}}""", null, "empty"));
        host.Line.Press(SolveDraft.CleanupRow, null); Equal((host.Sent[^1], host.Phase("Cleanup").Refusal), (SolveDraft.CleanupRow + " " + SolveDraft.DraftRecord, "Prepare is empty, so there is nothing that Cleanup could undo"));
        host.Writes("Prepare", K2DraftHost.Turns(-9)); host.Line.Press(SolveDraft.CleanupRow, null); host.Settle(); Equal((host.Phase("Cleanup").Refusal, host.Phase("Cleanup").Holds), (null, "+9"));
        // A reason is of the draft that it was said for.
        host.Refuses = "not now"; host.Line.Press(SolveDraft.CleanupRow, null); Equal(host.Phase("Cleanup").Refusal, "not now"); host.Writes("Prepare", K2DraftHost.Turns(3)); Equal(host.Phase("Cleanup").Refusal, null);
        // The library's own row for emptying a phase stays the library's.
        Check(!SolveDraft.Handles(SolveDraft.EditRow, "empty:Core") && !SolveDraft.Handles(SolveDraft.SaveRow, "phase:Core") && SolveDraft.Handles(SolveDraft.EditRow, "clear:Core") && SolveDraft.Handles(SolveDraft.PhaseRow, "Core"), "the rows of the two");
    }

    // The undo is one history for the puzzle and the draft: what it takes back is named before it does.
    private static void K2DraftTheNextUndoIsNamedBefore()
    {
        // The recorded page's newest entry, 9, stands undone, as after an undo of a commit; the head is 8.
        var host = new K2DraftHost(); JsonNode head = K2DraftRecorded("history first")["entries"]!.AsArray().Single(row => (long)row!["entry"]! == 8)!; Equal((string)head["class"]!, "word");
        string turns = "commit, " + SolveHistory.Counted((long)head["letters"]!, "turn"); Equal(host.View.Undo, "Undo: " + turns); Check(host.Asked.Count(read => read == "history.page") == 2, "the entry over the head is named");
        host.Line.Press(SolveDraft.RouteRow, "draft"); Equal(host.View.Undo, $"Undo: {turns} on the puzzle", "turns go to the draft, and the undo does not");
        // Not known any more after a change, until it is read again.
        host.State++; host.Line.Take(host.Receipt()); Equal(host.View.Undo, "Undo: …"); host.Settle(); Equal(host.View.Undo, $"Undo: {turns} on the puzzle", "read again");
        // More of them stand undone, and the head lies further below: it is looked for page by page, each after an entry that is there.
        host.Head = 6; host.State++; host.Line.Take(host.Receipt()); host.Asked.Clear(); host.Settle(); Check(host.View.Undo is { } step && step.StartsWith("Undo: ", StringComparison.Ordinal) && step != "Undo: …" && !step.Contains(turns, StringComparison.Ordinal), "the step before: " + host.View.Undo); Equal(host.Asked.Count, 2);
        // A layout step between the two pages makes the first one out of date: the search begins anew.
        host.State++; host.Line.Take(host.Receipt()); host.Line.Step(true, false); host.Meanwhile = () => { host.Workspace++; host.Line.Take(host.Receipt()); }; host.Settle(12); Check(host.View.Undo is { } anew && anew != "Undo: …" && anew != "Undo: no such entry", "begun anew: " + host.View.Undo);
        // Nothing is left, an undo that the host refuses, and a page that does not come: the line says so, and never goes.
        host.Page = page => { page["head"]!["entry"] = 0; page["head"]!["undo"] = new JsonObject { ["unavailable"] = "KN5:stale.undo_superseded" }; }; host.State++; host.Line.Take(host.Receipt()); host.Settle(); Equal(host.View.Undo, "Undo: nothing is left");
        host.Page = page => page["head"]!["undo"] = new JsonObject { ["unavailable"] = "KN5:stale.undo_superseded" }; host.State++; host.Line.Take(host.Receipt()); host.Settle(); Equal(host.View.Undo, "Undo: " + SolveAction.Words["KN5:stale.undo_superseded"]);
        host.Page = null; host.Fails = "the session does not answer"; host.State++; host.Line.Take(host.Receipt()); host.Settle(); Equal(host.View.Undo, "Undo: the session does not answer");
    }

    private static void K2DraftOnePhaseIsTheActiveOneEverywhere()
    {
        // The library begins at its own phase and is told the host's, once and quietly; a choice tells it aloud.
        var host = new K2DraftHost(); Sequence(host.Library, new[] { "Prepare quietly" }); host.Line.Press(SolveDraft.PhaseRow, "Core"); Equal((host.Library[^1], host.View.Active, host.Phase("Core").Open), ("Core", "Core", false));
        host.At = 3; host.Line.Take(host.Receipt(SolveDraft.PhaseRow, CommandOutcome.NoEffect)); Equal((host.Library[^1], host.View.Active), ("Cleanup", "Cleanup"), "chosen by a key"); host.Line.Press(SolveDraft.PhaseRow, null); Equal(host.View.Active, "Prepare", "the next one");
        host.Line.Press(SolveDraft.PhaseRow, "open:Core"); Check(host.Phase("Core") is { Open: true, Active: true }, "opened"); host.Line.Press(SolveDraft.PhaseRow, "open:Core"); Check(host.Phase("Core") is { Open: false, Active: true }, "closed");
        host.Refuses = "not now"; host.Line.Press(SolveDraft.PhaseRow, "open:Cleanup"); Check(host.Phase("Cleanup") is { Open: false, Active: false }, "a refused choice opens");
        host.Line.Press(SolveDraft.EditRow, null); Check(host.Phase("Core").Open, "the key of the field");
        host.Library.Clear(); host.Opening = "o2"; host.At = 1; host.Line.Take(host.Receipt()); host.Settle(); Sequence(host.Library, new[] { "Prepare quietly" });
        // The draft answers for the choice before the library does.
        Check(Repo(K2P4Shell + "ShellAdapters.cs").Contains("{ History, Draft, Macros,", StringComparison.Ordinal), "the library takes the choice of a phase");
    }

    private static void K2DraftSavingIsTheLibrarys()
    {
        var host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(1)); host.Settle(); host.Library.Clear(); host.NamingWhy = "the library is read again";
        host.Line.Press(SolveDraft.SaveRow, "draft:Core"); host.Settle(3); Sequence(host.Library, new[] { "open" }); host.NamingWhy = null; host.Settle(3); Sequence(host.Library, new[] { "open", "name Core" }, "asked once"); Sequence(host.Sent, Array.Empty<string>());
        // The wish goes with another press, with the solve, and after a while, which it says.
        void Again() { host.Library.Clear(); host.NamingWhy = "no"; host.Line.Press(SolveDraft.SaveRow, "draft:Core"); }
        Again(); host.Line.Press(SolveDraft.RouteRow, "draft"); host.NamingWhy = null; host.Settle(); Sequence(host.Library, new[] { "open" }, "after another press");
        Again(); host.Settle(SolveDraft.Patience + 2); Equal(host.Said[^1], SolveDraft.SaveRow + ": no"); host.NamingWhy = null; host.Settle(); Sequence(host.Library, new[] { "open" }, "after its time");
        Again(); host.Opening = "o2"; host.Line.Take(host.Receipt()); host.NamingWhy = null; host.Settle(); Check(!host.Library.Any(what => what.StartsWith("name", StringComparison.Ordinal)), "another solve's phase");
        host.Library.Clear(); host.Line.Press(SolveDraft.SaveRow, "draft:Prepare"); Equal((host.Library.Count, host.Phase("Prepare").Refusal), (0, "Prepare is empty"));
    }

    private static void K2DraftItReadsOnceForAState()
    {
        var host = new K2DraftHost(); int reads = host.Reads; host.Settle(50); Equal(host.Reads, reads, "it reads without a change"); host.Line.Step(true, false);
        // A turn leaves the draft and the policy: one page of the history, and the entry under the undone one.
        host.Turn(); Equal(host.View.Note, null, "a turn makes the draft an earlier one"); host.Asked.Clear(); host.Settle(); Sequence(host.Asked, new[] { "history.page", "history.page" });
        // At most one of the three in a frame, and none out of sight or while a key is on its way.
        host.Writes("Core", K2DraftHost.Turns(1)); host.Asked.Clear(); host.Line.Step(false, false); host.Line.Step(true, true); Equal(host.Asked.Count, 0); host.Line.Step(true, false); Sequence(host.Asked, new[] { "draft.phases" });
    }

    // The steps' pane in a layout that the solver changed before it ever had them.
    private static void K2DraftTheStepsComeOnceIntoAChangedLayout()
    {
        var (window, model, _) = K2EditorOpened(); var steps = new SolvingSteps(model); bool furnished = false;
        // As ShellAdapters.Place calls it after each rebuild of the frame; a layout without its furnished pane counts as changed.
        string own = model.Arranged(); bool Changed() => model.Arranged() != own || furnished && !model.IsOpen(SolvingSteps.Pane);
        void Rebuilt(string layout = "solve") { if (steps.Stand(layout, Changed())) furnished = true; window.Tracker.Record(); if (steps.Owed) { steps.Give(layout); window.Tracker.Record(); } }
        model.SetPairArrangement(FrameModel.PairArrangements[1], .7); window.Tracker.Record(); string theirs = model.Arranged(); int before = window.Tracker.Layout.Cursor; Rebuilt();
        Equal((K2EditorTree(model.Centre), model.PairRatio, window.Tracker.Layout.Cursor), ("(pair | steps)", .7, before), "the steps beside what they have, and no step of the layout"); Equal(model.Arranged(), theirs, "the solver's arrangement is told as another");
        Rebuilt(); window.Press(K2C1Undo); Equal((K2EditorTree(model.Centre), model.PairRatio), ("(pair | steps)", .7), "an undo takes the pane that the window gave");
        // Closed by hand it stays closed, also after another layout was chosen; its reset brings it back.
        (window, model, _) = K2EditorOpened(); steps = new SolvingSteps(model); furnished = false; own = model.Arranged(); Rebuilt(); Equal(K2EditorTree(model.Centre), "(pair | steps)", "the layout's own"); model.Close(SolvingSteps.Pane); Rebuilt(); Equal(K2EditorTree(model.Centre), "pair", "closed by hand");
        furnished = false; Rebuilt("script"); Equal(K2EditorTree(model.Centre), "(pair | steps)", "another layout"); model.Itself(() => model.Close(SolvingSteps.Pane)); furnished = false; Rebuilt(); Rebuilt(); Equal(K2EditorTree(model.Centre), "pair", "chosen again");
        furnished = false; Rebuilt(); Equal(K2EditorTree(model.Centre), "(pair | steps)", "after its reset");
    }

    // The pick "The preview stands beside the steps", with room for both.
    private static void K2DraftThePreviewHasItsRoomBesideTheSteps()
    {
        var model = new FrameModel(); var steps = new SolvingSteps(model); model.Changed += steps.Follow; steps.Show(); Equal(model.Centre.Ratio, SolvingSteps.Alone, "the steps alone");
        model.Bring(SolvingSteps.Preview); Equal(K2EditorTree(model.Centre), "(pair | (preview | steps))"); Equal((model.Centre.Ratio, model.Centre.B!.Ratio), (SolvingSteps.Both, SolvingSteps.Part));
        // 1,280 and 1,920 px less the rails and, at 1,920, the two open docks: every pane keeps the least width of a pane, and more for each of the two.
        foreach (int width in new[] { 1280 - 2 * 32, 1920 - 2 * 32 - 2 * 216 }) { double both = width * (1 - SolvingSteps.Both), view = width * SolvingSteps.Both / 2; Check(both * SolvingSteps.Part >= 320 && both * (1 - SolvingSteps.Part) >= 270 && view >= FrameFit.MinViewWidth, $"too narrow at {width}: {both}, {view}"); }
        model.Itself(() => model.Close(SolvingSteps.Preview)); Equal((K2EditorTree(model.Centre), model.Centre.Ratio), ("(pair | steps)", SolvingSteps.Alone), "the width goes back");
        // What the solver set by hand stays: a divider, and where they put the preview.
        model.Resize(model.Centre, .72); model.Bring(SolvingSteps.Preview); model.Itself(() => model.Close(SolvingSteps.Preview)); Equal(model.Centre.Ratio, .72, "their width"); model.Bring(SolvingSteps.Preview); model.Resize(model.Centre, .45); model.Itself(() => model.Close(SolvingSteps.Preview)); Equal(model.Centre.Ratio, .45, "their width with a preview");
        model.Bring(SolvingSteps.Preview); Equal(model.Centre.Ratio, .45, "the views are made larger again"); model.Drop(SolvingSteps.Preview, FrameModel.Pair, DropZone.Bottom); Equal(K2EditorTree(model.Centre), "((pair / preview) | steps)", "a preview that the solver moved");
    }

    private static void K2DraftTheWindowKeepsToTheRules()
    {
        string line = Read("app/Chrome/Ui/DraftLine.cs"), adapter = Repo(K2P4Shell + "ShellAdapters.Draft.cs"), live = line[line.IndexOf("// ----- the draft of a live solve", StringComparison.Ordinal)..line.IndexOf("// ADR-D03.32 (B12)", StringComparison.Ordinal)];
        // A field is made once, and a late answer sets only a text that is another one.
        Equal(Regex.Matches(live, "new PlainField").Count, 1); Check(live.Contains("if (box.Field.Text != text) box.Field.Text = text;", StringComparison.Ordinal) && !live.Contains("QueueFree", StringComparison.Ordinal), "a late answer rebuilds the field");
        // The sample's switch sends the same words as the live one.
        Check(line.Contains("word == \"Draft\" ? \"draft\" : \"live\"", StringComparison.Ordinal) && !line.Contains("\"direct\"", StringComparison.Ordinal), "the sample sends a word that the row does not take"); var sample = new OperationDraft(); Equal((sample.SetRoute("live"), sample.Route), (null, InputRoute.Direct));
        // A watched run has no line, and nothing of the host is called after its end.
        K2P4InOrder(adapter, "the line's place", "if (!D02.ShellJumble.Solving) return null;", "new SolveDraft(this,"); K2P4InOrder(adapter, "the end", "public void Detach()", "_seat = null;", "_model?.Close();");
        // A call that no action of the solver stands behind is sent as one, and the session does not take it.
        Check(adapter.Contains("_asked is null ? null : _asked with { Confirms = confirms }", StringComparison.Ordinal) && Regex.Matches(adapter, @"seat\.Send\(").Count == 1, "the draft answers for the solver");
        // The words on the screen are few and plain.
        var host = new K2DraftHost(); foreach (string words in new[] { SolveDraft.NoWord, SolveDraft.Same, SolveDraft.TooLong, SolveDraft.JumbleOff, SolveDraft.EarlierState }) Check(words.Split(' ').Length <= 8 && !Regex.IsMatch(words, @"KN\d|ADR|K2|revision|letter"), words);
    }

    // Package 7b, never 1: the press previews another draft than the one that the steps show.
    private static void K2DraftThePressPreviewsWhatTheStepsShow()
    {
        static string Shown(K2DraftHost of) => string.Join(" | ", of.View.Phases.Select(phase => phase.Holds.Replace("+", "").Replace(" ", "")));
        var host = new K2DraftHost(); void Press(string? argument = null) { host.Sent.Clear(); host.Previewed.Clear(); host.Line.Press(SolveDraft.PreviewRow, argument); }
        void Stops(string what, string why, string? argument = null) { Press(argument); Equal((host.Previewed.Count, host.Said.LastOrDefault()), (0, SolveDraft.PreviewRow + ": " + why), what); }
        void Previews(string what, string? argument = null) { Press(argument); Equal(host.Previewed.Count, 1, what + ": " + host.Said.LastOrDefault()); host.Settle(); Equal(host.Previewed[0], Shown(host), what); }
        // The button says why it cannot act; nothing is sent then.
        Equal(new K2DraftHost().View.NoPreview, SolveMacros.NoDraft); Stops("an empty draft", SolveMacros.NoDraft); Sequence(host.Sent, Array.Empty<string>());
        host.Writes("Core", K2DraftHost.Turns(1, -2)); host.Settle(); Equal(host.View.NoPreview, null); Previews("the draft"); Sequence(host.Sent, new[] { SolveDraft.PreviewRow + " " + SolveDraft.DraftRecord });
        // A typed word that is not entered: the button and the key stop and name its phase. The key in its field enters it first.
        host.Types("Core", "word[7]"); Equal(host.View.NoPreview, "Core: " + SolveDraft.NotEntered); Stops("a typed word", "Core: " + SolveDraft.NotEntered); Sequence(host.Sent, Array.Empty<string>());
        Previews("the word of the field", "typed:Core"); Equal((host.Previewed[0], host.Phase("Core").Typed, host.Sent.Count, host.Sent[0].Split(' ')[0]), (" | 7 | ", false, 2, SolveDraft.EditRow));
        Previews("the same key without a new word", "typed:Core"); Equal(host.Sent.Count, 1, "an entered word is entered again");
        // Another phase's word stops it before anything is written, and a wrong one after the host refused it. Both words stay.
        host.Types("Core", "word[8]"); host.Types("Prepare", "word[9]"); Stops("another phase's word", "Prepare: " + SolveDraft.NotEntered, "typed:Core"); Equal((host.Sent.Count, host.Line.Field("Core").Text, host.Line.Field("Prepare").Text), (0, "word[8]", "word[9]"));
        host.Line.Press(SolveDraft.EditRow, "drop:Prepare"); host.Types("Core", "word[8, x]"); Press("typed:Core"); Equal((host.Previewed.Count, host.Sent.Count, host.Phase("Core").Typed, host.Phase("Core").Refusal != null), (0, 1, true, true), "a wrong word"); host.Line.Press(SolveDraft.EditRow, "drop:Core");
        // The draft is another one by now: by another hand, by a key on its way, or under the reading of it.
        host.Writes("Prepare", K2DraftHost.Turns(3)); Previews("a draft that was not read yet"); Equal(host.Previewed[0], "3 | 7 | "); host.OnPrepare = () => host.Writes("Cleanup", K2DraftHost.Turns(4)); Previews("a key on its way"); Equal(host.Previewed[0], "3 | 7 | 4");
        host.Writes("Core", K2DraftHost.Turns(5)); host.Meanwhile = () => host.Writes("Core", K2DraftHost.Turns(6)); Stops("a draft that changes under its reading", SolveDraft.NotRead); host.Settle(); Previews("the next press"); Equal(host.Previewed[0], "3 | 6 | 4");
        host.Fails = "the session does not answer"; host.Writes("Core", K2DraftHost.Turns(1)); Stops("a draft that does not read", "the session does not answer"); host.Fails = null; host.Writes("Core", K2DraftHost.Turns(1)); host.Settle();
        host.Broken = "Core"; host.Writes("Core", K2DraftHost.Turns(1)); host.Settle(); Equal(host.View.NoPreview, "Core: its macro is gone"); Stops("a phase without a word", "Core: its macro is gone"); host.Broken = null; host.Writes("Core", K2DraftHost.Turns(1)); host.Settle();
        // One preview at a time, by the host's word for it; out of sight as well, where the line reads nothing by itself.
        host.Works = true; Stops("while one is worked out", SolveDraft.Building); host.Settle(1); Equal(host.View.NoPreview, SolveDraft.Building); host.Works = false; host.Settle(1); Equal(host.View.NoPreview, null);
        host.Writes("Core", K2DraftHost.Turns(2)); Equal(host.Line.Why(SolveDraft.PreviewRow, null), null, "what was not read yet is no reason"); Previews("out of sight");
        // Another solve opens under the press, with a draft of its own.
        host.OnPrepare = () => { host.Opening = "o2"; host.Phases["Core"] = new() { K2DraftHost.Turns(11) }; host.Line.Take(host.Receipt()); }; Stops("another solve", SessionRows.OtherSession);
        host.Types("Core", "word[12]"); host.OnPrepare = () => { host.Opening = "o3"; host.Line.Take(host.Receipt()); }; Press("typed:Core"); Sequence(host.Sent, Array.Empty<string>(), "a word of the solve before"); host.Line.Close(); Press(); Sequence(host.Sent, Array.Empty<string>(), "no solve");
    }

    // Never 2: a press or a key of the preview commits.
    private static void K2DraftNoPressAndNoKeyCommits()
    {
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), LabRegistry());
        Equal(keys.Resolve("Shift+Enter", new[] { Keymap.Global })!.Command, SolveDraft.PreviewRow); Equal(keys.Bindings.Count(b => b.Key == "Shift+Enter"), 1, "the key had another row");
        // What commits stays as it is (ADR-D03.32).
        Sequence(keys.Bindings.Where(b => KeyRules.Commits(b.Command)).Select(b => b.Context + " " + b.Key), new[] { "global Ctrl+Enter", "editor Ctrl+Shift+Enter" });
        // With a preview that could be committed, every press of the line and of the key's row sends a preview at the most.
        var host = new K2DraftHost(); host.Writes("Core", K2DraftHost.Turns(1, -2, 3, 4)); host.Settle(); host.Previews(); host.Settle(); Equal(host.Chip, "Net · passed");
        foreach (string? argument in new[] { null, "typed:Core", null }) host.Line.Press(SolveDraft.PreviewRow, argument); Check(host.Sent.Count == 3 && host.Sent.All(sent => sent == SolveDraft.PreviewRow + " " + SolveDraft.DraftRecord), "more than a preview: " + string.Join(" / ", host.Sent));
        // Both presses of the line name that row, and the draft answers for it before the library does.
        string line = Read("app/Chrome/Ui/DraftLine.cs"); Check(line.Contains("Preview.Pressed += () => Send(SolveDraft.PreviewRow, null);", StringComparison.Ordinal) && !line.Contains("operation.execute", StringComparison.Ordinal), "the button of the preview");
        Check(SolveDraft.Handles(SolveDraft.PreviewRow, null) && SolveDraft.Handles(SolveDraft.PreviewRow, "typed:Prepare") && new[] { "history:t-1", "macro:cycle", "{\"first\":3}", "typed:", "typed:Other" }.All(other => !SolveDraft.Handles(SolveDraft.PreviewRow, other)), "the previews of the others");
    }

    // Never 3: the key acts in the editor or in a text field that is no phase's. The frame's own part of it runs in Godot (K2DraftUi).
    private static void K2DraftTheKeyOfThePreviewIsNoKeyInAText()
    {
        string line = Read("app/Chrome/Ui/DraftLine.cs"), adapter = Repo(K2P4Shell + "ShellAdapters.Draft.cs");
        K2P4InOrder(adapter, "the key in a text", "public void Attach(AdapterSeat seat)", "var held = _held = seat.Frame.KeyHeldBack;", "seat.Frame.KeyHeldBack = key => held?.Invoke(key) == true || DraftLine.InText(seat.Frame, key);", "public void Detach()", "seat.Frame.KeyHeldBack = _held;");
        Check(line.Contains("frame.GetViewport()?.GuiGetFocusOwner() is LineEdit or TextEdit", StringComparison.Ordinal) && line.Contains("frame.Keys?.Resolve(key, frame.KeyContexts()) is { Command: SolveDraft.PreviewRow, Argument: null, Context: Keymap.Global }", StringComparison.Ordinal), "a text gives the key away");
        // The key of the editor's own context is another row of the map and stays the editor's.
        Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), LabRegistry()); Equal(keys.Resolve("Ctrl+Enter", new[] { "editor", Keymap.Global })!.Context, "editor");
        Check(Read("app/Live/D03UiB.cs").Contains("K2DraftUi.Run(", StringComparison.Ordinal), "the checks in Godot do not run");
    }

    // The command search says the key that runs the row where the solver was when they opened it.
    private static void K2DraftTheSearchNamesTheKeyOfItsPlace()
    {
        CommandRegistry registry = LabRegistry(); Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry); var list = new PaletteModel(registry, keys, (_, _) => null);
        string Key(string row, params string[] from) { list.From = from.Length == 0 ? null : from; return list.Rows(row).First(one => one.Command == row && one.Argument == null).Keys; }
        Equal((Key("operation.preview", "global"), Key("operation.execute", "global")), ("Shift+Enter", "Ctrl+Enter")); Equal((Key("operation.preview", "editor", "global"), Key("operation.execute", "editor", "global")), ("Ctrl+Enter", "Ctrl+Shift+Enter"));
        // A key that runs another row there is not named, nor one of a place where the solver is not.
        Equal((Key("view.reset", "local-view", "global"), Key("view.reset", "global-view", "global"), Key("view.global", "global"), Key("view.global", "local-view", "global")), ("R", "R", "", "G"));
        Equal(Key("operation.preview"), "Ctrl+Enter, Shift+Enter", "a host that does not say where");
        // The place is taken before the list has the keys, and the editor's text is one.
        Check(Read("app/Chrome/Ui/CommandPalette.cs").Contains("{ if (!key.ShiftPressed) Accept(); }", StringComparison.Ordinal), "the preview's key runs the highlighted row");
        K2P4InOrder(Read("app/Chrome/Ui/CommandPalette.cs"), "the place of the search", "if (!IsOpen) Model.From = Contexts?.Invoke();", "base.Open();");
        Check(Repo(K2P4Shell + "ShellChrome.cs").Contains("palette.Contexts = () => frame.GetViewport()?.GuiGetFocusOwner() is TextEdit ? [Editor.EditorPlace.Pane, .. frame.KeyContexts()] : frame.KeyContexts();", StringComparison.Ordinal), "the shell does not say where the keys went");
    }

    // Never 4: a close or a switch asks although nothing would be lost, or loses a typed word without a word.
    private static void K2DraftACloseNamesATypedWordAndNothingElse()
    {
        var host = new K2DraftHost(); void Names(string what, params string[] phases) => Sequence(host.Line.Unentered.Select(one => one.Name), phases.Select(phase => phase + ": a typed word that is not entered").ToArray(), what);
        Names("nothing typed"); host.Line.Press(SolveDraft.PhaseRow, "open:Core"); Names("an open field"); host.Types("Core", "word[1]"); Names("a typed word", "Core"); host.Types("Prepare", "wo"); Names("two", "Prepare", "Core");
        host.Types("Prepare", ""); host.Types("Prepare", "  "); Names("spaces", "Core"); host.Enters("Core"); host.Settle(); Names("entered"); host.Types("Core", "word[1, 2]"); host.Types("Core", "word[+1]"); Names("typed back to what the phase has");
        host.Types("Core", ""); Names("an emptied field"); host.Types("Core", "word[1, x]"); host.Enters("Core"); Names("a word that the host refused", "Core"); host.Line.Press(SolveDraft.EditRow, "drop:Core"); Names("thrown away"); host.Types("Core", "word[5]"); host.Line.Close(); Names("another solve");
        // The close of the window names each in its own question.
        Check(Repo(K2P4Shell + "ShellAdapters.Services.cs").Contains("AtStake.Of(repairPreview?.Held, ShellAdapters.Typed(),", StringComparison.Ordinal), "the close and the switch are silent about a typed word");
        // A switch of the solve has one question, with a line for each under one heading; a yes to it is enough, and nothing typed asks nothing more.
        IReadOnlyList<Loss> typed = Array.Empty<Loss>(); const string two = @"C:\solves\two", line = "Core: a typed word that is not entered";
        K2P2Window Begin() { var one = new K2P2Window(); one.Life.Drops = () => typed; return one; }
        K2P2Window window = Begin(); Equal(window.Asks(SessionLifecycle.Resume, two), new SolveCall(SolveEnd.Switched), "a switch asks about nothing"); typed = new[] { new Loss(line, Of: "word[1]") };
        foreach (var (row, argument, does) in new[] { (SessionLifecycle.Resume, two, two), (SessionLifecycle.New, SessionLifecycle.Standard, "Puzzle: Standard"), (SessionLifecycle.Practice, @"C:\f\fixture.json", @"C:\f\fixture.json") })
        {
            window = Begin(); Equal(window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row); Sequence(window.Life.Question!.Lines.Where(said => said != K2FaultsKept(window.Life)), new[] { does, Loss.Lost, line }, row); Equal((window.Life.Question.Texts.Count, window.Host.Rows.Count), (0, 0)); window.Life.Decline(); Equal(window.Host.Rows.Count, 0, "a no switches");
            window.Asks(row, argument); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row + " asks twice"); Equal(window.Host.Rows.Count, 1);
            window = Begin(); window.Text("let a = 1;"); window.Asks(row, argument); Equal((window.Life.Question!.Texts.Count, window.Life.Question.Lines[^1]), (1, line), "with an unsaved text"); Equal(window.Yes(row), new SolveCall(SolveEnd.Switched), row + " asks twice with a text");
        }
        window = Begin(); window.Asks(SessionLifecycle.Reset, null); Check(!window.Life.Question!.Lines.Contains(line), "a reset leaves the typed word where it is");
    }

    // Never 5: the field of a long word gives a key to the window, and Ctrl+Z there undoes a turn. Its keys run in Godot (K2DraftUi).
    private static void K2DraftALongWordsFieldLetsNoKeyThrough()
    {
        K2P4InOrder(Read("app/Chrome/Ui/DraftLine.cs"), "the field's keys", "if (e is not InputEventKey { Pressed: true, Keycode: not (Key.Tab or Key.Escape) } key) return;", "if (!field.Editable) { if (KeyMapModel.FieldKeeps(", "field.AcceptEvent(); }", "else if (!field.IsEditing()) field.Edit();");
    }

    // Fault F9 of run 1: a Chinese input method held the letter U and took the minus signs of "1 8 -1 -8". The engine switches the input
    // method on at each drawing of an edited field, before the signal Draw, and when the mouse button goes up, without a drawing.
    // Only the window with such an input method shows that it stays off.
    private static void K2DraftAnInputMethodTakesNoKeyOfAWord()
    {
        string line = Read("app/Chrome/Ui/DraftLine.cs"); K2P4InOrder(line[line.IndexOf("private PhaseBox Box(string name)", StringComparison.Ordinal)..], "the word field", "new PlainField { Name = \"Word\" + name", "return new(name");
        K2P4InOrder(Read("app/Chrome/Ui/PlainField.cs"), "the field", "public PlainField() => Keep(this);", "field.Draw += () => { if (", "field.IsEditing()) field.GetWindow().SetImeActive(false); };", "if (e is InputEventMouseButton) field.QueueRedraw();");
    }

    // A preview of the draft names its turns; any other word keeps its numbers alone.
    private static void K2DraftTheStepsOfAPreviewAreTheDraftsTurns()
    {
        HostWord Word(string name, Action<JsonNode>? change = null) { JsonNode answer = K2DraftPreview(name); change?.Invoke(answer); return HostWord.Read(answer.ToJsonString(), (ulong)answer["value"]!["id"]!)!; }
        // The recorded answer is of word[1, -2, 3, 4], whose digest the host wrote.
        HostWord word = Word("typed"); Equal(word.Steps, 4); var host = new K2DraftHost(); string? Named(HostWord of) => host.Line.Steps(of) is { } steps ? string.Join(" ", steps) : null;
        host.Writes("Core", K2DraftHost.Turns(1, -2, 3, 4)); host.Settle(); Equal(Named(word), "+1 -2 +3 +4"); host.Writes("Prepare", K2DraftHost.Turns(1)); host.Writes("Core", K2DraftHost.Turns(-2, 3)); host.Writes("Cleanup", K2DraftHost.Turns(4)); host.Settle(); Equal(Named(word), "+1 -2 +3 +4", "over the phases");
        // Longer: the first of them, as a cut gives. Others, in another order, or fewer: no names.
        host.Writes("Cleanup", K2DraftHost.Turns(4, 5)); host.Settle(); Equal(Named(word), "+1 -2 +3 +4", "the first of the draft");
        foreach (int[] other in new[] { new[] { 1, -2, 3, -4 }, new[] { -2, 1, 3, 4 }, new[] { 1, -2, 3 }, Array.Empty<int>() }) { host.Writes("Prepare"); host.Writes("Cleanup"); host.Writes("Core", K2DraftHost.Turns(other)); host.Settle(); Equal(Named(word), null, string.Join(",", other)); }
        host.Writes("Core", K2DraftHost.Turns(1, -2, 3, 4)); host.Settle(); Equal(Named(word with { Literal = null }), null, "an answer without the digest"); host.Mode = "jumble_on"; host.Line.Take(host.Receipt()); Equal(Named(word), null, "with Jumble on");
        // The pane shows the names that it is given, and else the numbers.
        var run = new K2P4Preview(70); run.Preview.Take(word, new[] { "+1", "-2", "+3", "+4" }); Sequence(run.Preview.Model.Pending!.Moves, new[] { "+1", "-2", "+3", "+4" }); run.Preview.Take(word); Equal(run.Preview.Model.Pending!.Moves[1], "turn 2");
        Check(Repo(K2P4PreviewSource).Contains("preview.Take(word, ShellAdapters.Draft.Steps(word));", StringComparison.Ordinal), "the pane gets no names");
    }
}
