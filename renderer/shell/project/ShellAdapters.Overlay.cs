using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2's packages C1 and C2, the solver's overlay over the product: layouts, keymap and theme. The host's exports are
/// declared in HostLibrary.Overlay.cs. The three functions are called once while the frame is made, before Attach, each
/// with what the product ships; the default gives it back unchanged. They run in sample mode too only where the overlay
/// is built, and a window in safe mode is never asked.
/// </summary>
internal interface IOverlayAdapter : IShellAdapter
{
    /// <summary>Whether this window started without the overlay.</summary>
    bool SafeMode => false;

    /// <summary>The layouts: the product's with the overlay's over them.</summary>
    WorkspaceSet Layouts(WorkspaceSet product) => product;

    /// <summary>The one key map: the product's with the overlay's over it. The frame, the palette, the sheet, the key map and
    /// the key sets all start from the answer.</summary>
    Keymap Keys(Keymap product, CommandRegistry registry) => product;

    /// <summary>Sets the overlay's theme values on the product's appearance.</summary>
    void Look(Appearance product) { }
}

internal static partial class ShellAdapters
{
    public static IOverlayAdapter Overlay { get; } = new OverlayAdapter();

    /// <summary>The overlay to lay over the product, or null: not built, or left out by safe mode.</summary>
    public static IOverlayAdapter? Laid => Overlay is { Missing: null, SafeMode: false } laid ? laid : null;
}

/// <summary>Not in this build yet: C1 writes it here, and C2 the parts it lays over the product.</summary>
internal sealed class OverlayAdapter : IOverlayAdapter
{
}
