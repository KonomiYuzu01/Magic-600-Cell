using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The Library dock of the open solve (ADR-D01.69; K2 wiring package P4). SolveMacros has the rules and the words; this panel
// draws the rows in view and raises the rows of the command table. The list is the host's, in its order. Below it stand the
// chosen macro and the three phases of the draft; a refusal and the name for a save stand above it, where no scrolling hides
// them. The two text fields are made once: what the solver types stays while the rows are drawn anew.
public sealed partial class SolveMacrosPanel : VBoxContainer
{
    private readonly SolveMacros macros;
    private readonly Func<TokenSet> tokens;
    private readonly Label count = ChromeWidgets.Text("", "MicroLabel");
    private readonly VBoxContainer said = new() { Name = "MacrosSaid" }, naming = new() { Name = "MacroNaming", Visible = false }, below = new() { Name = "MacrosDraft" };
    private readonly Label question = Line("", "AccentLabel");
    private readonly HFlowContainer answers = new();
    private Button? yes;
    private readonly ScrollContainer scroll;
    // The height that every row has: the taller of a plain and a chosen one under these tokens.
    private float tall;
    private TokenSet? measured;
    private (int First, int Count) built;
    private bool stale = true;

    public LineEdit Filter { get; } = new() { Name = "MacrosFilter", PlaceholderText = "Search by name", ClearButtonEnabled = true, SizeFlagsHorizontal = SizeFlags.ExpandFill,
        TooltipText = "Search the library by name. Up and Down choose; Enter adds the chosen macro to the active phase; Shift+Enter previews the draft." };
    public LineEdit NameField { get; } = new() { Name = "MacroName", PlaceholderText = "Macro name", MaxLength = LibraryModel.NameLength, SizeFlagsHorizontal = SizeFlags.ExpandFill,
        TooltipText = "The name in the library: Enter saves, Escape lets go" };
    public VBoxContainer List { get; } = new() { Name = "MacroRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    // Why a row cannot run now, or null (RowGate). The press is the shell's to carry out.
    public Func<string, string?, string?>? Unavailable { get; set; }
    public event Action<string, string?>? Command;
    // The right button on a row: its argument, and where.
    public event Action<string, Vector2>? Menu;

    public SolveMacrosPanel(SolveMacros macros, Func<TokenSet> tokens)
    {
        (this.macros, this.tokens, Name) = (macros, tokens, "SolveMacrosPanel");
        AddChild(Filter); AddChild(count); AddChild(said);
        naming.AddChild(question); naming.AddChild(NameField); naming.AddChild(answers); AddChild(naming);
        scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        List.AddThemeConstantOverride("separation", 0); scroll.AddChild(List); AddChild(scroll);
        AddChild(new HSeparator()); AddChild(below);
        Filter.TextChanged += text => { scroll.ScrollVertical = 0; macros.SetFilter(text); };
        Filter.GuiInput += Key;
        Filter.FocusEntered += () => Callable.From(() => { if (Filter.HasFocus()) Filter.Edit(); }).CallDeferred();
        NameField.TextChanged += _ => Ask();
        NameField.GuiInput += e =>
        {
            if (e is InputEventKey { Pressed: true, Keycode: Godot.Key.Escape }) { NameField.AcceptEvent(); Callable.From(macros.Stay).CallDeferred(); }
            NameFieldKeys.SubmitLater(NameField, e, _ => Save());
        };
        scroll.GetVScrollBar().ValueChanged += _ => Follow();
        scroll.Resized += Follow;
        macros.Changed += Refresh;
        // Deferred: a panel that is just entering the tree has no theme yet to be measured with.
        VisibilityChanged += () => { if (stale) Callable.From(() => { if (stale) Refresh(); }).CallDeferred(); };
    }

    // The rows in view, with some to spare on both sides (VirtualRows).
    private (int First, int Count) InView(int spare) =>
        VirtualRows.Range(macros.Rows.Count, Math.Max(1, tall), scroll.ScrollVertical, scroll.Size.Y > 0 ? scroll.Size.Y : tall * LongLists.Unlaid, spare);

    private void Follow()
    {
        if (!IsInstanceValid(this) || !IsVisibleInTree()) return;
        (int first, int seen) = InView(0);
        macros.Seen(first + seen - 1);
        if (first < built.First || first + seen > built.First + built.Count) Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        stale = !IsVisibleInTree();
        if (stale) return;
        TokenSet t = tokens();
        SessionWidgets.Clear(said); SessionWidgets.Clear(List); SessionWidgets.Clear(below);
        if (!ReferenceEquals(t, measured)) Measure(t);
        if (macros.Refused is { } refused) said.AddChild(Line(refused, "AccentLabel"));
        Naming();
        Rows(t);
        Choice(t);
        Draft(t);
    }

    private void Measure(TokenSet t)
    {
        (measured, tall) = (t, 0);
        float most = 0;
        foreach (bool chosen in new[] { false, true })
        {
            Control row = Row(t, chosen, "0", "0", null); List.AddChild(row);
            most = Math.Max(most, row.GetCombinedMinimumSize().Y);
        }
        SessionWidgets.Clear(List);
        tall = Math.Max(most, t.Px("row.height"));
        // A low dock scrolls as a whole, and one row of the list stays.
        scroll.CustomMinimumSize = new Vector2(0, tall);
    }

    private void Rows(TokenSet t)
    {
        IReadOnlyList<SolveMacro> rows = macros.Rows; SolveLibraryPage? page = macros.List.Shown;
        count.Text = page == null ? "" : (macros.Filter.Length > 0 ? $"{SolveMacroWords.Number(rows.Count)} of " : "") + SolveHistory.Counted(page.Macros.Count, "macro") + (page.Next != null ? " read so far" : "");
        count.Visible = count.Text.Length > 0 && rows.Count > 0;
        if (SolveMacroWords.Nothing(macros) is { } nothing) List.AddChild(Line(nothing, "DimLabel"));
        built = InView(2);
        if (built.First > 0) List.AddChild(Room("RowsAbove", built.First * tall));
        for (int i = built.First; i < built.First + built.Count; i++) List.AddChild(MacroRow(t, rows[i]));
        if (rows.Count - built.First - built.Count is > 0 and var left) List.AddChild(Room("RowsBelow", left * tall));
        if (macros.List.Untold is { } why)
        {
            if (page != null) List.AddChild(Line(SolveMacroWords.RestFailed(why), "DimLabel"));
            List.AddChild(ReadAgain());
        }
        (int first, int seen) = InView(0);
        macros.Seen(first + seen - 1);
    }

    private static Control Room(string name, double height) => new() { Name = name, CustomMinimumSize = new Vector2(0, (float)height) };

    private void Send(string row, string? argument)
    {
        if (RowGate.Why(Unavailable, row, argument) is { } why) { macros.Refuse(why); return; }
        Safe.Raise(Command, row, argument);
    }

    // A control for a row: off, with the reason, while the row cannot run.
    private Button Press(TokenSet t, string icon, string tip, string row, string? argument, string? text = null) =>
        SessionWidgets.Gate(SessionWidgets.Tool(icon, tip, t, () => Send(row, argument), text), Unavailable, row, argument);

    // The keys of the search field. A key that acts reads the text as it is typed; a held key adds nothing more.
    private void Key(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key || key.CtrlPressed || key.AltPressed || key.MetaPressed) return;
        if (key.Keycode is not (Godot.Key.Up or Godot.Key.Down or Godot.Key.Enter or Godot.Key.KpEnter)) return;
        Filter.AcceptEvent();
        macros.SetFilter(Filter.Text);
        if (key.Keycode is Godot.Key.Up or Godot.Key.Down) { if (macros.Beside(key.Keycode == Godot.Key.Up ? -1 : 1) is { } next) { Send(SolveMacros.SelectRow, next); Show(next); } }
        else if (key.Echo) return;
        else if (key.ShiftPressed) Send(PreviewWords.BuildRow, null);
        else if (macros.ChosenRow is { } chosen) Send(SolveMacros.AddRow, chosen);
        else macros.Refuse(macros.ChosenWhy ?? SolveMacros.NeedsMacro);
    }

    // Brings a row into view.
    private void Show(string argument)
    {
        int at = 0;
        while (at < macros.Rows.Count && SolveMacros.Of(macros.Rows[at]) != argument) at++;
        if (at < macros.Rows.Count) scroll.ScrollVertical = (int)VirtualRows.Into(scroll.ScrollVertical, at, tall, scroll.Size.Y);
    }

    // The question for a name. The field keeps what is typed; a new question begins with an empty one.
    private void Naming()
    {
        bool stood = naming.Visible; MacroNaming? asked = macros.Asked;
        naming.Visible = asked != null;
        SessionWidgets.Clear(answers);
        if (asked == null) { NameField.Text = ""; return; }
        if (!stood) { NameField.Text = asked.Name; NameField.CallDeferred(Control.MethodName.GrabFocus); }
        yes = ChromeWidgets.Tool("", ""); yes.Name = "MacroSave"; yes.Pressed += Save; answers.AddChild(yes); Ask();
        Button no = ChromeWidgets.Tool(SolveMacroWords.Stay, "Save nothing"); no.Name = "MacroStay"; no.Pressed += macros.Stay; answers.AddChild(no);
    }

    // The question and its button are for the name that stands in the field.
    private void Ask()
    {
        if (yes == null || macros.Asked?.For(NameField.Text) is not { } asked) return;
        (question.Text, yes.Text, yes.TooltipText) = (asked.Text, asked.Yes, asked.Text);
    }

    private void Save() { if (macros.Asked is { } asked) Send(LibraryModel.SaveRow, asked.Argument(NameField.Text)); }

    private static Label Line(string text, string style)
    {
        Label line = ChromeWidgets.Text(text, style); line.AutowrapMode = TextServer.AutowrapMode.WordSmart; line.CustomMinimumSize = new Vector2(1, 0);
        return line;
    }

    private Button ReadAgain()
    {
        Button again = ChromeWidgets.Tool(SolveMacroWords.ReadAgain, SolveMacroWords.ReadAgain); again.Name = "MacrosReadAgain";
        again.Pressed += macros.ReadAgain;
        return again;
    }

    private Control MacroRow(TokenSet t, SolveMacro macro)
    {
        string argument = SolveMacros.Of(macro);
        Control row = Row(t, macros.IsChosen(macro), macro.Name, SolveMacroWords.Detail(macro, macros.Draft.Shown), Press(t, "step.forward", $"Add to {macros.Active}", SolveMacros.AddRow, argument));
        row.SetMeta("macro", argument);
        row.GuiInput += e =>
        {
            if (e is not InputEventMouseButton { Pressed: true } press || press.ButtonIndex is not (MouseButton.Left or MouseButton.Right)) return;
            row.AcceptEvent();
            if (press.ButtonIndex == MouseButton.Left) Send(SolveMacros.SelectRow, argument); else Safe.Raise(Menu, argument, row.GetGlobalTransform() * press.Position);
        };
        return row;
    }

    // Every row has the same plain tile, a name and a line below it, so that all have one height: a macro's record has no place
    // for a tile of its own.
    private Control Row(TokenSet t, bool chosen, string name, string detail, Button? add)
    {
        var holder = new PanelContainer { ThemeTypeVariation = chosen ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, tall), MouseFilter = MouseFilterEnum.Stop, TooltipText = name + "\n" + detail };
        var line = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; holder.AddChild(line);
        Button tile = SessionWidgets.Tool("glyph.macro", "", t, () => { }); tile.MouseFilter = MouseFilterEnum.Ignore; line.AddChild(tile);
        var words = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore }; words.AddThemeConstantOverride("separation", 0);
        foreach ((string text, string style) in new[] { (name, ""), (detail, "MicroLabel") })
        {
            Label label = ChromeWidgets.Text(text, style, true); label.MouseFilter = MouseFilterEnum.Ignore; words.AddChild(label);
        }
        line.AddChild(words);
        if (add != null) line.AddChild(add);
        return holder;
    }

    // The chosen macro, and what the host does not say of it.
    private void Choice(TokenSet t)
    {
        SolveChoice? chosen = macros.Chosen.Shown;
        if (macros.Chosen.Untold is { } why && macros.List.Shown != null) { below.AddChild(Line(SolveMacroWords.ChosenFailed(why), "DimLabel")); below.AddChild(ReadAgain()); }
        if (chosen == null) return;
        if (chosen.Macro is not { } macro) { below.AddChild(Line(chosen.Gone?.Why ?? SolveMacroWords.NoneChosen, "DimLabel")); return; }
        var line = new HBoxContainer { Name = "MacroChosen" }; below.AddChild(line);
        Label name = ChromeWidgets.Text(macro.Name, "", true); name.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.AddChild(name);
        line.AddChild(Press(t, "step.forward", $"Add the chosen macro to {macros.Active}", SolveMacros.AddRow, null, "Add to " + macros.Active));
        below.AddChild(Line(SolveMacroWords.Detail(macro, macros.Draft.Shown), "MicroLabel")); below.AddChild(Line(SolveMacroWords.Unknown, "MicroLabel"));
    }

    // The draft: its three phases, each with what can be done with it, and the preview of the whole.
    private void Draft(TokenSet t)
    {
        if (macros.Present == null) return;
        below.AddChild(ChromeWidgets.Text("Draft", "MicroLabel"));
        if (macros.Draft.Shown is not { } draft)
        {
            below.AddChild(Line(macros.Draft.Untold is { } why ? SolveMacroWords.DraftFailed(why) : SolveMacroWords.ReadingDraft, "DimLabel"));
            if (macros.Draft.Untold != null) below.AddChild(ReadAgain());
            return;
        }
        foreach (SolvePhase phase in new[] { draft.Prepare, draft.Core, draft.Cleanup })
        {
            string name = phase.Phase; var line = new HBoxContainer { Name = "Phase" + name }; below.AddChild(line);
            Button active = ChromeWidgets.Tool(name, "Add macros to " + name, true, "TabButton"); active.SetPressedNoSignal(macros.Active == name);
            active.Pressed += () => Send(SolveMacros.PhaseRow, name); line.AddChild(active);
            Label holds = ChromeWidgets.Text(SolveMacroWords.Holds(phase), "MicroLabel", true); holds.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.AddChild(holds);
            line.AddChild(Press(t, "preview.promote", $"Save {name} as a macro", LibraryModel.SaveRow, SolveMacros.PhasePrefix + name));
            line.AddChild(Press(t, "preview.discard", $"Empty {name}", SolveMacros.EmptyRow, SolveMacros.EmptyPrefix + name));
        }
        below.AddChild(Press(t, "preview.moves", "Preview the draft; nothing is committed until you commit it", PreviewWords.BuildRow, null, "Preview"));
    }
}
