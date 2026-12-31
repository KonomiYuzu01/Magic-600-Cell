using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// K2: the owner's answers of 31 December on the solving window: the ring of turns at a piece (Q4.1), the reset at each view (Q12.2),
// the roles in Steps (Q4.2), the check before a commit (Q5.1) and the signs at a view's edge (Q12.1). Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SolvingTests() => new (string, Action)[]
    {
        (nameof(K2SolvingTheRingHasTheElevenTurnsOfTheCell), K2SolvingTheRingHasTheElevenTurnsOfTheCell),
        (nameof(K2SolvingThePointedTurnRunsOnceAndStands), K2SolvingThePointedTurnRunsOnceAndStands),
        (nameof(K2SolvingTheButtonsLeaveTheNeighboursInSight), K2SolvingTheButtonsLeaveTheNeighboursInSight),
        (nameof(K2SolvingTheRingStandsOffItsCell), K2SolvingTheRingStandsOffItsCell),
        (nameof(K2SolvingEachViewHasItsReset), K2SolvingEachViewHasItsReset),
        (nameof(K2SolvingARoleIsNamedWhereItStands), K2SolvingARoleIsNamedWhereItStands),
        (nameof(K2SolvingATypedNameGoesOnPartByPart), K2SolvingATypedNameGoesOnPartByPart),
        (nameof(K2SolvingTheCheckListSaysWhatTheHostSays), K2SolvingTheCheckListSaysWhatTheHostSays),
        (nameof(K2SolvingTheOpenCheckListFollowsTheRoles), K2SolvingTheOpenCheckListFollowsTheRoles),
        (nameof(K2SolvingTheCheckListOpensAsTheSettingSays), K2SolvingTheCheckListOpensAsTheSettingSays),
    };

    // Q4.1: "Turn" is first beside a piece, its row runs on a live solve, and the ring has each turn of the cell once.
    private static void K2SolvingTheRingHasTheElevenTurnsOfTheCell()
    {
        Equal((PieceButtons.All[0].Id, PieceButtons.All[0].Row, PieceButtons.Argument(PieceButton.Turn, 7)), (PieceButton.Turn, "twist.radial", null));
        Check(K2KeysRegistry().Commands.ContainsKey(TurnRing.Row) && !SampleRows.Has(TurnRing.Row), "only a sample opens the ring");
        RadialMenu ring = TurnRing.Menu(57, null); Equal(ring.Label, "Turn C58"); Check(ring.InSectors, "the sectors do not hold the turns"); Equal(TurnRing.Menu(57, "Core").Label, "Turn C58, into Core");
        Sequence(ring.Entries.Select(entry => TurnRing.Read(entry.Argument)!.Value).OrderBy(turn => turn.Item), Enumerable.Range(1, 11).Select(item => (57, item)), "the ring's turns");
        // Each pair of a sector is a turn and its way back, and the half-turns stand apart.
        for (int pair = 0; pair < 8; pair += 2) { string one = TurnRing.Turns[pair].Cycle; Equal(TurnRing.Turns[pair + 1].Cycle, $"({one[1]}{one[3]}{one[2]})"); }
        Check(TurnRing.Turns.Skip(8).All(turn => turn.Cycle.Length == 8), "a half-turn stands with the third-turns");
        foreach (string wrong in new[] { "", "57", "57 0", "57 12", "600 1", "-1 1", "57 1 1", "x 1" }) Equal(TurnRing.Read(wrong), null, wrong);
        // The numbers are those that the views draw at the corners now.
        Equal(TurnRing.Cycle("(143)", new[] { 2, 3, 4, 1 }), "(142)"); Equal(TurnRing.Cycle("(14)(23)", new[] { 2, 3, 1, 4 }), "(13)(24)"); Equal(TurnRing.Cycle("(143)", null), "(143)");
        using JsonDocument direct = JsonDocument.Parse(TurnRing.Args(57, 5, null)), draft = JsonDocument.Parse(TurnRing.Args(57, 5, "Core"));
        Equal((direct.RootElement.GetProperty("cap").GetInt32(), direct.RootElement.GetProperty("rotation").GetInt32(), direct.RootElement.TryGetProperty("phase", out _)), (57, 5, false)); Equal(draft.RootElement.GetProperty("phase").GetString(), "Core");
        // An entry is about the puzzle that stood when the ring opened, and opening it takes the picked piece.
        Check(Presses.OfPicture(TurnRing.Row, "57 5") && Presses.Picks(TurnRing.Row, null) && !Presses.Picks(TurnRing.Row, "57 5"), "a turn of an older picture is made");
    }

    // Q4.1: the turn that is pointed at is read once, runs to its end and stands there; a frame in which nothing changes does nothing.
    private static void K2SolvingThePointedTurnRunsOnceAndStands()
    {
        var ghost = new TurnGhost<string>(); int reads = 0; var drawn = new List<(string?, float)>(); string? row = "a";
        bool Step((int, int)? aimed, double now, ulong revision = 4, double seconds = .4) => ghost.Step(aimed, revision, now, seconds, time => time, (_, _) => { reads++; return row; }, (at, phase) => drawn.Add((at, phase)));
        Check(!Step(null, 0) && drawn.Count == 0, "a ring that nobody points at draws");
        Step((57, 5), 1); Equal(drawn[^1], ("a", 1f)); Step((57, 5), 1.1); Equal(drawn[^1], ("a", .75f)); Step((57, 5), 1.5); Equal(drawn[^1], ("a", 0f));
        int stood = drawn.Count; for (int frame = 0; frame < 20; frame++) Step((57, 5), 2 + frame); Equal((drawn.Count, reads), (stood, 1), "a frame in which nothing changed did something");
        Step((57, 2), 30); Equal((reads, drawn[^1]), (2, ("a", 1f)), "another turn"); Step(null, 30.1); Equal(drawn[^1], (null, 1f), "the turn stays though nothing is pointed at"); Equal(ghost.Of, null);
        // The puzzle changed, so the row of before is none any more.
        Step((57, 2), 40); Step((57, 2), 41, 5); Equal(reads, 4);
        // Without motion it stands at once. A turn without a picture says so once and takes the one before it away.
        Step((57, 9), 50, 5, 0); Equal(drawn[^1], ("a", 0f)); row = null; Check(Step((57, 3), 51, 5), "no word of a turn that is not shown"); Equal(drawn[^1], (null, 1f)); stood = drawn.Count; Check(!Step((57, 3), 52, 5), "it is said twice"); Equal(drawn.Count, stood);
    }

    // Q4.1: of the places with room the buttons take the one that covers the fewest stickers of the cell, and never lie on the piece.
    private static void K2SolvingTheButtonsLeaveTheNeighboursInSight()
    {
        CoreView view = CoreView.Default(4.0 / 3) with { Zoom = 6 }; var pane = new PieceBox(0, 0, 800, 600); int runs = 0, before = 0, after = 0;
        foreach (int cell in Enumerable.Range(0, CorePlaces.Cells))
        {
            if (CoreModel.SeenCell(cell, view) is not { Kind: PlaceKind.Placed, X: > .2 and < .8, Y: > .2 and < .8 }) continue;
            (double X, double Y)[] near = Enumerable.Range(cell * 433, 433).Select(slot => CoreModel.Place(slot, view)).OfType<(double X, double Y)>().Select(at => (at.X * 800, at.Y * 600)).ToArray();
            if (near.Length < 100 || PieceBox.Around(CoreModel.Corners(cell * 433 + 200, view), pane) is not { } sticker) continue;
            int On(PieceBox box) => near.Count(at => at.X >= box.X && at.X <= box.Right && at.Y >= box.Y && at.Y <= box.Bottom);
            if (PieceButtons.Beside(new[] { sticker }, 150, 26, pane) is not { } old || PieceButtons.Beside(new[] { sticker }, 150, 26, pane, near) is not { } now) continue;
            runs++; before += On(old); after += On(now); Check(On(now) <= On(old) && pane.Holds(now) && !now.Meets(sticker), $"cell {cell}: {now} covers {On(now)}, {old} {On(old)}");
            if (runs == 12) break;
        }
        Check(runs >= 5 && before > 0 && after * 5 < before, $"{runs} cells: the buttons cover {after} stickers of the cell, {before} without the rule");
    }

    // Q12.2: R puts back the view that has the keys, Local too, and the window runs it itself: the session's router has another row on R.
    private static void K2SolvingEachViewHasItsReset()
    {
        CommandRegistry registry = LabRegistry(); Keymap keys = Keymap.Parse(Read("data/design/keymap.json"), registry);
        foreach (var (context, view) in new[] { ("global-view", ViewPresets.Global), ("local-view", ViewPresets.Local) })
        {
            Binding? bound = keys.Resolve("R", new[] { context, "global" }); Equal((bound?.Command, bound?.Argument), (CameraRows.ResetRow, null), context);
            Check(SessionRows.ChromeTakes(bound!.Command, CameraRows.ResetReason(null, true), true, false, "KeyR"), "R goes to the session's router over " + view);
            Equal(CameraRows.Resets(null, view), view); Equal(CameraRows.ResetReason(view, true), null);
        }
        // The button on each view names its view, takes the keyboard, and is there again after the frame is rebuilt.
        K2P4InOrder(Read("app/Chrome/Ui/ViewReset.cs"), "the button", "(frame.Global, ViewPresets.Global), (frame.Local, ViewPresets.Local)", "FocusModeEnum.All;", "run(CameraRows.ResetRow, id);");
        Check(Repo(K2P4Shell + "ShellChrome.cs").Contains("Icons(); ViewReset.Dress(frame, Execute); Dress(); };", StringComparison.Ordinal), "the views have no button");
    }

    // Q4.1: the ring leaves the cell that it turns in sight where the pane has the room, and is always whole inside a pane that holds it.
    private static void K2SolvingTheRingStandsOffItsCell()
    {
        var pane = new PieceBox(100, 50, 1200, 800);
        foreach (var keep in new PieceBox[] { new(600, 350, 200, 200), new(120, 60, 200, 200), new(1100, 640, 200, 200), new(100, 700, 1200, 100) })
        {
            var (x, y) = TurnRing.Centre(220, 150, pane, keep); var ring = new PieceBox(x - 220, y - 150, 440, 300);
            Check(pane.Holds(ring) && !ring.Meets(keep), $"{ring} on {keep}");
        }
        // A pane without the room: the least of it, and not outside.
        var (left, top) = TurnRing.Centre(220, 150, new PieceBox(0, 0, 500, 320), new PieceBox(300, 100, 200, 200)); Equal(left, 220.0); Check(top is >= 150 and <= 170, "outside the pane");
        // By keyboard: the ring's keys point and Enter makes; a path of two digits only points. The view is not dimmed.
        K2P4InOrder(Read("app/Chrome/Ui/ShortcutSheet.cs"), "the ring by keyboard", "ground.SelfModulate with { A = beside == null ? 1 : 0 };", "if (shows != null && key is \"Enter\"", "return Choose(Pointed);", "First = 0; Point(Pointed < 0", "if (shows == null || named < 0) return Choose(named);", "First = 0; Point(named);");
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Turns.cs"), "a frame without a ring", "if (!open && _made is null && _ghost.Of is null) return;", "TurnRing.Read(_ring.Menu!.Entries[at].Argument) : _made;", "library.TurnTransform(");
    }

    // Q4.2: each role takes the chosen piece or place and a typed name in its own line, on a solved puzzle too; the buffers change
    // places and all three go, each by one press and one action. A press without anything to name says so and sends nothing.
    private static void K2SolvingARoleIsNamedWhereItStands()
    {
        K2StripHost host = K2StripOpen(one => (one.Target, one.A, one.B, one.Wanted) = (null, null, null, 0)); SolveStrip strip = host.Strip; StripChoice? choice = null; strip.Choice = () => choice;
        foreach (string slot in new[] { "target", "buffer_a", "buffer_b" })
        {
            strip.Press(slot); Equal(strip.Pressed, slot, "a role that is not named does not open"); strip.Use(slot); Equal(host.Sent.Count, 0);
            Equal(host.Said[^1], (slot == "target" ? SolveStrip.TargetRow : SolveStrip.BufferRow) + ": " + SolveStrip.ChooseFirst);
        }
        // A piece is wanted at its home; a buffer is where the piece stands, and off the lattice that is nowhere.
        choice = new(20616, 431, () => true); strip.Use("target"); Equal(host.Sent[^1], "target.current.set {\"piece\":20616,\"destination\":20616}");
        strip.Use("buffer_a"); Equal(host.Sent[^1], "buffer.assign {\"role\":\"A\",\"position\":431}"); choice = new(20616, null, () => true); strip.Use("buffer_b"); Equal((host.Sent.Count, host.Said[^1]), (2, "buffer.assign: " + SolveStrip.OffLattice));
        choice = new(null, 512, () => true); strip.Use("target"); Equal(host.Sent[^1], "target.current.set {\"piece\":512,\"destination\":512}"); choice = new(null, 600, () => false); strip.Use("target"); Equal((host.Sent.Count, host.Said[^1]), (3, "target.current.set: " + SolveRail.Moved));
        // A typed buffer is a place without its mark too, and nothing typed is one sentence.
        host.Frames(); strip.TypeName("buffer_b", " O33.C7.d "); Equal(host.Sent[^1], "buffer.assign {\"role\":\"B\",\"position\":2712}"); strip.TypeName("buffer_b", " "); Equal((host.Sent.Count, host.Said[^1]), (4, "buffer.assign: " + SolveStrip.RoleAndPlace));
        host.Frames(); strip.Swap(); Equal(host.Sent[^1], "buffer.assign {\"role\":\"swap\",\"position\":2712}"); Equal((host.A, host.B), (2712, 431));
        host.Frames(); strip.Clear(); Equal(host.Sent[^1], "orbit.switch {\"orbit\":33}"); host.Frames(); Check(strip.Cells().All(cell => cell.State == "unset"), "a role stays"); Equal(host.Sent.Count, 6);
        strip.Swap(); strip.Clear(); Equal(host.Sent.Count, 6); Sequence(host.Said.TakeLast(2), new[] { "buffer.assign: " + SolveStrip.BothFirst, "orbit.switch: " + SolveStrip.NoneNamed });
        // What was typed is there until the role has it, also when the strip is drawn anew.
        K2P4InOrder(Read("app/Chrome/Ui/RoleEntry.cs"), "the line", "sent = value; roles.TypeName(slot, text);", "if (sent != null && sent != value) { sent = null; field.Clear();"); Check(Read("app/Chrome/Ui/SolvingSurface.cs").Contains("{ Typed = typed.GetValueOrDefault(cell.Slot, \"\") }", StringComparison.Ordinal), "a new theme loses what was typed");
    }

    // Q4.2: the names come from the model's own table, in the order of the numbers, one part at a time; a buffer's are of the working orbit.
    private static void K2SolvingATypedNameGoesOnPartByPart()
    {
        PlaceNames.Take(StripPlaces.Load(System.IO.Path.Combine(Root, "assets")));
        try
        {
            NameChoices all = NameChoices.Of("", 33, false); Equal((all.Names[0], all.Names.Count, all.Left), ("O00.", NameChoices.Most, OrbitAtlas.Count - NameChoices.Most)); Sequence(NameChoices.Of("", 33, true).Names, new[] { "O33." });
            Sequence(NameChoices.Of("o3", null, false).Names, Enumerable.Range(30, OrbitAtlas.Count - 30).Select(orbit => $"O{orbit}."));
            NameChoices cells = NameChoices.Of("O33.C6", 33, true); Check(cells.Names.All(name => name.StartsWith("O33.C6", StringComparison.Ordinal) && name.EndsWith('.')) && cells.Names.Contains("O33.C64."), string.Join(" ", cells.Names));
            NameChoices names = NameChoices.Of("@O33.C64.", 33, true); Check(names.Names.Contains("O33.C64.d"), string.Join(" ", names.Names)); Sequence(NameChoices.Of("c64.", 33, true).Names, names.Names); Equal(NameChoices.Part("O33.C64."), "C64"); Equal(NameChoices.Part("O33.C64.d"), "d");
            foreach (string none in new[] { "O33.C64.d", "O12.", "O33.C64.d.x", "x" }) Equal(NameChoices.Of(none, 33, true).Names.Count, 0, none); Equal(NameChoices.Of("C64.", null, false).Names.Count, 0);
        }
        finally { PlaceNames.Take(null); }
    }

    // Q5.1: the list has the host's own numbers and nothing else: the pieces with from and to, the locks in one place, and the orbits
    // that change with the locked ones first. The answer is the host's (renderer/bridge/host/tests/roles.rs, the_last_look_...).
    private const string K2SolvingLook = """
        {"against":[6],"goes":[{"from":364,"piece":364,"role":"target","to":16128},{"from":115,"piece":115,"role":"buffer_a","to":115},{"from":512,"piece":512,"role":"piece","to":null}],
         "homes":[{"after":1192,"before":1200,"orbit":0,"pieces":1200},{"after":709,"before":720,"orbit":6,"pieces":720},{"after":3555,"before":3600,"orbit":3,"pieces":3600}],"locked":[2,6],"named":3,"preview":7}
        """;
    private static void K2SolvingTheCheckListSaysWhatTheHostSays()
    {
        CommitLook look = CommitLook.Read(K2SolvingLook, 7)!;
        Sequence(look.Pieces, new[] { ("Target", "364", "364 \u2192 16128"), ("Buffer A", "115", "stays at 115"), ("Chosen", "512", "512 \u2192 off the lattice") });
        Equal((look.Locks, look.Touched), ("Locked orbits that it moves: O06", true));
        Sequence(look.Orbits, new[] { ("O06", true, "720 \u2192 709 of 720 home"), ("O00", false, "1,200 \u2192 1,192 of 1,200 home"), ("O03", false, "3,600 \u2192 3,555 of 3,600 home") });
        // A Strict lock that the word passes on its way and puts back changes no count, and is named all the same.
        CommitLook way = CommitLook.Read(K2SolvingLook.Replace("\"against\":[6]", "\"against\":[2,6]"), 7)!; Equal(way.Locks, "Locked orbits that it moves: O02 (on the way only), O06");
        Equal(CommitLook.Read(K2SolvingLook.Replace("[2,6]", "[2]").Replace("\"against\":[6]", "\"against\":[]"), 7)!.Locks, "It moves no locked orbit"); Equal(CommitLook.Read(K2SolvingLook.Replace("[2,6]", "[]").Replace("\"against\":[6]", "\"against\":[]"), 7)!.Locks, "No orbit is locked");
        foreach (string none in new[] { "null", "{}", "nothing", K2SolvingLook.Replace("\"preview\":7", "\"preview\":8") }) Equal(CommitLook.Read(none, 7), null, none);
        Equal(CommitLook.Read(System.Text.RegularExpressions.Regex.Replace(K2SolvingLook, "\"homes\":\\[.*?\\]", "\"homes\":null"), 7)!.Orbits.Count, 0, "counts that the host does not know");
        // What it cannot tell is said, and never as something else: a hidden word has no places and no counts though a Target is chosen.
        (string?, string?) Notes(string pieces, string homes, int named)
        {
            string answer = System.Text.RegularExpressions.Regex.Replace(System.Text.RegularExpressions.Regex.Replace(K2SolvingLook, "\"goes\":\\[.*?\\]", "\"goes\":" + pieces), "\"homes\":\\[.*?\\]", "\"homes\":" + homes);
            CommitLook told = CommitLook.Read(answer.Replace("\"named\":3", "\"named\":" + named), 7)!; return (told.PieceNote, told.OrbitNote);
        }
        Equal((look.PieceNote, look.OrbitNote), ((string?)null, (string?)null)); string one = "[{\"from\":364,\"piece\":364,\"role\":\"target\",\"to\":16128}]";
        Equal(Notes("[]", "null", 2), ("Where the chosen pieces go is not known", "The counts are not known"), "a hidden word"); Equal(Notes(one, "[]", 3), ("Where the other chosen pieces go is not known", "No orbit changes"), "a buffer that nobody can follow");
        Equal(Notes("[]", "[]", 0).Item1, "No Target, buffer or piece is chosen"); Equal(Notes(one, "[]", 1).Item1, null);
        // The window asks the host and works nothing out; the list holds no control that commits.
        string shell = Repo(K2P4PreviewSource), list = Read("app/Chrome/Ui/CheckListUi.cs");
        Check(shell.Contains("library.PreviewLook(host, facts.Id,", StringComparison.Ordinal) && shell.Contains("CommitLook.Read(library.Answer(host), facts.Id)", StringComparison.Ordinal), "the counts are not the host's");
        Check(!list.Contains("operation.execute", StringComparison.Ordinal) && !list.Contains("_Process", StringComparison.Ordinal), "the list commits or works while nothing happens");
    }

    // Q5.1, the reader's finding of 31 December: never the old Target, buffer or piece in a list that stands open while its preview waits. A
    // role that is set, an undo, a redo and another chosen piece have it read again, once each, and nothing else does.
    private static void K2SolvingTheOpenCheckListFollowsTheRoles()
    {
        var host = new K2RailHost(); var list = new CheckList { Setting = () => CheckListOpens.Always }; int? piece = 512; int read = 0; Check(list.Follow(7, 3), "it does not open");
        object? Now() => (piece, (SolveMoment?)host.Moment); void Frame() { if (list.Old(Now())) { read++; list.Took(Now()); } }
        list.Took(Now()); Frame(); Frame(); Equal(read, 0, "it is read while nothing changes");
        foreach ((string what, Action change) in new (string, Action)[] { ("a Target", () => { host.Target = 364; host.Workspace++; }), ("a buffer", () => { host.A = 512; host.Workspace++; }), ("an orbit", () => { host.Orbit = 30; host.Workspace++; }), ("an undo", () => host.Workspace--), ("a lock", () => host.Protection++), ("another piece", () => piece = 9), ("no piece", () => piece = null) })
        { int before = read; change(); Frame(); Frame(); Equal(read, before + 1, what + " leaves the old list"); Check(list.Follow(7, 3), what + " closes the list"); }
        list.Toggle(); host.Workspace++; Check(!list.Old(Now()), "a closed list is read");
        K2P4InOrder(Read("app/Chrome/Ui/CheckListUi.cs"), "the control", "State.Old(Of?.Invoke())) Follow(true);", "State.Took(Of?.Invoke()); Fill(Read!());"); K2P4InOrder(Repo(K2P4PreviewSource), "the window", "bar.Look.Of = () => (ShellAdapters.Piece.Picked?.Piece, stands());", "bar.Look.Step();", "_chrome?.Feed.Last?.Moment");
    }

    // Q5.1: by itself for long macros alone, or never, or always, once for each preview; the solver's own press stands until the next.
    // The choice is kept as the other settings of the look are, and an older file has none of it.
    private static void K2SolvingTheCheckListOpensAsTheSettingSays()
    {
        var setting = CheckListOpens.Long; var list = new CheckList { Setting = () => setting };
        Equal((list.Follow(1, CheckList.Long), list.Follow(2, CheckList.Long + 1), list.Follow(null, 0)), (false, true, false)); list.Toggle(); Check(!list.Open, "a list opens with no preview");
        list.Follow(3, 500); list.Toggle(); Check(!list.Follow(3, 500), "a closed list opens again under its preview"); Check(list.Follow(4, 500), "the next long macro does not open it");
        setting = CheckListOpens.Never; Check(!list.Follow(5, 500), "never"); list.Toggle(); Check(list.Follow(5, 500), "a press opens nothing"); setting = CheckListOpens.Always; Check(list.Follow(6, 1), "always");
        Appearance look = SettingsLook(); Equal(look.CheckList, CheckListOpens.Long); string usual = look.Store(); Check(!usual.Contains("checklist", StringComparison.Ordinal), usual);
        foreach (CheckListOpens when in CheckList.Each)
        {
            look.CheckList = when; Appearance again = SettingsLook(); again.Restore(look.Store()); Equal(again.CheckList, when);
            Setting shown = SettingsList.Named(SettingsList.Of(look), "appearance.checklist")!; Equal((shown.Value, shown.Value == shown.Default), (CheckList.Words(when), when == CheckListOpens.Long));
        }
        // It is kept in the file of settings of its own, beside the others, over a restart.
        using var folder = new TestFolder(); var w = HandWindow(new K2C1Host(), settings: folder); w.Tune(a => a.CheckList = CheckListOpens.Always); w.Overlay.Settings!.Keep(w.Look);
        w = HandWindow(new K2C1Host(), settings: folder); Equal(w.Look.CheckList, CheckListOpens.Always, System.IO.File.ReadAllText(SettingsFile(folder)));
    }
}
