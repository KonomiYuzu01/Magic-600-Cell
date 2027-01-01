using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P8, research in a session of its own: the live window (ResearchLive.cs). The host's exports are
/// declared in HostLibrary.Research.cs. The seat's Feed and Send are the solving session's: nothing of research goes through
/// them. Sample mode keeps the sample source (D02/ShellResearch.cs) and never gets here.</summary>
internal interface IResearchAdapter : IShellAdapter
{
    /// <summary>The claims that are typed and not saved. They are of the research and not of a solve: only the window's end loses them.</summary>
    IReadOnlyList<Loss> Unsaved { get; }
}

internal static partial class ShellAdapters
{
    public static IResearchAdapter Research { get; } = new ResearchAdapter();
}

internal sealed class ResearchAdapter : IResearchAdapter
{
    private ResearchLive? _live;

    public string? Missing => null;
    public IReadOnlyList<Loss> Unsaved => (_live?.Desk.Losing ?? []).Select(one => new Loss(one.Words, Of: one.Of)).ToArray();
    public bool Handles(string command, string? argument) => ResearchDesk.Handles(command, argument);
    public string? Unavailable(string command, string? argument) => _live is { } live ? live.Unavailable(command, argument) : ShellAdapters.NotBuilt;
    public void Execute(string command, string? argument, UserEvent? asked) => _live?.Execute(command, argument);

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is not { } library || D02.ShellResearch.Pane is not { } pane)
        {
            return;
        }
        _live = new ResearchLive(seat, library, pane);
        seat.Feed.Jobs.ResearchEnd = _live.Desk.EndOf;
    }

    // The desk asks the host only while something is on its way.
    public void Step(ulong adopted) => _live?.Desk.Step(Godot.Time.GetTicksMsec() / 1000.0);

    public void Detach()
    {
        _live?.Shut();
        _live = null;
    }
}
