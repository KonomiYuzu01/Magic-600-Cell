using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The `.6cs` of a copy, or why the engine writes none of it.
public sealed record SourceText(bool Pending, string? Text, string? Notice);
// Where the slider stands in it: the line, and the turn's own letters in that line.
public readonly record struct SourceSpot(int Line, int From, int Length);

// Window package P6, P6.21 (Q7.1, ADR-D01.69): the part `source`, the `.6cs` of the chosen macro or of the copy that is shown, as text to read. The engine
// writes it (macro.placed), and for the macro itself too, as its copy under the rotation 0. It draws nothing.
public sealed class MacroSource
{
    public const string Reads = "The source is read", NothingShown = "No source is shown.";
    // A copy that the hand passes is not asked for: one is that has stood this long, in milliseconds.
    public const long Settles = 400;
    private SourceText? told;
    private long again;
    private bool due;

    public MacroCopy? Of { get; private set; }
    public string? Text => told?.Text;
    // Why there is no text, or what is to be waited for.
    public string? Note { get; private set; }

    public static SolveRequest<SourceText> Request(string macro, int rotation) => new($"{{\"read\":\"macro.placed\",\"macro\":{macro},\"rotation\":{SolveMacroWords.Number(rotation)}}}", root =>
    {
        var value = root.GetProperty("value"); string? text = value.GetProperty("source").GetString(), notice = value.GetProperty("notice").GetString();
        if (value.GetProperty("pending").GetBoolean()) return text == null ? new SourceText(true, null, null) : throw J.Error("source", "an answer that is still worked out has a source");
        return text == null != (notice == null) ? new SourceText(false, text, RowWords.Plain(notice)) : throw J.Error("source", "there is a source, or a reason why there is none");
    });

    // What the source is to be of. passing: the hand has it, and may go on at once.
    public bool Show(MacroCopy? copy, bool passing, long now)
    {
        if (copy == null ? Of == null : copy.Is(Of)) return false;
        (Of, told, due, again, Note) = (copy, null, copy != null, passing ? now + Settles : 0, copy == null ? null : Reads);
        return true;
    }
    public void Forget() => Show(null, false, 0);
    // The solve changed: the turns are those of the version still, and what was refused may be answered now.
    public void Follow() { if (Of != null && told?.Text == null) due = true; }

    // One reading at most. Whether there is something else to show.
    public bool Step(ISolveReader reader, SolveMoment present, long now)
    {
        if (Of is not { } of || !due || now < again) return false;
        SolveAnswer<SourceText> answer = reader.Read(Request(of.Macro.Reference, of.Rotation), present);
        if (!of.Is(Of)) return false;
        if (answer is SolveTold<SourceText> { Value: var text })
        {
            if (text.Pending) { again = now + Stencil.Pace; return false; }
            (told, due, Note) = (text, false, text.Notice);
            return true;
        }
        SolveRefusal why = ((SolveUntold<SourceText>)answer).Reason;
        if (Stencil.Passing(why)) { again = now + Stencil.Pace; return false; }
        (due, Note) = (false, why.Why);
        return true;
    }

    // Where the turn is that the slider made last, from 1 on. Null before the first one, and where the text has no such turn.
    public SourceSpot? At(int turn)
    {
        if (told?.Text is not { } text || turn < 1) return null;
        int line = 0, start = 0;
        foreach (string one in text.Split('\n'))
        {
            // A comment may hold any words, also these.
            int word = one.TrimStart().StartsWith('#') ? -1 : one.IndexOf("word[", StringComparison.Ordinal);
            if (word >= 0 && one.IndexOf(']', word) is > 0 and var end)
            {
                start = word + "word[".Length;
                string[] letters = one[start..end].Split(',');
                if (turn > letters.Length) return null;
                for (int k = 0; k < turn - 1; k++) start += letters[k].Length + 1;
                int gap = letters[turn - 1].Length - letters[turn - 1].TrimStart().Length;
                return new(line, start + gap, letters[turn - 1].Trim().Length);
            }
            line++;
        }
        return null;
    }

    // "Open in Write": the name of the new text and the text, or why not.
    public (string? Name, string? Text, string? Why) Open() => Of is not { } of ? (null, null, NothingShown) : Text is not { } text ? (null, null, Note)
        : (of.Rotation == 0 ? of.Macro.Name : SolveMacroWords.Variant(new(of.Macro.Record, of.Macro.Version, VariantWay.Rotation, of.Rotation)), text, null);
}
