using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// ADR-D03 C16 (ADR-D03's section 9, item 4; D02-18): the core drops the per-piece style at each adoption, so the shell
// sends the words again for each revision a frame draws. The host sets the adopted revision's words at once; it holds
// the words of a revision that is handed out but not adopted yet and sets them with its adoption; it refuses an older
// revision's. This is the rule of what one step of the shell sends, apart from the host.
public static class StyleSends
{
    // Whether a step sends the words for the adopted revision (they changed, or that revision has none of them yet)
    // and for the revision that is handed out but not adopted yet (`pending`, 0 for none). The second is what lets
    // that revision's first frame draw them: without it the frame that adopts a revision draws no style word, and
    // the words come one frame late. A held send is tried once for each pending revision and each change.
    public static (bool Adopted, bool Held) Plan(ulong adopted, ulong pending, ulong sentAdopted, ulong sentHeld, bool changed) =>
        (changed || adopted != sentAdopted, pending != 0 && (changed || pending != sentHeld));

    // The outline words that follow a piece and not a state: the selection's and the hover's palette entries, and
    // the error overlay's bit (the host's StyleError).
    public const byte Selected = 1, Hovered = 2, Error = 0x10;

    // Draws those words over what the caller drew before: the hover's, then the selection's, then the error bit on
    // each piece the error overlay names. A piece outside the outline is passed over.
    public static void Marks(byte[] outline, int? hovered, int? selected, IEnumerable<int> errors)
    {
        if (hovered is int hover && hover >= 0 && hover < outline.Length) outline[hover] = Hovered;
        if (selected is int pick && pick >= 0 && pick < outline.Length) outline[pick] = Selected;
        foreach (int piece in errors)
            if (piece >= 0 && piece < outline.Length) outline[piece] |= Error;
    }

    // The bytes of a held send: those words alone, over an empty outline, packed as the view styles in force read
    // the outline byte. `height` says that a fill height is sent, which packs the outline in the height mode's
    // form. Nothing of a bound state is here: the state of a revision that is not adopted yet is not known.
    public static byte[] Held(int pieces, int? hovered, int? selected, IEnumerable<int> errors, bool height)
    {
        var outline = new byte[pieces];
        Marks(outline, hovered, selected, errors);
        if (height)
            for (int piece = 0; piece < pieces; piece++)
                outline[piece] = JumbleStyle.Encode(outline[piece], 0, true, OverlayInk.None, false, false).Outline;
        return outline;
    }

    // K2 P5: the fill of a held send, or null for none: what the solve's filter leaves out in both views. The filter's bytes are
    // of the pieces too, so they go ahead with the outline. Without them the first frame of each twist showed every piece.
    public static byte[]? HeldFill(bool[]? outside, bool height)
    {
        if (outside == null) return null;
        var fill = new byte[outside.Length];
        for (int piece = 0; piece < fill.Length; piece++)
            fill[piece] = JumbleStyle.Encode(0, 0, height, OverlayInk.None, outside[piece], outside[piece]).Fill;
        return fill;
    }
}

// The held send's record: the revision the last one was made for (0 before any) and the host's answer to it. A send
// counts as tried whatever the host answers, so Plan asks for no second one for that revision until something
// changes; a refusal leaves the adopted-only send.
public sealed class HeldSend
{
    public ulong For { get; private set; }
    public int Code { get; private set; }

    public void Send(ulong pending, byte[] outline, Func<ulong, byte[], int> send)
    {
        For = pending;
        Code = send(pending, outline);
    }
}

// K2 P5: the fill's record beside it. The host keeps the last fill of a revision that is handed out and sets it with that
// revision's adoption, so a fill whose filter goes before then (two quick undos) is taken back with an empty send.
public sealed class HeldFillSend
{
    private ulong _for; // the revision whose fill the host keeps, 0 for none

    // `send` answers whether the host took it. True while a fill of `pending` may stand there: the frame that adopts it
    // must then send its own fill or clear this one.
    public bool Send(ulong pending, byte[]? fill, Func<ulong, byte[]?, bool> send)
    {
        if (fill == null && _for != pending) return false;
        if (send(pending, fill)) _for = fill == null ? 0 : pending;
        return _for == pending;
    }
}
