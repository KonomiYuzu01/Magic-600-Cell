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
                return new JsonObject { ["phases"] = new JsonArray(new[] { "Prepare", "Core", "Cleanup" }.Select(one => (JsonNode)new JsonObject { ["phase"] = one, ["record"] = "solving/draft/" + one.ToLowerInvariant(), ["notice"] = null, ["turns"] = one == "Core" ? RowTurns : 0, ["letters"] = Row(one), ["refusal"] = null, ["parts"] = one == "Core" && RowTurns > 0 ? new JsonArray(new JsonObject { ["letters"] = Row(one) }) : new JsonArray() }).ToArray()) };
            case "macro.word":
                var (word, macro) = Named(asked["macro"]); int from = (int)asked["after"]!, most = (int)asked["limit"]!;
                return new JsonObject { ["macro"] = asked["macro"]!.DeepClone(), ["alphabet"] = "full", ["length"] = macro.Turns, ["literal"] = word, ["next"] = from + most < macro.Turns ? from + most : null, ["turns"] = new JsonArray(Enumerable.Range(from, Math.Min(most, macro.Turns - from)).Select(at => Letter(0, at)).Select(letter => (JsonNode)new JsonObject { ["letter"] = letter, ["cell"] = (Math.Abs(letter) - 1) / 2, ["turn"] = letter > 0 ? "(0 1 2)" : "(0 2 1)" }).ToArray()) };
            case "solve.roles":
                JsonNode? target = Place("target"); if (target != null) (target["wanted"], target["wanted_at"], target["current"]) = (Roles["target"], Roles["target"], true);
                return new JsonObject { ["orbit"] = null, ["target"] = target, ["buffers"] = new JsonObject { ["a"] = Place("buffer_a"), ["b"] = Place("buffer_b") } };
            case "reference.word": return new JsonObject { ["reference"] = Reference == null ? null : new JsonObject { ["word"] = JsonNode.Parse(Reference), ["turns"] = ReferenceWhy == null ? 3 : null, ["refusal"] = ReferenceWhy == null ? null : new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = ReferenceWhy } } };
            case "endgame.choices":
                int at = (int)asked["position"]!; int? orbit = places.Orbit(at); if (orbit is not { } inside || Buffers(inside).Contains(at)) throw new Refused("KN2:input.named_object_invalid", "a buffer is no place of a construction");
                return new JsonObject { ["family"] = (string)asked["family"]!, ["values"] = new JsonArray("x", "q"), ["orbit"] = inside, ["position"] = at, ["buffers"] = Numbers(Buffers(inside)), ["frames"] = "stand-in", ["frame"] = Numbers(places.Slots(at)), ["elements"] = new JsonArray(Elements(at).Select(one => (JsonNode)Numbers(one)).ToArray()) };
            case "endgame.word":
                JsonObject values = asked["parameters"]!.AsObject(); if (values["y"] is { } second && places.Orbit((int)second) != places.Orbit((int)values["x"]!)) throw new Refused("KN2:input.named_object_invalid", "y is in another orbit than x");
                int count = Turns(asked); return new JsonObject { ["letters"] = Numbers(Enumerable.Range(0, Math.Min(count, (int)asked["limit"]!)).Select(i => Letter(7, i))), ["next"] = count > (int)asked["limit"]! ? (int)asked["limit"]! : null, ["turns"] = count };
            case "endgame.values": return new JsonObject { ["values"] = new JsonArray(Values.Select(one => (JsonNode)new JsonObject { ["family"] = one.Key, ["parameters"] = JsonNode.Parse(one.Value) }).ToArray()) };
            case "macro.places": return Places(asked);
            case "macro.placed": return Placed(asked);
            case var other: return More?.Invoke(asked) ?? throw new Refused("KN5:input.argument_form", "this page has no reading " + other);
        }
    }
    public Func<JsonObject, JsonNode?>? More { get; set; }

    // ----- the reference, the last buffer, and the jobs that say something of macros -----

    public string? Reference, ReferenceWhy = null; public readonly SortedDictionary<string, string> Values = new(StringComparer.Ordinal); public readonly HashSet<int> Away = new();
    private static JsonArray Numbers(IEnumerable<int> some) => new(some.Select(one => (JsonNode)one).ToArray());
    private int[] Buffers(int orbit) => [Of(orbit)[0], Of(orbit)[1]];
    // Rounds and mirror rounds of the stickers of a place, which are no group of the puzzle.
    private IEnumerable<int[]> Elements(int at) { int n = places.Slots(at).Count(); return Enumerable.Range(0, n).SelectMany(k => new[] { 1, -1 }.Select(way => Enumerable.Range(0, n).Select(i => ((way * i + k) % n + n) % n).ToArray())).DistinctBy(one => string.Join(",", one)).OrderBy(one => string.Join(",", one.Select(i => i.ToString("00")))); }
    private static int Turns(JsonObject asked) => (string)asked["family"]! switch { "placement-star" => 36, "transfer" => 72, "buffer-a" => 108, _ => 288 };
    public bool? Home(int piece) => !Away.Contains(piece);

    // A job ends some frames after its press, or at Finish.
    public int Late = 12; private readonly List<(ulong Job, string Row, string Type, JsonNode Value, int Left)> jobs = new(); private readonly Dictionary<string, string> results = new();
    public void Pump() { for (int i = 0; i < jobs.Count; i++) jobs[i] = jobs[i] with { Left = jobs[i].Left - 1 }; foreach (var job in jobs.Where(one => one.Left <= 0).ToArray()) End(job); }
    public void Finish() { foreach (var job in jobs.ToArray()) End(job); }
    private void End((ulong Job, string Row, string Type, JsonNode Value, int Left) job)
    {
        jobs.Remove(job); string digest = "r" + job.Job; results[digest] = new JsonObject { ["type"] = job.Type, ["stale"] = false, ["value"] = job.Value }.ToJsonString();
        Desk.Take(Receipt() with { Row = job.Row, Job = job.Job, Command = "c" + job.Job, Request = "q" + job.Job, Result = (job.Type, digest) });
    }
    public string? Result(string command, string request, string digest) => results.GetValueOrDefault(digest);
    private JsonObject Side(JsonNode? macro) { var (name, held) = Named(macro); return new() { ["macro"] = macro!.DeepClone(), ["name"] = name, ["turns"] = held.Turns, ["literal"] = name, ["net_sha256"] = name, ["moved_pieces"] = held.Shape.Length, ["moved_stickers"] = held.Shape.Length, ["support"] = Support((held.Orbit, held.Shape.Length)), ["sockets"] = JsonNode.Parse(held.Sockets) }; }
    private static JsonArray Support(params (int Orbit, int Pieces)[] rows) => new(rows.Select(row => (JsonNode)new JsonObject { ["orbit"] = row.Orbit, ["stickers"] = row.Pieces, ["pieces"] = row.Pieces }).ToArray());
    // Every third name did not pass, and every fifth cannot be judged.
    private JsonObject Judged(JsonNode? macro, int i) { JsonObject side = Side(macro); string status = Library[Name(macro)!].Refusal != null ? "unchecked" : Name(macro) == "lift" ? "failed" : "passed"; (side["status"], side["code"], side["reason"]) = (status, status == "passed" ? null : "KN2:x", status == "passed" ? null : status == "failed" ? "the turns that were played are not the ones that the record names" : "it is a word of another puzzle"); return side; }
    private (string Type, JsonNode Value)? Job(string row, JsonObject asked)
    {
        switch (row)
        {
            case MacroChecks.CompareRow:
                var two = asked["macros"]!.AsArray().Select(Named).ToArray(); int[] moved = two.Select(one => one.Macro.Orbit).Distinct().Order().ToArray(); bool same = (two[0].Macro.Orbit, string.Join(",", two[0].Macro.Shape)) == (two[1].Macro.Orbit, string.Join(",", two[1].Macro.Shape)), undoes = same && two.Count(one => one.Name.EndsWith(" inverse", StringComparison.Ordinal)) == 1; same &= !undoes;
                return ("macro_comparison", new JsonObject { ["macros"] = new JsonArray(asked["macros"]!.AsArray().Select(one => (JsonNode)Side(one)).ToArray()), ["same_effect"] = same, ["undoes"] = undoes, ["same_turns"] = false, ["orbits"] = new JsonArray(moved.Select(orbit => (JsonNode)new JsonObject { ["orbit"] = orbit, ["same"] = same, ["undoes"] = undoes }).ToArray()) });
            case MacroChecks.CheckRow:
                JsonObject[] all = asked["macros"]!.AsArray().Select(Judged).ToArray(); int Count(string status) => all.Count(one => (string)one["status"]! == status);
                return ("macro_check", new JsonObject { ["macros"] = new JsonArray(all), ["passed"] = Count("passed"), ["failed"] = Count("failed"), ["unchecked"] = Count("unchecked") });
            case MacroChecks.VariantRow:
                JsonObject held = Judged(asked["macro"], 0); (held["expected_turns"], held["named"], held["of"], held["same_effect"], held["same_turns"], held["transform"]) = ((int)held["turns"]!, true, null, true, true, asked["transform"]!.DeepClone()); return ("reference_check", held);
            case LastBuffer.CheckRow:
                string family = (string)asked["family"]!; int orbit = places.Orbit((int)asked["parameters"]!["x"]!)!.Value;
                return ("endgame_check", new JsonObject { ["turns"] = Turns(asked), ["recipe"] = new JsonArray(new JsonObject { ["kind"] = "star", ["orbit"] = orbit, ["node"] = 3, ["sign"] = 1 }), ["pairs"] = new JsonArray(Enumerable.Range(0, 10).Select(i => (JsonNode)new JsonArray(i, i + 1)).ToArray()),
                    ["checks"] = new JsonObject { ["effect"] = true, ["nothing_moves"] = false, ["places_kept"] = family != "placement-star" }, ["collateral"] = family == "placement-star" ? Support((orbit - 1, 24), (-1, 2)) : Support() });
            default: return null;
        }
    }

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
    // How many turns stand in the steps.
    public int RowTurns; private JsonArray Row(string phase) => Numbers(Enumerable.Range(1, phase == "Core" ? RowTurns : 0));
    public bool Loose { get; set; }
    public int? Chosen { get; set; }

    public SentCall Send(string row, string args, UserEvent by)
    {
        Sent.Add(row + " " + args); ulong call = ++calls;
        if (Refuses is { } why) { Refuses = null; CommandReceipt refused = Receipt() with { Row = row, Outcome = CommandOutcome.Refused, Message = why, Job = call }; Desk.Take(refused); return new(SentState.Ended) { Receipt = refused }; }
        JsonObject asked = JsonNode.Parse(args)!.AsObject(); ulong? preview = null; string name = Name(asked["macro"]) ?? "";
        if (Job(row, asked) is var (type, told)) { jobs.RemoveAll(one => one.Row == row); jobs.Add((call, row, type, told, Late)); return new(SentState.Running, call); }
        switch (row)
        {
            case MacroChecks.KeepRow: Reference = asked["word"]!.ToJsonString(); Workspace++; break;
            case LastBuffer.ConfigureRow: Values[(string)asked["family"]!] = asked["parameters"]!.ToJsonString(); Workspace++; break;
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
