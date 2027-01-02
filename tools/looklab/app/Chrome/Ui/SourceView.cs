using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6, P6.10 and P6.21 (ADR-D01.69): the part `source`, the script of the chosen macro or of the copy in hand as text to read, with the turn that
// the slider stands at. Its first line says who had a part in the macro beside the solver.
public sealed partial class SourceView : VBoxContainer, IPartControl
{
    private readonly MacroDesk desk; private readonly IMacroWindow window; private readonly Func<TokenSet> tokens;
    private readonly PageRows head; private readonly ScrollContainer scroll = new() { Name = "SourceScroll", SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill }; private readonly SourceLines text;
    private bool due = true, anew = true; private (string, bool) told = ("", false); private string? why;

    public SourceView(MacroDesk desk, IMacroWindow window, Func<TokenSet> tokens)
    {
        (this.desk, this.window, this.tokens) = (desk, window, tokens); Name = "SourcePart"; (SizeFlagsVertical, SizeFlagsHorizontal) = (SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        head = new(Parts.Source, "SourceHead", tokens); text = new(tokens, scroll); AddChild(head); AddChild(scroll); scroll.AddChild(text);
        desk.Changed += Mark; PartStyles.Changed += Dress;
    }
    public override void _Notification(int what) { if (what == NotificationPredelete) { desk.Changed -= Mark; PartStyles.Changed -= Dress; } }

    public Control Body => this;
    public string Id => Parts.Source;
    public string Title => "Script of the macro";
    public bool Filled => desk.Source.Of != null;
    public PartNeed Need { get; } = PartNeed.UntilReached("The chosen macro has a script to read");
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { }
    public bool Seen => IsInstanceValid(this) && IsVisibleInTree();

    private void Mark() => due = true;
    // Another solve: what was said of a press goes.
    public void Forget() { why = null; Mark(); }
    public void Dress() => (due, anew) = (true, true);

    public void Step()
    {
        if (!IsInstanceValid(this)) return;
        if (told != (Title, Filled)) { told = (Title, Filled); Safe.Raise(Changed); }
        if (!Seen) return;
        if (due) Fill();
        text.Live = window.Slider is var (preview, turn) ? desk.Live(preview, turn) : null;
    }

    private void Fill()
    {
        bool fresh = anew; (due, anew) = (false, false); MacroSource source = desk.Source; var rows = new List<PageRow>();
        if (source.Of is not { } of) rows.Add(new PageText(MacroSource.NothingShown, PartCell.Dim, TextRole.Hint));
        else
        {
            string name = of.Rotation == 0 ? of.Macro.Name : $"{of.Macro.Name} under rotation {SolveMacroWords.Number(of.Rotation)}", made = string.Join(" · ", new[] { Shelf.Maker(of.Macro), SolveHistory.Counted(of.Turns, "turn") }.OfType<string>());
            rows.Add(new PageText(name, Type: TextRole.Label)); rows.Add(new PageText(made, PartCell.Dim, TextRole.Hint));
            if (of.Macro.Record == desk.Sockets.Macro?.Record && desk.Sockets.Parameters is { Length: > 0 } sockets) rows.Add(new PageText("Sockets: " + sockets, PartCell.Dim, TextRole.Hint));
            rows.Add(PagePresses.Of(new PagePress("SourceWrite", "Open in Write", "Open this script as a new text in Write; the macro stays as it is", _ => Write(), source.Text == null ? source.Note : null)));
            if (source.Text == null && source.Note is { } note) rows.Add(new PageText(note, note == MacroSource.Reads ? PartCell.Pending : PartCell.Warning, TextRole.Hint));
        }
        if (why != null) rows.Add(new PageText(why, PartCell.Warning, TextRole.Hint));
        head.Show(rows, fresh); text.Show(source.Text); scroll.Visible = source.Text != null;
    }

    private void Write() { var (name, words, not) = desk.Source.Open(); why = not ?? window.Write(name!, words!); Mark(); }
}

// Lines of code that are only read. A macro's word can be one line of eight thousand turns, so only the letters in sight are drawn.
internal sealed partial class SourceLines : Control
{
    private readonly Func<TokenSet> tokens; private readonly ScrollContainer scroll; private string? whole; private string[] lines = []; private SourceSpot? live; private (Font Font, int Size) face; private float letter = 1, high = 1;
    public SourceLines(Func<TokenSet> tokens, ScrollContainer scroll)
    {
        (this.tokens, this.scroll, Name, MouseFilter) = (tokens, scroll, "SourceLines", MouseFilterEnum.Pass);
        scroll.GetVScrollBar().ValueChanged += _ => QueueRedraw(); scroll.GetHScrollBar().ValueChanged += _ => QueueRedraw(); scroll.Resized += QueueRedraw;
    }
    private const float Margin = 10;

    public void Show(string? text)
    {
        if (!PartStyles.Stands) return;
        face = PartDress.Face(Parts.Source, TextRole.Code, tokens()); letter = Math.Max(1, face.Font.GetStringSize("0000000000", HorizontalAlignment.Left, -1, face.Size).X / 10); high = face.Font.GetHeight(face.Size) + 2;
        if (text != whole) { whole = text; lines = text == null ? [] : text.Replace("\r", "").TrimEnd('\n').Split('\n'); live = null; (scroll.ScrollHorizontal, scroll.ScrollVertical) = (0, 0); }
        CustomMinimumSize = new Vector2(Margin + 4 + letter * lines.Select(line => line.Length).DefaultIfEmpty().Max(), high * lines.Length); QueueRedraw();
    }

    // The turn that the slider made last: its line has a mark and its letters a line below them, and they are brought in sight.
    public SourceSpot? Live
    {
        get => live;
        set
        {
            if (live == value) return;
            live = value; QueueRedraw(); if (value is not { } at) return;
            float x = Margin + at.From * letter, wide = at.Length * letter, y = at.Line * high;
            if (x < scroll.ScrollHorizontal || x + wide > scroll.ScrollHorizontal + scroll.Size.X) scroll.ScrollHorizontal = (int)Math.Max(0, x - scroll.Size.X / 3);
            if (y < scroll.ScrollVertical || y + high > scroll.ScrollVertical + scroll.Size.Y) scroll.ScrollVertical = (int)Math.Max(0, y - scroll.Size.Y / 3);
        }
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands || lines.Length == 0) return;
        int first = Math.Max(0, (int)(scroll.ScrollVertical / high)), last = Math.Min(lines.Length, first + (int)(scroll.Size.Y / high) + 2), from = Math.Max(0, (int)((scroll.ScrollHorizontal - Margin) / letter)), room = (int)(scroll.Size.X / letter) + 2;
        Color ink = PartDress.Ink(Parts.Source, "ink.primary"), dim = PartDress.Ink(Parts.Source, "word.comment"), accent = PartDress.Ink(Parts.Source, "accent.line");
        for (int i = first; i < last; i++)
        {
            // A number that begins or ends out of sight is not shown in part.
            string line = lines[i]; int at0 = from; while (at0 > 0 && at0 < line.Length && char.IsAsciiDigit(line[at0]) && (char.IsAsciiDigit(line[at0 - 1]) || line[at0 - 1] == '-')) at0++;
            float x = Margin + at0 * letter; if (at0 < line.Length) DrawString(face.Font, new Vector2(x, i * high + 1 + face.Font.GetAscent(face.Size)), NumberKeeper.Words(this, face.Font, face.Size, line.Substring(at0, Math.Min(2 * room, line.Length - at0)), x, scroll.ScrollHorizontal + scroll.Size.X - x), HorizontalAlignment.Left, -1, face.Size, line.TrimStart().StartsWith('#') ? dim : ink);
            if (live is not { } at || at.Line != i) continue;
            DrawRect(new Rect2(scroll.ScrollHorizontal + 1, i * high, 3, high), accent); DrawRect(new Rect2(Margin + at.From * letter, (i + 1) * high - 2, at.Length * letter, 2), accent);
        }
    }
}
