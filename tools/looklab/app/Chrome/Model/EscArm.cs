using System.Linq;

namespace Magic600.Chrome;

public enum EscStep { Nothing, Armed, Stopped }

// ADR-D03 A11 (ADR-D03.53; T5-Q11 (2), T1-K1, T5-K2; the owner's reading of ADR-D01.26): Esc arms, then stops. Esc first
// closes the innermost transient, and an Esc that closed something neither arms nor stops. With nothing open and a job
// running, the first Esc arms the stop of the job started last and stops nothing; any other input lets the arm go; the
// second Esc stops the armed job. The arm is kept on the feedback model (FeedbackModel.Armed), so the job's row, its
// ring and the key map's Esc cap draw one state. The host calls Press only when its Esc closed nothing.
public static class EscArm
{
    // The word an armed job's row and the armed keycap carry.
    public const string Word = "armed";
    public const string CancelTip = "Cancel this task (Esc arms the latest; Esc again stops it)";

    public static EscStep Press(FeedbackModel feedback)
    {
        TaskItem? latest = feedback.Tasks.LastOrDefault(t => t.State == TaskState.Running);
        if (latest == null) { feedback.Disarm(); return EscStep.Nothing; }
        if (feedback.Armed == latest.Id) return feedback.Cancel(latest.Id) ? EscStep.Stopped : EscStep.Nothing;
        return feedback.Arm(latest.Id) ? EscStep.Armed : EscStep.Nothing;
    }

    // What the notice says of each step; the key that did it is named by the key's own notice (KeyNotice).
    public static string ArmedWords(TaskItem job) => $"armed {job.Name}; the same key again stops it";
    public static string StoppedWords(TaskItem job) => $"stopped {job.Name}";
    // K2 P1: what is said after the second Esc asked a host for the stop. The job has stopped only once the host says so;
    // where the host did not take the stop, or the job ended by itself, the host's own line says it and this one is null.
    public static string? AskedWords(FeedbackModel feedback, TaskItem job) => feedback.Tasks.FirstOrDefault(t => t.Id == job.Id)?.State switch
    {
        TaskState.Cancelled => StoppedWords(job), TaskState.Stopping => $"stopping {job.Name}", _ => null,
    };
}
