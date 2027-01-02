using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The History dock of the open solve (ADR-D01.15; K2 wiring package P4). SolveHistory has the rules and the words; this panel
// draws the rows in view and raises the rows of the command table. The newest entry comes first. An entry opens to what can be
// done with it, one at a time, and what cannot be done says why on its control. A question and a refusal stand above the list,
// where no scrolling hides them. The list keeps the solver's place by the number of the entry at the top while it is read again.
public sealed partial class SolveHistoryPanel : VBoxContainer
{
    // How many rows before the last one the next page is asked for.
    private const int Ahead = 8;
    private readonly SolveHistory history;
    private readonly Func<TokenSet> tokens;
    private readonly Func<string, string?> label;
    private readonly HFlowContainer head = new() { Name = "HistoryHead" };
    private readonly Label undoes = Words("HistoryUndoes"), redoes = Words("HistoryRedoes");
    private readonly VBoxContainer said = new() { Name = "HistorySaid" };
    private readonly ScrollContainer scroll;
    // The height that every row has: the taller of a plain and a selected one under these tokens.
    private float tall;
    private TokenSet? measured;
    // Where the entries begin, and the height of the open entry's tools: with them each entry's place is known unbuilt.
    private float top, tools;
    private (int First, int Count) built;
    // How far the solver has scrolled into the entry at the top. Settling: a rebuilt list still has to go back there, for the
    // two frames that its layout takes (from); after them the scroll is the solver's again.
    private double into;
    private bool settling, stale = true, places;
    private ulong from;

    public VBoxContainer List { get; } = new() { Name = "HistoryRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public ScrollContainer Scroll => scroll;
    // The name of the place that the solver marks. The host refuses a name that it cannot keep.
    public LineEdit PlaceName { get; } = new() { Name = "PlaceName", Visible = false, PlaceholderText = "Name of this place", MaxLength = 80, TooltipText = "Enter marks the place, Escape lets go" };
    // Why a row cannot run now, or null (RowGate). The press is the shell's to carry out.
    public Func<string, string?, string?>? Unavailable { get; set; }
    // The macro of a record, for its tile beside its name.
    public Func<string, SolveMacro?>? MacroOf { get; set; }
    // What the next undo (true) and the next redo do, in words.
    public Func<bool, string>? Next { get; set; }
    public event Action<string, string?>? Command;

    public SolveHistoryPanel(SolveHistory history, Func<TokenSet> tokens, Func<string, string?> label)
    {
        (this.history, this.tokens, this.label, Name) = (history, tokens, label, "SolveHistoryPanel");
        AddChild(head); AddChild(undoes); AddChild(redoes); AddChild(new HSeparator()); AddChild(said); AddChild(PlaceName);
        PlaceName.GuiInput += e =>
        {
            if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { PlaceName.AcceptEvent(); Callable.From(history.Stay).CallDeferred(); }
            NameFieldKeys.SubmitLater(PlaceName, e, name => { if (name.Trim() is { Length: > 0 } given) Send(SolveHistory.MarkRow, given); });
        };
        scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        List.AddThemeConstantOverride("separation", 0); scroll.AddChild(List); AddChild(scroll);
        VScrollBar bar = scroll.GetVScrollBar();
        bar.ValueChanged += Moved;
        bar.Changed += Settle;
        scroll.Resized += Follow;
        history.Changed += Refresh;
        // Deferred: a panel that is just entering the tree has no theme yet to be measured with.
        VisibilityChanged += () => { if (IsVisibleInTree() && (stale || !history.Moves.Stands)) Callable.From(Refresh).CallDeferred(); };
    }

    private IReadOnlyList<SolveEntry> Entries => history.Moves.Shown?.Entries ?? Array.Empty<SolveEntry>();
    private int Index(long entry) => Entries.TakeWhile(one => one.Entry > entry).Count();
    private int OpenAt => history.Opened is { } open && Index(open) is var at && at < Entries.Count && Entries[at].Entry == open ? at : -1;
    private double OffsetOf(int index) => top + index * tall + (OpenAt >= 0 && OpenAt < index ? tools : 0);
    // Where the list belongs: at the solver's entry, or at the newest one.
    private double Target => history.Moves.Place is var place && place == 0 ? 0 : OffsetOf(Index(place)) + into;

    // The entries in view, with some to spare on both sides (VirtualRows).
    private (int First, int Count) InView(int spare)
    {
        double view = scroll.Size.Y > 0 ? scroll.Size.Y : tall * LongLists.Unlaid, past = Math.Max(0, (settling ? Target : scroll.ScrollVertical) - top);
        if (OpenAt >= 0 && past > (OpenAt + 1) * tall) past = Math.Max((OpenAt + 1) * tall, past - tools);
        return VirtualRows.Range(Entries.Count, Math.Max(1, tall), past, view, spare);
    }

    public override void _Input(InputEvent input)
    {
        if (!IsVisibleInTree()) return;
        // Let the button finish its click. Scrolling can rebuild the same line.
        if (input is InputEventKey { Pressed: true, Echo: false } or InputEventMouseButton { Pressed: false }
            or InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown }) LeaveRefusal();
    }

    private void LeaveRefusal()
    {
        if (said.GetNodeOrNull<Label>("Refusal") is not { } line || !line.HasMeta("drawn")) return;
        int number = history.RefusalNumber;
        Callable.From(() => history.EndRefusal(number)).CallDeferred();
    }

    // The solver scrolled: the entry at the top is their place, and the end of the list asks for what follows.
    private void Moved(double value)
    {
        if (settling && Engine.GetProcessFrames() <= from + 1) return;
        settling = false;
        LeaveRefusal();
        if (Entries.Count == 0) return;
        int at = tall <= 0 ? 0 : Math.Clamp((int)((value - top) / tall), 0, Math.Max(0, Entries.Count - 1));
        while (at > 0 && OffsetOf(at) > value) at--;
        (int first, int count) = InView(0);
        history.Moves.Seen(at == 0 ? 0 : Entries[at].Entry, Entries[first + count - 1].Entry);
        into = value - OffsetOf(at);
        Follow();
    }

    private void Follow()
    {
        using var lap = Laps.In("history, rows");
        if (!IsInstanceValid(this) || !IsVisibleInTree()) return;
        (int first, int count) = InView(0);
        if (first < built.First || first + count > built.First + built.Count) Refresh(); else More();
    }

    private void More() { if (built.First + built.Count + Ahead >= Entries.Count) history.Moves.More(); }

    // The bar knows its new length, or a frame has passed.
    private void Settle()
    {
        if (!settling || !IsInstanceValid(this)) return;
        double to = Target;
        scroll.ScrollVertical = (int)Math.Round(to);
        if (Math.Abs(scroll.ScrollVertical - to) < 1) settling = false;
    }

    public void Refresh()
    {
        using var lap = Laps.In("history, all");
        if (!IsInstanceValid(this)) return;
        stale = !IsVisibleInTree();
        if (stale) return;
        TokenSet t = tokens(); SolveList list = history.Moves;
        // The keys stay at the compare button that they reached, over the rebuild that its own press causes.
        long? keysAt = GetViewport().GuiGetFocusOwner() is Button { Name: var name } held && name == "Compare" && List.IsAncestorOf(held) && held.HasFocus(true) ? (long)held.GetMeta("entry") : null;
        SessionWidgets.Clear(head); SessionWidgets.Clear(said); SessionWidgets.Clear(List);
        if (!ReferenceEquals(t, measured)) Measure(t);
        Head(t); Said(t, list);
        if (!history.Naming) PlaceName.Text = "";
        bool naming = history.Naming;
        if (naming && !PlaceName.Visible) PlaceName.CallDeferred(Control.MethodName.GrabFocus);
        PlaceName.Visible = naming;
        var above = new VBoxContainer { Name = "HistoryAbove" }; List.AddChild(above);
        if (places) Places(t, above);
        Notices(above, list);
        top = above.GetCombinedMinimumSize().Y;
        above.Resized += () => { top = above.Size.Y; Settle(); };
        if (list.Shown is not { } page) { (built, settling) = (default, false); return; }
        if (list.Place == 0) into = 0;
        settling = list.Place != 0 || scroll.ScrollVertical > 0;
        from = Engine.GetProcessFrames();
        built = InView(2);
        if (built.First > 0) List.AddChild(Room("RowsAbove", OffsetOf(built.First) - top));
        for (int i = built.First; i < built.First + built.Count; i++)
        {
            SolveEntry entry = page.Entries[i];
            List.AddChild(EntryRow(t, page, entry));
            if (history.Opened != entry.Entry) continue;
            Control open = Tools(t, page, entry); List.AddChild(open);
            open.Resized += () => { tools = open.Size.Y; Settle(); };
        }
        int below = page.Entries.Count - built.First - built.Count;
        if (below > 0) List.AddChild(Room("RowsBelow", below * tall + (OpenAt >= built.First + built.Count ? tools : 0)));
        End(t, list, page);
        if (keysAt is { } kept) (List.GetChildren().OfType<Control>().FirstOrDefault(row => row.HasMeta("entry") && (long)row.GetMeta("entry") == kept)?.FindChild("Compare", true, false) as Button)?.GrabFocus();
        Callable.From(Settle).CallDeferred();
        More();
    }

    private void Measure(TokenSet t)
    {
        (measured, tall) = (t, 0);
        float most = 0;
        foreach (bool selected in new[] { false, true })
        {
            Control row = Row(selected, false, "0", "0", SessionWidgets.Tool("fold.closed", "", t, () => { }), SessionWidgets.Tool(PastView.Icon, "", t, () => { })); List.AddChild(row);
            most = Math.Max(most, row.GetCombinedMinimumSize().Y);
        }
        SessionWidgets.Clear(List);
        tall = Math.Max(most, t.Px("row.height"));
    }

    private static Control Room(string name, double height) => new() { Name = name, CustomMinimumSize = new Vector2(0, (float)height) };

    private void Send(string row, string? argument)
    {
        if (RowGate.Why(Unavailable, row, argument) != null) { Refresh(); return; }
        Safe.Raise(Command, row, argument);
    }

    // A control for a row: off, with the reason, while the row cannot run.
    private Button Press(TokenSet t, string row, string tip, string? argument = null, string? place = null, string? text = null, bool textSize = false) =>
        SessionWidgets.Gate(SessionWidgets.RowTool(row, tip, t, Send, argument, place, text, textSize: textSize), Unavailable, row, argument);

    private void Head(TokenSet t)
    {
        SolveHistoryPage? page = history.Moves.Shown;
        head.AddChild(undo = Press(t, SessionRows.Undo, "")); head.AddChild(redo = Press(t, SessionRows.Redo, ""));
        head.AddChild(Press(t, SolveHistory.PartialRow, "Step back one move inside the last entry", SolveHistory.Of(page?.Inside?.Entry ?? page?.At ?? 0)));
        SayNext();
    }

    // What the two do stands under them at every width, so that the buttons themselves never move. The words alone changed: no
    // row of the list is drawn anew for that.
    private Button? undo, redo;
    private static Label Words(string name) => new() { Name = name, AutowrapMode = TextServer.AutowrapMode.WordSmart, ThemeTypeVariation = "DimLabel" };
    public void SayNext()
    {
        if (!IsInstanceValid(this) || undo is not { } back || redo is not { } forth || !IsInstanceValid(back) || !IsInstanceValid(forth)) return;
        (undoes.Text, redoes.Text) = (Next?.Invoke(true) ?? "Undo", Next?.Invoke(false) ?? "Redo");
        StepButtons.Say(back, undoes.Text, RowGate.Tip(Unavailable, SessionRows.Undo, null), "Ctrl+Z");
        StepButtons.Say(forth, redoes.Text, RowGate.Tip(Unavailable, SessionRows.Redo, null), "Ctrl+Y");
    }

    // What the solver has to see wherever the list stands: a jump that stopped, a question, and why a press was not carried out.
    private void Said(TokenSet t, SolveList list)
    {
        var row = new HFlowContainer { Name = "HistoryPlaces" }; said.AddChild(row);
        row.AddChild(Press(t, SolveHistory.MarkRow, "Mark this place in the solve, to return to it later", text: "Mark this place"));
        if (history.Marks.Count > 0) row.AddChild(SessionWidgets.Tool(places ? "fold.open" : "fold.closed", "The places that you marked", t, () => { places = !places; Refresh(); }, $"Marked places ({(history.Marks.Count < SolveRequests.PageLimit ? "" : "the newest ")}{history.Marks.Count})"));
        if (history.Unmarked is { } unread) { said.AddChild(Line("The marked places could not be read: " + unread, "DimLabel")); said.AddChild(ReadAgain()); }
        if (list.Shown?.Rollback is { Target: { } target } stopped && stopped.Landed < stopped.Of)
        {
            said.AddChild(Line(SolveHistoryWords.Stopped(stopped), "AccentLabel"));
            said.AddChild(SessionWidgets.Gate(SessionWidgets.RowTool(SolveHistory.RollRow, "", t, Send, SolveHistory.Of(target), "continue", textSize: true), Unavailable, SolveHistory.RollRow, SolveHistory.Of(target)));
        }
        if (history.Going is { } going) said.AddChild(Line(going, "AccentLabel"));
        if (history.Asked is { } asked) said.AddChild(Question(asked));
        if (history.Refused is { } refused)
        {
            Label line = Line(refused.Why, "AccentLabel");
            line.Name = "Refusal"; line.Draw += () => line.SetMeta("drawn", true);
            said.AddChild(line);
        }
    }

    // The marked places, the newest first, above the entries: one may be at an entry that was undone, or far down.
    private void Places(TokenSet t, Control above)
    {
        foreach (SolveMark mark in history.Marks)
        {
            above.AddChild(Row(false, !mark.Newest, mark.Name, SolveHistoryWords.Detail(mark, TimeZoneInfo.Local), null, Return(t, mark, "Return \u2026")));
            if (mark.Why is { } why) above.AddChild(Line(why, "MicroLabel"));
        }
        above.AddChild(new HSeparator());
    }

    private Button Return(TokenSet t, SolveMark mark, string text) =>
        Press(t, SolveHistory.ReturnRow, $"Return to \u201c{mark.Name}\u201d: {SolveHistory.Counted(mark.Turns, "turn")}", SolveHistory.Of(mark.Saved), text: text, textSize: true);

    // Above the entries: why there are none, and what the host could not record.
    private void Notices(Control above, SolveList list)
    {
        if (list.Shown is { } page)
        {
            if (page.Unrecorded is { } left) above.AddChild(Line(left, "MicroLabel"));
            if (page.Entries.Count == 0) above.AddChild(Line(SolveHistoryWords.None, "DimLabel"));
        }
        else if (list.Untold is { } why) { above.AddChild(Line(SolveHistoryWords.Failed(why), "DimLabel")); above.AddChild(ReadAgain()); }
        else above.AddChild(Line(history.Present == null ? SolveHistoryWords.NoSolve : SolveHistoryWords.Reading, "DimLabel"));
    }

    // Behind the last entry: the start of the solve, or that more is read, or why it is not.
    private void End(TokenSet t, SolveList list, SolveHistoryPage page)
    {
        if (list.Untold is { } why) { List.AddChild(Line(SolveHistoryWords.RestFailed(why), "DimLabel")); List.AddChild(ReadAgain()); }
        else if (page.Next != null) List.AddChild(Line(SolveHistoryWords.Reading, "DimLabel"));
        else List.AddChild(Row(page.At == 0, false, SolveHistoryWords.Start, page.At == 0 ? "now" : " ", null, Compare(t, 0), Roll(t, 0)));
    }

    private static Label Line(string text, string style)
    {
        Label line = ChromeWidgets.Text(text, style); line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.CustomMinimumSize = new Vector2(1, 0);
        return line;
    }

    private Button ReadAgain()
    {
        Button again = ChromeWidgets.Tool(SolveHistoryWords.ReadAgain, SolveHistoryWords.ReadAgain); again.Name = "HistoryReadAgain";
        again.Pressed += history.ReadAgain;
        return again;
    }

    private Control EntryRow(TokenSet t, SolveHistoryPage page, SolveEntry entry)
    {
        bool open = history.Opened == entry.Entry, here = page.At == entry.Entry; string argument = SolveHistory.Of(entry.Entry);
        string marks = string.Concat(history.Marks.Where(one => one.Entry == entry.Entry).Select(one => $"marked \u201c{one.Name}\u201d \u00b7 "));
        string detail = marks + SolveHistoryWords.Detail(entry, TimeZoneInfo.Local) + (here ? " \u00b7 now" : "");
        Control row = Row(here, entry.State is not ("applied" or "not_undoable"), SolveHistoryWords.Name(entry, label), detail,
            SessionWidgets.Gate(SessionWidgets.Tool(open ? "fold.open" : "fold.closed", open ? "Hide what can be done with this entry" : "Show what can be done with this entry", t, () => Send(SolveHistory.ToggleRow, argument)), Unavailable, SolveHistory.ToggleRow, argument), Compare(t, entry.Entry), named: SolveHistoryWords.Macros(entry.Origin));
        row.SetMeta("entry", entry.Entry);
        return row;
    }

    // One press shows the puzzle as it was after this step, beside the present one; another row changes the step, and the same
    // one closes the view.
    private Button Compare(TokenSet t, long entry)
    {
        bool shown = history.Compared == entry; string row = shown ? HistoryViews.CloseRow : HistoryViews.OpenRow; string? argument = shown ? null : PastView.Argument(entry);
        Button press = SessionWidgets.Tool(PastView.Icon, shown ? "Close the view of this step" : entry == 0 ? "Compare: show the start beside the present state" : "Compare: show the puzzle after this step beside the present state", t, () => Send(row, argument));
        press.Name = "Compare"; press.ToggleMode = true; press.SetPressedNoSignal(shown); press.FocusMode = FocusModeEnum.All; press.SetMeta("entry", entry);
        return SessionWidgets.Gate(press, Unavailable, row, argument);
    }

    // The jump has a control only where the host says how many steps it takes; else none stands there.
    private Button? Roll(TokenSet t, long entry) => history.Steps(entry) is not { } steps ? null
        : Press(t, SolveHistory.RollRow, entry < (history.Moves.Shown?.At ?? 0) ? $"Go back {SolveHistory.Counted(steps, "step")} to here" : $"Go forward {SolveHistory.Counted(steps, "step")} to here", SolveHistory.Of(entry));

    private Control Tools(TokenSet t, SolveHistoryPage page, SolveEntry entry)
    {
        var row = new HFlowContainer { Name = "EntryTools" }; string argument = SolveHistory.Of(entry.Entry);
        row.AddChild(Press(t, SessionRows.Undo, "Undo this entry", argument));
        row.AddChild(Press(t, SessionRows.Redo, "Redo this entry", argument));
        row.AddChild(Press(t, SolveHistory.PartialRow, "Step back one move inside this entry", argument));
        if (Roll(t, entry.Entry) is { } roll) row.AddChild(roll);
        foreach (SolveMark place in history.Marks.Where(one => one.Entry == entry.Entry)) row.AddChild(Return(t, place, $"Return to \u201c{place.Name}\u201d \u2026"));
        row.AddChild(Press(t, HistoryWord.CopyRow, "Copy this entry's moves as script text", argument));
        row.AddChild(Press(t, PreviewWords.BuildRow, "Bring this entry's moves back as a preview you commit; the replay itself never commits", argument, "history"));
        (long first, long last) = history.Stretch(entry.Entry);
        row.AddChild(Press(t, LibraryModel.SaveRow, first == last ? "Save this entry's moves as a macro" : $"Save the moves of entries {first} to {last} as a macro", argument));
        Button mark = ChromeWidgets.Tool("Mark", "Mark one end of a stretch; then save it from the entry at its other end", true, "TabButton"); mark.SetPressedNoSignal(history.Marked == entry.Entry); mark.Pressed += () => history.Mark(entry.Entry); row.AddChild(mark);
        return row;
    }

    private Control Question(HistoryQuestion asked)
    {
        var all = new VBoxContainer { Name = "HistoryQuestion" }; all.AddChild(Line(asked.Text, "AccentLabel"));
        var row = new HFlowContainer(); all.AddChild(row);
        Button yes = ChromeWidgets.Tool(asked.Yes, asked.Text); yes.Name = "HistoryYes";
        yes.Pressed += () => Send(asked.Row, asked.Argument); row.AddChild(SessionWidgets.Gate(yes, Unavailable, asked.Row, asked.Argument));
        Button no = ChromeWidgets.Tool(SolveHistoryWords.Stay, SolveHistoryWords.Stay); no.Name = "HistoryStay"; no.Pressed += history.Stay; row.AddChild(no);
        return all;
    }

    // Every row has a name and a line below it, so that all have one height.
    private Control Row(bool selected, bool dim, string name, string detail, Button? fold, Button? end, Button? roll = null, IEnumerable<string>? named = null)
    {
        var holder = new PanelContainer { ThemeTypeVariation = selected ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, tall) };
        var line = new HBoxContainer(); holder.AddChild(line);
        if (fold != null) line.AddChild(fold);
        if (named != null) MacroTile.Before(line, named, MacroOf, tokens());
        var words = new VBoxContainer { Name = "EntryWords", SizeFlagsHorizontal = SizeFlags.ExpandFill }; words.AddThemeConstantOverride("separation", 0);
        Label title = ChromeWidgets.Text(name, dim ? "DimLabel" : "", true); title.SizeFlagsHorizontal = SizeFlags.ExpandFill; title.TooltipText = name; words.AddChild(title);
        Label under = ChromeWidgets.Text(detail, "MicroLabel", true); under.TooltipText = detail; words.AddChild(under);
        line.AddChild(words);
        foreach (Button? press in new[] { end, roll }) if (press != null) line.AddChild(press);
        return holder;
    }
}
