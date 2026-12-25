using System;
using System.IO;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

/// <summary>The memory of the contact classes (ADR-D02.21) on disk: one file in the folder of the open solve, written when the
/// host's setting changes. A resumed solve and a practice copy have their own, and without an open solve nothing is
/// written.</summary>
internal sealed class SolveClasses
{
    public const string Name = "jumble-contact-classes.json";
    private readonly ChromeSettings settings;
    private string? path;

    public SolveClasses(ChromeSettings settings)
    {
        this.settings = settings;
        settings.Changed += key => { if (key == JumbleTint.MemoryKey && settings.Get(key) is { } saved) Keep(saved); };
    }

    /// <summary>The solve in this folder is open from now on, or none (null). What its folder remembers: an empty memory where
    /// it has none, or none that reads.</summary>
    public ContactClasses Open(string? folder)
    {
        path = string.IsNullOrEmpty(folder) ? null : Path.Combine(folder, Name);
        // The setting still has the text of the solve before, and an equal one of this solve would not count as a change.
        settings.Set(JumbleTint.MemoryKey, null);
        try
        {
            if (path != null && File.Exists(path)) return ContactClasses.Load(File.ReadAllText(path));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException)
        {
            Safe.Report(error);
        }
        return new ContactClasses();
    }

    private void Keep(string saved)
    {
        if (path is not { } file) return;
        try
        {
            File.WriteAllText(file + ".part", saved);
            File.Move(file + ".part", file, overwrite: true);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Safe.Report(error);
        }
    }
}
