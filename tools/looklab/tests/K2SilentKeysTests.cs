using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 (run 1, A-12 and A-13): a press that Local takes ends in a turn, in something to see or in one short sentence. The window is
// played here in its own order (Shell._Input): who gets the key, the seats, the window's rows, Local's cut slice, the raw view, the
// session. The rules are the shipped ones; that the shell asks them in this order is read from its source.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SilentKeysTests() => new (string, Action)[]
    {
        ("K2SilentNoKeyOfLocalIsWithoutAnAnswer", K2SilentNoKeyOfLocalIsWithoutAnAnswer),
        ("K2SilentEnterSaysWhatIsInTheWay", K2SilentEnterSaysWhatIsInTheWay),
        ("K2SilentDownSaysWhyNothingIsPreviewed", K2SilentDownSaysWhyNothingIsPreviewed),
        ("K2SilentASeatKeySaysWhyItTurnsNothing", K2SilentASeatKeySaysWhyItTurnsNothing),
        ("K2SilentARefusedPressGoesNoFurther", K2SilentARefusedPressGoesNoFurther),
        ("K2SilentARepeatNeitherSpeaksNorTurns", K2SilentARepeatNeitherSpeaksNorTurns),
        ("K2SilentOnlyTheCheckedTurnIsMade", K2SilentOnlyTheCheckedTurnIsMade),
        ("K2SilentTheFooterIsAPartOfItsView", K2SilentTheFooterIsAPartOfItsView),
        ("K2SilentTheShellAsksTheRules", K2SilentTheShellAsksTheRules),
    };

    private const int SilentCap = 57;
    private const ulong SilentAt = 5;
    private const double SilentAngle = 1.256637;

    // The key map of a solver's window with Jumble (ShellChrome: the shipped keys, ADR-D03's over them, without the samples' rows).
    private static Keymap SilentKeys()
    {
        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json"));
        foreach (string rows in new[] { "data/design/command-rows-d02.json", "data/design/command-rows-draft.json", "data/design/command-rows-d03.json" }) registry.AddRows(Read(rows));
        return Keymap.Parse(Read("data/design/keymap-d03.json"), registry, Keymap.Parse(Read("data/design/keymap.json"), registry)).Without(SampleRows.Has);
    }

    // What the session's own router binds everywhere. A key of these is answered by a receipt, a refused one too.
    private static HashSet<string> SilentSessionKeys()
    {
        string source = Repo("rust/c600-command/src/keys/keymap.rs");
        var chords = Regex.Matches(source, "BindingSpec::new\\(\\s*&\\[\"([^\"\\]]+)\"\\],\\s*Global").Select(m => Regex.Replace(m.Groups[1].Value, "'(.)'", l => "Key" + l.Groups[1].Value.ToUpperInvariant()));
        var twists = Regex.Matches(source, "\\(\"(Key[JKL])\", \\d+, \\d+\\)").SelectMany(m => new[] { m.Groups[1].Value, "Shift+" + m.Groups[1].Value });
        return chords.Concat(twists).Concat(new[] { "KeyQ", "KeyW", "KeyE", "KeyR" }).ToHashSet(StringComparer.Ordinal);
    }

    private static string? SilentCode(string key) => key switch
    {
        { Length: 1 } when char.IsLetter(key[0]) => "Key" + key, { Length: 1 } when char.IsDigit(key[0]) => "Digit" + key,
        "Apostrophe" => "Quote", "QuoteLeft" => "Backquote", "Up" or "Down" or "Left" or "Right" => "Arrow" + key, _ => key,
    };

    // One state of the window with Local chosen. Row: Local's cap has a row, so a turn can be previewed. Why: every row of the window
    // is refused now.
    private sealed class SilentWindow
    {
        public readonly CutSlice Slice = new();
        public readonly KeptChecks Kept = new(new ReleaseRecord(), SilentCap, (int)SilentAt);
        public readonly LiveSeatHold Seats = new();
        public SliceNow Now = new(Here: true, Local: true, Cap: SilentCap, Revision: SilentAt, Shown: true);
        public InputPlace Place = InputPlace.View;
        public string? Row = "a turn", Why;
        public readonly List<string> Said = new();
        public readonly List<int> Turns = new();
        private static readonly Keymap Keys = SilentKeys();
        private static readonly HashSet<string> Session = SilentSessionKeys();
        private static readonly SeatKeys Entries = JTurnSeats();

        public static IEnumerable<string> All() => Keys.Bindings.Where(b => b.Context is Keymap.Global or "local-view").Select(b => b.Key)
            .Concat(Entries.Held.Select(h => h.Key)).Concat(Entries.Retained.Select(r => r.Key))
            .Concat(new[] { "Enter", "Down", "Up", "Shift+Up", "Shift+Down", "Backslash", "Home", "End", "PageUp", "PageDown", "J", "K", "L", "Shift+J", "Shift+K", "Shift+L" }).Distinct();

        // The key goes down and comes up. What came of it: "" is silence.
        public string Press(string name) { string down = Key(name, true), up = Key(name, false); return down.Length > 0 ? down : up; }

        public string Key(string name, bool pressed, bool echo = false)
        {
            int at = name.LastIndexOf('+') + 1; string bare = name[at..]; string? code = SilentCode(bare);
            bool shift = name.Contains("Shift+", StringComparison.Ordinal), other = name.Contains("Ctrl+", StringComparison.Ordinal) || name.Contains("Alt+", StringComparison.Ordinal);
            // A field, the editor and a dialog keep the keys that they have.
            if (InputRoutes.Of(Place, new KeyAsk(InputRoutes.Single(name), bare == "Enter")).To != InputTo.Window) return "the text";
            Binding? row = Keys.Resolve(name, new[] { "local-view", Keymap.Global });
            SeatResult seat = Seats.Key(Entries, LiveSeatHold.NormalizeKey(code, bare), pressed, echo, other, Now.Jumble && Place == InputPlace.View, NoTurn, shift, row != null);
            switch (seat.Act)
            {
                case SeatAct.Refuse: return Say(seat.Words!);
                case SeatAct.Commit: Turns.Add(seat.Item); return "a turn";
                case SeatAct.PlainRelease: return LiveSeatHold.RunsAlone(row?.Command) ? "its row" : Say(NoTurn ?? LiveSeatHold.Alone(Entries, seat.PlainKey!));
                case SeatAct.Consume: return "";
            }
            // ADR round, P1: Enter is the row of steps' where Local has no turn on its way (ShellChrome.StepKey), and so is the plus. Nothing is in the row here.
            if (row?.Command == PreviewWords.CommitRow && name == "Enter") { if (SliceKeys.HasEnter(Slice, Now, false)) row = null; else return !pressed || echo || !Now.Here ? "" : Now.Preview ? "its row" : Say(StepsModel.Nothing); }
            if (row?.Command == StepsModel.KeepRow) return !pressed || echo ? "" : Say(StepsModel.NoLoose);
            string chord = (name.Contains("Ctrl+", StringComparison.Ordinal) ? "Ctrl+" : "") + (shift ? "Shift+" : "") + (name.Contains("Alt+", StringComparison.Ordinal) ? "Alt+" : "") + code;
            if (row != null && !KeyMapModel.IsTwist(row.Command) && SessionRows.ChromeTakes(row.Command, Why, true, false, chord)) return pressed ? "its row" : "";
            var (act, words) = SliceKeys.Of(Slice, Now, code, pressed, echo, shift, other);
            switch (act)
            {
                case SliceAct.Say: return Say(words!);
                case SliceAct.Quiet: return "";
                case SliceAct.ItemUp or SliceAct.ItemDown: Slice.StepItem(act == SliceAct.ItemUp ? 1 : -1); return "the item";
                case SliceAct.Split: Slice.HoldSplit(); return "the split";
                case SliceAct.Join: Slice.ReleaseSplit(); return "";
                case SliceAct.Commit: if (Slice.TakeReady(Now.Cap, Now.Revision) is not { } offer) return Say(SliceKeys.Moved); Turns.Add(offer.Item); return "a turn";
                case SliceAct.Hold:
                    if (Row != null) Slice.Press(SilentCap, Slice.Item == 0 ? 0 : SilentAngle); else Slice.Press(SilentCap, null, Now.Bar, Now.Bar == Slice.Bar(CapClass.Blocked) && Slice.Item != 0);
                    return SliceKeys.Held(Slice, SilentCap) is { } none ? Say(none) : Slice.Previewing != null ? "the ghost" : "";
                case SliceAct.LetGo:
                    if (Slice.Release() is not { } turn) return "";
                    if (!Now.Named) return Say("Name the slice's cap for its twist check.");
                    Slice.Check(SilentAt, Kept.Release(turn.Item), 100, JTurnMoment().Revision()); return "a check";
            }
            // ShellRaw.Follow: its clip keys act in the raw view alone.
            if (!shift && !other && Now.Cap != null && (code is "Home" or "End" || code is "PageUp" or "PageDown" && Now.Raw)) return pressed ? "the raw view" : "";
            return pressed && Session.Contains(chord) ? "a receipt" : "";
        }

        private string? NoTurn => Now.Record ? LiveSeatHold.Record : Now.Preview ? LiveSeatHold.Preview : Now.Named ? null : LiveSeatHold.NoCap;
        private string Say(string words) { Said.Add(words); return words; }

        public SilentWindow LetGo(int item, Func<LetGo, SliceAnswer>? answer = null)
        {
            Slice.StepItem(item - Slice.Item); Slice.Press(SilentCap, SilentAngle); Slice.Release(); Slice.Check(SilentAt, Kept.Release(item), 100, JTurnMoment().Revision());
            if (answer != null) Slice.Judge(SilentCap, SilentAt, Kept, answer);
            return this;
        }
    }

    private static readonly (string Name, Func<SilentWindow> Make)[] SilentStates =
    {
        ("nothing asked", () => new()),
        ("item 0", () => { var w = new SilentWindow(); w.Slice.StepItem(-1); return w; }),
        ("no cap named", () => { var w = new SilentWindow(); w.Now = w.Now with { Named = false }; return w; }),
        ("Down held", () => { var w = new SilentWindow(); w.Slice.Press(SilentCap, SilentAngle); return w; }),
        ("check running", () => new SilentWindow().LetGo(17)),
        ("turn refused", () => new SilentWindow().LetGo(17, _ => BarredAnswer(SilentCap, 17))),
        ("turn clear", () => new SilentWindow().LetGo(17, _ => ClearAnswer(SilentCap, 17))),
        ("turn clear, not in the line yet", () => { var w = new SilentWindow().LetGo(17, _ => ClearAnswer(SilentCap, 17)); w.Now = w.Now with { Shown = false }; return w; }),
        ("cap blocked", () => { var w = new SilentWindow { Row = null }; w.Now = w.Now with { Bar = w.Slice.Bar(CapClass.Blocked) }; return w; }),
        ("cap not known yet", () => { var w = new SilentWindow { Row = null }; w.Now = w.Now with { Bar = w.Slice.Bar(CapClass.Pending) }; return w; }),
        ("Jumble off", () => { var w = new SilentWindow { Row = null }; w.Now = w.Now with { Jumble = false, Named = false }; return w; }),
        ("raw view", () => { var w = new SilentWindow(); w.Now = w.Now with { Raw = true }; return w; }),
        ("no cap drawn", () => { var w = new SilentWindow { Row = null }; w.Now = w.Now with { Cap = null, Named = false }; return w; }),
        ("a preview waits", () => { var w = new SilentWindow(); w.Now = w.Now with { Preview = true }; return w; }),
        ("the record stands", () => { var w = new SilentWindow().LetGo(17, _ => ClearAnswer(SilentCap, 17)); w.Now = w.Now with { Record = true }; return w; }),
        ("a field has the keyboard", () => new() { Place = InputPlace.Field }),
    };

    // The table of the rule: each key that the key map leads to Local, in each state. What stays silent is named here with its owner.
    private static void K2SilentNoKeyOfLocalIsWithoutAnAnswer()
    {
        var silent = new SortedDictionary<string, List<string>>(StringComparer.Ordinal);
        foreach (string key in SilentWindow.All()) foreach (var (state, make) in SilentStates)
            if (make().Press(key).Length == 0) { if (!silent.TryGetValue(key, out var states)) silent[key] = states = new(); states.Add(state); }
        // D02/ShellRaw.cs: the clip's keys say nothing while no raw view is on, and none of its keys does while no cap is drawn.
        string[] raw = SilentStates.Select(s => s.Name).Where(s => s is not ("raw view" or "a field has the keyboard")).ToArray();
        // With Jumble off the second keys of a seat are no keys of the key map (ShellChrome.FollowPuzzle), nor are Z, X, C and S.
        string[] seats = JTurnSeats().Retained.Where(r => r.Key is not ("Minus" or "Equal")).Select(r => r.Key).Concat(JTurnSeats().Held.Select(h => h.Key)).ToArray();
        foreach (var (key, states) in silent)
        {
            string[] known = key is "PageUp" or "PageDown" ? raw : key is "Home" or "End" ? new[] { "no cap drawn" } : seats.Contains(key) ? new[] { "Jumble off" } : Array.Empty<string>();
            Sequence(states, known, $"{key} does nothing and says nothing: {string.Join(", ", states)}");
        }
        // C and X have their rows there: the chosen place goes into the block, or is locked (ADR-D03.30).
        Sequence(silent.Keys, seats.Except(new[] { "C", "X" }).Concat(new[] { "Home", "End", "PageUp", "PageDown" }).OrderBy(k => k, StringComparer.Ordinal), "the silent keys that belong to others");
        // Receipts.cs, SessionRows.ChromeTakes: a key whose row the window refuses goes to the session, which has no such key.
        var refused = SilentWindow.All().Where(key => new SilentWindow { Why = "not now" }.Press(key).Length == 0).Except(new[] { "PageUp", "PageDown" }).ToArray();
        Sequence(refused.OrderBy(k => k, StringComparer.Ordinal), SilentRefusedRows, "a refused row's key without words: " + string.Join(" ", refused));
    }

    private static readonly string[] SilentRefusedRows = "0 1 2 3 4 5 A Alt+N B Ctrl+K F F1 F2 F3 F6 G H M N Shift+C Shift+Enter Shift+N Shift+Slash Shift+V Shift+X Space U V Y".Split(' ');

    private static void K2SilentEnterSaysWhatIsInTheWay()
    {
        string Of(string state) { var w = SilentStates.First(s => s.Name == state).Make(); string said = w.Press("Enter"); Equal(w.Turns.Count, state == "turn clear" ? 1 : 0, state); return said; }
        Equal(Of("Down held"), "Let go of Down first. Its turn is checked then.");
        Equal(Of("check running"), "C58(0adcb) 72° is still being checked: press Enter once Local's line says that it is clear.");
        Equal(Of("turn refused"), "C58(0adcb) 72° cannot turn: 1 piece crosses the cut.");
        Equal(Of("turn clear"), "a turn");
        Equal(Of("turn clear, not in the line yet"), "C58(0adcb) 72° is clear now: press Enter again.");
        Equal(Of("nothing asked"), "No turn is ready: hold Down to see C58(ad)(bc), and let go to have it checked.");
        Equal(Of("item 0"), SliceKeys.ItemZero); Equal(Of("no cap named"), SliceKeys.NotNamed); Equal(Of("Jumble off"), StepsModel.Nothing);
        Equal(Of("raw view"), SliceKeys.RawView); Equal(Of("no cap drawn"), SliceKeys.NoCap); Equal(Of("a preview waits"), "its row", "the preview that waits is made"); Equal(Of("the record stands"), SliceKeys.RecordStands);
        Equal(Of("cap blocked"), "Cap C58: blocked, so no turn preview · press Down to see which pieces cross the cut");
        // A refusal of another state or another cap is no answer any more.
        var w = SilentStates.First(s => s.Name == "turn refused").Make(); w.Now = w.Now with { Revision = SilentAt + 1 }; Check(w.Press("Enter").StartsWith("No turn is ready", StringComparison.Ordinal), "an old refusal is told");
        // With Global chosen Enter is Local's only while a turn is on its way there, and a control of a panel keeps it.
        w = new SilentWindow(); w.Now = w.Now with { Local = false }; Equal(w.Press("Enter"), StepsModel.Nothing);
        foreach (string busy in new[] { "Down held", "check running", "turn refused" }) { w = SilentStates.First(s => s.Name == busy).Make(); w.Now = w.Now with { Local = false }; Check(w.Press("Enter").Length > 0, busy); }
        // A button of Local's footer that has the focus is pressed by Enter, unless a turn is clear.
        foreach (var (state, make) in SilentStates.Where(s => s.Name != "a field has the keyboard")) { w = make(); w.Now = w.Now with { Button = true }; Equal(SliceKeys.Of(w.Slice, w.Now, "Enter", true, false, false, false).Act, state == "turn clear" ? SliceAct.Commit : SliceAct.Pass, state); }
        w = SilentStates.First(s => s.Name == "turn clear").Make(); w.Now = w.Now with { Here = false }; Equal(w.Press("Enter"), ""); Equal(w.Turns.Count, 0);
    }

    private static void K2SilentDownSaysWhyNothingIsPreviewed()
    {
        string Of(string state, string key = "Down") => SilentStates.First(s => s.Name == state).Make().Press(key);
        Equal(Of("nothing asked"), "the ghost"); Equal(Of("item 0"), SliceKeys.ItemZero); Equal(Of("Jumble off"), SliceKeys.JumbleOff); Equal(Of("raw view"), SliceKeys.RawView); Equal(Of("no cap drawn"), SliceKeys.NoCap);
        Equal(Of("cap not known yet"), "Cap C58: no turn preview; whether pieces cross the cut is " + LiveJumble.NotYet);
        // A blocked cap answers when the key comes up, with the pieces in the way.
        Equal(Of("cap blocked"), "a check");
        // The item stays while its turn is held, and says so.
        Equal(Of("Down held", "Shift+Up"), SliceKeys.LetGoFirst); Equal(Of("Jumble off", "Shift+Up"), SliceKeys.JumbleOff);
        var hidden = new SilentWindow(); hidden.Now = hidden.Now with { Hidden = true }; foreach (string key in new[] { "Down", "Shift+Down", "Backslash" }) Equal(hidden.Press(key), SliceKeys.Hidden);
        // A cap whose row was not read at this state.
        var slice = new CutSlice(); slice.Press(SilentCap, null, "Turn preview unavailable at this revision."); Equal(SliceKeys.Held(slice, SilentCap), "Turn preview unavailable at this revision.");
        // A check that ends without a verdict although nothing moved; when the solver has gone on, nothing is said.
        var window = new SilentWindow().LetGo(17); LetGo asked = window.Slice.Checking!; window.Slice.Judge(SilentCap, SilentAt, window.Kept, _ => SliceAnswer.Gone);
        Equal(SliceKeys.Ended(window.Slice, asked, SilentCap, SilentAt), "C58(0adcb) 72° was not checked: hold Down again."); Equal(SliceKeys.Ended(window.Slice, asked, SilentCap, SilentAt + 1), null);
        foreach (string judged in new[] { "turn clear", "turn refused" }) Equal(SliceKeys.Ended(SilentStates.First(s => s.Name == judged).Make().Slice, asked, SilentCap, SilentAt), null, judged);
    }

    private static void K2SilentASeatKeySaysWhyItTurnsNothing()
    {
        string With(string state, string key, string seat = "X") { var w = SilentStates.First(s => s.Name == state).Make(); w.Key(seat, true); string said = w.Key(key, true); Equal(w.Turns.Count, said == "a turn" ? 1 : 0, state); return said; }
        const string seconds = "I ; ' , . / [ ] - = `";
        Equal(With("nothing asked", "I"), "a turn");
        // Run 1: J is the grip's key and no second key of a seat.
        Equal(With("nothing asked", "J"), "X+J is no turn. Seat 2's second keys: " + seconds); Equal(With("nothing asked", "Shift+J"), "X+J is no turn. Seat 2's second keys: " + seconds);
        Equal(With("nothing asked", "Shift+I"), "Press X+I without Shift."); Equal(With("nothing asked", "C"), "X and C are both seat keys: hold only one.");
        Equal(With("no cap named", "I"), LiveSeatHold.NoCap); Equal(With("a preview waits", "Semicolon"), LiveSeatHold.Preview); Equal(With("the record stands", "Minus"), LiveSeatHold.Record);
        // Alone, before its seat, and after the hold ended under it.
        Equal(new SilentWindow().Press("X"), "X is a seat key: hold it and press a second key, " + seconds);
        // No lock and no block comes from a seat key that was let go, whatever row it has in a view.
        Equal((LiveSeatHold.RunsAlone("protection.position.protect"), LiveSeatHold.RunsAlone("block.add_current"), LiveSeatHold.RunsAlone("view.focus"), LiveSeatHold.RunsAlone(null)), (false, false, true, false));
        Equal(new SilentWindow().Press("Semicolon"), "; turns only while a seat key is held: Z, X, C, S.");
        var ended = new SilentWindow(); ended.Key("X", true); ended.Seats.Cancel(); Equal(ended.Key("I", true), "The hold of X has ended: press X again, then I.");
        // Every pair of a seat and a key that types.
        foreach (SeatEntry seat in JTurnSeats().Held) foreach (string key in KeyMapModel.Rows.SelectMany(r => r).Select(k => k.Key).Where(k => k.Length == 1 && char.IsLetter(k[0]) || JTurnSeats().Retained.Any(r => r.Key == k)))
            if (key != seat.Key) Check(With("nothing asked", key, seat.Key).Length > 0, seat.Key + "+" + key);
    }

    private static void K2SilentARefusedPressGoesNoFurther()
    {
        // J with a seat held went on to the session, as a turn of the grip's cap that nobody asked for. Neither it nor its release does now.
        var hold = new LiveSeatHold(); var seats = JTurnSeats(); hold.Key(seats, "X", true, false, false, true);
        Equal(hold.Key(seats, "J", true, false, false, true).Act, SeatAct.Refuse); Equal(hold.Key(seats, "J", false, false, false, true).Act, SeatAct.Consume);
        Check(hold.Active, "the refusal ends the hold"); Equal(hold.Key(seats, "I", true, false, false, true).Item, 59, "the right key after the wrong one");
        Equal(hold.Key(seats, "X", false, false, false, true).Act, SeatAct.Consume, "the seat's row runs after a second key");
        // The same after a refusal alone: X's own row does not run either.
        hold = new(); hold.Key(seats, "X", true, false, false, true, LiveSeatHold.NoCap); Equal(hold.Key(seats, "I", true, false, false, true, LiveSeatHold.NoCap).Words, LiveSeatHold.NoCap);
        Equal(hold.Key(seats, "I", false, false, false, true).Act, SeatAct.Consume); Equal(hold.Key(seats, "X", false, false, false, true).Act, SeatAct.Consume);
        // A release that a field took: the same key says it again when it goes down anew, and it is not taken for a repeat.
        hold = new(); hold.Key(seats, "I", true, false, false, true); Equal(hold.Key(seats, "I", true, true, false, true).Act, SeatAct.Consume); Equal(hold.Key(seats, "I", true, false, false, true).Act, SeatAct.Refuse, "a lost release makes the key silent");
        // Two seat keys: neither is held then, so a third key cannot turn the wrong seat.
        hold = new(); hold.Key(seats, "X", true, false, false, true); hold.Key(seats, "C", true, false, false, true); Check(!hold.Active, "one of two seats is held"); Equal(hold.Key(seats, "I", true, false, false, true).Act, SeatAct.Refuse);
        // A key with Ctrl, Esc, a digit and the arrows are no keys of a seat: they end the hold and do what they do. A bound key is its row's.
        foreach (var (key, ctrl) in new[] { ("Z", true), (null, false), ("Escape", false) }) { hold = new(); hold.Key(seats, "X", true, false, false, true); Equal(hold.Key(seats, key, true, false, ctrl, true).Act, SeatAct.Pass); Check(!hold.Active, "the hold goes on"); }
        Equal(new LiveSeatHold().Key(seats, "I", true, false, false, true, bound: true).Act, SeatAct.Pass, "a key that the solver bound");
        // Where the seats do not stand (another puzzle, a field), nothing of this is asked.
        foreach (string key in new[] { "X", "I", "J" }) Equal(new LiveSeatHold().Key(seats, key, true, false, false, false).Act, SeatAct.Pass);
        // Enter that makes no turn is Local's to its end: the session's router does not hear it.
        foreach (var (state, make) in SilentStates.Where(s => s.Name != "a field has the keyboard")) { var w = make(); Check(SliceKeys.Of(w.Slice, w.Now, "Enter", true, false, false, false).Act is SliceAct.Say or SliceAct.Commit, state); }
    }

    private static void K2SilentARepeatNeitherSpeaksNorTurns()
    {
        foreach (var (state, make) in SilentStates) foreach (string key in new[] { "Enter", "Down", "Backslash", "X", "I", "J" })
        {
            var w = make(); w.Key(key, true); int said = w.Said.Count, turns = w.Turns.Count;
            // The check ends in a yes while the key is still down: that is no press for the turn.
            if (w.Slice.Checking is { } turn) w.Slice.Judge(SilentCap, SilentAt, w.Kept, _ => ClearAnswer(SilentCap, turn.Twist.Item));
            for (int i = 0; i < 3; i++) if (key != "J") w.Key(key, true, echo: true);
            Equal((w.Said.Count, w.Turns.Count), (said, turns), key + ": " + state);
        }
        foreach (string second in new[] { "I", "J" })
        {
            var held = new SilentWindow(); held.Key("X", true); held.Key(second, true); int said = held.Said.Count, turns = held.Turns.Count; for (int i = 0; i < 3; i++) held.Key(second, true, echo: true);
            Equal((held.Said.Count, held.Turns.Count), (said, turns), "X+" + second);
        }
        // One press is one turn, and the next press finds none.
        var clear = new SilentWindow().LetGo(17, _ => ClearAnswer(SilentCap, 17)); Equal(clear.Press("Enter"), "a turn"); Check(clear.Press("Enter").StartsWith("No turn is ready", StringComparison.Ordinal), "a second Enter"); Sequence(clear.Turns, new[] { 17 });
    }

    private static void K2SilentOnlyTheCheckedTurnIsMade()
    {
        SilentWindow Clear() => new SilentWindow().LetGo(17, _ => ClearAnswer(SilentCap, 17));
        foreach (var (what, change) in new (string, Action<SilentWindow>)[]
        {
            ("another cap", w => w.Now = w.Now with { Cap = 58 }), ("another state", w => w.Now = w.Now with { Revision = SilentAt + 1 }), ("another item", w => w.Press("Shift+Up")),
            ("other locks", w => w.Slice.Retire()), ("a new preview", w => w.Key("Down", true)), ("another solve", w => w.Slice.Forget()),
        })
        {
            var w = Clear(); change(w); Check(w.Press("Enter").Length > 0, what + " says nothing"); Equal(w.Turns.Count, 0, what);
        }
        // The turn is the one that the line names, whatever item is chosen for the next.
        var late = new SilentWindow().LetGo(17); late.Press("Shift+Up"); late.Slice.Judge(SilentCap, SilentAt, late.Kept, turn => ClearAnswer(SilentCap, turn.Twist.Item));
        Check(late.Slice.Line(SilentCap, false).Contains("clear: C58(0adcb) 72° (Enter)", StringComparison.Ordinal), "the line"); late.Press("Enter"); Sequence(late.Turns, new[] { 17 });
    }

    // A-13 was read as a click on Local's footer that did not choose Local. The footer lies in the frame that the click is asked of.
    private static void K2SilentTheFooterIsAPartOfItsView()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), input = Repo(K2P4Shell + "Shell.Input.cs");
        Check(Read("app/Chrome/Ui/FrameOver.cs").Contains("|| !view.GetGlobalRect().HasPoint(at)) continue;", StringComparison.Ordinal), "a view is not its whole frame");
        K2P4InOrder(frame, "the footer stands in the view's frame", "public ViewFrame(string name, TokenSet tokens)", "AddChild(column);", "Place = new RoundPlace(Slot); column.Add(Place, main: true);", "column.Add(footer, footer.NaturalHeight", "lines.AddChild(Readouts);");
        K2P4InOrder(Read("app/Chrome/Ui/PointerGate.cs"), "a press in a view's frame chooses it", "private bool Press(InputEventMouseButton down, string? drawn)", "frame.OwnerAt(down.Position);", "if (owner.On == PressOn.View) frame.Choose(owner.View!.ViewName);"); Check(input.Contains("new PointerGate(frame, _routes, Views)", StringComparison.Ordinal), "the window has no gate");
    }

    private static void K2SilentTheShellAsksTheRules()
    {
        string slice = Repo(K2P4Shell + "D02/ShellSlice.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), shell = Repo(K2P4Shell + "Shell.cs");
        string follow = slice.Split("public static bool Follow(")[1].Split("private static SliceNow Now(")[0];
        K2P4InOrder(follow, "Local's key", "SliceKeys.Of(Model, Now(revision), code, key.Pressed, key.Echo,", "if (words != null) Tell(words);", "return true;", "if (key.Echo) return true;", "CommitReady(UserEvent.Key(\"Enter\"), KeyChord.Code(key.PhysicalKeycode));", "SliceKeys.Held(Model, cap)");
        Equal(follow.Split("CommitReady(").Length, 2, "a second way from a key to the turn");
        K2P4InOrder(slice, "an offer that is gone", "public static bool CommitReady(", "Tell(ShellRaw.On ? SliceKeys.RawView : SliceKeys.Moved);", "return false;", "send(code, new MenuTurn(offer.Cap, offer.Item, offer.LayerRevision, asked));");
        K2P4InOrder(chrome, "what the slice knows of the window", "ShellSlice.Window = () => new SliceNow(", "Routes.Views.Chosen == ViewChoice.Local", "GuiGetFocusOwner() is BaseButton", "ShellSlice.Say = words => Frame.SayIn(Frame.Local, words, true);");
        string take = K2P4Body(chrome, "private bool TakeSeatKey(InputEventKey key)\n    {");
        K2P4InOrder(take, "a seat's key", "SeatsHere(), CanUseSeat(), key.ShiftPressed, RowOf(key) != null,", "case SeatAct.PlainRelease:", "LiveSeatHold.Alone(_seatKeys, result.PlainKey)", "case SeatAct.Refuse:", "Frame.SayKey(result.Words!, true);", "return true;");
        // A pending preview takes its own keys first, and the seats answer for the rest.
        K2P4InOrder(K2P4Body(chrome, "internal bool TakePreviewKey(InputEventKey key)\n    {"), "the keys while a preview waits", "if (_preview is not { Holds: true } && TakeSeatKey(key)) return true;", "if (Frame.PreviewKey(name, PreviewRow) == null && TakeSeatKey(key)) return true;", "_previewKeys.Add(key.PhysicalKeycode, binding);");
        K2P4InOrder(K2P4Body(shell, "public override void _Input(InputEvent @event)\n    {"), "the order of the window", "_chrome?.TakePreviewKey(previewKey) == true", "else if (!chrome.Takes(turn))", "if (Sliced(turn)) GetViewport().SetInputAsHandled(); else if (!button || !turn.Pressed) Turn(turn, qpc);");
    }
}
