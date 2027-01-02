using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// One copy of a macro at its version, by its rotation; 0 is the macro itself. Turns: its own length.
public sealed record MacroCopy(SolveMacro Macro, int Rotation, long Turns)
{
    public static MacroCopy Of(SolveMacro macro) => new(macro, 0, macro.Word?.Length ?? 0);
    public bool Is(MacroCopy? other) => other != null && (other.Macro.Record, other.Macro.Version, other.Rotation) == (Macro.Record, Macro.Version, Rotation);
}

// What "Keep as macro" would save, before the press: Words names it with its number of turns, and with the macro's where the two differ.
public sealed record KeepOffer(SolveVariant Of, string Args, long Turns, string Words);

// Window package P6, P6.19 (ADR-D01.8 and .68): a copy that the solver laid, the inverse of a macro, or the copy after a reference word becomes a
// macro of its own (macro.variant.create). The engine checks the copy and gives it a name, which its answer does not say. So the library is
// read whole before and after, and the new one is the macro that was not there and says that it was made so. It draws nothing.
public sealed class MacroKeeps
{
    public const string Row = "macro.variant.create", Busy = "a macro is being kept already", NotFound = "It was kept, and the shelf does not say which one it is: look for it there.";

    private sealed record Going(KeepOffer Offer, IReadOnlySet<string> Before, UserEvent By, bool Drawn = false, bool Sent = false, ulong? Job = null, bool Kept = false);
    private Going? going;

    // What is being kept, from the press until the new macro is found. It stands on the screen before the engine is asked, which can take a while.
    public string? Words => going is { } one ? "Keeping " + one.Offer.Words : null;
    public bool Runs => going != null;
    // Whether the next frame sends it: one frame has shown it.
    public bool Due => going is { Drawn: true, Sent: false };
    internal bool Seeks => going is { Kept: true };

    private static KeepOffer Offer(SolveMacro macro, VariantWay way, int rotation, string transform, long turns)
    {
        var of = new SolveVariant(macro.Record, macro.Version, way, rotation); long own = macro.Word?.Length ?? 0;
        return new(of, $"{{\"macro\":{macro.Reference},\"transform\":{transform}}}", turns, $"{SolveMacroWords.Variant(of)}, {SolveHistory.Counted(turns, "turn")}{(turns == own ? "" : $"; {macro.Name} has {SolveMacroWords.Number(own)}")}");
    }
    public static KeepOffer Copy(MacroCopy copy) => Offer(copy.Macro, VariantWay.Rotation, copy.Rotation, $"{{\"rotation\":{SolveMacroWords.Number(copy.Rotation)}}}", copy.Turns);
    public static KeepOffer Inverse(SolveMacro macro) => Offer(macro, VariantWay.Inverse, 0, "\"inverse\"", macro.Word?.Length ?? 0);
    // R undone, the macro, R. word is what macro.add takes: a word, or another macro at its version.
    public static KeepOffer After(SolveMacro macro, string word, long turns) => Offer(macro, VariantWay.Reference, 0, $"{{\"reference\":{word}}}", 2 * turns + (macro.Word?.Length ?? 0));

    public void Begin(KeepOffer offer, IEnumerable<string> before, UserEvent by) => going = new(offer, before.ToHashSet(StringComparer.Ordinal), by);
    public void Forget() => going = null;
    // A frame was drawn with its words.
    internal void Draw() { if (going is { Drawn: false } one) going = one with { Drawn = true }; }

    // Sends it, once. Why it did not run, or null.
    internal string? Send(Func<string, string, UserEvent, SentCall> send)
    {
        Going one = going!; going = one with { Sent = true };
        SentCall sent = send(Row, one.Offer.Args, one.By);
        // The solve was left under the call.
        if (going == null) return null;
        if (SolveHistory.NotRun(sent) is { } why) { going = null; return why; }
        going = going with { Job = sent.Job, Kept = sent.Receipt != null };
        return null;
    }

    // The receipt of a call that ran on. Why it did not run, or null.
    internal string? Take(CommandReceipt receipt)
    {
        if (going is not { Sent: true, Kept: false } one || receipt.Row != Row || one.Job is { } job && receipt.Job != job) return null;
        if (receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect) { going = one with { Kept = true }; return null; }
        going = null;
        return receipt.Outcome == CommandOutcome.Unknown ? SessionFeed.OutcomeUnknown : receipt.Message ?? SolveAction.NotNow;
    }

    // The library is read whole again: the new macro, or null where not exactly one is new and made so.
    internal (SolveMacro? Macro, UserEvent By) Find(IReadOnlyList<SolveMacro> library)
    {
        Going one = going!; going = null;
        SolveMacro[] made = library.Where(macro => !one.Before.Contains(macro.Record) && macro.Origin?.Variant == one.Offer.Of).ToArray();
        return (made.Length == 1 ? made[0] : null, one.By);
    }
}
