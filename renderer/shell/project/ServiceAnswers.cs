using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>A recording of the session: how many steps it has, and why it does not play now, or null.</summary>
internal sealed record ToldRecording(string Name, long Steps, string? Why);

/// <summary>The session's documents, all from one answer. Session is the live session's own log. Recordings is null while the
/// session has no recorder. Back: the documents that came back with the solve; Kept: the files beside its log that keep
/// what could not; Unread: why the last exit's texts were not read so far, or null. Keeping: why the unsaved documents cannot be
/// written into the solve's folder now, while it is open, or null.</summary>
internal sealed record ToldInventory(HeldDocument Session, string? Active, IReadOnlyList<HeldDocument> Documents, IReadOnlyList<ToldRecording>? Recordings,
    IReadOnlyList<string> Back, IReadOnlyList<string> Kept, string? Unread, string? Keeping = null)
{
    /// <summary>The names of the open documents whose kind this build does not know: they are left out of the list, and nothing else is.</summary>
    public IReadOnlyList<string> Unknown { get; init; } = Array.Empty<string>();
    /// <summary>P7: the box of the solve's files, and whether a look at the disk for them is under way.</summary>
    public IReadOnlyList<BoxFile> Box { get; init; } = Array.Empty<BoxFile>();
    public bool Looking { get; init; }
    /// <summary>Whether an open document stays as a tab, by its id.</summary>
    public IReadOnlyDictionary<string, bool> Pinned { get; init; } = new Dictionary<string, bool>();
}

/// <summary>What a row's own receipt says of the document that it was about: whether the row made it, and whether a close
/// dropped an unsaved text.</summary>
internal sealed record ToldRow(HeldDocument Of, bool Made, bool Discarded, string Without = "");

/// <summary>What an exit kept: the log that has every unsaved document, or null where the session converts to no log and keeps
/// every open document with the solve, how many documents were open, and the log that it could not write, with the reason.
/// NoLog: that the log which the solver chose is behind, with the reason: no log can be made of this solve, which keeps itself.
/// Where no log was chosen nothing is behind, and the exit has nothing to say.</summary>
internal sealed record ToldExit(string? File, long Documents, string? Unwritten, string? Why, bool Unconfirmed = false, string? NoLog = null);

/// <summary>What is unsaved now, as the host says it to an exit that was for another state: what the next exit has to say.</summary>
internal sealed record ToldUnsaved(string Opening, IReadOnlyList<UnsavedMark> Documents);

/// <summary>What an edit came to: the document as it is now, or the code of why nothing was done.</summary>
internal sealed record ToldEdit(HeldDocument? Made, string? Code);

/// <summary>A finished job's result as the host keeps it. Value is null where the host dropped it.</summary>
internal sealed record ToldResult(string Owner, ulong Job, string Row, string Command, string Request, string Type, string Digest, string Opening, JsonElement? Value);

/// <summary>What a compile or a check found: the document or the file, the digest and, of a document, the number of the text
/// that it read, the problems and, for a log, the checks that failed.</summary>
internal sealed record ToldFinding(string Of, string Digest, long? Edit, string? State, IReadOnlyList<string> Problems, IReadOnlyList<LogGate> Gates);

/// <summary>
/// The one reader of what the services' exports and rows answer (renderer/bridge/host/src/services.rs and results.rs, version
/// 1): the names of the host's fields are here and nowhere else in the window. An answer that has not every field it needs, or
/// whose text is not the one of its digest, reads as null, and nobody then acts on a part of it.
/// </summary>
internal static class ServiceAnswers
{
    public const string Unreadable = SessionFeed.Unreadable, NoText = "its bytes are no text";
    public const string Unconfirmed = ", but the disk did not confirm that it outlasts a power cut";
    public const string Stale = "KN5:stale.revision_changed", Busy = "KN7:busy.lane_full", Confirm = "KN5:input.confirmation_required";
    private const int Version = 1;
    // The code before a reason of the host, which is no word for the screen.
    private static readonly Regex Code = new(@"\A(?:[A-Z]{2}\d+:)?[a-z_]+(?:\.[a-z_]+)+:\s*", RegexOptions.CultureInvariant);

    public static string Plain(string? why) => Code.Replace(why ?? "", "");

    /// <summary>Whether the host did nothing, because the session shows something else by now than the call said.</summary>
    public static bool IsStale(string answer) => Read(answer, NoneOf) == Stale;

    /// <summary>What a row's own receipt says of its document, or null where it names none.</summary>
    public static ToldRow? Row(CommandReceipt? receipt) => receipt?.Document is not { } json ? null
        : Read(json, of => new ToldRow(Document(of, receipt.Opening), IsTrue(of, "made"), IsTrue(of, "discarded"), Without(of)));

    /// <summary>What the line of a saved file says beside its name: the solver's own texts and the closed locks that it leaves
    /// out, the locks that do not read, that no log can be made, and that the folder did not confirm the file, which was written
    /// and read back. Nothing where none of it is so.</summary>
    public static string Without(JsonElement of) =>
        Left(of, "left_out", ", without your words on solves and macros") + Left(of, "closed_locks", ", without its closed locks") + Left(of, "unread_locks", ", with closed locks that this version cannot read")
        + (NoLog(of) is { } none ? "; " + none : "") + Stays(of)
        + (of.TryGetProperty("unconfirmed", out var why) && why.ValueKind == JsonValueKind.String ? Unconfirmed : "");

    // P7.11: the notebooks and their pictures that are not in the log, by their names (c600-session, documents/travel.rs).
    private static string Stays(JsonElement of)
    {
        if (!of.TryGetProperty("stay", out var stay) || stay.ValueKind != JsonValueKind.Array || stay.GetArrayLength() == 0) return "";
        var names = stay.EnumerateArray().Select(one => one.GetProperty("picture").ValueKind == JsonValueKind.String ? $"{one.GetProperty("picture").GetString()} of {one.GetProperty("notebook").GetString()}" : one.GetProperty("notebook").GetString()).ToArray();
        return $"; not in it: {string.Join(", ", names.Take(3))}{(names.Length > 3 ? $" and {names.Length - 3} more" : "")}";
    }

    private static string Left(JsonElement of, string name, string words) =>
        of.TryGetProperty(name, out var left) && left.ValueKind == JsonValueKind.Number && left.TryGetInt64(out long count) && count > 0 ? $"{words} ({count})" : "";

    // No log can be made of a solve that is too long for one: the solve keeps everything itself, and the log that was chosen stays as it was.
    private static string? NoLog(JsonElement of, bool chosen = false) => of.TryGetProperty("no_log", out var why) && why.ValueKind == JsonValueKind.Object && why.GetProperty("file").GetString() is var file && (file != null || !chosen)
        ? (file != null ? $"`{file}` was not written" : "no log was written") + ": " + Plain(why.GetProperty("message").GetString()) : null;

    /// <summary>What an exit kept, by its own receipt, or null where that is not the answer of one.</summary>
    public static ToldExit? Exited(CommandReceipt? receipt) => receipt?.Document is not { } json ? null : Read(json, of =>
    {
        var file = of.GetProperty("file").GetString();
        // A log that was written has a digest, and nothing in it is unsaved. An exit without a log, which the host refuses where it cannot
        // keep the texts with the solve, tells of no log at all: none that was written, and none that was not.
        if (of.GetProperty("document").GetString() != SessionServices.SessionId || (file != null ? Digest(of) == null || of.GetProperty("dirty").GetBoolean()
            : Digest(of) != null || IsTrue(of, "dirty") || of.GetProperty("unwritten").ValueKind != JsonValueKind.Null))
        {
            return null;
        }
        bool unconfirmed = of.TryGetProperty("unconfirmed", out var unc) && unc.ValueKind == JsonValueKind.String;
        return of.GetProperty("unwritten") is { ValueKind: JsonValueKind.Object } left
            ? new ToldExit(file, of.GetProperty("documents").GetInt64(), left.GetProperty("file").GetString()!, Plain(left.GetProperty("message").GetString()), unconfirmed)
            : new ToldExit(file, of.GetProperty("documents").GetInt64(), null, null, unconfirmed, NoLog(of, true));
    });

    /// <summary>Whether a Save As or an export did nothing because the file that it names is there, and nobody said that it goes.</summary>
    public static bool IsThere(string? answer) => answer != null && Read(answer, root => root.GetProperty("status") is var status && status.GetProperty("name").GetString() == "refused"
        && status.GetProperty("error").GetProperty("code").GetString() == Confirm && IsTrue(root, "exists") ? Confirm : null) != null;

    /// <summary>What is unsaved now, by the answer of an exit that was for another state, or null where the answer is none of that.</summary>
    public static ToldUnsaved? Unsaved(string? answer) => answer == null ? null : Read(answer, root =>
    {
        if (NoneOf(root) != Stale || root.GetProperty("current") is not { ValueKind: JsonValueKind.Array } current)
        {
            return null;
        }
        return new ToldUnsaved(Opening(root), current.EnumerateArray().Select(one =>
            new UnsavedMark(one.GetProperty("document").GetString() ?? throw new FormatException("no document"), one.GetProperty("number").GetInt64(), one.GetProperty("edit").GetInt64())).ToArray());
    });

    /// <summary>What became of an edit.</summary>
    public static ToldEdit? Edited(string answer) => Read(answer, root => NoneOf(root) is { } code ? new ToldEdit(null, code) : new ToldEdit(Document(Checked(root), Opening(root)), null));

    /// <summary>An argument that a receipt's row was given as a text, or null.</summary>
    public static string? Given(CommandReceipt receipt, string name) =>
        receipt.Args is { } args ? Read(args, given => given.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null) : null;

    /// <summary>The reason of each service that is absent, by its name.</summary>
    public static IReadOnlyDictionary<string, string>? Services(string answer) => Read(answer, root => Checked(root).GetProperty("services").EnumerateObject()
        .Where(service => service.Value.ValueKind == JsonValueKind.Object).ToDictionary(service => service.Name, service => Plain(service.Value.GetProperty("message").GetString())));

    /// <summary>The session's name of a folder that was opened to it.</summary>
    public static string? Folder(string answer) => Read(answer, root => Checked(root).GetProperty("folder").GetString());

    /// <summary>The session's documents and recordings. Two documents of one name or one number are no answer.</summary>
    public static ToldInventory? Inventory(string answer) => Read(answer, root =>
    {
        var opening = Opening(Checked(root));
        var listed = root.GetProperty("documents").EnumerateArray().ToArray();
        // A later version may have a kind of its own. Its documents are left out by name, and every other one stays.
        var unknown = listed.Where(one => Kind(one) == null && one.GetProperty("document").GetString() != SessionServices.SessionId).ToArray();
        var documents = listed.Except(unknown).Select(one => Document(one, opening)).ToArray();
        if (documents.Any(one => one.Kind == DocumentKind.Session) || documents.DistinctBy(one => one.Id).Count() < documents.Length || documents.DistinctBy(one => one.Number).Count() < documents.Length)
        {
            return null;
        }
        var recordings = root.GetProperty("recordings") is { ValueKind: JsonValueKind.Array } rows ? rows.EnumerateArray().Select(row => new ToldRecording(row.GetProperty("name").GetString()!,
            row.GetProperty("steps").GetInt64(), row.GetProperty("playable").GetBoolean() ? null : Plain(row.GetProperty("why").GetProperty("message").GetString()))).ToArray() : null;
        var drafts = root.GetProperty("drafts");
        string[] Names(string of) => drafts.GetProperty(of).EnumerateArray().Select(name => name.GetString()!).ToArray();
        var unread = drafts.GetProperty("unread") is { ValueKind: JsonValueKind.Object } why ? Plain(why.GetProperty("message").GetString()) : null;
        return new ToldInventory(Session(opening, root.GetProperty("session_file").GetString()), root.GetProperty("active").GetString(), documents, recordings, Names("back"), Names("kept"), unread,
            root.TryGetProperty("keeping", out var keeping) && keeping.ValueKind == JsonValueKind.Object ? Plain(keeping.GetProperty("message").GetString()) : null)
        {
            Unknown = unknown.Select(one => one.GetProperty("file").GetString() ?? one.GetProperty("document").GetString()!).ToArray(),
            Box = root.TryGetProperty("box", out var box) && box.ValueKind == JsonValueKind.Array ? box.EnumerateArray().Select(Boxed).ToArray() : Array.Empty<BoxFile>(),
            Looking = IsTrue(root, "looking"),
            Pinned = listed.Where(one => one.TryGetProperty("pinned", out _)).ToDictionary(one => one.GetProperty("document").GetString()!, one => IsTrue(one, "pinned")),
        };
    });

    // A file of the box. `there` and the pictures are of the last look, and null where none has seen them.
    private static BoxFile Boxed(JsonElement of)
    {
        string? Word(string name) => of.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
        bool? there = of.TryGetProperty("there", out var seen) && seen.ValueKind is JsonValueKind.True or JsonValueKind.False ? seen.GetBoolean() : null;
        var pictures = of.TryGetProperty("pictures", out var rows) && rows.ValueKind == JsonValueKind.Array
            ? rows.EnumerateArray().Select(one => new BoxPicture(one.GetProperty("cell").GetString()!, one.GetProperty("name").GetString()!, one.GetProperty("bytes").GetInt64())).ToArray() : Array.Empty<BoxPicture>();
        return new BoxFile(of.GetProperty("file").GetString() ?? throw new FormatException("no file"), Word("shelf"), IsTrue(of, "pinned")) { Kind = Kind(of), Document = Word("document"), There = there, Pictures = pictures };
    }

    /// <summary>The live session's own log, as a call about it names it.</summary>
    public static HeldDocument Session(string opening, string? file) => new(SessionServices.SessionId, DocumentKind.Session, file, null, "", false) { Opening = opening };

    /// <summary>A listed document with its text, or null where the answer is of another state of it, or its text is not the one of
    /// its digest.</summary>
    public static HeldDocument? Contents(string answer, HeldDocument listed) => Read(answer, root =>
    {
        var text = Checked(root).GetProperty("contents").GetString();
        return Document(root, Opening(root)) == listed && (text != null) == (listed.Unreadable == null) && (text == null || Hash(text) == listed.Digest) ? listed with { Text = text } : null;
    });

    /// <summary>A listed document with its text and, where its file has another one, that one (m6h_document_file): how it stands to
    /// its file is what this look found. Null where the answer is of another state of the document's text, or a text is not the one
    /// of its digest.</summary>
    public static HeldDocument? WithFile(string answer, HeldDocument listed) => Read(answer, root =>
    {
        var now = Document(Checked(root), Opening(root));
        if (Contents(answer, now) is not { } held || !held.Is(listed) || (held.Edit, held.Digest) != (listed.Edit, listed.Digest))
        {
            return null;
        }
        if (now.Place != HeldDocument.Changed)
        {
            return held;
        }
        var disk = root.GetProperty("disk");
        var version = new DiskVersion(Digest(disk) ?? throw new FormatException("no digest"), disk.GetProperty("contents").GetString());
        return version.Text == null || Hash(version.Text) == version.Digest ? held with { Disk = version } : null;
    });

    /// <summary>What became of the solver's choice between a document's text and its file's: the document with its text.</summary>
    public static ToldEdit? Chosen(string answer) => Read(answer, root => NoneOf(root) is { } code ? new ToldEdit(null, code)
        : Contents(answer, Document(Checked(root), Opening(root))) is { } made ? new ToldEdit(made, null) : null);

    /// <summary>The digest of a text's bytes.</summary>
    public static string Hash(string text) => Magic600.Chrome.Document.Hash(Encoding.UTF8.GetBytes(text));

    /// <summary>The names of the views that have a source. Global and Local have none and always stay.</summary>
    public static IReadOnlyList<string>? Views(string answer) => Read(answer, root => Checked(root).GetProperty("views").EnumerateArray()
        .Where(view => view.GetProperty("source").ValueKind != JsonValueKind.Null).Select(view => view.GetProperty("view").GetString()!).ToArray());

    /// <summary>The result that a job's receipt names, or null where the host has none.</summary>
    public static ToldResult? Result(string answer) => Read(answer, root => root.ValueKind != JsonValueKind.Object ? null : new ToldResult(Checked(root).GetProperty("owner").GetString()!,
        root.GetProperty("job").GetUInt64(), root.GetProperty("row").GetString()!, root.GetProperty("command").GetString()!, root.GetProperty("request").GetString()!, root.GetProperty("type").GetString()!,
        root.GetProperty("digest").GetString()!, Opening(root), !root.GetProperty("dropped").GetBoolean() && root.GetProperty("value") is { ValueKind: JsonValueKind.Object } value ? value.Clone() : null));

    /// <summary>What a compile or a check found. One that did not pass says so even when it names no problem.</summary>
    public static ToldFinding? Found(JsonElement value, string of) => Read(value.GetRawText(), root =>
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
                problems.Add(Where(problem) + message);
            }
        }
        if (problems.Count + gates.Count == 0 && !root.GetProperty("passed").GetBoolean())
        {
            problems.Add(CompileLamp.Problems.Word());
        }
        return Digest(root) is { } digest ? new ToldFinding(root.GetProperty(of).GetString()!, digest, root.TryGetProperty("edit", out var edit) ? edit.GetInt64() : null, root.GetProperty("state").GetString(), problems, gates) : null;
    });

    // P7.12: a problem of a notebook has its cell, and one of a text its line.
    private static string Where(JsonElement problem)
    {
        string At(string name) => problem.TryGetProperty(name, out var at) && at.ValueKind == JsonValueKind.Number ? $"{name} {at.GetInt64()}" : "";
        var at = string.Join(", ", new[] { At("cell"), At("line") }.Where(one => one.Length > 0));
        return at.Length > 0 ? at + ": " : "";
    }

    /// <summary>The file that an export wrote, with its format.</summary>
    public static (string Format, string File)? Exported(JsonElement value) =>
        Read(value.GetRawText(), root => new[] { root.GetProperty("format").GetString()!, root.GetProperty("file").GetString()! }) is [var format, var file] ? (format, file) : null;

    // The live session has a name and a file, and a digest only where its log was written.
    private static HeldDocument Document(JsonElement of, string opening)
    {
        var id = of.GetProperty("document").GetString() ?? throw new FormatException("no document");
        var file = of.GetProperty("file").GetString();
        if (id == SessionServices.SessionId)
        {
            return Session(opening, file) with { Digest = Digest(of) ?? "", Dirty = IsTrue(of, "dirty") };
        }
        var kind = Kind(of) ?? throw new FormatException("no kind of document");
        var place = of.TryGetProperty("place", out var told) && told.ValueKind == JsonValueKind.Object ? told : default(JsonElement?);
        return new HeldDocument(id, kind, file, null, Digest(of) ?? throw new FormatException("no digest"), of.GetProperty("dirty").GetBoolean())
        {
            Place = place?.GetProperty("state").GetString(), Where = Spoken(place?.GetProperty("path").GetString()), Detached = of.TryGetProperty("detached", out var name) ? name.GetString() : null,
            Opening = opening, Number = of.GetProperty("number").GetInt64(), Edit = of.GetProperty("edit").GetInt64(), Unreadable = of.GetProperty("readable").GetBoolean() ? null : NoText,
        };
    }

    // The kind of a document or a file of the box, or null for one that this build does not know.
    private static DocumentKind? Kind(JsonElement of) => of.GetProperty("kind").GetString() switch
    {
        "log" => DocumentKind.Log,
        "script" => DocumentKind.Script,
        "notebook" => DocumentKind.Notebook,
        _ => null,
    };

    // A whole path as a person writes it: without the mark that Windows' own long form begins with.
    private static string? Spoken(string? path) => path == null || !path.StartsWith(@"\\?\", StringComparison.Ordinal) ? path
        : path.StartsWith(@"\\?\UNC\", StringComparison.Ordinal) ? @"\\" + path[8..] : path[4..];

    private static string Opening(JsonElement of) => of.GetProperty("opening").GetString() is { Length: > 0 } opening ? opening : throw new FormatException("no opening");

    // The code of an answer that says that nothing was done, or null.
    private static string? NoneOf(JsonElement root) => root.TryGetProperty("code", out var code) ? code.GetString() : null;

    private static bool IsTrue(JsonElement of, string field) => of.TryGetProperty(field, out var value) && value.ValueKind == JsonValueKind.True;

    private static string? Digest(JsonElement of) => of.GetProperty("sha256").GetString() is { Length: 64 } text && text.All(char.IsAsciiHexDigitLower) ? text : null;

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
