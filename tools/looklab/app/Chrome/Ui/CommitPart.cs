using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The part `commit` (ADR-D01.9, .12, .65 and .66): the button that makes what both views show, Cancel, the lamp, the check, the goal, and the list of what the
// preview moves. All that it says, and whether the button is on, is CommitHand's; a press goes the way of every row, and nothing is decided here. Where the
// part `stops` is not on the screen, the slider stands here as a line (SliderPlace). A play lights what is there, and no word and no lamp waits for one.
public sealed partial class CommitPart : Control, IPartControl, IPlayed
{
    // So many pixels of the list are in sight at most before it scrolls.
    private const int Tallest = 260;
    private readonly CommitHand hand; private readonly Func<TokenSet> tokens;
    private readonly ScrollContainer scroll = new() { Name = "CommitScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true };
    private readonly VBoxContainer column = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill }; private readonly HFlowContainer head = new() { Name = "CommitHead" };
    private readonly PartButton commit = new("CommitMake", "", "", ControlSlots.MainButton), cancel = new("CommitCancel", "Cancel", ""), moves = new("CommitMoves", "What it moves", "What the preview moves, orbit by orbit, and the last look before the commit") { ToggleMode = true };
    private readonly Control lamp = new() { Name = "CommitLamp" }, light = new() { Name = "CommitLight", MouseFilter = MouseFilterEnum.Ignore }; private readonly HBoxContainer state = new() { Name = "CommitState" };
    private readonly VBoxContainer says = new() { Name = "CommitSays" }, goal = new() { Name = "CommitGoal" }; private readonly StopsFace line; private readonly PartLines list;
    private IReadOnlyList<(string Text, string Role)> lines = []; private IReadOnlyList<PartCell> named = []; private (string Text, string Role) said; private ulong? of;
    private IReadOnlyList<PlayedCue> cues = []; private bool on, due = true, down;

    // run: the window's way for a row of the command table, which the keys and the finder take too.
    public CommitPart(CommitHand hand, StopsHand stops, Func<TokenSet> tokens, Action<string, string?, UserEvent> run)
    {
        (this.hand, this.tokens, Name, SizeFlagsHorizontal, SizeFlagsVertical) = (hand, tokens, "CommitPart", SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        line = new StopsFace(stops, tokens, "CommitStops") { SizeFlagsVertical = SizeFlags.Fill, Visible = false };
        list = new PartLines(Parts.Commit, "CommitMoves", tokens, key => key == "Escape" && hand.Opens); list.Scroll.SizeFlagsVertical = SizeFlags.Fill;
        ClipContents = true; foreach (Control whole in new Control[] { scroll, light }) { AddChild(whole); whole.SetAnchorsPreset(LayoutPreset.FullRect); }
        scroll.AddChild(column); foreach (Control row in new Control[] { head, state, line, says, new CheckLine(hand.Check, tokens, (argument, asked) => run(CommitHand.PolicyRow, argument, asked)), goal, moves, list.Scroll }) column.AddChild(row);
        head.AddChild(commit); head.AddChild(cancel); moves.SizeFlagsHorizontal = SizeFlags.ShrinkBegin;
        commit.Pressed += () => run(CommitHand.CommitRow, null, UserEvent.Click("commit")); cancel.Pressed += () => run(CommitHand.CancelRow, null, UserEvent.Click("commit")); moves.Pressed += hand.Toggle;
        list.Pressed += (row, act) => hand.Do(row, act); list.Key += _ => { hand.Out(); if (!hand.Opens && list.HasFocus()) list.ReleaseFocus(); };
        lamp.Draw += Lamp; light.Draw += Light; list.MinimumSizeChanged += Fit; head.MinimumSizeChanged += Fit;
        hand.Changed += Tell; PartStyles.Changed += Dress; Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { hand.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Commit;
    public string Title => "Commit";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }

    /// <summary>Whether the slider stands here, because the part `stops` is not on the screen.</summary>
    public bool HasSlider { get => line.Visible; set { if (line.Visible != value) line.Visible = value; } }
    /// <summary>Whether the part has to be seen is another answer now (Seating.InSight): the frame lays out again.</summary>
    public void Seen() => Safe.Raise(Changed);
    /// <summary>The keyboard goes into the list, which the row `view.effect.scope` has opened.</summary>
    public void Take()
    {
        Fill(); if (!hand.Opens) return;
        Callable.From(() => { if (IsInstanceValid(list) && list.IsVisibleInTree()) list.GrabFocus(); }).CallDeferred();
    }

    private void Tell() { if (on) Fill(); else due = true; }
    private void Fit()
    {
        float high = Math.Min(Tallest, list.CustomMinimumSize.Y); if (!Mathf.IsEqualApprox(list.Scroll.CustomMinimumSize.Y, high)) list.Scroll.CustomMinimumSize = new Vector2(0, high);
        float least = head.GetCombinedMinimumSize().Y; if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, least)) CustomMinimumSize = new Vector2(0, least);
    }

    private void Dress() { if (!IsInstanceValid(this)) return; (lines, named, said) = ([], [], default); SessionWidgets.Clear(says); SessionWidgets.Clear(goal); Fill(); }

    private void Fill()
    {
        if (!IsInstanceValid(this)) return;
        due = false; CommitFace face = hand.Face; TokenSet t = tokens();
        (commit.Text, commit.TooltipText, commit.Disabled) = (face.Button, face.Tip, !face.On);
        (cancel.Disabled, cancel.TooltipText) = (face.Cancel == null, face.Cancel is { } does ? does + " (Esc)" : "No preview stands");
        if (face.Said != said)
        {
            said = face.Said; if (lamp.GetParent() != null) state.RemoveChild(lamp); SessionWidgets.Clear(state); state.AddChild(lamp); state.AddChild(PartDress.Says(Parts.Commit, new(said.Text, said.Role, TextRole.Label), t));
            if (PartStyles.Stands) { var (font, size) = PartDress.Face(Parts.Commit, TextRole.Label, t); float side = font.GetHeight(size); lamp.CustomMinimumSize = new Vector2(side, side); }
        }
        lamp.TooltipText = face.Lamp ? "The preview has just changed, or its picture is waited for: the commit is off until this goes out" : "Nothing is waited for"; lamp.QueueRedraw();
        if (!face.Lines.SequenceEqual(lines)) { lines = face.Lines; SessionWidgets.Clear(says); foreach (var (text, role) in lines) says.AddChild(PartDress.Says(Parts.Commit, new(text, role, TextRole.Hint), t)); }
        if (!hand.GoalWords.SequenceEqual(named)) { named = hand.GoalWords; SessionWidgets.Clear(goal); foreach (PartCell cell in named) goal.AddChild(PartDress.Says(Parts.Commit, cell, t)); }
        PreviewPair pair = hand.Pair; ulong? now = pair.Committed ? null : pair.Word?.Facts.Id; bool fresh = now != of; of = now;
        moves.Visible = now != null; moves.SetPressedNoSignal(hand.Opens); list.Scroll.Visible = hand.Opens; list.Show(hand.Rows, fresh); Fit();
    }

    // Lit it is full and unlit a ring, so the two differ without their inks.
    private void Lamp()
    {
        if (!PartStyles.Stands) return;
        Vector2 middle = lamp.Size / 2; float radius = Math.Min(lamp.Size.X, lamp.Size.Y) * .25f;
        if (hand.Face.Lamp) lamp.DrawCircle(middle, radius, PartDress.Ink(Parts.Commit, "state.lamp")); else lamp.DrawArc(middle, radius, 0, Mathf.Tau, 24, PartDress.Ink(Parts.Commit, "line.strong"), 1, true);
    }

    // ----- a play: light over the button, and the button's own pressed look while the key is down in it -----

    public void Plays(IReadOnlyList<PlayedCue> cues)
    {
        this.cues = cues; Moves();
    }
    public void Moves()
    {
        bool press = false; for (int i = 0; i < cues.Count; i++) press |= cues[i].Share < 1 && cues[i].Cue.Point == "in" && cues[i].Move.Name == "control.press";
        Down(press); light.QueueRedraw();
    }
    public void Rests() { cues = []; Down(false); light.QueueRedraw(); }

    private void Down(bool now)
    {
        if (now == down) return;
        down = now; foreach (string look in new[] { "normal", "hover", "disabled" }) if (now) commit.AddThemeStyleboxOverride(look, commit.GetThemeStylebox("pressed")); else commit.RemoveThemeStyleboxOverride(look);
    }

    private void Light()
    {
        if (cues.Count == 0 || !PartStyles.Stands) return;
        Rect2 key = commit.GetGlobalRect(); key.Position -= light.GlobalPosition; float thick = Math.Max(1, PartStyles.Now.Of(Parts.Commit).Gap / 2f);
        for (int i = 0; i < cues.Count; i++)
        {
            PlayedCue cue = cues[i]; float way = (float)cue.Eased; if (cue.Share is <= 0 or >= 1) continue;
            string role = cue.Move.Name switch { "control.refuse" => "severity.warning", "marker.pending" => "state.pending", "twist.preview" => "state.preview", "lock.set" => "mark.protected", "orbit.complete" => "severity.ok", _ => "accent.line" };
            Color ink = PartDress.Ink(Parts.Commit, role);
            // Into the part: around the key. Out of it: from the key along the row.
            if (cue.Cue.Point == "in") light.DrawRect(key.Grow(-thick / 2), ink with { A = cue.Move.Name == "control.press" ? way : 1 - way }, false, thick);
            else light.DrawRect(new Rect2(key.Position.X, key.End.Y - thick, (light.Size.X - key.Position.X) * way, thick), ink with { A = 1 - way * way });
        }
    }
}

/// <summary>The two parts of the preview over one pair. Who has the pair makes one of these, puts Stops and Commit into the frame as its parts, sends the rows
/// that it Handles through Reason and Run, and calls Step once a step after the pair has followed.</summary>
public sealed class PreviewParts
{
    private readonly ChromeFrame frame; private readonly PreviewPair pair; private readonly SliderPlace place = new();
    private bool slides; private int laid;

    public StopsHand Slider { get; }
    public CommitHand Hand { get; }
    public BeforeAfter Stops { get; }
    public CommitPart Commit { get; }

    public PreviewParts(ChromeFrame frame, PreviewPair pair, ICommitHost host, Action<string, string?, UserEvent> run)
    {
        (this.frame, this.pair, Slider, Hand) = (frame, pair, new StopsHand(pair), new CommitHand(pair, host));
        (Stops, Commit) = (new BeforeAfter(Slider, () => frame.Tokens), new CommitPart(Hand, Slider, () => frame.Tokens, run));
        frame.Seating.InSight = part => part == Parts.Commit && pair.Slider != null;
    }

    public static bool Handles(string row) => StopsHand.Handles(row) || CommitHand.Handles(row);
    public string? Reason(string row, string? argument) => StopsHand.Handles(row) ? Slider.Reason(row, argument) : Hand.Reason(row, argument);
    /// <summary>Runs the row for the solver's press; the answer is why nothing was done, or null. The row that opens the list takes the keyboard into it.</summary>
    public string? Run(string row, string? argument, UserEvent? asked)
    {
        if (StopsHand.Handles(row)) return Slider.Run(row, argument, asked);
        string? why = Hand.Run(row, argument, asked);
        if (why == null && row == CommitHand.ScopeRow) { frame.ShowPart(Parts.Commit); Commit.Take(); }
        return why;
    }

    public void Step(SolveMoment? now)
    {
        Hand.Step(now);
        bool stands = pair.Slider != null; if (stands != slides) { (slides, laid) = (stands, 0); Commit.Seen(); }
        string? at = SliderPlace.Of(Shows); Commit.HasSlider = at != Parts.Stops;
        // The frame lays the part out beside the tab in front where there is room. Only where that did not help it comes to the front.
        if (!stands || at != null) { laid = 0; return; }
        if (++laid > 2 && place.Brings((pair.Now.At.Opening, pair.Word!.Facts.Id), (frame.Room, frame.Jumbling, PartStyles.Now.Name, frame.Size), Shows) is { } part) frame.ShowPart(part);
    }
    private bool Shows(string part) => (part == Parts.Stops ? (Control)Stops : Commit).IsVisibleInTree();
}
