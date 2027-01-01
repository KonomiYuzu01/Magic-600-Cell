using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2: a click in the puzzle, or on a row of a drawing, is the input of the script that waits for one; one key runs the last script
// again; one press goes to the next unfinished piece of an orbit. What must never happen in the window, each with its test: a
// click from before the wait fills it; one click counts twice, or a mark that was not under it does; the window says a wait that
// has ended; a run is void by the window's own word; a click or a key sends another row than the script's; the next piece is a
// choice of the program. The host's half is renderer/bridge/editor/tests/asks.rs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ClickTests() => new (string, Action)[]
    {
        (nameof(K2ClickOnlyAClickAfterTheWaitCounts), K2ClickOnlyAClickAfterTheWaitCounts),
        (nameof(K2ClickARowIsGivenOnce), K2ClickARowIsGivenOnce),
        (nameof(K2ClickAWaitThatEndedIsNotSaid), K2ClickAWaitThatEndedIsNotSaid),
        (nameof(K2ClickTheWindowSendsTheScriptsRowAlone), K2ClickTheWindowSendsTheScriptsRowAlone),
        (nameof(K2ClickNextGoesThroughTheNumbers), K2ClickNextGoesThroughTheNumbers),
        (nameof(K2ClickNextIsOfOneState), K2ClickNextIsOfOneState),
        (nameof(K2ClickNextNamesNoTarget), K2ClickNextNamesNoTarget),
    };

    private const string K2ClickViews = "renderer/shell/project/ShellAdapters.Views.cs";

    private static string K2ClickAsks(int number, string name = "piece", string kind = "piece", string given = "") =>
        $$"""{"number":{{number}},"row":"tool.look.at","name":"{{name}}","kind":"{{kind}}","given":[{{given}}]}""";

    // A panel with two marks, the first of row 4 and the second of row 9, and a script that waits.
    private static OwnView K2ClickWaits(int number = 11)
    {
        string answer = K2V1Answer(new[] { K2V1Mark(4, .25, .5), K2V1Mark(9, .75, .5) });
        OwnView view = K2V1View(answer); view.Clicked(3, (70, 5)); view.Read(K2V1State(1, asks: K2ClickAsks(number)), _ => answer);
        return view;
    }

    // Never: the click that chose a piece before the script asked, or one for an earlier wait, is its input.
    private static void K2ClickOnlyAClickAfterTheWaitCounts()
    {
        OwnView view = K2ClickWaits(); view.Clicked(3, (70, 5)); Equal(view.Gift, null, "the selection from before is no click");
        view.Clicked(4, (70, 5)); Equal(view.Gift, new OwnGift(0, 70, 5), "the same piece may be clicked for it"); view.Clicked(4, (70, 5)); Equal(view.Gift, new OwnGift(0, 70, 5), "it stands until the host has it");
        view.Clicked(5, (71, 6)); Equal(view.Gift, new OwnGift(0, 71, 6), "the last click is meant"); view.Clicked(6, null); Equal(view.Gift, null, "a click on nothing takes it back");
        view.Clicked(7, (72, 6)); view.Took(); view.Clicked(7, (72, 6)); Equal(view.Gift, null, "one click is given twice");
        // The click came in the very step in which the next wait was read: nobody was asked for it yet.
        view.Clicked(8, (73, 6)); view.Read(K2V1State(1, asks: K2ClickAsks(12)), _ => ""); view.Clicked(9, (74, 6)); Equal(view.Gift, null, "a gift goes over to another wait");
        // Without a wait a click is a click.
        view.Read(K2V1State(1), _ => ""); view.Clicked(10, (75, 6)); view.Clicked(11, (76, 6)); Equal(view.Gift, null);
    }

    // Never: a mark that was not under the press is given, or a press that marks rows gives one.
    private static void K2ClickARowIsGivenOnce()
    {
        OwnView view = K2ClickWaits(); view.Clicked(3, null);
        Check(view.Press(450, 200, false), "the second mark"); Equal(view.Gift, new OwnGift(1, 9, 0)); view.Clicked(3, null); Equal(view.Gift, new OwnGift(1, 9, 0)); view.Took(); Equal(view.Gift, null);
        view.Press(150, 200, true); Equal(view.Gift, null, "marking gives nothing"); view.Unmark(); Check(!view.Press(300, 390, false), "there is no mark"); Equal(view.Gift, null);
        view.Key("End", false, false); Equal(view.Gift, null, "the focus alone gives nothing"); Check(view.Key("Enter", false, false), "Enter"); Equal(view.Gift, new OwnGift(1, 9, 0));
        // Two marks on one spot: the press gives the one in focus, which is the one that is seen, and does not go on to the other.
        string two = K2V1Answer(new[] { K2V1Mark(0, .5, .5, 5), K2V1Mark(1, .5, .5), K2V1Mark(2, .5, .5, 3) }); view = K2V1View(two); view.Press(300, 200, false); view.Press(300, 200, false); Equal(view.Focus, 1);
        view.Read(K2V1State(1, asks: K2ClickAsks(11)), _ => two); view.Clicked(0, null); view.Press(300, 200, false); Equal(view.Gift, new OwnGift(1, 1, 0));
        // Without a wait nothing is given, and Enter goes on to whoever takes it.
        view = K2V1View(two); view.Press(300, 200, false); Equal(view.Gift, null); Check(!view.Key("Enter", false, false), "Enter is taken for nothing");
        // A press on a picture that has another drawing by now is on no mark.
        view = K2ClickWaits(); view.Clicked(3, null); view.Read(K2V1State(2, asks: K2ClickAsks(11)), _ => K2V1Answer(new[] { K2V1Mark(8, .75, .5) })); Check(!view.Press(450, 200, false) && view.Gift == null, "a mark of a new drawing is given by a press on the old one");
    }

    // Never: the window says that a script waits after the host does not, or offers another run meanwhile.
    private static void K2ClickAWaitThatEndedIsNotSaid()
    {
        OwnView view = K2ClickWaits(); Equal(K2V1Said(view, "asks"), "look.at wants a piece: click one."); Equal(view.Again, null, "another run is offered while it waits");
        string answer = K2V1Answer(new[] { K2V1Mark(0, .5, .5) });
        view.Read(K2V1State(1, asks: K2ClickAsks(12, "orbit_to", "orbit", "[\"piece\",42]")), _ => answer); Equal(view.Asks!.Text, "look.at wants an orbit (orbit_to): click one"); Check(view.Asks.More.StartsWith("piece is 42. ", StringComparison.Ordinal), view.Asks.More);
        view.Clicked(1, null); view.Clicked(2, (5, 5)); view.Read(K2V1State(1), _ => answer); view.Clicked(2, (5, 5)); Equal((view.Asks, view.Gift), ((OwnAsk?)null, (OwnGift?)null)); Check(view.Says().All(one => one.Kind != "asks") && view.Again != null, "the end of the wait");
        // The session is gone, and the host that does not answer.
        view = K2ClickWaits(); view.Clicked(3, null); view.Clicked(4, (5, 5)); view.Forget(); Equal((view.Asks, view.Gift, view.Last), ((OwnAsk?)null, (OwnGift?)null, (string?)null));
        var host = new K2V1Host { State = K2V1State(0, asks: K2ClickAsks(3)) }; view = new OwnView(); Check(view.Follow(host) && view.Asks != null, "it waits"); host.Answers = false; Check(view.Follow(host) && view.Asks == null, "a lost host still waits");
        // The run that asks has drawn nothing and failed at nothing: the panel says the wait alone.
        view = new OwnView(); view.Read(K2V1State(0, status: "asks", row: "tool.look.at", asks: K2ClickAsks(3)), _ => null); Sequence(view.Says().Select(one => one.Kind), new[] { "asks" });
    }

    // Never: a click or the key sends another row than the one that the host names, sends without the host's word, or keeps an
    // input whose run did not start; and the host hears of the selection only after the run, which would void it.
    private static void K2ClickTheWindowSendsTheScriptsRowAlone()
    {
        string own = Repo(K2ClickViews).Replace("\r\n", "\n"), give = K2P4Body(own, "private void Give(HostLibrary library, AdapterSeat seat)");
        K2P4InOrder(give, "a gift", "return;", "seat.Busy() ?? ShellAdapters.Services.Held()", "library.OwnViewGive(seat.Host, asks.Number, gift)", "_view.Took();", "OwnView.Ready(library.Answer(seat.Host)) is { } row && !Sent(seat, row,", "library.OwnViewLeave(seat.Host, asks.Number, true);");
        K2P4InOrder(K2P4Body(own, "private void Again(HostLibrary library, AdapterSeat seat)"), "the key", "_wish = null;", "seat.Prepare()", "library.OwnViewAgain(seat.Host, of)", "OwnView.Ready(library.Answer(seat.Host)) is { } row && !Sent(seat, row, asked)", "library.OwnViewLeave(seat.Host, 0, false);");
        K2P4InOrder(K2P4Body(own, "public void Step(ulong adopted)"), "a frame", "_view.Follow(host)", "_view.Clicked(D02.ShellPick.Pressed.Count,", "Dress(seat);",
            "if (seat.Busy() == null && (seat.Waits() || D02.ShellPick.Picking || ShellAdapters.Find.Seeks || !ShellAdapters.Filters.Told))", "return;", "Give(library, seat);", "Again(library, seat);");
        Equal(Regex.Matches(own, @"\b(Give|Again)\(library, seat\);").Count, 2, "a run begins elsewhere too");
        // Only a click on the puzzle is for the script that waits: the next unfinished piece and a name typed into the field select, and no more.
        string pick = Repo("renderer/shell/project/D02/ShellPick.cs"); Equal(Regex.Matches(pick, @"\bPressed = \(").Count, 1, "something else counts as a click on the puzzle");
        K2P4InOrder(pick, "a click on the puzzle", "if (take?.Invoke(picked) != true)", "Pressed = (Pressed.Count + 1, picked);"); Check(!K2P4Body(pick.Replace("\r\n", "\n"), "public static void Choose(Picked? found)").Contains("Pressed", StringComparison.Ordinal), "a name counts as a click");
        // The host has the word on the selection, also on none, when it was told or its answer says so.
        var asked = new K2P5Host(); var filter = new SolveFilter(); Check(filter.Told(null) && !filter.Told(5), "nothing is told"); asked.Goes("saved"); filter.Follow(asked, 2);
        int? had = filter.Now!.SelectedPiece; Check(filter.Told(had) && !filter.Told(5), "the answer says it"); filter.Select(asked, 5); Check(filter.Told(5) && !filter.Told(had), "it is told"); filter.Select(asked, null); Check(filter.Told(null) && !filter.Told(5), "none is told");
        Equal(OwnView.Ready("""{"version":1,"row":"tool.look.at","ready":true}"""), "tool.look.at"); Equal(OwnView.Ready("""{"version":1,"row":"tool.look.at","ready":false}"""), null);
        Equal((Regex.Matches(own, "\"program\\.again\"|OwnView\\.AgainRow").Count, OwnView.AgainRow), (1, "program.again")); Check(!Regex.IsMatch(own, "\"(operation|history|macro|target|buffer|protection)\\."), "it names a row of the session");
        // Esc ends the preview first, for that is nearer to the puzzle, then the wait, and only then a job's stop.
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"); K2P4InOrder(chrome[chrome.IndexOf("case \"transient.close\":", StringComparison.Ordinal)..], "Esc", "ShellPreview.CancelRow", "ShellAdapters.Views.Escape()", "Feed.Jobs.Feedback.ArmsFirst");
        // The host is told of the selection in the filter's step, which comes after this one, so the gift goes in a later step.
        string all = Repo("renderer/shell/project/ShellAdapters.cs"); K2P4InOrder(all[all.IndexOf("new IShellAdapter[]", StringComparison.Ordinal)..], "the steps", "Views", "Filters");
        // The keys are free ones, and each has its row.
        string keys = Read("data/design/keymap-d03.json") + Read("data/design/keymap.json");
        foreach ((string key, string row) in new[] { ("F5", "program.again"), ("Ctrl+I", "orbit.unfinished.next"), ("Ctrl+M", EdgeSigns.Row) }) { Equal(Regex.Matches(keys, "\"key\": \"" + Regex.Escape(key) + "\"").Count, 1, key); Check(keys.Contains($"\"command\": \"{row}\"", StringComparison.Ordinal), row); }
    }

    private static SolveFind K2ClickFind(K2OrbitHost host) { var find = new SolveFind(); find.Take(host.Receipt()); return find; }

    // The next one is the next number after the selected piece, and after the last one the first: a page of one each, and no list.
    private static void K2ClickNextGoesThroughTheNumbers()
    {
        var host = new K2OrbitHost(); SolveFind find = K2ClickFind(host); int? selected = null; var order = new List<int?>();
        (string Text, bool Refused)? Press(int? after) { find.AskNext(33, after); return find.StepNext(host.Read, piece => { selected = piece; return true; }); }
        for (int i = 0; i < 6; i++) { Equal(Press(selected)?.Refused, false); order.Add(selected); }
        Sequence(order, new int?[] { 115, 237, 431, 512, 600, 115 }); Equal(Press(300), ("O33: piece 431, 5 unfinished", false), "a selected piece that is finished"); Equal(Press(99_999)!.Value.Text, "O33: piece 115, 5 unfinished");
        Equal(find.StepNext(host.Read, _ => throw new Exception("one press selects twice")), null);
        // The only one left is found again. None left is said, and what is not known is no finished orbit.
        host.Away.Clear(); host.Away[7] = 7; Equal(Press(7), ("O33: piece 7, 1 unfinished", false)); host.Away.Clear(); selected = null; Equal(Press(7), ("O33: nothing is unfinished", false)); Equal(selected, null);
        host.Uncounted = true; Equal(Press(7), ("O33: " + SolveRail.NotKnown, true));
        // A place that was found by its name before is left, or its ring stands beside the new piece.
        string finder = Repo("tools/looklab/app/Chrome/Model/SolveFind.cs"); Check(finder.Contains("show(line!.Position): (next, Place) = (null, null); return", StringComparison.Ordinal), "the next piece leaves the place that was found before");
    }

    // Never: a piece that was unfinished before a turn is selected after it, or a press of one solve selects in the next.
    private static void K2ClickNextIsOfOneState()
    {
        var host = new K2OrbitHost(); SolveFind find = K2ClickFind(host); var shown = new List<int>(); bool stands = true;
        (string Text, bool Refused)? Step() => find.StepNext(host.Read, piece => { if (stands) shown.Add(piece); return stands; });
        // A turn between the two pages: the second one is refused, and both are read again.
        find.AskNext(33, 115); host.Meanwhile = () => host.Meanwhile = () => { host.State++; host.Away.Remove(237); }; Equal(Step(), null); Equal(shown.Count, 0, "a page of an earlier state counts");
        find.Take(host.Receipt()); Equal(Step()?.Text, "O33: piece 431, 4 unfinished"); Sequence(shown, new[] { 431 });
        // The picture is of another state than the answer: the piece is asked for again.
        find.AskNext(33, null); stands = false; Equal(Step(), null); host.State++; host.Away.Remove(115); find.Take(host.Receipt()); stands = true; Equal(Step()?.Text, "O33: piece 431, 3 unfinished");
        // A click, a name, another solve and a closed one end it.
        foreach (Action end in new Action[] { find.Drop, () => find.Ask("C1"), () => { host.Opening = "o2"; find.Take(host.Receipt()); }, find.Close })
        { if (!find.Open) find.Take(host.Receipt()); find.AskNext(33, null); end(); Equal(find.StepNext((_, _) => throw new Exception("it is asked for still"), _ => true), null); }
        // A host that refuses says why, once; one that gives nothing for ten seconds is no wait without an end.
        find.Take(host.Receipt()); host.Fails = "the disk is gone"; find.AskNext(33, null); Equal(Step(), ("the disk is gone", true)); Equal(Step(), null); host.Fails = null;
        stands = false; find.AskNext(33, null); for (int i = 1; i < SolveFind.Patience; i++) Equal(Step(), null); Equal(Step(), ("the session gives no answer", true));
        host.Mode = "jumble_on"; find.Take(host.Receipt()); Check(find.Jumble, "Jumble is on"); host.Mode = "jumble_off"; find.Take(host.Receipt()); Check(!find.Jumble && find.Open, "it is off");
    }

    // Never: the next piece is ranked, becomes the Target or a buffer, or sends a row: it is selected as by a click.
    private static void K2ClickNextNamesNoTarget()
    {
        string model = Read("app/Chrome/Model/SolveFind.cs"), own = Repo(K2FindOwn).Replace("\r\n", "\n");
        K2P4InOrder(K2P4Body(own, "public void Execute(string command, string? argument, UserEvent? asked)"), "the press", "if (command == NextRow)", "seat.Prepare()", "_find.AskNext(orbit!.Value, (int?)D02.ShellPick.Selection?.Piece);");
        Check(own.Contains("orbit = ShellAdapters.Filters.Orbit;", StringComparison.Ordinal), "the working orbit"); Check(!Regex.IsMatch(model + own, @"\bRole|\bTarget\b(?! is)|Buffer|OrderBy|Score|Rank", RegexOptions.None), "it names more than a piece");
        Equal(SolveFilter.WorkingOrbit("O33", out int? orbit), null); Equal(orbit, 33);
        string rows = Read("data/design/command-rows-d03.json"); Check(rows.Contains("No advice, no Target.", StringComparison.Ordinal), "the row does not say its order");
    }
}
