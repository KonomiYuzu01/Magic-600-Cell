using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 P2: who gets a key or a drag, by the owner's picks of 25 December 2026 (B1.3, B1.5, B1.6, B1.7). They stand over
// ADR-D01.19, ADR-D03.30 and ADR-D03.50 (keys went to the view under the pointer; since the owner's answer Q2.2 of 31 December 2026
// they do so nowhere any more, in a measured run and in Look Lab neither) and over ADR-D03.53 (with nothing open
// the first Esc readied the stop of a job, also while a preview stood).
//
//   the keyboard is ...            | letter, digit          | Enter      | Esc        | every other key
//   in a view that was chosen      | the window's order     | the same   | EscOrder   | the window's order
//   nowhere                        | nobody, with words     | nobody (1) | EscOrder   | the window's order (1)
//   on a control of a panel        | nobody, with words     | the control| EscOrder   | the window's order (1) (2)
//   on a panel with its own keys   | the panel              | the window's order, which asks the preview, then the panel
//   in a field, in the editor      | the field, the editor; what it leaves runs a row as it always did
//   in a menu of the view          | the menu, and the view stays chosen
//   in a dialog                    | the dialog, and no view is chosen any more
//   (1) A key that is bound in the views alone is nobody's here either, with the same words; so are the raw view's own (RawView.Has).
//   (2) Tab and Shift+Tab move the keyboard on from there, and a key that the control keeps (IKeepsKeys) is the control's, also
//   before a preview that waits.
//
// The window's order: the pending preview's keys, the frame's rows, the session's keys. The receiver is fixed when the
// key goes down: its repeats and its release go nowhere else, whatever opens or closes meanwhile. A letter or a digit
// that the views got acts once, however long it is held.
//
//   a button goes down ...         | and until it comes up
//   on the picture of a view       | the drag is the view's: the selected piece's reference (ViewDrag), else a turn of the
//                                  | view (left: 3D, right: 4D), with Ctrl a pan; none of them turns the puzzle
//   in a panel, a menu, a dialog   | nothing of it is the view's, wherever it comes up
//   on a part that takes no key    | the same, and the view that was chosen stays chosen
//   while another button is down   | nothing of it is the view's
public enum InputPlace { Nowhere, View, Panel, OwnPanel, Field, Editor, Menu, Dialog }

public enum InputTo { Nobody, Window, Panel, Field, Editor, Menu, Dialog }

// Keyless: a cell of the orbit rail, the band of special states or a button beside the piece, which take no key.
public enum PressOn { View, Panel, Menu, Dialog, Keyless }

// What a key is. Single: a letter or a digit without Ctrl, Alt or Meta. Accept: Enter, which presses a focused control, or a key
// that this control keeps.
// ViewOnly: bound in the views and nowhere else. Means: something would have run had a view been chosen.
public readonly record struct KeyAsk(bool Single, bool Accept = false, bool ViewOnly = false, bool Means = false);

// Say: nobody gets the key although it means something, and the solver is told what to do first.
public readonly record struct KeyRoute(InputTo To, bool Say = false);

// The view that the letters and digits go to: chosen by a click on it or by its key, and given up by a click on a panel,
// by typing, by a dialog and by the window's loss of the focus. Last is the view chosen last, which a row that was not run
// by a key of a view acts on. Kept: nobody sits before a measured or scripted run who could choose again, so it starts in
// Global and keeps its choice; a field, a panel with its own keys and a dialog still come first there.
public sealed class ViewChoice
{
    public const string Global = "Global", Local = "Local", GlobalRow = "view.global", LocalRow = "view.local", Choose = "choose";
    public string? Chosen { get; private set; }
    public string Last { get; private set; } = Global;
    // Whether a view was chosen at all.
    public bool Ever { get; private set; }
    public bool Kept { get; }
    public event Action? Changed;

    public ViewChoice(bool kept = false) { Kept = kept; if (kept) Chosen = Global; }

    public void Take(string view)
    {
        if (Chosen == view) return;
        Chosen = Last = view; Ever = true; Safe.Raise(Changed);
    }

    public void End()
    {
        if (Kept || Chosen == null) return;
        Chosen = null; Safe.Raise(Changed);
    }

    // The view that has the keyboard again after a find that selected something, for its name was typed and that gave the view up: the
    // one that was chosen last. Null where a view is chosen, or where the solver went on to another text or panel (elsewhere).
    public string? Back(bool elsewhere, bool localHidden) => Kept || Chosen != null || elsewhere ? null : Last == Local && localHidden ? Global : Last;

    public static string? Context(string? view) => view == null ? null : view == Local ? "local-view" : "global-view";

    // What is said where a key needs a view and none is chosen. The keys are those of the key map in force.
    public static string First(string? globalKey, string? localKey)
    {
        string keys = (globalKey is { Length: > 0 }, localKey is { Length: > 0 }) switch
        {
            (true, true) => $", or press {globalKey} for Global or {localKey} for Local",
            (true, false) => $", or press {globalKey} for Global", (false, true) => $", or press {localKey} for Local", _ => "",
        };
        return "Choose a view first: click it" + keys;
    }
}

public sealed class InputRoutes
{
    private readonly Dictionary<long, (InputTo To, bool Single)> keys = new();
    private (long Button, string? View)? drag;

    // The inmost place wins: what lies over the frame, then a text, then a panel that takes keys itself, then the view.
    public static InputPlace Place(bool dialog, bool menu, bool editor, bool field, bool ownPanel, bool view, bool panel) =>
        dialog ? InputPlace.Dialog : menu ? InputPlace.Menu : editor ? InputPlace.Editor : field ? InputPlace.Field
        : ownPanel ? InputPlace.OwnPanel : view ? InputPlace.View : panel ? InputPlace.Panel : InputPlace.Nowhere;

    // Whether being there gives up the view that was chosen.
    public static bool EndsChoice(InputPlace place) => place is not (InputPlace.View or InputPlace.Menu or InputPlace.Nowhere);

    // What a pointer press is on, from the outside in: a dialog or a menu, a window that floats over the frame (floats: a drawer, the
    // record, the check list, the pinned key map), a part that takes no key, a view.
    public static PressOn On(bool dialog, bool menu, bool floats, bool keyless, bool view) =>
        dialog ? PressOn.Dialog : menu ? PressOn.Menu : floats ? PressOn.Panel : keyless ? PressOn.Keyless : view ? PressOn.View : PressOn.Panel;

    // Whether a pointer press there gives up the view that was chosen (Q2.2).
    public static bool EndsChoice(PressOn on) => on is PressOn.Panel or PressOn.Dialog;

    // A letter or a digit by its name in the key map or, on another layout, by its place on the keyboard.
    public static bool Single(bool ctrl, bool alt, bool meta, string name, string? code) => !ctrl && !alt && !meta
        && ((name.Length == 1 && char.IsLetterOrDigit(name[0])) || (name.Length == 4 && name.StartsWith("Kp ", StringComparison.Ordinal) && char.IsDigit(name[3]))
            || (code != null && (code.StartsWith("Key", StringComparison.Ordinal) || code.StartsWith("Digit", StringComparison.Ordinal))));

    // The same of a key's whole name, as the key map writes it. Shift does not make a letter another kind of key.
    public static bool Single(string name)
    {
        int at = name.Length < 2 ? 0 : name.LastIndexOf('+', name.Length - 2) + 1;
        return name[..at] is "" or "Shift+" && Single(false, false, false, name[at..], null);
    }

    public static KeyRoute Of(InputPlace place, KeyAsk key) => place switch
    {
        InputPlace.Dialog => new(InputTo.Dialog),
        InputPlace.Menu => new(InputTo.Menu),
        InputPlace.Editor => new(InputTo.Editor),
        InputPlace.Field => new(InputTo.Field),
        InputPlace.OwnPanel => new(key.Single ? InputTo.Panel : InputTo.Window),
        InputPlace.View => new(InputTo.Window),
        InputPlace.Panel when key.Accept => new(InputTo.Panel),
        _ when key.Single || key.ViewOnly => new(InputTo.Nobody, key.Means || key.ViewOnly),
        _ => new(InputTo.Window),
    };

    public KeyRoute Key(long key, bool pressed, bool echo, Func<(InputPlace Place, KeyAsk Ask)> ask)
    {
        if (!pressed) return new(keys.Remove(key, out var held) ? held.To : InputTo.Window);
        if (echo && keys.TryGetValue(key, out var down)) return new(down.Single && down.To == InputTo.Window ? InputTo.Nobody : down.To);
        (InputPlace place, KeyAsk asked) = ask();
        KeyRoute route = Of(place, asked);
        keys[key] = (route.To, asked.Single);
        return route;
    }

    // A pointer button goes down, in a view of that name or on something else. True when what follows, up to its release,
    // is the view's. others: whether another button is down now, for a release can get lost in another window.
    public bool Press(long button, PressOn on, string? view, bool others)
    {
        if (others && drag is { } held && held.Button != button) return false;
        drag = (button, on == PressOn.View ? view : null);
        return Dragging;
    }

    // It comes up. The view whose press it ends, or null: only that can be a click or a drop.
    public string? Release(long button)
    {
        if (drag is not { } held || held.Button != button) return null;
        drag = null;
        return held.View;
    }

    // The pointer moves with a button down: whether the views see it.
    public bool Dragging => drag is { View: not null };

    // The press ended before its button came up. Whatever that button still does is nobody's.
    public void EndDrag() { if (drag is { } held) drag = (held.Button, null); }

    // The window lost the focus: no key and no button that was down has a receiver any more.
    public void LetGo() { keys.Clear(); drag = null; }
}

// The session's one group of two keys (rust/c600-command/src/keys/keymap.rs): its router waits for the second one with no time-out,
// and any other key only ends the group. The window has meanings of its own for F and I, so while the group waits the next key is
// the session's, whatever it is: a press that the window kept would leave the group open, and a later turn would end it unsaid.
public sealed class KeyGroup
{
    public const string First = "Ctrl+KeyG", Waits = "Ctrl+G waits for its second key: F or I";
    private string? second;
    public bool Open { get; private set; }

    // A press went the session's way, sent or among the keys that wait: it has them in the order of the presses.
    public void Went(string chord) => Open = chord == First;
    // The session never had it. The first key opens nothing then, and the group still waits for a second one.
    public void Kept(bool second) => Open = second;
    // The first key ran a row of the solver's own there: it opens no group.
    public void Close() => Open = false;
    public void Forget() { Open = false; second = null; }

    // Whether the key is the group's second one, to its release. code: its place on the keyboard; a modifier is no key.
    public bool Takes(string? code, bool pressed, bool echo)
    {
        if (code == null) return false;
        if (!pressed) { bool mine = second == code; if (mine) second = null; return mine; }
        if (echo) return second == code;
        second = Open ? code : null;
        Open = false;
        return second != null;
    }

    // What came of a second key that ran nothing, or null where the solver meant that (Esc) or the session has said it.
    public static string? Ended(string chord) => chord is "Escape" or "KeyF" or "KeyI" ? null
        : $"Ctrl+G was waiting for F or I, so {Keymap.CapName(chord)} only ended that: press {Keymap.CapName(chord)} again";

    // Ctrl, Alt or Meta was still down from the key before when a turning key went down: it is another chord, and turns nothing.
    // bare: the chord without them. Null where the chord has none.
    public static (string Bare, string Words)? Rolled(string chord)
    {
        string[] parts = chord.Split('+');
        string[] extra = parts[..^1].Where(part => part != "Shift").ToArray();
        string bare = string.Join("+", parts.Where(part => !extra.Contains(part)));
        return extra.Length == 0 ? null : (bare, $"Press {Keymap.CapName(bare)} without {string.Join("+", extra)}");
    }
}

// What one Esc does, from the inside out (B1.3): exactly one of these, the first that is there.
public enum EscAct { PopUp, KeyMap, Drawer, Tuning, Loose, Preview, Page, Ready, Stop, Frame, Nothing }

public static class EscOrder
{
    // popUp: an overlay; keyMap: the key map is pinned; drawer: a side panel lies over the views; tuning: a live change of the tuning panel; job: one runs; readied:
    // its stop is ready and the solver saw that; frame: focus mode or a maximised pair; loose: the row of steps has a step or a press that is not kept;
    // page: an orbit's page is open and no view has the keyboard.
    public static EscAct Next(bool popUp, bool keyMap, bool drawer, bool tuning, bool preview, bool job, bool readied, bool frame, bool loose = false, bool page = false) =>
        popUp ? EscAct.PopUp : keyMap ? EscAct.KeyMap : drawer ? EscAct.Drawer : tuning ? EscAct.Tuning : loose ? EscAct.Loose : preview ? EscAct.Preview
        : page ? EscAct.Page : job ? (readied ? EscAct.Stop : EscAct.Ready) : frame ? EscAct.Frame : EscAct.Nothing;

    // Whether something nearer than the preview is there, so that this Esc is not the preview's.
    public static bool BeforePreview(bool popUp, bool keyMap, bool drawer, bool tuning, bool loose = false) => Next(popUp, keyMap, drawer, tuning, true, false, false, false, loose) != EscAct.Preview;
}

// A stop that is ready counts only once a frame has shown it, so an Esc that came before that frame stops nothing.
public sealed class ReadiedStop
{
    private int? job;
    private long at;
    public void Readied(int? id, long framesDrawn) { job = id; at = framesDrawn; }
    public bool Seen(int? armed, long framesDrawn) => armed != null && armed == job && framesDrawn > at;
}
