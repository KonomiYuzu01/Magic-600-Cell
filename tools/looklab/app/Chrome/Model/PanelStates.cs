using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The five states a panel can be in besides ready (ADR-D01.33): each has its own word and glyph, and says why.
public enum PanelCondition { Ready, Empty, Loading, Error, Stale, Busy }

public sealed record PanelState(PanelCondition Condition, string Text);

// ADR-D03.10: what a busy panel says: what works there, and the job where one runs, so that the panel's ring shows
// the job's armed stop and its Cancel stops that job.
public sealed record PanelBusy(string Text, int? Job = null);

public sealed class PanelStates
{
    public static readonly IReadOnlyList<PanelCondition> Five = Array.AsReadOnly(new[] { PanelCondition.Empty, PanelCondition.Loading, PanelCondition.Error, PanelCondition.Stale, PanelCondition.Busy });
    private static readonly PanelState ReadyState = new(PanelCondition.Ready, "");
    private readonly Dictionary<string, PanelState> states = new(StringComparer.Ordinal);
    private readonly SortedSet<string> known = new(StringComparer.Ordinal);
    public IReadOnlyCollection<string> Known => known;
    public event Action? Changed;
    // A panel's own control asks: "retry" after an error, "refresh" when stale.
    public event Action<string, string>? Asked;

    public void Register(string id) => known.Add(id);
    public PanelState Of(string id) => states.TryGetValue(id, out PanelState? state) ? state : ReadyState;

    // ADR-D03.10: with two axes a panel's content (empty, loading, error, ready or stale) and its activity (idle or
    // busy) are kept apart, so a stale panel can be busy. A host turns this on. Off, the default, a panel has the one
    // state of ADR-D01.33 and Busy is one of its five, as it was.
    public bool TwoAxes { get; set; }
    // What a busy panel's Cancel asks of the host (Asked).
    public const string Cancel = "cancel";
    private readonly Dictionary<string, PanelBusy> busy = new(StringComparer.Ordinal);
    public PanelBusy? BusyOf(string id) => busy.TryGetValue(id, out PanelBusy? working) ? working : null;

    // The activity axis: what works in the panel, or null for idle. It leaves the content as it is.
    public void SetBusy(string id, string? text, int? job = null)
    {
        if (text == null) { if (busy.Remove(id)) Safe.Raise(Changed); return; }
        if (string.IsNullOrWhiteSpace(text)) throw J.Error(id, "a panel state says why");
        var next = new PanelBusy(text.Trim(), job);
        if (busy.TryGetValue(id, out PanelBusy? was) && was == next) return;
        busy[id] = next; Safe.Raise(Changed);
    }

    // The job whose stop Esc has armed (ADR-D03.53), or none: the ring of the panel that is busy with it draws armed.
    private int? armedJob;
    public int? ArmedJob { get => armedJob; set { if (armedJob == value) return; armedJob = value; Safe.Raise(Changed); } }
    public bool Armed(string id) => BusyOf(id) is { Job: int job } && job == armedJob;
    // What a dump or a check reads of a panel: its content, with "+busy" or "+armed" where something works there.
    public string Says(string id) => Id(Of(id).Condition) + (BusyOf(id) == null ? "" : Armed(id) ? "+" + EscArm.Word : "+busy");

    // ADR-D03.11: a tool slot's state on a panel's two axes. A refused or budget-stopped slot holds a ready result:
    // a refusal and a spent budget are answers, not faults, so neither is the error plate. A pending slot is the
    // activity's: busy, over whatever the content is (null: the content stays).
    public static (PanelCondition? Content, bool Busy) OfSlot(SlotState slot) => slot switch
    {
        SlotState.Pending => (null, true),
        SlotState.Empty => (PanelCondition.Empty, false),
        SlotState.Stale => (PanelCondition.Stale, false),
        SlotState.Error => (PanelCondition.Error, false),
        _ => (PanelCondition.Ready, false),
    };

    // Shows a tool slot's state on its panel. `says` is the slot's own sentence: a state that shows says why.
    public void SetSlot(string id, SlotState slot, string? says, int? job = null)
    {
        (PanelCondition? content, bool working) = OfSlot(slot);
        if (content is { } shown) Set(id, shown, shown == PanelCondition.Ready ? "" : says ?? "");
        SetBusy(id, working ? says ?? "" : null, job);
    }

    // Empty, loading and error take the content's place; stale and busy keep it in view under a banner.
    public static bool HidesContent(PanelCondition condition) => condition is PanelCondition.Empty or PanelCondition.Loading or PanelCondition.Error;
    public static string Word(PanelCondition condition) => condition.ToString();
    // The state's id where a specimen or a check names it.
    public static string Id(PanelCondition condition) => condition.ToString().ToLowerInvariant();
    // A sample reason of each state, for specimens: a state always says why.
    public static string Example(PanelCondition condition) => condition switch
    {
        PanelCondition.Empty => "Nothing here yet", PanelCondition.Loading => "Reading the session", PanelCondition.Error => "The file could not be read",
        PanelCondition.Stale => "Older than the committed state", PanelCondition.Busy => "A run is working here", _ => "",
    };
    // What the solver can do about it from the panel itself, or null.
    public static string? Action(PanelCondition condition) => condition switch { PanelCondition.Error => "retry", PanelCondition.Stale => "refresh", _ => null };

    public void Set(string id, PanelCondition condition, string text = "")
    {
        // ADR-D03.10: with two axes busy is the activity's, and the content stays what it was.
        if (TwoAxes && condition == PanelCondition.Busy) { SetBusy(id, text); return; }
        if (condition == PanelCondition.Ready) { if (states.Remove(id)) Safe.Raise(Changed); return; }
        // A state always says what it is about: an error its reason, a stale panel what it is older than.
        if (string.IsNullOrWhiteSpace(text)) throw J.Error(id, "a panel state says why");
        states[id] = new PanelState(condition, text.Trim()); Safe.Raise(Changed);
    }

    public void Clear() { if (states.Count == 0 && busy.Count == 0) return; states.Clear(); busy.Clear(); Safe.Raise(Changed); }
    public void Ask(string id, string action) => Safe.Raise(Asked, id, action);
}

// ADR-D03.10: a host's jobs on the panels' activity axis. A panel is busy with the job of its origin that started
// last and still runs. When none runs, a busy state that named a job is let go; one that names no job (a tool
// slot's, a specimen's) stays. The armed stop is the jobs' own (ADR-D03.53).
public static class PanelJobs
{
    public static void Show(PanelStates states, FeedbackModel jobs, IReadOnlyDictionary<string, string> panels)
    {
        foreach ((string origin, string panel) in panels)
        {
            // K2 P1: a job whose stop was asked still works until the host says that it ended.
            if (jobs.Tasks.LastOrDefault(t => t.Origin == origin && t.State is TaskState.Running or TaskState.Stopping) is { } running) states.SetBusy(panel, running.Name, running.Id);
            else if (states.BusyOf(panel) is { Job: not null }) states.SetBusy(panel, null);
        }
        states.ArmedJob = jobs.Armed;
    }

    // Cancel on a busy panel's tab. The panel's job stops, and the jobs say so themselves. A busy state that names no
    // running job is let go, and its sentence comes back. Null where there is nothing more to say.
    public static string? Cancel(PanelStates states, FeedbackModel jobs, string panel)
    {
        if (states.BusyOf(panel) is not { } busy) return null;
        if (busy.Job is int job && jobs.Cancel(job)) return null;
        states.SetBusy(panel, null); return "cancelled " + busy.Text;
    }
}

public enum LampState { Idle, Active, Attention }

// One readout cell of the top bar: its value, its expanded line and its lamp, each with words.
public sealed record ReadoutFact(string Value, string Detail, LampState Lamp, string LampSays);

public static class HistoryReadouts
{
    public static ReadoutFact Revision(MoveHistory h, int first)
    {
        string head = h.Cursor == 0 ? "start" : h.Entries[h.Cursor - 1].Id; bool partly = h.Inner > 0;
        return new ReadoutFact("r " + (first + h.Cursor).ToString("0000", CultureInfo.InvariantCulture),
            partly ? $"head {head}, {h.Inner} of its {h.Entries[h.Cursor - 1].Moves.Count} moves undone" : $"head {head}, whole",
            partly ? LampState.Attention : LampState.Idle, partly ? "an entry is partly undone" : "the committed state is whole");
    }

    public static ReadoutFact Position(MoveHistory h)
    {
        bool behind = h.Cursor < h.Entries.Count;
        return new ReadoutFact($"{h.Cursor}/{h.Entries.Count}", $"{h.Cursor} applied of {h.Entries.Count} kept, {h.Branches.Count} {(h.Branches.Count == 1 ? "branch" : "branches")}",
            behind ? LampState.Active : LampState.Idle, behind ? "behind the newest entry" : "at the newest entry");
    }

    // K2 P4: the place that the newest receipt gives, or none while no solve is open.
    public static ReadoutFact Position(HistoryPlace? at) => at == null ? new("0/0", SessionRows.NoSession, LampState.Idle, SessionRows.NoSession)
        : new($"{at.Cursor}/{at.Length}", $"{at.Cursor} applied of {at.Length} kept", at.Cursor < at.Length ? LampState.Active : LampState.Idle, at.Cursor < at.Length ? "behind the newest entry" : "at the newest entry");

    public static ReadoutFact Queue(int active) => new(active.ToString(CultureInfo.InvariantCulture), active == 0 ? "no script run waits" : $"{active} waiting or running",
        active > 0 ? LampState.Active : LampState.Idle, active > 0 ? "script runs are waiting or running" : "the run queue is empty");
}
