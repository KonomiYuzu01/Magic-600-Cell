using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// What a style says of the bar beside the look of each control in it, without Godot (`"bar"` in the form of the part `bar`; what does it is a form of the style's
// own). Every control of the bar keeps its name, its words for a reader and its place among the others: a style chooses how high they stand, which show a sign
// where `plain` writes words, and which stand behind the one key at the end until that is pressed.
public sealed record BarSays
{
    // How high everything in it stands, in pixels at text size 1.
    public double High { get; private init; } = 30;
    // Where the rooms begin, as a share of the window; 0: after what stands before them.
    public double Rooms { get; private init; }
    // How wide the field is that opens the finder, where there is room for it; 0: it is a key with its sign.
    public double Finder { get; private init; }
    // The controls that show a sign and not their words, and those that wait behind the last key, by their names.
    public IReadOnlyList<string> Signs { get; private init; } = Array.Empty<string>();
    public IReadOnlyList<string> Folds { get; private init; } = Array.Empty<string>();

    // What is wrong with it is a FormatException in words, and the bar stays as `plain` has it.
    public static BarSays Read(JsonElement? value)
    {
        if (value is not { ValueKind: JsonValueKind.Object } says) throw new FormatException("the bar says nothing of itself");
        var read = new BarSays();
        foreach (JsonProperty one in says.EnumerateObject())
        {
            double number(double least, double most) => one.Value.ValueKind == JsonValueKind.Number && one.Value.GetDouble() is var size && size >= least && size <= most ? size : throw new FormatException($"the {one.Name} of the bar is a number from {least} to {most}");
            string[] names() => one.Value.ValueKind == JsonValueKind.Array && one.Value.EnumerateArray().All(name => name.ValueKind == JsonValueKind.String && name.GetString()!.Length > 0) && one.Value.EnumerateArray().Select(name => name.GetString()!).ToArray() is var all && all.Distinct().Count() == all.Length
                ? all : throw new FormatException($"the {one.Name} of the bar are names, each once");
            read = one.Name switch
            {
                "high" => read with { High = number(22, 60) }, "rooms" => read with { Rooms = number(0, .5) }, "finder" => read with { Finder = number(0, 600) }, "signs" => read with { Signs = names() }, "folds" => read with { Folds = names() },
                _ => throw new FormatException($"the bar has no {one.Name}, but high, rooms, finder, signs and folds"),
            };
        }
        // The way out of the window and the way to every command are never behind another press.
        if (read.Folds.Intersect(Never).FirstOrDefault() is { } hidden) throw new FormatException($"{hidden} stays in the bar");
        return read;
    }
    public static readonly IReadOnlyList<string> Never = Array.AsReadOnly(new[] { FindButton, "TimerCell", "StepButtons", "ErrorLamp", SeatWays.MenuName, MoreName, "NoCoreChip" });

    public const string FindButton = "FindButton", MoreName = "BarMore", MoreWord = "More", MoreTip = "More of the bar", LessTip = "Less of the bar";

    // The words of the finder's field and the keys that open it, out of the tip of its key: "Find a command (Ctrl+K)".
    public static (string Words, string Keys) Field(string tip)
    {
        int open = tip.LastIndexOf(" (", StringComparison.Ordinal); if (open < 0 || !tip.EndsWith(')')) return (tip, "");
        // Of several the last, the one that holds another key down: a field has room for one.
        return (tip[..open], tip[(open + 2)..^1].Split(", ")[^1].Replace('+', ' '));
    }
}
