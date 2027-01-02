using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The round of the ADR changes, P3 (ADR-D01.15, .16 and .72, revision 7): what the solver can do with what they chose in the tree of the solve, the
// same in the time line and in the full list. SolveTree has the rules and sends; here stand the words, the keys, what is opened, and what is read
// beside it for the chosen step. Nothing is offered as better, and nothing goes without a press.

// One thing that can be done with the chosen row. Why: why not now, or null. Main: what Enter does.
public sealed record TreeDeed(string Id, string Word, string Tip, string? Key = null, string? Why = null, bool Main = false);

// What one step of the record moved (history.moved, H/readings/moved.rs). Stands: by place, whether one of these pieces is there now; null with Jumble on.
public sealed record TreeMoved(long Entry, bool Pending, long Count, IReadOnlyList<(int Orbit, long Pieces)> Orbits, bool[]? Stands)
{
    public const int Pieces = 177_120;

    public static SolveRequest<TreeMoved> Request(long entry) => new($"{{\"read\":\"history.moved\",\"entry\":{TreeWords.Number(entry)}}}", root =>
    {
        JsonElement value = root.GetProperty("value");
        if (value.GetProperty("entry").GetInt64() != entry) throw J.Error("entry", "the answer is of another step");
        if (value.TryGetProperty("pending", out JsonElement pending) && pending.ValueKind == JsonValueKind.True) return new TreeMoved(entry, true, 0, [], null);
        bool[]? stands = null;
        if (value.GetProperty("stands") is { ValueKind: JsonValueKind.String } mask)
        {
            byte[] bytes = mask.GetBytesFromBase64(); if (bytes.Length != Pieces / 8) throw J.Error("stands", "the mask has another length");
            stands = new bool[Pieces]; for (int i = 0; i < Pieces; i++) stands[i] = (bytes[i >> 3] >> (i & 7) & 1) != 0;
        }
        return new TreeMoved(entry, false, value.GetProperty("count").GetInt64(), value.GetProperty("orbits").EnumerateArray().Select(one => (one[0].GetInt32(), one[1].GetInt64())).ToArray(), stands);
    });

    public string Words => Count == 0 ? "moved nothing" : "moved " + SolveHistory.Counted(Count, "piece") + (Orbits.Count == 0 ? "" : ": " + string.Join(", ", Orbits.Select(one => $"{(one.Orbit < 0 ? "centres" : OrbitAtlas.Name(one.Orbit))} {TreeWords.Number(one.Pieces)}")));
}

// A row that the list shows while the solver looks for a text.
public sealed record TreeHitRow(string Key, string Words, string Detail);

public sealed class TreeHand
{
    public const string Go = "go", Branch = "branch", Copy = "copy", Save = "save", Refer = "refer", Play = "play", Compare = "compare", Words = "words", Mark = "mark", Undo = "undo", Start = "start", End = "end", Rename = "rename",
        Look = "look", TakeOver = "take", Hide = "hide", Prepare = "prepare", Remove = "remove", Return = "return";
    public const string RecordStart = RecordingCall.Start, RecordStop = RecordingCall.Stop;
    // How long a text of a step is shown at most in its details. The copy has all of it.
    public const int TextShown = 240;

    private readonly IRailHost host;
    private readonly Dictionary<long, SortedSet<int>> earned = new();
    private SolveMoment? present;
    private (SolveMoment At, long Step)? movedOf, textOf;
    private (long One, long Other)? range;
    private bool phasesDue = true, detailed;
    private string? recipeUntold;

    public TreeHand(SolveTree tree, IRailHost host) { (Tree, this.host) = (tree, host); tree.Changed += Follow; }

    public SolveTree Tree { get; }
    public event Action? Changed;
    // What the window does with an answer: a text to the clipboard, a word to the library's name field, the view of an earlier state, and the page
    // on which the words of a step are written.
    public Action<string>? Clip { get; set; }
    public Action<string, long>? Shelve { get; set; }
    // P6.24: the turns from one step to another become the reference word of the macros. Why not, or null; the desk of macros says it too.
    public Func<long, long, string?>? Refers { get; set; }
    public Action<long?>? Compares { get; set; }
    public Action<long>? Writes { get; set; }
    // A row of the older history that the window runs: a return to a marked place. And these places, the newest first.
    public Action<string, string?>? Runs { get; set; }
    public Func<IReadOnlyList<SolveMark>>? Places { get; set; }
    public const string PlacePrefix = "mark/", RecordingPrefix = "rec/";
    public static string KeyOf(SolveMark mark) => PlacePrefix + TreeWords.Number(mark.Saved);
    public static string KeyOf(SolveRecording one) => RecordingPrefix + one.Name;
    public SolveMark? PlaceFor(string? key) => key?.StartsWith(PlacePrefix, StringComparison.Ordinal) == true ? Places?.Invoke().FirstOrDefault(one => KeyOf(one) == key) : null;
    public SolveRecording? RecordingFor(string? key) => key?.StartsWith(RecordingPrefix, StringComparison.Ordinal) == true ? Older.FirstOrDefault(one => KeyOf(one) == key) : null;
    // The row of anything that is listed beside the steps or was found.
    public TreeRow? RowFor(string key) => PlaceFor(key) is { } mark ? new(TreeRowKind.Place, key, 0, mark.Name, mark.Why == null ? SolveHistory.Counted(mark.Turns, "turn") + " away" : "", mark.Newest ? [] : ["older"], false, !mark.Newest, key == Tree.Chosen, false, false)
        : RecordingFor(key) is { } one ? new(TreeRowKind.Recording, key, 0, one.Name, one.Steps is { } steps ? SolveHistory.Counted(steps, "step") : "", ["recording"], false, false, key == Tree.Chosen, false, false) : Tree.Brief(key);
    // Which step stands beside the present state now, if one does.
    public Func<long?>? Compared { get; set; }
    // The part in which the solver acted last: there the question and the field stand.
    public string At { get; private set; } = Parts.Timeline;
    public void Comes(string part) { if (At == part) return; At = part; Safe.Raise(Changed); }

    // ----- the solve -----

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present; present = receipt.Moment;
        if (present?.Opening != was?.Opening) Forget();
        phasesDue = true; if (present != was) { Opened = null; turns = null; }
    }

    public void Close() { present = null; Forget(); Safe.Raise(Changed); }
    private void Forget() { (range, Moved, movedOf, textOf, Recipe, turns, Opened, Filter, found, Recordings, recipeUntold) = (null, null, null, null, null, null, null, null, null, null, null); earned.Clear(); }

    private void Follow()
    {
        if (Filter != null) found = null;
        if (range != null && StepOf(Tree.Chosen) == null) range = null;
        if (movedOf is { } of && (of.Step != StepOf(Tree.Chosen) || of.At != present)) (Moved, movedOf) = (null, null);
        if (textOf is { } text && text.Step != StepOf(Tree.Chosen)) (Recipe, textOf, recipeUntold) = (null, null, null);
        Safe.Raise(Changed);
    }

    public static long? StepOf(string? key) => SolveTree.StepOf(key);

    // At most one reading, after a frame was drawn and where the tree itself reads nothing. details: the full list is in sight, which says more of the
    // chosen step. recorder: the part with the recorder is in sight.
    public void Step(bool seen, bool waits, bool details, bool recorder)
    {
        detailed = details;
        if (!seen || waits || present is not { } at || Tree.Reading) return;
        if (recorder && phasesDue)
        {
            phasesDue = false; SolveAnswer<SolvePhases> told = host.Read(SolveRequests.Phases, at);
            if (present != at) return;
            if (told is SolveTold<SolvePhases> { Value.Recordings: { } now } && !Same(now, Recordings)) { Recordings = now; Safe.Raise(Changed); }
            return;
        }
        if (StepOf(Tree.Chosen) is > 0 and var step && Tree.EntryOf(step) != null)
        {
            if (movedOf != (at, step) || Moved is { Pending: true })
            {
                SolveAnswer<TreeMoved> told = host.Read(TreeMoved.Request(step), at); if (present != at) return;
                TreeMoved? now = (told as SolveTold<TreeMoved>)?.Value; bool other = movedOf != (at, step) || now?.Pending != Moved?.Pending;
                (Moved, movedOf) = (now, (at, step)); if (other) Safe.Raise(Changed);
                return;
            }
            if (details && textOf?.Step != step) { ReadText(step, at); return; }
        }
        if (Opened is { } open && turns == null && Tree.EntryOf(open) != null)
        {
            (string? recipe, string? why) = Text(open, at); if (present != at) return;
            (turns, TurnsUntold) = (recipe == null ? [] : Letters(recipe), why); Safe.Raise(Changed);
        }
    }

    private static bool Same(SolveRecordingState one, SolveRecordingState? other) => other != null && (one.Capturing, one.CapturedSteps) == (other.Capturing, other.CapturedSteps) && one.Items.SequenceEqual(other.Items);

    private void ReadText(long step, SolveMoment at)
    {
        (string? recipe, string? why) = Text(step, at); if (present != at) return;
        (Recipe, recipeUntold, textOf) = (recipe == null ? null : SolveHistory.Text(recipe), why, (at, step)); Safe.Raise(Changed);
    }

    private (string? Recipe, string? Why) Text(long step, SolveMoment at) => Tree.ReadingOf is not { } reading ? (null, SolveRail.NotRead) : host.Read(SolveRequests.Action(SolveTree.PageAt(reading), step, "copy"), at) switch
    {
        SolveTold<SolveAction> { Value: { Refusal: null, Recipe: { } recipe } } => (recipe, null),
        SolveTold<SolveAction> { Value.Refusal: { } refusal } => (null, refusal.Why), SolveUntold<SolveAction> untold => (null, untold.Reason.Why), _ => (null, SolveHistory.NoText),
    };

    private static int[] Letters(string recipe)
    {
        using JsonDocument document = J.Parse(recipe);
        return document.RootElement.EnumerateArray().Where(step => step.GetProperty("kind").GetString() == "word").SelectMany(step => step.GetProperty("moves").EnumerateArray()).Select(turn => turn.GetInt32()).ToArray();
    }

    // ----- what is known of the chosen step -----

    // The pieces that it moved, for the outline in both views, or null while there is none.
    public TreeMoved? Moved { get; private set; }
    // Its turns as text.
    public string? Recipe { get; private set; }

    // An orbit that the host found whole after a step, by the exact check of every label. Only its solve's receipts and facts say so.
    public void Finish(long entry, int orbit) { if (!earned.TryGetValue(entry, out var set)) earned[entry] = set = new(); if (set.Add(orbit)) { shownFinished = null; Safe.Raise(Changed); } }
    // The orbits finished on the way that the solver went. Those of a step that is undone are not there.
    public IReadOnlyDictionary<long, int[]> Finished
    {
        get
        {
            if (shownFinished is { } known && shownAt == (Tree.Here, Tree.ShownLine, Tree.Total)) return known;
            shownAt = (Tree.Here, Tree.ShownLine, Tree.Total);
            return shownFinished = earned.Where(one => Tree.PlaceOf(one.Key) is { } place && place <= Tree.Meets).ToDictionary(one => one.Key, one => one.Value.ToArray());
        }
    }
    private IReadOnlyDictionary<long, int[]>? shownFinished;
    private (long?, long?, long) shownAt;

    // What the lower half of the list says of the chosen row, one line each.
    public IReadOnlyList<PartCell> Details()
    {
        var says = new List<PartCell>();
        void Add(string? words, string ink = PartCell.Dim, TextRole type = TextRole.Hint) { if (!string.IsNullOrEmpty(words)) says.Add(new(words, ink, type)); }
        if (range is var (one, other)) Add(RangeWords(one, other), PartCell.Plain);
        if (Tree.Goals.FirstOrDefault(goal => goal.Key == Tree.Chosen) is { } goal_)
        {
            Add(Tree.CountsOf(goal_)); Add(goal_.Done is { } done ? "done when " + done : null); Add(SolveTree.WhyNoUndo(goal_));
        }
        else if (Tree.LineFor(Tree.Chosen) is { } line)
        {
            Add(TreeWords.Counted(line.Steps, line.Turns) + (line.Leaves is { } left ? left.Step == 0 ? ", from the start" : $", from step {TreeWords.Number(left.Step)}" : ""));
            Add(Tree.WhyKept(line.Line) is { } kept ? kept + " It cannot be hidden." : null);
        }
        else if (StepOf(Tree.Chosen) is { } step && Tree.EntryOf(step) is { } entry)
        {
            Add(SolveHistoryWords.Detail(entry, TimeZoneInfo.Local));
            if (step != Tree.Here && Tree.Far(step) is { } way) Add(way.Words + way.Jumbles);
            if (Finished.TryGetValue(step, out int[]? orbits)) Add((orbits.Length == 1 ? "finished " : "finished orbits ") + string.Join(", ", orbits.Select(orbit => OrbitAtlas.Name(orbit))), "severity.ok");
            if (Moved is { } moved) Add(moved.Pending ? "what it moved is being worked out" : moved.Words);
            Add(entry.Notice);
            Add(Tree.NoteOf(step) is { } words ? "\u201c" + words + "\u201d" : null, PartCell.Plain);
            if (textOf?.Step == step) Add(Recipe is { } text ? text.Length <= TextShown ? text : text[..TextShown] + "\u2026" : recipeUntold, PartCell.Dim, Recipe == null ? TextRole.Hint : TextRole.Code);
        }
        else if (PlaceFor(Tree.Chosen) is { } mark) { Add(SolveHistoryWords.Detail(mark, TimeZoneInfo.Local)); Add(mark.Why); }
        foreach (LockTouch touch in Tree.Held) Add(touch.Words, "state.invalid");
        return says;
    }

    // ----- the turns of a step -----

    public long? Opened { get; private set; }
    public string? TurnsUntold { get; private set; }
    private int[]? turns;
    public IReadOnlyList<int>? OpenTurns => turns;
    public void Open(long step, bool open = true) { if ((Opened == step) == open) return; (Opened, turns, TurnsUntold) = (open ? step : null, null, null); Safe.Raise(Changed); }
    // Enter on a turn: to the place after it, inside that step.
    public void Inside(long step, int turn) { if (Opened == step && turns is { } all && turn >= 1 && turn <= all.Length) Tree.Inside(step, turn, all.Length); }

    // ----- the recorder -----

    public SolveRecordingState? Recordings { get; private set; }
    public string? Capturing => Recordings?.Capturing;
    public string? WhyNoRecord => present == null ? SessionRows.NoSession : present.Mode != "jumble_off" ? SolveRecordings.JumbleOn : null;
    public void Record()
    {
        string row = Capturing == null ? RecordStart : RecordStop;
        if (WhyNoRecord is { } why) { host.Say(row, why); return; }
        Tree.Run(row, Capturing is { } name ? $"{{\"recording\":{JsonSerializer.Serialize(name)}}}" : $"{{\"name\":{JsonSerializer.Serialize(NextName())}}}");
        phasesDue = true;
    }
    private string NextName()
    {
        var used = (Recordings?.Items.Select(one => one.Name) ?? []).Concat(Tree.Stretches.Select(one => one.Name ?? "")).ToHashSet();
        for (int n = 1; ; n++) if (!used.Contains("r" + TreeWords.Number(n))) return "r" + TreeWords.Number(n);
    }
    // The recordings of the older form, which are no stretch of a line. They can be played and copied.
    public IReadOnlyList<SolveRecording> Older => Recordings?.Items.Where(one => Tree.Stretches.All(stretch => stretch.Name != one.Name)).ToArray() ?? [];
    public void Send(string row, string name) => Tree.Run(row, row == RecordingCall.Convert ? $"{{\"recording\":{JsonSerializer.Serialize(name)},\"target\":\"source\"}}" : $"{{\"recording\":{JsonSerializer.Serialize(name)}}}");

    // ----- a stretch that the solver is marking -----

    public (long First, long Last)? Range => range is var (one, other) ? (Math.Min(one, other), Math.Max(one, other)) : null;
    // Shift and an arrow, or a drag over the steps: from the step at which it began to this one.
    public void Extend(int by) { long? from = range?.One ?? StepOf(Tree.Chosen) ?? Tree.Here; Tree.Walk(by); if (from is { } one && StepOf(Tree.Chosen) is { } to) Between(one, to); }
    public void Between(long one, long other) { if (Tree.PlaceOf(one) is 0) one = Tree.StepAt(1) ?? one; if (Tree.PlaceOf(other) is 0) other = Tree.StepAt(1) ?? other; range = (one, other); Tree.Choose(other); Safe.Raise(Changed); }
    public bool LeaveRange() { if (range == null) return false; range = null; Safe.Raise(Changed); return true; }
    public void MarkRange() { if (Range is not var (first, last)) return; range = null; Tree.Mark(first, last); Safe.Raise(Changed); }
    private string RangeWords(long one, long other) => Tree.PlaceOf(one) is { } a && Tree.PlaceOf(other) is { } b ? SolveHistory.Counted(Math.Abs(a - b) + 1, "step") + $" chosen, {TreeWords.Number(Math.Min(one, other))} to {TreeWords.Number(Math.Max(one, other))}. Enter marks them." : "";

    // ----- looking for a text -----

    public string? Filter { get; private set; }
    private TreeFound? found;
    public TreeFound? Found => Filter?.Trim() is not { Length: > 0 } text ? null : found ??= Tree.Find(text) is var told ? told with { Keys = (Places?.Invoke() ?? []).Where(one => one.Name.Contains(text, StringComparison.OrdinalIgnoreCase)).Select(KeyOf).Concat(told.Keys).ToArray() } : null;
    public void Seek(string? text) { if (Filter == text) return; (Filter, found) = (text, null); Safe.Raise(Changed); }

    // ----- the deeds -----

    internal TreeStretch? StretchOf(string? key) => key == null ? null : Tree.Stretches.FirstOrDefault(one => one.Key == key);
    private TreeGoal? GoalOf(string? key) => key == null ? null : Tree.Goals.FirstOrDefault(one => one.Key == key);

    // What can be done with the chosen row, in a fixed order.
    public IReadOnlyList<TreeDeed> Deeds()
    {
        string? key = Tree.Chosen;
        if (range != null) return [new(Mark, "Mark stretch", "Marks the chosen steps as a stretch of the line", "Enter", Main: true)];
        if (GoalOf(key) is { } goal)
        {
            var deeds = new List<TreeDeed>();
            GoalOffer offer = Tree.Offers(goal);
            deeds.Add(new(Undo, "Undo goal", "Undoes every step of this goal as one act. Asks first", "Delete", goal.Undo == null ? SolveTree.WhyNoUndo(goal) : null, goal.Undo != null));
            if (offer == GoalOffer.Start) deeds.Add(new(Start, "Go to its start", "Goes back to before its first step, over what follows it too. Asks first", "Enter", Main: true));
            deeds.Add(new(Rename, "Name", "Another name for this goal", "F2"));
            if (goal.Open) deeds.Add(new(End, "End goal", "Ends this goal at the step where you are", "Shift+G"));
            return deeds;
        }
        if (Tree.LineFor(key) is { } line)
        {
            bool shown = Tree.ShownLine == line.Line;
            return [new(Go, "Go here", "Goes to the last step of this line. Asks first", "Enter", line.Head == Tree.Here ? TreeWords.There : null, true),
                new(Look, shown && line.Line != Tree.HereLine ? "Show my line" : "Show this line", "Shows its steps as the time line. It goes nowhere", null, shown && line.Line == Tree.HereLine ? "it is shown" : null),
                new(Rename, "Name", "A name for this line", "F2"),
                new(TakeOver, "Take over", "This line counts from now on", "T", line.Line == Tree.CountsLine ? TreeWords.CountsAlready : line.Dropped ? TreeWords.ShowFirst : null),
                new(Hide, line.Dropped ? "Show" : "Hide", line.Dropped ? "Shows this line again" : "Hides this line. Nothing of it is lost", "H", line.Dropped ? null : Tree.WhyKept(line.Line)),
                new(Prepare, "Play its steps", "Prepares the steps of this line as a preview that you commit", "P", line.Steps == 0 ? TreeWords.NoOwnStep : null)];
        }
        if (StretchOf(key) is { } stretch)
        {
            bool alone = stretch.Name != null && Tree.Stretches.Count(one => one.Name == stretch.Name) == 1; string? named = alone ? null : stretch.Name == null ? TreeWords.StretchNeedsName : TreeWords.TwoOfTheName;
            return [new(Rename, "Name", "A name for this stretch", "F2"), new(Copy, "Copy", "Copies its turns as script text", "Ctrl+C", named), new(Save, "Save as macro", "Puts its turns on the shelf under a name that you give", "M"),
                new(Refer, "Use as reference", "Keeps its turns as the reference word of the macros. No macro changes"), new(Play, "Play", "Prepares its turns as a preview that you commit", "P", named), new(Remove, "Remove mark", "Takes the mark away. Its steps stay", "Delete")];
        }
        if (PlaceFor(key) is { } mark) return [new(Return, "Return", "Goes back to this place as one act. Asks first", "Enter", mark.Why, true), new(Compare, Compared?.Invoke() == mark.Entry ? "Close the view" : "Compare", "Shows the puzzle at this place beside the present one")];
        if (RecordingFor(key) != null) return [new(Copy, "Copy", "Copies its turns as script text", "Ctrl+C"), new(Play, "Play", "Prepares its turns as a preview that you commit", "P")];
        if (StepOf(key) is { } step)
        {
            SolveEntry? entry = Tree.EntryOf(step); string? none = step == Tree.Start || entry == null ? "this is where the solve begins" : null;
            var deeds = new List<TreeDeed> { new(Go, "Go here", "Goes to the place after this step. Asks first", "Enter", step == Tree.Here ? TreeWords.There : null, true),
                new(Branch, "Branch", "Opens a line after this step. The line that counts still counts", "B"),
                new(Compare, Compared?.Invoke() == step ? "Close the view" : "Compare", "Shows the puzzle after this step beside the present one"),
                new(Copy, "Copy", "Copies its turns as script text", "Ctrl+C", none), new(Save, "Save as macro", "Puts its turns on the shelf under a name that you give", "M", none), new(Play, "Play", "Prepares its turns as a preview that you commit", "P", none) };
            if (Finished.ContainsKey(step)) deeds.Add(new(Words, "Words", "Write words to this step, in the record of the solve"));
            return deeds;
        }
        return [];
    }

    // Carries one out, or says why it cannot.
    public void Do(string id)
    {
        if (Deeds().FirstOrDefault(one => one.Id == id) is not { } deed) return;
        string? key = Tree.Chosen; long? step = StepOf(key); TreeLine? line = Tree.LineFor(key); TreeStretch? stretch = StretchOf(key);
        // What the model refuses by itself it says by itself, also where the row was read before.
        switch (id)
        {
            case Mark: MarkRange(); break;
            case Undo: Tree.UndoGoal(key!); break;
            case Start: Tree.GoStart(key!); break;
            case End: Tree.End(key); break;
            case Rename: Tree.Rename(key); break;
            case Go: if (step is { } to) Tree.Go(to); else if (line != null) Tree.Go(line.Head); break;
            case Branch when step is { } at: Tree.OpenLine(at); break;
            case Look when line != null: if (deed.Why == null) Tree.Look(Tree.ShownLine == line.Line ? null : line.Line); break;
            case TakeOver when line != null: Tree.TakeLine(line.Line); break;
            case Hide when line != null: Tree.HideLine(line.Line, !line.Dropped); break;
            case Prepare when line != null: Tree.Prepare(line.Line); break;
            case Remove when stretch != null: Tree.RemoveStretch(stretch.Key); break;
            case Copy when stretch != null: Tree.CopyStretch(stretch.Key); break;
            case Play when stretch != null: Tree.PlayStretch(stretch.Key); break;
            case Save when stretch != null: if (Tree.Shelf(stretch.Key) is { Why: null, Args: { } word } press) Shelve?.Invoke(word, press.Letters ?? 0); break;
            case Refer when stretch != null: if (Refers?.Invoke(stretch.First, stretch.Last) == null) host.Tell(MacroChecks.KeepRow, $"The reference word is the turns of {stretch.Name ?? "this stretch"} now"); break;
            case Compare when step is { } beside: Compares?.Invoke(Compared?.Invoke() == beside ? null : beside); break;
            case Return when PlaceFor(key) is { } place: Runs?.Invoke(SolveHistory.ReturnRow, SolveHistory.Of(place.Saved)); break;
            case Compare when PlaceFor(key) is { } placed: Compares?.Invoke(Compared?.Invoke() == placed.Entry ? null : placed.Entry); break;
            case Copy when RecordingFor(key) is { } older: Send(RecordingCall.Convert, older.Name); break;
            case Play when RecordingFor(key) is { } older: Send(RecordingCall.Play, older.Name); break;
            case Words when step is { } of: Writes?.Invoke(of); break;
            case Copy when step is { } copied:
                if (deed.Why is { } none) { host.Say(HistoryWord.CopyRow, none); break; }
                if (Tree.Act(copied, "copy", HistoryWord.CopyRow) is { } told) { if (SolveHistory.Text(told.Recipe) is { } text) { Clip?.Invoke(text); host.Tell(HistoryWord.CopyRow, SolveHistoryWords.Copied(copied)); } else host.Say(HistoryWord.CopyRow, SolveHistory.NoText); }
                break;
            case Save when step is { } saved:
                if (deed.Why is { } nothing) { host.Say(LibraryModel.SaveRow, nothing); break; }
                if (Tree.Act(saved, "save", LibraryModel.SaveRow) is { Args: { } args } given) Shelve?.Invoke(args, given.Letters ?? 0);
                break;
            case Play when step is { } played: if (deed.Why is { } empty) host.Say(PreviewWords.BuildRow, empty); else Tree.Play(played); break;
        }
        Safe.Raise(Changed);
    }

    // The keys of both parts that are no move: the same ones in the line and in the list. They belong to the part only while it has the focus.
    public static readonly IReadOnlyList<string> Keys = Array.AsReadOnly(new[] { "Enter", "Kp Enter", "Delete", "G", "Shift+G", "B", "T", "H", "M", "P", "F2", "Ctrl+C", "Shift+Left", "Shift+Right", "Alt+Left", "Alt+Right", "Alt+Shift+Left", "Alt+Shift+Right" });

    // Whether it was one of these. A key that has nothing to act on says so in no words: nothing was chosen that it is for.
    public bool Key(string key)
    {
        if (!Keys.Contains(key)) return false;
        switch (key)
        {
            case "G": Tree.NewGoal(); break;
            case "Shift+G": Tree.End(); break;
            case "Shift+Left" or "Shift+Right": Extend(key == "Shift+Left" ? -1 : 1); break;
            case "Alt+Left" or "Alt+Right" or "Alt+Shift+Left" or "Alt+Shift+Right": MoveEnd(!key.Contains("Shift"), key.EndsWith("Left", StringComparison.Ordinal) ? -1 : 1); break;
            default:
                string name = key == "Kp Enter" ? "Enter" : key; IReadOnlyList<TreeDeed> deeds = Deeds();
                if ((name == "Enter" ? deeds.FirstOrDefault(one => one.Main) : deeds.FirstOrDefault(one => one.Key == name)) is { } deed) Do(deed.Id);
                break;
        }
        return true;
    }

    // An end of the chosen stretch goes one step on.
    private void MoveEnd(bool last, int by)
    {
        if (StretchOf(Tree.Chosen) is not { } stretch || Tree.PlaceOf(last ? stretch.Last : stretch.First) is not { } place) return;
        if (place + by >= 1 && Tree.StepAt(place + by) is { } step) Tree.MoveEnd(stretch.Key, last, step);
    }

    // What stands at the pointer or beside the chosen step: the step, its goal and how far it is.
    public string Readout(long step)
    {
        string far = step == Tree.Here ? TreeWords.Here : Tree.Far(step)?.Words ?? "";
        string what = Tree.EntryOf(step) is { } entry && step != Tree.Start ? SolveHistoryWords.Name(entry, _ => null) : "";
        return string.Join(" \u00b7 ", new[] { Tree.NameOf(SolveTree.StepKey(step)), Tree.GoalOf(step)?.Name, far.Length > 0 ? far : what }.Where(part => !string.IsNullOrEmpty(part)));
    }
}
