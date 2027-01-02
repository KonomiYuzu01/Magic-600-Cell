using System;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using LookLab.Core;

internal static partial class Program
{
    private static void LayoutDefaults()
    {
        string[] files = Directory.GetFiles(FileAt("data/layouts"), "*.json"); Equal(files.Length, 4);
        Sequence(files.Select(f => LayoutSpec.Load(f, Commands).Id).OrderBy(id => id), Schema["layoutId"].Options!.OrderBy(id => id));
        Equal(Schema["layoutId"].Options![1], "docked-workbench", "NonDefault enum order changed");
        foreach (string file in files)
        {
            LayoutSpec layout = LayoutSpec.Load(file, Commands);
            Equal(layout.Contexts.Count, Commands.Contexts.Count);
            foreach (CommandDefinition command in Commands.Commands.Values) foreach (string context in command.Contexts)
            {
                ContextPlacement placements = layout.Contexts[context];
                Check(placements.Placed.ContainsKey(command.Id) ^ placements.Hidden.Contains(command.Id), "command coverage missing or repeated");
                if (placements.Placed.ContainsKey(command.Id)) Check(layout.Resolve(command.Id, context).Contexts.Contains(context), "region unavailable");
            }
        }
        LayoutSpec central = LayoutSpec.Load(FileAt("data/layouts/central-stage.json"), Commands);
        LayoutSpec docked = LayoutSpec.Load(FileAt("data/layouts/docked-workbench.json"), Commands);
        Check(central.Regions.Values.Any(r => r.Kind == "overlay"), "central layout lacks contextual overlay instruments");
        Check(docked.Regions.Values.All(r => r.Placement == "docked") && docked.Regions.Values.Count(r => r.Kind == "panel") >= 2, "docked workbench structure missing");
    }

    private static void LayoutRefusals()
    {
        void Bad(Action<JsonNode> change, string id)
        {
            JsonNode node = JsonNode.Parse(Read("data/layouts/central-stage.json"))!; change(node); Refuse(() => LayoutSpec.Parse(node.ToJsonString(), Commands), id);
        }
        Bad(n => n["version"] = 2, "version"); Bad(n => n["format"] = "unknown", "format");
        Bad(n => n["grid"]!["columns"] = 0, "grid");
        Bad(n => n["regions"]![0]!["rect"]!["width"] = 1.1, "stage");
        Bad(n => n["regions"]![1]!["kind"] = "unknown", "instruments");
        Bad(n => n["regions"]![1]!["placement"] = "docked", "instruments");
        Bad(n => n["regions"]![1]!["contexts"] = new JsonArray("unknown"), "instruments");
        Bad(n => n["regions"]![1]!["id"] = "stage", "stage");
        Bad(n => n["contexts"]!["any"]!["placed"]!.AsObject().Remove("session.resume"), "session.resume");
        Bad(n => n["contexts"]!["any"]!["placed"]!["session.resume"] = "missing", "session.resume");
        Bad(n => n["contexts"]!["any"]!["placed"]!["unknown.command"] = "stage", "unknown.command");
        Bad(n => n["contexts"]!["any"]!["placed"]!["camera.rotate"] = "stage", "camera.rotate");
        Bad(n => n["contexts"]!["any"]!["hidden"]!.AsArray().Add("session.resume"), "any");
        Bad(n => n["contexts"]!.AsObject().Remove("editor"), "editor");
    }
}
