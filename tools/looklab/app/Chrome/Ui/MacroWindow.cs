using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6: what the parts of the macros have from the window beside the desk's own host. The program's adapter does it
// (ShellAdapters.Macros.cs), and a page of the lab stands in for it.
public interface IMacroWindow : IMacroDeskHost
{
    // Why a row of the table does not run now, or null, and its press.
    string? Why(string row, string? argument);
    void Run(string row, string? argument, UserEvent by);
    // The macro goes to the end of the steps. Why not, or null.
    string? Add(SolveMacro macro, UserEvent by);
    // A new text with this name and these words in Write. Why not, or null.
    string? Write(string name, string text);
    // The newest change of the desk, which "Back" takes back.
    (bool Can, string? Change) Back { get; }
    void TakeBack(UserEvent by);
    // A press on a further shelf: where the thing lives is opened.
    void Open(ShelfKind kind, string key, UserEvent by);
    void Menu(string argument, Vector2 at);
    // Where the slider of the views stands: the preview and the turn that it made last.
    (ulong Preview, int Turn)? Slider { get; }
    // The views as they are drawn now, and a number that is another one whenever one of them turned or moved. Null while nothing is drawn.
    (long Seen, IReadOnlyList<StencilPane> Panes)? Views { get; }
    // The view whose picture has this point of the window, and the view that the keys are for. Covered: something lies over the whole window.
    string? ViewAt(Vector2 at);
    string? KeysView { get; }
    bool Covered { get; }
    // What is said in the line of the window, where the shelf is not in sight to say it.
    void Say(string why);
}

// The desk of macros with everything that shows it. Once a frame: Step.
public sealed class MacroWindow
{
    public MacroDesk Desk { get; }
    public ShelfView Shelf { get; }
    public SourceView Source { get; }
    public StencilLayer Hand { get; }
    private string? said;

    private readonly IMacroWindow window;
    public MacroWindow(IMacroWindow window, MacroDesk desk, Func<TokenSet> tokens)
    {
        (this.window, Desk, Shelf, Source) = (window, desk, new ShelfView(desk, window, tokens), new SourceView(desk, window, tokens));
        Hand = new StencilLayer(desk, window, Shelf.Tiles, tokens);
    }

    public void Step(bool waits)
    {
        Desk.Step(Shelf.Seen, Source.Seen, waits);
        Shelf.Step(); Source.Step(); Hand.Step();
        // A refusal is said where the solver looks.
        if (Desk.Why != said) { said = Desk.Why; if (said != null && !Shelf.Seen) window.Say(said); }
    }

    public void Dress() { Shelf.Dress(); Source.Dress(); }
    public void Forget() { Shelf.Forget(); Source.Forget(); }
}
