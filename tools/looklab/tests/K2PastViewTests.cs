using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// K2 past view: the seven "must never happen" invariants over the pure PastView model and shell source pins.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PastViewTests() => new (string, Action)[]
    {
        (nameof(K2PastNever1LineMatchesDrawn), K2PastNever1LineMatchesDrawn),
        (nameof(K2PastNever2OnlyCameraDragActs), K2PastNever2OnlyCameraDragActs),
        (nameof(K2PastNever3MainViewsNeverShowEarlier), K2PastNever3MainViewsNeverShowEarlier),
        (nameof(K2PastNever4UndoRedoAndMissingEntry), K2PastNever4UndoRedoAndMissingEntry),
        (nameof(K2PastNever5NoWritesToSolve), K2PastNever5NoWritesToSolve),
        (nameof(K2PastNever6NoLeakedOrDuplicateFilm), K2PastNever6NoLeakedOrDuplicateFilm),
        (nameof(K2PastNever7ZeroCostWithoutPane), K2PastNever7ZeroCostWithoutPane),
    };

    private sealed class FakePastHost : IPastHost
    {
        public long CurrentSolve = 0;
        public long[] FrameEntries = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
        public string Status = "ready";
        public string? Why;
        public string? OpenError { get; set; }
        public string? StateError { get; set; }
        public int OpenFilms, PeakOpenFilms, TotalCalls, Reads;
        public readonly List<(string Row, string Source)> SentCommands = new();
        private long _selectedPos;
        public PastDrawn? ConfirmedDrawn;

        public string? OpenView(string view, string source, UserEvent? asked)
        {
            TotalCalls++;
            SentCommands.Add((HistoryViews.OpenRow, source));
            if (OpenError != null) return OpenError;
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
            if (position >= FrameEntries.Length) return (null, "That step is outside the record.");
            _selectedPos = position;
            return (MakeState(view), null);
        }

        public (PastFilmState? State, string? Error) FilmState(string view)
        {
            TotalCalls++;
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
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(e => e == 1 ? (1, 2) : e == 3 ? (2, 2) : (null, 2)), "After step 1 of 2", "M2 step 6a");
        view.Committed(3, host, UserEvent.Click("palette"));
        host.ConfirmCurrent();
        view.Step(host, false);
        Equal(view.HeadLine(e => e == 1 ? (1, 2) : e == 3 ? (2, 2) : (null, 2)), "After step 2 of 2", "M2 step 8b");
    }

    // Never 2: A click, a drag of a cap, a key or a filter in this pane reaches the live puzzle, its target or its selection.
    // The drag that turns the view is the only thing it does.
    private static void K2PastNever2OnlyCameraDragActs()
    {
        Check(!PastView.AllowsPointerAction(isCameraDrag: false), "non-drag pointer action must be blocked in past pane");
        Check(PastView.AllowsPointerAction(isCameraDrag: true), "camera drag must be allowed in past pane");

        string shell = Repo("renderer/shell/project/Shell.cs");
        string pastAdapter = Repo("renderer/shell/project/ShellAdapters.Past.cs");
        string panel = Repo("tools/looklab/app/Chrome/Ui/HistoryViewPanel.cs");

        // ViewAt must never map the past pane to Global or Local (blocking picks, grip clicks, hover, context menu, pan, zoom).
        string viewAt = shell[shell.IndexOf("private ulong? ViewAt(", StringComparison.Ordinal)..shell.IndexOf("private void OpenLocal(", StringComparison.Ordinal)];
        Check(!viewAt.Contains("InPast", StringComparison.Ordinal), "ViewAt must not return a live view for the past pane");
        // SetPane for past uses style 0 (no filter, no live style, no preview flags).
        Check(pastAdapter.Contains("HostLibrary.View, r.X, r.Y, (uint)r.Width, (uint)r.Height, 0)", StringComparison.Ordinal), "past pane must use style 0");
        Check(!pastAdapter.Contains("SetPaneFlags", StringComparison.Ordinal), "past pane must not set live preview/filter flags");
        // Past camera drag turns only _camera (Global's rotation).
        Check(shell.Contains("TurnPast(", StringComparison.Ordinal), "Shell.cs must route only camera drag from the past pane");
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
        host.ConfirmCurrent();
        view.Step(host, false);
        Check(view.ShowsPicture, "picture shows when slot is free");

        // All 4 panes taken -> past pane yields immediately and says so in one short sentence.
        view.SetRoom(hasSlot: false, fits: true);
        Check(!view.CanBindPane && !view.ShowsPicture, "must not bind when no slot is free");
        Equal(view.StatusSentence, PastView.NoSlotWords, "short sentence when 4 panes are full");

        // Slot becomes free again -> recovers automatically.
        view.SetRoom(hasSlot: true, fits: true);
        Check(view.CanBindPane && view.ShowsPicture, "must recover when slot frees up");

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
        Check(view.MissingEntry && !view.CanBindPane && !view.ShowsPicture && view.Drawn == null, "missing entry kept old image");
        Equal(view.StatusSentence, PastView.MissingEntryWords, "missing entry sentence");

        // Film stops / disappears -> must clear drawn and report reason.
        view.Select(1, host, UserEvent.Click("history"));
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
}
