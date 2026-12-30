using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What the host says of the open solve's texts. Unsaved: the documents whose text is in no file, as the window shows
/// them. Back: the ids of those that came back from the last exit's log, also after a crash. Kept: the files beside that log
/// that keep what could not come back. Refused: the field's text that the session did not take, as a reason, or null.</summary>
internal sealed record SolveReading(IReadOnlyList<HeldDocument> Unsaved, IReadOnlyList<string> Back, IReadOnlyList<string> Kept, string? Refused);

/// <summary>What a switch of the solve asks about (K2 P2). The host keeps every text, so this is a reading and one call.</summary>
internal interface ISolveTexts
{
    SolveReading Read();

    /// <summary>Why a text of the solver's still waits for the session (<see cref="Unsent"/>), or null.</summary>
    string? Waits => null;

    /// <summary>Saves (file.document.save) or drops (file.document.close with discard) the documents of a reading, as the solver
    /// chose for exactly these. Every one is checked before the first goes. Why not, or null.</summary>
    string? Choose(bool save, IReadOnlyList<HeldDocument> of, UserEvent? asked);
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
        var refused = _services.Field.Held();
        _services.Look();
        return new SolveReading(_services.Unsaved, _services.Back, _services.Kept, refused);
    }

    public string? Choose(bool save, IReadOnlyList<HeldDocument> of, UserEvent? asked)
    {
        var row = save ? "file.document.save" : "file.document.close";
        string Argument(HeldDocument one) => save ? one.Id : one.Id + ":discard";
        string? Refuses(HeldDocument one) => _services.Field.Held() ?? (_services.Unsaved.Contains(one) ? _services.Reason(row, Argument(one)) : Stale);
        return asked == null ? SessionGate.SolverOnly : of.Select(Refuses).FirstOrDefault(why => why != null)
            ?? of.Select(one => Refuses(one) ?? _services.Done(row, Argument(one), asked)).FirstOrDefault(why => why != null);
    }
}
