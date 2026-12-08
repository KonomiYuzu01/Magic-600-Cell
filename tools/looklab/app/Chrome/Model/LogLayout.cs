using System;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Magic600.Chrome;

// ADR-D03 D11 (ADR-D03.41; T4-Q8 (1); CR-D03-9): "Use this log's layout".
// - An import never applies a log's layout (LogImport). This is the separate action: the draft row file.log.layout
//   makes the layout that the log shown carries the frame's arrangement, as one named step of the layout history,
//   by the solver's own action.
// - It is offered only on a log that passes model_match at the bytes it has now. The rest of the log's check is not
//   asked for: a layout is no mechanical state, so a log whose final hash fails still lends its layout.
// - The layout is a whole value in the form the frame's own store writes, and it goes through the frame's one
//   validator (ADR-D03.6): a value the validator refuses is refused whole, and nothing moves.
// - The pane the log is read in stays: when the log's layout does not hold it, it is kept at the right of the views,
//   in the same step.
// - The log's view and preferences are never applied: a camera step has no place in a history yet. Nothing here
//   changes mechanical state or relabels a piece.
// On sample data a log carries its layout under "layout". Left for K2: a LayoutRef that can name a log's layout, and
// the stored layout value.
public static class LogLayout
{
    public const string Row = "file.log.layout", Gate = "model_match", Field = "layout";
    public const string NeedsLog = "it needs a log: show one first";
    public const string NoArgument = "it takes no argument: it uses the layout of the log shown";
    public const string NotMatched = "the log does not pass model_match: ";
    public const string NoLayout = "this log carries no layout";

    // The layout a log carries, as the frame's own store writes one, or null.
    public static string? Of(Document log)
    {
        if (log.Kind != DocumentKind.Log) return null;
        try
        {
            using JsonDocument json = JsonDocument.Parse(log.Text);
            return json.RootElement.ValueKind == JsonValueKind.Object && json.RootElement.TryGetProperty(Field, out JsonElement layout) && layout.ValueKind == JsonValueKind.Object
                ? layout.GetRawText() : null;
        }
        catch (JsonException) { return null; }
    }

    // The log's layout becomes the model's arrangement, whole; the pane the log is read in stays, at the right of the
    // views, when the layout does not hold it. False when the frame's validator refuses the value (Refusal says why).
    public static bool Apply(FrameModel model, string value, string? pane)
    {
        if (!model.Apply(value)) return false;
        if (pane != null && !model.IsOpen(pane)) model.Drop(pane, FrameModel.Pair, DropZone.Right);
        return true;
    }

    // Why the row cannot run on the document shown, or null. `pane` is the pane the log is read in, or null.
    public static string? Reason(Document shown, FrameModel model, string? pane, string? argument)
    {
        if (!string.IsNullOrWhiteSpace(argument)) return NoArgument;
        if (shown.Kind != DocumentKind.Log) return NeedsLog;
        // ADR-D03 D16: the layout read is the contents at exit's; while the log holds two versions the row waits.
        if (shown.DiskText != null) return DiskChoice.ChooseFirst;
        if (!shown.Passes(Gate)) return NotMatched + (shown.Reason ?? "it is not checked");
        if (Of(shown) is not { } value) return NoLayout;
        FrameModel probe = LayoutPreviews.CopyOf(model);
        if (!Apply(probe, value, pane)) return probe.Refusal;
        return probe.Store() == model.Store() && !model.PairMaximised ? LayoutPreviews.Same : null;
    }

    public static string StepName(Document log) => "Layout of " + log.Name;
    public static string UsedLine(Document log) => "Using the layout of " + log.Name + "; the view and the preferences are as they were";

    // Sample data: the layout the sample logs carry is the first layout's own with the two main views the other way,
    // stacked for side by side.
    public static string? Sample(WorkspaceSet presets)
    {
        if (presets.Order.Count == 0 || JsonNode.Parse(presets.Stored[presets.Order[0]]) is not JsonObject root || root["pair"] is not JsonObject pair) return null;
        pair["arrangement"] = (string?)pair["arrangement"] == "stacked" ? "side" : "stacked";
        return root.ToJsonString();
    }
}
