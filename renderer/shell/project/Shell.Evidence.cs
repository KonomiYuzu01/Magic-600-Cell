using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

public partial class Shell
{
    private HostLibrary? _evidence;
    private System.Collections.Generic.Dictionary<long, long>? _downs;
    private long _received;

    // Read once, before host creation consumes the inherited pipe.
    private void BeginEvidence(HostLibrary library)
    {
        if (!D02.ShellJumble.Solving || System.Environment.GetEnvironmentVariable("M600_EVIDENCE") == null) return;
        _evidence = library;
        _downs = new();
    }

    // Once the adapters are attached: SessionLifecycle's start lets go of every listener that came before it.
    private void ListenEvidence()
    {
        if (_evidence is not { } library) return;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Happened += batch =>
        {
            foreach (var fact in batch)
                if (fact.Kind == SolveKind.PreviewShown && fact.Preview is ulong id)
                    library.Evidence(3, (long)id);
        });
        GetWindow().WindowInput += Heard;
        if (_chrome is not { } chrome) return;
        // The first layout was chosen before anybody listened, so it is told here.
        void Shown() => library.EvidenceNamed(2, chrome.Frame.OwnHolds(ResearchPane.PaneId) ? 1 : 0, chrome.Frame.Workspace);
        chrome.Frame.WorkspaceSelected += _ => Shown();
        Shown();
        chrome.HelpOpened = topic => library.EvidenceNamed(1, 0, topic);
        chrome.DensityChanged = (was, now) => library.Evidence(15, was, (ulong)now);
    }

    // An open list is a window inside this one that takes its events before _Input has them, so they are heard where every event comes in.
    private bool _heard;

    private void Heard(InputEvent input)
    {
        _heard = GetWindow().GetEmbeddedSubwindows().Any(list => list is Popup { Visible: true, Unfocusable: false });
        if (_heard) Received(input);
    }

    private void Received(InputEvent input)
    {
        var code = input switch
        {
            InputEventKey key => (long)key.PhysicalKeycode,
            InputEventMouseButton button => HeldInput.Button((long)button.ButtonIndex),
            _ => 0,
        };
        if (input is InputEventKey { Pressed: true, Echo: false } or InputEventMouseButton { Pressed: true })
        {
            _downs![code] = _received = EventLog.Now();
            _evidence!.Evidence(1, _received);
            return;
        }
        _received = 0;
        if (_downs != null && input is InputEventKey { Pressed: false } or InputEventMouseButton { Pressed: false })
            _downs.Remove(code, out _received);
        else if (input is InputEventKey { Echo: true }) _downs!.TryGetValue(code, out _received);
        _evidence!.Evidence(8, _received);
    }

    private void RunOwnKey(OwnPress own, long at)
    {
        var previous = _received;
        _evidence?.Evidence(8, _received = at);
        try { if (own.Turn != null) _chrome?.RunTurn(own); else _chrome?.RunOwn?.Invoke(own); }
        finally { _evidence?.Evidence(8, _received = previous); }
    }
}
