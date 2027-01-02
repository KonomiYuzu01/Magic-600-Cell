using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// One turn of a copy. A muted one keeps its place on the screen and is in no word.
public sealed record MacroBlock(SolveTurn Turn, bool Muted = false);

// Turns that stand in the phase, and muted blocks, go only by the solver's agreement, which names the phase and the macro. At: when
// it was asked; the second half of a double click agrees to nothing (SolveMacros.Deliberate).
public sealed record CopyQuestion(SolvePhase Phase, SolveMacro Macro, int Muted, long At)
{
    internal bool Empty => Phase is { Refusal: null, Turns: 0, Parts.Count: 0 };
    public string Text => (Muted == 0 ? "" : $"{SolveHistory.Counted(Muted, "muted block")} of the open copy {(Muted == 1 ? "goes" : "go")}. ")
        + (Empty ? $"Open a copy of {Macro.Name} in {SolveMacroWords.Part(Phase.Phase)}?" : $"{SolveMacroWords.Parted(Phase.Phase)} {(Phase.Turns is > 0 and var turns ? "has " + SolveHistory.Counted(turns, "turn") : "is not empty")}. Put a copy of {Macro.Name} there instead?");
    public string Argument => MacroBlocks.Over + Phase.Phase + ":" + SolveMacros.Of(Macro);
}

// The blocks of a copy (H1.5 b): macro.replace puts a macro into a phase of the draft, and each of its turns stands as one
// block. A change first drops the preview of before, then writes the phase without the muted blocks, then has the draft previewed
// anew; the blocks on the screen change only with the phase. The mutes are the window's own. SolveMacros asks and reads for it.
public sealed class MacroBlocks
{
    public const string CopyRow = "macro.replace", Prefix = "block:", Over = "over:", Moved = "there is no such block now", NotHere = "its turns are not of this puzzle",
        TooLong = "a macro of more than 2000 turns cannot be edited as blocks", Elsewhere = "the phase was changed elsewhere, so the blocks of the copy are closed";
    // The host lists the turns of a phase up to some 2,700; the blocks of a longer one could not be compared with it.
    public const int Most = 2000;
    private static readonly Regex Named = new(@"\Ablock:([0-9]{1,9}):(out|mute|move):([0-9]{1,5})(?::([0-9]{1,5}))?\z", RegexOptions.CultureInvariant);
    // The blocks on the screen, those of the phase's earlier words, which an undo brings back, and what is read of a copy.
    private MacroBlock[]? now;
    private readonly List<MacroBlock[]> states = new();
    private readonly List<MacroBlock> read = new(); private SolveMacro? copied;
    // A press names the blocks that it was drawn for.
    private long drawn;
    private (string Record, long Version, string Phase, long At)? opened;

    public string? Name { get; private set; }
    public string Phase { get; private set; } = "";
    public CopyQuestion? Asked { get; internal set; }
    // The chosen block, by its place.
    public int? At { get; private set; }
    public IReadOnlyList<MacroBlock> Blocks => now ?? Array.Empty<MacroBlock>();
    public bool Shown => now != null; internal bool Wants => copied != null;
    internal int Muted => Blocks.Count(block => block.Muted);

    public string Words => Name == null ? "" : now == null ? $"Reading the turns of {Name}" : $"Copy of {Name} in {SolveMacroWords.Part(Phase)}: {SolveHistory.Counted(now.Length - Muted, "turn")}"
        + (Muted == 0 ? "" : $". {SolveHistory.Counted(Muted, "muted block")} {(Muted == 1 ? "does not count, and goes" : "do not count, and go")} when this copy, the solve or the program closes");
    public static string Tip(MacroBlock block, int at) => $"Turn {SolveMacroWords.Number(at + 1)}{(block.Muted ? ", muted" : "")}: cell {CapNaming.Cell(block.Turn.Cell)}, {block.Turn.Turn}";
    public static string? WhyNot(SolveMacro macro) => macro.Refusal?.Why ?? (macro.Word!.Alphabet != "full" ? NotHere : macro.Word.Length > Most ? TooLong : null);

    public void Close()
    {
        (now, copied, Name, Phase, At, Asked, opened) = (null, null, null, "", null, null, null);
        states.Clear(); read.Clear(); drawn++;
    }

    public void Select(int at) { if (at >= 0 && at < Blocks.Count) At = at; }
    // The host made the copy: its turns are read, a page a frame.
    internal void Begin(SolveMacro macro, string phase, long at = 0) { Close(); (copied, Name, Phase, opened) = (macro, macro.Name, phase, (macro.Record, macro.Version, phase, at)); }
    internal bool JustOpened(SolveMacro macro, string phase, long at, long window) =>
        opened is { } o && o.Record == macro.Record && o.Version == macro.Version && o.Phase == phase && Muted == 0 && states.Count <= 1 && at - o.At < window;

    // One page. Why the turns cannot be read, or null.
    internal string? Step(ISolveReader reader, SolveMoment present)
    {
        SolveMacro asked = copied!; SolveAnswer<SolveTurn[]> answer = reader.Read(SolveRequests.Word(asked.Reference, read.Count), present);
        if (copied != asked) return null;
        if (answer is SolveUntold<SolveTurn[]> untold) { Close(); return untold.Reason.Why; }
        read.AddRange(((SolveTold<SolveTurn[]>)answer).Value.Select(turn => new MacroBlock(turn)));
        if (read.Count == asked.Word!.Length) { copied = null; Keep(read.ToArray(), null); }
        return null;
    }

    private void Keep(MacroBlock[] next, int? at) { if (states.Count > 0) opened = null; (now, At, Asked) = (next, at, null); drawn++; states.Add(next); }

    // The phase as the host has it now. After an undo the blocks of then come back; with a word that no block made, they go.
    internal string? Follow(IReadOnlyList<int>? letters)
    {
        if (now == null || letters != null && Letters(now).SequenceEqual(letters)) return null;
        if (letters == null || states.FindLast(one => Letters(one).SequenceEqual(letters)) is not { } then) { Close(); return Elsewhere; }
        (now, At) = (then, null); drawn++; return null;
    }
    private static IEnumerable<int> Letters(IEnumerable<MacroBlock> blocks) => blocks.Where(block => !block.Muted).Select(block => block.Turn.Letter);

    // The argument of a press: "out:3", "mute:3" or "move:3:0", for the blocks that stand now.
    public string Of(string what) => Prefix + SolveMacroWords.Number(drawn) + ":" + what;

    // The blocks as they are after a press, and the chosen one, or null where it is not for the blocks on the screen.
    private (MacroBlock[] Blocks, int? At)? After(string argument)
    {
        if (now == null || Named.Match(argument) is not { Success: true } press || press.Groups[1].Value != SolveMacroWords.Number(drawn)) return null;
        string what = press.Groups[2].Value; int at = int.Parse(press.Groups[3].ValueSpan), to = press.Groups[4].Success ? int.Parse(press.Groups[4].ValueSpan) : -1;
        if (at >= now.Length || to >= now.Length || (what == "move") != (to >= 0)) return null;
        List<MacroBlock> next = now.ToList(); MacroBlock block = next[at]; next.RemoveAt(at);
        if (what == "out") return (next.ToArray(), next.Count == 0 ? null : Math.Min(at, next.Count - 1));
        if (to < 0) to = at;
        next.Insert(to, what == "mute" ? block with { Muted = !block.Muted } : block);
        return (next.ToArray(), to);
    }
    public string? Why(string argument) => After(argument) == null ? Moved : null;

    // Drops the preview that is held and the one at work. Why one still stands, or null.
    internal static string? Drop(Func<string, string, string?> sent, Func<HostPreview?> preview) => preview() is not { } held ? HostPreview.Unread
        : new[] { held.Working?.Id, held.Id }.OfType<ulong>().Select(id => sent(SolveMix.CancelRow, PreviewWords.Named(id))).FirstOrDefault(why => why != null);

    // Why a press was not carried out, or why its preview was not made, or null.
    internal string? Change(string argument, Func<string, string, SentCall> send, Func<HostPreview?> preview)
    {
        if (After(argument) is not { } after) return Moved;
        // A call may end keys that go over to another solve, whose blocks these are not.
        string? Sent(string row, string args) => SolveHistory.NotRun(send(row, args)) ?? Why(argument);
        int[] letters = Letters(after.Blocks).ToArray();
        // Where only a muted block moved or went the word is the same, and so is its preview.
        if (Letters(now!).SequenceEqual(letters)) { Keep(after.Blocks, after.At); return null; }
        if (Drop(Sent, preview) is { } still) return still;
        string steps = letters.Length == 0 ? "" : $"{{\"kind\":\"word\",\"moves\":[{string.Join(",", letters.Select(letter => SolveMacroWords.Number(letter)))}]}}";
        if (Sent(SolveMacros.EmptyRow, $"{{\"phase\":\"{Phase}\",\"word\":{{\"recipe\":[{steps}]}}}}") is { } not) return not;
        Keep(after.Blocks, after.At);
        return letters.Length == 0 ? null : SolveHistory.NotRun(send(PreviewWords.BuildRow, SolveDraft.DraftRecord));
    }
}
