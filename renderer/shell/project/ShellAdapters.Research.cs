using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P8, research in a session of its own. The host's exports are declared in HostLibrary.Research.cs.
/// The seat's Feed and Send are the solving session's: nothing of research goes through them.</summary>
internal interface IResearchAdapter : IShellAdapter
{
    /// <summary>What the research pane reads, or null while there is none. Sample mode keeps the sample source.</summary>
    IResearchSource? Source => null;
}

internal static partial class ShellAdapters
{
    public static IResearchAdapter Research { get; } = new ResearchAdapter();
}

/// <summary>Not in this build yet: P8 writes it here, and reads Source in D02/ShellResearch.cs.</summary>
internal sealed class ResearchAdapter : IResearchAdapter
{
}
