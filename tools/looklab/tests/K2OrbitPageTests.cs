using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 gap package 6: one orbit opened on the rail. Each "never" of its brief has its test here. K2OrbitHost answers as the layer
// does (roles.rs), and the last test plays back what the real host answered of three orbits after a few turns
// (renderer/bridge/editor/tests/orbit_answers.rs). Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2OrbitPageTests() => new (string, Action)[]
    {
        (nameof(K2OrbitNothingIsSentWithoutItsPress), K2OrbitNothingIsSentWithoutItsPress),
        (nameof(K2OrbitTheOrderIsTheNumber), K2OrbitTheOrderIsTheNumber),
        (nameof(K2OrbitALineOfBeforeNamesNothing), K2OrbitALineOfBeforeNamesNothing),
        (nameof(K2OrbitNotReadIsNotFinished), K2OrbitNotReadIsNotFinished),
        (nameof(K2OrbitTheCertifiedBuffersAreAFact), K2OrbitTheCertifiedBuffersAreAFact),
        (nameof(K2OrbitEachNumberHasItsWord), K2OrbitEachNumberHasItsWord),
        (nameof(K2OrbitTheSeedIsTextThatTheLayerReads), K2OrbitTheSeedIsTextThatTheLayerReads),
        (nameof(K2OrbitALongListIsOneControl), K2OrbitALongListIsOneControl),
        (nameof(K2OrbitAPickInAViewChoosesItsPlace), K2OrbitAPickInAViewChoosesItsPlace),
        (nameof(K2OrbitTheWindowKeepsToTheRules), K2OrbitTheWindowKeepsToTheRules),
        (nameof(K2OrbitTheRealHostsThreeOrbits), K2OrbitTheRealHostsThreeOrbits),
    };

    private static SeedTable? k2OrbitTable;
    private static SeedTable K2OrbitTable => k2OrbitTable ??= SeedTable.Load(Path.Combine(Root, "assets", "seed_atlas.json"));

    // The host, the layer behind it and the strip, as far as the page sees them.
    private sealed class K2OrbitHost : IRailHost
    {
        // The unfinished positions of the opened orbit and what sits there: a position's own piece is turned.
        public readonly SortedDictionary<int, int?> Away = new() { [115] = 77, [237] = 237, [431] = 512, [512] = 431, [600] = 115 };
        public int State, Workspace, Reads;
        public string Opening = "o1", Mode = "jumble_off";
        public bool Uncounted, Reversed;
        public string? Fails, Busy;
        public Action? OnPrepare, Meanwhile;
        public SolveOrbit Page = null!;
        public SolveStrip Strip = null!;
        public readonly List<string> Sent = new(), Said = new();

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        private JsonObject Reading => new() { ["state"] = State, ["workspace"] = Workspace };
        public CommandReceipt Receipt() => new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Moment = SolveMoment.Of(Opening, Revision.ToJsonString())! };
        // The window gives each receipt to both.
        public void Tell() { CommandReceipt receipt = Receipt(); Strip.Take(receipt); Page.Take(receipt); }
        public void Turn(Action? change = null) { change?.Invoke(); State++; Tell(); }
        public void Frames(int frames = 6) { for (int i = 0; i < frames; i++) Page.Step(seen: true, waits: false); }
        public OrbitLine Line(int position) => Page.Lines!.Single(line => line.Position == position);

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) => Said.Add(row + ": " + why);

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!, value = new JsonObject(); JsonNode? refused = null;
            if ((string)asked["read"]! == "solve.roles") value = JsonNode.Parse("""{"orbit":33,"target":null,"buffers":{"a":null,"b":null}}""")!;
            else
            {
                Reads++; Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
                if (Fails != null) return request.Failed(Fails);
                int limit = (int)asked["limit"]!, after = (int?)asked["after"] ?? -1; Check(limit is >= 1 and <= 1000, "the host refuses this limit");
                if (asked["after"] != null && !JsonNode.DeepEquals(asked["at"], Reading)) refused = new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "the reading is of another revision" };
                KeyValuePair<int, int?>[] page = Away.Where(one => one.Key > after).Take(limit).ToArray(); bool more = page.Length > 0 && Away.Keys.Last() > page[^1].Key; if (Reversed) Array.Reverse(page);
                value = new JsonObject { ["positions"] = new JsonArray(page.Select(one => (JsonNode)new JsonObject { ["position"] = one.Key, ["occupant"] = one.Value, ["issue"] = one.Value == one.Key ? "turned" : "moved" }).ToArray()), ["left"] = Uncounted ? null : Away.Count, ["next"] = more ? page[^1].Key : null };
            }
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = asked["read"]!.DeepClone(), ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = Reading, ["refused"] = refused, ["value"] = refused == null ? value : null }.ToJsonString(), present);
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Check(!confirms, "the page confirms something by itself"); Sent.Add(row + " " + args); Workspace++; Tell();
            return new SentCall(SentState.Ended) { Receipt = Receipt() };
        }
    }

    private static K2OrbitHost K2OrbitOpen(Action<K2OrbitHost>? change = null, int orbit = 33, int limit = 2)
    {
        var host = new K2OrbitHost(); change?.Invoke(host); host.Strip = new SolveStrip(host, _ => 33); host.Page = new SolveOrbit(K2OrbitTable, host, host.Strip.Name, limit); host.Tell(); host.Page.Open(orbit); host.Frames();
        return host;
    }

    // Never 1: a phase, a macro, a Target or a buffer without the press for exactly that; a seed that can be used from here.
    private static void K2OrbitNothingIsSentWithoutItsPress()
    {
        K2OrbitHost host = K2OrbitOpen(); for (int orbit = 0; orbit < 35; orbit++) { host.Page.Open(orbit); host.Frames(); Equal(host.Page.Seeds.Count, 1); }
        host.Page.Open(33); host.Frames(200); host.Page.Choose(host.Line(431)); host.Frames(200); host.Page.Pick(new(600, 115)); host.Turn(); host.Frames(200); Equal((host.Sent.Count, host.Said.Count), (0, 0), "something is sent without a press");
        // One press, one row, for the position that is chosen: the wanted piece has its number.
        host.Page.Choose(host.Line(431)); host.Page.Target(); Sequence(host.Sent, new[] { """target.current.set {"piece":431,"destination":431}""" }); host.Page.Buffer("A"); host.Page.Buffer("B"); Sequence(host.Sent.Skip(1), new[] { """buffer.assign {"role":"A","position":431}""", """buffer.assign {"role":"B","position":431}""" });
        host.Page.Certified("A"); host.Page.Certified("B"); Sequence(host.Sent.Skip(3), new[] { """buffer.assign {"role":"A","position":2712}""", """buffer.assign {"role":"B","position":175618}""" }); Equal(host.Said.Count, 0, string.Join("; ", host.Said));
        // The page knows two rows, and each press of it is a button's. What is copied goes to the clipboard and nowhere else.
        string model = Read("app/Chrome/Model/OrbitPage.cs"), view = Read("app/Chrome/Ui/OrbitPage.cs"), own = Repo(K2P4Shell + "ShellAdapters.Rail.cs");
        Check(!Regex.IsMatch(model + view, "macro\\.|operation\\.|setup\\.|solving/|host\\.Send"), "the page reaches for a phase or the library"); Check(!Regex.IsMatch(view, @"""[^""\n]*\b([Uu]se|[Aa]dd|[Ss]ave|[Ii]nsert|[Pp]aste|[Tt]ry|[Nn]ext)\b"), "a seed can be used from here");
        Equal(Regex.Matches(view, @"\bpage\.(Target|Buffer|Certified)\b").Count, 3); Equal(Regex.Matches(view, "copy\\(").Count, 1); Check(view.Contains("take.Pressed += () => copy(seed.Text);", StringComparison.Ordinal), "the text is copied without a press"); Equal(Regex.Matches(own, "ClipboardSet").Count, 1);
        K2P4InOrder(own, "a role", "new SolveOrbit(table, this, ShellAdapters.Strip.Name)"); Check(!Regex.IsMatch(own, @"_page\??\.(Buffer|Certified)|page\.(Target|Buffer|Certified)\("), "the window names a role by itself"); Equal(Regex.Matches(own, @"\.Target\(\)").Count, 1);
    }

    // Never 2: another order than the number's, a mark on a line, or a line that looks chosen.
    private static void K2OrbitTheOrderIsTheNumber()
    {
        K2OrbitHost host = K2OrbitOpen(); Sequence(host.Page.Lines!.Select(line => line.Position), new[] { 115, 237, 431, 512, 600 }); Equal(host.Page.Chosen, null, "a line is chosen already"); host.Turn(); host.Frames(); Equal(host.Page.Chosen, null, "a line is chosen after a turn");
        Sequence(host.Page.Lines!.Select(line => line.Text), new[] { "115 · holds 77", "237 · turned", "431 · holds 512", "512 · holds 431", "600 · holds 115" });
        // The host's order is the number's, and an answer in another one is none.
        host = K2OrbitOpen(one => one.Reversed = true); Equal((host.Page.Lines, host.Page.Count), ((IReadOnlyList<OrbitLine>?)null, SessionFeed.Unreadable));
        foreach (string file in new[] { "app/Chrome/Model/OrbitPage.cs", "app/Chrome/Ui/OrbitPage.cs" })
            Check(!Regex.IsMatch(Read(file), @"OrderBy|\.Order\(|\.Sort\(|MinBy|MaxBy|\.Reverse\(|""[^""\n]*\b([Bb]est|[Ff]irst|[Ee]asy|[Ss]hortest|[Rr]ecommend|[Ss]uggest)"), file + " ranks or chooses");
        string view = Read("app/Chrome/Ui/OrbitPage.cs"); Equal(Regex.Matches(view, @"\.Turned|\.Piece\b").Count, 1, "a line is drawn by more than its text"); Check(view.Contains("bool own = page.Chosen?.Position == rows[i].Position;", StringComparison.Ordinal), "another line looks chosen");
    }

    // Never 3: a line of an older revision that names a Target. After a turn the list is read again, and an overtaken press is
    // dropped with a word.
    private static void K2OrbitALineOfBeforeNamesNothing()
    {
        string moved = SolveStrip.TargetRow + ": " + SolveRail.Moved;
        foreach (Action<K2OrbitHost> change in new Action<K2OrbitHost>[] { host => host.Turn(), host => host.Turn(() => host.Away.Remove(431)), host => { host.Opening = "o2"; host.Tell(); }, host => { host.Mode = "jumble_on"; host.Tell(); } })
        {
            K2OrbitHost host = K2OrbitOpen(); OrbitLine line = host.Line(431); host.Page.Choose(line); change(host); Equal(host.Page.Chosen, null, "the choice stands over a turn");
            host.Page.Target(); Equal((host.Sent.Count, host.Said.Single()), (0, moved)); host.Page.Choose(line); Equal((host.Page.Chosen, host.Said.Count), ((OrbitPlace?)null, 2), "a line of before is chosen");
        }
        // The turn comes under the press: the keys on their way go first.
        K2OrbitHost late = K2OrbitOpen(); late.Page.Choose(late.Line(431)); late.OnPrepare = () => late.Turn(); late.Page.Target(); Equal((late.Sent.Count, late.Said.Single()), (0, moved));
        late = K2OrbitOpen(); late.Page.Choose(late.Line(431)); late.OnPrepare = () => { late.Opening = "o2"; late.Tell(); }; late.Page.Buffer("A"); Equal((late.Sent.Count, late.Said.Single()), (0, "buffer.assign: " + SessionRows.OtherSession)); late.Frames(); late.OnPrepare = () => late.Page.Open(7); late.Page.Certified("A"); Equal(late.Sent.Count, 0, "a buffer of the orbit that was open before");
        // The list is read again, the one of before says so meanwhile, and a line that is gone or holds another piece is none.
        late = K2OrbitOpen(); OrbitLine gone = late.Line(431), other = late.Line(600); late.Turn(() => { late.Away.Remove(431); late.Away[600] = 512; }); Check(late.Page.Earlier && late.Page.Count.EndsWith(SolveRail.EarlierState, StringComparison.Ordinal), late.Page.Count); late.Frames(); Check(!late.Page.Earlier && late.Page.Lines!.Count == 4, late.Page.Count);
        late.Page.Choose(gone); late.Page.Choose(other); Equal((late.Page.Chosen, late.Said.Count), ((OrbitPlace?)null, 2)); late.Page.Choose(late.Line(600)); Equal(late.Page.Chosen, new OrbitPlace(600, 512)); late.Busy = "a turn has no answer yet"; late.Page.Target(); Equal((late.Sent.Count, late.Said[^1]), (0, "target.current.set: a turn has no answer yet"));
        // What moves no piece leaves the choice and the list: a buffer may be named after the Target.
        late.Busy = null; int reads = late.Reads; late.Page.Target(); late.Frames(); late.Page.Buffer("A"); late.Frames(); Equal((late.Sent.Count, late.Reads, late.Page.Chosen?.Position), (2, reads, (int?)600));
        // A second press takes the choice back.
        late.Page.Choose(late.Line(600)); Equal(late.Page.Chosen, null);
    }

    // Never 4: a page that is empty, on its way or not read, as a finished orbit.
    private static void K2OrbitNotReadIsNotFinished()
    {
        static (IReadOnlyList<OrbitLine>?, string, string) Says(K2OrbitHost host) => (host.Page.Lines, host.Page.Count, host.Page.Kinds);
        // Three pages: until the last one is in there is no number at all.
        var host = new K2OrbitHost(); host.Strip = new SolveStrip(host, _ => 33); host.Page = new SolveOrbit(K2OrbitTable, host, host.Strip.Name, 2); host.Page.Open(33); Equal(Says(host), (null, SessionRows.NoSession, "")); host.Tell();
        for (int page = 0; page < 3; page++) { Equal(Says(host), (null, SolveRail.NotRead, ""), "a part of the list passes for the whole"); host.Frames(1); }
        Equal((host.Page.Count, host.Page.Kinds, host.Reads), ("5 of 2,400 positions unfinished", "4 other piece · 1 turned", 3));
        // A change under way: the pages begin again, for the host goes on with none.
        host.Turn(); host.Frames(1); host.Workspace++; host.Tell(); host.Frames(3); Equal((host.Page.Earlier, host.Page.Lines!.Count, host.Reads), (false, 5, 7)); host.Turn(); host.Meanwhile = () => host.Turn(); host.Frames(1); Check(host.Page.Earlier, "an answer that was overtaken is shown"); host.Frames(3); Check(!host.Page.Earlier, "it is not read again");
        // Not read, not known, and a list that is shorter than the host's own count.
        host = K2OrbitOpen(one => one.Fails = "the disk is gone"); Equal(Says(host), (null, "the disk is gone", "")); int reads = host.Reads; host.Frames(100); Equal(host.Reads, reads, "a reading that failed is asked for in each frame"); host.Fails = null; host.Workspace++; host.Tell(); host.Frames(); Equal(host.Page.Lines!.Count, 5);
        host = K2OrbitOpen(one => { one.Uncounted = true; one.Away.Clear(); }); Equal(host.Page.Count, SolveRail.NotKnown, "an empty page passes for a finished orbit"); Equal(host.Page.Kinds, "");
        SolveRequest<OrbitPart> request = SolveOrbitRequests.Unfinished(33, 5, null);
        host = K2OrbitOpen(one => one.Mode = "jumble_on"); Equal(Says(host), (null, SolveRail.JumbleOff, "")); Equal(host.Reads, 0); host.Mode = "jumble_off"; host.Tell(); host.Frames(); Equal(host.Page.Lines!.Count, 5, "it stays off");
        // The host counts none left: the number says it, and no word does (ADR-D01.67). The rail says "finished" from the exact facts.
        host = K2OrbitOpen(one => one.Away.Clear()); Equal((host.Page.Count, host.Page.Kinds), ("0 of 2,400 positions unfinished", "")); Check(!Regex.IsMatch(Read("app/Chrome/Model/OrbitPage.cs") + Read("app/Chrome/Ui/OrbitPage.cs"), @"""[^""\n]*\b([Ff]inished|[Dd]one|[Ss]olved|[Cc]omplete)\b"), "the page says that an orbit is finished");
        // Contradictions are no list: a turned position with another piece, one that stands twice, a cursor that is none, and another count.
        foreach ((string rows, string rest) in new[]
        {
            ("""{"position":1,"occupant":2,"issue":"turned"}""", "\"left\":1,\"next\":null"), ("""{"position":1,"occupant":1,"issue":"moved"}""", "\"left\":1,\"next\":null"), ("""{"position":1,"occupant":2,"issue":"off_lattice"}""", "\"left\":1,\"next\":null"),
            ("""{"position":1,"occupant":2,"issue":"moved"},{"position":1,"occupant":2,"issue":"moved"}""", "\"left\":2,\"next\":null"), ("""{"position":1,"occupant":2,"issue":"moved"}""", "\"left\":2,\"next\":7"), ("", "\"left\":2,\"next\":7"),
        })
        {
            bool read = true; try { using var document = JsonDocument.Parse($"{{\"reading\":{{}},\"value\":{{\"positions\":[{rows}],{rest}}}}}"); request.Value(document.RootElement); } catch (Exception) { read = false; }
            Check(!read, "a page that contradicts itself is read: " + rows + rest);
        }
        var lying = new K2OrbitHost(); lying.Strip = new SolveStrip(lying, _ => 33); lying.Page = new SolveOrbit(K2OrbitTable, lying, lying.Strip.Name, 2); lying.Tell(); lying.Page.Open(33); lying.Frames(2); lying.Away[700] = 1; lying.Away.Remove(115); lying.Away.Remove(237); lying.Frames(1); lying.Frames(3); Equal((lying.Page.Lines, lying.Page.Count), ((IReadOnlyList<OrbitLine>?)null, SessionFeed.Unreadable), "a list of another length than the host's count is shown");
    }

    // Never 5: the certified buffers as the only ones allowed, or as the solver's own choice.
    private static void K2OrbitTheCertifiedBuffersAreAFact()
    {
        K2OrbitHost host = K2OrbitOpen(); host.Page.Choose(host.Line(237)); host.Page.Buffer("A"); Equal(host.Sent.Single(), """buffer.assign {"role":"A","position":237}""", "another buffer than the certified one is held back");
        // The words say what they are, each has its own press, and none is lit, pressed or filled in.
        string view = Read("app/Chrome/Ui/OrbitPage.cs"); Check(view.Contains("\"Ways are listed for these two\"", StringComparison.Ordinal), "they stand without their reason"); Check(!Regex.IsMatch(view, @"""[^""\n]*\b([Mm]ust|[Oo]nly|[Aa]llowed|[Vv]alid|[Yy]our)\b|ButtonPressed|ToggleMode"), "they look like a rule or a choice");
        Check(view.Contains("$\"Buffer {role}: {PlaceNames.Place(at)}\"", StringComparison.Ordinal) && view.Contains("page.Certified(role), false)", StringComparison.Ordinal), "they have no press of their own");
        // They hold in every state, and the strip alone shows which buffers the solver has.
        host.Turn(); host.Page.Certified("B"); Equal(host.Sent.Count, 2); Check(!Regex.IsMatch(Read("app/Chrome/Model/OrbitPage.cs"), "solve\\.roles|StripRoles"), "the page shows the solver's buffers a second time");
        foreach (OrbitSeed seed in Enumerable.Range(0, 35).SelectMany(K2OrbitTable.Of)) Check(seed.A != seed.B, OrbitAtlas.Name(seed.Orbit) + " has one buffer");
    }

    // Never 6: a fact of the sample, or a number with another one's word.
    private static void K2OrbitEachNumberHasItsWord()
    {
        JsonNode[] table = JsonNode.Parse(Repo("assets/seed_atlas.json"))!.AsArray().Select(one => one!).ToArray(); Equal(table.Length, 35);
        foreach (JsonNode entry in table)
        {
            int orbit = (int)entry["orbit"]!; OrbitSeed seed = K2OrbitTable.Of(orbit).Single(); Equal((seed.Pieces, seed.Orientations, seed.Word.Count, seed.Formula), ((int)entry["pieces"]!, (int)entry["orientation_order"]!, (int)entry["seed_length"]!, (string)entry["formula"]!)); Equal(seed.Pieces, Atlas.Orbits[orbit].Pieces);
            Sequence(seed.Moves, entry["signature"]!.AsObject().Select(one => int.Parse(one.Key)).Where(one => one != orbit).Order(), "the orbits that the seed moves"); Sequence(new[] { seed.A, seed.B }, entry["buffers"]!.AsArray().Select(one => (int)one!));
        }
        OrbitSeed odd = K2OrbitTable.Of(33).Single(); Equal((odd.Pieces, odd.Orientations, odd.Word.Count, odd.Moves.Count), (2400, 1, 46, 0)); Equal((SolveOrbit.Counted(1, "orientation"), SolveOrbit.Counted(2400, "piece"), SolveOrbit.Counted(46, "letter")), ("1 orientation", "2,400 pieces", "46 letters"));
        // Three numbers with three words, and none is called a turn.
        string view = Read("app/Chrome/Ui/OrbitPage.cs"), model = Read("app/Chrome/Model/OrbitPage.cs"); foreach (string one in new[] { "Counted(fact.Pieces, \"piece\")", "Counted(fact.Orientations, \"orientation\")", "Counted(seed.Word.Count, \"letter\")" }) Check(view.Contains(one, StringComparison.Ordinal), one);
        Check(!Regex.IsMatch(view + model, "\"turns?\"|\" turns?\\b"), "a number of letters is called turns"); Check(!Regex.IsMatch(view + model, "SolvingDemo|SolvingState|SolvingDemo\\.Mark|Demo\\b"), "the page has a fact of the sample"); Check(!Regex.IsMatch(view, "\"[^\"\\n]*\\bO\\d\\d\\b"), "an orbit stands there as an example");
    }

    // The reference: both words in the form that the layer reads, every seed of the orbit once.
    private static void K2OrbitTheSeedIsTextThatTheLayerReads()
    {
        // As typed_word reads it (solving.rs): the body between the brackets, split at the commas, each part trimmed.
        static int[] Typed(string word) { Check(word.Trim().StartsWith("word[", StringComparison.Ordinal) && word.Trim().EndsWith(']'), word); return word.Trim()[5..^1].Split(',').Select(letter => int.Parse(letter.Trim(), System.Globalization.CultureInfo.InvariantCulture)).ToArray(); }
        string layer = Repo("rust/c600-command/src/layer/solving.rs"); K2P4InOrder(layer, "the typed word", ".strip_prefix(\"word\")", ".strip_prefix('[')", "body.split(',').map(|s| s.trim().parse::<i32>()");
        foreach (int orbit in Enumerable.Range(0, 35)) foreach (OrbitSeed seed in K2OrbitTable.Of(orbit))
        {
            Match text = Regex.Match(seed.Text, @"\ASeed, ([\d,]+) letters?\n(word\[[^\]]*\])\nRelocation, (\d+) letters?\n(word\[[^\]]*\])\n\z"); Check(text.Success, OrbitAtlas.Name(orbit) + " has another text"); Sequence(Typed(text.Groups[2].Value), seed.Word); Sequence(Typed(text.Groups[4].Value), seed.Relocation);
            Equal(text.Groups[1].Value.Replace(",", "", StringComparison.Ordinal), seed.Word.Count.ToString()); Check(seed.Text.Split('\n').All(line => line.Length <= 110), "a line of the text is as long as the word");
        }
        // It is headed as what it is, and can be read and copied, not edited.
        string view = Read("app/Chrome/Ui/OrbitPage.cs"); Check(view.Contains("ChromeWidgets.Text(\"Reference\"", StringComparison.Ordinal) && view.Contains("Text = seed.Text, Editable = false", StringComparison.Ordinal), "the text is not a reference"); K2P4InOrder(view, "every seed", "foreach (OrbitSeed seed in page.Seeds)", "\"Reference\"", "Tool(\"Copy\"", "ReferenceName");
    }

    // Never 7: a control for each of 7,200 lines, or a frame that waits for them.
    private static void K2OrbitALongListIsOneControl()
    {
        K2OrbitHost host = K2OrbitOpen(one => { one.Away.Clear(); for (int i = 0; i < 7200; i++) one.Away[10000 + i] = i % 3 == 0 ? 10000 + i : 9000 + i; }, 5, SolveOrbit.PageSize); Equal(host.Page.Lines, null, "the list is whole after six frames"); Equal(host.Reads, 6, "more than one page a frame");
        host.Frames(9); Equal((host.Page.Lines!.Count, host.Reads, host.Page.Kinds), (7200, 15, "4,800 other piece · 2,400 turned")); host.Frames(500); Equal(host.Reads, 15, "it is read in each frame"); host.Turn(); host.Page.Step(false, false); host.Page.Step(true, true); Equal(host.Reads, 15, "it reads out of sight, or while a turn moves");
        // Only the rows in sight are drawn, wherever the list is scrolled, and by one control.
        foreach (double offset in new[] { 0.0, 24 * 3600, 24 * 7194 }) { (int first, int count) = VirtualRows.Range(7200, 24, offset, 24 * 6); Check(count <= 11 && first >= 0 && first + count <= 7200, $"{count} rows are drawn"); }
        string view = Read("app/Chrome/Ui/OrbitPage.cs"); Equal(Regex.Matches(view, "new OrbitLines\\(").Count, 1); K2P4InOrder(view, "the drawing", "public override void _Draw()", "VirtualRows.Range(rows.Count, high, scroll.ScrollVertical, scroll.Size.Y)", "for (int i = first; i < first + count; i++)"); Check(!Regex.IsMatch(view, @"foreach \([^)]* in (page\.Lines|Rows|rows)"), "each line has something of its own");
        // The other pages of a frame: the whole table of the seeds, read once at the first opening.
        var clock = Stopwatch.StartNew(); SeedTable table = SeedTable.Load(Path.Combine(Root, "assets", "seed_atlas.json")); long atlas = clock.ElapsedMilliseconds; table.Of(34); long seeds = clock.ElapsedMilliseconds; _ = table.Of(34)[0].Text; Console.WriteLine($"  the atlas took {atlas} ms, the seeds {seeds - atlas} ms, the longest text {clock.ElapsedMilliseconds - seeds} ms");
    }

    // A sticker that is picked in a view chooses its place, for the presses that a line has. With Jumble on, and with no orbit open, none.
    private static void K2OrbitAPickInAViewChoosesItsPlace()
    {
        K2OrbitHost host = K2OrbitOpen(); host.Page.Pick(new(90, 90)); Equal(host.Page.Chosen, new OrbitPlace(90, 90), "a finished place cannot be chosen"); host.Page.Buffer("B"); Equal(host.Sent.Single(), """buffer.assign {"role":"B","position":90}"""); host.Page.Pick(null); Equal(host.Page.Chosen, null);
        host.Page.Pick(new(90, 90)); host.Page.Open(7); Equal(host.Page.Chosen, null, "the choice goes into another orbit"); host.Page.Open(null); host.Page.Pick(new(90, 90)); Equal(host.Page.Chosen, null, "a place is chosen on no page"); host = K2OrbitOpen(one => one.Mode = "jumble_on"); host.Page.Pick(new(90, 90)); Equal(host.Page.Chosen, null);
        Equal(OrbitPlace.Words(90, null), "90 · holds not known"); StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); foreach (int position in new[] { 115, 2712, 175618 }) foreach (int slot in places.Slots(position)) Equal(places.Position(slot), (int?)position); Equal((places.Position(-1), places.Position(259800)), ((int?)null, (int?)null));
        // The pick must be of the picture that the head has, and of a place in the opened orbit.
        string own = Repo(K2P4Shell + "ShellAdapters.Rail.cs"); K2P4InOrder(own, "a pick", "if (!waits) Follow(page, orbit);", "var heard = (D02.ShellPick.Selection, D02.ShellPick.Clicks);", "if (heard == _picked", "heard.Selection?.Revision > (ulong)D02.ShellJumble.Feed.State.Revision) return;", "_picked = heard;", "now.Revision == (ulong)D02.ShellJumble.Feed.State.Revision", "places.Position((int)slot) is { } at", "places.Orbit(at) == orbit");
        // A click on what is selected already chooses it again, after a press on a line; and out of sight nothing is chosen for the key.
        K2P4InOrder(Repo(K2P4Shell + "D02/ShellPick.cs"), "a click", "if (take?.Invoke(picked) != true)", "Clicks++;", "if (Selection != picked)");
        Check(own.Contains("public OrbitPlace? Chosen => _rail?.IsVisibleInTree() == true ? _page?.Chosen : null;", StringComparison.Ordinal), "a place out of sight is named by the key");
    }

    // The window's side, which needs Godot, by its source.
    private static void K2OrbitTheWindowKeepsToTheRules()
    {
        string own = Repo(K2P4Shell + "ShellAdapters.Rail.cs"), strip = Repo(K2P4Shell + "ShellAdapters.Strip.cs"), jumble = Repo(K2P4Shell + "D02/ShellJumble.cs"), rail = Read("app/Chrome/Ui/OrbitRail.cs"), view = Read("app/Chrome/Ui/OrbitPage.cs");
        // One reading of the table, for the rail, the log tab and the page.
        Check(own.Contains("SeedTable.Load(", StringComparison.Ordinal) && jumble.Contains("SeedTable.Load(path).Atlas", StringComparison.Ordinal) && !Regex.IsMatch(own + jumble, "OrbitAtlas\\.Parse"), "the table has a second reader");
        // The page stays while its cell is open, goes over with a switch, and closes with the cell.
        K2P4InOrder(rail, "the opened cell", "cell => cell.Working) is { } works) Expanded = works.Orbit;", "Opened?.Invoke(open)", "if (next != expansion)"); Check(own.Contains("if (_rail?.Expanded is null) page.Open(null);", StringComparison.Ordinal), "a closed page is read"); Check(own.Contains("page.Step(_rail?.IsVisibleInTree() == true, waits || first);", StringComparison.Ordinal), "it reads out of sight, or beside the rail's own numbers");
        // The key of the Target is the page's only while a position is chosen from its list; a piece clicked in a view goes home itself.
        Check(own.Contains("command == SolveStrip.TargetRow && argument == null && Listed", StringComparison.Ordinal), "the page takes the Target's row"); K2P4InOrder(own, "the key", "public void Execute(", "if (command == SolveStrip.TargetRow) _page?.Target();");
        // Every press of the window goes by the strip, and its mark stands with the strip's in both views.
        Check(!own.Contains("SolveStrip.BufferRow", StringComparison.Ordinal) && strip.Contains("=> _model?.Name(row, args, stands);", StringComparison.Ordinal), "a second way to the session"); Check(strip.Contains("[.. named, (SolveOrbit.Mark, chosen.Position)]", StringComparison.Ordinal), "the chosen position has no mark in the views");
        Check(!Regex.IsMatch(view, "OwnedButton|_Input\\(|_UnhandledInput|MouseButton\\.Wheel"), "the page takes the wheel, or keys that go elsewhere");
        // The keyboard is its own after a press on it, and when it opens while no view was chosen and no text or overlay has the keys.
        Equal(Regex.Matches(view, "GrabFocus").Count, 2, "the page takes the keyboard in a third way");
        K2P4InOrder(view, "the page takes the keyboard", "if (IsVisibleInTree() && frame.Choice.Chosen == null && frame.OpenOverlay == null && GetViewport().GuiGetFocusOwner() is not (LineEdit or TextEdit)) lines.GrabFocus();", "MouseButton.Left }) lines.GrabFocus();");
        // The list may claim these keys while it has the keyboard, and not one more; the rest stays the window's.
        Sequence(SolveOrbit.Keys, new[] { "Up", "Down", "Left", "Right", "Home", "End", "Enter", "Kp Enter" }, "the list claims other keys: " + string.Join(", ", SolveOrbit.Keys)); Check(!view.Contains("IOwnKeys", StringComparison.Ordinal) && view.Split("IKeepsKeys").Length == 2, "the page claims every key");
        foreach (string row in new[] { SolveStrip.TargetRow, SolveStrip.BufferRow }) { Check(K2KeysRegistry().Commands.ContainsKey(row), row + " is no row, so a refusal has no name"); Check(!(own + view).Contains("\"" + row + "\"", StringComparison.Ordinal), row + " is written twice"); }
        string tip = K2RailOpen().Rail.Tip(33, false)!; Check(tip.EndsWith("you work here · press: what is left", StringComparison.Ordinal), tip); Check(!K2RailOpen().Rail.Tip(2, false)!.Contains("what is left", StringComparison.Ordinal), "another cell opens");
    }

    // What the real host answered of O00, O33 and O34 after six turns, page by page, against its own exact counts.
    private sealed class K2OrbitTape(JsonNode[] pages) : IRailHost
    {
        public int At;
        public string? Prepare() => null;
        public SentCall Send(string row, string args, bool confirms) => throw new InvalidOperationException("a reading sends " + row);
        public void Say(string row, string why) => throw new InvalidOperationException(why);
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode page = pages[At++]; Check(JsonNode.DeepEquals(JsonNode.Parse(request.Json), page["request"]), $"the page asks {request.Json}, and the host was asked {page["request"]!.ToJsonString()}");
            SolveAnswer<T> answer = request.Read(page.ToJsonString(), present); Check(answer is SolveTold<T>, (answer as SolveUntold<T>)?.Reason.Why ?? ""); return answer;
        }
    }

    private static void K2OrbitTheRealHostsThreeOrbits()
    {
        JsonNode[] orbits = JsonNode.Parse(Read("tests/host_orbit_answers.json"))!.AsArray().Select(one => one!).ToArray(); Sequence(orbits.Select(one => (int)one["orbit"]!), new[] { 0, 33, 34 }); int turned = 0;
        foreach (JsonNode one in orbits)
        {
            int orbit = (int)one["orbit"]!; JsonNode count = one["count"]!; JsonNode[] pages = one["pages"]!.AsArray().Select(page => page!).ToArray(); var tape = new K2OrbitTape(pages); var page = new SolveOrbit(K2OrbitTable, tape, (_, _, _) => throw new InvalidOperationException("a role is named"), 6);
            page.Take(new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Moment = SolveMoment.Of("o1", pages[0]["revision"]!.ToJsonString())! }); page.Open(orbit); for (int i = 0; i < pages.Length; i++) { Equal(page.Lines, null); page.Step(true, false); }
            int left = (int)count["pieces"]! - (int)count["home"]!; Check(left > 6, OrbitAtlas.Name(orbit) + " has one page"); Equal((tape.At, page.Left, page.Lines!.Count), (pages.Length, (int?)left, left)); turned += (int)count["turned"]!;
            Equal((page.Count, page.Kinds), ($"{left:N0} of {(int)count["pieces"]!:N0} positions unfinished", $"{(int)count["moved"]!:N0} other piece · {(int)count["turned"]!:N0} turned")); Sequence(page.Lines.Select(line => line.Position), page.Lines.Select(line => line.Position).Order().Distinct());
            // The buffers that the window's table has are the host's certified ones, and the host's model has the same places.
            OrbitSeed seed = page.Seeds.Single(); Sequence(new[] { seed.A, seed.B }, one["certified"]!.AsArray().Take(2).Select(at => (int)at!)); StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); Check(page.Lines.All(line => places.Orbit(line.Position) == orbit && places.Orbit(line.Piece!.Value) == orbit), "a line is of another orbit");
        }
        Check(turned > 0, "no position of the recording is turned, so that word is not proven");
    }
}
