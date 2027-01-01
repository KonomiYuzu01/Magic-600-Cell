using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// K0, step 3 (docs/progress/1.0/adr-round/K0.md, test 5): the one table of the core's panes. Whatever opens and closes, in every order, the
// calls that reach the host are those of the window before K0, whose code stands below as it was.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ViewSeatsTests() => new Action[]
    {
        K0T5TheCallsAreThoseOfBefore, K0T5APaneIsAsLargeAsItsSeat, K0T5AFifthViewIsRefused, K0T5ACallThatFailsIsMadeUpFor, K0T5BothViewsShowThePreviewOrNeither, K0T5NobodyElseTouchesAPane, K0T5ASmallOpeningIsDrawnWhereItStands,
    }.Select(run => (run.Method.Name, run));

    // The host: it writes down what it is asked, has a table as the core has it, and refuses what the core refuses.
    private sealed class K0Core : IPaneCalls
    {
        public readonly List<string> Calls = new();
        public readonly PaneRect?[] Table = new PaneRect?[4]; public readonly uint[] Has = new uint[4];
        public bool NoPreview, NoRecord; public int? FailsAt;
        private int Answer(string call) { Calls.Add(call); return FailsAt == Calls.Count ? 7 : 0; }
        public int Set(uint pane, ulong view, PaneRect at, uint style)
        {
            int answer = Answer($"set {pane} view {view} at {at.X},{at.Y} {at.Width}x{at.Height} style {style}"); if (answer != 0) return answer;
            for (int i = 0; i < 4; i++) Check(i == pane || Table[i] is not { } other || !other.Overlaps(at), $"pane {pane} over pane {i}: the core refuses the whole frame");
            Table[pane] = at; Has[pane] = 0; return 0;
        }
        public int Flags(uint pane, uint flags) { Check(Table[pane] != null, "flags for an empty pane"); int answer = Answer($"flags {pane} {flags}"); if (NoPreview && (flags & 2) != 0) return 5; if (answer == 0) Has[pane] = flags; return answer; }
        public int Record(uint pane, string view) { Check(Table[pane] != null, "a record for an empty pane"); int answer = Answer($"record {pane} {view}"); return NoRecord ? 5 : answer; }
        public int Clear(uint pane) { int answer = Answer("clear " + pane); if (answer == 0) Table[pane] = null; return answer; }
        public string Error() => "the host said no";
        public string[] Take() { string[] told = Calls.ToArray(); Calls.Clear(); return told; }
    }

    // What the window shows at a step, in the window's pixels.
    private sealed record K0Shown(PaneRect Global, PaneRect Local, bool Split, bool Raw, bool Antipode, (string Name, PaneRect At)[] Preview, PaneRect? Past, PaneRect? Own, int OwnOpening);

    private static readonly PaneRect K0Screen = new(0, 0, 1920, 1080);
    private static IReadOnlyList<PaneRect> K0Two(PaneRect at) => ViewPanes.Split(new PaneSpec("Local", at)).Select(half => half.Rect).ToArray();

    // The window before K0: Shell.SetPanes, SetPreviewPanes, SetPastPane, SetOwnPane and the three that found the openings, at 8c78b23f6.
    private sealed class K0Before
    {
        private (PaneRect Global, PaneRect Local) paned; private bool panedSplit; private (bool, bool) panedRaw; private PaneSpec[] previewPanes = Array.Empty<PaneSpec>(), panedPreview = Array.Empty<PaneSpec>(); private uint previewFirst, pastFirst; private bool previewWaits, pastWaits;
        private PaneSpec? pastPane, panedPast, ownPane, panedOwn; private int ownOpening; private PaneRect area;
        public readonly List<string> Said = new();
        public void Stale() => paned = default;
        public void Step(K0Shown now, K0Core core)
        {
            PaneLayout? main = now.Local.IsEmpty || now.Local.Overlaps(now.Global) ? null : ViewPanes.Layout(new[] { new PaneSpec("Global", now.Global), new PaneSpec("Local", now.Local) }); area = main?.Surface ?? now.Global;
            bool split = main != null && (now.Raw ? now.Antipode : now.Split);
            PaneSpec[] Primary() => main is { } pair ? pair.Panes.Select(p => p with { Rect = p.Rect.Offset(pair.Surface.X, pair.Surface.Y) }).ToArray() : new[] { new PaneSpec("Global", now.Global) };
            void Take(PaneLayout all, int primary) { area = all.Surface; if (main != null) main = new PaneLayout(area, all.Panes.Take(primary).ToArray()); }
            previewPanes = Array.Empty<PaneSpec>();
            if (now.Preview.Length > 0)
            {
                PaneSpec[] primary = Primary(), extras = now.Preview.Select(p => new PaneSpec(p.Name, p.At)).ToArray(); if (primary.Length + (split ? 1 : 0) + 2 > 4) extras = extras.Take(1).ToArray();
                bool fits = extras.All(p => ViewPanes.Inside(K0Screen, p.Rect)); Said.Add("preview " + fits);
                if (fits && !extras.Any(p => primary.Any(o => p.Rect.Overlaps(o.Rect))) && !(extras.Length == 2 && extras[0].Rect.Overlaps(extras[1].Rect))) { PaneLayout all = ViewPanes.Layout(primary.Concat(extras).ToArray()); Take(all, primary.Length); previewPanes = all.Panes.Skip(primary.Length).ToArray(); }
            }
            pastPane = null; PaneSpec Of(PaneSpec pane, PaneRect was) => pane with { Rect = pane.Rect.Offset(was.X, was.Y) };
            if (now.Past is { } rect)
            {
                PaneSpec[] primary = Primary(), previews = previewPanes.Select(p => Of(p, area)).ToArray();
                if (primary.Length + (split ? 1 : 0) + previews.Length >= 4) Said.Add("past no pane");
                else
                {
                    bool fits = ViewPanes.Inside(K0Screen, rect); Said.Add("past " + fits);
                    if (fits && !primary.Concat(previews).Any(p => p.Rect.Overlaps(rect))) { PaneLayout all = ViewPanes.Layout(primary.Concat(previews).Append(new PaneSpec("History", rect)).ToArray()); Take(all, primary.Length); previewPanes = all.Panes.Skip(primary.Length).Take(previews.Length).ToArray(); pastPane = all.Panes[^1]; }
                }
            }
            ownPane = null; if (ownOpening != now.OwnOpening) (ownOpening, panedOwn) = (now.OwnOpening, null);
            if (now.Own is { } mine)
            {
                PaneSpec[] primary = Primary(), previews = previewPanes.Select(p => Of(p, area)).ToArray(), past = pastPane is { } record ? new[] { Of(record, area) } : Array.Empty<PaneSpec>(), others = primary.Concat(previews).Concat(past).ToArray();
                bool slot = primary.Length + (split ? 1 : 0) + previews.Length + past.Length < 4, fits = ViewPanes.Inside(K0Screen, mine) && !others.Any(p => p.Rect.Overlaps(mine)); Said.Add(!slot ? "own no pane" : "own " + fits);
                if (slot && fits) { PaneLayout all = ViewPanes.Layout(others.Append(new PaneSpec("Own", mine)).ToArray()); Take(all, primary.Length); previewPanes = all.Panes.Skip(primary.Length).Take(previews.Length).ToArray(); if (past.Length > 0) pastPane = all.Panes[primary.Length + previews.Length]; ownPane = all.Panes[^1]; }
            }
            SetPanes(now, core, main);
        }
        private void SetPanes(K0Shown now, K0Core core, PaneLayout? layout)
        {
            PaneRect local = layout is null ? default : now.Local, globalPane = layout is null && previewPanes.Length == 0 && pastPane is null && ownPane is null ? default : now.Global;
            if (paned == (globalPane, local) && panedSplit == now.Split && panedRaw == (now.Raw, now.Antipode) && panedPast == pastPane && panedOwn == ownPane && panedPreview.SequenceEqual(previewPanes))
            { if (previewWaits) SetPreview(core, previewFirst); if (pastWaits) SetPast(core, pastFirst); return; }
            core.Clear(0); core.Clear(1); core.Clear(2); if (previewPanes.Length > 0 || panedPreview.Length > 0 || pastPane is not null || panedPast is not null || ownPane is not null || panedOwn is not null) core.Clear(3);
            uint next = 1;
            if (layout is not null)
            {
                PaneRect g = layout.Panes[0].Rect, l = layout.Panes[1].Rect; core.Set(0, 1, g, 1);
                if (now.Raw) { PaneRect[] raw = now.Antipode ? K0Two(l).ToArray() : new[] { l }; for (int i = 0; i < raw.Length; i++) { core.Set((uint)i + 1, 2, raw[i], 2); if (i == 1) core.Flags((uint)i + 1, 1); } next += (uint)raw.Length; }
                else { PaneRect[] copies = now.Split ? K0Two(l).ToArray() : new[] { l }; for (int i = 0; i < copies.Length; i++) core.Set((uint)i + 1, 2, copies[i], i == 1 ? 3u : 2u); next += (uint)copies.Length; }
            }
            else if (previewPanes.Length > 0 || pastPane is not null || ownPane is not null) core.Set(0, 1, now.Global.Offset(-area.X, -area.Y), 1);
            SetPreview(core, next); SetPast(core, next + (uint)previewPanes.Length); panedOwn = null;
            if (ownPane is { } pane) { core.Set(next + (uint)previewPanes.Length + (pastPane is null ? 0u : 1u), 3, pane.Rect, 1); panedOwn = pane; }
            paned = (globalPane, local); panedSplit = now.Split; panedRaw = (now.Raw, now.Antipode);
        }
        private void SetPreview(K0Core core, uint first)
        {
            previewFirst = first; previewWaits = false;
            foreach (PaneSpec pane in previewPanes) { core.Set(first, 1, pane.Rect, 4); if (core.Flags(first, pane.View == "Preview before" ? 6u : 2u) != 0) { core.Clear(first); previewWaits = true; } first++; }
            panedPreview = previewPanes;
        }
        private void SetPast(K0Core core, uint slot)
        {
            pastFirst = slot; pastWaits = false; if (pastPane is not { } pane) { panedPast = null; return; }
            core.Set(slot, 1, pane.Rect, 0); if (core.Record(slot, HistoryViews.Source) != 0) { core.Clear(slot); pastWaits = true; Said.Add("past: " + core.Error()); }
            panedPast = pastPane;
        }
    }

    // The window now: what Shell does at a step (HostPanes.cs), with the same openings.
    private sealed class K0Now
    {
        public readonly ViewSeats Seats = new(); public readonly List<string> Said = new(); private int ownOpening; public uint Flags;
        public bool Step(K0Shown now, IPaneCalls core)
        {
            Seats.Begin(K0Screen, now.Global, now.Local.IsEmpty || now.Local.Overlaps(now.Global) ? null : now.Local, new(now.Split, now.Raw, now.Antipode), Flags);
            if (ownOpening != now.OwnOpening) { ownOpening = now.OwnOpening; Seats.Forget("Own"); }
            if (now.Preview.Length > 0)
            {
                ViewSeat[] seats = now.Preview.Take(Seats.Taken + 2 > 4 ? 1 : 2).Select(p => new ViewSeat(p.Name, 1, p.At, 4, p.Name == "Preview before" ? 6u : 2u)).ToArray();
                Said.Add("preview " + (Seats.Ask("Preview", seats) != SeatAnswer.Outside));
            }
            if (now.Past is { } past) { SeatAnswer answer = Seats.Ask("Past", new[] { new ViewSeat("History", 1, past, 0, Record: HistoryViews.Source) }, why => Said.Add("past: " + why)); Said.Add(answer == SeatAnswer.NoPane ? "past no pane" : "past " + (answer != SeatAnswer.Outside)); }
            if (now.Own is { } own) { SeatAnswer answer = Seats.Ask("Own", new[] { new ViewSeat("Own", 3, own, 1) }); Said.Add(answer == SeatAnswer.NoPane ? "own no pane" : "own " + (answer == SeatAnswer.Taken)); }
            return Seats.Lay(core, new ViewSeat("Global", 1, now.Global, 1), () => (now.Raw ? now.Antipode : now.Split) ? K0Two(now.Local).Select((half, i) => new ViewSeat("Local", 2, half, !now.Raw && i == 1 ? 3u : 2u, now.Raw && i == 1 ? 1u : 0u)).ToArray() : new[] { new ViewSeat("Local", 2, now.Local, 2) });
        }
    }

    private static readonly K0Shown K0Alone = new(new(10, 40, 700, 700), default, false, false, false, Array.Empty<(string, PaneRect)>(), null, null, 0);
    private static readonly PaneRect K0Local = new(720, 40, 600, 700);
    private static readonly (string, PaneRect)[] K0Both = { ("Preview before", new(1330, 40, 280, 300)), ("Preview after", new(1620, 40, 280, 300)) };

    // K0: in a small window with Local hidden the opening of Global is lower than the core's least surface. Its picture is drawn there all the same,
    // and is not left where the opening was before; the surface is large enough for the core, and the pane is the opening to the pixel.
    private static void K0T5ASmallOpeningIsDrawnWhereItStands()
    {
        var core = new K0Core(); var seats = new ViewSeats();
        PaneRect[] steps = { new(10, 40, 700, 700), new(600, 300, 340, 90), new(700, 200, 100, 400), new(5, 3, 60, 60), new(600, 300, 340, 90), new(10, 40, 700, 700) };
        foreach (PaneRect? local in new PaneRect?[] { null, new(600, 400, 340, 20) })
            foreach (PaneRect at in steps)
            {
                seats.Begin(K0Screen, at, local is { } two && !two.Overlaps(at) ? two : null, default); PaneRect surface = seats.Surface; seats.Lay(core, new ViewSeat("Global", 1, at, 1), () => new[] { new ViewSeat("Local", 2, local!.Value, 2) });
                Check(surface.Width >= 128 && surface.Height >= 128 && surface.X <= at.X && surface.Y <= at.Y && surface.Right >= at.Right && surface.Bottom >= at.Bottom, $"{at}: the surface is {surface}");
                bool alone = local is not { } other || other.Overlaps(at); if (alone && at.Width >= 128 && at.Height >= 128) { Check(core.Table.All(pane => pane == null) && surface == at, at + ": a large view alone has a pane"); continue; }
                Equal(core.Table[0]?.Offset(surface.X, surface.Y), at, "where Global is drawn"); Check(core.Table[0] is { X: >= 0, Y: >= 0 } pane0 && pane0.Right <= surface.Width && pane0.Bottom <= surface.Height, at + ": the pane lies outside the surface");
            }
        seats.Begin(K0Screen, default, null, default); Check(seats.Surface.IsEmpty, "a view that is not there has a surface");
    }

    private static void K0T5TheCallsAreThoseOfBefore()
    {
        PaneRect past = new(1330, 400, 500, 300), own = new(10, 760, 500, 300);
        // One act each: what opens, closes, moves or lies out of the window.
        var acts = new (string Name, Func<K0Shown, K0Shown> Do)[]
        {
            ("Local", now => now with { Local = now.Local.IsEmpty ? K0Local : default }), ("the cut", now => now with { Split = !now.Split }), ("the raw view", now => now with { Raw = !now.Raw }), ("the antipode", now => now with { Antipode = !now.Antipode }),
            ("the preview", now => now with { Preview = now.Preview.Length == 0 ? K0Both : Array.Empty<(string, PaneRect)>() }), ("one end", now => now with { Preview = new[] { K0Both[1] } }), ("the past", now => now with { Past = now.Past == null ? past : null }), ("the own view", now => now with { Own = now.Own == null ? own : null, OwnOpening = now.Own == null ? now.OwnOpening + 1 : now.OwnOpening }),
            ("a wider Global", now => now with { Global = now.Global with { Width = now.Global.Width == 700 ? 650 : 700 } }), ("everything a little further", now => now with { Global = now.Global.Offset(3, 2) }), ("the past outside", now => now with { Past = new(1700, 900, 500, 300) }), ("the own view over Global", now => now with { Own = new(20, 60, 300, 300) }), ("Local over Global", now => now with { Local = new(500, 40, 600, 600) }),
            ("no act", now => now),
        };
        var random = new Random(5); int panes = 0, same = 0; var seen = new HashSet<string>();
        for (int run = 0; run < 400; run++)
        {
            var before = new K0Before(); var now = new K0Now(); K0Core old = new(), fresh = new(); K0Shown shown = K0Alone; var done = new List<string>();
            for (int step = 0; step < 40; step++)
            {
                var act = acts[random.Next(acts.Length)]; done.Add(act.Name); shown = act.Do(shown); old.NoPreview = fresh.NoPreview = random.Next(4) == 0; old.NoRecord = fresh.NoRecord = random.Next(4) == 0;
                if (random.Next(20) == 0) { before.Stale(); now.Seats.Stale(); done.Add("another shape"); }
                before.Step(shown, old); now.Step(shown, fresh); string[] theirs = old.Take(), ours = fresh.Take(); string way = string.Join(", ", done);
                Check(ours.SequenceEqual(theirs), $"other calls after {way}:\n  before {string.Join("; ", theirs)}\n  now    {string.Join("; ", ours)}");
                Check(now.Said.OrderBy(word => word).SequenceEqual(before.Said.OrderBy(word => word)), $"other words after {way}: {string.Join("; ", now.Said)} for {string.Join("; ", before.Said)}"); now.Said.Clear(); before.Said.Clear();
                Check(fresh.Table.SequenceEqual(old.Table), "another table"); panes = Math.Max(panes, fresh.Table.Count(pane => pane != null)); if (ours.Length == 0) same++; foreach (string call in ours) seen.Add(call.Split(' ')[0] + call.Split(' ')[1]);
            }
        }
        Check(panes == 4 && same > 1000 && seen.Count >= 4 * 2 + 3 + 2, $"the walk saw too little: {panes} panes, {same} steps at rest, {string.Join(" ", seen)}");
    }

    // Never: a view that draws in a hole of another size than the plan says. The plan's places go into the table pixel by pixel.
    private static void K0T5APaneIsAsLargeAsItsSeat()
    {
        PlanSet plain = K0PlainPlans(); PlainStyle style = K0PlainStyle(); int seen = 0;
        foreach (var (name, plans) in K0Styles().Append((PlainStyle.Id, plain))) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in K0Windows)
        {
            PlanWindow window = K0Window(size); FloorPlan plan = plans.Of(room, jumble); Places places = plans.Lay(plans.Fit(plan, window), window, style); PaneRect global = places.Of(Parts.Global)!.At, local = places.Of(Parts.Local)!.At;
            var core = new K0Core(); var now = new K0Now(); now.Step(K0Alone with { Global = global, Local = local }, core); PaneRect surface = now.Seats.Surface;
            Equal(core.Table[0]!.Value.Offset(surface.X, surface.Y), global, $"{name}, {room}, {size}: Global's hole"); Equal(core.Table[1]!.Value.Offset(surface.X, surface.Y), local, $"{name}, {room}, {size}: Local's hole"); Equal(now.Seats.Global, global); seen++;
        }
        Equal(seen, 7 * 4 * 2 * 5);
    }

    private static void K0T5AFifthViewIsRefused()
    {
        var core = new K0Core(); var now = new K0Now(); K0Shown four = K0Alone with { Local = K0Local, Split = true, Past = new(1330, 400, 500, 300) };
        now.Step(four, core); Equal(now.Seats.Taken, 4); string[] table = core.Table.Select(pane => pane.ToString()!).ToArray(); now.Said.Clear();
        now.Step(four with { Own = new(10, 760, 500, 300), OwnOpening = 1 }, core); Sequence(now.Said, new[] { "past True", "own no pane" }, "the fifth view says nothing: " + string.Join("; ", now.Said)); Sequence(core.Table.Select(pane => pane.ToString()!), table, "the fifth view took a pane of another"); Check(now.Seats.Has("Past") && !now.Seats.Has("Own"), "who stands");
        Check(OwnStageView.NoSlotWords.Length > 0 && Repo("renderer/shell/project/ShellAdapters.Own.cs").Contains("SetRoom(answer != SeatAnswer.NoPane,", StringComparison.Ordinal) && Repo("renderer/shell/project/ShellAdapters.Past.cs").Contains("Room(answer != SeatAnswer.NoPane,", StringComparison.Ordinal), "the refused view has no line");
        // The split ends: there is room now, and nobody has to ask twice.
        now.Step(four with { Split = false, Own = new(10, 760, 500, 300), OwnOpening = 1 }, core); Check(now.Seats.Has("Own") && core.Table.All(pane => pane != null), "the own view waits for ever");
    }

    private static void K0T5ACallThatFailsIsMadeUpFor()
    {
        K0Shown all = K0Alone with { Local = K0Local, Preview = new[] { K0Both[1] }, Past = new(1330, 400, 500, 300) }; var whole = new K0Core(); new K0Now().Step(all, whole); int calls = whole.Calls.Count;
        for (int fails = 1; fails <= calls; fails++)
        {
            // Whichever call fails, the step says so, and the next one leaves the table as if nothing had been; also where the window shows less by then.
            foreach (K0Shown then in new[] { all, K0Alone })
            {
                var core = new K0Core { FailsAt = fails }; var now = new K0Now(); bool threw = false; try { now.Step(all, core); } catch (InvalidOperationException error) { threw = error.Message.EndsWith("answered 7: the host said no", StringComparison.Ordinal); }
                core.FailsAt = null; bool soft = whole.Calls[fails - 1].StartsWith("flags", StringComparison.Ordinal) || whole.Calls[fails - 1].StartsWith("record", StringComparison.Ordinal); Check(threw != soft, "a failed call: " + whole.Calls[fails - 1]);
                now.Step(then, core); if (soft) now.Step(then, core); var clean = new K0Core(); new K0Now().Step(then, clean); Check(core.Table.SequenceEqual(clean.Table), $"call {fails}, {whole.Calls[fails - 1]}, leaves a pane behind");
            }
        }
        // A preview without its picture is no preview that was shown.
        var late = new K0Core { NoPreview = true }; var wait = new K0Now(); wait.Step(all, late); Check(!wait.Seats.Shows("Preview after") && wait.Seats.Has("Preview") && late.Table[2] == null, "an empty pane counts as a shown preview"); late.NoPreview = false; wait.Step(all, late); Check(wait.Seats.Shows("Preview after") && late.Table[2] != null, "the preview is not asked again");
        // The view that a pane showed is another one now: it is set anew, and until then nobody takes it for the new one.
        K0Shown own = K0Alone with { Own = new(10, 760, 500, 300), OwnOpening = 1 }; var core2 = new K0Core(); var now2 = new K0Now(); now2.Step(own, core2); core2.Take(); now2.Seats.Forget("Own"); Check(!now2.Seats.Has("Own"), "the earlier view stands for the new one"); Check(now2.Step(own, core2) && now2.Seats.Has("Own") && core2.Take().Length > 0, "the new view has no pane"); Check(!now2.Step(own, core2) && core2.Take().Length == 0, "a table at rest is set again");
        now2.Seats.Forget("Own"); now2.Step(K0Alone with { OwnOpening = 1 }, core2); Check(core2.Table.All(pane => pane == null), "a view that is gone keeps its pane");
    }

    // Never: a preview in one of the two views and the state in the other, or a mark over a picture that is the state's.
    private static void K0T5BothViewsShowThePreviewOrNeither()
    {
        K0Shown pair = K0Alone with { Local = K0Local }, raw = pair with { Raw = true, Antipode = true };
        // Only the flags are another: no pane is cleared or set, and the half that has one of its own keeps it.
        var core = new K0Core(); var now = new K0Now(); now.Step(raw, core); core.Take(); now.Flags = 2; Check(!now.Step(raw, core), "the table is made anew for a preview"); Sequence(core.Take(), new[] { "flags 0 2", "flags 1 2", "flags 2 3" }, "the preview comes"); Equal(now.Seats.PairFlags, 2u);
        now.Step(raw, core); Equal(core.Take().Length, 0, "calls at rest"); now.Flags = 6; now.Step(raw, core); Sequence(core.Take(), new[] { "flags 0 6", "flags 1 6", "flags 2 7" }, "its first picture"); now.Flags = 0; now.Step(raw, core); Sequence(core.Take(), new[] { "flags 0 0", "flags 1 0", "flags 2 1" }, "the state again"); Equal(now.Seats.PairFlags, 0u);
        // The host has no picture for it yet: both views show the state, and they are asked again at each step.
        core.NoPreview = true; now.Flags = 2; now.Step(raw, core); Sequence(core.Has, new uint[] { 0, 0, 1, 0 }, "a refused preview"); Equal(now.Seats.PairFlags, 0u, "the mark stands over the state"); now.Step(raw, core); Check(core.Calls.Count > 0, "nobody asks again"); core.NoPreview = false; now.Step(raw, core); Sequence(core.Has, new uint[] { 2, 2, 3, 0 }, "the preview that was late"); Equal(now.Seats.PairFlags, 2u);
        // Global alone has a pane for as long as a preview stands in it.
        var one = new K0Core(); var alone = new K0Now { Flags = 2 }; alone.Step(K0Alone, one); Check(one.Table[0] != null && one.Has[0] == 2 && alone.Seats.PairFlags == 2, "Global alone shows no preview"); alone.Flags = 0; alone.Step(K0Alone, one); Check(one.Table.All(pane => pane == null), "Global alone keeps a pane");
        // Whatever opens, fails or is refused, in every order: both or neither, and what the table says is what the host has.
        var random = new Random(8); int shown = 0, refused = 0; PaneRect past = new(1330, 400, 500, 300);
        for (int run = 0; run < 300; run++)
        {
            var host = new K0Core(); var window = new K0Now(); K0Shown stands = K0Alone;
            for (int step = 0; step < 40; step++)
            {
                stands = random.Next(7) switch { 0 => stands with { Local = stands.Local.IsEmpty ? K0Local : default }, 1 => stands with { Split = !stands.Split }, 2 => stands with { Raw = !stands.Raw }, 3 => stands with { Antipode = !stands.Antipode }, 4 => stands with { Past = stands.Past == null ? past : null }, _ => stands };
                if (random.Next(3) == 0) window.Flags = new uint[] { 0, 2, 6 }[random.Next(3)]; host.NoPreview = random.Next(4) == 0; host.Calls.Clear(); host.FailsAt = random.Next(6) == 0 ? random.Next(1, 6) : null;
                try { window.Step(stands, host); } catch (InvalidOperationException) { continue; }
                uint[] both = Enumerable.Range(0, stands.Local.IsEmpty ? 1 : (stands.Raw ? stands.Antipode : stands.Split) ? 3 : 2).Where(pane => host.Table[pane] != null).Select(pane => host.Has[pane] & 6).Distinct().ToArray();
                Check(both.Length <= 1 && (both.Length == 0 ? 0 : both[0]) == window.Seats.PairFlags, $"one view has {string.Join(" and the other ", both)}, and the table says {window.Seats.PairFlags}"); if (window.Seats.PairFlags != 0) shown++; else if (window.Flags != 0) refused++;
            }
        }
        Check(shown > 1000 && refused > 200, $"the walk saw too little: {shown} previews, {refused} refused");
    }

    private static void K0T5NobodyElseTouchesAPane()
    {
        foreach (string file in System.IO.Directory.GetFiles(System.IO.Path.Combine(Root, K2P2Source.TrimEnd('/')), "*.cs", System.IO.SearchOption.AllDirectories))
        {
            string name = System.IO.Path.GetFileName(file); if (name is "HostPanes.cs" or "HostLibrary.cs" or "HostLibrary.Films.cs" || file.Contains("obj", StringComparison.Ordinal)) continue; string source = System.IO.File.ReadAllText(file);
            foreach (string call in new[] { ".SetPane(", ".SetPaneFlags(", ".SetPaneRecord(", ".ClearPane(" }) Check(!source.Contains(call, StringComparison.Ordinal), name + " sets a pane beside the table: " + call);
        }
        string shell = Repo(K2P2Source + "HostPanes.cs"); Check(shell.IndexOf("SeatPreview();", StringComparison.Ordinal) is >= 0 and var one && shell.IndexOf("SeatPast();", StringComparison.Ordinal) is var two && shell.IndexOf("SeatOwn();", StringComparison.Ordinal) is var three && one < two && two < three, "the order in which the further views ask");
    }
}
