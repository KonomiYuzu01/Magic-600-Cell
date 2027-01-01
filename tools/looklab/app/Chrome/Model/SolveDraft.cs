using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Linq;
using System.Security.Cryptography;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 7: the draft of the open solve, its three phases and where the turns go. The sample and the open solve each
// give a source for the one draft line (DraftLine). This file draws nothing and calls no host.

// One phase as the line shows it. Counts and Holds are the host's, or say that they are not known; Refusal is why the last
// press at this phase did nothing; Typed says that its field has a word that is not entered.
public sealed record DraftPhaseView(string Name, bool Active, bool Open, string Counts, string Holds, string? Refusal, bool Typed, bool Filled, IReadOnlyList<string> Macros);

// A question or an offer in one line: its words, and what each button sends.
public sealed record DraftOffer(string Words, string Yes, string Row, string Argument, string? No = null, string? NoArgument = null);

// The whole line: Off is why it is off; Drafts whether the next turn goes to the draft, null where that is not known; Note how
// the phases stand where they are not as of now; Undo what the next undo takes back; NoPreview why the phases as they stand here
// cannot be previewed.
public sealed record DraftView(string? Off, bool? Drafts, string? Active, string? Note, IReadOnlyList<DraftPhaseView> Phases,
    (CheckMode Mode, CheckResult Net, CheckResult Strict)? Check, string? Undo, DraftOffer? Offer, string? NoPreview = null);

public interface IDraftSource
{
    event Action? Changed;
    // The demo's draft, or null for a live solve, whose line is View.
    OperationDraft? Sample => null;
    DraftView? View => null;
    // What the field of a phase shows, and whether that is the whole text: a long one stands there by its first characters and
    // its length, and is not edited there.
    (string Text, bool Whole) Field(string phase) => ("", true);
    void Type(string phase, string text) { }
    // Whether a way was just put around Core and the phases that it filled are read: true once, for the view that shows them.
    bool Filled() => false;
}

public sealed class SampleDraft(OperationDraft draft) : IDraftSource
{
    public event Action? Changed { add => draft.Changed += value; remove => draft.Changed -= value; }
    public OperationDraft? Sample => draft;
}

public sealed record SolvePolicy(CheckMode Mode);

// What the host checked of one preview, and of which solve. Passed: no locked orbit is moved, under the policy that it names.
public sealed record DraftCheck(ulong Id, CheckMode Mode, bool Passed, long Epoch, string Identity, string Puzzle, long State, long Protection)
{
    // The host's answer for a preview (m6h_preview_result), or null where it is of another one, is out of date or does not read.
    public static DraftCheck? Read(string answer, ulong id) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.GetProperty("stale").GetBoolean()) return null;
        JsonElement value = root.GetProperty("value"), effect = root.GetProperty("effect"), of = value.GetProperty("deps");
        if (value.GetProperty("id").GetUInt64() != id || effect.GetProperty("preview").GetUInt64() != id || Policy(effect) is not { } mode) return null;
        bool passed = value.GetProperty("verdict").GetString() == "clear" && effect.GetProperty("conflicts").GetArrayLength() == 0 && effect.GetProperty("first_refused_prefix").ValueKind == JsonValueKind.Null;
        return new DraftCheck(id, mode, passed, of.GetProperty("epoch").GetInt64(), of.GetProperty("identity").GetString()!, of.GetProperty("mode").GetString()!,
            of.GetProperty("state").GetInt64(), of.GetProperty("protection").GetInt64());
    });

    internal static CheckMode? Policy(JsonElement of, string field = "policy") => of.GetProperty(field).GetString() switch { "net" => CheckMode.Net, "strict" => CheckMode.Strict, _ => null };

    public bool Of(SolveMoment at) => (Epoch, Identity, Puzzle, State, Protection) == (at.Epoch, at.Identity, at.Mode, at.State, at.Protection);
}

// K2 gap package 15: what a check of the draft said (operation.check): the policy, how many turns were checked, the locked orbits that
// it moves, none where it is clear, and the first turn that Strict refuses.
public sealed record DraftVerdict(CheckMode Mode, long Turns, IReadOnlyList<int> Moves, long? First)
{
    // The host's typed result (m6h_job_result), or null where it is out of date, was dropped or does not read.
    public static DraftVerdict? Read(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement, value = root.GetProperty("value"), first = value.GetProperty("first_refused_prefix");
        if (root.GetProperty("stale").GetBoolean() || DraftCheck.Policy(value, "mode") is not { } mode) return null;
        int[] moves = value.GetProperty("conflicts").EnumerateArray().Select(row => row.GetProperty("orbit").GetInt32()).ToArray();
        if (value.GetProperty("verdict").GetString() != (moves.Length == 0 ? "clear" : "moves")) return null;
        return new DraftVerdict(mode, value.GetProperty("letters").GetInt64(), moves, first.ValueKind == JsonValueKind.Null ? null : first.GetInt64());
    });
}

// The shell behind the line. Prepare answers the keys on their way and gives why that failed; Send sends a row for the solver's
// press, confirms: their second one.
public interface IDraftHost : ISolveReader
{
    string? Prepare();
    SentCall Send(string row, string args, bool confirms);
    void Say(string row, string why);
    // On the status line: what was done, which no row was refused for.
    void Tell(string words);
    // Where the next key's turn goes, as the key itself will say it: 1 to 3 for the phase, 4 more while turns go to the draft;
    // 0 where the host does not say.
    int Route();
    // The preview that the host holds or works out, and its answer for one.
    HostPreview? Preview();
    string? Result(ulong preview);
    // The typed result of a check, by the command and the request that asked for it and the digest of its answer.
    string? Checked(string command, string request, string digest);
    // The library adds its macros to this phase. quiet: no press of the solver chose it.
    void Library(string phase, bool quiet);
    // Opens the library, where a phase gets its name as a macro; Naming asks for the name there, or gives why it cannot yet.
    void OpenLibrary();
    string? Naming(string phase);
}

// The draft line of the open solve. What it shows of a phase is the host's reading, and nothing of it is worked out here. It
// sends nothing without a press, and a typed word stays until the host took it.
public sealed class SolveDraft : IDraftSource
{
    public const string RouteRow = "input.destination.set", PhaseRow = SolveMacros.PhaseRow, EditRow = SolveMacros.EmptyRow, CleanupRow = "operation.cleanup.from_prepare",
        PolicyRow = "protection.policy.set", SaveRow = LibraryModel.SaveRow, AppendRow = "operation.phase.append_twist", TurnRow = "twist.apply", PreviewRow = PreviewWords.BuildRow, CheckRow = "operation.check";
    // What a press at a phase is for: to open or close its field, to enter the typed word, to throw it away, to clear the phase, to
    // keep it as a macro; TakesBack puts the steps that were just committed into the draft again and undoes nothing. The library's own arguments of these rows stay the library's.
    public const string Opens = "open:", Enters = "typed:", Drops = "drop:", Clears = "clear:", Draws = "draft:", Agrees = "yes:", Stays = "stay", TakesBack = "back";
    public const string DraftRecord = "{\"draft\":{\"record\":\"solving/draft\"}}", LockRefusal = "KN2:protection.orbit_would_move";
    public const string NotRead = "not read yet", EarlierState = "earlier state", JumbleOff = "off while Jumble is on", Moved = "the solve changed meanwhile; press again", TooLong = "too long to list here",
        NoWord = "type a word, such as word[+1, -12]", NoneCommitted = "no steps were just committed", Same = "nothing new is typed", NoRow = "it needs a phase", NoPolicy = "it needs net or strict", NoRoute = "it needs live or draft", RouteUnread = "the session does not say where turns go",
        NothingLeft = "nothing is left", NotEntered = "the typed word is not entered yet", Building = "a preview is being worked out", Checking = "a check of the draft is being worked out";
    // The longest text that stands in the field as it is, and how much of a longer one does; how many letters and parts of a phase are listed.
    public const int FieldLimit = 2000, FieldHead = 40, LettersShown = 12, PartsShown = 6;
    // How many steps a wish to save waits for the library to be read; how many turns a check takes between two reports of its progress.
    public const int Patience = 240, CheckPiece = 250;
    public static readonly IReadOnlyList<string> Names = OperationDraft.Phases;

    public static readonly SolveRequest<SolvePolicy> Policy = new("""{"read":"solve.roles"}""", root =>
        new SolvePolicy(DraftCheck.Policy(root.GetProperty("value")) ?? throw J.Error("policy", "neither net nor strict")));

    private readonly IDraftHost host;
    private readonly Func<string, string?> label;
    private readonly SolveOne<SolvePhases> phases = new(SolveRequests.Phases);
    private readonly SolveOne<SolvePolicy> policy = new(Policy);
    private SolveMoment? present;
    private int route;
    // The opening that the typed words are for: they outlive a receipt that does not read, and no change of the solve.
    private string? opening, opened;
    private bool told;
    private readonly Dictionary<string, string> typed = new(), refused = new();
    // The entry that the next undo takes back, or why there is none; due while it is to be read again. behind: the page after which
    // it is looked for.
    private (SolveEntry? Entry, string? Why, bool Known) undo;
    private SolveHistoryPage? behind;
    // The preview that was made of this draft, and what the host checked of it at this moment.
    private ulong? ours;
    // The last preview that was made of this draft or of its first turns, and how many those are, or null for the whole.
    private sealed record Cut(ulong Preview, int? First);
    private Cut? drafted;
    private DraftCheck? check;
    private bool look, works;
    // The check of this draft that runs, by its job; the newest one that ended; and what that says, while it is of now. One that is
    // out of date once is forgotten, so no undo brings it back.
    private ulong? checking;
    private (string Command, string Request, string Digest)? tested;
    private DraftVerdict? verdict;
    private string? held;
    private CheckMode? asked;
    private (string Phase, int Left)? naming;

    // label gives a row's display name, or null for one that the window does not have.
    public SolveDraft(IDraftHost host, Func<string, string?> label) => (this.host, this.label) = (host, label);

    public event Action? Changed;
    private bool Off => present is { Mode: not "jumble_off" };
    private bool? Drafts => route == 0 ? null : route > 4;
    private string? Active => route == 0 ? null : Names[(route - 1) % 4];
    private bool Due => phases.Wants || policy.Wants || !undo.Known || look;

    // ----- the solve -----

    // What the phases are of. A turn on the puzzle changes none of them; a commit empties them, and its undo brings them back.
    private static SolveMoment? Draft(SolveMoment? at) => at == null ? null : at with { Head = "", State = 0, Protection = 0, Digest = "" };

    // Whether the draft may stand otherwise after a step on the puzzle: a commit empties it, and an undo or a redo of one fills
    // it or empties it again.
    public static bool Fills(CommandReceipt receipt) => receipt.Row == PreviewWords.CommitRow || receipt.Way is HistoryWay.Undo or HistoryWay.Redo;

    // A receipt says where the solve stands. What a press was refused for is said at its phase, and stays there till the next one.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now != null && opening != null && now.Opening != opening) Leave();
        if (now == null) Forget();
        else if (now != was)
        {
            if (Draft(now) != Draft(was) || now.Head != was?.Head && Fills(receipt))
            {
                phases.Due();
                // A reason is of the draft that stood; the one of a typed word stays with the word.
                foreach (string phase in refused.Keys.Where(phase => !typed.ContainsKey(phase)).ToArray()) refused.Remove(phase);
            }
            if (was == null || (now.Epoch, now.Identity, now.Mode, now.Protection) != (was.Epoch, was.Identity, was.Mode, was.Protection)) policy.Due();
            (undo.Known, behind) = (false, null);
            (check, verdict, look, held, asked) = (null, null, ours != null || tested != null, null, null);
        }
        (present, opening) = (now, now?.Opening ?? opening);
        if (now == null) { var why = new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable); phases.Fail(why); policy.Fail(why); undo.Known = true; }
        bool ran = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;
        if (receipt.Row == PreviewWords.BuildRow && receipt.Preview is { } made && ran)
        {
            (ours, check) = (Same(receipt.Args) ? made : null, null); look = ours != null;
            drafted = ours != null ? new Cut(made, null) : Part(receipt.Args) is { } part && part.Preview == drafted?.Preview ? part with { Preview = made } : drafted;
        }
        // The session takes the steps out of the draft that was committed whole. Of a part it does not, and the next preview has them all again.
        if (receipt is { Row: PreviewWords.CommitRow, Outcome: CommandOutcome.Committed } && drafted is { First: { } first } && Shown(receipt.Args) == drafted.Preview)
            host.Tell(Holds(first));
        if (receipt.Row == CheckRow && (checking == null || receipt.Job == checking))
        {
            (checking, verdict) = (null, null);
            tested = receipt is { Result: ("check", var digest), Command: { } command, Request: { } request } ? (command, request, digest) : null;
            look |= tested != null;
        }
        filled |= receipt.Row == SetupSearch.Use && ran;
        route = host.Route();
        if (receipt.Row == PhaseRow && ran && Active is { } chosen) { host.Library(chosen, false); told = true; }
        if (receipt.Row == AppendRow && Active is { } at)
        {
            // The words name first the phase that is to be cleared, which need not be the active one.
            if (receipt.Outcome == CommandOutcome.Refused) refused[Names.FirstOrDefault(name => receipt.Message?.StartsWith(name + " ", StringComparison.Ordinal) == true) ?? at] = Words(receipt.Message);
            else if (ran) refused.Remove(at);
        }
        if (receipt.Row == TurnRow) held = receipt is { Outcome: CommandOutcome.Refused, Code: LockRefusal } ? Words(receipt.Message) : null;
        Safe.Raise(Changed);

        static ulong? Shown(string? args)
        {
            if (args == null) return null;
            using JsonDocument of = J.Parse(args);
            return of.RootElement.TryGetProperty("preview", out JsonElement id) && id.TryGetUInt64(out ulong number) ? number : null;
        }
        static Cut? Part(string? args) => args == null ? null : CommandReceipt.Tried(() =>
        {
            using JsonDocument of = J.Parse(args);
            return of.RootElement.GetProperty("draft").TryGetProperty("part", out JsonElement part) ? new Cut(part.GetProperty("preview").GetUInt64(), part.GetProperty("first").GetInt32()) : null;
        });
        static bool Same(string? args) => args != null && CommandReceipt.Tried(() => { using JsonDocument of = J.Parse(args); return of.RootElement.GetProperty("draft").TryGetProperty("record", out JsonElement record) ? record.GetString() : null; }) == "solving/draft";
    }

    // The line after a commit of the draft's first turns.
    private string Holds(int first)
    {
        long? all = phases.Shown is { } now ? now.Prepare.Turns + now.Core.Turns + now.Cleanup.Turns : null;
        return $"Committed the first {(first == 1 ? "turn" : SolveHistory.Counted(first, "turn"))}. The draft still holds all {(all is { } steps ? SolveHistory.Counted(steps, "step") : "its steps")}.";
    }

    private static string Words(string? why) => RowWords.Plain(why) ?? SolveAction.NotNow;

    public void Close() { Leave(); Safe.Raise(Changed); }

    // Another solve, or none: nothing of this one stays, and no word that was typed for it.
    private void Leave() { Forget(); typed.Clear(); refused.Clear(); (opening, opened, told) = (null, null, false); }

    private bool filled;
    public bool Filled()
    {
        if (!filled || phases.Wants) return false;
        filled = false; return true;
    }

    private void Forget()
    {
        filled = false;
        phases.Forget(); policy.Forget(); behind = null;
        (present, route, undo, ours, drafted, check, look, works, held, asked, naming) = (null, 0, default, null, null, null, false, false, null, null, null);
        (checking, tested, verdict) = (null, null, null);
    }

    // Once a frame, after it was drawn. seen: the line is in sight; waits: a turn moves or a key is on its way. Where the next turn
    // goes waits for no key and is asked each time; of the rest at most one reading, only after a change. marked: the commit bar has
    // room for the draft's mark, which needs the phases with the line out of sight too.
    public void Step(bool seen, bool waits, bool marked = false)
    {
        if (present == null) return;
        bool changed = false;
        if (seen && host.Route() is var now && now != route) (route, changed) = (now, true);
        if (!told && Active is { } phase) { host.Library(phase, true); told = true; }
        // The commit bar shows what a check said, whether the line is in sight or not.
        if (present is { } at && !waits) changed |= Off ? seen && policy.Wants && policy.Step(host, at) : seen ? Look() | (Due && Read(at)) : look && tested != null ? Checked(at) : marked && phases.Wants && Read(at);
        if (naming is var (wish, left))
        {
            string? why = host.Naming(wish);
            naming = why == null || left == 0 ? null : (wish, left - 1);
            if (why != null && naming == null) host.Say(SaveRow, why);
        }
        if (changed) Safe.Raise(Changed);
    }

    private bool Read(SolveMoment at)
    {
        bool changed = phases.Wants ? phases.Step(host, at) : policy.Wants ? policy.Step(host, at) : !undo.Known ? Undo(at) : Checked(at);
        return changed || !Due;
    }

    // A page's first entry is the newest one, and the head stands behind those that are undone or done with. A page is asked for only
    // after one that the host gave: the numbers have gaps, since the layout's steps count with them, and none can be worked out here.
    private bool Undo(SolveMoment at)
    {
        SolveAnswer<SolveHistoryPage> answer = host.Read(behind is { } last ? SolveRequests.History(false, SolveRequests.PageLimit, last) : SolveRequests.History(false, 1), at);
        if (present != at) return false;
        SolveHistoryPage? page = (answer as SolveTold<SolveHistoryPage>)?.Value, before = behind; behind = null;
        if (answer is SolveUntold<SolveHistoryPage> { Reason: var not }) { if (before != null && not.Code == SolveRequests.Stale) return false; undo = (null, not.Why, true); }
        else if (page!.At == 0) undo = (null, NothingLeft, true);
        else if (page.Undo.Refusal is { } refusal) undo = (null, refusal.Why, true);
        else if (page.Entries.FirstOrDefault(one => one.Entry == page.At) is { } entry) undo = (entry, null, true);
        else if (page.Next != null) behind = page;
        else undo = (null, NotRead, true);
        return undo.Known;
    }

    private bool Checked(SolveMoment at)
    {
        look = false;
        check = ours is { } id && host.Preview()?.Id == id && host.Result(id) is { } answer && DraftCheck.Read(answer, id) is { } read && read.Of(at) ? read : null;
        verdict = tested is var (command, request, digest) && host.Checked(command, request, digest) is { } said ? DraftVerdict.Read(said) : null;
        if (verdict == null) tested = null;
        return true;
    }

    // A preview that is dropped or replaced takes its result with it, and none is begun while the host works one out.
    private bool Look()
    {
        HostPreview? now = host.Preview(); bool shown = check != null, worked = works;
        works = now?.Working != null;
        if (ours != null && now?.Id != ours) (ours, check) = (null, null);
        return works != worked || shown && check == null;
    }

    // Why the draft that the steps show cannot be previewed, or null. works: the host works one out. of: the phase whose typed word
    // the press enters first. press: nothing but a reading of now will do.
    private string? Unready(bool works, string? of = null, bool press = false)
    {
        if (present == null || Off) return Off ? JumbleOff : SessionRows.NoSession;
        if (works) return Building;
        if (Names.FirstOrDefault(name => name != of && typed.ContainsKey(name)) is { } open) return $"{open}: {NotEntered}";
        if (of != null) return null;
        if (phases.Shown is not { } draft || press && phases.Wants) return phases.Untold?.Why ?? NotRead;
        SolvePhase[] all = { draft.Prepare, draft.Core, draft.Cleanup };
        return all.FirstOrDefault(one => one.Refusal != null) is { } bad ? $"{bad.Phase}: {bad.Refusal!.Why}" : all.All(one => one.Turns == 0) ? SolveMacros.NoDraft : null;
    }

    // ----- what is shown -----

    // The mark on the commit bar, or null where there is no draft to check. A typed word that is not entered is in no check.
    public (string Text, string Tip, string Colour)? Mark => Off || phases.Shown == null || Unready(false) == SolveMacros.NoDraft ? null : CheckChipWords.Draft(checking != null, Said);
    private DraftVerdict? Said => typed.Count == 0 ? verdict : null;

    public DraftView? View => new(Off ? JumbleOff : null, Drafts, Active, Off ? null : Note, Names.Select(Phase).ToArray(), Result, Off ? null : Next, Offer, Unready(works));

    private string? Note => present == null ? SessionRows.NoSession : phases.Shown == null ? phases.Untold?.Why ?? NotRead : phases.Wants ? EarlierState : null;
    private SolvePhase? Of(string name) => Off || phases.Shown is not { } draft ? null : name switch { "Prepare" => draft.Prepare, "Core" => draft.Core, "Cleanup" => draft.Cleanup, _ => null };

    private DraftPhaseView Phase(string name)
    {
        SolvePhase? phase = Of(name);
        string counts = phase == null ? "" : phase.Refusal != null ? "no word" : phase.Turns is { } turns ? turns == 0 && phase.Parts?.Count == 0 ? "empty" : SolveHistory.Counted(turns, "turn") : "length not known";
        return new(name, Active == name, opened == name && !Off, counts, phase == null ? "" : Holds(phase), refused.GetValueOrDefault(name), typed.ContainsKey(name), phase != null && (phase.Refusal != null || phase.Parts?.Count != 0), phase == null ? Array.Empty<string>() : SolveMacroWords.Names(phase));
    }

    // The parts as the host lists them, in their order. What is left out is counted, so that a cut list never looks like a whole one.
    private static string Holds(SolvePhase phase)
    {
        if (phase.Refusal is { } why) return why.Why;
        if (phase.Parts is not { } parts) return TooLong;
        string shown = string.Join(" · ", parts.Take(PartsShown).Select(part => (part.Letters is { } letters ? Letters(letters) : part.Record!.Split('/', 2)[^1]) + (part.Inverse ? " inverted" : "")));
        return parts.Count > PartsShown ? $"{shown} … and {SolveHistory.Counted(parts.Count - PartsShown, "more part")}" : shown;
    }

    private static string Letter(int letter) => letter > 0 ? "+" + SolveMacroWords.Number(letter) : SolveMacroWords.Number(letter);
    private static string Letters(IReadOnlyList<int> letters) =>
        string.Join(", ", letters.Take(LettersShown).Select(Letter)) + (letters.Count > LettersShown ? $" … and {SolveMacroWords.Number(letters.Count - LettersShown)} more" : "");

    // The turns of a preview by their numbers, where they are the draft's or its first ones. The host gives the digest of its word
    // (macros.rs, literal_digest), so a word that is not the draft's gets no names. Null: they are not known here.
    public IReadOnlyList<string>? Steps(HostWord word)
    {
        if (Off || phases.Shown is not { Prepare.Letters: { } prepare, Core.Letters: { } core, Cleanup.Letters: { } cleanup }) return null;
        int[] letters = prepare.Concat(core).Concat(cleanup).Take(word.Steps).ToArray(); var bytes = new byte[4 * letters.Length];
        for (int i = 0; i < letters.Length; i++) BinaryPrimitives.WriteInt32LittleEndian(bytes.AsSpan(4 * i), letters[i]);
        return letters.Length == word.Steps && Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant() == word.Literal ? letters.Select(Letter).ToArray() : null;
    }

    // The policy is named only while it is the one of now, and a result only for the open preview of this draft, for this policy and
    // these locks. With Jumble on it stands alone: the layer opens its row there too, and the draft has no result.
    private (CheckMode, CheckResult, CheckResult)? Result
    {
        get
        {
            if (policy.Shown is not { Mode: var mode } || policy.Wants) return null;
            CheckResult result = Off ? CheckResult.Unchecked : present is { } at && check is { } of && of.Id == ours && of.Mode == mode && of.Of(at) ? of.Passed ? CheckResult.Passed : CheckResult.Failed
                : Said is { } said && said.Mode == mode ? said.Moves.Count == 0 ? CheckResult.Passed : CheckResult.Failed : CheckResult.Unchecked;
            return mode == CheckMode.Net ? (mode, result, CheckResult.Unchecked) : (mode, CheckResult.Unchecked, result);
        }
    }

    private string? Next => present == null ? null : !undo.Known ? "Undo: …" : undo.Entry is not { } entry ? "Undo: " + undo.Why
        : $"Undo: {SolveHistoryWords.Step(entry, label)}{(Drafts == true && entry.Class is ("turn" or "word" or "partial_undo") ? " on the puzzle" : "")}";

    private DraftOffer? Offer => asked is { } mode ? new(mode == CheckMode.Strict ? "Check every turn on the way, not only the end?" : "Check only the end, not the turns on the way?", mode.ToString(), PolicyRow, Agrees + mode.ToString().ToLowerInvariant(), "Stay", Stays)
        : Off ? null : held is { } why ? new(why, "Turn in the draft", RouteRow, "draft")
        : phases.Shown?.Committed is { } steps ? new($"Just committed: {SolveHistory.Counted(steps, "step")}.", "Take back", EditRow, TakesBack) : null;

    // ----- the field -----

    // The word of a phase that is only entered turns stands in its field, to be changed there. A phase with a macro has an empty
    // field, since its letters alone would lose the macro; so has one whose word is too long for a field.
    private string Plain(string name) => Of(name) is { Refusal: null, Letters: { Count: > 0 } letters, Parts: { } parts } && !phases.Wants && parts.All(part => part.Letters != null && !part.Inverse)
        && $"word[{string.Join(", ", letters.Select(Letter))}]" is { Length: <= FieldLimit } word ? word : "";

    public (string Text, bool Whole) Field(string phase)
    {
        string text = typed.GetValueOrDefault(phase) ?? Plain(phase);
        return text.Length <= FieldLimit ? (text, true) : ($"{text[..FieldHead]} … {SolveHistory.Counted(text.Length, "character")} in all", false);
    }

    public void Type(string phase, string text)
    {
        if (!Names.Contains(phase) || Field(phase) is var (shown, whole) && !whole && shown == text) return;
        bool stood = typed.ContainsKey(phase), said = refused.Remove(phase);
        if (text.Length == 0 && Plain(phase).Length == 0 || text == Plain(phase)) typed.Remove(phase); else typed[phase] = text;
        if (said || stood != typed.ContainsKey(phase) || text.Length > FieldLimit) Safe.Raise(Changed);
    }

    // The words that go with the solve, by name, and what exactly each is: those that were typed and that their phases do not have.
    public IReadOnlyList<(string Name, string Of)> Unentered => Names.Where(name => typed.TryGetValue(name, out string? text) && Word(text) != null).Select(name => (name + ": a typed word that is not entered", typed[name])).ToArray();

    public IReadOnlyList<(string Phase, string Text)> Typed => typed.Select(one => (one.Key, one.Value)).ToArray();

    // The word that a typed text is sent as: the text itself, and plain numbers with their signs and commas inside word[...]. Nothing
    // else is guessed; what the text means is the host's to say.
    public static string? Word(string text)
    {
        string trimmed = text.Trim();
        if (trimmed.Length == 0) return null;
        return trimmed.All(c => char.IsAsciiDigit(c) || c is '+' or '-' or ',' || char.IsWhiteSpace(c)) && trimmed.Any(char.IsAsciiDigit) ? $"word[{trimmed}]" : trimmed;
    }

    // ----- presses -----

    // Emptying a phase and saving one stay the library's where its own panel asks for them.
    public static bool Handles(string row, string? argument) => row is RouteRow or PhaseRow or CleanupRow or PolicyRow or CheckRow
        || row == PreviewRow && (argument == null || Named(argument, Enters) != null)
        || row == EditRow && argument?.StartsWith(SolveMacros.EmptyPrefix, StringComparison.Ordinal) != true && !SolveMacros.OfBlock(argument) || row == SaveRow && Named(argument, Draws) != null;

    // The phase that an argument names after one of these beginnings, or null.
    private static (string Prefix, string Phase)? Named(string? argument, params string[] prefixes) =>
        prefixes.FirstOrDefault(prefix => argument?.StartsWith(prefix, StringComparison.Ordinal) == true) is { } found && Names.Contains(argument![found.Length..]) ? (found, argument[found.Length..]) : null;

    // The phase whose field takes the keys after this press: the one that it opened. None where it closed one, or was refused.
    public string? Takes(string row, string? argument) => row == EditRow && argument == null || row == PhaseRow && Named(argument, Opens) is var (_, pressed) && pressed == opened ? opened : null;

    // Why a row cannot run now, in words, or null. What only the host can say is left to its answer.
    public string? Why(string row, string? argument) => present == null ? SessionRows.NoSession : Off && row != PolicyRow ? JumbleOff : row switch
    {
        RouteRow => argument is null or "live" or "draft" ? route == 0 ? RouteUnread : null : NoRoute,
        PhaseRow => argument == null || Names.Contains(argument) || Named(argument, Opens) != null ? route == 0 ? RouteUnread : null : NoRow,
        EditRow when argument == TakesBack => phases.Wants ? NotRead : phases.Shown?.Committed == null ? NoneCommitted : null,
        EditRow => argument == null || Named(argument, Enters, Drops, Clears) != null ? null : NoRow,
        PreviewRow => phases.Wants ? null : Unready(false, Named(argument, Enters)?.Phase),
        CheckRow => checking != null ? Checking : phases.Wants ? null : Unready(false),
        PolicyRow => argument is null or "net" or "strict" or Stays or Agrees + "net" or Agrees + "strict" ? null : NoPolicy,
        _ => null,
    };

    public void Press(string row, string? argument)
    {
        naming = null;
        if (Why(row, argument) is { } why) { host.Say(row, why); return; }
        switch (row)
        {
            case RouteRow: Route(argument); break;
            case PhaseRow when Named(argument, Opens) is var (_, pressed): Open(pressed); break;
            case PhaseRow: Choose(argument ?? Names[route % 4 % Names.Count]); break;
            case CleanupRow: At("Cleanup", CleanupRow, DraftRecord); break;
            case PreviewRow or CheckRow: Preview(row, Named(argument, Enters)?.Phase); break;
            case SaveRow: Save(argument![Draws.Length..]); break;
            case PolicyRow: Ask(argument); break;
            case EditRow when Named(argument, Enters) is var (_, enters): Enter(enters); break;
            case EditRow when Named(argument, Drops) is var (_, drops): typed.Remove(drops); refused.Remove(drops); break;
            case EditRow when Named(argument, Clears) is var (_, clears): At(clears, EditRow, $"{{\"phase\":\"{clears}\",\"word\":{{\"recipe\":[]}}}}"); break;
            case EditRow when argument == TakesBack: Sent(EditRow, """{"phase":"Prepare","word":{"record":"solving/draft"}}"""); break;
            // A key opens the field of the active phase, or closes the open one.
            case EditRow: opened = opened == null ? Active : null; break;
        }
        Safe.Raise(Changed);
    }

    // The keys on their way come first. A press is for the solve that the solver saw, and not for one that opened meanwhile. Why
    // nothing is to be sent, or null.
    private string? Settled(string row)
    {
        string? before = opening, why = host.Prepare();
        return opening != before ? SessionRows.OtherSession : Off && row != PolicyRow ? JumbleOff : present == null ? SessionRows.NoSession : why;
    }

    // Sends a row: why it did not run, which the status line says too, or null. A receipt says its own refusal there.
    private string? Sent(string row, string args, bool confirms = false)
    {
        if (Settled(row) is { } why) { host.Say(row, why); return why; }
        SentCall sent = host.Send(row, args, confirms);
        if (row == CheckRow && sent.State == SentState.Running) (checking, tested, verdict) = (sent.Job, null, null);
        string? not = RowWords.Plain(SolveHistory.NotRun(sent));
        if (not != null && sent.Receipt is null) host.Say(row, not);
        return not;
    }

    // A row of one phase: why the host refused it stands at the phase.
    private bool At(string phase, string row, string args)
    {
        string? before = opening, why = Sent(row, args);
        if (opening != before) return false;
        if (why == null) refused.Remove(phase); else refused[phase] = why;
        return why == null;
    }

    // What the solver saw is what they switch from, so a key on its way does not turn the press round.
    private void Route(string? to)
    {
        to ??= Drafts == true ? "live" : "draft";
        Sent(RouteRow, $"{{\"destination\":\"{to}\"}}");
        route = host.Route();
        if (Drafts == true) held = null;
    }

    // The library follows by the receipt of the choice (Take).
    private bool Choose(string phase)
    {
        if (Active == phase) { host.Library(phase, false); return true; }
        bool ran = Sent(PhaseRow, $"{{\"phase\":\"{phase}\"}}") == null;
        route = host.Route();
        return ran;
    }

    // A press on a phase makes it the active one and opens it; one on the active one that is open closes it.
    private void Open(string phase)
    {
        if (Active == phase) opened = opened == phase ? null : phase;
        else if (Choose(phase)) opened = phase;
    }

    // The library asks for the name, once it is in sight and has read the draft (Step).
    private void Save(string phase)
    {
        if (Of(phase) is { Refusal: { } why }) refused[phase] = why.Why;
        else if (Of(phase) is { Turns: 0 }) refused[phase] = $"{phase} is empty";
        else { naming = (phase, Patience); host.OpenLibrary(); }
    }

    // The typed word replaces what the phase holds. It leaves the field once the host took it, so a second Enter has nothing to write.
    private bool Enter(string phase)
    {
        if (!typed.TryGetValue(phase, out string? text)) { refused[phase] = Same; return false; }
        if (Word(text) is not { } word) { refused[phase] = NoWord; return false; }
        if (!At(phase, EditRow, $"{{\"phase\":\"{phase}\",\"word\":{{\"text\":{JsonSerializer.Serialize(word)}}}}}")) return false;
        if (typed.GetValueOrDefault(phase) == text) typed.Remove(phase);
        return true;
    }

    // The host previews or checks its own draft, and so only when that is the one of the steps: every typed word is in it, and it was
    // read for the solve as it stands after the last key. It commits nothing.
    private void Preview(string row, string? phase)
    {
        if (phase != null && typed.ContainsKey(phase) && !Enter(phase)) return;
        string? why = Settled(row);
        if (why == null && phases.Wants) phases.Step(host, present!);
        if ((why ?? Unready(row == PreviewRow && host.Preview()?.Working != null, press: true)) is { } not) host.Say(row, not);
        else if (row == PreviewRow) Sent(PreviewRow, DraftRecord);
        else Sent(CheckRow, $"{DraftRecord[..^1]},\"snapshot\":{present!.Revision()},\"fields\":[\"first_refused_prefix\"],\"max_chunk\":{CheckPiece}}}");
    }

    // A change of the policy asks once; the answer names the policy that was asked for.
    private void Ask(string? argument)
    {
        if (argument == Stays) { asked = null; return; }
        if (argument?.StartsWith(Agrees, StringComparison.Ordinal) != true)
        {
            if (Settled(PolicyRow) is { } why) { host.Say(PolicyRow, why); return; }
            if (policy.Wants && present is { } at) policy.Step(host, at);
            if (policy.Shown is not { Mode: var mode } || policy.Wants) { host.Say(PolicyRow, policy.Untold?.Why ?? NotRead); return; }
            CheckMode to = argument switch { "net" => CheckMode.Net, "strict" => CheckMode.Strict, _ => mode == CheckMode.Net ? CheckMode.Strict : CheckMode.Net };
            asked = to == mode ? null : to;
            if (asked == null) host.Say(PolicyRow, $"{mode} is in force already");
            return;
        }
        if (asked is not { } agreed || Agrees + agreed.ToString().ToLowerInvariant() != argument) { host.Say(PolicyRow, Moved); return; }
        asked = null;
        Sent(PolicyRow, $"{{\"policy\":\"{argument[Agrees.Length..]}\",\"confirm\":true}}", true);
    }
}
