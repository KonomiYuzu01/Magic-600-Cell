using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// ADR-D01.69 (revision 7), Q7.3: a macro may have sockets, places for the Target, the two buffers, the target frame and typed
// values. The engine keeps with the macro's name which sockets there are (macro.socket.set) and never what is plugged in: that stands
// here alone, for each macro, until the solve closes. The roles that are set stand in theirs by default, so nothing is typed twice.
// The program checks what the solver plugs in and proposes nothing. A check counts for exactly what stood in the sockets when it was
// asked for (Edition): after any change it is gone, also where the old value comes back. This file draws nothing and calls no host.

public enum SocketKind { Target, BufferA, BufferB, Frame, Value }
// The types of a value, as the script language names them.
public enum SocketType { Bool, Int, Nat, Rat, Text, Word }

// One socket as the engine keeps it. A role has the name of its slot, and a value a name of its own and a type.
public sealed record SocketForm(SocketKind Kind, string Name, SocketType? Type = null)
{
    // The engine's limits (rust/c600-command/src/layer/sockets.rs).
    public const int Most = 16, NameLength = 64;
    private static readonly IReadOnlyDictionary<SocketKind, (string Slot, string Words)> Slots = new Dictionary<SocketKind, (string, string)>
    {
        [SocketKind.Target] = ("target", "Target"), [SocketKind.BufferA] = ("buffer_a", "Buffer A"), [SocketKind.BufferB] = ("buffer_b", "Buffer B"),
        [SocketKind.Frame] = ("target_frame", "Target frame"), [SocketKind.Value] = ("value", "Value"),
    };

    public static SocketForm Role(SocketKind kind) => new(kind, Slots[kind].Slot);
    public string Words => Kind == SocketKind.Value ? $"{Name} ({Type})" : Slots[Kind].Words;
    public static bool IsRole(string name) => Slots.Any(one => one.Key != SocketKind.Value && one.Value.Slot == name);

    public static IReadOnlyList<SocketForm> Of(SolveMacro macro) { using JsonDocument list = JsonDocument.Parse(macro.Sockets); return Read(list.RootElement); }

    // The list as the engine writes it. A slot or a type that this window does not know, and a name that stands twice, is no answer.
    public static IReadOnlyList<SocketForm> Read(JsonElement list)
    {
        SocketForm[] all = list.EnumerateArray().Select(one =>
        {
            string slot = one.GetProperty("slot").GetString()!;
            SocketKind kind = Slots.Where(of => of.Value.Slot == slot).Select(of => (SocketKind?)of.Key).FirstOrDefault() ?? throw J.Error("sockets", "a slot that is none");
            if (kind != SocketKind.Value) return Role(kind);
            SocketType type = Enum.GetValues<SocketType>().Where(of => of.ToString() == one.GetProperty("type").GetString()).Select(of => (SocketType?)of).FirstOrDefault() ?? throw J.Error("sockets", "a type that is none");
            return new SocketForm(kind, one.GetProperty("name").GetString() ?? throw J.Error("sockets", "a value without a name"), type);
        }).ToArray();
        return all.DistinctBy(one => one.Name).Count() == all.Length ? all : throw J.Error("sockets", "a socket stands twice");
    }

    public static string Json(IEnumerable<SocketForm> sockets) => "[" + string.Join(",", sockets.Select(one => one.Kind == SocketKind.Value
        ? $"{{\"slot\":\"value\",\"name\":{JsonSerializer.Serialize(one.Name)},\"type\":\"{one.Type}\"}}" : $"{{\"slot\":\"{one.Name}\"}}")) + "]";
}

// What the solver typed for a value, as the script language writes it, and as the window shows it.
public sealed record SocketValue(string Script, string Shown)
{
    private const int LettersShown = 12;
    private static readonly Regex Whole = new(@"\A[+-]?[0-9]+\z", RegexOptions.CultureInvariant), Ratio = new(@"\A([+-]?[0-9]+)/([+-]?[0-9]+)\z", RegexOptions.CultureInvariant),
        Letters = new(@"\Aword\s*\[([^\[\]]*)\]\z", RegexOptions.CultureInvariant);

    // What a field of that type takes, for the solver.
    public static string Takes(SocketType type) => type switch
    {
        SocketType.Bool => "Type true or false.", SocketType.Nat => "Type a whole number from 0 on.", SocketType.Int => "Type a whole number.", SocketType.Rat => "Type a whole number or a fraction such as 1/2.",
        SocketType.Text => "Type a text. In quotes it is read as a script reads it.", _ => "Type a word such as word[+1, +8, -1], with turns from 1 to 1200.",
    };

    // The value in what was typed, by the rules of the language for its type (rust/c600-syntax/src/lex.rs and parse.rs). Null: it is none.
    public static SocketValue? Of(SocketType type, string typed)
    {
        string text = typed.Trim();
        switch (type)
        {
            case SocketType.Bool: return text is "true" or "false" ? new(text, text) : null;
            case SocketType.Int or SocketType.Nat: return Whole.IsMatch(text) && Canonical(text) is var number && !(type == SocketType.Nat && number[0] == '-') ? new(number, number) : null;
            case SocketType.Rat:
                if (Whole.IsMatch(text)) return new(Canonical(text), Canonical(text));
                if (Ratio.Match(text) is not { Success: true } ratio) return null;
                string above = Canonical(ratio.Groups[1].Value), below = Canonical(ratio.Groups[2].Value);
                if (below == "0") return null;
                // The sign stands above, and the fraction is not shortened, as in a script.
                if (below[0] == '-') (above, below) = (Canonical(above[0] == '-' ? above[1..] : "-" + above), below[1..]);
                return new(above + "/" + below, above + "/" + below);
            case SocketType.Text: return Read(typed) is { } read ? new(Quote(read), read.Length == 0 ? "\"\"" : read) : null;
            default:
                if (Letters.Match(text) is not { Success: true } word) return null;
                string[] parts = word.Groups[1].Value.Trim() is { Length: > 0 } inside ? inside.Split(',').Select(part => part.Trim()).ToArray() : [];
                if (!parts.All(part => Whole.IsMatch(part) && Canonical(part).TrimStart('-') is { Length: <= 4 } size && int.Parse(size, CultureInfo.InvariantCulture) is >= 1 and <= 1200)) return null;
                string[] letters = parts.Select(part => Canonical(part) is var letter && letter[0] == '-' ? letter : "+" + Canonical(part)).ToArray();
                return new($"word[{string.Join(", ", letters)}]", $"word[{string.Join(", ", letters.Take(LettersShown))}{(letters.Length > LettersShown ? ", \u2026" : "")}], {SolveHistory.Counted(letters.Length, "turn")}");
        }
    }

    // No zeros in front, and a sign only below 0.
    private static string Canonical(string number)
    {
        string digits = number.TrimStart('+', '-').TrimStart('0');
        return digits.Length == 0 ? "0" : number[0] == '-' ? "-" + digits : digits;
    }

    private static string? Read(string typed)
    {
        try
        {
            if (typed.Length > 1 && typed[0] == '"' && typed[^1] == '"') return JsonSerializer.Deserialize<string>(typed);
            _ = new UTF8Encoding(false, true).GetByteCount(typed);
            return typed;
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException or ArgumentException) { return null; }
    }

    private static string Quote(string text)
    {
        var quoted = new StringBuilder("\"");
        foreach (char c in text)
            quoted.Append(c switch
            {
                '"' => "\\\"", '\\' => "\\\\", '\n' => "\\n", '\r' => "\\r", '\t' => "\\t", '\b' => "\\b", '\f' => "\\f", < ' ' => "\\u" + ((int)c).ToString("x4", CultureInfo.InvariantCulture), _ => c.ToString(),
            });
        return quoted.Append('"').ToString();
    }
}

// One socket for the screen. Mark: the colour of its role. Stands: what is in it, and ByRole that this is the role's. Script: the same
// as a script writes it, or null where nothing is in it. Typed: what the solver has typed and what is not plugged in yet; Why: the
// reason that it is not.
public sealed record SocketRow(SocketForm Of, string? Mark, string Stands, bool ByRole, string? Script, string? Typed, string? Why)
{
    public string Name => Of.Name;
}
public sealed record SocketSend(string Args, UserEvent By)
{
    public string Row => Sockets.SetRow;
}

public sealed class Sockets(Func<string, int?> placeOf)
{
    public const string SetRow = "macro.socket.set", NotGiven = "not given", Empty = "empty", NoPlace = "This is no place of the puzzle.", Typing = "A value is typed: no piece goes here.",
        NoFrame = "The target frame is not given yet, and nothing can be plugged in for it.", Full = "A macro has at most 16 sockets.", Twice = "This macro has a socket of that name already.",
        BadName = "A name is a letter and then letters, digits and _, at most 64 of them.", NotIts = "This macro has no such socket.";
    private static readonly Regex Named = new(@"\A[A-Za-z][A-Za-z0-9_]{0,63}\z", RegexOptions.CultureInvariant);

    private sealed record Plugged(SocketForm Into, int? Position, SocketValue? Value);
    // What the solver plugged into the sockets of one macro, and what stands in its fields.
    private sealed class SocketBoard
    {
        public readonly Dictionary<string, Plugged> In = new(StringComparer.Ordinal);
        public readonly Dictionary<string, (string? Text, string? Why)> Typed = new(StringComparer.Ordinal);
    }

    private readonly Dictionary<string, SocketBoard> boards = new(StringComparer.Ordinal);
    private IReadOnlyList<SocketForm> forms = Array.Empty<SocketForm>();
    private SolveMoment? present;
    private StripRoles? roles;
    private string? unread;
    private (long Edition, string Words)? check;

    public event Action? Changed;

    public SolveMacro? Macro { get; private set; }
    // Whether the engine tells the sockets, also where it tells that there are none.
    public bool Told => Macro != null;
    // Why nothing can be plugged in: the macro was changed or taken away since it was opened here.
    public string? Gone { get; private set; }
    // Why the last change of the list of sockets did not go out or was refused.
    public string? Why { get; private set; }
    // Counts everything that changes what stands in the sockets, or what it stands for.
    public long Edition { get; private set; }
    public string? Check => check?.Words;

    public IReadOnlyList<SocketRow> Rows => forms.Select(of =>
    {
        (string stands, bool byRole, string? script) = Stands(of);
        (string? Text, string? Why) typed = Here!.Typed.GetValueOrDefault(of.Name);
        return new SocketRow(of, Mark(of.Kind), stands, byRole, script, typed.Text, typed.Why);
    }).ToArray();

    // The sockets as the parameters of the macro, for the line over its source: each by its name, a value with its type, and what stands in it as a
    // script writes it. One with nothing in it has its name alone.
    public string Parameters => string.Join(", ", Rows.Select(row => row.Name + (row.Of.Type is { } type ? ": " + type : "") + (row.Script is { } script ? " = " + script : "")));

    // The roles that have no socket yet.
    public IReadOnlyList<SocketKind> Free => Macro == null ? Array.Empty<SocketKind>() : Enum.GetValues<SocketKind>().Where(kind => kind != SocketKind.Value && forms.All(one => one.Kind != kind)).ToArray();

    // The place in the socket of a role: what the solver plugged in, otherwise the role's own. Null where there is no such socket.
    public int? Place(SocketKind kind) => forms.FirstOrDefault(one => one.Kind == kind) is { } of ? In(of)?.Position ?? Role(kind)?.Position : null;

    // The macro that the solver looks at. What was plugged in and typed for it stands again, also in another version of it.
    public void Open(SolveMacro? macro)
    {
        (Macro, Gone, Why, forms) = (macro, null, null, macro == null ? Array.Empty<SocketForm>() : SocketForm.Of(macro));
        if (macro != null) boards.TryAdd(macro.Record, new());
        Anew();
    }

    // The same macro as the library has it now, or null where it has it no more. Its sockets may be others in the same version.
    public void Follow(SolveMacro? now)
    {
        if (Macro is not { } macro) return;
        string? gone = now == null || now.Record != macro.Record ? $"{macro.Name} is not on the shelf any more."
            : now.Version == macro.Version ? null : $"{macro.Name} is at version {SolveMacroWords.Number(now.Version)} now, not {SolveMacroWords.Number(macro.Version)}. Open it again.";
        bool others = gone == null && now!.Sockets != macro.Sockets;
        if (gone == Gone && !others) return;
        if (others) (Macro, forms, Why) = (now, SocketForm.Of(now!), null);
        Gone = gone; Anew();
    }

    // The solve as a receipt tells it. Another solve has nothing plugged in; any other change is one of what was checked.
    public void Take(SolveMoment? now)
    {
        if (now == present) return;
        bool other = now?.Opening != present?.Opening; present = now;
        if (other) { boards.Clear(); (Macro, Gone, Why, forms, roles, unread) = (null, null, null, Array.Empty<SocketForm>(), null, null); }
        Anew();
    }

    // The roles as the engine tells them, null while they are not known, and why they could not be read.
    public void Take(StripRoles? now, string? why = null)
    {
        if (now == roles && why == unread) return;
        (roles, unread) = (now, why); Anew();
    }

    // ----- what is plugged in, which the window alone holds -----

    // What the solver types stands in the socket's field and nowhere else until Enter. Null: the field is left.
    public void Type(string name, string? text)
    {
        if (Of(name) == null) return;
        if (text == null) Here!.Typed.Remove(name); else Here!.Typed[name] = (text, null);
        Safe.Raise(Changed);
    }

    // Enter in a socket's field: whether it is plugged in. An empty field gives a role's socket back to the role and empties a value's.
    public bool Enter(string name)
    {
        if (Of(name) is not { } of || Here!.Typed.GetValueOrDefault(name).Text is not { } text) return false;
        if (text.Trim().Length == 0) return Plug(of, null, null);
        if (of.Kind == SocketKind.Value) return SocketValue.Of(of.Type!.Value, text) is { } value ? Plug(of, null, value) : Refuse(name, SocketValue.Takes(of.Type.Value));
        return of.Kind == SocketKind.Frame ? Refuse(name, NoFrame) : placeOf(text.Trim()) is { } place ? Plug(of, place, null) : Refuse(name, NoPlace);
    }

    // A piece or a buffer that is dragged onto a socket, and the chosen one with Enter: its place.
    public bool Plug(string name, int position) => Of(name) is { } of && (of.Kind == SocketKind.Value ? Refuse(name, Typing) : of.Kind == SocketKind.Frame ? Refuse(name, NoFrame) : Plug(of, position, null));

    private bool Plug(SocketForm of, int? position, SocketValue? value)
    {
        if (Gone != null) return Refuse(of.Name, Gone);
        if (position == null && value == null) Here!.In.Remove(of.Name); else Here!.In[of.Name] = new(of, position, value);
        Here.Typed.Remove(of.Name); Anew();
        return true;
    }

    private bool Refuse(string name, string why)
    {
        Here!.Typed[name] = (Here.Typed.GetValueOrDefault(name).Text, why);
        Safe.Raise(Changed);
        return false;
    }

    // ----- which sockets there are, which the engine keeps -----

    public SocketSend? Add(SocketKind role, UserEvent by) => Add(SocketForm.Role(role), by);
    public SocketSend? Add(string name, SocketType type, UserEvent by) => Named.IsMatch(name.Trim()) ? Add(new SocketForm(SocketKind.Value, name.Trim(), type), by) : Deny(BadName);
    private SocketSend? Add(SocketForm of, UserEvent by) => forms.Count == SocketForm.Most ? Deny(Full) : Of(of.Name) != null || of.Kind == SocketKind.Value && SocketForm.IsRole(of.Name) ? Deny(Twice) : Send(forms.Append(of), by);
    public SocketSend? Remove(string name, UserEvent by) => Of(name) is { } of ? Send(forms.Where(one => one != of), by) : Deny(NotIts);

    // One place up (-1) or down (1) in the list, which is the order of the parameters. Null at its end too: nothing changes there.
    public SocketSend? Move(string name, int way, UserEvent by)
    {
        if (Of(name) is not { } of) return Deny(NotIts);
        var moved = forms.ToList(); int from = moved.IndexOf(of), to = from + Math.Sign(way);
        if (to == from || to < 0 || to >= moved.Count) return null;
        moved.RemoveAt(from); moved.Insert(to, of);
        return Send(moved, by);
    }

    // How the engine answered for the list. The sockets themselves come with the library (Follow).
    public void Answered(string? refused) { Why = RowWords.Plain(refused); Safe.Raise(Changed); }

    private SocketSend? Send(IEnumerable<SocketForm> sockets, UserEvent by)
    {
        if (Macro is not { } macro || Gone != null) return Deny(Gone ?? SolveMacroWords.NoneChosen);
        Why = null;
        return new(Args(macro, sockets), by);
    }

    private SocketSend? Deny(string why) { Why = why; Safe.Raise(Changed); return null; }

    internal static string Args(SolveMacro macro, IEnumerable<SocketForm> sockets) => $"{{\"macro\":{macro.Reference},\"sockets\":{SocketForm.Json(sockets)}}}";

    // ----- a check of it -----

    // A check that the solver asked for. One of an earlier edition says nothing about what stands here now.
    public bool TakeCheck(long edition, string words)
    {
        if (edition != Edition || Macro == null || Gone != null) return false;
        check = (edition, words); Safe.Raise(Changed);
        return true;
    }

    private void Anew() { Edition++; check = null; Safe.Raise(Changed); }

    private SocketBoard? Here => Macro is { } macro ? boards[macro.Record] : null;
    private SocketForm? Of(string name) => forms.FirstOrDefault(one => one.Name == name);
    // A value stays plugged into the socket that it was typed for. A socket of the same name and another type is empty.
    private Plugged? In(SocketForm of) => Here!.In.TryGetValue(of.Name, out Plugged? plugged) && plugged.Into == of ? plugged : null;
    private StripPlace? Role(SocketKind kind) => kind switch { SocketKind.Target => roles?.Target?.Place, SocketKind.BufferA => roles?.A, SocketKind.BufferB => roles?.B, _ => null };
    private static string Mark(SocketKind kind) => kind switch { SocketKind.Target => "macro.socket.target", SocketKind.BufferA => "macro.socket.buffer_a", SocketKind.BufferB => "macro.socket.buffer_b", SocketKind.Frame => "macro.socket.target_frame", _ => "macro.socket.value" };

    private (string Words, bool ByRole, string? Script) Stands(SocketForm of)
    {
        if (In(of) is { } plugged) return plugged.Value is { } value ? (value.Shown, false, value.Script) : (PlaceNames.Place(plugged.Position!.Value), false, PlaceNames.Place(plugged.Position.Value));
        if (of.Kind == SocketKind.Value) return (Empty, false, null);
        // The engine's reading of the roles has no target frame.
        if (of.Kind == SocketKind.Frame) return (NotGiven, true, null);
        if (roles == null) return (unread ?? Stencil.NotKnown, true, null);
        if (Role(of.Kind) is not { } place) return (SolveStrip.NotNamed, true, null);
        string name = PlaceNames.Place(place.Position);
        return (name + (of.Kind == SocketKind.Target && !roles.Target!.Current ? ", named in an earlier state" : ""), true, name);
    }
}
