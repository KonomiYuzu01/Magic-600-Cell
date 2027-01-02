using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D13 (ADR-D03.38; ADR-D01.59): the notebook column. Each cell is a block of the column: its head (the
// declaration's name, what a run may end in, its key and Run), its text in an editor that takes the height of its
// lines, and under it the result of its last run.
// - Run and the run key in a cell ask the host to run that cell (Run).
// - Typing in a cell tells the host the cell's new text (Edited) and asks for no run.
// - A cell that loses the focus tells the host (Left), which may then split the module into its cells again. A cell
//   that leaves the tree (its panel is laid out again) is not left: the frame gives it its focus back.
// - The host shows the cells again after each change (Show). Where the cells are the ones shown, each block is
//   updated in place, so the cell being typed in keeps its focus and its caret. The column never writes the text of
//   a cell whose text is already the one shown.
// A cell is named to the host by its place in the column.
public sealed partial class NotebookColumn : VBoxContainer
{
    public const string ColumnName = "NotebookColumn";
    public const string RunTip = "Run this cell (Ctrl+Enter in the cell). Editing a cell runs nothing";
    public static string CellName(string cell) => "NotebookCell_" + cell;
    public static string RunName(string cell) => "NotebookRun_" + cell;
    public static string EditName(string cell) => "NotebookEdit_" + cell;
    public static string ResultName(string cell) => "NotebookResult_" + cell;
    public event Action<int>? Run;
    public event Action<int, string>? Edited;
    public event Action<int>? Left;
    public IReadOnlyList<NotebookShown> Cells { get; private set; } = Array.Empty<NotebookShown>();
    private readonly List<(TextEdit Edit, Label Kind, Label State, Label Result)> blocks = new();
    private bool showing;

    public NotebookColumn(IReadOnlyList<NotebookShown> cells)
    {
        Name = ColumnName; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        Show(cells);
    }

    private static string Shape(IReadOnlyList<NotebookShown> cells) => string.Join("\n", cells.Select(shown => shown.Cell.Name + (shown.Cell.Runs ? " runs" : "")));

    public void Show(IReadOnlyList<NotebookShown> cells)
    {
        bool same = Shape(cells) == Shape(Cells) && cells.Count == blocks.Count;
        Cells = cells; showing = true;
        try
        {
            if (!same)
            {
                blocks.Clear();
                foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
                for (int at = 0; at < cells.Count; at++) AddChild(Block(at, cells[at].Cell));
            }
            for (int at = 0; at < cells.Count; at++)
            {
                NotebookShown shown = cells[at];
                (TextEdit edit, Label kind, Label state, Label result) = blocks[at];
                if (edit.Text != shown.Cell.Text) edit.Text = shown.Cell.Text;
                kind.Text = shown.Cell.Kind + (shown.Key != null ? " \u00b7 " + shown.Key : "");
                state.Text = shown.State ?? ""; state.Visible = shown.State != null;
                result.Text = Notebook.ResultWords(shown); result.Visible = shown.Result != null;
                result.ThemeTypeVariation = shown.Note != null ? "DimLabel" : "";
            }
        }
        finally { showing = false; }
    }

    private Control Block(int at, NotebookCell cell)
    {
        string name = cell.Name;
        var block = new VBoxContainer { Name = CellName(name) }; block.SetMeta("cell", name);
        var head = new HBoxContainer(); block.AddChild(head);
        head.AddChild(ChromeWidgets.Text(name, "AccentLabel"));
        Label kind = ChromeWidgets.Text("", "MicroLabel"); kind.SizeFlagsHorizontal = SizeFlags.ExpandFill; head.AddChild(kind);
        Label state = ChromeWidgets.Text("", "MicroLabel"); head.AddChild(state);
        if (cell.Runs)
        {
            Button run = ChromeWidgets.Tool("Run", RunTip); run.Name = RunName(name);
            run.Pressed += () => Safe.Raise(Run, at);
            head.AddChild(run);
        }
        // The outside review's U-5: a cell's lines wrap in the dock's width, so a narrow dock cuts none of them and the
        // cell keeps the height of what it holds.
        var edit = new TextEdit { Name = EditName(name), ScrollFitContentHeight = true, SizeFlagsHorizontal = SizeFlags.ExpandFill, WrapMode = TextEdit.LineWrappingMode.Boundary };
        edit.TextChanged += () => { if (!showing) Safe.Raise(Edited, at, edit.Text); };
        // A control that leaves the tree gives up the focus after it says that it is leaving.
        bool leaving = false;
        edit.TreeExiting += () => leaving = true;
        edit.TreeEntered += () => leaving = false;
        edit.FocusExited += () => { if (!showing && !leaving) Safe.Raise(Left, at); };
        // The run key in a cell runs that cell; the editor does not take it as a line break.
        edit.GuiInput += e =>
        {
            if (e is not InputEventKey { Pressed: true, Echo: false, CtrlPressed: true, ShiftPressed: false } key || key.Keycode is not (Key.Enter or Key.KpEnter)) return;
            edit.AcceptEvent();
            if (at < Cells.Count && Cells[at].Cell.Runs) Safe.Raise(Run, at);
        };
        ScriptMargin.On(edit, _ => PartStates.Rest); block.AddChild(edit);
        Label result = ChromeWidgets.Text(""); result.Name = ResultName(name); result.AutowrapMode = TextServer.AutowrapMode.WordSmart; result.Visible = false;
        block.AddChild(result);
        blocks.Add((edit, kind, state, result));
        return block;
    }
}
