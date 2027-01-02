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
}
