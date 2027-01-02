using System;
using System.Collections.Generic;
using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>
/// ADR-D02.17 and CR-14 (build step B20): Local's cut slice in the shell. Local draws the outside layer filled and the
/// inside layer (the cap's inside set, read from <see cref="ShellTurn"/>'s twist row) as outlines at a smaller shrink,
/// clipped to a radius shell about the cap's pole; Global keeps its chain or chart. A held key splits Local into two
/// linked copies of the one view (<see cref="ViewPanes.Split"/>): the left draws the outside layer, the right the inside
/// layer, with the same camera, scale and shell. A second held key previews the twist as a ghost of the inside layer
/// (pattern.preview) and names it on release only; a blocked cap has no row, so no ghost, only B16's straddlers.
/// The keys are placeholders (row requests): <see cref="CutSlice.SplitKey"/> and <see cref="CutSlice.PreviewKey"/>.
/// </summary>
public static class ShellSlice
{
    private static (int Cap, ulong Revision, bool Row)? _inside;
    // LF1: the cap and pending revision whose inside layer the host holds.
    private static (int Cap, ulong Revision, bool Row)? _early;
    private static (int Cap, int Item, ulong Revision)? _ghost;
    private static HostLibrary.TwistRow? _previewRow;
    private static ulong _previewAt;
    // K2 P7: the solve's locks that the turn in the air and the last refusal were read under.
    private static ulong? _locks;
    private static ulong _revision;
    private static int _insideCount;
    private static int _code = HostLibrary.Ok;

    /// <summary>Live-window callbacks (wired by ShellChrome): what the window stands in, where a refused key is said, and the
    /// commit of a clear slice offer.</summary>
    internal static Func<SliceNow>? Window { get; set; }
    internal static Action<string>? Say { get; set; }
    internal static Func<string?>? LayerRevision { get; set; }
    internal static Action<string?, MenuTurn>? Commit { get; set; }

    /// <summary>The pure model: the split, the shell, the preview and the named twist.</summary>
    public static CutSlice Model { get; } = new();

    /// <summary>The stretch of the named cap's turns that a person has checked with one press (Q10.5); it never turns.</summary>
    public static TwistStretch Stretch { get; } = new();
    /// <summary>Starts it at the named cap, or says why not.</summary>
    public static string? CheckStretch() => ShellRaw.On ? SliceKeys.RawView : Stretch.Start(ShellJumble.Host?.Naming.Named, _revision, _locks);

    /// <summary>Whether the split key is held (Local's pane table holds two copies).</summary>
    public static bool Split => Model.Split;

    /// <summary>Set when the slots must be sent again (a held key, the inside layer or the ghost changed).</summary>
    public static bool Restyle { get; set; }

    /// <summary>Local's drawn panes: one slice pane, or the held split's two linked copies.</summary>
    public static IReadOnlyList<SlicePane> Panes(PaneSpec local) => Model.Panes(local);

    /// <summary>
    /// The palette's slice rows (JumbleHost's SliceRow, B32 findings): jumble.slice.split latches the held split on or
    /// off (a press and release of the held key also ends it), jumble.slice.shell sets the shell's outer radius.
    /// Answers why not, or null once carried out.
    /// </summary>
    public static string? Request(string row, string? argument)
    {
        if (ShellTurn.Cap is null)
        {
            return "Local draws no cap";
        }
        if (row == JumbleHost.ShellRow)
        {
            if (CutSlice.ParseShell(argument) is not double max)
            {
                return "it needs the shell's outer radius in radians, 0.05 to 3.14, or default";
            }
            Model.SetShell(max);
        }
        else
        {
            Model.ToggleSplit();
        }
        Restyle = true;
        return null;
    }

    /// <summary>
    /// The held keys, after the one router gave the key to the session (the chrome's keys and text focus come first).
    /// Shift with an arrow selects an item. Unmodified Down holds its preview through release. K2: <see cref="SliceKeys"/> says
    /// what a key does now, or in one sentence why it does nothing.
    /// </summary>
    public static bool Follow(InputEventKey key, HostLibrary library, IntPtr host, ulong revision)
    {
        var cap = ShellLocal.Plan.Framed ?? -1;
        var code = key.PhysicalKeycode is Key.Enter or Key.KpEnter ? "Enter" : KeyChord.Code(key.PhysicalKeycode);
        var (act, words) = SliceKeys.Of(Model, Now(revision), code, key.Pressed, key.Echo, key.ShiftPressed, key.CtrlPressed || key.AltPressed || key.MetaPressed);
        if (act == SliceAct.Pass || act == SliceAct.Say && Say == null) return false;
        if (act is SliceAct.Quiet or SliceAct.Say)
        {
            if (words != null) Tell(words);
            return true;
        }
        if (act is SliceAct.ItemUp or SliceAct.ItemDown)
        {
            Model.StepItem(act == SliceAct.ItemUp ? 1 : -1);
            return true;
        }
        if (act == SliceAct.Commit)
        {
            // One press is one turn, whatever the rules say of a repeat.
            if (key.Echo) return true;
            CommitReady(UserEvent.Key("Enter"), KeyChord.Code(key.PhysicalKeycode));
            return true;
        }
        if (act == SliceAct.Split) Model.HoldSplit();
        else if (act == SliceAct.Join) Model.ReleaseSplit();
        else if (act == SliceAct.Hold)
        {
            _previewRow = null;
            _previewAt = revision;
            if (ShellTurn.Cap != cap || ShellTurn.RowRevision != revision)
                Model.Press(cap, null, "Turn preview unavailable at this revision.");
            else if (ShellTurn.Row is not { } inside)
            {
                // K2 P7: a live solve knows more than that there is no row. Where pieces cross the cut, the release asks for them.
                var known = ShellJumble.Known(cap, revision);
                Model.Press(cap, null, ShellJumble.Solving ? Model.Bar(known) : null, ShellJumble.Solving && known == CapClass.Blocked && Model.Item != 0);
            }
            else if (Model.Item == 0)
                Model.Press(cap, 0); // I_a's identity has no sweep.
            else
            {
                if (Model.Item == 1) _previewRow = inside;
                else library.TwistTransform(host, (uint)cap, (ulong)Model.Item, out _previewRow, out _);
                var angle = ShellTurn.InsideFor(_previewRow, revision) != null ? _previewRow?.Angle : null;
                Model.Press(cap, angle, "Turn preview unavailable for this item.");
            }
            if (SliceKeys.Held(Model, cap) is { } none) Tell(none);
        }
        else
        {
            Finish(library, host, cap, revision);
        }
        Restyle = true;
        return true;
    }

    private static void Tell(string words)
    {
        if (Say is { } say) say(words);
    }

    /// <summary>Whether Enter in a view is Local's now (<see cref="SliceKeys.HasEnter"/>). row: the row of steps has something to make.</summary>
    public static bool HasEnter(ulong revision, bool row) => ShellJumble.On && SliceKeys.HasEnter(Model, Now(revision), row);

    private static SliceNow Now(ulong revision) => (Window is { } window ? window() : new SliceNow()) with
    {
        Raw = ShellRaw.On, Cap = ShellLocal.Plan.Framed, Revision = revision,
        Bar = ShellTurn.Cap is int cap && cap == ShellLocal.Plan.Framed && ShellTurn.Row is null ? BarOf(cap) : null,
    };

    // Why the cap has no turn preview, as Local's line says it.
    private static string? BarOf(int? cap) => ShellJumble.Solving ? Model.Bar(ShellJumble.Known(cap.Value, ShellTurn.RowRevision)) : null;

    private static void Finish(HostLibrary library, IntPtr host, int cap, ulong revision)
    {
        // The key came up with nothing under it (Shift let go before Down): the turn that is being checked stays.
        if ((Model.Previewing ?? Model.Barred) is not { } preview) return;
        if (preview.Cap != cap || _previewAt != revision)
        {
            Drop();
            Tell(SliceKeys.Gone);
        }
        if (Model.Release() is not { } twist || ShellJumble.Host is not { } chrome) return;
        if (chrome.CheckSliceTwist(twist, revision, out var owed) is { } reason)
        {
            Model.Refuse(reason, cap, revision);
            Tell(reason);
        }
        else if (owed is { } release)
        {
            string? layerRev = LayerRevision is { } read ? read() ?? "" : null;
            Model.Check(revision, release, System.Environment.TickCount64, layerRev);
            Judge(library, host, revision);
        }
    }

    /// <summary>Commits the clear slice offer once, only if the cap and revision on screen still match.</summary>
    public static bool CommitReady(UserEvent asked, string? code = null)
    {
        if (ShellRaw.On || Model.TakeReady(ShellTurn.Cap, _revision) is not { } offer || Commit is not { } send)
        {
            Tell(ShellRaw.On ? SliceKeys.RawView : SliceKeys.Moved);
            return false;
        }
        send(code, new MenuTurn(offer.Cap, offer.Item, offer.LayerRevision, asked));
        Restyle = true;
        return true;
    }

    /// <summary>K2 P7: asks for the verdict on the turn that was let go. The host answers at once, with the verdict or that it
    /// is pending; a worker of its own computes it, so no frame waits for one.</summary>
    private static void Judge(HostLibrary library, IntPtr host, ulong revision)
    {
        var asked = Model.Checking;
        Func<int, int, SliceAnswer> ask = (c, item) => Answer(library, host, revision, c, item);
        if (ShellJumble.Table is { } table) ask = table.Dial.Watching(ask);
        if (Model.Judge(ShellRaw.On ? null : ShellTurn.Cap, revision, ShellJumble.Host?.Checks,
            turn => turn.Revision == revision ? ask(turn.Twist.Cap, turn.Twist.Item) : Answer(library, host, turn.Revision, turn.Twist.Cap, turn.Twist.Item)))
        {
            Restyle = true;
            if (SliceKeys.Ended(Model, asked, ShellTurn.Cap, revision) is { } none) Tell(none);
        }
    }

    private static SliceAnswer Answer(HostLibrary library, IntPtr host, ulong revision, int cap, int item) => library.SliceCheck(host, revision, cap, item) switch
    {
        HostLibrary.Ok => SliceAnswer.Read(library.Answer(host), item),
        HostLibrary.Unavailable => SliceAnswer.Gone,
        _ => SliceAnswer.Failed,
    };

    /// <summary>K2 P7: whether a turn is previewed, asked for or checked in Local, whose puzzle then keeps its size.</summary>
    public static bool Previews => (Model.InAir ?? Model.Barred) != null;

    private static void Drop() => Model.Drop(ShellJumble.Host?.Checks);

    /// <summary>K2 P7: whether this Esc takes down the turn that is checked.</summary>
    public static bool Escape()
    {
        if (Model.Checking == null && Model.Ready == null) return false;
        Drop();
        return Restyle = true;
    }

    public static void FocusLost()
    {
        Model.ReleaseSplit();
        Drop();
        Restyle = true;
    }

    /// <summary>K2 P2: another solve is open; the named turn and the last refusal were the earlier one's.</summary>
    public static void Forget()
    {
        FocusLost();
        Model.Forget();
        Stretch.Forget();
    }

    public static byte[]? MovingAt(ulong revision) =>
        _ghost?.Revision == revision ? ShellTurn.InsideFor(_previewRow, revision) : null;

    /// <summary>
    /// Sends the inside layer (the slice channel) once per cap and revision, and the preview's transform while the
    /// preview key is held at an admissible cap (again after each adoption, which drops it), and while the turn that was let
    /// go is checked.
    /// </summary>
    public static int Apply(HostLibrary library, IntPtr host, ulong revision)
    {
        _revision = revision;
        // K2 P7: other locks are another verdict on each turn of the same state, so nothing of the earlier one stays.
        if (_locks != ShellJumble.Locks)
        {
            if (_locks != null)
            {
                if ((Model.Previewing ?? Model.Barred) != null) Tell(SliceKeys.Gone);
                Drop();
                Model.Retire();
                Restyle = true;
            }
            _locks = ShellJumble.Locks;
        }
        Judge(library, host, revision);
        // The host checks one turn at a time, so the one that was let go goes first.
        Func<int, int, SliceAnswer> askStretch = (cap, item) => Answer(library, host, revision, cap, item);
        if (ShellJumble.Table is { } table) askStretch = table.Dial.Watching(askStretch);
        Stretch.Step(ShellJumble.Host?.Naming.Named, revision, _locks, Model.Checking != null, askStretch);
        (int, ulong, bool)? inside = ShellTurn.Cap is int cap ? (cap, revision, ShellTurn.Row is not null) : null;
        if (inside != _inside)
        {
            var code = ShellTurn.SendInside(library, host, revision, out var count);
            if (code == HostLibrary.Unavailable)
            {
                // B18-04: the row was read at a head the host has not adopted yet; the layer sent for the adopted
                // revision stays, and the row's is sent once its revision is adopted.
            }
            else if (code != HostLibrary.Ok)
            {
                return _code = code;
            }
            else
            {
                (_insideCount, _inside) = (count, inside);
                Restyle = true;
            }
        }
        // LF1: after a committed press, the inside layer for the revision handed out too, held by the host for that
        // revision's adoption, so its first frame draws the new inside set, never the old one on the new poses.
        ShellTurn.NotePending(library, host, ShellStyle.PendingAfter(revision));
        (int, ulong, bool)? early = ShellTurn.Cap is int at && ShellTurn.PendingRevision != 0
            ? (at, ShellTurn.PendingRevision, ShellTurn.PendingRow is not null) : null;
        if (early is not null && early != _early && ShellTurn.SendPendingInside(library, host) == HostLibrary.Ok)
        {
            _early = early;
        }
        if ((Model.Previewing ?? Model.Barred) is { } held && (ShellRaw.On || ShellTurn.Cap != held.Cap || _previewAt != revision))
        {
            Drop();
            if (!ShellRaw.On) Tell(SliceKeys.Gone);
        }
        (int, int, ulong)? ghost = Model.InAir is { } shown && _previewRow is not null ? (shown.Cap, shown.Item, revision) : null;
        if (ghost != _ghost)
        {
            var code = ghost != null || _ghost?.Revision == revision
                ? ShellTurn.Preview(library, host, ghost != null ? _previewRow : null) : HostLibrary.Ok;
            if (code != HostLibrary.Ok)
            {
                return _code = code;
            }
            _ghost = ghost;
            Restyle = true;
            ShellJumble.Host?.Filter?.RefreshFields();
            ShellTint.RefreshFocus();
        }
        return _code = HostLibrary.Ok;
    }

    // The acceptance run of 8 December 2026 (A10): `named` is false while Local draws its default cap and no cap is named.
    // The slice's own state dump keeps its line as it was (named by default).
    public static string? Line(int? cap, bool named = true)
    {
        _said = (cap, named);
        return Words(false);
    }

    /// <summary>K2: the same line for a low view, of the cap that the whole one was asked for last.</summary>
    public static string? Brief => Words(true);
    private static (int? Cap, bool Named) _said;
    private static string? Words(bool brief)
    {
        (int? cap, bool named) = _said;
        return cap == null ? null : Model.Line(cap, ShellTurn.Cap == cap && ShellTurn.Row is null, named, System.Environment.TickCount64,
            BarOf(cap), brief);
    }

    /// <summary>Local's slots: 2 draws both layers (or the outside copy while split), 3 the inside copy.</summary>
    public static unsafe void Style(ref HostLibrary.ViewStyle style, uint slot, float[]? palette)
    {
        style.SliceMode = slot == 3 ? HostLibrary.SliceInside : Split ? HostLibrary.SliceOutside : HostLibrary.SliceBoth;
        style.SliceShrink = (float)CutSlice.Shrink;
        style.ShellMin = (float)Model.Shell.Min;
        style.ShellMax = (float)Model.Shell.Max;
        if (_ghost is null)
        {
            return;
        }
        // pattern.preview's cue, a ghost at reduced opacity, in the state.preview colour (palette entry 15).
        ReadOnlySpan<float> fallback = stackalloc float[] { 0.55f, 0.8f, 1.0f };
        for (var i = 0; i < 3; i++)
        {
            style.Ghost[i] = palette?.Length == 64 ? palette[60 + i] : fallback[i];
        }
        style.Ghost[3] = 0.5f;
    }

    /// <summary>The dump's slice row: the split, the ghost, the shell, the inside layer's size, the named twist, the
    /// refusal and Local's line.</summary>
    public static void Dump(Utf8JsonWriter json)
    {
        json.WriteStartObject("slice");
        json.WriteBoolean("split", Split);
        json.WriteBoolean("ghost", _ghost is not null);
        if (_ghost is { } ghost && _previewRow is { } row)
        {
            json.WriteNumber("ghost_item", ghost.Item);
            json.WriteNumber("ghost_angle", (double)row.Angle);
        }
        json.WriteNumber("shell_min", Model.Shell.Min);
        json.WriteNumber("shell_max", Model.Shell.Max);
        json.WriteNumber("shrink", CutSlice.Shrink);
        json.WriteNumber("inside", _insideCount);
        json.WriteNumber("code", _code);
        if (Model.Named is { } named)
        {
            json.WriteStartObject("named");
            json.WriteNumber("cap", named.Cap);
            json.WriteNumber("item", named.Item);
            json.WriteNumber("angle", named.Angle);
            json.WriteEndObject();
        }
        else
        {
            json.WriteNull("named");
        }
        json.WriteBoolean("checking", Model.Checking is not null);
        if (Model.Refusal is { } refusal) json.WriteString("refusal", refusal); else json.WriteNull("refusal");
        json.WriteString("line", Line(ShellTurn.Cap));
        json.WriteEndObject();
    }
}
