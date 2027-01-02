using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using K0Seats = Magic600.Chrome.Seats;

// What is left of S5, and the repairs of a read by another model: every part that stands can be reached in each of the seven looks, a text that is
// being written is never behind a tab after a change of look, and no place has a width or a height below zero. K2StyleS5Tests registers the list.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS5dTests() => new Action[]
    {
        S5dEveryPartIsReachedInEveryLook, S5dTheToolsOfASmallWindowHaveAButton, S5dAWrittenTextIsNeverBehindATab, S5dWhatTheSolverAsksForIsNotCovered, S5dNoPlaceIsLessThanNothing, S5dANegativePlaceIsAFault,
        S5dWhatNobodyOpenedIsNotInFront, S5dEachToolHasItsSign, S5dTheLinesHaveWhatTheyNeed,
        S5dALookThatIsOnlySeenChangesNothing, S5dPlainAddsWhatOpenedThere, S5dAnActInAnotherLookCounts, S5dARoomAndJumbleHaveTheirOwn, S5dFocusModeIsNoStay,
        S5dADraggedBorderStandsWhereItWas, S5dNoDragMakesAFault, S5dTheSizesAreKeptInTheSettings,
        S5dASignSaysItsWords,
    }.Select(run => (run.Method.Name, run));

    private static IEnumerable<(string Style, PlanSet Plans)> S5dLooks() => K0Styles().Prepend((PlainStyle.Id, K0PlainPlans()));
    private static readonly (int Width, int Height, double Text)[] S5dWindows = K0Windows;
    // What the frame of a live solve has: the parts of the packages, what the frame is handed itself, and two panels of the program that are no parts.
    private static readonly (string Id, string Home)[] S5dStands = Parts.All.Where(part => part.Id is not (Parts.Further or Parts.Band)).Select(part => (part.Id, part.Seat))
        .Concat(FrameOwn.All.Select(own => (own.Id, own.Seat))).Append(("appearance", K0Seats.Aside)).Append(("tokens", K0Seats.Lookup)).ToArray();
    private static Seating S5dSeating() { var seating = new Seating(); foreach (var (id, home) in S5dStands) seating.Put(id, home); return seating; }
    private static Places S5dPlaces(PlanSet set, Room room, bool jumble, (int, int, double) size) { PlanWindow window = K0Window(size); return set.Lay(set.Fit(set.Of(room, jumble), window), window, K0PlainStyle()); }

    // ----- never: a part that nothing opens -----

    // By the mouse a part is on the screen, or its tab is, or its button among the tools, or the button that opens those. By the keys and the finder it has a row.
    private static void S5dEveryPartIsReachedInEveryLook()
    {
        int drawers = 0, seen = 0; var lost = new SortedSet<string>(StringComparer.Ordinal);
        foreach (var (style, set) in S5dLooks()) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in S5dWindows)
        {
            Places places = S5dPlaces(set, room, jumble, size);
            foreach (var (part, _) in S5dStands)
            {
                Seating seating = S5dSeating(); seating.Take(places); string where = $"{style}, {room}{(jumble ? " with Jumble" : "")}, {size.Width} by {size.Height}"; seen++;
                bool tools = seating.Shows(Parts.Tools) || seating.Shows(Parts.Bar) && SeatWays.Menu(seating), sight = seating.Shows(part) || seating.Of(part)!.Open;
                if (seating.Of(part)!.Drawer) drawers++;
                if (!sight && !(part == Parts.Tools ? tools : tools && SeatWays.Listed(part))) { lost.Add($"{part}: no button, {where}"); continue; }
                if (part == Parts.Tools && seating.Shows(part)) continue;
                seating.Pick(part); SeatNow seat = seating.Of(part)!; if (!seating.Shows(part) || seat.Place.At.Width < 60 && part is not Parts.Tools || seat.Place.At.Height < 20) lost.Add($"{part}: {seat.Place.At} when it is chosen, {where}");
                // The row of the finder, which the solver may bind to a key, names this part and no other.
                if (!SeatWays.Listed(part)) continue;
                if (SeatWays.Asked(SeatWays.Row, SeatWays.Argument + part) != part) lost.Add(part + ": its row asks for something else");
            }
        }
        Check(lost.Count == 0, $"{lost.Count} ways of {seen} are missing: " + string.Join("; ", lost.GroupBy(one => one[..one.IndexOf(':')]).Select(group => group.Count() + " of " + group.First())));
        Check(drawers > 1000, $"the walk saw {drawers} drawers");
        foreach (string chrome in new[] { Parts.Global, Parts.Local, Parts.Bar, Parts.Tools, Parts.Keys, Parts.Band }) Check(!SeatWays.Listed(chrome), chrome + " has a button among the tools");
        // What the finder gives for the words of a part's name.
        var names = S5dStands.Where(one => SeatWays.Listed(one.Id)).Select(one => (one.Id, Title: Parts.Of(one.Id)?.Name ?? FrameOwn.All.FirstOrDefault(own => own.Id == one.Id).Title ?? one.Id)).ToArray();
        foreach (var (id, title) in names) Check(FinderSources.Search(title, _ => 100, parts: names).Entries.Any(entry => entry.Kind == "Part" && SeatWays.Asked(entry.Command, entry.Argument) == id), "the finder does not find " + title);
        Equal(SeatWays.Asked("workspace.set", "layout:solve"), null, "a layout is taken for a part"); Check(PaletteModel.KindOrder.Contains("Part"), "the finder leaves the parts out");
    }

    // Where the tools have no room the bar has one button for them: it opens them, a choice closes them, and it closes them itself.
    private static void S5dTheToolsOfASmallWindowHaveAButton()
    {
        int menus = 0;
        foreach (var (style, set) in S5dLooks()) foreach (Room room in Rooms.All) foreach (var size in S5dWindows)
        {
            Seating seating = S5dSeating(); seating.Take(S5dPlaces(set, room, false, size)); string where = $"{style}, {room}, {size}"; bool menu = !seating.Shows(Parts.Tools); Equal(SeatWays.Menu(seating), menu, where); if (!menu) continue;
            menus++; seating.Pick(Parts.Tools); Check(seating.Shows(Parts.Tools) && SeatWays.Menu(seating), where + ": the tools do not open"); PaneRect at = seating.Of(Parts.Tools)!.Place.At; Check(at.Width >= 200 && at.Height >= 200, $"{where}: the tools have {at}");
            string shown = S5dStands.Select(one => one.Id).First(part => SeatWays.Listed(part) && seating.Of(part) is { Drawer: false }); seating.Pick(shown); Check(seating.Shows(shown) && seating.Drawer == null, where + ": the tools lie over what was chosen");
            seating.Pick(Parts.Tools); string far = S5dStands.Select(one => one.Id).First(part => SeatWays.Listed(part) && seating.Of(part) is { Drawer: true }); seating.Pick(far); Check(seating.Shows(far) && !seating.Shows(Parts.Tools), where + ": " + far + " does not take the place of the tools");
            seating.Pick(Parts.Tools); seating.Pick(Parts.Tools); Equal(seating.Drawer, null, where + ": a second press leaves the tools open");
        }
        Check(menus > 20, $"only {menus} windows have no room for the tools");
    }

    // ----- never: a text that is being written, and is behind a tab -----

    private static void S5dAWrittenTextIsNeverBehindATab()
    {
        string[] texts = { Parts.Console, Parts.Notebook, Parts.Shelf }; int hidden = 0, drawn = 0; var looks = S5dLooks().ToArray(); var behind = new List<string>();
        foreach (var (from, a) in looks) foreach (var (to, b) in looks.Where(one => one.Style != from)) foreach (var (room, jumble) in S5Rooms) foreach (var size in S5dWindows.Where(size => size.Text == 1)) foreach (string text in texts)
        {
            Seating seating = S5dSeating(); seating.Take(S5dPlaces(a, room, jumble, size)); if (!seating.Shows(text)) seating.Show(text);
            // Another part was asked for after it, and the text is still in sight: a press into it is no choice of a tab.
            foreach (string other in S5dStands.Select(one => one.Id)) { if (other == text || seating.Of(other)!.Parts.Contains(text) || seating.Of(other)!.Drawer) continue; seating.Show(other); }
            if (!seating.Shows(text)) continue;
            SeatsKept open = seating.Keep().Turned(); seating.Take(S5dPlaces(b, room, jumble, size)); seating.Back(open); if (!seating.Shows(text)) { if (seating.Of(text)!.Drawer) drawn++; else hidden++; }
            seating.Written(text, true); if (!seating.Shows(text)) behind.Add($"{from} to {to}, {room}, {size}: {text} is behind {seating.Of(text)!.Front}");
        }
        Check(behind.Count == 0, behind.Count + " texts, such as " + behind.FirstOrDefault()); Check(hidden > 20 && drawn > 20, $"the walk saw {hidden} tabs and {drawn} drawers");
        // The same where the window alone is another one: the script and its console stand together in a large window, and are tabs in a small one.
        PlanSet paper = K0Styles().Single(one => one.Style == "paper").Plans; Seating both = S5dSeating(); both.Take(S5dPlaces(paper, Room.Solve, false, (1920, 1080, 1))); Check(both.Shows(Parts.Console) && both.Shows(Parts.Source), "the fixture: they stand together");
        both.Take(S5dPlaces(paper, Room.Solve, false, (1280, 720, 1))); both.Written(Parts.Console, true); Check(both.Shows(Parts.Console), "a smaller window puts the script over the text that is written");
        both.Written(null, true); both.Written("gone", true); Check(both.Shows(Parts.Console), "nobody writes, and something moves");
    }

    // A row of the solver's that opens a part in the seat of the text is their later word: only a drawer that is shut opens for the text again.
    private static void S5dWhatTheSolverAsksForIsNotCovered()
    {
        Seating seating = S5dSeating(); seating.Take(S5dPlaces(K0PlainPlans(), Room.Solve, false, (1920, 1080, 1))); seating.Show(Parts.Console); string beside = seating.Of(Parts.Console)!.Parts.First(part => part != Parts.Console);
        seating.Show(beside); seating.Written(Parts.Console, false); Check(seating.Shows(beside), "what was asked for is behind the text"); seating.Show(Parts.Help); seating.CloseDrawer(); seating.Written(Parts.Help, false); Check(seating.Shows(Parts.Help), "the drawer of a text stays shut");
    }

    // ----- what the program shows when a solve opens -----

    // The lines that the frame is handed stand in `plain` always. Nobody opened them, so they go before no part that a plan names, whenever that one comes.
    private static void S5dWhatNobodyOpenedIsNotInFront()
    {
        foreach (var (style, set) in K0Styles()) foreach (var (room, jumble) in S5Rooms) foreach (var size in S5dWindows.Where(size => size.Text == 1))
        {
            // The program starts with the style on and without a solve; the orbits come when one opens.
            string where = $"{style}, {room}, {size}"; var seating = new Seating(); foreach (var (id, home) in S5dStands.Where(one => one.Id != Parts.Rail)) seating.Put(id, home);
            Places places = S5dPlaces(set, room, jumble, size); seating.Take(places); seating.Back(SeatsKept.None.After(FrameOwn.All.Select(own => own.Id).Append(Parts.Locks))); Check(seating.IsOpen(Parts.Locks), where + ": the panel that was open is closed");
            seating.Put(Parts.Rail, K0Seats.Over); SeatNow over = seating.Of(Parts.Rail)!; if (!over.Drawer) Check(over.Front == over.Place.Parts.DefaultIfEmpty(over.Front!).First(), $"{where}: {over.Front} is in front of {string.Join(", ", over.Place.Parts)}");
            foreach (var (own, _, _) in FrameOwn.All) Check(!seating.Waiting.Contains(own), where + ": " + own + " says that it is open, and nobody opened it");
            // One that was asked for stays.
            if (over.Drawer) continue; seating.Show(FrameOwn.Documents); SeatsKept kept = seating.Keep().Turned(); seating.Take(places); seating.Back(kept); Check(seating.IsOpen(FrameOwn.Documents), where + ": what was asked for went");
        }
    }

    private static void S5dEachToolHasItsSign()
    {
        IconSet icons = IconSet.Parse(Read("data/design/icons.json")); var used = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string part in Parts.All.Select(one => one.Id).Concat(FrameOwn.All.Select(own => own.Id)).Where(SeatWays.Listed))
        {
            string sign = SeatWays.Sign(part); Check(icons.Icons.ContainsKey(sign), $"{part} has the sign {sign}, which nobody draws"); Check(used.TryAdd(sign, part), $"{part} and {used.GetValueOrDefault(sign)} have one sign");
        }
        foreach (string stored in new[] { "editor", "reference", "research", "record", "gallery", "document.3", "anything" }) Check(icons.Icons.ContainsKey(SeatWays.Sign(stored)), stored + " has no sign");
        // The bar that is a line has no room for more than one: a line of the frame stands at the top of a seat that is higher.
        Check(FrameOwn.All.Count(own => FrameOwn.Line(own.Id)) == 2 && !FrameOwn.Line(FrameOwn.Seam), "the lines of the frame");
    }

    // The bar's keys and the line of keys are as high as their text makes them. The plan's share of the window is less where the text is large: then the
    // line has what it needs, and the other seats give it.
    private static void S5dTheLinesHaveWhatTheyNeed()
    {
        int more = 0;
        foreach (var (style, set) in S5dLooks()) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var size in new[] { (1920, 1080, 1.5), (1920, 1080, 1.0), (1280, 720, 1.0), (1280, 720, 1.5) })
        {
            PlanWindow plain = K0Window(size), window = plain with { BarHigh = (int)(52 * plain.Text), KeysHigh = (int)(32 * plain.Text) }; FloorPlan plan = set.Of(room, jumble); string where = $"{style}, {room}, Jumble {jumble}, {size}";
            PlanFit fit = set.Fit(plan, window); Places places = set.Lay(fit, window, K0PlainStyle()); Equal(places.Faults().Count, 0, where);
            Check(places.Of(Parts.Bar) is not { } bar || bar.At.Height >= window.BarHigh, $"{where}: the bar has {places.Of(Parts.Bar)?.At}"); Check(places.Of(Parts.Keys) is not { } keys || keys.At.Height >= window.KeysHigh, $"{where}: the keys have {places.Of(Parts.Keys)?.At}");
            if (set.Lay(set.Fit(plan, plain), plain, K0PlainStyle()).Of(Parts.Bar)!.At.Height < window.BarHigh) more++;
            if (room == Room.Solve && plain.Text == 1) foreach (Place view in places.Views) Check(view.At.Width >= (jumble ? 200 : 210) && view.At.Height >= (jumble ? 183 : 249), $"{where}: {view.Parts[0]} has {view.At}");
        }
        Check(more > 20, $"only {more} bars were too low");
    }

    // ----- never: a place that is less than nothing -----

    private static void S5dNoPlaceIsLessThanNothing()
    {
        var random = new Random(55); PlainStyle style = K0PlainStyle(); var wrong = new List<string>(); int seen = 0;
        var windows = new[] { (1, 1, 1.0), (1, 600, 1), (960, 1, 1), (3, 3, 1.5), (40, 30, 2), (200, 150, 1), (320, 200, 1.5) }.Concat(Enumerable.Range(0, 60).Select(_ => (random.Next(1, 700), random.Next(1, 500), new[] { 1, 1.5, 2 }[random.Next(3)]))).ToArray();
        foreach (var (name, set) in S5dLooks()) foreach (Room room in Rooms.All) foreach (bool jumble in new[] { false, true }) foreach (var third in new[] { null, PlanSet.Third }) foreach (string way in new[] { "", "focus", "large" })
        {
            FloorPlan plan = set.Of(room, jumble); plan = way == "focus" ? set.Focus(plan) : way == "large" ? set.Large(plan) : plan; PlanFit wide = set.Fit(plan, new(1920, 1080, 1), third);
            // The arrangement of the window that was large is kept while its edge is dragged, however small the window gets.
            foreach (var (width, height, text) in windows) foreach (PlanFit fit in new[] { set.Fit(plan, new(width, height, text), third), wide })
            {
                Places places = set.Lay(fit, new(width, height, text), style); seen++; string where = $"{name}, {room}, Jumble {jumble}, {way}, {width} by {height} at {text}";
                foreach (Place place in places.All) if (place.At.Width < 0 || place.At.Height < 0) wrong.Add($"{where}: {place.Seat.Id} ({string.Join(", ", place.Parts)}) has {place.At}");
                if (places.Faults().FirstOrDefault(fault => fault.Contains("outside", StringComparison.Ordinal)) is { } outside) wrong.Add($"{where}: {outside}");
            }
        }
        Check(wrong.Count == 0, $"{wrong.Count} of {seen}, such as {wrong.FirstOrDefault()}");
    }

    private static void S5dANegativePlaceIsAFault()
    {
        PlanSet set = K0PlainPlans(); Places good = S5dPlaces(set, Room.Solve, false, (1280, 720, 1)); Equal(good.Faults().Count, 0);
        foreach (PaneRect at in new[] { new PaneRect(100, 100, -2, 40), new PaneRect(100, 100, 40, -1) }) foreach (string seat in new[] { K0Seats.Views, K0Seats.Aside })
        {
            var bad = new Places(good.Window, good.All.Select(place => place.Seat.Id == seat ? place with { At = at } : place).ToArray(), good.Drawers, K0PlainStyle());
            Check(bad.Faults().Any(fault => fault.Contains("less than nothing", StringComparison.Ordinal) && fault.Contains(seat, StringComparison.Ordinal)), $"{seat} at {at} passes");
        }
    }

    // ----- what the person opened, chose and dragged, for each style, room and Jumble state -----

    // The window as the frame drives it, without the engine: another style, room, Jumble state or size, and what the person does in it.
    private sealed class S5dWindow
    {
        public readonly SideSizes Sizes; public readonly SeatStore Store; public readonly Seating Seats = S5dSeating(); public readonly PlanChoice Choice = new(); public Places Places = null!;
        public (string Style, PlanSet Plans) Look; public Room Room = Room.Solve; public bool Jumble, Focus; public (int, int, double) Size = (1920, 1080, 1);
        public S5dWindow((string, PlanSet) look, SideSizes? sizes = null) { Look = look; Sizes = sizes ?? new(); Store = new(Sizes); }
        public S5dWindow Lay()
        {
            SeatsTurn? turn = Store.Turn(Seats, new(Look.Style, Room.ToString(), Jumble), Focus);
            Places = Choice.Lay(Look.Plans, Room, Jumble, (of, plan) => Focus ? of.Focus(plan) : plan, K0Window(Size), false, K0PlainStyle(), line => throw new Exception(line), null, null, Store.Share); Seats.Take(Places); turn?.Give(Seats); return this;
        }
        public S5dWindow To((string, PlanSet) look) { Look = look; return Lay(); }
        public S5dWindow To(Room room, bool jumble = false) { (Room, Jumble) = (room, jumble); return Lay(); }
        // All that the person sees of it: what is in front where, the drawer, and the signs that say "open".
        public string State => string.Join("; ", Seats.Now.Where(seat => seat.Open).OrderBy(seat => seat.Key, StringComparer.Ordinal).Select(seat => seat.Key + "=" + string.Join("+", seat.Fronts))) + " | " + Seats.Drawer + " | " + string.Join(",", Seats.Waiting.OrderBy(part => part, StringComparer.Ordinal));
        public string[] Open => S5dStands.Select(one => one.Id).Where(part => Seats.IsOpen(part) && !FrameOwn.Is(part)).ToArray();
        public void Drag(PlanEdge edge, int size) { Store.Pull(Choice.Drag(K0Window(Size), K0PlainStyle(), null, Store.Share, edge, size)); Lay(); Store.Drop(); Lay(); }
        public string Borders => string.Join(" ", Places.All.Select(place => place.Seat.Id + place.At));
    }

    private static void S5dALookThatIsOnlySeenChangesNothing()
    {
        var random = new Random(7); var looks = S5dLooks().ToArray(); int seen = 0; var wrong = new List<string>();
        foreach (var a in looks) foreach (var b in looks.Where(one => one.Style != a.Style)) foreach (var (room, jumble) in S5Rooms) foreach (var size in S5dWindows.Where(size => size.Text == 1))
        {
            var window = new S5dWindow(a) { Size = size }.To(room, jumble); int acts = random.Next(4); for (int i = 0; i < acts; i++) window.Seats.Show(S5dStands[random.Next(S5dStands.Length)].Id); if (random.Next(4) == 0) window.Seats.CloseDrawer();
            string was = window.State, where = $"{a.Style}, {b.Style} and back, {room}, Jumble {jumble}, {size}, {acts} acts"; string[] open = window.Open; seen++;
            window.To(b); foreach (string part in open) if (!window.Seats.IsOpen(part)) wrong.Add($"{where}: {part} was open and is closed in {b.Style}");
            if (random.Next(2) == 0) window.To(looks[random.Next(looks.Length)]); window.To(a); if (window.State != was) wrong.Add($"{where}: {was} is {window.State}");
        }
        // The two cases of the read: a tab that only the other style shows, and a drawer that the other style has a seat for.
        var bold = looks.Single(one => one.Style == "graphite-bold"); var paper = looks.Single(one => one.Style == "paper"); var one2 = new S5dWindow(bold).To(Room.Solve, true); one2.To(paper).To(bold); if (one2.Seats.Waiting.Contains(Parts.Gauges)) wrong.Add("the gauges say that they are open, and nobody opened them");
        Check(wrong.Count == 0, $"{wrong.Count} of {seen}, such as {wrong.FirstOrDefault()}");
    }

    private static void S5dPlainAddsWhatOpenedThere()
    {
        foreach (var look in K0Styles())
        {
            // The window starts in plain with the locks open, and the person takes the pieces in the style.
            var window = new S5dWindow(look); SeatsAt at = new(look.Style, nameof(Room.Solve), false); window.Store.PlainShows(at.Room, new[] { Parts.Locks, Parts.Commit }); window.Store.FromPlain(at, new[] { Parts.Locks, Parts.Commit, FrameOwn.Documents }); window.Lay();
            Check(window.Seats.IsOpen(Parts.Locks) && !window.Seats.Waiting.Contains(FrameOwn.Documents), look.Style + ": what was open in plain"); window.Seats.Show(Parts.Piece); string was = window.State;
            void Plain(params string[] came) { string[] stood = { Parts.Locks, Parts.Commit }; window.Store.Leaves(window.Seats); window.Store.PlainShows(at.Room, stood); window.Store.FromPlain(at, came.Concat(stood).ToArray()); window.Lay(); }
            Plain(); Equal(window.State, was, look.Style + ": plain was only looked at");
            Plain(Parts.Console); Check(window.Seats.IsOpen(Parts.Console), look.Style + ": what opened in plain is closed"); Check(window.Seats.IsOpen(Parts.Piece), look.Style + ": what the person chose went in plain");
            if (window.Seats.Of(Parts.Console) is { Drawer: false }) Check(window.Seats.Shows(Parts.Console), look.Style + ": what opened in plain is behind a tab"); else Check(window.Seats.Drawer == null, look.Style + ": a drawer opens by itself");
        }
    }

    // What is done in one style is the later word in the others too: what was opened is open there, what was closed is closed, and nothing else moves.
    private static void S5dAnActInAnotherLookCounts()
    {
        var looks = S5dLooks().ToArray(); int fronts = 0, waits = 0, closed = 0; string[] parts = S5dStands.Select(one => one.Id).Where(part => SeatWays.Listed(part)).ToArray();
        foreach (var a in looks) foreach (var b in new[] { 1, 3, 5 }.Select(by => looks[(Array.IndexOf(looks, a) + by) % looks.Length])) foreach (string part in parts)
        {
            var window = new S5dWindow(a).Lay(); window.Seats.Show(Parts.Locks); string where = $"{part}, opened in {b.Style}, in {a.Style}"; window.To(b).To(a); var before = window.Seats.Now.ToDictionary(seat => seat.Key, seat => seat.Front); window.To(b); bool did = window.Seats.Show(part); bool pulled = window.Seats.Of(part)!.Drawer; window.To(a);
            if (!did) continue; SeatNow seat = window.Seats.Of(part)!; Check(window.Seats.IsOpen(part), where + " is closed");
            if (!seat.Drawer || pulled) { Check(window.Seats.Shows(part), where + " is not in front"); fronts++; } else { Check(window.Seats.Drawer == null, where + " opens a drawer"); waits++; }
            foreach (SeatNow other in window.Seats.Now.Where(other => other.Key != seat.Key)) Equal(other.Front, before[other.Key], where + ": " + other.Key + " moved");
            if (!seat.Drawer || !seat.Open) continue;
            window.To(b); if (!window.Seats.Shows(part) || !window.Seats.Of(part)!.Drawer) continue; window.Seats.CloseDrawer(); window.To(a); Check(!window.Seats.IsOpen(part), where + " is open again, and was closed"); closed++;
        }
        Check(fronts > 100 && waits > 10 && closed > 10, $"the walk saw too little: {fronts} {waits} {closed}");
    }

    private static void S5dARoomAndJumbleHaveTheirOwn()
    {
        foreach (var look in S5dLooks())
        {
            var window = new S5dWindow(look).Lay(); window.Seats.Show(Parts.Locks); string solve = window.State;
            // The first time the seats go on as they are; after that each has its own.
            window.To(Room.Solve, true); if (window.Seats.Of(Parts.Locks) is { Drawer: false } seat && seat.Parts.Count > 1) Check(seat.Shows(Parts.Locks), look.Style + ": Jumble puts another tab in front"); window.Seats.Show(Parts.CapMap); string jumble = window.State;
            window.To(Room.Solve); Equal(window.State, solve, look.Style + ": Jumble was on, and changed what stands without it"); window.Seats.Show(Parts.Piece); solve = window.State; window.To(Room.Solve, true); Equal(window.State, jumble, look.Style + ": Jumble has its own");
            window.To(Room.Write).Seats.Show(Parts.Help); string write = window.State; window.To(Room.Solve); Equal(window.State, solve, look.Style + ": another room"); window.To(Room.Write); Equal(window.State, write, look.Style + ": the room that was left");
            Check(new S5dWindow(look).Lay().Store.Turn(new Seating(), new(look.Style, "Write", false), false) is { First: true }, look.Style + ": a room that is seen for the first time"); Check(window.Store.Turn(window.Seats, new(look.Style, "Solve", false), false) is { First: false }, look.Style + ": a room that is known");
        }
    }

    private static void S5dFocusModeIsNoStay()
    {
        var looks = S5dLooks().ToArray();
        foreach (var a in looks) foreach (var b in looks.Where(one => one.Style != a.Style))
        {
            var window = new S5dWindow(a).Lay(); window.Seats.Show(Parts.Locks); window.Seats.Show(Parts.Help); string was = window.State, where = $"{a.Style}, {b.Style}";
            void Focus(bool on) { window.Focus = on; window.Lay(); }
            Focus(true); window.Seats.Show(Parts.Console); Focus(false); Equal(window.State, was, where + ": focus mode");
            string there = window.To(b).State; window.To(a); Focus(true); window.To(b); Check(window.Seats.Drawer == null, where + ": a drawer lies over the views in focus mode"); Focus(false); Equal(window.State, there, where + ": the style changed in focus mode"); window.To(a); Equal(window.State, was, where + ": back from it");
        }
    }

    private static void S5dADraggedBorderStandsWhereItWas()
    {
        var looks = S5dLooks().ToArray(); int dragged = 0;
        foreach (var a in looks) foreach (var (room, jumble) in S5Rooms)
        {
            var b = looks[(Array.IndexOf(looks, a) + 3) % looks.Length]; string where = $"{a.Style}, {room}, Jumble {jumble}"; var window = new S5dWindow(a).To(room, jumble); string plans = window.Borders, others = new S5dWindow(b).To(room, jumble).Borders, next = new S5dWindow(a).To(room == Room.Write ? Room.Solve : Room.Write).Borders;
            Check(window.Places.Edges.Any(edge => edge.Row), where + ": no width can be dragged");
            foreach (var (box, first) in window.Places.Edges.Select(edge => (edge.Box, edge.First)))
            {
                // A border between two that are at their least by now is none.
                if (window.Places.Edges.FirstOrDefault(one => (one.Box, one.First) == (box, first)) is not { } edge) continue;
                int to = edge.Most - edge.Size > edge.Size - edge.Least ? Math.Min(edge.Most, edge.Size + 40) : Math.Max(edge.Least, edge.Size - 40); string before = window.Borders; window.Drag(edge, to); PlanEdge now = window.Places.Edges.Single(one => (one.Box, one.First) == (edge.Box, edge.First));
                if (now.Size != edge.Size) { dragged++; Check(window.Borders != before, where + ": nothing moved"); Check(Math.Abs(now.Size - edge.Size) <= Math.Abs(to - edge.Size), $"{where}: {edge.Size} went to {now.Size}, and {to} was asked for"); }
            }
            string own = window.Borders; Check(own != plans, where + ": no border moved"); window.To(b); Equal(window.Borders, others, $"{where}: {b.Style} has the borders of {a.Style}"); window.To(looks[(Array.IndexOf(looks, a) + 1) % looks.Length]); window.To(a); Equal(window.Borders, own, where + ": a border is not where it was");
            window.To(room == Room.Write ? Room.Solve : Room.Write); Equal(window.Borders, next, where + ": another room has its borders"); window.To(room, jumble); Equal(window.Borders, own, where + ": back in the room");
            if (room == Room.Solve) { window.To(room, !jumble); Equal(window.Borders, new S5dWindow(a).To(room, !jumble).Borders, where + ": the other Jumble state has its borders"); window.To(room, jumble); }
            // The window gets small and large again; then the room is reset.
            window.Size = (1280, 720, 1); window.Lay(); window.Size = (960, 600, 1); window.Lay(); window.Size = (1920, 1080, 1); window.Lay(); Equal(window.Borders, own, where + ": the window was small");
            Check(window.Sizes.Has(room.ToString()), where + ": nothing to reset"); window.Sizes.Forget(room.ToString()); window.Lay(); Equal(window.Borders, plans, where + ": a room that is reset");
        }
        Check(dragged > 100, $"only {dragged} borders moved");
    }

    private static void S5dNoDragMakesAFault()
    {
        int seen = 0, held = 0; var wrong = new List<string>();
        foreach (var look in S5dLooks()) foreach (var (room, jumble) in S5Rooms) foreach (var size in S5dWindows)
        {
            var window = new S5dWindow(look) { Size = size }.To(room, jumble); Places own = window.Places; string where = $"{look.Style}, {room}, Jumble {jumble}, {size}";
            void Good(string what)
            {
                foreach (string fault in window.Places.Faults()) wrong.Add($"{where}, {what}: {fault}");
                if (room == Room.Solve && size.Text == 1) foreach (Place view in window.Places.Views) if (view.At.Width < (jumble ? 200 : 210) || view.At.Height < (jumble ? 183 : 249)) wrong.Add($"{where}, {what}: {view.Parts[0]} has {view.At}");
                // No border goes through another one, and no seat is gone.
                Equal(window.Places.All.Count, own.All.Count, where + ", " + what); foreach (PlanEdge edge in window.Places.Edges) foreach (var (node, length) in edge.Of) if (length < 1) wrong.Add($"{where}, {what}: {node} has {length}");
            }
            foreach (var (box, first) in own.Edges.Select(edge => (edge.Box, edge.First))) foreach (int to in new[] { -5000, 5000 })
            {
                if (window.Places.Edges.FirstOrDefault(one => (one.Box, one.First) == (box, first)) is not { } edge) continue;
                window.Drag(edge, to); seen++; PlanEdge now = window.Places.Edges.Single(one => (one.Box, one.First) == (box, first)); Good($"{box} {first} to {to}"); if (now.Size != Math.Clamp(to, edge.Least, edge.Most)) held++;
            }
            // What was dragged in one window stands in every other one.
            foreach (var other in S5dWindows) { window.Size = other; window.Lay(); foreach (string fault in window.Places.Faults()) wrong.Add($"{where}, then {other}: {fault}"); if (room == Room.Solve && other.Text == 1) foreach (Place view in window.Places.Views) if (view.At.Width < (jumble ? 200 : 210) || view.At.Height < (jumble ? 183 : 249)) wrong.Add($"{where}, then {other}: {view.Parts[0]} has {view.At}"); }
        }
        Check(wrong.Count == 0, $"{wrong.Count} of {seen}, such as {wrong.FirstOrDefault()}"); Check(seen > 500, $"only {seen} drags"); Check(held > 0, "no view held a border back");
    }

    private static void S5dTheSizesAreKeptInTheSettings()
    {
        var look = K0Styles()[0]; var window = new S5dWindow(look).Lay(); int told = 0; window.Sizes.Changed += () => told++; PlanEdge edge = window.Places.Edges.First(one => one.Row); window.Drag(edge, edge.Size + 30); Equal(told, 1, "the settings hear of a drag once, when it ends"); string own = window.Borders;
        var (path, json) = window.Sizes.Kept().First(); Check(SideSizes.Paths.Any(part => path.StartsWith(part, StringComparison.Ordinal)) && path.Count(c => c == '/') == 1, path);
        var next = new SideSizes(); foreach (var one in window.Sizes.Kept()) next.Lay(one.Path, int.Parse(one.Json)); Equal(new S5dWindow(look, next).Lay().Borders, own, "the next start");
        // By way of the file. A value of another kind there puts the file aside, as with the other sizes, and no start stops for it.
        using var folder = new TestFolder(); Appearance to = SettingsLook(); var settings = new Magic600.Shell.OwnSettings(folder.Path) { Sides = window.Sizes }; settings.Lay(to); window.Drag(window.Places.Edges.First(one => one.Row), 0); string less = window.Borders; Equal(settings.Keep(to), null);
        var again = new SideSizes(); new Magic600.Shell.OwnSettings(folder.Path) { Sides = again }.Lay(SettingsLook()); Equal(new S5dWindow(look, again).Lay().Borders, less, "the next start reads the file");
        // A file of somebody's own may say anything.
        var odd = new SideSizes(); foreach (var (one, i) in window.Sizes.Kept().Select((one, i) => (one, i))) odd.Lay(one.Path, i == 0 ? SideSizes.Widest : 1); var strange = new S5dWindow(look, odd).Lay(); Equal(strange.Places.Faults().Count, 0); foreach (Place view in strange.Places.Views) Check(view.At.Width >= 210 && view.At.Height >= 249, "a view has " + view.At);
    }

    // ----- the smaller findings of the read -----

    // A number beside a sign is heard with it, and with its words where it has no drawing.
    private static void S5dASignSaysItsWords()
    {
        Equal(SignSays.Beside(true, "Error", "3"), "Error 3"); Equal(SignSays.Beside(false, "Error", "3"), "", "its words say it");
    }
}
