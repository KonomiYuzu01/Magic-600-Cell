using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>
/// The controls of the shown script above its text (K2, the owner's pick Q9.3 a): an orbit is a row of buttons, a number a box with a smaller
/// and a larger one, and a piece, a place, a cell and a cap have a box and take a click on the puzzle. Under them stand the values that the
/// solver keeps under a name. What they show and when a turn runs the script is <see cref="ScriptInputs"/>; nothing here runs one. A command
/// keeps its controls while it is there, so that what is typed in one stays while another script is shown.
/// </summary>
internal sealed partial class ScriptControlsPanel : ScrollContainer
{
    /// <summary>The height that it always has when there are controls, and the share of its place that it takes at most.</summary>
    private const float Least = 56, Share = .45f;
    private readonly VBoxContainer _blocks = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly Dictionary<string, CommandControls> _of = new(StringComparer.Ordinal);
    private readonly ScriptInputs _inputs;
    private readonly SolveScripts _kept;

    public ScriptControlsPanel(ScriptInputs inputs, SolveScripts kept)
    {
        (_inputs, _kept) = (inputs, kept);
        (Name, Visible, FollowFocus, HorizontalScrollMode) = ("ScriptControls", false, true, ScrollMode.Disabled);
        AddChild(_blocks);
        _blocks.MinimumSizeChanged += () => Callable.From(Fit).CallDeferred();
        Resized += () => Callable.From(Fit).CallDeferred();
    }

    /// <summary>Why no control takes a turn now, or null.</summary>
    public required Func<string?> Held { get; init; }
    public required Action<string> Says { get; init; }
    /// <summary>The next click on the puzzle is for this control, or for none any more. Why not, or null.</summary>
    public required Func<string, int, string?> Picks { get; init; }
    public required Action Leaves { get; init; }
    /// <summary>The script's key was pressed in a box, whose number is taken.</summary>
    public required Action KeyRuns { get; init; }
    /// <summary>The kept values changed: the controls are to be shown again.</summary>
    public required Action Changed { get; init; }

    /// <summary>Shows the controls of the commands for which <paramref name="here"/> holds. waits: the parameter that the next click fills.</summary>
    public void Show(IReadOnlyList<ScriptControls> commands, Func<string, bool> here, (string Row, string Name)? waits)
    {
        foreach (var gone in _of.Keys.Except(commands.Select(command => command.Asks)).ToArray())
        {
            _of.Remove(gone, out var block);
            _blocks.RemoveChild(block);
            block!.QueueFree();
        }
        var shown = commands.Count(command => here(command.Row));
        for (var at = 0; at < commands.Count; at++)
        {
            var command = commands[at];
            if (!_of.TryGetValue(command.Asks, out var block))
            {
                _blocks.AddChild(block = _of[command.Asks] = new CommandControls(this, command));
            }
            _blocks.MoveChild(block, at);
            block.Visible = here(command.Row);
            block.Show(command, shown > 1, waits is { } wait && wait.Row == command.Row ? wait.Name : null, _kept.Sets(command));
        }
        Visible = shown > 0;
    }

    // As high as its controls, as long as the text keeps its place; past that it scrolls.
    private void Fit()
    {
        if (!IsInstanceValid(this) || GetParent() is not Control place)
        {
            return;
        }
        var height = Math.Min(_blocks.GetCombinedMinimumSize().Y, Math.Max(Least, place.Size.Y * Share));
        if (Math.Abs(height - CustomMinimumSize.Y) >= 1)
        {
            CustomMinimumSize = new Vector2(0, height);
        }
    }

    // A press takes its turn, or the panel says why not and the control shows what holds.
    private bool Turn(Action turns)
    {
        if (Held() is { } why)
        {
            Says(why);
            Changed();
            return false;
        }
        turns();
        return true;
    }

    private static HFlowContainer Row(params Control[] controls)
    {
        var row = new HFlowContainer();
        foreach (var control in controls)
        {
            row.AddChild(control);
        }
        return row;
    }

    // A parameter's or a command's name. A long one ends with "…" and leaves the row its place.
    private static Label Named(string text)
    {
        var label = ChromeWidgets.Text(text, "MicroLabel", text.Length > 20);
        (label.CustomMinimumSize, label.SizeFlagsHorizontal) = (new Vector2(text.Length > 20 ? 140 : 0, 0), SizeFlags.Fill);
        return label;
    }

    /// <summary>The controls of one command.</summary>
    private sealed partial class CommandControls : VBoxContainer
    {
        private readonly ScriptControlsPanel _panel;
        private readonly Label _name, _line;
        private readonly Entry[] _entries;
        private readonly HFlowContainer _sets = new();
        private readonly PlainField _typed;
        private readonly OwnedButton _remove;
        private ScriptControls _command;
        private IReadOnlyList<InputSet> _kept = Array.Empty<InputSet>();

        public CommandControls(ScriptControlsPanel panel, ScriptControls command)
        {
            (_panel, _command, Name) = (panel, command, "Controls_" + command.Row.Replace('.', '_'));
            AddChild(_name = Named(OwnView.Name(command.Row)));
            _name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            _entries = command.Inputs.Select((input, at) => input.Kind == "orbit" ? (Entry)new Orbits(input, value => Set(at, value)) : new Box(input, value => Set(at, value), _panel.Says, on => Pick(at, on), () => _panel.KeyRuns())).ToArray();
            foreach (var entry in _entries)
            {
                AddChild(entry);
            }
            // K2 A-03: the name and its two buttons stay where they are, and what is kept grows after them.
            _typed = new PlainField
            {
                OwnWords = true, Name = "SetName", PlaceholderText = "Name these values", TooltipText = "A name for the values that the controls show", CustomMinimumSize = new Vector2(120, 0),
                SizeFlagsHorizontal = SizeFlags.ExpandFill,
            };
            _typed.TextSubmitted += _ => Keep();
            var keep = new OwnedButton("KeepSet", "Keep", "Keeps these values under the name, for this solve");
            keep.Pressed += Keep;
            _remove = new OwnedButton("RemoveSet", "Remove", "Removes the kept values that the controls show now. The controls stay as they are.");
            _remove.Pressed += Remove;
            var names = Row(_typed, keep, _remove);
            names.Visible = command.Inputs.Count > 0;
            AddChild(names);
            AddChild(_sets);
            _line = ChromeWidgets.Text(string.Empty, "MicroLabel");
            _line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            AddChild(_line);
        }

        public void Show(ScriptControls command, bool named, string? waits, IReadOnlyList<InputSet> kept)
        {
            _command = command;
            _name.Visible = named;
            for (var at = 0; at < _entries.Length; at++)
            {
                _entries[at].Show(command.Inputs[at], command.Inputs[at].Name == waits);
            }
            (_line.Text, _line.Visible) = (command.Line ?? string.Empty, command.Line != null);
            if (!kept.Select(set => set.Name).SequenceEqual(_kept.Select(set => set.Name)))
            {
                foreach (var gone in _sets.GetChildren())
                {
                    _sets.RemoveChild(gone);
                    gone.QueueFree();
                }
                foreach (var set in kept)
                {
                    var button = new OwnedButton("Set", set.Name, "Sets the controls to these values", true);
                    var name = set.Name;
                    button.Pressed += () => Take(name);
                    _sets.AddChild(button);
                }
            }
            _kept = kept;
            var now = Now;
            for (var at = 0; at < kept.Count; at++)
            {
                ((Button)_sets.GetChild(at)).SetPressedNoSignal(kept[at] == now);
            }
            _remove.Disabled = now == null;
        }

        // The kept values that the controls show, or null.
        private InputSet? Now => _kept.FirstOrDefault(set => set.Values.Select(value => (long?)value).SequenceEqual(_command.Values));

        private bool Set(int at, long value) => _panel.Turn(() => _panel._inputs.Turn(_command.Row, at, value));

        private void Pick(int at, bool on) => _panel.Turn(() =>
        {
            _entries[at].Lets();
            if (!on)
            {
                _panel.Leaves();
            }
            else if (_panel.Picks(_command.Row, at) is { } why)
            {
                _panel.Says(why);
                _panel.Changed();
            }
        });

        private void Take(string name) => _panel.Turn(() =>
        {
            if (_kept.FirstOrDefault(set => set.Name == name) is { } set)
            {
                foreach (var entry in _entries)
                {
                    entry.Lets();
                }
                _panel._inputs.Turn(_command.Row, set.Values.Select(value => (long?)value).ToArray());
            }
        });

        private void Keep()
        {
            var name = _typed.Text.Trim();
            var had = _kept.Any(set => set.Name == name);
            // A number that is still in its box is one of these values, or the panel said why it is none.
            if (!_entries.All(entry => entry.Take()))
            {
                return;
            }
            var (holds, why) = _panel._kept.Keep(_panel._inputs.Commands.FirstOrDefault(one => one.Asks == _command.Asks) ?? _command, name);
            if (!holds)
            {
                _panel.Says(why!);
                return;
            }
            _typed.Clear();
            _panel.Says((had ? $"{name} has these values now" : $"kept as {name}") + (why == null ? string.Empty : $", but not after a restart: {why}"));
            _panel.Changed();
        }

        private void Remove()
        {
            if (Now is not { } set)
            {
                return;
            }
            _panel.Says($"{set.Name} is removed" + (_panel._kept.Remove(_command, set.Name) is { } why ? $", but it is there again after a restart: {why}" : string.Empty));
            _panel.Changed();
        }
    }

    /// <summary>The control of one parameter.</summary>
    private abstract partial class Entry : VBoxContainer
    {
        /// <summary>waits: whether the next click on the puzzle is for it.</summary>
        public abstract void Show(ScriptInput input, bool waits);

        /// <summary>What is typed and was not taken yet counts now. False: it does not, and the panel said why.</summary>
        public virtual bool Take() => true;

        /// <summary>Another press of the solver's gives the value: what is typed and was not taken is out of date.</summary>
        public virtual void Lets()
        {
        }
    }

    /// <summary>An orbit: one of 35 buttons. Tab comes to one of them and leaves the row, and the arrows walk in it, as in the filter's.</summary>
    private sealed partial class Orbits : Entry
    {
        private readonly OwnedButton[] _orbits;
        private int _at;

        public Orbits(ScriptInput input, Func<long, bool> sets)
        {
            AddChild(Named(input.Name));
            var row = new HFlowContainer { Name = "Orbits" };
            AddChild(row);
            _orbits = Enumerable.Range((int)input.Least!, (int)(input.Most! - input.Least!) + 1).Select(orbit =>
            {
                var button = new OwnedButton("Orbit" + orbit, OrbitAtlas.Name(orbit), "Gives the script this orbit (arrows: the next one)", true) { FocusMode = FocusModeEnum.Click };
                button.Pressed += () => sets(orbit);
                button.GuiInput += Walk;
                row.AddChild(button);
                return button;
            }).ToArray();
            Stand(0);
        }

        public override void Show(ScriptInput input, bool waits)
        {
            for (var at = 0; at < _orbits.Length; at++)
            {
                _orbits[at].SetPressedNoSignal(at + input.Least == input.Value);
            }
            if (input.Value is { } value && !_orbits.Any(orbit => orbit.HasFocus()))
            {
                Stand((int)(value - input.Least!));
            }
        }

        private void Stand(int at)
        {
            _orbits[_at].FocusMode = FocusModeEnum.Click;
            _orbits[_at = at].FocusMode = FocusModeEnum.All;
        }

        private void Walk(InputEvent input)
        {
            if (input is not InputEventKey { Pressed: true } key)
            {
                return;
            }
            var from = Array.FindIndex(_orbits, orbit => orbit.HasFocus());
            var to = key.Keycode switch { Key.Left => from - 1, Key.Right => from + 1, Key.Up => Beside(from, -1), Key.Down => Beside(from, 1), _ => -2 };
            if (from < 0 || to == -2)
            {
                return;
            }
            AcceptEvent();
            if (to >= 0 && to < _orbits.Length)
            {
                Stand(to);
                _orbits[to].GrabFocus();
            }
        }

        // The nearest button of the line above or below, as wide as the panel is now.
        private int Beside(int from, int way)
        {
            if (from < 0)
            {
                return -2;
            }
            var own = _orbits[from].Position;
            return Enumerable.Range(0, _orbits.Length).Where(one => Math.Sign(_orbits[one].Position.Y - own.Y) == way)
                .OrderBy(one => Math.Abs(_orbits[one].Position.Y - own.Y)).ThenBy(one => Math.Abs(_orbits[one].Position.X - own.X)).DefaultIfEmpty(from).First();
        }
    }

    /// <summary>A number in a box, with a smaller and a larger one beside it, or with the click on the puzzle that gives it.</summary>
    private sealed partial class Box : Entry
    {
        private readonly PlainField _field;
        private readonly TypedBox _typed = new();
        private readonly Label _called = ChromeWidgets.Text(string.Empty, "MicroLabel");
        private readonly OwnedButton? _less, _more, _click;
        private readonly Func<long, bool> _sets;
        private readonly Action<string> _says;
        private ScriptInput _input;
        // The field is on its way out of the tree, where it loses its focus too.
        private bool _leaves;

        public Box(ScriptInput input, Func<long, bool> sets, Action<string> says, Action<bool> picks, Action runs)
        {
            (_input, _sets, _says) = (input, sets, says);
            _field = new PlainField { Name = "Value", CustomMinimumSize = new Vector2(88, 0), TooltipText = "Type a number and press Enter" };
            _field.TextSubmitted += _ => Take();
            _field.TextChanged += _ => Tells();
            // The field has the keyboard, so the script's key comes to it and not to the session.
            _field.GuiInput += input =>
            {
                if (input is InputEventKey { Pressed: true } key && KeyChord.Code(key.PhysicalKeycode) is { } code && KeyChord.Chord(key, code) == EditorPanel.Key)
                {
                    _field.AcceptEvent();
                    if (!key.Echo && Take())
                    {
                        runs();
                    }
                }
            };
            // The words have their room in the row all the time, so that nothing moves under a pointer that leaves the box.
            _called.ThemeChanged += () => _called.CustomMinimumSize = new Vector2(Mathf.Ceil(_called.GetThemeFont("font")
                .GetStringSize(TypedBox.NotSet, HorizontalAlignment.Left, -1, _called.GetThemeFontSize("font_size")).X), 0);
            _field.TreeEntered += () => _leaves = false;
            _field.TreeExiting += () => _leaves = true;
            _field.FocusExited += () =>
            {
                if (!_leaves)
                {
                    Callable.From(Left).CallDeferred();
                }
            };
            var row = Row(Named(input.Name), _field);
            if (input.Clicked)
            {
                _click = new OwnedButton("ClickIt", "Click it", $"The next click on the puzzle gives the {input.Kind}", true);
                _click.Pressed += () => picks(_click.ButtonPressed);
                row.AddChild(_click);
            }
            else
            {
                _less = Step("Less", "−", "One less", -1);
                _more = Step("More", "+", "One more", 1);
                row.AddChild(_less);
                row.AddChild(_more);
            }
            row.AddChild(_called);
            AddChild(row);
        }

        private OwnedButton Step(string name, string text, string help, int by)
        {
            var button = new OwnedButton(name, text, help);
            button.Pressed += () =>
            {
                Take();
                Lets();
                Gives(_input.Value + by ?? _input.Least ?? 0);
            };
            return button;
        }

        // The next press counts from here, also before a frame has shown it.
        private bool Gives(long value)
        {
            var gives = _sets(value);
            _input = gives ? _input with { Value = value } : _input;
            return gives;
        }

        private void Tells() => _called.Text = _typed.Beside(_field.Text, _input.Called);

        // The solver went on: to another control, which has the focus only after the field has told, or to the puzzle, whose press takes it from all.
        // Where a frame hides the field or builds its place anew, nobody left it: half a number stays there, and no script runs on it.
        private void Left()
        {
            if (IsInstanceValid(this) && _field.IsVisibleInTree() && GetViewport().GuiGetFocusOwner() != _field)
            {
                Take();
            }
        }

        // What is typed is taken with Enter and when the solver leaves the field. What is no value stays in it, and the panel says why.
        public override bool Take()
        {
            if (!_typed.Typed(_field.Text))
            {
                return true;
            }
            var (value, why) = _input.Read(_field.Text);
            if (value is not { } number)
            {
                _says(why!);
                return false;
            }
            var typed = _field.Text;
            var gives = Gives(number);
            if (gives)
            {
                _typed.Took(typed);
                Tells();
            }
            return gives;
        }

        public override void Lets()
        {
            _typed.Took(_field.Text);
            Tells();
        }

        public override void Show(ScriptInput input, bool waits)
        {
            _input = input;
            if (_typed.Put(input.Shown, _field.Text) is { } text)
            {
                _field.Text = text;
            }
            Tells();
            _click?.SetPressedNoSignal(waits);
            if (_less != null)
            {
                _less.Disabled = input.Value <= input.Least;
                _more!.Disabled = input.Value >= input.Most;
            }
        }
    }
}
