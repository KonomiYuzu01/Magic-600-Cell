using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using Magic600.Chrome;
using Magic600.Shell;

// K2's packages SM-01 and SM-12: the program's own settings (sound, the small marks, high contrast, reduced motion, the buttons
// beside a piece), the two rows that set the first two, and settings.json, which keeps them all. First what must never happen, one
// test each; the window's own wiring is read from its source, because the lab does not build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SettingsTests() => new (string, Action)[]
    {
        ("SettingsAreTheSolversHandOnly", SettingsAreTheSolversHandOnly),
        ("SettingsAFileThatDoesNotReadIsPutAside", SettingsAFileThatDoesNotReadIsPutAside),
        ("SettingsNoPressWaitsForTheDisk", SettingsNoPressWaitsForTheDisk),
        ("SettingsAMarkHidesADrawingOnly", SettingsAMarkHidesADrawingOnly),
        ("SettingsStandInSafeModeAndAfterAReset", SettingsStandInSafeModeAndAfterAReset),
        ("SettingsKeepWhatALaterVersionWrote", SettingsKeepWhatALaterVersionWrote),
        ("SettingsOpenNoDeviceForSound", SettingsOpenNoDeviceForSound),
        ("SettingsRowsReadTheirArguments", SettingsRowsReadTheirArguments),
        ("SettingsComeBackAndAnUndoWritesThemAgain", SettingsComeBackAndAnUndoWritesThemAgain),
        ("SettingsAreKeptWithoutKeep", SettingsAreKeptWithoutKeep),
        ("SettingsAThemeOfAnOpenSolveOutlivesTheProgram", SettingsAThemeOfAnOpenSolveOutlivesTheProgram),
        ("SettingsSafeModeAndTheFirstStartHaveTheShippedLook", SettingsSafeModeAndTheFirstStartHaveTheShippedLook),
        ("SettingsTheCustomisationsKeepTheLastWordOnTheLook", SettingsTheCustomisationsKeepTheLastWordOnTheLook),
        ("SettingsTheWindowSaysWhatAClosingLoses", SettingsTheWindowSaysWhatAClosingLoses),
        ("SettingsALookThatDoesNotReadStopsNothing", SettingsALookThatDoesNotReadStopsNothing),
    };

    private static Appearance SettingsLook() => new(Design, Themes());
    private static string SettingsFile(TestFolder folder) => Path.Combine(folder.Path, OwnSettings.FileName);
    private static string[] SettingsNames(TestFolder folder) => Directory.GetFiles(folder.Path).Select(file => Path.GetFileName(file)).OrderBy(name => name, StringComparer.Ordinal).ToArray();
    private static JsonObject SettingsJson(TestFolder folder) => JsonNode.Parse(File.ReadAllText(SettingsFile(folder)))!.AsObject();
    private const string SettingsWindow = "renderer/shell/project/";

    // The window's part of the settings: laid once at the start, kept after each change of the appearance, an undo's too.
    private static (K2C1Window Window, OwnSettings Own, K2C1Host Host) SettingsOpen(TestFolder folder, bool safeMode = false)
    {
        var host = new K2C1Host(); var window = new K2C1Window(host, safeMode); var own = new OwnSettings(folder.Path);
        window.Overlay.Settings = own; own.Lay(window.Look); window.Tracker.Record();
        return (window, own, host);
    }

    // ----- what must never happen -----

    // Never 1: a script, a macro or a key set from a file changes one of these settings.
    private static void SettingsAreTheSolversHandOnly()
    {
        // No user event: a program, a recording, a script of steps, another control's row. A key and a radial menu come from a key map, which
        // may be read from a file. What the row does not know is not the solver's hand either.
        foreach (UserEvent? asked in new[] { null, UserEvent.Key("F8"), UserEvent.Key("command palette"), UserEvent.Click("radial menu"), UserEvent.Click("own view"), UserEvent.Click("editor"), UserEvent.Click("library"), UserEvent.Click("history"), UserEvent.Click("a later surface") })
            Check(SettingRows.Refused(asked)?.Contains("LG3:capability.not_granted", StringComparison.Ordinal) == true, (asked?.ToString() ?? "no event") + " may change a setting");
        foreach (string hand in new[] { "command palette", "context menu" }) Equal(SettingRows.Refused(UserEvent.Click(hand)), null, hand);
        // The window asks before it changes anything, and no other row of the window sets the two.
        string rows = Repo(SettingsWindow + "D03/RowsSettings.cs"), run = rows.Substring(rows.IndexOf("public void Execute(", StringComparison.Ordinal));
        int refuses = run.IndexOf("SettingRows.Refused(asked) is { } refused", StringComparison.Ordinal), edits = run.IndexOf(".Edit(", StringComparison.Ordinal);
        Check(refuses >= 0 && edits > refuses && run.IndexOf("return;", refuses, StringComparison.Ordinal) < edits, "the row changes the setting before it asks who wants it");
        foreach (string keys in Directory.GetFiles(FileAt("data/design"), "keymap*.json").Concat(Directory.GetFiles(FileAt("data/design/keymaps"), "*.json")))
            Check(!Regex.IsMatch(File.ReadAllText(keys), "sound\\.set|reward\\.set"), Path.GetFileName(keys) + " binds a key to a setting");
        // A program asks the host, which grants it a preview and nothing else.
        Check(Repo("renderer/bridge/host/src/programs.rs").Contains("Request::Propose { target, .. } if *target != PREVIEW_ROW => Err(NOT_GRANTED),", StringComparison.Ordinal), "the host lets a program ask for another row than a preview");
    }

    // Never 2: the file is half written after a kill, or a file that does not read stops the start.
    private static void SettingsAFileThatDoesNotReadIsPutAside()
    {
        using var folder = new TestFolder(); string path = SettingsFile(folder), standard = SettingsLook().Store();
        // A new folder: standard values, no file and no word until something is changed.
        Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path); own.Lay(look); Equal((look.Store(), own.Line, SettingsNames(folder).Length), (standard, null, 0), "the first start");
        look.Rewards = false; Equal(own.Keep(look), null); string good = File.ReadAllText(path); Sequence(SettingsNames(folder), new[] { "settings.json" }, "what a write leaves");
        // Each of these is put aside as it is, and the start goes on with the standard values.
        string[] damaged =
        {
            "", good[..(good.Length / 2)], good[..^2], "[]", "null", "\0\0\0\0", good.Replace(OwnSettings.Format, "another-format", StringComparison.Ordinal), Regex.Replace(good, "\"version\": *1", "\"version\": 0"), Regex.Replace(good, "\"version\": *1", "\"version\": \"1\""),
            Regex.Replace(good, "\"high_contrast\": *false", "\"high_contrast\": \"no\""), Regex.Replace(good, "\"level\": *null", "\"level\": 11"), Regex.Replace(good, "\"level\": *null", "\"level\": 2.5"), Regex.Replace(good, "\"cues\": *\\{\\}", "\"cues\": {\"cue.lock\": 1}"),
            Regex.Replace(good, "\"high_contrast\": *false", "\"high_contrast\": false, \"high_contrast\": true"),
        };
        for (int n = 0; n < damaged.Length; n++)
        {
            File.WriteAllText(path, damaged[n]); look = SettingsLook(); own = new OwnSettings(folder.Path); own.Lay(look); string aside = $"settings.set-aside-{n + 1}.json";
            Equal(look.Store(), standard, "a damaged file is used: " + damaged[n]); Check(own.Line?.Contains(aside, StringComparison.Ordinal) == true && !own.Line.Contains(folder.Path, StringComparison.Ordinal), "the start says nothing of it, or names a folder: " + own.Line);
            Check(!File.Exists(path) && File.ReadAllText(Path.Combine(folder.Path, aside)) == damaged[n], "it is not kept as it was: " + damaged[n]);
        }
        // The next change is kept again, and what a killed write left beside the file is neither read nor in the way.
        File.WriteAllText(path + ".part", good[..9]); look.ReducedMotion = true; Equal(own.Keep(look), null); look = SettingsLook(); own = new OwnSettings(folder.Path); own.Lay(look);
        Check(look.ReducedMotion && look.Rewards && own.Line == null && !File.Exists(path + ".part"), "the file after it: " + own.Line);
        // A killed write changes the file not at all: the new one is whole before it takes the name.
        string settings = Repo(SettingsWindow + "OwnSettings.cs"), write = Repo("tools/looklab/app/Chrome/Model/WholeFile.cs"); int flushed = write.IndexOf(".Flush(true)", StringComparison.Ordinal);
        Check(settings.Contains("WholeFile.Write(_path, ", StringComparison.Ordinal) && !settings.Contains("WriteAllText", StringComparison.Ordinal) && flushed > 0 && write.IndexOf("File.Move(part, path, overwrite: true)", StringComparison.Ordinal) > flushed, "the file is written in place");
        // A file that another program holds: standard values, one line, the change stands and is not kept, and nothing is written over it.
        good = File.ReadAllText(path);
        using (new FileStream(path, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
        {
            look = SettingsLook(); own = new OwnSettings(folder.Path); own.Lay(look); Check(look.Store() == standard && own.Line?.Contains("settings.json", StringComparison.Ordinal) == true, "a file that is held: " + own.Line);
            look.PieceButtons = false; Check(own.Keep(look) is { } said && said.StartsWith(OwnChanges.NotKept, StringComparison.Ordinal) && own.Why != null, "a change that is not kept is not said"); Equal(own.Keep(look), null, "it is said twice");
        }
        Equal(File.ReadAllText(path), good); look.HighContrast = true; Equal((own.Keep(look), own.Why), (null, null), "after it is let go");
        Appearance again = SettingsLook(); new OwnSettings(folder.Path).Lay(again); Check(again.HighContrast && !again.PieceButtons && again.ReducedMotion, "a value of the file that was not read is lost: " + again.Store());
    }

    // Never 2b: a press waits for the disk, or what was changed while a write was on its way is lost.
    private static void SettingsNoPressWaitsForTheDisk()
    {
        using var folder = new TestFolder(); string path = SettingsFile(folder); Appearance look = SettingsLook(); var disk = new List<Task<OwnSettings.Written>>();
        var own = new OwnSettings(folder.Path) { Beside = put => { var write = new Task<OwnSettings.Written>(put); disk.Add(write); return write; } }; own.Lay(look);
        bool Has(string word) => File.Exists(path) && File.ReadAllText(path).Contains(word, StringComparison.Ordinal);
        Equal(own.KeepBeside(look), null); Equal((disk.Count, own.Owes), (0, false), "a write without a change");
        look.ButtonNames.Use("workspace.solve"); Equal(own.KeepBeside(look), null); Check(own.Owes && disk.Count == 1 && !File.Exists(path), "the press writes the file itself");
        // Two more changes while the first is on its way: no second write beside it, and both go with the next.
        look.HighContrast = true; own.KeepBeside(look); look.Rewards = false; own.KeepBeside(look); Equal(own.Told(look), null); Equal(disk.Count, 1, "two writes at a time");
        disk[0].RunSynchronously(); Check(Has("workspace.solve") && !Has("\"high_contrast\": true"), "the first write has what was asked of it"); Equal(own.Told(look), null); Equal((disk.Count, own.Owes), (2, true), "what changed meanwhile is not sent");
        disk[1].RunSynchronously(); Equal(own.Told(look), null); Check(!own.Owes && Has("\"high_contrast\": true") && Has("\"all\": false"), "what changed meanwhile is lost"); Equal((own.Told(look), disk.Count), (null, 2), "a picture without a change writes");
        // The end waits for the one on its way, and has the last change too. The window asks for it there.
        own = new OwnSettings(folder.Path) { Beside = put => Task.Run(() => { Thread.Sleep(60); return put(); }) }; look = SettingsLook(); own.Lay(look); look.HighContrast = false; own.KeepBeside(look); look.PieceButtons = false; own.KeepBeside(look);
        Equal(own.Keep(look), null); Check(!own.Owes && Has("\"high_contrast\": false") && Has("\"piece_buttons\": false"), "the end loses a change");
        string rows = Repo(SettingsWindow + "D03/RowsSettings.cs"); Check(rows.Contains("own.KeepBeside(appearance.Look, !waits)", StringComparison.Ordinal) && rows.Contains("own.Told(appearance.Look, !waits)", StringComparison.Ordinal) && rows.Contains("if ((waits || own.Owes || own.Why != null) && own.Keep(appearance.Look)", StringComparison.Ordinal), "the window waits for the disk, or ends without it");
        // A file that cannot be written is said when the answer comes, once, and the change is asked again with the next one.
        using (new FileStream(path, FileMode.Open, FileAccess.ReadWrite, FileShare.None))
        {
            look.ReducedMotion = true; Equal(own.KeepBeside(look), null); string? said = null; for (int n = 0; n < 200 && own.Owes; n++) { Thread.Sleep(10); said ??= own.Told(look); }
            Check(said?.StartsWith(OwnChanges.NotKept, StringComparison.Ordinal) == true && own.Why != null, "it is not said: " + said); Equal(own.Told(look), null, "it is said twice");
        }
        Equal((own.Keep(look), own.Why), (null, null)); Check(Has("\"reduced_motion\": true"), "a change that could not be written is lost");
    }

    // Never 3: a switch of a mark hides the fact.
    private static void SettingsAMarkHidesADrawingOnly()
    {
        Appearance look = SettingsLook(); foreach (var (occasion, _) in Occasions.Each) { Check(look.Marks(occasion), occasion + " is hidden by itself"); look.SetMark(occasion, false); Check(!look.Marks(occasion) && look.Rewards, occasion); }
        // Whoever reads a switch draws. Nothing that records, counts or lists a completion knows of one.
        // Movements.cs says which switch a moment has, and ShellParts.cs asks it whether the moment's scene plays (S7.8), and nothing else.
        string[] draws = { "Movements.cs", "ShellParts.cs", "Appearance.cs", "Settings.cs", "SettingsBack.cs", "Gallery.cs", "AppearancePanel.cs", "LearnPane.cs", "SessionPanels.cs", "ShellChrome.cs", "OwnSettings.cs", "ShellAdapters.Record.cs" };
        string[] read = new[] { SettingsWindow, "tools/looklab/app/Chrome/" }.SelectMany(at => Directory.GetFiles(Path.Combine(Root, at), "*.cs", SearchOption.AllDirectories)).Where(file => !Regex.IsMatch(file, @"[\\/](obj|bin|\.godot)[\\/]"))
            .Where(file => Regex.IsMatch(File.ReadAllText(file), @"\bRewards\b|\bMarkOn\(|\bMarks\(Occasions?\b|\blook\.Marks\b")).Select(file => Path.GetFileName(file)).Distinct().OrderBy(name => name, StringComparer.Ordinal).ToArray();
        Sequence(read, draws.OrderBy(name => name, StringComparer.Ordinal), "who reads a switch of a mark: " + string.Join(", ", read));
        // The history's mark is its orbit's, and with it off the entry and the mark's place stay (D03B9UndoWithdrawsTheCompletion has the entries).
        string chrome = Repo(SettingsWindow + "ShellChrome.cs"), panel = Read("app/Chrome/Ui/SessionPanels.cs"), learn = Read("app/Chrome/Ui/LearnPane.cs");
        Check(chrome.Contains("history.Rewards = look.Marks(Occasions.Orbit);", StringComparison.Ordinal) && chrome.Contains("learnPane.Marks = look.Marks;", StringComparison.Ordinal), "a switch of one occasion reaches no drawing");
        string parts = Repo(SettingsWindow + "ShellParts.cs"); Equal((Regex.Matches(parts, @"(?<!static bool )\bMarks\(").Count, Regex.Matches(parts, @"Plays\.Allows = of => [^;]*\bMarks\(occasion\)[^;]*;").Count), (2, 1), "a switch of a mark decides more than whether a scene plays");
        Check(panel.Contains("if (!drawn) return moment;", StringComparison.Ordinal) && learn.Contains("reward.Visible = line != null;", StringComparison.Ordinal), "a mark that is off has no place");
        Sequence(LearnLadder.RewardSlots.Select(Occasions.Of), new[] { Occasions.Insertion, Occasions.Block, Occasions.Whole }, "the occasions of the Learn pane's places");
    }

    // Never 4: safe mode or "reset the layout" throws these settings away, or a solve's folder carries them.
    private static void SettingsStandInSafeModeAndAfterAReset()
    {
        using var folder = new TestFolder(); var (window, own, host) = SettingsOpen(folder);
        window.Tune(a => { a.SetMark(Occasions.Block, false); a.Sound.Muted = true; a.HighContrast = true; a.SetDensity("comfortable"); }); own.Keep(window.Look); window.Arrange(.7); string kept = File.ReadAllText(SettingsFile(folder));
        window.ResetLayout("solve"); own.Keep(window.Look); Equal(File.ReadAllText(SettingsFile(folder)), kept, "a reset layout"); Check(!window.Look.MarkOn(Occasions.Block) && window.Look.Sound.Muted, "the reset changes a setting");
        // The customisations are written without them, so nothing that is sent on with a file of customisations carries them.
        window.Keep(); foreach (string word in new[] { "reward", "sound", "contrast", "marks" }) Check(!host.File.Text.Contains(word, StringComparison.OrdinalIgnoreCase), "the customisations carry a setting: " + host.File.Text);
        // Safe mode leaves the customisations alone and has these.
        (window, own, _) = SettingsOpen(folder, safeMode: true); Check(window.Overlay.SafeMode && window.Look.Density == Design.ShippedDensity && window.Look.HighContrast && window.Look.Sound.Muted && !window.Look.MarkOn(Occasions.Block), "a start in safe mode: " + window.Look.Store());
        // The window's wiring: the folder is the customisations' own, no solve's, and safe mode is no condition.
        string rows = Repo(SettingsWindow + "D03/RowsSettings.cs"), chrome = Repo(SettingsWindow + "ShellChrome.cs");
        Check(rows.Contains("OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir())", StringComparison.Ordinal), "the file is not beside the customisations");
        foreach (string source in new[] { rows, Repo(SettingsWindow + "OwnSettings.cs") }) Check(!Regex.IsMatch(source, "SESSION_DIR|SafeMode|SAFE_MODE|EVENTS_DIR"), "the settings go by a solve's folder or by safe mode");
        Check(chrome.Contains("OwnSettings? own = live && !SampleOn ? RowsSettings.Follow(frame, appearance, Feed, overlay) : null;\n        appearance.Changed += ApplyLook;", StringComparison.Ordinal), "the settings are not followed at the start");
        int laid = chrome.IndexOf("overlay.Lay(workspaces", StringComparison.Ordinal), taken = chrome.IndexOf("if (own != null) appearance.Edit(own.Lay, true, true);", StringComparison.Ordinal), tracked = chrome.IndexOf("tracker.Track(FrameLayout.State(", StringComparison.Ordinal);
        Check(laid > 0 && taken > laid && tracked > taken, "the settings are laid before the customisations, or after the layout history began");
    }

    // Never 5: an unknown cue or a later version's field is lost when the file is written again.
    private static void SettingsKeepWhatALaterVersionWrote()
    {
        using var folder = new TestFolder();
        const string later = """
            {"format":"magic600-own-settings","version":3,"voice":{"on":true},"sound":{"on":true,"level":"soft","cues":{"cue.lock":true,"cue.new-one":true,"cue.later":true,"cue.route":{"on":true}},"device":"front"},
             "marks":{"all":true,"first_insertion":true,"first_block":true,"orbit":true,"whole":true,"record":false},"high_contrast":"more","reduced_motion":true,"piece_buttons":true}
            """;
        File.WriteAllText(SettingsFile(folder), later); Appearance look = SettingsLook(); var own = new OwnSettings(folder.Path); own.Lay(look);
        // What this program can read is used; the rest is neither guessed nor put aside.
        Check(own.Line == null && look.ReducedMotion && !look.HighContrast && look.Sound.Level == null && look.Sound.Cues["cue.lock"], "a later version's file: " + own.Line + " " + look.Store());
        look.SetMark(Occasions.Orbit, false); look.Sound.Set("cue.lock", false); look.Sound.Set("cue.strip", true); Equal(own.Keep(look), null);
        JsonObject expected = JsonNode.Parse(later)!.AsObject(); expected["marks"]!["orbit"] = false; expected["sound"]!["cues"]!["cue.lock"] = false; expected["sound"]!["cues"]!["cue.strip"] = true;
        Check(JsonNode.DeepEquals(SettingsJson(folder), expected), "the file lost something: " + File.ReadAllText(SettingsFile(folder)));
        // A cue that is taken back goes, and only that one.
        look.Restore(look.Store().Replace("\ncue.strip=on", "", StringComparison.Ordinal)); own.Keep(look); expected["sound"]!["cues"]!.AsObject().Remove("cue.strip"); Check(JsonNode.DeepEquals(SettingsJson(folder), expected), "a cue that is taken back: " + File.ReadAllText(SettingsFile(folder)));
        // Another window wrote in the meantime: its change stays beside this one's.
        Appearance other = SettingsLook(); var second = new OwnSettings(folder.Path); second.Lay(other); other.PieceButtons = false; second.Keep(other); look.SetMark(Occasions.Whole, false); own.Keep(look);
        expected["piece_buttons"] = false; expected["marks"]!["whole"] = false; Check(JsonNode.DeepEquals(SettingsJson(folder), expected), "two windows: " + File.ReadAllText(SettingsFile(folder)));
        // A place that a later version uses for something else is not written over: the change is not kept, and the window says so.
        File.WriteAllText(SettingsFile(folder), """{"format":"magic600-own-settings","version":4,"marks":"few"}"""); look = SettingsLook(); own = new OwnSettings(folder.Path); own.Lay(look); look.SetMark(Occasions.Orbit, false);
        Check(own.Keep(look) != null && own.Why != null && (string?)SettingsJson(folder)["marks"] == "few", "a later form is written over: " + File.ReadAllText(SettingsFile(folder)));
    }

    // Never 6: sound output goes only through SoundPlayer's -1 dB limiter and five buses, never touches OS device volume, and adds no sound rows to AppearancePanel yet (SOUND.6, P11).
    private static void SettingsOpenNoDeviceForSound()
    {
        Check(!Regex.IsMatch(Repo(SettingsWindow + "project.godot"), "(?m)^\\[audio\\]\\r?\\n(?:\\r?\\n)?driver/driver=\"Dummy\"\\r?$"), "project.godot still forces the Dummy audio driver");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, SettingsWindow), "*.cs", SearchOption.AllDirectories))
        {
            string source = File.ReadAllText(file);
            Check(!Regex.IsMatch(source, @"IMMDevice|IAudioEndpointVolume|waveOutSetVolume|XAudio|NAudio|PlaySound|winmm|avrt\.dll"), Path.GetFileName(file) + " touches OS audio device APIs");
            if (Path.GetFileName(file) != "SoundPlayer.cs")
                Check(!Regex.IsMatch(source, @"\bAudio(?!SignalKind\b)[A-Z]\w+"), Path.GetFileName(file) + " touches engine audio outside SoundPlayer.cs");
        }
        Check(Regex.Matches(string.Concat(Directory.GetFiles(Path.Combine(Root, SettingsWindow), "*.cs").Select(File.ReadAllText)), @":\s*[^{;\n]*\bISoundSink\b").Count == 3, "expected SilentSink, SoundVoices and SoundPlayer as ISoundSink");
        Check(!Repo(SettingsWindow + "D03/RowsSettings.cs").Contains("SettingRows.NoSounds", StringComparison.Ordinal), "the row still says that there are no sounds");
        // Their panel controls stay in P11's settings page: AppearancePanel still has the switches of the marks, and none of sound.
        string panel = Read("app/Chrome/Ui/AppearancePanel.cs"); Check(panel.Contains("foreach (var (occasion, label) in Occasions.Each)", StringComparison.Ordinal) && !panel.Contains("Sound", StringComparison.Ordinal), "the panel shows a control of sound, or no switch of a mark");
        Check(SettingsList.Of(SettingsLook()).All(setting => !setting.Label.Contains("ound", StringComparison.Ordinal)), "the settings of the palette show sound");
    }

    // ----- what they do -----

    private static void SettingsRowsReadTheirArguments()
    {
        IReadOnlyDictionary<string, bool> cues = SmTable().Cues; Appearance look = SettingsLook(); string standard = look.Store();
        string Lines(string row, string? argument) { var (change, why) = SettingRows.Read(row, argument, cues); if (why != null) return why; change!(look); string[] was = standard.Split('\n'); return string.Join(" ", look.Store().Split('\n').Except(was)); }
        const string sound = SettingRows.SoundRow, marks = SettingRows.MarksRow;
        // None switches them all, a word alone sets them all, and an occasion has its own. The palette joins typed words with a colon.
        Equal(Lines(marks, null), "rewards=off"); Equal(Lines(marks, null), ""); Equal(Lines(marks, "off"), "rewards=off"); Equal(Lines(marks, "all:on"), ""); Equal(Lines(marks, "first_block:off"), "rewards.first_block=off"); Equal(Lines(marks, "orbit off"), "rewards.first_block=off rewards.orbit=off");
        Equal(Lines(marks, "all:off"), "rewards=off rewards.first_block=off rewards.orbit=off"); Equal(Lines(marks, "all:on"), "rewards.first_block=off rewards.orbit=off", "all of them forget each one's own"); Equal(Lines(marks, "orbit"), "rewards.first_block=off"); Equal(Lines(marks, "first_block:on"), "");
        Equal(Lines(sound, "all:off:4"), "sound=off sound.level=4"); Equal(Lines(sound, "all:on"), "sound.level=4", "without a level it stays"); Equal(Lines(sound, "all:on 0"), "sound.level=0"); Equal(Lines(sound, "all:on:null"), "sound.level=0"); Equal(Lines(sound, "cue.lock:on"), "sound.level=0 cue.lock=on"); Equal(Lines(sound, "cue.lock"), "sound.level=0 cue.lock=off"); Equal(Lines(sound, "cue.twist"), "sound.level=0 cue.lock=off cue.twist=off", "a cue that is on by itself");
        look.Restore(standard);
        foreach (var (row, argument) in new[] { (marks, "second_block:off"), (marks, "orbit:maybe"), (marks, "orbit:off:3"), (marks, "cue.lock:on"), (sound, "cue.gone:on"), (sound, "cue.lock:on:3"), (sound, "all:on:11"), (sound, "all:on:-1"), (sound, "all:on:2.5"), (sound, "all:on:3:4"), (sound, "orbit:on") })
        { Check(SettingRows.Read(row, argument, cues) is { Change: null, Why.Length: > 0 }, row + " takes " + argument); Equal(look.Store(), standard); }
        // The typed line of the palette gives these arguments.
        CommandRegistry registry = K2C1Product().Item3; Equal(CallLine.Read("> reward.set first_block off", registry)!.Argument, "first_block:off"); Equal(CallLine.Read("> sound.set all on 4", registry)!.Argument, "all:on 4"); Equal(CallLine.Read("sound.set(\"all\", on, 4);", registry)!.Argument, "all:on:4");
        // A step that an earlier version stored still reads, and is all of them.
        Appearance old = SettingsLook(); old.Restore(standard + "\nrewards=off"); Check(!old.Rewards && Occasions.Each.All(occasion => !old.Marks(occasion.Id) && old.MarkOn(occasion.Id)), "an earlier step");
        foreach (string wrong in new[] { "rewards.other=off", "rewards.orbit=on", "sound=on", "sound.level=11", "sound.level=x", "cue.lock=maybe" }) Refuse(() => old.Restore(standard + "\n" + wrong), wrong.Split('=')[0].Split('.')[^1]);
    }

    private static void SettingsComeBackAndAnUndoWritesThemAgain()
    {
        using var folder = new TestFolder(); var (window, own, _) = SettingsOpen(folder); void Press(string row) { window.Press(row); own.Keep(window.Look); }
        window.RunLook(a => { a.Sound.Muted = true; a.Sound.Level = 7; a.Sound.Set("cue.lock", true); }); own.Keep(window.Look); window.RunLook(a => { a.SetMark(Occasions.Insertion, false); a.HighContrast = a.ReducedMotion = true; a.PieceButtons = false; }); own.Keep(window.Look);
        JsonNode expected = JsonNode.Parse("""{"format":"magic600-own-settings","version":1,"sound":{"on":false,"level":7,"cues":{"cue.lock":true}},"marks":{"all":true,"first_insertion":false,"first_block":true,"orbit":true,"whole":true},"high_contrast":true,"reduced_motion":true,"piece_buttons":false,"left_out":"faded"}""")!;
        Check(JsonNode.DeepEquals(SettingsJson(folder), expected), "the form of the file: " + File.ReadAllText(SettingsFile(folder))); string after = File.ReadAllText(SettingsFile(folder)), look = window.Look.Store();
        // One undo is one step, and the file goes back with it and forth again.
        Press(K2C1Undo); Check((bool)SettingsJson(folder)["marks"]!["first_insertion"]! && !(bool)SettingsJson(folder)["sound"]!["on"]!, "the undo is not written: " + File.ReadAllText(SettingsFile(folder)));
        Press(K2C1Undo); Check((bool)SettingsJson(folder)["sound"]!["on"]! && SettingsJson(folder)["sound"]!["cues"]!.AsObject().Count == 0, "the second undo: " + File.ReadAllText(SettingsFile(folder))); Press(K2C1Redo); Press(K2C1Redo); Equal(File.ReadAllText(SettingsFile(folder)), after, "the redo");
        // The next start has them, and nothing else of the appearance: that is the customisations'.
        window.Tune(a => a.SetSceneLook(ThemeFamily.SceneLooks[1])); DateTime written = File.GetLastWriteTimeUtc(SettingsFile(folder)); own.Keep(window.Look); Equal(File.GetLastWriteTimeUtc(SettingsFile(folder)), written, "it is written without a change");
        var next = SettingsOpen(folder); Equal(next.Window.Look.Store(), look, "after a restart"); Check(next.Own.Keep(next.Window.Look) == null && File.ReadAllText(SettingsFile(folder)) == after, "a start writes the file");
    }

    // The list of own changes shows them as kept: they wait for no "Keep", and a close does not ask about them.
    private static void SettingsAreKeptWithoutKeep()
    {
        using var folder = new TestFolder(); var (window, own, host) = SettingsOpen(folder);
        window.Tune(a => { a.HighContrast = a.ReducedMotion = true; a.PieceButtons = a.Rewards = false; a.SetMark(Occasions.Orbit, false); a.Sound.Muted = true; a.Sound.Level = 3; a.Sound.Set("cue.jumble_twist", true); }); own.Keep(window.Look);
        Sequence(window.Own.OrderBy(line => line, StringComparer.Ordinal), new[] { "theme.buttons | off | on", "theme.contrast | on | off", "theme.cue.jumble_twist | on | as shipped", "theme.motion | on | off", "theme.rewards | off | on", "theme.rewards.orbit | off | on", "theme.sound | off | as shipped", "theme.sound.level | 3 | as shipped" }, "the list: " + string.Join("; ", window.Own));
        Sequence(window.Overlay.Own().Where(change => change.Place.StartsWith("theme.sound", StringComparison.Ordinal) || change.Place.StartsWith("theme.cue", StringComparison.Ordinal)).Select(change => change.Name).OrderBy(name => name, StringComparer.Ordinal), new[] { "Sound", "Sound level", "Sound: jumble twist" }, "the names");
        Equal((window.Overlay.NotKept.Count, window.Overlay.Lost.Count), (0, 0), "a close loses one"); string before = host.File.Text; window.Keep(); Equal((window.Notice, host.File.Text), (OwnChanges.NothingToKeep, before), "Keep");
        // "Put back" is one step, and the file follows it.
        foreach (string place in new[] { "theme.rewards.orbit", "theme.sound", "theme.cue.jumble_twist", "theme.contrast" }) { window.Back(place); own.Keep(window.Look); Check(window.Own.All(line => !line.StartsWith(place + " ", StringComparison.Ordinal)), place + " is not put back"); }
        Check(window.Look.MarkOn(Occasions.Orbit) && !window.Look.HighContrast && (bool)SettingsJson(folder)["sound"]!["on"]! && !(bool)SettingsJson(folder)["high_contrast"]! && (int)SettingsJson(folder)["sound"]!["level"]! == 3, "the file after it: " + File.ReadAllText(SettingsFile(folder)));
        // The sentence that they cannot be kept yet is gone; a file that cannot be written says so.
        foreach (string at in new[] { SettingsWindow, "tools/looklab/app/Chrome/" }) foreach (string file in Directory.GetFiles(Path.Combine(Root, at), "*.cs", SearchOption.AllDirectories)) Check(!File.ReadAllText(file).Contains("Cannot be kept yet", StringComparison.Ordinal), Path.GetFileName(file) + " says that they cannot be kept yet");
        using (new FileStream(SettingsFile(folder), FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { window.Tune(a => a.HighContrast = true); own.Keep(window.Look); Check(window.Own.Any(line => line.StartsWith("theme.contrast | on | off | Not kept: ", StringComparison.Ordinal)), "a change that is not written reads as kept: " + string.Join("; ", window.Own)); }
    }

    // ----- the look that the person has now: no solve brings it back, so a start must (owner, 28 December 2026) -----

    // RowsSettings.Follow, on the models. The window's file is written after each change; here a test calls Keep where it matters.
    private static OwnSettings SettingsWorn(K2C1Window window, TestFolder folder)
    {
        string shipped = window.Look.Store(); bool plain = window.Overlay.InForce == null;
        var own = new OwnSettings(folder.Path) { Given = () => window.Overlay.InForce == null ? shipped : window.Overlay.Look, Plain = plain };
        window.Overlay.Settings = own; own.Lay(window.Look); window.Tracker.Record();
        window.Overlay.Changed += () => own.Keep(window.Look);
        return own;
    }
    private static string[] SettingsLines(TestFolder folder) => (SettingsJson(folder)["look"] as JsonObject ?? new JsonObject()).Select(line => line.Key + "=" + (line.Value == null ? "null" : (string?)line.Value)).OrderBy(line => line, StringComparer.Ordinal).ToArray();

    // Never: a theme, a size or a tuning that was chosen in an open solve is lost when the program starts again.
    private static void SettingsAThemeOfAnOpenSolveOutlivesTheProgram()
    {
        using var folder = new TestFolder(); var host = new K2C1Host(); var w = HandWindow(host, settings: folder); OwnSettings own = w.Overlay.Settings!;
        w.RunLook(a => HandWear(a, "paper", 1.75, .75)); w.Frame(); own.Keep(w.Look); w.RunLook(a => a.SetDensity("comfortable")); w.Frame(); own.Keep(w.Look); w.RunPair(.6); w.Frame(); string worn = HandWorn(w);
        Check(SettingsLines(folder).Contains("theme=paper") && SettingsLines(folder).Contains("scale=1.75") && SettingsLines(folder).Length == 5 && !File.ReadAllText(SettingsFile(folder)).Contains("density", StringComparison.Ordinal), "the file: " + string.Join("; ", SettingsLines(folder)));
        // The close names what it loses: the look comes back, so it is not among that. The list still says that the customisations do not have it.
        Check(w.Overlay.Lost.Count > 0 && w.Overlay.Lost.All(loss => !loss.ToString()!.Contains("Paper", StringComparison.Ordinal) && !loss.ToString()!.Contains("1.75", StringComparison.Ordinal)), "the close: " + string.Join("; ", w.Overlay.Lost));
        Check(w.Overlay.NotKept.Any(change => change.Place == "theme.theme" && change.Waits), "the theme can no longer be kept in the customisations");
        // The same solve after a restart, a program without a solve, and another solve.
        w = HandWindow(host.Reopened(), settings: folder); Equal((HandWorn(w), w.Look.Density, w.Model.PairRatio), (worn, "comfortable", .6), "the solve after a restart");
        w.Press(K2C1Undo); w.Press(K2C1Undo); w.Press(K2C1Undo); Equal((host.At, HandWorn(w), w.Look.Density), (0, worn, "compact"), "an undo of the earlier sitting");
        w = HandWindow(new K2C1Host(), solve: false, settings: folder); Equal((HandWorn(w), w.Look.Density), (worn, "compact"), "a start without a solve");
        w = HandWindow(HandOldSolve(), settings: folder); own = w.Overlay.Settings!; Equal((HandWorn(w), w.Look.Density), (worn, "comfortable"), "a start with an older solve");
        // Its own undo is written too, and what is as the program ships it has no line.
        w.RunLook(a => a.SetTheme("graphite")); w.Frame(); own.Keep(w.Look); Check(SettingsLines(folder).All(line => !line.StartsWith("theme=", StringComparison.Ordinal)), "the shipped theme"); w.Press(K2C1Undo); own.Keep(w.Look); Check(SettingsLines(folder).Contains("theme=paper"), "the undo is not written");
        // A slider that is being dragged writes nothing of the look; a setting does not wait for it.
        string before = File.ReadAllText(SettingsFile(folder)); w.Tune(a => a.SetDisplayScale(1.1)); own.Keep(w.Look, rests: false); Equal(File.ReadAllText(SettingsFile(folder)), before, "each step of a slider is written");
        w.Tune(a => a.PieceButtons = false); own.Keep(w.Look, rests: false); Check(!(bool)SettingsJson(folder)["piece_buttons"]! && SettingsLines(folder).Contains("scale=1.75"), "a setting waits for the slider"); own.Keep(w.Look); Check(SettingsLines(folder).Contains("scale=1.1"), "the slider was let go");
        string rows = Repo(SettingsWindow + "D03/RowsSettings.cs");
        foreach (string wired in new[] { "Given = () => overlay.InForce == null ? shipped : overlay.Look, Plain = overlay.InForce == null,", "own.KeepBeside(appearance.Look, !waits)", "if (waits && !Held()) Kept?.Invoke();", "overlay.Changed += () => Kept?.Invoke();" }) Check(rows.Contains(wired, StringComparison.Ordinal), "the window does not have: " + wired);
    }

    // Never: the first start or safe mode comes up otherwise than the program ships it.
    private static void SettingsSafeModeAndTheFirstStartHaveTheShippedLook()
    {
        using var folder = new TestFolder(); string standard = SettingsLook().Store();
        var w = HandWindow(new K2C1Host(), solve: false, settings: folder); Equal((w.Look.Store(), SettingsNames(folder).Length, w.Overlay.Own().Count), (standard, 0, 0), "the first start");
        w.Tune(a => HandWear(a, "paper", 1.75, .75)); w.Overlay.Settings!.Keep(w.Look); string worn = HandWorn(w), file = File.ReadAllText(SettingsFile(folder));
        // Safe mode: the shipped look and layout, with the settings; the file keeps what it has for the next start.
        var host = new K2C1Host(); w = HandWindow(host, solve: false, safe: true, settings: folder); OwnSettings own = w.Overlay.Settings!; Equal((w.Look.Store(), w.Layout, w.Model.PairRatio), (standard, "solve", .5), "safe mode");
        w.Tune(a => a.HighContrast = true); own.Keep(w.Look); Check((bool)SettingsJson(folder)["high_contrast"]! && SettingsLines(folder).Contains("theme=paper"), "safe mode clears the look: " + File.ReadAllText(SettingsFile(folder)));
        Equal(new K2C1Window(new K2C1Host(), safeMode: true).Look.Store(), standard); w.Tune(a => a.HighContrast = false); own.Keep(w.Look); Equal(File.ReadAllText(SettingsFile(folder)), file);
        w = HandWindow(new K2C1Host(), solve: false, settings: folder); Equal(HandWorn(w), worn, "the start after it");
        // An old solve that is opened in safe mode brings no theme either.
        w = HandWindow(HandOldSolve(), safe: true, settings: folder); Equal((w.Look.Theme, w.Look.DisplayScale, w.Look.Density), ("graphite", 1.0, "comfortable"), "an old solve in safe mode");
        // What is chosen in safe mode is a choice as well.
        w.Tune(a => a.SetDisplayScale(1.5)); w.Frame(); w.Overlay.Settings!.Keep(w.Look); w = HandWindow(new K2C1Host(), solve: false, settings: folder); Equal((w.Look.Theme, w.Look.DisplayScale), ("paper", 1.5), "a size of safe mode");
    }

    // Two files have the theme by turns, never both: what a program or "Keep" writes to the customisations is not repeated here.
    private static void SettingsTheCustomisationsKeepTheLastWordOnTheLook()
    {
        using var folder = new TestFolder(); var host = new K2C1Host(); var w = HandWindow(host, solve: false, settings: folder); OwnSettings own = w.Overlay.Settings!;
        w.Script(K2C1Studio); w.Apply(); own.Keep(w.Look); Equal((w.Look.Theme, File.Exists(SettingsFile(folder))), ("paper", false), "a program's theme is written twice"); w.Press(K2C1Undo); own.Keep(w.Look); Equal((w.Look.Theme, File.Exists(SettingsFile(folder))), ("graphite", false));
        w.Tune(a => { a.SetTheme("paper"); a.SetDisplayScale(1.25); }); own.Keep(w.Look); Sequence(SettingsLines(folder), new[] { "scale=1.25", "theme=paper" }, "by hand");
        w.Keep("theme.scale"); Sequence(SettingsLines(folder), new[] { "theme=paper" }, "after Keep"); Equal(host.File.Look["scale"], "1.25");
        // Another program changes what this window kept there: that stands at the next start, and the theme of the hand over it.
        host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.5" } }); w = HandWindow(host.Reopened(), solve: false, settings: folder); own = w.Overlay.Settings!; Equal((w.Look.Theme, w.Look.DisplayScale), ("paper", 1.5), "the next start");
        // The hand takes a customised value back: that is a choice too, and "Put back" leaves nothing in either file.
        host = new K2C1Host(); w = HandWindow(host, solve: false, settings: folder); own = w.Overlay.Settings!; double high = w.Look.Family.Knobs["blackLevel"].Max; w.Tune(a => a.SetKnob("blackLevel", high)); own.Keep(w.Look); w.Keep(); Sequence(SettingsLines(folder), Array.Empty<string>(), "all kept: " + host.File.Text);
        w.Tune(a => a.ResetKnobs()); own.Keep(w.Look); Sequence(SettingsLines(folder), new[] { "knob.paper.blackLevel=null" }, "a knob that is reset"); w = HandWindow(host.Reopened(), solve: false, settings: folder); own = w.Overlay.Settings!; Check(!w.Look.Tuned && w.Look.Theme == "paper", "a reset knob comes back: " + w.Look.Store());
        foreach (string place in w.Overlay.Own().Select(change => change.Place).ToArray()) { w.Back(place); own.Keep(w.Look); }
        Equal((w.Look.Store(), SettingsLines(folder).Length, host.File.Look.Count), (SettingsLook().Store(), 0, 0), "put back"); Equal(HandWindow(host.Reopened(), solve: false, settings: folder).Look.Store(), SettingsLook().Store(), "the start after Put back");
    }

    // Never: a word of the window says that a theme, a size or a tuning is lost at closing, which the next start has again; or it is
    // silent about a change that closing does lose.
    private static void SettingsTheWindowSaysWhatAClosingLoses()
    {
        using var folder = new TestFolder(); var host = new K2C1Host(); var w = HandWindow(host, settings: folder); OwnSettings own = w.Overlay.Settings!; const string here = "On this computer only";
        string[] Says(string note) => w.Overlay.Own().Where(change => change.Note == note).Select(change => change.Place).ToArray();
        w.Tune(a => HandWear(a, "paper", 1.75, .75)); own.Keep(w.Look); IReadOnlyList<OwnChange> look = w.Overlay.Own();
        Check(look.Count >= 4 && look.All(change => change.Note == here && change.Waits && !change.Kept), "the look: " + string.Join("; ", w.Own));
        Equal((OwnChanges.Chip(look), OwnChanges.Tip(look, null)), ($"{look.Count}", $"{look.Count} own changes"), "the number on the top bar");
        Equal(OwnChanges.NotKeptLine(look, "why"), $"{here}: {look.Count} changes; why"); Equal(OwnChanges.NotKeptLine(look.Take(1).ToArray(), null), here + ": " + look[0].Name);
        // A moved pane and another density are lost, and only they have the mark.
        w.Arrange(.6); w.Tune(a => a.SetDensity("comfortable")); w.Frame(); own.Keep(w.Look); IReadOnlyList<OwnChange> all = w.Overlay.Own();
        Sequence(Says("Not kept"), new[] { "layouts.solve", "theme.density" }, "what is lost: " + string.Join("; ", w.Own)); Equal(Says(here).Length, look.Count);
        Equal((OwnChanges.Chip(all), OwnChanges.Tip(all, null)), ($"{all.Count} \u2022", $"{all.Count} own changes, 2 not kept")); Equal(OwnChanges.NotKeptLine(all, "why"), $"Not kept: 2 changes; on this computer only: {look.Count} changes; why");
        Equal(OwnChanges.KeepHelp, "Writes your changes to your customisations; closing the program loses what is marked \"Not kept\"");
        // A settings file that cannot be written loses the look as well, and the window says so.
        using (new FileStream(SettingsFile(folder), FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { w.Tune(a => a.SetDisplayScale(1.5)); own.Keep(w.Look); Equal((Says(here).Length, Says("Not kept").Length, w.Overlay.Lost.Count), (0, all.Count, all.Count), "a file that is held: " + string.Join("; ", w.Own)); }
        own.Keep(w.Look); Equal(Says(here).Length, look.Count, "the file is free again"); w.Keep(); Check(w.Overlay.Own().All(change => change.Kept && change.Note == null), "after Keep: " + string.Join("; ", w.Own));
        // The host leaves a size out of the customisations: it is here all the same, and the window says why it is not there.
        host = new K2C1Host(); w = HandWindow(host, solve: false, settings: folder); w.Tune(a => a.SetDisplayScale(1.25)); w.Overlay.Settings!.Keep(w.Look); host.Dropped = "[{\"place\":\"theme.scale\",\"code\":\"scale\",\"message\":\"it is not in use\"}]"; w.Keep("theme.scale");
        Equal(w.Said[^1], (here + ": Display scale; it is not in use", true)); OwnChange size = w.Overlay.Own().Single(change => change.Place == "theme.scale"); Equal((size.Note, size.CanKeep, w.Look.DisplayScale), (here + ": it is not in use", false, 1.25), "a size that cannot be customised"); w.Keep("theme.scale"); Equal(w.Notice, here + ": it is not in use");
        // The question of a close names a tuning that was tried only where the next start does not have it.
        Check(Repo(SettingsWindow + "ShellAdapters.Services.cs").Contains("tuning.Model.Pending && ShellAdapters.Overlay.Session.Settings?.Brings(\"theme.knob\") != true)", StringComparison.Ordinal), "a tried tuning is named as lost");
    }

    // A value that this program does not know is neither used nor thrown away; a place of another form is put aside as any other.
    private static void SettingsALookThatDoesNotReadStopsNothing()
    {
        using var folder = new TestFolder(); const string file = """{"format":"magic600-own-settings","version":1,"look":{"theme":"retired","scale":"1.25","scene":"later","density":"comfortable","contrast":"high","glow":"soft"}}""";
        File.WriteAllText(SettingsFile(folder), file); var w = HandWindow(new K2C1Host(), solve: false, settings: folder); OwnSettings own = w.Overlay.Settings!;
        Equal((own.Line, w.Look.Store()), (null, SettingsLook().Store().Replace("scale=1", "scale=1.25", StringComparison.Ordinal)), "what it can read"); w.Tune(a => a.SetDisplayScale(1.5)); own.Keep(w.Look);
        Sequence(SettingsLines(folder), new[] { "contrast=high", "density=comfortable", "glow=soft", "scale=1.5", "scene=later", "theme=retired" }, "a line is lost");
        foreach (string odd in new[] { "3", "[]", "{\"theme\":7}" })
        {
            File.WriteAllText(SettingsFile(folder), file[..file.IndexOf("{\"theme", StringComparison.Ordinal)] + odd + "}"); own = new OwnSettings(folder.Path); Check(own.Line?.Contains("set-aside", StringComparison.Ordinal) == true && !File.Exists(SettingsFile(folder)), odd + ": " + own.Line);
        }
    }
}
