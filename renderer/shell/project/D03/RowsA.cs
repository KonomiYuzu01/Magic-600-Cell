using System.Collections.Generic;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>Track A's rows (registry and reach), with D02 on.</summary>
/// <remarks>
/// A1 (D03-P-29, D03-P-27, D03-P-24): the shell's History dock acts on the history it shows, and the commit bar commits a
/// presented preview through the command table's operation.execute (PV-7). The dock's own view rows (CR-D03-3's
/// history.show and history.entry.toggle) are carried out here on the shell's dock; ShellChrome sends a press in the dock
/// here first, so in sample mode it never reaches the sample's History. The constructor does nothing: ShellChrome hands
/// over the dock and the preview once it has made them.
/// </remarks>
public sealed class RowsA : IShellRows
{
    /// <summary>CR-D03-3: the History draft rows, registered with D02 on wherever the shell's History dock shows.</summary>
    public static readonly string[] HistoryDrafts = new[] { "history.show", "history.entry.toggle", "layout.roll" };

    /// <summary>CR-D03-4: the older draft rows A7 registers with D02 on outside sample mode.</summary>
    public static bool OlderDrafts(string id) => id == "session.branch.replay" || id.StartsWith("preview.side.", System.StringComparison.Ordinal);

    /// <summary>A7 (D03-P-02): applies a key set file, a sample keymap file under design/keymaps/, as one layout step.</summary>
    public const string KeymapFileRow = "file.keymap.apply";

    /// <summary>The key sets loaded here, by name, once ShellChrome has loaded them.</summary>
    internal static System.Func<IReadOnlyList<string>?>? KeySetNames { get; set; }

    /// <summary>Applies the key set of that name as one layout-history step; ShellChrome's.</summary>
    internal static System.Action<string>? ApplyKeySet { get; set; }

    /// <summary>A15 (ADR-D03.47): opens a radial menu at the pointer; ShellChrome's, once it has made the overlay.</summary>
    internal static System.Action<RadialMenu>? OpenRadial { get; set; }

    /// <summary>A18 (ADR-D03.49): opens the radial drag editor on a radial menu of the keymap; ShellChrome's.</summary>
    internal static System.Action<string>? OpenRadialEditor { get; set; }

    /// <summary>The key set a file argument names: its file name without the extension (keymaps/left-hand.json is left-hand).</summary>
    public static string? KeySetOf(string? argument) =>
        argument is { Length: > 0 } file ? System.IO.Path.GetFileNameWithoutExtension(file.Replace('\\', '/').Split('/')[^1]) : null;

    /// <summary>The command table's commit of a presented preview, which the commit bar raises (PV-7).</summary>
    public const string CommitRow = "operation.execute";

    /// <summary>The user event a press in the shell's History dock carries.</summary>
    public static readonly UserEvent DockPress = UserEvent.Click("History");

    /// <summary>The shell's History dock, once ShellChrome has made it.</summary>
    internal static HistoryPanel? Dock { get; set; }

    /// <summary>CR-D03-1 (A3, PV-9): high contrast as a palette row with no key; on, off, or none to toggle.</summary>
    public const string ContrastRow = "appearance.high_contrast.set";

    /// <summary>The shell's Appearance panel, once ShellChrome has made it.</summary>
    internal static AppearancePanel? Look { get; set; }

    /// <summary>A8 (D03-L-04): the shell's key map, whose disclosure keyboard.disclosure.set turns on or off.</summary>
    internal static KeyMapPanel? Keys { get; set; }

    /// <summary>A19 (ADR-D03.9; CR-D03-16): the settings the palette's group lists, and what shows one: its panel
    /// opened at its live control.</summary>
    internal static System.Func<IReadOnlyList<Setting>>? Settings { get; set; }
    internal static System.Action<Setting>? ShowSetting { get; set; }

    /// <summary>The shell's preview of a repair (D02 on, outside sample mode), once ShellChrome has attached it.</summary>
    internal static ShellPreview? Presented { get; set; }

    /// <summary>A13 (ADR-D03.7; CR-D03-5): the rows the layout keys run with D02 on: the command table's work.layout.set
    /// for a named layout ("layout:solve"), and two toggle rows for focus mode and the maximised pair. Each is a step of
    /// the layout history; none is workspace.set, whose undo class is the session's.</summary>
    public const string LayoutRow = "work.layout.set", FocusRow = "layout.focus.toggle", MaximiseRow = "layout.maximise.toggle";

    /// <summary>The D03 key overlay, an override file applied over the default keymap with D02 on (ADR-D03.7, .50).</summary>
    public const string KeyOverlay = "keymap-d03.json";

    /// <summary>The shell's frame, whose layout the layout rows change.</summary>
    internal static ChromeFrame? Frame { get; set; }

    /// <summary>The layout a work.layout.set argument names ("layout:solve" is solve), or null.</summary>
    public static string? LayoutOf(string? argument) =>
        argument != null && argument.Length > 7 && argument.StartsWith("layout:", System.StringComparison.Ordinal) ? argument.Substring(7) : null;

    /// <summary>The frame of the shell that handed its state over last.</summary>
    internal static object? Owner { get; set; }

    /// <summary>Lets go of everything ShellChrome handed over, when its frame leaves the tree, so no row reaches a shell
    /// that is gone; an older frame leaving the tree leaves a newer shell's state alone (as ShellPreview's active).</summary>
    internal static void Forget(object frame)
    {
        if (!ReferenceEquals(Owner, frame))
        {
            return;
        }
        Owner = null; Dock = null; Look = null; Keys = null; Presented = null; KeySetNames = null; ApplyKeySet = null; Frame = null; OpenRadial = null; OpenRadialEditor = null;
        Settings = null; ShowSetting = null;
        RowsC.Forget();
    }

    /// <summary>Whether twists join the Draft's active phase now; null where there is no Draft (no sample data).</summary>
    private static bool? DraftRoute() => RowsC.Sample?.Invoke() is { } mount ? mount.Solve.Draft.Route == InputRoute.Draft : null;

    public bool Handles(string command, string? argument) => command switch
    {
        "history.show" or "history.entry.toggle" => GodotObject.IsInstanceValid(Dock),
        CommitRow => Presented != null,
        ContrastRow => GodotObject.IsInstanceValid(Look),
        KeyDisclosure.Row => GodotObject.IsInstanceValid(Keys),
        KeymapFileRow => ApplyKeySet != null,
        LayoutRow or FocusRow or MaximiseRow => GodotObject.IsInstanceValid(Frame),
        // A15, A16 (ADR-D03.47, .48): the Grip frame radial with the row its entries run, and the twist radial.
        GripFrame.RadialRow or GripFrame.PathRow or GripFrame.TwistRadialRow => OpenRadial != null,
        // A17 (ADR-D03.49): the table's radial.edit, wherever the shell opens radial menus.
        RadialEdits.Row => OpenRadial != null,
        // A19 (ADR-D03.9): a setting's row opens its panel at its control.
        SettingsList.Row => Settings != null,
        // A14 (ADR-D03.30): the core loop's key rows run on the sample's blocks, in sample mode.
        _ when BlockKeys.Handles(command) => RowsC.Sample?.Invoke() != null,
        // A23 (D03-L-09): the typed orbit jump is armed on the sample's rail.
        ArmedJump.Row => RowsC.Sample?.Invoke()?.Solve.Rail != null,
        _ => false,
    };

    public string? Unavailable(string command, string? argument) => command switch
    {
        // LabDemo's own words for the sample History's row.
        "history.entry.toggle" when argument == null => "it needs the id of an entry",
        CommitRow => Presented?.Unavailable(ShellPreview.CommitRow),
        // Look Lab's words for an argument a row does not take.
        ContrastRow when argument is not (null or "on" or "off") => "nothing to do for " + argument,
        KeyDisclosure.Row => KeyDisclosure.Unavailable(argument),
        // The shell's own words for a row that needs an argument, and the key sets' for a name they do not hold.
        KeymapFileRow when argument == null => "it needs an argument; choose one of its rows",
        KeymapFileRow => KeySets.Unavailable(KeySetNames?.Invoke(), KeySetOf(argument)),
        // C20 (ADR-D03.6): a prepared layout is applied by its preview's id, never by a name.
        LayoutRow when LayoutPreviews.IdOf(argument) is { } previewed => GodotObject.IsInstanceValid(Frame) && Frame!.Previews is { } held ? held.ApplyReason(previewed) : LayoutPreviews.NoPreview,
        LayoutRow when LayoutOf(argument) == null => "it needs an argument; choose one of its rows",
        FocusRow or MaximiseRow when argument is not (null or "on" or "off") => "nothing to do for " + argument,
        // The radial needs the grip, which is the live Jumble session's; a path says why it cannot run, the present
        // frame's that it is already set.
        GripFrame.RadialRow => !ShellGrip.Model.Ready ? GripFrame.NeedsSession : argument == null ? null : "nothing to do for " + argument,
        GripFrame.PathRow => ShellGrip.Model.PathReason(argument),
        // A16: the twist radial is offered in Draft only, and the Draft is the sample's.
        GripFrame.TwistRadialRow => ShellGrip.Model.TwistRadialReason(DraftRoute(), argument),
        SettingsList.Row => SettingsList.Reason(Settings?.Invoke(), argument),
        // A17: the edit's own refusal, on the keys the sample store keeps; without that store there is nowhere to keep it.
        RadialEdits.Row => RowsC.Sample?.Invoke() is { } keeper ? keeper.RadialEditReason(argument) : RadialEdits.NoStore,
        // The acceptance run of 8 December 2026 (A9): an orbit lock row reads unavailable, with its reason, where the
        // sample's orbit already has the lock it sets or lacks the lock it lifts.
        _ when BlockKeys.Handles(command) && BlockKeys.ArgumentReason(command, argument) == null && RowsC.Sample?.Invoke() is { } held => BlockKeys.StateReason(command, argument, held.Solve.Demo.State),
        _ when BlockKeys.Handles(command) => BlockKeys.ArgumentReason(command, argument),
        // A23: the rail says an armed jump, so the row needs the rail on screen.
        ArmedJump.Row => ArmedJump.Reason(argument, RowsC.Sample?.Invoke()?.Solve.Rail is { } shown && shown.IsVisibleInTree()),
        _ => null,
    };

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        switch (command)
        {
            case "history.show" when GodotObject.IsInstanceValid(Dock): Dock!.Show(argument == "layout"); break;
            case "history.entry.toggle" when argument != null && GodotObject.IsInstanceValid(Dock): Dock!.Toggle(argument); break;
            // The preview's own commit path, with the user event that asked: the palette passes none, so it never commits.
            case CommitRow: Presented?.Execute(ShellPreview.CommitRow, argument, asked); break;
            case KeyDisclosure.Row when GodotObject.IsInstanceValid(Keys): Keys!.Disclosure.Set(argument); break;
            case KeymapFileRow when KeySetOf(argument) is { } name: ApplyKeySet?.Invoke(name); break;
            // C20: Apply of a prepared layout, the solver's action: one named step of the layout history.
            case LayoutRow when LayoutPreviews.IdOf(argument) is { } previewed && GodotObject.IsInstanceValid(Frame): RowsC.ApplyPreview(Frame!, previewed); break;
            // A13: the frame's own layout change, which its layout history records; no session step is made.
            case LayoutRow when LayoutOf(argument) is { } layout && GodotObject.IsInstanceValid(Frame):
                if (!Frame!.SelectWorkspace(layout)) Frame.Say("No layout is named " + layout, true);
                break;
            // A15: the radial is made from the present frame each time it opens, so its sectors and digits follow it. A
            // path carries out the table's grip.select: it hands over the cap and the frame it stands for now as numbers.
            case GripFrame.RadialRow when ShellGrip.Model.Radial() is { } menu: OpenRadial?.Invoke(menu); break;
            case GripFrame.PathRow when ShellGrip.Model.Selection(argument) is { } to:
                if (ShellGrip.Select(to.Cap, to.Frame) is { } refused && GodotObject.IsInstanceValid(Frame)) Frame!.Say(refused, true);
                break;
            // A16: each entry runs the table's operation.phase.append_twist with its twist, as a twist key's row does.
            case GripFrame.TwistRadialRow when ShellGrip.Model.TwistRadial() is { } twists: OpenRadial?.Invoke(twists); break;
            // A17: one layout-history step on the sample store, which says what the edit did.
            // A18: with the radial alone the row opens that menu's editor, where each gesture is one such edit.
            case RadialEdits.Row when RowsC.Sample?.Invoke() is { } keeper && RadialEdits.Opens(keeper.Scripts.Keys, argument, out _) is { } opened: OpenRadialEditor?.Invoke(opened); break;
            case RadialEdits.Row: RowsC.Sample?.Invoke()?.EditRadial(argument); break;
            // A19: the setting's panel opens at its live control.
            case SettingsList.Row when SettingsList.Named(Settings?.Invoke(), argument) is { } setting: ShowSetting?.Invoke(setting); break;
            case FocusRow when GodotObject.IsInstanceValid(Frame): Frame!.Model.SetFocusMode(argument == null ? !Frame.Model.FocusMode : argument == "on"); break;
            case MaximiseRow when GodotObject.IsInstanceValid(Frame): Frame!.Model.SetPairMaximised(argument == null ? !Frame.Model.PairMaximised : argument == "on"); break;
            // A14: the sample's solving surface carries the row out and says what it did, or why not.
            case var blockKey when BlockKeys.Handles(blockKey): RowsC.Sample?.Invoke()?.BlockKey(command, argument); break;
            // A23: the next two digits are the rail's, and Esc lets go.
            case ArmedJump.Row: RowsC.Sample?.Invoke()?.Solve.Rail?.Arm(); break;
            // As the Appearance panel's own control and the gallery's ask do: one appearance edit, kept in the layout history.
            case ContrastRow when GodotObject.IsInstanceValid(Look): RowsSettings.Edit("high_contrast", asked, Look!, a => a.HighContrast = argument == null ? !a.HighContrast : argument == "on", true, false); break;
        }
    }

    /// <summary>E11 (D03-T-08): what the frame draws and no word says. A dump holds only what is on screen (section 2,
    /// D1): the density and high contrast are the ones the frame's tokens were resolved with, and the route is the
    /// Draft line's lit mark, written only while the sample's Draft line is shown. D1's screen text already reads
    /// what the key map and the palette draw, the disclosed key's word "new" included. The opened commands, the used
    /// keys and the palette's use counts are drawn nowhere, so they stay out of the dump.</summary>
    public void Dump(IDictionary<string, object?> line)
    {
        if (Frame is not { } frame)
        {
            return;
        }
        var drawn = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
        {
            ["density"] = frame.Tokens.Density,
            ["high_contrast"] = frame.Tokens.HighContrast,
            // A20: the theme family in use, which the frame draws in and no word says.
            ["theme"] = frame.Tokens.Theme.Id,
        };
        if (RowsC.Sample?.Invoke() is { } mount && mount.Solve.Line.IsVisibleInTree())
        {
            drawn["route"] = mount.Solve.Draft.Route == InputRoute.Draft ? "Draft" : "Direct";
        }
        line["a"] = drawn;
    }
}
