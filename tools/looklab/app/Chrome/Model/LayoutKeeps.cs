using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Magic600.Chrome;

// ADR-D03 C19 (ADR-D03.4, .5; D03-F-11): what a layout keeps.
// - Each layout keeps its own working arrangement for the session: leaving a layout keeps the arrangement it had, and
//   coming back shows it again. Nothing here is written anywhere by an edit.
// - Only "Save as" writes the user's store: a named layout, which the frame then shows as a layout of its own.
// - Only "Reset" lets a working arrangement go, so the layout shows its own arrangement again.
// - "Load the session's layout" is on by default: the first time a layout opens, the arrangement the session holds
//   for it takes effect, once, and the frame says so in one notice.
// The frame carries these rules out (ChromeFrame.SelectWorkspace, ResetWorkspace, SaveWorkspace) for a host that
// gives it a LayoutKeeps; without one a layout is its preset each time it is selected, as it always was. The session's
// per-layout state and the user's store are the session store's in the product (K2); here they live in memory.
public sealed class LayoutKeeps
{
    public const string UserPrefix = "user:", Format = "magic600-layouts";
    public const int NameLength = 24;
    // The record write's arguments (workspace.set): "save:<name>" is Save as, "session:on" or "session:off" the switch.
    public const string SaveRow = "workspace.set", SaveArgument = "save:", SessionArgument = "session:";
    public const string ExportRow = "file.layout.export", CheckRow = "file.layout.check";
    // ADR-D03 A20 (CR-D03-25): the row that loads a layout file, and the name of its layout-history step.
    public const string ApplyRow = "file.layout.apply", ApplyStep = "Layout file";
    public const string Switch = "Load the session's layout";
    public const string NoName = "give the layout a name", NoPath = "give a file name", NothingSaved = "no layout is saved; Save as writes one";
    public const string SwitchWords = "it takes session:on or session:off";

    // A saved layout's name is one name in any case, so a layout's id is too: "user:Blocks" saved over as "blocks" is
    // the same layout, with the same working arrangement. No two presets' ids differ by case alone.
    private readonly Dictionary<string, string> working = new(StringComparer.OrdinalIgnoreCase);
    // Those of them that differ from the layout's own by the window's panes alone: they come back so, and nobody rearranged them.
    private readonly HashSet<string> untouched = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, string> session = new(StringComparer.OrdinalIgnoreCase);
    private readonly HashSet<string> opened = new(StringComparer.OrdinalIgnoreCase);
    private readonly List<string> names = new();
    private readonly Dictionary<string, string> saved = new(StringComparer.OrdinalIgnoreCase);

    // The switch, the user's store or the session's layouts changed: the frame draws its bar again.
    public event Action? Changed;
    public bool LoadSession { get; private set; } = true;
    // How often the user's store was written: Save as counts here, and each layout a loaded file wrote.
    public int Writes { get; private set; }

    // ----- the session: one working arrangement per layout -----

    public string? Working(string id) => working.TryGetValue(id, out string? kept) ? kept : null;

    public void LeaveSolve() { working.Clear(); untouched.Clear(); opened.Clear(); Safe.Raise(Left); }
    // A solve was left: what the window's own parts remember of its layouts goes as well.
    public event Action? Left;

    // Leaving a layout: the arrangement it had is kept when it is not the layout's own.
    public void Keep(string id, string arrangement, string own)
    {
        opened.Add(id);
        if (arrangement == own) working.Remove(id); else working[id] = arrangement;
        if (arrangement != own && FrameModel.ArrangedIn(arrangement) == own) untouched.Add(id); else untouched.Remove(id);
    }

    // Reset: the working arrangement goes, and the session's layout does not come back in its place.
    public void Forget(string id) { working.Remove(id); opened.Add(id); }

    // Selecting a layout: the frame leaves `from` (null while it stands in none) with its arrangement kept, and shows
    // `to`: the layout's own arrangement, then the one it kept, or the session's the first time. `baseline` is the
    // layout's own arrangement as this frame stores it, which "rearranged" is measured against; `said` is the one
    // notice of a session's layout. A layout whose own arrangement is refused is not entered, and nothing changes.
    public bool Enter(FrameModel model, string? from, string fromOwn, string to, string name, string own, out string baseline, out string? said)
    {
        baseline = fromOwn; said = null;
        string before = model.Store();
        if (!model.Apply(own)) return false;
        if (from != null) Keep(from, before, fromOwn);
        baseline = model.Arranged();
        // An arrangement that was kept is not the layout's own, so it lays none (FrameModel.Apply).
        if (Working(to) is { } kept) model.Apply(kept, false);
        else if (TakeSession(to) is { } held)
        {
            if (model.Apply(held, false)) said = SessionNotice(name);
            else { said = Refused(name + ": the session's layout", model.Refusal ?? "it cannot be read"); model.Apply(own); }
        }
        return true;
    }

    // Reset: the layout shows its own arrangement again; `model` is the frame's when the layout is the one in use.
    public bool Reset(FrameModel? model, string id, string own) { Forget(id); return model == null || model.Apply(own); }

    // Save as: the arrangement in force is written under the name, and the layout the frame leaves keeps its edits.
    public string SaveAs(FrameModel model, string from, string fromOwn, string name)
    {
        Keep(from, model.Store(), fromOwn);
        model.Take();
        return Save(name, model.Store());
    }

    // ----- the session's layout (ADR-D03.5) -----

    public bool HasSession => session.Count > 0;
    public IEnumerable<string> SessionLayouts => session.Keys;

    // The arrangement the session holds for a layout. One that fails the check is refused whole: nothing is held.
    public string? SetSession(string id, string arrangement)
    {
        if (ArrangementReason(arrangement) is { } reason) return reason;
        session[id] = arrangement; opened.Remove(id);
        Safe.Raise(Changed);
        return null;
    }

    // The first time a layout opens: the session's arrangement for it, with the switch on. It is given once.
    public string? TakeSession(string id)
    {
        if (!opened.Add(id) || !LoadSession) return null;
        return session.TryGetValue(id, out string? held) ? held : null;
    }

    public string? SwitchReason(string? argument) => SwitchOf(argument) switch
    {
        null => SwitchWords,
        { } on when on == LoadSession => Switch + " is " + (on ? "on" : "off") + " already",
        _ => null,
    };

    public static bool? SwitchOf(string? argument) => argument switch { SessionArgument + "on" => true, SessionArgument + "off" => false, _ => null };

    public string SetLoadSession(bool on)
    {
        LoadSession = on;
        Safe.Raise(Changed);
        return Switch + ": " + (on ? "on; a layout first opens as the session left it" : "off; a layout opens at its own arrangement");
    }

    public static string SessionNotice(string layout) => layout + ": the session's layout is loaded; Reset restores the layout's own";

    // ----- the user's store: only Save as writes it (ADR-D03.4) -----

    public IReadOnlyList<string> Saved => names.Select(name => UserPrefix + name).ToArray();
    public string? Stored(string id) => NameOf(id) is { } name && saved.TryGetValue(name, out string? stored) ? stored : null;
    public string? Name(string id) => NameOf(id) is { } name && saved.ContainsKey(name) ? names.First(n => string.Equals(n, name, StringComparison.OrdinalIgnoreCase)) : null;
    private static string? NameOf(string id) => id.StartsWith(UserPrefix, StringComparison.Ordinal) ? id.Substring(UserPrefix.Length) : null;

    public static string? SaveName(string? argument) =>
        argument != null && argument.StartsWith(SaveArgument, StringComparison.Ordinal) ? argument.Substring(SaveArgument.Length).Trim() : null;

    // The names and the ids of a frame's own set of layouts, which no saved layout takes: the presets', and those of the layouts
    // that the solver's file has beside them.
    public sealed class TakenNames(WorkspaceSet presets, WorkspaceSet layouts) : IEnumerable<string>
    {
        private static IEnumerable<string> Of(WorkspaceSet set) => set.Order.Concat(set.Names.Values);
        public bool IsPreset(string name) => Of(presets).Contains(name, StringComparer.OrdinalIgnoreCase);
        public IEnumerator<string> GetEnumerator() => Of(layouts).GetEnumerator();
        System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => GetEnumerator();
    }

    // Why a name cannot be saved under, or null. A preset keeps its name: a saved layout never stands in for one.
    public static string? NameReason(string? name, IEnumerable<string> presets)
    {
        name = name?.Trim();
        if (string.IsNullOrEmpty(name)) return NoName;
        if (name.Length > NameLength) return "a layout's name has at most " + NameLength + " characters";
        if (!name.All(c => char.IsLetterOrDigit(c) || c is ' ' or '-' or '_')) return "a layout's name takes letters, digits, spaces, hyphens and underscores";
        if (presets.Any(preset => string.Equals(preset, name, StringComparison.OrdinalIgnoreCase)))
        {
            if (presets is TakenNames taken && !taken.IsPreset(name)) return "the name " + name + " is saved already; choose another";
            return name + " is a preset's name; a saved layout takes another";
        }
        return null;
    }

    // Save as: writes the named layout and gives its id. A name that is saved already is written over.
    public string Save(string name, string arrangement)
    {
        name = name.Trim();
        int at = names.FindIndex(n => string.Equals(n, name, StringComparison.OrdinalIgnoreCase));
        if (at >= 0) names[at] = name; else names.Add(name);
        saved[name] = arrangement; Writes++;
        string id = UserPrefix + name;
        working.Remove(id); opened.Add(id);
        Safe.Raise(Changed);
        return id;
    }

    public static string SavedLine(string name, bool over) => (over ? "Saved over the layout " : "Saved as the layout ") + name;
    public bool IsSaved(string name) => saved.ContainsKey(name.Trim());

    // ----- K2 C2: a saved layout in the solver's file -----

    // The saved layouts that were written to the solver's file, each with its id there. While the file has it, such a layout is
    // one of the frame's own set and has its one tab there; when the file lets it go, it is a saved layout again.
    private readonly Dictionary<string, string> filed = new(StringComparer.OrdinalIgnoreCase);

    public void KeptAs(string id, string layout) { filed[id] = layout; Safe.Raise(Changed); }
    // The id under which `layouts` has a saved layout, or null; and the other way round.
    public string? Filed(string id, WorkspaceSet layouts) =>
        filed.TryGetValue(id, out string? layout) && layouts.Names.TryGetValue(layout, out string? name) && string.Equals(name, Name(id), StringComparison.OrdinalIgnoreCase) ? layout : null;
    public string? SavedAs(string layout, WorkspaceSet layouts) => Saved.FirstOrDefault(id => Filed(id, layouts) == layout);
    // The saved layouts that `layouts` does not have.
    public IReadOnlyList<string> Alone(WorkspaceSet layouts) => Saved.Where(id => Filed(id, layouts) == null).ToArray();

    // The id that the file would give a saved layout: the name in the letters that an id takes there (rust/c600-overlay/src/form.rs),
    // with a number where that one is taken.
    public static string FileId(string name, Func<string, bool> taken)
    {
        string id = new string(name.ToLowerInvariant().Replace(' ', '-').Where(c => char.IsAsciiLetterOrDigit(c) || c is '-' or '_').ToArray()).Trim('-');
        if (id.Length == 0) id = "layout";
        string free = id;
        for (int number = 2; taken(free); number++) free = id + "-" + number.ToString(System.Globalization.CultureInfo.InvariantCulture);
        return free;
    }

    // A saved layout with all that this window has of it, taken out, and put back at its place.
    public sealed record SavedLayout(string Name, int At, string Stored, string? Working);
    public SavedLayout? Drop(string id)
    {
        if (Name(id) is not { } name) return null;
        var gone = new SavedLayout(name, names.IndexOf(name), saved[name], Working(id));
        names.RemoveAt(gone.At); saved.Remove(name); working.Remove(id);
        Safe.Raise(Changed);
        return gone;
    }
    public void Give(SavedLayout layout)
    {
        names.Insert(Math.Min(layout.At, names.Count), layout.Name); saved[layout.Name] = layout.Stored;
        if (layout.Working != null) working[UserPrefix + layout.Name] = layout.Working;
        Safe.Raise(Changed);
    }

    // ----- the user's layouts as a file (CR-D03-8: file.layout.export and file.layout.check, as file.keymap.*) -----

    public string Export()
    {
        using var memory = new MemoryStream();
        using (var w = new Utf8JsonWriter(memory, new JsonWriterOptions { Indented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping }))
        {
            w.WriteStartObject(); w.WriteString("format", Format); w.WriteNumber("version", 1);
            w.WriteStartArray("layouts");
            foreach (string name in names)
            {
                w.WriteStartObject(); w.WriteString("name", name);
                w.WritePropertyName("arrangement"); using (JsonDocument d = JsonDocument.Parse(saved[name])) d.RootElement.WriteTo(w);
                w.WriteEndObject();
            }
            w.WriteEndArray(); w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(memory.ToArray()) + "\n";
    }

    public static string Count(int layouts) => layouts == 1 ? "1 layout" : layouts + " layouts";
    public string ExportLine(string path) => "Exported " + Count(names.Count) + " to " + path;

    // A layout file is checked whole: one layout that fails refuses the file, and the reason names it.
    public static (IReadOnlyList<(string Name, string Arrangement)> Layouts, string? Reason) Read(string text, IEnumerable<string> presets)
    {
        var layouts = new List<(string, string)>();
        try
        {
            using JsonDocument d = J.Parse(text);
            JsonElement root = J.Root(d, Format, "layouts");
            if (root.GetProperty("layouts").ValueKind != JsonValueKind.Array) throw J.Error("layouts", "expected a list");
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (JsonElement layout in root.GetProperty("layouts").EnumerateArray())
            {
                J.Keys(layout, "layout", "name", "arrangement");
                // The name as Save as takes it, trimmed, so two spellings that differ by outer spaces are one name
                // (the outside review's A-7: they passed the check as two and were written as one).
                string name = J.Text(layout, "name").Trim();
                if (NameReason(name, presets) is { } named) throw J.Error(name, named);
                if (!seen.Add(name)) throw J.Error(name, "repeated layout");
                string arrangement = layout.GetProperty("arrangement").GetRawText();
                if (ArrangementReason(arrangement) is { } reason) throw J.Error(name, reason);
                layouts.Add((name, arrangement));
            }
        }
        catch (Exception ex) when (ex is FormatException or JsonException or KeyNotFoundException) { return (Array.Empty<(string, string)>(), ex.Message); }
        return (layouts, null);
    }

    public static string CheckLine(string path, string text, IEnumerable<string> presets, out bool refused)
    {
        var (layouts, reason) = Read(text, presets);
        refused = reason != null;
        return reason == null ? path + ": " + Count(layouts.Count) + ", each a legal arrangement" : Refused(path, reason);
    }

    // ADR-D03 A20 (CR-D03-25): a layout file's layouts become saved layouts, each written as Save as writes one, in
    // the file's order; a name that is saved already is written over. The caller has read the file whole (Read),
    // so a file that fails its check writes nothing. The layouts' ids, in the file's order.
    public IReadOnlyList<string> Load(IReadOnlyList<(string Name, string Arrangement)> layouts) =>
        layouts.Select(layout => Save(layout.Name, layout.Arrangement)).ToArray();

    public static string NoLayouts(string path) => path + " holds no layout";
    public static string LoadedLine(string path, int layouts, int over, string shown) =>
        "Loaded " + Count(layouts) + " from " + path + (over == 0 ? "" : ", " + over + " saved over") + "; showing " + shown;

    public string? ExportReason(string? path) => names.Count == 0 ? NothingSaved : string.IsNullOrWhiteSpace(path) ? NoPath : null;
    public static string? CheckReason(string? path, bool exists) => string.IsNullOrWhiteSpace(path) ? NoPath : exists ? null : "no file is named " + path;

    // The reset row's argument ("layout:solve", or none for the layout in use) and why it would do nothing.
    public const string ResetWords = "it takes a layout, as layout:solve, or none for the layout in use";
    public string? ResetReason(string? argument, string inUse, bool rearranged, Func<string, bool> known, Func<string, string> name, Func<string, bool> preset, bool brought = false)
    {
        string? id = argument == null ? inUse : argument.StartsWith("layout:", StringComparison.Ordinal) && argument.Length > 7 ? argument.Substring(7) : null;
        if (id == null) return ResetWords;
        if (!known(id)) return "no layout is named " + id;
        if (id == inUse ? !rearranged && brought : Working(id) != null && untouched.Contains(id)) return name(id) + NothingOfYours;
        if (id == inUse ? !rearranged : Working(id) == null) return name(id) + " is " + (preset(id) ? "at its preset" : "as it was saved") + " already";
        return null;
    }
    // `brought`: the window's own panes stand in it, so it is not at its preset, and no Reset is owed for them.
    public const string NothingOfYours = " has no change of yours to reset";
    public static string? ResetLayout(string? argument) => argument != null && argument.StartsWith("layout:", StringComparison.Ordinal) ? argument.Substring(7) : null;

    // ----- sample data (ADR-D03 runs on sample data only) -----

    // The sample session left the Gallery layout with its views wider; and two layout files, one of them damaged.
    public const string SampleLayout = "gallery", SampleFile = "sample-layouts.json", DamagedFile = "damaged-layouts.json";

    public static string? SampleSession(WorkspaceSet presets)
    {
        if (!presets.Stored.TryGetValue(SampleLayout, out string? own) || JsonNode.Parse(own) is not JsonObject root || root["centre"] is not JsonObject centre || !centre.ContainsKey("ratio")) return null;
        centre["ratio"] = .4;
        return root.ToJsonString();
    }

    public static IReadOnlyDictionary<string, string> SampleFiles(WorkspaceSet presets)
    {
        string first = presets.Stored[presets.Order[0]];
        string File(params (string Name, string Arrangement)[] layouts) =>
            "{\"format\":\"" + Format + "\",\"version\":1,\"layouts\":[" + string.Join(",", layouts.Select(l => "{\"name\":\"" + l.Name + "\",\"arrangement\":" + l.Arrangement + "}")) + "]}\n";
        JsonObject tabbed = (JsonObject)JsonNode.Parse(first)!;
        tabbed["centre"] = new JsonObject { ["tabs"] = new JsonArray("pair", "editor"), ["active"] = 0 };
        string wide = SampleSession(presets) ?? first;
        return new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
        {
            [SampleFile] = File(("Wide views", wide), ("Plain", first)),
            [DamagedFile] = File(("Wide views", wide), ("Editor over views", tabbed.ToJsonString())),
        };
    }

    public static string Refused(string path, string reason) => path + " is refused whole: " + reason;

    // One validator on every route (ADR-D03.6): the frame's own, on a frame with a panel in each dock.
    public static string? ArrangementReason(string arrangement)
    {
        var probe = new FrameModel();
        foreach (DockSide side in probe.Docks.Keys) probe.AddDockPanel(side, "probe." + side);
        return !probe.Apply(arrangement) ? probe.Refusal : JsonNode.Parse(arrangement)!.AsObject().ContainsKey(FrameModel.ByHand) ? "the stored arrangement cannot be read: " + FrameModel.ByHand + ": unknown key" : null;
    }
}
