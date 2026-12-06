using System;
using System.Collections.Generic;

// ADR-D03, track B (the preview and session model): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03BTests() => Array.Empty<(string, Action)>();
}
