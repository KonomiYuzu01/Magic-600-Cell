using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The layout history's recorder (ADR-D01.14): the frame's own arrangement (appearance, workspace, pane layout, view
// labels, key bindings and the maximised pair, FrameLayout's parts) is one step per change, made by hand or by a
// script, with its own undo, redo and roll (layout.undo, layout.redo, layout.roll). It never holds a move, and a
// move never moves it. One copy, shared by Look Lab's sample session (LabDemo) and the product (owner, 26 November
// 2026); it was Look Lab's own before, so the product's layout history stayed empty.
public sealed class LayoutTracker
{
    // The parts of a step, joined into one stored state.
    public const string Cut = "\n\u001e\n";
    // The sixth part: the maximised pair (ADR-D03.7). A stored arrangement does not hold it, so it is a part of its
    // own: maximising is a step that layout.undo takes back, and a restored step puts the pair back as it was.
    public const string Maximised = "maximised", MaximiseStep = "Maximise pair", RestoreStep = "Restore panes";
    public static string MaximisedPart(FrameModel model) => model.PairMaximised ? Maximised : "";
    // Puts back a step's pane layout and its maximised pair as one change of the frame model.
    public static bool ApplyPanes(FrameModel model, IReadOnlyList<string> parts) => model.Apply(parts[2], parts.Count > 5 && parts[5] == Maximised);
    public LayoutHistory Layout { get; }
    // A step was put back or a named run recorded: the host draws its History panel again.
    public event Action? Restored;
    public Func<LayoutStep, bool>? Journal { get; set; }
    public Func<string, string>? Title { get; set; }
    // The free pane that was opened, activated or moved last (FrameModel.LastFree).
    public Func<string?>? Last { get; set; }
    public LayoutStep Current => Layout.Steps[Layout.Cursor];
    public string Capture() => string.Join(Cut, state!());

    // The dock holds this same LayoutHistory for the lifetime of the frame.
    public void Picture(IReadOnlyList<LayoutStep> steps, int at, bool apply = true)
    {
        Layout.Close();
        var list = (List<LayoutStep>)Layout.Steps;
        list.Clear();
        list.AddRange(steps);
        Layout.RollTo(at);
        if (apply) Restore(Current); else Safe.Raise(Restored);
    }

    private void Add(string name, string value, string? merge = null)
    {
        if (Journal?.Invoke(new LayoutStep(name, value)) != true) Layout.Record(name, value, merge);
    }
    public bool Tracking => state != null;
    private readonly Func<string, string> workspaceName;
    private readonly Action flush;
    private Func<IReadOnlyList<string>>? state;
    private Action<IReadOnlyList<string>>? apply;
    private bool restoring;

    // workspaceName: a workspace's shown name; flush: the host lays out what a restored step changed. The host calls
    // Record after each rebuild of its frame (FrameLayout.Attach).
    public LayoutTracker(Func<string, string> workspaceName, Action flush, LayoutHistory? layout = null, Func<string, string>? title = null)
    {
        this.workspaceName = workspaceName; this.flush = flush; Layout = layout ?? new LayoutHistory(); Title = title;
    }

    public static bool Handles(string command) => command is "layout.undo" or "layout.redo" or "layout.roll";

    // Starts the history at the arrangement in force: "Opened".
    public void Track(Func<IReadOnlyList<string>> parts, Action<IReadOnlyList<string>> put)
    {
        state = parts; apply = put; Layout.Record("Opened", string.Join(Cut, parts()));
    }

    // After the frame was built again: one step for what changed, named by the first part that changed. A run of
    // changes to one appearance knob (or the scale) is one step.
    public void Record()
    {
        if (restoring || state == null || Layout.Cursor < 0) return;
        string[] before = Layout.Steps[Layout.Cursor].State.Split(Cut); IReadOnlyList<string> now = state();
        string name = "Arrange panes"; string? merge = null;
        if (now[0] != before[0])
        {
            string changed = now[0].Split('\n').Except(before[0].Split('\n')).FirstOrDefault() ?? "appearance";
            name = "Appearance: " + changed.Replace("=", " ");
            string key = changed.Split('=')[0]; if (key.StartsWith("knob.", StringComparison.Ordinal) || key == "scale") merge = key;
        }
        else if (now[1] != before[1]) name = "Workspace: " + workspaceName(now[1]);
        else if (now.Count > 4 && before.Length > 4 && now[4] != before[4]) name = "Key bindings";
        else if (now.Count > 5 && before.Length > 5 && now[5] != before[5] && now[2] == before[2]) name = now[5] == Maximised ? MaximiseStep : RestoreStep;
        else if (now.Count > 3 && before.Length > 3 && now[3] != before[3] && now[2] == before[2]) name = LayoutChanges.LabelsKind + ": " + now[3];
        else if (now[2] != before[2]) name = PaneStep(before[2], now[2]);
        Add(name, string.Join(Cut, now), merge);
    }

    private string PaneStep(string beforeJson, string nowJson)
    {
        try
        {
            using JsonDocument bDoc = JsonDocument.Parse(beforeJson), nDoc = JsonDocument.Parse(nowJson);
            JsonElement b = bDoc.RootElement, n = nDoc.RootElement;
            if (b.ValueKind != JsonValueKind.Object || n.ValueKind != JsonValueKind.Object) return "Arrange panes";
            string Name(string id) => Title?.Invoke(id) ?? id;
            if (b.TryGetProperty("focus", out JsonElement bf) && n.TryGetProperty("focus", out JsonElement nf) && bf.GetBoolean() != nf.GetBoolean())
                return LayoutChanges.FocusKind + ": " + LayoutChanges.OnOff(nf.GetBoolean());
            if (b.TryGetProperty("docks", out JsonElement bd) && n.TryGetProperty("docks", out JsonElement nd))
            {
                foreach (string side in new[] { "left", "right", "bottom" })
                {
                    string? was = bd.TryGetProperty(side, out JsonElement bv) && bv.ValueKind == JsonValueKind.String ? bv.GetString() : null;
                    string? isNow = nd.TryGetProperty(side, out JsonElement nv) && nv.ValueKind == JsonValueKind.String ? nv.GetString() : null;
                    if (was == isNow) continue;
                    return isNow != null ? "Open " + Name(isNow) : "Close " + Name(was!);
                }
            }
            if (b.TryGetProperty("centre", out JsonElement bc) && n.TryGetProperty("centre", out JsonElement nc))
            {
                string bRaw = bc.GetRawText(), nRaw = nc.GetRawText();
                if (bRaw != nRaw)
                {
                    var was = new List<string>(); var shown = new List<string>();
                    Panes(bc, was); Panes(nc, shown);
                    string[] opened = shown.Except(was).ToArray(), closed = was.Except(shown).ToArray();
                    if (opened.Length > 0) return "Open " + string.Join(", ", opened.Select(Name));
                    if (closed.Length > 0) return "Close " + string.Join(", ", closed.Select(Name));
                    if (ActiveChanged(bc, nc) is { } shownTab) return "Show " + Name(shownTab);
                    if (SameShape(bc, nc))
                        return ResizedPane(bc, nc) is { } sized ? "Resize " + Name(sized) : "Resize panes";
                    // Without the pane that moved, both arrangements are one. Where that is so of several, it is the one moved last.
                    string[] fits = shown.Where(p => p != FrameModel.Pair && Rest(bc, p) == Rest(nc, p)).ToArray();
                    string? moved = Last?.Invoke() is { } last && fits.Contains(last) ? last : fits.Length == 1 ? fits[0] : null;
                    return moved != null ? "Move " + Name(moved) : "Arrange panes";
                }
            }
            if (Title != null && b.TryGetProperty("pair", out JsonElement bp) && n.TryGetProperty("pair", out JsonElement np))
            {
                string? bArr = bp.TryGetProperty("arrangement", out JsonElement ba) ? ba.GetString() : null;
                string? nArr = np.TryGetProperty("arrangement", out JsonElement na) ? na.GetString() : null;
                if (bArr != nArr && nArr != null) return nArr == "side" ? "Views side by side" : "Views stacked";
                if (bp.TryGetProperty("ratio", out JsonElement br) && np.TryGetProperty("ratio", out JsonElement nr) && Math.Abs(br.GetDouble() - nr.GetDouble()) > 1e-9)
                    return "Resize views";
            }
        }
        catch (Exception ex) when (ex is JsonException or InvalidOperationException or KeyNotFoundException) { }
        return "Arrange panes";
    }

    private static void Panes(JsonElement node, List<string> into)
    {
        if (node.TryGetProperty("tabs", out JsonElement tabs)) { foreach (JsonElement t in tabs.EnumerateArray()) if (t.GetString() is { } s) into.Add(s); return; }
        Panes(node.GetProperty("a"), into); Panes(node.GetProperty("b"), into);
    }

    private static string? ActiveChanged(JsonElement a, JsonElement b)
    {
        if (a.TryGetProperty("tabs", out JsonElement at) && b.TryGetProperty("tabs", out JsonElement bt))
        {
            string[] ta = at.EnumerateArray().Select(x => x.GetString() ?? "").ToArray(), tb = bt.EnumerateArray().Select(x => x.GetString() ?? "").ToArray();
            int ai = a.GetProperty("active").GetInt32(), bi = b.GetProperty("active").GetInt32();
            return ta.SequenceEqual(tb) && ai != bi && bi >= 0 && bi < tb.Length ? tb[bi] : null;
        }
        if (a.TryGetProperty("split", out _) && b.TryGetProperty("split", out _))
            return ActiveChanged(a.GetProperty("a"), b.GetProperty("a")) ?? ActiveChanged(a.GetProperty("b"), b.GetProperty("b"));
        return null;
    }

    private static bool SameShape(JsonElement a, JsonElement b)
    {
        if (a.TryGetProperty("tabs", out JsonElement at) && b.TryGetProperty("tabs", out JsonElement bt))
            return at.EnumerateArray().Select(x => x.GetString()).SequenceEqual(bt.EnumerateArray().Select(x => x.GetString()));
        if (a.TryGetProperty("split", out JsonElement sa) && b.TryGetProperty("split", out JsonElement sb))
            return sa.GetString() == sb.GetString() && SameShape(a.GetProperty("a"), b.GetProperty("a")) && SameShape(a.GetProperty("b"), b.GetProperty("b"));
        return false;
    }

    private static string? ResizedPane(JsonElement a, JsonElement b)
    {
        if (!a.TryGetProperty("split", out _)) return null;
        if (Math.Abs(a.GetProperty("ratio").GetDouble() - b.GetProperty("ratio").GetDouble()) > 1e-9)
        {
            var left = new List<string>(); var right = new List<string>();
            Panes(b.GetProperty("a"), left); Panes(b.GetProperty("b"), right);
            string[] free = left.Contains(FrameModel.Pair) ? right.Where(p => p != FrameModel.Pair).ToArray() : left.Where(p => p != FrameModel.Pair).ToArray();
            return free.Length == 1 ? free[0] : null;
        }
        return ResizedPane(a.GetProperty("a"), b.GetProperty("a")) ?? ResizedPane(a.GetProperty("b"), b.GetProperty("b"));
    }

    // How the panes stand without this one, or null where it is the only one.
    private static string? Rest(JsonElement node, string pane)
    {
        if (node.TryGetProperty("tabs", out JsonElement tabs))
            return string.Join("\n", tabs.EnumerateArray().Select(x => x.GetString()).Where(x => x != pane)) is { Length: > 0 } left ? left : null;
        string? a = Rest(node.GetProperty("a"), pane), b = Rest(node.GetProperty("b"), pane);
        return a == null ? b : b == null ? a : $"{node.GetProperty("split").GetString()}({a}|{b})";
    }

    public bool Restore(LayoutStep? step)
    {
        if (step == null || apply == null) return false;
        restoring = true;
        try { apply(step.State.Split(Cut)); flush(); } finally { restoring = false; }
        Safe.Raise(Restored);
        return true;
    }

    // One named step for everything the change does.
    public void Run(string name, Action change)
    {
        restoring = true;
        try { change(); flush(); } finally { restoring = false; }
        if (state != null) Add(name, Capture());
        Safe.Raise(Restored);
    }

    // layout.undo, layout.redo and layout.roll: why nothing moved, or null.
    public string? Execute(string command, string? argument) => command switch
    {
        "layout.undo" => Restore(Layout.Undo()) ? null : "No layout change to undo",
        "layout.redo" => Restore(Layout.Redo()) ? null : "No layout change to redo",
        _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int step) && Restore(Layout.RollTo(step)) ? null
            : argument == null ? "Roll the layout: it needs the number of a layout step" : "The layout history is already there",
    };
}
