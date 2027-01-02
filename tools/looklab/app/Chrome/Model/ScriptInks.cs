using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// K2 P7: the colours of a drawn script. Only the cell in hand has an editor, so the others are drawn, by the same rules as the editor's highlighter has
// (Ui/ScriptPanels.cs, ScriptColours): a comment to the end of its line, a text between two quotes, numbers, signs, and the words that the host knows.
public sealed class ScriptInks
{
    public const string Number = "syntax.number", Sign = "syntax.operator", Call = "syntax.identifier", Member = "syntax.reference", Keyword = "syntax.keyword", Type = "syntax.type", Reference = "syntax.reference", Quoted = "syntax.string", Comment = "syntax.comment", Plain = "";
    private readonly Dictionary<string, string> words = new(StringComparer.Ordinal);

    public ScriptInks(IEnumerable<string> keywords, IEnumerable<string> types, IEnumerable<string> references)
    {
        foreach (string word in keywords) words[word] = Keyword;
        foreach (string word in types) words[word] = Type;
        foreach (string word in references) words[word] = Reference;
    }

    /// <summary>The pieces of a line, each with the colour's name or "" for the text's own. Together they are the line.</summary>
    public IReadOnlyList<(string Text, string Ink)> Of(string line)
    {
        var parts = new List<(string Text, string Ink)>();
        void Add(int from, int to, string ink)
        {
            if (from >= to) return;
            string text = line[from..to];
            if (parts.Count > 0 && parts[^1].Ink == ink) parts[^1] = (parts[^1].Text + text, ink); else parts.Add((text, ink));
        }
        int i = 0;
        while (i < line.Length)
        {
            char c = line[i]; int from = i;
            if (c == '#') { Add(i, line.Length, Comment); break; }
            if (c == '"') { i++; while (i < line.Length && line[i] != '"') i++; i = Math.Min(line.Length, i + 1); Add(from, i, Quoted); }
            else if (char.IsAsciiDigit(c)) { while (i < line.Length && (char.IsAsciiLetterOrDigit(line[i]) || line[i] is '.' or '_')) i++; Add(from, i, Number); }
            else if (char.IsLetter(c) || c == '_')
            {
                while (i < line.Length && (char.IsLetterOrDigit(line[i]) || line[i] == '_')) i++;
                string word = line[from..i];
                Add(from, i, words.GetValueOrDefault(word) ?? (i < line.Length && line[i] == '(' ? Call : from > 0 && line[from - 1] == '.' ? Member : Plain));
            }
            else { i++; Add(from, i, char.IsWhiteSpace(c) || char.IsSurrogate(c) ? parts.Count > 0 ? parts[^1].Ink : Plain : Sign); }
        }
        return parts;
    }
}
