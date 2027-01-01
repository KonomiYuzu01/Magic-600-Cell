using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 P5, the filter's panel on the live solve: what the host says of the stored filter (renderer/bridge/host/src/filters.rs),
// and the panel's rules without Godot. A number, a list and a picture are of one state of one solve, and each is taken only
// while the host's serial stands. The refs of the host go back to it as it wrote them: an epoch and a job are more than a
// double holds, so they are never read as numbers here.

// What the panel asks of the host. Every call but Serial may take longer than a frame has.
public interface IFilterHost
{
    // m6h_filter_serial: false while a key is under way, or without a solve.
    bool Serial(out ulong serial);
    // The opening of the solve that the window shows, or "" before its first receipt.
    string Opening { get; }
    // The window's clock, in milliseconds.
    long Now { get; }
    // The solver's press behind the rows that are sent, for the private record of a unit, or 0 for none.
    long Press { get; set; }
    string? Filters();
    (string? Answer, string? Why) Prepare(string request);
    (string? Answer, string? Why) Members(string request);
    // The engine revision that the bytes are of, or null, and then nothing was written.
    (ulong? Revision, string? Why) Mask(string request, byte[] mask);
    (string? Answer, string? Why) Context(string request);
    // A row for the solve that the solver saw (Expect).
    SentCall Send(string row, string args, string expect);
}

/// <summary>A number of a filter: pieces, and the stickers that they show.</summary>
public readonly record struct FilterPair(long Pieces, long Slots)
{
    public static FilterPair Read(JsonElement of) => new(of.GetProperty("pieces").GetInt64(), of.GetProperty("slots").GetInt64());
}

/// <summary>A filter as the host writes it. Predicate is its ref, as text. Plain: one rule that can be typed again.</summary>
public sealed record FilterWords(string? Predicate, string Text, bool Plain)
{
    public static FilterWords? Read(JsonElement of)
    {
        if (of.ValueKind != JsonValueKind.Object) return null;
        JsonElement[] rules = of.GetProperty("rules").EnumerateArray().ToArray();
        bool Work(JsonElement rule) => rule.GetProperty("scope").GetString() == "work";
        bool frozen = of.GetProperty("held").ValueKind != JsonValueKind.Null || of.GetProperty("held_reference").ValueKind != JsonValueKind.Null;
        string text = string.Join("; ", rules.Select(rule => (Work(rule) ? "" : "reference ") + rule.GetProperty("text").GetString()));
        return new FilterWords(FilterState.Raw(of, "predicate"), frozen ? text + " (frozen)" : text,
            !frozen && rules.Length == 1 && Work(rules[0]) && rules[0].GetProperty("style").ValueKind == JsonValueKind.Null && of.GetProperty("kind").GetString() == "query");
    }
}

/// <summary>A kept count. One that is not fresh has no numbers.</summary>
public sealed record FilterCount(string Preview, string Predicate, bool Fresh, IReadOnlyDictionary<string, FilterPair> Pairs);

public sealed record SavedLayer(string Name, string Filter, string? Why);

/// <summary>All that the host says of the filters of one state (m6h_filters).</summary>
public sealed record FilterState(string Opening, string Revision, bool Jumble, int? WorkingOrbit, int? SelectedPiece, IReadOnlyList<string> Presets,
    FilterWords? Draft, IReadOnlyList<FilterCount> Counts, IReadOnlyList<SavedLayer> Saved)
{
    // "none", "active" or "unavailable", and why; what it shows: "all", "counting", "ready" or "unavailable".
    public string Applied { get; init; } = "none";
    public string Shown { get; init; } = "all";
    public string? Why { get; init; }
    public FilterWords? Filter { get; init; }
    // The layer around a cell that the host has ready: its filter's ref, the cell from 0, and the steps from it.
    public (string Predicate, int Cell, int Depth)? Layer { get; init; }
    // The numbers of what it shows, those of the marks that it leaves out among them, and what each group of them is of.
    public IReadOnlyDictionary<string, FilterPair> Pairs { get; init; } = new Dictionary<string, FilterPair>();
    public string ShownOf { get; init; } = "";
    public string MarksOf { get; init; } = "";
    // The jobs of the counts that wait or run.
    public IReadOnlyList<ulong> Counting { get; init; } = Array.Empty<ulong>();
    public string? Key => Applied == "active" && Filter is { } filter ? filter.Predicate ?? filter.Text : null;

    internal static string? Raw(JsonElement of, string name) => of.GetProperty(name) is { ValueKind: not JsonValueKind.Null } value ? value.GetRawText() : null;
    private static int? Id(JsonElement of, string name) => of.GetProperty(name) is { ValueKind: JsonValueKind.Number } value ? value.GetInt32() : null;

    /// <summary>Reads an answer of m6h_filters, or null where it is another one.</summary>
    public static FilterState? Read(string answer)
    {
        try
        {
            using JsonDocument document = J.Parse(answer);
            JsonElement all = document.RootElement, context = all.GetProperty("context"), applied = all.GetProperty("applied"), shown = applied.GetProperty("shown");
            if (all.GetProperty("version").GetInt32() != 1) return null;
            var pairs = new Dictionary<string, FilterPair>(StringComparer.Ordinal); string shownOf = "", marksOf = "";
            if (shown.GetProperty("state").GetString() == "ready")
            {
                foreach (string name in new[] { "work", "reference", "left_out" }) pairs[name] = FilterPair.Read(shown.GetProperty(name));
                foreach (JsonProperty mark in shown.GetProperty("hidden_marks").EnumerateObject()) pairs[mark.Name] = FilterPair.Read(mark.Value);
                (shownOf, marksOf) = (Raw(shown, "revision")!, Raw(shown, "hidden_marks")!);
            }
            return new FilterState(all.GetProperty("opening").GetString()!, Raw(all, "revision")!, all.GetProperty("revision").GetProperty("mode").GetString() != "jumble_off",
                Id(context, "working_orbit"), Id(context, "selected_piece"), all.GetProperty("presets").EnumerateArray().Select(one => one.GetProperty("preset").GetString()!).ToArray(),
                FilterWords.Read(all.GetProperty("draft")), all.GetProperty("previews").EnumerateArray().Select(Count).ToArray(),
                all.GetProperty("saved").EnumerateArray().Select(one => new SavedLayer(one.GetProperty("name").GetString()!, Raw(one, "filter")!,
                    one.GetProperty("usable").GetBoolean() ? null : one.GetProperty("message").GetString() ?? one.GetProperty("code").GetString() ?? "not usable")).ToArray())
            {
                Applied = applied.GetProperty("state").GetString()!, Shown = shown.GetProperty("state").GetString()!,
                Why = applied.GetProperty("message").GetString() ?? applied.GetProperty("code").GetString(),
                Layer = all.GetProperty("layer") is { ValueKind: JsonValueKind.Object } of ? (Raw(of, "predicate")!, of.GetProperty("cell").GetInt32(), of.GetProperty("layer").GetInt32()) : null,
                Filter = FilterWords.Read(applied.GetProperty("filter")), Pairs = pairs, ShownOf = shownOf, MarksOf = marksOf,
                Counting = all.GetProperty("counting").EnumerateArray().Select(one => one.GetProperty("job").GetUInt64()).ToArray(),
            };
        }
        catch (Exception error) when (error is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { return null; }
    }

    private static FilterCount Count(JsonElement of)
    {
        bool fresh = of.GetProperty("fresh").GetBoolean();
        return new FilterCount(Raw(of, "preview")!, Raw(of, "predicate")!, fresh,
            fresh ? of.GetProperty("counts").EnumerateObject().ToDictionary(one => one.Name, one => FilterPair.Read(one.Value), StringComparer.Ordinal) : new Dictionary<string, FilterPair>());
    }
}

/// <summary>The applied filter's byte of each piece, of one engine revision of one solve, and which pieces it leaves out.</summary>
public sealed class FilterPicture
{
    // HostLibrary.Filters.cs has the bits: the low two say how the piece shows, 0 for left out.
    public const byte Scope = 3, Protected = 4, Preview = 8, Blocked = 16, Selected = 32;

    public FilterPicture(string opening, string key, ulong revision, byte[] mask)
    {
        (Opening, Key, Revision, Mask, Outside, Whole) = (opening, key, revision, mask, new bool[mask.Length], Array.TrueForAll(mask, of => (of & Scope) != 0));
        // What the solver protects, previews, may not move or has selected shows, whatever the filter says.
        for (int piece = 0; piece < mask.Length; piece++) Outside[piece] = (mask[piece] & (Scope | Protected | Preview | Blocked | Selected)) == 0;
    }

    public string Opening { get; }
    public string Key { get; }
    public ulong Revision { get; }
    public byte[] Mask { get; }
    public bool[] Outside { get; }
    /// <summary>Whether the filter leaves no piece out. A piece that it leaves out and that shows for another reason is no match.</summary>
    public bool Whole { get; }

    /// <summary>What a view leaves out: its own layer's pieces and the filter's, without those of a pressed number and without the
    /// piece that the window has selected, which the host may not know yet; or null for nothing. A layer of another length is none.</summary>
    public static bool[]? Among(bool[]? view, FilterPicture? filter, bool[]? marked, int? selected = null)
    {
        if (filter is not { Outside: { } outside }) return view;
        var all = new bool[outside.Length]; bool[]? own = view?.Length == all.Length ? view : null, shown = marked?.Length == all.Length ? marked : null;
        for (int piece = 0; piece < all.Length; piece++) all[piece] = (outside[piece] && piece != selected || own?[piece] == true) && shown?[piece] != true;
        return all;
    }

    /// <summary>Whether a piece with this byte is one that the number counts.</summary>
    public static bool Counts(string set, byte of) => set switch
    {
        "work" => (of & Scope) == 1, "reference" => (of & Scope) == 2, "left_out" => (of & Scope) == 0,
        "protected" => (of & (Scope | Protected)) == Protected, "preview" => (of & (Scope | Preview)) == Preview,
        "blocked" => (of & (Scope | Blocked)) == Blocked, "selected" => (of & (Scope | Selected)) == Selected, _ => false,
    };
}

/// <summary>A number on the panel. Of: "count" or "applied". Not: why it cannot be pressed, or null.</summary>
public readonly record struct FilterNumber(string Of, string Set, string Word, FilterPair Pair, bool On, string? Not);

/// <summary>The pieces of the one number that is pressed, which both views mark, and their names as far as they were read.
/// List is what asks for more names, or null where the host has no list.</summary>
public sealed record FilterMarks(string Of, string Set, string Basis, ulong Revision, bool[] Pieces, long Total, IReadOnlyList<string> Names, string? List);

/// <summary>What the window does with the filter that a script's run asked for: it presses the filter's button now, it asks again in the
/// next frame, or that press was made already.</summary>
public enum Asking { Now, Waits, Made }

/// <summary>The rules of the filter's panel.</summary>
public sealed class SolveFilter
{
    public const int PieceCount = 177_120, OrbitCount = 35, Layers = 16, Page = 200;
    // How long a press waits for its end without a sign of it, and how much of that one step of the window counts at most: a window
    // that stood still has not waited.
    public const long Patience = 10_000, StepAtMost = 100;
    public const string Late = "The state changed meanwhile. Count again.", Other = "These are not the pieces that were counted. Count again.",
        OnItsWay = "The picture of this state is on its way.", Earlier = "This is of an earlier state.", Works = "It still works on the last press.";

    private enum Doing { Nothing, Staging, Staged, Counting, Applying, Saving }

    // All that belongs to the open solve, in one place that another solve replaces whole.
    private sealed class Solve
    {
        public FilterState? Now;
        public ulong? Serial;
        // Whether Now is of the serial that the host gave last.
        public bool Current;
        public int Rest, Failed;
        public FilterPicture? Drawn, Coming;
        // Drawn is of the state before; a picture of the present one is wanted.
        public bool Before, Wanted;
        public int Wait, Missed;
        public FilterMarks? Marks;
        // The count that the solver asked for: its predicate, its text, and what asks for it once more.
        public string? Asked, AskedText;
        public Action<IFilterHost>? Again;
        // It is applied as soon as it is there: "Show everything" or a stored sentence was pressed, by that press.
        public bool Everything;
        public long By;
        public Doing Doing;
        public ulong? Job, SentSerial;
        public string? Command;
        // How long nothing was heard of Job, and when that was looked at last.
        public long Pending, Looked;
        public (string Name, string Predicate)? Saving;
        public (string Name, string Predicate, string Existing)? Replaces;
        public string? Problem, Done;
        // The sentence on the panel, and whether the solver, or a count, made it another one than the applied filter's.
        public FilterSentence Said = FilterSentence.All;
        public bool Own;
        // What the last press on Apply applies.
        public FilterSentence? Applying;
        // The typed expression, and the cell that the next place is chosen by.
        public string Text = "", Cell = "";
        // The typed name, and what the host has of both: the expression that Enter counted last, and the name that was saved last.
        public string Name = "";
        public string? Entered, Stored;
        // The script's run whose filter was pressed last, and the one whose request waits: since when, and when that was looked at last.
        public ulong? Ran, Waits;
        public long Since, Seen;
        // The layer that was asked for, until something else is.
        public (int Cell, int Depth)? Layer;
        public int? Told;
        public bool WasTold;
        public int ContextWait, ContextFailed;
        // What the panel says of a selected piece that the host did not take, and the state in which the host refused it.
        public string? ContextSaid;
        public ulong? ContextRefused;
    }

    private Solve s = new();

    /// <summary>Another number whenever the picture or the marks are others.</summary>
    public long Version { get; private set; }

    /// <summary>Another solve is open, or none: nothing of the earlier one stays.</summary>
    public void Forget() { s = new Solve(); Version++; }

    /// <summary>What becomes of the filter that a script's run asks for: it is pressed once for each job, however often its result is read again. It
    /// meets the state that the host has now, whichever part of the window's frame asks: until that one is read, and the solver's last press on the
    /// panel has ended, it waits, and no longer than a press does. Job numbers are of one opening, so Forget ends the memory. changed: the panel
    /// shows something else.</summary>
    public Asking Asks(IFilterHost host, ulong job, ulong adopted, out bool changed)
    {
        changed = false;
        if (s.Ran == job) return Asking.Made;
        bool first = s.Waits != job;
        if (first) (s.Waits, s.Since, s.Seen) = (job, 0, host.Now);
        changed = Follow(host, adopted, first);
        (s.Since, s.Seen) = (s.Since + Math.Clamp(host.Now - s.Seen, 0, StepAtMost), host.Now);
        bool ready = s.Current && Same(host, s.Serial) && s.Doing is not (Doing.Applying or Doing.Saving);
        if (!ready && s.Since < Patience) return Asking.Waits;
        s.Ran = job;
        return Asking.Now;
    }

    /// <summary>Whether a row is about the solve's own filter, by its argument, where another editor has rows of the same names.</summary>
    public bool Owns(string row, string? argument) => s.Now is { } now && row switch
    {
        SolveFilterRows.Preset => now.Presets.Contains((argument ?? "").Split(' ')[0]),
        SolveFilterRows.Load => now.Saved.Any(one => one.Name == argument),
        _ => false,
    };

    public FilterState? Now => s.Now;
    /// <summary>Whether the numbers are of the present state.</summary>
    public bool Current => s.Current;
    public FilterMarks? Marks => s.Marks;
    public string? Problem => s.Problem;
    public string? Done => s.Done;
    /// <summary>What a save would replace: the name, or null while nothing is asked.</summary>
    public string? Replaces => s.Replaces?.Name;
    /// <summary>What the panel's sentence says: the applied filter, until the solver changes a word or counts another one.</summary>
    public FilterSentence Sentence => s.Said;
    public IReadOnlyCollection<int> Orbits => s.Said.Orbits;
    public string Text => s.Text;
    public string Cell => s.Cell;
    public string? AskedText => s.AskedText;
    public bool Busy => s.Doing != Doing.Nothing;
    /// <summary>The kept count that the solver asked for, fresh or not, or null while there is none.</summary>
    public FilterCount? Counted => s.Doing is Doing.Counting or Doing.Staging or Doing.Staged ? null : s.Now?.Counts.FirstOrDefault(one => one.Predicate == s.Asked);
    /// <summary>What the Apply button applies, or null while it cannot be pressed.</summary>
    public string? Applicable => Not() == null && !Busy && s.Current && Counted is { Fresh: true } count ? count.Preview : null;
    /// <summary>Why no filter question can run now, or null (one mode and state guard shared by panel, Enter and command search).</summary>
    public string? Closed => Not();
    /// <summary>The same for one row. Opening the panel and choosing the working orbit ask the host nothing, so a filter at work
    /// does not hold them; in Jumble and without a solve they are held as every other row.</summary>
    public string? ClosedFor(string row) => row is SolveFilterRows.Open or SolveFilterRows.Working && s.Now is { Jumble: false } ? null : Not();

    /// <summary>The picture that a frame of this revision draws, or null for every piece. While the present state is counted it is
    /// the one before, which goes with the pieces and is marked as earlier (<see cref="Sign"/>).</summary>
    public FilterPicture? PictureAt(ulong revision) => s.Coming is { } coming && coming.Revision <= revision ? coming : s.Drawn;
    public bool[]? MarkedAt(ulong revision) => s.Marks is { } marks && marks.Revision <= revision ? marks.Pieces : null;

    /// <summary>One step of the window. It asks for one number; only another one is read further, and a picture that is not there
    /// yet is asked for again less and less often. True when the panel shows something else.</summary>
    public bool Follow(IFilterHost host, ulong adopted, bool now = false)
    {
        bool changed = false;
        if (s.Coming is { } coming && coming.Revision <= adopted) { (s.Drawn, s.Coming, s.Before) = (coming, null, false); Version++; changed = true; }
        if (!host.Serial(out ulong serial)) return changed;
        if (now) s.Rest = 0;
        if (serial != s.Serial)
        {
            changed |= s.Current; s.Current = false;
            if (s.Rest > 0) { s.Rest--; return changed; }
            if (!Take(host, serial)) { s.Rest = (1 << Math.Min(6, s.Failed++)) - 1; return changed; }
            changed = true;
        }
        if (s.Wanted && --s.Wait <= 0) changed |= TakePicture(host, serial, adopted);
        if (s.Doing is Doing.Staging or Doing.Counting or Doing.Applying or Doing.Saving)
        {
            bool counted = s.Doing == Doing.Counting && s.Current && s.Now!.Counts.Any(one => one.Predicate == s.Asked && one.Fresh);
            if (counted && s.Serial != s.SentSerial) { End(true, null, null); changed = true; }
            // The host lists the counts that wait or run: such a one is on its way, however long it takes.
            else if (s.Current && s.Job is { } job && s.Now!.Counting.Contains(job)) s.Pending = 0;
            else if ((s.Pending += Math.Clamp(host.Now - s.Looked, 0, StepAtMost)) >= Patience) { if (counted) End(true, null, null); else Stop("Nobody knows how it ended."); changed = true; }
            s.Looked = host.Now;
        }
        return Next(host) || changed;
    }

    private static bool Same(IFilterHost host, ulong? serial) => host.Serial(out ulong now) && now == serial;

    private bool Take(IFilterHost host, ulong serial)
    {
        // Another state, or another solve than the window's, came between: the next frame asks again.
        if (host.Filters() is not { } answer || FilterState.Read(answer) is not { } now || !Same(host, serial) || host.Opening.Length > 0 && host.Opening != now.Opening) return false;
        (s.Now, s.Serial, s.Current, s.Failed, s.Coming, s.ContextWait) = (now, serial, true, 0, null, 0);
        if (s.Replaces is { } rep && now.Filter?.Predicate != rep.Predicate) s.Replaces = null;
        if (!s.Own) s.Said = Standing;
        if (s.Drawn is { } drawn && (drawn.Opening != now.Opening || drawn.Key != now.Key || now.Shown is not ("counting" or "ready"))) { s.Drawn = null; Version++; }
        (s.Before, s.Wanted, s.Wait, s.Missed) = (s.Drawn != null, now.Shown == "ready", 0, 0);
        Release();
        return true;
    }

    private bool TakePicture(IFilterHost host, ulong serial, ulong adopted)
    {
        var mask = new byte[PieceCount];
        if (host.Mask("""{"of":"applied"}""", mask).Revision is not { } revision || !Same(host, serial)) { s.Wait = 1 << Math.Min(6, s.Missed++); return false; }
        var picture = new FilterPicture(s.Now!.Opening, s.Now.Key!, revision, mask);
        s.Wanted = false;
        // A picture of a state that no frame shows yet waits for its first frame.
        if (revision > adopted) s.Coming = picture; else (s.Drawn, s.Before) = (picture, false);
        Version++;
        return true;
    }

    // What a press began and an answer of the host lets go on.
    private bool Next(IFilterHost host)
    {
        if (!s.Current) return false;
        if (s.Doing == Doing.Staged)
        {
            FilterWords? ready = s.Layer is not { } asked ? s.Now!.Draft : s.Now!.Layer is { } made && (made.Cell, made.Depth) == asked
                ? new FilterWords(made.Predicate, $"layer({CapNaming.Cell(asked.Cell)}, L{asked.Depth})", true) : null;
            if (ready is { Predicate: { } staged }) Preview(host, staged, s.Now.Revision, ready.Text); else Stop(Late);
            return true;
        }
        if (s.Everything && s.Doing == Doing.Nothing)
        {
            s.Everything = false;
            // The apply is the act of the press that asked for everything, not of this frame's.
            (long press, host.Press) = (host.Press, s.By);
            if (Applicable is { } all) Apply(host, all); else Stop(Late);
            host.Press = press;
            return true;
        }
        return false;
    }

    // Marks are of the number that was pressed, and go with it.
    private void Release()
    {
        if (s.Marks is { } marks && Basis(marks.Of, marks.Set) != marks.Basis) { s.Marks = null; Version++; }
    }

    // What a number is of, or null when there is no such number of the present state.
    private string? Basis(string of, string set)
    {
        if (!s.Current || s.Now is not { } now) return null;
        if (of == "count") return Counted is { Fresh: true } count && count.Pairs.ContainsKey(set) ? count.Preview : null;
        if (now.Shown != "ready" || !now.Pairs.TryGetValue(set, out FilterPair pair)) return null;
        return string.Join("|", now.Opening, now.Key, now.ShownOf, pair, set is "work" or "reference" or "left_out" ? "" : now.MarksOf);
    }

    // The solver changed what is to be counted: the count on the panel is not of it any more.
    private void Edited()
    {
        if (s.Doing is Doing.Counting or Doing.Staging or Doing.Staged) (s.Doing, s.Job, s.Command, s.Pending) = (Doing.Nothing, null, null, 0);
        (s.Asked, s.AskedText, s.Again, s.Everything, s.Problem, s.Done, s.Layer) = (null, null, null, false, null, null, null);
        Release();
    }

    // The applied filter as a sentence.
    private FilterSentence Standing => s.Now?.Filter is not { } filter ? FilterSentence.All : filter.Plain ? Told(filter.Text) : FilterSentence.All with { Other = filter.Text };

    // The sentence of a text that the host wrote. The one on the panel stays where it says the same: no word changes its place.
    private FilterSentence Told(string text) => FilterSentence.Read(text) is var read && read.Is(s.Said) ? s.Said : read;

    private bool Say(FilterSentence next)
    {
        if (next.Text == s.Said.Text) return false;
        (s.Said, s.Own) = (next, !next.Is(Standing)); Edited();
        return true;
    }

    public void Only(int orbit) => Say(s.Said.Of(orbit, false));
    public void Choose(int orbit) => Say(s.Said.Of(orbit, true));
    public void SetCell(string cell) => s.Cell = cell;

    /// <summary>The solver chose what a word says: the sentence is another one, and its pieces are counted at once. Apply stays a
    /// press of its own.</summary>
    public void Word(IFilterHost host, FilterSentence next)
    {
        // The same word again counts nothing twice.
        if ((Say(next) || !Busy && Counted is not { Fresh: true }) && s.Own) CountConditions(host);
    }

    /// <summary>A place by the typed cell, for one word of the sentence.</summary>
    public void Place(IFilterHost host, int word, string kind, int layer, bool not)
    {
        (int? cell, string? bad) = s.Cell.Trim().Length == 0 ? (null, NoCell) : CapNaming.Parse(s.Cell);
        if (cell is { } at) Word(host, s.Said.With(word, new FilterCondition(kind, at, layer, not))); else s.Problem = bad;
    }

    public const string NoCell = "Type a cell first, as in C58";
    public void Refuse(string why) => s.Problem = why;

    /// <summary>Whether the sentence is another one than the applied filter, and the way back to that one.</summary>
    public bool Differs => s.Own && !s.Said.Is(Standing);
    public void Back() { Stay(); Edited(); }
    private void Stay() => (s.Said, s.Own) = (Standing, false);
    /// <summary>A sentence without a condition, to start from. What the views show stays.</summary>
    public void Anew() => Say(FilterSentence.All);

    /// <summary>How many pieces the sentence says, or why there is no number.</summary>
    public string Amount => Counted is { Fresh: true } count ? Pieces((count.Pairs.TryGetValue("matched", out FilterPair matched) ? matched : count.Pairs["visible"]).Pieces)
        : s.Doing is Doing.Staging or Doing.Staged or Doing.Counting ? "counting" : s.Own ? "not counted" : s.Now is not { } now ? "" : now.Applied == "none" ? Pieces(PieceCount)
        : now.Shown == "ready" && s.Current ? Pieces(now.Pairs["work"].Pieces) : now.Shown == "unavailable" ? "off" : "counting";
    private static string Pieces(long number) => number.ToString("N0", CultureInfo.InvariantCulture) + (number == 1 ? " piece" : " pieces");

    public void SetText(string text) { if (s.Text == text) return; s.Text = text; Edited(); }
    public string Name => s.Name;
    public void SetName(string name) => s.Name = name;

    /// <summary>The expression and the name that the solver typed and that the host does not have, each "" where there is none.</summary>
    public (string Text, string Name) Typed => (Untaken(s.Text, s.Entered), Untaken(s.Name, s.Stored));
    private static string Untaken(string typed, string? had) => typed.Trim() is { Length: > 0 } words && words != had ? typed : "";
    /// <summary>They go along into the next solve where the host left the one before by itself.</summary>
    public void Type((string Text, string Name) typed) { SetText(typed.Text); SetName(typed.Name); }

    /// <summary>What a close of the window or another solve would lose here, by name, and what exactly each is.</summary>
    public IReadOnlyList<(string Name, string Of)> Unentered => Typed is var (text, name)
        ? new[] { ("Focus layer: a typed expression that is not counted", text), ("Focus layer: a typed name that is not saved", name) }.Where(one => one.Item2.Length > 0).ToArray() : Array.Empty<(string, string)>();

    /// <summary>The applied filter's text comes into the field.</summary>
    public string? NoEdit => s.Now?.Filter is not { } filter ? "Nothing is applied" : filter.Plain ? null : "Only one rule fits the line";
    public void Edit() { if (NoEdit != null) return; SetText(s.Now!.Filter!.Text); s.Entered = s.Text; }

    // Why nothing can be asked of the host now, or null. A count that still runs gives way to the next one.
    private string? Not() => s.Now == null ? SessionRows.NoSession : s.Now.Jumble ? SolveRail.JumbleOff : !s.Current ? Earlier : s.Doing is Doing.Applying or Doing.Saving ? Works : null;

    private bool Begin(Action<IFilterHost>? again)
    {
        if (Not() is { } no) { s.Problem = no; return false; }
        Edited(); s.Replaces = null; s.Again = again;
        return true;
    }

    public string? NoConditions => s.Said.Other != null || !s.Own && s.Said.Text == "all" ? "Choose a word of the sentence first" : null;

    /// <summary>Counts what the sentence says. A layer alone goes by its own row, as a script asks for it.</summary>
    public void CountConditions(IFilterHost host)
    {
        if ((Not() ?? NoConditions) is { } no) { s.Problem = no; return; }
        if (NoLayer == null) CountLayer(host); else Prepare(host, "{\"text\":" + JsonSerializer.Serialize(s.Said.Text) + "}", CountConditions);
    }

    /// <summary>Counts the places that are so many face steps from the cell. What stands in them is what the views show.</summary>
    public string? NoLayer => s.Said is { Where: { Kind: FilterCondition.InLayer } where } && s.Said.Text == where.Text ? null : "Choose a layer around a cell, and nothing else, in the sentence";
    public void CountLayer(IFilterHost host)
    {
        if ((Not() ?? NoLayer) is { } no) { s.Problem = no; return; }
        if (!Begin(CountLayer)) return;
        s.Layer = (s.Said.Where!.Value.Cell, s.Said.Where.Value.Layer);
        Send(host, Doing.Staging, SolveFilterRows.Layer, FormattableString.Invariant($"{{\"cell\":{s.Layer.Value.Cell},\"layer\":{s.Layer.Value.Depth}}}"));
    }

    public string? NoText => s.Text.Trim().Length == 0 ? "Type an expression first" : null;
    public void CountText(IFilterHost host)
    {
        if ((Not() ?? NoText) is { } no) { s.Problem = no; return; }
        Prepare(host, "{\"text\":" + JsonSerializer.Serialize(s.Text.Trim()) + "}", CountText);
        if (s.Asked != null) s.Entered = s.Text.Trim();
    }

    /// <summary>Shows every piece again: one press counts the filter "all" and applies it.</summary>
    public string? NoEverything => On ? null : "Every piece shows";
    // Whether a filter is on: it is applied and has a condition. How many pieces it leaves out at this moment says nothing of that,
    // since the next turn may change them.
    private bool On => s.Now is { Applied: not "none" } now && now.Filter is not { Plain: true, Text: "all" };
    public void Everything(IFilterHost host)
    {
        if (Not() is { } no) { s.Problem = no; return; }
        if (NoEverything != null) return;
        // "Count again" only counts, so this is no count that it repeats: the button of this press does it once more.
        Prepare(host, """{"text":"all"}""", null);
        (s.Everything, s.By) = (s.Asked != null, host.Press);
        if (!s.Everything) Stay();
    }

    private void Prepare(IFilterHost host, string request, Action<IFilterHost>? again)
    {
        if (!Begin(again)) return;
        (string? answer, string? why) = host.Prepare(request);
        if (answer == null) { Stop(why); return; }
        using JsonDocument document = J.Parse(answer);
        JsonElement made = document.RootElement;
        if (Refused(made) is { } refused) { Stop(refused); return; }
        if (made.GetProperty("opening").GetString() != s.Now!.Opening) { Stop(SessionRows.OtherSession); return; }
        FilterWords candidate = FilterWords.Read(made.GetProperty("candidate"))!;
        Preview(host, candidate.Predicate!, FilterState.Raw(made, "revision")!, candidate.Text);
    }

    public string? NoPreset => s.Said.Orbits.Count == 1 ? null : "Choose one orbit first";
    public void Preset(IFilterHost host, string preset)
    {
        if ((Not() ?? NoPreset) is { } no) { s.Problem = no; return; }
        int orbit = s.Said.Orbits[0];
        Stage(host, SolveFilterRows.Preset, "{\"object\":{\"id\":" + orbit.ToString(CultureInfo.InvariantCulture) + ",\"kind\":\"orbit\"},\"preset\":" + JsonSerializer.Serialize(preset) + "}", again => Preset(again, preset));
    }

    public string? NoLoad(string? name) => s.Now?.Saved.FirstOrDefault(one => one.Name == name) is not { } saved ? "No focus layer has this name" : saved.Why;
    public void Load(IFilterHost host, string name)
    {
        if ((Not() ?? NoLoad(name)) is { } no) { s.Problem = RowWords.Plain(no); return; }
        Stage(host, SolveFilterRows.Load, "{\"filter\":" + s.Now!.Saved.First(one => one.Name == name).Filter + "}", again => Load(again, name));
    }

    /// <summary>One press on a stored sentence: it is counted and applied, as every piece is.</summary>
    public void Show(IFilterHost host, string name) { Load(host, name); (s.Everything, s.By) = (Busy, host.Press); }

    private void Stage(IFilterHost host, string row, string args, Action<IFilterHost> again) { if (Begin(again)) Send(host, Doing.Staging, row, args); }

    /// <summary>Whether what was asked for last can be counted once more: it is of an earlier state, or did not come.</summary>
    public bool Repeats => (s.Again != null || s.Own && NoConditions == null) && !Busy && (Applicable == null || s.Problem != null);
    /// <summary>Counts once more what was counted for an earlier state. Only the solver asks for it.</summary>
    public void Again(IFilterHost host) { if (Repeats) (s.Again ?? CountConditions)(host); }

    private void Preview(IFilterHost host, string predicate, string revision, string text)
    {
        // What is counted is what the sentence says, whichever way it was asked for.
        (s.Asked, s.AskedText, s.Said, s.Own) = (predicate, text, Told(text), true);
        Send(host, Doing.Counting, SolveFilterRows.Preview, "{\"predicate\":" + predicate + ",\"revision\":" + revision + "}");
    }

    /// <summary>Applies the count that the panel showed when the button was pressed, once, and nothing else.</summary>
    public void Apply(IFilterHost host, string shown)
    {
        if (Busy) return;
        if (Not() is { } no) { s.Problem = no; return; }
        if (Applicable != shown) { s.Problem = Late; return; }
        (s.Problem, s.Done, s.Replaces, s.Applying) = (null, null, null, s.Said);
        Send(host, Doing.Applying, SolveFilterRows.Apply, "{\"preview\":" + shown + "}");
    }

    public string? NoSave => s.Now?.Filter?.Predicate == null || s.Now.Applied == "none" ? "Apply a focus layer first" : null;
    /// <summary>The same for the panel, where a sentence that is not applied would be taken for the saved one, and so would a filter
    /// that is on its way, as one that a script asks for is. The button and Enter in the name's field both ask this.</summary>
    public string? NoStore => Not() ?? (Differs ? "Apply this sentence first" : Busy ? Works : NoSave);
    /// <summary>Saves the applied filter under the typed name.</summary>
    public void Store(IFilterHost host) { if (NoStore is { } no) s.Problem = no; else Save(host, s.Name); }
    /// <summary>Saves the applied filter, the one that the views show, under a name.</summary>
    public void Save(IFilterHost host, string name)
    {
        if ((Not() ?? NoSave ?? (name.Trim().Length == 0 ? "Type a name first" : null)) is { } no) { s.Problem = no; return; }
        s.Saving = (name.Trim(), s.Now!.Filter!.Predicate!);
        Keep(host, null);
    }

    // existing: the filter of that name, which the solver was shown and said goes.
    private void Keep(IFilterHost host, string? existing)
    {
        (string name, string predicate) = s.Saving!.Value; (s.Problem, s.Done, s.Replaces) = (null, null, null);
        Send(host, Doing.Saving, SolveFilterRows.Save, "{\"name\":" + JsonSerializer.Serialize(name) + ",\"predicate\":" + predicate + "}",
            existing == null ? null : Expect.Replacing(s.Now!.Opening, existing));
    }

    /// <summary>The solver's answer to the question whether the saved filter goes.</summary>
    public void Replace(IFilterHost host, bool yes)
    {
        if (s.Replaces is not { } question) return;
        s.Replaces = null;
        if (!yes) return;
        if (Not() is { } no) { s.Problem = no; return; }
        s.Saving = (question.Name, question.Predicate);
        Keep(host, question.Existing);
    }

    private void Send(IFilterHost host, Doing doing, string row, string args, string? expect = null)
    {
        SentCall sent = host.Send(row, args, expect ?? Expect.Opening(s.Now!.Opening));
        if (sent.State == SentState.NotSent) { Stop(sent.Why); return; }
        (s.Doing, s.Job, s.Command, s.SentSerial, s.Pending) = (doing, sent.Job, sent.Answer is { } answer ? CommandReceipt.CommandOf(answer) : null, s.Serial, 0);
        if (Refusal(sent.Answer) is { } refused) End(false, refused.Why, refused.Existing);
        else if (sent.Receipt is { } receipt) Ended(receipt);
        else if (s.Job == null && s.Command == null) Stop("Nobody knows how it ended.");
    }

    /// <summary>A receipt of the session: how the row that the panel waits for ended. True when it was that one.</summary>
    public bool Received(CommandReceipt receipt)
    {
        if (s.Doing is Doing.Nothing or Doing.Staged || (s.Command != null ? receipt.Command != s.Command : receipt.Job != s.Job)) return false;
        Ended(receipt);
        return true;
    }

    private void Ended(CommandReceipt receipt) => End(receipt.Code == null && receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect,
        receipt.Message ?? receipt.Code ?? (receipt.Outcome == CommandOutcome.Cancelled ? "It was stopped." : null), null);

    private void End(bool good, string? why, string? existing)
    {
        Doing was = s.Doing;
        if (!good)
        {
            (string Name, string Predicate)? saving = s.Saving;
            // A count that is no longer fresh stays on the panel with its reason; one that never came does not.
            if (was == Doing.Applying) { (s.Doing, s.Job, s.Command, s.Pending, s.Problem) = (Doing.Nothing, null, null, 0, Words(why)); Release(); return; }
            Stop(why);
            if (was == Doing.Saving && existing != null && saving is { } save) (s.Problem, s.Replaces) = (null, (save.Name, save.Predicate, existing));
            return;
        }
        (s.Doing, s.Job, s.Command, s.Pending) = (was == Doing.Staging ? Doing.Staged : Doing.Nothing, null, null, 0);
        // A word that was chosen meanwhile makes another sentence, which stays the solver's own and is not applied.
        if (was == Doing.Applying) (s.Asked, s.AskedText, s.Again, s.Problem, s.Own, s.Done) = (null, null, null, null, !s.Said.Is(s.Applying!), "Applied.");
        if (was == Doing.Saving) (s.Saving, s.Stored, s.Done) = (null, s.Saving!.Value.Name, "Saved as " + s.Saving.Value.Name + ".");
        if (s.Problem == Works) s.Problem = null;
        Release();
    }

    // Nothing came of a press, and the panel says why.
    private void Stop(string? why)
    {
        bool saving = s.Doing == Doing.Saving || s.Saving != null;
        // Nothing came of one press that shows something at once, so the sentence is of what shows.
        if (s.Everything) Stay();
        (s.Doing, s.Job, s.Command, s.Pending, s.Everything, s.Saving, s.Problem) = (Doing.Nothing, null, null, 0, false, null, Words(why));
        // An expression whose count did not come is only typed.
        if (!saving && s.Again == CountText) s.Entered = null;
        if (!saving) (s.Asked, s.AskedText) = (null, null);
        Release();
    }

    private static string Words(string? why) => RowWords.Plain(why) is { Length: > 0 } words ? words : "The session gave no reason.";

    private static string? Refused(JsonElement answer) => answer.GetProperty("refused") is { ValueKind: JsonValueKind.Object } refused
        ? (refused.GetProperty("message").GetString() is { Length: > 0 } message ? message : refused.GetProperty("code").GetString()) ?? "" : null;

    // What the answer of a row says of its refusal, or null: the reason, and the saved filter that already has the name.
    private static (string? Why, string? Existing)? Refusal(string? answer)
    {
        if (answer == null) return null;
        using JsonDocument document = J.Parse(answer);
        JsonElement all = document.RootElement;
        if (!all.TryGetProperty("status", out JsonElement status) || status.ValueKind != JsonValueKind.Object || !status.TryGetProperty("error", out JsonElement error) || error.ValueKind != JsonValueKind.Object) return null;
        return ((error.TryGetProperty("detail", out JsonElement detail) ? detail.GetString() : null) ?? (error.TryGetProperty("code", out JsonElement code) ? code.GetString() : null),
            all.TryGetProperty("existing", out JsonElement existing) && existing.ValueKind == JsonValueKind.Object ? existing.GetRawText() : null);
    }

    private static readonly (string Set, string Word)[] CountWords = { ("visible", "Shows"), ("added", "New"), ("removed", "Gone") },
        MoreCountWords = { ("matched", "Matches"), ("work", "Work"), ("reference_only", "Reference"), ("mandatory_overlays", "Overlay") },
        ShownWords = { ("work", "Shows"), ("reference", "Reference"), ("left_out", "Left out") },
        KeptWords = { ("protected", "Protected"), ("preview", "Preview"), ("blocked", "Blocked"), ("selected", "Selected") };

    private FilterNumber Number(string of, string set, string word, FilterPair pair) =>
        new(of, set, word, pair, s.Marks is { } marks && marks.Of == of && marks.Set == set, !s.Current ? Earlier : pair.Pieces == 0 ? "No piece" : null);

    /// <summary>The numbers of the count: what it shows, what it adds and removes, and the others where they say something else.</summary>
    public IReadOnlyList<FilterNumber> CountNumbers()
    {
        if (Counted is not { Fresh: true } count) return Array.Empty<FilterNumber>();
        FilterPair shows = count.Pairs["visible"];
        return CountWords.Concat(MoreCountWords.Where(one => count.Pairs.TryGetValue(one.Set, out FilterPair pair) && pair.Pieces != 0 && pair != shows))
            .Select(one => Number("count", one.Set, one.Word, count.Pairs[one.Set])).ToArray();
    }

    private IReadOnlyList<FilterNumber> Applied(IEnumerable<(string Set, string Word)> words) =>
        s.Now is not { Shown: "ready" } now ? Array.Empty<FilterNumber>() : words.Select(one => Number("applied", one.Set, one.Word, now.Pairs[one.Set])).ToArray();

    public IReadOnlyList<FilterNumber> ShownNumbers() => Applied(ShownWords).Where(one => one.Set != "reference" || one.Pair.Pieces != 0).ToArray();
    /// <summary>How many pieces show although the filter leaves them out, by what keeps them.</summary>
    public IReadOnlyList<FilterNumber> KeptNumbers() => Applied(KeptWords);

    /// <summary>A number is a toggle: pressed, the views mark exactly the pieces that it counts, and the panel names them. The
    /// pieces come from the calculation that made the number, and where they are others none is marked.</summary>
    public void Press(IFilterHost host, string of, string set)
    {
        (s.Problem, s.Done) = (null, null);
        if (s.Marks is { } on && on.Of == of && on.Set == set) { Unmark(); return; }
        if (Basis(of, set) is not { } basis) { s.Problem = Late; return; }
        var pieces = new bool[PieceCount]; ulong revision; long number;
        string request = of == "count" ? "{\"of\":{\"preview\":" + Counted!.Preview + "},\"set\":\"" + set + "\"" : "{\"of\":\"applied\",\"set\":\"" + set + "\"";
        if (of == "count")
        {
            number = Counted!.Pairs[set].Pieces;
            var mask = new byte[PieceCount];
            (ulong? made, string? why) = host.Mask(request + "}", mask);
            if (made is not { } its) { s.Problem = Same(host, s.Serial) ? OnItsWay : Words(why); return; }
            revision = its;
            for (int piece = 0; piece < pieces.Length; piece++) pieces[piece] = mask[piece] == 1;
        }
        else
        {
            number = s.Now!.Pairs[set].Pieces;
            if ((s.Coming ?? (s.Before ? null : s.Drawn)) is not { } picture) { s.Problem = OnItsWay; return; }
            revision = picture.Revision;
            for (int piece = 0; piece < pieces.Length; piece++) pieces[piece] = FilterPicture.Counts(set, picture.Mask[piece]);
        }
        // The host lists no pieces that a mark keeps.
        bool listed = of == "count" || set is "work" or "reference" or "left_out";
        var names = new List<string>();
        if (listed && Names(host, request, number, names) is { } not) { s.Problem = not; return; }
        if (pieces.LongCount(piece => piece) != number || !Same(host, s.Serial)) { s.Problem = Other; return; }
        s.Marks = new FilterMarks(of, set, basis, revision, pieces, number, names, listed ? request : null); Version++;
    }

    public void Unmark() { if (s.Marks != null) { s.Marks = null; Version++; } }

    /// <summary>The next names of the pressed number.</summary>
    public void More(IFilterHost host)
    {
        if (s.Marks is not { List: { } list } marks || marks.Names.Count >= marks.Total) return;
        var names = marks.Names.ToList();
        if (Names(host, list, marks.Total, names) is { } not) { s.Problem = not; return; }
        s.Marks = marks with { Names = names };
    }

    // Reads one page of names after those that are there. The answer is why there is none, or null.
    private string? Names(IFilterHost host, string request, long number, List<string> names)
    {
        (string? answer, string? why) = host.Members(request + ",\"from\":" + names.Count.ToString(CultureInfo.InvariantCulture) + ",\"count\":" + Page.ToString(CultureInfo.InvariantCulture) + "}");
        if (answer == null) return Words(why);
        using JsonDocument document = J.Parse(answer);
        JsonElement page = document.RootElement;
        if (Refused(page) is { } refused) return Words(refused);
        if (page.GetProperty("opening").GetString() != s.Now!.Opening || FilterPair.Read(page.GetProperty("total")).Pieces != number || !Same(host, s.Serial)) return Other;
        foreach (JsonElement member in page.GetProperty("members").EnumerateArray())
        {
            string piece = member.GetProperty("piece_name").GetString() ?? Found.PieceWord(member.GetProperty("piece").GetInt32()),
                place = member.GetProperty("position_name").GetString() ?? "@" + member.GetProperty("position").GetInt32().ToString(CultureInfo.InvariantCulture);
            names.Add(place == "@" + piece ? piece : piece + " " + place);
        }
        return null;
    }

    /// <summary>Says the selected piece to the host when it is another one. The filter is not the working orbit: neither changes
    /// the other. True when the host was asked.</summary>
    public bool Select(IFilterHost host, int? piece)
    {
        if (!s.Current || s.Now is not { } now) return false;
        if (now.SelectedPiece == piece) { (s.WasTold, s.ContextWait, s.ContextFailed) = (false, 0, 0); Heard(); return false; }
        if (s.WasTold && s.Told == piece) return false;
        if (s.Told != piece) (s.Told, s.ContextWait, s.ContextFailed, s.ContextRefused) = (piece, 0, 0, null);
        // The host refused this piece in this state, and would again. A call that failed is made once more, less and less often.
        if (s.ContextRefused == s.Serial) return false;
        if (s.ContextWait > 0) { s.ContextWait--; return false; }
        if (Tell(host, "selected_piece", piece, out bool refused) is not { } why) { (s.WasTold, s.ContextWait, s.ContextFailed, s.ContextRefused) = (true, 0, 0, null); Heard(); return true; }
        if (refused) s.ContextRefused = s.Serial; else s.ContextWait = 1 << Math.Min(6, s.ContextFailed++);
        // It is said once, and beside nothing that a press of the solver was told.
        if (s.Problem == null && s.ContextSaid != why) s.Problem = s.ContextSaid = why;
        return true;
    }

    // The host has the piece: what was said of it goes, and nothing else.
    private void Heard() { if (s.ContextSaid != null && s.Problem == s.ContextSaid) s.Problem = null; s.ContextSaid = null; }

    /// <summary>Whether the host was told that this piece, or none, is the selected one. A run that reads the solver's choices holds only
    /// when they stay as they were at its start.</summary>
    public bool Told(int? piece) => (s.WasTold ? s.Told : s.Now?.SelectedPiece) == piece;

    /// <summary>The argument of orbit.switch: an orbit as in O05. Why it is none, or null with the orbit.</summary>
    public static string? WorkingOrbit(string? argument, out int? orbit)
    {
        orbit = null;
        if (argument is { Length: 3 } && argument[0] is 'O' or 'o' && int.TryParse(argument.AsSpan(1), NumberStyles.None, CultureInfo.InvariantCulture, out int id) && id < OrbitCount) { orbit = id; return null; }
        return "it needs an orbit, O00 to O34";
    }

    /// <summary>Says the working orbit to the host, for whoever sets it.</summary>
    public void Work(IFilterHost host, int? orbit) { if (s.Now?.WorkingOrbit != orbit && Tell(host, "working_orbit", orbit, out _) is { } why) s.Problem = why; }

    // Why the host did not take it, or null. Refused: it answered, and says no.
    private static string? Tell(IFilterHost host, string name, int? id, out bool refused)
    {
        (string? answer, string? why) = host.Context("{\"" + name + "\":" + (id?.ToString(CultureInfo.InvariantCulture) ?? "null") + "}");
        refused = false;
        if (answer == null) return Words(why);
        using JsonDocument document = J.Parse(answer);
        if (Refused(document.RootElement) is not { } said) return null;
        refused = true;
        return Words(said);
    }

    /// <summary>What both views say of the applied filter, and in which colour, or null while none is on.</summary>
    public (string Text, string Token, string More)? Sign => !On || s.Now is not { } now ? null
        : now.Shown == "unavailable" ? ("Focus layer off", "severity.warning", "Every piece shows: " + Words(now.Why))
        : s.Drawn == null ? ("Focus layer: counting", "state.pending", "Every piece shows until it is counted")
        : s.Before || !s.Current ? ("Focus layer: earlier state", "state.stale", "The pieces were chosen before the last change. The count runs.")
        : (s.Drawn.Whole ? "Focus layer on: every piece matches now" : "Focus layer on", "lamp.active", Standing.Said);
}

/// <summary>The rows of the session that the panel sends.</summary>
public static class SolveFilterRows
{
    public const string Open = "filter.open", Edit = "filter.edit", Preset = "filter.preset", Load = "filter.load", Save = "filter.save", Preview = "filter.preview", Apply = "filter.apply", Layer = "structure.layer", Working = "orbit.switch";
    public static readonly IReadOnlyList<string> All = Array.AsReadOnly(new[] { Open, Edit, Preset, Load, Save, Preview, Apply, Layer, Working });
}
