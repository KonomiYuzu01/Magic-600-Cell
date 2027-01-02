using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 wiring package P4: the macro library of the open solve and the draft that takes from it, as the host keeps them
// (SolveRequests.Library, .Selected and .Phases). The order is the library's own, by name: nothing here sorts, ranks or
// chooses. A press gives a choice, a change of the draft, a kept macro or a preview, never a commit. This file draws nothing
// and calls no host: the shell gives it the receipts, the reader and one step a frame, and sends what a press comes to.

// A reading that is one answer. The older one is shown till the next is in, and nothing can be asked of it.
public sealed class SolveOne<T> where T : class
{
    private readonly SolveRequest<T> request;
    internal SolveOne(SolveRequest<T> request) => this.request = request;

    public T? Shown { get; private set; }
    public SolveRefusal? Untold { get; private set; }
    public bool Stands => Shown != null && !due;
    // again: only what the host still works out is read once more, and the answer stands till then.
    private bool due = true, again;
    // How many readings began, and what ended them. An answer is of no use once another one came under its reading.
    private long turns;
    internal bool Wants => due || again;

    internal void Due() => due = true;
    internal void Again() => again = true;
    internal void Forget() => (Shown, Untold, due) = (null, null, true);
    internal void Fail(SolveRefusal why) { turns++; (Shown, Untold, due, again) = (null, why, false, false); }

    // Asks the host. Whether there is something else to show. What changed under the reading leaves its answer.
    internal bool Step(ISolveReader reader, SolveMoment present)
    {
        due = again = false; long turn = ++turns;
        SolveAnswer<T> answer = reader.Read(request, present);
        if (due || turns != turn) return false;
        (T? Shown, SolveRefusal? Untold) before = (Shown, Untold);
        (Shown, Untold) = answer is SolveTold<T> told ? (told.Value, null) : ((T?)null, ((SolveUntold<T>)answer).Reason);
        return !Equals(before, (Shown, Untold));
    }
}

// The library, page by page from the first name on. It goes on until the rows that the solver sees are in, and to the last
// name while they search or give a name (all): then the rows are drawn anew once, when the whole is in, and not for each page.
// After a change the older rows stand till as much is read again, and nothing can be asked of them.
public sealed class SolveMacroList
{
    // How many rows before the last one the next page is asked for.
    private const int Ahead = 8;
    private readonly int limit;
    private SolveLibraryPage? making;
    // due: the next page is the first one. older: the rows are of the library before a change.
    private bool due = true, older = true;
    private int tries, changes, last;

    internal SolveMacroList(int limit) => this.limit = limit;

    public SolveLibraryPage? Shown { get; private set; }
    public SolveRefusal? Untold { get; private set; }
    // Whether the rows are the library's as it stands, and whether that is every macro in it.
    public bool Stands => Shown != null && !older;
    public bool Whole => Stands && Shown!.Next == null;

    // The number of rows down to the last one that the solver sees.
    internal void Seen(int rows) => last = rows;
    internal bool Wants(bool all) => due || making != null || Untold == null && Shown is { Next: not null } page && (all || page.Macros.Count < last + Ahead);
    internal void Due() { changes++; (due, older, making, Untold, tries) = (true, true, null, null, 0); }
    // The solve went on, and the library did not change: the next page may have to begin again, which is no failure.
    internal void Moved() => tries = 0;
    // The first page is read once more, and the rows are the library's till then.
    internal void Again() => due = true;
    internal void Forget() { Due(); (Shown, last) = (null, 0); }
    internal void Fail(SolveRefusal why) { Forget(); (due, Untold) = (false, why); }

    // Asks for one page. Whether there is something else to show.
    internal bool Step(ISolveReader reader, SolveMoment present, bool all)
    {
        SolveLibraryPage? after = due ? null : making ?? Shown;
        int before = changes;
        SolveAnswer<SolveLibraryPage> answer = reader.Read(SolveRequests.Library(limit, after), present);
        if (changes != before) return false;
        SolveLibraryPage? whole = answer is SolveTold<SolveLibraryPage> told ? after == null ? told.Value : after.With(told.Value) : null;
        if (whole == null)
        {
            SolveRefusal why = (answer as SolveUntold<SolveLibraryPage>)?.Reason ?? new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
            making = null;
            if (due = why.Code == SolveRequests.Stale && ++tries < SolveList.Tries) return false;
            // Rows that are the library's stay where only the rest of it failed.
            if (older) Shown = null;
            Untold = why;
            return true;
        }
        bool again = due || making != null;
        due = false;
        if (whole.Next != null && Shown != null && (all || again && whole.Macros.Count < last)) { making = whole; return false; }
        (Shown, making, Untold, tries, older) = (whole, null, null, 0, false);
        return true;
    }
}

// The window asks for a name before it saves a phase or entries of the history. Key, Word, What: which, for a press, the host and
// the solver. Phase: as it is shown, or null for the history. Stands: the macro that has the name already, once the solver is told
// of it. Drawn: a frame has shown it; a press before that agrees to nothing. At: when it was drawn, or pressed too early (Deliberate).
public sealed record MacroNaming(string Key, string Word, string What, SolvePhase? Phase, string Name = "", SolveMacro? Stands = null, bool Drawn = false, long At = 0, string? DraftDigest = null)
{
    // The question for the name that stands in the field: another name than the macro's replaces nothing.
    public MacroNaming For(string typed) => Stands == null || Stands.Name == typed.Trim() ? this : this with { Stands = null };
    public string Text => Stands == null ? $"Save {What}, as a macro"
        : $"This makes version {SolveMacroWords.Number(Stands.Version + 1)} of {Stands.Name}{(SocketForm.Of(Stands).Count is > 0 and var sockets ? $", which keeps its {SolveHistory.Counted(sockets, "socket")}" : "")}. Save {What}?";
    public string Yes => Stands == null ? "Save" : "Save next version";
    // The argument of the press names what is saved, the version that the solver agreed to replace, and the name that is typed.
    public string Argument(string typed) => $"{Key}:{(For(typed).Stands is { } stands ? SolveMacroWords.Number(stands.Version) : "0")}:{typed.Trim()}";
}

// What a press came to: a row to send with exactly these args, a refusal, or, with neither, a question (SolveMacros.Asked).
// Name: the name that a save is under. Copy: the macro and the phase of a copy.
public sealed record MacroPress(string? Row = null, string? Args = null, bool Confirms = false, string? Name = null, string? Why = null, CopyQuestion? Copy = null);

public sealed class SolveMacros
{
    public const int PageSize = 50;
    public const string OpenRow = "macro.base.open", SelectRow = "macro.select", AddRow = "macro.add", PhaseRow = "operation.phase.select", EmptyRow = "operation.phase.edit";
    public const string PhasePrefix = "phase:", EmptyPrefix = "empty:";
    public const string Again = "the shelf is being read again", Shut = "the shelf was closed", NeedsMacro = "choose a macro on the shelf", NoMacro = "the shelf has no such macro",
        NamesUnread = "the names on the shelf are still being read", NoPhase = "choose the way there, the act or the way back", NeedsPhase = "choose on the shelf which steps to save",
        Empty = "this part of the steps is empty", NoDraft = "there are no steps yet", NotAsked = "look at the question again", DraftMoved = "the steps changed; look at what would be saved again",
        WentOn = "the solve went on; choose again in the History what to save",
        BadWord = "That text is not a word; select a word such as word[+1, +8, -1]", NoWordTurns = "There are no turns to save";
    private const int Generators = 1200, WordShown = 12;
    private static readonly string[] Phases = { "Prepare", "Core", "Cleanup" };
    private static readonly Regex Versioned = new(@"\Amacro:([0-9]{1,18}):(.+)\z", RegexOptions.CultureInvariant | RegexOptions.Singleline),
        Saves = new(@"\A(phase:(?:Prepare|Core|Cleanup)|entries:[0-9]{1,18}-[0-9]{1,18}|rec:[^:]+|word)(?::([0-9]{1,18}):(.*))?\z", RegexOptions.CultureInvariant | RegexOptions.Singleline);

    // The question whether to replace a macro takes the place of the button that raised it. So it takes no press until this many
    // milliseconds after it was drawn, or after the last press that came too early: longer than any double click of Windows.
    public const long Deliberate = 1000;
    // How often the library is read again while the host works out what a macro moves.
    public const long Pace = 400;
    private readonly Func<long> clock;

    public SolveMacros(int limit = PageSize, Func<long>? clock = null) => (List, this.clock) = (new SolveMacroList(limit), clock ?? (() => Environment.TickCount64));

    public SolveMacroList List { get; }
    public SolveOne<SolveChoice> Chosen { get; } = new(SolveRequests.Selected);
    public SolveOne<SolvePhases> Draft { get; } = new(SolveRequests.Phases);
    public MacroBlocks Blocks { get; } = new();
    public SolveRecordings Recordings { get; } = new();
    public SolveMoment? Present { get; private set; }
    // The phase that a macro is added to: the window's own choice.
    public string Active { get; private set; } = "Core";
    public string Filter { get; private set; } = "";
    public MacroNaming? Asked { get; private set; }
    // Why the last press was not carried out, until the solve changes or the next press.
    public string? Refused { get; private set; }
    // Whether the dock is in sight: only then something is read.
    private bool watched;
    // Whether somebody was told that something is still read, such as a control that was drawn off for it.
    private bool early;
    // Whether another panel shows the name of a macro: the library is then read for its tile, also with the dock out of sight.
    // asked: when a macro whose effect is still worked out was last looked for.
    private bool names; private long asked;
    // Whether an export asked for a macro that is not read, with the dock out of sight: it is then read once.
    private bool needed;
    // The row that came while the dock was out of sight, with the steps that it may still wait and what carries it out: null, or
    // why it does not run.
    private (string Row, string? Argument, Action<string?> Then, int Left)? held;
    public const int Patience = 240;
    private readonly List<string> marked = new();
    // Whether the shelf is in sight or a new macro is looked for: the library is then read to its last name.
    public bool Whole { get; set; }
    private (SolveLibraryPage? Page, string Filter, IReadOnlyList<SolveMacro> Rows) matched = (null, "", Array.Empty<SolveMacro>());
    public event Action? Changed;
    // The whole library is read, and another panel had asked for a macro of it.
    public event Action? Told;

    // The macro of a record, for its tile beside its name in another panel; null while it is not read.
    public SolveMacro? Macro(string record) { names = true; return List.Shown?.Macros.FirstOrDefault(macro => macro.Record == record); }

    // The library's rows whose name has what the solver typed, in the library's order.
    public IReadOnlyList<SolveMacro> Rows
    {
        get
        {
            if (!ReferenceEquals(matched.Page, List.Shown) || matched.Filter != Filter)
            {
                IReadOnlyList<SolveMacro> all = List.Shown?.Macros ?? Array.Empty<SolveMacro>();
                matched = (List.Shown, Filter, Filter.Length == 0 ? all : all.Where(macro => macro.Name.Contains(Filter, StringComparison.OrdinalIgnoreCase)).ToArray());
            }
            return matched.Rows;
        }
    }

    public SolveMacro? Lifted(string argument) => List.Shown?.Macros.FirstOrDefault(macro => Of(macro) == argument);
    public static string Of(SolveMacro macro) => $"{LibraryModel.PreviewArgument}{SolveMacroWords.Number(macro.Version)}:{macro.Name}";
    public bool IsChosen(SolveMacro macro) => Chosen.Shown?.Macro is { } chosen && (chosen.Record, chosen.Version) == (macro.Record, macro.Version);

    // Whether a row with this argument is the library's: a preview is of one macro alone, and an edit of a phase only empties it.
    public static bool Handles(string row, string? argument) => row is OpenRow or SelectRow or AddRow or PhaseRow or LibraryModel.SaveRow
        || SolveRecordings.Handles(row, argument)
        || argument?.Split(':') is [var kind, _, ..] && (row, kind) is (PreviewWords.BuildRow, "macro") or (MacroTiles.Row, "tile") or (EmptyRow, "empty" or "block") or (MacroBlocks.CopyRow, "macro" or "over");
    public static bool OfBlock(string? argument) => argument?.StartsWith(MacroBlocks.Prefix, StringComparison.Ordinal) == true;

    // ----- the solve -----

    // What the library and the draft are of. A turn changes neither, so the rows go on standing after it.
    private static object Library(SolveMoment at) => (at.Opening, at.Session, at.Epoch, at.Identity, at.Mode, at.Workspace);

    // Each receipt. Another opening leaves nothing of the one before it.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = Present, now = receipt.Moment;
        // The entries that a question names are of the history as it stood then.
        bool other = now?.Opening != was?.Opening, went = !other && Asked is { Phase: null, DraftDigest: null } && Asked.Key.StartsWith("entries:", StringComparison.Ordinal) && now?.Head != was?.Head,
            jumble = now is { Mode: not "jumble_off" }, dropRecAsk = jumble && Asked?.DraftDigest != null,
            draws = other || went || dropRecAsk || now == null || Refused != null;
        Action<string?>? waited = other ? held?.Then : null;
        if (other) Forget();
        (Present, Refused, Asked) = (now, went ? WentOn : null, went || dropRecAsk ? null : Asked);
        Chosen.Due();
        bool recDue = Recordings.Take(receipt, was, now);
        if (now == null)
        {
            var why = new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
            Asked = null; Chosen.Fail(why); Draft.Fail(why); List.Fail(why);
        }
        else if (was == null || !Library(now).Equals(Library(was))) { List.Due(); Draft.Due(); }
        // A commit empties the draft.
        else { List.Moved(); if (recDue || now.Head != was.Head && SolveDraft.Fills(receipt)) Draft.Due(); }
        if (draws || recDue) Safe.Raise(Changed);
        waited?.Invoke(SessionRows.OtherSession);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }

    private void Forget()
    {
        (Present, Asked, Refused, Active, names, needed, held) = (null, null, null, "Core", false, false, null);
        marked.Clear(); List.Forget(); Chosen.Forget(); Draft.Forget(); Blocks.Close(); Recordings.Forget();
    }

    /// <summary>The recording that a close, a new solve or another one would lose, since the engine keeps one only once it has stopped.
    /// The session is asked for it at that moment: nothing reads it while the Library is folded, and only the engine knows what a
    /// recording takes. What was on its way ends inside the first reading, so there may be a second. Where the session does not
    /// answer, the receipts still say that one runs.</summary>
    public (string Name, string Of)? Unstopped(ISolveReader reader)
    {
        for (int tries = 0; tries < 2 && Present is { } present; tries++)
        {
            if (reader.Read(SolveRequests.Phases, present) is SolveTold<SolvePhases> { Value.Recordings: { } now })
            {
                return now.Capturing is { } name ? Recordings.Unstopped(name, now.CapturedSteps) : null;
            }
        }
        return Recordings.Capturing is { } running ? Recordings.Unstopped(running, null) : null;
    }

    public bool IsMarked(string record) => marked.Contains(record);
    public int MarkedCount => marked.Count;
    // The records that the solver marked, in the order of the marks.
    public IReadOnlyList<string> Marked => marked;
    public void ToggleMark(string record) { if (!marked.Remove(record)) marked.Add(record); Safe.Raise(Changed); }
    // The marks of macros that the library, read whole, has no more. Whether there were any.
    internal bool DropMarks() => List.Whole && marked.RemoveAll(record => List.Shown!.Macros.All(macro => macro.Record != record)) > 0;
    public string JumbleWhy() => Draft.Shown?.Prepare.Refusal?.Code == SolveCrossing.NeedsOffCode ? Draft.Shown.Prepare.Refusal.Why : MacroFiles.JumbleOn;

    public (IReadOnlyList<SolveMacro> Macros, string? Why) ExportTargets()
    {
        if (Present == null) return (Array.Empty<SolveMacro>(), SessionRows.NoSession);
        if (Present.Mode != "jumble_off") return (Array.Empty<SolveMacro>(), JumbleWhy());
        if (marked.Count > 0)
        {
            if (!List.Stands) return (Array.Empty<SolveMacro>(), List.Untold?.Why ?? Needed());
            SolveMacro[] found = List.Shown!.Macros.Where(m => marked.Contains(m.Record)).ToArray();
            if (found.Length < marked.Count && !List.Whole) { Needed(); return (Array.Empty<SolveMacro>(), List.Untold?.Why ?? NamesUnread); }
            if (found.Length > 0) return (found, null);
        }
        return !Chosen.Stands ? (Array.Empty<SolveMacro>(), Chosen.Untold?.Why ?? Needed())
            : Chosen.Shown?.Macro is { } chosen ? (new[] { chosen }, null) : (Array.Empty<SolveMacro>(), Chosen.Shown?.Gone?.Why ?? NeedsMacro);
    }

    // Once a frame, after it was drawn: at most one reading, and none while the dock is out of sight (seen), a turn moves or a
    // key is on its way (waits). A row that waited for the reading runs then.
    public void Step(ISolveReader reader, bool seen, bool waits)
    {
        Reads(reader, seen, waits);
        if (held is not var (row, argument, then, left)) return;
        string? why = seen ? Reason(row, argument) : Shut; bool unread = why is Again or NamesUnread;
        if (seen && (waits || unread && left > 0)) { if (!waits) held = (row, argument, then, left - 1); return; }
        held = null;
        // Any other reason is the row's own to say as it runs.
        then(seen && !unread ? null : why);
        Safe.Raise(Changed);
    }

    private void Reads(ISolveReader reader, bool seen, bool waits)
    {
        watched = seen;
        if (!seen && !needed && (!names || !List.Wants(true))) return;
        if (seen && Asked is { Drawn: false } question) Asked = question with { Drawn = true, At = clock() };
        if (waits || Present is not { } present) return;
        if (seen && clock() - asked >= Pace)
        {
            asked = clock();
            if (List.Shown?.Macros.Any(macro => macro.Pending) == true) List.Again();
            if (Chosen.Shown?.Macro?.Pending == true) Chosen.Again();
        }
        bool all = Whole || Filter.Length > 0 || Asked != null || names || held != null || needed && marked.Count > 0;
        if (!Chosen.Wants && !Draft.Wants && !Blocks.Wants && !List.Wants(all)) { needed = false; return; }
        bool changed = Chosen.Wants ? Chosen.Step(reader, present) : Draft.Wants ? Draft.Step(reader, present) && KeepNaming() : Blocks.Wants ? KeepNaming(Blocks.Step(reader, present)) : List.Step(reader, present, all);
        // A press that only came too early was refused for the reading that ends here.
        if (Refused is Again or NamesUnread && !Chosen.Wants && !Draft.Wants && !List.Wants(all)) (Refused, changed) = (null, true);
        // What was off for a reading that is over is drawn again, also where the answer is the one of before.
        if (early && !Chosen.Wants && !Draft.Wants && !List.Wants(all)) (early, changed) = (false, true);
        if (changed) Safe.Raise(Changed);
        if (changed && names && List.Whole && !Chosen.Wants && !Draft.Wants) Safe.Raise(Told);
    }

    // The draft was read again: a question about a phase that is not as it was shown goes, and says so. So do blocks.
    private bool KeepNaming(string? unread = null)
    {
        Refused = unread ?? Refused;
        if (Draft.Stands) Recordings.Follow(Draft.Shown?.Recordings);
        if (Draft.Stands && Blocks.Shown && Blocks.Follow(Phase(Draft.Shown!, Blocks.Phase).Letters) is { } gone) Refused = gone;
        if (Blocks.Asked is { } copy && !(Draft.Stands && Same(Phase(Draft.Shown!, copy.Phase.Phase), copy.Phase))) Blocks.Asked = null;
        if (Asked is { DraftDigest: { } recDigest } recAsked && !Draft.Wants)
        {
            string recName = SolveRecordings.DecodeName(recAsked.Key);
            if (Present?.Mode != "jumble_off" || Recordings.FindDraft(recName)?.Digest != recDigest) (Asked, Refused) = (null, DraftMoved);
            return true;
        }
        if (Asked is not { Phase: { } of } asked || Draft.Wants) return true;
        if (Draft.Shown is { } draft && Phase(draft, of.Phase) is var phase && Same(phase, of)) Asked = asked with { Phase = phase };
        else (Asked, Refused) = (null, DraftMoved);
        return true;
    }

    // A phase that is too long to list cannot be compared, and counts as another one.
    private static bool Same(SolvePhase one, SolvePhase other) => one.Refusal == null && other.Refusal == null && one.Turns == other.Turns
        && one.Letters is { } letters && other.Letters is { } before && letters.SequenceEqual(before);

    public void ReadAgain()
    {
        if (List.Untold != null) List.Due();
        if (Chosen.Untold != null) Chosen.Due();
        if (Draft.Untold != null) Draft.Due();
        Safe.Raise(Changed);
    }

    // The chosen macro, read for a press that is for it. A key that the reading ended makes it due again, and then it is read once more.
    public void ReadChosen(ISolveReader reader)
    {
        bool changed = false;
        for (int tries = 2; tries > 0 && !Chosen.Stands && Present is { } present; tries--) { changed |= Chosen.Step(reader, present); if (!Chosen.Wants) break; }
        if (changed) Safe.Raise(Changed);
    }

    // The solver scrolled: the last row that they see.
    public void Seen(int row) => List.Seen(Filter.Length == 0 ? row + 1 : 0);

    public void SetFilter(string text)
    {
        if (Filter == text.Trim()) return;
        Filter = text.Trim();
        Safe.Raise(Changed);
    }

    public void Activate(string? phase) { Active = phase ?? Phases[(Array.IndexOf(Phases, Active) + 1) % Phases.Length]; Safe.Raise(Changed); }
    public void Stay() { (Asked, Refused, Blocks.Asked) = (null, null, null); Safe.Raise(Changed); }
    public void DiscardRecording(string name) { Recordings.Discard(name); if (Asked?.Key == SolveRecordings.SaveArg(name)) Asked = null; Safe.Raise(Changed); }

    // The solver saves entries of the history: the name question for them, with the args and the number of turns that the host gave.
    public void Name(string args, long letters)
    {
        JsonNode word = JsonNode.Parse(args)!["word"]!; string first = word["history"]!["first"]!.ToJsonString(), last = word["history"]!["last"]!.ToJsonString();
        (Asked, Refused) = (new MacroNaming($"entries:{first}-{last}", word.ToJsonString(), $"{(first == last ? "entry " + first : $"entries {first} to {last}")}, {SolveHistory.Counted(letters, "turn")}", null), null);
        Safe.Raise(Changed);
    }

    // Reads a literal word[+1, +8, -1] or menu[0:1, 57:17] as macro.save's word argument, or gives one sentence why it is not one.
    public static (string? WordJson, string? Display, int Turns, string? Why) ParseWord(string? text)
    {
        string trimmed = (text ?? "").Trim();
        if (trimmed.Length == 0 || !trimmed.EndsWith(']')) return (null, null, 0, BadWord);
        if (trimmed.StartsWith("word", StringComparison.Ordinal))
        {
            string rest = trimmed[4..].TrimStart();
            if (!rest.StartsWith('[')) return (null, null, 0, BadWord);
            string body = rest[1..^1].Trim();
            if (body.Length == 0) return (null, null, 0, NoWordTurns);
            var moves = new List<int>();
            foreach (string part in body.Split(','))
            {
                if (!int.TryParse(part.Trim(), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out int letter) || letter == 0 || Math.Abs(letter) > Generators)
                    return (null, null, 0, BadWord);
                moves.Add(letter);
            }
            string json = $"{{\"recipe\":[{{\"kind\":\"word\",\"moves\":[{string.Join(",", moves.Select(m => m.ToString(CultureInfo.InvariantCulture)))}]}}]}}";
            string shown = "word[" + string.Join(", ", moves.Take(WordShown).Select(m => m.ToString("+0;-0", CultureInfo.InvariantCulture))) + (moves.Count > WordShown ? ", \u2026]" : "]");
            return (json, shown, moves.Count, null);
        }
        if (trimmed.StartsWith("menu", StringComparison.Ordinal))
        {
            string rest = trimmed[4..].TrimStart();
            if (!rest.StartsWith('[')) return (null, null, 0, BadWord);
            string body = rest[1..^1].Trim();
            if (body.Length == 0) return (null, null, 0, NoWordTurns);
            var pairs = new List<(int Cap, int Item)>();
            foreach (string part in body.Split(','))
            {
                string[] both = part.Trim().Split(':');
                if (both.Length != 2
                    || !int.TryParse(both[0].Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out int cap) || cap < 0 || cap >= CapLayout.Caps
                    || !int.TryParse(both[1].Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out int item) || item < 1 || item >= 60)
                    return (null, null, 0, BadWord);
                pairs.Add((cap, item));
            }
            string json = $"{{\"menu\":[{string.Join(",", pairs.Select(p => FormattableString.Invariant($"[{p.Cap},{p.Item}]")))}]}}";
            string shown = "menu[" + string.Join(", ", pairs.Take(WordShown).Select(p => FormattableString.Invariant($"{p.Cap}:{p.Item}"))) + (pairs.Count > WordShown ? ", \u2026]" : "]");
            return (json, shown, pairs.Count, null);
        }
        return (null, null, 0, BadWord);
    }

    // The solver saves a word from the editor or the Console: opens the Library's naming question filled with the word, or returns one sentence.
    public string? NameWord(string? text)
    {
        if (Present == null) return SessionRows.NoSession;
        var (wordJson, display, turns, why) = ParseWord(text);
        if (why != null) return why;
        (Asked, Refused) = (new MacroNaming("word", wordJson!, $"{display} ({SolveHistory.Counted(turns, "turn")})", null), null);
        Safe.Raise(Changed);
        return null;
    }

    // ----- what can be asked -----

    // The row above (-1) or below (1) the chosen one, as the argument of a choice. Where none of the rows is chosen, the first.
    public string? Beside(int by)
    {
        if (Rows.Count == 0) return null;
        int at = Enumerable.Range(0, Rows.Count).FirstOrDefault(i => IsChosen(Rows[i]), -1);
        return Of(Rows[at < 0 ? 0 : Math.Clamp(at + by, 0, Rows.Count - 1)]);
    }

    // The chosen macro while it is among the rows, as an argument: the Enter key adds nothing that the search hides, and not the
    // choice of before while a new one is on its way.
    public string? ChosenRow => Chosen.Stands && Rows.FirstOrDefault(IsChosen) is { } macro ? Of(macro) : null;
    public string? ChosenWhy => ChosenRow != null ? null : Chosen.Stands ? NeedsMacro : Chosen.Untold?.Why ?? NotRead();

    private static SolvePhase Phase(SolvePhases draft, string name) => name switch { "Prepare" => draft.Prepare, "Core" => draft.Core, _ => draft.Cleanup };
    private string NotRead() { early = true; return Again; }
    private string Needed() { needed |= !watched; return NotRead(); }

    // The macro that an argument names: a row by its version and name, a name alone, or, without one, the chosen macro. It is
    // of what stands now, or there is a reason.
    private (SolveMacro? Macro, string? Why) Named(string? argument)
    {
        if (argument == null)
            return !Chosen.Stands ? (null, Chosen.Untold?.Why ?? NotRead()) : (Chosen.Shown!.Macro, Chosen.Shown.Macro != null ? null : Chosen.Shown.Gone?.Why ?? NeedsMacro);
        // The chosen one may stand on a page that is not read.
        if (Chosen.Stands && Chosen.Shown!.Macro is { } chosen && Of(chosen) == argument) return (chosen, null);
        if (!List.Stands) return (null, List.Untold?.Why ?? NotRead());
        Match row = Versioned.Match(argument);
        string name = row.Success ? row.Groups[2].Value : argument;
        SolveMacro? found = List.Shown!.Macros.FirstOrDefault(macro => macro.Name == name);
        if (found == null) return (null, List.Whole ? NoMacro : NamesUnread);
        return row.Success && SolveMacroWords.Number(found.Version) != row.Groups[1].Value ? (null, SolveRequests.Changed) : (found, null);
    }

    private string? NoPhases() => Draft.Stands ? null : Draft.Untold?.Why ?? NotRead();

    // Whether the Library has to open before this row: a choice is seen there, a name and what a copy takes away are asked there, and
    // with the dock out of sight nothing of what a row needs is read.
    public bool Opens(string row, string? argument) => !watched && held == null && row is not (OpenRow or PhaseRow)
        && Reason(row, argument) is var why && (why is Again or NamesUnread || why == null && row is SelectRow or LibraryModel.SaveRow or MacroBlocks.CopyRow);

    // The row runs once, as soon as what it needs is read with the dock in sight: then gets null, or why it does not run. One row
    // waits at a time, and none goes over to another solve.
    public void Hold(string row, string? argument, Action<string?> then)
    {
        if (held != null) then(Again); else held = (row, argument, then, Patience);
    }

    // Why a row cannot run now, in words, or null. That the Library is closed is no reason.
    public string? Why(string row, string? argument) => row is OpenRow or PhaseRow ? Reason(row, argument) : held != null ? NotRead() : Opens(row, argument) ? null : Reason(row, argument);

    private string? Reason(string row, string? argument)
    {
        if (row == OpenRow) return null;
        if (row == PhaseRow) return argument == null || Phases.Contains(argument) ? null : NoPhase;
        if (Present == null) return SessionRows.NoSession;
        if (row is SelectRow or AddRow)
        {
            if (row == SelectRow && argument == null) return NeedsMacro;
            (SolveMacro? macro, string? why) = Named(argument);
            return why ?? (row == AddRow ? macro!.Refusal?.Why : null);
        }
        if (SolveRecordings.Handles(row, argument)) return Recordings.Why(row, argument!, Present, Draft.Stands, Draft.Untold?.Why ?? NotRead());
        if (row == MacroTiles.Row) return MacroTiles.Read(argument!) is var tile && tile.Why != null ? tile.Why : Named(tile.Macro).Why;
        // A macro without a word has nothing to preview; whether this puzzle turns it is the host's to say.
        if (row == PreviewWords.BuildRow) return Named(argument) is var alone && alone.Why != null ? alone.Why : alone.Macro!.Word == null ? alone.Macro.Refusal!.Why : null;
        if (row == MacroBlocks.CopyRow)
        {
            if (argument!.StartsWith(MacroBlocks.Over, StringComparison.Ordinal) && Blocks.Asked?.Argument != argument) return NotAsked;
            (SolveMacro? macro, string? why) = Named(Blocks.Asked?.Argument == argument ? Of(Blocks.Asked.Macro) : argument);
            return why ?? MacroBlocks.WhyNot(macro!) ?? NoPhases();
        }
        if (row == EmptyRow && OfBlock(argument)) return Blocks.Why(argument!) ?? NoPhases();
        Match save = Saves.Match(argument ?? "");
        if (row == LibraryModel.SaveRow && !save.Success) return NeedsPhase;
        string key = save.Groups[1].Value;
        if (row == LibraryModel.SaveRow && key.StartsWith(SolveRecordings.RecPrefix, StringComparison.Ordinal))
        {
            if (Present.Mode != "jumble_off") return SolveRecordings.JumbleOn;
            if (NoPhases() is { } recUnread) return recUnread;
            SolveRecordingDraft? recDraft = Recordings.FindDraft(SolveRecordings.DecodeName(key));
            if (recDraft == null) return SolveRecordings.NoDraft;
            if (!save.Groups[2].Success) return null;
            if (Asked?.Key != key) return NotAsked;
            if (Asked.DraftDigest != recDraft.Digest) return DraftMoved;
            return LibraryModel.NameRuleOf(save.Groups[3].Value) ?? (List.Whole ? null : List.Untold?.Why ?? NamesUnread);
        }
        string? phase = row == EmptyRow ? argument![EmptyPrefix.Length..] : key.StartsWith(PhasePrefix, StringComparison.Ordinal) ? key[PhasePrefix.Length..] : null;
        if (phase != null && (Phases.Contains(phase) ? NoPhases() : NoPhase) is { } unread) return unread;
        SolvePhase? of = phase == null ? null : Phase(Draft.Shown!, phase);
        if (row == EmptyRow) return of!.Parts?.Count == 0 ? Empty : null;
        if (of != null && (of.Refusal != null || of.Turns == 0)) return of.Refusal?.Why ?? Empty;
        if (of != null && !save.Groups[2].Success) return null;
        if (Asked?.Key != key || !save.Groups[2].Success) return NotAsked;
        return LibraryModel.NameRuleOf(save.Groups[3].Value) ?? (List.Whole ? null : List.Untold?.Why ?? NamesUnread);
    }

    // One press. The host is told the version of the row that was pressed, and refuses another one.
    public MacroPress Press(string row, string? argument)
    {
        Refused = null;
        if (Why(row, argument) is { } why) return No(why);
        MacroPress press = row switch
        {
            _ when SolveRecordings.Handles(row, argument) => Recordings.Press(row, argument!),
            SelectRow => new(row, $"{{\"macro\":{Named(argument).Macro!.Reference}}}"),
            AddRow => new(row, $"{{\"macro\":{Named(argument).Macro!.Reference},\"phase\":\"{Active}\"}}"),
            EmptyRow => new(row, $"{{\"phase\":\"{argument![EmptyPrefix.Length..]}\",\"word\":{{\"recipe\":[]}}}}"),
            PreviewWords.BuildRow => new(row, $"{{\"draft\":{{\"macro\":{Named(argument).Macro!.Reference}}}}}"),
            MacroTiles.Row when MacroTiles.Read(argument!) is var tile && Named(tile.Macro).Macro is { } macro =>
                new(row, $"{{\"macro\":{macro.Reference},\"metadata\":{{\"tile\":{tile.Tile},\"note\":{JsonSerializer.Serialize(macro.Note)}}}}}"),
            MacroBlocks.CopyRow => Copy(argument!),
            _ => Save(Saves.Match(argument!)),
        };
        Safe.Raise(Changed);
        return press;
    }

    private MacroPress No(string why) { Refused = why; Safe.Raise(Changed); return new(Why: why); }
    // A press that nothing could carry out, such as Enter where no row is chosen.
    public void Refuse(string why) => No(why);

    // A copy goes into the active phase. What would go for it is asked for first.
    private MacroPress Copy(string argument)
    {
        CopyQuestion? agreed = Blocks.Asked?.Argument == argument ? Blocks.Asked : null; CopyQuestion copy = agreed ?? new(Phase(Draft.Shown!, Active), Named(argument).Macro!, Blocks.Muted, clock());
        if (agreed == null && Blocks.JustOpened(copy.Macro, copy.Phase.Phase, clock(), Deliberate)) return new();
        if (agreed != null && clock() - agreed.At < Deliberate) return new(Why: Refused = NotAsked);
        Blocks.Asked = agreed != null || copy is { Empty: true, Muted: 0 } ? null : copy;
        return Blocks.Asked != null ? new() : new(MacroBlocks.CopyRow, $"{{\"macro\":{copy.Macro.Reference},\"phase\":\"{copy.Phase.Phase}\"}}", Copy: copy);
    }

    // A press on a block, which is more than one row (MacroBlocks.Change). Why it was not carried out, or null.
    public string? Change(string argument, Func<string, string, SentCall> send, Func<HostPreview?> preview)
    {
        string? why = Why(EmptyRow, argument) ?? Blocks.Change(argument, send, preview); Refused = RowWords.Plain(why); Safe.Raise(Changed); return why;
    }

    // A copy opens: a preview from before, of this macro alone or of another, is not of the blocks on the screen, and goes.
    public void Copied(Func<string, string, SentCall> send, Func<HostPreview?> preview)
    {
        if (Blocks.Wants && RowWords.Plain(MacroBlocks.Drop((row, args) => SolveHistory.NotRun(send(row, args)), preview)) is { } why) { Refused = why; Safe.Raise(Changed); }
    }

    // The first press asks for the name; the next one, with a name, saves. A name that a macro has asks once more, and says so.
    private MacroPress Save(Match save)
    {
        if (!save.Groups[2].Success)
        {
            string key = save.Groups[1].Value;
            if (key.StartsWith(SolveRecordings.RecPrefix, StringComparison.Ordinal))
            {
                string recName = SolveRecordings.DecodeName(key); SolveRecordingDraft draft = Recordings.FindDraft(recName)!;
                Asked = new(key, $"{{\"record\":{JsonSerializer.Serialize(draft.Record)}}}", $"recording {recName}, {SolveHistory.Counted(draft.Turns, "turn")}", null, DraftDigest: draft.Digest);
                return new();
            }
            SolvePhase of = Phase(Draft.Shown!, key[PhasePrefix.Length..]); Asked = new($"{PhasePrefix}{of.Phase}", $"{{\"record\":{JsonSerializer.Serialize(of.Record)}}}", SolveMacroWords.Whole(of), of); return new();
        }
        string name = save.Groups[3].Value; MacroNaming asked = Asked!;
        SolveMacro? stands = List.Shown!.Macros.FirstOrDefault(macro => macro.Name == name);
        bool agreed = stands == null ? asked.Stands == null || asked.Stands.Name != name : asked.Drawn && asked.Stands?.Record == stands.Record && asked.Stands.Version == stands.Version && SolveMacroWords.Number(stands.Version) == save.Groups[2].Value;
        if (!agreed) { Asked = asked with { Name = name, Stands = stands, Drawn = false }; return new(); }
        if (!asked.Drawn) return new(Why: Refused = NotAsked);
        if (stands != null && clock() - asked.At < Deliberate) { Asked = asked with { At = clock() }; return new(Why: Refused = NotAsked); }
        return new(LibraryModel.SaveRow, $"{{\"word\":{asked.Word},\"name\":{JsonSerializer.Serialize(name)},\"confirm\":true}}", true, name);
    }

    // What became of the call that a press sent, in words for the status line, or null. A macro counts as saved only by the
    // receipt that says so; until then the question and the name stay.
    public string? Sent(MacroPress press, SentCall sent)
    {
        bool saves = press.Row == LibraryModel.SaveRow;
        if (saves && sent.Receipt?.Outcome == CommandOutcome.Committed) { Asked = null; Safe.Raise(Changed); return SolveMacroWords.Saved(press.Name!); }
        if (press.Copy is { } copy && sent.Receipt?.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect) { Blocks.Begin(copy.Macro, copy.Phase.Phase, clock()); Safe.Raise(Changed); }
        string? why = RecordingCall.Is(press.Row ?? "") ? SolveRecordings.PlainRefusal(sent.Receipt, SolveHistory.NotRun(sent))
            : SolveHistory.NotRun(sent) ?? (saves && sent.Receipt?.Outcome == CommandOutcome.NoEffect ? SessionFeed.OutcomeUnknown : null);
        if (RecordingCall.Is(press.Row ?? "") && why != null && Asked?.DraftDigest != null) Asked = null;
        if (RowWords.Plain(why) is { } words) No(words);
        return null;
    }

    // The menu of a row: only what works now.
    public IReadOnlyList<RadialEntry> Menu(string argument) => new RadialEntry[]
    {
        new(SelectRow, argument, "Choose"), new(AddRow, argument, "Add to " + SolveMacroWords.Part(Active)), new(PreviewWords.BuildRow, argument, "Preview this macro alone"),
    }.Where(entry => Why(entry.Command, entry.Argument) == null).ToArray();
}

public static class SolveMacroWords
{
    public const string NoSolve = "No session is open", Reading = "Reading the shelf", None = "No macro yet", NoMatch = "No macro has that in its name", Searching = "Still reading the shelf", NoMatchSoFar = "No macro read so far has that in its name",
        ReadAgain = "Read again", Stay = "Stay", NoneChosen = "No macro chosen",
        Tile = "Tile", Copy = "Copy"; // On the presses of the narrow dock.
    public static string Failed(SolveRefusal why) => "The library cannot be read: " + why.Why;
    public static string RestFailed(SolveRefusal why) => "The rest of the shelf cannot be read: " + why.Why;
    public static string ChosenFailed(SolveRefusal why) => "The chosen macro cannot be read: " + why.Why;
    public static string DraftFailed(SolveRefusal why) => "The steps cannot be read: " + why.Why;
    public static string Saved(string name) => $"Saved {name} on the shelf";
    public static string Goes(string phase) => $"Macros are added to {Part(phase)}";
    // P7.47: how the window calls a part of the steps. The three names of the record stand in no text.
    public static string Part(string? phase) => phase switch { "Prepare" => "the way there", "Core" => "the act", "Cleanup" => "the way back", _ => "the steps" };
    public static string Parted(string phase) => "The" + Part(phase)[3..];
    public static string Number(long n) => n.ToString(CultureInfo.InvariantCulture);
    private static string Turns(long n) => SolveHistory.Counted(n, "turn");

    // Why there is no row, or null while there are some.
    public static string? Nothing(SolveMacros macros) => macros.Rows.Count > 0 ? null : macros.Present == null && macros.List.Untold == null ? NoSolve
        : macros.List.Shown is not { } page ? macros.List.Untold is { } why ? Failed(why) : Reading
        : macros.Filter.Length > 0 && page.Macros.Count > 0 ? page.Next == null ? NoMatch : macros.List.Untold != null ? NoMatchSoFar : Searching : None;

    // The records of the macros that a phase names, each once.
    public static IReadOnlyList<string> Names(SolvePhase phase) => (phase.Parts ?? Array.Empty<SolvePart>()).Select(part => part.Record).OfType<string>().Distinct().ToArray();

    // How many pieces of each orbit all its turns together carry elsewhere, -1 for the centres, or null where it is not known.
    // The host lists what moves, so an orbit that it leaves out stays.
    public static IReadOnlyDictionary<int, int>? Moved(SolveMacro macro)
    {
        if (macro.Effect == null) return null;
        var moved = Enumerable.Range(-1, OrbitAtlas.Count + 1).ToDictionary(orbit => orbit, _ => 0);
        foreach (int[] row in JsonSerializer.Deserialize<int[][]>(macro.Effect)!) moved[row[0]] = row[1];
        return moved;
    }

    public static string Effect(SolveMacro macro) => Moved(macro) is not { } moved ? macro.Pending ? "What it moves is still worked out" : "What it moves is not known"
        : $"Moves pieces of {Number(moved.Count(one => one is { Key: >= 0, Value: > 0 }))} of the {Number(OrbitAtlas.Count)} orbits{(moved[-1] > 0 ? " and " + SolveHistory.Counted(moved[-1], "centre") : "")}; no certificate";

    // The name of a macro in its record.
    internal static string Named(string record) => record.Split('/', 2)[^1];
    internal static string Variant(SolveVariant of) => of.Way switch
    {
        VariantWay.Inverse => "the inverse of " + Named(of.Record), VariantWay.Rotation => $"{Named(of.Record)} under rotation {Number(of.Rotation)}",
        VariantWay.Reference => Named(of.Record) + " after a reference word", _ => MacroFiles.UnknownSource,
    };

    private static string? Origin(SolveMacroOrigin? of)
    {
        if (of == null) return null;
        string? imp = MacroFiles.ImportLabel(of.Import);
        string? kind = of.Kind switch
        {
            "" => null, "program" => "made by a program", "phase" => "from " + Part(of.Phase), "kept" => "from a kept word",
            "history" => of.First == of.Last ? $"from entry {Number(of.First ?? 0)} of the history" : $"from entries {Number(of.First ?? 0)} to {Number(of.Last ?? 0)} of the history",
            // The entry is one of another solve, which came along into the practice copy: no number, since here it would name another step.
            "solve_history" => "from the history of the solve",
            "typed" or "recorded" or "imported" => of.Kind, "variant" when of.Variant != null => null, _ => MacroFiles.UnknownSource,
        };
        return string.Join(" \u00b7 ", new[] { kind, of.Variant is { } made ? Variant(made) : null, imp == null || (of.Kind == "imported" && imp == "imported") ? null : imp,
            of.Program && of.Kind != "program" ? "a program had a part in it" : null, of.ReadState ? "read the state" : null, of.Ways > 0 ? $"with {SolveHistory.Counted(of.Ways, "way")} of the program's table" : null }.Where(part => part != null));
    }

    // A macro as the host gives it: where it is from, its length, when it was saved, its version, why the draft does not take it,
    // and the phases that hold it.
    public static string Detail(SolveMacro macro, SolvePhases? draft, TimeZoneInfo? zone = null)
    {
        string[] held = draft == null ? Array.Empty<string>() : new[] { draft.Prepare, draft.Core, draft.Cleanup }
            .Where(phase => phase.Parts?.Any(part => part.Record == macro.Record && part.Version == macro.Version) == true).Select(phase => Part(phase.Phase)).ToArray();
        return string.Join(" \u00b7 ", new[]
        {
            Origin(macro.Origin), macro.Word == null ? null : Turns(macro.Word.Length) + (macro.Word.Alphabet == "menu" ? " of the Jumble menu" : ""),
            SolveHistoryWords.Time(macro.Saved, zone ?? TimeZoneInfo.Local) is { } time ? "saved " + time : null, "version " + Number(macro.Version),
            held.Length == 0 ? null : "in the steps: " + string.Join(", ", held), macro.Refusal?.Why,
        }.Where(part => part != null));
    }

    // A phase with its length, as a question names it.
    public static string Whole(SolvePhase phase) => $"{Part(phase.Phase)}, {(phase.Turns is { } turns ? Turns(turns) : "length not known")}";

    // What a phase holds, part by part, or why it gives no word.
    public static string Holds(SolvePhase phase)
    {
        if (phase.Refusal is { } why) return why.Why;
        if (phase.Turns == 0 && phase.Parts?.Count == 0) return "empty";
        string turns = Turns(phase.Turns ?? 0);
        return phase.Parts == null ? turns : turns + ": " + string.Join(" + ", phase.Parts.Select(part =>
            part.Letters is { } letters ? Turns(letters.Count) : $"{part.Record!.Split('/', 2)[^1]}, version {Number(part.Version ?? 0)}{(part.Inverse ? ", inverted" : "")}"));
    }
}
