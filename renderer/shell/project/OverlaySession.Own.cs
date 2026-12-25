using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The solver's own changes (K2 C2): what differs in this window from what the program ships, what the solver's file has of
/// it, and the two things that the solver does with it. "Keep" gives the host the whole file with the change in it, "Put back"
/// the file without it; the host alone writes. Both files are made from the one that the host told of last.
/// A value is compared as the file would have it: by its place (<c>layouts.solve</c>, <c>keymap.global.F8</c>,
/// <c>theme.density</c>, <c>tools.residuals</c>) and as one JSON text.
/// </summary>
public sealed partial class OverlaySession
{
    // What the solver's hand wrote at one place: what the file had there and what it has, null for no entry, and where in its
    // list the entry stood. `Working` is the arrangement that a layout which is not in use lost with it.
    private sealed record OwnWrite(string Place, string? Was, string? Now, int At, string? Working = null);

    // The customisations that a mark stands for: the digest that is in force under it now, the file that the session's step
    // to it left, and the file that the step made. Writes by hand change the first alone.
    private sealed class Mark(string digest, JsonObject? from)
    {
        public string Digest { get; set; } = digest;
        public JsonObject? From { get; } = from;
        public JsonObject? To { get; set; }
    }

    private readonly Dictionary<string, Mark> _marks = new(StringComparer.Ordinal);
    // What was written with a step of the window's layout history: its undo takes that back too.
    private readonly ConditionalWeakTable<LayoutStep, List<OwnWrite>> _writes = new();
    private WorkspaceSet? _shippedLayouts;
    // The solver's file as the host told of it last, or null while it cannot be read; the last one that could be read, which
    // the list goes by meanwhile; and the digest of the last write by hand.
    private JsonObject? _file, _known;
    private string? _written;
    // A part of each layout step, so that putting back what no other part has is a step as well.
    private int _own, _backs;

    /// <summary>The solver's file, the state of a change or a change itself is another now.</summary>
    public event Action? Changed;

    // ----- the list -----

    // The appearance's values that the overlay file has no place for.
    private static readonly string[] NoPlaces = { "theme.contrast", "theme.motion", "theme.rewards" };
    private static readonly string[] Order = { "layouts.", "keys.", "keymap.", "theme.density", "theme.", "tools." };

    /// <summary>What differs from what the program ships: layouts, keys, density, theme, tools.</summary>
    public IReadOnlyList<OwnChange> Own()
    {
        if (Off != null || _window == null) return Array.Empty<OwnChange>();
        SortedDictionary<string, string> live = Live(), file = Entries(_known);
        IReadOnlyDictionary<string, string> left = LeftOut();
        var all = new List<OwnChange>(); var places = live.Keys.Union(file.Keys).ToList();
        OwnChange Change(string place, IReadOnlyList<string> covers, PreviewChange line)
        {
            string? why = covers.Select(left.GetValueOrDefault).FirstOrDefault(reason => reason != null);
            bool stands = covers.Any(live.ContainsKey), same = covers.All(p => live.GetValueOrDefault(p) == file.GetValueOrDefault(p)), can = why == null && !covers.Any(NoPlaces.Contains);
            return new OwnChange(place, line.What, line.After, line.Before ?? OwnChanges.Shipped, why != null ? !stands : same, can,
                why != null ? (stands ? OwnChanges.CannotKeep : NotInUse) + ": " + why : !can ? OwnChanges.NoPlace : same ? null : OwnChanges.NotKept) { Covers = covers };
        }
        // The keys of a key set are one change, whether the set is in use or its keys are kept.
        if (SetIn(live) is { } set)
        {
            all.Add(Change("keys." + set.Name, set.Covers, new PreviewChange("Key set", KeySets.Default, set.Name)));
            places.RemoveAll(set.Covers.Contains);
        }
        foreach (string place in places) all.Add(Change(place, new[] { place }, LineAt(place, live, file)));
        return all.OrderBy(change => Array.FindIndex(Order, start => change.Place.StartsWith(start, StringComparison.Ordinal))).ToArray();
    }

    /// <summary>What closing the program lets go: the changes that were tried and not kept.</summary>
    public IReadOnlyList<OwnChange> NotKept => Own().Where(change => change.Waits).ToArray();

    // The host names an entry that is out of use by its place, or by its number in the file.
    private IReadOnlyDictionary<string, string> LeftOut()
    {
        var left = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (OverlayLeft entry in InForce!.Left)
        {
            string place = entry.Place.Replace("theme.knobs.", "theme.knob.").Replace("theme.colours.", "theme.override.");
            if (place == "theme.family") place = "theme.theme";
            int at = place.IndexOf('[');
            if (at > 0)
            {
                if (_known?[place[..at]] is not JsonArray list || !int.TryParse(place[(at + 1)..^1], NumberStyles.None, CultureInfo.InvariantCulture, out int number) || number >= list.Count) continue;
                place = PlaceOf(place[..at], list[number]!);
            }
            left.TryAdd(place, entry.Reason);
        }
        return left;
    }

    private PreviewChange LineAt(string place, IReadOnlyDictionary<string, string> live, IReadOnlyDictionary<string, string> file)
    {
        static JsonElement? Side(string? json) => json == null ? null : JsonDocument.Parse(json).RootElement;
        string[] at = place.Split('.', 3); string? now = live.GetValueOrDefault(place);
        switch (at[0])
        {
            case "theme": return LookLine(place["theme.".Length..], _window!.Look.Store(), _shippedLook);
            case "tools": return new PreviewChange("Tool " + place["tools.".Length..], "built-in", Text(Side(file.GetValueOrDefault(place) ?? "{}")!.Value, "module") ?? "own");
            case "keymap":
                string? shipped = _shippedKeys!.Bindings.FirstOrDefault(b => b.Context == at[1] && b.Key == at[2]) is { } bound ? Bound(bound) : null;
                return KeyLine(at[1], at[2], new OverlayChange(place, Side(shipped), Side(now ?? file.GetValueOrDefault(place) ?? shipped), null));
            default:
                string id = at[1]; bool known = _shippedLayouts!.Stored.ContainsKey(id);
                PreviewChange line = LayoutLine(id, new OverlayChange(place, known ? Side(LayoutText(id, _shippedLayouts.Names[id], _shippedLayouts.Stored[id])) : null,
                    Side(now ?? (known ? LayoutText(id, _shippedLayouts.Names[id], _shippedLayouts.Stored[id]) : file.GetValueOrDefault(place))), null));
                return line with { Before = line.Before ?? (known ? OwnChanges.Shipped : OwnChanges.None) };
        }
    }

    // ----- what stands in this window, and what the file has -----

    private SortedDictionary<string, string> Live()
    {
        IOverlayWindow window = _window!; FrameModel probe = LayoutPreviews.CopyOf(window.Model);
        SortedDictionary<string, string> all = LookEntries(window.Look.Store()), file = Entries(_known);
        foreach (string id in window.Layouts.Order)
            if (LayoutEntry(probe, id, id == window.Layout ? window.Model.Store() : window.Keeps?.Working(id) ?? window.Layouts.Stored[id]) is { } own) all["layouts." + id] = own;
        foreach (var (place, row) in KeyEntries(window.Keys))
            // The session's router runs a tool's key: this window lets go of it, and the file has its row.
            all[place] = InForce!.ToolKeys.ContainsKey(place["keymap.".Length..]) && file.TryGetValue(place, out string? tool) ? tool : row;
        // A tool stands as the file has it, unless the host left it out: this window changes none.
        IReadOnlyDictionary<string, string> left = LeftOut();
        foreach (var (place, tool) in file.Where(entry => entry.Key.StartsWith("tools.", StringComparison.Ordinal) && !left.ContainsKey(entry.Key))) all[place] = tool;
        return all;
    }

    // The values of a stored appearance that are not the product's, as the file has them. A knob on its own default is none.
    private SortedDictionary<string, string> LookEntries(string stored)
    {
        var all = new SortedDictionary<string, string>(StringComparer.Ordinal); var product = Values(_shippedLook); var now = Values(stored);
        foreach (string name in now.Keys.Union(product.Keys))
        {
            string? value = now.GetValueOrDefault(name);
            if (value == product.GetValueOrDefault(name)) continue;
            string[] at = name.Split('.', 3);
            if (at[0] == "knob" && value != null && !product.ContainsKey(name) && _window!.Look.Themes.First(t => t.Id == at[1]).Knobs[at[2]].Default == Number(value)) continue;
            all["theme." + name] = value == null ? "null" : name == "scale" || at[0] == "knob" ? Json(Number(value)) : at[0] == "override" ? "[" + string.Join(",", value.Split(' ').Select(part => Json(Number(part)))) + "]" : JsonSerializer.Serialize(value);
        }
        return all;
    }

    private static double Number(string text) => double.Parse(text, NumberStyles.Float, CultureInfo.InvariantCulture);
    private static string Json(double number) => number.ToString("R", CultureInfo.InvariantCulture);

    // A layout as this frame stores it; null for one that stands as the program ships it. Focus mode is no arrangement.
    private string? LayoutEntry(FrameModel probe, string id, string arrangement)
    {
        string name = _window!.Layouts.Names[id], own = Stored(probe, arrangement);
        return _shippedLayouts!.Stored.TryGetValue(id, out string? shipped) && _shippedLayouts.Names[id] == name && Stored(probe, shipped) == own ? null : LayoutText(id, name, own);
    }

    private static string Stored(FrameModel probe, string arrangement)
    {
        if (!probe.Apply(arrangement)) return arrangement;
        probe.SetFocusMode(false);
        return probe.Store();
    }

    private static string LayoutText(string id, string name, string arrangement) =>
        new JsonObject { ["id"] = id, ["name"] = name, ["arrangement"] = JsonNode.Parse(arrangement) }.ToJsonString();

    // The keys of a map that are not the product's; a key that is let go has an empty row.
    private SortedDictionary<string, string> KeyEntries(Keymap keys)
    {
        var all = new SortedDictionary<string, string>(StringComparer.Ordinal);
        static string At(Binding b) => "keymap." + b.Context + "." + b.Key;
        foreach (Binding own in keys.Bindings.Except(_shippedKeys!.Bindings)) all[At(own)] = Bound(own);
        foreach (Binding gone in _shippedKeys.Bindings.Where(b => !keys.Bindings.Any(own => own.Key == b.Key && own.Context == b.Context))) all[At(gone)] = Bound(new Binding(gone.Key, gone.Context, "", null, null));
        foreach (string tool in InForce!.ToolKeys.Keys.Where(key => !keys.Bindings.Any(own => own.Context + "." + own.Key == key))) all.TryAdd("keymap." + tool, "null");
        return all;
    }

    private static string Bound(Binding binding)
    {
        var json = new JsonObject { ["key"] = binding.Key, ["context"] = binding.Context, ["command"] = binding.Command };
        if (binding.Argument != null) json["argument"] = binding.Argument;
        if (binding.Label != null) json["label"] = binding.Label;
        return json.ToJsonString();
    }

    // The key set whose every key stands, the one with the most keys.
    private (string Name, IReadOnlyList<string> Covers)? SetIn(IReadOnlyDictionary<string, string> live)
    {
        (string, IReadOnlyList<string>)? found = null; int most = 0;
        foreach (var (name, keys) in _window!.KeySets)
        {
            var own = KeyEntries(keys).Where(entry => entry.Value != "null").ToArray();
            if (own.Length > most && own.All(entry => live.GetValueOrDefault(entry.Key) == entry.Value)) (found, most) = ((name, own.Select(entry => entry.Key).ToArray()), own.Length);
        }
        return found;
    }

    private static string PlaceOf(string part, JsonNode entry) => part + "." + (part switch { "layouts" => entry["id"], "keymap" => entry["context"] + "." + entry["key"], _ => entry["replaces"] });

    // The entries of an overlay file (rust/c600-overlay/src/form.rs) by their places.
    private SortedDictionary<string, string> Entries(JsonObject? file)
    {
        var all = new SortedDictionary<string, string>(StringComparer.Ordinal);
        if (file == null) return all;
        FrameModel probe = LayoutPreviews.CopyOf(_window!.Model);
        static string Value(JsonNode value) => value is JsonArray list ? "[" + string.Join(",", list.Select(one => Value(one!))) + "]" : value.GetValueKind() == JsonValueKind.Number ? Json(Number(value.ToJsonString())) : value.ToJsonString();
        foreach (string part in new[] { "layouts", "keymap", "tools" })
            foreach (JsonNode? entry in file[part] as JsonArray ?? new JsonArray())
                all.TryAdd(PlaceOf(part, entry!), part switch
                {
                    "layouts" => LayoutText((string)entry!["id"]!, (string)entry["name"]!, Stored(probe, entry["arrangement"]!.ToJsonString())),
                    "keymap" => Bound(new Binding((string)entry!["key"]!, (string)entry["context"]!, (string)entry["command"]!, (string?)entry["argument"], (string?)entry["label"])),
                    _ => entry!.ToJsonString(),
                });
        foreach (var (name, value) in file["theme"] as JsonObject ?? new JsonObject())
        {
            if (value is not JsonObject families) { all["theme." + (name == "family" ? "theme" : name)] = Value(value!); continue; }
            foreach (var (family, values) in families) foreach (var (id, one) in values!.AsObject()) all["theme." + (name == "knobs" ? "knob." : "override.") + family + "." + id] = Value(one!);
        }
        return all;
    }

    // Sets one place of a file, or clears it. A list's entry keeps its number, or gets the one it had; the answer is the number.
    private static int Put(JsonObject file, string place, string? value, int number = -1)
    {
        string[] at = place.Split('.', 3);
        if (at[0] != "theme")
        {
            if (file[at[0]] is not JsonArray list) file[at[0]] = list = new JsonArray();
            int was = -1;
            for (int i = list.Count - 1; i >= 0; i--) if (PlaceOf(at[0], list[i]!) == place) { list.RemoveAt(i); was = i; }
            if (value != null) list.Insert(was >= 0 ? was : number >= 0 ? Math.Min(number, list.Count) : list.Count, JsonNode.Parse(value));
            return was;
        }
        static JsonObject In(JsonObject of, string name) { if (of[name] is not JsonObject inner) of[name] = inner = new JsonObject(); return inner; }
        JsonObject theme = In(file, "theme"), values = theme; string field = at[1] == "theme" ? "family" : at[1]; string[] part = at.Length < 3 ? at : at[2].Split('.', 2);
        if (at.Length == 3) (values, field) = (In(In(theme, at[1] == "knob" ? "knobs" : "colours"), part[0]), part[1]);
        if (value != null) values[field] = JsonNode.Parse(value); else values.Remove(field);
        // A family without a value has no place in the file.
        foreach (string group in new[] { "knobs", "colours" })
            if (theme[group] is JsonObject families)
            {
                foreach (string empty in families.Where(family => family.Value!.AsObject().Count == 0).Select(family => family.Key).ToArray()) families.Remove(empty);
                if (families.Count == 0) theme.Remove(group);
            }
        return -1;
    }

    // ----- keep and put back -----

    // The whole file, by the host's own way: prepared and committed. What is in force after it, or null, and what the host says.
    private (OverlayLaid? Laid, string? Why) Write(JsonObject to)
    {
        // The host holds one preview, so the one that this window showed is over.
        if (_window!.Previews is { Overlay: not null } held) held.Dismiss();
        if (_host!.Preview(to.ToJsonString(), out ulong number) != Ok) return (null, Plain(_host.LastError()));
        OverlayOutcome outcome = Outcome(_host.Commit(number));
        if (outcome.Laid is { } laid)
        {
            LogNew(laid);
            (InForce, _written, _marks[_mark].Digest) = (laid, laid.Digest, laid.Digest);
        }
        return (outcome.Laid, outcome.Message);
    }

    // The keys and the layouts after a write by hand. The appearance stands as it is: what was written stood already, or the
    // step that goes with the write changes it.
    private void TakeWritten(OverlayLaid laid) { _window!.TakeKeys(laid.Keys); _window.TakeLayouts(laid.Layouts, null); }

    // The same with nothing moving: the step in force is put back over it.
    private void StandOver(OverlayLaid laid)
    {
        LayoutTracker tracker = _window!.Tracker;
        _taking = () => TakeWritten(laid);
        try { tracker.Restore(tracker.Layout.Steps[tracker.Layout.Cursor]); } finally { _taking = null; }
    }

    // What a change by hand waits for before the file is written: the keys on their way, and the file as it is now.
    private string? Ready()
    {
        _window!.SettleKeys();
        Follow(null, again: false);
        _window.Tracker.Record();
        _window.Tracker.Layout.Close();
        return _file == null ? UnreadableLine : Waiting is { } waits ? WaitingLine(waits, null) : null;
    }

    private string? KeepReason(string? place)
    {
        OwnChange[] all = Own().Where(change => place == null || change.Place == place).ToArray();
        return all.Any(change => change.Waits) ? null : place != null && all.Length == 0 ? OwnChanges.NoChange + " at " + place : all.FirstOrDefault(change => !change.CanKeep)?.Note ?? OwnChanges.NothingToKeep;
    }

    private string? Keep(string? place)
    {
        if (Ready() is { } late) return late;
        OwnChange[] asked = Own().Where(change => change.Waits && (place == null || change.Place == place)).ToArray();
        if (asked.Length == 0) return KeepReason(place);
        SortedDictionary<string, string> live = Live(), file = Entries(_file); var to = (JsonObject)_file!.DeepClone();
        OwnWrite[] writes = asked.SelectMany(change => change.Covers).Select(at => new OwnWrite(at, file.GetValueOrDefault(at), live.GetValueOrDefault(at), Put(to, at, live.GetValueOrDefault(at)))).ToArray();
        IReadOnlyList<OverlayLeft> before = InForce!.Left;
        var (laid, why) = Write(to);
        if (laid != null)
        {
            // The undo of the step that made a change takes back what was written of it.
            foreach (OwnWrite write in writes) if (Maker(write) is { } step) _writes.GetOrCreateValue(step).Add(write);
            StandOver(laid);
        }
        Follow(null, again: false);
        if (laid == null) return why;
        OverlayLeft[] left = laid.Left.Except(before).ToArray();
        _window!.Say(why ?? OwnChanges.KeptLine(asked) + (left.Length == 0 ? "" : "; " + LeftWords(left)), why != null || left.Length > 0);
        return null;
    }

    // The step of the window's layout history from which on a value stands, or null for one from before it.
    private LayoutStep? Maker(OwnWrite write)
    {
        LayoutHistory layout = _window!.Tracker.Layout; FrameModel probe = LayoutPreviews.CopyOf(_window.Model); string[] at = write.Place.Split('.', 3);
        // Null: the step says nothing of that place, as of a layout that it does not show.
        bool? Has(LayoutStep step)
        {
            string[] parts = step.State.Split(LayoutTracker.Cut);
            return at[0] switch
            {
                "theme" => LookEntries(parts[0]).GetValueOrDefault(write.Place) == write.Now,
                "layouts" => parts[1] != at[1] || !_window.Layouts.Names.ContainsKey(at[1]) ? null : LayoutEntry(probe, at[1], parts[2]) == write.Now,
                "keymap" => parts[4] == _window.KeySet,
                _ => null,
            };
        }
        int made = layout.Cursor;
        while (made > 0 && Has(layout.Steps[made - 1]) != false) made--;
        return made > 0 ? layout.Steps[made] : null;
    }

    private string? PutBack(string? place)
    {
        string? late = Ready();
        if (Own().FirstOrDefault(one => one.Place == place) is not { } change) return OwnChanges.NoChange + " at " + place;
        IOverlayWindow window = _window!; SortedDictionary<string, string> file = Entries(_known);
        var writes = new List<OwnWrite>(); OverlayLaid? laid = null; string? why = null;
        if (change.Covers.Any(file.ContainsKey))
        {
            if (late != null) return late;
            var to = (JsonObject)_file!.DeepClone();
            foreach (string at in change.Covers.Where(file.ContainsKey)) writes.Add(new OwnWrite(at, file[at], null, Put(to, at, null)));
            (laid, why) = Write(to);
            if (laid == null) { Follow(null, again: false); return why; }
        }
        string? layout = change.Place.StartsWith("layouts.", StringComparison.Ordinal) ? change.Place["layouts.".Length..] : null;
        if (layout != null && layout != window.Layout && window.Keeps?.Working(layout) is { } working) writes.Add(new OwnWrite(change.Place, null, null, -1, working));
        window.Tracker.Run(OwnChanges.StepName(change), () =>
        {
            _own = ++_backs;
            if (laid != null) TakeWritten(laid);
            if (layout != null) { if (window.Layouts.Stored.ContainsKey(layout)) window.ResetLayout(layout); return; }
            if (change.Covers.Any(at => at.StartsWith("keymap.", StringComparison.Ordinal))) { if (window.KeySet is { } inUse && inUse != KeySets.Default) window.UseKeySet(KeySets.Default); return; }
            string look = window.Look.Store(), shipped = LookOver(look, _shippedLook, change.Covers.ToDictionary(at => at["theme.".Length..], _ => "", StringComparer.Ordinal), new Dictionary<string, string>());
            if (look != shipped) window.TakeLook(shipped);
        });
        _writes.GetOrCreateValue(window.Tracker.Layout.Steps[window.Tracker.Layout.Cursor]).AddRange(writes);
        Follow(null, again: false);
        window.Say(why ?? OwnChanges.BackLine(change), why != null);
        return null;
    }

    // ----- a dragged layout as one line of the console -----

    /// <summary>The argument of <c>work.layout.set</c> that has a whole arrangement, and the preview that it makes.</summary>
    public const string LineArgument = "arrange:", LineId = "layout.line", LineName = "Layout line";

    /// <summary>A pane or a divider was dragged: the console gets the call that makes the whole layout again. Its quotes are
    /// single ones, so that the line can be read; the call takes both.</summary>
    public void Dragged()
    {
        if (_window is not { Previews: not null } window) return;
        string arrangement = window.Model.Store();
        window.Feed.Console.Log(CallLine.Echo(LayoutPreviews.ApplyRow, LineArgument + (arrangement.Contains('\'') ? arrangement : arrangement.Replace('"', '\''))));
    }

    // The arrangement of such a call, or null for any other.
    private static string? LineOf(string command, string? argument) =>
        command != LayoutPreviews.ApplyRow || argument?.StartsWith(LineArgument, StringComparison.Ordinal) != true ? null
        : argument.Contains('"') ? argument[LineArgument.Length..] : argument[LineArgument.Length..].Replace('\'', '"');

    // ----- the way back and forth, with what was written -----

    private bool Written(LayoutStep step) => _writes.TryGetValue(step, out List<OwnWrite>? writes) && writes.Count > 0;

    // The steps between the one in force and `to`, each with whether it is taken back, in the order in which they go.
    private IEnumerable<LayoutStep> Between(int to)
    {
        LayoutHistory layout = _window!.Tracker.Layout; int from = layout.Cursor;
        return to < from ? Enumerable.Range(to + 1, from - to).Reverse().Select(i => layout.Steps[i]) : Enumerable.Range(from + 1, to - from).Select(i => layout.Steps[i]);
    }

    // The window's own steps up to `to`, under the same customisations. What was written with them goes with them, on the
    // solver's press; a place that another hand has written since keeps what it has.
    private string? Walk(int to, UserEvent? asked)
    {
        IOverlayWindow window = _window!; LayoutTracker tracker = window.Tracker; bool back = to < tracker.Layout.Cursor;
        OwnWrite[] writes = Between(to).Where(Written).SelectMany(step => { var all = _writes.GetOrCreateValue(step); return back ? all.AsEnumerable().Reverse() : all; }).ToArray();
        OverlayLaid? laid = null; string? why = writes.Length > 0 && asked != null && _file == null ? UnreadableLine : null;
        if (writes.Length > 0 && asked != null && _file != null)
        {
            SortedDictionary<string, string> file = Entries(_file); var next = (JsonObject)_file.DeepClone(); bool other = false;
            foreach (OwnWrite write in writes)
            {
                (string? has, string? gets) = back ? (write.Now, write.Was) : (write.Was, write.Now);
                if (has == gets || file.GetValueOrDefault(write.Place) != has) continue;
                Put(next, write.Place, gets, write.At); other = true;
                if (gets == null) file.Remove(write.Place); else file[write.Place] = gets;
            }
            if (other) (laid, why) = Write(next);
        }
        _taking = () =>
        {
            if (laid != null) TakeWritten(laid);
            foreach (OwnWrite write in writes.Where(write => write.Working != null))
                if (back) window.Keeps?.Keep(write.Place["layouts.".Length..], write.Working!, ""); else window.ResetLayout(write.Place["layouts.".Length..]);
        };
        try { tracker.Execute(RollRow, to.ToString(CultureInfo.InvariantCulture)); } finally { _taking = null; }
        if (laid != null || why != null) Follow(null, again: false);
        return why;
    }

    // One step that the session holds, `go`. The session's own change can go back or forth only from the file that its step
    // left: what the solver's hand has written over that is set aside for the step, and written again after it.
    private string? Across(string way, UserEvent? asked, Func<string?> go)
    {
        JsonObject? Wanted() => way == UndoRow ? _marks[_mark].To : Beyond(way) is { } next ? _marks[next].From : null;
        bool Over() => asked != null && Waiting == null && _file != null && Wanted() is { } wanted && !JsonNode.DeepEquals(wanted, _file);
        if (!Over()) return go();
        Follow(null, again: false);
        if (!Over()) return go();
        JsonObject wants = Wanted()!; SortedDictionary<string, string> had = Entries(_file), left = Entries(wants);
        if (Write((JsonObject)wants.DeepClone()) is { Laid: null, Why: var refused }) return refused;
        string? why = go();
        if (_file == null) return why ?? UnreadableLine;
        var again = (JsonObject)_file.DeepClone();
        foreach (string place in had.Keys.Union(left.Keys).Where(place => had.GetValueOrDefault(place) != left.GetValueOrDefault(place))) Put(again, place, had.GetValueOrDefault(place));
        var (laid, late) = Write(again);
        if (laid != null) StandOver(laid);
        Follow(null, again: false);
        return why ?? late;
    }
}
