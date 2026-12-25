using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// The acceptance run of 8 December 2026 (A1, A2, A4, A6): the palette's search, its argument forms and argument entry,
// and the A and B keys' step, on the lab's registry and the sample demo. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03RunFixTests() => new (string, Action)[]
    {
        ("D03RunFixSearchMatchesWordStarts", D03RunFixSearchMatchesWordStarts),
        ("D03RunFixArgumentReaderReadsTheKinds", D03RunFixArgumentReaderReadsTheKinds),
        ("D03RunFixFilterEndingInAnArgumentNamesTheRow", D03RunFixFilterEndingInAnArgumentNamesTheRow),
        ("D03RunFixRowWithoutItsArgumentNeverRuns", D03RunFixRowWithoutItsArgumentNeverRuns),
        ("D03RunFixBufferStepsPassTheOtherRoles", D03RunFixBufferStepsPassTheOtherRoles),
        ("D03RunFixLocateWithoutAnObjectIsAsked", D03RunFixLocateWithoutAnObjectIsAsked),
    };

    // The lab's registry and key map; with forms, the sample's argument forms as Look Lab and the shell's sample mode give them.
    private static PaletteModel D03RunFixPalette(bool forms)
    {
        CommandRegistry registry = LabRegistry();
        var model = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (command, argument) => null);
        if (forms) model.Forms = SampleArguments.Form;
        return model;
    }

    // A6: a query's words match the starts of the words of a row's label and aliases, and the id only in id form; a whole
    // label or id lists its row alone; the match only filters, and the rows keep the list's own order.
    private static void D03RunFixSearchMatchesWordStarts()
    {
        PaletteModel model = D03RunFixPalette(false);
        string[] Ids(string query) => model.Rows(query).Select(r => r.Id).ToArray();
        string[] target = Ids("target");
        Check(target.Contains("target.current.set|") && target.Contains("target.frame.set|"), "\"target\" does not find the Set Target rows: " + string.Join(", ", target));
        Check(!target.Contains("target.next.set|"), "\"target\" found Set Next by its id");
        Equal(model.Rows("arget").Count, 0, "a part of a word matched");
        Sequence(Ids("current.set"), new[] { "target.current.set|", "target.current.set|next" }, "a query in id form does not find its row and the E key's by the id");
        Sequence(Ids("Set Target"), new[] { "target.current.set|" }, "\"Set Target\" is not Set Target's row alone");
        Sequence(Ids("buffer.assign"), new[] { "buffer.assign|" }, "\"buffer.assign\" is not its row without an argument alone");
        // Each word takes a word of its own: "buffer b" is Assign Buffer A or B and the B key's row, not the A key's.
        string[] buffer = Ids("buffer b");
        Check(buffer.Contains("buffer.assign|") && buffer.Contains("buffer.assign|B:next") && !buffer.Contains("buffer.assign|A:next"), "\"buffer b\" lists " + string.Join(", ", buffer));
        string[] every = Ids("");
        Sequence(target, every.Where(id => target.Contains(id)), "the match ranked the rows");
        Check(model.Rows("wanted").Any(r => r.Command == "target.current.set") && model.Rows("bookmark").Any(r => r.Command == "target.next.set"), "the shipped words no longer find their rows");
    }

    // A1 (b): the reader of one argument word, by the table's kinds.
    private static void D03RunFixArgumentReaderReadsTheKinds()
    {
        Equal(ArgumentReader.Read("PositionId", "P0412"), "p0412", "a position");
        Equal(ArgumentReader.Read("PositionId", "pc0412"), null, "a piece read as a position");
        Equal(ArgumentReader.Read("PositionId", "p"), null, "a prefix alone");
        Equal(ArgumentReader.Read("PieceId", "PC1372"), "pc1372", "a piece");
        Equal(ArgumentReader.Read("CanonicalObjectRef", "pc1372"), "pc1372", "an object that is a piece");
        Equal(ArgumentReader.Read("CanonicalObjectRef", "p0669"), "p0669", "an object that is a position");
        Equal(ArgumentReader.Read("OrbitId", "o12"), "O12", "an orbit");
        Equal(ArgumentReader.Read("OrbitId", "orbit"), null, "a word read as an orbit");
        Equal(ArgumentReader.Read("A|B", "b"), "B", "a role");
        Equal(ArgumentReader.Read("A|B", "C"), null, "a role not listed");
        Equal(ArgumentReader.Read("MacroRevisionRef|WordRef", "A"), null, "a union of references read as a choice");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "c92"), "C92", "a cap cell name");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "91"), null, "a bare cap number");
        Equal(ArgumentReader.Read(ArgumentReader.CapNumber, "C9a"), null, "a cap with a trailing letter");
        Equal(ArgumentReader.Read("Text", "anything"), null, "free text");
    }

    // A1 (b), A2: a filter whose last words read as a row's argument and whose other words find the row lists that row
    // with the argument, as "<row id> <argument>" does; a host with no forms keeps the search as it was.
    private static void D03RunFixFilterEndingInAnArgumentNamesTheRow()
    {
        PaletteModel model = D03RunFixPalette(true), plain = D03RunFixPalette(false);
        foreach ((string filter, string command, string argument) in new[]
        {
            ("Set Target p3415", "target.current.set", "p3415"), ("set target P0412", "target.current.set", "p0412"),
            ("assign buffer B p3599", "buffer.assign", "B:p3599"), ("assign B p3599", "buffer.assign", "B:p3599"),
            ("locate pc1372", ObjectRows.LocateRow, "pc1372"), ("orbit O14", "orbit.switch", "O14"),
        })
        {
            IReadOnlyList<PaletteRow> found = model.Find(filter);
            Check(found.Count == 1 && found[0].Command == command && found[0].Argument == argument,
                $"\"{filter}\" does not list {command} with {argument}: " + string.Join(", ", found.Select(r => r.Id)));
            Equal(model.AsTyped(filter), null, "a filter read as a typed call: " + filter);
            Check(plain.Find(filter).Count == 0 && plain.Find(filter).SequenceEqual(plain.Rows(filter)), "a host with no forms lists a row for " + filter);
        }
        // An argument alone, a word that reads as no argument of the row, and words that find no row with a form give no
        // row an argument. "Set Target p" may still list Set Target as a plain search hit ("p" starts its search word
        // "position"), as the solver types on, but never with "p" as its argument.
        foreach (string filter in new[] { "p0412", "Set Target p", "Set Target pc0412", "Activate Next p0412" })
            Check(model.Find(filter).All(row => row.Argument == null), "a filter named a row: " + filter + ": "
                + string.Join(", ", model.Find(filter).Select(r => r.Id)));
        // The handler takes what the palette hands it: the sample's Target is the named position.
        var demo = new SolvingDemo(Atlas);
        Equal(demo.SetTarget(model.Find("Set Target p3415")[0].Argument), null, "the handler refuses the read argument");
        Equal(demo.State.Target, (int?)3415, "the Target is not p3415");
    }

    // A1 (a), A4: a row that needs its argument and has none never runs from the palette: Enter enters argument entry,
    // whose typed line lists the row and takes the argument typed after it; a typed call without it is refused.
    private static void D03RunFixRowWithoutItsArgumentNeverRuns()
    {
        PaletteModel model = D03RunFixPalette(true), plain = D03RunFixPalette(false);
        PaletteRow Row(PaletteModel m, string command, string? argument) => m.Rows("").First(r => r.Command == command && r.Argument == argument);
        Check(model.Lacks(Row(model, "target.current.set", null)) && model.Lacks(Row(model, "buffer.assign", null)) && model.Lacks(Row(model, ObjectRows.LocateRow, null)),
            "a row that needs its argument does not say so");
        Check(!model.Lacks(Row(model, "orbit.switch", null)) && !model.Lacks(Row(model, "buffer.assign", "B:next")) && !model.Lacks(Row(model, "target.current.set", "next")) && !model.Lacks(Row(model, "session.undo", null)),
            "a row that runs as it is lacks an argument");
        Check(!plain.Lacks(Row(plain, "target.current.set", null)), "a host with no forms changed");
        string entry = PaletteModel.Entry("target.current.set");
        Equal(entry, "> target.current.set ", "argument entry's line");
        Check(model.Find(entry) is { Count: 1 } waiting && waiting[0] is { Command: "target.current.set", Argument: null } && model.Lacks(waiting[0]),
            "argument entry does not list the row waiting for its argument");
        Check(model.Find(entry + "p0412") is { Count: 1 } named && named[0] is { Command: "target.current.set", Argument: "p0412" } && !model.Lacks(named[0]),
            "argument entry does not take the typed position");
        Equal(model.Form("target.current.set")?.Words, "a position p####", "the help's words for Set Target");
        foreach (string line in new[] { "target.current.set();", "> target.current.set", "buffer.assign()", "buffer.assign(\"B\");", "object.locate();" })
            Check(model.Lacking(line) != null, "a typed call without its argument is not refused: " + line);
        foreach (string line in new[] { "target.current.set(\"p0412\");", "> buffer.assign B p3599", "orbit.switch();", "session.undo();" })
            Equal(model.Lacking(line), null, "a typed call refused: " + line);
        Equal(plain.Lacking("target.current.set();"), null, "a host with no forms refuses a typed call");
    }

    // A4: the A and B keys' step passes the Target and the other buffer, so it never makes an ill-formed tuple, and with
    // none left it refuses and says so; a position the solver names is taken as named (D03A14 is E's).
    private static void D03RunFixBufferStepsPassTheOtherRoles()
    {
        foreach (string role in new[] { "A", "B" })
        {
            var demo = new SolvingDemo(Atlas); SolvingState state = demo.State;
            Equal(state.Problems().Count, 0, "the sample starts with an ill-formed tuple");
            int? target = state.Target, other = role == "A" ? state.BufferB : state.BufferA;
            int[] free = state.Unfinished().Where(p => p != target && p != other).ToArray();
            Check(free.Length >= 2, "the sample has too few unfinished positions for a step");
            for (int press = 0; press < free.Length + 2; press++)
            {
                int? from = role == "A" ? state.BufferA : state.BufferB;
                Equal(demo.AssignBufferPassing(role + ":next"), null, $"{role} pressed {press + 1} time(s)");
                int? now = role == "A" ? state.BufferA : state.BufferB;
                Equal(now, (int?)free.Where(p => from == null || p > from).DefaultIfEmpty(free[0]).First(), $"{role}'s step from {from}");
                Check(state.Problems().Count == 0 && state.Target == target && (role == "A" ? state.BufferB : state.BufferA) == other,
                    $"{role}'s step made an ill-formed tuple or moved another role");
            }
        }
        var named = new SolvingDemo(Atlas); int at = named.State.Target!.Value;
        Equal(named.AssignBufferPassing("A:" + OrbitAtlas.Position(at)), null, "a named position is refused");
        Check(named.State.BufferA == at && named.State.Problems().Count > 0, "a named position is not taken as named");
        Check(named.AssignBufferPassing("C") != null && named.AssignBufferPassing(null) != null, "a step without a role ran");
        // The endgame holds two unfinished positions, the Target and Buffer A: B's step has none left.
        var end = new SolvingDemo(Atlas);
        Check(end.Show("endgame") && end.State.Unfinished().Count == 2, "the endgame state does not hold two unfinished positions");
        int? b = end.State.BufferB;
        Equal(end.AssignBufferPassing("B:next"), "every unfinished position in this orbit is the Target or Buffer A", "B's step in the endgame");
        Equal(end.State.BufferB, b, "a refused step moved Buffer B");
    }

    // A2: Locate without its object is asked for, not unavailable; run without one, its handler refuses with the form.
    // The gate and the handler are Look Lab's (LabSolve, a Godot file): their lines are read here.
    private static void D03RunFixLocateWithoutAnObjectIsAsked()
    {
        PaletteModel model = D03RunFixPalette(true);
        Check(model.Lacks(model.Rows("").First(r => r.Command == ObjectRows.LocateRow && r.Argument == null)), "Locate without its object is not asked for");
        Equal(model.Form(ObjectRows.LocateRow)?.Example, "pc####", "Locate's example");
        Equal(ObjectRows.Reason(new SolvingDemo(Atlas).State, null), ObjectRows.Form, "the handler's reason without an object");
        string solve = Repo("tools/looklab/app/Live/LabSolve.cs");
        Check(solve.Contains("ObjectRows.LocateRow when argument == null => null,", StringComparison.Ordinal)
            && solve.Contains("why = ObjectRows.Reason(Demo.State, argument);", StringComparison.Ordinal)
            && solve.Contains("\"buffer.assign\" => Demo.AssignBufferPassing(argument),", StringComparison.Ordinal), "LabSolve's gate or handlers changed");
        foreach (string host in new[] { "tools/looklab/app/Live/SampleMount.cs", "tools/looklab/app/Live/LabFrame.cs" })
            Check(Repo(host).Contains("Forms = SampleArguments.Form;", StringComparison.Ordinal)
                && Repo(host).Contains("palette.Notices = () => (frame.Said, frame.Message, frame.MessageWarns);", StringComparison.Ordinal),
                host + " does not give the palette the forms and the notices");
    }
}
