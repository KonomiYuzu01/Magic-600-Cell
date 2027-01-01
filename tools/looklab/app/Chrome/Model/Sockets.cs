using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D01.69 (revision 7), Q7.3: a macro may have sockets, places for the Target, the two buffers, the target frame and typed
// values. The roles that are set stand in theirs by default, so nothing is typed twice. The program checks what the solver plugs
// in and proposes nothing. A check counts for exactly what stood in the sockets when it was asked for (Edition): after any
// change it is gone, also where the old value comes back. This file draws nothing and calls no host.

public enum SocketKind { Target, BufferA, BufferB, Frame, Value }

// One socket of a macro. Set: the position or the number that the solver plugged in, or null where the role's own place stands
// in it. A value may have bounds.
public sealed record SocketForm(string Name, SocketKind Kind, long? Set = null, long? Low = null, long? High = null);
// One socket for the screen. Mark: the colour of its role. Stands: what is in it, and ByRole that this is the role's. Typed: what
// the solver has typed and what is not plugged in yet; Why: the reason that it is not.
public sealed record SocketRow(string Name, SocketKind Kind, string? Mark, string Stands, bool ByRole, string? Typed, string? Why);
public sealed record SocketSend(string Name, string Args, UserEvent By)
{
    public string Row => Sockets.SetRow;
}

public sealed class Sockets(Func<string, int?> placeOf)
{
    public const string SetRow = "macro.socket.set", NotGiven = "not given", Empty = "empty", NoPlace = "This is no place of the puzzle.", Whole = "Type a whole number", Typing = "A value is typed: no piece goes here.";
    // What stands there while the engine tells no sockets: the four roles, to be read.
    private static readonly SocketForm[] Roles = [new("target", SocketKind.Target), new("buffer_a", SocketKind.BufferA), new("buffer_b", SocketKind.BufferB), new("target_frame", SocketKind.Frame)];

    private readonly Dictionary<string, (string? Text, string? Why)> typed = new(StringComparer.Ordinal);
    private IReadOnlyList<SocketForm>? told;
    private StripRoles? roles;
    private string? unread;
    private (long Edition, string Words)? check;

    public event Action? Changed;

    public SolveMacro? Macro { get; private set; }
    // Whether the engine tells the sockets, so that one can be changed.
    public bool Told => told != null;
    // Why nothing can be plugged in: the macro was changed or taken away since it was opened here.
    public string? Gone { get; private set; }
    // Counts everything that changes what stands in the sockets, or what it stands for.
    public long Edition { get; private set; }
    public string? Check => check?.Words;

    public IReadOnlyList<SocketRow> Rows => Macro == null ? Array.Empty<SocketRow>() : (told ?? Roles).Select(of =>
        new SocketRow(of.Name, of.Kind, Mark(of.Kind), Stands(of), of.Set == null && of.Kind != SocketKind.Value, typed.TryGetValue(of.Name, out var text) ? text.Text : null, text.Why)).ToArray();

    // The macro that the solver looks at, with its sockets as the engine keeps them, or without where it tells none. What was
    // typed stays while it is the same macro, also in another version.
    public void Open(SolveMacro? macro, IReadOnlyList<SocketForm>? sockets = null)
    {
        if (macro?.Record != Macro?.Record) typed.Clear();
        (Macro, told, Gone) = (macro, sockets, null);
        Anew();
    }

    // The same macro as the library has it now, or null where it has it no more.
    public void Follow(SolveMacro? now)
    {
        if (Macro is not { } macro) return;
        string? gone = now == null || now.Record != macro.Record ? $"{macro.Name} is not in the library any more."
            : now.Version == macro.Version ? null : $"{macro.Name} is at version {SolveMacroWords.Number(now.Version)} now, not {SolveMacroWords.Number(macro.Version)}. Open it again.";
        if (gone == Gone) return;
        Gone = gone; Anew();
    }

    // The roles as the engine tells them, null while they are not known, and why they could not be read.
    public void Take(StripRoles? now, string? why = null)
    {
        if (now == roles && why == unread) return;
        (roles, unread) = (now, why); Anew();
    }

    // The puzzle or the locks changed: what was checked was checked for the state before.
    public void Moved() => Anew();

    // What the solver types stands in the socket's field and nowhere else until Enter. Null: the field is left.
    public void Type(string name, string? text)
    {
        if (Of(name) == null) return;
        if (text == null) typed.Remove(name); else typed[name] = (text, null);
        Safe.Raise(Changed);
    }

    // Enter in a socket's field. An empty field gives a role's socket back to the role. Null: nothing goes out, and the row says why.
    public SocketSend? Enter(string name, UserEvent by)
    {
        if (Of(name) is not { } of || !typed.TryGetValue(name, out var field) || field.Text == null) return null;
        string text = field.Text.Trim();
        if (of.Kind != SocketKind.Value) return text.Length == 0 ? Send(of, null, by) : placeOf(text) is { } place ? Send(of, place, by) : Refuse(name, NoPlace);
        return long.TryParse(text, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out long value) && !(value < of.Low) && !(value > of.High) ? Send(of, value, by) : Refuse(name, Bounds(of));
    }

    // A piece or a buffer that is dragged onto a socket, and the chosen one with Enter: its place.
    public SocketSend? Plug(string name, int position, UserEvent by) => Of(name) is not { } of ? null : of.Kind == SocketKind.Value ? Refuse(name, Typing) : Send(of, position, by);

    // How the engine answered for a socket. A refusal leaves what was typed, with the engine's own sentence.
    public void Answered(string name, string? refused)
    {
        if (refused != null) { Refuse(name, RowWords.Plain(refused)!); return; }
        typed.Remove(name); Anew();
    }

    // A check that the solver asked for. One of an earlier edition says nothing about what stands here now.
    public bool TakeCheck(long edition, string words)
    {
        if (edition != Edition || Macro == null || Gone != null) return false;
        check = (edition, words); Safe.Raise(Changed);
        return true;
    }

    private SocketForm? Of(string name) => Macro == null ? null : (told ?? Roles).FirstOrDefault(one => one.Name == name);

    private SocketSend? Send(SocketForm of, long? set, UserEvent by)
    {
        if (Gone != null || told == null) return Refuse(of.Name, Gone ?? RowWords.NotBuilt);
        return new(of.Name, Args(Macro!, told.Select(one => one == of ? of with { Set = set } : one)), by);
    }

    private SocketSend? Refuse(string name, string why)
    {
        typed[name] = (typed.TryGetValue(name, out var field) ? field.Text : null, why);
        Safe.Raise(Changed);
        return null;
    }

    private void Anew() { Edition++; check = null; Safe.Raise(Changed); }

    // The arguments of macro.socket.set. The engine has not built the row and takes any list so far: this is the only place that
    // knows a form for it. What is not set is left out.
    internal static string Args(SolveMacro macro, IEnumerable<SocketForm> sockets) => $"{{\"macro\":{macro.Reference},\"sockets\":[{string.Join(",", sockets.Select(one =>
        "{\"name\":" + JsonSerializer.Serialize(one.Name) + ",\"kind\":\"" + Kind(one.Kind) + "\"" + Field("low", one.Low) + Field("high", one.High) + Field(one.Kind == SocketKind.Value ? "value" : "position", one.Set) + "}"))}]}}";

    private static string Field(string name, long? value) => value is { } set ? $",\"{name}\":{SolveMacroWords.Number(set)}" : "";
    private static string Kind(SocketKind kind) => kind switch { SocketKind.Target => "target", SocketKind.BufferA => "buffer_a", SocketKind.BufferB => "buffer_b", SocketKind.Frame => "target_frame", _ => "value" };
    private static string? Mark(SocketKind kind) => kind switch { SocketKind.Target => "mark.target", SocketKind.BufferA => "mark.buffer_a", SocketKind.BufferB => "mark.buffer_b", SocketKind.Frame => "ink.sign", _ => null };

    private static string Bounds(SocketForm of) => Whole + (of.Low, of.High) switch
    {
        ({ } low, { } high) => $" from {SolveMacroWords.Number(low)} to {SolveMacroWords.Number(high)}.", ({ } low, null) => $" of at least {SolveMacroWords.Number(low)}.",
        (null, { } high) => $" of at most {SolveMacroWords.Number(high)}.", _ => ".",
    };

    private string Stands(SocketForm of)
    {
        if (of.Set is { } set) return of.Kind == SocketKind.Value ? SolveMacroWords.Number(set) : PlaceNames.Place((int)set);
        if (of.Kind == SocketKind.Value) return Empty;
        // The engine's reading of the roles has no target frame.
        if (of.Kind == SocketKind.Frame) return NotGiven;
        if (roles == null) return unread ?? Stencil.NotKnown;
        StripPlace? place = of.Kind switch { SocketKind.Target => roles.Target?.Place, SocketKind.BufferA => roles.A, _ => roles.B };
        return place == null ? SolveStrip.NotNamed : PlaceNames.Place(place.Position) + (of.Kind == SocketKind.Target && !roles.Target!.Current ? ", named in an earlier state" : "");
    }
}
