using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 P7, the notebook's page and its runs (NotebookPage.cs, CellRuns.cs). The reader of the file is Rust's and is not here: P7Reader stands in
// for it, and P7TheStandInSpeaksAsTheReader holds it against what the reader itself answered (renderer/bridge/editor/tests/notebook.rs).
internal static partial class Program
{
    static partial void AdrP7Tests(List<(string Name, Action Run)> tests) => tests.AddRange(new Action[]
    {
        AdrP7TheStandInSpeaksAsTheReader, AdrP7ADamagedNotebookTakesNoEditAndHasNoText, AdrP7WhatALaterVersionWroteStays, AdrP7ADifferenceNeverCutsACharacter,
        AdrP7EachCellKeepsItsPlace, AdrP7WhatHasNoRoomIsKeptAndShown, AdrP7TheChosenCell, AdrP7OnlyTheSolversEditStartsACell, AdrP7WhatIsNotKnownToReadWaitsForRun,
        AdrP7ThePausePauses, AdrP7ALateResultFindsNoOtherCell, AdrP7AResultIsOldAfterATurnAndAfterAnEdit, AdrP7AFailedRunLeavesTheOldResult, AdrP7RunFromHereIsOneAfterAnother,
        AdrP7WhatEndsTheQueue, AdrP7APressIsNeverLost, AdrP7TheSettingIsKept, AdrP7NoStepChangesTheFileUnseen, AdrP7AReopenedNotebookKnowsItsOldResults, AdrP7ALateWordOfTheCheckerIsNone,
        AdrP7AChangedImportMakesItsResultsOld, AdrP7ARunBelongsToItsStep, AdrP7AfterStopNothingLands, AdrP7ARefusedEditEndsTheRun, AdrP7AClosedPageTakesNoText, AdrP7ARunKeepsTheImportsItBeganWith, AdrP7ATextThatWasTakenBackJoinsNoOlderStay,
    }.Select(test => (test.Method.Name, test)));

    // ----- what stands in -----

    private sealed class P7Reader : INotebookReader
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

        public NotebookAnswer Opened { get; }
        // Not the form of a file: only that two of them are the same where the notebooks are.
        public string? Text => Opened.Refused != null ? null : Gone ? throw new ObjectDisposedException("reader") : title + "\n" + string.Join("\n", cells.Select(cell => cell.ToJsonString()));
        public void Dispose() => Gone = true;

        private sealed class No(int? cell, int line, string why) : Exception { public NotebookProblem Why => new(cell, line, why); }

        public NotebookAnswer Edit(string edit)
        {
            Check(!Gone, "a closed reader was asked"); Check(Opened.Refused == null, "a damaged file was given an edit"); Edits++;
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

    // A host that starts what it is asked for. The test ends each run.
    private sealed class P7Host : ICellHost
    {
        public readonly List<CellRun> Starts = new(), Stops = new();
        public Func<CellRun, string?> Says = _ => null;
        public string? Start(CellRun run) { string? why = Says(run); if (why == null) Starts.Add(run); return why; }
        public void Stop(CellRun run) => Stops.Add(run);
    }

    private static SolveNow P7At(int step, string opening = "one", string more = "") => new(opening, $"{step}{more}", step, new string((char)('a' + step % 6), 64));
    private static CellEnd P7End(CellRun run, string text = "14") => new(run.Id, run.Digest, run.At.Step, run.At.State, text);

    // A text, then as many scripts as there are texts for; the ids are t, s0, s1 …
    private static (NotebookPage Page, P7Reader Reader, P7Host Host, RerunSetting Rerun) P7Open(params string[] scripts)
    {
        var cells = new JsonArray { new JsonObject { ["id"] = "t", ["kind"] = "text", ["known"] = true, ["text"] = "a note" } };
        for (int n = 0; n < scripts.Length; n++)
            cells.Add(new JsonObject { ["id"] = $"s{n}", ["kind"] = "script", ["known"] = true, ["module"] = $"m{n}", ["text"] = scripts[n], ["digest"] = P7Sha(scripts[n]), ["result"] = null });
        var reader = new P7Reader(new JsonObject { ["version"] = 1, ["title"] = "Ring", ["cells"] = cells, ["size"] = 1 }.ToJsonString()); var host = new P7Host(); var rerun = new RerunSetting();
        var page = new NotebookPage(reader, host, rerun); page.Runs.Turned(P7At(1)); return (page, reader, host, rerun);
    }
    private static string P7Sha(string text) => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(text))).ToLowerInvariant();
    private static void P7Good(NotebookProblem? why) => Equal(why, null, "the edit was not made");
    // The solver runs the cell, and it gives its result.
    private static void P7Ran(NotebookPage page, P7Host host, string id, string text = "14") { Equal(page.Runs.Run(id), null); Equal(host.Starts[^1].Cell, id); Check(page.Runs.Ended(P7End(host.Starts[^1], text)), "its result was thrown away"); }

    // ----- the reader -----

    private static void AdrP7TheStandInSpeaksAsTheReader()
    {
        JsonObject kept = JsonNode.Parse(Repo("renderer/bridge/editor/tests/data/notebook-conversation.json"))!.AsObject(); var reader = new P7Reader(kept["opened"]!.ToJsonString()); int n = 0;
        foreach (JsonNode? one in kept["talk"]!.AsArray())
        {
            NotebookAnswer told = reader.Edit(one!["edit"]!.ToJsonString()); JsonObject says = one["says"]!.AsObject(); string what = $"{++n}: {one["edit"]!.ToJsonString()}";
            Equal(told.Refused != null, one["code"]!.GetValue<int>() != 0, what);
            if (told.Refused is { } why) { Equal(why, NotebookProblem.Read(says.ToJsonString()), what); continue; }
            // The size is the file's, which only the reader writes.
            says.Remove("size"); Check(JsonNode.DeepEquals(JsonNode.Parse(told.Says!), says), $"{what}\n{told.Says}\n{says.ToJsonString()}");
        }
        Check(n > 40, "the talk is short");
    }

    private static void AdrP7ADamagedNotebookTakesNoEditAndHasNoText()
    {
        var reader = new P7Reader(NotebookProblem.Read("""{"cell":4,"line":12,"why":"its `step` is no whole number"}""")); var host = new P7Host(); using var page = new NotebookPage(reader, host, new RerunSetting()); page.Runs.Turned(P7At(1));
        Equal(page.Problem!.Unread, "This notebook cannot be read: cell 4, line 12."); Equal(new NotebookProblem(null, 1, "").Unread, "This notebook cannot be read: line 1.");
        foreach (Func<NotebookProblem?> edit in new Func<NotebookProblem?>[] { () => page.Name("x"), () => page.Insert(0, PageCellKind.Text), () => page.Type("a", "x", 0), () => page.StepBack(), () => page.Remove("a") }) Equal(edit(), page.Problem, "an edit of a damaged file");
        Equal((reader.Edits, page.Text, page.Cells.Count, page.Revision), (0, null, 0, 0L), "a damaged file has something to save"); Check(page.Runs.Run("a") != null && host.Starts.Count == 0, "a cell of it ran");
    }

    private static void AdrP7WhatALaterVersionWroteStays()
    {
        JsonObject kept = JsonNode.Parse(Repo("renderer/bridge/editor/tests/data/notebook-conversation.json"))!.AsObject(); var reader = new P7Reader(kept["opened"]!.ToJsonString()); using var page = new NotebookPage(reader, new P7Host(), new RerunSetting());
        PageCell chart = page.Find("c2")!; Equal((chart.Kind, chart.KindWord, chart.HasText), (PageCellKind.Other, "chart", false)); string? before = reader.Text;
        Check(page.Type("c2", "x", 0) != null && page.Become("c2", PageCellKind.Text) != null && page.Runs.Run("c2") != null, "a cell that is not known was changed"); Equal(reader.Text, before);
        P7Good(page.Move("c2", 0)); P7Good(page.Remove("c2")); P7Good(page.StepBack()); P7Good(page.StepBack()); Equal(reader.Text, before, "it did not come back"); Equal((page.Cells[2].Id, page.Cells[2].KindWord), ("c2", "chart"));
    }

    // ----- the page -----

    private static void AdrP7ADifferenceNeverCutsACharacter()
    {
        // 𝔖 and 𝔗 have the first half in common, 𝔖 and 𐑖 the second.
        string[] parts = { "a", "b", "\U0001D516", "\U0001D517", "\U00010516", "环", "\n" }; var chance = new Random(7);
        string Text() => string.Concat(Enumerable.Range(0, chance.Next(6)).Select(_ => parts[chance.Next(parts.Length)]));
        static bool Whole(string text) { for (int i = 0; i < text.Length; i++) { if (char.IsHighSurrogate(text[i]) && i + 1 < text.Length && char.IsLowSurrogate(text[i + 1])) i++; else if (char.IsSurrogate(text[i])) return false; } return true; }
        for (int n = 0; n < 20000; n++)
        {
            string had = Text(), has = Text(); var (start, end, put) = NotebookPage.Difference(had, has);
            Equal(had[..start] + put + had[end..], has, $"{had} to {has}"); Check(Whole(had[..start]) && Whole(had[start..end]) && Whole(had[end..]) && Whole(put), $"{had} to {has} cuts a character: {start}, {end}");
        }
        var (page, reader, _, _) = P7Open("\U0001D516"); using var open = page; P7Good(page.Type("s0", "\U0001D517", 0)); Equal(page.Find("s0")!.Text, "\U0001D517"); P7Good(page.Type("s0", "x\uD835", 0)); Equal(page.Find("s0")!.Text, "x\uFFFD", "half a character went into the file");
    }

    private static void AdrP7EachCellKeepsItsPlace()
    {
        var (page, _, _, _) = P7Open("fn a\nfn b", "fn c"); using var open = page;
        page.Put("s0", new CellPlace(7, 3, 2.5)); page.Put("t", new CellPlace(2, 2, 0)); page.Choose("s1", true); Equal(page.Place("s1"), default); Equal(page.Place("s0"), new CellPlace(7, 3, 2.5)); P7Good(page.Move("s0", 0)); Equal(page.Place("s0"), new CellPlace(7, 3, 2.5)); Equal(page.Place("t"), new CellPlace(2, 2, 0));
        P7Good(page.Remove("s0")); P7Good(page.StepBack()); Equal(page.Place("s0"), new CellPlace(7, 3, 2.5), "a cell that came back lost its place");
        P7Good(page.Type("s0", "\U0001D516", 0)); page.Put("s0", new CellPlace(1, 9, 0)); Equal(page.Place("s0"), new CellPlace(0, 2, 0), "a place in the middle of a character, or behind the end");
    }

    private static void AdrP7WhatHasNoRoomIsKeptAndShown()
    {
        var (page, reader, host, _) = P7Open("fn a"); using var open = page; reader.Room = 6; P7Ran(page, host, "s0"); long was = page.Revision;
        NotebookProblem? why = page.Type("s0", "fn a and more", 1); Equal(why?.Cell, 2); Equal(page.Shown("s0"), "fn a and more", "what was typed is lost"); Equal((page.Find("s0")!.Text, page.Revision), ("fn a", was)); Sequence(page.Held, new[] { "s0" });
        // Neither the older text runs in its place, nor does its result look like one of what is shown.
        Equal(page.Runs.Run("s0"), CellRuns.NoRoom); page.Runs.Checked(page.Find("s0")!.Digest, CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(9); Equal(host.Starts.Count, 1); Equal(page.Runs.Of("s0").Old, CellOld.Text);
        P7Good(page.Insert(3 - 1, PageCellKind.Script, "fn b")); Equal(page.Runs.RunFrom(page.Chosen!), null); page.Runs.Ended(P7End(host.Starts[^1]));
        Equal(page.Runs.RunFrom("t"), CellRuns.NoScript); P7Good(page.Type("s0", "fn a!", 2)); Equal((page.Held.Count, page.Find("s0")!.Text), (0, "fn a!"));
        // Back at the text that the file has, nothing is held any more.
        page.Type("s0", "fn a! and more", 3); P7Good(page.Type("s0", "fn a!", 4)); Equal((page.Held.Count, page.Shown("s0")), (0, "fn a!"));
        // A removed cell holds nothing up, and has it again when it comes back.
        page.Type("s0", "fn a! and more", 5); P7Good(page.Remove("s0")); Equal(page.Held.Count, 0); P7Good(page.StepBack()); Equal((page.Held.Count, page.Shown("s0")), (1, "fn a! and more"));
    }

    private static void AdrP7TheChosenCell()
    {
        var (page, reader, _, _) = P7Open("a", "b"); using var open = page; page.Go(1); Equal(page.Chosen, "t"); page.Go(5); Equal(page.Chosen, "s1"); page.Go(-1); Equal((page.Chosen, page.Inside), ("s0", false)); page.Choose("s0", true); Check(page.Inside, "not inside");
        // All that is typed during one stay in a cell is one step back; a stay after it is another.
        P7Good(page.Type("s0", "a1", 0)); P7Good(page.Type("s0", "a12", 0)); Equal(page.Back, 1); page.Choose("s0"); page.Choose("s0", true); P7Good(page.Type("s0", "a123", 0)); Equal(page.Back, 2); P7Good(page.StepBack()); Equal(page.Find("s0")!.Text, "a12"); P7Good(page.StepBack()); Equal(page.Find("s0")!.Text, "a");
        P7Good(page.Insert(1, PageCellKind.Script, "new", "m")); Equal((page.Cells[1].Id, page.Chosen, page.Inside), (page.Chosen, page.Cells[1].Id, false)); P7Good(page.Remove(page.Chosen!)); Equal(page.Chosen, "s0"); P7Good(page.Remove("s1")); Equal(page.Chosen, "s0"); P7Good(page.Remove("s0")); Equal(page.Chosen, "t"); P7Good(page.Remove("t")); Equal((page.Chosen, page.Cells.Count), (null, 0)); page.Go(1); P7Good(page.StepBack()); Equal(page.Chosen, "t");
        page.Dispose(); Check(reader.Gone && page.Text == null && page.Name("x")?.Why == NotebookPage.Closed, "a closed notebook took an edit");
    }

    // ----- what starts -----

    // What the texts of these tests do: p prepares, and of ? nobody can say it.
    private static CellDoes P7Does(string text) => text.Contains('p') ? CellDoes.More : text.Contains('?') ? CellDoes.Unknown : CellDoes.Reads;

    // Must never happen, 1: 500 runs by chance of edits, turns, commits, steps back, reopenings, other solves, imports and pauses. Beside the page stands the plain
    // rule: a cell starts by itself once after the solver's own edit, and by nothing else.
    private static void AdrP7OnlyTheSolversEditStartsACell()
    {
        int itself = 0, pressed = 0, imported = 0, late = 0;
        for (int seed = 0; seed < 500; seed++)
        {
            var chance = new Random(seed); var (page, reader, host, rerun) = P7Open("r", "p", "?", "rr"); double at = 0; int step = 1; string opening = "one", trail = "";
            // An import that prepares now, or reads again: while it prepares, a text with two r does more. Words from the checker may come late.
            bool prepares = false; CellDoes Does(string text) => prepares && text.Contains("rr") ? CellDoes.More : P7Does(text); var words = new List<(string Digest, CellDoes Says, long Imports)>();
            var edited = new Dictionary<string, double>(); var ran = new HashSet<string>(); var asked = new List<string>(); int seen = 0; CellRun? runs = null;
            string Cell() => page.Cells.Count == 0 ? "none" : page.Cells[chance.Next(page.Cells.Count)].Id;
            void Look(bool tick)
            {
                for (; seen < host.Starts.Count; seen++)
                {
                    CellRun run = host.Starts[seen]; PageCell cell = page.Find(run.Cell)!; string what = $"seed {seed}:{trail} > {run.Cell}";
                    Check(runs == null, what + ": two at once"); runs = run; Equal((run.Text, run.At), (cell.Text, P7At(step, opening)), what);
                    if (!run.ByItself) { Check(asked.Remove(run.Cell), what + ": nobody pressed for it"); ran.Add(run.Cell); pressed++; continue; }
                    Check(tick && edited.Remove(run.Cell, out double when) && at >= when + CellRuns.After, what + ": it started by itself without an edit, or too early");
                    Check(ran.Contains(run.Cell) && Does(run.Text) == CellDoes.Reads && !page.Runs.Paused && rerun.On, what + ": it may not start by itself"); itself++;
                }
            }
            void Quiet() { edited.Clear(); asked.Clear(); }
            void Other(string id) { edited.Remove(id); if (asked.Contains(id)) asked.Clear(); }
            for (int n = 0; n < 150; n++)
            {
                at += chance.NextDouble() * 0.5; string id = Cell(); int act = chance.Next(52) switch { < 24 and var any => any, >= 50 => 24, < 34 => 0, < 42 => 21, _ => 23 }; trail += $" {act}:{id}";
                if (chance.Next(4) == 0 && (page.Runs.Paused || !rerun.On)) { page.Runs.Paused = false; rerun.On = true; edited.Clear(); }
                switch (act)
                {
                    case < 6:
                        if (page.Find(id) is not { HasText: true } had) break;
                        string text = had.Text.Length > 4 ? "r" : had.Text + "rrrp?"[chance.Next(5)]; if (text == had.Text) break; bool back = chance.Next(6) == 0; Other(id); P7Good(page.Type(id, text, at, back));
                        if (!back && ran.Contains(id) && had.Kind == PageCellKind.Script && !page.Runs.Paused && rerun.On) edited[id] = at; break;
                    case 6: step++; page.Runs.Turned(P7At(step, opening)); Quiet(); break;
                    case 7: if (chance.Next(3) == 0) { opening += "'"; page.Runs.Turned(P7At(step, opening)); Quiet(); ran.Clear(); runs = null; } break;
                    case 8: page.Runs.Paused = !page.Runs.Paused; edited.Clear(); break;
                    case 9: if (chance.Next(3) == 0) { rerun.On = !rerun.On; edited.Clear(); } break;
                    case 10 or 11:
                        PageCell[] before = page.Cells.ToArray(); if ((act == 10 ? page.StepBack() : page.StepAgain()) != null) break;
                        foreach (PageCell one in before) if (page.Find(one.Id) is not { } now || now.Edit != one.Edit) { Other(one.Id); if (page.Find(one.Id)?.Kind != PageCellKind.Script) ran.Remove(one.Id); } break;
                    case 12: if (page.Remove(id) == null) { Other(id); ran.Remove(id); } break;
                    case 13: P7Good(page.Insert(chance.Next(page.Cells.Count + 1), PageCellKind.Script, "r")); break;
                    case 14: if (page.Become(id, chance.Next(2) == 0 ? PageCellKind.Text : PageCellKind.Script) == null) { Other(id); ran.Remove(id); } break;
                    case 15: page.Move(id, chance.Next(page.Cells.Count)); break;
                    case 16 or 17: if (page.Find(id)?.Kind == PageCellKind.Script) { edited.Remove(id); asked.Add(id); Equal(page.Runs.Run(id), null); } break;
                    case 18: if (page.Find(id)?.Kind == PageCellKind.Script) { asked.Clear(); foreach (PageCell one in page.Cells.SkipWhile(one => one.Id != id).Where(one => one.Kind == PageCellKind.Script)) { asked.Add(one.Id); edited.Remove(one.Id); } page.Runs.RunFrom(id); } break;
                    case 19: page.Runs.Stop(); Quiet(); break;
                    case 20 when chance.Next(6) == 0: string file = reader.Opened.Says!; page.Dispose(); Look(false); int starts = host.Starts.Count; page = new NotebookPage(reader = new P7Reader(file), host, rerun); page.Runs.Turned(P7At(step, opening)); Equal(host.Starts.Count, starts, "a reopening ran something"); Quiet(); ran.Clear(); runs = null; words.Clear(); break;
                    case 20 or 21: if (runs is { } run) { runs = null; page.Runs.Ended(chance.Next(3) > 0 ? P7End(run) : new CellEnd(run.Id, run.Digest, run.At.Step, run.At.State, null, "void")); } break;
                    case 24: prepares = !prepares; page.Runs.ChecksGone(); edited.Clear(); imported++; break;
                    default:
                        // The words that were on their way, and then a new question, whose word comes now or later.
                        foreach (var word in words) { if (word.Imports != page.Runs.Imports) late++; page.Runs.Checked(word.Digest, word.Says, word.Imports); } words.Clear();
                        if (page.Runs.Unchecked is { } cell) { var word = (cell.Digest, Does(cell.Text), page.Runs.Imports); if (chance.Next(3) == 0) words.Add(word); else page.Runs.Checked(word.Item1, word.Item2, word.Item3); } break;
                }
                Look(false); at += chance.NextDouble(); page.Runs.Tick(at); Look(true);
                // What was asked for twice, or is on its way, runs once.
                asked = asked.Intersect(page.Runs.Waiting).ToList(); Sequence(page.Runs.Waiting.Except(asked), Array.Empty<string>(), $"seed {seed}:{trail}: a cell waits that nobody asked for");
            }
            // And what may start does: nothing above is silent for want of starting at all.
            if (runs is { } last) { runs = null; page.Runs.Ended(P7End(last)); Look(false); }
            for (int n = 0; n < 40; n++) { if (runs is { } run) { runs = null; page.Runs.Ended(P7End(run)); } while (page.Runs.Unchecked is { } cell) page.Runs.Checked(cell.Digest, Does(cell.Text), page.Runs.Imports); at += 1; Look(false); page.Runs.Tick(at); Look(true); }
            string[] left = edited.Keys.Where(id => page.Find(id) is { } cell && Does(cell.Text) == CellDoes.Reads && page.Runs.Of(id).Old != CellOld.None).ToArray(); Sequence(left, Array.Empty<string>(), $"seed {seed}: {string.Join(",", left)} never ran again");
            page.Dispose();
        }
        Check(itself > 200 && pressed > 1000 && imported > 500 && late > 20, $"the runs by chance try little: {itself} by itself, {pressed} by a press, {imported} imports, {late} late words");
    }

    private static void AdrP7WhatIsNotKnownToReadWaitsForRun()
    {
        foreach (CellDoes says in Enum.GetValues<CellDoes>())
        {
            var (page, _, host, _) = P7Open("a"); using var open = page; P7Good(page.Type("s0", "b", 0)); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(5); Equal(host.Starts.Count, 0, "a cell started that the solver never ran");
            P7Ran(page, host, "s0"); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, page.Runs.Imports); P7Good(page.Type("s0", "c", 10)); page.Runs.Tick(10.59); page.Runs.Tick(11); Equal(host.Starts.Count, 1, "what the checker said of another text counted"); Equal(page.Runs.Unchecked?.Text, "c");
            page.Runs.Checked(P7Sha("c"), says, page.Runs.Imports); page.Runs.Tick(11.1); Equal(host.Starts.Count, says == CellDoes.Reads ? 2 : 1, says.ToString()); Equal(page.Runs.Unchecked, null);
            if (says != CellDoes.Reads) { page.Runs.Checked(P7Sha("c"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(20); Equal(host.Starts.Count, 1, "it started long after it was to wait for Run"); }
        }
        // Not before its time, and from the last key on; an import that changed takes the checker's word away.
        var (one, _, runs, _) = P7Open("a"); using var opened = one; P7Ran(one, runs, "s0"); foreach (string text in new[] { "b", "c" }) one.Runs.Checked(P7Sha(text), CellDoes.Reads, one.Runs.Imports);
        P7Good(one.Type("s0", "b", 1)); one.Runs.Tick(1.5); P7Good(one.Type("s0", "c", 1.5)); one.Runs.Tick(2.0); Equal(runs.Starts.Count, 1, "it ran before the last key was 0.6 s ago"); one.Runs.Tick(2.1); Equal((runs.Starts.Count, runs.Starts[^1].ByItself, runs.Starts[^1].Text), (2, true, "c"));
        one.Runs.Ended(P7End(runs.Starts[^1])); P7Good(one.Type("s0", "b", 3)); one.Runs.ChecksGone(); one.Runs.Tick(9); Equal(runs.Starts.Count, 2, "an old word of the checker counted");
    }

    private static void AdrP7ThePausePauses()
    {
        var (page, _, host, rerun) = P7Open("a"); using var open = page; P7Ran(page, host, "s0"); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, page.Runs.Imports); page.Runs.Checked(P7Sha("a"), CellDoes.Reads, page.Runs.Imports);
        foreach (Action<bool> pause in new Action<bool>[] { on => page.Runs.Paused = on, on => rerun.On = !on })
        {
            // An edit before the pause, and one in it: neither runs, then or after it.
            P7Good(page.Type("s0", "b", 0)); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, page.Runs.Imports); pause(true); page.Runs.Tick(5); pause(false); page.Runs.Tick(6); pause(true); P7Good(page.Type("s0", "a", 7)); page.Runs.Checked(P7Sha("a"), CellDoes.Reads, page.Runs.Imports); pause(false); page.Runs.Tick(9); Equal(host.Starts.Count, 1, "a pause did not pause");
        }
        P7Good(page.Type("s0", "ab", 10)); page.Runs.Checked(P7Sha("ab"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(11); Equal(host.Starts.Count, 2, "it does not go on after the pause"); page.Runs.Ended(P7End(host.Starts[^1]));
        page.Runs.Paused = true; Equal(page.Runs.Run("s0"), null); Equal(host.Starts.Count, 3, "the pause holds a press back");
    }

    // ----- results -----

    // Must never happen, 2.
    private static void AdrP7ALateResultFindsNoOtherCell()
    {
        void Late(string what, bool stands, Action<NotebookPage> act, Func<CellRun, CellEnd>? end = null)
        {
            var (page, _, host, _) = P7Open("a", "b"); using var open = page; P7Ran(page, host, "s0", "old"); Equal(page.Runs.Run("s0"), null); CellRun run = host.Starts[^1]; act(page); long was = page.Revision;
            Equal(page.Runs.Ended((end ?? (r => P7End(r, "new")))(run)), stands, what); Equal(page.Revision - was, stands ? 1 : 0, what); Equal(page.Find("s0")?.Result?.Text, page.Find("s0") == null || page.Find("s0")!.Kind == PageCellKind.Text ? null : stands ? "new" : "old", what);
            Check(page.Cells.All(cell => cell.Id == "s0" || cell.Result == null), what + ": another cell has it"); Check(!page.Runs.Ended(P7End(run, "twice")), what + ": it came twice"); Equal(page.Runs.Now, null, what);
        }
        Late("nothing happened", true, _ => { }); Late("the cell moved", true, page => P7Good(page.Move("s0", 2))); Late("another cell was edited", true, page => P7Good(page.Type("s1", "bb", 0)));
        Late("an edit", false, page => P7Good(page.Type("s0", "aa", 0))); Late("an edit and the same letters again", false, page => { P7Good(page.Type("s0", "aa", 0)); P7Good(page.Type("s0", "a", 0)); });
        Late("an edit and the way back", false, page => { P7Good(page.Type("s0", "aa", 0)); P7Good(page.StepBack()); }); Late("removed", false, page => P7Good(page.Remove("s0"))); Late("removed and back", false, page => { P7Good(page.Remove("s0")); P7Good(page.StepBack()); });
        Late("removed, and a new one in its place", false, page => { P7Good(page.Remove("s0")); P7Good(page.Insert(1, PageCellKind.Script, "a")); }); Late("a text by now", false, page => P7Good(page.Become("s0", PageCellKind.Text)));
        Late("another solve", false, page => page.Runs.Turned(P7At(1, "two"))); Late("no solve", false, page => page.Runs.Turned(null)); Late("closed", false, page => page.Dispose());
        Late("the run of another text", false, _ => { }, run => P7End(run, "new") with { Source = P7Sha("b") }); Late("another state", false, _ => { }, run => P7End(run, "new") with { State = new string('f', 64) }); Late("another step", false, _ => { }, run => P7End(run, "new") with { Step = 2 });
        // The same file opened again is another notebook: its cell has the same id.
        var (first, _, host, rerun) = P7Open("a"); Equal(first.Runs.Run("s0"), null); CellRun left = host.Starts[^1]; first.Dispose(); Equal(host.Stops[^1], left, "a closed notebook runs on"); var (again, _, other, _) = P7Open("a"); using var opened = again; Equal(again.Runs.Run("s0"), null); Check(!again.Runs.Ended(P7End(left)) && again.Find("s0")!.Result == null, "a run of the closed notebook gave it a result"); Equal(other.Starts.Count, 1);
    }

    private static void AdrP7AResultIsOldAfterATurnAndAfterAnEdit()
    {
        var (page, reader, host, _) = P7Open("a", "b"); using var open = page; long was = page.Revision; string? file = page.Text; P7Ran(page, host, "s0"); Check(page.Revision > was && page.Text != file, "a new result leaves the notebook saved"); CellNow Now() => page.Runs.Of("s0"); Equal(Now(), new CellNow(false, false, null, CellOld.None)); Equal(page.Find("s0")!.Result!.Step, 1L);
        (was, file) = (page.Revision, page.Text); page.Runs.Turned(P7At(2)); Equal(Now().Old, CellOld.Turn); Check(Now().Dim, "it is not dimmed"); page.Runs.Turned(P7At(1)); Equal(Now().Old, CellOld.None); page.Runs.Turned(P7At(1, more: " a lock")); Equal(Now().Old, CellOld.Solve); page.Runs.Turned(P7At(1) with { State = new string('f', 64) }); Equal(Now().Old, CellOld.Turn); page.Runs.Turned(null); Equal(Now().Old, CellOld.Solve); page.Runs.Turned(P7At(1)); Equal((page.Revision, page.Text), (was, file), "a result that dims makes the notebook unsaved");
        P7Good(page.Type("s0", "aa", 0)); Equal(Now().Old, CellOld.Text); page.Runs.Turned(P7At(2)); Equal(Now().Old, CellOld.Text | CellOld.Turn); P7Good(page.StepBack()); Equal(Now().Old, CellOld.Turn); Equal(page.Runs.Of("s1").Old, CellOld.None, "a cell without a result has an old one"); Equal(host.Starts.Count, 1, "something ran");
        // A result that took too much room is said, and the older one stays.
        host.Says = _ => null; P7Ran(page, host, "s0", "two"); Equal((Now().Old, page.Find("s0")!.Result!.Text), (CellOld.None, "two"));
    }

    private static void AdrP7AFailedRunLeavesTheOldResult()
    {
        var (page, _, host, _) = P7Open("a"); using var open = page; P7Ran(page, host, "s0"); Equal(page.Runs.Run("s0"), null); CellNow now = page.Runs.Of("s0"); Check(now is { Runs: true, Dim: true } && page.Find("s0")!.Result!.Text == "14", "the old result is gone, or looks new, while another run goes on");
        CellRun run = host.Starts[^1]; Check(!page.Runs.Ended(new CellEnd(run.Id, run.Digest, 1, run.At.State, null, "it divides by zero")), "a failed run gave a result"); now = page.Runs.Of("s0"); Equal((now.Runs, now.Why, now.Dim, page.Find("s0")!.Result!.Text), (false, "it divides by zero", true, "14"));
        host.Says = _ => "there is no runtime"; Equal(page.Runs.Run("s0"), null); Equal(page.Runs.Of("s0").Why, "there is no runtime"); host.Says = _ => null; P7Ran(page, host, "s0", "15"); Equal(page.Runs.Of("s0"), new CellNow(false, false, null, CellOld.None));
        Equal(page.Runs.Run("t"), CellRuns.NoScript); host.Says = _ => "there is no runtime"; page.Runs.Run("s0"); page.Runs.Turned(P7At(2)); Equal(page.Runs.Of("s0").Why, "there is no runtime"); page.Runs.Turned(P7At(2, "two")); Equal(page.Runs.Of("s0").Why, null, "what failed in one solve is said in another"); page.Runs.Turned(null); Equal(page.Runs.Run("s0"), SessionRows.NoSession);
    }

    // ----- the queue -----

    private static void AdrP7RunFromHereIsOneAfterAnother()
    {
        var (page, _, host, _) = P7Open("a", "b", "c"); using var open = page; P7Good(page.Insert(2, PageCellKind.Text, "between")); Equal(page.Runs.RunFrom("s0"), null); Equal((host.Starts.Count, host.Starts[0].Cell), (1, "s0")); Sequence(page.Runs.Waiting, new[] { "s1", "s2" }); Check(page.Runs.Of("s1") is { Waits: true, Runs: false, Dim: true } && page.Runs.Of("s0") is { Waits: false, Runs: true } && CellNow.Waiting == "waiting", "what waits");
        // A run that failed ends the others no more than one that gave a result.
        CellRun first = host.Starts[0]; page.Runs.Ended(new CellEnd(first.Id, first.Digest, 1, first.At.State, null, "no")); Equal(host.Starts[^1].Cell, "s1"); P7Good(page.Type("s0", "aa", 0)); P7Good(page.Move("s2", 0)); Sequence(page.Runs.Waiting, new[] { "s2" }); page.Runs.Ended(P7End(host.Starts[^1])); Equal(host.Starts[^1].Cell, "s2"); page.Runs.Ended(P7End(host.Starts[^1])); Equal((host.Starts.Count, page.Runs.Waiting.Count, page.Runs.Now), (3, 0, null));
        Equal(page.Runs.RunFrom("s1"), null); Sequence(host.Starts.Skip(3).Select(run => run.Cell).Concat(page.Runs.Waiting), new[] { "s1" }, "a cell above ran");
    }

    private static void AdrP7WhatEndsTheQueue()
    {
        void Ends(string what, Action<NotebookPage> act, bool ends = true)
        {
            var (page, _, host, _) = P7Open("a", "b", "c"); using var open = page; page.Runs.RunFrom("s0"); act(page); Equal(page.Runs.Waiting.Count, ends ? 0 : 2, what); page.Runs.Ended(P7End(host.Starts[0])); Equal(host.Starts.Count, ends ? 1 : 2, what + ": what waited");
        }
        Ends("a turn", page => page.Runs.Turned(P7At(2))); Ends("a commit to the same state", page => page.Runs.Turned(P7At(1, more: " later"))); Ends("another solve", page => page.Runs.Turned(P7At(1, "two"))); Ends("an edit of a waiting cell", page => P7Good(page.Type("s2", "cc", 0))); Ends("a waiting cell removed", page => P7Good(page.Remove("s1"))); Ends("a waiting cell made a text", page => P7Good(page.Become("s1", PageCellKind.Text))); Ends("Stop", page => page.Runs.Stop());
        Ends("another module name of a waiting cell", page => P7Good(page.NameModule("s1", "other"))); Ends("another module name of the cell that runs", page => P7Good(page.NameModule("s0", "other")), false);
        Ends("the way back of a waiting cell", page => { P7Good(page.Type("s1", "bb", 0)); page.Runs.RunFrom("s0"); Equal(page.Runs.Waiting.Count, 2); P7Good(page.StepBack()); }, true);
        Ends("nothing", _ => { }, false); Ends("the same place again", page => page.Runs.Turned(P7At(1)), false); Ends("an edit of a text", page => P7Good(page.Type("t", "more", 0)), false); Ends("a name", page => P7Good(page.Name("x")), false);
    }

    private static void AdrP7APressIsNeverLost()
    {
        // While a run ends by Stop, a press for the same cell is a new one. One that is on its way is the run that is asked for.
        var (page, _, host, _) = P7Open("a", "b"); using var open = page; page.Runs.Run("s0"); page.Runs.Run("s0"); Equal((host.Starts.Count, page.Runs.Waiting.Count), (1, 0)); page.Runs.Stop(); page.Runs.Stop(); Equal(host.Stops.Count, 1, "it was stopped twice"); page.Runs.Run("s0"); Sequence(page.Runs.Waiting, new[] { "s0" }); CellRun run = host.Starts[0]; page.Runs.Ended(new CellEnd(run.Id, run.Digest, 1, run.At.State, null, "you stopped it")); Equal(host.Starts.Count, 2, "the press was lost"); page.Runs.Ended(P7End(host.Starts[^1]));
        // What runs by itself gives way to a press for another cell, and to an edit of its own.
        page.Runs.Checked(P7Sha("aa"), CellDoes.Reads, page.Runs.Imports); P7Good(page.Type("s0", "aa", 0)); page.Runs.Checked(P7Sha("aa"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(1); CellRun own = host.Starts[^1]; Check(own.ByItself, "it did not start"); page.Runs.Run("s1"); Equal(host.Stops[^1].Id, own.Id); page.Runs.Ended(new CellEnd(own.Id, own.Digest, 1, own.At.State, null, "stopped")); Equal(host.Starts[^1].Cell, "s1"); page.Runs.Ended(P7End(host.Starts[^1]));
        P7Good(page.Type("s0", "aaa", 2)); page.Runs.Checked(P7Sha("aaa"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(3); own = host.Starts[^1]; page.Runs.RunFrom("s0"); Equal((host.Stops[^1].Id == own.Id, page.Runs.Now!.ByItself), (false, false), "the run that was asked for was stopped"); Sequence(page.Runs.Waiting, new[] { "s1" }); P7Good(page.Type("s0", "aaaa", 4)); Equal(host.Stops[^1].Id, own.Id, "a run of an older text goes on");
    }

    // ----- what the first reader of this piece found -----

    private static void AdrP7NoStepChangesTheFileUnseen()
    {
        var (page, reader, _, _) = P7Open("a", "b"); using var open = page; reader.Room = 6; P7Good(page.Type("s0", "a1", 0)); page.Choose("s0"); page.Choose("s0", true); P7Good(page.Type("s0", "a12", 1)); P7Good(page.StepBack()); P7Good(page.StepAgain()); P7Good(page.StepBack());
        string? file = page.Text; Check(page.Type("s0", "a1 and much more", 2) != null, "it had room"); var was = (page.Back, page.Again, page.Revision);
        Equal(page.StepBack(), new NotebookProblem(2, 1, CellRuns.NoRoom)); Equal(page.StepAgain(), new NotebookProblem(2, 1, CellRuns.NoRoom)); Equal((page.Text, page.Shown("s0"), (page.Back, page.Again, page.Revision)), (file, "a1 and much more", was), "a step changed the file behind the text that is shown");
        P7Good(page.Type("s0", "a1", 3)); P7Good(page.StepAgain()); Equal(page.Find("s0")!.Text, "a12", "the way forth is gone"); P7Good(page.StepBack()); P7Good(page.StepBack()); Equal(page.Find("s0")!.Text, "a");
    }

    private static void AdrP7AReopenedNotebookKnowsItsOldResults()
    {
        var (page, _, host, rerun) = P7Open("a"); P7Ran(page, host, "s0"); PageCell cell = page.Find("s0")!; PageResult of = cell.Result!; page.Runs.Turned(P7At(1, more: " a lock")); Equal(page.Runs.Of("s0").Old, CellOld.Solve); page.Dispose();
        NotebookPage Opened(string run)
        {
            var result = new JsonObject { ["text"] = of.Text, ["value"] = of.Value, ["step"] = of.Step, ["state"] = of.State, ["source"] = of.Source, ["run"] = run };
            var cells = new JsonArray { new JsonObject { ["id"] = "s0", ["kind"] = "script", ["known"] = true, ["module"] = "m0", ["text"] = "a", ["digest"] = cell.Digest, ["result"] = result } };
            return new NotebookPage(new P7Reader(new JsonObject { ["version"] = 1, ["title"] = "Ring", ["cells"] = cells, ["size"] = 1 }.ToJsonString()), host, rerun);
        }
        using (NotebookPage again = Opened(of.Run)) { Equal(again.Runs.Of("s0").Old, CellOld.Solve, "no solve is open"); again.Runs.Turned(P7At(1, more: " a lock")); Equal(again.Runs.Of("s0").Old, CellOld.Solve, "a reopening made an old result fresh"); again.Runs.Turned(P7At(1)); Equal(again.Runs.Of("s0").Old, CellOld.None); }
        // Of a run of another sitting only the file speaks: the text, the step and the state.
        using NotebookPage other = Opened("another sitting"); other.Runs.Turned(P7At(1)); Equal(other.Runs.Of("s0").Old, CellOld.None); other.Runs.Turned(P7At(2)); Equal(other.Runs.Of("s0").Old, CellOld.Turn);
    }

    private static void AdrP7ALateWordOfTheCheckerIsNone()
    {
        var (page, _, host, _) = P7Open("a"); using var open = page; P7Ran(page, host, "s0"); P7Good(page.Type("s0", "b", 0)); long asked = page.Runs.Imports; Equal(page.Runs.Unchecked?.Text, "b"); page.Runs.ChecksGone(); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, asked);
        P7Good(page.Type("s0", "bb", 1)); P7Good(page.Type("s0", "b", 1)); page.Runs.Tick(5); Equal(host.Starts.Count, 1, "a word from before the import changed started a cell"); Equal(page.Runs.Unchecked?.Text, "b", "the checker is not asked again"); page.Runs.Checked(P7Sha("b"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(6); Equal(host.Starts.Count, 2);
    }

    private static void AdrP7TheSettingIsKept()
    {
        using var folder = new TestFolder(); string file = Path.Combine(folder.Path, OwnSettings.FileName); var cells = new RerunSetting(); Check(cells.On, "it is off at first"); Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path) { Cells = cells }; own.Lay(look); Check(!File.Exists(file), "the start wrote a file");
        cells.On = false; Equal(own.Keep(look), null); Equal(JsonNode.Parse(File.ReadAllText(file))!["write"]!["rerun"]!.GetValue<bool>(), false); var next = new RerunSetting(); new OwnSettings(folder.Path) { Cells = next }.Lay(SettingsLook()); Check(!next.On, "the next start forgot it");
        // A window without notebooks leaves it in the file.
        look = SettingsLook(); var other = new OwnSettings(folder.Path); other.Lay(look); look.HighContrast = true; Equal(other.Keep(look), null); next = new RerunSetting(); look = SettingsLook(); new OwnSettings(folder.Path) { Cells = next }.Lay(look); Equal((next.On, look.HighContrast), (false, true));
        // A value of another form is no setting: the file is put aside, and it is on.
        File.WriteAllText(file, """{"format":"magic600-own-settings","version":1,"write":{"rerun":"no"}}"""); next = new RerunSetting(); own = new OwnSettings(folder.Path) { Cells = next }; own.Lay(SettingsLook()); Check(next.On && own.Line != null, "a damaged setting counted");
    }

    // ----- what another reader of this piece found -----

    private static void AdrP7AChangedImportMakesItsResultsOld()
    {
        var (page, _, host, rerun) = P7Open("import m", "b", "import n"); using var open = page; foreach (string id in new[] { "s0", "s1", "s2" }) P7Ran(page, host, id); var (was, file) = (page.Revision, page.Text);
        page.Runs.ChecksGone(); Check(page.Runs.Of("s0") is { Dim: true } old && old.Old != CellOld.None, "a result that was made with the older import looks fresh"); Equal(page.Runs.Of("s1").Old, CellOld.None, "a cell without an import has an old one"); Equal((page.Revision, page.Text, host.Starts.Count), (was, file, 3), "it makes the notebook unsaved, or runs something");
        // A turn and the way back do not make it fresh, a run does.
        page.Runs.Turned(P7At(2)); page.Runs.Turned(P7At(1)); Check(page.Runs.Of("s0").Dim, "it is fresh after a turn and back"); P7Ran(page, host, "s0", "new"); Equal(page.Runs.Of("s0"), new CellNow(false, false, null, CellOld.None));
        // A run on its way was begun with the older one: it is stopped and gives nothing, and what waits with such an import does not run. One without an import goes on.
        page.Runs.RunFrom("s0"); CellRun run = host.Starts[^1]; page.Runs.ChecksGone(); Equal(host.Stops[^1], run, "it goes on with the older import"); Equal(page.Runs.Waiting.Count, 0); Check(!page.Runs.Ended(P7End(run, "late")) && page.Find("s0")!.Result!.Text == "new" && page.Runs.Of("s0") is { Why: null, Runs: false, Dim: true }, "a run of the older import landed");
        Equal(page.Runs.Run("s1"), null); page.Runs.ChecksGone(); Check(page.Runs.Ended(P7End(host.Starts[^1])) && !page.Runs.Of("s1").Dim, "a run without an import was stopped");
        // What is not in sight when the import changes: a removed cell, and a notebook that is closed.
        P7Ran(page, host, "s2"); P7Good(page.Remove("s2")); page.Runs.ChecksGone(); P7Good(page.StepBack()); Check(page.Find("s2")!.Result != null && page.Runs.Of("s2").Dim, "a cell that came back looks fresh");
        using NotebookPage again = P7Again(page, "s2", host, rerun); Check(again.Runs.Of("s2").Dim, "a notebook that opens again looks fresh");
        // Of a result of an earlier sitting the file says no import, so it is old from the first change on. One word of a change is for all notebooks of the window.
        var sitting = new CellSitting(); using NotebookPage one = P7Again(page, "s2", host, rerun, sitting, "earlier"), other = P7Again(page, "s2", host, rerun, sitting, "earlier"); Equal(one.Runs.Of("s2").Old, CellOld.None, "it is old though nothing changed"); other.Runs.ChecksGone(); Equal((one.Runs.Of("s2").Old, one.Runs.Imports), (CellOld.Import, 1L), "the other notebook does not know of it");
    }

    // The notebook that has this one cell as it is now, opened anew.
    private static NotebookPage P7Again(NotebookPage of, string id, P7Host host, RerunSetting rerun, CellSitting? sitting = null, string? run = null)
    {
        PageCell cell = of.Find(id)!; PageResult had = cell.Result!; var result = new JsonObject { ["text"] = had.Text, ["value"] = had.Value, ["step"] = had.Step, ["state"] = had.State, ["source"] = had.Source, ["run"] = run ?? had.Run };
        var cells = new JsonArray { new JsonObject { ["id"] = id, ["kind"] = "script", ["known"] = true, ["module"] = cell.Module, ["text"] = cell.Text, ["digest"] = cell.Digest, ["result"] = result } };
        var page = new NotebookPage(new P7Reader(new JsonObject { ["version"] = 1, ["title"] = "Ring", ["cells"] = cells, ["size"] = 1 }.ToJsonString()), host, rerun, sitting); page.Runs.Turned(P7At(1)); return page;
    }

    private static void AdrP7ARunBelongsToItsStep()
    {
        foreach (bool from in new[] { false, true })
        {
            var (page, _, host, _) = P7Open("a", "b"); using var open = page; page.Runs.Run("s0"); CellRun before = host.Starts[^1]; page.Runs.Turned(P7At(2)); Check(page.Runs.Of("s0").Runs, "a turn ended it"); Equal(from ? page.Runs.RunFrom("s0") : page.Runs.Run("s0"), null);
            Check(page.Runs.Waiting.FirstOrDefault() == "s0" && host.Stops.Count == 1 && host.Stops[0].Id == before.Id, "the press was dropped, since the run of the step before still goes"); Check(!page.Runs.Ended(P7End(before, "before")), "the result of the step before stands for the one that was asked for");
            CellRun now = host.Starts[^1]; Equal((host.Starts.Count, now.Cell, now.At), (2, "s0", P7At(2))); Check(page.Runs.Ended(P7End(now, "now")) && page.Runs.Of("s0").Old == CellOld.None && page.Find("s0")!.Result!.Text == "now", "it does not land"); Equal(host.Starts.Count, from ? 3 : 2);
        }
        // Where nobody asks again, or for another cell alone, it lands as what it is: a result of the step before.
        var (one, _, runs, _) = P7Open("a", "b"); using var opened = one; one.Runs.Run("s0"); one.Runs.Turned(P7At(2)); one.Runs.Run("s1"); Equal(runs.Stops.Count, 0, "a press for another cell ends one of the solver's"); Check(one.Runs.Ended(P7End(runs.Starts[0])) && one.Runs.Of("s0").Old == CellOld.Turn, "it is not one of the step before"); Equal(runs.Starts[^1].Cell, "s1");
        // Another name of its module is no other text, also after a turn.
        one.Runs.Ended(P7End(runs.Starts[^1])); one.Runs.Run("s0"); one.Runs.Turned(P7At(3)); P7Good(one.NameModule("s0", "other")); Equal(runs.Stops.Count, 0, "another module name ended the run");
    }

    private static void AdrP7AfterStopNothingLands()
    {
        var (page, _, host, _) = P7Open("a", "b"); using var open = page; page.Runs.Run("s0"); page.Runs.Stop(); Check(!page.Runs.Of("s0").Runs, "a stopped run looks as if it went on"); Check(!page.Runs.Ended(P7End(host.Starts[^1])) && page.Find("s0")!.Result == null, "a result came after Stop");
        P7Ran(page, host, "s0", "first"); page.Runs.Run("s0"); page.Runs.Stop(); CellRun run = host.Starts[^1]; page.Runs.Ended(new CellEnd(run.Id, run.Digest, 1, run.At.State, null, "stopped")); Equal((page.Runs.Of("s0"), page.Find("s0")!.Result!.Text), (new CellNow(false, false, null, CellOld.None), "first"), "the solver's own Stop is said as a fault");
        // A run that began by itself is put aside for a press. That is no fault either.
        P7Good(page.Type("s0", "aa", 0)); page.Runs.Checked(P7Sha("aa"), CellDoes.Reads, page.Runs.Imports); page.Runs.Tick(1); run = host.Starts[^1]; Check(run.ByItself, "it did not start"); page.Runs.Run("s1"); page.Runs.Ended(new CellEnd(run.Id, run.Digest, 1, run.At.State, null, "stopped")); Equal(page.Runs.Of("s0"), new CellNow(false, false, null, CellOld.Text), "a run that was put aside says a fault"); Equal(host.Starts[^1].Cell, "s1", "the press is lost");
        // A press after Stop is for a run of its own, whatever the stopped one still says.
        page.Runs.Stop(); page.Runs.Run("s1"); run = host.Starts[^1]; Check(page.Runs.Of("s1") is { Runs: false, Waits: true } && !page.Runs.Ended(P7End(run, "late")) && page.Find("s1")!.Result == null && host.Starts[^1].Id != run.Id, "the stopped run answers the new press");
    }

    private static void AdrP7ARefusedEditEndsTheRun()
    {
        var (page, reader, host, _) = P7Open("fn a", "fn b"); using var open = page; reader.Room = 6; page.Runs.RunFrom("s0"); Check(page.Type("s1", "fn b and more", 0) != null, "it had room"); Equal(page.Runs.Waiting.Count, 0); page.Runs.RunFrom("s0"); CellRun run = host.Starts[^1];
        Check(page.Type("s0", "fn a and more", 1) != null, "it had room"); Equal(host.Stops.LastOrDefault()?.Id, run.Id, "the run of the text before goes on"); Check(!page.Runs.Of("s0").Runs, "it looks as if it went on");
        // Also where the solver takes the edit back before the run ends.
        P7Good(page.Type("s0", "fn a", 2)); Check(!page.Runs.Ended(P7End(run)) && page.Find("s0")!.Result == null && page.Runs.Of("s0").Why == null, "the result of the text before landed"); P7Ran(page, host, "s0");
    }

    private static void AdrP7AClosedPageTakesNoText()
    {
        var (page, reader, host, _) = P7Open("a"); page.Dispose(); int edits = reader.Edits; foreach (string text in new[] { "ab", "a" }) Equal(page.Type("s0", text, 0)?.Why, NotebookPage.Closed, "a closed page took a text"); Equal((page.Shown("s0"), page.Held.Count, reader.Edits, host.Starts.Count), ("a", 0, edits, 0), "it keeps a text that nobody saves");
    }

    private static void AdrP7ARunKeepsTheImportsItBeganWith()
    {
        // The end of a run is passed on while only the first of two notebooks has heard of the change.
        var sitting = new CellSitting(); var (page, _, host, rerun) = P7Open("import m"); using var open = page; P7Ran(page, host, "s0");
        using NotebookPage one = P7Again(page, "s0", host, rerun, sitting), other = P7Again(page, "s0", host, rerun, sitting); Equal(other.Runs.Run("s0"), null); CellRun run = host.Starts[^1]; bool passed = false;
        one.Changed += () => { if (passed) return; passed = true; other.Runs.Ended(P7End(run, "late")); };
        one.Runs.ChecksGone(); Check(passed, "the test passes nothing on"); Check(other.Runs.Of("s0").Dim, "a result of the older import looks fresh");
    }

    private static void AdrP7ATextThatWasTakenBackJoinsNoOlderStay()
    {
        var (page, reader, _, _) = P7Open("a", "b"); using var open = page; reader.Room = 6; P7Good(page.Type("s0", "a1", 1)); page.Choose("s1"); page.Choose("s0"); Check(page.Type("s0", "a1 and more", 2) != null, "the test has room"); P7Good(page.Type("s0", "a1", 3)); P7Good(page.Type("s0", "a12", 4));
        P7Good(page.StepBack()); Equal(page.Shown("s0"), "a1", "one undo takes two stays back"); P7Good(page.StepBack()); Equal(page.Shown("s0"), "a");
        // A step back that has no room is refused and stays, so the next key is a step of its own.
        (page, reader, _, _) = P7Open("longer"); using var again = page; P7Good(page.Type("s0", "l", 1)); reader.Room = 3; Check(page.StepBack() != null, "the test has room"); P7Good(page.Type("s0", "lo", 2)); reader.Room = 9; P7Good(page.StepBack()); Equal(page.Shown("s0"), "longer", "the stay was not one");
    }
}
