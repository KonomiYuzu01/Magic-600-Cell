using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What the host says of the open solve's texts. Unsaved: the documents whose text is in no file, as the window shows
/// them. Back: the ids of those that came back with the solve, also after a crash. Kept: the files beside its log
/// that keep what could not come back. Refused: the field's text that the session did not take, as a reason, or null.</summary>
internal sealed record SolveReading(IReadOnlyList<HeldDocument> Unsaved, IReadOnlyList<string> Back, IReadOnlyList<string> Kept, string? Refused);

/// <summary>What a switch of the solve asks about (K2 P2). The host keeps every text, so this is a reading. What the solver
/// gives up goes with the request of the switch (<see cref="Yes"/>).</summary>
internal interface ISolveTexts
{
    SolveReading Read();

    /// <summary>Why a text of the solver's still waits for the session (<see cref="Unsent"/>), or null.</summary>
    string? Waits => null;
}

/// <summary>The same over the session's services.</summary>
internal sealed class SolveTexts : ISolveTexts
{
    public const string Stale = "its text changed since";
    private readonly SessionServices _services;

    public SolveTexts(SessionServices services) => _services = services;

    public string? Waits => _services.Unsent.Why;

    public SolveReading Read()
    {
        // The field's last change is the session's first. Then the session says which texts it has: what the window knew before may
        // leave one out.
        _services.Give();
        var refused = _services.Field.Held() ?? _services.Notebooks.Held();
        _services.Look();
        return new SolveReading(_services.Unsaved, _services.Back, _services.Kept, refused);
    }
}
