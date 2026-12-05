using System;
using Magic600.Chrome;

// D02-CU-02 (ADR-D02.40, ADR-D01 rev6): Solve's operation.preview resolves its argument before anything is staged. A
// copied research reference is refused with the sentence Research gives, an unrecognised argument is refused, and a
// sample word is chosen only when no argument or an explicit sample:k asks for one.
internal static partial class Program
{
    private static void D02SolveRefusesResearchReference()
    {
        const string run = "research.run/4001c870575b3f9a74c6331dcc13fbbfd0689e2f6cc30c414732b1a0c5d78ec4";
        const string claim = "research.claim/16/macro:sample/stage-16/macro-i7303.json#";
        foreach (string reference in new[] { run, claim, ResearchModel.RecordRef + "x", ResearchModel.PartRef + "x", ResearchModel.ObligationRef + "x" })
        {
            PreviewRequest request = PreviewRequest.Of(reference);
            Check(request.Refusal == PreviewAdmission.ResearchRefused, reference + " was not refused with the research sentence: " + request.Refusal);
            Check(request.Sample == null && !request.Next, reference + " chose a sample word");
        }
        // The same sentence Research's copy note promises.
        Check(PreviewAdmission.ResearchRefused == Words()["refusal.research"], "the research refusal is not the word record's sentence");
        // An argument that is neither a research reference nor an explicit sample is refused too; never a sample.
        foreach (string other in new[] { "my.corner_swap(cell 117)", "sweep.6cs", "sample:", "sample:x", "sample:-1", "" })
        {
            PreviewRequest request = PreviewRequest.Of(other);
            Check(request.Refusal != null && request.Refusal != PreviewAdmission.ResearchRefused, "'" + other + "' was not refused as unrecognised: " + request.Refusal);
            Check(request.Sample == null && !request.Next, "'" + other + "' chose a sample word");
        }
        // Only the explicit requests choose a sample: no argument (the Stage button) takes the next, sample:k takes k.
        PreviewRequest next = PreviewRequest.Of(null);
        Check(next.Refusal == null && next.Next && next.Sample == null, "no argument did not take the next sample");
        PreviewRequest second = PreviewRequest.Of("sample:2");
        Check(second.Refusal == null && !second.Next && second.Sample == 2, "sample:2 did not take sample 2");
        // Solve's staging path resolves the argument first and never chooses a sample for an argument by itself.
        string demo = Read("app/Live/LabDemo.cs");
        Check(demo.Contains("PreviewRequest.Of(argument)", StringComparison.Ordinal), "LabDemo does not resolve operation.preview's argument");
        Check(!demo.Contains("argument.StartsWith(\"sample:\"", StringComparison.Ordinal), "LabDemo still reads the argument itself");
    }
}
