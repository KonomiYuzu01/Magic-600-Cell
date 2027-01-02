using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 gap 26w: the program's own modules and the solver's copies of them, as the host tells of them (m6h_overlay_copies), and what may be
// pressed there. Nothing here puts a copy in use: a press prepares a change of the customisations, which the solver applies like any other.

// One thing to press: its word, what goes to the host for it, the name of the change, and the module whose text changes by it, or null for all.
// Sample: the text of an example, which the window has already; nothing goes to the host for it.
public sealed record ModulePress(string Word, string Request, string Name, string? Module, string Help, string? Sample = null)
{
    /// <summary>The sheet of another author's text that the press shows; nothing goes to the host before the solver agrees.</summary>
    public ConsentAsk? Consent { get; init; }
}

// A line of the list: a module and what stands in its place, or under it a copy and its state. Why: the host's reason, for the pointer.
public sealed record ModuleLine(string Name, string Stands, string? Why, bool Under, IReadOnlyList<ModulePress> Presses);

// One answer to a list, with every request as the lines show it: a digest that the solver did not see is in none of them.
public sealed class ModuleList
{
    private sealed record Copy(string Module, string Digest, string Line);
    private readonly List<Copy> copies = new();
    private string seen = "";
    public IReadOnlyList<ModuleLine> Lines { get; private init; } = Array.Empty<ModuleLine>();
    // Every module back to the built-in one, where a copy has the place of one.
    public ModulePress? AllBack { get; private init; }
    // The modules that the solver's file names a copy for, and what the solver has to know of the files.
    public IReadOnlyList<string> Replaced { get; private init; } = Array.Empty<string>();
    public IReadOnlyList<string> Told { get; private init; } = Array.Empty<string>();
    // P7.34: what the solver saved as modules, and what came from packages.
    public IReadOnlyList<LibraryModule> Library { get; private init; } = Array.Empty<LibraryModule>();
    // P11.9: active consents for scripts/packages of others, parsed from m6h_overlay_copies' "consents" array.
    public IReadOnlyList<Consent> Consents { get; private init; } = Array.Empty<Consent>();

    public static ModuleList Of(JsonElement answer)
    {
        JsonElement[] All(string field) => answer.GetProperty(field).EnumerateArray().ToArray();
        static string? Text(JsonElement of, string field) => of.GetProperty(field).GetString();
        // In safe mode nothing of the solver's is looked at, and the names are all that there is.
        bool safe = answer.GetProperty("safe_mode").GetBoolean(); var (entries, files) = safe ? (Array.Empty<JsonElement>(), Array.Empty<JsonElement>()) : (All("entries"), All("copies"));
        var consents = new List<Consent>();
        if (!safe && answer.TryGetProperty("consents", out JsonElement rawConsents) && rawConsents.ValueKind == JsonValueKind.Array)
            foreach (JsonElement item in rawConsents.EnumerateArray())
                if (Consent.Read(item) is { } active) consents.Add(active);
        var lines = new List<ModuleLine>(); string[] modules = All("modules").Select(name => name.GetString()!).ToArray();
        var list = new ModuleList
        {
            Lines = lines, Library = safe ? Array.Empty<LibraryModule>() : OwnLibrary.Of(answer), Told = OwnModules.Told(answer), Replaced = entries.Select(entry => Text(entry, "replaces")!).ToArray(), Consents = consents,
            AllBack = entries.Length == 0 ? null : new ModulePress(OwnModules.AllBack, "{\"shipped\":null}", "all built-in", null, OwnModules.BackHelp), seen = string.Join("\n", new[] { "modules", "entries", "copies" }.Select(field => answer.GetProperty(field).GetRawText())),
        };
        ModuleLine Line(JsonElement file)
        {
            string name = Text(file, "name")!, state = Text(file, "state")!; string? module = Text(file, "module"), of = Text(file, "replaces"), why = Text(file, "reason"); var presses = new List<ModulePress>(); bool used = file.GetProperty("in_use").GetBoolean(), old = file.GetProperty("outdated").GetBoolean();
            if (state == "whole" && module != null)
            {
                list.copies.Add(new Copy(module, name, Lineage(file.GetProperty("line").EnumerateArray().Select(one => one.GetString()!))));
                presses.Add(new ModulePress("Open", JsonSerializer.Serialize(new { @do = "text", module, digest = name }), module, of, OwnModules.OpenHelp)); presses.Add(new ModulePress("Copy", JsonSerializer.Serialize(new { @do = "copy", module, digest = name }), module, of, OwnModules.CopyHelp));
                if (!used && !old && why == null) presses.Add(new ModulePress("Use", JsonSerializer.Serialize(new { tool = new { replaces = of, module, digest = name } }), module + " for " + of, of, OwnModules.UseHelp));
            }
            else if (state == "set-aside") presses.Add(new ModulePress("Remove", JsonSerializer.Serialize(new { @do = "remove", name }), name, null, "Deletes this file. Nothing uses it."));
            string stands = state != "whole" ? state.Replace('-', ' ') : used ? "in use" : old ? "old" : why != null ? "cannot be used" : "";
            return new ModuleLine(module == null ? Short(name) : module + " (" + Short(name) + ")", stands, why, of != null, presses);
        }
        foreach (string module in modules)
        {
            var presses = new List<ModulePress>(); string stands = "built-in"; string? why = null;
            if (!safe) presses.Add(new ModulePress("Copy", JsonSerializer.Serialize(new { @do = "copy", module }), module, module, OwnModules.CopyHelp));
            foreach (JsonElement entry in entries.Where(entry => Text(entry, "replaces") == module))
            {
                (stands, why) = (entry.GetProperty("in_use").GetBoolean() ? "your " + Text(entry, "module") + " (" + Short(Text(entry, "digest")!) + ")" : "built-in; " + Text(entry, "module") + " cannot be used", Text(entry, "reason"));
                presses.Add(new ModulePress("Built-in", JsonSerializer.Serialize(new { shipped = module }), "built-in " + module, module, OwnModules.BackHelp));
            }
            lines.Add(new ModuleLine(module, stands, why, false, presses));
            lines.AddRange(files.Where(file => Text(file, "replaces") == module).OrderBy(file => Text(file, "module"), StringComparer.Ordinal).Select(Line));
        }
        lines.AddRange(files.Where(file => !modules.Contains(Text(file, "replaces"))).Select(Line)); lines.AddRange(OwnLibrary.Lines(list.Library));
        return list;
    }

    internal static string Lineage(IEnumerable<string> line) => string.Join(", from ", line);
    internal static string Short(string digest) => digest.Length == 64 ? digest[..12] : digest;
    // Whether the solver saw the same in the other one.
    public bool Same(ModuleList other) => seen == other.seen;
    // The digest of a whole copy with this name that was made of the same, or null.
    public string? Find(string module, IReadOnlyList<string> lineage) => copies.LastOrDefault(copy => copy.Module == module && copy.Line == Lineage(lineage))?.Digest;
}

public static class OwnModules
{
    // A draft row: the command table has none for it. What is pressed in the list is no row, so no key, script or macro reaches it.
    public const string OpenRow = "work.modules.open", Title = "Modules", AllBack = "All built-in";
    public const string Help = "Lists the program's modules, your own copies of them and example scripts", Reading = "reading your copies…";
    public const string CopyHelp = "Opens a new copy of this text in a new script. Nothing uses it yet.", OpenHelp = "Opens this text in a new script. The copy stays as it is.";
    public const string UseHelp = "Prepares the change: this copy in the place of the built-in module. Apply puts it in use.", BackHelp = "Prepares the change: the built-in text again. Apply puts it in use.";
    public const string SampleStands = "example", SampleHelp = "Opens this example as a new script of your own.";
    public const string Moved = "your modules changed meanwhile: look at the list and press again", Typed = "the text changed meanwhile, so press again", Busy = "the press before this one is still on its way", Lost = "no answer came; press again";
    // P7.35 and P7.38: the text in hand as a module's next version, and another author's package, which is read and runs nothing.
    public const string SaveRow = "work.modules.save", PackageRow = "work.modules.package", PackageTitle = "Read a package", PackageHelp = "Opens the file of another author's module and shows what it asks for. Nothing runs before you agree.";
    public static readonly IReadOnlyList<ChromeCommand> Rows = new[] { new ChromeCommand(OpenRow, Title, "view", new[] { "any" }, Help), new ChromeCommand(SaveRow, OwnLibrary.SaveWord, "view", new[] { "any" }, OwnLibrary.SaveHelp), new ChromeCommand(PackageRow, PackageTitle, "view", new[] { "any" }, PackageHelp) };

    // The examples of the editor's library (m6e_examples) that run on the puzzle with Jumble on or off, as lines of the list.
    public static IReadOnlyList<ModuleLine> Samples(string examples, bool jumble)
    {
        using JsonDocument all = JsonDocument.Parse(examples);
        return all.RootElement.EnumerateArray().Where(one => one.GetProperty("puzzle").GetString() == (jumble ? "jumbling" : "full")).Select(one =>
        {
            string name = one.GetProperty("name").GetString()!;
            return new ModuleLine(name, SampleStands, null, false, new[] { new ModulePress("Open", "", name, null, SampleHelp, one.GetProperty("text").GetString()) });
        }).ToArray();
    }

    // The name in the head of a script, or null; and whether a script imports a module by its bare name, whose text a change of the module changes.
    public static string? NameOf(string text) => Regex.Match(text, @"^\s*module\s+(\w+)\s+requires\b", RegexOptions.Multiline) is { Success: true } head ? head.Groups[1].Value : null;
    public static bool Imports(string text, string module) => Regex.IsMatch(text, @"^\s*import\s+\w+\s+""" + Regex.Escape(module) + "\"", RegexOptions.Multiline);
    internal static string[] Told(JsonElement answer) => answer.GetProperty("told").EnumerateArray().Select(line => line.GetString()!).ToArray();
}

// What the list needs of the window. Ask: a request to the host, whose answer or reason comes at once. Script: the text of the script that the field
// shows, as the session has it. Fresh: a new script with a text, or why there is none; Own: the same with a text that is the solver's own there. Save: the script's own save; the caller goes on once it stands.
public interface IModulesWindow
{
    (string? Answer, string? Why) Ask(string request);
    string? Opening { get; }
    string? Script { get; }
    IReadOnlyList<(string Name, string Text)> Scripts { get; }
    string? Fresh(string text);
    string? Own(string text);
    void Save(Action<string?> then);
    void Prepare(string request, string name, IReadOnlyList<string> scripts);
    // P7.38: the sheet of another author's text. The first key is on its no, and leaving it is one.
    void Consents(ConsentAsk ask, Action agrees);
    // P7.41: nothing of this author's text stands in a view any more.
    void Withdrawn(string digest);
    void Say(string words, bool warns);
}

// The requests of one window and what each waits for. The host works on a thread of its own: it numbers a request at once, and the window takes one
// finished answer in a frame, by its number, only while it waits for one.
public sealed class ModuleDesk
{
    private sealed record Asked(int Number, string? Opening, bool List, bool Press, bool Again, Action<JsonElement> Then);
    private readonly IModulesWindow window;
    private readonly List<Asked> asked = new();
    public ModuleDesk(IModulesWindow window) => this.window = window;
    public ModuleList? List { get; private set; }
    public bool Waits => asked.Count > 0;
    public event Action? Changed;

    public void Look() => Look(false, _ => { });
    private void Look(bool press, Action<ModuleList> then) => Ask("{\"do\":\"list\"}", true, press, answer => { ModuleList list = ModuleList.Of(answer); Shows(list); then(list); });
    private void Shows(ModuleList list) { List = list; Safe.Raise(Changed); }

    private void Ask(string request, bool list, bool press, Action<JsonElement> then, Action<string>? refused = null)
    {
        var (answer, why) = window.Ask(request);
        if (why != null) { window.Say(why, true); refused?.Invoke(why); return; }
        using JsonDocument told = JsonDocument.Parse(answer!);
        asked.Add(new Asked(told.RootElement.GetProperty("number").GetInt32(), window.Opening, list, press, press && (request.StartsWith("{\"do\":\"remove\"", StringComparison.Ordinal) || request.StartsWith("{\"do\":\"restore\"", StringComparison.Ordinal)), then));
    }

    // One press at a time: a second one while its answer is on the way would make a second copy.
    private bool Free() { if (asked.All(one => !one.Press)) return true; window.Say(OwnModules.Busy, true); return false; }

    // P11.9: withdraws one consent via m6h_overlay_copies without deleting any files, then refreshes the list.
    public void Withdraw(Consent consent, Action<string?>? done = null)
    {
        if (!Free()) { done?.Invoke(OwnModules.Busy); return; }
        Ask(consent.Withdraw, false, true, answer =>
        {
            string[] told = answer.TryGetProperty("told", out JsonElement raw) && raw.ValueKind == JsonValueKind.Array ? OwnModules.Told(answer) : Array.Empty<string>();
            if (told.Length > 0) window.Say(string.Join(" ", told), true);
            Look();
            done?.Invoke(null);
        }, why => done?.Invoke(why));
    }

    public void Press(ModulePress press)
    {
        if (press.Sample is { } sample) { if (Free() && window.Own(sample) is { } not) window.Say(not, true); return; }
        if (List is not { } seen || !Free()) return;
        if (press.Consent is { } consent) { Consents(consent, null); return; }
        // A version of the library goes at the second press: the first says who uses it, and what nobody can look into.
        if (press.Request.StartsWith("{\"do\":\"remove\"", StringComparison.Ordinal) && press.Help == OwnLibrary.RemoveHelp && removes != press.Request)
        {
            removes = press.Request; using JsonDocument asks = JsonDocument.Parse(press.Request);
            window.Say(OwnLibrary.BeforeRemoval(seen.Library, asks.RootElement.GetProperty("name").GetString()!), true); return;
        }
        removes = null;
        if (press.Request.StartsWith("{\"do\":\"withdraw\"", StringComparison.Ordinal))
        {
            using JsonDocument of = JsonDocument.Parse(press.Request); string digest = of.RootElement.GetProperty("digest").GetString()!;
            Ask(press.Request, false, true, answer => { window.Withdrawn(digest); window.Say(string.Join(" ", new[] { $"{press.Name} runs no more." }.Concat(OwnModules.Told(answer))), false); Look(); });
        }
        else if (press.Request.StartsWith("{\"do\":\"remove\"", StringComparison.Ordinal) || press.Request.StartsWith("{\"do\":\"restore\"", StringComparison.Ordinal)) Ask(press.Request, false, true, answer => Shows(ModuleList.Of(answer)));
        else if (press.Request.StartsWith("{\"do\":", StringComparison.Ordinal)) Ask(press.Request, false, true, answer =>
        {
            string told = string.Join(" ", new[] { window.Fresh(answer.GetProperty("text").GetString()!) }.OfType<string>().Concat(OwnModules.Told(answer)));
            if (told != "") window.Say(told, true);
            Look();
        });
        // The change names what the solver saw, so it is prepared only while that is still what there is.
        else Look(true, list =>
        {
            if (!list.Same(seen)) { window.Say(OwnModules.Moved, true); return; }
            string[] of = press.Module is { } one ? new[] { one } : list.Replaced.ToArray();
            window.Prepare(press.Request, press.Name, window.Scripts.Where(script => of.Any(module => OwnModules.Imports(script.Text, module))).Select(script => script.Name).ToArray());
        });
    }

    private string? removes;

    // ----- P7.35: a text becomes the next version of its module -----

    public void Save(string text)
    {
        if (OwnModules.NameOf(text) == null) { window.Say("not saved: " + OwnLibrary.NoName, true); return; }
        if (!Free()) return;
        Ask(JsonSerializer.Serialize(new { @do = "save", text }), false, true, answer =>
        {
            string[] told = OwnModules.Told(answer);
            window.Say(string.Join(" ", new[] { $"saved to the library as {OwnLibrary.Called(answer.GetProperty("module").GetString()!, answer.GetProperty("number").GetInt32())}" }.Concat(told)), told.Length > 0); Look();
        });
    }

    // ----- P7.38 to P7.41: texts of other authors -----

    /// <summary>What the file of a package has and asks for, on its sheet.</summary>
    public void Package(string text) { if (Free()) Ask(JsonSerializer.Serialize(new { @do = "package", text }), false, true, answer => Consents(ConsentAsk.Of(answer), null)); }

    /// <summary>Whether the open script of another author with this digest runs: `runs` once the solver's consent stands, at once where it does already.</summary>
    public void Script(string digest, Action runs)
    {
        if (!Free()) return;
        Ask(JsonSerializer.Serialize(new { @do = "script", digest }), false, true, answer => { ConsentAsk ask = ConsentAsk.Of(answer); if (ask.Holds) runs(); else Consents(ask, runs); });
    }

    // Agree sends what this sheet had down. Another text or another wish has another sheet, and the host refuses this one then.
    private void Consents(ConsentAsk ask, Action? runs)
    {
        if (ask.Sheet is not { } sheet) { window.Say(ask.Why ?? "no consent is possible for this text", true); return; }
        window.Consents(ask, () =>
        {
            if (!Free()) return;
            Ask(JsonSerializer.Serialize(new { @do = "agree", digest = ask.Digest, sheet }), false, true, answer =>
            {
                bool agreed = answer.GetProperty("agreed").GetBoolean(); string? module = answer.TryGetProperty("module", out JsonElement name) && name.ValueKind == JsonValueKind.String ? OwnLibrary.Called(name.GetString()!, answer.GetProperty("number").GetInt32()) : null;
                window.Say(string.Join(" ", new[] { agreed ? module == null ? "You agreed to this text." : $"You agreed to {module}. It stands in your library." : "Your consent was not written down." }.Concat(OwnModules.Told(answer))), !agreed);
                Look(); if (agreed) runs?.Invoke();
            });
        });
    }

    // Keeps the script in the field as the next text of the copy that it is of: checked first, then saved, then kept. It puts nothing in use.
    public void Keep(IReadOnlyList<string> lineage)
    {
        if (window.Script is not { } text || OwnModules.NameOf(text) is not { } module || !Free()) return;
        void Not(string why) => window.Say("not kept: " + why, true);
        Look(true, list =>
        {
            if (list.Find(module, lineage) is not { } digest) { Not($"there is no copy {module} of {ModuleList.Lineage(lineage)} among your modules"); return; }
            Ask(JsonSerializer.Serialize(new { @do = "check", module, digest, text }), false, true, check =>
            {
                if (!check.GetProperty("fits").GetBoolean()) { Not(check.GetProperty("reason").GetString()!); return; }
                string Became(string how) => string.Join(", ", check.GetProperty("exports").EnumerateArray().Where(one => one.GetProperty("became").GetString() == how).Select(one => one.GetProperty("name").GetString()));
                string differs = string.Join("; ", new[] { ("Not as in " + check.GetProperty("replaces").GetString(), Became("other")), ("only here", Became("added")) }.Where(one => one.Item2 != "").Select(one => one.Item1 + ": " + one.Item2)), opening = window.Opening ?? "";
                if (window.Script != text) { Not(OwnModules.Typed); return; }
                window.Save(why =>
                {
                    if ((why ?? (window.Script != text || (window.Opening ?? "") != opening ? OwnModules.Typed : null)) is { } not) { Not(not); return; }
                    Ask(JsonSerializer.Serialize(new { @do = "keep", module, digest, text }), false, true, kept =>
                    {
                        string[] told = OwnModules.Told(kept);
                        window.Say(string.Join(" ", new[] { $"kept as {module} ({ModuleList.Short(kept.GetProperty("digest").GetString()!)}), not in use yet" + (differs == "" ? "" : ". " + differs) }.Concat(told)), told.Length > 0);
                        Look();
                    });
                });
            });
        });
    }

    // One frame. A list that a newer one took the place of has no answer of its own: the newer one is for both.
    public void Step()
    {
        if (asked.Count == 0) return;
        var (answer, why) = window.Ask("{\"do\":\"take\"}");
        using JsonDocument? told = why == null ? JsonDocument.Parse(answer!) : null;
        if (told == null || told.RootElement.GetProperty("number").ValueKind == JsonValueKind.Null)
        {
            if (told?.RootElement.GetProperty("waits").GetBoolean() == true) return;
            asked.Clear(); window.Say(why ?? OwnModules.Lost, true);
            return;
        }
        int number = told.RootElement.GetProperty("number").GetInt32();
        if (asked.Find(one => one.Number == number) is not { } of) return;
        Asked[] ends = asked.Where(one => one == of || of.List && one.List && one.Number < number).ToArray(); asked.RemoveAll(ends.Contains);
        if (told.RootElement.GetProperty("refused").GetString() is { } refused) { window.Say(refused, true); if (of.Again) Look(); return; }
        foreach (Asked end in ends) if (end.Press && end.Opening != window.Opening) window.Say(SessionRows.OtherSession, true); else end.Then(told.RootElement.GetProperty("answer"));
    }
}
