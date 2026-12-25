namespace Magic600.Chrome;

// ADR-D03 A23 (D03-L-09; ADR-D01.19, .64): the typed orbit jump as a row. The rail's held key holds the jump while
// it is down. The row arms the same jump with no key held, so a key map can bind it and the finder finds it: the
// next two digits select the working orbit, and Esc lets go. An armed jump lets go by itself after its second
// digit, since no key is held whose release would; a pair that names no orbit is dropped and lets go as well.
public sealed class ArmedJump
{
    public const string Row = "orbit.jump";
    public const string NoArgument = "run it with no argument, then type the orbit's two digits";
    public const string NotShown = "the orbit rail is not shown";
    private readonly OrbitJump jump;
    private bool armed;

    public ArmedJump(OrbitJump jump) => this.jump = jump;

    /// <summary>True while the row holds the jump. A release from anywhere else ends it too.</summary>
    public bool Armed => armed && jump.Held;

    /// <summary>True while the key itself holds the jump.</summary>
    public bool KeyDown => !armed && jump.Held;

    /// <summary>Why the row cannot run, or null. It takes no argument, and it needs the rail on screen, which is
    /// where an armed jump is said.</summary>
    public static string? Reason(string? argument, bool railShown) => argument != null ? NoArgument : railShown ? null : NotShown;

    public void Arm() { jump.Hold(); armed = true; }

    public void LetGo()
    {
        if (Armed) jump.Release();
        armed = false;
    }

    /// <summary>The held key going down: its own hold takes the place of an armed one.</summary>
    public void Hold() { armed = false; jump.Hold(); }

    /// <summary>The held key coming up: it ends the jump, held or armed.</summary>
    public void Release() { armed = false; jump.Release(); }

    /// <summary>A digit for the jump, held or armed: the orbit that two digits name, or null.</summary>
    public int? Digit(int digit)
    {
        bool was = Armed;
        int? orbit = jump.Digit(digit);
        if (was && digit is >= 0 and <= 9 && jump.Typed.Length == 0) LetGo();
        return orbit;
    }
}
