using System.Collections.Generic;

namespace Magic600.Chrome;

// K2 P4-09: which keys and pointer buttons are down, and whether an event of one counts. When the window loses the focus,
// every one of them is let go: its release may go to another window, or arrive here long after what it held has ended.
// Until such a key was let go once, its repeats and its release are nobody's; then its next press is a new one. The platform
// marks every repeat of a key that is down, wherever it went down, so a press that is no repeat is always new.
// A key is a positive number, a pointer button a negative one, and 0 is an event that names no key.
public sealed class HeldInput
{
    private readonly HashSet<long> down = new(), spent = new();

    public static long Button(long index) => -index;

    /// <summary>Whether the event acts here: false for whatever a key or a button does between its being let go by the
    /// window and by the hand.</summary>
    public bool Counts(long input, bool pressed, bool echo)
    {
        if (input == 0) return true;
        if (!pressed) { down.Remove(input); return !spent.Remove(input); }
        if (echo && !down.Contains(input)) { spent.Add(input); return false; }
        spent.Remove(input); down.Add(input);
        return true;
    }

    /// <summary>The window lost the focus: nothing that is down counts any more.</summary>
    public void LetGo() { spent.UnionWith(down); down.Clear(); }

    /// <summary>The gestures ended before their buttons came up, as by a reset of the view; the keys go on.</summary>
    public void LetGoOfPointer()
    {
        foreach (long input in down) if (input < 0) spent.Add(input);
        down.RemoveWhere(input => input < 0);
    }
}
