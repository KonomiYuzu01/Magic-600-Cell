namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static IPartAdapter Strip { get; } = new StripAdapter();
}

/// <summary>The first step of solving: Target, Wanted and buffers, and the setups under them (readings solve.roles and
/// setup.rows).
/// Not in this build yet: its package writes it here, and answers <see cref="IPartAdapter.Part"/> once
/// <see cref="IShellAdapter.Missing"/> is null.</summary>
internal sealed class StripAdapter : IPartAdapter
{
}
