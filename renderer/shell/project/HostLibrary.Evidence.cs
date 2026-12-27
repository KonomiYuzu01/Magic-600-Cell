using System.Collections.Generic;

namespace Magic600.Shell;

public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> EvidenceExports = new string[]
    {
        "m6h_evidence",
    };

    internal void Evidence(uint kind, long value, ulong ticket = 0) =>
        ((delegate* unmanaged[Cdecl]<uint, ulong, ulong, void>)_exports["m6h_evidence"])(kind, (ulong)value, ticket);
}
