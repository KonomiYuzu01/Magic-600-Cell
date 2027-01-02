using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 gap package 22b: the tile of a macro, what its row says, the blocks of a copy, and a macro from the history. The host is
// the one of K2MacroTests.cs. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2MacroWindowTests() => new (string, Action)[]
    {
        (nameof(K2MwTheSolverChoosesTheTile), K2MwTheSolverChoosesTheTile),
        (nameof(K2MwATileLooksLikeNoState), K2MwATileLooksLikeNoState),
        (nameof(K2MwATileGoesWithItsSolve), K2MwATileGoesWithItsSolve),
        (nameof(K2MwTheRowSaysWhatTheHostTold), K2MwTheRowSaysWhatTheHostTold),
        (nameof(K2MwAPreviewIsOfThisMacroAlone), K2MwAPreviewIsOfThisMacroAlone),
        (nameof(K2MwAnEffectThatIsWorkedOutIsAskedForAgain), K2MwAnEffectThatIsWorkedOutIsAskedForAgain),
        (nameof(K2MwTheTileStandsBesideTheNameElsewhere), K2MwTheTileStandsBesideTheNameElsewhere),
        (nameof(K2MwACopyChangesNothingUnasked), K2MwACopyChangesNothingUnasked),
        (nameof(K2MwThePreviewIsOfTheBlocksOnTheScreen), K2MwThePreviewIsOfTheBlocksOnTheScreen),
        (nameof(K2MwAMutedBlockCountsNowhere), K2MwAMutedBlockCountsNowhere),
        (nameof(K2MwTheBlocksAreTheSolversOwn), K2MwTheBlocksAreTheSolversOwn),
        (nameof(K2MwAnOpenEditGoesWithItsSolve), K2MwAnOpenEditGoesWithItsSolve),
        (nameof(K2MwAPhaseThatChangedElsewhere), K2MwAPhaseThatChangedElsewhere),
        (nameof(K2MwAMacroFromTheHistory), K2MwAMacroFromTheHistory),
        (nameof(K2MwManyBlocksScroll), K2MwManyBlocksScroll),
    };

    private const string K2MwTiles = "tools/looklab/app/Chrome/Model/MacroTiles.cs", K2MwTile = "tools/looklab/app/Chrome/Ui/MacroTile.cs";
    private static JsonObject K2MwTold(string json) => JsonNode.Parse(json)!.AsObject();

    // Never 4: the program chooses a tile, or calls an effect good.
    private static void K2MwTheSolverChoosesTheTile()
    {
        K2MacHost host = K2MacHolds(("cycle", 2, 4), ("swap", 1, 6)); host.Told["cycle"] = K2MwTold("""{"note":"the solver's \"own\" words"}"""); host.Chosen = ("cycle", 2); SolveMacros macros = K2MacOpen(host);
        SolveMacro cycle = macros.Rows[0]; Equal((cycle.Tile, MacroTiles.Words(cycle.Tile)), (null, "Plain tile"), "a tile that nobody chose");
        // A triangle is lit only in a colour that the solver chose: none is taken for them.
        Check(SolveMacros.Handles(MacroTiles.Row, MacroTiles.Of(cycle, 1, null)), "the tile's row is not the library's"); K2MacNotSent(macros.Press(MacroTiles.Row, MacroTiles.Of(cycle, 1, null)), MacroTiles.NeedsColour, "a colour of the program's");
        // Every tile there is can be chosen, each press sends exactly the one that was pressed, and the note goes with it.
        const string note = "\"note\":\"the solver's \\\"own\\\" words\"";
        foreach (int lit in Enumerable.Range(0, 16)) foreach (int colour in Enumerable.Range(0, MacroTiles.Colours))
            K2MacArgs(macros.Press(MacroTiles.Row, MacroTiles.Of(cycle, lit, colour)), "macro.metadata.set", $$$"""{"macro":{"record":"macro/cycle","version":2},"metadata":{"tile":{"lit":{{{lit}}},"colour":{{{colour}}}},{{{note}}}}}""");
        K2MacArgs(macros.Press(MacroTiles.Row, MacroTiles.Of(cycle, null, null)), "macro.metadata.set", $$$"""{"macro":{"record":"macro/cycle","version":2},"metadata":{"tile":null,{{{note}}}}}""");
        foreach (string bad in new[] { "tile:16:0:macro:2:cycle", "tile:1:4:macro:2:cycle", "tile:1:0:", "tile:1:0:cycle" }) K2MacNotSent(macros.Press(MacroTiles.Row, bad), MacroTiles.NoTile, bad);
        K2MacNotSent(macros.Press(MacroTiles.Row, MacroTiles.Of(cycle with { Version = 1 }, 1, 1)), SolveRequests.Changed, "a tile for a macro that changed");
        // A press shows nothing by itself: the tile is the one that the host has.
        Equal(macros.Rows[0].Tile, null, "a tile that the host does not have"); macros.Take(host.Writes(() => host.Told["cycle"]["tile"] = K2MwTold("""{"lit":9,"colour":2}"""))); K2MacFrames(macros, host);
        Equal((macros.Rows[0].Tile, macros.Chosen.Shown!.Macro!.Tile, macros.Rows[1].Tile), (new SolveMacroTile(9, 2), new SolveMacroTile(9, 2), null)); Equal(MacroTiles.Words(macros.Rows[0].Tile), "Tile: top and left lit, colour 3 of 4"); Equal(MacroTiles.Words(new(0, 0)), "Tile: nothing lit, colour 1 of 4");
        // The tile and the effect get no judgement, and no default stands in the files.
        foreach (string path in K2MacFiles.Append(K2MwTiles).Append(K2MwTile))
            Check(!Regex.IsMatch(Repo(path), @"(?i)""[^""]*\b(good|better|best|short(er|est)?|useful|suits?|commutator|conjugat\w*|cycles? of|3-cycle|recommend\w*)\b[^""]*""|new Random|GetHashCode"), path + " judges a macro or makes up a tile");
    }

    // Never 5: the colour of a tile is one of a state, or the tile is told apart by its colour alone.
    private static void K2MwATileLooksLikeNoState()
    {
        string[] tiles = Enumerable.Range(0, MacroTiles.Colours).Select(MacroTiles.Token).ToArray(); Sequence(tiles, new[] { "tile.1", "tile.2", "tile.3", "tile.4" });
        string[] states = Design.Roles.Values.Where(role => role.Group == "state" || Regex.IsMatch(role.Id, @"^(commit|lamp|rail\.status)\.")).Select(role => role.Id).ToArray(); Check(states.Length > 20, "the states are not found");
        foreach (string theme in new[] { "graphite", "paper" })
        {
            TokenSet t = K2MwTheme(theme);
            foreach (string tile in tiles)
            {
                Check(Design.Roles.TryGetValue(tile, out var role) && role!.Group == "encoding" && role.Cue!.Contains("name", StringComparison.Ordinal), tile + " says no other cue than its colour");
                foreach (string state in states) Check(t.Colours[tile].Value != t.Colours[state].Value, $"{theme}: {tile} is the colour of {state}");
            }
            Equal(tiles.Select(tile => t.Colours[tile].Value).Distinct().Count(), 4, theme + ": two tiles of one colour");
        }
        // The pattern is drawn, and in words the lit triangles and the number of the colour stand beside the name.
        Equal((MacroTiles.Cells.Count, MacroTiles.Cells.Select(cell => cell.Name).Distinct().Count()), (4, 4)); Equal(Enumerable.Range(0, 16).SelectMany(lit => Enumerable.Range(0, 4).Select(colour => MacroTiles.Words(new(lit, colour)))).Distinct().Count(), 64, "two tiles have the same words");
        string drawn = Repo(K2MwTile), pages = Repo(K2MacFiles[4]); Check(drawn.Contains("MacroTiles.Words(", StringComparison.Ordinal) && drawn.Contains("DrawPolyline(", StringComparison.Ordinal) && !Regex.IsMatch(drawn, @"new Color\(|Colors\."), "a tile has no words, no outline, or a colour beside the tokens");
        Check(Regex.IsMatch(pages, @"SolveMacroWords\.Number\(\w+ \+ 1\)"), "a colour is offered by its colour alone");
        // The four triangles fill the outline, each once: no pattern looks like another one.
        double Area((float X, float Y)[] c) => Math.Abs((c[1].X - c[0].X) * (c[2].Y - c[0].Y) - (c[2].X - c[0].X) * (c[1].Y - c[0].Y)) / 2; double all = MacroTiles.Cells.Sum(cell => Area(cell.Corners)); Near(all, (21.5 - 2.5) * (20 - 3.5) / 2, 1.5);
    }

    private static TokenSet K2MwTheme(string theme) => new(Design, Themes().Single(one => one.Id == theme), "compact", 1);

    // Never 6: the tile of one solve shows in the next.
    private static void K2MwATileGoesWithItsSolve()
    {
        K2MacHost host = K2MacHolds(("cycle", 1, 4)); host.Told["cycle"] = K2MwTold("""{"tile":{"lit":5,"colour":1}}"""); host.Chosen = ("cycle", 1); SolveMacros macros = K2MacOpen(host); Equal(macros.Macro("macro/cycle")?.Tile, new SolveMacroTile(5, 1), "the tile is not known by its record");
        K2MacHost next = K2MacHolds(("cycle", 1, 4)); next.Opening = "o2"; macros.Take(next.Receipt()); Equal((macros.Macro("macro/cycle"), macros.Rows.Count, macros.Chosen.Shown), (null, 0, null), "a macro of the solve before");
        K2MacFrames(macros, next); Equal((macros.Rows[0].Tile, macros.Macro("macro/cycle")!.Tile), (null, null), "the tile of the solve before"); macros.Close(); Equal(macros.Macro("macro/cycle"), null, "a tile stays after the solve closed");
    }

    private static void K2MwTheRowSaysWhatTheHostTold()
    {
        K2MacHost host = K2MacHolds(("a", 1, 1), ("b", 3, 8), ("c", 1, 8), ("d", 1, 8), ("e", 1, 2), ("f", 1, 2)); TimeZoneInfo zone = TimeZoneInfo.CreateCustomTimeZone("two", TimeSpan.FromHours(2), "two", "two");
        host.Told["b"] = K2MwTold("""{"origin":{"kind":"phase","phase":"Core","entries":null,"label":null},"saved":"2026-12-26T23:03:04Z","ways":[{"x":1}]}"""); host.Told["c"] = K2MwTold("""{"origin":{"kind":"history","phase":null,"entries":{"first":4,"last":7},"label":null}}""");
        host.Told["d"] = K2MwTold("""{"origin":{"kind":"history","phase":null,"entries":{"first":4,"last":4},"label":{"classes":["x"],"read_state":true}},"effect":null,"pending":true}"""); host.Told["e"] = K2MwTold("""{"origin":{"kind":"program","phase":null,"entries":null,"label":{"classes":[]}},"effect":[[-1,2,2],[0,14,28],[33,9,180]]}"""); host.Told["f"] = K2MwTold("""{"origin":{"kind":"program","phase":null,"entries":null,"label":{"classes":[],"read_state":true}}}""");
        SolveMacros macros = K2MacOpen(host); string[] said = macros.Rows.Select(macro => SolveMacroWords.Detail(macro, null, zone)).ToArray(); const string dot = " \u00b7 ";
        Sequence(said, new[] { "typed" + dot + "1 turn" + dot + "version 1", "from the act" + dot + "with 1 way of the program's table" + dot + "8 turns" + dot + "saved 2026-12-27 01:03" + dot + "version 3", "from entries 4 to 7 of the history" + dot + "8 turns" + dot + "version 1",
            "from entry 4 of the history" + dot + "a program had a part in it" + dot + "read the state" + dot + "8 turns" + dot + "version 1", "made by a program" + dot + "2 turns" + dot + "version 1",
            "made by a program" + dot + "read the state" + dot + "2 turns" + dot + "version 1" }, string.Join(" | ", said));
        // The effect: the host's own count for each orbit it names, nothing for the others, and nothing at all where it says none.
        IReadOnlyDictionary<int, int> moved = SolveMacroWords.Moved(macros.Rows[4])!; Equal((moved.Count, moved[0], moved[1], moved[33], moved[-1]), (36, 14, 0, 9, 2)); Equal(SolveMacroWords.Moved(macros.Rows[3]), null, "an effect that is not known");
        Equal(SolveMacroWords.Effect(macros.Rows[4]), "Moves pieces of 2 of the 35 orbits and 2 centres; no certificate"); Equal(SolveMacroWords.Effect(macros.Rows[3]), "What it moves is still worked out"); Equal(SolveMacroWords.Effect(macros.Rows[4] with { Effect = null }), "What it moves is not known");
        int[] order = Enumerable.Range(0, 35).Reverse().ToArray(); EffectSignature signature = EffectSignature.Told(moved, order); Check(EffectSignature.Told(null, order).Slots.All(slot => slot.Mark == SignatureMark.Unknown), "an effect that nobody knows is drawn"); Sequence(signature.Slots.Select(slot => slot.Orbit), order); Sequence(signature.Slots.Where(slot => slot.Mark == SignatureMark.Moved).Select(slot => slot.Orbit), new[] { 33, 0 }); Check(signature.Slots.All(slot => slot.Mark != SignatureMark.Unknown), "an orbit that stays is not told");
        // The panel lays it out in the order of the rail that is on the screen, and draws it again when the solver changes that order.
        string tiles = Repo(K2MacFiles[3]), adapter = Repo(K2MacFiles[2]), rail = Repo("renderer/shell/project/ShellAdapters.Rail.cs");
        Check(tiles.Contains("EffectSignature.Told(SolveMacroWords.Moved(macro), order)", StringComparison.Ordinal) && adapter.Contains("window.Shelf.Tiles.Order = order;", StringComparison.Ordinal) && rail.Contains("_rail?.Cells().Select(cell => cell.Orbit).ToArray()", StringComparison.Ordinal), "the slots have another order than the rail");
        Check(rail.Contains("OrderChanged += ShellAdapters.Macros.Redraw", StringComparison.Ordinal), "the slots stay in the order of before"); Check(!tiles.Contains("SignatureText", StringComparison.Ordinal), "an effect of the open solve is called a sample");
    }

    private static void K2MwAPreviewIsOfThisMacroAlone()
    {
        K2MacHost host = K2MacHolds(("cycle", 2, 4), ("swap", 1, 6)); host.Draft["Core"].Add((null, 0, new[] { 3 })); host.Chosen = ("swap", 1); SolveMacros macros = K2MacOpen(host);
        K2MacArgs(macros.Press(PreviewWords.BuildRow, "macro:2:cycle"), "operation.preview", """{"draft":{"macro":{"record":"macro/cycle","version":2}}}""");
        Check(!SolveMacros.Handles(PreviewWords.BuildRow, null) && SolveMacros.Handles(PreviewWords.BuildRow, "macro:2:cycle") && !SolveMacros.Handles(PreviewWords.BuildRow, "history:2"), "the draft's preview, or the history's, is the library's");
        K2MacNotSent(macros.Press(PreviewWords.BuildRow, "macro:1:cycle"), SolveRequests.Changed, "the preview of a macro that changed"); K2MacNotSent(macros.Press(PreviewWords.BuildRow, "macro:1:gone"), SolveMacros.NoMacro, "the preview of nothing");
        Sequence(macros.Menu("macro:2:cycle").Select(entry => (entry.Command, entry.Argument, entry.Label)), new (string, string?, string?)[] { ("macro.select", "macro:2:cycle", "Choose"), ("macro.add", "macro:2:cycle", "Add to the act"), ("operation.preview", "macro:2:cycle", "Preview this macro alone") });
        // The library has no word of it: there is nothing to preview. A macro that only the draft does not take is the host's to answer.
        macros.Take(host.Writes(() => { host.Library["cycle"] = (3, 4, "menu", "`cycle` is a word of the twist menu"); })); K2MacFrames(macros, host); Check(macros.Press(PreviewWords.BuildRow, "macro:3:cycle").Row != null, "the window answers for the host");
    }

    private static void K2MwAnEffectThatIsWorkedOutIsAskedForAgain()
    {
        K2MacHost host = K2MacHolds(("a", 1, 1), ("b", 1, 1), ("c", 1, 1)); host.Told["b"] = K2MwTold("""{"effect":null,"pending":true}"""); host.Chosen = ("b", 1); SolveMacros macros = K2MacOpen(host); int reads = host.Reads;
        K2MacFrames(macros, host, 60); Equal(host.Reads, reads, "an effect is asked for in every frame"); host.Now += SolveMacros.Pace; int drawn = 0; macros.Changed += () => drawn++;
        // The rows go on being the library's while the page is read once more: a press is not refused for it.
        macros.Step(host, true, false); Check(macros.List.Stands && macros.Chosen.Stands && macros.Press(SolveMacros.SelectRow, "macro:1:a").Row != null, "a press is refused for an effect"); K2MacFrames(macros, host, 60); Equal(host.Reads, reads + 2, "the readings of one time");
        host.Told["b"] = K2MwTold("""{"effect":[[3,1,1]]}"""); host.Generation++; host.Now += SolveMacros.Pace; K2MacFrames(macros, host); Equal((macros.Rows[1].Pending, macros.Chosen.Shown!.Macro!.Pending, SolveMacroWords.Effect(macros.Rows[1])), (false, false, "Moves pieces of 1 of the 35 orbits; no certificate"));
        reads = host.Reads; host.Now += 10 * SolveMacros.Pace; K2MacFrames(macros, host, 60); Equal(host.Reads, reads, "a library that is whole is read again"); Check(drawn > 0, "the effect is not drawn");
        // Out of sight nothing is asked for.
        host.Told["b"] = K2MwTold("""{"effect":null,"pending":true}"""); macros.Take(host.Writes(() => { })); K2MacFrames(macros, host); reads = host.Reads; host.Now += SolveMacros.Pace; for (int i = 0; i < 9; i++) macros.Step(host, seen: false, waits: false); Equal(host.Reads, reads, "a dock out of sight asks");
        // The agreement to a next version is for the version, whatever was read of its effect since.
        host.Draft["Core"].Add((null, 0, new[] { 3 })); macros = K2MacNaming(host); macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("b")); string agreed = macros.Asked!.Argument("b"); K2MacFrames(macros, host, 1); host.Told["b"] = K2MwTold("""{"effect":[[3,1,1]]}"""); host.Now += SolveMacros.Deliberate; K2MacFrames(macros, host);
        Check(macros.Press(LibraryModel.SaveRow, agreed).Row != null, "the question is asked again for an effect: " + macros.Refused);
    }

    // The tile stands wherever the macro's name does. The names come from other readings; the library is read for them, also with
    // its dock out of sight, and only for them.
    private static void K2MwTheTileStandsBesideTheNameElsewhere()
    {
        K2MacHost host = K2MacHolds(Enumerable.Range(0, 30).Select(i => ($"m{i:00}", 1L, 1)).ToArray()); host.Told["m29"] = K2MwTold("""{"tile":{"lit":1,"colour":0}}"""); var macros = new SolveMacros(5, () => host.Now); int told = 0; macros.Told += () => told++; macros.Take(host.Receipt());
        void Out(int frames = 40) { for (int i = 0; i < frames; i++) macros.Step(host, seen: false, waits: false); }
        Out(); Equal(host.Reads, 0, "a library that nobody looks at is read"); Equal(macros.Macro("macro/m29"), null, "a tile that is not read looks like the plain one"); Out(1); Equal(host.Reads, 1, "readings of one frame"); Out(); Equal((macros.Macro("macro/m29")!.Tile, told), (new SolveMacroTile(1, 0), 1), "the other panels are not told once");
        int reads = host.Reads; Out(); Equal(macros.Macro("macro/none"), null); Out(); Equal(host.Reads, reads, "a whole library is read again for a name that it does not have"); macros.Take(host.Writes(() => host.Told["m29"] = K2MwTold("""{"tile":null}"""))); Out(); Equal((macros.Macro("macro/m29")!.Tile, told), (null, 2), "the tile of before");
        host.Fails = "the store is busy"; macros.Take(host.Writes(() => { })); Out(3); reads = host.Reads; macros.Macro("macro/m29"); Out(); Equal(host.Reads, reads, "a reading that failed is asked for each frame");
        // A question that nobody sees is not one that the solver looked at.
        host = K2MacHolds(("m00", 1, 1), ("m29", 1, 1)); host.Draft["Core"].Add((null, 0, new[] { 3 })); macros = K2MacNaming(host); macros.Take(host.Writes(() => { })); macros.Macro("macro/m29"); K2MacFrames(macros, host); macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("m00")); macros.List.Due(); Out(2); Equal(macros.Asked!.Drawn, false, "a question out of sight counts as seen");
        string history = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs"), line = Repo("tools/looklab/app/Chrome/Ui/DraftLine.cs");
        foreach ((string of, string text) in new[] { ("history", history), ("list of the history", Repo("tools/looklab/app/Chrome/Ui/HistoryList.cs")), ("draft line", line) }) Check(text.Contains("MacroTile.Before(", StringComparison.Ordinal), "the " + of + " names a macro without its tile");
        Check(Repo(K2MacFiles[3]).Contains("MacroTile.Paint(this, macro.Tile,", StringComparison.Ordinal), "the shelf names a macro without its tile");
        foreach (string adapter in new[] { "History" }) Check(Repo("renderer/shell/project/ShellAdapters.Tree.cs").Contains("MacroOf = record => ShellAdapters.Macros.Macro(record)", StringComparison.Ordinal), "the " + adapter + " has no tiles");
        // The draft tells which macros it names, each once, and the history the macro of an entry.
        Sequence(SolveMacroWords.Names(new SolvePhase("Core", "solving/draft/core", new SolvePart[] { new(null, "macro/a", 1), new(new[] { 3 }, null, null), new(null, "macro/b", 1), new(null, "macro/a", 1) }, 4, null, null, null)), new[] { "macro/a", "macro/b" });
    }

    // ----- the blocks of a copy -----

    // The session under the blocks: it writes a phase of the draft, drops a preview and makes one, and says what it was sent.
    private sealed class K2MwSession
    {
        public required K2MacHost Solve; public required SolveMacros Macros;
        public readonly List<string> Sent = new();
        public ulong? Pending, Working; public string? Refuses; public bool Silent; private ulong made = 40;
        public HostPreview? Preview() => Silent ? null : new(Pending, Pending != null, 0, null, Working is { } job ? new WordAtWork(job, 9) : null);
        public SentCall Send(string row, string args)
        {
            Sent.Add(row); JsonNode asked = JsonNode.Parse(args)!;
            if (row == Refuses) { CommandReceipt no = Solve.Receipt(CommandOutcome.Refused, "the disk is full"); Macros.Take(no); return new(SentState.Ended) { Receipt = no }; }
            if (row == "operation.preview.cancel") { if (Pending == (ulong)asked["preview"]!) Pending = null; else if (Working == (ulong)asked["preview"]!) Working = null; else throw new Exception("a cancel of no preview"); }
            if (row == "operation.preview") { Check(Pending == null && Working == null, "a preview of before is still there"); Equal(args, """{"draft":{"record":"solving/draft"}}"""); Pending = ++made; return new(SentState.Running, made); }
            CommandReceipt done = row != "operation.phase.edit" ? Solve.Receipt() : Solve.Writes(() =>
            {
                JsonArray steps = asked["word"]!["recipe"]!.AsArray(); Check(steps.Count < 2 && steps.All(step => (string)step!["kind"]! == "word"), args);
                int[] letters = steps.SelectMany(step => step!["moves"]!.AsArray()).Select(letter => (int)letter!).ToArray(); var phase = Solve.Draft[(string)asked["phase"]!]; phase.Clear(); if (letters.Length > 0) phase.Add((null, 0, letters));
            });
            Macros.Take(done); return new(SentState.Ended) { Receipt = done };
        }
        public string[] Took() { string[] sent = Sent.ToArray(); Sent.Clear(); return sent; }
        public int[] Word(string phase = "Core") => Solve.Draft[phase].SelectMany(part => part.Letters ?? Solve.Words[part.Record!]).ToArray();
    }

    // The macro "cycle" of four turns, opened as a copy in Core, seen by a frame.
    private static K2MwSession K2MwCopy(params int[] word)
    {
        if (word.Length == 0) word = new[] { 3, -7, 12, 40 };
        K2MacHost host = K2MacHolds(("cycle", 2, word.Length)); host.Words["cycle"] = word; host.Chosen = ("cycle", 2); var session = new K2MwSession { Solve = host, Macros = K2MacOpen(host) };
        K2MwCopies(session, "macro:2:cycle"); Check(session.Macros.Blocks.Shown, "the copy has no blocks: " + session.Macros.Refused); return session;
    }
    private static void K2MwCopies(K2MwSession at, string argument)
    {
        MacroPress press = at.Macros.Press(MacroBlocks.CopyRow, argument); Check(press.Row == "macro.replace", "no copy: " + press.Why); JsonNode asked = JsonNode.Parse(press.Args!)!; Equal((long)asked["macro"]!["version"]!, 2L);
        CommandReceipt done = at.Solve.Writes(() => at.Solve.Draft[(string)asked["phase"]!] = new() { ("cycle", 2, null) }); at.Macros.Take(done); at.Macros.Sent(press, new SentCall(SentState.Ended) { Receipt = done }); K2MacFrames(at.Macros, at.Solve);
    }
    private static string? K2MwDo(K2MwSession at, string what) { string? why = at.Macros.Change(at.Macros.Blocks.Of(what), at.Send, at.Preview); K2MacFrames(at.Macros, at.Solve); return why; }
    private static string K2MwSeen(K2MwSession at) => string.Join(" ", at.Macros.Blocks.Blocks.Select(block => block.Turn.Letter + (block.Muted ? "m" : "")));

    // Never 1: editing changes the macro in the library, or a phase that was not empty is overwritten without its question.
    private static void K2MwACopyChangesNothingUnasked()
    {
        K2MwSession at = K2MwCopy(); SolveMacros macros = at.Macros; Sequence(at.Word(), new[] { 3, -7, 12, 40 }); string library = string.Join("|", at.Solve.Library);
        foreach (string what in new[] { "mute:0", "move:1:3", "out:2", "move:0:1", "mute:1" }) Equal(K2MwDo(at, what), null, what); Equal(string.Join("|", at.Solve.Library), library, "the library changed"); Check(at.Took().Distinct().All(row => row is "operation.preview.cancel" or "operation.phase.edit" or "operation.preview"), "a change of a block sends another row");
        // Core has turns now: a copy asks first, a second press of the same button agrees to nothing, and the agreement is for the phase that was shown.
        K2MacNotSent(macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"), null, "a copy over a phase"); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"), null, "a copy by a second press"); Equal(macros.Blocks.Asked!.Text, "The act has 3 turns. Put a copy of cycle there instead?");
        string agreed = macros.Blocks.Asked.Argument; macros.Take(at.Solve.Writes(() => at.Solve.Draft["Core"] = new() { (null, 0, new[] { 9 }) })); K2MacFrames(macros, at.Solve); Equal(macros.Blocks.Asked, null, "a question about a phase of before"); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, agreed), SolveMacros.NotAsked, "a phase that was not shown");
        macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, agreed.Replace("Core", "Prepare")), SolveMacros.NotAsked, "another phase"); macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); macros.Stay(); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, agreed), SolveMacros.NotAsked, "a question that was let go");
        macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, agreed), SolveMacros.NotAsked, "the second half of a double click"); at.Solve.Now += SolveMacros.Deliberate; K2MacArgs(macros.Press(MacroBlocks.CopyRow, macros.Blocks.Asked!.Argument), "macro.replace", """{"macro":{"record":"macro/cycle","version":2},"phase":"Core"}""");
        // An empty phase takes it at once; muted blocks of an open copy go only after a question. The library's macro is replaced only by a save.
        at = K2MwCopy(); K2MwDo(at, "mute:1"); at.Macros.Activate("Prepare"); K2MacNotSent(at.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"), null, "a copy that drops muted blocks"); Equal(at.Macros.Blocks.Asked!.Text, "1 muted block of the open copy goes. Open a copy of cycle in the way there?"); K2MwDo(at, "mute:2"); Equal(at.Macros.Blocks.Asked, null, "a question that counts the muted blocks of before");
        // A copy that the host did not make shows no blocks.
        K2MwSession none = new() { Solve = K2MacHolds(("cycle", 2, 2)), Macros = null! }; SolveMacros other = K2MacOpen(none.Solve); MacroPress press = other.Press(MacroBlocks.CopyRow, "macro:2:cycle"); other.Sent(press, new SentCall(SentState.Ended) { Receipt = none.Solve.Receipt(CommandOutcome.Refused, "no") }); K2MacFrames(other, none.Solve); Check(!other.Blocks.Shown && other.Blocks.Name == null, "blocks of a copy that is not there");
    }

    // Never 2: the preview is of an earlier order of the blocks than the ones on the screen, or can be committed then.
    private static void K2MwThePreviewIsOfTheBlocksOnTheScreen()
    {
        K2MwSession at = K2MwCopy(); at.Pending = 7; Equal(K2MwDo(at, "move:0:2"), null); Sequence(at.Took(), new[] { "operation.preview.cancel", "operation.phase.edit", "operation.preview" }, "the preview of before goes first, then the phase, then its preview");
        Equal((K2MwSeen(at), at.Pending), ("-7 12 3 40", 41ul)); Sequence(at.Word(), new[] { -7, 12, 3, 40 }); at.Pending = null; at.Working = 41; Equal(K2MwDo(at, "out:0"), null, "a preview that is still worked out"); Equal((at.Working, at.Pending, K2MwSeen(at)), (null, 42ul, "12 3 40"));
        // A preview from before the copy, held or at work, goes as the copy opens: the bar commits nothing that is not on the screen.
        K2MwSession before = K2MwCopy(); before.Macros.Blocks.Close(); before.Macros.Blocks.Begin(before.Macros.List.Shown!.Macros[0], "Core"); before.Pending = 7; before.Working = 8;
        before.Macros.Copied(before.Send, before.Preview); Equal((before.Pending, before.Working), ((ulong?)null, (ulong?)null), "a preview of another word stands beside the blocks"); Sequence(before.Took(), new[] { "operation.preview.cancel", "operation.preview.cancel" });
        before.Silent = true; before.Macros.Copied(before.Send, before.Preview); Equal(before.Macros.Refused, HostPreview.Unread);
        // One that cannot be dropped, or of which nobody knows, keeps the blocks as they are; so does a phase that is not written, and then there is no preview.
        at.Took(); at.Refuses = "operation.preview.cancel"; Equal((K2MwDo(at, "out:0"), K2MwSeen(at)), ("the disk is full", "12 3 40")); Sequence(at.Took(), new[] { "operation.preview.cancel" }); at.Refuses = null; at.Silent = true; Equal((K2MwDo(at, "out:0"), K2MwSeen(at)), (HostPreview.Unread, "12 3 40")); Equal(at.Took().Length, 0);
        at.Silent = false; at.Refuses = "operation.phase.edit"; Equal((K2MwDo(at, "out:0"), K2MwSeen(at), at.Pending), ("the disk is full", "12 3 40", null)); Equal(at.Macros.Refused, "the disk is full", "the panel does not say why");
        // A preview that the host refuses: the blocks are the phase's, and nothing can be committed.
        at.Refuses = "operation.preview"; Equal((K2MwDo(at, "out:0"), K2MwSeen(at), at.Pending), ("the disk is full", "3 40", null)); Sequence(at.Word(), new[] { 3, 40 }); at.Refuses = null;
        // A press is for the blocks that were drawn, and none runs until the phase is read again.
        string drawn = at.Macros.Blocks.Of("out:0"); Equal(K2MwDo(at, "move:0:1"), null); at.Took(); Equal((at.Macros.Change(drawn, at.Send, at.Preview), at.Took().Length), (MacroBlocks.Moved, 0), "a press for the order of before"); at.Macros.Take(at.Solve.Writes(() => { })); Equal(at.Macros.Change(at.Macros.Blocks.Of("out:0"), at.Send, at.Preview), SolveMacros.Again, "a change over a phase that nobody read");
        K2MacFrames(at.Macros, at.Solve); foreach (string bad in new[] { "out:9", "move:0:9", "mute:", "best:0" }) Equal(at.Macros.Change(at.Macros.Blocks.Of(bad), at.Send, at.Preview), MacroBlocks.Moved, bad); Equal(at.Took().Length, 0);
    }

    // Never 3: a muted block is counted, previewed, committed or saved.
    private static void K2MwAMutedBlockCountsNowhere()
    {
        K2MwSession at = K2MwCopy(); MacroBlocks blocks = at.Macros.Blocks; Equal(blocks.Words, "Copy of cycle in the act: 4 turns"); Equal(K2MwDo(at, "mute:1"), null); Equal(K2MwSeen(at), "3 -7m 12 40", "a muted block keeps its place"); Sequence(at.Word(), new[] { 3, 12, 40 }, "a muted block is in the phase"); Equal(at.Pending, 41ul);
        Equal(blocks.Words, "Copy of cycle in the act: 3 turns. 1 muted block does not count, and goes when this copy, the solve or the program closes");
        // What is saved is the phase, and the question counts what is in it.
        at.Macros.Press(LibraryModel.SaveRow, "phase:Core"); K2MacFrames(at.Macros, at.Solve); Equal(at.Macros.Asked!.Text, "Save the act, 3 turns, as a macro"); at.Macros.Press(LibraryModel.SaveRow, at.Macros.Asked.Argument("cycle")); Equal(at.Macros.Asked!.Text, "This makes version 3 of cycle. Save the act, 3 turns?"); at.Macros.Stay();
        // A muted block that moves, or goes, changes no word: nothing is sent, and the preview stays.
        at.Took(); Equal((K2MwDo(at, "move:1:3"), K2MwSeen(at), at.Took().Length), (null, "3 12 40 -7m", 0)); Equal((K2MwDo(at, "mute:3"), K2MwSeen(at)), (null, "3 12 40 -7")); Sequence(at.Word(), new[] { 3, 12, 40, -7 }, "a block that sounds again has its place");
        // With every block muted or out there is no turn: the phase is empty, and nothing is previewed or can be saved.
        foreach (int i in Enumerable.Range(0, 4)) K2MwDo(at, "mute:" + i); Equal((at.Word().Length, at.Pending, K2MwSeen(at)), (0, null, "3m 12m 40m -7m")); K2MacNotSent(at.Macros.Press(LibraryModel.SaveRow, "phase:Core"), SolveMacros.Empty, "a save of muted blocks"); Equal((K2MwDo(at, "mute:2"), K2MwSeen(at)), (null, "3m 12m 40 -7m"), "the last blocks are gone");
        at.Took(); at.Macros.Blocks.Close(); Equal((blocks.Shown, blocks.Words, at.Took().Length), (false, "", 0)); Sequence(at.Word(), new[] { 40 }, "closing the blocks changes the phase");
    }

    // Never 4: the program chooses an order, a shorter form or a better macro.
    private static void K2MwTheBlocksAreTheSolversOwn()
    {
        // Turns that undo each other, or could be one, stay as the solver has them; the blocks are one for each turn, in the word's order.
        K2MwSession at = K2MwCopy(5, -5, 7, 7, 7, 5); Equal(K2MwSeen(at), "5 -5 7 7 7 5"); Equal(at.Macros.Blocks.At, null, "a block is chosen by nobody"); Equal(K2MwDo(at, "move:5:0"), null); Equal(K2MwSeen(at), "5 5 -5 7 7 7"); Sequence(at.Word(), new[] { 5, 5, -5, 7, 7, 7 }); Equal(at.Macros.Blocks.At, 0, "the moved block is not the chosen one");
        Equal(at.Macros.Blocks.Blocks[2].Turn, new SolveTurn(-5, 4, "(0 2 1)"), "a turn that the host did not tell"); Equal(MacroBlocks.Tip(at.Macros.Blocks.Blocks[2], 2), "Turn 3: cell C5, (0 2 1)");
        foreach (string path in new[] { K2MwModel, K2MwView }) Check(!Regex.IsMatch(Repo(path), @"OrderBy|\.Sort\(|MaxBy|MinBy|\bRank|Recommend|Suggest|Shorten|Simplif|Reduce|Inverse|operation\.execute|commit"""), path + " puts turns in an order, or commits");
    }

    private const string K2MwModel = "tools/looklab/app/Chrome/Model/MacroBlocks.cs", K2MwView = "tools/looklab/app/Chrome/Ui/MacroBlocksView.cs";

    // Never 6: an open edit of one solve shows in the next.
    private static void K2MwAnOpenEditGoesWithItsSolve()
    {
        K2MwSession at = K2MwCopy(); K2MwDo(at, "mute:1"); at.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); string old = at.Macros.Blocks.Of("mute:1"); MacroBlocks blocks = at.Macros.Blocks; Check(blocks.Asked != null, "no question");
        K2MacHost next = K2MacHolds(("cycle", 2, 4)); next.Opening = "o2"; next.Words["cycle"] = new[] { 3, -7, 12, 40 }; next.Draft["Core"].Add((null, 0, new[] { 3, 12, 40 })); at.Macros.Take(next.Receipt());
        Equal((blocks.Shown, blocks.Name, blocks.Asked, blocks.At, blocks.Words), (false, null, null, null, ""), "the copy of the solve before"); K2MacFrames(at.Macros, next); Check(!blocks.Shown && blocks.Blocks.Count == 0, "the phase of the next solve opens the blocks of the last one");
        at.Took(); Equal((at.Macros.Change(old, at.Send, at.Preview), at.Took().Length), (MacroBlocks.Moved, 0), "a block of the solve before");
        // The solve went while the turns were being read.
        K2MwSession late = K2MwCopy(Enumerable.Range(1, 1500).ToArray()); K2MacHost after = K2MacHolds(("x", 1, 1)); after.Opening = "o3"; late.Macros.Blocks.Close(); K2MwSession half = new() { Solve = late.Solve, Macros = late.Macros }; late.Solve.Draft["Core"].Clear(); late.Macros.Take(late.Solve.Writes(() => { })); K2MacFrames(late.Macros, late.Solve);
        late.Solve.Meanwhile = null; MacroPress press = late.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); CommandReceipt done = late.Solve.Writes(() => late.Solve.Draft["Core"] = new() { ("cycle", 2, null) }); late.Macros.Take(done); late.Macros.Sent(press, new SentCall(SentState.Ended) { Receipt = done }); K2MacFrames(late.Macros, late.Solve, 3); late.Macros.Take(after.Receipt()); K2MacFrames(late.Macros, after); Check(!late.Macros.Blocks.Shown && late.Macros.Blocks.Name == null, "blocks that were half read come to the next solve");
        at = K2MwCopy(); at.Macros.Close(); Check(!at.Macros.Blocks.Shown, "the blocks stay after the solve closed"); Check(Repo("renderer/shell/solve-state.json").Contains("\"MacroBlocks\"", StringComparison.Ordinal), "nobody says what a switch does with the blocks");
    }

    // Undo and redo of the phase bring the blocks of then back; another change of the phase ends the edit, and says so.
    private static void K2MwAPhaseThatChangedElsewhere()
    {
        K2MwSession at = K2MwCopy(); K2MwDo(at, "mute:1"); K2MwDo(at, "move:0:3"); Equal(K2MwSeen(at), "-7m 12 40 3"); void Phase(params int[] letters) { at.Macros.Take(at.Solve.Writes(() => at.Solve.Draft["Core"] = new() { (null, 0, letters) })); K2MacFrames(at.Macros, at.Solve); }
        Phase(3, 12, 40); Equal(K2MwSeen(at), "3 -7m 12 40", "an undo leaves the order of after"); Phase(12, 40, 3); Equal(K2MwSeen(at), "-7m 12 40 3", "a redo"); Phase(3, -7, 12, 40); Equal(K2MwSeen(at), "3 -7 12 40"); at.Took();
        Phase(3, -7, 12, 40, 9); Equal((at.Macros.Blocks.Shown, at.Macros.Refused, at.Took().Length), (false, MacroBlocks.Elsewhere, 0), "blocks that are not the phase's"); Sequence(at.Word(), new[] { 3, -7, 12, 40, 9 });
        // A turn on the puzzle, and a change of another phase, leave the edit.
        at = K2MwCopy(); K2MwDo(at, "mute:0"); at.Macros.Take(at.Solve.Turn()); K2MacFrames(at.Macros, at.Solve); at.Macros.Take(at.Solve.Writes(() => at.Solve.Draft["Prepare"].Add((null, 0, new[] { 8 })))); K2MacFrames(at.Macros, at.Solve); Equal(K2MwSeen(at), "3m -7 12 40", "a turn ends the edit");
        // The turns cannot be read: that is said, and no block stands.
        at = K2MwCopy(); at.Macros.Blocks.Close(); at.Solve.Draft["Core"].Clear(); at.Macros.Take(at.Solve.Writes(() => { })); K2MacFrames(at.Macros, at.Solve); MacroPress press = at.Macros.Press(MacroBlocks.CopyRow, "macro:2:cycle"); at.Macros.Sent(press, new SentCall(SentState.Ended) { Receipt = at.Solve.Receipt() }); at.Solve.Fails = "the store is busy"; K2MacFrames(at.Macros, at.Solve); Equal((at.Macros.Blocks.Shown, at.Macros.Refused), (false, "the store is busy"));
    }

    // A macro from an entry of the history, or from a marked stretch of it.
    private static void K2MwAMacroFromTheHistory()
    {
        // The recorded page and the recorded answer of the host.
        (string asked, SolveMoment moment, string first) = K2ReadCase("history first"); SolveHistoryPage page = ((SolveTold<SolveHistoryPage>)SolveRequests.History(false, 4).Read(first, moment)).Value; (string request, _, string answer) = K2ReadCase("action save"); JsonNode told = JsonNode.Parse(request)!; long to = (long)told["entry"]!, from = (long?)told["from"] ?? to;
        SolveRequest<SolveAction> save = SolveRequests.Action(page, to, "save", from: from == to ? null : from); SolveAction action = ((SolveTold<SolveAction>)save.Read(answer, moment)).Value; JsonNode word = JsonNode.Parse(action.Args!)!["word"]!["history"]!; Equal((action.Row, (long)word["first"]!, (long)word["last"]!), ("macro.save", from, to)); Equal(action.Letters, (long)JsonNode.Parse(answer)!["value"]!["letters"]!, "how many turns it would have");
        Check(JsonNode.Parse(SolveRequests.Action(page, 7, "save", from: 4).Json) is var stretch && ((long)stretch!["entry"]!, (long)stretch["from"]!, stretch["move"]) == (7L, 4L, null), "a stretch asks for " + stretch);
        Check(SolveHistory.Handles("macro.save", "history:4") && !SolveHistory.Handles("macro.save", "phase:Core") && !SolveHistory.Handles("macro.save", null), "whose save it is");
        // A mark is the solver's: an entry alone, or from the marked one to the pressed one, whichever is first.
        var history = new SolveHistory(); Equal(history.Stretch(7), (7L, 7L)); history.Mark(4); Equal((history.Stretch(7), history.Stretch(2), history.Stretch(4)), ((4L, 7L), (2L, 4L), (4L, 4L))); history.Mark(4); Equal((history.Marked, history.Stretch(7)), (null, (7L, 7L)), "a second press takes the mark away"); history.Mark(4); history.Close(); Equal(history.Marked, null, "a mark of the solve before");
        // The name question is the one of a phase, and what is saved is the stretch that the host named.
        K2MacHost host = K2MacHolds(("cycle", 7, 4)); SolveMacros macros = K2MacOpen(host); const string args = """{"word":{"history":{"first":4,"last":7}}}"""; macros.Name(args, 12); K2MacFrames(macros, host); Equal(macros.Asked!.Text, "Save entries 4 to 7, 12 turns, as a macro");
        K2MacArgs(macros.Press(LibraryModel.SaveRow, macros.Asked.Argument("fresh")), "macro.save", """{"word":{"history":{"first":4,"last":7}},"name":"fresh","confirm":true}"""); K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("cycle")), null, "a save over a macro"); Equal(macros.Asked!.Text, "This makes version 8 of cycle. Save entries 4 to 7, 12 turns?");
        string agreed = macros.Asked.Argument("cycle"); K2MacFrames(macros, host); host.Now += SolveMacros.Deliberate; K2MacArgs(macros.Press(LibraryModel.SaveRow, agreed), "macro.save", """{"word":{"history":{"first":4,"last":7}},"name":"cycle","confirm":true}""");
        // The draft has no say in it, and a question about a phase agrees to no entry. The solve goes on: what the entries are is asked again.
        macros.Take(host.Writes(() => host.Draft["Core"].Add((null, 0, new[] { 9 })))); K2MacFrames(macros, host); Check(macros.Asked != null, "a change of the draft ends the question"); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "phase:Core:0:fresh"), SolveMacros.NotAsked, "a phase that nobody asked for"); K2MacNotSent(macros.Press(LibraryModel.SaveRow, "entries:4-9:0:fresh"), SolveMacros.NotAsked, "another stretch");
        macros.Take(host.Turn()); Equal((macros.Asked, macros.Refused), (null, SolveMacros.WentOn), "entries of the solve before a turn"); macros.Name("""{"word":{"history":{"first":4,"last":4}}}""", 1); Equal(macros.Asked!.Text, "Save entry 4, 1 turn, as a macro");
        string adapter = Repo("renderer/shell/project/ShellAdapters.History.cs"); Check(adapter.Contains("ShellAdapters.Macros.Name(", StringComparison.Ordinal), "the history does not ask for the name"); Check(Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs").Contains("LibraryModel.SaveRow", StringComparison.Ordinal), "an entry has no save");
    }

    // More than 200 blocks: the visible ones are drawn, the rest scrolls; by hand and by keys.
    private static void K2MwManyBlocksScroll()
    {
        K2MwSession at = K2MwCopy(Enumerable.Range(1, MacroBlocks.Most).ToArray()); Equal((at.Macros.Blocks.Blocks.Count, at.Macros.Blocks.Blocks[^1].Turn.Letter), (2000, 2000)); Equal(K2MwDo(at, "move:1999:0"), null); Equal(at.Word()[0], 2000);
        K2MacHost host = K2MacHolds(("long", 2, MacroBlocks.Most + 1), ("menu", 2, 3)); host.Library["menu"] = (2, 3, "menu", null); SolveMacros macros = K2MacOpen(host); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, "macro:2:long"), MacroBlocks.TooLong, "a macro too long to compare"); K2MacNotSent(macros.Press(MacroBlocks.CopyRow, "macro:2:menu"), MacroBlocks.NotHere, "turns of the other puzzle");
        string view = Repo(K2MwView); Check(view.Contains("VirtualRows.Range(", StringComparison.Ordinal) && view.Contains("VirtualRows.Into(", StringComparison.Ordinal), "every block is built, or a key leaves the view behind");
        foreach (string key in new[] { "Key.Left", "Key.Right", "Key.Up", "Key.Down", "Key.Delete", "Key.Space", "CtrlPressed", "_DropData(" }) Check(view.Contains(key, StringComparison.Ordinal), "the blocks have no " + key);
        foreach (string what in new[] { "out:", "mute:", "move:" }) Check(view.Contains("\"" + what, StringComparison.Ordinal) || view.Contains("$\"" + what, StringComparison.Ordinal), "no control for " + what);
        Check(view.Contains("macros.Change", StringComparison.Ordinal) == false, "the view changes a block beside the rows");
    }
}
