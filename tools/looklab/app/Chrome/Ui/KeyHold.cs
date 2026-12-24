using System;
using Godot;

namespace Magic600.Chrome;

// A row that lasts while its key stays down (ADR-D03.17: the held flip by a key). The host says which key holds what;
// that key coming up ends it, and so does the window losing the focus or this node leaving the tree, so nothing stays
// held behind a key whose release never arrives. One hold at a time: a new one ends the one before.
public sealed partial class KeyHold : Node
{
    private string? held;
    private Action? release;
    public string? HeldKey => held;
    // K2 P0 (R4 of ADR-D03's acceptance): the window lost the focus, for a host whose own held keys (a radial menu's, the
    // key map's) must be let go with it.
    public event Action? FocusLost;

    public void Hold(string key, Action onRelease)
    {
        Release();
        held = PreviewFlips.HeldBy(key); release = onRelease;
    }

    // The flip's key: once the row has run by this binding's key, a flip that is on lasts until that key comes up.
    public void HoldFlip(Binding binding, PreviewModel? stage)
    {
        if (binding.Command == PreviewFlips.Row && stage is { Flipped: true }) Hold(binding.Key, () => stage.Flip(false));
    }

    public void Release()
    {
        if (held == null) return;
        Action? ended = release;
        held = null; release = null;
        Safe.Raise(ended);
    }

    public override void _Input(InputEvent input)
    {
        // The key that comes up is named as the keymap names a key that goes down, and its chord's key is compared.
        if (held != null && input is InputEventKey { Pressed: false } key && Keymap.KeyOf(Keymap.KeyName(false, false, false, OS.GetKeycodeString(key.Keycode))) == held) Release();
    }

    public override void _Notification(int what)
    {
        if (what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut) Release();
        if (what is (int)NotificationWMWindowFocusOut or (int)NotificationApplicationFocusOut) Safe.Raise(FocusLost);
    }

    public override void _ExitTree() => Release();
}
