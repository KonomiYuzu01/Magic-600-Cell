using System.Collections.Generic;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>Track B's rows (the preview and session model). Part 2 adds the reward switch (B9); its dump reports what
/// the sample preview pane and the commit bar draw of sample mode's preview (B3).</summary>
public sealed class RowsB : IShellRows
{
    /// <summary>B9 (ADR-D03.35; CR-D03-7): the reward switch as a palette row with no key; on, off, or none to toggle.
    /// It hides only the reward's drawing: a completion entry and the mark's slot stay.</summary>
    public const string RewardsRow = "appearance.rewards.set";

    public bool Handles(string command, string? argument) => command == RewardsRow && Godot.GodotObject.IsInstanceValid(RowsA.Look);

    // Look Lab's words for an argument a row does not take.
    public string? Unavailable(string command, string? argument) =>
        command == RewardsRow && argument is not (null or "on" or "off") ? "nothing to do for " + argument : null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command != RewardsRow || !Godot.GodotObject.IsInstanceValid(RowsA.Look))
        {
            return;
        }
        // As the gallery's own switch does: one appearance edit, kept in the layout history.
        RowsA.Look!.Edit(a => a.Rewards = argument == null ? !a.Rewards : argument == "on", true, false);
    }

    /// <summary>Sample mode's preview as the screen shows it, while the sample preview pane is open; changes nothing. A dump
    /// holds only what is on screen (framework section 2, D1): what the pane and the commit bar draw. The release, the
    /// origin chain and the author class are model facts that no sample control draws, so the dump leaves them out; the
    /// console tests check them. The commit's History entry shows in History only while it is open; the commit is said
    /// in the frame's status line, which the dump's screen text already reads.</summary>
    public void Dump(IDictionary<string, object?> line)
    {
        if (ShellSession.SamplePreview is not { } model || !ShellSession.SamplePreviewShown)
        {
            return;
        }
        Preview? pending = model.Pending;
        // The sample preview pane (PreviewPanel): its title reads "No preview" while none is staged.
        line["sample_preview"] = pending == null ? null : new SortedDictionary<string, object?>
        {
            ["id"] = pending.Id, // the pane's title "Preview #<id>" and the commit bar's "#<id>"
            ["statement"] = pending.Statement, // the commit bar's statement
            ["source"] = pending.Source, // the commit bar's position line "<source> · <scrub>/<moves> moves · #<id>"
            ["status"] = pending.Status.ToString().ToLowerInvariant(), // the pane's status chip
            ["reason"] = pending.Reason, // the pane's stage note "Nothing to draw: <reason>"; null while ready
            ["moves"] = pending.Moves.Count, // the pane's "<scrub> of <moves>" and its list of moves
            ["scrub"] = model.Scrub, // the pane's "<scrub> of <moves>"
        };
    }
}
