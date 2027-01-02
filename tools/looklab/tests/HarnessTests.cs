using System;
using System.Linq;

internal static partial class Program
{
    // The harness's own cases (tests/harness_test.py): its isolation, its refusals and the schedule of the lanes that are left.
    // It ran through the pages' chain of harness tests (ll5 to ll8) until LL took the pages and their lanes out.
    private static void HarnessIsolation()
    {
        var run = Run("python", new[] { "-B", FileAt("tests/harness_test.py") });
        Check(run.Code == 0, run.Out + run.Error);
        Check(System.Text.RegularExpressions.Regex.IsMatch(run.Error, @"Ran [1-9][0-9]* tests"), "harness cases did not run");
        Console.WriteLine(run.Error.Split('\n').First(line => line.StartsWith("Ran ", StringComparison.Ordinal)).Trim());
        var extra = Run("python", new[] { "-B", FileAt("check.py"), "extra" }); Equal(extra.Code, 2);
    }
}
