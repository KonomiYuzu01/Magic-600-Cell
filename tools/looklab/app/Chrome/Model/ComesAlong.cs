using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// W4: what a practice copy takes along of its solve. TakeAlong is what the solver leaves out, in the words of the sheet and of the request;
// CameAlong is what the host says of the copy that it made (renderer/bridge/host/src/lifecycle/things.rs): what came, what stayed, and why.
// The host decides both. Nothing here keeps a choice: it goes with one press and is forgotten.

/// <summary>One of the five switches: the host's name of the kind, and the words of its switch.</summary>
public sealed record AlongSwitch(string Kind, string Words);

public static class TakeAlong
{
    public const string Title = "Choose what comes along", Make = "Make the copy", Cancel = "Cancel";
    public const string Always = "Always comes along: the look, and each set that a lock needs.";
    public const string Never = "Never comes along: marked places, a filter that was only typed, logs and notebooks of the box, script text that is not saved, and the remembered contact classes of Jumble.";
    public static readonly IReadOnlyList<AlongSwitch> Switches = new[]
    {
        new AlongSwitch("macros", "Macros, with their notes, tiles and sockets"), new AlongSwitch("filters", "Sets and filters"), new AlongSwitch("keys", "Keys, with the grip map"),
        new AlongSwitch("layouts", "Layouts, with parts moved by hand"), new AlongSwitch("scripts", "Scripts, with active versions, values, own modules and consents"),
    };

    // The argument of session.practice for a copy without these kinds: "without keys,scripts". A path of a fixture never reads like that.
    private const string Head = "without ";

    /// <summary>The argument of session.practice for a copy without <paramref name="left"/>, or null where everything comes along.</summary>
    public static string? Argument(IEnumerable<string> left) => left.ToArray() is { Length: > 0 } kinds ? Head + string.Join(",", kinds) : null;

    /// <summary>The kinds that an argument leaves out, or null for one that says nothing of them. A word that is no kind stays: the host refuses it
    /// with its own sentence, and makes no copy.</summary>
    public static IReadOnlyList<string>? Left(string? argument) => argument?.StartsWith(Head, StringComparison.Ordinal) != true ? null
        : argument[Head.Length..].Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries) is { Length: > 0 } kinds ? kinds.Distinct(StringComparer.Ordinal).ToArray() : null;

    /// <summary>Writes "things" into the arguments of a request: the kinds that are left out, and only these. With none it is not written.</summary>
    public static void Write(Utf8JsonWriter json, IReadOnlyList<string>? left)
    {
        if (left is not { Count: > 0 }) return;
        json.WriteStartObject("things");
        foreach (string kind in left) json.WriteBoolean(kind, false);
        json.WriteEndObject();
    }
}

/// <summary>A kind that came along, and how many.</summary>
public sealed record CameThing(string Kind, long Count);

/// <summary>Things of one kind that stayed for one reason. Names: of those that have one. Why: the host's sentence. Count may be 0, where nobody
/// knows how many there were.</summary>
public sealed record StayedThing(string Kind, long Count, IReadOnlyList<string> Names, string Reason, string Why);

/// <summary>A line of the list "What came along".</summary>
public sealed record AlongRow(bool Stays, string Words, string Names, string Why);

public sealed record CameAlong(IReadOnlyList<CameThing> Came, IReadOnlyList<StayedThing> Stayed)
{
    public const string Title = "What came along", StayedTitle = "What stayed", Nothing = "Nothing came along.", Unnamed = "something that this window cannot name";
    private const int Said = 2;
    // The order of the line: what is a surprise first, what the solver chose last. A reason that this build does not know stands before those.
    private static readonly string[] Order = ["unusable", "safe_mode", "", "of_the_solve", "left_out"];
    // What the line counts of what came. Everything else is in the list.
    private static readonly string[] Main = ["macro", "set", "saved_filter", "key_binding", "named_layout", "script"];

    // Each kind in one and in many; # is the number. A kind with no # is one thing, whatever the host counts in it.
    private static readonly IReadOnlyDictionary<string, (string One, string Many)> Kinds = new Dictionary<string, (string, string)>(StringComparer.Ordinal)
    {
        ["macro"] = ("# macro", "# macros"), ["macro_note"] = ("# note of a macro", "# notes of macros"), ["macro_sockets"] = ("the sockets of # macro", "the sockets of # macros"),
        ["last_buffer"] = ("# construction of the last buffer", "# constructions of the last buffer"), ["reference"] = ("the reference word", "# reference words"),
        ["set"] = ("# set", "# sets"), ["saved_filter"] = ("# saved filter", "# saved filters"), ["applied_filter"] = ("the filter in use", "# filters in use"),
        ["staged_filter"] = ("the filter that was only typed", "# filters that were only typed"), ["marked_place"] = ("# marked place", "# marked places"),
        ["grip_map"] = ("the grip map", "# grip maps"), ["arrangement"] = ("the arrangement by hand", "# arrangements by hand"),
        ["key_binding"] = ("# key of your own", "# keys of your own"), ["named_layout"] = ("# layout", "# layouts"), ["theme"] = ("the look", "the look"),
        ["script"] = ("# script", "# scripts"), ["boxed_file"] = ("# file of the box (logs and notebooks)", "# files of the box (logs and notebooks)"),
        ["active_script"] = ("# active version", "# active versions"), ["control_values"] = ("the values of a script's controls", "# sets of values of scripts' controls"),
        ["unsaved_script"] = ("# unsaved script text", "# unsaved script texts"), ["untitled_script"] = ("# script without a name", "# scripts without a name"),
        ["module_in_use"] = ("# module in use", "# modules in use"), ["own_module"] = ("# own module, with its saved versions", "# own modules, with their saved versions"),
        ["consent"] = ("# consent to a text of another author", "# consents to texts of other authors"), ["customisations"] = ("own changes of the window", "own changes of the window"),
    };

    /// <summary>The kinds that have words here.</summary>
    public static IEnumerable<string> Known => Kinds.Keys;

    /// <summary>What an answer of the host says of the things, or null where it says nothing, as an older host does. A kind, a reason or a part that this
    /// build does not know never stops the copy: what cannot be read is listed as what it is.</summary>
    public static CameAlong? Read(JsonElement answer)
    {
        if (answer.ValueKind != JsonValueKind.Object || !answer.TryGetProperty("things", out JsonElement things) || things.ValueKind != JsonValueKind.Object) return null;
        static IEnumerable<JsonElement> Each(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement list) && list.ValueKind == JsonValueKind.Array ? list.EnumerateArray() : [];
        static string Text(JsonElement of, string field) => of.ValueKind == JsonValueKind.Object && of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString()! : "";
        static long Count(JsonElement of) => of.ValueKind == JsonValueKind.Object && of.TryGetProperty("count", out JsonElement value) && value.ValueKind == JsonValueKind.Number && value.TryGetInt64(out long count) ? Math.Max(0, count) : 0;
        static string[] Names(JsonElement of) => of.ValueKind != JsonValueKind.Object ? [] : Each(of, "names").Where(name => name.ValueKind == JsonValueKind.String).Select(name => name.GetString()!).Where(name => name.Length > 0).ToArray();
        return new(Each(things, "came").Select(one => new CameThing(Text(one, "kind"), Count(one))).Where(one => one.Count > 0).ToArray(),
            Each(things, "stayed").Select(one => new StayedThing(Text(one, "kind"), Count(one), Names(one), Text(one, "reason"), Text(one, "why"))).ToArray());
    }

    /// <summary>A kind in words, with its number where there is one.</summary>
    public static string Words(string kind, long count)
    {
        if (kind.Length == 0) return Unnamed;
        if (!Kinds.TryGetValue(kind, out var words)) return count > 0 ? Number(count) + " " + kind : kind;
        return count > 0 ? (count == 1 ? words.One : words.Many).Replace("#", Number(count), StringComparison.Ordinal)
            // Nobody knows how many: the kind alone.
            : words.Many.Replace("# ", "", StringComparison.Ordinal);
    }

    private static string Number(long count) => count.ToString(CultureInfo.InvariantCulture);

    private IEnumerable<StayedThing> Ordered => Stayed.Select((one, at) => (one, at)).OrderBy(one => Array.IndexOf(Order, one.one.Reason) is >= 0 and int at ? at : Array.IndexOf(Order, "")).ThenBy(one => one.at).Select(one => one.one);

    /// <summary>The one line of the solve's window: "12 macros, 3 scripts. Stayed: 1 script (its file is not there)."</summary>
    public string Line
    {
        get
        {
            CameThing[] main = Main.Select(kind => new CameThing(kind, Came.Where(one => one.Kind == kind).Sum(one => one.Count))).Where(one => one.Count > 0).ToArray();
            string came = Came.Count == 0 ? Nothing : Sentence(main.Length > 0 ? main.Select(Say) : Listed(Came.Select(Say).ToArray()));
            string[] stayed = Listed(Ordered.Select(one => one.Count == 0 && one.Why.Length > 0 ? one.Why : Words(one.Kind, one.Count) + (one.Why.Length == 0 ? "" : $" ({one.Why})")).ToArray()).ToArray();
            return stayed.Length == 0 ? came : came + " Stayed: " + string.Join(", ", stayed) + ".";
        }
    }

    private static string Say(CameThing one) => Words(one.Kind, one.Count);
    // The first of them, and how many more.
    private static IEnumerable<string> Listed(string[] all) => all.Length <= Said ? all : all.Take(Said).Append($"and {all.Length - Said} more");
    private static string Sentence(IEnumerable<string> parts) => Upper(string.Join(", ", parts)) + ".";
    private static string Upper(string words) => words.Length == 0 ? words : char.ToUpperInvariant(words[0]) + words[1..];

    /// <summary>Every entry of both lists, what came first.</summary>
    public IReadOnlyList<AlongRow> Rows => Came.Select(one => new AlongRow(false, Upper(Say(one)), "", ""))
        .Concat(Ordered.Select(one => new AlongRow(true, Upper(Words(one.Kind, one.Count)), string.Join(", ", one.Names), one.Why))).ToArray();
}

/// <summary>Where a change of the customisations goes in a practice copy: the line under the title of the own changes, the appearance and the keys.</summary>
public static class CopyWords
{
    public const string Here = "in this practice copy", Outside = "These are your own settings, also outside this copy.";
    /// <summary>copy: the open solve is a practice copy. own: whether it has customisations of its own ("practice" of m6h_overlay_state), or null while
    /// the host has not said it. Null: nothing is said, which is true in every case.</summary>
    public static string? Line(bool copy, bool? own) => !copy ? null : own switch { true => Here, false => Outside, null => null };
}
