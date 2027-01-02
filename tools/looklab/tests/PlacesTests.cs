using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// The list of what can be pressed or read now, for walks that name controls (Model/SeenControls.cs; the player is renderer/shell/walk.py).
internal static partial class Program
{
    private static IReadOnlyList<(string Name, Action Run)> PlacesTests() => new (string, Action)[]
    {
        ("Places: nothing without the switch, and none for a unit, its record or a copy", PlacesTheSwitch),
        ("Places: a name comes from the control alone", PlacesNames),
        ("Places: the rows of the locks and of the steps by their names", PlacesRows),
        ("Places: a name that two have is marked", PlacesTwice),
        ("Places: a press comes only to what is seen and uncovered", PlacesCovered),
        ("Places: what tells the one around it is pressed through, what takes alone is not", PlacesThrough),
        ("Places: the list holds the words, the box and the state", PlacesTheList),
        ("Places: written once for each change, at most five times a second", PlacesChanges),
        ("Places: never half a list, and a reader costs nothing but a moment", PlacesWhole),
    };

    private static Func<string, string?> PlacesEnv(params (string Name, string Value)[] all) => name => all.FirstOrDefault(one => one.Name == name).Value;
    private static SeenControl PlacesOne(string own, string part = "steps", string words = "") => new(part, "button", own, new ScreenBox(10, 20, 110, 50)) { Presses = true, Press = (60, 35), Words = words };
    private static JsonElement[] PlacesRead(string list) { using JsonDocument all = JsonDocument.Parse("{" + list); return all.RootElement.GetProperty("places").EnumerateArray().Select(one => one.Clone()).ToArray(); }

    private static void PlacesTheSwitch()
    {
        using var folder = new TestFolder(); string file = Path.Combine(folder.Path, "places.json"); var on = (PlacesSwitch.Variable, file);
        Equal(PlacesSwitch.Asked(PlacesEnv()), (null, null)); Equal(PlacesSwitch.Asked(PlacesEnv((PlacesSwitch.Variable, ""))), (null, null));
        Equal(PlacesSwitch.Asked(PlacesEnv(on)), (file, null));
        // Whatever a unit's variable says: "0" is not how a walk is started.
        foreach (string unit in new[] { "1", "0", "yes" }) Equal(PlacesSwitch.Asked(PlacesEnv(on, (UnitSignals.Variable, unit))), (null, PlacesSwitch.InAUnit), unit);
        Equal(PlacesSwitch.Asked(PlacesEnv(on, ("M600_EVIDENCE", "x"))), (null, PlacesSwitch.InAUnit)); Equal(PlacesSwitch.Asked(PlacesEnv(on, ("M600_PRACTICE", "1"))), (null, PlacesSwitch.InACopy));
        foreach (string wrong in new[] { "places.json", Path.Combine(folder.Path, "none", "places.json"), folder.Path + Path.DirectorySeparatorChar }) Equal(PlacesSwitch.Asked(PlacesEnv((PlacesSwitch.Variable, wrong))), (null, PlacesSwitch.NoFile), wrong);
        Equal(Directory.GetFileSystemEntries(folder.Path).Length, 0, "asking wrote a file");
    }

    private static void PlacesNames()
    {
        string Name(string part, string own, params string[] around) => ControlNames.Of(part, around, own);
        Equal(Name("steps", "StepsLast"), "steps.last"); Equal(Name("locks", "LocksAdd"), "locks.add"); Equal(Name("steps", "UndoButton"), "steps.undoButton"); Equal(Name("steps", "Steps"), "steps.steps");
        Equal(Name("steps", "Stepson"), "steps.stepson"); Equal(Name("locks", "layer.Pieces"), "locks.layer.Pieces"); Equal(Name("history", "history.show"), "history.show"); Equal(Name("history", "Compare", "entry.12"), "history.entry.12.compare"); Equal((Name("rail", "O06"), Name("rail", "O06.lock")), ("rail.O06", "rail.O06.lock"));
        // A second control of one name is called "@StepsLast@3" by the engine: it must not get a name of its own by that, or nobody hears of the two.
        Equal(ControlNames.Given("@StepsLast@3", "Button"), "StepsLast"); Equal(ControlNames.Given("StepsLast", "Button"), "StepsLast"); Equal(ControlNames.Given("@Button@12", "Button"), null); Equal(ControlNames.Given("Button", "Button"), null);
        Equal(ControlNames.Words(" Turn\n\tonce  more \ue5cd"), "Turn once more"); Equal(ControlNames.Words("\ue5cd"), "");
    }

    private static void PlacesRows()
    {
        P5With(() =>
        {
            P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(1, "Pieces") { Places = [812] }); one.Layers.Add(new P5Layer(2, "Ring", false)); one.Locked.Add(5); }); host.Locks!.Look("lock/1"); host.Frames(3);
            IReadOnlyList<PartLine> rows = LockRows.Of(host.Locks!); IReadOnlyList<string> names = ControlNames.Rows(rows);
            string At(string key) => names[rows.ToList().FindIndex(row => row.Key == key)];
            Equal((At("new"), At("lock/1"), At("lock/1/says"), At("lock/2")), ("new", "layer.Pieces", "layer.Pieces.says", "layer.Ring")); Check(names.Any(name => name.StartsWith("layer.Pieces.place.", StringComparison.Ordinal)), string.Join(" ", names));
            Equal(names.Count(name => name.StartsWith("orbit.", StringComparison.Ordinal) && !name.EndsWith(".says", StringComparison.Ordinal)), 1); Equal(names.Distinct().Count(), names.Count, "two rows have one name: " + string.Join(" ", names));
            Sequence(rows.Where(row => row.Key is "lock/1" or "lock/2").Select(row => ControlNames.Word(row.Cells[0].Switch)), ["closed", "open"]);
        });
        var bench = new P1Bench(); bench.Keeps(1, 2); bench.Put(9, 4); bench.Frames(3); IReadOnlyList<PartLine> steps = StepLines.Of(bench.Model.Row, bench.Model.State, bench.Model.Row.Steps[0].Id); IReadOnlyList<string> said = ControlNames.Rows(steps);
        // From 0, as Parts.HasPoint counts them, and the same whatever id a step was given.
        Equal((said[0], said[^2], said[^1]), ("step.0", "step.1", "loose")); Check(said.Contains("step.0.menu.out") && !said.Contains("step.0.out"), string.Join(" ", said)); Equal(said.Distinct().Count(), said.Count);
    }

    private static void PlacesTwice()
    {
        JsonElement[] all = PlacesRead(ControlList.Write(new[] { PlacesOne("StepsLast"), PlacesOne("commit"), PlacesOne("last", words: "Another") }, [], 1));
        Sequence(all.Select(one => one.GetProperty("name").GetString()), ["steps.last", "steps.commit", "steps.last"]); Sequence(all.Select(one => one.TryGetProperty("twice", out _)), [true, false, true], "one name for two controls goes unnoticed");
    }

    private static void PlacesCovered()
    {
        var boxes = new ScreenBoxes(); ScreenBox window = new(0, 0, 800, 600), button = new(100, 100, 200, 130), half = new(140, 90, 220, 140);
        int ground = boxes.Add(-1, window, window, Takes.Alone), pressed = boxes.Add(ground, button, button, Takes.Alone);
        Equal(boxes.Press(pressed, button), (150, 115));
        // Something lies over its middle: another point of it is pressed, never what lies there.
        boxes.Add(ground, half, half, Takes.Alone); Equal(boxes.Press(pressed, button) is { } at && !half.Has(at.X + .5, at.Y + .5) && button.Has(at.X, at.Y), true, "the press goes to what covers it");
        // A sheet over the window covers all, and one that lets the pointer through covers nothing.
        boxes.Add(-1, window, window, Takes.Nothing); Check(boxes.Press(pressed, button) != null, "what takes no press covers"); int sheet = boxes.Add(-1, window, window, Takes.Alone); Equal(boxes.Press(pressed, button), null, "pressed through a sheet");
        // What lies over everything is over what was drawn after it, and so is what stands in it.
        int top = boxes.Add(ground, button, button, Takes.Tells, true), within = boxes.Add(top, button, button, Takes.Alone); boxes.Add(-1, window, window, Takes.Alone); Equal(boxes.Press(within, button), (150, 115)); Equal(boxes.Press(sheet, button), null);
        // What is cut off is not there to be pressed, though its box says so; nor is what is out of the window.
        boxes = new ScreenBoxes(); int cut = boxes.Add(-1, button, button.And(new ScreenBox(0, 0, 120, 600)), Takes.Alone); Equal(boxes.At(150, 115), -1); Equal(boxes.Press(cut, button.And(new ScreenBox(0, 0, 120, 600))), (110, 115));
        Check(!new ScreenBox(790, 10, 890, 40).And(new ScreenBox(0, 0, 793, 600)).InSight && !new ScreenBox(900, 10, 990, 40).And(window).InSight, "outside the window is in sight");
        // A control that says itself which points are its own.
        boxes = new ScreenBoxes(); int round = boxes.Add(-1, button, button, Takes.Alone, own: (x, _) => x < 130); Equal(boxes.Press(round, button), (125, 115));
    }

    private static void PlacesThrough()
    {
        ScreenBox box = new(0, 0, 100, 40); var boxes = new ScreenBoxes(); int row = boxes.Add(-1, box, box, Takes.Alone), words = boxes.Add(row, box, box, Takes.Tells);
        Check(boxes.Reaches(row, 50, 20) && boxes.Reaches(words, 50, 20), "a row is not pressed through its words"); int field = boxes.Add(words, box, box, Takes.Alone); Check(!boxes.Reaches(row, 50, 20) && boxes.Reaches(field, 50, 20), "a press on a field in the row is the row's");
    }

    private static void PlacesTheList()
    {
        SeenControl one = PlacesOne("layer.Pieces", "locks", "Pieces \"1\" \u2192 2") with { Row = "protection.layer", Is = "closed", Focused = true, Enabled = false, On = true };
        string list = ControlList.Write(new[] { one, PlacesOne("under") with { Press = null }, new SeenControl("steps", "text", "says", new ScreenBox(0, 0, 9, 9)) }, [new SeenWindow(77, 1280, 720)], 4); JsonElement[] all = PlacesRead(list);
        Equal(all[0].GetRawText(), """{"name":"locks.layer.Pieces","row":"protection.layer","part":"locks","kind":"button","words":"Pieces \"1\" → 2","at":[10,20,100,30],"press":[60,35],"enabled":false,"focused":true,"on":true,"is":"closed"}""");
        Equal((all[1].TryGetProperty("press", out _), all[1].GetProperty("covered").GetBoolean(), all[2].TryGetProperty("covered", out _)), (false, true, false)); Check(list.Contains("\"process\":4,\"windows\":[[77,1280,720]]", StringComparison.Ordinal), list);
    }

    private static void PlacesChanges()
    {
        int puts = 0; var file = new ControlFile("x", (_, _) => puts++); int looks = Enumerable.Range(0, 1000).Count(i => file.Due(i / 1000.0)); Check(looks is >= 4 and <= 5, $"{looks} looks in a second");
        Check(file.Offer("a") && !file.Offer("a") && !file.Offer("a") && file.Offer("b") && file.Offer("a"), "a change was not written, or what did not change was"); Equal((puts, file.Count), (3, 3));
    }

    private static void PlacesWhole()
    {
        using var folder = new TestFolder(); string path = Path.Combine(folder.Path, "places.json"); var file = new ControlFile(path); string first = ControlList.Write(new[] { PlacesOne("a") }, [], 1), second = ControlList.Write(Enumerable.Range(0, 400).Select(i => PlacesOne("b" + i)).ToArray(), [], 1);
        Check(file.Offer(first), "the first list"); string stands = File.ReadAllText(path); using (JsonDocument read = JsonDocument.Parse(stands)) Equal((read.RootElement.GetProperty("format").GetString(), read.RootElement.GetProperty("n").GetInt32()), (ControlList.Format, 1));
        // Somebody holds the file: the old list stays whole, and the same list is written with the next look.
        using (var reader = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read)) { Check(!file.Offer(second), "written under a reader"); Equal(new StreamReader(reader).ReadToEnd(), stands); }
        Check(file.Offer(second), "a list that could not be written was forgotten"); using (JsonDocument read = JsonDocument.Parse(File.ReadAllText(path))) Equal((read.RootElement.GetProperty("n").GetInt32(), read.RootElement.GetProperty("places").GetArrayLength()), (2, 400));
        // What is in the folder at any time is a whole list or the one beside it.
        string? At(string name) => File.Exists(Path.Combine(folder.Path, name)) ? File.ReadAllText(Path.Combine(folder.Path, name)) : null; Equal(At("places.json.new"), null, "the one beside stays"); Equal(Directory.GetFiles(folder.Path).Length, 1);
    }
}
