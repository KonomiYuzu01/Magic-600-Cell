using System;
using System.IO;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;
using Magic600.Shell.D03;
using Magic600.Shell.Editor;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    /// <summary>K2: the live editor of the session's scripts, in the frame's pane or beside the views of a window without a frame.</summary>
    public static EditorAdapter Editor { get; } = new();

    /// <summary>K2 gap 9: which of the four surfaces stands in the second window, and the one way there and back.</summary>
    public static Surfaces Surfaces { get; } = new();

    /// <summary>What a pane or a panel of the frame holds for a surface: its place, with the control in it. <paramref name="tells"/> gives
    /// the control's text to its document.</summary>
    public static Control Seat(string surface, Control control, Action? tells = null)
    {
        Surfaces.Put(surface, null);
        var body = new SurfaceBody(surface, control, tells);
        Surfaces.Put(surface, body);
        return body.Seat;
    }
}

/// <summary>
/// One of the four surfaces (K2 gap 9): its one control, and its place in the main window. The frame holds the place, which it takes out
/// and puts back at each rebuild, so that a rebuild leaves a control in the second window alone. While the control is there, its place says
/// so and has the button that brings it back.
/// </summary>
internal sealed class SurfaceBody : ISurfaceBody
{
    private readonly Control _control;
    private readonly Action? _tells;
    private readonly VBoxContainer _away = new() { SizeFlagsVertical = Control.SizeFlags.ExpandFill };

    public SurfaceBody(string surface, Control control, Action? tells)
    {
        (_control, _tells) = (control, tells);
        _away.AddChild(ChromeBody.PaneState("notdrawn", Surfaces.Label(surface) + " is in the second window"));
        var back = ChromeWidgets.Tool("Bring it back", "Closes the second window. Its text comes along.");
        back.SizeFlagsHorizontal = Control.SizeFlags.ShrinkCenter;
        back.Pressed += () => ShellDocuments.Run?.Invoke(Surfaces.CloseRow, surface, UserEvent.Click(surface));
        _away.AddChild(back);
        Seat.AddChild(_away);
        Leave();
        Home();
    }

    public VBoxContainer Seat { get; } = new() { SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, SizeFlagsVertical = Control.SizeFlags.ExpandFill };

    public void Settle()
    {
        switch (Field())
        {
            case TextEdit text when text.HasImeText(): text.ApplyIme(); break;
            case LineEdit line when line.HasImeText(): line.ApplyIme(); break;
        }
        _tells?.Invoke();
    }

    public void Leave()
    {
        // A field that loses the focus gives up its selection, and a control that is taken out loses the focus.
        var field = Field();
        Deselects(field, false);
        ChromeWidgets.Detach(_control);
        Deselects(field, true);
        _away.Visible = true;
    }

    private static void Deselects(Control? field, bool alone)
    {
        switch (field)
        {
            case TextEdit text: text.DeselectOnFocusLossEnabled = alone; break;
            case LineEdit line: line.DeselectOnFocusLossEnabled = alone; break;
        }
    }

    public bool Home()
    {
        Seat.AddChild(_control);
        _away.Visible = _control.GetParent() != Seat;
        return !_away.Visible;
    }

    // The control's own field that has the keys of the window where it stands, or null.
    private Control? Field() =>
        _control.IsInsideTree() && _control.GetViewport().GuiGetFocusOwner() is { } owner && _control.IsAncestorOf(owner) ? owner : null;
}

/// <summary>
/// The keys of the second window, below its surface, so that they come here first. A key belongs to the window in which it went down: what
/// one of the puzzle's still does here writes nothing. One that the surface's text does not take has its row by the main window's key map,
/// under the rule of the surface (<see cref="Surfaces.Refuses"/>): nothing here turns, checks, previews, commits, undoes or travels.
/// </summary>
internal sealed partial class SurfaceWindowKeys : Node
{
    public Func<string, Binding?>? RowOf { get; init; }
    /// <summary>Says why a key does nothing here.</summary>
    public Action<string>? Says { get; init; }
    private readonly HeldInput _keys = new();

    /// <summary>The window lost the focus.</summary>
    public void LetGo() => _keys.LetGo();

    public override void _Input(InputEvent @event)
    {
        if (@event is InputEventKey key && !_keys.Counts((long)key.PhysicalKeycode, key.Pressed, key.Echo))
        {
            GetViewport().SetInputAsHandled();
        }
    }

    public override void _UnhandledKeyInput(InputEvent @event)
    {
        if (@event is not InputEventKey { Pressed: true, Echo: false } key || ShellAdapters.Surfaces.Second is not { } surface)
        {
            return;
        }
        var name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (RowOf?.Invoke(name) is not { } row)
        {
            return;
        }
        GetViewport().SetInputAsHandled();
        if (ShellAdapters.Surfaces.Refuses(surface, row.Command, row.Argument) is { } why)
        {
            Says?.Invoke(why);
            return;
        }
        ShellDocuments.Run?.Invoke(row.Command, row.Argument, UserEvent.Key(name));
    }
}

/// <summary>
/// The live editor's place in the window (K2 gap package 10). The shell opens the panel with the core, before its frame; the frame
/// takes the place of the panel's body as the content of its pane <see cref="EditorPlace.Pane"/>. The body is one for as long as the core
/// is open: the frame takes its place out and puts it back at each rebuild, a closed pane keeps it, and it may stand in the second
/// window (<see cref="SurfaceBody"/>).
/// </summary>
internal sealed class EditorAdapter
{
    private const string NewRow = "file.document.new", OpenRow = "file.document.open", ModulesRow = OwnModules.OpenRow;
    private EditorPanel? _panel;
    private string? _why;

    /// <summary>Whether the frame's pane has the live editor: a script is shown there and nowhere else.</summary>
    public bool Here => _panel is { InPane: true, Closed: false };

    /// <summary>The library's example scripts, or none without the live editor, and the text of one that the solver chose
    /// (<see cref="EditorPanel.Own"/>).</summary>
    public string Examples => Here ? _panel!.Examples : "[]";
    public void Own(string text) => _panel?.Own(text);

    /// <summary>The caret goes to the line of a row of Problems, once the pane shows its script, in the window where the editor is.</summary>
    public void GoTo(Problem row)
    {
        _panel?.GoTo(row);
        ShellAdapters.Surfaces.Front(Surfaces.Editor);
    }

    /// <summary>Opens the editor where this window has one, or null. In a frame the pane says why there is none, and the window opens
    /// as usual.</summary>
    public EditorPanel? Open(ShellContext context, bool frame)
    {
        (_panel, _why) = (null, null);
        var stand = EditorPlace.Of(frame, ShellChrome.SampleOn, System.Environment.GetEnvironmentVariable("M600_EDITOR") == "1");
        if (stand == EditorStand.None)
        {
            return null;
        }
        var pane = stand == EditorStand.Pane;
        if (pane && (_why = EditorPlace.Missing(System.Environment.GetEnvironmentVariable("M600_EDITOR_DLL"), File.Exists)) != null)
        {
            return null;
        }
        try
        {
            return _panel = new EditorPanel(context, pane);
        }
        catch (Exception error) when (pane)
        {
            GD.PushWarning($"the editor did not open: {error.Message}");
            _why = "the editor's library did not load";
            return null;
        }
    }

    /// <summary>What the frame's pane holds: the editor, or why there is none.</summary>
    public Control Content(ChromeFrame frame, string title)
    {
        if (!Here || _panel is not { } panel)
        {
            return ChromeBody.PaneState("notdrawn", title + ": " + (ShellChrome.SampleOn ? ShellChrome.NotHere : _why ?? "the core is not loaded"));
        }
        TokenSet? painted = null;
        void Paint()
        {
            if (ReferenceEquals(painted, frame.Tokens))
            {
                return;
            }
            painted = frame.Tokens;
            panel.Colour(ScriptColours.Of(painted, ScriptWords.Keywords, ScriptWords.Types, ScriptWords.References));
        }
        Paint();
        frame.Rebuilt += Paint;
        frame.Recoloured += Paint;
        void Press(string row, Action run)
        {
            if (ShellAdapters.Surfaces.Refuses(Surfaces.Editor, row) is { } why)
            {
                panel.Say(why);
                return;
            }
            run();
        }
        panel.Offer(() => Press(NewRow, () => ShellDocuments.Run?.Invoke(NewRow, "script", UserEvent.Click("editor"))),
            () => Press(OpenRow, () => ShellDocuments.Run?.Invoke(OpenRow, null, UserEvent.Click("editor"))),
            () => Press(ModulesRow, () => ShellDocuments.Run?.Invoke(ModulesRow, null, UserEvent.Click("editor"))));
        panel.Tells = frame.Say;
        panel.Body.AddChild(new EditorCommitKey
        {
            Typing = () => panel.Typing,
            RowOf = name => frame.Keys?.Resolve(name, [EditorPlace.Pane, Keymap.Global]),
            Take = (key, name, row) => (panel.Context.Root as Shell)?.OwnKey(key, name, row),
            Refused = () => panel.Say(Surfaces.MainOnly),
        });
        return ShellAdapters.Seat(Surfaces.Editor, panel.Body, ShellAdapters.Services.Typed);
    }
}

/// <summary>
/// The commit key while the code field has the focus: Ctrl+Shift+Enter in the shipped key map (ADR-D03.32). The frame leaves a
/// text field's keys to the field, and the field would add a line with this one; so this node takes it first, as
/// <see cref="EditorRunKey"/> takes the run key, and gives it to the window with the solver's press behind it. In the second window it
/// takes the key too, commits nothing and says why.
/// </summary>
internal sealed partial class EditorCommitKey : Node
{
    public Func<bool>? Typing { get; init; }
    public Func<string, Binding?>? RowOf { get; init; }
    public Action<InputEventKey, string, Binding>? Take { get; init; }
    public Action? Refused { get; init; }
    /// <summary>The key that went down as the commit key, and in which window: its repeats and its release are taken too.</summary>
    private (Key Key, Binding Row, SurfacePlace Down)? _held;

    public override void _Input(InputEvent @event)
    {
        if (@event is not InputEventKey key)
        {
            return;
        }
        var name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        var now = ShellAdapters.Surfaces.Of(Surfaces.Editor);
        if (key is { Pressed: true, Echo: false } && (_held is not { } down || down.Key == key.PhysicalKeycode))
        {
            _held = Typing?.Invoke() == true && (key.CtrlPressed || key.AltPressed) && RowOf?.Invoke(name) is { Command: RowsA.CommitRow } row
                ? (key.PhysicalKeycode, row, now) : null;
        }
        if (_held is not { } held || held.Key != key.PhysicalKeycode)
        {
            return;
        }
        GetViewport().SetInputAsHandled();
        if (!key.Pressed)
        {
            _held = null;
        }
        if (key.Echo)
        {
            return;
        }
        if (Surfaces.Acts(held.Down, now))
        {
            Take?.Invoke(key, name, held.Row);
        }
        else if (key.Pressed)
        {
            Refused?.Invoke();
        }
    }
}
