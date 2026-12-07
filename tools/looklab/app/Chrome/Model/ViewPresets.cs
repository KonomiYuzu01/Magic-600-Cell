using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.18 (C12; T2-Q4 (1); D03-C-10, part): a view preset is a named set of view definitions that a row applies.
// Global's presets are its charts (the CR-14 rows view.preset.global.*) and Local's are its plans (C11). An entry is
// a name and the row that applies it, and nothing else: no entry names the pick layer (ADR-D03.19).
public sealed record ViewPresetEntry(string Name, string Command, string? Argument = null);

// What each view offers now, and the three ways a preset is called: the radial menu on a held key (the draft row
// view.preset.radial, CR-D03-12), the preset's own palette row, and the switcher on the view's border, which shows the
// present preset's name. The host says what a view offers; a view the host says nothing of offers none.
public sealed class ViewPresets
{
    public const string RadialRow = "view.preset.radial";
    public const string Global = "global", Local = "local";
    public const string Chain = "projection chain";
    public const string NoPresets = "this view offers no presets here";

    public sealed record Offer(IReadOnlyList<ViewPresetEntry> Entries, string? Present)
    {
        public static Offer None { get; } = new(Array.Empty<ViewPresetEntry>(), null);
    }

    private readonly Dictionary<string, Func<Offer>> offers = new(StringComparer.Ordinal);

    public void Give(string view, Func<Offer> offer) => offers[view] = offer;
    public Offer Of(string view) => offers.TryGetValue(view, out Func<Offer>? offer) ? offer() : Offer.None;

    // Raised by the host when a view's present preset may have changed: the switchers read their names again.
    public event Action? Changed;
    public void Refresh() => Safe.Raise(Changed);

    // The switcher's words and tooltip. A view that shows none of its presets says so.
    public static string Words(Offer offer) => "preset: " + (offer.Present ?? "none");
    public static string Tip(string viewName, Offer offer) => offer.Entries.Count == 0
        ? $"{viewName} offers no presets here"
        : $"{viewName} shows the preset {offer.Present ?? "none"}. Press for its presets: {string.Join(", ", offer.Entries.Select(entry => entry.Name))}. A preset never changes the pick layer.";

    // The radial menu of a view's presets, each entry the preset's own row; none where the view offers no preset.
    public RadialMenu? Radial(string view, string viewName)
    {
        Offer offer = Of(view);
        return offer.Entries.Count == 0 ? null
            : new RadialMenu(RadialRow, viewName + " presets", offer.Entries.Select(entry => new RadialEntry(entry.Command, entry.Argument, entry.Name)).ToArray());
    }

    public string? RadialReason(string view, string? argument) => argument != null ? "nothing to do for " + argument : Of(view).Entries.Count == 0 ? NoPresets : null;

    // Global's charts as presets: the projection chain, the ring sheet and the Hopf rings, by the CR-14 rows. `chart` is
    // the chart Global's border names, or null on the chain.
    public static Offer Charts(string? chart) => new(new[]
    {
        new ViewPresetEntry(Chain, JumbleViews.ChainRow), new ViewPresetEntry(JumbleViews.RingSheet, JumbleViews.SheetRow),
        new ViewPresetEntry(JumbleViews.HopfRings, JumbleViews.RingsRow),
    }, chart ?? Chain);

    // Local's plans as presets: the default plan's row, and the sample plan of the working orbit through its script.
    public static Offer Plans(LocalPlans plans) => new(new[]
    {
        new ViewPresetEntry(LocalPreset.DefaultName, LocalPlans.DefaultRow), new ViewPresetEntry(LocalPlans.OrbitStudyName, LocalPlans.OrbitStudyRow),
    }, plans.Current.Name);
}

// ADR-D03.19 (C12; T2-Q7; D03-C-08): the pick layer changes only by its own key. Its mark stands in the slot
// pick.layer of the view's frame and changes once at each change, and the view's status line names the layer.
public static class PickLayer
{
    public const string Slot = "pick.layer";

    public static (string Id, string Key, string Icon, string Name) Of(FocusLayers layers) => FocusLayers.Layers.First(layer => layer.Id == layers.Pick);

    public static ViewMark Mark(FocusLayers layers)
    {
        string name = Of(layers).Name.ToLowerInvariant();
        return new ViewMark(Of(layers).Icon, name, "text.dim", $"A click picks {name} in this view. The layer's own key changes it; no preset does.");
    }

    public static string Status(FocusLayers layers) => "picks " + Of(layers).Name.ToLowerInvariant();

    // The layer keys: 6 to 0 in the layers' order, and F10 for the cycle of how the other layers show (ADR-D01.46).
    public static string KeyOf(string id) => id == "cycle" ? "F10"
        : ((FocusLayers.Layers.ToList().FindIndex(layer => layer.Id == id) + 6) % 10).ToString(System.Globalization.CultureInfo.InvariantCulture);
}
