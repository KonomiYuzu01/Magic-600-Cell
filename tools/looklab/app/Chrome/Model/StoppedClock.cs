using System;
using System.IO;
using System.Text.Json;

namespace Magic600.Chrome;

/// <summary>That the solver stopped the clock of a solve by hand (<see cref="SolveTime"/>), kept in the solve's own folder, so that no act
/// starts it after a restart either. The start by hand takes the file away.</summary>
public static class StoppedClock
{
    public const string FileName = "timer-stopped.json", Unwritten = "This is not kept for the next opening of the solve: " + FileName + " cannot be written";

    /// <summary>Whether the solver stopped it. The file is there only after they did, so one that is damaged or does not open says so too.
    /// One that names another solve says nothing of this.</summary>
    public static bool Read(string? folder, string session)
    {
        if (Of(folder) is not { } path || !File.Exists(path)) return false;
        try
        {
            using JsonDocument mark = JsonDocument.Parse(File.ReadAllText(path));
            return mark.RootElement.ValueKind != JsonValueKind.Object || !mark.RootElement.TryGetProperty("stopped", out JsonElement of) || of.ValueKind != JsonValueKind.String || of.GetString() == session;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException) { return true; }
    }

    /// <summary>Keeps that the clock of this solve was stopped by hand, or that it goes again. Why it is not kept, or null.</summary>
    public static string? Keep(string? folder, string session, bool stopped)
    {
        if (Of(folder) is not { } path) return null;
        try
        {
            if (stopped) WholeFile.Write(path, JsonSerializer.Serialize(new { stopped = session }) + "\n");
            else if (File.Exists(path)) File.Delete(path);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return Unwritten; }
    }

    private static string? Of(string? folder) => string.IsNullOrEmpty(folder) ? null : Path.Combine(folder, FileName);
}
