using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The runs of the cells, and their pictures, as the window has them so far.</summary>
internal sealed partial class NotebookAdapter
{
    public string? NoRun => "cells do not run in this window yet";
    public CellAsks? Asks(string cell) => null;
    public void More(string cell) { }
    public void Picture(int at) => Say("A picture cannot be added in this window yet.", true);
    public CellPicture Look(PageCell cell) => new(null, NotebookDesk.MissingPicture);
}
