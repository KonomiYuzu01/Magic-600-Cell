using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Magic600.Chrome;

// K2 P4-30: what the system's file dialog is asked for.
public enum FileAsk { Open, OpenMany, Folder, Save }

// A kind of file that the dialog offers, by the endings of its files' names. A new file gets the first one.
public sealed record FileKind(string Words, params string[] Endings);

public sealed record FileQuestion(FileAsk Ask, string Title, string? Name = null, params FileKind[] Kinds)
{
    // The file that a path names: a new one whose name has none of the endings gets that of the kind chosen in the dialog.
    public string Named(string path, int kind) =>
        Ask != FileAsk.Save || Kinds.Length == 0 || Kinds.Any(one => one.Endings.Any(end => path.EndsWith(end, StringComparison.OrdinalIgnoreCase)))
            ? path : path + Kinds[Math.Clamp(kind, 0, Kinds.Length - 1)].Endings[0];
}

// K2 P4-30: the window's one way to the system's file dialog, without the dialog itself (renderer/shell/project/FileDialogs.cs).
// One dialog stands at a time, since the window goes on behind it: a second request is refused and opens none. An answer
// counts once, and a cancel does nothing. The next dialog starts in the folder that was used last.
public sealed class FileChoice
{
    public const string Standing = "a file dialog is open: answer that one first";
    public const string NoDialog = "this system shows no file dialog here: type the path after the row's name";

    // Shows the dialog in a folder. Why it does not show, or null: its answer comes later, on the window's thread, with the
    // paths and the kind chosen, or with no path where it was cancelled.
    public delegate string? Showing(FileQuestion question, string? folder, Action<IReadOnlyList<string>, int> answer);

    private readonly Showing show;
    private readonly Action<string>? keep;
    private object? standing;
    private bool leaving, waited;
    public string? Folder { get; private set; }

    public FileChoice(Showing show, string? folder = null, Action<string>? keep = null) => (this.show, Folder, this.keep) = (show, folder, keep);

    // How long a dialog that is asked to close has for its answer, in steps of `later`.
    public const int Patience = 20;

    // Whether the window can go now. The engine does not end well over a dialog or its thread, so a dialog that stands is asked to
    // close first, once (`close` says whether it was up), and `again` runs once, a step after its answer or when its time is over.
    public bool Leaves(Action again, Func<bool> close, Action<Action> later)
    {
        void Wait(int left, bool asked)
        {
            if (left == 0)
            {
                (leaving, waited) = (false, standing != null);
                again();
                return;
            }
            asked = asked || standing != null && close();
            later(() => Wait(Math.Min(left - 1, standing != null ? left : 1), asked));
        }
        if (!leaving && (standing == null || waited)) return true;
        if (!leaving) { leaving = true; Wait(Patience, false); }
        return false;
    }

    // The window goes: what a dialog still answers is for nobody. Until then it is the solver's, who may have stayed.
    public void Drop() => (standing, waited) = (null, false);

    // Asks for files. Why no dialog opens, or null.
    public string? Ask(FileQuestion question, Action<IReadOnlyList<string>> chosen)
    {
        if (standing != null) return Standing;
        object mine = standing = new object();
        string? why = show(question, Folder, (paths, kind) =>
        {
            if (!ReferenceEquals(standing, mine)) return;
            (standing, waited) = (null, false);
            if (paths.Count == 0) return;
            string? used = question.Ask == FileAsk.Folder ? paths[0] : Path.GetDirectoryName(paths[0]);
            if (!string.IsNullOrEmpty(used) && used != Folder) keep?.Invoke(Folder = used);
            chosen(paths.Select(path => question.Named(path, kind)).ToArray());
        });
        if (why != null) standing = null;
        return why;
    }
}
