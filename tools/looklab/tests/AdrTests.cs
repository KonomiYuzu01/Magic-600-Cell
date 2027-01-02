using System;
using System.Collections.Generic;

// The tests of the thirteen packages of the window (docs/progress/1.0/adr-round, P1 to P13). A package writes T/AdrP<n>Tests.cs with the body of
// its own method, and edits neither this file nor Program.cs:
//
//     internal static partial class Program
//     {
//         static partial void AdrP8Tests(List<(string Name, Action Run)> tests) =>
//             tests.AddRange(new Action[] { P8WhatItSays }.Select(test => (test.Method.Name, test)));
//     }
//
// A method that no package has written yet is empty, and the call of it is none.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrTests()
    {
        var tests = new List<(string Name, Action Run)>();
        AdrP1Tests(tests); AdrP2Tests(tests); AdrP3Tests(tests); AdrP4Tests(tests); AdrP5Tests(tests);
        AdrP6Tests(tests); AdrP7Tests(tests); AdrP7WindowTests(tests); AdrP8Tests(tests); AdrP9Tests(tests); AdrP10Tests(tests);
        AdrP11Tests(tests); AdrP12Tests(tests); AdrP13Tests(tests);
        return tests;
    }

    static partial void AdrP1Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP2Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP3Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP4Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP5Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP6Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP7Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP7WindowTests(List<(string Name, Action Run)> tests);
    static partial void AdrP8Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP9Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP10Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP11Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP12Tests(List<(string Name, Action Run)> tests);
    static partial void AdrP13Tests(List<(string Name, Action Run)> tests);
}
