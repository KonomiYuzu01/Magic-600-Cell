using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.1: the one place that joins the library, the shelf, the sockets and the hand of a solve, with what the solver makes
// of a macro: a copy through the sockets' places, a kept copy, a combination, its source. It asks the session at most once a frame, for
// the hand first, then for the sockets' copies, the roles, the library and the source,
// and once more in a press for the chosen macro where the choice is not read (Current). It acts on the solver's press alone: nothing here
// chooses a macro, a place or a value, and the most that a press comes to is a preview, a kept macro or a changed row of steps. It draws
// nothing; the parts `shelf`, `stencil` and `source` draw it, and an adapter does for it what IMacroDeskHost names.
public interface IMacroDeskHost : ISolveReader
{
    // Answers the keys on their way first, so that a press meets the state that it is for: null, or why that failed.
    string? Prepare();
    SentCall Send(string row, string args, UserEvent by);
    // Whether a loose step stands at the end of the row of steps, which the window alone holds.
    bool Loose { get; }
    // The place of the piece that the solver chose last, or null.
    int? Chosen { get; }
    // The typed result of a job of the engine, by the command and the request that asked for it and its digest, as JSON text, or null.
    string? Result(string command, string request, string digest) => null;
    // Whether this piece is home, each sticker where it belongs, as the engine's labels say. Null: not known now.
    bool? Home(int piece) => null;
}

// What the keys do while a macro is in hand or copies are shown. Next and Before: PgDn and PgUp. Rub: Backspace.
public enum HandKey { Left, Right, Up, Down, Next, Before, Enter, Esc, Rub }

public sealed class MacroDesk
{
    public const string SelectRow = SolveMacros.SelectRow, PreviewRow = PreviewWords.BuildRow, RolesRead = "the roles are being read again; press again", SocketsRead = "the sockets are being read again; press again", ChoiceRead = "the chosen macro is still being read; press again",
        MarkGone = "A marked macro is not on the shelf any more, and its mark went with it.",
        NoCopy = "Lay the macro on the puzzle first, or preview a turned copy of it.", BadReference = "Type a word such as word[+1, +8, -1], or mark one macro as the reference.";
    private const int CellLetters = 4;

    private sealed class Once(IMacroDeskHost host) : ISolveReader
    {
        public bool Asked { get; private set; }
        public void Begin() => Asked = false;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class { Asked = true; return host.Read(request, present); }
    }

    private readonly IMacroDeskHost host;
    private readonly Func<long> clock;
    private readonly Func<string, int?> placeOf;
    private readonly Once once;
    private readonly SolveOne<StripRoles> roles = new(SolveStripRequests.Roles);
    // What the shelf was built of.
    private (string? Opening, SolveLibraryPage? Page, SolveRefusal? Untold)? built;
    // Counts the choices of a macro that the solver made, so that a kept copy takes the place of none of them.
    private int choices, choicesAtKeep;
    // The sockets' edition that the copy on its way is for, or null where it comes from the hand.
    private long? held;
    // A list of sockets went out and its receipt is not in yet.
    private bool setting;
    // The macro of a choice that went out and is not read yet. Till then the sockets are those of the macro before it.
    private string? choosing;
    // That choice still runs. What the engine says of the choice till its receipt is in is of before it.
    private SentCall? selecting;
    // The sentence in Why that is over as soon as a newer preview goes out.
    private string? passing;
    // A press was refused for something that is not read, perhaps with the shelf out of sight: it is then read once.
    private bool needed;
    // Without a copy it is a preview of a construction of the last buffer.
    private (MacroCopy? Copy, ulong? Preview, ulong? Job)? previewed;
    private bool syncing;

    public MacroDesk(IMacroDeskHost host, StencilPlaces places, Func<string, int?> placeOf, Func<long> clock, int limit = StencilRequests.PageLimit)
    {
        (this.host, this.clock, this.placeOf, once) = (host, clock, placeOf, new(host));
        Macros = new(clock: clock); Sockets = new(placeOf); Stencil = new(places, () => roles.Shown?.Target?.Place.Position, limit); Copies = new(places.Orbit, limit); Checks = new(host); Last = new(host, placeOf);
        foreach (Action<Action> heard in new Action<Action>[] { on => Macros.Changed += on, on => Shelf.Changed += on, on => Sockets.Changed += on, on => Stencil.Changed += on, on => Checks.Changed += on, on => Last.Changed += on }) heard(() => Safe.Raise(Changed));
    }

    public SolveMacros Macros { get; }
    public Shelf Shelf { get; } = new();
    public Sockets Sockets { get; }
    public Stencil Stencil { get; }
    public SocketCopies Copies { get; }
    public MacroKeeps Keeps { get; } = new();
    public MacroSource Source { get; } = new();
    public MacroChecks Checks { get; }
    public LastBuffer Last { get; }
    public SolveMoment? Present { get; private set; }
    // Who hears it draws, and neither presses nor calls Step.
    public event Action? Changed;

    // Why the last press was not carried out, and what the last one came to. The next press takes both away.
    public string? Why { get; private set; }
    public string? Told { get; private set; }
    public CombineQuestion? Asked { get; private set; }
    // What is typed of a cell's number while a macro is in hand.
    public string Typed { get; private set; } = "";
    // The socket that the keys are at.
    public string? Socket { get; private set; }
    // The copy that was previewed last, which "Keep as macro" still takes.
    public MacroCopy? Previewed => previewed?.Copy;
    // One line for the part `stencil`.
    public string Line => string.Join(" \u00b7 ", new[] { Stencil.Line is { Length: > 0 } hand ? hand : Copies.Line, Typed.Length > 0 ? "cell " + Typed : "" }.Where(one => one.Length > 0));
    private bool Off => Present is { Mode: not SolveCrossing.JumbleOff };

    // ----- the solve -----

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = Present, now = receipt.Moment;
        Present = now;
        if (now?.Opening != was?.Opening) Forget();
        // A question is about the row as it stood then.
        else if (now != was) { Asked = null; Source.Follow(); }
        roles.Due();
        if (receipt.Row == Sockets.SetRow && setting) { setting = false; if (Refusal(receipt) is { } not) { Sockets.Answered(not); Why = not; } }
        // A preview that ran on: its number, or why there is none.
        if (previewed is { Preview: null, Job: { } job } last && receipt.Row == PreviewRow && receipt.Job == job)
        {
            previewed = Refusal(receipt) is null && receipt.Preview is { } id ? last with { Preview = id } : null;
            if (previewed == null) Passes(Refusal(receipt) ?? SolveAction.NotNow);
        }
        bool ours = selecting is { } runs && receipt.Row == SelectRow && (runs.Job == null || receipt.Job == runs.Job);
        // A choice made elsewhere is the solver's too. One made here was counted at its press.
        if (receipt.Row == SelectRow && !ours && Refusal(receipt) == null) choices++;
        if (ours)
        {
            selecting = null;
            if (Refusal(receipt) is { } none) (choosing, Why) = (null, none);
        }
        if (Keeps.Take(receipt) is { } refused) Why = refused;
        Macros.Take(receipt); Stencil.Take(receipt); Sockets.Take(now); Checks.Take(receipt); Last.Take(receipt); Follow();
        Safe.Raise(Changed);
    }

    private static string? Refusal(CommandReceipt receipt) => SolveHistory.NotRun(new(SentState.Ended) { Receipt = receipt });

    private void Forget()
    {
        (Why, Told, Asked, Typed, Socket, previewed, held, setting, choosing, selecting, passing, needed) = (null, null, null, "", null, null, null, false, null, null, null, false);
        roles.Forget(); Copies.Close(); Keeps.Forget(); Source.Forget(); Checks.Forget(); Last.Forget();
    }

    // No solve is open any more.
    public void Close()
    {
        Present = null; Forget(); Macros.Close(); Stencil.Take((SolveMoment?)null); Sockets.Take((SolveMoment?)null); Follow();
        Safe.Raise(Changed);
    }

    // Once a frame, after it was drawn. shelf, source: which of the parts are in sight. waits: a turn moves or a key is on its way, and nothing is read.
    public void Step(bool shelf, bool source, bool waits)
    {
        long now = clock(); once.Begin();
        if (Asked is { Drawn: false } question && (shelf || source)) Asked = question with { Drawn = true, At = now };
        if (!waits && Present != null)
        {
            if (Keeps.Due) { Save(); return; }
            Keeps.Draw();
            Hand(now);
            if (!once.Asked && Present is { } at && Copies.Step(once, at, now)) Release(Copies.By!);
            if (!once.Asked && !Off && roles.Wants && Present is { } of) roles.Step(once, of);
            // A choice that was made here is read also where the shelf was closed right after it.
            if (!once.Asked && choosing != null && selecting == null && !Macros.Chosen.Stands && Macros.Chosen.Untold == null) Macros.ReadChosen(once);
        }
        Roles();
        if (needed && (Macros.List.Whole || Macros.List.Untold != null) && !Macros.Chosen.Wants && !Macros.Draft.Wants) needed = false;
        bool seen = shelf || source || Keeps.Runs || needed; Macros.Whole = shelf || Keeps.Runs || needed;
        Macros.Step(once, seen, waits || once.Asked);
        Follow();
        if (source && !waits && !once.Asked && Present is { } present && Source.Step(once, present, now)) Safe.Raise(Changed);
        // What the engine answered about the macros, the reference, and what the solver opened of the last buffer, of which nothing is asked while Jumble is on.
        if (shelf && !waits && !once.Asked && Present is { } stands && !Checks.Step(once, stands) && !Off) Last.Step(once, stands);
    }

    private void Save()
    {
        string? busy = host.Prepare();
        // A key that was on its way may have opened another solve.
        if (Keeps.Due && Carry(busy ?? Keeps.Send(host.Send)) != null) Keeps.Forget();
    }

    private void Roles() { if (Off) Sockets.Take(null, SolveRail.JumbleOff); else Sockets.Take(roles.Shown, roles.Untold?.Why); }

    private void Hand(long now)
    {
        (SolveMacro? macro, StencilCopy? copy) = (Stencil.Macro, Stencil.Held);
        StencilPreview? sent = Stencil.Step(once, now);
        if (sent == null) { if (Stencil.Held == null && !Stencil.Due) held = null; return; }
        long? of = held; held = null; string? opening = Present?.Opening;
        string? why = host.Prepare();
        // A key that was on its way may have opened another solve, which the copy is not of, or turned Jumble on.
        if (Present?.Opening != opening) return;
        if (Off) why ??= Stencil.JumbleOn;
        // A copy of the sockets goes out only for the macro that is chosen now.
        if (of != null) why ??= Current();
        // Since the press the solver, another part or a key that was on its way may have changed what stands in the sockets.
        string? not = Sent(why ?? (of != null && of != Sockets.Edition ? SocketCopies.Changed : null), sent.Args, sent.By, new(macro!, copy!.Rotation, copy.Turns));
        Not(not);
    }

    // Sends a preview. Why it did not run, which is this one's own reason and never one of an older preview.
    private string? Sent(string? why, string args, UserEvent by, MacroCopy? copy)
    {
        string? opening = Present?.Opening;
        if (why == null)
        {
            SentCall sent = host.Send(PreviewRow, args, by);
            why = SolveHistory.NotRun(sent);
            // What ended the one before is over with this one.
            if (why == null) Over();
            if (why == null && Present?.Opening == opening) previewed = (copy, sent.Receipt?.Preview, sent.Receipt == null ? sent.Job : null);
        }
        return why;
    }

    // The parts as the library and the choice stand now.
    private void Follow()
    {
        if (syncing) return;
        syncing = true;
        try
        {
            var now = (Present?.Opening, Macros.List.Shown, Macros.List.Untold);
            if (built != now) { built = now; Shelf.Take(now.Opening, now.Shown, now.Untold); }
            if (Macros.Chosen.Stands && selecting == null) { string? pressed = choosing; choosing = null; Chose(Macros.Chosen.Shown!, pressed); }
            if (Macros.DropMarks()) Say(MarkGone);
            Copies.Follow(Sockets.Edition);
            if (Copies.Ended() is { } ended) Passes(ended);
            if (!Stencil.InHand) Typed = "";
            if (Socket != null && Sockets.Rows.All(row => row.Name != Socket)) Socket = null;
            bool hand = Stencil.Macro != null && (Stencil.Shown ?? Stencil.Held) != null;
            MacroCopy? shown = hand ? new(Stencil.Macro!, (Stencil.Shown ?? Stencil.Held)!.Rotation, (Stencil.Shown ?? Stencil.Held)!.Turns) : Copies.Shown is { } copy ? new(Copies.Macro!, copy.Rotation, copy.Turns)
                : Sockets is { Macro: { } macro, Gone: null } ? MacroCopy.Of(macro) : null;
            if (Source.Show(shown, hand && Stencil.InHand, clock())) Safe.Raise(Changed);
            if (Keeps.Seeks && Macros.List.Whole) Found();
            else if (Keeps.Seeks && Macros.List.Untold is { } untold) { Keeps.Forget(); Say(untold.Why); }
        }
        finally { syncing = false; }
    }

    private void Chose(SolveChoice choice, string? pressed)
    {
        SolveMacro? now = choice.Macro;
        if (now == null && choice.Gone is { } lost && pressed != null && pressed != Sockets.Macro?.Record)
        {
            // It changed or went before it was read. The macro of before is not the one that the solver pressed.
            Asked = null; Sockets.Open(null); Say(lost.Why);
        }
        else if (now == null && choice.Gone != null)
        {
            // It changed or went since it was chosen: what is plugged in stays to be seen, and nothing can be done with it.
            SolveMacro? other = Macros.List.Stands ? Macros.List.Shown!.Macros.FirstOrDefault(macro => macro.Record == Sockets.Macro?.Record) : null;
            if (other != null || Macros.List.Whole) Sockets.Follow(other);
        }
        else if ((now?.Record, now?.Version) != (Sockets.Macro?.Record, Sockets.Macro?.Version)) { Asked = null; Sockets.Open(now); }
        else if (now != null) Sockets.Follow(now);
        if (Shelf.At?.Macro.Record == now?.Record || now == null && choice.Gone != null) return;
        // A tile of it that a filter hides is not there, and the solver's choice stands all the same.
        ShelfTile? tile = now == null ? null : Shelf.Rows.SelectMany(row => row.Tiles).FirstOrDefault(one => one.Macro.Record == now.Record);
        if (tile != null || Shelf.At != null) Shelf.Choose(tile?.Key);
    }

    // ----- a press -----

    private string? Carry(string? why) { Why = why ?? Why; if (why != null) Told = null; Safe.Raise(Changed); return why; }
    private void Say(string why) => Carry(why);
    // The reason of a press, with what else came in since it began, which would go without a word otherwise.
    private string? Not(string? why) => Carry(Why == null || why == null || Why == why ? why : Both(Why, why));
    private void Passes(string why)
    {
        // What is said of something else stays beside it.
        if (Why is { } other && other != passing) { Say(Both(other, why)!); return; }
        passing = why; Say(why);
    }
    private void Over() { if (Why == passing) Why = null; passing = null; }
    // A refusal that may be for something that is not read: with the shelf out of sight it is read once, so that the same press can go out.
    private string? Lacks(string? why) { needed = true; Macros.ReadAgain(); return Not(why); }
    // Why nothing can be done with the chosen macro yet, or null: what stands in the sockets is then not the solver's last choice.
    private string? Unread => choosing != null || Sockets.Macro == null && !Macros.Chosen.Stands ? Macros.Chosen.Untold?.Why ?? ChoiceRead : null;
    private void Fresh() => (Why, Told, passing) = (null, null, null);

    // What every press for the chosen macro asks first. Another part of the window can choose one, and with the shelf out of sight nobody
    // has read that yet: so where the choice is not known, this press reads it, once, as a press in the history reads what it is for. A turn
    // changes no choice, and the press goes on. Another macro than the one that stood here is shown first, and waits for a press of its own.
    private string? Current()
    {
        SolveMacro? stood = Sockets.Macro; string? opening = Present?.Opening; bool off = Off;
        if (selecting != null) return ChoiceRead;
        if (!Macros.Chosen.Stands) Macros.ReadChosen(once);
        Follow();
        if (Present?.Opening != opening) return Present == null ? SessionRows.NoSession : SessionRows.OtherSession;
        // The reading ends the keys on their way too.
        if (Off && !off) return Stencil.JumbleOn;
        if (!Macros.Chosen.Stands) return Macros.Chosen.Untold?.Why ?? ChoiceRead;
        SolveChoice choice = Macros.Chosen.Shown!; SolveMacro? now = Sockets.Macro;
        // It has another version or went, and the library says which.
        if (choice is { Macro: null, Gone: { } gone } && now != null && Sockets.Gone == null) { needed = true; return gone.Why; }
        if (choice.Macro is { } chosen && (chosen.Record, chosen.Version) != (now?.Record, now?.Version)) return ChoiceRead;
        if ((now?.Record, now?.Version) == (stood?.Record, stood?.Version)) return null;
        // That the copies of its sockets went with it needs no word of its own.
        if (Why == SocketCopies.Changed) Over();
        return now == null ? choice.Gone?.Why ?? SolveMacroWords.NoneChosen : stood == null ? $"The chosen macro is {now.Name}. Press again."
            : now.Record == stood.Record ? $"{now.Name} is at version {SolveMacroWords.Number(now.Version)} now. Press again." : $"The chosen macro is {now.Name} now, not {stood.Name}. Press again.";
    }

    // The place of a role as the solve has it, by the name that a copy gives it in Holds.
    public int? RoleAt(string role) => role switch { "target" => roles.Shown?.Target?.Place.Position, "buffer_a" => roles.Shown?.A?.Position, "buffer_b" => roles.Shown?.B?.Position, _ => null };

    // What every press that sends something needs: a solve, Jumble off and no key before it.
    private string? Ready()
    {
        Fresh();
        return Present == null ? SessionRows.NoSession : host.Prepare() ?? (Present == null ? SessionRows.NoSession : Off ? Stencil.JumbleOn : null);
    }

    // ----- the shelf -----

    // A press on a tile: the macro is the chosen one, in this row.
    public string? Choose(string key, UserEvent by)
    {
        Fresh();
        if (Shelf.Rows.SelectMany(row => row.Tiles).FirstOrDefault(tile => tile.Key == key) is not { } chosen) return Carry(SolveMacros.NoMacro);
        Shelf.Choose(key);
        return Select(chosen.Macro, by);
    }
    // The arrow keys on the shelf.
    public string? Move(int dx, int dy, UserEvent by) { Fresh(); return Shelf.Move(dx, dy) ? Select(Shelf.At!.Macro, by) : null; }

    private string? Select(SolveMacro macro, UserEvent by)
    {
        choices++;
        if (selecting == null && Macros.Chosen.Stands && Macros.IsChosen(macro)) return Carry(null);
        SentCall sent = host.Send(SelectRow, $"{{\"macro\":{macro.Reference}}}", by); string? why = SolveHistory.NotRun(sent);
        // The engine says which one is chosen, also after a refusal (Chose). Until then nothing is done with the macro of before.
        if (why == null) { (choosing, selecting) = (macro.Record, sent.State == SentState.Running ? sent : null); }
        // Also where nobody knows what became of it.
        Macros.Chosen.Due();
        return Carry(why);
    }

    // Space: the chosen macro is marked, or its mark is taken away.
    public string? Mark() { Fresh(); if (Shelf.At is not { } at) return Carry(SolveMacroWords.NoneChosen); Asked = null; Macros.ToggleMark(at.Macro.Record); return null; }

    // The solver's own words on the chosen macro, kept with its tile (macro.metadata.set).
    public const int NoteLength = 1000;
    public string? Note(string text, UserEvent by)
    {
        if ((Ready() ?? Current()) is { } not) return Not(not);
        if (Sockets.Gone is { } gone) return Not(gone);
        if (Sockets.Macro is not { } macro) return Not(SolveMacroWords.NoneChosen);
        string tile = macro.Tile is { } has ? $"{{\"lit\":{SolveMacroWords.Number(has.Lit)},\"colour\":{SolveMacroWords.Number(has.Colour)}}}" : "null";
        return Not(SolveHistory.NotRun(host.Send(MacroTiles.Row, $"{{\"macro\":{macro.Reference},\"metadata\":{{\"tile\":{tile},\"note\":{System.Text.Json.JsonSerializer.Serialize(text.Trim())}}}}}", by)));
    }

    // ----- the hand -----

    // L on a tile, "Lay", or a tile that is dragged onto a view (drag).
    public string? Lay(UserEvent by, bool drag = false, string? key = null)
    {
        Fresh();
        // Without a key it is for the chosen macro, and the shelf may still show another one. A tile that was pressed just now is the newest choice.
        if (key == null && Present != null && (choosing == null || choosing != Shelf.At?.Macro.Record))
        {
            string? at = Shelf.At?.Macro.Record, not = Off ? Stencil.JumbleOn : Current();
            if (!Off && Macros.Chosen is { Stands: true, Shown.Macro: { } chosen } && chosen.Record != at)
                return not != null ? Not(not) : Shelf.At?.Macro.Record == chosen.Record ? Not($"The chosen macro is {chosen.Name}. Press again.")
                    : Macros.List.Whole ? Not($"{chosen.Name} is not among the tiles that the shelf shows.") : Lacks(SolveMacros.Again);
            if (not != null && at == null) return Not(not);
        }
        Typed = "";
        ShelfRow? row = Shelf.Rows.FirstOrDefault(one => one.Tiles.Any(tile => tile.Key == (key ?? Shelf.At?.Key)));
        if (row?.Tiles.First(tile => tile.Key == (key ?? Shelf.At?.Key)) is not { } tile) return Carry(SolveMacroWords.NoneChosen);
        bool taken = Stencil.Lift(tile.Macro, row.Orbit, by, drag); held = null;
        string? missed = Stencil.Missed ?? (Copies.Waits ? $"{Copies.Macro!.Name} was not previewed: a macro was taken in hand before its copies were read." : null);
        Told = missed; Copies.Close(); Follow();
        return Carry(taken ? null : Both(missed, Stencil.Why));
    }

    // A key while a macro is in hand or copies are shown: whether it was theirs. echo: the key is held down and repeats.
    public bool Key(HandKey key, string view, UserEvent by, bool echo = false)
    {
        if (Stencil.Macro == null) return Copies.Macro != null && Through(key, by, echo);
        if (key == HandKey.Esc) { if (echo) return true; if (Typed.Length > 0) Typed = ""; else Away(); Safe.Raise(Changed); return true; }
        // One that was let go waits for its turns, and has no key but Esc.
        if (!Stencil.InHand) return false;
        switch (key)
        {
            case HandKey.Enter when echo: break;
            // A number that is typed names a cell, and Enter goes there: it lets nothing go.
            case HandKey.Enter when Typed.Length > 0: if (Stencil.Cell(Typed)) Typed = ""; break;
            case HandKey.Enter: LetGo(by); break;
            case HandKey.Rub: Typed = Typed.Length > 0 ? Typed[..^1] : ""; break;
            case HandKey.Next or HandKey.Before: Typed = ""; Stencil.Copies(key == HandKey.Next ? 1 : -1); break;
            default: Typed = ""; (int dx, int dy) = key switch { HandKey.Left => (-1, 0), HandKey.Right => (1, 0), HandKey.Up => (0, -1), _ => (0, 1) }; Stencil.Arrow(view, dx, dy); break;
        }
        Follow(); Safe.Raise(Changed);
        return true;
    }

    private bool Through(HandKey key, UserEvent by, bool echo)
    {
        switch (key)
        {
            case HandKey.Esc: Away(); return true;
            case HandKey.Next or HandKey.Before when Copies.Shown != null: Wheel(key == HandKey.Next ? 1 : -1); return true;
            case HandKey.Enter when Copies.Shown != null: if (!echo) LetGo(by); return true;
            default: return false;
        }
    }

    // A letter that is typed while a macro is in hand: the number of a cell, with or without its C. Whether it was taken.
    public bool Type(char letter)
    {
        if (!Stencil.InHand || !(char.IsAsciiDigit(letter) || letter is 'c' or 'C' && Typed.Length == 0)) return false;
        string typed = Typed + char.ToUpperInvariant(letter);
        if (typed.Length <= (typed[0] == 'C' ? CellLetters : CellLetters - 1)) { Typed = typed; Safe.Raise(Changed); }
        return true;
    }

    public bool Wheel(int way)
    {
        if (!(Stencil.InHand ? Stencil.Wheel(way) : Copies.Pass(way))) return false;
        Follow(); Safe.Raise(Changed);
        return true;
    }

    // The release of a drag, a press in a view, and Enter: what is shown becomes a preview as soon as its turns are read.
    public bool LetGo(UserEvent by)
    {
        // What had no part in a copy that the sockets showed is still to be said when it goes.
        string? told = Copies.Shown != null ? Told : null; bool any = Stencil.InHand || Copies.Shown != null;
        Fresh();
        // The copies that the sockets show are of the chosen macro. Where another one is chosen by now they go, and none of them goes out.
        if (!Stencil.InHand && Copies.Shown != null && Current() is { } not) { Not(not); if (Copies.Shown != null) { Told = told; Safe.Raise(Changed); } return false; }
        held = null;
        bool gone = Stencil.InHand ? Stencil.LetGo(by) : Copies.Shown != null && Release(by);
        Follow();
        if (gone) Told = told; else if (any && Off) Say(Stencil.JumbleOn);
        Safe.Raise(Changed);
        return gone;
    }

    private bool Release(UserEvent by)
    {
        if (Copies.Take() is not var (macro, position, copy, edition) || !Stencil.LetGo(macro, position, copy, by)) return false;
        held = edition;
        return true;
    }

    // A newer preview takes the place of what is in hand or was let go. What to say of one that was let go and had not gone out, or null.
    private string? Drop()
    {
        string? gone = (Stencil.InHand ? null : Stencil.Macro ?? (Copies.Waits ? Copies.Macro : null)) is { } macro ? $"{macro.Name} was not previewed: another preview was asked for before its turns were read." : null;
        Away();
        return gone;
    }

    // Esc, the right button and a window that loses the focus: nothing is in hand and nothing goes out. A drawer that closes leaves the hand as it is.
    public bool Away()
    {
        Typed = ""; held = null;
        bool was = Stencil.PutBack() | Copies.Close();
        Follow(); Safe.Raise(Changed);
        return was;
    }

    // ----- the sockets -----

    // Tab and Shift+Tab among the sockets. False at the end: the focus goes on to what stands behind them.
    public bool Tab(int way)
    {
        IReadOnlyList<SocketRow> rows = Sockets.Rows; int at = rows.ToList().FindIndex(row => row.Name == Socket), to = at < 0 ? way > 0 ? 0 : rows.Count - 1 : at + Math.Sign(way);
        Socket = to >= 0 && to < rows.Count ? rows[to].Name : null; Safe.Raise(Changed);
        return Socket != null;
    }
    public void At(string? socket) { Socket = Sockets.Rows.Any(row => row.Name == socket) ? socket : null; Safe.Raise(Changed); }

    // Enter in a socket: what is typed there, otherwise the piece that the solver chose.
    public string? Enter()
    {
        Fresh();
        if (Sockets.Rows.FirstOrDefault(row => row.Name == Socket) is not { } row) return Carry(Sockets.NotIts);
        bool taken;
        if (row.Typed != null) taken = Sockets.Enter(row.Name);
        else if (row.Of.Kind == SocketKind.Value) return Carry(SocketValue.Takes(row.Of.Type!.Value));
        else if (host.Chosen is not { } place) return Carry(SolveStrip.ChooseFirst);
        else taken = Sockets.Plug(row.Name, place);
        Follow();
        return Carry(taken ? null : Sockets.Rows.FirstOrDefault(one => one.Name == row.Name)?.Why);
    }

    // What a drag brings onto a socket: a place by its name or number, or a sticker of the chosen piece out of a view (ViewDrag), whose place is meant.
    private const string OfThePiece = "sticker(";
    public bool Brings(string dragged) => dragged.StartsWith(OfThePiece, StringComparison.Ordinal) ? host.Chosen != null : placeOf(dragged) != null;
    public string? Drop(string socket, string dragged)
    {
        Fresh();
        if ((dragged.StartsWith(OfThePiece, StringComparison.Ordinal) ? host.Chosen : placeOf(dragged)) is not { } place) return Carry(Sockets.NoPlace);
        bool taken = Sockets.Plug(socket, place); Follow();
        return Carry(taken ? null : Sockets.Rows.FirstOrDefault(one => one.Name == socket)?.Why ?? Sockets.NotIts);
    }

    public string? Add(SocketKind role, UserEvent by) => Set(() => Sockets.Add(role, by));
    public string? Add(string name, SocketType type, UserEvent by) => Set(() => Sockets.Add(name, type, by));
    public string? Remove(string name, UserEvent by) => Set(() => Sockets.Remove(name, by));
    public string? Reorder(string name, int way, UserEvent by) => Set(() => Sockets.Move(name, way, by));

    // One change of the list, which goes out whole. So it is made of the list that the engine keeps, and never of one before the last change.
    private string? Set(Func<SocketSend?> change)
    {
        Fresh();
        if (Present == null) return Carry(SessionRows.NoSession);
        if (host.Prepare() is { } busy) return Not(busy);
        string? list = Sockets.Macro?.Sockets;
        if (Current() is { } not) return Not(not);
        if (Sockets.Macro is not { } macro) return Not(SolveMacroWords.NoneChosen);
        if (Sockets.Gone is { } gone) return Not(gone);
        if (setting || macro.Sockets != list) return Not(SocketsRead);
        // What an earlier change was refused for is not said of this one.
        Sockets.Answered(null);
        if (change() is not { } send) return Not(Sockets.Why);
        setting = true;
        SentCall sent = host.Send(send.Row, send.Args, send.By);
        if (sent.State != SentState.Running) setting = false;
        string? why = SolveHistory.NotRun(sent);
        // What became of it is not told for certain, or the receipt is still on its way: the list is read again before another one goes out.
        Macros.Chosen.Due();
        Sockets.Answered(why);
        return Not(why);
    }

    // "Preview" beside the sockets. With copies shown it lets the shown one go; otherwise the copies through the sockets' places are read.
    public string? Preview(UserEvent by)
    {
        if (Copies.Shown != null && Stencil.Macro == null) return LetGo(by) ? null : Why;
        if ((Ready() ?? Current()) is { } not) return Not(not);
        if (SocketCopies.WhyNot(Sockets, out IReadOnlyList<int> places) is { } why) return Not(why);
        SolveMacro macro = Sockets.Macro!; bool roled = Sockets.Rows.Any(row => row.Of.Kind != SocketKind.Value);
        // What the solver sees in the sockets is of the roles before the last change.
        if (roled && !roles.Stands) return Not(roles.Untold?.Why ?? RolesRead);
        if (roled && places.Count == 0) return Not(SocketCopies.NothingIn);
        string? apart = SocketCopies.Apart(Sockets);
        if (!roled) return Alone(by, apart);
        string? gone = Drop();
        // That older copies went is over with the new ones.
        if (Why == SocketCopies.Changed) Over();
        Copies.Begin(macro, places, Sockets.Edition, by); Told = Both(gone, apart);
        return Not(null);
    }

    // The chosen macro as it is, and the row of steps stays.
    public string? Alone(UserEvent by) => (Ready() ?? Current()) is { } not ? Not(not) : Alone(by, null);
    private static string? Both(string? one, string? other) => one == null ? other : other == null ? one : one + (one.EndsWith('.') ? " " : ". ") + other;
    private string? Alone(UserEvent by, string? told)
    {
        if (Sockets.Gone is { } gone) return Not(gone);
        if (Sockets.Macro is not { } macro) return Not(SolveMacroWords.NoneChosen);
        if (macro.Refusal?.Why is { } refused) return Not(refused);
        // Otherwise the older press would go out behind this one and stand in its place.
        string? before = Drop();
        string? why = Sent(null, $"{{\"draft\":{{\"macro\":{macro.Reference}}}}}", by, MacroCopy.Of(macro));
        if (why != null) return Not(Both(before, why));
        Told = Both(before, told);
        return Not(null);
    }

    // ----- a kept copy -----

    // The copy in hand or shown, otherwise the one that was previewed last. Null: there is none.
    public MacroCopy? Kept => Stencil.Macro is { } macro && (Stencil.Shown ?? Stencil.Held) is { } copy ? new(macro, copy.Rotation, copy.Turns) : Copies.Shown is { } shown ? new(Copies.Macro!, shown.Rotation, shown.Turns) : Previewed;

    // What "Keep as macro" would save, with its turns, before the press; typed: the reference word, or null for the one marked macro.
    public (KeepOffer? Offer, string? Why) Offer(KeepWay way, string? typed = null)
    {
        if (way == KeepWay.Copy) return Kept is { } copy ? (MacroKeeps.Copy(copy), null) : (null, NoCopy);
        if (Unread is { } unread) return (null, unread);
        if (Sockets.Gone is { } gone) return (null, gone);
        if (Sockets.Macro is not { } macro) return (null, SolveMacroWords.NoneChosen);
        if (macro.Refusal?.Why is { } refused) return (null, refused);
        if (way == KeepWay.Inverse) return (MacroKeeps.Inverse(macro), null);
        if (!string.IsNullOrWhiteSpace(typed))
        {
            (string? word, _, int turns, string? why) = SolveMacros.ParseWord(typed);
            // A word of the Jumble menu is none of these, and how many turns it has is the engine's to say.
            return why != null ? (null, why) : typed.TrimStart().StartsWith("word", StringComparison.Ordinal) ? (MacroKeeps.After(macro, word!, turns), null) : (null, BadReference);
        }
        // The word that the solver keeps as their reference comes first, and then the one marked macro.
        if (Checks.Reference is { } kept) return kept.Why is { } unfit ? (null, unfit) : (MacroKeeps.After(macro, kept.Word, kept.Turns ?? 0), null);
        (IReadOnlyList<SolveMacro> others, string? not) = Others(macro);
        return not != null ? (null, not) : others is [{ Refusal: null, Word: { } of } one] ? (MacroKeeps.After(macro, one.Reference, of.Length), null) : (null, BadReference);
    }

    // The press. It is for the offer that the solver saw: another one by now is not saved in its place.
    public string? Keep(KeepOffer saw, KeepWay way, UserEvent by, string? typed = null)
    {
        // A copy is of the macro that it was made of, whatever is chosen.
        if (Ready() is { } not) return Not(not);
        if (way != KeepWay.Copy && Current() is { } other) return Lacks(other);
        if (Keeps.Runs) return Not(MacroKeeps.Busy);
        (KeepOffer? offer, string? why) = Offer(way, typed);
        if (offer == null) return Lacks(why);
        if (offer != saw) return Not(SolveMacros.NotAsked);
        // Only a library that is read whole says which macro is the new one.
        if (!Macros.List.Whole) return Lacks(Macros.List.Untold?.Why ?? SolveMacros.NamesUnread);
        choicesAtKeep = choices; Keeps.Begin(offer, Macros.List.Shown!.Macros.Select(macro => macro.Record), by);
        return Not(null);
    }

    private void Found()
    {
        (SolveMacro? made, UserEvent by) = Keeps.Find(Macros.List.Shown!.Macros);
        if (made == null) { Say(MacroKeeps.NotFound); return; }
        string told = $"Kept as {made.Name}, {SolveHistory.Counted(made.Word?.Length ?? 0, "turn")}";
        // The new macro is the chosen one, unless the solver chose another one meanwhile.
        if (choices == choicesAtKeep && Select(made, by) != null) return;
        (Why, Told) = (null, told); Safe.Raise(Changed);
    }

    // ----- a combination -----

    // The marked macros but the chosen one, in the order of their marks.
    private (IReadOnlyList<SolveMacro> Others, string? Why) Others(SolveMacro first)
    {
        string[] marked = Macros.Marked.Where(record => record != first.Record).ToArray();
        if (!Macros.List.Stands) return ([], Macros.List.Untold?.Why ?? SolveMacros.Again);
        SolveMacro?[] found = marked.Select(record => Macros.List.Shown!.Macros.FirstOrDefault(macro => macro.Record == record)).ToArray();
        // None is left out without a word. The mark of one that is gone goes as soon as the library is read whole.
        return found.All(one => one != null) ? (found.OfType<SolveMacro>().ToArray(), null) : ([], SolveMacros.NamesUnread);
    }

    // What "Combine" would put into the row, in words and with its turns.
    public (CombineOffer? Offer, string? Why) Combined(Composition how)
    {
        if (Unread is { } unread) return (null, unread);
        if (Sockets.Gone is { } gone) return (null, gone);
        if (Sockets.Macro is not { } first) return (null, SolveMacroWords.NoneChosen);
        (IReadOnlyList<SolveMacro> others, string? why) = how == Composition.Inverse ? ([], null) : Others(first);
        return why != null ? (null, why) : MacroCombine.Of(how, first, others);
    }

    // The first press. Into an empty row it goes at once; what stands there goes only after a question.
    public string? Combine(Composition how, UserEvent by)
    {
        Asked = null;
        if (Ready() is { } not) return Not(not);
        if (Current() is { } other) return Lacks(other);
        (CombineOffer? offer, string? why) = Combined(how);
        if (offer == null) return Lacks(why);
        if (host.Loose) return Not(StepsModel.LooseFirst);
        if (!Macros.Draft.Stands) return Lacks(Macros.Draft.Untold?.Why ?? SolveMacros.Again);
        if (MacroCombine.Stands(Macros.Draft.Shown!) is not { } stands) return Compose(offer, by);
        Asked = MacroCombine.Ask(offer, stands);
        return Not(null);
    }

    // The second press, for the question that stands on the screen and for no other.
    public string? Agree(CombineQuestion saw, UserEvent by)
    {
        if ((Ready() ?? Current()) is { } not) return Not(not);
        if (Asked is not { Drawn: true } asked || asked.Offer != saw.Offer || asked.Text != saw.Text) return Not(SolveMacros.NotAsked);
        // The second half of a double click agrees to nothing.
        if (clock() - asked.At < SolveMacros.Deliberate) { Asked = asked with { At = clock() }; return Not(SolveMacros.NotAsked); }
        if (host.Loose) { Asked = null; return Not(StepsModel.LooseFirst); }
        return Compose(asked.Offer, by);
    }
    public void Stay() { Fresh(); Asked = null; Safe.Raise(Changed); }

    private string? Compose(CombineOffer offer, UserEvent by)
    {
        Asked = null;
        SentCall sent = host.Send(MacroCombine.Row, offer.Args, by);
        string? why = SolveHistory.NotRun(sent);
        if (why == null && sent.Receipt != null) Told = $"In the row of steps now: {offer.Words}. One step back of the desk brings back what stood there.";
        return Carry(why);
    }

    // ----- what the engine says of the macros, and the reference -----

    // Why "Compare" has nothing to compare, or null; the other one is the one marked macro.
    public string? NoCompare => Unread ?? Sockets.Gone ?? (Sockets.Macro is { } first ? Others(first) is var (others, why) && why != null ? why : others.Count == 1 ? null : MacroChecks.OneOther : SolveMacroWords.NoneChosen);
    public string? Compare(UserEvent by) => Of((macro, press) => NoCompare is { } not ? not : Checks.Compare(macro, Others(macro).Others[0], press), by);
    public string? Check(UserEvent by) => Of((macro, press) => Checks.Check([macro], press), by);
    public string? HoldAgainst(UserEvent by) => Of(Checks.Hold, by);
    public string? Refer(UserEvent by) => Of((macro, press) => macro.Refusal?.Why ?? Checks.Keep(macro.Reference, press), by);
    // The turns of the history from one entry to another, as the history names them.
    public string? Refer(long first, long last, UserEvent by) => Not(Ready() ?? Checks.Keep($"{{\"history\":{{\"first\":{first},\"last\":{last}}}}}", by));
    // All macros of the shelf, a filter or not, in the order of their names.
    public string? CheckShelf(UserEvent by) => Ready() is { } not ? Not(not) : Macros.List is { Whole: true, Shown: { } all } ? Not(Checks.Check(all.Macros, by)) : Lacks(Macros.List.Untold?.Why ?? SolveMacros.NamesUnread);
    private string? Of(Func<SolveMacro, UserEvent, string?> does, UserEvent by) => (Ready() ?? Current()) is { } not ? Lacks(not) : Sockets.Gone is { } gone ? Not(gone) : Sockets.Macro is { } macro ? Not(does(macro, by)) : Not(SolveMacroWords.NoneChosen);

    // ----- the last buffer -----

    // Previews the construction that the solver named, from the stars that its check gave.
    public string? PreviewLast(UserEvent by)
    {
        if (Ready() is { } not) return Not(not);
        if (Last.Recipe is not { } recipe) return Not(LastBuffer.CheckFirst);
        string? before = Drop();
        return Not(Both(before, Sent(null, $"{{\"draft\":{{\"recipe\":{recipe}}}}}", by, null)));
    }
    public string? CheckLast(UserEvent by) => Not(Ready() ?? Last.Check(by));
    public string? KeepLast(UserEvent by) => Not(Ready() ?? Last.Keep(by));

    // ----- the source -----

    // Where the slider of the views stands in the source, or null where the preview there is not of what the source shows.
    public SourceSpot? Live(ulong preview, int turn) => previewed is { Preview: { } id } last && id == preview && last.Copy?.Is(Source.Of) == true ? Source.At(turn) : null;
}
public enum KeepWay { Copy, Inverse, Reference }
