using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static PreviewAdapter Preview { get; } = new();
}

/// <summary>The round of the ADR changes, P2: the preview in the two views, its slider and the part that commits it. <see cref="ShellPreview"/> has the
/// whole of it. This class gives it the receipts before the row of steps has them, since that reads what the pair of views says of its preview, and
/// takes the rows that are about what stands there.</summary>
internal sealed class PreviewAdapter : IShellAdapter
{
    private AdapterSeat? _seat;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellPreview.PartsOf(seat.Frame) is null) return;
        _seat = seat;
        seat.Feed.Received += ShellPreview.Took;
    }

    public void Detach()
    {
        if (_seat is { } seat) seat.Feed.Received -= ShellPreview.Took;
        _seat = null;
    }

    public bool Handles(string command, string? argument) => _seat != null && ShellPreview.Takes(command, argument);

    public string? Unavailable(string command, string? argument) => ShellPreview.Here is { } preview ? preview.Unavailable(command, argument) : SessionRows.NoSession;

    /// <summary>A question that nobody sees would wait and act later: the part comes into sight first.</summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat || ShellPreview.Here is not { } preview) return;
        if (command == CommitHand.PolicyRow) ShellAdapters.Reveal(seat, command, () => ShellPreview.PartsOf(seat.Frame)?.Commit, frame => frame.ShowPart(Parts.Commit), () => preview.Execute(command, argument, asked));
        else preview.Execute(command, argument, asked);
    }
}
