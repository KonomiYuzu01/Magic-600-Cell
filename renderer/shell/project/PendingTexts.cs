using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What the solver typed over: this opening of a document of the open session, at this text of it.</summary>
internal sealed record TextBase(string Document, string Instance, long Edit, string Digest)
{
    public static TextBase Of(ToldDocument told) => new(told.Id, told.Instance, told.Edit, told.Digest);

    public static TextBase Of(HeldDocument held) => new(held.Id, held.Instance, held.Edit, held.Digest);
}

/// <summary>What became of a text: the session does not say yet that it has it, it does, or the solver discarded it.</summary>
internal enum TextState { Pending, Taken, Dropped }

/// <summary>A text that the solver typed and that no answer of the session has confirmed. It is of one solve, and only
/// <see cref="PendingTexts"/> changes it.</summary>
internal sealed class PendingText
{
    public required long Id { get; init; }

    /// <summary>The name that the script had when the solver typed in it.</summary>
    public required string Name { get; init; }

    /// <summary>Whether the script that it was typed over ends its lines with CR and LF, as the text then does.</summary>
    public required bool Crlf { get; init; }

    /// <summary>The solve that it belongs to, or null while none was open since it was begun.</summary>
    public string? Solve { get; internal set; }

    /// <summary>What it goes over, or null while it needs a script of its own. It is always of the opening that is open now.</summary>
    public TextBase? Base { get; internal set; }

    /// <summary>The script that it was typed over is not there for it any more: it goes into one of its own, and the solver is
    /// told which.</summary>
    public bool Apart { get; internal set; }

    public string Text { get; internal set; } = "";

    /// <summary>The number of the text: it rises with every change.</summary>
    public long Revision { get; internal set; }

    /// <summary>The text that was sent and that no reading has shown since: its number and its digest.</summary>
    public (long Revision, string Digest)? Sent { get; internal set; }

    /// <summary>The last attempt to hand it over: the text's number, and where the session was.</summary>
    public (long Revision, long Stamp)? Tried { get; internal set; }

    /// <summary>A script was asked for and nobody knows whether it was made. Only the solver has it asked for again.</summary>
    public bool Unanswered { get; internal set; }

    public TextState State { get; internal set; }

    public string Digest => Document.Hash(Encoding.UTF8.GetBytes(Text));

    /// <summary>What names it in a row and in a list, where no document of the session does.</summary>
    public string Key => PendingTexts.Prefix + Id.ToString(CultureInfo.InvariantCulture);

    /// <summary>It as a document of the window that is in no set, with the text that it has now.</summary>
    public Document Shown()
    {
        var text = Text;
        return new Document(Key, DocumentKind.Script, $"{Name} ({Key})") { Pending = _ => text };
    }
}

/// <summary>
/// The one owner of every text that the solver typed and that the session has not said it has, for the window's whole life. The
/// editor's field, a document's text, the list of what is unsaved and a close's questions only look here. A text leaves in
/// two ways: the session said that it has these bytes, or the solver discarded them, and in both only the text of that
/// number does. What the host tells of a document decides the first (<see cref="Heard"/>); nothing is concluded from a
/// call's own status.
/// </summary>
internal sealed class PendingTexts
{
    public const string Prefix = "text-", Unnamed = "Untitled script";
    private readonly List<PendingText> _texts = new();
    private long _last;

    /// <summary>The texts, oldest first.</summary>
    public IReadOnlyList<PendingText> All => _texts;

    /// <summary>The text over this open document, or null.</summary>
    public PendingText? Of(Document document) => document.Held is { } held ? Over(held.Id, held.Instance) : null;

    public PendingText? Over(string document, string instance) => _texts.Find(text => text.Base is { } over && (over.Document, over.Instance) == (document, instance));

    public PendingText? Named(string key) => _texts.Find(text => text.Key == key);

    /// <summary>A text that the solver began. Over: what they typed over, or null for a script of its own. Apart: that is not
    /// there for it any more.</summary>
    public PendingText Add(string name, string? solve, TextBase? over, bool crlf, bool apart, string text)
    {
        var made = new PendingText { Id = ++_last, Name = name, Crlf = crlf, Solve = solve, Base = over, Apart = apart, Text = text, Revision = 1 };
        _texts.Add(made);
        return made;
    }

    public void Type(PendingText text, string typed)
    {
        text.Text = typed;
        text.Revision++;
    }

    /// <summary>A session opened. A text that was begun while none was open is of the first one.</summary>
    public void Opened(string solve)
    {
        foreach (var text in _texts.Where(text => text.Solve == null))
        {
            text.Solve = solve;
        }
    }

    /// <summary>The session is over: nothing goes over a document of it any more, also when the solve opens again. The answer is
    /// the texts that lost their place with it.</summary>
    public IReadOnlyList<PendingText> Leave()
    {
        var left = _texts.Where(text => text.Solve != null && (text.Base != null || !text.Apart)).ToArray();
        foreach (var text in _texts.Where(text => text.Solve != null))
        {
            Detach(text);
        }
        return left;
    }

    /// <summary>The text has lost its script. It stays, and goes into one of its own.</summary>
    public void Detach(PendingText text) => (text.Base, text.Apart, text.Sent, text.Tried) = (null, true, null, null);

    /// <summary>What the session says now of the document that a text goes over, or null where that is not open.</summary>
    public void Heard(PendingText text, ToldDocument? told)
    {
        if (text.Base is not { } over)
        {
            return;
        }
        if (told == null || (told.Id, told.Instance) != (over.Document, over.Instance))
        {
            Detach(text);
        }
        else if ((told.Edit, told.Digest) == (over.Edit, over.Digest))
        {
            // Nobody changed the document, so what was sent did not arrive.
            text.Sent = null;
        }
        else if (text.Sent is { } sent && told.Digest == sent.Digest && told.Edit > over.Edit)
        {
            (text.Base, text.Sent) = (TextBase.Of(told), null);
            if (sent.Revision == text.Revision)
            {
                End(text, TextState.Taken);
            }
        }
        else
        {
            Detach(text);
        }
    }

    public void End(PendingText text, TextState state)
    {
        text.State = state;
        _texts.Remove(text);
    }

    /// <summary>The open documents whose text is in no file, and then the texts that no open document has. Reading it changes
    /// nothing.</summary>
    public IReadOnlyList<Document> Unsaved(DocumentSet set)
    {
        var open = set.Documents;
        return open.Where(document => document.Dirty).Concat(_texts.Where(text => !open.Any(document => Of(document) == text)).Select(text => text.Shown())).ToArray();
    }
}
