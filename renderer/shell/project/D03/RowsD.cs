using System.Collections.Generic;
using Magic600.Chrome;

namespace Magic600.Shell.D03;

/// <summary>Track D's rows (dumps, documents and editor inputs): empty until the track's first step (A0 registers it).</summary>
public sealed class RowsD : IShellRows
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
