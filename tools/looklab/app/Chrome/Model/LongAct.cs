using System;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

/// <summary>K2: an act of the solver's that takes long, which the host does beside the frame (renderer/bridge/host/src/acts.rs):
/// the commit of a long word, its undo, a return over many entries. While it runs the host refuses whatever else needs the
/// solve, so the window says that of a row before it runs.</summary>
/// <param name="What">What runs, with its article: a long undo.</param>
/// <param name="Percent">How far it is, or null where the host does not count it.</param>
public sealed record LongAct(string What, long? Percent)
{
    public string Why => "the session is still busy with " + What;
    public string Line => "A" + What[1..] + " is running\u2026" + (Percent is { } percent ? " " + percent.ToString(CultureInfo.InvariantCulture) + "%" : "");
    public string Closes => "The window closes when " + What + " is done";

    // The rows that change only the window: its arrangement, its look, its keys and its sounds, which the overlay keeps by itself, and
    // the research, which is another session's. A name that ends in a point stands for all that begin with it.
    private static readonly string[] OfTheWindow =
    {
        "theme.", "token.", "density.", "type.", "motion.", "tuning.", "look.", "appearance.", "sound.", "reward.", "settings.show",
        "panel.", "pane.move", "work.", "layout.focus.toggle", "layout.maximise.toggle", "workspace.set",
        "palette.", "radial.", "keymap.", "keyboard.", "explore.", "research.",
    };

    /// <summary>Whether a row runs while an act does. What needs the session is refused then, and nothing is kept to be done later: a
    /// row runs only where it is a view's or one of those named here. An opening of another solve goes on beside the act.</summary>
    /// <param name="kind">The row's kind in the command table, or null for a row that it does not have.</param>
    public static bool Goes(string row, string? kind) =>
        kind == "view" && !Presses.OfPreview(row) || row is "job.stop" or "app.exit" or "app.reconnect" or "session.resume" or "session.history"
        || Array.Exists(OfTheWindow, own => own[^1] == '.' ? row.StartsWith(own, StringComparison.Ordinal) : row == own);

    /// <summary>The close of the window: it is asked for once, waits for the act that runs, and goes on once when that has ended.</summary>
    public sealed class Close
    {
        private bool waits;
        /// <summary>The solver closes the window while <paramref name="act"/> runs, or null: whether the close waits.</summary>
        public bool Asked(LongAct? act) => waits = act != null;
        /// <summary>What runs now: whether a close that waited goes on.</summary>
        public bool Goes(LongAct? act)
        {
            if (act != null || !waits) return false;
            waits = false; return true;
        }
    }

    /// <summary>One answer of m6h_act_state, or null: none runs.</summary>
    public static LongAct? Read(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        if (document.RootElement is not { ValueKind: JsonValueKind.Object } act) return null;
        long done = act.GetProperty("done").GetInt64(), total = act.GetProperty("total").GetInt64();
        return new LongAct(act.GetProperty("what").GetString()!, done > 0 && total > 0 ? done * 100 / total : null);
    });
}
