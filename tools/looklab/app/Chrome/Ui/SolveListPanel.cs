using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 gap package 18: the list of the user's solves over the frame (Model/SolveList.cs), the newest first and the practice copies
// below. A press gives the name of its solve on and closes the list, and so does Escape, without one.
public sealed partial class SolveListPanel : ChromeOverlay
{
    public const string PanelName = "SolveListPanel", CopiesWord = "Practice copies", ElsewhereWord = "From other folders", MoreWord = "Show more", OtherWord = "Another folder…", BackWord = "Back to";
    private const int Rows = 12;
    private readonly SolveFolders list;
    private readonly Func<string?> here;
    private readonly VBoxContainer solves = new() { Name = "Solves" }, elsewhere = new() { Name = "Elsewhere" }, copies = new() { Name = "Copies" };
    private readonly Label title = ChromeWidgets.Text("", "TitleLabel", true), state = ChromeWidgets.Text("", "DimLabel"), elsewhereTitle = ChromeWidgets.Text(ElsewhereWord, "MicroLabel", true), copiesTitle = ChromeWidgets.Text(CopiesWord, "MicroLabel", true);
    private readonly VBoxContainer column = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly ScrollContainer scroll = new() { HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true };
    private readonly Button back, more, other;
    // How many entries have their row.
    private int shown;

    public event Action<string>? Chosen;
    public event Action? Other;

    public SolveListPanel(Func<TokenSet> tokens, SolveFolders list, Func<string?> here) : base(tokens, .5f, .12f)
    {
        (Name, this.list, this.here, state.AutowrapMode) = (PanelName, list, here, TextServer.AutowrapMode.WordSmart);
        var body = new VBoxContainer();
        body.AddChild(title); body.AddChild(state); body.AddChild(scroll); body.AddChild(new HSeparator());
        scroll.AddChild(column);
        column.AddChild(solves); column.AddChild(elsewhereTitle); column.AddChild(elsewhere); column.AddChild(copiesTitle); column.AddChild(copies);
        var buttons = new HFlowContainer { Alignment = FlowContainer.AlignmentMode.End };
        buttons.AddChild(back = Press("", () => Back(list.Before!))); buttons.AddChild(more = Press("", list.More)); buttons.AddChild(other = Press(OtherWord, () => Safe.Raise(Other)));
        Sheet(body, buttons);
        list.Changed += Fill; TreeExiting += () => list.Changed -= Fill;
    }

    // Opens the list, and has the host look anew.
    public void Show(string words)
    {
        title.Text = words;
        Open(); other.GrabFocus();
        list.Look();
    }

    private void Back(string folder)
    {
        Close(); Safe.Raise(Chosen, list.Pick(folder));
    }

    // Adds the rows of a new page. The first one takes the keyboard, so the arrow keys go on from there.
    private void Fill()
    {
        if (shown > list.Solves.Count) { SessionWidgets.Clear(solves); SessionWidgets.Clear(copies); shown = 0; }
        Button? first = null;
        for (; shown < list.Solves.Count; shown++)
        {
            ListedSolve solve = list.Solves[shown];
            // A box for each solve: the note that the solver keeps at it gets its place under the button (package 28).
            var row = new VBoxContainer(); (solve.Copy ? copies : solves).AddChild(row);
            Button button = Press(SolveFolders.Words(solve, here(), TimeZoneInfo.Local), () => { Close(); Safe.Raise(Chosen, solve.Name); });
            (button.Disabled, button.Alignment, button.ClipText) = (!solve.Opens && !solve.Rescues, HorizontalAlignment.Left, true);
            row.AddChild(button);
            if (solve.Opens) first ??= button;
        }
        SessionWidgets.Clear(elsewhere);
        foreach (string folder in list.Elsewhere)
        {
            Button button = Press(SolveFolders.Short(SolveFolders.NameOf(folder)), () => Back(folder));
            (button.Alignment, button.ClipText) = (HorizontalAlignment.Left, true);
            elsewhere.AddChild(button);
        }
        elsewhereTitle.Visible = list.Elsewhere.Count > 0;
        (state.Text, state.Visible, copiesTitle.Visible) = (list.State ?? "", list.State != null, copies.GetChildCount() > 0);
        (back.Text, back.Visible) = ($"{BackWord} {SolveFolders.Short(SolveFolders.NameOf(list.Before ?? ""))}", list.Before != null);
        (more.Text, more.Visible) = ($"{MoreWord} ({list.Left})", list.Left > 0);
        // As high as its rows really are, a row's frame included, and at most `Rows` of them.
        float most = solves.GetChildren().Concat(elsewhere.GetChildren()).Concat(copies.GetChildren()).OfType<Control>().Select(r => r.GetCombinedMinimumSize().Y).DefaultIfEmpty().Max() + 4;
        scroll.CustomMinimumSize = new Vector2(0, Math.Min(column.GetCombinedMinimumSize().Y, most * Rows));
        if (IsOpen) first?.GrabFocus();
    }

    private static Button Press(string words, Action does)
    {
        Button button = ChromeWidgets.Tool(words, words);
        button.FocusMode = FocusModeEnum.All; button.Pressed += () => { if (button.IsVisibleInTree()) does(); };
        return button;
    }

    public override bool Key(string key)
    {
        if (key != "Escape") return false;
        Close();
        return true;
    }
}
