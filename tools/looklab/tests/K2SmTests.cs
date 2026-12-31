using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2's packages SM-07 (the choice of the puzzle on the question of a new solve) and SM-12 (the table of sound events). The
// window's own wiring is read from its source, because the lab does not build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SmTests() => new (string, Action)[]
    {
        ("SM07_choice_before_write", SM07_choice_before_write),
        ("SM07TheTextsAreAskedAboutAfterThePuzzle", SM07TheTextsAreAskedAboutAfterThePuzzle),
        ("SM07AnEarlierCardChoosesNothing", SM07AnEarlierCardChoosesNothing),
        ("SM07TheBodiesAreThePinnedModels", SM07TheBodiesAreThePinnedModels),
        ("SM07ABodyStandsStillWithoutItsData", SM07ABodyStandsStillWithoutItsData),
        ("SM07TheWindowOnlyTurnsAPicture", SM07TheWindowOnlyTurnsAPicture),
        ("SM12_cue_matrix", SM12_cue_matrix),
        ("SM12OneStepMakesOneSound", SM12OneStepMakesOneSound),
        ("SM12TurnsInARowGrowSofter", SM12TurnsInARowGrowSofter),
        ("SM12AResultMakesNoSoundOfItsOwn", SM12AResultMakesNoSoundOfItsOwn),
        ("SM12NothingSoundsTwice", SM12NothingSoundsTwice),
        ("SM12TheSettingsComeBack", SM12TheSettingsComeBack),
        ("SM12ABadTableIsRefused", SM12ABadTableIsRefused),
        ("SM12TheWindowFeedsWhatItKnows", SM12TheWindowFeedsWhatItKnows),
    };

    private static readonly string SmMenu = "research/jumbling/fixtures/wj-I_a.json";
    private static PuzzleChoice SmChoice()
    {
        PuzzleChoice choice = PuzzleChoice.Load(Path.Combine(Root, "assets"), Path.Combine(Root, SmMenu), out string? why);
        Equal(why, null, "the bodies do not read"); return choice;
    }
    // The card as the window joins it: the choice of the bodies goes into the question that stands.
    private static PuzzleChoice SmCard(SessionLifecycle life)
    {
        PuzzleChoice choice = SmChoice(); choice.Begin(life.Question!.Puzzle!);
        choice.Changed += () => { if (life.Question is { Puzzle: not null } asks) life.Choose(asks, choice.Chosen.Puzzle); };
        return choice;
    }

    // A new solve asks which puzzle before anything is written. The bodies only choose: nothing goes to the host until the
    // question's own button is pressed, a question that is left leaves nothing, and the solve that is made has the chosen puzzle.
    private static void SM07_choice_before_write()
    {
        const double degree = Math.PI / 180;
        foreach (var (chosen, line) in new[] { (SessionLifecycle.Jumbling, "Puzzle: Jumbling"), (SessionLifecycle.Standard, "Puzzle: Standard") })
            foreach (bool pointer in new[] { true, false })
            {
                (K2P2Host host, SessionLifecycle life) = K2P2Open(); OpenSolve before = life.Open;
                Equal(life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked)); SolveQuestion asks = life.Question!;
                Equal((asks.Puzzle, asks.Row, host.Rows.Count), (SessionLifecycle.Standard, SessionLifecycle.New, 0), "a new solve does not ask for its puzzle first"); Sequence(asks.Lines, new[] { "Puzzle: Standard", K2FaultsKept(life) }); Sequence(asks.Answers, new[] { "Confirm", "Cancel" });
                PuzzleChoice card = SmCard(life);
                // Both bodies are nudged, and the one that is chosen last. Only the pictures turn.
                foreach (PuzzleBody body in card.Bodies.OrderBy(body => body.Puzzle == chosen))
                {
                    if (pointer) { card.Turn(body, 74 * degree); card.Settle(body); } else card.Step(body, 1);
                    Equal((life.Question!.Puzzle, card.Chosen.Puzzle), (body.Puzzle, body.Puzzle), "a nudge does not choose its body");
                }
                Sequence(life.Question!.Lines, new[] { line, K2FaultsKept(life) }, "the question does not say the choice"); Equal((host.Rows.Count, life.Open), (0, before), "the choice reaches the host before the confirmation");
                // Leaving it leaves nothing, and its button is dead.
                life.Decline(); Equal((life.Question, host.Rows.Count, life.Open), (null, 0, before), "a cancelled choice leaves something"); Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed));
                // The next question begins with Standard again; its own press makes the solve, once.
                life.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")); Equal(life.Question!.Puzzle, SessionLifecycle.Standard, "a cancelled choice is remembered"); card = SmCard(life); card.Choose(card.Bodies.Single(body => body.Puzzle == chosen));
                foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette") }) Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, other).End, SolveEnd.Refused, "the choice is confirmed by " + other);
                Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Switched)); Equal((host.Rows.Count, host.Arg("puzzle"), host.Arg("confirm"), life.Open.Puzzle), (1, chosen, "True", chosen), "the solve has another puzzle than the chosen one");
                Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, "one press makes two solves"); Equal(host.Rows.Count, 1);
                // A solve that is resumed keeps the puzzle that it was made with, and nobody asks for one.
                string made = life.Open.Folder!; Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\other", K2P2Press).End, SolveEnd.Switched); Equal(life.Run(SessionLifecycle.Resume, made, K2P2Press).End, SolveEnd.Switched); Equal((host.Arg("puzzle"), life.Open.Puzzle, life.Question), (null, chosen, null), "a resumed solve has another puzzle");
            }
        // A puzzle that the solver named with the row is the one that the card begins with, and can still be changed there.
        (K2P2Host named, SessionLifecycle typed) = K2P2Open(); typed.Run(SessionLifecycle.New, "Jumble-On", UserEvent.Click("command palette")); Equal((typed.Question!.Puzzle, SmCard(typed).Chosen.Puzzle), (SessionLifecycle.Jumbling, SessionLifecycle.Jumbling));
        typed.Choose(typed.Question, SessionLifecycle.Standard); typed.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press); Equal(named.Arg("puzzle"), SessionLifecycle.Standard);
        // No other row asks for a puzzle. A practice copy without losses opens directly (B-42), and a measured run answers as before.
        (K2P2Host host2, SessionLifecycle life2) = K2P2Open();
        Equal(life2.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal((life2.Question!.Puzzle, life2.Choose(life2.Question, SessionLifecycle.Jumbling)), (null, null), "reset asks for a puzzle");
        life2.Decline();
        Equal(life2.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Key("Enter")).End, SolveEnd.Switched); Equal((life2.Run(SessionLifecycle.New, null, K2P2Press), life2.Question), (new SolveCall(SolveEnd.Refused, SessionLifecycle.InPractice), null)); Equal(host2.Rows.Count, 1);
        var measured = new SessionLifecycle(new K2P2Host(), @"C:\menu.json"); measured.Begins(true, @"C:\run"); Equal((measured.Run(SessionLifecycle.New, null, K2P2Press), measured.Question), (new SolveCall(SolveEnd.Refused, SessionLifecycle.MeasuredRun), null));
    }

    // The puzzle is asked for first, also over unsaved texts. The question about these comes after it, with the choice in it, and
    // only its yes makes the solve. What stops a switch at once still does.
    private static void SM07TheTextsAreAskedAboutAfterThePuzzle()
    {
        var window = new K2P2Window(); (K2P2Host host, SessionLifecycle life, K2P3Host docs) = (window.Host, window.Life, window.Docs); string id = window.Text("let a = 1;");
        Equal(window.Asks(SessionLifecycle.New, null), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Puzzle, life.Question.Texts.Count), (SessionLifecycle.Standard, 0), "the texts are asked about before the puzzle");
        life.Choose(life.Question, SessionLifecycle.Jumbling); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Puzzle, host.Rows.Count, window.Closes), (null, 0, 0), "the solve is made over an unsaved text"); Sequence(life.Question.Lines, new[] { "Puzzle: Jumbling", K2FaultsKept(life) }); Sequence(window.Named, new[] { (id, (string?)"let a = 1;") });
        Equal(life.Choose(life.Question, SessionLifecycle.Standard), null, "the puzzle changes under the texts"); Equal(window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Switched)); Equal((host.Rows.Count, host.Arg("puzzle"), window.Closes), (1, SessionLifecycle.Jumbling, 1));
        // Leaving the second question keeps the text and the solve.
        window = new K2P2Window(); window.Text("let a = 1;"); window.Asks(SessionLifecycle.New, null); window.Yes(SessionLifecycle.New); window.Life.Decline(); Equal((window.Host.Rows.Count, window.Closes, window.Docs.Texts, window.Life.Open.Folder), (0, 0, "let a = 1;", @"C:\solves\one"));
        // A text that the session did not take stops the row before the solver is asked for anything.
        window = new K2P2Window(); (host, life, docs) = (window.Host, window.Life, window.Docs); docs.Opened("a.6cs", "old a"); docs.NoEdit = "the text is too long"; new K2P3Box(docs).Type("typed", false);
        SolveCall waits = window.Asks(SessionLifecycle.New, null); Equal((waits.End, waits.Words, life.Question, host.Rows.Count), (SolveEnd.Refused, docs.Services.Field.Held(), null, 0));
    }

    // A card of a question that was replaced, or of a solve that the window has left, chooses nothing.
    private static void SM07AnEarlierCardChoosesNothing()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); life.Run(SessionLifecycle.New, null, K2P2Press); SolveQuestion first = life.Question!;
        SolveQuestion second = life.Choose(first, SessionLifecycle.Jumbling)!; Check(ReferenceEquals(life.Question, second), "the choice does not stand"); Equal(life.Choose(first, SessionLifecycle.Standard), null); Equal(life.Question!.Puzzle, SessionLifecycle.Jumbling, "a question that was replaced still chooses");
        foreach (string wrong in new[] { "", "both", SessionLifecycle.ConfirmArgument }) Equal(life.Choose(second, wrong), null, "a puzzle is named " + wrong);
        life.Run(SessionLifecycle.New, null, K2P2Press); Equal(life.Choose(second, SessionLifecycle.Jumbling), null); Equal(life.Question!.Puzzle, SessionLifecycle.Standard, "the earlier card chooses in the next one");
        SolveQuestion left = life.Question; host.Opens(@"C:\solves\before", "sb"); Check(life.Follows(host.Receipts(), out _), "the switch"); Equal((life.Question, life.Choose(left, SessionLifecycle.Jumbling), life.Question), (null, null, null), "a card of the earlier solve chooses"); Equal(life.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal(host.Rows.Count, 0);
        life.Run(SessionLifecycle.New, null, K2P2Press); left = life.Question!; life.LetGo(); Equal(life.Choose(left, SessionLifecycle.Jumbling), null, "a card chooses after the host has ended");
    }

    // The bodies are the pinned cell. Standard comes back into its slot at every stop. Jumbling's first stop stands askew in it, and
    // its fifth is a whole turn. Released, each goes to its nearest stop.
    private static void SM07TheBodiesAreThePinnedModels()
    {
        const double degree = Math.PI / 180; PuzzleChoice choice = SmChoice(); PuzzleBody standard = choice.Bodies[0], jumbling = choice.Bodies[1];
        Sequence(choice.Bodies.Select(body => (body.Puzzle, body.Caption)), new[] { ("jumble-off", "Standard"), ("jumble-on", "Jumbling") }); Near(standard.Step, 120 * degree, 1e-6); Near(jumbling.Step, 72 * degree, 1e-9);
        bool Fits(PuzzleBody body) => body.Corners().All(at => body.Corners(true).Any(slot => at.Zip(slot, (a, b) => Math.Abs(a - b)).Max() < 1e-4));
        foreach (PuzzleBody body in choice.Bodies)
        {
            var corners = body.Corners(); Equal(corners.Count, 4); for (int a = 0; a < 4; a++) for (int b = 0; b < 4; b++) Near(corners[a].Zip(corners[b], (x, y) => x * y).Sum(), a == b ? 1 : -1.0 / 3, 1e-4);
            Near(corners.Max(corner => corner[1]), 1, 1e-6); Check(Fits(body), "a body does not begin in its slot");
        }
        // The outlines of the stickers, counted apart from this code from the mesh: 218, 196, 193 and 190 lines on the four faces.
        var seen = new HashSet<int>(); for (int n = 0; n < 72; n++) { seen.Add(standard.Lines().Count / 2); standard.Turn(5 * degree); } standard.Rest();
        int[] faces = { 218, 196, 193, 190 }; Check(seen.All(count => Enumerable.Range(1, 15).Any(set => faces.Where((_, i) => (set >> i & 1) != 0).Sum() == count)) && seen.Contains(218 + 196) | seen.Contains(218 + 193) | seen.Contains(196 + 193) | seen.Contains(218 + 190) | seen.Contains(196 + 190) | seen.Contains(193 + 190), "the faces show other lines than the mesh: " + string.Join(", ", seen));
        foreach (PuzzleBody body in choice.Bodies) Check(body.Lines().Concat(body.Edges()).All(at => at.X * at.X + at.Y * at.Y <= 1 + 1e-6), "a line leaves the body");
        // The drawing's own two drags (the pick H4.1): 74 degrees of Standard and 58 of Jumbling.
        choice.Turn(standard, 74 * degree); choice.Settle(standard); Near(standard.Angle, 120 * degree, 1e-6); Check(Fits(standard), "Standard stands askew"); choice.Turn(jumbling, 58 * degree); choice.Settle(jumbling); Near(jumbling.Angle, 72 * degree, 1e-9); Check(!Fits(jumbling), "Jumbling does not stand askew");
        choice.Turn(jumbling, -40 * degree); choice.Settle(jumbling); Near(jumbling.Angle, 0, 1e-9); for (int n = 1; n <= 5; n++) { choice.Step(jumbling, 1); Equal(Fits(jumbling), n == 5, "stop " + n); }
        choice.Step(standard, -1); Near(standard.Angle, 0, 1e-6); choice.Turn(standard, 10 * degree); choice.Step(standard, 1); Near(standard.Angle, 120 * degree, 1e-6, 0); choice.Begin(SessionLifecycle.Jumbling); Equal((standard.Angle, jumbling.Angle, choice.Chosen), (0.0, 0.0, jumbling), "the next question begins with turned bodies");
        // A drag to the right takes the near side to the right: the corner that is nearest the viewer moves so.
        foreach (PuzzleBody body in choice.Bodies) { double[] near = body.Corners().OrderByDescending(corner => corner[2]).First(); int at = body.Corners().ToList().FindIndex(corner => corner.SequenceEqual(near)); body.Turn(10 * degree); Check(body.Corners()[at][0] > near[0], body.Caption + " turns against the pointer"); body.Rest(); }
    }

    // A window whose model or menu does not read still asks. What it cannot draw is said for the log and has no picture.
    private static void SM07ABodyStandsStillWithoutItsData()
    {
        string assets = Path.Combine(Root, "assets"), menu = Path.Combine(Root, SmMenu); using var temp = new TestFolder();
        foreach (string name in new[] { "manifest.json", "mesh.json", "mesh_vertices.f32", "puzzle_definition.txt" }) File.Copy(Path.Combine(assets, name), Path.Combine(temp.Path, name)); File.AppendAllText(Path.Combine(temp.Path, "mesh.json"), " ");
        string other = Path.Combine(temp.Path, "menu.json"); File.WriteAllText(other, """{"menu":{"identity":"another","base":[]}}""");
        foreach (var (from, record, drawn, says) in new[] { (null, menu, 0, "assets"), (temp.Path, menu, 0, "mesh.json"), (assets, null, 1, "menu"), (assets, other, 1, "pinned"), (assets, Path.Combine(temp.Path, "none.json"), 1, "none.json") })
        {
            PuzzleChoice choice = PuzzleChoice.Load(from, record, out string? why); Check(why?.Contains(says, StringComparison.Ordinal) == true, says + " is not named: " + why); Equal(choice.Bodies.Count(body => body.Drawn), drawn, says);
            foreach (PuzzleBody body in choice.Bodies) { choice.Turn(body, 1); choice.Settle(body); choice.Step(body, 1); Equal(choice.Chosen, body, "a body without a picture is not chosen"); Check(body.Drawn || (body.Angle, body.Lines().Count, body.Edges().Count, body.Corners().Count) == (0.0, 0, 0, 0), "a body without a picture turns"); }
        }
    }

    // The sheet of the question holds the bodies, by the pointer and by the keyboard. Its buttons are as they were, and nothing in the
    // bodies runs a row.
    private static void SM07TheWindowOnlyTurnsAPicture()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), view = adapter.Split("sealed partial class PuzzleBodyView : Control")[1], sheet = adapter.Split("sealed partial class SolveQuestionSheet : ChromeOverlay")[1].Split("sealed partial class PuzzleBodyView : Control")[0];
        foreach (string part in new[] { "InputEventMouseButton", "InputEventMouseMotion", "Key.Left", "Key.Right", "Key.Enter", "FocusModeEnum.All", "_choice.Turn(", "_choice.Settle(", "_choice.Step(", "_choice.Choose(" }) Check(view.Contains(part, StringComparison.Ordinal), "a body has no " + part);
        Check(Regex.IsMatch(view, @"Echo: true, Keycode: Key\.Left or Key\.Right \}:\s*break;"), "a held arrow walks the focus off the body");
        foreach (string never in new[] { "Run(", "UserEvent", "Lifecycle(", "Send(" }) Check(!view.Contains(never, StringComparison.Ordinal), "a body does more than turn its picture: " + never);
        Check(sheet.Contains("question.Puzzle is", StringComparison.Ordinal) && Regex.IsMatch(sheet, @"var first = row\.GetChildren\(\)\.OfType<Button>\(\)\.First\(\);[\s\S]*Open\(\);\s*\(begins \?\? first\)\.GrabFocus\(\);"), "the card does not begin on its Confirm, or on Cancel where a yes loses something"); Check(Regex.IsMatch(adapter, @"new SolveQuestionSheet\([\s\S]{0,200}?lifecycle\.Choose\b"), "the choice does not go into the question");
        Check(!Regex.IsMatch(Repo(K2P2Source + "PuzzleChoice.cs"), @"\bGodot\b"), "the choice needs the engine");
    }

    private static SoundTable SmTable() => SoundTable.Parse(Read("data/design/sound-events.json"), D01Motions());
    private sealed class SmSink : ISoundSink
    {
        public readonly List<(string Cue, int Variant, int Softer)> Played = new();
        public void Play(string cue, int variant, int softer) => Played.Add((cue, variant, softer));
        public string Cues() { string all = string.Join(" ", Played.Select(played => played.Cue)); Played.Clear(); return all; }
    }
    private static readonly SolveOpening SmSolve = new("s1", "1", "jumble-off");
    private static (Sounds Sounds, SmSink Sink, Action<double> Wait) SmSounds(SoundTable? table = null)
    {
        double now = 100; var sink = new SmSink(); return (new Sounds(table ?? SmTable(), sink, () => now), sink, seconds => now += seconds);
    }

    // Every event of the inventory by its default, its switch and the one mute. The frozen six of ADR-D01's fix R-4 and the plan's
    // twelve are each there once, each with what is seen of it.
    private static void SM12_cue_matrix()
    {
        SoundTable table = SmTable();
        var inventory = new (string Id, string? Cue, bool On)[]
        {
            // The plan's twelve (hook 4).
            ("turn.committed", "cue.twist", true), ("turn.back", "cue.twist", true), ("history.jumped", null, false), ("preview.shown", null, false), ("preview.gone", null, false), ("command.refused", null, false),
            ("job.done", "cue.task", true), ("piece.placed", "cue.milestone", true), ("block.joined", "cue.milestone", true), ("orbit.finished", "cue.orbit", true), ("colours.restored", "cue.milestone", true), ("solve.finished", "cue.whole", true),
            // The frozen six, whose orbit completion is the plan's orbit finished.
            ("strip.changed", "cue.strip", false), ("next.activated", "cue.next", false), ("lock.set", "cue.lock", false), ("lock.released", "cue.lock", false), ("route.switched", "cue.route", false),
        };
        Sequence(table.Events.Select(e => (e.Id, e.Cue, e.On)).OrderBy(e => e.Id, StringComparer.Ordinal), inventory.OrderBy(e => e.Id, StringComparer.Ordinal), "the inventory");
        foreach (SoundEvent e in table.Events) Check(e.Seen.Length > 0 && e.Meaning.Length > 0, e.Id + " has nothing that is seen");
        long step = 0; (Sounds sounds, SmSink sink, Action<double> wait) = SmSounds(table);
        string Heard(string id, bool jumbling = false) { wait(10); sounds.Take(new SoundStep(SmSolve, ++step, jumbling, new[] { id })); return sink.Cues(); }
        foreach (var (id, cue, on) in inventory)
        {
            Equal(Heard(id), on ? cue! : "", id + " by its default"); if (cue == null) continue;
            sounds.Settings.Set(cue, !on); Equal(Heard(id), on ? "" : cue, id + " switched");
            sounds.Settings.Set(cue, true); sounds.Settings.Muted = true; Equal(Heard(id), "", id + " sounds through the mute"); sounds.Settings.Muted = false; Equal(Heard(id), cue, id + " after the mute"); sounds.Settings.Set(cue, on);
        }
        // Only a turn of the Jumbling puzzle has a cue of its own.
        foreach (var (id, cue, on) in inventory) Equal(Heard(id, true), !on ? "" : id.StartsWith("turn.", StringComparison.Ordinal) ? "cue.jumble_twist" : cue!, id + " in the Jumbling puzzle");
        // What the motion table has beside the inventory is named here, so that no cue goes without a word: these come with the rows that
        // the brief leaves out, and `cue.check` stays reserved.
        Sequence(D01Motions().Entries.Select(row => row.Cue).OfType<string>().Distinct().Except(table.Cues.Keys).OrderBy(cue => cue, StringComparer.Ordinal), new[] { "cue.cap", "cue.check", "cue.evaluated", "cue.jumble", "cue.step" }, "a cue of the motion table is in no list");
        Sequence(table.Cues.Keys.Except(D01Motions().Entries.Select(row => row.Cue).OfType<string>()), new[] { "cue.whole" }, "a new cue beside the owner's one");
    }

    // One step makes one sound, that of the greatest thing in it which is on; several finished things are one.
    private static void SM12OneStepMakesOneSound()
    {
        (Sounds sounds, SmSink sink, Action<double> wait) = SmSounds(); long step = 0;
        string Heard(params string[] ids) { wait(10); sounds.Take(new SoundStep(SmSolve, ++step, false, ids)); return sink.Cues(); }
        Equal(Heard("turn.committed", "piece.placed"), "cue.milestone"); Equal(Heard("piece.placed", "block.joined", "orbit.finished", "turn.committed"), "cue.orbit"); Equal(Heard("turn.committed", "orbit.finished", "solve.finished", "colours.restored"), "cue.whole"); Equal(Heard("strip.changed", "next.activated"), "");
        sounds.Settings.Set("cue.orbit", false); Equal(Heard("orbit.finished", "turn.committed"), "cue.twist", "a cue that is off silences its step"); Equal(Heard(), ""); Equal(Heard("something else"), "");
    }

    // Turns that follow each other within 0.4 seconds grow softer, three times at most; a pause or another solve begins anew. The
    // four variants go round, and nothing in this looks at what the turn did.
    private static void SM12TurnsInARowGrowSofter()
    {
        (Sounds sounds, SmSink sink, Action<double> wait) = SmSounds(); long step = 0; SolveOpening solve = SmSolve;
        void Turn(double after, string id = "turn.committed", bool jumbling = false) { wait(after); sounds.Take(new SoundStep(solve, ++step, jumbling, new[] { id })); }
        Turn(0); for (int n = 0; n < 5; n++) Turn(.3); Sequence(sink.Played.Select(played => played.Softer), new[] { 0, 1, 2, 3, 3, 3 }); Sequence(sink.Played.Select(played => played.Variant), new[] { 0, 1, 2, 3, 0, 1 }); sink.Played.Clear();
        Turn(.5); Turn(.39, "turn.back"); Turn(.39, jumbling: true); Turn(.41); Sequence(sink.Played.Select(played => (played.Cue, played.Softer)), new[] { ("cue.twist", 0), ("cue.twist", 1), ("cue.jumble_twist", 2), ("cue.twist", 0) }); sink.Played.Clear();
        // Another sound in between is at its full level and changes nothing in the row of turns.
        Turn(.1); Turn(.1, "job.done"); Turn(.1); Sequence(sink.Played.Select(played => (played.Cue, played.Softer)), new[] { ("cue.twist", 1), ("cue.task", 0), ("cue.twist", 2) }); sink.Played.Clear();
        solve = new SolveOpening("s2", "2", "jumble-off"); Turn(.1); Equal(sink.Played.Single().Softer, 0, "the next solve begins softer");
    }

    // A job sounds the same however it ended. A check, a search and every other job that brings a verdict are silent (ADR-D02.37), and so
    // are a refused turn and a playback's steps.
    private static void SM12AResultMakesNoSoundOfItsOwn()
    {
        SoundTable table = SmTable(); var session = new K2P1Session(); session.Open(); CommandReceipt One(string answer) => CommandReceipt.Read(answer).Single();
        foreach (string outcome in new[] { "committed", "no_effect", "refused", "cancelled", "unknown" })
        {
            foreach (string row in table.Jobs) Equal(ReceiptSounds.Of(One(session.Did(row, null, moves: false, outcome: outcome, source: "job", job: 4)), table), "job.done", row + " " + outcome);
            foreach (string row in new[] { "operation.check", "jumble.repair.list", "jumble.release.check", "macro.compare", "file.document.compile", "operation.preview" }) Equal(ReceiptSounds.Of(One(session.Did(row, null, moves: false, outcome: outcome, source: "job", job: 4)), table), null, row + " " + outcome);
            if (outcome != "committed") Equal(ReceiptSounds.Of(One(session.Did("jumble.twist.menu", null, moves: false, outcome: outcome, source: "key")), table), null, "a turn that was " + outcome);
        }
        CommandRegistry registry = LabRegistry(); using JsonDocument rows = JsonDocument.Parse(Repo("docs/progress/1.0/command-table.json")); string[] jobs = rows.RootElement.GetProperty("commands").EnumerateArray().Where(row => row.GetProperty("job").GetBoolean()).Select(row => row.GetProperty("id").GetString()!).ToArray();
        foreach (string row in table.Jobs) { Check(jobs.Contains(row) && registry.Commands.ContainsKey(row), row + " is no job"); Check(!Regex.IsMatch(row, @"check|compare|preview|repair|reproduce|compile|analyse"), row + " brings a verdict"); }
    }

    // The receipts of a solve, as the window reads them: a turn, a turn back and a jump, and the locks. An opening makes no sound, one
    // that comes again after a recovery makes none, and none is made for a solve that the window has left.
    private static void SM12NothingSoundsTwice()
    {
        SoundTable table = SmTable(); var session = new K2P1Session(); CommandReceipt One(string answer) => CommandReceipt.Read(answer).Single(); string? Of(string answer) => ReceiptSounds.Of(One(answer), table);
        Equal(Of(session.Open()), null); Equal(Of(session.Twist(3, 5)), "turn.committed"); Equal(Of(session.Undo()), "turn.back"); Equal(Of(session.Redo()), "turn.committed"); Equal(Of(session.Did("operation.commit", "step")), "turn.committed"); Equal(Of(session.Did("recording.play", "step", source: "playback")), null, "a playback sounds");
        session.Twist(3, 5); Equal(Of(session.Did("session.undo", "undo", 2)), "history.jumped"); foreach (string row in new[] { "session.rollback", "session.checkpoint.restore", "session.branch.select", "session.reset" }) Equal(Of(session.Did(row, "step")), "history.jumped", row);
        foreach (var (row, id) in new[] { ("protection.position.protect", "lock.set"), ("protection.orbit.set", "lock.set"), ("protection.position.release", "lock.released"), ("protection.orbit.unlock", "lock.released") }) { Equal(Of(session.Did(row, "step", moves: false)), id); Equal(Of(session.Did(row, null, moves: false, outcome: "no_effect")), null, row); }
        foreach (string row in new[] { "jumble.on", "jumble.off" }) Equal(Of(session.Did(row, "step")), null, row + " is no turn"); Equal(Of(session.Did("target.next.set", null, moves: false)), null);
        // The feed gives each receipt once, and what it brings is taken once.
        SessionFeed feed = K2P1Feed(); var first = new K2P1Session(); (Sounds sounds, SmSink sink, Action<double> wait) = SmSounds(table); bool jumbling = false; var stream = new SolveEvents(); feed.Received += stream.Take; using var heard = new ReceiptSounds(stream, table, () => jumbling); var steps = new List<SoundStep>(); heard.Happened += steps.Add; heard.Happened += sounds.Take;
        feed.Take(first.Open()); Equal(sink.Cues(), "", "an opening sounds"); string turn = first.Twist(3, 5); feed.Take(turn); feed.Take(turn); Equal(sink.Cues(), "cue.twist"); sounds.Take(steps[^1]); Equal(sink.Cues(), "", "a step that was taken sounds again"); jumbling = true; feed.Take(first.Twist(4, 13)); Equal(sink.Cues(), "cue.jumble_twist");
        SolveOpening? open = steps[^1].Of; sounds.Open = () => open; K2P1Session next = first.Next("s2"); string late = first.Twist(3, 6); open = new SolveOpening("s2", "2", null); feed.Take(late); Equal(sink.Cues(), "", "a turn of the earlier solve sounds in the next one"); feed.Take(next.Open()); next.Twist(1, 1); feed.Take(next.Twist(1, 2)); Equal(sink.Cues(), "cue.jumble_twist");
        // A step that came while everything was muted is not made up for.
        sounds.Settings.Muted = true; feed.Take(next.Twist(1, 3)); sounds.Settings.Muted = false; sounds.Take(steps[^1]); Equal(sink.Cues(), "");
        // What has no number is the window's own, and comes as often as it happens.
        wait(10); for (int n = 0; n < 2; n++) sounds.Take(new SoundStep(open.Value, null, false, new[] { "turn.committed" })); Equal(sink.Cues(), "cue.twist cue.twist"); heard.Dispose(); feed.Take(next.Twist(1, 4)); Equal(sink.Cues(), "", "the window's end does not end its sounds");
    }

    // What the solver set comes back after a restart, and only that (the file itself: K2SettingsTests.cs). The sounds read the
    // window's own choice.
    private static void SM12TheSettingsComeBack()
    {
        SoundTable table = SmTable(); var set = new SoundSettings(table); Check(!set.Muted && set.On("cue.twist") && !set.On("cue.lock"), "the defaults"); set.Set("cue.lock", true); set.Set("cue.twist", false); set.Muted = true; Refuse(() => set.Set("cue.gone", true), "cue.gone");
        using var folder = new TestFolder(); Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path); own.Lay(look); set = new SoundSettings(table, look.Sound); set.Set("cue.lock", true); set.Set("cue.twist", false); set.Muted = true; look.Sound.Level = 4; Equal(own.Keep(look), null);
        Check(!File.ReadAllText(Path.Combine(folder.Path, OwnSettings.FileName)).Contains("cue.task", StringComparison.Ordinal), "a default is stored as a choice");
        Appearance after = SettingsLook(); new OwnSettings(folder.Path).Lay(after); OwnSettings.Sound = after.Sound;
        try { SoundSettings again = new Sounds(table, new SilentSink(), () => 0).Settings; Check(again.Muted && again.On("cue.lock") && !again.On("cue.twist") && again.On("cue.task") && after.Sound.Level == 4, "a setting is lost"); after.Restore(SettingsLook().Store()); Check(!again.Muted && again.On("cue.twist"), "an undo does not reach the sounds"); }
        finally { OwnSettings.Sound = null; }
    }

    private static void SM12ABadTableIsRefused()
    {
        string text = Read("data/design/sound-events.json"); MotionTable motions = D01Motions(); void Wrong(string old, string now, string says) { Check(text.Contains(old, StringComparison.Ordinal), old); int at = text.IndexOf(old, StringComparison.Ordinal); Refuse(() => SoundTable.Parse(text[..at] + now + text[(at + old.Length)..], motions), says); }
        Wrong("\"cue.whole\"", "\"cue.success\"", "good result from a bad one"); Wrong("\"id\": \"block.joined\"", "\"id\": \"piece.placed\"", "repeated event"); Wrong("\"orbit.complete\"", "\"orbit.other\"", "unknown motion"); Wrong("\"reward.mark\"", "\"task.done\"", "another cue"); Wrong("\"The words of the refusal.\"", "\"\"", "seen");
        Wrong("\"turn.back\"\n", "\"turn.over\"\n", "turn.over"); Wrong("\"within\": 0.4", "\"within\": 0", "repeat"); Wrong("\"variants\": 4", "\"variants\": 0", "repeat"); Wrong("\"cue\": \"cue.lock\",\n      \"on\": false", "\"cue\": \"cue.lock\",\n      \"on\": true", "on in one event"); Wrong("\"cue\": null,\n      \"on\": false", "\"cue\": null,\n      \"on\": true", "no cue"); Wrong("\"motion\": \"jumble.sweep\"", "\"motion\": \"jumble.enter\"", "another cue");
    }

    // The window feeds the table from its receipts and plays nothing. What a receipt cannot bring is named here, for the one stream of
    // events that brings it.
    private static void SM12TheWindowFeedsWhatItKnows()
    {
        Sequence(SmTable().Events.Select(e => e.Id).Except(ReceiptSounds.Known).OrderBy(id => id, StringComparer.Ordinal), new[] { "block.joined", "colours.restored", "command.refused", "next.activated", "orbit.finished", "piece.placed", "preview.gone", "preview.shown", "route.switched", "solve.finished", "strip.changed" }, "an event has no source and is not named");
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"); Check(adapter.Contains("new SilentSink()", StringComparison.Ordinal) && adapter.Contains("sounds.Take", StringComparison.Ordinal) && adapter.Contains("_heard?.Dispose();", StringComparison.Ordinal), "the window does not feed its sounds, or never stops");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories)) Check(!Regex.IsMatch(File.ReadAllText(file), @"\bAudioStream|\bAudioServer"), Path.GetFileName(file) + " plays a sound before there is one"); Check(!Regex.IsMatch(Repo(K2P2Source + "SoundEvents.cs"), @"\bGodot\b"), "the sounds need the engine");
    }
}
