using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.20 (ADR-D01.8): the chosen macro and the marked ones become one word in the row of steps (macro.compose). The solver names
// the macros, their order and the way; the words say what it does and how many turns it has. What stands in the row goes for it, and is asked for.
public enum Composition { InARow, Around, Commutator, Inverse }

public sealed record CombineOffer(Composition How, string Args, long Turns, string Words);

// Taken is what goes, as the solver is told it. At: when a frame showed it, or when a press came too early. Another state of the solve ends it.
public sealed record CombineQuestion(CombineOffer Offer, string Text, bool Drawn = false, long At = 0);

public static class MacroCombine
{
    public const string Row = "macro.compose", NoOther = "Mark the second macro first: Space marks the one that is chosen.", OneOther = "This takes two macros: the chosen one and one that is marked.",
        NotThere = "A marked macro is not on the shelf any more. Mark them again.", Many = "At most 64 macros go into one word.";
    public const int Most = 64;
    private static readonly IReadOnlyDictionary<Composition, string> Engine = new Dictionary<Composition, string> { [Composition.InARow] = "concat", [Composition.Around] = "conjugate", [Composition.Commutator] = "commutator", [Composition.Inverse] = "inverse" };

    // first is A, others the marked ones in the order in which they were marked. Why there is no such word, or the offer.
    public static (CombineOffer? Offer, string? Why) Of(Composition how, SolveMacro first, IReadOnlyList<SolveMacro> others)
    {
        SolveMacro[] all = how == Composition.Inverse ? [first] : [first, .. others];
        if (how != Composition.Inverse && others.Count == 0) return (null, NoOther);
        if (how is Composition.Around or Composition.Commutator && others.Count != 1) return (null, OneOther);
        if (all.Length > Most) return (null, Many);
        if (all.FirstOrDefault(macro => macro.Refusal != null || macro.Word is not { Length: > 0 }) is { } none) return (null, $"{none.Name}: {none.Refusal?.Why ?? Stencil.NoWord}");
        long[] turns = all.Select(macro => macro.Word!.Length).ToArray(); string a = all[0].Name, b = all.Length > 1 ? all[1].Name : "";
        (long count, string words) = how switch
        {
            Composition.InARow => (turns.Sum(), string.Join(", then ", all.Select(macro => macro.Name))),
            // A B A^-1 puts the undone A last, where a copy after a reference word R has it first (R^-1 M R).
            Composition.Around => (2 * turns[0] + turns[1], $"{a}, {b}, then {a} undone (A B A^-1, which is not R^-1 M R)"),
            Composition.Commutator => (2 * turns.Sum(), $"{a}, {b}, {a} undone, then {b} undone (A B A^-1 B^-1)"),
            _ => (turns[0], "the inverse of " + a),
        };
        return (new(how, $"{{\"operands\":[{string.Join(",", all.Select(macro => macro.Reference))}],\"composition\":\"{Engine[how]}\"}}", count, $"{words}, {SolveHistory.Counted(count, "turn")}"), null);
    }

    // What stands in the row, for the question, or null where nothing does.
    public static string? Stands(SolvePhases row)
    {
        SolvePhase[] all = [row.Prepare, row.Core, row.Cleanup];
        if (all.All(part => part is { Refusal: null, Turns: 0, Parts.Count: 0 })) return null;
        return all.All(part => part.Turns != null) && all.Sum(part => part.Turns!.Value) is > 0 and var turns ? "has " + SolveHistory.Counted(turns, "turn") : "is not empty";
    }
    public static CombineQuestion Ask(CombineOffer offer, string stands) => new(offer, $"The row of steps {stands}. Put {offer.Words}, there instead? One step back of the desk brings back what stands there now.");
}
