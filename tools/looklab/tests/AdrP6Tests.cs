using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Window package P6, first half: a macro laid by hand, the shelf and the sockets, without a frame. The host below answers as
// renderer/bridge/host/src/readings/places.rs does; P6TheHostSpeaksAsTheEngine holds its sentences and limits against that file.
internal static partial class Program
{
    static partial void AdrP6Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP6All().Concat(AdrP6DeskAll()).Concat(AdrP6WindowAll()).Concat(AdrP6SayAll()));

    private static IEnumerable<(string Name, Action Run)> AdrP6All() => new (string, Action)[]
    {
        (nameof(P6TheHostSpeaksAsTheEngine), P6TheHostSpeaksAsTheEngine),
        (nameof(P6EveryPlaceIsReachedByKeys), P6EveryPlaceIsReachedByKeys),
        (nameof(P6EveryPlaceIsReachedByPointer), P6EveryPlaceIsReachedByPointer),
        (nameof(P6NothingBeforeTheHandIsThere), P6NothingBeforeTheHandIsThere),
        (nameof(P6TheKeysStartAtTheTarget), P6TheKeysStartAtTheTarget),
        (nameof(P6ArrowsAndCells), P6ArrowsAndCells),
        (nameof(P6PendingIsAskedAgainAtAPace), P6PendingIsAskedAgainAtAPace),
        (nameof(P6TheChosenCopyStaysUnderATremblingPointer), P6TheChosenCopyStaysUnderATremblingPointer),
        (nameof(P6BackIsTheLastCopyOfThePlaceBefore), P6BackIsTheLastCopyOfThePlaceBefore),
        (nameof(P6TwoPlacesAtOnePoint), P6TwoPlacesAtOnePoint),
        (nameof(P6TheHandAsksForPlacesAndNotForMovements), P6TheHandAsksForPlacesAndNotForMovements),
        (nameof(P6ThePreviewIsTheCopyThatWasShown), P6ThePreviewIsTheCopyThatWasShown),
        (nameof(P6ALongMacroComesInParts), P6ALongMacroComesInParts),
        (nameof(P6ARefusalAfterPending), P6ARefusalAfterPending),
        (nameof(P6TheSolveChangesBetweenHandAndRelease), P6TheSolveChangesBetweenHandAndRelease),
        (nameof(P6NoAnswerForAnOlderVersion), P6NoAnswerForAnOlderVersion),
        (nameof(P6AnswersThatContradictThemselves), P6AnswersThatContradictThemselves),
        (nameof(P6EndsOfADrag), P6EndsOfADrag),
        (nameof(P6ADragThatEndsBeforeTheAnswer), P6ADragThatEndsBeforeTheAnswer),
        (nameof(P6AnotherMacroWhileOneIsRead), P6AnotherMacroWhileOneIsRead),
        (nameof(P6ThePointerFindsTheNearestPlace), P6ThePointerFindsTheNearestPlace),
        (nameof(P6TheShelfStandsInTheRailsOrder), P6TheShelfStandsInTheRailsOrder),
        (nameof(P6TheShelfLosesNoMacro), P6TheShelfLosesNoMacro),
        (nameof(P6TheShelfStandsStillUnderThePointer), P6TheShelfStandsStillUnderThePointer),
        (nameof(P6TheShelfByKeysAndItsFurtherShelves), P6TheShelfByKeysAndItsFurtherShelves),
        (nameof(P6TheSocketsShowTheRoles), P6TheSocketsShowTheRoles),
        (nameof(P6WhichSocketsThereAre), P6WhichSocketsThereAre),
        (nameof(P6WhatAValueTakes), P6WhatAValueTakes),
        (nameof(P6WhatIsPluggedInIsCheckedAnew), P6WhatIsPluggedInIsCheckedAnew),
        (nameof(P6ASocketOfAMacroThatIsGone), P6ASocketOfAMacroThatIsGone),
        (nameof(P6SocketsGoWithTheName), P6SocketsGoWithTheName),
        (nameof(P6NoWordWeighsOrPromises), P6NoWordWeighsOrPromises),
    };

    private const string P6PlacesFile = "renderer/bridge/host/src/readings/places.rs";
    private static readonly UserEvent P6Key = UserEvent.Key("L"), P6Enter = UserEvent.Key("Enter"), P6Press = UserEvent.Click("Lay"), P6Release = UserEvent.Click("views");

    // A macro of the host: which pieces of its orbit it moves, by their number in the orbit, and its length.
    private sealed record P6Macro(long Version, int Orbit, int[] Shape, long Turns);

    // The engine as the window sees it. The rotation r carries the piece k of an orbit of n places to k + r, so every place has as
    // many copies through it as the group and the macro give it: of an orbit of 120 places and a macro of three pieces, 180.
    private sealed class P6Host : ISolveReader
    {
        public const string OffSentence = "A macro is laid on the puzzle with Jumble off.", TooLong = ", and only one of up to 150000 can be laid by hand.",
            Parts = " turns, which are too many for one answer. Ask for them in parts.", Lost = "KN5:resource_limit.engine_lost", LostSentence = "The copies of this macro could not be worked out. Ask again.", ForGood = "The program can not work out the copies of this macro.", PlacesForm = "the places of a macro take the macro, a position, a limit and a rotation to go on after";
        // An orbit for each kind of piece: its places have the numbers from First on.
        public static readonly IReadOnlyDictionary<int, (int First, int Count)> Orbits = new Dictionary<int, (int, int)> { [34] = (0, 120), [6] = (1000, 720), [8] = (3000, 1440), [12] = (6000, 3600), [20] = (10000, 7200) };
        public static int? OrbitOf(int position) => Orbits.Where(one => position >= one.Value.First && position < one.Value.First + one.Value.Count).Select(one => (int?)one.Key).FirstOrDefault();

        public readonly Dictionary<string, P6Macro> Library = new();
        public readonly Dictionary<string, int> Roles = new();
        // How often each new question is answered with "pending", and what a question about a macro is refused with after that.
        public int Pends; public string? RefusedAfter, Fails;
        // How often the work on a question breaks before it is done. The second time the engine refuses it for good.
        public int Breaks;
        public string Opening = "o1", Mode = "jumble_off";
        public int State, Workspace;
        public long Now = 1000;
        // The value of a reading that is none of these two, for the tests of the desk.
        public Func<JsonObject, string>? Else;
        // The text as word_source of rust/c600-command/src/recording.rs writes it: one line has the whole word. The name of a macro can hold anything.
        public static string Source(string record, string letters) => $"edition \"2026\";\nmodule copy requires [];\n\n# A copy of `{record}`, not word[9, 9].\nexport command replay() -> record {{ base: Text, id: Text }} effects [preview] {{\n    let r = propose(word[{letters.Replace(",", ", ")}], target(\"operation.preview\"));\n    return record {{ base = receipt_base(r), id = receipt_id(r) }};\n}}\n";
        // What happens under a reading, before the engine answers and after it.
        public Action? Meanwhile, Afterwards;
        public readonly List<string> Asked = new();
        public readonly List<StencilPreview> Previews = new();
        public readonly Stencil Stencil;
        private readonly Dictionary<string, int> begun = new(), broke = new();

        public P6Host(int limit = StencilRequests.PageLimit)
        {
            Stencil = new(new StencilPlaces(OrbitOf, orbit => Enumerable.Range(Orbits[orbit].First, Orbits[orbit].Count).Reverse().ToArray(),
                cell => Orbits.SelectMany(one => Enumerable.Range(0, one.Value.Count).Where(at => at % 60 == cell % 60).Select(at => one.Value.First + at)).ToArray()), () => Roles.TryGetValue("target", out int at) ? at : null, limit);
            Library["one"] = new(1, 6, [0, 5, 300], 14);
            Tell();
        }

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        public CommandReceipt Receipt() => new(1, "invoke", null, null, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, "solve", true, HistoryChange.None, null, 0,
            new HistoryPlace(null, null, 0, 0, null, null), new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = SolveMoment.Of(Opening, Revision.ToJsonString()) };
        public void Tell() => Stencil.Take(Receipt());
        public void Turn() { State++; Tell(); }

        public SolveMacro Macro(string name) => Library[name] is var held ? new("macro/" + name, held.Version, name, $"{{\"record\":\"macro/{name}\",\"version\":{held.Version}}}", new SolveWord("full", held.Turns, name), null, Effect: $"[[{held.Orbit},{held.Shape.Length},{held.Shape.Length}]]") : throw new Exception();
        public bool Lift(string name, UserEvent? by = null, bool drag = false) => Stencil.Lift(Macro(name), Library[name].Orbit, by ?? P6Press, drag);
        // Frames of the window, until nothing is asked any more.
        public P6Host Frames(int count = 400)
        {
            for (int quiet = 0; count-- > 0 && quiet < 5;) { int asked = Asked.Count; Now += 16; if (Stencil.Step(this, Now) is { } preview) Previews.Add(preview); quiet = Asked.Count == asked && !Stencil.Waits ? quiet + 1 : 0; }
            return this;
        }

        // The rotations of the copies through a place, by the engine's order.
        public int[] Through(string name, int position)
        {
            P6Macro macro = Library[name]; (int first, int n) = Orbits[macro.Orbit];
            return position < first || position >= first + n ? [] : macro.Shape.SelectMany(at => Enumerable.Range(0, StencilRequests.Rotations / n).Select(k => ((position - first - at) % n + n) % n + k * n)).Order().ToArray();
        }
        public static long Turns(P6Macro macro, int rotation) => rotation == 0 ? macro.Turns : macro.Turns * (1 + rotation % 3) - rotation % 2;
        public static int Letter(int rotation, long at) => (int)((rotation * 31L + at * 7) % 1200 + 1) * (at % 2 == 0 ? 1 : -1);
        public int[] Letters(string name, int rotation) => Enumerable.Range(0, (int)Turns(Library[name], rotation)).Select(at => Letter(rotation, at)).ToArray();
        // Whether the copy moves the place.
        private bool Moves(P6Macro macro, int rotation, int position) => Orbits[macro.Orbit] is var (first, n) && macro.Shape.Any(at => first + (at + rotation) % n == position);

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Asked.Add(request.Json);
            Action? meanwhile = Meanwhile; Meanwhile = null; meanwhile?.Invoke();
            SolveAnswer<T> answer = Fails != null ? request.Failed(Fails) : request.Read(Answer(request.Json), present);
            Action? afterwards = Afterwards; Afterwards = null; afterwards?.Invoke();
            return answer;
        }

        public string Answer(string request)
        {
            JsonObject asked = JsonNode.Parse(request)!.AsObject(); string value = "null", refused = "null";
            try { value = (string)asked["read"]! is var read && read == "macro.places" ? Places(asked) : read == "macro.placed" ? Placed(asked) : Else!(asked); }
            catch (P6Refused why) { refused = new JsonObject { ["code"] = why.Code, ["message"] = why.Message, ["passes"] = why.Code == Lost }.ToJsonString(); }
            return $"{{\"version\":1,\"read\":{asked["read"]!.ToJsonString()},\"request\":{request},\"opening\":\"{Opening}\",\"revision\":{Revision.ToJsonString()},\"reading\":{{\"session\":\"solve\",\"epoch\":1,\"order\":{State},\"generation\":1}},\"refused\":{refused},\"value\":{value}}}";
        }

        private P6Macro Named(JsonObject asked)
        {
            if (Mode != "jumble_off") throw new P6Refused("KN5:input.retained_tool_needs_jumble_off", OffSentence);
            string record = (string)asked["macro"]!["record"]!; long version = (long)asked["macro"]!["version"]!;
            if (!Library.TryGetValue(record["macro/".Length..], out P6Macro? held)) throw new P6Refused("KN2:input.named_object_invalid", $"There is no macro `{record}`.");
            if (held.Version != version) throw new P6Refused("KN5:stale.revision_changed", $"`{record}` is at version {held.Version} now, not {version}.");
            if (held.Turns > 150_000) throw new P6Refused("KN2:input.named_object_invalid", $"This macro has {held.Turns} turns{TooLong}");
            return held;
        }

        // Whether the thread is still at it. What it finds out about the macro itself comes after that.
        private bool Works(JsonObject asked, string about)
        {
            string question = asked["macro"]!.ToJsonString() + about; int times = begun.GetValueOrDefault(question);
            if (times < Pends) { begun[question] = times + 1; return true; }
            int breaks = broke.GetValueOrDefault(question);
            if (breaks < Breaks) { broke[question] = breaks + 1; throw breaks == 0 ? new P6Refused(Lost, LostSentence) : new P6Refused("KN2:input.named_object_invalid", ForGood); }
            return RefusedAfter == null ? false : throw new P6Refused("KN2:input.named_object_invalid", RefusedAfter);
        }

        private string Places(JsonObject asked)
        {
            int limit = (int)asked["limit"]!, position = (int)asked["at"]!["position"]!; int? after = (int?)asked["after"];
            if (asked.Count != 5 || !asked.ContainsKey("after") || limit is < 1 or > 200 || after is < 0 or > 7199) throw new P6Refused("KN5:input.argument_form", PlacesForm);
            P6Macro macro = Named(asked);
            if (Works(asked, "at" + position)) return """{"next":null,"pending":true,"places":[]}""";
            (int first, int n) = Orbits[macro.Orbit]; var rows = new List<string>(); int bytes = 0, last = 0; bool cut = false;
            foreach (int r in Through((string)asked["macro"]!["record"]! is var record ? record["macro/".Length..] : "", position).Where(r => after == null || r > after))
            {
                int[] moves = macro.Shape.Take(200).ToArray(); bytes += 100 + 16 * moves.Length;
                if (rows.Count == limit || rows.Count > 0 && bytes + 64 > 32 * 1024) { cut = true; break; }
                string pairs = string.Join(",", moves.Select((at, k) => $"[{first + (at + r) % n},{first + (macro.Shape[(k + 1) % macro.Shape.Length] + r) % n}]"));
                string holds = string.Join(",", new[] { "target", "buffer_a", "buffer_b" }.Where(role => Roles.TryGetValue(role, out int at) && Moves(macro, r, at)).Select(role => $"\"{role}\""));
                rows.Add($"{{\"holds\":[{holds}],{(macro.Shape.Length > 200 ? "\"more\":true," : "")}\"moves\":[{pairs}],\"rotation\":{r},\"turns\":{Turns(macro, r)}}}"); last = r;
            }
            return $"{{\"next\":{(cut ? last.ToString() : "null")},\"pending\":false,\"places\":[{string.Join(",", rows)}]}}";
        }

        private string Placed(JsonObject asked)
        {
            int rotation = (int)asked["rotation"]!; long? limit = (long?)asked["limit"], after = (long?)asked["after"];
            if (asked.Count is not (3 or 5) || (asked.Count == 5 && (limit is not (>= 1 and <= 8000) || after is not >= 0))) throw new P6Refused("KN5:input.argument_form", "a copy of a macro takes");
            P6Macro macro = Named(asked);
            if (Works(asked, "under" + rotation)) return """{"effect":null,"letters":null,"next":null,"notice":null,"pending":true,"source":null,"turns":null}""";
            long turns = Turns(macro, rotation), from = after ?? 0, end = Math.Min(turns, from + (limit ?? turns)); string effect = $"[[{macro.Orbit},{macro.Shape.Length},{macro.Shape.Length}]]";
            if (limit == null && turns > 8000) return $"{{\"effect\":{effect},\"letters\":null,\"next\":null,\"notice\":\"This copy has {turns}{Parts}\",\"pending\":false,\"source\":null,\"turns\":{turns}}}";
            if (from >= turns) throw new P6Refused("KN5:input.argument_form", "a copy of a macro takes");
            var letters = new StringBuilder(); for (long at = from; at < end; at++) letters.Append(at == from ? "" : ",").Append(Letter(rotation, at));
            return $"{{\"effect\":{effect},\"letters\":[{letters}],\"next\":{(end < turns ? end.ToString() : "null")},\"notice\":null,\"pending\":false,\"source\":{(turns > 8000 || limit != null ? "null" : JsonSerializer.Serialize(Source((string)asked["macro"]!["record"]!, letters.ToString())))},\"turns\":{turns}}}";
        }

        // The places of an orbit as a view would draw them: a grid of points, ten apart.
        public const int Across = 90;
        public static (double X, double Y) Spot(int position) => OrbitOf(position) is { } orbit && Orbits[orbit].First is var first ? ((position - first) % Across * 10, (position - first) / Across * 10) : throw new Exception("no place");
        public void Draw(int orbit, string view = "global", Func<int, bool>? drawn = null) =>
            Stencil.Take(new StencilField(view, Enumerable.Range(Orbits[orbit].First, Orbits[orbit].Count).Where(at => drawn?.Invoke(at) ?? true).Select(at => new StencilPoint(at, Spot(at).X, Spot(at).Y, 0)), 4));
        public bool Point(int position, double off = 0, string view = "global") => Stencil.Point(view, Spot(position).X + off, Spot(position).Y);
        public (int?, int?) Stands => (Stencil.Place, Stencil.Shown?.Rotation);
    }

    private sealed class P6Refused(string code, string message) : Exception(message) { public string Code => code; }

    private static void P6TheHostSpeaksAsTheEngine()
    {
        string engine = Repo(P6PlacesFile);
        foreach (string sentence in new[] { P6Host.OffSentence, P6Host.PlacesForm, P6Host.Parts, P6Host.LostSentence, "There is no macro `{record}`.", "`{record}` is at version {} now, not {version}." })
            Check(engine.Contains(sentence, StringComparison.Ordinal), "the engine does not say: " + sentence);
        Check(engine.Contains("const LETTERS: usize = 8_000;") && engine.Contains("const TURNS: usize = 150_000;") && engine.Contains("PAGE_BYTES / 4"), "the engine has other limits");
        Equal(Stencil.JumbleOn, P6Host.OffSentence); Equal(StencilRequests.PartLimit, 8000); Check(Repo("renderer/bridge/host/src/readings/places.rs").Contains("const STEP: usize = 100_000;"), "another step");
        // A reader takes what the engine writes, and a field that it does not know changes nothing.
        var host = new P6Host(); string reference = host.Macro("one").Reference; SolveRequest<StencilPage> places = StencilRequests.Places(reference, 1005, null, 2);
        Equal(places.Json, """{"read":"macro.places","macro":{"record":"macro/one","version":1},"at":{"position":1005},"limit":2,"after":null}""");
        JsonNode answer = JsonNode.Parse(host.Answer(places.Json))!; answer["value"]!["later"] = 1; answer["value"]!["places"]![0]!["later"] = new JsonArray();
        SolveMoment present = host.Receipt().Moment!;
        Sequence(((SolveTold<StencilPage>)places.Read(answer.ToJsonString(), present)).Value.Copies.Select(copy => copy.Rotation), host.Through("one", 1005).Take(2));
        Equal(StencilRequests.Placed(reference, 512, 14, 0).Json, """{"read":"macro.placed","macro":{"record":"macro/one","version":1},"rotation":512}""");
        Equal(StencilRequests.Placed(reference, 512, 8001, 8000).Json, """{"read":"macro.placed","macro":{"record":"macro/one","version":1},"rotation":512,"limit":8000,"after":8000}""");
    }

    // Test 1 of the brief. Every copy through every place of an orbit of each kind, in the engine's order and back.
    private static void P6EveryPlaceIsReachedByKeys()
    {
        foreach ((int orbit, int limit, int[] shape) in new[] { (34, 7, new[] { 0 }), (6, 200, [0, 5, 70]), (8, 2, [0]), (12, 200, [0]), (20, 1, [0]) })
        {
            var host = new P6Host(limit); host.Library["one"] = new(1, orbit, shape, 14); (int first, int n) = P6Host.Orbits[orbit];
            (int?, int?)[] all = Enumerable.Range(first, n).SelectMany(at => host.Through("one", at).Select(r => ((int?)at, (int?)r))).ToArray(); Equal(all.Length, shape.Length * 7200);
            const int some = 1000;
            Check(host.Lift("one", P6Key), "it is not taken in hand"); host.Frames();
            for (int k = 0; k < all.Length; k++) { if (host.Stands != all[k]) throw new Exception($"O{orbit}: {host.Stands} and not {all[k]}"); host.Stencil.Copies(1); while (host.Stencil.Waits) { host.Now += 16; host.Stencil.Step(host, host.Now); } }
            Equal(host.Stands, all[0], "after the last copy the first one again");
            for (int k = 1; k <= some; k++) { host.Stencil.Copies(-1); while (host.Stencil.Waits) { host.Now += 16; host.Stencil.Step(host, host.Now); } if (host.Stands != all[^k]) throw new Exception($"O{orbit} back: {host.Stands} and not {all[^k]}"); }
            Equal(host.Previews.Count, 0);
        }
    }

    private static void P6EveryPlaceIsReachedByPointer()
    {
        foreach (int orbit in P6Host.Orbits.Keys)
        {
            var host = new P6Host(); host.Library["one"] = new(1, orbit, orbit == 6 ? [0, 5, 70] : [0], 14); host.Draw(orbit); host.Lift("one"); (int first, int n) = P6Host.Orbits[orbit];
            for (int at = first; at < first + n; at++)
            {
                int[] through = host.Through("one", at); host.Point(at); host.Frames(3);
                foreach (int r in through) { if (host.Stands != (at, r)) throw new Exception($"O{orbit}: {host.Stands} and not {(at, r)}"); host.Stencil.Wheel(1); while (host.Stencil.Waits) { host.Now += 16; host.Stencil.Step(host, host.Now); } }
                if (host.Stands != (at, through[0])) throw new Exception("the wheel does not go round");
            }
            // Back over the first copy is the last one of the same place: the wheel leaves no place.
            host.Stencil.Wheel(-1); host.Frames(); Equal(host.Stands, (first + n - 1, host.Through("one", first + n - 1)[^1]));
        }
    }

    // Never: a place is marked, listed or said before the hand is there.
    private static void P6NothingBeforeTheHandIsThere()
    {
        var host = new P6Host(); host.Draw(6); host.Point(1005); host.Frames(); Equal((host.Stencil.Place, host.Asked.Count), ((int?)null, 0));
        host.Lift("one"); host.Frames(); Equal((host.Stencil.Place, host.Stencil.Shown, host.Asked.Count, host.Stencil.Line), ((int?)null, (StencilCopy?)null, 0, "one is in hand"));
        host.Stencil.Point("global", 5, 5); host.Frames(); Equal((host.Stencil.Place, host.Asked.Count), ((int?)null, 0), "between the places");
        host.Point(1005); Check(host.Stencil.Shown == null && host.Stencil.Line.EndsWith(Stencil.NotKnown, StringComparison.Ordinal), "a copy is said before the engine answered"); host.Frames(); Equal(host.Stands, (1005, host.Through("one", 1005)[0]));
        host.Stencil.Point("global", 5, 5); Equal((host.Stencil.Place, host.Stencil.Shown), ((int?)null, (StencilCopy?)null), "the copy stays behind the hand");
        // Of the public members none gives a list of places.
        Check(typeof(Stencil).GetProperties().All(one => one.PropertyType == typeof(string) || !typeof(System.Collections.IEnumerable).IsAssignableFrom(one.PropertyType)), "the stencil lists something");
        // Without a solve, with Jumble on, without a word and with nothing that it moves, it is not taken in hand, and says why.
        SolveMacro macro = host.Macro("one");
        foreach ((SolveMacro of, string why) in new[] { (macro with { Word = null, Refusal = new("x", "it has no word") }, "it has no word"), (macro with { Word = null }, Stencil.NoWord), (macro with { Effect = "[]" }, Stencil.NoPiece), (macro with { Effect = "[[-1,2,2]]" }, Stencil.NoPiece) })
        { Check(!host.Stencil.Lift(of, 6, P6Key), "it is taken in hand"); Equal((host.Stencil.InHand, host.Stencil.Why), (false, (string?)why)); }
        Check(!new Stencil(new StencilPlaces(P6Host.OrbitOf, _ => [], _ => []), () => null).Lift(macro, 6, P6Key), "without a solve");
    }

    private static void P6TheKeysStartAtTheTarget()
    {
        var host = new P6Host(); host.Roles["target"] = 1044; host.Lift("one", P6Key); host.Frames(); Equal(host.Stands, (1044, host.Through("one", 1044)[0])); Sequence(host.Stencil.Shown!.Holds, new[] { "target" });
        // A Target of an orbit that the macro leaves alone is no place for it.
        host.Roles["target"] = 7; host.Lift("one", P6Key); host.Frames(); Equal(host.Stencil.Place, 1000);
        // With the mouse nothing is there before the pointer or a key names a place.
        host.Lift("one"); Equal(host.Stencil.Place, null); host.Stencil.Copies(1); host.Frames(); Equal(host.Stencil.Place, 1000);
        // An effect that is still worked out: the pointer finds the place, and the keys say why they do not.
        host.Roles.Clear(); host.Stencil.Lift(host.Macro("one") with { Effect = null, Pending = true }, null, P6Key); Equal((host.Stencil.Place, host.Stencil.Why), ((int?)null, (string?)Stencil.NoStart)); Check(host.Stencil.InHand, "it is put back");
        host.Draw(6); host.Point(1005); host.Point(1005, 9); host.Point(1005); host.Frames(); Equal(host.Stencil.Place, 1005);
    }

    private static void P6ArrowsAndCells()
    {
        var host = new P6Host(); host.Draw(6, "global", at => at != 1300); host.Lift("one", P6Key); host.Frames();
        foreach ((int dx, int dy, int to) in new[] { (1, 0, 1001), (0, 1, 1001 + P6Host.Across), (-1, 0, 1000 + P6Host.Across), (0, -1, 1000) }) { Check(host.Stencil.Arrow("global", dx, dy), "an arrow does nothing"); host.Frames(); Equal(host.Stencil.Place, to); }
        Check(!host.Stencil.Arrow("global", -1, 0), "beyond the edge"); Equal(host.Stencil.Place, 1000);
        // A place that is not drawn is left in the orbit's order, and so is every place where the view has no picture yet.
        while (host.Stencil.Place != 1300) { host.Stencil.Copies(1); host.Frames(8); }
        host.Stencil.Arrow("global", 0, 1); Equal(host.Stencil.Place, 1301); host.Stencil.Arrow("local", -1, 0); Equal(host.Stencil.Place, 1300);
        // Cell 5 as the solver names it is the fifth one, by its number or its name; again it is its following place, and round.
        int[] in5 = Enumerable.Range(0, 720).Where(at => at % 60 == 4).Select(at => 1000 + at).ToArray();
        foreach (string text in new[] { "5", "C5", " c5 " }.Concat(Enumerable.Repeat("5", in5.Length - 2))) { Check(host.Stencil.Cell(text), "no such cell"); }
        Equal(host.Stencil.Place, in5[0]); host.Stencil.Cell("5"); Equal(host.Stencil.Place, in5[1]);
        foreach (string bad in new[] { "0", "601", "", "x", "O05" }) { Check(!host.Stencil.Cell(bad), "a cell that is none"); Equal((host.Stencil.Place, host.Stencil.Why), (in5[1], (string?)CapNaming.BadCap)); }
        host.Frames(); Equal(host.Stands, (in5[1], host.Through("one", in5[1])[^1]), "not the copy that was seen there last"); Equal(host.Stencil.Why, null, "the reason stays behind a copy that is shown");
    }

    private static void P6PendingIsAskedAgainAtAPace()
    {
        var host = new P6Host { Pends = 4 }; host.Draw(6); host.Lift("one"); host.Point(1005);
        var at = new List<long>(); for (int frame = 0; frame < 60 && host.Stencil.Shown == null; frame++) { int asked = host.Asked.Count; host.Now += 8; host.Stencil.Step(host, host.Now); if (host.Asked.Count > asked) at.Add(host.Now); if (host.Stencil.Shown == null) Check(host.Stencil.Waits && host.Stencil.Line.EndsWith(Stencil.NotKnown, StringComparison.Ordinal), "pending looks like an answer"); }
        Equal(at.Count, 5); Check(at.Zip(at.Skip(1)).All(pair => pair.Second - pair.First >= 40), "it asks at every frame"); Equal(host.Stands, (1005, host.Through("one", 1005)[0]));
        // Meanwhile the hand goes elsewhere, and only the place where it is now is asked for.
        host.Point(1010); host.Now += 50; host.Stencil.Step(host, host.Now); host.Point(1011); int before = host.Asked.Count; host.Frames(); Check(host.Asked.Skip(before).All(one => one.Contains("\"position\":1011", StringComparison.Ordinal)), "a place that nobody looks at is asked for"); Equal(host.Stencil.Place, 1011);
        // A host that fails says so, and the place is asked for again when the hand comes back to it.
        host.Pends = 0; host.Fails = "the engine is away"; host.Point(1020); host.Frames(); Equal((host.Stencil.Why, host.Stencil.Shown, host.Stencil.InHand), ((string?)"the engine is away", (StencilCopy?)null, true)); int failed = host.Asked.Count; host.Frames(); Equal(host.Asked.Count, failed, "it asks for ever");
        host.Fails = null; host.Point(1021); host.Frames(); host.Point(1020); host.Frames(); Equal(host.Stands, (1020, host.Through("one", 1020)[0]));
    }

    // Test 2 of the brief.
    private static void P6TheChosenCopyStaysUnderATremblingPointer()
    {
        var host = new P6Host(); host.Library["one"] = new(1, 6, [0, 5, 300], 14); host.Draw(6); host.Lift("one"); host.Point(1005); host.Frames(); int[] through = host.Through("one", 1005);
        for (int k = 0; k < 4; k++) host.Stencil.Wheel(1);
        Equal(host.Stands, (1005, through[4])); int asked = host.Asked.Count;
        for (int k = 0; k < 50; k++) { host.Point(1005, k % 7 / 2.0 - 1.5); host.Frames(1); Equal(host.Stands, (1005, through[4]), "the copy is lost under a trembling pointer"); }
        // Also over the edge to the neighbour and back, and to nowhere and back.
        host.Point(1006); host.Frames(); host.Stencil.Wheel(1); host.Point(1005); host.Frames(); Equal(host.Stands, (1005, through[4])); host.Stencil.Point("global", 55, 5); host.Point(1005); host.Frames(); Equal(host.Stands, (1005, through[4]));
        host.Point(1006); host.Frames(); Equal(host.Stands, (1006, host.Through("one", 1006)[1])); Equal(host.Asked.Count, asked + 1, "a place that is known is asked for again");
        // After a role has changed it is the same copy, and what it holds is told anew.
        host.Point(1005); host.Roles["buffer_a"] = 1005; host.Workspace++; host.Tell(); Equal(host.Stencil.Shown, null, "the copy of the state before"); host.Frames(); Equal(host.Stands, (1005, through[4])); Sequence(host.Stencil.Shown!.Holds, new[] { "buffer_a" });
        // After a key the pointer that rests does not take the hand back, and one that moves does.
        host.Stencil.Arrow("global", 0, 1); host.Frames(); int to = 1005 + P6Host.Across; Equal(host.Stencil.Place, to); host.Point(1005, 1); host.Point(1005, -1); Equal(host.Stencil.Place, to, "the resting pointer takes the hand back"); host.Point(1007); Equal(host.Stencil.Place, 1007);
        // The same with a pointer that was not over a view before the key.
        host.Lift("one", P6Key); host.Point(1007); Equal(host.Stencil.Place, 1000); host.Point(1007, 2); Equal(host.Stencil.Place, 1000); host.Point(1008); Equal(host.Stencil.Place, 1008);
        // Another macro begins anew.
        host.Library["two"] = new(1, 6, [0, 5, 300], 14); host.Lift("two"); host.Point(1005); host.Frames(); Equal(host.Stands, (1005, through[0]));
    }

    private static void P6BackIsTheLastCopyOfThePlaceBefore()
    {
        foreach (int limit in new[] { 200, 3, 1 })
        {
            var host = new P6Host(limit); host.Lift("one", P6Key); host.Frames(); host.Stencil.Cell("C10"); host.Frames(); int[] before = host.Through("one", 1008), here = host.Through("one", 1009);
            Equal(host.Stands, (1009, here[0])); host.Stencil.Copies(-1); Equal(host.Stencil.Shown, null, "a copy is shown before the last one is known"); host.Frames(); Equal(host.Stands, (1008, before[^1]));
            Check(limit == 200 || host.Stencil.Line.Contains(Stencil.NotAll, StringComparison.Ordinal), "it says that it knows all copies"); Equal(host.Stencil.Line.Contains($"copy {before.Length} of {before.Length} here", StringComparison.Ordinal), limit == 200, host.Stencil.Line);
            // All copies of it, the last one first; a chosen one from before is not where going back begins.
            for (int k = 2; k <= before.Length; k++) { host.Stencil.Copies(-1); host.Frames(); Equal(host.Stands, (1008, before[^k])); }
            host.Stencil.Copies(-1); host.Frames(); Equal(host.Stands, (1007, host.Through("one", 1007)[^1])); host.Stencil.Copies(1); host.Frames(); Equal(host.Stands, (1008, before[0]));
            // Before the first place of the orbit stands its last one.
            host.Stencil.Cell("C1"); host.Frames(); host.Stencil.Copies(-1); host.Frames(); Equal(host.Stands, (1719, host.Through("one", 1719)[^1]));
        }
        // While the engine works, the same key waits and the other one turns back.
        var slow = new P6Host { Pends = 1000 }; slow.Lift("one", P6Key); slow.Frames(3); Check(!slow.Stencil.Copies(1), "it passes a place that nobody has seen"); Equal(slow.Stencil.Place, 1000); slow.Stencil.Copies(-1); Equal(slow.Stencil.Place, 1719); Check(!slow.Stencil.Copies(-1), "it passes it backwards"); slow.Stencil.Copies(1); Equal(slow.Stencil.Place, 1000);
    }

    private static void P6TwoPlacesAtOnePoint()
    {
        var host = new P6Host(); host.Stencil.Take(new StencilField("local", [new(1005, 50, 50, 3), new(1044, 50, 50.1, 1), new(1100, 90, 50, 0), new(7, 50, 50, 0)], 6)); host.Lift("one"); host.Stencil.Point("local", 51, 50); host.Frames();
        int[] front = host.Through("one", 1044), behind = host.Through("one", 1005); Equal(host.Stands, (1044, front[0]), "the one in front first, and none of an orbit that the macro leaves alone");
        foreach ((int, int) wanted in front.Skip(1).Select(r => (1044, r)).Concat(behind.Select(r => (1005, r))).Append((1044, front[0]))) { host.Stencil.Wheel(1); host.Frames(); Equal(host.Stands, wanted); host.Stencil.Point("local", 50, 51); Equal(host.Stands, wanted, "the pointer goes back to the one in front"); }
        host.Stencil.Wheel(-1); host.Frames(); Equal(host.Stands, (1005, behind[^1]));
    }

    // Never: the hand asks the engine at every movement.
    private static void P6TheHandAsksForPlacesAndNotForMovements()
    {
        var host = new P6Host(); host.Draw(6); host.Lift("one"); for (int k = 0; k < 300; k++) { host.Point(1005 + k / 100, k % 5 / 2.0); host.Frames(1); }
        Equal(host.Asked.Count, 3); Check(host.Asked.All(one => one.Contains("macro.places", StringComparison.Ordinal)), "a word is asked for before the solver lets go");
        // Three places in one frame: only the last one is asked for.
        host.Point(1020); host.Point(1021); host.Point(1022); host.Frames(); Equal(host.Asked.Count, 4); Check(host.Asked[^1].Contains("\"position\":1022", StringComparison.Ordinal), "a place that the hand has left"); host.Frames(100); Equal(host.Asked.Count, 4);
    }

    // Test 3 of the brief.
    private static void P6ThePreviewIsTheCopyThatWasShown()
    {
        var host = new P6Host { Pends = 2 }; host.Draw(6); host.Lift("one", P6Press, drag: true); host.Point(1005); host.Frames(); host.Stencil.Wheel(1); host.Stencil.Wheel(1); int shown = host.Stencil.Shown!.Rotation; Equal(shown, host.Through("one", 1005)[2]);
        Check(host.Stencil.LetGo(P6Release), "it is not let go"); Equal((host.Stencil.InHand, host.Stencil.Held!.Rotation, host.Stencil.Place, host.Previews.Count), (false, shown, (int?)1005, 0));
        // The pointer is free: what it does now changes nothing.
        host.Point(1100); host.Stencil.Wheel(1); host.Stencil.Copies(1); Equal(host.Stencil.Held!.Rotation, shown); host.Frames();
        StencilPreview preview = host.Previews.Single(); Equal(preview.By, P6Release); Equal((preview.Row, Presses.Commits(preview.Row)), (PreviewWords.BuildRow, false)); Equal(host.Stencil.Held, null);
        Equal(preview.Args, $$$"""{"draft":{"recipe":[{"kind":"word","moves":[{{{string.Join(",", host.Letters("one", shown))}}}]}]}}"""); Equal(host.Asked.Count(one => one.Contains("macro.placed", StringComparison.Ordinal)), 3); host.Frames(); Equal(host.Previews.Count, 1, "it goes out twice");
        // While a further copy is still looked for, the one that is shown goes out.
        host = new P6Host(1); host.Draw(6); host.Lift("one"); host.Point(1005); host.Frames(); host.Stencil.Wheel(1); Check(host.Stencil.Waits, "nothing is looked for"); host.Stencil.LetGo(P6Press); host.Frames(); Equal(host.Previews.Single().Args, StencilRequests.Recipe(host.Letters("one", host.Through("one", 1005)[0])));
        // Before the engine has answered there is no copy to preview: a key and a press leave the macro in hand. (A drag waits: P6ADragThatEndsBeforeTheAnswer.)
        {
            host = new P6Host { Pends = 1000 }; host.Draw(6); host.Lift("one", P6Press); host.Point(1005); host.Frames(10); Check(!host.Stencil.LetGo(P6Enter) && host.Stencil.InHand, "Enter ends it"); Equal(host.Stencil.Why, Stencil.NotTold);
            Check(!host.Stencil.LetGo(P6Release), "a copy that nobody saw goes out"); Equal((host.Stencil.InHand, host.Stencil.Why), (true, (string?)Stencil.NotTold)); host.Pends = 0; host.Frames(); Equal(host.Previews.Count, 0);
        }
    }

    private static void P6ALongMacroComesInParts()
    {
        var host = new P6Host { Pends = 1 }; host.Library["long"] = new(1, 6, [0, 5, 300], 20_000); host.Draw(6); host.Lift("long"); host.Point(1005); host.Frames(); int shown = host.Stencil.Shown!.Rotation; long turns = host.Stencil.Shown.Turns; host.Stencil.LetGo(P6Press); host.Frames();
        Equal(host.Previews.Single().Args, StencilRequests.Recipe(host.Letters("long", shown))); string[] parts = host.Asked.Where(one => one.Contains("macro.placed", StringComparison.Ordinal)).ToArray(); Equal(parts.Length, (int)((turns + 7999) / 8000) + 1); Check(parts[^1].Contains($"\"limit\":8000,\"after\":{(turns - 1) / 8000 * 8000}", StringComparison.Ordinal), parts[^1]);
        // After a change of the solve between two parts no letter is missing or stands twice.
        host.Previews.Clear(); host.Lift("long"); host.Point(1005); host.Frames(); host.Stencil.LetGo(P6Press); for (int k = 0; k < 2; k++) { host.Now += 50; Equal(host.Stencil.Step(host, host.Now), null, "a part goes out alone"); }
        host.Turn(); Check(host.Stencil.Held != null, "it is lost"); host.Frames(); Equal(host.Previews.Single().Args, StencilRequests.Recipe(host.Letters("long", shown)));
        // Of more letters than a step takes there are more steps, in their order.
        JsonArray recipe = JsonNode.Parse(StencilRequests.Recipe(Enumerable.Repeat(1, 100_000).Append(-2).ToArray()))!["draft"]!["recipe"]!.AsArray(); Sequence(recipe.Select(step => step!["moves"]!.AsArray().Count), new[] { 100_000, 1 }); Equal((int)recipe[1]!["moves"]![0]!, -2);
        // One that is too long to be laid says so with the engine's sentence, and is not in hand any more.
        host.Library["huge"] = new(1, 6, [0, 5, 300], 150_001); host.Lift("huge", P6Key); host.Frames(); Equal((host.Stencil.InHand, host.Stencil.Why), (false, (string?)("This macro has 150001 turns" + P6Host.TooLong)));
    }

    private static void P6ARefusalAfterPending()
    {
        // While the hand is there, and after it has let go.
        var host = new P6Host { Pends = 2, RefusedAfter = "This macro has no turns." }; host.Lift("one", P6Key); host.Frames(); Equal((host.Stencil.InHand, host.Stencil.Place, host.Stencil.Why, host.Asked.Count), (false, (int?)null, (string?)"This macro has no turns.", 3));
        host = new P6Host(); host.Lift("one", P6Key); host.Frames(); (host.Pends, host.RefusedAfter) = (2, "This macro has no turns."); host.Stencil.LetGo(P6Enter); host.Frames(); Equal((host.Stencil.Held, host.Previews.Count, host.Stencil.Why), ((StencilCopy?)null, 0, (string?)"This macro has no turns."));
        // Work that broke is asked for once more, and the solver sees none of it: at a place, and for a copy that was let go.
        host = new P6Host { Breaks = 1 }; host.Lift("one", P6Key); host.Frames(1); Equal((host.Stencil.InHand, host.Stencil.Waits, host.Stencil.Why), (true, true, (string?)null)); host.Frames(); Equal((host.Stands, host.Asked.Count), ((1000, host.Through("one", 1000)[0]), 2)); host.Stencil.LetGo(P6Enter); host.Frames(); Equal((host.Previews.Count, host.Asked.Count), (1, 4));
        // Where it breaks again the engine refuses it for good, and nobody asks any more.
        host = new P6Host { Breaks = 2 }; host.Lift("one", P6Key); host.Frames(); Equal((host.Stencil.InHand, host.Stencil.Why, host.Asked.Count), (false, (string?)P6Host.ForGood, 2)); host.Frames(100); Equal(host.Asked.Count, 2, "it asks after a refusal that does not pass");
    }

    private static void P6TheSolveChangesBetweenHandAndRelease()
    {
        // The change came before the release: the copy of the state before is not let go.
        var host = new P6Host(); host.Draw(6); host.Lift("one"); host.Point(1005); host.Frames(); host.Stencil.Wheel(1); int shown = host.Stencil.Shown!.Rotation; host.Turn(); Check(!host.Stencil.LetGo(P6Press), "a copy of the state before goes out"); Equal(host.Stencil.Why, Stencil.NotTold); host.Frames(); Equal(host.Stands, (1005, shown)); host.Stencil.LetGo(P6Press); host.Frames(); Equal(host.Previews.Count, 1);
        // It came after the release: the same copy goes out, read in the state that is.
        host.Lift("one"); host.Point(1005); host.Frames(); host.Stencil.LetGo(P6Press); host.Turn(); host.Frames(); Equal(host.Previews[^1].Args, StencilRequests.Recipe(host.Letters("one", host.Through("one", 1005)[0])));
        // The host is ahead of the window: its answer is of another state, and is asked for again when the receipt is there.
        host.Lift("one"); host.Point(1010); host.State++; host.Frames(20); Equal((host.Stencil.Shown, host.Stencil.InHand, host.Stencil.Why), ((StencilCopy?)null, true, (string?)null)); host.Tell(); host.Frames(); Equal(host.Stands, (1010, host.Through("one", 1010)[0]));
        // The hand moves, or the solve closes, under a reading: the answer is for nobody.
        host.Meanwhile = () => host.Point(1030); host.Point(1020); host.Frames(); Equal(host.Stands, (1030, host.Through("one", 1030)[0])); host.Meanwhile = () => host.Stencil.PutBack(); host.Point(1040); host.Frames(); Equal((host.Stencil.InHand, host.Stencil.Shown), (false, (StencilCopy?)null));
        host.Lift("one"); host.Point(1010); host.Frames(); int sent = host.Previews.Count; host.Stencil.LetGo(P6Press); host.Meanwhile = () => host.Stencil.PutBack(); host.Frames(); Equal(host.Previews.Count, sent, "what was put back goes out");
        host.Lift("one"); host.Point(1010); host.Frames(); host.Stencil.LetGo(P6Press); host.Afterwards = () => host.Lift("one"); host.Frames(); Equal((host.Previews.Count, host.Stencil.InHand), (sent, true), "another macro was taken in hand since");
        // A role changes when the answer is there already: it is of the state before, and what is shown is not.
        host.Afterwards = () => { host.Roles["buffer_b"] = 1050; host.Workspace++; host.Tell(); }; host.Point(1050); host.Frames(); Sequence(host.Stencil.Shown!.Holds, new[] { "buffer_b" }, "the roles of the state before");
        // A reading that failed says nothing about the place where the hand is by now.
        host.Fails = "away"; host.Afterwards = () => { host.Fails = null; host.Point(1060); }; host.Point(1055); host.Frames(); Equal((host.Stands, host.Stencil.Why), ((1060, host.Through("one", 1060)[0]), (string?)null));
    }

    private static void P6NoAnswerForAnOlderVersion()
    {
        var host = new P6Host(); host.Draw(6); host.Lift("one"); host.Point(1005); host.Frames(); host.Library["one"] = host.Library["one"] with { Version = 2, Shape = [0, 1, 2] }; host.Workspace++; host.Tell(); Equal(host.Stencil.Shown, null); host.Frames();
        Equal((host.Stencil.InHand, host.Stencil.Shown, host.Stencil.Why), (false, (StencilCopy?)null, (string?)"`macro/one` is at version 2 now, not 1.")); int asked = host.Asked.Count; host.Frames(); Equal(host.Asked.Count, asked);
        host.Lift("one"); host.Point(1005); host.Frames(); host.Stencil.LetGo(P6Press); host.Library["one"] = host.Library["one"] with { Version = 3 }; host.Workspace++; host.Tell(); host.Frames(); Equal((host.Previews.Count, host.Stencil.Why), (0, (string?)"`macro/one` is at version 3 now, not 2."));
        host.Lift("one"); host.Library.Remove("one"); host.Workspace++; host.Tell(); host.Point(1005); host.Frames(); Equal((host.Stencil.InHand, host.Stencil.Why), (false, (string?)"There is no macro `macro/one`."));
    }

    private static void P6AnswersThatContradictThemselves()
    {
        var host = new P6Host(); SolveMoment present = host.Receipt().Moment!; string reference = host.Macro("one").Reference;
        void Untold<T>(SolveRequest<T> request, Action<JsonNode> wrong) where T : class
        {
            JsonNode answer = JsonNode.Parse(host.Answer(request.Json))!; Check(request.Read(answer.ToJsonString(), present) is SolveTold<T>, "the right answer is not read"); wrong(answer["value"]!);
            Check(request.Read(answer.ToJsonString(), present) is SolveUntold<T> { Reason.Code: SolveRequests.Unread }, "an answer that contradicts itself is taken: " + answer["value"]!.ToJsonString());
        }
        foreach (Action<JsonNode> wrong in new Action<JsonNode>[] { of => of["pending"] = true, of => of["next"] = 7000, of => of["places"]![1]!["rotation"] = (int)of["places"]![0]!["rotation"]!, of => of["places"]![0]!["rotation"] = 7200, of => of["places"]![0]!["turns"] = 0, of => of["places"]![0]!["holds"] = new JsonArray("winner"),
            of => of["places"]![0]!["moves"] = new JsonArray(new JsonArray(1000, 1001)), of => of["places"]![0]!["moves"]![0]![1] = 177120, of => of["places"] = null, of => of.AsObject().Remove("pending") })
            Untold(StencilRequests.Places(reference, 1005, null), wrong);
        foreach (Action<JsonNode> wrong in new Action<JsonNode>[] { of => of["letters"]!.AsArray().RemoveAt(0), of => of["letters"]![0] = 0, of => of["letters"]![0] = 1201, of => of["turns"] = 15, of => of["next"] = 3, of => of["letters"] = null })
            Untold(StencilRequests.Placed(reference, 0, 14, 0), wrong);
    }

    // Test 4 of the brief: after each of these nothing is in hand and nothing was sent.
    private static void P6EndsOfADrag()
    {
        foreach ((string name, Action<P6Host> end, string? why) in new (string, Action<P6Host>, string?)[]
        {
            ("outside", host => { host.Stencil.Leave(); host.Stencil.LetGo(P6Release); }, null), ("outside after a key", host => { host.Stencil.Copies(1); host.Frames(); host.Stencil.Leave(); host.Stencil.LetGo(P6Release); }, null),
            ("between the places", host => { host.Stencil.Point("global", 5, 5); host.Stencil.LetGo(P6Release); }, Stencil.NoPlace), ("Esc or the right button, and a window that loses the focus", host => host.Stencil.PutBack(), null),
            ("a view that closes", host => { host.Stencil.Drop("global"); host.Stencil.LetGo(P6Release); }, null), ("another solve", host => { host.Opening = "o2"; host.Tell(); }, null), ("no solve", host => host.Stencil.Take(host.Receipt() with { Moment = null }), null), ("Jumble on", host => { host.Mode = "jumble_on"; host.Tell(); }, Stencil.JumbleOn),
        })
        {
            var host = new P6Host(); host.Draw(6); host.Lift("one", P6Press, drag: true); host.Point(1005); host.Frames(); Check(host.Stencil.Shown != null, "nothing is shown"); end(host);
            Equal((host.Stencil.InHand, host.Stencil.Held, host.Stencil.Shown, host.Stencil.Place, host.Stencil.Why), (false, (StencilCopy?)null, (StencilCopy?)null, (int?)null, why), name); int asked = host.Asked.Count; host.Frames(); Equal((host.Previews.Count, host.Asked.Count), (0, asked), name); Check(!host.Stencil.LetGo(P6Release) && !host.Stencil.Copies(1) && !host.Point(1010), name + ": it is still in hand");
        }
        // The same ends for a copy that was let go and whose turns are still read.
        foreach (Action<P6Host> end in new Action<P6Host>[] { host => host.Stencil.PutBack(), host => { host.Opening = "o2"; host.Tell(); }, host => { host.Mode = "jumble_on"; host.Tell(); } })
        { var host = new P6Host(); host.Lift("one", P6Key); host.Frames(); host.Pends = 3; host.Stencil.LetGo(P6Enter); host.Frames(2); end(host); Equal(host.Stencil.Held, null); host.Frames(); Equal(host.Previews.Count, 0); }
        // The drawer of the shelf closes, or its rows change: the tile that is in hand stays there, and nothing goes out.
        var kept = new P6Host(); var shelf = new Shelf(); shelf.Take("o1", P6Page(kept.Macro("one"))); kept.Draw(6); kept.Stencil.Lift(shelf.Rows[0].Tiles[0].Macro, shelf.Rows[0].Orbit, P6Press, drag: true); kept.Point(1005); shelf.Take(null, null); kept.Frames(); Equal((kept.Stencil.InHand, kept.Stands, kept.Previews.Count), (true, ((int?)1005, (int?)kept.Through("one", 1005)[0]), 0));
        kept.Stencil.LetGo(P6Release); kept.Frames(); Equal(kept.Previews.Count, 1);
    }

    // A release over a place that the engine has not told of yet: the copy there is shown, and then goes out. It waits a while and no longer.
    private static void P6ADragThatEndsBeforeTheAnswer()
    {
        P6Host Released(int pends) { var host = new P6Host(); host.Draw(6); host.Lift("one", P6Press, drag: true); host.Point(1005); host.Frames(); host.Pends = pends; host.Point(1010); host.Frames(1); Check(host.Stencil.LetGo(P6Release), "it is put back"); Equal((host.Stencil.InHand, host.Stencil.Due, host.Stencil.Place, host.Stencil.Shown), (false, true, (int?)1010, (StencilCopy?)null)); return host; }
        P6Host host = Released(3); int copy = host.Through("one", 1010)[0]; var shown = new List<int?>(); host.Stencil.Changed += () => shown.Add(host.Stencil.Held?.Rotation);
        // The pointer, the wheel and the keys are free: nothing that they do reaches the macro any more.
        Check(!host.Point(1020) && !host.Stencil.Wheel(1) && !host.Stencil.Copies(1) && !host.Stencil.Arrow("global", 1, 0) && !host.Stencil.Cell("5") && !host.Stencil.LetGo(P6Release), "it is still in hand"); host.Stencil.Leave(); Equal(host.Stencil.Place, 1010); Check(host.Stencil.Line.EndsWith("not known yet, and its preview waits for it", StringComparison.Ordinal), host.Stencil.Line);
        host.Frames(); Equal(host.Previews.Single(), new StencilPreview(StencilRequests.Recipe(host.Letters("one", copy)), P6Release)); Check(shown.Contains(copy), "the copy is never shown"); Equal((host.Stencil.Due, host.Stencil.Held), (false, (StencilCopy?)null));
        // The state changes meanwhile: the copy is the one of that place as it is told then.
        host = Released(3); host.Turn(); host.Frames(); Equal(host.Previews.Single().Args, StencilRequests.Recipe(host.Letters("one", copy)));
        // The solver puts it back, the solve closes, and the engine refuses: nothing goes out.
        foreach ((Action<P6Host> end, string? why) in new (Action<P6Host>, string?)[] { (of => Check(of.Stencil.PutBack(), "nothing was there"), null), (of => { of.Opening = "o2"; of.Tell(); }, null), (of => { of.Mode = "jumble_on"; of.Tell(); }, Stencil.JumbleOn), (of => of.RefusedAfter = "This macro has no turns.", "This macro has no turns."), (of => of.Fails = "the engine is away", "the engine is away") })
        { host = Released(3); end(host); host.Frames(); Equal((host.Stencil.Due, host.Stencil.Place, host.Stencil.Why, host.Previews.Count), (false, (int?)null, why, 0)); }
        // No copy lies there: so it is put back, and says so.
        host = new P6Host(); SolveMacro macro = host.Macro("one"); host.Library["one"] = new(1, 6, [], 14); host.Draw(6); host.Stencil.Lift(macro, 6, P6Press, drag: true); host.Point(1010); host.Stencil.LetGo(P6Release); host.Frames(); Equal((host.Stencil.Due, host.Stencil.Why, host.Previews.Count), (false, (string?)Stencil.NoCopy, 0));
        // The answer does not come: after a while the macro is back, with a sentence, and nobody asks any more.
        host = Released(int.MaxValue); long from = host.Now; while (host.Stencil.Due) { host.Now += 16; host.Stencil.Step(host, host.Now); Check(host.Now - from < 11_000, "it waits for ever"); } Check(host.Now - from >= 10_000, "it waits no time"); int asked = host.Asked.Count; host.Frames(50); Equal((host.Stencil.Why, host.Asked.Count, host.Previews.Count), ((string?)Stencil.TooLate, asked, 0));
        // In another solve nothing is said of it any more.
        bool told = false; host.Stencil.Changed += () => told = true; host.Turn(); Equal((host.Stencil.Why, told), ((string?)Stencil.TooLate, false)); host.Opening = "o2"; host.Tell(); Equal((host.Stencil.Why, told), ((string?)null, true));
        // By a key or a press a copy that nobody has seen does not go out: the macro stays in hand.
        host = new P6Host { Pends = 3 }; host.Draw(6); host.Lift("one", P6Press, drag: true); host.Point(1005); Check(!host.Stencil.LetGo(P6Enter), "a copy that nobody saw"); Equal((host.Stencil.InHand, host.Stencil.Why), (true, (string?)Stencil.NotTold)); host.Frames(); Equal(host.Stands, (1005, host.Through("one", 1005)[0]));
    }

    // Another macro is taken in hand while the turns of one that was let go are still read: the first has no preview, and the window says so.
    private static void P6AnotherMacroWhileOneIsRead()
    {
        var host = new P6Host(); host.Library["two"] = new(1, 6, [1, 2], 9); host.Draw(6); host.Lift("one"); Equal(host.Stencil.Missed, null); host.Point(1005); host.Frames(); host.Pends = 2; host.Stencil.LetGo(P6Press); host.Frames(1);
        Check(host.Lift("two", P6Key), "it is not taken in hand"); Equal(host.Stencil.Missed, "one was not previewed: a macro was taken in hand before its turns were read."); host.Frames(); Equal((host.Stencil.Name, host.Previews.Count, host.Stencil.InHand), ((string?)"two", 0, true));
        host.Lift("one", P6Press, drag: true); Equal(host.Stencil.Missed, null, "a macro that was not let go"); host.Point(1040); host.Stencil.LetGo(P6Release); Check(host.Stencil.Due, "it does not wait"); host.Lift("two"); Check(host.Stencil.Missed?.StartsWith("one was not previewed", StringComparison.Ordinal) == true, "it is lost without a word"); host.Frames(); Equal(host.Previews.Count, 0);
        host.Lift("one"); host.Point(1005); host.Frames(); host.Stencil.LetGo(P6Press); host.Frames(); Equal(host.Previews.Count, 1); host.Lift("one"); Equal(host.Stencil.Missed, null, "its preview went out");
        host.Point(1005); host.Frames(); host.Pends = 5; host.Stencil.LetGo(P6Press); host.Lift("two"); Check(host.Stencil.Missed != null, "nothing is said"); host.Opening = "o2"; host.Tell(); Equal((host.Stencil.Missed, host.Stencil.InHand), ((string?)null, false));
    }

    private static void P6ThePointerFindsTheNearestPlace()
    {
        var random = new Random(600); StencilPoint[] some = Enumerable.Range(0, 3000).Select(k => new StencilPoint(k % 1000, random.NextDouble() * 900 - 100, random.NextDouble() * 700, random.Next(4))).ToArray(); var field = new StencilField("local", some, 9); bool Takes(int at) => at % 3 != 0;
        for (int k = 0; k < 3000; k++)
        {
            double x = random.NextDouble() * 1000 - 150, y = random.NextDouble() * 800 - 50; double Off(StencilPoint of) => Math.Sqrt((of.X - x) * (of.X - x) + (of.Y - y) * (of.Y - y));
            StencilPoint[] near = some.Where(one => Takes(one.Position) && Off(one) <= 9).OrderBy(Off).ToArray(); IReadOnlyList<int> at = field.At(x, y, Takes); Check(near.Length == 0 ? at.Count == 0 : at.Contains(near[0].Position), "another place than the nearest one");
        }
        Equal(new StencilField("local", [], 9).At(0, 0, _ => true).Count, 0); Equal(field.At(double.NaN, 0, _ => true).Count, 0); Equal(field.At(1e300, -1e300, _ => true).Count, 0); Equal(new StencilField("local", [new(1, 0, 0, 0), new(2, 1e12, 0, 0), new(3, double.NaN, 0, 0)], 1).At(0, 0, _ => true).Single(), 1);
        // A movement of the pointer costs the same however many points there are.
        var many = new StencilField("global", Enumerable.Range(0, 1_000_000).Select(k => new StencilPoint(k % 177_120, k % 1000 * 10, k / 1000 * 10, 0)), 4); var watch = Stopwatch.StartNew(); for (int k = 0; k < 2000; k++) many.At(k * 37 % 9990, k * 91 % 9990, _ => true); Check(watch.ElapsedMilliseconds < 2000, $"{watch.ElapsedMilliseconds} ms for 2,000 movements");
    }

    private static SolveMacro P6Of(string name, long turns, params int[] orbits) => new("macro/" + name, 1, name, $"{{\"record\":\"macro/{name}\",\"version\":1}}", new SolveWord("full", turns, name), null, new SolveMacroOrigin("typed", null, null, null, false, 0), Effect: "[" + string.Join(",", orbits.Select(orbit => $"[{orbit},3,3]")) + "]");
    private static SolveMacro P6Socketed(string name, string sockets) => P6Of(name, 5, 6) with { Sockets = sockets };
    private const string P6FourRoles = """[{"slot":"target"},{"slot":"buffer_a"},{"slot":"buffer_b"},{"slot":"target_frame"}]""", P6Engine = """[{"slot": "target"}, {"slot": "value", "name": "times", "type": "Nat"}, {"slot": "buffer_b"}, {"slot": "buffer_a"}, {"slot": "target_frame"}, {"slot": "value", "name": "Lead_in2", "type": "Word"}]""";
    private static SolveLibraryPage P6Page(params SolveMacro[] macros) => new(null, macros, null, "{}");
    private static string P6Shown(Shelf shelf) => string.Join(" | ", shelf.Rows.Select(row => row.Head + ": " + string.Join(" ", row.Tiles.Select(tile => tile.Macro.Name))));

    // Test 5 of the brief.
    private static void P6TheShelfStandsInTheRailsOrder()
    {
        IReadOnlyList<int> rail = OrbitRailModel.Order(Atlas, false); int[] three = [rail[20], rail[3], rail[11]]; string Name(int at) => OrbitAtlas.Name(rail[at]);
        var shelf = new Shelf(); shelf.Order(rail); shelf.Take("o1", P6Page(P6Of("a", 900, three), P6Of("b", 2, rail[11]), P6Of("c", 40, rail[3])));
        Equal(P6Shown(shelf), $"{Name(3)}: a c | {Name(11)}: a b | {Name(20)}: a"); Sequence(shelf.Rows.Select(row => row.Orbit), new int?[] { rail[3], rail[11], rail[20] });
        Sequence(shelf.Rows.Select(row => row.Tiles[0].Others), new[] { $"also {Name(11)}, {Name(20)}", $"also {Name(3)}, {Name(20)}", $"also {Name(3)}, {Name(11)}" }); Check(shelf.Rows.All(row => ReferenceEquals(row.Tiles[0].Macro, shelf.Rows[0].Tiles[0].Macro)), "it is not the same macro in each row"); Equal(shelf.Rows[0].Tiles[1].Others, "");
        // By their numbers, when the rail stands so. Neither length nor anything else orders a row.
        shelf.Order(Enumerable.Range(0, 35).ToArray()); Sequence(shelf.Rows.Select(row => row.Orbit!.Value), three.Order()); ShelfTile[] row11 = shelf.Rows.Single(row => row.Orbit == rail[11]).Tiles.ToArray(); Sequence(row11.Select(tile => tile.Turns), new[] { "900 turns", "2 turns" });
        // The length of a tile grows with its turns, from its own turns alone.
        double[] shares = new[] { 1L, 2, 14, 900, 150_000, 450_000 }.Select(turns => { var one = new Shelf(); one.Take("o1", P6Page(P6Of("x", turns, 1), P6Of("y", 3, 1))); return one.Rows[0].Tiles[0].Share; }).ToArray(); Check(shares.Zip(shares.Skip(1)).All(pair => pair.First < pair.Second || pair.First == 1) && shares[0] > 0 && shares[^1] == 1, string.Join(" ", shares));
        Equal(new Regex(@"OrderBy|\.Sort\(|\.Order\(|MinBy|MaxBy").Matches(Read("app/Chrome/Model/Shelf.cs")).Count, 0, "the shelf sorts something");
        // A tile that moves many orbits names three, and its tip all.
        shelf.Take("o1", P6Page(P6Of("all", 5, Enumerable.Range(0, 35).ToArray()))); Equal(shelf.Rows.Count, 35); ShelfTile tile = shelf.Rows[0].Tiles[0]; Equal(tile.Others, "also O01, O02, O03 and 31 more"); Check(Enumerable.Range(0, 35).All(orbit => tile.Tip.Contains(OrbitAtlas.Name(orbit), StringComparison.Ordinal)), tile.Tip);
        var watch = Stopwatch.StartNew(); shelf.Take("o1", P6Page(Enumerable.Range(0, 500).Select(k => P6Of($"m{k:000}", k + 1, k % 35, (k + 9) % 35)).ToArray())); Equal(shelf.Rows.Sum(row => row.Tiles.Count), 1000); shelf.Find("m49"); Equal(shelf.Rows.Sum(row => row.Tiles.Count), 20); Check(watch.ElapsedMilliseconds < 2000, "500 macros take " + watch.ElapsedMilliseconds + " ms");
    }

    private static void P6TheShelfLosesNoMacro()
    {
        var shelf = new Shelf(); Equal((shelf.Any, shelf.Note), (false, (string?)SolveMacroWords.NoSolve)); shelf.Take("o1", null); Equal(shelf.Note, SolveMacroWords.Reading); shelf.Take("o1", null, new("x", "it is away")); Equal(shelf.Note, "The library cannot be read: it is away"); shelf.Take("o1", P6Page()); Equal((shelf.Any, shelf.Note), (false, (string?)SolveMacroWords.None));
        SolveMacro pending = P6Of("pending", 5) with { Effect = null, Pending = true }, unknown = P6Of("menu", 5) with { Effect = null }, turned = P6Of("turned", 5) with { Effect = "[[7,0,5]]" };
        SolveMacro[] all = [P6Of("centres", 5, -1), pending, unknown, P6Of("still", 5), turned, P6Of("x", 5, 4, -1)]; shelf.Take("o1", P6Page(all));
        Equal(P6Shown(shelf), $"O04: x | O07: turned | {Shelf.CentresHead}: centres | {Shelf.StillHead}: still | {Shelf.PendingHead}: pending | {Shelf.UnknownHead}: menu"); Equal((shelf.Any, shelf.Note), (true, (string?)null));
        // An effect that was still worked out comes: the macro goes to its row, and stays chosen there.
        shelf.Choose(shelf.Rows[4].Tiles[0].Key); all[1] = P6Of("pending", 5, 4); shelf.Take("o1", P6Page(all)); Equal(shelf.At?.Row, "O04"); Equal(P6Shown(shelf).Split(" | ")[0], "O04: pending x");
        // A rail that leaves an orbit out hides no macro.
        shelf.Order([7]); Equal(P6Shown(shelf).Split(" | ")[0], "O07: turned"); Check(P6Shown(shelf).Contains("O04: pending x", StringComparison.Ordinal), P6Shown(shelf));
        // Not all is read yet, and the rest cannot be read.
        SolveLibraryPage part = P6Page(all) with { Next = "macro/x" }; shelf.Take("o1", part); Equal(shelf.Note, Shelf.NotAll); shelf.Find("nothing"); Equal((shelf.Rows.Count, shelf.Note), (0, (string?)SolveMacroWords.NoMatchSoFar)); shelf.Take("o1", part, new("x", "it is away")); Equal(shelf.Note, "The rest of the shelf cannot be read: it is away"); shelf.Take("o1", P6Page(all)); Equal(shelf.Note, SolveMacroWords.NoMatch);
        // The filter: a part of a name, or an orbit for its row. It moves nothing.
        shelf.Order(Enumerable.Range(0, 35).ToArray()); shelf.Find(" EN "); Equal(P6Shown(shelf), $"O04: pending | {Shelf.CentresHead}: centres | {Shelf.UnknownHead}: menu"); shelf.Find("o04"); Equal(P6Shown(shelf), "O04: pending x"); shelf.Find(""); Equal(shelf.Rows.Sum(row => row.Tiles.Count), 6);
        // Who made it, on the tip and before its source.
        SolveMacro Made(string kind, bool program = false, string? import = null, bool read = false) => P6Of("made", 5, 4) with { Origin = new(kind, null, null, null, program, 0, import, read), Note = "my note", Tile = new(3, 1) };
        foreach ((SolveMacro macro, string? maker) in new[] { (Made("typed"), null), (Made("program", true), "made by a program"), (Made("typed", true), "a program had a part in it"), (Made("typed", false, "parts"), "partly imported"), (Made("imported"), "imported · its file carries no sockets"), (Made("program", true, "whole", true), "made by a program · imported · read the state · its file carries no sockets") })
        { Equal(Shelf.Maker(macro), maker); shelf.Take("o1", P6Page(macro)); string tip = shelf.Rows[0].Tiles[0].Tip; Check(maker?.Split(" · ").All(part => tip.Contains(part, StringComparison.Ordinal)) ?? !tip.Contains("program", StringComparison.Ordinal), tip); Check(tip.Contains("my note", StringComparison.Ordinal) && tip.Contains(MacroTiles.Words(macro.Tile), StringComparison.Ordinal), tip); }
        // The library as the host's own recorded answer has it.
        SolveLibraryPage told = K2ReadTold("library first", SolveRequests.Library(3)); shelf.Take("o1", told); Sequence(shelf.Rows.SelectMany(row => row.Tiles).Select(tile => tile.Macro.Name).Distinct().Order(), told.Macros.Select(macro => macro.Name).Order());
    }

    private static void P6TheShelfStandsStillUnderThePointer()
    {
        var shelf = new Shelf(); int changes = 0; shelf.Rest(true); shelf.Take("o1", P6Page(P6Of("a", 1, 1), P6Of("b", 1, 2))); Equal(shelf.Rows.Count, 2, "an empty shelf stays empty under the pointer"); shelf.Changed += () => changes++; string before = P6Shown(shelf);
        shelf.Take("o1", P6Page(P6Of("b", 1, 0), P6Of("c", 1, 2))); shelf.Order(Enumerable.Range(0, 35).Reverse().ToArray()); shelf.Put(ShelfKind.Blocks, [new("block/x", "x")]); Equal((P6Shown(shelf), shelf.Parts.Count, changes), (before, 0, 0), "a row moves under the pointer");
        shelf.Rest(false); Equal((P6Shown(shelf), shelf.Parts.Count, changes), ("O02: c | O00: b", 1, 1)); shelf.Rest(true); shelf.Rest(false); Equal(changes, 1);
        // What the solver types filters at once, and another solve shows none of the one before.
        shelf.Rest(true); shelf.Find("c"); Equal(P6Shown(shelf), "O02: c"); shelf.Find(""); shelf.Take("o2", P6Page(P6Of("other", 1, 5))); Equal((P6Shown(shelf), shelf.Parts.Count), ("O05: other", 0));
    }

    private static void P6TheShelfByKeysAndItsFurtherShelves()
    {
        var shelf = new Shelf(); Check(!shelf.Move(1, 0) && !shelf.Choose("O01 macro/a"), "an empty shelf"); shelf.Take("o1", P6Page(P6Of("a", 1, 1), P6Of("b", 1, 1, 2), P6Of("c c", 1, 1))); string? At() => shelf.At?.Key;
        foreach ((int dx, int dy, string at) in new[] { (1, 0, "O01 macro/a"), (1, 0, "O01 macro/b"), (1, 0, "O01 macro/c c"), (0, 1, "O02 macro/b"), (0, -1, "O01 macro/a"), (0, 1, "O02 macro/b") }) { Check(shelf.Move(dx, dy), at); Equal(At(), at); }
        Check(!shelf.Move(1, 1), "beyond the last tile"); shelf.Find("a"); Equal(At(), null, "a hidden tile is chosen"); shelf.Find(""); Equal(At(), "O02 macro/b"); shelf.Choose(null); Equal(At(), null); Check(!shelf.Choose("O01 macro/x"), "a tile that is not there");
        shelf.Choose("O02 macro/b"); shelf.Take("o1", P6Page(P6Of("a", 1, 2))); Equal(At(), null, "another macro is chosen in its place"); shelf.Take("o1", P6Page(P6Of("a", 1, 2), P6Of("b", 1, 3))); Equal(At(), "O03 macro/b"); shelf.Take("o2", P6Page(P6Of("b", 1, 3))); Equal(At(), null, "it is chosen in another solve");
        // Further shelves: in their fixed order, none that is empty, and one that cannot be read says why.
        shelf.Put(ShelfKind.Tools, [new("tool/inverse", "Inverse")]); shelf.Put(ShelfKind.Sets, []); shelf.Put(ShelfKind.Blocks, [new("block/b", "beta"), new("block/a", "alpha")]); shelf.Put(ShelfKind.States, [], "it is away");
        Sequence(shelf.Parts.Select(part => part.Head + ":" + string.Join(",", part.Things.Select(thing => thing.Name)) + part.Why), new[] { "Blocks:beta,alpha", "Saved states:it is away", "Shipped tools:Inverse" }); shelf.Find("alp"); Sequence(shelf.Parts.SelectMany(part => part.Things).Select(thing => thing.Name), new[] { "alpha" });
        var alone = new Shelf(); alone.Put(ShelfKind.Tools, [new("tool/inverse", "Inverse")]); Check(alone.Any, "the shelf does not come with its first thing");
    }

    private static readonly StripRoles P6Roles = new(6, new(new(1005, 1005), 1007, 1010, true), new(1044, null), null);
    private static string P6Stands(Sockets sockets) => string.Join(" | ", sockets.Rows.Select(row => row.Name + ": " + row.Stands));

    // Test 6 of the brief.
    private static void P6TheSocketsShowTheRoles()
    {
        var sockets = new Sockets(_ => null); Equal((sockets.Rows.Count, sockets.Told), (0, false)); sockets.Open(P6Of("one", 5, 6)); Equal((sockets.Rows.Count, sockets.Told, sockets.Free.Count), (0, true, 4), "a macro without sockets");
        sockets.Open(P6Socketed("one", P6FourRoles)); Equal(P6Stands(sockets), "target: not known yet | buffer_a: not known yet | buffer_b: not known yet | target_frame: not given"); sockets.Take(null, "it is away"); Check(P6Stands(sockets).StartsWith("target: it is away", StringComparison.Ordinal), P6Stands(sockets));
        sockets.Take(P6Roles); string target = PlaceNames.Place(1005), a = PlaceNames.Place(1044); Equal(P6Stands(sockets), $"target: {target} | buffer_a: {a} | buffer_b: {SolveStrip.NotNamed} | target_frame: not given"); Check(sockets.Rows.All(row => row.ByRole), "it is not the role that stands there");
        Sequence(sockets.Rows.Select(row => row.Mark), new[] { "macro.socket.target", "macro.socket.buffer_a", "macro.socket.buffer_b", "macro.socket.target_frame" }); Equal((sockets.Place(SocketKind.Target), sockets.Place(SocketKind.BufferB), sockets.Place(SocketKind.Frame), sockets.Free.Count), ((int?)1005, (int?)null, (int?)null, 0));
        // A role changes, and with it what stands in its socket.
        sockets.Take(P6Roles with { B = new(1050, 3), Target = P6Roles.Target! with { Current = false } }); Equal(sockets.Rows[2].Stands, PlaceNames.Place(1050)); Equal(sockets.Rows[0].Stands, target + ", named in an earlier state");
        // A name that is no place stays in the field with the reason, and the role's place stays in the socket.
        sockets.Type("target", "@O06.C1.a"); Check(!sockets.Enter("target"), "no place is plugged in"); Equal((sockets.Rows[0].Typed, sockets.Rows[0].Why, sockets.Rows[0].ByRole), ("@O06.C1.a", (string?)Sockets.NoPlace, true)); Check(!sockets.Plug("target_frame", 1005) && sockets.Rows[3].Why == Sockets.NoFrame, "the frame is a place");
    }

    // The list goes out in the engine's own form: P6Engine is the list of its test (rust/c600-command/tests/making.rs), and its limits are those of its file.
    private static void P6WhichSocketsThereAre()
    {
        string engine = Repo("rust/c600-command/src/layer/sockets.rs"), tests = Repo("rust/c600-command/tests/making.rs"); static string Flat(string text) => Regex.Replace(text, @"\s+", "");
        Check(Flat(tests).Contains(Flat(P6Engine), StringComparison.Ordinal), "the engine's test has another list"); Check(engine.Contains("pub const ROLES: [&str; 4] = [\"target\", \"buffer_a\", \"buffer_b\", \"target_frame\"];") && engine.Contains("pub const SOCKETS: usize = 16;") && engine.Contains("pub const NAME_LENGTH: usize = 64;")
            && engine.Contains($"pub const TYPES: [&str; 6] = [{string.Join(", ", Enum.GetNames<SocketType>().Select(type => $"\"{type}\""))}];"), "the engine has other slots, types or limits");
        var sockets = new Sockets(_ => 1012); SolveMacro macro = P6Of("one", 5, 6); sockets.Open(macro); SocketSend? send = null;
        void Takes(SocketSend? sent) { send = sent ?? throw new Exception("it does not go out: " + sockets.Why); Equal((send.Row, send.By), ("macro.socket.set", P6Enter)); sockets.Answered(null); sockets.Follow(macro = macro with { Sockets = P6Kept(send.Args, macro) }); }
        Takes(sockets.Add(SocketKind.Target, P6Enter)); Takes(sockets.Add(" times ", SocketType.Nat, P6Enter)); Takes(sockets.Add(SocketKind.BufferB, P6Enter)); Takes(sockets.Add(SocketKind.BufferA, P6Enter)); Takes(sockets.Add(SocketKind.Frame, P6Enter)); Takes(sockets.Add("Lead_in2", SocketType.Word, P6Enter));
        Check(JsonNode.DeepEquals(JsonNode.Parse(send!.Args), JsonNode.Parse($"{{\"macro\":{macro.Reference},\"sockets\":{P6Engine}}}")), send.Args); Sequence(sockets.Rows.Select(row => row.Name), new[] { "target", "times", "buffer_b", "buffer_a", "target_frame", "Lead_in2" });
        // What is plugged in is never in the list.
        sockets.Type("times", "3"); Check(sockets.Enter("times") && sockets.Plug("target", 1050), "it is not plugged in"); Takes(sockets.Move("times", -1, P6Enter)); Check(!Regex.IsMatch(send.Args, @"1050|""value"":|position") && JsonNode.Parse(send.Args)!["sockets"]![0]!.AsObject().Count == 3, "what is plugged in goes out: " + send.Args); Equal((sockets.Rows[0].Stands, sockets.Rows[1].Stands), ("3", PlaceNames.Place(1050)), "the order changes what is plugged in");
        Equal(sockets.Move("times", -1, P6Enter), null, "beyond the end"); Equal(sockets.Why, null); Takes(sockets.Remove("target_frame", P6Enter)); Check(!send.Args.Contains("target_frame", StringComparison.Ordinal), send.Args); Sequence(sockets.Free, new[] { SocketKind.Frame });
        // What the engine refuses does not go out, and says why: each case of its own test that the window can come to.
        void Denied(SocketSend? sent, string why) { Equal(sent, null, why); Equal(sockets.Why, why); }
        Denied(sockets.Add(SocketKind.Target, P6Enter), Sockets.Twice); Denied(sockets.Add("times", SocketType.Int, P6Enter), Sockets.Twice); Denied(sockets.Add("target_frame", SocketType.Int, P6Enter), Sockets.Twice); Denied(sockets.Remove("nobody", P6Enter), Sockets.NotIts); Denied(sockets.Move("nobody", 1, P6Enter), Sockets.NotIts);
        foreach (string name in new[] { "", "2n", "a b", "_n", "n\u00e9", "n-1", new string('n', 65) }) Denied(sockets.Add(name, SocketType.Nat, P6Enter), Sockets.BadName);
        for (int k = sockets.Rows.Count; k < 16; k++) Takes(sockets.Add(k == 15 ? new string('n', 64) : "n" + k, SocketType.Bool, P6Enter)); Denied(sockets.Add("more", SocketType.Nat, P6Enter), Sockets.Full);
        sockets.Answered("`macro/one` is at version 2 now, not 1."); Equal(sockets.Why, "`macro/one` is at version 2 now, not 1."); Equal(sockets.Rows.Count, 16);
        // Reading: another slot, another type, a value without its name or type and a name that stands twice are no answer.
        (_, SolveMoment at, string answer) = K2ReadCase("library first"); SolveRequest<SolveLibraryPage> request = SolveRequests.Library(3); SolveAnswer<SolveLibraryPage> Reads(string list) { JsonNode whole = JsonNode.Parse(answer)!; whole["value"]!["macros"]![0]!["sockets"] = JsonNode.Parse(list); return request.Read(whole.ToJsonString(), at); }
        foreach (string wrong in new[] { """[{"slot":"elsewhere"}]""", """[{"slot":"value","name":"n","type":"Preview"}]""", """[{"slot":"value","name":"n"}]""", """[{"slot":"value","type":"Nat"}]""", """[{"slot":"target"},{"slot":"target"}]""", """[{"name":"target"}]""", """["target"]""", "{}", "null" })
            Check(Reads(wrong) is SolveUntold<SolveLibraryPage> { Reason.Code: SolveRequests.Unread }, "it is taken: " + wrong);
        Sequence(SocketForm.Of(((SolveTold<SolveLibraryPage>)Reads(P6Engine)).Value.Macros[0]), SocketForm.Of(P6Socketed("x", P6Engine)));
    }

    // What the host keeps of a list that goes out to it: it refuses the list of another macro or version.
    private static string P6Kept(string args, SolveMacro of) { JsonObject sent = JsonNode.Parse(args)!.AsObject(); Check(sent.Count == 2 && JsonNode.DeepEquals(sent["macro"], JsonNode.Parse(of.Reference)), args); return SocketForm.Json(SocketForm.Read(JsonDocument.Parse(sent["sockets"]!.ToJsonString()).RootElement)); }

    // Each type takes what a literal of the language is (rust/c600-syntax/src/lex.rs and parse.rs), and gives it back as a script writes it.
    private static void P6WhatAValueTakes()
    {
        foreach ((SocketType type, string typed, string? script) in new (SocketType, string, string?)[]
        {
            (SocketType.Bool, " true ", "true"), (SocketType.Bool, "false", "false"), (SocketType.Bool, "True", null), (SocketType.Bool, "1", null),
            (SocketType.Nat, " 5 ", "5"), (SocketType.Nat, "+007", "7"), (SocketType.Nat, "-0", "0"), (SocketType.Nat, "99999999999999999999999", "99999999999999999999999"), (SocketType.Nat, "-1", null), (SocketType.Nat, "2.5", null), (SocketType.Nat, "two", null), (SocketType.Nat, "1 2", null), (SocketType.Nat, "\u0663", null),
            (SocketType.Int, "-12", "-12"), (SocketType.Int, "+0", "0"), (SocketType.Int, "- 1", null), (SocketType.Int, "1/2", null),
            (SocketType.Rat, "1/2", "1/2"), (SocketType.Rat, "-02/4", "-2/4"), (SocketType.Rat, "3/-4", "-3/4"), (SocketType.Rat, "-3/-4", "3/4"), (SocketType.Rat, "0/-4", "0/4"), (SocketType.Rat, "7", "7"), (SocketType.Rat, "1/0", null), (SocketType.Rat, "1/-0", null), (SocketType.Rat, "1 / 2", null), (SocketType.Rat, "0.5", null), (SocketType.Rat, "1/2/3", null),
            (SocketType.Text, "a b", "\"a b\""), (SocketType.Text, "say \"hi\" \\", "\"say \\\"hi\\\" \\\\\""), (SocketType.Text, "\"a\\nb\"", "\"a\\nb\""), (SocketType.Text, "\"\"", "\"\""), (SocketType.Text, "\u0001", "\"\\u0001\""), (SocketType.Text, "\u00e9\ud83d\ude00", "\"\u00e9\ud83d\ude00\""), (SocketType.Text, "\"a\\qb\"", null), (SocketType.Text, "\"a\"b\"", null), (SocketType.Text, "\ud800", null), (SocketType.Text, "\"\\ud800\"", null),
            (SocketType.Word, "word[+1, +8, -1]", "word[+1, +8, -1]"), (SocketType.Word, " word [1,-1200 , 01] ", "word[+1, -1200, +1]"), (SocketType.Word, "word[]", "word[]"), (SocketType.Word, "word[0]", null), (SocketType.Word, "word[1201]", null), (SocketType.Word, "word[+1,]", null), (SocketType.Word, "word[+1 +8]", null), (SocketType.Word, "[1]", null), (SocketType.Word, "menu[0:1]", null), (SocketType.Word, "word[1]]", null), (SocketType.Word, "word[99999999999999999999]", null),
        })
        {
            var sockets = new Sockets(_ => 1012); sockets.Open(P6Socketed("one", $$"""[{"slot":"value","name":"v","type":"{{type}}"}]""")); sockets.Type("v", typed); Equal((sockets.Rows[0].Why, sockets.Rows[0].Stands, sockets.Rows[0].Script), ((string?)null, Sockets.Empty, (string?)null));
            Equal(sockets.Enter("v"), script != null, type + ": " + typed); SocketRow row = sockets.Rows[0]; Equal(row.Script, script, type + ": " + typed);
            Equal((row.Typed, row.Why), script != null ? (null, null) : ((string?)typed, (string?)SocketValue.Takes(type)), type + ": " + typed);
        }
        Equal(SocketValue.Of(SocketType.Word, "word[" + string.Join(",", Enumerable.Repeat("1", 13)) + "]")!.Shown, "word[" + string.Join(", ", Enumerable.Repeat("+1", 12)) + ", \u2026], 13 turns"); Equal(SocketValue.Of(SocketType.Text, "\"\"")!.Shown, "\"\"");
    }

    private static void P6WhatIsPluggedInIsCheckedAnew()
    {
        const string List = """[{"slot":"target"},{"slot":"buffer_a"},{"slot":"value","name":"k","type":"Nat"}]""";
        var host = new P6Host(); var sockets = new Sockets(text => text == "@here" ? 1012 : null); SolveMacro macro = P6Socketed("one", List), other = P6Socketed("two", List); sockets.Take(host.Receipt().Moment); sockets.Open(macro); sockets.Take(P6Roles);
        // A place by its name, by a piece that is dragged there, and back to the role by an empty field. A piece is no value.
        sockets.Type("target", " @here "); Check(sockets.Enter("target") && sockets.Plug("buffer_a", 1099) && !sockets.Plug("k", 1099) && !sockets.Plug("nobody", 1), "the places"); Equal(sockets.Rows[2].Why, Sockets.Typing); sockets.Type("k", "5"); Check(sockets.Enter("k"), "the value"); Check(!sockets.Enter("k"), "a field in which nothing was typed");
        Equal(P6Stands(sockets), $"target: {PlaceNames.Place(1012)} | buffer_a: {PlaceNames.Place(1099)} | k: 5"); Check(sockets.Rows.All(row => !row.ByRole && row.Typed == null && row.Why == null), "something is left of the fields"); Equal(sockets.Place(SocketKind.Target), 1012);
        sockets.Type("buffer_a", " "); Check(sockets.Enter("buffer_a") && sockets.Rows[1].ByRole, "back to the role"); Equal(sockets.Place(SocketKind.BufferA), 1044);
        // It is this macro's: another one has its own, and a look at it and back loses nothing. It goes with the solve.
        sockets.Open(other); Equal(sockets.Rows[2].Stands, Sockets.Empty); sockets.Type("k", "7"); sockets.Enter("k"); sockets.Open(macro); Equal((sockets.Rows[0].Stands, sockets.Rows[2].Stands), (PlaceNames.Place(1012), "5"));
        // A socket that is taken away and comes back has it again, and one of another type is empty.
        sockets.Follow(macro with { Sockets = "[]" }); Equal(sockets.Rows.Count, 0); sockets.Follow(P6Socketed("one", List.Replace("Nat", "Text"))); Equal(sockets.Rows[2].Stands, Sockets.Empty); sockets.Follow(macro); Equal(sockets.Rows[2].Stands, "5");
        // Never: an earlier check stands for what is plugged in now, also when the old value is back.
        void Enters(string text) { sockets.Type("k", text); Check(sockets.Enter("k"), text); }
        foreach (Action change in new Action[] { () => Enters("3"), () => Enters("5"), () => sockets.Plug("target", 1012), () => sockets.Take(P6Roles with { A = null }), () => sockets.Take(P6Roles), () => sockets.Follow(macro with { Sockets = "[]" }), () => sockets.Follow(macro), () => sockets.Open(macro), () => { host.State++; sockets.Take(host.Receipt().Moment); }, () => { host.Workspace++; sockets.Take(host.Receipt().Moment); }, () => sockets.Follow(null) })
        { long edition = sockets.Edition; Check(sockets.TakeCheck(edition, "it moves 3 pieces"), "a check is not taken"); Equal(sockets.Check, "it moves 3 pieces"); change(); Equal(sockets.Check, null, "an earlier check stands"); Check(!sockets.TakeCheck(edition, "late"), "a check of before is taken"); }
        host.Opening = "o2"; sockets.Take(host.Receipt().Moment); Equal((sockets.Macro, sockets.Rows.Count, sockets.Told), ((SolveMacro?)null, 0, false)); sockets.Open(macro); Equal((sockets.Rows[2].Stands, sockets.Rows[0].Stands), (Sockets.Empty, Stencil.NotKnown), "it stays plugged in, in another solve");
    }

    private static void P6ASocketOfAMacroThatIsGone()
    {
        const string List = """[{"slot":"target"},{"slot":"value","name":"k","type":"Nat"}]""";
        var sockets = new Sockets(_ => 1012); SolveMacro macro = P6Socketed("one", List); sockets.Open(macro); sockets.Type("k", "7"); sockets.Follow(macro); Equal(sockets.Gone, null);
        sockets.Follow(macro with { Version = 2 }); Equal(sockets.Gone, "one is at version 2 now, not 1. Open it again."); Check(!sockets.Enter("k") && !sockets.Plug("target", 1012), "it is plugged into a macro that is gone"); Equal((sockets.Rows[1].Typed, sockets.Rows[1].Why), ("7", sockets.Gone)); Check(!sockets.TakeCheck(sockets.Edition, "x"), "a macro that is gone is checked");
        Equal(sockets.Add(SocketKind.BufferA, P6Enter), null, "the list of a macro that is gone goes out"); Equal(sockets.Why, sockets.Gone);
        sockets.Open(macro with { Version = 2, Reference = "{\"record\":\"macro/one\",\"version\":2}" }); Equal((sockets.Gone, sockets.Rows[1].Typed), ((string?)null, "7"), "what was typed is lost with the version"); Check(sockets.Enter("k") && sockets.Remove("target", P6Enter)!.Args.Contains("\"version\":2", StringComparison.Ordinal), "it goes to the old version");
        sockets.Follow(null); Equal(sockets.Gone, "one is not on the shelf any more."); sockets.Open(P6Socketed("two", List)); Equal((sockets.Gone, sockets.Rows[1].Typed), ((string?)null, (string?)null));
    }

    // A macro that is saved again keeps its sockets, a file carries none, and the window says both where it speaks of the macro.
    private static void P6SocketsGoWithTheName()
    {
        SolveMacro macro = P6Socketed("one", P6Engine), none = P6Of("one", 5, 6); string Asks(SolveMacro stands) => new MacroNaming("word", "{}", "the act, 4 turns", null, "one", stands).Text;
        Equal(Asks(macro), "This makes version 2 of one, which keeps its 6 sockets. Save the act, 4 turns?"); Equal(Asks(none), "This makes version 2 of one. Save the act, 4 turns?"); Equal(Asks(P6Socketed("one", """[{"slot":"target"}]""")), "This makes version 2 of one, which keeps its 1 socket. Save the act, 4 turns?");
        string Tip(SolveMacro of) { var shelf = new Shelf(); shelf.Take("o1", P6Page(of)); return shelf.Rows[0].Tiles[0].Tip; }
        Check(Tip(macro).Contains("Sockets: Target, times (Nat), Buffer B, Buffer A, Target frame, Lead_in2 (Word)", StringComparison.Ordinal) && !Tip(none).Contains("ocket", StringComparison.Ordinal), Tip(macro));
        var imported = new SolveMacroOrigin("imported", null, null, null, false, 0); Equal((Shelf.Maker(none with { Origin = imported }), Shelf.Maker(macro with { Origin = imported }), Shelf.Maker(none)), ((string?)"imported · its file carries no sockets", (string?)"imported", (string?)null));
        Check(Repo("tools/looklab/app/Chrome/Ui/MacroFilesSheet.cs").Contains("MacroFiles.NoSockets", StringComparison.Ordinal), "the sheet does not say it"); Check(!Repo("rust/c600-session/src/persist/macro_set.rs").Contains("socket", StringComparison.OrdinalIgnoreCase), "the file carries sockets now");
    }

    // Test 7 of the brief: every sentence of the three models, and what they say in use.
    private static void P6NoWordWeighsOrPromises()
    {
        var said = new List<string>(); said.AddRange(Enum.GetValues<SocketType>().Select(SocketValue.Takes)); foreach (Type of in new[] { typeof(Stencil), typeof(Shelf), typeof(Sockets) }) said.AddRange(of.GetFields(BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy).Where(one => one.IsLiteral && one.FieldType == typeof(string) && one.Name != nameof(Sockets.SetRow)).Select(one => (string)one.GetRawConstantValue()!)); Check(said.Count > 15, "no sentences");
        var host = new P6Host(2); host.Roles["target"] = 1005; host.Roles["buffer_a"] = 1300; host.Library["big"] = new(1, 6, Enumerable.Range(0, 260).ToArray(), 1); host.Stencil.Changed += () => { said.Add(host.Stencil.Line); if (host.Stencil.Why is { } why) said.Add(why); };
        host.Lift("one", P6Key); host.Frames(); string line = host.Stencil.Line; Check(line.StartsWith($"one at {PlaceNames.Place(1005)}: copy 1 here, {Stencil.NotAll} · holds the Target and buffer A · ", StringComparison.Ordinal) && line.EndsWith(" turns · moves 3 pieces of this orbit", StringComparison.Ordinal), line);
        host.Stencil.Copies(-1); host.Frames(); host.Stencil.Copies(1); host.Frames(); host.Stencil.LetGo(P6Enter); host.Frames(); host.Lift("big", P6Key); host.Frames(); Check(host.Stencil.Line.EndsWith("moves more than the 200 pieces that are drawn", StringComparison.Ordinal), host.Stencil.Line); host.Stencil.Cell("0"); host.Stencil.Cell("7"); host.Frames();
        Check(said.Any(one => one.Contains("holds no role", StringComparison.Ordinal)), "a copy without a role is not said");
        var shelf = new Shelf(); shelf.Take("o1", P6Page(P6Of("x", 5, 1, 2, 3, 4, 5), P6Of("y", 5) with { Effect = null, Pending = true })); said.AddRange(shelf.Rows.SelectMany(row => row.Tiles.SelectMany(tile => new[] { row.Head, tile.Others, tile.Turns, tile.Tip })));
        foreach (string text in said) Check(!Regex.IsMatch(text, @"\b(better|best|good|recommend\w*|suggest\w*|next|safe|solv(e|es|ed|ing) (it|this|the)|fits?|scor\w*|rank\w*|suit\w*|useful|draft|direct|phase|protection|Prepare|Core|Cleanup)\b|KN\d|LG\d", RegexOptions.IgnoreCase), "a word that weighs, promises or is none of the screen's: " + text);
    }
}
