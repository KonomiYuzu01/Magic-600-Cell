using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 P4-30: what the system's file dialog is asked for.
public enum FileAsk { Open, OpenMany, Folder, Save }

// K2 M9: a file inside an opened folder or the unit's `files`, shown by its bare name alone (no path).
public sealed record FolderFile(string Name, string Relative);

// A kind of file that the dialog offers, by the endings of its files' names. A new file gets the first one.
public sealed record FileKind(string Words, params string[] Endings);

public sealed record FileQuestion(FileAsk Ask, string Title, string? Name = null, params FileKind[] Kinds)
{
    // The file that a path names: a new one whose name has none of the endings gets that of the kind chosen in the dialog.
    public string Named(string path, int kind) =>
        Ask != FileAsk.Save || Kinds.Length == 0 || Kinds.Any(one => one.Endings.Any(end => path.EndsWith(end, StringComparison.OrdinalIgnoreCase)))
            ? path : path + Kinds[Math.Clamp(kind, 0, Kinds.Length - 1)].Endings[0];
}

// K2, run 1 (F1): where no file dialog shows, the row's own line in the palette takes the path. Folder: the one folder that paths are
// in, or null where they are full ones. Resolve: the asker's own reading of a path, and whether its file must be there.
public sealed record TypedPath(string Command, FileQuestion Question, Action<IReadOnlyList<string>> Chosen, string? Folder = null, Func<string, bool, (string? Path, string? Why)>? Resolve = null)
{
    public string Line => PaletteModel.Entry(Command);

    public string Words
    {
        get
        {
            string what = Question.Ask switch { FileAsk.Folder => "the folder", FileAsk.OpenMany => "one file", _ => "the file" };
            string name = Question.Name ?? "name" + (Question.Kinds.Length > 0 ? Question.Kinds[0].Endings[0] : "");
            return Folder == null ? $"Type the full path of {what}, then Enter." : $"Type the path of {what}, as in {Path.GetFileName(Path.TrimEndingDirectorySeparator(Folder))}/{name}, then Enter.";
        }
    }

    // What a line of the palette gives after the row, or null where it is another line.
    public string? Of(string line) => line.StartsWith(Line.TrimEnd(), StringComparison.Ordinal) && line[(Line.Length - 1)..] is var rest && (rest.Length == 0 || rest[0] == ' ') ? rest.Trim() : null;

    // The path for these words, or why there is none.
    public (string? Path, string? Why) Read(string typed)
    {
        bool there = Question.Ask is FileAsk.Open or FileAsk.OpenMany;
        return Resolve?.Invoke(typed, there) ?? FileChoice.ResolveTyped(Folder, null, typed, Folder != null, there);
    }

    public void Take(string path) => Chosen(new[] { Question.Named(path, 0) });
}

// K2 P4-30: the window's one way to the system's file dialog, without the dialog itself (renderer/shell/project/FileDialogs.cs).
// One dialog stands at a time, since the window goes on behind it: a second request is refused and opens none. An answer
// counts once, and a cancel does nothing. The next dialog starts in the folder that was used last.
public sealed class FileChoice
{
    public const string Standing = "a file dialog is open: answer that one first";
    public const string NoDialog = "no file dialog shows here, so type the path";

    // Shows the dialog in a folder. Why it does not show, or null: its answer comes later, on the window's thread, with the
    // paths and the kind chosen, or with no path where it was cancelled.
    public delegate string? Showing(FileQuestion question, string? folder, Action<IReadOnlyList<string>, int> answer);

    private readonly Showing show;
    private readonly Action<string>? keep;
    private object? standing;
    private bool leaving, waited;
    public string? Folder { get; private set; }
    /// <summary>Whether the system's dialog itself asked about the file that it answers with, so that it may be replaced: true only while a Save's answer is taken, for the path as
    /// the dialog gave it and a file that is there then. One that comes later was not asked about.</summary>
    public bool DialogConfirmed { get; private set; }

    public FileChoice(Showing show, string? folder = null, Action<string>? keep = null) => (this.show, Folder, this.keep) = (show, folder, keep);

    // How long a dialog that is asked to close has for its answer, in steps of `later`.
    public const int Patience = 20;

    // Whether the window can go now. The engine does not end well over a dialog or its thread, so a dialog that stands is asked to
    // close first (`close` says whether it was up), and `again` runs once, a step after its answer or when its time is over. A
    // question of the dialog's own may take the first request, so one that still stands in the middle of its time is asked once more.
    // Each later close asks it anew.
    public bool Leaves(Action again, Func<bool> close, Action<Action> later)
    {
        void Wait(int left, bool asked)
        {
            if (left == 0)
            {
                (leaving, waited) = (false, standing != null);
                again();
                return;
            }
            if (standing != null && (!asked || left == Patience / 2)) asked = close();
            later(() => Wait(Math.Min(left - 1, standing != null ? left : 1), asked));
        }
        if (!leaving && (standing == null || waited)) { waited = false; return true; }
        if (!leaving) { leaving = true; Wait(Patience, false); }
        return false;
    }

    // The window goes: what a dialog still answers is for nobody. Until then it is the solver's, who may have stayed.
    public void Drop() => (standing, waited) = (null, false);

    // Asks for files. Why no dialog opens, or null.
    public string? Ask(FileQuestion question, Action<IReadOnlyList<string>> chosen)
    {
        if (standing != null) return Standing;
        object mine = standing = new object();
        string? why = show(question, Folder, (paths, kind) =>
        {
            if (!ReferenceEquals(standing, mine)) return;
            (standing, waited) = (null, false);
            if (paths.Count == 0) return;
            string? used = question.Ask == FileAsk.Folder ? paths[0] : Path.GetDirectoryName(paths[0]);
            if (!string.IsNullOrEmpty(used) && used != Folder) keep?.Invoke(Folder = used);
            string[] named = paths.Select(path => question.Named(path, kind)).ToArray();
            DialogConfirmed = question.Ask == FileAsk.Save && named.Length == 1 && string.Equals(named[0], paths[0], PathOrder) && File.Exists(named[0]);
            try { chosen(named); }
            finally { DialogConfirmed = false; }
        });
        if (why != null) standing = null;
        return why;
    }

    // --- K2 M9: safe typed paths and folder listing (relative to a root in a unit or when a relative name is given) ---

    private static readonly StringComparison PathOrder = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;

    /// <summary>Whether a path segment names a Windows reserved device (CON, NUL, COM1, LPT1, etc., with or without ending).</summary>
    public static bool IsDeviceName(string segment)
    {
        string trimmed = segment.TrimEnd(' ', '.');
        if (trimmed.Length == 0) return false;
        int dot = trimmed.IndexOf('.');
        string stem = (dot < 0 ? trimmed : trimmed[..dot]).TrimEnd(' ').ToUpperInvariant();
        if (stem is "CON" or "PRN" or "AUX" or "NUL" or "CONIN$" or "CONOUT$" or "CLOCK$") return true;
        return stem.Length == 4 && (stem.StartsWith("COM", StringComparison.Ordinal) || stem.StartsWith("LPT", StringComparison.Ordinal))
            && stem[3] is >= '0' and <= '9';
    }

    /// <summary>Whether an existing path is a symbolic link or directory junction; fails closed on unreadable metadata.</summary>
    public static bool IsLink(string path)
    {
        try
        {
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) return true;
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { return false; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return true; }
        try
        {
            return File.ResolveLinkTarget(path, true) != null;
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { return false; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return true; }
    }

    /// <summary>Resolves a relative name strictly inside <paramref name="root"/>, refusing `..`, drives, rooted/UNC/device
    /// paths, Windows device names and links. <paramref name="prefix"/> strips a single leading folder name such as `files`.</summary>
    public static (string? Full, string? Relative, string? Why) ResolveIn(string root, string? typed, string? prefix = null, bool mustExist = false, Func<string, bool>? isLink = null)
    {
        string path = Unquote(typed);
        if (path.Length == 0) return (null, null, "give a path");
        if (path.Any(c => c < 32 || c is ':' or '*' or '?' or '"' or '<' or '>' or '|'))
            return (null, null, path.Contains(':') ? "a drive or colon is not allowed here" : "that path is not allowed");
        if (path[0] is '/' or '\\' || Path.IsPathRooted(path)) return (null, null, "a path outside the folder is not allowed");
        string[] raw = path.Split(new[] { '/', '\\' }, StringSplitOptions.None);
        if (raw.Any(s => s.Length == 0 || s is "." or "..")) return (null, null, "a parent folder is not allowed");
        // Windows drops them, so the file would be another than the one named.
        if (raw.Any(s => s[^1] is '.' or ' ')) return (null, null, "a name may not end in a dot or a space");
        if (raw.Any(IsDeviceName)) return (null, null, "a device name is not allowed");
        string[] parts = prefix != null && raw.Length > 0 && string.Equals(raw[0], prefix, PathOrder) ? raw[1..] : raw;
        if (parts.Length == 0) return (null, null, "give a file name");
        string baseDir = Path.TrimEndingDirectorySeparator(Path.GetFullPath(root));
        if (!Directory.Exists(baseDir)) return (null, null, "the folder is not there");
        Func<string, bool> linkCheck = isLink ?? IsLink;
        string cur = baseDir;
        foreach (string part in parts)
        {
            cur = Path.Combine(cur, part);
            if (linkCheck(cur)) return (null, null, "a link is not allowed");
        }
        string full = Path.GetFullPath(cur);
        if (!full.StartsWith(baseDir + Path.DirectorySeparatorChar, PathOrder)) return (null, null, "a path outside the folder is not allowed");
        if (mustExist)
        {
            if (Directory.Exists(full)) return (null, null, "choose a file, not a folder");
            if (!File.Exists(full)) return (null, null, "not found");
        }
        return (full, string.Join('/', parts), null);
    }

    /// <summary>Resolves a typed path for a research row: strictly inside <paramref name="unitRoot"/> in a unit, or any full
    /// path (and safe relative paths inside <paramref name="openRoot"/>) outside a unit.</summary>
    public static (string? Full, string? Why) ResolveTyped(string? unitRoot, string? openRoot, string? typed, bool unitMode, bool mustExist = false, Func<string, bool>? isLink = null)
    {
        if (unitMode)
        {
            if (string.IsNullOrWhiteSpace(unitRoot)) return (null, "no `files` folder is open in this unit");
            var (full, _, why) = ResolveIn(unitRoot, typed, Path.GetFileName(Path.TrimEndingDirectorySeparator(unitRoot)), mustExist, isLink);
            return (full, why);
        }
        string path = Unquote(typed);
        if (path.Length == 0) return (null, "give a path");
        if (path.Any(c => c < 32)) return (null, "that path is not allowed");
        if (path.StartsWith(@"\\.\", StringComparison.Ordinal) || path.StartsWith("//./", StringComparison.Ordinal)) return (null, "a device name is not allowed");
        if (Path.IsPathFullyQualified(path))
        {
            string? root = Path.GetPathRoot(path);
            string tail = root != null && path.Length > root.Length ? path[root.Length..] : "";
            if (tail.Split(new[] { '/', '\\' }, StringSplitOptions.RemoveEmptyEntries).Any(IsDeviceName)) return (null, "a device name is not allowed");
            string full = Path.GetFullPath(path);
            if (mustExist)
            {
                if (Directory.Exists(full)) return (null, "choose a file, not a folder");
                if (!File.Exists(full)) return (null, "not found");
            }
            return (full, null);
        }
        if (string.IsNullOrWhiteSpace(openRoot)) return (null, "give a full path");
        var (relFull, _, relWhy) = ResolveIn(openRoot, path, null, mustExist, isLink);
        return (relFull, relWhy);
    }

    /// <summary>Lists regular non-link files inside <paramref name="root"/> by bare file name (never a full path), skipping
    /// hidden and session internal folders.</summary>
    public static IReadOnlyList<FolderFile> ListFiles(string? root, int limit = 64, Func<string, bool>? isLink = null)
    {
        if (string.IsNullOrWhiteSpace(root) || !Directory.Exists(root)) return Array.Empty<FolderFile>();
        Func<string, bool> linkCheck = isLink ?? IsLink;
        string baseDir = Path.TrimEndingDirectorySeparator(Path.GetFullPath(root));
        var found = new List<FolderFile>();
        var pending = new Queue<(string Dir, string Rel)>();
        pending.Enqueue((baseDir, ""));
        while (pending.Count > 0 && found.Count < limit)
        {
            var (dir, rel) = pending.Dequeue();
            try
            {
                foreach (string file in Directory.GetFiles(dir).OrderBy(p => p, StringComparer.OrdinalIgnoreCase))
                {
                    if (found.Count >= limit) break;
                    string name = Path.GetFileName(file);
                    if (name is "journal" or "lock" || name.StartsWith('.') || IsDeviceName(name) || linkCheck(file)) continue;
                    found.Add(new FolderFile(name, rel.Length == 0 ? name : rel + "/" + name));
                }
                foreach (string sub in Directory.GetDirectories(dir).OrderBy(p => p, StringComparer.OrdinalIgnoreCase))
                {
                    string name = Path.GetFileName(sub);
                    if (name.StartsWith('.') || name == "objects" || IsDeviceName(name) || linkCheck(sub)) continue;
                    if (name == "research" && (File.Exists(Path.Combine(sub, "session")) || File.Exists(Path.Combine(dir, "journal")))) continue;
                    if (File.Exists(Path.Combine(sub, "journal")) || File.Exists(Path.Combine(sub, "research", "session"))) continue;
                    pending.Enqueue((sub, rel.Length == 0 ? name : rel + "/" + name));
                }
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        found.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name) is var c && c != 0 ? c : string.CompareOrdinal(a.Relative, b.Relative));
        return found;
    }

    /// <summary>The digest (64 hexadecimal digits) that a small JSON file has under this name, or nothing.</summary>
    public static string Digest(string path, string field, int most = 1 << 20) => TryDigest(path, field, out string digest, most) ? digest : "";

    /// <summary>Reads <see cref="Digest"/>, returning false only when the file could not be read due to an I/O or access fault.</summary>
    public static bool TryDigest(string path, string field, out string digest, int most = 1 << 20)
    {
        digest = "";
        try
        {
            if (new FileInfo(path) is not { Exists: true } file || file.Length > most) return true;
            using JsonDocument document = JsonDocument.Parse(File.ReadAllBytes(path));
            if (document.RootElement is { ValueKind: JsonValueKind.Object } root && root.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String
                && value.GetString() is { Length: 64 } text && text.All(Uri.IsHexDigit)) digest = text;
            return true;
        }
        catch (JsonException) { return true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
    }

    /// <summary>Redacts a full disk path to its bare file or folder name for console records; relative archive names stay as typed.</summary>
    public static string? Redacted(string? argument)
    {
        if (string.IsNullOrWhiteSpace(argument)) return argument;
        string path = Unquote(argument);
        if (path.Length == 0) return argument;
        if (!path.Contains(':') && path[0] is not ('/' or '\\') && !Path.IsPathRooted(path)) return argument;
        string clean = path.TrimEnd('/', '\\');
        int cut = clean.LastIndexOfAny(new[] { '/', '\\', ':' });
        return cut >= 0 && cut + 1 < clean.Length ? clean[(cut + 1)..] : clean;
    }

    private static string Unquote(string? typed)
    {
        string text = (typed ?? "").Trim();
        return text.Length >= 2 && text[0] == '"' && text[^1] == '"' ? text[1..^1].Trim() : text;
    }
}
