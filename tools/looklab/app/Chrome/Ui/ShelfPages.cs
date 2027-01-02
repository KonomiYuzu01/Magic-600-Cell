using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6, P6.7 and P6.8: the pages below the tiles. Each is made of what stands now, as rows (PageRows). What the solver types stays in its field
// while the page is made anew.
internal sealed class ShelfPages
{
    private readonly MacroDesk desk; private readonly IMacroWindow window; private readonly Func<TokenSet> tokens; private readonly Action mark;
    private readonly MacroBlocksView blocks; private readonly PageField note; private readonly MacroRecorder recorder; public SocketsPage Sockets { get; } private readonly MakePages makes; private readonly SayPages says;
    // The macro whose note stands in the field, and the note that it has.
    private (string? Record, string Note) noted = (null, "");

    public ShelfPages(MacroDesk desk, IMacroWindow window, Func<TokenSet> tokens, Action mark)
    {
        (this.desk, this.window, this.tokens, this.mark) = (desk, window, tokens, mark);
        blocks = new(desk.Macros.Blocks, argument => window.Run(SolveMacros.EmptyRow, argument, By), mark) { Saves = SaveBlocks };
        note = new("MacroNote", "Note", "your own words", "A note on this macro, which the field for finding reads too (Enter keeps it)", MacroDesk.NoteLength, true); note.Entered += text => { desk.Note(text, UserEvent.Key("Enter")); mark(); }; note.Left += () => { noted = default; mark(); }; note.Field.TextChanged += _ => mark();
        recorder = new(desk.Macros, window); Sockets = new(desk, mark); makes = new(desk, mark); says = new(desk, window, mark);
    }
    private static UserEvent By => UserEvent.Click("shelf");

    public void Free() { foreach (Control one in new Control[] { blocks, note, recorder }) one.QueueFreeIfFree(); Sockets.Free(); makes.Free(); says.Free(); }
    public void Forget() { noted = default; Sockets.Forget(); makes.Forget(); says.Forget(); }
    public void Dress(ShelfView.Page of) { if (of == ShelfView.Page.Turns) blocks.Refresh(tokens()); if (of == ShelfView.Page.More) recorder.Refresh(tokens()); }

    public IReadOnlyList<PageRow> Of(ShelfView.Page page) => page switch { ShelfView.Page.Sockets => Sockets.Rows(), ShelfView.Page.Turns => Turns(), ShelfView.Page.Picture => Picture(), ShelfView.Page.More => More(),
        ShelfView.Page.Keep => makes.Keeping(), ShelfView.Page.Combine => makes.Combining(), ShelfView.Page.Check => says.Checking(), ShelfView.Page.Last => says.Last(), _ => [] };

    private SolveMacro? Chosen => desk.Shelf.At?.Macro;
    private static PageText Dim(string words) => new(words, PartCell.Dim, TextRole.Hint);
    private PagePress Row(string name, string word, string tip, string row, string? argument) => new(name, word, tip, by => window.Run(row, argument, by), RowWords.Plain(window.Why(row, argument)));

    // ----- the turns as blocks -----

    private IReadOnlyList<PageRow> Turns()
    {
        MacroBlocks open = desk.Macros.Blocks; var rows = new List<PageRow>();
        if (open.Name == null)
        {
            if (Chosen is not { } macro) return [Dim(SolveMacroWords.NoneChosen)];
            rows.Add(Dim(SolveMacroWords.Detail(macro, null))); rows.Add(Dim(SolveMacroWords.Effect(macro)));
            rows.Add(PagePresses.Of(Row("BlocksOpen", "Change its turns", "Put a copy of it into the steps and change its turns one by one; the macro on the shelf stays as it is", MacroBlocks.CopyRow, SolveMacros.Of(macro))));
            return rows;
        }
        rows.Add(Dim(open.Words)); rows.Add(new PageKeeps(blocks));
        PagePress Change(string name, string word, string tip, string what) => Row(name, word, tip, SolveMacros.EmptyRow, open.Of(what));
        if (open.At is { } at) rows.Add(PagePresses.Of(Change("BlockOut", "Out", "Take the chosen turn out (Delete)", $"out:{at}"), Change("BlockMute", open.Blocks[at].Muted ? "Unmute" : "Mute", "A muted turn keeps its place and does not count (Space)", $"mute:{at}"),
            Change("BlockBack", "Earlier", "One place back (Ctrl+Left)", $"move:{at}:{at - 1}"), Change("BlockOn", "Later", "One place on (Ctrl+Right)", $"move:{at}:{at + 1}")));
        rows.Add(PagePresses.Of(new PagePress("BlocksSave", "Save as macro", "Save the turns that count as a macro of their own (Ctrl+S)", _ => SaveBlocks(), RowWords.Plain(window.Why(LibraryModel.SaveRow, SolveMacros.PhasePrefix + open.Phase))),
            new PagePress("BlocksClose", "Close", "The turns stay in the steps; muted ones go", _ => { open.Close(); mark(); })));
        return rows;
    }
    private void SaveBlocks() { if (desk.Macros.Blocks is { Shown: true, Phase: { Length: > 0 } phase }) window.Run(LibraryModel.SaveRow, SolveMacros.PhasePrefix + phase, By); }

    // ----- the picture and the note -----

    private IReadOnlyList<PageRow> Picture()
    {
        if (Chosen is not { } macro) return [Dim(SolveMacroWords.NoneChosen)];
        SolveMacroTile? tile = macro.Tile; int lit = tile?.Lit ?? 0;
        PagePress Part(string name, string word, string tip, bool on, int? of, int? colour, string? ink = null) => Row(name, word, tip, MacroTiles.Row, MacroTiles.Of(macro, of, colour)) with { On = on, Ink = ink };
        if (noted.Record != macro.Record || noted.Note != macro.Note && note.Text == noted.Note) { noted = (macro.Record, macro.Note); note.Text = macro.Note; }
        return [new PagePresses([.. MacroTiles.Cells.Select((cell, i) => Part("TileCell" + i, cell.Name, $"Light the {cell.Name} triangle, or not", MacroTiles.Lit(tile, i), lit ^ 1 << i, tile?.Colour))]),
            new PagePresses([.. Enumerable.Range(0, MacroTiles.Colours).Select(colour => Part("TileColour" + colour, SolveMacroWords.Number(colour + 1), $"Colour {SolveMacroWords.Number(colour + 1)} of the tile", tile?.Colour == colour, lit, colour, MacroTiles.Token(colour))), Part("TilePlain", "plain", "The plain tile", tile == null, null, null)]),
            new PageKeeps(note), .. note.Text == macro.Note ? Array.Empty<PageRow>() : [PagePresses.Of(new PagePress("NoteKeep", "Keep the note", "Keep what is typed with this macro (Enter)", by => { desk.Note(note.Text, by); mark(); }))]];
    }

    // ----- a new macro: recorded, out of the steps, out of a file -----

    private IReadOnlyList<PageRow> More()
    {
        SolveMacros macros = desk.Macros; var rows = new List<PageRow> { new PageKeeps(recorder) };
        if (macros.Draft.Shown is { } draft)
        {
            // A row with a bracket has three parts, and each is a word of its own.
            SolvePhase[] holds = new[] { draft.Prepare, draft.Core, draft.Cleanup }.Where(part => part.Turns is not 0 || part.Refusal != null).ToArray();
            rows.Add(holds.Length == 0 ? Dim("The steps are empty. What stands there can be saved as a macro.") : new PagePresses([.. holds.Select(part => Row("StepsSave" + part.Phase, holds.Length == 1 ? "Save the steps" : "Save " + Named(part), $"Save {(holds.Length == 1 ? "the steps" : Named(part))} as a macro, {SolveHistory.Counted(part.Turns ?? 0, "turn")}", LibraryModel.SaveRow, SolveMacros.PhasePrefix + part.Phase))]));
        }
        else if (macros.Draft.Untold is { } why) rows.Add(new PageText(SolveMacroWords.DraftFailed(why), PartCell.Warning, TextRole.Hint));
        int marked = macros.MarkedCount;
        rows.Add(PagePresses.Of(Row("MacrosImport", "Import", "Check and import macros from a file (.c600macros)", MacroFiles.ImportRow, null),
            Row("MacrosExport", marked > 0 ? $"Export {SolveMacroWords.Number(marked)} marked" : "Export", marked > 0 ? $"Write {SolveHistory.Counted(marked, "marked macro")} to a file (.c600macros)" : "Write the chosen macro to a file (.c600macros); Space marks several", MacroFiles.ExportRow, null)));
        rows.Add(Dim(MacroFiles.NoSockets));
        return rows;
    }
    private static string Named(SolvePhase part) => part.Phase switch { "Prepare" => "the way there", "Core" => "the act", _ => "the way back" };
}

// The recorder of today, as one control, so that the package that gives recordings a place in the record (P3.18) can take it from here.
internal sealed partial class MacroRecorder : VBoxContainer
{
    private readonly SolveMacros macros; private readonly IMacroWindow window; private readonly PageRows rows; private readonly PlainField name;
    public MacroRecorder(SolveMacros macros, IMacroWindow window)
    {
        (this.macros, this.window, Name) = (macros, window, "MacroRecorder"); SizeFlagsHorizontal = SizeFlags.ExpandFill;
        name = new PlainField { Name = "RecordingName", MaxLength = LibraryModel.NameLength, SizeFlagsHorizontal = SizeFlags.ExpandFill, TooltipText = "The name of the recording", OwnWords = true }; AddChild(name);
        name.TextChanged += text => macros.Recordings.SetName(text); rows = new PageRows(Parts.Shelf, "RecorderRows", () => dress!); AddChild(rows);
    }
    private TokenSet? dress;

    public void Refresh(TokenSet t)
    {
        bool anew = !ReferenceEquals(dress, t); dress = t; SolveRecordings rec = macros.Recordings; Visible = macros.Present != null; if (!Visible) return;
        bool running = rec.Capturing != null; name.PlaceholderText = rec.NextName; name.Editable = !running;
        string shown = running ? rec.Capturing! : rec.TypedName; if (name.Text != shown) name.Text = shown;
        PagePress Row(string id, string word, string tip, string row, string argument) => new(id, word, tip, by => window.Run(row, argument, by), RowWords.Plain(window.Why(row, argument)));
        var all = new List<PageRow> { PagePresses.Of(running ? Row("RecorderToggle", SolveRecordings.StopLabel, "Stop recording", RecordingCall.Stop, SolveRecordings.RecPrefix + rec.Capturing) : Row("RecorderToggle", SolveRecordings.RecordLabel, "Record the turns that are made from now on", RecordingCall.Start, SolveRecordings.StartNamed)) };
        if (running) all.Add(new PageText(SolveHistory.Counted(rec.CapturedSteps, "step"), PartCell.Dim, TextRole.Hint));
        else if (rec.Shown is { } item)
        {
            string of = SolveRecordings.RecPrefix + item.Name; all.Add(new PageText($"{item.Name}: {(item.Draft is { } d ? SolveRecordings.Summary(d) : SolveHistory.Counted(item.Steps ?? 0, "step"))}", PartCell.Dim, TextRole.Hint));
            PagePress drop = new("RecordingDiscard", SolveRecordings.DiscardLabel, "Hide this recording here", _ => macros.DiscardRecording(item.Name));
            all.Add(item.Draft == null ? PagePresses.Of(Row("RecordingConvert", SolveRecordings.ConvertLabel, "Make a macro of this recording", RecordingCall.Convert, of), drop)
                : PagePresses.Of(Row("RecordingPreview", "Preview", "Show this recording; nothing is committed", PreviewWords.BuildRow, of), Row("RecordingSave", SolveRecordings.SaveLabel, "Save this recording as a macro", LibraryModel.SaveRow, SolveRecordings.SaveArg(item.Name)), drop));
        }
        rows.Show(all, anew);
    }
}
