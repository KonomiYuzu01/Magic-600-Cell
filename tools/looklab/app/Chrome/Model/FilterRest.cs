using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>How the pieces outside the applied focus layer show (ADR-D01.46): as they are, faded, or not at all. Picking follows
/// what is seen. It is a choice of the window (<see cref="Appearance.LeftOut"/>): no turn, no layout and no solve has it.</summary>
public static class FilterRest
{
    public const string Row = "filter.rest.set", Key = "F10", Tip = "The pieces outside the focus layer: shown, faded or hidden (" + Key + ": the next). Faded and hidden pieces take no click";
    /// <summary>What the key map calls the key in a solve, and what the row answers while the jumbled puzzle's layers have it.</summary>
    public const string KeyWord = "Pieces outside a focus layer", Layers = Key + " shows, fades or hides the Jumble layers here";
    private static readonly (InactiveMode Mode, string Word)[] Ways = { (InactiveMode.Normal, "shown"), (InactiveMode.Dimmed, "faded"), (InactiveMode.Hidden, "hidden") };

    /// <summary>The three words, in the order of the key.</summary>
    public static readonly IReadOnlyList<string> Words = Array.AsReadOnly(Ways.Select(way => way.Word).ToArray());

    public static string Word(Appearance look) => Ways.First(way => way.Mode == look.LeftOut).Word;

    public static string? Why(string? argument) => argument == null || Words.Contains(argument) ? null : "it takes shown, faded or hidden";

    /// <summary>Sets the word, or the next one for none. Whether the look is another one now.</summary>
    public static bool Set(Appearance look, string? argument)
    {
        if (Why(argument) != null) return false;
        int at = argument == null ? (Words.ToList().IndexOf(Word(look)) + 1) % Ways.Length : Words.ToList().IndexOf(argument);
        if (look.LeftOut == Ways[at].Mode) return false;
        look.LeftOut = Ways[at].Mode;
        return true;
    }
}
