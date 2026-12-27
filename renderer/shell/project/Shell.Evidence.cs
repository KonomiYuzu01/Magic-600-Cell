using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

public partial class Shell
{
    private HostLibrary? _evidence;
    private long _received;

    // Read once, before host creation consumes the inherited pipe.
    private void BeginEvidence(HostLibrary library)
    {
        if (!D02.ShellJumble.Solving || System.Environment.GetEnvironmentVariable("M600_EVIDENCE") == null) return;
        _evidence = library;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Happened += batch =>
        {
            foreach (var fact in batch)
                if (fact.Kind == SolveKind.PreviewShown && fact.Preview is ulong id)
                    library.Evidence(3, (long)id);
        });
    }

    private void Received(InputEvent input)
    {
        if (input is InputEventKey { Pressed: true, Echo: false } or InputEventMouseButton { Pressed: true })
            _evidence!.Evidence(1, _received = EventLog.Now());
        else if (input is InputEventKey) _evidence!.Evidence(1, 0);
        else if (input is InputEventMouseButton) _evidence!.Evidence(8, _received);
    }

    private void RunOwnKey(OwnPress own, long at)
    {
        _evidence?.Evidence(8, at);
        try { _chrome?.RunOwn?.Invoke(own); }
        finally { _evidence?.Evidence(1, 0); }
    }
}
