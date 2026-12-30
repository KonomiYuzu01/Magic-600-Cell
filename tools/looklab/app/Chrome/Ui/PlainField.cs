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

    // The engine switches the input method on at each drawing of an edited field, before the signal Draw, and when the mouse button
    // goes up, without a drawing. The field of a SpinBox is the engine's own and comes here by itself.
    public static void Keep(LineEdit field)
    {
        field.Draw += () => { if (field is not PlainField { OwnWords: true } && field.IsEditing()) field.GetWindow().SetImeActive(false); };
        field.GuiInput += e => { if (e is InputEventMouseButton) field.QueueRedraw(); };
    }
}
