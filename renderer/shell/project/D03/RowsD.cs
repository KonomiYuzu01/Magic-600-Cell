using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json.Nodes;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>Track D's rows (dumps, documents and editor inputs).</summary>
/// <remarks>
/// D1 (D03-T-08): the text dumps of every surface. The screen's words are ScreenText's lines (item lists, trees, the
/// code editor and button tooltips added); this class adds the d03 object's "d" fields: the layout the frame shows
/// (the pressed workspace tab, focus mode and the maximised pair), and (CS M6, section 0.3) d03.d.status: each status
/// pattern on screen with its role, its shape word and its views (WithStatus). A dump holds only what is on screen: never the
/// samples behind a slot, a defect list or source. Handles, Unavailable and Dump change no state.
/// </remarks>
public sealed class RowsD : IShellRows
{
    /// <summary>The frame a scripted run dumps (set by ShellJumble's D02Driver when it starts), or null.</summary>
    internal static ChromeFrame? Frame { get; set; }

    /// <summary>D18 (ADR-D01.58; D03-E-07): the drag out of a view that the shell follows (Shell.cs sets it when the
    /// chrome is made; wiring only), or null.</summary>
    internal static ViewDrag? ViewDrag { get; set; }

    // D10 (ADR-D03.40), D11 (ADR-D03.41) and D12 (ADR-D03.42): the import of a checked log, "Use this log's layout"
    // and "Compare with log" are the documents' (ShellDocuments), in every mode.
    public bool Handles(string command, string? argument) => command == LogImport.Row || command == LogLayout.Row || command == LogCompare.Row;

    public string? Unavailable(string command, string? argument) =>
        command == LogImport.Row ? ShellDocuments.ImportReason(argument)
        : command == LogLayout.Row ? ShellDocuments.LayoutReason(argument)
        : command == LogCompare.Row ? ShellDocuments.CompareReason(argument) : null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == LogImport.Row) ShellDocuments.Import(argument, asked);
        else if (command == LogLayout.Row) ShellDocuments.UseLayout();
        else if (command == LogCompare.Row) ShellDocuments.Compare(argument);
    }

    public void Dump(IDictionary<string, object?> line)
    {
        if (Frame is not { } frame || !GodotObject.IsInstanceValid(frame))
        {
            return;
        }
        line["d"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
        {
            ["workspace"] = frame.Workspace,
            ["focus_mode"] = frame.Model.FocusMode,
            ["pair_maximised"] = frame.Model.PairMaximised,
            // D-F1: the rail's cells as drawn, while the rail shows; D-F2: the key map's caps, while it shows.
            ["rail"] = frame.FindChild("OrbitRail", true, false) is OrbitRail rail && rail.IsVisibleInTree()
                ? ScreenWords.Rail(rail.Cells(), rail.Undefined, rail.Instruments, rail.Ticks) : Array.Empty<IReadOnlyDictionary<string, object?>>(),
            ["keymap"] = frame.Overlays.FindChild("KeyMap", false, false) is KeyMapPanel keys && keys.IsVisibleInTree()
                ? ScreenWords.KeyCaps(keys.Caps) : Array.Empty<IReadOnlyDictionary<string, object?>>(),
        };
        // D18: the drag out of a view, beside d (D1's fields stay as they are): how many started, the reference the
        // last one carried, whether a press waits for its three pixels or a drag waits for its release, and whether
        // the window has a drag in hand.
        if (ViewDrag is { } drag)
        {
            line["d_view_drag"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
            {
                ["started"] = drag.Started, ["last"] = drag.Last, ["armed"] = drag.Armed, ["carrying"] = drag.Carrying,
                ["dragging"] = frame.GetViewport().GuiIsDragging(),
            };
        }
    }

    /// <summary>
    /// CS M6: one finished dump line with d03.d.status added: the status patterns that the line's own status_patterns
    /// object reports drawn (ScreenWords.Statuses), each as {role, shape, views}; an empty list when none is on screen
    /// or the line has no such object. A line without d03.d (no frame handed over) is returned as it is. Reads only.
    /// </summary>
    /// <summary>D-F4: the shared console of this run in sample mode (the sample's FeedbackModel), or none.</summary>
    internal static FeedbackModel? Console { get; set; }

    /// <summary>
    /// D-F4: the echo rows the console logged since the reader's last read (<paramref name="seen"/>, which the dump
    /// writer keeps); none outside sample mode. The first read only takes its count, so a run's first dump holds no
    /// line logged before it.
    /// </summary>
    internal static IReadOnlyList<string> EchoSince(ref long? seen)
    {
        if (Console is not { } console) return Array.Empty<string>();
        if (seen is not long from) { seen = console.Logged; return Array.Empty<string>(); }
        (IReadOnlyList<string> lines, long now) = console.EchoedSince(from);
        seen = now;
        return lines;
    }

    /// <summary>One finished dump line with d03.d.status (CS M6) and d03.d.echo (D-F4) added.</summary>
    internal static byte[] Finish(byte[] line, IReadOnlyList<string> echoed)
    {
        if (JsonNode.Parse(line) is not JsonObject root || root["d03"]?["d"] is not JsonObject d) return line;
        d["echo"] = new JsonArray(echoed.Select(text => (JsonNode?)JsonValue.Create(text)).ToArray());
        return WithStatus(root);
    }

    internal static byte[] WithStatus(byte[] line) =>
        JsonNode.Parse(line) is JsonObject root && root["d03"]?["d"] is JsonObject ? WithStatus(root) : line;

    private static byte[] WithStatus(JsonObject root)
    {
        var d = (JsonObject)root["d03"]!["d"]!;
        d["status"] = new JsonArray(ScreenWords.Statuses(root["status_patterns"]).Select(pattern => (JsonNode?)new JsonObject
        {
            ["role"] = pattern.Role,
            ["shape"] = pattern.Shape,
            ["views"] = new JsonArray(pattern.Views.Select(view => (JsonNode?)JsonValue.Create(view)).ToArray()),
        }).ToArray());
        return Encoding.UTF8.GetBytes(root.ToJsonString());
    }
}

/// <summary>
/// ADR-D03 D3 (D03-E-15): the documents' compile problems in the shared Problems tab (the sample FeedbackModel), each
/// under its document's name with a script's line. Each report replaces the rows the previous one made. ShellDocuments calls
/// it after its load and after each document row.
/// K2 gap package 11: on the live solve the tab is the window's one list (ShellChrome.LiveProblems), whose rows of the open
/// texts are DocumentSet.Rows, and what a run left goes to the window's Console.
/// </summary>
internal static class DocumentProblems
{
    private static FeedbackModel? shared, console;
    private static readonly HashSet<string> Reported = new(StringComparer.Ordinal);

    /// <summary>The shared tab of this run, and the live window's Console; forgets what an earlier mount reported.</summary>
    public static void Mount(FeedbackModel feedback, FeedbackModel? runs)
    {
        (shared, console) = (feedback, runs);
        Reported.Clear();
    }

    /// <summary>What the live editor found in the text of the script that it shows.</summary>
    public static void Checked(Document? of, IReadOnlyList<TextFinding> found)
    {
        if (of == null) return;
        ShellAdapters.Services.Set.Checked(of, found);
        D02.ShellDocuments.Checked();
        Report(ShellAdapters.Services.Set);
    }

    /// <summary>What one run left (<see cref="RunLines"/>).</summary>
    public static void Ran(IReadOnlyList<string> lines, IReadOnlyList<RunLeft?>? values = null) => console?.Log(lines, values);

    public static void Report(DocumentSet set)
    {
        if (shared is not { } tab) return;
        if (console != null) { tab.Texts(set.Rows()); return; }
        foreach (string source in Reported) tab.ClearSource(source);
        Reported.Clear();
        foreach (DocumentFeedback problem in set.Feedback())
        {
            tab.Report(Severity.Error, problem.Text, problem.Source, problem.Line);
            Reported.Add(problem.Source);
        }
    }
}

/// <summary>
/// ADR-D03 D4, in sample mode (D03-E-01, D03-E-02 part, D03-P-30 part): wiring only. A real pick (ShellPick's
/// SelectionChanged) fills the sample inspector's Selection facts and reveals the line of a script output that marks
/// the picked cell; a chosen rail cell shows its orbit's catalogue entry in Selection facts; the caret's line shows the
/// sample state after it. Unsubscribed when the frame leaves the tree. Nothing here commits or changes mechanical state.
/// </summary>
internal static class SamplePicks
{
    public static void Mount(ChromeFrame frame, LookLab.App.Live.SampleMount sample)
    {
        void Picked()
        {
            PieceInspection? piece = ShellPick.NowAt((ulong)ShellJumble.Feed.State.Revision) is { } picked
                ? new PieceInspection(picked.Piece, picked.Sticker, picked.Cell, ShellJumble.Feed.State.Mode, null) : null;
            sample.Inspect.Picked(piece);
            sample.Scripts.Picked(piece?.Cell);
        }
        OrbitRail? rail = sample.Solve.Rail;
        void Chosen(int orbit) => sample.Inspect.Orbit(OrbitAtlas.Name(orbit), rail!.Tip(orbit));
        void Caret(string state) => sample.Solve.Demo.Show(state);
        ShellPick.SelectionChanged += Picked;
        if (rail != null) rail.Chosen += Chosen;
        sample.Scripts.CaretState += Caret;
        RowsD.Console = sample.Inspect.Feedback;
        frame.TreeExiting += () =>
        {
            RowsD.Console = null;
            ShellPick.SelectionChanged -= Picked;
            if (rail != null) rail.Chosen -= Chosen;
            sample.Scripts.CaretState -= Caret;
        };
    }
}
