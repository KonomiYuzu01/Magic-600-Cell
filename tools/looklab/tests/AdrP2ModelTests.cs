using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// Window package P2, pieces B and C (docs/progress/1.0/k2-round/P2.md, P2.4 to P2.10): what the two parts of the preview say and where their stops
// lie, what a preview moves, who is dimmed, and what the host's check said. The host and the row of steps are those of AdrP2Tests.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP2Models() => new (string, Action)[]
    {
        ("AdrP2ModelTheViewsLoseThePreview", AdrP2ModelTheViewsLoseThePreview),
        ("AdrP2ModelAnAnswerThatComesLate", AdrP2ModelAnAnswerThatComesLate),
        ("AdrP2ModelTheButtonSaysWhatAPressDoes", AdrP2ModelTheButtonSaysWhatAPressDoes),
        ("AdrP2ModelAClosedLayerHoldsTheCommit", AdrP2ModelAClosedLayerHoldsTheCommit),
        ("AdrP2ModelARefusalNamesItsLayer", AdrP2ModelARefusalNamesItsLayer),
        ("AdrP2ModelWhatIsHeldIsNeverDimmed", AdrP2ModelWhatIsHeldIsNeverDimmed),
        ("AdrP2ModelTheCheckIsOfThisPreview", AdrP2ModelTheCheckIsOfThisPreview),
        ("AdrP2ModelThePolicyNeedsAYes", AdrP2ModelThePolicyNeedsAYes),
        ("AdrP2ModelTheRowsOfAnEffect", AdrP2ModelTheRowsOfAnEffect),
        ("AdrP2ModelCyclesAreWholeOrNone", AdrP2ModelCyclesAreWholeOrNone),
        ("AdrP2ModelAPressMeansTheNearestStop", AdrP2ModelAPressMeansTheNearestStop),
        ("AdrP2ModelTheSlidersWords", AdrP2ModelTheSlidersWords),
    };

    private static CommitFace AdrP2Face(AdrP2Host host) => CommitFace.Of(host.Pair, "Enter");

    // ----- B: the pair -----

    private static void AdrP2ModelTheViewsLoseThePreview()
    {
        // Both views drew the whole word, and then lose it with no new frame: before the window's next step, and after it.
        foreach (bool stepped in new[] { false, true })
        {
            var host = new AdrP2Host(); host.Hold(12); host.Step(3); Equal(host.Pair.Refusal, null); host.Frames = host.Takes = false; host.Dress(); if (stepped) host.Step(2);
            Equal((host.Pair.Refusal, AdrP2Face(host).On), (PreviewPair.OneViewOnly, false), "stepped " + stepped); Equal(host.Pair.Commit(AdrP2Key("Enter")), PreviewPair.OneViewOnly); Equal(host.Sent.Count, 0, "what no view has is committed");
            Check(host.Pair.Judged(host.State()) is { Presented: false }, "the row is told that the views have it");
        }
        // One view alone keeps it. At a stop between, nothing is asked for that no view shows.
        var one = new AdrP2Host(); one.Hold(12); one.Step(3); one.Frames = false; one.Flags["Local"] = 0; Equal(one.Pair.Commit(AdrP2Key("Enter")), PreviewPair.OneViewOnly); Equal(one.Sent.Count, 0);
        var between = new AdrP2Host(); between.Hold(12); between.Step(3); between.Pair.Move("5", AdrP2Key("Left")); between.Step(); between.Takes = false; between.Dress(); Equal(between.Pair.Commit(AdrP2Key("Enter")), PreviewPair.OneViewOnly); Equal(between.Sent.Count, 0, "a beginning is asked for that no view shows");
    }

    private static void AdrP2ModelAnAnswerThatComesLate()
    {
        // The number is there some frames before the whole answer. Nothing says that there is no preview, and nothing is committed.
        var host = new AdrP2Host { Dark = 5 }; var pair = host.Pair; host.Hold(12); host.Step(3); Equal((pair.Holds, pair.Unread, pair.Said, pair.Refusal), (true, false, PreviewPair.Reading, HostPreview.NotShown)); Equal(host.Sight, new PairSight(0, PairMark.None));
        Check(AdrP2Face(host) is { On: false, Lamp: true }, "it does not look as if it came"); host.Step(5); Equal((pair.Slider, pair.Refusal), (new PairSlider(12, 12, true, 12), null)); pair.Commit(AdrP2Key("Enter")); Equal(host.Made.Single().Length, 12);
        // A beginning that was pressed for waits on for its answer, under the name that it was pressed by, and is what is committed.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); host.Dark = 6; Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(3);
        Equal((pair.Waits, pair.Button, pair.Why, host.Made.Count), (true, "Commit 5/12", null, 0)); host.Step(10); Sequence(host.Made.Single(), Enumerable.Range(100, 5));
        // It never comes: that is said, a press that waited is let go, the host is asked no more, and the solver can put the preview away.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); host.Dark = int.MaxValue; pair.Commit(AdrP2Key("Enter")); host.Step(PreviewPair.Tries - 1); Equal((pair.Unread, pair.Waits), (false, true)); host.Step(2);
        Equal((pair.Unread, pair.Waits, pair.Said, pair.Refusal, pair.Why), (true, false, PreviewPair.NotReadable, HostPreview.Unread, HostPreview.Unread)); CommitFace face = AdrP2Face(host); Equal((face.On, face.Lamp, face.Cancel), (false, false, CommitFace.Drops)); Check(face.Lines.Any(line => line.Text == HostPreview.Unread), "nobody says that it cannot be read");
        int asked = host.Asked; host.Dark = 0; host.Step(9); Equal((host.Asked, host.Made.Count), (asked, 0), "it is asked for on and on"); Equal(pair.Cancel(AdrP2Key("Esc")), null); host.Step(); Equal((pair.Holds, pair.Said), (false, PreviewWords.None)); host.Hold(3); host.Step(3); Equal(pair.Refusal, null, "the next one is not read");
        // The row changed while the answer was awaited: what comes is of the older row.
        host = new AdrP2Host { Dark = 4 }; PairStand then = host.At; host.Hold(12, asked: then); host.Step(2); host.Edited(); host.Step(6); Equal(host.Pair.Refusal, HostPreview.OutOfDate);
        // The window can say why a row about the preview did nothing.
        pair.Told("no such word"); Equal(pair.Why, "no such word");
    }

    // ----- C: the button -----

    private static void AdrP2ModelTheButtonSaysWhatAPressDoes()
    {
        const string other = "{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[7],\"more\":0}";
        PairRow Shadow(ShadowState state) => new(new StepShadow(2, 4, 3, 5, 0, null), state, null, false, state == ShadowState.Held ? "layer 2 is closed" : null);
        var cases = new (string Name, string Button, bool On, bool Lamp, string? Cancel, Func<AdrP2Host> Of)[]
        {
            ("nothing", "Commit", false, false, null, () => new()),
            ("nothing, and a key on its way", "Commit", false, false, null, () => { var h = new AdrP2Host { Keys = true }; h.Step(); return h; }),
            ("it stands", "Commit", true, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); return h; }),
            ("no frame yet", "Commit", false, true, CommitFace.Drops, () => { var h = new AdrP2Host { Frames = false }; h.Hold(12); h.Step(3); return h; }),
            ("one view filtered, one cut", "Commit", false, false, CommitFace.Drops, () => { var h = new AdrP2Host { Views = new PairView[] { new("Global", 3, Filtered: true), new("Local", Part: true) } }; h.Hold(12); h.Step(3); return h; }),
            ("at 5", "Commit 5/12", true, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Pair.Move("5", AdrP2Key("Left")); h.Step(); return h; }),
            ("at 0", "Commit", false, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Pair.Move("start", AdrP2Key("Home")); h.Step(3); return h; }),
            ("a repair at 5", "Commit", false, false, CommitFace.Drops, () => { var h = new AdrP2Host(true); h.Hold(12, "repair"); h.Step(3); h.Pair.Move("5", AdrP2Key("Left")); h.Step(3); return h; }),
            ("the flip is held", "Commit", false, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Pair.Flip(true); h.Step(3); return h; }),
            ("5 waits", CommitFace.Waiting, false, true, CommitFace.Ends, () => { var h = new AdrP2Host { Slow = 9 }; h.Hold(12); h.Step(3); h.Pair.Move("5", AdrP2Key("Left")); h.Step(); h.Pair.Commit(AdrP2Key("Enter")); h.Step(2); return h; }),
            ("it runs on", CommitFace.Waiting, false, true, null, () => { var h = new AdrP2Host { RunsOn = true }; h.Hold(12); h.Step(3); h.Pair.Commit(AdrP2Key("Enter")); return h; }),
            ("another word in work", "Commit", false, false, CommitFace.Ends, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Working = 9; h.Step(); return h; }),
            ("a lock changed", CommitFace.OutOfDate, false, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Stale(); h.Step(); return h; }),
            ("a turn was made", CommitFace.OutOfDate, false, false, CommitFace.Drops, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Turned(); h.Step(); return h; }),
            ("it is committed", "Commit", false, false, null, () => { var h = new AdrP2Host(); h.Hold(12); h.Step(3); h.Pair.Commit(AdrP2Key("Enter")); return h; }),
            ("a closed layer holds it", "Commit", false, false, CommitFace.Drops, () => { var h = new AdrP2Host { Says = answer => AdrP2With(AdrP2With(answer, "effect", "touched", "[" + other + "]"), "value", "verdict", "\"moves\"") }; h.Hold(12); h.Step(3); return h; }),
            ("a loose step stands", "Commit", true, false, CommitFace.Lets, () => { var h = new AdrP2Host { Row = Shadow(ShadowState.Stands) }; h.Step(); return h; }),
            ("a loose step comes", "Commit", false, true, CommitFace.Lets, () => { var h = new AdrP2Host { Row = Shadow(ShadowState.Waits) }; h.Step(); return h; }),
            ("a loose step is held", "Commit", false, false, CommitFace.Lets, () => { var h = new AdrP2Host { Row = Shadow(ShadowState.Held) }; h.Step(); return h; }),
        };
        foreach (var (name, button, on, lamp, cancel, of) in cases)
        {
            AdrP2Host host = of(); CommitFace face = AdrP2Face(host); Equal((face.Button, face.On, face.Lamp, face.Cancel), (button, on, lamp, cancel), name);
            // The tip has the keys exactly where a press does something, and else the reason.
            Equal(face.Tip.Contains("(Enter)", StringComparison.Ordinal), on, name + ": " + face.Tip); foreach (string text in face.Lines.Select(line => line.Text).Append(face.Tip).Append(face.Said.Text)) Check(text.Length > 0 && !text.Contains("safe", StringComparison.OrdinalIgnoreCase), name + " says " + text);
            // What is held back is said in one line, and no line twice.
            Equal(face.Lines.Select(line => line.Text).Distinct().Count(), face.Lines.Count, name); Check(face.Lines.All(line => !line.Text.Contains('\n')), name); Check(face.Same(AdrP2Face(host)), name + ": it is another one each time");
            foreach (string role in face.Lines.Select(line => line.Role).Append(face.Said.Role)) Check(role.Split('.')[0] is "severity" or "state" or "ink", name + ": no role of a style: " + role);
            // And the press: it commits or asks for a beginning where the button is on, and else it changes nothing.
            int sent = host.Sent.Count, yes = host.Yes.Count; string? not = host.Pair.Commit(AdrP2Key("Enter")); bool did = host.Sent.Count > sent || host.Yes.Count > yes; Equal((did, not == null || host.Pair.Waits), (on, on || face.Button == CommitFace.Waiting), name + ": " + not);
        }
        // A key on its way does not take the button away for its few frames, and a press in them is answered in words.
        var key = new AdrP2Host(); key.Hold(12); key.Step(3); key.Keys = true; key.Step(); Equal(AdrP2Face(key).On, true); Equal(key.Pair.Commit(AdrP2Key("Enter")), HostPreview.KeysFirst); Equal(key.Sent.Count, 0); Check(AdrP2Face(key).Lines.Any(line => line.Text == HostPreview.KeysFirst), "the press is not answered");
        // What becomes of the other turns is among the lines before the press.
        var rest = new AdrP2Host(); rest.Hold(12); rest.Step(3); rest.Pair.Move("5", AdrP2Key("Left")); rest.Step(); Check(AdrP2Face(rest).Lines.Contains(("The other 7 turns are not kept", "ink.secondary")), "nobody says what is lost");
    }

    private static void AdrP2ModelAClosedLayerHoldsTheCommit()
    {
        string answer = K2P4Real("cut", "result", ("preview", 4), ("value.id", 4), ("effect.preview", 4));
        string? Held(string touched, string verdict = "\"moves\"") => HostWord.Read(AdrP2With(AdrP2With(answer, "effect", "touched", touched), "value", "verdict", verdict), 4)!.Refusal;
        string Layer(string name, string? more = null) => $"{{\"layer\":{{\"record\":\"lock/{name}\",\"version\":3}},\"name\":\"{name}\",\"step\":2,\"pieces\":[7],\"more\":0{more}}}";
        Equal(Held("[]", "\"clear\""), null); Equal(Held("[" + Layer("Cross") + "]"), "the closed layer Cross holds what it moves"); Equal(Held("[" + Layer("Cross") + "," + Layer("Ring") + "]"), "the closed layers Cross, Ring hold what it moves");
        Equal(Held("[" + Layer("Cross", ",\"unjudged\":\"its group is gone\"") + "]"), "the closed layer Cross cannot be judged; open it first");
        // The host refuses it for a reason that the window does not read: it is refused all the same.
        Equal(Held("[]"), "a closed lock holds what it moves");
        string locked = K2P4Real("against the protection", "result", ("preview", 4), ("value.id", 4), ("effect.preview", 4)); Equal(HostWord.Read(locked, 4)!.Refusal, "it moves the protected orbit 3"); Equal(HostWord.Read(AdrP2With(locked, "effect", "touched", "[" + Layer("Cross") + "]"), 4)!.Refusal, "it moves the protected orbit 3; the closed layer Cross holds what it moves");
    }

    // ----- what holds it back, and who is dimmed -----

    private static CommandReceipt AdrP2No(string? message, string? code = null, string row = "twist.apply") => AdrP2Host.Told("cut", ("outcome", "refused"), ("message", message), ("code", code), ("row", row));

    private static void AdrP2ModelARefusalNamesItsLayer()
    {
        PairStand at = new("o2", 2, 4);
        HeldReason? Of(string? message, string? code = null) { var held = new HeldPiece(); return held.Take(AdrP2No(message, code), at, 0) ? held.Reasons.Single() : null; }
        // The sentences are the host's (rust/c600-command/src/layer/locks.rs, sentence and unless_free; preview.rs, blocked).
        HeldReason one = Of("The layer Cross is closed and holds piece 7, which turn 5 would move.", "KN2:protection.piece_would_move")!; Equal((one.Layer, one.Turn, one.Things.Single().Id, one.More), ("Cross", 5, 7, 0L)); Check(one.Line.StartsWith("The closed layer Cross: turn 5 would move ", StringComparison.Ordinal), one.Line);
        one = Of("The layer Cross is closed and holds 12 pieces that this would move, the first of them piece 7.")!; Equal((one.Turn, one.More), (null, 11L)); Check(one.Line.EndsWith(" and 11 more pieces", StringComparison.Ordinal), one.Line);
        // A name may hold any words.
        one = Of("The layer A is closed and holds piece 3 is closed and holds piece 7, which this would move.")!; Equal((one.Layer, one.Things.Single().Id), ("A is closed and holds piece 3", 7));
        Equal(Of("The layer Cross is closed and cannot be judged: its group is gone. Open it first.")!.Line, "The layer Cross is closed and cannot be judged: its group is gone. Open it first");
        one = Of("The word is refused at prefix 4: its last letter is blocked, 2 pieces cross cap 57's cut", "KN2:input.word_blocked_prefix")!; Equal((one.Turn, one.Things.Single().Name), (4, "C58")); Check(one.Line.Contains("cap C58's cut", StringComparison.Ordinal) && !one.Line.Contains("57", StringComparison.Ordinal), one.Line);
        Equal(Of("Protected.", "KN2:protection.orbit_would_move")!.Line, "It would move a locked orbit");
        // No word is held back by these, and the turns of a scramble are not told.
        foreach (var (message, code) in new[] { ("The layer Cross is closed and holds the set ring, which cannot change until it is open.", (string?)null), ("no such word", null), (null, null), ("The scramble cannot be applied at this state", "KN2:input.word_blocked_prefix") }) Equal(Of(message, code), null, message ?? "nothing");
        // What a preview's answer said of all the layers stands on when its commit is refused for the first, and when some other row is refused.
        var held = new HeldPiece(); string answer = AdrP2With(K2P4Real("cut", "result"), "effect", "touched", AdrP2Touched); Check(held.Take(answer, at, at, 4, true), answer); int all = held.Reasons.Count; Check(all > 1, "one reason");
        Check(held.Take(AdrP2No("The layer Cross is closed and holds piece 7, which turn 5 would move.", null, PreviewWords.CommitRow), at, 4), "its commit"); Equal(held.Reasons.Count, all, "the other layers are gone"); Equal(held.Take(AdrP2No("a name is missing"), at, 4), false); Equal(held.Reasons.Count, all);
        // A turn that was refused beside it is another word.
        held.Take(AdrP2No("The layer Cross is closed and holds piece 9, which this would move."), at, 4); Equal((held.Reasons.Count, held.Reasons[0].Things.Single().Id, held.Holds(9), held.Holds(7)), (all + 1, 9, true, true));
        Equal(held.Take(AdrP2Host.Told("cut"), at, 4), false, "a row that was done");
    }

    private static void AdrP2ModelWhatIsHeldIsNeverDimmed()
    {
        PairStand at = new("o2", 2, 4); PairSight shown = new(PairFlags.After, PairMark.Preview); var free = new HeldPiece();
        var moved = new byte[CorePlaces.Pieces]; foreach (int piece in new[] { 3, 4, 5 }) moved[piece] = 1;
        HeldPiece Held(string touched) { var held = new HeldPiece(); Check(held.Take(AdrP2With(K2P4Real("cut", "result"), "effect", "touched", touched), at, at, 4, true), touched); return held; }
        string Layer(string step, string pieces, int more) => $"[{{\"layer\":{{\"record\":\"lock/1\",\"version\":3}},\"name\":\"Cross\",\"step\":{step},\"pieces\":{pieces},\"more\":{more}}}]";
        // What moves is bright and the rest dimmed, at each stop and when it is out of date.
        foreach (PairSight sight in new[] { shown, new PairSight(PairFlags.Before, PairMark.Preview), new PairSight(PairFlags.After, PairMark.OutOfDate) })
        { var (mode, outside) = PairDim.Over((InactiveMode.Normal, null), sight, moved, free); Equal(mode, InactiveMode.Dimmed); Equal((outside![3], outside[5], outside[6], outside.Count(one => !one)), (false, false, true, 3)); }
        // Turn 5 moves pieces 7 and 9 of the closed layer, and a later one brings them home: they are not among what moves, and not dimmed.
        HeldPiece cross = Held(Layer("5", "[7,9]", 0)); var (_, past) = PairDim.Over((InactiveMode.Normal, null), shown, moved, cross); Equal((past![7], past[9], past[8], past.Count(one => !one)), (false, false, true, 5));
        // There are more of them than the host names, or it names none: nobody knows which, so nothing is dimmed, also not by a filter.
        foreach (string some in new[] { Layer("5", "[7,9]", 1200), Layer("5", "[]", 0) }) foreach (InactiveMode own in new[] { InactiveMode.Normal, InactiveMode.Dimmed }) Equal(PairDim.Over((own, own == InactiveMode.Normal ? null : moved.Select(one => one == 0).ToArray()), shown, moved, Held(some)), (InactiveMode.Normal, null), some);
        // Where only the end counts they are among what moves.
        Equal(PairDim.Over((InactiveMode.Normal, null), shown, moved, Held(Layer("null", "[3]", 2))).Mode, InactiveMode.Dimmed);
        // A filter that dims gives way to what moves. One that hides goes on hiding, but never what is held back.
        bool[] filter = new bool[moved.Length]; filter[3] = filter[7] = filter[8] = true; var (dims, bright) = PairDim.Over((InactiveMode.Dimmed, filter), shown, moved, free); Equal((dims, bright![3], bright[100]), (InactiveMode.Dimmed, false, true));
        var (hides, gone) = PairDim.Over((InactiveMode.Hidden, filter), shown, moved, cross); Equal((hides, gone![3], gone[7], gone[8], gone[100]), (InactiveMode.Hidden, true, false, true, false)); Check(filter[7], "the view's own list is changed");
        // No preview in the views, or not known what it moves: the view is as it was.
        foreach (var (sight, what) in new[] { (new PairSight(0, PairMark.None), moved), (new PairSight(0, PairMark.Preview), moved), (new PairSight(PairFlags.After, PairMark.None), moved), (shown, null) }) { var (mode, same) = PairDim.Over((InactiveMode.Hidden, filter), sight, what, cross); Check(mode == InactiveMode.Hidden && ReferenceEquals(same, filter), "a view is dimmed for nothing: " + sight); }
    }

    // ----- the check -----

    // Which policy the host says is in force.
    private sealed class AdrP2Policy : ISolveReader
    {
        public string Name = "net", Opening = "o1", Mode = "jumble_off"; public string? Fails; public int State = 2, Protection;
        public SolveMoment Moment => SolveMoment.Of(Opening, $"{{\"session\":\"solve\",\"epoch\":1,\"identity\":\"full\",\"mode\":\"{Mode}\",\"head\":\"e\",\"state\":{State},\"workspace\":0,\"protection\":{Protection},\"digest\":\"d\"}}")!;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Equal(request.Json, SolveDraft.Policy.Json); if (Fails is { } why) return new SolveUntold<T>(new SolveRefusal("KN5:x", why));
            using var value = JsonDocument.Parse($"{{\"value\":{{\"policy\":\"{Name}\"}}}}"); return new SolveTold<T>(present, request.Value(value.RootElement));
        }
        public string Answer(ulong id, string policy = "net", string verdict = "clear", int? step = null) => JsonSerializer.Serialize(new { stale = false, value = new { id, verdict, deps = new { epoch = 1, identity = "full", mode = "jumble_off", state = State, protection = Protection } }, effect = new { preview = id, policy, conflicts = Array.Empty<int>(), first_refused_prefix = step } });
    }
    private static string AdrP2Chip(CommitCheck check) => check.Chip is { } chip ? CheckChipWords.Text(chip) : "nothing";

    private static void AdrP2ModelTheCheckIsOfThisPreview()
    {
        var host = new AdrP2Policy(); var check = new CommitCheck(); int told = 0; check.Changed += () => told++; Equal(AdrP2Chip(check), "nothing"); check.Step(host, host.Moment, 0, _ => null); Equal((AdrP2Chip(check), told), ("Net \u00b7 unchecked", 1));
        // The answer comes some steps after the number, and is asked for once then.
        int asked = 0; string? answer = null; string? Says(ulong id) { asked++; return answer; } check.Step(host, host.Moment, 4, Says); check.Step(host, host.Moment, 4, Says); Equal(AdrP2Chip(check), "Net \u00b7 unchecked"); answer = host.Answer(4); check.Step(host, host.Moment, 4, Says); for (int i = 0; i < 5; i++) check.Step(host, host.Moment, 4, Says); Equal((AdrP2Chip(check), asked), ("Net \u00b7 passed", 3));
        // Under Net nothing is said of Strict: a word can pass the one and fail the other.
        Equal(check.Chip!.Value.Strict, CheckResult.Unchecked); Check(!(CheckChipWords.Text(check.Chip!.Value) + CheckChipWords.Tip(check.Chip!.Value)).Contains("safe", StringComparison.OrdinalIgnoreCase), "one lamp says safe");
        // Another preview, none, another state, another lock and another policy are not checked by it, from the first step on.
        ulong one = 10; void Not(string what, Action change, ulong? id = null) { one++; check.Step(host, host.Moment, one, _ => host.Answer(one, host.Name)); Check(AdrP2Chip(check).EndsWith("passed", StringComparison.Ordinal), what); string was = host.Answer(one, host.Name); change(); check.Step(host, host.Moment, id ?? one, _ => was); Check(AdrP2Chip(check).EndsWith("unchecked", StringComparison.Ordinal), what + ": " + AdrP2Chip(check)); }
        Not("another preview", () => { }, 5); Not("none", () => { }, 0); Not("a turn", () => host.State++); Not("a lock", () => host.Protection++); Not("the other policy", () => { host.Name = "strict"; host.Protection++; }); Equal(check.Mode, CheckMode.Strict);
        check.Step(host, host.Moment, 6, id => host.Answer(id, "net")); Equal((AdrP2Chip(check), check.Chip!.Value.Net), ("Strict \u00b7 unchecked", CheckResult.Unchecked), "what was said under Net");
        // The host's refusal is "failed", by its verdict or by the turn. A layer that holds it is in the verdict.
        check.Step(host, host.Moment, 7, id => host.Answer(id, "strict", "moves")); Equal((AdrP2Chip(check), check.Chip!.Value.Net), ("Strict \u00b7 failed", CheckResult.Unchecked)); check.Step(host, host.Moment, 8, id => host.Answer(id, "strict", "clear", 3)); Equal(AdrP2Chip(check), "Strict \u00b7 failed");
        // Another solve has the same numbers: neither the check nor the question is its own.
        check.Step(host, host.Moment, 30, id => host.Answer(id, "strict")); Equal((AdrP2Chip(check), check.Press(null, _ => null)), ("Strict \u00b7 passed", null)); host.Opening = "o2"; check.Step(host, host.Moment, 30, _ => null); Equal((AdrP2Chip(check), check.Question), ("Strict \u00b7 unchecked", null));
        // It never reads: it is unchecked, and not asked for on and on. The policy cannot be read, or no solve is open: nothing is claimed.
        asked = 0; answer = "no answer"; for (int i = 0; i < 2 * PreviewPair.Tries; i++) check.Step(host, host.Moment, 9, Says); Equal((AdrP2Chip(check), asked), ("Strict \u00b7 unchecked", PreviewPair.Tries));
        host.Fails = "the store is busy"; host.Protection++; check.Step(host, host.Moment, 9, Says); Equal(check.Chip, null); host.Fails = null; host.Protection++; check.Step(host, host.Moment, 9, Says); check.Step(host, null, 9, Says); Equal((check.Chip, check.Question), (null, null));
    }

    private static void AdrP2ModelThePolicyNeedsAYes()
    {
        var host = new AdrP2Policy(); var check = new CommitCheck(); var sent = new List<string>(); string? Send(string args) { sent.Add(args); return null; }
        Equal(check.Press(null, Send), CommitCheck.NotRead); check.Step(host, host.Moment, 0, _ => null);
        Equal(check.Press(null, Send), null); Equal((check.Question, sent.Count), ("Check every turn on the way, not only the end?", 0), "the first press changes it"); Equal(check.Press(SolveDraft.Stays, Send), null); Equal((check.Question, sent.Count), (null, 0));
        // A yes to what was not asked, or is no more, does nothing.
        Equal(check.Press(SolveDraft.Agrees + "strict", Send), CommitCheck.Moved); check.Press("strict", Send); Equal(check.Press(SolveDraft.Agrees + "net", Send), CommitCheck.Moved); host.Protection++; check.Step(host, host.Moment, 0, _ => null); Equal((check.Question, check.Press(SolveDraft.Agrees + "strict", Send), sent.Count), (null, CommitCheck.Moved, 0));
        check.Press(null, Send); Equal(check.Press(SolveDraft.Agrees + "strict", Send), null); Equal((sent.Single(), check.Question), ("{\"policy\":\"strict\",\"confirm\":true}", null)); Equal(check.Press(SolveDraft.Agrees + "strict", Send), CommitCheck.Moved); Equal(sent.Count, 1, "one yes sends twice");
        Equal(check.Press("net", Send), "Net is in force already"); Equal(check.Press("loose", Send), CommitCheck.NoSuch);
    }

    // ----- what it moves -----

    private static void AdrP2ModelTheRowsOfAnEffect()
    {
        HostWord word = HostWord.Read(K2P4Real("cut", "result"), (ulong)JsonNode.Parse(K2P4Real("cut", "result"))!["value"]!["id"]!)!; IReadOnlyList<EffectRow> rows = EffectRows.Of(word, null);
        Sequence(rows.Select(row => ("Orbit " + row.Orbit, (int)row.Moved)), word.Facts.Effects.Where(one => one.Moved > 0).Select(one => (one.Orbit, one.Moved)), "other orbits than the host's"); Check(rows.Count > 1 && rows.All(row => row.Home == null && !row.Locked), "a count that nobody told");
        // Before and after are the last look's, and an orbit that it does not tell has none.
        var facts = word.Facts with { Effects = new OrbitEffect[] { new("Orbit 6", 11, 0), new("Orbit 0", 1, 0), new("Orbit 9", 2, 0), new("All orbits", 0, 0) } }; rows = EffectRows.Of(word with { Facts = facts }, CommitLook.Read(K2SolvingLook, 7));
        Sequence(rows.Select(row => (row.Line, row.Home)), new (string, string?)[] { ("O06, locked: 11 pieces", "720 \u2192 709 of 720 home"), ("O00: 1 piece", "1,200 \u2192 1,192 of 1,200 home"), ("O09: 2 pieces", null) }); Equal(EffectRows.Of(null, null).Count, 0);
        // The counts that come later leave the choice, and another preview ends it.
        var effect = new EffectRows(); Equal(effect.Reason(CycleRow.Select, null), EffectRows.NoPreview); effect.Take("o1", 4, rows); Equal(effect.Reason(CycleRow.Select, null), EffectRows.NoOrbit); effect.Pick(0, _ => new[] { 1, 2 }); effect.Take("o1", 4, rows.Select(row => row with { Home = "x" }).ToArray()); Equal(effect.Chosen!.Orbit, 6); effect.Take("o1", 5, rows); Equal(effect.Chosen, null, "a choice of the preview before"); effect.Pick(1, _ => new[] { 1, 2 }); effect.Take("o2", 5, rows); Equal((effect.Chosen, effect.Follows), (null, false), "a choice of the solve before");
        // The stops that the row names. A row that is not what stands in the views has none of its own.
        RowStep Turn(string id) => new(id, RowStepKind.Turn, "+1", "+1", 1); var bracket = new RowStep("b", RowStepKind.Bracket, "", "", 7) { There = new[] { Turn("1"), Turn("2") }, Act = new[] { Turn("3"), Turn("4"), Turn("5") }, Back = new[] { Turn("6"), Turn("7") } };
        var row = new StepsRow(2, 4, new[] { Turn("0"), bracket, Turn("8") }, null); Equal(EffectRows.Bracket(row, 9), (3, 6)); Equal(EffectRows.Bracket(row, 5), null); var slider = new PairSlider(9, 9, true, 9);
        Sequence(new[] { "actual", "prepare", "macro", "cleanup", null }.Select(phase => EffectRows.End(phase, slider, (3, 6)).Stop), new int?[] { 0, 3, 6, 9, 9 }); Equal(EffectRows.End("macro", slider, null), (null, EffectRows.NoBracket)); Equal(EffectRows.End("actual", null, null), (null, EffectRows.NoPreview)); Equal(EffectRows.End("x", slider, null).Stop, null);
    }

    private static void AdrP2ModelCyclesAreWholeOrNone()
    {
        EffectRows Open(Dictionary<int, (int? From, int? To)> ways, int? steps = null, int pieces = 0)
        {
            var effect = new EffectRows(); effect.Take("o1", 4, new[] { new EffectRow(6, ways.Count) }); Equal(effect.Pick(0, orbit => { Equal(orbit, 6); return pieces > 0 ? Enumerable.Range(0, pieces).ToArray() : ways.Keys.ToArray(); }), null);
            for (int i = 0; i < (steps ?? 400) && effect.Follows; i++) effect.Step(piece => ways.TryGetValue(piece, out var way) ? way : null); return effect;
        }
        // Piece n stands on place 10 n: 1 to 2 to 3 and back, 4 and 5 change places, and 6 turns where it stands.
        var ways = new Dictionary<int, (int?, int?)> { [5] = (50, 40), [1] = (10, 20), [6] = (60, 60), [2] = (20, 30), [3] = (30, 10), [4] = (40, 50) }; EffectRows at = Open(ways);
        Sequence(at.Cycles.Select(cycle => string.Join(" ", cycle.Pieces) + " on " + string.Join(" ", cycle.Places)), new[] { "1 2 3 on 10 20 30", "4 5 on 40 50" }); string P(int piece) => PlaceNames.Piece(piece); string L(int place) => PlaceNames.Place(place);
        Equal(at.Line(0), $"1. {P(1)} \u2192 {P(2)} \u2192 {P(3)} \u2192 {P(1)}"); Equal(at.Run(CycleRow.Mode, "current"), null); Equal(at.Line(1), $"2. {P(4)} at {L(40)}, {P(5)} at {L(50)}"); at.Run(CycleRow.Mode, null); Equal(at.Shows, CycleShows.Operation); at.Run(CycleRow.Mode, "after"); Equal(at.Line(0), $"1. {P(3)} at {L(10)}, {P(1)} at {L(20)}, {P(2)} at {L(30)}");
        // A chosen cycle alone is marked; Esc goes one step out each time.
        Equal(at.Marked, null); Equal(at.Run(CycleRow.Select, "2"), null); Sequence(at.Marked!, new[] { 4, 5 }); Equal(at.Run(CycleRow.Select, null), EffectRows.NoCycle); Equal((at.Out(), at.Cycle, at.At), (true, -1, 0)); Equal((at.Out(), at.At, at.Out()), (true, -1, false));
        // While they are followed, and where one of them cannot be, no cycle is shown of a part of the orbit.
        at = Open(ways, 2); Equal((at.Follows, at.Cycles.Count), (true, 0)); Check(at.Reason(CycleRow.Select, null) != null, "a cycle is chosen of a part");
        foreach (var (what, piece, way) in new (string, int, (int?, int?)?)[] { ("off the lattice", 3, (30, null)), ("not told", 3, null), ("to a place that nothing leaves", 3, (30, 70)), ("two to one place", 1, (10, 30)), ("two on one place", 1, (20, 30)) })
        { var wrong = new Dictionary<int, (int?, int?)>(ways); if (way is { } other) wrong[piece] = other; else wrong[piece] = (null, null); at = Open(wrong); Equal((at.Cycles.Count, at.Why), (0, EffectRows.NotFollowed), what); }
        Equal(Open(new() { [6] = (10, 10), [1] = (10, 20), [2] = (20, 10) }).Why, EffectRows.NotFollowed, "one that turns where another stands"); Equal(Open(new() { [6] = (60, 60) }).Why, EffectRows.OnlyTurned);
        // Up to 240 are followed. More are counted in words, and nothing is asked for them.
        at = Open(ways, pieces: EffectRows.Most + 1); Equal((at.Follows, at.Cycles.Count, at.Why), (false, 0, "241 pieces move here; cycles are shown for up to 240"));
        // Eight to a page, and a long one is not written out.
        var many = Enumerable.Range(0, 240).ToDictionary(piece => piece, piece => ((int?)piece, (int?)(piece < 20 ? piece ^ 1 : piece == 239 ? 20 : piece + 1))); at = Open(many); Equal(at.Cycles.Count, 11); Check(at.Line(0).EndsWith("214 more", StringComparison.Ordinal), at.Line(0)); Equal((at.Run(CycleRow.Page, null), at.First), (null, 8)); Equal(at.Run(CycleRow.Page, null), EffectRows.NoPage); Equal((at.Run(CycleRow.Select, "1"), at.First), (null, 0), "the chosen cycle is not on the page");
        // The host's own answer for one piece.
        Equal((EffectRows.Goes(K2SolvingLook, 7, 512), EffectRows.Goes(K2SolvingLook, 7, 364), EffectRows.Goes(K2SolvingLook, 8, 512), EffectRows.Goes("no", 7, 512)), (((int?)512, (int?)null), null, null, null));
    }

    // ----- where the stops lie -----

    private static void AdrP2ModelAPressMeansTheNearestStop()
    {
        foreach (PartSize size in new PartSize[] { new(104, 104), new(230, 230), new(236, 44), new(112, 40) })
        {
            bool line = StopsShape.IsLine(size); Equal(line, size.Width > 200 && size.Height < 100 || size.Width == 112);
            foreach (int steps in new[] { 1, 2, 11, 12, 300, 2000 })
            {
                var slider = new PairSlider(steps, steps, steps > 1, steps); var form = new StopsShape(Stops.Ways(slider)); Equal(Stops.Form(slider), "stops." + steps);
                foreach (int stop in steps > 12 ? new[] { 0, 1, steps / 2, steps - 1, steps } : Enumerable.Range(0, steps + 1))
                { PartPoint at = form.Point(Stops.Point(slider, stop), size); Check(at.X >= 0 && at.X <= size.Width && at.Y >= 0 && at.Y <= size.Height, $"stop {stop} of {steps} lies outside {size}"); Equal(Stops.Meant(form, size, slider, at.X, at.Y, false), stop, $"{size}, {steps}"); PartPoint share = StopsShape.At(Stops.Share(slider, stop), size); Check(Math.Abs(share.X - at.X) + Math.Abs(share.Y - at.Y) < .01, "the grip stands beside its stop"); }
                // The middle is for the number and the flip. A drag goes on there.
                PartPoint hub = form.Point(StopsShape.Hub, size); Equal(Stops.Meant(form, size, slider, hub.X, hub.Y, false), null, $"{size}, {steps}"); Check(Stops.Meant(form, size, slider, hub.X, hub.Y, true) != null, "a drag ends in the middle"); PaneRect room = form.Room(size)[0]; Check(room.X >= 0 && room.Y >= 0 && room.X + room.Width <= size.Width && room.Y + room.Height <= size.Height && room.Width > 0 && room.Height > 0, "no room for the number");
            }
            // A scramble has its two ends, whatever is pressed, and its form does not tell how long it is.
            var ends = new PairSlider(1000, 1000, false, 1000); var two = new StopsShape(Stops.Ways(ends)); Equal((Stops.Form(ends), Stops.Point(ends, 0), Stops.Point(ends, 1000)), ("stops.1", "stop.0", "stop.1"), "a style's form has no other points");
            for (int i = 0; i <= 20; i++) { PartPoint at = StopsShape.At(i / 20d, size); Check(Stops.Meant(two, size, ends, at.X, at.Y, true) is 0 or 1000, "a stop between the ends of a scramble"); } PartPoint last = StopsShape.At(1, size); Equal(Stops.Meant(two, size, ends, last.X, last.Y, false), 1000);
        }
    }

    private static void AdrP2ModelTheSlidersWords()
    {
        var host = new AdrP2Host(); host.Hold(12); host.Step(3); string Says() { host.Dress(); return Stops.Number(host.Pair.Slider!.Value) + " " + Stops.Word(host.Pair.Slider!.Value, host.Pair.Sight, host.Pair.Flipped); }
        Equal(Says(), "12/12 After"); host.Pair.Move("5", AdrP2Key("Left")); Equal(Says(), "5/12 Turn 5"); host.Pair.Flip(true); Equal(Says(), "5/12 Before"); host.Pair.Flip(false); host.Pair.Move("start", AdrP2Key("Home")); Equal(Says(), "0/12 Before"); host.Pair.Flip(true); Equal(Says(), "0/12 After"); host.Pair.Flip(false);
        // The words are for what the views have.
        host.Pair.Move("end", AdrP2Key("End")); host.Takes = false; Equal(Says(), "12/12 Not shown yet"); host.Takes = true; host.Dress(); host.Stale(); host.Step(); Equal(Says(), "12/12 Out of date");
        // A wheel step is one stop, and a word of one turn has no number.
        host = new AdrP2Host(); host.Hold(1); host.Step(3); Equal(Says(), " After"); host = new AdrP2Host(); host.Hold(3); host.Step(3); host.Pair.Move(Stops.Wheel(false), UserEvent.Click("wheel")); Equal(Says(), "2/3 Turn 2"); host.Pair.Move(Stops.Wheel(true), UserEvent.Click("wheel")); Equal(Says(), "3/3 After");
    }
}
