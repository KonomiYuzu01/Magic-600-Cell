using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 unit signals: pure rules for `previews`, `ready.json`, sibling `files`, external close, write-job waits, and window locks.
public sealed record UnitFrame(bool Ok, bool Held, int Panes, bool HasPreviewAfter, ulong EngineRevision, ulong? WholePreviewId);
public sealed record UnitReadyState(bool Open, string? Session, bool Confirmed, ulong DeviceEpoch, bool TakesKeys, bool Sample, string? Build, string? ServicesJson);

public sealed class UnitSignals : IDisposable
{
    public const string Variable = "M600_UNIT", PreviewsFile = "previews", ReadyFile = "ready.json";
    public const int Width = 1280, Height = 720;
    public const double CloseJobWaitSeconds = 30.0;
    private static readonly UTF8Encoding Utf8NoBom = new(false);
    private readonly string _directory;
    private readonly HashSet<ulong> _recorded = new();
    private readonly Action<bool>? _onFlush;
    private readonly Func<string, Stream> _creates;
    private FileStream? _previews;
    private bool _systemClose, _externalClose;

    private UnitSignals(string directory, string? siblingFiles, FileStream previews, Action<bool>? onFlush, Func<string, Stream>? creates)
    {
        (_directory, SiblingFiles, _previews, _onFlush) = (directory, siblingFiles, previews, onFlush);
        _creates = creates ?? (path => new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.Read));
    }

    public string? SiblingFiles { get; }
    public bool ReadyWritten { get; private set; }

    // creates: makes the file of a kept text, which must not be there yet. A test gives a disk that is full.
    public static UnitSignals? TryOpen(Func<string, string?> env, Action<bool>? onFlush = null, Func<string, Stream>? creates = null)
    {
        if (env(Variable) != "1") return null;
        string? dir = env("M600_EVENTS_DIR");
        // A practice copy counts its previews too, but only in a folder of its own (PracticeWindow.Events).
        if (env("M600_PRACTICE") == "1" && Path.GetFileName(dir)?.StartsWith("practice-", StringComparison.Ordinal) != true) return null;
        if (string.IsNullOrEmpty(dir) || !Path.IsPathFullyQualified(dir) || !Directory.Exists(dir)) return null;
        var stream = new FileStream(Path.Combine(dir, PreviewsFile), FileMode.CreateNew, FileAccess.Write, FileShare.Read | FileShare.Delete, 4096, FileOptions.None);
        return new UnitSignals(dir, SiblingFilesFolder(env("M600_SESSION_DIR")), stream, onFlush, creates);
    }

    public static ulong? WholePreview(bool done, bool working, PreviewStatus? status, ulong hostId, bool hasRefusal, ulong headRevision, ulong shownRevision, int sentPrefix, int movesCount, float sentPhase, string? wholeCommitRefusal) =>
        !done && !working && status == PreviewStatus.Ready && hostId > 0 && !hasRefusal
        && headRevision == shownRevision && sentPrefix == movesCount && sentPhase == 0f && wholeCommitRefusal is null ? hostId : null;

    public static IReadOnlyList<string>? ParseServices(string? answer)
    {
        if (string.IsNullOrWhiteSpace(answer)) return null;
        try
        {
            using JsonDocument doc = JsonDocument.Parse(answer);
            JsonElement root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object || root.GetProperty("version").GetInt32() != 1) return null;
            JsonElement map = root.GetProperty("services");
            if (map.ValueKind != JsonValueKind.Object) return null;
            var names = new List<string>();
            foreach (JsonProperty p in map.EnumerateObject())
            {
                if (p.Value.ValueKind == JsonValueKind.Null) names.Add(p.Name);
                else if (p.Value.ValueKind != JsonValueKind.Object) return null;
            }
            names.Sort(StringComparer.Ordinal);
            return names;
        }
        catch (Exception ex) when (ex is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { return null; }
    }

    public static string? SiblingFilesFolder(string? solveFolder)
    {
        if (string.IsNullOrWhiteSpace(solveFolder) || !Path.IsPathFullyQualified(solveFolder)) return null;
        string? parent = Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(solveFolder));
        return string.IsNullOrEmpty(parent) ? null : Path.Combine(parent, "files") is var f && Directory.Exists(f) ? f : null;
    }

    public static string? DialogFolderFile(string? overlayDir) =>
        string.IsNullOrWhiteSpace(overlayDir) ? null : overlayDir.TrimEnd('/', '\\') + "-files.txt";

    public static bool ShouldSkipCloseQuestion(bool unitMode, bool externalClose) => unitMode && externalClose;
    public static long StripResizeStyles(long style) => style & ~(0x00040000L | 0x00010000L);
    public static bool IsBlockedSystemCommand(ulong wParam) => (wParam & 0xFFF0UL) is 0xF030UL or 0xF000UL;
    public static bool NeedsWindowRelock(bool minimized, bool windowed, int width, int height) => !minimized && (!windowed || width != Width || height != Height);

    public static bool MustWaitOnClose(SessionJob job) =>
        job.Row is { Length: > 0 } row && (row == "app.exit"
            || row.EndsWith(".save", StringComparison.Ordinal) || row.EndsWith(".save_as", StringComparison.Ordinal)
            || row.EndsWith(".export", StringComparison.Ordinal) || row.EndsWith(".backup", StringComparison.Ordinal));

    // Only a WM_CLOSE without a preceding WM_SYSCOMMAND(SC_CLOSE) comes from outside; cross/Alt+F4 send SC_CLOSE first.
    public bool OnWindowMessage(uint msg, ulong wParam)
    {
        if (msg == 0x0112)
        {
            if ((wParam & 0xFFF0UL) == 0xF060UL) { _systemClose = true; return false; }
            return IsBlockedSystemCommand(wParam);
        }
        if (msg == 0x0010) { _externalClose = !_systemClose; _systemClose = false; return false; }
        return false;
    }

    public bool TakeExternalClose()
    {
        bool external = _externalClose;
        _externalClose = _systemClose = false;
        return external;
    }

    // Keeps a text that the session did not take in a file of its own, for a person. Its path, or null where it could not be kept: a
    // file that is there is passed by, any other failure ends it, and none stays that has only a part of the text.
    public string? SaveUnsaved(string text)
    {
        for (int n = 1; n < 100000; n++)
        {
            string path = Path.Combine(_directory, $"unsaved-{n}.txt");
            if (File.Exists(path)) continue;
            Stream? made = null;
            try
            {
                using (made = _creates(path)) made.Write(Utf8NoBom.GetBytes(text));
                return path;
            }
            catch (IOException) when (made == null && File.Exists(path)) { }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                if (made != null) try { File.Delete(path); } catch (Exception still) when (still is IOException or UnauthorizedAccessException) { }
                return null;
            }
        }
        return null;
    }

    public bool RecordPreview(UnitFrame frame)
    {
        if (_previews is null || !frame.Ok || frame.Held || frame.Panes <= 0 || !frame.HasPreviewAfter
            || frame.WholePreviewId is not { } id || id == 0 || !_recorded.Add(id)) return false;
        byte[] line = Encoding.ASCII.GetBytes(id.ToString(CultureInfo.InvariantCulture) + "\n");
        _previews.Write(line, 0, line.Length);
        _previews.Flush(false);
        _onFlush?.Invoke(false);
        return true;
    }

    public void ResetSession() => _recorded.Clear();

    public bool TryWriteReady(UnitReadyState state)
    {
        if (ReadyWritten || _previews is null || !state.Open || !state.Confirmed || !state.TakesKeys) return false;
        if (!SafeToken(state.Build) || !SafeToken(state.Session) || ParseServices(state.ServicesJson) is not { } services) return false;
        using var buffer = new MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("build", state.Build!);
            json.WriteString("session", state.Session!);
            json.WriteNumber("epoch", state.DeviceEpoch);
            json.WriteBoolean("sample", state.Sample);
            json.WriteStartArray("services");
            foreach (string name in services) json.WriteStringValue(name);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        buffer.WriteByte((byte)'\n');
        string target = Path.Combine(_directory, ReadyFile), partial = target + ".partial";
        using (var file = new FileStream(partial, FileMode.CreateNew, FileAccess.Write, FileShare.None)) file.Write(buffer.ToArray());
        File.Move(partial, target);
        ReadyWritten = true;
        return true;
    }

    private static bool SafeToken(string? v) => !string.IsNullOrWhiteSpace(v) && !v.Any(c => c is '/' or '\\' or ':' || char.IsControl(c));
    public void Dispose() { _previews?.Dispose(); _previews = null; }
}
