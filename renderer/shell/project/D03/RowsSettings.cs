using System;
using System.Collections.Generic;
using System.IO;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D03;

/// <summary>K2 SM-01 and SM-12: the rows of the program's own settings, sound.set and reward.set, and the file that keeps them
/// (<see cref="OwnSettings"/>). What the rows mean and who may ask for them is <see cref="SettingRows"/>'s. A change is one edit of
/// the appearance, as the panel's own switches make it. A mark's switch hides a drawing only.</summary>
public sealed class RowsSettings : IShellRows
{
    private IReadOnlyDictionary<string, bool>? _cues;

    /// <summary>Writes the settings after a change that is no change of the appearance panel's.</summary>
    internal static Action? Kept { get; private set; }

    /// <summary>B-40: edits contrast, motion or piece buttons; a script's change (<paramref name="asked"/> == null) stays
    /// for this run only, while a change by hand persists.</summary>
    internal static void Edit(string path, UserEvent? asked, AppearancePanel panel, Action<Appearance> change, bool rebuild, bool scene)
    {
        if (asked == null && ShellAdapters.Overlay.Session.Settings is { } own)
        {
            own.Script(path, panel.Look, () => panel.Edit(change, rebuild, scene));
        }
        else
        {
            ShellAdapters.Overlay.Session.Settings?.ByHand(path);
            panel.Edit(change, rebuild, scene);
            Kept?.Invoke();
        }
    }

    /// <summary>Reads the settings and writes them after each change of the appearance, an undo's too. The window lays them
    /// (<see cref="OwnSettings.Lay"/>) once its appearance is followed.</summary>
    internal static OwnSettings Follow(ChromeFrame frame, AppearancePanel appearance, SessionFeed feed, OverlaySession overlay)
    {
        string shipped = appearance.Look.Store();
        var own = new OwnSettings(OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir()))
        {
            Given = () => overlay.InForce == null ? shipped : overlay.Look, Plain = overlay.InForce == null, Sides = frame.Sizes, Parts = frame.Needs ??= new Needs(), Cells = RerunSetting.Window, Window = ShellAdapters.Settings.Window,
        };
        (overlay.Settings, OwnSettings.Sound) = (own, appearance.Look.Sound);
        void Say(string? line)
        {
            if (line == null) return;
            feed.Console.Log(line);
            frame.Say(line, true);
        }
        Say(own.Line);
        // A slider changes the look with every step of the hand: the file gets it once the button is up.
        bool waits = false;
        static bool Held() => Input.IsMouseButtonPressed(MouseButton.Left);
        // The file is written beside the window: a disk takes longer than a picture has.
        Kept = () => { waits = Held(); Say(own.KeepBeside(appearance.Look, !waits)); };
        appearance.Changed += (_, _) => Kept();
        appearance.Look.ButtonNames.Changed += () => Kept?.Invoke();
        frame.Sizes.Changed += () => Kept?.Invoke();
        own.Parts!.Changed += () => Kept?.Invoke();
        RerunSetting.Window.Changed += () => Kept?.Invoke();
        ShellAdapters.Settings.Window.Changed += () => Kept?.Invoke();
        // What is kept in the customisations goes from this file.
        overlay.Changed += () => Kept?.Invoke();
        SceneTree tree = frame.GetTree();
        void Rests() { if (waits && !Held()) Kept?.Invoke(); else Say(own.Told(appearance.Look, !waits)); }
        tree.ProcessFrame += Rests;
        frame.TreeExiting += () =>
        {
            tree.ProcessFrame -= Rests;
            // The last moment for what a held slider, a write on its way or a file that could not be written still owes.
            if ((waits || own.Owes || own.Why != null) && own.Keep(appearance.Look) is { } line) feed.Console.Log(line);
        };
        return own;
    }

    public bool Handles(string command, string? argument) => command is SettingRows.SoundRow or SettingRows.MarksRow && GodotObject.IsInstanceValid(RowsA.Look);

    public string? Unavailable(string command, string? argument) => argument == null ? null : SettingRows.Read(command, argument, Cues).Why;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (SettingRows.Refused(asked) is { } refused)
        {
            RowsA.Frame?.Say(refused, true);
            return;
        }
        if (SettingRows.Read(command, argument, Cues).Change is not { } change) return;
        RowsA.Look!.Edit(change, true, false);
        // The setting is kept for a version that has sounds. A change that is not kept has said so already.
        if (command == SettingRows.SoundRow && ShellAdapters.Overlay.Session.Settings?.Why == null) RowsA.Frame?.Say("Sound is set; " + SettingRows.NoSounds);
    }

    public void Dump(IDictionary<string, object?> line) { }

    // The cues of the table of sound events. Without the table there is none to name.
    private IReadOnlyDictionary<string, bool> Cues => _cues ??= Table();

    private static IReadOnlyDictionary<string, bool> Table()
    {
        try
        {
            string folder = ShellChrome.DesignFolder() ?? throw new IOException("no design folder");
            return SoundTable.Parse(File.ReadAllText(Path.Combine(folder, "sound-events.json")), MotionTable.Parse(File.ReadAllText(Path.Combine(folder, "motion.json")), RowsA.Look!.Look.System)).Cues;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException) { return new Dictionary<string, bool>(); }
    }
}
