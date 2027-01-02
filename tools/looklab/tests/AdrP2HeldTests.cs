using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// P2, what holds a turn or a word back, what it would touch, and what the stickers say of a preview (P2.21, .22, .24, .26, .27, .29 of
// docs/progress/1.0/k2-round/P2.md). Never: a view turns by itself to what blocks; a filter hides moved pieces in silence, or keeps a commit from being
// made; a lock that nobody named, or another one than the host's; a sign of one commit over another picture.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP2HeldTests() => new (string, Action)[]
    {
        ("AdrP2HATurnWithoutAPictureSaysWhy", AdrP2HATurnWithoutAPictureSaysWhy),
        ("AdrP2HATurnsReasonGoesWithTheStep", AdrP2HATurnsReasonGoesWithTheStep),
        ("AdrP2HTheLinesAndTheirLook", AdrP2HTheLinesAndTheirLook),
        ("AdrP2HManyLinesStandInTheirRoom", AdrP2HManyLinesStandInTheirRoom),
        ("AdrP2HTheBoxStandsWhereTheHandWas", AdrP2HTheBoxStandsWhereTheHandWas),
        ("AdrP2HOnlyANewReasonMovesTheBox", AdrP2HOnlyANewReasonMovesTheBox),
        ("AdrP2HTheLineHasItsRowsAndItsSeat", AdrP2HTheLineHasItsRowsAndItsSeat),
        ("AdrP2HOnlyLookTurnsGlobal", AdrP2HOnlyLookTurnsGlobal),
        ("AdrP2HWhatALayerHoldsLightsUp", AdrP2HWhatALayerHoldsLightsUp),
        ("AdrP2HThePreviewsPiecesAreBright", AdrP2HThePreviewsPiecesAreBright),
        ("AdrP2HJustMovedIsOfItsOwnPicture", AdrP2HJustMovedIsOfItsOwnPicture),
        ("AdrP2HJustMovedReachesTheStickers", AdrP2HJustMovedReachesTheStickers),
        ("AdrP2HThreeEndsLookDifferent", AdrP2HThreeEndsLookDifferent),
        ("AdrP2HEachViewCountsWhatItWasSent", AdrP2HEachViewCountsWhatItWasSent),
        ("AdrP2HNoFilterBarsACommit", AdrP2HNoFilterBarsACommit),
    };

    private static string AdrP2Held(string touched, string cap = "null", string crossing = "[]", string message = "null") =>
        $"{{\"blocked_by\":{crossing},\"cap\":{cap},\"message\":{message},\"revision\":2,\"touched\":{touched},\"version\":1}}";
    // The host's own two answers (renderer/bridge/host/tests/held.rs): what it writes of a cut, and of a turn that nothing holds.
    private static readonly string AdrP2Cut = AdrP2Held("[]", "57", "[40,177119]", "\"The turn is blocked: 2 pieces cross cap 57's cut\""), AdrP2Free = AdrP2Held("[]");
    private static readonly PairStand AdrP2There = new("o2", 2, 4);

    // ----- P2.21, what blocks -----

    private static void AdrP2HATurnWithoutAPictureSaysWhy()
    {
        HeldPiece held = new(); string turn = StepTurns.Name(57, 2), seven = PlaceNames.Piece(7), nine = PlaceNames.Piece(9);
        // The loose step is the step at which it happens, and there is no word yet: the line names it. Two layers give two lines.
        Check(held.TakeTurn(AdrP2Held(AdrP2Touched), turn, AdrP2There, 0), "the host's reason is not taken");
        Sequence(held.Reasons.Select(reason => reason.Line), new[] { $"The closed layer Cross: {turn} would move {seven}", $"The closed layer Inner ring: {turn} would move {seven}, {nine} and 1,200 more pieces", $"The locked orbit O03: {turn} would move pieces of it" });
        Check(held.Holds(7) && held.Holds(9) && !held.Holds(8), "the views outline other pieces");
        // A cut that is crossed: the cap by the name on the screen, and every piece across it is outlined.
        Check(held.TakeTurn(AdrP2Cut, turn, AdrP2There, 0), "a cut that is crossed holds nothing"); HeldReason cut = held.Reasons.Single();
        Equal(cut.Line, "The turn is blocked: 2 pieces cross cap C58's cut"); Equal((cut.Things[0], cut.Things.Count), (new HeldThing(HeldKind.Cap, 57), 3)); Check(held.HoldsCap(57) && held.Holds(40) && held.Holds(177119), "what crosses the cut is not outlined");
        // Nothing holds it, or the answer does not read: nothing is made up.
        foreach (string none in new[] { AdrP2Free, "{}", "no", "", AdrP2Cut.Replace("177119", "177120") }) { HeldPiece free = new(); Check(!free.TakeTurn(none, turn, AdrP2There, 0) && free.Reasons.Count == 0, "a reason is made up of " + none); }
        // A layer that the host cannot judge says so, for a turn as for a word.
        HeldPiece blind = new(); blind.TakeTurn(AdrP2Held("[{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[],\"more\":0,\"unjudged\":\"its group is gone\"}]"), turn, AdrP2There, 0);
        Equal(blind.Reasons.Single().Line, "The layer Cross is closed and cannot be judged: its group is gone. Open it first");
    }

    private static void AdrP2HATurnsReasonGoesWithTheStep()
    {
        HeldPiece Held() { var held = new HeldPiece(); held.TakeTurn(AdrP2Cut, "C58", AdrP2There, 0); Equal(held.Reasons.Count, 1); return held; }
        foreach (var (what, at, preview) in new[] { ("another step", AdrP2There with { Edition = 5 }, 0ul), ("a turn", AdrP2There with { Revision = 3 }, 0ul), ("another solve", AdrP2There with { Opening = "o3" }, 0ul), ("a preview", AdrP2There, 3ul) })
        { var held = Held(); held.Follow(AdrP2There, 0); Equal(held.Reasons.Count, 1, "a step of the window takes it away"); held.Follow(at, preview); Equal((held.Reasons.Count, held.Holds(40)), (0, false), what + " keeps the reason of the one before"); }
        // Another lock: what was said may be true no more.
        var opened = Held(); opened.Forget(); Equal(opened.Reasons.Count, 0, "the line says that a layer is closed which was opened");
        // It stands beside the preview's own reasons, and goes with the state of its own.
        var both = new HeldPiece(); both.Take(AdrP2Blocked, AdrP2There, AdrP2There, 3, true); both.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 3); Equal(both.Reasons.Count, 4);
        // A refused word has the same answer: what crosses the cut is outlined, and the sentence names the turn. It is no layer, so no piece of it has the sign of one.
        both.TakeTurn(AdrP2Blocked, null, AdrP2There, 4); Equal((both.Reasons.Count, both.HoldsCap(57), both.Holds(40), both.Holds(177119), both.Reasons[0].Turn), (1, true, true, true, 2), "a word that a cut holds back outlines nothing"); Equal(both.Reasons[0].Line.Contains("C58", StringComparison.Ordinal), true);
        Check(!both.TakeTurn(AdrP2Blocked.Replace("\"stale\":false", "\"stale\":true"), null, AdrP2There, 5) && both.Reasons.Count == 1, "the answer of another state is said of this one");
        Equal(both.Locked.Count, 0, "a piece that crosses a cut has the sign of a closed layer"); both.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 4); Sequence(both.Locked.Order(), new[] { 7, 9 });
    }

    private static void AdrP2HTheLinesAndTheirLook()
    {
        var held = new HeldPiece(); var line = new HeldLine(held); var looked = new List<string>(); held.Looked += thing => looked.Add(thing.Name); int told = 0; line.Changed += () => told++;
        Equal((line.Shown.Count, line.Reason, line.More), (0, HeldLine.Nothing, null)); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 0); Check(told > 0, "nobody draws it");
        Sequence(line.Shown, new[] { 0, 1, 2 }, "two layers and an orbit are three lines"); Equal(line.Reason, null); Equal(looked.Count, 0, "a view turns by itself");
        // Look goes through what a line names, and begins again. A line whose pieces the host did not name has none.
        foreach (int _ in new int[3]) Check(line.Look(1, UserEvent.Click("look")), "Look does nothing"); Sequence(looked, new[] { PlaceNames.Piece(7), PlaceNames.Piece(9), PlaceNames.Piece(7) }); Equal(line.At, 1, "the keys are at another line");
        Equal((line.Tip(0), line.Tip(1), line.Tip(2)), ($"Turn Global to {PlaceNames.Piece(7)}", $"Turn Global to {PlaceNames.Piece(9)} (2 of 2)", HeldLine.NoThing)); Check(!line.Look(2, AdrP2Key("Enter")) && !line.Look(0, null) && !line.Look(7, AdrP2Key("Enter")), "a look at nothing"); Equal(looked.Count, 3);
        // The cap comes first, and then what crosses its cut.
        looked.Clear(); held.TakeTurn(AdrP2Cut, "C58", AdrP2There, 0); foreach (int _ in new int[3]) line.Look(line.At, AdrP2Key("Enter")); Sequence(looked, new[] { "C58", PlaceNames.Piece(40), PlaceNames.Piece(177119) });
        // Up and Down stop at the ends. A change of what stands begins at the first line again.
        held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 0); Equal(line.At, 0); foreach (var (by, at) in new[] { (-1, 0), (1, 1), (1, 2), (1, 2), (-1, 1) }) { line.Move(by); Equal(line.At, at); }
        // Close puts the lines away. While the step stands its reason is true, so the outline stays and the two rows bring the lines back.
        line.Close(null); Equal(line.Shown.Count, 3, "it closes by itself"); line.Close(AdrP2Key("Esc")); Equal((line.Shown.Count, held.Holds(7), line.Reason), (0, true, null), "a step that is held back says that nothing holds it"); line.Open(); Equal(line.Shown.Count, 3);
        // What holds a preview back stays outlined while the preview stands, and the two rows bring the line back.
        held.Take(AdrP2Blocked, AdrP2There, AdrP2There, 3, true); line.Close(AdrP2Key("Esc")); Equal((line.Shown.Count, held.Holds(40), line.Reason), (0, true, null)); Check(!line.Look(0, AdrP2Key("Enter")), "a line that is not there looks"); line.Open(); Sequence(line.Shown, new[] { 0 });
        line.Close(AdrP2Key("Esc")); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 3); Equal(line.Shown.Count, 4, "a new reason is not said");
        // A reason that goes brings back no line that the solver put away, and the two rows still do.
        held = new HeldPiece(); line = new HeldLine(held); held.Take(AdrP2Blocked, AdrP2There, AdrP2There, 3, false); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 3); line.Close(AdrP2Key("Esc")); held.Follow(AdrP2There with { Edition = AdrP2There.Edition + 1 }, 3);
        Equal((held.Reasons.Count, line.Shown.Count, line.Reason), (1, 0, null), "lines that were put away come back unasked"); line.Open(); Equal(line.Shown.Count, 1); held.Forget(); Equal((line.Shown.Count, line.Reason), (0, HeldLine.Nothing));
    }

    private static void AdrP2HManyLinesStandInTheirRoom()
    {
        var held = new HeldPiece(); var line = new HeldLine(held); string Layers(int count) => "[" + string.Join(",", Enumerable.Range(1, count).Select(n => $"{{\"layer\":{{\"record\":\"lock/{n}\",\"version\":1}},\"name\":\"Layer {n}\",\"step\":1,\"pieces\":[{n}],\"more\":0}}")) + "]";
        held.TakeTurn(AdrP2Held(Layers(HeldLine.Most + 1)), "C58", AdrP2There, 0); Equal((line.Shown.Count, line.More), (HeldLine.Most, "1 more line"));
        held.TakeTurn(AdrP2Held(Layers(40)), "C58", AdrP2There, 0); Equal((held.Reasons.Count, line.Shown.Count, line.More), (40, HeldLine.Most, "36 more lines"));
        var met = new HashSet<int>(line.Shown); for (int i = 0; i < 60; i++) { line.Move(1); Check(line.Shown.Contains(line.At) && line.Shown.Count == HeldLine.Most, "the keys are at a line that is not in sight"); met.UnionWith(line.Shown); } Equal((line.At, met.Count), (39, 40), "a layer is never said");
        // A press on Look leaves the lines where they are, also on the first of them: the next press is on the same line.
        int[] stood = line.Shown.ToArray(); Check(line.Look(stood[0], UserEvent.Click("look")), "Look does nothing"); Sequence(line.Shown, stood, "the lines go away under the pointer"); Equal(line.At, stood[0]);
        // Without the keyboard the foot goes on, a room at a time and from the end to the beginning, and every line comes.
        line.Turn(null); Sequence(line.Shown, stood, "the lines go on by themselves"); line.Turn(UserEvent.Click("more")); Sequence(line.Shown, new[] { 0, 1, 2, 3 }, "after the last lines"); met.Clear();
        for (int i = 0; i < 10; i++) { met.UnionWith(line.Shown); Check(line.Shown.Contains(line.At) && line.Shown.Count == HeldLine.Most, "the keys are at a line that is not in sight"); line.Turn(UserEvent.Click("more")); } Equal((met.Count, line.Shown[0]), (40, 0), "the foot does not come to every line");
    }

    private static void AdrP2HOnlyANewReasonMovesTheBox()
    {
        // Each refusal is said where the hand was then, the same turn a second time too. What the solver does with the lines moves nothing, and no reason that goes does.
        var held = new HeldPiece(); var line = new HeldLine(held); Equal(line.Said, 0); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 0); Equal(line.Said, 1); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 0); Equal(line.Said, 2, "the second refusal stands at the first one's place");
        line.Look(1, UserEvent.Click("look")); line.Move(1); Equal(line.Said, 2, "a press on the lines moves them");
        held.Take(AdrP2Blocked, AdrP2There, AdrP2There, 3, true); Equal(line.Said, 3); held.TakeTurn(AdrP2Held(AdrP2Touched), "C58", AdrP2There, 3); Equal(line.Said, 4); line.Close(UserEvent.Click("close")); line.Open(); Equal((line.Said, line.Shown.Count), (4, 4), "what comes back is said anew"); held.Forget(); Equal(line.Said, 4);
    }

    private static void AdrP2HTheBoxStandsWhereTheHandWas()
    {
        PieceBox global = new(0, 40, 700, 600), local = new(710, 40, 500, 600); PieceBox[] views = { global, local };
        bool Over(PieceBox box, double x, double y) => x > box.X && x < box.Right && y > box.Y && y < box.Bottom;
        // In each view and in each of its corners: whole in that view, near the hand and never under it.
        foreach (PieceBox view in views) foreach (double x in new[] { view.X + 1, view.X + view.Width / 2, view.Right - 1 }) foreach (double y in new[] { view.Y + 1, view.Y + view.Height / 2, view.Bottom - 1 })
        {
            PieceBox box = HeldLine.Place((x, y), views, 300, 90, 18)!.Value; string where = $"{x}, {y}: {box}"; Check(view.Holds(box), "outside the view at " + where); Check(!Over(box, x, y), "over the hand at " + where);
            Check(Math.Max(Math.Max(box.X - x, x - box.Right), 0) <= 18 && Math.Max(Math.Max(box.Y - y, y - box.Bottom), 0) <= 18, "far from the hand at " + where);
        }
        // A press in a part beside the views has the nearest view; a key whose cap no view shows has the foot of the first.
        Check(local.Holds(HeldLine.Place((1270, 300), views, 300, 90, 18)!.Value) && global.Holds(HeldLine.Place((20, 700), views, 300, 90, 18)!.Value), "the line is in the far view"); Equal(HeldLine.Place(null, views, 300, 90, 18), new PieceBox(200, 550, 300, 90));
        // A view without the room gives it to the other one. With no room anywhere there is no box; where it fits it is never missing.
        Check(global.Holds(HeldLine.Place((800, 300), views, 600, 90, 18)!.Value), "a line that does not fit is cut off"); Equal((HeldLine.Place((10, 50), views, 900, 90, 18), HeldLine.Place((10, 50), Array.Empty<PieceBox>(), 10, 10, 18)), ((PieceBox?)null, (PieceBox?)null));
        Check(HeldLine.Place((350, 340), new[] { global }, 690, 590, 18) is not null, "a large box that fits is not shown");
    }

    private static void AdrP2HTheLineHasItsRowsAndItsSeat()
    {
        // The two second names go to the line, so they send nobody elsewhere (K2InsteadTests holds the list and the code together).
        Check(!Instead.Rows.Contains(HeldLine.FindingsRow) && !Instead.Rows.Contains(HeldLine.ReasonRow) && HeldLine.Handles("view.findings") && HeldLine.Handles("view.reason") && !HeldLine.Handles("view.names"), "the rows say that they are not here");
        string adapter = Repo(K2P4Shell + "ShellAdapters.Preview.cs"), steps = Repo(K2P4Shell + "ShellAdapters.Steps.cs");
        K2P4InOrder(adapter, "the line is made with the preview's adapter", "new HeldLineUi(", "seat.Frame.OnViews.AddChild(", "HeldLine.Handles(command)");
        // The reason of the loose step is the host's, asked once for each step without a picture, and never the window's own.
        string draw = K2P4Between(steps, "private void Draw(AdapterSeat seat", "\n    }\n"); K2P4InOrder(draw, "a turn without a picture", "if (_none is not null)", "library.TurnHeld(", "D02.ShellPreview.TurnHeld(", "model.NotDrawn(");
        K2P4InOrder(Repo(K2P4Shell + "HostLibrary.Held.cs"), "the export", "HeldExports", "\"m6h_turn_held\"", "public int TurnHeld("); Check(Repo(K2P4Shell + "HostLibrary.cs").Contains("HeldExports", StringComparison.Ordinal), "the window starts without the call");
        // A refused word is asked for in full: its receipt names one piece or none, and the answer of its own job all of them.
        K2P4InOrder(K2P4Between(adapter, "private void Took(CommandReceipt receipt)", "\n    }\n"), "a refused word", "ShellPreview.Took(receipt);", "CommandOutcome.Refused, Row: PreviewWords.BuildRow, Command:", "library.JobResult(", "ShellPreview.WordHeld(");
        // Both views outline the pieces: over the state that is drawn, and not ahead of a commit that ends the refusal.
        string style = Repo(K2P4Shell + "D02/ShellStyle.cs"); K2P4InOrder(K2P4Between(style, "public static int Apply(", "\n    }\n"), "the outline", "ShellPreview.Back", "library.SetPieceStyle(host, revision, HostLibrary.StyleOutline");
        Check(!K2P4Between(style, "private static void SendHeld(", "\n    }\n").Contains("Back", StringComparison.Ordinal), "the outline of an old refusal goes ahead to the next state");
    }

    private static void AdrP2HOnlyLookTurnsGlobal()
    {
        // One place hears Look, and it turns Global alone; what comes from the host turns nothing.
        string adapter = Repo(K2P4Shell + "ShellAdapters.Preview.cs"), find = Repo(K2P4Shell + "ShellAdapters.Find.cs"), preview = Repo(K2P4PreviewSource);
        Equal(System.Text.RegularExpressions.Regex.Matches(adapter + preview + Repo(K2P4Shell + "ShellAdapters.Steps.cs"), @"\.Looked \+=").Count, 1, "Look is heard in another place"); Equal(System.Text.RegularExpressions.Regex.Matches(adapter, @"Find\.Toward\(").Count, 1);
        Check(!K2P4Between(preview, "internal static void Took(CommandReceipt receipt)", "\n        }\n").Contains("Toward", StringComparison.Ordinal) && !K2P4Between(preview, "internal static void TurnHeld(", "\n        }\n").Contains("Toward", StringComparison.Ordinal), "a refusal turns a view");
        Check(!K2P4Between(find, "internal bool Toward(", "\n    }\n").Contains("ShellLocal", StringComparison.Ordinal), "Look turns Local");
    }

    // ----- P2.22, what a layer holds -----

    private static void AdrP2HWhatALayerHoldsLightsUp()
    {
        // What a closed layer holds and the preview moves is a conflict: it stands over every other sign and no view dims or hides it. It is no mark of the solver's.
        int[] marked = { 1 }, touched = { 2, 3 }; byte[] moving = new byte[8]; moving[2] = moving[4] = 1; var feed = new StatusPatterns.PreviewFeed(moving, null, null);
        int[]?[] said = StatusPatterns.PreviewStatuses(8, marked.Concat(touched), null, feed); Sequence(said[StatusPatterns.Conflict - 1]!, new[] { 2 }, "what the layer holds and nothing moves is lit, or what it moves is not");
        string status = Repo(K2P4Shell + "D02/ShellStatus.cs"), encode = K2P4Between(status, "private static (byte[] Bytes, string[] Sources, HashSet<int> Conflicts) Encode(", "\n    }\n");
        K2P4InOrder(status, "the layers of P5", "Touched", "ShellAdapters.Piece.Touched"); K2P4InOrder(encode, "what is touched", "protectedPieces", "PreviewStatuses(Pieces, protectedPieces.Concat(touched).Concat(ShellPreview.Back?.Locked ?? [])", "fed[StatusPatterns.Protected - 1] = protectedPieces.Count > 0");
        // The window's own marks alone bar a commit (RepairPreview.Conflicts): a layer is the host's to judge.
        Equal(K2P4Between(status, "internal static IEnumerable<int> ProtectedPieces =>", ";").Trim(), "Marks.SelectMany(set => set)", "a layer that lights up bars a commit in the window");
        // The state that a commit hands out has no preview, so nothing of it is touched.
        Check(!K2P4Between(status, "private static void PreparePending(", "\n    }\n").Contains("Lit(", StringComparison.Ordinal), "the next state has the conflicts of the one before");
    }

    // ----- P2.24, what moves is bright -----

    private static void AdrP2HThePreviewsPiecesAreBright()
    {
        byte[] moved = { 1, 0, 1, 0, 0 }; var none = (InactiveMode.Normal, (bool[]?)null); HeldPiece held = new(); held.TakeTurn(AdrP2Held("[{\"layer\":{\"record\":\"lock/1\",\"version\":1},\"name\":\"Cross\",\"step\":1,\"pieces\":[3],\"more\":0}]"), "C58", AdrP2There, 0);
        var host = new AdrP2Host(); host.Hold(12); host.Step(3); var (mode, outside) = PairDim.Over(none, host.Sight, moved, held); Equal(mode, InactiveMode.Dimmed); Sequence(outside!, new[] { false, true, false, false, true }, "what is held back is dimmed");
        // At every stop, and at "before"; not once the word is made or put away.
        foreach (string stop in new[] { "5", "start" }) { host.Pair.Move(stop, AdrP2Key("x")); host.Step(2); Equal(PairDim.Over(none, host.Sight, moved, held).Mode, InactiveMode.Dimmed, stop); }
        PairSight sight = host.Sight; host.Pair.Cancel(AdrP2Key("Esc")); host.Step(); Equal(PairDim.Over(none, host.Sight, moved, held), none);
        // The core gives no sticker that is dimmed to a press. So the window leaves the rest as it is until the core does, or no turn could be put on a cap by a press beside a
        // preview; what a closed layer holds is bright all the same, and a view that hides pieces goes on hiding them.
        bool[] filter = { false, true, true, true, false }; Equal(PairDim.Over(none, sight, moved, held, false), none, "the rest is dimmed, and a press takes nothing of it"); var (own, left) = PairDim.Over((InactiveMode.Dimmed, filter), sight, moved, held, false); Equal(own, InactiveMode.Dimmed); Sequence(left!, new[] { false, true, true, false, false });
        var (hides, gone) = PairDim.Over((InactiveMode.Hidden, filter), sight, moved, held, false); Equal(hides, InactiveMode.Hidden); Sequence(gone!, new[] { false, true, true, false, false }); Check(K2P4Between(Repo(K2P4PreviewSource), "Over((InactiveMode Mode, bool[]? Outside) view", ";").Contains("PicksDimmed)", StringComparison.Ordinal), "the window dims what no press can take");
        // In the window: after what the solver's own filter leaves out, and before anything is sent. What the list marks is bright alone.
        string apply = K2P4Between(Repo(K2P4Shell + "D02/ShellStyle.cs"), "public static int Apply(", "\n    }\n"); K2P4InOrder(apply, "the dimming", "WithFilter(global, filter, counted)", "WithFilter(local, filter, counted)", "ShellPreview.Over(global, revision)", "ShellPreview.Over(local, revision)", "ShellPreview.Counted(", "library.SetPieceStyle(");
        string bright = K2P4Between(Repo(K2P4PreviewSource), "private static byte[]? BrightAt(", ";"); K2P4InOrder(bright, "what is bright", "pair.Aside", "cycle ?? current.moved"); Check(!bright.Contains("PreviewStatus.Ready", StringComparison.Ordinal), "an old preview that stands loses its dimming");
    }

    // ----- P2.26, just moved -----

    private static void AdrP2HJustMovedIsOfItsOwnPicture()
    {
        var moved = new JustMoved(); CommandReceipt done = AdrP2Receipt(4); moved.Note("o2", 5, AdrP2Mask(1, 6)); moved.Follow(done); ulong now = done.EngineRevision; Check(now > 0, "the receipt has no revision");
        // The views keep the picture before the commit for some frames. The sign is of the picture after it, and of it from its first frame on.
        Equal(moved.Shown(false, now - 1), null, "the picture before the commit has the sign"); Sequence(moved.Shown(false, now)!, new[] { 1, 6 }); Sequence(moved.Shown(false, now + 1)!, new[] { 1, 6 }, "a lock takes it away"); Equal(moved.Shown(true, now), null);
        // The committed end stands on in the views until the new picture is there, and bars the sign of that one not at all.
        var host = new AdrP2Host(); host.Hold(3); host.Step(3); Equal((host.Pair.Stands, host.Pair.StandsNext), (true, true)); Equal(host.Pair.Commit(AdrP2Key("Enter")), null); host.Step(); Equal((host.Pair.Committed, host.Pair.Stands, host.Pair.StandsNext), (true, true, false), "the next picture waits for the one before");
        host.Adopt(); host.Step(); Equal((host.Pair.Stands, host.Pair.StandsNext), (false, false)); host.Row = new(new StepShadow(2, 4, 3, 5, 0, null), ShadowState.Stands, null, false, null); host.Step(); Equal(host.Pair.StandsNext, true, "a loose step that stands has the sign under it");
    }

    private static void AdrP2HJustMovedReachesTheStickers()
    {
        // The table has the sign, in a token and a form that it has already.
        StatusPatterns table = StatusPatterns.Parse(Read("data/design/status-patterns.json"), new TokenSet(Design, Themes()[0], Design.Densities[0], 1)); StatusPatterns.Entry sign = table.Patterns.Single(one => one.Code == StatusPatterns.JustMoved), preview = table.Patterns.Single(one => one.Code == StatusPatterns.Preview);
        Equal((sign.Shape, sign.Spacing, sign.Width, sign.Angle, sign.Colour), (preview.Shape, preview.Spacing, preview.Width, preview.Angle, "state.committed")); Check(sign.Colour != preview.Colour, "it is taken for a preview");
        string status = Repo(K2P4Shell + "D02/ShellStatus.cs"), shell = Repo(K2P4PreviewSource), steps = Repo(K2P4Shell + "ShellAdapters.Steps.cs"), adapter = Repo(K2P4Shell + "ShellAdapters.Preview.cs");
        K2P4InOrder(K2P4Between(status, "private static void PrepareAdopted(", "\n    }\n"), "the picture that stands", "ShellPreview.SettledAt(revision, false)", "ReferenceEquals(", "Encode(Marks, preview"); K2P4InOrder(K2P4Between(status, "private static void PreparePending(", "\n    }\n"), "the picture that comes", "ShellPreview.SettledAt(pending, true)", "key.Settled", "Encode(marks, null");
        // What is noted is noted under the solve's own opening, as the receipts name it. The engine's number of an opening is another one, and matched no receipt.
        string noted = K2P4Between(shell, "private void SetMoved()", "\n        }\n"); K2P4InOrder(noted, "a preview's pieces", "stands()?.Opening", "justMoved.Note("); Check(!noted.Contains("At.Opening", StringComparison.Ordinal), "the number of the opening is taken for its name");
        K2P4InOrder(K2P4Between(steps, "private void Draw(AdapterSeat seat", "\n    }\n"), "a loose turn's pieces", "D02.ShellPreview.TurnDrawn(", "row.Moving"); K2P4InOrder(K2P4Between(adapter, "public void Attach(AdapterSeat seat)", "\n    }\n"), "the receipt that opens a solve", "seat.Feed.Last", "ShellPreview.Opened(");
    }

    // ----- P2.27, three ends -----

    private static void AdrP2HThreeEndsLookDifferent()
    {
        byte[] moved = new byte[CorePlaces.Pieces]; moved[1] = moved[6] = 1; HeldPiece nothing = new(); var plain = (InactiveMode.Normal, (bool[]?)null); byte[]? none = null;
        Preview word = new PreviewModelWord(PreviewStatus.Ready).Of;
        (uint Flags, PairMark Mark, InactiveMode Dim, bool Preview, bool Stale, string Button, string Said, int[]? Just) Look(AdrP2Host host, JustMoved just, ulong revision)
        {
            PairSight sight = host.Sight; StatusPatterns.PreviewFeed feed = host.Pair.Word == null || host.Pair.Committed ? default : StatusPatterns.RepairFeed(word, 2, moved, null, sight.Mark == PairMark.OutOfDate);
            CommitFace face = CommitFace.Of(host.Pair, ""); return (sight.Flags, sight.Mark, PairDim.Over(plain, sight, moved, nothing).Mode, feed.Moving != none, feed.Stale != none, face.Button, host.Pair.Said.Text, just.Shown(host.Pair.Stands, revision));
        }
        AdrP2Host Held() { var host = new AdrP2Host(); host.Hold(3); host.Step(3); Equal(host.Sight, new PairSight(2, PairMark.Preview)); return host; }
        JustMoved Noted() { var just = new JustMoved(); just.Note("o2", 5, moved); return just; }
        // Dropped: both views have the puzzle as it stands at once, with no mark, no dimming and no sign.
        var dropped = Held(); Equal(dropped.Pair.Cancel(AdrP2Key("Esc")), null); dropped.Step(); Equal(Look(dropped, Noted(), 2), (0u, PairMark.None, InactiveMode.Normal, false, false, "Commit", PreviewWords.None.Text, null));
        // Committed: the picture of the end stands until the new one is there, and it is a preview no more. Then what moved has its sign.
        var made = Held(); JustMoved just = Noted(); Equal(made.Pair.Commit(AdrP2Key("Enter")), null); CommandReceipt done = AdrP2Receipt(4); just.Follow(done); made.Step(); Equal(Look(made, just, done.EngineRevision - 1), (2u, PairMark.None, InactiveMode.Normal, false, false, "Commit", PreviewWords.Done.Text, null));
        made.Adopt(); made.Step(2); var settled = Look(made, just, done.EngineRevision); Equal((settled.Flags, settled.Mark, settled.Dim), (0u, PairMark.None, InactiveMode.Normal)); Sequence(settled.Just!, new[] { 1, 6 }, "nothing says what was made");
        // Out of date: picture, dimming and mark stay, and the mark, the button and the stickers say so.
        var old = Held(); old.Stale(); old.Step(2); var late = Look(old, Noted(), 2); Equal((late.Flags, late.Mark, late.Dim, late.Preview, late.Stale, late.Just), (2u, PairMark.OutOfDate, InactiveMode.Dimmed, false, true, null)); Check(late.Button.Contains("ut of date", StringComparison.Ordinal), "the button says " + late.Button); Check(old.Pair.Refusal != null, "an old preview can be committed");
        // The same for one of the row, which grows old with the row while the record still calls it ready.
        Equal(StatusPatterns.RepairFeed(word, 2, moved, null, true), new StatusPatterns.PreviewFeed(null, null, moved)); Equal(StatusPatterns.RepairFeed(null, 2, moved, null, true), default); Equal(StatusPatterns.RepairFeed(word, 2, null, null, true), default);
        string at = K2P4Between(Repo(K2P4PreviewSource), "internal static StatusPatterns.PreviewFeed StatusAt(ulong revision) =>", ";"); Check(at.Contains("PairMark.OutOfDate", StringComparison.Ordinal), "the stickers say that an old preview stands as before");
    }
    // A record of a preview with one turn, as the window keeps it.
    private sealed class PreviewModelWord
    {
        public readonly Preview Of;
        public PreviewModelWord(PreviewStatus status) { var model = new PreviewModel { Head = () => 2 }; model.Show(Origin.Solver, "a word", "typed", new[] { "turn 1" }, status, null, new[] { new OrbitEffect("O03", 2, 9) }, "", 0); Of = model.Pending!; }
    }

    // ----- P2.29, what a view leaves out -----

    private static void AdrP2HEachViewCountsWhatItWasSent()
    {
        byte[] moved = { 1, 1, 1, 0, 1, 1 }; bool[] outside = { true, true, false, true, true, false }; PairView Of(InactiveMode mode, bool[]? left, Func<int, bool>? conflict = null, byte[]? what = null) => PairView.Sent("Global", (mode, left), what ?? moved, conflict, false);
        // Whatever left them out: only what is hidden counts, and only what the preview moves. What a lock holds breaks through and is seen.
        Equal(Of(InactiveMode.Hidden, outside).Hidden, 3L, "what a filter hides is not counted"); Equal(Of(InactiveMode.Hidden, outside, piece => piece == 4).Hidden, 2L, "a conflict that is drawn is called hidden"); Equal((Of(InactiveMode.Dimmed, outside).Hidden, Of(InactiveMode.Hidden, null).Hidden, Of(InactiveMode.Normal, null).Hidden), (0L, 0L, 0L));
        Equal((PairView.Sent("Local", (InactiveMode.Hidden, outside), null, null, true), PairView.Sent("Local", (InactiveMode.Hidden, new bool[2]), moved, null, true)), (new PairView("Local", 0, true), new PairView("Local", 0, true)));
        // The package's own words, for each view, at each stop.
        Equal((HiddenEffect.Line(12, false), HiddenEffect.Line(1, false)), ("12 moved pieces are hidden here", "1 moved piece is hidden here")); Check(HiddenEffect.Line(12, true)!.StartsWith("12 moved pieces are hidden here; ", StringComparison.Ordinal), "a crop has no number");
        // Both views are counted from what they are sent, at each send: a filter that changes while the preview stands changes the number.
        string apply = K2P4Between(Repo(K2P4Shell + "D02/ShellStyle.cs"), "public static int Apply(", "\n    }\n"); K2P4InOrder(apply, "the count", "WithFilter(global, filter, counted)", "ShellPreview.Counted(global, local)"); K2P4InOrder(K2P4Method("internal static void Counted("), "both views", "PairView.Sent(\"Global\"", "PairView.Sent(\"Local\"");
    }

    private static void AdrP2HNoFilterBarsACommit()
    {
        byte[] moved = Enumerable.Range(0, 200).Select(piece => (byte)(piece < 90 ? 1 : 0)).ToArray(); bool[] all = Enumerable.Repeat(true, 200).ToArray();
        foreach (InactiveMode mode in new[] { InactiveMode.Hidden, InactiveMode.Dimmed })
        {
            var host = new AdrP2Host { Views = new[] { PairView.Sent("Global", (mode, all), moved, null, false), PairView.Sent("Local", (mode, all), moved, null, true) } }; host.Hold(4); host.Step(4); Equal((host.Pair.Refusal, CommitFace.Of(host.Pair, "").On), ((string?)null, true), $"{mode}: a filter bars the commit");
            Equal(host.Pair.Hidden[0].Line, mode == InactiveMode.Hidden ? "90 moved pieces are hidden here" : null); Equal(host.Pair.Commit(AdrP2Key("Enter")), null); host.Step(4); Sequence(host.Made.Single(), Enumerable.Range(100, 4), $"{mode}: another word is made");
        }
    }
}
