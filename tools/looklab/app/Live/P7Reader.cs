using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The reader of a notebook without the editor library: it stands in for it in the tests and on a page of the lab. AdrP7TheStandInSpeaksAsTheReader holds
// it to a kept conversation with the real one (renderer/bridge/editor/tests/data/notebook-conversation.json).
public sealed class P7Reader : INotebookReader
{
    private readonly List<JsonObject> cells = new();
    private readonly List<List<JsonObject>> back = new(), again = new();
    private string title = "";
    private string? joins;
    private int made;
    public int Room { get; set; } = 1 << 20;
    public bool Gone { get; private set; }
    public int Edits { get; private set; }

    public P7Reader(string opened)
    {
        JsonObject of = JsonNode.Parse(opened)!.AsObject();
        title = of["title"]!.GetValue<string>();
        foreach (JsonNode? cell in of["cells"]!.AsArray()) cells.Add(cell!.DeepClone().AsObject());
        Opened = new NotebookAnswer(opened, null);
    }
    public P7Reader(NotebookProblem why) => Opened = new NotebookAnswer(null, why);

    /// <summary>A text of a session: an empty one is a new notebook, and one that is no JSON is a damaged file.</summary>
    public static P7Reader Of(string text)
    {
        if (text.Length == 0) return new(new JsonObject { ["version"] = 1, ["title"] = "", ["cells"] = new JsonArray(), ["size"] = 1 }.ToJsonString());
        try { return new(JsonNode.Parse(text)!.ToJsonString()); } catch (System.Text.Json.JsonException) { return new(new NotebookProblem(4, 12, "the line is not whole")); }
    }

    public NotebookAnswer Opened { get; }
    // Not the form of a file: what this reader opens again, and two of them are the same where the notebooks are.
    public string? Text => Opened.Refused != null ? null : Gone ? throw new ObjectDisposedException("reader") : new JsonObject { ["version"] = 1, ["title"] = title, ["cells"] = new JsonArray(cells.Select(cell => (JsonNode?)cell.DeepClone()).ToArray()), ["size"] = 1 }.ToJsonString();
    public void Dispose() => Gone = true;

    private sealed class No(int? cell, int line, string why) : Exception { public NotebookProblem Why => new(cell, line, why); }

    public NotebookAnswer Edit(string edit)
    {
        if (Gone || Opened.Refused != null) throw new InvalidOperationException("a closed reader, or one of a damaged file, was asked"); Edits++;
        JsonObject of = JsonNode.Parse(edit)!.AsObject(); string what = of["do"]!.GetValue<string>(); var changed = new JsonArray();
        try
        {
            if (what is "back" or "again")
            {
                var (from, to) = what == "back" ? (back, again) : (again, back);
                if (from.Count == 0) throw new No(null, 1, what == "back" ? "there is no step back" : "there is no step forward");
                List<JsonObject> step = from[^1]; from.RemoveAt(from.Count - 1); var other = new List<JsonObject>(); try {
                // What was typed in one stay is one change of its cell, which is told once.
                foreach (JsonObject one in step) { changed.Clear(); other.Insert(0, Make(one, changed)); } }
                // A step that is refused stays where it is.
                catch (No) { foreach (JsonObject one in other) Make(one, new JsonArray()); from.Add(step); throw; }
                to.Add(other); joins = null;
            }
            else if (what == "result") Make(of, changed);
            else
            {
                string? id = what == "text" ? of["cell"]!.GetValue<string>() : null; bool join = of["joins"]?.GetValue<bool>() == true && id == joins;
                if (what == "kind" && Find(of["cell"]!.GetValue<string>()) is { } at && cells[at]["kind"]!.GetValue<string>() == of["to"]!.GetValue<string>()) throw new No(null, 1, "it is of that kind already");
                JsonObject undo = Make(of, changed); again.Clear();
                if (join) back[^1].Insert(0, undo); else back.Add(new List<JsonObject> { undo });
                joins = id;
            }
        }
        catch (No no) { return new NotebookAnswer(null, no.Why); }
        return new NotebookAnswer(new JsonObject { ["version"] = 1, ["changed"] = changed, ["back"] = back.Count, ["again"] = again.Count }.ToJsonString(), null);
    }

    private int? Find(string id) => cells.FindIndex(cell => cell["id"]!.GetValue<string>() == id) is >= 0 and var at ? at : null;
    private static string Sha(string text) => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(text))).ToLowerInvariant();

    private JsonObject Make(JsonObject of, JsonArray changed)
    {
        string what = of["do"]!.GetValue<string>(); int At() => Find(of["cell"]!.GetValue<string>()) ?? throw new No(null, 1, "the cell is not there any more");
        switch (what)
        {
            case "title": string had = title; title = of["title"]!.GetValue<string>(); changed.Add(new JsonObject { ["do"] = "title", ["title"] = title }); return new JsonObject { ["do"] = "title", ["title"] = had };
            case "insert":
                int put = of["at"]!.GetValue<int>(); if (put > cells.Count) throw new No(null, 1, $"it has {cells.Count} cells, so none can be put there");
                JsonObject cell = of["whole"]?.DeepClone().AsObject() ?? New(of); cells.Insert(put, cell);
                changed.Add(new JsonObject { ["do"] = "insert", ["at"] = put, ["cell"] = cell.DeepClone() }); return new JsonObject { ["do"] = "remove", ["cell"] = cell["id"]!.GetValue<string>() };
            case "remove": int from = At(); JsonObject gone = cells[from]; cells.RemoveAt(from); changed.Add(new JsonObject { ["do"] = "remove", ["cell"] = gone["id"]!.GetValue<string>() }); return new JsonObject { ["do"] = "insert", ["at"] = from, ["whole"] = gone };
            case "move":
                int place = At(), to = of["to"]!.GetValue<int>(); if (to >= cells.Count) throw new No(place + 1, place + 2, $"it cannot go there: there are {cells.Count} cells");
                JsonObject moved = cells[place]; cells.RemoveAt(place); cells.Insert(to, moved); changed.Add(new JsonObject { ["do"] = "move", ["cell"] = of["cell"]!.GetValue<string>(), ["to"] = to }); return new JsonObject { ["do"] = "move", ["cell"] = of["cell"]!.GetValue<string>(), ["to"] = place };
        }
        int n = At(); JsonObject now = cells[n].DeepClone().AsObject(), undo = new() { ["do"] = what, ["cell"] = of["cell"]!.GetValue<string>() }; string kind = now["kind"]!.GetValue<string>();
        void Needs(bool so, string why) { if (!so) throw new No(n + 1, n + 2, why); }
        switch (what)
        {
            case "text":
                Needs(kind is "text" or "script", "it has no text"); string text = now["text"]!.GetValue<string>(); int start = of["start"]!.GetValue<int>(), end = of["end"]!.GetValue<int>(); string with = of["text"]!.GetValue<string>();
                bool Cuts(int at) => at > text.Length || at > 0 && at < text.Length && char.IsSurrogatePair(text[at - 1], text[at]);
                Needs(start <= end && !Cuts(start) && !Cuts(end), "the place of the change is not in its text");
                (undo["start"], undo["end"], undo["text"]) = (start, start + with.Length, text[start..end]); text = text[..start] + with + text[end..]; Needs(text.Length <= Room, "it has more than 1 MB");
                now["text"] = text; if (kind == "script") now["digest"] = Sha(text); break;
            case "kind":
                Needs(kind is "text" or "script", "only text and scripts change into each other"); string be = of["to"]!.GetValue<string>(); undo["to"] = kind; text = now["text"]!.GetValue<string>();
                if (kind == "script") { undo["module"] = now["module"]!.GetValue<string>(); undo["result"] = now["result"]?.DeepClone(); now.Remove("module"); now.Remove("result"); now.Remove("digest"); }
                now["kind"] = be; if (be == "script") { now["module"] = of["module"]?.GetValue<string>() ?? ""; now["digest"] = Sha(text); now["result"] = of["result"]?.DeepClone(); } break;
            case "module": Needs(kind == "script", "it is no script"); undo["module"] = now["module"]!.GetValue<string>(); now["module"] = of["module"]!.GetValue<string>(); break;
            case "result": Needs(kind == "script", "it is no script, so it has no result"); now["result"] = of["result"]?.DeepClone(); break;
            case "caption": Needs(kind == "picture", "it is no picture"); undo["caption"] = now["caption"]!.GetValue<string>(); now["caption"] = of["caption"]!.GetValue<string>(); break;
            default: throw new InvalidOperationException(what);
        }
        cells[n] = now; changed.Add(new JsonObject { ["do"] = "cell", ["at"] = n, ["cell"] = now.DeepClone() }); return undo;
    }

    private JsonObject New(JsonObject of)
    {
        string Of(string name) => of[name]?.GetValue<string>() ?? ""; string kind = Of("kind"); var cell = new JsonObject { ["id"] = $"new-{++made}", ["kind"] = kind, ["known"] = true };
        if (kind == "picture") { foreach (string name in new[] { "name", "sha256", "caption" }) cell[name] = Of(name); cell["bytes"] = of["bytes"]!.GetValue<long>(); return cell; }
        cell["text"] = Of("text"); if (kind == "script") { cell["module"] = Of("module"); cell["digest"] = Sha(Of("text")); cell["result"] = null; }
        return cell;
    }
}
