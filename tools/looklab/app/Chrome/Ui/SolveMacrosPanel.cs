using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The Library dock of the open solve (ADR-D01.69; K2 wiring package P4). SolveMacros has the rules and the words; this panel
// draws the rows in view and raises the rows of the command table. The list is the host's, in its order. Below it stand the
// chosen macro and the three phases of the draft; a refusal and the name for a save stand above it, where no scrolling hides
// them. The two text fields are made once: what the solver types stays while the rows are drawn anew.
public sealed partial class SolveMacrosPanel : VBoxContainer, INarrow
{
    private readonly SolveMacros macros;
    private readonly Func<TokenSet> tokens;
    private readonly Label count = ChromeWidgets.Text("", "MicroLabel");
    private readonly HBoxContainer head = new() { Name = "MacrosHead" }, fileTools = new() { Name = "MacroFileTools" }, recBar = new() { Name = "RecorderBar" }, recTools = new() { Name = "RecorderTools" };
    private readonly VBoxContainer recorder = new() { Name = "MacroRecorder", Visible = false }, said = new() { Name = "MacrosSaid" }, naming = new() { Name = "MacroNaming", Visible = false }, below = new() { Name = "MacrosDraft" }, copy = new() { Name = "MacroCopy" };
    private readonly HFlowContainer recLine = new() { Name = "RecordingLine", Visible = false };
    private readonly MacroBlocksView blocks;
    private readonly Label question = Line("", "AccentLabel");
    private readonly HFlowContainer answers = new();
    private Button? yes;
    private readonly ScrollContainer scroll;
    // The height that every row has: the taller of a plain and a chosen one under these tokens.
    private float tall;
    private TokenSet? measured;
    private (int First, int Count) built;
    private (string Key, string Word)? askedFor;
    // The opening of the solve that the name in the field was typed in.
    private string? namedIn;
    private bool stale = true;

    public LineEdit Filter { get; } = new() { Name = "MacrosFilter", PlaceholderText = "Search by name", ClearButtonEnabled = true, SizeFlagsHorizontal = SizeFlags.ExpandFill,
        TooltipText = "Search the library by name. Up and Down choose; Enter adds the chosen macro to the active phase; Shift+Enter previews it alone." };
    public LineEdit NameField { get; } = new() { Name = "MacroName", PlaceholderText = "Macro name", MaxLength = LibraryModel.NameLength, SizeFlagsHorizontal = SizeFlags.ExpandFill,
        TooltipText = "The name in the library: Enter saves, Escape lets go" };
    public LineEdit RecName { get; } = new() { Name = "RecordingName", MaxLength = LibraryModel.NameLength, SizeFlagsHorizontal = SizeFlags.ExpandFill, TooltipText = "Recording name" };
    public VBoxContainer List { get; } = new() { Name = "MacroRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    // The order of the orbits on the rail of this window; without a rail they stand by their numbers.
    public Func<IReadOnlyList<int>?>? RailOrder { get; set; }
    private IReadOnlyList<int> order = Array.Empty<int>();
    // Why a row cannot run now, or null (RowGate). The press is the shell's to carry out.
    public Func<string, string?, string?>? Unavailable { get; set; }
    public event Action<string, string?>? Command;
    // The right button on a row: its argument, and where.
    public event Action<string, Vector2>? Menu;

    public SolveMacrosPanel(SolveMacros macros, Func<TokenSet> tokens)
    {
        (this.macros, this.tokens, Name) = (macros, tokens, "SolveMacrosPanel");
        head.AddChild(Filter); head.AddChild(fileTools); AddChild(head);
        recBar.AddChild(RecName); recBar.AddChild(recTools); recorder.AddChild(recBar); recorder.AddChild(recLine); AddChild(recorder); AddChild(tools);
        AddChild(count); AddChild(said);
        naming.AddChild(question); naming.AddChild(NameField); naming.AddChild(answers); AddChild(naming);
        scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        List.AddThemeConstantOverride("separation", 0); scroll.AddChild(List); AddChild(scroll);
        AddChild(new HSeparator()); AddChild(copy); AddChild(blocks = new(macros.Blocks, argument => Send(SolveMacros.EmptyRow, argument), () => Copy(tokens()))); AddChild(below);
        Filter.TextChanged += text => { scroll.ScrollVertical = 0; macros.SetFilter(text); };
        RecName.TextChanged += text => { macros.Recordings.SetName(text); Recorder(tokens()); };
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

    // K2: over the fold of a small window the dock has less than half of the width that these rows are drawn for. Its parts then
    // stand under one another and end at the dock's edge; a line that is longer has its whole text in its tooltip.
    private bool narrow, tiles;
    private readonly HFlowContainer tools = new() { Name = "MacrosTools", Visible = false };
    private float Most => tokens().Px("dock.width") * .38f;
    public void Narrow(bool on)
    {
        if (narrow == on) return;
        (narrow, measured, tools.Visible) = (on, null, on);
        ChromeWidgets.Detach(recTools); ChromeWidgets.Detach(fileTools);
        (on ? tools : (Control)recBar).AddChild(recTools); (on ? tools : (Control)head).AddChild(fileTools);
        Refresh();
    }

    // Words and buttons that are wider than the narrow dock take a second line.
    private void Fit(params Control[] under)
    {
        if (!narrow) return;
        foreach (Control part in under)
        {
            if (part.GetCombinedMinimumSize().X > Most)
            {
                if (part is Button button) (button.AutowrapMode, button.CustomMinimumSize) = (TextServer.AutowrapMode.WordSmart, new Vector2(Most, 0));
                if (part is Label label) (label.AutowrapMode, label.CustomMinimumSize) = (TextServer.AutowrapMode.WordSmart, new Vector2(Most, 0));
            }
            Fit(part.GetChildren().OfType<Control>().ToArray());
        }
    }

    // The rows in view, with some to spare on both sides (VirtualRows).
    private (int First, int Count) InView(int spare) =>
        VirtualRows.Range(macros.Rows.Count, Math.Max(1, tall), scroll.ScrollVertical, scroll.Size.Y > 0 ? scroll.Size.Y : tall * LongLists.Unlaid, spare);

    private void Follow()
    {
        using var lap = Laps.In("macros, rows");
        if (!IsInstanceValid(this) || !IsVisibleInTree()) return;
        (int first, int seen) = InView(0);
        macros.Seen(first + seen - 1);
        if (first < built.First || first + seen > built.First + built.Count) Refresh();
    }

    public void Refresh()
    {
        using var lap = Laps.In("macros, all");
        if (!IsInstanceValid(this)) return;
        stale = !IsVisibleInTree();
        if (stale) return;
        TokenSet t = tokens(); order = RailOrder?.Invoke() ?? Enumerable.Range(0, OrbitAtlas.Count).ToArray();
        SessionWidgets.Clear(fileTools); SessionWidgets.Clear(said); SessionWidgets.Clear(List); SessionWidgets.Clear(below);
        if (!ReferenceEquals(t, measured)) Measure(t);
        Button exp = Press(t, MacroFiles.ExportRow, macros.MarkedCount > 0 ? $"Export {SolveHistory.Counted(macros.MarkedCount, "marked macro")} (.c600macros)" : "Export selected macro (.c600macros)");
        exp.Name = "MacrosExport"; fileTools.AddChild(exp);
        Button imp = Press(t, MacroFiles.ImportRow, "Check and import macros from a file (.c600macros)");
        imp.Name = "MacrosImport"; fileTools.AddChild(imp);
        Recorder(t);
        if (macros.Refused is { } refused) said.AddChild(Line(refused, "AccentLabel"));
        Naming();
        Rows(t);
        Copy(t);
        Choice(t);
        Draft(t);
        Fit(naming, below);
    }

    private void Recorder(TokenSet t) { Recording(t); Fit(recTools, recLine); }
    private void Recording(TokenSet t)
    {
        SessionWidgets.Clear(recTools); SessionWidgets.Clear(recLine);
        SolveRecordings rec = macros.Recordings;
        recorder.Visible = macros.Present != null;
        if (!recorder.Visible) return;
        bool running = rec.Capturing != null;
        RecName.PlaceholderText = rec.NextName; RecName.Editable = !running;
        string shownName = running ? rec.Capturing! : rec.TypedName;
        if (RecName.Text != shownName) RecName.Text = shownName;
        string row = running ? RecordingCall.Stop : RecordingCall.Start, label = running ? SolveRecordings.StopLabel : SolveRecordings.RecordLabel;
        Button toggle = Press(t, row, running ? "Stop recording" : "Start recording", running ? SolveRecordings.RecPrefix + rec.Capturing : SolveRecordings.StartNamed, text: label);
        toggle.Name = "RecorderToggle"; recTools.AddChild(toggle);
        if (running) { recTools.AddChild(ChromeWidgets.Text(SolveHistory.Counted(rec.CapturedSteps, "step"), "MicroLabel")); recLine.Visible = false; return; }
        recLine.Visible = rec.Shown != null;
        if (rec.Shown is not { } item) return;
        // In the narrow dock the recording takes one line and its presses two, so that the phases below stay in sight.
        Label told = ChromeWidgets.Text($"{item.Name}: {(item.Draft is { } d ? SolveRecordings.Summary(d) : SolveHistory.Counted(item.Steps ?? 0, "step"))}", "MicroLabel", narrow); recLine.AddChild(told);
        if (narrow) told.CustomMinimumSize = new Vector2(Most, 0);
        if (item.Draft == null)
        {
            Button use = Press(t, RecordingCall.Convert, "Convert recording to a draft", SolveRecordings.RecPrefix + item.Name, text: SolveRecordings.ConvertLabel);
            use.Name = "RecordingConvert"; recLine.AddChild(use);
        }
        else
        {
            Button prev = Press(t, PreviewWords.BuildRow, "Preview this recording; nothing is committed", SolveRecordings.RecPrefix + item.Name, place: narrow ? null : "draft", textSize: !narrow);
            prev.Name = "RecordingPreview"; recLine.AddChild(prev);
            Button save = Press(t, LibraryModel.SaveRow, "Save this recording as a macro", SolveRecordings.SaveArg(item.Name), text: SolveRecordings.SaveLabel);
            save.Name = "RecordingSave"; recLine.AddChild(save);
        }
        Button drop = ChromeWidgets.Tool(SolveRecordings.DiscardLabel, "Hide this recording from the bar");
        drop.Name = "RecordingDiscard"; string dropName = item.Name; drop.Pressed += () => macros.DiscardRecording(dropName); recLine.AddChild(drop);
    }

    // The question for a copy, or the open one: what it is, its blocks, and what can be done with the chosen one.
    private void Copy(TokenSet t)
    {
        SessionWidgets.Clear(copy); MacroBlocks open = macros.Blocks; blocks.Refresh(t); var line = new HFlowContainer { Name = "MacroBlockTools" };
        void Tool(string words, string tip, Action act) { Button tool = ChromeWidgets.Tool(words, tip); tool.Pressed += act; line.AddChild(tool); }
        void Change(string place, string tip, string what) => line.AddChild(Press(t, SolveMacros.EmptyRow, tip, open.Of(what), place));
        if ((open.Asked?.Text ?? open.Words) is { Length: > 0 } said) copy.AddChild(Line(said, open.Asked == null ? "MicroLabel" : "AccentLabel"));
        copy.AddChild(line);
        if (open.Asked is { } asked) { line.AddChild(SessionWidgets.RowTool(MacroBlocks.CopyRow, asked.Text, t, Send, asked.Argument, "open")); Tool(SolveMacroWords.Stay, "Open no copy", macros.Stay); return; }
        if (open.At is { } at)
        {
            Change("out", "Take the chosen turn out (Delete)", $"out:{at}"); Change(open.Blocks[at].Muted ? "unmute" : "mute", "A muted turn keeps its place and does not count (M)", $"mute:{at}");
            Change("earlier", "Move the chosen turn one place back (Ctrl+Left)", $"move:{at}:{at - 1}"); Change("later", "Move the chosen turn one place on (Ctrl+Right)", $"move:{at}:{at + 1}");
        }
        if (open.Name != null) Tool("Close the blocks", "The turns stay in the draft; muted ones go", () => { open.Close(); Refresh(); });
        Fit(copy);
    }

    private void Measure(TokenSet t)
    {
        (measured, tall) = (t, 0);
        float most = 0;
        foreach (bool chosen in new[] { false, true })
        {
            Control row = Row(t, chosen, null); List.AddChild(row);
            most = Math.Max(most, row.GetCombinedMinimumSize().Y);
        }
        SessionWidgets.Clear(List);
        tall = Math.Max(most, t.Px("row.height"));
        // A low dock scrolls as a whole, and one row of the list stays.
        scroll.CustomMinimumSize = new Vector2(0, tall);
        if (narrow) scroll.CustomMinimumSize = new Vector2(0, 2 * tall);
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
    private Button Press(TokenSet t, string row, string tip, string? argument = null, string? place = null, string? text = null, bool textSize = false) =>
        SessionWidgets.Gate(SessionWidgets.RowTool(row, tip, t, Send, argument, place, text, textSize: textSize), Unavailable, row, argument);

    // The keys of the search field. A key that acts reads the text as it is typed; a held key adds nothing more.
    private void Key(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key || key.CtrlPressed || key.AltPressed || key.MetaPressed) return;
        if (key.Keycode is not (Godot.Key.Up or Godot.Key.Down or Godot.Key.Enter or Godot.Key.KpEnter)) return;
        Filter.AcceptEvent();
        macros.SetFilter(Filter.Text);
        if (key.Keycode is Godot.Key.Up or Godot.Key.Down) { if (macros.Beside(key.Keycode == Godot.Key.Up ? -1 : 1) is { } next) { Send(SolveMacros.SelectRow, next); Show(next); } }
        else if (key.Echo) return;
        else if (macros.ChosenRow is { } chosen) Send(key.ShiftPressed ? PreviewWords.BuildRow : SolveMacros.AddRow, chosen);
        else macros.Refuse(macros.ChosenWhy ?? SolveMacros.NeedsMacro);
    }

    // Brings a row into view.
    private void Show(string argument)
    {
        int at = 0;
        while (at < macros.Rows.Count && SolveMacros.Of(macros.Rows[at]) != argument) at++;
        if (at < macros.Rows.Count) scroll.ScrollVertical = (int)VirtualRows.Into(scroll.ScrollVertical, at, tall, scroll.Size.Y);
    }

    // The question for a name. The field keeps what is typed, also when another question takes the place of this one or this one went
    // by itself (macros.Refused says why); it is empty again once the name was saved or let go, and in another solve.
    private void Naming()
    {
        MacroNaming? asked = macros.Asked;
        (string Key, string Word)? next = asked == null ? null : (asked.Key, asked.Word);
        bool fresh = next != askedFor;
        askedFor = next;
        naming.Visible = asked != null;
        SessionWidgets.Clear(answers);
        if (namedIn != macros.Present?.Opening) (namedIn, NameField.Text) = (macros.Present?.Opening, "");
        if (asked == null) { if (macros.Refused == null) NameField.Text = ""; return; }
        if (fresh) { if (NameField.Text.Trim().Length == 0) NameField.Text = asked.Name; NameField.CallDeferred(Control.MethodName.GrabFocus); }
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
        Control row = narrow ? Row(t, macros.IsChosen(macro), macro) : Row(t, macros.IsChosen(macro), macro, Press(t, PreviewWords.BuildRow, "Preview this macro alone; nothing is committed", argument), Press(t, SolveMacros.AddRow, $"Add to {macros.Active}", argument));
        row.SetMeta("macro", argument);
        row.GuiInput += e =>
        {
            if (e is not InputEventMouseButton { Pressed: true } press || press.ButtonIndex is not (MouseButton.Left or MouseButton.Right)) return;
            row.AcceptEvent();
            if (press.ButtonIndex == MouseButton.Left) Send(SolveMacros.SelectRow, argument); else Safe.Raise(Menu, argument, row.GetGlobalTransform() * press.Position);
        };
        return row;
    }

    // Every row has a tile, a name, a line below it and the 35 slots of what it moves, so that all have one height.
    private Control Row(TokenSet t, bool chosen, SolveMacro? macro, params Button[] tools)
    {
        string name = macro?.Name ?? "0", detail = macro == null ? "0" : SolveMacroWords.Detail(macro, macros.Draft.Shown);
        var holder = new PanelContainer { ThemeTypeVariation = chosen ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, tall), MouseFilter = MouseFilterEnum.Stop, TooltipText = name + "\n" + detail };
        var line = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; holder.AddChild(line);
        if (narrow)
        {
            // A tile and the name, so that several macros stand in the narrow dock; what can be done with one stands under the list once it is chosen.
            if (macro != null) holder.TooltipText += "\n" + SolveMacroWords.Effect(macro);
            line.AddChild(new MacroTile(macro?.Tile, t, name));
            Label called = ChromeWidgets.Text(name, "", true); (called.MouseFilter, called.SizeFlagsHorizontal) = (MouseFilterEnum.Ignore, SizeFlags.ExpandFill); line.AddChild(called);
            return holder;
        }
        line.AddChild(Mark(t, macro));
        line.AddChild(new MacroTile(macro?.Tile, t, name));
        var words = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore }; words.AddThemeConstantOverride("separation", 0);
        foreach ((string text, string style) in new[] { (name, ""), (detail, "MicroLabel") })
        {
            Label label = ChromeWidgets.Text(text, style, true); label.MouseFilter = MouseFilterEnum.Ignore; words.AddChild(label);
        }
        words.AddChild(new SignatureMarks(EffectSignature.Told(macro == null ? null : SolveMacroWords.Moved(macro), order), t) { TooltipText = macro == null ? "" : SolveMacroWords.Effect(macro) }); line.AddChild(words);
        foreach (Button tool in tools) line.AddChild(tool);
        return holder;
    }

    private Button Mark(TokenSet t, SolveMacro? macro)
    {
        bool isMarked = macro != null && macros.IsMarked(macro.Record);
        Button mark = ChromeWidgets.Tool("", isMarked ? "Unmark for export" : "Mark for export", true, "TabButton");
        ChromeIcons.Apply(mark, isMarked ? "task.ok" : "mark.committed", t.Px("icon.small"));
        mark.SetPressedNoSignal(isMarked);
        if (macro != null) { string rec = macro.Record; mark.Pressed += () => macros.ToggleMark(rec); }
        return mark;
    }

    // The tile of the chosen macro: its triangles by name, the colours by number, and the plain one again.
    private Control Tile(TokenSet t, SolveMacro macro)
    {
        var line = new HFlowContainer { Name = "MacroTileChoice" }; line.AddChild(new MacroTile(macro.Tile, t, macro.Name, "icon.large"));
        Button Part(string words, string tip, bool on, int? lit, int? colour)
        {
            Button part = ChromeWidgets.Tool(words, tip, true, "TabButton"); string argument = MacroTiles.Of(macro, lit, colour); part.SetPressedNoSignal(on);
            part.Pressed += () => Send(MacroTiles.Row, argument); line.AddChild(SessionWidgets.Gate(part, Unavailable, MacroTiles.Row, argument)); return part;
        }
        int lit = macro.Tile?.Lit ?? 0;
        for (int i = 0; i < MacroTiles.Cells.Count; i++) Part(MacroTiles.Cells[i].Name, $"Light the {MacroTiles.Cells[i].Name} triangle, or not", MacroTiles.Lit(macro.Tile, i), lit ^ 1 << i, macro.Tile?.Colour);
        for (int colour = 0; colour < MacroTiles.Colours; colour++)
        {
            Button part = Part(SolveMacroWords.Number(colour + 1), $"Colour {SolveMacroWords.Number(colour + 1)} of the tile", macro.Tile?.Colour == colour, lit, colour);
            foreach (string state in new[] { "font_color", "font_hover_color", "font_pressed_color" }) part.AddThemeColorOverride(state, t.C(MacroTiles.Token(colour)));
        }
        Part("plain", "The plain tile", macro.Tile == null, null, null);
        return line;
    }

    // The chosen macro, what it moves, and its tile.
    private void Choice(TokenSet t)
    {
        SolveChoice? chosen = macros.Chosen.Shown;
        if (macros.Chosen.Untold is { } why && macros.List.Shown != null) { below.AddChild(Line(SolveMacroWords.ChosenFailed(why), "DimLabel")); below.AddChild(ReadAgain()); }
        if (chosen == null) return;
        if (chosen.Macro is not { } macro) { below.AddChild(Line(chosen.Gone?.Why ?? SolveMacroWords.NoneChosen, "DimLabel")); return; }
        Container line = narrow ? new HFlowContainer { Name = "MacroChosen" } : new HBoxContainer { Name = "MacroChosen" };
        Label name = ChromeWidgets.Text(macro.Name, "", true); name.SizeFlagsHorizontal = SizeFlags.ExpandFill; (narrow ? below : (Control)line).AddChild(name); below.AddChild(line); string argument = SolveMacros.Of(macro);
        line.AddChild(Press(t, SolveMacros.AddRow, $"Add the chosen macro to {macros.Active}", text: "Add to " + macros.Active));
        line.AddChild(Press(t, MacroBlocks.CopyRow, $"Put a copy of it into {macros.Active} and change its turns one by one; the library keeps the macro as it is", argument, text: narrow ? SolveMacroWords.Copy : null));
        if (narrow)
        {
            Button tile = ChromeWidgets.Tool(SolveMacroWords.Tile, "Show the triangles and the colours of its tile", true); tile.Name = "MacroTileOpen"; tile.SetPressedNoSignal(tiles);
            tile.Pressed += () => { tiles = !tiles; Callable.From(Refresh).CallDeferred(); };
            foreach (Button tool in new[] { Press(t, PreviewWords.BuildRow, "Preview this macro alone; nothing is committed", argument), tile, Mark(t, macro) }) line.AddChild(tool);
            // What the two lines of the wide panel say is in the name's tooltip, as it is in the row's.
            (name.TooltipText, name.MouseFilter) = ($"{macro.Name}\n{SolveMacroWords.Detail(macro, macros.Draft.Shown)}\n{SolveMacroWords.Effect(macro)}", MouseFilterEnum.Stop);
            if (tiles) below.AddChild(Tile(t, macro));
            return;
        }
        below.AddChild(Line(SolveMacroWords.Detail(macro, macros.Draft.Shown), "MicroLabel")); below.AddChild(Line(SolveMacroWords.Effect(macro), "MicroLabel")); below.AddChild(Tile(t, macro));
    }

    // The draft: its three phases, each with what can be done with it, and the preview of the whole.
    private void Draft(TokenSet t)
    {
        if (macros.Present == null) return;
        if (!narrow) below.AddChild(ChromeWidgets.Text("Draft", "MicroLabel"));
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
            active.Pressed += () => Send(SolveMacros.PhaseRow, name); line.AddChild(active); MacroTile.Before(line, narrow ? SolveMacroWords.Names(phase).Take(1) : SolveMacroWords.Names(phase), macros.Macro, t);
            Label holds = ChromeWidgets.Text(SolveMacroWords.Holds(phase), "MicroLabel", true); holds.SizeFlagsHorizontal = SizeFlags.ExpandFill; line.AddChild(holds);
            // In the narrow dock the two presses stand under the phase that is active: a press on another one's name brings them there.
            if (narrow && macros.Active != name) continue;
            if (narrow) { line = new HBoxContainer { Name = "Tools" + name }; below.AddChild(line); }
            line.AddChild(Press(t, LibraryModel.SaveRow, $"Save {name} as a macro", SolveMacros.PhasePrefix + name));
            line.AddChild(Press(t, SolveMacros.EmptyRow, $"Empty {name}", SolveMacros.EmptyPrefix + name));
        }
        below.AddChild(Press(t, PreviewWords.BuildRow, "Preview the draft; nothing is committed until you commit it", place: "draft", textSize: true));
    }
}
