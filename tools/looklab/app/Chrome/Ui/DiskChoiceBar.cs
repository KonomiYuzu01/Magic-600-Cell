using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D16 (ADR-D01.79, revision 6's R-3; D03-E-13): the bar of a document whose file changed on disk since the
// exit. A document's body holds it as a row of the pane, after the import's gate; it is no overlay, and nothing is
// dimmed. Its first line says what happened and which of the two versions the pane shows. Under it are three
// buttons: the other version in the pane, Keep exit contents and Use file on disk. The line wraps and the buttons
// flow, so the bar fits a narrow pane. It shows only while the document holds both versions (Offer). Each button
// gives its word to the host (Chosen: show, keep or file); nothing here changes a document or closes the bar.
// K2 A-01: a document of a live solve has it too, whenever its file changed, in words of its own (DiskChoice).
public sealed partial class DiskChoiceBar : VBoxContainer
{
    public const string BarName = "DiskChoice", LineName = "DiskChoiceLine", ButtonsName = "DiskChoiceButtons";
    public const string ShowName = "DiskShow", KeepName = "DiskKeep", FileName = "DiskFile";
    public event Action<string>? Chosen;
    public bool Offered => Visible;
    public string Line => line.Text;
    private readonly Label line;
    private readonly Button show, keep, file;

    public DiskChoiceBar()
    {
        Name = BarName; Visible = false;
        line = ChromeWidgets.Text("", "AccentLabel"); line.Name = LineName; line.AutowrapMode = TextServer.AutowrapMode.WordSmart; AddChild(line);
        var buttons = new HFlowContainer { Name = ButtonsName }; AddChild(buttons);
        show = ChromeWidgets.Tool("", DiskChoice.ShowTip); show.Name = ShowName;
        show.Pressed += () => Safe.Raise(Chosen, DiskChoice.ShowWord); buttons.AddChild(show);
        keep = ChromeWidgets.Tool(DiskChoice.KeepLabel, DiskChoice.KeepTip); keep.Name = KeepName;
        keep.Pressed += () => Safe.Raise(Chosen, DiskChoice.KeepWord); buttons.AddChild(keep);
        file = ChromeWidgets.Tool(DiskChoice.FileLabel, DiskChoice.FileTip); file.Name = FileName;
        file.Pressed += () => Safe.Raise(Chosen, DiskChoice.FileWord); buttons.AddChild(file);
    }

    // Shows the bar for a document that holds both versions, with the version its pane shows, and hides it for any
    // other document.
    public void Offer(Document document)
    {
        Visible = document.DiskText != null;
        if (!Visible) return;
        line.Text = DiskChoice.Line(document);
        show.Text = DiskChoice.ShowLabel(document);
        (keep.Text, keep.TooltipText) = DiskChoice.Keep(document);
        (file.Text, file.TooltipText) = DiskChoice.Take(document);
    }
}
