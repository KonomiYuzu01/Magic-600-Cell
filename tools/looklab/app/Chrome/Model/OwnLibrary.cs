using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 P7.34 to P7.42 (ADR-D01.81 and .32): the library of the modules that the solver saved or took from a package, as the host's list has it
// (m6h_overlay_copies). A save is a new version and changes none; what uses an earlier one goes on with it until the solver takes the newer one.

/// <summary>An entry of another author's text on the sheet. Withheld: what a solve keeps from it, as the host says it, or null.</summary>
public sealed record ConsentEntry(string Name, string Kind, IReadOnlyList<string> Asks, bool Reads, string? Withheld)
{
    public bool Draws => Asks.Contains("view") || Asks.Contains("canvas");
}

/// <summary>What a text of another author is and asks for (P7.38 to P7.41). Digest: of the text, for `agree` and `withdraw`. Sheet: what `agree` takes for what
/// stands here. Entries: none once the solver agreed. Why: why nothing of it runs now, or null.</summary>
public sealed record ConsentAsk(string Digest, string? Module, string? Title, string? Author, IReadOnlyList<string> Asks, IReadOnlyList<ConsentEntry> Entries, string? Withheld, string? Sheet, bool Agreed, bool Withdrawn, string? Why)
{
    public const string Question = "Run another author's module?", AgreeWord = "Agree", DeclineWord = "Decline", NeverCommits = "It never commits a turn.", DrawsNothing = "It draws nothing in a view.", NamesNone = "Its drawing names no piece.", AsksNothing = "asks for nothing";
    private static readonly Dictionary<string, string> Said = new(StringComparer.Ordinal)
        { ["read"] = "reads the state of your solve", ["preview"] = "prepares previews", ["view"] = "changes what the views show", ["canvas"] = "draws on a page of its own" };

    public bool Holds => Agreed && !Withdrawn && Why == null;

    private static string? Text(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement one) && one.ValueKind == JsonValueKind.String ? one.GetString() : null;
    private static string[] Words(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement all) && all.ValueKind == JsonValueKind.Array ? all.EnumerateArray().Select(one => one.GetString()!).ToArray() : Array.Empty<string>();

    /// <summary>By the answer to `package` or `script`, or a consent of the list. The first two carry the consent that is there beside them.</summary>
    public static ConsentAsk Of(JsonElement one, string? module = null)
    {
        JsonElement state = one.TryGetProperty("consent", out JsonElement there) ? there : one; bool any = state.ValueKind == JsonValueKind.Object;
        bool Time(string field) => any && state.TryGetProperty(field, out JsonElement at) && at.ValueKind == JsonValueKind.Number;
        ConsentEntry[] entries = one.TryGetProperty("entries", out JsonElement all) && all.ValueKind == JsonValueKind.Array
            ? all.EnumerateArray().Select(entry => new ConsentEntry(Text(entry, "name")!, Text(entry, "kind")!, Words(entry, "asks"), entry.GetProperty("reads_state").GetBoolean(), Text(entry, "in_a_solve"))).ToArray() : Array.Empty<ConsentEntry>();
        return new ConsentAsk(Text(one, "digest")!, Text(one, "module") ?? module, Text(one, "title"), Text(one, "author"), Words(one, "capabilities"), entries, Text(one, "in_a_solve"), Text(one, "sheet"), Time("agreed"), Time("withdrawn"), any ? Text(state, "reason") : null);
    }

    /// <summary>The sheet's lines. What the host says of a solve stands as it says it, beside what holds for every one.</summary>
    public IReadOnlyList<string> Lines()
    {
        static string Asked(IEnumerable<string> words) => string.Join(", ", words.Select(word => Said.GetValueOrDefault(word, word))) is { Length: > 0 } all ? all : AsksNothing;
        var lines = new List<string> { (Title is { Length: > 0 } title ? title : Module ?? "A script") + (Author is { Length: > 0 } author ? $", by {author}" : ", by another author"), $"{(Module is { } module ? $"Module {module}, " : "")}digest {ModuleList.Short(Digest.StartsWith("sha256:", StringComparison.Ordinal) ? Digest[7..] : Digest)}" };
        if (Entries.Count == 0) lines.Add("It " + Asked(Asks) + ".");
        foreach (ConsentEntry one in Entries)
            lines.Add($"{one.Name}: {Asked(one.Asks)}." + (one.Reads && one.Draws ? " " + DrawsNothing : one.Draws ? " " + NamesNone : "") + (one.Withheld is { } withheld ? " " + withheld : ""));
        if (Withheld is { } whole) lines.Add(whole);
        if (Withdrawn) lines.Add("You took your consent back earlier."); else if (Agreed && Why is { } why) lines.Add(why);
        lines.Add(NeverCommits);
        return lines;
    }
}

public sealed record LibraryVersion(int Number, string Digest, bool Removed, string? Why, ConsentAsk? Consent);

/// <summary>Version Number of another module imports version On of this one.</summary>
public sealed record LibraryUse(string Name, int Number, int On);

public sealed record LibraryModule(string Name, IReadOnlyList<LibraryVersion> Versions, IReadOnlyList<LibraryUse> Uses)
{
    /// <summary>The newest one that was not removed, or null.</summary>
    public LibraryVersion? Newest => Versions.Where(one => !one.Removed).MaxBy(one => one.Number);
    /// <summary>Who uses a version: "rings version 2".</summary>
    public IReadOnlyList<string> UsedBy(int version) => Uses.Where(one => one.On == version).Select(one => OwnLibrary.Called(one.Name, one.Number)).ToArray();
}

/// <summary>A newer version of a module that a text imports: the one edit of the text that takes it, with its places in Unicode scalars. Why: why the
/// text would be refused after it, or null.</summary>
public sealed record ModuleTake(string Module, int From, int To, int Start, int End, string Text, string? Why)
{
    public string Word => $"Take {Module} version {To}";
    public string Help => $"Puts version {To} of {Module} in the place of version {From} in this text. Ctrl+Z brings it back." + (Why == null ? "" : " After it: " + Why);
}

public static class OwnLibrary
{
    public const string SaveWord = "Save to library", SaveHelp = "Saves this text as the next version of its module. What uses an earlier one goes on with it.", SaveKey = "Ctrl+Shift+S";
    public const string RemoveHelp = "Takes this version out of the library. It can be brought back.", BackWord = "Bring back", BackHelp = "Brings this version back with its number and its text.";
    public const string Closed = "Solves that are closed cannot be looked into.", Again = "Press Remove once more to remove it.", NoName = "this text has no module line, so the library has no name for it";
    public const string WithdrawWord = "Take consent back", WithdrawHelp = "This module runs no more, and what it drew goes.", ReadWord = "Read and agree", ReadHelp = "Shows what this module asks for. Nothing runs before you agree.";

    public static string Called(string name, int number) => $"{name} version {number}";

    public static IReadOnlyList<LibraryModule> Of(JsonElement answer)
    {
        if (!answer.TryGetProperty("library", out JsonElement library) || library.ValueKind != JsonValueKind.Array) return Array.Empty<LibraryModule>();
        static string? Text(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement one) && one.ValueKind == JsonValueKind.String ? one.GetString() : null;
        static ConsentAsk? Consent(JsonElement of, string module) => of.TryGetProperty("consent", out JsonElement one) && one.ValueKind == JsonValueKind.Object ? ConsentAsk.Of(one, module) : null;
        return library.EnumerateArray().Select(one => new LibraryModule(Text(one, "name")!,
            one.GetProperty("versions").EnumerateArray().Select(version => new LibraryVersion(version.GetProperty("version").GetInt32(), Text(version, "digest")!, version.GetProperty("removed").GetBoolean(), Text(version, "reason"), Consent(version, Text(one, "name")!))).OrderBy(version => version.Number).ToArray(),
            one.GetProperty("used_by").EnumerateArray().Select(use => new LibraryUse(Text(use, "name")!, use.GetProperty("version").GetInt32(), use.GetProperty("on").GetInt32())).ToArray())).ToArray();
    }

    /// <summary>The newer versions that a text can take, by the answer to <c>{"do":"stands","text"}</c>.</summary>
    public static IReadOnlyList<ModuleTake> Takes(string answer)
    {
        if (answer.Length == 0) return Array.Empty<ModuleTake>();
        using JsonDocument told = JsonDocument.Parse(answer);
        if (!told.RootElement.TryGetProperty("take", out JsonElement takes) || takes.ValueKind != JsonValueKind.Array) return Array.Empty<ModuleTake>();
        return takes.EnumerateArray().Select(one => new ModuleTake(one.GetProperty("module").GetString()!, one.GetProperty("from").GetInt32(), one.GetProperty("to").GetInt32(), one.GetProperty("edit").GetProperty("start").GetInt32(), one.GetProperty("edit").GetProperty("end").GetInt32(),
            one.GetProperty("edit").GetProperty("text").GetString()!, one.TryGetProperty("reason", out JsonElement why) && why.ValueKind == JsonValueKind.String ? why.GetString() : null)).ToArray();
    }

    private static bool Same(string one, string other) => Bare(one).Equals(Bare(other), StringComparison.OrdinalIgnoreCase);
    private static string Bare(string digest) => digest.StartsWith("sha256:", StringComparison.Ordinal) ? digest[7..] : digest;

    /// <summary>What a text is in the library: "cycles, version 3; the newest is 4". Empty where its module is not there.</summary>
    public static string Line(IReadOnlyList<LibraryModule> library, string text, string digest)
    {
        if (OwnModules.NameOf(text) is not { } name || library.FirstOrDefault(one => one.Name == name) is not { } of) return "";
        LibraryVersion? here = of.Versions.LastOrDefault(one => Same(one.Digest, digest)), newest = of.Newest;
        string rest = newest == null ? "every version was removed" : here?.Number == newest.Number ? "the newest" : $"the newest is {newest.Number}";
        return here == null ? $"{name}, not in the library as it stands here; {rest}" : $"{name}, version {here.Number}{(here.Removed ? ", removed" : "")}; {rest}";
    }

    // A version in the list of modules. The consent for one of another author comes with its two presses.
    internal static IEnumerable<ModuleLine> Lines(IReadOnlyList<LibraryModule> library)
    {
        foreach (LibraryModule module in library)
            foreach (LibraryVersion one in module.Versions)
            {
                string called = Called(module.Name, one.Number), at = $"{module.Name}@{one.Number}"; var presses = new List<ModulePress>(); IReadOnlyList<string> uses = module.UsedBy(one.Number);
                if (one.Removed) { if (one.Why == null) presses.Add(new ModulePress(BackWord, JsonSerializer.Serialize(new { @do = "restore", name = module.Name, version = one.Number, digest = one.Digest }), called, null, BackHelp)); }
                else
                {
                    presses.Add(new ModulePress("Open", JsonSerializer.Serialize(new { @do = "text", module = at, digest = one.Digest }), called, null, "Opens this text in a new script. The version stays as it is."));
                    if (one.Consent is { Agreed: true, Withdrawn: false } given) presses.Add(new ModulePress(WithdrawWord, JsonSerializer.Serialize(new { @do = "withdraw", digest = given.Digest }), called, null, WithdrawHelp));
                    else if (one.Consent is { Sheet: not null } asks) presses.Add(new ModulePress(ReadWord, "", called, null, ReadHelp) { Consent = asks });
                    presses.Add(new ModulePress("Remove", JsonSerializer.Serialize(new { @do = "remove", name = one.Digest }), called, null, RemoveHelp));
                }
                string whose = one.Consent is { } by ? (by.Author is { Length: > 0 } author ? "by " + author : "by another author") + (by is { Agreed: true, Withdrawn: false } ? "" : by.Withdrawn ? ", your consent was taken back" : ", waits for your consent") : "your own module";
                string stands = one.Removed ? "removed" + (one.Why == null ? ", can be brought back" : "") : string.Join(" \u00b7 ", new[] { whose, one == module.Newest ? "the newest" : "", uses.Count > 0 ? "used by " + string.Join(", ", uses) : "", one.Why != null ? "cannot be used" : "" }.Where(part => part.Length > 0));
                yield return new ModuleLine(called, stands, one.Why ?? one.Consent?.Why, true, presses);
            }
    }

    /// <summary>What has to be known before a version goes: who uses it, and what nobody can look into.</summary>
    public static string BeforeRemoval(IReadOnlyList<LibraryModule> library, string digest)
    {
        foreach (LibraryModule module in library)
            if (module.Versions.FirstOrDefault(one => one.Digest == digest) is { } of && module.UsedBy(of.Number) is var uses)
                return (uses.Count > 0 ? $"{Called(module.Name, of.Number)} is used by {string.Join(", ", uses)}." : $"No module of the library uses {Called(module.Name, of.Number)}.") + $" {Closed} {Again}";
        return Again;
    }
}
