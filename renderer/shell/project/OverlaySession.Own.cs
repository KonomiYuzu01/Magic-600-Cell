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
    // list the entry stood. `Back` and `Forth` are for what this window alone has there and no step says, as the arrangement of
    // a layout that is not in use: they go with the undo and the redo. `Aside`: the entry was not in the file, but set aside.
    private sealed record OwnWrite(string Place, string? Was, string? Now, int At, Action? Back = null, Action? Forth = null, bool Aside = false);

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
    // the list goes by meanwhile; and the digest of the last write by hand since the session's last change.
    private JsonObject? _file, _known;
    private string? _written;
    // The digest of the file on the disk that `_file` was read from, or null without one: a write of a changed `_file` names it,
    // and the host refuses it when another window, such as a practice copy, has written since.
    private string? _base;
    // The entries that the host would leave out of a file, by their places, each with its value and why: they are not written.
    private readonly Dictionary<string, (string Value, string Reason)> _refused = new(StringComparer.Ordinal);
    // The file before the session's last change and after it, as far as this window saw it: what the change is.
    private (JsonObject? From, JsonObject? To)? _change;
    // A part of each layout step, so that putting back what no other part has is a step as well.
    private int _own, _backs;

    /// <summary>The solver's file, the state of a change or a change itself is another now.</summary>
    public event Action? Changed;

    // ----- the list -----

    /// <summary>The program's own settings: what the overlay file has no place for is kept there at once, with no "Keep". Null
    /// until the window has read them.</summary>
    internal OwnSettings? Settings { get; set; }
    private const string SetPlace = "keys.";
    private static readonly string[] Order = { "layouts.", SetPlace, "keymap.", "theme.density", "theme.", "tools." };

    /// <summary>What differs from what the program ships: layouts, keys, density, theme, tools.</summary>
    public IReadOnlyList<OwnChange> Own()
    {
        IReadOnlyList<OwnChange> own = Off != null || _window == null ? Array.Empty<OwnChange>() : Listed();
        Differs = own.Any(change => !change.Kept);
        return own;
    }

    private IReadOnlyList<OwnChange> Listed()
    {
        SortedDictionary<string, string> live = Live(), file = Entries(_known);
        IReadOnlyDictionary<string, string> left = LeftOut();
        var all = new List<OwnChange>(); var places = live.Keys.Union(file.Keys).ToList();
        OwnChange Change(string place, IReadOnlyList<string> covers, PreviewChange line)
        {
            string? arrangement = null;
            if (place.StartsWith("layouts.", StringComparison.Ordinal) && live.TryGetValue(place, out string? liveLayout))
            {
                try { arrangement = JsonNode.Parse(liveLayout)?["arrangement"]?.ToJsonString(); } catch (JsonException) { }
            }
            // The program's own settings are written as they change, so they never wait for a "Keep".
            if (covers.Any(OwnSettings.Holds))
            {
                if (Settings != null && covers.Any(Settings.IsRunOnly))
                    return new OwnChange(place, line.What, line.After, line.Before ?? OwnChanges.Shipped, false, false, OwnChanges.ThisRun) { Covers = covers };
                string? unwritten = Settings == null ? OwnSettings.NotRead : Settings.Why;
                return new OwnChange(place, line.What, line.After, line.Before ?? OwnChanges.Shipped, unwritten == null, false, unwritten == null ? null : OwnChanges.NotKept + ": " + unwritten) { Covers = covers };
            }
            string? why = covers.Select(p => left.GetValueOrDefault(p) ?? (_refused.TryGetValue(p, out var no) && no.Value == live.GetValueOrDefault(p) ? no.Reason : null)).FirstOrDefault(reason => reason != null);
            bool stands = covers.Any(live.ContainsKey), same = covers.All(p => live.GetValueOrDefault(p) == file.GetValueOrDefault(p));
            bool kept = why != null ? !stands : same, here = !kept && Settings?.Brings(place) == true;
            return new OwnChange(place, line.What, line.After, line.Before ?? OwnChanges.Shipped, kept, why == null,
                why != null ? (here ? OwnChanges.HereOnly : stands ? OwnChanges.CannotKeep : NotInUse) + ": " + why : same ? null : here ? OwnChanges.HereOnly : OwnChanges.NotKept) { Covers = covers, Here = here, Arrangement = arrangement };
        }
        // The keys of a key set are one change, whether the set is in use or its keys are kept.
        if (SetIn(live) is { } set)
        {
            all.Add(Change(SetPlace + set.Name, set.Covers, new PreviewChange("Key set", KeySets.Default, set.Name)));
            places.RemoveAll(set.Covers.Contains);
        }
        foreach (string place in places) all.Add(Change(place, new[] { place }, LineAt(place, live, file)));
        return all.OrderBy(change => Array.FindIndex(Order, start => change.Place.StartsWith(start, StringComparison.Ordinal))).ToArray();
    }

    /// <summary>Every change that the customisations do not have. Closing the program lets go those that are not
    /// <see cref="OwnChange.Here"/>, and <see cref="OwnChange.CanKeep"/> tells the ones that "Keep" can write.</summary>
    public IReadOnlyList<OwnChange> NotKept => Own().Where(change => !change.Kept).ToArray();

    /// <summary>The same for the one question of a close. It asks where at least one of them can be kept, and names them all then:
    /// one that cannot be kept is lost whatever the solver answers. Another solve loses none. A layout of which only a dock's
    /// panel was opened or closed does not ask: every look at a list does that. What the settings bring back is not lost.</summary>
    internal IReadOnlyList<Loss> Lost => NotKept.Where(change => !change.Here).ToArray() is var lost && lost.Any(change => change.CanKeep && !OnlyDocks(change.Place)) ? lost.Select(change => new Loss(OwnChanges.LostLine(change))).ToArray() : Array.Empty<Loss>();

    private bool OnlyDocks(string place)
    {
        if (!place.StartsWith("layouts.", StringComparison.Ordinal)) return false;
        string? Panes(IReadOnlyDictionary<string, string> all)
        {
            if ((all.GetValueOrDefault(place) ?? LayoutOf(_shippedLayouts!, place["layouts.".Length..])) is not { } text) return null;
            JsonNode layout = JsonNode.Parse(text)!; (layout["arrangement"] as JsonObject)?.Remove("docks"); return layout.ToJsonString();
        }
        return Panes(Live()) == Panes(Entries(_known));
    }

    // The host names an entry that is out of use by its place, or by its number in the file.
    private IReadOnlyDictionary<string, string> LeftOut() => LeftOut(InForce!.Left, _known);
    private static IReadOnlyDictionary<string, string> LeftOut(IReadOnlyList<OverlayLeft> entries, JsonObject? file)
    {
        var left = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (OverlayLeft entry in entries)
        {
            string place = entry.Place.Replace("theme.knobs.", "theme.knob.").Replace("theme.colours.", "theme.override.");
            if (place == "theme.family") place = "theme.theme";
            int at = place.IndexOf('[');
            if (at > 0)
            {
                if (file?[place[..at]] is not JsonArray list || !int.TryParse(place[(at + 1)..^1], NumberStyles.None, CultureInfo.InvariantCulture, out int number) || number >= list.Count) continue;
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
        foreach (var (id, saved) in SavedHere())
            all["layouts." + id] = LayoutText(id, window.Keeps!.Name(saved)!, Stored(probe, saved == window.Layout ? window.Model.Store() : window.Keeps.Working(saved) ?? window.Keeps.Stored(saved)!));
        IReadOnlyDictionary<string, string> tools = Here().ToolKeys;
        foreach (var (place, row) in KeyEntries(window.Keys))
            // The session's router runs a tool's key: this window lets go of it, and the file has its row.
            all[place] = tools.ContainsKey(place["keymap.".Length..]) && (_aside.GetValueOrDefault(place) ?? file.GetValueOrDefault(place)) is { } tool ? tool : row;
        // What the earlier session's host left out stands as the file has it, until the open one has said what it leaves out.
        if (_told != _session) foreach (string place in LeftOut(_laid!.Left, _known).Keys) if (!_aside.ContainsKey(place) && file.TryGetValue(place, out string? own)) all.TryAdd(place, own);
        // A tool stands as the file has it, unless the host left it out: this window changes none.
        IReadOnlyDictionary<string, string> left = LeftOut();
        foreach (var (place, tool) in file.Where(entry => entry.Key.StartsWith("tools.", StringComparison.Ordinal) && !left.ContainsKey(entry.Key))) all[place] = tool;
        foreach (string place in _aside.Keys.Where(place => place.StartsWith("tools.", StringComparison.Ordinal))) if (_aside[place] is { } own) all[place] = own; else all.Remove(place);
        return all;
    }

    // The layouts that were saved under a name in this window and are not among the file's, by the ids that they would get there.
    private IReadOnlyDictionary<string, string> SavedHere()
    {
        var all = new Dictionary<string, string>(StringComparer.Ordinal);
        if (_window!.Keeps is not { } keeps || keeps.Alone(_window.Layouts) is not { Count: > 0 } alone) return all;
        SortedDictionary<string, string> file = Entries(_known);
        foreach (string saved in alone)
            all[LayoutKeeps.FileId(keeps.Name(saved)!, id => all.ContainsKey(id) || _window.Layouts.Stored.ContainsKey(id) || _shippedLayouts!.Stored.ContainsKey(id) || file.ContainsKey("layouts." + id))] = saved;
        return all;
    }

    // A layout that was saved here and is in the file by now has two ids. The steps of the layout history name it by the first,
    // which they had before it was kept; the window shows the file's.
    private string InSteps(string layout) => _window?.Keeps?.SavedAs(layout, _window.Layouts) ?? layout;
    private string InWindow(string layout) => _window?.Keeps?.Filed(layout, _window.Layouts) ?? layout;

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
        return probe.Arranged();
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
        foreach (string tool in Here().ToolKeys.Keys.Where(key => !keys.Bindings.Any(own => own.Context + "." + own.Key == key))) all.TryAdd("keymap." + tool, "null");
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

    // Whether the file has the session's last change whole, and all of it is in use.
    private bool Holds()
    {
        if (_change is not { From: { } from, To: { } to } || _file == null) return false;
        SortedDictionary<string, string> was = Entries(from), goal = Entries(to), file = Entries(_file); IReadOnlyDictionary<string, string> left = LeftOut();
        return was.Keys.Union(goal.Keys).Where(place => was.GetValueOrDefault(place) != goal.GetValueOrDefault(place)).All(place => file.GetValueOrDefault(place) == goal.GetValueOrDefault(place) && !left.ContainsKey(place));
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
    // `done` is the window's part of it, with what the host says of the write: the file has it, so the window does too, whatever
    // session is open by then. `stops` gets what the host would leave out of the file, by the places; where it says so, nothing
    // is written.
    private (OverlayLaid? Laid, string? Why) Write(JsonObject to, Action<string?> done, Func<IReadOnlyDictionary<string, string>, bool>? stops = null)
    {
        // The host holds one preview, so the one that this window showed is over.
        if (_window!.Previews is { Overlay: not null } held) held.Dismiss();
        ulong number = 0;
        string asked = new JsonObject { ["base"] = _base, ["to"] = to.DeepClone() }.ToJsonString();
        if (!Ask(() => _host!.Preview(asked, out number) == Ok)) return (null, Plain(_host!.LastError()));
        if (stops != null && Read(LeftIn, out _) is { } left && stops(LeftOut(left, to))) return (null, null);
        OverlayOutcome outcome = Ask(() => Outcome(_host!.Commit(number)), told =>
        {
            if (told.Laid is not { } laid) return;
            LogNew(laid);
            (InForce, _written, _marks[_mark].Digest) = (laid, laid.Digest, laid.Digest);
            (_file, _known) = (to, to);
            done(told.Message);
        });
        return (outcome.Laid, outcome.Message);
    }

    // The keys and the layouts after a write by hand. The appearance stands as it is: what was written stood already, or the
    // step that goes with the write changes it.
    private void TakeWritten() { OverlayLaid here = Here(); _window!.TakeKeys(here.Keys); _window.TakeLayouts(here.Layouts, null); }

    // The same with nothing moving: the step in force is put back over it.
    private void StandOver()
    {
        LayoutTracker tracker = _window!.Tracker;
        _taking = TakeWritten;
        try { tracker.Restore(tracker.Layout.Steps[tracker.Layout.Cursor]); } finally { _taking = null; }
    }

    // What a change by hand waits for before the file is written: the keys on their way, and the file as it is now.
    private string? Ready()
    {
        Settle();
        Follow(null, again: false);
        _window!.Tracker.Record();
        if (_crossing is { Job: { } job } && !Runs(job)) _crossing = null;
        return _file == null ? UnreadableLine : _crossing is { } crossing ? StillRuns(crossing) : Waiting is { } waits ? WaitingLine(waits, null) : null;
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
        SortedDictionary<string, string> live = Live(), file = Entries(_file); OwnWrite[] writes = Array.Empty<OwnWrite>(); OverlayLaid? laid; string? why;
        IReadOnlyList<OverlayLeft> before = InForce!.Left; IReadOnlyDictionary<string, string> saved = SavedHere();
        // A change with an entry that the host would leave out is not written at all, and the others go without it.
        var cannot = new List<OwnChange>(); string? stays = null;
        bool Stops(IReadOnlyDictionary<string, string> left)
        {
            OwnChange[] no = asked.Where(change => change.Covers.Any(left.ContainsKey)).ToArray();
            foreach (string at in no.SelectMany(change => change.Covers).Where(at => left.ContainsKey(at) && live.ContainsKey(at))) { _refused[at] = (live[at], left[at]); stays ??= left[at]; }
            cannot.AddRange(no); asked = asked.Except(no).ToArray();
            return no.Length > 0;
        }
        string? Missed() => cannot.Count == 0 ? null : OwnChanges.NotKeptLine(cannot, stays);
        void Goes(string? said)
        {
            // The undo of the step that made a change takes back what was written of it.
            foreach (var (id, layout) in saved) if (writes.Any(write => write.Place == "layouts." + id)) _window!.Keeps!.KeptAs(layout, id);
            foreach (OwnWrite write in writes) _aside.Remove(write.Place);
            StandOver();
            foreach (OwnWrite write in writes) if (Maker(write) is { } step) _writes.GetOrCreateValue(step).Add(write);
            OverlayLeft[] left = _laid!.Left.Except(before).ToArray(); string? lost = Missed();
            _did = (said ?? OwnChanges.KeptLine(asked) + (left.Length == 0 ? "" : "; " + LeftWords(left)) + (lost == null ? "" : "; " + lost), said != null || lost != null || left.Length > 0);
        }
        do
        {
            var to = (JsonObject)_file!.DeepClone();
            writes = asked.SelectMany(change => change.Covers).Select(at => new OwnWrite(at, file.GetValueOrDefault(at), live.GetValueOrDefault(at), Put(to, at, live.GetValueOrDefault(at)))).ToArray();
            (laid, why) = Write(to, Goes, Stops);
        }
        while (laid == null && why == null && asked.Length > 0);
        Follow(null, again: false);
        if (laid == null) return why ?? Missed();
        _window!.Say(_did!.Value.Line, _did.Value.Warns);
        return null;
    }

    // The step of the window's layout history that brought a value: it has it, each later one has it or says nothing of it, and
    // the one before it has another. Null when no step is shown to have brought it: then an undo leaves the file alone, and
    // Put back is the way out.
    private LayoutStep? Maker(OwnWrite write)
    {
        LayoutHistory layout = _window!.Tracker.Layout; FrameModel probe = LayoutPreviews.CopyOf(_window.Model); string[] at = write.Place.Split('.', 3);
        // Null: the step says nothing of that place, as of a layout that it does not show, or of the key set in a window that
        // has none in its steps (KeySets.LayoutPart).
        bool? Has(LayoutStep step)
        {
            string[] parts = step.State.Split(LayoutTracker.Cut);
            return at[0] switch
            {
                "theme" => LookEntries(parts[0]).GetValueOrDefault(write.Place) == write.Now,
                "layouts" => InWindow(parts[1]) != at[1] || !_window.Layouts.Names.ContainsKey(at[1]) ? null : LayoutEntry(probe, at[1], parts[2]) == write.Now,
                "keymap" => parts[4].Length == 0 ? null : parts[4] == _window.KeySet,
                _ => null,
            };
        }
        for (int i = layout.Cursor; i > 0; i--)
        {
            bool? has = Has(layout.Steps[i]);
            if (has == false) return null;
            if (has == true && Has(layout.Steps[i - 1]) == false) return layout.Steps[i];
        }
        return null;
    }

    private string? PutBack(string? place)
    {
        string? late = Ready();
        if (Own().FirstOrDefault(one => one.Place == place) is not { } change) return OwnChanges.NoChange + " at " + place;
        IOverlayWindow window = _window!; SortedDictionary<string, string> file = Entries(_known);
        var writes = new List<OwnWrite>(); OwnWrite? aside = Aside(change);
        void Goes(bool written, string? said)
        {
            if (aside != null) writes.Add(aside);
            foreach (string at in change.Covers.Where(_aside.ContainsKey)) writes.Add(new OwnWrite(at, _aside[at], null, -1, Aside: true));
            window.Tracker.Run(OwnChanges.StepName(change), () =>
            {
                _own = ++_backs;
                if (TakesAside(writes, back: false) || written) TakeWritten();
                aside?.Forth!();
                if (!change.Place.StartsWith("theme.", StringComparison.Ordinal)) return;
                string look = window.Look.Store(), shipped = LookOver(look, _shippedLook, change.Covers.ToDictionary(at => at["theme.".Length..], _ => "", StringComparer.Ordinal), new Dictionary<string, string>());
                if (look != shipped) window.TakeLook(shipped);
            });
            _writes.GetOrCreateValue(window.Tracker.Layout.Steps[window.Tracker.Layout.Cursor]).AddRange(writes);
            _did = (said ?? OwnChanges.BackLine(change), said != null);
        }
        if (change.Covers.Any(file.ContainsKey))
        {
            if (late != null) return late;
            var to = (JsonObject)_file!.DeepClone();
            foreach (string at in change.Covers.Where(file.ContainsKey)) writes.Add(new OwnWrite(at, file[at], null, Put(to, at, null)));
            if (Write(to, said => Goes(true, said)) is { Laid: null, Why: var why }) { Follow(null, again: false); return why; }
        }
        else Goes(false, null);
        Follow(null, again: false);
        window.Say(_did!.Value.Line, _did.Value.Warns);
        return null;
    }

    // Apply of a change from the list of the modules. No session has a step of it, so it is a write by hand: a step of the window's own, whose
    // undo writes the modules back (Walk).
    private string? ApplyModules(LayoutPreview preview, ulong number)
    {
        if ((Ready() ?? _window!.Previews!.ApplyReason(preview.Id)) is { } late) return late;
        LayoutTracker tracker = _window!.Tracker; SortedDictionary<string, string> was = Entries(_file); LayoutStep? step = null;
        OverlayOutcome outcome = Ask(() => Outcome(_host!.Commit(number)), told =>
        {
            if (told.Laid is not { } laid) return;
            LogNew(laid);
            (InForce, _written, _marks[_mark].Digest) = (laid, laid.Digest, laid.Digest);
            tracker.Run(LayoutPreviews.StepName(preview), () => { _own = ++_backs; TakeWritten(); });
            step = tracker.Layout.Steps[tracker.Layout.Cursor];
            _did = (told.Message ?? LayoutPreviews.AppliedLine(preview), told.Message != null);
        });
        _window.Previews!.Dismiss();
        // The file as the host has it now.
        Follow(null, again: false);
        if (step == null) return outcome.Message;
        SortedDictionary<string, string> now = Entries(_file);
        _writes.GetOrCreateValue(step).AddRange(was.Keys.Union(now.Keys).Where(at => at.StartsWith("tools.", StringComparison.Ordinal) && was.GetValueOrDefault(at) != now.GetValueOrDefault(at)).Select(at => new OwnWrite(at, was.GetValueOrDefault(at), now.GetValueOrDefault(at), -1)));
        _window.Say(_did!.Value.Line, _did.Value.Warns);
        return null;
    }

    // What was set aside goes, or comes back, with "Put back" and its undo. Whether there was any.
    private bool TakesAside(IEnumerable<OwnWrite> writes, bool back)
    {
        OwnWrite[] aside = writes.Where(write => write.Aside).ToArray();
        foreach (OwnWrite write in aside) if (back) _aside[write.Place] = write.Was; else _aside.Remove(write.Place);
        return aside.Length > 0;
    }

    // What "Put back" changes in this window that no step of the layout history says, with the way there and back: a layout that
    // was saved here, the edits of any other one, the key set in use.
    private OwnWrite? Aside(OwnChange change)
    {
        IOverlayWindow window = _window!;
        OwnWrite Both(Action back, Action forth) => new(change.Place, null, null, -1, back, forth);
        if (window.KeySet is { } keys && keys != KeySets.Default && window.KeySets.TryGetValue(keys, out Keymap? set) && KeyEntries(set).Any(entry => entry.Value != "null" && change.Covers.Contains(entry.Key)))
            return Both(() => window.UseKeySet(keys), () => window.UseKeySet(KeySets.Default));
        if (!change.Place.StartsWith("layouts.", StringComparison.Ordinal)) return null;
        string layout = change.Place["layouts.".Length..];
        if ((SavedHere().GetValueOrDefault(layout) ?? window.Keeps?.SavedAs(layout, window.Layouts)) is { } saved)
        {
            LayoutKeeps.SavedLayout? gone = null;
            return Both(() => { if (gone != null) window.Keeps!.Give(gone); }, () =>
            {
                if (window.Layout == saved) window.TakeLayouts(window.Layouts, window.Layouts.Order[0]);
                gone = window.Keeps!.Drop(saved);
            });
        }
        string? working = layout == window.Layout ? null : window.Keeps?.Working(layout);
        return Both(() => { if (working != null) window.Keeps!.Keep(layout, working, ""); }, () => { if (window.Layouts.Stored.ContainsKey(layout)) window.ResetLayout(layout); });
    }

    // ----- a dragged layout as one line of the console -----

    /// <summary>The argument of <c>work.layout.set</c> that has a whole arrangement, and the preview that it makes.</summary>
    public const string LineArgument = "arrange:", LineId = "layout.line", LineName = "Layout line";

    /// <summary>A pane or a divider was dragged: the console gets the call that makes the whole layout again. Its quotes are
    /// single ones, so that the line can be read; the call takes both.</summary>
    public void Dragged()
    {
        if (_window is not { Previews: not null } window) return;
        string arrangement = window.Model.Plain();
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
        OverlayLaid? laid = null; bool written = asked != null && writes.Any(write => !write.Aside && write.Was != write.Now);
        // What changes among the places that were set aside: it goes with the step, and the step goes with the file.
        var over = new Dictionary<string, string?>(StringComparer.Ordinal);
        void Goes()
        {
            foreach (var (place, value) in over) _aside[place] = value;
            _taking = () =>
            {
                if (TakesAside(writes, back) || over.Count > 0 || laid != null) TakeWritten();
                foreach (OwnWrite write in writes) (back ? write.Back : write.Forth)?.Invoke();
            };
            try { tracker.Execute(RollRow, to.ToString(CultureInfo.InvariantCulture)); } finally { _taking = null; }
        }
        string? why = !written ? null : _file == null ? UnreadableLine : _crossing is { } crossing ? StillRuns(crossing) : null;
        if (written && why == null)
        {
            SortedDictionary<string, string> file = Entries(_file); var next = (JsonObject)_file!.DeepClone(); bool other = false;
            foreach (OwnWrite write in writes.Where(write => !write.Aside))
            {
                (string? has, string? gets) = back ? (write.Now, write.Was) : (write.Was, write.Now);
                if (has == gets) continue;
                // The file's own entry goes first, whatever lies over it: that has a write of its own, or stays.
                if (file.GetValueOrDefault(write.Place) != has)
                {
                    if ((over.TryGetValue(write.Place, out string? held) || _aside.TryGetValue(write.Place, out held)) && held == has) over[write.Place] = gets;
                    continue;
                }
                Put(next, write.Place, gets, write.At); other = true;
                if (gets == null) file.Remove(write.Place); else file[write.Place] = gets;
            }
            if (other) (laid, why) = Write(next, _ => { laid = InForce; Goes(); });
        }
        // Nothing to write, or a write that was refused: the window's step goes alone.
        if (laid == null) Goes();
        if (laid != null || why != null || over.Count > 0) Follow(null, again: false);
        return why;
    }
}
