using System.Collections.Generic;
using Magic600.Chrome;

namespace Magic600.Shell.D03;

/// <summary>Track A's rows (registry and reach): empty until the track's first step (A0 registers it).</summary>
public sealed class RowsA : IShellRows
{
    public bool Handles(string command, string? argument) => false;

    public string? Unavailable(string command, string? argument) => null;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
    }

    public void Dump(IDictionary<string, object?> line)
    {
    }
}
