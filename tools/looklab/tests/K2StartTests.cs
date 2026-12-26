using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell.D02;

// K2, one start: the solver's two starts show the surfaces on the live solve. What a sample alone can answer is in no list,
// menu or key there, and no line says that it is awaited. The starts and the uses of the switch are in
// renderer/shell/start-surfaces.json, which tests/test_k2_start.py reads against the launcher and the sources.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StartTests() => new (string, Action)[]
    {
        ("K2StartWhichStartHasTheSurfaces", K2StartWhichStartHasTheSurfaces),
        ("K2StartTheRowsOfASampleAreRows", K2StartTheRowsOfASampleAreRows),
        ("K2StartNoKeyAndNoMenuOffersARowOfASample", K2StartNoKeyAndNoMenuOffersARowOfASample),
        ("K2StartTheListLeavesOutWhatNobodyAnswers", K2StartTheListLeavesOutWhatNobodyAnswers),
        ("K2StartNoLineAwaitsASample", K2StartNoLineAwaitsASample),
        ("K2StartTheHostShowsNoFactItHasNotGot", K2StartTheHostShowsNoFactItHasNotGot),
        ("K2StartAFollowedPieceNeverShowsThePlaceItLeft", K2StartAFollowedPieceNeverShowsThePlaceItLeft),
    };

    // Never: a measured run or sample mode gains a surface, or a solve is taken for a watched start.
    private static void K2StartWhichStartHasTheSurfaces()
    {
        using JsonDocument table = JsonDocument.Parse(Repo("renderer/shell/start-surfaces.json"));
        int solver = 0;
        foreach (JsonElement start in table.RootElement.GetProperty("starts").EnumerateArray())
        {
            JsonElement given = start.GetProperty("variables"); string name = start.GetProperty("start").GetString()!;
            ShellStart rule = ShellStart.Of(asked => given.TryGetProperty(asked, out JsonElement value) ? value.GetString() : null);
            Equal(rule, new ShellStart(start.GetProperty("watched").GetBoolean(), start.GetProperty("solving").GetBoolean()), name);
            Equal(rule.Surfaces, rule.Watched || rule.Solving, name);
            if (rule.Solving) solver++;
        }
        Equal(solver, 2, "the solver has two starts");
        // Every combination: never both, and nothing measured or sampled is the solver's.
        string[] names = { "M600_D02", "M600_CHROME", "M600_MEASURED", "M600_SAMPLE" };
        for (int set = 0; set < 1 << names.Length; set++)
        {
            bool On(string name) => (set >> Array.IndexOf(names, name) & 1) != 0;
            ShellStart rule = ShellStart.Of(name => On(name) ? "1" : null);
            Equal(rule.Watched, On("M600_D02"), $"set {set}");
            Equal(rule.Solving, On("M600_CHROME") && !On("M600_D02") && !On("M600_MEASURED") && !On("M600_SAMPLE"), $"set {set}");
        }
        Equal(ShellStart.Of(_ => "0"), new ShellStart(false, false), "only 1 switches");
    }

    private static readonly string[] K2StartSampleRows =
    {
        "block.add_current", "block.remove", "card.pin", "card.reference.clear", "card.reference.set", "file.layout.apply", "file.layout.check", "file.layout.export", "file.log.compare",
        "file.log.layout", "jumble.capmap.threshold.clear", "jumble.capmap.threshold.set", "jumble.corrections.check", "jumble.corrections.mark", "jumble.focus.domain", "jumble.focus.height",
        "jumble.focus.straddlers", "jumble.repair.focus", "jumble.repair.stage", "jumble.seat.hold", "jumble.tint.mode", "orbit.jump", "protection.orbit.set", "protection.orbit.unlock",
        "protection.position.protect", "protection.position.release", "radial.edit", "script.bar", "setup.row.use", "setup.search", "status.sample.show", "target.block.next", "twist.radial",
        "view.committed", "view.local.plan.default", "view.preset.jumble_entry",
    };

    private static void K2StartTheRowsOfASampleAreRows()
    {
        CommandRegistry registry = K2KeysRegistry();
        // Each of them is a row, and no other row of the program is in the table.
        Sequence(registry.Order.Where(SampleRows.Has).OrderBy(id => id, StringComparer.Ordinal), K2StartSampleRows, "the rows of a sample");
        // What works on a live solve stays.
        foreach (string live in new[] { "card.track", "card.unpin", "jumble.cap.name", "jumble.cap.unname", "jumble.slice.split", "jumble.slice.shell", "view.mode.raw", "view.preset.global.hopf_rings",
            "protection.pick.set", "target.current.set", "work.layout.set", "learn.card.open", "layout.focus.toggle" })
            Check(registry.Commands.ContainsKey(live) && !SampleRows.Has(live), live);
    }

    // Never: a visible control in the solver's start does nothing.
    private static void K2StartNoKeyAndNoMenuOffersARowOfASample()
    {
        CommandRegistry registry = K2KeysRegistry(); Keymap all = K2Keys(registry), keys = all.Without(SampleRows.Has);
        Check(all.Bindings.Any(b => SampleRows.Has(b.Command)), "the overlay binds none of them, so this test proves nothing");
        Check(!keys.Bindings.Any(b => SampleRows.Has(b.Command)) && !keys.Radials.Values.Any(menu => menu.Entries.Any(e => SampleRows.Has(e.Command))), "a key or a radial menu offers a row of a sample");
        Sequence(keys.Bindings, all.Bindings.Where(b => !SampleRows.Has(b.Command)), "another key went");
        Sequence(keys.Radials.Keys, all.Radials.Keys, "a menu went");
        // A menu that keeps fewer than two entries goes, and its key with it.
        string view = all.Radials["radial.view"].Entries[0].Command;
        Keymap bare = all.Without(id => all.Radials["radial.view"].Entries.Any(e => e.Command == id) && id != view);
        Check(!bare.Radials.ContainsKey("radial.view") && !bare.Bindings.Any(b => b.Command == "radial.view"), "an empty menu stays");
        ContextMenuSet whole = ContextMenuSet.Parse(Read("data/design/context-menus.json"), registry), left = ContextMenuSet.Parse(Read("data/design/context-menus.json"), registry, SampleRows.Has);
        Sequence(left.Pick.Menu.Entries.Select(e => e.Command), new[] { "target.current.set", "card.track", "jumble.cap.name", "explore.set", "command.find", "help.open" });
        Equal(left.Pick.SeparatorBefore, 3); Equal(whole.Pick.SeparatorBefore, 4); Sequence(left.View.Menu.Entries, whole.View.Menu.Entries);
    }

    private static void K2StartTheListLeavesOutWhatNobodyAnswers()
    {
        const string notHere = "not in this build yet";
        CommandRegistry registry = K2KeysRegistry(); Keymap keys = K2Keys(registry).Without(SampleRows.Has);
        string? Why(string command, string? argument) => SampleRows.Has(command) || command == "history.copy" ? notHere : command == "layout.redo" ? "nothing to redo" : null;
        var palette = new PaletteModel(registry, keys, Why);
        Check(palette.All("").Any(row => row.Command == "history.copy"), "the list as it was");
        var drafts = new HashSet<string>(StringComparer.Ordinal) { "history.copy", "status.sample.show", "layout.redo" };
        palette.Leaves = row => drafts.Contains(row.Command) && row.Unavailable == notHere;
        string[] listed = palette.All("").Select(row => row.Command).ToArray();
        Check(!listed.Contains("history.copy") && !listed.Contains("status.sample.show"), "a draft row that nobody answers is offered");
        Check(listed.Contains("layout.redo") && listed.Contains("card.track") && listed.Contains("script.bar"), "a row went that has a reason of its own or is not a draft");
        Equal(palette.All("history.copy").Count, 0); Equal(palette.Typed("history.copy", null)?.Unavailable, notHere, "typed whole it says why");
    }

    // Never: a panel names a fact of a sample as one that will come.
    private static void K2StartNoLineAwaitsASample()
    {
        var piece = new PieceInspection(4021, 17, 117, true, null) { Awaits = false };
        Equal(piece.Line, "piece 4021 · sticker 17 · cell 117"); Equal((piece with { Cell = null }).Line, "piece 4021 · sticker 17 · off lattice");
        Equal((piece with { Awaits = true }).Line, "piece 4021 · sticker 17 · cell 117 · draft · domain pending · height pending", "a watched start");
        var prompt = new CapPrompt(CapMapModel.Pending, _ => null, facts: false);
        Equal(prompt.Rows.Count, CapLayout.Caps); Equal(prompt.Rows[4].Label, "cap C5"); prompt.Type("C15"); Equal(prompt.Rows[0].Label, "cap C15");
        Check(!prompt.Rows.Any(row => row.Label.Contains("pending", StringComparison.Ordinal)), "a cap's class is awaited");
        var local = new LocalAccordion(LocalAccordion.Live);
        Sequence(local.Sections, new[] { "twist_check" }); local.SetCount("repair_list", 0); local.Toggle("twist_check"); Equal(local.Open, "twist_check");
        Sequence(new LocalAccordion().Sections, JumbleChrome.LocalSections, "a watched start's sections");
        using JsonDocument words = JsonDocument.Parse(Read("data/design/jumble-words.json"));
        string empty = words.RootElement.GetProperty("sentences").EnumerateArray().First(s => s.GetProperty("id").GetString() == "local.empty").GetProperty("template").GetString()!;
        Equal(CapNaming.WithoutMap(CapNaming.Ask(empty)), "Name a cap: F1 › jumble.cap.name C###");
    }

    // A followed piece's place is the one that it was picked at. After a turn the card asks for another pick; it never shows the
    // cell that the piece has left.
    private static void K2StartAFollowedPieceNeverShowsThePlaceItLeft()
    {
        string Shown(bool now, int? cell, uint? slot) => string.Join("|", PinnedCards.Followed(77, now, cell, slot).Select(field => field.Label + "=" + field.Value));
        Equal(Shown(true, 57, 24700), "Piece=77|Cell=C58|Slot=24700"); Equal(Shown(false, 57, 24700), "Piece=77|Cell=pick it again|Slot=pick it again");
        Equal(Shown(false, null, null), "Piece=77|Cell=pick it again|Slot=pick it again"); Equal(Shown(true, null, null), "Piece=77|Cell=off the lattice|Slot=off the lattice");
        string cards = Repo(K2P4Shell + "D02/ShellCards.cs");
        K2P4InOrder(cards, "a new revision leaves the old place on the card", "refresh |= ShellJumble.Solving && revision != _revision && _cards.Cards.Any(c => c.Kind == PinnedCardKind.TrackedPiece);", "_revision = revision;", "if (refresh) _panel.Refresh();");
        Check(cards.Contains("_locations, () => (ulong)ShellJumble.Feed.State.Revision);", StringComparison.Ordinal), "the card compares the pick with another revision than the shown one");
    }

    // The host is built with Godot's controls, which the lab does not have, so what it leaves out is read from its source.
    private static void K2StartTheHostShowsNoFactItHasNotGot()
    {
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), cards = Repo(K2P4Shell + "D02/ShellCards.cs"), filters = Repo(K2P4Shell + "ShellAdapters.Filters.cs");
        Check(chrome.Contains("sentences[\"totals.above\"], facts: ShellJumble.Watched);", StringComparison.Ordinal), "the solver's host is given a sample's facts");
        string shown = host.Split("        if (facts)\n        {\n")[1].Split("        }\n")[0];
        Equal(host.Split("frame.AddDockPanel(").Length - 1, 4, "the host's panels"); Equal(shown.Split("frame.AddDockPanel(").Length - 1, 4, "a panel is shown without its facts");
        foreach (string gate in new[] { "if (facts) Surface.AddChild(new RepairStageBar(", "Local = new LocalAccordion(facts ? null : LocalAccordion.Live);", "new CapPrompt(() => map, Refusal, facts)",
            "CapReadout? readout = Facts && cap is int c", "totals, totalsMarked, Facts && Source.State.Mode);", "if (Facts) Entry.Follow(state);", "public void OwnLayers(bool picks = false)\n    {\n        if (!Facts) return;", "if (!Facts) Named();",
            "CapThreshold.OnGlobalBorder(frame.Model.Docks[DockSide.Bottom].Open) && Facts);", "Carried.Contains(command) && (Facts || !SampleRows.Has(command) && !FilterRows.Contains(command));" })
            Check(host.Contains(gate, StringComparison.Ordinal), gate);
        K2P4InOrder(chrome, "the rows, the keys, the menus and the list", "ShellRows.AddDrafts(registry, folder)", "if (ShellJumble.Solving) keymap = keymap.Without(SampleRows.Has);", "Keymap shippedKeys = keymap;",
            "registry, ShellJumble.Solving ? SampleRows.Has : null)", "_ when ShellJumble.Solving && SampleRows.Has(command) => NotHere,", "if (ShellJumble.Solving) commands.Leaves = ");
        Check(chrome.Contains("if (keyMap != null && pickKeys && host.Facts)", StringComparison.Ordinal) && chrome.Contains("if (picks && host.Facts) keyMap.Host[", StringComparison.Ordinal), "the key map names a pick layer that no pick asks for");
        string pinned = Repo("tools/looklab/app/Chrome/Ui/PinnedCardsPanel.cs");
        Check(pinned.Contains("None + (caps ? PinsCap : \"\") + Follows", StringComparison.Ordinal) && pinned.Contains("if (!caps) all.TooltipText = \"Unpin every card\";", StringComparison.Ordinal), "the cards name a cap's card or a reference state that a live solve has none of");
        Check(Repo(K2P4Shell + "D02/ShellJumble.cs").Contains("else if (Solving && Host?.Refusal(cell) is { } why)", StringComparison.Ordinal), "the Target key says a cap that nothing names");
        Check(chrome.Contains("bar.ShowCheck = ShellJumble.Watched;", StringComparison.Ordinal), "the solver's bar says that a checked preview is unchecked");
        Check(chrome.Contains("if (keyMap != null && ShellJumble.Watched) keyMap.Seats = ", StringComparison.Ordinal), "the solver's key map names a seat that nobody can hold");
        Check(cards.Contains("if (ShellJumble.Solving) return PinnedCards.Followed(piece, pick?.Revision == revision(), pick?.Cell, pick?.Slot);", StringComparison.Ordinal) && cards.Contains("caps: !ShellJumble.Solving)", StringComparison.Ordinal), "a card awaits a sample's row");
        Check(filters.Contains("if (D02.ShellJumble.Host is { Facts: true, FilterEditor: { } jumble })", StringComparison.Ordinal), "the filter's dock shows the sample's editor");
    }
}
