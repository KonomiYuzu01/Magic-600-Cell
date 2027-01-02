using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 W5: the five live facts of a named cap and jumbled state under their heads (W5.1-W5.7).
// Mounted in Local's JumbleSurface today until P8.26 places the heads in the repairs part; moving it later
// takes this one control unchanged. Uses TokenSet / ChromeWidgets only (no custom colours, sizes, or timings).
public sealed partial class CapFactsView : VBoxContainer
{
    public static readonly IReadOnlyList<(CapFactKind Kind, string Title)> Heads = Array.AsReadOnly(new[]
    {
        (CapFactKind.Straddlers, "Pieces across the cut"),
        (CapFactKind.Covers, "Cap covers"),
        (CapFactKind.Nu, "ν"),
        (CapFactKind.Seat, "Checks of the seats"),
        (CapFactKind.Exit, "Pieces that keep Jumble from going off"),
    });

    private readonly CapFactsModel model;
    private readonly CoversInspect inspect;
    private readonly Func<CapMapModel> map;
    private readonly Func<TokenSet> tokens;
    private readonly Func<SeatKeys?> seats;
    private readonly Dictionary<CapFactKind, Button> headButtons = new();
    private readonly VBoxContainer body = new() { Name = "CapFactsBody", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly HBoxContainer lookupBar = new() { Name = "CapFactsNuLookupBar", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly PlainField lookupField;
    private readonly Button lookupButton;
    private bool coversTable;
    private string? lookupError;
    private string lastSignature = "";

    public event Action<int, UserEvent>? StraddlerChosen;
    public event Action<int, UserEvent>? ExitPieceChosen;
    public event Action<bool, UserEvent>? FocusStraddlersToggled;
    public event Action<UserEvent>? MorePressed;
    public event Action<UserEvent>? CheckPressed;

    public CapFactsView(CapFactsModel model, CoversInspect inspect, Func<CapMapModel> map, Func<TokenSet> tokens, Func<SeatKeys?> seats)
    {
        this.model = model;
        this.inspect = inspect;
        this.map = map;
        this.tokens = tokens;
        this.seats = seats;
        Name = "CapFactsView";
        SizeFlagsHorizontal = SizeFlags.ExpandFill;

        lookupField = new PlainField
        {
            Name = "CapFactsNuLookup",
            PlaceholderText = "Lookup id 0–35 or c00–c35",
            TooltipText = "Type a correction id (0 to 35 or c00 to c35) and press Enter to read its static ν row",
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
            MaxLength = 8,
        };
        lookupField.TextSubmitted += text => SubmitLookup(text, UserEvent.Key("Enter"));
        lookupButton = ChromeWidgets.Tool("Lookup", "Read this correction by its number");
        lookupButton.Name = "CapFactsNuLookupGo";
        lookupButton.Pressed += () => SubmitLookup(lookupField.Text, UserEvent.Click("lookup"));
        lookupBar.AddChild(lookupField);
        lookupBar.AddChild(lookupButton);

        foreach (var (kind, title) in Heads)
        {
            CapFactKind captured = kind;
            Button head = ChromeWidgets.Tool("▸ " + title, "Open or close " + title, true);
            head.Name = "CapFactsHead_" + kind;
            head.Alignment = HorizontalAlignment.Left;
            head.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            head.Pressed += () => this.model.Press(captured, UserEvent.Click("cap facts head"));
            headButtons[kind] = head;
            AddChild(head);
        }
        AddChild(body);

        TreeEntered += () => { this.model.Changed += Refresh; Refresh(); };
        TreeExiting += () => this.model.Changed -= Refresh;
        Refresh();
    }

    public void FocusHead(CapFactKind kind) => Callable.From(() =>
    {
        if (!IsInstanceValid(this)) return;
        Control? target = kind switch
        {
            CapFactKind.Straddlers => body.GetNodeOrNull<Control>("CapFactsStraddlersList"),
            CapFactKind.Nu => body.GetNodeOrNull<Control>("CapFactsNuList"),
            CapFactKind.Exit => body.GetNodeOrNull<Control>("CapFactsExitList"),
            _ => null,
        };
        if (target != null && target.IsVisibleInTree()) target.GrabFocus();
        else if (headButtons.TryGetValue(kind, out Button? head) && IsInstanceValid(head) && head.IsVisibleInTree()) head.GrabFocus();
    }).CallDeferred();

    public void FocusLookup() => Callable.From(() =>
    {
        if (IsInstanceValid(lookupField) && lookupField.IsVisibleInTree()) lookupField.GrabFocus();
    }).CallDeferred();

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        AddThemeConstantOverride("separation", t.Px("space.1"));
        body.AddThemeConstantOverride("separation", t.Px("space.1"));
        lookupBar.AddThemeConstantOverride("separation", t.Px("space.1"));

        // Place each head in fixed order, with the body directly under the currently open head.
        int slot = 0;
        bool bodyPlaced = false;
        foreach (var (kind, title) in Heads)
        {
            Button head = headButtons[kind];
            bool open = model.Open == kind;
            head.Text = (open ? "▾ " : "▸ ") + title;
            head.SetPressedNoSignal(open);
            MoveChild(head, slot++);
            if (open)
            {
                MoveChild(body, slot++);
                bodyPlaced = true;
            }
        }
        body.Visible = bodyPlaced;
        if (!bodyPlaced)
        {
            if (lookupBar.GetParent() == body) body.RemoveChild(lookupBar);
            ClearBody();
            lastSignature = "";
            return;
        }

        string sig = BuildSignature();
        if (sig == lastSignature) return;
        lastSignature = sig;

        // Keep keyboard focus and typed lookup text intact across refreshes.
        Control? focused = GetViewport()?.GuiGetFocusOwner();
        string? focusedName = focused != null && body.IsAncestorOf(focused) ? focused.Name.ToString() : null;
        bool lookupHadFocus = focused == lookupField;
        if (lookupBar.GetParent() == body) body.RemoveChild(lookupBar);
        ClearBody();

        CapFactPage? page = model.Page;
        if (page == null) return;

        switch (page.Kind)
        {
            case CapFactKind.Straddlers: BuildStraddlers(page, t); break;
            case CapFactKind.Covers: BuildCovers(page, t); break;
            case CapFactKind.Nu: BuildNu(page, t); break;
            case CapFactKind.Seat: BuildSeat(page, t); break;
            case CapFactKind.Exit: BuildExit(page, t); break;
        }

        if (lookupHadFocus && lookupField.IsVisibleInTree()) lookupField.GrabFocus();
        else if (focusedName != null && body.FindChild(focusedName, true, false) is Control again && again.IsVisibleInTree()) again.GrabFocus();
    }

    private void ClearBody()
    {
        foreach (Node child in body.GetChildren())
        {
            body.RemoveChild(child);
            if (child != lookupBar) child.QueueFree();
        }
    }

    private string BuildSignature()
    {
        CapFactPage? p = model.Page;
        if (p == null) return "";
        CapClass cls = model.Named is int c ? map().Class(c) : CapClass.Pending;
        string marksKey = string.Join(",", model.Marks.Select(m => m.Key + ":" + m.Value));
        return string.Join("|",
            p.Kind, p.State, p.Why ?? "", p.Total?.ToString(CultureInfo.InvariantCulture) ?? "", p.Next?.ToString(CultureInfo.InvariantCulture) ?? "",
            p.Straddlers.Count, p.Pieces.Count, p.Checks.Count, p.Catalogue.Count, p.Covers?.Cap ?? -1, coversTable,
            model.At?.Revision ?? 0, model.At?.Digest ?? "", model.Named ?? -1, model.Seat, (int)cls,
            model.InspectedPiece ?? -1, model.FocusStraddlers, model.SelectedCorrection, model.LookedUpCorrection ?? -1,
            marksKey, model.NuCheckLine ?? "", lookupError ?? "", model.Line ?? "");
    }

    private Label Note(string text, string role, string name, TokenSet t)
    {
        Label label = ChromeWidgets.Text(text, "MicroLabel");
        label.Name = name;
        label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        label.AddThemeColorOverride("font_color", t.C(role));
        return label;
    }

    // W5.3 + W5.4: Pieces across the cut, certificate inspection, and "Show these in both views" toggle.
    private void BuildStraddlers(CapFactPage page, TokenSet t)
    {
        body.AddChild(Note(model.Line ?? "", page.State == CapFactState.Ended ? "state.invalid" : "text", "CapFactsStraddlersLine", t));
        string status = CapFactsModel.ListStatus(page);
        if (status.Length > 0) body.AddChild(Note(status, "text.dim", "CapFactsStraddlersStatus", t));
        if (page.State != CapFactState.Here || model.Named is not int cap) return;

        CapClass capClass = map().Class(cap);
        bool canFocus = model.CanFocusStraddlers(capClass);
        Button focusBtn = ChromeWidgets.Tool("Show these in both views",
            canFocus ? "Mark the listed straddlers and dim the rest in Global and Local while this head is open" : "Available at a blocked cap once pieces across the cut are listed", true);
        focusBtn.Name = "CapFactsFocusStraddlers";
        focusBtn.Alignment = HorizontalAlignment.Left;
        focusBtn.Disabled = !canFocus;
        focusBtn.SetPressedNoSignal(model.FocusStraddlers && canFocus);
        focusBtn.Pressed += () => FocusStraddlersToggled?.Invoke(!model.FocusStraddlers, UserEvent.Click("show straddlers"));
        body.AddChild(focusBtn);

        if (page.Straddlers.Count > 0)
        {
            var list = new FactItemList("CapFactsStraddlersList", "Pieces lying across the cut; press Enter or click to choose in both views and read the certificate", t);
            int selectedIdx = -1;
            for (int i = 0; i < page.Straddlers.Count; i++)
            {
                Straddler s = page.Straddlers[i];
                list.AddItem(FormattableString.Invariant($"{s.Piece} · {PlaceNames.Listed(s.Piece)} · {OrbitAtlas.Name(s.Orbit)}"));
                if (model.InspectedPiece == s.Piece) selectedIdx = i;
            }
            list.Select(selectedIdx >= 0 ? selectedIdx : 0);
            list.EnsureCurrentIsVisible();
            IReadOnlyList<Straddler> rows = page.Straddlers;
            list.Activated += (idx, asked) =>
            {
                if (idx >= 0 && idx < rows.Count) StraddlerChosen?.Invoke(rows[idx].Piece, asked);
            };
            body.AddChild(list);
        }

        if (model.InspectedCertificate is { } cert)
        {
            var grid = new GridContainer { Name = "CapFactsCertificate", Columns = 2 };
            grid.AddThemeConstantOverride("h_separation", t.Px("space.2"));
            foreach ((string label, string value) in CapFactsModel.CertificateFields(cert, cap))
            {
                Label k = ChromeWidgets.Text(label, "MicroLabel");
                k.AddThemeColorOverride("font_color", t.C("text.dim"));
                Label v = ChromeWidgets.Text(value, "ReadoutLabel");
                v.AutowrapMode = TextServer.AutowrapMode.WordSmart;
                v.SizeFlagsHorizontal = SizeFlags.ExpandFill;
                grid.AddChild(k);
                grid.AddChild(v);
            }
            body.AddChild(grid);
        }

        if (page.More)
        {
            Button more = ChromeWidgets.Tool("More", "Fetch the next page of pieces across the cut");
            more.Name = "CapFactsStraddlersMore";
            more.Pressed += () => MorePressed?.Invoke(UserEvent.Click("more straddlers"));
            body.AddChild(more);
        }
    }

    // W5.1 + W5.2: Live cap covers under its head, reusing CapCoversList (domain, covered by, covers, undefined with reasons, 80-row table).
    private void BuildCovers(CapFactPage page, TokenSet t)
    {
        if (page.State == CapFactState.Here && page.Covers is { } covers)
        {
            body.AddChild(new CapCoversList(covers, inspect, map, coversTable, wide =>
            {
                coversTable = wide;
                lastSignature = "";
                Refresh();
            }, tokens) { Name = "CapFactsCoversList" });
            return;
        }
        body.AddChild(Note(model.Line ?? "", page.State == CapFactState.Ended ? "state.invalid" : "text.dim", "CapFactsCoversLine", t));
    }

    // W5.7: ν coordinates + 36-row catalogue in ascending id order, lookup, marking, and host Check.
    private void BuildNu(CapFactPage page, TokenSet t)
    {
        body.AddChild(Note(model.Line ?? "", page.State == CapFactState.Ended ? "state.invalid" : "text", "CapFactsNuLine", t));
        body.AddChild(lookupBar);
        if (lookupError != null) body.AddChild(Note(lookupError, "state.invalid", "CapFactsNuLookupError", t));

        IReadOnlyList<NuCorrection> cat = page.Catalogue;
        if (model.LookedUpCorrection is int looked && looked >= 0 && looked < cat.Count)
            body.AddChild(Note("Lookup " + model.CorrectionLine(cat[looked]), "text", "CapFactsNuLookedUp", t));

        if (cat.Count > 0)
        {
            body.AddChild(Note("Space marks +1 · Shift+Space marks −1 · Delete unmarks · Ctrl+Enter checks", "text.dim", "CapFactsNuHint", t));
            var list = new NuCatalogueList("CapFactsNuList", "Corrections in id order 0 to 35; Space marks +1, Shift+Space -1, Delete unmarks, Ctrl+Enter checks", t);
            foreach (NuCorrection row in cat) list.AddItem(model.CorrectionLine(row));
            int sel = Math.Clamp(model.SelectedCorrection, 0, cat.Count - 1);
            list.Select(sel);
            list.EnsureCurrentIsVisible();
            list.SelectedChanged += idx => model.SelectCorrection(idx);
            list.Marked += (idx, by, asked) =>
            {
                if (idx < 0 || idx >= cat.Count) return;
                if (model.MarkRefusal(cat[idx].Id, by) is { } err) { lookupError = err; lastSignature = ""; Refresh(); return; }
                lookupError = null;
                model.MarkCorrection(cat[idx].Id, by, asked);
            };
            list.Unmarked += (idx, asked) => { if (idx >= 0 && idx < cat.Count) model.UnmarkCorrection(cat[idx].Id, asked); };
            list.CheckRequested += asked => CheckPressed?.Invoke(asked);
            body.AddChild(list);

            var tools = new HFlowContainer { Name = "CapFactsNuTools" };
            tools.AddThemeConstantOverride("h_separation", t.Px("space.1"));
            Button plus = ChromeWidgets.Tool("+1", "Mark selected correction +1");
            plus.Name = "CapFactsNuPlus";
            plus.Pressed += () => model.MarkCorrection(cat[Math.Clamp(model.SelectedCorrection, 0, cat.Count - 1)].Id, 1, UserEvent.Click("mark +1"));
            Button minus = ChromeWidgets.Tool("−1", "Mark selected correction −1");
            minus.Name = "CapFactsNuMinus";
            minus.Pressed += () => model.MarkCorrection(cat[Math.Clamp(model.SelectedCorrection, 0, cat.Count - 1)].Id, -1, UserEvent.Click("mark -1"));
            Button unmark = ChromeWidgets.Tool("Clear row", "Remove selected correction from the drafted set");
            unmark.Name = "CapFactsNuUnmark";
            unmark.Pressed += () => model.UnmarkCorrection(cat[Math.Clamp(model.SelectedCorrection, 0, cat.Count - 1)].Id, UserEvent.Click("unmark"));
            Button check = ChromeWidgets.Tool("Check", "Ask the host what ν would be after the drafted set");
            check.Name = "CapFactsNuCheck";
            check.Disabled = model.Marks.Count == 0 || model.CheckingNu;
            check.Pressed += () => CheckPressed?.Invoke(UserEvent.Click("check corrections"));
            Button clear = ChromeWidgets.Tool("Clear set", "Clear all drafted correction marks");
            clear.Name = "CapFactsNuClear";
            clear.Disabled = model.Marks.Count == 0;
            clear.Pressed += () => model.ClearCorrections(UserEvent.Click("clear set"));
            tools.AddChild(plus); tools.AddChild(minus); tools.AddChild(unmark); tools.AddChild(check); tools.AddChild(clear);
            body.AddChild(tools);
        }

        if (model.NuCheckLine is { Length: > 0 } checkLine)
            body.AddChild(Note(checkLine, model.CheckNuError != null ? "state.invalid" : "text", "CapFactsNuCheckLine", t));
    }

    // W5.5: Checks of the seats (1..4), each of 12 turns labelled "possible", "blocked", or "not known"; "not known" counted apart.
    private void BuildSeat(CapFactPage page, TokenSet t)
    {
        var seatBar = new HFlowContainer { Name = "CapFactsSeatButtons" };
        seatBar.AddThemeConstantOverride("h_separation", t.Px("space.1"));
        for (int s = 1; s <= SeatKeys.Seats; s++)
        {
            int seatNum = s;
            Button btn = ChromeWidgets.Tool("Seat " + seatNum.ToString(CultureInfo.InvariantCulture), "Show the twelve turns of seat " + seatNum.ToString(CultureInfo.InvariantCulture), true);
            btn.Name = "CapFactsSeat_" + seatNum.ToString(CultureInfo.InvariantCulture);
            btn.SetPressedNoSignal(model.Seat == seatNum);
            btn.Pressed += () => model.PressSeat(seatNum, UserEvent.Click("seat " + seatNum.ToString(CultureInfo.InvariantCulture)));
            seatBar.AddChild(btn);
        }
        body.AddChild(seatBar);
        body.AddChild(Note(model.Line ?? "", page.State == CapFactState.Ended ? "state.invalid" : "text", "CapFactsSeatLine", t));
        if (page.State != CapFactState.Here || model.Named is not int cap) return;

        SeatCheckCounts counts = CapFactsModel.CountSeats(page.Checks);
        body.AddChild(Note(FormattableString.Invariant($"possible · {counts.Possible}   blocked · {counts.Blocked}   not known · {counts.NotKnown}"), "text.dim", "CapFactsSeatCounts", t));

        var list = new VBoxContainer { Name = "CapFactsSeatList" };
        list.AddThemeConstantOverride("separation", 0);
        foreach (SeatCheckRow row in CapFactsModel.SeatRows(cap, model.Seat, page.Checks, seats()))
        {
            string keyPart = row.Key != null ? "[" + row.Key + "] " : "";
            string extra = row.Detail != null ? " (" + row.Detail + ")"
                : row.Blocking.Count > 0 ? " · " + string.Join(" ", row.Blocking.Take(6).Select(PlaceNames.Listed)) + (row.Blocking.Count > 6 ? " …" : "")
                : "";
            string role = row.Verdict == "not known" ? "text.dim" : "text";
            list.AddChild(Note(FormattableString.Invariant($"{keyPart}{row.Twist} · {row.Verdict}{extra}"), role, "CapFactsSeatRow_" + row.Item, t));
        }
        body.AddChild(list);
    }

    // W5.6: Pieces that keep Jumble from going off; click or Enter goes to the piece in both views.
    private void BuildExit(CapFactPage page, TokenSet t)
    {
        body.AddChild(Note(model.Line ?? "", page.State == CapFactState.Ended ? "state.invalid" : "text", "CapFactsExitLine", t));
        if (page.Exit?.Detail is { Length: > 0 } detail)
            body.AddChild(Note(RowWords.Plain(detail) ?? detail, "text.dim", "CapFactsExitDetail", t));
        string status = CapFactsModel.ListStatus(page);
        if (status.Length > 0) body.AddChild(Note(status, "text.dim", "CapFactsExitStatus", t));
        if (page.State != CapFactState.Here) return;

        if (page.Pieces.Count > 0)
        {
            var list = new FactItemList("CapFactsExitList", "Pieces that keep Jumble on; press Enter or click to choose in both views", t);
            foreach (int piece in page.Pieces)
                list.AddItem(FormattableString.Invariant($"{piece} · {PlaceNames.Listed(piece)}"));
            list.Select(0);
            list.EnsureCurrentIsVisible();
            IReadOnlyList<int> pieces = page.Pieces;
            list.Activated += (idx, asked) =>
            {
                if (idx >= 0 && idx < pieces.Count) ExitPieceChosen?.Invoke(pieces[idx], asked);
            };
            body.AddChild(list);
        }

        if (page.More)
        {
            Button more = ChromeWidgets.Tool("More", "Fetch the next page of pieces");
            more.Name = "CapFactsExitMore";
            more.Pressed += () => MorePressed?.Invoke(UserEvent.Click("more exit pieces"));
            body.AddChild(more);
        }
    }

    private void SubmitLookup(string text, UserEvent asked)
    {
        if (CapFactsModel.ParseCorrectionId(text) is not int id)
        {
            lookupError = "Enter a correction id from 0 to 35 (or c00 to c35).";
            lastSignature = "";
            Refresh();
            return;
        }
        lookupError = null;
        model.LookupCorrection(id, asked);
    }

    // Keyboard-accessible piece list: Up/Down moves selection, Enter or click activates the item.
    private sealed partial class FactItemList : ItemList, IOwnKeys
    {
        public event Action<int, UserEvent>? Activated;

        public FactItemList(string name, string tip, TokenSet t)
        {
            Name = name;
            TooltipText = tip;
            SelectMode = SelectModeEnum.Single;
            FocusMode = FocusModeEnum.All;
            SizeFlagsHorizontal = SizeFlags.ExpandFill;
            CustomMinimumSize = new Vector2(0, t.Px("control.height") * 5);
            ItemClicked += (index, _, mouse) =>
            {
                if (mouse == (long)MouseButton.Left) { GrabFocus(); Activated?.Invoke((int)index, UserEvent.Click(name)); }
            };
            ItemActivated += index => Activated?.Invoke((int)index, UserEvent.Key("Enter"));
        }

        public override void _GuiInput(InputEvent e)
        {
            if (e is not InputEventKey { Pressed: true, Echo: false } key) return;
            if (key.Keycode is Key.Enter or Key.KpEnter && GetSelectedItems() is { Length: > 0 } sel)
            {
                Activated?.Invoke(sel[0], UserEvent.Key("Enter"));
                AcceptEvent();
            }
        }
    }

    // Keyboard-accessible 36-row ν-corrections list: Up/Down/Home/End move, Space marks +1, Shift+Space marks -1, Delete unmarks, Ctrl+Enter checks.
    private sealed partial class NuCatalogueList : ItemList, IOwnKeys
    {
        public event Action<int>? SelectedChanged;
        public event Action<int, int, UserEvent>? Marked;
        public event Action<int, UserEvent>? Unmarked;
        public event Action<UserEvent>? CheckRequested;

        public NuCatalogueList(string name, string tip, TokenSet t)
        {
            Name = name;
            TooltipText = tip;
            SelectMode = SelectModeEnum.Single;
            FocusMode = FocusModeEnum.All;
            SizeFlagsHorizontal = SizeFlags.ExpandFill;
            CustomMinimumSize = new Vector2(0, t.Px("control.height") * 7);
            ItemClicked += (index, _, _) => { GrabFocus(); SelectedChanged?.Invoke((int)index); };
            ItemSelected += index => SelectedChanged?.Invoke((int)index);
        }

        public override void _GuiInput(InputEvent e)
        {
            if (e is not InputEventKey { Pressed: true } key || ItemCount == 0) return;
            int current = GetSelectedItems() is { Length: > 0 } sel ? sel[0] : 0;
            switch (key.Keycode)
            {
                case Key.Down: SelectAndNotify(Math.Clamp(current + 1, 0, ItemCount - 1)); break;
                case Key.Up: SelectAndNotify(Math.Clamp(current - 1, 0, ItemCount - 1)); break;
                case Key.Home: SelectAndNotify(0); break;
                case Key.End: SelectAndNotify(ItemCount - 1); break;
                case Key.Space when !key.Echo: Marked?.Invoke(current, key.ShiftPressed ? -1 : 1, UserEvent.Key(key.ShiftPressed ? "Shift+Space" : "Space")); break;
                case Key.Delete or Key.Backspace when !key.Echo: Unmarked?.Invoke(current, UserEvent.Key("Delete")); break;
                case Key.Enter or Key.KpEnter when !key.Echo && key.CtrlPressed: CheckRequested?.Invoke(UserEvent.Key("Ctrl+Enter")); break;
                default: return;
            }
            AcceptEvent();
        }

        private void SelectAndNotify(int idx)
        {
            Select(idx);
            EnsureCurrentIsVisible();
            SelectedChanged?.Invoke(idx);
        }
    }
}
