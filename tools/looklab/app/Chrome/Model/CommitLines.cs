namespace Magic600.Chrome;

// ADR-D03.32 (B12; T3-Q6 (A)): the commit bar is one line, for the Draft line and a presented preview together, and it
// folds into two lines at the compact density.
public static class CommitLines
{
    public const string FoldsAt = "compact";

    public static int Of(string density) => density == FoldsAt ? 2 : 1;
}
