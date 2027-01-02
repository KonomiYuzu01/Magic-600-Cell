using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// What a change of a room makes and moves (S5e). A part that comes into the window again has each of its texts shaped again, so a room that was seen
// once is only shown again. K2StyleS5Tests registers the list.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS5eTests() => new Action[] { S5eARoomThatWasSeenIsOnlyShownAgain, S5eAnEmptiedSeatHasNothingBehind, S5eWhatStaysWasMadeForTheSame, S5eTheFrameAsksWhatStays, S5eAnArrangementIsKeptAfterItsPicture, S5eWhatNobodySeesFollowsLater, S5eACommitAndItsPictureAreTwo, S5eTheBarStandsWhileItSaysTheSame, S5eCodeIsMadeReadyAndNotRun }.Select(run => (run.Method.Name, run));

    private sealed class S5ePart { public string Id = "", At = ""; public bool Shows = true; }

    // The seats as the frame lays them (ChromeFrame.Planned): a seat that the room does not have rests, and every part goes where the real plans say.
    private sealed class S5eWindow
    {
        private readonly Dictionary<string, S5ePart> parts = S5dStands.ToDictionary(one => one.Id, one => new S5ePart { Id = one.Id }); private readonly Dictionary<string, SeatStand<S5ePart>> seats = new(StringComparer.Ordinal); public readonly Seating Seating = S5dSeating(); public readonly List<string> Came = new();
        private SeatStand<S5ePart> Seat(string key) => seats.TryGetValue(key, out var seat) ? seat : seats[key] = new SeatStand<S5ePart>(one => one.At == key, one => one.Id is not (Parts.Global or Parts.Local), (one, on) => one.Shows = on, one => { one.At = key; Came.Add(one.Id); }, one => one.At = "");
        // The answer: what came into a seat, and what should have: each part in front that stood elsewhere before.
        public (string[] Came, string[] Should) Lay(Places places, string where)
        {
            Seating.Take(places); Came.Clear(); var now = Seating.Now.Where(seat => seat.Place.Seat.Id != Magic600.Chrome.Seats.Band).ToArray(); string[] Fronts(SeatNow seat) => seat.Open ? seat.Fronts.ToArray() : Array.Empty<string>();
            string[] should = now.SelectMany(seat => Fronts(seat).Where(part => parts[part].At != seat.Key)).ToArray();
            foreach (string gone in seats.Keys.Where(key => now.All(seat => seat.Key != key)).ToArray()) seats[gone].Take(Array.Empty<S5ePart>());
            foreach (SeatNow seat in now) Seat(seat.Key).Take(Fronts(seat).Select(part => parts[part]).ToArray());
            string[] front = now.SelectMany(Fronts).ToArray();
            foreach (S5ePart part in parts.Values) Check(front.Contains(part.Id) ? part.At.Length > 0 && part.Shows : part.At.Length == 0 || !part.Shows, $"{where}: {part.Id} is {(part.Shows ? "shown" : "hidden")} in \"{part.At}\" and {(front.Contains(part.Id) ? "in front" : "behind")}");
            foreach (SeatNow seat in now) Sequence(Seat(seat.Key).Front.Select(part => part.Id), Fronts(seat), where + ", " + seat.Key);
            return (Came.ToArray(), should);
        }
        public int Behind => seats.Values.Sum(seat => seat.Behind.Count(part => part.At.Length > 0));
        public void Empty() { foreach (var seat in seats.Values) seat.Clear(); foreach (S5ePart part in parts.Values) Check(part.At.Length > 0 || part.Shows, part.Id + " leaves the window hidden, and would come back so"); }
    }

    private static void S5eARoomThatWasSeenIsOnlyShownAgain()
    {
        foreach (var (style, set) in S5dLooks())
        {
            var window = new S5eWindow(); int first = 0, again = 0, moved = 0;
            for (int round = 0; round < 3; round++) foreach (Room room in Rooms.All)
            {
                string where = $"{style}, {room}, the visit {round + 1}"; var (came, should) = window.Lay(S5dPlaces(set, room, false, (1920, 1080, 1)), where); Sequence(came, should, where + ": what comes into a seat is what stood elsewhere");
                if (round == 0) first += came.Length; if (round == 2) { again += came.Length; moved += should.Length; }
            }
            // Only what has another seat in another room moves still. The views and the bar stay through them all.
            Check(again < first / 2, $"{style}: {again} parts come in again, of {first} the first time");
        }
    }

    private static void S5eAnEmptiedSeatHasNothingBehind()
    {
        var (_, set) = S5dLooks().Last(); var window = new S5eWindow(); foreach (Room room in Rooms.All) window.Lay(S5dPlaces(set, room, false, (1920, 1080, 1)), room.ToString());
        Check(window.Behind > 0, "no part stays behind, so this says nothing"); window.Empty(); Equal(window.Behind, 0);
        foreach (Room room in Rooms.All) window.Lay(S5dPlaces(set, room, false, (1920, 1080, 1)), room + " after another look");
    }

    private static void S5eWhatStaysWasMadeForTheSame()
    {
        object tokens = new(), other = new(); var made = new MadeFor(); Check(!made.Stays(tokens, true, "a", null), "the first time nothing stands"); Check(made.Stays(tokens, true, "a", null) && made.Stays(tokens, true, new string('a', 1), null), "the same is made twice"); Equal(made.Times, 1);
        foreach (object?[] now in new[] { new[] { other, true, "a", null }, new[] { other, false, "a", null }, new[] { other, false, "b", null }, new[] { other, false, "b", tokens }, new object?[] { other, false, "b" } }) Check(!made.Stays(now) && made.Stays(now), "another thing does not make it anew");
        Equal(made.Times, 6); made.Goes(); Check(!made.Stays(other, false, "b"), "what goes is not made anew"); Equal(made.Times, 7);
    }

    private static void S5eTheFrameAsksWhatStays()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), seats = Read("app/Chrome/Ui/FrameSeats.cs");
        Equal(System.Text.RegularExpressions.Regex.Matches(frame, @"(?<![\w.])Theme = ").Count, 1, "a layout puts a theme without asking whether it is another one");
        Check(frame.Contains("bool redressed = Themed() | newcomer; newcomer = false; if (redressed) viewsFor.Goes();", StringComparison.Ordinal) && frame.Contains("if (redressed) { Laps.Step(\"Redressed\"); Safe.Raise(Redressed); }", StringComparison.Ordinal), "who draws in the tokens does not hear of another look");
        Check(frame.Contains("public void OnLook(Action draw) { Redressed += draw; Recoloured += draw; newcomer = true; dirty = true; }", StringComparison.Ordinal), "who comes late is not dressed");
        Check(seats.Contains("viewsFor.Stays(Tokens, Labels, OpenGround, LocalApart, globalContent, localContent)", StringComparison.Ordinal), "a view stays that was made for something else");
    }

    // To keep an arrangement is a write on the disk, so the picture of the change does not wait for it. Nothing that closes the solve comes before it.
    private static void S5eAnArrangementIsKeptAfterItsPicture()
    {
        const string row = "work.layout.set"; var host = new K2C1Host(); bool busy = false; K2C1Window window = HandWindow(host, () => busy);
        window.Arrange(.6); Equal(window.Called(row), 0, "the change waits for the disk"); for (int n = 0; n < OverlaySession.Rest; n++) { window.Overlay.Drawn(); Equal(window.Called(row), 0, "the picture after it waits for the disk"); }
        window.Overlay.Drawn(); Equal(window.Called(row), 1, "it is not kept"); window.Frame(); Equal(window.Called(row), 1, "it is kept twice");
        window.Arrange(.7); window.Overlay.KeepArrangement(); Equal(window.Called(row), 2, "the end comes before it"); window.Overlay.KeepArrangement(); window.Frame(); Equal(window.Called(row), 2, "it is kept twice");
        busy = true; window.Arrange(.65); window.Overlay.KeepArrangement(); window.Frame(); Equal(window.Called(row), 2, "it is kept in a turn"); busy = false; window.Frame(); Equal((window.Called(row), HandWindow(host.Reopened()).Model.PairRatio), (3, .65), "what waited for the turn");
        // Two presses that waited are kept in their order, and the later one stands at the next opening: the gate asks for what is kept in the middle of it.
        host = new K2C1Host(); window = HandWindow(host, () => busy);
        busy = true; foreach (double ratio in new[] { .55, .72 }) { window.Overlay.LayoutInput(UserEvent.Click("press " + ratio)); window.Arrange(ratio); }
        Equal(window.Called(row), 0, "a press is kept in a turn"); busy = false; window.Frame(); Equal((window.Called(row), HandWindow(host.Reopened()).Model.PairRatio), (2, .72), "the earlier of two presses is kept over the later one");
        // Any other row comes after it, whatever it is for and however it goes to the session, and so does the end of the window.
        SessionFeed feed = K2P1Feed(); feed.Take(new K2P1Session().Open()); var order = new List<string>(); SessionGate? gate = null;
        gate = new SessionGate(LabRegistry(), feed, new K2P1Host()) { First = () => { order.Add("kept"); gate!.Send(row, "{}", UserEvent.Click("layout")); } };
        feed.Jobs.Changed += () => order.Add("job"); gate.Send("session.undo", "{}", UserEvent.Click("undo")); gate.Send("session.undo", "{}", UserEvent.Click("undo"), null); Equal((string.Join(" ", order), gate.Calls), ("kept kept", 4L), "a row comes before the arrangement is kept");
        string results = Repo("renderer/shell/project/Shell.Results.cs"), shell = Repo("renderer/shell/project/Shell.cs"); const string keeps = "ShellAdapters.Overlay.Session.KeepArrangement";
        int begins = shell.IndexOf("private void BeginClose()", StringComparison.Ordinal), kept = shell.IndexOf(keeps + "();", begins, StringComparison.Ordinal), then = shell.IndexOf("if (ClosesThen()) return;", StringComparison.Ordinal);
        Check(results.Contains("this) { First = " + keeps + ", Refuses = ", StringComparison.Ordinal) && begins > 0 && kept > begins && then > kept, "the gate or the end does not ask for it");
    }

    // A part that is not seen costs a press nothing, and is never old once it is seen.
    private static void S5eWhatNobodySeesFollowsLater()
    {
        int model = 0, shown = 0; bool seen = true; var quiet = new Quiet(); var part = new WhenSeen(() => seen, () => shown = model, quiet);
        void Changes() { model++; part.Told(); }
        Changes(); Equal((shown, part.Times), (1, 1), "what is seen follows at once");
        seen = false; for (int n = 0; n < 5; n++) Changes(); Equal((shown, part.Times, part.Due), (1, 1, true), "a press pays for what nobody sees");
        seen = true; part.Shown(); Equal((shown, part.Times, part.Due), (6, 2, false), "an old value is shown"); part.Shown(); quiet.Picture(); Equal(part.Times, 2, "it follows twice for one change");
        // In a quiet picture, one part in each, the oldest first; a press puts it off.
        seen = false; var order = new List<string>(); var other = new WhenSeen(() => false, () => order.Add("other"), quiet); var third = new WhenSeen(() => false, () => order.Add("third"), quiet);
        other.Told(); third.Told(); other.Told(); Changes(); quiet.Act(); for (int n = 0; n < Quiet.Rest; n++) { quiet.Picture(); Equal(order.Count, 0, "it does not wait for the end of a press"); }
        quiet.Picture(); Equal(string.Join(" ", order), "other", "one in a picture"); quiet.Act(); quiet.Picture(); Equal(order.Count, 1, "a press does not stop it");
        for (int n = 0; n < Quiet.Rest + 3; n++) quiet.Picture(); Equal((string.Join(" ", order), shown, part.Due), ("other third", 7, false), "all of them, once");
        // The parts of the window that did not ask whether they are seen, and who tells the window of a press.
        string ui = "tools/looklab/app/Chrome/Ui/"; Check(Repo(ui + "InspectorPanels.cs").Contains("model.Changed += this.WhenSeen(Follow).Told;", StringComparison.Ordinal), "the Console"); Check(Repo(ui + "OrbitMapPane.cs").Contains("var later = this.WhenSeen(Refresh); rail.Source.Changed += later.Told;", StringComparison.Ordinal), "the map of the orbits");
        string frame = Repo(ui + "ChromeFrame.cs"); Check(frame.Contains("Quiet.Window.Act();", StringComparison.Ordinal) && frame.Contains("else Quiet.Window.Picture();", StringComparison.Ordinal), "nobody tells of a press or of a quiet picture");
    }

    private static void S5eACommitAndItsPictureAreTwo()
    {
        var own = new OwnPicture(); Check(own.Takes() && own.Takes(), "a picture without a commit waits");
        own.Wrote(); own.Wrote(); Check(!own.Takes(), "a commit and its picture are one"); Check(own.Takes() && own.Takes(), "the new state waits longer than one picture");
        // One commit after the other, without an end: every second picture takes what there is.
        int took = 0; for (int n = 0; n < 10; n++) { own.Wrote(); if (own.Takes()) took++; } Equal(took, 5, "the view stands while one works");
    }

    // The bar is made for what it says. Whoever lets it say something more says so in both places: a bar that stands would not know of it.
    private static void S5eTheBarStandsWhileItSaysTheSame()
    {
        string frame = Repo("tools/looklab/app/Chrome/Ui/ChromeFrame.cs"), seats = Repo("tools/looklab/app/Chrome/Ui/FrameSeats.cs"), facts = K2P4Body(frame, "private object?[] BarFacts()"), makes = K2P4Body(frame, "private Control TopBar()"), stands = K2P4Body(frame, "private void BarStands(Control bar)");
        foreach (string one in new[] { "Workspaces.Order", "shipped.InBar(id)", "WorkspaceName(id)", "RoomTip(id, ", "keeps", ".Filed(id, Workspaces)", "naming", "kept.HasSession", "kept.LoadSession", "LayoutPreviews.ChipText(prepared, ", "LayoutPreviews.ChipTip(prepared, ", "alerts", "alertTip", "Health.Text.Length > 0", "Labels", "Tokens", "BarForm" })
            Check(facts.Contains(one, StringComparison.Ordinal) && makes.Contains(one, StringComparison.Ordinal), "the bar says it, or is made for it, in one place only: " + one);
        Equal(Regex.Matches(makes, @"\bif \(").Count, 18, "the bar asks something else: is it among what it is made for (BarFacts), or said again where it stands (BarStands)?");
        Check(!facts.Contains("LayoutLine", StringComparison.Ordinal) && stands.Contains("SayLayoutLine();", StringComparison.Ordinal) && makes.Contains("SayLayoutLine();", StringComparison.Ordinal), "a change of the layout makes the bar anew");
        K2P4InOrder(stands, "what is another in each room", "noticeSlot.AddChild(Notice);", "tab.SetPressedNoSignal(tab.GetMeta(\"workspace\").AsString() == Workspace);", "menu.Visible = SeatWays.Menu(Seating);");
        K2P4InOrder(K2P4Body(frame, "private void Build()"), "the tools of the host stand with it", "changes?.See(LayoutFacts());", "if (!stays) barFor.Goes(); barStays = barFor.Stays(BarFacts())", "if (!barStays) { ChromeWidgets.Detach(BarTools); ChromeWidgets.Detach(Health); }");
        K2P4InOrder(K2P4Body(seats, "private void Planned(PlanSet set, Control? wasBar)"), "the bar in its seat", "if (barStays) BarStands(wasBar!); else TopBar();", "if (ReferenceEquals(wasBar, topBar)) wasBar = null;", "Spend(old)", "BarSeated();"); Check(K2P4Body(seats, "private void LeaveSeats()").Contains("barFor.Goes();", StringComparison.Ordinal), "the plans go and the bar is thought to stand");
    }

    // The code of a first press is compiled before it. Nothing of it runs: a type's own start stays where its first use is.
    private static bool s5eRan;
    private static class S5eWaits { static S5eWaits() => s5eRan = true; public static readonly int Number = 7; public static int Gives() => Number; }
    private abstract class S5eOpen { public abstract void None(); public T Any<T>(T one) => one; public int Own() { Func<int> inner = () => 3; return inner(); } }
    private static void S5eCodeIsMadeReadyAndNotRun()
    {
        string Names(params Type[] types) => string.Join(" ", ReadyCode.Of(types).Select(one => one.Name));
        Equal(Names(typeof(S5eOpen)), "Own .ctor", "one without a body, or one that only its call completes, is asked for"); Equal(Names(typeof(List<>), typeof(IDisposable)), "", "a type that is open");
        Equal((ReadyCode.Prepare(ReadyCode.Of(new[] { typeof(S5eWaits) })), s5eRan), (1, false), "the code ran"); Equal((S5eWaits.Gives(), s5eRan), (7, true), "it does not run by its call");
        var ends = new System.Threading.CancellationTokenSource(); ends.Cancel(); Equal(ReadyCode.Prepare(ReadyCode.Of(new[] { typeof(S5eWaits) }), ends.Token), 0, "it does not end");
        Type[] all = typeof(ReadyCode).Assembly.GetTypes(); int asked = ReadyCode.Of(all).Count(), done = ReadyCode.Prepare(ReadyCode.Of(all)); Check(asked > 1000 && done >= asked - 5, $"{asked - done} of {asked} methods could not be compiled");
    }
}
