using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The host of P3: the engine's tree (rust/c600-command/src/tree.rs) with the undo and the redo beside it, for the tests (tools/looklab/tests/AdrP3Tests.cs,
// which hold it against what the engine's own tests record) and for the page of the time line and the list (P3TreeUi.cs). No window of the program has it.
// What only the tests set stands at its first value here.
#pragma warning disable CS0649
internal static partial class Program
{
    private const string P3Changed = "KN5:stale.revision_changed", P3LongWay = "This way is long. Whether a closed lock holds something on it is found out when you go.";

    // ----- the host -----

    internal enum P3Act { Given, Turns, Kept, Crossing, Go, Open }

    internal sealed class P3Host : IRailHost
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
        public TreeHand? Hand;
        // The turns of a step, its moves, and what is being recorded with what was.
        public Func<long, int[]> Letters = order => Enumerable.Range(1, (int)Math.Min(40, order)).Select(n => (int)(order * 7 + n * 13) % 1200 * (n % 2 == 0 ? -1 : 1)).ToArray();
        public Func<long, (long Count, (int Orbit, long Pieces)[] Of)?> Moves = _ => (30, [(5, 12), (7, 18)]);
        public string? Recording;
        public readonly List<(string Name, long Steps)> Recordings = new();
        private long recordedFrom;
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

        // One act on one step, as history.action answers it.
        private JsonObject Single(string action, long entry, long? keep)
        {
            int[] letters = Letters(entry);
            if (action == "copy") return new JsonObject { ["entry"] = entry, ["recipe"] = new JsonArray(new JsonObject { ["kind"] = "word", ["moves"] = new JsonArray(letters.Select(letter => (JsonNode)letter).ToArray()) }) };
            if (action == "preview") return new JsonObject { ["row"] = "operation.preview", ["args"] = new JsonObject { ["draft"] = new JsonObject { ["history"] = new JsonObject { ["first"] = entry, ["last"] = entry } } } };
            return Undo.LastOrDefault() != entry || Entries[entry].Class is not "word" ? None("KN5:stale.undo_superseded") : new JsonObject { ["row"] = SolveHistory.PartialRow, ["args"] = new JsonObject { ["entry"] = entry, ["keep"] = keep }, ["confirm"] = false };
        }

        private JsonObject Recorder() => new()
        {
            ["phases"] = new JsonArray(new[] { "Prepare", "Core", "Cleanup" }.Select(phase => (JsonNode)new JsonObject { ["phase"] = phase, ["record"] = "solving/draft/" + phase.ToLowerInvariant(), ["notice"] = null, ["turns"] = 0, ["letters"] = new JsonArray(), ["refusal"] = null, ["parts"] = new JsonArray() }).ToArray()),
            ["recordings"] = new JsonObject { ["capturing"] = Recording == null ? null : new JsonObject { ["name"] = Recording, ["steps"] = At.Step - recordedFrom }, ["items"] = new JsonArray(Recordings.Select(one => (JsonNode)new JsonObject { ["name"] = one.Name, ["steps"] = one.Steps, ["draft"] = null }).ToArray()) },
        };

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
                case "history.action" when (string)asked["action"]! is "copy" or "preview" or "partial": value = Single((string)asked["action"]!, (long)asked["entry"]!, (long?)asked["move"]); break;
                case "history.action": Equal((string)asked["action"]!, "rollback"); value = Roll((long)asked["entry"]!); break;
                case "history.moved": value = Moves((long)asked["entry"]!) is not { } moved ? new JsonObject { ["entry"] = (long)asked["entry"]!, ["pending"] = true } : new JsonObject { ["entry"] = (long)asked["entry"]!, ["count"] = moved.Count, ["orbits"] = new JsonArray(moved.Of.Select(one => (JsonNode)new JsonArray(one.Orbit, one.Pieces)).ToArray()),
                    ["mask"] = Convert.ToBase64String(new byte[22_140]), ["stands"] = Convert.ToBase64String(Enumerable.Repeat((byte)3, 22_140).ToArray()) }; break;
                case "draft.phases": value = Recorder(); break;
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
            CommandReceipt receipt = new CommandReceipt(++sequence, "invoke", null, row, null, Array.Empty<Letter>(), outcome, null, message, "solve", true, HistoryChange.None, null, 0, new HistoryPlace(null, null, Undo.Count, Undo.Count + Redo.Count, Next(Undo), Next(Redo)),
                new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = Moment };
            Tree?.Take(receipt); Hand?.Take(receipt);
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
                    if (held == null) Stretches.Add(held = new Stretch { Number = Stretches.Select(one => one.Number).DefaultIfEmpty().Max() + 1, Version = 0 });
                    (held.Version, held.Line, held.First, held.Last, held.Name) = (held.Version + 1, (long)given["line"]!, (long)given["first"]!, (long)given["last"]!, (string)given["name"]! is { Length: > 0 } text ? text : null);
                    Order++; Workspace++; return default;
                case RecordingCall.Convert or RecordingCall.Play or "operation.preview": return default;
                case RecordingCall.Start: if (Recording != null) return No($"`{Recording}` is being recorded"); (Recording, recordedFrom) = ((string)given["name"]!, At.Step); Workspace++; return default;
                case RecordingCall.Stop:
                    if (Recording == null || Recording != (string)given["recording"]!) return No("no recording of that name is being recorded");
                    if (At.Step > recordedFrom) { Stretches.Add(new Stretch { Number = Stretches.Select(one => one.Number).DefaultIfEmpty().Max() + 1, Line = At.Line, First = Entries.Keys.First(order => order > recordedFrom), Last = At.Step, Name = Recording }); Order++; }
                    Recording = null; Workspace++; return default;
                case SolveHistory.PartialRow: Partial((long)given["keep"]!); return default;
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

    private static JsonObject P3Short(JsonNode entry) => new(new[] { "entry", "class", "line", "state", "ended_by", "letters", "partial" }.Select(field => KeyValuePair.Create(field, entry[field]?.DeepClone())));
    private static JsonObject P3Ref(string record, long version) => new() { ["record"] = record, ["version"] = version };
    // The screen's words: none of the engine's, and none that weighs a line or a step.
    internal static void P3Plain(string? words) => Check(words == null || !Regex.IsMatch(words, @"\b(draft|direct|phase|protect\w*|prepare|core|cleanup|better|best|good|recommend\w*|suggest\w*|next|safe|should|branch|KN\d)\b|[`{]", RegexOptions.IgnoreCase), "a word that the window does not use: " + words);

    // The solve of the brief, as rust/c600-command/tests/branches.rs makes it: 21 numbers back from 117, and a line that a turn opened at 118.
    internal static void P3Brief(P3Host host)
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
}
