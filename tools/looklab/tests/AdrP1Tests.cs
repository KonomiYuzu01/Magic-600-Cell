using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// ADR round, P1: the one way to turn and the row of steps, against a host that answers as the engine does (solving.rs, preview.rs) and
// that refuses what may never be asked of it: a turn, a step or a row that no frame showed.
internal static partial class Program
{
    static partial void AdrP1Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP1All());

    private static IEnumerable<(string Name, Action Run)> AdrP1All()
    {
        yield return ("P1 a second press before the shadow stands does nothing", P1EarlyPress);
        yield return ("P1 200 double presses are 200 turns, however late the answers come", P1DoublePresses);
        yield return ("P1 a refused turn and one without an answer cost no other turn", P1Refusals);
        yield return ("P1 any other act drops the loose step and says so", P1OtherActs);
        yield return ("P1 every input makes the same step", P1EveryInput);
        yield return ("P1 a drag that is let go is never a yes", P1Lead);
        yield return ("P1 a layer that refuses the turn stands at the row, and + keeps the step", P1Held);
        yield return ("P1 one Esc takes one thing back", P1Esc);
        yield return ("P1 a row is kept, shown, made and made again", P1Row);
        yield return ("P1 the row is made only as it was seen", P1Seen);
        yield return ("P1 the bracket: there is edited at every place and back follows", P1Bracket);
        yield return ("P1 three older drafts open as a row", P1Older);
        yield return ("P1 the beginning of a row that was made is in the row no more", P1Beginning);
        yield return ("P1 with Jumble on the steps live in the window", P1Jumble);
        yield return ("P1 no preview of an older row stands", P1NoOldPreview);
        yield return ("P1 a half turn goes the way that its grip was led", P1HalfTurn);
        yield return ("P1 what the row says has none of the words that the window gave up", P1Words);
        yield return ("P1 Enter in a text, a list or a menu makes nothing", P1Keys);
        yield return ("P1 each of the eleven turns is on one grip, and its stop lies the way that it goes round", P1Grips);
        yield return ("P1 a cap that cannot be read as corners has no grips", P1NoGrips);
        yield return ("P1 a grip that is led gives the turn that it was led to", P1LedGrip);
        yield return ("P1 a press on a grip takes its turn, and the same press the same again", P1PressedGrip);
        yield return ("P1 each step of the row has what can be done with it", P1Lines);
        yield return ("P1 a step that is dragged goes to where it is let go", P1Dragged);
        yield return ("P1 a picture that an Esc took down comes back when it is asked for", P1Look);
        yield return ("P1 the keys of the steps in the key maps of the program", P1KeyMaps);
        yield return ("P1 no input of the window has another way to a turn", P1OneWay);
        yield return ("P1 the ring by keys: Enter puts the marked turn and Enter again makes it", P1Ring);
        yield return ("P1 the steps stand where the layouts open them", P1Place);
        yield return ("P1 every word of the steps is read on its ground", P1Inks);
    }

    private static readonly UserEvent P1Press = UserEvent.Key("KeyL");

    private sealed class P1Bench : IStepsSession
    {
        public string Opening = "o1", Mode = SolveCrossing.JumbleOff;
        public int State, Workspace, Protection, Tick, Shadows = 1;
        // How many frames go by until one shows the whole of a preview that stands.
        public int Unseen;
        public ulong Engine = 1, Adopted = 1, Ids, Jobs;
        public List<JsonNode>[] Phases = { new(), new(), new() };
        public List<JsonNode>[]? Committed;
        public readonly Stack<List<JsonNode>[]> Undo = new(), Redo = new();
        // How many frames an answer takes, a preview's and any other's; 0 comes within the call.
        public Func<int> Late = () => 0, LatePreview = () => 0;
        // Why the engine does not take a row, or "?" for an answer that never says what came of it.
        public Func<string, string?> Refuses = _ => null;
        // The layer that refuses every turn alone; what goes first in Prepare; why a reading fails.
        public string? Closed, Unread;
        public Action? First;
        public readonly List<string> Sent = new(), Said = new(), Told = new(), Made = new();
        public readonly Dictionary<string, int[]> Macros = new() { ["macro/cycle"] = new[] { 1, -4, 3 }, ["macro/long"] = Enumerable.Range(0, 2000).Select(n => n % 1200 + 1).ToArray() };
        public StepsModel Model;
        public int Raised;

        private sealed record Pending(ulong Id, IReadOnlyList<string> Word, bool Record, string Answer) { public bool Presented; public int Age; }
        private Pending? pending;
        private readonly List<(int Due, ulong Job, string Row, string Args)> jobs = new();
        // The turn that the views drew alone, and the state that they drew it on.
        private (string Word, int State)? drawn;
        private int waited; private ulong waiting;
        // The turn that the open ring points at.
        public (int Cap, int Item)? Ring;

        // Of each commit, whether it was told as one of the first turns alone.
        public readonly List<bool> Parts = new();
        public P1Bench(string mode = SolveCrossing.JumbleOff) { Mode = mode; Model = new(this); Model.Changed += () => Raised++; Model.Take(Receipt()); Frames(2); }

        private bool On => Mode == SolveCrossing.JumbleOn;
        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = Protection, ["digest"] = "d" + State };
        public CommandReceipt Receipt(string? row = null, CommandOutcome outcome = CommandOutcome.Committed, string? message = null) => new K2MacHost().Receipt(outcome, message) with
            { Moment = SolveMoment.Of(Opening, Revision.ToJsonString()), Opening = Opening, Row = row, EngineRevision = Engine };
        // Something else did it: the session tells of it, and nobody asked the row.
        public void Other(Action change, string row = "session.undo") { change(); Engine++; Model.Take(Receipt(row)); }

        public void Frames(int count = 1)
        {
            for (int i = 0; i < count; i++)
            {
                Tick++; Adopted = Engine;
                foreach (var job in jobs.Where(job => job.Due <= Tick).ToArray()) { jobs.Remove(job); Model.Take(End(job.Row, job.Args) with { Job = job.Job, Source = "job" }); }
                if (pending != null && pending.Age++ >= Unseen) pending.Presented = true;
                if (Model.Shadow is { Preview: null } shadow && shadow.Revision == Adopted && Model.State == ShadowState.Waits && StepTurns.Drawn(Ring, shadow).Loose)
                {
                    if (shadow.Edition != waiting) (waiting, waited) = (shadow.Edition, 0);
                    if (++waited >= Shadows)
                    {
                        if (Closed != null) Model.NotDrawn(shadow.Edition, Closed, true);
                        else { drawn = (TurnRing.Argument(shadow.Cap, shadow.Item), State); Model.Drawn(shadow.Edition); }
                    }
                }
                Model.Step(Adopted, false);
            }
        }
        public void Rest() { for (int i = 0; i < 400 && (jobs.Count > 0 || Model.Busy); i++) Frames(); Check(!Model.Busy, "the row does not come to rest"); Frames(3); }

        public string? Prepare() { Action? now = First; First = null; now?.Invoke(); return null; }
        public void Say(string row, string why) => Said.Add(row + ": " + why);
        public void Tell(string words) => Told.Add(words);
        public (string Name, long? Turns)? Macro(string record) => Macros.TryGetValue(record, out int[]? word) ? (record.Split('/')[1], word.Length) : null;
        public string Letter(int item) => $"{{\"request\":\"M|{item}\\n\"}}";
        public HostPreview? Preview() => new(pending?.Id, pending?.Presented ?? false, 0, null, null);
        public string? Result(ulong preview) => pending is { } now && now.Id == preview ? now.Answer : null;
        public bool Stands => pending != null;
        // Another part of the window has the session's one preview now.
        public void Replaced() => pending = new(++Ids, new[] { "1" }, false, "{}");

        public string? Run(string row, UserEvent asked)
        {
            Sent.Add(row);
            var (from, to) = row == SessionRows.DeskUndo ? (Undo, Redo) : (Redo, Undo);
            if (from.Count == 0) return SessionRows.NoDeskUndo;
            to.Push(Copy()); Phases = from.Pop(); Workspace++; Model.Take(Receipt(row));
            return null;
        }

        public SentCall Send(string row, string args, UserEvent? asked)
        {
            Sent.Add(row + " " + args);
            Check(asked != null || row is PreviewWords.BuildRow or SolveMix.CancelRow, "no solver asked for " + row);
            if (row is StepsModel.TurnRow or JumbleTurnRow.Row) { Equal(row == StepsModel.TurnRow, !On, "a turn of the other puzzle"); Equal(drawn, (Turn(JsonNode.Parse(args)!), State), "a turn that no frame showed on this state"); }
            // The engine works out one preview: a newer one ends the one before.
            if (row == PreviewWords.BuildRow) foreach (var job in jobs.Where(job => job.Row == row).ToArray()) { jobs.Remove(job); Model.Take(Receipt(row, CommandOutcome.Cancelled, "a newer request took its place") with { Job = job.Job, Source = "job" }); }
            int late = row == PreviewWords.BuildRow ? LatePreview() : Late();
            if (late > 0) { jobs.Add((Tick + late, ++Jobs, row, args)); return new(SentState.Running, Jobs); }
            CommandReceipt receipt = End(row, args); if (row == PreviewWords.CommitRow) Parts.Add(Model.MakesPart); Model.Take(receipt);
            return new(SentState.Ended) { Receipt = receipt };
        }

        private List<JsonNode>[] Copy() => Phases.Select(phase => phase.Select(part => part.DeepClone()).ToList()).ToArray();
        private CommandReceipt End(string row, string args)
        {
            if (Refuses(row) is { } why) return why == "?" ? Receipt(row, CommandOutcome.Unknown) : Receipt(row, CommandOutcome.Refused, why);
            JsonNode of = JsonNode.Parse(args)!;
            switch (row)
            {
                case StepsModel.TurnRow or JumbleTurnRow.Row:
                    string turn = Turn(of);
                    if ((row == StepsModel.TurnRow) == On || On && !JsonNode.DeepEquals(of["revision"], Revision)) return Receipt(row, CommandOutcome.Refused, "the puzzle changed");
                    Turned(On ? new[] { turn } : Letters(turn)); return Receipt(row);
                case StepsModel.KeepRow:
                    string kept = $"{(int)of["cap"]!} {(int)of["rotation"]!}";
                    Check(!On, "the record takes no turn of Jumble"); Written(() => Phases[Phase(of)].Add(Part(Letters(kept).Select(int.Parse)))); return Receipt(row);
                case StepsModel.MacroRow: Written(() => Phases[Phase(of)].Add(Named(of["macro"]!))); return Receipt(row);
                case StepsModel.EditRow when of["word"]!["record"] != null:
                    if (Committed == null) return Receipt(row, CommandOutcome.Refused, "no steps were just made");
                    Written(() => Phases = Committed!); return Receipt(row);
                case StepsModel.EditRow when of["word"]!["making"] is { } said:
                    int take = (int)said["take"]!; if ((int)of["word"]!["of"]! != Workspace) return Receipt(row, CommandOutcome.Refused, "the steps changed after this row was read");
                    if (take < 1 || take >= Word(Phases.SelectMany(phase => phase)).Length) return Receipt(row, CommandOutcome.Refused, "the draft has no such beginning");
                    // It stands in no history and takes nothing from the one of the desk.
                    (begins, Workspace) = ((take, State), Workspace + 1); return Receipt(row);
                case StepsModel.EditRow:
                    JsonNode word = of["word"]!["row"]!; Equal((int)of["word"]!["of"]!, Workspace, "an edit of another record");
                    JsonNode[] stands = Phases.SelectMany(phase => phase).ToArray();
                    List<JsonNode> Listed(string field) => word[field]!.AsArray().Select(one => (one is JsonValue ? stands[(int)one!] : one!["macro"] is { } macro ? Named(macro) : one).DeepClone()).ToList();
                    var (there, act) = (Listed("there"), Listed("act"));
                    Written(() => Phases = new[] { there, act, Undone(there) }); return Receipt(row);
                case PreviewWords.BuildRow: return Built(of["draft"]!);
                case SolveMix.CancelRow: if (pending?.Id == (ulong)of["preview"]!) pending = null; return Receipt(row, CommandOutcome.NoEffect);
                case PreviewWords.CommitRow or "jumble.word.commit":
                    if (pending is not { } shown || (ulong)of["preview"]! != shown.Id) return Receipt(row, CommandOutcome.Refused, "another preview is shown now");
                    Check(shown.Presented, "a row that no frame showed");
                    if (On) Sequence(of["letters"]!.AsArray().Select(Item).ToArray(), shown.Word.ToArray());
                    pending = null; if (shown.Record) { Committed = Copy(); Phases = new List<JsonNode>[] { new(), new(), new() }; }
                    else if (begins is var (turns, state) && state == State && Word(Phases.SelectMany(phase => phase)).Take(turns).Select(letter => letter.ToString(CultureInfo.InvariantCulture)).SequenceEqual(shown.Word)) Begun(turns);
                    Turned(shown.Word); return Receipt(row);
                default: throw new InvalidOperationException("the row sent " + row);
            }
        }

        // What the engine leaves of the row when its first turns are made (solving.rs, `beginning`): the parts behind them, and the single turns
        // of one that they end inside.
        private (int Take, int State)? begins;
        private void Begun(int turns)
        {
            var rest = new List<JsonNode>();
            foreach (JsonNode part in Phases.SelectMany(phase => phase))
            {
                if (turns == 0) { rest.Add(part); continue; }
                int[] letters = Word(new[] { part }); int gone = Math.Min(turns, letters.Length); turns -= gone;
                rest.AddRange(letters.Skip(gone).Select(letter => Part(new[] { letter })));
            }
            (Committed, Phases) = (null, new[] { new(), rest, new List<JsonNode>() });
        }

        private static string Turn(JsonNode of) => $"{(int)of["cap"]!} {(int)(of["rotation"] ?? of["letter"])!}";
        private void Turned(IEnumerable<string> turns) { Made.AddRange(turns); State++; Engine++; }
        private void Written(Action change) { Undo.Push(Copy()); Redo.Clear(); change(); Committed = null; Workspace++; }
        private static int Phase(JsonNode of) => Array.IndexOf(new[] { "Prepare", "Core", "Cleanup" }, (string)of["phase"]!);
        public static JsonNode Part(IEnumerable<int> letters) => new JsonObject { ["letters"] = JsonSerializer.SerializeToNode(letters) };
        private JsonNode Named(JsonNode reference) { Check(Macros.ContainsKey((string)reference["record"]!), "a macro that the library does not have"); return new JsonObject { ["record"] = (string)reference["record"]!, ["version"] = (int)reference["version"]!, ["digest"] = "x" }; }
        public static string[] Letters(string turn) => StepTurns.Read(turn, false) is var (cap, item) ? StepTurns.Letters(cap, item)!.Select(letter => letter.ToString(CultureInfo.InvariantCulture)).ToArray() : throw new Exception("no turn of the full puzzle: " + turn);
        public static List<JsonNode> Undone(IEnumerable<JsonNode> there) => there.Reverse().Select(part =>
        {
            if (part["letters"] is JsonArray letters) return Part(letters.Select(letter => -(int)letter!).Reverse());
            JsonNode back = part.DeepClone(); if (back["inverse"] != null) back.AsObject().Remove("inverse"); else back["inverse"] = true;
            return back;
        }).ToList();
        private int[] Word(IEnumerable<JsonNode> parts) => parts.SelectMany(part => part["letters"] is JsonArray letters ? letters.Select(letter => (int)letter!)
            : part["inverse"] != null ? Macros[(string)part["record"]!].Reverse().Select(letter => -letter) : Macros[(string)part["record"]!]).ToArray();
        private static string Item(JsonNode? letter) => $"{(int)letter!["cap"]!} {((string)letter["letter"]!["request"]!).Trim().Split('|')[1]}";
        public string Record => string.Join(" | ", Phases.Select(phase => string.Join(",", Word(phase))));

        private CommandReceipt Built(JsonNode draft)
        {
            string[] word = draft["record"] != null ? Word(Phases.SelectMany(phase => phase)).Select(letter => letter.ToString(CultureInfo.InvariantCulture)).ToArray()
                : draft["recipe"] is JsonArray recipe ? recipe.SelectMany(step => step!["moves"]!.AsArray()).Select(letter => letter!.ToString()).ToArray()
                : draft["letters"] is JsonArray letters ? letters.Select(Item).ToArray() : pending!.Word.Take((int)draft["part"]!["first"]!).ToArray();
            Equal(On, draft["letters"] != null || draft["part"] != null && On, "a preview of the other puzzle");
            if (word.Length == 0) return Receipt(PreviewWords.BuildRow, CommandOutcome.Refused, "the row has no turn");
            JsonNode answer = K2DraftPreview(On ? "menu word" : "typed"), value = answer["value"]!; ulong id = ++Ids;
            (value["id"], value["preview"], answer["effect"]!["preview"], value["literal"]) = (id, id, id, string.Join(" ", word));
            if (On)
            {
                value["steps"] = word.Length; value["commit_args"]!["preview"] = id;
                value["commit_args"]!["letters"] = new JsonArray(word.Select(turn => (JsonNode)new JsonObject { ["cap"] = int.Parse(turn.Split(' ')[0]), ["letter"] = JsonNode.Parse(Letter(int.Parse(turn.Split(' ')[1]))) }).ToArray());
            }
            else value["primitive_count"] = word.Length;
            pending = new(id, word, draft["record"] != null, answer.ToJsonString());
            return Receipt(PreviewWords.BuildRow, CommandOutcome.NoEffect) with { Preview = id };
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!;
            if (Unread != null) return request.Failed(Unread);
            JsonNode value;
            if (read == "macro.word")
            {
                int[] word = Macros[(string)asked["macro"]!["record"]!]; int after = (int)asked["after"]!; int[] page = word.Skip(after).Take(1000).ToArray();
                value = new JsonObject { ["turns"] = new JsonArray(page.Select(letter => (JsonNode)new JsonObject { ["letter"] = letter, ["cell"] = 1, ["turn"] = "" }).ToArray()), ["length"] = word.Length, ["next"] = after + page.Length < word.Length ? after + page.Length : null };
            }
            else value = new JsonObject
            {
                ["committed"] = Committed == null ? null : Word(Committed.SelectMany(phase => phase)).Length,
                ["phases"] = new JsonArray(new[] { "Prepare", "Core", "Cleanup" }.Select((name, n) =>
                {
                    int[] letters = Word(Phases[n]);
                    return (JsonNode)new JsonObject { ["phase"] = name, ["record"] = "solving/draft/" + name.ToLowerInvariant(), ["refusal"] = null, ["turns"] = letters.Length, ["notice"] = letters.Length > 4000 ? "This phase is too long to list." : null,
                        ["letters"] = letters.Length > 4000 ? null : JsonSerializer.SerializeToNode(letters), ["parts"] = letters.Length > 4000 ? null : new JsonArray(Phases[n].Select(part => part.DeepClone()).ToArray()) };
                }).ToArray()),
            };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject(), ["refused"] = null, ["value"] = value }.ToJsonString(), present);
        }

        // ----- the solver -----

        public string? Put(int cap, int item) => Model.Put(StepTurns.Of(cap, item), P1Press);
        // A step that is kept: its turn, a look at it, and the plus.
        public void Keeps(params int[] items) { foreach (int item in items) { Equal(Put(3, item), null, "the turn"); Frames(3); Equal(Model.Keep(P1Press), null, "the plus"); Rest(); } }
        public static string Text(IEnumerable<RowStep> steps) => string.Join(", ", steps.Select(step => step.Kind == RowStepKind.Bracket ? $"({Text(step.There)} | {Text(step.Act)} | {Text(step.Back)})" : step.Kind == RowStepKind.Macro ? step.Name : step.Word));
        public string Row => Text(Model.Row.Steps) + (Model.Row.Loose is { } loose ? " + " + loose.Word : "");
        public string Id(int at) { RowStep[] all = Model.Row.Steps.SelectMany(step => step.Kind == RowStepKind.Bracket ? step.There.Concat(step.Act).Concat(step.Back) : new[] { step }).ToArray(); return all[at].Id; }
        public string Newest => Sent.Last(row => !row.StartsWith(PreviewWords.BuildRow, StringComparison.Ordinal));
    }

    // Test 1. The shadow alone, and the picture of a row with the loose step, at every delay of the frame and of the answer.
    private static void P1EarlyPress()
    {
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
            for (int late = 0; late < 6; late++)
            {
                var host = new P1Bench(mode) { Shadows = late + 1 };
                Equal(host.Put(3, 5), null); int sent = host.Sent.Count;
                for (int i = 0; i < late; i++) { Equal(host.Put(3, 5), StepsModel.Early, "a second press before the shadow"); Equal(host.Model.Keep(P1Press), StepsModel.Early); Equal(host.Model.Make(P1Press), StepsModel.Early); host.Frames(); }
                Equal(host.Put(3, 5), StepsModel.Early, "the frame that draws it is not over"); Equal((host.Sent.Count, host.Made.Count), (sent, 0), "something was made of a shadow that did not stand");
                host.Frames(); Equal(host.Model.State, ShadowState.Stands); Equal(host.Put(3, 5), null, "the yes"); host.Rest(); Equal((host.State, host.Row), (1, ""));

                host = new P1Bench(mode); host.Keeps(1); int made = host.Undo.Count; host.LatePreview = () => late;
                Equal(host.Put(3, 5), null);
                for (int i = 0; i < Math.Max(late, 1); i++) { Equal(host.Put(3, 5), StepsModel.Early, $"a second press before the row's picture, {late} late"); Equal(host.Model.Make(P1Press), StepsModel.Early); if (i + 1 < late) host.Frames(); }
                Equal((host.Undo.Count, host.State, host.Row), (made, 0, "3 1 + 3 5"), "something was kept or made of a picture that did not stand");
                host.Rest(); Equal(host.Model.State, ShadowState.Stands); Equal(host.Put(3, 5), null); host.Rest(); Equal((host.State, host.Row), (0, "3 1, 3 5"), "the second press keeps it");
            }
        // A preview stands in the session, and no frame showed the whole of it yet.
        var slow = new P1Bench(); slow.Keeps(1); slow.Unseen = 4; Equal(slow.Put(3, 5), null);
        for (int i = 0; i < 4; i++) { slow.Frames(); Equal(slow.Put(3, 5), StepsModel.Early, "a yes to a row that no frame showed"); Equal(slow.Model.Make(P1Press), StepsModel.Early); }
        slow.Frames(); Equal(slow.Model.State, ShadowState.Stands); Equal(slow.Model.Make(P1Press), null); slow.Frames(3); Equal(slow.State, 0, "the row that is kept was made before its own frame"); slow.Rest(); Equal((slow.State, slow.Row), (1, ""));
        // A turn that was made stands as it was shown until the picture has it.
        var stays = new P1Bench(); stays.Put(3, 5); stays.Frames(2); StepShadow? seen = stays.Model.Shadow; Check(seen != null, "no shadow"); stays.Put(3, 5); Equal((stays.State, stays.Model.Shadow), (1, seen), "it is gone before the views draw the turn"); stays.Frames(); Equal(stays.Model.Shadow, null);
    }

    // Test 2. The presses come at the solver's own pace, two frames apart, and the answers late and out of step.
    private static void P1DoublePresses()
    {
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
            for (int seed = 0; seed < 6; seed++)
            {
                var random = new Random(seed); var host = new P1Bench(mode) { Late = () => seed == 0 ? 0 : random.Next(0, 9) }; var want = new List<string>();
                for (int i = 0; i < 200; i++)
                {
                    string turn = TurnRing.Argument(i % 7, 1 + random.Next(mode == SolveCrossing.JumbleOn ? 59 : 11)); want.AddRange(mode == SolveCrossing.JumbleOn ? new[] { turn } : P1Bench.Letters(turn));
                    var (cap, item) = StepTurns.Read(turn, true)!.Value;
                    Equal(host.Put(cap, item), null, $"press {i} of seed {seed}"); host.Frames(2 + random.Next(2)); Equal(host.Put(cap, item), null, $"the second press {i} of seed {seed}"); host.Frames(random.Next(3));
                }
                host.Rest(); Equal(host.State, 200, "the number of turns, seed " + seed); Sequence(host.Made.ToArray(), want.ToArray()); Equal(host.Row, "");
            }
        // The same where a step stands in the row already: each pair keeps one.
        var kept = new P1Bench(); kept.Keeps(1); var late = new Random(7); kept.Late = () => late.Next(0, 6); kept.LatePreview = () => late.Next(0, 4);
        for (int i = 0; i < 60; i++) { kept.Put(i % 5, 1 + i % 11); kept.Frames(5); kept.Put(i % 5, 1 + i % 11); kept.Frames(late.Next(3)); }
        kept.Rest(); Equal((kept.Model.Row.Steps.Count, kept.State), (61, 0)); Sequence(kept.Model.Row.Steps.Skip(1).Select(step => step.Word).ToArray(), Enumerable.Range(0, 60).Select(i => TurnRing.Argument(i % 5, 1 + i % 11)).ToArray());
        Equal(kept.Model.Row.Steps.Select(step => step.Id).Distinct().Count(), 61, "two steps have one id");
    }

    private static void P1Refusals()
    {
        for (int late = 0; late < 5; late += 2)
        {
            int n = 0, wait = late; var host = new P1Bench { Late = () => wait }; host.Refuses = row => row == StepsModel.TurnRow && ++n == 20 ? "the disk is full" : null;
            for (int i = 0; i < 50; i++) { host.Put(i % 7, 5); host.Frames(2); host.Put(i % 7, 5); }
            host.Rest(); Equal(host.State, 49, $"one turn was refused, {late} late"); Check(late == 0 || host.Said.Contains(StepsModel.TurnRow + ": the disk is full"), "nobody says why: " + string.Join("; ", host.Said));
        }
        // A turn of somebody else is not the answer to this one.
        var two = new P1Bench { Late = () => 6 }; two.Put(3, 5); two.Frames(2); two.Put(3, 5); two.Other(() => two.State++, StepsModel.TurnRow); Equal(two.Model.Busy, true, "the answer of another call was taken"); two.Rest(); Equal(two.State, 2);
        // A change that was refused leaves the row and brings its picture back.
        var stood = new P1Bench(); stood.Keeps(5, 7); stood.Refuses = row => row == StepsModel.EditRow ? "the disk is full" : null; Equal(stood.Model.TakeOut(stood.Id(0), P1Press), "the disk is full"); stood.Rest(); Equal((stood.Row, stood.Stands), ("3 5, 3 7", true)); Equal(stood.Model.Make(P1Press), null); stood.Rest(); Equal(stood.State, 1);
        // An answer that never says what came of it: what was pressed behind it is not done on a puzzle that nobody knows.
        var lost = new P1Bench { Late = () => 4, Refuses = row => "?" }; lost.Put(3, 5); lost.Frames(2); lost.Put(3, 5); lost.Put(3, 9); lost.Frames(1); lost.Put(3, 9);
        lost.Frames(9); Equal((lost.State, lost.Row, lost.Model.Busy, lost.Model.Refusal), (0, "", false, SessionFeed.OutcomeUnknown)); Equal(lost.Sent.Count(row => row.StartsWith(StepsModel.TurnRow, StringComparison.Ordinal)), 1);
        // It was refused at once, too: the press has its answer, and the next one is a first press again.
        var now = new P1Bench { Refuses = row => row == StepsModel.TurnRow ? "another command is running" : null }; now.Put(3, 5); now.Frames(2); Equal(now.Put(3, 5), "another command is running"); Equal(now.Row, ""); Sequence(now.Said.ToArray(), Array.Empty<string>());
        now.Refuses = _ => null; now.Put(3, 5); Equal(now.State, 0, "the press after a refusal turned at once");
    }

    // Test 3.
    private static void P1OtherActs()
    {
        var acts = new (string Name, Action<P1Bench> Do, bool Tells)[]
        {
            ("a commit", host => host.Other(() => host.State++, "operation.execute"), true), ("an undo", host => host.Other(() => host.State++), true), ("a lock", host => host.Other(() => host.Protection++, "protection.set"), true),
            ("Jumble", host => host.Other(() => { host.State++; host.Mode = host.Mode == SolveCrossing.JumbleOn ? SolveCrossing.JumbleOff : SolveCrossing.JumbleOn; }, "jumble.on"), true),
            ("another solve", host => host.Other(() => host.Opening = "o2"), false), ("no solve", host => host.Model.Close(), false),
        };
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
            foreach (var (name, act, tells) in acts)
                foreach (bool kept in new[] { false, true })
                {
                    var host = new P1Bench(mode); if (kept) host.Keeps(1);
                    host.Put(3, 5); host.Frames(3); Equal(host.Model.State, ShadowState.Stands); act(host);
                    Equal((host.Model.Row.Loose, host.Model.State, host.Model.Shadow), (null, ShadowState.None, null), name + " leaves the loose step"); Equal(host.Told.Contains(StepsModel.Gone), tells, name + " says");
                    host.Frames(3); int state = host.State; host.Put(3, 5); Equal(host.State, state, "the press after " + name + " turned at once");
                    // What waited behind an answer is not done on another puzzle, either.
                    host = new P1Bench(mode) { Late = () => 6 }; host.Put(3, 5); host.Frames(2); host.Put(3, 5); host.Put(3, 9); host.Put(3, 9); act(host); host.Frames(20); Equal(host.Row.Contains('+'), false, "a press from before " + name + " made a step after it: " + host.Row); Check(host.Made.Count <= 1, $"a press from before {name} turned the puzzle after it: {string.Join(" ", host.Made)}");
                }
        // A note, a pane: nothing of the puzzle changed. The step stands, and it waits only where the views draw anew.
        var quiet = new P1Bench(); quiet.Put(3, 5); quiet.Frames(2); quiet.Workspace++; quiet.Model.Take(quiet.Receipt("layout.set")); quiet.Frames(2); Equal((quiet.Row, quiet.Model.State), (" + 3 5", ShadowState.Stands)); Equal(quiet.Put(3, 5), null); Equal(quiet.State, 1);
        quiet.Put(3, 5); quiet.Frames(2); quiet.Engine++; quiet.Model.Take(quiet.Receipt("display.set")); Equal(quiet.Put(3, 5), StepsModel.Early, "a yes to a shadow of the picture before"); quiet.Frames(2); Equal(quiet.Put(3, 5), null); Equal(quiet.State, 2);
        // Somebody else wrote the row: the loose step was seen behind another one.
        var row = new P1Bench(); row.Keeps(1); row.Put(3, 5); row.Frames(3); row.Phases[1].Add(P1Bench.Part(new[] { 9 })); row.Workspace++; row.Model.Take(row.Receipt("operation.phase.edit")); row.Frames(2); Equal(row.Row, "3 1, " + TurnRing.Argument(StepTurns.Turn(new[] { 9 })!.Value.Cap, StepTurns.Turn(new[] { 9 })!.Value.Item)); Check(row.Told.Contains(StepsModel.Gone), "it does not say so");
        // A key that was on its way before the yes.
        var first = new P1Bench(); first.Put(3, 5); first.Frames(2); first.First = () => first.Other(() => first.State++, StepsModel.TurnRow); Equal(first.Put(3, 5), StepsModel.Gone); Equal((first.Made.Count, first.Row), (0, ""));
        // Another preview took the place of the row's picture.
        var taken = new P1Bench(); taken.Keeps(1); taken.Put(3, 5); taken.Frames(3); taken.Replaced(); taken.Frames(); Equal(taken.Row, "3 1"); Sequence(taken.Told.ToArray(), new[] { StepsModel.Replaced });
    }

    // Test 4. The keys, the seat keys, the ring, the numbers of the dial and the typed turn all come to one step.
    private static void P1EveryInput()
    {
        SeatKeys seats = Seats(); int[] full = seats.Retained.Select(key => key.Item).ToArray(), all = full.Concat(seats.Held.SelectMany((_, seat) => KeyMapModel.HeldSeat(seats, seat + 1)).Select(key => key.Item)).ToArray();
        Sequence(all.OrderBy(item => item).ToArray(), Enumerable.Range(1, 59).ToArray()); Sequence(TurnRing.Turns.Select(turn => turn.Item).OrderBy(item => item).ToArray(), full);
        Sequence(TurnRing.Menu(17, null).Entries.Select(entry => entry.Argument).ToArray(), TurnRing.Turns.Select(turn => StepTurns.Of(17, turn.Item).Word).ToArray());
        foreach (int cap in new[] { 0, 17, 599 })
            for (int item = 1; item <= 59; item++)
            {
                RowStep turn = StepTurns.Of(cap, item); Equal(turn.Word, TurnRing.Argument(cap, item)); Equal(StepTurns.Read(turn.Word, true), (cap, item)); Equal(StepTurns.Read(turn.Word, false), item <= 11 ? (cap, item) : null);
                var (typedCap, typedItem, why) = JumbleTurnRow.Parse($"{CapNaming.Cell(cap)} {item}", null); Equal(why, null); Equal(StepTurns.Of(typedCap, typedItem), turn); Equal(StepTurns.Undoes(StepTurns.Undoes(item)), item);
                foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
                {
                    if (cap != 17) continue;
                    var host = new P1Bench(mode); bool can = item <= 11 || mode == SolveCrossing.JumbleOn;
                    Equal(host.Model.Put(turn, P1Press), can ? null : StepsModel.NoTurn); Equal(host.Model.Row.Loose == null ? null : host.Model.Row.Loose with { Id = "" }, can ? turn : null);
                    if (can) { host.Frames(2); Equal(host.Put(cap, item), null); Equal(host.State, 1); }
                }
                if (item > 11) continue;
                IReadOnlyList<int> letters = StepTurns.Letters(cap, item)!; Equal(StepTurns.Turn(letters), (cap, item)); Equal(StepTurns.Turn(StepTurns.Back(letters).ToArray()), (cap, StepTurns.Undoes(item)), "what undoes " + item);
            }
        foreach (string word in new[] { "", "3", "3 0", "3 60", "600 5", "-1 5", "3 5 1", "3  5", "x 5", "3 +5" }) { Equal(StepTurns.Read(word, true), null, word); Equal(new P1Bench(SolveCrossing.JumbleOn).Model.Put(new("", RowStepKind.Turn, word, "", 1), P1Press), StepsModel.NoTurn); }
        Equal(StepTurns.Turn(new[] { 1, 3 }), null, "turns of two caps"); Equal(StepTurns.Turn(new[] { 0 }), null); Equal(StepTurns.Turn(Array.Empty<int>()), null); Equal(StepTurns.Turn(new[] { 1201 }), null);
        Equal(new StepsModel(new P1Bench()).Put(StepTurns.Of(3, 5), P1Press), SessionRows.NoSession, "no solve is open");
    }

    private static void P1Lead()
    {
        foreach (bool kept in new[] { false, true })
        {
            var host = new P1Bench(); if (kept) host.Keeps(1); IStepsHost steps = host.Model; int stands = host.Undo.Count;
            for (int i = 0; i < 5; i++) { Equal(steps.Lead(StepTurns.Of(3, 5), P1Press, -180), null); host.Frames(3); Equal((host.State, host.Undo.Count, host.Row), (0, stands, kept ? "3 1 + 3 5" : " + 3 5"), "a drag said yes"); }
            Equal(host.Model.Shadow!.Degrees, -180.0, "the way round that the hand led it"); Equal(host.Put(3, 5), null, "a press says yes to what a drag put"); host.Rest(); Equal((host.State, host.Row), kept ? (0, "3 1, 3 5") : (1, ""));
            Equal(steps.Lead(StepTurns.Of(3, 5), P1Press), null); host.Frames(3); Equal(host.Model.Shadow!.Degrees, 0.0); Equal(steps.Lead(StepTurns.Of(3, 9), P1Press), null); Equal(host.Model.Row.Loose!.Word, "3 9", "another turn takes its place");
        }
    }

    private static void P1Held()
    {
        var host = new P1Bench { Closed = "Layer 2 holds orbit 5" }; host.Put(3, 5); host.Frames(2);
        Equal((host.Model.State, host.Model.Refusal, host.Row), (ShadowState.Held, "Layer 2 holds orbit 5", " + 3 5"), "the layer's name and the step stand at the row");
        Equal(host.Put(3, 5), "Layer 2 holds orbit 5"); Equal(host.Model.Make(P1Press), "Layer 2 holds orbit 5"); Equal(host.State, 0, "a layer refused it and it was made");
        Equal(host.Model.Keep(P1Press), null); host.Rest(); Equal(host.Row, "3 5"); Equal(host.Model.Refusal, null);
        Equal((StepsModel.LockedBy([]), StepsModel.LockedBy(["Pieces"]), StepsModel.LockedBy(["Pieces", "Places"])), ("a lock holds what it moves", "Pieces is closed and holds what it moves", "a closed layer holds what it moves: Pieces or Places"));
    }

    // Test 5, the row's own part: the order around it is EscOrder's.
    private static void P1Esc()
    {
        var host = new P1Bench(); Equal(host.Model.Drop(), false, "nothing is there"); host.Put(3, 5); host.Frames(2); Equal(host.Model.HasLoose, true); Equal(host.Model.Drop(), true); Equal((host.Row, host.State, host.Model.HasLoose, host.Model.Shadow), ("", 0, false, null)); Equal(host.Model.Drop(), false);
        // The kept steps stay, and their picture comes back.
        host.Keeps(1, 2); host.Put(3, 5); host.Frames(3); Equal(host.Model.Drop(), true); Equal(host.Row, "3 1, 3 2"); Equal(host.Sent[^1], PreviewWords.BuildRow + " " + SolveDraft.DraftRecord); host.Frames(3); Equal(host.Model.Drop(), false); Equal(host.Model.Make(P1Press), null); host.Rest(); Equal(host.State, 1);
        // First what was pressed and waits, then the loose step; what is on its way already is no longer taken back.
        host = new P1Bench { Late = () => 9 }; host.Put(3, 5); host.Frames(2); host.Put(3, 5); Equal(host.Model.HasLoose, false); Equal(host.Model.Drop(), false); host.Put(3, 9); Equal(host.Model.Drop(), true); host.Rest(); Equal((host.State, host.Row), (1, ""));
        // An Enter that still waits for the picture of the row.
        host = new P1Bench(); host.Keeps(1); host.Frames(2); host.Put(3, 5); host.Frames(3); host.LatePreview = () => 8; Equal(host.Model.Make(P1Press), null); Equal((host.State, host.Model.HasLoose), (0, true)); Equal(host.Model.Drop(), true); host.Rest(); Equal((host.State, host.Row), (0, "3 1, 3 5"), "the Esc came too late"); Sequence(host.Told.ToArray(), new[] { StepsModel.Stopped });
        // Around it.
        Equal(EscOrder.Next(true, false, false, false, true, true, true, true, true), EscAct.PopUp); Equal(EscOrder.Next(false, false, false, false, true, true, true, true, true), EscAct.Loose); Equal(EscOrder.Next(false, false, false, false, true, true, true, true), EscAct.Preview); Equal(EscOrder.Next(false, false, false, true, true, true, true, true, true), EscAct.Tuning);
    }

    private static void P1Row()
    {
        var host = new P1Bench(); Equal(host.Model.Make(P1Press), StepsModel.Nothing); Equal(host.Model.Keep(P1Press), StepsModel.NoLoose); Equal(host.Model.Last(P1Press), StepsModel.NoLast); host.Keeps(1, 10);
        Equal(host.Record, " | " + string.Join(",", P1Bench.Letters("3 1").Concat(P1Bench.Letters("3 10"))) + " | "); Equal(host.Row, "3 1, 3 10");
        Equal(host.Model.Add(new("", RowStepKind.Macro, """{"record":"macro/cycle","version":1}""", "Little cycle", 3) { Macro = "macro/cycle" }, P1Press), null); host.Rest(); Equal(host.Row, "3 1, 3 10, Little cycle"); Equal(host.Model.Row.Steps[2].Turns, 3);
        // The order, taking out, another step in its place. A step keeps its id wherever it goes.
        string cycle = host.Id(2); Equal(host.Model.Move(cycle, -2, P1Press), null); host.Rest(); Equal(host.Row, "Little cycle, 3 1, 3 10"); Equal(host.Id(0), cycle); Equal(host.Model.Move(cycle, -1, P1Press), StepsModel.Edge);
        Equal(host.Model.Replace(host.Id(1), StepTurns.Of(3, 7), P1Press), null); host.Rest(); Equal(host.Row, "Little cycle, 3 7, 3 10"); Equal(host.Model.TakeOut(host.Id(2), P1Press), null); host.Rest(); Equal(host.Row, "Little cycle, 3 7"); Equal(host.Model.TakeOut("s0", P1Press), StepsModel.NoStep);
        // Each change is one step of the second history.
        foreach (string row in new[] { "Little cycle, 3 7, 3 10", "cycle, 3 1, 3 10" }) { Equal(host.Model.Back(P1Press), null); host.Rest(); Equal(host.Row.Replace("Little ", ""), row.Replace("Little ", "")); }
        Equal(host.Model.Forward(P1Press), null); host.Rest(); Equal(host.Row.Replace("Little ", ""), "cycle, 3 7, 3 10");
        // Enter makes the whole of it, once it stands in the views.
        int turns = 3 + P1Bench.Letters("3 7").Length + P1Bench.Letters("3 10").Length; Equal(host.Model.Make(P1Press), null); host.Rest(); Equal((host.State, host.Made.Count, host.Row), (1, turns, "")); Equal(host.Model.CanLast, true);
        Equal(host.Model.Last(P1Press), null); host.Rest(); Equal(host.Row.Replace("Little ", ""), "cycle, 3 7, 3 10"); Equal(host.Model.Empty(P1Press), null); host.Rest(); Equal((host.Row, host.State), ("", 1));
    }

    // Enter with a loose step at the end: it is kept, and the record is made only if it is the word that stood there.
    private static void P1Seen()
    {
        for (int late = 0; late < 4; late++)
        {
            int wait = late; var host = new P1Bench(); host.Keeps(1); host.Put(3, 10); host.Frames(3); (host.Late, host.LatePreview) = (() => wait, () => wait);
            Equal(host.Model.Make(P1Press), null); host.Rest(); Equal((host.State, host.Row), (1, ""), $"{late} late"); Sequence(host.Made.ToArray(), P1Bench.Letters("3 1").Concat(P1Bench.Letters("3 10")).ToArray());
            // Somebody wrote another row under it.
            host = new P1Bench(); host.Keeps(1); host.Put(3, 10); host.Frames(3); host.LatePreview = () => 3; host.Model.Make(P1Press); host.Phases[1].Add(P1Bench.Part(new[] { 9 })); host.Frames(8); Equal(host.State, 0, "a row that nobody saw was made"); Check(host.Said.Contains(PreviewWords.CommitRow + ": " + StepsModel.Other), string.Join("; ", host.Said));
        }
        // Nothing stands in the views yet: the Enter brings the row there and makes nothing.
        var bare = new P1Bench(); bare.Phases[1].Add(P1Bench.Part(new[] { 9 })); bare.Workspace++; bare.Model.Take(bare.Receipt("operation.phase.edit")); bare.Frames(3); Equal(bare.Model.Make(P1Press), StepsModel.NotShown); bare.Rest(); Equal(bare.State, 0); Equal(bare.Model.Make(P1Press), null); bare.Rest(); Equal(bare.State, 1);
        // Two presses of Enter are one row.
        var twice = new P1Bench { Late = () => 3 }; twice.Keeps(1, 2); twice.Model.Make(P1Press); twice.Model.Make(P1Press); twice.Rest(); Equal(twice.State, 1);
        // A row too long to list: its loose step is not shown, and + keeps it.
        var many = new P1Bench(); many.Phases[1].Add(P1Bench.Part(Enumerable.Repeat(9, 4001))); many.Workspace++; many.Model.Take(many.Receipt("operation.phase.edit")); many.Frames(3); Equal(many.Put(3, 5), null); many.Frames(3); Equal((many.Model.State, many.Model.Refusal), (ShadowState.Held, StepsModel.TooLong)); Equal(many.Model.Keep(P1Press), null); many.Rest(); Equal(many.Phases[1].Count, 2);
        // It is one step that says how long it is, and none of it is changed by a place that nobody was told.
        Equal(many.Row, "4,002 turns"); Equal(many.Model.TakeOut(many.Id(0), P1Press), StepsModel.Unlisted); Equal(many.Model.There(many.Id(0), P1Press), StepsModel.Unlisted); many.Rest(); Equal(many.Phases[1].Count, 2); Equal(many.Model.Empty(P1Press), null); many.Rest(); Equal(many.Row, "");
    }

    // Test 6. The rest of it, the kill between two writes, is the engine's: rust/c600-command/tests/solving.rs.
    private static void P1Bracket()
    {
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
        {
            var host = new P1Bench(mode); host.Keeps(5, 10, 7); Equal(host.Model.Open(P1Press), StepsModel.NoBracket); Equal(host.Model.There(host.Id(1), P1Press), null); host.Rest(); Equal(host.Row, "(3 5, 3 10 | 3 7 | 3 10, 3 2)", mode); Equal(host.Model.There(host.Id(2), P1Press), StepsModel.Bracketed);
            // A step that comes to the row goes to the middle.
            host.Keeps(9); Equal(host.Row, "(3 5, 3 10 | 3 7, 3 9 | 3 10, 3 2)"); string there = host.Id(0), second = host.Id(1);
            Equal(host.Model.Move(second, -1, P1Press), null); host.Rest(); Equal(host.Row, "(3 10, 3 5 | 3 7, 3 9 | 3 2, 3 10)"); Sequence(new[] { host.Id(0), host.Id(1) }, new[] { second, there });
            Equal(host.Model.Replace(there, StepTurns.Of(4, 6), P1Press), null); host.Rest(); Equal(host.Row, "(3 10, 4 6 | 3 7, 3 9 | " + $"4 {StepTurns.Undoes(6)}, 3 10)"); Equal(host.Model.TakeOut(host.Id(0), P1Press), null); host.Rest(); Equal(host.Row, $"(4 6 | 3 7, 3 9 | 4 {StepTurns.Undoes(6)})");
            Equal(host.Model.TakeOut(host.Id(3), P1Press), StepsModel.Follows); Equal(host.Model.Move(host.Id(1), -1, P1Press), StepsModel.Edge, "a step does not leave its part by an arrow");
            // Back and forward, each time one bracket or the other.
            foreach (string row in new[] { $"(3 10, 4 6 | 3 7, 3 9 | 4 {StepTurns.Undoes(6)}, 3 10)", "(3 10, 3 5 | 3 7, 3 9 | 3 2, 3 10)" }) { Equal(host.Model.Back(P1Press), null); host.Rest(); Equal(host.Row, row); }
            Equal(host.Model.Forward(P1Press), null); host.Rest(); Equal(host.Row, $"(3 10, 4 6 | 3 7, 3 9 | 4 {StepTurns.Undoes(6)}, 3 10)");
            // What it makes is what it shows; opened, it is the same row without the bracket.
            Equal(host.Model.Open(P1Press), null); host.Rest(); Equal(host.Row, $"3 10, 4 6, 3 7, 3 9, 4 {StepTurns.Undoes(6)}, 3 10"); Equal(host.Model.Back(P1Press), null); host.Rest(); Equal(host.Model.Make(P1Press), null); host.Rest(); Equal((host.State, host.Row), (1, "")); Check(host.Made.Count >= 6, "it made too little");
            // The last step out of "there" takes the bracket away.
            host = new P1Bench(mode); host.Keeps(5, 7); host.Model.There(host.Id(0), P1Press); host.Rest(); Equal(host.Model.TakeOut(host.Id(0), P1Press), null); host.Rest(); Equal(host.Row, "3 7");
            // A macro in it, with Jumble on by its turns.
            host = new P1Bench(mode); host.Model.Add(new("", RowStepKind.Macro, """{"record":"macro/cycle","version":1}""", "cycle", 3) { Macro = "macro/cycle" }, P1Press); host.Rest(); host.Keeps(7); Equal(host.Model.There(host.Id(0), P1Press), null); host.Rest(); Equal(host.Row, "(cycle | 3 7 | cycle inverted)"); Equal(host.Model.Make(P1Press), null); host.Rest(); Equal(host.State, 1);
            if (mode == SolveCrossing.JumbleOff) Sequence(host.Made.ToArray(), new[] { "1", "-4", "3" }.Concat(P1Bench.Letters("3 7")).Concat(new[] { "-3", "4", "-1" }).ToArray()); else Equal(host.Made.Count, 7);
        }
    }

    private static void P1Older()
    {
        P1Bench Opens(int[][] there, int[][] act, int[][] back)
        {
            var host = new P1Bench(); host.Phases = new[] { there, act, back }.Select(phase => phase.Select(part => P1Bench.Part(part)).ToList()).ToArray(); host.Opening = "o2"; host.Model.Take(host.Receipt()); host.Frames(3);
            return host;
        }
        int[] a = StepTurns.Letters(3, 5)!.ToArray(), b = StepTurns.Letters(4, 10)!.ToArray(), c = StepTurns.Letters(5, 7)!.ToArray();
        Equal(Opens(new[] { a, b }, new[] { c }, new[] { StepTurns.Back(b).ToArray(), StepTurns.Back(a).ToArray() }).Row, "(3 5, 4 10 | 5 7 | 4 10, 3 2)", "back undoes there");
        P1Bench other = Opens(new[] { a, b }, new[] { c }, new[] { c }); Equal(other.Row, "3 5, 4 10, 5 7, 5 7", "back is something else"); other.Keeps(1); Equal(other.Row, "3 5, 4 10, 5 7, 5 7, 3 1", "a new step stands at the end"); Equal(other.Model.TakeOut(other.Id(1), P1Press), null); other.Rest(); Equal(other.Row, "3 5, 5 7, 5 7, 3 1"); Equal(other.Phases[0].Count + other.Phases[2].Count, 0);
        P1Bench open = Opens(new[] { a }, new[] { c }, Array.Empty<int[]>()); Equal(open.Row, "3 5, 5 7", "back is empty"); open.Keeps(1); Equal(open.Row, "3 5, 5 7, 3 1");
        // Several turns that were typed as one word are steps of their own.
        P1Bench typed = Opens(Array.Empty<int[]>(), new[] { new[] { 7, 9, -7 } }, Array.Empty<int[]>()); Equal(typed.Model.Row.Steps.Count, 3); Equal(typed.Model.TakeOut(typed.Id(1), P1Press), null); typed.Rest(); Equal(typed.Record, " | 7,-7 | ");
        // One that does not read says why, and no press changes it.
        var unread = new P1Bench { Unread = "the record does not read" }; unread.Opening = "o2"; unread.Model.Take(unread.Receipt()); unread.Frames(3); Equal(unread.Put(3, 5), "the record does not read"); Equal(unread.Model.Empty(P1Press), "the record does not read"); Equal(unread.Sent.Count, 0);
    }

    // What never happens: a row whose beginning was made keeps the steps that were made.
    private static void P1Beginning()
    {
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
        {
            int one = mode == SolveCrossing.JumbleOn ? 1 : P1Bench.Letters("3 5").Length;
            for (int late = 0; late < 3; late++)
            {
                int wait = late; var host = new P1Bench(mode); host.Keeps(5, 7, 5); (host.Late, host.LatePreview) = (() => wait, () => wait); var seen = new List<string>(); host.Model.Changed += () => { if (host.State > 0) seen.Add(host.Row); };
                Equal(host.Model.Make(P1Press, one), null); host.Rest(); Equal((host.State, host.Row, host.Made.Count), (1, "3 7, 3 5", one), mode); Equal(host.Model.CanBackHere, false, "the way back brings the steps that were made"); Check(seen.Count > 0 && seen.All(row => row == "3 7, 3 5"), "the row showed a step that was made: " + string.Join("; ", seen.Distinct()));
                Equal(host.Model.Make(P1Press), null); host.Rest(); Equal((host.State, host.Row), (2, ""));
            }
            // A beginning that is let go while it waits is not the row's picture: the whole stands again, and the next Enter makes all of it or nothing.
            for (int late = 0; late < 3; late++)
                for (int after = 0; after < 6; after++)
                    foreach (bool queued in new[] { false, true })
                    {
                        int wait = late; var let = new P1Bench(mode); let.Keeps(5, 7, 5); int all = (mode == SolveCrossing.JumbleOn ? 3 : P1Bench.Letters("3 5").Length * 2 + P1Bench.Letters("3 7").Length); (let.LatePreview, let.Unseen) = (() => wait, 3);
                        Equal(let.Model.Make(P1Press, one), null); let.Frames(Math.Min(after, late + 2)); if (queued) Equal(let.Model.Make(P1Press), null); string when = $"{mode}, {late} late, let go after {after}, queued {queued}";
                        Equal(let.Model.Drop(), true, when); if (after % 2 == 0) Equal(let.Model.Make(P1Press), StepsModel.NotShown, when); Equal(let.State, 0, when); let.Rest(); let.Frames(8); Equal((let.State, let.Row, let.Stands), (0, "3 5, 3 7, 3 5", true), when + ": the whole row does not stand again");
                        Equal(let.Model.Make(P1Press), null, when); let.Rest(); Equal((let.State, let.Row, let.Made.Count), (1, "", all), when + ": the next Enter makes the beginning and the rest is lost");
                    }
            // Inside a macro, and inside the bracket: what is left are single turns and ordinary steps.
            var cut = new P1Bench(mode); cut.Model.Add(new("", RowStepKind.Macro, """{"record":"macro/cycle","version":1}""", "cycle", 3) { Macro = "macro/cycle" }, P1Press); cut.Rest(); cut.Keeps(7); cut.Model.There(cut.Id(0), P1Press); cut.Rest(); Equal(cut.Model.Make(P1Press, 2), null); cut.Rest(); Equal((cut.State, cut.Row), (1, "1 5, 3 7, cycle inverted".Replace("1 5", TurnRing.Argument(1, StepTurns.Turn(new[] { 3 })!.Value.Item))));
            // The whole of it is no beginning, and neither is nothing.
            var whole = new P1Bench(mode); whole.Keeps(5, 7); Equal(whole.Model.Make(P1Press, 0), StepsModel.AllOfIt); Equal(whole.Model.Make(P1Press, 99), null); whole.Rest(); Equal((whole.State, whole.Row), (1, "")); whole.Keeps(5); whole.Put(3, 7); whole.Frames(3); Equal(whole.Model.Make(P1Press, 1), StepsModel.LooseFirst);
            // It was refused: the row is as it was.
            var refused = new P1Bench(mode); refused.Keeps(5, 7); refused.Refuses = row => row is PreviewWords.CommitRow or "jumble.word.commit" ? "the disk is full" : null; refused.Model.Make(P1Press, 1); refused.Rest(); Equal((refused.State, refused.Row), (0, "3 5, 3 7"));
            refused.Refuses = _ => null; Equal(refused.Model.Make(P1Press), null); refused.Rest(); Equal((refused.State, refused.Row), (1, "")); Equal(refused.Made.Count, mode == SolveCrossing.JumbleOn ? 2 : P1Bench.Letters("3 5").Length + P1Bench.Letters("3 7").Length, "only the beginning that was refused before");
        }
        // The record says what is made before it is, and nothing of the row is written after it.
        var told = new P1Bench(); told.Keeps(5, 7); told.Sent.Clear(); Equal(told.Model.Make(P1Press, 1), null); told.Rest();
        Sequence(told.Sent.Where(row => !row.StartsWith(PreviewWords.BuildRow, StringComparison.Ordinal) && !row.StartsWith(SolveMix.CancelRow, StringComparison.Ordinal)).Select(row => row.Split(' ')[0]).ToArray(), new[] { StepsModel.EditRow, PreviewWords.CommitRow });
        Equal(told.Model.MakesPart, false); Equal(told.Model.Make(P1Press), null); told.Rest(); Sequence(told.Parts, new[] { true, false }, "whether only the first turns were made");
        // It cannot be said: nothing is made, and the row stands.
        foreach (string not in new[] { "the steps changed after this row was read", "?" })
        {
            var unsaid = new P1Bench(); unsaid.Keeps(5, 7); unsaid.Refuses = row => row == StepsModel.EditRow ? not : null; unsaid.Model.Make(P1Press, 1); unsaid.Rest(); Equal((unsaid.State, unsaid.Row, unsaid.Model.Busy), (0, "3 5, 3 7", false), not);
            unsaid.Refuses = _ => null; unsaid.Frames(4); Equal(unsaid.Model.Make(P1Press), null, not); unsaid.Rest(); Equal((unsaid.State, unsaid.Row), (1, ""), not);
        }
        // A row whose steps the host does not list has a beginning, too.
        var wide = new P1Bench(); for (int n = 0; n < 3; n++) { wide.Model.Add(new("", RowStepKind.Macro, """{"record":"macro/long","version":1}""", "long", 2000) { Macro = "macro/long" }, P1Press); wide.Rest(); }
        Equal(wide.Model.Make(P1Press, 4500), null); wide.Rest(); Equal((wide.State, wide.Made.Count, wide.Model.Row.Steps.Sum(step => step.Turns)), (1, 4500, 1500));
        // Somebody writes the row while its beginning waits, and while it is made: what they wrote is not written over.
        foreach (var (when, frames, state, row, says) in new[] { ("its picture is due", 3, 0, "3 5, 3 7, 4 1", StepsModel.Other), ("it is being said", 2, 0, "3 5, 3 7, 4 1", "the steps changed after this row was read"), ("it is being made", 8, 1, "3 7, 4 1", null) })
        {
            var host = new P1Bench(); host.Keeps(5, 7); if (says == StepsModel.Other) host.Unseen = 4; else host.Late = () => 6;
            Equal(host.Model.Make(P1Press, 1), null); host.Frames(frames); host.Phases[1].Add(P1Bench.Part(new[] { 9 })); host.Workspace++; host.Model.Take(host.Receipt("operation.phase.edit")); host.Rest(); host.Frames(8);
            Equal((host.State, host.Row), (state, row), when); if (says != null) Check(host.Said.Any(words => words.EndsWith(says, StringComparison.Ordinal)), $"{when}: it does not say so: " + string.Join("; ", host.Said));
        }
        // The same at every frame up to the one that shows the beginning, also where the row cannot be read just then.
        int early = 0;
        foreach (string? dark in new[] { null, "the record does not read" })
            for (int frame = 0; frame < 9; frame++)
            {
                var host = new P1Bench(); host.Keeps(5, 7); host.Unseen = 4; Equal(host.Model.Make(P1Press, 1), null); host.Frames(frame); if (host.State == 1) continue;
                early++; host.Unread = dark; host.Phases[1].Insert(0, P1Bench.Part(new[] { 9 })); host.Workspace++; host.Model.Take(host.Receipt("operation.phase.edit")); host.Frames(12);
                Equal(host.State, 0, $"changed at frame {frame}, {dark}: the beginning of another row is made"); host.Unread = null; host.Workspace++; host.Model.Take(host.Receipt("layout.set")); host.Rest(); host.Frames(8); Equal((host.State, host.Row), (0, "4 1, 3 5, 3 7"));
            }
        Check(early >= 8, "the change came too late: " + early);
    }

    // Test 8.
    private static void P1Jumble()
    {
        var host = new P1Bench(SolveCrossing.JumbleOn); host.Keeps(40, 12, 5); Equal(host.Row, "3 40, 3 12, 3 5"); Equal(host.Workspace, 0, "the record holds a turn of Jumble");
        Equal(host.Model.Move(host.Id(2), -1, P1Press), null); Equal(host.Row, "3 40, 3 5, 3 12"); Equal(host.Model.TakeOut(host.Id(0), P1Press), null); Equal(host.Row, "3 5, 3 12"); Equal(host.Model.CanBackHere, true);
        foreach (string row in new[] { "3 40, 3 5, 3 12", "3 40, 3 12, 3 5", "3 40, 3 12", "3 40" }) { Equal(host.Model.Back(P1Press), null); Equal(host.Row, row); }
        Equal(host.Model.Forward(P1Press), null); Equal(host.Row, "3 40, 3 12"); host.Keeps(9); Equal(host.Model.CanForwardHere, false, "a new step ends the way forward");
        host.Rest(); Equal(host.Model.Make(P1Press), null); host.Rest(); Sequence(host.Made.ToArray(), new[] { "3 40", "3 12", "3 9" }); Equal((host.Row, host.Model.CanBackHere, host.Model.CanLast), ("", false, true));
        Equal(host.Model.Last(P1Press), null); host.Rest(); Equal(host.Row, "3 40, 3 12, 3 9"); Equal(host.Model.Last(P1Press), StepsModel.RowStands);
        // Enter with a loose step at the end makes it, too, and the row of before has it.
        host.Put(3, 20); host.Frames(3); Equal(host.Model.Make(P1Press), null); host.Rest(); Equal((host.State, host.Made[^1], host.Row), (2, "3 20", "")); host.Model.Last(P1Press); Equal(host.Row, "3 40, 3 12, 3 9, 3 20");
        // Gone after a crossing and in another solve; another turn of the puzzle leaves them.
        host.Other(() => host.State++); Equal(host.Row, "3 40, 3 12, 3 9, 3 20"); host.Other(() => { host.State++; host.Mode = SolveCrossing.JumbleOff; }, SolveCrossing.OffRow); host.Frames(2); Equal((host.Row, host.Model.CanBackHere, host.Model.CanLast), ("", false, false)); host.Other(() => { host.State++; host.Mode = SolveCrossing.JumbleOn; }, SolveCrossing.OnRow); Equal((host.Row, host.Model.CanLast), ("", false));
        host.Keeps(40); host.Other(() => host.Opening = "o2"); Equal((host.Row, host.Model.CanBackHere, host.Model.CanLast), ("", false, false));
        // A macro goes in by its turns, however many pages they have.
        Equal(host.Model.Add(new("", RowStepKind.Macro, """{"record":"macro/long","version":1}""", "long", 2000) { Macro = "macro/long" }, P1Press), null); host.Rest(); int made = host.Made.Count; Equal(host.Model.Make(P1Press), null); host.Rest(); Equal(host.Made.Count - made, 2000);
    }

    // What never happens: a preview of steps that are in the row no more stands there to be made.
    private static void P1NoOldPreview()
    {
        foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
            for (int late = 0; late < 4; late++)
            {
                int wait = late; var host = new P1Bench(mode) { LatePreview = () => wait }; host.Keeps(5); Check(host.Stands, "the row does not stand there");
                host.Model.TakeOut(host.Id(0), P1Press); host.Rest(); host.Frames(6); Equal((host.Row, host.Stands), ("", false), $"{mode}, {late} late");
                // The last step goes while its picture is still worked out.
                host.Put(3, 5); host.Frames(2); host.Model.Keep(P1Press); host.Model.Empty(P1Press); host.Rest(); host.Frames(6); Equal((host.Row, host.Stands), ("", false), $"{mode}, {late} late, at once");
                host.Keeps(5); host.Model.Back(P1Press); host.Rest(); host.Frames(6); Equal((host.Row, host.Stands), ("", false), $"{mode}, {late} late, back");
                // A preview of somebody else is theirs.
                host.Replaced(); host.Frames(3); host.Put(3, 5); host.Frames(3); host.Model.Drop(); host.Frames(3); Equal(host.Stands, true);
                host = new P1Bench(mode) { LatePreview = () => wait }; host.Keeps(5); host.Replaced(); Equal(host.Model.Empty(P1Press), null); host.Rest(); host.Frames(3); Equal((host.Row, host.Stands), ("", true), "the preview of somebody else went with the row");
            }
    }

    private sealed class P1Stops : ICapStops { public IReadOnlyList<CapStop>? Stops(int cap, int grip, ulong revision) => new[] { new CapStop(5, 120), new CapStop(2, 240), new CapStop(1, 180) }; }

    // Test 9.
    private static void P1HalfTurn()
    {
        foreach (var (hand, item, led) in new (double, ulong, double)[] { (178, 1, 180), (-178, 1, -180), (183, 1, 180), (-185, 1, -180), (118, 5, 120), (-121, 2, -120), (239, 2, -120), (540, 1, 180), (-540, 1, -180) })
        {
            var drag = new CapDrag(new P1Stops()); drag.Press(3, 0, 9, 0); for (int i = 1; i <= 20; i++) drag.Move(hand * i / 20, 9);
            CapDrop drop = drag.Release(9)!; Equal((drop.Stop.Item, drop.Stop.Degrees), (item, led), $"led by {hand}");
            var host = new P1Bench(); Equal(((IStepsHost)host.Model).Lead(StepTurns.Of(drop.Cap, (int)drop.Stop.Item), P1Press, drop.Stop.Degrees), null); Equal(host.Model.Shadow!.Degrees, led);
        }
        // By a key it is always the same one, whatever was led before.
        var keys = new P1Bench(); keys.Model.Lead(StepTurns.Of(3, 1), P1Press, -180); keys.Model.Drop(); keys.Put(3, 1); Equal(TurnWay.Degrees(180, keys.Model.Shadow!.Degrees), 180.0); Equal(TurnWay.Degrees(-180, 0), 180.0);
        Equal((TurnWay.Steps(1), TurnWay.Steps(3), TurnWay.Steps(0), TurnWay.Steps(1200)), ((true, null), (false, "3 steps"), (false, null), (false, "1,200 steps")));
    }

    private static void P1Words()
    {
        string[] says = typeof(StepsModel).GetFields().Where(field => field.IsLiteral && field.FieldType == typeof(string)).Select(field => (string)field.GetRawConstantValue()!).Where(words => words.Contains(' ')).ToArray();
        Check(says.Length >= 20, "the row's words are elsewhere now");
        string[] gone = { "draft", "direct", "phase", "protection", "prepare", "core", "cleanup", "better", "best", "good", "recommended", "next", "safe" };
        foreach (string words in says) Equal(words.ToLowerInvariant().Split(' ', ',', ';', '.').FirstOrDefault(gone.Contains), null, words);
    }

    // Test 7, and the key that is held.
    private static void P1Keys()
    {
        foreach (InputPlace place in Enum.GetValues<InputPlace>())
            foreach (bool echo in new[] { false, true })
            {
                bool takes = place == InputPlace.View && !echo;
                Equal(StepKeys.Of(place, echo, true, false, false, false), takes ? StepAct.Turn : StepAct.None, $"a turn key, {place}, {echo}"); Equal(StepKeys.Of(place, echo, false, false, false, true), takes ? StepAct.Make : StepAct.None, $"Enter, {place}, {echo}");
                Equal(StepKeys.Of(place, echo, false, false, true, false), takes ? StepAct.Keep : StepAct.None, $"the plus, {place}, {echo}");
                // While a seat key is held its turns stand on other keys, and one of them types a plus on some layouts.
                Equal(StepKeys.Of(place, echo, true, true, true, false), takes ? StepAct.Turn : StepAct.None); Equal(StepKeys.Of(place, echo, false, true, true, false), StepAct.None);
            }
    }

    // ----- the seven grips -----

    private static double[] P1Plus(double[] a, double[] b, double of = 1) => a.Zip(b, (x, y) => x + of * y).ToArray();
    private static double P1Dot(double[] a, double[] b) => a.Zip(b, (x, y) => x * y).Sum();
    private static double[] P1Unit(double[] a) { double length = Math.Sqrt(P1Dot(a, a)); return a.Select(x => x / length).ToArray(); }

    // The eleven turns of a cell from its corners alone: a third turn goes round the three that it does not leave, a half turn turns two
    // edges that face each other over. To: where each corner goes.
    private static (TurnShape Shape, int[] To)[] P1Turns(IReadOnlyList<double[]> corners)
    {
        var turns = new List<(TurnShape, int[])>();
        for (int still = 0; still < 4; still++)
            for (int way = 0; way < 2; way++)
            {
                int[] round = Enumerable.Range(0, 4).Where(i => i != still).ToArray(); if (way == 1) Array.Reverse(round);
                double[] middle = round.Select(i => corners[i]).Aggregate((a, b) => P1Plus(a, b)).Select(x => x / 3).ToArray();
                double[] u = P1Unit(P1Plus(corners[round[0]], middle, -1)), v = P1Plus(corners[round[1]], middle, -1); v = P1Unit(P1Plus(v, u, -P1Dot(u, v)));
                int[] to = { 0, 1, 2, 3 }; for (int i = 0; i < 3; i++) to[round[i]] = round[(i + 1) % 3];
                turns.Add((new(0, u, v, Math.PI * 2 / 3), to));
            }
        foreach (int[] pair in new[] { new[] { 0, 1, 2, 3 }, new[] { 0, 2, 1, 3 }, new[] { 0, 3, 1, 2 } })
        {
            int[] to = { 0, 1, 2, 3 }; (to[pair[0]], to[pair[1]], to[pair[2]], to[pair[3]]) = (pair[1], pair[0], pair[3], pair[2]);
            turns.Add((new(0, P1Unit(P1Plus(corners[pair[0]], corners[pair[1]], -1)), P1Unit(P1Plus(corners[pair[2]], corners[pair[3]], -1)), Math.PI), to));
        }
        return turns.Select((turn, i) => (turn.Item1 with { Item = i + 1 }, turn.Item2)).ToArray();
    }

    // A view straight on from a direction of its own: two axes of the screen in the cell's own space, in pixels.
    private static Func<double[], (double X, double Y)> P1Look(Random random, IReadOnlyList<double[]> corners)
    {
        double[] normal = P1Unit(corners.Aggregate((a, b) => P1Plus(a, b)));
        double[] Any(params double[][] off) { var at = Enumerable.Range(0, 4).Select(_ => random.NextDouble() - .5).ToArray(); foreach (double[] one in off) at = P1Plus(at, one, -P1Dot(at, one)); return P1Unit(at); }
        double[] x = Any(normal), y = Any(normal, x); double size = Math.Sqrt(P1Dot(P1Plus(corners[0], corners[1], -1), P1Plus(corners[0], corners[1], -1)));
        return point => (500 + 200 * P1Dot(point, x) / size, 400 + 200 * P1Dot(point, y) / size);
    }

    private static IReadOnlyList<double[]> P1Corners(int cell) => CapGripPlaces.CornersOf(CoreModel, cell).Select(slot => CoreModel.Home(slot, 1)).ToArray();

    private static void P1Grips()
    {
        var random = new Random(11); int thirds = 0, halves = 0;
        foreach (int cell in new[] { 0, 57, 311, 599 })
        {
            IReadOnlyList<double[]> corners = P1Corners(cell); var turns = P1Turns(corners);
            foreach (var (shape, to) in turns) Sequence(CapGripPlaces.Goes(corners, shape)!, to, $"cell {cell}: where turn {shape.Item} takes the corners");
            for (int view = 0; view < 40; view++)
            {
                var look = P1Look(random, corners); var drawn = corners.Select(look).ToArray();
                IReadOnlyList<GripPlace> grips = CapGripPlaces.Of(corners, drawn.Select(at => ((double, double)?)at).ToArray(), turns.Select(turn => turn.Shape).ToArray());
                Sequence(grips.Select(grip => grip.Grip), Enumerable.Range(0, CapDrag.Grips), "the grips"); Sequence(grips.SelectMany(grip => grip.Stops).Select(stop => stop.Item).Order(), Enumerable.Range(1, 11), "a turn has no stop, or two");
                foreach (GripPlace grip in grips)
                    foreach (GripStop stop in grip.Stops)
                    {
                        var (shape, to) = turns[stop.Item - 1]; int from = Enumerable.Range(0, 4).First(i => to[i] != i);
                        if (grip.Grip < CapDrag.Corners) { thirds++; Equal(to[grip.Grip], grip.Grip, "the corner of a third turn moves"); Equal((grip.X, grip.Y), (drawn[grip.Grip].X, drawn[grip.Grip].Y)); Equal(Math.Round(stop.Degrees, 6), 120.0 * stop.Sense); }
                        else { halves++; Equal(Math.Round(Math.Abs(stop.Degrees), 6), 180.0); }
                        // The turn a little on: what moves goes round the middle of its round the way that the stop says.
                        int[] round = to[to[from]] == from ? new[] { from, to[from] } : new[] { from, to[from], to[to[from]] };
                        double[] middle = round.Select(i => corners[i]).Aggregate((a, b) => P1Plus(a, b)).Select(x => x / round.Length).ToArray();
                        var (mx, my) = look(middle); var (ax, ay) = drawn[from]; var (bx, by) = look(CapGripPlaces.Turned(corners[from], shape, .05)); double cross = (ax - mx) * (by - my) - (ay - my) * (bx - mx);
                        if (Math.Abs(cross) > 1) Equal(Math.Sign(cross), stop.Sense, $"cell {cell}, view {view}: turn {stop.Item} goes round the other way");
                    }
            }
        }
        Equal((thirds, halves), (4 * 40 * 8, 4 * 40 * 3));
    }

    private static void P1NoGrips()
    {
        IReadOnlyList<double[]> corners = P1Corners(57); var turns = P1Turns(corners).Select(turn => turn.Shape).ToArray(); var drawn = corners.Select(P1Look(new Random(3), corners)).Select(at => ((double X, double Y)?)at).ToArray();
        Equal(CapGripPlaces.Of(corners, drawn.Select((at, i) => i == 2 ? null : at).ToArray(), turns).Count, 0, "a corner that no view shows");
        Equal(CapGripPlaces.Of(corners, drawn.Select(at => ((double, double)?)(at!.Value.X / 10, at.Value.Y / 10)).ToArray(), turns).Count, 0, "a cap as small as a finger");
        // With Jumble on a cap has 59 turns. The ones that take no corner to a corner are on no grip, and nor is one that the host refuses.
        Equal(CapGripPlaces.Goes(corners, turns[0] with { Angle = 1.1 }), null); Equal(CapGripPlaces.Of(corners, drawn, turns.Select(turn => turn with { Angle = turn.Angle / 2 }).ToArray()).Count, 0);
        IReadOnlyList<GripPlace> some = CapGripPlaces.Of(corners, drawn, turns.Skip(1).ToArray()); Equal(some.SelectMany(grip => grip.Stops).Count(), 10); Check(some.All(grip => grip.Stops.All(stop => stop.Item != 1)), "a turn that a lock refuses has a stop");
    }

    private static void P1LedGrip()
    {
        IReadOnlyList<double[]> corners = P1Corners(57); var turns = P1Turns(corners); var random = new Random(5);
        for (int view = 0; view < 12; view++)
            foreach (GripPlace grip in CapGripPlaces.Of(corners, corners.Select(P1Look(random, corners)).Select(at => ((double, double)?)at).ToArray(), turns.Select(turn => turn.Shape).ToArray()))
                foreach (GripStop stop in grip.Stops)
                    foreach (double hand in grip.Stops.Count == 1 ? new[] { 176.0, -176 } : new[] { stop.Degrees + 4 })
                    {
                        var drag = new CapDrag(new P1Now(grip.Stops)); drag.Press(57, grip.Grip, 4, 33); for (int i = 1; i <= 10; i++) drag.Move(33 + hand * i / 10, 4);
                        // Under the hand stands the turn that it goes to, in the turn's own sense, and that is the one that comes of it.
                        var led = CapGripPlaces.Led(grip, drag.Turned)!.Value; Equal(led.Item, stop.Item, "another turn stands under the hand"); Check(led.Done is > .95 and <= 1, "how much of it is done: " + led.Done);
                        Equal(Math.Round(led.Degrees, 6), stop.Degrees is > 179 or < -179 ? 180.0 * Math.Sign(hand) * stop.Sense : 120, "the hand's way in the turn's own sense");
                        CapDrop drop = drag.Release(4)!; Equal(((int)drop.Stop.Item, Math.Round(drop.Stop.Degrees * stop.Sense, 6)), (stop.Item, Math.Round(led.Degrees, 6)), "another turn arrives than the one that was led");
                    }
        Equal(CapGripPlaces.Led(new GripPlace(0, 0, 0, new GripStop[] { new(5, 120, 1) }), -60), null, "a way that no turn goes"); Equal(CapGripPlaces.Led(new GripPlace(0, 0, 0, new GripStop[] { new(5, 120, 1) }), 0), null);
        Equal(CapGripPlaces.Led(new GripPlace(0, 0, 0, new GripStop[] { new(5, 120, 1) }), 60)!.Value.Done, .5);
    }

    private sealed class P1Now(IReadOnlyList<GripStop> stops) : ICapStops { public IReadOnlyList<CapStop>? Stops(int cap, int grip, ulong revision) => stops.Select(stop => new CapStop((ulong)stop.Item, stop.Degrees)).ToArray(); }

    private static void P1PressedGrip()
    {
        var corner = new GripPlace(1, 0, 0, new GripStop[] { new(9, 120, 1), new(3, -120, -1) }); var edge = new GripPlace(4, 0, 0, new GripStop[] { new(1, 180, 1) });
        Equal((CapGripPlaces.Pressed(corner, null, false), CapGripPlaces.Pressed(corner, null, true)), (9, 3)); Equal((CapGripPlaces.Pressed(edge, null, false), CapGripPlaces.Pressed(edge, null, true)), (1, 1));
        // The loose step once more is the yes to it, whichever way it goes round; another grip's step is not.
        Equal((CapGripPlaces.Pressed(corner, 3, false), CapGripPlaces.Pressed(corner, 9, true), CapGripPlaces.Pressed(corner, 1, false)), (3, 3, 9));
    }

    // ----- the part -----

    private static PartLine P1Line(P1Bench host, string key, string? menu = null) => StepLines.Of(host.Model.Row, host.Model.State, menu).First(line => line.Key == key);

    private static void P1Lines()
    {
        var host = new P1Bench(); Equal(StepLines.Of(host.Model.Row, host.Model.State, null).Single().Key, "none");
        host.Keeps(1, 2, 4); string[] ids = host.Model.Row.Steps.Select(step => step.Id).ToArray(); string[] words = host.Model.Row.Steps.Select(step => step.Word).ToArray();
        string[] Keys(string? menu = null) => StepLines.Of(host.Model.Row, host.Model.State, menu).Select(line => line.Key).ToArray();
        Sequence(Keys(), ids); Sequence(Keys(ids[0]), new[] { ids[0], ids[0] + "/there", ids[0] + "/down", ids[0] + "/out", ids[1], ids[2] }); Sequence(Keys(ids[2]), new[] { ids[0], ids[1], ids[2], ids[2] + "/there", ids[2] + "/up", ids[2] + "/out" });
        foreach (var (key, act) in new[] { ("Alt+Up", "up"), ("Alt+Down", "down"), ("Delete", "out"), ("Plus", "keep"), ("Enter", null), ("Left", null) }) Equal(StepLines.Act(key), act, key);
        void Do(string key, string act, string? menu = null) { Equal(StepLines.Do(host.Model, P1Line(host, key, menu), act, P1Press), null, act); host.Rest(); }
        string[] Now() => host.Model.Row.Steps.Select(step => step.Word).ToArray();
        Do(ids[0], "down"); Sequence(Now(), new[] { words[1], words[0], words[2] }); ids = host.Model.Row.Steps.Select(step => step.Id).ToArray();
        Do(ids[2], "up"); Sequence(Now(), new[] { words[1], words[2], words[0] }); ids = host.Model.Row.Steps.Select(step => step.Id).ToArray();
        Do(ids[1], "out"); Sequence(Now(), new[] { words[1], words[0] });
        // The loose step has its two signs, and a step takes its place by the menu.
        host.Put(9, 4); host.Frames(3); ids = host.Model.Row.Steps.Select(step => step.Id).ToArray(); Check(Keys(ids[0]).Contains(ids[0] + "/replace"), "nothing puts the loose step in a step's place");
        Do(ids[0], "replace", ids[0]); Sequence(Now(), new[] { "9 4", words[0] }); Equal(host.Model.Row.Loose, null);
        host.Put(8, 4); host.Frames(3); Do("loose", "keep"); Equal(Now().Length, 3); host.Put(7, 4); host.Frames(3); Do("loose", "drop"); Equal((Now().Length, host.Model.Row.Loose), (3, null)); Equal(StepLines.Do(host.Model, P1Line(host, host.Model.Row.Steps[0].Id), "drop", P1Press), StepsModel.NoLoose);
        // The bracket: its two lists, and "back", which has nothing to press.
        ids = host.Model.Row.Steps.Select(step => step.Id).ToArray(); Do(ids[0], "there", ids[0]); var lines = StepLines.Of(host.Model.Row, host.Model.State, null);
        Equal((lines[0].Key, lines[2].Key, lines[^1].Key, lines[^1].Stop), ("there", "act", "back", false)); Equal(StepLines.Do(host.Model, lines[^1], "out", P1Press), null); host.Rest(); Equal(StepLines.Of(host.Model.Row, host.Model.State, null).Count, lines.Count, "back was taken out alone");
        Do("there", "open"); Check(!host.Model.Row.Steps.Any(step => step.Kind == RowStepKind.Bracket), "the bracket is still there"); Equal(host.State, 0, "an edit of the row turned the puzzle");
    }

    private static void P1Dragged()
    {
        var host = new P1Bench(); host.Keeps(1, 2, 3, 4, 5); string[] ids = host.Model.Row.Steps.Select(step => step.Id).ToArray(); var lines = StepLines.Of(host.Model.Row, host.Model.State, null);
        Equal((StepLines.Dragged(lines, ids[0], ids[3]), StepLines.Dragged(lines, ids[4], ids[1]), StepLines.Dragged(lines, ids[2], ids[2]), StepLines.Dragged(lines, ids[2], null), StepLines.Dragged(lines, "none", ids[2])), (3, -3, null, null, null));
        // Three and three: what is dragged out of "there" goes nowhere in "act", which has as many.
        host.Keeps(6); string third = host.Model.Row.Steps[2].Id; host.Model.There(third, P1Press); host.Rest(); lines = StepLines.Of(host.Model.Row, host.Model.State, null);
        string[] steps = lines.Where(line => line.Of is StepOf).Select(line => line.Key).ToArray(); int there = lines.ToList().FindIndex(line => line.Key == "act") - 1; Equal(there, 3);
        Equal((StepLines.Dragged(lines, steps[0], steps[2]), StepLines.Dragged(lines, steps[0], steps[^1])), (2, null));
    }

    private static void P1Look()
    {
        var host = new P1Bench(); Equal(host.Model.Look(P1Press), StepsModel.Nothing); host.Keeps(1, 2); host.Frames(4); Check(host.Model.Preview != null, "the row has no picture");
        int sent = host.Sent.Count; Equal(host.Model.Look(P1Press), null); Equal(host.Sent.Count, sent, "a picture that stands is asked for again");
        host.Other(() => host.State++, "session.undo"); host.Rest(); host.Frames(4); host.Model.Look(P1Press); host.Frames(4); Check(host.Model.Preview != null, "the picture does not come back"); Equal(host.Model.Row.Steps.Count, 2);
    }

    // Found in the real window on 1 January 2027: the finder gives a row as a click and the ring marked nothing, so Enter had no entry; and
    // while the ring points at the turn that it put, the turn never counted as shown, so a second Enter would have been too early for ever.
    private static void P1Ring()
    {
        RadialMenu menu = TurnRing.Menu(17); (int Cap, int Item) Entry(int at) => TurnRing.Read(menu.Entries[at].Argument)!.Value;
        foreach (UserEvent asked in new[] { UserEvent.Click("command palette"), UserEvent.Click("context menu"), UserEvent.Key("KeyT") })
            foreach (int arrows in Enumerable.Range(0, menu.Entries.Count))
                foreach (string mode in new[] { SolveCrossing.JumbleOff, SolveCrossing.JumbleOn })
                {
                    var host = new P1Bench(mode); int at = TurnRing.First(asked, null); Equal(at, 0, asked.Input + " opens the ring, and Enter has no entry"); at = (at + arrows) % menu.Entries.Count;
                    host.Ring = Entry(at); host.Frames(3); Equal((host.Row, host.State, host.Model.HasLoose), ("", 0, false), "pointing put it");
                    var (cap, item) = Entry(at); Equal(host.Put(cap, item), null); at = TurnRing.First(UserEvent.Click("radial menu"), item); Equal(at, TurnRing.At(item), "the ring stands again on another entry than the one that was put");
                    host.Ring = Entry(at); host.Frames(3); Equal((host.Model.State, host.State), (ShadowState.Stands, 0), "the turn that the ring draws is not shown");
                    Equal(host.Put(cap, item), null, "the second Enter"); host.Ring = null; host.Rest(); Equal((host.State, host.Row), (1, ""));
                }
        // The button beside the piece is the pointer's: the ring marks nothing until the pointer does.
        Equal(TurnRing.First(UserEvent.Click(TurnRing.ByPointer), null), -1);
        // While the ring draws another turn, the loose step is not what the views show, and nothing says yes to it.
        var other = new P1Bench(); other.Put(17, 7); other.Ring = (17, 2); other.Frames(4); Equal((other.Model.State, other.Put(17, 7)), (ShadowState.Waits, StepsModel.Early), "a yes to a turn that no frame showed"); other.Ring = null; other.Frames(3); Equal((other.Model.State, other.State), (ShadowState.Stands, 0));
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Turns.cs"), "the ring's entry", "ShellAdapters.Steps.Put(turn.Cell, turn.Item, asked);", "Stand(seat, asked, turn.Item);", "_ring.OpenBeside(", "TurnRing.First(asked, item)");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Steps.cs"), "what the views draw", "StepTurns.Drawn(Pointed, shadow)", "if (!loose ||", "_drew = shadow.Edition;");
        Check(Repo(K2P4Shell + "ShellAdapters.Piece.cs").Contains($"UserEvent.Click(\"{TurnRing.ByPointer}\")", StringComparison.Ordinal), "the button beside the piece has another name");
    }

    // Found in the real window on 1 January 2027: every layout of the program opens the steps as a tab of the centre, and the part stood in the
    // drawer of its seat, since nothing had made that tab. Its look in a frame is app/Live/AdrP1Ui.cs.
    private static void P1Place()
    {
        Equal(Magic600.Shell.SolvingSteps.Pane, Parts.Steps); string shell = Repo(K2P4Shell + "ShellAdapters.cs"), start = Repo(K2P4Shell + "ShellChrome.cs");
        K2P4InOrder(shell[shell.IndexOf("public static void Place(", StringComparison.Ordinal)..], "the tab of the steps", "StepsRowView.Place(frame);", "Steps.Above = target;", "new SolvingSteps(frame.Model)");
        K2P4InOrder(start, "the order of the start", "ShellAdapters.Place(frame, registry);", "ShellParts.Bring(this);", "frame.SelectWorkspace(");
        K2P4InOrder(Repo(K2P4Shell + "ShellParts.cs"), "a part that is not made is heard of", "if (one.Make(chrome) is { } part) chrome.Frame.Put(part, one.Glyph);", "Safe.Report(");
    }

    // Found in the real window on 1 January 2027: the menu of a step, the bracket's Open and the loose step's + stood nearly black on black.
    private static void P1Inks()
    {
        var host = new P1Bench(); host.Keeps(1, 2, 3); string[] ids = host.Model.Row.Steps.Select(step => step.Id).ToArray(); host.Put(9, 4); host.Frames(3);
        var lines = StepLines.Of(host.Model.Row, host.Model.State, ids[1]).ToList(); host.Model.There(ids[1], P1Press); host.Rest(); lines.AddRange(StepLines.Of(host.Model.Row, host.Model.State, null));
        string[] inks = lines.SelectMany(line => line.Cells).Select(cell => cell.Ink).Append(PartCell.Press).Where(ink => ink != PartCell.Off).Distinct().ToArray(); Check(inks.Length > 2, string.Join(" ", inks));
        foreach (ThemeFamily theme in Themes())
        {
            var style = new PlainStyle(new TokenSet(Design, theme, Design.ShippedDensity, 1), null);
            foreach (string ink in inks) Check(Oklch.Contrast(style.Ink(Parts.Steps, ink), style.Ink(Parts.Steps, "ground.read")) >= 4.5, $"{theme.Id}: {ink} is not read");
        }
    }

    private static void P1KeyMaps()
    {
        CommandRegistry registry = K2KeysRegistry(); Keymap keys = Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry));
        foreach (string view in new[] { "global-view", "local-view" })
            Equal((keys.Resolve("Enter", new[] { view })?.Command, keys.Resolve("Plus", new[] { view })?.Command, keys.Resolve("F4", new[] { view })?.Command, keys.Resolve("J", new[] { view, Keymap.Global })?.Command), (PreviewWords.CommitRow, StepsModel.KeepRow, "script.bar", StepsModel.TurnRow), view);
        foreach (string row in new[] { "input.destination.set", "operation.phase.select" }) Check(keys.Bindings.All(key => key.Command != row), row + " has a key still"); Equal(keys.Bindings.Count(key => key.Command == StepsModel.KeepRow), 2);
        Equal((keys.Resolve("Ctrl+Enter", new[] { Keymap.Global })?.Command, keys.Resolve("Plus", new[] { Keymap.Global })), (PreviewWords.CommitRow, null));
        // What the solver reads of the rows has none of the words that the window gave up.
        registry.Relabel(Read("data/design/command-labels.json"));
        foreach (string row in new[] { StepsModel.TurnRow, StepsModel.KeepRow, StepsModel.EditRow, StepsModel.MacroRow, "input.destination.set", "operation.phase.select", "operation.check", JumbleTurnRow.Row })
            foreach (string words in new[] { registry.Commands[row].Label, registry.Commands[row].Help ?? "", Instead.Of(row) ?? "" }) Check(!System.Text.RegularExpressions.Regex.IsMatch(words, @"\b(draft|direct|prepare|core|cleanup|phase)\b", System.Text.RegularExpressions.RegexOptions.IgnoreCase), $"{row}: {words}");
    }

    // Named loss 1: a turn that was not seen first. The ways of the window to a turn are read in its source, where each goes to the steps.
    private static void P1OneWay()
    {
        K2P4InOrder(Repo(K2P4Shell + "Shell.cs"), "a turning key", "private void SendTurn(", "if (!key.Second && ShellAdapters.Steps.Takes && D02.ShellTurn.ItemOf(chord) is { } item)", "if (!key.Echo) AsPress(qpc, () => ShellAdapters.Steps.Key(chord, (int)item, key.OfClick));", "return;", "library.KeyPost(");
        K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "a held seat's key", "own.Turn is { Revision: null } first && ShellAdapters.Steps.Takes) ShellAdapters.Steps.Turn(", "ShellAdapters.CrossingTurn.CommitMenuTurn(");
        K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "Enter and the plus", "StepKeys.Of(Routes.Place(), echo, false, _liveSeats.Active,", "if (StepKey(name, key.Echo) is { } ofSteps)", "_ownKey?.Invoke(key, name, ofSteps);");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Crossing.cs"), "the radial of a held cap, and the record's Again", "if (ShellAdapters.Steps.Takes) ShellAdapters.Steps.Put(cap, item, asked); else CommitMenuTurn(", "ShellAdapters.Steps.Put(done.Letters[0].Cap, done.Letters[0].Item, asked);");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Turns.cs"), "the ring", "ShellAdapters.Steps.Put(turn.Cell, turn.Item, asked);"); Check(!Repo(K2P4Shell + "ShellAdapters.Turns.cs").Contains(".Send(", StringComparison.Ordinal), "the ring sends a turn itself");
        // Enter is asked for Local's own turn first, wherever a row of the key map or a waiting preview could take it.
        string chrome = Repo(K2P4Shell + "ShellChrome.cs"); K2P4InOrder(chrome[chrome.IndexOf("internal bool TakePreviewKey(", StringComparison.Ordinal)..], "Enter of Local's turn", "if (LocalHas(name)) return false;", "if (StepKey(name, key.Echo) is { } ofSteps)", "Frame.PreviewKey(name, PreviewRow)");
        K2P4InOrder(chrome[chrome.IndexOf("private bool TakesPress(", StringComparison.Ordinal)..], "Enter of Local's turn and the key map", "if (LocalHas(name)) return false;", "return Frame.Claims(name,");
        foreach (var (state, make) in SilentStates.Where(state => state.Name != "Jumble off"))
        {
            SilentWindow w = make(); bool busy = state is "Down held" or "check running" or "turn refused" or "the record stands" || state.StartsWith("turn clear", StringComparison.Ordinal);
            Equal(SliceKeys.HasEnter(w.Slice, w.Now, true), busy, "a row stands: " + state); Equal(SliceKeys.HasEnter(w.Slice, w.Now, false), busy || state != "a preview waits", "no row: " + state);
            Equal(SliceKeys.HasEnter(w.Slice, w.Now with { Local = false }, false), busy, "Global, no row: " + state); Equal(SliceKeys.HasEnter(w.Slice, w.Now with { Here = false }, false) || SliceKeys.HasEnter(w.Slice, w.Now with { Jumble = false }, false), false, state);
        }
        // Local's turn that is checked and clear still waits for Enter. A turn of the steps put after it is the one that Enter means: every way to the
        // steps takes Local's down first, whatever it has come to (found by the read of da13eac90: Enter made the older turn).
        foreach (var (state, make) in SilentStates.Where(state => state.Name.StartsWith("turn clear", StringComparison.Ordinal) || state.Name == "check running"))
        {
            SilentWindow w = make(); Check(SliceKeys.HasEnter(w.Slice, w.Now, true), "Enter is Local's: " + state); w.Slice.Drop(null); Check(!SliceKeys.HasEnter(w.Slice, w.Now, true), "Enter is the row's again: " + state);
        }
        string steps = Repo(K2P4Shell + "ShellAdapters.Steps.cs"); K2P4InOrder(steps[steps.IndexOf("public void Put(", StringComparison.Ordinal)..], "the steps take Local's turn down", "\n        D02.ShellSlice.Escape();", "model.Put(turn, asked)");
        // Esc takes what is not kept before the preview, and a close of the window names the steps that only it has.
        K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "Esc", "else if (ShellSlice.Escape()) { }", "else if (ShellAdapters.Steps.Escape()) { }", "_preview is { Pending: true }"); K2P4InOrder(Repo(K2P4Shell + "Shell.Input.cs"), "Esc before the preview", "EscOrder.BeforePreview(", "ShellAdapters.Steps.Loose)");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Draft.cs"), "a close", "Unentered => ShellAdapters.Steps.Unkept;");
        // The first turns leave the row with their commit: the line that says that the row still holds them stands for the others alone.
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Steps.cs"), "a part that is made", "TookPart = _model?.MakesPart == true", "_model?.Take(receipt);"); K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Draft.cs"), "what is said of a part", "if (!ShellAdapters.Steps.TookPart)");
    }
}
