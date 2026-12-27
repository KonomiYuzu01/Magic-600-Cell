using System;

namespace Magic600.Chrome;

// K2 hooks: the one scene value that the shell sets and the renderer will read.
public enum SceneKind { Solving, Looking, Display }

// Holds the active scene and tells listeners once per change. Solving is the default; Looking stands while ExploreState is on;
// Display has no entry path yet.
public sealed class SceneState
{
    public SceneKind Current { get; private set; } = SceneKind.Solving;
    public event Action<SceneKind>? Changed;

    public void Set(SceneKind scene)
    {
        if (Current == scene) return;
        Current = scene;
        Safe.Raise(Changed, scene);
    }

    public void Follow(ExploreState explore) => Set(explore.On ? SceneKind.Looking : SceneKind.Solving);
}
