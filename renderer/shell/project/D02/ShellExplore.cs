using System;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

internal static class ShellExplore
{
    public static ExploreState State { get; } = new();
    private static ChromeFrame? frame;

    public static event Action? Changed
    {
        add => State.Changed += value;
        remove => State.Changed -= value;
    }

    static ShellExplore() => State.Changed += Tell;

    public static void Load(ChromeFrame host)
    {
        frame = host;
        State.Set(false);
    }

    // Q1.4: the band above the views says it, and its button resumes the commits.
    private static void Tell()
    {
        if (frame is { } host && Godot.GodotObject.IsInstanceValid(host)) host.States.Say(Special.Explore, StateBand.Explore(State.On), () => host.RunRow("explore.set", "off"));
    }

    public static bool Handles(string command) => command == "explore.set";

    public static string? Unavailable(string? argument) => ExploreState.ArgumentReason(argument);

    public static void Execute(ChromeFrame frame, string? argument)
    {
        if (State.SetArgument(argument) is { } why) { frame.Say(why, true); return; }
        frame.Say(State.On ? "Explore state on: commits are paused" : "Explore state off");
    }

    public static void Dump(Utf8JsonWriter json)
    {
        if (frame is not { } host) return;
        json.WriteStartObject("explore");
        json.WriteBoolean("on", State.On);
        json.WriteBoolean("band", host.States.Has(Special.Explore));
        json.WriteEndObject();

        json.WriteStartObject("colours");
        json.WriteBoolean("nonstandard", host.Tokens.NonStandardColours);
        json.WriteString("digest", ColourMark.Digest(host.Tokens));
        json.WriteNumber("global", Count(host.Global, ColourMark.Slot));
        json.WriteNumber("local", Count(host.Local, ColourMark.Slot));
        json.WriteEndObject();
    }

    private static int Count(ViewFrame? view, string slot) => view?.Marks.GetChildren().Count(mark =>
        mark.HasMeta("slot") && mark.GetMeta("slot").AsString() == slot) ?? 0;
}
