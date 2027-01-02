using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// What stands in for the open solve and its engine on the page of the macros (P6MacrosUi): a library, the choice, the sockets, the roles, the copies of
// a macro and the rows that change them, in the forms that the engine writes. The copies are laid along the order of an orbit's places and not by the
// model's rotations, so nothing that it says of a place is true of the puzzle.
internal sealed class P6Solve : IMacroWindow
{
    internal sealed record Kept(int Orbit, int[] Shape, int Turns, string Note = "", (int Lit, int Colour)? Tile = null, string? Origin = null, string Sockets = "[]", string? Refusal = null, int Version = 1);
    private sealed class Refused(string code, string message) : Exception(message) { public string Code => code; }
    private const string Typed = """{"kind":"typed","phase":null,"entries":null,"label":null}""";

    public readonly SortedDictionary<string, Kept> Library = new(StringComparer.Ordinal);
    public readonly Dictionary<string, int> Roles = new();
    public readonly List<string> Sent = new(), Added = new(), Opened = new(), Written = new();
    public string Opening = "o1", Mode = "jumble_off"; public int State, Workspace; public int Pends { get; set; } public string? Refuses; public (string Name, int Version)? Taken;
    public MacroDesk Desk = null!; private readonly StripPlaces places; private readonly Dictionary<int, int[]> orbits = new(); private readonly Dictionary<string, int> begun = new(); private ulong calls; private (ulong, int)? slider;

    public P6Solve(StripPlaces places)
    {
        this.places = places;
        Library["corner cycle"] = new(34, [0, 5, 9], 14, "the one I use first in the last layer", (5, 1));
        Library["corner swap"] = new(34, [0, 17], 22, "", (9, 3), Sockets: """[{"slot":"target"},{"slot":"buffer_a"},{"slot":"buffer_b"}]""");
        Library["corner swap inverse"] = new(34, [0, 17], 22, "", (9, 2), """{"kind":"variant","phase":null,"entries":null,"label":null,"variant":{"record":"macro/corner swap","version":1,"transform":"inverse"}}""");
        foreach (var (name, orbit, shape, turns) in new (string, int, int[], int)[] { ("ring a", 33, [0, 5, 70], 9), ("ring b", 33, [0, 3], 41), ("edge triple", 33, [0, 1, 2], 1_240), ("lift", 30, [0, 40], 8), ("long transfer", 30, [0, 11, 12, 13], 24_016), ("face pair", 12, [0, 7], 62), ("face pair, other way", 12, [0, 9], 64), ("spin", 6, [0], 5), ("centre turn", 1, [0], 3) })
            Library[name] = new(orbit, shape, turns, Tile: name.Length % 3 == 0 ? null : (name.Length % 7 + 1, name.Length % MacroTiles.Colours));
        Library["from the solve"] = new(33, [0, 8], 31, "", (3, 3), """{"kind":"history","phase":null,"entries":{"first":70,"last":101},"label":null}""");
        Library["lost"] = new(30, [0], 6, Refusal: "`macro/lost` names a turn that this puzzle does not have");
        Roles["target"] = Of(34)[3]; Roles["buffer_a"] = Of(34)[40]; Roles["buffer_b"] = Of(34)[77];
    }

    // The desk of this solve with everything that shows it, as the adapter of the program makes them.
    public MacroWindow Shelves(Func<TokenSet> tokens)
    {
        Desk = new MacroDesk(this, new StencilPlaces(places.Orbit, Of, cell => Enumerable.Range(cell * CorePlaces.StickersPerCell, CorePlaces.StickersPerCell).Select(slot => places.Position(slot)).OfType<int>().ToArray()), PlaceNames.Position, () => System.Environment.TickCount64);
        return new MacroWindow(this, Desk, tokens);
    }

    public IEnumerable<int> Cells(int position) => places.Slots(position).Select(slot => slot / CorePlaces.StickersPerCell + 1);
    public int[] Of(int orbit) => orbits.TryGetValue(orbit, out int[]? known) ? known : orbits[orbit] = places.Positions(orbit).ToArray();
    private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
    public CommandReceipt Receipt() => new(1, "invoke", null, null, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, "solve", true, HistoryChange.None, null, 0,
        new HistoryPlace(null, null, 0, 0, null, null), new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = SolveMoment.Of(Opening, Revision.ToJsonString()) };
    public void Tell() => Desk.Take(Receipt());
    public void Turn() { State++; Tell(); }

    // ----- what it reads -----

    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => request.Read(Answer(request.Json), present);
    private string Answer(string request)
    {
        JsonObject asked = JsonNode.Parse(request)!.AsObject(); JsonNode? value = null, refused = null;
        try { value = Value(asked); } catch (Refused why) { refused = new JsonObject { ["code"] = why.Code, ["message"] = why.Message, ["passes"] = false }; }
        return new JsonObject { ["version"] = 1, ["read"] = asked["read"]!.DeepClone(), ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject { ["session"] = "solve", ["epoch"] = 1, ["order"] = State, ["generation"] = 1 }, ["refused"] = refused, ["value"] = value }.ToJsonString();
    }

    private static string? Name(JsonNode? macro) => macro?["record"]?.GetValue<string>()["macro/".Length..];
    private (string Name, Kept Macro) Named(JsonNode? macro)
    {
        string name = Name(macro) ?? throw new Refused("KN5:input.argument_form", "no macro is named");
        if (!Library.TryGetValue(name, out Kept? held)) throw new Refused("KN2:input.named_object_invalid", $"There is no macro `macro/{name}`.");
        return held.Version == (int)macro!["version"]! ? (name, held) : throw new Refused("KN5:stale.revision_changed", $"`macro/{name}` is at version {held.Version} now, not {macro["version"]}.");
    }

    private JsonNode Macro(string name)
    {
        Kept held = Library[name];
        return new JsonObject
        {
            ["origin"] = JsonNode.Parse(held.Origin ?? Typed), ["saved"] = null, ["ways"] = new JsonArray(), ["tile"] = held.Tile is var (lit, colour) ? new JsonObject { ["lit"] = lit, ["colour"] = colour } : null, ["note"] = held.Note, ["sockets"] = JsonNode.Parse(held.Sockets),
            ["effect"] = JsonNode.Parse($"[[{held.Orbit},{held.Shape.Length},{held.Shape.Length}]]"), ["pending"] = false, ["reference"] = new JsonObject { ["record"] = "macro/" + name, ["version"] = held.Version }, ["name"] = name,
            ["word"] = new JsonObject { ["alphabet"] = "full", ["length"] = held.Turns, ["literal"] = name }, ["refusal"] = held.Refusal == null ? null : new JsonObject { ["code"] = "KN2:input.named_object_invalid", ["message"] = held.Refusal },
        };
    }

    private JsonNode? Place(string role) => Roles.TryGetValue(role, out int at) ? new JsonObject { ["position"] = at, ["occupant"] = at } : null;

    private JsonNode? Value(JsonObject asked)
    {
        switch ((string)asked["read"]!)
        {
            case "macro.selected":
                bool stands = Taken is { } taken && Library.TryGetValue(taken.Name, out Kept? held) && held.Version == taken.Version;
                return new JsonObject { ["macro"] = stands ? Macro(Taken!.Value.Name) : null, ["refusal"] = Taken == null || stands ? null : new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = $"the macro `{Taken.Value.Name}` changed since it was chosen" } };
            case "macro.library":
                string after = (string?)asked["after"] ?? ""; int limit = (int)asked["limit"]!; string[] rest = Library.Keys.Where(name => string.CompareOrdinal("macro/" + name, after) > 0).ToArray(), page = rest.Take(limit).ToArray();
                return new JsonObject { ["macros"] = new JsonArray(page.Select(Macro).ToArray()), ["next"] = rest.Length > limit ? "macro/" + page[^1] : null };
            case "draft.phases":
                return new JsonObject { ["phases"] = new JsonArray(new[] { "Prepare", "Core", "Cleanup" }.Select(one => (JsonNode)new JsonObject { ["phase"] = one, ["record"] = "solving/draft/" + one.ToLowerInvariant(), ["notice"] = null, ["turns"] = 0, ["letters"] = new JsonArray(), ["refusal"] = null, ["parts"] = new JsonArray() }).ToArray()) };
            case "macro.word":
                var (word, macro) = Named(asked["macro"]); int from = (int)asked["after"]!, most = (int)asked["limit"]!;
                return new JsonObject { ["macro"] = asked["macro"]!.DeepClone(), ["alphabet"] = "full", ["length"] = macro.Turns, ["literal"] = word, ["next"] = from + most < macro.Turns ? from + most : null, ["turns"] = new JsonArray(Enumerable.Range(from, Math.Min(most, macro.Turns - from)).Select(at => Letter(0, at)).Select(letter => (JsonNode)new JsonObject { ["letter"] = letter, ["cell"] = (Math.Abs(letter) - 1) / 2, ["turn"] = letter > 0 ? "(0 1 2)" : "(0 2 1)" }).ToArray()) };
            case "solve.roles":
                JsonNode? target = Place("target"); if (target != null) (target["wanted"], target["wanted_at"], target["current"]) = (Roles["target"], Roles["target"], true);
                return new JsonObject { ["orbit"] = null, ["target"] = target, ["buffers"] = new JsonObject { ["a"] = Place("buffer_a"), ["b"] = Place("buffer_b") } };
            case "macro.places": return Places(asked);
            case "macro.placed": return Placed(asked);
            case var other: return More?.Invoke(asked) ?? throw new Refused("KN5:input.argument_form", "this page has no reading " + other);
        }
    }
    public Func<JsonObject, JsonNode?>? More { get; set; }

    // ----- the copies of a macro -----

    private static long Turns(Kept macro, int rotation) => rotation == 0 ? macro.Turns : macro.Turns + 2 * (rotation % 3);
    private static int Letter(int rotation, long at) => (int)((rotation * 31L + at * 7) % 1200 + 1) * (at % 2 == 0 ? 1 : -1);
    private int[] Through(Kept macro, int position)
    {
        int[] of = Of(macro.Orbit); int at = Array.IndexOf(of, position), n = of.Length;
        return at < 0 ? [] : macro.Shape.SelectMany(one => Enumerable.Range(0, Math.Max(1, StencilRequests.Rotations / n)).Select(k => ((at - one) % n + n) % n + k * n)).Order().ToArray();
    }
    private bool Works(JsonObject asked, string about) { string question = asked["macro"]!.ToJsonString() + about; int times = begun.GetValueOrDefault(question); if (times >= Pends) return false; begun[question] = times + 1; return true; }

    private JsonNode Places(JsonObject asked)
    {
        if (Mode != "jumble_off") throw new Refused("KN5:input.retained_tool_needs_jumble_off", Stencil.JumbleOn);
        int limit = (int)asked["limit"]!, position = (int)asked["at"]!["position"]!; int? after = (int?)asked["after"]; Kept macro = Named(asked["macro"]).Macro;
        if (Works(asked, "at" + position)) return new JsonObject { ["next"] = null, ["pending"] = true, ["places"] = new JsonArray() };
        int[] of = Of(macro.Orbit), all = Through(macro, position).Where(r => after == null || r > after).ToArray(), page = all.Take(limit).ToArray();
        return new JsonObject
        {
            ["next"] = all.Length > limit ? page[^1] : null, ["pending"] = false,
            ["places"] = new JsonArray(page.Select(r => (JsonNode)new JsonObject
            {
                ["holds"] = new JsonArray(new[] { "target", "buffer_a", "buffer_b" }.Where(role => Roles.TryGetValue(role, out int at) && macro.Shape.Any(one => of[(one + r) % of.Length] == at)).Select(role => (JsonNode)role).ToArray()),
                ["moves"] = new JsonArray(macro.Shape.Select((one, k) => (JsonNode)new JsonArray(of[(one + r) % of.Length], of[(macro.Shape[(k + 1) % macro.Shape.Length] + r) % of.Length])).ToArray()), ["rotation"] = r, ["turns"] = Turns(macro, r),
            }).ToArray()),
        };
    }

    private JsonNode Placed(JsonObject asked)
    {
        int rotation = (int)asked["rotation"]!; int? limit = (int?)asked["limit"]; int from = (int?)asked["after"] ?? 0; var (name, macro) = Named(asked["macro"]);
        if (Works(asked, "under" + rotation)) return new JsonObject { ["effect"] = null, ["letters"] = null, ["next"] = null, ["notice"] = null, ["pending"] = true, ["source"] = null, ["turns"] = null };
        int turns = (int)Turns(macro, rotation), end = Math.Min(turns, from + (limit ?? turns)); JsonNode effect = JsonNode.Parse($"[[{macro.Orbit},{macro.Shape.Length},{macro.Shape.Length}]]")!;
        if (limit == null && turns > StencilRequests.PartLimit) return new JsonObject { ["effect"] = effect, ["letters"] = null, ["next"] = null, ["notice"] = $"This copy has {turns} turns, which are too many for one answer. Ask for them in parts.", ["pending"] = false, ["source"] = null, ["turns"] = turns };
        int[] letters = Enumerable.Range(from, end - from).Select(at => Letter(rotation, at)).ToArray();
        return new JsonObject { ["effect"] = effect, ["letters"] = new JsonArray(letters.Select(one => (JsonNode)one).ToArray()), ["next"] = end < turns ? end : null, ["notice"] = null, ["pending"] = false, ["source"] = turns > StencilRequests.PartLimit || limit != null ? null : Source(name, letters), ["turns"] = turns };
    }

    // The text as word_source of rust/c600-command/src/recording.rs writes it.
    private static string Source(string name, int[] letters) => $"edition \"2026\";\nmodule copy requires [];\n\n# A copy of `macro/{name}`.\nexport command replay() -> record {{ base: Text, id: Text }} effects [preview] {{\n    let r = propose(word[{string.Join(", ", letters)}], target(\"operation.preview\"));\n    return record {{ base = receipt_base(r), id = receipt_id(r) }};\n}}\n";

    // ----- what it does -----

    public string? Prepare() => null;
    public bool Loose { get; set; }
    public int? Chosen { get; set; }

    public SentCall Send(string row, string args, UserEvent by)
    {
        Sent.Add(row + " " + args); ulong call = ++calls;
        if (Refuses is { } why) { Refuses = null; CommandReceipt refused = Receipt() with { Row = row, Outcome = CommandOutcome.Refused, Message = why, Job = call }; Desk.Take(refused); return new(SentState.Ended) { Receipt = refused }; }
        JsonObject asked = JsonNode.Parse(args)!.AsObject(); ulong? preview = null; string name = Name(asked["macro"]) ?? "";
        switch (row)
        {
            case "macro.select": Taken = (name, (int)asked["macro"]!["version"]!); break;
            case "macro.socket.set": Library[name] = Library[name] with { Sockets = asked["sockets"]!.ToJsonString() }; Workspace++; break;
            case "macro.metadata.set": JsonNode data = asked["metadata"]!; Library[name] = Library[name] with { Note = (string)data["note"]!, Tile = data["tile"] is { } tile ? ((int)tile["lit"]!, (int)tile["colour"]!) : null }; Workspace++; break;
            case "operation.preview": preview = 100 + call; slider = (preview.Value, 0); break;
            case "macro.compose": Workspace++; break;
            case "macro.variant.create":
                JsonNode how = asked["transform"]!; bool turned = how is JsonObject && how["rotation"] != null; string made = how is JsonValue ? name + " inverse" : turned ? $"{name} rotation {how["rotation"]}" : name + " reference", free = made;
                for (int n = 2; Library.ContainsKey(free); n++) free = $"{made} {n}";
                Library[free] = Library[name] with { Version = 1, Note = "", Origin = new JsonObject { ["kind"] = "variant", ["phase"] = null, ["entries"] = null, ["label"] = null, ["variant"] = new JsonObject { ["record"] = "macro/" + name, ["version"] = Library[name].Version, ["transform"] = how is JsonObject && !turned ? JsonNode.Parse("{\"reference\":[{\"letters\":[1]}]}") : how.DeepClone() } }.ToJsonString() };
                Workspace++; break;
            case LibraryModel.SaveRow: string saved = (string)asked["name"]!; Library[saved] = new(34, [0, 2], 6, Version: Library.TryGetValue(saved, out Kept? old) ? old.Version + 1 : 1); Workspace++; break;
            default: if (Does?.Invoke(row, asked) is not true) { CommandReceipt none = Receipt() with { Row = row, Outcome = CommandOutcome.Refused, Message = "this page does not carry out " + row, Job = call }; Desk.Take(none); return new(SentState.Ended) { Receipt = none }; } break;
        }
        CommandReceipt done = Receipt() with { Row = row, Preview = preview, Job = call }; Desk.Take(done); return new(SentState.Ended) { Receipt = done };
    }
    public Func<string, JsonObject, bool>? Does { get; set; }

    public string? Why(string row, string? argument) => null;
    public void Run(string row, string? argument, UserEvent by) { Sent.Add($"{row}({argument})"); if (Desk.Macros.Press(row, argument) is { Row: { } of, Args: { } args } press) Desk.Macros.Sent(press, Send(of, args, by)); }
    public string? Add(SolveMacro macro, UserEvent by) { if (macro.Refusal?.Why is { } why) return why; Added.Add(macro.Name); return null; }
    public string? Write(string name, string text) { Written.Add(name); return null; }
    public (bool Can, string? Change) Back => (Workspace > 0, Workspace > 0 ? "the last change" : null);
    public void TakeBack(UserEvent by) => Sent.Add("desk.undo");
    public void Open(ShelfKind kind, string key, UserEvent by) => Opened.Add($"{kind} {key}");
    public void Menu(string argument, Vector2 at) => Opened.Add("menu " + argument);
    // The views of the page: the places of an orbit go round in a spiral, in Local every second one of them.
    public ChromeFrame? Frame; public long Turned;
    private IEnumerable<(string Name, Rect2 Rect)> Boxes => new[] { Frame?.Global, Frame?.Local }.Where(view => view != null && view.IsVisibleInTree()).Select((view, n) => (view == Frame!.Global ? ViewChoice.Global : ViewChoice.Local, view!.Slot.GetGlobalRect()));
    public (long Seen, IReadOnlyList<StencilPane> Panes)? Views => Frame == null ? null : (HashCode.Combine(Turned, Boxes.Aggregate(0, (sum, box) => HashCode.Combine(sum, box.Rect))), Boxes.Select(box => new StencilPane(box.Name, box.Rect, orbits => Drawn(box.Name, box.Rect, orbits))).ToArray());
    private IEnumerable<StencilPoint> Drawn(string view, Rect2 box, IReadOnlySet<int>? which)
    {
        foreach (int orbit in which ?? Enumerable.Range(0, OrbitAtlas.Count).ToHashSet())
        {
            int[] all = places.Positions(orbit).ToArray(); double most = Math.Min(box.Size.X, box.Size.Y) * .42;
            for (int i = 0; i < all.Length; i++)
            {
                if (view == ViewChoice.Local && i % 2 == 1) continue;
                double angle = i * 2.399963 + Turned * .1 + orbit, away = most * Math.Sqrt((i + .5) / all.Length); yield return new(all[i], box.Position.X + box.Size.X / 2 + away * Math.Cos(angle), box.Position.Y + box.Size.Y / 2 + away * Math.Sin(angle), i);
            }
        }
    }
    public string? ViewAt(Vector2 at) => Covered || Frame?.OwnerAt(at) is not { Over: null, View: not null } ? null : Boxes.Where(box => box.Rect.HasPoint(at)).Select(box => box.Name).FirstOrDefault();
    public string? KeysView => Frame?.Choice.Last;
    public bool Covered => Frame?.OpenOverlay != null;
    public readonly List<string> Said = new();
    public void Say(string why) => Said.Add(why);

    public (ulong Preview, int Turn)? Slider { get => slider; set => slider = value; }
}
