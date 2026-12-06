using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track C (canvas and views): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiC
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        PaneMarksRepeatGlobalsFrameWideMarks(frame, fault);
    }

    // C4 (D03-F-13, D03-S-16, D03-F-20 part): a free pane's head repeats the frame-wide marks Global shows (Explore, the
    // practice copy, non-standard colours), by their slot, and no other mark; it draws them with the views' own mark
    // control and words. The check removes the marks it added.
    private static void PaneMarksRepeatGlobalsFrameWideMarks(ChromeFrame frame, string fault)
    {
        ViewFrame global = frame.Global;
        Control explore = global.AddMark("follow.pause", "explore: commits paused", "severity.warning", "Explore state: commits are paused.");
        explore.SetMeta("slot", ExploreState.Slot);
        Control practice = global.AddMark(PracticeMark.Slot, "practice copy", PracticeMark.Slot, "This is a practice copy.");
        practice.SetMeta("slot", PracticeMark.Slot);
        Control committed = global.AddMark("mark.committed", "committed", "state.committed", "This view shows the committed state.");
        try
        {
            var words = frame.PaneMarks().Select(mark => mark.Words).ToArray();
            Require(words.Contains("explore: commits paused") && words.Contains("practice copy"), fault,
                "a free pane's head lacks a frame-wide mark: " + string.Join(", ", words));
            Require(!words.Contains("committed"), fault, "a free pane's head repeats a mark that is not frame-wide");
            Require(Array.IndexOf(words, "explore: commits paused") < Array.IndexOf(words, "practice copy"), fault,
                "a free pane's head does not keep Global's order");
            PanelContainer chip = ViewFrame.MarkChip(frame.Tokens, true, frame.PaneMarks().First(mark => mark.Words == "practice copy"));
            bool spelled = chip.FindChildren("*", "Label", true, false).OfType<Label>().Any(label => label.Text == "practice copy");
            chip.Free();
            Require(spelled, fault, "the pane head's mark does not show the view mark's words");
        }
        finally
        {
            foreach (Control chip in new[] { explore, practice, committed }) chip.QueueFree();
        }
        Require(!frame.PaneMarks().Any(mark => mark.Words is "explore: commits paused" or "practice copy"), fault,
            "a removed mark stays on the free panes' heads");
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui C") + ": " + message);
    }
}
