using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>Track B's rows (the preview and session model). Track B handles no row in part 1; its dump reports sample
/// mode's preview (B3: a Library macro's or a sample's preview, its release, its chain and its frame).</summary>
public sealed class RowsB : IShellRows
{
    public bool Handles(string command, string? argument) => false;

    public string? Unavailable(string command, string? argument) => null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
    }

    /// <summary>Reads sample mode's preview and the newest entry of its history; changes nothing. Without sample mode
    /// it adds nothing.</summary>
    public void Dump(IDictionary<string, object?> line)
    {
        if (ShellSession.SamplePreview is not { } model)
        {
            return;
        }
        Preview? pending = model.Pending;
        line["sample_preview"] = pending == null ? null : new SortedDictionary<string, object?>
        {
            ["id"] = pending.Id,
            ["release"] = pending.Release,
            ["statement"] = pending.Statement,
            ["source"] = pending.Source,
            ["status"] = pending.Status.ToString().ToLowerInvariant(),
            ["reason"] = pending.Reason,
            ["provenance"] = pending.Provenance.Select(origin => origin.ToString().ToLowerInvariant()).ToArray(),
            ["author"] = pending.Author?.ToString(),
            ["frame"] = pending.Frame,
            ["moves"] = pending.Moves.Count,
            ["scrub"] = model.Scrub,
            ["at_prefix"] = model.AtPrefix,
            ["moved"] = pending.Effects.Sum(effect => effect.Moved),
        };
        HistoryEntry? last = ShellSession.SampleMoves?.Entries.LastOrDefault();
        line["sample_last_commit"] = last == null ? null : new SortedDictionary<string, object?>
        {
            ["id"] = last.Id,
            ["origin"] = last.Origin,
            ["name"] = last.Name,
            ["statement"] = last.Statement,
            ["moves"] = last.Moves.Count,
        };
    }
}
