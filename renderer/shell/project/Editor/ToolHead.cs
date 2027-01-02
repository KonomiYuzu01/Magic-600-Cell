using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>K2 P7.45: a tool of the solver's own over the script panel that draws for it: its module's name, its commands with their keys, its inputs and what
/// each command left last. It is hidden until the solver opens a tool by its name. Everything that it runs goes by the editor's own way.</summary>
internal sealed partial class ToolHead : VBoxContainer
{
    private readonly OwnTools _tools;
    private readonly Func<string, string?> _key;
    private readonly Action<string> _runs;
    private readonly Label _name = ChromeWidgets.Text("", "SheetTitle", true);
    private readonly HFlowContainer _commands = new();
    private readonly VBoxContainer _last = new();

    public ToolHead(OwnTools tools, ScriptControlsPanel inputs, Func<string, string?> key, Action<string> runs, Action<string> opens)
    {
        (_tools, _key, _runs, Name, Visible) = (tools, key, runs, "ToolHead", false);
        var head = new HBoxContainer();
        head.AddChild(_name);
        Button Press(string word, string tip, Action does)
        {
            var button = ChromeWidgets.Tool(word, tip);
            button.FocusMode = FocusModeEnum.All;
            button.Pressed += does;
            return button;
        }
        head.AddChild(Press("Script", "Opens the script of this tool", () => { if (_tools.Chosen is { } module) opens(module); }));
        head.AddChild(Press("Close", "Puts the tool away. It stays active.", () => _tools.Choose(null)));
        AddChild(head);
        AddChild(_commands);
        AddChild(inputs);
        AddChild(_last);
        AddChild(new HSeparator());
        _tools.Changed += Tell;
    }

    public override void _Notification(int what)
    {
        if (what == NotificationPredelete) _tools.Changed -= Tell;
    }

    public void Tell()
    {
        Visible = _tools.Chosen != null;
        if (_tools.Chosen is not { } module) return;
        _name.Text = module;
        foreach (var child in _commands.GetChildren().Concat(_last.GetChildren())) { child.GetParent().RemoveChild(child); child.QueueFree(); }
        foreach (var (entry, row) in _tools.Commands(module))
        {
            var run = ChromeWidgets.Tool(_key(row) is { Length: > 0 } key ? $"{entry}   {key}" : entry, $"Runs {entry}");
            run.FocusMode = FocusModeEnum.All;
            run.Pressed += () => _runs(row);
            _commands.AddChild(run);
            if (_tools.Last(row) is { } words) _last.AddChild(ChromeWidgets.Text(_tools.Commands(module).Count > 1 ? $"{entry}: {words}" : words, "", true));
        }
    }
}
