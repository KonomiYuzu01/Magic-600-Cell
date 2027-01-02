using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.13 (ADR-D01.69, Q7.3): "Preview" with filled sockets. The places are the solver's own. The copies of the macro through
// the first of them are read, and those stay that move the others too: one is previewed, several are gone through by their rotation, and
// none gives a sentence. Nothing is taken in place of a named place, and no copy is set before another for what it does. All of it is
// read anew at each press, and holds only while the sockets stand as they stood then (Sockets.Edition). It draws nothing.
public sealed class SocketCopies(Func<int, int?> orbitOf, int limit = StencilRequests.PageLimit)
{
    public const string None = "No turned copy moves all of these places", Changed = "What stands in the sockets changed, so nothing was previewed; press again", Reads = "The turned copies are read",
        NothingIn = "No place stands in a socket of this macro yet.", Values = "A value changes none of these turns";
    // A press that is answered later than this, in milliseconds, previews nothing by itself: the copy is shown and waits for the solver.
    public const long Patience = Stencil.Patience;

    private sealed record Job(SolveMacro Macro, IReadOnlyList<int> Places, long Edition, UserEvent By);
    private Job? job;
    private readonly List<StencilCopy> kept = new();
    // The rotations of the copies through a further place, as far as they are read, and which place is read (0 for the first).
    private readonly HashSet<int> through = new();
    private int reading, at;
    private int? after;
    private long again;
    private long? until;
    private bool read;

    // The copy that is shown, and which one of how many it is; only after all of them are read.
    public StencilCopy? Shown => read && kept.Count > 0 ? kept[at] : null;
    public (int Number, int Count)? Which => Shown == null ? null : (at + 1, kept.Count);
    public SolveMacro? Macro => job?.Macro;
    public int? Place => job?.Places[0];
    public bool Waits => job != null && !read;
    // Why it ended without a copy, told once.
    private string? why;
    internal string? Ended() { string? told = why; why = null; return told; }

    // What keeps the sockets from a preview, or null. Places: those that stand in the sockets, each once.
    public static string? WhyNot(Sockets sockets, out IReadOnlyList<int> places)
    {
        places = new[] { SocketKind.Target, SocketKind.BufferA, SocketKind.BufferB }.Select(sockets.Place).OfType<int>().Distinct().ToArray();
        if (sockets.Macro is not { } macro) return SolveMacroWords.NoneChosen;
        if (sockets.Gone is { } gone) return gone;
        // What is typed and not entered stands in no socket, and the solver may take it for done.
        if (sockets.Rows.FirstOrDefault(row => row.Typed != null) is { } typed) return typed.Why ?? $"{typed.Of.Words}: what is typed there is not entered yet.";
        if (sockets.Rows.FirstOrDefault(row => row.Of.Kind == SocketKind.Value && row.Script == null) is { } empty) return $"{empty.Of.Words} is empty. {SocketValue.Takes(empty.Of.Type!.Value)}";
        return macro.Refusal?.Why ?? (macro.Word is not { Length: > 0 } ? Stencil.NoWord : null);
    }

    // What stands in a socket and has no part in the copy that is previewed, so that nobody takes it for one that was asked for. Null: nothing.
    public static string? Apart(Sockets sockets)
    {
        string[] empty = sockets.Rows.Where(row => row.Of.Kind is SocketKind.Target or SocketKind.BufferA or SocketKind.BufferB && sockets.Place(row.Of.Kind) == null || row.Of.Kind == SocketKind.Frame).Select(row => row.Of.Words).ToArray();
        string[] said = new[] { empty.Length == 0 ? null : string.Join(" and ", empty) + (empty.Length == 1 ? " is" : " are") + " empty and had no part in it", sockets.Rows.Any(row => row.Of.Kind == SocketKind.Value) ? Values : null }.OfType<string>().ToArray();
        return said.Length == 0 ? null : string.Join(". ", said);
    }

    public void Begin(SolveMacro macro, IReadOnlyList<int> places, long edition, UserEvent by)
    {
        Close(); job = new(macro, places.Count > 0 ? places : throw new ArgumentException("a copy is looked for through a place", nameof(places)), edition, by);
    }

    public bool Close(string? because = null)
    {
        bool was = job != null;
        (job, read, reading, at, after, again, until, why) = (null, false, 0, 0, null, 0, null, because);
        kept.Clear(); through.Clear();
        return was;
    }

    // The sockets as they stand now. Copies for other ones go, whether they are shown or still read.
    public bool Follow(long edition) => job != null && job.Edition != edition && Close(Changed);

    // To the copy behind or before, and round again.
    public bool Pass(int way)
    {
        if (Shown == null || way == 0) return false;
        at = (at + Math.Sign(way) + kept.Count) % kept.Count;
        return true;
    }

    // Lets the shown copy go. Null: none is shown.
    public (SolveMacro Macro, int Position, StencilCopy Copy, long Edition)? Take()
    {
        if (job is not { } of || Shown is not { } copy) return null;
        Close();
        return (of.Macro, of.Places[0], copy, of.Edition);
    }

    // One reading at most. Whether the press is answered by one copy alone, which then goes out by the press that asked for it.
    public bool Step(ISolveReader reader, SolveMoment present, long now)
    {
        if (job is not { } of || read) return false;
        until ??= now + Patience;
        if (now < again) return false;
        SolveAnswer<StencilPage> answer = reader.Read(StencilRequests.Places(of.Macro.Reference, of.Places[reading], after, limit), present);
        // What changed under the reading leaves its answer.
        if (job != of) return false;
        if (answer is not SolveTold<StencilPage> { Value: var page })
        {
            SolveRefusal refused = ((SolveUntold<StencilPage>)answer).Reason;
            if (Stencil.Passing(refused)) again = now + Stencil.Pace; else Close(refused.Why);
            return false;
        }
        if (page.Pending) { again = now + Stencil.Pace; return false; }
        if (reading == 0) kept.AddRange(page.Copies.Where(copy => of.Places.Skip(1).All(place => Moves(of, copy, place) != false)));
        else through.UnionWith(page.Copies.Select(copy => copy.Rotation));
        if ((after = page.Next) != null) return false;
        if (reading > 0) { kept.RemoveAll(copy => !through.Contains(copy.Rotation)); through.Clear(); }
        // A further place is read for itself only where a copy does not say whether it moves it.
        do reading++; while (reading < of.Places.Count && kept.All(copy => Moves(of, copy, of.Places[reading]) == true));
        if (reading < of.Places.Count && kept.Count > 0) return false;
        if (kept.Count == 0) { Close(None); return false; }
        read = true;
        return kept.Count == 1 && now < until;
    }

    public UserEvent? By => job?.By;

    // Whether a copy moves a further place: its list has the pieces of the first place's orbit alone, and not all of very many. Null: it does not say.
    private bool? Moves(Job of, StencilCopy copy, int place) => orbitOf(place) != orbitOf(of.Places[0]) ? null : copy.Moves.Any(pair => pair.From == place) ? true : copy.More ? null : false;

    // For the solver: which copy it is, what it holds and how many turns it has. No word weighs one.
    public string Line => job is not { } of ? "" : Shown is not { } copy ? $"{of.Macro.Name}: {Reads}"
        : string.Join(" \u00b7 ", $"{of.Macro.Name}: {SolveMacroWords.Number(at + 1)} of {SolveMacroWords.Number(kept.Count)}", Stencil.Holding(copy), SolveHistory.Counted(copy.Turns, "turn"));
}
