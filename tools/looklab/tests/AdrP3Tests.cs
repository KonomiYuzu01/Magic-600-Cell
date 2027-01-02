using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// P3 of the round of the ADR changes: the solve as a tree of steps, goals, lines and stretches (M/SolveTree.cs). What must never happen is in
// docs/progress/1.0/adr-round/P3.md. The host is P3Host below: the engine's tree (rust/c600-command/src/tree.rs) with the undo and the redo beside it,
// which P3TheHostTellsWhatTheEngineTells and P3TheRecordedPressesGiveTheRecordedTree hold against what the engine's own tests record
// (renderer/bridge/host/tests/data/solve-tree.json, written by readings/tests/tree.rs).
internal static partial class Program
{
    static partial void AdrP3Tests(List<(string Name, Action Run)> tests) => tests.AddRange(new Action[]
    {
        P3TheHostTellsWhatTheEngineTells, P3TheRecordedPressesGiveTheRecordedTree, P3TheRecordedAnswersAreRead, P3GoalsAreReadStrictly, P3ThePagesAreReadStrictly, P3PagesAndACommitBetweenThem, P3TheListHasEveryStepOnce, P3TheStepWhereTheSolverStands, P3AnotherSolve, P3NoGoal, P3BothMarksAreAlwaysInSight,
        P3HereAndCounts, P3GoHereOnTheOwnWay, P3GoHereToAnotherLine, P3ACommitTakesTheQuestionAway, P3AnUndoDoesWhatItsWordsSay, P3UndoGoal, P3UndoGoalOnTwoLines, P3AJumpThatStopsSaysWhere,
        P3TheSolverAloneNamesAndEndsAGoal, P3LinesAreNamedTakenAndHidden, P3Stretches, P3DraggingOnlyLooks, P3AnImportSaysWhatStaysInTheFile,
        P3APartNeverLooksLikeTheWhole, P3ACommitCostsOneShortPage, P3StepsThatLeaveTheHistoryAreReadAgain, P3AnAnswerOfAnEarlierStateIsNothing, P3TheListStaysUnderThePointer, P3FoldsAndTheLookUp, P3Finding, P3TheTimeLineHasOnePlaceForEachStep, P3ALongWayIsSaid, P3GoalOffers, P3TheNameField, P3TheOpenGoalForTheCommit, P3Speed,
        P3AGoalHasTheCountOfItsRows, P3HereIsAStepOrNotKnownYet, P3APageAndACommitCostTheirOwnRows, P3APressIsNotRefusedForItsLength, P3EachLineStandsUnderItsOwn,
    }.Select(test => (test.Method.Name, test)));

    private const string P3Changed = "KN5:stale.revision_changed", P3LongWay = "This way is long. Whether a closed lock holds something on it is found out when you go.";

    // ----- the host -----

    private enum P3Act { Given, Turns, Kept, Crossing, Go, Open }

    private sealed class P3Host : IRailHost
    {
        private sealed class Step { public P3Act Act; public long Turns, Of, After, Line, Solve, Steps, Sum; public TreePlace? Out; public TreePlace From = null!, To = null!; public bool Moved, Aside; }
        public sealed class Entry { public string Class = "", Row = "operation.execute"; public long Letters, Of, Kept, Turns; public long? By; public long Line; public string? Origin = "typed", Notice; }
        public sealed class Goal { public long Number, Version = 1, From; public long? To; public string Name = ""; public string? Done; public JsonObject Ref => P3Ref("goal/" + Number, Version); }
        public sealed class Stretch { public long Number, Version = 1, Line, First, Last; public string? Name; public JsonObject Ref => P3Ref("stretch/" + Number, Version); }

        // The tree of one solve, as tree.rs keeps it. The start is the step 0.
        private readonly SortedDictionary<long, Step> all = new() { [0] = new Step { From = new(0, 0), To = new(0, 0), Moved = true } };
        private readonly SortedDictionary<long, long> heads = new() { [0] = 0 };
        // By the number of a solve, which is that of the action it begins with: the line that counts in it. And the solve from an action on.
        private readonly Dictionary<long, long> counts = new() { [0] = 0 };
        private readonly SortedDictionary<long, long> solves = new() { [0] = 0 };
        private readonly Dictionary<long, List<long>> parts = new();
        public readonly Dictionary<long, (long Version, string? Name)> Names = new();
        private readonly HashSet<long> dropped = new();
        public TreePlace At = new(0, 0);
        public long Stands { get => counts[Solve]; set => counts[Solve] = value; }
        public long Solve => all[At.Step].Solve;
        public long Order;
        public readonly List<long> Undo = new(), Redo = new();
        public readonly SortedDictionary<long, Entry> Entries = new();
        public readonly List<Goal> Goals = new();
        public readonly List<Stretch> Stretches = new();

        // Stops: a rollback ends after so many steps. Locks: what holds a way, or, where it is Long, is not asked.
        public bool Confirms, Long;
        public int? Stops;
        public JsonArray Locks = new();
        public string Opening = "o1";
        public int Workspace, State, Reads;
        public string? Refuses, Busy;
        public Action? OnPrepare, Meanwhile;
        public readonly List<string> Sent = new(), Said = new(), Asked = new();
        public SolveTree? Tree;
        private (long Landed, long Of, long Target)? rolled;
        private long sequence;

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = "jumble_off", ["head"] = "e" + At.Step, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        private JsonObject Reading => new() { ["session"] = "solve", ["epoch"] = 1, ["order"] = Order, ["generation"] = State + Workspace };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;

        // ----- what the solver does in the puzzle -----

        // begins: the act is the first one of a new solve, and it is in that solve itself.
        public void Make(long order, P3Act act, long turns = 0, long of = 0, bool begins = false)
        {
            TreePlace from = At; bool goes = act == P3Act.Go, opens = act == P3Act.Open; long solve = begins ? order : Solve;
            long after = goes || opens ? Resolved(of) : act == P3Act.Kept ? all[of].After : from.Step;
            long line = goes || !begins && !opens && heads[from.Line] == from.Step ? from.Line : order;
            if (line == order) { heads[order] = order; if (begins || !opens && counts[solve] == from.Line) counts[solve] = order; }
            else if (!goes) { heads[line] = order; if (act == P3Act.Kept) all[from.Step].Aside = true; }
            Step before = all[after]; var owner = new TreePlace(before.Line, after); long own = act == P3Act.Turns || act == P3Act.Kept && all[of].Act == P3Act.Turns ? turns : 0; bool same = before.Solve == solve;
            At = goes ? Going(after).Place ?? owner : new(line, order);
            all[order] = new Step { Act = act, Turns = turns, Of = of, After = after, Line = line, Solve = solve, Out = !same || begins ? null : before.Line == line ? before.Out : owner, From = from, To = At, Moved = goes || opens || begins, Aside = goes, Steps = (same ? before.Steps : 0) + (own > 0 ? 1 : 0), Sum = (same ? before.Sum : 0) + own };
            if (act == P3Act.Kept) (parts.TryGetValue(of, out var list) ? list : parts[of] = new()).Add(order);
            Order = Math.Max(Order, order); Led();
            if (Entries.TryGetValue(order, out Entry? entry)) entry.Line = line;
            foreach (long gone in Redo) Entries[gone].By = order;
            Redo.Clear(); Undo.Add(order);
        }

        // A line to which an act, an undo or a redo leads is shown, and the host knows from which action on the solver is in which solve.
        private void Led() { dropped.Remove(At.Line); if (SolveAt(Order) != Solve) solves[Order] = Solve; }
        private long SolveAt(long order) => solves.Last(one => one.Key <= order).Value;

        public long Commit(long turns = 1, string kind = "word", string? origin = "typed", string? notice = null)
        {
            long order = Order + 1; bool crossing = kind is "jumble_on" or "jumble_off";
            Entries[order] = new Entry { Class = kind, Letters = crossing ? 0 : turns, Turns = turns, Origin = crossing ? "workspace" : origin, Notice = notice };
            Make(order, crossing ? P3Act.Crossing : origin == "scramble" ? P3Act.Given : P3Act.Turns, crossing ? 0 : turns); State++;
            return order;
        }

        // A new solve: a reset turns back all that was done, and a scramble or an import is the state that the solve begins with.
        public long Begins(string kind = "reset", long turns = 0)
        {
            long order = Order + 1; bool given = kind != "reset"; Entries[order] = new Entry { Class = given ? "word" : kind, Row = kind switch { "reset" => "session.reset", "import" => "session.import", _ => "operation.execute" }, Letters = given ? turns : Way(0).Turns, Turns = turns, Origin = given ? kind : null };
            Make(order, P3Act.Given, Entries[order].Letters, begins: true); State++;
            return order;
        }

        // Steps back inside the newest entry, to its first turns. An act that only went somewhere is none.
        public long Partial(long keep)
        {
            long top = Undo.Last(one => all[one].Act is not (P3Act.Go or P3Act.Open)), of = Entries[top].Class == "partial_undo" ? Entries[top].Of : top, applied = Entries[top].Class == "partial_undo" ? Entries[top].Kept : Entries[top].Letters, order = Order + 1;
            Entries[order] = new Entry { Class = "partial_undo", Row = "session.undo.partial", Letters = applied - keep, Of = of, Kept = keep, Turns = keep };
            Make(order, P3Act.Kept, keep, of); State++;
            return order;
        }

        public void Back(int steps = 1) { for (; steps > 0; steps--) { long order = Undo[^1]; Undo.RemoveAt(Undo.Count - 1); Redo.Add(order); Step step = all[order]; Order++; State++; step.To = At; At = step.Moved ? step.From : At with { Step = step.From.Step }; Led(); } }
        public void Forward(int steps = 1) { for (; steps > 0; steps--) { long order = Redo[^1]; Redo.RemoveAt(Redo.Count - 1); Undo.Add(order); Step step = all[order]; Order++; State++; At = step.To; Led(); } }

        private long Goes(P3Act act, long to, string row, string kind)
        {
            long order = Order + 1; Entries[order] = new Entry { Class = kind, Row = row, Letters = kind == "branch" ? 0 : Way(to).Turns, Origin = null };
            Make(order, act, Entries[order].Letters, to); State++;
            return order;
        }
        public long Return(long to) => Goes(P3Act.Go, to, SolveHistory.ReturnRow, "return");
        public long Opens(long at) => Goes(P3Act.Open, at, SolveTree.OpenRow, "branch");
        public long Selects(long head) => Goes(P3Act.Go, head, SolveTree.SelectRow, "branch");

        public Goal Begin(string name) { if (Goals.Find(one => one.To == null) is { } open) (open.To, open.Version) = (Order, open.Version + 1); Goals.Add(new Goal { Number = Goals.Count + 1, Name = name, From = Order }); Order++; Workspace++; return Goals[^1]; }
        public void End() { Goal open = Goals.Find(one => one.To == null)!; (open.To, open.Version) = (Order, open.Version + 1); Order++; Workspace++; }

        // ----- what tree.rs says -----

        private long Resolved(long step) => all.TryGetValue(step, out Step? found) && found.Act == P3Act.Go ? found.After : step;
        private bool Leads(long end, long step)
        {
            if (step == end) return true;
            end = Resolved(end); Step held = all[step];
            while (all[end].Line != held.Line) { if (all[end].Out is not { } left) return false; end = left.Step; }
            return step == end || step < end && !held.Aside;
        }
        public (TreePlace? Place, string? Why) Going(long to)
        {
            long step = Resolved(to); if (!all.TryGetValue(step, out Step? held)) return (null, "There is no such step.");
            if (held.Solve != Solve) return (null, "This is in another solve.");
            bool Passes(long line) => Leads(heads[line], step);
            long? line = Passes(At.Line) ? At.Line : Passes(Stands) ? Stands : !dropped.Contains(held.Line) ? held.Line : heads.Keys.Where(one => !dropped.Contains(one) && Passes(one)).Select(one => (long?)one).FirstOrDefault();
            return line is { } on ? (new(on, step), null) : (null, "This line is hidden. Show it again first.");
        }
        public (long Back, long Forward, long Turns, long Crossings) Way(long to)
        {
            long from = At.Step, back = 0, forward = 0, turns = 0, crossings = 0; to = Resolved(to);
            while (from != to)
            {
                bool first = from > to; Step step = all[first ? from : to]; if (first) from = step.After; else to = step.After;
                if (step.Act == P3Act.Crossing) crossings++; else if (step.Act is not (P3Act.Go or P3Act.Open) && step.Turns > 0) { if (first) back++; else forward++; turns += step.Turns; }
            }
            return (back, forward, turns, crossings);
        }
        public long SolveOf(long order) => all[order].Solve;
        // Whether an act only went somewhere.
        public bool Moved(long order) => all.TryGetValue(order, out Step? step) && step.Act is P3Act.Go or P3Act.Open;
        // Whether the way of the solver's line has a step; one that a step back took the place of stands with that one.
        public bool OnWay(long order) { long line = all[order].Line; while (all[order].Aside && all.Where(one => one.Key > order && one.Value.Line == line && one.Value.Act is not P3Act.Go).Select(one => (long?)one.Key).FirstOrDefault() is { } after && !Leads(heads[At.Line], order)) order = after; return Leads(heads[At.Line], order); }
        // The lines of the solve that are not a part of that way.
        public IEnumerable<long> Beside() => heads.Keys.Where(line => all[heads[line]].Solve == Solve && line != At.Line && (line == Stands || Names.GetValueOrDefault(line).Name != null || !Leads(heads[At.Line], heads[line])));
        public string? GoalOf(long order) => Goals.LastOrDefault(goal => Has(goal, Made(order))) is { } goal && Page(0, 9999)["goals"]!.AsArray().Any(one => (string)one!["goal"]!["record"]! == "goal/" + goal.Number) ? "goal/" + goal.Number : null;
        public long? Holder(long order) => all.TryGetValue(order, out Step? step) ? step.Line : null;
        public IReadOnlyDictionary<long, long> Heads => heads;
        private long Made(long order) => all[order].Act == P3Act.Kept ? all[order].Of : order;
        private bool OfAGoal(long order) => all[Made(order)].Act is P3Act.Turns or P3Act.Crossing;
        private static bool Has(Goal goal, long made) => made > goal.From && (goal.To is not { } to || made <= to);

        private JsonObject[] GoalList()
        {
            Goal[] goals = Goals.OrderBy(goal => goal.From).ToArray(); var on = goals.Select(_ => new SortedDictionary<long, (long First, long Last, long Steps, long Turns)>()).ToArray();
            int Of(long made) { int low = 0, high = goals.Length; while (low < high) { int middle = (low + high) / 2; if (goals[middle].From < made) low = middle + 1; else high = middle; } return low > 0 && Has(goals[low - 1], made) ? low - 1 : -1; }
            foreach (var (at, step) in all) if (step.Solve == Solve && step is { Aside: false, Turns: > 0, Act: P3Act.Turns or P3Act.Kept } && OfAGoal(at) && Of(Made(at)) is >= 0 and var goal)
                on[goal][step.Line] = on[goal].TryGetValue(step.Line, out var had) ? (had.First, at, had.Steps + 1, had.Turns + step.Turns) : (at, at, 1, step.Turns);
            var way = new List<long>(); for (long at = At.Step; at != 0 && all[at].Solve == Solve; at = all[at].After) way.Add(at);
            way.Reverse();
            var first = new int[goals.Length]; var last = new int[goals.Length]; Array.Fill(first, -1);
            for (int i = 0; i < way.Count; i++) if (OfAGoal(way[i]) && Of(Made(way[i])) is >= 0 and var goal) { if (first[goal] < 0) first[goal] = i; last[goal] = i; }
            return goals.Select((goal, at) => (goal, at)).Where(one => one.goal.To == null || SolveAt(one.goal.From) == Solve || on[one.at].Count > 0).Select(one => GoalRow(one.goal, on[one.at], way, first[one.at], last[one.at])).ToArray();
        }

        // What a goal has among the steps of the way of the solver's line, and then of each other line. Every step counts once, and a step of the way
        // counts also where another line goes on from inside it.
        public string CountOf(Goal goal)
        {
            var way = new HashSet<long>(); for (long at = heads[At.Line]; at != 0 && all[at].Solve == Solve; at = all[at].After) way.Add(at);
            var counted = all.Where(one => one.Value is { Turns: > 0, Act: P3Act.Turns or P3Act.Kept } && (way.Contains(one.Key) || !one.Value.Aside) && one.Value.Solve == Solve && OfAGoal(one.Key) && GoalAt(Made(one.Key)) == goal).ToArray();
            string Said(IEnumerable<KeyValuePair<long, Step>> of) => TreeWords.Counted(of.Count(), of.Sum(one => one.Value.Turns));
            var here = counted.Where(one => way.Contains(one.Key)).ToArray(); if (counted.Length == 0) return goal.To == null ? "no steps yet" : "no steps";
            return string.Join(" \u00b7 ", (here.Length == 0 ? [] : new[] { Said(here) }).Concat(counted.Except(here).GroupBy(one => one.Value.Line).OrderBy(one => one.Key).Select(one => Said(one) + " on " + (Names.GetValueOrDefault(one.Key).Name ?? "line " + one.Key))));
        }
        private Goal? GoalAt(long made) => Goals.LastOrDefault(goal => goal.From < made) is { } goal && Has(goal, made) ? goal : null;

        private JsonObject GoalRow(Goal goal, SortedDictionary<long, (long First, long Last, long Steps, long Turns)> on, List<long> way, int first, int last)
        {
            (long? undo, long? later, string? why) = (null, null, null);
            if (first < 0) why = "No step of this goal is on the way to here.";
            else
            {
                bool Other(long act) => all.TryGetValue(act, out Step? step) && step.Act is not (P3Act.Go or P3Act.Open) && !(OfAGoal(act) && Has(goal, Made(act)));
                int begins = Undo.BinarySearch(Made(way[first])); IEnumerable<long> After(List<long> list, int from) { for (int i = from; i < list.Count; i++) yield return list[i]; }
                long[] others = After(way, last + 1).Where(Other).Concat(begins < 0 ? [] : After(Undo, begins).Where(Other)).Take(1).ToArray();
                if (others.Length > 0) later = others[0]; else if (begins < 0) why = "You went to these steps, so an undo does not reach them. Go to the goal's start."; else undo = begins == 0 ? 0 : Undo[begins - 1];
            }
            return new JsonObject { ["goal"] = goal.Ref, ["name"] = goal.Name, ["done"] = goal.Done, ["from"] = goal.From, ["to"] = goal.To, ["undo"] = undo, ["later"] = later, ["why"] = why,
                ["on"] = new JsonArray(on.Select(one => (JsonNode)new JsonObject { ["line"] = one.Key, ["first"] = one.Value.First, ["last"] = one.Value.Last, ["steps"] = one.Value.Steps, ["turns"] = one.Value.Turns }).ToArray()) };
        }

        private JsonObject LineRow(long line)
        {
            Step head = all[heads[line]]; Step? left = head.Out is { } at ? all[at.Step] : null; var named = Names.TryGetValue(line, out var said) ? said : default;
            return new JsonObject { ["line"] = line, ["leaves"] = head.Out is { } leaves ? new JsonObject { ["line"] = leaves.Line, ["after"] = leaves.Step } : null, ["branch"] = named.Version > 0 ? P3Ref("branch/" + line, named.Version) : null,
                ["name"] = named.Name, ["head"] = heads[line], ["steps"] = head.Steps - (left?.Steps ?? 0), ["turns"] = head.Sum - (left?.Sum ?? 0), ["dropped"] = dropped.Contains(line) };
        }

        private JsonObject? StretchRow(Stretch one) => all.TryGetValue(one.Last, out Step? last) && last.Solve == Solve ? Marked(one) : null;
        private JsonObject Marked(Stretch one)
        {
            long first = parts.TryGetValue(Made(one.First), out var kept) ? kept.Prepend(Made(one.First)).Last(step => Leads(one.Last, step)) : one.First;
            return new JsonObject { ["stretch"] = one.Ref, ["name"] = one.Name, ["line"] = one.Line, ["first"] = one.First, ["last"] = one.Last, ["turns"] = all[one.Last].Sum - all[all[first].After].Sum };
        }

        public JsonObject Page(long from, int limit)
        {
            var rows = heads.Keys.Where(line => all[heads[line]].Solve == Solve).Select(line => (At: line, List: 0, Row: LineRow(line))).Concat(GoalList().Select(goal => (At: (long)goal["from"]!, List: 1, Row: goal))).Concat(Stretches.Where(one => StretchRow(one) != null).Select(one => (At: one.First, List: 2, Row: StretchRow(one)!)))
                .Where(row => row.At >= from).OrderBy(row => row.At).ThenBy(row => row.List).ToArray();
            int end = 0; foreach (var group in rows.GroupBy(row => row.At)) { if (end > 0 && end + group.Count() > limit) break; end += group.Count(); }
            JsonArray List(int list) => new(rows.Take(end).Where(row => row.List == list).Select(row => (JsonNode)row.Row).ToArray());
            return new JsonObject { ["lines"] = List(0), ["goals"] = List(1), ["stretches"] = List(2), ["current"] = new JsonObject { ["line"] = At.Line, ["step"] = At.Step }, ["stands"] = Stands, ["next"] = end < rows.Length ? rows[end].At : null };
        }

        public JsonObject? WayRow(long to)
        {
            if (!all.ContainsKey(to)) return null;
            var (back, forward, turns, crossings) = Way(to); var (place, why) = Going(to);
            why ??= place == At ? "You are there already." : turns > 3_000_000 ? $"This step is {turns} turns away. One way has at most 3000000." : Long ? null : Locks.Count > 0 ? "A closed lock holds what the way there would move." : null; bool possible = why == null;
            if (Long && possible && Locks.Count > 0) why = P3LongWay;
            return new JsonObject { ["back"] = back, ["forward"] = forward, ["turns"] = turns, ["crossings"] = crossings, ["held"] = Long ? new JsonArray() : Locks.DeepClone(), ["possible"] = possible, ["why"] = why };
        }

        // ----- what the host says -----

        private static JsonObject None(string code) => new() { ["unavailable"] = code };
        private JsonObject Hint(long target) => new() { ["hint"] = new JsonObject { ["order"] = Order, ["target"] = target } };
        private long Steps(long target) => target == 0 ? Undo.Count : Undo.BinarySearch(target) is >= 0 and var at ? Undo.Count - 1 - at : Redo.IndexOf(target) is >= 0 and var of ? Redo.Count - of : 0;
        public JsonObject Roll(long target) => Steps(target) is > 0 and var steps ? new JsonObject { ["row"] = "session.rollback", ["args"] = Hint(target), ["confirm"] = Confirms, ["steps"] = steps } : None("KN5:stale.undo_superseded");

        private JsonObject Listed(long order, Entry entry) => new()
        {
            ["entry"] = order, ["line"] = entry.Line, ["event"] = "e" + order, ["class"] = entry.Class, ["row"] = entry.Row, ["caller"] = "shell", ["utc"] = null, ["aids"] = "not recorded", ["letters"] = entry.Letters, ["ended_by"] = entry.By,
            ["origin"] = entry.Origin == null ? null : new JsonObject { ["kind"] = entry.Origin }, ["state"] = entry.By != null ? "replaced" : Undo.Count > 0 && order <= Undo[^1] ? "applied" : "undone", ["witness"] = new JsonObject { ["literal"] = null, ["pre"] = "a", ["post"] = "b" },
            ["partial"] = entry.Of == 0 ? null : new JsonObject { ["entry"] = entry.Of, ["applied"] = entry.Kept }, ["actions"] = new JsonObject { ["rollback"] = Roll(order), ["branch"] = None("KN5:input.row_not_built") }, ["notice"] = entry.Notice ?? "",
        };

        public IEnumerable<JsonNode?> Listing() => Entries.Reverse().Select(one => (JsonNode?)P3Short(Listed(one.Key, one.Value)));

        private JsonObject History(JsonNode asked)
        {
            long before = (long?)asked["before"] ?? long.MaxValue; int limit = (int)asked["limit"]!;
            var page = Entries.Where(one => one.Key < before).Reverse().Take(limit).ToArray(); long head = Undo.LastOrDefault();
            return new JsonObject
            {
                ["version"] = 1, ["history"] = "moves", ["reading"] = Reading, ["revision"] = Revision, ["entries"] = new JsonArray(page.Select(one => (JsonNode)Listed(one.Key, one.Value)).ToArray()), ["cursor"] = Undo.Count, ["length"] = Undo.Count + Redo.Count, ["unrecorded"] = null,
                ["next"] = page.Length > 0 && Entries.Keys.First() < page[^1].Key ? page[^1].Key : null, ["head"] = new JsonObject { ["entry"] = head, ["inside"] = null, ["undo"] = None("KN5:stale.undo_superseded"), ["redo"] = None("KN5:stale.undo_superseded"), ["start"] = Roll(0) },
                ["rollback"] = rolled is var (landed, of, target) ? new JsonObject { ["class"] = "rollback", ["direction"] = "undo", ["gesture"] = "shell/1/1", ["landed"] = landed, ["of"] = of, ["order"] = Order, ["target"] = target, ["resume"] = landed < of ? Roll(target) : null } : null,
            };
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++; JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; Asked.Add(request.Json);
            (string? code, string? message, JsonNode? value) = (null, null, null); bool later = asked["at"] is { } at && !JsonNode.DeepEquals(at, Reading);
            if (later) (code, message) = (P3Changed, "the solve changed since that page");
            else switch (read)
            {
                case "history.page": value = History(asked); break;
                case "history.action" when (string)asked["action"]! == "save": value = new JsonObject { ["row"] = "macro.save", ["args"] = new JsonObject { ["word"] = new JsonObject { ["history"] = new JsonObject { ["first"] = ((JsonNode?)asked["from"] ?? asked["entry"]!).DeepClone(), ["last"] = asked["entry"]!.DeepClone() } } }, ["letters"] = 36 }; break;
                case "history.action": Equal((string)asked["action"]!, "rollback"); value = Roll((long)asked["entry"]!); break;
                case "solve.tree" when asked["way"] is { } way: value = WayRow((long)way); if (value == null) (code, message) = ("KN2:stale.revision_gone", "There is no such step."); break;
                case "solve.tree": value = Page((long?)asked["from"] ?? 0, (int)asked["limit"]!); break;
                default: throw new InvalidOperationException("the host has no reading " + read);
            }
            string answer = new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = Reading, ["refused"] = code == null ? null : new JsonObject { ["code"] = code, ["message"] = message }, ["value"] = value }.ToJsonString();
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            return request.Read(answer, present);
        }

        public CommandReceipt Tell(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, string? message = null)
        {
            string? Next(List<long> stack) => stack.Count == 0 ? null : $"{{\"order\":{Order},\"target\":{stack[^1]}}}";
            CommandReceipt receipt = new K2MacHost().Receipt(outcome, message) with { Sequence = ++sequence, Moment = Moment, Opening = Opening, Row = row, Moves = new HistoryPlace(null, null, Undo.Count, Undo.Count + Redo.Count, Next(Undo), Next(Redo)) };
            Tree?.Take(receipt);
            return receipt;
        }

        // What another input of the window does, with the receipt that the tree gets.
        public void Does(Action act) { act(); rolled = null; Tell(); }
        public void Frames(int frames = 12, bool seen = true) { for (int i = 0; i < frames; i++) Tree!.Step(seen, false); }
        // So many frames that everything is read.
        public void Settle() { for (int i = 0; i < 2000; i++) { int reads = Reads; Tree!.Step(true, false); if (Reads == reads) return; } throw new InvalidOperationException("it never ends to read"); }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) { P3Plain(why); Said.Add(row + ": " + why); }

        // ----- the rows -----

        private (string? Code, string? Why) Run(string row, JsonObject given)
        {
            (string?, string?) No(string why) => ("KN2:input.named_object_invalid", why);
            bool confirmed = (bool?)given["confirm"] == true;
            switch (row)
            {
                case "session.rollback":
                    if ((long)given["hint"]!["order"]! != Order) return ("KN5:stale.undo_superseded", "the history has changed");
                    if (Confirms && !confirmed) return No("letting something go needs confirmation");
                    long target = (long)given["hint"]!["target"]!, steps = Steps(target), goes = Math.Min(steps, Stops ?? steps); bool back = target == 0 || Undo.Contains(target);
                    if (back) Back((int)goes); else Forward((int)goes);
                    rolled = (goes, steps, target);
                    return goes < steps ? No($"the jump stopped after {goes} of {steps} steps") : default;
                case SolveTree.BeginRow: case SolveTree.NameRow: case SolveTree.EndRow: return Goaled(row, given);
                case SolveTree.SelectRow: if (!confirmed) return No("a change of the line needs confirmation"); if (Going((long)given["head"]!) is { Place: null, Why: { } barred }) return No(barred); Selects((long)given["head"]!); return default;
                case SolveTree.OpenRow: if (given.ContainsKey("confirm")) return ("KN5:input.argument_form", "`confirm` is no argument of the row"); long opened = Opens((long)given["at"]!); if (given["name"] is { } own) Names[opened] = (1, (string)own!); return default;
                case SolveTree.LineNameRow: { long line = (long)given["line"]!; string name = (string)given["name"]!; Names[line] = (Names.GetValueOrDefault(line).Version + 1, name.Length == 0 ? null : name); Order++; Workspace++; return default; }
                case SolveTree.TakeRow: { long line = (long)given["line"]!; if (dropped.Contains(line)) return No("This line is hidden. Show it again first."); Stands = line; Order++; Workspace++; return default; }
                case SolveTree.DropRow:
                    { long line = (long)given["line"]!; bool on = (bool)given["on"]!; if (on && line == At.Line) return No("You are on this line."); if (on && counts.ContainsValue(line)) return No("This is the line that counts."); if (on) dropped.Add(line); else dropped.Remove(line); Names[line] = (Names.GetValueOrDefault(line).Version + 1, Names.GetValueOrDefault(line).Name); Order++; Workspace++; return default; }
                case SolveTree.StretchRow:
                    Check(given["line"] != null && given["name"] != null, "the row takes a line and a name"); bool ends = given.ContainsKey("first");
                    if (ends != given.ContainsKey("last")) return ("KN5:input.argument_form", "a stretch has both ends or neither");
                    Stretch? held = given["stretch"] is { } named ? Stretches.Find(one => JsonNode.DeepEquals(one.Ref, named)) : null;
                    if (given.ContainsKey("stretch") && held == null) return No("that stretch has changed since");
                    if (!ends) { Stretches.Remove(held!); Order++; Workspace++; return default; }
                    if ((long)given["first"]! > (long)given["last"]!) return No("a stretch ends before it begins");
                    if (held == null) Stretches.Add(held = new Stretch { Number = Stretches.Count + 1, Version = 0 });
                    (held.Version, held.Line, held.First, held.Last, held.Name) = (held.Version + 1, (long)given["line"]!, (long)given["first"]!, (long)given["last"]!, (string)given["name"]! is { Length: > 0 } text ? text : null);
                    Order++; Workspace++; return default;
                case RecordingCall.Convert or RecordingCall.Play: return default;
                default: throw new InvalidOperationException("no such row: " + row);
            }
        }

        private (string? Code, string? Why) Goaled(string row, JsonObject given)
        {
            if (given.ContainsKey("confirm")) return ("KN5:input.argument_form", "`confirm` is no argument of the row");
            string? name = (string?)given["name"], why = name != null && (name.Length is 0 or > 80 || name.Trim() != name || name.Any(char.IsControl)) ? "A name has 1 to 80 characters on one line, with no space around it." : null;
            if (why != null) return ("KN5:input.argument_form", why);
            if (row == SolveTree.BeginRow) { Begin(name!).Done = (string?)given["done"]; return default; }
            if (Goals.Find(one => one.Ref["record"]!.ToString() == given["goal"]!["record"]!.ToString()) is not { } goal) return ("KN2:stale.revision_gone", "There is no such goal in this session.");
            if (!JsonNode.DeepEquals(goal.Ref, given["goal"])) return ("KN2:stale.revision_gone", "This goal has changed since.");
            if (row == SolveTree.EndRow) { if (goal.To != null) return (null, "This goal has ended already."); goal.To = Order; }
            else { if (goal.Name == name) return (null, "This goal has this name already."); goal.Name = name!; }
            goal.Version++; Order++; Workspace++;
            return default;
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); JsonObject given = JsonNode.Parse(args)!.AsObject();
            Check(confirms == ((bool?)given["confirm"] == true), "a confirmation goes without the solver's second press: " + row); Check(given.All(one => one.Value != null), "an argument that is left out goes as null: " + args);
            if (row != SolveHistory.RollRow) rolled = null;
            string? refused = Refuses ?? Run(row, given).Why; Refuses = null;
            return new SentCall(SentState.Ended) { Receipt = Tell(refused == null ? CommandOutcome.Committed : CommandOutcome.Refused, row, refused) };
        }
    }

    private static JsonObject P3Ref(string record, long version) => new() { ["record"] = record, ["version"] = version };
    // The screen's words: none of the engine's, and none that weighs a line or a step.
    private static void P3Plain(string? words) => Check(words == null || !Regex.IsMatch(words, @"\b(draft|direct|phase|protect\w*|prepare|core|cleanup|better|best|good|recommend\w*|suggest\w*|next|safe|should|branch|KN\d)\b|[`{]", RegexOptions.IgnoreCase), "a word that the window does not use: " + words);

    private static P3Host P3Open(Action<P3Host>? solve = null)
    {
        var host = new P3Host(); solve?.Invoke(host); host.Tree = new SolveTree(host, row => row == "macro.save" ? "Save macro" : null); host.Tell(); host.Settle();
        return host;
    }
    private static IReadOnlyList<TreeRow> P3Rows(SolveTree tree) { var rows = tree.Range(0, tree.Count); foreach (TreeRow row in rows) { P3Plain(row.Words); P3Plain(row.Detail); } return rows; }
    private static TreeRow P3Row(SolveTree tree, string key) { int row = tree.RowOf(key); Check(row >= 0, "no row " + key); TreeRow found = tree.Range(row, 1)[0]; Equal(found.Key, key, "the row is folded away"); return found; }
    private static void P3Yes(P3Host host, string words) { PressQuestion? question = host.Tree!.Question; Equal(question?.Words, words); P3Plain(words); host.Frames(1); host.Tree.Answer(0); host.Settle(); }
    private static string P3Said(P3Host host) { string said = host.Said.LastOrDefault() ?? "nothing"; host.Said.Clear(); return said[(said.IndexOf(": ", StringComparison.Ordinal) + 2)..]; }
    private static string P3Sent(P3Host host) { string sent = string.Join(" | ", host.Sent); host.Sent.Clear(); return sent; }
    private static void P3Nothing(P3Host host, string why) => Equal((host.Sent.Count, host.Tree!.Question), (0, (PressQuestion?)null), why);

    // The solve of the brief, as rust/c600-command/tests/branches.rs makes it: 21 numbers back from 117, and a line that a turn opened at 118.
    private static void P3Brief(P3Host host)
    {
        void Turns(long order, long turns) { host.Entries[order] = new P3Host.Entry { Class = "word", Letters = turns, Turns = turns }; host.Make(order, P3Act.Turns, turns); }
        for (int order = 1; order <= 90; order++) Turns(order, 1);
        foreach (int order in Enumerable.Range(91, 6).Concat(Enumerable.Range(104, 14))) Turns(order, order == 104 ? 6 : order == 91 ? 4 : 5);
        host.Back(14); host.Order = 117; int n = 0;
        foreach (int order in Enumerable.Range(118, 8).Concat(Enumerable.Range(132, 22)).Append(164)) { Turns(order, n < 8 ? 5 : n < 20 ? 7 : 8); n++; }
        host.Stands = 0; host.Names[118] = (1, "other corner");
        host.Goals.Add(new P3Host.Goal { Number = 3, Version = 2, Name = "first ring", From = 90, To = 131 });
        host.Stretches.Add(new P3Host.Stretch { Number = 2, Name = "cycle a", Line = 0, First = 104, Last = 110 });
    }

    private static void P3Same(JsonNode? actual, string expected, string what) => Check(JsonNode.DeepEquals(JsonNode.Parse(actual?.ToJsonString() ?? "null"), JsonNode.Parse(expected)), $"{what}: {actual?.ToJsonString()} is not {expected}");

    // What the tests of the engine record, word for word: branches.rs, and of the host readings/tests.rs.
    private static void P3TheHostTellsWhatTheEngineTells()
    {
        var host = new P3Host(); P3Same(host.Page(0, 500), """{"lines":[{"line":0,"leaves":null,"branch":null,"name":null,"head":0,"steps":0,"turns":0,"dropped":false}],"goals":[],"stretches":[],"current":{"line":0,"step":0},"stands":0,"next":null}""", "a new solve");
        P3Brief(host); JsonObject page = host.Page(0, 500);
        P3Same(page["lines"]![1], """{"line":118,"leaves":{"line":0,"after":96},"branch":{"record":"branch/118","version":1},"name":"other corner","head":164,"steps":31,"turns":212,"dropped":false}""", "the line of the brief");
        P3Same(page["goals"]![0], """{"goal":{"record":"goal/3","version":2},"name":"first ring","done":null,"from":90,"to":131,"undo":null,"later":132,"why":null,"on":[{"line":0,"first":91,"last":117,"steps":20,"turns":100},{"line":118,"first":118,"last":125,"steps":8,"turns":40}]}""", "the goal of the brief");
        P3Same(page["stretches"]![0], """{"stretch":{"record":"stretch/2","version":1},"name":"cycle a","line":0,"first":104,"last":110,"turns":36}""", "the stretch of the brief");
        P3Same(page["current"], """{"line":118,"step":164}""", "where the solver is"); Equal((long)page["stands"]!, 0L);
        P3Same(host.WayRow(117), """{"back":31,"forward":14,"turns":283,"crossings":0,"held":[],"possible":true,"why":null}""", "the way of the brief");

        // a_goal_is_undone_as_a_whole_only_while_no_step_follows_it
        host = new P3Host(); host.Make(1, P3Act.Turns, 1); host.Make(2, P3Act.Turns, 1); host.Goals.Add(new P3Host.Goal { Number = 1, Name = "ring", From = 2, To = 5 });
        foreach (int order in Enumerable.Range(1, 20)) host.Entries[order] = new P3Host.Entry();
        (long?, long?) Row(int goal = 0) { JsonNode row = host.Page(0, 500)["goals"]![goal]!; Check((row["undo"] != null ? 1 : 0) + (row["later"] != null ? 1 : 0) + (row["why"] != null ? 1 : 0) == 1, "one answer"); return ((long?)row["undo"], (long?)row["later"]); }
        Equal(Row(), (null, null)); host.Make(3, P3Act.Turns, 2); host.Make(4, P3Act.Crossing); host.Make(5, P3Act.Turns, 1); Equal(Row(), (2, null)); host.Back(); Equal(Row(), (2, null)); host.Forward(); host.Make(8, P3Act.Turns, 1); Equal(Row(), (null, 8));
        host.Back(); Equal(Row(), (2, null)); host.Make(10, P3Act.Open, of: 5); Equal(Row(), (2, null)); host.Back(); host.Make(12, P3Act.Go, of: 3); Equal(Row(), (2, null)); host.Make(13, P3Act.Turns, 4); Equal(Row(), (null, 13));
        host.Goals.Add(new P3Host.Goal { Number = 2, Name = "after", From = 12 }); Equal(Row(1), (12, null)); host.Make(14, P3Act.Go, of: 5); Equal(Row(), (null, 13));

        // a_partial_undo_takes_the_place_of_its_step_and_opens_no_line: a line of 3 turns and 12, of which 4 stay.
        host = new P3Host(); host.Commit(3); host.Commit(12); host.Goals.Add(new P3Host.Goal { Number = 1, Name = "word", From = 1, To = 2 }); host.Goals.Add(new P3Host.Goal { Number = 2, Name = "after", From = 2 }); host.Order = 3; Equal(host.Partial(4), 4L);
        P3Same(host.Page(0, 500)["goals"]![0]!["on"], """[{"line":0,"first":4,"last":4,"steps":1,"turns":4}]""", "the turns that stay"); Equal(Row(), (1, null)); P3Same(host.Page(0, 500)["goals"]![1]!["on"], "[]", "the goal after it");
        page = host.Page(0, 500); Equal(((long)page["lines"]![0]!["head"]!, (long)page["lines"]![0]!["steps"]!, (long)page["lines"]![0]!["turns"]!), (4, 2, 7)); Equal(host.Way(2), (1L, 1L, 16L, 0L));

        // going_somewhere_keeps_the_line_that_leads_there
        host = new P3Host(); for (int i = 0; i < 9; i++) host.Commit(); host.Back(5); host.Order = 14; host.Commit(); Equal((host.At, host.Stands), (new TreePlace(15, 15), 15L)); host.Opens(2); host.Commit(); Equal((host.At, host.Stands), (new TreePlace(16, 17), 15L));
        Equal((host.Going(1).Place?.Line, host.Going(4).Place?.Line, host.Going(9).Place?.Line), (16, 15, 0)); host.Return(1); host.Commit(); P3Same(host.Page(0, 500)["lines"]![3]!["leaves"], """{"line":0,"after":1}""", "a turn from the way of a trial"); host.Back(2); Equal(host.At, new TreePlace(16, 17));

        // the_goals_give_what_their_rows_take, of the host's tests
        host = new P3Host(); host.Commit(); host.Begin("ring").Done = "when it is closed"; host.Commit(2); JsonNode first = host.Page(0, 500)["goals"]![0]!; Equal(((long)first["from"]!, (long?)first["to"], (long?)first["undo"]), (1, null, 1));
    }

    private static JsonArray P3Recorded(string solve) => JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-tree.json"))!["solves"]!.AsArray().Single(one => (string)one!["name"]! == solve)!["steps"]!.AsArray();

    // Each recorded press again: the port comes to the same tree, the same moves and the same ways as the engine, and the model sends for it what the engine took.
    private static void P3TheRecordedPressesGiveTheRecordedTree()
    {
        int pressed = 0, compared = 0;
        foreach (string solve in new[] { "lines", "solves", "long" })
        {
            P3Host host = P3Open(); SolveTree tree = host.Tree!; long mark = 0;
            foreach (JsonNode? step in P3Recorded(solve))
            {
                string row = (string)step!["row"]!, at = $"{solve}, {row} to {step["order"]}"; JsonNode? args = step["args"]; int turns = (int)step["turns"]!; long Number(string field) => (long)args![field]!;
                // What the model has an act for is pressed there, and the solver says yes where they are asked.
                Action? press = row switch
                {
                    SolveTree.BeginRow => () => tree.Begin((string)args!["name"]!), SolveTree.EndRow => () => tree.End(), SolveTree.OpenRow => () => tree.OpenLine(Number("at"), (string?)args!["name"]), SolveTree.SelectRow => () => tree.Go(Number("head")),
                    SolveTree.LineNameRow => () => tree.NameLine(Number("line"), (string)args!["name"]!), SolveTree.TakeRow => () => tree.TakeLine(Number("line")), SolveTree.DropRow => () => tree.HideLine(Number("line"), (bool)args!["on"]!),
                    SolveTree.StretchRow when args!["stretch"] == null => () => tree.Mark(Number("last"), Number("first")), SolveTree.StretchRow when args!["first"] == null => () => tree.RemoveStretch("stretch/1"), SolveTree.StretchRow => () => tree.NameStretch("stretch/1", (string)args!["name"]!), _ => null,
                };
                if (press != null)
                {
                    press(); if (tree.Question != null) { host.Frames(1); tree.Answer(0); } Equal(host.Said.Count, 0, at + ": " + string.Join(", ", host.Said)); string sent = P3Sent(host); Equal(sent[..sent.IndexOf(' ')], row, at); P3Same(args, sent[(sent.IndexOf(' ') + 1)..], at); pressed++;
                }
                else host.Does(() =>
                {
                    switch (row)
                    {
                        case "": break;
                        case "operation.execute": host.Commit(turns); break;
                        case "jumble.on": host.Commit(0, "jumble_on"); break;
                        case "jumble.twist.menu": host.Commit(turns, "jumble_turn"); break;
                        case "session.undo": host.Back(); break;
                        case "session.redo": host.Forward(); break;
                        case "session.undo.partial": host.Partial(Number("move")); break;
                        case "session.reset": host.Begins(); break;
                        case "session.checkpoint.save": mark = host.At.Step; host.Order++; host.Workspace++; break;
                        case "session.checkpoint.restore": host.Return(mark); break;
                        case "protection.orbit.set": host.Order++; host.Workspace++; break;
                        default: throw new InvalidOperationException("the record has a press that is not known here: " + row);
                    }
                });
                host.Settle(); P3Same(host.Page(0, 500), step["tree"]!.ToJsonString(), at); Equal((host.Order, host.Undo.Count, host.Undo.Count + host.Redo.Count), ((long)step["order"]!, (int)step["cursor"]!, (int)step["length"]!), at);
                // The model stands where nothing turns. An open line and a step back inside the step before it are two acts.
                Equal(host.Way(tree.Here!.Value), (0L, 0L, 0L, 0L), at); Check(!host.Moved(tree.Here!.Value), at); Equal(tree.Note, null, at);
                foreach (JsonNode? read in step["reads"]!.AsArray())
                {
                    JsonNode asked = read!["request"]!, value = read["value"] ?? new JsonObject(); compared++;
                    if (asked["way"] is { } way)
                    {
                        // What the locks hold is the engine's to say, so the port is given it.
                        host.Locks = value["held"]?.DeepClone().AsArray() ?? new JsonArray(); host.Long = false; if ((string?)value["why"] == P3LongWay) (host.Long, host.Locks) = (true, [new JsonObject()]);
                        P3Same(host.WayRow((long)way) ?? new JsonObject(), value.ToJsonString(), at + ", the way to " + way); (host.Long, host.Locks) = (false, new JsonArray());
                    }
                    else if (asked["entry"] is { } entry) { if (read["value"] != null) P3Same(host.Roll((long)entry), value.ToJsonString(), at + ", the jump to " + entry); }
                    else if ((string)asked["read"]! == "history.page")
                        P3Same(new JsonArray(host.Listing().ToArray()), new JsonArray(value["entries"]!.AsArray().Select(one => (JsonNode?)P3Short(one!)).ToArray()).ToJsonString(), at);
                }
            }
        }
        Check(pressed >= 15 && compared > 80, $"{pressed} presses, {compared} answers");
    }

    // Of an entry what the tree is made from.
    private static JsonObject P3Short(JsonNode entry) => new(new[] { "entry", "class", "line", "state", "ended_by", "letters", "partial" }.Select(field => KeyValuePair.Create(field, entry[field]?.DeepClone())));

    // A host that answers what the record has for its moment. Pages of the tree have two rows there, and the whole is beside them.
    private sealed class P3Record(JsonNode step) : IRailHost
    {
        public readonly List<string> Read_ = new(), Said = new(), Sent = new();
        public readonly JsonNode First = step["reads"]![0]!;
        public SolveMoment Moment => SolveMoment.Of("o1", First["revision"]!.ToJsonString())!;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; Read_.Add(request.Json);
            if ((string)asked["read"]! == "solve.tree" && asked["way"] == null) { JsonNode page = First.DeepClone(); page["request"] = asked; page["value"] = step["tree"]!.DeepClone(); return request.Read(page.ToJsonString(), present); }
            // The first page of the moves is asked for with the reading of the tree where that is known: the same moment.
            bool Same(JsonNode one) { JsonNode was = one.DeepClone(), now = asked.DeepClone(); if ((string)was["read"]! == "history.page") (was["at"], now["at"]) = (null, null); return JsonNode.DeepEquals(was, now); }
            return step["reads"]!.AsArray().FirstOrDefault(one => Same(one!["request"]!)) is { } told ? request.Read(Asks(told, asked).ToJsonString(), present) : throw new InvalidOperationException("the record has no answer to " + request.Json);
        }
        private static JsonNode Asks(JsonNode told, JsonNode asked) { JsonNode now = told.DeepClone(); now["request"] = asked.DeepClone(); return now; }
        public string? Prepare() => null;
        public SentCall Send(string row, string args, bool confirms) { Sent.Add(row + " " + args); return new SentCall(SentState.Ended); }
        public void Say(string row, string why) => Said.Add(why);
    }

    // The engine's own answers, as they are: each is read, and the words and the acts that come of them are of its numbers.
    private static void P3TheRecordedAnswersAreRead()
    {
        int ways = 0, refused = 0;
        foreach (string solve in new[] { "lines", "solves", "long" }) foreach (JsonNode? step in P3Recorded(solve).Where(one => one!["reads"]!.AsArray().Count > 0))
        {
            var host = new P3Record(step!); string at = $"{solve}, {step!["order"]}"; TreePage? whole = null;
            foreach (JsonNode? page in step["reads"]!.AsArray().Where(one => (string)one!["read"]! == "solve.tree" && one["request"]!["way"] == null))
            {
                SolveRequest<TreePage> request = TreeRequests.Page(whole, 2); JsonNode asked = JsonNode.Parse(request.Json)!; if (whole == null) asked["at"] = null; Check(JsonNode.DeepEquals(asked, page!["request"]), $"{at}: {request.Json} is not {page["request"]!.ToJsonString()}");
                JsonNode answer = page.DeepClone(); answer["request"] = JsonNode.Parse(request.Json); TreePage told = ((SolveTold<TreePage>)request.Read(answer.ToJsonString(), host.Moment)).Value; whole = whole == null ? told : whole.With(told) ?? throw new InvalidOperationException("a page does not fit: " + at);
            }
            Check(whole is { Next: null, Sound: true }, at);
            int cursor = (int)step["cursor"]!, length = (int)step["length"]!; var tree = new SolveTree(host);
            long? undo = step["reads"]!.AsArray().Where(one => (string)one!["read"]! == "history.page").Select(one => (long?)one!["value"]!["head"]!["entry"]).First();
            tree.Take(new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Sequence = 1, Moment = host.Moment, Opening = "o1", Row = null, Moves = new HistoryPlace(null, null, cursor, length, undo is > 0 ? $"{{\"order\":{step["order"]},\"target\":{undo}}}" : null, null) });
            for (int i = 0; i < 6; i++) tree.Step(true, false);
            Equal((tree.Note, tree.Stale), (null, false), at); Sequence(tree.Lines, whole!.Lines); Sequence(tree.Goals.Select(goal => (goal.Key, goal.Name, goal.Undo, goal.Later, goal.Why)), whole.Goals.Select(goal => (goal.Key, goal.Name, goal.Undo, goal.Later, goal.Why)));
            foreach (TreeRow row in P3Rows(tree)) Check(row.Words.Length > 0, "a row without words: " + row.Key);
            foreach (JsonNode? read in step["reads"]!.AsArray().Where(one => one!["request"]!["way"] != null))
            {
                long to = (long)read!["request"]!["way"]!; JsonNode? way = read["value"], roll = step["reads"]!.AsArray().Single(one => (long?)one!["request"]!["entry"] == to)!["value"]; ways++; host.Said.Clear(); host.Sent.Clear(); tree.Leave(); tree.Go(to); string what = $"{at}, to {to}";
                if (tree.Question is not { } question) { refused++; string why = (string?)way?["why"] ?? (to == tree.Here ? TreeWords.There : TreeWords.NoStepOf); Equal(host.Said.LastOrDefault(), why, what); continue; }
                Check((bool)way!["possible"]!, what); if (way["why"] is { } unsure) Check(question.Words.EndsWith(" " + unsure, StringComparison.Ordinal), $"{what}: {question.Words}");
                tree.Step(true, false); tree.Answer(0); string sent = host.Sent.Single(); bool rolls = sent.StartsWith("session.rollback ", StringComparison.Ordinal);
                if (rolls) P3Same(roll!["args"], sent[17..], what); else { Equal(sent, $"session.branch.select {{\"head\":{to},\"confirm\":true}}", what); Check(question.Words.Contains($"{way["turns"]} turn", StringComparison.Ordinal), $"{what}: {question.Words}"); }
            }
        }
        Check(ways > 40 && refused > 8, $"{ways} ways, {refused} refused");
    }

    private static SolveAnswer<T> P3Given<T>(SolveRequest<T> request, string value) where T : class
    {
        string revision = """{"session":"solve","epoch":1,"identity":"full","mode":"jumble_off","head":"e1","state":1,"workspace":0,"protection":0,"digest":"d"}""";
        return request.Read($"{{\"version\":1,\"read\":\"x\",\"request\":{request.Json},\"opening\":\"o1\",\"revision\":{revision},\"reading\":{{\"order\":1}},\"refused\":null,\"value\":{value}}}", SolveMoment.Of("o1", revision)!);
    }
    private static bool P3Reads<T>(SolveRequest<T> request, string value) where T : class => P3Given(request, value) is SolveTold<T>;

    private static void P3GoalsAreReadStrictly()
    {
        const string ring = """{"goal":{"record":"goal/3","version":2},"name":"first ring","done":null,"from":90,"to":131,"undo":null,"later":132,"why":null,"on":[{"line":0,"first":91,"last":117,"steps":20,"turns":100},{"line":118,"first":118,"last":125,"steps":8,"turns":40}]}""";
        static string All(params string[] goals) => $"{{\"lines\":[{{\"line\":0,\"leaves\":null,\"branch\":null,\"name\":null,\"head\":0,\"steps\":0,\"turns\":0,\"dropped\":false}}],\"goals\":[{string.Join(",", goals)}],\"stretches\":[],\"current\":{{\"line\":0,\"step\":0}},\"stands\":0,\"next\":null}}"; bool Reads(params string[] goals) => P3Reads(TreeRequests.Page(), All(goals));
        TreeGoal goal = ((SolveTold<TreePage>)P3Given(TreeRequests.Page(), All(ring))).Value.Goals[0];
        Equal((goal.Key, goal.Name, goal.Done, goal.From, goal.To, goal.Undo, goal.Later, goal.Open), ("goal/3", "first ring", null, 90, 131, null, 132, false)); Sequence(goal.On, [new TreeSpan(0, 91, 117, 20, 100), new TreeSpan(118, 118, 125, 8, 40)]);
        Equal((goal.Has(90), goal.Has(91), goal.Has(131), goal.Has(132)), (false, true, true, false)); Equal(SolveTree.WhyNoUndo(goal), "Step 132 follows it.");
        Check(Reads(), "no goal is no fault"); Check(Reads(ring, ring.Replace("goal/3", "goal/4").Replace("\"from\":90", "\"from\":131").Replace("\"to\":131", "\"to\":null")), "two goals");
        Check(!Reads(ring.Replace("\"later\":132", "\"later\":null")), "a goal without one of the three"); Check(!Reads(ring.Replace("\"undo\":null", "\"undo\":90")), "a goal with two of the three"); Check(!Reads(ring, ring), "a goal that stands twice");
        Check(!Reads(ring, ring.Replace("goal/3", "goal/4").Replace("\"from\":90", "\"from\":80")), "goals out of their order"); Check(!Reads(ring.Replace("\"first ring\"", "\"\"")), "a goal without a name"); Check(!Reads(ring.Replace("\"to\":131", "\"to\":80")), "a goal that ends before it begins"); Check(!Reads(ring.Replace(",\"why\":null", "")), "a field that is missing");
    }

    private static void P3ThePagesAreReadStrictly()
    {
        var host = new P3Host(); P3Brief(host); string page = host.Page(0, 500).ToJsonString(); SolveRequest<TreePage> first = TreeRequests.Page();
        Equal(first.Json, """{"read":"solve.tree","from":null,"limit":500}"""); TreePage told = ((SolveTold<TreePage>)P3Given(first, page)).Value;
        Equal(told.Lines[1], new TreeLine(118, new TreePlace(0, 96), new TreeRef("branch/118", 1), "other corner", 164, 31, 212, false)); Equal((told.Current, told.Stands, told.Next), (new TreePlace(118, 164), 0, null)); Equal(told.Stretches[0], new TreeStretch(new TreeRef("stretch/2", 1), "cycle a", 0, 104, 110, 36));
        foreach (var (was, now, what) in new[] { ("\"line\":118,\"leaves\"", "\"line\":0,\"leaves\"", "a line twice"), ("\"next\":null", "\"next\":110", "a row that is of the page after it"), ("\"stands\":0,", "", "no line that counts"), ("\"current\":{\"line\":118,", "\"current\":{", "no line where the solver is") })
            Check(page.Contains(was, StringComparison.Ordinal) && !P3Reads(first, page.Replace(was, now)), "it reads: " + what);
        SolveRequest<TreePage> after = TreeRequests.Page(told with { Next = 200 }); Equal(after.Json, """{"read":"solve.tree","from":200,"limit":500,"at":{"order":1}}"""); Check(!P3Reads(after, page), "the first page is no answer to a later one");
        TreePage more = told with { From = 200, Lines = [told.Lines[1] with { Line = 200 }], Goals = [], Stretches = [] }; TreePage before = told with { Next = 200 }; Equal(before.With(more)?.Lines.Count, 3);
        Equal(before.With(more with { Reading = "{}" }), null, "pages of two moments"); Equal(before.With(more with { From = 201 }), null, "another page"); Equal(before.With(more with { Stands = 118 }), null, "the line that counts changed"); Equal(before.With(more with { Goals = told.Goals }), null, "a goal twice");

        string way = host.WayRow(117)!.ToJsonString(); TreeWay far = ((SolveTold<TreeWay>)P3Given(TreeRequests.Way(117), way)).Value; Equal((far.Back, far.Forward, far.Turns, far.Crossings, far.Possible), (31, 14, 283, 0, true)); Equal(far.Words, "back 31 steps and forward 14, 283 turns");
        Check(!P3Reads(TreeRequests.Way(117), way.Replace("\"possible\":true", "\"possible\":false")), "a way that is not possible has a reason");
        // The engine's test gives a holder alone; the answer of a preview has the pieces too.
        host.Locks = JsonNode.Parse("""[{"layer":null,"orbit":3},{"layer":{"record":"lock/2","version":1},"name":"Cross","pieces":[4,5],"more":2}]""")!.AsArray();
        far = ((SolveTold<TreeWay>)P3Given(TreeRequests.Way(117), host.WayRow(117)!.ToJsonString())).Value; Sequence(far.Held.Select(one => one.Name), [OrbitAtlas.Name(3), "Cross"]); Equal(far.Why, "A closed lock holds what the way there would move.");
    }

    // ----- 1: pages -----

    private static void P3PagesAndACommitBetweenThem()
    {
        var random = new Random(3); var host = new P3Host();
        // 40 lines: each leaves some older step by a turn after steps back, or is one that the solver opened.
        while (host.Entries.Count < 5000)
        {
            if (host.Heads.Count < 40 && host.Entries.Count >= 120 * host.Heads.Count) { if (random.Next(3) == 0) host.Opens(host.Entries.Keys.ElementAt(random.Next(host.Entries.Count))); else host.Back(1 + random.Next(Math.Min(60, host.Undo.Count - 1))); }
            if (host.Goals.Count < 520 && host.Entries.Count % 9 == 0) host.Begin("goal " + (host.Goals.Count + 1)); host.Commit(1 + random.Next(6));
        }
        foreach (long line in host.Heads.Keys) host.Stretches.Add(new P3Host.Stretch { Number = host.Stretches.Count + 1, Line = line, First = host.Heads[line], Last = host.Heads[line] });
        Equal(host.Heads.Count, 40); host.Tree = new SolveTree(host); host.Tell(); SolveTree tree = host.Tree;
        int Pages() => host.Asked.Count(one => one.StartsWith("{\"read\":\"solve.tree\",\"from\"", StringComparison.Ordinal));
        host.Frames(1); Equal(Pages(), 1); Equal((tree.Lines.Count, tree.Goals.Count, tree.Count), (0, 0, 1), "a part of the tree looks like the whole");
        // A commit between the first page and the second, and another one under the second.
        host.Does(() => host.Commit(2)); host.Meanwhile = () => host.Does(() => host.Commit(3)); host.Settle(); Check(Pages() >= 3, "the pages are not begun again");
        Sequence(tree.Lines.Select(line => line.Line), host.Heads.Keys); Sequence(tree.Goals.Select(goal => goal.Name), host.Goals.Select(goal => goal.Name)); Sequence(tree.Stretches.Select(one => one.Key), host.Stretches.OrderBy(one => one.First).Select(one => "stretch/" + one.Number));
        // The choice, the folds and the place are kept by the number of the step over another commit between two pages.
        long step = host.Undo[host.Undo.Count / 2]; Equal(tree.Reveal(step), null); tree.Scroll(tree.RowOf(SolveTree.StepKey(step))); string folded = string.Join(",", tree.Goals.Where(tree.Folded).Select(goal => goal.Key));
        host.Does(() => host.Commit(1)); host.Frames(1); host.Does(() => host.Commit(1)); host.Settle();
        Equal(tree.Chosen, SolveTree.StepKey(step)); Equal(tree.Range((int)tree.Top, 1)[0].Key, SolveTree.StepKey(step), "the list moved"); Equal(string.Join(",", tree.Goals.Where(tree.Folded).Select(goal => goal.Key)), folded);
    }

    private static void P3Unfold(SolveTree tree) { for (int i = 0; i < 4; i++) foreach (TreeRow row in tree.Range(0, tree.Count).Where(row => row.Folded).ToArray()) tree.Toggle(row.Key); }

    // Random acts: whatever the solver did, each step of the solve stands in the list once, with its state, on its own line, and each line at one place.
    private static void P3TheListHasEveryStepOnce()
    {
        int listed = 0, elsewhere = 0, beside = 0, nested = 0;
        for (int seed = 1; seed <= 24; seed++)
        {
            // The first seeds only make, undo and redo; later ones go to other steps, open lines and begin new solves too.
            var random = new Random(seed); P3Host host = P3Open(); SolveTree tree = host.Tree!; bool goes = seed > 6, opens = seed > 12, begins = seed > 18;
            long? Any() { long[] steps = host.Entries.Keys.Where(one => host.SolveOf(one) == host.Solve && !host.Moved(one)).ToArray(); return steps.Length == 0 ? null : steps[random.Next(steps.Length)]; }
            for (int act = 0; act < 150; act++)
            {
                host.Does(() =>
                {
                    switch (random.Next(15))
                    {
                        case 0 or 1 when host.Undo.Count > 0: host.Back(1 + random.Next(Math.Min(8, host.Undo.Count))); break;
                        case 2 when host.Redo.Count > 0: host.Forward(1 + random.Next(host.Redo.Count)); break;
                        case 3 when host.Undo.Count > 0 && host.Undo[^1] == host.At.Step && host.Entries[host.Undo[^1]] is { Letters: > 1, Class: "word", Origin: "typed" }: host.Partial(random.Next(3) == 0 ? 0 : random.Next((int)host.Entries[host.Undo[^1]].Letters)); break;
                        case 4: host.Begin("goal " + act); break;
                        case 5 when host.Goals.Any(goal => goal.To == null): host.End(); break;
                        case 6: host.Commit(1, random.Next(2) == 0 ? "jumble_on" : "jumble_off"); break;
                        case 7 when goes && Any() is { } to: if (random.Next(2) == 0) host.Return(to); else host.Selects(to); break;
                        case 8 when opens && Any() is { } at: host.Opens(at); break;
                        case 9 when begins && random.Next(4) == 0: if (random.Next(2) == 0) host.Begins(); else host.Begins("scramble", 9); break;
                        default: host.Commit(1 + random.Next(9)); break;
                    }
                });
                // Sometimes the next act comes before all is read.
                if (random.Next(3) > 0) host.Frames(1 + random.Next(3));
                if (act % 10 != 9) continue;
                host.Settle(); P3Unfold(tree); var rows = P3Rows(tree); string when = $"seed {seed}, act {act}"; TreeRow[] steps = rows.Where(row => row.Kind == TreeRowKind.Step).ToArray();
                Sequence(steps.Select(row => row.Entry!.Entry).Order(), host.Entries.Keys.Where(one => host.SolveOf(one) == host.Solve && one != host.Solve && !host.Moved(one)), "a step is missing or stands twice: " + when);
                int away = host.Entries.Keys.Count(one => host.SolveOf(one) != host.Solve && !host.Moved(one)); elsewhere += away; Equal(rows.Where(row => row.Kind == TreeRowKind.Elsewhere).Sum(row => int.Parse(row.Words.Split(' ')[0], CultureInfo.InvariantCulture)), away, "the steps of other solves are not said: " + when);
                // The step where the solver stands is the one to which nothing turns, and no other row says "here".
                Equal(host.Way(tree.Here!.Value), (0L, 0L, 0L, 0L), $"step {tree.Here} is not where the solver is: {when}"); Check(!host.Moved(tree.Here!.Value), "the solver stands at an act that is no step: " + when); Equal(rows.Count(row => row.Here), 1, when); Equal((tree.HereLine, tree.CountsLine, tree.Start), (host.At.Line, host.Stands, host.Solve), when);
                TreeLine? under = null; listed += steps.Length;
                foreach (TreeRow row in rows)
                {
                    if (row.Line != null) under = row.Line; else if (row.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal) under = null;
                    if (row.Kind != TreeRowKind.Step) continue;
                    long entry = row.Entry!.Entry; bool on = host.OnWay(entry); Equal((row.Entry.State, row.Depth == 0), (host.Entries[entry].By != null ? "replaced" : host.Undo.Contains(entry) ? "applied" : "undone", on), $"step {entry}: {when}");
                    if (!on) { beside++; Equal(under?.Line, host.Holder(entry), $"step {entry} stands under another line: {when}"); }
                }
                Sequence(rows.Where(row => row.Line != null).Select(row => row.Line!.Line).Order(), host.Beside(), "a line is missing or stands twice: " + when);
                // A line that leaves the way stands between the step after which it does and the one that follows there; one that leaves another line stands below that one.
                TreeLine LineOf(long line) => tree.Lines.First(one => one.Line == line);
                // Of a line whose first steps are on the way, the step after which the way goes on upon another one.
                long Left(TreeLine line) { long least = long.MaxValue; for (TreeLine one = LineOf(host.At.Line); one.Leaves is { } from; one = LineOf(from.Line)) { least = Math.Min(least, from.Step); if (from.Line == line.Line) return least; } return line.Leaves?.Step ?? 0; }
                TreeLine? root = null; for (int i = 0; i < rows.Count; i++)
                {
                    if (rows[i].Line is not { } line) continue;
                    long Step(IEnumerable<TreeRow> of, long none) => of.FirstOrDefault(row => row is { Kind: TreeRowKind.Step, Depth: 0 })?.Entry!.Entry ?? none;
                    if (rows[i].Depth == 1) { root = line; long left = Left(line); Check(Step(rows.Skip(i), 0) <= left && left < Step(rows.Take(i).Reverse(), long.MaxValue), $"{line.Key} does not stand where it leaves the way: {when}"); }
                    else { TreeLine? up = line; while (up != null && up.Line != root?.Line) up = tree.Lines.FirstOrDefault(one => one.Line == up.Leaves?.Line); Check(up != null, $"{line.Key} stands below another line than the one that it left: {when}"); Equal(rows.Take(i).Last(row => row.Line != null && row.Depth < rows[i].Depth) is { Line: var over } above ? (over?.Line, above.Depth) : default, (line.Leaves!.Line, rows[i].Depth - 1), $"{line.Key} does not stand under its own line: {when}"); nested++; }
                }
                foreach (TreeGoal one in tree.Goals) Equal(tree.CountsOf(one), host.CountOf(host.Goals.Single(goal => "goal/" + goal.Number == one.Key)), $"what {one.Key} has: {when}");
                // No step without a goal looks like one of the goal above it.
                string? head = null; foreach (TreeRow row in rows) { if (row.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal) head = row.Key; else if (row is { Kind: TreeRowKind.Step, Depth: 0 }) Equal(head?.StartsWith("none/", StringComparison.Ordinal) == false ? head : null, host.GoalOf(row.Entry!.Entry), $"step {row.Entry.Entry} and its goal: {when}"); }
                Sequence(rows.Where(row => row.Goal != null).Select(row => row.Key), host.Page(0, 9999)["goals"]!.AsArray().Reverse().Select(goal => (string)goal!["goal"]!["record"]!), when); Equal((rows.Count(row => row.Kind == TreeRowKind.Start), tree.Total, tree.Note), (1, steps.Count(row => row.Depth == 0), null), when);
                // How far each step is, as the host's own undo would go; but not over an act that went somewhere.
                foreach (long entry in host.Undo.Concat(host.Redo).Append(0).Where(entry => entry != host.Undo.LastOrDefault()))
                {
                    long[] back = host.Undo.Where(one => one > entry && !host.Redo.Contains(entry)).ToArray(), forward = host.Redo.Contains(entry) ? host.Redo.Where(one => one <= entry).ToArray() : []; if (back.Concat(forward).Any(host.Moved)) { Equal(tree.Far(entry), null, $"step {entry}: {when}"); continue; }
                    TreeWay way = tree.Far(entry)!; Equal((way.Back, way.Forward, way.Turns), (back.LongLength, forward.LongLength, back.Concat(forward).Sum(one => host.Entries[one].Letters)), when + ", to step " + entry);
                }
            }
        }
        Check(listed > 5000 && elsewhere > 500 && beside > 2000 && nested > 100, $"{nested} nested lines, {listed} steps, {elsewhere} of other solves, {beside} on other lines: too few to say anything");
    }

    // ----- 2: here and counts -----

    private static void P3HereAndCounts()
    {
        P3Host host = P3Open(P3Brief); SolveTree tree = host.Tree!;
        Equal((tree.HereLine, tree.CountsLine, tree.ShownLine), (118, 0, 118)); Sequence(tree.ShownMarks, ["here"]);
        // In the closed goal the other line is counted, and its row is in the open one.
        TreeGoal ring = tree.Goals[0]; Equal(P3Row(tree, "goal/3").Detail, "14 steps, 69 turns \u00b7 14 steps, 71 turns on line 0 \u00b7 1 line in it"); Equal(tree.RowOf("line/0"), tree.RowOf("goal/3")); tree.Toggle("goal/3"); TreeRow other = P3Row(tree, "line/0"); Sequence(other.Marks, ["counts"]); Equal((other.Words, other.Detail), ("line 0", "110 steps, 190 turns"));
        // Neither of the two can be hidden, each with its own reason; also where the press comes before the row was drawn anew.
        tree.HideLine(118); Equal(P3Said(host), "You are on this line."); tree.HideLine(0); Equal(P3Said(host), "This is the line that counts."); P3Nothing(host, "a line that stays is hidden"); Equal((tree.WhyKept(118), tree.WhyKept(0)), ("You are on this line.", "This is the line that counts."));
        // What a goal has is of the line that is shown, and of the other one by its name.
        Equal(tree.CountsOf(ring), "14 steps, 69 turns \u00b7 14 steps, 71 turns on line 0");
        tree.Look(0); Equal((tree.ShownLine, tree.HereLine), (0, 118)); Sequence(tree.ShownMarks, ["counts"]); Equal(tree.CountsOf(ring), "20 steps, 100 turns \u00b7 8 steps, 40 turns on other corner"); Sequence(P3Row(tree, "goal/3").Detail.Split(" \u00b7 ")[..1], ["20 steps, 100 turns"]);
        Sequence(P3Row(tree, "line/118").Marks, ["here"]); Equal(P3Row(tree, "step/117").Late, true, "a step of the other line is none that the solver is past"); Equal(P3Row(tree, "step/96").Late, false); P3Nothing(host, "to look at a line goes nowhere");
        tree.Look(null); Equal(tree.ShownLine, 118);
        // Taken: now one line is both. The older one can go.
        tree.TakeLine(118); Equal(P3Sent(host), """session.branch.take {"line":118}"""); host.Settle(); Equal((tree.HereLine, tree.CountsLine), (118, 118)); Sequence(tree.ShownMarks, ["here", "counts"]); tree.HideLine(0); Equal(P3Sent(host), """session.branch.drop {"line":0,"on":true}""");
    }

    // Never: the line that counts or the place of the solver is out of sight.
    private static void P3BothMarksAreAlwaysInSight()
    {
        // A line from the newest step: the line that counts has no step beside the way, and still its row.
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(1); }); SolveTree tree = host.Tree!; tree.OpenLine(tree.Here!.Value, "trial"); host.Settle(); host.Does(() => host.Commit(2)); host.Settle(); Equal((tree.HereLine, tree.CountsLine), (3, 0)); TreeRow counts = P3Row(tree, "line/0"); Sequence(counts.Marks, ["counts"]); Equal(counts.Detail, "2 steps, 4 turns"); Equal(P3Rows(tree).Count(row => row.Kind == TreeRowKind.Step), 3, "its steps stand twice");
        tree.Look(0); Sequence(P3Row(tree, "line/3").Marks, ["here"]); tree.Look(null);
        // In a closed goal: its head says both.
        host = P3Open(solve => { solve.Begin("ring"); solve.Commit(3); solve.Commit(1); solve.Commit(1); solve.Begin("cross"); solve.Commit(5); solve.Back(2); }); tree = host.Tree!; TreeRow head = P3Row(tree, "goal/1"); Equal((head.Folded, head.Here), (true, true)); Sequence(head.Marks, ["here"]); tree.Toggle("goal/1"); Equal((P3Row(tree, "goal/1").Here, P3Row(tree, "step/3").Here), (false, true));
        host = P3Open(P3Brief); Sequence(P3Row(host.Tree!, "goal/3").Marks, ["counts"]);
    }

    // ----- 3: go here -----

    private static void P3GoHereOnTheOwnWay()
    {
        P3Host host = P3Open(solve => { for (int i = 1; i <= 20; i++) solve.Commit(i % 4 + 1); }); SolveTree tree = host.Tree!;
        tree.Go(8); PressQuestion question = tree.Question!; Equal(question.Words, "Go back 12 steps, 30 turns?"); Sequence(question.Answers, ["Go"]); Equal(question.Leave, "Stay"); Equal(host.Sent.Count, 0, "it goes without the question");
        // The same press twice: the second one came before the words were on the screen.
        tree.Answer(0); Equal((host.Sent.Count, P3Said(host)), (0, SolveHistory.NotAsked), "a yes to words that nobody saw"); tree.Answer(null); Equal((tree.Question, host.Sent.Count), ((PressQuestion?)null, 0)); tree.Answer(0); Equal(host.Sent.Count, 0, "an answer without a question");
        tree.Go(8); P3Yes(host, "Go back 12 steps, 30 turns?"); Equal(P3Sent(host), """session.rollback {"hint":{"order":20,"target":8}}"""); Equal((tree.Here, host.Undo.Count), (8, 8)); host.Settle();
        tree.Go(11); P3Yes(host, "Go forward 3 steps, 9 turns?"); Equal(tree.Here, 11L); tree.Go(0); P3Yes(host, "Go back 11 steps, 29 turns?"); Equal((tree.Here, P3Row(tree, "step/0").Here), (0, true), "the start goes from the list while the host is asked"); P3Sent(host);
        tree.Go(0); Equal(P3Said(host), "You are there already."); tree.Go(99); Equal(P3Said(host), "There is no such step."); P3Nothing(host, "a step that is not there");
        // Over a change of Jumble, which the words say; and with a lock that the way opens.
        host = P3Open(solve => { solve.Commit(3); solve.Commit(1, "jumble_on"); solve.Commit(2, "jumble_word"); solve.Commit(1, "jumble_off"); solve.Commit(4); }); tree = host.Tree!;
        tree.Go(3); P3Yes(host, "Go back 2 steps, 4 turns? Jumble changes on the way."); host.Settle(); host.Confirms = true; host.Does(() => host.Workspace++); host.Settle(); host.Sent.Clear();
        tree.Go(1); P3Yes(host, "Go back 2 steps, 2 turns? Jumble changes on the way. It opens what is locked."); Equal(P3Sent(host), """session.rollback {"hint":{"order":7,"target":1},"confirm":true}"""); host.Settle(); tree.Go(5); Equal(tree.Question!.Words, "Go forward 4 steps, 6 turns? Jumble changes 2 times on the way. It opens what is locked.");
        // The host's own reason why not, and a step that was replaced.
        host = P3Open(solve => { for (int i = 0; i < 6; i++) solve.Commit(); solve.Back(3); solve.Commit(); }); tree = host.Tree!; tree.Go(5); P3Yes(host, "Go back 1 step and forward 2, 3 turns? It is on \u201cline 0\u201d."); Equal(P3Sent(host), """session.branch.select {"head":5,"confirm":true}"""); host.Settle(); host.Busy = "another step is on its way"; tree.Go(1); Equal(P3Said(host), "another step is on its way"); P3Nothing(host, "a busy solve is asked");
    }

    private static void P3GoHereToAnotherLine()
    {
        P3Host host = P3Open(P3Brief); SolveTree tree = host.Tree!;
        tree.Go(117); P3Yes(host, "Go back 31 steps and forward 14, 283 turns? It is on \u201cline 0\u201d."); Equal(P3Sent(host), """session.branch.select {"head":117,"confirm":true}"""); host.Settle(); Equal((tree.HereLine, tree.Here), (0, 117)); Equal((host.At.Line, host.Entries.Count), (0, 142));
        // On the same line, but behind the going: an undo would take the going back. So it goes as the engine counts the way.
        tree.Go(100); Equal(P3Said(host), "There is no such step."); tree.Go(104); P3Yes(host, "Go back 13 steps, 65 turns?"); Equal(P3Sent(host), """session.branch.select {"head":104,"confirm":true}"""); host.Settle(); Equal(tree.Here, 104L);
        // Held by a lock: no question, the engine's reason, and the lock lights up until something else is chosen.
        host.Locks = JsonNode.Parse("""[{"layer":{"record":"lock/2","version":1},"name":"Cross"}]""")!.AsArray(); host.Does(() => host.Workspace++); host.Settle(); tree.Go(164); Equal(P3Said(host), "A closed lock holds what the way there would move."); Sequence(tree.Held.Select(one => one.Key), ["lock/2"]); P3Nothing(host, "a way that a lock holds"); tree.Choose(5); Equal(tree.Held.Count, 0);
        // A rollback on the solver's own way is held the same way.
        P3Host own = P3Open(solve => { for (int i = 0; i < 9; i++) solve.Commit(); }); own.Locks = JsonNode.Parse("""[{"layer":null,"orbit":3}]""")!.AsArray(); own.Tree!.Go(2); Equal(P3Said(own), "A closed lock holds what the way there would move."); P3Nothing(own, "a rollback that a lock holds"); Sequence(own.Tree.Held.Select(one => one.Name), [OrbitAtlas.Name(3)]);
        // Longer than one way of the engine.
        host = P3Open(solve => { solve.Commit(3_000_000); solve.Commit(2); solve.Opens(0); solve.Commit(1); }); host.Tree!.Go(2); Equal(P3Said(host), "This step is 3000003 turns away. One way has at most 3000000."); P3Nothing(host, "a way that is too long");
        // Over a change of Jumble.
        host = P3Open(solve => { solve.Commit(3); solve.Commit(1, "jumble_on"); solve.Commit(2, "jumble_word"); solve.Opens(1); solve.Commit(5); }); host.Tree!.Go(3); Equal(host.Tree.Question!.Words, "Go back 1 step and forward 1, 7 turns? It is on \u201cline 0\u201d. Jumble changes on the way.");
    }

    // Never: the words say less than the solver finds out. A way can be so long that the engine asks the locks only when they go.
    private static void P3ALongWayIsSaid()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(40_000); solve.Return(1); solve.Commit(2); solve.Begin("ring"); solve.Commit(1); }); SolveTree tree = host.Tree!; (host.Long, host.Locks) = (true, [new JsonObject()]); host.Does(() => host.Workspace++); host.Settle();
        tree.Go(2); P3Yes(host, "Go back 2 steps and forward 1, 40003 turns? It is on \u201cline 0\u201d. " + P3LongWay); Equal(P3Sent(host), """session.branch.select {"head":2,"confirm":true}"""); host.Back(); host.Tell(); host.Settle();
        tree.UndoGoal("goal/1"); Equal(tree.Question!.Words, "Undo \u201cring\u201d? It goes back 1 step, 1 turn. " + P3LongWay); tree.OpenLine(2); Equal(tree.Question!.Words, "Open a line at step 2? It goes back 2 steps and forward 1, 40003 turns. " + P3LongWay);
    }

    // Opening a line is no step: the solver stands at the step where they did it, and that row says so.
    private static void P3TheStepWhereTheSolverStands()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(5); solve.Commit(2); solve.Opens(2); }); SolveTree tree = host.Tree!;
        Equal((tree.Here, tree.HereLine, tree.CountsLine), (2, 4, 0)); Sequence(P3Row(tree, "step/2").Marks, ["here"]); Equal(tree.RowOf("step/4"), -1, "the act that opened the line looks like a step"); Equal((tree.Total, tree.PlaceOf(tree.Here!.Value)), (2, 2)); tree.Go(2); Equal(P3Said(host), TreeWords.There); Equal(P3Row(tree, "step/2").Late, false);
        // Two lines opened one after the other, and a step back inside the step before them: where that is undone the solver is in the middle of nothing, but at that step.
        host = P3Open(solve => { solve.Commit(3); solve.Commit(5); solve.Opens(2); solve.Opens(2); }); tree = host.Tree!; Equal(tree.Here, 2L); host.Does(() => host.Partial(1)); host.Settle(); Equal((tree.Here, host.At.Line), (5, 4)); host.Does(() => host.Back()); host.Settle(); Equal((tree.Here, host.Way(2).Turns), (2, 0)); host.Does(() => host.Back()); host.Settle(); Equal(tree.Here, 2L);
        // At the start of the solve.
        host = P3Open(solve => { solve.Commit(3); solve.Opens(0); }); Equal((host.Tree!.Here, P3Row(host.Tree, "step/0").Here), (0, true));
    }

    // After a scramble, a reset or an import a new solve begins. What was before it is none of its steps, and the list says how much there is.
    private static void P3AnotherSolve()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(2); solve.End(); solve.Begins("scramble", 1000); }); SolveTree tree = host.Tree!; long began = host.Solve;
        Equal((tree.Start, tree.Here, tree.Total, tree.Missing, tree.Goals.Count), (began, began, 0, 0, 0)); var rows = P3Rows(tree); Sequence(rows.Select(row => row.Kind), [TreeRowKind.Start, TreeRowKind.Elsewhere]); Equal((rows[0].Words, rows[0].Here, rows[1].Words), ("Start of the solve", true, "2 steps of an earlier solve")); Check(rows[0].Detail.Contains("scramble", StringComparison.OrdinalIgnoreCase), "what the solve begins with: " + rows[0].Detail);
        foreach (long step in new long[] { 1, 3 }) { tree.Go(step); Equal(P3Said(host), "This is in another solve."); Equal(tree.Reveal(step), "This is in another solve."); } tree.Go(0); Equal(P3Said(host), "This is in another solve."); P3Nothing(host, "a step of another solve"); Equal(tree.Find("3").Keys.Count, 0, "a step of another solve is found");
        host.Does(() => host.Commit(4)); host.Does(() => host.Commit(1)); host.Settle(); Equal((tree.Total, tree.PlaceOf(tree.Here!.Value), tree.StepAt(0), tree.PlaceOf(began)), (2, 2, began, 0)); tree.Choose(tree.Here!.Value); tree.Walk(-9); Equal(tree.Chosen, SolveTree.StepKey(began)); tree.Move(9); Equal(tree.Chosen, SolveTree.StepKey(began), "the row that only says something is chosen");
        tree.Go(began); P3Yes(host, "Go back 2 steps, 5 turns?"); Equal(tree.Here, began); host.Settle(); tree.Drag(began); Equal(tree.Pointer, "Start of the solve \u00b7 here"); tree.Leave();
        // An undo of the scramble leads back into the solve before it, which has its goal again; the later solve is not lost.
        host.Does(() => host.Back()); host.Settle(); Equal((tree.Start, tree.Here, tree.Total, tree.Goals.Count), (0, 3, 2, 1)); rows = P3Rows(tree); Equal((rows[0].Kind, rows[0].Words, rows[^1].Words), (TreeRowKind.Elsewhere, "3 steps of a later solve", "Start of the session")); Check(rows.All(row => row.Kind != TreeRowKind.Elsewhere || row.Key == "solves/after"), "two rows of one word");
    }

    private static void P3NoGoal()
    {
        // Without a goal there is no head at all.
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(2); }); SolveTree tree = host.Tree!; Check(P3Rows(tree).All(row => row.Kind is TreeRowKind.Step or TreeRowKind.Start), "a head without a goal in the solve");
        host.Does(() => host.Begin("ring")); host.Does(() => host.Commit(4)); host.Does(() => host.End()); host.Does(() => host.Commit(7)); host.Does(() => host.Commit(12)); host.Does(() => host.Partial(5)); host.Does(() => host.Begin("cross")); host.Does(() => host.Commit(1)); host.Settle();
        Sequence(P3Rows(tree).Select(row => row.Key), ["goal/2", "step/10", "none/goal/1", "step/8", "step/7", "step/6", "goal/1", "none/first", "step/2", "step/1", "step/0"]); TreeRow loose = P3Row(tree, "none/goal/1"); Equal((loose.Words, loose.Detail, loose.Folded, loose.Goal, loose.Offer, loose.Marks.Count), ("no goal", "2 steps, 12 turns", false, null, GoalOffer.None, 0)); Equal(P3Row(tree, "none/first").Detail, "2 steps, 5 turns");
        // It folds like a goal, its fold is the solver's own, and a step in it is found.
        tree.Toggle("none/first"); Equal((P3Row(tree, "none/first").Folded, tree.RowOf("step/1")), (true, tree.RowOf("none/first"))); tree.Choose(1); Equal(P3Row(tree, "none/first").Inside, true); host.Does(() => host.Commit(1)); host.Settle(); Equal(P3Row(tree, "none/first").Folded, true); Equal(tree.Reveal(1), null); Equal(P3Row(tree, "none/first").Folded, false);
        // What is not read yet is not counted.
        host = new P3Host(); for (int i = 0; i < 300; i++) host.Commit(); host.Begin("ring"); host.Commit(); host.Tree = tree = new SolveTree(host); host.Tell(); host.Frames(2); Equal((P3Row(tree, "none/first").Detail, tree.Missing > 0), ("", true)); host.Settle(); Equal(P3Row(tree, "none/first").Detail, "300 steps, 300 turns");
        // Left and Right.
        host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Back(); solve.Commit(2); }); tree = host.Tree!; tree.Choose(tree.Here!.Value); Equal(tree.Fold(false), false, "Right on a step has nothing to open"); Equal((tree.Fold(true), tree.Chosen), (true, "goal/1")); Equal((tree.Fold(true), P3Row(tree, "goal/1").Folded), (true, true)); Equal(tree.Fold(true), false); Equal((tree.Fold(false), P3Row(tree, "goal/1").Folded), (true, false)); Equal(tree.Fold(false), false);
        tree.Choose("line/0"); Equal((tree.Fold(true), tree.Fold(false), P3Row(tree, "line/0").Folded), (false, true, false)); tree.Choose(4); Equal((P3Row(tree, "step/4").Depth, tree.Fold(true), tree.Chosen), (1, true, "line/0")); tree.Choose("step/0"); Equal((tree.Fold(true), tree.Fold(false)), (false, false)); P3Nothing(host, "a fold is no act");
    }

    private static void P3GoalOffers()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Begin("cross"); solve.Commit(5); solve.Begin("empty"); }); SolveTree tree = host.Tree!; (GoalOffer, string?) Of(int goal) => P3Row(tree, "goal/" + goal) is var row ? (row.Offer, row.Why) : default;
        Equal(Of(2), (GoalOffer.Undo, null)); Equal(Of(1), (GoalOffer.Start, "Step 6 follows it.")); Equal(Of(3), (GoalOffer.None, "No step of this goal is on the way to here."));
        // Delete asks and Enter says yes; where a step follows the row's other offer goes to the goal's start.
        tree.Choose("goal/1"); Equal(tree.Delete(), true); Equal(P3Said(host), "Step 6 follows it."); P3Nothing(host, "steps of another goal would go too"); tree.Press(Of(1).Item1, "goal/1"); Equal(tree.Question?.Words, "Go back 3 steps, 10 turns?"); tree.Answer(null);
        tree.Choose("goal/2"); Equal(tree.Delete(), true); P3Yes(host, "Undo \u201ccross\u201d? It goes back 1 step, 5 turns."); Equal((P3Sent(host), tree.Here), ("""session.rollback {"hint":{"order":7,"target":4}}""", 4)); host.Settle(); Equal(Of(1), (GoalOffer.Undo, null)); tree.Press(GoalOffer.None, "goal/3"); tree.Choose(1); Equal(tree.Delete(), false, "Delete on a step"); P3Nothing(host, "an offer that there is none of");
        // A rollback over acts that went somewhere: the words have the engine's count of the way, which is not that of the acts.
        host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Opens(3); solve.Commit(1); }); tree = host.Tree!; tree.UndoGoal("goal/1"); P3Yes(host, "Undo \u201cring\u201d? It goes back 2 steps, 5 turns. It undoes 3 acts, also those that went to another step."); Equal(P3Sent(host), """session.rollback {"hint":{"order":5,"target":1}}"""); Equal((host.At.Step, host.Undo.Count), (1, 1));
    }

    private static void P3TheNameField()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(1); }); SolveTree tree = host.Tree!; int changed = 0; tree.Changed += () => changed++; tree.EnterField(); tree.Write("x"); Equal(tree.Field, null);
        tree.NewGoal(); Equal((tree.Field, tree.FieldNote, changed), (new TreeField(null, "", ""), null, 1)); tree.EnterField(); Equal((P3Said(host), tree.Field != null), (TreeWords.GoalNeedsName, true)); tree.Write("ri"); host.Does(() => host.Commit(2)); host.Settle(); tree.NewGoal(); Equal(tree.Field!.Text, "ri", "a step takes what the solver writes"); tree.Write("ring "); tree.EnterField(); Equal((P3Sent(host), tree.Field), ("""solve.goal.begin {"name":"ring"}""", null)); host.Settle();
        tree.NewGoal(); Equal(tree.FieldNote, "This ends \u201cring\u201d."); tree.Write("cross"); tree.LeaveField(); Equal(tree.Field, null); P3Nothing(host, "a field that was left");
        // F2: the name that it has, and the same name again is no act. A refusal keeps the field.
        Equal((tree.Rename("step/1"), tree.Rename(null), tree.Rename("goal/7"), tree.Field), (false, false, false, null)); Equal((tree.Rename("goal/1"), tree.Field, tree.FieldNote), (true, new TreeField("goal/1", "ring", "ring"), null)); tree.EnterField(); Equal(tree.Field, null); P3Nothing(host, "the same name"); Equal(host.Said.Count, 0);
        tree.Rename("goal/1"); tree.Write(new string('x', 81)); tree.EnterField(); Equal((host.Sent.Count, tree.Field?.Text.Length), (1, 81)); P3Sent(host); host.Settle(); tree.Write("first ring"); tree.EnterField(); Equal((P3Sent(host), tree.Field), ("""solve.goal.name {"goal":{"record":"goal/1","version":1},"name":"first ring"}""", null)); host.Settle();
        tree.Rename("line/0"); Equal(tree.Field, new TreeField("line/0", "", "")); tree.Write("first"); tree.EnterField(); Equal(P3Sent(host), """session.branch.name {"line":0,"name":"first"}"""); host.Settle(); tree.Mark(1, 2); P3Sent(host); host.Settle(); tree.Rename("stretch/1"); tree.Write("cycle"); tree.EnterField(); Equal(P3Sent(host), """recording.stretch.set {"stretch":{"record":"stretch/1","version":1},"line":0,"name":"cycle","first":1,"last":2}"""); host.Settle();
        // Another solve has other names.
        tree.NewGoal(); tree.Write("x"); host.Opening = "o2"; host.Tell(); Equal(tree.Field, null);
    }

    // The part that commits names the open goal, also while neither the line nor the list is in sight, and then only the tree is read for it.
    private static void P3TheOpenGoalForTheCommit()
    {
        var host = new P3Host(); host.Commit(3); host.Begin("ring").Done = "when it is closed"; host.Commit(2); SolveTree tree = host.Tree = new SolveTree(host); host.Tell(); tree.Step(false, false); Equal((host.Reads, tree.Knows, tree.Open), (0, false, null)); tree.Step(false, true, true); Equal(host.Reads, 0, "a reading while a turn moves");
        tree.Step(false, false, true); Equal((tree.Knows, tree.Open?.Name, tree.Open?.Done), (true, "ring", "when it is closed")); for (int i = 0; i < 9; i++) tree.Step(false, false, true); Equal(host.Reads, 1, "the steps are read for it"); host.Does(() => host.End()); tree.Step(false, false, true); Equal((host.Reads, tree.Knows, tree.Open), (2, true, null)); tree.Close(); Equal((tree.Knows, tree.Open), (false, null));
    }

    private static void P3ACommitTakesTheQuestionAway()
    {
        {
            P3Host host = P3Open(solve => { for (int i = 0; i < 9; i++) solve.Commit(2); }); SolveTree tree = host.Tree!; host.Begin("ring"); host.Does(() => host.Commit()); host.Settle();
            foreach (Action ask in new Action[] { () => tree.Go(4), () => tree.UndoGoal("goal/1"), () => tree.OpenLine(3) })
            {
                ask(); host.Frames(1); Check(tree.Question != null, "no question"); host.Does(() => host.Commit()); Equal(tree.Question, null, "the question outlives the step"); tree.Answer(0); host.Settle();
                // The commit was on its way when the solver said yes.
                ask(); host.Frames(1); host.OnPrepare = () => host.Does(() => host.Commit()); tree.Answer(0); Equal((host.Sent.Count, P3Said(host)), (0, SolveRail.Moved), "a yes for a solve that the solver did not see"); host.Settle();
                // It came under the reading that the question is made from.
                host.Meanwhile = () => host.Does(() => host.Commit()); ask(); P3Nothing(host, "a question of an earlier state"); host.Settle(); host.Said.Clear();
            }
            tree.Go(4); host.Frames(1); host.OnPrepare = () => { host.Opening = "o2"; host.Tell(); }; tree.Answer(0); Equal((host.Sent.Count, P3Said(host)), (0, SessionRows.OtherSession), "a yes for another solve");
        }
    }

    // Never: an undo does another step than its words say.
    private static void P3AnUndoDoesWhatItsWordsSay()
    {
        for (int seed = 1; seed <= 40; seed++)
        {
            var random = new Random(seed);
            P3Host host = P3Open(solve =>
            {
                for (int i = 0; i < 40; i++)
                    if (random.Next(6) == 0 && solve.Undo.Count > 3) solve.Back(1 + random.Next(3)); else if (random.Next(7) == 0 && solve.Undo.Count > 0 && solve.Entries[solve.Undo[^1]].Letters > 1) solve.Partial(1);
                    else if (random.Next(9) == 0 && solve.Undo.Count > 3) solve.Return(solve.Entries.Keys.ElementAt(random.Next(solve.Entries.Count))); else solve.Commit(1 + random.Next(7), random.Next(8) == 0 ? "jumble_on" : "word");
            });
            SolveTree tree = host.Tree!; long target = host.Undo.Concat(host.Redo).Append(0).Where(one => one != host.Undo[^1] && one != host.At.Step).OrderBy(_ => random.Next()).First();
            var undo = host.Undo.ToArray(); var redo = host.Redo.ToArray(); var far = host.Way(target); tree.Go(target);
            if (tree.Question is not { } question) { Check(host.Said.Count == 1, "nothing is asked and nothing is said"); continue; }
            long[] turned = target == 0 ? undo : undo.Contains(target) ? undo.Where(one => one > target).ToArray() : redo.Where(one => one <= target).ToArray(); host.Frames(1); tree.Answer(0); string sent = P3Sent(host);
            // What the words count is what was done: the steps of a rollback, or the way of the engine.
            Match said = Regex.Match(question.Words, @"^Go (?:back (\d+) steps?)?(?: and forward (\d+))?(?:forward (\d+) steps?)?, (\d+) turns?\?"); if (!said.Success) { Check(question.Words.StartsWith("Go there, 0 turns?", StringComparison.Ordinal), question.Words); continue; }
            long Number(int group) => said.Groups[group].Success ? long.Parse(said.Groups[group].Value, CultureInfo.InvariantCulture) : 0; (long Steps, long Turns) words = (Number(1) + Number(2) + Number(3), Number(4));
            if (sent.StartsWith("session.rollback", StringComparison.Ordinal)) { Equal(words, (turned.Length, turned.Sum(one => host.Entries[one].Letters)), $"seed {seed}: {question.Words}"); Equal(host.Undo.LastOrDefault(), target); } else { Check(sent.StartsWith("session.branch.select", StringComparison.Ordinal), sent); Equal(words, (far.Back + far.Forward, far.Turns), $"seed {seed}: {question.Words}"); }
        }
        // The engine would do another number of steps than the rows say: nothing is asked, and the rows are read again.
        P3Host other = P3Open(solve => { for (int i = 0; i < 9; i++) solve.Commit(); }); other.Undo.RemoveAt(5); other.Tree!.Go(2); Equal(P3Said(other), SolveRail.Moved); P3Nothing(other, "a question with a number that is not the engine's");
    }

    // ----- 4: undo a goal -----

    private static void P3UndoGoal()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Commit(2); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Commit(5); solve.End(); }); SolveTree tree = host.Tree!; TreeGoal ring = tree.Goals[0];
        Equal((ring.Undo, SolveTree.WhyNoUndo(ring)), (2L, null)); tree.UndoGoal("goal/1"); Equal(tree.Question?.Answers[0], "Undo goal"); P3Yes(host, "Undo \u201cring\u201d? It goes back 3 steps, 10 turns."); Equal(P3Sent(host), """session.rollback {"hint":{"order":7,"target":2}}"""); host.Settle(); Equal((tree.Here, tree.Goals[0].Open), (2L, false), "the undo of a goal leaves the goal as the solver ended it");
        tree.UndoGoal("goal/1"); Equal(P3Said(host), "No step of this goal is on the way to here."); P3Nothing(host, "a goal without a step here");
        // Later steps: the row says which one follows, and the goal's start is offered with all that goes.
        host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Begin("cross"); solve.Commit(5); solve.Commit(6); }); tree = host.Tree!; Equal(SolveTree.WhyNoUndo(tree.Goals[0]), "Step 6 follows it."); tree.UndoGoal("goal/1"); Equal(P3Said(host), "Step 6 follows it."); P3Nothing(host, "a later step would go with it");
        tree.GoStart("goal/1"); Equal(tree.Question!.Words, "Go back 4 steps, 16 turns?"); tree.GoStart("goal/2"); P3Yes(host, "Go back 2 steps, 11 turns?"); Equal(tree.Here, 4L); host.Settle(); tree.UndoGoal("goal/1"); P3Yes(host, "Undo \u201cring\u201d? It goes back 2 steps, 5 turns."); Equal(tree.Here, 1L); host.Settle(); tree.GoStart("goal/1"); Equal(P3Said(host), "You are there already.");
        // With steps back inside a step: the undo goes over both, and its words count both.
        host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(2); solve.Commit(12); solve.Partial(4); }); tree = host.Tree!; Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 6 turns"); tree.UndoGoal("goal/1"); P3Yes(host, "Undo \u201cring\u201d? It goes back 3 steps, 22 turns."); Equal((tree.Here, host.Undo.Count), (1L, 1)); host.Settle();
        // From the first step of the solve, to its start.
        host = P3Open(solve => { solve.Begin("ring"); solve.Commit(2); }); host.Tree!.UndoGoal("goal/1"); P3Yes(host, "Undo \u201cring\u201d? It goes back 1 step, 2 turns."); Equal((host.Tree.Here, host.Undo.Count), (0L, 0));
        // A step that is no part of the goal stands below it, and a commit that came meanwhile is never undone with it.
        host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(2); }); tree = host.Tree!; host.OnPrepare = () => host.Does(() => { host.End(); host.Commit(7); }); tree.UndoGoal("goal/1"); Equal(P3Said(host), "Step 5 follows it."); P3Nothing(host, "the commit before the press");
    }

    private static void P3UndoGoalOnTwoLines()
    {
        // The goal has steps on line 0, and the solver made others for it on a new one: only those of the way to here are undone.
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Commit(6); solve.Back(2); solve.Commit(8); }); SolveTree tree = host.Tree!; Equal(host.Heads.Count, 2);
        Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 12 turns \u00b7 2 steps, 7 turns on line 0"); tree.UndoGoal("goal/1"); P3Yes(host, "Undo \u201cring\u201d? It goes back 2 steps, 12 turns."); host.Settle(); Equal((tree.Here, tree.HereLine), (1, 8)); Equal(tree.Goals[0].On.Count, 2, "a line of the goal is gone");
        // The solver went to its steps, so an undo does not reach them: the engine says so.
        host = P3Open(solve => { solve.Commit(); solve.Begin("ring"); solve.Commit(); solve.Commit(); solve.End(); solve.Back(2); solve.Return(4); }); host.Tree!.UndoGoal("goal/1"); Equal(P3Said(host), "You went to these steps, so an undo does not reach them. Go to the goal's start."); P3Nothing(host, "steps that an undo does not reach");
    }

    // Never: it stops half way without saying where.
    private static void P3AJumpThatStopsSaysWhere()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 12; i++) solve.Commit(); }); SolveTree tree = host.Tree!; host.Stops = 4; tree.Go(2); P3Yes(host, "Go back 10 steps, 10 turns?"); host.Settle(); Equal((tree.Here, tree.Stopped), (8L, "The jump stopped after 4 of 10 steps")); Equal(P3Row(tree, "step/8").Here, true);
        host.Stops = null; tree.GoOn(); P3Yes(host, "Go back 6 steps, 6 turns?"); host.Settle(); Equal((tree.Here, tree.Stopped), (2L, null)); host.Stops = 0; tree.Go(1); P3Yes(host, "Go back 1 step, 1 turn?"); host.Settle(); Equal(tree.Stopped, "The jump stopped after 0 of 1 step"); host.Stops = 4; tree.Go(0); P3Yes(host, "Go back 2 steps, 2 turns?"); host.Stops = 1; host.Does(() => host.Commit()); host.Does(() => host.Commit()); host.Settle(); tree.Go(0); P3Yes(host, "Go back 2 steps, 2 turns?"); Equal(tree.Stopped != null, true); host.Does(() => host.Back()); host.Settle(); Equal(tree.Stopped, null, "an undo ends it"); P3Sent(host); tree.GoOn(); P3Nothing(host, "a jump that is over goes on"); host.Does(() => host.Commit()); host.Settle(); Equal(tree.Stopped, null, "the next step ends it");
    }

    // ----- the acts on goals, lines and stretches -----

    private static void P3TheSolverAloneNamesAndEndsAGoal()
    {
        P3Host host = P3Open(solve => solve.Commit()); SolveTree tree = host.Tree!; tree.Begin(" "); Equal(P3Said(host), TreeWords.GoalNeedsName); tree.End(); Equal(P3Said(host), "No goal is open."); P3Nothing(host, "a goal without the solver's name"); Equal(tree.BeginNote, null);
        tree.Begin(" ring ", " "); Equal(P3Sent(host), """solve.goal.begin {"name":"ring"}"""); host.Settle(); Equal((tree.Open?.Name, tree.BeginNote), ("ring", "This ends \u201cring\u201d.")); Equal(P3Row(tree, "goal/1").Detail, "no steps yet"); Sequence(P3Row(tree, "goal/1").Marks, ["open"]);
        tree.Begin("cross", "when it is closed\nand blue"); Equal(P3Sent(host), """solve.goal.begin {"name":"cross","done":"when it is closed\nand blue"}"""); host.Settle(); Equal((tree.Goals[0].Open, tree.Open?.Done), (false, "when it is closed\nand blue"));
        tree.NameGoal("goal/2", "cross"); Equal(P3Said(host), "This goal has this name already."); tree.NameGoal("goal/2", "\t"); Equal(P3Said(host), TreeWords.GoalNeedsName); tree.NameGoal("goal/9", "x"); Equal(P3Said(host), "There is no such goal in this session."); tree.End("goal/1"); Equal(P3Said(host), "This goal has ended already."); P3Nothing(host, "a press that is refused here");
        tree.NameGoal("goal/2", "blue cross"); Equal(P3Sent(host), """solve.goal.name {"goal":{"record":"goal/2","version":1},"name":"blue cross"}"""); host.Settle();
        // The name of the version that stands now: the solver named it in another place, and the press waits for that.
        host.OnPrepare = () => host.Does(() => { host.Goals[1].Version++; host.Workspace++; }); tree.End(); Equal(P3Sent(host), """solve.goal.end {"goal":{"record":"goal/2","version":3}}"""); host.Settle(); Equal((tree.Open, host.Goals.Count), (null, 2));
        // The goal that the solver saw open has ended, and another one is open: that one is left.
        tree.Begin("third"); host.Settle(); P3Sent(host); host.OnPrepare = () => host.Does(() => host.Begin("fourth")); tree.End(); Equal(P3Said(host), "This goal has ended already."); P3Nothing(host, "a goal that the solver did not see is ended"); host.Settle(); Equal(tree.Open?.Name, "fourth");
        // The engine refuses a name that is too long, in its own words, and the goal stays.
        tree.NameGoal("goal/4", new string('x', 81)); Equal(host.Sent.Count, 1); host.Settle(); Equal(tree.Open?.Name, "fourth"); P3Sent(host);
        // Whatever goes on, no act is sent by itself.
        for (int i = 0; i < 30; i++) { host.Does(() => { if (i % 7 == 3) host.Back(2); else host.Commit(); }); host.Frames(3); } P3Nothing(host, "the program did something by itself");
    }

    private static void P3LinesAreNamedTakenAndHidden()
    {
        P3Host host = P3Open(P3Brief); SolveTree tree = host.Tree!;
        tree.NameLine(118, "other corner"); Equal(P3Said(host), TreeWords.SameLineName); tree.NameLine(0, " "); Equal(P3Said(host), TreeWords.Unnamed); tree.NameLine(7, "x"); Equal(P3Said(host), "There is no such line."); tree.TakeLine(0); Equal(P3Said(host), TreeWords.CountsAlready); tree.HideLine(0, false); Equal(P3Said(host), TreeWords.ShownAlready); P3Nothing(host, "a press that is refused here");
        tree.Toggle("goal/3");
        // A line without a record is named by its number like any other, and an empty name takes one away.
        tree.NameLine(0, " first "); Equal(P3Sent(host), """session.branch.name {"line":0,"name":"first"}"""); host.Settle(); Equal(P3Row(tree, "line/0").Words, "first"); tree.NameLine(0, ""); Equal(P3Sent(host), """session.branch.name {"line":0,"name":""}"""); host.Settle(); Equal(P3Row(tree, "line/0").Words, "line 0");
        // A new line elsewhere is asked with its turns; where the solver stands nothing turns.
        tree.OpenLine(96, " trial "); P3Yes(host, "Open a line at step 96? It goes back 31 steps, 212 turns."); Equal(P3Sent(host), """session.branch.open {"at":96,"name":"trial"}"""); host.Settle(); long trial = tree.HereLine!.Value; Equal((trial, tree.CountsLine, tree.ShownMarks.Count), (167, 0, 1)); Equal(tree.Here, 96); tree.OpenLine(tree.Here!.Value); Equal(P3Sent(host), """session.branch.open {"at":96}"""); host.Settle();
        // A hidden line is never gone without a word, and everything about it is there again.
        int lines = P3Rows(tree).Count(row => row.Line != null); Equal(tree.HiddenWords, ""); tree.HideLine(118); Equal(P3Sent(host), """session.branch.drop {"line":118,"on":true}"""); host.Settle(); Equal((tree.HiddenWords, tree.RowOf("line/118")), ("1 hidden", -1)); Equal(tree.Reveal(164), TreeWords.ShowFirst);
        tree.TakeLine(118); Equal(P3Said(host), "This line is hidden. Show it again first."); tree.HideLine(118); Equal(P3Said(host), TreeWords.HiddenAlready); tree.ShowHidden(true); Sequence(P3Row(tree, "line/118").Marks, ["hidden"]); Equal(P3Rows(tree).Count(row => row.Line != null), lines); tree.HideLine(118, false); Equal(P3Sent(host), """session.branch.drop {"line":118,"on":false}"""); host.Settle(); Equal((tree.HiddenWords, P3Row(tree, "line/118").Marks.Count), ("", 0));
        // No colour alone: each of the two lines has its word, and another line never stands at the depth of the shown one.
        foreach (TreeRow row in P3Rows(tree)) { Check(row.Line == null || row.Depth > 0, "a line looks like the shown way: " + row.Key); Check(row.Here == row.Marks.Contains("here"), "here has no word: " + row.Key); } Check(P3Row(tree, "line/0").Marks.Contains("counts"), "the line that counts has no word");
    }

    private static void P3Stretches()
    {
        // Two without a name on two pages: each has its own record, and an act on one never names the other.
        P3Host host = P3Open(solve => { for (int i = 0; i < 1200; i++) { if (i % 2 == 0) solve.Begin("goal " + i); solve.Commit(2); } solve.Stretches.Add(new P3Host.Stretch { Number = 1, Line = 0, First = solve.Undo[10], Last = solve.Undo[14] }); solve.Stretches.Add(new P3Host.Stretch { Number = 2, Line = 0, First = solve.Undo[1190], Last = solve.Undo[1194] }); }); SolveTree tree = host.Tree!;
        Check(host.Asked.Count(one => one.Contains("solve.tree", StringComparison.Ordinal)) == 2, "both stand on one page"); var (one, two) = (tree.Stretches[0], tree.Stretches[1]); Equal((one.Name, two.Name, one.Turns), (null, null, 10)); Check(one.Called != two.Called, "two without a name have one word");
        tree.NameStretch(two.Key, " cycle "); Equal(P3Sent(host), $"recording.stretch.set {{\"stretch\":{{\"record\":\"stretch/2\",\"version\":1}},\"line\":0,\"name\":\"cycle\",\"first\":{two.First},\"last\":{two.Last}}}", "a new name sends both ends"); host.Settle(); Equal((tree.Stretches[0].Name, tree.Stretches[1].Name), (null, "cycle"));
        // An end goes to another step, and never over the other one.
        tree.Mark(two.First, two.Last); host.Settle(); P3Sent(host); tree.MoveEnd("stretch/3", false, two.Last + 3); Equal(P3Said(host), TreeWords.OverTheOther); tree.MoveEnd("stretch/3", true, two.First - 2); Equal(P3Said(host), TreeWords.OverTheOther); tree.MoveEnd("stretch/3", true, host.Undo[1195] + 1); Equal(P3Said(host), TreeWords.SameLine, "an end that is no step"); P3Nothing(host, "an end over the other one");
        long later = host.Undo[1196]; tree.MoveEnd("stretch/3", true, later); Equal(P3Sent(host), $"recording.stretch.set {{\"stretch\":{{\"record\":\"stretch/3\",\"version\":1}},\"line\":0,\"name\":\"\",\"first\":{two.First},\"last\":{later}}}"); host.Settle(); tree.MoveEnd("stretch/3", false, later); host.Settle(); Equal(tree.Stretches.Single(each => each.Key == "stretch/3") is var moved ? (moved.First, moved.Last) : default, (later, later)); P3Sent(host);
        // Marked from the later step to the earlier one it is the same stretch.
        tree.Mark(host.Undo[30], host.Undo[20], "back"); Equal(P3Sent(host), $"recording.stretch.set {{\"line\":0,\"name\":\"back\",\"first\":{host.Undo[20]},\"last\":{host.Undo[30]}}}"); host.Settle(); tree.Mark(0, host.Undo[3]); Equal(P3Said(host), TreeWords.SameLine);
        // Without a name of its own no row that takes a name is sent for it.
        tree.CopyStretch("stretch/1"); Equal(P3Said(host), TreeWords.StretchNeedsName); tree.PlayStretch("stretch/1"); Equal(P3Said(host), TreeWords.StretchNeedsName); tree.NameStretch("stretch/4", "cycle"); host.Settle(); P3Sent(host); tree.PlayStretch("stretch/4"); Equal(P3Said(host), TreeWords.TwoOfTheName); P3Nothing(host, "another stretch of the name"); tree.NameStretch("stretch/4", "own"); host.Settle(); P3Sent(host);
        tree.CopyStretch("stretch/4"); tree.PlayStretch("stretch/4"); Equal(P3Sent(host), """recording.convert {"recording":"own","target":"source"} | recording.play {"recording":"own"}"""); SolvePress shelf = tree.Shelf("stretch/1"); Equal((shelf.Row, shelf.Args), ("macro.save", $"{{\"word\":{{\"history\":{{\"first\":{one.First},\"last\":{one.Last}}}}}}}")); P3Nothing(host, "the shelf asks for a name first");
        // The mark goes, and the steps stay.
        int steps = host.Entries.Count; tree.RemoveStretch("stretch/1"); P3Yes(host, $"Take the mark \u201c{one.Called}\u201d away? Its steps stay."); Equal(P3Sent(host), """recording.stretch.set {"stretch":{"record":"stretch/1","version":1},"line":0,"name":""}"""); host.Settle(); Equal((tree.Stretches.Count, host.Entries.Count), (3, steps)); tree.RemoveStretch("stretch/1"); Equal(P3Said(host), TreeWords.NoStretch);
    }

    // ----- 6: dragging -----

    private static void P3DraggingOnlyLooks()
    {
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); for (int i = 0; i < 9; i++) solve.Commit(2); }); SolveTree tree = host.Tree!; int reads = host.Reads;
        foreach (long step in new long[] { 9, 6, 3, 1, 0, 4 }) { tree.Drag(step); host.Frames(1); P3Nothing(host, "the drag itself asks"); } Equal(tree.Pointer, "step 4 \u00b7 ring \u00b7 back 7 steps, 14 turns"); P3Plain(tree.Pointer); tree.Drag(11); Equal(tree.Pointer, "step 11 \u00b7 ring \u00b7 here"); tree.Drag(0); Equal(tree.Pointer, "Start of the session \u00b7 back 10 steps, 21 turns"); Equal(host.Reads, reads, "the drag reads");
        tree.Drop(false); P3Nothing(host, "let go outside of the line"); Equal((tree.Dragged, tree.Here), (null, 11)); tree.Drag(4); tree.Leave(); tree.Drop(true); P3Nothing(host, "let go after Esc"); tree.Drag(11); tree.Drop(true); P3Nothing(host, "let go where it began"); Equal(host.Said.Count, 0);
        tree.Drag(4); tree.Drop(true); Equal(tree.Question!.Words, "Go back 7 steps, 14 turns?"); tree.Drag(5); Equal(tree.Question, null, "the question of another place"); tree.Drop(true); tree.Leave(); P3Nothing(host, "Esc at the question"); tree.Drag(5); tree.Drop(true); P3Yes(host, "Go back 6 steps, 12 turns?"); Equal(tree.Here, 5L);
    }

    // ----- 7: an import -----

    private static void P3AnImportSaysWhatStaysInTheFile()
    {
        // The engine's sentences of rust/c600-session/tests/log_parts.rs.
        foreach (string said in new[] { "2 goals, 1 line, 1 stretch, 1 plan and 3 open locks stay in the file.", "1 goal stays in the file." }) Equal(TreeWords.LeftOut($$"""{"checkpoint":"before","left_out":{"goals":2,"lines":1,"stretches":1,"plans":1,"layers":3},"message":"{{said}}"}"""), said);
        foreach (string? none in new[] { null, "", "{\"checkpoint\":\"before\"}", "{\"message\":\"the log is not one\"}", "[]", "no answer", "{\"left_out\":3,\"message\":\"3 later entries\"}" }) Equal(TreeWords.LeftOut(none), null, "something is said where nothing stays: " + none);
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(2); }); SolveTree tree = host.Tree!; (long total, int goals, int lines) = (tree.Total, tree.Goals.Count, tree.Lines.Count); host.Does(() => host.Commit(400, origin: "import")); host.Settle(); Equal((tree.Total, tree.Goals.Count, tree.Lines.Count), (total + 1, goals, lines));
    }

    // ----- what is read, and when -----

    // Never: a part of a page looks like the whole.
    private static void P3APartNeverLooksLikeTheWhole()
    {
        var host = new P3Host(); for (int i = 0; i < 1000; i++) { if (i == 900) host.Begin("ring"); host.Commit(1, notice: i == 5 ? "old note" : null); } SolveTree tree = host.Tree = new SolveTree(host); Equal((tree.Filled, tree.Note), (false, SessionRows.NoSession)); host.Tell(); Equal((tree.Filled, tree.Note, tree.Count), (true, SolveHistoryWords.Reading, 1));
        host.Frames(2); TreeRow last = tree.Range(tree.Count - 1, 1)[0]; Equal((last.Kind, last.Words, tree.Missing, tree.Total), (TreeRowKind.Unread, "800 older steps are not read yet", 800, 1000)); P3Plain(last.Words); Equal(tree.Find("old note") is var part ? (part.Keys.Count, part.All) : default, (0, false)); Equal((tree.StepAt(1000), tree.StepAt(800), tree.PlaceOf(host.Undo[900])), (host.Undo[999], null, 901));
        tree.Go(2); Equal(P3Said(host), TreeWords.Late); Equal(tree.Reveal(2), TreeWords.Late); P3Nothing(host, "a step that is not read"); Equal(tree.Placed, false); int reads = host.Reads; host.Frames(1); Equal(host.Reads, reads + 1, "more than one reading in a frame"); host.Settle(); Equal((tree.Range(tree.Count - 1, 1)[0].Kind, tree.Missing), (TreeRowKind.Start, 0)); Equal(tree.Chosen, "step/2", "the step that was looked for"); Equal(tree.Find("old note") is var whole ? (whole.Keys.Count, whole.All) : default, (1, true));
        // What the solver chose meanwhile stays, whatever they looked for before. And a reading that failed is tried again at the next moment.
        host.Tree = tree = new SolveTree(host); host.Tell(); host.Frames(2); tree.Reveal(2); tree.Choose(999); host.Settle(); Equal(tree.Chosen, "step/999");
        var deaf = new P3Deaf(host); SolveTree late = new(deaf); host.Tree = late; host.Tell(); host.Frames(8); Equal(late.Note == null, false); deaf.Hears = true; host.Does(() => host.Workspace++); host.Settle(); Equal((late.Note, late.Total), (null, 1000)); host.Tree = tree; host.Tell(); host.Settle();
        // A step of which the host does not say how far it is is asked for once, and again by a press.
        tree.Choose(99_999); host.Frames(1); reads = host.Reads; host.Frames(20); Equal(host.Reads, reads, "a refusal is asked for in each frame"); tree.Go(99_999); Equal((P3Said(host), host.Reads), (TreeWords.NoStepOf, reads + 1)); tree.Choose(null);
        // Out of sight and while a turn moves nothing is read.
        host.Does(() => host.Commit()); reads = host.Reads; host.Frames(5, false); tree.Step(true, true); Equal(host.Reads, reads); Equal(tree.Stale, true); Equal(tree.Note, SolveRail.EarlierState);
        // The reading fails: no rows that look like a history, and the reason.
        var broken = new P3Host(); broken.Commit(); broken.Tree = new SolveTree(new P3Deaf(broken)); broken.Tell(); broken.Frames(8); Check(broken.Tree.Note is { } note && note.Contains("no answer", StringComparison.Ordinal), "the failure is not said: " + broken.Tree.Note); Equal(broken.Tree.Range(0, 1)[0].Kind, TreeRowKind.Unread);
    }

    // A host that gives no answer.
    private sealed class P3Deaf(P3Host inner) : IRailHost
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => Hears ? inner.Read(request, present) : request.Failed("no answer");
        public bool Hears;
        public string? Prepare() => null;
        public SentCall Send(string row, string args, bool confirms) => inner.Send(row, args, confirms);
        public void Say(string row, string why) => inner.Say(row, why);
    }

    private static void P3ACommitCostsOneShortPage()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 3000; i++) solve.Commit(); }); SolveTree tree = host.Tree!; host.Asked.Clear();
        host.Does(() => host.Commit(5)); host.Settle(); Equal(host.Asked.Count, 2, "the steps are read again after each turn"); Check(host.Asked[1].Contains("\"limit\":50", StringComparison.Ordinal), host.Asked[1]); Equal((tree.Total, P3Row(tree, "step/3001").Here), (3001, true)); host.Asked.Clear();
        // An undo and a redo change no entry, so only the goals are asked.
        host.Does(() => host.Back(1200)); host.Settle(); Equal((host.Asked.Count, tree.Here, P3Row(tree, "step/1802").Late), (1, 1801, true)); host.Does(() => host.Forward(3)); host.Settle(); Equal((host.Asked.Count, tree.Here), (2, 1804)); host.Asked.Clear();
        // A turn after 1,197 steps back ends all of them, and the list says so of each.
        host.Does(() => host.Commit()); host.Settle(); Check(host.Asked.Count is > 5 and < 12, "it reads " + host.Asked.Count); Equal(P3Rows(tree).Count(row => row.Kind == TreeRowKind.Fork), 1); TreeRow left = P3Row(tree, "line/0"); Equal((left.Words, left.Detail, left.Folded), ("line 0", "3001 steps, 3005 turns", true)); tree.Toggle("line/0"); Equal(P3Rows(tree).Count(row => row is { Depth: 1, Kind: TreeRowKind.Step, Entry.State: "replaced" }), 1197); Equal(tree.Total, 1805L);
    }

    // Steps can leave the history without an undo: the older actions of a record that is written again. The counts of the receipt show it.
    private static void P3StepsThatLeaveTheHistoryAreReadAgain()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 300; i++) solve.Commit(); }); SolveTree tree = host.Tree!; host.Does(() => { host.Undo.Remove(20); host.Entries[20].By = 301; host.Order++; host.Workspace++; }); host.Settle(); Equal((tree.Total, P3Row(tree, "step/20").Entry!.State), (300, "replaced")); tree.Go(10); Equal(tree.Question!.Words, "Go back 289 steps, 289 turns?"); tree.Leave();
        host.Does(() => { host.Undo.Remove(290); host.Entries.Remove(290); host.Order++; host.Workspace++; }); host.Settle(); Equal((tree.Total, tree.RowOf("step/290")), (299, -1), "an entry that went to another history");
        // A receipt was lost on the way: what stands is not trusted.
        host.Back(1); host.Commit(); host.Tree = null; host.Tell(); host.Commit(); host.Tree = tree; host.Tell(); host.Settle(); Sequence(P3Rows(tree).Where(row => row is { Kind: TreeRowKind.Step, Depth: 0 }).Select(row => row.Entry!.Entry), host.Entries.Keys.Where(host.OnWay).Reverse());
    }

    // Never: an answer of an earlier revision is acted on.
    private static void P3AnAnswerOfAnEarlierStateIsNothing()
    {
        P3Host host = P3Open(solve => { solve.Commit(); solve.Begin("ring"); solve.Commit(); }); SolveTree tree = host.Tree!; host.Does(() => host.Commit()); host.Meanwhile = () => host.Does(() => host.Commit()); host.Frames(1); Equal(tree.Stale, true, "the goals of the state before"); host.Settle(); Equal((tree.Stale, tree.Here), (false, 5L)); Equal(tree.Goals[0].On[0].Steps, 3L);
        host.Does(() => host.Commit()); host.Frames(1); host.Meanwhile = () => host.Does(() => host.Commit()); host.Frames(1); host.Settle(); Equal(P3Rows(tree).Count(row => row.Entry != null), host.Entries.Count);
        // Another solve: nothing of the one before is left, and a yes to its question is none.
        tree.Choose(3); tree.Toggle("goal/1"); host.Opening = "o2"; host.Entries.Clear(); host.Undo.Clear(); host.Goals.Clear(); host.Order = 0; host.Tell(); Equal((tree.Chosen, tree.Goals.Count, tree.Count, tree.Filled), (null, 0, 1, false)); host.Settle(); tree.Close(); Equal((tree.Note, tree.Count), (SessionRows.NoSession, 1)); tree.Go(0); Equal(P3Said(host), SessionRows.NoSession);
    }

    // ----- the list -----

    // Never: the list moves under the pointer when a step comes.
    private static void P3TheListStaysUnderThePointer()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 60; i++) { if (i == 20) solve.Begin("ring"); if (i == 40) solve.Begin("cross"); solve.Commit(); } }); SolveTree tree = host.Tree!; Equal(tree.Top, 0.0);
        // At the newest step the list follows, until the pointer is on a row.
        host.Does(() => host.Commit()); host.Settle(); Equal(tree.Top, 0.0); string key = tree.Range(6, 1)[0].Key; double On() => tree.RowOf(key) - tree.Top; tree.Over(key); for (int i = 0; i < 5; i++) { host.Does(() => host.Commit()); host.Frames(1); Equal(On(), 6.0, "the row went from under the pointer"); host.Settle(); Equal(On(), 6.0, "the row went from under the pointer"); } Equal(tree.Top, 5.0); tree.Over(null); Equal(tree.Top, 0.0, "away from the pointer it is at the newest step again");
        // Further down it stays where the solver is, with the pointer and without it.
        string Top() => tree.Range((int)tree.Top, 1)[0].Key; tree.Scroll(15.5); key = Top(); host.Does(() => host.Commit()); host.Frames(1); Equal((Top(), tree.Top % 1), (key, .5)); host.Settle(); Equal((Top(), tree.Top % 1), (key, .5));
        // Where the goal of that step ends and closes, the goal stands at its place.
        host.Does(() => { host.Begin("fourth"); host.Commit(); }); host.Settle(); Equal((Top(), tree.Top % 1), ("goal/2", .5)); key = Top(); host.Does(() => host.Back(3)); host.Settle(); Equal(tree.Range((int)tree.Top, 1)[0].Key, key);
        // The row under the pointer goes into another one: the next older one that is there takes its place.
        tree.Scroll(0); tree.Over("step/" + host.Redo[0]); double at = tree.RowOf("step/" + host.Redo[0]) - tree.Top; host.Does(() => host.Commit()); host.Settle(); Equal(tree.RowOf("line/0") - tree.Top, at);
        // A goal that the solver opens or closes stays under the pointer too.
        tree.Over("goal/1"); at = tree.RowOf("goal/1") - tree.Top; tree.Toggle("goal/1"); Equal(tree.RowOf("goal/1") - tree.Top, at); tree.Toggle("goal/1"); Equal(tree.RowOf("goal/1") - tree.Top, at);
    }

    private static void P3FoldsAndTheLookUp()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 30; i++) { if (i is 10 or 20) solve.Begin("goal " + i); solve.Commit(); } }); SolveTree tree = host.Tree!;
        // A finished goal is closed and the open one is open; what the solver said of one stays, also when it ends.
        Equal((P3Row(tree, "goal/1").Folded, P3Row(tree, "goal/2").Folded, tree.Count), (true, false, 24)); tree.Toggle("goal/2"); Equal(tree.Count, 14); tree.End(); host.Settle(); Equal(P3Row(tree, "goal/2").Folded, true, "a goal opens by itself when it ends"); P3Sent(host);
        // A step in a closed goal is found at the goal, and looked up it is opened and chosen.
        long inside = host.Undo[15]; Equal(tree.RowOf(SolveTree.StepKey(inside)), tree.RowOf("goal/1")); tree.Choose(inside); Equal((P3Row(tree, "goal/1").Inside, P3Row(tree, "goal/2").Inside), (true, false)); Equal(tree.Reveal(inside), null); Equal((P3Row(tree, SolveTree.StepKey(inside)).Chosen, P3Row(tree, "goal/1").Folded), (true, false)); Equal(tree.Reveal(11), "There is no such step.", "the number of an act that is no step"); Equal(tree.Reveal(0), null);
        // Arrows in the list go over its rows, and on the time line over the steps.
        tree.Toggle("goal/1"); tree.Choose("goal/2"); tree.Move(1); Equal(tree.Chosen, "goal/1"); tree.Move(1); Equal(tree.Chosen, "none/first"); tree.Move(1); Equal(tree.Chosen, "step/10"); tree.Move(-2); Equal(tree.Chosen, "goal/1"); tree.Move(-99); Equal(tree.Chosen, "goal/2"); tree.Move(99); Equal(tree.Chosen, "step/0"); tree.Walk(1); Equal(tree.Chosen, "step/1"); tree.Walk(-1); tree.Walk(-1); Equal(tree.Chosen, "step/0"); tree.Choose(10); tree.Walk(1); Equal(tree.Chosen, SolveTree.StepKey(host.Undo[10])); tree.Walk(99); Equal(tree.Chosen, SolveTree.StepKey(host.Undo[^1]));
        // In steps that were replaced, in a closed goal: both open.
        host.Does(() => { host.Back(25); host.Commit(); }); host.Settle(); long gone = host.Entries.Keys.Last(key => host.Entries[key].By != null); Equal(tree.Reveal(gone), null); Equal((P3Row(tree, SolveTree.StepKey(gone)).Depth, tree.Chosen), (1, SolveTree.StepKey(gone))); P3Nothing(host, "the choice goes nowhere");
    }

    private static void P3Finding()
    {
        P3Host host = P3Open(solve => { P3Brief(solve); solve.Goals[0].Done = "when the corner is blue"; solve.Entries[93].Notice = "by hand"; }); SolveTree tree = host.Tree!;
        Sequence(tree.Find(" CORNER ").Keys, ["goal/3", "line/118"]); Sequence(tree.Find("cycle").Keys, ["stretch/2"]); Sequence(tree.Find("by hand").Keys, ["step/93"]); Equal(tree.Find("164").Keys[0], "step/164"); Equal(tree.Find(" ").Keys.Count, 0);
        tree.Notes(new SolveRecord(0, false, null, false, null, null, [new RecordStep(95, null, [], "the hard one")], null, "", null, null, null)); Sequence(tree.Find("hard").Keys, ["step/95"]); tree.Notes(null); Equal(tree.Find("hard") is var none ? (none.Keys.Count, none.All) : default, (0, true));
    }

    private static void P3TheTimeLineHasOnePlaceForEachStep()
    {
        P3Host host = P3Open(solve => { for (int i = 0; i < 30; i++) { if (i is 10 or 20) solve.Begin("goal " + i); if (i == 12) { solve.Commit(); solve.Commit(); solve.Back(2); } solve.Commit(); } solve.Back(4); }); SolveTree tree = host.Tree!; long[] way = host.Undo.Concat(host.Redo.AsEnumerable().Reverse()).ToArray();
        Equal((tree.Total, tree.PlaceOf(0), tree.StepAt(0)), (30, 0, 0)); for (int i = 0; i < way.Length; i++) Equal((tree.PlaceOf(way[i]), tree.StepAt(i + 1)), (i + 1, way[i])); Equal((tree.PlaceOf(host.Entries.Keys.First(key => host.Entries[key].By != null)), tree.StepAt(31)), (null, null), "a step that is not on the way has a place on it");
        Sequence(tree.Reaches.Select(reach => (reach.Goal.Key, reach.First, reach.Last)), [("goal/1", 11L, 20L), ("goal/2", 21L, 30L)]); Equal(tree.PlaceOf(tree.Here!.Value), 26L); host.Does(() => { host.End(); host.Begin("empty"); }); host.Settle(); Equal(tree.Reaches[2].First > tree.Reaches[2].Last, true, "a goal without a step has a place");
    }

    // ----- 8: speed -----

    private static void P3Speed()
    {
        var host = new P3Host(); var random = new Random(8); for (int i = 0; i < 20_000; i++) { if (i % 100 == 0) host.Begin("goal " + i); host.Entries[host.Order + 1] = new P3Host.Entry { Class = "word", Letters = 3, Turns = 3 }; if (i % 200 == 150) { host.Entries.Remove(host.Order + 1); host.Back(1 + random.Next(20)); } if (i % 200 == 150) host.Commit(3); else host.Make(host.Order + 1, P3Act.Turns, 3); }
        host.Tree = new SolveTree(host); host.Tell(); host.Settle(); SolveTree tree = host.Tree; Check(tree.Total > 18_000 && tree.Lines.Count > 90 && tree.Goals.Count == 200, $"{tree.Total} steps, {tree.Lines.Count} lines"); long middle = host.Undo[host.Undo.Count / 2]; foreach (TreeGoal goal in tree.Goals) if (tree.Folded(goal)) tree.Toggle(goal.Key);
        // The fastest of some tries: what it takes, and not what else this machine does.
        double Least(Action act) { double least = double.MaxValue; for (int i = 0; i < 40; i++) { long start = Stopwatch.GetTimestamp(); act(); least = Math.Min(least, Stopwatch.GetElapsedTime(start).TotalMilliseconds); } return least; }
        int top = 0; double fold = Least(() => tree.Toggle("goal/100")), look = Least(() => tree.RowOf(SolveTree.StepKey(middle))), range = Least(() => tree.Range(top += 200, 60)), far = Least(() => tree.Far(middle)); Console.WriteLine(FormattableString.Invariant($"P3Speed: fold {fold:0.000} ms, look-up {look:0.0000} ms, range {range:0.000} ms, distance {far:0.0000} ms"));
        P3Host bare = P3Open(solve => { for (int i = 0; i < 20_000; i++) solve.Commit(); solve.Begin("ring"); }); double loose = Least(() => bare.Tree!.Range(0, 2));
        foreach (var (what, took) in new[] { ("a fold", fold), ("the steps without a goal", loose), ("the look-up", look), ("the drawn rows", range), ("the distance", far) }) Check(took < 2, $"{what} takes {took} ms");
    }

    // ----- what another reader of this piece found -----

    private static void P3AGoalHasTheCountOfItsRows()
    {
        // Three steps of the goal, and another line from after the first of them.
        P3Host host = P3Open(solve => { solve.Commit(3); solve.Begin("ring"); solve.Commit(4); solve.Commit(1); solve.Commit(6); solve.Back(2); solve.Commit(8); }); SolveTree tree = host.Tree!; P3Unfold(tree);
        TreeRow[] rows = P3Rows(tree).SkipWhile(row => row.Key != "goal/1").Skip(1).TakeWhile(row => row.Kind is TreeRowKind.Step or TreeRowKind.Fork).ToArray(); Equal((rows.Count(row => row is { Kind: TreeRowKind.Step, Depth: 0 }), rows.Count(row => row is { Kind: TreeRowKind.Step, Depth: 1 })), (2, 2));
        Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 12 turns \u00b7 2 steps, 7 turns on line 0"); tree.Look(0); Equal(tree.CountsOf(tree.Goals[0]), "3 steps, 11 turns \u00b7 1 step, 8 turns on line 8", "on the other line"); tree.Look(null);
        // A step back inside a step leaves that one with the turns that stay.
        host.Does(() => host.Partial(5)); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 9 turns \u00b7 2 steps, 7 turns on line 0");
        // The step back is undone, and a line is opened there: the step has all its turns again, and the step back stands on the older line.
        host = P3Open(solve => { solve.Begin("ring"); solve.Commit(2); solve.Commit(7); solve.Partial(3); }); tree = host.Tree!; Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 5 turns"); host.Does(() => host.Back()); host.Does(() => host.Opens(3)); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 9 turns \u00b7 1 step, 3 turns on line 0");
        // A step back to none of its turns, which is undone: the step has all of them, also where the host counts none on that line.
        host = P3Open(solve => { solve.Begin("ring"); solve.Commit(7); solve.Partial(0); }); tree = host.Tree!; host.Does(() => host.Back()); host.Does(() => host.Opens(2)); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "1 step, 7 turns"); host.Does(() => host.Commit(4)); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "2 steps, 11 turns");
        // While the newest rows are not read, the older line is not said to be all.
        host = P3Open(solve => { solve.Begin("ring"); for (int i = 0; i < 3; i++) solve.Commit(4); }); tree = host.Tree!; host.Does(() => host.Back(3)); host.Does(() => host.Commit(5)); host.Frames(1); Equal(tree.CountsOf(tree.Goals[0]), "", "what is beside the way stands for all"); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "1 step, 5 turns \u00b7 3 steps, 12 turns on line 0");
        // While the rows that decide it are not read, nothing is said of them.
        host = new P3Host(); host.Begin("ring"); for (int i = 0; i < 300; i++) host.Commit(); host.Back(280); for (int i = 0; i < 300; i++) host.Commit(); host.Tree = tree = new SolveTree(host); host.Tell(); host.Frames(2); Equal(tree.CountsOf(tree.Goals[0]), "", "a part is counted as the whole"); host.Settle(); Equal(tree.CountsOf(tree.Goals[0]), "320 steps, 320 turns \u00b7 280 steps, 280 turns on line 0");
        host = new P3Host(); host.Begin("ring"); for (int i = 0; i < 300; i++) host.Commit(); host.Back(280); for (int i = 0; i < 200; i++) host.Commit(); host.Back(100); for (int i = 0; i < 300; i++) host.Commit(); host.Tree = tree = new SolveTree(host); host.Tell(); host.Frames(4); tree.Toggle("goal/1"); Equal(P3Row(tree, "goal/1").Detail, "1 line in it");
    }

    private static void P3HereIsAStepOrNotKnownYet()
    {
        // The line is opened, its lines and goals are read, and the history is not yet.
        P3Host Fresh(Action<P3Host> solve, int frames) { var host = new P3Host(); solve(host); host.Tree = new SolveTree(host); host.Tell(); host.Frames(frames); return host; }
        static bool Act(SolveTree tree, long act) => Equals((object?)tree.Here, act);
        P3Host host = Fresh(solve => { solve.Commit(3); solve.Commit(5); solve.Commit(2); solve.Opens(2); }, 1); SolveTree tree = host.Tree!; Check(!Act(tree, 4), "the act that opened the line is where the solver stands"); Check(P3Rows(tree).All(row => row.Kind != TreeRowKind.Step), "the test is too late");
        tree.OpenLine(2, "again"); Equal((string.Join(",", host.Said), tree.Question), ("", null), "another line from there is refused, or asked for"); Equal(P3Sent(host), """session.branch.open {"at":2,"name":"again"}"""); host.Settle(); Equal((Act(tree, 2), tree.HereLine), (true, 5));
        // The act that opened it lies under many steps that were undone.
        host = Fresh(solve => { for (int i = 0; i < 500; i++) solve.Commit(); solve.Opens(200); for (int i = 0; i < 900; i++) solve.Commit(); solve.Back(900); }, 3); tree = host.Tree!; Check(!Act(tree, 501), "the act that opened the line is where the solver stands, until its row is read"); tree.Drag(300); tree.Leave(); tree.Move(1); tree.Walk(1); tree.Choose(null);
        tree.OpenLine(200); Equal((string.Join(",", host.Said), tree.Question), ("", null)); Equal(P3Sent(host), """session.branch.open {"at":200}"""); host.Settle(); Check(Act(tree, 200), "where the solver stands");
        // The first thing on the line was a step back inside a step that is not read, and it was undone: they are at that step and not before it.
        host = Fresh(solve => { solve.Commit(3); solve.Commit(5); for (int i = 0; i < 900; i++) solve.Commit(); solve.Back(900); solve.Opens(2); solve.Partial(2); solve.Back(); }, 2); tree = host.Tree!; Check(!Act(tree, 1), "the step before the one where the solver stands"); host.Settle(); Check(Act(tree, 2), "where the solver stands: " + tree.Here);
        // The line leaves before that step already, by the lines that are read, and the step back itself is not read yet.
        foreach (int frames in new[] { 0, 1 })
        {
            host = P3Open(solve => { solve.Commit(3); solve.Commit(5); solve.Opens(2); }); tree = host.Tree!; host.Does(() => host.Partial(2)); host.Does(() => host.Back()); host.Frames(frames); Check(!Act(tree, 1), "the step before the one where the solver stands, until the history is read");
            tree.OpenLine(1); Equal(host.Sent.Count, 0, "it goes back and nobody asked"); Equal(tree.Question?.Words, "Open a line at step 1? It goes back 1 step, 5 turns.");
        }
        // The list was drawn after the receipt and before the next reading, as in each frame.
        host = P3Open(solve => { solve.Commit(3); solve.Commit(5); solve.Commit(2); }); tree = host.Tree!; host.Does(() => host.Opens(2)); P3Rows(tree); tree.OpenLine(2); Equal((string.Join(",", host.Said), tree.Question?.Words), ("", null), "it is asked where the solver stands already"); Equal(P3Sent(host), """session.branch.open {"at":2}""");
        host = P3Open(solve => { solve.Commit(3); solve.Commit(5); solve.Back(); }); tree = host.Tree!; host.Does(() => host.Commit(4)); P3Rows(tree); long stands = host.At.Step; tree.OpenLine(stands); Equal((string.Join(",", host.Said), tree.Question?.Words), ("", null), "where the solver stands is refused"); P3Sent(host);
        // A step that opened a line by a turn is one, whether its row is read or not.
        host = Fresh(solve => { for (int i = 0; i < 5; i++) solve.Commit(); solve.Back(3); solve.Commit(); solve.Commit(); }, 2); Check(Act(host.Tree!, 10), "a step is not known");
    }

    // A host between the tree and the other one, which knows how many bytes its own answers took.
    private sealed class P3Scale(P3Host inner) : IRailHost
    {
        public long Took;
        private T Weigh<T>(Func<T> act) { long before = GC.GetAllocatedBytesForCurrentThread(); T made = act(); Took += GC.GetAllocatedBytesForCurrentThread() - before; return made; }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => Weigh(() => inner.Read(request, present));
        public string? Prepare() => inner.Prepare();
        public SentCall Send(string row, string args, bool confirms) => inner.Send(row, args, confirms);
        public void Say(string row, string why) => inner.Say(row, why);
        // What the act takes beside the answers of the host.
        public long Own(Action act) { long before = GC.GetAllocatedBytesForCurrentThread(); Took = 0; act(); return GC.GetAllocatedBytesForCurrentThread() - before - Took; }
    }

    // By what it allocates, which is the same on each machine: the older steps come page by page, and a commit comes to a solve of many steps.
    private static void P3APageAndACommitCostTheirOwnRows()
    {
        (long Pages, long Unseen, long Seen) Of(int steps)
        {
            var host = new P3Host(); for (int i = 0; i < steps; i++) { if (i % 1000 == 500) host.Begin("goal " + i); host.Entries[host.Order + 1] = new P3Host.Entry { Class = "word", Letters = 3, Turns = 3 }; host.Make(host.Order + 1, P3Act.Turns, 3); }
            var scale = new P3Scale(host); var tree = new SolveTree(scale); tree.Changed += () => { }; void Draws() { tree.Step(true, false); tree.Range(0, 30); }
            CommandReceipt Commits() { host.Commit(3); return host.Tell(); }
            tree.Take(host.Tell()); long pages = scale.Own(() => { for (int i = 0; i < steps / 200 + 5; i++) Draws(); }); Equal((tree.Placed, tree.Total), (true, steps));
            // Seen: three frames after it, which read the goals and the newest steps.
            long seen = 0, unseen = 0; for (int i = 0; i < 20; i++) { CommandReceipt receipt = Commits(); seen += scale.Own(() => { tree.Take(receipt); for (int n = 0; n < 3; n++) Draws(); }); } Equal(tree.Total, steps + 20L);
            for (int i = 0; i < 20; i++) { CommandReceipt receipt = Commits(); unseen += scale.Own(() => { tree.Take(receipt); tree.Step(false, false); }); }
            return (pages / steps, unseen / 20, seen / 20);
        }
        Of(1000); var (few, many) = (Of(2000), Of(20_000)); Console.WriteLine($"P3: bytes for a step that is read, for a commit out of sight and for one in sight: {few} with 2,000 steps, {many} with 20,000");
        Check(many.Pages < 2 * few.Pages, $"a page costs the steps before it: {few.Pages} bytes for a step, and {many.Pages} with ten times as many"); Check(many.Unseen < 2000, $"a commit that nobody sees costs {many.Unseen} bytes"); Check(many.Seen < 2 * few.Seen, $"a commit costs the whole history: {few.Seen} bytes, and {many.Seen} with ten times as many steps");
    }

    private static void P3APressIsNotRefusedForItsLength()
    {
        // A receipt was lost, so the whole history is read again: 25 pages.
        P3Host host = P3Open(solve => { for (int i = 0; i < 5000; i++) solve.Commit(); }); SolveTree tree = host.Tree!; host.Tree = null; host.Commit(); host.Tell(); host.Commit(); host.Tree = tree; host.Tell();
        tree.Go(10); Equal((string.Join(",", host.Said), tree.Question?.Words), ("", "Go back 4992 steps, 4992 turns?")); tree.Leave();
        // More goals than twelve pages have.
        host = new P3Host(); host.Commit(); for (int i = 0; i < 6500; i++) host.Begin("goal " + i); host.Commit(); host.Tree = tree = new SolveTree(host); host.Tell(); tree.OpenLine(1); Equal(string.Join(",", host.Said), ""); Check(tree.Question != null, "it is not asked");
        // A solve that changes under each reading is no solve that the solver saw, and the press ends.
        host = P3Open(solve => { for (int i = 0; i < 50; i++) solve.Commit(); }); tree = host.Tree!; host.Does(() => host.Commit()); Action again = null!; again = () => { host.Does(() => host.Commit()); host.Meanwhile = again; }; host.Meanwhile = again; tree.Go(10); Equal(P3Said(host), SolveRail.Moved); P3Nothing(host, "a press on a solve that runs away");
        // Also where each second reading brings a part, which the next change takes away again.
        host = P3Open(solve => { for (int i = 0; i < 1200; i++) solve.Begin("goal " + i); solve.Commit(); }); tree = host.Tree!; host.Does(() => host.Commit()); int asked = 0; again = () => { Check(++asked < 200, "it never ends to read"); if (asked % 2 == 0) host.Does(() => host.Commit()); host.Meanwhile = again; }; host.Meanwhile = again; tree.Go(0); Equal(P3Said(host), SolveRail.Moved);
    }

    private static void P3EachLineStandsUnderItsOwn()
    {
        // Line 5 leaves the way, 7 leaves 5, 9 leaves 5 as well, and 11 leaves 7.
        P3Host host = P3Open(solve => { for (int i = 0; i < 4; i++) solve.Commit(); solve.Opens(1); solve.Commit(); solve.Opens(6); solve.Commit(); solve.Opens(6); solve.Commit(); solve.Opens(8); solve.Commit(); solve.Selects(4); }); SolveTree tree = host.Tree!; host.Settle();
        (string, int)[] Lines() => P3Rows(tree).Where(row => row.Line != null).Select(row => (row.Key, row.Depth)).ToArray(); Sequence(Lines(), [("line/5", 1), ("line/7", 2), ("line/11", 3), ("line/9", 2)]);
        // Where the line between is hidden, a line stands where its own way leaves the one that is shown, and under no other.
        tree.HideLine(5); host.Settle(); Sequence(Lines(), [("line/7", 1), ("line/11", 2), ("line/9", 1)]); tree.ShowHidden(true); Sequence(Lines(), [("line/5", 1), ("line/7", 2), ("line/11", 3), ("line/9", 2)]); tree.ShowHidden(false);
        // The solver's own line, while they look at another one: closed, its row is where they are; open, the row of the step is.
        host = P3Open(P3Brief); tree = host.Tree!; tree.Look(0); tree.Toggle("goal/3"); Equal((P3Row(tree, "line/118").Folded, P3Row(tree, "line/118").Here), (true, true), "the line of the solver is not marked"); tree.Toggle("line/118"); Equal((P3Row(tree, "line/118").Here, P3Row(tree, "step/164").Here), (false, true));
    }
}
