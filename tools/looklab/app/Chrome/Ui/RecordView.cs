using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 gap package 11w: the record of the open solve as the pane and the window show it (RecordModel has the rules). An orbit's
// number stands where it was finished, those of one step between two dots; what is not finished is not drawn. A press on one
// chooses its step for the words and the file, and a second press the whole solve again.
public sealed partial class RecordView : ScrollContainer
{
    private const int Tiles = 3, Lines = 4;
    private readonly RecordModel model; private readonly ChromeFrame frame; private readonly Func<string, SolveMacro?> macro;
    private readonly Label head, counts, ends, title, why; private readonly HFlowContainer macros = new(), orbits = new(), loose = new();
    private readonly TextEdit field = new() { Name = "RecordWords", WrapMode = TextEdit.LineWrappingMode.Boundary }; private readonly Button save, file, words, there; private readonly Button? window;
    // What the numbers and the tiles were made for.
    private (SolveRecord? Record, TokenSet? Tokens) made;
    private (SolveRecord? Record, TokenSet? Tokens, RecordPlace[]? Places) madeLoose;

    // open: opens the window; null in the window itself.
    public RecordView(RecordModel model, ChromeFrame frame, Func<string, SolveMacro?> macro, Action export, Action? open, Action<long> go)
    {
        (this.model, this.frame, this.macro, Name, HorizontalScrollMode) = (model, frame, macro, "RecordView", ScrollMode.Disabled);
        var column = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; AddChild(column);
        Label line(string look) { Label made = ChromeWidgets.Text("", look, true); column.AddChild(made); return made; }
        // It wraps and is not clipped: a label that does both has a height of one pixel (U-8).
        head = ChromeWidgets.Text("", "AccentLabel"); (head.AutowrapMode, head.MouseFilter) = (TextServer.AutowrapMode.WordSmart, MouseFilterEnum.Pass); column.AddChild(head);
        there = ChromeWidgets.Tool("Go here", "Goes to the step that finished it. Asks first"); there.Name = "RecordGoHere"; there.SizeFlagsHorizontal = SizeFlags.ShrinkBegin; there.Pressed += () => { if (model.Shown?.FinishedOn is { } on) go(on.Entry); }; column.AddChild(there);
        counts = ChromeWidgets.Text("", "MicroLabel"); (counts.AutowrapMode, counts.MouseFilter) = (TextServer.AutowrapMode.WordSmart, MouseFilterEnum.Pass); column.AddChild(counts); column.AddChild(macros); ends = line("MicroLabel"); column.AddChild(orbits); title = line("MicroLabel"); column.AddChild(field); why = line("MicroLabel");
        var row = new HFlowContainer(); column.AddChild(row); column.AddChild(loose);
        Button press(string text, string tip, Action pressed, bool toggle = false) { Button made = ChromeWidgets.Tool(text, tip, toggle); made.Pressed += pressed; row.AddChild(made); return made; }
        save = ChromeWidgets.Tool("Save", "Save these words with the record"); save.Pressed += model.Save; row.AddChild(save);
        file = press("Save as file", "Save this record as a file", export); words = press("With my words", "Put your words into this file too", () => model.WithWords = words!.ButtonPressed, true);
        if (open != null) window = press("Open beside the puzzle", "Open this record in a window beside the puzzle", open);
        field.TextChanged += () => model.Type(field.Text); field.FocusExited += model.Save; TreeExiting += model.Save;
        var later = this.WhenSeen(Refresh); model.Changed += later.Told; frame.OnLook(later.Told); Refresh();
    }

    public void WaitingFor(string? act)
    {
        if (model.Head != RecordText.Reading) return;
        string words = act ?? RecordText.Reading;
        if (head.Text != words) head.Text = head.TooltipText = words;
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this) || IsQueuedForDeletion()) return;
        SolveRecord? r = model.Shown; TokenSet t = frame.Tokens; TimeZoneInfo zone = TimeZoneInfo.Local;
        if (made != (r, t)) { made = (r, t); Make(r, t, zone); }
        there.Visible = model.Now && r is { Whole: false, FinishedOn: not null }; head.Text = head.TooltipText = model.Head; counts.Text = r == null ? "" : RecordText.Counts(r); ends.Text = r == null ? "" : RecordText.Ends(r);
        foreach (Button one in orbits.GetChildren().OfType<Button>()) one.SetPressedNoSignal(one.HasMeta("entry") && model.Place == new RecordPlace(r!.Solve, one.GetMeta("entry").AsInt64()));
        RecordPlace[] places = model.Loose as RecordPlace[] ?? model.Loose.ToArray();
        if (madeLoose.Record != r || madeLoose.Tokens != t || madeLoose.Places == null || !madeLoose.Places.SequenceEqual(places)) { madeLoose = (r, t, places); MakeLoose(r, places, zone); }
        foreach (Button other in loose.GetChildren().OfType<Button>()) other.SetPressedNoSignal(other.HasMeta("solve") && model.Place == new RecordPlace(other.GetMeta("solve").AsInt64(), other.HasMeta("entry") ? other.GetMeta("entry").AsInt64() : null));
        title.Text = title.TooltipText = r == null ? "" : RecordText.Title(r, model.Place, zone); field.Visible = save.Visible = model.Writes; if (field.Text != model.Text) field.Text = model.Text;
        why.Text = why.TooltipText = model.Why ?? ""; why.Visible = model.Why != null; file.Visible = words.Visible = model.Files; words.SetPressedNoSignal(model.WithWords); if (window != null) window.Visible = model.Now && r!.Whole;
    }

    private void Choose(RecordPlace place) => model.Choose(place == model.Place ? new(place.Solve, null) : place);

    private void MakeLoose(SolveRecord? r, RecordPlace[] places, TimeZoneInfo zone)
    {
        foreach (Node old in loose.GetChildren()) { loose.RemoveChild(old); old.QueueFree(); }
        if (r == null) return;
        foreach (RecordPlace place in places)
        {
            Button other = ChromeWidgets.Tool("Other words", RecordText.Title(r, place, zone), true, ControlSlots.SmallKey);
            other.SetMeta("solve", place.Solve);
            if (place.Entry is { } entry) other.SetMeta("entry", entry);
            other.Pressed += () => Choose(place);
            loose.AddChild(other);
        }
    }

    private void Make(SolveRecord? r, TokenSet t, TimeZoneInfo zone)
    {
        field.CustomMinimumSize = new Vector2(1, Lines * t.Px("row.height")); why.AddThemeColorOverride("font_color", t.C("severity.warning"));
        foreach (Node old in macros.GetChildren().Concat(orbits.GetChildren())) { old.GetParent().RemoveChild(old); old.QueueFree(); }
        if (r == null) return;
        if (RecordText.Macros(r) is { Length: > 0 } none) macros.AddChild(ChromeWidgets.Text(none, "MicroLabel"));
        // A macro that the library does not show, or not yet, has its name instead of a tile that may not be its own.
        foreach ((string name, long times) in (r.Macros ?? []).Take(Tiles))
        {
            SolveMacro? known = macro("macro/" + name); if (known != null) macros.AddChild(new MacroTile(known.Tile, t, RecordText.Used(name, times)));
            Label used = ChromeWidgets.Text((known == null ? name + " " : "") + "\u00d7" + times, "MicroLabel"); (used.TooltipText, used.MouseFilter) = (RecordText.Used(name, times), MouseFilterEnum.Pass); macros.AddChild(used);
        }
        foreach (RecordStep step in r.Finished ?? [])
        {
            if (orbits.GetChildCount() > 0) orbits.AddChild(ChromeWidgets.Text("\u00b7", "MicroLabel"));
            foreach ((int orbit, _) in step.Orbits) { Button one = ChromeWidgets.Tool(OrbitAtlas.Name(orbit), RecordText.Tip(r, step, orbit, zone), true, ControlSlots.SmallKey); one.SetMeta("entry", step.Entry); one.Pressed += () => Choose(new(r.Solve, step.Entry)); orbits.AddChild(one); }
        }
    }
}

// The window: a plain panel over the frame's edge beside the puzzle, and no overlay of the frame, which would get every key first.
// It takes no focus when it opens.
public sealed partial class RecordPanel : PanelContainer
{
    private readonly Label sentence = ChromeWidgets.Text(RecordText.Sentence, "TitleLabel");
    // A key or a press anywhere in the window of the program, before it goes to where it is meant.
    public event Action? Heard;

    public RecordPanel(Control view, Action close)
    {
        (Name, Visible, MouseFilter, ThemeTypeVariation) = ("RecordWindow", false, MouseFilterEnum.Stop, "OverlayBox");
        var column = new VBoxContainer(); AddChild(column); var top = new HBoxContainer(); column.AddChild(top); top.AddChild(ChromeWidgets.Text("Record", "MicroLabel", true));
        Button shut = ChromeWidgets.Tool("\u00d7", "Close", false, ControlSlots.SmallKey); shut.Pressed += close; top.AddChild(shut);
        sentence.AutowrapMode = TextServer.AutowrapMode.WordSmart; column.AddChild(sentence); view.SizeFlagsVertical = SizeFlags.ExpandFill; column.AddChild(view);
        // The place of the pictures and the replay (28d, 28e): empty, and without room until something stands in it.
        column.AddChild(new VBoxContainer { Name = "RecordPictures", Visible = false });
    }

    public void Stand(bool on, bool said, Rect2 at)
    {
        sentence.Visible = said; Visible = on;
        if (on && (GlobalPosition, Size) != (at.Position, at.Size)) (GlobalPosition, Size) = (at.Position, at.Size);
    }

    public override void _Input(InputEvent input)
    {
        if (input is InputEventKey { Pressed: true, Echo: false } or InputEventMouseButton { Pressed: true }) Safe.Raise(Heard);
    }
}
