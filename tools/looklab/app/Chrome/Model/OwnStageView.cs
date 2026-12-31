using System;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

// The solver's own 3D view with stages of the solver's own (K2 step 5; RPI.68 to RPI.83): a map of four dimensions into
// three, a colour, or both, written in .6cs. The host checks, compiles and draws them (renderer/bridge/host/src/
// own_stage.rs); this holds what it said last and gives the pane one line of words. Which control opens the view is not
// decided here: Show is the one call for it.
public sealed record OwnStageTold(string State, string Name, string Source, string Text, string Code, int Line, int Column, string Detail);

public sealed record OwnStageState(bool Open, string? Map, string? Colour, OwnStageTold? Told);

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
        NoRoomWords = "Resize the window to show your own view.",
        BuiltInWords = "Built-in picture.",
        UnreadWords = "The program gave no answer about your own view.";

    private string? _read, _failed;

    public event Action? Changed;

    public bool IsOpen { get; private set; }
    public OwnStageState? State { get; private set; }
    public bool HasSlot { get; private set; } = true;
    public bool Fits { get; private set; } = true;

    // Whether the 3D picture has a place: the pane is drawn also while a stage is refused or stopped.
    public bool CanDraw => IsOpen && HasSlot && Fits;

    // Opens the view if it is closed and asks for `text`, called `name`, in it. The answer says why nothing happened.
    public string? Show(string name, string text, IOwnStageHost host)
    {
        if (!IsOpen)
        {
            if (host.OpenOwn() is { } closed) return closed;
            IsOpen = true;
        }
        _failed = host.Ask(name, text);
        Follow(host, true);
        return _failed;
    }

    public void Close(IOwnStageHost host)
    {
        if (!IsOpen) return;
        host.CloseOwn();
        (IsOpen, State, _read, _failed, HasSlot, Fits) = (false, null, null, null, true, true);
        Safe.Raise(Changed);
    }

    // Reads the host's answer once a step while the view is open. The same words again change nothing.
    public void Follow(IOwnStageHost host, bool always = false)
    {
        if (!IsOpen) return;
        string? read = host.State();
        if (!always && read == _read) return;
        (_read, State) = (read, read == null ? null : Parse(read));
        Safe.Raise(Changed);
    }

    public void SetRoom(bool hasSlot, bool fits)
    {
        if ((HasSlot, Fits) == (hasSlot, fits)) return;
        (HasSlot, Fits) = (hasSlot, fits);
        Safe.Raise(Changed);
    }

    // The pane's one line. A place in the text stands before the words of the checker.
    public string Line => !IsOpen ? "" : !HasSlot ? NoSlotWords : !Fits ? NoRoomWords : _failed ?? State switch
    {
        null => UnreadWords,
        { Told: null } => BuiltInWords,
        { Told: { Line: > 0 } t } => string.Create(CultureInfo.InvariantCulture, $"{t.Name}, line {t.Line}: {t.Text}"),
        { Told: { } t } => t.Text,
    };

    // What the compiler or the core said, for whoever asks for it.
    public string? Detail => State?.Told is { Detail.Length: > 0 } t ? t.Detail : null;

    public OwnStageTone Tone => !CanDraw || _failed != null || State == null ? OwnStageTone.Warning : State.Told?.State switch
    {
        null or "shown" or "waiting" => OwnStageTone.Quiet,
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
            var told = root.GetProperty("told");
            string Text(string field) => told.GetProperty(field).GetString() ?? "";
            return new(root.GetProperty("open").GetBoolean(), Name(root.GetProperty("vertex")), Name(root.GetProperty("fragment")),
                told.ValueKind != JsonValueKind.Object ? null : new(Text("state"), Text("name"), Text("source"), Text("text"), Text("code"),
                    told.GetProperty("line").GetInt32(), told.GetProperty("column").GetInt32(), Text("detail")));
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or System.Collections.Generic.KeyNotFoundException or FormatException)
        {
            return null;
        }
    }
}
