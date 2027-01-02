using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A lane over the steps of the time line, which another part draws (ADR-D01.85 `under`). High: how high it wants to be at text size 1. TreeShape says
// where each place stands, so its columns are the line's own.
public interface ITimeLane
{
    string Name { get; }
    int High { get; }
    event Action? Changed;
    void Draw(Control on, Rect2 box, TreeShape at);
    string? Tip(long place);
}

// The round of the ADR changes, P3 (ADR-D01.15, .16 and .85, revision 7): the part `timeline`. The steps of the open solve from left to right, with the
// goals over them, the other lines below, the marked stretches with their two ends, where the solver is and which line counts. SolveTree has every
// rule, TreeHand what can be done with the chosen one, and TreeShape where it stands. Everything but the buttons is drawn in one control.
public sealed partial class TimeLine : Control, IPartControl
{
    private readonly TreeHand hand; private readonly Func<TokenSet> tokens; private readonly Lane lane; private readonly TreeAsk ask; private readonly TreeMenu menu;
    private readonly HBoxContainer tools = new() { Name = "TimeLineTools" }; private readonly Label says = new() { Name = "TimeLineSays", VerticalAlignment = VerticalAlignment.Center, TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis, ClipText = true };
    private readonly ScrollContainer asks = new() { Name = "TimeLineAsks", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true, Visible = false };
    private Button actions = null!, record = null!;
    private bool on, due = true, filled; private string? said;

    public TimeLine(TreeHand hand, Func<TokenSet> tokens)
    {
        (this.hand, this.tokens) = (hand, tokens); Name = "TimeLinePart"; ClipContents = true;
        lane = new Lane(this); ask = new TreeAsk(hand, Parts.Timeline, tokens) { Home = lane }; menu = new TreeMenu(hand);
        AddChild(lane); AddChild(says); AddChild(tools); AddChild(asks); asks.AddChild(ask); AddChild(menu);
        ask.Altered += Arrange; Resized += Arrange; hand.Changed += Tell; PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { hand.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Timeline;
    public string Title => "Time line";
    // It stands from the start of a solve on: the first goal and the first recording begin before the first step.
    public bool Filled => hand.Tree.Present != null;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    bool ISurfaceBody.Home() => true;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }
    public bool On => on;

    // The full list, for the button at the end of the line and for F9.
    public event Action? Lists;
    public Control Keys => lane;
    public TreeShape Shape => lane.Shape;

    // One place for another part over the same steps. Null takes it away.
    public void Over(ITimeLane? over) => lane.Over(over);
    public long Total => hand.Tree.Total;
    public long? PlaceOf(long step) => hand.Tree.PlaceOf(step);

    public void Step() => ask.Step();

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); SessionWidgets.Clear(tools);
        Button Made(string name, string word, string tip, Action press) { var button = new OwnedButton(name, word, tip); button.Pressed += () => { hand.Comes(Parts.Timeline); press(); }; tools.AddChild(button); return button; }
        actions = Made("TimeLineDo", "Do\u2026", "What can be done with the chosen step, goal, line or stretch", () => Menu(actions.GetScreenPosition()));
        Made("TimeLineGoal", "Goal", "Begins a goal with a name of your own (G)", hand.Tree.NewGoal);
        record = Made("TimeLineRecord", "Record", "", hand.Record);
        Made("TimeLineList", "History", "The full list of the steps (F9)", () => Lists?.Invoke());
        if (PartStyles.Stands) { var (font, size) = PartDress.Face(Parts.Timeline, TextRole.Hint, t); says.AddThemeFontOverride("font", font); says.AddThemeFontSizeOverride("font_size", size); says.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Timeline, PartCell.Dim)); }
        ask.Dress(); (due, said) = (true, null); Tell(); Callable.From(Arrange).CallDeferred();
    }

    internal void Menu(Vector2 at) { menu.Open(at); }

    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        due = true; if (on) Fill();
        if (filled == Filled) return;
        filled = Filled; Safe.Raise(Changed);
    }

    private void Fill()
    {
        due = false; lane.Shape.Follow(); ask.Tell();
        bool running = hand.Capturing != null; string word = running ? "Stop" : "Record", why = hand.WhyNoRecord is { } not ? RowGate.Prefix + not : running ? $"Ends the recording \u201c{hand.Capturing}\u201d, which becomes a stretch of the line" : "Records the steps from here on as a stretch of the line";
        if (record.Text != word) record.Text = word;
        if (record.TooltipText != why) record.TooltipText = why;
        record.Disabled = hand.WhyNoRecord != null;
        actions.Disabled = hand.Tree.Chosen == null && hand.Range == null;
        string now = Words(); if (now != said) { said = now; says.Text = now; says.TooltipText = now; }
        lane.QueueRedraw();
    }

    // Beside the buttons: what was asked last or is not there yet, or the chosen step.
    private string Words() => hand.Tree.Stopped ?? hand.Tree.Note ?? (hand.Range is var (first, last) ? hand.Details().FirstOrDefault()?.Text ?? "" : TreeHand.StepOf(hand.Tree.Chosen) is { } step ? hand.Readout(step) + (hand.Finished.TryGetValue(step, out int[]? orbits) ? " \u00b7 finished " + string.Join(", ", orbits.Select(orbit => OrbitAtlas.Name(orbit))) : "")
        : hand.Tree.NameOf(hand.Tree.Chosen) is { } name ? name + (hand.Tree.LineFor(hand.Tree.Chosen) is { } line ? " \u00b7 " + TreeWords.Counted(line.Steps, line.Turns) : hand.Tree.Goals.FirstOrDefault(one => one.Key == hand.Tree.Chosen) is { } goal ? " \u00b7 " + hand.Tree.CountsOf(goal) : "") : hand.Tree.Total == 0 ? "No step yet" : "");

    // Low, the buttons stand at the end of the line and a question in its place. Higher, both have a row of their own over it.
    private void Arrange()
    {
        if (!IsInstanceValid(this) || !PartStyles.Stands) return;
        Vector2 need = tools.GetCombinedMinimumSize(); float wide = Size.X, high = Size.Y, gap = PartStyles.Now.Of(Parts.Timeline).Gap; var (font, size) = PartDress.Face(Parts.Timeline, TextRole.Hint, tokens());
        bool tall = Tall = high >= need.Y + gap + font.GetHeight(size) * 2.4f; bool stands = ask.Stands; float row = tall ? need.Y : 0;
        if (tall)
        {
            Put(tools, new Rect2(wide - need.X, 0, need.X, need.Y)); float left = Math.Max(0, wide - need.X - 2 * gap);
            float asked = stands ? Math.Clamp(ask.GetCombinedMinimumSize().Y, need.Y, high) : need.Y;
            Put(asks, new Rect2(0, 0, left, asked)); Put(says, new Rect2(gap, 0, Math.Max(0, left - gap), need.Y));
            // The question may be higher than the row: the line goes below it while it stands, where enough of the line stays.
            float top = high - asked - gap >= font.GetHeight(size) * 2.4f ? asked + gap : need.Y + gap; if (stands && top < asked) { asked = high; Put(asks, new Rect2(0, 0, left, asked)); top = high; }
            Put(lane, new Rect2(0, top, wide, Math.Max(0, high - top)));
        }
        else
        {
            float left = Math.Max(0, wide - need.X - gap); Put(tools, new Rect2(wide - need.X, Math.Max(0, (high - need.Y) / 2), need.X, need.Y)); Put(lane, new Rect2(0, 0, left, high)); Put(asks, new Rect2(0, 0, left, high));
        }
        (asks.Visible, says.Visible, lane.Visible) = (stands, tall && !stands, lane.Size.Y > 0 && (tall || !stands));
        lane.Shape.Size(lane.Size.X, lane.Size.Y - lane.OverHigh, size); lane.QueueRedraw();
    }
    private static void Put(Control one, Rect2 at) { if (one.Position != at.Position) one.Position = at.Position; if (one.Size != at.Size) one.Size = at.Size; }
    internal bool Tall { get; private set; }

    // ----- the line -----

    private sealed partial class Lane : Control, IKeepsKeys
    {
        private static readonly string[] Moves = { "Left", "Right", "Up", "Down", "Home", "End", "PageUp", "PageDown", "F9" };
        private const int Jump = 10; private const float DragFrom = 6;
        private readonly TimeLine of; private TreeAt under; private Vector2 pointer; private ITimeLane? over;
        // What the left button holds: the place of the solver, an end of a stretch, or a step from which a stretch begins. Goes: it has moved.
        private (TreeAt What, Vector2 From, bool Goes)? drag; private long? handleAt;

        public Lane(TimeLine of)
        {
            this.of = of; Name = "TimeLineLane"; FocusMode = FocusModeEnum.All; ClipContents = true; Shape = new TreeShape(Tree);
            MouseExited += () => { under = default; QueueRedraw(); }; FocusEntered += () => { Hand.Comes(Parts.Timeline); QueueRedraw(); };
            FocusExited += () => { if (drag != null) { drag = null; handleAt = null; if (Tree.Dragged != null) Tree.Leave(); } QueueRedraw(); };
        }

        public TreeShape Shape { get; }
        private TreeHand Hand => of.hand;
        private SolveTree Tree => of.hand.Tree;
        private static Color Ink(string role) => PartDress.Ink(Parts.Timeline, role);
        private (Font Font, int Size) Face(TextRole role = TextRole.Hint) => PartDress.Face(Parts.Timeline, role, of.tokens());

        public void Over(ITimeLane? lane) { if (over != null) over.Changed -= QueueRedraw; over = lane; if (lane != null) lane.Changed += QueueRedraw; of.Arrange(); }
        // It has room only where the line itself keeps its own.
        public float OverHigh => over == null || Size.Y < (44 + over.High) * Shape.Unit ? 0 : over.High * Shape.Unit;

        // ----- the drawing -----

        public override void _Draw()
        {
            if (!PartStyles.Stands || Size.X < 20 || Size.Y < 10) return;
            Shape.Follow(); float u = Shape.Unit, y = Shape.LineAt; var (font, size) = Face(); string? chosen = Tree.Chosen;
            if (Tree.Present == null) { DrawString(font, new Vector2(Shape.Edge, y), NumberKeeper.Words(this, font, size, Tree.Note ?? "", Shape.Edge, Size.X - 2 * Shape.Edge), HorizontalAlignment.Left, Size.X - 2 * Shape.Edge, size, Ink(PartCell.Dim)); return; }
            Color early = Ink("time.early"), late = Ink("time.late"), side = Ink("branch.line"), goalInk = Ink("goal.segment"), pick = Ink("mark.selected"), hover = Ink("mark.hovered"); bool stale = Tree.Stale; if (stale) early = late = Ink(PartCell.Old);
            float X(double place) => Math.Clamp(Shape.X(place), -20, Size.X + 20);

            // The steps that are chosen for a stretch, under everything.
            if (Hand.Range is var (rangeFirst, rangeLast) && Tree.PlaceOf(rangeFirst) is { } ra && Tree.PlaceOf(rangeLast) is { } rb) DrawRect(new Rect2(X(ra - 1) + u, y - 7 * u, Math.Max(2, X(rb) - X(ra - 1)), 14 * u), Ink("stretch.handle") with { A = .35f });

            // The goals, each as long as its steps: a bar with a foot at both ends, and an open one without its right foot.
            float top = Shape.GoalTop, high = Shape.GoalHigh; int number = 0;
            foreach (TreeReach reach in Tree.Reaches)
            {
                number++; if (reach.Last < reach.First || !Seen(reach.First - 1, reach.Last)) continue;
                float a = X(reach.First - 1) + u, b = Math.Max(a + 3 * u, X(reach.Last) - u); bool its = chosen == reach.Goal.Key, hovers = under.Key == reach.Goal.Key; Color ink = its ? pick : hovers ? hover : goalInk; float wide = its || hovers ? 2 * u : u;
                float bar = top + high - 2 * u; DrawLine(new Vector2(a, bar), new Vector2(b, bar), ink, wide + u); DrawLine(new Vector2(a, bar), new Vector2(a, bar + 4 * u), ink, wide);
                if (!reach.Goal.Open) DrawLine(new Vector2(b, bar), new Vector2(b, bar + 4 * u), ink, wide);
                string words = number.ToString(System.Globalization.CultureInfo.InvariantCulture), all = words + " " + reach.Goal.Name; float room = b - a - 3 * u;
                if (high >= size) { string fits = NumberKeeper.Words(this, font, size, all, a + 2 * u, room); if (Wide(font, size, words) <= room) DrawString(font, new Vector2(a + 2 * u, top + font.GetAscent(size) - 1), Wide(font, size, all) <= room ? all : fits, HorizontalAlignment.Left, room, size, its ? pick : Ink(PartCell.Dim)); }
                else if (Wide(font, (int)(8 * u), words) <= room) DrawString(font, new Vector2(a + 2 * u, bar - 2 * u), words, HorizontalAlignment.Left, room, (int)Math.Max(7, 8 * u), its ? pick : Ink(PartCell.Dim));
            }

            // The line itself. What the solver has undone or has not come to is thinner and broken, so that no colour alone says it.
            float start = X(0), read = X(Tree.Missing), meets = X(Tree.Meets), end = X(Tree.Total);
            if (Tree.Missing > 0) Broken(new Vector2(start, y), new Vector2(read, y), Ink(PartCell.Old), u, 2 * u, 4 * u);
            if (meets > read) DrawLine(new Vector2(read, y), new Vector2(meets, y), early, 3 * u);
            if (end > meets) Broken(new Vector2(Math.Max(read, meets), y), new Vector2(end, y), late, 1.5f * u, 4 * u, 3 * u);
            if (Tree.Missing == 0) DrawLine(new Vector2(start, y - 5 * u), new Vector2(start, y + 5 * u), early, 2 * u);
            if (Shape.Each >= TreeShape.Apart * u)
                for (long place = Math.Max(Tree.Missing + 1, (long)Math.Floor(Shape.From)); place <= Math.Min(Tree.Total, (long)Math.Ceiling(Shape.From + Shape.Span)); place++) { float at = Shape.X(place); bool past = place <= Tree.Meets; DrawLine(new Vector2(at, y - (past ? 4 : 3) * u), new Vector2(at, y + (past ? 4 : 3) * u), past ? early : late, past ? 1.5f * u : u); }

            // The other lines, each from the step where it leaves. What has no row of its own is counted at its fork.
            foreach (TreeLane lane in Shape.Lanes)
            {
                if (lane.Cut || lane.To < 0 || lane.From > Size.X) continue;
                TreeSide one = Tree.Sides[lane.Side]; bool its = chosen == one.Line.Key, hovers = under.Key == one.Line.Key; Color ink = its ? pick : hovers ? hover : one.Line.Dropped ? Ink(PartCell.Off) : side; float wide = its || hovers ? 2 * u : 1.3f * u, row = Shape.RowAt(lane.Row), from = one.On >= 0 && !Shape.Lanes[one.On].Cut ? Shape.RowAt(Shape.Lanes[one.On].Row) : y;
                DrawLine(new Vector2(lane.From, from + 2 * u), new Vector2(lane.From, row), ink, wide); DrawLine(new Vector2(lane.From, row), new Vector2(lane.From + 4 * u, row), ink, wide); Broken(new Vector2(lane.From + 4 * u, row), new Vector2(Math.Min(lane.To, Size.X + 20), row), ink, wide, 5 * u, 2 * u);
                DrawCircle(new Vector2(lane.From + 4 * u, row), 2 * u, ink); DrawCircle(new Vector2(lane.To, row), 2.5f * u, ink, false, u);
                if (Shape.RowHigh >= size && lane.To - lane.From > 40 * u) { float room = lane.To - lane.From - 12 * u; DrawRect(new Rect2(lane.From + 8 * u, row - size * .55f, Math.Min(room, Wide(font, size, one.Line.Called)) + 2 * u, size * 1.1f), Ink("ground.read")); DrawString(font, new Vector2(lane.From + 9 * u, row - font.GetHeight(size) / 2 + font.GetAscent(size)), NumberKeeper.Words(this, font, size, one.Line.Called, lane.From + 9 * u, room), HorizontalAlignment.Left, room, size, its ? pick : one.Line.Dropped ? Ink(PartCell.Off) : Ink(PartCell.Dim)); }
            }
            foreach (var (x, count, first) in TreeShape.Cuts(Shape.Lanes))
            {
                float row = Shape.SidesTop + Shape.RowHigh / 2; DrawLine(new Vector2(x, y + 2 * u), new Vector2(x, row), side, 1.3f * u); DrawLine(new Vector2(x, row), new Vector2(x + 4 * u, row), side, 1.3f * u);
                string more = "+" + count; DrawString(font, new Vector2(x + 5 * u, row + size * .35f), NumberKeeper.Words(this, font, size, more, x + 5 * u, Size.X - x - 5 * u), HorizontalAlignment.Left, -1, size, side);
            }

            // The marked stretches: a bracket at each end, open to the other one, and a thin line between them below the steps.
            foreach (var (stretch, a, b) in Shape.Marked())
            {
                if (b < 0 || a > Size.X) continue;
                bool its = chosen == stretch.Key; Color ink = its ? pick : under.Key == stretch.Key ? hover : Ink("stretch.handle"); float wide = its ? 2 * u : 1.3f * u, low = y + 6 * u, first = a, last = b;
                if (drag is { Goes: true, What: { What: TreeHit.Handle } held } && held.Key == stretch.Key && handleAt is { } to && Tree.PlaceOf(to) is { } place) { if (held.Handle == 0) first = Shape.X(place - 1) + 1; else last = Shape.X(place); }
                Bracket(first, y, low, 1, ink, wide); Bracket(last, y, low, -1, ink, wide); DrawLine(new Vector2(first, low), new Vector2(last, low), ink, u * .8f);
            }

            // Where the solver is and the line that counts: two signs of their own, a wedge that points down at the step and a flag at the end of the line.
            if (Tree.CountsLine is { } counts && End(counts) is var (cx, cy)) { Color flag = Ink("ink.primary"); DrawLine(new Vector2(cx, cy - 8 * u), new Vector2(cx, cy + 3 * u), flag, 1.3f * u); DrawColoredPolygon(new[] { new Vector2(cx, cy - 8 * u), new Vector2(cx + 6 * u, cy - 5.5f * u), new Vector2(cx, cy - 3 * u) }, flag); }
            foreach (var (step, orbits) in Hand.Finished) if (Shape.Point(step) is var (fx, fy) && fx > -10 && fx < Size.X + 10) { float r = 3.5f * u; var diamond = new[] { new Vector2(fx, fy - r), new Vector2(fx + r, fy), new Vector2(fx, fy + r), new Vector2(fx - r, fy) }; DrawColoredPolygon(diamond, Ink("severity.ok")); DrawPolyline(diamond.Append(diamond[0]).ToArray(), Ink("ground.read"), u); }
            if (TreeHand.StepOf(chosen) is { } step_ && Shape.Point(step_) is var (px, py)) DrawCircle(new Vector2(px, py), 5 * u, pick, false, 2 * u);
            if (under is { What: TreeHit.Step or TreeHit.Finish, Step: { } above } && drag == null && Shape.Point(above) is var (ux, uy)) DrawCircle(new Vector2(ux, uy), 5 * u, hover, false, u);
            if (Tree.Here is { } here && Shape.Point(here) is var (hx, hy)) Wedge(hx, hy, u, Ink("accent.line"), Tree.Dragged == null);
            if (Tree.Dragged is { } dragged && Shape.Point(dragged) is var (dx, dy)) Wedge(dx, dy, u, Ink("accent.line"), true);

            if (over != null && OverHigh > 0) over.Draw(this, new Rect2(0, Size.Y - OverHigh, Size.X, OverHigh), Shape);
            // At the pointer, or beside the chosen step where no other place of the part has its words.
            if (Tree.Pointer is { } pointed) Bubble(pointed, pointer, font, size);
            else if (drag is { Goes: true, What.What: TreeHit.Handle } && handleAt is { } handle) Bubble(Tree.NameOf(SolveTree.StepKey(handle)) ?? "", pointer, font, size);
            else if (!of.Tall && HasFocus() && TreeHand.StepOf(chosen) is { } focused && Shape.Point(focused) is var (bx, by)) Bubble(Hand.Range != null ? Hand.Details().FirstOrDefault()?.Text ?? "" : Hand.Readout(focused), new Vector2(bx, by), font, size);
            if (HasFocus()) DrawRect(new Rect2(.5f, .5f, Size.X - 1, Size.Y - 1), Ink("accent.line"), false, 1);
        }

        private bool Seen(double first, double last) => Shape.X(last) >= 0 && Shape.X(first) <= Size.X;
        private (float X, float Y)? End(long line)
        {
            if (line == Tree.ShownLine) return Shape.X(Tree.Total) is var x && x <= Size.X + 2 ? (x, Shape.LineAt) : null;
            foreach (TreeLane lane in Shape.Lanes) if (Tree.Sides[lane.Side].Line.Line == line) return lane.Cut ? (lane.From, Shape.SidesTop + Shape.RowHigh / 2) : (lane.To, Shape.RowAt(lane.Row));
            return null;
        }
        private static float Wide(Font font, int size, string words) => Mathf.Ceil(font.GetStringSize(words, HorizontalAlignment.Left, -1, size).X);
        private void Broken(Vector2 from, Vector2 to, Color ink, float wide, float dash, float gap) { if (from.X < -dash) from.X = -dash; for (float x = from.X; x < to.X; x += dash + gap) DrawLine(new Vector2(x, from.Y), new Vector2(Math.Min(to.X, x + dash), to.Y), ink, wide); }
        private void Bracket(float x, float y, float low, int way, Color ink, float wide) { float u = Shape.Unit; DrawLine(new Vector2(x, y - 6 * u), new Vector2(x, low), ink, wide); DrawLine(new Vector2(x, y - 6 * u), new Vector2(x + way * 4 * u, y - 6 * u), ink, wide); DrawLine(new Vector2(x, low), new Vector2(x + way * 4 * u, low), ink, wide); }
        private void Wedge(float x, float y, float u, Color ink, bool full)
        {
            var points = new[] { new Vector2(x - 5 * u, y - 11 * u), new Vector2(x + 5 * u, y - 11 * u), new Vector2(x, y - 3 * u) };
            if (full) DrawColoredPolygon(points, ink); else DrawPolyline(points.Append(points[0]).ToArray(), ink, 1.3f * u);
            DrawLine(new Vector2(x, y - 4 * u), new Vector2(x, y + 5 * u), ink, 1.5f * u);
        }
        // Words with a ground of their own, inside the part and beside the point that they are about.
        private void Bubble(string words, Vector2 at, Font font, int size)
        {
            if (words.Length == 0) return;
            float pad = 4 * Shape.Unit, wide = Math.Min(Size.X - 2, Wide(font, size, words) + 2 * pad), high = font.GetHeight(size) + 2 * Shape.Unit, x = at.X + 12 * Shape.Unit + wide <= Size.X ? at.X + 12 * Shape.Unit : at.X - 12 * Shape.Unit - wide; x = Math.Clamp(x, 1, Math.Max(1, Size.X - wide - 1));
            var box = new Rect2(x, Math.Clamp(at.Y - high / 2, 1, Math.Max(1, Size.Y - high - 1)), wide, high); DrawRect(box, Ink("ground.raised")); DrawRect(box, Ink("line.strong"), false, 1);
            DrawString(font, new Vector2(box.Position.X + pad, box.Position.Y + Shape.Unit + font.GetAscent(size)), NumberKeeper.Words(this, font, size, words, box.Position.X + pad, wide - 2 * pad), HorizontalAlignment.Left, wide - 2 * pad, size, Ink(PartCell.Plain));
        }

        public override string _GetTooltip(Vector2 at)
        {
            if (drag != null) return "";
            if (OverHigh > 0 && at.Y >= Size.Y - OverHigh) return over!.Tip((long)Math.Round(Shape.PlaceAt(at.X))) ?? "";
            TreeAt here = Shape.At(at.X, at.Y, Hand.Finished);
            return here switch
            {
                { What: TreeHit.Here } => "You are here. Drag it to another step to go there",
                { What: TreeHit.Handle, Key: { } key } => $"{(here.Handle == 0 ? "First" : "Last")} step of \u201c{Tree.NameOf(key)}\u201d. Drag it to move this end",
                { What: TreeHit.Goal, Key: { } key } when Tree.Goals.FirstOrDefault(goal => goal.Key == key) is { } goal => $"Goal {Number(goal)}: {goal.Name}{(goal.Open ? " (open)" : "")}\n{Tree.CountsOf(goal)}",
                { What: TreeHit.Fork, Key: { } key } when Tree.LineFor(key) is { } line => $"{line.Called}: {TreeWords.Counted(line.Steps, line.Turns)}{(line.Line == Tree.CountsLine ? "\nThis line counts" : "")}{(line.Line == Tree.HereLine ? "\nYou are on this line" : "")}{(line.Dropped ? "\nIt is hidden" : "")}",
                { Step: { } step } => Hand.Readout(step) + (Hand.Finished.TryGetValue(step, out int[]? orbits) ? "\nFinished here: " + string.Join(", ", orbits.Select(orbit => OrbitAtlas.Name(orbit))) : ""),
                _ => Tree.Missing > 0 && Shape.PlaceAt(at.X) < Tree.Missing ? TreeWords.Unread(Tree.Missing) : "",
            };
        }
        private int Number(TreeGoal goal) => Tree.Goals.ToList().IndexOf(goal) + 1;

        // ----- the pointer -----

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseMotion move: pointer = move.Position; if (drag is { } held) Drag(held, move.Position); else { TreeAt now = Shape.At(move.Position.X, move.Position.Y, Hand.Finished); if (now != under) { under = now; MouseDefaultCursorShape = now.What switch { TreeHit.None => CursorShape.Arrow, TreeHit.Here or TreeHit.Handle => CursorShape.Hsize, _ => CursorShape.PointingHand }; QueueRedraw(); } } return;
                case InputEventMouseButton { ButtonIndex: MouseButton.WheelUp or MouseButton.WheelDown, Pressed: true } wheel:
                    AcceptEvent(); double by = wheel.Factor > 0 ? wheel.Factor : 1; bool up = wheel.ButtonIndex == MouseButton.WheelUp;
                    if (wheel.ShiftPressed) Shape.Pan((up ? -1 : 1) * Shape.Span * .1 * by); else Shape.Zoom(wheel.Position.X, Math.Pow(up ? .8 : 1.25, by));
                    QueueRedraw(); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.WheelLeft or MouseButton.WheelRight, Pressed: true } aside: AcceptEvent(); Shape.Pan((aside.ButtonIndex == MouseButton.WheelLeft ? -1 : 1) * Shape.Span * .1); QueueRedraw(); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } press:
                    AcceptEvent(); GrabFocus(); Hand.Comes(Parts.Timeline); TreeAt hit = Shape.At(press.Position.X, press.Position.Y, Hand.Finished); pointer = press.Position;
                    // The second press of a double click goes there: its question comes first, as for every other way to a step.
                    if (press.DoubleClick && hit.What is TreeHit.Step or TreeHit.Finish && hit.Key == Tree.Chosen) { Hand.Do(TreeHand.Go); return; }
                    if (hit.What == TreeHit.None) return;
                    if (hit.What is TreeHit.Here or TreeHit.Handle or TreeHit.Step or TreeHit.Finish) { drag = (hit, press.Position, false); return; }
                    Tree.Choose(hit.Key); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } release when drag is { } ends: AcceptEvent(); drag = null; Drop(ends, release.Position); return;
                case InputEventMouseButton { ButtonIndex: MouseButton.Right, Pressed: true } other:
                    AcceptEvent(); GrabFocus(); Hand.Comes(Parts.Timeline); if (Shape.At(other.Position.X, other.Position.Y, Hand.Finished) is { What: not TreeHit.None } of_) Tree.Choose(of_.What == TreeHit.Here ? SolveTree.StepKey(of_.Step!.Value) : of_.Key);
                    if (Tree.Chosen != null) of.Menu(GetScreenPosition() + other.Position); return;
                case InputEventKey { Pressed: true, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)); if (!Keeps(name)) return;
                    AcceptEvent(); Keyed(name, key.Echo); return;
            }
        }

        private void Drag((TreeAt What, Vector2 From, bool Goes) held, Vector2 at)
        {
            if (!held.Goes && at.DistanceTo(held.From) <= DragFrom * Shape.Unit) return;
            drag = held with { Goes = true }; float edge = Shape.Edge;
            if (at.X < edge) Shape.Pan(-Shape.Span * .03); else if (at.X > Size.X - edge) Shape.Pan(Shape.Span * .03);
            switch (held.What.What)
            {
                case TreeHit.Here: if (Shape.StepNear(at.X, at.Y) is { } step) Tree.Drag(step); break;
                case TreeHit.Handle: handleAt = Tree.StepAt(Math.Clamp((long)Math.Round(Shape.PlaceAt(at.X)) + (held.What.Handle == 0 ? 1 : 0), Tree.Missing + 1, Tree.Total)); break;
                default: if (held.What.Step is { } from && Shape.StepNear(at.X, Shape.LineAt) is { } to && Tree.PlaceOf(from) != null && Tree.PlaceOf(to) != null) Hand.Between(from, to); break;
            }
            QueueRedraw();
        }

        private void Drop((TreeAt What, Vector2 From, bool Goes) ends, Vector2 at)
        {
            bool inside = new Rect2(Vector2.Zero, Size).HasPoint(at); long? moved = handleAt; handleAt = null;
            if (!ends.Goes) { Tree.Choose(ends.What.What == TreeHit.Here ? SolveTree.StepKey(ends.What.Step!.Value) : ends.What.Key); return; }
            switch (ends.What.What)
            {
                case TreeHit.Here: Tree.Drop(inside); break;
                // An end that was let go outside stays where it was.
                case TreeHit.Handle: if (inside && moved is { } step) { Tree.Choose(ends.What.Key); Tree.MoveEnd(ends.What.Key!, ends.What.Handle == 1, step); } break;
                default: if (!inside) Hand.LeaveRange(); break;
            }
            QueueRedraw();
        }

        // ----- the keys -----

        public bool Keeps(string key) => Moves.Contains(key) || TreeHand.Keys.Contains(key) || key == "Escape" && (drag != null || Tree.Dragged != null || Hand.Range != null || Tree.Question != null);

        private void Keyed(string name, bool echo)
        {
            Hand.Comes(Parts.Timeline);
            switch (name)
            {
                case "Escape": drag = null; handleAt = null; if (Tree.Dragged != null || Tree.Question != null) Tree.Leave(); else Hand.LeaveRange(); QueueRedraw(); return;
                case "F9": if (!echo) of.Lists?.Invoke(); return;
                case "Left" or "Right": Tree.Walk(name == "Left" ? -1 : 1); break;
                case "PageUp" or "PageDown": Tree.Walk(name == "PageUp" ? -Jump : Jump); break;
                case "Home": Tree.Walk(-int.MaxValue / 2); break;
                case "End": Tree.Walk(int.MaxValue / 2); break;
                // Up to the goal of the chosen step, and down to the next line beside the way.
                case "Up": if ((TreeHand.StepOf(Tree.Chosen) ?? Tree.Here) is { } below && Tree.GoalOf(below) is { } goal) Tree.Choose(goal.Key); else if (Tree.Goals.FirstOrDefault(one => one.Key == Tree.Chosen) is null && Tree.LineFor(Tree.Chosen) is not null && Tree.Here is { } back) Tree.Choose(back); break;
                case "Down": Below(); break;
                default: if (!echo || name.Contains('+')) Hand.Key(name); break;
            }
            if (TreeHand.StepOf(Tree.Chosen) is { } chosen && Tree.SpotOf(chosen) is { } spot) Shape.Show(spot.Place);
            QueueRedraw();
        }

        // The lines in the order of their forks, from the one that is chosen or from the chosen step on.
        private void Below()
        {
            TreeSide[] sides = Tree.Sides.OrderBy(side => side.From).ThenBy(side => side.Line.Line).ToArray(); if (sides.Length == 0) return;
            int now = Array.FindIndex(sides, side => side.Line.Key == Tree.Chosen); long place = TreeHand.StepOf(Tree.Chosen) is { } step && Tree.SpotOf(step) is { } spot ? spot.Place : 0;
            TreeSide next = now >= 0 ? sides[(now + 1) % sides.Length] : sides.FirstOrDefault(side => side.From >= place) ?? sides[0];
            Tree.Choose(next.Line.Key); Shape.Show(next.From);
        }
    }
}
