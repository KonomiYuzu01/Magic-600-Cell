using System;
using System.Collections.Generic;
using Magic600.Chrome;

// ADR-D03, track B (the preview and session model): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03BTests() => new (string, Action)[]
    {
        ("D03PreviewLateResultDiscarded", D03PreviewLateResultDiscarded),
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
}
