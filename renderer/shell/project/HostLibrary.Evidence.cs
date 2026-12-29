using System.Collections.Generic;
using System.Text;

namespace Magic600.Shell;

public sealed unsafe partial class HostLibrary
{
    private static readonly IReadOnlyList<string> EvidenceExports = new string[]
    {
        "m6h_evidence",
        "m6h_evidence_named",
    };

    internal void Evidence(uint kind, long value, ulong ticket = 0) =>
        ((delegate* unmanaged[Cdecl]<uint, ulong, ulong, void>)_exports["m6h_evidence"])(kind, (ulong)value, ticket);

    /// <summary>The same of something that has a name: 1 a help card that opened, by its topic, and 2 the layout that is shown, with
    /// <paramref name="value"/> 1 where it has the research pane. The host keeps the name's digest.</summary>
    internal void EvidenceNamed(uint kind, long value, string name)
    {
        var n = Encoding.UTF8.GetBytes(name);
        fixed (byte* nb = n)
        {
            ((delegate* unmanaged[Cdecl]<uint, ulong, byte*, nuint, void>)_exports["m6h_evidence_named"])(kind, (ulong)value, nb, (nuint)n.Length);
        }
    }
}
