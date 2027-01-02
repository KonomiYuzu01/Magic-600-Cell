using System;
using System.Collections.Generic;
using System.Linq;
using System.Security.Cryptography;
using System.Text;

namespace Magic600.Chrome;

// K2 P7 (ADR-D01.58, Q9.2): which cells of a notebook run, and what of it stands under them. What must never happen here:
// - A cell starts by itself that prepares something, or of which nobody knows that it only reads. Only the solver's own edit of a cell that they ran
//   in this sitting starts one by itself. A turn, a commit, a step back, a reopening, another cell, Ctrl+Z and the end of a pause never do.
// - A result looks fresh after its text, the solve or a module that it imports changed, or one that comes late stands under a cell that it is not of.
// - A run that was stopped gives a result, or says a fault. Whatever ends a run before its time stops it (Halt), and nothing of a stopped one lands.
// This class starts nothing but through ICellHost, and no method of it chooses, commits or previews anything.

/// <summary>Where the solve stands. Opening: which opening of which solve. Revision: another word after each turn, commit, step back and change of what
/// a script reads, a lock among them, and the same one while only a preview comes or goes. State: the digest of the state at the step.</summary>
public sealed record SolveNow(string Opening, string Revision, long Step, string State);

/// <summary>A run that a cell asks for: the text and the solve that it is of. ByItself: the solver's edit asks for it and no press.</summary>
public sealed record CellRun(string Id, string Cell, string Module, string Text, string Digest, SolveNow At, bool ByItself);

/// <summary>How a run ended. Source, Step and State: the digest of the text that ran, and where the solve stood when it read it. Text: the result as the
/// solver reads it, or null for one that gave none, and Why then says it. Value: the digest of the whole value, where Text is not all of it.</summary>
public sealed record CellEnd(string Id, string Source, long Step, string State, string? Text, string? Why = null, string? Value = null);

public interface ICellHost
{
    /// <summary>Starts a run as a script runs, one at a time. Null, or why it does not start.</summary>
    string? Start(CellRun run);
    /// <summary>Ends a run. Its end comes as every other one.</summary>
    void Stop(CellRun run);
}

/// <summary>What the checker says of a text: that it only reads, that it does more, or that it cannot say.</summary>
public enum CellDoes { Reads, More, Unknown }

/// <summary>Why a result is an older one: another text, a turn, something else of the solve that a script reads, or a module that it may import.</summary>
[Flags]
public enum CellOld { None = 0, Text = 1, Turn = 2, Solve = 4, Import = 8 }

/// <summary>What stands under a cell beside its result. Runs and Waits are of a run to come; the older result stays meanwhile, and Old says so.</summary>
public sealed record CellNow(bool Runs, bool Waits, string? Why, CellOld Old)
{
    public const string Waiting = "waiting";
    public bool Dim => Old != CellOld.None || Runs || Waits || Why != null;
}

/// <summary>Whether cells run again after an edit, in all notebooks: the setting write.rerun (OwnSettings), on at first.</summary>
public sealed class RerunSetting
{
    public const string Id = "write.rerun";
    /// <summary>The one of this window.</summary>
    public static readonly RerunSetting Window = new();
    private bool on = true;
    public bool On { get => on; set { if (on == value) return; on = value; Changed?.Invoke(); } }
    public event Action? Changed;
}

/// <summary>What this window knows of the runs of its sitting, in whichever notebook. It is not the page's: a notebook that closes and opens again still
/// knows that a lock, or a change of an import, came after its result. The file has the step and the state only, so after a restart those two decide.</summary>
public sealed class CellSitting
{
    /// <summary>The one of this window.</summary>
    public static readonly CellSitting Window = new();
    // By a run that gave a result: the solve at which it was made, and the number of Imports then.
    internal readonly Dictionary<string, (SolveNow At, long Imports)> Made = new(StringComparer.Ordinal);
    /// <summary>It grows when an import changes.</summary>
    public long Imports { get; private set; }
    internal event Action? Changed;
    /// <summary>An import has another text by now, in whichever notebook it is used.</summary>
    public void ImportsChanged() => ImportChanged();
    internal void ImportChanged()
    {
        Imports++;
        Changed?.Invoke();
    }
}

public sealed class CellRuns
{
    /// <summary>So long after the last key a cell that only reads runs again, in seconds.</summary>
    public const double After = 0.6;
    public const string NoScript = "only a script runs", NoRoom = "the notebook has no room for this text", OfOther = "the run was of another text or state, so its result is not shown";

    // Imports: their number when it began. Stopped: it was told to end, and its end has not come. Nothing of it is taken any more.
    private sealed record Flight(CellRun Run, long Edit, long Imports, bool Stopped = false);
    private sealed record Due(string Digest, long Edit, double At);

    private readonly NotebookPage page;
    private readonly ICellHost host;
    private readonly RerunSetting rerun;
    private readonly CellSitting sitting;
    private readonly List<string> waiting = new();
    private readonly Dictionary<string, Due> due = new(StringComparer.Ordinal);
    // The cells that the solver ran in this sitting.
    private readonly HashSet<string> ran = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> failed = new(StringComparer.Ordinal);
    private readonly Dictionary<string, CellDoes> does = new(StringComparer.Ordinal);
    private Flight? flight;
    private SolveNow? now;
    private bool paused, closed;

    internal CellRuns(NotebookPage page, ICellHost host, RerunSetting rerun, CellSitting sitting)
    {
        (this.page, this.host, this.rerun, this.sitting) = (page, host, rerun, sitting);
        rerun.Changed += Switched;
        sitting.Changed += ImportChanged;
    }

    // The setting for all notebooks is another one: what was edited before does not run by it.
    private void Switched()
    {
        due.Clear();
        page.Tell();
    }

    /// <summary>The pause of this notebook, for as long as it is open. What was edited in it does not run after it.</summary>
    public bool Paused
    {
        get => paused;
        set
        {
            if (paused == value) return;
            paused = value;
            due.Clear();
            page.Tell();
        }
    }
    private bool Again => !paused && rerun.On && !closed;

    /// <summary>The run on its way, and the cells that wait behind it.</summary>
    public CellRun? Now => flight?.Run;
    public IReadOnlyList<string> Waiting => waiting;

    public CellNow Of(string id)
    {
        PageCell? cell = page.Find(id);
        return new CellNow(Lands(id), waiting.Contains(id), failed.GetValueOrDefault(id), cell == null ? CellOld.None : Old(cell));
    }

    private CellOld Old(PageCell cell)
    {
        if (cell.Result is not { } result) return CellOld.None;
        CellOld old = result.Source == cell.Digest && !page.Holds(cell.Id) ? CellOld.None : CellOld.Text;
        // Of a result of an earlier sitting nobody knows more than that no import changed in this one.
        bool known = sitting.Made.TryGetValue(result.Run, out var made);
        if (MayImport(cell.Text) && made.Imports != sitting.Imports) old |= CellOld.Import;
        if (now == null) return old | CellOld.Solve;
        if (result.Step != now.Step || result.State != now.State) return old | CellOld.Turn;
        return known && made.At != now ? old | CellOld.Solve : old;
    }

    // Whether a text may import a module. One without the word cannot.
    private static bool MayImport(string text) => text.Contains("import", StringComparison.Ordinal);

    // ----- the solver's own presses -----

    /// <summary>"Run": this cell, after one that the solver ran before. Null, or why it does not run.</summary>
    public string? Run(string id)
    {
        if (Refused(id) is { } why) return why;
        Queue(new[] { id });
        Go();
        return null;
    }

    /// <summary>The solver ran the cell's command by another way that gives it its inputs: its controls, its own key, the key that runs the last script once
    /// more. The run on its way is the cell's then, so that its result stands here. Null where the cell has another text by now, or another run.</summary>
    public CellRun? Took(string id, string digest)
    {
        if (Refused(id) != null || flight != null || page.Find(id) is not { } cell || cell.Digest != digest) return null;
        var run = new CellRun(Guid.NewGuid().ToString("N"), cell.Id, cell.Module, cell.Text, cell.Digest, now!, false);
        due.Remove(id);
        failed.Remove(id);
        ran.Add(id);
        flight = new Flight(run, cell.Edit, sitting.Imports);
        page.Tell();
        return run;
    }

    /// <summary>"Run from here": this script and every one below it, one at a time. It takes the place of the cells that wait.</summary>
    public string? RunFrom(string id)
    {
        if (Refused(id) is { } why) return why;
        waiting.Clear();
        Queue(page.Cells.SkipWhile(cell => cell.Id != id).Where(cell => cell.Kind == PageCellKind.Script).Select(cell => cell.Id).ToArray());
        Go();
        return null;
    }

    private string? Refused(string id) => closed ? NotebookPage.Closed : page.Find(id) is not { Kind: PageCellKind.Script } ? NoScript : now == null ? SessionRows.NoSession : page.Holds(id) ? NoRoom : null;
    // Whether a run is on its way whose result is for this cell as it stands, at whatever step it began.
    private bool Lands(string id) => flight is { Stopped: false } f && f.Run.Cell == id && f.Edit == page.Find(id)?.Edit && !page.Holds(id);

    private void Queue(IReadOnlyList<string> cells)
    {
        foreach (string id in cells)
        {
            due.Remove(id);
            // The very run that is asked for is on its way, at this step: it is the solver's from now on.
            if (Lands(id) && flight!.Run.At == now) flight = flight with { Run = flight.Run with { ByItself = false } };
            else if (!waiting.Contains(id)) waiting.Add(id);
        }
        // What runs by itself holds no press back, and neither does the run of an earlier step of a cell that is to run again.
        if (waiting.Count > 0 && flight is { } f && (f.Run.ByItself || waiting.Contains(f.Run.Cell))) Halt();
    }

    /// <summary>"Stop": the run ends, and nothing that waited runs.</summary>
    public void Stop()
    {
        Quiet();
        Halt();
        page.Tell();
    }

    private void Halt()
    {
        if (flight is not { Stopped: false } f) return;
        flight = f with { Stopped = true };
        host.Stop(f.Run);
    }

    private void Quiet()
    {
        waiting.Clear();
        due.Clear();
    }

    // ----- what happens around them -----

    /// <summary>The solve stands elsewhere, or no solve is open. Nothing runs by it, and what waited does not run any more.</summary>
    public void Turned(SolveNow? to)
    {
        if (to == now) return;
        bool other = to?.Opening != now?.Opening;
        now = to;
        Quiet();
        if (other)
        {
            ran.Clear();
            failed.Clear();
            if (flight is { } left) { flight = null; host.Stop(left.Run); }
        }
        page.Tell();
    }

    // The solver typed in a cell.
    internal void Typed(string id, double at)
    {
        Changed(id);
        if (Again && ran.Contains(id) && page.Find(id) is { Kind: PageCellKind.Script } cell && !page.Holds(id)) due[id] = new Due(cell.Digest, cell.Edit, at + After);
    }

    // A cell has another text or kind, or is gone, whatever did it.
    internal void Changed(string id)
    {
        due.Remove(id);
        failed.Remove(id);
        if (waiting.Contains(id)) waiting.Clear();
        if (page.Find(id)?.Kind != PageCellKind.Script) ran.Remove(id);
        if (flight is { } f && f.Run.Cell == id && !Lands(id)) Halt();
    }

    /// <summary>The text that the checker is to be asked for, or null: a cell would run again by itself if it only reads.</summary>
    public PageCell? Unchecked => due.Keys.Select(page.Find).FirstOrDefault(cell => cell != null && !does.ContainsKey(cell.Digest));

    /// <summary>It grows when an import changes. Who asks the checker keeps the number from then and gives it back with the answer.</summary>
    public long Imports => sitting.Imports;

    /// <summary>What the checker says of the text with this digest, asked at this number of Imports. An answer from before an import changed is none.</summary>
    public void Checked(string digest, CellDoes says, long imports)
    {
        if (imports != sitting.Imports) return;
        foreach (string gone in does.Keys.Where(one => !page.Cells.Any(cell => cell.Digest == one)).ToArray()) does.Remove(gone);
        does[digest] = says;
    }

    /// <summary>An import has another text by now. One call is for all notebooks of the window: what the checker said holds no more, what a script with an
    /// import gave is an older result, its run on the way is stopped, and what waits with one does not run unasked.</summary>
    public void ChecksGone() => sitting.ImportChanged();

    private void ImportChanged()
    {
        does.Clear();
        due.Clear();
        if (waiting.Any(id => MayImport(page.Find(id)?.Text ?? ""))) waiting.Clear();
        if (flight is { } f && MayImport(f.Run.Text)) Halt();
        page.Tell();
    }

    /// <summary>Once a frame, with the time in seconds: a cell whose time has come runs again, if it only reads.</summary>
    public void Tick(double at)
    {
        if (flight != null || waiting.Count > 0 || due.Count == 0) return;
        foreach (var (id, one) in due.Where(one => one.Value.At <= at).OrderBy(one => one.Value.At).ToArray())
        {
            PageCell? cell = page.Find(id);
            bool stands = cell != null && (cell.Digest, cell.Edit) == (one.Digest, one.Edit) && (cell.Result == null || Old(cell) != CellOld.None);
            // Nothing is known of it yet: it waits for the checker's word.
            if (stands && !does.ContainsKey(one.Digest)) continue;
            due.Remove(id);
            if (!stands || does[one.Digest] != CellDoes.Reads) continue;
            Start(cell!, true);
            page.Tell();
            return;
        }
    }

    /// <summary>A run ended. Whether its result stands under its cell now: one that fits no more is thrown away.</summary>
    public bool Ended(CellEnd end)
    {
        if (flight is not { } f || f.Run.Id != end.Id) return false;
        // The number of the text says more than the text: one that came back to its letters is another.
        bool lands = Lands(f.Run.Cell), stands = false;
        flight = null;
        if (lands && page.Find(f.Run.Cell) is { } cell)
        {
            if (end.Text == null) failed[cell.Id] = end.Why ?? "";
            else if ((end.Source, end.Step, end.State) != (f.Run.Digest, f.Run.At.Step, f.Run.At.State)) failed[cell.Id] = OfOther;
            else if (page.Give(cell.Id, new PageResult(end.Text, end.Value ?? Digest(end.Text), end.Step, end.State, end.Source, end.Id)) is { } why) failed[cell.Id] = why.Why;
            else
            {
                sitting.Made[end.Id] = (f.Run.At, f.Imports);
                stands = true;
            }
        }
        Go();
        return stands;
    }

    // The next cell that waits.
    private void Go()
    {
        while (flight == null && waiting.Count > 0)
        {
            string id = waiting[0];
            waiting.RemoveAt(0);
            if (page.Find(id) is { Kind: PageCellKind.Script } cell && Start(cell, false)) ran.Add(id);
        }
        page.Tell();
    }

    private bool Start(PageCell cell, bool byItself)
    {
        if (page.Holds(cell.Id)) { failed[cell.Id] = NoRoom; return false; }
        var run = new CellRun(Guid.NewGuid().ToString("N"), cell.Id, cell.Module, cell.Text, cell.Digest, now!, byItself);
        failed.Remove(cell.Id);
        flight = new Flight(run, cell.Edit, sitting.Imports);
        if (host.Start(run) is not { } why) return true;
        if (flight?.Run.Id == run.Id) flight = null;
        failed[cell.Id] = why;
        return false;
    }

    internal void Close()
    {
        Quiet();
        closed = true;
        rerun.Changed -= Switched;
        sitting.Changed -= ImportChanged;
        if (flight is { } left) { flight = null; host.Stop(left.Run); }
    }

    private static string Digest(string text) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(text))).ToLowerInvariant();
}
