using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Magic600.Chrome;

// K2, the selected piece and where it is now: the host's word on a piece's place, the card that follows a piece, the four
// buttons beside the selected piece, and the working orbit's control. The lab has no Godot, so what the shell does with the models
// is read from its sources.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PieceTests() => new (string, Action)[]
    {
        ("K2PieceAPlaceIsOfThePictureThatIsShown", K2PieceAPlaceIsOfThePictureThatIsShown),
        ("K2PieceNoOtherSolvesPlaceStays", K2PieceNoOtherSolvesPlaceStays),
        ("K2PieceASavedStateKeepsItsPlaces", K2PieceASavedStateKeepsItsPlaces),
        ("K2PieceOneQuestionAndNoneWhereNothingChanged", K2PieceOneQuestionAndNoneWhereNothingChanged),
        ("K2PieceAnAnswerThatDisagreesIsNone", K2PieceAnAnswerThatDisagreesIsNone),
        ("K2PieceTheCardSaysWhereItIs", K2PieceTheCardSaysWhereItIs),
        ("K2PieceTheButtonsAreOfTheSelectedPiece", K2PieceTheButtonsAreOfTheSelectedPiece),
        ("K2PieceOnePressActsOnce", K2PieceOnePressActsOnce),
        ("K2PieceTheButtonsCoverNothing", K2PieceTheButtonsCoverNothing),
        ("K2PieceTheCornersAreThePieces", K2PieceTheCornersAreThePieces),
        ("K2PieceThePointerStaysThePuzzles", K2PieceThePointerStaysThePuzzles),
        ("K2PieceTheButtonsCanBeSwitchedOff", K2PieceTheButtonsCanBeSwitchedOff),
        ("K2PieceTheWorkingOrbitIsSetInOnePlace", K2PieceTheWorkingOrbitIsSetInOnePlace),
    };

    // One piece of the answer, as place.rs writes it. Sticker n of piece p is slot 1000 p + n; `turned` moves it one cell on.
    private static string K2PieceEntry(int piece, bool turned = false, bool lattice = true)
    {
        int[] stickers = { piece * 1000, piece * 1000 + 1 }, slots = stickers.Select(at => turned ? at + 433 : at).ToArray();
        string List(IEnumerable<int> numbers) => "[" + string.Join(",", numbers) + "]";
        return $$"""{"cells":{{(lattice ? List(slots.Select(at => at / 433)) : "null")}},"home":{{(lattice && !turned ? "true" : "false")}},"lattice":{{(lattice ? "true" : "false")}},"piece":{{piece}},"slots":{{(lattice ? List(slots) : "null")}},"stickers":{{List(stickers)}}}""";
    }

    private static string K2PieceAnswer(ulong revision, string opening, params string[] entries) =>
        $$"""{"opening":"{{opening}}","pieces":[{{string.Join(",", entries)}}],"revision":{{revision}},"status":"ready","version":1}""";

    // Never 1: a place of another revision. The turned piece is at its new place or nowhere, and an answer that a turn overtook
    // is dropped.
    private static void K2PieceAPlaceIsOfThePictureThatIsShown()
    {
        var places = new PiecePlaces();
        Check(places.Follow(4, new[] { 7 }, false, (at, pieces) => K2PieceAnswer(at, "o", K2PieceEntry(pieces[0]))), "the first place changed nothing");
        PiecePlace home = places.Of(7)!; Equal((home.Revision, home.Home, home.SlotOf(7001), home.SlotOf(3)), (4UL, true, (int?)7001, (int?)null));
        // The picture turns while the keys are on their way: the old place is gone before a new one is there.
        Check(places.Follow(5, new[] { 7 }, true, (_, _) => throw new InvalidOperationException("asked while keys are on their way")), "the old place stayed"); Equal(places.Of(7), null);
        // The answer is still of the picture before.
        places.Follow(5, new[] { 7 }, false, (_, pieces) => K2PieceAnswer(4, "o", K2PieceEntry(pieces[0]))); Equal(places.Of(7), null, "the place of another revision was taken");
        places.Follow(6, new[] { 7 }, false, (at, pieces) => K2PieceAnswer(at, "o", K2PieceEntry(pieces[0], turned: true)));
        Equal((places.Of(7)!.Revision, places.Of(7)!.Home, places.Of(7)!.SlotOf(7001)), (6UL, false, (int?)7434));
        // The window takes no place but at the revision that it asks for, for each of the things that it shows.
        string pick = Repo(K2P4Shell + "D02/ShellPick.cs"), jumble = Repo(K2P4Shell + "D02/ShellJumble.cs"), cards = Repo(K2P4Shell + "D02/ShellCards.cs"), status = Repo(K2P4Shell + "D02/ShellStatus.cs");
        K2P4InOrder(pick, "the selection of now", "public static Picked? NowAt(ulong revision) => Selection is not { } picked ? null", ": picked.Revision == revision ? picked", "is { } place && place.Revision == revision", ": null;");
        Equal(jumble.Split("ShellPick.NowAt((ulong)Feed.State.Revision) is not { } picked").Length - 1, 2, "the inspector and the Target take the selection of now");
        Check(cards.Contains("var place = placed(piece) is { } stands && stands.Revision == revision() ? PinnedCards.Followed(stands, (int?)pick?.Sticker)", StringComparison.Ordinal), "the card takes a place of another revision");
        Check(status.Contains("ShellPick.NowAt(lastFrame.EngineRevision) is not { } picked)", StringComparison.Ordinal), "the protection takes a place of another revision");
    }

    // Never 1: a place of another solve, also where both stand at the same revision and where the question itself brought it.
    private static void K2PieceNoOtherSolvesPlaceStays()
    {
        var places = new PiecePlaces(); string First(ulong at, int[] pieces) => K2PieceAnswer(at, "first", K2PieceEntry(pieces[0]));
        places.Follow(1, new[] { 7 }, false, First); places.Clear(); Equal((places.Of(7), places.Revision), ((PiecePlace?)null, 0UL));
        places.Follow(1, new[] { 7 }, false, (at, pieces) => { places.Clear(); return First(at, pieces); }); Equal(places.Of(7), null, "the answer about the solve before was taken");
        places.Follow(1, new[] { 7 }, false, First); places.Follow(2, new[] { 7 }, false, (at, pieces) => K2PieceAnswer(at, "second", K2PieceEntry(pieces[0])));
        Equal(places.Of(7), null, "a solve that the window has not gone over to gave a place");
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellPick.cs"), "a switch of the solve", "public static void Retire()", "Places.Clear();", "Point(null);", "Clear();", "public static bool Step(");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Piece.cs"), "the question may bring another solve", "library.PiecePlaces(seat.Host, revision, pieces)", "return seat.Follow() ? null : answer;");
        K2P4InOrder(Repo(K2P4Shell + "Shell.Results.cs"), "a switch of the solve", "private void Switched(ulong revision)", "ShellAdapters.Piece.Forget();", "TakeReceipts();");
    }

    // Never: the card of a saved state loses its places with the next turn, or takes those of now.
    private static void K2PieceASavedStateKeepsItsPlaces()
    {
        var places = new PiecePlaces();
        places.Follow(1, new[] { 7 }, false, (at, pieces) => K2PieceAnswer(at, "o", K2PieceEntry(pieces[0])));
        var saved = places.Known;
        places.Follow(2, new[] { 7 }, false, (at, pieces) => K2PieceAnswer(at, "o", K2PieceEntry(pieces[0], turned: true)));
        Equal((saved[7].Revision, saved[7].Home, places.Of(7)!.Revision, places.Of(7)!.Home), (1UL, true, 2UL, false));
        places.Clear(); Equal((saved.Count, places.Known.Count), (1, 0));
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellCards.cs"), "the saved reader", "public Reader Freeze(string savedName)", "var places = ShellPick.Places.Known;", "places.GetValueOrDefault, _ => true);");
    }

    // Never 6: one question for each picture and set of pieces, whatever its answer, and at most one in a frame.
    private static void K2PieceOneQuestionAndNoneWhereNothingChanged()
    {
        var places = new PiecePlaces(); var asked = new List<string>();
        string? Answer(ulong at, int[] pieces) { asked.Add(at + ":" + string.Join(",", pieces)); return K2PieceAnswer(at, "o", pieces.Select(piece => K2PieceEntry(piece, lattice: piece != 9)).ToArray()); }
        for (int frame = 0; frame < 50; frame++) places.Follow(3, new[] { 7, 8, 7 }, false, Answer);
        for (int frame = 0; frame < 50; frame++) places.Follow(3, new[] { 8, 9 }, false, Answer);
        for (int frame = 0; frame < 50; frame++) places.Follow(4, new[] { 8, 9 }, false, Answer);
        Sequence(asked, new[] { "3:7,8", "3:9", "4:8,9" }); Equal(places.Of(7), null, "a piece that nothing shows is kept");
        // A refusal is an answer: the picture that is on its way ends it.
        asked.Clear(); int told = 0; for (int frame = 0; frame < 50; frame++) if (places.Follow(5, new[] { 8 }, false, (at, pieces) => { Answer(at, pieces); return null; })) told++; Equal(told, 1, "the card is not told of the refusal once"); Sequence(asked, new[] { "5:8" }); Equal((places.Of(8), places.Refused(8)), ((PiecePlace?)null, true));
        // While the host makes its tables, a frame asks once and waits for nothing.
        asked.Clear(); for (int frame = 0; frame < 3; frame++) places.Follow(6, new[] { 8 }, false, (at, pieces) => { Answer(at, pieces); return """{"status":"pending","version":1}"""; });
        Check(!places.Refused(8), "a wait is a refusal"); places.Follow(6, new[] { 8 }, false, Answer); places.Follow(6, new[] { 8 }, false, Answer); Equal(asked.Count, 4); Check(places.Of(8) != null, "the place did not come after the wait");
        // Nothing is shown, nothing is drawn yet, or a number that is no piece: no question.
        asked.Clear(); places.Follow(6, Array.Empty<int>(), false, Answer); places.Follow(0, new[] { 8 }, false, Answer); places.Follow(7, new[] { -1, CorePlaces.Pieces }, false, Answer); Equal(asked.Count, 0);
        places.Follow(8, Enumerable.Range(0, 200), false, Answer); Equal(asked.Single().Split(',').Length, PiecePlaces.Most);
    }

    // Never 7: off the lattice there is no cell, and without an answer there is no home.
    private static void K2PieceAnAnswerThatDisagreesIsNone()
    {
        PiecePlace? Read(string? answer) { var places = new PiecePlaces(); places.Follow(2, new[] { 7 }, false, (_, _) => answer); return places.Of(7); }
        string good = K2PieceAnswer(2, "o", K2PieceEntry(7)), off = K2PieceAnswer(2, "o", K2PieceEntry(7, lattice: false));
        Check(Read(good) is { Home: true, Lattice: true }, "a good answer"); PiecePlace gone = Read(off)!; Equal((gone.Lattice, gone.Home, gone.Slots, gone.SlotOf(7000)), (false, false, (IReadOnlyList<int>?)null, (int?)null));
        foreach (string bad in new[] { good.Replace("\"version\":1", "\"version\":2"), good.Replace("ready", "other"), good.Replace("\"revision\":2", "\"revision\":3"), good.Replace("\"piece\":7", "\"piece\":8"),
            good.Replace("\"cells\":[16,16]", "\"cells\":[17,16]"), good.Replace("[7000,7001],\"stickers\"", "[7433,7434],\"stickers\""), off.Replace("\"home\":false", "\"home\":true"), off.Replace("\"cells\":null", "\"cells\":[16,16]"),
            good.Replace("\"lattice\":true", "\"lattice\":false"), K2PieceAnswer(2, "o"), K2PieceAnswer(2, "o", K2PieceEntry(7), K2PieceEntry(7)), "{}", "[" })
        {
            Check(bad != good && bad != off, "the wrong answer is the right one"); Equal(Read(bad), null, bad);
        }
        Equal(Read(null), null);
    }

    private static void K2PieceTheCardSaysWhereItIs()
    {
        string Shown(PiecePlace place, int? sticker) => string.Join("|", PinnedCards.Followed(place, sticker).Select(field => field.Label + "=" + field.Value));
        var turned = new PiecePlace(77, 5, false, new[] { 100, 24700 }, new[] { 433, 24700 });
        Equal(Shown(turned, 100), "Piece=77|Cell=C2|Slot=433|Home=no"); Equal(Shown(turned, null), "Piece=77|Cell=C2 C58|Slot=433 24700|Home=no");
        Equal(Shown(turned with { Home = true, Slots = turned.Stickers }, 24700), "Piece=77|Cell=C58|Slot=24700|Home=yes");
        Equal(Shown(turned with { Slots = null }, 100), "Piece=77|Cell=off the lattice|Slot=off the lattice|Home=no");
        // Until the answer comes the card says nothing of the place, neither the old one nor a home, and asks for no pick.
        Equal(string.Join("|", PinnedCards.Awaited(77).Select(field => field.Label + "=" + field.Value)), "Piece=77|Cell=…|Slot=…|Home=…");
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellCards.cs"), "the card", "? PinnedCards.Followed(stands, (int?)pick?.Sticker)", ": pick?.Revision != revision() && !refused(piece) ? PinnedCards.Awaited(piece)", ": PinnedCards.Followed(piece, pick?.Revision == revision(), pick?.Cell, pick?.Slot);");
    }

    private static readonly PieceBox K2PiecePane = new(0, 0, 800, 600);

    // Never 2: the buttons stand for the selected piece in the picture that is shown, and go with it.
    private static void K2PieceTheButtonsAreOfTheSelectedPiece()
    {
        var buttons = new PieceButtons(); int placed = 0; PieceBox at = new(10, 10, 80, 20); PieceBox? Beside() { placed++; return at; }
        Check(buttons.Follow((7, 4), 1, false, true, 10, Beside), "nothing showed"); Equal(buttons.For, (7, 4UL)); Equal(buttons.Box, at);
        for (int frame = 0; frame < 20; frame++) Check(!buttons.Follow((7, 4), 1, false, true, 10 + frame, Beside), "a frame changed something"); Equal(placed, 1, "a place was sought again although nothing moved");
        // Another piece, and the same one in another picture.
        Check(buttons.Follow((8, 4), 1, false, true, 31, Beside), "the piece before"); Equal(buttons.For, (8, 4UL)); buttons.Follow((8, 5), 1, false, true, 32, Beside); Equal(buttons.For, (8, 5UL)); Equal(placed, 3);
        // Nothing says where the selected piece is: no buttons, and so for a pane without room.
        Check(buttons.Follow(null, 1, false, true, 33, Beside), "the buttons stayed"); Equal((buttons.For, buttons.Box), (((int, ulong)?)null, (PieceBox?)null));
        buttons.Follow((8, 5), 1, false, true, 34, () => null); Equal(buttons.For, null);
        // The view turns: away at once, and back when it has come to rest.
        buttons.Clear(); buttons.Follow((7, 4), 1, false, true, 50, Beside); buttons.Follow((7, 4), 2, false, true, 50.01, Beside); Equal(buttons.Box, null, "the buttons stand while the view turns");
        buttons.Follow((7, 4), 3, false, true, 50.1, Beside); buttons.Follow((7, 4), 3, false, true, 50.2, Beside); Equal(buttons.Box, null); buttons.Follow((7, 4), 3, false, true, 50.11 + PieceButtons.Rest, Beside); Equal(buttons.Box, at);
        // A drag or a turn of the puzzle runs, though no view has moved yet.
        buttons.Follow((7, 4), 3, true, true, 60, Beside); Equal(buttons.Box, null); buttons.Follow((7, 4), 3, false, true, 60.01 + PieceButtons.Rest, Beside); Equal(buttons.Box, at);
        // Switched off.
        buttons.Follow((7, 4), 3, false, false, 70, Beside); Equal(buttons.Box, null);
        // The shell gives the model the selection and never the piece under the hand, and a turn that runs.
        string shell = Repo(K2P4Shell + "ShellAdapters.Piece.cs"); Check(!shell.Contains("Hover", StringComparison.Ordinal), "the buttons know the piece under the hand");
        K2P4InOrder(shell, "one step", "D02.ShellPick.Follow(adopted, seat.Waits(),", "var picked = on ? D02.ShellPick.NowAt(adopted) : null;", "var held = !_buttons.Pressing && Input.GetMouseButtonMask() != 0 || D02.ShellTurn.Runs;", "_buttons.Follow((place.Piece, adopted), seen, held, on,");
    }

    // Never 2: one press is for the piece that the buttons stood for when it began, once.
    private static void K2PieceOnePressActsOnce()
    {
        PieceButtons Shown() { var made = new PieceButtons(); made.Follow((7, 4), 1, false, true, 10, () => new PieceBox(0, 0, 9, 9)); return made; }
        PieceBox? There() => new PieceBox(0, 0, 9, 9);
        var buttons = Shown(); Equal(buttons.Up(PieceButton.Pin), null, "a release without a press acts");
        buttons.Down(PieceButton.Follow); Check(buttons.Pressing, "no press"); Equal(buttons.Up(PieceButton.Follow), 7); Equal(buttons.Up(PieceButton.Follow), null, "one press acts twice"); Check(!buttons.Pressing, "the press goes on");
        buttons.Down(PieceButton.Follow); Equal(buttons.Up(PieceButton.Pin), null, "the press of another button acts"); Equal(buttons.Up(PieceButton.Follow), null);
        buttons.Down(PieceButton.Follow); buttons.LetGo(); Equal(buttons.Up(PieceButton.Follow), null, "a press that ended elsewhere acts");
        // Meanwhile another piece is selected, a turn came, or the buttons went away and came back.
        foreach ((int, ulong)? other in new (int, ulong)?[] { (8, 4), (7, 5), null })
        {
            buttons = Shown(); buttons.Down(PieceButton.Protect); buttons.Follow(other, 1, false, true, 11, There); Equal(buttons.Up(PieceButton.Protect), null, "the press took another piece or another picture");
            buttons = Shown(); buttons.Down(PieceButton.Protect); buttons.Follow(other, 1, false, true, 11, There); buttons.Follow((7, 4), 1, false, true, 12, There); if (other == null) Equal(buttons.Up(PieceButton.Protect), null, "the press outlived its button");
        }
        buttons = Shown(); buttons.Clear(); Equal(buttons.Up(PieceButton.Protect), null);
        // Always these five, in this order, each with a row that the table has; the row runs, and asks and refuses, as it does without the button.
        Sequence(PieceButtons.All.Select(one => one.Id), new[] { PieceButton.Turn, PieceButton.Target, PieceButton.Follow, PieceButton.Pin, PieceButton.Protect });
        Sequence(PieceButtons.All.Select(one => one.Row + " " + PieceButtons.Argument(one.Id, 7)), new[] { "twist.radial ", "target.current.set ", "card.track 7", "card.pin ", "protection.position.protect " });
        // Protect has no build that carries it out: it stands in its place, off, and the reason is the window's own.
        Sequence(PieceButtons.All.Where(one => SampleRows.Has(one.Row)).Select(one => one.Id), new[] { PieceButton.Protect }); K2P4InOrder(Repo(K2P4Shell + "ShellChrome.cs"), "a row without a build", "_ when ShellJumble.Solving && SampleRows.Has(command) => NotHere,", "if (gated(command, argument) is { } why)", "frame.Say($\"{registry.Commands[command].Label}: {why}\", true);", "return;");
        // Pin takes the cell where the piece is now, never the one where it was picked, and never a cap that was named before it.
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellCards.cs"), "the cap of a card", "private int? Picked => !ShellJumble.Solving ? ShellPick.Selection?.Cell ?? _host.Naming.Named", ": ShellPick.Selection == null ? _host.Naming.Named : ShellPick.NowAt((ulong)ShellJumble.Feed.State.Revision)?.Cell;", "\"card.pin\" => _cards.CapReason(argument, Picked),", "case \"card.pin\": _cards.Pin(PickedCap(argument)); break;");
        string shell = Repo(K2P4Shell + "ShellAdapters.Piece.cs"), strip = Read("app/Chrome/Ui/PieceButtonsUi.cs");
        K2P4InOrder(shell, "a press", "private void Press(PieceButton button, int piece)", "D02.ShellPick.NowAt(_adopted)?.Piece != piece)", "return;", "seat.Run(PieceButtons.Row(button), PieceButtons.Argument(button, piece),"); Equal(shell.Split("seat.Run(").Length - 1, 1, "the shell runs a row in one place");
        K2P4InOrder(strip, "the strip", "button.ButtonDown += () => model.Down(own);", "button.Pressed += () => { if (model.Up(own) is { } piece) act(own, piece); Refresh(); };", "button.ButtonUp += model.LetGo;", "button.MouseEntered += Refresh;", "words + \". Unavailable: \" + not"); K2P4InOrder(shell, "the reason", "private string? Why(PieceButton button, int piece) => _seat?.Why(PieceButtons.Row(button), PieceButtons.Argument(button, piece))", "D02.ShellJumble.WhyNoTarget(out _)");
        Equal(strip.Split("act(").Length - 1, 1, "the strip acts in one place");
    }

    // Never 3: the buttons lie beside the piece, on none of its stickers and inside the pane, or nowhere.
    private static void K2PieceTheButtonsCoverNothing()
    {
        PieceBox one = new(300, 200, 40, 40); Equal(PieceButtons.Beside(new[] { one }, 100, 24, K2PiecePane), new PieceBox(340 + PieceButtons.Gap, 208, 100, 24)); Equal(PieceButtons.Gap, 18.0);
        Equal(PieceButtons.Beside(new[] { one with { X = 700 } }, 100, 24, K2PiecePane)!.Value.Right, 700 - PieceButtons.Gap, "no room to the right: to the left");
        Equal(PieceButtons.Beside(new[] { new PieceBox(0, 100, 800, 40) }, 100, 24, K2PiecePane)!.Value.Y, 140 + PieceButtons.Gap, "none at either side: below");
        Equal(PieceButtons.Beside(new[] { new PieceBox(0, 560, 800, 40) }, 100, 24, K2PiecePane)!.Value.Bottom, 560 - PieceButtons.Gap, "nor below: above");
        Equal(PieceButtons.Beside(new[] { new PieceBox(0, 0, 800, 600) }, 100, 24, K2PiecePane), null); Equal(PieceButtons.Beside(Array.Empty<PieceBox>(), 100, 24, K2PiecePane), null); Equal(PieceButtons.Beside(new[] { one }, 900, 24, K2PiecePane), null);
        // A piece as wide as the pane: beside the picked sticker, and on no other one.
        PieceBox left = new(0, 0, 30, 600), right = new(770, 0, 30, 600); Equal(PieceButtons.Beside(new[] { left, right }, 100, 24, K2PiecePane)!.Value.X, 30 + PieceButtons.Gap); Equal(PieceButtons.Beside(new[] { right, left }, 100, 24, K2PiecePane)!.Value.Right, 770 - PieceButtons.Gap);
        var random = new Random(600); int found = 0;
        for (int run = 0; run < 20000; run++)
        {
            PieceBox pane = new(random.Next(200), random.Next(100), 120 + random.Next(900), 60 + random.Next(700)); double width = 60 + random.Next(80), height = 20 + random.Next(16);
            PieceBox[] stickers = Enumerable.Range(0, 1 + random.Next(6)).Select(_ => { double x = random.NextDouble() * pane.Width, y = random.NextDouble() * pane.Height; return new PieceBox(pane.X + x, pane.Y + y, random.NextDouble() * Math.Min(200, pane.Width - x), random.NextDouble() * Math.Min(200, pane.Height - y)); }).ToArray();
            if (PieceButtons.Beside(stickers, width, height, pane) is not { } box) continue;
            found++; Check(pane.Holds(box) && !stickers.Any(box.Meets), $"run {run}: {box} on {string.Join(" ", stickers)} in {pane}");
        }
        Check(found > 10000, $"the buttons found room in {found} of 20000 runs");
        // What a pane shows of a sticker: clipped to the pane, and nothing where it lies outside.
        SeenPoint Seen(double x, double y) => new(PlaceKind.Placed, x, y, 1);
        Equal(PieceBox.Around(new[] { Seen(.5, .5), Seen(1.5, .75) }, new PieceBox(100, 50, 400, 200)), new PieceBox(300, 150, 200, 50)); Equal(PieceBox.Around(new[] { Seen(1.1, .5), Seen(1.5, .75) }, K2PiecePane), null); Equal(PieceBox.Around(Array.Empty<SeenPoint>(), K2PiecePane), null);
    }

    // The box around a sticker is the core's own projection of its corners: they close in on the anchor as the sticker shrinks, and
    // without any shrink every corner of a face lies on the cells' shared faces, so neighbours meet.
    private static void K2PieceTheCornersAreThePieces()
    {
        CoreView view = CoreView.Default(4.0 / 3); int drawn = 0;
        foreach (int slot in Enumerable.Range(0, 120).Select(n => n * 2161))
        {
            SeenPoint[] corners = CoreModel.Corners(slot, view).ToArray(); SeenPoint anchor = CoreModel.Seen(slot, view);
            if (anchor.Kind == PlaceKind.None) { Equal(corners.Length, 0); continue; }
            drawn++; Check(corners.Length >= 4, $"slot {slot} has {corners.Length} corners"); double Wide(IEnumerable<SeenPoint> of) => of.Max(at => Math.Max(Math.Abs(at.X - anchor.X), Math.Abs(at.Y - anchor.Y)));
            Check(corners.Min(at => at.X) <= anchor.X && corners.Max(at => at.X) >= anchor.X && corners.Min(at => at.Y) <= anchor.Y && corners.Max(at => at.Y) >= anchor.Y, $"slot {slot}: the anchor is outside its sticker");
            Check(Wide(CoreModel.Corners(slot, view with { StickerShrink = view.StickerShrink / 2 })) < Wide(corners), $"slot {slot} does not shrink"); Check(Wide(CoreModel.Corners(slot, view with { StickerShrink = 0 })) < 1e-9, $"slot {slot} has a corner away from its anchor");
        }
        Check(drawn > 20, $"{drawn} stickers were drawn");
    }

    // Never 3: a press, a drag or a wheel that was meant for the puzzle stays the puzzle's; the buttons' own press turns no view.
    private static void K2PieceThePointerStaysThePuzzles()
    {
        string input = Repo(K2P4Shell + "Shell.Input.cs"), strip = Read("app/Chrome/Ui/PieceButtonsUi.cs");
        K2P4InOrder(input, "a press on a button", "var beside = down.ButtonIndex == MouseButton.Left && over == null && !onMap && Besides(down.Position);", "if (beside) drawn = null;", "else if (over == null && !onMap && _frame.ViewUnder", "else if (!IsMenu(over) && !_frame.KeepsChoice(down.Position)) Views.End();", "drawn != null && !onMap ? PressOn.View : PressOn.Panel;");
        // Such a press belongs to no view up to its release, whatever the pointer does; the next one is the view's again.
        var routes = new InputRoutes(); Check(!routes.Press(1, PressOn.Panel, null, false) && !routes.Dragging, "the view turns under a button"); Equal(routes.Release(1), null, "the release is a click in the view"); Check(routes.Press(1, PressOn.View, "Global", false) && routes.Dragging, "the view lost its own press"); Equal(routes.Release(1), "Global");
        // The wheel and the other buttons are not asked about it.
        K2P4InOrder(input, "the wheel", "MouseButton.WheelUp or MouseButton.WheelDown", "others = routes.Covered(wheel.Position);", "case InputEventMouseMotion move:", "others = routes.Besides(move.Position);", "if (others) D02.ShellPick.Point(null);"); Check(input.Contains("internal bool Covered(Vector2 at) => _frame.OverlayAt(at) != null || OnRecord(at) || OnCheckList(at);", StringComparison.Ordinal), "the buttons cover the view");
        Check(strip.Contains("(Name, Visible, MouseFilter) = (\"PieceButtons\", false, MouseFilterEnum.Ignore);", StringComparison.Ordinal) && strip.Contains("button.ButtonMask = MouseButtonMask.Left;", StringComparison.Ordinal) && strip.Contains("buttons.Values.Any(button => button.GetGlobalRect().HasPoint(at))", StringComparison.Ordinal), "the strip takes more than a left press on a button");
        Check(!strip.Contains("GrabFocus", StringComparison.Ordinal) && !strip.Contains("OwnedButton", StringComparison.Ordinal), "the strip takes the keyboard");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Piece.cs"), "the strip lies under every overlay", "seat.Frame.Overlays.AddChild(strip);", "seat.Frame.Overlays.MoveChild(strip, 0);");
    }

    private static void K2PieceTheButtonsCanBeSwitchedOff()
    {
        DesignSystem system = Design; IReadOnlyList<ThemeFamily> themes = Themes();
        var look = new Appearance(system, themes); Check(look.PieceButtons && !look.Store().Contains("buttons", StringComparison.Ordinal), "the buttons are on by default, and what is stored of old stays as it is");
        look.PieceButtons = false; Check(!Appearance.Parse(look.Store(), system, themes).PieceButtons, "the switch is not kept"); var other = new Appearance(system, themes); other.Restore(look.Store()); Check(!other.PieceButtons, "the switch is not put back");
        Setting setting = SettingsList.Named(SettingsList.Of(look, null, true), "appearance.buttons")!; Equal((setting.Value, setting.Default), ("off", "on"));
        Check(Repo(K2P4Shell + "ShellAdapters.Piece.cs").Contains("a.PieceButtons = argument == null ? !a.PieceButtons : argument == \"on\", true, false);", StringComparison.Ordinal), "the row does not switch");
    }

    // Never 5, and never 4: one place holds the working orbit, the host's; the choice names every orbit by its number.
    private static void K2PieceTheWorkingOrbitIsSetInOnePlace()
    {
        foreach (string? bad in new[] { null, "", "O35", "O5", "5", "next", "O-1", "None", "O 1" }) Check(SolveFilter.WorkingOrbit(bad, out int? no) != null && no == null, $"`{bad}` names an orbit");
        for (int orbit = 0; orbit < SolveFilter.OrbitCount; orbit++) Equal((SolveFilter.WorkingOrbit(OrbitAtlas.Name(orbit), out int? named), named), ((string?)null, (int?)orbit)); Equal((SolveFilter.WorkingOrbit("none", out int? none), none), ((string?)"it needs an orbit, O00 to O34", (int?)null));
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); int[] filtered = panel.Orbits.ToArray(); panel.Work(host, 12); host.State["context"]!["working_orbit"] = 12; host.Number++; panel.Follow(host, 2);
        Equal(panel.Now!.WorkingOrbit, 12); Sequence(panel.Orbits, filtered, "the working orbit changed the focus layer's orbits"); panel.Choose(5); Equal(panel.Now.WorkingOrbit, 12); Equal(host.Told.Count, 1, "the focus layer's orbits changed the working orbit");
        panel.Work(host, null); Equal(host.Told[^1], """{"working_orbit":null}"""); panel.Forget(); Equal(panel.Now, null, "another solve still has the working orbit of the one before");
        string filters = Repo(K2P4Shell + "ShellAdapters.Filters.cs"), shown = Repo(K2P4Shell + "D02/ShellFilter.cs");
        Equal(filters.Split("_filter.Work(").Length - 1, 1, "the working orbit is set in two ways"); Equal(shown.Split(".Work(").Length - 1, 0, "the panel sets it by itself"); Check(shown.Contains("_orbit.Select(now?.WorkingOrbit ?? -1);", StringComparison.Ordinal), "the panel shows another working orbit than the host has");
        // K2 gap package 5: the rail switches, which asks first; a start without a rail tells the host itself. "None" is no choice.
        K2P4InOrder(shown, "the choice", "for (int orbit = 0; orbit < SolveFilter.OrbitCount; orbit++) _orbit.AddItem(OrbitAtlas.Name(orbit));", "_orbit.ItemSelected += at => { if (!ShellAdapters.Rail.Switch((int)at)) work((int)at); Refresh(); };"); Check(!shown.Contains("AddItem(\"none\")", StringComparison.Ordinal), "the panel offers no orbit");
        Check(filters.Contains("SolveFilterRows.Working => SolveFilter.WorkingOrbit(argument, out _),", StringComparison.Ordinal), "the row says no reason"); Check(SolveFilterRows.All.Contains("orbit.switch"), "the row has no owner");
    }
}
