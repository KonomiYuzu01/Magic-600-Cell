using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q12.1): a marked piece that a view does not show has a sign at the view's edge, with its cell and how
// many cells away that is, and a key goes to the next one. The shapes are the program's own model, and the views are the core's.
// What the signs do in the engine is held in app/Live/K2EdgeUi.cs (mode k2-numbers).
internal static partial class Program
{
    private static IReadOnlyList<(string Name, Action Run)> K2SignsTests() => new (string, Action)[]
    {
        (nameof(K2SignsCellsApartAreStepsFromFaceToFace), K2SignsCellsApartAreStepsFromFaceToFace),
        (nameof(K2SignsNameWhatAViewDoesNotShow), K2SignsNameWhatAViewDoesNotShow),
        (nameof(K2SignsPointToWhereTheMarkComesFrom), K2SignsPointToWhereTheMarkComesFrom),
        (nameof(K2SignsThatWouldTouchAreOne), K2SignsThatWouldTouchAreOne),
        (nameof(K2SignsTheKeyGoesOnInTheMarksOwnOrder), K2SignsTheKeyGoesOnInTheMarksOwnOrder),
        (nameof(K2SignsLocalGoesToAMarkAndBack), K2SignsLocalGoesToAMarkAndBack),
        (nameof(K2SignsAreOnUntilTheyAreSwitchedOff), K2SignsAreOnUntilTheyAreSwitchedOff),
        (nameof(K2SignsTheWindowMarksNothingNewAndRestsWhenNothingMoves), K2SignsTheWindowMarksNothingNewAndRestsWhenNothingMoves),
    };

    private static CoreView K2SignsGlobal(double zoom = 1.15) => CoreView.Default(1.4) with { Zoom = zoom };
    private static CoreView K2SignsLocal(int cell) => new(CoreView.Identity, .7, .6, 2, 1, 1.2, true, CoreModel.CellCentre(cell), 121.0 / 125, 1);
    private static SignMark K2SignsMark(string id, int cell, int local = 0) => new(id, "Mark " + id, new[] { cell * CorePlaces.StickersPerCell + local });

    // The counts of the 600-cell from one of its cells: they are the same from each, and none is further than 15.
    private static void K2SignsCellsApartAreStepsFromFaceToFace()
    {
        int[] layers = { 1, 4, 12, 24, 36, 52, 68, 76, 78, 72, 64, 56, 40, 12, 4, 1 };
        foreach (int from in new[] { 0, 17, 311, 599 })
        {
            int[] steps = CoreModel.Apart(from); Sequence(Enumerable.Range(0, 16).Select(far => steps.Count(step => step == far)), layers, "the cells round C" + (from + 1)); Equal(steps[from], 0);
            foreach (int to in new[] { 3, 250, 598 }) Equal(CoreModel.Apart(to)[from], steps[to], "there and back");
            // One step is one shared face: the four nearest centres, which are all as far.
            double[] own = CoreModel.CellCentre(from), near = Enumerable.Range(0, 600).Where(cell => steps[cell] == 1).Select(cell => CoreModel.CellCentre(cell).Zip(own, (a, b) => a * b).Sum()).ToArray();
            Check(near.Max() - near.Min() < 1e-6 && near.Min() > Enumerable.Range(0, 600).Where(cell => steps[cell] > 1).Max(cell => CoreModel.CellCentre(cell).Zip(own, (a, b) => a * b).Sum()) + .01, "a neighbour is not the nearest");
        }
        foreach (int cell in new[] { 5, 412 }) { Equal(CoreModel.Front(K2SignsLocal(cell)), cell, "the cell that Local frames"); double[] q = SolveFind.Toward(CoreView.Identity, CoreModel.CellCentre(cell)); Equal(CoreModel.Front(K2SignsGlobal() with { Q = q }), cell, "the cell in front of Global"); }
    }

    // Never: a mark that the view shows has a sign, one that it does not show has none, or a sign says another cell or another way.
    private static void K2SignsNameWhatAViewDoesNotShow()
    {
        foreach (CoreView view in new[] { K2SignsGlobal(5), K2SignsLocal(5), K2SignsLocal(412) })
        {
            int front = CoreModel.Front(view), seen = Enumerable.Range(0, 433).First(local => CoreModel.Place(front * 433 + local, view) != null);
            SignMark[] marks = Enumerable.Range(0, 200).Select(i => K2SignsMark("m" + i, (front + i * 3) % 600, i == 0 ? seen : i % 400)).ToArray(); IReadOnlyList<UnseenMark> away = EdgeSigns.Of(CoreModel, view, marks);
            Sequence(away.Select(one => one.Mark), Enumerable.Range(0, 200).Where(i => CoreModel.Place(marks[i].Slots[0], view) == null)); Check(away.Count is > 0 and < 200, away.Count + " are away");
            int[] steps = CoreModel.Apart(front); foreach (UnseenMark one in away) { int cell = (front + one.Mark * 3) % 600; Equal((one.Cell, one.Steps, one.Id), (cell, steps[cell], marks[one.Mark].Id)); }
        }
        Equal(EdgeSigns.Of(CoreModel, K2SignsGlobal(), Enumerable.Range(0, 600).Select(cell => K2SignsMark("m" + cell, cell)).ToArray()).Count, 0, "Global that shows every cell has a sign");
        // A piece with one sticker in sight is in sight. Two marks of one piece are one, and one without a sticker in a cell has none.
        CoreView local = K2SignsLocal(5); int shown = Enumerable.Range(5 * 433, 433).First(slot => CoreModel.Place(slot, local) != null), far = 300 * 433;
        Equal(EdgeSigns.Of(CoreModel, local, new[] { new SignMark("a", "A", new[] { shown, far }), new SignMark("b", "B", Array.Empty<int>()) }).Count, 0);
        UnseenMark two = EdgeSigns.Of(CoreModel, local, new[] { new SignMark("chosen", "Chosen piece", new[] { far, far + 440 }), new SignMark("buffer_a", "Buffer A", new[] { far, far + 440 }) }).Single(); Equal((two.Name, two.Id, two.Cell), ("Chosen piece, Buffer A", "chosen", 300));
        // The words: the cell, how far, and what is marked. The cell is read as one of 1 to 600.
        int steps300 = CoreModel.Apart(5)[300]; var sign = new EdgeSign(new[] { two }, default); Equal(sign.Text, $"C301 \u00b7 {steps300} cells"); Equal(sign.Tip("Ctrl+M"), $"Chosen piece, Buffer A: C301, {steps300} cells away\nClick to go there; Ctrl+M goes to the next mark");
        Equal((EdgeSigns.Away(0), EdgeSigns.Away(1), EdgeSigns.Away(2)), ("this cell", "1 cell", "2 cells"));
        // On a chart a mark outside the picture has its side, and one that the chart has no place for has none.
        CoreView flat = CoreView.Default(1.1) with { Chart = (at, _) => (at / 50.0 - 6, 0, at == 590 ? 9 : 0) };
        Equal(CoreModel.Side(599 * 433, flat), (1.0, 0.0), "the right side"); Equal(CoreModel.Side(0, flat), (-1.0, 0.0), "the left side"); Equal(CoreModel.Side(590 * 433, flat), null, "a side that the chart has not"); Equal(CoreModel.Front(flat), 300, "the cell in the middle of the chart");
    }

    // The arrow is true: turned to the mark the shortest way, Global shows it first on the side that the arrow points to, at each share of
    // the way nearer, and at the end in the middle.
    private static void K2SignsPointToWhereTheMarkComesFrom()
    {
        int judged = 0;
        foreach (int cell in Enumerable.Range(0, 200).Select(i => i * 3 + 1))
        {
            CoreView view = K2SignsGlobal(5); int slot = cell * 433; if (CoreModel.Place(slot, view) != null || CoreModel.Side(slot, view) is not { } side) continue;
            double[] home = CoreModel.Home(slot, view.CellShrink); double length = Math.Sqrt(home.Sum(x => x * x)); double[] pole = home.Select(x => x / length).ToArray(); bool come = false;
            for (int i = 1; i <= 50; i++)
            {
                CoreView on = view with { Q = SolveFind.Toward(view.Q, pole, i / 50.0) }; if (CoreModel.Place(slot, on) is not { } at) { Check(!come, "it is lost on the way"); continue; }
                double x = (at.X - .5) * view.Aspect, y = at.Y - .5, off = Math.Sqrt(x * x + y * y); if (!come && off > .02) { Check((x * side.X + y * side.Y) / off > .999, $"C{cell + 1} comes from another side"); judged++; } come = true;
                if (i == 50) Check(off < 1e-6, $"C{cell + 1} is not in the middle: {off}");
            }
            Check(come, "it never comes");
        }
        Check(judged > 20, judged + " were looked at");
        // Local draws nothing beyond its cell's region: the arrow points where the same picture would have the mark if it did.
        CoreView local = K2SignsLocal(5); int beyond = 0;
        foreach (int slot in Enumerable.Range(0, 200).Select(i => i * 3 * 433))
        {
            if (CoreModel.Seen(slot, local).Kind != PlaceKind.None || CoreModel.Seen(slot, local with { FocusCos = -2 }) is not { Kind: not PlaceKind.None } at || CoreModel.Side(slot, local) is not { } side) continue;
            double x = (at.X - .5) * local.Aspect, y = at.Y - .5; Check((x * side.X + y * side.Y) / Math.Sqrt(x * x + y * y) > .999, $"C{slot / 433 + 1} lies on another side of Local"); beyond++;
        }
        Check(beyond > 100, beyond + " were looked at in Local");
        // Half of the way is half of the angle, nothing of it is none, and a cell straight behind has a way too.
        double[] q = CoreView.Identity.ToArray(), to = CoreModel.CellCentre(77); double[] W(double[] by) => Enumerable.Range(0, 4).Select(row => Enumerable.Range(0, 4).Sum(k => by[row * 4 + k] * to[k])).ToArray();
        double whole = Math.Acos(W(q)[3]); foreach (double share in new[] { 0.0, .25, .5, 1 }) Check(Math.Abs(Math.Acos(Math.Min(1, W(SolveFind.Toward(q, to, share))[3])) - whole * (1 - share)) < 1e-6, $"{share} of the way");
        Check(SolveFind.Toward(q, to, 0).Zip(q, (a, b) => Math.Abs(a - b)).Max() < 1e-9, "no way turns it"); double[] behind = SolveFind.Toward(q, new[] { 0, 0, 0, -1.0 }, .5); Check(behind.All(double.IsFinite) && Math.Abs(behind[15]) < 1e-9, "straight behind");
    }

    // Never: signs lie on each other, on what stands there, or outside the picture; or a mark is lost where they are joined. At 960x600 with
    // text at 1.5 as well.
    private static void K2SignsThatWouldTouchAreOne()
    {
        (double, double) Room(string words, double scale) => (Math.Ceiling((28 + words.Length * 7) * scale), 28 * scale);
        foreach ((PieceBox pane, double scale) in new[] { (new PieceBox(60, 80, 620, 480), 1.0), (new PieceBox(300, 90, 330, 260), 1.5), (new PieceBox(0, 0, 340, 600), 1.5) })
            foreach (int count in new[] { 1, 2, 7, 60 })
            {
                SignMark[] marks = Enumerable.Range(0, count).Select(i => K2SignsMark("m" + i, (i * 37 + 200) % 600)).ToArray(); IReadOnlyList<UnseenMark> away = EdgeSigns.Of(CoreModel, K2SignsLocal(5), marks);
                var badge = new PieceBox(pane.X + 8, pane.Y + 8, 90, 24);
                IReadOnlyList<EdgeSign> signs = EdgeSigns.Put(away, pane, 8, words => Room(words, scale), new[] { badge }); string at = $"{count} in {pane}";
                Check(signs.All(sign => pane.Holds(sign.Box) && !sign.Box.Meets(badge)), at + ": outside, or on the badge"); for (int a = 0; a < signs.Count; a++) for (int b = a + 1; b < signs.Count; b++) Check(!signs[a].Box.Meets(signs[b].Box), at + ": two lie on each other");
                Sequence(signs.SelectMany(sign => sign.Of).Select(one => one.Mark).Order(), away.Select(one => one.Mark), at + ": a mark is lost"); Sequence(signs.Select(sign => sign.Of[0].Mark), signs.Select(sign => sign.Of[0].Mark).Order(), at + ": their order");
                Check(signs.All(sign => sign.Of.Zip(sign.Of.Skip(1)).All(two => two.First.Mark < two.Second.Mark) && (sign.Of.Count == 1 || sign.Text == sign.Of.Count + " marks")), at + ": a joined one"); Check(count < 60 || signs.Any(sign => sign.Of.Count > 1), at + ": none is joined");
                if (count == 1) { PieceBox box = signs[0].Box; Check(Math.Abs(box.X - pane.X - 8) < 1e-6 || Math.Abs(pane.Right - box.Right - 8) < 1e-6 || Math.Abs(box.Y - pane.Y - 8) < 1e-6 || Math.Abs(pane.Bottom - box.Bottom - 8) < 1e-6, "it is not at the edge"); }
            }
        // One that would lie on a badge goes round it, and a picture without room for a sign has none.
        var one = new UnseenMark(0, "a", "A", 0, 0, 3, (-1, 0)); var wide = new PieceBox(0, 0, 400, 300); var there = new PieceBox(0, 130, 120, 40); EdgeSign round = EdgeSigns.Put(new[] { one }, wide, 8, words => Room(words, 1), new[] { there }).Single();
        Check(!round.Box.Meets(there) && wide.Holds(round.Box) && round.Box.X == 8, "it does not go round: " + round.Box); Equal(EdgeSigns.Put(new[] { one }, new PieceBox(0, 0, 60, 40), 8, words => Room(words, 1), Array.Empty<PieceBox>()).Count, 0);
        // Without a side it stands below, and has no arrow.
        EdgeSign below = EdgeSigns.Put(new[] { one with { Side = null } }, wide, 8, words => Room(words, 1), Array.Empty<PieceBox>()).Single(); Equal(below.Side, null); Equal(below.Box.Bottom, 292.0);
    }

    private static void K2SignsTheKeyGoesOnInTheMarksOwnOrder()
    {
        SignMark[] marks = new[] { 200, 5, 210, 400 }.Select((cell, i) => K2SignsMark("abcd"[i].ToString(), cell)).ToArray(); IReadOnlyList<UnseenMark> away = EdgeSigns.Of(CoreModel, K2SignsLocal(5), marks);
        Sequence(away.Select(one => one.Id), new[] { "a", "c", "d" }); string? last = null; var gone = new List<string>(); for (int i = 0; i < 5; i++) gone.Add(last = EdgeSigns.Next(away, marks, last)!.Id); Sequence(gone, new[] { "a", "c", "d", "a", "c" });
        // The one that was gone to is in sight then, or is marked no more: it goes on from there, or begins again.
        Equal(EdgeSigns.Next(away.Where(one => one.Id != "c").ToArray(), marks, "c")!.Id, "d"); Equal(EdgeSigns.Next(away, marks, "gone")!.Id, "a"); Equal(EdgeSigns.Next(Array.Empty<UnseenMark>(), marks, "a"), null);
    }

    // Local frames the cell of the mark, says so, and goes back by the next pick, the next naming or its reset. It selects nothing.
    private static void K2SignsLocalGoesToAMarkAndBack()
    {
        var plan = new LocalPlan(false); Equal(plan.Follow(null, null, 7, "p1"), 7); plan.Go(412); Equal((plan.Follow(null, null, 7, "p1"), plan.BySelection), (412, false));
        Equal(plan.Words, "Local frames cell C413, where a marked piece is. Pick a sticker or reset Local to leave it."); Equal(plan.Follow(null, null, 30, "p1"), 412, "a turn of the picked piece takes Local away"); Equal(plan.Follow(null, null, 31, "p2"), 31, "the next pick");
        plan.Go(412); plan.Follow(null, null, 31, "p2"); plan.Go(null); Equal(plan.Follow(null, null, 31, "p2"), 31, "the reset"); plan.Go(412); plan.Aim(9, "p2"); Equal(plan.Follow(null, null, 9, "p2"), 9, "a drop on Local");
        var jumble = new LocalPlan(true); jumble.Follow(3, null, null); jumble.Go(412); Equal((jumble.Follow(3, null, null), jumble.Cap), (412, 3)); Equal(jumble.Follow(4, null, null), 4, "the next naming");
    }

    private static void K2SignsAreOnUntilTheyAreSwitchedOff()
    {
        Appearance look = SettingsLook(); Check(look.EdgeSigns && !look.Store().Contains("signs", StringComparison.Ordinal), "they are off at first");
        foreach (bool on in new[] { false, true }) { look.EdgeSigns = on; Appearance again = SettingsLook(); again.EdgeSigns = !on; again.Restore(look.Store()); Equal(again.EdgeSigns, on); Setting shown = SettingsList.Named(SettingsList.Of(look), "appearance.signs")!; Equal((shown.Value, shown.Default), (on ? "on" : "off", "on")); }
        using var folder = new TestFolder(); var w = HandWindow(new K2C1Host(), settings: folder); w.Tune(a => a.EdgeSigns = false); w.Overlay.Settings!.Keep(w.Look);
        Check(!HandWindow(new K2C1Host(), settings: folder).Look.EdgeSigns, "a restart switches them on");
    }

    // No test can hold the window's own part, so its source is read: the marks are those of the parts that make them, a press sends nothing
    // to the session, and nothing is worked out in a frame that is as the one before.
    private static void K2SignsTheWindowMarksNothingNewAndRestsWhenNothingMoves()
    {
        string own = Repo(K2P4Shell + "ShellAdapters.Signs.cs");
        K2P4InOrder(own, "a frame", "public void Step(", "if (now == _drawn) return;", "Marks(tables)", "EdgeSigns.Put(Away("); K2P4InOrder(own, "the marks", "D02.ShellPick.Selection", "ShellAdapters.Strip.Marked", "ShellAdapters.Find.Slots", "ShellAdapters.Views.Marked", "D02.ShellPreview.FewMovingAt(_adopted)");
        Check(!System.Text.RegularExpressions.Regex.IsMatch(own, @"\.Send(On)?\(|\.Run\(|Choose\(|Aim\(|OrderBy|MinBy|MaxBy"), "it sends, chooses or ranks");
        K2P4InOrder(own, "a view that is not drawn", "if (pane.Name == view) return pane;", "return null;", "private void Go("); K2P4InOrder(own, "reduced motion", "MotionRow?.Invoke(MotionUses.ViewTransition)", "Retarget(1,"); K2P4InOrder(own, "the solver's hand", "camera.Dragging || pan.Dragging", "_glide = null;");
        Check(Repo(K2P4Shell + "ShellAdapters.cs").Contains("Crossing, Signs }", StringComparison.Ordinal) && Repo(K2P4Shell + "Shell.Input.cs").Contains("ShellAdapters.Signs.Has(", StringComparison.Ordinal), "a press on a sign is the view's");
    }
}
