using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Window package P6, second half (P6.1, P6.2 and the models of P6.11 to P6.13 and P6.19 to P6.21): the desk that joins the library, the
// shelf, the sockets and the hand, without a frame.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP6DeskAll() => new (string, Action)[]
    {
        (nameof(P6DeskSaysWhereAMacroIsFrom), P6DeskSaysWhereAMacroIsFrom),
        (nameof(P6DeskSpeaksAsTheEngine), P6DeskSpeaksAsTheEngine),
        (nameof(P6DeskAsksOnceAFrameAndForTheHandFirst), P6DeskAsksOnceAFrameAndForTheHandFirst),
        (nameof(P6DeskKeysOfTheHand), P6DeskKeysOfTheHand),
        (nameof(P6DeskHasOneChosenMacro), P6DeskHasOneChosenMacro),
        (nameof(P6DeskKeepsNothingOfAnotherSolve), P6DeskKeepsNothingOfAnotherSolve),
        (nameof(P6DeskFillsSocketsByKeys), P6DeskFillsSocketsByKeys),
        (nameof(P6DeskLosesNoSocket), P6DeskLosesNoSocket),
        (nameof(P6DeskFindsEveryCopyThroughThePlaces), P6DeskFindsEveryCopyThroughThePlaces),
        (nameof(P6DeskPreviewsTheCopyThatItShows), P6DeskPreviewsTheCopyThatItShows),
        (nameof(P6DeskSocketsThatChangePreviewNothing), P6DeskSocketsThatChangePreviewNothing),
        (nameof(P6DeskSaysWhatHadNoPart), P6DeskSaysWhatHadNoPart),
        (nameof(P6DeskKeepsACopyAndFindsIt), P6DeskKeepsACopyAndFindsIt),
        (nameof(P6DeskKeepsOnlyWhatWasSeen), P6DeskKeepsOnlyWhatWasSeen),
        (nameof(P6DeskCombinesWhatIsMarked), P6DeskCombinesWhatIsMarked),
        (nameof(P6DeskAsksBeforeTheRowGoes), P6DeskAsksBeforeTheRowGoes),
        (nameof(P6DeskShowsTheSourceOfWhatIsShown), P6DeskShowsTheSourceOfWhatIsShown),
        (nameof(P6DeskActsOnTheMacroThatWasPressed), P6DeskActsOnTheMacroThatWasPressed),
        (nameof(P6DeskLosesNothingWithoutAWord), P6DeskLosesNothingWithoutAWord),
        (nameof(P6DeskRefusesNothingForEver), P6DeskRefusesNothingForEver),
        (nameof(P6DeskSaysWhatBecameOfTheLastPress), P6DeskSaysWhatBecameOfTheLastPress),
        (nameof(P6DeskSeesAChoiceMadeElsewhere), P6DeskSeesAChoiceMadeElsewhere),
        (nameof(P6DeskATurnRefusesNoPress), P6DeskATurnRefusesNoPress),
        (nameof(P6DeskWaitsForAChoiceThatRunsOn), P6DeskWaitsForAChoiceThatRunsOn),
        (nameof(P6DeskSaysAPressThatWentOutWentOut), P6DeskSaysAPressThatWentOutWentOut),
        (nameof(P6DeskSaysAKeepThatWasRefusedMeanwhile), P6DeskSaysAKeepThatWasRefusedMeanwhile),
        (nameof(P6DeskShownCopiesAreOfTheChosenMacro), P6DeskShownCopiesAreOfTheChosenMacro),
        (nameof(P6DeskEnterGoesOutUnderReceipts), P6DeskEnterGoesOutUnderReceipts),
        (nameof(P6DeskLaysWhatTheShelfDoesNotHave), P6DeskLaysWhatTheShelfDoesNotHave),
        (nameof(P6DeskLetsGoOfNothing), P6DeskLetsGoOfNothing),
        (nameof(P6DeskSaysTheKeepBesideThePreview), P6DeskSaysTheKeepBesideThePreview),
        (nameof(P6DeskKeepsTheChoiceMadeMeanwhile), P6DeskKeepsTheChoiceMadeMeanwhile),
        (nameof(P6DeskReadsAChoiceOfUnknownOutcome), P6DeskReadsAChoiceOfUnknownOutcome),
        (nameof(P6DeskLaysOnlyTheChosenMacro), P6DeskLaysOnlyTheChosenMacro),
        (nameof(P6DeskSelectsWhatWasKept), P6DeskSelectsWhatWasKept),
        (nameof(P6DeskKeepsBothSentences), P6DeskKeepsBothSentences),
        (nameof(P6DeskNoWordWeighs), P6DeskNoWordWeighs),
    };

    // The session as the desk sees it. P6Host lays the macros; this one has the library, the choice, the roles and the row of steps, and carries out the
    // rows as the command layer does: each by its own action, whose receipt the window has before the call comes back.
    private sealed class P6DeskHost : IMacroDeskHost
    {
        public readonly P6Host Engine;
        public readonly MacroDesk Desk;
        public readonly Dictionary<string, string> Sockets = new(), Origins = new(), Refusals = new(), Effects = new();
        public (string Name, long Version)? Taken;
        public readonly Dictionary<string, int> Row = new() { ["Prepare"] = 0, ["Core"] = 0, ["Cleanup"] = 0 };
        public readonly List<(string Row, string Args, UserEvent By)> Sent = new();
        // What the session answers to the next call: a refusal, or that it runs on, and then Ends sends the receipt.
        public string? Refuses, Busy, Shut; public bool Runs, Loses;
        public Action? Ends, Keys, Before;
        // A list that the tests change as an undo does, and how many of the library's macros a page has.
        public int Page = 50;
        // The kept reference, as the engine tells it.
        public string Reference = "null";
        private ulong calls;
        public ulong Calls => calls;
        public bool Loose { get; set; }
        public int? Chosen { get; set; }

        public P6DeskHost(int limit = StencilRequests.PageLimit)
        {
            Engine = new(limit) { Else = Value };
            Desk = new(this, new StencilPlaces(P6Host.OrbitOf, orbit => Enumerable.Range(P6Host.Orbits[orbit].First, P6Host.Orbits[orbit].Count).ToArray(),
                cell => P6Host.Orbits.SelectMany(one => Enumerable.Range(0, one.Value.Count).Where(at => at % 60 == cell % 60).Select(at => one.Value.First + at)).ToArray()), text => text.StartsWith('@') && int.TryParse(text[1..], out int at) ? at : null, () => Engine.Now, limit);
            Tell();
        }

        public CommandReceipt Receipt() => Engine.Receipt();
        public void Tell() => Desk.Take(Receipt());
        public void Turn() { Engine.State++; Tell(); }
        // Another part of the window, like the command palette, chooses a macro.
        public void Elsewhere(string name) { Taken = (name, Engine.Library[name].Version); Desk.Take(Receipt() with { Row = "macro.select" }); }
        public string Tile(string name) => Desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == name).Key;
        // Something else in the workspace changes, by another part of the window.
        public void Changes(Action change) { change(); Engine.Workspace++; Tell(); }
        public int Asked => Engine.Asked.Count;
        public string Last => Engine.Asked[^1];
        public IEnumerable<(string Row, string Args, UserEvent By)> Previews => Sent.Where(one => one.Row == "operation.preview");
        public P6DeskHost Frames(int count = 60, bool shelf = true, bool source = false) { while (count-- > 0) { Engine.Now += 16; Desk.Step(shelf, source, false); } return this; }
        public P6DeskHost Picks(string name) { string key = Desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == name).Key; Equal(Desk.Choose(key, P6Press), null); return Frames(4); }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => Engine.Read(request, present);
        public string? Prepare() { Action? keys = Keys; Keys = null; keys?.Invoke(); return Busy; }

        public SentCall Send(string row, string args, UserEvent by)
        {
            if (Shut is { } shut) { Shut = null; return new(SentState.NotSent, null, shut); }
            Sent.Add((row, args, by)); ulong call = ++calls; Action? before = Before; Before = null; before?.Invoke();
            if (Refuses is { } why) { Refuses = null; CommandReceipt refused = Receipt() with { Row = row, Outcome = CommandOutcome.Refused, Message = why, Job = call }; if (Runs) { Runs = false; Ends = () => Desk.Take(refused); return new(SentState.Running, call); } Desk.Take(refused); return new(SentState.Ended) { Receipt = refused }; }
            CommandReceipt Does()
            {
                JsonObject asked = JsonNode.Parse(args)!.AsObject(); string? Of(JsonNode? macro) => macro?["record"]?.GetValue<string>()["macro/".Length..]; ulong? preview = null;
                foreach (JsonNode? named in new[] { asked["macro"], asked["draft"]?["macro"] }.Concat(asked["operands"]?.AsArray() ?? [])) if (named?["version"] is { } version && Engine.Library[Of(named)!].Version != (long)version) throw new Exception("the engine would refuse an older version");
                switch (row)
                {
                    case "macro.select": Taken = (Of(asked["macro"])!, (long)asked["macro"]!["version"]!); break;
                    case "macro.socket.set": Sockets[Of(asked["macro"])!] = asked["sockets"]!.ToJsonString(); Engine.Workspace++; break;
                    case "operation.preview": preview = 100 + call; break;
                    case "macro.compose": Row["Core"] = asked["operands"]!.AsArray().Sum(one => (int)Engine.Library[Of(one)!].Turns); Engine.Workspace++; break;
                    case "macro.variant.create":
                        string of = Of(asked["macro"])!; JsonNode how = asked["transform"]!; bool turned = how is JsonObject turn && turn.ContainsKey("rotation");
                        string name = how is JsonValue ? of + " inverse" : turned ? $"{of} rotation {how["rotation"]}" : of + " reference", free = name;
                        for (int n = 2; Engine.Library.ContainsKey(free); n++) free = $"{name} {n}";
                        Engine.Library[free] = Engine.Library[of] with { Version = 1, Turns = turned ? P6Host.Turns(Engine.Library[of], (int)how["rotation"]!) : Engine.Library[of].Turns + 2 * (how is not JsonObject ? 0 : how["reference"]!["recipe"] is { } recipe ? recipe[0]!["moves"]!.AsArray().Count : Engine.Library[Of(how["reference"])!].Turns) };
                        Origins[free] = $"{{\"kind\":\"variant\",\"phase\":null,\"entries\":null,\"label\":null,\"variant\":{{\"record\":\"macro/{of}\",\"version\":{asked["macro"]!["version"]},\"transform\":{(how is JsonObject && !turned ? "{\"reference\":[{\"letters\":[1]}]}" : how.ToJsonString())}}}}}";
                        Engine.Workspace++; break;
                    default: throw new Exception("another row: " + row);
                }
                CommandReceipt done = Receipt() with { Row = row, Preview = preview, Job = call }; Desk.Take(done); return done;
            }
            if (Runs) { Runs = false; Ends = () => Does(); return new(SentState.Running, call); }
            // The call was carried out, and its receipt is lost.
            if (Loses) { Loses = false; Taken = (JsonNode.Parse(args)!["macro"]!["record"]!.GetValue<string>()["macro/".Length..], 1); return new(SentState.Ended); }
            return new(SentState.Ended) { Receipt = Does() };
        }

        private JsonObject Macro(string name)
        {
            P6Macro held = Engine.Library[name];
            return new JsonObject
            {
                ["origin"] = JsonNode.Parse(Origins.GetValueOrDefault(name) ?? "{\"kind\":\"typed\",\"phase\":null,\"entries\":null,\"label\":null}"), ["saved"] = null, ["ways"] = new JsonArray(), ["tile"] = null, ["note"] = "", ["sockets"] = JsonNode.Parse(Sockets.GetValueOrDefault(name) ?? "[]"),
                ["effect"] = JsonNode.Parse(Effects.GetValueOrDefault(name) ?? $"[[{held.Orbit},{held.Shape.Length},{held.Shape.Length}]]"), ["pending"] = false, ["reference"] = new JsonObject { ["record"] = "macro/" + name, ["version"] = held.Version }, ["name"] = name,
                ["word"] = new JsonObject { ["alphabet"] = "full", ["length"] = held.Turns, ["literal"] = name }, ["refusal"] = Refusals.TryGetValue(name, out string? why) ? new JsonObject { ["code"] = "KN2:input.named_object_invalid", ["message"] = why } : null,
            };
        }

        private string Value(JsonObject asked)
        {
            static JsonNode? Place(int? at) => at is { } place ? new JsonObject { ["position"] = place, ["occupant"] = place } : null; int? Role(string role) => Engine.Roles.TryGetValue(role, out int at) ? at : null;
            switch ((string)asked["read"]!)
            {
                case "macro.selected":
                    bool stands = Taken is { } taken && Engine.Library.TryGetValue(taken.Name, out P6Macro? held) && held.Version == taken.Version;
                    return new JsonObject { ["macro"] = stands ? Macro(Taken!.Value.Name) : null, ["refusal"] = Taken == null || stands ? null : new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "the macro changed since it was chosen" } }.ToJsonString();
                case "macro.library":
                    string after = (string?)asked["after"] ?? ""; string[] rest = Engine.Library.Keys.Where(name => string.CompareOrdinal("macro/" + name, after) > 0).Order(StringComparer.Ordinal).ToArray(), page = rest.Take(Page).ToArray();
                    return new JsonObject { ["macros"] = new JsonArray(page.Select(name => (JsonNode)Macro(name)).ToArray()), ["next"] = rest.Length > Page ? "macro/" + page[^1] : null }.ToJsonString();
                case "draft.phases":
                    return new JsonObject { ["phases"] = new JsonArray(Row.Select(one => (JsonNode)new JsonObject { ["phase"] = one.Key, ["record"] = "solving/draft/" + one.Key.ToLowerInvariant(), ["notice"] = null, ["turns"] = one.Value, ["letters"] = new JsonArray(Enumerable.Repeat(1, one.Value).Select(letter => (JsonNode)letter).ToArray()), ["refusal"] = null,
                        ["parts"] = one.Value == 0 ? new JsonArray() : new JsonArray(new JsonObject { ["letters"] = new JsonArray(Enumerable.Repeat(1, one.Value).Select(letter => (JsonNode)letter).ToArray()) }) }).ToArray()) }.ToJsonString();
                case "solve.roles":
                    JsonNode? target = Place(Role("target")); if (target != null) (target["wanted"], target["wanted_at"], target["current"]) = (1, null, true);
                    return new JsonObject { ["orbit"] = null, ["target"] = target, ["buffers"] = new JsonObject { ["a"] = Place(Role("buffer_a")), ["b"] = Place(Role("buffer_b")) } }.ToJsonString();
                case "reference.word": return $"{{\"reference\":{Reference}}}";
                default: throw new Exception("another reading: " + asked.ToJsonString());
            }
        }
    }

    // A desk with a library that is read, and "one" chosen.
    private static P6DeskHost P6DeskOpen(Action<P6DeskHost>? with = null, int limit = StencilRequests.PageLimit)
    {
        var host = new P6DeskHost(limit); host.Engine.Library["two"] = new(1, 8, [0, 3], 9); host.Engine.Library["three"] = new(1, 12, [0], 5); with?.Invoke(host);
        host.Frames(8); host.Picks("one"); host.Sent.Clear(); Equal((host.Desk.Macros.List.Whole, host.Desk.Sockets.Macro?.Name, host.Desk.Shelf.At?.Macro.Name), (true, (string?)"one", (string?)"one")); return host;
    }
    private const string P6Three = "[{\"slot\":\"target\"},{\"slot\":\"buffer_a\"},{\"slot\":\"buffer_b\"}]";

    // P6.2. The form is the engine's (rust/c600-command/src/layer/library.rs, library_origin, and variants.rs, told).
    private static void P6DeskSaysWhereAMacroIsFrom()
    {
        string engine = Repo("rust/c600-command/src/layer/library.rs"), made = Repo("rust/c600-command/src/layer/variants.rs");
        foreach (string word in new[] { "\"solve_history\"", "\"variant\"" }) Check(engine.Contains(word, StringComparison.Ordinal), "the engine has no kind " + word);
        foreach (string word in new[] { "const ROTATION: &str = \"rotation\";", "const REFERENCE: &str = \"reference\";", "(\"record\", Value::String(self.of.record.clone()))", "(\"version\", Value::Int(self.of.version as i64))", "TRANSFORM: &str = \"transform\"" }) Check(made.Contains(word, StringComparison.Ordinal), "the engine has another form: " + word);
        (_, SolveMoment at, string answer) = K2ReadCase("library first"); SolveRequest<SolveLibraryPage> request = SolveRequests.Library(3);
        SolveMacro Told(string origin) { JsonNode whole = JsonNode.Parse(answer)!; whole["value"]!["macros"]![0]!["origin"] = JsonNode.Parse(origin); return ((SolveTold<SolveLibraryPage>)request.Read(whole.ToJsonString(), at)).Value.Macros[0]; }
        string Variant(string transform, string kind = "variant", string label = "null") => $$$"""{"kind":"{{{kind}}}","phase":null,"entries":null,"label":{{{label}}},"variant":{"record":"macro/ring","version":3,"transform":{{{transform}}}}}""";
        string Words(SolveMacro macro) => SolveMacroWords.Detail(macro with { Word = null, Saved = null, Refusal = null, Version = 1 }, null);
        foreach ((string origin, string words) in new[]
        {
            (Variant("\"inverse\""), "the inverse of ring"), (Variant("""{"rotation":512}"""), "ring under rotation 512"), (Variant("""{"rotation":0}"""), "ring under rotation 0"),
            (Variant("""{"reference":[{"letters":[5,-8]}]}"""), "ring after a reference word"), (Variant("""{"reference":[]}"""), "ring after a reference word"),
            // A program's word stays one when it is turned, and both are said.
            (Variant("\"inverse\"", "program", """{"classes":["built_in"]}"""), "made by a program · the inverse of ring"), (Variant("""{"rotation":7199}""", "imported"), "imported · ring under rotation 7199"),
            // What came into a practice copy has its entries there and not here: no number of one is said, which would name another step.
            ("""{"kind":"solve_history","phase":null,"entries":{"first":7,"last":9},"label":null}""", "from the history of the solve"),
            ("""{"kind":"history","phase":null,"entries":{"first":7,"last":9},"label":null}""", "from entries 7 to 9 of the history"),
            // A way that this window does not know is no other one, and the library is read all the same.
            (Variant("\"mirror\""), MacroFiles.UnknownSource), (Variant("""{"rotation":7200}"""), MacroFiles.UnknownSource), (Variant("""{"rotation":-1}"""), MacroFiles.UnknownSource), (Variant("""{"rotation":1,"reference":[]}"""), MacroFiles.UnknownSource), (Variant("""{"rotation":1.5}"""), MacroFiles.UnknownSource),
            ("""{"kind":"variant","phase":null,"entries":null,"label":null}""", MacroFiles.UnknownSource), ("""{"kind":"elsewhere","phase":null,"entries":null,"label":null}""", MacroFiles.UnknownSource),
        })
            Equal(Words(Told(origin)), words + " · version 1", origin);
        Equal(Told(Variant("""{"rotation":512}""")).Origin!.Variant, new SolveVariant("macro/ring", 3, VariantWay.Rotation, 512));
        // The shelf says it on the tile, and names nobody as its maker but the solver.
        var shelf = new Shelf(); shelf.Take("o1", P6Page(P6Of("a", 5, 6) with { Origin = Told(Variant("\"inverse\"")).Origin })); Check(shelf.Rows[0].Tiles[0].Tip.Contains("the inverse of ring", StringComparison.Ordinal), shelf.Rows[0].Tiles[0].Tip); Equal(Shelf.Maker(shelf.Rows[0].Tiles[0].Macro), null);
    }

    // The rows, words and limits that the desk sends stand in the engine's own files.
    private static void P6DeskSpeaksAsTheEngine()
    {
        string compose = Repo("rust/c600-command/src/layer/compose.rs"), variants = Repo("rust/c600-command/src/layer/variants.rs"), making = Repo("rust/c600-command/tests/making.rs"), recording = Repo("rust/c600-command/src/recording.rs");
        Check(compose.Contains($"pub const COMPOSE: &str = \"{MacroCombine.Row}\";") && compose.Contains($"pub const OPERANDS: usize = {MacroCombine.Most};") && variants.Contains($"pub const CREATE: &str = \"{MacroKeeps.Row}\";"), "the engine has other rows or limits");
        foreach (string how in new[] { "(\"inverse\", _)", "(\"concat\", 2..)", "(\"conjugate\", 2) => Ok([words, back[..1].to_vec()].concat())", "(\"commutator\", 2)" }) Check(compose.Contains(how, StringComparison.Ordinal), "the engine composes another way: " + how);
        // R^-1 M R, not shortened: so many turns are said before the press.
        Check(making.Contains("assert_eq!(f.saved(\"m reference\").letters, [8, -5, 1, 3, 5, -8]);", StringComparison.Ordinal), "the engine has another copy after a reference word");
        // The form of the source that the test's host gives (P6Host.Source).
        foreach (string line in new[] { "let r = propose(word[{}], target(\\\"operation.preview\\\"));", "let mut line = String::from(\"# \");" }) Check(recording.Contains(line, StringComparison.Ordinal), "the engine writes another source: " + line);
        foreach (string name in new[] { "inverse", "rotation", "reference" }) Check(variants.Contains($"\"{name}\"") || name == "inverse" && Repo("rust/c600-command/src/layer/solving.rs").Contains("INVERSE: &str = \"inverse\""), name);
    }

    // P6.1. One reading a frame at the most, for the hand first, and none while a key is on its way.
    private static void P6DeskAsksOnceAFrameAndForTheHandFirst()
    {
        var host = new P6DeskHost(3); for (int k = 0; k < 120; k++) host.Engine.Library["m" + k.ToString("d3")] = new(1, 6, [k], 3); host.Page = 20; host.Sockets["one"] = P6Three; host.Engine.Roles["target"] = 1044;
        void Frame(bool waits = false) { int before = host.Asked; host.Engine.Now += 16; host.Desk.Step(true, true, waits); Check(host.Asked - before <= (waits ? 0 : 1), $"{host.Asked - before} readings in one frame"); }
        for (int k = 0; k < 40; k++) Frame(); Check(host.Desk.Macros.List.Whole && host.Desk.Shelf.Rows.Sum(row => row.Tiles.Count) == 121, "a macro is missing on the shelf"); host.Desk.Choose(host.Desk.Shelf.Rows[0].Tiles.First(tile => tile.Macro.Name == "one").Key, P6Press);
        for (int k = 0; k < 10; k++) Frame(); int quiet = host.Asked; for (int k = 0; k < 60; k++) Frame(); Equal(host.Asked, quiet, "it asks although nothing changed");
        // All of it is due at once, and the hand is asked for first, then the roles, then the library.
        host.Desk.Lay(P6Key); host.Turn(); host.Changes(() => { }); host.Engine.Asked.Clear(); for (int k = 0; k < 30; k++) Frame();
        string[] kinds = host.Engine.Asked.Select(one => (string)JsonNode.Parse(one)!["read"]!).Distinct().ToArray(); Equal(string.Join(" ", kinds.Take(3)), "macro.places solve.roles macro.selected", "another order"); Check(kinds.Contains("macro.library") && kinds.Contains("draft.phases"), string.Join(" ", kinds));
        // While the engine works on the place, the rest is read all the same.
        host = new P6DeskHost(); host.Frames(6); host.Picks("one"); host.Engine.Pends = int.MaxValue; host.Desk.Lay(P6Key); host.Changes(() => host.Engine.Library["new"] = new(1, 6, [0], 3)); host.Frames(20); Check(host.Desk.Shelf.Rows[0].Tiles.Any(tile => tile.Macro.Name == "new") && host.Desk.Stencil.Waits, "a place that is worked out holds up the library");
        // A key on its way, or a turn that moves: nothing is asked.
        host.Turn(); for (int k = 0; k < 20; k++) Frame(waits: true); int asked = host.Asked; host.Engine.Now += 100; host.Desk.Step(true, true, false); Equal(host.Asked, asked + 1);
    }

    // P6.1. The keys of the hand, with the numbers of the cells.
    private static void P6DeskKeysOfTheHand()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; UserEvent up = UserEvent.Key("PageDown");
        foreach (HandKey key in Enum.GetValues<HandKey>()) Check(!desk.Key(key, "global", up), "a key is taken with nothing in hand"); Check(!desk.Type('5'), "a letter is taken with nothing in hand");
        Equal(desk.Lay(P6Key), null); host.Frames(4); Equal(desk.Stencil.Place, 1000); int first = desk.Stencil.Shown!.Rotation;
        Check(desk.Key(HandKey.Next, "global", up) && desk.Key(HandKey.Before, "global", up) && desk.Key(HandKey.Next, "global", up), "the copies"); host.Frames(3); Equal(desk.Stencil.Shown!.Rotation, host.Engine.Through("one", 1000)[1]); Check(first != desk.Stencil.Shown.Rotation, "the same copy");
        // A number names a cell. Enter goes there and lets nothing go; the next Enter does.
        Check(desk.Type('c') && desk.Type('1') && desk.Type('2') && !desk.Type('x') && !desk.Type('C') && desk.Line.EndsWith("cell C12", StringComparison.Ordinal), desk.Line); Check(desk.Key(HandKey.Rub, "global", P6Enter), "Backspace"); Equal(desk.Typed, "C1"); desk.Type('0');
        desk.Key(HandKey.Enter, "global", P6Enter); Equal((desk.Stencil.Place, desk.Typed, desk.Stencil.InHand), ((int?)1009, "", true)); host.Frames(6); Equal(host.Sent.Count, 0, "the number of a cell lets the macro go");
        foreach (char digit in "6001") desk.Type(digit); Equal(desk.Typed, "600", "a cell has three digits"); desk.Key(HandKey.Enter, "global", P6Enter); Equal(desk.Stencil.Place, 1059);
        foreach (char digit in "601") desk.Type(digit); desk.Key(HandKey.Enter, "global", P6Enter); Equal((desk.Typed, desk.Stencil.Why, desk.Stencil.Place, desk.Stencil.InHand), ("601", (string?)CapNaming.BadCap, (int?)1059, true), "a cell that is none");
        // Esc takes the number first and the macro after it; a key that is held down does nothing twice.
        Check(desk.Key(HandKey.Esc, "global", up) && desk.Typed == "" && desk.Stencil.InHand && desk.Key(HandKey.Esc, "global", up, echo: true) && desk.Stencil.InHand, "Esc puts the macro back with the number"); host.Frames(5);
        desk.Key(HandKey.Enter, "global", P6Enter, echo: true); host.Frames(5); Equal((desk.Stencil.InHand, host.Sent.Count), (true, 0), "a held Enter lets it go"); int shown = desk.Stencil.Shown!.Rotation;
        desk.Type('7'); desk.Key(HandKey.Left, "global", up); Equal(desk.Typed, "", "a number that is left behind"); desk.Key(HandKey.Right, "global", up); host.Frames(4); shown = desk.Stencil.Shown!.Rotation; desk.Key(HandKey.Enter, "global", P6Enter); host.Frames(5);
        Equal(host.Previews.Single(), ("operation.preview", StencilRequests.Recipe(host.Engine.Letters("one", shown)), P6Enter)); Equal(desk.Previewed is var copy ? (copy!.Macro.Name, copy.Rotation, copy.Turns) : default, ("one", shown, P6Host.Turns(host.Engine.Library["one"], shown)));
        // Each end takes what was typed with it, and nothing goes out.
        foreach (Action<P6DeskHost> end in new Action<P6DeskHost>[] { of => of.Desk.Away(), of => of.Desk.Key(HandKey.Esc, "", up), of => { of.Engine.Mode = "jumble_on"; of.Tell(); }, of => { of.Engine.Opening = "o2"; of.Tell(); }, of => of.Desk.Close() })
        {
            host = P6DeskOpen(); host.Desk.Lay(P6Key); host.Frames(3); host.Desk.Type('5'); end(host); if (host.Desk.Stencil.InHand) end(host);
            Equal((host.Desk.Stencil.InHand, host.Desk.Typed, host.Desk.Line), (false, "", "")); host.Frames(20); Equal(host.Sent.Count, 0);
        }
        // With Jumble on it is not taken in hand, and says so.
        host = P6DeskOpen(); host.Engine.Mode = "jumble_on"; host.Tell(); host.Frames(3); Equal(host.Desk.Lay(P6Key), Stencil.JumbleOn); Equal(host.Desk.Why, Stencil.JumbleOn);
    }

    // P6.1. The shelf, the sockets and the source are of the macro that the engine has as the chosen one.
    private static void P6DeskHasOneChosenMacro()
    {
        P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Effects["one"] = "[[6,3,3],[8,1,1]]"; }); MacroDesk desk = host.Desk; string At() => $"{desk.Shelf.At?.Macro.Name} {desk.Sockets.Macro?.Name} {desk.Source.Of?.Macro.Name}";
        Equal(At(), "one one one"); host.Picks("two"); Equal(At(), "two two two"); Equal(host.Sent.Single(), ("macro.select", "{\"macro\":{\"record\":\"macro/two\",\"version\":1}}", P6Press));
        // The same macro in another row is the same choice, and nothing goes out.
        host.Picks("one"); host.Sent.Clear(); string other = desk.Shelf.Rows.SelectMany(row => row.Tiles).Last(tile => tile.Macro.Name == "one").Key; Check(desk.Shelf.At!.Key != other, "the macro stands in one row"); desk.Choose(other, P6Press); host.Frames(4); Equal((desk.Shelf.At?.Key, host.Sent.Count), ((string?)other, 0));
        // Arrows choose too. A filter hides the tile, and the choice stands.
        desk.Shelf.Find("one"); desk.Shelf.Find(""); Equal(desk.Move(0, 1, P6Key), null); host.Frames(4); Equal(At(), "three three three"); desk.Shelf.Find("two"); host.Frames(4); Equal((desk.Shelf.At?.Key, desk.Sockets.Macro?.Name, host.Taken?.Name), ((string?)null, (string?)"three", (string?)"three")); desk.Shelf.Find(""); host.Frames(2); Equal(At(), "three three three");
        // The engine refuses, or another part of the window chooses: the desk shows what the engine has.
        host.Refuses = "it is not possible now"; string two = desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "two").Key; Equal(desk.Choose(two, P6Press), "it is not possible now"); host.Frames(4); Equal(At(), "three three three"); host.Taken = ("two", 1); host.Changes(() => { }); host.Frames(4); Equal(At(), "two two two");
        // The call does not go out at all, and no receipt comes: the same.
        host.Shut = "the session is closing"; Equal(desk.Choose(desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "one").Key, P6Press), "the session is closing"); host.Frames(4); Equal(At(), "two two two");
        // Another part chooses a macro whose tile a filter hides: the tile of the one before is not the chosen one any more.
        desk.Shelf.Find("two"); host.Taken = ("one", 1); host.Changes(() => { }); host.Frames(4); Equal((desk.Shelf.At, desk.Sockets.Macro?.Name), ((ShelfTile?)null, (string?)"one")); desk.Shelf.Find(""); host.Frames(2); Equal(At(), "one one one");
        // A new version of it: what is plugged in stays to be seen, nothing is done with it, and it can be opened again.
        host.Picks("one"); desk.Sockets.Plug("target", 1005); host.Sent.Clear(); host.Changes(() => host.Engine.Library["one"] = host.Engine.Library["one"] with { Version = 2 }); host.Frames(6); Equal(desk.Sockets.Gone, "one is at version 2 now, not 1. Open it again."); Equal(desk.Preview(P6Press), desk.Sockets.Gone); Equal(desk.Alone(P6Press), desk.Sockets.Gone); Equal(desk.Offer(KeepWay.Inverse).Why, desk.Sockets.Gone); Equal(desk.Add(SocketKind.Frame, P6Press), desk.Sockets.Gone); Equal(desk.Source.Of, null, "the source of an older version"); Equal(host.Sent.Count, 0);
        host.Picks("one"); Equal((desk.Sockets.Gone, desk.Sockets.Macro!.Version, desk.Sockets.Place(SocketKind.Target), desk.Source.Of!.Macro.Version), ((string?)null, 2L, (int?)1005, 2L));
        host.Changes(() => host.Engine.Library.Remove("one")); host.Frames(6); Equal(desk.Sockets.Gone, "one is not in the library any more.");
    }

    private static void P6DeskKeepsNothingOfAnotherSolve()
    {
        foreach (bool closes in new[] { false, true })
        {
            P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; of.Row["Core"] = 4; }); MacroDesk desk = host.Desk; desk.Tab(1); desk.Mark(); host.Picks("two"); desk.Alone(P6Press); Check(desk.Previewed != null && desk.Kept != null, "no copy"); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); Check(desk.Keeps.Runs, "nothing is kept"); host.Frames(20); host.Picks("one"); desk.Tab(1); desk.Combine(Composition.Inverse, P6Press); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); Check(desk.Asked != null && desk.Keeps.Runs && desk.Socket != null, "nothing to forget"); host.Sent.Clear();
            if (closes) desk.Close(); else { host.Taken = null; host.Engine.Opening = "o2"; host.Engine.Roles.Clear(); host.Tell(); }
            Equal((desk.Asked, desk.Previewed, desk.Kept, desk.Keeps.Runs, desk.Socket, desk.Sockets.Macro, desk.Source.Of, desk.Why, desk.Told, desk.Copies.Macro, desk.Macros.MarkedCount, desk.Shelf.Rows.Count), (null, null, null, false, null, null, null, null, null, null, 0, 0), "something of the solve before"); host.Frames(30, source: true); Equal(host.Sent.Count, 0);
        }
        // Also where it goes under a call.
        P6DeskHost under = P6DeskOpen(); under.Keys = () => { under.Engine.Opening = "o2"; under.Tell(); }; under.Desk.Keep(under.Desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); under.Frames(20); Equal(under.Sent.Count, 0, "a macro of the solve before is kept in this one");
        under = P6DeskOpen(); under.Desk.Keep(under.Desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); under.Keys = () => { under.Engine.Opening = "o2"; under.Tell(); }; under.Frames(20); Equal((under.Sent.Count, under.Desk.Keeps.Runs), (0, false));
    }

    // P6.11. Tab to a socket, Enter for the chosen piece, and a value by its type.
    private static void P6DeskFillsSocketsByKeys()
    {
        P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = "[{\"slot\":\"target\"},{\"slot\":\"value\",\"name\":\"times\",\"type\":\"Nat\"},{\"slot\":\"target_frame\"}]"; of.Engine.Roles["target"] = 1044; }); MacroDesk desk = host.Desk; SocketRow Row() => desk.Sockets.Rows.Single(row => row.Name == desk.Socket);
        Equal((desk.Socket, desk.Enter()), ((string?)null, (string?)Sockets.NotIts)); Check(desk.Tab(1) && desk.Socket == "target" && desk.Tab(1) && desk.Socket == "times" && desk.Tab(1) && desk.Socket == "target_frame" && !desk.Tab(1) && desk.Socket == null && desk.Tab(-1) && desk.Socket == "target_frame", "the order of the sockets");
        desk.At("target"); Equal((Row().ByRole, Row().Stands), (true, PlaceNames.Place(1044))); Equal(desk.Enter(), SolveStrip.ChooseFirst); host.Chosen = 1012; Equal(desk.Enter(), null); Equal((Row().ByRole, Row().Stands), (false, PlaceNames.Place(1012)));
        // What is typed goes before the chosen piece, and a wrong name changes nothing.
        desk.Sockets.Type("target", "@nowhere"); Equal(desk.Enter(), Sockets.NoPlace); Equal(Row().Stands, PlaceNames.Place(1012)); desk.Sockets.Type("target", "@1050"); Equal(desk.Enter(), null); Equal(Row().Stands, PlaceNames.Place(1050)); desk.Sockets.Type("target", ""); Equal(desk.Enter(), null); Equal((Row().ByRole, Row().Stands), (true, PlaceNames.Place(1044)), "an empty field gives the socket back to its role");
        // A value says what it takes, and a wrong one is not taken. No piece goes there.
        desk.At("times"); Equal(desk.Enter(), SocketValue.Takes(SocketType.Nat)); Equal(Row().Script, null, "the chosen piece is a value"); desk.Sockets.Type("times", "-3"); Equal(desk.Enter(), SocketValue.Takes(SocketType.Nat)); Equal((Row().Script, Row().Typed), ((string?)null, (string?)"-3")); desk.Sockets.Type("times", "3"); Equal(desk.Enter(), null); Equal(Row().Script, "3");
        // P6.12: the same sockets are the parameters over the source, and what changes in one shows there.
        Equal(desk.Sockets.Parameters, $"target = {PlaceNames.Place(1044)}, times: Nat = 3, target_frame"); desk.Sockets.Plug("target", 1012); desk.Sockets.Type("times", ""); desk.Enter(); Equal(desk.Sockets.Parameters, $"target = {PlaceNames.Place(1012)}, times: Nat, target_frame"); desk.Sockets.Type("times", "3"); desk.Enter();
        desk.At("target_frame"); Equal(desk.Enter(), Sockets.NoFrame); Equal(host.Sent.Count, 0, "what is plugged in goes out");
        // The socket is taken away, and the keys are at none.
        desk.At("times"); desk.Remove("times", P6Enter); host.Frames(4); Equal((desk.Socket, desk.Sockets.Rows.Count), ((string?)null, 2));
    }

    // P6.12. Each change goes out as the whole list. Never: a change is made of a list that the engine has no more, so that a socket is lost.
    private static void P6DeskLosesNoSocket()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; string Kept() => string.Join(" ", SocketForm.Read(JsonDocument.Parse(host.Sockets.GetValueOrDefault("one") ?? "[]").RootElement).Select(one => one.Name));
        Equal(desk.Add(SocketKind.Target, P6Press), null); Equal(desk.Add("times", SocketType.Nat, P6Press), MacroDesk.SocketsRead, "the next change is made of the list before"); Equal(Kept(), "target"); host.Frames(3); Equal(desk.Add("times", SocketType.Nat, P6Press), null); host.Frames(3); Equal(Kept(), "target times"); Equal(desk.Reorder("times", -1, P6Enter), null); host.Frames(3); Equal(Kept(), "times target"); Equal(host.Sent[^1], ("macro.socket.set", "{\"macro\":{\"record\":\"macro/one\",\"version\":1},\"sockets\":[{\"slot\":\"value\",\"name\":\"times\",\"type\":\"Nat\"},{\"slot\":\"target\"}]}", P6Enter));
        // One step back of the desk, from elsewhere: the next change is made of the list that stands then. What was plugged in stays.
        desk.Sockets.Plug("target", 1012); host.Changes(() => host.Sockets["one"] = "[{\"slot\":\"target\"}]"); Equal(desk.Add(SocketKind.BufferA, P6Press), MacroDesk.SocketsRead); host.Frames(3); Equal(desk.Add(SocketKind.BufferA, P6Press), null); host.Frames(3); Equal((Kept(), desk.Sockets.Place(SocketKind.Target)), ("target buffer_a", (int?)1012));
        // A call that runs on: nothing more goes out before its receipt.
        host.Runs = true; Equal(desk.Add(SocketKind.BufferB, P6Press), null); host.Frames(6); int sent = host.Sent.Count; Equal(desk.Remove("target", P6Press), MacroDesk.SocketsRead); Equal(host.Sent.Count, sent); host.Ends!(); host.Frames(3); Equal(Kept(), "target buffer_a buffer_b"); Equal(desk.Remove("target", P6Press), null); host.Frames(3); Equal(Kept(), "buffer_a buffer_b");
        // A refusal is said and changes nothing, and the next change goes out. At the end of the list nothing is sent and nothing is said.
        host.Refuses = "the engine says no"; Equal(desk.Remove("buffer_a", P6Press), "the engine says no"); Equal(desk.Sockets.Why, "the engine says no"); host.Frames(3); Equal(Kept(), "buffer_a buffer_b"); sent = host.Sent.Count; Equal(desk.Reorder("buffer_a", -1, P6Press), null); Equal((host.Sent.Count, desk.Why), (sent, (string?)null)); Equal(desk.Add(SocketKind.BufferA, P6Press), Sockets.Twice); host.Busy = "a key goes first"; Equal(desk.Remove("buffer_a", P6Press), "a key goes first"); host.Busy = null;
        // A key that was on its way takes another macro: the change is not made on that one.
        host.Keys = () => { host.Taken = ("two", 1); host.Changes(() => { }); }; Equal(desk.Add(SocketKind.Target, P6Press), "The chosen macro is two now, not one. Press again."); Equal(host.Sent.Count, sent); host.Frames(4); Equal(desk.Sockets.Macro!.Name, "two");
    }

    // The copies through all these places by a slow look at every rotation.
    private static int[] P6Through(P6DeskHost host, string name, params int[] places) 
    {
        HashSet<int>[] through = places.Select(at => host.Engine.Through(name, at).ToHashSet()).ToArray();
        return Enumerable.Range(0, StencilRequests.Rotations).Where(r => through.All(one => one.Contains(r))).ToArray();
    }
    private static int[] P6Goes(P6DeskHost host) { var seen = new List<int>(); host.Desk.Key(HandKey.Before, "", P6Key); host.Desk.Key(HandKey.Next, "", P6Key); for (int k = 0; k < (host.Desk.Copies.Which?.Count ?? 0); k++) { Equal(host.Desk.Copies.Which!.Value.Number, k + 1); seen.Add(host.Desk.Copies.Shown!.Rotation); host.Desk.Key(HandKey.Next, "", P6Key); } return seen.ToArray(); }

    // P6.13. Each copy that moves all of the places, none besides, and none left out; in the order of the rotations.
    private static void P6DeskFindsEveryCopyThroughThePlaces()
    {
        foreach ((int orbit, int limit, int[] shape, int[] places) in new (int, int, int[], int[])[] { (6, 200, [0, 5, 300], [1005]), (6, 7, [0, 5, 300], [1005, 1010]), (6, 200, [0, 5, 300], [1005, 1010, 1305]), (34, 11, [0, 1, 2, 3], [5, 6]), (34, 200, [0, 1, 2, 3], [7, 7, 5]), (6, 200, [0, 1, 2], [1000, 1719]),
            // More pieces than a copy's list has: then the other place is read for itself.
            (6, 200, Enumerable.Range(0, 260).ToArray(), [1000, 1250]), (6, 200, Enumerable.Range(0, 720).ToArray(), [1000, 1001, 1002]), (12, 200, [0, 700], [6000, 6700]) })
        {
            P6DeskHost host = P6DeskOpen(of => { of.Engine.Library["one"] = new(1, orbit, shape, 14); of.Sockets["one"] = P6Three; }, limit); string[] sockets = ["target", "buffer_a", "buffer_b"]; for (int k = 0; k < places.Length; k++) Check(host.Desk.Sockets.Plug(sockets[k], places[k]), "it is not plugged in");
            host.Engine.Asked.Clear(); int[] all = P6Through(host, "one", places); Check(all.Length > 1, "this case has one copy"); Equal(host.Desk.Preview(P6Press), null); for (int k = 0; k < 3000 && host.Desk.Copies.Waits; k++) host.Frames(1); if (shape.Length <= 200) Check(host.Engine.Asked.Where(one => one.Contains("macro.places", StringComparison.Ordinal)).All(one => one.Contains($"\"position\":{places[0]}}}", StringComparison.Ordinal)), "a place is asked for that the copies already tell of"); Sequence(P6Goes(host), all, $"O{orbit} through {string.Join(", ", places)}: other copies"); Equal(host.Sent.Count, 0, "one of several goes out by itself");
            host.Desk.Key(HandKey.Before, "", P6Key); Equal(host.Desk.Copies.Shown!.Rotation, all[^1], "back from the first is the last"); Check(host.Desk.Line.StartsWith($"one: {all.Length} of {all.Length} · holds no role · ", StringComparison.Ordinal), host.Desk.Line);
        }
        // A place of another orbit: a copy's list says nothing of it, so it is read for itself.
        P6DeskHost two = P6DeskOpen(of => of.Sockets["one"] = P6Three); two.Desk.Sockets.Plug("target", 1005); two.Desk.Sockets.Plug("buffer_a", 3005); two.Desk.Preview(P6Press); two.Frames(20); Equal((two.Desk.Why, two.Sent.Count), ((string?)SocketCopies.None, 0)); Check(two.Engine.Asked.Any(one => one.Contains("\"position\":3005", StringComparison.Ordinal)), "the other place is not asked for");
        // No copy moves both: a sentence, and nothing in its place.
        two = P6DeskOpen(of => of.Sockets["one"] = P6Three); two.Desk.Sockets.Plug("target", 1005); two.Desk.Sockets.Plug("buffer_b", 1007); Equal(P6Through(two, "one", 1005, 1007).Length, 0); two.Desk.Preview(P6Press); two.Frames(20); Equal((two.Desk.Why, two.Desk.Copies.Shown, two.Sent.Count), ((string?)"No turned copy moves all of these places", (StencilCopy?)null, 0));
    }

    private static P6DeskHost P6DeskOneCopy(Action<P6DeskHost>? with = null)
    {
        // An orbit of 7,200 places: a macro of one piece has one copy through each.
        P6DeskHost host = P6DeskOpen(of => { of.Engine.Library["one"] = new(1, 20, [0], 14); of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 10044; with?.Invoke(of); }); return host;
    }

    // P6.13. What goes out is the copy that was shown, by the press that asked for it, and only that.
    private static void P6DeskPreviewsTheCopyThatItShows()
    {
        // One copy goes out at once, through the role that stands in the socket.
        P6DeskHost host = P6DeskOneCopy(); MacroDesk desk = host.Desk; Equal(desk.Preview(P6Press), null); host.Frames(8); Equal(P6Through(host, "one", 10044).Single(), 44); Equal(host.Previews.Single(), ("operation.preview", StencilRequests.Recipe(host.Engine.Letters("one", 44)), P6Press)); Equal((desk.Previewed!.Rotation, desk.Copies.Macro, desk.Why), (44, (SolveMacro?)null, (string?)null));
        // Of several the shown one, by the press that lets it go: Enter, or Preview once more.
        foreach (bool key in new[] { true, false })
        {
            host = P6DeskOpen(of => of.Sockets["one"] = P6Three); desk = host.Desk; desk.Sockets.Plug("target", 1005); desk.Preview(P6Press); host.Frames(8); desk.Key(HandKey.Next, "", P6Key); desk.Key(HandKey.Next, "", P6Key); int shown = desk.Copies.Shown!.Rotation; Equal((shown, desk.Kept!.Rotation), (host.Engine.Through("one", 1005)[2], shown)); host.Frames(30); Equal(host.Sent.Count, 0);
            Check(desk.Key(HandKey.Enter, "", P6Enter, echo: true), "a held Enter"); Check(desk.Copies.Shown != null, "a held Enter lets it go"); if (key) desk.Key(HandKey.Enter, "", P6Enter); else Equal(desk.Preview(P6Enter), null); host.Frames(5); Equal(host.Previews.Single(), ("operation.preview", StencilRequests.Recipe(host.Engine.Letters("one", shown)), P6Enter)); host.Frames(30); Equal(host.Sent.Count, 1);
        }
        // Esc, a macro in hand, another macro and Jumble end it, in each of its stages: nothing goes out.
        foreach (Action<P6DeskHost> end in new Action<P6DeskHost>[] { of => of.Desk.Key(HandKey.Esc, "", P6Key), of => of.Desk.Away(), of => of.Desk.Lay(P6Key), of => of.Picks("two"), of => { of.Engine.Mode = "jumble_on"; of.Tell(); }, of => { of.Engine.Opening = "o2"; of.Tell(); } })
            foreach (int frames in new[] { 0, 1, 2 }) { host = P6DeskOneCopy(of => of.Engine.Pends = 2); host.Desk.Preview(P6Press); host.Frames(frames * 4); if (host.Previews.Any()) continue; end(host); host.Frames(40); Equal(host.Previews.Count(), 0, "it goes out after its end"); }
        // An answer that comes after a long while previews nothing by itself: the copy is shown, and waits for the solver.
        host = P6DeskOneCopy(of => of.Engine.Pends = 300); host.Desk.Preview(P6Press); host.Frames(1500); Equal((host.Previews.Count(), host.Desk.Copies.Which), (0, ((int, int)?)(1, 1))); host.Engine.Pends = 0; host.Desk.Key(HandKey.Enter, "", P6Enter); host.Frames(5); Equal(host.Previews.Single().By, P6Enter);
        // What the engine refuses is said. A break of its work is asked for once more.
        host = P6DeskOneCopy(of => of.Engine.RefusedAfter = "This macro has no turns."); host.Desk.Preview(P6Press); host.Frames(8); Equal((host.Desk.Why, host.Sent.Count), ((string?)"This macro has no turns.", 0)); host = P6DeskOneCopy(of => of.Engine.Breaks = 1); host.Desk.Preview(P6Press); host.Frames(20); Equal(host.Previews.Count(), 1);
        // A preview that the session refuses is no copy that was previewed.
        host = P6DeskOneCopy(); host.Refuses = "another word is worked out"; host.Desk.Preview(P6Press); host.Frames(8); Equal((host.Desk.Why, host.Desk.Previewed), ((string?)"another word is worked out", (MacroCopy?)null));
    }

    // P6.13. Never: a preview of what stood in the sockets before. At each stage the sockets change, and nothing goes out.
    private static void P6DeskSocketsThatChangePreviewNothing()
    {
        foreach (Action<P6DeskHost> change in new Action<P6DeskHost>[] { of => of.Desk.Sockets.Plug("target", 10050), of => of.Desk.Sockets.Plug("buffer_a", 10050), of => { of.Desk.Sockets.Type("target", "@10051"); of.Desk.Sockets.Enter("target"); }, of => of.Changes(() => of.Engine.Roles["target"] = 10060), of => of.Turn(), of => of.Changes(() => of.Sockets["one"] = "[{\"slot\":\"target\"}]") })
        {
            int tried = 0;
            for (int frames = 0; frames < 14; frames++)
            {
                P6DeskHost host = P6DeskOneCopy(of => of.Engine.Pends = 1); host.Desk.Preview(P6Press); host.Frames(frames); if (host.Previews.Any()) break; tried++; change(host); host.Frames(40); Equal((host.Previews.Count(), host.Desk.Copies.Macro, host.Desk.Stencil.Held), (0, (SolveMacro?)null, (StencilCopy?)null), $"after {frames} frames"); Equal(host.Desk.Why, SocketCopies.Changed);
            }
            Check(tried >= 6, $"it was tried in {tried} stages only");
        }
        // Copies that are shown go at once, and their keys with them.
        P6DeskHost several = P6DeskOpen(of => of.Sockets["one"] = P6Three); several.Desk.Sockets.Plug("target", 1005); several.Desk.Preview(P6Press); several.Frames(8); Check(several.Desk.Copies.Shown != null, "no copy is shown"); several.Desk.Sockets.Plug("target", 1006); several.Frames(1); Equal((several.Desk.Copies.Shown, several.Desk.Why, several.Desk.Key(HandKey.Enter, "", P6Enter)), ((StencilCopy?)null, (string?)SocketCopies.Changed, false));
        // The same by a key that was on its way when the turns were read.
        P6DeskHost late = P6DeskOneCopy(); late.Desk.Preview(P6Press); late.Keys = () => late.Changes(() => late.Engine.Roles["target"] = 10060); late.Frames(20); Equal((late.Previews.Count(), late.Desk.Why), (0, (string?)SocketCopies.Changed));
        // Right after a change the roles on the screen are those before it: then the press waits for nobody and says so.
        late = P6DeskOneCopy(); late.Changes(() => late.Engine.Roles["target"] = 10060); Equal(late.Desk.Preview(P6Press), MacroDesk.RolesRead); late.Frames(20); Equal(late.Sent.Count, 0); late.Desk.Preview(P6Press); late.Frames(10); Equal(late.Desk.Previewed!.Rotation, 60);
        // The hand is not of the sockets: a change of them leaves it.
        late = P6DeskOneCopy(); late.Desk.Lay(P6Key); late.Frames(5); late.Engine.Pends = 2; late.Desk.Key(HandKey.Enter, "", P6Enter); late.Desk.Sockets.Plug("target", 10050); late.Frames(20); Equal(late.Previews.Count(), 1);
    }

    // P6.13. What is missing in the sockets is said, and what had no part in the copy is not passed off as if it had.
    private static void P6DeskSaysWhatHadNoPart()
    {
        P6DeskHost host = P6DeskOneCopy(); host.Desk.Preview(P6Press); Equal(host.Desk.Told, "Buffer A and Buffer B are empty and had no part in it"); host.Frames(8); Equal((host.Desk.Told, host.Previews.Count()), ((string?)"Buffer A and Buffer B are empty and had no part in it", 1));
        host = P6DeskOneCopy(of => of.Engine.Roles.Clear()); Equal(host.Desk.Preview(P6Press), SocketCopies.NothingIn); Equal(host.Sent.Count, 0);
        // What is typed and not entered stands in no socket.
        host = P6DeskOneCopy(); host.Desk.Sockets.Type("buffer_a", "@10050"); Equal(host.Desk.Preview(P6Press), "Buffer A: what is typed there is not entered yet."); host.Desk.Sockets.Type("buffer_a", "@x"); host.Desk.Sockets.Enter("buffer_a"); Equal(host.Desk.Preview(P6Press), Sockets.NoPlace); Equal(host.Sent.Count, 0);
        // A value has to be there, and changes no turn: both are said. Without a place the macro goes out as it is.
        const string Value = "[{\"slot\":\"value\",\"name\":\"times\",\"type\":\"Nat\"}]"; host = P6DeskOpen(of => of.Sockets["one"] = Value); Equal(host.Desk.Preview(P6Press), "times (Nat) is empty. " + SocketValue.Takes(SocketType.Nat)); host.Desk.Sockets.Type("times", "3"); host.Desk.Sockets.Enter("times"); Equal(host.Desk.Preview(P6Press), null); Equal(host.Sent.Single(), ("operation.preview", "{\"draft\":{\"macro\":{\"record\":\"macro/one\",\"version\":1}}}", P6Press)); Equal((host.Desk.Told, host.Desk.Previewed!.Rotation), ((string?)SocketCopies.Values, 0));
        host = P6DeskOpen(of => of.Refusals["one"] = "it has no word of this puzzle"); Equal(host.Desk.Preview(P6Press), "it has no word of this puzzle"); Equal(host.Desk.Alone(P6Press), "it has no word of this puzzle"); Equal(host.Sent.Count, 0);
        host = P6DeskOneCopy(); host.Engine.Mode = "jumble_on"; host.Tell(); Equal(host.Desk.Preview(P6Press), Stencil.JumbleOn); host.Frames(5); Equal(host.Desk.Sockets.Rows[0].Stands, SolveRail.JumbleOff); host.Desk.Close(); Equal(host.Desk.Preview(P6Press), SessionRows.NoSession);
    }

    // P6.19. The copy is saved as it was shown, its words stand first, and the new macro is found and chosen.
    private static void P6DeskKeepsACopyAndFindsIt()
    {
        P6DeskHost host = P6DeskOpen(of => of.Page = 2); MacroDesk desk = host.Desk; Equal(desk.Offer(KeepWay.Copy), ((KeepOffer?)null, (string?)MacroDesk.NoCopy)); desk.Lay(P6Key); host.Frames(4); desk.Key(HandKey.Next, "", P6Key); host.Frames(2); int rotation = desk.Stencil.Shown!.Rotation; long turns = desk.Stencil.Shown.Turns; KeepOffer offer = desk.Offer(KeepWay.Copy).Offer!;
        Equal((offer.Turns, offer.Args), (turns, $"{{\"macro\":{{\"record\":\"macro/one\",\"version\":1}},\"transform\":{{\"rotation\":{rotation}}}}}")); Equal(offer.Words, $"one under rotation {rotation}, {turns} turns" + (turns == 14 ? "" : "; one has 14"));
        // It stands on the screen for a frame, and is sent in the one after it, once.
        Equal(desk.Keep(offer, KeepWay.Copy, P6Press), null); Equal((desk.Keeps.Words, host.Sent.Count), ((string?)("Keeping " + offer.Words), 0)); Equal(desk.Keep(offer, KeepWay.Copy, P6Press), MacroKeeps.Busy); host.Frames(1); Equal(host.Sent.Count, 0, "it is sent before a frame has shown it"); host.Frames(1); Equal(host.Sent.Single(), ("macro.variant.create", offer.Args, P6Press)); host.Frames(20);
        string name = $"one rotation {rotation}"; Equal((desk.Sockets.Macro!.Name, desk.Shelf.At!.Macro.Name, desk.Told, desk.Keeps.Runs), (name, name, $"Kept as {name}, {turns} turns", false)); Equal(host.Sent.Count(one => one.Row == "macro.variant.create"), 1); Equal(host.Sent[^1], ("macro.select", $"{{\"macro\":{{\"record\":\"macro/{name}\",\"version\":1}}}}", P6Press));
        // The same again has another name, and that one is found, not the first. The hand still has the macro that it had.
        Equal(desk.Stencil.Macro!.Name, "one"); desk.Keep(desk.Offer(KeepWay.Copy).Offer!, KeepWay.Copy, P6Press); host.Frames(20); Equal(desk.Sockets.Macro!.Name, name + " 2");
        // The copy that was previewed last can still be kept.
        desk.Key(HandKey.Enter, "", P6Enter); host.Frames(6); Check(desk.Stencil.Macro == null && desk.Offer(KeepWay.Copy).Offer == offer, "the copy that was previewed is lost");
        // The inverse and the copy after a word, of the chosen macro.
        host.Picks("one"); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Frames(20); Equal((desk.Sockets.Macro!.Name, desk.Told), ("one inverse", (string?)"Kept as one inverse, 14 turns"));
        // The solver chooses another macro meanwhile: theirs stays chosen.
        host.Picks("one"); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Frames(1); host.Runs = true; host.Frames(1); host.Picks("two"); host.Ends!(); host.Frames(20); Equal((desk.Sockets.Macro!.Name, desk.Told, host.Engine.Library.ContainsKey("one inverse 2")), ("two", (string?)"Kept as one inverse 2, 14 turns", true));
        // A refusal is said, at once or later, and the next press goes out.
        foreach (bool runs in new[] { false, true }) { host.Picks("one"); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Frames(1); (host.Refuses, host.Runs) = ("the copy of this macro does something else than the macro", runs); host.Frames(3); if (runs) { Check(desk.Keeps.Runs, "it has ended"); host.Ends!(); } Equal((desk.Why, desk.Keeps.Runs), ((string?)"the copy of this macro does something else than the macro", false)); }
        // Another new macro comes at the same time: it is not taken for the copy.
        host.Picks("one"); desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Frames(1); host.Runs = true; host.Frames(1); host.Changes(() => host.Engine.Library["a new one"] = new(1, 6, [0], 3)); host.Ends!(); host.Frames(20); Check(desk.Sockets.Macro!.Name.StartsWith("one inverse", StringComparison.Ordinal), "another macro is taken for the copy: " + desk.Sockets.Macro.Name); host.Picks("one");
        // It is taken back before the library is read: nothing is said to be it.
        desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Frames(2); string last = host.Engine.Library.Keys.Last(key => key.StartsWith("one inverse", StringComparison.Ordinal)); host.Changes(() => host.Engine.Library.Remove(last)); host.Frames(20); Equal((desk.Why, desk.Sockets.Macro!.Name), ((string?)MacroKeeps.NotFound, "one"));
    }

    // P6.19. Never: a longer copy without its number, or another one than the solver saw.
    private static void P6DeskKeepsOnlyWhatWasSeen()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; desk.Lay(P6Key); host.Frames(4); KeepOffer saw = desk.Offer(KeepWay.Copy).Offer!; desk.Key(HandKey.Next, "", P6Key); host.Frames(3); Equal(desk.Keep(saw, KeepWay.Copy, P6Press), SolveMacros.NotAsked); host.Frames(5); Equal(host.Sent.Count, 0, "another copy than the one that was seen");
        foreach (int at in new[] { 1000, 1001, 1002, 1003 }) { desk.Stencil.Cell("C" + (at - 999)); host.Frames(4); KeepOffer one = desk.Offer(KeepWay.Copy).Offer!; Check(one.Words.Contains($", {one.Turns} turns", StringComparison.Ordinal) && (one.Turns == 14) == !one.Words.Contains("one has 14", StringComparison.Ordinal), one.Words); } desk.Away();
        KeepOffer after = desk.Offer(KeepWay.Reference, "word[+5, -8]").Offer!; Equal((after.Turns, after.Words), (18L, "one after a reference word, 18 turns; one has 14")); Check(JsonNode.DeepEquals(JsonNode.Parse(after.Args), JsonNode.Parse("{\"macro\":{\"record\":\"macro/one\",\"version\":1},\"transform\":{\"reference\":{\"recipe\":[{\"kind\":\"word\",\"moves\":[5,-8]}]}}}")), after.Args);
        foreach (string bad in new[] { "menu[0:1]", "word[0]", "word[1201]", "ring", "word[]" }) { (KeepOffer? offer, string? why) = desk.Offer(KeepWay.Reference, bad); Check(offer == null && why is { Length: > 5 }, "it is taken: " + bad); } Equal(desk.Offer(KeepWay.Reference, "menu[0:1]").Why, MacroDesk.BadReference); Equal(desk.Offer(KeepWay.Reference).Why, MacroDesk.BadReference);
        // The marked macro is the word, at its version.
        host.Picks("two"); desk.Mark(); host.Picks("one"); after = desk.Offer(KeepWay.Reference).Offer!; Equal((after.Turns, after.Args), (32L, "{\"macro\":{\"record\":\"macro/one\",\"version\":1},\"transform\":{\"reference\":{\"record\":\"macro/two\",\"version\":1}}}")); host.Sent.Clear(); desk.Keep(after, KeepWay.Reference, P6Press); host.Frames(20); Equal((desk.Sockets.Macro!.Name, desk.Told), ("one reference", (string?)"Kept as one reference, 32 turns"));
        // Another typed word by now, and a library that is not read whole.
        host.Picks("one"); Equal(desk.Keep(desk.Offer(KeepWay.Reference, "word[+1]").Offer!, KeepWay.Reference, P6Press, "word[+1, +2]"), SolveMacros.NotAsked); host.Page = 1; host.Changes(() => { }); Equal(desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press), SolveMacros.NamesUnread); Check(!desk.Keeps.Runs, "it runs"); host.Frames(20); Equal(desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press), null);
        host.Engine.Mode = "jumble_on"; host.Tell(); host.Frames(20); Equal(desk.Keep(saw, KeepWay.Copy, P6Press), Stencil.JumbleOn);
    }

    // P6.20. The chosen macro is A, the marked ones follow in the order of their marks. What is made is said with its turns.
    private static void P6DeskCombinesWhatIsMarked()
    {
        P6DeskHost host = P6DeskOpen(of => of.Engine.Library["four"] = new(1, 6, [1], 2)); MacroDesk desk = host.Desk; Equal(desk.Combine(Composition.InARow, P6Press), MacroCombine.NoOther); Equal(desk.Combine(Composition.Around, P6Press), MacroCombine.NoOther); host.Picks("two"); Equal(desk.Mark(), null); host.Picks("one"); host.Sent.Clear();
        string Ref(string name) => $"{{\"record\":\"macro/{name}\",\"version\":1}}";
        foreach ((Composition how, string engine, string operands, long turns, string words) in new[] { (Composition.InARow, "concat", Ref("one") + "," + Ref("two"), 23L, "one, then two, 23 turns"), (Composition.Around, "conjugate", Ref("one") + "," + Ref("two"), 37L, "one, two, then one undone (A B A^-1, which is not R^-1 M R), 37 turns"), (Composition.Commutator, "commutator", Ref("one") + "," + Ref("two"), 46L, "one, two, one undone, then two undone (A B A^-1 B^-1), 46 turns"), (Composition.Inverse, "inverse", Ref("one"), 14L, "the inverse of one, 14 turns") })
        {
            CombineOffer offer = desk.Combined(how).Offer!; Equal((offer.Turns, offer.Words), (turns, words)); host.Row["Core"] = 0; host.Changes(() => { }); host.Frames(4); host.Sent.Clear(); Equal(desk.Combine(how, P6Press), null); Equal(host.Sent.Single(), ("macro.compose", $"{{\"operands\":[{operands}],\"composition\":\"{engine}\"}}", P6Press)); Equal(desk.Asked, null); Check(desk.Told!.Contains("One step back of the desk", StringComparison.Ordinal), desk.Told); host.Frames(4);
        }
        // Three in the order of the marks, and a mark that is taken away and set again is the last. A B A^-1 is of two.
        host.Picks("three"); desk.Mark(); host.Picks("four"); desk.Mark(); host.Picks("two"); desk.Mark(); desk.Mark(); host.Picks("one"); Equal(desk.Combined(Composition.InARow).Offer!.Words, "one, then three, then four, then two, 30 turns"); Equal(desk.Combined(Composition.Commutator).Why, MacroCombine.OneOther); host.Picks("four"); Equal(desk.Combined(Composition.InARow).Offer!.Words, "four, then three, then two, 16 turns", "the chosen one stands twice");
        // A macro that cannot be used is named, and none is left out in silence.
        host.Changes(() => { host.Refusals["two"] = "it needs Jumble"; host.Row["Core"] = 0; }); host.Frames(6); host.Sent.Clear(); Equal(desk.Combine(Composition.InARow, P6Press), "two: it needs Jumble"); Equal(host.Sent.Count, 0);
        SolveMacro some = P6Of("x", 1, 1); Equal(MacroCombine.Of(Composition.InARow, some, Enumerable.Range(0, 64).Select(k => P6Of("y" + k, 1, 1)).ToArray()).Why, MacroCombine.Many); Equal(MacroCombine.Of(Composition.InARow, some, Enumerable.Range(0, 63).Select(k => P6Of("y" + k, 1, 1)).ToArray()).Offer!.Turns, 64);
    }

    // P6.20. Never: what stands in the row goes without a word, or for a question that was about another row.
    private static void P6DeskAsksBeforeTheRowGoes()
    {
        P6DeskHost Full(int turns = 4) { P6DeskHost of = P6DeskOpen(one => one.Row["Cleanup"] = turns); Equal(of.Desk.Combine(Composition.Inverse, P6Press), null); Equal(of.Sent.Count, 0, "the row goes without a word"); return of; }
        P6DeskHost host = Full(); MacroDesk desk = host.Desk; CombineQuestion saw = desk.Asked!; Equal(saw.Text, "The row of steps has 4 turns. Put the inverse of one, 14 turns, there instead? One step back of the desk brings back what stands there now.");
        // Before a frame has shown it, and right after that, a press agrees to nothing.
        Equal(desk.Agree(saw, P6Press), SolveMacros.NotAsked); host.Frames(1); Equal(desk.Agree(saw, P6Press), SolveMacros.NotAsked); host.Frames(40); Equal(desk.Agree(saw, P6Press), SolveMacros.NotAsked); host.Frames(40); Equal(desk.Agree(saw, P6Press), SolveMacros.NotAsked, "a press that comes too early starts the wait anew"); host.Frames(70); Equal(host.Sent.Count, 0); Equal(desk.Agree(saw, P6Enter), null); Equal(host.Sent.Single().By, P6Enter); Equal(desk.Asked, null); Equal(desk.Agree(saw, P6Enter), SolveMacros.NotAsked); Equal(host.Sent.Count, 1, "one press twice");
        // Stay, a turn, another change of the desk, another mark, and another question: the old one is over.
        foreach (Action<P6DeskHost> over in new Action<P6DeskHost>[] { of => of.Desk.Stay(), of => of.Turn(), of => of.Changes(() => of.Row["Core"] = 9), of => of.Desk.Mark(), of => of.Keys = () => of.Changes(() => of.Row["Core"] = 9) }) { host = Full(); saw = host.Desk.Asked!; host.Frames(80); over(host); host.Frames(80); Equal(host.Desk.Agree(saw, P6Press), SolveMacros.NotAsked); host.Frames(5); Equal(host.Sent.Count, 0); }
        host = Full(); saw = host.Desk.Asked!; host.Frames(80); host.Picks("two"); host.Sent.Clear(); host.Desk.Combine(Composition.Inverse, P6Press); host.Frames(80); Equal(host.Desk.Agree(saw, P6Press), SolveMacros.NotAsked, "a question about another macro"); Equal(host.Sent.Count, 0);
        // A loose step would be gone for good, since no step of the desk has it. It is refused before the question and after it.
        host = Full(); saw = host.Desk.Asked!; host.Frames(80); host.Loose = true; Equal(host.Desk.Agree(saw, P6Press), StepsModel.LooseFirst); Equal(host.Desk.Combine(Composition.Inverse, P6Press), StepsModel.LooseFirst); Equal(host.Sent.Count, 0);
        // A row that is still read is not taken for an empty one.
        host = P6DeskOpen(); host.Changes(() => host.Row["Core"] = 3); Equal(host.Desk.Combine(Composition.Inverse, P6Press), SolveMacros.Again); host.Frames(5); host.Desk.Combine(Composition.Inverse, P6Press); Check(host.Desk.Asked!.Text.Contains("has 3 turns", StringComparison.Ordinal) && host.Sent.Count == 0, "no question");
        // A row whose turns are not known is not empty either, nor is one that holds a word of no turns.
        SolvePhase empty = new("Core", "r", [], 0, [], null, null); foreach ((SolvePhase core, string? words) in new[] { (empty, null), (empty with { Turns = null, Parts = null, Notice = "too long" }, "is not empty"), (empty with { Refusal = new("x", "y") }, "is not empty"), (empty with { Parts = [new([], null, null)] }, "is not empty"), (empty with { Turns = 1 }, "has 1 turn") }) Equal(MacroCombine.Stands(new(empty, core, empty)), words);
        host = P6DeskOpen(); host.Refuses = "no"; Equal(host.Desk.Combine(Composition.Inverse, P6Press), "no"); Equal(host.Desk.Told, null);
    }

    // P6.21. The text is that of the macro or the copy that is shown, at its version, and the slider's turn is marked in it only for its own preview.
    private static void P6DeskShowsTheSourceOfWhatIsShown()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; string Word(int rotation) => $"word[{string.Join(", ", host.Engine.Letters("one", rotation))}]"; Equal((desk.Source.Of!.Macro.Name, desk.Source.Text, desk.Source.Note), ("one", (string?)null, (string?)MacroSource.Reads)); Check(host.Engine.Asked.All(one => !one.Contains("macro.placed", StringComparison.Ordinal)), "it is read out of sight"); host.Frames(3, source: true); Check(desk.Source.Text!.Contains(Word(0), StringComparison.Ordinal), desk.Source.Text); Equal(desk.Source.Open(), ("one", desk.Source.Text, (string?)null));
        // The turns of the slider, in the line of the word and not in the comment that holds one too.
        string[] lines = desk.Source.Text.Split('\n'); int[] letters = host.Engine.Letters("one", 0); for (int turn = 1; turn <= 14; turn++) { SourceSpot spot = desk.Source.At(turn)!.Value; Check(lines[spot.Line].TrimStart().StartsWith("let r", StringComparison.Ordinal), lines[spot.Line]); Equal(lines[spot.Line].Substring(spot.From, spot.Length), letters[turn - 1].ToString()); } Equal((desk.Source.At(0), desk.Source.At(15)), ((SourceSpot?)null, (SourceSpot?)null));
        desk.Alone(P6Press); ulong preview = 100 + 2; while (desk.Live(preview, 3) == null && preview < 120) preview++; Check(desk.Live(preview, 3) != null && desk.Live(preview + 1, 3) == null, "the slider of another preview is marked");
        // In hand: the copy, after it has stood for a moment, so that the pointer does not ask twice for each place.
        desk.Lay(P6Press); foreach (int at in Enumerable.Range(1, 20)) { desk.Stencil.Cell("C" + at); int before = host.Engine.Asked.Count(one => one.Contains("macro.placed", StringComparison.Ordinal)); host.Frames(6, source: true); Equal(host.Engine.Asked.Count(one => one.Contains("macro.placed", StringComparison.Ordinal)), before, "the source of a place that the hand passes"); } int rotation = desk.Stencil.Shown!.Rotation; Equal((desk.Source.Of!.Rotation, desk.Source.Text), (rotation, (string?)null), "the text of another copy"); host.Frames(40, source: true); Check(desk.Source.Text!.Contains(Word(rotation), StringComparison.Ordinal), "another copy"); Equal(desk.Live(preview, 3), null, "the slider is marked in another copy"); Equal(desk.Source.Open().Name, $"one under rotation {rotation}");
        desk.Key(HandKey.Enter, "", P6Enter); host.Frames(1); desk.Away(); host.Frames(5, source: true); Check(desk.Source.Of!.Rotation == 0 && desk.Source.Text!.Contains(Word(0), StringComparison.Ordinal), "not the chosen macro again");
        // Another version, a macro that is too long for one answer, a refusal that passes with the state, and a broken answer.
        host.Changes(() => host.Engine.Library["one"] = host.Engine.Library["one"] with { Version = 2, Turns = 9000 }); host.Frames(6, source: true); Equal((desk.Source.Of, desk.Source.Text), ((MacroCopy?)null, (string?)null)); host.Picks("one"); host.Frames(6, source: true); Equal((desk.Source.Text, desk.Source.Open().Why), ((string?)null, desk.Source.Note)); Check(desk.Source.Note!.Contains("9000", StringComparison.Ordinal), desk.Source.Note);
        host = P6DeskOpen(); desk = host.Desk; host.Engine.Mode = "jumble_on"; host.Tell(); host.Frames(6, source: true); Equal((desk.Source.Text, desk.Source.Note), ((string?)null, (string?)P6Host.OffSentence)); int asked = host.Asked; host.Frames(40, source: true); Equal(host.Asked, asked, "it asks for ever"); host.Engine.Mode = "jumble_off"; host.Tell(); host.Frames(8, source: true); Check(desk.Source.Text != null, "it does not come back");
        SolveMoment now = host.Receipt().Moment!; SolveRequest<SourceText> request = MacroSource.Request(host.Engine.Macro("one").Reference, 0); JsonNode whole = JsonNode.Parse(host.Engine.Answer(request.Json))!; whole["value"]!["source"] = null; Check(request.Read(whole.ToJsonString(), now) is SolveUntold<SourceText> { Reason.Code: SolveRequests.Unread }, "no source and no reason"); Equal(new MacroSource().Open().Why, MacroSource.NothingShown);
    }

    // Never: a press right after a choice acts on the macro that was chosen before it; also while a turn moves and nothing is read.
    private static void P6DeskActsOnTheMacroThatWasPressed()
    {
        foreach (int waits in new[] { 0, 30 })
            foreach ((string what, Func<P6DeskHost, string?> press) in P6DeskPresses.Where(one => one.What != "lay"))
            {
                // Before the choice is read nothing goes out for the macro of before, and the reading in the press shows the new one first.
                P6DeskHost host = P6DeskOpen(of => of.Sockets["one"] = P6Three); MacroDesk desk = host.Desk; desk.Sockets.Plug("target", 1005); KeepOffer before = desk.Offer(KeepWay.Inverse).Offer!; desk.Choose(host.Tile("two"), P6Press); host.Sent.Clear();
                for (int k = 0; k < waits; k++) { host.Engine.Now += 16; desk.Step(true, true, true); }
                Equal(desk.Offer(KeepWay.Inverse).Why, MacroDesk.ChoiceRead); Equal(desk.Combined(Composition.Inverse).Why, MacroDesk.ChoiceRead); Equal(what == "keep" ? desk.Keep(before, KeepWay.Inverse, P6Press) : press(host), "The chosen macro is two now, not one. Press again.", what); host.Frames(20); Equal(host.Sent.Count, 0, what + " acts on the macro of before");
                Equal(press(host), null, what); host.Frames(20); Check(host.Sent.Count > 0 && host.Sent[0].Args.Contains("macro/two", StringComparison.Ordinal), what + " acts on another macro");
            }
        // A copy that was let go goes out neither into another solve nor with Jumble on, where a key takes the window under the reading of its turns.
        foreach (bool jumble in new[] { true, false })
        {
            P6DeskHost host = P6DeskOpen(); host.Desk.Lay(P6Key); host.Frames(4); host.Desk.Key(HandKey.Enter, "", P6Enter); host.Keys = () => { if (jumble) host.Engine.Mode = "jumble_on"; else host.Engine.Opening = "o2"; host.Tell(); }; host.Frames(20); Equal((host.Sent.Count, host.Desk.Why), (0, jumble ? Stencil.JumbleOn : (string?)null));
        }
        // A preview that runs on and is refused then is no copy that was previewed, and another one's receipt is not taken for it.
        P6DeskHost late = P6DeskOpen(); late.Refuses = "the word is too long"; late.Runs = true; late.Desk.Alone(P6Press); Check(late.Desk.Previewed != null, "it does not run"); late.Desk.Take(late.Receipt() with { Row = "operation.preview", Job = 999, Outcome = CommandOutcome.Refused, Message = "another" }); late.Desk.Take(late.Receipt() with { Row = "operation.preview", Job = 999, Preview = 77 }); Check(late.Desk.Previewed != null && late.Desk.Why == null, "the receipt of another preview"); late.Ends!(); Equal((late.Desk.Previewed, late.Desk.Kept, late.Desk.Why), ((MacroCopy?)null, (MacroCopy?)null, (string?)"the word is too long"));
        late = P6DeskOpen(); late.Runs = true; late.Desk.Alone(P6Press); late.Frames(3, source: true); late.Ends!(); Check(Enumerable.Range(100, 20).Any(id => late.Desk.Live((ulong)id, 1) != null), "a preview that ran on has no slider"); late.Frames(3); late.Runs = true; late.Refuses = "no list"; late.Desk.Add(SocketKind.Target, P6Press); late.Ends!(); Equal((late.Desk.Sockets.Why, late.Desk.Why), ((string?)"no list", (string?)"no list"));
    }

    // Never: what the solver has in hand, or let go, is dropped by a press that is then refused, or without a word; and an older press overtakes a newer one.
    private static void P6DeskLosesNothingWithoutAWord()
    {
        P6DeskHost host = P6DeskOpen(of => of.Sockets["one"] = P6Three); MacroDesk desk = host.Desk; desk.Lay(P6Key); host.Frames(4); Equal(desk.Preview(P6Press), SocketCopies.NothingIn); Check(desk.Stencil.InHand && desk.Stencil.Shown != null, "a refused press takes the macro out of the hand");
        const string Gone = "one was not previewed: another preview was asked for before its turns were read.";
        // Let go, its turns still read, and then a newer preview: only the newer one goes out, and the older one is said.
        foreach (bool sockets in new[] { true, false })
        {
            host = P6DeskOpen(of => of.Sockets["one"] = P6Three); desk = host.Desk; desk.Sockets.Plug("target", 1005); desk.Lay(P6Key); host.Frames(4); host.Engine.Pends = 3; desk.Key(HandKey.Enter, "", P6Enter); Check(desk.Stencil.Held != null, "nothing is let go"); Equal(sockets ? desk.Preview(P6Press) : desk.Alone(P6Press), null); Check(desk.Told?.StartsWith(Gone, StringComparison.Ordinal) == true, "nothing is said: " + desk.Told); host.Frames(60); if (sockets) Equal(host.Sent.Count, 0); else { Equal(host.Sent.Count, 1); Check(host.Sent[0].Args.Contains("\"macro\"", StringComparison.Ordinal), "the older one goes out"); }
        }
        // The copies through the sockets, still read: the newer preview ends them.
        host = P6DeskOneCopy(of => of.Engine.Pends = 5); host.Desk.Preview(P6Press); host.Frames(1); Equal(host.Desk.Alone(P6Press), null); host.Frames(60); Equal(host.Sent.Count, 1); host = P6DeskOneCopy(of => of.Engine.Pends = 5); host.Desk.Preview(P6Press); host.Frames(1); host.Desk.Lay(P6Key); Equal(host.Desk.Told, "one was not previewed: a macro was taken in hand before its copies were read.");
        // "Lay" without a tile leaves the copies that are shown.
        host = P6DeskOpen(of => of.Sockets["one"] = P6Three); host.Desk.Sockets.Plug("target", 1005); host.Desk.Preview(P6Press); host.Frames(8); Equal(host.Desk.Lay(P6Key, key: "O06 macro/none"), SolveMacroWords.NoneChosen); Check(host.Desk.Copies.Shown != null, "the copies are gone");
    }

    // Never: a press that is refused for something that nobody reads.
    private static void P6DeskRefusesNothingForEver()
    {
        // The mark of a macro that is gone goes with it, and is said: no tile is left to take it away from.
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Picks("three"); desk.Mark(); host.Picks("two"); desk.Mark(); host.Picks("one"); host.Changes(() => host.Engine.Library.Remove("three")); host.Frames(6); Equal(desk.Why, MacroDesk.MarkGone); Sequence(desk.Macros.Marked, new[] { "macro/two" }); Equal(desk.Combined(Composition.InARow).Offer!.Words, "one, then two, 23 turns"); host.Frames(4); host.Sent.Clear(); Equal(desk.Combine(Composition.InARow, P6Press), null); Equal(desk.Told, "In the row of steps now: one, then two, 23 turns. One step back of the desk brings back what stood there.");
        // A part of the library that is not read yet takes no mark away.
        host = P6DeskOpen(of => of.Page = 1); host.Picks("two"); host.Desk.Mark(); host.Changes(() => { }); for (int k = 0; k < 12; k++) { host.Frames(1); Equal((host.Desk.Macros.MarkedCount, host.Desk.Why), (1, (string?)null)); }
        host = P6DeskOpen(of => { of.Page = 30; for (int k = 0; k < 60; k++) of.Engine.Library["m" + k] = new(1, 6, [k], 3); }); host.Picks("two"); host.Desk.Mark(); host.Changes(() => { }); host.Frames(30, shelf: false, source: true); Equal((host.Desk.Macros.List.Whole, host.Desk.Macros.MarkedCount), (false, 1), "a page of the library takes a mark away");
        // Out of sight, a refused press asks for what it needs, and the same press goes out a little later.
        foreach ((string what, Func<P6DeskHost, string?> press) in new (string, Func<P6DeskHost, string?>)[] { ("keep", of => of.Desk.Offer(KeepWay.Inverse).Offer is { } offer ? of.Desk.Keep(offer, KeepWay.Inverse, P6Press) : of.Desk.Alone(P6Press) ?? "no offer"), ("combine", of => of.Desk.Combine(Composition.Inverse, P6Press)), ("socket", of => of.Desk.Add(SocketKind.Target, P6Press)) })
            foreach (bool source in new[] { true, false })
            {
                host = P6DeskOpen(of => of.Page = 1); for (int k = 0; k < 60; k++) host.Engine.Library["m" + k] = new(1, 6, [k], 3); host.Changes(() => { }); host.Frames(30, shelf: false, source: source); string? first = press(host); Check(first != null || source || what == "socket", what + " goes out although nothing is read"); if (first == null) continue; host.Frames(200, shelf: false, source: source); Equal(press(host), null, $"{what} is refused for ever"); int asked = host.Asked; host.Frames(300, shelf: false, source: source); int quiet = host.Asked; host.Frames(100, shelf: false, source: source); Equal(host.Asked, quiet, "it reads on out of sight"); host.Engine.Asked.Clear(); host.Changes(() => { }); host.Frames(100, shelf: false, source: source); Check(host.Engine.Asked.Count(one => one.Contains("macro.library", StringComparison.Ordinal)) <= (source ? 20 : 0), "the whole library is read out of sight after each change");
            }
        // A question can be agreed to also where the source alone is in sight.
        host = P6DeskOpen(of => of.Row["Core"] = 2); host.Desk.Combine(Composition.Inverse, P6Press); CombineQuestion saw = host.Desk.Asked!; host.Frames(80, shelf: false, source: true); Equal(host.Desk.Agree(saw, P6Press), null);
    }

    // Never: a sentence of an older press in place of the newest one's, and a choice that came to nothing leaves no older macro to act on.
    private static void P6DeskSaysWhatBecameOfTheLastPress()
    {
        // The engine ends an older preview that still runs as the newer one comes in: that is no refusal of the newer one.
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Runs = true; desk.Alone(P6Press); CommandReceipt older = host.Receipt() with { Row = "operation.preview", Job = host.Calls, Outcome = CommandOutcome.Refused, Message = "a newer preview took its place" };
        host.Before = () => desk.Take(older); Equal(desk.Alone(P6Press), null); Equal((desk.Why, desk.Previewed != null, host.Previews.Count()), ((string?)null, true, 2)); Check(Enumerable.Range(100, 20).Any(id => { host.Frames(1, source: true); return desk.Live((ulong)id, 1) != null; }), "the newer preview has no slider");
        // The chosen macro goes, or has another version, before it is read: nothing is done with the macro of before, and it is said.
        foreach (bool gone in new[] { true, false })
        {
            host = P6DeskOpen(of => of.Sockets["one"] = P6Three); desk = host.Desk; string three = desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "three").Key; desk.Choose(three, P6Press); host.Changes(() => { if (gone) host.Engine.Library.Remove("three"); else host.Engine.Library["three"] = host.Engine.Library["three"] with { Version = 2 }; }); host.Sent.Clear(); host.Frames(3); Equal(desk.Why, "the macro changed since it was chosen"); host.Frames(60);
            Equal(desk.Sockets.Macro, null); foreach (Func<string?> press in new Func<string?>[] { () => desk.Alone(P6Press), () => desk.Preview(P6Press), () => desk.Combine(Composition.Inverse, P6Press), () => desk.Add(SocketKind.Frame, P6Press) }) Equal(press(), SolveMacroWords.NoneChosen); host.Frames(5); Equal((desk.Offer(KeepWay.Inverse).Why, host.Sent.Count), ((string?)SolveMacroWords.NoneChosen, 0));
        }
        // "Preview" beside the sockets is of the chosen macro: shown copies of the one before do not go out for it.
        host = P6DeskOpen(of => of.Sockets["one"] = P6Three); desk = host.Desk; desk.Sockets.Plug("target", 1005); desk.Preview(P6Press); host.Frames(8); Check(desk.Copies.Shown != null, "no copy is shown"); desk.Choose(desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "two").Key, P6Press); host.Sent.Clear(); Equal(desk.Preview(P6Press), "The chosen macro is two now, not one. Press again."); host.Frames(20); Equal(host.Sent.Count, 0);
        // A reading of the choice that failed is said with its reason, and a press reads it once more.
        foreach (bool shelf in new[] { true, false })
        {
            host = P6DeskOpen(); desk = host.Desk; desk.Choose(desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "two").Key, P6Press); host.Engine.Fails = "the engine is away"; host.Frames(20, shelf: shelf, source: true); int asked = host.Asked; host.Frames(50, shelf: shelf); Equal(host.Asked, asked, "it reads on by itself"); Equal(desk.Alone(P6Press), "the engine is away"); host.Engine.Fails = null; host.Frames(60, shelf: shelf); host.Sent.Clear(); Equal(desk.Alone(P6Press), "The chosen macro is two now, not one. Press again."); Equal(desk.Alone(P6Press), null); Check(host.Sent.Single().Args.Contains("macro/two", StringComparison.Ordinal), "another macro");
        }
        // What was let go is said as not previewed also where the newer press is refused.
        host = P6DeskOpen(); desk = host.Desk; desk.Lay(P6Key); host.Frames(4); host.Engine.Pends = 3; desk.Key(HandKey.Enter, "", P6Enter); host.Refuses = "the word is too long"; desk.Alone(P6Press); Equal(desk.Why, "one was not previewed: another preview was asked for before its turns were read. the word is too long");
        host = P6DeskOneCopy(of => { of.Refusals["two"] = "two has no word"; of.Engine.Pends = 5; }); desk = host.Desk; desk.Preview(P6Press); host.Frames(1); desk.Lay(P6Key, key: desk.Shelf.Rows.SelectMany(row => row.Tiles).First(tile => tile.Macro.Name == "two").Key); Equal(desk.Why, "one was not previewed: a macro was taken in hand before its copies were read. two has no word");
        // Chosen by another part, and the shelf never in sight: a press asks for the choice, and then it goes out.
        foreach ((string what, Func<MacroDesk, string?> press) in new (string, Func<MacroDesk, string?>)[] { ("alone", of => of.Alone(P6Press)), ("preview", of => of.Preview(P6Press)), ("socket", of => of.Add(SocketKind.Target, P6Press)), ("inverse", of => of.Combine(Composition.Inverse, P6Press)) })
        {
            host = new() { Taken = ("one", 1) }; host.Tell(); host.Frames(50, shelf: false); Equal(press(host.Desk), "The chosen macro is one. Press again."); host.Frames(50, shelf: false); Equal(press(host.Desk), null, what + " is refused for ever");
        }
        // A macro that changed out of sight does not go out, and the next press says to what.
        host = P6DeskOpen(); desk = host.Desk; host.Engine.Library["one"] = host.Engine.Library["one"] with { Version = 2 }; host.Changes(() => { }); Equal(desk.Alone(P6Press), "the macro changed since it was chosen"); Equal(host.Sent.Count, 0); host.Frames(60, shelf: false); host.Sent.Clear(); Equal((desk.Alone(P6Press), host.Sent.Count), ((string?)"one is at version 2 now, not 1. Open it again.", 0));
    }

    // Every press that is of the chosen macro, each as the solver makes it from what stands there then.
    private static (string What, Func<P6DeskHost, string?> Press)[] P6DeskPresses => new (string, Func<P6DeskHost, string?>)[]
    {
        ("alone", of => of.Desk.Alone(P6Press)), ("preview", of => of.Desk.Preview(P6Press)), ("combine", of => of.Desk.Combine(Composition.Inverse, P6Press)),
        ("keep", of => of.Desk.Offer(KeepWay.Inverse).Offer is { } offer ? of.Desk.Keep(offer, KeepWay.Inverse, P6Press) : of.Desk.Offer(KeepWay.Inverse).Why), ("socket", of => of.Desk.Add(SocketKind.Frame, P6Press)), ("lay", of => of.Desk.Lay(P6Key)),
    };

    // Never: with the shelf out of sight, a press that acts on the macro of before where another part chose one.
    private static void P6DeskSeesAChoiceMadeElsewhere()
    {
        const string Now = "The chosen macro is two now, not one. Press again.";
        foreach ((string what, Func<P6DeskHost, string?> press) in P6DeskPresses)
            foreach (int frames in new[] { 0, 30 })
            {
                P6DeskHost host = P6DeskOpen(); host.Frames(20, shelf: false); host.Elsewhere("two"); host.Frames(frames, shelf: false); Equal(press(host), Now, what); host.Frames(30, shelf: false); Equal((host.Sent.Count, host.Desk.Stencil.Macro), (0, (SolveMacro?)null), what + " acts on the macro of before");
                Equal((host.Desk.Sockets.Macro?.Name, host.Desk.Shelf.At?.Macro.Name), ((string?)"two", (string?)"two"), what); Equal(press(host), null, what + " is refused again"); host.Frames(30, shelf: false); if (what == "lay") Equal(host.Desk.Stencil.Macro?.Name, "two"); else Check(host.Sent[0].Args.Contains("macro/two", StringComparison.Ordinal), what + ": " + host.Sent[0].Args);
            }
        // A question that stands is of the macro that was chosen then.
        P6DeskHost asked = P6DeskOpen(of => of.Row["Core"] = 2); asked.Desk.Combine(Composition.Inverse, P6Press); CombineQuestion saw = asked.Desk.Asked!; asked.Frames(80, shelf: false, source: true); asked.Elsewhere("two"); Equal(asked.Desk.Agree(saw, P6Press), Now); Equal((asked.Desk.Asked, asked.Desk.Agree(saw, P6Press), asked.Sent.Count), ((CombineQuestion?)null, (string?)SolveMacros.NotAsked, 0));
        // No macro is chosen any more, or it has another version: that is said, and nothing goes out.
        asked = P6DeskOpen(); asked.Frames(20, shelf: false); asked.Taken = null; asked.Tell(); Equal((asked.Desk.Alone(P6Press), asked.Sent.Count), ((string?)SolveMacroWords.NoneChosen, 0));
        asked = P6DeskOpen(); asked.Frames(20, shelf: false); asked.Changes(() => asked.Engine.Library["one"] = asked.Engine.Library["one"] with { Version = 2 }); Check(asked.Desk.Alone(P6Press) != null, "a version that is gone goes out"); asked.Frames(60, shelf: false); Equal((asked.Desk.Alone(P6Press), asked.Sent.Count), ((string?)"one is at version 2 now, not 1. Open it again.", 0));
        // The reading ends a key that was on its way, which opens another solve: the press was not for that one.
        asked = P6DeskOpen(); asked.Tell(); asked.Engine.Afterwards = () => { asked.Engine.Opening = "o2"; asked.Tell(); }; Check(asked.Desk.Alone(P6Press) != null, "a press goes out into another solve"); Equal(asked.Sent.Count, 0);
        // Or one that turns Jumble on, or a turn, which leaves the press as it is.
        asked = P6DeskOpen(); asked.Tell(); asked.Engine.Afterwards = () => { asked.Engine.Mode = "jumble_on"; asked.Tell(); }; Equal((asked.Desk.Alone(P6Press), asked.Sent.Count), ((string?)Stencil.JumbleOn, 0)); asked = P6DeskOpen(); asked.Tell(); asked.Engine.Afterwards = () => asked.Turn(); Equal((asked.Desk.Alone(P6Press), asked.Sent.Count), ((string?)null, 1));
    }

    // Never: the first press after a turn refused because the choice is to be read again. It is read once, in the press.
    private static void P6DeskATurnRefusesNoPress()
    {
        foreach ((string what, Func<P6DeskHost, string?> press) in P6DeskPresses)
            foreach (bool shelf in new[] { true, false })
            {
                P6DeskHost host = P6DeskOpen(); host.Frames(20, shelf: shelf); host.Turn(); host.Engine.Asked.Clear(); Equal(press(host), null, what + " is refused after a turn"); Check(host.Engine.Asked.Count(one => one.Contains("macro.selected", StringComparison.Ordinal)) <= 1 && host.Engine.Asked.Count <= 1, $"{what} reads {host.Engine.Asked.Count} times");
                host.Frames(1); host.Engine.Asked.Clear(); if (what == "alone") { host.Frames(20, shelf: shelf); host.Engine.Asked.Clear(); host.Desk.Combine(Composition.Inverse, P6Press); if (shelf) Equal(host.Asked, 0, "what is read is read again"); }
            }
    }

    // Never: an answer of before the choice taken for the choice, where the row still runs.
    private static void P6DeskWaitsForAChoiceThatRunsOn()
    {
        foreach (int frames in new[] { 0, 30 })
            foreach (bool refused in new[] { false, true })
            {
                P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Runs = true; if (refused) host.Refuses = "not this one"; Equal(desk.Choose(host.Tile("two"), P6Press), null); host.Frames(frames); Equal(desk.Alone(P6Press), MacroDesk.ChoiceRead); Equal(desk.Combine(Composition.Inverse, P6Press), MacroDesk.ChoiceRead); Equal(host.Sent.Count, 1); desk.Take(host.Receipt() with { Row = "macro.select", Job = 999 }); host.Frames(frames); Equal(desk.Alone(P6Press), MacroDesk.ChoiceRead, "the receipt of another choice");
                host.Ends!(); if (refused) Equal(desk.Why, "not this one"); host.Frames(5); host.Sent.Clear(); Equal(desk.Alone(P6Press), null); Check(host.Sent.Single().Args.Contains(refused ? "macro/one" : "macro/two", StringComparison.Ordinal), host.Sent.Single().Args);
            }
        // Back to the macro of before while the other choice runs: that is a choice too.
        P6DeskHost back = P6DeskOpen(); back.Runs = true; back.Desk.Choose(back.Tile("two"), P6Press); back.Frames(10); back.Desk.Choose(back.Tile("one"), P6Press); Equal(back.Sent.Count, 2, "the last choice is not sent");
        // Another solve has no choice that runs.
        back = P6DeskOpen(); back.Runs = true; back.Desk.Choose(back.Tile("two"), P6Press); back.Engine.Opening = "o2"; back.Tell(); back.Frames(10); back.Sent.Clear(); Equal(back.Desk.Alone(P6Press), null);
    }

    // Never: a press that went out told as refused.
    private static void P6DeskSaysAPressThatWentOutWentOut()
    {
        // The refusal of an older preview comes in with the keys before the press, or with its call.
        foreach (bool keys in new[] { true, false })
        {
            P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Runs = true; desk.Alone(P6Press); CommandReceipt older = host.Receipt() with { Row = "operation.preview", Job = host.Calls, Outcome = CommandOutcome.Refused, Message = "a newer preview took its place" }; if (keys) host.Keys = () => desk.Take(older); else host.Before = () => desk.Take(older);
            Equal(desk.Alone(P6Press), null); Equal((desk.Why, desk.Previewed != null, host.Previews.Count()), ((string?)null, true, 2));
        }
        // Copies of the sockets are shown, and a turn that was on its way changes what stands there.
        P6DeskHost shown = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); shown.Desk.Preview(P6Press); shown.Frames(8); Check(shown.Desk.Copies.Shown != null, "no copy is shown"); shown.Keys = () => { shown.Desk.Sockets.Plug("target", 1006); shown.Turn(); }; Equal(shown.Desk.Alone(P6Press), null); Equal((shown.Desk.Why, shown.Previews.Count()), ((string?)null, 1));
        // A press that is refused itself still says what went with it.
        shown = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); shown.Desk.Preview(P6Press); shown.Frames(8); shown.Keys = () => { shown.Desk.Sockets.Plug("target", 1006); shown.Turn(); shown.Busy = "the session is at work"; }; Equal(shown.Desk.Alone(P6Press), SocketCopies.Changed + ". the session is at work"); Equal(shown.Desk.Why, SocketCopies.Changed + ". the session is at work");
    }

    // Never: a macro that was not kept, and nobody is told.
    private static void P6DeskSaysAKeepThatWasRefusedMeanwhile()
    {
        foreach (bool keys in new[] { true, false })
            foreach (bool hand in new[] { true, false })
            {
                P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Runs = true; host.Refuses = "the name is taken"; for (int k = 0; k < 20 && host.Sent.Count == 0; k++) host.Frames(1); Equal(host.Sent.Single().Row, "macro.variant.create"); Check(host.Ends != null, "it does not run on");
                if (hand) { desk.Lay(P6Key); host.Frames(4); } if (keys) host.Keys = host.Ends; else host.Before = host.Ends; if (hand) { desk.Key(HandKey.Enter, "", P6Enter); host.Frames(10); } else Equal(desk.Alone(P6Press), null); Equal((desk.Why, host.Previews.Count(), desk.Keeps.Runs), ((string?)"the name is taken", 1, false), $"keys {keys}, hand {hand}");
            }
    }

    // P6.13. The copies that are shown are of the chosen macro's sockets: with another one chosen they go, and Enter lets none of them go out.
    private static void P6DeskShownCopiesAreOfTheChosenMacro()
    {
        P6DeskHost Shown() { P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); host.Desk.Preview(P6Press); host.Frames(8); Check(host.Desk.Copies.Shown != null, "no copy is shown"); return host; }
        P6DeskHost host = Shown(); host.Desk.Choose(host.Tile("two"), P6Press); host.Sent.Clear(); host.Desk.Key(HandKey.Enter, "", P6Enter); Equal(host.Desk.Why, "The chosen macro is two now, not one. Press again."); host.Frames(30); Equal((host.Sent.Count, host.Desk.Copies.Macro), (0, (SolveMacro?)null));
        // Chosen elsewhere, which only the reading before the preview tells.
        foreach (bool button in new[] { true, false }) { host = Shown(); host.Elsewhere("two"); if (button) Check(host.Desk.Preview(P6Press) != null, "the button lets it go"); else host.Desk.Key(HandKey.Enter, "", P6Enter); host.Frames(30, shelf: false); Equal(host.Sent.Count, 0, "a copy of the macro of before goes out"); Equal(host.Desk.Why, "The chosen macro is two now, not one. Press again."); }
        // Chosen elsewhere between Enter and the reading of its turns.
        foreach (bool busy in new[] { true, false }) { host = Shown(); host.Engine.Pends = 4; host.Desk.Key(HandKey.Enter, "", P6Enter); if (busy) host.Keys = () => host.Elsewhere("two"); else { host.Frames(2, shelf: false); host.Elsewhere("two"); } host.Frames(60, shelf: false); Equal(host.Sent.Count, 0, "a copy that waits goes out for the macro of before"); Check(host.Desk.Why != null, "nothing is said"); }
        // After another row, which makes the choice due and leaves the sockets as they are, it goes out.
        host = Shown(); host.Tell(); host.Desk.Key(HandKey.Enter, "", P6Enter); host.Frames(30, shelf: false); Equal((host.Previews.Count(), host.Desk.Why), (1, (string?)null));
        // A copy in hand is of the macro that was lifted, whatever is chosen by now.
        host = P6DeskOpen(); host.Desk.Lay(P6Key); host.Frames(4); host.Elsewhere("two"); host.Desk.Key(HandKey.Enter, "", P6Enter); host.Frames(30, shelf: false); Equal((host.Previews.Count(), host.Desk.Previewed?.Macro.Name), (1, (string?)"one"));
    }

    // Never: a copy that was let go waits for ever, where a receipt comes in with each frame.
    private static void P6DeskEnterGoesOutUnderReceipts()
    {
        P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); host.Desk.Preview(P6Press); host.Frames(8); host.Desk.Key(HandKey.Enter, "", P6Enter); for (int k = 0; k < 40; k++) { host.Tell(); host.Frames(1); } Equal((host.Previews.Count(), host.Desk.Why), (1, (string?)null));
    }

    // Never: "No macro chosen" for one that is chosen and that the shelf does not have yet, or does not show.
    private static void P6DeskLaysWhatTheShelfDoesNotHave()
    {
        foreach (bool stood in new[] { true, false })
        {
            P6DeskHost host = P6DeskOpen(); if (!stood) { host.Taken = null; host.Tell(); host.Frames(5); Equal(host.Desk.Shelf.At, null); } host.Frames(20, shelf: false); host.Engine.Library["new"] = new(1, 8, [0, 3], 4); host.Engine.Workspace++; host.Elsewhere("new");
            Equal(host.Desk.Lay(P6Key), stood ? "The chosen macro is new now, not one. Press again." : "The chosen macro is new. Press again."); Equal(host.Desk.Lay(P6Key), SolveMacros.Again); host.Frames(40, shelf: false); Equal(host.Desk.Lay(P6Key), null); Equal(host.Desk.Stencil.Macro?.Name, "new");
        }
        P6DeskHost filtered = P6DeskOpen(); filtered.Desk.Shelf.Find("one"); filtered.Elsewhere("two"); filtered.Frames(5); for (int k = 0; k < 2; k++) Equal(filtered.Desk.Lay(P6Key), "two is not among the tiles that the shelf shows."); Equal(filtered.Desk.Stencil.Macro, null);
    }

    // Never: a sentence about something that was not there, or about a copy that did not go.
    private static void P6DeskLetsGoOfNothing()
    {
        P6DeskHost host = P6DeskOpen(); host.Engine.Mode = "jumble_on"; host.Tell(); host.Frames(3); Equal((host.Desk.LetGo(P6Press), host.Desk.Why), (false, (string?)null));
        host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); host.Desk.Preview(P6Press); host.Frames(8); Check(host.Desk.Told?.Contains("had no part", StringComparison.Ordinal) == true, "nothing is empty"); host.Tell(); host.Engine.Afterwards = () => { host.Desk.Sockets.Plug("target", 1006); host.Turn(); }; Equal(host.Desk.LetGo(P6Press), false); Equal((host.Desk.Why, host.Desk.Told), ((string?)SocketCopies.Changed, (string?)null));
    }

    // Never: a macro that was not kept goes without a word, because the preview behind it was refused too.
    private static void P6DeskSaysTheKeepBesideThePreview()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Runs = true; host.Refuses = "the name is taken"; for (int k = 0; k < 20 && host.Sent.Count == 0; k++) host.Frames(1);
        desk.Lay(P6Key); host.Frames(4); host.Engine.Pends = 3; desk.Key(HandKey.Enter, "", P6Enter); host.Ends!(); Equal(desk.Why, "the name is taken"); host.Refuses = "the word is too long"; host.Frames(20); Equal(desk.Why, "the name is taken. the word is too long");
    }

    // Never: the program's choice in place of the solver's. A kept macro is the chosen one only where the solver chose none meanwhile, here or elsewhere.
    private static void P6DeskKeepsTheChoiceMadeMeanwhile()
    {
        foreach (string other in new[] { "here", "elsewhere", "refused", "none" })
        {
            P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Runs = true; for (int k = 0; k < 20 && host.Sent.Count == 0; k++) host.Frames(1); if (other == "here") desk.Choose(host.Tile("two"), P6Press); else if (other == "elsewhere") host.Elsewhere("two"); else if (other == "refused") desk.Take(host.Receipt() with { Row = "macro.select", Outcome = CommandOutcome.Refused, Message = "no" });
            host.Ends!(); host.Frames(40); Check(desk.Told?.StartsWith("Kept as one inverse", StringComparison.Ordinal) == true, other + ": it is not kept: " + desk.Told); Equal((host.Taken?.Name, desk.Sockets.Macro?.Name), other is "here" or "elsewhere" ? ("two", (string?)"two") : ("one inverse", (string?)"one inverse"), other);
        }
    }

    // Never: the macro of before, where nobody knows whether the choice was carried out. And a choice is read also where the shelf was closed right after it.
    private static void P6DeskReadsAChoiceOfUnknownOutcome()
    {
        P6DeskHost host = P6DeskOpen(); host.Loses = true; Equal(host.Desk.Choose(host.Tile("two"), P6Press), SessionFeed.OutcomeUnknown); host.Sent.Clear(); Equal(host.Desk.Alone(P6Press), "The chosen macro is two now, not one. Press again."); Equal(host.Sent.Count, 0);
        host = P6DeskOpen(); host.Desk.Choose(host.Tile("two"), P6Press); host.Frames(10, shelf: false); Equal(host.Desk.Offer(KeepWay.Inverse).Why, null); Equal(host.Desk.Sockets.Macro?.Name, "two"); int asked = host.Asked; host.Frames(50, shelf: false); Equal(host.Asked, asked, "it reads on out of sight");
    }

    // "Lay" without a tile of its own is for the chosen macro, and says what keeps it from that one.
    private static void P6DeskLaysOnlyTheChosenMacro()
    {
        // The choice was refused or not sent, and the shelf still shows its tile.
        foreach (bool sent in new[] { true, false }) { P6DeskHost host = P6DeskOpen(); if (sent) host.Refuses = "no"; else host.Shut = "no"; Equal(host.Desk.Choose(host.Tile("two"), P6Press), "no"); Equal(host.Desk.Lay(P6Key), "The chosen macro is one. Press again."); Equal(host.Desk.Lay(P6Key), null); Equal(host.Desk.Stencil.Macro?.Name, "one"); }
        // No tile of it, and the reading fails or Jumble is on.
        foreach (bool jumble in new[] { true, false }) { P6DeskHost host = P6DeskOpen(); host.Taken = null; host.Tell(); host.Frames(5); host.Taken = ("two", 1); if (jumble) host.Engine.Mode = "jumble_on"; else host.Engine.Fails = "the engine is away"; host.Tell(); Equal(host.Desk.Lay(P6Key), jumble ? Stencil.JumbleOn : "the engine is away"); Equal(host.Desk.Stencil.Macro, null); }
        // A macro was kept and is the chosen one, which the shelf does not show yet.
        P6DeskHost kept = P6DeskOpen(); kept.Desk.Keep(kept.Desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); for (int k = 0; k < 40 && kept.Taken?.Name == "one"; k++) kept.Frames(1); Equal(kept.Taken?.Name, "one inverse"); Equal(kept.Desk.Shelf.At?.Macro.Name, "one"); Check(kept.Desk.Lay(P6Key) != null, "it lays the macro of before"); Equal(kept.Desk.Stencil.Macro, null); Equal(kept.Desk.Lay(P6Key), null); Equal(kept.Desk.Stencil.Macro?.Name, "one inverse");
        // A tile that was just pressed is laid at once, also while its choice runs.
        foreach (bool runs in new[] { true, false }) { P6DeskHost pressed = P6DeskOpen(); pressed.Runs = runs; pressed.Desk.Choose(pressed.Tile("two"), P6Press); pressed.Frames(runs ? 5 : 0); Equal(pressed.Desk.Lay(P6Key), null); Equal(pressed.Desk.Stencil.Macro?.Name, "two"); }
    }

    // A choice from before "Keep" whose receipt comes in later is no choice made meanwhile.
    private static void P6DeskSelectsWhatWasKept()
    {
        P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; }); MacroDesk desk = host.Desk; desk.Preview(P6Press); host.Frames(8); host.Runs = true; desk.Choose(host.Tile("two"), P6Press); Action ends = host.Ends!; Equal(desk.Offer(KeepWay.Inverse).Why, MacroDesk.ChoiceRead); host.Frames(3); Equal(desk.Offer(KeepWay.Inverse).Why, MacroDesk.ChoiceRead, "the answer of before is taken for the choice");
        Equal(desk.Keep(desk.Offer(KeepWay.Copy).Offer!, KeepWay.Copy, P6Press), null); ends(); host.Frames(60); Check(desk.Told?.StartsWith("Kept as ", StringComparison.Ordinal) == true, "it is not kept: " + desk.Why); Check(host.Taken?.Name.StartsWith("one rotation ", StringComparison.Ordinal) == true, "the kept macro is not the chosen one: " + host.Taken);
    }

    // Two things that came in are both said, and what had no part in a copy is said as long as the copy is there and when it goes.
    private static void P6DeskKeepsBothSentences()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Runs = true; desk.Alone(P6Press); ulong job = host.Calls; desk.Keep(desk.Offer(KeepWay.Inverse).Offer!, KeepWay.Inverse, P6Press); host.Refuses = "the name is taken"; host.Frames(5); Equal(desk.Why, "the name is taken"); desk.Take(host.Receipt() with { Row = "operation.preview", Job = job, Outcome = CommandOutcome.Refused, Message = "the word is too long" }); Equal(desk.Why, "the name is taken. the word is too long");
        P6DeskHost Shown() { P6DeskHost of = P6DeskOpen(one => { one.Sockets["one"] = P6Three; one.Engine.Roles["target"] = 1005; }); of.Desk.Preview(P6Press); of.Frames(8); Check(of.Desk.Told?.Contains("had no part", StringComparison.Ordinal) == true, "nothing is empty"); return of; }
        host = Shown(); string told = host.Desk.Told!; host.Desk.Key(HandKey.Enter, "", P6Enter); Equal(host.Desk.Told, told); host.Frames(10); Equal(host.Previews.Count(), 1);
        host = Shown(); host.Tell(); host.Engine.Fails = "the engine is away"; Equal(host.Desk.LetGo(P6Press), false); Check(host.Desk.Copies.Shown != null, "the copy is gone"); Equal((host.Desk.Why, host.Desk.Told), ((string?)"the engine is away", (string?)told));
    }

    // No word of the desk weighs a macro, a place or a copy, and none is of the old panel.
    private static void P6DeskNoWordWeighs()
    {
        var said = new List<string>(); foreach (Type of in new[] { typeof(MacroDesk), typeof(SocketCopies), typeof(MacroKeeps), typeof(MacroCombine), typeof(MacroSource) }) said.AddRange(of.GetFields(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static).Where(one => one.IsLiteral && one.FieldType == typeof(string) && !one.Name.EndsWith("Row", StringComparison.Ordinal)).Select(one => (string)one.GetRawConstantValue()!)); Check(said.Count > 14, "no sentences");
        P6DeskHost host = P6DeskOpen(of => { of.Sockets["one"] = P6Three; of.Engine.Roles["target"] = 1005; of.Engine.Roles["buffer_a"] = 1010; of.Row["Core"] = 4; }); MacroDesk desk = host.Desk; desk.Changed += () => said.AddRange(new[] { desk.Line, desk.Why, desk.Told, desk.Asked?.Text, desk.Keeps.Words, desk.Copies.Line, desk.Source.Note }.OfType<string>());
        desk.Preview(P6Press); host.Frames(8); string held = desk.Line; Check(held.StartsWith("one: 1 of ", StringComparison.Ordinal) && held.Contains("holds the Target and buffer A", StringComparison.Ordinal), held); desk.Key(HandKey.Enter, "", P6Enter); host.Frames(5); desk.Combine(Composition.Inverse, P6Press); desk.Keep(desk.Offer(KeepWay.Copy).Offer!, KeepWay.Copy, P6Press); host.Frames(20); desk.Lay(P6Key); host.Frames(5); desk.Type('5'); said.AddRange(Enum.GetValues<Composition>().Select(how => MacroCombine.Of(how, P6Of("x", 2, 1), [P6Of("y", 3, 1)]).Offer!.Words));
        foreach (string text in said) Check(!Regex.IsMatch(text, @"\b(better|best|good|recommend\w*|suggest\w*|safe|solv(e|es|ed|ing) (it|this|the)|fits?|scor\w*|rank\w*|suit\w*|useful|draft|direct|phase|protection|Prepare|Core|Cleanup|Library)\b|KN\d|LG\d", RegexOptions.IgnoreCase) || text.Contains("library is being read") || text.Contains("names in the library"), "a word that weighs, promises or is none of the screen's: " + text);
    }
}
