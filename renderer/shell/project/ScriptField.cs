using System;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>What the code field has to show: a text, or why there is none to edit. Other: it is not the script that the field
/// showed before, so nothing that was found in that one is of it.</summary>
internal sealed record ScriptView(string Text, string? Unavailable, bool Other);

/// <summary>The editor's code field: what it has now, how it takes a view, and what it shows with no script open.</summary>
internal sealed record CodeText(Func<string> Typed, Action<ScriptView> Show, string Empty);

/// <summary>
/// The editor's code field as a view of the session's scripts. It owns no text: what the solver types is at once an entry of
/// <see cref="PendingTexts"/>, over the script that the field shows. The script that the window shows decides what the field
/// has, also when its bytes are no text or were not read: the field is then empty and takes nothing. While the session or a
/// log is shown, the field keeps its script for as long as that is open. With none it has the starter, which is no script
/// until the solver changes it.
/// </summary>
internal sealed class ScriptField
{
    // What the field has to show. Script: an open one. Own: the text that it has, which has no script yet. Neither: the starter.
    private sealed record Due(Document? Script, bool Own, string? Unavailable);

    private readonly SessionServices _services;
    private readonly CodeText _code;
    // What the field shows: the script at this text of it, in this opening of the session, and the text that was typed over it.
    // The script stays known while the field is unavailable, so that it comes back with it.
    private TextBase? _base;
    private Opening? _of;
    private PendingText? _own;
    private string _name = PendingTexts.Unnamed;
    private bool _crlf;
    private string? _unavailable;
    // Whether the text that the field has was discarded.
    private bool _over;
    // While the field is given a text, a change of it is not the solver's.
    private bool _given;
    // The text as the field had it when it was last shown or read.
    private string _text;

    public ScriptField(SessionServices services, CodeText code)
    {
        // What the solver typed before the session's services were there is a change of the text that the field began with.
        (_services, _code, _text) = (services, code, code.Empty);
        services.Field = this;
    }

    /// <summary>Whether the field shows this text.</summary>
    public bool Shows(PendingText text) => _own == text;

    /// <summary>Takes what the solver typed: at each change, and before the field shows another text or goes.</summary>
    public void Capture()
    {
        if (_unavailable != null || _given)
        {
            return;
        }
        Rest();
        var typed = _code.Typed();
        if (typed == _text)
        {
            return;
        }
        _text = typed;
        // A text field has one form of line end; the script keeps its own.
        var text = _crlf ? typed.Replace("\n", "\r\n", StringComparison.Ordinal) : typed;
        var texts = _services.Texts;
        if (_own is not { } own)
        {
            // The script may be gone, with its session or without it. The text is then of no open script, and of the same solve.
            var over = _base is { } shown && _of == _services.At && texts.Over(shown.Document, shown.Instance) == null ? shown : null;
            _own = texts.Add(_name, (_base == null ? _services.At : _of)?.Session, over, _crlf, _base != null && over == null, text);
        }
        else if (own is { Base: null, Apart: false, Unanswered: false } && typed == _code.Empty)
        {
            texts.End(own, TextState.Dropped);
            _own = null;
        }
        else
        {
            texts.Type(own, text);
        }
    }

    /// <summary>One step: the session gets what was typed, and the field shows what it has to. The answer is why the session
    /// does not have a text, once for each change of it and each opening, or null.</summary>
    public string? Follow(bool edited)
    {
        if (edited)
        {
            Capture();
        }
        var why = _services.Try();
        Bind();
        return why;
    }

    /// <summary>Shows what the field has to show now, where that is another text than it has.</summary>
    public void Bind()
    {
        Rest();
        if (Changed() == null)
        {
            return;
        }
        Capture();
        if (Changed() is { } due)
        {
            Show(due);
        }
    }

    // The field's text has ended: the session has it, and the field goes on from there, or the solver discarded it.
    private void Rest()
    {
        if (_own is not { State: not TextState.Pending } ended)
        {
            return;
        }
        _own = null;
        if (ended.State == TextState.Dropped)
        {
            _over = true;
            return;
        }
        (_base, _of) = (ended.Base, _services.At);
        _name = Open(ended.Base)?.Name ?? _name;
    }

    private Document? Open(TextBase? shown) =>
        shown == null ? null : _services.Set.Documents.FirstOrDefault(document => document.Held is { } held && (held.Id, held.Instance) == (shown.Document, shown.Instance));

    private Due Next()
    {
        var active = _services.Set.Active is { Kind: DocumentKind.Script } shown ? shown : null;
        var script = active ?? (_own != null ? Open(_own.Base) : _of == _services.At ? Open(_base) : null);
        var own = script == null && _own is { Base: null } text && text.Solve == _services.At?.Session;
        if (!own && _services.Unread is { } unread)
        {
            return new Due(null, false, unread);
        }
        // Another script than the one shown is no reason to keep the field from the solver.
        return script?.Held?.Unreadable is { } unreadable ? new Due(null, false, active != null ? unreadable : null) : new Due(script, own, null);
    }

    // What the field has to show, or null where it does already. A document whose text is the one shown may have another number
    // or another name.
    private Due? Changed()
    {
        var due = Next();
        if (due.Unavailable != null || _unavailable != null || _over)
        {
            return due.Unavailable != null && due.Unavailable == _unavailable ? null : due;
        }
        if (due.Script is not { Held: { } held } script)
        {
            return due.Own || _base == null && _own == null ? null : due;
        }
        var over = _services.Texts.Of(script);
        if (over != _own || over == null && (_base == null || _of != _services.At || (_base.Document, _base.Instance, _base.Digest) != (held.Id, held.Instance, held.Digest)))
        {
            return due;
        }
        (_base, _of, _name) = (over?.Base ?? TextBase.Of(held), _services.At, script.Name);
        return null;
    }

    private void Show(Due due)
    {
        _over = false;
        _unavailable = due.Unavailable;
        if (_unavailable != null)
        {
            _own = null;
            Give(new ScriptView("", _unavailable, true));
            return;
        }
        var before = _base;
        if (due.Script is { Held: { } held } script)
        {
            _own = _services.Texts.Of(script);
            (_base, _of, _name) = (_own?.Base ?? TextBase.Of(held), _services.At, script.Name);
            _crlf = _own?.Crlf ?? held.Text?.Contains("\r\n", StringComparison.Ordinal) == true;
            Give(new ScriptView(script.Text, null, (before?.Document, before?.Instance) != (held.Id, held.Instance)));
        }
        else
        {
            (_own, _base, _of, _name, _crlf) = (null, null, null, PendingTexts.Unnamed, false);
            Give(new ScriptView(_code.Empty, null, true));
        }
    }

    private void Give(ScriptView view)
    {
        _given = true;
        try
        {
            _code.Show(view);
        }
        finally
        {
            _given = false;
        }
        // As the field has it, which is with its own line ends.
        _text = _code.Typed();
    }
}
