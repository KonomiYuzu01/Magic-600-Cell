using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.20 (C13; T2-Q7 (3); D03-C-10, part): each element class has an amount from 0 to 1, set continuously and not
// in three levels. For ADR-D01.46's rule that picking follows visibility, a class at 1 is normal, a class at 0 is
// hidden and a class anywhere between is dimmed: only a class at 1 is picked. The core draws those three states and
// no amount, so a view draws the state of the amount and the control says which, until the core's style table holds
// an amount (K2). The amounts are FocusLayers' own, one set for each view; this file adds the rule, the View
// section's five fields and what a view's style takes from them.
public static class ClassOpacities
{
    public const string Prefix = "view.opacity.";
    // The one class the core draws as a class: the pieces' stickers. The other classes' amounts are kept, and a plan
    // may name them, but nothing draws them yet.
    public const string Drawn = "stickers";
    public const string NotDrawn = "kept, not drawn";
    public const string Tip = "An amount from 0 to 1. The core draws three states until its style table holds an amount: full at 1, hidden at 0 and dimmed between. Only a class at 1 is picked.";

    public static string Field(string layer) => Prefix + layer;

    // The class a View field sets, or null when the field is not a class amount.
    public static string? ClassOf(string field) =>
        field.StartsWith(Prefix, StringComparison.Ordinal) && FocusLayers.Layers.Any(layer => layer.Id == field.Substring(Prefix.Length)) ? field.Substring(Prefix.Length) : null;

    // The state of an amount.
    public static InactiveMode State(double amount) => amount >= 1 ? InactiveMode.Normal : amount <= 0 ? InactiveMode.Hidden : InactiveMode.Dimmed;

    // What the control says beside a class's amount: nothing at 1, the state the scene draws for the class the core
    // draws, and that the amount is only kept for a class it does not.
    public static string? Says(string layer, double amount) =>
        State(amount) is var state && state == InactiveMode.Normal ? null : layer == Drawn ? "drawn " + state.ToString().ToLowerInvariant() : NotDrawn;

    // The View section's five fields, in the layers' order.
    public static readonly IReadOnlyList<ViewFieldSpec> Fields = FocusLayers.Layers
        .Select(layer => new ViewFieldSpec(Field(layer.Id), layer.Name + " opacity", 0, 1, .01) { Says = amount => Says(layer.Id, amount), Tip = Tip }).ToArray();

    // Whether a view's drawn class is under full.
    public static bool Under(FocusLayers? layers) => layers != null && State(layers.ClassOpacity(Drawn)) != InactiveMode.Normal;

    // What a view's style takes: the mode, and whether every piece takes it (a protection conflict still breaks
    // through). The core has one mode for each view, so a class under 1 wins over the focus layer: its state is
    // drawn on every piece, the focus layer's members included, and the focus layer is not drawn until the class is
    // back at 1. No piece of a class under 1 draws full, so none is picked (ADR-D03.20). A full class leaves the
    // focus layer its mode and its members.
    public static (InactiveMode Mode, bool Whole) Style(FocusLayers? layers, InactiveMode focus)
    {
        InactiveMode own = layers == null ? InactiveMode.Normal : State(layers.ClassOpacity(Drawn));
        return own != InactiveMode.Normal ? (own, true) : (focus, false);
    }

    // Binds the View section's amounts to the views' own layers, both ways: an edit under a scope sets the amount in
    // each view the scope writes, and an amount that changed elsewhere (a Local plan's) shows in the section.
    // `layersOf` answers a view's layers by its name ("Global", "Local"), or null.
    public static void Bind(ViewFields views, Func<string, FocusLayers?> layersOf)
    {
        views.Changed += change =>
        {
            if (ClassOf(change.Id) is not { } layer) return;
            foreach (string view in ViewFields.Written(change.Scope)) layersOf(view)?.SetOpacity(layer, change.Value);
        };
        foreach (string view in ViewFields.Views)
        {
            if (layersOf(view) is not { } own) continue;
            own.Changed += () =>
            {
                foreach (var layer in FocusLayers.Layers)
                    if (views.Value(view, Field(layer.Id)) != own.ClassOpacity(layer.Id)) views.Sync(view, Field(layer.Id), own.ClassOpacity(layer.Id));
            };
        }
    }
}
