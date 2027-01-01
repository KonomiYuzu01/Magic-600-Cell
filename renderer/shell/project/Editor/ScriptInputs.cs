using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>One parameter of a command with its control, as the host tells it (renderer/bridge/host/src/programs/inputs.rs). Kind:
/// piece, place, orbit, cell or cap, which a click names, or number. Least and Most: its bounds, null where its type has none.</summary>
internal sealed record ScriptInput(string Name, string Kind, long? Least, long? Most, long? Value)
{
    public bool Clicked => Kind != "number";

    /// <summary>What the box shows: the number that the script gets.</summary>
    public string Shown => Value?.ToString(CultureInfo.InvariantCulture) ?? string.Empty;

    /// <summary>What the window calls the thing of that number, beside the box, or null where that says no more.</summary>
    public string? Called => Value is not { } value ? null : Kind switch
    {
        "cell" or "cap" => CapNaming.Cell((int)value),
        "orbit" => OrbitAtlas.Name((int)value),
        "piece" when PlaceNames.Known((int)value) != null => PlaceNames.Piece((int)value),
        "place" when PlaceNames.Known((int)value) != null => PlaceNames.Place((int)value),
        _ => null,
    };

    public bool Holds(long value) => !(value < Least) && !(value > Most);

    /// <summary>The number that is typed, or why it is none for this parameter. A cell and a cap have the window's name too: C58 is 57.</summary>
    public (long? Value, string? Why) Read(string text)
    {
        if (Kind is "cell" or "cap" && CapLayout.Clicked(text.Trim()) is { } cell)
        {
            return (cell, null);
        }
        var number = long.TryParse(text.Trim(), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var typed);
        return number && Holds(typed) ? (typed, null)
            : (null, $"{Name} is a whole number" + (Least, Most) switch
            {
                ({ } least, { } most) => $" from {least} to {most}",
                ({ } least, _) => $" from {least} on",
                _ => string.Empty,
            });
    }
}

/// <summary>The controls of one command of an active script. HeldBack: why the turning of a control does not run it. None: why it has no
/// controls.</summary>
internal sealed record ScriptControls(string Row, IReadOnlyList<ScriptInput> Inputs, string? HeldBack = null, string? None = null)
{
    /// <summary>What it asks for: a set of values that is kept under a name is of this.</summary>
    public string Asks => string.Join(" ", Inputs.Select(input => $"{input.Name}:{input.Kind}").Prepend(Row));

    public long?[] Values => Inputs.Select(input => input.Value).ToArray();

    /// <summary>Whether a control runs it with <paramref name="values"/>.</summary>
    public bool Runs(long?[] values) => HeldBack == null && None == null && values.All(value => value != null);

    public ScriptControls With(long?[] values) => this with { Inputs = Inputs.Zip(values, (input, value) => input with { Value = value }).ToArray() };

    public bool Same(ScriptControls other) => Asks == other.Asks && Values.SequenceEqual(other.Values) && (HeldBack, None) == (other.HeldBack, other.None);

    /// <summary>The one line under the controls, or null: why nothing runs when one is turned.</summary>
    public string? Line => None ?? HeldBack ?? (Inputs.FirstOrDefault(input => input.Value == null) is { } open ? $"{open.Name} is not set yet; the script runs once it is" : null);

    /// <summary>The controls that an answer of m6h_own_view_read has, in the order of the rows; none from a host without them.</summary>
    public static IReadOnlyList<ScriptControls> Of(string? inputs)
    {
        if (string.IsNullOrEmpty(inputs))
        {
            return Array.Empty<ScriptControls>();
        }
        static string? Words(JsonElement of, string name) => of.GetProperty(name).GetString();
        static long? Number(JsonElement of, string name) => of.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetInt64() : null;
        using var document = JsonDocument.Parse(inputs);
        return document.RootElement.EnumerateArray().Select(command => new ScriptControls(Words(command, "row")!,
            command.GetProperty("params").EnumerateArray().Select(one => new ScriptInput(Words(one, "name")!, Words(one, "kind")!, Number(one, "least"),
                Number(one, "most"), Number(one, "value"))).ToArray(), Words(command, "held_back"), Words(command, "none"))).ToArray();
    }
}

/// <summary>An answer of m6h_program_result. Told: the newest run and what the last one left, which the panel says once. Row: the script of what
/// was left. Line: of which inputs that is, where the controls of the script show others by now, or null; it comes and goes while Told stays.</summary>
internal sealed record ProgramLeft(string Told, string Row, bool Preview, string? Line)
{
    public static readonly ProgramLeft None = new(string.Empty, string.Empty, false, null);

    public static ProgramLeft Of(string answer)
    {
        using var document = JsonDocument.Parse(answer);
        var (root, others) = (document.RootElement, (string?)null);
        var (run, result) = (root.GetProperty("run"), root.GetProperty("result"));
        var told = $"{root.GetProperty("session").GetRawText()} {run.GetRawText()} {result.GetRawText()}";
        if (result.ValueKind != JsonValueKind.Object || (others = root.GetProperty("others").GetString()) == null)
        {
            return None with { Told = told };
        }
        var preview = result.GetProperty("state").GetString() == "preview";
        return new ProgramLeft(told, $"tool.{result.GetProperty("module").GetString()}.{result.GetProperty("entry").GetString()}", preview,
            (preview ? "the open preview: " : "the last result: ") + others);
    }

    /// <summary>What the panel says beside its line. here: whether the script is the one that is shown. comes: whether a turned control runs it in a
    /// moment, whose end leaves another result; an open preview is there until then.</summary>
    public string? Says(bool here, bool comes) => here && (Preview || !comes) ? Line : null;
}

/// <summary>What the window asks the host for next: the controls of Row show Values, and with Run the script runs with them.</summary>
internal readonly record struct InputWish(string Row, string Values, bool Run);

/// <summary>
/// The controls of the solver's scripts in the window (K2, the owner's pick Q9.3 a): what they show, and which turn becomes a run. What must
/// never happen: a run in each frame, or two at once; a turn that is forgotten without a run or a word; a run of a script that does more than
/// read; a run after the solver stopped. While a run is on its way only the newest turn is kept, and the host marks a drawing of other inputs
/// than the controls show from the moment of the turn.
/// </summary>
internal sealed class ScriptInputs
{
    /// <summary>The least time from one run by a control to the next, in seconds.</summary>
    public const double Gap = 0.2;
    private IReadOnlyList<ScriptControls> _told = Array.Empty<ScriptControls>();
    private string? _from;
    // The turns that the host has not all of yet, one for a script, the newest last: only that one may run. Told: the host has its values,
    // and the run is left.
    private readonly List<Turned> _turns = new();
    // The script whose control the last click was for, until its value is read; the time of the next run; whether one was on its way.
    private string? _clicked;
    private double _next;
    private bool _ran;

    private sealed record Turned(string Row, long?[] Values, bool Run, bool Told = false);

    /// <summary>Goes on by one whenever the controls are to be shown anew.</summary>
    public uint Change { get; private set; }

    /// <summary>The controls of every active script, with what the solver turned last.</summary>
    public IReadOnlyList<ScriptControls> Commands => _turns.Count == 0 ? _told
        : _told.Select(one => _turns.Find(turn => turn.Row == one.Row) is { } turned ? one.With(turned.Values) : one).ToArray();

    private ScriptControls? Of(string row) => _told.FirstOrDefault(one => one.Row == row);

    /// <summary>The host's answer. waits: whether a script waits for a click.</summary>
    public void Read(string? inputs, bool waits)
    {
        if (inputs != _from)
        {
            var now = ScriptControls.Of(inputs);
            // Another version may ask for something else: the turn was for the one before.
            _turns.RemoveAll(turn => Of(turn.Row)?.Asks != now.FirstOrDefault(one => one.Row == turn.Row)?.Asks);
            (_from, _told) = (inputs, now);
            Change++;
        }
        if (_clicked is { } row)
        {
            _clicked = null;
            if (!waits && Of(row) is { } filled && filled.Runs(filled.Values))
            {
                Newest(new Turned(row, filled.Values, true, Told: true));
            }
        }
    }

    /// <summary>The solver set one control, or all of a command's.</summary>
    public void Turn(string row, int at, long? value)
    {
        if (Commands.FirstOrDefault(one => one.Row == row)?.Values is { } values && at < values.Length)
        {
            values[at] = value;
            Turn(row, values);
        }
    }

    public void Turn(string row, long?[] values)
    {
        if (Of(row) is not { } command || command.Inputs.Count != values.Length)
        {
            return;
        }
        Newest(new Turned(row, values, command.Runs(values)));
        Change++;
    }

    // One script runs: of another one the host still hears what its controls show.
    private void Newest(Turned turn)
    {
        _turns.RemoveAll(one => one.Row == turn.Row || one.Told);
        for (var at = 0; at < _turns.Count; at++)
        {
            _turns[at] = _turns[at] with { Run = false };
        }
        _turns.Add(turn);
    }

    /// <summary>Whether the host has everything that the solver turned.</summary>
    public bool Given => _turns.TrueForAll(turn => turn.Told);

    /// <summary>Whether a turned control of that script runs it in a moment.</summary>
    public bool Comes(string row) => _turns.Exists(turn => turn.Row == row && turn.Run);

    /// <summary>A click was given to the script <paramref name="row"/>. Where it was for a control, the script runs with it.</summary>
    public void Clicked(string row) => _clicked = row;

    /// <summary>What to ask the host for in this frame, or null. running: whether a program is at work. stopped: the newest run was stopped.</summary>
    public InputWish? Next(double now, bool running, bool stopped = false)
    {
        // Whoever stops a run does not want the next one either.
        if (_ran && !running && stopped)
        {
            Drop();
        }
        _ran = running;
        bool Runs(Turned turn) => turn.Run && !running && now >= _next;
        return _turns.Find(turn => !turn.Told || Runs(turn)) is not { } next ? null
            : new InputWish(next.Row, "[" + string.Join(",", next.Values.Select(value => value?.ToString(CultureInfo.InvariantCulture) ?? "null")) + "]", Runs(next));
    }

    /// <summary>The host has the values, and with Run the run that has them is asked for.</summary>
    public void Took(InputWish asked, double now)
    {
        _next = asked.Run ? now + Gap : _next;
        var at = _turns.FindIndex(turn => turn.Row == asked.Row);
        if (at < 0)
        {
            return;
        }
        _told = Commands;
        _turns[at] = _turns[at] with { Told = true };
        if (asked.Run || !_turns[at].Run)
        {
            _turns.RemoveAt(at);
        }
    }

    /// <summary>The host has no time for it: it is asked again a little later.</summary>
    public void Later(double now) => _next = now + Gap;

    /// <summary>The host refused, and the window said why.</summary>
    public void Refused(InputWish asked)
    {
        _turns.RemoveAll(turn => turn.Row == asked.Row);
        Change++;
    }

    /// <summary>The solver stops: no run follows. The controls keep what they show. Whether one would have followed.</summary>
    public bool Drop()
    {
        var waited = _turns.RemoveAll(turn => turn.Run && turn.Told) > 0;
        _clicked = null;
        for (var at = 0; at < _turns.Count; at++)
        {
            waited |= _turns[at].Run;
            _turns[at] = _turns[at] with { Run = false };
        }
        return waited;
    }

    /// <summary>Another solve has none of these.</summary>
    public void Forget()
    {
        (_told, _from, _clicked, _ran) = (Array.Empty<ScriptControls>(), null, null, false);
        _turns.Clear();
        Change++;
    }
}

/// <summary>The text of a box beside what the program puts there: what the solver is typing stays until it is taken or is out of date by their
/// own press, and what they did not touch follows the control.</summary>
internal sealed class TypedBox
{
    private string _put = string.Empty;

    /// <summary>What the box is to show, or null where it stays as it is. now: what stands in it.</summary>
    public string? Put(string shown, string now)
    {
        var untouched = now == _put || now == shown;
        _put = shown;
        return untouched && now != shown ? shown : null;
    }

    /// <summary>Whether the solver changed it.</summary>
    public bool Typed(string now) => now != _put;

    /// <summary>What stands in it is taken: from here on the box follows the control again.</summary>
    public void Took(string now) => _put = now;

    public const string NotSet = "not set yet: press Enter";

    /// <summary>What stands beside the box: that the script does not get what is typed, however long it stays there, or what the window calls the value.</summary>
    public string Beside(string now, string? called) => Typed(now) ? NotSet : called ?? string.Empty;
}
