using System;

namespace Magic600.Chrome;

// The Net and Strict of the part `commit` (ADR-D01.65 and .66): which of the two is in force, what the host's check said of the preview that stands,
// and the question before a change of it. Net looks at the end of a word, Strict at every turn of it. The window judges nothing, and what was not
// read, or was said of another word, of another state or under the other policy, is "unchecked". The words of the chip are CheckChipWords'. The
// lamp of the settle interval says nothing of the check (CommitFace.Lamp).
public sealed class CommitCheck
{
    public const string NotRead = "whether Net or Strict is in force is not read yet", Moved = "what was asked is no more; press again", NoSuch = "it needs net or strict";
    private readonly SolveOne<SolvePolicy> policy = new(SolveDraft.Policy);
    private SolveMoment? present;
    private DraftCheck? check;
    private ulong of;
    private int asked;

    public CheckMode? Mode => present == null ? null : policy.Shown?.Mode;
    /// <summary>The mode that the solver was asked about, until they answer, or null.</summary>
    public CheckMode? Asked { get; private set; }
    public event Action? Changed;

    public CheckResult Result => check is { } read && read.Id == of && present is { } at && read.Of(at) && read.Mode == Mode ? read.Passed ? CheckResult.Passed : CheckResult.Failed : CheckResult.Unchecked;

    /// <summary>The chip's words, or null while nothing is known.</summary>
    public (CheckMode Mode, CheckResult Net, CheckResult Strict)? Chip => Mode is not { } mode ? null
        : mode == CheckMode.Net ? (mode, Result, CheckResult.Unchecked) : (mode, CheckResult.Unchecked, Result);

    /// <summary>The question in the part, or null.</summary>
    public string? Question => Asked switch { CheckMode.Strict => "Check every turn on the way, not only the end?", CheckMode.Net => "Check only the end, not the turns on the way?", _ => null };

    /// <summary>The preview that stands, by its number. What was said of another one is no word about this, also while nothing can be read.</summary>
    public void Follow(ulong preview)
    {
        if (preview == of) return;
        (CheckResult was, of, check, asked) = (Result, preview, null, 0);
        if (was != Result) Safe.Raise(Changed);
    }

    /// <summary>One step of the window. answer: m6h_preview_result of the preview that stands (0 for none), asked for once for each preview and moment,
    /// and again for some steps where it does not read yet.</summary>
    public void Step(ISolveReader reader, SolveMoment? now, ulong preview, Func<ulong, string?> answer)
    {
        object? before = (Mode, Result, Question);
        if (now == null) { (present, check, of, asked, Asked) = (null, null, 0, 0, null); policy.Forget(); }
        else
        {
            if (present is not { } was || (was.Opening, was.Protection, was.Mode) != (now.Opening, now.Protection, now.Mode)) { policy.Due(); Asked = null; }
            bool again = now != present || preview != of;
            (present, of) = (now, preview);
            if (policy.Wants) policy.Step(reader, now);
            if (again) (check, asked) = (null, 0);
            if (preview != 0 && check == null && asked++ < PreviewPair.Tries) check = answer(preview) is { } said ? DraftCheck.Read(said, preview) : null;
        }
        if (!Equals(before, (Mode, Result, Question))) Safe.Raise(Changed);
    }

    /// <summary>The row `protection.policy.set`: net, strict or nothing for the other one asks first, and "yes:strict" agrees to what was asked. send gets
    /// the arguments of the one call. The answer is why nothing was done, or null.</summary>
    public string? Press(string? argument, Func<string, string?> send)
    {
        if (argument == SolveDraft.Stays) { Ask(null); return null; }
        if (argument?.StartsWith(SolveDraft.Agrees, StringComparison.Ordinal) == true)
        {
            if (Asked is not { } agreed || argument[SolveDraft.Agrees.Length..] != Name(agreed)) return Moved;
            Ask(null);
            return send($"{{\"policy\":\"{Name(agreed)}\",\"confirm\":true}}");
        }
        if (argument is not (null or "net" or "strict")) return NoSuch;
        if (Mode is not { } mode || policy.Wants) return policy.Untold?.Why ?? NotRead;
        CheckMode to = argument switch { "net" => CheckMode.Net, "strict" => CheckMode.Strict, _ => mode == CheckMode.Net ? CheckMode.Strict : CheckMode.Net };
        Ask(to == mode ? null : to);
        return to == mode ? mode + " is in force already" : null;
    }
    /// <summary>Why the row cannot run with this argument, or null.</summary>
    public string? Reason(string? argument) => Reason(argument, present);
    public static string? Reason(string? argument, SolveMoment? now) => argument is not (null or "net" or "strict" or SolveDraft.Stays or SolveDraft.Agrees + "net" or SolveDraft.Agrees + "strict") ? NoSuch : now == null ? SessionRows.NoSession : null;
    public static string Name(CheckMode mode) => mode.ToString().ToLowerInvariant();

    private void Ask(CheckMode? mode) { if (Asked == mode) return; Asked = mode; Safe.Raise(Changed); }
}
