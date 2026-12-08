using System;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D03 D18 (ADR-D01.58; D03-E-07): a drag out of a view into the editor. A drag in a view turns the camera, so
// the two are told apart by where the drag starts: a left press on a sticker of the selected piece carries that
// sticker's typed reference, and a press anywhere else turns the camera as before. A press that moves less than the
// camera's three pixels is still a click. The host follows its pointer through this model and starts the drag when
// the model says so; the model holds no input type, so the console tests run it.
public sealed class ViewDrag
{
    public const string Kind = "sticker";
    // The camera's own rule: a press becomes a drag once the pointer has moved three pixels.
    public const double Threshold = 3;

    /// <summary>The typed reference a press in a view carries: the sticker under the pointer when it is a sticker of
    /// the selected piece. Null with nothing selected, with nothing under the pointer, and on another piece.</summary>
    public static string? Reference(uint? selectedPiece, uint? pressedPiece, uint? pressedSticker) =>
        selectedPiece is uint selected && pressedPiece == selected && pressedSticker is uint sticker
            ? SixCsService.Reference(Kind, sticker.ToString(CultureInfo.InvariantCulture)) : null;

    private string? armed;
    private double fromX, fromY;

    /// <summary>A press waits for its three pixels.</summary>
    public bool Armed => armed != null;
    /// <summary>A drag was started and its release is still to come.</summary>
    public bool Carrying { get; private set; }
    /// <summary>The press, or the drag it became, is this model's: the camera takes no part in it.</summary>
    public bool Holds => Armed || Carrying;
    public int Started { get; private set; }
    public string? Last { get; private set; }

    /// <summary>A left press. It arms the drag when it carries a reference and Ctrl is not held (Ctrl+left is the
    /// pan). True when armed: the camera then arms nothing for this press.</summary>
    public bool Press(string? reference, bool ctrl, double x, double y)
    {
        Carrying = false;
        armed = ctrl ? null : reference; fromX = x; fromY = y;
        return Armed;
    }

    /// <summary>The pointer moved with the button held. An armed press that has moved under three pixels is still a
    /// click and answers null; the first move past them starts the drag, once, and answers the reference to carry.</summary>
    public string? Move(double x, double y)
    {
        if (armed == null) return null;
        double dx = x - fromX, dy = y - fromY;
        if (Math.Sqrt(dx * dx + dy * dy) < Threshold) return null;
        string carried = armed;
        armed = null; Carrying = true; Started++; Last = carried;
        return carried;
    }

    /// <summary>The button's release. True when it ends a carried drag: that release is the drop, not a click.</summary>
    public bool Release()
    {
        bool carried = Carrying;
        armed = null; Carrying = false;
        return carried;
    }
}
