using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell;

/// <summary>
/// K2 P2, the window's half of "who gets a key or a drag" (the table is <see cref="InputRoutes"/>): it reads where the keyboard
/// and the pointer are, asks the table and keeps the view that was chosen (<see cref="ViewChoice"/>).
/// </summary>
internal sealed class WindowInput
{
    private readonly ChromeFrame _frame;
    private readonly System.Func<KeyMapPanel?> _keyMap;
    private readonly System.Func<TuningPanel?> _tuning;
    private readonly InputRoutes _routes = new();
    private readonly ReadiedStop _ready = new();

    internal WindowInput(ChromeFrame frame, System.Func<KeyMapPanel?> keyMap, System.Func<TuningPanel?> tuning, bool kept)
    {
        _frame = frame;
        _keyMap = keyMap;
        _tuning = tuning;
        frame.Choice = Views = new ViewChoice(kept);
        Pointer = new PointerGate(frame, _routes, Views);
        frame.KeyWaits = SayFirst;
    }

    /// <summary>The view that the letters and digits go to.</summary>
    internal ViewChoice Views { get; }

    /// <summary>A run that brings a session of its own, or the sample: nobody sits before it who could choose a view.</summary>
    internal static bool Measured => ShellChrome.SampleOn || System.Environment.GetEnvironmentVariable("M600_MEASURED") == "1";

    private static bool IsMenu(ChromeOverlay? overlay) => ChromeFrame.IsMenu(overlay);

    private bool KeyMapPinned => _keyMap() is { Shown.Pinned: true };

    /// <summary>Whether Esc closes something that lies nearer than the preview.</summary>
    internal bool BeforePreview => D02.ShellSlice.Model.Checking != null || EscOrder.BeforePreview(_frame.OpenOverlay != null, KeyMapPinned, _frame.DrawerOpen, _tuning() is { InView: true, Model.Pending: true }, ShellAdapters.Steps.Loose) || ShellAdapters.Record.InView;

    /// <summary>Where the keyboard is now.</summary>
    internal InputPlace Place()
    {
        var owner = _frame.GetViewport()?.GuiGetFocusOwner();
        var overlay = _frame.OpenOverlay;
        var view = Views.Kept || (Views.Chosen is { } chosen
            && (owner == null || (chosen == ViewChoice.Local ? _frame.Local : _frame.Global).IsAncestorOf(owner)));
        return InputRoutes.Place(_frame.KeyCapture != null || (overlay != null && !IsMenu(overlay)), IsMenu(overlay), owner is TextEdit, owner is LineEdit,
            owner is IOwnKeys, view, owner != null);
    }

    /// <summary>Once a step: a text, a panel or a dialog that took the keyboard ends the choice, and so does a view that no
    /// longer shows.</summary>
    internal void Follow()
    {
        if (Views.Chosen is not { } chosen) return;
        if (InputRoutes.EndsChoice(Place()) || (chosen == ViewChoice.Local && _frame.LocalHide.Hidden)) Views.End();
    }

    /// <summary>A view's key, or a row, chooses it.</summary>
    internal void Choose(string view) => _frame.Choose(view);

    /// <summary>Whether nobody gets this key. typed: it belongs to a run of typed text, which has its own words.</summary>
    internal bool NobodyTakes(InputEventKey key, bool typed)
    {
        if (Views.Kept || key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta or Key.None) return false;
        var route = _routes.Key((long)key.PhysicalKeycode, key.Pressed, key.Echo, () =>
        {
            Follow();
            return (Place(), Ask(key));
        });
        if (route.To != InputTo.Nobody) return false;
        if (route.Say && !typed) SayFirst(OS.GetKeycodeString(key.Keycode));
        return true;
    }

    /// <summary>A key as the key map names it. The plus is the sign that is typed, whatever key and Shift a keyboard has it on, and the
    /// number pad's too.</summary>
    internal static string KeyNamed(InputEventKey key) => !key.CtrlPressed && !key.AltPressed && !key.MetaPressed && (key.Unicode == '+' || key.Keycode == Key.KpAdd) ? "Plus"
        : Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));

    private KeyAsk Ask(InputEventKey key)
    {
        var bare = OS.GetKeycodeString(key.Keycode);
        var name = KeyNamed(key);
        var code = KeyChord.Code(key.PhysicalKeycode);
        var rows = _frame.Keys?.Bindings.Where(b => b.Key == name && b.Command.Length > 0).ToArray() ?? [];
        var viewOnly = (rows.Any(b => b.Context is "global-view" or "local-view") || ShellJumble.On && ShellRaw.Has(key)) && _frame.Keys?.Resolve(name, _frame.KeyContexts()) == null;
        var seatKey = !key.CtrlPressed && !key.AltPressed && !key.ShiftPressed && !key.MetaPressed
            && _keyMap()?.Seats?.OfKey(bare) != null;
        return new(InputRoutes.Single(key.CtrlPressed, key.AltPressed, key.MetaPressed, bare, code),
            key.Keycode is Key.Enter or Key.KpEnter && !key.CtrlPressed && !key.AltPressed && !key.MetaPressed || _frame.ControlKeeps(name), viewOnly,
            rows.Length > 0 || _frame.HostKeys.ContainsKey(name) || seatKey || (code != null && ShellTurn.ItemOf(KeyChord.Chord(key, code)) != null));
    }

    private void SayFirst(string key)
    {
        string? Bound(string command, string? argument) =>
            _frame.Keys?.Bindings.FirstOrDefault(b => b.Context == Keymap.Global && b.Command == command && b.Argument == argument)?.Key;
        _frame.Say(ViewChoice.First(Bound(ViewChoice.GlobalRow, null), _frame.LocalDrawn ? Bound(ViewChoice.LocalRow, ViewChoice.Choose) : null), true);
    }

    /// <summary>What the views have of the pointer.</summary>
    internal PointerGate Pointer { get; }

    internal void EndDrag() => _routes.EndDrag();

    /// <summary>The window lost the focus.</summary>
    internal void LetGo()
    {
        _routes.LetGo();
        Views.End();
    }

    internal void Readied(int? job) => _ready.Readied(job, Engine.GetFramesDrawn());

    /// <summary>Whether a job's stop is ready and no frame has shown that yet. A scripted run sends its keys as it always did.</summary>
    internal bool TooSoon(int? armed) => !Views.Kept && armed != null && !_ready.Seen(armed, Engine.GetFramesDrawn());
}

public partial class Shell
{
    /// <summary>
    /// K2 P2 (the owner's picks B1.5, B1.6 and H2.4): the one gate of the pointer's buttons and wheel. Only a press that went
    /// down in a drawn view, with nothing over it, turns, pans, carries or clicks there, and it does so to its release. True
    /// when the views have no part in this event; <see cref="ViewAt"/>, <see cref="Turn(InputEvent)"/> and
    /// <see cref="Pan"/> then answer nothing.
    /// </summary>
    private bool RoutePointer(InputEvent input, bool let)
    {
        if (_chrome is not { } chrome) return false;
        var gate = chrome.Routes.Pointer;
        var word = gate.See(input, at => ViewAt(at) switch { null => null, HostLibrary.Local => ViewChoice.Local, _ => ViewChoice.Global }, let, _viewDrag.Carrying);
        if (word == PointerWord.Drop) DropOnLocal(gate.From!, ((InputEventMouseButton)input).Position);
        else if (word == PointerWord.Cut) EndGestures();
        else if (word == PointerWord.Away) ShellPick.Point(null);
        var others = word is PointerWord.No or PointerWord.Cut or PointerWord.Away;
        _menuPointer |= others;
        return others;
    }

    /// <summary>H2.4: the selected piece, dragged out of Global and let go over Local, is what Local frames.</summary>
    private void DropOnLocal(string from, Vector2 at)
    {
        if (from == ViewChoice.Local || _chrome is not { } chrome || !ReferenceEquals(chrome.Frame.ViewUnder(at), chrome.Frame.Local)) return;
        if (ShellLocal.Aim() is int cell) chrome.Frame.Say($"Local frames cell {CapNaming.Cell(cell)}, the selected sticker's cell");
    }
}
