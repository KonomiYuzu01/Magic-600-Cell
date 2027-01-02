using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// A stretch of a cap's turns that a person marks and has checked with one press (owner, 31 December 2026, Q10.5). The answers
// stand in the menu's own order, unranked. It checks and nothing else: no turn, no offer of one and no choice comes of it.
public sealed class TwistStretch
{
    public const int Last = CutSlice.MenuItems - 1;
    public static readonly string Unread = $"Type two numbers from 0 to {Last}, as 12-20.";
    // The mark. Until a person makes one it is the whole menu.
    public int From { get; private set; }
    public int To { get; private set; } = Last;
    public event Action? Changed;

    // What was asked for last: the cap, its items, the answers so far, and why it ended before its last item.
    public int? Cap { get; private set; }
    public IReadOnlyList<int> Items { get; private set; } = Array.Empty<int>();
    public IReadOnlyList<SliceAnswer> Answers => answers;
    public bool Running { get; private set; }
    // Grows with each check that starts.
    public int Asked { get; private set; }
    private readonly List<SliceAnswer> answers = new();
    private (ulong Revision, ulong? Locks) over;
    private string? ended;

    public void Mark(int from, int to)
    {
        (int low, int high) = (Math.Clamp(Math.Min(from, to), 0, Last), Math.Clamp(Math.Max(from, to), 0, Last));
        if ((low, high) == (From, To)) return;
        (From, To) = (low, high); Safe.Raise(Changed);
    }

    // "12-20", "12 to 20" or "7", within the menu; null is anything else.
    public static (int From, int To)? Read(string text)
    {
        Match read = Regex.Match(text.Trim(), @"^([0-9]{1,2})(?:(?:\s*[-–]\s*|\s+to\s+|\s+)([0-9]{1,2}))?$", RegexOptions.CultureInvariant);
        if (!read.Success) return null;
        int from = int.Parse(read.Groups[1].Value, CultureInfo.InvariantCulture), to = read.Groups[2].Success ? int.Parse(read.Groups[2].Value, CultureInfo.InvariantCulture) : from;
        return from > Last || to > Last ? null : (Math.Min(from, to), Math.Max(from, to));
    }

    // Asks for the marked items at this cap and state, in place of what was asked for before. A sentence is why not.
    public string? Start(int? cap, ulong revision, ulong? locks)
    {
        if (cap == null) return "Name a cap first.";
        (Cap, Items, over, ended, Running) = (cap, Enumerable.Range(From, To - From + 1).ToArray(), (revision, locks), null, true);
        answers.Clear(); Asked++; Safe.Raise(Changed);
        return null;
    }

    public void Stop() { if (Running) End("Stopped"); }

    public void Forget() { (Cap, Items, Running, ended) = (null, Array.Empty<int>(), false, null); answers.Clear(); Safe.Raise(Changed); }

    // Once a frame while a check runs: one item is asked for at a time, and never while the turn that was let go waits for its own
    // answer (busy). Another cap, a step of the solve or other locks end it, and what is there stays, said to be of before.
    public void Step(int? cap, ulong revision, ulong? locks, bool busy, Func<int, int, SliceAnswer> ask)
    {
        if (Cap is not { } at || !Running && ended != null) return;
        if (cap != at) { End("Another cap is named"); return; }
        if ((revision, locks) != over) { End("A step was made"); return; }
        if (!Running || busy) return;
        SliceAnswer answer = ask(at, Items[answers.Count]);
        if (answer.State == SliceState.Pending) return;
        if (answer.State == SliceState.Gone) { End("A step was made"); return; }
        answers.Add(answer); Running = answers.Count < Items.Count; Safe.Raise(Changed);
    }

    private void End(string why)
    {
        Running = false;
        ended = answers.Count < Items.Count ? $"{why}: missing from {Items[answers.Count]} on, {PinnedMenu.Turn(Cap!.Value, Items[answers.Count])}" : why + ": this is from before";
        Safe.Raise(Changed);
    }

    public string Words => Cap == null ? "" : ended ?? $"{(Running ? "Checking" : "Checked")} {answers.Count} of {Items.Count} at {CapNaming.Cell(Cap.Value)}";

    // One row under the columns of the twist checks, with the item's number in the place of the try.
    public IReadOnlyList<string> Cells(int at)
    {
        string number = Items[at].ToString(CultureInfo.InvariantCulture), turn = PinnedMenu.Turn(Cap!.Value, Items[at]);
        if (at < answers.Count && answers[at].Check is { } check) return KeptChecks.Cells(new CheckRow(0, 0, Cap.Value, Items[at], check)).Skip(2).Prepend(turn).Prepend(number).ToArray();
        return new[] { number, turn, at < answers.Count ? answers[at].Word : Running ? "…" : "missing" };
    }
}
