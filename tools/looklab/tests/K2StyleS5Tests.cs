using System;
using System.Collections.Generic;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using K0Seats = Magic600.Chrome.Seats;

// K2's art round, row S5: the arrangements of the six styles in the window. What must never happen comes first: a wrong or missing plan that leaves
// the window without a view; a change of style that closes what was open; an arrangement of `plain` that is another one by a pixel; a style's colours
// over those that the person chose. The files and the cases in which each plan stands are K2SkeletonTests'. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS5Tests() => new Action[]
    {
        S5AFailingPlanLeavesTheRoomItsViews, S5AnEdgeIsDraggedThroughAFailure, S5AChangeOfStyleClosesNothing, S5TheWindowWithoutSeatsHandsOverWhatIsOpen, S5WhatTheSolverDoesLaterCounts, S5PlainStandsWhereItStood, S5TheViewsKeepTheirLeast,
        S5WhatStandsTogether, S5TheRailIsAQuietCardWithJumble, S5ThePointsWithoutAChange, S5TheColoursOfTheStylesAreApart, S5AChosenPaletteWins, S5NoFrameOfAMoveChangesTheColours, S5APuzzleBlockHoldsNoColour,
    }.Select(run => (run.Method.Name, run)).Concat(K2StyleS5dTests()).Concat(K2StyleS5eTests());

    private static readonly (Room Room, bool Jumble)[] S5Rooms = { (Room.Solve, false), (Room.Solve, true), (Room.Write, false), (Room.Research, false), (Room.Review, false) };
    private static readonly Func<PlanSet, FloorPlan, FloorPlan> S5AsItIs = (_, plan) => plan;
    private static void S5BothViews(Places places, string where)
    {
        Check(places.Faults().Count == 0, where + ": " + string.Join("; ", places.Faults()));
        foreach (string view in new[] { Parts.Global, Parts.Local }) Check(places.Views.Count(place => place.Parts.Contains(view) && !place.At.IsEmpty) == 1, where + ": no " + view);
    }

    // ----- never: a window without its views -----

    private static void S5AFailingPlanLeavesTheRoomItsViews()
    {
        PlanSet plain = K0PlainPlans(), good = K0Styles().Single(one => one.Style == "graphite").Plans; var style = new K0Named("graphite");
        // The ring covers the views where its form leaves no room for them: the fault is found only by the layout.
        JsonNode doc = JsonNode.Parse(Read("data/design/styles/graphite/plans.json"))!, ring = JsonNode.Parse(K0RingPlans)!; JsonArray all = doc["plans"]!.AsArray(); JsonNode solve = all.First(plan => plan!["room"]!.GetValue<string>() == "Solve" && !plan["jumble"]!.GetValue<bool>())!, over = ring["plans"]![0]!;
        solve["tree"] = over["tree"]!.DeepClone(); solve["gives"] = over["gives"]!.DeepClone(); solve["small"] = "solve"; solve.AsObject().Remove("third"); if (ring["shapes"] is JsonObject forms) foreach (var seat in forms) { doc["shapes"] ??= new JsonObject(); JsonObject own = doc["shapes"]!.AsObject(); own[seat.Key] ??= new JsonObject(); foreach (var shape in seat.Value!.AsObject()) own[seat.Key]!.AsObject()[shape.Key] = shape.Value!.DeepClone(); }
        PlanSet covers = PlanSet.Parse(doc.ToJsonString(), plain); Equal(string.Join("; ", covers.Faults), "", "the fixture is refused while it is read");
        foreach (bool throws in new[] { false, true })
        {
            var said = new List<string>(); var choice = new PlanChoice(); PlanSet set = throws ? good : covers; int fell = 0;
            FloorPlan Way(PlanSet of, FloorPlan plan) => throws && of.Style == "graphite" && plan.Room == Room.Solve && !plan.Jumble ? throw new InvalidOperationException("the plan broke") : plan;
            for (int turn = 0; turn < 3; turn++) foreach (var size in K0Windows) foreach (var (room, jumble) in S5Rooms)
            {
                Places places = choice.Lay(set, room, jumble, Way, K0Window(size), false, style, said.Add); string where = $"{room}, Jumble {jumble}, {size}, throws {throws}"; S5BothViews(places, where);
                bool bad = room == Room.Solve && !jumble; if (bad && choice.Plan!.Style == PlainStyle.Id) fell++; else if (!bad) Equal(choice.Plan!.Style, "graphite", where + ": another room fell with it");
            }
            Check(throws ? fell == 15 : fell > 0, $"the plan stood {15 - fell} times of 15"); Equal(said.Count, 1, string.Join("\n", said)); foreach (string word in new[] { "graphite", "Solve", throws ? "the plan broke" : "covers" }) Check(said[0].Contains(word, StringComparison.Ordinal), "the line does not say " + word + ": " + said[0]);
        }
        // A plan that is not there, and the last resort: plain's own plan is laid out as it is, and a failure of it is the frame's to answer.
        PlanSet none = PlanSet.Parse("""{"format":"magic600-style-plans","version":1,"style":"none","plans":[]}""", plain); var quiet = new List<string>();
        foreach (var (room, jumble) in S5Rooms) S5BothViews(new PlanChoice().Lay(none, room, jumble, S5AsItIs, new(1280, 720, 1), false, style, quiet.Add), "a style without plans, " + room); Equal(quiet.Count, 0);
        S5Refused<InvalidOperationException>(() => new PlanChoice().Lay(plain, Room.Solve, false, (_, _) => throw new InvalidOperationException(), new(1280, 720, 1), false, style, quiet.Add));
    }
    private static void S5Refused<T>(Action run) where T : Exception { try { run(); } catch (T) { return; } throw new Exception("nothing was refused"); }

    // While an edge is dragged the window does not go to and fro between the two plans, and afterwards the style has its room again.
    private static void S5AnEdgeIsDraggedThroughAFailure()
    {
        PlanSet good = K0Styles().Single(one => one.Style == "paper").Plans; PlainStyle style = K0PlainStyle(); var said = new List<string>(); var choice = new PlanChoice(); int width = 0;
        FloorPlan Way(PlanSet of, FloorPlan plan) => of.Style == "paper" && width % 100 == 0 ? throw new InvalidOperationException("the plan broke") : plan; var stood = new List<string>();
        void At(int wide, bool dragging) { width = wide; S5BothViews(choice.Lay(good, Room.Solve, false, Way, new(wide, 900, 1), dragging, style, said.Add), "at " + wide); stood.Add(choice.Plan!.Style); }
        At(1750, false); foreach (int wide in new[] { 1740, 1700, 1690, 1600, 1550 }) At(wide, true); At(1550, false); Equal(string.Join(" ", stood), "paper paper plain plain plain plain paper"); Equal(said.Count, 1);
    }

    // ----- never: a change of style that closes what was open -----

    private static string[] S5Seen(Seating seating) => seating.Now.Where(seat => seat.Open).SelectMany(seat => seat.Fronts).OrderBy(part => part, StringComparer.Ordinal).ToArray();
    private static void S5AChangeOfStyleClosesNothing()
    {
        PlainStyle style = K0PlainStyle(); var random = new Random(512); var sets = K0Styles(); string[] has = Parts.All.Select(part => part.Id).Where(part => part != Parts.Further).ToArray(); int kept = 0, moved = 0, waits = 0, pulled = 0;
        foreach (var (from, a) in sets) foreach (var (to, b) in sets.Where(one => one.Style != from)) foreach (var (room, jumble) in S5Rooms) foreach (var size in K0Windows)
        {
            string where = $"{from} to {to}, {room}, Jumble {jumble}, {size}: "; PlanWindow window = K0Window(size); Places Of(PlanSet of) => of.Lay(of.Fit(of.Of(room, jumble), window), window, style);
            var seating = new Seating(); foreach (string part in has) seating.Put(part, Parts.Of(part)!.Seat); seating.Take(Of(a)); for (int i = 0; i < 4; i++) seating.Show(has[random.Next(has.Length)]);
            string[] before = S5Seen(seating); string? last = seating.Drawer == null ? null : seating.Now.Single(seat => seat.Drawer && seat.Open).Front; if (last != null) pulled++;
            void Turn(PlanSet of) { SeatsKept open = seating.Keep().Turned(); seating.Take(Of(of)); seating.Back(open); } Turn(b);
            foreach (string part in before)
            {
                Check(seating.IsOpen(part), where + part + " was open and is closed"); if (seating.Shows(part)) { kept++; if (seating.Of(part)!.Place.Seat.Id != Parts.Of(part)!.Seat) moved++; continue; }
                // It waits where the plan has no seat for it, or behind the tab of another one that was open too.
                waits++; SeatNow seat = seating.Of(part)!; Check(seating.Waiting.Contains(part) && (seat.Drawer || before.Contains(seat.Front)), $"{where}{part} gave way to {seat.Front}, which nobody had open");
            }
            // The drawer that the solver pulled out is theirs in the next style too; no other one opens by itself.
            if (last != null) Check(seating.Shows(last), where + last + " was in the open drawer"); else Equal(seating.Drawer, null, where + "a drawer opens by itself");
            Equal(seating.Now.SelectMany(seat => seat.Parts).Distinct().Count(), has.Length, where + "a part is lost or stands twice");
            // Back in the first style, by way of the others, everything is where it was. What stood in the open drawer, and had a seat meanwhile, waits in it.
            if (random.Next(2) == 0) Turn(sets[random.Next(sets.Count)].Plans); Turn(a); string[] after = S5Seen(seating); Check(before.All(part => after.Contains(part) || part == last && seating.Waiting.Contains(part)), $"{where}there and back: {string.Join(", ", before.Except(after))} went, {string.Join(", ", after.Except(before))} came"); Check(!seating.Waiting.Any(seating.Shows), where + "a part waits that is on the screen");
        }
        Check(kept > 1000 && moved > 100 && waits > 100 && pulled > 100, $"the walk saw too little: {kept} {moved} {waits} {pulled}");
    }

    private static void S5TheWindowWithoutSeatsHandsOverWhatIsOpen()
    {
        PlainStyle style = K0PlainStyle(); PlanWindow window = new(1920, 1080, 1); PlanSet set = K0Styles()[0].Plans; Seating Fresh() { var seating = new Seating(); foreach (PartKind part in Parts.All.Where(part => part.Id != Parts.Further)) seating.Put(part.Id, part.Seat); seating.Take(set.Lay(set.Fit(set.Of(Room.Solve, false), window), window, style)); return seating; }
        // From `plain`: the docks had Locks and Help, and the last time a style was on the room had Help in front of another.
        Seating seats = Fresh(); Check(!seats.Shows(Parts.Locks), "the fixture: Locks is in front by itself"); seats.Back(SeatsKept.None.After(new[] { Parts.Locks, Parts.Help })); Check(seats.Shows(Parts.Locks), "what was open in plain is behind a tab"); Check(seats.IsOpen(Parts.Help) && seats.Drawer == null, "Help has no seat here: it waits, and nothing covers the views");
        SeatsKept was = seats.Keep().Turned(); Seating again = Fresh(); again.Back(was.After(new[] { Parts.Piece })); Check(again.Shows(Parts.Piece) && again.IsOpen(Parts.Locks) && again.IsOpen(Parts.Help), "what the room had open is forgotten in plain");
        // A part that the window has no more is no reason for anything.
        Fresh().Back(SeatsKept.None.After(new[] { "gone", Parts.Steps }));
    }

    private static void S5WhatTheSolverDoesLaterCounts()
    {
        PlainStyle style = K0PlainStyle(); PlanWindow window = new(1920, 1080, 1); PlanSet a = K0Styles()[0].Plans, b = K0Styles()[3].Plans; var seating = new Seating(); foreach (PartKind part in Parts.All.Where(part => part.Id != Parts.Further)) seating.Put(part.Id, part.Seat);
        Places Of(PlanSet of, Room room) => of.Lay(of.Fit(of.Of(room, false), window), window, style); void Turn(PlanSet of, Room room) { SeatsKept open = seating.Keep().Turned(); seating.Take(Of(of, room)); seating.Back(open); }
        seating.Take(Of(b, Room.Solve)); string[] far = seating.Now.Where(seat => seat.Drawer).SelectMany(seat => seat.Parts).ToArray(); seating.Take(Of(a, Room.Solve)); string help = far.First(part => seating.Of(part)!.Drawer);
        seating.Show(help); Turn(b, Room.Solve); Check(seating.Shows(help), "the fixture"); seating.CloseDrawer(); Check(!seating.IsOpen(help), "a drawer that was closed is still marked"); Turn(a, Room.Solve); Check(!seating.IsOpen(help), "what the solver closed opens with the next style");
        // A room that was left before the style changed has its parts again, and focus mode changes nothing of what waits.
        seating.Back(SeatsKept.None.After(new[] { Parts.Locks, help })); SeatsKept kept = seating.Keep(); seating.Take(Of(a, Room.Write)); seating.Back(SeatsKept.None); Check(!seating.IsOpen(help), "a room has what another one had open"); seating.Take(Of(b, Room.Solve)); seating.Back(kept.Turned()); Check(seating.IsOpen(Parts.Locks) && seating.IsOpen(help), "the room that was left forgot what it had open");
        kept = seating.Keep(); PlanSet set = b; seating.Take(set.Lay(set.Fit(set.Focus(set.Of(Room.Solve, false)), window), window, style)); seating.Take(Of(b, Room.Solve)); seating.Back(kept); Check(seating.IsOpen(Parts.Locks) && seating.IsOpen(help), "focus mode takes a mark away");
        Check(seating.Show(help) && !seating.Waiting.Contains(help), "a part that is shown waits");
    }

    // ----- never: another arrangement of plain -----

    // Where every part of plain stands in the five windows, in all rooms, as it was before the styles came. A change of it is the owner's word, and then this number.
    private const string S5PlainStands = "9038a1804342628f";
    private static void S5PlainStandsWhereItStood()
    {
        PlanSet plain = K0PlainPlans(); PlainStyle style = K0PlainStyle(); var text = new StringBuilder();
        foreach (var size in K0Windows) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var third in new[] { null, PlanSet.Third })
        {
            var choice = new PlanChoice(); Places places = choice.Lay(plain, room, jumble, S5AsItIs, K0Window(size), false, style, line => throw new Exception(line), third);
            foreach (Place place in places.All.Concat(places.Drawers)) text.Append(FormattableString.Invariant($"{room} {jumble} {size.Width} {size.Text} {third != null}: {place.Seat.Id} {place.Shape} {place.At.X} {place.At.Y} {place.At.Width} {place.At.Height} {string.Join(",", place.Parts)}\n"));
        }
        Equal(Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text.ToString())))[..16].ToLowerInvariant(), S5PlainStands, "the arrangement of plain");
    }

    // ----- what the plans of the styles say -----

    private static IEnumerable<(string Where, FloorPlan Plan, PlanFit Fit, Places Places, PlanSet Set)> S5Laid(PlanWindow window, bool jumble, params Room[] rooms)
    {
        PlainStyle style = K0PlainStyle(); foreach (var (name, set) in K0Styles()) foreach (Room room in rooms) { FloorPlan plan = set.Of(room, jumble); PlanFit fit = set.Fit(plan, window); yield return ($"{name}, {room}, {window.Width} by {window.Height}", plan, fit, set.Lay(fit, window, style), set); }
    }

    private static void S5TheViewsKeepTheirLeast()
    {
        foreach (var size in K0Windows.Where(size => size.Text == 1)) foreach (bool jumble in new[] { false, true }) foreach (var (where, _, _, places, _) in S5Laid(K0Window(size), jumble, Room.Solve))
        {
            (int wide, int high) = jumble ? (200, 183) : (210, 249); foreach (Place view in places.Views) Check(view.At.Width >= wide && view.At.Height >= high, $"{where}, Jumble {jumble}: {string.Join(", ", view.Parts)} has {view.At}");
            // The steps and Commit never give way.
            foreach (string part in new[] { Parts.Steps, Parts.Commit }) if (!jumble || part == Parts.Commit) Check(places.Of(part) != null, where + ": no seat for " + part);
        }
    }

    // S5.6 and S5.8: at once, and not as tabs, where the stills show them so.
    private static void S5WhatStandsTogether()
    {
        PlanWindow window = new(1920, 1080, 1); int script = 0;
        IReadOnlyList<string> Fronts(Places places, string part) { var seating = new Seating(); foreach (PartKind one in Parts.All.Where(one => one.Id != Parts.Further)) seating.Put(one.Id, one.Seat); seating.Take(places); SeatNow seat = seating.Of(part)!; Check(!seat.Drawer, part + " stands in a drawer"); return seat.Fronts; }
        foreach (var (where, _, _, places, _) in S5Laid(window, true, Room.Solve)) foreach (string part in new[] { Parts.Repairs, Parts.Stops, Parts.Commit }) Check(Fronts(places, Parts.Repairs).Contains(part), where + ", Jumble: " + part + " is a tab of the repairs");
        foreach (var (where, _, _, places, _) in S5Laid(window, false, Room.Solve)) if (places.Of(Parts.Source) is { } source && source.Together.Count > 0) { script++; Check(Fronts(places, Parts.Source).Contains(Parts.Console), where + ": the console is a tab of the script"); }
        Equal(script, 2, "the styles whose script stands beside the console");
        foreach (var (where, _, _, places, _) in S5Laid(window, false, Room.Write)) { Check(places.Of(Parts.Functions) is { } seat && Fronts(places, Parts.Functions).Count == 2, where + ": the functions are a tab"); }
        Equal((Parts.Of(Parts.Functions)!.Seat, Parts.Of(Parts.Functions)!.Least), (K0Seats.Aside, new PartSize(200, 140)));
        Check(K0PlainPlans().Of(Room.Write, false).Tree.Leaves().All(leaf => !leaf.Parts.Contains(Parts.Functions)), "plain has a seat for the functions, which are a block of the files there");
    }

    // S5.7.
    private static void S5TheRailIsAQuietCardWithJumble()
    {
        foreach (var (where, plan, _, places, _) in S5Laid(new(1920, 1080, 1), true, Room.Solve))
        {
            bool one = plan.Style == "graphite-bold"; Place[] over = places.All.Where(place => place.Seat.Id == K0Seats.Over).ToArray(); Equal(over.Length, one ? 1 : 2, where + ": seats over the views"); Place rail = places.Of(Parts.Rail)!, gauges = places.Of(Parts.Gauges)!;
            Equal(ReferenceEquals(rail, gauges), one, where); var seating = new Seating(); foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Rail, Parts.Gauges }) seating.Put(part, Parts.Of(part)!.Seat); seating.Take(places); if (!one) Check(seating.Shows(Parts.Rail) && seating.Shows(Parts.Gauges), where + ": the rail or the gauges are a tab");
        }
    }

    // S5.9: `curve`, `key`, `pair`.
    private static void S5ThePointsWithoutAChange()
    {
        foreach (var size in K0Windows) foreach (bool jumble in new[] { false, true }) foreach (var (where, _, _, places, _) in S5Laid(K0Window(size), jumble, Rooms.All.ToArray()))
        {
            // Seats are rectangles beside each other, whatever outline a form cuts out of them: only what is mounted on a point lies over another.
            Place[] flat = places.All.Where(place => place.Seat.Kind != SeatKind.OnPoint && place.Seat.Id != K0Seats.Band).ToArray(); for (int i = 0; i < flat.Length; i++) for (int j = i + 1; j < flat.Length; j++) Check(!flat[i].At.Overlaps(flat[j].At), $"{where}: {flat[i].Seat.Id} and {flat[j].Seat.Id} overlap");
            S5BothViews(places, where);
            // The key that ends a page (Commit, Run, Check, Export) is in it: Commit has a seat of its own ground, or lies whole within the seat that it stands on.
            if (places.Of(Parts.Commit) is { } commit) foreach (Place under in flat.Where(place => !ReferenceEquals(place, commit) && place.At.Overlaps(commit.At))) Check(under.At.Right >= commit.At.Right && under.At.Bottom >= commit.At.Bottom && under.At.X <= commit.At.X && under.At.Y <= commit.At.Y, $"{where}: Commit at {commit.At} stands over the edge of {under.Seat.Id} at {under.At}");
        }
    }

    // ----- S5.15: the puzzle in a style -----

    private static IReadOnlyList<StylePalette> S5Palettes() => StylePalette.Parse(Read("data/design/palettes.json"));
    private static void S5TheColoursOfTheStylesAreApart()
    {
        IReadOnlyList<StylePalette> all = S5Palettes(); Equal(string.Join(" ", all.Select(one => one.Id)), "graphite graphite-expanded graphite-bold paper paper-expanded paper-bold"); double least = 1, simulated = 1;
        foreach (StylePalette one in all)
        {
            Equal(one.Why(), null, one.Id); foreach (var (a, b, sight, apart) in one.Near()) Console.WriteLine(FormattableString.Invariant($"  {one.Id}: {a.Hex} and {b.Hex} are {apart:.000} apart ({sight})"));
            least = Math.Min(least, one.Stickers.Smallest("normal")); simulated = Math.Min(simulated, ColourMetric.Visions.Skip(1).Min(one.Stickers.Smallest)); Check(one.Darkest is >= .77 and <= .86, one.Id + ": the darkest face has " + one.Darkest);
            Check(one.Stickers.Colours.Select(colour => colour.Hex).Distinct().Count() == 8, one.Id + ": a colour stands twice"); Equal(StickerColouring.Table(Read("fixtures/hopf-rings.json"), one.Stickers).Length, 1800, one.Id);
        }
        Equal(FormattableString.Invariant($"{least:.000} {simulated:.000}"), ".071 .031", "the nearest pairs of the six that were passed");
        // One that is too near is refused, for each sight; and the palettes of today are what they were.
        JsonNode doc = JsonNode.Parse(Read("data/design/palettes.json"))!; doc["styles"]![0]!["colours"]![1] = "#ffaf7a"; Check(StylePalette.Parse(doc.ToJsonString())[0].Why()?.Contains("#ffaf6a and #ffaf7a", StringComparison.Ordinal) == true, "two colours that are one are taken");
        doc["styles"]![0]!["colours"]![1] = "#84c0a0"; Check(StylePalette.Parse(doc.ToJsonString())[0] is { } blind && blind.Near().Count > 0, "a near pair is not named"); Equal(StickerPalette.Parse(Read("data/design/palettes.json")).Count, 8, "the palettes of today");
        foreach (string wrong in new[] { "#FFAF6A", "red", "#fff" }) { doc["styles"]![0]!["colours"]![1] = wrong; S5Refused<FormatException>(() => StylePalette.Parse(doc.ToJsonString())); }
    }

    private static StyleLook S5Look(string id, string puzzle) => S1Styles(S1Of((id, puzzle.Length > 0 ? "\"puzzle\": " + puzzle : ""))).Look(id, S1Ways().First().Tokens);
    private static void S5AChosenPaletteWins()
    {
        var said = new List<string>(); IReadOnlyList<StylePalette> all = S5Palettes(); var colours = new PuzzleColours(all, said.Add); StickerPalette mine = StickerPalette.Parse(Read("data/design/palettes.json"))[1];
        StyleLook a = S5Look("a", """{"palette": "paper"}"""), b = S5Look("b", """{"palette": "graphite-bold"}"""), bare = S5Look("bare", "");
        // `plain`, and a style that names none, leave the core its own colours.
        Equal((colours.Follow(K0PlainStyle()), colours.Follow(bare), colours.Now), (false, false, (StickerPalette?)null), "plain sends a palette"); Check(colours.Follow(a) && colours.Now!.Id == "paper", "the style's palette is not used"); Check(!colours.Follow(S5Look("a", """{"palette": "paper"}""")), "the same palette is sent again when a theme changes");
        Check(colours.Choose(mine) && ReferenceEquals(colours.Now, mine), "the chosen palette does not win"); foreach (IPartStyle next in new IPartStyle[] { b, a, K0PlainStyle(), bare }) Check(!colours.Follow(next) && ReferenceEquals(colours.Now, mine), "a style takes the chosen palette away: " + next.Name);
        Check(!colours.Follow(b) && colours.Choose(null) && colours.Now!.Id == "graphite-bold", "without a choice the style has its own again"); Check(colours.Follow(K0PlainStyle()) && colours.Now == null, "plain keeps a style's palette"); Equal(said.Count, 0);
        // A name that is not there, or colours that are too near: those of today, and one line.
        StyleLook lost = S5Look("lost", """{"palette": "nobody"}"""); colours.Follow(lost); colours.Follow(a); colours.Follow(lost); Equal((colours.Now, said.Count), (null, 1), string.Join("\n", said)); Check(said[0].Contains("lost", StringComparison.Ordinal) && said[0].Contains("nobody", StringComparison.Ordinal), said[0]);
        StylePalette near = all[0] with { Stickers = all[0].Stickers with { Id = "near", Colours = all[0].Stickers.Colours.Select(_ => all[0].Stickers.Colours[0]).ToArray() } }; var others = new PuzzleColours(new[] { near }, said.Add); Check(!others.Follow(S5Look("c", """{"palette": "near"}""")) && others.Now == null && said.Count == 2, "colours that are one are used");
    }

    private static void S5NoFrameOfAMoveChangesTheColours()
    {
        var colours = new PuzzleColours(S5Palettes(), _ => { }); StickerPalette mine = StickerPalette.Parse(Read("data/design/palettes.json"))[0]; Check(colours.Due(false, true) && !colours.Due(true, false), "the colours of today wait, or are sent again");
        colours.Follow(S5Look("a", """{"palette": "paper"}""")); for (int frame = 0; frame < 20; frame++) Check(!colours.Due(false, true), "a frame of a move has the next style's colours"); Check(colours.Due(false, false), "they never come"); colours.Sent(); Check(!colours.Due(true, false), "they are sent at every step");
        // What the person chooses comes at once, as today.
        colours.Follow(K0PlainStyle()); colours.Choose(mine); Check(colours.Due(false, true), "a chosen palette waits for a move");
    }

    private static void S5APuzzleBlockHoldsNoColour()
    {
        StylePuzzle puzzle = S5Look("a", """{"palette": "paper-bold", "left_out": {"thin": {"strength": 0.3, "width": 0.5, "grey": 0.8}, "gone": {"strength": 0, "width": 0, "grey": 0}}, "grow": 2.6}""").Puzzle!; Equal((puzzle.Palette, puzzle.LeftOut.Count, puzzle.LeftOut["thin"], puzzle.Grow), ("paper-bold", 2, new LeftOut(.3, .5, .8), 2.6));
        Equal(S5Look("a", """{"palette": "paper"}""").Puzzle!.Grow, 1.0); Equal(S1Styles().Look(PlainStyle.Id, S1Ways().First().Tokens).Puzzle, null, "plain has a palette of its own");
        foreach (string wrong in new[] { """{"palette": "#ffaf6a"}""", """{"palette": ["#ffaf6a"]}""", """{"left_out": {}}""", """{"palette": "paper", "ink": "red"}""", """{"palette": "paper", "left_out": {"thin": {"strength": 0.3, "width": 0.5, "grey": "#808080"}}}""", """{"palette": "paper", "left_out": {"pale": {"strength": 0.3, "width": 0.5, "grey": 1}}}""", """{"palette": "paper", "left_out": {"thin": {"strength": 0.3}}}""", """{"palette": "paper", "grow": 9}""" })
        {
            var said = new List<string>(); StyleLook look = S1Styles(S1Of(("bad", "\"puzzle\": " + wrong)), said).Look("bad", S1Ways().First().Tokens); Check(look.Puzzle == null && said.Count > 0, "taken: " + wrong);
        }
    }
}
