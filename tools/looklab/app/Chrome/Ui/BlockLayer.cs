using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.21 (C8): the block map over one view. An outlined block is ADR-D01.77's placeholder, a plain rectangle round
// its members' places with the role's square at its corner; a block the view does not outline is that square alone, on
// one member. The art line replaces the drawings. The core's outline channel has no free entry (ShellStyle), so no
// sticker is outlined: that is a core interface change under PHS.52 (ADR-D03, section 9), and it is not built here.
// C22 adds the block's state marks beside that square, where a host asks for them. The layer takes no input and
// changes nothing.
public sealed partial class BlockLayer : Control
{
    private readonly Func<TokenSet> tokens; private readonly Func<IReadOnlyList<BlockMark>> marks;
    private string drawn = "";

    public BlockLayer(Func<TokenSet> tokens, Func<IReadOnlyList<BlockMark>> marks)
    {
        this.tokens = tokens; this.marks = marks; Name = "BlockLayer"; MouseFilter = MouseFilterEnum.Ignore;
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
    }

    // The marks the layer draws now.
    public IReadOnlyList<BlockMark> Marks() => marks();

    // ADR-D03 C22 (ADR-D03.23; ADR-D01.69): a host sets this, and each block the layer draws then carries its state
    // marks beside its role's square, along the outline's top edge or beside the anchor: attained, protected and
    // selected, each ADR-D01.77's placeholder and each only while the host says the block is in that state. Null, the
    // layer draws outlines and anchors only.
    public Func<string, BlockState>? States { get; set; }

    // The state marks the layer draws now: the block, the mark's role and its centre in the layer.
    public IReadOnlyList<(string Block, string Role, Vector2 At)> StateMarks()
    {
        var beside = new List<(string Block, string Role, Vector2 At)>();
        if (States is not { } states) return beside;
        TokenSet t = tokens(); IReadOnlyList<BlockMark> all = Marks();
        float pad = GripMarks.Radius(t) + 4, step = GripMarks.Radius(t) * 2 + 3;
        void Beside(string block, Vector2 square)
        {
            int place = 1;
            foreach (string role in BlockStates.Roles(states(block))) beside.Add((block, role, square + new Vector2(step * place++, 0)));
        }
        foreach (BlockBox box in BlockPlaces.Boxes(all)) Beside(box.Block, new Vector2((float)box.X * Size.X - pad, (float)box.Y * Size.Y - pad));
        foreach (BlockMark mark in all.Where(m => !m.Outlined)) Beside(mark.Block, new Vector2((float)mark.X * Size.X, (float)mark.Y * Size.Y));
        return beside;
    }

    public void Again() { if (IsInstanceValid(this)) QueueRedraw(); }

    // The camera turns and the solver edits a block without a signal to this layer: the marks are placed again each
    // frame and drawn again when one has changed or moved by half a pixel.
    private string Placed() => string.Join(";", Marks().Select(mark =>
        $"{mark.Block}:{mark.Piece}:{(mark.Outlined ? 1 : 0)}:{(States is { } states ? (int)states(mark.Block) : 0)}:{Mathf.Round((float)mark.X * Size.X * 2)},{Mathf.Round((float)mark.Y * Size.Y * 2)}"));
    public override void _Process(double delta) { if (IsVisibleInTree() && Placed() != drawn) QueueRedraw(); }

    public override void _Draw()
    {
        drawn = Placed();
        TokenSet t = tokens(); IReadOnlyList<BlockMark> all = Marks();
        float pad = GripMarks.Radius(t) + 4;
        foreach (BlockBox box in BlockPlaces.Boxes(all))
        {
            var region = new Rect2((float)box.X * Size.X - pad, (float)box.Y * Size.Y - pad, (float)box.Width * Size.X + pad * 2, (float)box.Height * Size.Y + pad * 2);
            InstrumentGlyphs.Outline(this, region, BlockPlaces.Role(box.Kind), t);
        }
        foreach (BlockMark mark in all.Where(m => !m.Outlined))
            InstrumentGlyphs.Anchor(this, new Vector2((float)mark.X * Size.X, (float)mark.Y * Size.Y), BlockPlaces.Role(mark.Kind), t);
        // C22: the state marks, through the drawing call every placeholder glyph uses.
        foreach ((_, string role, Vector2 at) in StateMarks()) InstrumentGlyphs.Draw(this, at, role, t);
    }
}
