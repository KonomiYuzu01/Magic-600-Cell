using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6, P6.11 to P6.13 (ADR-D01.69): the sockets of the chosen macro, a page below the tiles. Each is one field that shows what stands in it: the
// place of its role until the solver types another one, drags one there, or presses Enter in it for the chosen piece. Sockets and MacroDesk have the rules.
internal sealed class SocketsPage
{
    public const string None = "This macro has no sockets. A socket is a place that you fill before a preview, such as the Target, or a value of your own.";
    private static readonly (SocketKind Of, string Tip)[] Roles =
    {
        (SocketKind.Target, "The place of the Target that you set"), (SocketKind.BufferA, "The place of Buffer A"), (SocketKind.BufferB, "The place of Buffer B"), (SocketKind.Frame, "The frame at the Target; nothing gives one yet"),
    };
    private readonly MacroDesk desk; private readonly Action mark;
    private readonly Dictionary<string, SocketField> fields = new(StringComparer.Ordinal); private readonly PageField named; private bool adding;

    public SocketsPage(MacroDesk desk, Action mark)
    {
        (this.desk, this.mark) = (desk, mark);
        named = new("SocketValueName", "", "name of a value", "The name of a value: a letter, then letters, digits and _. Press its type to add it", SocketForm.NameLength); named.Left += () => { adding = false; mark(); }; named.Field.TextChanged += _ => mark();
    }

    public void Free() { named.QueueFreeIfFree(); foreach (SocketField one in fields.Values) one.QueueFreeIfFree(); }
    public void Forget() { adding = false; named.Text = ""; }
    public SocketField? Field(string name) => fields.GetValueOrDefault(name);

    public IReadOnlyList<PageRow> Rows()
    {
        Sockets sockets = desk.Sockets; var rows = new List<PageRow>();
        if (sockets.Macro is not { } macro) return [new PageText(SolveMacroWords.NoneChosen, PartCell.Dim, TextRole.Hint)];
        IReadOnlyList<SocketRow> all = sockets.Rows;
        foreach (string gone in fields.Keys.Where(name => all.All(row => row.Name != name)).ToArray()) { fields[gone].QueueFreeIfFree(); fields.Remove(gone); }
        if (sockets.Gone is { } lost) rows.Add(new PageText(lost, PartCell.Warning, TextRole.Hint));
        if (all.Count == 0) rows.Add(new PageText(None, PartCell.Dim, TextRole.Hint));
        foreach (SocketRow row in all)
        {
            if (!fields.TryGetValue(row.Name, out SocketField? field)) fields[row.Name] = field = new SocketField(row.Name, desk, mark);
            field.Show(row); rows.Add(new PageKeeps(field));
            if (row.Why is { } why) rows.Add(new PageText(why, PartCell.Warning, TextRole.Hint));
        }
        // What can be done with the socket that the keys are at.
        if (all.FirstOrDefault(row => row.Name == desk.Socket) is { } at)
        {
            int place = all.ToList().IndexOf(at); string what = at.Of.Words;
            rows.Add(PagePresses.Of(new PagePress("SocketPiece", "Chosen piece", $"Put the place of the piece that you chose into {what} (Enter in its field)", _ => Does(() => { desk.Sockets.Type(at.Name, null); desk.At(at.Name); return desk.Enter(); }), at.Of.Kind is SocketKind.Value or SocketKind.Frame ? at.Of.Kind == SocketKind.Value ? "a value is typed" : "no frame is given yet" : null),
                at.ByRole || at.Script == null ? null : new PagePress("SocketEmpty", at.Of.Kind == SocketKind.Value ? "Empty" : "As set", at.Of.Kind == SocketKind.Value ? $"Take the value out of {what}" : $"{what} as it is set in the solve", _ => Does(() => { desk.Sockets.Type(at.Name, ""); desk.At(at.Name); return desk.Enter(); })),
                new PagePress("SocketUp", "Up", "One place up in the list (Ctrl+Up)", by => Does(() => desk.Reorder(at.Name, -1, by)), place == 0 ? "it is the first" : null),
                new PagePress("SocketDown", "Down", "One place down in the list (Ctrl+Down)", by => Does(() => desk.Reorder(at.Name, 1, by)), place == all.Count - 1 ? "it is the last" : null),
                new PagePress("SocketAway", "Take away", $"The macro has no socket {what} any more (Ctrl+Delete); Back brings it again", by => Does(() => desk.Remove(at.Name, by)))));
        }
        if (all.Count > 0)
        {
            bool shown = desk.Copies.Shown != null;
            rows.Add(PagePresses.Of(new PagePress("SocketsPreview", shown ? "Preview this copy" : "Preview", shown ? "Preview the turned copy that is shown (Enter)" : "Look for the turned copies that move all of these places, and preview one; nothing is committed", by => Does(() => desk.Preview(by))),
                shown ? new PagePress("CopyBefore", "Before", "The copy before it, by its rotation (PgUp)", _ => { desk.Wheel(-1); mark(); }) : null, shown ? new PagePress("CopyNext", "Next", "The next copy, by its rotation (PgDn)", _ => { desk.Wheel(1); mark(); }) : null,
                desk.Copies.Macro != null ? new PagePress("CopiesAway", "Put away", "Preview nothing (Esc)", _ => { desk.Away(); mark(); }) : null));
            if (desk.Copies.Line is { Length: > 0 } line) rows.Add(new PageText(line, desk.Copies.Waits ? PartCell.Pending : PartCell.Plain, TextRole.Hint));
            rows.Add(new PageText($"{macro.Name}({sockets.Parameters})", PartCell.Dim, TextRole.Hint, "The sockets as the parameters of this macro"));
            if (sockets.Check is { } check) rows.Add(new PageText(check, PartCell.Dim, TextRole.Hint));
        }
        rows.Add(PagePresses.Of(new PagePress("SocketAdd", "Add a socket", "A place or a value that you fill before a preview", _ => { adding = !adding; mark(); }, all.Count >= SocketForm.Most ? RowWords.Plain(Sockets.Full) : null, adding)));
        if (adding)
        {
            if (sockets.Free is { Count: > 0 } free) rows.Add(new PagePresses([.. Roles.Where(one => free.Contains(one.Of)).Select(one => new PagePress("SocketRole" + one.Of, SocketForm.Role(one.Of).Words, one.Tip, by => Does(() => desk.Add(one.Of, by))))]));
            rows.Add(new PageKeeps(named));
            rows.Add(new PagePresses([.. Enum.GetValues<SocketType>().Select(type => new PagePress("SocketType" + type, type.ToString(), $"Add a value of this type. {SocketValue.Takes(type)}", by => { if (Does(() => desk.Add(named.Text, type, by)) == null) named.Text = ""; }, named.Text.Trim().Length == 0 ? "type the name of the value first" : null))]));
        }
        return rows;
    }

    private string? Does(Func<string?> act) { string? why = act(); mark(); return why; }
}

// One socket: its name in the colour of its role, and the field. What stands there is its text, until the solver types.
internal sealed partial class SocketField : HBoxContainer
{
    private readonly string socket; private readonly MacroDesk desk; private readonly Action mark; private readonly Label name = new() { Name = "SocketName", MouseFilter = MouseFilterEnum.Pass }; private bool follows, came;
    public PlainField Field { get; }

    public SocketField(string socket, MacroDesk desk, Action mark)
    {
        (this.socket, this.desk, this.mark) = (socket, desk, mark); Name = "Socket_" + socket; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        name.SizeFlagsHorizontal = SizeFlags.ExpandFill; name.SizeFlagsStretchRatio = .6f; name.ClipText = true; name.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis; AddChild(name);
        Field = new PlainField { Name = "SocketField_" + socket, SizeFlagsHorizontal = SizeFlags.ExpandFill }; AddChild(Field);
        Field.TextChanged += text => { if (follows) return; desk.Sockets.Type(socket, text); mark(); };
        // The frame can be made anew under the typing and gives the keyboard back: what is typed then stays.
        Field.FocusEntered += () => { came = true; Callable.From(() => { if (!Typing) Field.SelectAll(); }).CallDeferred(); if (desk.Socket != socket) desk.At(socket); };
        Field.GuiInput += Keys;
        // A place or a piece that is let go here is plugged in. The field's own drop would only write its text.
        foreach (Control under in new Control[] { this, name, Field }) under.SetDragForwarding(new Callable(), Callable.From((Vector2 _, Variant data) => data.VariantType == Variant.Type.String && desk.Brings(data.AsString())), Callable.From((Vector2 _, Variant data) => { desk.Drop(socket, data.AsString()); mark(); }));
    }

    public void Show(SocketRow row)
    {
        string words = row.Of.Words; if (name.Text != words) name.Text = words;
        name.TooltipText = words + (row.Of.Kind == SocketKind.Value ? "\n" + SocketValue.Takes(row.Of.Type!.Value) : row.ByRole ? "\nas it is set in the solve" : "\nyour own place for this macro");
        name.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Shelf, row.Mark ?? "ink.primary"));
        bool empty = row.Script == null; string shown = row.Typed ?? (empty ? "" : row.Stands);
        Field.PlaceholderText = row.Of.Kind == SocketKind.Value ? row.Stands : empty ? row.Stands : ""; Field.TooltipText = $"{words}: {row.Stands}\nEnter plugs in what is typed" + (row.Of.Kind == SocketKind.Value ? "" : ", or the piece that you chose") + "; Esc takes the typing back";
        Field.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Shelf, row.Typed == null && row.ByRole ? "ink.secondary" : "ink.primary"));
        if (Field.Text == shown) return;
        follows = true; Field.Text = shown; follows = false; if (Field.HasFocus()) Field.SelectAll();
    }

    private bool Typing => desk.Sockets.Rows.FirstOrDefault(row => row.Name == socket)?.Typed != null;
    private void Keys(InputEvent e)
    {
        // What stands there goes with the first letter that is typed. The page can move under the press that brings the field in sight.
        if (e is InputEventMouseButton { Pressed: false, ButtonIndex: MouseButton.Left } && came) { came = false; if (!Typing) Callable.From(Field.SelectAll).CallDeferred(); }
        if (e is not InputEventKey { Pressed: true } key) return;
        UserEvent by = UserEvent.Key(key.Keycode.ToString());
        switch (key.Keycode)
        {
            case Key.Enter or Key.KpEnter when !key.CtrlPressed: Field.AcceptEvent(); Later(() => { desk.At(socket); if (desk.Enter() != null && Field.HasFocus()) Field.SelectAll(); }); break;
            case Key.Escape when Typing: Field.AcceptEvent(); Later(() => desk.Sockets.Type(socket, null)); break;
            case Key.Up or Key.Down when key.CtrlPressed: Field.AcceptEvent(); Later(() => desk.Reorder(socket, key.Keycode == Key.Up ? -1 : 1, by)); break;
            case Key.Delete when key.CtrlPressed: Field.AcceptEvent(); Later(() => desk.Remove(socket, by)); break;
        }
    }
    private void Later(Action act) => Callable.From(() => { act(); mark(); }).CallDeferred();
}
