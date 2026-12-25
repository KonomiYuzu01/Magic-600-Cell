using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

// K2 P2's interface as its branch has it (SessionLifecycle.cs there). At the join these two types go, and the ones of that file
// take their place.

/// <summary>A text of the window that no file has, with the opening of the solve that it was read from: its session and its
/// epoch. Both are null for a text that no open document of a solve has: one of no script, or of an earlier session.</summary>
internal sealed record SolveText(Document Document, string? Session, string? Epoch);

/// <summary>The window's texts, from the part that holds the documents. Save is file.document.save, and Drop is
/// file.document.close with discard, or for a text of no document the end of that text. Each call has ended when it returns, so
/// that <see cref="Unsaved"/> shows what came of it, and gives null or the reason why not.</summary>
internal interface ISolveTexts
{
    string? HandOver();
    IReadOnlyList<SolveText> Unsaved { get; }
    /// <summary>The open solve's documents, the saved ones too, in the order of their tabs: what its folder is to have.</summary>
    IReadOnlyList<SolveText> Kept { get; }
    /// <summary>The id of the one in front, or null where that is none of them.</summary>
    string? Active { get; }
    /// <summary>Whether the open solve had a document with this id, which was closed. Any other stays in its folder.</summary>
    bool Gone(string id);
    string? Save(SolveText text, UserEvent? asked);
    string? DropRefusal(SolveText text);
    string? Drop(SolveText text, UserEvent? asked);
}

/// <summary>
/// What a switch of the solve and a close of the window ask about: the unsaved documents of the session, and the texts that no
/// document has. Each is a picture of a text as it was listed. The solver's answer is about that text, so it does nothing once
/// the text is another one. It needs no editor, and it works on a text that the session refused.
/// </summary>
internal sealed class SolveTexts : ISolveTexts
{
    public const string Stale = "its text changed since", OfAClosedSolve = "its solve is closed · copy the text or open the solve again",
        NeverSaved = "never saved · use Save as";

    // What a listed text is of, and which text of it: the document's opening and its number, or the solver's text and its number.
    private sealed record Key(string Name, string? Path, Opening? Of, string? Instance, long Edit, string? Digest, long Typed, long Revision);

    private readonly PendingTexts _texts;
    private readonly DocumentSet _set;
    private readonly Func<SessionServices?> _services;
    private Dictionary<Key, SolveText> _listed = new();

    /// <param name="services">The session's services, or null while there are none.</param>
    public SolveTexts(PendingTexts texts, DocumentSet set, Func<SessionServices?> services) => (_texts, _set, _services) = (texts, set, services);

    /// <summary>While no solve is open, a text waits for the first one, and nothing is left with it that it would stop.</summary>
    public string? HandOver()
    {
        var why = _services()?.HandOver();
        return _services()?.At == null ? null : why;
    }

    /// <summary>The texts now. One that did not change since the last list is the same one.</summary>
    public IReadOnlyList<SolveText> Unsaved
    {
        get
        {
            var listed = new Dictionary<Key, SolveText>();
            foreach (var document in _texts.Unsaved(_set))
            {
                var key = KeyOf(document);
                listed[key] = _listed.TryGetValue(key, out var same) ? same : new SolveText(Picture(document), key.Of?.Session, key.Of?.Epoch);
            }
            _listed = listed;
            return listed.Values.ToArray();
        }
    }

    /// <summary>One whose bytes are no text is not among them: the folder would have it as an empty one.</summary>
    public IReadOnlyList<SolveText> Kept => _services()?.At is not { } at ? Array.Empty<SolveText>()
        : _set.Documents.Where(IsKept).Select(document => new SolveText(Picture(document), at.Session, at.Epoch)).ToArray();

    public string? Active => _services()?.At != null && IsKept(_set.Active) ? _set.Active.Id : null;

    public bool Gone(string id) => _services()?.HasClosed(id) == true;

    private static bool IsKept(Document document) => document.Held is { Unreadable: null };

    public string? Save(SolveText text, UserEvent? asked)
    {
        if (Now(text) is not { } key)
        {
            return Stale;
        }
        if (key.Of == null && _texts.Named(text.Document.Id)!.Solve is var solve && (solve == null || solve != _services()?.At?.Session))
        {
            return solve == null ? SessionRows.NoSession : OfAClosedSolve;
        }
        return key.Path == null ? NeverSaved : Asked("file.document.save", text.Document.Id, asked);
    }

    public string? DropRefusal(SolveText text) => Now(text) is not { } key ? Stale : key.Of != null ? _services()?.Reason("file.document.close", text.Document.Id + ":discard") : null;

    public string? Drop(SolveText text, UserEvent? asked)
    {
        if (DropRefusal(text) is { } why)
        {
            return why;
        }
        if (Now(text)!.Of != null)
        {
            return Asked("file.document.close", text.Document.Id + ":discard", asked);
        }
        if (asked == null)
        {
            return SessionGate.SolverOnly;
        }
        _texts.End(_texts.Named(text.Document.Id)!, TextState.Dropped);
        return null;
    }

    private string? Asked(string row, string argument, UserEvent? asked) => _services() is { } services ? services.Done(row, argument, asked) : SessionRows.NoSession;

    // The listed text's own state, or null where the window has another one now, or none.
    private Key? Now(SolveText text) =>
        _listed.FirstOrDefault(one => one.Value == text).Key is { } key && _texts.Unsaved(_set).Any(document => KeyOf(document) == key) ? key : null;

    private Key KeyOf(Document document)
    {
        var typed = document.Held != null ? _texts.Of(document) : _texts.Named(document.Id);
        return new Key(document.Id, document.Path, document.Held != null ? _services()?.At : null, document.Held?.Instance, document.Held?.Edit ?? 0, document.Held?.Digest, typed?.Id ?? 0, typed?.Revision ?? 0);
    }

    private static Document Picture(Document document)
    {
        var text = document.Text;
        return new Document(document.Id, document.Kind, document.Name) { Text = text, Path = document.Path, SavedDigest = document.SavedDigest, Held = document.Held, Pending = document.Typed != null ? _ => text : null };
    }
}
