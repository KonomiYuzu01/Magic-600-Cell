using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;

internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2HooksTests() => new (string, Action)[]
    {
        ("K2Hooks1DefaultPictureUnchanged", K2Hooks1DefaultPictureUnchanged),
        ("K2Hooks2FaceStepsAndFallback", K2Hooks2FaceStepsAndFallback),
        ("K2Hooks3InvalidFaceEntriesRefused", K2Hooks3InvalidFaceEntriesRefused),
        ("K2Hooks4AppearanceStoresFaceStep", K2Hooks4AppearanceStoresFaceStep),
        ("K2Hooks5SceneFollowsExploreAndNotifiesOnce", K2Hooks5SceneFollowsExploreAndNotifiesOnce),
        ("K2Hooks6KeyboardMotionNeverWaits", K2Hooks6KeyboardMotionNeverWaits),
        ("K2Repair1MacroCopyFacesMatchRow", K2Repair1MacroCopyFacesMatchRow),
        ("K2Repair5StripChangeKeepsTime", K2Repair5StripChangeKeepsTime),
        ("K2Repair7RelabelWithoutFacesKeepsExisting", K2Repair7RelabelWithoutFacesKeepsExisting),
    };

    private static (CommandRegistry Registry, IconSet Icons, HashSet<string> AllRows) K2HooksData()
    {
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        foreach (string draft in new[] { "command-rows-draft.json", "command-rows-d02.json", "command-rows-d03.json" })
            registry.AddRows(Read("data/design/" + draft));
        foreach (ChromeCommand row in OwnChanges.Rows) registry.Add(row);
        registry.Relabel(Read("data/design/command-labels.json"));
        IconSet icons = IconSet.Parse(Read("data/design/icons.json"));
        return (registry, icons, new HashSet<string>(registry.Commands.Keys, StringComparer.Ordinal));
    }

    // Must never happen #1: default FaceStep, faces, and panel motion times match today's picture.
    private static void K2Hooks1DefaultPictureUnchanged()
    {
        var (registry, icons, allRows) = K2HooksData();
        registry.Faces.Validate(icons, allRows);
        var themes = Directory.GetFiles(FileAt("data/design/themes"), "*.json").OrderBy(p => p, StringComparer.Ordinal)
            .Select(p => ThemeFamily.Load(p, Design)).ToArray();
        var look = new Appearance(Design, themes);
        Equal(look.FaceStep, FaceStep.Quiet, "default face step");
        Equal(look.Resolve().FaceStep, FaceStep.Quiet, "resolved default face step");
        Check(!look.Store().Contains("faces=", StringComparison.Ordinal), "default store format changed");
        // Spot-check shipped icons and words in Quiet step.
        Equal(registry.Faces.Face("session.undo", FaceStep.Quiet), new RowFace("history.undo", null));
        Equal(registry.Faces.Face("command.find", FaceStep.Quiet), new RowFace("search", null));
        Equal(registry.Faces.Face("theme.select", FaceStep.Quiet, "preset.next"), new RowFace("preset.next", null));
        Equal(registry.Faces.Face("operation.execute", FaceStep.Quiet), new RowFace(null, "Commit"));
        Equal(registry.Faces.Face("operation.preview.cancel", FaceStep.Quiet), new RowFace(null, "Discard"));
        Equal(registry.Faces.Face("operation.preview.cancel", FaceStep.Quiet, "stop"), new RowFace(null, "Stop"));
        Equal(registry.Faces.Face("operation.preview", FaceStep.Quiet), new RowFace("preview.moves", null));
        Equal(registry.Faces.Face("operation.preview", FaceStep.Quiet, "history"), new RowFace("history.replay", null));
        Equal(registry.Faces.Face("operation.preview", FaceStep.Quiet, "draft"), new RowFace(null, "Preview"));
        // Panel open and close return zero today.
        MotionTable motions = D01Motions();
        Equal(motions.Resolve(MotionUses.PanelOpen, Design, false, false).Seconds, 0.0);
        Equal(motions.Resolve(MotionUses.PanelClose, Design, false, false).Seconds, 0.0);
    }

    // Must never happen #2: Face(row, step, place) answers Quiet, Named, Full with fallback chain.
    private static void K2Hooks2FaceStepsAndFallback()
    {
        var (registry, _, _) = K2HooksData();
        RowFaces faces = registry.Faces;
        // Row with icon and short name.
        Equal(faces.Face("session.undo", FaceStep.Quiet), new RowFace("history.undo", null));
        Equal(faces.Face("session.undo", FaceStep.Named), new RowFace("history.undo", "Undo"));
        Equal(faces.Face("session.undo", FaceStep.Full), new RowFace("history.undo", registry.Commands["session.undo"].Label));
        // Row without icon falls back to short name in Quiet and Named, label in Full.
        Equal(faces.Face("operation.execute", FaceStep.Quiet), new RowFace(null, "Commit"));
        Equal(faces.Face("operation.execute", FaceStep.Named), new RowFace(null, "Commit"));
        Equal(faces.Face("operation.execute", FaceStep.Full), new RowFace(null, registry.Commands["operation.execute"].Label));
        // Row without any faces entry falls back to its label in every step.
        string plain = "app.exit";
        Check(!faces.Entries.ContainsKey(plain), "expected no face entry for " + plain);
        string label = registry.Commands[plain].Label;
        Equal(faces.Face(plain, FaceStep.Quiet), new RowFace(null, label));
        Equal(faces.Face(plain, FaceStep.Named), new RowFace(null, label));
        Equal(faces.Face(plain, FaceStep.Full), new RowFace(null, label));
        // Unknown place falls back to base row entry.
        Equal(faces.Face("session.undo", FaceStep.Quiet, "unknown"), new RowFace("history.undo", null));
    }

    // Must never happen #3: unknown icon, short > 12 chars, or unknown row must be refused.
    private static void K2Hooks3InvalidFaceEntriesRefused()
    {
        var (registry, icons, allRows) = K2HooksData();
        Refuse(() => RowFaces.Parse("{\"faces\":{\"session.undo\":{\"icon\":\"no.such.icon\"}}}", registry, icons, allRows), "no.such.icon");
        Refuse(() => RowFaces.Parse("{\"faces\":{\"session.undo\":{\"short\":\"thirteen char\"}}}", registry, icons, allRows), "12");
        Refuse(() => RowFaces.Parse("{\"faces\":{\"no.such.row\":{\"short\":\"Bad\"}}}", registry, icons, allRows), "no.such.row");
        Refuse(() => RowFaces.Parse("{\"faces\":{\"session.undo@\":{\"short\":\"Bad\"}}}", registry, icons, allRows), "row@place");
        Refuse(() => RowFaces.Parse("{\"faces\":{\"session.undo\":{\"extra\":\"x\"}}}", registry, icons, allRows), "unknown face key");
    }

    private static void K2Hooks4AppearanceStoresFaceStep()
    {
        var themes = Directory.GetFiles(FileAt("data/design/themes"), "*.json").OrderBy(p => p, StringComparer.Ordinal)
            .Select(p => ThemeFamily.Load(p, Design)).ToArray();
        var look = new Appearance(Design, themes) { FaceStep = FaceStep.Named };
        string stored = look.Store();
        Check(stored.Contains("faces=named", StringComparison.Ordinal), "stored faces step");
        var restored = Appearance.Parse(stored, Design, themes);
        Equal(restored.FaceStep, FaceStep.Named);
        look.FaceStep = FaceStep.Full;
        restored.Restore(look.Store());
        Equal(restored.FaceStep, FaceStep.Full);
        Equal(restored.Resolve().FaceStep, FaceStep.Full);
    }

    // Must never happen #5: default Solving, Looking while explore is on, Display unreachable from explore,
    // listeners told once per change, returns to Solving on key, Esc, solve switch, and focus loss.
    private static void K2Hooks5SceneFollowsExploreAndNotifiesOnce()
    {
        var explore = new ExploreState();
        var scene = new SceneState();
        var heard = new List<SceneKind>();
        scene.Changed += heard.Add;
        explore.Changed += () => scene.Follow(explore);
        Equal(scene.Current, SceneKind.Solving, "default scene");
        // No duplicate notification on same value.
        scene.Set(SceneKind.Solving);
        Equal(heard.Count, 0);
        // Key enters and leaves looking.
        Equal(explore.SetArgument("on"), null);
        Equal(scene.Current, SceneKind.Looking);
        Sequence(heard, new[] { SceneKind.Looking });
        explore.Set(true);
        Equal(heard.Count, 1, "notified twice without a change");
        Equal(explore.SetArgument("off"), null);
        Equal(scene.Current, SceneKind.Solving);
        Sequence(heard, new[] { SceneKind.Looking, SceneKind.Solving });
        // Esc, solve switch, and focus loss each end explore and leave looking.
        foreach (string end in new[] { "Esc", "solve switch", "focus loss" })
        {
            explore.Set(true);
            Equal(scene.Current, SceneKind.Looking, end + " enter");
            explore.Set(false);
            Equal(scene.Current, SceneKind.Solving, end + " exit");
        }
        Check(!heard.Contains(SceneKind.Display), "display entered without a path");
    }

    // Must never happen #6: keyboard movements of panels, dialogs and lists never wait; puzzle turns keep time; reduced wins all.
    private static void K2Hooks6KeyboardMotionNeverWaits()
    {
        MotionTable motions = D01Motions();
        foreach (string chrome in new[] { MotionUses.DockOpen, MotionUses.PanelOpen, MotionUses.PanelClose, "cursor.rollback" })
        {
            var byKey = motions.Resolve(chrome, Design, reduced: false, byKeyboard: true);
            Equal(byKey.Seconds, 0.0, chrome + " waited by keyboard");
            Check(byKey.Curve.Length == 4, chrome + " curve");
        }
        // Without keyboard and without reduced motion, animated chrome rows keep their time; strip.change always keeps its time.
        Check(motions.Resolve(MotionUses.DockOpen, Design, reduced: false, byKeyboard: false).Seconds > 0, "dock.open pointer time");
        Check(motions.Resolve(MotionUses.StripChange, Design, reduced: false, byKeyboard: false).Seconds > 0, "strip.change pointer time");
        Check(motions.Resolve(MotionUses.StripChange, Design, reduced: false, byKeyboard: true).Seconds > 0, "strip.change keyboard time");
        // Puzzle turns keep their time when caused by the keyboard.
        foreach (string turn in new[] { "twist.committed", MotionUses.QueuedSweep, "twist.preview", "slice.turn", MotionUses.JumbleSweep, MotionUses.HalfTurn })
        {
            var byKey = motions.Resolve(turn, Design, reduced: false, byKeyboard: true);
            Check(byKey.Seconds > 0, turn + " lost time by keyboard");
            Equal(motions.Resolve(turn, Design, reduced: true, byKeyboard: true).Seconds, 0.0, turn + " ignored reduced motion");
            Equal(motions.Resolve(turn, Design, reduced: true, byKeyboard: false).Seconds, 0.0, turn + " ignored reduced motion");
        }
    }

    private static void K2Repair1MacroCopyFacesMatchRow()
    {
        var (registry, _, _) = K2HooksData();
        Equal(registry.Faces.Face(MacroBlocks.CopyRow, FaceStep.Quiet), new RowFace(null, "Edit a copy"));
        Equal(registry.Faces.Face(MacroBlocks.CopyRow, FaceStep.Quiet, "open"), new RowFace(null, "Open a copy"));
    }

    private static void K2Repair5StripChangeKeepsTime()
    {
        MotionTable motions = D01Motions();
        Check(motions.Resolve(MotionUses.StripChange, Design, reduced: false, byKeyboard: true).Seconds > 0, "strip.change vanished by keyboard");
        Check(motions.Resolve(MotionUses.StripChange, Design, reduced: false, byKeyboard: false).Seconds > 0, "strip.change pointer time");
        Equal(motions.Resolve(MotionUses.StripChange, Design, reduced: true, byKeyboard: false).Seconds, 0.0, "strip.change ignored reduced motion");
    }

    private static void K2Repair7RelabelWithoutFacesKeepsExisting()
    {
        var (registry, _, _) = K2HooksData();
        int before = registry.Faces.Entries.Count;
        Check(before > 0, "expected shipped faces");
        registry.Relabel("{\"labels\":{}}");
        Equal(registry.Faces.Entries.Count, before, "Relabel without faces emptied existing faces");
    }
}
