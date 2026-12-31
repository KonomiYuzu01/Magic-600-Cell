using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P4-05, after its first read: the window's tests read what the host really answers. The file was written by
// renderer/bridge/editor/tests/preview_answers.rs, which plays the cases on the host and fails where the file is not what the
// host says; the command that writes it anew stands in that test. A test may give a field of an answer another value, and can
// neither add a field nor give one another kind, so nothing here can answer what the host does not.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P4AnswerTests() => new (string, Action)[]
    {
        ("K2P4TheWindowReadsTheHostsAnswers", K2P4TheWindowReadsTheHostsAnswers),
        ("K2P4AProgramsWordIsShown", K2P4AProgramsWordIsShown),
        ("K2P4TheWindowReadsWhatTheHostBuilt", K2P4TheWindowReadsWhatTheHostBuilt),
        ("K2P4EscEndsAWorkBesideAnUnseenPreview", K2P4EscEndsAWorkBesideAnUnseenPreview),
        ("K2P4TheRealReasonIsSaid", K2P4TheRealReasonIsSaid),
        ("K2P4TheCommitButtonSaysWhatItDoes", K2P4TheCommitButtonSaysWhatItDoes),
        ("K2P4TheStagedLettersComeBack", K2P4TheStagedLettersComeBack),
    };

    private static readonly Lazy<string> K2P4File = new(() => Read("tests/host_preview_answers.json"));
    private static JsonObject K2P4Cases() => JsonNode.Parse(K2P4File.Value)!.AsObject();

    // The host's answer `part` ("state", "result", "receipt", "error") in the case `name`, with other values in fields that it has.
    private static string K2P4Real(string name, string part, params (string Path, object? Value)[] set)
    {
        JsonNode answer = K2P4Cases()[name]?[part] ?? throw new InvalidOperationException($"the host's file has no {part} of the case {name}");
        foreach (var (path, value) in set)
        {
            string[] steps = path.Split('.');
            JsonNode? at = answer;
            foreach (string step in steps[..^1]) at = at?[step];
            Check(at is JsonObject fields && fields.ContainsKey(steps[^1]), $"the host writes no {path} in the {part} of the case {name}");
            JsonNode? now = value switch { null => null, JsonNode node => node.DeepClone(), _ => JsonSerializer.SerializeToNode(value) }, was = at![steps[^1]];
            Check(was == null || now == null || was.GetValueKind() == now.GetValueKind() || was.GetValueKind() is JsonValueKind.True or JsonValueKind.False && now.GetValueKind() is JsonValueKind.True or JsonValueKind.False,
                $"the host writes {path} as another kind in the {part} of the case {name}");
            at[steps[^1]] = now;
        }
        return answer.ToJsonString();
    }

    // The state with a preview of the number `id`, or none. `end` and `computing` are K2P4End and K2P4Work.
    private static string K2P4State(ulong? id, bool presented = false, int remaining = 0, JsonNode? end = null, JsonNode? computing = null) =>
        K2P4Real("typed", "state", ("preview", id), ("presented", presented), ("remaining_ms", remaining), ("end", end), ("computing", computing));
    private static JsonNode K2P4End(ulong id, string state) =>
        JsonNode.Parse(K2P4Real(state, "state", ("end.preview", id)))!["end"] is { } end && end["state"]!.GetValue<string>() == state ? end : throw new InvalidOperationException("the host names no such end: " + state);
    private static JsonNode K2P4Work(ulong id, int letters) => JsonNode.Parse(K2P4Real("at work", "state", ("computing.preview", id), ("computing.letters", letters)))!["computing"]!;

    // The result of a program's word as preview `id`, as long as a long word, or of a word of the menu; with other values where a test needs them.
    private static string K2P4Result(ulong id, params (string Path, object? Value)[] set) =>
        K2P4Real("program", "result", set.Prepend(("value.primitive_count", 500)).Prepend(("effect.preview", id)).Prepend(("value.id", id)).Prepend(("preview", id)).ToArray());
    private static string K2P4MenuResult(ulong id) => K2P4Real("menu word", "result", ("preview", id), ("value.id", id), ("effect.preview", id), ("value.commit_args.preview", id));
    private static JsonNode K2P4Origin(string kind, string? from = null) => K2P4Cases()["origins"]!.AsArray()
        .Single(origin => origin!["kind"]!.GetValue<string>() == kind && origin["from"]?["kind"]!.GetValue<string>() == from)!.DeepClone();

    // The receipt of a preview row that ended so: the host's own of a cut and of a word that was stopped.
    private static CommandReceipt K2P4Told(string outcome) =>
        CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P4Real(outcome is "no_effect" or "committed" ? "cut" : "work ended", "receipt", ("outcome", outcome)) + "]}").Single();

    private static ulong K2P4Number(string name) => K2P4Cases()[name]!["state"]!["preview"]!.GetValue<ulong>();

    // Finding 1, the kind of fault: a field that the window reads and the host does not write.
    private static void K2P4TheWindowReadsTheHostsAnswers()
    {
        JsonObject cases = K2P4Cases();
        foreach (var (name, kept) in cases)
        {
            if (kept is not JsonObject one) continue;
            HostPreview? state = HostPreview.Read(one["state"]!.ToJsonString()); Check(state != null, "the window does not read the state of: " + name);
            Equal(state!.Id != null, one.ContainsKey("result"), name + ": a preview that is pending has its result, whoever made it");
            if (state.Id is not { } id) continue;
            HostWord? word = HostWord.Read(one["result"]!.ToJsonString(), id);
            Equal(word == null, state.End?.State == "stale", name + ": the window reads the result of each preview that is not out of date");
            if (word != null) Check(word.Steps > 0 && word.Facts.Moved > 0 && word.Facts.Effects.Sum(e => e.Moved) == word.Facts.Moved, name + ": the whole effect");
            // The host works out no end of a word that the protection refuses.
            if (word != null) Equal(word.Facts.AfterDigest.Length, word.Refusal == null ? 64 : 0, name + ": the state after it");
        }
        // Each case says what it is named after.
        HostPreview At(string name) => HostPreview.Read(K2P4Real(name, "state"))!;
        Equal(HostPreview.Refusal(At("typed"), K2P4Number("typed")), null, "a preview that a frame showed");
        foreach (string name in new[] { "typed, not shown", "scrubbed", "refused commit", "cut", "program" }) Equal(HostPreview.Refusal(At(name), K2P4Number(name)), HostPreview.NotShown, name);
        Equal(HostPreview.Refusal(At("at work"), K2P4Number("at work")), HostPreview.AtWork(24)); Equal(At("work ended").Working, null);
        Equal(HostPreview.Refusal(At("stale"), K2P4Number("stale")), HostPreview.OutOfDate); Equal(At("dropped").End!.State, "dropped"); Equal(At("committed").End!.State, "committed"); Equal(At("nothing").Id, null);
        Equal(HostWord.Read(K2P4Real("cut", "result"), K2P4Number("cut"))!.Source, "First 2 of 4, Typed word");
        // A preview says that its program read the state, in the place where it says which kind of source made it.
        const string reader = "program that read the state";
        Equal(HostWord.Read(K2P4Real(reader, "result"), K2P4Number(reader))!.Source, "Program \u00b7 read the state"); Equal(HostWord.Read(K2P4Real("program", "result"), K2P4Number("program"))!.Source, "Program");
        Equal(HostWord.Read(K2P4Real(reader, "result", ("effect.origin", JsonNode.Parse("{\"kind\":\"part\",\"first\":2,\"of\":3,\"from\":{\"kind\":\"script\"}}"))), K2P4Number(reader))!.Source, "First 2 of 3, Program \u00b7 read the state");
        // So does every other word that has such a program's part in it: the host says it of the whole word, whatever it is by now.
        string? Reads(string origin) => HostWord.Read(K2P4Real(reader, "result", ("effect.origin", JsonNode.Parse(origin))), K2P4Number(reader))!.Source;
        const string macro = "{\"kind\":\"macro\",\"record\":\"macro/cycle\",\"version\":1}";
        Equal(Reads(macro), "Saved macro \u00b7 read the state"); Equal(Reads("null"), "Unnamed source \u00b7 read the state"); Equal(Reads("{\"kind\":\"typed\"}"), "Typed word \u00b7 read the state");
        Equal(Reads("{\"kind\":\"part\",\"first\":2,\"of\":3,\"from\":" + macro + "}"), "First 2 of 3, Saved macro \u00b7 read the state");
        Equal(Reads("{\"kind\":\"way\",\"ways\":[],\"from\":" + macro + "}"), "Way from the table, Saved macro \u00b7 read the state");
        // A word with a way of the program's table can be committed, and says what it is.
        string? Way(string from) => HostWord.Read(K2P4Real("typed", "result", ("effect.origin", JsonNode.Parse("{\"kind\":\"way\",\"ways\":[{\"node\":100}]" + from + "}"))), K2P4Number("typed"))!.Source;
        Equal(Way(""), "Way from the table"); Equal(Way(",\"from\":{\"kind\":\"macro\",\"record\":\"macro/cycle\",\"version\":1}"), "Way from the table, Saved macro"); Equal(Way(",\"from\":null"), "Way from the table, Unnamed source");
        Equal(HostWord.Read(K2P4Real("typed", "result", ("effect.origin", JsonNode.Parse("{\"kind\":\"way\",\"ways\":[],\"from\":{\"kind\":\"fairy\"}}"))), K2P4Number("typed"))!.Refusal, HostWord.UnknownSource);
        Equal(HostWord.Read(K2P4Real("against the protection", "result"), K2P4Number("against the protection"))!.Refusal, "it moves the protected orbit 3");
        Equal(HostWord.Read(K2P4Real("menu word", "result"), K2P4Number("menu word"))!.Row, WordCommit.Row, "a word of the menu has a commit of its own");
        Check(K2P4Cases()["refused commit"]!["error"]!.GetValue<string>().Contains("no presented preview", StringComparison.Ordinal), "the session's own refusal");
        // Without a field that the window reads, it reads nothing at all, so a field that the host stops to write fails above.
        void Needs(Func<string, bool> reads, string name, string part, params string[] paths)
        {
            Check(reads(K2P4Real(name, part)), name);
            foreach (string path in paths)
            {
                JsonNode answer = JsonNode.Parse(K2P4Real(name, part))!, at = answer; string[] steps = path.Split('.');
                foreach (string step in steps[..^1]) at = at[step]!;
                Check(at.AsObject().Remove(steps[^1]), "the host writes no " + path); Check(!reads(answer.ToJsonString()), "the window reads an answer without " + path);
            }
        }
        Needs(a => HostPreview.Read(a) != null, "at work", "state", "preview", "presented", "remaining_ms", "end", "computing", "computing.preview", "computing.letters");
        Needs(a => HostPreview.Read(a) != null, "committed", "state", "end.preview", "end.state");
        Equal((HostPreview.Read(K2P4Real("program, older text", "state"))!.Older, HostPreview.Read(K2P4Real("program", "state"))!.Older), (true, false), "a script with another text");
        ulong program = K2P4Number("program");
        Needs(a => HostWord.Read(a, program) != null, "program", "result", "stale", "value", "value.id", "value.primitive_count", "value.end", "effect", "effect.preview", "effect.moved", "effect.moved.pieces",
            "effect.moved.orbits", "effect.protected", "effect.conflicts", "effect.origin", "effect.origin.kind", "effect.source");
        // Every name that the window asks an answer for is one that the host wrote: also where it could do without.
        var written = new HashSet<string>();
        void Names(JsonNode? node)
        {
            if (node is JsonObject fields) foreach (var (key, value) in fields) { written.Add(key); Names(value); }
            if (node is JsonArray items) foreach (JsonNode? item in items) Names(item);
        }
        foreach (var (_, kept) in cases) Names(kept);
        string model = Read("app/Chrome/Model/HostPreview.cs");
        string[] asked = Regex.Matches(model, @"(?:GetProperty|Either|Named)\(""(\w+)""(?:, ""(\w+)"")?").SelectMany(m => new[] { m.Groups[1].Value, m.Groups[2].Value }).Where(name => name.Length > 0).Distinct().ToArray();
        Check(asked.Length >= 20, "the test does not see what the window reads: " + string.Join(" ", asked)); Sequence(asked.Where(name => !written.Contains(name)), Array.Empty<string>(), "the window reads what the host does not write");
        // The host's names for where a word came from. A workspace step previews nothing, so the window does not know it.
        foreach (JsonNode? origin in cases["origins"]!.AsArray())
        {
            string? kind = origin!["kind"]!.GetValue<string>(), from = origin["from"]?["kind"]!.GetValue<string>();
            Equal(HostWord.Read(K2P4Real("program", "result", ("effect.origin", origin)), program)!.Refusal, (from ?? kind) == "workspace" ? HostWord.UnknownSource : null, origin.ToJsonString());
        }
    }

    // Finding 1: the preview of a word that the solver's program returned is made in the command of the run and has no receipt.
    private static void K2P4AProgramsWordIsShown()
    {
        ulong id = K2P4Number("program"); var run = new K2P4Preview(70);
        Check(run.Follow(K2P4Real("program", "state")), "the window is not told of the program's word");
        HostWord word = HostWord.Read(K2P4Real("program", "result"), id)!; run.Preview.Take(word);
        Equal((word.Source, word.Steps, word.Facts.Moved, word.Row, word.Args), ("Program", 3, 4371, "operation.execute", "{\"preview\":" + id + "}"));
        Equal(run.Refusal, HostPreview.NotShown, "a commit of a word that no frame showed"); Check(!run.Follow(K2P4Real("program, shown", "state")), "it is taken again");
        Equal(run.Refusal, null, "the solver cannot commit the word of the program"); Equal(run.Model.Done, false, "a program's word commits by itself");
        run.Follow(K2P4Real("program, committed", "state")); Check(run.Model.Done, "the commit");
        // One way for every preview: by the number that the host's state gives, and by no receipt.
        string source = Repo(K2P4PreviewSource), take = K2P4Method("private void Take(HostPreview now)");
        Check(take.Contains("library.PreviewResult(host, id) == HostLibrary.Ok ? HostWord.Read(library.Answer(host), id) : null;", StringComparison.Ordinal), "the window waits for a receipt that a program's word does not have");
        foreach (string way in new[] { @"\.JobResult\(", @"\.Received\b", @"\bCommandReceipt\b" }) Check(!Regex.IsMatch(source, way), "a second way to a preview's result: " + way);
        // One that cannot be read all the same is said, looks like one and is dropped by Esc.
        Check(source.Contains("internal bool Holds => Pending || Model.Working != null || unread != 0;", StringComparison.Ordinal), "Esc does not reach a preview that the window cannot show");
        K2P4InOrder(source, "the cancel row", "case CancelRow when Model.Working is { } word:", "case CancelRow when Unshown: DropUnread(asked); break;", "case CancelRow: if (preview.Cancel() is");
        K2P4InOrder(K2P4Method("private void DropUnread(UserEvent? asked)"), "the end of a preview that is not shown", "if (asked == null)", "return;", "if (!Clear())", "Refuse(CancelRow,", "unread = 0;", "frame.Say(");
        Check(K2P4Method("private void Dress()").Contains("Unshown ? NotReadMark : PreviewWords.Of(Model)", StringComparison.Ordinal), "the views say that there is no preview"); K2P4InOrder(take, "the next preview", "if (unread != 0 && now.Id != unread)", "unread = 0;", "id == unread");
    }

    // A repair's preview is read from the answer of the host's build (ShellPreview.Build), so each field that the window names there
    // is one that the host writes, of the kind that it is read as. One that is only tried may not be missing either: the window
    // would go on without the letters, the locked orbits or the revision, and say nothing.
    private static void K2P4TheWindowReadsWhatTheHostBuilt()
    {
        string window = Repo("renderer/shell/project/D02/ShellPreview.cs"), from = "private RepairPreviewFacts Build(", to = "private HostPreview? HostNow()";
        window = window[window.IndexOf(from, StringComparison.Ordinal)..]; window = window[..window.IndexOf(to, StringComparison.Ordinal)];
        using JsonDocument built = JsonDocument.Parse(K2P4Real("repair", "built"));
        JsonElement root = built.RootElement;
        MatchCollection reads = Regex.Matches(window, @"(\w+)\.(?:Try)?GetProperty\(""(\w+)""");
        Equal(reads.Count, Regex.Matches(window, "GetProperty").Count, "a field is read in a form that this test does not know");
        var wanted = new Dictionary<string, JsonValueKind>
        {
            ["root.before"] = JsonValueKind.String, ["root.after"] = JsonValueKind.String, ["root.protection"] = JsonValueKind.String, ["root.id"] = JsonValueKind.Number,
            ["root.moved"] = JsonValueKind.Number, ["root.steps"] = JsonValueKind.Array, ["root.orbits"] = JsonValueKind.Array, ["root.protected_orbits"] = JsonValueKind.Array,
            ["root.layer_revision"] = JsonValueKind.Object, ["step.digest"] = JsonValueKind.String, ["step.moved"] = JsonValueKind.Number, ["step.sweep"] = JsonValueKind.True,
            ["step.letter"] = JsonValueKind.Object, ["orbit.orbit"] = JsonValueKind.Number, ["orbit.moved"] = JsonValueKind.Number, ["orbit.total"] = JsonValueKind.Number, ["orbit.net"] = JsonValueKind.Number,
        };
        Sequence(reads.Select(read => read.Groups[1].Value + "." + read.Groups[2].Value).Distinct().Order(StringComparer.Ordinal), wanted.Keys.Order(StringComparer.Ordinal));
        foreach (var (name, kind) in wanted)
        {
            string[] at = name.Split('.');
            JsonElement[] of = at[0] == "root" ? new[] { root } : root.GetProperty(at[0] + "s").EnumerateArray().ToArray();
            Check(of.Length > 0, "the host built nothing to read " + name + " of");
            foreach (JsonElement one in of)
            {
                Check(one.TryGetProperty(at[1], out JsonElement value), "the host writes no " + name);
                Equal(value.ValueKind == JsonValueKind.False ? JsonValueKind.True : value.ValueKind, kind, name);
            }
        }
        // What it says of the pending preview is what the session has.
        JsonElement[] steps = root.GetProperty("steps").EnumerateArray().ToArray();
        Equal(steps[^1].GetProperty("digest").GetString(), root.GetProperty("after").GetString(), "the end of the word");
        Equal(HostPreview.Read(K2P4Real("repair", "state"))!.Id, root.GetProperty("id").GetUInt64(), "the preview that is pending");
        Equal(steps.Length, HostWord.Read(K2P4Real("repair", "result"), root.GetProperty("id").GetUInt64())!.Steps, "its letters");
    }

    // Finding 2: a word is worked out while the older preview is scrubbed, covered or not drawn yet. The solver saw the work.
    private static void K2P4EscEndsAWorkBesideAnUnseenPreview()
    {
        const string cancel = "operation.preview.cancel";
        var host = new K2P4Host(); Presses presses = host.Presses;
        host.Screen = new Sight(10, 20, 0) { Working = 9 }; host.Session = new Sight(10, 20, 7) { Working = 9 };
        Equal(presses.Refusal(presses.Take(cancel, null)), null, "Esc and Stop do not end the work that the solver saw");
        host.Session = new Sight(10, 20, 7); Equal(presses.Refusal(presses.Take(cancel, null)), HostPreview.WorkEnded, "an Esc for a work that is over drops the older preview");
        host.Session = new Sight(10, 20, 7) { Working = 11 }; Equal(presses.Refusal(presses.Take(cancel, null)), HostPreview.WorkEnded, "an Esc for a work that is over ends the next one");
        host.Session = new Sight(10, 20, 8) { Working = 9 }; Equal(presses.Refusal(presses.Take(cancel, null)), null, "the older preview has nothing to do with it");
        // With no preview and no work on the screen at the press, an Esc is for whatever is pending: a preview that no frame showed yet
        // has no other way out, and dropping one changes nothing of the puzzle. Whether there is one is the row's own reason.
        host.Screen = new Sight(10, 20, 0);
        foreach (Sight held in new[] { new Sight(10, 20, 7), new Sight(10, 20, 0) { Working = 9 }, new Sight(10, 20, 7) { Working = 9 }, new Sight(10, 20, 0) })
        {
            host.Session = held; host.Reason = null; Equal(presses.Refusal(presses.Take(cancel, null)), null, "an Esc does not reach a preview that no frame showed: " + held);
            host.Reason = "No preview is staged."; Equal(presses.Refusal(presses.Take(cancel, null)), "No preview is staged.", "an Esc for nothing says so: " + held);
            host.Session = held with { Opening = 11 }; Equal(presses.Refusal(presses.Take(cancel, null)), SessionRows.OtherSession, "an Esc reaches another solve: " + held);
        }
        host.Reason = null;
        // A commit in that time says that the word is worked out, and never commits what came of it.
        host.Session = new Sight(10, 20, 7) { Working = 9 }; host.Reason = HostPreview.AtWork(500);
        foreach (string row in new[] { "operation.execute", "operation.preview.commit", WordCommit.Row })
        {
            host.Screen = new Sight(10, 20, 0) { Working = 9 }; host.Session = new Sight(10, 20, 7) { Working = 9 }; host.Reason = HostPreview.AtWork(500); Equal(presses.Refusal(presses.Take(row, null)), HostPreview.AtWork(500), row);
            host.Session = new Sight(10, 20, 9); host.Reason = null; Equal(presses.Refusal(presses.Take(row, null)), Presses.Replaced, row + " commits the word that was still worked out at the press");
            host.Screen = new Sight(10, 20, 7) { Working = 9 }; host.Session = new Sight(10, 20, 7); Equal(presses.Refusal(presses.Take(row, null)), Presses.Replaced, row + " commits the older preview once the work has ended");
        }
    }

    // Finding 3: the host says only that no frame showed the preview. Where that does not pass by itself the window says why.
    private static void K2P4TheRealReasonIsSaid()
    {
        var whole = new PreviewPlace(true, true, PreviewSide.After, false, 4, 4); HostPreview unseen = HostPreview.Read(K2P4Real("scrubbed", "state"))!; ulong id = K2P4Number("scrubbed");
        string? Said(PreviewPlace place) => HostPreview.Refusal(unseen, id, place.Away);
        foreach (PreviewPlace place in new[] { whole, whole with { Shown = PreviewSide.Both }, whole with { Flipped = true } }) { Equal(Said(place), HostPreview.NotShown, "the next frame shows it"); Check(PreviewWords.Settles(Said(place)), "it settles"); }
        var reasons = new[]
        {
            (whole with { At = 2 }, "turn 2 of 4", "slider to the end"), (whole with { At = 0 }, "turn 0 of 4", "slider to the end"), (whole with { Shown = PreviewSide.Before }, "before the word", "switch it to After"),
            (whole with { Shown = PreviewSide.Before, Flipped = true }, "flip is held", "let go"), (whole with { Visible = false }, "not on the screen", "open the preview view"), (whole with { Fits = false }, "does not fit", "make room"),
        };
        foreach (var (place, why, back) in reasons)
        {
            string said = Said(place)!; Check(said.Contains(why, StringComparison.Ordinal) && said.Contains(back, StringComparison.Ordinal), $"{place}: {said}"); Equal(RowWords.Plain(said), said, "the window's words");
            Check(!PreviewWords.Settles(said), "the bar says settling where nothing settles: " + said);
        }
        Equal(reasons.Select(r => Said(r.Item1)).Distinct().Count(), reasons.Length, "one reason for two causes");
        // The first thing to do comes first: a pane that is not there has no slider.
        Equal(Said(whole with { Visible = false, At = 2, Fits = false }), Said(whole with { Visible = false })); Equal(Said(whole with { Fits = false, At = 2 }), Said(whole with { Fits = false }));
        // Every other refusal is the host's as it was, and what a frame showed is not refused for its place.
        Equal(HostPreview.Refusal(HostPreview.Read(K2P4Real("typed", "state")), K2P4Number("typed"), "away"), null); Equal(HostPreview.Refusal(HostPreview.Read(K2P4Real("stale", "state")), K2P4Number("stale"), "away"), HostPreview.OutOfDate);
        Equal((PreviewWords.Settles(PreviewModel.JustChanged), PreviewWords.Settles(null), PreviewWords.Settles(HostPreview.OutOfDate)), (true, false, false));
        string source = Repo(K2P4PreviewSource), panels = Read("app/Chrome/Ui/SessionPanels.cs"), settle = panels.Split("public void FollowSettle()")[1].Split("\n    }\n")[0];
        Check(source.Contains("HostPreview.Refusal(HostNow(), preview.Facts?.Id ?? 0, Away());", StringComparison.Ordinal), "the shell does not say where the preview stands");
        K2P4InOrder(K2P4Method("private string? Away()"), "where the preview stands", "order.Result", "panel.IsVisibleInTree()", "panel.Fits", "comparison", "Model.Flipped", "Model.Scrub", ".Away");
        K2P4InOrder(settle, "the bar", "if (refusal == HostPreview.KeysFirst && shownSettling != null) return;", "bool settling = PreviewWords.Settles(refusal);", "if (shownSettling == settling && shownWhy == refusal) return;", "chip.TooltipText = settling ?");
        Check(!K2P4Method("internal IEnumerable<PaneSpec> Openings(int mainPanes)").Contains("IsEmpty", StringComparison.Ordinal), "a pane that is too small to draw says nothing");
    }

    // From the list of the read: the button is on, and its tooltip begins "Commit is off".
    private static void K2P4TheCommitButtonSaysWhatItDoes()
    {
        Equal(PreviewWords.CommitTip(null, "word", "Ctrl+Enter"), "Commit whole word (Ctrl+Enter)"); Equal(PreviewWords.CommitTip(HostPreview.KeysFirst, "word", "Ctrl+Enter"), "Commit whole word (Ctrl+Enter)", "the button is on and says that it is off");
        Equal(PreviewWords.CommitTip(HostPreview.OutOfDate, "word", "Ctrl+Enter"), "Commit is off: " + HostPreview.OutOfDate);
        string settle = Read("app/Chrome/Ui/SessionPanels.cs").Split("public void FollowSettle()")[1].Split("\n    }\n")[0];
        K2P4InOrder(settle, "the button", "Commit.Disabled = refusal != null && refusal != HostPreview.KeysFirst;", "Commit.TooltipText = PreviewWords.CommitTip(refusal,"); Check(!settle.Contains("Commit is off", StringComparison.Ordinal), "the button's words are made in two places");
    }

    // From the list of the read: a program's word took the place of the staged letters' preview, and was dropped.
    private static void K2P4TheStagedLettersComeBack()
    {
        K2P4Preview Behind() { var one = new K2P4Preview(70); one.Follow(K2P4Real("program", "state")); one.Preview.Take(HostWord.Read(K2P4Real("program", "result"), K2P4Number("program"))!); return one; }
        var run = Behind(); int letters = run.Stage.Word.Letters.Count; Check(letters > 0 && run.Preview.Foreign != null, "the staged letters behind another word"); run.Preview.Cancel();
        Equal((run.Preview.Foreign, run.Preview.Facts?.Id, run.Model.Pending?.Source, run.Stage.Word.Letters.Count), ((HostWord?)null, (ulong?)70, RepairPreview.Repairs, letters), "the staged letters have no preview");
        Equal(run.Model.Done, false, "a preview that comes back is committed"); run.Preview.Cancel(); Equal((run.Model.Pending, run.Stage.Word.Letters.Count), ((Preview?)null, 0), "the next Esc drops them");
        // The same where the session dropped it by a key of its own.
        run = Behind(); run.Follow(K2P4Real("dropped", "state", ("end.preview", K2P4Number("program")))); Equal((run.Preview.Foreign, run.Preview.Facts?.Id), ((HostWord?)null, (ulong?)70), "the session's own drop");
        // After its commit too, where the host checks them at the new state (K2WaitingStagedLettersOutliveAnotherWordsCommit). A pane that the solver closes closes.
        run = Behind(); run.Preview.Leave(); Equal((run.Model.Pending, run.Stage.Word.Letters.Count, run.Preview.Foreign), ((Preview?)null, 0, (HostWord?)null), "a closed pane");
        // Without staged letters there is nothing to come back.
        run = Behind(); run.Stage.Word.Clear(); run.Preview.Cancel(); Equal((run.Model.Pending, run.Preview.Facts), ((Preview?)null, (RepairPreviewFacts?)null));
        string source = Repo(K2P4PreviewSource); Check(source.Contains("if (Pending && !frame.Model.IsOpen(Pane)) preview.Leave();", StringComparison.Ordinal), "a pane that the solver closes opens again by itself");
    }
}
