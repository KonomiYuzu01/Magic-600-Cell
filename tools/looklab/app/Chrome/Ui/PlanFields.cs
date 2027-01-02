using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.64, .78): the fields of the solver's own plan, as the orbit's page and the sheet after a finished
// orbit share them. OrbitPlan keeps the texts and the rules; nothing here fills a field by itself.

// What the window gives these fields when the solver asks for it. Each answers what there is now, or why there is nothing.
public interface IPlanPicks
{
    // The macro that is chosen on the shelf.
    (PlanTool? Tool, string? Why) Chosen();
    // The two buffers of the working orbit.
    (PlanBuffers? Pair, string? Why) Pair();
    // The own tools, by their names, without an order of use.
    IReadOnlyList<PlanTool> Own { get; }
    // What a thing names that was dragged here, or null where it is no such thing.
    PlanTool? Tool(string dragged);
    int? Place(string dragged);
    void Say(string why);
}

// A question with its two answers. What leaves all as it is comes first and has the keyboard, and Escape is that one.
internal sealed partial class PlanAsk : VBoxContainer
{
    private readonly string part; private readonly Func<TokenSet> tokens; private object? stands; private Control? before, takes;
    public PlanAsk(string part, string name, Func<TokenSet> tokens) { (this.part, this.tokens, Name, Visible) = (part, tokens, name, false); }

    // yesFirst: a fresh Enter says yes, as on the sheet (ADR-D01.78); elsewhere the keyboard is on what changes nothing.
    public void Show(object? question, string words, string yes, string no, Action<bool> answer, bool yesFirst = false)
    {
        if (Equals(question, stands)) return;
        bool first = stands == null, held = GetViewport()?.GuiGetFocusOwner() is { } owner && IsAncestorOf(owner);
        if (first) before = GetViewport()?.GuiGetFocusOwner();
        stands = question; SessionWidgets.Clear(this); Visible = question != null; takes = null;
        if (question == null)
        {
            Control? to = before; before = null;
            if (held) Callable.From(() => { if (to != null && IsInstanceValid(to) && to.IsVisibleInTree() && to.FocusMode != FocusModeEnum.None) to.GrabFocus(); }).CallDeferred();
            return;
        }
        AddChild(PartDress.Says(part, new(words, Type: TextRole.Body), tokens()));
        var answers = new HFlowContainer(); AddChild(answers);
        var stay = new AnswerButton(Name + "No", no, () => answer(false), () => answer(false)); var go = new AnswerButton(Name + "Yes", yes, () => answer(true), () => answer(false));
        answers.AddChild(stay); answers.AddChild(go); takes = yesFirst ? go : stay;
        Callable.From(() => { if (IsInstanceValid(this) && takes is { } one && IsInstanceValid(one) && one.IsVisibleInTree()) one.GrabFocus(); }).CallDeferred();
    }
}

// One text of the plan: the note of an orbit, or the line for tomorrow. Until the plan is read there is no field to write in, and why stands
// there. Leaving the field saves it; Escape gives up what was typed. What the host did not take stays in the field with the reason.
public sealed partial class PlanTextBox : VBoxContainer
{
    private readonly OrbitPlan plan; private readonly string part, hint; private readonly Func<TokenSet> tokens;
    private readonly PlainField entry; private readonly Label none, under; private PlanText? key; private bool fills;

    public PlanTextBox(OrbitPlan plan, string part, string name, string hint, string tip, Func<TokenSet> tokens)
    {
        (this.plan, this.part, this.hint, this.tokens, Name, SizeFlagsHorizontal) = (plan, part, hint, tokens, name, SizeFlags.ExpandFill);
        entry = new PlainField { Name = name + "Field", PlaceholderText = hint, TooltipText = tip, OwnWords = true, SizeFlagsHorizontal = SizeFlags.ExpandFill, Visible = false }; AddChild(entry);
        none = ChromeWidgets.Text("", "MicroLabel", true); none.Name = name + "None"; AddChild(none);
        under = ChromeWidgets.Text("", "MicroLabel"); (under.Name, under.AutowrapMode, under.Visible) = (name + "Under", TextServer.AutowrapMode.WordSmart, false); AddChild(under);
        entry.TextChanged += words => { if (!fills && key is { } own) plan.Type(own, words); };
        entry.FocusExited += Save;
        entry.GuiInput += e =>
        {
            NameFieldKeys.SubmitLater(entry, e, _ => { Save(); Done(); });
            if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { entry.AcceptEvent(); if (key is { } own) plan.Let(own); Done(); }
        };
    }

    // The solver is done with the entry, by a key: the keyboard goes back to where the part has it.
    public event Action? Left;
    public bool Typing => entry.HasFocus();
    public void Take() { if (key != null && entry.IsVisibleInTree()) { entry.GrabFocus(); entry.Edit(); entry.CaretColumn = entry.Text.Length; } }
    private void Save() { if (key is { } own) plan.Save(own); }
    private void Done() { if (entry.HasFocus()) entry.ReleaseFocus(); Left?.Invoke(); }

    // text: whose text stands here now. A entry that is typed in keeps its own until the solver leaves it.
    public void Show(PlanText? text)
    {
        if (text != key)
        {
            // Another orbit or another solve: what was typed is that text's, goes there, and stays with it where it cannot go.
            PlanText? was = key; key = text;
            if (was != null) plan.Save(was);
        }
        entry.Visible = key != null; none.Visible = key == null; none.Text = hint + ": " + (plan.Note ?? SolveRail.NotRead); none.TooltipText = none.Text;
        if (key is not { } own) { under.Visible = false; return; }
        string words = plan.Words(own);
        if (entry.Text != words) { fills = true; int caret = entry.CaretColumn; entry.Text = words; entry.CaretColumn = Math.Min(caret, words.Length); fills = false; }
        string? why = plan.Why(own), count = plan.Count(own); string said = string.Join(" · ", new[] { count, why }.Where(one => one != null));
        under.Visible = said.Length > 0; if (under.Text != said) under.Text = said;
        if (PartStyles.Stands) under.AddThemeColorOverride("font_color", PartDress.Ink(part, why != null ? PartCell.Warning : PartCell.Dim));
    }
}

// The plan of one orbit: its note, its tool, its buffers, whether it is put aside, and the switch of the sheet, where that is off.
public sealed partial class PlanFields : VBoxContainer
{
    public static readonly IReadOnlyList<string> Keys = Array.AsReadOnly(new[] { "F2", "T", "B", "A" });
    private readonly OrbitPlan plan; private readonly IPlanPicks picks; private readonly string part; private readonly Func<TokenSet> tokens;
    private readonly PlanTextBox note; private readonly Button tool, toolOff, sideA, sideB, pairOff, aside, told; private readonly Label toolSays; private readonly OwnedChoice own;
    private readonly HFlowContainer toolRow, pairRow, lastRow; private IReadOnlyList<PlanTool> listed = [];
    public int? Orbit { get; private set; }

    public PlanFields(OrbitPlan plan, IPlanPicks picks, string part, string name, Func<TokenSet> tokens)
    {
        (this.plan, this.picks, this.part, this.tokens, Name, SizeFlagsHorizontal) = (plan, picks, part, tokens, name, SizeFlags.ExpandFill);
        AddChild(note = new PlanTextBox(plan, part, name + "Note", "Note", "Your own words for this orbit (F2). Enter keeps them, Escape gives up what you typed", tokens)); note.Left += () => Left?.Invoke();
        HFlowContainer Row(string of) { var row = new HFlowContainer { Name = name + of }; row.AddChild(ChromeWidgets.Text(of, "MicroLabel")); AddChild(row); return row; }
        toolRow = Row("Tool"); toolSays = ChromeWidgets.Text("", "ReadoutLabel"); toolSays.Name = name + "ToolSays"; toolRow.AddChild(toolSays);
        tool = Made(toolRow, name + "ToolTake", "Take the chosen macro", "The macro that is chosen on the shelf becomes this orbit's tool (T). Or drag one here", TakeTool);
        toolRow.AddChild(own = new OwnedChoice(name + "ToolOwn", "Own tools, by name")); own.ItemSelected += at => { int which = (int)at - 1; own.Select(0); if (which >= 0 && which < listed.Count && Orbit is { } orbit) plan.Set(PlanEdit.Tool(orbit, listed[which])); };
        toolOff = Made(toolRow, name + "ToolOff", "\u00d7", "This orbit has no tool in your plan", () => { if (Orbit is { } orbit) plan.Set(PlanEdit.Tool(orbit, null)); });
        pairRow = Row("Buffers");
        sideA = Made(pairRow, name + "SideA", "", "Buffer A in your plan. Drag a piece here", () => Empty(true)); sideB = Made(pairRow, name + "SideB", "", "Buffer B in your plan. Drag a piece here", () => Empty(false));
        Made(pairRow, name + "PairTake", "Take the present pair", "The two buffers that you work with now become this orbit's (B)", TakePair);
        pairOff = Made(pairRow, name + "PairOff", "\u00d7", "This orbit has no buffers in your plan", () => { if (Orbit is { } orbit) plan.Set(PlanEdit.Buffers(orbit, null)); });
        lastRow = new HFlowContainer { Name = name + "Last" }; AddChild(lastRow);
        aside = Made(lastRow, name + "Aside", "Put aside", "An orbit that is put aside is not the next one of your order (A)", TurnAside, true);
        told = Made(lastRow, name + "Told", "Show the sheet after a finished orbit", "You turned the sheet off. This turns it on again", () => plan.Set(PlanEdit.Told(true)));
        Drop(toolRow, text => picks.Tool(text) is { } one && Orbit is { } orbit ? () => plan.Set(PlanEdit.Tool(orbit, one)) : null);
        foreach (Control child in toolRow.GetChildren().OfType<Control>()) Drop(child, text => picks.Tool(text) is { } one && Orbit is { } orbit ? () => plan.Set(PlanEdit.Tool(orbit, one)) : null);
        Drop(sideA, text => picks.Place(text) is { } place ? () => Side(true, place) : null); Drop(sideB, text => picks.Place(text) is { } place ? () => Side(false, place) : null);
    }

    public event Action? Left;
    public bool Typing => note.Typing;

    private static Button Made(Container row, string name, string words, string tip, Action press, bool toggle = false)
    {
        var button = new OwnedButton(name, words, tip, toggle); button.Pressed += press; row.AddChild(button); return button;
    }

    // A thing that is dragged over a field and may go in. It goes in only where the solver lets it go.
    private static void Drop(Control on, Func<string, Action?> of) => on.SetDragForwarding(new Callable(),
        Callable.From<Vector2, Variant, bool>((_, data) => data.VariantType == Variant.Type.String && of(data.AsString()) != null), Callable.From<Vector2, Variant>((_, data) => of(data.AsString())?.Invoke()));

    private PlanTile? Tile => Orbit is { } orbit ? plan.Tile(orbit) : null;

    public void TakeTool()
    {
        if (Orbit is not { } orbit) return;
        if (picks.Chosen() is var (chosen, why) && chosen != null) plan.Set(PlanEdit.Tool(orbit, chosen)); else picks.Say(why ?? SolveRail.NotKnown);
    }
    public void TakePair()
    {
        if (Orbit is not { } orbit) return;
        if (picks.Pair() is var (pair, why) && pair != null) plan.Set(PlanEdit.Buffers(orbit, pair)); else picks.Say(why ?? SolveRail.NotKnown);
    }
    public void TurnAside() { if (Orbit is { } orbit && Tile is { } tile) plan.Set(PlanEdit.Aside(orbit, !tile.Aside)); Refresh(); }

    // One side alone may be open. The two are never the same place.
    private void Side(bool a, int? place)
    {
        if (Orbit is not { } orbit || Tile is not { } tile) return;
        PlanBuffers had = tile.Buffers ?? new(null, null), now = a ? had with { A = place } : had with { B = place };
        if (now.A != null && now.A == now.B) { picks.Say("one place cannot be both buffers"); return; }
        plan.Set(PlanEdit.Buffers(orbit, now.A == null && now.B == null ? null : now));
    }
    private void Empty(bool a) { if (Tile?.Buffers is { } had && (a ? had.A : had.B) != null) Side(a, null); }

    public void Key(string key)
    {
        switch (key) { case "F2": note.Take(); break; case "T": TakeTool(); break; case "B": TakePair(); break; case "A": TurnAside(); break; }
    }

    public void Show(int? orbit) { Orbit = orbit; Refresh(); }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        note.Show(Orbit is { } orbit ? plan.Text(orbit) : null);
        PlanTile? tile = Tile; bool can = tile != null; toolRow.Visible = pairRow.Visible = lastRow.Visible = can;
        if (tile == null) return;
        var (name, said, gone) = tile.Tool is { } of ? PlanWords.Of(of) : ("none", null, false);
        toolSays.Text = said == null ? name : $"{name} · {said}";
        if (PartStyles.Stands) toolSays.AddThemeColorOverride("font_color", PartDress.Ink(part, gone ? PartCell.Warning : tile.Tool == null ? PartCell.Dim : PartCell.Plain));
        toolOff.Visible = tile.Tool != null; pairOff.Visible = tile.Buffers != null;
        sideA.Text = "A: " + (tile.Buffers?.A is { } a ? PlaceNames.Place(a) : PlanWords.OneMissing); sideB.Text = "B: " + (tile.Buffers?.B is { } b ? PlaceNames.Place(b) : PlanWords.OneMissing);
        aside.SetPressedNoSignal(tile.Aside); told.Visible = plan.Told == false;
        IReadOnlyList<PlanTool> now = picks.Own;
        if (own.ItemCount == 0 || !now.SequenceEqual(listed)) { listed = now; own.Clear(); own.AddItem("Own tools"); foreach (PlanTool one in now) own.AddItem(one.Name); own.Select(0); }
        own.Visible = listed.Count > 0;
    }
}
