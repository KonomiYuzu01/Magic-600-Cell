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
    };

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
}
