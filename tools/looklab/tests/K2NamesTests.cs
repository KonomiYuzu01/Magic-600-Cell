using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// k2-b-names (Q3.1): short names below icon buttons until used five times, the setting and its reset, the counts in OwnSettings, what a
// line of buttons shows while the pointer is on it and where it has no room, and what counts as a use. How the real controls draw,
// move and fit is the headless lane's: k2-names (app/Live/K2NamesUi.cs).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2NamesTests() => new (string, Action)[]
    {
        (nameof(K2NamesRuleDropsAfterFiveUsesByClickOrKey), K2NamesRuleDropsAfterFiveUsesByClickOrKey),
        (nameof(K2NamesEveryIconRowHasPlainShortName), K2NamesEveryIconRowHasPlainShortName),
        (nameof(K2NamesSettingsAndBoundedCountsPersist), K2NamesSettingsAndBoundedCountsPersist),
        (nameof(K2NamesLineStandsStillUnderThePointer), K2NamesLineStandsStillUnderThePointer),
        (nameof(K2NamesLineMadeAnewKeepsItsNames), K2NamesLineMadeAnewKeepsItsNames),
        (nameof(K2NamesNarrowLineShowsIconsAlone), K2NamesNarrowLineShowsIconsAlone),
        (nameof(K2NamesOnlyAPressOfTheButtonOrItsKeyCounts), K2NamesOnlyAPressOfTheButtonOrItsKeyCounts),
        (nameof(K2NamesHostsUndoAndRedoKeysCount), K2NamesHostsUndoAndRedoKeysCount),
        (nameof(K2NamesTwoActsHaveTwoNames), K2NamesTwoActsHaveTwoNames),
        (nameof(K2NamesOrbitRailCountsASwitchAlone), K2NamesOrbitRailCountsASwitchAlone),
    };

    // 1. One rule chooses Named until a row is used five times (click or key), then Quiet;
    //    Always keeps Named, Never keeps Quiet, and Reset ("Show them again") restores Named.
    private static void K2NamesRuleDropsAfterFiveUsesByClickOrKey()
    {
        var (registry, _, _) = K2HooksData();
        var names = new ButtonNames();
        Equal(names.Mode, ButtonNameMode.UntilKnown, "default mode");
        Equal(ButtonNames.KnownAfter, 5, "threshold");
        Equal(names.StepOf("session.undo"), FaceStep.Named, "unused row starts Named");
        Equal(registry.Faces.Face("session.undo", names.StepOf("session.undo")), new RowFace("history.undo", "Undo"));

        // Four uses (clicks or keys) keep Named; fifth drops to Quiet.
        for (int i = 1; i <= 4; i++)
        {
            Check(names.Use("session.undo"), $"use {i} should increment");
            Equal(names.Count("session.undo"), i, $"count after use {i}");
            Equal(names.StepOf("session.undo"), FaceStep.Named, $"still Named after {i} uses");
        }
        Check(names.Use("session.undo"), "fifth use should increment");
        Equal(names.Count("session.undo"), 5, "count at 5");
        Equal(names.StepOf("session.undo"), FaceStep.Quiet, "Quiet after 5 uses");
        Equal(registry.Faces.Face("session.undo", names.StepOf("session.undo")), new RowFace("history.undo", null));
        // Another row is independent.
        Equal(names.StepOf("session.redo"), FaceStep.Named, "other row still Named");
        // Sixth use does not grow count beyond 5.
        Check(!names.Use("session.undo"), "sixth use should not change state");
        Equal(names.Count("session.undo"), 5, "count capped at 5");

        // Setting overrides: Always / Never / UntilKnown.
        names.SetMode("always");
        Equal(names.Mode, ButtonNameMode.Always);
        Equal(names.StepOf("session.undo"), FaceStep.Named, "Always shows learned row");
        names.SetMode("never");
        Equal(names.Mode, ButtonNameMode.Never);
        Equal(names.StepOf("session.redo"), FaceStep.Quiet, "Never hides unused row");
        names.SetMode("until");
        Equal(names.Mode, ButtonNameMode.UntilKnown);
        Equal(names.StepOf("session.undo"), FaceStep.Quiet, "UntilKnown remembers 5 uses");

        // "Show them again" resets counts to zero.
        Check(names.Reset(), "Reset clears non-zero counts");
        Equal(names.Count("session.undo"), 0, "count back to 0");
        Equal(names.StepOf("session.undo"), FaceStep.Named, "Named again after Reset");
        Check(!names.Reset(), "second Reset is a no-op");
    }

    // 2. Every icon button row (rails, pane heads, piece buttons, top bar, tools) has a plain
    //    short name (<= 12 chars), never cryptic 1-2 char stand-ins like "Cm", "I" or "~".
    private static void K2NamesEveryIconRowHasPlainShortName()
    {
        var (registry, icons, allRows) = K2HooksData();
        RowFaces faces = registry.Faces;
        faces.Validate(icons, allRows);
        string[] required =
        {
            "command.find", "help.open", "theme.select", "theme.select@preset.next",
            "workspace.reset", "work.layout.reset", "workspace.set@focus",
            "workspace.set@solve", "workspace.set@script", "workspace.set@analyse",
            "workspace.set@reference", "workspace.set@finish-", "workspace.set@gallery",
            "workspace.set@side", "workspace.set@stacked", "workspace.set@maximise", "workspace.set@restore",
            "view.close", "view.pin", "job.stop", "jumble.repair.list",
            "workspace.set@dock.library", "workspace.set@dock.scripts", "workspace.set@dock.history",
            "workspace.set@dock.inspector", "workspace.set@dock.slot.1", "workspace.set@dock.slot.2",
            "workspace.set@dock.tune", "workspace.set@dock.tuning", "workspace.set@dock.appearance",
            "workspace.set@dock.tokens", "workspace.set@dock.cards", "workspace.set@dock.problems",
            "workspace.set@dock.console", "workspace.set@dock.tasks", "workspace.set@dock.jumble.cap_map",
            "workspace.set@dock.focus_layer.editor", "workspace.set@dock.jumble.word", "workspace.set@dock.jumble.corrections",
            "target.current.set", "card.track", "card.pin", "protection.position.protect",
            "session.undo", "session.redo", "session.undo.partial", "layout.undo", "layout.redo",
            "view.preview.open", "view.preview.scrub@back", "view.preview.scrub@forward",
            "macro.save", "operation.cleanup.from_prepare", "operation.phase.edit", "operation.phase.edit@write",
            "file.macro.export", "file.macro.import",
        };
        var cryptic = new HashSet<string>(StringComparer.Ordinal) { "Cm", "I", "~", "?", "*", "x", "<", ">", "+", "-" };
        foreach (string key in required)
        {
            Check(faces.Entries.TryGetValue(key, out FaceEntry? entry), "missing face entry: " + key);
            Check(!string.IsNullOrWhiteSpace(entry!.Short), "missing short name: " + key);
            Check(entry.Short!.Length <= RowFaces.MaxShort, $"short name over {RowFaces.MaxShort}: {key}={entry.Short}");
            Check(!cryptic.Contains(entry.Short), $"cryptic short name: {key}={entry.Short}");
            Check(entry.Short.Length >= 3, $"too terse short name: {key}={entry.Short}");
        }
        // Every face entry with an icon has a plain short name.
        foreach (var (key, entry) in faces.Entries)
        {
            if (entry.Icon == null) continue;
            Check(!string.IsNullOrWhiteSpace(entry.Short) && entry.Short!.Length <= RowFaces.MaxShort, $"icon entry without short name: {key}");
            Check(!cryptic.Contains(entry.Short!), $"cryptic short name on {key}: {entry.Short}");
        }
    }

    // 3. Mode ("until" / "always" / "never") and bounded counts persist in OwnSettings (settings.json),
    //    survive restart and safe mode, reset cleanly, and reject damaged v1 data.
    private static void K2NamesSettingsAndBoundedCountsPersist()
    {
        using var folder = new TestFolder();
        Appearance look = SettingsLook();
        var own = new OwnSettings(folder.Path);
        own.Lay(look);
        Equal(look.ButtonNames.Mode, ButtonNameMode.UntilKnown, "initial mode");
        Equal(look.ButtonNames.Counts.Count, 0, "initial counts empty");
        Equal(SettingsNames(folder).Length, 0, "no file written at first start");

        // Record uses and change mode; persist and reload into a fresh Appearance.
        for (int i = 0; i < 5; i++) look.ButtonNames.Use("session.undo");
        for (int i = 0; i < 2; i++) look.ButtonNames.Use("command.find");
        look.ButtonNames.SetMode("always");
        Equal(own.Keep(look), null, "Keep writes settings.json");

        Appearance restarted = SettingsLook();
        var own2 = new OwnSettings(folder.Path);
        own2.Lay(restarted);
        Equal(own2.Line, null, "clean reload");
        Equal(restarted.ButtonNames.Mode, ButtonNameMode.Always, "mode persisted");
        Equal(restarted.ButtonNames.Count("session.undo"), 5, "undo count persisted");
        Equal(restarted.ButtonNames.Count("command.find"), 2, "find count persisted");
        Equal(restarted.Resolve().ButtonNames.StepOf("session.undo"), FaceStep.Named, "Always resolves Named");

        // Back to UntilKnown and Reset clears counts from file.
        restarted.ButtonNames.SetMode("until");
        restarted.ButtonNames.Reset();
        Equal(own2.Keep(restarted), null, "Keep after Reset");
        Appearance afterReset = SettingsLook();
        new OwnSettings(folder.Path).Lay(afterReset);
        Equal(afterReset.ButtonNames.Mode, ButtonNameMode.UntilKnown, "default mode after reset");
        Equal(afterReset.ButtonNames.Counts.Count, 0, "counts cleared on disk");

        // Bounded entry count: cannot exceed MaxEntries.
        var bounded = new ButtonNames();
        for (int i = 0; i < ButtonNames.MaxEntries + 40; i++) bounded.Use("row.item_" + i);
        Equal(bounded.Counts.Count, ButtonNames.MaxEntries, "counts bounded to MaxEntries");
        Check(!bounded.Use(""), "empty key rejected");
        Check(!bounded.Use(new string('a', ButtonNames.MaxKeyLength + 5)), "overlong key rejected");

        // Damaged v1 values are put aside cleanly.
        string path = SettingsFile(folder);
        string[] bad =
        {
            """{"format":"magic600-own-settings","version":1,"button_names":"bogus"}""",
            """{"format":"magic600-own-settings","version":1,"button_uses":"not-an-object"}""",
            """{"format":"magic600-own-settings","version":1,"button_uses":{"session.undo":99}}""",
            """{"format":"magic600-own-settings","version":1,"button_uses":{"session.undo":0}}""",
        };
        foreach (string text in bad)
        {
            File.WriteAllText(path, text);
            Appearance fresh = SettingsLook();
            var check = new OwnSettings(folder.Path);
            check.Lay(fresh);
            Check(check.Line?.Contains("set-aside", StringComparison.Ordinal) == true, "damaged file not set aside: " + text);
            Equal(fresh.ButtonNames.Mode, ButtonNameMode.UntilKnown, "fallback to default mode");
            Equal(fresh.ButtonNames.Counts.Count, 0, "fallback to empty counts");
        }
    }

    private static readonly string[] K2NamesLine = { "session.undo", "session.redo" };
    private static bool K2NamesRoom(Func<string, FaceStep> _) => true;
    private static void K2NamesKnow(ButtonNames names, string key) { for (int i = 0; i < ButtonNames.KnownAfter; i++) names.Use(key); }

    // 4. While the pointer is on a line, a name that is known by now stays; it goes when the pointer has left. A key at any other time
    //    takes it at once.
    private static void K2NamesLineStandsStillUnderThePointer()
    {
        var names = new ButtonNames(); var line = new NameGroupState();
        line.Sync(names, K2NamesLine, false, K2NamesRoom);
        Equal(line.Shown("session.undo"), FaceStep.Named, "a line starts with its names"); Check(!line.Waits, "nothing waits at first");
        K2NamesKnow(names, "session.undo");
        line.Sync(names, K2NamesLine, true, K2NamesRoom);
        Equal(line.Shown("session.undo"), FaceStep.Named, "the name goes under the pointer"); Check(line.Waits, "the change does not wait");
        line.Sync(names, K2NamesLine, false, K2NamesRoom);
        Equal(line.Shown("session.undo"), FaceStep.Quiet, "the name stays after the pointer"); Equal(line.Shown("session.redo"), FaceStep.Named, "a name goes with another's"); Check(!line.Waits, "a change waits for nothing");
        K2NamesKnow(names, "session.redo"); line.Sync(names, K2NamesLine, false, K2NamesRoom);
        Equal(line.Shown("session.redo"), FaceStep.Quiet, "a name waits for a pointer that is elsewhere");
    }

    // 5. A panel makes its buttons anew with every press, and a press on a rail the whole frame. The keys say what stood there.
    private static void K2NamesLineMadeAnewKeepsItsNames()
    {
        var names = new ButtonNames(); var line = new NameGroupState();
        line.Sync(names, K2NamesLine, true, K2NamesRoom); K2NamesKnow(names, "session.undo");
        line.Sync(names, Array.Empty<string>(), true, K2NamesRoom); // the buttons are away for a moment
        line.Sync(names, K2NamesLine, true, K2NamesRoom);
        Equal(line.Shown("session.undo"), FaceStep.Named, "a button made anew under the pointer has lost its name");

        names.Hold(new HeldNames(10, 10, 110, 40, new Dictionary<string, FaceStep>(line.Steps)));
        Equal(names.HeldAt((50, 20), new[] { "view.close" }), null, "another line takes what this one showed");
        HeldNames? held = names.HeldAt((50, 20), K2NamesLine); Check(held != null, "the line that takes the place finds nothing");
        var next = new NameGroupState(); next.Take(held!.Steps); next.Sync(names, K2NamesLine, true, K2NamesRoom);
        Equal(next.Shown("session.undo"), FaceStep.Named, "a frame made anew under the pointer has lost a name"); Check(next.Waits, "the line made anew does not wait");
        Equal(names.HeldAt((50, 60), K2NamesLine), null, "the pointer left and the names are held");
        Equal(names.HeldAt((50, 20), K2NamesLine), null, "the pointer came back to names that had ended");
        names.Hold(held); Equal(names.HeldAt(null, K2NamesLine), null, "a pointer outside the window holds names");
    }

    // 6. Without the room for each of its names a line shows none, also where the room goes under the pointer.
    private static void K2NamesNarrowLineShowsIconsAlone()
    {
        var names = new ButtonNames(); var line = new NameGroupState(); string[] keys = { "command.find", "help.open", "theme.select@preset.next" };
        K2NamesKnow(names, "help.open"); int room = 3;
        bool Fits(Func<string, FaceStep> step) => keys.Count(key => step(key) == FaceStep.Named) <= room;
        string Shown() => string.Concat(keys.Select(key => line.Shown(key) == FaceStep.Named ? "N" : "-"));
        line.Sync(names, keys, false, Fits); Equal(Shown(), "N-N");
        room = 1; line.Sync(names, keys, false, Fits); Equal(Shown(), "---", "a line without the room shows a part of its names");
        room = 2; line.Sync(names, keys, false, Fits); Equal(Shown(), "N-N", "the names do not come back with the room");
        K2NamesKnow(names, "command.find"); line.Sync(names, keys, true, Fits); Equal(Shown(), "N-N");
        room = 1; line.Sync(names, keys, true, Fits); Equal(Shown(), "---", "a name that waits for the pointer is cut");
    }

    // 7. The palette, a menu, a script and the program itself run rows too: nobody saw the button then.
    private static void K2NamesOnlyAPressOfTheButtonOrItsKeyCounts()
    {
        Check(ButtonNames.IsUse(UserEvent.Click("frame")) && ButtonNames.IsUse(UserEvent.Key("Z")), "a press of the button or of its key is no use");
        Check(!ButtonNames.IsUse(null), "a script's run is a use"); Check(!ButtonNames.IsUse(UserEvent.Click("palette") with { Saw = new Sight() }), "a run from the palette or a menu is a use");
        Check(!ButtonNames.IsUse(UserEvent.Click("piece buttons") with { Confirms = true }), "to agree to the question is a second use");
        RowFaces faces = K2HooksData().Registry.Faces;
        foreach (var (command, argument, key) in new (string, string?, string)[]
        {
            ("session.undo", null, "session.undo"), ("theme.select", "preset.next", "theme.select@preset.next"), ("workspace.set", "layout:focus", "workspace.set@focus"), ("workspace.set", "layout:solve", "workspace.set@solve"),
            ("operation.phase.edit", SolveDraft.Enters + "Core", "operation.phase.edit@write"), ("operation.phase.edit", SolveDraft.Drops + "Core", "operation.phase.edit@drop"),
        })
        {
            var names = new ButtonNames(); ButtonNames.Record(names, faces, command, argument); Equal(names.Count(key), 1, $"{command} {argument} counts for " + string.Join(", ", names.Counts.Keys));
        }
    }

    // 8. Ctrl+Z and Ctrl+Y are answered by the session's own keys and run no row of the window.
    private static void K2NamesHostsUndoAndRedoKeysCount()
    {
        var names = new ButtonNames();
        Check(names.UseKey("Ctrl+KeyZ") && names.UseKey("Ctrl+KeyY") && !names.UseKey("KeyL"), "the session's own keys");
        Equal(string.Join(" ", names.Counts.Select(use => $"{use.Key}:{use.Value}")), "session.redo:1 session.undo:1");
        // The window takes the count where the session said that the key changed the solve, and no run without a session comes there: the
        // answer goes to SayOfNothing for a key that went down and is no repeat.
        string said = Repo("renderer/shell/project/Shell.Presses.cs").Split("private void SayOfNothing(")[1].Split("\n    }\n")[0], answered = Repo("renderer/shell/project/Shell.cs").Split("private void ApplyAnswer(")[1].Split("\n    }\n")[0];
        Check(said.Contains("if (press == HostLibrary.PressOther) frame.Tokens.ButtonNames.UseKey(key.Chord);", StringComparison.Ordinal), "the key of an undo that ran is not counted");
        Check(answered.Contains("if (posted.Key is { Pressed: true, Echo: false } key) SayOfNothing(answer.Press, key);", StringComparison.Ordinal), "a held key's repeats count, or no answer comes there");
    }

    // 9. Two buttons that do two things have two names.
    private static void K2NamesTwoActsHaveTwoNames()
    {
        RowFaces faces = K2HooksData().Registry.Faces;
        foreach (var (one, other) in new[]
        {
            (faces.WordOf("operation.phase.edit"), faces.WordOf("operation.phase.edit", "drop")), (faces.WordOf("operation.phase.edit", "write"), faces.WordOf("operation.phase.edit", "drop")),
            (faces.WordOf("workspace.set", "dock.tune"), faces.WordOf("workspace.set", "dock.tuning")),
        })
            Check(one != null && other != null && one != other && !one.StartsWith(other, StringComparison.Ordinal) && !other.StartsWith(one, StringComparison.Ordinal), $"two acts are named {one} and {other}");
        Check(faces.WordOf("operation.cleanup.from_prepare") != "From Prep", "a word is cut to its first letters");
        // The panels of one side of the window stand below each other: no two have one name.
        string[] docks = faces.Entries.Where(entry => entry.Key.StartsWith("workspace.set@dock.", StringComparison.Ordinal)).Select(entry => entry.Value.Short!).ToArray();
        Equal(docks.Distinct(StringComparer.OrdinalIgnoreCase).Count(), docks.Length, "two panels have one name: " + string.Join(", ", docks));
    }

    // 10. The words of the orbit rail say how far the working orbit is, and only a switch that ran is a use of its cells.
    private static void K2NamesOrbitRailCountsASwitchAlone()
    {
        K2RailHost host = K2RailOpen(one => one.Home(33, 4)); SolveRail rail = host.Rail;
        string words = OrbitRailWords.Line(rail.BarSummary(), undefined: false);
        Check(words.StartsWith(OrbitRailWords.BarWords, StringComparison.Ordinal) && words.Contains("O33", StringComparison.Ordinal) && words.Contains("4 of", StringComparison.Ordinal) && words.Contains("home", StringComparison.Ordinal), "the rail's words: " + words);
        Equal(OrbitRailWords.Line(null, undefined: false), OrbitRailWords.BarWords);
        int switched = 0; rail.Switched += () => switched++;
        rail.Press(33); Equal(switched, 0, "the working orbit's own cell opens its page and counts"); rail.Press(7); Equal((switched, rail.Question != null), (0, true), "a question counts");
        rail.Answer(false); Equal(switched, 0, "Stay counts"); host.Busy = "a turn has no answer yet"; rail.Press(7); Equal(switched, 0, "a refused press counts"); host.Busy = null;
        rail.Lock(7); rail.Answer(true); Equal(switched, 0, "a lock counts"); K2RailFrames(host);
        rail.Press(7); rail.Answer(true); Equal((switched, host.Orbit), (1, (int?)7), "a switch that ran does not count");
    }
}
