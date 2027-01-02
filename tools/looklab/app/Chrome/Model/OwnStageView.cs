using System;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The solver's own 3D view with stages of the solver's own (K2 step 5; RPI.68 to RPI.83): a map of four dimensions into
// three, a colour, or both, written in .6cs. The host checks, compiles and draws them (renderer/bridge/host/src/
// own_stage.rs); this holds what it said last and gives the pane one line of words. Which control opens the view is not
// decided here: Show is the one call for it.
public sealed record OwnStageTold(string State, string Name, string Source, string Text, string Code, int Line, int Column, string Detail);

// Asked is about the newest request until its stage is in the view; Drawn is about the stages in the view or their stop. A
// stage that was asked for before a stop and lands after it does not take the stop's place: then Drawn still tells of the
// stop and Asked of what draws the view.
public sealed record OwnStageState(bool Open, string? Map, string? Colour, OwnStageTold? Asked, OwnStageTold? Drawn);

// The host's calls, each with null or the reason why it did not work.
public interface IOwnStageHost
{
    string? OpenOwn();
    void CloseOwn();
    string? Ask(string name, string text);
    // The host's answer as it stands, or null when it gives none.
    string? State();
}

public enum OwnStageTone { Quiet, Busy, Warning }

public sealed class OwnStageView
{
    public const string Pane = "OwnView", Title = "My view", Icon = "view.own",
        NoSlotWords = "All four panes are in use. Close one to see your own view.",
        NoRoomWords = "No room for your own view. Show Global, or make the window larger.",
        BuiltInWords = "Built-in picture.",
        UnreadWords = "The program gave no answer about your own view.";

    private string? _read, _failed;

    public event Action? Changed;

    public bool IsOpen { get; private set; }
    public OwnStageState? State { get; private set; }

    // Counts the openings: what was sent to an earlier opening says nothing about this one.
    public int Openings { get; private set; }
    public bool HasSlot { get; private set; } = true;
    public bool Fits { get; private set; } = true;

    // Whether the 3D picture has a place: the pane is drawn also while a stage is refused or stopped.
    public bool CanDraw => IsOpen && HasSlot && Fits;

    // The hole in the window for the core's picture, at the pane's place for it. Where the core draws none the window stays
    // whole: a hole there shows what lies behind the program.
    public PaneRect? Opening(PaneRect? stage) => CanDraw ? stage : null;

    // Opens the view if it is closed and asks for `text`, called `name`, in it. The answer says why nothing happened.
    public string? Show(string name, string text, IOwnStageHost host)
    {
        if (!IsOpen)
        {
            if (host.OpenOwn() is { } closed) return closed;
            (IsOpen, Openings) = (true, Openings + 1);
        }
        _failed = host.Ask(name, text);
        Follow(host, true);
        return _failed;
    }

    public void Close(IOwnStageHost host)
    {
        if (!IsOpen) return;
        host.CloseOwn();
        Closed();
    }

    private void Closed()
    {
        (IsOpen, State, _read, _failed, HasSlot, Fits) = (false, null, null, null, true, true);
        Safe.Raise(Changed);
    }

    // Reads the host's answer once a step while the view is open. The same words again change nothing. The host closes
    // the view with its solve, also where another solve takes its place: then it is closed here too.
    public void Follow(IOwnStageHost host, bool always = false)
    {
        if (!IsOpen) return;
        string? read = host.State();
        if (!always && read == _read) return;
        (_read, State) = (read, read == null ? null : Parse(read));
        if (State is { Open: false }) { Closed(); return; }
        Safe.Raise(Changed);
    }

    public void SetRoom(bool hasSlot, bool fits)
    {
        if ((HasSlot, Fits) == (hasSlot, fits)) return;
        (HasSlot, Fits) = (hasSlot, fits);
        Safe.Raise(Changed);
    }

    // The pane's words: about the newest request or what draws the view since a stop, and below them the stop.
    public string Line => !IsOpen ? "" : !HasSlot ? NoSlotWords : !Fits ? NoRoomWords : _failed ?? State switch
    {
        null => UnreadWords,
        { Asked: { } asked, Drawn: { } drawn } when Lost(drawn) => $"{Words(asked)}\n{Words(drawn)}",
        { } state => (state.Asked ?? state.Drawn) is { } told ? Words(told) : BuiltInWords,
    };

    // A place in the text stands before the words of the checker.
    private static string Words(OwnStageTold told) =>
        told.Line > 0 ? string.Create(CultureInfo.InvariantCulture, $"{told.Name}, line {told.Line}: {told.Text}") : told.Text;

    private static bool Lost(OwnStageTold drawn) => drawn.State is not ("shown" or "waiting");

    // What the compiler or the core said, for whoever asks for it.
    public string? Detail => new[] { State?.Asked?.Detail, State?.Drawn?.Detail }.FirstOrDefault(d => d?.Length > 0);

    public OwnStageTone Tone => !CanDraw || _failed != null || State == null || State.Drawn is { } drawn && Lost(drawn) ? OwnStageTone.Warning
        : State.Asked?.State switch
        {
            null => OwnStageTone.Quiet,
            "checking" or "compiling" => OwnStageTone.Busy,
            _ => OwnStageTone.Warning,
        };

    public static OwnStageState? Parse(string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            static string? Name(JsonElement held) => held.ValueKind == JsonValueKind.Object ? held.GetProperty("name").GetString() : null;
            static OwnStageTold? Told(JsonElement told)
            {
                string Text(string field) => told.GetProperty(field).GetString() ?? "";
                return told.ValueKind == JsonValueKind.Null ? null : new(Text("state"), Text("name"), Text("source"), Text("text"), Text("code"),
                    told.GetProperty("line").GetInt32(), told.GetProperty("column").GetInt32(), Text("detail"));
            }
            return new(root.GetProperty("open").GetBoolean(), Name(root.GetProperty("vertex")), Name(root.GetProperty("fragment")),
                Told(root.GetProperty("asked")), Told(root.GetProperty("view")));
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or System.Collections.Generic.KeyNotFoundException or FormatException)
        {
            return null;
        }
    }
}
