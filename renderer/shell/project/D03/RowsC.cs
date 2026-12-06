using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// Track C's rows (canvas and views). C1 (D03-C-18, D03-C-02): no row yet; the dump's <c>c_views</c> object says what
/// the views show of the shared pick context and where the strip's anchors sit, for the d03-c-base-pick script; C2
/// (D03-C-12) adds the chart Global draws, for d03-c-hopf-anchors.
/// </summary>
public sealed class RowsC : IShellRows
{
    /// <summary>
    /// The sample mount whose strip the views anchor, or none outside sample mode (Shell.cs sets it when the chrome is
    /// made; wiring only).
    /// </summary>
    internal static Func<LookLab.App.Live.SampleMount?>? Sample { get; set; }

    /// <summary>C4: the frame whose free panes' heads carry the frame-wide marks (Shell.cs sets it; wiring only).</summary>
    internal static Func<ChromeFrame?>? Frame { get; set; }

    public bool Handles(string command, string? argument) => false;

    public string? Unavailable(string command, string? argument) => null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
    }

    /// <summary>
    /// C1: the pieces the last sent outline marks as hovered and selected, with its revision (one outline per piece,
    /// drawn by every view's style: Global and Local), and, in sample mode, the strip's Target position and its anchors
    /// in each view as that view's anchor layer places them. Reads only.
    /// </summary>
    public void Dump(IDictionary<string, object?> line)
    {
        var views = new SortedDictionary<string, object?>(StringComparer.Ordinal)
        {
            ["outline"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["hover"] = ShellStyle.SentHover,
                ["selection"] = ShellStyle.SentSelection,
                ["revision"] = ShellStyle.SentRevision,
            },
            // C2: the chart Global draws (its anchors are placed by it).
            ["chart"] = ShellHopf.Drawn == ShellHopf.Rings ? "rings" : ShellHopf.Drawn == ShellHopf.Sheet ? "sheet" : "chain",
        };
        if (Sample?.Invoke() is { Places: { } places } sample)
        {
            var state = sample.Solve.Demo.State;
            views["target"] = state.Target;
            views["orbit"] = state.Orbit;
            views["anchors"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = Anchors(places, state, sample.Solve.GlobalAnchors),
                ["Local"] = Anchors(places, state, sample.Solve.LocalAnchors),
            };
        }
        // C4: the frame-wide marks Global shows, and each shown free pane head's marks, by their words.
        if (Frame?.Invoke() is { } frame && GodotObject.IsInstanceValid(frame))
        {
            // C5: each main view's status line as shown.
            views["status_lines"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = GodotObject.IsInstanceValid(frame.Global) ? frame.Global.Status.Text : null,
                ["Local"] = GodotObject.IsInstanceValid(frame.Local) ? frame.Local.Status.Text : null,
            };
            views["frame_marks"] = frame.PaneMarks().Select(mark => mark.Words).ToArray();
            views["pane_marks"] = frame.FindChildren("PaneMarks", "HBoxContainer", true, false).OfType<HBoxContainer>()
                .Where(row => !row.IsQueuedForDeletion() && row.IsVisibleInTree())
                .Select(row => (object?)new SortedDictionary<string, object?>(StringComparer.Ordinal)
                {
                    ["pane"] = row.GetMeta("pane").AsString(),
                    ["words"] = row.GetChildren().OfType<Control>().Where(chip => !chip.IsQueuedForDeletion() && chip.HasMeta("words"))
                        .Select(chip => chip.GetMeta("words").AsString()).ToArray(),
                }).ToArray();
        }
        line["c_views"] = views;
    }

    private static object?[]? Anchors(CorePlaces places, SolvingState state, AnchorLayer? layer) =>
        layer is null || !GodotObject.IsInstanceValid(layer) ? null
            : places.AnchorPlaces(state, layer.Project).Select(anchor => (object?)new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["name"] = anchor.Name,
                ["x"] = anchor.X,
                ["y"] = anchor.Y,
                ["slot"] = anchor.Slot,
                ["on_piece"] = anchor.OnPiece,
            }).ToArray();
}
