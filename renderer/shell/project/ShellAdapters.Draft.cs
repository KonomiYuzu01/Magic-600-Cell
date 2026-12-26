namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static IPartAdapter Draft { get; } = new DraftAdapter();
}

/// <summary>The second step of solving: Prepare, Core and Cleanup, and where the turning keys write (readings draft.phases and
/// input.route).
/// Not in this build yet: its package writes it here, and answers <see cref="IPartAdapter.Part"/> once
/// <see cref="IShellAdapter.Missing"/> is null.</summary>
internal sealed class DraftAdapter : IPartAdapter
{
}
