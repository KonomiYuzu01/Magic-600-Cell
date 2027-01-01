using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// A floor plan (ADR-D01.38, .85): where the seats of a room stand in one style. It is a tree of rows and columns with shares of 100; a
// leaf is a seat with its size step (its shape) and its parts, which are tabs where there are several. A seat may stand at a named point of
// another one. A plan places parts and never adds, removes or renames one. The form is that of docs/progress/1.0/k2-style-parts.json, and
// Fit gives what tools/design/check_style_parts.py works out there.

public abstract record PlanNode(string? Mount)
{
    public abstract IEnumerable<PlanNode> Nodes { get; }
    public IEnumerable<PlanLeaf> Leaves() => this is PlanLeaf leaf ? new[] { leaf } : Nodes.SelectMany(node => node.Leaves());
}
public readonly record struct PlanShare(int Share, PlanNode Node);
public sealed record PlanBox(bool Row, IReadOnlyList<PlanShare> Of, string? Mount) : PlanNode(Mount) { public override IEnumerable<PlanNode> Nodes => Of.Select(one => one.Node); }
public sealed record PlanLeaf(string Seat, string Shape, IReadOnlyList<string> Parts, string? Mount) : PlanNode(Mount) { public override IEnumerable<PlanNode> Nodes => Array.Empty<PlanNode>(); }
// What stands at a named point of its base: below it (Z under 0, in a hole that the base leaves free) or on it.
public readonly record struct PlanPoint(string At, int Z, PlanNode Node);
public sealed record PlanOn(PlanNode Base, IReadOnlyList<PlanPoint> On, string? Mount) : PlanNode(Mount) { public override IEnumerable<PlanNode> Nodes => On.Select(one => one.Node).Prepend(Base); }

// One step by which a plan gives way: the seat, and the shape that it takes then.
public readonly record struct PlanStep(string Seat, string To);

public sealed record FloorPlan(string Style, Room Room, bool Jumble, PlanNode Tree, IReadOnlyList<PlanStep> Gives, string Small)
{
    // The seat that a part has here: the plan's, or where the plan does not name it the part's own. With Jumble on the hand is the dial's,
    // and the preview's slider, which a prepared repair needs, stands at the side.
    public string? SeatOf(string part) => Tree.Leaves().FirstOrDefault(leaf => leaf.Parts.Contains(part))?.Seat ?? (Jumble && part == Parts.Stops ? Seats.Aside : Parts.Of(part)?.Seat);
}

// The window's client area in pixels and the size of its text.
public readonly record struct PlanWindow(int Width, int Height, double Text);

// The arrangement that stands: the plan's own tree (Small is "") or a small one, and the steps by which it gave way. Holds is false where
// not even the last step fits; the window then shows it all the same, since a window is never empty.
public sealed record PlanFit(string Small, PlanNode Tree, IReadOnlyList<PlanStep> Given, IReadOnlyDictionary<string, string> Shapes, bool Holds);

// All plans of one style, and the shapes and small plans that they use. What a style lacks comes from Behind, which is `plain`.
public sealed class PlanSet
{
    public const string Drawer = "drawer", Beside = "beside";
    // Between two neighbours, at text size 1; and the share of the window that the seat a room is for keeps.
    public const int Gap = 2;
    public const double MainShare = .4;

    public string Style { get; }
    public PlanSet? Behind { get; }
    // What is wrong with the plans that were left out. It is reported once, and never stops the window.
    public IReadOnlyList<string> Faults { get; }
    private readonly IReadOnlyDictionary<string, IReadOnlyDictionary<string, PartSize>> shapes;
    private readonly IReadOnlyDictionary<string, (PlanNode Tree, IReadOnlyList<PlanStep> Gives)> small;
    private readonly IReadOnlyDictionary<(Room, bool), FloorPlan> plans;

    private PlanSet(string style, PlanSet? behind, IReadOnlyDictionary<string, IReadOnlyDictionary<string, PartSize>> shapes,
        IReadOnlyDictionary<string, (PlanNode, IReadOnlyList<PlanStep>)> small, IReadOnlyDictionary<(Room, bool), FloorPlan> plans, IReadOnlyList<string> faults)
    { Style = style; Behind = behind; this.shapes = shapes; this.small = small; this.plans = plans; Faults = faults; }

    // ----- reading -----

    public static PlanSet Load(string path, PlanSet? behind = null) => Parse(File.ReadAllText(path), behind);

    // The plans of each style from its folder under `design`, over those of `plain`; null for a style that has none, or none that can be read.
    // Nothing that stands in a file goes further than here: what is wrong is reported, once, and the plans of `plain` stand for it.
    public static Func<IPartStyle, PlanSet?> From(string design, Action<string> report)
    {
        var read = new Dictionary<string, PlanSet?>(StringComparer.Ordinal);
        PlanSet? Read(string name, IPartStyle style, PlanSet? behind)
        {
            if (read.TryGetValue(name, out var had)) return had;
            string file = Path.Combine(design, "styles", name, "plans.json"); PlanSet? set = null;
            try { if (File.Exists(file)) set = Load(file, behind).Checked(style); }
            catch (Exception error) { set = null; report($"the plans of the style {name} cannot be used: {error.Message}"); }
            foreach (string fault in set?.Faults ?? Array.Empty<string>()) report($"the style {name}: {fault}");
            return read[name] = set;
        }
        return style => Read(style.Name, style, style.Name == PlainStyle.Id ? null : Read(PlainStyle.Id, style, null));
    }

    // The windows that a plan is tried in before it is used: a large one, a common one, the least, and a large one with large text.
    public static readonly IReadOnlyList<PlanWindow> Tried = Array.AsReadOnly(new PlanWindow[] { new(1920, 1080, 1), new(1280, 720, 1), new(960, 600, 1), new(1920, 1080, 1.5) });
    // These plans without those whose layout breaks a rule that only a layout shows (Places.Faults). They are named among the faults.
    public PlanSet Checked(IPartStyle style)
    {
        var good = new Dictionary<(Room, bool), FloorPlan>(); var faults = Faults.ToList();
        foreach (var (key, plan) in plans)
        {
            string name = $"{Style}, {plan.Room}{(plan.Jumble ? " with Jumble" : "")}", wrong = "";
            foreach (PlanWindow window in Tried)
                foreach (var asked in new[] { null, Third })
                {
                    if (wrong.Length > 0) break;
                    try { wrong = Lay(Fit(plan, window, asked), window, style).Faults().FirstOrDefault() ?? ""; } catch (Exception error) { wrong = error.Message; }
                    if (wrong.Length > 0) faults.Add($"{name}: in a window of {window.Width} by {window.Height}, {wrong}");
                }
            if (wrong.Length == 0) good[key] = plan;
        }
        return new PlanSet(Style, Behind, shapes, small, good, faults);
    }

    // A style's plans.json. `shapes` and `small` may be left out where `behind` has them.
    public static PlanSet Parse(string text, PlanSet? behind = null)
    {
        using JsonDocument d = J.Parse(text);
        JsonElement root = d.RootElement;
        J.Keys(root, "document", new[] { "format", "version", "style" }.Concat(new[] { "shapes", "small" }.Where(key => root.TryGetProperty(key, out _))).Append("plans").ToArray());
        if (J.Text(root, "format") != "magic600-style-plans") throw J.Error("format", "expected magic600-style-plans");
        if (!root.GetProperty("version").TryGetInt32(out int version) || version != 1) throw J.Error("version", "only version 1 is supported");
        return Read(J.Text(root, "style"), root, behind);
    }

    // The plans of one style in a document that has `plans` and, where it says so, `shapes` and `small`.
    public static PlanSet Read(string style, JsonElement root, PlanSet? behind = null)
    {
        var faults = new List<string>();
        var shapes = new Dictionary<string, IReadOnlyDictionary<string, PartSize>>(StringComparer.Ordinal);
        if (root.TryGetProperty("shapes", out JsonElement forms))
            foreach (JsonProperty seat in J.Map(forms, "shapes"))
                shapes.Add(seat.Name, J.Map(seat.Value, seat.Name).ToDictionary(shape => shape.Name, shape => { double[] size = J.Numbers(shape.Value, shape.Name, 2); return new PartSize((int)size[0], (int)size[1]); }, StringComparer.Ordinal));
        PartSize? known(string seat, string shape) => shapes.TryGetValue(seat, out var own) && own.TryGetValue(shape, out PartSize size) ? size : behind?.Size(seat, shape);
        var small = new Dictionary<string, (PlanNode, IReadOnlyList<PlanStep>)>(StringComparer.Ordinal);
        if (root.TryGetProperty("small", out JsonElement less))
            foreach (JsonProperty one in J.Map(less, "small"))
                Whole("small plan " + one.Name, faults, () =>
                {
                    PlanNode tree = Node(one.Value.GetProperty("tree")); IReadOnlyList<PlanStep> gives = Steps(one.Value.GetProperty("gives"));
                    string[] wrong = Wrong("small plan " + one.Name, tree, gives, null, known).ToArray();
                    if (wrong.Length == 0) small.Add(one.Name, (tree, gives));
                    return wrong;
                });
        var plans = new Dictionary<(Room, bool), FloorPlan>();
        foreach (JsonElement one in root.GetProperty("plans").EnumerateArray())
        {
            if (J.Text(one, "style") != style || one.GetProperty("tree").ValueKind == JsonValueKind.Null) continue;
            Room room = Rooms.All.Where(r => r.ToString() == J.Text(one, "room")).Select(r => (Room?)r).FirstOrDefault() ?? throw J.Error("room", "one of " + string.Join(", ", Rooms.All) + " required");
            bool jumble = one.GetProperty("jumble").GetBoolean(); string name = $"{style}, {room}{(jumble ? " with Jumble" : "")}";
            Whole(name, faults, () =>
            {
                var plan = new FloorPlan(style, room, jumble, Node(one.GetProperty("tree")), Steps(one.GetProperty("gives")), J.Text(one, "small"));
                var wrong = Wrong(name, plan.Tree, plan.Gives, room, known).ToList();
                if (!small.ContainsKey(plan.Small) && behind?.SmallOf(plan.Small) == null) wrong.Add($"{name}: no small plan {plan.Small}");
                if (wrong.Count == 0 && !plans.TryAdd((room, jumble), plan)) wrong.Add(name + " stands twice");
                return wrong;
            });
        }
        return new PlanSet(style, behind, shapes, small, plans, faults);
    }

    // A plan that is no plan at all is left out as one that is wrong is: the others of the style stand.
    private static void Whole(string name, List<string> faults, Func<IEnumerable<string>> read)
    {
        try { faults.AddRange(read()); }
        catch (Exception error) when (error is FormatException or InvalidOperationException or KeyNotFoundException or IndexOutOfRangeException) { faults.Add(name + ": " + error.Message); }
    }

    private static PlanNode Node(JsonElement value)
    {
        string? mount = value.TryGetProperty("mount", out JsonElement m) ? J.String(m, "mount") : null;
        string[] keys(params string[] own) => mount == null ? own : own.Append("mount").ToArray();
        if (value.TryGetProperty("seat", out _))
        {
            J.Keys(value, "leaf", keys("seat", "shape", "parts"));
            return new PlanLeaf(J.Text(value, "seat"), J.Text(value, "shape"), J.Strings(value.GetProperty("parts"), "parts"), mount);
        }
        if (value.TryGetProperty("base", out JsonElement of))
        {
            J.Keys(value, "base", keys("base", "on"));
            return new PlanOn(Node(of), value.GetProperty("on").EnumerateArray().Select(one => { J.Keys(one, "on", "at", "z", "node"); return new PlanPoint(J.Text(one, "at"), one.GetProperty("z").GetInt32(), Node(one.GetProperty("node"))); }).ToArray(), mount);
        }
        bool row = value.TryGetProperty("row", out JsonElement line); string side = row ? "row" : "col";
        J.Keys(value, side, keys(side));
        if (!row) line = value.GetProperty(side);
        return new PlanBox(row, line.EnumerateArray().Select(one => new PlanShare(one[0].GetInt32(), Node(one[1]))).ToArray(), mount);
    }

    private static IReadOnlyList<PlanStep> Steps(JsonElement value) => value.EnumerateArray().Select(one => new PlanStep(J.String(one[0], "gives"), J.String(one[1], "gives"))).ToArray();

    // ----- the rules of a plan -----

    // A part that has no control yet is no fault. `room` is null for a small plan, which names only what it is sure of.
    private static IEnumerable<string> Wrong(string name, PlanNode tree, IReadOnlyList<PlanStep> gives, Room? room, Func<string, string, PartSize?> size)
    {
        PlanLeaf[] leaves = tree.Leaves().ToArray(); string[] shown = leaves.SelectMany(leaf => leaf.Parts).ToArray();
        foreach (PlanLeaf leaf in leaves)
        {
            if (!Seats.All.Contains(leaf.Seat)) yield return $"{name}: {leaf.Seat} is no seat";
            else if (size(leaf.Seat, leaf.Shape) == null) yield return $"{name}: seat {leaf.Seat} has no shape {leaf.Shape}";
            foreach (string part in leaf.Parts.Where(part => !Parts.Knows(part))) yield return $"{name}: {part} is no part";
            if (leaf.Parts.Contains(Parts.Stops) && leaf.Parts.Contains(Parts.Dial)) yield return $"{name}: the slider of the preview and the dial of turns share {leaf.Seat}";
        }
        foreach (string seat in Twice(leaves.Select(leaf => leaf.Seat)).Where(seat => seat != Seats.Views)) yield return $"{name}: seat {seat} stands twice";
        foreach (string part in Twice(shown)) yield return $"{name}: {part} stands twice";
        if (room != null) foreach (string part in new[] { Parts.Global, Parts.Local, Parts.Bar, Parts.Tools, Parts.Band, Parts.Keys }.Except(shown)) yield return $"{name}: no {part}";
        if (room == Room.Solve && leaves.Any(leaf => leaf.Seat == Seats.Corner)) yield return $"{name}: the views are large in Solve";
        foreach (PlanStep step in gives)
        {
            if (!leaves.Any(leaf => leaf.Seat == step.Seat) || step.To != Drawer && size(step.Seat, step.To) == null) yield return $"{name}: {step.Seat} cannot give way to {step.To}";
            if (Seats.Stays(step.Seat)) yield return $"{name}: {step.Seat} never gives way";
        }
        foreach (string wrong in Shares(name, tree)) yield return wrong;
    }

    private static IEnumerable<string> Shares(string name, PlanNode node)
    {
        if (node is PlanBox box && (box.Of.Sum(one => one.Share) != 100 || box.Of.Any(one => one.Share <= 0))) yield return $"{name}: the shares of a {(box.Row ? "row" : "column")} make {box.Of.Sum(one => one.Share)}, not 100";
        if (node is PlanOn on)
        {
            if (on.Base.Leaves().Any(leaf => Seats.IsView(leaf.Seat))) yield return $"{name}: something stands on a view";
            foreach (PlanPoint one in on.On.Where(one => !Regex.IsMatch(one.At, @"^[a-z]+(\.[a-z0-9]+)+$"))) yield return $"{name}: {one.At} is no named point";
        }
        foreach (string wrong in node.Nodes.SelectMany(one => Shares(name, one))) yield return wrong;
    }

    private static IEnumerable<string> Twice(IEnumerable<string> names) => names.GroupBy(name => name).Where(group => group.Count() > 1).Select(group => group.Key);

    // ----- which plan stands -----

    // Every room has a plan with Jumble on and off; only Solve needs two of them.
    public FloorPlan Of(Room room, bool jumble) => plans.GetValueOrDefault((room, jumble)) ?? (jumble && room != Room.Solve ? plans.GetValueOrDefault((room, false)) : null)
        ?? Behind?.Of(room, jumble) ?? throw J.Error(Style, $"no plan for {room}{(jumble ? " with Jumble" : "")}");
    public PartSize? Size(string seat, string shape) => shapes.TryGetValue(seat, out var own) && own.TryGetValue(shape, out PartSize size) ? size : Behind?.Size(seat, shape);
    private (PlanNode Tree, IReadOnlyList<PlanStep> Gives)? SmallOf(string name) => small.TryGetValue(name, out var found) ? found : Behind?.SmallOf(name);

    /// <summary>
    /// The first arrangement that fits: the plan, then the plan as it gives way step by step, then its small plan the same way.
    /// `asked` are shapes that seats take before anything gives way (the third view: `views` beside). `stands` says which parts have
    /// something to show; a seat without one takes no room.
    /// </summary>
    public PlanFit Fit(FloorPlan plan, PlanWindow window, IReadOnlyDictionary<string, string>? asked = null, Func<string, bool>? stands = null)
    {
        // What is asked for is a wish: a window that cannot have it stands as it would without.
        PlanFit fit = Fitted(plan, window, asked, stands);
        return fit.Holds || asked == null ? fit : Fitted(plan, window, null, stands);
    }

    // What a pane that draws with the core asks for: a third opening beside the two views, or beside the work of a room whose views are the
    // picture in the corner.
    public static readonly IReadOnlyDictionary<string, string> Third = new Dictionary<string, string>(StringComparer.Ordinal) { [Seats.Views] = Beside };

    private PlanFit Fitted(FloorPlan plan, PlanWindow window, IReadOnlyDictionary<string, string>? asked, Func<string, bool>? stands)
    {
        var box = new PartSize((int)(window.Width / window.Text), (int)(window.Height / window.Text));
        string? main = plan.Jumble ? null : Rooms.MainSeat(plan.Room);
        PlanFit? last = null;
        (PlanNode Tree, IReadOnlyList<PlanStep> Gives) less = SmallOf(plan.Small)!.Value;
        foreach (var (name, tree, gives) in new[] { ("", plan.Tree, plan.Gives), (plan.Small, less.Tree, less.Gives) })
            for (int given = 0; given <= gives.Count; given++)
            {
                var shapes = new Dictionary<string, string>(asked ?? new Dictionary<string, string>(), StringComparer.Ordinal);
                if (shapes.GetValueOrDefault(Seats.Views) == Beside && tree.Leaves().All(leaf => leaf.Seat != Seats.Views)) { shapes.Remove(Seats.Views); shapes[Seats.Page] = Beside; }
                foreach (PlanStep step in gives.Take(given)) shapes[step.Seat] = step.To;
                last = new PlanFit(name, tree, gives.Take(given).ToArray(), shapes, true);
                if (!box.Holds(Least(tree, shapes, stands))) continue;
                if (main != null && Most(tree, main, box, shapes, stands) is { } room && (room.Width < MainShare * box.Width || room.Height < MainShare * box.Height)) continue;
                return last;
            }
        return last! with { Holds = false };
    }

    private static bool Stands(PlanLeaf leaf, Func<string, bool>? stands) => stands == null || Seats.Stays(leaf.Seat) || leaf.Parts.Any(stands);

    // The least size of a tree at text size 1; none for a drawer, a menu and a seat with nothing in it.
    internal PartSize Least(PlanNode node, IReadOnlyDictionary<string, string> given, Func<string, bool>? stands)
    {
        if (node is PlanLeaf leaf)
        {
            string shape = given.GetValueOrDefault(leaf.Seat, leaf.Shape);
            if (shape == Beside && Size(leaf.Seat, Beside) == null) return Together(true, new[] { Size(leaf.Seat, leaf.Shape) ?? default, Size(Seats.Third, "view") ?? default });
            return shape == Drawer || !Stands(leaf, stands) ? default : Size(leaf.Seat, shape) ?? default;
        }
        // What stands at a point, or in the hole, asks for no room of its own. Without its base it has the place alone.
        if (node is PlanOn on) return Least(on.Base, given, stands) is { IsNone: false } size ? size : Together(true, on.On.Select(one => Least(one.Node, given, stands)));
        return Together(((PlanBox)node).Row, node.Nodes.Select(one => Least(one, given, stands)));
    }

    private static PartSize Together(bool row, IEnumerable<PartSize> sizes)
    {
        PartSize[] seen = sizes.Where(size => size != default).ToArray();
        if (seen.Length == 0) return default;
        int gaps = Gap * (seen.Length - 1);
        return row ? new(seen.Sum(size => size.Width) + gaps, seen.Max(size => size.Height)) : new(seen.Max(size => size.Width), seen.Sum(size => size.Height) + gaps);
    }

    // The room that a seat has when all others take their least.
    private PartSize? Most(PlanNode node, string seat, PartSize box, IReadOnlyDictionary<string, string> given, Func<string, bool>? stands)
    {
        if (node is PlanLeaf leaf) return leaf.Seat == seat ? box : null;
        PlanNode[] nodes = node.Nodes.ToArray();
        int at = Array.FindIndex(nodes, one => one.Leaves().Any(l => l.Seat == seat));
        if (at < 0) return null;
        if (node is PlanBox { Row: var row })
            foreach (PartSize size in nodes.Where((_, i) => i != at).Select(one => Least(one, given, stands)).Where(size => size != default))
                box = row ? box with { Width = box.Width - size.Width - Gap } : box with { Height = box.Height - size.Height - Gap };
        return Most(nodes[at], seat, box, given, stands);
    }

    // ----- where everything stands -----

    /// <summary>The places of an arrangement in a window. Nothing gets less than its least size where the arrangement fits; what is over
    /// goes by the shares. The band lies over the upper edge of the views and takes no room there.</summary>
    public Places Lay(PlanFit fit, PlanWindow window, IPartStyle style, Func<string, bool>? stands = null)
    {
        var laid = new Layout(this, fit, window.Text, style, stands);
        laid.Divide(fit.Tree, new PaneRect(0, 0, window.Width, window.Height), 0, null, null);
        return laid.Done(new PaneRect(0, 0, window.Width, window.Height));
    }

    private sealed class Layout
    {
        private readonly PlanSet set; private readonly PlanFit fit; private readonly double text; private readonly IPartStyle style; private readonly Func<string, bool>? stands;
        private readonly bool overViews;
        // The seat of the pair that the third view opens in: where the pair has two, the one that stands on nothing.
        private readonly PlanLeaf? beside;
        private readonly List<Place> places = new(); private readonly List<PlanLeaf> drawers = new(); private PlanLeaf? band;
        public Layout(PlanSet set, PlanFit fit, double text, IPartStyle style, Func<string, bool>? stands)
        { (this.set, this.fit, this.text, this.style, this.stands) = (set, fit, text, style, stands); PlanLeaf[] views = fit.Tree.Leaves().Where(leaf => leaf.Seat == Seats.Views).ToArray(); overViews = views.Length > 0; beside = views.FirstOrDefault(Free(fit.Tree).Contains) ?? views.FirstOrDefault() ?? fit.Tree.Leaves().FirstOrDefault(leaf => leaf.Seat == Seats.Page); }

        // The leaves that stand on nothing.
        private static IEnumerable<PlanLeaf> Free(PlanNode node) => node switch { PlanLeaf leaf => new[] { leaf }, PlanOn on => Free(on.Base), _ => node.Nodes.SelectMany(Free) };

        private int Px(double size) => (int)Math.Floor(size * text);
        private bool Over(PlanNode node) => overViews && node is PlanLeaf { Seat: Seats.Band };
        private PartSize Least(PlanNode node) { PartSize size = set.Least(node, fit.Shapes, stands); return new(Px(size.Width), Px(size.Height)); }

        public void Divide(PlanNode node, PaneRect at, int z, string? on, string? mount)
        {
            mount = node.Mount ?? mount;
            switch (node)
            {
                case PlanLeaf leaf: Leaf(leaf, at, z, on, mount); return;
                case PlanOn mounted: Mounted(mounted, at, z, on, mount); return;
            }
            var box = (PlanBox)node;
            PlanShare[] here = box.Of.Where(one => !Over(one.Node) && Least(one.Node) != default).ToArray();
            foreach (PlanShare one in box.Of.Except(here)) Away(one.Node);
            int gap = Px(Gap), length = (box.Row ? at.Width : at.Height) - gap * Math.Max(0, here.Length - 1), from = box.Row ? at.X : at.Y;
            int[] sizes = ByShares(length, here.Select(one => one.Share).ToArray(), here.Select(one => Least(one.Node) is var least && box.Row ? least.Width : least.Height).ToArray());
            for (int i = 0; i < here.Length; i++)
            {
                Divide(here[i].Node, box.Row ? new PaneRect(from, at.Y, sizes[i], at.Height) : new PaneRect(at.X, from, at.Width, sizes[i]), z, on, mount);
                from += sizes[i] + gap;
            }
        }

        // What takes no room: a drawer is there when it is opened, the band lies over the views, and an empty seat is nowhere.
        private void Away(PlanNode node)
        {
            foreach (PlanLeaf leaf in node.Leaves())
                if (leaf.Seat == Seats.Band) band = leaf;
                else if (Stands(leaf, stands)) drawers.Add(leaf);
        }

        private void Leaf(PlanLeaf leaf, PaneRect at, int z, string? on, string? mount)
        {
            string shape = fit.Shapes.GetValueOrDefault(leaf.Seat, leaf.Shape);
            var seat = new Seat(leaf.Seat, on != null ? SeatKind.OnPoint : Seats.Kind(leaf.Seat));
            string[] shown = leaf.Parts.Where(part => stands == null || Seats.Stays(leaf.Seat) || stands(part)).ToArray();
            if (shape == Beside && !ReferenceEquals(leaf, beside)) shape = leaf.Shape;
            if (shape == Beside)
            {
                // The third view opens in the place of the views, which then stand one over the other, or of a room's work.
                int half = (at.Width - Px(Gap)) / 2;
                places.Add(new Place(new Seat(Seats.Third, SeatKind.Fill), "view", at with { X = at.X + half + Px(Gap), Width = at.Width - half - Px(Gap) }, new[] { Parts.Further }, z, mount, on));
                at = at with { Width = half };
            }
            if (leaf.Seat is not (Seats.Views or Seats.Corner) || shown.Length != 2) { places.Add(new Place(seat, shape, at, shown, z, mount, on)); return; }
            // Two views have an opening each.
            bool side = leaf.Seat == Seats.Corner ? at.Width >= at.Height : shape == "row";
            int length = (side ? at.Width : at.Height) - Px(Gap), first = length / 2;
            places.Add(new Place(seat, shape, side ? at with { Width = first } : at with { Height = first }, new[] { shown[0] }, z, mount, on));
            places.Add(new Place(seat, shape, side ? at with { X = at.X + first + Px(Gap), Width = length - first } : at with { Y = at.Y + first + Px(Gap), Height = length - first }, new[] { shown[1] }, z, mount, on));
        }

        private void Mounted(PlanOn node, PaneRect at, int z, string? on, string? mount)
        {
            if (Least(node.Base) == default)
            {
                Away(node.Base);
                Divide(new PlanBox(true, node.On.Select(one => new PlanShare(1, one.Node)).ToArray(), node.Mount), at, z, on, mount);
                return;
            }
            Divide(node.Base, at, z, on, mount);
            foreach (PlanPoint one in node.On)
            {
                if (Least(one.Node) == default) { Away(one.Node); continue; }
                (string seat, string part) = Base(one.At, node.Base);
                Divide(one.Node, Hole(at, one.At, part, Least(one.Node)), z + one.Z, seat, mount);
            }
        }

        // A point is named after a seat or after a part: "under.centre", "dial.cap".
        private static (string Seat, string Part) Base(string point, PlanNode node)
        {
            string first = point.Substring(0, point.IndexOf('.')); PlanLeaf leaf = node.Leaves().FirstOrDefault(l => l.Seat == first || l.Parts.Contains(first)) ?? node.Leaves().First();
            return (leaf.Seat, leaf.Parts.Contains(first) ? first : leaf.Parts[0]);
        }

        // The room that the form of the base leaves free round the point; for a form that leaves all of itself, the middle of it.
        private PaneRect Hole(PaneRect of, string point, string part, PartSize least)
        {
            var size = new PartSize(of.Width, of.Height); IPartForm form = style.Form(part); PartPoint at = form.Point(point.Substring(point.IndexOf('.') + 1), size);
            PaneRect? free = form.Room(size).Where(room => (room.Width, room.Height) != (of.Width, of.Height) && room.Contains((int)at.X, (int)at.Y)).Select(room => (PaneRect?)room).FirstOrDefault();
            if (free is { } hole) return hole.Offset(of.X, of.Y);
            int width = Math.Min(of.Width, Math.Max(least.Width, of.Width * 5 / 8)), height = Math.Min(of.Height, Math.Max(least.Height, of.Height * 5 / 8));
            return new PaneRect(of.X + Math.Clamp((int)at.X - width / 2, 0, of.Width - width), of.Y + Math.Clamp((int)at.Y - height / 2, 0, of.Height - height), width, height);
        }

        public Places Done(PaneRect window)
        {
            if (band is { } state && places.Where(place => place.Seat.Id == Seats.Views).ToArray() is { Length: > 0 } views)
            {
                int left = views.Min(view => view.At.X), top = views.Min(view => view.At.Y), right = views.Max(view => view.At.Right);
                places.Add(new Place(new Seat(Seats.Band, SeatKind.Edge), state.Shape, new PaneRect(left, top, right - left, Px(set.Size(Seats.Band, state.Shape)?.Height ?? 0)), state.Parts, 1 + places.Max(place => place.Z), state.Mount, null));
            }
            return new Places(window, places.OrderBy(place => place.Z).ToArray(), drawers.Select(leaf => new Place(new Seat(leaf.Seat, SeatKind.Drawer), fit.Shapes.GetValueOrDefault(leaf.Seat, leaf.Shape), default, leaf.Parts, 0, null, null)).ToArray(), style) { Text = text };
        }
    }

    // `length` by shares, and none under its least where they all fit. The last pixels go to the largest share.
    internal static int[] ByShares(int length, IReadOnlyList<int> shares, IReadOnlyList<int> least)
    {
        var sizes = new int[shares.Count];
        if (shares.Count == 0) return sizes;
        length = Math.Max(0, length);
        if (least.Sum() >= length)
        {
            // Too little for all: each gives up the same part.
            double part = least.Sum() == 0 ? 0 : (double)length / least.Sum();
            for (int i = 0; i < sizes.Length; i++) sizes[i] = (int)Math.Floor(least[i] * part);
        }
        else
        {
            var open = Enumerable.Range(0, shares.Count).ToHashSet();
            while (true)
            {
                int rest = length - Enumerable.Range(0, shares.Count).Except(open).Sum(i => least[i]), all = open.Sum(i => shares[i]);
                int[] under = open.Where(i => (double)rest * shares[i] / all < least[i]).ToArray();
                if (under.Length == 0) { foreach (int i in open) sizes[i] = (int)Math.Floor((double)rest * shares[i] / all); break; }
                foreach (int i in under) { open.Remove(i); sizes[i] = least[i]; }
            }
        }
        sizes[Enumerable.Range(0, shares.Count).OrderByDescending(i => shares[i]).First()] += length - sizes.Sum();
        return sizes;
    }
}

// One seat, or one of the two views in it, in the window's pixels. Several parts are tabs. On is the seat that this one stands on.
public sealed record Place(Seat Seat, string Shape, PaneRect At, IReadOnlyList<string> Parts, int Z, string? Mount, string? On);

// Where everything stands after a layout. A layer of a style finds everything here and by named points: it knows no place in the window.
public sealed class Places
{
    public PaneRect Window { get; }
    // From the lowest to the highest.
    public IReadOnlyList<Place> All { get; }
    // Seats that gave way (their shape says to what: a drawer, or the menu of the tools). Each is there when it is opened, one at a time.
    public IReadOnlyList<Place> Drawers { get; }
    private readonly IPartStyle style;
    // The size of the text that they are for.
    public double Text { get; init; } = 1;
    public Places(PaneRect window, IReadOnlyList<Place> all, IReadOnlyList<Place> drawers, IPartStyle style) { Window = window; All = all; Drawers = drawers; this.style = style; }

    public Place? Of(string part) => All.FirstOrDefault(place => place.Parts.Contains(part));
    public IEnumerable<Place> Views => All.Where(place => Seats.IsView(place.Seat.Id));

    // "steps.step.2" in the window's pixels, or null for a part that stands nowhere now.
    public PartPoint? Point(string named)
    {
        int dot = named.IndexOf('.'); string part = dot < 0 ? named : named.Substring(0, dot);
        if (Of(part) is not { } place) return null;
        PartPoint at = style.Form(part).Point(dot < 0 ? "centre" : named.Substring(dot + 1), new PartSize(place.At.Width, place.At.Height));
        return new PartPoint(place.At.X + at.X, place.At.Y + at.Y);
    }

    // Where the drawer of a seat lies while it is open: at the edge that the seat belongs to, over what stands there, with the size that its part
    // would like (`wants`, at text size 1) as far as the window has it. It never covers the bar, the keys or the band.
    public PaneRect DrawerAt(string seat, PartSize wants)
    {
        int top = All.Where(place => place.Seat.Id == Seats.Bar && place.At.Y <= Window.Y).Select(place => place.At.Bottom).DefaultIfEmpty(Window.Y).Max(), low = All.Where(place => place.Seat.Id == Seats.Keys && place.At.Bottom >= Window.Bottom).Select(place => place.At.Y).DefaultIfEmpty(Window.Bottom).Min();
        int high = Math.Max(0, low - top), wide = Window.Width, width = Math.Min((int)Math.Ceiling(wants.Width * Text), wide * 2 / 3), height = Math.Min((int)Math.Ceiling(wants.Height * Text), high * 2 / 3);
        return seat switch
        {
            Seats.Lookup => new PaneRect(Window.X, top, width, high),
            Seats.Under or Seats.Third or Seats.Corner => new PaneRect(Window.X, low - height, wide, height),
            Seats.Page or Seats.Views => new PaneRect(Window.X + (wide - width) / 2, top, width, high),
            Seats.Over => new PaneRect(Window.X, top, wide, height),
            _ => new PaneRect(Window.Right - width, top, width, high),
        };
    }

    // The rules that only a layout shows. The core refuses a whole frame when two openings overlap, so this is asked before it is.
    public IReadOnlyList<string> Faults()
    {
        var wrong = new List<string>(); Place[] views = Views.ToArray();
        string Name(Place place) => place.Seat.Id + " (" + string.Join(", ", place.Parts) + ")";
        for (int i = 0; i < views.Length; i++) for (int j = i + 1; j < views.Length; j++) if (views[i].At.Overlaps(views[j].At)) wrong.Add($"{Name(views[i])} and {Name(views[j])} overlap");
        foreach (Place place in All.Where(place => !Seats.IsView(place.Seat.Id) && place.Seat.Id != Seats.Band))
            foreach (Place view in views.Where(view => view.At.Overlaps(place.At)))
            {
                var size = new PartSize(place.At.Width, place.At.Height); PaneRect hole = view.At.Offset(-place.At.X, -place.At.Y);
                // Only what the view is mounted on may lie there, and only with the room that its form leaves free: the ground is cut out in it.
                bool free = view.On == place.Seat.Id && place.Parts.Count > 0 && style.Form(place.Parts[0]).Room(size).Any(room => hole.X >= room.X && hole.Y >= room.Y && hole.Right <= room.Right && hole.Bottom <= room.Bottom);
                if (!free) wrong.Add($"{Name(place)} covers {Name(view)}");
            }
        foreach (Place place in All) if (place.At.X < Window.X || place.At.Y < Window.Y || place.At.Right > Window.Right || place.At.Bottom > Window.Bottom) wrong.Add($"{Name(place)} lies outside the window");
        return wrong;
    }
}

// The arrangement that the window has now. While an edge is dragged it does not change; when the drag has ended the first that fits is taken.
public sealed class PlanChoice
{
    public FloorPlan? Plan { get; private set; }
    public PlanFit? Stands { get; private set; }

    // Whether it is another one now. Another plan (a room, a style, Jumble) is taken at once, whatever the pointer does.
    public bool Take(PlanSet set, FloorPlan plan, PlanWindow window, bool dragging, IReadOnlyDictionary<string, string>? asked = null, Func<string, bool>? stands = null)
    {
        if (dragging && Stands != null && ReferenceEquals(plan, Plan)) return false;
        PlanFit next = set.Fit(plan, window, asked, stands);
        bool same = ReferenceEquals(plan, Plan) && Stands is { } now && (now.Small, now.Holds) == (next.Small, next.Holds) && now.Given.SequenceEqual(next.Given)
            && now.Shapes.Count == next.Shapes.Count && now.Shapes.All(one => next.Shapes.GetValueOrDefault(one.Key) == one.Value);
        (Plan, Stands) = (plan, next);
        return !same;
    }
}
