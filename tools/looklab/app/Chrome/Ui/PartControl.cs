using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// The half of a part and of its look that needs Godot (the models are Model/Parts.cs and Model/PartStyle.cs).

// A part of the window with its one control, which is made once and then only moves. The window puts Body into its seat and takes it out;
// nobody else changes its parent, and the part never asks where it stands: it draws in the size that it has.
public interface IPartControl : IPart
{
    Control Body { get; }
}

// A part that draws a 3D opening through the core (such as the third pane `further`): the frame cuts its
// ground mask around Openings() and seats it in Seats.Third while Filled is true.
public interface IDrawnPart
{
    IEnumerable<Rect2> Openings();
}

// A form that draws itself. It is asked again only when the size, a state or a value of `look` is another one, and never at rest. A form
// that is none of these is drawn by the theme, as every part was before the styles.
public interface IDrawnForm : IPartForm
{
    void Draw(CanvasItem on, in PartLook look);
}
