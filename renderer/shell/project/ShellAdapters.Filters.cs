using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2's package P5, the solve's own filter. The host's exports are declared in HostLibrary.Filters.cs, the rules are in
/// <see cref="SolveFilter"/>, and D02.ShellStyle draws its picture in both views.</summary>
internal interface IFiltersAdapter : IShellAdapter
{
    /// <summary>Another solve is open, or none: no picture and no number of the earlier one stays.</summary>
    void Forget();

    /// <summary>What a close of the window or a switch of the solve would lose here, by name.</summary>
    IReadOnlyList<(string Name, string Of)> Unentered { get; }

    /// <summary>The same words, for a switch that nobody was asked about (<see cref="LifecycleAdapter"/>).</summary>
    (string Text, string Name) Typed { get; }
    void Type((string Text, string Name) typed);

    /// <summary>The solver sets the working orbit, or none: the panel's choice and the row orbit.switch call this, and so does any
    /// other control that sets it. The filter's own orbits stay as they are.</summary>
    void WorkingOrbit(int? orbit);

    /// <summary>The working orbit that the host has, or null.</summary>
    int? Orbit { get; }

    /// <summary>A script asked for a preset or a saved filter: the press on its button, made for the solver, who applies what the
    /// panel then counts. <paramref name="press"/> is the solver's press that ran the script, for the record of a unit. The
    /// answer is the line that says so, or why nothing happened, and null where the press of this job was made already or where
    /// the request <paramref name="waits"/>: the window has not read the host's present state yet, and asks again in the next frame.</summary>
    string? Ask(ulong job, long press, string command, string? argument, out bool waits);

    /// <summary>Whether the host was told what is selected now: a run that begins before that reads another choice.</summary>
    bool Told { get; }
}

internal static partial class ShellAdapters
{
    public static IFiltersAdapter Filters { get; } = new FiltersAdapter();
}

/// <summary>The focus layer's panel shows the filter of the solve while it is not jumbled, and the jumbled puzzle's own editor
/// else. Each step asks the host for one number, and only another number is read further (<see cref="SolveFilter.Follow"/>).</summary>
internal sealed class FiltersAdapter : IFiltersAdapter
{
    private const string Panel = FocusLayerEditor.PanelId, Sign = "FocusLayerSign";
    private readonly SolveFilter _filter = new();
    private AdapterSeat? _seat;
    private Asked? _host;
    private D02.ShellFilter? _panel;
    private Control? _jumble;
    private readonly List<Control> _signs = new();
    private ulong _adopted;
    private long _styled = -1;
    private (string, string, string)? _signed;

    public string? Missing => null;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero)
        {
            return;
        }
        _seat = seat;
        _host = new Asked(seat);
        _panel = new D02.ShellFilter(_filter, () => seat.Frame.Tokens, act => Pressed(act, UserEvent.Click("focus layer")), WorkingOrbit,
            () => Look is { } look ? FilterRest.Said(look) : "", way => SetRest(way));
        var dock = new VBoxContainer { Name = "FocusLayerDock" };
        dock.AddChild(_panel);
        // The jumbled puzzle has an editor of its own in the same dock, which goes on as it is. It counts a sample's pieces, so
        // the solver's start has this panel alone.
        if (D02.ShellJumble.Host is { Samples: true, FilterEditor: { } jumble })
        {
            ChromeWidgets.Detach(jumble);
            dock.AddChild(jumble);
            _jumble = jumble;
            seat.Frame.SetContent(Panel, dock);
        }
        else
        {
            seat.Frame.AddDockPanel(DockSide.Right, Panel, "Focus layer", "layer.cycle", dock);
        }
        seat.Feed.Received += Received;
        seat.Frame.Recoloured += Redraw;
        seat.Frame.Rebuilt += Dress;
        ShellAdapters.Lifecycle.ModeChanged += OnModeChanged;
        D02.ShellStyle.Filtered = _filter.PictureAt;
        D02.ShellStyle.Counted = _filter.MarkedAt;
        D02.ShellStyle.CountedInk = () => seat.Frame.Tokens.Colour("lamp.active");
        if (Look is { } own)
        {
            D02.ShellStyle.LeftOut = () => own;
        }
        if (D02.ShellJumble.Host is { } keys)
        {
            keys.Rest = () => SetRest(null);
        }
        Redraw();
        Dress();
    }

    public void Detach()
    {
        _filter.Forget();
        if (_seat is { } seat)
        {
            seat.Frame.States.Say(Special.Filter, null);
            seat.Feed.Received -= Received;
            seat.Frame.Recoloured -= Redraw;
            seat.Frame.Rebuilt -= Dress;
            ShellAdapters.Lifecycle.ModeChanged -= OnModeChanged;
            (D02.ShellStyle.Filtered, D02.ShellStyle.Counted, D02.ShellStyle.CountedInk, D02.ShellStyle.LeftOut) = (null, null, null, null);
            if (D02.ShellJumble.Host is { } keys)
            {
                keys.Rest = null;
            }
        }
        _signs.Clear();
        (_seat, _host, _panel, _jumble, _adopted, _styled, _signed) = (null, null, null, null, 0, -1, null);
    }

    private void OnModeChanged(string? _, string? __) => Redraw();

    private static Appearance? Look => GodotObject.IsInstanceValid(D03.RowsA.Look) ? D03.RowsA.Look!.Look : null;

    // How the pieces outside the applied filter show, or the next way. The session hears nothing of it.
    private void SetRest(string? way)
    {
        if (Look is not { } look || !FilterRest.Set(look, way))
        {
            return;
        }
        D03.RowsSettings.Kept?.Invoke();
        D02.ShellStyle.Invalidate();
        Redraw();
        Dress();
        if (_signed == null)
        {
            _seat?.Frame.Say("Pieces outside a focus layer: " + FilterRest.Said(look));
        }
    }

    public void Forget()
    {
        _filter.Forget();
        Redraw();
    }

    public IReadOnlyList<(string Name, string Of)> Unentered => _filter.Unentered;

    public (string Text, string Name) Typed => _filter.Typed;

    public void Type((string Text, string Name) typed)
    {
        _filter.Type(typed);
        _panel?.Refresh();
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _host is not { } host)
        {
            return;
        }
        _adopted = adopted;
        if (_filter.Follow(host, adopted) || _panel?.Visible == Jumbled)
        {
            Redraw();
        }
        // The selection is told only while no key is on its way: the call would wait for it.
        if (!seat.Waits() && _filter.Select(host, Selected))
        {
            _panel?.Refresh();
        }
    }

    public void WorkingOrbit(int? orbit) => Pressed(host =>
    {
        _filter.Work(host, orbit);
        // What the host has now is what the panel says, in this frame already.
        _filter.Follow(host, _adopted);
    }, UserEvent.Click("working orbit"));

    public int? Orbit => _filter.Now?.WorkingOrbit;

    public bool Told => _filter.Told(Selected);

    private static int? Selected => D02.ShellPick.Selection is { } picked && picked.Piece < SolveFilter.PieceCount ? (int)picked.Piece : null;

    // The solver pressed something. It meets the state after the keys on their way, and a count that this state retired is not
    // the one that was pressed any more.
    // Answers why the press was not taken, or null. press: the one behind it where that is not the window's present one.
    private string? Pressed(Action<IFilterHost> act, UserEvent? asked, long? press = null)
    {
        if (_seat is not { } seat || _host is not { } host || _panel is not { } panel)
        {
            return SessionRows.NoSession;
        }
        if (seat.Prepare() is { } busy)
        {
            seat.Frame.Say(RowWords.Plain(busy) ?? busy, true);
            panel.Refresh();
            return busy;
        }
        host.By = asked;
        _filter.Follow(host, _adopted, true);
        host.Press = press ?? seat.Pressed();
        act(host);
        host.Press = 0;
        panel.Refresh();
        Redraw();
        return _filter.Problem;
    }

    private void Received(CommandReceipt receipt)
    {
        if (_filter.Received(receipt))
        {
            _panel?.Refresh();
        }
    }

    // Whether the dock shows the jumbled puzzle's own editor: its solve is open, or one of its states without a solve.
    private bool Jumbled => _jumble != null && (_filter.Now?.Jumble ?? D02.ShellJumble.Host?.Filter != null);

    // The panel, the views' picture and what the views say of it, each where it changed.
    private void Redraw()
    {
        if (_panel is not { } panel || !GodotObject.IsInstanceValid(panel))
        {
            return;
        }
        var jumbled = Jumbled;
        panel.Visible = !jumbled;
        if (_jumble is { } jumble && GodotObject.IsInstanceValid(jumble))
        {
            jumble.Visible = jumbled;
        }
        panel.Refresh();
        if (_filter.Version != _styled)
        {
            _styled = _filter.Version;
            D02.ShellStyle.Invalidate();
        }
        var sign = _filter.Now is { Jumble: true } ? null : _filter.Sign;
        if (sign != _signed)
        {
            _signed = sign;
            // Q1.4: the band above the views says it, and its button shows every piece again.
            _seat?.Frame.States.Say(Special.Filter, StateBand.Filter(sign), () => Pressed(host => _filter.Everything(host), UserEvent.Click("focus layer band")));
            Dress();
        }
    }

    // While a focus layer is on, both views have the button for the pieces outside it.
    private void Dress()
    {
        foreach (var old in _signs.Where(GodotObject.IsInstanceValid))
        {
            ChromeWidgets.Detach(old);
            old.QueueFree();
        }
        _signs.Clear();
        if (_seat is not { } seat)
        {
            return;
        }
        // The solver's start has the entry from here, since no editor of a bound state brings it.
        if (D02.ShellJumble.Solving && seat.Frame.Global is { } bare && GodotObject.IsInstanceValid(bare) && bare.Tools.GetNodeOrNull("FocusLayerEntry") == null)
        {
            bare.Tools.AddChild(new FocusLayerEntry(() => { }));
        }
        // The entry on Global's border opens the dock at the jumbled puzzle's editor. While that one is hidden, at this panel.
        if (seat.Frame.Global is { } global && GodotObject.IsInstanceValid(global) && global.Tools.GetNodeOrNull<FocusLayerEntry>("FocusLayerEntry") is { } entry && !entry.HasMeta(Sign))
        {
            entry.SetMeta(Sign, true);
            entry.Pressed += Open;
        }
        if (_signed == null)
        {
            return;
        }
        foreach (var view in new[] { seat.Frame.Global, seat.Frame.Local })
        {
            if (view == null || !GodotObject.IsInstanceValid(view))
            {
                continue;
            }
            if (Look is not { } look)
            {
                continue;
            }
            var rest = ChromeWidgets.Tool(FilterRest.Said(look), FilterRest.Tip);
            rest.Name = Sign + "Rest";
            rest.Pressed += () => SetRest(null);
            view.Tools.AddChild(rest);
            _signs.Add(rest);
        }
    }

    private void Open() => Open(false);

    private void Open(bool expression)
    {
        if (_seat is { } seat && _panel is { Visible: true } panel)
        {
            seat.Frame.RevealAndFocus(DockSide.Right, Panel, expression ? panel.Expression : panel.First);
        }
    }

    // With the jumbled puzzle's own editor in the dock, its rows have the same names. A preset or a saved filter of the solve is
    // no row of that editor: it is off, and says so.
    public bool Handles(string command, string? argument) => _seat != null && (command == FilterRest.Row
        || SolveFilterRows.All.Contains(command) && (_jumble == null || _filter.Now is { Jumble: false } || _filter.Owns(command, argument)));

    public string? Unavailable(string command, string? argument) => command == FilterRest.Row ? Jumbled ? FilterRest.Off : FilterRest.Why(argument) : _filter.ClosedFor(command) ?? command switch
    {
        SolveFilterRows.Edit => _filter.NoEdit,
        SolveFilterRows.Preset => Preset(argument) is { Not: { } not } ? not : null,
        SolveFilterRows.Load => _filter.NoLoad(argument),
        SolveFilterRows.Working => SolveFilter.WorkingOrbit(argument, out _),
        SolveFilterRows.Save => _filter.NoSave ?? (string.IsNullOrWhiteSpace(argument) ? "it needs a name" : null),
        SolveFilterRows.Preview => argument is { Length: > 0 } || _filter.NoText == null || _filter.NoConditions == null ? null : "it needs an expression, as in O30 & unsolved",
        SolveFilterRows.Layer => argument == null ? _filter.NoLayer : "the sentence of the Focus layer panel takes the cell and the layer",
        // What is applied is the count that the solver sees.
        SolveFilterRows.Apply => _panel?.Drawn == null ? "the Focus layer panel shows no count of the present state" : null,
        _ => null,
    };

    /// <summary>The filter that a script's run asked for, pressed for the solver, who applies what it counts.</summary>
    public string? Ask(ulong job, long press, string command, string? argument, out bool waits)
    {
        waits = false;
        if (_seat is not { } seat || _host is not { } host)
        {
            return RowWords.Plain(SessionRows.NoSession);
        }
        var asking = _filter.Asks(host, job, _adopted, out var changed);
        if (changed)
        {
            Redraw();
        }
        waits = asking == Asking.Waits;
        if (asking != Asking.Now)
        {
            return null;
        }
        var why = command is not (SolveFilterRows.Preset or SolveFilterRows.Load) ? "a script asks for a preset or a saved filter only"
            : Unavailable(command, argument) ?? Press(command, argument, UserEvent.Click("script input"), press);
        var line = RowWords.Plain(why) ?? $"counting {argument}: press Apply in the Focus layer panel when its count shows";
        seat.Frame.Say(line, why != null);
        return line;
    }

    // The two rows that a key or a script may carry an argument for. The orbit is chosen only when the press is taken.
    private string? Press(string command, string? argument, UserEvent? asked, long? press = null) => command == SolveFilterRows.Load ? Pressed(host => _filter.Load(host, argument!), asked, press)
        : Preset(argument) is { Not: null } wanted ? Pressed(host => { _filter.Only(wanted.Orbit); _filter.Preset(host, wanted.Name); }, asked, press) : Preset(argument).Not;

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat || _panel is not { } panel)
        {
            return;
        }
        if (command == FilterRest.Row)
        {
            SetRest(argument);
            return;
        }
        // The working orbit is no focus layer: its row opens no panel, and says what it set.
        if (command == SolveFilterRows.Working)
        {
            if (SolveFilter.WorkingOrbit(argument, out var orbit) is null)
            {
                WorkingOrbit(orbit);
                if (orbit is int id && _filter.Now is { } now && now.WorkingOrbit == id) seat.Frame.Say("Working orbit " + OrbitAtlas.Name(id));
            }
            return;
        }
        switch (command)
        {
            case SolveFilterRows.Edit:
                _filter.Edit();
                Redraw();
                break;
            case SolveFilterRows.Preset when Preset(argument).Not == null:
            case SolveFilterRows.Load:
                Press(command, argument, asked);
                break;
            case SolveFilterRows.Save:
                Pressed(host => _filter.Save(host, argument!), asked);
                break;
            case SolveFilterRows.Preview:
                if (argument is { Length: > 0 })
                {
                    _filter.SetText(argument);
                }
                Pressed(_filter.NoText == null ? _filter.CountText : _filter.CountConditions, asked);
                break;
            case SolveFilterRows.Layer:
                Pressed(_filter.CountLayer, asked);
                break;
            case SolveFilterRows.Apply when panel.Drawn is { } count:
                Pressed(host => _filter.Apply(host, count), asked);
                break;
        }
        Open(command == SolveFilterRows.Edit);
    }

    // "unsolved-in-orbit O30", with "working" for the working orbit, or without the orbit where exactly one is chosen on the panel.
    private (string Name, int Orbit, string? Not) Preset(string? argument)
    {
        var words = (argument ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var known = _filter.Now?.Presets ?? Array.Empty<string>();
        if (words.Length is < 1 or > 2 || !known.Contains(words[0]))
        {
            return ("", 0, "it needs a preset and an orbit: " + string.Join(", ", known) + ", as in " + known.FirstOrDefault() + " O30");
        }
        if (words.Length == 1)
        {
            return _filter.NoPreset is { } not ? (words[0], 0, not) : (words[0], _filter.Orbits.First(), null);
        }
        if (words[1] == "working")
        {
            return _filter.Now?.WorkingOrbit is { } working ? (words[0], working, null) : (words[0], 0, "Set a working orbit first");
        }
        return words[1].Length == 3 && words[1][0] is 'O' or 'o' && int.TryParse(words[1].AsSpan(1), NumberStyles.None, CultureInfo.InvariantCulture, out var orbit) && orbit < SolveFilter.OrbitCount
            ? (words[0], orbit, null) : (words[0], 0, "orbits are O00 to O34");
    }

    // The host's answers about the filter, as the rules ask for them.
    private sealed class Asked : IFilterHost
    {
        private readonly AdapterSeat _seat;
        private readonly HostLibrary _library;

        public Asked(AdapterSeat seat) => (_seat, _library) = (seat, seat.Library!);

        // The solver's action behind the rows that follow: a preset is counted as soon as it is there.
        public UserEvent? By { get; set; }

        public long Press { get; set; }

        public string Opening => _seat.Feed.Last?.Opening ?? "";

        public long Now => (long)Time.GetTicksMsec();

        public bool Serial(out ulong serial) => _library.FilterSerial(_seat.Host, out serial) == HostLibrary.Ok;

        public string? Filters() => Read(_library.Filters(_seat.Host)).Answer;

        public (string? Answer, string? Why) Prepare(string request) => Read(_library.FilterPrepare(_seat.Host, request));

        public (string? Answer, string? Why) Members(string request) => Read(_library.FilterMembers(_seat.Host, request));

        public (string? Answer, string? Why) Context(string request) => Read(_library.FilterContext(_seat.Host, request));

        public (ulong? Revision, string? Why) Mask(string request, byte[] mask) =>
            _library.FilterMask(_seat.Host, request, mask, out var revision) == HostLibrary.Ok ? (revision, null) : (null, _library.LastError(_seat.Host));

        public SentCall Send(string row, string args, string expect)
        {
            var sent = new SentCall(SentState.NotSent);
            _seat.AsPress(Press, () => sent = _seat.SendOn(row, args, By, expect));
            return sent;
        }

        private (string? Answer, string? Why) Read(int code) => code == HostLibrary.Ok ? (_library.Answer(_seat.Host), null) : (null, _library.LastError(_seat.Host));
    }
}
