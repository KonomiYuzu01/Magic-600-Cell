using System;
using Godot;

namespace Magic600.Chrome;

// K2: the place of the frame's notice (NoticeCard says which). It is one label, in the top bar's slot or on the card, so it is never shown
// twice; its words, its ink and its time are the frame's (Say, Unsay, _Process) and the same in both places.
public sealed partial class ChromeFrame
{
    // Over the frame and over what is open on it. It is no part of the layout, and the pointer goes through it.
    private readonly PanelContainer noticeCard = new() { Name = NoticeCard.Name, ThemeTypeVariation = "OverlayBox", MouseFilter = MouseFilterEnum.Ignore, Visible = false };
    // The tooltip of words that are cut. The engine's own needs the pointer for the card, and a button under the card would not hear its press
    // then: it takes one only where the pointer was its own before.
    private readonly PanelContainer noticeTip = new() { Name = NoticeCard.TipName, ThemeTypeVariation = "TooltipPanel", MouseFilter = MouseFilterEnum.Ignore, Visible = false };
    private readonly Label noticeWhole = new() { ThemeTypeVariation = "TooltipLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart, ClipText = true, TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis, MouseFilter = MouseFilterEnum.Ignore };
    private Control? topBar, noticeSlot;
    private bool noticeCut, noticeAsked;
    private double noticeRests;

    // The bar is laid out at the end of the step, before its picture: so is this, and again whenever the slot's room changes.
    private void SeatNotice()
    {
        if (noticeAsked) return;
        noticeAsked = true;
        Callable.From(() => { noticeAsked = false; if (IsInstanceValid(this) && IsInsideTree()) PlaceNotice(); }).CallDeferred();
    }

    private void PlaceNotice()
    {
        Vector2 inset = Notice.GetThemeStylebox("normal").GetMinimumSize(); double needed = ChromeWidgets.Needed(Notice);
        bool card = NoticeCard.Needed(Notice.Text, needed, noticeSlot == null ? null : noticeSlot.Size.X - inset.X);
        Control home = card || noticeSlot == null ? noticeCard : noticeSlot;
        if (Notice.GetParent() != home) { ChromeWidgets.Detach(Notice); home.AddChild(Notice); }
        noticeCard.Visible = card; noticeTip.Visible = false; noticeRests = 0;
        Notice.MouseFilter = card ? MouseFilterEnum.Ignore : MouseFilterEnum.Pass;
        Notice.AutowrapMode = card ? TextServer.AutowrapMode.WordSmart : TextServer.AutowrapMode.Off;
        Notice.MaxLinesVisible = card ? NoticeCard.Lines : -1;
        if (!card) { noticeCut = false; Notice.CustomMinimumSize = Vector2.Zero; return; }
        // As wide as the words, up to the card's most, and as high as the lines that it shows.
        int edge = Tokens.Px("space.3"); Vector2 pad = noticeCard.GetThemeStylebox("panel").GetMinimumSize() + inset;
        float width = (float)Math.Max(1, Math.Min(Math.Ceiling(needed), Math.Floor(NoticeCard.Most(Size.X, Tokens.Px("dock.width"), edge) - pad.X)));
        (int lines, float high) = NumberKeeper.Fold(Notice.GetThemeFont("font"), Notice.GetThemeFontSize("font_size"), Notice.Text, width, NoticeCard.Lines, Notice.GetThemeConstant("line_spacing"));
        noticeCut = lines > NoticeCard.Lines;
        Notice.CustomMinimumSize = new Vector2(width, high) + inset;
        noticeCard.Size = new Vector2(width, high) + pad;
        (int x, int y) = NoticeCard.At(Size.X, topBar == null ? 0 : topBar.GetGlobalRect().End.Y - GlobalPosition.Y, noticeCard.Size.X, edge, Tokens.Px("space.1"));
        noticeCard.Position = new Vector2(x, y);
    }

    // The pointer on the card whose words are cut. The card does not have it: what is under the card does.
    private bool OnCutNotice => noticeCut && pointer is { } at && noticeCard.GetGlobalRect().HasPoint(at);

    // Once a step: the whole of the words, just below the card.
    private void PointAtNotice(double delta)
    {
        noticeRests = NoticeCard.Rested(OnCutNotice, noticeRests, delta);
        bool stands = noticeRests >= NoticeCard.Rest;
        if (stands == noticeTip.Visible) return;
        noticeTip.Visible = stands;
        if (!stands) return;
        noticeWhole.Text = Notice.TooltipText;
        Font font = noticeWhole.GetThemeFont("font"); int size = noticeWhole.GetThemeFontSize("font_size"), spacing = noticeWhole.GetThemeConstant("line_spacing"), gap = Tokens.Px("space.1");
        Vector2 pad = noticeTip.GetThemeStylebox("panel").GetMinimumSize(), inset = noticeWhole.GetThemeStylebox("normal").GetMinimumSize(); float width = noticeCard.Size.X - pad.X - inset.X, top = noticeCard.Position.Y + noticeCard.Size.Y + gap;
        int most = NoticeCard.TipLines(Size.Y - top - gap - pad.Y - inset.Y, font.GetHeight(size) + spacing);
        noticeWhole.MaxLinesVisible = most;
        noticeWhole.CustomMinimumSize = new Vector2(width, NumberKeeper.Fold(font, size, noticeWhole.Text, width, most, spacing).High) + inset;
        noticeTip.Size = noticeWhole.CustomMinimumSize + pad;
        noticeTip.Position = new Vector2(noticeCard.Position.X, top);
    }

    // The frame is made anew, and the notice with it. One that stood in the bar went with the bar.
    private void ClearNotice()
    {
        noticeCard.Visible = noticeTip.Visible = noticeCut = false; topBar = noticeSlot = null;
        if (Notice == null || !IsInstanceValid(Notice) || Notice.GetParent() != null && Notice.GetParent() != noticeCard) return;
        ChromeWidgets.Detach(Notice); Notice.QueueFree();
    }
}
