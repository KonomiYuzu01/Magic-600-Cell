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
public sealed record PlanLeaf(string Seat, string Shape, IReadOnlyList<string> Parts, string? Mount) : PlanNode(Mount)
{
    public override IEnumerable<PlanNode> Nodes => Array.Empty<PlanNode>();
    // Those of its parts that are in front at once, as one tab: a script beside its console.
    public IReadOnlyList<string> Together { get; init; } = Array.Empty<string>();
}
// What stands at a named point of its base: below it (Z under 0, in a hole that the base leaves free) or on it.
public readonly record struct PlanPoint(string At, int Z, PlanNode Node);
public sealed record PlanOn(PlanNode Base, IReadOnlyList<PlanPoint> On, string? Mount) : PlanNode(Mount) { public override IEnumerable<PlanNode> Nodes => On.Select(one => one.Node).Prepend(Base); }

// One step by which a plan gives way: the seat, and the shape that it takes then.
public readonly record struct PlanStep(string Seat, string To);

// Where the third view opens: at one side of the place that a seat of the plan has, with that share of it. From is the least window, at
// text size 1, in which this style opens it at all. Without this it opens in the place of the views (PlanSet.Third).
public sealed record PlanThird(string Seat, string Side, int Share, PartSize From)
{
    public const string Left = "left", Right = "right", Below = "below";
    public bool Beside => Side != Below;
}
// The third view in an arrangement that stands: the leaf that gives it room.
public sealed record PlanOpening(PlanLeaf Leaf, PlanThird Third);

public sealed record FloorPlan(string Style, Room Room, bool Jumble, PlanNode Tree, IReadOnlyList<PlanStep> Gives, string Small)
{
    // The seat that keeps the most of the window. With Jumble on in Solve the views share it with the dial.
    public string? Main { get; init; } = Jumble ? null : Rooms.MainSeat(Room);
    public PlanThird? Third { get; init; }
    // The small plan of one that was made from another plan (PlanSet.Large, PlanSet.Focus); else Small names it.
    public (PlanNode Tree, IReadOnlyList<PlanStep> Gives)? Less { get; init; }
    // What was made of the plan of the room: nothing, the large pair or focus mode.
    public string Way { get; init; } = "";
    // Focus mode: a part that the plan does not name joins no seat of it. It waits in its drawer.
    public bool Alone { get; init; }
    // The seat that a part has here: the plan's, or where the plan does not name it the part's own. With Jumble on the hand is the dial's,
    // and the preview's slider, which a prepared repair needs, stands at the side.
    public string? SeatOf(string part) => Tree.Leaves().FirstOrDefault(leaf => leaf.Parts.Contains(part))?.Seat ?? (Jumble && part == Parts.Stops ? Seats.Aside : Parts.Of(part)?.Seat);
}

// The window's client area in pixels and the size of its text.
public readonly record struct PlanWindow(int Width, int Height, double Text)
{
    // The pixels that the bar and the line of keys are high where they stand, as far as the window knows: they get no less.
    public int BarHigh { get; init; }
    public int KeysHigh { get; init; }
}

// The arrangement that stands: the plan's own tree (Small is "") or a small one, and the steps by which it gave way. Holds is false where
// not even the last step fits; the window then shows it all the same, since a window is never empty.
public sealed record PlanFit(string Small, PlanNode Tree, IReadOnlyList<PlanStep> Given, IReadOnlyDictionary<string, string> Shapes, bool Holds) 
{
    public bool Alone { get; init; }
    public PlanOpening? Further { get; init; }
    // The tree by its name, for the sizes that a person gave its nodes.
    public string Name { get; init; } = "";
}

// All plans of one style, and the shapes and small plans that they use. What a style lacks comes from Behind, which is `plain`.
public sealed class PlanSet
{
    public const string Drawer = "drawer", Beside = "beside";
    // Between two neighbours, at text size 1; and the share of the window that the seat a room is for keeps.
    public const int Gap = 2;
    // The band has a line of its own, which stands also while it is empty; in any other shape it lies over the views.
    public const string BandRow = "row";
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
                    string name = "small plan " + one.Name; var wrong = Wrong(name, tree, gives, null, known).ToList();
                    if (one.Name.EndsWith(Focused, StringComparison.Ordinal))
                    {
                        foreach (string part in new[] { Parts.Global, Parts.Local }.Except(tree.Leaves().SelectMany(leaf => leaf.Parts))) wrong.Add($"{name}: no {part}");
                        if (tree.Leaves().Any(leaf => leaf.Seat == Seats.Corner)) wrong.Add($"{name}: the views are large in focus mode");
                    }
                    if (wrong.Count == 0) small.Add(one.Name, (tree, gives));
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
                var plan = new FloorPlan(style, room, jumble, Node(one.GetProperty("tree")), Steps(one.GetProperty("gives")), J.Text(one, "small")) { Third = one.TryGetProperty("third", out JsonElement further) ? Opens(further) : null };
                var wrong = Wrong(name, plan.Tree, plan.Gives, room, known).ToList();
                if (plan.Third is { } third && (!Free(plan.Tree).Any(leaf => leaf.Seat == third.Seat) || third.Seat == Seats.Band || third.Side is not (PlanThird.Left or PlanThird.Right or PlanThird.Below) || third.Share is < 1 or > 99))
                    wrong.Add($"{name}: the third view cannot open {third.Side} in {third.Seat} with {third.Share} of 100");
                if (!small.ContainsKey(plan.Small) && behind?.SmallOf(plan.Small) == null) wrong.Add($"{name}: no small plan {plan.Small}");
                if (wrong.Count == 0 && !plans.TryAdd((room, jumble), plan)) wrong.Add(name + " stands twice");
                return wrong;
            });
        }
        return new PlanSet(style, behind, shapes, small, plans, faults);
    }

    // `in` is the seat, `from` the least window. What else stands there says how a drawing shows it.
    private static PlanThird Opens(JsonElement value)
    {
        int[] from = value.TryGetProperty("from", out JsonElement least) ? J.Numbers(least, "from", 2).Select(size => (int)size).ToArray() : new[] { 0, 0 };
        return new PlanThird(J.Text(value, "in"), J.Text(value, "side"), value.GetProperty("share").GetInt32(), new PartSize(from[0], from[1]));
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
            bool several = value.TryGetProperty("together", out JsonElement front); J.Keys(value, "leaf", several ? keys("seat", "shape", "parts", "together") : keys("seat", "shape", "parts"));
            return new PlanLeaf(J.Text(value, "seat"), J.Text(value, "shape"), J.Strings(value.GetProperty("parts"), "parts"), mount) { Together = several ? J.Strings(front, "together") : Array.Empty<string>() };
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
            if (leaf.Together.Count > 0 && (leaf.Together.Count < 2 || Seats.IsView(leaf.Seat) || leaf.Together.Distinct().Count() < leaf.Together.Count || leaf.Together.Except(leaf.Parts).Any())) yield return $"{name}: in {leaf.Seat} {string.Join(" and ", leaf.Together)} cannot stand together";
        }
        // The pair may stand in two seats, and so may the orbits and the gauges over the views.
        foreach (string seat in Twice(leaves.Select(leaf => leaf.Seat)).Where(seat => seat is not (Seats.Views or Seats.Over) || leaves.Count(leaf => leaf.Seat == seat) > 2)) yield return $"{name}: seat {seat} stands twice";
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

    // Plans that are made from the plan of a room, each once, so that a choice knows one that it has.
    private readonly Dictionary<(FloorPlan Of, bool Focus), FloorPlan> made = new();

    // The share of a tree that each leaf has.
    private static IEnumerable<(PlanLeaf Leaf, double Share)> Shares(PlanNode node, double of = 1) => node switch
    {
        PlanLeaf leaf => new[] { (leaf, of) },
        PlanOn on => Shares(on.Base, of).Concat(on.On.SelectMany(one => Shares(one.Node, of * 25 / 64))),
        PlanBox box => box.Of.SelectMany(one => Shares(one.Node, of * one.Share / 100)),
        _ => Array.Empty<(PlanLeaf, double)>(),
    };

    // The views at full size, in the place of a room's work or in their own, whichever is larger: the work and the third view go.
    public FloorPlan Large(FloorPlan plan)
    {
        if (made.TryGetValue((plan, false), out FloorPlan? had)) return had;
        if (plan.Tree.Leaves().Any(leaf => leaf.Seat == Seats.Views)) return plan; // They are.
        (PlanNode, IReadOnlyList<PlanStep>) Of(PlanNode tree, IReadOnlyList<PlanStep> gives)
        {
            bool there = tree.Leaves().Any(leaf => leaf.Seat == Seats.Views); string into = Shares(tree).Where(one => one.Leaf.Seat is Seats.Page or Seats.Corner).OrderByDescending(one => one.Share).ThenBy(one => one.Leaf.Seat == Seats.Corner).Select(one => one.Leaf.Seat).FirstOrDefault() ?? Seats.Corner;
            PlanNode large = Without(tree, leaf => leaf.Seat is Seats.Page or Seats.Corner or Seats.Third, leaf => !there && leaf.Seat == into ? Pair : null) ?? Pair;
            return (large, Left(large, gives));
        }
        (PlanNode tree, IReadOnlyList<PlanStep> gives) = Of(plan.Tree, plan.Gives); var less = SmallOf(plan.Small);
        return made[(plan, false)] = plan with { Tree = tree, Gives = gives, Main = plan.Main == null ? null : Seats.Views, Third = null, Less = less is { } small ? Of(small.Tree, small.Gives) : null, Way = "large" };
    }

    // Focus mode (ADR-D01.36): the views have the room of every seat beside, over and under them. The band, the slider of a preview, the
    // commit and the line of keys stay; everything else is in its drawer, and stands where it stood when the mode is off. A style whose views
    // stand in something of its own has a small plan for them, `<style>.focus`; the lines that it does not name stand round it.
    private const string Focused = ".focus";
    public FloorPlan Focus(FloorPlan plan)
    {
        if (made.TryGetValue((plan, true), out FloorPlan? had)) return had;
        var (views, gives) = SmallOf(Style + Focused) ?? (Pair, Array.Empty<PlanStep>());
        string[] named = views.Leaves().SelectMany(leaf => leaf.Parts).ToArray(), seats = views.Leaves().Select(leaf => leaf.Seat).ToArray(); var lines = new List<PlanShare> { new(84, views) };
        PlanLeaf[] acts = new PlanLeaf[] { new(Seats.Under, "line", new[] { Parts.Commit }, null), new(Seats.Hand, "slider", new[] { Parts.Stops }, null) }.Where(leaf => !named.Contains(leaf.Parts[0]) && !seats.Contains(leaf.Seat)).ToArray();
        if (!named.Contains(Parts.Band)) lines.Insert(0, new(2, new PlanLeaf(Seats.Band, "line", new[] { Parts.Band }, null)));
        if (acts.Length > 0) lines.Add(new(10, new PlanBox(true, acts.Select(leaf => new PlanShare(leaf.Seat == Seats.Under ? 72 : 28, leaf)).ToArray(), null)));
        if (!named.Contains(Parts.Keys)) lines.Add(new(4, new PlanLeaf(Seats.Keys, "line", new[] { Parts.Keys }, null)));
        return made[(plan, true)] = plan with { Tree = new PlanBox(false, lines, null), Gives = gives, Small = "", Main = Seats.Views, Third = null, Less = null, Alone = true, Way = "focus" };
    }

    private static readonly PlanLeaf Pair = new(Seats.Views, "row", new[] { Parts.Global, Parts.Local }, null);
    // The tree without some of its seats, or with others in their place. What stood at a point of such a seat goes with it.
    private static PlanNode? Without(PlanNode node, Func<PlanLeaf, bool> goes, Func<PlanLeaf, PlanLeaf?> instead)
    {
        switch (node)
        {
            case PlanLeaf leaf: return goes(leaf) ? instead(leaf) : leaf;
            case PlanOn on:
                if (Without(on.Base, goes, instead) is not { } under) return null;
                return on.Base.Leaves().Any(goes) ? under : on with { Base = under, On = on.On.Select(one => (one, Node: Without(one.Node, goes, instead))).Where(one => one.Node != null).Select(one => one.one with { Node = one.Node! }).ToArray() };
            default:
                var box = (PlanBox)node; PlanShare[] stay = box.Of.Select(one => (one.Share, Node: Without(one.Node, goes, instead))).Where(one => one.Node != null).Select(one => new PlanShare(one.Share, one.Node!)).ToArray();
                return stay.Length == 0 ? null : box with { Of = stay };
        }
    }
    private static IReadOnlyList<PlanStep> Left(PlanNode tree, IReadOnlyList<PlanStep> gives) => gives.Where(step => tree.Leaves().Any(leaf => leaf.Seat == step.Seat)).ToArray();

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
        if (plan.Third is { } third && !Box(window).Holds(third.From)) asked = null;
        PlanFit fit = Fitted(plan, window, asked, stands);
        return fit.Holds || asked == null ? fit : Fitted(plan, window, null, stands);
    }

    private static PartSize Box(PlanWindow window) => new((int)(window.Width / window.Text), (int)(window.Height / window.Text));

    // What a pane that draws with the core asks for: a third opening. It stands where the plan says (PlanThird), while that seat stands; else
    // beside the two views, or beside the work of a room whose views are the picture in the corner.
    public static readonly IReadOnlyDictionary<string, string> Third = new Dictionary<string, string>(StringComparer.Ordinal) { [Seats.Views] = Beside };

    private PlanFit Fitted(FloorPlan plan, PlanWindow window, IReadOnlyDictionary<string, string>? asked, Func<string, bool>? stands)
    {
        PartSize box = Box(window);
        string? main = plan.Main;
        PlanFit? last = null;
        var trees = new List<(string, PlanNode, IReadOnlyList<PlanStep>)> { ("", plan.Tree, plan.Gives) };
        if ((plan.Less ?? SmallOf(plan.Small)) is { } less) trees.Add((plan.Small, less.Tree, less.Gives));
        foreach (var (name, tree, gives) in trees)
            for (int given = 0; given <= gives.Count; given++)
            {
                var shapes = new Dictionary<string, string>(asked ?? new Dictionary<string, string>(), StringComparer.Ordinal);
                if (shapes.GetValueOrDefault(Seats.Views) == Beside && tree.Leaves().All(leaf => leaf.Seat != Seats.Views)) { shapes.Remove(Seats.Views); shapes[Seats.Page] = Beside; }
                foreach (PlanStep step in gives.Take(given)) shapes[step.Seat] = step.To;
                PlanOpening? further = asked?.GetValueOrDefault(Seats.Views) == Beside && name.Length == 0 && plan.Third is { } place && Free(tree).First(leaf => leaf.Seat == place.Seat) is var into
                    && Least(into, shapes, stands, null, window) != default ? new(into, place) : null;
                if (further != null) foreach (string seat in new[] { Seats.Views, Seats.Page }) if (shapes.GetValueOrDefault(seat) == Beside) shapes.Remove(seat);
                last = new PlanFit(name, tree, gives.Take(given).ToArray(), shapes, true) { Alone = plan.Alone, Further = further, Name = $"{plan.Style}.{plan.Way}.{name}" };
                if (!box.Holds(Least(tree, shapes, stands, further, window))) continue;
                if (main != null && Most(tree, main, box, shapes, stands, further, window) is { } room && (room.Width < MainShare * box.Width || room.Height < MainShare * box.Height)) continue;
                return last;
            }
        return last! with { Holds = false };
    }

    // The leaves that stand on nothing.
    private static IEnumerable<PlanLeaf> Free(PlanNode node) => node switch { PlanLeaf leaf => new[] { leaf }, PlanOn on => Free(on.Base), _ => node.Nodes.SelectMany(Free) };

    private static bool Stands(PlanLeaf leaf, Func<string, bool>? stands) => stands == null || Seats.Stays(leaf.Seat) || leaf.Parts.Any(stands);

    // The least size of a tree at text size 1; none for a drawer, a menu and a seat with nothing in it.
    internal PartSize Least(PlanNode node, IReadOnlyDictionary<string, string> given, Func<string, bool>? stands, PlanOpening? further = null, PlanWindow window = default)
    {
        if (node is PlanLeaf leaf)
        {
            string shape = given.GetValueOrDefault(leaf.Seat, leaf.Shape);
            if (shape == Beside && Size(leaf.Seat, Beside) == null) return Together(true, new[] { Size(leaf.Seat, leaf.Shape) ?? default, Size(Seats.Third, "view") ?? default });
            PartSize own = shape == Drawer || !Stands(leaf, stands) ? default : Size(leaf.Seat, shape) ?? default;
            if (own != default && (leaf.Seat == Seats.Bar ? window.BarHigh : leaf.Seat == Seats.Keys ? window.KeysHigh : 0) is > 0 and var high) own = own with { Height = Math.Max(own.Height, (int)Math.Ceiling(high / window.Text)) };
            return own != default && ReferenceEquals(leaf, further?.Leaf) ? Together(further!.Third.Beside, new[] { own, Size(Seats.Third, "view") ?? default }) : own;
        }
        // What stands at a point, or in the hole, asks for no room of its own. Without its base it has the place alone.
        if (node is PlanOn on) return Least(on.Base, given, stands, further, window) is { IsNone: false } size ? size : Together(true, on.On.Select(one => Least(one.Node, given, stands, further, window)));
        return Together(((PlanBox)node).Row, node.Nodes.Select(one => Least(one, given, stands, further, window)));
    }

    private static PartSize Together(bool row, IEnumerable<PartSize> sizes)
    {
        PartSize[] seen = sizes.Where(size => size != default).ToArray();
        if (seen.Length == 0) return default;
        int gaps = Gap * (seen.Length - 1);
        return row ? new(seen.Sum(size => size.Width) + gaps, seen.Max(size => size.Height)) : new(seen.Max(size => size.Width), seen.Sum(size => size.Height) + gaps);
    }

    // The room that a seat has when all others take their least.
    private PartSize? Most(PlanNode node, string seat, PartSize box, IReadOnlyDictionary<string, string> given, Func<string, bool>? stands, PlanOpening? further, PlanWindow window)
    {
        if (node is PlanLeaf leaf) return leaf.Seat == seat ? box : null;
        PlanNode[] nodes = node.Nodes.ToArray();
        int at = Array.FindIndex(nodes, one => one.Leaves().Any(l => l.Seat == seat));
        if (at < 0) return null;
        if (node is PlanBox { Row: var row })
            foreach (PartSize size in nodes.Where((_, i) => i != at).Select(one => Least(one, given, stands, further, window)).Where(size => size != default))
                box = row ? box with { Width = box.Width - size.Width - Gap } : box with { Height = box.Height - size.Height - Gap };
        return Most(nodes[at], seat, box, given, stands, further, window);
    }

    // ----- where everything stands -----

    /// <summary>The places of an arrangement in a window. Nothing gets less than its least size where the arrangement fits; what is over
    /// goes by the shares: the plan's, or for a node that `sizes` has one for, that. The band has its row, or lies over the upper edge of the views and
    /// takes no room there.</summary>
    public Places Lay(PlanFit fit, PlanWindow window, IPartStyle style, Func<string, bool>? stands = null, Func<string, int>? sizes = null)
    {
        var laid = new Layout(this, fit, window, style, stands, sizes);
        laid.Divide(fit.Tree, new PaneRect(0, 0, window.Width, window.Height), 0, null, null, fit.Name + ":");
        return laid.Done(new PaneRect(0, 0, window.Width, window.Height));
    }

    private sealed class Layout
    {
        private readonly PlanSet set; private readonly PlanFit fit; private readonly PlanWindow size; private readonly double text; private readonly IPartStyle style; private readonly Func<string, bool>? stands;
        private readonly bool overViews;
        // The seat of the pair that the third view opens in: where the pair has two, the one that stands on nothing.
        private readonly PlanLeaf? beside;
        private readonly List<Place> places = new(); private readonly List<PlanLeaf> drawers = new(); private PlanLeaf? band;
        private readonly Func<string, int>? sizes; private readonly List<PlanEdge> edges = new();
        public Layout(PlanSet set, PlanFit fit, PlanWindow size, IPartStyle style, Func<string, bool>? stands, Func<string, int>? sizes)
        { (this.set, this.fit, this.size, text, this.style, this.stands, this.sizes) = (set, fit, size, size.Text, style, stands, sizes); PlanLeaf[] views = fit.Tree.Leaves().Where(leaf => leaf.Seat == Seats.Views).ToArray(); overViews = views.Length > 0; beside = views.FirstOrDefault(Free(fit.Tree).Contains) ?? views.FirstOrDefault() ?? fit.Tree.Leaves().FirstOrDefault(leaf => leaf.Seat == Seats.Page); }

        private int Px(double size) => (int)Math.Floor(size * text);
        // The gap between neighbours in so many pixels: less where there is less, so that no place begins behind the end of its seat.
        private int Between(int span, int gaps = 1) => Math.Min(Px(Gap), Math.Max(0, span) / gaps);
        private bool Over(PlanNode node) => overViews && node is PlanLeaf { Seat: Seats.Band, Shape: not BandRow };
        private PartSize Least(PlanNode node) { PartSize least = set.Least(node, fit.Shapes, stands, fit.Further, size); return new(Px(least.Width), Px(least.Height)); }

        // The bar, the band and the line of keys are as high as they are: nobody drags them.
        private static bool IsLine(PlanNode node) => node.Leaves().All(leaf => leaf.Seat is Seats.Bar or Seats.Band or Seats.Keys);

        // `path` names the node in the tree, for the sizes that a person gave it; none for a box that no plan has.
        public void Divide(PlanNode node, PaneRect at, int z, string? on, string? mount, string? path)
        {
            mount = node.Mount ?? mount;
            switch (node)
            {
                case PlanLeaf leaf: Leaf(leaf, at, z, on, mount); return;
                case PlanOn mounted: Mounted(mounted, at, z, on, mount, path); return;
            }
            var box = (PlanBox)node;
            var here = box.Of.Select((one, i) => (one.Share, one.Node, Path: path == null ? null : path + "." + i)).Where(one => !Over(one.Node) && Least(one.Node) != default).ToArray();
            foreach (PlanShare one in box.Of.Where(one => here.All(stays => !ReferenceEquals(stays.Node, one.Node)))) Away(one.Node);
            int span = box.Row ? at.Width : at.Height, gap = here.Length < 2 ? 0 : Between(span, here.Length - 1), length = span - gap * Math.Max(0, here.Length - 1), from = box.Row ? at.X : at.Y;
            int[] least = here.Select(one => Least(one.Node) is var own && box.Row ? own.Width : own.Height).ToArray(), wide = ByShares(length, SharesOf(here), least);
            for (int i = 0; i < here.Length; i++)
            {
                Divide(here[i].Node, box.Row ? new PaneRect(from, at.Y, wide[i], at.Height) : new PaneRect(at.X, from, at.Width, wide[i]), z, on, mount, here[i].Path);
                from += wide[i] + gap;
                // The border to the next one, where both can give something and nothing holds them.
                if (i + 1 == here.Length || path == null || on != null || fit.Alone || IsLine(here[i].Node) || IsLine(here[i + 1].Node) || wide.Sum() > length || wide[i] + wide[i + 1] <= least[i] + least[i + 1]) continue;
                edges.Add(new PlanEdge(path, i, box.Row, box.Row ? new PaneRect(from - gap, at.Y, gap, at.Height) : new PaneRect(at.X, from - gap, at.Width, gap), least[i], wide[i] + wide[i + 1] - least[i + 1], here.Select((one, k) => (one.Path!, wide[k])).ToArray()));
            }
        }

        // The shares of those that stand. Where a person gave some of them a size, the others keep their part of the plan beside these.
        private int[] SharesOf((int Share, PlanNode Node, string? Path)[] here)
        {
            int[] own = here.Select(one => one.Path == null ? 0 : sizes?.Invoke(one.Path) ?? 0).ToArray(); if (own.All(size => size <= 0)) return here.Select(one => one.Share).ToArray();
            double each = (double)own.Where(size => size > 0).Sum() / here.Where((_, i) => own[i] > 0).Sum(one => one.Share);
            return here.Select((one, i) => own[i] > 0 ? own[i] : Math.Max(1, (int)Math.Round(one.Share * each))).ToArray();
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
            void third(PaneRect its) => places.Add(new Place(new Seat(Seats.Third, SeatKind.Fill), "view", its, new[] { Parts.Further }, z, mount, on));
            if (shape == Beside)
            {
                // The third view opens in the place of the views, which then stand one over the other, or of a room's work.
                int gap = Between(at.Width), half = (at.Width - gap) / 2;
                third(at with { X = at.X + half + gap, Width = at.Width - half - gap });
                at = at with { Width = half };
            }
            else if (fit.Further is { Third: var opens } further && ReferenceEquals(leaf, further.Leaf))
            {
                // Or where the plan says, and the views keep their form.
                PartSize own = set.Size(leaf.Seat, shape) ?? default, view = set.Size(Seats.Third, "view") ?? default; bool beside = opens.Beside, left = opens.Side == PlanThird.Left; int gap = Between(beside ? at.Width : at.Height);
                int its = ByShares((beside ? at.Width : at.Height) - gap, new[] { 100 - opens.Share, opens.Share }, beside ? new[] { Px(own.Width), Px(view.Width) } : new[] { Px(own.Height), Px(view.Height) })[1];
                if (beside) { third(at with { X = left ? at.X : at.Right - its, Width = its }); at = at with { X = left ? at.X + its + gap : at.X, Width = at.Width - its - gap }; }
                else { third(at with { Y = at.Bottom - its, Height = its }); at = at with { Height = at.Height - its - gap }; }
            }
            if (leaf.Seat is not (Seats.Views or Seats.Corner) || shown.Length != 2) { places.Add(new Place(seat, shape, at, shown, z, mount, on) { Together = leaf.Together }); return; }
            // Two views have an opening each.
            bool side = leaf.Seat == Seats.Corner ? at.Width >= at.Height : shape == "row";
            int apart = Between(side ? at.Width : at.Height), length = (side ? at.Width : at.Height) - apart, first = length / 2;
            places.Add(new Place(seat, shape, side ? at with { Width = first } : at with { Height = first }, new[] { shown[0] }, z, mount, on));
            places.Add(new Place(seat, shape, side ? at with { X = at.X + first + apart, Width = length - first } : at with { Y = at.Y + first + apart, Height = length - first }, new[] { shown[1] }, z, mount, on));
        }

        private void Mounted(PlanOn node, PaneRect at, int z, string? on, string? mount, string? path)
        {
            if (Least(node.Base) == default)
            {
                Away(node.Base);
                Divide(new PlanBox(true, node.On.Select(one => new PlanShare(1, one.Node)).ToArray(), node.Mount), at, z, on, mount, null);
                return;
            }
            Divide(node.Base, at, z, on, mount, path == null ? null : path + ".0");
            foreach (PlanPoint one in node.On)
            {
                if (Least(one.Node) == default) { Away(one.Node); continue; }
                (string seat, string part) = Base(one.At, node.Base);
                Divide(one.Node, Hole(at, one.At, part, Least(one.Node)), z + one.Z, seat, mount, null);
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
                places.Add(new Place(new Seat(Seats.Band, SeatKind.Edge), state.Shape, new PaneRect(left, top, right - left, Math.Min(Px(set.Size(Seats.Band, state.Shape)?.Height ?? 0), Math.Max(0, views.Max(view => view.At.Bottom) - top))), state.Parts, 1 + places.Max(place => place.Z), state.Mount, null));
            }
            return new Places(window, places.OrderBy(place => place.Z).ToArray(), drawers.Select(leaf => new Place(new Seat(leaf.Seat, SeatKind.Drawer), fit.Shapes.GetValueOrDefault(leaf.Seat, leaf.Shape), default, leaf.Parts, 0, null, null) { Together = leaf.Together }).ToArray(), style) { Text = text, Alone = fit.Alone, Edges = edges };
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
public sealed record Place(Seat Seat, string Shape, PaneRect At, IReadOnlyList<string> Parts, int Z, string? Mount, string? On)
{
    // Those of its parts that are in front at once.
    public IReadOnlyList<string> Together { get; init; } = Array.Empty<string>();
}

/// <summary>The border between two neighbours of a row or a column, which a person can drag: the place between them, and how much the first of them has,
/// at least and at most. `Of` are all that stand in the row, with their sizes.</summary>
public sealed record PlanEdge(string Box, int First, bool Row, PaneRect At, int Least, int Most, IReadOnlyList<(string Node, int Size)> Of)
{
    public int Size => Of[First].Size;
    // The sizes of all of them where the first of the two has this one. They are shares for another window.
    public IReadOnlyList<(string Node, int Share)> To(int size)
    {
        size = Math.Clamp(size, Least, Most); return Of.Select((one, i) => (one.Node, Math.Max(1, i == First ? size : i == First + 1 ? one.Size + Size - size : one.Size))).ToArray();
    }
}

// Where everything stands after a layout. A layer of a style finds everything here and by named points: it knows no place in the window.
public sealed class Places
{
    public PaneRect Window { get; }
    // From the lowest to the highest.
    public IReadOnlyList<Place> All { get; }
    // Seats that gave way (their shape says to what: a drawer, or the menu of the tools). Each is there when it is opened, one at a time.
    public IReadOnlyList<Place> Drawers { get; }
    private readonly IPartStyle style;
    // The borders that can be dragged.
    public IReadOnlyList<PlanEdge> Edges { get; init; } = Array.Empty<PlanEdge>();
    // The size of the text that they are for.
    public double Text { get; init; } = 1;
    // Whether a part that they do not name stays out of them.
    public bool Alone { get; init; }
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
    private const int ToolsWide = 240;
    public PaneRect DrawerAt(string seat, PartSize wants)
    {
        int top = All.Where(place => place.Seat.Id == Seats.Bar && place.At.Y <= Window.Y).Select(place => place.At.Bottom).DefaultIfEmpty(Window.Y).Max(), low = All.Where(place => place.Seat.Id == Seats.Keys && place.At.Bottom >= Window.Bottom).Select(place => place.At.Y).DefaultIfEmpty(Window.Bottom).Min();
        int high = Math.Max(0, low - top), wide = Window.Width, width = Math.Min((int)Math.Ceiling(wants.Width * Text), wide * 2 / 3), height = Math.Min((int)Math.Ceiling(wants.Height * Text), high * 2 / 3);
        return seat switch
        {
            Seats.Lookup => new PaneRect(Window.X, top, width, high),
            // The tools under the button that opens them, as wide as their names.
            Seats.Tools => new PaneRect(Window.X, top, Math.Min((int)Math.Ceiling(Math.Max(wants.Width, ToolsWide) * Text), wide), high),
            Seats.Under or Seats.Third or Seats.Corner => new PaneRect(Window.X, low - height, wide, height),
            // Over the views, and below the line in which the band says what state holds.
            Seats.Page or Seats.Views => Under(new PaneRect(Window.X + (wide - width) / 2, top, width, high)),
            Seats.Over => new PaneRect(Window.X, top, wide, height),
            _ => new PaneRect(Window.Right - width, top, width, high),
        };
    }

    private PaneRect Under(PaneRect at)
    {
        int band = All.Where(place => place.Seat.Id == Seats.Band && place.At.Overlaps(at)).Select(place => place.At.Bottom).DefaultIfEmpty(at.Y).Max();
        return new PaneRect(at.X, band, at.Width, Math.Max(0, at.Bottom - band));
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
        foreach (Place place in All) if (place.At.Width < 0 || place.At.Height < 0) wrong.Add($"{Name(place)} is less than nothing: {place.At.Width} by {place.At.Height}");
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
            && Equals(now.Further, next.Further) && now.Shapes.Count == next.Shapes.Count && now.Shapes.All(one => next.Shapes.GetValueOrDefault(one.Key) == one.Value);
        (Plan, Stands) = (plan, next);
        return !same;
    }

    // The set whose plan stands.
    private PlanSet? by;

    // What the views keep in Solve, whatever is dragged: in pixels, at any size of the text.
    private PartSize Keeps => Plan is not { Room: Room.Solve } ? default : Plan.Jumble ? new(200, 183) : new(210, 249);
    private bool Good(Places places, Places plain)
    {
        if (places.Faults().Count > 0) return false;
        PartSize keeps = Keeps; Place[] own = plain.Views.ToArray(); int i = 0;
        // Where the plan itself gives a view less, it has no less than that.
        foreach (Place view in places.Views) { PaneRect had = i < own.Length ? own[i].At : default; i++; if (view.At.Width < Math.Min(keeps.Width, had.Width) || view.At.Height < Math.Min(keeps.Height, had.Height)) return false; }
        return true;
    }

    // With the sizes that a person gave, where this window holds them; else the plan's own stand until it does.
    private Places Laid(PlanWindow window, IPartStyle style, Func<string, bool>? stands, Func<string, int>? sizes)
    {
        Places plain = by!.Lay(Stands!, window, style, stands); if (sizes == null) return plain;
        Places own = by.Lay(Stands!, window, style, stands, sizes); return Good(own, plain) ? own : plain;
    }

    /// <summary>A person drags this border so that the first of the two has `size`: the shares for it, or for as much of the way as no seat and no view gets too
    /// little.</summary>
    public IReadOnlyList<(string Node, int Share)> Drag(PlanWindow window, IPartStyle style, Func<string, bool>? stands, Func<string, int> sizes, PlanEdge edge, int size)
    {
        if (by == null || Stands == null) return edge.Of;
        Places plain = by.Lay(Stands, window, style, stands);
        bool holds(int at) { var to = edge.To(at).ToDictionary(one => one.Node, one => one.Share, StringComparer.Ordinal); return Good(by.Lay(Stands, window, style, stands, node => to.TryGetValue(node, out int own) ? own : sizes(node)), plain); }
        int good = edge.Size, asked = Math.Clamp(size, edge.Least, edge.Most); if (holds(asked)) return edge.To(asked);
        while (Math.Abs(asked - good) > 1) { int middle = (asked + good) / 2; if (holds(middle)) good = middle; else asked = middle; }
        return edge.To(good);
    }

    // The plan of a style that failed in this window, and the rooms of which that was said.
    private FloorPlan? failed;
    private readonly HashSet<(string Style, Room Room, bool Jumble)> said = new();

    /// <summary>Where everything stands in a room: `way` is what the window makes of its plan (focus mode, the large pair). A style's plan that throws, or
    /// whose layout breaks a rule (Places.Faults), gives its place to the plan behind it, for this room alone and while it fails: the forms, the
    /// layers and the other rooms stay the style's. `report` hears of each room once.</summary>
    public Places Lay(PlanSet set, Room room, bool jumble, Func<PlanSet, FloorPlan, FloorPlan> way, PlanWindow window, bool dragging, IPartStyle style, Action<string> report, IReadOnlyDictionary<string, string>? asked = null, Func<string, bool>? stands = null, Func<string, int>? sizes = null)
    {
        Places Of(PlanSet of, FloorPlan plan, bool keeps) { Take(of, way(of, plan), window, keeps, asked, stands); by = of; return Laid(window, style, stands, sizes); }
        FloorPlan own = set.Of(room, jumble);
        // It is of the plans behind already: there is nothing that could stand for it.
        if (set.Behind is not { } behind || own.Style != set.Style) { failed = null; return Of(set, own, dragging); }
        if (!dragging || !ReferenceEquals(failed, own))
        {
            string fault = "";
            // The arrangement that an edge is dragged with may not fit any more where another one of the same plan does.
            foreach (bool keeps in dragging ? new[] { true, false } : new[] { false })
                try { Places places = Of(set, own, keeps); if (places.Faults().FirstOrDefault() is not { } wrong) { failed = null; return places; } fault = wrong; }
                catch (Exception error) { fault = error.Message; }
            failed = own;
            if (said.Add((set.Style, room, jumble))) report($"the style {set.Style}, {room}{(jumble ? " with Jumble" : "")}: in a window of {window.Width} by {window.Height}, {fault}. The plan of {behind.Style} stands there");
        }
        return Of(behind, behind.Of(room, jumble), dragging);
    }
}
