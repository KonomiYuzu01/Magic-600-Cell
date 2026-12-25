using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>One opening of a solve, as every answer of the host names it: the session and its engine's epoch, whose number is
/// kept as it is written. The host gives no epoch twice, so a solve that is opened again has another opening.</summary>
internal readonly record struct Opening(string Session, string Epoch);

/// <summary>What the host says of one document (rust/c600-session/src/documents.rs, DocumentStore::told). Instance is this
/// opening of the document: one that takes its name later has another. Edit is the number of its text, which no other text
/// of the same opening has. The live session has no text of its own, so it has neither. Made, in a row's own answer alone:
/// the row made the document and did not find it open.</summary>
internal sealed record ToldDocument(string Id, string Instance, DocumentKind Kind, string? File, string Digest, long Edit, bool Dirty, bool Readable, bool Made);

/// <summary>A recording of the session: how many steps it has, and why it does not play now, or null.</summary>
internal sealed record ToldRecording(string Name, long Steps, string? Why);

/// <summary>The session's documents, all from one answer. Recordings is null while the session has no recorder.</summary>
internal sealed record ToldInventory(Opening Of, string? Active, IReadOnlyList<ToldDocument> Documents, IReadOnlyList<ToldRecording>? Recordings);

/// <summary>What an exit answered: the log of the session that it could not write, and why, or null for both. Every unsaved
/// document is in the other one then.</summary>
internal sealed record ToldExit(string? Unwritten, string? Why);

/// <summary>A finished job's result as the host keeps it. Value is null where the host dropped it.</summary>
internal sealed record ToldResult(string Owner, ulong Job, string Row, string Command, string Request, string Type, string Digest, Opening Of, JsonElement? Value);

/// <summary>
/// The one reader of what the services' exports and rows answer (renderer/bridge/host/src/services.rs and results.rs, version
/// 1): the names of the host's fields are here and nowhere else in the window. An answer that has not every field it needs
/// reads as null, and nobody then acts on a part of it.
/// </summary>
internal static class ServiceAnswers
{
    public const string Unreadable = "the session's answer does not read", NoText = "its bytes are no text";
    private const int Version = 1;
    // The code before a reason of the host, which is no word for the screen.
    private static readonly Regex Code = new(@"\A(?:[A-Z]{2}\d+:)?[a-z_]+(?:\.[a-z_]+)+:\s*", RegexOptions.CultureInvariant);

    public static string Plain(string? why) => Code.Replace(why ?? "", "");

    /// <summary>The opening that a receipt leaves the session at.</summary>
    public static Opening Of(CommandReceipt receipt) => new(receipt.Session, receipt.Epoch);

    /// <summary>The document that a row was about, by its own receipt, or null where the receipt names none.</summary>
    public static ToldDocument? Outcome(CommandReceipt? receipt) => receipt?.Document is { } json ? Read(json, Document) : null;

    /// <summary>What an exit wrote, by its own receipt, or null where that is not the answer of one.</summary>
    public static ToldExit? Exited(CommandReceipt? receipt) => receipt?.Document is not { } json ? null : Read(json, of =>
        of.GetProperty("document").GetString() != SessionServices.SessionId || of.GetProperty("documents").GetInt64() < 0 ? null
        : of.GetProperty("unwritten") is { ValueKind: JsonValueKind.Object } left ? new ToldExit(left.GetProperty("file").GetString()!, Plain(left.GetProperty("message").GetString())) : new ToldExit(null, null));

    /// <summary>An argument that a receipt's row was given as a text, or null.</summary>
    public static string? Given(CommandReceipt receipt, string name) =>
        receipt.Args is { } args ? Read(args, given => given.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null) : null;

    /// <summary>The reason of each service that is absent, by its name.</summary>
    public static IReadOnlyDictionary<string, string>? Services(string answer) => Read(answer, root => Checked(root).GetProperty("services").EnumerateObject()
        .Where(service => service.Value.ValueKind == JsonValueKind.Object).ToDictionary(service => service.Name, service => Plain(service.Value.GetProperty("message").GetString())));

    /// <summary>The session's name of a folder that was opened to it.</summary>
    public static string? Folder(string answer) => Read(answer, root => Checked(root).GetProperty("folder").GetString());

    /// <summary>The session's documents and recordings. Two documents of one name or one instance are no answer.</summary>
    public static ToldInventory? Inventory(string answer) => Read(answer, root =>
    {
        var documents = Checked(root).GetProperty("documents").EnumerateArray().Select(Document).ToArray();
        if (documents.Any(one => one is null or { Kind: DocumentKind.Session })
            || documents.DistinctBy(one => one!.Id).Count() < documents.Length || documents.DistinctBy(one => one!.Instance).Count() < documents.Length)
        {
            return null;
        }
        var recordings = root.GetProperty("recordings") is { ValueKind: JsonValueKind.Array } rows ? rows.EnumerateArray().Select(row => new ToldRecording(row.GetProperty("name").GetString()!,
            row.GetProperty("steps").GetInt64(), row.GetProperty("playable").GetBoolean() ? null : Plain(row.GetProperty("why").GetProperty("message").GetString()))).ToArray() : null;
        return new ToldInventory(OpeningOf(root), root.GetProperty("active").GetString(), documents!, recordings);
    });

    /// <summary>One document and its text, which is null when its bytes are none.</summary>
    public static (ToldDocument Document, string? Text)? Contents(string answer) =>
        Read(answer, root => Document(Checked(root)) is { } told && root.GetProperty("contents").GetString() is var text && told.Readable == (text != null) ? new Pair(told, text) : null) is { } pair
            ? (pair.Document, pair.Text) : null;

    private sealed record Pair(ToldDocument Document, string? Text);

    /// <summary>The names of the views that have a source. Global and Local have none and always stay.</summary>
    public static IReadOnlyList<string>? Views(string answer) => Read(answer, root => Checked(root).GetProperty("views").EnumerateArray()
        .Where(view => view.GetProperty("source").ValueKind != JsonValueKind.Null).Select(view => view.GetProperty("view").GetString()!).ToArray());

    /// <summary>The result that a job's receipt names, or null where the host has none.</summary>
    public static ToldResult? Result(string answer) => Read(answer, root => root.ValueKind != JsonValueKind.Object ? null : new ToldResult(Checked(root).GetProperty("owner").GetString()!,
        root.GetProperty("job").GetUInt64(), root.GetProperty("row").GetString()!, root.GetProperty("command").GetString()!, root.GetProperty("request").GetString()!, root.GetProperty("type").GetString()!,
        root.GetProperty("digest").GetString()!, OpeningOf(root), !root.GetProperty("dropped").GetBoolean() && root.GetProperty("value") is { ValueKind: JsonValueKind.Object } value ? value.Clone() : null));

    /// <summary>What a compile or a check found: the document or the file, the digest of the bytes that it read, the problems
    /// and, for a log, the checks that failed. One that did not pass says so even when it names no problem.</summary>
    public static (string Of, string Digest, string? State, IReadOnlyList<string> Problems, IReadOnlyList<LogGate> Gates)? Found(JsonElement value, string of) =>
        Read(value.GetRawText(), root =>
        {
            var problems = new List<string>();
            var gates = new List<LogGate>();
            foreach (var problem in root.GetProperty("problems").EnumerateArray())
            {
                var message = Plain(problem.GetProperty("message").GetString());
                if (problem.TryGetProperty("gate", out var gate))
                {
                    gates.Add(new LogGate(gate.GetString()!, false, message));
                }
                else
                {
                    problems.Add(message);
                }
            }
            if (problems.Count + gates.Count == 0 && !root.GetProperty("passed").GetBoolean())
            {
                problems.Add(CompileLamp.Problems.Word());
            }
            return IsDigest(root.GetProperty("sha256").GetString()) is { } digest
                ? new Finding(root.GetProperty(of).GetString()!, digest, root.GetProperty("state").GetString(), problems, gates) : null;
        }) is { } found ? (found.Of, found.Digest, found.State, found.Problems, found.Gates) : null;

    private sealed record Finding(string Of, string Digest, string? State, IReadOnlyList<string> Problems, IReadOnlyList<LogGate> Gates);

    /// <summary>The file that an export wrote, with its format.</summary>
    public static (string Format, string File)? Exported(JsonElement value) =>
        Read(value.GetRawText(), root => new[] { root.GetProperty("format").GetString()!, root.GetProperty("file").GetString()! }) is [var format, var file] ? (format, file) : null;

    // The live session has a name and a file, and no text.
    private static ToldDocument? Document(JsonElement of)
    {
        var id = of.GetProperty("document").GetString();
        var file = of.GetProperty("file").GetString();
        var made = of.TryGetProperty("made", out var given) && given.GetBoolean();
        if (id == null)
        {
            return null;
        }
        return id == SessionServices.SessionId ? new ToldDocument(id, "", DocumentKind.Session, file, "", 0, false, true, made)
            : new ToldDocument(id, of.GetProperty("number").GetInt64().ToString(CultureInfo.InvariantCulture), of.GetProperty("kind").GetString() switch
            {
                "log" => DocumentKind.Log,
                "script" => DocumentKind.Script,
                _ => throw new FormatException("no kind of document"),
            }, file, IsDigest(of.GetProperty("sha256").GetString()) ?? throw new FormatException("no digest"), of.GetProperty("edit").GetInt64(), of.GetProperty("dirty").GetBoolean(),
                of.GetProperty("readable").GetBoolean(), made);
    }

    private static Opening OpeningOf(JsonElement of) => new(of.GetProperty("session").GetString() ?? throw new FormatException("no session"), of.GetProperty("epoch").GetRawText());

    private static string? IsDigest(string? text) => text is { Length: 64 } && text.All(char.IsAsciiHexDigitLower) ? text : null;

    private static JsonElement Checked(JsonElement root) => root.GetProperty("version").GetInt32() == Version ? root : throw new FormatException("another version");

    private static T? Read<T>(string answer, Func<JsonElement, T?> read) where T : class
    {
        try
        {
            using var document = JsonDocument.Parse(answer);
            return read(document.RootElement);
        }
        catch (Exception wrong) when (wrong is JsonException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            return null;
        }
    }
}
