using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 P7 (ADR-D01.79, Q8.1, Q8.4): the part `box`, the files of a solve on five shelves. FileBox has the rules, and every act goes through it; here
// stand the list, the field that searches the names, and the menu of a file.
public sealed partial class FileBoxPanel : VBoxContainer, IPartControl
{
    private static readonly string[] Own = ["Space", "Alt+Left", "Alt+Right", "Delete", "Insert", "F2", "Slash", "Escape"];
    private readonly FileBox box; private readonly Func<TokenSet> tokens; private readonly PartLines lines; private readonly BoxMenu menu;
    private readonly HBoxContainer head = new() { Name = "BoxHead" };
    private readonly PageField find = new("BoxFind", "", "name of a file", "Show the files that have this in their name (Esc empties it, then leaves)", 128) { Visible = false };
    private bool on, due = true;

    public FileBoxPanel(FileBox box, Func<TokenSet> tokens)
    {
        (this.box, this.tokens, Name, SizeFlagsVertical, SizeFlagsHorizontal) = (box, tokens, "FileBox", SizeFlags.ExpandFill, SizeFlags.ExpandFill);
        AddChild(head); AddChild(find);
        lines = new PartLines(Parts.Box, "Box", tokens, Keeps) { Drags = row => row.Of is BoxEntry { Picture: null, File: not null } }; AddChild(lines.Scroll); AddChild(menu = new BoxMenu(this));
        lines.Pressed += (row, act) => { if (act == FileBox.PinAct) box.Pin(row.Key, By); else if (act == FileBox.OpenAct) box.Open(row.Key, By); };
        lines.Laid += (row, to) => { if (box.ShelfAt(to.Key) is { } shelf) box.Move(row.Key, shelf, UserEvent.Click("box drag")); };
        lines.Menu += (row, at) => menu.Open(row, at); lines.Key += Keyed;
        PlainField.Search(find.Field); find.Field.TextChanged += text => box.Search = text;
        find.Entered += _ => lines.GrabFocus(); find.Left += () => { if (find.Text.Length > 0) { find.Text = ""; box.Search = ""; } else Shut(); };
        box.Told += Tell; PartStyles.Changed += Dress; Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { box.Told -= Tell; PartStyles.Changed -= Dress; } }

    private static UserEvent By => UserEvent.Click("box");
    public Control Body => this;
    public string Id => Parts.Box;
    public string Title => "Files";
    public bool Filled => true;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => true;
    public event Action? Changed { add { } remove { } }
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { on = now; if (!on) return; box.Shown(); if (due) Refresh(); }

    public bool On => on;
    public PartLines Lines => lines;
    // Escape is the list's only while it has something to leave.
    private bool Keeps(string key) => key == "Escape" ? box.Asks != null || find.Visible : Own.Contains(key);

    private void Tell() { due = true; if (on && IsInstanceValid(this)) Refresh(); }
    private string? opened;
    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        due = false;
        // Another solve: its box begins without the search of the earlier one.
        if (find.Visible && box.Search.Length == 0 && find.Text.Length > 0) { find.Text = ""; find.Visible = false; }
        string? held = lines.Chosen; lines.Show(box.Rows(), opened != box.Of); opened = box.Of;
        // A file that got a shelf, a pin or a name keeps the keys, wherever its row stands now.
        if (held != null && lines.Chosen != held) lines.Choose(held);
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); AddThemeConstantOverride("separation", PartStyles.Stands ? PartStyles.Now.Of(Parts.Box).Gap : t.Px("space.1")); SessionWidgets.Clear(head);
        Button Made(string name, string icon, string word, string tip, Action press)
        {
            var button = new OwnedButton(name, "", tip); ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { t.ButtonNames.Use(icon); press(); }; head.AddChild(button); return button;
        }
        Made("BoxNew", "command.bar", "New", "A new file of the shelf in hand: a script on Tools, a notebook elsewhere (Insert)", () => box.New(lines.Chosen, By));
        Made("BoxSearch", "search", "Find", "Find a file by its name (/)", Search);
        Tell();
    }

    public void Search() { find.Visible = true; Callable.From(() => { if (IsInstanceValid(this) && find.Field.IsVisibleInTree()) { find.Field.GrabFocus(); find.Field.Edit(); } }).CallDeferred(); }
    private void Shut() { find.Visible = false; if (IsVisibleInTree()) lines.GrabFocus(); }

    private void Keyed(string key)
    {
        UserEvent by = UserEvent.Key(key);
        switch (key)
        {
            case "Space": box.Pin(lines.Chosen, by); break;
            case "Alt+Left": box.Move(lines.Chosen, -1, by); break;
            case "Alt+Right": box.Move(lines.Chosen, 1, by); break;
            case "Delete": box.Ask(lines.Chosen); break;
            case "Insert": box.New(lines.Chosen, by); break;
            case "F2": box.SaveAs(lines.Chosen, by); break;
            case "Slash": Search(); break;
            case "Escape": if (!box.Leave()) { find.Text = ""; box.Search = ""; Shut(); } break;
        }
    }

    // The menu of one file. What cannot be done with it stands there dimmed, with its reason.
    private sealed partial class BoxMenu : PopupMenu
    {
        private readonly FileBoxPanel of; private readonly List<Action> acts = new();
        public BoxMenu(FileBoxPanel of) { this.of = of; Name = "BoxMenu"; IndexPressed += index => { if (index >= 0 && index < acts.Count) acts[(int)index](); }; }

        public void Open(PartLine row, Vector2 at)
        {
            Clear(); acts.Clear(); string key = row.Key; FileBox box = of.box;
            void Add(string word, Action act, string? why = null) { AddItem(word); acts.Add(act); int i = ItemCount - 1; SetItemDisabled(i, why != null); if (why != null) SetItemTooltip(i, RowGate.Prefix + why); }
            if (row.Of is BoxEntry one)
            {
                Add(one.Picture != null ? "Go to its cell   Enter" : "Open   Enter", () => box.Open(key, By));
                if (one.Picture == null)
                {
                    string? named = one.File == null ? FileBox.SaveFirst : null;
                    Add(one.Pinned ? "Take the pin out   Space" : "Keep as a tab   Space", () => box.Pin(key, By), named);
                    foreach (var (shelf, name) in FileBox.Shelves.Where(shelf => shelf.Id != FileBox.Pictures && shelf.Id != one.Shelf)) Add("To " + name, () => box.Move(key, shelf, By), named);
                    Add("Save as\u2026   F2", () => box.SaveAs(key, By), one.Kind == null ? FileBox.UnknownKind : null);
                    Add(FileBox.TakeOutWord + "   Delete", () => box.Ask(key), one.InBox ? null : one.File == null ? FileBox.SaveFirst : FileBox.NotInBox);
                }
            }
            Add("New " + (box.ShelfAt(key) == FileBox.Tools ? "script" : "notebook") + "   Insert", () => box.New(key, By));
            if (box.ShelfAt(key) != FileBox.Tools) Add("New note", () => box.Note(By));
            Position = new Vector2I((int)at.X, (int)at.Y); ResetSize(); Popup();
        }
    }
}
