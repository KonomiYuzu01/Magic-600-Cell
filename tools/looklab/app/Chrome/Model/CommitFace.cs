using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// What the part `commit` says at one moment (ADR-D01.9, .12 and .66), worked out of PreviewPair alone, so that what it says can be tested
// without a window. The colours are roles of the style (Model/PartStyle.cs). What the check said is CommitCheck's, and nothing here sums the two up.

/// <summary>Button: the words on the button, "Commit", "Commit 5/12", "Waiting" or "Out of date". On: a press commits what both views show, or asks
/// for its beginning. Tip: its keys, or why it is off. Said: what the preview is now. Lines: what the solver is told besides, what the last press did
/// not do first, each with its role. Lamp: the settle interval runs, or a picture is waited for. Cancel: what Esc does now, or null for nothing.</summary>
public sealed record CommitFace(string Button, bool On, string Tip, (string Text, string Role) Said, IReadOnlyList<(string Text, string Role)> Lines, bool Lamp, string? Cancel)
{
    public const string Waiting = "Waiting", OutOfDate = "Out of date";
    public const string Drops = "Put the preview away; the row of steps stays", Ends = "Stop working the word out; what stands stays", Lets = "Let the loose step go";

    /// <summary>keys: the keys of the commit, as the key map names them.</summary>
    public static CommitFace Of(PreviewPair pair, string keys)
    {
        PairNow now = pair.Now;
        // A key that is on its way is there for some frames only. The button does not flicker for it, and a press in that time is answered in words.
        string? refusal = pair.Barred;
        bool settles = PreviewWords.Settles(refusal) || refusal is PreviewPair.OneViewOnly or PreviewPair.HandOn or StepsModel.Early, step = now.Row is { State: not ShadowState.None }, on = !pair.Waits && refusal is null;
        string said = pair.Said.Text, button = pair.Waits ? Waiting : refusal == HostPreview.OutOfDate ? OutOfDate : pair.Button;
        string tip = pair.Waits ? pair.LetsGo ? said + "; it lets go by itself after some seconds" : said : on ? $"{button} ({keys})" : "Commit is off: " + refusal;
        var lines = new List<(string Text, string Role)>();
        void Say(string? text, string role) { if (!string.IsNullOrEmpty(text) && lines.All(line => line.Text != text)) lines.Add((text, role)); }
        Say(pair.Why, "severity.warning");
        // What is off for a moment shows by the lamp, and where nothing stands there is nothing that is held back.
        if (!pair.Waits && !settles && (pair.Holds || step) && !pair.Committed) Say(refusal, "state.stale");
        Say(now.Host?.Since, "state.stale");
        Say(pair.Rest, "ink.secondary");
        foreach (var (view, line) in pair.Hidden) if (line != null) Say($"{view}: {line}", "severity.warning");
        string? cancel = step ? Lets : now.Host?.Working != null ? Ends : pair.Holds && !pair.Committed && refusal != WordCommit.Runs ? Drops : null;
        return new CommitFace(button, on, tip, (said, Role(pair.Said.Colour)), lines, pair.Waits || settles && (pair.Holds || step), cancel);
    }

    /// <summary>The role of a colour that the older words name by its token.</summary>
    public static string Role(string token) => token == "text.dim" ? "ink.secondary" : token.Replace("chip.check_mode.", "state.check_", System.StringComparison.Ordinal);
    /// <summary>Whether it says the same. The lists of two faces are never one.</summary>
    public bool Same(CommitFace other) => this with { Lines = other.Lines } == other && Lines.SequenceEqual(other.Lines);
}
