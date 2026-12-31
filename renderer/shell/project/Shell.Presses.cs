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
        Working = repairPreview?.Stage.Working?.Id ?? 0, Clicking = D02.ShellPick.Picking, Clicks = D02.ShellPick.Count,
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
        return new(opened, head ?? ulong.MaxValue, pending?.Id ?? 0) { Working = pending?.Working?.Id ?? 0, Clicking = D02.ShellPick.Picking, Clicks = D02.ShellPick.Count };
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
            NoFacts(library, key.Echo);
            return;
        }
        var code = KeyChord.Code(key.PhysicalKeycode) ?? key.PhysicalKeycode.ToString();
        var input = new MotionKey(code, name, key.Pressed, key.Echo, _evidence == null ? EventLog.Now() : _received, facts, binding.Command) { Own = new OwnPress(name, binding, Seen()) };
        if (!D02.ShellMotion.TryQueue(input, SendTurn))
        {
            SendTurn(input, false);
        }
    }

    /// <summary>A turn of the menu by a held seat's second key, by Enter in Local or by a click on Local's line (no
    /// <paramref name="code"/>, and nothing comes up later). It has its turn among the presses, as a twist key has: it neither cuts the
    /// turn that still runs nor goes before the keys that wait.</summary>
    internal void TurnOfMenu(string? code, MenuTurn turn)
    {
        var name = turn.Asked.Input;
        var press = new MotionKey(code ?? name, name, true, false, _evidence == null ? EventLog.Now() : _received)
        {
            Own = new OwnPress(name, new Binding(name, Keymap.Global, JumbleTurnRow.Row, null, null), Seen()) { Turn = turn },
        };
        if (!D02.ShellMotion.TryQueue(press, SendTurn)) SendTurn(press, false);
        if (code == null) KeyCameUp(name);
    }

    /// <summary>The key of a press that the window took came up: that goes behind the press where it still waits.</summary>
    internal void KeyCameUp(string code)
    {
        var up = new MotionKey(code, code, false, false, EventLog.Now()) { Own = new OwnPress(code, new Binding(code, Keymap.Global, JumbleTurnRow.Row, null, null), default) };
        if (!D02.ShellMotion.TryQueue(up, SendTurn)) SendTurn(up, false);
    }

    /// <summary>A key that was a seat's and was let go alone, on which the solver's keyboard has a turn: one press and its release.
    /// In the private record both have the time at which the key went down, which is the press that the record knows.</summary>
    internal void Tap(InputEventKey key)
    {
        var qpc = _evidence == null ? EventLog.Now() : _received;
        foreach (var pressed in new[] { true, false }) Turn(new InputEventKey { Keycode = key.Keycode, PhysicalKeycode = key.PhysicalKeycode, Pressed = pressed }, qpc);
    }

    /// <summary>A row that takes the picked piece was asked for while a click has no answer yet: it has its turn once that is there.
    /// False where no click is on its way.</summary>
    internal bool BehindClick(OwnPress own) => _session && own.Seen.Clicking
        && D02.ShellMotion.TryQueue(new MotionKey(own.Key, own.Key, true, false, _evidence == null ? EventLog.Now() : _received) { Own = own with { Picks = true } }, SendTurn);

    /// <summary>What waits behind a running turn was pressed before this, so it goes first, in its order.</summary>
    internal void WaitingFirst() => D02.ShellMotion.Keys.First(() => FlushMotion());

    /// <summary>Presses that left the waiting keys without being sent: the window says which and why.</summary>
    private void GivenBack(System.Collections.Generic.IReadOnlyList<MotionKey> presses, string why)
    {
        if (MotionQueue.Unsent(presses, why) is { } words && _chrome?.Frame is { } frame && IsInstanceValid(frame)) frame.Say(words, true);
    }

    /// <summary>The host did not say what the solver saw at a press, so the press is not sent.</summary>
    private void NoFacts(HostLibrary library, bool echo)
    {
        var why = library.LastError(_host);
        GD.PushWarning($"m6h_press_facts: {why}");
        if (!echo) _chrome?.Frame.Say(ServiceAnswers.Plain(why), true);
    }

    private readonly KeyGroup _group = new();

    /// <summary>Whether the key is the second one of the session's group (<see cref="KeyGroup"/>). A field, a menu and a dialog keep
    /// their keys, and the group waits on.</summary>
    private bool SecondKey(InputEventKey key)
    {
        if (!_session || key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta or Key.None) return false;
        if (key is { Pressed: true, Echo: false }
            && !(_group.Open && _chrome?.Routes.Place() is null or InputPlace.View or InputPlace.Nowhere or InputPlace.Panel or InputPlace.OwnPanel)) return false;
        if (!_group.Takes(KeyChord.Code(key.PhysicalKeycode), key.Pressed, key.Echo)) return false;
        if (!key.Echo) Turn(key, _evidence == null ? EventLog.Now() : _received, null, true);
        return true;
    }

    /// <summary>A key that the session had nothing for: the first key of its group says what it waits for, a key that only ended the
    /// group says so, and so does a turning key with Ctrl still down from the key before. An Undo or a Redo that the session carried out is a
    /// use of the button that has this key (Q3.1).</summary>
    private void SayOfNothing(uint press, MotionKey key)
    {
        if (press != HostLibrary.PressNone && key.Chord == KeyGroup.First) _group.Close();
        if (_chrome?.Frame is not { } frame) return;
        if (press == HostLibrary.PressOther) frame.Tokens.ButtonNames.UseKey(key.Chord);
        if (key.Second) frame.Unsay(said => said == KeyGroup.Waits);
        if (press != HostLibrary.PressNone) return;
        if (key.Second) { if (KeyGroup.Ended(key.Chord) is { } ended) frame.Say(ended, true); }
        else if (key.Chord == KeyGroup.First) { if (_group.Open) frame.Say(KeyGroup.Waits); }
        else if (KeyGroup.Rolled(key.Chord) is var (bare, words) && D02.ShellTurn.ItemOf(bare) != null) frame.SayKey(words, true);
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
