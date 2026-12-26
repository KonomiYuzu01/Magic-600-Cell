namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static IPartAdapter Rail { get; } = new RailAdapter();
}

/// <summary>The orbits of the open solve over the two views (reading solve.roles).
/// Not in this build yet: its package writes it here, and answers <see cref="IPartAdapter.Part"/> once
/// <see cref="IShellAdapter.Missing"/> is null.</summary>
internal sealed class RailAdapter : IPartAdapter
{
}
