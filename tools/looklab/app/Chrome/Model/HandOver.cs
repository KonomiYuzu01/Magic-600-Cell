using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.78, revision 7): the sheet after a finished orbit. It reads the solver's own plan for the orbit that is
// next in their own order, and one press takes over what they ticked. It ticks nothing, names no orbit that the order does not name, and runs,
// prepares and locks nothing by itself. This file draws nothing.

// What the sheet needs of the window besides the plan's own host.
public interface IHandHost : IPlanHost
{
    // The tool that was taken over becomes the chosen one where the solver finds it, and has the keyboard there.
    void Chosen(PlanTool tool);
    void Lock(int orbit);
    void Say(string words);
}

// The question before roles go: what goes, in the host's words.
public sealed record HandQuestion(string Words);

public sealed class HandOver
{
    public const string OrbitKey = "orbit", NoteKey = "note", ToolKey = "tool", BuffersKey = "buffers", TickAct = "tick";
    public const string TickFirst = "tick the orbit first", TickNothing = "tick a line first", NothingNext = "No orbit of your order is left", TakeOver = "Take over", LockOrbit = "Lock orbit", NoMore = "Do not show this again",
        OneSide = "one buffer is not chosen", Confirm = "KN5:input.confirmation_required";
    private readonly OrbitPlan plan; private readonly IHandHost host;
    private SolveMoment? present;
    // The steps that finished an orbit, each once, whatever is undone and repeated later; and the orbits whose sheet waits for its moment.
    private readonly HashSet<(string Opening, long Order)> seen = new();
    private readonly List<int> waits = new();
    private (bool Orbit, bool Tool, bool Buffers) ticks;
    // What the ticks were made for. A line that says something else has no tick any more.
    private PlanNext? ticked;
    private PlanNext? next;
    private long version;

    public HandOver(OrbitPlan plan, IHandHost host) { (this.plan, this.host) = (plan, host); plan.Changed += Follow; }

    public event Action? Changed;
    // The sheet has something to show from now on.
    public event Action? Comes;
    public bool Open { get; private set; }
    // The orbits that the steps finished which the sheet stands for, and that are finished still.
    public IReadOnlyList<int> Orbits { get; private set; } = [];
    public HandQuestion? Question { get; private set; }
    public bool Waits => waits.Count > 0;
    public PlanNext? Next => next;
    public bool Empty => plan.Shown is { Order.Count: 0 };
    public string Title => Orbits.Count == 0 ? "Orbit done" : string.Join(", ", Orbits.Select(OrbitAtlas.Name)) + (Orbits.Count == 1 ? " is finished" : " are finished");

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present; present = receipt.Moment;
        if (present == null || present.Opening != was?.Opening || present.Mode != was.Mode) { Forget(); return; }
        if (present != was && Question != null) { Question = null; Safe.Raise(Changed); }
    }

    // Another solve is open, or none: no sheet of the one before stands or waits.
    public void Forget()
    {
        bool had = Open || waits.Count > 0; waits.Clear(); (Open, Orbits, Question, ticks, ticked, next) = (false, [], null, default, null, null);
        if (had) Safe.Raise(Changed);
    }
    public void Close() { present = null; seen.Clear(); Forget(); }

    // An orbit is finished. Only a new step of the solver's own brings the sheet: no undo or redo, no change of the line, no file and no reading.
    public void Finished(SolveEvent one)
    {
        if (one is not { Kind: SolveKind.OrbitFinished, Orbit: { } orbit, Receipt: { Changed: HistoryChange.Mechanical, Way: HistoryWay.Step, Outcome: CommandOutcome.Committed } receipt, Order: { } order }) return;
        if (receipt.Row is not { } row || row.StartsWith("session.", StringComparison.Ordinal) || row.StartsWith("file.", StringComparison.Ordinal) || one.Of is not { } at) return;
        // Of one step there may be several orbits, and each is told by itself.
        if (!seen.Add((at.Opening, order)) && !waits.Contains(orbit) && lastOrder != order) return;
        lastOrder = order; if (!waits.Contains(orbit)) waits.Add(orbit);
    }
    private long lastOrder = -1;

    // Once a step. busy: a loose step, a preview or a text that is being written stands, and the sheet does not come over it.
    public void Step(bool busy)
    {
        if (waits.Count == 0 || busy || !plan.Now) return;
        int[] done = waits.Where(orbit => plan.Tile(orbit)?.Finished == true).ToArray(); waits.Clear();
        // The solver turned the sheet off, or took the step back while it waited.
        if (plan.Told == false || done.Length == 0) return;
        (Open, Orbits, ticks, ticked, Question) = (true, done, default, null, null); Read(); Safe.Raise(Changed); Safe.Raise(Comes);
    }

    private void Follow()
    {
        if (!plan.Now) return;
        if (Open && Orbits.All(orbit => plan.Tile(orbit)?.Finished != true)) { Leave(); return; }
        if (Open) Orbits = Orbits.Where(orbit => plan.Tile(orbit)?.Finished == true).ToArray();
        Read(); if (Open) Safe.Raise(Changed);
    }

    private void Read()
    {
        next = plan.Next; version = plan.Shown!.Version;
        if (ticked == null) return;
        if (next?.Orbit != ticked.Orbit) (ticks, ticked) = (default, null);
        else ticks = (ticks.Orbit, ticks.Tool && next.Tool == ticked.Tool, ticks.Buffers && next.Buffers == ticked.Buffers);
    }

    public void Leave() { (Open, Orbits, Question, ticks, ticked) = (false, [], null, default, null); Safe.Raise(Changed); }

    // ----- the ticks -----

    public bool Ticked(string key) => key switch { OrbitKey => ticks.Orbit, ToolKey => ticks.Tool, BuffersKey => ticks.Buffers, _ => false };
    // Why a line has no tick now, or null. The note is only shown.
    public string? Why(string key) => key switch
    {
        OrbitKey => next == null ? NothingNext : null,
        ToolKey => next?.Tool is not { } tool ? "" : tool.Missing == true ? PlanWords.Missing : !ticks.Orbit ? TickFirst : null,
        BuffersKey => next?.Buffers is not { } pair ? "" : !pair.Whole ? OneSide : !ticks.Orbit ? TickFirst : null,
        _ => "",
    };
    private static readonly string[] Lines = [OrbitKey, ToolKey, BuffersKey];

    // A press on a tick, or Space: the line to go on to, which is the next one that has a tick.
    public string? Tick(string key)
    {
        if (Why(key) is { } why) { if (why.Length > 0) host.Say(why); return null; }
        ticks = key switch { OrbitKey => ticks.Orbit ? default : (true, false, false), ToolKey => ticks with { Tool = !ticks.Tool }, _ => ticks with { Buffers = !ticks.Buffers } };
        ticked = ticks.Orbit ? next : null; Question = null; Safe.Raise(Changed);
        return Lines.SkipWhile(line => line != key).Skip(1).FirstOrDefault(line => Why(line) == null);
    }

    // ----- what the solver presses -----

    // Everything that is ticked, in one act of the desk's history. What a switch lets go is asked once, and the answer is the solver's.
    public void Take() => Goes(false);
    public void Answer(bool yes) { if (Question == null) return; Question = null; if (yes) Goes(true); Safe.Raise(Changed); }

    private void Goes(bool confirmed)
    {
        if (!Open) return;
        if (next is not { } wanted || !ticks.Orbit) { host.Say(next == null ? NothingNext : TickNothing); return; }
        long saw = version; var taken = ticks;
        if (host.Prepare() is { } busy) { host.Say(PlanForm.TakeRow, busy); return; }
        // The keys on their way may have changed the plan or opened another solve: then nothing is taken over, and the solver looks again.
        if (!Open || present is not { } at || !plan.Now || plan.Shown is not { } shown || shown.Version != saw || ticks != taken || next != wanted) { host.Say(PlanForm.TakeRow, OrbitPlan.Meanwhile); return; }
        if (!confirmed)
        {
            SolveRoles? roles = (host.Read(SolveRailRequests.Roles, at) as SolveTold<SolveRoles>)?.Value;
            if (roles == null || present != at) { host.Say(PlanForm.TakeRow, SolveRail.NotRead); return; }
            string? goes = roles.Orbit != wanted.Orbit ? roles.LetGo() : taken.Buffers ? (roles with { Target = false }).LetGo() : null;
            if (goes != null) { Question = new($"Take over for {OrbitAtlas.Name(wanted.Orbit)}? {goes}"); Safe.Raise(Changed); return; }
        }
        SentCall sent = host.Send(PlanForm.TakeRow, PlanForm.Take(shown, wanted.Orbit, taken.Tool, taken.Buffers, confirmed), Expect.Opening(at.Opening));
        if (SolveHistory.NotRun(sent) is { } why)
        {
            // The host knows of a role that the window did not: its own words are the question.
            if (!confirmed && sent.Receipt is { Code: Confirm } refused) { Question = new(RowWords.Plain(refused.Message) ?? why); Safe.Raise(Changed); }
            else if (sent.Receipt == null) host.Say(PlanForm.TakeRow, why);
            return;
        }
        Leave();
        if (taken.Tool && ToolOf(sent.Receipt?.Tool) is { } tool) host.Chosen(tool);
    }

    // The tool of a receipt: what the host took over, at the version that stands now.
    public static PlanTool? ToolOf(string? json)
    {
        if (json == null) return null;
        try
        {
            using JsonDocument document = J.Parse(json); JsonElement of = document.RootElement;
            return of.TryGetProperty("module", out JsonElement module) ? PlanTool.Own(module.GetString()!) : PlanTool.Macro(of.GetProperty("record").GetString()!, of.GetProperty("version").GetInt64());
        }
        catch (Exception wrong) when (wrong is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { return null; }
    }

    // A press of its own: it closes the lock of the finished orbit, and of no other.
    public void Lock()
    {
        foreach (int orbit in Orbits) if (plan.Tile(orbit)?.Lock != OrbitLock.Whole) { host.Lock(orbit); return; }
        host.Say(Title + ", and locked already");
    }
    public bool Locked => Orbits.All(orbit => plan.Tile(orbit)?.Lock == OrbitLock.Whole);

    // The sheet comes no more, until the solver turns it on again on the map.
    public void Never() { if (plan.Set(PlanEdit.Told(false))) Leave(); }

    // ----- what it says -----

    public IReadOnlyList<PartLine> Rows()
    {
        if (!Open) return [];
        if (Empty) return [new("none", [new(PlanWords.NoOrder, PartCell.Dim, TextRole.Body)], Wraps: true)];
        if (next is not { } now) return [new("none", [new(NothingNext, PartCell.Dim, TextRole.Body)], Wraps: true)];
        int? left = plan.Tile(now.Orbit)?.Left;
        PartLine Line(string key, string label, string? says, string? note = null, bool warns = false)
        {
            var cells = new List<PartCell> { new(label, PartCell.Dim, TextRole.Label), new(says ?? "", warns ? PartCell.Warning : PartCell.Plain) };
            if (note != null) cells.Add(new(note, warns ? PartCell.Warning : PartCell.Dim, TextRole.Hint, End: true));
            string? why = Why(key); bool ticks = says != null && key != NoteKey;
            if (ticks && why is null or TickFirst) cells.Add(new("", why == null ? PartCell.Plain : PartCell.Off, Switch: Ticked(key) ? SwitchSign.On : SwitchSign.Off, Act: TickAct, Tip: why ?? "Space ticks this line", End: true));
            return new PartLine(key, cells, Stop: ticks, Wraps: key == NoteKey, Act: ticks ? TickAct : null, Tip: why is { Length: > 0 } ? why : null);
        }
        var (name, said, gone) = now.Tool is { } tool ? PlanWords.Of(tool) : ("", null, false);
        return
        [
            Line(OrbitKey, "Next in my order", OrbitAtlas.Name(now.Orbit), left is { } count ? PlanWords.Left(count) : null),
            Line(NoteKey, "Note", now.Note),
            Line(ToolKey, "Tool", now.Tool == null ? null : name, said, gone),
            Line(BuffersKey, "Buffers", now.Buffers is { } pair ? PlanWords.Words(pair) : null),
        ];
    }
}
