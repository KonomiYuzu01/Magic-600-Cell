using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// What a solver can do in place of what this build does not answer (K2; owner, 23 December 2026: a reason says why, and what to
// do instead). Every row of the command table that nothing answers in the solver's start stands here once, and every panel and
// pane that is empty there. The rows that only a sample carries out (SampleRows) stand here too. Words in quotation marks are the label of a row that is answered. No sentence names a target, a
// piece or a macro to choose. A row leaves this list with the package that answers it; K2InsteadTests holds the two together.
public static class Instead
{
    // Another control does it: the sentence is the way there.
    private static readonly IReadOnlyDictionary<string, string> Elsewhere = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["session.report"] = "use \"Read recorded completion\"",
        ["session.scramble"] = "choose Mixed in \"New solve\"",
        ["jumble.scramble"] = "choose Mixed in \"New solve\"",
        ["session.branch.select"] = "mark the place with \"Save checkpoint\"; \"Restore checkpoint\" goes back to it from any branch",
        ["solve.open"] = "use \"Resume\"",
        ["file.session.backup"] = "use \"Export C600 or MPUlt log\": the file holds the whole solve",
        ["file.proof.export"] = "use \"Export C600 or MPUlt log\" and choose the 0.4 proof log",
        ["jumble.checkpoint.check"] = "\"Restore checkpoint\" checks the state itself",
        ["operation.execute"] = "use \"Preview\", then Commit on its bar",
        ["jumble.word.commit"] = "use \"Preview\", then Commit on its bar",
        ["operation.new"] = "empty the phases on the draft line",
        ["operation.reuse"] = "save the turns as a macro in the History panel",
        ["twist.apply"] = "turn with the keys, or type turns with \"Edit phase twists\"",
        ["operation.phase.append_twist"] = "set \"Draft or Direct\" to Draft and turn with the keys, or use \"Edit phase twists\"",
        ["view.forecast.select"] = "use \"Preview\", then \"Scrub identified preview\"",
        ["view.cycle.mode"] = "use \"Preview\", then \"Scrub identified preview\"",
        ["view.effect.scope"] = "use \"Check full effect\"",
        ["view.findings"] = "use \"Check full effect\"",
        ["view.reason"] = "\"Check full effect\" gives its reason on the draft line",
        ["view.recommendations"] = "the choice is yours; \"Setup search\" looks for what you name",
        ["view.journal.delta"] = "choose the entry in the History panel, then \"Open a view\"",
        ["view.entry_slots"] = "open the orbit on the rail: it lists what is left",
        ["view.residuals"] = "open the orbit on the rail: it lists what is left",
        ["buffer.analyse"] = "open the orbit on the rail: Buffer A and Buffer B stand there",
        ["target.next.activate"] = "use \"Set Target\"",
        ["object.actions"] = "use \"Open context menu\"",
        ["object.copy"] = "\"Follow piece\" names the piece, its cell and its slot",
        ["view.names"] = "\"Follow piece\" names the piece, its cell and its slot",
        ["structure.find"] = "\"Locate named object\" finds a piece or a place by its name",
        ["structure.select"] = "select a sticker: Local shows its cell",
        ["structure.filter.compose"] = "choose the parts with \"Edit focus layer\"",
        ["set.save"] = "use \"Save focus layer\"",
        ["macro.compose"] = "use \"Add selected macro to the active phase\" for each",
        ["macro.operand.set"] = "use \"Add selected macro to the active phase\" for each",
        ["macro.replace"] = "empty the phase on the draft line, then \"Add selected macro to the active phase\"",
        ["macro.filter"] = "search by name in the Library",
        ["macro.variant.create"] = "open the macro's blocks in the Library, change them and save under a new name",
        ["macro.metadata.set"] = "choose the macro in the Library: its tile is set there",
        ["type.scale.set"] = "set Display scale in the Appearance panel",
        ["history.dock.mode"] = "use \"History: show moves or layout\"",
        ["list.move"] = "the arrow keys move in a list",
        ["palette.pin"] = "press the pin on the row itself",
        ["keymap.defaults"] = "choose a shipped set with \"Key set\"",
        ["camera.rotate"] = "drag in the view; with the right button it turns in 4D",
        ["view.local.configure"] = "select a sticker: Local shows its cell",
        ["jumble.survey"] = "the cap map shows which caps can turn",
        ["jumble.observe"] = "the cap map and the two views show the facts",
        ["jumble.twist.append"] = "use \"Name a cap\", then turn with the keys",
        ["jumble.release.check"] = Try,
        ["jumble.certificate.inspect"] = Try,
        ["jumble.straddlers"] = "try the turn: its check in Local names the pieces in the way",
    };

    private const string Try = "try the turn: its check opens in Local";

    // Nothing does it in this build: what comes nearest.
    private static readonly IReadOnlyDictionary<string, string> Waits = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["target.next.set"] = "keep the piece on a card with \"Follow piece\"",
        ["target.next.clear"] = "let a followed piece go with \"Unpin card\"",
        ["target.frame.set"] = "\"Set Target\" takes a piece to its home",
        ["intent.set"] = "note it with \"Write the record's words\"",
        ["reference.set"] = "keep a word with \"Save as macro\"",
        ["block.add_current"] = Lock,
        ["block.add_home"] = Lock,
        ["block.reference.set"] = Lock,
        ["block.remove"] = "\"Unlock orbit\" frees the whole orbit",
        ["protection.position.protect"] = Lock,
        ["protection.position.release"] = "\"Unlock orbit\" frees the whole orbit",
        ["worksheet.save"] = "keep the turns with \"Save as macro\"",
        ["worksheet.load"] = "bring kept turns back with \"Add selected macro to the active phase\"",
        ["worksheet.compare"] = LibraryShows,
        ["macro.compare"] = LibraryShows,
        ["macro.library.check"] = Alone,
        ["macro.reference.check"] = Alone,
        ["endgame.configure"] = "build it as a macro of your own",
        ["endgame.choices"] = "build it as a macro of your own",
        ["endgame.check"] = "put the turns in the draft and use \"Check full effect\"",
        ["file.certificate.export"] = "\"Save the record as a file\" keeps what the solve recorded",
        ["file.keymap.export"] = Keys,
        ["file.keymap.check"] = Keys,
        ["keymap.edit"] = Keys,
        ["keymap.save"] = Keys,
        ["keymap.name"] = Keys,
        ["grip.rebind"] = Keys,
        ["keyboard.toggle"] = "\"Read contextual help\" with keys shows the key map",
        ["radial.edit"] = "\"Find command\" reaches every row",
        ["palette.alias"] = "pin the row to keep it on top",
        ["twist.inverse.toggle"] = "hold Shift with a turn's key for its inverse",
        ["grip.anchor.set"] = Grip,
        ["grip.behavior.set"] = Grip,
        ["grip.frames"] = Grip,
        ["grip.rotations"] = Grip,
        ["grip.members"] = "\"Preview\" shows what a turn moves",
        ["structure.compare"] = "keep a card of each piece with \"Follow piece\"",
        ["structure.adjacency"] = Cell,
        ["structure.vertex"] = Cell,
        ["view.cell_views"] = Cell,
        ["object.inspect.clear"] = "select another sticker",
        ["view.cycle.select"] = "\"Scrub identified preview\" walks through the turns",
        ["view.cycle.page"] = "\"Scrub identified preview\" walks through the turns",
        ["display.frame.toggle"] = Scene,
        ["display.references.set"] = Scene,
        ["display.mode.set"] = Scene,
        ["display.adjust"] = "use \"Scale view\" for the size and \"Set scene look\" for the light",
        ["display.adaptive.toggle"] = Motion,
        ["motion.preset.set"] = Motion,
        ["work.fullscreen.toggle"] = "use \"Maximise the pair\"",
        ["work.surface.show"] = Surface,
        ["work.surface.close"] = Surface,
        ["panel.mount"] = Slot,
        ["panel.unmount"] = Slot,
        ["jumble.covers"] = Try,
        ["jumble.nu"] = "\"Focus: one alignment domain\" shows the pieces of a domain",
        ["jumble.correction.lookup"] = Try,
        ["jumble.corrections.check"] = Try,
        // The rows of the ADR round whose engine half is here before the window's: each line goes with its package (P3, P5, P6, P9, P12).
        ["solve.goal.begin"] = Place, ["solve.goal.name"] = Place, ["solve.goal.end"] = Place,
        ["solve.plan.set"] = Orbit, ["solve.plan.take"] = Orbit,
        ["session.branch.open"] = Branch, ["session.branch.take"] = Branch, ["session.branch.name"] = Branch, ["session.branch.drop"] = Branch,
        ["protection.layer.save"] = Lock, ["protection.layer.switch"] = Lock, ["protection.layer.remove"] = Lock,
        ["macro.socket.set"] = "open the macro's blocks in the Library, change them and save under a new name",
        ["recording.stretch.set"] = "\"Save the record as a file\" keeps what the solve recorded",
        ["research.claim.make"] = Run, ["research.claim.edit"] = Run,
        ["file.box.set"] = "open the file with \"Open document\"", ["file.log.summary"] = "open the log with \"Open document\"",
    };

    // Rows that are no part of the table: only a sample carries them out, or nothing does.
    private static readonly IReadOnlyDictionary<string, string> Samples = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["file.layout.export"] = Layout, ["file.layout.check"] = Layout, ["file.layout.apply"] = Layout, ["file.log.layout"] = Layout,
        ["file.log.compare"] = "open both logs with \"Open document\"",
        ["script.bar"] = "\"Find command\" reaches every row", ["status.sample.show"] = "the views show the stickers of the open solve",
        ["target.block.next"] = "name each position with \"Set Target\"", ["orbit.jump"] = "use \"Switch working orbit\"",
        [ArmedJump.Row] = "use \"Switch working orbit\"",
        [LocalPlans.DefaultRow] = Cell, [FreeViews.ReturnRow] = "use \"Close a view\"",
        [ResearchRows.RunView] = "\"Read research record\" shows what the run recorded", [ResearchRows.Trace] = "\"Run independent check\" checks the whole record",
        ["jumble.focus.straddlers"] = Try, ["jumble.corrections.mark"] = Try, ["jumble.seat.hold"] = "use \"Name a cap\", then turn with the keys",
    };

    private const string Place = "mark the place with \"Save checkpoint\"", Orbit = "choose the next orbit with \"Switch working orbit\"", Run = "\"Read research record\" shows what the run recorded",
        Branch = "mark the place with \"Save checkpoint\"; \"Restore checkpoint\" goes back to it from any branch";
    private const string Layout = "arrange the panes and keep them with \"Write workspace record\"", Lock = "\"Lock orbit\" protects the whole orbit", LibraryShows = "the Library shows the effect of each macro", Alone = "preview the macro alone from the Library",
        Script = "take turns out with \"Copy history entries as script\"", Keys = "choose a set with \"Key set\"", Grip = "turn with the keys", Cell = "select a sticker: Local shows its cell",
        Scene = "use \"Set scene look\"", Motion = "use \"Set reduced motion\"", Surface = "each one is a pane of this window", Slot = "a program's panel opens in Script panel 1";

    // The panels and panes of the window that nothing fills, by their ids there.
    private static readonly IReadOnlyDictionary<string, string> Empty = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["scripts"] = "open a script with \"Open document\"", ["inspector"] = "keep a piece on a card with \"Follow piece\"", ["tune"] = "change the number in the script's text",
        ["slot.2"] = Slot, ["canvas"] = Slot, ["scriptview"] = Slot, ["greybox"] = "the puzzle stands in Global and Local",
    };

    public static IEnumerable<string> Rows => Elsewhere.Keys.Concat(Waits.Keys);
    public static IEnumerable<string> OfSamples => Samples.Keys;
    public static IEnumerable<string> Places => Empty.Keys;

    // The sentence of a row, and of an empty panel or pane.
    public static string Of(string row) => Elsewhere.TryGetValue(row, out string? way) ? way : With(Waits.GetValueOrDefault(row) ?? Samples.GetValueOrDefault(row));
    public static string At(string place) => With(Empty.GetValueOrDefault(place));

    // The reason that a row's own code gave, or the row's sentence where that says no more than that the build has it not.
    public static string? Told(string row, string? reason) => reason == RowWords.NotBuilt ? Of(row) : reason;

    private static string With(string? way) => way == null ? RowWords.NotBuilt : RowWords.NotBuilt + "; " + way;
}
