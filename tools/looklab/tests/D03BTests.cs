using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// ADR-D03, track B (the preview and session model): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03BTests() => new (string, Action)[]
    {
        ("D03PreviewLateResultDiscarded", D03PreviewLateResultDiscarded),
        ("D03ResearchRefusedThroughLibrary", D03ResearchRefusedThroughLibrary),
        ("D03LibraryMacroPreviewChainAndPrefix", D03LibraryMacroPreviewChainAndPrefix),
        ("D03SampleSourcesNameTheirAuthor", D03SampleSourcesNameTheirAuthor),
    };

    private static readonly IReadOnlyList<OrbitEffect> D03BEffects = new[] { new OrbitEffect("orbit 1", 2, 10), new OrbitEffect("orbit 2", 0, 10) };
    private const string D03BProtection = "Protected orbits untouched.";

    private static Preview D03BShow(PreviewModel preview, string name, double now) =>
        preview.Show(Origin.Solver, "preview " + name, "test", new[] { name }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, now);

    // B1, row D03-P-18 (R6 J-4, N-1): every preview carries a release number from the one session sequence that checks
    // and tool jobs use. A check result for an older release, or for another revision, changes nothing, whatever order
    // the results arrive in; only a result for the latest release at the current revision is taken.
    private static void D03PreviewLateResultDiscarded()
    {
        var releases = new ReleaseRecord();
        int head = 7;
        var preview = new PreviewModel { Head = () => head, Releases = releases };
        int changes = 0; preview.Changed += () => changes++;
        var impossible = new PreviewCheck(PreviewStatus.Impossible, "a protected orbit moves", Array.Empty<OrbitEffect>(), "Protection fails.");

        // A tool job takes its number from the same sequence, so the preview after it is numbered after it.
        var slot = new ToolSlot("slot.tool.test");
        long job = releases.Next();
        slot.Request(job, "digest", "parameters");
        Preview first = D03BShow(preview, "a", 0);
        Check(first.Release > job, $"the preview's release {first.Release} is not after the tool job's {job}");
        Preview second = D03BShow(preview, "b", 1);
        Check(second.Release > first.Release, $"release numbers do not increase: {first.Release} then {second.Release}");
        Equal(preview.Latest, (long?)second.Release, "the latest release");

        // A late result for the first release arrives after the second preview: it changes nothing.
        int before = changes;
        Check(!preview.Finish(first.Release, impossible, 2), "a result for an older release was taken");
        Check(ReferenceEquals(preview.Pending, second) && preview.Pending!.Status == PreviewStatus.Ready && changes == before,
            "a result for an older release changed the preview");
        Check(!preview.Finish(second.Release + 1, impossible, 2), "a result for a release never made was taken");
        Check(ReferenceEquals(preview.Pending, second) && changes == before, "a result for an unknown release changed the preview");

        // A result for the latest release is taken; the shown preview changed, so the settle interval runs again.
        Check(preview.Finish(second.Release, impossible, 3), "the result for the latest release was not taken");
        Check(preview.Pending is { Status: PreviewStatus.Impossible, Reason: "a protected orbit moves" } p && p.Release == second.Release && p.Id == second.Id,
            "the latest result did not fill the preview it answers");
        Check(changes == before + 1, "taking the latest result raised " + (changes - before) + " changes");
        Check(preview.Settling(3.1), "a preview whose result just arrived commits without settling");

        // A result for the latest release made at another revision is discarded: the head moved since.
        Preview third = D03BShow(preview, "c", 4);
        head = 8;
        before = changes;
        Check(!preview.Finish(third.Release, impossible, 5), "a result for another revision was taken");
        Check(ReferenceEquals(preview.Pending, third) && changes == before, "a result for another revision changed the preview");

        // A refused preview stays refused: no check result admits it.
        head = 7;
        preview.SolvingSession = () => true;
        Preview refused = preview.Show(Origin.Research, "preview r", "test", new[] { "r" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 6);
        var ready = new PreviewCheck(PreviewStatus.Ready, null, D03BEffects, D03BProtection);
        Check(refused.Release > third.Release && !preview.Finish(refused.Release, ready, 7) && preview.Pending!.Status == PreviewStatus.Refused,
            "a check result admitted a refused preview");

        // After a discard no result is taken.
        preview.Discard();
        Check(!preview.Finish(refused.Release, ready, 8) && preview.Pending == null && preview.Latest == null, "a result was taken with no preview");
    }

    // B2, row D03-P-16 (R6 J-8): admission checks the word's provenance chain, not only the program that presents it. A
    // word whose own origin is Library and whose source was a research run's output is refused at a solving preview, with
    // the same sentence; outside a solving session it is admitted, and a chain without research is admitted anywhere.
    private static void D03ResearchRefusedThroughLibrary()
    {
        var preview = new PreviewModel { SolvingSession = () => true };
        Origin[] fromResearch = { Origin.Research };
        Preview macro = preview.Show(Origin.Library, "preview saved", "Library", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 0,
            provenance: fromResearch);
        Check(macro.Status == PreviewStatus.Refused && macro.Reason == PreviewAdmission.ResearchRefused && !macro.Evaluated,
            "a Library macro saved from research output was admitted at a solving preview: " + macro.Status + " " + macro.Reason);
        Equal(preview.CommitRefusal(10), PreviewAdmission.ResearchRefused, "the commit refusal");
        Sequence(macro.Provenance, fromResearch, "the preview does not keep its chain");

        // The solver's own program wrapping that macro: the research input is two links down, and still refused.
        Preview wrapped = preview.Show(Origin.Solver, "preview wrapped", "program", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 1,
            provenance: new[] { Origin.Library, Origin.Research });
        Check(wrapped.Status == PreviewStatus.Refused && wrapped.Reason == PreviewAdmission.ResearchRefused, "a program wrapping research output was admitted");

        // A chain without research is admitted; outside a solving session the research chain is admitted too (its evidence stays readable).
        Preview own = preview.Show(Origin.Solver, "preview own", "program", new[] { "own" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 2,
            provenance: new[] { Origin.Library, Origin.Solver });
        Check(own.Status == PreviewStatus.Ready, "a chain without research was refused: " + own.Reason);
        preview.SolvingSession = () => false;
        Check(preview.Show(Origin.Library, "preview saved", "Library", new[] { "saved" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 3,
            provenance: fromResearch).Status == PreviewStatus.Ready, "the research chain was refused outside a solving session");

        // The admission rule and the preview request carry the same chain.
        Equal(PreviewAdmission.Admit(Origin.Library, fromResearch, true), PreviewAdmission.ResearchRefused, "admission of a Library word from research");
        Equal(PreviewAdmission.Admit(Origin.Library, new[] { Origin.Solver, Origin.Library }, true), (string?)null, "admission of a chain without research");
        Equal(PreviewAdmission.Admit(Origin.Library, fromResearch, false), (string?)null, "admission outside a solving session");
        PreviewRequest request = PreviewRequest.Of(PreviewRequest.SamplePrefix + "1") with { Provenance = new[] { Origin.Library, Origin.Research } };
        Check(request.Refusal == null && request.Sample == 1 && PreviewRequest.Of(null).Provenance.Count == 0, "the request's own reading changed");
        preview.SolvingSession = () => true;
        Preview asked = preview.Show(Origin.Solver, "preview sample 1", "sample", new[] { "s1" }, PreviewStatus.Ready, null, D03BEffects, D03BProtection, 4,
            provenance: request.Provenance);
        Check(asked.Status == PreviewStatus.Refused && asked.Reason == PreviewAdmission.ResearchRefused, "the request's chain was not admitted at the preview");
    }

    // The source hook as the lab sets it (LabSolve's constructor): the Library's chain, or a sample's author class.
    private static Func<string, string, PreviewOrigin?> D03BSourceOf(LibraryModel library) =>
        (source, statement) => source == LibraryModel.Source ? library.OriginOf(statement) : PreviewSamples.OriginOf(source);

    // B3, rows D03-P-14, D03-P-19 (part), D03-P-22 and D03-P-06 (part): a Library macro's preview, staged as the lab
    // stages it (LabDemo.StageMacro: its statement, the source "library", its sample-rule check), carries a release, the
    // Library in its chain and the solver's own author class, whose frame the overlay takes. Committed with the scrub
    // short of the end, the prefix is rechecked as its own preview (the sample rule, as LabDemo's Recheck), takes its own
    // release and keeps the chain and the class. A Library record saved from research output is refused at a solving
    // preview, through the same hook.
    private static void D03LibraryMacroPreviewChainAndPrefix()
    {
        var library = new LibraryModel();
        var history = new MoveHistory();
        var preview = new PreviewModel { Head = () => history.Revision, SolvingSession = () => true, SourceOf = D03BSourceOf(library) };
        preview.Recheck = (_, moves) => SampleCheck.Check(moves);
        var (macro, why) = library.Macro("Three-cycle A");
        Check(why == null && macro is { IsMacro: true } && macro.Word.Count == 4, "the fixture: " + why);
        PreviewCheck whole = SampleCheck.Check(macro!.Word);
        Preview shown = preview.Show(Origin.Solver, LibraryModel.Statement(macro.Name), LibraryModel.Source, macro.Word, whole.Status, whole.Reason,
            whole.Effects, whole.Protection, 0);
        Check(shown.Status == PreviewStatus.Ready && shown.Release > 0, "the Library macro's preview is " + shown.Status + " " + shown.Reason);
        Sequence(shown.Provenance, new[] { Origin.Library }, "the Library macro's chain");
        Check(shown.Author == AuthorClass.Own && shown.Frame == ScriptMarks.Frame(AuthorClass.Own) && shown.Frame == "ScriptFrame",
            $"the Library macro's author class is {shown.Author} and its frame {shown.Frame}");
        Sequence(shown.Effects, whole.Effects, "the preview's effects are not the sample rule's");

        preview.SetScrub(3);
        Check(preview.AtPrefix && preview.CommitRefusal(1) == null, "the prefix cannot be committed: " + preview.CommitRefusal(1));
        Preview? taken = preview.Take(1);
        string[] prefix = macro.Word.Take(3).ToArray();
        Check(taken != null && taken.Moves.SequenceEqual(prefix) && taken.Statement == shown.Statement + " |> prefix(3)" && taken.Status == PreviewStatus.Ready &&
            taken.Effects.SequenceEqual(SampleCheck.Check(prefix).Effects), "the prefix was not rechecked as its own preview");
        Check(taken!.Release > shown.Release && taken.Id != shown.Id && taken.Source == LibraryModel.Source, "the prefix's recheck has no release of its own");
        Sequence(taken.Provenance, shown.Provenance, "the prefix lost its chain");
        Check(taken.Author == AuthorClass.Own && preview.Pending == null, "the prefix lost its author class or stayed pending");
        Check(library.OriginOf(taken.Statement).Provenance.SequenceEqual(new[] { Origin.Library }), "the prefix's statement does not name its macro");

        // A record saved from a research run's output: the hook names Research in its chain, and admission refuses it.
        var saved = new LibraryModel(new[]
        {
            new LibraryRecord("From the run", LibraryKind.Macro, new[] { "twist(cell 5, axis 1, +1)" }, "saved from a research run") { Provenance = new[] { Origin.Research } },
        });
        preview.SourceOf = D03BSourceOf(saved);
        PreviewCheck one = SampleCheck.Check(new[] { "twist(cell 5, axis 1, +1)" });
        Preview refused = preview.Show(Origin.Solver, LibraryModel.Statement("From the run"), LibraryModel.Source, new[] { "twist(cell 5, axis 1, +1)" },
            one.Status, one.Reason, one.Effects, one.Protection, 2);
        Check(refused.Status == PreviewStatus.Refused && refused.Reason == PreviewAdmission.ResearchRefused, "a Library record saved from research output was admitted");
        Sequence(refused.Provenance, new[] { Origin.Library, Origin.Research }, "the saved record's chain");

        // An explicit chain wins over the hook; the hook is asked only when the caller names neither.
        Preview own = preview.Show(Origin.Solver, LibraryModel.Statement("From the run"), LibraryModel.Source, new[] { "twist(cell 5, axis 1, +1)" },
            one.Status, one.Reason, one.Effects, one.Protection, 3, provenance: new[] { Origin.Solver });
        Check(own.Status == PreviewStatus.Ready && own.Author == null, "the hook overrode an explicit chain");

        // The lab stages a Library macro with this statement and source, and sets this hook (LabDemo, LabSolve).
        Equal(LibraryModel.Statement("x"), "preview x", "the Library statement");
        Check(Read("app/Live/LabDemo.cs").Contains("ShowChecked(\"preview \" + name, \"library\", word,", StringComparison.Ordinal) && LibraryModel.Source == "library",
            "the lab stages a Library macro under another statement or source than the hook reads");
        Check(Read("app/Live/LabSolve.cs").Contains("session.Preview.SourceOf = (source, statement) => source == LibraryModel.Source ? Library.OriginOf(statement) : PreviewSamples.OriginOf(source);", StringComparison.Ordinal),
            "the lab does not set the source hook");
    }

    // B3, D03-P-14 and D03-P-06 (part): the sample sources name their author class, and the overlay's frame follows it: an
    // own macro or program has the solver's own frame, a package by another author the patterned one, a typed twist none.
    private static void D03SampleSourcesNameTheirAuthor()
    {
        Equal(PreviewSamples.OriginOf("own macro")!.Author, (AuthorClass?)AuthorClass.Own, "an own macro's class");
        Equal(PreviewSamples.OriginOf("own program")!.Author, (AuthorClass?)AuthorClass.Own, "an own program's class");
        Equal(PreviewSamples.OriginOf("package by another author")!.Author, (AuthorClass?)AuthorClass.Other, "a package's class");
        Equal(PreviewSamples.OriginOf("typed twist")!.Author, (AuthorClass?)null, "a typed twist's class");
        Check(PreviewSamples.OriginOf("no such source") == null && PreviewSamples.All.All(s => s.Provenance.Count == 0), "a sample names a chain or an unknown source an origin");
        var preview = new PreviewModel { SolvingSession = () => false, SourceOf = D03BSourceOf(new LibraryModel()) };
        foreach (PreviewSample sample in PreviewSamples.All)
        {
            PreviewCheck c = sample.Check();
            Preview p = preview.Show(Origin.Solver, sample.Statement, sample.Source, sample.Moves, c.Status, c.Reason, c.Effects, c.Protection, 0);
            Check(p.Author == sample.Author && p.Frame == (sample.Author is { } a ? ScriptMarks.Frame(a) : null), $"{sample.Name}: the frame is {p.Frame}");
        }
        Equal(ScriptMarks.Frame(AuthorClass.Other), "ScriptFrameOther", "the other author's frame");
    }
}
