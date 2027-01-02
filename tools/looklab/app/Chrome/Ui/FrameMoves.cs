using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The moves of the window itself (S7.9 of docs/progress/1.0/k2-round/S7.md): docks, drawers, tabs, rooms. Everything stands at its end from the first picture
// on, and takes presses there; the ground that lies over the change goes away. The times are the style's, and the clock is that of the plays.

// A part that knows where its points are on the screen, where no form of a style says it: in the window's pixels, or null where it does not know.
public interface IPointed { Rect2? PlaceOf(string point); }

public sealed partial class ChromeFrame
{
    private MoveGround? moveGround; private Vector2 laidFor; private SeatNow[] laidSeats = Array.Empty<SeatNow>();

    // A panel, a drawer or a tab moves by hand and is there at once by keyboard (ADR-D01, S7.7). A press in the middle turns the move round from where it is.
    private void PanelMotion(string name, string move, bool opens, MoveEdge edge, Rect2[] places, string? cell = null) => Moves(name, move, opens, edge, places, cell, lastKey);

    private void Moves(string name, string move, bool opens, MoveEdge edge, Rect2[] places, string? cell, bool atOnce)
    {
        if (!IsInsideTree() || !PartStyles.Stands || player == null && PartStyles.Now.Move(move).Ms <= 0) return;
        if (moveGround == null) { AddChild(moveGround = new MoveGround(this)); MoveChild(moveGround, Overlays.GetIndex()); }
        MoveGround ground = moveGround; Plays.Glide(name, move, opens, one => ground.Put(one, edge, places, cell), atOnce, true);
    }

    // The docks of a window that is arranged by hand. What is shut has left the window by the next layout, so its place is taken now; one that opens has it then.
    private void FollowDocks()
    {
        foreach (DockSide side in Model.Docks.Keys)
        {
            string? now = Model.Docks[side].Open;
            if (plans == null && openDocks.TryGetValue(side, out string? was) && was != now)
            {
                string gone = LayoutPreviews.DockKind + ":" + was; Rect2[] place = now == null && layoutCells.TryGetValue(gone, out Control? cell) && IsInstanceValid(cell) && cell.IsInsideTree() ? new[] { Over(cell) } : Array.Empty<Rect2>();
                MoveEdge edge = side switch { DockSide.Left => MoveEdge.Left, DockSide.Right => MoveEdge.Right, _ => MoveEdge.Bottom };
                if (was != null && now != null) PanelMotion("tab." + side, WindowMoves.Tab, true, MoveEdge.None, place, LayoutPreviews.DockKind + ":" + now);
                else PanelMotion("seat." + side, now != null ? WindowMoves.PanelOpen : WindowMoves.PanelClose, now != null, edge, place, now == null ? null : LayoutPreviews.DockKind + ":" + now);
            }
            openDocks[side] = now;
        }
    }
    private Rect2 Over(Control body) { Rect2 at = body.GetGlobalRect(); return new Rect2(at.Position - GlobalPosition, at.Size); }

    // The seats of a style with plans, after a layout. A window that has another size, another style or focus mode is laid out anew, and nothing of it moved.
    // What stood before is what the last layout drew: a press changes the seating at once, before the layout that shows it.
    private void FollowSeats(bool anew, bool room, Vector2 size)
    {
        SeatNow[] was = laidSeats; laidSeats = Seating.Now.ToArray(); bool same = !anew && laidFor == size && settles <= 0; laidFor = size; if (!same) return;
        foreach (WindowChange one in WindowMoves.Between(was, laidSeats, room, new PaneRect(0, 0, (int)size.X, (int)size.Y)))
        {
            Rect2[] places = one.Places.Select(at => new Rect2(at.X, at.Y, at.Width, at.Height)).ToArray();
            if (room) Moves(one.Name, one.Move, one.Opens, one.Edge, places, null, false); else PanelMotion(one.Name, one.Move, one.Opens, one.Edge, places);
        }
    }

    // The ground over what has changed. It takes no press, and is there only while something moves.
    private sealed partial class MoveGround : Control
    {
        private readonly record struct Lies(WindowMove Move, MoveEdge Edge, Rect2[] Places, string? Cell);
        private readonly ChromeFrame frame; private readonly List<Lies> now = new();
        public MoveGround(ChromeFrame frame) { this.frame = frame; Name = "WindowMoves"; MouseFilter = MouseFilterEnum.Ignore; Visible = false; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }

        public void Put(WindowMove move, MoveEdge edge, Rect2[] places, string? cell)
        {
            int at = -1; for (int i = 0; i < now.Count; i++) if (ReferenceEquals(now[i].Move, move)) at = i;
            bool ends = move.Way == (move.Opens ? 1 : 0); if (ends) { if (at >= 0) now.RemoveAt(at); } else if (at < 0) now.Add(new Lies(move, edge, places, cell)); else now[at] = new Lies(move, edge, places, cell);
            Visible = now.Count > 0; QueueRedraw();
        }

        public override void _Draw()
        {
            Color ground = frame.Tokens.C("window.background");
            foreach (Lies one in now)
            {
                // A panel that has just opened has its place with the next layout.
                if (one.Cell != null) { if (frame.layoutCells.TryGetValue(one.Cell, out Control? cell) && IsInstanceValid(cell) && cell.IsInsideTree()) Cover(one, frame.Over(cell), ground); }
                else foreach (Rect2 place in one.Places) Cover(one, place, ground);
            }
        }
        private void Cover(Lies one, Rect2 place, Color ground)
        {
            var (x, y, wide, high) = WindowMoves.Ground(new PaneRect((int)place.Position.X, (int)place.Position.Y, (int)place.Size.X, (int)place.Size.Y), one.Edge, one.Move.Opens, one.Move.Way); if (wide <= 0 || high <= 0) return;
            DrawRect(new Rect2((float)x, (float)y, (float)wide, (float)high), one.Edge == MoveEdge.None ? ground with { A = (float)(1 - one.Move.Way) } : ground);
        }
    }

    // Without movements an edge round each place that changed, for one second (ADR-D01.44): round the cell where the part knows it, else round the part.
    private sealed partial class ChangedPlaces : Control, IPlayed
    {
        private readonly ChromeFrame frame; private readonly List<Rect2> places = new();
        public ChangedPlaces(ChromeFrame frame) { this.frame = frame; Name = "ChangedPlaces"; MouseFilter = MouseFilterEnum.Ignore; Visible = false; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
        public void Plays(IReadOnlyList<PlayedCue> cues)
        {
            places.Clear(); foreach (PlayedCue cue in cues) if (frame.PlaceRect(cue.Cue.Part, cue.Point) is { } at && !places.Contains(at)) places.Add(at);
            Visible = places.Count > 0; QueueRedraw();
        }
        public void Moves() { }
        public void Rests() { places.Clear(); Visible = false; }
        public override void _Draw() { Color ink = frame.Tokens.C("text.primary"); foreach (Rect2 at in places) DrawRect(at.Grow(-LayoutChangeLayer.Edge / 2), ink, false, LayoutChangeLayer.Edge); }
    }
}
