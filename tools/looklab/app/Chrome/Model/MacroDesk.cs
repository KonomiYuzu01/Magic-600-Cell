using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Window package P6, P6.1: the one place that joins the library, the shelf, the sockets and the hand of a solve, with what the solver makes
// of a macro: a copy through the sockets' places, a kept copy, a combination, its source. It asks the session at most once a frame, for
// the hand first, then for the sockets' copies, the roles, the library and the source. It acts on the solver's press alone: nothing here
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
    // A press was refused for something that is not read, perhaps with the shelf out of sight: it is then read once.
    private bool needed;
    private (MacroCopy Copy, ulong? Preview, ulong? Job)? previewed;
    private bool syncing;

    public MacroDesk(IMacroDeskHost host, StencilPlaces places, Func<string, int?> placeOf, Func<long> clock, int limit = StencilRequests.PageLimit)
    {
        (this.host, this.clock, once) = (host, clock, new(host));
        Macros = new(clock: clock); Sockets = new(placeOf); Stencil = new(places, () => roles.Shown?.Target?.Place.Position, limit); Copies = new(places.Orbit, limit);
        foreach (Action<Action> heard in new Action<Action>[] { on => Macros.Changed += on, on => Shelf.Changed += on, on => Sockets.Changed += on, on => Stencil.Changed += on }) heard(() => Safe.Raise(Changed));
    }

    public SolveMacros Macros { get; }
    public Shelf Shelf { get; } = new();
    public Sockets Sockets { get; }
    public Stencil Stencil { get; }
    public SocketCopies Copies { get; }
    public MacroKeeps Keeps { get; } = new();
    public MacroSource Source { get; } = new();
    public SolveMoment? Present { get; private set; }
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
            if (previewed == null) Why = Refusal(receipt) ?? SolveAction.NotNow;
        }
        if (Keeps.Take(receipt) is { } refused) Why = refused;
        Macros.Take(receipt); Stencil.Take(receipt); Sockets.Take(now); Follow();
        Safe.Raise(Changed);
    }

    private static string? Refusal(CommandReceipt receipt) => SolveHistory.NotRun(new(SentState.Ended) { Receipt = receipt });

    private void Forget()
    {
        (Why, Told, Asked, Typed, Socket, previewed, held, setting, choosing, needed) = (null, null, null, "", null, null, null, false, null, false);
        roles.Forget(); Copies.Close(); Keeps.Forget(); Source.Forget();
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
        }
        Roles();
        if (needed && (Macros.List.Whole || Macros.List.Untold != null) && !Macros.Chosen.Wants && !Macros.Draft.Wants) needed = false;
        bool seen = shelf || source || Keeps.Runs || needed; Macros.Whole = shelf || Keeps.Runs || needed;
        Macros.Step(once, seen, waits || once.Asked);
        Follow();
        if (source && !waits && !once.Asked && Present is { } present && Source.Step(once, present, now)) Safe.Raise(Changed);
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
        // Since the press the solver, another part or a key that was on its way may have changed what stands in the sockets.
        Sent(why ?? (of != null && of != Sockets.Edition ? SocketCopies.Changed : null), sent.Args, sent.By, new(macro!, copy!.Rotation, copy.Turns));
    }

    private void Sent(string? why, string args, UserEvent by, MacroCopy copy)
    {
        string? opening = Present?.Opening;
        if (why == null)
        {
            string? said = Why;
            SentCall sent = host.Send(PreviewRow, args, by);
            why = SolveHistory.NotRun(sent);
            // What ended an older preview meanwhile is not said of this one. A refusal may be for a macro that changed out of sight.
            if (why == null) Why = said; else needed = true;
            if (why == null && Present?.Opening == opening) previewed = (copy, sent.Receipt?.Preview, sent.Receipt == null ? sent.Job : null);
        }
        Carry(why);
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
            if (Macros.Chosen.Stands) { string? pressed = choosing; choosing = null; Chose(Macros.Chosen.Shown!, pressed); }
            if (Macros.DropMarks()) Say(MarkGone);
            Copies.Follow(Sockets.Edition);
            if (Copies.Ended() is { } ended) Say(ended);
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
            Sockets.Open(null); Say(lost.Why);
        }
        else if (now == null && choice.Gone != null)
        {
            // It changed or went since it was chosen: what is plugged in stays to be seen, and nothing can be done with it.
            SolveMacro? other = Macros.List.Stands ? Macros.List.Shown!.Macros.FirstOrDefault(macro => macro.Record == Sockets.Macro?.Record) : null;
            if (other != null || Macros.List.Whole) Sockets.Follow(other);
        }
        else if ((now?.Record, now?.Version) != (Sockets.Macro?.Record, Sockets.Macro?.Version)) Sockets.Open(now);
        else if (now != null) Sockets.Follow(now);
        if (Shelf.At?.Macro.Record == now?.Record || now == null && choice.Gone != null) return;
        // A tile of it that a filter hides is not there, and the solver's choice stands all the same.
        ShelfTile? tile = now == null ? null : Shelf.Rows.SelectMany(row => row.Tiles).FirstOrDefault(one => one.Macro.Record == now.Record);
        if (tile != null || Shelf.At != null) Shelf.Choose(tile?.Key);
    }

    // ----- a press -----

    private string? Carry(string? why) { Why = why ?? Why; if (why != null) Told = null; Safe.Raise(Changed); return why; }
    private void Say(string why) => Carry(why);
    // A refusal that may be for something that is not read: with the shelf out of sight it is read once, so that the same press can go out.
    private string? Lacks(string? why) { needed = true; Macros.ReadAgain(); return Carry(why); }
    // Why nothing can be done with the chosen macro yet, or null: what stands in the sockets is then not the solver's last choice.
    private string? Unread => choosing != null || Sockets.Macro == null && !Macros.Chosen.Stands ? Macros.Chosen.Untold?.Why ?? ChoiceRead : null;
    private void Fresh() => (Why, Told) = (null, null);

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
        if (Macros.Chosen.Stands && Macros.IsChosen(macro)) return Carry(null);
        string? why = SolveHistory.NotRun(host.Send(SelectRow, $"{{\"macro\":{macro.Reference}}}", by));
        // The engine says which one is chosen, also after a refusal (Chose). Until then nothing is done with the macro of before.
        if (why == null) { choosing = macro.Record; Macros.Chosen.Due(); }
        return Carry(why);
    }

    // Space: the chosen macro is marked, or its mark is taken away.
    public string? Mark() { Fresh(); if (Shelf.At is not { } at) return Carry(SolveMacroWords.NoneChosen); Asked = null; Macros.ToggleMark(at.Macro.Record); return null; }

    // ----- the hand -----

    // L on a tile, "Lay", or a tile that is dragged onto a view (drag).
    public string? Lay(UserEvent by, bool drag = false, string? key = null)
    {
        Fresh(); Typed = "";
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
        string? told = Copies.Shown != null ? Told : null;
        Fresh(); (held, Told) = (null, told);
        bool gone = Stencil.InHand ? Stencil.LetGo(by) : Copies.Shown != null && Release(by);
        Follow(); Safe.Raise(Changed);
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

    public string? Add(SocketKind role, UserEvent by) => Set(() => Sockets.Add(role, by));
    public string? Add(string name, SocketType type, UserEvent by) => Set(() => Sockets.Add(name, type, by));
    public string? Remove(string name, UserEvent by) => Set(() => Sockets.Remove(name, by));
    public string? Reorder(string name, int way, UserEvent by) => Set(() => Sockets.Move(name, way, by));

    // One change of the list, which goes out whole. So it is made of the list that the engine keeps, and never of one before the last change.
    private string? Set(Func<SocketSend?> change)
    {
        Fresh();
        if (Present == null) return Carry(SessionRows.NoSession);
        if (host.Prepare() is { } busy) return Carry(busy);
        if (Unread is { } unread) return Lacks(unread);
        if (Sockets.Macro is not { } macro) return Carry(SolveMacroWords.NoneChosen);
        if (Sockets.Gone is { } gone) return Carry(gone);
        if (setting || !Macros.Chosen.Stands || Macros.Chosen.Shown?.Macro is not { } kept || (kept.Record, kept.Version, kept.Sockets) != (macro.Record, macro.Version, macro.Sockets)) return Lacks(SocketsRead);
        // What an earlier change was refused for is not said of this one.
        Sockets.Answered(null);
        if (change() is not { } send) return Carry(Sockets.Why);
        setting = true;
        SentCall sent = host.Send(send.Row, send.Args, send.By);
        if (sent.State != SentState.Running) setting = false;
        string? why = SolveHistory.NotRun(sent);
        // What became of it is not told for certain, or the receipt is still on its way: the list is read again before another one goes out.
        Macros.Chosen.Due();
        Sockets.Answered(why);
        return Carry(why);
    }

    // "Preview" beside the sockets. With copies shown it lets the shown one go; otherwise the copies through the sockets' places are read.
    public string? Preview(UserEvent by)
    {
        if (Copies.Shown != null && Stencil.Macro == null && Unread == null) { LetGo(by); return Why; }
        if (Ready() is { } not) return Carry(not);
        if (Unread is { } unread) return Lacks(unread);
        if (SocketCopies.WhyNot(Sockets, out IReadOnlyList<int> places) is { } why) return Carry(why);
        SolveMacro macro = Sockets.Macro!; bool roled = Sockets.Rows.Any(row => row.Of.Kind != SocketKind.Value);
        // What the solver sees in the sockets is of the roles before the last change.
        if (roled && !roles.Stands) return Carry(roles.Untold?.Why ?? RolesRead);
        if (roled && places.Count == 0) return Carry(SocketCopies.NothingIn);
        string? apart = SocketCopies.Apart(Sockets);
        if (!roled) return Alone(by, apart);
        string? gone = Drop();
        Copies.Begin(macro, places, Sockets.Edition, by); Told = Both(gone, apart);
        return Carry(null);
    }

    // The chosen macro as it is, and the row of steps stays.
    public string? Alone(UserEvent by) => Ready() is { } not ? Carry(not) : Alone(by, null);
    private static string? Both(string? one, string? other) => one == null ? other : other == null ? one : one + " " + other;
    private string? Alone(UserEvent by, string? told)
    {
        if (Unread is { } unread) return Lacks(unread);
        if (Sockets.Gone is { } gone) return Carry(gone);
        if (Sockets.Macro is not { } macro) return Carry(SolveMacroWords.NoneChosen);
        if (macro.Refusal?.Why is { } refused) return Carry(refused);
        // Otherwise the older press would go out behind this one and stand in its place.
        string? before = Drop();
        Sent(null, $"{{\"draft\":{{\"macro\":{macro.Reference}}}}}", by, MacroCopy.Of(macro));
        if (Why == null) { Told = Both(before, told); return null; }
        return Carry(Both(before, Why));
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
        (IReadOnlyList<SolveMacro> others, string? not) = Others(macro);
        return not != null ? (null, not) : others is [{ Refusal: null, Word: { } of } one] ? (MacroKeeps.After(macro, one.Reference, of.Length), null) : (null, BadReference);
    }

    // The press. It is for the offer that the solver saw: another one by now is not saved in its place.
    public string? Keep(KeepOffer saw, KeepWay way, UserEvent by, string? typed = null)
    {
        if (Ready() is { } not) return Carry(not);
        if (Keeps.Runs) return Carry(MacroKeeps.Busy);
        (KeepOffer? offer, string? why) = Offer(way, typed);
        if (offer == null) return Lacks(why);
        if (offer != saw) return Carry(SolveMacros.NotAsked);
        // Only a library that is read whole says which macro is the new one.
        if (!Macros.List.Whole) return Lacks(Macros.List.Untold?.Why ?? SolveMacros.NamesUnread);
        choicesAtKeep = choices; Keeps.Begin(offer, Macros.List.Shown!.Macros.Select(macro => macro.Record), by);
        return Carry(null);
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
        if (Ready() is { } not) return Carry(not);
        (CombineOffer? offer, string? why) = Combined(how);
        if (offer == null) return Lacks(why);
        if (host.Loose) return Carry(StepsModel.LooseFirst);
        if (!Macros.Draft.Stands) return Lacks(Macros.Draft.Untold?.Why ?? SolveMacros.Again);
        if (MacroCombine.Stands(Macros.Draft.Shown!) is not { } stands) return Compose(offer, by);
        Asked = MacroCombine.Ask(offer, stands);
        return Carry(null);
    }

    // The second press, for the question that stands on the screen and for no other.
    public string? Agree(CombineQuestion saw, UserEvent by)
    {
        if (Ready() is { } not) return Carry(not);
        if (Asked is not { Drawn: true } asked || asked.Offer != saw.Offer || asked.Text != saw.Text) return Carry(SolveMacros.NotAsked);
        // The second half of a double click agrees to nothing.
        if (clock() - asked.At < SolveMacros.Deliberate) { Asked = asked with { At = clock() }; return Carry(SolveMacros.NotAsked); }
        if (host.Loose) { Asked = null; return Carry(StepsModel.LooseFirst); }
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

    // ----- the source -----

    // Where the slider of the views stands in the source, or null where the preview there is not of what the source shows.
    public SourceSpot? Live(ulong preview, int turn) => previewed is { Preview: { } id } last && id == preview && last.Copy.Is(Source.Of) ? Source.At(turn) : null;
}
public enum KeepWay { Copy, Inverse, Reference }
