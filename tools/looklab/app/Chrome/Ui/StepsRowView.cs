using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P1 (ADR-D01.66): the part `steps`. StepsModel has the row and every act on it, StepLines its words, and
// PartLines draws them. What was refused stands below the rows, so no row moves for it.
public sealed partial class StepsRowView : VBoxContainer, IPartControl
{
    // So many pixels of rows are in sight at most before they scroll: the column of today scrolls as a whole, and gives the rows no height.
    private const int Tallest = 260;
    private readonly StepsModel model; private readonly Func<TokenSet> tokens; private readonly Func<(bool Can, string? Change)> back;
    private readonly PartLines list; private readonly VBoxContainer says = new() { Name = "StepsSays" };
    private readonly HFlowContainer head = new() { Name = "StepsHead" };
    private readonly Button last = Tool("StepsLast", "Last row", "The row that was made last, once more"), empty = Tool("StepsEmpty", "Empty", "Take every step out");
    private readonly DeskBack undo = new();
    private IReadOnlyList<PartLine> rows = []; private string? menu, dragged, told; private Vector2 from; private bool on, due = true;

    // above and below: what stands in the part's column until its own part is there. back: whether there is a change to take back, and its name.
    public StepsRowView(StepsModel model, Func<TokenSet> tokens, Func<(bool, string?)> back, Control? above = null, Control? below = null)
    {
        (this.model, this.tokens, this.back) = (model, tokens, back); Name = "StepsPart"; SizeFlagsVertical = SizeFlags.ExpandFill; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        list = new PartLines(Parts.Steps, "Steps", tokens, key => StepLines.Act(key) != null) { Drags = row => row.Of is StepOf { Loose: false } && !row.Key.Contains('/') };
        if (above != null) AddChild(above);
        AddChild(head); head.AddChild(last); head.AddChild(undo); head.AddChild(empty);
        AddChild(list.Scroll); AddChild(says);
        if (below != null) AddChild(below);
        list.Pressed += (row, act) => Do(row, act, UserEvent.Click("steps"));
        list.Key += key => { if (list.Row is { } row && StepLines.Act(key) is { } act) Do(row, act, UserEvent.Key(key)); };
        list.MinimumSizeChanged += Fit;
        // The list says only of a row that it was let go outside. Inside, a step goes to the row that it was let go on.
        list.GuiInput += Drag;
        last.Pressed += () => Said(model.Last(UserEvent.Click("steps")));
        undo.Pressed += () => Said(model.Back(UserEvent.Click("steps")));
        empty.Pressed += () => Said(model.Empty(UserEvent.Click("steps")));
        model.Changed += Tell; PartStyles.Changed += Dress;
        // A tile of the shelf that is let go over the rows is added at their end, as Enter on it adds it.
        foreach (Control under in new Control[] { list, list.Scroll }) under.SetDragForwarding(new Callable(), Callable.From((Vector2 _, Variant data) => Takes(data)), Callable.From((Vector2 _, Variant data) => Let(data)));
    }

    // What a dragged macro comes to: null, or why it was not added. Null where the window has no shelf.
    public Func<string, UserEvent, string?>? Drops { get; set; }
    private bool Takes(Variant data) => Drops != null && data.VariantType == Variant.Type.String && data.AsString().StartsWith(LibraryModel.PreviewArgument, StringComparison.Ordinal);
    private void Let(Variant data) { if (Takes(data)) Said(Drops!(data.AsString(), UserEvent.Click("steps"))); }
    public override bool _CanDropData(Vector2 at, Variant data) => Takes(data);
    public override void _DropData(Vector2 at, Variant data) => Let(data);

    // The tab of the centre that the layouts open for the steps (SolvingSteps). It is made before the part is put, which takes its place; without
    // it the part would stand in the drawer of its seat, and the tab would say that the steps are not open.
    public static void Place(ChromeFrame frame) => frame.AddPane(Parts.Steps, "Steps", new Control { Name = "StepsPlace" });

    private static Button Tool(string name, string text, string tip) => new() { Name = name, Text = text, TooltipText = tip, ThemeTypeVariation = ControlSlots.SmallKey };
    public override void _Notification(int what) { if (what == NotificationPredelete) { model.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Steps;
    public string Title => "Steps";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }

    public PartLines List => list;
    public IReadOnlyList<PartLine> Rows => rows;

    // The keys go to the rows, at the loose step where there is one.
    public void Take()
    {
        Fill(); list.GrabFocus();
        if (model.Row.Loose != null) list.Choose(StepLines.Loose);
    }

    // A press, a key or a drag on a row.
    private void Do(PartLine row, string act, UserEvent asked)
    {
        if (act == StepLines.Menu) { menu = menu == row.Key ? null : row.Key; told = null; Fill(); return; }
        // The menu stays open where a step is moved on and on; any other act is its last.
        if (act is not (StepLines.Up or StepLines.Down)) menu = null;
        Said(StepLines.Do(model, row, act, asked));
    }

    private void Said(string? why) { told = why; Fill(); }

    private void Drag(InputEvent input)
    {
        if (input is not InputEventMouseButton { ButtonIndex: MouseButton.Left } button) return;
        if (button.Pressed) { (dragged, from) = (RowAt(button.Position), button.Position); return; }
        string? what = dragged; dragged = null;
        if (what == null || button.Position.DistanceTo(from) <= 6 || StepLines.Dragged(rows, what, RowAt(button.Position)) is not { } by) return;
        menu = null; Said(model.Move(what, by, UserEvent.Click("steps")));
    }

    private string? RowAt(Vector2 at) => rows.FirstOrDefault(row => list.Of(row.Key) is { } box && at.Y >= box.Position.Y && at.Y < box.End.Y && at.X >= 0 && at.X < box.End.X)?.Key;

    private void Tell() { told = null; if (on) Fill(); else due = true; }

    // Another name of the change that Back takes back, or of a step: nothing of the row is another one.
    public void Again() { if (on) Fill(); else due = true; }

    private void Fill()
    {
        if (!IsInstanceValid(this)) return;
        due = false;
        if (menu != null && !model.Row.Steps.SelectMany(step => step.There.Concat(step.Act).Append(step)).Any(step => step.Id == menu)) menu = null;
        list.Show(rows = StepLines.Of(model.Row, model.State, menu));
        last.Disabled = !model.CanLast; empty.Disabled = model.Row.Steps.Count == 0;
        var (can, change) = back(); undo.Show(can, change);
        Dress();
    }

    private void Dress()
    {
        if (!IsInstanceValid(this)) return;
        foreach (Node old in says.GetChildren()) { says.RemoveChild(old); old.QueueFree(); }
        if ((model.Refusal ?? told) is { Length: > 0 } why) says.AddChild(PartDress.Says(Parts.Steps, new PartCell(why, PartCell.Warning, TextRole.Hint), tokens()));
    }

    private void Fit() { float high = Math.Min(Tallest, list.CustomMinimumSize.Y); if (!Mathf.IsEqualApprox(list.Scroll.CustomMinimumSize.Y, high)) list.Scroll.CustomMinimumSize = new Vector2(0, high); }
}
