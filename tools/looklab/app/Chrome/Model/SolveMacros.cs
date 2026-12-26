using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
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
    public bool Stands => Shown != null && !Wants;
    internal bool Wants { get; private set; } = true;

    internal void Due() => Wants = true;
    internal void Forget() => (Shown, Untold, Wants) = (null, null, true);
    internal void Fail(SolveRefusal why) => (Shown, Untold, Wants) = (null, why, false);

    // Asks the host. Whether there is something else to show. What changed under the reading leaves its answer.
    internal bool Step(ISolveReader reader, SolveMoment present)
    {
        Wants = false;
        SolveAnswer<T> answer = reader.Read(request, present);
        if (Wants) return false;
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

// The window asks for a name before it saves a phase. Phase: what is saved, as it is shown. Stands: the macro that has the
// name already, once the solver is told of it. Drawn: a frame has shown it; a press before that agrees to nothing. At: when it
// was drawn, or pressed too early (SolveMacros.Deliberate).
public sealed record MacroNaming(SolvePhase Phase, string Name = "", SolveMacro? Stands = null, bool Drawn = false, long At = 0)
{
    // The question for the name that stands in the field: another name than the macro's replaces nothing.
    public MacroNaming For(string typed) => Stands == null || Stands.Name == typed.Trim() ? this : this with { Stands = null };
    public string Text => Stands == null ? $"Save {SolveMacroWords.Whole(Phase)}, as a macro"
        : $"The library has {Stands.Name}, version {SolveMacroWords.Number(Stands.Version)}. Save {SolveMacroWords.Whole(Phase)}, as its next version?";
    public string Yes => Stands == null ? "Save" : "Save next version";
    // The argument of the press names the phase, the version that the solver agreed to replace, and the name that is typed.
    public string Argument(string typed) => $"{SolveMacros.PhasePrefix}{Phase.Phase}:{(For(typed).Stands is { } stands ? SolveMacroWords.Number(stands.Version) : "0")}:{typed.Trim()}";
}

// What a press came to: a row to send with exactly these args, a refusal, or, with neither, a question (SolveMacros.Asked).
// Name: the name that a save is under.
public sealed record MacroPress(string? Row = null, string? Args = null, bool Confirms = false, string? Name = null, string? Why = null);

public sealed class SolveMacros
{
    public const int PageSize = 50;
    public const string OpenRow = "macro.base.open", SelectRow = "macro.select", AddRow = "macro.add", PhaseRow = "operation.phase.select", EmptyRow = "operation.phase.edit";
    public const string PhasePrefix = "phase:", EmptyPrefix = "empty:";
    public const string Again = "the library is being read again", Closed = "open the Library first", NeedsMacro = "choose a macro in the Library", NoMacro = "the library has no such macro",
        NamesUnread = "the names in the library are still being read", NoPhase = "choose Prepare, Core or Cleanup", NeedsPhase = "choose in the Library which phase to save",
        Empty = "this phase is empty", NoDraft = "the draft is empty", NotAsked = "look at the question again", DraftMoved = "the draft changed; look at what would be saved again";
    private static readonly string[] Phases = { "Prepare", "Core", "Cleanup" };
    private static readonly Regex Versioned = new(@"\Amacro:([0-9]{1,18}):(.+)\z", RegexOptions.CultureInvariant | RegexOptions.Singleline),
        Saves = new(@"\Aphase:(Prepare|Core|Cleanup)(?::([0-9]{1,18}):(.*))?\z", RegexOptions.CultureInvariant | RegexOptions.Singleline);

    // The question whether to replace a macro takes the place of the button that raised it. So it takes no press until this many
    // milliseconds after it was drawn, or after the last press that came too early: longer than any double click of Windows.
    public const long Deliberate = 1000;
    private readonly Func<long> clock;

    public SolveMacros(int limit = PageSize, Func<long>? clock = null) => (List, this.clock) = (new SolveMacroList(limit), clock ?? (() => Environment.TickCount64));

    public SolveMacroList List { get; }
    public SolveOne<SolveChoice> Chosen { get; } = new(SolveRequests.Selected);
    public SolveOne<SolvePhases> Draft { get; } = new(SolveRequests.Phases);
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
    private (SolveLibraryPage? Page, string Filter, IReadOnlyList<SolveMacro> Rows) matched = (null, "", Array.Empty<SolveMacro>());
    public event Action? Changed;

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

    public static string Of(SolveMacro macro) => $"{LibraryModel.PreviewArgument}{SolveMacroWords.Number(macro.Version)}:{macro.Name}";
    public bool IsChosen(SolveMacro macro) => Chosen.Shown?.Macro is { } chosen && (chosen.Record, chosen.Version) == (macro.Record, macro.Version);

    // Whether a row with this argument is the library's: a preview of the draft has none, and an edit of a phase only empties it.
    public static bool Handles(string row, string? argument) => row is OpenRow or SelectRow or AddRow or PhaseRow or LibraryModel.SaveRow
        || row == PreviewWords.BuildRow && argument == null || row == EmptyRow && argument?.StartsWith(EmptyPrefix, StringComparison.Ordinal) == true;

    // ----- the solve -----

    // What the library and the draft are of. A turn changes neither, so the rows go on standing after it.
    private static object Library(SolveMoment at) => (at.Opening, at.Session, at.Epoch, at.Identity, at.Mode, at.Workspace);

    // Each receipt. Another opening leaves nothing of the one before it.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = Present, now = receipt.Moment;
        bool other = now?.Opening != was?.Opening, draws = other || now == null || Refused != null;
        if (other) Forget();
        (Present, Refused) = (now, null);
        Chosen.Due();
        if (now == null)
        {
            var why = new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable);
            Asked = null; Chosen.Fail(why); Draft.Fail(why); List.Fail(why);
        }
        else if (was == null || !Library(now).Equals(Library(was))) { List.Due(); Draft.Due(); }
        else List.Moved();
        if (draws) Safe.Raise(Changed);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }

    private void Forget()
    {
        (Present, Asked, Refused, Active) = (null, null, null, "Core");
        List.Forget(); Chosen.Forget(); Draft.Forget();
    }

    // Once a frame, after it was drawn: at most one reading, and none while the dock is out of sight (seen), a turn moves or a
    // key is on its way (waits).
    public void Step(ISolveReader reader, bool seen, bool waits)
    {
        watched = seen;
        if (!seen) return;
        if (Asked is { Drawn: false } asked) Asked = asked with { Drawn = true, At = clock() };
        if (waits || Present is not { } present) return;
        bool all = Filter.Length > 0 || Asked != null;
        if (!Chosen.Wants && !Draft.Wants && !List.Wants(all)) return;
        bool changed = Chosen.Wants ? Chosen.Step(reader, present) : Draft.Wants ? Draft.Step(reader, present) && KeepNaming() : List.Step(reader, present, all);
        // A press that only came too early was refused for the reading that ends here.
        if (Refused is Again or NamesUnread && !Chosen.Wants && !Draft.Wants && !List.Wants(all)) (Refused, changed) = (null, true);
        // What was off for a reading that is over is drawn again, also where the answer is the one of before.
        if (early && !Chosen.Wants && !Draft.Wants && !List.Wants(all)) (early, changed) = (false, true);
        if (changed) Safe.Raise(Changed);
    }

    // The draft was read again: a question about a phase that is not as it was shown goes, and says so.
    private bool KeepNaming()
    {
        if (Asked is not { } asked || Draft.Wants) return true;
        if (Draft.Shown is { } draft && Phase(draft, asked.Phase.Phase) is var phase && Same(phase, asked.Phase)) Asked = asked with { Phase = phase };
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

    // The solver scrolled: the last row that they see.
    public void Seen(int row) => List.Seen(Filter.Length == 0 ? row + 1 : 0);

    public void SetFilter(string text)
    {
        if (Filter == text.Trim()) return;
        Filter = text.Trim();
        Safe.Raise(Changed);
    }

    public void Activate(string? phase) { Active = phase ?? Phases[(Array.IndexOf(Phases, Active) + 1) % Phases.Length]; Safe.Raise(Changed); }
    public void Stay() { (Asked, Refused) = (null, null); Safe.Raise(Changed); }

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
    private string NotRead() { early = true; return watched ? Again : Closed; }

    // The macro that an argument names: a row by its version and name, a name alone, or, without one, the chosen macro. It is
    // of what stands now, or there is a reason.
    private (SolveMacro? Macro, string? Why) Named(string? argument)
    {
        if (argument == null)
            return !Chosen.Stands ? (null, Chosen.Untold?.Why ?? NotRead()) : (Chosen.Shown!.Macro, Chosen.Shown.Macro != null ? null : Chosen.Shown.Gone?.Why ?? NeedsMacro);
        if (!List.Stands) return (null, List.Untold?.Why ?? NotRead());
        Match row = Versioned.Match(argument);
        string name = row.Success ? row.Groups[2].Value : argument;
        SolveMacro? found = List.Shown!.Macros.FirstOrDefault(macro => macro.Name == name);
        if (found == null) return (null, List.Whole ? NoMacro : NamesUnread);
        return row.Success && SolveMacroWords.Number(found.Version) != row.Groups[1].Value ? (null, SolveRequests.Changed) : (found, null);
    }

    // Why a row cannot run now, in words, or null.
    public string? Why(string row, string? argument)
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
        // The draft without its dock in sight is previewed as the host has it: the solver then sees the preview, not these rows.
        if (row == PreviewWords.BuildRow && !watched) return null;
        Match save = Saves.Match(argument ?? "");
        if (row == LibraryModel.SaveRow && !save.Success) return NeedsPhase;
        string? phase = row == EmptyRow ? argument![EmptyPrefix.Length..] : save.Success ? save.Groups[1].Value : null;
        if (row == EmptyRow && !Phases.Contains(phase)) return NoPhase;
        if (!Draft.Stands) return Draft.Untold?.Why ?? NotRead();
        SolvePhases draft = Draft.Shown!;
        if (phase == null)
        {
            SolvePhase[] all = { draft.Prepare, draft.Core, draft.Cleanup };
            return all.FirstOrDefault(one => one.Refusal != null) is { } bad ? $"{bad.Phase}: {bad.Refusal!.Why}" : all.All(one => one.Turns == 0) ? NoDraft : null;
        }
        SolvePhase of = Phase(draft, phase);
        if (row == EmptyRow) return of.Parts?.Count == 0 ? Empty : null;
        if (of.Refusal != null || of.Turns == 0) return of.Refusal?.Why ?? Empty;
        if (!save.Groups[2].Success) return null;
        if (Asked == null || Asked.Phase.Phase != phase) return NotAsked;
        return LibraryModel.NameRuleOf(save.Groups[3].Value) ?? (List.Whole ? null : List.Untold?.Why ?? NamesUnread);
    }

    // One press. The host is told the version of the row that was pressed, and refuses another one.
    public MacroPress Press(string row, string? argument)
    {
        Refused = null;
        if (Why(row, argument) is { } why) return No(why);
        MacroPress press = row switch
        {
            SelectRow => new(row, $"{{\"macro\":{Named(argument).Macro!.Reference}}}"),
            AddRow => new(row, $"{{\"macro\":{Named(argument).Macro!.Reference},\"phase\":\"{Active}\"}}"),
            EmptyRow => new(row, $"{{\"phase\":\"{argument![EmptyPrefix.Length..]}\",\"word\":{{\"recipe\":[]}}}}"),
            PreviewWords.BuildRow => new(row, "{\"draft\":{\"record\":\"solving/draft\"}}"),
            _ => Save(Saves.Match(argument!)),
        };
        Safe.Raise(Changed);
        return press;
    }

    private MacroPress No(string why) { Refused = why; Safe.Raise(Changed); return new(Why: why); }
    // A press that nothing could carry out, such as Enter where no row is chosen.
    public void Refuse(string why) => No(why);

    // The first press asks for the name; the next one, with a name, saves. A name that a macro has asks once more, and says so.
    private MacroPress Save(Match save)
    {
        if (!save.Groups[2].Success) { Asked = new MacroNaming(Phase(Draft.Shown!, save.Groups[1].Value)); return new(); }
        string name = save.Groups[3].Value; MacroNaming asked = Asked!;
        SolveMacro? stands = List.Shown!.Macros.FirstOrDefault(macro => macro.Name == name);
        bool agreed = stands == null ? asked.Stands == null || asked.Stands.Name != name : asked.Drawn && asked.Stands == stands && SolveMacroWords.Number(stands.Version) == save.Groups[2].Value;
        if (!agreed) { Asked = asked with { Name = name, Stands = stands, Drawn = false }; return new(); }
        if (!asked.Drawn) return new(Why: Refused = NotAsked);
        if (stands != null && clock() - asked.At < Deliberate) { Asked = asked with { At = clock() }; return new(Why: Refused = NotAsked); }
        return new(LibraryModel.SaveRow, $"{{\"word\":{{\"record\":{JsonSerializer.Serialize(asked.Phase.Record)}}},\"name\":{JsonSerializer.Serialize(name)},\"confirm\":true}}", true, name);
    }

    // What became of the call that a press sent, in words for the status line, or null. A macro counts as saved only by the
    // receipt that says so; until then the question and the name stay.
    public string? Sent(MacroPress press, SentCall sent)
    {
        bool saves = press.Row == LibraryModel.SaveRow;
        if (saves && sent.Receipt?.Outcome == CommandOutcome.Committed) { Asked = null; Safe.Raise(Changed); return SolveMacroWords.Saved(press.Name!); }
        string? why = SolveHistory.NotRun(sent) ?? (saves && sent.Receipt?.Outcome == CommandOutcome.NoEffect ? SessionFeed.OutcomeUnknown : null);
        if (RowWords.Plain(why) is { } words) No(words);
        return null;
    }

    // The menu of a row: only what works now.
    public IReadOnlyList<RadialEntry> Menu(string argument) => new RadialEntry[]
    {
        new(SelectRow, argument, "Choose"), new(AddRow, argument, "Add to " + Active), new(PreviewWords.BuildRow, null, "Preview the draft"),
    }.Where(entry => Why(entry.Command, entry.Argument) == null).ToArray();
}

public static class SolveMacroWords
{
    public const string NoSolve = "No session is open", Reading = "Reading the library", None = "No macro yet", NoMatch = "No macro has that in its name", Searching = "Still reading the library", NoMatchSoFar = "No macro read so far has that in its name",
        ReadAgain = "Read again", Stay = "Stay", NoneChosen = "No macro chosen", Unknown = "Not known here: what it moves, where it came from, when it was saved", ReadingDraft = "Reading the draft";
    public static string Failed(SolveRefusal why) => "The library cannot be read: " + why.Why;
    public static string RestFailed(SolveRefusal why) => "The rest of the library cannot be read: " + why.Why;
    public static string ChosenFailed(SolveRefusal why) => "The chosen macro cannot be read: " + why.Why;
    public static string DraftFailed(SolveRefusal why) => "The draft cannot be read: " + why.Why;
    public static string Saved(string name) => $"Saved {name} in the library";
    public static string Goes(string phase) => $"Macros are added to {phase}";
    public static string Number(long n) => n.ToString(CultureInfo.InvariantCulture);
    private static string Turns(long n) => SolveHistory.Counted(n, "turn");

    // Why there is no row, or null while there are some.
    public static string? Nothing(SolveMacros macros) => macros.Rows.Count > 0 ? null : macros.Present == null && macros.List.Untold == null ? NoSolve
        : macros.List.Shown is not { } page ? macros.List.Untold is { } why ? Failed(why) : Reading
        : macros.Filter.Length > 0 && page.Macros.Count > 0 ? page.Next == null ? NoMatch : macros.List.Untold != null ? NoMatchSoFar : Searching : None;

    // A macro as the host gives it: its version, its length, why the draft does not take it, and the phases that hold it.
    public static string Detail(SolveMacro macro, SolvePhases? draft)
    {
        string[] held = draft == null ? Array.Empty<string>() : new[] { draft.Prepare, draft.Core, draft.Cleanup }
            .Where(phase => phase.Parts?.Any(part => part.Record == macro.Record && part.Version == macro.Version) == true).Select(phase => phase.Phase).ToArray();
        return string.Join(" \u00b7 ", new[]
        {
            "version " + Number(macro.Version), macro.Word == null ? null : Turns(macro.Word.Length) + (macro.Word.Alphabet == "menu" ? " of the Jumble menu" : ""),
            held.Length == 0 ? null : "in the draft: " + string.Join(", ", held), macro.Refusal?.Why,
        }.Where(part => part != null));
    }

    // A phase with its length, as a question names it.
    public static string Whole(SolvePhase phase) => $"{phase.Phase}, {(phase.Turns is { } turns ? Turns(turns) : "length not known")}";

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
