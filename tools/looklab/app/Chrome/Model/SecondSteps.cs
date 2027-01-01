using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// F8 and Shift+F8 (ADR-D01.86): what has the keyboard goes to the second window or comes back, and the keyboard goes from one window to the
// other. Both run the two rows of a surface and nothing else. A row that the solver binds to one of the two keys goes before them.
public static class SecondSteps
{
    public const string Send = "F8", Other = "Shift+F8", Choose = "Choose the notebook, a claim, the history or Help first: each can stand in the second window",
        Nothing = "nothing stands in the second window";
    public static readonly IReadOnlyDictionary<string, string> Words = new Dictionary<string, string>(StringComparer.Ordinal)
        { [Send] = "To the second window, or back from it", [Other] = "To the other window" };

    // The row that F8 runs. `second`: what stands in the second window; `at`: what has the keyboard here, where it may leave. Null where there is
    // nothing to send and nothing to bring back.
    public static (string Row, string Surface)? Row(string? second, string? at) =>
        at != null && at != second ? (Surfaces.ShowRow, at) : second != null ? (Surfaces.CloseRow, second) : null;
}
