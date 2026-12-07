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
}
