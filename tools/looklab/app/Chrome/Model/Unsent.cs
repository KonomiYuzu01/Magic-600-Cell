using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

/// <summary>K2 A-11: the solver's texts on their way to the session, and the one place of those that it cannot take yet because a
/// long act has it. Every text that goes when the solver leaves a field, or with each change of it, goes through here: at once where
/// the session is free, and otherwise once it is, in the order in which the places first gave one. The field goes on meanwhile, and
/// what is typed on in a place takes the place of what it gave before. Each text says itself which solve it is for
/// (<see cref="Expect"/>), so that it can go to no other.</summary>
public sealed class Unsent
{
    public const string Busy = "the session is busy";

    // Send gives the session the text: why it has to wait, or null once it is done with. Then the session has it, or its place has
    // it with the reason of a refusal.
    private sealed record Text(object Place, string Name, string Words, Func<string, string?> Send);
    private readonly List<Text> texts = new();
    private string? why;
    private bool goes;

    /// <summary>Why a text waits, or null: none does.</summary>
    public string? Why => texts.Count == 0 ? null : why ?? Busy;

    /// <summary>Texts of other places went than of the one that gave one: their fields have something else to show.</summary>
    public event Action? Went;

    /// <summary>The text that waits for this place, or null.</summary>
    public (string Name, string Words)? Of(object place) => texts.Find(one => one.Place.Equals(place)) is { } text ? (text.Name, text.Words) : null;

    /// <summary>A place gives a text. It goes now, behind what waits already, or it waits.</summary>
    public void Give(object place, string name, string words, Func<string, string?> send)
    {
        Text text = new(place, name, words, send);
        int at = texts.FindIndex(one => one.Place.Equals(place));
        if (at < 0) texts.Add(text); else texts[at] = text;
        Go(place);
    }

    /// <summary>The place takes its text back: the solver types on in it, or gave it up.</summary>
    public void Let(object place) => texts.RemoveAll(one => one.Place.Equals(place));

    /// <summary>The host ends: nothing goes any more.</summary>
    public void Clear() => texts.Clear();

    /// <summary>Sends what waits, the first one first, until one has to wait again.</summary>
    public void Go() => Go(null);

    private void Go(object? own)
    {
        if (goes) return;
        bool others = false;
        goes = true;
        try
        {
            while (texts.Count > 0)
            {
                Text first = texts[0];
                why = null;
                if ((why = first.Send(first.Words)) != null) break;
                // The place may have given a newer one meanwhile, which has its turn now.
                texts.Remove(first);
                others |= !first.Place.Equals(own);
            }
        }
        finally { goes = false; }
        if (others) Safe.Raise(Went);
    }
}
