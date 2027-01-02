using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

public sealed record ChromeCommand(string Id, string Label, string Kind, IReadOnlyList<string> Contexts, string Help)
{
    // ADR-D03 A9: the row's arguments in the table's order, without the user-action token. A draft row lists none.
    public IReadOnlyList<CommandArgument> Arguments { get; init; } = Array.Empty<CommandArgument>();
}

// One argument of a command row, as the command table names it: its name and its kind ("PositionId", "A|B", "Text").
public sealed record CommandArgument(string Name, string Kind);

// One registry of commands (ADR-D01.17): the rows of the command table, and the radial menus, which are
// commands themselves. The palette, the keymap, the shortcut sheet and the radial menus are generated from it.
public sealed class CommandRegistry
{
    public static readonly IReadOnlyList<string> Kinds = Array.AsReadOnly(new[] { "app", "commit", "file", "query", "view", "workspace" });
    private readonly Dictionary<string, ChromeCommand> commands = new(StringComparer.Ordinal);
    private readonly List<string> order = new();
    public IReadOnlyDictionary<string, ChromeCommand> Commands => commands;
    public IReadOnlyList<string> Order => order;
    private readonly Dictionary<string, string> shipped = new(StringComparer.Ordinal);
    // A command's shipped search words, or null.
    public string? ShippedAlias(string id) => shipped.TryGetValue(id, out string? words) ? words : null;
    // A radial entry's tooltip: an entry with its own label (an argument's item, such as one workspace) shows that label,
    // which its button already draws; one without keeps the command's help.
    public string TipOf(RadialEntry entry) => entry.Label ?? commands[entry.Command].Help;
    // The acceptance run of 8 December 2026 (A14): a row's help showed the table's spec text ("H5: atomic workspace
    // edit ..."). The host's display words give such rows plain help, and a row added after they were read takes it too.
    private readonly Dictionary<string, string> helps = new(StringComparer.Ordinal);
    public RowFaces Faces { get; private set; } = RowFaces.Empty;

    public void Add(ChromeCommand command)
    {
        if (string.IsNullOrWhiteSpace(command.Id) || string.IsNullOrWhiteSpace(command.Label)) throw J.Error("command", "an id and a label required");
        if (!Kinds.Contains(command.Kind)) throw J.Error(command.Id, "unknown command kind");
        if (helps.TryGetValue(command.Id, out string? plain)) command = command with { Help = plain };
        if (!commands.TryAdd(command.Id, command)) throw J.Error(command.Id, "repeated command");
        order.Add(command.Id);
    }

    // A host's own display words for commands: {"labels": {id: label}}. Ids, kinds and contexts stay the table's.
    public void Relabel(string text)
    {
        using JsonDocument d = J.Parse(text);
        // Shipped aliases (owner, 26 November 2026: the Focus layer rows keep "piece filter" as a search word): a
        // query matches them as it matches the solver's own aliases, and they never reorder the rows. A row that the host
        // adds later has them too (K2RevealTheFinderFindsTheTurn holds that each names a row).
        if (d.RootElement.TryGetProperty("aliases", out JsonElement aliases))
            foreach (JsonProperty alias in aliases.EnumerateObject())
            {
                string words = alias.Value.GetString() ?? ""; if (string.IsNullOrWhiteSpace(words)) throw J.Error(alias.Name, "an empty alias");
                shipped[alias.Name] = words;
            }
        // Plain help, {"help": {id: words}}: a row the host has not added yet takes it when it is added (Add). The lock
        // rows' help says which lock kind they set (A9).
        if (d.RootElement.TryGetProperty("help", out JsonElement helpWords))
            foreach (JsonProperty help in helpWords.EnumerateObject())
            {
                string words = help.Value.GetString() ?? ""; if (string.IsNullOrWhiteSpace(words)) throw J.Error(help.Name, "empty help");
                helps[help.Name] = words;
                if (commands.TryGetValue(help.Name, out ChromeCommand? row)) commands[help.Name] = row with { Help = words };
            }
        foreach (JsonProperty label in d.RootElement.GetProperty("labels").EnumerateObject())
        {
            if (!commands.TryGetValue(label.Name, out ChromeCommand? command)) throw J.Error(label.Name, "a label for an unknown command");
            string words = label.Value.GetString() ?? ""; if (string.IsNullOrWhiteSpace(words)) throw J.Error(label.Name, "an empty label");
            commands[label.Name] = command with { Label = words };
        }
        if (d.RootElement.TryGetProperty("faces", out _)) Faces = RowFaces.Parse(text, this);
    }

    public static string Location(string id) => id.Contains('.') ? id.Substring(0, id.IndexOf('.')) : id;

    // Reads id, label, kind, contexts and note of every row of the command table.
    public static CommandRegistry FromTable(string text)
    {
        var registry = new CommandRegistry();
        registry.AddRows(text);
        return registry;
    }

    // Adds rows in the command table's form: {"commands": [{id, label, kind, contexts, note}]}. A host adds the
    // draft rows of its record this way until they join the table at its freeze; a repeated id is refused.
    public void AddRows(string text)
    {
        using JsonDocument d = J.Parse(text);
        if (!d.RootElement.TryGetProperty("commands", out JsonElement rows) || rows.ValueKind != JsonValueKind.Array) throw J.Error("commands", "a command list required");
        foreach (JsonElement row in rows.EnumerateArray())
        {
            string id = J.Text(row, "id");
            string help = row.TryGetProperty("note", out JsonElement note) && note.ValueKind == JsonValueKind.String ? note.GetString()! : "";
            var arguments = new List<CommandArgument>();
            if (row.TryGetProperty("arguments", out JsonElement listed) && listed.ValueKind == JsonValueKind.Object)
                foreach (JsonProperty argument in listed.EnumerateObject())
                    if (argument.Value.ValueKind == JsonValueKind.String && argument.Value.GetString() is { } kind && kind != CallLine.Token) arguments.Add(new CommandArgument(argument.Name, kind));
            Add(new ChromeCommand(id, J.Text(row, "label"), J.Text(row, "kind"), Array.AsReadOnly(J.Strings(row.GetProperty("contexts"), id)), help) { Arguments = arguments.AsReadOnly() });
        }
    }
}

public sealed record Binding(string Key, string Context, string Command, string? Argument, string? Label);
public sealed record RadialEntry(string Command, string? Argument, string? Label);
// Sectors (ADR-D03.47, .48): null for a plain ring; otherwise the size of each sector in turn, which together hold every
// entry. A menu in sectors is chosen by a path of two keys: the sector, then the entry in it.
public sealed record RadialMenu(string Id, string Label, IReadOnlyList<RadialEntry> Entries, IReadOnlyList<int>? Sectors = null)
{
    public bool InSectors => Sectors is { Count: > 0 } sizes && sizes.All(size => size > 0) && sizes.Sum() == Entries.Count;
}

// The default keymap (ADR-D01.19 to ADR-D01.21): single keys scoped by context, and the radial menus. A key is
// looked up in the chosen view's context first and then in the global one, so a view key and a command key
// never collide. User overrides are a second file of the same form, applied over the defaults.
public sealed class Keymap
{
    public const string Global = "global";

    // The contexts a key is resolved in, first to last (ADR-D01.19 as the owner's answer Q2.2 changes it): the host's, the chosen
    // view's, then the global context.
    public static IReadOnlyList<string> Chain(IEnumerable<string>? host, string? chosen)
    {
        var chain = new List<string>();
        if (host != null) chain.AddRange(host);
        if (chosen != null) chain.Add(chosen);
        chain.Add(Global);
        return chain;
    }

    public static readonly IReadOnlyList<string> Contexts = Array.AsReadOnly(new[] { Global, "global-view", "local-view", "editor", "preview" });
    public static readonly IReadOnlyList<string> Modifiers = Array.AsReadOnly(new[] { "Ctrl", "Alt", "Shift" });
    public IReadOnlyList<Binding> Bindings { get; }
    public IReadOnlyDictionary<string, RadialMenu> Radials { get; }

    private Keymap(List<Binding> bindings, SortedDictionary<string, RadialMenu> radials) { Bindings = bindings; Radials = radials; }

    // The same keys without the rows that a window cannot answer (K2, SampleRows): neither a key nor an entry of a radial
    // menu offers one. A menu with fewer than the two entries it needs goes with its keys.
    public Keymap Without(Func<string, bool> left) => Without((command, _) => left(command));
    // The same keys without those that show this layout.
    public Keymap WithoutLayout(string id) => Without((_, argument) => argument == LayoutArgument + id);
    private const string LayoutArgument = "layout:";

    private Keymap Without(Func<string, string?, bool> left)
    {
        var radials = new SortedDictionary<string, RadialMenu>(StringComparer.Ordinal);
        foreach (var (id, menu) in Radials)
            if (menu.Entries.Where(e => !left(e.Command, e.Argument)).ToArray() is { Length: >= 2 } kept) radials.Add(id, kept.Length == menu.Entries.Count ? menu : menu with { Entries = Array.AsReadOnly(kept) });
        return new Keymap(Bindings.Where(b => !left(b.Command, b.Argument) && (!Radials.ContainsKey(b.Command) || radials.ContainsKey(b.Command))).ToList(), radials);
    }

    public static string KeyName(bool ctrl, bool alt, bool shift, string key) =>
        (ctrl ? "Ctrl+" : "") + (alt ? "Alt+" : "") + (shift ? "Shift+" : "") + key;

    // K2 gap 26w: the host names a key by its place ("Ctrl+Shift+KeyR"). This is what stands on the cap, the other way round of
    // ShellChrome.PhysicalChord, for every place where the host's keys are shown.
    public static string CapName(string chord)
    {
        int at = chord.LastIndexOf('+') + 1; string key = chord[at..];
        return chord[..at] + (new[] { "Key", "Digit", "Arrow" }.FirstOrDefault(p => key.StartsWith(p, StringComparison.Ordinal) && key.Length > p.Length) is { } place ? key[place.Length..] : key);
    }

    // A chord's key without its modifiers: what KeyName was given as the key. A chord that ends in "+" has "+" itself
    // as its key.
    public static string KeyOf(string chord) => chord.EndsWith("+", StringComparison.Ordinal) ? "+" : chord[(chord.LastIndexOf('+') + 1)..];

    private static string CheckKey(string key)
    {
        string[] parts = key.Split('+');
        if (parts.Length == 0 || parts.Any(p => p.Length == 0) || parts.Take(parts.Length - 1).Any(p => !Modifiers.Contains(p)) || Modifiers.Contains(parts[^1]))
            throw J.Error(key, "expected modifiers Ctrl, Alt, Shift in that order and one key");
        if (KeyName(parts.Contains("Ctrl"), parts.Contains("Alt"), parts.Contains("Shift"), parts[^1]) != key) throw J.Error(key, "modifiers out of order or repeated");
        return key;
    }

    public static Keymap Load(string path, CommandRegistry registry, Keymap? defaults = null) => Parse(File.ReadAllText(path), registry, defaults);

    // With defaults given, the text is the user's override file: a binding replaces the default on the same key
    // and context, and a binding to the empty command removes it.
    public static Keymap Parse(string text, CommandRegistry registry, Keymap? defaults = null)
    {
        using JsonDocument d = J.Parse(text);
        // The default file may also carry ADR-D02's held seat entries, which SeatKeys reads; an override file has none.
        JsonElement root = defaults == null && d.RootElement.ValueKind == JsonValueKind.Object && d.RootElement.TryGetProperty(SeatKeys.Section, out _)
            ? J.Root(d, "magic600-design-keymap", "radials", "bindings", SeatKeys.Section)
            : J.Root(d, "magic600-design-keymap", "radials", "bindings");
        var radials = new SortedDictionary<string, RadialMenu>(StringComparer.Ordinal);
        if (defaults != null) foreach (var radial in defaults.Radials) radials.Add(radial.Key, radial.Value);
        foreach (JsonProperty p in J.Map(root.GetProperty("radials"), "radials"))
        {
            J.Keys(p.Value, p.Name, "label", "entries");
            var entries = new List<RadialEntry>();
            foreach (JsonElement e in p.Value.GetProperty("entries").EnumerateArray()) entries.Add(Entry(e, p.Name, registry));
            if (entries.Count is < 2 or > 8) throw J.Error(p.Name, "a radial menu holds two to eight entries");
            if (!p.Name.StartsWith("radial.", StringComparison.Ordinal)) throw J.Error(p.Name, "a radial menu id starts with radial.");
            var menu = new RadialMenu(p.Name, J.Text(p.Value, "label"), entries.AsReadOnly());
            // A radial menu is itself a command.
            if (!registry.Commands.ContainsKey(p.Name)) registry.Add(new ChromeCommand(p.Name, menu.Label, "view", new[] { "any" }, "Hold the key, move toward an entry and release."));
            radials[p.Name] = menu;
        }
        var bindings = defaults?.Bindings.ToList() ?? new List<Binding>();
        if (root.GetProperty("bindings").ValueKind != JsonValueKind.Array) throw J.Error("bindings", "expected a list");
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (JsonElement b in root.GetProperty("bindings").EnumerateArray())
        {
            string key = CheckKey(J.Text(b, "key")), context = J.Text(b, "context");
            if (!Contexts.Contains(context)) throw J.Error(key, "unknown context " + context);
            if (!seen.Add(context + " " + key)) throw J.Error(key, "bound twice in " + context);
            bindings.RemoveAll(x => x.Key == key && x.Context == context);
            if (defaults != null && b.TryGetProperty("command", out JsonElement none) && none.ValueKind == JsonValueKind.String && none.GetString() == "") continue;
            RadialEntry entry = Entry(b, key, registry, "key", "context");
            bindings.Add(new Binding(key, context, entry.Command, entry.Argument, entry.Label));
        }
        return new Keymap(bindings, radials);
    }

    private static RadialEntry Entry(JsonElement value, string owner, CommandRegistry registry, params string[] more)
    {
        if (value.ValueKind != JsonValueKind.Object) throw J.Error(owner, "expected an object");
        foreach (JsonProperty p in value.EnumerateObject())
            if (p.Name is not ("command" or "argument" or "label") && !more.Contains(p.Name)) throw J.Error(owner, "unknown key " + p.Name);
        string command = J.Text(value, "command");
        if (!registry.Commands.ContainsKey(command)) throw J.Error(owner, "unknown command " + command);
        string? argument = value.TryGetProperty("argument", out JsonElement a) ? J.String(a, owner) : null;
        string? label = value.TryGetProperty("label", out JsonElement l) ? J.String(l, owner) : null;
        if (argument != null && (label == null || argument.Contains('|') || argument.Contains('\n'))) throw J.Error(owner, "a binding with an argument needs a label, and the argument no | or line break");
        return new RadialEntry(command, argument, label);
    }

    // The first context of the chain that binds the key wins: the chosen view, then global.
    public Binding? Resolve(string key, IEnumerable<string> contexts)
    {
        foreach (string context in contexts)
            if (Bindings.FirstOrDefault(b => b.Key == key && b.Context == context) is { } hit) return hit;
        return null;
    }

    public string KeysFor(string command, string? argument) =>
        string.Join(", ", Bindings.Where(b => b.Command == command && b.Argument == argument).Select(b => b.Key).Distinct());

    // The same where these contexts have the keys: of the first that binds the row, and no key that runs another row there.
    public string KeysFor(string command, string? argument, IReadOnlyList<string> contexts) =>
        string.Join(", ", contexts.Select(context => Bindings.Where(b => b.Context == context && b.Command == command && b.Argument == argument && ReferenceEquals(Resolve(b.Key, contexts), b)).Select(b => b.Key).Distinct().ToArray())
            .FirstOrDefault(keys => keys.Length > 0) ?? Array.Empty<string>());
}

public sealed record PalettePrerequisite(string Reason, string ButtonLabel, string Command, string? Argument = null);

public sealed record FinderEntry(string Kind, string Label, string Detail, string Command, string? Argument, string? Help = null);

// What a search found: the entries that the list wants, and how many of a kind match where not all of them are given.
public sealed record FinderFound(IReadOnlyList<FinderEntry> Entries, IReadOnlyDictionary<string, int> Totals);

public sealed record PaletteRow(string Command, string? Argument, string Label, string Location, string Keys, string? Unavailable, string Help, bool Pinned)
{
    public string Id => Command + "|" + (Argument ?? "");
    // The solver's own second name for the row; a query matches it too.
    public string? Alias { get; init; }
    // The host's shipped search words for the row (command-labels.json's aliases); a query matches them too.
    public string? Shipped { get; init; }
    // ADR-D03.9 (A19): the row is a setting whose value differs from its default; the palette marks it.
    public bool Changed { get; init; }
    public string KindTag { get; init; } = "Command";
    public bool IsMore { get; init; }
    // A pin and an alias are for a row that the list has by itself; what a search found is found by its name again.
    public bool Keeps => !IsMore && KindTag is "Command" or SettingTag;
    public const string SettingTag = "Setting";
}

// The palette's rows (ADR-D01.18). A query only filters; the order comes from the solver's own pins, recency
// and frequency and from nothing else, and rows never used keep the registry's order.
// ADR-D03 A22 (ADR-D01.18; D03-L-08): what the palette is opened over: its kind, its reference, and the words that
// name it on the palette's selection line. A row is valid for a selection when the command table gives the row a
// required argument of a kind that takes the selection's kind (Takes). The table's own typed arguments decide it: no
// list of rows is kept here. The palette's own row (command.find) takes the object as an option, so it is not in its
// own list, and a draft row has no typed arguments, so it is in none; "Show all" lists both.
public sealed record PaletteSelection(string Kind, string Reference, string Name)
{
    public const string Piece = "piece", Orbit = "orbit", Macro = "macro", Block = "block";
    // The draft row of the palette's "Show all" switch (CR-D03-22): no key, since ADR-D01.18 names none.
    public const string ShowAllRow = "palette.show_all";
    public const string NotOver = "the palette is not open over a selection";
    public const string NotTaken = "it does not take the selection in this build";
    public static readonly IReadOnlyDictionary<string, IReadOnlyList<string>> Takes = new Dictionary<string, IReadOnlyList<string>>(StringComparer.Ordinal)
    {
        [Piece] = new[] { "PieceId", "CanonicalObjectRef" },
        [Orbit] = new[] { "OrbitId", "OrbitIds", "CanonicalObjectRef" },
        [Macro] = new[] { "MacroRevisionRef", "MacroRevisionRefs", "WordRef", "ResolvedDraftRef|WordRef" },
        [Block] = new[] { "BlockRef" },
    };
    public bool ValidFor(ChromeCommand row) =>
        Takes.TryGetValue(Kind, out IReadOnlyList<string>? kinds) && row.Arguments.Any(argument => kinds.Contains(argument.Kind, StringComparer.Ordinal));
    // How the host spells the selection as one row's argument, or null where the host's row cannot take it: the
    // sample's rows take one string each, and a Library macro is "macro:<name>" to operation.preview and its bare name
    // to macro.select. With no Spell the reference is every row's argument.
    public Func<string, string?>? Spell { get; init; }
    public string? Argument(string command) => Spell == null ? Reference : Spell(command);
}

// ADR-D03 A22: the sample's selections. An orbit of the rail is spelled as the rail spells it ("O12"), and a Library
// macro or block as operation.preview spells a record ("macro:<name>"). Each spells itself for the rows the sample
// carries out with it: the orbit for the orbit switch and the two orbit locks, the macro for its preview and its
// selection. A block is a selection that no sample row takes yet, and a built-in tool is none.
public static class SampleSelections
{
    public const string NoSelection = "it needs an orbit O##, or macro: and the name of a macro or a block of the Library";

    public static PaletteSelection Orbit(int orbit)
    {
        string name = OrbitAtlas.Name(orbit);
        return new PaletteSelection(PaletteSelection.Orbit, name, "orbit " + name)
        {
            // The acceptance run of 8 December 2026 (A11): view.residuals takes the orbit too, so it is not "not taken".
            Spell = command => command is "orbit.switch" or BlockKeys.OrbitSetRow or BlockKeys.OrbitUnlockRow or ResidualsView.Row ? name : null,
        };
    }

    public static PaletteSelection? Record(LibraryRecord? record) => record switch
    {
        { IsMacro: true } => new PaletteSelection(PaletteSelection.Macro, LibraryModel.PreviewRequest(record.Name), "macro " + record.Name)
        {
            Spell = command => command switch { "macro.select" => record.Name, "operation.preview" => LibraryModel.PreviewRequest(record.Name), _ => null },
        },
        { Kind: LibraryKind.Block } => new PaletteSelection(PaletteSelection.Block, LibraryModel.PreviewRequest(record.Name), "block " + record.Name) { Spell = _ => null },
        _ => null,
    };

    // The selection a reference names, or null: the finder's argument (command.find takes an object).
    public static PaletteSelection? Of(string? reference, LibraryModel library)
    {
        string text = (reference ?? "").Trim();
        if (text.Length > 1 && text[0] == 'O' && int.TryParse(text.AsSpan(1), NumberStyles.None, CultureInfo.InvariantCulture, out int orbit))
            return orbit < OrbitAtlas.Count ? Orbit(orbit) : null;
        if (!text.StartsWith(LibraryModel.PreviewArgument, StringComparison.Ordinal)) return null;
        string name = text[LibraryModel.PreviewArgument.Length..].Trim();
        return Record(library.Records.FirstOrDefault(r => string.Equals(r.Name, name, StringComparison.OrdinalIgnoreCase)));
    }
}

public sealed class PaletteModel
{
    private readonly CommandRegistry registry;
    private Keymap keymap;
    // The keymap in force; it changes when the solver binds a key or swaps the preset.
    public Keymap Keymap { get => keymap; set => keymap = value; }
    private readonly Func<string, string?, string?> unavailable;
    private readonly Dictionary<string, (int Count, long Last)> uses = new(StringComparer.Ordinal);
    private readonly SortedSet<string> pins = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> aliases = new(StringComparer.Ordinal);
    private long clock;
    /// <summary>Where the keys went when the list was opened, or null where the host does not say: each row then names its key of there.</summary>
    public IReadOnlyList<string>? From { get; set; }
    private string KeysOf(string command, string? argument) => From is { } from ? keymap.KeysFor(command, argument, from) : keymap.KeysFor(command, argument);

    public PaletteModel(CommandRegistry registry, Keymap keymap, Func<string, string?, string?> unavailable)
    {
        this.registry = registry; this.keymap = keymap; this.unavailable = unavailable;
    }

    // K2: a host leaves out of the list what it has nothing to answer with. A row that is typed whole still says so.
    public Func<PaletteRow, bool>? Leaves { get; set; }

    // K2 P4-02: why a row that the list shows cannot run now. The list keeps the reason of the moment in which it was made.
    public string? Why(PaletteRow row) => unavailable(row.Command, row.Argument);
    // Rows that commit get no solver-assigned key (overlay rule).
    public bool CanBind(string command) => !registry.Commands.TryGetValue(command, out ChromeCommand? c) || c.Kind != "commit";

    private PaletteRow Row(string command, string? argument, string? label)
    {
        ChromeCommand c = registry.Commands[command];
        string id = command + "|" + (argument ?? "");
        return new PaletteRow(command, argument, label ?? c.Label, CommandRegistry.Location(command), KeysOf(command, argument), unavailable(command, argument), c.Help, pins.Contains(id)) { Alias = aliases.TryGetValue(id, out string? alias) ? alias : null, Shipped = registry.ShippedAlias(command) };
    }

    // ADR-D03.9 (A19): where the host gives its settings, each is a row of the "Settings" group: settings.show with the
    // setting's id, under the setting's label and value. The group follows the commands; a pinned setting stays with
    // the pins. With none given, or where the host has no settings.show row, the list is as it was.
    public Func<IReadOnlyList<Setting>>? Settings { get; set; }

    private PaletteRow SettingRow(Setting setting)
    {
        string id = SettingsList.Row + "|" + setting.Id;
        return new PaletteRow(SettingsList.Row, setting.Id, setting.Line, SettingsList.Group + ": " + setting.Area, KeysOf(SettingsList.Row, setting.Id), unavailable(SettingsList.Row, setting.Id),
            setting.Help, pins.Contains(id)) { Alias = aliases.TryGetValue(id, out string? alias) ? alias : null, Shipped = setting.Words, Changed = setting.Differs, KindTag = "Setting" };
    }

    // ADR-D03 A22 (ADR-D01.18; D03-L-08): opened over a selection, the palette lists the rows valid for it, each with
    // the selection as its argument, so that a run acts on it. "Show all" lists every row again, as with no
    // selection. Typed mode names a row exactly and is never filtered. The order is the list's own (pins, recency,
    // frequency): the selection ranks nothing.
    public PaletteSelection? Selection { get; private set; }
    public bool ShowAll { get; private set; }
    public bool Filtering => Selection != null && !ShowAll;
    public void Over(PaletteSelection? selection) { Selection = selection; ShowAll = false; }
    public void SetShowAll(bool all) { ShowAll = Selection != null && all; }

    public IReadOnlyList<PaletteRow> Rows(string query) =>
        Selection is { } over && !ShowAll ? Ranked(registry.Order.Where(id => over.ValidFor(registry.Commands[id])).Select(id => RowOver(over, id)).ToList(), query) : All(query);

    // One row of the list for a selection: with the selection as its argument, or, where the host's row cannot take
    // it, with no argument and that reason, unless the row is unavailable for a reason of its own.
    private PaletteRow RowOver(PaletteSelection over, string command)
    {
        string? argument = over.Argument(command);
        PaletteRow row = Row(command, argument, null);
        return argument != null || row.Unavailable != null ? row : row with { Unavailable = PaletteSelection.NotTaken };
    }

    // Every row, whatever the palette is opened over.
    public IReadOnlyList<PaletteRow> All(string query)
    {
        var rows = new List<PaletteRow>(); var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (string id in registry.Order)
        {
            // K2 gap 26w: a row that needs one of a few words is a row for each of them, so that one press runs it.
            string[] words = Form(id)?.Choices ?? Array.Empty<string>();
            foreach (string word in words) { rows.Add(Row(id, word, $"{Label(id)}: {char.ToUpperInvariant(word[0])}{word[1..]}")); seen.Add(id + "|" + word); }
            if (words.Length == 0) { rows.Add(Row(id, null, null)); seen.Add(id + "|"); }
        }
        // A command bound with an argument is a row of its own, under the binding's label.
        foreach (RadialEntry e in keymap.Bindings.Select(b => new RadialEntry(b.Command, b.Argument, b.Label)).Concat(keymap.Radials.Values.SelectMany(r => r.Entries)))
            if (e.Argument != null && seen.Add(e.Command + "|" + e.Argument)) rows.Add(Row(e.Command, e.Argument, e.Label));
        // A setting already bound or in a radial menu is the same row; it takes the setting's label and value.
        if (registry.Commands.ContainsKey(SettingsList.Row) && Settings?.Invoke() is { } settings)
            foreach (Setting setting in settings)
            {
                int at = seen.Add(SettingsList.Row + "|" + setting.Id) ? -1 : rows.FindIndex(r => r.Command == SettingsList.Row && r.Argument == setting.Id);
                if (at < 0) rows.Add(SettingRow(setting)); else rows[at] = SettingRow(setting);
            }
        return Ranked(rows, query);
    }

    private IReadOnlyList<PaletteRow> Ranked(List<PaletteRow> rows, string query)
    {
        // The acceptance run of 8 December 2026 (A6): the query's words match the starts of the words of a row's label and
        // aliases, and its id only in id form; a query that is one row's whole label or id lists that row alone. The
        // match only filters (ADR-D01.18, ADR-D01.4 item 6): the order is the solver's own use, then the list's own.
        string[] terms = query.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (Leaves is { } leaves) rows.RemoveAll(row => leaves(row));
        return Exactly(rows, terms).Where(row => Matches(row, terms)).Select((row, index) => (row, index))
            .OrderByDescending(x => x.row.Pinned)
            .ThenBy(x => Settings != null && SettingsList.IsRow(x.row) ? 1 : 0)
            .ThenByDescending(x => uses.TryGetValue(x.row.Id, out var u) ? u.Last : 0)
            .ThenByDescending(x => uses.TryGetValue(x.row.Id, out var u) ? u.Count : 0)
            .ThenBy(x => x.index).Select(x => x.row).ToArray();
    }

    public void Used(PaletteRow row) { uses[row.Id] = ((uses.TryGetValue(row.Id, out var u) ? u.Count : 0) + 1, ++clock); }

    // The acceptance run of 8 December 2026 (A6): a query that is a row's whole label, or a row's whole id, lists those
    // rows alone, and an id its row without an argument where it has one. Any other query keeps every row for the match.
    private static List<PaletteRow> Exactly(List<PaletteRow> rows, string[] terms)
    {
        string whole = string.Join(' ', terms);
        if (whole.Length == 0) return rows;
        List<PaletteRow> exact = rows.Where(r => r.Command == whole
            || string.Equals(string.Join(' ', r.Label.Split(' ', StringSplitOptions.RemoveEmptyEntries)), whole, StringComparison.OrdinalIgnoreCase)).ToList();
        if (exact.Any(r => r.Command == whole && r.Argument == null)) exact.RemoveAll(r => r.Command == whole && r.Argument != null);
        return exact.Count > 0 ? exact : rows;
    }

    // The acceptance run of 8 December 2026 (A6): each word of the query starts a word of its own in the row's label, the
    // solver's alias or the shipped search words; a word in id form (it holds a dot) may instead be part of the row's id.
    // Before, any part of a label or an id matched, so "assign" found every row whose id held it.
    private static bool Matches(PaletteRow row, IEnumerable<string> terms)
    {
        var wanted = new List<string>();
        foreach (string term in terms)
            if (!(term.Contains('.') && row.Command.Contains(term, StringComparison.OrdinalIgnoreCase))) wanted.AddRange(Words(term));
        List<string> words = Words(row.Label); words.AddRange(Words(row.Alias)); words.AddRange(Words(row.Shipped));
        // The longest first: two words that both start a word of the row are one the other's start, so the longer one's
        // words are among the shorter one's, and taking them first never leaves a word without one that it could have had.
        var taken = new bool[words.Count];
        foreach (string want in wanted.OrderByDescending(w => w.Length))
        {
            int at = 0;
            while (at < words.Count && (taken[at] || !words[at].StartsWith(want, StringComparison.OrdinalIgnoreCase))) at++;
            if (at == words.Count) return false;
            taken[at] = true;
        }
        return true;
    }

    // The words of a text: its runs of letters and digits ("Set Target frame: Home" is Set, Target, frame and Home).
    private static List<string> Words(string? text)
    {
        var words = new List<string>();
        if (text == null) return words;
        int start = -1;
        for (int i = 0; i <= text.Length; i++)
        {
            if (i < text.Length && char.IsLetterOrDigit(text[i])) { if (start < 0) start = i; }
            else if (start >= 0) { words.Add(text.Substring(start, i - start)); start = -1; }
        }
        return words;
    }

    // ADR-D03 A4 (D03-L-08): what the session holds of the solver's own use, read only: the pinned rows and each used
    // row's count, by row id (command|argument). Ranking reads these and nothing else (ADR-D01.4, ADR-D01.18).
    public IReadOnlyCollection<string> Pins => pins;
    public IReadOnlyDictionary<string, int> UseCounts => uses.ToDictionary(u => u.Key, u => u.Value.Count, StringComparer.Ordinal);
    public void Pin(PaletteRow row, bool pinned) { if (pinned) pins.Add(row.Id); else pins.Remove(row.Id); }
    // An alias is one line of the solver's own words; an empty one takes it away. It never reorders the rows.
    public void Alias(PaletteRow row, string text)
    {
        string clean = text.Replace('|', ' ').Replace('\n', ' ').Replace('\r', ' ').Trim();
        if (clean.Length == 0) aliases.Remove(row.Id); else aliases[row.Id] = clean;
    }
    // Typed mode names a command and an argument of the solver's own: a row that is in no list.
    // K2, run 1 (F1): the row whose path is typed at its own line, from that opening of the palette until the next one or its end.
    public TypedPath? Asks { get; private set; }
    public void Ask(TypedPath? asks) => Asks = asks;
    public bool Waits(string line) => Asks?.Of(line) != null;
    // Enter on a line: null where it is not that row's own. Otherwise what its path does once the palette is closed, or why it stays.
    public (Action? Does, string? Why)? Enter(string line)
    {
        if (Asks is not { } asks || asks.Of(line) is not { } typed) return null;
        var (file, why) = asks.Read(typed);
        return file == null ? (null, $"{Label(asks.Command)}: {why}") : (() => asks.Take(file), null);
    }

    public PaletteRow? Typed(string command, string? argument) =>
        registry.Commands.ContainsKey(command) ? Row(command, argument, argument == null ? null : registry.Commands[command].Label + ": " + CallLine.Words(command, argument)) : null;

    // The acceptance run of 8 December 2026 (A1): the argument forms of the rows the host carries out, by command. A row
    // whose form is Needed and that has no argument never runs from the palette: Enter asks for its argument. With no
    // forms given the palette is as it was.
    public Func<string, ArgumentForm?>? Forms { get; set; }
    public ArgumentForm? Form(string command) => Forms?.Invoke(command);
    // K2 P0 (R5 of ADR-D03's acceptance): a row whose argument has only begun, a buffer's role with no position, lacks the
    // rest as one with no argument lacks it all.
    public bool Lacks(PaletteRow row) => Form(row.Command) is { Needed: true } form && form.Begun(row.Argument) != null;
    // The typed call that names a row which needs its argument and gives none, or only its first words
    // ("target.current.set();", "buffer.assign(\"B\");").
    public TypedCall? Lacking(string line) => CallLine.Read(line, registry) is { } call && Form(call.Command) is { Needed: true } form && form.Begun(call.Argument) != null ? call : null;
    // K2, run 1 (F23): whether the line is a call of a row, which runs also where nobody runs scripts.
    public bool Calls(string line) => CallLine.Read(line, registry) != null;
    // A command's own label, which its handler's refusal begins with ("Set Target: ...").
    public string Label(string command) => registry.Commands.TryGetValue(command, out ChromeCommand? row) ? row.Label : command;
    // Argument entry: typed mode with the row's id and the words of the argument it has, waiting for the rest.
    public static string Entry(string command, string? given = null) => "> " + command + " " + (given == null ? "" : given.Replace(CallLine.Join, ' ') + " ");
    // Whether the palette's query is taking the solver's own words (an alias, a path, or a command's name argument such as a macro's)
    // rather than plain command words: plain command search keeps the input method off.
    public static bool TakesOwnWords(string? text, bool aliasFor, bool waits)
    {
        if (aliasFor || waits) return true;
        string trimmed = (text ?? "").TrimStart();
        if (trimmed.StartsWith('=')) return true;
        if (trimmed.StartsWith('>')) trimmed = trimmed[1..].TrimStart();
        int split = trimmed.IndexOfAny(new[] { ' ', '(' });
        if (split <= 0) return false;
        string head = trimmed[..split], rest = trimmed[(split + 1)..];
        if (head.StartsWith("macro.", StringComparison.Ordinal) || head.StartsWith("recording.", StringComparison.Ordinal)) return true;
        if (head == "operation.preview") return rest.Contains(LibraryModel.PreviewArgument, StringComparison.OrdinalIgnoreCase);
        if (head is ResearchDesk.OpenRow or ResearchDesk.FilesRow or ResearchDesk.Import or "filter.save" or "filter.load" or "file.document.open" or "file.document.save_as" or "file.solve.record.export"
            || head.StartsWith("file.log.", StringComparison.Ordinal) || head.StartsWith("file.macro.", StringComparison.Ordinal)) return true;
        return head == "workspace.set" && rest.Contains("save:", StringComparison.OrdinalIgnoreCase);
    }
    // K2 P0 (R5): the first words of the row's argument that the text in the palette's field gives, or null: the row's own
    // ("B" of the B key's row), a typed call's, or the last words of a search that finds the row by its other words. A
    // text that is the row's whole label gives none.
    public string? Given(string text, PaletteRow row)
    {
        if (Form(row.Command) is not { } form) return null;
        string? Join(string? argument) => form.Begun(argument) is { Count: > 0 } have ? string.Join(CallLine.Join, have) : null;
        if (row.Argument != null) return Join(row.Argument);
        string line = AsTyped(text) ?? text;
        if (line.StartsWith('>')) return CallLine.Read(line, registry) is { } call && call.Command == row.Command ? Join(call.Argument) : null;
        string[] words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (string.Equals(string.Join(' ', words), string.Join(' ', row.Label.Split(' ', StringSplitOptions.RemoveEmptyEntries)), StringComparison.OrdinalIgnoreCase)) return null;
        for (int count = Math.Min(form.Kinds.Count, words.Length) - 1; count >= 1; count--)
            if (Join(string.Join(CallLine.Join, words[^count..])) is { } given && Matches(row, words[..^count])) return given;
        return null;
    }
    // K2 P0 (R5): what a row still needs, with one call of it in the console's own spelling (CallLine.Echo), so that a hint
    // and the echo of the call it names read alike.
    public string Needs(string command, string? given) => Form(command) is { } form ? $"{Label(command)}: it needs {form.Missing(given)}, {AsIn(command, given)}" : Label(command);
    public string AsIn(string command, string? given) => Form(command) is { } form ? "as in " + CallLine.Echo(command, form.ExampleFrom(given)) : "";

    // The acceptance run of 8 December 2026 (A1 b): a filter the search does not match, whose last words read as the
    // argument a row's form takes and whose other words find that row, lists the row with that argument, so that Enter
    // runs it, as "<row id> <argument>" does (fix 5): "Set Target p3415", "assign buffer B p3599", "locate pc1372". Where
    // the other words are a row's whole label, that row alone. Null with no forms, or where no row reads so.
    private IReadOnlyList<PaletteRow>? WithArgument(string text)
    {
        if (Forms == null) return null;
        string[] words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        IReadOnlyList<PaletteRow> every = All("");
        var found = new List<(PaletteRow Row, bool Whole)>();
        foreach (PaletteRow row in every)
        {
            if (row.Argument != null || Form(row.Command) is not { } form) continue;
            for (int count = Math.Min(form.Kinds.Count, words.Length - 1); count >= 1; count--)
            {
                string[] head = words[..^count];
                string?[] read = words[^count..].Select((word, i) => ArgumentReader.Read(form.Kinds[i], word)).ToArray();
                if (read.Any(word => word == null) || !Matches(row, head)) continue;
                string argument = string.Join(CallLine.Join, read);
                if ((every.FirstOrDefault(r => r.Command == row.Command && r.Argument == argument) ?? Typed(row.Command, argument)) is { } named)
                    found.Add((named, string.Equals(string.Join(' ', row.Label.Split(' ', StringSplitOptions.RemoveEmptyEntries)), string.Join(' ', head), StringComparison.OrdinalIgnoreCase)));
                break;
            }
        }
        if (found.Count == 0) return null;
        return (found.Any(f => f.Whole) ? found.Where(f => f.Whole) : found).Select(f => f.Row).ToArray();
    }

    // ADR-D03 fix 5: a filter whose first word is exactly a row id, with an argument after it and no search hit, reads as
    // typed mode, "> row argument", so the Local view's frozen hint (ADR-D02.12) works as written. A filter the search
    // matches, one without an argument, or one that starts with another word stays a search. Null when it stays.
    // ADR-D03 A9 (ADR-D03.52): the call form the program echoes, "row(\"argument\");", is typed mode whatever the search
    // finds, because no label or id holds a bracket; the line is read by CallLine, the one reader of a typed call.
    // K2 P0 (R5 of ADR-D03's acceptance): so is a row id with the first words of its argument ("buffer.assign B"): the
    // solver named the row, and no pinned, used or ranked row that the search also finds comes before it.
    public string? AsTyped(string text)
    {
        if (text.StartsWith('>') || CallLine.Read(text, registry) is not { } call) return null;
        bool begun = Form(call.Command)?.Begun(call.Argument) is { Count: > 0 };
        if (!CallLine.IsForm(text) && !begun && (call.Argument == null || Rows(text).Count > 0)) return null;
        if (call.Argument != null && RecordingCall.Is(call.Command)) return "> " + CallLine.Echo(call.Command, call.Argument);
        string plain = "> " + call.Command + (call.Argument == null ? "" : " " + call.Argument);
        return CallLine.Read(plain, registry) == call ? plain : "> " + CallLine.Echo(call.Command, call.Argument);
    }

    // The palette's list for the text in its field (ADR-D01.18): a search, or typed mode's rows.
    public IReadOnlyList<PaletteRow> Find(string text)
    {
        if (Waits(text) && Typed(Asks!.Command, null) is { } waits) return new[] { waits with { Unavailable = null } };
        text = AsTyped(text) ?? text;
        if (!text.StartsWith('>'))
        {
            // The acceptance run of 8 December 2026 (A1 b): where the search finds nothing, a filter that ends in the
            // argument of a row it names lists that row with its argument (WithArgument).
            IReadOnlyList<PaletteRow> found = Rows(text);
            if (found.Count == 0) found = WithArgument(text) ?? found;
            else
            {
                string[] words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                PaletteRow? begun = found.FirstOrDefault(r => r.Argument == null && Lacks(r) && Given(text, r) != null);
                PaletteRow? first = begun == null ? null : found.FirstOrDefault(r => r.Alias != null && r.Alias.Split(' ', StringSplitOptions.RemoveEmptyEntries).SequenceEqual(words, StringComparer.OrdinalIgnoreCase)) ?? begun;
                if (first != null && first != found[0]) found = found.Where(r => r != first).Prepend(first).ToArray();
            }
            return Finder == null || Filtering || string.IsNullOrWhiteSpace(text) ? found : Unified(text, found);
        }
        // Typed mode: "> command.id argument" names one row exactly. A call's several arguments reach the row joined.
        if (CallLine.Read(text, registry) is { } call)
        {
            PaletteRow[] exact = All("").Where(r => r.Command == call.Command && r.Argument == call.Argument).ToArray();
            if (exact.Length > 0) return exact;
            // A command with an argument of the solver's own is a row too: "> orbit.switch O05".
            if (call.Argument != null && Typed(call.Command, call.Argument) is { } own) return new[] { own };
        }
        // No whole id: typed mode lists the rows whose id begins with the typed word.
        string[] parts = text.Substring(1).Trim().Split(' ', 2, StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length == 0) return Array.Empty<PaletteRow>();
        return All("").Where(r => r.Command.StartsWith(parts[0], StringComparison.Ordinal) && r.Argument == null).ToArray();
    }

    private readonly Dictionary<string, int> expandedKinds = new(StringComparer.Ordinal);
    private string lastFinderQuery = "";
    private Dictionary<string, IReadOnlyList<string>> kept = new(StringComparer.Ordinal);
    public static readonly IReadOnlyList<string> KindOrder = Array.AsReadOnly(new[] { "Command", "Part", "Piece", "Place", "Cap", "Script", "Macro", "Help", "Setting" });
    public const int KindLimit = 4, KindStep = 100;
    public const string MoreCommand = "finder.more";
    public Func<PaletteRow, string?, PalettePrerequisite?>? Prerequisite { get; set; }
    // What is found for a text, given how many rows of a kind the list wants (Wanted).
    public Func<string, Func<string, int>, FinderFound>? Finder { get; set; }
    public Func<FormFieldSpec, string, IReadOnlyList<string>>? Complete { get; set; }

    public int Wanted(string kind) => expandedKinds.TryGetValue(kind, out int more) ? more : KindLimit;
    public void ExpandKind(string kind) => expandedKinds[kind] = Wanted(kind) + KindStep;
    public bool IsExpanded(string kind) => expandedKinds.ContainsKey(kind);
    public void ResetExpanded() { expandedKinds.Clear(); lastFinderQuery = ""; }

    // Where a row stands in a list that was made again: a run ranks it anew, so its number says nothing. A row that the list has no
    // more comes back first in it: what stands under a row stands under that row and no other.
    public static (IReadOnlyList<PaletteRow> Rows, int At) Standing(IReadOnlyList<PaletteRow> rows, PaletteRow row)
    {
        for (int i = 0; i < rows.Count; i++) if (rows[i].Id == row.Id) return (rows, i);
        return (rows.Prepend(row).ToArray(), 0);
    }

    // What was typed into the forms of this opening, by row: a form that went away without a run has it again when it comes back.
    public IReadOnlyDictionary<string, IReadOnlyList<string>> Kept => kept;
    public void Keep(PaletteForm form) => kept[form.Row.Id] = form.Values.ToArray();
    public void KeepAll(IReadOnlyDictionary<string, IReadOnlyList<string>> values) => kept = new(values, StringComparer.Ordinal);
    public void ForgetForms() => kept = new(StringComparer.Ordinal);

    private IReadOnlyList<PaletteRow> Unified(string query, IReadOnlyList<PaletteRow> commands)
    {
        if (!string.Equals(query, lastFinderQuery, StringComparison.Ordinal)) { expandedKinds.Clear(); lastFinderQuery = query; }
        var byKind = new Dictionary<string, List<PaletteRow>>(StringComparer.Ordinal);
        foreach (PaletteRow row in commands)
        {
            if (!byKind.TryGetValue(row.KindTag, out List<PaletteRow>? list)) byKind[row.KindTag] = list = new();
            list.Add(row);
        }
        FinderFound found = Finder!(query, Wanted);
        foreach (FinderEntry entry in found.Entries)
        {
            if (!registry.Commands.ContainsKey(entry.Command)) continue;
            if (!byKind.TryGetValue(entry.Kind, out List<PaletteRow>? list)) byKind[entry.Kind] = list = new();
            list.Add(new PaletteRow(entry.Command, entry.Argument, entry.Label, entry.Detail, KeysOf(entry.Command, entry.Argument), unavailable(entry.Command, entry.Argument), entry.Help ?? "", false) { KindTag = entry.Kind });
        }
        var result = new List<PaletteRow>();
        foreach (string kind in KindOrder)
        {
            if (!byKind.TryGetValue(kind, out List<PaletteRow>? group) || group.Count == 0) continue;
            int shown = Math.Min(group.Count, Wanted(kind)), rest = Math.Max(group.Count, found.Totals.GetValueOrDefault(kind)) - shown;
            result.AddRange(group.Take(shown));
            if (rest > 0) result.Add(new PaletteRow(MoreCommand, kind, FormattableString.Invariant($"More {KindPlural(kind)} ({rest:N0} more)"), kind, "", null, rest > KindStep ? $"Shows the next {KindStep}" : "Shows them all", false) { KindTag = kind, IsMore = true });
        }
        return result;
    }

    private static string KindPlural(string kind) => kind switch
    {
        "Command" => "commands", "Piece" => "pieces", "Place" => "places", "Cap" => "caps",
        "Script" => "scripts", "Macro" => "macros", "Help" => "help topics", "Setting" => "settings",
        _ => kind.ToLowerInvariant() + "s",
    };

    private static bool IsArgumentReason(string reason) =>
        !reason.Contains("not in this build", StringComparison.OrdinalIgnoreCase) &&
        (reason.StartsWith("it needs ", StringComparison.OrdinalIgnoreCase)
            || reason.StartsWith("it takes ", StringComparison.OrdinalIgnoreCase)
            || reason.StartsWith("give a ", StringComparison.OrdinalIgnoreCase));

    // A "... first" leads to where the reason is met and by itself changes no puzzle, no solve and no file, whoever offers it: Enter
    // on the row and Enter again would run it. Where only such a row meets the reason, the reason alone is said.
    public bool MayLead(string command) => registry.Commands.TryGetValue(command, out ChromeCommand? row) && row.Kind is "view" or "query" or "workspace";
    public PalettePrerequisite? NeedsFirst(PaletteRow row, string? why = null) => Offered(row, why) is { } first && MayLead(first.Command) ? first : null;

    private PalettePrerequisite? Offered(PaletteRow row, string? why)
    {
        if (row.IsMore) return null;
        string? reason = why ?? Why(row);
        if (Prerequisite?.Invoke(row, reason) is { } custom) return custom;
        if (string.IsNullOrEmpty(reason)) return null;
        PalettePrerequisite? Make(string label, string command, string? argument = null) =>
            registry.Commands.ContainsKey(command) ? new PalettePrerequisite(reason, label, command, argument) : null;
        if (reason == HistoryViews.NotOpen || (reason.Contains("history", StringComparison.OrdinalIgnoreCase) && (reason.Contains("not open", StringComparison.OrdinalIgnoreCase) || reason.Contains("no history", StringComparison.OrdinalIgnoreCase))))
            return Make("Open History first", HistoryViews.OpenRow) ?? Make("Open History first", "history.show", "moves");
        if (reason == ExploreState.CommitRefusal || (reason.Contains("explore", StringComparison.OrdinalIgnoreCase) && reason.Contains("paused", StringComparison.OrdinalIgnoreCase)))
            return Make("Leave Explore first", "explore.set", "off");
        if (reason == LiveSeatHold.NoCap || reason.Contains("no cap is named", StringComparison.OrdinalIgnoreCase))
            return Make("Name a cap first", SampleArguments.CapRow);
        if (reason == SolveMacros.NeedsMacro)
            return Make("Open the shelf first", SolveMacros.OpenRow);
        return null;
    }

    public bool OpensForm(PaletteRow row, string? why = null)
    {
        if (row.IsMore || NeedsFirst(row, why) != null) return false;
        string? reason = why ?? Why(row);
        if (Lacks(row) && reason == null) return true;
        if (row.Argument == null && reason != null && IsArgumentReason(reason) && registry.Commands.TryGetValue(row.Command, out ChromeCommand? cmd))
            return PaletteForm.FieldsOf(cmd, Form(row.Command)).Count > 0;
        return false;
    }

    public PaletteForm? OpenForm(PaletteRow row, string queryKept) =>
        registry.Commands.TryGetValue(row.Command, out ChromeCommand? cmd)
            ? PaletteForm.Open(row, cmd, Form(row.Command), queryKept, Given(queryKept, row), kept.GetValueOrDefault(row.Id)) : null;

    public string Store() => string.Join("\n", pins.Select(p => "pin|" + p).Concat(aliases.OrderBy(a => a.Key, StringComparer.Ordinal).Select(a => "alias|" + a.Key + "|" + a.Value))
        .Concat(uses.OrderBy(u => u.Key, StringComparer.Ordinal).Select(u => $"use|{u.Key}|{u.Value.Count.ToString(CultureInfo.InvariantCulture)}|{u.Value.Last.ToString(CultureInfo.InvariantCulture)}")));

    // Rows of commands this build no longer has are dropped; a malformed line refuses the whole text.
    public void Restore(string stored)
    {
        var newUses = new Dictionary<string, (int, long)>(StringComparer.Ordinal); var newPins = new List<string>(); var newAliases = new Dictionary<string, string>(StringComparer.Ordinal); long newest = 0;
        foreach (string line in stored.Split('\n', StringSplitOptions.RemoveEmptyEntries))
        {
            string[] p = line.Split('|');
            if (p[0] == "pin" && p.Length == 3) { if (registry.Commands.ContainsKey(p[1])) newPins.Add(p[1] + "|" + p[2]); }
            else if (p[0] == "use" && p.Length == 5 && int.TryParse(p[3], NumberStyles.None, CultureInfo.InvariantCulture, out int count) && long.TryParse(p[4], NumberStyles.None, CultureInfo.InvariantCulture, out long last) && count > 0)
            { if (registry.Commands.ContainsKey(p[1])) newUses[p[1] + "|" + p[2]] = (count, last); newest = Math.Max(newest, last); }
            else if (p[0] == "alias" && p.Length == 4 && p[3].Trim().Length > 0) { if (registry.Commands.ContainsKey(p[1])) newAliases[p[1] + "|" + p[2]] = p[3]; }
            else throw J.Error("palette", "unreadable line");
        }
        uses.Clear(); foreach (var u in newUses) uses[u.Key] = u.Value;
        pins.Clear(); foreach (string pin in newPins) pins.Add(pin);
        aliases.Clear(); foreach (var a in newAliases) aliases[a.Key] = a.Value;
        clock = newest;
    }
}

// ADR-D03 A9 (ADR-D03.52; T5-Q9): the one reader of a typed command call. A line is a call only when it begins with a
// whole command id; anything else is a search. After the id come the arguments: bare words, quoted words, or the call
// form the program itself echoes, row("a", "b");. A row's handler takes one argument string, so several arguments are
// joined by ":" ("B:p3599", "layout:analyse"), the form the rows already take. Bare words are split by the row's
// argument list: a word is split off for each leading argument of a closed kind, a choice ("A|B") or an id
// ("PositionId"), and the argument after them takes all that is left, so an expression keeps its spaces
// ("filter.preview not lattice"). A row with one argument, or a draft row with no list, keeps the rest of the line.
// It reads; it never runs a row and never guesses a command from a label.
public sealed record TypedCall(string Command, string? Argument);

// K2 P3: what a row about a recording is asked for. Names are data: a name goes from the typed call to the host as it is
// written, and the value beside it, the step of recording.play or the target of recording.convert, never joins it:
//   recording.play("corner",3);           corner, from its step 3
//   recording.play("corner:3");           the recording corner:3, from where its playback stands
//   recording.convert("corner","draft");  corner, to a draft
// A row's handler takes one string. It is the name alone, or the value and the name with Mark before each: what follows the
// second Mark is the name, whatever it holds.
public sealed record RecordingCall(string Name, string? Beside = null)
{
    public const string Start = "recording.start", Stop = "recording.stop", Play = "recording.play", Convert = "recording.convert";
    private const char Mark = '\u001f';

    public static bool Is(string row) => row is Start or Stop or Play or Convert;

    public string Argument => Beside == null && !Name.StartsWith(Mark) ? Name : $"{Mark}{Beside}{Mark}{Name}";

    public static RecordingCall Of(string argument) => argument.StartsWith(Mark) && argument.IndexOf(Mark, 1) is > 0 and var end
        ? new RecordingCall(argument.Substring(end + 1), end == 1 ? null : argument.Substring(1, end - 1)) : new RecordingCall(argument);

    // The words of a typed call. The value is one word of the row's own, so an empty one, or one that holds Mark, makes no call.
    internal static RecordingCall? Of(string row, IReadOnlyList<string> words) => words.Count == 1 ? new RecordingCall(words[0])
        : words.Count == 2 && row is Play or Convert && words[1].Length > 0 && !words[1].Contains(Mark) ? new RecordingCall(words[0], words[1]) : null;

    // What a receipt says of a row about a recording, or null for any other row.
    public static RecordingCall? Of(string row, JsonElement args) =>
        Is(row) && args.TryGetProperty(row == Start ? "name" : "recording", out JsonElement name) && name.ValueKind == JsonValueKind.String
            ? new RecordingCall(name.GetString()!, args.TryGetProperty(row == Play ? "from" : "target", out JsonElement beside) && beside.ValueKind is JsonValueKind.Number or JsonValueKind.String ? beside.ToString() : null) : null;

    // The step to play from, or null where the value is none.
    public long? Step => long.TryParse(Beside, NumberStyles.None, CultureInfo.InvariantCulture, out long step) ? step : null;

    // The words between the call's brackets, and the call as the console echoes it.
    public string Words => "\"" + CallLine.Escape(Name) + "\"" + (Beside == null ? "" : Step != null ? "," + Beside : ",\"" + CallLine.Escape(Beside) + "\"");
    public string Line(string row) => row + "(" + Words + ");";
}

public static class CallLine
{
    public const char Join = ':';
    public const string Token = "UserActionToken";

    // Whether the line is written in the call form: a bracket straight after its first word.
    public static bool IsForm(string text)
    {
        string line = Body(text); int end = HeadEnd(line);
        return end < line.Length && line[end] == '(';
    }

    public static TypedCall? Read(string text, CommandRegistry registry)
    {
        string line = Body(text); int end = HeadEnd(line);
        string head = line.Substring(0, end);
        if (!registry.Commands.TryGetValue(head, out ChromeCommand? command)) return null;
        string rest = line.Substring(end).Trim();
        if (rest.Length == 0) return new TypedCall(head, null);
        IReadOnlyList<string>? parts; bool named = RecordingCall.Is(head);
        if (rest[0] == '(')
        {
            if (rest[^1] != ')') return null;
            parts = Split(rest.Substring(1, rest.Length - 2), ',', int.MaxValue);
        }
        // A recording's name without quotes is all that is left of the line.
        else parts = named ? rest[0] == '"' ? Split(rest, ' ', int.MaxValue) : new[] { rest } : Split(rest, ' ', BareWords(command));
        if (parts == null) return null;
        if (named && parts.Count > 0) return RecordingCall.Of(head, parts) is { } asked ? new TypedCall(head, asked.Argument) : null;
        return new TypedCall(head, parts.Count == 0 ? null : string.Join(Join, parts));
    }

    // Whether the console's line of a command that ran has this argument: a hint and a revision are the session's.
    public static bool Written(CommandArgument argument) => argument.Kind is not ("ActionHint" or "Revision" or "RevisionRef");

    // ADR-D03 D6 (ADR-D03.37): a call as the console echoes it: row("argument"); or row();
    public static string Echo(string command, string? argument)
    {
        if (argument == null) return command + "();";
        return RecordingCall.Is(command) ? RecordingCall.Of(argument).Line(command) : command + "(\"" + Escape(argument) + "\");";
    }

    // The argument as a row's label shows it: as it is, or as it stands in the call of a recording with a value beside its name.
    internal static string Words(string command, string argument) => RecordingCall.Is(command) && RecordingCall.Of(argument) is { Beside: not null } call ? call.Words : argument;

    // Inside a quoted argument a quote and a backslash are written with a backslash before them, as the language's
    // strings write them, so that the echo of any argument reads back to it.
    internal static string Escape(string text) => text.Replace("\\", "\\\\").Replace("\"", "\\\"");

    // The closing quote of a quoted word whose text starts at `from`: the first quote with no backslash before it.
    private static int Closing(string text, int from)
    {
        for (int i = from; i < text.Length; i++)
        {
            if (text[i] == '\\') { i++; continue; }
            if (text[i] == '"') return i;
        }
        return -1;
    }

    // A quoted word's text: \" is a quote and \\ a backslash; a backslash before any other character stays.
    private static string Unescape(string text)
    {
        if (text.IndexOf('\\') < 0) return text;
        var plain = new System.Text.StringBuilder();
        for (int i = 0; i < text.Length; i++)
        {
            // One pattern, `'"' or '\\'` (C# 9): the next character is a quote or a backslash. It is not `(x is '"') || '\\'`.
            if (text[i] == '\\' && i + 1 < text.Length && text[i + 1] is '"' or '\\') i++;
            plain.Append(text[i]);
        }
        return plain.ToString();
    }

    // How many bare words a row reads; the last one takes the rest of the line.
    public static int BareWords(ChromeCommand command)
    {
        int closed = 0;
        while (closed < command.Arguments.Count && Closed(command.Arguments[closed].Kind)) closed++;
        return Math.Max(1, Math.Min(command.Arguments.Count, closed + 1));
    }

    // A closed kind is one word: a choice between listed values, or an id. A union of references (a macro, a word or
    // a correction by its name) is neither: a name may hold spaces, so it takes the rest of the line (ADR-D03 E12).
    private static bool Closed(string kind) =>
        kind.Contains('|') ? !kind.Split('|').All(part => part.Trim().EndsWith("Ref", StringComparison.Ordinal)) : kind.TrimEnd('?').EndsWith("Id", StringComparison.Ordinal);

    private static string Body(string text)
    {
        string line = text.Trim();
        if (line.StartsWith('>')) line = line.Substring(1).TrimStart();
        if (line.EndsWith(';')) line = line.Substring(0, line.Length - 1).TrimEnd();
        return line;
    }

    private static int HeadEnd(string line)
    {
        int end = 0;
        while (end < line.Length && line[end] != ' ' && line[end] != '(') end++;
        return end;
    }

    // The words between separators, each trimmed and without its quotes; a quoted word keeps its separators. After
    // most - 1 words the last takes what is left. Null for a quote that never closes or text after a closing quote.
    private static IReadOnlyList<string>? Split(string text, char separator, int most)
    {
        var parts = new List<string>(); int at = 0;
        while (true)
        {
            while (at < text.Length && text[at] == ' ') at++;
            if (at >= text.Length) break;
            if (parts.Count == most - 1)
            {
                string last = text.Substring(at).Trim();
                parts.Add(last.Length >= 2 && last[0] == '"' && last[^1] == '"' && last.IndexOf('"', 1) == last.Length - 1 ? last.Substring(1, last.Length - 2) : last);
                break;
            }
            int start = at; string word; bool quoted = text[at] == '"';
            if (quoted)
            {
                int close = Closing(text, at + 1); if (close < 0) return null;
                word = Unescape(text.Substring(at + 1, close - at - 1)); at = close + 1;
                if (separator != ' ') while (at < text.Length && text[at] == ' ') at++;
                if (at < text.Length && text[at] != separator) return null;
            }
            else
            {
                while (at < text.Length && text[at] != separator) at++;
                word = text.Substring(start, at - start).Trim();
            }
            if (!quoted && word.Length == 0 && separator != ' ') return null;
            parts.Add(word);
            if (at < text.Length && text[at] == separator) at++;
        }
        return parts;
    }
}

// K2 P0 (R5 of ADR-D03's acceptance): whether a row that was run was refused by its handler, from what the frame said
// before and after (ChromeFrame.Said, Message, MessageWarns). Every handler says its refusal as a warning. The one
// warning of a row that ran is an ill-formed tuple, which is kept and shown: its words begin with Invalid.
public static class CallResult
{
    public const string Invalid = "invalid: ";
    public static bool Refused(int before, (int Said, string? Message, bool Warns) now) =>
        now.Said != before && now.Warns && now.Message?.StartsWith(Invalid, StringComparison.Ordinal) != true;
}

// K2 P0 (R7 of ADR-D03's acceptance): the topic contextual help answers for: the one its row names, else the one of the
// control under the pointer, else the one of the focused control. With none it says so; it opens nothing else.
public static class HelpRoute
{
    public const string None = "There is no help for this control";
    public static string? Topic(string? named, string? pointer, string? focus) => named ?? pointer ?? focus;
}

// K2 P0 (R4 of ADR-D03's acceptance): which printing keys are text and no shortcut. With no text field focused a single
// printing key is a shortcut by the accepted key map, so the first key always runs its row, and so does each further key
// at a hand's pace: E, then A 120 ms later, are two shortcuts. Time does not tell a person's stray word from shortcuts,
// and nothing here guesses it: such a word runs the rows of its letters. What bounds it is the shipped default key map,
// where no printing key without Ctrl, Alt or Meta commits, deletes, resets, undoes or redoes, apart from the session's own
// twist keys and the few keys that K2P0R4NoSingleKeyCommitsOrUndoes names. Two things are text, whatever the key map says:
// - A word that began in a text field goes on after the field lost the focus: none of the rest reaches a row or a twist,
//   until a Pause.
// - With no field, two different keys closer than Gap come from a machine or a paste, unless both are the session's own
//   (a twist after a twist). The first has run its row by then; the second reaches none, and neither do the keys after
//   it that each come within Gap. The next key at a hand's pace works at once, so a false start costs one key.
// The host times a key when it handles it. After a frame longer than Gap (lag) it cannot tell how far apart two keys were,
// so no run without a field begins with a key it handled then: both keys run. A word of a field goes on through it, by
// the time that surely passed. Enter, Escape and a click end a run (End). One key pressed again and again begins none. A
// surface that takes keys of its own (a menu, a key capture, a held seat) is exempt.
public sealed class TypedRun
{
    // Seconds between two presses: closer than Gap two different keys are no hand's; a field's word lasts until a Pause.
    public const double Gap = .06, Pause = .8;
    private double at = double.NegativeInfinity;
    private string? last;
    private bool ofField, wasOwn, wasTimed;
    public bool Running { get; private set; }

    public void End() { at = double.NegativeInfinity; last = null; ofField = false; wasOwn = false; wasTimed = false; Running = false; }

    // One key going down. True when it belongs to a run of typed text, and so must reach no row and no twist. prints: it
    // types a character; field: a text field has the focus; own: the session's own key; exempt: another surface's; lag:
    // seconds since the host's frame before.
    public bool Press(double now, string key, bool prints, bool field, bool own, bool exempt, double lag = 0)
    {
        if (!prints || exempt) { End(); return false; }
        double since = now - at; bool timed = lag <= Gap, burst = since < Gap && timed && wasTimed;
        bool word = ofField && since - lag < Pause, begins = last != null && last != key && !(own && wasOwn);
        at = now; last = key; wasOwn = own; wasTimed = timed; ofField = field || word;
        Running = !field && (word || (burst && (Running || begins)));
        return Running;
    }
}

// ADR-D03 A1 (D03-P-29; ADR-D01.17): a control that raises a row reads the host's answer for that row before the press.
// A row the host cannot carry out now shows unavailable on its control, with the host's reason, and a press of it raises
// nothing; the control never answers with a message after the press. The words are the palette's and the context menu's.
public static class RowGate
{
    public const string Prefix = "Unavailable: ";

    // The host's reason for the row, or null when it can run now or when there is no host to ask.
    public static string? Why(Func<string, string?, string?>? unavailable, string command, string? argument) => unavailable?.Invoke(command, argument);

    // The control's tooltip while its row is unavailable, or null.
    public static string? Tip(Func<string, string?, string?>? unavailable, string command, string? argument) =>
        Why(unavailable, command, argument) is { } why ? Prefix + why : null;
}

// ADR-D03 A5 (D03-S-08; R4's ADR-D01.65): the commit bar's check-mode chip, in the words the draft line's chip already
// shows. It names the mode in force with that mode's result, passed, failed or unchecked, never one "safe" lamp, and its
// tip gives both modes' results, because a word can pass Net and fail Strict. Where the host has no result it reads the
// draft model's default mode (OperationDraft.Mode, Net), unchecked. Provisional: the frame-mode bar has no policy source.
public static class CheckChipWords
{
    public static readonly (CheckMode Mode, CheckResult Net, CheckResult Strict) None = (CheckMode.Net, CheckResult.Unchecked, CheckResult.Unchecked);

    public static CheckResult Of((CheckMode Mode, CheckResult Net, CheckResult Strict) check) => check.Mode == CheckMode.Net ? check.Net : check.Strict;

    public static string Text((CheckMode Mode, CheckResult Net, CheckResult Strict) check) => $"{check.Mode} \u00b7 {Word(Of(check))}";

    public static string Tip((CheckMode Mode, CheckResult Net, CheckResult Strict) check) =>
        $"Check mode. Net: {Word(check.Net)}. Strict: {Word(check.Strict)}. A word can pass Net and fail Strict.";

    // The draft line's colour roles for the result.
    public static string Colour((CheckMode Mode, CheckResult Net, CheckResult Strict) check) => Of(check) switch
    {
        CheckResult.Failed => "state.invalid",
        CheckResult.Unchecked => "text.dim",
        _ => "chip.check_mode." + check.Mode.ToString().ToLowerInvariant(),
    };

    private static string Word(CheckResult result) => result.ToString().ToLowerInvariant();

    // K2 gap package 15: the mark of the draft on the commit bar, with its colour role. It says what a check of exactly this draft
    // said of this state, and "unchecked" for everything else.
    public static (string Text, string Tip, string Colour) Draft(bool runs, DraftVerdict? said)
    {
        if (runs) return ("Steps \u00b7 checking", "The steps are checked now. Nothing is previewed or turned.", "text.dim");
        if (said == null) return ("Steps \u00b7 unchecked", "Check what the steps would do here, without a preview", "text.dim");
        string of = $"{said.Mode} check of {SolveHistory.Counted(said.Turns, "turn")}, for the steps, the state and the locks as they are now. ";
        if (said.Moves.Count == 0) return ("Steps \u00b7 checked: clear", of + "No locked orbit moves.", "chip.check_mode." + said.Mode.ToString().ToLowerInvariant());
        string names = string.Join(", ", said.Moves.Take(3).Select(OrbitAtlas.Name)) + (said.Moves.Count > 3 ? $" and {said.Moves.Count - 3} more" : "");
        return ("Steps \u00b7 checked: moves " + names, of + (said.First is { } first ? $"Turn {first} is the first that moves a locked orbit." : "Locked orbits do not end where they were."), "state.invalid");
    }
}

// ADR-D03 A6 (D03-P-41; ADR-D01.33): a long list builds only the rows in view. The palette builds a window of Shown rows
// around the highlighted row; History, past From entries, builds the entries in view by the scroll offset
// (VirtualRows.Range) and stands the rest in with their height. Below From, History builds every entry, as before.
public static class LongLists
{
    public const int From = 200;
    // The rows a long history builds before its dock has a height (the panel is built before its first layout): a
    // window as tall as this many rows, so the dock never shows a handful of rows over a blank spacer.
    public const int Unlaid = 40;

    // The first of the palette's built rows: the highlighted row sits in the window, which never runs past the list.
    public static int PaletteFirst(int selected, int rows, int shown) => Math.Clamp(selected - shown / 2, 0, Math.Max(0, rows - shown));

    // Whether the entry at this place from the newest is built in the window; the rollback cursor line, drawn just above
    // the newest applied entry, shows with that entry, so it shows whenever that entry is scrolled into view.
    public static bool Built(int place, (int First, int Count) window) => place >= window.First && place < window.First + window.Count;

    // Which History entries, by their place from the newest, are built for this scroll offset.
    public static (int First, int Count) History(int entries, double rowHeight, double offset, double viewHeight) =>
        entries > From ? VirtualRows.Range(entries, rowHeight, offset, viewHeight > 0 ? viewHeight : rowHeight * Unlaid) : (0, Math.Max(0, entries));
}

public static class FinderSources
{
    // Asked at each key, so it makes only the rows that the list wants and counts the others. `names` gives the first names that begin
    // as a text does, and how many do (PlaceNames.Beginning).
    public static FinderFound Search(string query, Func<string, int> wanted, Func<string, int, (IReadOnlyList<string> Names, int Total)>? names = null, Func<int, string>? capLabel = null,
        IEnumerable<(string Word, string Name)>? scripts = null, IEnumerable<string>? macros = null, HelpCatalog? help = null, IEnumerable<(string Id, string Title)>? parts = null, IEnumerable<string>? tools = null, bool runs = false)
    {
        string q = (query ?? "").Trim();
        var entries = new List<FinderEntry>(); var totals = new Dictionary<string, int>(StringComparer.Ordinal);
        if (q.Length == 0) return new(entries, totals);
        string[] terms = q.Split(' ', StringSplitOptions.RemoveEmptyEntries);

        // A part of the window, which comes to the front where it stands.
        foreach (var (id, title) in parts ?? Array.Empty<(string, string)>())
            if (MatchesName(title, terms)) entries.Add(new FinderEntry("Part", title, "part of the window", SeatWays.Row, SeatWays.Argument + id, Help: "Show " + title));

        // The view that is named after a name goes with each row of it.
        (string objName, string? view) = SolveFind.Read(q);
        string bare = objName.TrimStart('@'), turn = view == null ? "" : " " + view;
        var (begun, total) = names?.Invoke(bare, Math.Max(wanted("Piece"), wanted("Place"))) ?? (Array.Empty<string>(), 0);
        // A whole name that the places do not have, or that is typed before they are read, is the host's to answer.
        if (ArgumentReader.Read(ArgumentReader.ObjectName, bare) != null && !begun.Any(name => name.Equals(bare, StringComparison.OrdinalIgnoreCase) || name.EndsWith("." + bare, StringComparison.OrdinalIgnoreCase)))
            (begun, total) = (begun.Prepend(bare).ToArray(), total + 1);
        void Objects(string kind, string mark)
        {
            foreach (string name in begun.Take(wanted(kind))) entries.Add(new FinderEntry(kind, mark + name, kind.ToLowerInvariant(), Found.Row, mark + name + turn, $"Locate {kind.ToLowerInvariant()} {mark}{name}"));
            totals[kind] = total;
        }
        if (!objName.StartsWith('@')) Objects("Piece", "");
        Objects("Place", "@");

        string? capDigits = CapPrompt.Digits(q);
        if (capDigits == null && terms.Length == 1 && terms[0].Equals("cap", StringComparison.OrdinalIgnoreCase)) capDigits = "";
        else if (capDigits == null && terms.Length == 2 && terms[0].Equals("cap", StringComparison.OrdinalIgnoreCase))
            capDigits = CapPrompt.Digits(terms[1]) ?? (terms[1].All(char.IsDigit) && terms[1].Length > 0 ? terms[1] : null);
        if (capDigits != null)
        {
            int caps = 0, most = wanted("Cap");
            for (int c = 0; c < CapLayout.Caps; c++)
            {
                if (!(c + 1).ToString(CultureInfo.InvariantCulture).StartsWith(capDigits, StringComparison.Ordinal) || ++caps > most) continue;
                string cell = CapNaming.Cell(c);
                entries.Add(new FinderEntry("Cap", capLabel != null ? capLabel(c) : cell, "cap", SampleArguments.CapRow, cell, Help: "Name cap " + cell));
            }
            totals["Cap"] = caps;
        }

        // A script that is open is the row that opens a file, with the word of its tab, so it is refused and recorded as that row is.
        if (scripts != null)
            foreach (var (word, name) in scripts)
                if (MatchesName(name, terms))
                    entries.Add(runs ? new FinderEntry("Script", name, "script", OwnTools.RunRow, word, Help: OwnTools.RunHelp) : new FinderEntry("Script", name, "script", "file.document.open", word, Help: "Open script " + name));

        // P7.45: a tool of the solver's own, by its module's name.
        foreach (string tool in tools ?? Array.Empty<string>())
            if (MatchesName(tool, terms)) entries.Add(new FinderEntry("Script", tool, "your tool", OwnTools.ShowRow, tool, Help: "Shows your tool " + tool + " with its inputs, its last result and its key"));

        if (macros != null)
            foreach (string macro in macros)
                if (MatchesName(macro, terms))
                    entries.Add(new FinderEntry("Macro", macro, "macro", SolveMacros.SelectRow, macro, Help: "Select macro " + macro));

        if (help != null)
            foreach (HelpLevel level in help.Levels)
                foreach (HelpTopic topic in level.Terms)
                    if (MatchesName(topic.Title + " " + topic.Id, terms))
                        entries.Add(new FinderEntry("Help", topic.Title, level.Name, "help.open", topic.Id, Help: topic.Text));

        return new(entries, totals);
    }

    // The names that a form's field takes, for what is typed in it. A field for a number of the sample (p####, pc####) takes none of
    // them, and one that takes a place alone, or in which an @ is typed, takes the place's.
    public static IReadOnlyList<string> Names(FormFieldSpec field, string typed, Func<string, int, (IReadOnlyList<string> Names, int Total)> names)
    {
        if (field.Kind.TrimEnd('?') != ArgumentReader.ObjectName) return Array.Empty<string>();
        string mark = typed.StartsWith('@') || field.Placeholder.StartsWith('@') ? "@" : "";
        return names(typed.TrimStart('@'), PaletteForm.CompletionsShown).Names.Select(name => mark + name).ToArray();
    }

    private static bool MatchesName(string text, string[] terms) =>
        terms.All(term => text.Contains(term, StringComparison.OrdinalIgnoreCase));
}
