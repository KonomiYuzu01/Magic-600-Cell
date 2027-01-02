using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P9 (pieces a & b: P9.1-P9.8, P9.11, P9.12, P9.26): the part `claim` in seat `page` of Research.
// Five tabs (Claims, Archive, Records, Runs, Obligations; Ctrl+Left/Right); Claims shows the solver's own claims with
// neutral ordering, '/' search, damaged rows without edit pages, and put-away toggle + Bring back; Archive, Records,
// Runs and Obligations live in an owned ResearchPane. Every edit stays per claim until Save (Ctrl+S), every field is
// flushed before switching/saving/closing/leaving (Settle), TextEdit undo clears on claim switch, Tab never writes a
// tab, Enter in sentence goes to Assumes, over-limit text is refused and never cut, Origin and Verdict are strictly
// read-only, verdicts carry body weight with no colour role, and the part never asks where it stands.
public sealed partial class ClaimPageView : VBoxContainer, IPartControl
{
    private const string OpenAct = "open", ToggleAwayAct = "toggle_away";
    private readonly Func<TokenSet> tokens;
    private readonly HFlowContainer tabBar = new() { Name = "ClaimTabs", Visible = false };
    private readonly Dictionary<ClaimTab, ClaimTabButton> tabButtons = new();
    private readonly HBoxContainer claimsArea = new() { Name = "ClaimsArea", Visible = false, SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
    private readonly VBoxContainer listColumn = new() { Name = "ClaimListColumn", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsStretchRatio = 0.38f };
    private readonly HFlowContainer listHead = new() { Name = "ClaimListHead" };
    private readonly HBoxContainer searchRow = new() { Name = "ClaimSearchRow", Visible = false };
    private readonly PlainField findField = new() { Name = "ClaimFind", OwnWords = true, SizeFlagsHorizontal = SizeFlags.ExpandFill, PlaceholderText = "number or sentence", TooltipText = "Search claims by number or sentence (Esc clears and leaves)", AccessibilityName = "Search claims" };
    private readonly OwnedChoice orderChoice = new("ClaimOrder", "Order of the claim list while Research is open") { AccessibilityName = "Claim list order" };
    private readonly Label listNote = Wrapped("", PartCell.Dim, TextRole.Hint);
    private readonly PartLines list;
    private readonly ScrollContainer pageScroll = new() { Name = "ClaimPageScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsStretchRatio = 0.62f, FollowFocus = true };
    private readonly VBoxContainer pageColumn = new() { Name = "ClaimPageColumn", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Label pageEmpty = Wrapped("Choose a claim or press Insert for a new one", PartCell.Dim, TextRole.Hint);
    private readonly VBoxContainer sheetBox = new() { Name = "ClaimSheetBox", Visible = false, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly HBoxContainer pageHead = new() { Name = "ClaimPageHead", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly OwnedButton backButton = new("ClaimBack", "Back", "Back to the list of claims (Esc)") { Visible = false, AccessibilityName = "Back to claim list" };
    private readonly Label pageTitle = Wrapped("", PartCell.Plain, TextRole.Heading);
    private readonly HFlowContainer pageActions = new() { Name = "ClaimPageActions", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer notesBox = new() { Name = "ClaimNotes", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer damagedBox = new() { Name = "ClaimDamaged", Visible = false, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer fieldsBox = new() { Name = "ClaimFields", Visible = false, SizeFlagsHorizontal = SizeFlags.ExpandFill };

    private readonly PlainField sentenceField = new() { Name = "ClaimSentence", OwnWords = true, PlaceholderText = "One sentence for this claim", TooltipText = "One sentence for this claim (Enter goes to Assumes, Ctrl+S saves)", AccessibilityName = "Sentence", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly TextEdit assumesField, triedField, linksField;
    private readonly VBoxContainer triedStates = new() { Name = "ClaimTriedStates", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly HFlowContainer addRunRow = new() { Name = "ClaimAddRunRow", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly OwnedChoice runChoice = new("ClaimRunChoice", "Choose a run from the Runs tab to add under Tried") { AccessibilityName = "Run to add under Tried" };
    private readonly OwnedButton addRunButton = new("ClaimAddRun", "Add run", "Put the chosen run under Tried (counts only there)") { AccessibilityName = "Add run to Tried" };
    private readonly VBoxContainer picturesBox = new() { Name = "ClaimPictures", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly HFlowContainer linksStates = new() { Name = "ClaimLinksStates", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Label originLabel = Wrapped("", PartCell.Dim, TextRole.Hint);
    private readonly Label originPictureLabel = Wrapped("", PartCell.Dim, TextRole.Hint);

    private readonly PlainField checkChecker, checkCertificate, checkInputs, checkLevel, checkDigest, checkPuzzle;
    private readonly Label checkFormNote = Wrapped("", PartCell.Warning, TextRole.Hint);
    private readonly HFlowContainer checkActions = new() { Name = "ClaimCheckActions", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer verdictBox = new() { Name = "ClaimVerdictBox", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Label verdictLine = Wrapped("", PartCell.Plain, TextRole.Value);
    private readonly HFlowContainer verdictMeta = new() { Name = "ClaimVerdictMeta", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer verdictWhy = new() { Name = "ClaimVerdictWhy", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer verdictChecked = new() { Name = "ClaimVerdictChecked", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly PopupMenu menu = new() { Name = "ClaimMenu" };
    private readonly List<Action> menuActs = new();
    private readonly Dictionary<string, ClaimTriedLines> triedLines = new(StringComparer.Ordinal);
    private readonly List<ResearchRun> listedRuns = new();
    private IReadOnlyList<PartLine> drawnRows = Array.Empty<PartLine>();
    private readonly List<Label> sectionHeads = new();

    private ResearchDesk? desk;
    private ClaimPages? claims;
    private ClaimTab tab = ClaimTab.Claims;
    private ClaimOrder order = ClaimOrder.Number;
    private string? loadedId;
    private string? drawnSignature, notesSignature, picturesSignature, linksSignature, triedSignature, checkSignature, verdictSignature;
    private bool on, due = true, loadingFields, narrowPage;
    private Control? takes;

    public ClaimPageView(Func<TokenSet> tokens)
    {
        this.tokens = tokens;
        Name = "ClaimPart";
        SizeFlagsHorizontal = SizeFlags.ExpandFill;
        SizeFlagsVertical = SizeFlags.ExpandFill;

        // Live part builds its own ResearchPane so Frame.Put freeing the old pane never frees this one (P9.1).
        Pane = new ResearchPane(tokens) { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
        Pane.Tabs.Visible = false;
        Control sessionBar = Pane.SessionBar;
        ChromeWidgets.Detach(sessionBar);
        AddChild(sessionBar);

        AddChild(tabBar);
        foreach (var entry in ClaimView.Tabs)
        {
            ClaimTab which = entry.Tab;
            var button = new ClaimTabButton("ClaimTab" + which, which.ToString(), $"{which} (Ctrl+Left / Ctrl+Right)", step => StepTab(step))
            {
                AccessibilityName = which.ToString(),
            };
            button.SetMeta(ChromeIcons.RowMeta, entry.Row);
            button.Pressed += () => SelectTab(which, UserEvent.Click("claim tab"));
            tabButtons[which] = button;
            tabBar.AddChild(button);
        }

        orderChoice.AddItem("By number", (int)ClaimOrder.Number);
        orderChoice.AddItem("By verdict", (int)ClaimOrder.Verdict);
        orderChoice.AddItem("By sentence", (int)ClaimOrder.Sentence);
        orderChoice.ItemSelected += index =>
        {
            order = (ClaimOrder)(int)orderChoice.GetItemId((int)index);
            Mark();
        };

        list = new PartLines(Parts.Claim, "Claim", tokens, key => ClaimView.Key(key, true) != null || key is "Menu" or "Shift+F10");
        list.Pressed += RowPressed;
        list.Key += ListKeyed;
        list.GuiInput += ListGuiInput;

        PlainField.Search(findField);
        findField.TextChanged += text => { claims?.Find(text); Mark(); };
        findField.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true } key) return;
            if (key.Keycode == Key.Escape)
            {
                findField.AcceptEvent();
                if (findField.Text.Length > 0) { findField.Text = ""; claims?.Find(""); }
                else { searchRow.Visible = false; if (list.IsVisibleInTree()) list.GrabFocus(); }
            }
            else if (key.Keycode is Key.Enter or Key.KpEnter or Key.Down)
            {
                findField.AcceptEvent();
                if (list.IsVisibleInTree()) list.GrabFocus();
            }
        };
        var closeFind = new OwnedButton("ClaimFindClose", "\u00d7", "Close search (Esc)") { AccessibilityName = "Close search" };
        closeFind.Pressed += () => { findField.Text = ""; claims?.Find(""); searchRow.Visible = false; if (list.IsVisibleInTree()) list.GrabFocus(); };
        searchRow.AddChild(findField);
        searchRow.AddChild(closeFind);

        listColumn.AddChild(listHead);
        listColumn.AddChild(searchRow);
        listColumn.AddChild(listNote);
        listColumn.AddChild(list.Scroll);

        assumesField = MakeMultiField("ClaimAssumes", "Assumes", "What this claim assumes, one per line (Tab moves on, Ctrl+S saves)");
        triedField = MakeMultiField("ClaimTried", "Tried", "What was tried, one per line; runs stay with their lines (Tab moves on, Ctrl+S saves)");
        linksField = MakeMultiField("ClaimLinks", "Links", "Claims or records this claim links to, one per line (Tab moves on, Ctrl+S saves)");

        sentenceField.TextChanged += _ => { if (!loadingFields) SyncTypedFromFields(); };
        sentenceField.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true } key) return;
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (key.Keycode is Key.Enter or Key.KpEnter && !key.CtrlPressed && !key.AltPressed)
            {
                sentenceField.AcceptEvent();
                assumesField.GrabFocus();
            }
            else if (ClaimView.Key(name, false) == ClaimStep.Save)
            {
                sentenceField.AcceptEvent();
                SaveCurrent(UserEvent.Key(name));
            }
            else if (ClaimView.Key(name, false) == ClaimStep.Out)
            {
                sentenceField.AcceptEvent();
                LeaveField();
            }
        };

        backButton.Pressed += () => { Settle(); narrowPage = false; Mark(); if (list.IsVisibleInTree()) list.GrabFocus(); };
        pageHead.AddChild(backButton);
        pageHead.AddChild(pageTitle);
        sheetBox.AddChild(pageHead);
        sheetBox.AddChild(pageActions);
        sheetBox.AddChild(notesBox);
        sheetBox.AddChild(damagedBox);
        sheetBox.AddChild(fieldsBox);

        // P9.4 exact top-to-bottom order: Sentence, Assumes, Tried, Pictures, Links, Origin, Check, Verdict.
        AddSection("Sentence");
        fieldsBox.AddChild(sentenceField);

        AddSection("Assumes");
        fieldsBox.AddChild(assumesField);

        AddSection("Tried");
        fieldsBox.AddChild(triedField);
        fieldsBox.AddChild(triedStates);
        addRunButton.Pressed += AddSelectedRunToTried;
        addRunRow.AddChild(runChoice);
        addRunRow.AddChild(addRunButton);
        fieldsBox.AddChild(addRunRow);

        AddSection("Pictures");
        fieldsBox.AddChild(picturesBox);

        AddSection("Links");
        fieldsBox.AddChild(linksField);
        fieldsBox.AddChild(linksStates);

        AddSection("Origin");
        originLabel.Name = "ClaimOriginText";
        originPictureLabel.Name = "ClaimOriginPicture";
        fieldsBox.AddChild(originLabel);
        fieldsBox.AddChild(originPictureLabel);

        AddSection("Check");
        var checkGrid = new GridContainer { Name = "ClaimCheckForm", Columns = 2, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        checkChecker = AddCheckField(checkGrid, "Checker", "checker", false);
        checkCertificate = AddCheckField(checkGrid, "Certificate", "file", true);
        checkInputs = AddCheckField(checkGrid, "Inputs", "role=file, role=file", true);
        checkLevel = AddCheckField(checkGrid, "Level", "poses or labels", false);
        checkDigest = AddCheckField(checkGrid, "Digest", "64 hex digits", false);
        checkPuzzle = AddCheckField(checkGrid, "Puzzle", "jumbling or full", false);
        fieldsBox.AddChild(checkGrid);
        checkFormNote.Name = "ClaimCheckFormNote";
        checkFormNote.Visible = false;
        fieldsBox.AddChild(checkFormNote);
        fieldsBox.AddChild(checkActions);

        AddSection("Verdict");
        verdictLine.Name = "ClaimVerdictLine";
        verdictBox.AddChild(verdictLine);
        verdictBox.AddChild(verdictMeta);
        verdictBox.AddChild(verdictWhy);
        verdictBox.AddChild(verdictChecked);
        fieldsBox.AddChild(verdictBox);

        pageColumn.AddChild(pageEmpty);
        pageColumn.AddChild(sheetBox);
        pageScroll.AddChild(pageColumn);
        claimsArea.AddChild(listColumn);
        claimsArea.AddChild(pageScroll);
        AddChild(claimsArea);
        AddChild(Pane);

        menu.IndexPressed += index => { if (index >= 0 && index < menuActs.Count) menuActs[(int)index](); };
        AddChild(menu);

        Pane.GuiInput += PaneGuiInput;
        Resized += Mark;
        PartStyles.Changed += Dress;
        Dress();
    }

    public ResearchPane Pane { get; }
    public ClaimTab Tab => tab;
    public bool On => on;
    public bool ClaimsShown => on && desk?.Phase == DeskPhase.Open && tab == ClaimTab.Claims;

    /// <summary>Routes a research row (tab switch, make, edit, check, stop, reproduce, put away) to the adapter.</summary>
    public event Action<string, string?, UserEvent>? Command;

    public Control Body => this;
    public string Id => Parts.Claim;
    public string Title => "Research";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => true;
    public event Action? Changed;

    public void Shown(bool now)
    {
        on = now;
        claims?.Shown(ClaimsShown);
        if (on && due) Fill();
    }

    /// <summary>Flushes every field directly into ClaimPages before claim switch, save, close, or leaving to the second window.</summary>
    public string? Settle()
    {
        if (claims == null || loadedId is not { } id || !fieldsBox.Visible) return null;
        if (claims.Text(id) is { } current)
        {
            ClaimText next = ReadText(id, current);
            if (!next.Same(current)) claims.Type(id, next);
        }
        SyncFormFromFields();
        return null;
    }

    public void Leave() => Settle();
    public bool Home() => true;

    public override void _Notification(int what)
    {
        if (what == NotificationPredelete)
        {
            Detach();
            PartStyles.Changed -= Dress;
        }
    }

    public void Bind(ResearchDesk given)
    {
        Detach();
        desk = given;
        desk.Changed += DeskChanged;
        DeskChanged();
    }

    public void Detach()
    {
        Settle();
        if (desk != null) desk.Changed -= DeskChanged;
        if (claims != null) claims.Changed -= ClaimsChanged;
        desk = null;
        claims = null;
        loadedId = null;
        triedLines.Clear();
        drawnSignature = notesSignature = picturesSignature = linksSignature = triedSignature = checkSignature = verdictSignature = null;
    }

    public void ShowTab(ClaimTab next)
    {
        if (tab == ClaimTab.Claims && next != ClaimTab.Claims) Settle();
        tab = next;
        claims?.Shown(ClaimsShown);
        Mark();
    }

    public void FocusSentence() => takes = sentenceField;

    public void Step()
    {
        if (!IsInstanceValid(this)) return;
        if (due && on) Fill();
        if (takes is not { } one) return;
        if (!IsInstanceValid(one)) { takes = null; return; }
        if (!one.IsVisibleInTree()) return;
        takes = null;
        one.GrabFocus();
        if (one is LineEdit field) { field.Edit(); field.SelectAll(); }
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        ChromeWidgets.Detach(orderChoice);
        SessionWidgets.Clear(listHead);

        void Made(string name, string icon, string word, string tip, Action press)
        {
            var button = new OwnedButton(name, "", tip) { AccessibilityName = word };
            ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { t.ButtonNames.Use(icon); press(); };
            listHead.AddChild(button);
        }

        Made("ClaimNew", "workspace.analyse", "New claim", "Make a new claim (Insert)", () => Send(ClaimRows.Make, null, UserEvent.Click("new claim")));
        Made("ClaimSearch", "search", "Find", "Search claims by number or sentence (/)", ToggleSearch);
        listHead.AddChild(orderChoice);

        int multiHigh = Math.Max(3 * t.Px("row.height"), 1);
        foreach (TextEdit area in new[] { assumesField, triedField, linksField })
            area.CustomMinimumSize = new Vector2(0, multiHigh);
        if (PartStyles.Stands)
        {
            foreach (Label head in sectionHeads) PartDress.Wear(head, Parts.Claim, TextRole.Label, PartDress.Ink(Parts.Claim, PartCell.Dim), t);
            PartDress.Wear(pageTitle, Parts.Claim, TextRole.Heading, PartDress.Ink(Parts.Claim, PartCell.Plain), t);
            PartDress.Wear(listNote, Parts.Claim, TextRole.Hint, PartDress.Ink(Parts.Claim, PartCell.Dim), t);
            PartDress.Wear(pageEmpty, Parts.Claim, TextRole.Hint, PartDress.Ink(Parts.Claim, PartCell.Dim), t);
            PartDress.Wear(originLabel, Parts.Claim, TextRole.Hint, PartDress.Ink(Parts.Claim, PartCell.Dim), t);
            PartDress.Wear(checkFormNote, Parts.Claim, TextRole.Hint, PartDress.Ink(Parts.Claim, PartCell.Warning), t);
            // ADR-D02.46: every verdict uses body weight and no colour role.
            PartDress.Wear(verdictLine, Parts.Claim, TextRole.Value, PartDress.Ink(Parts.Claim, PartCell.Plain), t);
        }
        drawnSignature = notesSignature = picturesSignature = linksSignature = triedSignature = checkSignature = verdictSignature = null;
        Mark();
    }

    private void DeskChanged()
    {
        if (!IsInstanceValid(this) || desk == null) return;
        if (!ReferenceEquals(claims, desk.Claims))
        {
            if (claims != null) claims.Changed -= ClaimsChanged;
            claims = desk.Claims;
            loadedId = null;
            triedLines.Clear();
            narrowPage = false;
            order = ClaimOrder.Number;
            orderChoice.Select(0);
            findField.Text = "";
            searchRow.Visible = false;
            if (claims != null)
            {
                claims.Changed += ClaimsChanged;
                claims.Shown(ClaimsShown);
            }
            Safe.Raise(Changed);
        }
        Mark();
    }

    private void ClaimsChanged() => Mark();
    private void Mark()
    {
        due = true;
        if (on && IsInstanceValid(this)) Fill();
    }

    private void Fill()
    {
        due = false;
        bool open = desk?.Phase == DeskPhase.Open && claims != null;
        tabBar.Visible = open;
        claimsArea.Visible = open && tab == ClaimTab.Claims;
        Pane.Visible = !open || tab != ClaimTab.Claims;
        foreach (var (which, button) in tabButtons) button.SetPressedNoSignal(which == tab);
        if (!open || tab != ClaimTab.Claims || claims == null) return;

        bool two = ClaimView.Two((int)Size.X, Parts.Of(Parts.Claim)!.Least.Width);
        if (!two && claims.Current == null) narrowPage = false;
        listColumn.Visible = two || !narrowPage;
        pageScroll.Visible = two || narrowPage;
        backButton.Visible = !two && narrowPage;

        if (claims.Search.Length > 0 && !searchRow.Visible) searchRow.Visible = true;
        if (findField.Text != claims.Search && !findField.HasFocus()) findField.Text = claims.Search;

        listNote.Text = claims.Note ?? "";
        listNote.Visible = listNote.Text.Length > 0;

        FillList(claims);
        FillSheet(claims);
    }

    private void FillList(ClaimPages pages)
    {
        IReadOnlyList<ClaimLine> ordered = ClaimView.Order(pages.Lines(), order);
        var rows = new List<PartLine>();
        foreach (ClaimLine line in ordered)
        {
            switch (line.Kind)
            {
                case ClaimLineKind.Away:
                    rows.Add(new PartLine("away", [new(line.Words, PartCell.Dim, TextRole.Hint)], Stop: true, Act: ToggleAwayAct, Tip: "Show or hide claims that were put away (Enter)", Of: line));
                    break;
                case ClaimLineKind.Note:
                    rows.Add(new PartLine("note", [new(line.Words, PartCell.Dim, TextRole.Hint)], Wraps: true, Of: line));
                    break;
                case ClaimLineKind.Claim when line.Damaged:
                    rows.Add(new PartLine(line.Id, [new("", PartCell.Warning, Icon: "severity.warning"), new(line.Words, PartCell.Warning, TextRole.Value)], Stop: true, Wraps: true, Act: OpenAct, Tip: line.Words, Of: line));
                    break;
                case ClaimLineKind.Claim:
                {
                    string idLabel = line.Id.StartsWith("new ", StringComparison.Ordinal) ? "New" : line.Id;
                    var cells = new List<PartCell> { new(idLabel, PartCell.Dim, TextRole.Label), new(line.Words, PartCell.Plain, TextRole.Value) };
                    if (line.Marks?.Contains("put away") == true)
                        cells.Add(new("Bring back", PartCell.Press, TextRole.Hint, Act: ClaimPages.BackAct, Tip: "Bring this claim back into the list", End: true));
                    rows.Add(new PartLine(line.Id, cells, Stop: true, Wraps: true, Act: OpenAct, Tip: line.Words, Of: line));

                    var sub = new List<PartCell>();
                    if (!string.IsNullOrEmpty(line.Verdict)) sub.Add(new(line.Verdict, PartCell.Plain, TextRole.Value));
                    string[] meta = new[] { line.Start, line.By }.Concat(line.Marks ?? Array.Empty<string>()).Where(w => !string.IsNullOrEmpty(w)).OfType<string>().ToArray();
                    if (meta.Length > 0) sub.Add(new(string.Join(" · ", meta), PartCell.Dim, TextRole.Hint));
                    if (sub.Count > 0) rows.Add(new PartLine(line.Id + "/verdict", sub, Step: 1, Wraps: true, Of: line));
                    break;
                }
            }
        }
        drawnRows = rows;
        list.Show(rows);
        if (pages.Current is { } current && list.Chosen != current && rows.Any(r => r.Key == current)) list.Choose(current);
    }

    private void FillSheet(ClaimPages pages)
    {
        ClaimSheet? sheet = pages.Sheet();
        if (sheet == null)
        {
            if (loadedId != null) { Settle(); loadedId = null; }
            pageEmpty.Visible = true;
            sheetBox.Visible = false;
            return;
        }
        pageEmpty.Visible = false;
        sheetBox.Visible = true;

        bool switched = loadedId != sheet.Id;
        bool renamed = false;
        if (switched)
        {
            // Carry per-claim ClaimTriedLines across a new-claim save ("new N" -> "cK"); otherwise flush the prior claim first.
            if (loadedId is { } oldId)
            {
                renamed = oldId.StartsWith("new ", StringComparison.Ordinal) && !pages.Has(oldId) && !sheet.Id.StartsWith("new ", StringComparison.Ordinal);
                if (renamed)
                {
                    if (triedLines.Remove(oldId, out var carried)) triedLines[sheet.Id] = carried;
                }
                else
                {
                    Settle();
                }
            }
            loadedId = sheet.Id;
        }

        pageTitle.Text = sheet.Title;
        TokenSet t = tokens();
        FillPageActions(sheet);
        FillNotes(sheet, t);

        if (sheet.Text is not { } text)
        {
            damagedBox.Visible = true;
            fieldsBox.Visible = false;
            SessionWidgets.Clear(damagedBox);
            foreach (string reason in sheet.Why) damagedBox.AddChild(PartDress.Says(Parts.Claim, new PartCell(reason, PartCell.Warning, TextRole.Value), t));
            return;
        }

        damagedBox.Visible = false;
        fieldsBox.Visible = true;
        bool keepFocus = renamed && (sentenceField.HasFocus() || assumesField.HasFocus() || triedField.HasFocus() || linksField.HasFocus());
        if (keepFocus)
        {
            ClaimText next = ReadText(sheet.Id, text);
            if (!next.Same(text)) { pages.Type(sheet.Id, next); text = next; }
        }
        LoadTextFields(sheet.Id, text, switched && !keepFocus);
        LoadCheckForm(pages, sheet.Id, switched);
        FillTriedStates(sheet, text, t);
        FillRunPicker();
        FillPictures(sheet, t);
        FillLinks(pages, sheet, text, t);
        FillOrigin(sheet, t);
        FillCheckActions(pages, sheet);
        FillVerdict(sheet, t);
    }

    private void FillPageActions(ClaimSheet sheet)
    {
        string sig = sheet.Id + "|" + string.Join("|", sheet.Acts.Select(a => $"{a.Act}:{a.Label}:{a.Why}"));
        if (sig == drawnSignature) return;
        drawnSignature = sig;
        SessionWidgets.Clear(pageActions);
        foreach (ClaimAct act in sheet.Acts)
        {
            if (act.Act is ClaimPages.CheckAct or ClaimPages.StopAct or ClaimPages.ReproduceAct or ClaimPages.PictureAct) continue;
            string tip = act.Why != null ? RowGate.Prefix + act.Why : act.Act switch
            {
                ClaimPages.SaveAct => "Save changes to this claim (Ctrl+S)",
                ClaimPages.OverAct => "Save your changes over the newer revision",
                ClaimPages.DropAct => "Discard unsaved text",
                ClaimPages.AwayAct => "Put this claim away without deleting it (Delete)",
                ClaimPages.BackAct => "Bring this claim back into the list",
                _ => act.Label,
            };
            var button = new OwnedButton("ClaimAct_" + act.Act, act.Label, tip) { Disabled = act.Why != null, AccessibilityName = act.Label };
            string actId = act.Act, claimId = sheet.Id;
            button.Pressed += () => RunEdit(claimId, actId, UserEvent.Click("claim page"));
            pageActions.AddChild(button);
        }
    }

    private void FillNotes(ClaimSheet sheet, TokenSet t)
    {
        var notes = new List<(string Words, string Ink)>();
        foreach (string note in sheet.Notes)
        {
            bool warns = note.StartsWith("not ", StringComparison.Ordinal) || note.Contains("revision", StringComparison.Ordinal) || note.Contains("damaged", StringComparison.Ordinal) || note.Contains("too many", StringComparison.Ordinal) || note.Contains("blank", StringComparison.Ordinal);
            notes.Add((note, warns ? PartCell.Warning : PartCell.Dim));
        }
        if (sheet.Text is { } text && ClaimLimits.Refusal(text) is { } refusal && !sheet.Notes.Contains(refusal))
            notes.Add((refusal, PartCell.Warning));
        string sig = string.Join("|", notes.Select(n => n.Ink + ":" + n.Words));
        if (sig == notesSignature) return;
        notesSignature = sig;
        SessionWidgets.Clear(notesBox);
        notesBox.Visible = notes.Count > 0;
        foreach (var (words, ink) in notes) notesBox.AddChild(PartDress.Says(Parts.Claim, new PartCell(words, ink, TextRole.Hint), t));
    }

    private void LoadTextFields(string id, ClaimText text, bool switched)
    {
        loadingFields = true;
        try
        {
            if (switched || (!sentenceField.HasFocus() && sentenceField.Text != text.Sentence))
                sentenceField.Text = text.Sentence;

            if (switched)
            {
                assumesField.Text = string.Join("\n", text.Assumes);
                triedField.Text = string.Join("\n", text.Tried.Select(line => line.Text));
                linksField.Text = string.Join("\n", text.Links);
                assumesField.ClearUndoHistory();
                triedField.ClearUndoHistory();
                linksField.ClearUndoHistory();
            }
            else
            {
                if (ClaimView.Put(assumesField.Text, text.Assumes) is { } assumesPut) assumesField.Text = assumesPut;
                if (ClaimView.Put(triedField.Text, text.Tried.Select(line => line.Text)) is { } triedPut) triedField.Text = triedPut;
                if (ClaimView.Put(linksField.Text, text.Links) is { } linksPut) linksField.Text = linksPut;
            }
        }
        finally
        {
            loadingFields = false;
        }
    }

    private void LoadCheckForm(ClaimPages pages, string id, bool switched)
    {
        ClaimForm form = pages.Form(id);
        loadingFields = true;
        try
        {
            void SetField(PlainField field, string value) { if (switched || (!field.HasFocus() && field.Text != value)) field.Text = value; }
            SetField(checkChecker, form.Checker);
            SetField(checkCertificate, form.Certificate);
            SetField(checkInputs, form.Inputs);
            SetField(checkLevel, form.Level);
            SetField(checkDigest, form.Digest);
            SetField(checkPuzzle, form.Puzzle);
        }
        finally
        {
            loadingFields = false;
        }
        string? note = pages.FormNote(id);
        checkFormNote.Text = note ?? "";
        checkFormNote.Visible = note != null;
    }

    private void FillTriedStates(ClaimSheet sheet, ClaimText text, TokenSet t)
    {
        var items = new List<(string Shown, bool Warns)>();
        for (int i = 0; i < Math.Min(sheet.Tried.Count, text.Tried.Count); i++)
        {
            string line = sheet.Tried[i];
            string? run = text.Tried[i].Run;
            if (run == null && line == text.Tried[i].Text) continue;
            string shown = run != null && !line.Contains(':') ? $"{line} · run {ClaimReadings.Bare(run)}" : line;
            bool warns = line.EndsWith(": missing", StringComparison.Ordinal) || line.EndsWith(": damaged", StringComparison.Ordinal);
            items.Add((shown, warns));
        }
        string sig = string.Join("|", items.Select(x => (x.Warns ? "w:" : "d:") + x.Shown));
        if (sig == triedSignature) return;
        triedSignature = sig;
        SessionWidgets.Clear(triedStates);
        foreach (var (shown, warns) in items)
            triedStates.AddChild(PartDress.Says(Parts.Claim, new PartCell(shown, warns ? PartCell.Warning : PartCell.Dim, TextRole.Hint), t));
        triedStates.Visible = items.Count > 0;
    }

    private void FillRunPicker()
    {
        IReadOnlyList<ResearchRun> runs = desk?.Model?.Runs ?? Array.Empty<ResearchRun>();
        bool same = runs.Count == listedRuns.Count && runs.Zip(listedRuns).All(p => p.First.Run == p.Second.Run);
        if (!same)
        {
            listedRuns.Clear();
            listedRuns.AddRange(runs);
            runChoice.Clear();
            if (runs.Count == 0)
            {
                runChoice.AddItem("No runs listed yet (open Runs tab)");
            }
            else
            {
                foreach (ResearchRun run in runs)
                {
                    string shortId = run.Run.Length > 12 ? run.Run[..12] : run.Run;
                    string label = run.Group != null ? $"{shortId} · {run.Group}" : shortId;
                    runChoice.AddItem(label);
                }
            }
        }
        addRunButton.Disabled = listedRuns.Count == 0;
        addRunButton.TooltipText = listedRuns.Count == 0 ? RowGate.Prefix + "open the Runs tab first to list runs" : "Put the chosen run under Tried (counts only there)";
    }

    private void FillPictures(ClaimSheet sheet, TokenSet t)
    {
        string sig = string.Join("|", sheet.Pictures);
        if (sig == picturesSignature) return;
        picturesSignature = sig;
        SessionWidgets.Clear(picturesBox);
        if (sheet.Pictures.Count == 0)
        {
            picturesBox.AddChild(PartDress.Says(Parts.Claim, new PartCell("none", PartCell.Dim, TextRole.Hint), t));
            return;
        }
        foreach (string pic in sheet.Pictures)
        {
            bool missing = pic.Contains(ClaimWords.Missing, StringComparison.Ordinal);
            picturesBox.AddChild(PartDress.Says(Parts.Claim, new PartCell(pic, missing ? PartCell.Warning : PartCell.Plain, TextRole.Hint), t));
        }
    }

    private void FillLinks(ClaimPages pages, ClaimSheet sheet, ClaimText text, TokenSet t)
    {
        int count = Math.Min(sheet.Links.Count, text.Links.Count);
        string sig = string.Join("|", Enumerable.Range(0, count).Select(i => $"{sheet.Links[i]}->{text.Links[i]}:{pages.Has(text.Links[i])}"));
        if (sig == linksSignature) return;
        linksSignature = sig;
        SessionWidgets.Clear(linksStates);
        for (int i = 0; i < count; i++)
        {
            string shown = sheet.Links[i];
            string target = text.Links[i];
            bool missing = shown.EndsWith(": missing", StringComparison.Ordinal);
            if (!missing && pages.Has(target))
            {
                var linkButton = new OwnedButton("ClaimLink_" + i, shown, $"Open {target}") { AccessibilityName = shown };
                string dest = target;
                linkButton.Pressed += () => OpenClaim(dest);
                linksStates.AddChild(linkButton);
            }
            else
            {
                linksStates.AddChild(PartDress.Says(Parts.Claim, new PartCell(shown, missing ? PartCell.Warning : PartCell.Dim, TextRole.Hint), t));
            }
        }
        linksStates.Visible = count > 0;
    }

    private void FillOrigin(ClaimSheet sheet, TokenSet t)
    {
        originLabel.Text = sheet.Origin ?? "none";
        if (sheet.OriginPicture is { } pic)
        {
            originPictureLabel.Text = pic;
            originPictureLabel.Visible = true;
            if (PartStyles.Stands) PartDress.Wear(originPictureLabel, Parts.Claim, TextRole.Hint, PartDress.Ink(Parts.Claim, pic == ClaimWords.Missing ? PartCell.Warning : PartCell.Dim), t);
        }
        else
        {
            originPictureLabel.Text = "";
            originPictureLabel.Visible = false;
        }
    }

    private void FillCheckActions(ClaimPages pages, ClaimSheet sheet)
    {
        ClaimAct[] acts = sheet.Acts.Where(a => a.Act is ClaimPages.CheckAct or ClaimPages.StopAct or ClaimPages.ReproduceAct).ToArray();
        string sig = sheet.Id + "|" + string.Join("|", acts.Select(a => $"{a.Act}:{a.Label}:{a.Why}"));
        if (sig == checkSignature) return;
        checkSignature = sig;
        SessionWidgets.Clear(checkActions);
        foreach (ClaimAct act in acts)
        {
            string tip = act.Why != null ? RowGate.Prefix + act.Why : act.Act switch
            {
                ClaimPages.CheckAct => "Start an independent check of this saved claim",
                ClaimPages.StopAct => "Stop the running check",
                ClaimPages.ReproduceAct => "Reproduce the earlier launch's run",
                _ => act.Label,
            };
            var button = new OwnedButton("ClaimCheck_" + act.Act, act.Label, tip) { Disabled = act.Why != null, AccessibilityName = act.Label };
            string actId = act.Act, claimId = sheet.Id;
            button.Pressed += () => RunEdit(claimId, actId, UserEvent.Click("claim check"));
            checkActions.AddChild(button);
        }
    }

    private void FillVerdict(ClaimSheet sheet, TokenSet t)
    {
        string sig = string.Join("\u0001", sheet.Verdict ?? "", sheet.Running ?? "", sheet.VerdictOf ?? "", sheet.Start ?? "", sheet.By ?? "", string.Join("\u0002", sheet.Why), string.Join("\u0002", sheet.Checked));
        if (sig == verdictSignature) return;
        verdictSignature = sig;
        // ADR-D02.46: read-only engine verdict line, body weight, no colour role; running status stands beside it, never in its place.
        verdictLine.Text = sheet.Verdict ?? "";
        verdictLine.Visible = verdictLine.Text.Length > 0;

        SessionWidgets.Clear(verdictMeta);
        void AddMeta(string? words, string ink)
        {
            if (string.IsNullOrEmpty(words)) return;
            verdictMeta.AddChild(PartDress.Says(Parts.Claim, new PartCell(words, ink, TextRole.Hint), t));
        }
        AddMeta(sheet.Running, PartCell.Pending);
        AddMeta(sheet.VerdictOf, PartCell.Dim);
        AddMeta(sheet.Start, PartCell.Dim);
        AddMeta(sheet.By, PartCell.Plain);
        verdictMeta.Visible = verdictMeta.GetChildCount() > 0;

        SessionWidgets.Clear(verdictWhy);
        foreach (string line in sheet.Why) verdictWhy.AddChild(PartDress.Says(Parts.Claim, new PartCell(line, PartCell.Plain, TextRole.Hint), t));
        verdictWhy.Visible = verdictWhy.GetChildCount() > 0;

        SessionWidgets.Clear(verdictChecked);
        foreach (string line in sheet.Checked) verdictChecked.AddChild(PartDress.Says(Parts.Claim, new PartCell(line, PartCell.Dim, TextRole.Hint), t));
        verdictChecked.Visible = verdictChecked.GetChildCount() > 0;
    }

    // --- typing, forms, and actions -----------------------------------------------------------------------------------

    private ClaimTriedLines TriedOf(string id)
    {
        if (!triedLines.TryGetValue(id, out var held)) triedLines[id] = held = new ClaimTriedLines();
        return held;
    }

    private ClaimText ReadText(string id, ClaimText current) => current with
    {
        Sentence = sentenceField.Text,
        Assumes = ClaimView.Lines(assumesField.Text),
        Tried = TriedOf(id).Read(triedField.Text, current.Tried),
        Links = ClaimView.Lines(linksField.Text),
    };

    private void SyncTypedFromFields()
    {
        if (claims == null || loadedId is not { } id || claims.Text(id) is not { } current) return;
        claims.Type(id, ReadText(id, current));
    }

    private void SyncFormFromFields()
    {
        if (claims == null || loadedId is not { } id || !fieldsBox.Visible) return;
        var form = new ClaimForm(checkChecker.Text, checkCertificate.Text, checkInputs.Text, checkLevel.Text, checkDigest.Text, checkPuzzle.Text);
        if (form != claims.Form(id)) claims.Fill(id, form);
    }

    private void AddSelectedRunToTried()
    {
        if (claims == null || loadedId is not { } id || listedRuns.Count == 0) return;
        int idx = runChoice.Selected;
        if (idx < 0 || idx >= listedRuns.Count) idx = 0;
        ResearchRun chosen = listedRuns[idx];
        Settle();
        string shortId = chosen.Run.Length > 12 ? chosen.Run[..12] : chosen.Run;
        string words = chosen.Group != null ? $"run {shortId} ({chosen.Group})" : $"run {shortId}";
        claims.Try(id, words, chosen.Run, UserEvent.Click("claim tried"));
    }

    private void OpenClaim(string id)
    {
        if (claims == null) return;
        Settle();
        narrowPage = true;
        claims.Open(id);
        Mark();
    }

    private void SaveCurrent(UserEvent asked)
    {
        if (claims?.Current is not { } id) return;
        Settle();
        RunEdit(id, ClaimPages.SaveAct, asked);
    }

    private void RunEdit(string id, string act, UserEvent asked)
    {
        Settle();
        Send(ClaimRows.Edit, $"{id} {act}", asked);
    }

    private void SelectTab(ClaimTab next, UserEvent asked)
    {
        var (row, arg) = ClaimView.RowOf(next);
        Send(row, arg, asked);
    }

    private void StepTab(int way) => SelectTab(ClaimView.Beside(tab, way), UserEvent.Key(way > 0 ? "Ctrl+Right" : "Ctrl+Left"));

    private void Send(string row, string? argument, UserEvent asked) => Safe.Raise(() => Command?.Invoke(row, argument, asked));

    private void ToggleSearch()
    {
        if (searchRow.Visible && findField.Text.Length == 0) { searchRow.Visible = false; if (list.IsVisibleInTree()) list.GrabFocus(); }
        else { searchRow.Visible = true; takes = findField; }
    }

    private void LeaveField()
    {
        Settle();
        if (!ClaimView.Two((int)Size.X, Parts.Of(Parts.Claim)!.Least.Width)) { narrowPage = false; Mark(); }
        if (list.IsVisibleInTree()) list.GrabFocus();
    }

    private void RowPressed(PartLine row, string act)
    {
        if (claims == null) return;
        if (act == ToggleAwayAct) { claims.ToggleAway(); return; }
        if (row.Of is not ClaimLine line) return;
        if (act == ClaimPages.BackAct) RunEdit(line.Id, ClaimPages.BackAct, UserEvent.Click("bring back"));
        else if (act == OpenAct) OpenClaim(line.Id);
    }

    private void ListKeyed(string key)
    {
        if (claims == null) return;
        if (key is "Menu" or "Shift+F10")
        {
            if (list.Row?.Of is ClaimLine at && list.Of(list.Row.Key) is { } box)
                OpenMenu(at, list.GetScreenPosition() + new Vector2(box.Position.X + tokens().Px("space.4"), box.End.Y));
            return;
        }
        ClaimStep? step = ClaimView.Key(key, true);
        if (step == null) return;
        UserEvent by = UserEvent.Key(key);
        ClaimLine? chosen = list.Row?.Of as ClaimLine;
        switch (step)
        {
            case ClaimStep.New: Send(ClaimRows.Make, null, by); break;
            case ClaimStep.Search: searchRow.Visible = true; takes = findField; break;
            case ClaimStep.Save: SaveCurrent(by); break;
            case ClaimStep.Later: StepTab(1); break;
            case ClaimStep.Before: StepTab(-1); break;
            case ClaimStep.Out:
                if (searchRow.Visible || claims.Search.Length > 0) { findField.Text = ""; claims.Find(""); searchRow.Visible = false; }
                break;
            case ClaimStep.Open when chosen?.Kind == ClaimLineKind.Away: claims.ToggleAway(); break;
            case ClaimStep.Open when chosen?.Kind == ClaimLineKind.Claim: OpenClaim(chosen.Id); break;
            case ClaimStep.Name when chosen?.Kind == ClaimLineKind.Claim && !chosen.Damaged:
                OpenClaim(chosen.Id);
                FocusSentence();
                break;
            case ClaimStep.Away when chosen?.Kind == ClaimLineKind.Claim && !chosen.Damaged:
                if (chosen.Id.StartsWith("new ", StringComparison.Ordinal)) RunEdit(chosen.Id, ClaimPages.DropAct, by);
                else if (chosen.Marks?.Contains("put away") != true) RunEdit(chosen.Id, ClaimPages.AwayAct, by);
                break;
        }
    }

    private void ListGuiInput(InputEvent e)
    {
        if (e is not InputEventMouseButton { ButtonIndex: MouseButton.Right, Pressed: true } press) return;
        foreach (PartLine row in drawnRows)
        {
            if (row.Of is not ClaimLine { Kind: ClaimLineKind.Claim } line) continue;
            if (list.Of(row.Key) is { } box && press.Position.Y >= box.Position.Y && press.Position.Y < box.End.Y)
            {
                list.AcceptEvent();
                list.GrabFocus();
                list.Choose(line.Id);
                OpenMenu(line, list.GetScreenPosition() + press.Position);
                return;
            }
        }
    }

    public override void _GuiInput(InputEvent @event)
    {
        if (desk?.Phase != DeskPhase.Open || claims == null) return;
        if (@event is not InputEventKey { Pressed: true, Echo: false } key) return;
        if (GetViewport()?.GuiGetFocusOwner() is LineEdit or TextEdit) return;
        string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (name is "Ctrl+Left" or "Ctrl+Right") { AcceptEvent(); StepTab(name == "Ctrl+Right" ? 1 : -1); return; }
        if (tab != ClaimTab.Claims) return;
        ClaimStep? step = ClaimView.Key(name, false);
        if (step == ClaimStep.Save) { AcceptEvent(); SaveCurrent(UserEvent.Key(name)); }
        else if (step == ClaimStep.Out && narrowPage) { AcceptEvent(); LeaveField(); }
    }

    private void PaneGuiInput(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true, Echo: false } key) return;
        if (GetViewport()?.GuiGetFocusOwner() is LineEdit or TextEdit) return;
        string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (name is "Ctrl+Left" or "Ctrl+Right") { Pane.AcceptEvent(); StepTab(name == "Ctrl+Right" ? 1 : -1); }
    }

    private void OpenMenu(ClaimLine line, Vector2 at)
    {
        menu.Clear();
        menuActs.Clear();
        if (line.Damaged)
        {
            menu.AddItem(ClaimWords.NoText);
            menu.SetItemDisabled(0, true);
            menuActs.Add(() => { });
        }
        else if (line.Id.StartsWith("new ", StringComparison.Ordinal))
        {
            menu.AddItem("Drop");
            menuActs.Add(() => RunEdit(line.Id, ClaimPages.DropAct, UserEvent.Click("claim menu")));
        }
        else if (line.Marks?.Contains("put away") == true)
        {
            menu.AddItem("Bring back");
            menuActs.Add(() => RunEdit(line.Id, ClaimPages.BackAct, UserEvent.Click("claim menu")));
        }
        else
        {
            menu.AddItem("Put away");
            menuActs.Add(() => RunEdit(line.Id, ClaimPages.AwayAct, UserEvent.Click("claim menu")));
        }
        menu.Position = new Vector2I((int)at.X, (int)at.Y);
        menu.ResetSize();
        menu.Popup();
    }

    // --- helpers ------------------------------------------------------------------------------------------------------

    private void AddSection(string title)
    {
        Label head = Wrapped(title, PartCell.Dim, TextRole.Label);
        head.Name = "ClaimHead" + title;
        sectionHeads.Add(head);
        fieldsBox.AddChild(head);
    }

    private TextEdit MakeMultiField(string name, string accessible, string tip)
    {
        var area = new TextEdit
        {
            Name = name,
            WrapMode = TextEdit.LineWrappingMode.Boundary,
            TooltipText = tip,
            AccessibilityName = accessible,
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
        };
        area.TextChanged += () => { if (!loadingFields) SyncTypedFromFields(); };
        area.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true } key) return;
            // P9.4: Tab never writes a tab inside multi-line claim list fields.
            if (key.Keycode == Key.Tab && !key.CtrlPressed && !key.AltPressed && !key.MetaPressed)
            {
                area.AcceptEvent();
                Control? next = key.ShiftPressed ? area.FindPrevValidFocus() : area.FindNextValidFocus();
                next?.GrabFocus();
                return;
            }
            string keyName = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (ClaimView.Key(keyName, false) == ClaimStep.Save)
            {
                area.AcceptEvent();
                SaveCurrent(UserEvent.Key(keyName));
            }
            else if (ClaimView.Key(keyName, false) == ClaimStep.Out)
            {
                area.AcceptEvent();
                LeaveField();
            }
        };
        return area;
    }

    private PlainField AddCheckField(GridContainer grid, string label, string hint, bool ownWords)
    {
        Label caption = ChromeWidgets.Text(label, "MicroLabel");
        var field = new PlainField
        {
            Name = "ClaimCheck" + label,
            OwnWords = ownWords,
            PlaceholderText = hint,
            TooltipText = $"{label}: {hint}",
            AccessibilityName = "Check " + label,
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
        };
        field.TextChanged += _ => { if (!loadingFields) SyncFormFromFields(); };
        field.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true } key) return;
            string keyName = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (ClaimView.Key(keyName, false) == ClaimStep.Save) { field.AcceptEvent(); SaveCurrent(UserEvent.Key(keyName)); }
            else if (ClaimView.Key(keyName, false) == ClaimStep.Out) { field.AcceptEvent(); LeaveField(); }
        };
        grid.AddChild(caption);
        grid.AddChild(field);
        return field;
    }

    private static Label Wrapped(string text, string ink, TextRole role)
    {
        _ = ink; _ = role;
        Label label = ChromeWidgets.Text(text);
        label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        return label;
    }

    private sealed partial class ClaimTabButton : Button, IKeepsKeys
    {
        private readonly Action<int> step;
        public ClaimTabButton(string name, string text, string tip, Action<int> step)
        {
            this.step = step;
            Name = name;
            Text = text;
            TooltipText = tip;
            ToggleMode = true;
            ThemeTypeVariation = "TabButton";
            FocusMode = FocusModeEnum.All;
        }

        public bool Keeps(string key) => key is "Ctrl+Left" or "Ctrl+Right";

        public override void _GuiInput(InputEvent @event)
        {
            if (@event is not InputEventKey { Pressed: true, Echo: false } key) return;
            string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
            if (name is "Ctrl+Left" or "Ctrl+Right") { AcceptEvent(); step(name == "Ctrl+Right" ? 1 : -1); }
        }
    }
}
