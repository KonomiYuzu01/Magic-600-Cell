using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>
/// The live editor: the write-check-run flow of a .6cs macro in the product shell. It is the body of the frame's pane
/// `editor` (<see cref="EditorAdapter"/>), or with M600_EDITOR (launch.py --editor) a panel in a window without a frame. It
/// loads the editor library from M600_EDITOR_DLL, and the host runs the macro in the language runtime's process, whose binary
/// M600_RUNTIME names (route RT1). The look is a placeholder; it stays with the design line (ADR-D01's later rounds).
///
/// Write: a code field (Godot's CodeEdit) whose text goes to the library after each change; the frame's Problems show every
/// diagnostic of EV1's diagnose with its document and line, and a press on one moves the caret there (a window without a frame
/// has a list in the panel instead). Code
/// completion (Ctrl+Space, or as the solver types) asks the library's complete at the caret. The library reads the text on a
/// worker (<see cref="TextChecks"/>); what it finds is shown in a later frame, and only while the field has that text.
///
/// Check and activate: the panel has two buttons of its own, "Check" and "Activate", which have no default key (EV1.13;
/// the LP4 plan's integrator default). Check checks the buffer with its exported commands
/// as the entries (its exported functions when it has none) and creates a candidate; it activates nothing. Activate is
/// the explicit switch to the last checked candidate; the host gets that version's program and checks it again. After the
/// first activation of an entry in a session, the host registers it as a language overlay row, tool.module.entry, with
/// the key <see cref="Key"/> for the first such row, and there is a button for each of the session's language rows from the
/// host's palette. Another session starts with none.
///
/// Run: Ctrl+Enter in the code field runs the exported command at the caret (<see cref="EditorRunKey"/>), and only when
/// the text is the activated version's; a language row also runs by its button and by its key through the host's router.
/// Either queues a program job in the host's command layer, which the host runs on a thread of its own. Each frame the
/// panel reads the newest run and the last result from the host and says how it ended; what it left goes to the Console. A
/// run holds no token and the panel commits nothing: a word the macro proposes or returns becomes the open preview, with its provenance block, inside the
/// command that ran it. The solver commits it with the commit key (Ctrl+Enter, in the code field Ctrl+Shift+Enter; the
/// key route's token) once a frame showed it (ADR-D03.32). Undo is session.undo's key (Ctrl+KeyZ).
///
/// The code field is a view of the session's open script (<see cref="ScriptField"/>). The host keeps whose text this is: it
/// is told of each change at once, before the next frame ends a run, and by which route the text came: typed here, or
/// given by the session with the script that it opened. It answers the author class, which the library checks with.
/// </summary>
public sealed class EditorPanel : IShellModule
{
    /// <summary>The key the first registered row gets (the checked key map's form, LP4-8).</summary>
    public const string Key = "Ctrl+Shift+KeyR";
    /// <summary>The panel's own two buttons, Check and Activate, by one name: no row of the command table and no default key.</summary>
    public const string CheckEntry = "editor.check";
    /// <summary>The routes by which this panel's text comes (<see cref="HostLibrary.ProgramText"/>): the solver typed it, or
    /// the session gave it with one of its scripts.</summary>
    private const string Typed = "typed", Opened = "opened";

    private readonly EditorLibrary _library;
    private IntPtr _editor;
    private readonly CodeEdit _code;
    private readonly ItemList _diagnostics;
    /// <summary>The session's own commands, each a button.</summary>
    private readonly VBoxContainer _rows = new() { SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
    /// <summary>What the panel says, in a place that keeps its height, and the press that leads to the first mistake.</summary>
    private readonly HBoxContainer _line = new();
    private readonly RunLine _status;
    private readonly Button _first, _keep, _copy;
    private RunLeft? _value;
    private const int Lines = 2, RefusalLines = 12;
    /// <summary>Whether a run of the solver's ended here: they know the key by then.</summary>
    private bool _ran;
    /// <summary>The field, the lists, the buttons and the lines, in a column that takes the size of its place.</summary>
    private readonly MarginContainer _body;
    private readonly TextChecks _checks;
    private readonly HFlowContainer _offers = new() { Visible = false };
    private bool _dirty = true;
    private bool _focused;
    private readonly OfferedWords _offered = new();
    /// <summary>How often the status line was told something, the same words again included.</summary>
    private uint _says;
    private readonly ClickWait _wait = new();
    /// <summary>The field had the focus when its place was taken out of the window (<see cref="Return"/>).</summary>
    private bool _left;
    /// <summary>The text that the field shows, as the library is asked about it, or null; whether its diagnosis is here, whether a
    /// frame has passed without it, and what the status line said when it was asked for.</summary>
    private TextAsk? _ask;
    private bool _read, _late;
    private string _before = string.Empty;
    private string[] _entries = Array.Empty<string>();
    /// <summary>The exported commands of the text, with their places in the library's units.</summary>
    private readonly List<(string Name, ulong Start, ulong End)> _commands = new();
    private Checked? _checked;
    // The identity of the puzzle that the open solve is at, as the host told it with the text: a script is checked for that one.
    private string _puzzle = string.Empty;
    /// <summary>The active version of each module in the open session, by the digest of its text.</summary>
    private readonly Dictionary<string, string> _active = new();
    /// <summary>The open script that the field shows, by its id, and of which script the newest run is.</summary>
    private string? _script;
    private readonly RunScripts _runs = new();
    /// <summary>The row of Problems that the caret goes to once the field is to be seen.</summary>
    private Problem? _goes;
    /// <summary>The ends of runs that the Console has, and how often the host could have been asked for the last result.</summary>
    private readonly RunEnds _ends = new();
    private uint _asks;
    private readonly SolveRows _registered = new();
    private readonly string _runtime = System.Environment.GetEnvironmentVariable("M600_RUNTIME") ?? string.Empty;
    private string _document => _ask?.Digest ?? string.Empty;
    private string _shown = string.Empty;
    private readonly List<(int Line, int Column)> _places = new();
    // K2 P3: the code field is an open script of the session's store (ScriptField). Why it takes no change, or null, and the
    // choice for a change that the session refused.
    private string? _unavailable;
    private readonly VBoxContainer _choice;
    private readonly Label _refused;
    /// <summary>Whose the shown script is, when it is not the solver's own, and what the host said of its record of the solver's
    /// scripts: it says each line once, so it stays here.</summary>
    private readonly Label _whose, _record;

    private const string StillRead = "the text is still being checked";
    /// <summary>As much of a run's value as the status line shows.</summary>
    private const int Said = 200;

    /// <summary>What the last successful check answered: the candidate the Activate entry switches to.</summary>
    private sealed record Checked(string Module, string[] Entries, string Document, string Candidate, string Reference,
        string? Active)
    {
        public string Names => Named(Module, Entries);
    }

    private static string Named(string? module, IEnumerable<string> entries) =>
        string.Join(", ", entries.Select(entry => $"{module}.{entry}"));

    internal EditorPanel(ShellContext context, bool pane)
    {
        (Context, InPane) = (context, pane);
        var dll = System.Environment.GetEnvironmentVariable("M600_EDITOR_DLL");
        if (string.IsNullOrEmpty(dll))
        {
            throw new ArgumentException("the editor panel needs M600_EDITOR_DLL");
        }
        _library = EditorLibrary.Load(dll);
        try
        {
            if (_library.Create(EditorLibrary.UnitsScalar, out _editor) != EditorLibrary.Ok)
            {
                throw new InvalidOperationException("m6e_create failed");
            }
        }
        catch
        {
            Dispose();
            throw;
        }
        _checks = new TextChecks(Read);
        // The margin is the frame's own (ChromeTheme), as in its other panes.
        _body = new MarginContainer
        {
            Name = "LiveEditor", SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, SizeFlagsVertical = Control.SizeFlags.ExpandFill,
        };
        var column = new VBoxContainer();
        _body.AddChild(column);
        column.AddChild(new Label { Text = "Macro (.6cs)" });
        column.AddChild(_offers);
        _code = new CodeEdit
        {
            CustomMinimumSize = new Vector2(0, 120), SizeFlagsVertical = Control.SizeFlags.ExpandFill, SizeFlagsStretchRatio = 3,
            CodeCompletionEnabled = true,
        };
        _code.TextChanged += Changed;
        _code.TextChanged += ShellAdapters.Services.Typed;
        _code.CodeCompletionRequested += Complete;
        // The field hears this before it acts on the key: without the list, Enter begins a line.
        _code.GuiInput += e =>
        {
            if (e is InputEventKey { Pressed: true, Keycode: Godot.Key.Enter or Godot.Key.KpEnter } && Offers && !_offered.EnterTakes(Now)) _code.CancelCodeCompletion();
        };
        _code.FocusEntered += () => Focus(true);
        _code.FocusExited += () =>
        {
            if (!_left)
            {
                Focus(false);
            }
        };
        // Each rebuild of the frame takes the field out of the window and puts it back, also between two letters. The field keeps the
        // keys through it, and the host is told only of a focus that is really gone. From the second window it takes them along only
        // where the solver is there: a key for the puzzle would write in it. That window may also go by itself, with the last of the text.
        _code.TreeExiting += () =>
        {
            var there = ShellAdapters.Surfaces.Of(Surfaces.Editor) == SurfacePlace.Second;
            if (there)
            {
                if (_code.HasImeText())
                {
                    _code.ApplyIme();
                }
                ShellAdapters.Services.Typed();
            }
            if (_code.HasFocus() && (!there || _code.GetWindow().HasFocus()))
            {
                _left = true;
                Callable.From(Return).CallDeferred();
            }
        };
        column.AddChild(_code);
        _choice = new VBoxContainer { Visible = false };
        _refused = Words();
        _refused.Visible = true;
        _choice.AddChild(_refused);
        var copy = new Button { Text = ScriptField.CopyLabel };
        copy.Pressed += ShellAdapters.Services.Copy;
        _choice.AddChild(copy);
        var take = new Button { Text = ScriptField.TakeLabel };
        take.Pressed += ShellAdapters.Services.Take;
        _choice.AddChild(take);
        column.AddChild(_choice);
        column.AddChild(_whose = Words());
        column.AddChild(_record = Words());
        // In the frame Problems has them.
        column.AddChild(new Label { Text = "Diagnostics", Visible = !pane });
        _diagnostics = new ItemList { CustomMinimumSize = new Vector2(0, 72), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        _diagnostics.Visible = !pane;
        _diagnostics.ItemSelected += index => GoTo((int)index);
        column.AddChild(_diagnostics);
        var own = new HFlowContainer();
        own.AddChild(Press("Check", Check, "Checks the text and makes it a candidate. It runs nothing."));
        own.AddChild(Press("Activate", Activate, "Makes the checked text the active version. It runs nothing."));
        own.AddChild(_keep = Press("Keep", Keep, "Checks and saves the script and keeps its text beside your other copies. Nothing uses it yet."));
        _keep.Visible = false;
        column.AddChild(own);
        var rows = new ScrollContainer { CustomMinimumSize = new Vector2(0, 72), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        rows.AddChild(_rows);
        column.AddChild(rows);
        _status = new RunLine(Copy)
        {
            AutowrapMode = TextServer.AutowrapMode.WordSmart, MaxLinesVisible = Lines, TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis,
            SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, SizeFlagsVertical = Control.SizeFlags.Fill, MouseFilter = Control.MouseFilterEnum.Stop,
        };
        _line.AddChild(_status);
        _first = Press(EditorWords.First, () => GoTo(_places.FindIndex(at => at.Line > 0)), "Goes to the first mistake in the text");
        (_first.Visible, _first.SizeFlagsVertical) = (false, Control.SizeFlags.ShrinkBegin);
        _first.ThemeChanged += Hold;
        _line.AddChild(_first);
        _copy = Press(RunLeft.Word, () => Copy(_value!), RunLeft.Help);
        (_copy.Visible, _copy.SizeFlagsVertical) = (false, Control.SizeFlags.ShrinkBegin);
        _line.AddChild(_copy);
        column.AddChild(_line);
        column.AddChild(new EditorRunKey { Typing = () => _focused, Run = RunAtCaret });
        if (!pane)
        {
            var panel = new PanelContainer { Position = new Vector2(16, 16), Size = new Vector2(720, 860) };
            panel.AddChild(_body);
            Context.Root.AddChild(panel);
        }
        RefreshPalette();
        ShellAdapters.Services.Edits(new CodeText(() => _code.Text, Show, _code.Text));
        ShellAdapters.Surfaces.Changed += Moved;
        ShellAdapters.Lifecycle.ModeChanged += Crossed;
    }

    /// <summary>The window, the root control, the log and the host the shell gave this panel.</summary>
    public ShellContext Context { get; }

    /// <summary>Whether the code field has the main window's keys: the shell then leaves them to it. In the second window it has only
    /// that one's (<see cref="Typing"/>), and the main window's are the puzzle's.</summary>
    public bool TextFocused => ShellAdapters.Surfaces.Typing(Surfaces.Editor, _focused);

    /// <summary>Whether the code field has the keys of the window where it stands.</summary>
    internal bool Typing => _focused;

    /// <summary>Whether the frame's pane shows the body, and whether the library is gone.</summary>
    internal bool InPane { get; }
    internal bool Closed => _editor == IntPtr.Zero;
    internal Control Body => _body;

    /// <summary>The library's example scripts, as <see cref="OwnModules.Samples"/> reads them.</summary>
    internal string Examples => Closed ? "[]" : _library.Examples();

    /// <summary>The solver gave the new script that the field shows this text by a press here, so the host hears of it as of one that
    /// is written here: it is the solver's own (BND.18).</summary>
    internal void Own(string text) => Context.Host.ProgramText(Context.HostHandle, ServiceAnswers.Hash(text), Typed, string.Empty);

    /// <summary>The colours of the words, from the frame's tokens (<see cref="ScriptColours"/>).</summary>
    internal void Colour(CodeHighlighter colours) => _code.SyntaxHighlighter = colours;

    /// <summary>What the frame offers while no script is open: a new one, the line that asks for a file, and the program's modules.</summary>
    internal void Offer(Action create, Action open, Action modules)
    {
        foreach (var (text, press) in new[] { (ScriptField.NewLabel, create), (ScriptField.OpenLabel, open), (OwnModules.Title, modules) })
        {
            var button = new Button { Text = text };
            button.Pressed += press;
            _offers.AddChild(button);
        }
    }

    private void Require(string name, int code)
    {
        if (code != EditorLibrary.Ok)
        {
            throw new InvalidOperationException($"{name} answered {code}: {_library.LastError(_editor)}");
        }
    }

    /// <summary>Whether the list of words is open.</summary>
    private bool Offers => _code.GetCodeCompletionSelectedIndex() >= 0;
    private static double Now => Time.GetTicksMsec() / 1000.0;

    // What the empty field says itself is not said twice. The line shows as much as it has place for, and the whole of it on pointing.
    internal void Say(string text)
    {
        _says++;
        _status.Text = text == _code.PlaceholderText ? string.Empty : text;
        (_status.TooltipText, _status.MaxLinesVisible) = (_status.Text, Lines);
        Holds(null);
    }

    // The value whose beginning the line shows, or null: Copy beside it, or the key that copies on the line, takes the whole of it.
    private void Holds(RunLeft? left)
    {
        _value = left;
        _status.Holds(left);
        _copy.Visible = left != null;
    }

    private void Copy(RunLeft left)
    {
        var said = left.Copy(DisplayServer.ClipboardSet);
        Tells?.Invoke(said, said == RunLeft.Gone);
    }

    /// <summary>What the frame says of a press here that leaves the line as it is, and whether it warns.</summary>
    internal Action<string, bool>? Tells { get; set; }

    // The line's place is as high as its lines and its button, whatever it says, so that nothing moves with an answer but a refused Check.
    private void Hold()
    {
        var lines = Lines * (_status.GetLineHeight() + _status.GetThemeConstant("line_spacing"));
        _line.CustomMinimumSize = new Vector2(0, Math.Max(lines, _first.GetCombinedMinimumSize().Y));
    }

    private static Label Words() => new() { AutowrapMode = TextServer.AutowrapMode.WordSmart, Visible = false };

    private static Button Press(string text, Action does, string help)
    {
        var button = new Button { Text = text, TooltipText = help };
        button.Pressed += does;
        return button;
    }

    private static void Tell(Label words, string? text) => (words.Text, words.Visible) = (text ?? string.Empty, text != null);

    // K2 P2: the opening that the window is in: of no solve in a run of the environment's session, which has one.
    private static SolveOpening Open => ShellAdapters.Lifecycle.Open.Opening;

    // K2 P2: a call that ends the keys on their way may leave the host with another solve open: the window changes to it here
    // (Shell.FollowSolve). Whether it did.
    private bool Follow() => (Context.Root as Shell)?.FollowSolve() == true;

    // K2 P2: ends the keys on their way and says which opening is there then.
    private SolveOpening Settle()
    {
        (Context.Root as ISessionHost)?.SettleKeys();
        return Open;
    }

    // After a rebuild, before the next key: the field has the keys again where it is still to be seen and nothing else took them.
    private void Return()
    {
        _left = false;
        if (Closed || !GodotObject.IsInstanceValid(_code))
        {
            return;
        }
        if (_code.IsVisibleInTree() && _code.GetViewport().GuiGetFocusOwner() == null)
        {
            _code.GrabFocus();
        }
        if (!_code.HasFocus())
        {
            Focus(false);
        }
    }

    private void Focus(bool text)
    {
        _focused = text;
        if (Closed)
        {
            return;
        }
        Context.Host.SetFocus(Context.HostHandle, TextFocused ? HostLibrary.FocusEditor : HostLibrary.FocusPuzzle);
        Follow();
    }

    // Jumble was put on or off: the text is read again for the puzzle that is there now, and a candidate for the other one goes.
    private void Crossed(string? was, string? now) => (_dirty, _checked) = (true, null);

    // The field stands in another window: the host learns whose the main window's keys are now.
    private void Moved() => Focus(_focused);

    /// <summary>The caret as a scalar offset of the whole text (the library's declared units).</summary>
    private ulong Caret()
    {
        var line = _code.GetCaretLine();
        ulong offset = 0;
        for (var i = 0; i < line; i++)
        {
            offset += (ulong)_code.GetLine(i).EnumerateRunes().Count() + 1;
        }
        // Godot's columns count scalars, as the library's units do.
        var scalars = _code.GetLine(line).EnumerateRunes().Count();
        return offset + (ulong)Math.Min(_code.GetCaretColumn(), scalars);
    }

    private void Complete()
    {
        if (_unavailable != null)
        {
            return;
        }
        Sync();
        if (_ask is { } ask)
        {
            _checks.Ask(ask with { Caret = Caret() });
        }
    }

    /// <summary>The words that fit at the caret, where it still is: the solver picks one or none.</summary>
    private void Offered(string words)
    {
        using var answer = JsonDocument.Parse(words);
        foreach (var candidate in answer.RootElement.GetProperty("candidates").EnumerateArray())
        {
            var label = candidate.GetProperty("label").GetString() ?? string.Empty;
            _code.AddCodeCompletionOption(CodeEdit.CodeCompletionKind.PlainText, label, label);
        }
        _code.UpdateCodeCompletionOptions(false);
    }

    /// <summary>The solver typed: the host hears it now, and the text's digest with the next frame.</summary>
    private void Changed()
    {
        _dirty = true;
        Context.Host.ProgramText(Context.HostHandle, string.Empty, Typed, string.Empty);
    }

    /// <summary>Reads the code field again for a step that depends on it: the field reports a change only later in the
    /// frame.</summary>
    private void SyncNow()
    {
        _dirty = true;
        Sync();
    }

    /// <summary>Hands the code field's text to the library's worker, when it changed. The host hears by which route it came, and
    /// says whose it is.</summary>
    private void Sync(string route = Typed)
    {
        if (!_dirty || _unavailable != null)
        {
            return;
        }
        _dirty = false;
        var text = _code.Text;
        var digest = ServiceAnswers.Hash(text);
        var (author, lineage, puzzle) = (_ask?.Author, _ask?.Lineage ?? "[]", _puzzle);
        if (Context.Host.ProgramText(Context.HostHandle, digest, route, string.Empty) == HostLibrary.Ok)
        {
            using var told = JsonDocument.Parse(Context.Host.Answer(Context.HostHandle));
            (author, lineage) = (told.RootElement.GetProperty("author").GetString()!, told.RootElement.GetProperty("lineage").GetRawText());
            _puzzle = puzzle = told.RootElement.GetProperty("identity").GetRawText();
            Tell(_whose, ScriptField.Whose(author, lineage));
            var copy = author == "forked_built_in" ? OwnModules.NameOf(text) : null;
            (_keep.Text, _keep.Visible) = ($"Keep as {copy}", copy != null);
            if (told.RootElement.GetProperty("notice").GetString() is { } notice)
            {
                Tell(_record, notice);
            }
        }
        var stands = ScriptImports.In(text) && Context.Host.OverlayCopies(Context.HostHandle, ScriptImports.Ask) == HostLibrary.Ok ? Context.Host.Answer(Context.HostHandle) : string.Empty;
        var ask = new TextAsk(text, digest, author, lineage, Modules: ScriptImports.With(puzzle, stands));
        if (ask.Same(_ask))
        {
            return;
        }
        // What was found in the text of before is not of this one.
        Unread(ask);
        _checks.Ask(ask);
    }

    private void Unread(TextAsk? ask)
    {
        (_ask, _read, _late, _before) = (ask, false, false, _status.Text);
        _entries = Array.Empty<string>();
        _commands.Clear();
    }

    /// <summary>The library's whole work on one text, on the worker (<see cref="TextChecks"/>).</summary>
    private TextFound Read(TextAsk ask)
    {
        Require("m6e_set_text", _library.SetText(_editor, ask.Text));
        using (var written = JsonDocument.Parse(_library.Answer(_editor)))
        {
            if (written.RootElement.GetProperty("digest").GetString() != ask.Digest)
            {
                throw new InvalidOperationException("the library read other bytes than the field has");
            }
        }
        if (ask.Author is { } author)
        {
            Require("m6e_set_author", _library.SetAuthor(_editor, author, ask.Lineage));
        }
        Require("m6e_set_modules", _library.SetModules(_editor, ask.Modules));
        Require("m6e_diagnose", _library.Diagnose(_editor));
        var found = new TextFound(ask, _library.Answer(_editor));
        if (ask.Caret is { } caret && _library.Complete(_editor, caret) == EditorLibrary.Ok)
        {
            found = found with { Completion = _library.Answer(_editor) };
        }
        if (ask.Candidate)
        {
            found = _library.Check(_editor) == EditorLibrary.Ok ? found with { Checked = _library.Answer(_editor) }
                : found with { Refused = EditorWords.Refused(_library.LastError(_editor), ask.Author) };
        }
        return found;
    }

    /// <summary>What the worker found in the text that the field shows.</summary>
    private void Take()
    {
        foreach (var found in _checks.Take(_ask))
        {
            if (found.Failed is { } why)
            {
                Say($"the text was not checked: {why}");
                continue;
            }
            if (!_read)
            {
                Diagnosed(found.Diagnosis);
            }
            if (found.Of.Candidate)
            {
                Candidate(found);
            }
            if (found.Completion is { } words && _focused && Caret() == found.Of.Caret)
            {
                Offered(words);
            }
        }
    }

    private void Diagnosed(string diagnosis)
    {
        _read = true;
        using var answer = JsonDocument.Parse(diagnosis);
        var root = answer.RootElement;
        _diagnostics.Clear();
        _places.Clear();
        var problems = new List<TextFinding>();
        var empty = EditorWords.IsEmpty(_ask!.Text);
        foreach (var diagnostic in root.GetProperty("diagnostics").EnumerateArray().Where(_ => !empty))
        {
            var at = diagnostic.GetProperty("at");
            var (line, column) = at.ValueKind == JsonValueKind.Object
                ? (at.GetProperty("line").GetInt32(), at.GetProperty("column").GetInt32())
                : (0, 0);
            var (code, summary) = (diagnostic.GetProperty("code").GetString(), diagnostic.GetProperty("summary").GetString());
            _places.Add((line, column));
            _diagnostics.AddItem($"{line}:{column}  {code}  {summary}");
            problems.Add(new TextFinding(ServiceAnswers.Plain(summary), line, column, code));
        }
        // The session has the field's text, so what was found in it is of that document as it is now.
        if (_ask?.Text == _code.Text)
        {
            D03.DocumentProblems.Checked(ShellAdapters.Services.Shows, problems);
        }
        _commands.Clear();
        foreach (var command in root.GetProperty("commands").EnumerateArray())
        {
            var at = command.GetProperty("at");
            if (at.ValueKind == JsonValueKind.Object)
            {
                _commands.Add((command.GetProperty("name").GetString()!, at.GetProperty("start").GetUInt64(),
                    at.GetProperty("end").GetUInt64()));
            }
        }
        var exports = root.GetProperty(root.GetProperty("commands").GetArrayLength() > 0 ? "commands" : "exports");
        _entries = exports.EnumerateArray()
            .Select(e => (e.ValueKind == JsonValueKind.Object ? e.GetProperty("name") : e).GetString()!).ToArray();
        _first.Visible = _places.Exists(at => at.Line > 0);
        // An answer to the solver's press that came since stays.
        if (_status.Text != _before)
        {
            return;
        }
        Say(empty ? EditorWords.Empty : EditorWords.Of(root.GetProperty("verdict").GetString()!, _places.Count, Named(root.GetProperty("module").GetString(), _entries), _ran));
    }

    /// <summary>A frame passed and the text is still being read: what the lists say is of the text of before, so it goes.</summary>
    private void Late()
    {
        _late = true;
        _diagnostics.Clear();
        _places.Clear();
        _first.Visible = false;
        if (_status.Text == _before)
        {
            Say(StillRead);
            _before = _status.Text;
        }
    }

    internal void GoTo(Problem row) => _goes = row;

    private void GoTo(int index)
    {
        if (index >= 0 && index < _places.Count)
        {
            GoTo(_places[index].Line, _places[index].Column);
        }
    }

    private void GoTo(int line, int column)
    {
        if (line <= 0 || column <= 0)
        {
            return;
        }
        _code.SetCaretLine(line - 1);
        _code.SetCaretColumn(column - 1);
        _code.GrabFocus();
    }

    /// <summary>A button for each of the session's language rows, from the host's palette: one press runs one.</summary>
    private void RefreshPalette()
    {
        foreach (var old in _rows.GetChildren())
        {
            _rows.RemoveChild(old);
            old.QueueFree();
        }
        var rows = Context.Host.Palette(Context.HostHandle) == HostLibrary.Ok ? Context.Host.Answer(Context.HostHandle) : null;
        // A change to another solve has filled the list anew (Forget).
        if (Follow() || rows is null)
        {
            return;
        }
        using var palette = JsonDocument.Parse(rows);
        foreach (var entry in palette.RootElement.GetProperty("entries").EnumerateArray())
        {
            if (!entry.GetProperty("language_defined").GetBoolean())
            {
                continue;
            }
            var keys = string.Join(", ", entry.GetProperty("keys").EnumerateArray().Select(k => Keymap.CapName(k.GetString()!)));
            var row = entry.GetProperty("row").GetString() ?? string.Empty;
            var button = Press($"{entry.GetProperty("label").GetString()}  {keys}".TrimEnd(), () => Invoke(row), $"Runs {row}");
            (button.Alignment, button.TextOverrunBehavior) = (HorizontalAlignment.Left, TextServer.OverrunBehavior.TrimEllipsis);
            _rows.AddChild(button);
        }
    }

    /// <summary>Ctrl+Enter in the code field: runs the exported command at the caret, when the text is the version that
    /// the session has active.</summary>
    private void RunAtCaret()
    {
        if (Held() is { } held)
        {
            Say($"nothing ran: {held}");
            return;
        }
        SyncNow();
        var module = _active.Where(active => active.Value == _document).Select(active => active.Key).FirstOrDefault();
        if (module is null)
        {
            Say(_active.Count == 0
                ? "nothing ran: Check and Activate the macro first"
                : "nothing ran: the text differs from the activated version; Check and Activate it first");
            return;
        }
        if (!_read)
        {
            Say($"nothing ran: {StillRead}");
            return;
        }
        var caret = Caret();
        var command = _commands.Where(c => c.Start <= caret && caret <= c.End).Select(c => c.Name).FirstOrDefault();
        if (command is null)
        {
            Say("nothing ran: no exported command is at the cursor");
            return;
        }
        Invoke($"tool.{module}.{command}");
    }

    private void Invoke(string row)
    {
        if (Held() is { } held)
        {
            Say($"{row}: {held}");
            return;
        }
        // K2 P2: the row is of the session that the list was filled in.
        var asked = Open;
        if (Settle() != asked)
        {
            Say($"{row}: {SessionRows.OtherSession}");
            return;
        }
        // K2 P3: the one way of a row to the session, for the session that the window shows.
        var call = ShellAdapters.Services.Invoke(row);
        Say(call.State == SentState.NotSent ? $"{row} was not invoked: {call.Why}" : call.Job != null ? EditorWords.Runs(row)
            : $"{row}: {(call.Receipt is { } receipt ? receipt.Message ?? receipt.Outcome.ToString() : SessionFeed.OutcomeUnknown)}");
    }

    // K2 P3: why the panel's rows cannot run, or null: the session does not have the field's text, or the field has none of it. From the
    // second window none of them does, whether by a button, the list or the run key.
    private string? Held() => ShellAdapters.Surfaces.Refuses(Surfaces.Editor, CheckEntry) ?? ShellAdapters.Services.Held() ?? _unavailable;

    private void Check()
    {
        if (Held() is { } held)
        {
            Say($"not checked: {held}");
            return;
        }
        SyncNow();
        if (_ask is { } ask)
        {
            _checked = null;
            Say(StillRead);
            _checks.Ask(ask with { Candidate = true });
        }
    }

    // The text of a copy goes back among the solver's copies. It activates nothing.
    private void Keep()
    {
        if ((Held() ?? ShellAdapters.Overlay.Session.Off) is { } held)
        {
            Say($"not kept: {held}");
            return;
        }
        SyncNow();
        ShellAdapters.Modules.Keep(_ask?.Lineage ?? "[]");
    }

    /// <summary>The answer to the solver's Check, of the text that the field still shows.</summary>
    private void Candidate(TextFound found)
    {
        if (found.Checked is not { } made)
        {
            Say(_entries.Length == 0 ? "the macro exports no function or command to check" : $"not checked: {found.Refused}");
            // It can name several commands, and the solver goes on from it, so the line gets the place for it until the next answer.
            _status.MaxLinesVisible = RefusalLines;
            return;
        }
        using var answer = JsonDocument.Parse(made);
        var root = answer.RootElement;
        var active = root.GetProperty("active");
        _checked = new Checked(root.GetProperty("module").GetString()!,
            root.GetProperty("entries").EnumerateArray().Select(e => e.GetString()!).ToArray(), _document,
            root.GetProperty("candidate").GetString()!, root.GetProperty("reference").GetString()!,
            active.ValueKind == JsonValueKind.String ? active.GetString() : null);
        Say($"checked: {_checked.Names} is a candidate ({_checked.Candidate[..12]}); "
            + $"Activate makes it the active version{ScriptImports.For(root)}{ScriptImports.Line(root)}");
    }

    private void Activate()
    {
        if (Held() is { } held)
        {
            Say($"not activated: {held}");
            return;
        }
        if (_checked is not { } candidate)
        {
            Say("nothing to activate: Check the macro first");
            return;
        }
        SyncNow();
        if (candidate.Document != _document)
        {
            Say("not activated: the text changed after its check; Check it again");
            return;
        }
        // The library's handle is the worker's until it has no text left.
        if (_checks.Busy)
        {
            Say($"not activated: {StillRead}");
            return;
        }
        var expected = candidate.Active is { } active ? Convert.FromHexString(active) : Array.Empty<byte>();
        if (_library.Activate(_editor, candidate.Module, expected, Convert.FromHexString(candidate.Candidate),
                Convert.FromHexString(candidate.Reference)) != EditorLibrary.Ok)
        {
            Say($"not activated: {EditorWords.Refused(_library.LastError(_editor))}");
            return;
        }
        _checked = candidate with { Active = candidate.Candidate };
        string program;
        using (var activated = JsonDocument.Parse(_library.Answer(_editor)))
        {
            program = activated.RootElement.GetProperty("program").GetRawText();
        }
        // K2 P2: the program and its rows go to the session that is open once the keys on their way have ended.
        _registered.In(Settle());
        var given = Context.Host.SetProgram(Context.HostHandle, program, _runtime) == HostLibrary.Ok;
        var refused = given ? string.Empty : Context.Host.LastError(Context.HostHandle);
        Follow();
        if (!given)
        {
            Say($"not activated: {refused}");
            return;
        }
        _active[candidate.Module] = candidate.Document;
        _runs.Activated(candidate.Module, candidate.Entries, _script, candidate.Document);
        ShellAdapters.Services.Activated();
        foreach (var entry in candidate.Entries)
        {
            var row = $"tool.{candidate.Module}.{entry}";
            if (!_registered.Add(row))
            {
                continue;
            }
            var key = _registered.Count == 1 ? Key : string.Empty;
            var taken = Context.Host.RegisterRow(Context.HostHandle, candidate.Module, entry,
                $"{candidate.Module}.{entry}", key) == HostLibrary.Ok;
            var why = taken ? string.Empty : Context.Host.LastError(Context.HostHandle);
            Follow();
            if (!taken)
            {
                _registered.Remove(row);
                ShellAdapters.Overlay.Session.Registered();
                Say($"activated, but {row} is not in the palette: {why}");
                return;
            }
        }
        // The keys that the customisations give these rows came with them.
        ShellAdapters.Overlay.Session.Registered();
        RefreshPalette();
        Say($"activated: {candidate.Names} runs {candidate.Candidate[..12]}" + (_ran ? string.Empty : $". {EditorWords.RunKey}"));
    }

    /// <summary>Says how the host's newest run ended, and refuses a job whose program the host does not hold.</summary>
    private void Pump()
    {
        if (_wait.Over(ShellAdapters.Views.Waits, _says))
        {
            Say(EditorWords.WaitsNoMore);
        }
        var host = Context.Host;
        while (host.TakeJob(Context.HostHandle, out var job) == HostLibrary.Ok && job != 0)
        {
            using var named = JsonDocument.Parse(host.Answer(Context.HostHandle));
            var module = named.RootElement.GetProperty("module").GetString();
            var (code, detail) = ("EV1:input.module_not_checked", $"no checked version of `{module}` is active");
            host.FinishJob(Context.HostHandle, job, string.Empty, code, detail);
            if (Follow())
            {
                return;
            }
            Say(EditorWords.Ended("failed", detail));
            var row = named.RootElement.GetProperty("row").GetString()!;
            D03.DocumentProblems.Ran(RunLines.Of(null, row, job, null, $"{code}: {detail}", true));
        }
        // Each end is kept until the window has it, so a run that ended while nobody looked is told too.
        if (host.ProgramEnds(Context.HostHandle, _ends.Session, _ends.Last) == HostLibrary.Ok)
        {
            D03.DocumentProblems.Ran(_ends.Read(host.Answer(Context.HostHandle)), _ends.Left);
        }
        // The host writes its whole answer anew for each question. A long one is asked for less often, so that what one run
        // left holds no later frame back.
        if (_asks++ % (1 + Math.Min(_shown.Length / 100_000, 60)) != 0)
        {
            return;
        }
        var answer = host.ProgramResult(Context.HostHandle) == HostLibrary.Ok ? host.Answer(Context.HostHandle) : _shown;
        // The answer of another solve waits for the next frame, when the panel has let go of this one's.
        if (Follow() || answer == _shown)
        {
            return;
        }
        _shown = answer;
        using var newest = JsonDocument.Parse(answer);
        var (run, result, said) = (newest.RootElement.GetProperty("run"), newest.RootElement.GetProperty("result"), _says);
        var ran = run.ValueKind == JsonValueKind.Object ? run.GetProperty("row").GetString()! : string.Empty;
        if (ran.Length > 0)
        {
            _runs.Follow(run.GetProperty("job").GetUInt64(), ran);
        }
        var (line, value, lines) = (_status.Text, _value, _status.MaxLinesVisible);
        Shown(run, result);
        // A run of another script than the one shown is not told here: the Console has its end, and the views have its drawing.
        if (_says != said && !_runs.Here(_script, _document))
        {
            Say(RunScripts.Left(line, ran));
            Holds(value);
            _status.MaxLinesVisible = lines;
            return;
        }
        // What ran is the activated version. Where the field shows another text, the answer says that it is not of that one, also
        // where the line says what the run before it did.
        if (_says != said && run.GetProperty("status").GetString() == "completed" && result.GetProperty("source").GetString() != _document)
        {
            var left = _value;
            Say($"{_status.Text} · it ran the activated version, not the text that is shown");
            Holds(left);
        }
    }

    /// <summary>The newest run's end; its word is the open preview, which only the solver's commit key commits. The changes of a
    /// customisation (K2 C2) become a preview in the frame, which only the solver's Apply commits.</summary>
    private void Shown(JsonElement run, JsonElement result)
    {
        if (run.ValueKind != JsonValueKind.Object || run.GetProperty("status").GetString() is not { } status
            || status == "running")
        {
            return;
        }
        _ran = true;
        // A completed run gives the result its reason, when its word is no preview or a later change voided it.
        var ended = status == "completed" ? result : run;
        if (ended.GetProperty("code").GetString() is { } code)
        {
            var detail = ended.GetProperty("detail").GetString();
            Say(EditorWords.Ended(status, detail));
            // The Console has a run's end since it ended. A later change that made its result void is an entry of its own.
            if (status == "completed" && result.GetProperty("state").GetString() == "void")
            {
                D03.DocumentProblems.Ran(RunLines.Of(null, $"tool.{result.GetProperty("module").GetString()}.{result.GetProperty("entry").GetString()}",
                    result.GetProperty("job").GetUInt64(), null, $"{code}: {detail}", true));
            }
            return;
        }
        if (status == "asks")
        {
            Say(EditorWords.Waits);
            _wait.Begins(_says);
            return;
        }
        if (status != "completed")
        {
            Say(EditorWords.Ended(status, null));
            return;
        }
        if (result.GetProperty("customisation") is { ValueKind: JsonValueKind.Object } changes)
        {
            Say(ShellAdapters.Overlay.Session.Prepare(changes.GetRawText()));
            return;
        }
        var word = result.GetProperty("word");
        var left = new RunLeft(result.GetProperty("output").GetString() ?? string.Empty, result.GetProperty("type").GetString());
        if (run.GetProperty("view").GetString() == "drawn")
        {
            Say("the program drew its view: Script panel 1 shows it");
            return;
        }
        if (word.ValueKind != JsonValueKind.Array)
        {
            Say($"the macro returned {RunLines.Shown((result.GetProperty("output").GetString() ?? "").Trim(), Said)}");
            Holds(left);
            return;
        }
        if (result.GetProperty("state").GetString() != "preview")
        {
            return;
        }
        var text = string.Join(", ",
            word.EnumerateArray().Select(l => l.GetInt32().ToString("+0;-0", CultureInfo.InvariantCulture)));
        Say($"the macro returned word[{RunLines.Shown(text, Said)}] (process); it is the open preview: "
            + "commit it with Ctrl+Enter, in the code field with Ctrl+Shift+Enter");
        Holds(left);
    }

    /// <summary>K2 P2: the host went on in another session, or it reset the open one. The rows, the active versions and what the
    /// panel says are the session's, so they stay with a reset; another session has none of them, and Activate gives it the
    /// checked version again. The new router learns whether the code field has the keys.</summary>
    public void Forget()
    {
        if (_registered.In(Open))
        {
            _active.Clear();
            _runs.Clear();
            _shown = string.Empty;
            _goes = null;
            // Why the field takes no change may be of the solve that is open now.
            Say(_unavailable ?? string.Empty);
        }
        RefreshPalette();
        Focus(_focused);
    }

    public bool OnWindowMessage(uint message, nuint wParam, nint lParam, long qpc) => false;

    public void OnFrame(HostLibrary.Submitted frame, long qpc)
    {
        if (_editor == IntPtr.Zero)
        {
            return;
        }
        _offered.Look(Offers, Now);
        var before = _ask;
        Sync();
        Take();
        if (!_read && !_late && _ask != null && ReferenceEquals(before, _ask))
        {
            Late();
        }
        if (_goes is { } row && _code.IsVisibleInTree())
        {
            _goes = null;
            if (ShellAdapters.Services.Shows == row.At!.Of)
            {
                GoTo(row.Lands, row.At.Column);
            }
        }
        // The question for a run's end first answers every key on its way, in this thread: it waits until there is none, so
        // that a turn holds no frame.
        if (Context.Root is Shell { KeysWaiting: true })
        {
            return;
        }
        Pump();
    }

    // K2 P3: the field shows a text of the session's scripts, or none and why. The way back in the field's own history ends
    // where another text or another script comes (ScriptView.Over), and that one is checked anew: what was found in another script
    // goes with it. The host hears at once that this text was not typed here: a change that the solver makes to it comes after.
    private void Show(ScriptView view)
    {
        var (sets, anew) = view.Over(_code.Text);
        if (sets)
        {
            _code.Text = view.Text;
        }
        if (anew)
        {
            _dirty = true;
            _code.ClearUndoHistory();
        }
        _code.Editable = view.Unavailable == null;
        _unavailable = view.Unavailable;
        _refused.Text = view.Unavailable ?? "";
        _code.PlaceholderText = view.Text.Length == 0 ? _refused.Text : string.Empty;
        // An empty field that takes nothing takes no keys either.
        _code.FocusMode = _code.PlaceholderText.Length == 0 ? Control.FocusModeEnum.All : Control.FocusModeEnum.None;
        _offers.Visible = view.Unavailable == ScriptField.NoScript;
        _choice.Visible = view.Refused;
        _script = ShellAdapters.Services.Shows?.Id ?? (view.Other ? null : _script);
        if (view.Other)
        {
            // What the line said was of the script before.
            Say(string.Empty);
            _checked = null;
            Unread(null);
            _diagnostics.Clear();
            _places.Clear();
            _first.Visible = false;
        }
        if (view.Unavailable is { } why)
        {
            if (anew)
            {
                Context.Host.ProgramText(Context.HostHandle, string.Empty, Opened, string.Empty);
                Tell(_whose, null);
                _keep.Visible = false;
            }
            // The session does not have this text, or there is none: nothing that was found is of it.
            Unread(null);
            Say(why);
        }
        else if (anew || _ask == null)
        {
            _dirty = true;
            Sync(Opened);
        }
    }

    public void OnPresented(HostLibrary.Presented row)
    {
    }

    public void Dispose()
    {
        // The text comes home while the session can still take it.
        ShellAdapters.Surfaces.Put(Surfaces.Editor, null);
        ShellAdapters.Surfaces.Changed -= Moved;
        ShellAdapters.Lifecycle.ModeChanged -= Crossed;
        ShellAdapters.Services.Edits(null);
        _checks?.End();
        if (_code is { } code)
        {
            // The frame may stand on without the core: the text stays in view and takes nothing.
            (code.Editable, _unavailable) = (false, "the core is closed");
        }
        if (_editor != IntPtr.Zero)
        {
            _library.Destroy(_editor);
            _editor = IntPtr.Zero;
        }
        _library.Dispose();
    }
}
