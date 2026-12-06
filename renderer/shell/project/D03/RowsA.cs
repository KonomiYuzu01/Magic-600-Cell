using System.Collections.Generic;
using System.Linq;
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

    /// <summary>A4 (D03-L-08): the shell's palette, which holds the solver's own uses and pins for the session.</summary>
    internal static PaletteModel? Palette { get; set; }

    /// <summary>The shell's preview of a repair (D02 on, outside sample mode), once ShellChrome has attached it.</summary>
    internal static ShellPreview? Presented { get; set; }

    public bool Handles(string command, string? argument) => command switch
    {
        "history.show" or "history.entry.toggle" => GodotObject.IsInstanceValid(Dock),
        CommitRow => Presented != null,
        ContrastRow => GodotObject.IsInstanceValid(Look),
        KeyDisclosure.Row => GodotObject.IsInstanceValid(Keys),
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
            // As the Appearance panel's own control and the gallery's ask do: one appearance edit, kept in the layout history.
            case ContrastRow when GodotObject.IsInstanceValid(Look): Look!.Edit(a => a.HighContrast = argument == null ? !a.HighContrast : argument == "on", true, false); break;
        }
    }

    /// <summary>A4: the palette's own uses and pins, as the session holds them; nothing else of the palette. A8: the key
    /// map's disclosure, whether it is on and the commands opened and the keys used.</summary>
    public void Dump(IDictionary<string, object?> line)
    {
        if (GodotObject.IsInstanceValid(Keys))
        {
            KeyDisclosure disclosure = Keys!.Disclosure;
            line["disclosure"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
            {
                ["on"] = disclosure.On,
                ["opened"] = disclosure.Opened.OrderBy(id => id, System.StringComparer.Ordinal).ToArray(),
                ["used"] = disclosure.Used.OrderBy(key => key, System.StringComparer.Ordinal).ToArray(),
            };
        }
        if (Palette == null)
        {
            return;
        }
        line["palette"] = new SortedDictionary<string, object?>(System.StringComparer.Ordinal)
        {
            ["pins"] = Palette.Pins.ToArray(),
            ["uses"] = new SortedDictionary<string, int>(Palette.UseCounts.ToDictionary(use => use.Key, use => use.Value), System.StringComparer.Ordinal),
        };
    }
}
