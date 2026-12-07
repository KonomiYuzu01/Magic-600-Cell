using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D10 (ADR-D03.40): the import's confirm gate, a bar in the form of the branch switch's gate: the question,
// then Confirm and Cancel. A document's body adds it as its first row, across the log's pane; it is a row of the
// pane and no overlay, so nothing is dimmed and the log under it stays readable. It is hidden until the host asks
// (Asked). Each button gives its word to the host (Answered: confirm or cancel) and hides nothing by itself: the
// host closes the question.
public sealed partial class ImportGateBar : HBoxContainer
{
    public const string BarName = "ImportGate", ConfirmName = "ImportConfirm", CancelName = "ImportCancel";
    public event Action<string>? Answered;
    public bool Asked { get => Visible; set => Visible = value; }

    public ImportGateBar()
    {
        Name = BarName; Visible = false;
        Label ask = ChromeWidgets.Text(LogImport.Question, "AccentLabel"); ask.SizeFlagsHorizontal = SizeFlags.ExpandFill; AddChild(ask);
        Button yes = ChromeWidgets.Tool("Confirm", LogImport.ConfirmTip); yes.Name = ConfirmName;
        yes.Pressed += () => Safe.Raise(Answered, LogImport.ConfirmWord); AddChild(yes);
        Button no = ChromeWidgets.Tool("Cancel", LogImport.CancelTip); no.Name = CancelName;
        no.Pressed += () => Safe.Raise(Answered, LogImport.CancelWord); AddChild(no);
    }
}
