using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The owner's answer Q1.4 of 31 December 2026 (it changes ADR-D01.36): one band over the top edge of the views names every special state that is
// on, each with the button that ends it. Nothing special, no band. A preview is no special state: every move by hand has one, and its bar
// says it. The order here is the band's.
public enum Special { SafeMode, Practice, Recording, Jumble, Explore, Filter, Past, Unread, Drawing }

/// <summary>One special state: what it is, more of it for the tooltip, the words of its button and what the button does, and its colour.</summary>
public sealed record BandState(Special Id, string Words, string Tip, string Exit, string ExitTip = "", string Colour = "severity.warning")
{
    /// <summary>W4.8: more that the band itself says, under the words, and the tooltip too.</summary>
    public string Under { get; init; } = "";
}

/// <summary>The special states that are on. Each part of the program says its own where it changes; the frame draws the band again only
/// when what it shows is another.</summary>
public sealed class StateBand
{
    private readonly SortedDictionary<Special, (BandState State, Action Leave)> on = new();
    public event Action? Changed;
    public IReadOnlyList<BandState> Shown => on.Values.Select(one => one.State).ToArray();
    public bool Has(Special id) => on.ContainsKey(id);

    /// <summary>What a part says of its state now; null: it is off.</summary>
    public void Say(Special id, BandState? state, Action? leave = null)
    {
        if (state == null) { if (on.Remove(id)) Safe.Raise(Changed); return; }
        bool same = on.TryGetValue(id, out var was) && was.State == state;
        on[id] = (state, leave ?? was.Leave ?? (() => { }));
        if (!same) Safe.Raise(Changed);
    }

    /// <summary>The state's button was pressed. A state that ended meanwhile has no button any more, and nothing happens.</summary>
    public bool Leave(Special id)
    {
        if (!on.TryGetValue(id, out var one)) return false;
        Safe.Raise(one.Leave);
        return true;
    }

    // ----- the words -----

    public static BandState? SafeMode(bool on, string line) => !on ? null
        : new(Special.SafeMode, line, "The next start uses them again, unless Shift is held then.", "Close the program", "Close, then start again without Shift");

    public const string OwnThings = "It has your things as they were when it was made. What you change here stays here.";

    /// <summary>window: the copy has this window for itself, and closing it is the way back. here: it is open in the place of the solve
    /// that it was made of. Neither: its folder was opened as any solve is. Row is what the button runs. own: whether the host says that the copy
    /// has customisations of its own. Only of such a copy is it true that every change stays in it.</summary>
    public static (BandState? State, string Row) Practice(bool on, bool window, bool here, bool? own = null)
    {
        (string row, string exit) = window ? ("app.exit", "Close this window") : here ? ("session.practice", "Back to your solve") : ("session.resume", "Open your solve");
        return (!on ? null : new(Special.Practice, "Practice copy: your own solve does not change", own == true ? OwnThings : "", exit, Colour: "accent.strong") { Under = own == true ? OwnThings : "" }, row);
    }

    public static BandState? Recording(bool on) => !on ? null
        : new(Special.Recording, "Recording your turns", "The turns that you make now go into the recording.", "Stop recording", Colour: "lamp.active");

    // The two differ in more than a word: one is the ordinary state, the other takes the solving numbers away.
    public static BandState? Jumble(JumbleState state) => !state.Mode ? null
        : state.LatticeFlag ? new(Special.Jumble, "Jumble: every piece fits the lattice", "The puzzle is the jumbled one. Every piece's pose is on the lattice.", "Turn Jumble off", Colour: "accent.strong")
        : new(Special.Jumble, "Jumble, off the lattice: N is undefined", "Some pieces are turned out of the lattice, so N and the solving numbers have no value.", "Turn Jumble off");

    public static BandState? Explore(bool on) => !on ? null
        : new(Special.Explore, "Explore: commits are paused", "Nothing that you try changes the solve.", "Resume commits");

    public static BandState? Filter((string Text, string Token, string More)? sign) => sign is not var (text, token, more) ? null
        : new(Special.Filter, text, more, "Show every piece", Colour: token);

    /// <summary>shown: what the view's own head says, as in "After step 12 of 30".</summary>
    public static BandState? Past(bool open, string shown) => !open ? null
        : new(Special.Past, "The past: " + (shown.Length == 0 ? shown : char.ToLowerInvariant(shown[0]) + shown[1..]), "The History view shows an earlier state. Turns go to the present one.", "Close the past view", Colour: "state.stale");

    /// <summary>The session holds a preview that cannot be shown: no bar has it, and it stands in the way of the next one.</summary>
    public static BandState? Unread(bool on, string words, string more, string colour) => !on ? null : new(Special.Unread, words, more, "Drop the preview", Colour: colour);

    public static BandState? Drawing(string? stale) => stale == null ? null
        : new(Special.Drawing, "A script's drawing is out of date", "Out of date: " + stale + ".", "Run it again", Colour: "state.stale");
}
