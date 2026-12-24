using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P3, the session's services: documents, recorder and views. The host's exports are declared in
/// HostLibrary.Services.cs.</summary>
internal interface IServicesAdapter : IShellAdapter
{
    /// <summary>The session's document store, or null while there is none.</summary>
    IDocumentStore? Documents => null;

    /// <summary>What reads a document's text as a script or a log, or null while there is none.</summary>
    IDocumentCompiler? Compiler => null;

    /// <summary>Whether the session's recorder runs, or null while there is none.</summary>
    bool? Recording => null;

    /// <summary>The main views the window draws now. Called when it changes and once at the start.</summary>
    void Views(bool global, bool local) { }
}

internal static partial class ShellAdapters
{
    public static IServicesAdapter Services { get; } = new ServicesAdapter();
}

/// <summary>Not in this build yet: P3 writes it here.</summary>
internal sealed class ServicesAdapter : IServicesAdapter
{
}
