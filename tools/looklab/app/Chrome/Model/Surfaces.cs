using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 gap package 9a (the owner's pick F2.4, SM-09; ADR-D01.86): the notebook with its box, the page of Research, the history or Help may stand
// in a second window of the program, one of them at a time. The views, checking and commit stay in the main window.
//
// A surface is what Parts.Units says: a part, or parts that leave together. Each control lives as long as its frame or its core
// (ISurfaceBody). It moves; it is never made a second time. So it
// takes along what it shows, its caret, its selection, its place and its text's own undo, and an answer that comes late meets it where it
// is. Its text is the session's document in either window: a way only sees to it that the document has the last of it first.
//
// Nothing here is kept in a solve's folder, in a log or in a layout, and the host is told of no window.

public enum SurfacePlace { Main, Second }

// Why the second window gives back what stands in it: its X, a key or the row; its screen is gone; it failed; the program closes; another
// solve is open. The way is the same for each.
public enum SurfaceEnd { Asked, ScreenGone, Failed, Closing, OtherSolve }

public interface ISurfaceBody
{
    // What was typed and not told yet, and a text in the middle of an input method, go to the document. The control stays where it is. Null, or a
    // sentence that says why it cannot be done now: the control then stays in the window where it stands, and the solver reads the sentence.
    string? Settle();
    // The control leaves the window where it stands. Where it stands nowhere, nothing happens.
    void Leave();
    // It comes to its place in the main window: whether it does. One that does not stays where it was, as if it had not been asked.
    bool Home();
}

// The window itself. Whatever ends it calls Surfaces.Home first, while the control in it still lives, and it calls it once more where it
// goes without having been asked. Close is also called on a window that is not open.
public interface ISecondWindow
{
    // Opens where it is not open, and takes the control in. Why not, or null.
    string? Take(string surface, ISurfaceBody body);
    void Front();
    void Close();
}

public sealed class Surfaces
{
    public const string Editor = Parts.Notebook, Analysis = Parts.Claim, History = Parts.History, Textbook = Parts.Help;
    // The names from before the parts, which a solver's own key and a program still have.
    private static readonly IReadOnlyDictionary<string, string> Before = new Dictionary<string, string>(StringComparer.Ordinal)
        { ["editor"] = Editor, ["analysis"] = Analysis, ["textbook"] = Textbook };
    // The rows work.surface.show {surface} and work.surface.close {surface}. A SurfaceId is one of the four names, one of the names from
    // before, or a part that leaves with one of the four. The row that closes means the surface that is there where none is named.
    public const string ShowRow = "work.surface.show", CloseRow = "work.surface.close";
    public const string NeedsName = "name one of notebook, claim, history and help", NoWindow = "there is no second window here", Moves = "a surface is on its way",
        MainOnly = "only in the main window: the second one edits, reads and saves";
    public static readonly IReadOnlyList<string> All = Array.AsReadOnly(Parts.Units.Select(unit => unit.Id).ToArray());
    // The surface that a name means, or null.
    public static string? Named(string name) => Before.GetValueOrDefault(name) ?? Parts.UnitOf(name)?.Id;

    // What may run from the second window: it edits a text or a field there, reads, chooses, or saves by the main window's file dialog.
    // Every other row, also one that is made later, is refused there: nothing there turns, checks, previews, commits, travels or steps in
    // one of the two histories.
    private static readonly HashSet<string> There = new(StringComparer.Ordinal)
    {
        ShowRow, CloseRow, "file.document.save", "file.document.save_as", "file.document.open", "file.document.new", FileBox.Row, "session.history", SolveHistory.ShowRow, SolveHistory.ToggleRow, "learn.card.open",
        ResearchRows.Records, ResearchRows.Claims, ResearchRows.Runs, ResearchRows.Obligations, ResearchRows.RecordRead, ResearchRows.Open, ResearchRows.Copy, ResearchRows.Declare,
        ResearchRows.Save, ResearchRows.ExportObligation, ClaimRows.Make, ClaimRows.Edit,
    };

    private readonly Dictionary<string, ISurfaceBody> bodies = new(StringComparer.Ordinal);
    // How the main window calls a surface where that is not the name of its part.
    private readonly Dictionary<string, string> words = new(StringComparer.Ordinal);
    private bool moving;
    // The window ended while a surface was on its way.
    private SurfaceEnd? due;

    public ISecondWindow? Window { get; set; }
    // The surface that stands in the second window, or null: every other one is at home.
    public string? Second { get; private set; }
    /// <summary>What stands in the second window.</summary>
    public ISurfaceBody? Body => Second is { } surface ? bodies.GetValueOrDefault(surface) : null;
    // A way is done: who has the keys, and what the main window shows in the surface's place, depend on it.
    public event Action? Changed;

    // Somebody asks for all texts: whoever has one in a part that never leaves tells of it too.
    public event Action? Settling;

    // As the main window calls the surface.
    public string Label(string surface) => words.GetValueOrDefault(surface) ?? Parts.Of(surface)?.Name ?? surface;
    public string NotOpen(string surface) => Label(surface) + " is not open here";
    public string IsBack(string surface) => Label(surface) + " is back in the main window";
    public ISurfaceBody? BodyOf(string surface) => bodies.GetValueOrDefault(surface);
    public string IsMain(string surface) => Label(surface) + " is in the main window already";
    public string NotMoved(string surface) => Label(surface) + " could not be moved and stays where it is";
    // What its place in the main window says meanwhile.
    public static string IsAway(string label) => label + " is in the second window";

    public SurfacePlace Of(string surface) => Second == surface ? SurfacePlace.Second : SurfacePlace.Main;

    // Whether the main window's keys are the surface's text. focused: its field has the caret in the window where it stands.
    public bool Typing(string surface, bool focused) => focused && Of(surface) == SurfacePlace.Main;

    // Whether the commit key acts: it went down in the main window, and it is there still.
    public static bool Acts(SurfacePlace down, SurfacePlace now) => (down, now) == (SurfacePlace.Main, SurfacePlace.Main);

    // The control of a surface, which stands at home, or null where there is none any more. An earlier one comes home first.
    public void Put(string surface, ISurfaceBody? body, string? label = null)
    {
        if (!All.Contains(surface)) throw new ArgumentException(surface + " never leaves the main window");
        if (Second == surface && bodies.GetValueOrDefault(surface) != body)
        {
            Home(SurfaceEnd.Asked);
            if (Second == surface) Second = null;
        }
        if (body == null) bodies.Remove(surface); else bodies[surface] = body;
        if (body == null || label == null) words.Remove(surface); else words[surface] = label;
    }

    // A question about all texts comes: each surface tells of its own, wherever it stands.
    public void Settle() { foreach (ISurfaceBody body in bodies.Values.ToArray()) Told(body); Safe.Raise(Settling); }

    // The text is told. Why it cannot be, in the control's words, or null. One that fails at it has said nothing, and holds nobody.
    internal static string? Told(ISurfaceBody body) { string? no = null; Safe.Raise(() => no = body.Settle()); return string.IsNullOrWhiteSpace(no) ? null : no; }

    // The surface goes to the second window, and what stood there comes home. Why it did not, or null.
    public string? Show(string surface)
    {
        if (Why(ShowRow, surface) is { } no) return no;
        if (Second == surface) { Front(surface); return null; }
        string? why;
        moving = true;
        try { why = Go(surface, bodies[surface]); }
        finally { moving = false; }
        if (Second == null) Safe.Raise(Window!.Close);
        Safe.Raise(Changed);
        if (due is not { } end) return why;
        due = null;
        return Home(end) ?? why;
    }

    private string? Go(string surface, ISurfaceBody body)
    {
        // What cannot go now brings nothing home for it, and what cannot come home lets nothing take its place.
        string? no = Told(body);
        bool Ended() => due != null || bodies.GetValueOrDefault(surface) != body;
        if (no == null && !Ended() && Second is { } other) no = Back(other, bodies[other], SurfaceEnd.Asked);
        // The host got the text, and it answers the keys on their way first: one of them may have opened another solve.
        if (Ended())
        {
            bool solve = due is null or SurfaceEnd.OtherSolve; due = null;
            return solve ? SessionRows.OtherSession : NotMoved(surface);
        }
        if (no != null) return no;
        Second = surface;
        string? why;
        try { body.Leave(); why = Window!.Take(surface, body); }
        catch (Exception error) { Safe.Report(error); why = NotMoved(surface); }
        if (why == null) return null;
        Safe.Raise(body.Leave); Safe.Raise(() => body.Home());
        Second = null;
        return why;
    }

    // The one way back, whatever ends the second window: the text is in the session's document, or stands refused in its field, then the
    // control leaves, stands at home, and only then the window goes. What there is to say of it, or null.
    public string? Home(SurfaceEnd end)
    {
        if (moving) { due ??= end; return null; }
        if (Second is not { } surface) return null;
        string? stays; SurfaceEnd? next;
        moving = true;
        try { stays = Back(surface, bodies[surface], end); }
        finally { (moving, next, due) = (false, due, null); }
        // The window ended while the surface said that it stays: now it has to come.
        if (stays != null) return end == SurfaceEnd.Asked && next is { } ended && ended != SurfaceEnd.Asked ? Home(ended) : stays;
        Safe.Raise(Window!.Close);
        Safe.Raise(Changed);
        string back = IsBack(surface) + ": ";
        return end switch
        {
            SurfaceEnd.ScreenGone => back + "the screen of the second one is gone", SurfaceEnd.Failed => back + "the second one failed",
            SurfaceEnd.OtherSolve => back + SessionRows.OtherSession, _ => null,
        };
    }

    // A control that cannot come home goes back into its window, which then stays: it is never in a window that goes. Nor does one that says
    // why it stays, where the solver asked; a window that goes for another reason brings it all the same. Why it stays, or null.
    private string? Back(string surface, ISurfaceBody body, SurfaceEnd end)
    {
        if (Told(body) is { } no && end == SurfaceEnd.Asked) return no;
        bool left = false;
        try
        {
            body.Leave(); left = true;
            if (body.Home()) { Second = null; return null; }
        }
        catch (Exception error) { Safe.Report(error); }
        if (left) Safe.Raise(() => Window!.Take(surface, body));
        return NotMoved(surface);
    }

    // Something for the surface came, as the line of a problem: its window comes forward where that is the second one.
    public void Front(string surface) { if (Second == surface) Safe.Raise(Window!.Front); }

    public static bool Handles(string row) => row is ShowRow or CloseRow;

    private string? Asked(string row, string? argument) => argument?.Trim() is { Length: > 0 } name ? Named(name) : row == CloseRow ? Second : null;

    // Why one of the two rows cannot run, or null.
    public string? Why(string row, string? argument) => Asked(row, argument) is not { } surface ? NeedsName : moving ? Moves : Window == null ? NoWindow
        : row == CloseRow ? Of(surface) == SurfacePlace.Main ? IsMain(surface) : null : bodies.ContainsKey(surface) ? null : NotOpen(surface);

    public string? Run(string row, string? argument) => Why(row, argument) ?? (row == CloseRow ? Home(SurfaceEnd.Asked) : Show(Asked(row, argument)!));

    // Starting a claim check or reproducing a run stays in the main window even when invoked through research.claim.edit.
    private static bool ClaimChecks(string row, string? argument) =>
        row == ClaimRows.Edit && argument?.Split(' ', StringSplitOptions.RemoveEmptyEntries) is [.., var act] && act is ClaimPages.CheckAct or ClaimPages.ReproduceAct;

    // Why a row does not run from a control or a key of this surface, or null: at home every one goes its usual way.
    public string? Refuses(string surface, string row, string? argument = null) =>
        Of(surface) == SurfacePlace.Main || (!ClaimChecks(row, argument) && There.Contains(row)) || row == ResearchRows.Name && ResearchRows.ParseName(argument) != null ? null : MainOnly;
}
