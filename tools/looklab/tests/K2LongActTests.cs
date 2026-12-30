using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 faults A-10 and A-11: an act that takes long, the commit of a full mix, its undo or a return over many entries, runs beside
// the frame. What the window must never do meanwhile:
//   1. Send another act that would change the solve, or let one go without a word.
//   2. Say what became of the act before its receipt, or stop, clear or send again what the host still writes.
//   3. Close in the middle, or never.
//   4. Stand without a word of what runs.
// And of a text that the solver typed meanwhile (Unsent, the one place of those that wait):
//   5. Lose it: in its field, by another solve, or by a close.
//   6. Send it twice, or before one that was typed first.
//   7. Send it into another solve than its own.
//   8. Leave its field without a change that is taken, also when the act failed.
//   9. Keep a press to do it when the act has ended.
// The host's half is held by renderer/bridge/host/tests/long_work.rs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LongActTests() => new (string, Action)[]
    {
        ("K2LongActSaysWhatRuns", K2LongActSaysWhatRuns),
        ("K2LongActCommitsAMixOnce", K2LongActCommitsAMixOnce),
        ("K2LongActEndsAsTheHostSays", K2LongActEndsAsTheHostSays),
        ("K2LongActRefusesTheRest", K2LongActRefusesTheRest),
        ("K2LongActKeepsNoPress", K2LongActKeepsNoPress),
        ("K2LongActHoldsTheCloseOnce", K2LongActHoldsTheCloseOnce),
        ("K2UnsentGoesOnceAndInOrder", K2UnsentGoesOnceAndInOrder),
        ("K2UnsentLeavesTheFieldFree", K2UnsentLeavesTheFieldFree),
        ("K2UnsentGoesToNoOtherSolve", K2UnsentGoesToNoOtherSolve),
        ("K2UnsentIsNotLostByAnotherSolve", K2UnsentIsNotLostByAnotherSolve),
        ("K2UnsentWordsOfTheRecord", K2UnsentWordsOfTheRecord),
        ("K2UnsentAYesIsForTheVeryWords", K2UnsentAYesIsForTheVeryWords),
        ("K2UnsentAStoppedOpeningKeepsTheDraft", K2UnsentAStoppedOpeningKeepsTheDraft),
        ("K2UnsentTheStopIsOfTheOpeningThatStands", K2UnsentTheStopIsOfTheOpeningThatStands),
    };

    private static void K2LongActSaysWhatRuns()
    {
        LongAct act = LongAct.Read("""{"done":120,"row":"session.undo","ticket":4,"total":499,"what":"a long undo"}""")!;
        Equal(act, new LongAct("a long undo", 24)); Equal(act.Line, "A long undo is running\u2026 24%"); Equal(act.Closes, "The window closes when a long undo is done");
        // What no worker counts has no number, and what does not run is nothing.
        Equal(LongAct.Read("""{"done":0,"row":"jumble.word.commit","ticket":4,"total":11000,"what":"a long commit"}""")!.Line, "A long commit is running\u2026");
        Equal(LongAct.Read("null"), null); Equal(LongAct.Read("{}"), null);
        // The host's refusal and the window's own are one sentence.
        string keys = Repo("renderer/bridge/host/src/keys.rs");
        Check(keys.Contains("the session is still busy with {}\"", StringComparison.Ordinal) && keys.Contains("\"a long undo\"", StringComparison.Ordinal), "the host says otherwise");
        Equal(ServiceAnswers.Plain(ServiceAnswers.Busy + ": the session is still busy with a long undo"), act.Why);
    }

    // The mix whose commit runs on.
    private static (K2JMixHost Host, SolveMix Mix, SessionLifecycle Life) K2LongActMix()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin(); host.Long = true;
        for (int n = 0; n < 60 && !host.Runs; n++) { mix.Step(); host.Now += .3; host.Frame(); }
        Check(host.Runs && mix.Live, "the commit was not sent: " + mix.At + " " + mix.Why);
        return (host, mix, life);
    }

    private static void K2LongActCommitsAMixOnce()
    {
        var (host, mix, life) = K2LongActMix(); int calls = host.Calls.Count;
        for (int n = 0; n < 40; n++)
        {
            mix.Step(); host.Now += .3; mix.Leave();
            Check(mix.Live && !mix.Stop(), "a commit that the host still writes was given up");
        }
        Check(life.Mixing!.Lines.Contains("Committing; this ends by itself"), "the solver is not told: " + string.Join(" | ", life.Mixing!.Lines));
        host.Ends(); Equal((mix.At, host.Calls.Count), (MixAt.Mixed, calls), mix.Why ?? "");
        mix.Step(); Equal((mix.At, host.Calls.Count(row => row == K2JCommit)), (MixAt.Mixed, 1));
    }

    private static void K2LongActEndsAsTheHostSays()
    {
        // Refused: nothing is mixed, and the host's reason is said.
        var (host, mix, _) = K2LongActMix();
        host.Bends = (_, step) => { foreach (JsonNode? one in step["receipts"]!["receipts"]!.AsArray()) { one!["outcome"] = "refused"; one["message"] = "no room"; } step["state"]!["end"] = null; return step; };
        host.Ends(); Equal(mix.At, MixAt.Failed); Check(mix.Why!.Contains("no room", StringComparison.Ordinal), mix.Why);
        // The receipt comes some frames after the host is free, so the mix does not give up at once.
        (host, mix, _) = K2LongActMix(); host.Ends(receipt: false); mix.Step(); Check(mix.Live, "it did not wait for the receipt"); ((ISessionHost)host).Read();
        for (int n = 0; n < 20 && mix.Live; n++) { host.Now += .3; mix.Step(); }
        Equal(mix.At, MixAt.Mixed, "the host has committed this preview");
        // No receipt, and the host names no commit: nobody knows.
        (host, mix, _) = K2LongActMix(); host.Bends = (_, step) => { step["state"]!["end"] = null; return step; }; host.Ends(receipt: false);
        for (int n = 0; n < 20 && mix.Live; n++) { host.Now += .3; mix.Step(); }
        Equal(mix.At, MixAt.Unknown);
    }

    private static void K2LongActRefusesTheRest()
    {
        string shell = Repo(K2P4Shell + "Shell.cs"), acts = Repo(K2P4Shell + "Shell.Acts.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), services = Repo(K2P4Shell + "ShellAdapters.Services.cs");
        // One place refuses the rows, before one asks the session for anything.
        K2P4InOrder(chrome, "a row", "if ((turns?.Held(command) ?? presses.Old(press)) is { } old)", "if (gated(command, argument) is { } why)", "switch (command)");
        K2P4InOrder(acts, "what is held", "internal string? Held(string row)", "Busy is { } why && !LongAct.Goes(row, _chrome?.Registry.Commands.GetValueOrDefault(row)?.Kind) ? why : null;");
        // Whatever is not a view's is refused, by whichever name, but for these: the window's own, and what stops or leaves.
        CommandRegistry table = LabRegistry(), drafts = new(); table.AddRows(Read("data/design/command-rows-d02.json")); drafts.AddRows(Read("data/design/command-rows-d03.json"));
        Dictionary<string, ChromeCommand> rows = table.Commands.Values.Concat(drafts.Commands.Values).DistinctBy(row => row.Id).ToDictionary(row => row.Id);
        Equal(string.Join(' ', rows.Values.Where(row => row.Kind != "view" && LongAct.Goes(row.Id, row.Kind)).Select(row => row.Id.Split('.')[0]).Distinct().OrderBy(one => one, StringComparer.Ordinal)),
            string.Join(' ', new[] { "app", "appearance", "density", "explore", "job", "keyboard", "keymap", "layout", "look", "motion", "palette", "pane", "panel", "radial", "research", "reward", "session", "settings", "sound", "theme", "token", "tuning", "type", "work", "workspace" }));
        Sequence(rows.Values.Where(row => row.Kind != "view" && row.Id.Split('.')[0] is "session" or "layout" or "app" or "job" && LongAct.Goes(row.Id, row.Kind)).Select(row => row.Id).OrderBy(one => one, StringComparer.Ordinal),
            new[] { "app.exit", "app.reconnect", "job.stop", "layout.focus.toggle", "layout.maximise.toggle", "session.history", "session.resume" });
        foreach (string row in new[] { "session.undo", "session.redo", "session.rollback", K2JCommit, "jumble.twist.menu", "operation.preview.commit", "operation.preview.cancel", "session.timer.start", "session.timer.stop", "session.timer.toggle", "grip.select",
            "file.document.new", "file.document.close", "solve.record.note", "layout.undo", "target.current.set", "recording.stop", "workspace.reset", "setup.search", "session.new" }) Check(!LongAct.Goes(row, rows[row].Kind), "it goes on: " + row);
        Check(!LongAct.Goes("a.row.that.nobody.knows", null) && !LongAct.Goes("operation.preview.cancel", "view"), "an unknown row goes on");
        // A key goes to the host while an act runs, so that it is refused with a word and does not wait.
        K2P4InOrder(shell, "the keys", "FollowAct(library);", "waiting |= !posted.StaticMotion && _act is null;");
        Equal(System.Text.RegularExpressions.Regex.Matches(shell, @"Refused\(\$""m6h_key_").Count, 2, "a refused key is only in the log");
        K2P4InOrder(services, "a row that runs on", "out var ticket) != HostLibrary.Ok", "if (_runs = ticket != 0)", "Runs(row, ticket);", "return (true, 0, null);");
        // The close waits for the act before it asks for anything, and is begun once more when the act has ended.
        K2P4InOrder(shell.Split("private void BeginClose()")[1], "the close", "EndKeys(durable);", "if (ClosesThen()) return;", "FileDialogs.Leaves(BeginClose)", "_closeBegun = true;");
        K2P4InOrder(acts, "the close after it", "if (_closesThen.Goes(act))", "Callable.From(BeginClose).CallDeferred();", "if (!_closesThen.Asked(_act))", "_act!.Closes");
        // The Escape and the Stop of a script that asks say so too, and the script goes on waiting.
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Views.cs").Split("public bool Escape()")[1], "Escape", "library.OwnViewLeave(seat.Host, asks.Number, false) != HostLibrary.Ok", "seat.Frame.Say(RowWords.Plain(library.LastError(seat.Host)), true);");
        // The editor checks a text once more that it checked while nobody could say whose it is.
        K2P4InOrder(Repo(K2P4Shell + "Editor/EditorPanel.cs"), "the check", "private bool Away => Context.Root is Shell { KeysWaiting: true };", "_again = Away;", "_dirty |= _again && !Away;", "Sync();");
    }

    // Never 9: the press of the timer that met an act is refused with a word, also where the act turned out to be long after it.
    private static void K2LongActKeepsNoPress()
    {
        const string busy = "the session is still busy with a long undo";
        var host = new K2TimeHost("s1", 0, seconds: 0); host.Model.Step(0, false);
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 1, waits: true); host.Model.Step(1, true); Equal((host.Sent.Count, host.Said.Count), (0, 0), "a short key");
        host.Model.Step(2, true, busy); Sequence(host.Said, new[] { "! " + busy });
        for (int n = 3; n < 9; n++) host.Model.Step(n, false);
        Equal((host.Sent.Count, host.Model.Running), (0, false), "the timer starts when the act ends");
        // Behind a short key the press has its turn, as before.
        host.Model.Press(SolveTime.ToggleRow, UserEvent.Key("T"), 9, waits: true); host.Model.Step(10, false); Equal((host.Sent.Count, host.Model.Running), (1, true));
        string adapter = Repo(K2P4Shell + "ShellAdapters.Lifecycle.cs"); Check(!adapter.Contains("Step(Now, seat.Waits())", StringComparison.Ordinal), "the timer does not hear of the act");
    }

    // Never 3.
    private static void K2LongActHoldsTheCloseOnce()
    {
        var close = new LongAct.Close(); var act = new LongAct("a long undo", null);
        Check(!close.Goes(null) && !close.Goes(act), "a close that nobody asked for"); Check(!close.Asked(null) && !close.Goes(null), "a close without an act waits");
        Check(close.Asked(act) && close.Asked(act) && !close.Goes(act), "the window closes in the middle"); Equal((close.Goes(null), close.Goes(null)), (true, false), "it closes once");
    }

    // Never 5 and 6, for whichever place a text has.
    private static void K2UnsentGoesOnceAndInOrder()
    {
        var unsent = new Unsent(); var got = new List<string>(); string? busy = "busy with a long undo"; int went = 0; unsent.Went += () => went++;
        void Give(string place, string words) => unsent.Give(place, place, words, text => { if (busy == null) got.Add(place + text); return busy; });
        Give("a", "1"); Give("b", "1"); Give("a", "2"); Equal((unsent.Why, unsent.Of("a"), unsent.Of("c")), (busy, ("a", "2"), null)); unsent.Go(); Equal((got.Count, went), (0, 0));
        // The act ends: the first place first, each with its last text, and once.
        busy = null; Equal(unsent.Why, "busy with a long undo", "it waits until it goes"); unsent.Go(); unsent.Go(); Sequence(got, new[] { "a2", "b1" }); Equal((unsent.Why, went), (null, 1));
        // A free session has it at once, and nobody else hears of it.
        Give("a", "3"); Equal((got[^1], unsent.Why, went), ("a3", null, 1));
        // What waits goes before a text that comes later.
        busy = "busy"; Give("b", "2"); busy = null; Give("a", "4"); Sequence(got.Skip(3), new[] { "b2", "a4" }); Equal(went, 2);
        // A text that comes while one is sent takes its turn, also in the same place.
        got.Clear(); unsent.Give("a", "a", "5", text => { got.Add(text); if (text == "5") Give("a", "6"); return null; }); Sequence(got, new[] { "5", "a6" }); Equal(unsent.Why, null);
        // Given up, or the host ended.
        busy = "busy"; Give("a", "7"); Give("b", "3"); unsent.Let("a"); Equal((unsent.Of("a"), unsent.Of("b")), (null, ("b", "3"))); unsent.Clear(); busy = null; unsent.Go(); Equal((got.Count, unsent.Why), (2, null));
    }

    // Never 5, 6 and 8, in the field of a script. The act ends, or fails and changes nothing: the window hears the same.
    private static void K2UnsentLeavesTheFieldFree()
    {
        const string a = "solves/a.6cs", busy = "the session is still busy with a long undo"; var (host, box) = K2P3Script("one\r\ntwo\r\n"); int edits = host.Count("edit " + a);
        host.Act = "a long undo"; box.Type("t\n"); box.Type("ty\n"); for (int n = 0; n < 5; n++) host.Services.Settle(); box.Type("typed\n");
        Equal((box.Editable, box.View!.Refused, box.Text, host.Docs[a].Text), (true, false, "typed\n", "one\r\ntwo\r\n"), "the field takes no change"); Equal(host.Services.Field.Kept, ("a.6cs", "typed\r\n"), "the text is nowhere");
        // What would leave it behind waits: another tab, a row of the documents, a macro.
        Equal((host.Services.Select("session"), host.Run("file.document.save", null), host.Gate.Send("tool.mine.shown", "{}", K2P3Press).Why), (busy, busy, busy));
        host.Act = null; int before = host.Count("edit " + a); host.Services.Settle(); host.Services.Settle();
        Equal((host.Docs[a].Text, host.Count("edit " + a) - before, box.Text, box.Editable, host.Services.Field.Held()), ("typed\r\n", 1, "typed\n", true, null), "it does not go once"); Check(host.Services.Field.Shows?.Dirty == true, "the script is not shown as changed");
        box.Type("typed on\n"); Equal(host.Docs[a].Text, "typed on\r\n", "the field is stuck"); Equal(edits, 0);
        // Typed behind the act, and the field tells of it only after that has ended.
        host.Act = "a long undo"; box.Type("x\n"); box.Type("xy\n", told: false); host.Act = null; host.Services.Settle(); Equal((host.Docs[a].Text, box.Text), ("xy\r\n", "xy\n"));
        // The solver closes the window, which waits for the act: the text goes before the session writes what it has.
        host.Act = "a long undo"; box.Type("z\n"); host.Act = null; host.After("edit " + a, () => Equal(host.Rows("app.exit"), 0, "the session is written without it")); host.Leaves(); Equal((host.Docs[a].Text, host.Services.Unsent.Why), ("z\r\n", null));
        // A refusal after the act is one like any other: the field keeps the text and says why.
        (host, box) = K2P3Script("one"); host.Act = "a long undo"; box.Type("mine"); host.Act = null; host.NoEdit = "no room"; host.Services.Settle(); Equal((box.Text, box.View!.Refused, host.Docs[a].Text), ("mine", true, "one")); Check(box.View.Unavailable!.Contains("no room", StringComparison.Ordinal), box.View.Unavailable);
        string copied = ""; host.Services.Field.Copy(text => copied = text); Equal(copied, "mine");
    }

    // Never 7: the act was an undo over the solve's start, so another solve is open when it ends, with a script of the same name.
    private static void K2UnsentGoesToNoOtherSolve()
    {
        var host = new K2P3Host(starts: _ => new[] { ("x", "solves/x.6cs") }, files: disk => disk[K2P3Path("x.6cs")] = "theirs"); var box = new K2P3Box(host); Equal(box.Text, "theirs"); host.Act = "a long undo"; box.Type("mine"); host.Act = null;
        host.Switch("before"); host.Services.Settle(); Equal((host.Texts, box.Text, box.View!.Refused), ("theirs", "mine", true), "it went into another solve"); Check(box.View.Unavailable!.Contains("x.6cs", StringComparison.Ordinal), box.View.Unavailable);
        Check(host.Leaves().Contains("x.6cs", StringComparison.Ordinal), "a close drops it");
    }

    // Never 5: the solve that the solver opened stands while the act runs. It waits, and then the solver is asked.
    private static void K2UnsentIsNotLostByAnotherSolve()
    {
        (K2P2Window window, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); window.Docs.Opened("a.6cs", "let a = 1;"); var box = new K2P3Box(window.Docs);
        Equal(K2ResumeRun(life).End, SolveEnd.Opens); window.Docs.Act = "a long undo"; box.Type("let a = 2;"); host.Stands = true;
        Equal((K2LastSteps(life, 100), life.Question, host.Live, host.Dropped.Count, life.Open.Folder), (null, null, 11ul, 0, @"C:\solves\one"), "the opening is dropped, or the text");
        Equal(life.Reason(SessionLifecycle.New, null), "the session is still busy with a long undo"); Equal(life.Reason(SessionLifecycle.Exit, null), null);
        window.Docs.Act = null; window.Docs.Services.Settle(); Equal(window.Docs.Texts, "let a = 2;"); Equal(K2LastSteps(life), new SolveCall(SolveEnd.Asked)); Check(life.Question!.Texts.Single().Text == "let a = 2;", "the solver is asked about another text");
        Equal((life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press).End, life.Open.Folder, host.Dropped.Count), (SolveEnd.Switched, K2ResumeTwo, 0));
    }

    // Never 5 to 8, for the words of the solve and of a mark: they go when their field is left, whichever the solver is in then.
    private static void K2UnsentWordsOfTheRecord()
    {
        var host = new K2RecHost(); RecordModel model = host.Model; host.Refuses = ServiceAnswers.Busy + ": the session is still busy with a long undo"; string Text(int at) => (string)JsonNode.Parse(host.Sent[at].Args)!["text"]!;
        model.Type("Of the solve"); model.Choose(host.Of(20)); model.Type("Of a mark"); model.Choose(host.Of(30)); int asked = host.Sent.Count;
        Equal((model.Unsaved.Count, model.Writes), (2, true)); model.Choose(host.Of(20)); Equal(model.Text, "Of a mark"); Check(model.Why!.Contains("busy", StringComparison.Ordinal), model.Why); model.Type("Of a mark, more"); model.Choose(host.Of(30)); asked = host.Sent.Count;
        host.Refuses = null; host.Unsent.Go(); host.Unsent.Go(); host.Step(seen: false); host.Unsent.Go(); Sequence(Enumerable.Range(asked, host.Sent.Count - asked).Select(Text), new[] { "Of the solve", "Of a mark, more" }); Equal((model.Unsaved.Count, host.Unsent.Why), (0, null));
        // They are typed on when the act ends: what stands in the field goes when that is left, and nothing goes twice.
        host.Step(); host.Refuses = ServiceAnswers.Busy + ": busy"; model.Type("Half"); model.Save(); model.Type("Half a word"); host.Refuses = null; asked = host.Sent.Count; host.Unsent.Go(); Equal((host.Sent.Count, model.Text), (asked, "Half a word")); model.Save(); model.Save(); Equal((host.Sent.Count, Text(asked)), (asked + 1, "Half a word"));
        // The act changed the solve: they go when that is read, also with the record out of sight.
        host.Step(); host.Refuses = ServiceAnswers.Busy + ": busy"; model.Choose(host.Whole); model.Type("Later"); model.Save(); host.Refuses = null; asked = host.Sent.Count; host.Solve.Turn(); host.Take(); host.Unsent.Go(); Equal((host.Sent.Count, model.Unsaved.Count), (asked, 1)); host.Step(seen: false); Equal((host.Sent.Count, Text(asked), model.Unsaved.Count), (asked + 1, "Later", 0));
        // Another solve stands: they went with the one before, where the solver was asked, and never into this one.
        host.Refuses = ServiceAnswers.Busy + ": busy"; model.Type("Left"); model.Save(); Equal(model.Unsaved.Count, 1); host.Refuses = null; asked = host.Sent.Count; host.Solve.Open("s2", 4); host.Take(); host.Unsent.Go(); host.Step(); Equal((host.Sent.Count, host.Unsent.Why), (asked, null));
    }

    // Never 5: a yes to one word is none to the word that has its name, or its beginning, later.
    private static void K2UnsentAYesIsForTheVeryWords()
    {
        var draft = new K2DraftHost(); draft.Types("Core", "word[1]"); var typed = draft.Line.Unentered.Single(); draft.Types("Core", "word[2]"); var next = draft.Line.Unentered.Single(); Equal(next.Name, typed.Name); Check(next != typed, "a typed word");
        var record = new K2RecHost(); string long_ = new('a', 60); record.Model.Type(long_ + "1"); var words = record.Model.Unsaved.Single(); record.Model.Type(long_ + "2"); Equal(record.Model.Unsaved.Single().Name, words.Name); Check(record.Model.Unsaved.Single() != words, "words of the record");
        var host = new K2M4Host(); SolveMacros macros = K2M4Open(host); macros.Take(host.Start("r1")); var first = macros.Recordings.Running; macros.Take(host.Stop("r1")); macros.Take(host.Start("r1")); Equal(macros.Recordings.Running?.Name, first?.Name); Check(macros.Recordings.Running != first, "another recording of the same name");
        // The question of a new solve: a word that was typed over while it stood is asked about once more, and nothing is sent before.
        var window = new K2P2Window(); Loss one = new("Core: a typed word", Of: "1"), two = new("Core: a typed word", Of: "2"); Loss now = one; window.Life.Drops = () => new[] { now };
        Equal(window.Asks(SessionLifecycle.New, SessionLifecycle.Standard).End, SolveEnd.Asked); now = two; Equal((window.Yes(SessionLifecycle.New).End, window.Host.Rows.Count), (SolveEnd.Asked, 0), "it is lost"); Equal(window.Yes(SessionLifecycle.New).End, SolveEnd.Switched);
        // The close of the window compares the same.
        Check(one != two && one == new Loss("Core: a typed word", Of: "1"), "a loss is known by its name");
        var docs = new K2P3Host(); Equal(docs.Leaves(one), "Core: a typed word"); Equal(docs.Decides(two), "Core: a typed word", "the close loses it"); Equal(docs.Decides(two), "", "the close asks for ever");
    }

    // Never 5: the receipt of an opening that was stopped names the solve that stands, and nothing of that one goes.
    private static void K2UnsentAStoppedOpeningKeepsTheDraft()
    {
        var host = new K2DraftHost(); host.Types("Core", "word[1]"); SolveDraft line = host.Line; line.Take(host.Receipt(SessionLifecycle.Resume, CommandOutcome.Cancelled, "the opening was stopped", "KN7:cancelled.by_user")); host.Settle();
        Equal(line.Unentered.Single().Of, "word[1]"); string openings = Repo("renderer/bridge/host/src/lifecycle/openings.rs");
        Check(openings.Contains("self.known()", StringComparison.Ordinal), "the host's receipt names no solve");
    }

    // The button stops what is being opened when it is pressed, not what was when it was drawn.
    private static void K2UnsentTheStopIsOfTheOpeningThatStands()
    {
        (_, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); Action button = life.StopOpening; button(); Equal(host.Dropped.Count, 0);
        K2ResumeRun(life); button(); Sequence(host.Dropped, new[] { 11ul }); host.Ends = "KN7:cancelled.by_user: the opening was stopped"; host.Live = 11; Equal(K2LastSteps(life)?.End, SolveEnd.Refused); Equal(life.Opening, null);
        K2ResumeRun(life); Equal(life.Opening?.Job, 12ul); button(); Equal(host.Dropped[^1], 12ul);
        Check(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Contains("line.Pressed += lifecycle.StopOpening;", StringComparison.Ordinal), "the button has a job of its own");
    }
}
