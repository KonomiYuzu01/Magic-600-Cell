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
}

/// <summary>
/// The live editor's place in the window (K2 gap package 10). The shell opens the panel with the core, before its frame; the frame
/// takes the panel's body as the content of its pane <see cref="EditorPlace.Pane"/>. The body is one for as long as the core is
/// open: the frame takes it out and puts it back at each rebuild, and a closed pane keeps it.
/// </summary>
internal sealed class EditorAdapter
{
    private const string NewRow = "file.document.new", OpenRow = "file.document.open";
    private EditorPanel? _panel;
    private string? _why;

    /// <summary>Whether the frame's pane has the live editor: a script is shown there and nowhere else.</summary>
    public bool Here => _panel is { InPane: true, Closed: false };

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
        panel.Offer(() => ShellDocuments.Run?.Invoke(NewRow, "script", UserEvent.Click("editor")), () =>
        {
            // The line asks for the path, as Save as does; the row's own answer says what became of it.
            if (frame.Overlays.GetChildren().OfType<CommandPalette>().FirstOrDefault() is { } palette)
            {
                palette.Open();
                palette.Type($"> {OpenRow} ");
                palette.Query.CaretColumn = palette.Query.Text.Length;
            }
        });
        panel.Body.AddChild(new EditorCommitKey
        {
            Typing = () => panel.TextFocused,
            RowOf = name => frame.Keys?.Resolve(name, [EditorPlace.Pane, Keymap.Global]),
            Take = (key, name, row) => (panel.Context.Root as Shell)?.OwnKey(key, name, row),
        });
        return panel.Body;
    }
}

/// <summary>
/// The commit key while the code field has the focus: Ctrl+Shift+Enter in the shipped key map (ADR-D03.32). The frame leaves a
/// text field's keys to the field, and the field would add a line with this one; so this node takes it first, as
/// <see cref="EditorRunKey"/> takes the run key, and gives it to the window with the solver's press behind it.
/// </summary>
internal sealed partial class EditorCommitKey : Node
{
    public Func<bool>? Typing { get; init; }
    public Func<string, Binding?>? RowOf { get; init; }
    public Action<InputEventKey, string, Binding>? Take { get; init; }
    /// <summary>The key that went down as the commit key: its repeats and its release are taken too.</summary>
    private (Key Key, Binding Row)? _held;

    public override void _Input(InputEvent @event)
    {
        if (@event is not InputEventKey key)
        {
            return;
        }
        var name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (key is { Pressed: true, Echo: false } && (_held is not { } down || down.Key == key.PhysicalKeycode))
        {
            _held = Typing?.Invoke() == true && (key.CtrlPressed || key.AltPressed) && RowOf?.Invoke(name) is { Command: RowsA.CommitRow } row
                ? (key.PhysicalKeycode, row) : null;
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
        if (!key.Echo)
        {
            Take?.Invoke(key, name, held.Row);
        }
    }
}
