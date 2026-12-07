using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.17 (C15; T2-Q3 (1), T2-K1; D03-C-07): a free view can be pinned and returned to committed (ADR-D01.42). A
// free view shows the source its binding chip names. Whatever drives it (a History selection, the caret) offers it a
// source; a pinned view keeps its own until it is unpinned or returned to the committed state. Nothing here caps how
// many views there are or how many of them are pinned: the count of panes that draw is the core's alone.
// Two states compare by the preview view's held flip (PreviewModel.Flip). The split wipe needs two states drawn in
// one pane, which the core does not do yet, so its row reads unavailable with that reason.
public sealed class FreeViews
{
    public const string PinRow = "view.pin", ReturnRow = "view.committed", WipeRow = "view.compare.wipe";
    public const string WipeReason = "the split wipe needs two states drawn in one pane, a core change (ADR-D03.17); hold Flip in the preview view to compare two states";
    public const string NeedsView = "it needs a free view, such as history";
    public const string NeedsPin = "it needs a free view, and on or off after it, such as history on";
    public const string AlreadyPinned = "the view is already pinned", NotPinned = "the view is not pinned";
    public const string AlreadyCommitted = "the view already shows the committed state";

    private readonly Dictionary<string, ViewBinding> views = new(StringComparer.Ordinal);
    // Raised with the view that opened or closed, or whose source or pin changed.
    public event Action<string>? Changed;

    public IReadOnlyList<string> Open => views.Keys.OrderBy(id => id, StringComparer.Ordinal).ToArray();
    public ViewBinding? Of(string view) => views.TryGetValue(view, out ViewBinding? binding) ? binding : null;

    // A view opens on a source, or its host gives it one whatever its pin (a history that grew counts its moves again).
    public void Set(string view, ViewBinding source)
    {
        if (Of(view) == source) return;
        views[view] = source; Safe.Raise(Changed, view);
    }

    public void Close(string view) { if (views.Remove(view)) Safe.Raise(Changed, view); }

    // A driver's source. A pinned view keeps its own; the answer says whether the view took the source.
    public bool Drive(string view, ViewBinding source)
    {
        if (Of(view) is not { Pinned: false }) return false;
        Set(view, source with { Pinned = false });
        return true;
    }

    // view.pin's argument: the view, and on or off after it. The view alone asks for the other of what it has.
    public static (string View, bool? On)? PinArgument(string? argument)
    {
        string[] words = (argument ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        return words.Length == 1 ? (words[0], null)
            : words.Length == 2 && (words[1] == "on" || words[1] == "off") ? (words[0], words[1] == "on")
            : null;
    }

    public string? PinReason(string? argument) =>
        PinArgument(argument) is not { } asked ? NeedsPin
        : Of(asked.View) is not { } now ? NoSuch(asked.View)
        : asked.On == now.Pinned ? (now.Pinned ? AlreadyPinned : NotPinned) : null;

    // Pins or unpins a view. Null when done, with what it did in `said`, or why not.
    public string? Pin(string? argument, out string said)
    {
        said = "";
        if (PinReason(argument) is { } why) return why;
        (string view, bool? asked) = PinArgument(argument)!.Value; ViewBinding now = Of(view)!;
        bool on = asked ?? !now.Pinned;
        Set(view, now with { Pinned = on });
        said = $"View {view}: {(on ? "pinned to" : "unpinned from")} {now.SourceWords}";
        return null;
    }

    public string? ReturnReason(string? argument) =>
        string.IsNullOrWhiteSpace(argument) || argument.Trim().Contains(' ') ? NeedsView
        : Of(argument.Trim()) is not { } now ? NoSuch(argument.Trim())
        : now == ViewBinding.Committed ? AlreadyCommitted : null;

    // Returns a view to the committed state, unpinned. The next act of its driver moves it again.
    public string? Return(string? argument, out string said)
    {
        said = "";
        if (ReturnReason(argument) is { } why) return why;
        string view = argument!.Trim();
        Set(view, ViewBinding.Committed);
        said = $"View {view}: returned to the committed state";
        return null;
    }

    private static string NoSuch(string view) => $"no free view named {view} is open";
}
