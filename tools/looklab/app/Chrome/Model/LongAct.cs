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

    /// <summary>One answer of m6h_act_state, or null: none runs.</summary>
    public static LongAct? Read(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        if (document.RootElement is not { ValueKind: JsonValueKind.Object } act) return null;
        long done = act.GetProperty("done").GetInt64(), total = act.GetProperty("total").GetInt64();
        return new LongAct(act.GetProperty("what").GetString()!, done > 0 && total > 0 ? done * 100 / total : null);
    });
}
