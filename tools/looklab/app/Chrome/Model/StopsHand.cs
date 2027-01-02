using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// What the hand does at the slider of the preview, by the pointer, a key or a row (ADR-D01.10 and ADR-D03.17). Which turn the views show is
// PreviewPair's, and where a stop lies is the form's. Two controls may draw the one slider (SliderPlace), and both have this one hand.
public sealed class StopsHand
{
    public const string ScrubRow = "view.preview.scrub", Before = "preview.side.before", After = "preview.side.after", Next = "preview.side.next", Third = "preview.side.both";
    /// <summary>Who holds the flip: the key, the part, or a row that was run without a key, which holds it until it runs again.</summary>
    public const string ByKey = "key", ByPart = "part", ByRow = "row";

    private readonly PreviewPair pair;
    // The preview whose grip the pointer holds.
    private ulong? held;
    private readonly HashSet<string> flips = new(StringComparer.Ordinal);

    public StopsHand(PreviewPair pair) => this.pair = pair;

    public PreviewPair Pair => pair;
    /// <summary>The pointer holds the grip. Another preview that comes meanwhile is not dragged on.</summary>
    public bool Drags => held != null && held == pair.Word?.Facts.Id && pair.Slider != null;

    // ----- the pointer -----

    /// <summary>The button goes down: on a stop the views go there at once and the grip is held. False in the middle, which is no stop.</summary>
    public bool Press(IPartForm form, PartSize size, float x, float y, UserEvent asked)
    {
        if (pair.Slider is not { } slider || Stops.Meant(form, size, slider, x, y, false) is not { } stop) return false;
        if (stop == slider.At) pair.Rests(); else if (pair.Move(Argument(stop), asked) != null) return true;
        held = pair.Word?.Facts.Id;
        return true;
    }

    public void Drag(IPartForm form, PartSize size, float x, float y, UserEvent asked)
    {
        if (!Drags) { Release(); return; }
        pair.Drag(Stops.Place(form, size, pair.Slider!.Value, x, y), asked);
    }

    /// <summary>The hand lets go. What came meanwhile may have taken the slider away, and the grip is between two stops no more all the same.</summary>
    public void Release() { pair.Rests(); held = null; }

    public string? Wheel(bool down, UserEvent asked) => pair.Move(Stops.Wheel(down), asked);

    // ----- the flip -----

    /// <summary>The views show the other end until the last of those who hold it lets go. A key that repeats while it is down holds on.</summary>
    public string? Hold(string by, UserEvent? asked)
    {
        if (!flips.Add(by)) return null;
        string? no = pair.Flip(true, asked); if (no != null) flips.Remove(by);
        return no;
    }
    public void LetGo(string by) { if (flips.Remove(by) && flips.Count == 0) pair.Flip(false); }
    /// <summary>The window lost the focus, or the part left the screen: no key and no button comes up there any more.</summary>
    public void Lost() { Release(); if (flips.Count == 0) return; flips.Clear(); pair.Flip(false); }

    // ----- the rows -----

    public static bool Handles(string row) => row is ScrubRow or PreviewFlips.Row or Before or After or Next or Third;

    /// <summary>Why the row does nothing now, or null.</summary>
    public string? Reason(string row, string? argument) => row switch
    {
        Third => PreviewPair.ThirdNotThere,
        PreviewFlips.Row => ExploreState.ArgumentReason(argument) ?? (pair.Slider == null ? PreviewFlips.NoPreview : null),
        _ when pair.Word == null => RepairPreview.NoPreview,
        ScrubRow when argument is not ("back" or "forward" or "start" or "end") && !uint.TryParse(argument, out _) => "it needs back, forward, start, end or the number of a turn",
        _ => null,
    };

    /// <summary>Runs the row; the answer is why nothing was done, or null. A key holds the flip, and who sees it come up calls LetGo(ByKey).</summary>
    public string? Run(string row, string? argument, UserEvent? asked)
    {
        if (Reason(row, argument) is { } why) { pair.Told(why); return why; }
        if (row == ScrubRow) return pair.Move(argument!, asked);
        if (row != PreviewFlips.Row) return pair.Side(row, asked);
        if (asked?.Kind == "key") return Hold(ByKey, asked);
        // A row that holds it for a preview that is gone by now holds nothing.
        if (!pair.Flipped) flips.Remove(ByRow);
        if (PreviewFlips.Next(flips.Contains(ByRow), argument, false)) return Hold(ByRow, asked);
        LetGo(ByRow);
        return null;
    }

    /// <summary>What a key does at the slider where the slider itself has the keyboard, as the key map has it while a preview stands; null for another key.</summary>
    public static string? KeyOf(string key) => key switch { "Left" => "back", "Right" => "forward", "Home" => "start", "End" => "end", _ => null };

    // ----- the words -----

    public string Number => pair.Slider is { } slider ? Stops.Number(slider) : "";
    /// <summary>What the views show now. Between two stops it is the turn that is on its way.</summary>
    public string Word => pair.Slider is not { } slider ? "" : pair is { Phase: > 0, Sight.Flags: PairFlags.After } ? "Turn " + Argument((int)Math.Floor(pair.Place) + 1) : Stops.Word(slider, pair.Sight, pair.Flipped);
    /// <summary>The share of the way at which the grip stands.</summary>
    public double Share => pair.Slider is { Steps: > 0 } slider ? pair.Place / slider.Steps : 0;
    /// <summary>What lies at this turn, or null where no slider stands or the pointer is at no stop.</summary>
    public string? Tip(int? at) => at is { } turn && pair.Slider is { } slider ? Stops.Tip(slider, turn, pair.Word?.Whole) : null;

    private static string Argument(int turn) => turn.ToString(System.Globalization.CultureInfo.InvariantCulture);
}

/// <summary>Where the slider of a preview that stands is seen: a preview never stands without one (ADR-D01.85). The part `stops` has it where that
/// part is on the screen. Everywhere else the part `commit` has it as a line, and that part stays in sight for as long as the slider is there
/// (Seating.InSight).</summary>
public sealed class SliderPlace
{
    private (string Opening, ulong Id)? of; private object? laid;

    /// <summary>The part that shows it, or null where neither is on the screen.</summary>
    public static string? Of(Func<string, bool> shows) => shows(Parts.Stops) ? Parts.Stops : shows(Parts.Commit) ? Parts.Commit : null;

    /// <summary>The part that is to come to the front now, or null. It comes once for each preview and each layout, so that a drawer which the solver
    /// closes stays closed. preview: its solve and its number, or null where no slider stands. layout: what the places follow from, and another one is not equal to it.</summary>
    public string? Brings((string Opening, ulong Id)? preview, object layout, Func<string, bool> shows)
    {
        if (preview == null || Of(shows) != null || of == preview && Equals(laid, layout)) return null;
        (of, laid) = (preview, layout);
        return Parts.Commit;
    }
}
