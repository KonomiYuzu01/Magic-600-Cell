using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track D (dumps, documents and editor inputs): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). Empty until the track's first step. A failed check throws with the fault's
// name, as LiveChecks does.
internal static class D03UiD
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
    }
}
