using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>How the pieces outside the applied focus layer show (ADR-D01.46): as they are, faint, or not at all. Picking follows
/// what is seen. It is a choice of the window (<see cref="Appearance.LeftOut"/>): no turn, no layout and no solve has it.</summary>
public static class FilterRest
{
    public const string Row = "filter.rest.set", Key = "F10", Tip = "The pieces outside the focus layer: full, faint or hidden (" + Key + ": the next). Faint and hidden pieces take no click";
    /// <summary>What the key map calls the key in a solve, and what the row, the key and the views' button say while Jumble is on.</summary>
    public const string KeyWord = "Pieces outside a focus layer", Off = "the focus layer is off while Jumble is on";
    private static readonly (InactiveMode Mode, string Word, string Said)[] Ways = { (InactiveMode.Normal, "shown", "full"), (InactiveMode.Dimmed, "faded", "faint"), (InactiveMode.Hidden, "hidden", "hidden") };

    /// <summary>The three words of the row and of the settings' file, in the order of the key.</summary>
    public static readonly IReadOnlyList<string> Words = Array.AsReadOnly(Ways.Select(way => way.Word).ToArray());

    /// <summary>The same as the window says them (owner, 31 December 2026). The row takes either.</summary>
    public static readonly IReadOnlyList<string> Says = Array.AsReadOnly(Ways.Select(way => way.Said).ToArray());
    public static string Said(Appearance look) => Ways.First(way => way.Mode == look.LeftOut).Said;

    public static string Word(Appearance look) => Ways.First(way => way.Mode == look.LeftOut).Word;

    public static string? Why(string? argument) => argument == null || At(argument) >= 0 ? null : "it takes full, faint or hidden";

    private static int At(string word) => Array.FindIndex(Ways, way => way.Word == word || way.Said == word);

    /// <summary>Sets the word, or the next one for none. Whether the look is another one now.</summary>
    public static bool Set(Appearance look, string? argument)
    {
        if (Why(argument) != null) return false;
        int at = argument == null ? (Words.ToList().IndexOf(Word(look)) + 1) % Ways.Length : At(argument);
        if (look.LeftOut == Ways[at].Mode) return false;
        look.LeftOut = Ways[at].Mode;
        return true;
    }
}
