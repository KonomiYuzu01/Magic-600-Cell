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
/// the explicit switch to the candidate of the text that the field shows, which it checks first where that text has no clean check
/// (<see cref="ActivatePress"/>); the host gets that version's program and checks it again. After the
/// first activation of an entry in a session, the host registers it as a language overlay row, tool.module.entry, with
/// the key <see cref="Key"/> for the first such row, and there is a button for each of the session's language rows from the
/// host's palette. Another session starts with none.
///
/// Run: Ctrl+Enter in the code field runs the exported command at the caret (<see cref="EditorRunKey"/>), and only when
/// the text is the activated version's; a language row also runs by its button and by its key through the host's router.
/// Either queues a program job in the host's command layer, which the host runs on a thread of its own. Each frame the
/// panel reads the newest run and the last result from the host and says how it ended; what it left goes to the Console. The inputs that a
/// command takes are controls above the text (<see cref="ScriptControlsPanel"/>): a turn of one runs a script that only reads. A
/// run holds no token and the panel commits nothing: a word the macro proposes or returns becomes the open preview, with its provenance block, inside the
/// command that ran it. The solver commits it with the commit key (Ctrl+Enter, in the code field Ctrl+Shift+Enter; the
/// key route's token) once a frame showed it (ADR-D03.32). Undo is session.undo's key (Ctrl+KeyZ).
///
/// The code field is a view of the session's open script (<see cref="ScriptField"/>). The host keeps whose text this is: it
/// is told of each change at once, before the next frame ends a run, and by which route the text came: typed here, or
/// given by the session with the script that it opened. It answers the author class, which the library checks with.
///
/// What was active when the solve was closed is active again after it is opened (<see cref="ScriptsBack"/>), each version from a whole check
/// of its kept text, in a library handle of its own. Nothing runs by it, and the text in the field stays.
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
    /// <summary>The session's own commands, each a button at a place of its own (K2 A-03), and the part of them that is in sight.</summary>
    private readonly VBoxContainer _rows = new() { SizeFlagsHorizontal = Control.SizeFlags.ExpandFill };
    private readonly ScrollContainer _scroll;
    private readonly KeptRows _kept = new();
    private readonly Dictionary<string, Button> _buttons = new(StringComparer.Ordinal);
    /// <summary>What the panel says, in a place that keeps its height, and the press that leads to the first mistake.</summary>
    private readonly BarRow _line = new();
    private readonly RunLine _status;
    private readonly Button _first, _keep, _copy, _all;
    private RunLeft? _value;
    private const int Lines = 2;
    /// <summary>The whole of what the line says, in a box under the text (K2 A-06): whether the line opens it by itself, and which line it has.</summary>
    private readonly ReadText _whole;
    private bool _opens;
    private uint _has, _boxed;
    /// <summary>What the line says of the scripts that are not shown, and, while a run of one of them is told, what is said of it.</summary>
    private readonly ScriptLines _lines = new();
    private SaidLine? _aside;
    /// <summary>The number of the last line that a read of the text said: another read says it again.</summary>
    private uint _found;
    /// <summary>The place in the text that the solver was led to, drawn over the field.</summary>
    private readonly Control _mark = new() { MouseFilter = Control.MouseFilterEnum.Ignore };
    private (int Line, int Column)? _marked;
    /// <summary>Whether a run of the solver's ended here: they know the key by then.</summary>
    private bool _ran;
    /// <summary>The field, the lists, the buttons and the lines, in a column that takes the size of its place.</summary>
    private readonly MarginContainer _body;
    private readonly TextChecks _checks;
    private readonly HFlowContainer _offers = new() { Visible = false };
    private bool _dirty = true;
    // Whether the last check was made while a key or an act had the session.
    private bool _again;
    private bool Away => Context.Root is Shell { KeysWaiting: true };
    private bool _focused;
    private readonly OfferedWords _offered = new();
    /// <summary>How often the status line was told something, the same words again included.</summary>
    private uint _says;
    private readonly ClickWait _wait = new();
    private readonly OpenWord _word = new();
    /// <summary>The field had the focus when its place was taken out of the window (<see cref="Return"/>).</summary>
    private bool _left;
    /// <summary>The text that the field shows, as the library is asked about it, or null; whether its diagnosis is here, whether a
    /// frame has passed without it, and what the status line said when it was asked for.</summary>
    private TextAsk? _ask;
    private bool _read, _late;
    private string? _before = string.Empty;
    /// <summary>Until when the answer to an Activate that the typing ended stands against the reads of the text (milliseconds).</summary>
    private long _stands;
    private string[] _entries = Array.Empty<string>();
    /// <summary>The exported commands of the text, with their places in the library's units.</summary>
    private readonly List<(string Name, ulong Start, ulong End)> _commands = new();
    private Checked? _checked;
    private readonly ActivatePress _press = new();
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
    private readonly VoidOnce _voided = new();
    private uint _asks;
    private readonly SolveRows _registered = new();
    /// <summary>The row that has <see cref="Key"/>, or null while none has it.</summary>
    private string? _keyed;
    /// <summary>The key was pressed in a script's box: its row runs once the host has the number.</summary>
    private bool _keyDue;
    /// <summary>What the solve's folder has of its scripts, and the opening that it was read for.</summary>
    private readonly SolveScripts _saved = new();
    private (SolveOpening Opening, string? Folder)? _place;
    /// <summary>The versions that become active again, the library handle that their checks alone use, and whether their rows come now.</summary>
    private readonly ScriptsBack _back;
    private readonly BackHost _backHost;
    private IntPtr _backEditor;
    private bool _rowsCome;
    /// <summary>What is to be said of the kept file, once the window is in the solve.</summary>
    private string? _lost;
    private readonly ScriptControlsPanel _controls;
    /// <summary>What the controls were shown for last.</summary>
    private (uint Change, string? Script, string Text, (string Row, string Name)? Wants)? _controlled;
    private readonly string _runtime = System.Environment.GetEnvironmentVariable("M600_RUNTIME") ?? string.Empty;
    private string _document => _ask?.Digest ?? string.Empty;
    private string _shown = string.Empty;
    /// <summary>What that answer told, and what is said beside the panel's line now (<see cref="Beside"/>).</summary>
    private ProgramLeft _newest = ProgramLeft.None;
    private string? _beside;
    private readonly Label _other;
    private readonly List<(int Line, int Column, string Text)> _places = new();
    // K2 P3: the code field is an open script of the session's store (ScriptField). Why it takes no change, or null, and the
    // choice for a change that the session refused.
    private string? _unavailable;
    private readonly VBoxContainer _choice;
    private readonly Label _refused;
    /// <summary>Whose the shown script is, when it is not the solver's own, and what the host said of its record of the solver's
    /// scripts: it says each line once, so it stays here.</summary>
    private readonly Label _whose, _record, _library_;
    private readonly HFlowContainer _takes = new() { Visible = false };
    // Q9.4: editor menu (wrapping switch), cursor reference popup, inline find/replace bar, and persisted wrap settings.
    private readonly MenuButton _menu;
    private readonly EditorWrapSettings _wrap;
    private readonly EditorFindBar _find;
    private readonly EditorLookupPopup _lookup;
    private readonly Control _overlay = new() { MouseFilter = Control.MouseFilterEnum.Ignore, ZIndex = 10 };
    /// <summary>The place that the reference asked about last, until its words come.</summary>
    private ulong? _lookupAt;

    private const string StillRead = "the text is still being checked";
    /// <summary>As much of a run's value as the status line shows.</summary>
    private const int Said = 200, SaveWordMenuId = 900;

    /// <summary>What the last successful check answered: the candidate the Activate entry switches to. Of: the text that it was, as the library
    /// was asked about it. Uses: which text each of its imports uses, in words.</summary>
    private sealed record Checked(string Module, string[] Entries, string Document, string Candidate, string Reference,
        string? Active, TextAsk Of, string Uses)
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
        _checks = new TextChecks(ask => Read(_editor, ask));
        (_back, _backHost) = (new ScriptsBack(ReadBack), new BackHost(this));
        // The margin is the frame's own (ChromeTheme), as in its other panes.
        _body = new MarginContainer
        {
            Name = "LiveEditor", SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, SizeFlagsVertical = Control.SizeFlags.ExpandFill,
        };
        // K2 A-03: what comes, goes and grows stands in the upper part and takes its room from the text alone. The buttons and the line are in the
        // lower part, whose share stays, so that none of them moves under the pointer.
        var column = new VBoxContainer();
        _body.AddChild(column);
        var upper = _upper = new VBoxContainer { SizeFlagsVertical = Control.SizeFlags.ExpandFill, SizeFlagsStretchRatio = 2 };
        column.AddChild(upper);
        var lower = _lower = new VBoxContainer { SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        column.AddChild(lower);
        _menu = new MenuButton { Name = "EditorMenu", Text = "Editor", FocusMode = Control.FocusModeEnum.All, TooltipText = "Reference, find, replace, and line wrapping" };
        var popup = _menu.GetPopup();
        popup.AddItem("Reference (F1)", 0);
        popup.AddItem("Find (Ctrl+F)", 1);
        popup.AddItem("Replace (Ctrl+H)", 2);
        popup.AddSeparator();
        popup.AddCheckItem("Wrap long lines", 3);
        popup.AddSeparator();
        popup.AddItem("Save to the shelf", 4);
        popup.AddItem(OwnTools.StageWord, 5);
        popup.IdPressed += id => { if (id == 0) OpenLookup(); else if (id == 1) OpenFind(false); else if (id == 2) OpenFind(true); else if (id == 3) ToggleWrap(); else if (id == 4) SaveSelectionToLibrary(); else if (id == 5) ShellAdapters.Modules.Stage(); };
        _find = new EditorFindBar();
        upper.AddChild(_header = new EditorHeader(_menu, _find));
        upper.AddChild(_offers);
        upper.AddChild(_controls = new ScriptControlsPanel(ShellAdapters.Views.Inputs, _saved)
        {
            Held = Held, Says = Say, Picks = ShellAdapters.Views.Picks, Leaves = () => ShellAdapters.Views.Escape(), Changed = () => _controlled = null, KeyRuns = KeyInBox,
        });
        _code = new CodeEdit
        {
            CustomMinimumSize = new Vector2(0, 96), SizeFlagsVertical = Control.SizeFlags.ExpandFill, SizeFlagsStretchRatio = 3,
            CodeCompletionEnabled = true, GuttersDrawLineNumbers = true,
        };
        ScriptMargin.On(_code, line => _places.Any(place => place.Line == line + 1) ? PartStates.Wrong : PartStates.Rest);
        var codeMenu = _code.GetMenu();
        codeMenu.AddSeparator();
        codeMenu.AddItem("Save to the shelf", SaveWordMenuId);
        codeMenu.IdPressed += id => { if (id == SaveWordMenuId) SaveSelectionToLibrary(); };
        _wrap = new EditorWrapSettings(OverlaySession.ResolveFolder(System.Environment.GetEnvironmentVariable(OverlaySession.FolderVariable), OS.GetUserDataDir()));
        ApplyWrap();
        _code.TextChanged += Changed;
        _code.TextChanged += ShellAdapters.Services.Typed;
        _code.CodeCompletionRequested += Complete;
        // The field hears this before it acts on the key: without the list, Enter begins a line.
        _code.GuiInput += e =>
        {
            if (e is InputEventKey { Pressed: true, Keycode: Godot.Key.Enter or Godot.Key.KpEnter } && Offers && !_offered.EnterTakes(Now)) _code.CancelCodeCompletion();
        };
        _code.FocusEntered += () => Focus(true);
        _code.CaretChanged += Places;
        _code.GuiInput += e =>
        {
            if (InCell && (e.IsActionPressed("ui_undo") || e.IsActionPressed("ui_redo"))) ShellAdapters.Services.Now!.Notebooks.StepsBack = true;
        };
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
        _code.AddChild(_mark);
        _mark.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
        _mark.Draw += DrawMark;
        _mark.Draw += () => CapNoteLines.Draw(_code, _mark);
        // Where the word stands is known once the field has drawn its lines.
        _code.Draw += _mark.QueueRedraw;
        upper.AddChild(_code);
        _whole = new ReadText
        {
            Name = "WholeLine", Editable = false, FocusMode = Control.FocusModeEnum.Click, WrapMode = TextEdit.LineWrappingMode.Boundary, Visible = false,
            CustomMinimumSize = new Vector2(0, 60), SizeFlagsVertical = Control.SizeFlags.ExpandFill, SizeFlagsStretchRatio = 2,
        };
        upper.AddChild(_whole);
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
        upper.AddChild(_choice);
        upper.AddChild(_whose = Words());
        upper.AddChild(_library_ = Words());
        upper.AddChild(_takes);
        upper.AddChild(_record = Words());
        upper.AddChild(_other = Words());
        // In the frame Problems has them.
        upper.AddChild(new Label { Text = "Diagnostics", Visible = !pane });
        _diagnostics = new ItemList { CustomMinimumSize = new Vector2(0, 72), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        _diagnostics.Visible = !pane;
        _diagnostics.ItemSelected += index => GoTo((int)index);
        upper.AddChild(_diagnostics);
        var own = _own = new BarRow();
        own.AddChild(Press("Check", Check, "Checks the text and makes it a candidate. It runs nothing."));
        own.AddChild(Press("Activate", Activate, "Checks the text and makes it the active version. It runs nothing."));
        own.Grows(_keep = Press("Keep", Keep, "Checks and saves the script and keeps its text beside your other copies. Nothing uses it yet."));
        // It has the rest of the row, and a further one in a pane that is too narrow for its first letters.
        (_keep.Visible, _keep.TextOverrunBehavior) = (false, TextServer.OverrunBehavior.TrimEllipsis);
        lower.AddChild(own);
        _scroll = new ScrollContainer { CustomMinimumSize = new Vector2(0, 72), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        _scroll.AddChild(_rows);
        lower.AddChild(_scroll);
        _status = new RunLine(Copy)
        {
            AutowrapMode = TextServer.AutowrapMode.WordSmart, MaxLinesVisible = Lines, TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis,
            SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, SizeFlagsVertical = Control.SizeFlags.Fill, MouseFilter = Control.MouseFilterEnum.Stop,
        };
        // Each button has an end of the line for itself, and Copy only stands beside Show all: none comes to where another one was.
        _first = Press(EditorWords.First, () => GoTo(_places.FindIndex(at => at.Line > 0)), "Goes to the first mistake in the text and says it");
        (_first.Visible, _first.SizeFlagsVertical) = (false, Control.SizeFlags.ShrinkBegin);
        _first.ThemeChanged += Hold;
        _line.AddChild(_first);
        _line.Grows(_status);
        _copy = Press(RunLeft.Word, () => Copy(_value!), RunLeft.Help);
        (_copy.Visible, _copy.SizeFlagsVertical) = (false, Control.SizeFlags.ShrinkBegin);
        _line.AddChild(_copy);
        _all = Press(EditorWords.ShowAll, () => _whole.Visible = _all!.ButtonPressed, "Shows the whole of this line under the text");
        (_all.Visible, _all.ToggleMode, _all.SizeFlagsVertical) = (false, true, Control.SizeFlags.ShrinkBegin);
        _line.AddChild(_all);
        lower.AddChild(_line);
        _lookup = new EditorLookupPopup();
        _overlay.AddChild(_lookup);
        _body.AddChild(_overlay);
        _code.TextChanged += _lookup.TextChanged;
        column.AddChild(new EditorRunKey
        {
            Typing = () => _focused, Run = RunAtCaret, Lookup = OpenLookup, Save = SaveToLibrary, Find = OpenFind, Nearer = key => EditorRunKey.Nearest(key, _code, Offers, _lookup, _find),
        });
        if (!pane)
        {
            var panel = new PanelContainer { Position = new Vector2(16, 16), Size = new Vector2(720, 860) };
            panel.AddChild(_body);
            Context.Root.AddChild(panel);
        }
        RefreshPalette();
        ShellAdapters.Services.Edits(new CodeText(() => _code.Text, Takes, _code.Text));
        ShellAdapters.Surfaces.Changed += Moved;
        ShellAdapters.Lifecycle.ModeChanged += Crossed;
        ShellAdapters.Overlay.Session.Changed += ModulesChanged;
        ShellAdapters.Modules.Changed += Reshelve;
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

    /// <summary>The solver began a new cell of a notebook by a press here. It opens empty, as a new script does, and gets its first
    /// lines after that, so that it does not take the class of what the host held before.</summary>
    internal void Begins(string text)
    {
        Context.Host.ProgramText(Context.HostHandle, ServiceAnswers.Hash(string.Empty), Opened, string.Empty);
        Own(text);
    }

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

    private void Require(IntPtr editor, string name, int code)
    {
        if (code != EditorLibrary.Ok)
        {
            throw new InvalidOperationException($"{name} answered {code}: {_library.LastError(editor)}");
        }
    }

    /// <summary>Whether the list of words is open.</summary>
    private bool Offers => _code.GetCodeCompletionSelectedIndex() >= 0;
    private static double Now => Time.GetTicksMsec() / 1000.0;

    // What the empty field says itself is not said twice. The line shows as much as it has place for, and the whole of it on pointing.
    internal void Say(string text)
    {
        // What is said of a run of another script goes to that script's line.
        if (_aside != null)
        {
            _aside = new SaidLine(text);
            return;
        }
        _says++;
        _status.Text = text == _code.PlaceholderText ? string.Empty : text;
        _status.TooltipText = _status.Text;
        _opens = false;
        Holds(null);
    }

    // The same on the line that is shown, also while a run of another script is told.
    private void LineSay(string text)
    {
        var aside = _aside;
        _aside = null;
        Say(text);
        _aside = aside;
    }

    // The value whose beginning the line shows, or null: Copy beside it, or the key that copies on the line, takes the whole of it.
    private void Holds(RunLeft? left)
    {
        if (_aside != null)
        {
            _aside = _aside with { Value = left };
            return;
        }
        _value = left;
        _status.Holds(left);
        _copy.Visible = left != null;
    }

    private void Copy(RunLeft left)
    {
        var said = left.Copy(DisplayServer.ClipboardSet);
        Tells?.Invoke(said, said == RunLeft.Gone);
    }

    // Once a frame: Show all stands beside a value and beside a line that has no room for its words, and the box has the line that is there now. It
    // stays open from one value to the next, and it opens by itself for a refusal.
    private void Whole()
    {
        if (_has != _says)
        {
            _has = _says;
            _whole.Visible = _opens || _whole.Visible && _value != null;
            _all.SetPressedNoSignal(_whole.Visible);
        }
        _all.Visible = _value != null || _whole.Visible || _status.GetLineCount() > Lines;
        if (_whole.Visible && _boxed != _says)
        {
            _boxed = _says;
            _whole.Text = new SaidLine(_status.Text, _value).Whole;
        }
    }

    /// <summary>What the frame says of a press here that leaves the line as it is, and whether it warns.</summary>
    internal Action<string, bool>? Tells { get; set; }

    // The line's place is as high as its lines and its button, whatever it says, so that nothing moves with an answer.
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

    // Customisations changed (such as putting an own copy in use or taking it back): refresh an importing script's diagnosis.
    private void ModulesChanged()
    {
        if (_ask != null && ScriptImports.In(_ask.Text))
        {
            _dirty = true;
        }
    }

    // The field stands in another window: the host learns whose the main window's keys are now.
    private void Moved() => Focus(_focused);

    // ----- P7: the editor in the page of a notebook -----

    private readonly VBoxContainer _upper, _lower;
    private readonly BarRow _own;
    private readonly EditorHeader _header;

    /// <summary>The library that reads the scripts and the notebooks.</summary>
    internal EditorLibrary Library => _library;
    /// <summary>The library ends with this panel.</summary>
    internal Action? Ending { get; set; }
    /// <summary>Whether the field has the cell in hand of a notebook. Then the page has the buttons and the words of a run.</summary>
    internal bool InCell { get; private set; }
    /// <summary>The run key in a cell.</summary>
    internal Action? RunsCell { get; set; }
    /// <summary>Where the solver was in the cell that is shown, or null for a script of its own, and what keeps it.</summary>
    internal (Func<CellPlace?>? Shows, Action<string, CellPlace>? Keeps) Place { get; set; }

    // ----- P7: the runs of the cells -----

    private IntPtr _cellEditor;
    private TextChecks? _cellChecks;

    /// <summary>Who runs the cells of the notebooks. They go by the panel's library and host, as its own scripts do.</summary>
    internal CellRunner? Cells { get; private set; }

    /// <summary>The host's pictures, for the page of cells.</summary>
    internal IPictureCalls Pictures() => new HostPictures(this);

    private sealed class HostPictures(EditorPanel panel) : IPictureCalls
    {
        private readonly HostLibrary _host = panel.Context.Host;
        public IntPtr Make(byte[] bytes) => _host.PictureNew(bytes, out var made) == HostLibrary.Ok ? made : IntPtr.Zero;
        public byte[] Bytes(IntPtr picture) => _host.PictureBytes(picture, out var bytes) == HostLibrary.Ok ? bytes.ToArray() : [];
        public void Free(IntPtr picture) => _host.PictureFree(picture);
        public (ulong Ticket, string? Why) Read(string request) => (_host.PictureRead(panel.Context.HostHandle, request, out var ticket) == HostLibrary.Ok) ? (ticket, null) : (0, _host.LastError(panel.Context.HostHandle));
        public (ulong Ticket, string? Why) Add(string request, IntPtr picture) => picture == IntPtr.Zero ? (0, "there is no room for it")
            : _host.PictureAdd(panel.Context.HostHandle, request, picture, out var ticket) == HostLibrary.Ok ? (ticket, null) : (0, _host.LastError(panel.Context.HostHandle));
        public (string? Answer, IntPtr Picture) Take() => _host.PictureTake(panel.Context.HostHandle, out var picture) == HostLibrary.Ok ? (_host.Answer(panel.Context.HostHandle), picture) : (null, picture);
    }

    /// <summary>Which text each import uses now.</summary>
    internal string Stands => Context.Host.OverlayCopies(Context.HostHandle, ScriptImports.Ask) == HostLibrary.Ok ? Context.Host.Answer(Context.HostHandle) : string.Empty;

    /// <summary>Makes it, once. <paramref name="solve"/>: where the solve stands.</summary>
    internal CellRunner Runner(Func<SolveNow?> solve, Action<ulong> stop) => Cells ??= new CellRunner(new Bench(this, solve, stop));

    private sealed class Bench(EditorPanel panel, Func<SolveNow?> solve, Action<ulong> stop) : ICellBench
    {
        private HostLibrary Host => panel.Context.Host;
        private IntPtr Handle => panel.Context.HostHandle;

        public string? Held => ShellAdapters.Surfaces.Refuses(Surfaces.Editor, CheckEntry) ?? ShellAdapters.Services.Held() ?? ShellAdapters.Unsent.Why;
        public SolveNow? Solve => solve();

        public TextAsk? Ask(CellRun run)
        {
            // The field tells of its own text, also of a letter of this frame.
            var shown = panel.InCell && panel._script?.EndsWith("\n" + run.Cell, StringComparison.Ordinal) == true;
            if (shown)
            {
                panel.SyncNow();
                if (panel._ask is { } known && known.Digest == run.Digest) return known with { Caret = null };
            }
            if (Host.ProgramText(Handle, run.Digest, Opened, string.Empty) != HostLibrary.Ok) return null;
            using var told = JsonDocument.Parse(Host.Answer(Handle));
            var (author, lineage, puzzle) = (told.RootElement.GetProperty("author").GetString()!, told.RootElement.GetProperty("lineage").GetRawText(), told.RootElement.GetProperty("identity").GetRawText());
            var stands = ScriptImports.In(run.Text) && Host.OverlayCopies(Handle, ScriptImports.For(run.Text)) == HostLibrary.Ok ? Host.Answer(Handle) : string.Empty;
            // The host goes by the text that the field shows, and that is another one.
            if (panel._ask is { } field) Host.ProgramText(Handle, field.Digest, Opened, panel._script is { } script && !NotebookField.IsCell(script) ? JsonSerializer.Serialize(new[] { script }) : string.Empty);
            return new TextAsk(run.Text, run.Digest, author, lineage, Modules: ScriptImports.With(puzzle, stands));
        }

        public void Check(TextAsk ask) => (panel._cellChecks ??= new TextChecks(one => panel.Made(ref panel._cellEditor, one))).Ask(ask);
        public IEnumerable<TextFound> Found() => panel._cellChecks?.All() ?? [];

        public string? Give(string program, string module, IReadOnlyList<string> entries, TextAsk of)
        {
            panel._registered.In(panel.Settle());
            var given = Host.SetProgram(Handle, program, panel._runtime) == HostLibrary.Ok;
            var why = given ? null : Host.LastError(Handle);
            panel.Follow();
            if (why != null) return ServiceAnswers.Plain(why);
            ShellAdapters.Services.Activated();
            // The version of a script's own module is another one by now.
            panel._active.Remove(module);
            // Its controls stand above the text that it was made of, and above no other (P7.33).
            panel._runs.Activated(module, entries, null, of.Digest);
            panel.Tools.Set(module, entries);
            panel._controlled = default;
            var no = panel.Register(module, entries);
            ShellAdapters.Overlay.Session.Registered();
            return no;
        }

        public SentCall Invoke(string row)
        {
            var asked = Open;
            return panel.Settle() != asked ? new SentCall(SentState.NotSent, Why: SessionRows.OtherSession) : ShellAdapters.Services.Invoke(row);
        }

        public void Stop(ulong job) => stop(job);
        public void Leave() => ShellAdapters.Views.Escape();

        public string? Share(ulong job, ulong share)
        {
            if (Held is { } held) return held;
            return Host.RunShare(Handle, job, share) is var code && code == HostLibrary.Ok ? null : code == HostLibrary.Unavailable ? "the session is busy" : ServiceAnswers.Plain(Host.LastError(Handle));
        }

        public string? At(string cell)
        {
            if (!panel.InCell || panel._script?.EndsWith("\n" + cell, StringComparison.Ordinal) != true || !panel._read) return null;
            var caret = panel.Caret();
            return panel._commands.Where(c => c.Start <= caret && caret <= c.End).Select(c => c.Name).FirstOrDefault();
        }
    }

    private void Places()
    {
        if (InCell && !_shows && _script is { } cell && NotebookField.IsCell(cell)) Place.Keeps?.Invoke(cell, NotebookView.PlaceOf(_code));
    }

    /// <summary>The editor as the page takes it in.</summary>
    internal LiveEditor Live() => new(_body, _code, Cell, () => Offers || _lookup.Visible || _code.HasImeText(), new ScriptInks(ScriptWords.Keywords, ScriptWords.Types, ScriptWords.References));

    // In a cell the field is as high as its text, and what acts on a whole script stands at the page.
    private void Cell(bool cell)
    {
        InCell = cell;
        (_own.Visible, _scroll.Visible, _menu.Visible) = (!cell, !cell, !cell);
        _header.Row.Visible = !cell;
        _code.ScrollFitContentHeight = cell;
        _code.CustomMinimumSize = new Vector2(0, cell ? 0 : 96);
        _code.ScrollPastEndOfFile = false;
        foreach (var part in new Control[] { _upper, _lower, _body }) part.SizeFlagsVertical = cell ? Control.SizeFlags.Fill : Control.SizeFlags.ExpandFill;
    }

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
            _lookupAt = null;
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
        // Retire the press at the edit, even if Undo restores the same bytes before the next frame.
        if (_ask?.Text != _code.Text && _press.Ends())
        {
            LineSay(EditorWords.ChangedUnchecked);
            _stands = System.Environment.TickCount64 + 4000;
        }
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
        // While the session is away nobody can say whose text this is with all that it imports, so it is checked once more after that.
        _again = Away;
        var text = _code.Text;
        var digest = ServiceAnswers.Hash(text);
        string? author;
        string lineage, puzzle = _puzzle;
        // Two scripts can have one text, so the host is told which of them was opened.
        var opened = route == Opened && _script != null && !NotebookField.IsCell(_script) ? JsonSerializer.Serialize(new[] { _script }) : string.Empty;
        if (Context.Host.ProgramText(Context.HostHandle, digest, route, opened) == HostLibrary.Ok)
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
        else
        {
            (author, lineage) = ("unknown", "[]");
            Tell(_whose, ScriptField.Whose(author, lineage));
            _keep.Visible = false;
        }
        var stands = ScriptImports.In(text) && Context.Host.OverlayCopies(Context.HostHandle, ScriptImports.For(text)) == HostLibrary.Ok ? Context.Host.Answer(Context.HostHandle) : string.Empty;
        Shelf(text, digest, stands);
        var ask = new TextAsk(text, digest, author, lineage, Modules: ScriptImports.With(puzzle, stands));
        if (ask.Same(_ask))
        {
            return;
        }
        // What was found in the text of before is not of this one.
        Unread(ask);
        if (_press.Waits && !_press.For(ask))
        {
            Say(_press.Why(Here, ask));
            _press.Ends();
        }
        _checks.Ask(ask);
    }

    private void Unread(TextAsk? ask)
    {
        // A background diagnosis must not replace the answer to Activate while the solver types.
        (_ask, _read, _late, _before) = (ask, false, false, _status.Text == EditorWords.ChangedUnchecked && System.Environment.TickCount64 < _stands ? null : _status.Text);
        Mark(null);
        _entries = Array.Empty<string>();
        _commands.Clear();
    }

    /// <summary>The library's whole work on one text, on the worker (<see cref="TextChecks"/>), with the handle that is that worker's.</summary>
    private TextFound Read(IntPtr editor, TextAsk ask)
    {
        void Require(string name, int code) => this.Require(editor, name, code);
        Require("m6e_set_text", _library.SetText(editor, ask.Text));
        using (var written = JsonDocument.Parse(_library.Answer(editor)))
        {
            if (written.RootElement.GetProperty("digest").GetString() != ask.Digest)
            {
                throw new InvalidOperationException("the library read other bytes than the field has");
            }
        }
        if (ask.Author is { } author)
        {
            Require("m6e_set_author", _library.SetAuthor(editor, author, ask.Lineage));
        }
        Require("m6e_set_modules", _library.SetModules(editor, ask.Modules));
        Require("m6e_diagnose", _library.Diagnose(editor));
        string? CompleteAt(ulong pos) => _library.Complete(editor, pos) == EditorLibrary.Ok ? _library.Answer(editor) : null;
        var diagnosis = _library.Answer(editor);
        var found = new TextFound(ask, diagnosis, Suggestions: WrongNames.Near(diagnosis, CompleteAt));
        if (ask.Caret is { } caret && CompleteAt(caret) is { } offered)
        {
            found = found with { Completion = offered };
        }
        if (ask.Candidate)
        {
            found = _library.Check(editor) == EditorLibrary.Ok ? found with { Checked = _library.Answer(editor) }
                : found with { Refused = EditorWords.Refused(_library.LastError(editor), ask.Author) };
        }
        return found;
    }

    /// <summary>The check and the activation of a version that was active, on the worker of <see cref="_back"/>: its program, or why there is
    /// none. The handle is made with the first one.</summary>
    private TextFound ReadBack(TextAsk ask)
    {
        return Made(ref _backEditor, ask);
    }

    /// <summary>The same with the handle of who asks, for the cells of a notebook too. Completion: what the check said of the candidate.</summary>
    private TextFound Made(ref IntPtr editor, TextAsk ask)
    {
        if (editor == IntPtr.Zero && _library.Create(EditorLibrary.UnitsScalar, out editor) != EditorLibrary.Ok)
        {
            throw new InvalidOperationException("m6e_create failed");
        }
        var found = Read(editor, ask);
        if (found.Checked is not { } made)
        {
            return found;
        }
        using var candidate = JsonDocument.Parse(made);
        var (code, program) = Switch(editor, candidate.RootElement.GetProperty("module").GetString()!, candidate.RootElement.GetProperty("active").GetString(),
            candidate.RootElement.GetProperty("candidate").GetString()!, candidate.RootElement.GetProperty("reference").GetString()!);
        return code == EditorLibrary.Ok ? found with { Checked = program, Completion = made } : found with { Checked = null, Refused = EditorWords.Refused(_library.LastError(editor), ask.Author) };
    }

    /// <summary>The library's explicit switch to a candidate: the program that the host gets.</summary>
    private (int Code, string Program) Switch(IntPtr editor, string module, string? active, string candidate, string reference)
    {
        var code = _library.Activate(editor, module, active is { } was ? Convert.FromHexString(was) : Array.Empty<byte>(), Convert.FromHexString(candidate), Convert.FromHexString(reference));
        if (code != EditorLibrary.Ok)
        {
            return (code, string.Empty);
        }
        using var activated = JsonDocument.Parse(_library.Answer(editor));
        return (code, activated.RootElement.GetProperty("program").GetRawText());
    }

    /// <summary>What the worker found in the text that the field shows.</summary>
    private void Take()
    {
        foreach (var found in _checks.Take(_ask))
        {
            if (found.Failed is { } why) { Say((found.Of.Candidate && _press.Ends() ? "not activated: " : string.Empty) + $"the text was not checked: {why}"); continue; }
            if (!_read)
            {
                RegisterFixes(found.Suggestions);
                Diagnosed(found.Diagnosis);
            }
            if (found.Of.Candidate) Candidate(found);
            if (found.Completion is { } words)
            {
                // The reference asked, and it may be closed by now: then its words are nobody's.
                if (_lookupAt is { } at && found.Of.Caret == at)
                {
                    _lookupAt = null;
                    _lookup.SetFits(ScriptReference.ParseCompletions(words), ScriptReference.ParseReplace(words, (int)at));
                }
                else if (_focused && Caret() == found.Of.Caret) Offered(words);
            }
        }
    }

    private void RegisterFixes(IReadOnlyList<(int Line, int Column, string Wrong, IReadOnlyList<string> Candidates)>? suggestions)
    {
        if (_ask?.Text != _code.Text || ShellAdapters.Services.Shows is not { } shownDoc) return;
        string docId = shownDoc.Id, digest = _ask.Digest;
        bool empty = EditorWords.IsEmpty(_ask.Text);
        var fixes = (suggestions ?? Array.Empty<(int Line, int Column, string Wrong, IReadOnlyList<string> Candidates)>())
            .Where(_ => !empty)
            .Select(s => new ProblemFix(s.Wrong, s.Line, s.Column, s.Candidates, pick => ReplaceWrongName(docId, digest, s.Line, s.Column, s.Wrong, pick)))
            .ToArray();
        ProblemFixes.Current.Set(docId, digest, fixes);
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
            _places.Add((line, column, ServiceAnswers.Plain(summary)));
            _diagnostics.AddItem($"{EditorWords.Mistake(line, column, summary ?? string.Empty)}  {code}");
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
        Say(empty ? EditorWords.Empty : EditorWords.Of(root.GetProperty("verdict").GetString()!, _places.Count, Named(root.GetProperty("module").GetString(), _entries), _ran, root.TryGetProperty("draws", out var draws) ? draws.GetString() : null));
        _found = _says;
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
            (_before, _found) = (_status.Text, _says);
        }
    }

    internal void GoTo(Problem row) => _goes = row;

    private void GoTo(int index)
    {
        if (index >= 0 && index < _places.Count)
        {
            var (line, column, what) = _places[index];
            GoTo(line, column);
            Say(EditorWords.Mistake(line, column, what));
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
        Mark((line, column));
    }

    // The mark shows where the caret was led to, until the text is read anew: in a short text the caret alone goes unseen.
    private void Mark((int Line, int Column)? place)
    {
        _marked = place;
        _mark.QueueRedraw();
    }

    private void DrawMark()
    {
        if (_marked is not { } place || place.Line > _code.GetLineCount())
        {
            return;
        }
        var (from, to) = EditorWords.Marked(_code.GetLine(place.Line - 1), place.Column);
        // Godot's rectangle at a column is that of the sign before it. One that is out of sight has none.
        var first = Math.Min(from + 1, to);
        var signs = Enumerable.Range(first, to - first + 1).Select(column => _code.GetRectAtLineColumn(place.Line - 1, column))
            .Select(at => new BoxRect(at.Position.X, at.Position.Y, at.Size.X, at.Size.Y));
        var ink = _code.GetThemeColor("caret_color");
        foreach (var row in EditorWords.Marks(signs))
        {
            var word = new Rect2(row.X, row.Y, Math.Max(row.Width, row.Height / 2), row.Height);
            _mark.DrawRect(word, ink with { A = .25f });
            _mark.DrawLine(new Vector2(word.Position.X, word.End.Y), word.End, ink, 2);
        }
    }

    // Q9.4: F1 reference popup, single-undo gap insertion, wrong-name replacement, find/replace, and wrapping.
    private void OpenLookup()
    {
        _lookup.Open(_code, _overlay, InsertLookup, Say, ScriptReference.IsGlslStage(_code.Text));
        if (_unavailable != null) return;
        Sync();
        if (_ask is { } ask) { _lookupAt = Caret(); _checks.Ask(ask with { Caret = _lookupAt }); }
    }

    private void InsertLookup(RefEntry entry, (int Start, int End)? replace)
    {
        if (!_code.Editable) { Say(_unavailable ?? "cannot insert: text is read-only"); return; }
        EditorLookupPopup.InsertForm(_code, ScriptReference.IsGlslStage(_code.Text) ? entry.Name : entry.Template, replace);
    }

    private string? _agreed;
    /// <summary>A consent was taken back: the next press asks again.</summary>
    internal void Withdrawn() => _agreed = null;

    // ----- P7.34 to P7.36: the text and the solver's library -----

    /// <summary>The text that the field shows, or null while no script is there.</summary>
    internal string? InHand => _code.Editable ? _code.Text : null;

    internal void SaveToLibrary()
    {
        if ((Held() ?? ShellAdapters.Overlay.Session.Off) is { } held) { Say($"not saved: {held}"); return; }
        SyncNow();
        ShellAdapters.Modules.Save(_code.Text);
    }

    private (string Line, string Takes) _shelved;
    private void Shelf(string text, string digest, string stands)
    {
        var (line, takes) = (ShellAdapters.Modules.Line(text, digest), OwnLibrary.Takes(stands));
        var now = (line, string.Join("\n", takes.Select(one => $"{one.Word} {one.Start} {one.End} {one.Text} {one.Why}")));
        if (now == _shelved) return;
        _shelved = now;
        Tell(_library_, line.Length == 0 ? null : line);
        foreach (var child in _takes.GetChildren()) { _takes.RemoveChild(child); child.QueueFree(); }
        _takes.Visible = takes.Count > 0;
        foreach (var one in takes) _takes.AddChild(Press(one.Word, () => Take(one, digest), one.Help));
    }

    // One edit, and so one step of the field's own way back.
    private void Take(ModuleTake take, string digest)
    {
        if (ServiceAnswers.Hash(_code.Text) != digest || !_code.Editable) { Say("the text changed since; look at the line once more"); return; }
        var (from, to) = (LookupInsert.LineCol(_code.Text, take.Start), LookupInsert.LineCol(_code.Text, take.End));
        if (from.Line != to.Line) { Say("the import does not stand on one line, so change it by hand"); return; }
        EditorLookupPopup.ReplaceWord(_code, from.Line, from.Column, to.Column, take.Text);
        Say($"uses {OwnLibrary.Called(take.Module, take.To)} now; Ctrl+Z brings version {take.From} back" + (take.Why is { } why ? $". {why}" : ""));
    }

    private void Reshelve() { if (_ask != null) _dirty = true; }

    // With a word selected it is the word, which becomes a macro; without one the whole script.
    private void SaveSelectionToLibrary()
    {
        if (!_code.HasSelection()) { SaveToLibrary(); return; }
        var text = _code.HasSelection() ? _code.GetSelectedText() : string.Empty;
        if (ShellAdapters.Macros.NameWord(text) is { } why) Say(why);
    }

    private void ReplaceWrongName(string docId, string digest, int line, int column, string wrong, string replacement)
    {
        if (_script != docId || _document != digest || !_code.Editable) { Say("the text changed since that check"); return; }
        if (line <= 0 || line > _code.GetLineCount() || EditorWords.Stands(_code.GetLine(line - 1), column, wrong) is not var (from, to)) { Say("the text changed since that check"); return; }
        EditorLookupPopup.ReplaceWord(_code, line - 1, from, to, replacement);
        Say($"replaced {wrong} with {replacement}");
    }

    private void OpenFind(bool withReplace) => _find.Open(_code, withReplace, Say);

    private void ToggleWrap()
    {
        string? name = ShellAdapters.Services.Shows?.Name; bool next = !_wrap.For(name);
        string? err = _wrap.Set(name, next); ApplyWrap(); Say(err ?? (next ? "line wrapping on" : "line wrapping off"));
    }

    private void ApplyWrap()
    {
        bool on = _wrap.For(ShellAdapters.Services.Shows?.Name);
        _code.WrapMode = on ? TextEdit.LineWrappingMode.Boundary : TextEdit.LineWrappingMode.None;
        var popup = _menu.GetPopup(); int idx = popup.GetItemIndex(3);
        if (idx >= 0) popup.SetItemChecked(idx, on);
    }

    /// <summary>A button for each of the session's language rows, from the host's palette: one press runs one. A button that stays is
    /// the same one at the same place, and a new one comes after the others (<see cref="KeptRows"/>).</summary>
    private void RefreshPalette()
    {
        var rows = Context.Host.Palette(Context.HostHandle) == HostLibrary.Ok ? Context.Host.Answer(Context.HostHandle) : null;
        // A change to another solve has filled the list anew (Forget).
        if (Follow() || rows is null)
        {
            return;
        }
        using var palette = JsonDocument.Parse(rows);
        var now = new List<string>();
        foreach (var entry in palette.RootElement.GetProperty("entries").EnumerateArray())
        {
            if (!entry.GetProperty("language_defined").GetBoolean())
            {
                continue;
            }
            var keys = string.Join(", ", entry.GetProperty("keys").EnumerateArray().Select(k => Keymap.CapName(k.GetString()!)));
            var row = entry.GetProperty("row").GetString() ?? string.Empty;
            now.Add(row);
            if (!_buttons.TryGetValue(row, out var button))
            {
                button = _buttons[row] = Press(string.Empty, () => Invoke(row), $"Runs {row}");
                (button.Alignment, button.TextOverrunBehavior) = (HorizontalAlignment.Left, TextServer.OverrunBehavior.TrimEllipsis);
                _rows.AddChild(button);
            }
            button.Text = $"{entry.GetProperty("label").GetString()}  {keys}".TrimEnd();
        }
        _kept.Follow(now);
        // A command that the session has no more runs nothing from here on. Its place closes up once nobody presses here.
        foreach (var place in _kept.Rows)
        {
            _buttons[place.Key].Disabled = !place.There;
        }
        SweepRows();
    }

    private void SweepRows()
    {
        if (Input.GetMouseButtonMask() != 0 || _scroll.IsVisibleInTree() && _scroll.GetGlobalRect().HasPoint(_scroll.GetGlobalMousePosition()))
        {
            return;
        }
        foreach (var row in _kept.Sweep())
        {
            _buttons.Remove(row, out var gone);
            _rows.RemoveChild(gone);
            gone!.QueueFree();
        }
    }

    /// <summary>Ctrl+Enter in the code field: runs the exported command at the caret, when the text is the version that
    /// the session has active.</summary>
    private void RunAtCaret()
    {
        if (InCell)
        {
            RunsCell?.Invoke();
            return;
        }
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
                ? "nothing ran: Activate the macro first"
                : "nothing ran: the text differs from the activated version; Activate it first");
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

    // The script's key, pressed where a number is typed. A script that only reads runs by the number itself, and then not a second time.
    private void KeyInBox()
    {
        if (_keyed is not { } row)
        {
            Say("the key runs the script that was activated first, and none is active");
            return;
        }
        _keyDue = !ShellAdapters.Views.Inputs.Comes(row);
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
        // The list has the commands of every script. A run of another one than the shown is on that one's line, and the frame says that it began.
        if (call.Job != null && Tells is { } tells && !_runs.Here(row, _script, _document))
        {
            _lines.Tells(_runs.ScriptOf(row), new SaidLine(EditorWords.Runs(row)));
            tells(EditorWords.Runs(row), false);
            return;
        }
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
        // The newest press holds: this one asks for the check alone.
        _press.Ends();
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

    /// <summary>The answer to the solver's Check, or to the check of their Activate, of the text that the field still shows.</summary>
    private void Candidate(TextFound found)
    {
        if (found.Checked is not { } made)
        {
            var activates = _press.Ends();
            Say(EditorWords.Unchecked(activates, _places, _entries.Length > 0, found.Refused));
            // It can name several commands, and the solver goes on from it, so the whole of it opens under the text until the next answer.
            _opens = _entries.Length > 0;
            return;
        }
        using var answer = JsonDocument.Parse(made);
        var root = answer.RootElement;
        var active = root.GetProperty("active");
        _checked = new Checked(root.GetProperty("module").GetString()!,
            root.GetProperty("entries").EnumerateArray().Select(e => e.GetString()!).ToArray(), _document,
            root.GetProperty("candidate").GetString()!, root.GetProperty("reference").GetString()!,
            active.ValueKind == JsonValueKind.String ? active.GetString() : null, found.Of, ScriptImports.For(root) + ScriptImports.Line(root));
        // A press on Activate goes on in this frame or a later one, and says how it ended.
        if (_press.Waits)
        {
            return;
        }
        Say($"checked: {_checked.Names} is a candidate ({_checked.Candidate[..12]}); Activate makes it the active version{_checked.Uses}");
    }

    /// <summary>Where a press is made: the script, the opening of the solve and the puzzle.</summary>
    private object Here => (_script, Open, ShellAdapters.Lifecycle.Open.Puzzle);

    /// <summary>The solver's press, and once more in each frame in which the library is free, for as long as the press waits for the check of the
    /// text (<see cref="ActivatePress"/>).</summary>
    private void Activate()
    {
        if (Held() is { } held)
        {
            _press.Ends();
            Say($"not activated: {held}");
            return;
        }
        SyncNow();
        // The field has a text here, so the library is asked about one.
        var ask = _ask!;
        // P7.40: another author's script has its sheet before its first run. The host lets none run without it either.
        if (ask.Author == "imported" && _agreed != ask.Digest)
        {
            var digest = ask.Digest;
            ShellAdapters.Modules.Consent(digest, () =>
            {
                if (_ask?.Digest != digest) { Say(EditorWords.ChangedUnchecked); return; }
                _agreed = digest;
                Activate();
            });
            return;
        }
        // The library's handle is the worker's until it has no text left.
        var over = _press.Why(Here, ask);
        var step = _press.Step(Here, ask, _checked?.Of, _checks.Busy);
        if (step is ActivateStep.Gone or ActivateStep.Changed)
        {
            Say(over);
            return;
        }
        if (step == ActivateStep.Check)
        {
            Say(EditorWords.ChecksFirst);
            _checks.Ask(ask with { Candidate = true });
        }
        if (step != ActivateStep.Switch || _checked is not { } candidate)
        {
            return;
        }
        var (code, program) = Switch(_editor, candidate.Module, candidate.Active, candidate.Candidate, candidate.Reference);
        if (code != EditorLibrary.Ok)
        {
            // Another version may be active since the check, so the next press checks anew.
            _checked = null;
            Say($"not activated: {EditorWords.Refused(_library.LastError(_editor), candidate.Of.Author)}");
            return;
        }
        _checked = candidate with { Active = candidate.Candidate };
        // K2 P2: the program and its rows go to the session that is open once the keys on their way have ended.
        _registered.In(Settle());
        var given = Context.Host.SetProgram(Context.HostHandle, program, _runtime) == HostLibrary.Ok;
        var told = given ? Context.Host.Answer(Context.HostHandle) : Context.Host.LastError(Context.HostHandle);
        Follow();
        if (!given)
        {
            Say($"not activated: {told}");
            return;
        }
        Placed();
        _active[candidate.Module] = candidate.Document;
        _runs.Activated(candidate.Module, candidate.Entries, _script, candidate.Document);
        Tools.Set(candidate.Module, candidate.Entries);
        ShellAdapters.Services.Activated();
        var no = Register(candidate.Module, candidate.Entries);
        // It is kept as it was checked and as the host took it, so that the next opening can tell whether it is the same.
        using var taken = JsonDocument.Parse(told);
        var lost = _saved.Activated(new ActiveScript(candidate.Module, _script, candidate.Of.Text, candidate.Document, taken.RootElement.GetProperty("closure").GetString()!,
            candidate.Of.Author ?? string.Empty, _puzzle, candidate.Entries), _keyed);
        // The keys that the customisations give these rows came with them.
        ShellAdapters.Overlay.Session.Registered();
        if (no != null)
        {
            Say($"activated, but {no}");
            return;
        }
        RefreshPalette();
        Say($"activated: {candidate.Names} runs {candidate.Candidate[..12]}{candidate.Uses}" + (_ran ? string.Empty : $". {EditorWords.RunKey}")
            + (lost == null ? string.Empty : $". After a restart it is to be activated again: {lost}"));
    }

    /// <summary>The rows of a version's commands that the session does not have yet. The first row of all has <see cref="Key"/>. Why one is not in
    /// the palette, or null.</summary>
    private string? Register(string module, IReadOnlyList<string> entries)
    {
        // The key may wait for a row that this version of its module does not have any more.
        if (_keyed is { } waits && !_registered.Has(waits) && waits.StartsWith($"tool.{module}.", StringComparison.Ordinal) && !entries.Contains(waits[$"tool.{module}.".Length..]))
        {
            _keyed = null;
        }
        foreach (var entry in entries)
        {
            var row = $"tool.{module}.{entry}";
            if (!_registered.Add(row))
            {
                continue;
            }
            var key = (_keyed ??= row) == row ? Key : string.Empty;
            var taken = Context.Host.RegisterRow(Context.HostHandle, module, entry, $"{module}.{entry}", key) == HostLibrary.Ok;
            var why = taken ? null : Context.Host.LastError(Context.HostHandle);
            Follow();
            if (!taken)
            {
                _registered.Remove(row);
                _keyed = _keyed == row ? null : _keyed;
                return $"{row} is not in the palette: {why}";
            }
        }
        return null;
    }

    /// <summary>The window is in another opening or folder than what is kept was read for: that solve's is read, and what was active in it begins to
    /// come back. It stops nothing.</summary>
    private void Placed()
    {
        var (opening, folder) = (Open, ShellAdapters.Lifecycle.Folder);
        if (_place is { } was && was.Folder == folder && opening.Continues(was.Opening))
        {
            return;
        }
        (_place, _rowsCome, _controlled, _lost) = ((opening, folder), false, null, _saved.Open(folder));
        // The key waits for the row that had it, so that no other one gets it meanwhile.
        _keyed ??= _saved.Active.Any(one => one.Entries.Any(entry => $"tool.{one.Module}.{entry}" == _saved.Key)) ? _saved.Key : null;
        _back.Begin(_saved.Active);
    }

    private void Told(string text, bool warns)
    {
        D03.DocumentProblems.Ran([RunLines.Shown(text)]);
        Notice(text, warns);
    }

    // The frame says it, whatever pane is open; a window without a frame has the panel's line.
    private void Notice(string text, bool warns)
    {
        if (Tells is { } tells)
        {
            tells(text, warns);
        }
        else
        {
            Say(text);
        }
    }

    /// <summary>One step of the versions that become active again. They are told of first; their rows, with the keys that customisations give them, come
    /// once a frame has shown that (<see cref="OnPresented"/>).</summary>
    private void ComeBack(ulong frame)
    {
        Placed();
        if (_lost is { } lost)
        {
            _lost = null;
            Told(lost, true);
        }
        if (_rowsCome)
        {
            _rowsCome = false;
            // A row that the solver's own press brought meanwhile is there already.
            var no = _saved.Active.Where(one => _active.TryGetValue(one.Module, out var text) && text == one.Digest).ToArray()
                .Select(one => Register(one.Module, one.Entries)).OfType<string>().ToArray();
            ShellAdapters.Overlay.Session.Registered();
            RefreshPalette();
            foreach (var why in no)
            {
                Told(why, true);
            }
        }
        if (_back.Step(_backHost) is not { } done)
        {
            return;
        }
        if (!_active.Keys.Any(module => _keyed?.StartsWith($"tool.{module}.", StringComparison.Ordinal) == true))
        {
            _keyed = null;
        }
        ShellAdapters.Services.Activated();
        D03.DocumentProblems.Ran(ScriptsBack.Lines(done).Select(line => RunLines.Shown(line)).ToArray());
        Notice(ScriptsBack.Line(done), done.Any(one => one.Why != null));
        _back.Told(frame);
    }

    /// <summary>What the versions that become active again ask of the host.</summary>
    private sealed class BackHost(EditorPanel panel) : IScriptsBackHost
    {
        private HostLibrary Host => panel.Context.Host;
        private IntPtr Handle => panel.Context.HostHandle;

        public (string Author, string Lineage, string Identity)? Known(string digest)
        {
            // The host names the scripts by the documents that the window has by then.
            if (!ShellAdapters.Services.Read || Host.KnownText(Handle, digest) != HostLibrary.Ok)
            {
                return null;
            }
            using var told = JsonDocument.Parse(Host.Answer(Handle));
            return (told.RootElement.GetProperty("author").GetString()!, told.RootElement.GetProperty("lineage").GetRawText(), told.RootElement.GetProperty("identity").GetRawText());
        }

        public string Stands(string text) =>
            ScriptImports.In(text) && Host.OverlayCopies(Handle, ScriptImports.For(text)) == HostLibrary.Ok ? Host.Answer(Handle) : string.Empty;

        public bool Active(string module) => panel._active.ContainsKey(module);

        public string? Restore(string program, ActiveScript kept)
        {
            var script = ShellAdapters.Services.Set.Documents.Any(document => document.Id == kept.Script) ? kept.Script : null;
            if (Host.RestoreProgram(Handle, program, panel._runtime, kept.Kept(script)) != HostLibrary.Ok)
            {
                return Host.LastError(Handle);
            }
            panel._active[kept.Module] = kept.Digest;
            panel._runs.Activated(kept.Module, kept.Entries, script, kept.Digest);
            panel.Tools.Set(kept.Module, kept.Entries);
            return null;
        }
    }

    // ----- P7.45: a tool by its module's name -----

    internal OwnTools Tools { get; } = new();
    private ScriptControlsPanel? _toolInputs;

    /// <summary>The head of the script panel, which shows the tool that the solver opened.</summary>
    internal ToolHead ToolHead()
    {
        _toolInputs = new ScriptControlsPanel(ShellAdapters.Views.Inputs, _saved)
        {
            Held = Held, Says = Say, Picks = ShellAdapters.Views.Picks, Leaves = () => ShellAdapters.Views.Escape(), Changed = () => _controlled = null, KeyRuns = KeyInBox,
        };
        Tools.Changed += () => _controlled = null;
        return new ToolHead(Tools, _toolInputs, row => row == _keyed ? Key : null, Invoke, module =>
        {
            if (ShellAdapters.Services.Set.Documents.FirstOrDefault(one => one.Kind == DocumentKind.Script && one.Held?.Text is { } text && OwnModules.NameOf(text) == module) is not { } script) { Say($"the script of {module} is not open"); return; }
            ShellAdapters.Services.Select(script.Id);
        });
    }

    /// <summary>The controls of the script that is shown, when something of them changed.</summary>
    private void Controls()
    {
        var views = ShellAdapters.Views;
        var now = (views.Inputs.Change, _script, _document, views.Wants);
        if (_controlled == now)
        {
            return;
        }
        _controlled = now;
        _toolInputs?.Show(views.Inputs.Commands, row => Tools.Chosen is { } module && row.StartsWith($"tool.{module}.", StringComparison.Ordinal), views.Wants);
        _controls.Show(views.Inputs.Commands, row => (_active.Count > 0 || InCell) && _runs.Here(row, _script, _document), views.Wants);
    }

    /// <summary>Says of which inputs the open preview or the last result is, once the controls of its script show others. The line itself stays.</summary>
    private void Beside()
    {
        var says = _newest.Line == null ? null : _newest.Says(_runs.Here(_newest.Row, _script, _document), ShellAdapters.Views.Inputs.Comes(_newest.Row));
        if (says != _beside)
        {
            Tell(_other, _beside = says);
        }
    }

    /// <summary>Says how the host's newest run ended, and refuses a job whose program the host does not hold.</summary>
    private void Pump()
    {
        var waitEnded = _wait.Over(ShellAdapters.Views.Waits, _says);
        if (waitEnded)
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
        var endedAny = false;
        if (host.ProgramEnds(Context.HostHandle, _ends.Session, _ends.Last) == HostLibrary.Ok)
        {
            var (last, ends) = (_ends.Last, host.Answer(Context.HostHandle));
            D03.DocumentProblems.Ran(_ends.Read(ends), _ends.Left);
            _voided.Seen(_ends.RefusedJobs);
            endedAny = _ends.Last != last;
            // The newest run says more below. One that is not the newest any more ends its line here.
            foreach (var (row, words) in !endedAny ? [] : EditorWords.Ends(ends))
            {
                _lines.Ended(row, words);
                if (_status.Text == EditorWords.Runs(row))
                {
                    Say(_runs.Here(row, _script, _document) ? words : RunScripts.Left(_status.Text, row));
                }
            }
        }
        // The host writes its whole answer anew for each question. A long one is asked for less often, so that what one run
        // left holds no later frame back; when a wait or a run just ended, poll at once so "no longer waits" does not stand late.
        if (!waitEnded && !endedAny && _asks++ % (1 + Math.Min(_shown.Length / 100_000, 60)) != 0)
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
        // What a turned control makes of the last result is no other end of a run (Beside).
        var told = _newest.Told;
        _newest = ProgramLeft.Of(answer);
        if (_newest.Told == told)
        {
            return;
        }
        using var newest = JsonDocument.Parse(answer);
        // Before the newest run is told: a line of an earlier one says no longer that its preview can be committed.
        if (_word.Now(newest.RootElement.GetProperty("result")) is { } over)
        {
            _lines.Previews(over);
            if (OpenWord.Said(_status.Text, over) is var line && line != _status.Text)
            {
                var value = _value;
                Say(line);
                Holds(value);
            }
        }
        var (run, result, said) = (newest.RootElement.GetProperty("run"), newest.RootElement.GetProperty("result"), _says);
        // P7.45: what the run left stands at its tool, whoever started it.
        if (run.ValueKind == JsonValueKind.Object && run.GetProperty("status").GetString() is not ("running" or "asks") && CellWords.Of(run, result) is var leaves)
            Tools.Ended(run.GetProperty("row").GetString()!, leaves.Text ?? leaves.Why ?? string.Empty);
        // A cell's run is told under its cell. What it asks of the program or of the filter goes the way of every script.
        if (Cells?.See(run, result) == true && !(result.ValueKind == JsonValueKind.Object && run.GetProperty("status").GetString() == "completed"
            && (result.GetProperty("customisation").ValueKind == JsonValueKind.Object || result.GetProperty("filter").ValueKind == JsonValueKind.Object)))
        {
            return;
        }
        var ran = run.ValueKind == JsonValueKind.Object ? run.GetProperty("row").GetString()! : string.Empty;
        if (ran.Length > 0)
        {
            _runs.Follow(run.GetProperty("job").GetUInt64(), ran);
        }
        // A run of another script than the one shown is told on that script's line, which comes back with it. The Console has its end, and the views
        // have its drawing.
        _aside = _runs.Here(_script, _document) ? null : SaidLine.None;
        SaidLine? other;
        try
        {
            Shown(run, result);
        }
        finally
        {
            (other, _aside) = (_aside, null);
        }
        if (other is { } aside)
        {
            if (aside.Text.Length > 0)
            {
                var older = run.GetProperty("status").GetString() == "completed" && result.GetProperty("source").GetString() != _lines.Of(_runs.Script);
                _lines.Tells(_runs.Script, older ? aside with { Text = OfOlder(aside.Text) } : aside);
            }
            return;
        }
        // What ran is the activated version. Where the field shows another text, the answer says that it is not of that one, also
        // where the line says what the run before it did.
        if (_says != said && run.GetProperty("status").GetString() == "completed" && result.GetProperty("source").GetString() != _document)
        {
            var left = _value;
            Say(OfOlder(_status.Text));
            Holds(left);
        }

        static string OfOlder(string line) => $"{line} · it ran the activated version, not the text that is shown";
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
            // The Console has a run's end since it ended. A later change that made its result void is an entry of its own, once per job.
            if (status == "completed" && result.GetProperty("state").GetString() == "void"
                && _voided.Take(run.GetProperty("job").GetUInt64(), result.GetProperty("job").GetUInt64()))
            {
                D03.DocumentProblems.Ran(RunLines.Of(null, $"tool.{result.GetProperty("module").GetString()}.{result.GetProperty("entry").GetString()}",
                    result.GetProperty("job").GetUInt64(), null, $"{code}: {detail}", true));
            }
            return;
        }
        if (status == "asks")
        {
            Say(EditorWords.Waits);
            if (_aside == null)
            {
                _wait.Begins(_says);
            }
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
            // The run's own end says that it completed. What became of the change is in the Console too, whatever script is shown: the frame's notice goes by.
            D03.DocumentProblems.Ran([RunLines.Shown($"tool.{result.GetProperty("module").GetString()}.{result.GetProperty("entry").GetString()}: {_aside?.Text ?? _status.Text}")]);
            return;
        }
        if (result.GetProperty("filter") is { ValueKind: JsonValueKind.Object } filter)
        {
            var asks = ShellAdapters.Filters.Ask(result.GetProperty("job").GetUInt64(), filter.GetProperty("press").GetInt64(), filter.GetProperty("command").GetString()!,
                filter.GetProperty("argument").GetString(), out var waits);
            if (waits)
            {
                // The next frame reads the result anew: a request that the host has void by then is not pressed.
                _shown = string.Empty;
            }
            if (asks is not { } asked)
            {
                return;
            }
            Say(asked);
            D03.DocumentProblems.Ran([RunLines.Shown($"tool.{result.GetProperty("module").GetString()}.{result.GetProperty("entry").GetString()}: {_aside?.Text ?? _status.Text}")]);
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
            Say($"the macro returned {RunLines.Shown(left.Text ?? RunLeft.Gone, Said)}");
            Holds(left);
            return;
        }
        if (result.GetProperty("state").GetString() != "preview")
        {
            return;
        }
        var text = string.Join(", ",
            word.EnumerateArray().Select(l => l.GetInt32().ToString("+0;-0", CultureInfo.InvariantCulture)));
        Say($"the macro returned word[{RunLines.Shown(text, Said)}] (process); {OpenWord.Open}");
        Holds(left);
    }

    /// <summary>K2 P2: the host went on in another session, or it reset the open one. The rows, the active versions and what the
    /// panel says are the session's, so they stay with a reset; another session has none of them, and Activate gives it the
    /// checked version again. The new router learns whether the code field has the keys.</summary>
    public void Forget()
    {
        if (_registered.In(Open))
        {
            Cells?.Forget();
            _keyed = null;
            // What the solver agreed to was asked for the solve that was left.
            _agreed = null;
            _active.Clear();
            _runs.Clear();
            Tools.Forget();
            _lines.Forget();
            ProblemFixes.Current.Forget();
            _lookup.Close(false);
            _find.Close(false);
            _voided.Reset();
            _shown = string.Empty;
            _newest = ProgramLeft.None;
            _goes = null;
            _keyDue = false;
            // Before a press here can keep something in the folder of the solve that was left, or a turn that waited there runs in this one.
            ShellAdapters.Views.Inputs.Forget();
            Placed();
            // Why the field takes no change may be of the solve that is open now.
            LineSay(_unavailable ?? string.Empty);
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
        if (_kept.Gaps)
        {
            SweepRows();
        }
        _dirty |= _again && !Away;
        // Asked before the answers are taken: a library that is free now has given them all.
        var (before, free) = (_ask, !_checks.Busy);
        Sync();
        Take();
        if (free && _press.Waits && !_checks.Busy)
        {
            // Where the field has another text by now, the press ends with its reason, and the frame makes no new one of it.
            SyncNow();
            if (_press.Waits)
            {
                Activate();
            }
        }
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
        Whole();
        Controls();
        Beside();
        if (_keyDue && ShellAdapters.Views.Inputs.Given)
        {
            _keyDue = false;
            if (_keyed is { } due)
            {
                Invoke(due);
            }
        }
        // The question for a run's end first answers every key on its way, in this thread: it waits until there is none, so
        // that a turn holds no frame.
        if (Away)
        {
            return;
        }
        Cells?.Step();
        Pump();
        ComeBack(frame.Sequence);
    }

    // K2 P3: the field shows a text of the session's scripts, or none and why. The way back in the field's own history ends
    // where another text or another script comes (ScriptView.Over), and that one is checked anew: what was found in another script
    // goes with it. The host hears at once that this text was not typed here: a change that the solver makes to it comes after.
    private bool _shows;

    private void Takes(ScriptView view)
    {
        _shows = true;
        try
        {
            Show(view);
        }
        finally
        {
            _shows = false;
        }
    }

    private void Show(ScriptView view)
    {
        // What a run of another script says goes to that one's line, but not what is said here meanwhile.
        var aside = _aside;
        _aside = null;
        if (view.Other)
        {
            _lookup.Close(false);
            if (_script != null) ProblemFixes.Current.ClearDocument(_script);
            Leaves();
        }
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
        _script = ShellAdapters.Services.Script ?? (view.Other ? null : _script);
        if (view.Other && Place.Shows?.Invoke() is { } place)
        {
            NotebookView.Put(_code, place);
        }
        ApplyWrap();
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
        else if (anew)
        {
            _dirty = true;
            Sync(Opened);
            if (view.Other)
            {
                Back();
            }
        }
        else if (_ask == null)
        {
            _dirty = true;
            Sync();
        }
        _aside = aside;
    }

    // The line goes with the script that it was said on. What a read said of the text is said again by the next one, so it does not stay.
    private void Leaves()
    {
        var waited = _press.Ends();
        var open = ShellAdapters.Services.Set.Documents.Select(document => document.Id).ToArray();
        var said = waited ? (_script != null && !open.Contains(_script) ? EditorWords.ClosedUnchecked : EditorWords.LeftUnchecked) : null;
        var line = said != null ? new SaidLine(said)
            : _says == _found || _status.Text == StillRead ? SaidLine.None : new SaidLine(_status.Text, _value, _opens);
        _lines.Leaves(_script, _document, line);
        _lines.Only(open);
        if (said != null)
        {
            Tells?.Invoke(said, true);
        }
    }

    // And it comes back with it, after the text was asked for: a line that is there then is no line of before (_before), and a read leaves it.
    private void Back()
    {
        var line = _lines.Back(_script, _document);
        if (line.Text.Length == 0)
        {
            return;
        }
        // A script may have stopped to wait for its click meanwhile.
        var waits = line.Text == EditorWords.Waits;
        Say(waits && !ShellAdapters.Views.Waits ? EditorWords.WaitsNoMore : line.Text);
        Holds(line.Value);
        _opens = line.Opens;
        if (waits && ShellAdapters.Views.Waits)
        {
            _wait.Begins(_says);
        }
    }

    public void OnPresented(HostLibrary.Presented row) => _rowsCome |= _back.Shown(row.Sequence);

    public void Dispose()
    {
        // The open notebooks are read by this library.
        Ending?.Invoke();
        Ending = null;
        // The text comes home while the session can still take it.
        ShellAdapters.Surfaces.Put(Surfaces.Editor, null);
        ShellAdapters.Surfaces.Changed -= Moved;
        ShellAdapters.Lifecycle.ModeChanged -= Crossed;
        ShellAdapters.Overlay.Session.Changed -= ModulesChanged;
        ShellAdapters.Modules.Changed -= Reshelve;
        ShellAdapters.Services.Edits(null);
        _checks?.End();
        _back?.End();
        _cellChecks?.End();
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
        if (_cellEditor != IntPtr.Zero)
        {
            _library.Destroy(_cellEditor);
            _cellEditor = IntPtr.Zero;
        }
        if (_backEditor != IntPtr.Zero)
        {
            _library.Destroy(_backEditor);
            _backEditor = IntPtr.Zero;
        }
        _library.Dispose();
    }
}
