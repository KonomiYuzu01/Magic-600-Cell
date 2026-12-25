using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// Track E's rows (learning and the run): the Learn ladder's two draft rows, learn.card.open and learn.level.try (step
/// E2; PV-1), each with a level id. Open card brings Learn into view and opens the level's card. Try runs
/// session.practice, an existing row, unless the level's practice copy is open already (in sample mode: unless the views
/// carry the practice mark), then opens the level's card and
/// its fixture in the level's layout and shows the fixture's task on the frame's task line. Both open the level's keys in the key map's disclosure
/// (CS M2). A level discloses and never enables (the learning sequence's rule R1): no row here changes another row's
/// availability.
/// </summary>
/// <remarks>
/// The class keeps no state: it finds the frame in the scene tree each time and asks it for the Learn pane, so Handles,
/// Unavailable and Dump read and never write, and the constructor does nothing. The pane is asked of the frame by its
/// id because a pane outside the shown layout is out of the scene tree: a search of the tree found it only while Learn
/// showed, so both rows read unavailable from every other layout (the capture lane's first play of d03-e-ladder).
/// It reads no file: the ladder is read by LearnModel (Help.cs), which catches that file's named failures and then
/// shows no ladder.
/// </remarks>
public sealed class RowsE : IShellRows
{
    private const string Practice = "session.practice", Learn = "reference";

    public bool Handles(string command, string? argument) => command is LearnPane.CardRow or LearnPane.TryRow;

    public string? Unavailable(string command, string? argument)
    {
        if (!Handles(command, argument))
        {
            return null;
        }
        if (FindPane()?.Ladder is not { } ladder)
        {
            return ShellChrome.NotHere;
        }
        string? id = Level(ladder, argument);
        if (id == null)
        {
            return $"{argument?.Trim() ?? LearnPane.TryLabel}: {ShellChrome.NotHere}";
        }
        if (command == LearnPane.TryRow)
        {
            if (!ShellSession.Handles(Practice))
            {
                return ShellChrome.NotHere;
            }
            if (ladder.Blocked(id) is { } blocked)
            {
                return $"{id}: {ShellChrome.NotHere} ({blocked.Blocked})";
            }
            // Sample mode's practice takes no fixture; a solve's is a copy of the level's own.
            var (fixture, missing) = ShellChrome.SampleOn ? default : Fixture(ladder, id);
            if (missing != null)
            {
                return missing;
            }
            if (ShellAdapters.Lifecycle.Fixture is { } open)
            {
                return open == fixture ? null : SessionLifecycle.InPractice;
            }
            return ShellChrome.WhyNot?.Invoke(Practice, fixture);
        }
        return null;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        // Unavailable answered null, so the pane, its ladder and the level exist.
        LearnPane pane = FindPane()!;
        LearnLadder ladder = pane.Ladder!;
        string id = Level(ladder, argument)!;
        ChromeFrame? frame = Find<ChromeFrame>();
        switch (command)
        {
            case LearnPane.CardRow:
                // The layout is laid out now, so the pane shows before the card's node asks for the focus.
                frame?.SelectWorkspace(Learn);
                frame?.Flush();
                pane.OpenCard(id);
                // A card of another level than the open fixture's: that fixture's task is no longer the one read.
                if (ladder.OpenFixture is not { } open || open.Level != id)
                {
                    frame?.ShowTask(null);
                }
                Disclose(ladder, id);
                break;
            case LearnPane.TryRow:
                void Open()
                {
                    ladder.Try(id);
                    frame?.SelectWorkspace(ladder.Level(id)!.Layout);
                    // The outside review's T-11 (8 December 2026): the task has a line of its own, which wraps; the
                    // notice's one line cut it mid-word. A level with no fixture takes an earlier task's line away.
                    frame?.ShowTask(ladder.OpenFixture?.Task, Learn);
                    Disclose(ladder, id);
                }
                if (ShellChrome.SampleOn)
                {
                    if (frame == null || !Practising(frame))
                    {
                        ShellChrome.Run?.Invoke(Practice, null);
                    }
                    Open();
                }
                else if (ShellAdapters.Lifecycle.Fixture != null)
                {
                    Open();
                }
                else
                {
                    // K2 P2: a practice copy asks first, so the level and its task open with the copy.
                    ShellAdapters.Lifecycle.Practise(Fixture(ladder, id).Path!, Open);
                }
                break;
        }
    }

    public void Dump(IDictionary<string, object?> line)
    {
        // Only while the Learn pane is shown (CS Q6): a dump holds what the screen shows, and a layout without the
        // Learn tab shows no card and no task.
        if (FindPane() is not { Ladder: { } ladder } pane || !pane.IsVisibleInTree())
        {
            return;
        }
        // What the ladder shows: the open card's level, and the level whose fixture task is shown under it.
        line["learn"] = new SortedDictionary<string, object?>
        {
            ["card"] = ladder.Selected?.Id,
            ["task"] = ladder.OpenFixture is { } fixture && fixture.Level == ladder.Selected?.Id ? fixture.Level : null,
        };
    }

    /// <summary>The level a row names: its argument, or with none the open card's level; null when the ladder has neither.</summary>
    private static string? Level(LearnLadder ladder, string? argument)
    {
        string? id = string.IsNullOrWhiteSpace(argument) ? ladder.Selected?.Id : argument.Trim();
        return id != null && ladder.Level(id) != null ? id : null;
    }

    /// <summary>K2 P2: the fixture file of a level's practice copy, or which one is missing.</summary>
    private static (string? Path, string? Missing) Fixture(LearnLadder ladder, string id) =>
        SessionLifecycle.LevelFixture(ShellChrome.DesignFolder() is { } design ? LearnLadder.FolderBeside(design) : null, ladder.Level(id)!);

    /// <summary>CS M2: the level's keys open in the shell's key map (track A's, A8), when the shell has one.</summary>
    private static void Disclose(LearnLadder ladder, string id)
    {
        if (GodotObject.IsInstanceValid(RowsA.Keys)) ladder.Disclose(RowsA.Keys!.Disclosure, id);
    }

    /// <summary>Whether the views carry the practice mark that session.practice adds (ShellSession.Marks).</summary>
    private static bool Practising(ChromeFrame frame) => new[] { frame.Global, frame.Local }.Any(view =>
        GodotObject.IsInstanceValid(view) && view.Marks.GetChildren().Any(mark =>
            mark.HasMeta("slot") && mark.GetMeta("slot").AsString() == PracticeMark.Slot));

    /// <summary>K2 P2: no practice copy is open, so the task of the level that one was made for goes from the screen.</summary>
    internal static void Leave()
    {
        Find<ChromeFrame>()?.ShowTask(null);
        FindPane()?.Ladder?.Leave();
    }

    private static LearnPane? FindPane() => Find<ChromeFrame>()?.PaneContent(Learn) as LearnPane;

    private static T? Find<T>() where T : Node
    {
        if (Engine.GetMainLoop() is not SceneTree tree)
        {
            return null;
        }
        var queue = new Queue<Node>();
        queue.Enqueue(tree.Root);
        while (queue.Count > 0)
        {
            Node node = queue.Dequeue();
            if (node is T found && GodotObject.IsInstanceValid(found))
            {
                return found;
            }
            foreach (Node child in node.GetChildren())
            {
                queue.Enqueue(child);
            }
        }
        return null;
    }
}
