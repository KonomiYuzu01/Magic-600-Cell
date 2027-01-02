using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P3 (ADR-D01.15, .16 and .72, revision 7): the part `history`, the full list of the open solve. Every step stands in it
// once, under its goal and on its line. Of 20,000 rows only those in sight are made, and nothing moves under the pointer when a step comes: SolveTree
// keeps the place. Below the list stands what is known of the chosen row and what can be done with it, so no row moves for that.
public sealed partial class HistoryList : VBoxContainer, IPartControl
{
    public enum Lists { Steps, Places, Stretches }
    private readonly TreeHand hand; private readonly SolveHistory history; private readonly Func<TokenSet> tokens; private readonly Rows rows; private readonly TreeAsk ask; private readonly TreeMenu menu;
    private readonly HFlowContainer head = new() { Name = "HistoryHead" };
    private readonly HBoxContainer search = new() { Name = "HistorySearch", Visible = false }, place = new() { Name = "HistoryPlace", Visible = false };
    private readonly PlainField text = new() { Name = "HistoryFind", SizeFlagsHorizontal = SizeFlags.ExpandFill, PlaceholderText = "goal, line, stretch, place or words", TooltipText = "Shows the steps and names that have this in them (Esc brings the list back)" };
    private readonly PlainField named = new() { Name = "PlaceName", SizeFlagsHorizontal = SizeFlags.ExpandFill, OwnWords = true, PlaceholderText = "name of this place", MaxLength = 80, TooltipText = "Marks where you are now under this name (Enter)" };
    private readonly Label count = new() { Name = "HistoryFound" }, note = new() { Name = "HistoryNote", AutowrapMode = TextServer.AutowrapMode.WordSmart, Visible = false };
    private readonly ScrollContainer lower = new() { Name = "HistoryLower", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true }; private readonly VBoxContainer below = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill }, says = new() { Name = "HistorySays" };
    private readonly HFlowContainer deeds = new() { Name = "HistoryDeeds" };
    private readonly VScrollBar bar = new() { Name = "HistoryBar" };
    private IReadOnlyList<TreeDeed> offered = []; private IReadOnlyList<PartCell> said = []; private string? noted, headed;
    private bool on, due = true, filled; private Control? takes;

    // Whether this turn of the open step is in sight, and the rows that are, for a check of the part.
    public bool Shows(int turn) => rows.Shown.Any(row => row.Turn == turn); public string Seen => string.Join(" ", rows.Shown.Select(row => row.Row ?? "turn " + row.Turn));
    // The macro of a record as the library shows it, for the tile of the one that made the chosen step.
    public Func<string, SolveMacro?>? MacroOf { get; set; }
    private string[] tiles = [];

    public HistoryList(TreeHand hand, SolveHistory history, Func<TokenSet> tokens)
    {
        (this.hand, this.history, this.tokens) = (hand, history, tokens); Name = "HistoryPart"; SizeFlagsVertical = SizeFlags.ExpandFill;
        rows = new Rows(this); menu = new TreeMenu(hand);
        ask = new TreeAsk(hand, Parts.History, tokens) { Home = rows, More = () => history.Asked is { } asked ? new PressQuestion(asked.Text, [asked.Yes], SolveHistoryWords.Stay) : null,
            MoreAnswered = yes => { if (history.Asked is not { } asked) return; if (yes) hand.Runs?.Invoke(asked.Row, asked.Argument); else history.Stay(); } };
        AddChild(head); AddChild(search); AddChild(place); AddChild(note);
        var body = new HBoxContainer { Name = "HistoryBody", SizeFlagsVertical = SizeFlags.ExpandFill }; AddChild(body); body.AddChild(rows); body.AddChild(bar);
        AddChild(lower); lower.AddChild(below); below.AddChild(ask); below.AddChild(says); below.AddChild(deeds); AddChild(menu);
        search.AddChild(text); search.AddChild(count); var clear = new OwnedButton("HistoryFindClose", "\u00d7", "Brings the list back (Esc)"); clear.Pressed += () => Seek(false); search.AddChild(clear);
        place.AddChild(named); var mark = new OwnedButton("PlaceMark", "Mark", "Marks where you are now under this name (Enter)"); mark.Pressed += MarkPlace; place.AddChild(mark); var leave = new OwnedButton("PlaceLeave", "\u00d7", "Leave it (Esc)"); leave.Pressed += history.Stay; place.AddChild(leave);
        text.TextChanged += now => hand.Seek(now);
        text.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { text.AcceptEvent(); Seek(false); } else if (e is InputEventKey { Pressed: true, Keycode: Key.Enter or Key.KpEnter or Key.Down }) { text.AcceptEvent(); rows.First(); rows.GrabFocus(); } };
        named.GuiInput += e => { NameFieldKeys.SubmitLater(named, e, _ => MarkPlace()); if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { named.AcceptEvent(); Callable.From(history.Stay).CallDeferred(); } };
        below.MinimumSizeChanged += Fit; Resized += Fit; ask.Altered += Fit; bar.ValueChanged += value => rows.To((long)value);
        hand.Changed += Tell; history.Changed += Tell; PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { hand.Changed -= Tell; history.Changed -= Tell; PartStyles.Changed -= Dress; } }
    private void Fit() { float high = Math.Min(below.GetCombinedMinimumSize().Y, Size.Y / 2); if (!Mathf.IsEqualApprox(lower.CustomMinimumSize.Y, high)) lower.CustomMinimumSize = new Vector2(0, high); }

    public Control Body => this;
    public string Id => Parts.History;
    public string Title => "History";
    public bool Filled => hand.Tree.Filled || history.Marks.Count > 0 || history.Naming || hand.Tree.Question != null && hand.At == Parts.History;
    public PartNeed Need { get; } = PartNeed.UntilReached("Every step of the solve stands here");
    public bool MayLeave => true;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    bool ISurfaceBody.Home() => true;
    public bool On => on;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }
    public Control Keys => rows;
    // Which of the three lists stands. What is looked for stands over each of them.
    public Lists List { get; private set; }
    public void Show(Lists list) { if (List == list) list = Lists.Steps; List = list; rows.Top0(); Tell(); }

    // The field in which the solver looks for a name or for words. Closing it brings the list back where it was.
    public void Seek(bool open)
    {
        if (open) { hand.Seek(hand.Filter ?? ""); search.Visible = true; takes = text; }
        else { text.Clear(); search.Visible = false; hand.Seek(null); if (rows.IsVisibleInTree()) rows.GrabFocus(); }
        rows.Top0(); Tell();
    }

    public void NamePlace() { takes = named; Tell(); }
    private void MarkPlace() { if (named.Text.Trim() is { Length: > 0 } given) hand.Runs?.Invoke(SolveHistory.MarkRow, given); }

    public void Step()
    {
        ask.Step();
        if (takes is not { } one || !IsInstanceValid(one)) { takes = null; return; }
        if (!one.IsVisibleInTree()) return;
        takes = null; one.GrabFocus(); if (one is LineEdit field) { field.Edit(); field.SelectAll(); }
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); headed = null; (offered, said, noted, tiles) = ([], [], null, []); SessionWidgets.Clear(deeds); SessionWidgets.Clear(says);
        if (PartStyles.Stands) foreach (Label label in new[] { count, note }) { var (font, size) = PartDress.Face(Parts.History, TextRole.Hint, t); label.AddThemeFontOverride("font", font); label.AddThemeFontSizeOverride("font_size", size); label.AddThemeColorOverride("font_color", PartDress.Ink(Parts.History, label == note ? PartCell.Old : PartCell.Dim)); }
        ask.Dress(); due = true; Tell();
    }

    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        due = true; if (on) Fill();
        if (filled == Filled) return;
        filled = Filled; Safe.Raise(Changed);
    }

    private void Fill()
    {
        due = false; Head(); ask.Tell();
        if (place.Visible != history.Naming) { place.Visible = history.Naming; if (history.Naming) takes = named; else named.Clear(); }
        if (hand.Filter == null && search.Visible) { search.Visible = false; text.Clear(); }
        string found = hand.Found is { } of ? of.Keys.Count.ToString(CultureInfo.InvariantCulture) + (of.All ? "" : " so far") : ""; if (count.Text != found) count.Text = found;
        string? now = hand.Tree.Stopped ?? history.Going ?? hand.Tree.Note ?? (List == Lists.Places ? history.Unmarked : null);
        if (now != noted) { noted = now; note.Text = now ?? ""; note.Visible = now != null; }
        // A part that says nothing new makes nothing anew.
        string[] made = TreeHand.StepOf(hand.Tree.Chosen) is { } step && hand.Tree.EntryOf(step) is { } chosen ? SolveHistoryWords.Macros(chosen.Origin).Where(one => MacroOf?.Invoke(one) != null).ToArray() : [];
        IReadOnlyList<PartCell> cells = Cells(); if (!cells.SequenceEqual(said) || !made.SequenceEqual(tiles)) { (said, tiles) = (cells, made); SessionWidgets.Clear(says); if (made.Length > 0) { var line = new HFlowContainer { Name = "HistoryTiles" }; says.AddChild(line); MacroTile.Before(line, made, MacroOf, tokens()); } foreach (PartCell cell in cells) says.AddChild(PartDress.Says(Parts.History, cell, tokens())); }
        IReadOnlyList<TreeDeed> can = hand.Deeds(); if (!can.SequenceEqual(offered)) { offered = can; Offer(); }
        rows.Fill();
    }

    private IReadOnlyList<PartCell> Cells() => history.Refused is { Why: var why } ? [.. hand.Details(), new PartCell(why, "state.invalid", TextRole.Hint)] : hand.Details();

    private void Head()
    {
        string now = $"{List} {history.Marks.Count} {hand.Tree.Stretches.Count + hand.Older.Count} {hand.Tree.HiddenWords} {hand.Tree.ShowsHidden} {hand.Tree.ShownLine == hand.Tree.HereLine} {hand.Tree.Stopped != null}"; if (now == headed) return;
        headed = now; bool held = GetViewport()?.GuiGetFocusOwner() is { } owner && head.IsAncestorOf(owner); string? focused = held ? GetViewport()!.GuiGetFocusOwner().Name.ToString() : null; SessionWidgets.Clear(head);
        void Made(string name, string word, string tip, Action press, bool? down = null) { var button = new OwnedButton(name, word, tip, down != null); if (down is { } pressed) button.SetPressedNoSignal(pressed); button.Pressed += () => { hand.Comes(Parts.History); press(); }; head.AddChild(button); if (name == focused) button.CallDeferred(Control.MethodName.GrabFocus); }
        Made("HistoryGoal", "Goal", "Begins a goal with a name of your own (G)", hand.Tree.NewGoal);
        Made("HistoryMark", "Mark place", "Marks where you are, to return to it later", () => { history.Name(); takes = named; });
        if (history.Marks.Count > 0) Made("HistoryPlaces", $"Places {history.Marks.Count}", "The places that you marked", () => Show(Lists.Places), List == Lists.Places);
        int stretches = hand.Tree.Stretches.Count + hand.Older.Count; if (stretches > 0) Made("HistoryStretches", $"Stretches {stretches}", "The marked stretches and the recordings", () => Show(Lists.Stretches), List == Lists.Stretches);
        Made("HistorySeek", "Find", "Looks for a goal, a line, a stretch, a place or words (/)", () => Seek(hand.Filter == null), hand.Filter != null);
        if (hand.Tree.HiddenLines > 0) Made("HistoryHidden", hand.Tree.HiddenWords, hand.Tree.ShowsHidden ? "Hides the hidden lines again" : "Shows the lines that you hid", () => hand.Tree.ShowHidden(!hand.Tree.ShowsHidden), hand.Tree.ShowsHidden);
        if (hand.Tree.ShownLine != hand.Tree.HereLine) Made("HistoryMine", "Show my line", "The list shows another line than the one where you are", () => hand.Tree.Look(null));
        if (hand.Tree.Stopped != null) Made("HistoryGoOn", "Go on", "Goes on with the way that stopped. Asks first", hand.Tree.GoOn);
    }

    private void Offer()
    {
        bool held = GetViewport()?.GuiGetFocusOwner() is { } owner && deeds.IsAncestorOf(owner); string? focused = held ? GetViewport()!.GuiGetFocusOwner().Name.ToString() : null; SessionWidgets.Clear(deeds);
        foreach (TreeDeed deed in offered)
        {
            string why = deed.Why is { } not ? RowGate.Prefix + not : deed.Key == null ? deed.Tip : $"{deed.Tip} ({deed.Key})"; var button = new OwnedButton("HistoryDeed_" + deed.Id, deed.Word, why) { Disabled = deed.Why != null };
            button.Pressed += () => { hand.Comes(Parts.History); hand.Do(deed.Id); }; deeds.AddChild(button); if (button.Name.ToString() == focused) button.CallDeferred(Control.MethodName.GrabFocus);
        }
        if (held && !deeds.GetChildren().Any(one => one.Name.ToString() == focused)) rows.CallDeferred(Control.MethodName.GrabFocus);
    }

    // ----- the rows -----

    // One row that is drawn: of the tree or of another list, or a turn of the step that is open.
    private readonly record struct Line(TreeRow? Row, int Turn);

    private sealed partial class Rows : Control, IKeepsKeys
    {
        private static readonly string[] Moves = { "Up", "Down", "Left", "Right", "Home", "End", "PageUp", "PageDown", "Slash", "F9" };
        private readonly HistoryList of; private readonly List<Line> lines = new(); private IReadOnlyList<string> keys = [];
        // listed: the first row of a list that is not the tree. inner: how many turns of the open step are above the sight. turn: the turn that the keys are at.
        private long listed, inner; private int turn; private string? under; private bool taking;

        public Rows(HistoryList of)
        {
            this.of = of; Name = "HistoryRows"; (SizeFlagsHorizontal, SizeFlagsVertical, FocusMode, ClipContents) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill, FocusModeEnum.All, true);
            Resized += Fill; MouseExited += () => { under = null; if (Steps) Tree.Over(null); QueueRedraw(); };
            FocusEntered += () => { Hand.Comes(Parts.History); if (Tree.Chosen == null && Steps && Tree.Here is { } here) Tree.Choose(here); QueueRedraw(); }; FocusExited += QueueRedraw;
        }

        private TreeHand Hand => of.hand;
        private SolveTree Tree => of.hand.Tree;
        // The tree itself, and neither what was found in it nor one of the other lists.
        private bool Steps => of.List == Lists.Steps && Hand.Found == null;
        private static Color Ink(string role) => PartDress.Ink(Parts.History, role);
        private (Font Font, int Size) Face(TextRole role) => PartDress.Face(Parts.History, role, of.tokens());
        private float High { get { var (font, size) = Face(TextRole.Value); return Math.Max(font.GetHeight(size) + 2 * Gap, RowGround.Least); } }
        private static int Gap => PartStyles.Now.Of(Parts.History).Gap;
        private static int Inset => Math.Max(PartStyles.Now.Of(Parts.History).Inset, RowGround.Form?.Margins?.Left ?? 0);
        private int Fit => Math.Max(1, (int)(Size.Y / High));

        // The open step as a row of the list, or -1, and how many rows its turns take.
        private (int Row, int Turns) Open => Steps && Hand.Opened is { } step && SolveTree.StepKey(step) is var key && Tree.RowOf(key) is >= 0 and var row && Tree.Range(row, 1) is [{ Kind: TreeRowKind.Step } one] && one.Key == key ? (row, Hand.OpenTurns is { Count: > 0 } turns ? turns.Count : 1) : (-1, 0);
        private long All => Steps ? Tree.Count + Open.Turns : keys.Count;
        private long First0 { get { if (!Steps) return listed; long top = (long)Tree.Top; var (row, turns) = Open; return row < 0 || top < row ? top : top == row ? row + Math.Min(inner, turns) : top + turns; } }

        public IEnumerable<(string? Row, int Turn)> Shown => lines.Select(line => (line.Row?.Key, line.Turn));
        public void Top0() { listed = 0; if (of.bar.Value != First0) of.bar.SetValueNoSignal(First0); }
        public void First() { Fill(); if (lines.FirstOrDefault(line => line.Row != null) is { Row: { } row }) Tree.Choose(row.Key); }

        // The list stands at this row: also in the middle of the turns of the open step, whose own row then stays at the top.
        public void To(long first)
        {
            if (taking) return;
            first = Math.Clamp(first, 0, Math.Max(0, All - Fit));
            if (!Steps) listed = first;
            else { var (row, turns) = Open; if (row < 0 || first <= row) { inner = 0; Tree.Scroll(first); } else if (first <= row + turns) { inner = first - row; Tree.Scroll(row); } else { inner = turns; Tree.Scroll(first - turns); } }
            Fill();
        }

        public void Fill()
        {
            if (!PartStyles.Stands || !IsInstanceValid(this)) return;
            keys = Hand.Found?.Keys ?? of.List switch { Lists.Places => of.history.Marks.Select(TreeHand.KeyOf).ToArray(), Lists.Stretches => Tree.Stretches.Reverse().Select(one => one.Key).Concat(Hand.Older.Reverse().Select(TreeHand.KeyOf)).ToArray(), _ => [] };
            lines.Clear(); int fit = Fit;
            if (!Steps) { listed = Math.Clamp(listed, 0, Math.Max(0, keys.Count - Fit)); for (long i = listed; i < keys.Count && lines.Count < fit; i++) if (Hand.RowFor(keys[(int)i]) is { } row) lines.Add(new(row, 0)); }
            else
            {
                var (open, turns) = Open; int top = (int)Math.Min((long)Tree.Top, Math.Max(0, Tree.Count - 1));
                foreach (TreeRow row in Tree.Range(top, fit))
                {
                    if (lines.Count >= fit) break;
                    lines.Add(new(row, 0)); if (top++ != open) continue;
                    for (int i = (int)Math.Min(top - 1 == (int)Tree.Top ? inner : 0, turns); i < turns && lines.Count < fit; i++) lines.Add(new(null, i + 1));
                }
            }
            long all = All; int fits = Fit; taking = true; (of.bar.MinValue, of.bar.MaxValue, of.bar.Page) = (0, Math.Max(all, 1), fits); of.bar.SetValueNoSignal(First0); taking = false; of.bar.Visible = all > fits;
            QueueRedraw();
        }

        // ----- the look -----

        public override void _Draw()
        {
            if (!PartStyles.Stands) return;
            float high = High, y = 0; var (font, size) = Face(TextRole.Value); var (small, smaller) = Face(TextRole.Hint); int gap = Gap, inset = Inset; bool styled = RowGround.Form != null, ringed = false;
            if (lines.Count == 0) { string none = Tree.Present == null ? SolveHistoryWords.NoSolve : Hand.Found is { } found ? found.All ? "Nothing has this in its name or its words" : "Nothing yet" : of.List == Lists.Steps ? Tree.Note == null ? SolveHistoryWords.None : "" : "Nothing is marked yet"; DrawMultilineString(small, new Vector2(inset, gap + small.GetAscent(smaller)), none, HorizontalAlignment.Left, Math.Max(1, Size.X - 2 * inset), smaller, -1, Ink(PartCell.Dim)); }
            foreach (Line line in lines)
            {
                var box = new Rect2(0, y, Size.X, high); float baseAt = y + Mathf.Round((high - font.GetHeight(size)) / 2) + font.GetAscent(size);
                if (line.Row is not { } row) { Turn(line.Turn, box, baseAt, font, size); y += high; continue; }
                bool chosen = row.Chosen && turn == 0, hovers = row.Key == under, keys = chosen && HasFocus(); Ground(box, chosen, hovers, keys, styled, ref ringed);
                float left = inset + Math.Min(row.Depth, 6) * 3 * gap, right = Size.X - inset; string ink = Tree.Stale ? PartCell.Old : row.Kind is TreeRowKind.NoGoal or TreeRowKind.Unread or TreeRowKind.Elsewhere || row.Late ? PartCell.Dim : PartCell.Plain; if (row.Line?.Dropped == true) ink = PartCell.Off;
                // The sign at the left: what opens and closes, or what the row is.
                string? sign = row.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal or TreeRowKind.Fork && Steps ? row.Folded ? "fold.closed" : "fold.open" : row.Kind == TreeRowKind.Step && Steps ? Hand.Opened is { } step && SolveTree.StepKey(step) == row.Key ? "fold.open" : null : null;
                if (sign != null) Sign(sign, left, y, high, size, ink); left += size + gap;
                if (row.Kind == TreeRowKind.Fork) { Sign("history.branch", left, y, high, size, ink); left += size + gap; }
                // From the right: the count or the number, and before it the marks in words, so that no colour alone says one.
                var ends = new List<(string Words, string Ink)>(); if (row.Detail.Length > 0) ends.Add((row.Detail, PartCell.Dim));
                if (row.Entry is { } entry && Hand.Finished.TryGetValue(entry.Entry, out int[]? orbits)) ends.Add(("finished " + string.Join(", ", orbits.Select(orbit => OrbitAtlas.Name(orbit))), "severity.ok"));
                foreach (string mark in row.Marks.Reverse()) ends.Add((mark, mark == TreeWords.Here ? "accent.line" : mark == TreeWords.Counts ? PartCell.Plain : PartCell.Dim)); if (row.Inside) ends.Add(("\u2026", "mark.selected"));
                float least = Math.Min(Wide(font, size, row.Words), (right - left) * .5f);
                foreach (var (said, its) in ends)
                {
                    // What has no room loses its last parts ("14 steps, 69 turns" says "14 steps"), and is never cut inside a word; the tip says all of it.
                    string words = said; float wide = Wide(small, smaller, words); bool Fits() => right - wide >= left + least + gap;
                    while (!Fits() && words.LastIndexOf(',') is > 0 and var cut) { words = words[..cut]; wide = Wide(small, smaller, words); }
                    if (!Fits()) continue;
                    DrawString(small, new Vector2(right - wide, baseAt), NumberKeeper.Words(this, small, smaller, words, right - wide, wide), HorizontalAlignment.Left, wide + 1, smaller, Ink(Tree.Stale ? PartCell.Old : its)); right -= wide + 2 * gap;
                }
                DrawString(font, new Vector2(left, baseAt), NumberKeeper.Words(this, font, size, row.Words, left, Math.Max(1, right - left)), HorizontalAlignment.Left, Math.Max(1, right - left), size, Ink(ink));
                y += high;
            }
            if (HasFocus() && !ringed) DrawRect(new Rect2(.5f, .5f, Size.X - 1, Size.Y - 1), Ink("accent.line"), false, 1);
        }

        private void Turn(int number, Rect2 box, float baseAt, Font font, int size)
        {
            bool ringed = false, chosen = turn == number; Ground(box, chosen, under == TurnKey(number), chosen && HasFocus(), RowGround.Form != null, ref ringed); float left = Inset + 2 * (size + Gap); IReadOnlyList<int>? turns = Hand.OpenTurns;
            if (turns == null || turns.Count == 0) { DrawString(font, new Vector2(left, baseAt), NumberKeeper.Words(this, font, size, turns == null ? SolveHistoryWords.Reading : Hand.TurnsUntold ?? "it has no turns", left, Size.X - left), HorizontalAlignment.Left, Size.X - left, size, Ink(PartCell.Pending)); return; }
            DrawString(font, new Vector2(left, baseAt), NumberKeeper.Words(this, font, size, turns[number - 1].ToString("+0;-0", CultureInfo.InvariantCulture), left, Size.X - left), HorizontalAlignment.Left, -1, size, Ink(PartCell.Plain)); var (small, smaller) = Face(TextRole.Hint); string place = $"turn {number} of {turns.Count}"; float wide = Wide(small, smaller, place);
            if (Size.X - Inset - wide > left + size * 4) DrawString(small, new Vector2(Size.X - Inset - wide, baseAt), place, HorizontalAlignment.Left, -1, smaller, Ink(PartCell.Dim));
        }

        private void Ground(Rect2 box, bool chosen, bool hovers, bool keys, bool styled, ref bool ringed)
        {
            if (styled) { ringed |= keys; RowGround.Draw(this, box, (chosen ? PartStates.Chosen : 0) | (hovers ? PartStates.Hover : 0) | (keys ? PartStates.Focus : 0)); }
            else if (chosen || hovers) DrawRect(new Rect2(1, box.Position.Y + 1, Size.X - 2, box.Size.Y - 2), Ink(chosen ? "mark.selected" : "mark.hovered"), false, 1);
        }
        private void Sign(string icon, float x, float y, float high, int size, string ink)
        {
            if (Signs.Draw(this, new Vector2(x, y + (high - size) / 2), icon, size, Ink(ink), PartStates.Rest, true)) return;
            var (font, _) = Face(TextRole.Value); DrawString(font, new Vector2(x, y + (high - font.GetHeight(size)) / 2 + font.GetAscent(size)), NumberKeeper.Words(this, font, size, ChromeIcons.Fallback(icon), x, Size.X - x), HorizontalAlignment.Left, -1, size, Ink(ink));
        }
        private static float Wide(Font font, int size, string words) => Mathf.Ceil(font.GetStringSize(words, HorizontalAlignment.Left, -1, size).X);

        // ----- the pointer -----

        private static string TurnKey(int number) => "turn/" + number.ToString(CultureInfo.InvariantCulture);
        private Line? At(float y) => (int)(y / High) is var i && i >= 0 && i < lines.Count ? lines[i] : null;
        private bool OnFold(TreeRow row, float x) => x < Inset + Math.Min(row.Depth, 6) * 3 * Gap + Face(TextRole.Value).Size + Gap;

        public override string _GetTooltip(Vector2 at) => At(at.Y) switch
        {
            { Row: { } row } => string.Join("\n", new[] { row.Words, row.Detail, row.Entry is { } entry ? SolveHistoryWords.Detail(entry, TimeZoneInfo.Local) : null, string.Join(", ", row.Marks), row.Why }.Where(part => !string.IsNullOrEmpty(part)).Distinct()),
            { Turn: > 0 } when Hand.OpenTurns is { Count: > 0 } => "Enter, or a second press, goes back to the place after this turn. Asks first", _ => "",
        };

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseMotion move:
                    string? now = At(move.Position.Y) switch { { Row: { } row } => row.Key, { Turn: > 0 and var number } => TurnKey(number), _ => null }; if (now == under) return;
                    under = now; if (Steps) Tree.Over(now?.StartsWith("turn/", StringComparison.Ordinal) == true ? null : now); MouseDefaultCursorShape = now == null ? CursorShape.Arrow : CursorShape.PointingHand; QueueRedraw(); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown, Pressed: true } wheel: AcceptEvent(); To(First0 + (wheel.ButtonIndex == MouseButton.WheelUp ? -3 : 3) * Math.Max(1, (int)wheel.Factor)); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.Left or MouseButton.Right, Pressed: true } press:
                    AcceptEvent(); GrabFocus(); Hand.Comes(Parts.History); if (At(press.Position.Y) is not { } line) return;
                    if (line.Row is not { } hit) { turn = line.Turn; if (press.DoubleClick && Hand.Opened is { } open) Hand.Inside(open, turn); QueueRedraw(); return; }
                    turn = 0; if (hit.Kind is TreeRowKind.Unread or TreeRowKind.Elsewhere) return;
                    bool was = hit.Chosen; Tree.Choose(hit.Key);
                    if (press.ButtonIndex == MouseButton.Right) { of.menu.Open(GetScreenPosition() + press.Position); return; }
                    if (Steps && hit.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal or TreeRowKind.Fork && OnFold(hit, press.Position.X)) { Tree.Toggle(hit.Key); return; }
                    if (press.DoubleClick && was) { if (hit.Kind is TreeRowKind.Goal or TreeRowKind.NoGoal && Steps) Tree.Toggle(hit.Key); else Hand.Key("Enter"); }
                    return;
                case InputEventKey { Pressed: true, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)); if (!Keeps(name)) return;
                    AcceptEvent(); Keyed(name, key.Echo); return;
            }
        }

        // ----- the keys -----

        public bool Keeps(string key) => Moves.Contains(key) || TreeHand.Keys.Contains(key) || key == "Escape" && (Tree.Question != null || Hand.Range != null || Hand.Filter != null || of.List != Lists.Steps || turn > 0);

        private void Keyed(string name, bool echo)
        {
            Hand.Comes(Parts.History); int turns = Hand.OpenTurns?.Count ?? 0; bool opened = Hand.Opened is { } open && SolveTree.StepKey(open) == Tree.Chosen && Steps;
            switch (name)
            {
                case "Slash": if (!echo) of.Seek(true); return;
                case "F9": return;
                case "Escape": if (Tree.Question != null) Tree.Leave(); else if (Hand.LeaveRange()) { } else if (turn > 0) turn = 0; else if (Hand.Filter != null) of.Seek(false); else of.Show(Lists.Steps); QueueRedraw(); return;
                case "Enter" or "Kp Enter" when turn > 0 && Hand.Opened is { } step: if (!echo) Hand.Inside(step, turn); return;
                case "Right" when opened && turn == 0: if (turns > 0) { turn = 1; Into(); } return;
                case "Right" when TreeHand.StepOf(Tree.Chosen) is > 0 and var to && Steps && Tree.EntryOf(to) != null: Hand.Open(to); turn = 0; return;
                case "Left" when turn > 0: turn = 0; Into(); return;
                case "Left" when opened: Hand.Open(Hand.Opened!.Value, false); return;
                case "Left" or "Right": if (Steps) Tree.Fold(name == "Left"); Into(); return;
                case "Down" when opened && turn < turns: turn++; Into(); return;
                case "Up" when opened && turn > 0: turn--; Into(); return;
                case "Up": Move(-1); return;
                case "Down": turn = 0; Move(1); return;
                case "PageUp": turn = 0; Move(-Math.Max(1, Fit - 1)); return;
                case "PageDown": turn = 0; Move(Math.Max(1, Fit - 1)); return;
                case "Home": turn = 0; Move(-int.MaxValue / 2); return;
                case "End": turn = 0; Move(int.MaxValue / 2); return;
                default: if (!echo || name.Contains('+')) { turn = 0; Hand.Key(name); } return;
            }
        }

        private void Move(int by)
        {
            if (Steps) { Tree.Move(by); Into(); return; }
            if (keys.Count == 0) return;
            int now = keys.ToList().IndexOf(Tree.Chosen ?? ""), to = Math.Clamp(now < 0 ? 0 : now + by, 0, keys.Count - 1); Tree.Choose(keys[to]); Into();
        }

        // What the keys are at comes into sight, and no further than that takes.
        private void Into()
        {
            long at; if (!Steps) at = keys.ToList().IndexOf(Tree.Chosen ?? ""); else { at = Tree.Chosen == null ? -1 : Tree.RowOf(Tree.Chosen); var (row, turns) = Open; if (row >= 0) at = at > row ? at + turns : at == row && turn > 0 ? row + turn : at; }
            if (at < 0) { Fill(); return; }
            // The row of the open step stays above its turns, so the turn at the top of the sight is the one behind it.
            long first = First0; int fit = Fit; if (at < first || at == first && turn > 0) To(turn > 0 ? at - 1 : at); else if (at >= first + fit) To(at - fit + 1); else Fill();
        }
    }
}
