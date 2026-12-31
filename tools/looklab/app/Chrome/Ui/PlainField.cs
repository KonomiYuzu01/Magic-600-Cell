using System;
using Godot;

namespace Magic600.Chrome;

// K2: the one field for what the program itself can read: the name of a piece or a place, a number, a command, an expression. These
// are digits, signs and plain letters. An input method, as for Chinese, would hold the letters back and take the minus signs, so it
// is off here. A field for the solver's own words, such as the name of a macro, is a LineEdit and takes every language.
public sealed partial class PlainField : LineEdit
{
    private bool ownWords;
    // Of several fields that are made at one place, the one for the solver's own words.
    public bool OwnWords { get => ownWords; set { if (ownWords == value) return; ownWords = value; QueueRedraw(); } }

    public PlainField() => Keep(this);

    // Only an insertion into an empty search starts at the end. Leave later edits and selections alone.
    public static void Search(LineEdit field)
    {
        bool empty = true;
        field.FocusEntered += () => empty = field.Text.Length == 0;
        field.TextChanged += text =>
        {
            if (empty && text.Length > 0 && field.CaretColumn == 0) field.CaretColumn = text.Length;
            empty = text.Length == 0;
        };
    }

    // A field that opens the finder: on a click, or on Enter with what is typed in it. The focus alone opens nothing, so Tab goes past.
    // The second word says whether a key asked.
    public static void Asks(LineEdit field, Action<string, bool> ask)
    {
        field.GuiInput += e =>
        {
            if (e is not InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) return;
            field.AcceptEvent(); ask(field.Text, false);
        };
        field.TextSubmitted += text => ask(text, true);
    }

    // The engine switches the input method on at each drawing of an edited field, before the signal Draw, and when the mouse button
    // goes up, without a drawing. The field of a SpinBox is the engine's own and comes here by itself.
    public static void Keep(LineEdit field)
    {
        field.Draw += () => { if (field is not PlainField { OwnWords: true } && field.IsEditing()) field.GetWindow().SetImeActive(false); };
        field.GuiInput += e => { if (e is InputEventMouseButton) field.QueueRedraw(); };
    }
}
