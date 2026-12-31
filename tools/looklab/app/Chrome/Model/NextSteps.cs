using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// What the next undo and the next redo of the open solve do, in words, and after a press what it did and what is left (the
// owner's Q6.2 of 31 December 2026). The receipt names the two entries and counts the steps; what an entry was is read from the
// history's pages once and kept while the solve is open. This file draws nothing.
public sealed class NextSteps
{
    // How many entries the first reading of a solve takes. Later one is enough: the newest, which a commit made.
    public const int First = 50;
    // From this width of the window on, in heights of a control, the buttons have room for their words.
    public const int WordsFrom = 60;
    private readonly Dictionary<long, SolveEntry> known = new();
    private string? opening;
    private (long? Undo, long? Redo) at;
    // The two steps that the buttons were last given, the picture after which that was, and the two that a picture has shown.
    private (long? Undo, long? Redo) words, drawn;
    private long since;
    private readonly Func<long> pictures;
    private SolveHistoryPage? behind;
    private int changes;

    // Whether an entry that a button names has still to be read.
    public bool Due { get; private set; }
    public event Action? Changed;

    // `pictures` counts the frames that the window has drawn.
    public NextSteps(Func<long> pictures) => this.pictures = pictures;

    public static bool HasRoom(float width, float control) => width >= WordsFrom * control;

    // Each receipt. What an undo or a redo did, for the status line, or null for every other one.
    public string? Take(CommandReceipt receipt, Func<string, string?> label)
    {
        if (receipt.Moment?.Opening != opening) { known.Clear(); (words, drawn) = (default, default); }
        opening = receipt.Moment?.Opening;
        (at, behind) = (opening == null ? default : (Target(receipt.Moves.Undo), Target(receipt.Moves.Redo)), null);
        Give();
        changes++;
        Due = Missing;
        Safe.Raise(Changed);
        if (receipt is not { Outcome: CommandOutcome.Committed, Row: SessionRows.Undo or SessionRows.Redo, Way: HistoryWay.Undo or HistoryWay.Redo }) return null;
        bool back = receipt.Way == HistoryWay.Undo;
        // What was undone is what a redo would do now, and the other way round.
        string name = (back ? at.Redo : at.Undo) is { } entry && known.TryGetValue(entry, out SolveEntry? was) ? SolveHistoryWords.Name(was, label) : "1 step";
        string stand = $"{receipt.Moves.Cursor.ToString(CultureInfo.InvariantCulture)} of {SolveHistory.Counted(receipt.Moves.Length, "step")}";
        return back ? $"Undone: {name}, {stand} left" : $"Redone: {name}, now {stand}";
    }

    public void Close() { known.Clear(); (opening, at, words, drawn, behind, Due) = (null, default, default, default, null, false); changes++; Safe.Raise(Changed); }

    // The words of a button: its row alone where there is nothing to undo or redo.
    public string Words(bool undo, Func<string, string?> label) => (undo ? "Undo" : "Redo") + ((undo ? at.Undo : at.Redo) is not { } entry ? ""
        : ": " + (known.TryGetValue(entry, out SolveEntry? next) ? SolveHistoryWords.Step(next, label) : "1 step"));

    // The step that a button named in the last picture, for the press on it: other words are not seen before the next one. 0 names none.
    public long Named(bool undo) { Settle(); return (undo ? drawn.Undo : drawn.Redo) ?? 0; }

    private void Give() { if (at == words) return; Settle(); (words, since) = (at, pictures()); }
    private void Settle() { if (pictures() > since) drawn = words; }

    // Once a frame, while something is due and no turn moves: what the History dock has read already, or one page.
    public void Step(ISolveReader reader, SolveMoment? present, SolveHistoryPage? shown)
    {
        if (!Due || present == null) return;
        if (shown != null) Learn(shown);
        if (Missing)
        {
            int before = changes;
            SolveAnswer<SolveHistoryPage> answer = reader.Read(behind is { } last ? SolveRequests.History(false, SolveRequests.PageLimit, last) : SolveRequests.History(false, known.Count == 0 ? First : 1), present);
            // A key that ended under the reading has a receipt of its own, and what it left is read after that.
            if (changes != before) return;
            behind = null;
            if (answer is SolveTold<SolveHistoryPage> { Value: var page })
            {
                Learn(page);
                if (Missing && page.Next != null) { behind = page; return; }
            }
        }
        Due = false;
        Safe.Raise(Changed);
    }

    private bool Missing => at.Undo is { } undo && !known.ContainsKey(undo) || at.Redo is { } redo && !known.ContainsKey(redo);
    private void Learn(SolveHistoryPage page) { foreach (SolveEntry entry in page.Entries) known[entry.Entry] = entry; }

    // The entry that a receipt's hint for an undo or a redo names.
    internal static long? Target(string? hint)
    {
        if (hint == null) return null;
        using JsonDocument told = J.Parse(hint);
        return told.RootElement.TryGetProperty("target", out JsonElement target) && target.TryGetInt64(out long entry) ? entry : null;
    }
}
