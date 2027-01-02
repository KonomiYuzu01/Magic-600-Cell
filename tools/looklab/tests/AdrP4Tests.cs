using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// The round of the ADR changes, P4: the solver's own plan of the orbits. P4Host answers solve.plan and solve.plan.set as
// rust/c600-command/src/layer/plan.rs does; data/plan-answers.json has answers that the host itself gave.
internal static partial class Program
{
    static partial void AdrP4Tests(List<(string Name, Action Run)> tests) => tests.AddRange(new Action[]
    {
        AdrP4TheHostsOwnAnswersAreRead, AdrP4AReadingThatContradictsItselfIsRefused, AdrP4NextIsNeverAnotherThanTheFirstOpenOne,
        AdrP4NobodyGivesTheSolverAnOrder, AdrP4AnEarlierMomentCountsNothing, AdrP4WithJumbleOnThePlanGoesOn,
        AdrP4RandomMovesEndAsAPlainList, AdrP4TheKeysOfTheOrder, AdrP4TheOrderThatWasSeenIsTheOneThatChanges,
        AdrP4AToolThatIsGoneStaysTheSame, AdrP4BuffersGoAsAPair, AdrP4APressIsAllOrNothing, AdrP4ATextOfFiveHundred,
        AdrP4ACommitLeavesWhatIsTyped, AdrP4ATextStaysWithItsOrbitAndItsSolve, AdrP4APracticeCopyHasTextsOfItsOwn,
        AdrP4ATextThatWasNotTakenStays, AdrP4ATextWaitsForABusySession, AdrP4WhatIsTypedOnUnderASaveIsKept, AdrP4AWordThatWasNotSeenIsNotWrittenOver, AdrP4ThePlanIsReadAgainAfterAFailure,
        AdrP4TomorrowIsOneLineInBothPlaces, AdrP4ItReadsOnceAfterAChange,
        AdrP4WhatStandsInTheFieldIsWhatGoes, AdrP4ACancelUnderASaveIsNotUndoneByIt, AdrP4HalfALetterIsTheSignThatIsKept, AdrP4ACopyOfASolveGetsNothingOfIt, AdrP4NothingIsNextOnlyWhereThatMayBe, AdrP4AnOlderAnswerIsNoNewerOne,
    }.Concat(AdrP4WindowTests()).Select(test => (test.Method.Name, test)));

    private static JsonObject P4Recorded(string name) => JsonNode.Parse(Read("tests/data/plan-answers.json"))![name]!.DeepClone().AsObject();

    private sealed class P4Host : IPlanHost
    {
        public string Opening = "o1", Session = "solve", Mode = "jumble_off", Solve = "plan/1";
        public int State, Workspace, Reads;
        // The plans of all solves, by session and record.
        private readonly Dictionary<(string, string), (long Version, JsonObject Value)> plans = new();
        public string? NoPrepare, NoPlan, Refuses;
        public bool Busy;
        // What happens while the keys on their way end, under a reading, and while a row runs.
        public Action? OnPrepare, Meanwhile, OnSend;
        public readonly List<string> Sent = new(), Said = new();
        public readonly int?[] Left = Enumerable.Repeat((int?)5, 35).ToArray();
        public readonly HashSet<string> Gone = new();
        public OrbitPlan Plan = null!;
        public Unsent Unsent { get; } = new();
        private long sequence;

        private JsonObject Revision => new() { ["session"] = Session, ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        private SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;
        public (long Version, JsonObject Value) Held => plans.TryGetValue((Session, Solve), out var held) ? held : (0, new JsonObject { ["order"] = new JsonArray(), ["tomorrow"] = null, ["told"] = null, ["orbits"] = new JsonObject() });
        public JsonNode? Of(int orbit, string field) => Held.Value["orbits"]![orbit.ToString(CultureInfo.InvariantCulture)]?[field];
        public int[] Order => Held.Value["order"]!.AsArray().Select(orbit => (int)orbit!).ToArray();

        public CommandReceipt Tell(string? row = null, string? refused = null)
        {
            var receipt = new K2MacHost().Receipt(refused == null ? CommandOutcome.Committed : CommandOutcome.Refused, refused) with { Sequence = ++sequence, Moment = Moment, Row = row };
            Plan.Take(receipt);
            return receipt;
        }
        public void Turn() { State++; Tell(); }
        public void Frames(int frames = 4) { for (int i = 0; i < frames; i++) Plan.Step(true, false); }
        public void Opens(string opening, string session, string solve) { (Opening, Session, Solve) = (opening, session, solve); Tell(); Frames(); }

        // An edit that did not come from this model.
        public void Writes(string edits) { Check(Edit(JsonNode.Parse(edits)!.AsArray()) == null, "the test's own edit is refused"); Workspace++; }

        private string? Edit(JsonArray edits)
        {
            if (edits.Count is 0 or > 64) return "`plan` is a list of at most 64 edits";
            var (version, before) = Held; var plan = before.DeepClone().AsObject();
            foreach (JsonNode? one in edits)
            {
                var edit = one!.AsObject(); string set = (string)edit["set"]!; JsonNode? to = edit["to"]?.DeepClone(); bool of = set is "note" or "tool" or "buffers" or "aside";
                if (edit.Count != (of ? 3 : 2) || edit.ContainsKey("orbit") != of) return "an edit has its members";
                if (set is "note" or "tomorrow" && to != null && ((string)to!).EnumerateRunes().Count() > 500) return "at most 500 characters";
                if (set == "order" && to != null && to.AsArray().Select(orbit => (int)orbit!).GroupBy(orbit => orbit).Any(group => group.Count() > 1)) return "two places in this order";
                if (set == "buffers" && to != null && (to.AsArray().Count != 2 || to[0] == null && to[1] == null)) return "the buffers are a pair";
                if (!of) { plan[set] = set == "order" ? to ?? new JsonArray() : to; continue; }
                string orbit = ((int)edit["orbit"]!).ToString(CultureInfo.InvariantCulture);
                if (plan["orbits"]![orbit] is not JsonObject own) plan["orbits"]![orbit] = own = new JsonObject();
                own[set] = set == "aside" && to != null && !(bool)to ? null : to;
                if (own.All(field => field.Value == null)) plan["orbits"]!.AsObject().Remove(orbit);
            }
            if (JsonNode.DeepEquals(plan, before)) return "The plan says this already.";
            plans[(Session, Solve)] = (version + 1, plan);
            return null;
        }

        public JsonObject Value()
        {
            JsonNode? Tool(int orbit)
            {
                if (Of(orbit, "tool")?.DeepClone() is not JsonObject tool) return null;
                string name = (string?)tool["record"] ?? (string)tool["module"]!;
                tool["name"] = name.Split('/')[^1].Split('@')[0]; tool["missing"] = tool.ContainsKey("module") ? null : Gone.Contains(name);
                return tool;
            }
            JsonObject Said(int orbit) => new() { ["orbit"] = orbit, ["note"] = Of(orbit, "note")?.DeepClone(), ["tool"] = Tool(orbit), ["buffers"] = Of(orbit, "buffers")?.DeepClone() };
            int? left(int orbit) => Mode == "jumble_off" ? Left[orbit] : null;
            var tiles = new JsonArray();
            for (int orbit = 0; orbit < 35; orbit++)
            {
                JsonObject tile = Said(orbit);
                (tile["left"], tile["pieces"], tile["lock"], tile["aside"], tile["seconds"]) = (left(orbit), 120, orbit == 2 ? "partial" : "none", Of(orbit, "aside") != null, orbit * 60);
                tiles.Add(tile);
            }
            int? next = Mode != "jumble_off" ? null : Order.Where(orbit => Of(orbit, "aside") == null && Left[orbit] != 0).Select(orbit => (int?)orbit).FirstOrDefault();
            return new JsonObject { ["plan"] = new JsonObject { ["record"] = Solve, ["version"] = Held.Version }, ["order"] = Held.Value["order"]!.DeepClone(), ["tiles"] = tiles,
                ["next"] = next is { } at ? Said(at) : null, ["tomorrow"] = Held.Value["tomorrow"]?.DeepClone(), ["told"] = Held.Value["told"]?.DeepClone(), ["seconds_elsewhere"] = 30 };
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++;
            string answer = P4Envelope(request.Json, Opening, Revision, NoPlan == null ? Value() : null, NoPlan).ToJsonString();
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            return request.Read(answer, present);
        }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return NoPrepare; }

        public SentCall Send(string row, string args, string expect)
        {
            if (Busy) return new SentCall(SentState.NotSent, Why: Magic600.Chrome.Unsent.Busy) { Busy = true };
            Sent.Add(args); Check(row == "solve.plan.set", "another row than the plan's: " + row);
            Check((string)JsonNode.Parse(expect)!["opening"]! == Opening, "a row goes to another opening than it is for");
            Action? now = OnSend; OnSend = null; now?.Invoke();
            string? refused = Refuses ?? Edit(JsonNode.Parse(args)!["plan"]!.AsArray()); Refuses = null;
            if (refused == null) Workspace++;
            return new SentCall(SentState.Ended) { Receipt = Tell(row, refused) };
        }
        public void Say(string row, string why) => Said.Add(why);
    }

    private static JsonObject P4Envelope(string request, string opening, JsonNode revision, JsonNode? value, string? refused) => new()
    {
        ["version"] = 1, ["opening"] = opening, ["revision"] = revision, ["request"] = JsonNode.Parse(request), ["reading"] = null, ["value"] = value,
        ["refused"] = refused == null ? null : new JsonObject { ["code"] = "KN5:input.unknown", ["message"] = refused },
    };

    private static P4Host P4Open(string? edits = null, Action<P4Host>? as_ = null)
    {
        var host = new P4Host(); as_?.Invoke(host); if (edits != null) host.Writes(edits);
        host.Plan = new OrbitPlan(host); host.Tell(); host.Frames();
        Check(host.Plan.Shown != null, "the plan was not read: " + host.Plan.Note);
        return host;
    }

    // What the form makes of a value, or null where it refuses it.
    private static PlanReading? P4Reads(JsonNode value)
    {
        var host = new P4Host(); host.Plan = new OrbitPlan(host); SolveMoment at = host.Tell().Moment!;
        return PlanForm.Request.Read(P4Envelope(PlanForm.Request.Json, at.Opening, JsonNode.Parse(at.Revision())!, value.DeepClone(), null).ToJsonString(), at) is SolveTold<PlanReading> told ? told.Value : null;
    }

    private static void AdrP4TheHostsOwnAnswersAreRead()
    {
        PlanReading fresh = P4Reads(P4Recorded("fresh"))!, plan = P4Reads(P4Recorded("planned"))!, later = P4Reads(P4Recorded("locked"))!;
        Check(fresh is { Version: 0, Order.Count: 0, Next: null, Tomorrow: null, Told: null, SecondsElsewhere: null } && fresh.Tiles.All(tile => tile is { Left: 0, Finished: true, Seconds: null, Lock: OrbitLock.None }), "a new solve");
        Check(plan is { Record: "plan/0", Version: 1, Tomorrow: "the third ring", Told: false, Next.Orbit: 34 } && plan.Order.SequenceEqual([0, 34, 1, 2]), "the plan as it was written");
        Check(plan.Tiles[0] is { Aside: true, Left: 3, Pieces: 1200, Finished: false }, "put aside");
        Check(plan.Tiles[1] is { Buffers: { A: 536, B: 176045, Whole: true }, Tool: { Record: "macro/ring", Version: 1, Name: "ring", Missing: false } }, "a tool and two buffers");
        Check(plan.Tiles[2] is { Buffers: { A: null, B: not null, Whole: false }, Tool: { Record: "macro/gone", Version: 2, Missing: true } }, "one buffer, and a tool that is gone with the version that the plan names");
        Check(plan.Tiles[34].Tool is { Module: "rings@3", Name: "rings", Missing: null }, "nobody can say whether a module of the solver's own is there");
        Check(later.Tiles[34].Lock == OrbitLock.Whole && later.Tiles[1].Lock == OrbitLock.None, "the lock of an orbit");
    }

    private static void AdrP4AReadingThatContradictsItselfIsRefused()
    {
        void Refused(string what, Action<JsonObject> change) { JsonObject value = P4Recorded("planned"); change(value); Check(P4Reads(value) == null, "it was read although " + what); }
        static JsonObject Tile(JsonObject of, int orbit) => of["tiles"]![orbit]!.AsObject();
        Refused("a tile is missing", value => value["tiles"]!.AsArray().RemoveAt(34));
        Refused("a tile stands twice", value => Tile(value, 5)["orbit"] = 4);
        Refused("more is left than there is", value => Tile(value, 5)["left"] = 1_000_000);
        Refused("less than nothing is left", value => Tile(value, 5)["left"] = -1);
        Refused("an orbit has two places", value => value["order"]!.AsArray().Add(34));
        Refused("there is no such orbit", value => value["order"]!.AsArray().Add(35));
        Refused("a lock is no lock", value => Tile(value, 5)["lock"] = "half");
        Refused("the two buffers are one place", value => Tile(value, 5)["buffers"] = new JsonArray(7, 7));
        Refused("a macro may be missing and nobody knows", value => Tile(value, 1)["tool"]!["missing"] = null);
        Refused("a tool is a macro and a module", value => Tile(value, 1)["tool"]!["module"] = "rings@3");
        Refused("the time is known for one orbit alone", value => Tile(value, 5)["seconds"] = 4);
        Refused("nothing was written and there is an order", value => value["plan"]!["version"] = 0);
        Refused("the plan is of no solve", value => value["plan"]!["record"] = null);
        Refused("a field is missing", value => value.Remove("told"));
    }

    private static void AdrP4NextIsNeverAnotherThanTheFirstOpenOne()
    {
        bool Reads(Action<JsonObject> change) { JsonObject value = P4Recorded("planned"); change(value); return P4Reads(value) != null; }
        static JsonObject Of(JsonObject value, int orbit) { JsonObject tile = value["tiles"]![orbit]!.AsObject(); return new() { ["orbit"] = orbit, ["note"] = tile["note"]?.DeepClone(), ["tool"] = tile["tool"]?.DeepClone(), ["buffers"] = tile["buffers"]?.DeepClone() }; }
        Check(Reads(_ => { }), "the host's own");
        foreach (int orbit in Enumerable.Range(0, 35).Where(orbit => orbit != 34)) Check(!Reads(value => value["next"] = Of(value, orbit)), $"O{orbit:00} is read as next: put aside, later in the order, or in no order");
        Check(!Reads(value => value["next"] = null), "an orbit of the order is open and none is next");
        Check(!Reads(value => value["next"]!["tool"] = null) && !Reads(value => value["next"]!["note"] = "other"), "next says something else than its tile");
        Check(Reads(value => { value["tiles"]![34]!["left"] = 0; value["next"] = Of(value, 1); }) && !Reads(value => value["tiles"]![34]!["left"] = 0), "a finished orbit is next no more");
        void Unknown(JsonObject value) { foreach (JsonNode? tile in value["tiles"]!.AsArray()) tile!["left"] = null; }
        Check(Reads(value => { Unknown(value); value["next"] = null; }) && !Reads(value => { Unknown(value); value["next"] = Of(value, 0); }) && !Reads(value => { Unknown(value); value["next"] = Of(value, 20); }), "where nobody knows what is finished");
    }

    private static void AdrP4NobodyGivesTheSolverAnOrder()
    {
        IReadOnlyList<int> rail = Atlas.StageOrder;
        foreach (int finished in new[] { 0, 5, 35 })
        {
            P4Host host = P4Open(as_: host => { for (int i = 0; i < 35; i++) host.Left[rail[i]] = i < finished ? 0 : 35 - i; });
            host.Turn(); host.Frames();
            var (placed, rest) = SolverOrder.Groups(host.Plan.Order, rail);
            Check(placed.Count == 0 && rest.SequenceEqual(rail) && host.Plan.Next == null && host.Sent.Count == 0, $"with {finished} finished orbits somebody made an order");
        }
        P4Host two = P4Open("""[{"set":"order","to":[20,3]}]""", host => host.Left[20] = 0);
        var groups = SolverOrder.Groups(two.Plan.Order, rail);
        Check(groups.Placed.SequenceEqual([(1, 20), (2, 3)]) && groups.Others.SequenceEqual(rail.Where(orbit => orbit is not (20 or 3))), "the others stand in the rail's order, and have no number");
        Check(two.Plan.Next?.Orbit == 3, "next comes from the order");
    }

    private static void AdrP4AnEarlierMomentCountsNothing()
    {
        P4Host host = P4Open("""[{"set":"order","to":[4,2]},{"set":"note","orbit":4,"to":"rings"},{"set":"tool","orbit":4,"to":{"record":"macro/ring","version":1}},{"set":"told","to":false}]""");
        Check(host.Plan is { Now: true, Next.Orbit: 4, SecondsElsewhere: 30 } && host.Plan.Tile(2) is { Left: 5, Lock: OrbitLock.Partial, Seconds: 120 }, "what is known now");
        host.Turn();
        Check(!host.Plan.Now && host.Plan.Next == null && host.Plan.SecondsElsewhere == null, "a count of before the turn reads as of now");
        for (int orbit = 0; orbit < 35; orbit++) Check(host.Plan.Tile(orbit) is { Left: null, Lock: null, Seconds: null, Finished: null }, "a tile counts what was before the turn");
        Check(host.Plan.Order.SequenceEqual([4, 2]) && host.Plan.Told == false && host.Plan.Tile(4) is { Note: "rings", Tool: { Name: "ring", Missing: null } }, "what the solver wrote went with the turn");
        host.Left[4] = 0; host.Frames();
        Check(host.Plan is { Now: true, Next.Orbit: 2 } && host.Plan.Tile(4)!.Left == 0, "it is read again");
        host.Turn(); host.NoPlan = "not now"; host.Frames();
        Check(host.Plan.Shown == null && host.Plan.Note == "not now" && host.Plan.Tile(4) == null, "a reading that failed leaves something");
    }

    private static void AdrP4WithJumbleOnThePlanGoesOn()
    {
        P4Host host = P4Open("""[{"set":"order","to":[4,2]}]""");
        host.Mode = "jumble_on"; host.Turn(); host.Frames();
        Check(host.Plan is { Now: true, Next: null } && host.Plan.Tile(4) is { Left: null, Lock: OrbitLock.None, Seconds: 240 }, "with Jumble on what is left is not known, and the time is");
        PlanText note = host.Plan.Text(4)!; host.Plan.Type(note, "after Jumble"); host.Plan.Save(note);
        Check(host.Plan.PutLast(9) && host.Order.SequenceEqual([4, 2, 9]) && (string?)host.Of(4, "note") == "after Jumble", "order and notes go on");
    }

    // 300 moves by the pointer and by the keys, against a list that is changed by its own rules.
    private static void AdrP4RandomMovesEndAsAPlainList()
    {
        var random = new Random(600); P4Host host = P4Open(); var plain = new List<int>(); IReadOnlyList<int> rail = Atlas.StageOrder;
        for (int i = 0; i < 300; i++)
        {
            int orbit = random.Next(35), at = plain.IndexOf(orbit);
            switch (random.Next(5))
            {
                case 0 or 1:
                    // A gap is where the tile is dropped among the tiles as they stand, the dragged one among them.
                    int gap = random.Next(plain.Count + 1); int before = gap < plain.Count ? plain[gap] : -1;
                    host.Plan.Put(orbit, gap);
                    if (before != orbit) { plain.Remove(orbit); plain.Insert(before < 0 ? plain.Count : plain.IndexOf(before), orbit); }
                    break;
                case 2: host.Plan.PutLast(orbit); if (at < 0) plain.Add(orbit); break;
                case 3:
                    int by = random.Next(2) * 2 - 1; host.Plan.Move(orbit, by);
                    if (at >= 0 && at + by >= 0 && at + by < plain.Count) (plain[at], plain[at + by]) = (plain[at + by], plain[at]);
                    break;
                default: host.Plan.Without(orbit); plain.Remove(orbit); break;
            }
            Check(host.Plan.Order.SequenceEqual(plain) && host.Order.SequenceEqual(plain), $"move {i} of O{orbit:00} gives another order");
            Check(SolverOrder.Groups(host.Plan.Order, rail).Others.SequenceEqual(rail.Where(other => !plain.Contains(other))), "the others left the rail's order");
        }
        Check(rail.SequenceEqual(Atlas.StageOrder) && host.Said.All(said => said == OrbitPlan.HasPlace), "the rail's order changed, or a move was refused: " + string.Join("; ", host.Said.Distinct()));
    }

    private static void AdrP4TheKeysOfTheOrder()
    {
        P4Host host = P4Open("""[{"set":"order","to":[4,2,7]}]""");
        Check(!host.Plan.PutLast(4) && host.Said.SequenceEqual(["It has its place already"]) && host.Sent.Count == 0, "Enter on a placed tile does nothing and says so");
        Check(host.Plan.Move(4, -1) && host.Plan.Move(7, 1) && host.Plan.Move(30, 1) && host.Plan.Without(30) && host.Sent.Count == 0, "at the ends, and for a tile without a place, nothing is sent");
        Check(host.Plan.Move(4, 1) && host.Order.SequenceEqual([2, 4, 7]) && host.Plan.Without(2) && host.Order.SequenceEqual([4, 7]), "moved and taken out");
        Check(host.Plan.Without(4) && host.Plan.Without(7) && host.Plan.Order.Count == 0 && host.Sent[^1] == """{"plan":[{"set":"order","to":null}]}""", "the last one takes the order away");
    }

    private static void AdrP4TheOrderThatWasSeenIsTheOneThatChanges()
    {
        P4Host host = P4Open("""[{"set":"order","to":[4,2]}]""");
        // A key on its way, or another part of the window, changes the order before the press reaches the host.
        host.OnPrepare = () => { host.Writes("""[{"set":"order","to":[2,4,9]}]"""); host.Tell("solve.plan.set"); };
        Check(!host.Plan.Put(7, 0) && host.Sent.Count == 0 && host.Said is [OrbitPlan.Meanwhile] && host.Order.SequenceEqual([2, 4, 9]), "an order that the solver did not see was written over");
        Check(host.Plan.Order.SequenceEqual([2, 4, 9]) && host.Plan.Put(7, 0) && host.Order.SequenceEqual([7, 2, 4, 9]), "the next press is for the order that stands");
        // A turn under it changes no order, and the press goes on.
        host.OnPrepare = host.Turn;
        Check(host.Plan.PutLast(1) && host.Order.SequenceEqual([7, 2, 4, 9, 1]), "a commit in between stops the press");
        // A reset, or a practice copy, has another plan.
        host.Said.Clear(); int sent = host.Sent.Count;
        host.OnPrepare = () => { host.Solve = "plan/40"; host.State++; host.Tell(); };
        Check(!host.Plan.PutLast(3) && host.Said is [OrbitPlan.OtherSolve] && host.Sent.Count == sent && host.Order.Length == 0, "a press for one solve changed another one");
        host.Said.Clear(); host.Frames(); host.OnPrepare = () => { (host.Opening, host.Session) = ("o2", "practice"); host.Tell(); };
        Check(!host.Plan.PutLast(3) && host.Said is [OrbitPlan.OtherSolve] && host.Sent.Count == sent, "a press went to the practice copy");
        host.Said.Clear(); host.Frames(); host.NoPrepare = "a turn is not saved";
        Check(!host.Plan.PutLast(3) && host.Said is ["a turn is not saved"] && host.Sent.Count == sent, "it went although the keys on their way could not end");
    }

    private static void AdrP4AToolThatIsGoneStaysTheSame()
    {
        P4Host host = P4Open("""[{"set":"tool","orbit":4,"to":{"record":"macro/ring","version":1}}]""", host => host.Gone.Add("macro/ring"));
        PlanTool gone = host.Plan.Tile(4)!.Tool!;
        Check(gone is { Name: "ring", Version: 1, Missing: true }, "a tool that is gone keeps its name and version");
        host.Plan.Put(4, 0); PlanText note = host.Plan.Text(4)!; host.Plan.Type(note, "find it again"); host.Plan.Save(note); host.Turn(); host.Frames();
        Check(host.Plan.Tile(4)!.Tool == gone && !host.Sent.Any(args => args.Contains("tool", StringComparison.Ordinal)), "other edits of the orbit touch its tool");
        Check(host.Plan.Set(PlanEdit.Tool(5, gone)) && host.Of(5, "tool")!.ToJsonString() == """{"record":"macro/ring","version":1}""", "a tool is written as it was read");
        Check(host.Plan.Set(PlanEdit.Tool(5, PlanTool.Own("rings@3"))) && host.Plan.Tile(5)!.Tool is { Module: "rings@3", Name: "rings", Missing: null } && host.Plan.Set(PlanEdit.Tool(5, null)) && host.Plan.Tile(5)!.Tool == null, "a module, and none");
    }

    private static void AdrP4BuffersGoAsAPair()
    {
        P4Host host = P4Open();
        Check(host.Plan.Set(PlanEdit.Buffers(4, new(null, 12))) && host.Of(4, "buffers")!.ToJsonString() == "[null,12]" && host.Plan.Tile(4)!.Buffers is { Whole: false, B: 12 }, "one side alone");
        Check(host.Plan.Set(PlanEdit.Buffers(4, new(3, 12))) && host.Plan.Tile(4)!.Buffers is { Whole: true }, "both");
        Check(host.Plan.Set(PlanEdit.Buffers(4, new(null, null))) && host.Plan.Tile(4)!.Buffers == null, "none");
        Check(host.Plan.Set(PlanEdit.Aside(4, true)) && host.Plan.Tile(4)!.Aside && host.Plan.Set(PlanEdit.Aside(4, false)) && host.Of(4, "aside") == null, "aside and back");
        Check(PlanForm.Take(host.Plan.Shown!, 4, true, false) == $$"""{"plan":{"record":"plan/1","version":{{host.Held.Version}}},"orbit":4,"tool":true,"buffers":false}""", "a take-over names the plan that was seen, and asks for no confirmation by itself");
    }

    private static void AdrP4APressIsAllOrNothing()
    {
        P4Host host = P4Open();
        Check(!host.Plan.Set(PlanEdit.Note(3, "one"), PlanEdit.Order([1, 1])) && host.Of(3, "note") == null && host.Plan.Order.Count == 0, "half of a press was written");
        Check(host.Said.Count == 0, "a receipt says its own refusal");
        Check(host.Plan.Set(Enumerable.Range(0, 35).Select(orbit => PlanEdit.Aside(orbit, true)).ToArray()) && host.Plan.Shown!.Tiles.All(tile => tile.Aside) && host.Sent.Count == 2, "35 edits are one press");
        bool threw = false; try { PlanForm.Set(Enumerable.Repeat(PlanEdit.Told(true), 65).ToArray()); } catch (ArgumentException) { threw = true; }
        Check(threw, "65 edits are sent");
    }

    private static void AdrP4ATextOfFiveHundred()
    {
        P4Host host = P4Open(); PlanText note = host.Plan.Text(4)!;
        // Characters as the host counts them: each of these is two units of C#.
        string whole = string.Concat(Enumerable.Repeat("\U0001F7E6", 500));
        host.Plan.Type(note, whole + "x"); Check(host.Plan.Count(note) == "501 of 500", "the count over the end");
        host.Plan.Save(note);
        Check(host.Sent.Count == 0 && host.Plan.Words(note) == whole + "x" && host.Plan.Why(note) == "501 characters: at most 500 can be kept" && host.Plan.Unsaved.Count == 1, "501 went, or are lost");
        host.Plan.Type(note, whole); Check(host.Plan.Why(note) == null, "the reason stays over another text"); host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == whole && host.Plan.Words(note) == whole && host.Plan.Unsaved.Count == 0 && host.Plan.Why(note) == null, "500 do not go");
        host.Plan.Type(note, new string('a', 449)); Check(host.Plan.Count(note) == null, "a count far from the end"); host.Plan.Type(note, new string('a', 450)); Check(host.Plan.Count(note) == "450 of 500", "no count near the end");
        host.Plan.Type(note, ""); host.Plan.Save(note); Check(host.Of(4, "note") == null && host.Plan.Tile(4)!.Note == null, "an empty note is none");
    }

    private static void AdrP4ACommitLeavesWhatIsTyped()
    {
        P4Host host = P4Open("""[{"set":"note","orbit":4,"to":"old"}]"""); PlanText note = host.Plan.Text(4)!;
        host.Plan.Type(note, "old, and mo"); host.Turn(); Check(host.Plan.Words(note) == "old, and mo", "lost at the commit");
        host.Frames(); host.Plan.Type(note, "old, and more"); host.Frames();
        Check(host.Plan.Words(note) == "old, and more" && host.Plan.Shown!.Tiles[4].Note == "old" && host.Sent.Count == 0, "lost when the plan was read again, or sent before the solver left the field");
        host.NoPlan = "not now"; host.Turn(); host.Frames(); Check(host.Plan.Words(note) == "old, and more", "lost by a reading that failed"); host.NoPlan = null;
        host.Turn(); host.Plan.Save(note); Check((string?)host.Of(4, "note") == "old, and more" && host.Plan.Unsaved.Count == 0, "not saved");
    }

    private static void AdrP4ATextStaysWithItsOrbitAndItsSolve()
    {
        P4Host host = P4Open("""[{"set":"note","orbit":5,"to":"five"}]"""); PlanText four = host.Plan.Text(4)!;
        host.Plan.Type(four, "for four");
        Check(host.Plan.Words(host.Plan.Text(5)!) == "five" && host.Plan.Words(host.Plan.Text(4)!) == "for four", "a text moved to another orbit");
        // A reset begins another solve in the same session, where the field is left.
        host.Solve = "plan/40"; host.Turn(); host.Frames();
        host.Plan.Type(four, "for four!"); host.Plan.Save(four);
        Check(host.Sent.Count == 0 && host.Of(4, "note") == null && host.Plan.Words(host.Plan.Text(4)!) == "", "a text landed in another solve");
        Check(host.Plan.Words(four) == "for four!" && host.Plan.Why(four) == OrbitPlan.OtherWords, "it is lost");
        Check(host.Plan.Unsaved.Single() is { Name: "Note of O04", Words: "for four!" }, "the question before the end does not name it");
        host.Solve = "plan/1"; host.Turn(); host.Frames(); host.Plan.Save(host.Plan.Text(4)!);
        Check((string?)host.Of(4, "note") == "for four!" && host.Plan.Unsaved.Count == 0, "back in its solve it can be saved");
    }

    // A practice copy takes the plan along under the same record (host/tests/plan.rs), so only the session tells the two apart.
    private static void AdrP4APracticeCopyHasTextsOfItsOwn()
    {
        P4Host host = P4Open(); PlanText own = host.Plan.Text(4)!; host.Plan.Type(own, "of the solve");
        host.Opens("o2", "practice", "plan/1");
        Check(host.Plan.Words(host.Plan.Text(4)!) == "", "the copy shows what was typed in the solve");
        host.Plan.Save(own); Check(host.Sent.Count == 0 && host.Of(4, "note") == null && host.Plan.Words(own) == "of the solve", "the text went to the copy");
        host.Plan.Close(); Check(host.Plan.Text(4) == null && host.Plan.Unsaved.Count == 1, "a close takes the text with it");
        // Nobody can tell the solve that is open again from a copy of it, so the text stays apart, whole and with its name, and the solver takes it over.
        host.Opens("o3", "solve", "plan/1"); var left = host.Plan.Unsaved.Single(); Check(left is { Name: "Note of O04", Words: "of the solve" } && left.Text == own && host.Plan.Words(host.Plan.Text(4)!) == "", "it is lost, or went into the field by itself");
        host.Plan.Type(host.Plan.Text(4)!, left.Words); host.Plan.Let(left.Text); host.Plan.Save(host.Plan.Text(4)!); Check((string?)host.Of(4, "note") == "of the solve" && host.Plan.Unsaved.Count == 0, "the solver cannot take it over");
    }

    private static void AdrP4ATextThatWasNotTakenStays()
    {
        P4Host host = P4Open(); PlanText note = host.Plan.Text(4)!;
        host.Plan.Type(note, "words"); host.Refuses = "the disk is full"; host.Plan.Save(note);
        Check(host.Plan.Words(note) == "words" && host.Plan.Why(note) == "the disk is full" && host.Plan.Unsaved.Count == 1, "a refused text is lost or looks kept");
        host.Plan.Save(note); Check((string?)host.Of(4, "note") == "words" && host.Plan.Why(note) == null, "it does not go again");
        // The other place where it can be written was faster.
        host.Plan.Type(note, "mine"); host.Writes("""[{"set":"note","orbit":4,"to":"other"}]"""); host.Tell("solve.plan.set"); int sent = host.Sent.Count; host.Plan.Save(note);
        Check(host.Sent.Count == sent && host.Plan.Words(note) == "mine" && host.Plan.Stored(note) == "other" && host.Plan.Why(note) == OrbitPlan.Meanwhile, "a text that the solver did not see was written over");
        host.Plan.Save(note); Check((string?)host.Of(4, "note") == "mine", "after that was said it goes");
        host.Plan.Type(note, "mine too"); host.Plan.Let(note); Check(host.Plan.Words(note) == "mine" && host.Plan.Unsaved.Count == 0, "given up");
        // The host has it, and the reading after it fails: the field goes on with what was sent, and nothing is called unsaved.
        host.Plan.Type(note, "last"); host.OnSend = () => host.NoPlan = "not now"; host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == "last" && host.Plan.Words(note) == "last" && host.Plan.Unsaved.Count == 0, "a text that was sent shows as the old one");
        host.NoPlan = null; host.Turn(); host.Frames(); Check(host.Plan.Words(note) == "last", "and after the next reading");
    }

    private static void AdrP4ATextWaitsForABusySession()
    {
        P4Host host = P4Open(); PlanText note = host.Plan.Text(4)!;
        host.Busy = true; host.Plan.Type(note, "while it exports"); host.Plan.Save(note);
        Check(host.Unsent.Of(note) != null && host.Plan.Why(note) != null && host.Plan.Unsaved.Count == 1 && host.Plan.Words(note) == "while it exports", "it does not wait");
        host.Plan.Type(note, "while it exports it"); Check(host.Unsent.Of(note) == null, "the older text goes although the solver types on"); host.Plan.Save(note);
        // Another solve is open when the session is free.
        host.Solve = "plan/40"; host.Turn(); host.Busy = false; host.Unsent.Go();
        Check(host.Sent.Count == 0 && host.Of(4, "note") == null && host.Plan.Words(note) == "while it exports it", "a text that waited went to another solve");
        host.Solve = "plan/1"; host.Turn(); host.Plan.Save(note); Check((string?)host.Of(4, "note") == "while it exports it", "not saved");
    }

    private static void AdrP4WhatIsTypedOnUnderASaveIsKept()
    {
        P4Host host = P4Open(); PlanText note = host.Plan.Text(4)!;
        host.Plan.Type(note, "a"); host.OnSend = () => host.Plan.Type(note, "ab"); host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == "a" && host.Plan.Words(note) == "ab" && host.Plan.Unsaved.Count == 1, "what was typed under the save is lost");
        host.Plan.Save(note); Check((string?)host.Of(4, "note") == "ab" && host.Plan.Unsaved.Count == 0, "it does not go after that");
        host.Plan.Type(note, "abc"); host.Plan.Type(note, "ab"); int sent = host.Sent.Count; host.Plan.Save(note); Check(host.Sent.Count == sent && host.Plan.Unsaved.Count == 0, "typed and taken back is nothing to save");
    }

    private static void AdrP4AWordThatWasNotSeenIsNotWrittenOver()
    {
        const string Kept = """[{"set":"note","orbit":4,"to":"kept"}]""";
        void Warns(P4Host host, PlanText note, string typed, string what)
        {
            int sent = host.Sent.Count; host.Plan.Save(note);
            Check(host.Sent.Count == sent && host.Plan.Words(note) == typed && host.Plan.Why(note) == OrbitPlan.Meanwhile && host.Plan.Unsaved.Count == 1, what);
        }
        // The field is empty since another solve is open, and the solver types in it.
        P4Host host = P4Open(Kept); PlanText note = host.Plan.Text(4)!;
        host.Solve = "plan/40"; host.Turn(); host.Frames(); host.Plan.Type(note, "x"); host.Solve = "plan/1"; host.Turn(); host.Frames();
        Warns(host, note, "x", "a note was written over that the field did not show");
        host = P4Open(Kept); note = host.Plan.Text(4)!; host.NoPlan = "not now"; host.Turn(); host.Frames(); host.Plan.Type(note, "x"); host.NoPlan = null; host.Turn();
        Warns(host, note, "x", "a note was written over after a reading that failed");
        // Typed back to what it was, and that is no more what the host has.
        host = P4Open(Kept); note = host.Plan.Text(4)!; host.Plan.Type(note, "kept?"); host.Writes("""[{"set":"note","orbit":4,"to":"other"}]"""); host.Turn(); host.Frames(); host.Plan.Type(note, "kept");
        Warns(host, note, "kept", "a text that the host does not have is called saved");
        // Typed back while it is being sent.
        host = P4Open(Kept); note = host.Plan.Text(4)!; host.Plan.Type(note, "kept?"); host.OnSend = () => host.Plan.Type(note, "kept"); host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == "kept?" && host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 1, "a text that was taken back under its save is lost");
        host.Plan.Save(note); Check((string?)host.Of(4, "note") == "kept" && host.Plan.Unsaved.Count == 0, "and does not go after that");
        // A turn ends under the reading after the save, so the plan that is shown is still the old one.
        host = P4Open(Kept); note = host.Plan.Text(4)!; host.Plan.Type(note, "kept?"); host.OnSend = () => host.Meanwhile = host.Turn; host.Plan.Save(note);
        Check(host.Plan.Words(note) == "kept?" && host.Plan.Unsaved.Count == 0, "a saved text shows as the old one"); host.Plan.Type(note, "kept");
        Check(host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 1, "a text that was taken back after its save is lost"); host.Plan.Save(note); Check((string?)host.Of(4, "note") == "kept", "and does not go");
        // The practice copy has the same words by now: those of the solve are still not saved.
        host = P4Open(); note = host.Plan.Text(4)!; host.Plan.Type(note, "the same"); host.Opens("o2", "practice", "plan/1"); host.Writes("""[{"set":"note","orbit":4,"to":"the same"}]"""); host.Turn(); host.Frames();
        Check(host.Plan.Unsaved.Count == 1 && host.Plan.Words(note) == "the same" && host.Plan.Stored(note) == null, "the copy's words count as those of the solve");
    }

    private static void AdrP4ThePlanIsReadAgainAfterAFailure()
    {
        P4Host host = P4Open("""[{"set":"order","to":[4,2]}]"""); host.NoPlan = "not now"; host.Turn(); host.Frames(); host.NoPlan = null;
        Check(!host.Plan.PutLast(9) && host.Sent.Count == 0 && host.Said.Count == 1 && host.Plan.Order.SequenceEqual([4, 2]), "a press on a plan that is not there changes it, or leaves it away");
        Check(host.Plan.PutLast(9) && host.Order.SequenceEqual([4, 2, 9]), "the next press");
        host.NoPlan = "not now"; host.Turn(); host.Frames(); host.NoPlan = null; host.Tell("file.export"); host.Frames(); Check(host.Plan.Shown != null, "the end of a long act at the same moment leaves the plan away");
        // A turn that ends under the reading is no change of the plan.
        host.Said.Clear(); host.Meanwhile = host.Turn; Check(host.Plan.PutLast(1) && host.Said.Count == 0, "a turn under the reading reads as a change of the plan");
    }

    private static void AdrP4TomorrowIsOneLineInBothPlaces()
    {
        P4Host host = P4Open("""[{"set":"note","orbit":4,"to":"four"}]"""); PlanText map = host.Plan.Tomorrow!, day = host.Plan.Tomorrow!;
        host.Plan.Type(map, "the third ring"); Check(host.Plan.Words(day) == "the third ring" && host.Plan.Unsaved.Single().Name == "Line for tomorrow", "the two places say different lines");
        host.Plan.Save(day); Check((string?)host.Held.Value["tomorrow"] == "the third ring" && host.Plan.Shown!.Tomorrow == "the third ring" && (string?)host.Of(4, "note") == "four", "it is written in one of them alone");
        Check(host.Sent is ["""{"plan":[{"set":"tomorrow","to":"the third ring"}]}"""], "it names an orbit, or went twice");
        host.Opens("o2", "solve", "plan/1"); Check(host.Plan.Words(host.Plan.Tomorrow!) == "the third ring", "it is gone after a new start");
        host.Plan.Type(host.Plan.Tomorrow!, new string('a', 501)); host.Plan.Save(host.Plan.Tomorrow!); Check(host.Sent.Count == 1 && host.Plan.Why(host.Plan.Tomorrow!) != null, "501 characters go");
        Check(host.Plan.Set(PlanEdit.Told(false)) && host.Plan.Told == false, "the switch of the sheet");
    }

    private static void AdrP4ItReadsOnceAfterAChange()
    {
        P4Host host = P4Open(); int reads = host.Reads;
        host.Frames(20); host.Tell(); host.Frames(); Check(host.Reads == reads, "it reads although nothing changed");
        host.Turn(); host.Plan.Step(false, false); host.Plan.Step(true, true); Check(host.Reads == reads, "it reads out of sight, or while a key is on its way");
        host.Frames(); Check(host.Reads == reads + 1, "more than one reading for a change");
        // What changed under a reading leaves its answer.
        host.Turn(); host.Meanwhile = host.Turn; host.Plan.Step(true, false); Check(!host.Plan.Now && host.Plan.Tile(4)!.Left == null, "an answer of before the change reads as of now"); host.Frames(); Check(host.Plan.Now, "and is not read again");
        host.Tell("solve.plan.set"); Check(!host.Plan.Now, "an edit of the plan at the same moment was not noticed");
    }

    // ----- what another reader of this piece found -----

    private static (P4Host Host, PlanText Note) P4Typed(string typed)
    {
        P4Host host = P4Open("""[{"set":"note","orbit":4,"to":"kept"}]"""); PlanText note = host.Plan.Text(4)!; host.Plan.Type(note, typed); return (host, note);
    }

    private static void AdrP4WhatStandsInTheFieldIsWhatGoes()
    {
        // A key that was on its way ends before the words go, or under the reading before them.
        foreach (bool reading in new[] { false, true })
        {
            (P4Host Host, PlanText Note) Under(string typed, Action<OrbitPlan, PlanText> key)
            {
                var (host, note) = P4Typed(typed); Action now = () => key(host.Plan, note);
                if (reading) { host.Turn(); host.Meanwhile = now; } else host.OnPrepare = now;
                host.Plan.Save(note); return (host, note);
            }
            string when = reading ? "under the reading: " : "before it: ";
            var (host, note) = Under("kept?", (plan, note) => plan.Type(note, "kept"));
            Check(host.Sent.Count == 0 && (string?)host.Of(4, "note") == "kept" && host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 0, when + "words went that the solver had taken back");
            (host, note) = Under("kept?", (plan, note) => plan.Type(note, "kept!"));
            Check((string?)host.Of(4, "note") == "kept!" && host.Sent.Count == 1 && host.Plan.Words(note) == "kept!" && host.Plan.Unsaved.Count == 0, when + "other words went than stand in the field");
            (host, note) = Under("kept?", (plan, note) => plan.Let(note));
            Check(host.Sent.Count == 0 && (string?)host.Of(4, "note") == "kept" && host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 0, when + "words went that the solver gave up");
            string many = new('a', 501); (host, note) = Under("kept?", (plan, note) => plan.Type(note, many));
            Check(host.Sent.Count == 0 && host.Plan.Words(note) == many && host.Plan.Why(note) == "501 characters: at most 500 can be kept" && host.Plan.Unsaved.Count == 1, when + "501 went, or are lost");
        }
    }

    private static void AdrP4ACancelUnderASaveIsNotUndoneByIt()
    {
        // The words went already. The field shows what it showed before them, and that is not saved.
        var (host, note) = P4Typed("kept?"); host.OnSend = () => host.Plan.Let(note); host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == "kept?" && host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Single().Words == "kept", "the words that were given up are kept, and nothing says so");
        host.Frames(); host.Turn(); host.Frames(); Check(host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 1, "a reading takes the cancel away");
        host.Plan.Save(note); Check((string?)host.Of(4, "note") == "kept" && host.Plan.Unsaved.Count == 0 && host.Plan.Why(note) == null, "and it does not go");
        // The host refuses them: then all is as it was.
        (host, note) = P4Typed("kept?"); host.Refuses = "no"; host.OnSend = () => host.Plan.Let(note); host.Plan.Save(note);
        Check((string?)host.Of(4, "note") == "kept" && host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 0 && host.Plan.Why(note) == null, "a refused text that was given up is still there");
        // The words are kept, and the plan is not read again yet: a cancel then gives back what the host has.
        (host, note) = P4Typed("kept?"); host.OnSend = () => host.Meanwhile = host.Turn; host.Plan.Save(note); host.Plan.Type(note, "kept?!"); host.Plan.Let(note);
        Check(host.Plan.Words(note) == "kept?" && host.Plan.Unsaved.Count == 0, "a cancel shows an older text than the host has"); host.Plan.Type(note, "new"); host.Plan.Save(note); Check((string?)host.Of(4, "note") == "new" && host.Plan.Why(note) == null, "and what is typed after it does not go");
        // What is typed back then is no text that the host has, also where the keys on their way cannot end.
        (host, note) = P4Typed("kept?"); host.OnSend = () => host.Meanwhile = host.Turn; host.Plan.Save(note); host.Plan.Type(note, "kept"); host.NoPrepare = "a turn is not saved"; host.Plan.Save(note);
        Check(host.Plan.Words(note) == "kept" && host.Plan.Unsaved.Count == 1 && host.Plan.Why(note) != null, "a text that was taken back after its save is lost where the next one does not go");
    }

    private static void AdrP4HalfALetterIsTheSignThatIsKept()
    {
        var (host, note) = P4Typed("kept \uD835"); Check(host.Plan.Words(note) == "kept \uFFFD", "half a letter stands in the field"); host.Plan.Save(note); host.Frames();
        Check((string?)host.Of(4, "note") == "kept \uFFFD" && host.Plan.Unsaved.Count == 0, "a text with half a letter is never saved");
        host.Plan.Type(note, "\uDD16\U0001D516\uD835x"); host.Plan.Save(note); Check((string?)host.Of(4, "note") == "\uFFFD\U0001D516\uFFFDx" && host.Plan.Unsaved.Count == 0, "a whole letter was cut");
        int sent = host.Sent.Count; Check(host.Plan.Set(PlanEdit.Note(5, "\uD835")) && (string?)host.Of(5, "note") == "\uFFFD" && host.Plan.Set(PlanEdit.Note(5, "\uD835")) && host.Sent.Count == sent + 1, "an edit with half a letter never says what the plan says");
    }

    // A backup that was brought back, or a rescued copy, has the session and the plan of its original. Only its opening is another.
    private static void AdrP4ACopyOfASolveGetsNothingOfIt()
    {
        var (host, note) = P4Typed("of the original"); host.Opens("o2", "solve", "plan/1");
        Check(host.Plan.Words(host.Plan.Text(4)!) == "kept" && host.Plan.Stored(note) == null, "the copy shows what was typed in the original");
        host.Plan.Save(note); Check(host.Sent.Count == 0 && (string?)host.Of(4, "note") == "kept" && host.Plan.Words(note) == "of the original" && host.Plan.Why(note) == OrbitPlan.OtherWords && host.Plan.Unsaved.Count == 1, "a note went into the copy, or is lost");
        // A press, and a text, for a solve that is closed while they wait for the keys.
        (host, note) = P4Typed("of the original"); host.OnPrepare = () => { host.Opening = "o2"; host.Tell(); };
        Check(!host.Plan.PutLast(3) && host.Said is [OrbitPlan.OtherSolve] && host.Order.Length == 0 && host.Sent.Count == 0, "an order of the original went into the copy");
        (host, note) = P4Typed("of the original"); host.OnPrepare = () => { host.Opening = "o2"; host.Tell(); }; host.Plan.Save(note);
        Check(host.Sent.Count == 0 && (string?)host.Of(4, "note") == "kept" && host.Plan.Unsaved.Count == 1, "a note of the original went into the copy");
    }

    // Answers as they are given, each after what happens under its reading.
    private sealed class P4Under(params (string? Answer, Action? Under)[] answers) : ISolveReader
    {
        private int next;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class { var (answer, under) = answers[next++]; under?.Invoke(); return answer == null ? new SolveUntold<T>(new SolveRefusal("", "no")) : new SolveTold<T>(present, (T)(object)answer); }
    }

    private static void AdrP4AnOlderAnswerIsNoNewerOne()
    {
        // Another reading begins and ends under this one, or the host says meanwhile that there is none.
        var at = new SolveMoment("o", "s", 1, "full", "jumble_off", "e", 0, 0, 0, "d"); SolveOne<string> one = new(new SolveRequest<string>("{}", root => "")); P4Under host = null!; host = new(("older", () => { one.Due(); one.Step(host, at); }), ("newer", null)); one.Step(host, at); Equal((one.Shown, one.Stands), ("newer", true));
        one = new(new SolveRequest<string>("{}", root => "")); one.Step(new P4Under(("older", () => one.Fail(new SolveRefusal("", "gone")))), at); Equal((one.Shown, one.Untold?.Why), (null, "gone"));
    }

    private static void AdrP4NothingIsNextOnlyWhereThatMayBe()
    {
        // O34 is the first open one of the order, then O01 and O02.
        bool Reads(Action<JsonObject> change) { JsonObject value = P4Recorded("planned"); change(value); return P4Reads(value) != null; }
        void Left(JsonObject value, int orbit, int? left) => value["tiles"]![orbit]!["left"] = left;
        Check(!Reads(value => { Left(value, 34, null); value["next"] = null; }), "nothing is next although O01 is known to be open");
        Check(!Reads(value => { Left(value, 34, null); Left(value, 1, null); value["next"] = null; }), "nothing is next although O02 is known to be open");
        Check(Reads(value => { foreach (int orbit in new[] { 34, 1, 2 }) Left(value, orbit, null); value["next"] = null; }) && Reads(value => { Left(value, 34, null); Left(value, 1, 0); Left(value, 2, 0); value["next"] = null; }), "nothing may be next where no orbit of the order is known to be open");
    }
}
