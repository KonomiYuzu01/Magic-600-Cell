using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// D02-CU-02 (ADR-D02.40): what operation.preview's argument asks Solve to stage, resolved before anything is staged. A
// research reference (a copied research.run/, .claim/, .record/, .part/ or .obligation/ ID) is refused with the
// sentence Research's copy note promises; any other argument the preview does not know is refused too. A sample word is
// chosen only when it is asked for: no argument (the Stage button) takes the next sample, sample:k takes sample k. A
// refusal stages nothing, so the previous preview stays as it was.
// The request carries the provenance chain of the word it asks for (R6 J-8; D03-P-16): the origins of the word's
// inputs. The preview admits the chain itself, with the session's own flag (PreviewModel.Show).
public sealed record PreviewRequest(bool Next, int? Sample, string? Refusal)
{
    public IReadOnlyList<Origin> Provenance { get; init; } = Array.Empty<Origin>();

    public const string SamplePrefix = "sample:";
    public const string ResearchPrefix = "research.";
    public static string Unrecognised(string argument) =>
        "Refused at preview: \"" + argument + "\" is not a word this preview knows; nothing was staged.";

    public static PreviewRequest Of(string? argument)
    {
        if (argument == null) return new PreviewRequest(true, null, null);
        if (argument.StartsWith(ResearchPrefix, StringComparison.Ordinal)) return new PreviewRequest(false, null, PreviewAdmission.ResearchRefused);
        if (argument.StartsWith(SamplePrefix, StringComparison.Ordinal) &&
            int.TryParse(argument.AsSpan(SamplePrefix.Length), NumberStyles.None, CultureInfo.InvariantCulture, out int k))
            return new PreviewRequest(false, k, null);
        return new PreviewRequest(false, null, Unrecognised(argument));
    }
}
