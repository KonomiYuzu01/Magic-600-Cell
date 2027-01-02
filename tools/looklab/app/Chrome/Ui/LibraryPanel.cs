using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The Library dock (ADR-D01.69): one tree of the solver's records under an input box that filters in place. The
// keyboard works from the box: Up and Down move the selection, Enter adds the selected macro to the active phase
// (macro.add) and Shift+Enter previews it alone (operation.preview). A row leads with its kind's glyph and the
// effect signature in the rail's order. The panel shows the model and sends registry commands, a branch head
// included (library.branch.toggle); it never changes the draft or the tree itself.
public sealed partial class LibraryPanel : VBoxContainer
{
    public LibraryModel Library { get; }
    public LineEdit Filter { get; } = new() { Name = "LibraryFilter", PlaceholderText = "Filter", ClearButtonEnabled = true, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public VBoxContainer List { get; } = new() { Name = "LibraryRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    public event Action<string, string?>? Command;
    // The rail's order of the 35 orbits, for the signatures; without it no signature is drawn.
    public Func<IReadOnlyList<int>?>? RailOrder { get; set; }
    private readonly Func<TokenSet> tokens;

    // ADR-D03 D15 (ADR-D03.23): a host turns this on, and a set's row then begins with its set-kind glyph, the
    // placeholder instrument, and ends with the kind's word. The word stays beside the glyph until the glyph reads
    // alone at 16 px (the owner's sitting). Off, the row begins with the kind's icon, as every other row does.
    public bool SetKinds { get => setKinds; set { if (setKinds == value) return; setKinds = value; Refresh(); } }
    private bool setKinds;
    public const string SetKindWordName = "LibrarySetKindWord";

    // ADR-D03 C22 (ADR-D03.23; ADR-D01.69): a host sets this, and a block's row then shows the block's state marks
    // before its name: attained, protected and selected, each a placeholder instrument and each only while the host
    // says the block is in that state. A state changes without a signal to this panel (a piece moves, a position is
    // protected), so the rows are made again when a block's marks differ from the ones shown. Null, a block's row is
    // as every other row.
    public Func<string, BlockState>? BlockMarks { get => blockMarks; set { if (blockMarks == value) return; blockMarks = value; Refresh(); } }
    private Func<string, BlockState>? blockMarks; private string marked = "";
    private string Marked() => blockMarks is not { } states ? ""
        : string.Join(";", Library.Records.Where(record => record.Kind == LibraryKind.Block).Select(record => $"{record.Name}:{(int)states(record.Name)}"));
    public override void _Process(double delta) { if (blockMarks != null && IsVisibleInTree() && Marked() != marked) Refresh(); }

    // The block marks the rows show now: each row's record and the mark's role, in the rows' order.
    public IReadOnlyList<(string Record, string Role)> ShownBlockMarks()
    {
        var shown = new List<(string Record, string Role)>();
        foreach (Node row in List.GetChildren())
        {
            if (!row.HasMeta("library_record") || row.GetChildCount() == 0) continue;
            foreach (Node part in row.GetChild(0).GetChildren())
                if (part is InstrumentMark mark && mark.Role.StartsWith(BlockStates.Group + ".", StringComparison.Ordinal)) shown.Add((row.GetMeta("library_record").AsString(), mark.Role));
        }
        return shown;
    }

    public LibraryPanel(LibraryModel library, Func<TokenSet> tokens)
    {
        Library = library; this.tokens = tokens; Name = "LibraryPanel";
        Filter.TooltipText = "Filter the library in place. Up and Down select; Enter adds the selected macro to the active phase; Shift+Enter previews it alone. A Template binds its roles to the strip.";
        Filter.TextChanged += library.SetFilter;
        Filter.GuiInput += Key;
        AddChild(Filter);
        var scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        List.AddThemeConstantOverride("separation", 0); scroll.AddChild(List); AddChild(scroll);
        library.Changed += Refresh; Refresh();
    }

    private void Send(string command, string? argument) => Safe.Raise(Command, command, argument);

    // ADR-D03 A22 (ADR-D01.18): whether the selected record is under the pointer or the keyboard: the pointer is on
    // its row, or the keyboard is in the panel, where Enter acts on that record. The pointer's place is the
    // viewport's own hovered control, so a panel that is not laid out, or a window with no pointer, has none.
    public bool OnSelected()
    {
        if (Library.Selected is not { } name || !IsVisibleInTree()) return false;
        if (GetViewport()?.GuiGetFocusOwner() is { } owner && (owner == this || IsAncestorOf(owner))) return true;
        for (Node? at = GetViewport()?.GuiGetHoveredControl(); at != null && at != this; at = at.GetParent())
            if (at.HasMeta("library_record")) return at.GetMeta("library_record").AsString() == name && IsAncestorOf(at);
        return false;
    }

    // The filter takes the keyboard: focused and in edit mode, so typing filters at once.
    public void Focus()
    {
        if (!Filter.IsVisibleInTree()) return;
        Filter.GrabFocus(); Filter.Edit();
    }

    // Enter and Shift+Enter send the selected record's name; with none selected they send none, and the host says
    // why and changes nothing.
    public void Key(InputEvent e)
    {
        if (e is not InputEventKey { Pressed: true } key || key.CtrlPressed || key.AltPressed || key.MetaPressed) return;
        if (key.Keycode is not (Godot.Key.Up or Godot.Key.Down or Godot.Key.Enter or Godot.Key.KpEnter)) return;
        // The box tells the model of an edit one frame late (text_changed is deferred): a key that acts on the rows
        // reads the text as typed, so a name typed and entered at once finds its row.
        if (Filter.Text != Library.Filter) Library.SetFilter(Filter.Text);
        string? name = Library.Current?.Name;
        switch (key.Keycode)
        {
            case Godot.Key.Up: Library.Move(-1); break;
            case Godot.Key.Down: Library.Move(1); break;
            case Godot.Key.Enter or Godot.Key.KpEnter when key.ShiftPressed: Send("operation.preview", LibraryModel.PreviewRequest(name)); break;
            case Godot.Key.Enter or Godot.Key.KpEnter: Send("macro.add", name); break;
            default: return;
        }
        if (Filter.IsInsideTree()) Filter.AcceptEvent();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        // A filter set from elsewhere (the macro.filter command) shows in the box; the box is never written while
        // the solver is typing in it.
        if (Filter.Text != Library.Filter && !Filter.HasFocus()) Filter.Text = Library.Filter;
        marked = Marked();
        SessionWidgets.Clear(List);
        foreach ((string title, _) in LibraryModel.Branches)
        {
            int count = Library.Matching(title).Count;
            if (count == 0) continue;
            bool open = Library.IsOpen(title); string branch = title;
            Button head = SessionWidgets.Tool(open ? "fold.open" : "fold.closed", open ? "Fold this branch" : "Open this branch", t, () => Send("library.branch.toggle", branch), $"{title} {count}");
            head.Alignment = HorizontalAlignment.Left; head.SetMeta("library_branch", title); List.AddChild(head);
            if (!open) continue;
            foreach (LibraryRecord record in Library.Matching(title)) List.AddChild(Row(t, record));
        }
        if (List.GetChildCount() == 0) List.AddChild(ChromeWidgets.Text("Nothing matches.", "DimLabel"));
    }

    private Control Row(TokenSet t, LibraryRecord record)
    {
        bool selected = record.Name == Library.Selected;
        var holder = new PanelContainer { ThemeTypeVariation = selected ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, t.Px("row.height")) };
        holder.SetMeta("library_record", record.Name);
        var line = new HBoxContainer(); holder.AddChild(line);
        // D15: a set's row begins with its set-kind glyph in the place of the kind's icon.
        string? setKind = setKinds ? InstrumentRoles.SetKind(record.Kind) : null;
        if (setKind != null) line.AddChild(new InstrumentMark(setKind, LibraryModel.Word(record.Kind), tokens));
        else
        {
            Label kind = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(kind, LibraryModel.Glyph(record.Kind), t.Px("icon.small"));
            kind.TooltipText = LibraryModel.Word(record.Kind); kind.MouseFilter = MouseFilterEnum.Pass; line.AddChild(kind);
        }
        if ((record.IsMacro || record.IsTemplate) && RailOrder?.Invoke() is { } order)
        {
            EffectSignature signature = record.IsMacro ? LibraryModel.Signature(record.Word, order) : EffectSignature.Unknown(order);
            line.AddChild(new SignatureMarks(signature, t) { TooltipText = record.IsMacro ? LibraryModel.SignatureText(signature) : "Effect signature: unknown until its roles are bound to the strip." });
        }
        // C22: a block's state marks stand before its name.
        if (record.Kind == LibraryKind.Block && blockMarks is { } states)
            foreach ((BlockState state, string role, string word) in BlockStates.Marks)
                if (states(record.Name).HasFlag(state)) line.AddChild(new InstrumentMark(role, word, tokens));
        Button name = ChromeWidgets.Tool(record.Name, $"{record.Name}: {LibraryModel.Word(record.Kind)}, {record.Note}{LibraryModel.Mark}");
        name.Alignment = HorizontalAlignment.Left; name.ClipText = true; name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        // D5 (D03-E-07): a macro's row drags into the editor as its typed reference. A drag source, not an action: the
        // reference is made first, so no lambda here calls anything (A5's scan: every action sends a registry row).
        if (record.IsMacro) { string reference = SixCsService.Reference("macro", record.Name); ScriptDrag.Source(name, () => reference); }
        name.Pressed += () => Send("macro.select", record.Name); line.AddChild(name);
        if (setKind != null) { Label word = ChromeWidgets.Text(LibraryModel.Word(record.Kind), "DimLabel"); word.Name = SetKindWordName; line.AddChild(word); }
        return holder;
    }
}

// An effect signature drawn as 35 slots in the rail's order (ADR-D01.70): a full bar where the word moves the
// orbit, a tick on the base line where it was measured not to, and a short upright hair where nothing is known, so
// unknown never reads as zero. Drawn, not spelled, so no font decides its shape.
public sealed partial class SignatureMarks : Control
{
    public const float Slot = 3, Gap = 1;
    public IReadOnlyList<SignatureMark> Marks { get; }
    private readonly TokenSet tokens;

    public SignatureMarks(EffectSignature signature, TokenSet tokens)
    {
        Marks = signature.Slots.Select(s => s.Mark).ToArray();
        this.tokens = tokens; Name = "EffectSignature"; MouseFilter = MouseFilterEnum.Pass;
        CustomMinimumSize = new Vector2(Marks.Count * (Slot + Gap), tokens.Px("icon.small"));
    }

    public override void _Draw()
    {
        float h = Mathf.Max(6, Size.Y * .6f), top = (Size.Y - h) / 2;
        Color ink = tokens.C("text.dim"), off = tokens.C("text.off");
        for (int i = 0; i < Marks.Count; i++)
        {
            float x = i * (Slot + Gap);
            switch (Marks[i])
            {
                case SignatureMark.Moved: DrawRect(new Rect2(x, top, Slot, h), ink); break;
                case SignatureMark.Untouched: DrawRect(new Rect2(x, top + h - 1, Slot, 1), ink); break;
                default: DrawRect(new Rect2(x + 1, top + h / 3, 1, h / 3), off); break;
            }
        }
    }
}
