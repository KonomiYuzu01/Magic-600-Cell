using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using Godot;

namespace Magic600.Chrome;

// B15 (ADR-D02.20, .21, .23, .24, .30): the host's tint channel. The bound state's contact graph and pose ids give each
// domain its class (sticky by domain id through the class memory, kept with the view state) and each piece its tint
// bytes; the legend with its counts shows on both view borders while a mode is on. The renderer draws the bytes
// (the shell's ShellTint); this side keeps the mode, the classes and the focus layer's members.
public sealed partial class JumbleHost
{
    // The bound state's contact graph and pose ids (each piece's pose row), with the state digest the ids belong to.
    public ContactGraph? Contact { get; private set; }
    public IReadOnlyList<int>? PoseOf { get; private set; }
    private string poseDigest = "";
    // The class memory, and the classes of the bound state's domains (null without a graph for the bound state).
    public ContactClasses ClassMemory { get; private set; } = new();
    public IReadOnlyList<int>? Classes { get; private set; }
    public IReadOnlyList<TintLegendEntry> TintLegend { get; private set; } = Array.Empty<TintLegendEntry>();
    public string TintLine { get; private set; } = "";
    // The mode, the classes or the pose ids changed: the renderer sends the bytes again.
    public event Action? TintChanged;
    private (TintMode, PoseStyle?, IReadOnlyList<int>?, IReadOnlyList<int>?) drawnTint;
    private readonly Dictionary<(int Cap, string Field), bool[]?> pieceMasks = new();
    public Func<byte[]?>? FilterMoving { private get; set; }

    // The mode drawn: the researcher's, else the entry slot's armed contact classes, and none while Jumble is off.
    public TintMode Tint => Source.State.Mode ? JumbleTint.Mode(Settings) : TintMode.None;

    // The pose ids are the bound state's.
    private bool PosesFit => PoseOf != null && Style != null && poseDigest == Style.Digest && PoseOf.Count > 0;

    private void WireTint()
    {
        Settings.Changed += key => { if (key is JumbleTint.ModeKey or EntrySlot.ContactClasses) Retint(); };
        Source.Changed += _ => Retint();
        Naming.Changed += _ => Safe.Raise(TintChanged);
    }

    // The bound state's contact graph and pose ids (the shell reads them at each binding).
    public void SetContact(ContactGraph? contact, IReadOnlyList<int>? poses, string posesDigest)
    {
        Contact = contact; PoseOf = poses; poseDigest = posesDigest;
        pieceMasks.Clear();
        Reclass();
        Reoverlay();
    }

    // Another solve is open, or a reopened one: the class memory that is kept with it, then the bound state's classes from it.
    public void TakeClasses(ContactClasses memory)
    {
        ClassMemory = memory;
        Reclass();
    }

    // The palette row: a mode, or without one the next mode after the one drawn.
    public void SetTint(string? argument) =>
        JumbleTint.Set(Settings, JumbleTint.Parse(argument) ?? (TintMode)(((int)JumbleTint.Mode(Settings) + 1) % JumbleTint.Words.Count));

    // The bound state's classes, from the memory, which then remembers them (ADR-D02.21); a graph made for another
    // state gives none.
    private void Reclass()
    {
        Classes = null;
        if (Style != null && Contact != null && Contact.Digest == Style.Digest && Contact.Domains == Style.Domains.Count)
        {
            Classes = ClassMemory.Assign(Contact, Style.Domains);
            Settings.Set(JumbleTint.MemoryKey, ClassMemory.Save());
        }
        Filter?.BindPieces(PosesFit ? PoseOf : null, ReadFilterField);
        Retint();
    }

    // The legend for the mode drawn, on both borders, and the bytes again when what they draw changed. D02-18: the
    // legend reads what TintBytes draws; at a head with no bound pose rows, or pose ids that are not its own, a mode
    // that is on says it is not drawn there, never a blank line. Each binding (a twist's or a repair's new head)
    // recomputes it.
    private void Retint()
    {
        TintMode mode = Tint;
        TintLegend = PosesFit ? JumbleTint.Legend(mode, Style!, Classes) : Array.Empty<TintLegendEntry>();
        TintLine = PosesFit ? JumbleTint.Line(mode, TintLegend, Classes != null) : JumbleTint.Unavailable(mode, Style != null, NoNumbers());
        Legends();
        var now = (mode, Style, Classes, PoseOf);
        if (now == drawnTint) return;
        drawnTint = now;
        Safe.Raise(TintChanged);
    }

    // The tint bytes per piece on the outline and the fill channels, null where the mode draws nothing there.
    public (byte[]? Outline, byte[]? Fill) TintBytes()
    {
        TintMode mode = Tint;
        if (mode == TintMode.None || Style is not { } style || !PosesFit) return (null, null);
        var (outline, fill) = JumbleTint.PerPose(mode, style, Classes);
        return (outline.Any(b => b != 0) ? JumbleTint.PerPiece(outline, PoseOf!) : null, fill.Any(b => b != 0) ? JumbleTint.PerPiece(fill, PoseOf!) : null);
    }

    // The focused predicate's members, piece by piece, for the renderer's dim set; null where these layers focus
    // nothing the host can draw (no bound pose ids, a layer that does not read here).
    public Func<int, bool>? FocusMember(FocusLayers layers)
    {
        if (layers.Focused is not string id || Style is not { } style || !PosesFit) return null;
        if (id == PieceFilterModel.LayerId) return Filter?.Member();
        IReadOnlyList<int> poses = PoseOf!;
        bool[]? rows = id switch
        {
            JumbleFocus.Domain when style.DomainIndex(domainShown) is int d => Enumerable.Range(0, style.RowCount).Select(i => style.RowDomain(i) == d).ToArray(),
            JumbleFocus.Height when heightShown is int k => Enumerable.Range(0, style.RowCount).Select(i => style.RowHeight(i) >= k).ToArray(),
            _ => null,
        };
        if (rows != null) return piece => rows[poses[piece]];
        if (id == JumbleFocus.Straddlers)
        {
            if (!Samples)
            {
                if (Naming.Named is int liveCap && map.Class(liveCap) == CapClass.Blocked && LiveStraddlers?.Invoke(liveCap) is { Count: > 0 } listed)
                {
                    var liveSet = listed as IReadOnlySet<int> ?? new HashSet<int>(listed);
                    return piece => liveSet.Contains(piece);
                }
                return null;
            }
            if (PieceMask(Naming.Named, "straddlers") is { } set) return piece => set[piece];
        }
        return null;
    }

    // Certified per-piece masks for the bound sample. An absent mask differs from a known empty set.
    private bool[]? PieceMask(int? cap, string field)
    {
        if (cap is not int id || !PosesFit) return null;
        if (pieceMasks.TryGetValue((id, field), out var mask)) return mask;
        if (RecordSource?.Invoke(id) is { } record)
        {
            using JsonDocument document = JsonDocument.Parse(record);
            mask = JumbleOverlay.Mask(document.RootElement, field, PoseOf!.Count);
        }
        return pieceMasks[(id, field)] = mask;
    }

    private Func<int, bool>? ReadFilterField(FilterExpr.PieceField field)
    {
        int? cap = field.Cap ?? Naming.Named;
        switch (field.Name)
        {
            case "class" when Classes is { } classes && Style is { } style && PoseOf is { } poses:
                return p => field.Comparison!.Matches(classes[style.RowDomain(poses[p])]);
            case "moved":
                if (Scrub.Row != null) return Overlay.Moving is { } step ? p => step[p] : null;
                if (FilterMoving?.Invoke() is { } preview) return p => preview[p] != 0;
                return null;
            case "straddler":
                if (PieceMask(cap, "straddlers") is { } straddlers) return p => straddlers[p];
                return PieceMask(cap, "inside") != null ? _ => false : null;
            case "inside-a-cap":
            case "rim":
                return PieceMask(cap, field.Name == "rim" ? "rim" : "inside") is { } mask ? p => mask[p] : null;
            default:
                // The samples hold off-grip seam counts, without per-piece ownership.
                return null;
        }
    }

    // CR-14's domain row: one domain at full colour, the others dimmed. A view whose cycle shows everything dims.
    private void DimOthers()
    {
        foreach (FocusLayers layers in Layers)
            if (layers.Focused == JumbleFocus.Domain && layers.Inactive == InactiveMode.Normal) layers.Cycle();
    }

    // The legend row on Global's and Local's borders while a mode is on; Local draws the same tint for its cap. A solver's start
    // has it on Global alone (JumbleTint.Stands).
    private void Legends()
    {
        if (!GodotObject.IsInstanceValid(frame)) return;
        foreach (ViewFrame? view in Samples ? new[] { frame.Global, frame.Local } : new[] { frame.Global })
        {
            if (view == null || !GodotObject.IsInstanceValid(view)) continue;
            TintLegendRow? row = view.Readouts.GetNodeOrNull<TintLegendRow>(TintLegendRow.NodeName);
            if (Samples ? !JumbleTint.LegendKept(Tint, row != null, TintLine)
                : !JumbleTint.Stands(Tint, TintLegend, Settings.Get(JumbleTint.ModeKey) != null, row != null, NoNumbers() != null))
            {
                if (row != null) { view.Readouts.RemoveChild(row); row.QueueFree(); }
                continue;
            }
            if (row == null) { row = new TintLegendRow(() => frame.Tokens) { SizeFlagsHorizontal = Control.SizeFlags.ExpandFill }; view.Readouts.AddChild(row); }
            row.Show(Tint, TintLegend, TintLine);
        }
    }
}

// The tint legend on a view's border: the mode's title, then each entry's swatch (an outline square for the outline
// modes, a filled one for the height ramp) with its label and its count of pieces. Its line is the legend in words.
public sealed partial class TintLegendRow : HFlowContainer, IFolds
{
    public const string NodeName = "JumbleTintLegend";
    private readonly Func<TokenSet> tokens;
    public string Line { get; private set; } = "";
    // SF6 (27 Nov 2026): the row's title and entry groups stay between shows. A legend of the same shape (entries, each
    // one's parts and their widest forms, swatch kind and size) changes its words and colours in place, and one with
    // no entries drawn hides its groups; a bind rebuilt 20-80 of these nodes at each twist before (G1: 7-19 ms of
    // Godot's layout after the frame's submission).
    private Label? title;
    private string shape = "";
    private readonly List<(HBoxContainer Group, TintSwatch Swatch, List<Label> Labels)> groups = new();

    public TintLegendRow(Func<TokenSet> tokens)
    {
        Name = NodeName; this.tokens = tokens; MouseFilter = MouseFilterEnum.Pass;
    }

    public void Fold(bool on) => Visible = !on;

    public void Show(TintMode mode, IReadOnlyList<TintLegendEntry> entries, string line)
    {
        Line = line; TooltipText = line;
        bool drawn = JumbleTint.Drawn(mode, entries);
        // SF5 (27 Nov 2026): a row with no entries drawn (D02-18: a head with no pose rows now says so in words) keeps
        // the height it had, so the view's opening keeps its size at a twist; a row with entries lays out again from
        // its parts.
        CustomMinimumSize = new Vector2(0, !drawn ? Math.Max(CustomMinimumSize.Y, Size.Y) : 0);
        TokenSet t = tokens();
        Constant(this, "h_separation", t.Px("space.2")); Constant(this, "v_separation", 0);
        if (title == null || !IsInstanceValid(title))
        {
            foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
            groups.Clear(); shape = "";
            title = ChromeWidgets.Text("", "MicroLabel"); AddChild(title);
        }
        title.Text = drawn ? JumbleTint.Title(mode) : line;
        Colour(title, t.C("text.dim"));
        if (!drawn)
        {
            foreach (var (group, _, _) in groups) group.Visible = false;
            return;
        }
        int size = Math.Max(8, t.Px("space.2"));
        bool outline = mode != TintMode.Height;
        List<List<LegendPart>> parts = entries.Select(e => JumbleTint.EntryParts(e).ToList()).ToList();
        string wanted = outline + "/" + size + "/" + t.Px("space.1") + "/"
            + string.Join("|", parts.Select(p => string.Join(",", p.Select(x => x.Widest ?? "-"))));
        if (wanted != shape)
        {
            foreach (var (group, _, _) in groups) { RemoveChild(group); group.QueueFree(); }
            groups.Clear(); shape = wanted;
            foreach (List<LegendPart> entryParts in parts)
            {
                var group = new HBoxContainer { MouseFilter = MouseFilterEnum.Pass };
                group.AddThemeConstantOverride("separation", t.Px("space.1"));
                var swatch = new TintSwatch(t.C("text.dim"), outline, size);
                group.AddChild(swatch);
                AddChild(group);
                var labels = new List<Label>();
                // Each number sits right-aligned in a slot as wide as its widest form (JumbleTint.EntryParts).
                foreach (LegendPart part in entryParts)
                {
                    Label label = ChromeWidgets.Text(part.Text, "MicroLabel");
                    group.AddChild(label); labels.Add(label);
                    if (part.Widest is { } widest)
                    {
                        label.HorizontalAlignment = HorizontalAlignment.Right;
                        label.CustomMinimumSize = new Vector2(ReadoutRow.Width(label, widest), 0);
                    }
                }
                groups.Add((group, swatch, labels));
            }
        }
        for (int i = 0; i < groups.Count; i++)
        {
            var (group, swatch, labels) = groups[i];
            TintLegendEntry entry = entries[i];
            swatch.Colour = entry.Slot != null ? t.C(entry.Slot) : mode == TintMode.OffLattice ? Of(JumbleTint.OffLatticeColour(t)) : t.C("text.dim");
            for (int j = 0; j < labels.Count; j++)
            {
                labels[j].Text = parts[i][j].Text;
                Colour(labels[j], t.C("text.primary"));
            }
            group.Visible = true;
        }
    }

    // A theme override set only when it changes: each set notifies the control's theme again, which lays it out again.
    internal static void Colour(Control control, Color colour)
    {
        if (!control.HasThemeColorOverride("font_color") || control.GetThemeColor("font_color") != colour) control.AddThemeColorOverride("font_color", colour);
    }

    private static void Constant(Control control, string name, int value)
    {
        if (!control.HasThemeConstantOverride(name) || control.GetThemeConstant(name) != value) control.AddThemeConstantOverride(name, value);
    }

    private static Color Of(Rgb c) => new((float)c.R, (float)c.G, (float)c.B);
}

// A legend swatch: an outline square or a filled one.
public sealed partial class TintSwatch : Control
{
    private Color colour;
    private readonly bool outline;

    // SF6: a legend of the same shape recolours its swatches in place.
    public Color Colour
    {
        get => colour;
        set { if (colour != value) { colour = value; QueueRedraw(); } }
    }

    public TintSwatch(Color colour, bool outline, int size)
    {
        this.colour = colour; this.outline = outline;
        CustomMinimumSize = new Vector2(size, size); SizeFlagsVertical = SizeFlags.ShrinkCenter; MouseFilter = MouseFilterEnum.Ignore;
    }

    public override void _Draw()
    {
        var area = new Rect2(Vector2.Zero, Size);
        if (outline) DrawRect(area.Grow(-1), colour, false, 2); else DrawRect(area, colour);
    }
}
