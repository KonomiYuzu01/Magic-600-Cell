using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 past view: the seven "must never happen" invariants over the pure PastView model and shell source pins.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PastViewTests() => new (string, Action)[]
    {
        (nameof(K2PastReadsTheHostsOwnAnswer), K2PastReadsTheHostsOwnAnswer),
        (nameof(K2PastWalksTheHostsOwnAnswers), K2PastWalksTheHostsOwnAnswers),
        (nameof(K2PastNever1LineMatchesDrawn), K2PastNever1LineMatchesDrawn),
        (nameof(K2PastNever2OnlyCameraDragActs), K2PastNever2OnlyCameraDragActs),
        (nameof(K2PastNever3MainViewsNeverShowEarlier), K2PastNever3MainViewsNeverShowEarlier),
        (nameof(K2PastNever4UndoRedoAndMissingEntry), K2PastNever4UndoRedoAndMissingEntry),
        (nameof(K2PastNever5NoWritesToSolve), K2PastNever5NoWritesToSolve),
        (nameof(K2PastNever6NoLeakedOrDuplicateFilm), K2PastNever6NoLeakedOrDuplicateFilm),
        (nameof(K2PastNever7ZeroCostWithoutPane), K2PastNever7ZeroCostWithoutPane),
        (nameof(K2PastRepair1DragTurnsGlobalLocalAndPane), K2PastRepair1DragTurnsGlobalLocalAndPane),
        (nameof(K2PastRepair2SolveChangesAndDroppedFilm), K2PastRepair2SolveChangesAndDroppedFilm),
        (nameof(K2PastRepair3LongSolveSampledPositions), K2PastRepair3LongSolveSampledPositions),
        (nameof(K2PastRepair4SmallFixes), K2PastRepair4SmallFixes),
    };

    // The number of the solve comes from the host's own recorded answers: a form made up here once hid that none of them could be read.
    private static void K2PastReadsTheHostsOwnAnswer()
    {
        int read = 0;
        foreach (JsonNode? one in JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"))!["cases"]!.AsArray())
        {
            JsonNode answer = one!["answer"]!.DeepClone();
            if ((string?)answer["read"] != "solve.completion" || answer["value"] is not JsonObject value) continue;
            SolveMoment at = SolveMoment.Of((string)answer["opening"]!, answer["revision"]!.ToJsonString())!;
            answer["request"] = JsonNode.Parse(PastView.SolveRequest.Json); read++;
            if (PastView.SolveRequest.Read(answer.ToJsonString(), at) is not SolveTold<PastSolveId> told) throw new Exception("the host's own answer does not read: " + one["name"]);
            Equal(told.Value.Solve, (long)value["solve"]!["entry"]!);
        }
        Check(read > 0, "no answer about a solve was read");
    }

    // The whole way on what the real host answered (renderer/bridge/host/tests/past.rs, the_windows_way_through_a_record):
    // the receipt of the row, then the record's states. Twice a form made up here had hidden that the pane stayed empty.
    private static void K2PastWalksTheHostsOwnAnswers()
    {
        var host = new RecordedPastHost(JsonNode.Parse(Repo("tools/looklab/tests/host_past_answers.json"))!);
        var view = new PastView(); view.Take(host.Opened, host);
        foreach (long entry in new long[] { 3, 0, 6, 1 })
        {
            if (view.IsOpen) view.Select(entry, host, null); else view.Open(entry, host, null);
            for (int frame = 0; frame < 12; frame++) view.Step(host, false);
            Check(view.Error == null && view.CanBindPane && view.ShowsPicture, $"entry {entry}: {view.Error ?? view.StatusSentence}");
            Equal((view.Drawn!.Entry, view.SeekedEntry, view.Drawn.Digest), (entry, (long?)entry, host.After(entry)));
        }
        Equal(host.Opens, 1);
        string adapter = Repo("renderer/shell/project/ShellAdapters.Past.cs");
        Check(adapter.Contains("PastView.NotOpened(seat.Send(HistoryViews.OpenRow", StringComparison.Ordinal), "the window judges the receipt by a rule of its own");
    }

    private sealed class RecordedPastHost : IPastHost
    {
        private readonly JsonNode _told; private int _at = -1;
        public int Opens;
        public CommandReceipt Opened { get; }
        public string After(long entry) => (string)_told["after"]![(int)entry]!; // the solve's own state after that entry
        public RecordedPastHost(JsonNode told) { _told = told; Opened = CommandReceipt.Read(told["receipts"]!.ToJsonString()).Last(r => r.Row == HistoryViews.OpenRow); }
        private static (PastFilmState?, string?) State(JsonNode? told) => PastView.ParseState(told!.ToJsonString()) is { } state ? (state, null) : (null, "the host's own answer does not read");
        public string? OpenView(string view, string source, UserEvent? asked) { Opens++; return PastView.NotOpened(new SentCall(SentState.Ended) { Receipt = Opened }); }
        public (PastFilmState? State, string? Error) FilmOpen(string view) => State(_told["ready"]);
        public (PastFilmState? State, string? Error) FilmAt(string view, uint position) { _at = (int)position; return State(_told["at"]![_at]!["answer"]); }
        public (PastFilmState? State, string? Error) FilmState(string view) => State(_at < 0 ? _told["ready"] : _told["at"]![_at]!["drawn"]);
        public void FilmClose(string view, UserEvent? asked) => _at = -1;
        public long? ReadSolve(SolveMoment present) => 0;
    }

    private sealed class FakePastHost : IPastHost
    {
        public long CurrentSolve = 0;
        public long[] FrameEntries = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
        public string Status = "ready";
        public string? Why;
        public string? OpenError { get; set; }
        public string? StateError { get; set; }
        public int OpenFilms, PeakOpenFilms, TotalCalls, Reads, AtCalls, StateCalls;
        public readonly List<(string Row, string Source)> SentCommands = new();
        private long _selectedPos;
        public PastDrawn? ConfirmedDrawn;

        public string? OpenView(string view, string source, UserEvent? asked)
        {
            TotalCalls++;
            SentCommands.Add((HistoryViews.OpenRow, source));
            if (OpenError != null) return OpenError;
            if (StateError == PastView.DroppedWords) StateError = null;
            OpenFilms++;
            PeakOpenFilms = Math.Max(PeakOpenFilms, OpenFilms);
            _selectedPos = 0;
            ConfirmedDrawn = null;
            return null;
        }

        public (PastFilmState? State, string? Error) FilmOpen(string view)
        {
            TotalCalls++;
            return (MakeState(view), null);
        }

        public (PastFilmState? State, string? Error) FilmAt(string view, uint position)
        {
            TotalCalls++;
            AtCalls++;
            if (StateError != null) return (null, StateError);
            if (position >= FrameEntries.Length) return (null, "That step is outside the record.");
            _selectedPos = position;
            return (MakeState(view), null);
        }

        public (PastFilmState? State, string? Error) FilmState(string view)
        {
            TotalCalls++;
            StateCalls++;
            if (StateError != null) return (null, StateError);
            return (MakeState(view), null);
        }

        public void FilmClose(string view, UserEvent? asked)
        {
            TotalCalls++;
            SentCommands.Add((HistoryViews.CloseRow, view));
            if (OpenFilms > 0) OpenFilms--;
            ConfirmedDrawn = null;
        }

        public long? ReadSolve(SolveMoment present)
        {
            TotalCalls++;
            Reads++;
            return CurrentSolve;
        }

        public void ConfirmCurrent()
        {
            long entry = FrameEntries[_selectedPos];
            ConfirmedDrawn = new PastDrawn(_selectedPos, entry, $"d{entry}");
        }

        private PastFilmState MakeState(string view)
        {
            long? pos = Status == "stopped" || FrameEntries.Length == 0 ? null : _selectedPos;
            long? entry = pos is { } p ? FrameEntries[p] : null;
            return new PastFilmState(view, CurrentSolve, Status, pos, entry, FrameEntries.Length, Why, ConfirmedDrawn);
        }
    }

    private static SolveMoment PastMoment(string opening, long state, string mode = "jumble_off") =>
        new(opening, "sess-" + opening, 1, "id", mode, "h" + state, state, 0, 0, "d" + state);

    private static CommandReceipt PastReceipt(long seq, SolveMoment moment, string? row = null, HistoryWay? way = null, bool opens = false, int cursor = 2, int length = 2) =>
        new(seq, "invoke", null, row, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, moment.Session, true,
            way == null ? HistoryChange.None : HistoryChange.Mechanical, way, way == null ? 0 : 1,
            new HistoryPlace(null, null, cursor, length, null, null), new HistoryPlace(null, null, 0, 0, null, null),
            null, null, PictureState.Current, (ulong)moment.State, opens)
        { Opening = moment.Opening, Moment = moment };

    private static void FinishSeek(PastView view, FakePastHost host) { for (int i = 0; i < 20 && !view.CanBindPane && !view.MissingEntry && view.Error == null; i++) view.Step(host, false); }

    private static (int? Step, int Total) TenSteps(long entry) => entry is >= 1 and <= 10 ? ((int)entry, 10) : (null, 10);

    // Never 1: The line names an entry that is not the one on the screen: fast clicks through ten entries,
    // an answer that comes late, an answer of the solve before.
    private static void K2PastNever1LineMatchesDrawn()
    {
        var host = new FakePastHost();
        var view = new PastView();
        var m1 = PastMoment("open-1", 10);
        view.Take(PastReceipt(1, m1, opens: true, cursor: 10, length: 10), host);
        view.Open(1, host, UserEvent.Click("history"));
        Equal(view.HeadLine(TenSteps), PastView.NoneDrawnWords, "before first confirmation");
        Check(!view.HeadLine(TenSteps).Contains("now", StringComparison.OrdinalIgnoreCase), "head line must never say now");

        // Confirm entry 1 on screen.
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(TenSteps), "After step 1 of 10", "entry 1 confirmed");

        // Fast clicks through entries 2..10 without confirming GPU frames: line MUST stay on entry 1.
        long genBefore = view.Generation;
        for (long e = 2; e <= 10; e++)
        {
            view.Select(e, host, UserEvent.Click("history"));
            Equal(view.HeadLine(TenSteps), "After step 1 of 10", $"unconfirmed click to entry {e} leaked into head line");
        }

        // Confirm entry 10: now line updates to 10 of 10 (and NEVER says "now").
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(TenSteps), "After step 10 of 10", "entry 10 confirmed");
        Check(!view.HeadLine(TenSteps).Contains("now", StringComparison.OrdinalIgnoreCase), "newest entry must never say now");

        // Late answer from an older generation is ignored.
        var late = new PastFilmState(HistoryViews.Source, 0, "ready", 4, 4, 11, null, new PastDrawn(4, 4, "d4"));
        view.ReceiveLateForTest(late, genBefore - 1, "open-1");
        Equal(view.HeadLine(TenSteps), "After step 10 of 10", "late answer from old generation overwrote line");

        // Switch to a new solve and inject an answer from the solve before.
        var m2 = PastMoment("open-2", 2);
        view.Take(PastReceipt(2, m2, opens: true, cursor: 2, length: 2), host);
        host.FrameEntries = new long[] { 0, 1, 3 }; // M2: turn 1 (entry 1), layout (entry 2), turn 2 (entry 3)
        view.Open(1, host, UserEvent.Click("history"));
        view.ReceiveLateForTest(late, view.Generation, "open-1");
        Equal(view.HeadLine(e => e == 1 ? (1, 2) : e == 3 ? (2, 2) : (null, 2)), PastView.NoneDrawnWords, "answer from previous solve leaked");

        // Confirm M2 step 6a (entry 1) then step 8b (view.committed -> entry 3).
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(e => e == 1 ? (1, 2) : e == 3 ? (2, 2) : (null, 2)), "After step 1 of 2", "M2 step 6a");
        view.Committed(3, host, UserEvent.Click("palette"));
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(e => e == 1 ? (1, 2) : e == 3 ? (2, 2) : (null, 2)), "After step 2 of 2", "M2 step 8b");
    }

    // Never 2: A click, a drag of a cap, a key or a filter in this pane reaches the live puzzle, its target or its selection.
    // A drag, a pan and the wheel move the view that both pictures share, and that is all that is done there.
    private static void K2PastNever2OnlyCameraDragActs()
    {
        Check(!PastView.AllowsPointerAction(isCameraDrag: false), "non-drag pointer action must be blocked in past pane");
        Check(PastView.AllowsPointerAction(isCameraDrag: true), "camera drag must be allowed in past pane");

        string shell = Repo("renderer/shell/project/Shell.cs");
        string pastAdapter = Repo("renderer/shell/project/ShellAdapters.Past.cs");
        string panel = Repo("tools/looklab/app/Chrome/Ui/HistoryViewPanel.cs");

        // ViewAt must never map the past pane to Global or Local (blocking picks, grip clicks, hover and the context menu).
        string viewAt = shell[shell.IndexOf("private ulong? ViewAt(", StringComparison.Ordinal)..shell.IndexOf("private void OpenLocal(", StringComparison.Ordinal)];
        Check(!viewAt.Contains("InPast", StringComparison.Ordinal), "ViewAt must not return a live view for the past pane");
        // SetPane for past uses style 0 (no filter, no live style, no preview flags).
        Check(pastAdapter.Contains("new ViewSeat(\"History\", HostLibrary.View, rect, 0, Record: HistoryViews.Source)", StringComparison.Ordinal), "past pane must use style 0");
        Check(!pastAdapter.Contains("Flags", StringComparison.Ordinal), "past pane must not set live preview/filter flags");
        // The one way from a further pane leads to Global's camera, pan and zoom and to nothing of the puzzle, and from all of the panes alike.
        string input = shell[shell.IndexOf("public override void _Input(InputEvent @event)", StringComparison.Ordinal)..];
        K2P4InOrder(input, "the further panes", "bool earlier = !OfOpenSolve(@event);", "menuPointer |= RoutePointer(@event, let);", "bool furtherBlocked = ", "earlier || let ||", "FollowFurther(@event, furtherBlocked)", "turned |= further;", "SetInputAsHandled();");
        Equal(Regex.Matches(shell, @"OfOpenSolve\(@event\)").Count, 1, "the answer for a release is asked twice, and the second one ends the drag");
        Check(pastAdapter.Contains("(InPast(point) || InOwn(point) || InPreview(point)) && _chrome?.Routes.Free(point) != false;", StringComparison.Ordinal), "a further pane has no part in the rule, or a window over it has none");
        Check(pastAdapter.Contains("_further.Follow(input, blocked, InFurther, HostLibrary.View, _camera,\n        D02.ShellJumble.Pan, PaneSize, D02.ShellJumble.Zoom.Factor, D02.ShellJumble.Zoom.Follow);", StringComparison.Ordinal), "a further pane does not move Global's view");
        K2P4InOrder(K2P4Body(shell, "private void EndGestures()"), "what ends the gestures", "_camera.LetGo();", "Pan.LetGo();", "_further.LetGo();");
        string own = Repo("renderer/shell/project/ShellAdapters.Own.cs");
        K2P4InOrder(own, "the own view follows", "library.SetViewShape(_host, HostLibrary.Own, shape)", "library.SetViewCamera(_host, HostLibrary.Own, camera)", "library.SetViewPan(_host, HostLibrary.Own,");
        string further = Repo("renderer/shell/project/D02/ShellFurther.cs");
        foreach (string live in new[] { "ShellPick", "HostLibrary", "ShellTurn", "Execute", "Choose" }) Check(!further.Contains(live, StringComparison.Ordinal), "what is done over a further pane reaches " + live);
        Check(!panel.Contains("MouseEntered", StringComparison.Ordinal) && !panel.Contains("PickRequest", StringComparison.Ordinal), "past panel must not hover-drive or pick");
    }

    // Never 3: A main view shows the earlier state, or its head line says so, even for one frame.
    private static void K2PastNever3MainViewsNeverShowEarlier()
    {
        Equal(PastView.AllocatePaneSlot(livePaneCount: 1, wantPast: true), 1, "after Global only");
        Equal(PastView.AllocatePaneSlot(livePaneCount: 2, wantPast: true), 2, "after Global + Local");
        Equal(PastView.AllocatePaneSlot(livePaneCount: 3, wantPast: true), 3, "after Global + split Local");
        Equal(PastView.AllocatePaneSlot(livePaneCount: 4, wantPast: true), null, "all 4 panes taken: must refuse, never overwrite a main view");
        Equal(PastView.AllocatePaneSlot(livePaneCount: 2, wantPast: false), null, "not wanted");

        var host = new FakePastHost();
        var view = new PastView();
        view.Take(PastReceipt(1, PastMoment("open-1", 2), opens: true), host);
        view.Open(1, host, UserEvent.Click("history"));
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        Check(view.ShowsPicture, "picture shows when slot is free");

        // All 4 panes taken -> past pane yields immediately and says so in one short sentence.
        view.SetRoom(hasSlot: false, fits: true);
        Check(!view.CanBindPane && !view.ShowsPicture, "must not bind when no slot is free");
        Equal(view.StatusSentence, PastView.NoSlotWords, "short sentence when 4 panes are full");
        // The window measures the stage by what the view wants. By what it can bind now, no later pass would look for room again.
        Check(view.WantsPane, "the view still wants its pane"); view.SetRoom(hasSlot: true, fits: false); Check(view.WantsPane && !view.CanBindPane, "nor does a stage outside the window end it"); view.SetRoom(hasSlot: false, fits: true);
        string stage = Repo("tools/looklab/app/Chrome/Ui/HistoryViewPanel.cs");
        Check(stage.Contains("!IsVisibleInTree() || !_view.WantsPane) return null;", StringComparison.Ordinal) && stage.Contains("Openings() => _view.CanBindPane && StageRect()", StringComparison.Ordinal), "the stage is measured before there is room, and opened only with it");

        // Slot becomes free again -> recovers automatically.
        view.SetRoom(hasSlot: true, fits: true);
        Check(view.CanBindPane && view.ShowsPicture, "must recover when slot frees up");
        // A drag needs the picture and not only its frame, in both further views.
        Check(Repo("renderer/shell/project/ShellAdapters.Past.cs").Contains("InPast(Vector2 point) => _seats.Shows(\"History\") &&", StringComparison.Ordinal) && Repo("renderer/shell/project/ShellAdapters.Own.cs").Contains("InOwn(Vector2 point) => _seats.Shows(\"Own\") &&", StringComparison.Ordinal), "an empty stage takes no drag");

        string pastAdapter = Repo("renderer/shell/project/ShellAdapters.Past.cs");
        Check(!pastAdapter.Contains("Frame.Global", StringComparison.Ordinal) && !pastAdapter.Contains("Frame.Local", StringComparison.Ordinal),
            "past adapter must never touch Global or Local head lines or bindings");
    }

    // Never 4: An undo or a redo of the present solve changes what this pane is bound to;
    // or the pane keeps an entry that is not in the record any more without saying it.
    private static void K2PastNever4UndoRedoAndMissingEntry()
    {
        var host = new FakePastHost { FrameEntries = new long[] { 0, 1, 2 } };
        var view = new PastView();
        var m2 = PastMoment("open-1", 2);
        view.Take(PastReceipt(1, m2, opens: true, cursor: 2, length: 2), host);
        view.Open(2, host, UserEvent.Click("history"));
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal((view.Wanted, view.Drawn?.Entry), ((long?)2, (long?)2), "bound to entry 2");

        // Undo in present solve -> binding must stay on entry 2.
        view.Take(PastReceipt(2, PastMoment("open-1", 3), SessionRows.Undo, HistoryWay.Undo, cursor: 1, length: 2), host);
        Equal((view.IsOpen, view.Wanted, view.Drawn?.Entry), (true, (long?)2, (long?)2), "undo changed bound entry");

        // Redo in present solve -> binding must still stay on entry 2.
        view.Take(PastReceipt(3, PastMoment("open-1", 4), SessionRows.Redo, HistoryWay.Redo, cursor: 2, length: 2), host);
        Equal((view.IsOpen, view.Wanted, view.Drawn?.Entry), (true, (long?)2, (long?)2), "redo changed bound entry");

        // Entry not in record -> must not keep showing an old entry without saying it.
        view.Select(99, host, UserEvent.Click("history"));
        Check(view.Drawn == null && !view.ShowsPicture, "missing entry must drop old image immediately");
        FinishSeek(view, host);
        Check(view.MissingEntry && !view.CanBindPane && !view.ShowsPicture && view.Drawn == null, "missing entry kept old image");
        Equal(view.StatusSentence, PastView.MissingEntryWords, "missing entry sentence");

        // Film stops / disappears -> must clear drawn and report reason.
        view.Select(1, host, UserEvent.Click("history"));
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        host.Status = "stopped";
        host.Why = "The record ends before that step.";
        host.ConfirmedDrawn = null;
        view.Step(host, false);
        Check(!view.ShowsPicture && view.Drawn == null && view.StatusSentence == host.Why, "stopped film must say why");
    }

    // Never 5: Opening, looking or closing writes something into the solve:
    // no history entry, no change of the revision, no question at closing.
    private static void K2PastNever5NoWritesToSolve()
    {
        var host = new FakePastHost();
        var view = new PastView();
        // Jumble ON in a real solve must NOT refuse with InJumble, and none of the three rows say "not in this build yet".
        var jumbleMoment = PastMoment("open-j", 2, mode: "jumble_on");
        view.Take(PastReceipt(1, jumbleMoment, opens: true), host);
        Equal(view.Unavailable(HistoryViews.OpenRow, "history:1", hasSession: true), null, "view.open works in Jumble");
        Check(view.Unavailable(HistoryViews.CloseRow, HistoryViews.Source, hasSession: true) != RowWords.NotBuilt, "view.close must not say not in this build yet");
        Check(view.Unavailable(FreeViews.ReturnRow, HistoryViews.Source, hasSession: true) != RowWords.NotBuilt, "view.committed must not say not in this build yet");
        // Sample data keeps the Jumble refusal unchanged.
        Equal(HistoryViews.Reason(HistoryViews.OpenRow, jumble: true, open: false), HistoryViews.InJumble, "sample data keeps Jumble refusal");

        // Full open -> look -> committed -> close sends ONLY view.open / view.close (never any commit/workspace command).
        view.Open(1, host, UserEvent.Click("history"));
        for (long e = 2; e <= 5; e++) view.Select(e, host, UserEvent.Click("history"));
        view.Committed(5, host, UserEvent.Click("palette"));
        view.Close(host, UserEvent.Click("palette"));
        Check(host.SentCommands.Count > 0 && host.SentCommands.All(c => c.Row is HistoryViews.OpenRow or HistoryViews.CloseRow),
            "sent a non-view command: " + string.Join(", ", host.SentCommands));
        // Closing the window with SessionServices produces no unsaved question because nothing was written.
        var svcHost = new K2P3Host();
        Parting parting = svcHost.Services.Leave(UserEvent.Click("window close"), Array.Empty<Loss>());
        Check(parting.Goes, "closing asked a question when nothing was written");
    }

    // Never 6: A film stays open after the pane is gone, or twenty openings leave more than one.
    private static void K2PastNever6NoLeakedOrDuplicateFilm()
    {
        var host = new FakePastHost();
        var view = new PastView();
        var m1 = PastMoment("open-1", 10);
        view.Take(PastReceipt(1, m1, opens: true, cursor: 10, length: 10), host);

        // Twenty openings in a row leave at most one open film.
        for (int i = 0; i < 20; i++)
        {
            view.Open((i % 10) + 1, host, UserEvent.Click("history"));
            Check(host.OpenFilms <= 1, $"more than one film open at opening {i + 1}: {host.OpenFilms}");
        }
        Equal(host.PeakOpenFilms, 1, "peak open films across 20 openings");

        // Closing the pane closes the film.
        view.Close(host, UserEvent.Click("pane close"));
        Equal((view.IsOpen, view.FilmOpen, host.OpenFilms), (false, false, 0), "film leaked after Close");

        // Reset closes the pane and film.
        view.Open(1, host, UserEvent.Click("history"));
        Equal(host.OpenFilms, 1, "film opened before reset");
        view.Take(PastReceipt(2, PastMoment("open-1", 11), "session.reset", HistoryWay.Step), host);
        Equal((view.IsOpen, view.FilmOpen, host.OpenFilms), (false, false, 0), "film leaked after reset");

        // Opening another solve closes the pane and film.
        view.Open(1, host, UserEvent.Click("history"));
        view.Take(PastReceipt(3, PastMoment("open-2", 1), opens: true), host);
        Equal((view.IsOpen, view.FilmOpen, host.OpenFilms), (false, false, 0), "film leaked after opening another solve");

        // Closing the solve closes the pane and film.
        view.Open(1, host, UserEvent.Click("history"));
        view.CloseSolve(host);
        Equal((view.IsOpen, view.FilmOpen, host.OpenFilms), (false, false, 0), "film leaked after CloseSolve");
    }

    // Never 7: A frame without this pane costs more than before: no call, no allocation, no reading.
    private static void K2PastNever7ZeroCostWithoutPane()
    {
        var host = new FakePastHost();
        var view = new PastView();
        view.Take(PastReceipt(1, PastMoment("open-1", 2), opens: true), host);

        // Warm up JIT once, then measure 1000 closed frames.
        view.Step(host, false);
        int callsBefore = host.TotalCalls, readsBefore = host.Reads;
        long bytesBefore = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 1000; i++) view.Step(host, false);
        long bytesDelta = GC.GetAllocatedBytesForCurrentThread() - bytesBefore;
        Equal((host.TotalCalls - callsBefore, host.Reads - readsBefore, bytesDelta), (0, 0, 0L), "closed pane did work or allocated");

        // Open, then close, then measure 1000 closed frames again.
        view.Open(1, host, UserEvent.Click("history"));
        view.Close(host, UserEvent.Click("pane close"));
        callsBefore = host.TotalCalls; readsBefore = host.Reads;
        bytesBefore = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 1000; i++) view.Step(host, false);
        bytesDelta = GC.GetAllocatedBytesForCurrentThread() - bytesBefore;
        Equal((host.TotalCalls - callsBefore, host.Reads - readsBefore, bytesDelta), (0, 0, 0L), "re-closed pane did work or allocated");
    }

    // Repair 1: press -> move -> release for Global, Local (linked and unlinked) and the past pane using the real ShellCamera.
    private static void K2PastRepair1DragTurnsGlobalLocalAndPane()
    {
        using var dir = new TestFolder();
        string shim = Path.Combine(dir.Path, "GodotShim.cs");
        string driver = Path.Combine(dir.Path, "Driver.cs");
        string dll = Path.Combine(dir.Path, "PastCamTest.dll");
        File.WriteAllText(shim, @"
using System;
namespace Godot {
    public enum MouseButton { None = 0, Left = 1, Right = 2, WheelUp = 4, WheelDown = 5 }
    [Flags] public enum MouseButtonMask { None = 0, Left = 1, Right = 2 }
    public struct Vector2 {
        public float X, Y;
        public Vector2(float x, float y) { X = x; Y = y; }
        public static readonly Vector2 Zero = new(0, 0);
        public static Vector2 operator +(Vector2 a, Vector2 b) => new(a.X + b.X, a.Y + b.Y);
        public static Vector2 operator *(Vector2 a, float by) => new(a.X * by, a.Y * by);
        public static bool operator ==(Vector2 a, Vector2 b) => a.X == b.X && a.Y == b.Y;
        public static bool operator !=(Vector2 a, Vector2 b) => !(a == b);
        public override bool Equals(object o) => o is Vector2 b && this == b;
        public override int GetHashCode() => HashCode.Combine(X, Y);
        public float Length() => MathF.Sqrt(X * X + Y * Y);
        public float DistanceTo(Vector2 o) => MathF.Sqrt((X - o.X) * (X - o.X) + (Y - o.Y) * (Y - o.Y));
    }
    public class InputEvent {}
    public class InputEventMouseButton : InputEvent { public MouseButton ButtonIndex; public bool Pressed, CtrlPressed; public Vector2 Position; }
    public class InputEventMouseMotion : InputEvent { public MouseButtonMask ButtonMask; public Vector2 Position, Relative; }
}");
        File.WriteAllText(driver, @"
using System;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;
public static class PastCamRunner {
    public static string? Run() {
        static InputEventMouseButton Btn(MouseButton b, bool down, float x, float y, bool ctrl = false) => new() { ButtonIndex = b, Pressed = down, Position = new(x, y), CtrlPressed = ctrl };
        static InputEventMouseMotion Mov(MouseButtonMask m, float x, float y, float dx, float dy) => new() { ButtonMask = m, Position = new(x, y), Relative = new(dx, dy) };
        static bool InGlobal(Vector2 p) => p.X >= 0 && p.X < 400;
        static bool InLocal(Vector2 p) => p.X >= 400 && p.X < 800;
        bool pastOpen = false;
        bool InPast(Vector2 p) => pastOpen && p.X >= 800 && p.X < 1200;
        bool linked = true;
        var globalCam = new ShellCamera();
        var localCam = new ShellCamera();
        var further = new ShellFurther();
        var pan = new ShellPan();
        int mainSaw = 0, wheel = 0;
        bool Zoom(InputEvent e, Func<Vector2, ulong?> at) {
            if (e is not InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown } b || at(b.Position) != 1) return false;
            wheel += b.ButtonIndex == MouseButton.WheelUp ? 1 : -1; return true;
        }
        bool Send(InputEvent e, bool menuPointer = false, bool blocked = false) {
            bool there = further.Follow(e, blocked, InPast, 1, globalCam, pan, _ => new(400, 400), _ => 1, Zoom);
            bool MainTurn() {
                if (menuPointer || further.Owned) return false;
                mainSaw++;
                if (linked) return globalCam.Follow(e, p => InGlobal(p) || InLocal(p));
                return globalCam.Follow(e, InGlobal) | localCam.Follow(e, InLocal);
            }
            return MainTurn() | there;
        }
        // 1. Global drag with past pane closed.
        Send(Btn(MouseButton.Left, true, 100, 100));
        bool moved = Send(Mov(MouseButtonMask.Left, 120, 100, 20, 0));
        bool released = Send(Btn(MouseButton.Left, false, 120, 100));
        if (!moved || !released || globalCam.Turns != 1) return $""Global drag (pane closed) failed: moved={moved} released={released} turns={globalCam.Turns}"";
        // 2. Global drag with past pane open.
        pastOpen = true;
        Send(Btn(MouseButton.Right, true, 100, 100));
        moved = Send(Mov(MouseButtonMask.Right, 120, 100, 20, 0));
        released = Send(Btn(MouseButton.Right, false, 120, 100));
        if (!moved || !released || globalCam.Turns != 2) return $""Global drag (pane open) failed: moved={moved} released={released} turns={globalCam.Turns}"";
        // 3. Local drag (linked -> turns globalCam).
        Send(Btn(MouseButton.Left, true, 500, 100));
        moved = Send(Mov(MouseButtonMask.Left, 520, 100, 20, 0));
        released = Send(Btn(MouseButton.Left, false, 520, 100));
        if (!moved || !released || globalCam.Turns != 3) return $""Local drag (linked) failed: moved={moved} released={released} turns={globalCam.Turns}"";
        // 4. Local drag (unlinked -> turns localCam only).
        linked = false;
        Send(Btn(MouseButton.Left, true, 500, 100));
        moved = Send(Mov(MouseButtonMask.Left, 520, 100, 20, 0));
        released = Send(Btn(MouseButton.Left, false, 520, 100));
        if (!moved || !released || localCam.Turns != 1 || globalCam.Turns != 3) return $""Local drag (unlinked) failed: local={localCam.Turns} global={globalCam.Turns}"";
        // 5. Past pane drag (even moving over Global/Local, main views' Turn sees none of press/move/release).
        int mainBefore = mainSaw;
        Send(Btn(MouseButton.Right, true, 900, 100), menuPointer: false);
        moved = Send(Mov(MouseButtonMask.Right, 500, 100, 20, 0), menuPointer: false);
        released = Send(Btn(MouseButton.Right, false, 500, 100), menuPointer: false);
        if (!moved || !released || globalCam.Turns != 4 || localCam.Turns != 1 || mainSaw != mainBefore)
            return $""Past pane drag failed: moved={moved} released={released} global={globalCam.Turns} local={localCam.Turns} mainSaw={mainSaw - mainBefore}"";
        // 6. Global drag again immediately after past pane release.
        Send(Btn(MouseButton.Left, true, 100, 100));
        moved = Send(Mov(MouseButtonMask.Left, 120, 100, 20, 0));
        released = Send(Btn(MouseButton.Left, false, 120, 100));
        if (!moved || !released || globalCam.Turns != 5) return $""Global drag after past release failed: turns={globalCam.Turns}"";
        // 7. The left drag there turns in 3D and the right one in 4D, as over Global.
        double[] q = (double[])globalCam.Q.Clone(), spin = (double[])globalCam.Spin.Clone();
        Send(Btn(MouseButton.Left, true, 900, 100)); Send(Mov(MouseButtonMask.Left, 940, 100, 40, 0)); Send(Btn(MouseButton.Left, false, 940, 100));
        if (q.AsSpan().SequenceEqual(globalCam.Q) is false || spin.AsSpan().SequenceEqual(globalCam.Spin)) return ""a left drag in the pane does not turn both views in 3D"";
        spin = (double[])globalCam.Spin.Clone();
        Send(Btn(MouseButton.Right, true, 900, 100)); Send(Mov(MouseButtonMask.Right, 940, 100, 40, 0)); Send(Btn(MouseButton.Right, false, 940, 100));
        if (q.AsSpan().SequenceEqual(globalCam.Q) || spin.AsSpan().SequenceEqual(globalCam.Spin) is false) return ""a right drag in the pane does not turn both views in 4D"";
        // 8. Ctrl and the left button move Global's picture, and turn nothing.
        int turns = globalCam.Turns; mainBefore = mainSaw;
        Send(Btn(MouseButton.Left, true, 900, 100, ctrl: true));
        moved = Send(Mov(MouseButtonMask.Left, 920, 110, 20, 10));
        released = Send(Btn(MouseButton.Left, false, 920, 110, ctrl: true));
        if (!moved || !released || pan.Offset(1) != new Vector2(20, 10) || globalCam.Turns != turns || mainSaw != mainBefore) return $""Ctrl+drag in the pane: moved={moved} released={released} pan={pan.Offset(1).X},{pan.Offset(1).Y} turns={globalCam.Turns - turns}"";
        // 9. The wheel zooms Global's view there, and only there.
        if (!Send(Btn(MouseButton.WheelUp, true, 900, 100)) || wheel != 1) return ""the wheel over the pane zooms nothing"";
        if (Send(Btn(MouseButton.WheelDown, true, 900, 100), blocked: true) || Send(Btn(MouseButton.WheelDown, true, 1300, 100)) || wheel != 1) return ""the wheel beside the pane, or under a menu, zooms"";
        // 10. A click there is none of the view's, and what opens over the pane ends the drag and the pan where they stand.
        if (Send(Btn(MouseButton.Left, true, 900, 100)) || Send(Btn(MouseButton.Left, false, 900, 100)) || globalCam.Turns != turns) return ""a click in the pane does something"";
        foreach (bool ctrl in new[] { false, true }) {
            Send(Btn(MouseButton.Left, true, 900, 100, ctrl)); Send(Mov(MouseButtonMask.Left, 920, 100, 20, 0)); var stood = pan.Offset(1); turns = globalCam.Turns;
            Send(Mov(MouseButtonMask.Left, 940, 100, 20, 0), blocked: true); Send(Mov(MouseButtonMask.Left, 960, 100, 20, 0));
            if (pan.Offset(1) != stood || globalCam.Turns != turns) return ""a drag goes on under what opened over it"";
            Send(Btn(MouseButton.Left, false, 960, 100, ctrl));
        }
        // 11. A second button while a drag runs begins nothing there.
        Send(Btn(MouseButton.Left, true, 100, 100)); Send(Btn(MouseButton.Right, true, 900, 100), menuPointer: true); turns = globalCam.Turns; double[] before = (double[])globalCam.Q.Clone();
        Send(Mov(MouseButtonMask.Left | MouseButtonMask.Right, 900, 130, 0, 30)); if (!before.AsSpan().SequenceEqual(globalCam.Q)) return ""a second button in the pane takes the drag"";
        Send(Btn(MouseButton.Left, false, 900, 130));
        // 12. The window loses the focus during a drag in the pane, so that no release comes: the next drag in Global turns it at once.
        Send(Btn(MouseButton.Left, true, 900, 100)); Send(Mov(MouseButtonMask.Left, 940, 100, 40, 0)); globalCam.LetGo(); pan.LetGo(); further.LetGo();
        Send(Btn(MouseButton.Left, true, 100, 100)); if (!Send(Mov(MouseButtonMask.Left, 140, 100, 40, 0))) return ""a drag in the pane that lost its release holds the next one"";
        return null;
    }
}");
        string runtimeDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        string dotnetRoot = Directory.GetParent(Directory.GetParent(Directory.GetParent(runtimeDir)!.FullName)!.FullName)!.FullName;
        string csc = Directory.GetFiles(Path.Combine(dotnetRoot, "sdk"), "csc.dll", SearchOption.AllDirectories).OrderByDescending(p => p).First();
        var args = new List<string> { csc, "-nologo", "-target:library", "-out:" + dll, "-r:" + typeof(PastDrag).Assembly.Location };
        foreach (string r in new[] { "System.Private.CoreLib.dll", "System.Runtime.dll", "System.Memory.dll", "System.Collections.dll", "System.Linq.dll", "netstandard.dll" }.Select(n => Path.Combine(runtimeDir, n)).Where(File.Exists))
            args.Add("-r:" + r);
        args.AddRange(new[] { shim, driver }.Concat(new[] { "ShellCamera", "ShellPan", "ShellFurther" }.Select(file => Path.Combine(Root, "renderer/shell/project/D02", file + ".cs"))));
        var (code, stdout, stderr) = Run("dotnet", args, workingDirectory: dir.Path);
        Check(code == 0, "csc failed: " + stdout + stderr);
        var asm = Assembly.Load(File.ReadAllBytes(dll));
        string? err = (string?)asm.GetType("PastCamRunner")!.GetMethod("Run")!.Invoke(null, null);
        Check(err == null, err ?? "");
    }

    // Repair 2: reset, mix, import, and host-dropped film (device lost) inside one opening all clear _solve and re-read once.
    private static void K2PastRepair2SolveChangesAndDroppedFilm()
    {
        var host = new FakePastHost { CurrentSolve = 0, FrameEntries = new long[] { 0, 1, 2 } };
        var view = new PastView();
        var m0 = PastMoment("open-1", 2);
        view.Take(PastReceipt(1, m0, opens: true, cursor: 2, length: 2), host);
        view.Open(1, host, UserEvent.Click("history"));
        Check(host.SentCommands.Last().Source == "record/0", "initial solve 0");

        // 1. Reset inside same opening -> Close must clear _solve so reopen reads the new solve.
        host.CurrentSolve = 5;
        host.FrameEntries = new long[] { 5, 6, 7 };
        view.Take(PastReceipt(2, PastMoment("open-1", 7), "session.reset", HistoryWay.Step), host);
        int readsBefore = host.Reads;
        view.Open(6, host, UserEvent.Click("history"));
        Equal(host.SentCommands.Last().Source, "record/5", "reopen after reset must use new solve");
        Equal(host.Reads - readsBefore, 1, "read new solve once after reset");

        // 2. Mix (session.scramble) inside same opening while pane is open -> closes old film and reads new solve once.
        host.CurrentSolve = 10;
        host.FrameEntries = new long[] { 10, 11, 12 };
        readsBefore = host.Reads;
        view.Take(PastReceipt(3, PastMoment("open-1", 12), "session.scramble", HistoryWay.Step), host);
        view.Step(host, false);
        Equal(host.SentCommands.Last().Source, "record/10", "mix must switch film to new solve");
        Equal(host.Reads - readsBefore, 1, "read new solve once after mix");
        Equal(host.OpenFilms, 1, "no leaked film after mix");

        // 3. Import (file.log.import) inside same opening while pane is open -> closes old film and reads new solve once.
        host.CurrentSolve = 20;
        host.FrameEntries = new long[] { 20, 21, 22 };
        readsBefore = host.Reads;
        view.Take(PastReceipt(4, PastMoment("open-1", 22), "file.log.import", HistoryWay.Step), host);
        view.Step(host, false);
        Equal(host.SentCommands.Last().Source, "record/20", "import must switch film to new solve");
        Equal(host.Reads - readsBefore, 1, "read new solve once after import");
        Equal(host.OpenFilms, 1, "no leaked film after import");

        // 4. Host dropped film (e.g. graphics device lost): FilmState answers "Open this record first." -> reopen once.
        view.Select(21, host, UserEvent.Click("history"));
        FinishSeek(view, host);
        host.ConfirmCurrent();
        view.Step(host, false);
        host.StateError = "Open this record first.";
        host.OpenFilms = 0;
        readsBefore = host.Reads;
        int opensBefore = host.SentCommands.Count(c => c.Row == HistoryViews.OpenRow);
        // Simulate host dropping film once, then accepting reopen (OpenView clears dropped state).
        view.Step(host, false);
        view.Step(host, false);
        Equal(host.Reads - readsBefore, 1, "dropped film re-reads solve once");
        Equal(host.SentCommands.Count(c => c.Row == HistoryViews.OpenRow) - opensBefore, 1, "dropped film reopens once");
        // If the host STILL refuses after the single retry, Step does not spam FilmState or reopen in a loop.
        host.StateError = "Open this record first.";
        host.OpenError = "display awaiting recovery";
        host.OpenFilms = 0;
        view.Step(host, false);
        int stateAfter = host.StateCalls;
        for (int i = 0; i < 5; i++) view.Step(host, false);
        Equal(host.StateCalls, stateAfter, "must stop polling after failed recovery instead of repeating Open this record first.");
    }

    // Repair 3: solve > 1,800 entries keeps 1,800 sampled positions; show nearest kept <= wanted and never name wanted over another picture.
    private static void K2PastRepair3LongSolveSampledPositions()
    {
        var entries = new long[1800];
        for (int i = 0; i < 1800; i++) entries[i] = i * 2L; // entries 0, 2, 4, ..., 3598
        var host = new FakePastHost { FrameEntries = entries };
        var view = new PastView();
        view.Take(PastReceipt(1, PastMoment("open-long", 3598), opens: true, cursor: 3598, length: 3598), host);
        view.Open(1005, host, UserEvent.Click("history"));
        for (int i = 0; i < 12 && !view.CanBindPane && !view.MissingEntry; i++) view.Step(host, false);
        Check(!view.MissingEntry, "long solve must not report missing entry for 1005");
        Equal((view.SeekedPos, view.SeekedEntry), ((long?)502, (long?)1004), "must land on nearest kept entry <= 1005");
        host.ConfirmCurrent();
        view.Step(host, false);
        Check(view.ShowsPicture, "must show the nearest kept picture");
        string line = view.HeadLine(e => e is >= 1 and <= 3598 ? ((int)e, 3598) : (null, 3598));
        Check(line.Contains("1004", StringComparison.Ordinal), "head line must name the drawn step 1004: " + line);
        Check(!line.Contains("1005", StringComparison.Ordinal), "head line must never name wanted 1005 over picture of 1004: " + line);
        Check(line.Contains("some", StringComparison.OrdinalIgnoreCase) || line.Contains("sampled", StringComparison.OrdinalIgnoreCase),
            "head line must say this long solve keeps only some steps: " + line);
    }

    // Repair 4: drawn:null clears head line; unchanged error raises Changed once; Step polls FilmState while waiting and holds back only seek; search asks <= 2 positions/frame.
    private static void K2PastRepair4SmallFixes()
    {
        var entries = new long[1800];
        for (int i = 0; i < 1800; i++) entries[i] = i;
        var host = new FakePastHost { FrameEntries = entries };
        var view = new PastView();
        view.Take(PastReceipt(1, PastMoment("open-4", 1799), opens: true, cursor: 1799, length: 1799), host);

        // 4d: Search asks at most 2 positions per frame (Open + each Step).
        host.AtCalls = 0;
        view.Open(1234, host, UserEvent.Click("history"));
        Check(host.AtCalls <= 2, $"Open asked {host.AtCalls} positions (limit 2)");
        for (int frame = 0; frame < 15 && !view.CanBindPane; frame++)
        {
            int before = host.AtCalls;
            view.Step(host, false);
            Check(host.AtCalls - before <= 2, $"Step {frame} asked {host.AtCalls - before} positions (limit 2)");
        }
        Check(view.CanBindPane && view.SeekedEntry == 1234, "incremental search did not converge to 1234");

        // 4c: While a turn runs (waits=true), Step still asks FilmState (picks up drawn) and holds back only seek.
        host.ConfirmCurrent();
        int statesBefore = host.StateCalls, atBefore = host.AtCalls;
        view.Step(host, waits: true);
        Check(host.StateCalls > statesBefore, "Step did not poll FilmState while a turn runs");
        Equal(view.Drawn?.Entry, (long?)1234, "Step did not pick up drawn while a turn runs");
        // Now select a new entry while a turn runs: Step polls FilmState, but makes 0 FilmAt calls while waits=true.
        view.Select(42, host, UserEvent.Click("history"));
        atBefore = host.AtCalls; statesBefore = host.StateCalls;
        view.Step(host, waits: true);
        Check(host.StateCalls > statesBefore, "Step did not poll FilmState during seek wait");
        Equal(host.AtCalls - atBefore, 0, "Step must hold back seek while waits=true");

        // 4a: When host answers drawn:null, the head line stops naming a state.
        host.ConfirmedDrawn = null;
        view.Step(host, false);
        Equal(view.Drawn, null, "drawn:null must clear Drawn");
        Equal(view.HeadLine(e => ((int)e, 1799)), PastView.NoneDrawnWords, "drawn:null must stop naming a state");

        // 4b: Unchanged error raises Changed once, not every frame.
        int changes = 0;
        view.Changed += () => changes++;
        host.StateError = "The record could not be read.";
        for (int i = 0; i < 5; i++) view.Step(host, false);
        Equal(changes, 1, "unchanged error raised Changed more than once");
    }
}
