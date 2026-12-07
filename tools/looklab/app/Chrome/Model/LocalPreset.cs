using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.15 (C11; T2-Q1 (1); D03-C-01, C-05): a Local plan is one named Local preset, and the whole of what a script
// shapes in Local (ADR-D01.40): the framing (whether Local re-frames on a selection, ADR-D01.41), a focus predicate
// (one of the predicate layers Local has), the class opacities, the orbit highlight and, at most, the pending overlay
// of ADR-D01.10. It never names the pick layer, how the inactive layers show, the camera or a view field. The default
// plan is the state Local opens in.
public sealed record LocalPreset(string Name, bool AutoFrame = true, string? Focus = null, IReadOnlyDictionary<string, double>? Opacities = null,
    string? Orbit = null, bool Pending = false)
{
    public const string DefaultName = "Default";
    public static LocalPreset Default { get; } = new(DefaultName);

    // An element class's amount under this preset: 1 where the preset does not name the class.
    public double Opacity(string layer) => Opacities != null && Opacities.TryGetValue(layer, out double amount) ? amount : 1;

    // Whether the preset sets what the default plan sets, whatever its name.
    public bool IsDefault => AutoFrame && Focus == null && Orbit == null && !Pending && FocusLayers.Layers.All(layer => Opacity(layer.Id) == 1);

    // Why Local's layers cannot take the preset, or null. It reads only.
    public string? Problem(FocusLayers layers)
    {
        if (string.IsNullOrWhiteSpace(Name)) return "a Local plan needs a name";
        foreach (var (layer, amount) in Opacities ?? new Dictionary<string, double>())
        {
            if (FocusLayers.Layers.All(known => known.Id != layer)) return $"{Name}: no element class is named {layer}";
            if (!(amount >= 0 && amount <= 1)) return $"{Name}: the opacity of {layer} must be from 0 to 1";
        }
        if (Focus != null && layers.Predicates.All(predicate => predicate.Id != Focus)) return $"{Name}: Local has no focus layer {Focus}";
        if (Orbit != null && !Enumerable.Range(0, OrbitAtlas.Count).Any(orbit => OrbitAtlas.Name(orbit) == Orbit)) return $"{Name}: {BlockKeys.BadOrbit}";
        return null;
    }

    // What the preset sets, in words, part by part: the mark's tooltip and the notice say it.
    public string Words(FocusLayers? layers = null)
    {
        var parts = new List<string> { AutoFrame ? "re-frames on a selection" : "keeps its framing when the selection changes" };
        if (Focus != null) parts.Add("focus on " + (layers?.Predicates.FirstOrDefault(predicate => predicate.Id == Focus)?.Label ?? Focus));
        foreach (var layer in FocusLayers.Layers)
            if (Opacity(layer.Id) != 1) parts.Add($"{layer.Name.ToLowerInvariant()} at {(Opacity(layer.Id) * 100).ToString("0", CultureInfo.InvariantCulture)}%");
        if (Orbit != null) parts.Add(Orbit + " highlighted");
        if (Pending) parts.Add("the pending overlay on");
        return string.Join("; ", parts);
    }
}

// The plan Local has now. Setting a plan is all or nothing: a preset Local cannot take is refused in words and changes
// nothing. One row restores the default plan (CR-D03-12). The pick layer and the inactive mode are the solver's own
// and no plan touches them.
public sealed class LocalPlans
{
    public const string DefaultRow = "view.local.plan.default";
    public const string Glyph = "mark.autoframe";
    public const string AlreadyDefault = "Local already has the default plan";
    // The sample plan and the sample script entry that sets it (layout.6cs).
    public const string OrbitStudyName = "Orbit study", OrbitStudyRow = "script.layout.orbit_plan";

    private readonly FocusLayers layers;
    public LocalPlans(FocusLayers layers) { this.layers = layers; }

    // The host's framing rule, where the host frames Local by the selection; without one the preset keeps the choice.
    public LocalPlan? Framing { get; set; }
    public LocalPreset Current { get; private set; } = LocalPreset.Default;
    public event Action? Changed;

    public string? Set(LocalPreset preset)
    {
        if (preset.Problem(layers) is { } problem) return problem;
        if (Framing != null) Framing.AutoFrame = preset.AutoFrame;
        foreach (var layer in FocusLayers.Layers)
            if (layers.ClassOpacity(layer.Id) != preset.Opacity(layer.Id)) layers.SetOpacity(layer.Id, preset.Opacity(layer.Id));
        if (layers.Focused != preset.Focus) layers.Focus(preset.Focus);
        if (layers.Orbit != preset.Orbit) layers.Highlight(preset.Orbit);
        Current = preset;
        Safe.Raise(Changed);
        return null;
    }

    // Whether Local is in the default plan's state now: the plan in force is the default and nothing it covers was
    // changed since by hand.
    public bool AtDefault => Current.IsDefault && (Framing?.AutoFrame ?? true) && layers.Focused == null && layers.Orbit == null
        && FocusLayers.Layers.All(layer => layers.ClassOpacity(layer.Id) == 1);

    // The restore row: why it has nothing to do, or null.
    public string? RestoreReason(string? argument) => argument != null ? "nothing to do for " + argument : AtDefault ? AlreadyDefault : null;

    public string? Restore() => Set(LocalPreset.Default);

    // The plan's mark on Local's frame: none under the default plan.
    public LinkMark? Mark => Current.IsDefault ? null
        : new LinkMark(Glyph, "plan: " + Current.Name, "accent.strong", $"Local plan {Current.Name}: {Current.Words(layers)}. \"Default Local plan\" restores the default.");

    // The sample plan of a working orbit: a study of one orbit that holds its framing, lets the cells and the axes
    // recede and highlights the orbit. Sample data: the product's plans come from scripts (K2's .6cs binding).
    public static LocalPreset OrbitStudy(string orbit) =>
        new(OrbitStudyName, AutoFrame: false, Opacities: new SortedDictionary<string, double>(StringComparer.Ordinal) { ["axes"] = .2, ["cells"] = .4 }, Orbit: orbit);
}
