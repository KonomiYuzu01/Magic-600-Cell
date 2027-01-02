using System.Globalization;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell.Editor;

namespace Magic600.Shell;

/// <summary>The runs of the cells (<see cref="CellRunner"/>) as the page has them.</summary>
internal sealed partial class NotebookAdapter
{
    private CellRunner? _runner;
    private SolveNow? _solve;

    private void Runs(AdapterSeat seat, EditorPanel panel, NotebookField field)
    {
        var runner = _runner = panel.Runner(() => _solve, job =>
        {
            if (seat.Feed.Jobs.Named(job.ToString(CultureInfo.InvariantCulture)) is { } one) seat.Feed.Jobs.Stop(one);
        });
        field.Host = runner;
        runner.Ended += Ended;
        runner.Changed += Told;
        runner.Knows += Knows;
        // Another way ran the cell's command: its controls, its key. The result is the cell's as long as it has that text.
        runner.Takes = (cell, digest) => field.All.Select(sheet => sheet.Page.Runs.Took(cell, digest)).FirstOrDefault(run => run != null);
        seat.Feed.Received += Turned;
        seat.Feed.Closed += NoSolve;
        ShellAdapters.Overlay.Session.Changed += Imports;
        Imports();
        if (seat.Feed.Last is { } last) Turned(last);
    }

    private void RunsNoMore()
    {
        if (_runner is { } runner)
        {
            runner.Ended -= Ended;
            runner.Changed -= Told;
            runner.Knows -= Knows;
            runner.Takes = null;
        }
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Turned;
            seat.Feed.Closed -= NoSolve;
        }
        ShellAdapters.Overlay.Session.Changed -= Imports;
        (_runner, _solve, _stands) = (null, null, null);
    }

    private void Ended(CellEnd end)
    {
        foreach (var sheet in _field?.All.ToArray() ?? []) sheet.Page.Runs.Ended(end);
    }

    // Asked for and answered at one number of imports: a change between the two makes the answer none.
    private long _asked;
    private void Knows(string digest, CellDoes does)
    {
        foreach (var sheet in _field?.All.ToArray() ?? []) sheet.Page.Runs.Checked(digest, does, _asked);
    }

    // An own copy or a module that an import uses has another text by now.
    private string? _stands;
    private void Imports()
    {
        if (_panel is not { } panel || panel.Stands is var now && now == _stands) return;
        bool first = _stands == null;
        _stands = now;
        if (!first) CellSitting.Window.ImportsChanged();
    }

    // Whatever a script can read has its number in the moment. One more change than that dims a result too soon, and never leaves an old one fresh.
    private void Turned(CommandReceipt receipt)
    {
        if (receipt.Moment is not { } at) return;
        _solve = new SolveNow(at.Opening, $"{at.Mode} {at.State} {at.Workspace} {at.Protection} {at.Digest}", receipt.Moves.Cursor, at.Digest);
        _field?.Turned(_solve);
    }

    private void NoSolve()
    {
        _solve = null;
        _field?.Turned(null);
    }

    /// <summary>One step of the window: a cell that the solver edited and that nobody knows of is asked about.</summary>
    public void Step(ulong adopted)
    {
        if (_runner is not { } runner || _field is not { } field || ShellAdapters.Services.Held() != null) return;
        foreach (var sheet in field.All)
        {
            if (sheet.Page.Runs.Unchecked is not { } cell) continue;
            _asked = sheet.Page.Runs.Imports;
            runner.Look(cell);
            return;
        }
    }

    public string? NoRun => ShellAdapters.Surfaces.Refuses(Surfaces.Editor, EditorPanel.CheckEntry);
    public CellAsks? Asks(string cell) => _runner?.Asks(cell);
    public void More(string cell) { if (_runner?.Share(cell) is { } why) Say(RowWords.Plain(why) ?? why, true); }

    public void Picture(int at) => Say("A picture cannot be added in this window yet.", true);
    public CellPicture Look(PageCell cell) => new(null, NotebookDesk.MissingPicture);
}
