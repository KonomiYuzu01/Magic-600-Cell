using System;
using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

// K2: draws a solver's own tool's "puzzle" marks over Global and Local beneath Target, buffers, Wanted and found place.
// Takes left.patch's slot-index screen lookup and dark-ground dashed line style, with four colour-independent forms
// (piece: ring; place: brackets; stop: small diamond; end: double ring), midpoint arrows, labels, and out-of-sight line.
internal sealed class PuzzleMarksOverlay
{
    private readonly PuzzleMarks _model = new();
    private PuzzleMarksLayer? _layer;
    private int[]? _head, _next;
    private string? _line;

    public bool Hidden => _model.Hidden;
    public void ToggleHidden() => _model.ToggleHidden();

    public void Attach(AdapterSeat seat)
    {
        var layer = _layer = new PuzzleMarksLayer(() => seat.Frame.Tokens);
        seat.Frame.Overlays.AddChild(layer); seat.Frame.Overlays.MoveChild(layer, 0);
        seat.Feed.Received += _model.Take; seat.Feed.Closed += _model.Close;
        seat.Frame.Rebuilt += Redraw; seat.Frame.Recoloured += Redraw;
        if (seat.Feed.Last is { } last) _model.Take(last);
    }

    public void Detach(AdapterSeat? seat)
    {
        if (seat is not null)
        {
            seat.Feed.Received -= _model.Take; seat.Feed.Closed -= _model.Close;
            seat.Frame.Rebuilt -= Redraw; seat.Frame.Recoloured -= Redraw;
            ViewLine.Set(seat.Frame.Global, "PuzzleMarksLine", null, null, seat.Frame.Tokens.C("text.dim"));
        }
        _model.Close(); (_layer, _line) = (null, null);
    }

    private void Redraw() { _line = null; _layer?.QueueRedraw(); }

    public void Step(AdapterSeat seat, OwnView view, ulong adopted)
    {
        if (_layer is not { } layer || !GodotObject.IsInstanceValid(layer)) return;
        _model.Sync(view, seat.Feed.Last?.Moment, adopted);
        if (!_model.Active || ShellAdapters.Strip.Places() is not { } tables)
        { if (layer.HasMarks) layer.Put([], []); SetLine(seat, null); return; }
        if (layer.GetIndex() != 0) seat.Frame.Overlays.MoveChild(layer, 0);
        var (views, panes) = seat.Panes(tables.Core);
        var hover = D02.ShellPick.HoverAtPointer is { } h && h.Revision == adopted ? h : null;
        int? hoverPiece = hover is not null ? (int)hover.Piece : null;
        int? hoverPlace = hover?.Slot is { } s ? tables.Position((int)s) : null;
        if (!_model.Project(views, panes.Count, (p, pos) => Spot(tables, panes[p], pos), view.Focus, hoverPlace, hoverPiece)) return;
        layer.Put(_model.Marks, _model.Edges); SetLine(seat, _model.Line);
    }

    private void SetLine(AdapterSeat seat, string? text) { if (text != _line) ViewLine.Set(seat.Frame.Global, "PuzzleMarksLine", _line = text, text, seat.Frame.Tokens.C("text.dim")); }

    private (double X, double Y)? Spot(StripPlaces tables, D02.ShellGrip.GripPane pane, int position)
    {
        if (_head is null)
        {
            (_head, _next) = (new int[CorePlaces.Pieces], new int[CorePlaces.Slots]); Array.Fill(_head, -1);
            for (var slot = CorePlaces.Slots - 1; slot >= 0; slot--) if (tables.Position(slot) is { } pos) (_next[slot], _head[pos]) = (_head[pos], slot);
        }
        for (var slot = _head[position]; slot >= 0; slot = _next![slot])
            if (tables.Core.Place(slot, pane.View) is { } at) return (pane.Rect.Position.X + at.X * pane.Rect.Size.X, pane.Rect.Position.Y + at.Y * pane.Rect.Size.Y);
        return null;
    }
}

internal sealed partial class PuzzleMarksLayer : Control
{
    private readonly Func<TokenSet> _tokens;
    private IReadOnlyList<PlacedPuzzleMark> _marks = [];
    private IReadOnlyList<PlacedPuzzleEdge> _edges = [];

    public bool HasMarks => _marks.Count > 0 || _edges.Count > 0;
    public PuzzleMarksLayer(Func<TokenSet> tokens) { (_tokens, Name, MouseFilter) = (tokens, "PuzzleMarks", MouseFilterEnum.Ignore); SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
    public void Put(IReadOnlyList<PlacedPuzzleMark> marks, IReadOnlyList<PlacedPuzzleEdge> edges) { (_marks, _edges) = (marks, edges); QueueRedraw(); }

    public override void _Draw()
    {
        if (_marks.Count == 0 && _edges.Count == 0) return;
        TokenSet t = _tokens(); float r = t.Px("icon.small") * .72f;
        Color ground = t.C("window.background", .7f), stroke = t.C("script.frame"), strong = t.C("accent.strong");
        Color edgeCol = t.C("accent.base"), dim = t.C("text.dim"), text = t.C("text.primary");
        Font font = GetThemeFont("font", "MicroLabel"); int fontSize = GetThemeFontSize("font_size", "MicroLabel");

        foreach (var e in _edges)
        {
            Vector2 from = new((float)e.FromX, (float)e.FromY), to = new((float)e.ToX, (float)e.ToY), delta = to - from;
            float len = delta.Length(); if (len < 1f) continue;
            Color fg = e.Stressed ? strong : edgeCol; float w = e.Stressed ? 2.4f : 1.5f;
            DrawDashedLine(from, to, ground, w + 2.2f, 5, true); DrawDashedLine(from, to, fg, w, 5, true);
            if (len > 8f)
            {
                Vector2 mid = (from + to) * .5f, dir = delta / len, perp = new(-dir.Y, dir.X);
                float a = e.Stressed ? 6f : 4.5f, b = e.Stressed ? 4.2f : 3.2f;
                Vector2[] arrow = [mid - dir * a + perp * b, mid + dir * a, mid - dir * a - perp * b];
                DrawPolyline(arrow, ground, w + 2.2f, true); DrawPolyline(arrow, fg, w, true);
            }
        }
        foreach (var m in _marks)
        {
            Vector2 at = new((float)m.X, (float)m.Y); float d = m.Stressed ? r * 1.2f : r, gw = m.Stressed ? 5.2f : 4f, fw = m.Stressed ? 2.8f : 1.8f;
            Color fg = m.Stressed ? strong : m.Status is not (null or "admissible") ? dim : stroke;
            switch (m.Kind)
            {
                case "piece": DrawArc(at, d, 0, Mathf.Tau, 28, ground, gw, true); DrawArc(at, d, 0, Mathf.Tau, 28, fg, fw, true); break;
                case "place":
                    float b = d * .95f, h = d * .42f;
                    Vector2[] l = [at + new Vector2(-b + h, -b), at + new Vector2(-b, -b), at + new Vector2(-b, b), at + new Vector2(-b + h, b)];
                    Vector2[] ri = [at + new Vector2(b - h, -b), at + new Vector2(b, -b), at + new Vector2(b, b), at + new Vector2(b - h, b)];
                    DrawPolyline(l, ground, gw, true); DrawPolyline(ri, ground, gw, true); DrawPolyline(l, fg, fw, true); DrawPolyline(ri, fg, fw, true); break;
                case "stop":
                    float s = d * .58f; Vector2[] dia = [at + new Vector2(0, -s), at + new Vector2(s, 0), at + new Vector2(0, s), at + new Vector2(-s, 0), at + new Vector2(0, -s)];
                    DrawPolyline(dia, ground, gw, true); DrawPolyline(dia, fg, fw, true); break;
                case "end":
                    DrawArc(at, d * .58f, 0, Mathf.Tau, 24, ground, gw, true); DrawArc(at, d * .95f, 0, Mathf.Tau, 28, ground, gw, true);
                    DrawArc(at, d * .58f, 0, Mathf.Tau, 24, fg, fw, true); DrawArc(at, d * .95f, 0, Mathf.Tau, 28, fg, fw, true); break;
            }
            if (m.ShowLabel && !string.IsNullOrEmpty(m.Label))
            {
                Vector2 pos = at + new Vector2(d + 5f, fontSize * .35f);
                DrawStringOutline(font, pos, m.Label, HorizontalAlignment.Left, -1, fontSize, 3, ground);
                DrawString(font, pos, m.Label, HorizontalAlignment.Left, -1, fontSize, m.Stressed ? strong : text);
            }
        }
    }
}
