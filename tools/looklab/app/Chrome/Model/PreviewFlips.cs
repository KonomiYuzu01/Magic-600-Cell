namespace Magic600.Chrome;

// ADR-D03.17 (C15) by a key: the row that flips the preview view's stage to its other state. Run by a key, the flip
// lasts while that key stays down, whatever the argument. Run without a key (the palette, a script), it stays until
// the row runs again: on or off says which, and no argument asks for the other of what it is. The row follows the
// control in the preview view: it needs a ready preview and a stage that shows one end.
public static class PreviewFlips
{
    public const string Row = "view.compare.flip";
    public const string NoPreview = "no preview is ready to compare";

    public static string? Reason(PreviewModel? stage, string? argument) =>
        ExploreState.ArgumentReason(argument) is { } why ? why
        : stage?.Pending is not { Status: PreviewStatus.Ready } ? NoPreview
        : stage.Side == PreviewSide.Both ? PreviewModel.FlipsNothing : null;

    public static bool Next(bool flipped, string? argument, bool byKey) =>
        byKey || (argument == null ? !flipped : argument is "on" or "true");

    // The key whose release ends a held flip: a key with modifiers is held by its last part, as a radial menu's is.
    public static string HeldBy(string key) => key[(key.LastIndexOf('+') + 1)..];

    // Runs the row on a stage: null where it changed nothing (refused), else what the frame says.
    public static string? Run(PreviewModel? stage, string? argument, bool byKey)
    {
        if (stage == null || Reason(stage, argument) != null) return null;
        stage.Flip(Next(stage.Flipped, argument, byKey));
        string shown = stage.Shown.ToString().ToLowerInvariant();
        return stage.Flipped ? (byKey ? "Flip held: showing " : "Flip on: showing ") + shown : "Flip off: showing " + shown;
    }
}
