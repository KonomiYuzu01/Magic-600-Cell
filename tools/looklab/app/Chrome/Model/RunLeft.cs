using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// K2: the whole value that one run left, for the clipboard, where a line shows only its beginning. It is copied as a script writes it, list<Nat>(1, 2),
// so that the solver can paste it into one; a value without such a form, a digest or a verdict, is copied as the program wrote it. output: the host's
// text of it. type: its type as a script writes it, or null where the language has no literal for it. cut: how many bytes of it the host did not keep.
public sealed class RunLeft
{
    public const string Word = "Copy", Help = "Copy the whole result as a script writes it", Gone = "This result is not kept any more: run it again";
    private readonly string? type;
    private readonly long cut;
    private string? output;

    public RunLeft(string output, string? type, long cut = 0) => (this.output, this.type, this.cut) = (output.Trim(), type, cut);

    public int Length => output?.Length ?? 0;
    public bool IsWord => type == "Word" || (output != null && SolveMacros.ParseWord(Text).Why == null);
    // The window keeps the newest values only (FeedbackModel.LeftKept).
    public void Drop() => output = null;

    /// <summary>What goes to the clipboard, or null when the value is not kept any more.</summary>
    public string? Text => output is not { } whole ? null : type == null ? whole : Literal(whole, type) ?? whole;

    /// <summary>The one way of copying: a press on Copy, or the key on the line. It answers what the window says.</summary>
    public string Copy(Action<string> clipboard)
    {
        if (Text is not { } text) return Gone;
        clipboard(text);
        return cut > 0 ? "Copied what is kept: " + SolveHistory.Counted(cut, "byte") + " of it are gone" : "Copied";
    }

    private static string? Literal(string output, string type)
    {
        try
        {
            using JsonDocument json = JsonDocument.Parse(output); int at = 0; Kind kind = Kind.Read(type, ref at); var text = new StringBuilder();
            Write(text, json.RootElement, kind);
            return text.ToString();
        }
        catch (Exception error) when (error is JsonException or FormatException or InvalidOperationException or KeyNotFoundException) { return null; }
    }

    // The canonical output (c600-json-1) of a value of that type in the form of a literal.
    private static void Write(StringBuilder text, JsonElement value, Kind kind)
    {
        string[] Number(string name) => value.GetProperty(name).EnumerateArray().Select(part => part.GetString()!).ToArray();
        void Each<T>(string open, IEnumerable<T> items, Action<T> one, string close)
        {
            text.Append(open); bool more = false;
            foreach (T item in items) { if (more) text.Append(", "); more = true; one(item); }
            text.Append(close);
        }
        switch (kind.Name)
        {
            case "Unit" when value.ValueKind == JsonValueKind.Null: text.Append("()"); break;
            case "Bool": text.Append(value.GetBoolean() ? "true" : "false"); break;
            case "Nat" or "Int": text.Append(value.GetProperty("int").GetString()); break;
            case "Rat": text.AppendJoin('/', Number("rat")); break;
            case "Q5": string[] q = Number("q5"); text.Append(CultureInfo.InvariantCulture, $"q5({q[0]}/{q[2]}, {q[1]}/{q[2]})"); break;
            case "Text": Quote(text, value.GetString() ?? throw new FormatException()); break;
            case "Word": Each("word[", value.EnumerateArray(), one => text.Append(one.GetInt32().ToString("+0;-0", CultureInfo.InvariantCulture)), "]"); break;
            case "List" or "Set" when kind.Of.Count != 1: case "Map" when kind.Of.Count != 2: throw new FormatException(kind.Text);
            case "List": Each($"list<{kind.Of[0].Text}>(", value.EnumerateArray(), one => Write(text, one, kind.Of[0]), ")"); break;
            case "Set": Each($"set<{kind.Of[0].Text}>(", value.EnumerateArray(), one => Write(text, one, kind.Of[0]), ")"); break;
            case "Map":
                Each($"map<{kind.Of[0].Text}, {kind.Of[1].Text}>(", value.EnumerateArray(), one => { Write(text, one.GetProperty("key"), kind.Of[0]); text.Append(", "); Write(text, one.GetProperty("value"), kind.Of[1]); }, ")");
                break;
            case "record" when kind.Of.Count == 0: text.Append("record {}"); break;
            case "record": Each("record { ", kind.Of.Zip(kind.Fields), one => { text.Append(one.Second).Append(" = "); Write(text, value.GetProperty(one.Second), one.First); }, " }"); break;
            default: throw new FormatException(kind.Text);
        }
    }

    // A text between quotes, with the language's escapes.
    private static void Quote(StringBuilder text, string plain)
    {
        text.Append('"');
        foreach (char sign in plain)
            text.Append(sign switch
            {
                '"' => "\\\"", '\\' => "\\\\", '\n' => "\\n", '\r' => "\\r", '\t' => "\\t", '\b' => "\\b", '\f' => "\\f",
                < ' ' => "\\u" + ((int)sign).ToString("x4", CultureInfo.InvariantCulture), _ => sign.ToString(),
            });
        text.Append('"');
    }

    // A type as a script writes it: Text the whole of it, Name its head, Of the types in it, and Fields the names of a record's.
    private sealed record Kind(string Text, string Name, IReadOnlyList<Kind> Of, IReadOnlyList<string> Fields)
    {
        public static Kind Read(string type, ref int at)
        {
            Skip(type, ref at, ' ');
            int from = at; string name = Named(type, ref at); var of = new List<Kind>(); var fields = new List<string>();
            char open = name == "record" ? '{' : '<', close = name == "record" ? '}' : '>';
            if (name == "record") Skip(type, ref at, ' ');
            if (!Skip(type, ref at, open)) return new(type[from..at], name, of, fields);
            Skip(type, ref at, ' ');
            while (!Skip(type, ref at, close))
            {
                if (name == "record") { fields.Add(Named(type, ref at)); if (!Skip(type, ref at, ':')) throw new FormatException(type); }
                of.Add(Read(type, ref at)); Skip(type, ref at, ','); Skip(type, ref at, ' ');
            }
            return new(type[from..at], name, of, fields);
        }

        private static string Named(string type, ref int at)
        {
            int from = at; while (at < type.Length && (char.IsLetterOrDigit(type[at]) || type[at] == '_')) at++;
            return at > from ? type[from..at] : throw new FormatException(type);
        }

        private static bool Skip(string type, ref int at, char sign) { if (at >= type.Length || type[at] != sign) return false; at++; return true; }
    }
}
