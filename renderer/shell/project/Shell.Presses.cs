using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2 P4-02: what a press is judged by (<see cref="Presses"/>), and the keys of the preview on the screen, which the window
/// runs itself in the order of the session's keys.
/// </summary>
public partial class Shell
{
    /// <summary>What the solver sees now: the open solve, the revision that the views drew and the preview that a presented frame
    /// showed.</summary>
    internal Sight Seen() => new(_openRevision, _adoptedRevision,
        _session && _hostLibrary is { } library && library.KeyFacts(_host, out var facts) == HostLibrary.Ok ? facts.OnScreen : 0)
    {
        Working = repairPreview?.Stage.Working?.Id ?? 0,
    };

    /// <summary>What the session holds once the keys on their way have ended: its opening, its head and its pending preview. A
    /// head that the host does not name is none that anybody saw.</summary>
    internal Sight Stands()
    {
        ((ISessionHost)this).SettleKeys();
        var opened = _openRevision;
        if (!_session || _hostLibrary is not { } library)
        {
            return new(opened, _adoptedRevision, 0);
        }
        var head = library.PreviewReport(_host) == HostLibrary.Ok ? NumberIn(library.Answer(_host), "head_revision") : null;
        var pending = library.PreviewState(_host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(_host)) : null;
        return new(opened, head ?? ulong.MaxValue, pending?.Id ?? 0) { Working = pending?.Working?.Id ?? 0 };
    }

    private static ulong? NumberIn(string answer, string field)
    {
        using var document = JsonDocument.Parse(answer);
        return document.RootElement.TryGetProperty(field, out var value) && value.ValueKind == JsonValueKind.Number && value.TryGetUInt64(out var number)
            ? number : null;
    }

    /// <summary>A key of the preview goes down or up. With nothing in front of it its row runs now; behind a turn that still
    /// runs, or a key without its answer, it waits as the session's keys do, with the row and the sight of its press.</summary>
    internal void OwnKey(InputEventKey key, string name, Binding binding)
    {
        var facts = default(PressFacts);
        if (key.Pressed && _hostLibrary is { } library && _session && library.KeyFacts(_host, out facts) != HostLibrary.Ok)
        {
            GD.PushWarning($"m6h_press_facts: {library.LastError(_host)}");
            return;
        }
        var code = KeyChord.Code(key.PhysicalKeycode) ?? key.PhysicalKeycode.ToString();
        var input = new MotionKey(code, name, key.Pressed, key.Echo, _evidence == null ? EventLog.Now() : _received, facts, binding.Command) { Own = new OwnPress(name, binding, Seen()) };
        if (!D02.ShellMotion.TryQueue(input, SendTurn))
        {
            SendTurn(input, false);
        }
    }

    /// <summary>Why a click on the picture turned or picked nothing, at the edge of the view that was clicked.</summary>
    private void RefuseClick(ulong? view, string why, long at)
    {
        _evidence?.Evidence(7, at);
        if (_chrome?.Frame is { } frame && IsInstanceValid(frame))
        {
            frame.SayIn(view == HostLibrary.Local ? frame.Local : frame.Global, why, true);
        }
    }
}
