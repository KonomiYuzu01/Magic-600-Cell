using System;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What the code field has to show: a text, and why it takes no change, or null. Other: it is not the script that the
/// field showed before, so nothing that was found in that one is of it. Refused: it is a change that the session did not take,
/// and the solver copies it or takes the session's text.</summary>
internal sealed record ScriptView(string Text, string? Unavailable, bool Other, bool Refused)
{
    /// <summary>What a field that has this text does with the view: whether it gets the view's text, and whether it starts anew, so
    /// that its own way back ends there and the text is checked again. It does with every other text and with every other script, also
    /// with one of the same text: neither what is on the way back nor what was found is that script's.</summary>
    public (bool Sets, bool Anew) Over(string text) => (text != Text, text != Text || Other);
}

/// <summary>The editor's code field: the text that it has, how it takes a view, and what it shows with no script open.</summary>
internal sealed record CodeText(Func<string> Text, Action<ScriptView> Show, string Empty);

/// <summary>
/// The editor's code field as a view of the session's scripts. The session owns every text: each change goes to it in the same
/// event, against the text that the field showed (<see cref="SessionServices.Edit"/>). While a long act has the session the field
/// goes on, and what was typed waits (<see cref="Unsent"/>). The one text that is only here is a
/// change that the session refused. The field then stops and keeps it until the solver chose. While the session or a log is
/// shown, the field keeps its script for as long as that is open. With no script it is empty and takes no change.
/// </summary>
internal sealed class ScriptField
{
    public const string NewLabel = "New", OpenLabel = "Open", NoScript = "no script is open · " + NewLabel + " makes one", CopyLabel = "Copy", TakeLabel = "Take the session's text";

    // A change that the session refused: the script as the field showed it, the text and why. Copied: the solver has it elsewhere too.
    private sealed record Refusal(HeldDocument Of, string Name, string Text, string Why, bool Copied);

    /// <summary>What the solver has to know of a script by its author class (BND.18 to BND.21), or null when it is theirs or a fork
    /// of a built-in tool: why its runs prepare no preview, and the one way to make its text the solver's own. Of a copy of a module
    /// it says which, by its <paramref name="lineage"/>: a JSON array, the text that it was made of first.</summary>
    public static string? Whose(string? author, string lineage = "[]") => author switch
    {
        "forked_built_in" when JsonSerializer.Deserialize<string[]>(lineage) is { Length: > 0 } line => "copy of " + string.Join(", from ", line),
        "own" or "forked_built_in" => null,
        "imported" => "This script is imported: it came from a file that this program did not write, or another program changed it. "
            + "It may use fewer reads, a run that reads the state shows no result, and its runs prepare no preview. "
            + "To make it yours, copy its text into a new script.",
        _ => "Nobody can say now where this script came from, so it does not run. "
            + "Open it again later, or copy its text into a new script to make it yours.",
    };

    private readonly SessionServices _services;
    private CodeText? _code;
    // The script that the field shows, at that text of it, or null, and why the field takes no change, or null.
    private HeldDocument? _shown;
    private string? _why = SessionRows.NoSession;
    private Refusal? _refused;
    // The field's own form of the text that it was given or that was read from it last: what differs from it, the solver typed.
    // A field has one form of line end; the script keeps its own.
    private string _read = "";
    private bool _crlf;

    public ScriptField(SessionServices services) => _services = services;

    /// <summary>The field itself, or null without an editor.</summary>
    public CodeText? Code
    {
        set
        {
            Read();
            _code = value;
            Give(true);
        }
    }

    // What was typed and waits for the session, or null. The script that the field shows is held until it went.
    private (string Name, string Words)? Waits => _services.Unsent.Of(this);

    /// <summary>The cell of a notebook that the field shows, as a document that only the field knows, or null.</summary>
    public HeldDocument? Cell => _why == null && NotebookField.IsCell(_shown) ? _shown : null;

    /// <summary>The open script whose text the field shows as the session has it, or null.</summary>
    public Document? Shows => _refused != null || _why != null || Waits != null ? null : _services.Set.Documents.FirstOrDefault(document => _shown?.Is(document.Held) == true);

    /// <summary>The text that is nowhere but here, refused or not sent yet, or null: nothing may replace it, and nobody leaves
    /// without a question that names it.</summary>
    public (string Name, string Text)? Kept => _refused is { } text ? text.Copied ? null : (text.Name, text.Text) : Waits;

    /// <summary>The same as a reason, or null. A change that the field has not told of yet goes to the session first: a field tells of
    /// it at the end of the step, and a key or a click may come before that.</summary>
    public string? Held()
    {
        Read();
        return Kept == null ? null : Words;
    }

    /// <summary>The same for a row on this document. A copy does not end it: the field still shows a text that the row would not act
    /// on, until the session's text or another script is in it.</summary>
    public string? Held(Document of) =>
        Held() ?? (_refused is { } text && of.Kind == DocumentKind.Script && (of.Id == text.Of.Id || of == _services.Set.Active) ? Words : null);

    private string Words => _refused == null ? _services.Unsent.Why! : $"the session does not have what was typed in {_refused!.Name}: {_refused.Why}" + (_refused.Copied ? " · copied · take the session's text" : " · copy it or take the session's text");

    // Whether the solver changed the text since the field last told of it. Something may read the field before it tells.
    private bool _typed;

    /// <summary>The solver changed the text, whether the session has it yet or not. A text that goes to it later is no other change.</summary>
    public event Action? Edited;

    /// <summary>The field tells that its text changed.</summary>
    public void Typed()
    {
        Read();
        if (_typed)
        {
            _typed = false;
            Safe.Raise(Edited);
        }
    }

    /// <summary>Gives the session what the solver typed.</summary>
    public void Read()
    {
        if (_refused != null || _why != null || _shown is not { } shown || _code?.Text() is not { } typed || typed == _read)
        {
            return;
        }
        (_read, _typed) = (typed, true);
        // A cell's text goes into its notebook, which goes to the session.
        if (NotebookField.IsCell(shown))
        {
            _services.Notebooks.Type(shown, typed);
            _shown = _services.Notebooks.Hand is { } hand && hand.Is(shown) ? hand : shown;
            return;
        }
        var text = _crlf ? typed.Replace("\n", "\r\n", StringComparison.Ordinal) : typed;
        // The text is kept from the start, and goes only once the session has said that it has it.
        var name = _services.Set.Documents.FirstOrDefault(document => shown.Is(document.Held))?.Name ?? shown.Id;
        _services.Unsent.Give(this, name, text, words => Goes(shown, name, words));
    }

    // Gives the session a text of the script as the field showed it, and of nothing else that is open by then: why it waits, or null.
    private string? Goes(HeldDocument shown, string name, string text)
    {
        var (made, why, busy) = _services.Edit(shown, text);
        if (busy)
        {
            return why;
        }
        if (made != null)
        {
            _shown = made;
            return null;
        }
        _refused = new Refusal(shown, name, text, why!, false);
        Give(false);
        return null;
    }

    /// <summary>The solver copies the refused text. It stays in view, and another script may take its place from here
    /// on. One that waits goes on to wait.</summary>
    public void Copy(Action<string> clipboard)
    {
        if (_refused == null && Waits is { } waits)
        {
            clipboard(waits.Words);
        }
        if (_refused is { } text)
        {
            clipboard(text.Text);
            _refused = text with { Copied = true };
            Give(false);
        }
    }

    /// <summary>The solver gives the refused text up for the session's.</summary>
    public void Take()
    {
        if (_refused != null)
        {
            _refused = null;
            Bind(true);
        }
    }

    /// <summary>Shows what the field has to show now, where that is another text than it has.</summary>
    public void Bind(bool again = false)
    {
        Read();
        if (_refused == null && Waits != null)
        {
            return;
        }
        var active = _services.Set.Active is { Kind: DocumentKind.Script } script ? script : null;
        var due = _services.Notebooks.Hand ?? (active ?? _services.Set.Documents.FirstOrDefault(document => _shown?.Is(document.Held) == true))?.Held;
        // A refused text goes for another script once the solver has a copy of it, or where the session has it after all and only its
        // answer did not read.
        if (_refused is { } refused && (due == null || (refused.Of.Is(due) ? due.Text != refused.Text : !refused.Copied)))
        {
            return;
        }
        var why = _services.Unread ?? (due == null ? NoScript : due.Unreadable);
        var other = !(due?.Is(_shown) ?? _shown == null);
        again |= _refused != null || other || why != _why || due?.Edit != _shown?.Edit;
        (_shown, _why, _refused) = (due, why, null);
        if (again)
        {
            _crlf = due?.Text?.Contains("\r\n", StringComparison.Ordinal) == true;
            Give(other);
        }
    }

    /// <summary>Puts a text that the host gave into a new script: the session makes the script and gets the text, and only then the
    /// field shows it, as an opened one. own: the field shows the empty script first, and what the host hears before the text of it,
    /// so that the text is the solver's own there. Null, or why there is no script with it.</summary>
    public string? Fresh(string text, UserEvent asked, Action? own = null)
    {
        if (_services.Done("file.document.new", "script", asked) is { } not)
        {
            return not;
        }
        if (_services.Set.Active?.Held is not { Kind: DocumentKind.Script, File: null, Text: "" } made)
        {
            return SessionGate.Changed;
        }
        if (own != null)
        {
            Bind();
        }
        var why = _services.Edit(made, text).Why;
        if (why == null)
        {
            own?.Invoke();
        }
        Bind();
        return why;
    }

    private void Give(bool other)
    {
        _typed = false;
        if (_code is { } code)
        {
            var text = _refused?.Text ?? Waits?.Words ?? (_shown == null ? code.Empty : _shown.Text ?? "");
            code.Show(new ScriptView(text.Replace("\r\n", "\n", StringComparison.Ordinal), _refused != null ? Words : _why, other, _refused != null));
            _read = code.Text();
        }
    }
}
