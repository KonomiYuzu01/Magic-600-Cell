using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2, the owner's pick Q9.9 a: what was active in a solve is active again after a restart, or the window says why not. The rules are
// renderer/shell/project/Editor/ScriptsKept.cs, run here with a library and a host that write down what they are asked;
// renderer/bridge/editor/tests/record.rs has the same with the real library and the real host.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ScriptsBackTests() => new Action[]
    {
        K2BackWhatWasActiveIsKept, K2BackEachSolveHasItsOwn, K2BackABrokenFileStopsNothing, K2BackEachDamagedFileStays, K2BackAnOddVersionIsToldAndSkipped, K2BackAFailedWriteLeavesNothing, K2BackALaterFileIsLeftAlone, K2BackComesBackThroughTheWholeCheck, K2BackNoFrameWaitsForTheCheck,
        K2BackAnotherTextIsNotTaken, K2BackAnotherClosureIsNotTaken, K2BackAnotherPuzzleIsNotTaken, K2BackAnImportStaysAnImport, K2BackWhatTheSolverActivatedStays,
        K2BackAnotherSolveEndsIt, K2BackTheKeysComeAfterTheWords, K2BackIsSaidInOneLine, K2BackTheWindowsOwnPart,
    }.Select(run => (run.Method.Name, run));

    private const string K2BackPuzzle = """{"model":"600-cell-Full","menu":null}""", K2BackJumble = """{"model":"600-cell-Full","menu":"m"}""";

    private static ActiveScript K2BackVersion(string module, string text = "one", string author = "own", string? script = "untitled-1", string identity = K2BackPuzzle) =>
        new(module, script, $"module {module}\n{text}\u00e9\r\n", ServiceAnswers.Hash($"module {module}\n{text}\u00e9\r\n"), "closure of " + module, author, identity, new[] { "look", "other" });

    private static string K2BackKept(SolveScripts scripts) => string.Join("|", scripts.Active.Select(one => $"{one.Module} {one.Script ?? "none"} {one.Digest[..8]} {one.Closure} {one.Author} {string.Join(",", one.Entries)}"));

    // The library and the host. Checks: what the library answers for a text, by default the program that was active.
    private sealed class K2BackWindow : IScriptsBackHost
    {
        public readonly List<string> Did = new();
        public readonly HashSet<string> There = new();
        public readonly ScriptsBack Back;
        public readonly SemaphoreSlim Go = new(1000);
        public Func<TextAsk, TextFound>? Checks;
        public string Author = "own", Identity = K2BackPuzzle;
        public string? Refuses;
        public bool Away;
        public int Thread;
        public K2BackWindow() => Back = new ScriptsBack(ask =>
        {
            Go.Wait(TimeSpan.FromSeconds(20)); Thread = Environment.CurrentManagedThreadId; lock (Did) Did.Add("check " + Module(ask.Text));
            return Checks?.Invoke(ask) ?? Made(ask, Module(ask.Text), "closure of " + Module(ask.Text));
        });
        private static string Module(string text) => text.Split('\n')[0][7..];
        public static TextFound Made(TextAsk ask, string module, string closure) => new(ask, "", JsonSerializer.Serialize(new { module, closure, text = ask.Text }));
        public (string Author, string Lineage, string Identity)? Known(string digest) => Away ? null : (Author, "[]", Identity);
        public string Stands(string text) => "";
        public bool Active(string module) => There.Contains(module);
        public string? Restore(string program, ActiveScript kept)
        {
            using var made = JsonDocument.Parse(program); lock (Did) Did.Add($"restore {made.RootElement.GetProperty("module").GetString()} {kept.Kept(kept.Script)}");
            if (Refuses == null) There.Add(kept.Module);
            return Refuses;
        }
        public IReadOnlyList<ScriptBack>? Frames(int most = 4000) { var clock = System.Diagnostics.Stopwatch.StartNew(); for (int at = 0; at < most && clock.ElapsedMilliseconds < 20_000; at++) { if (Back.Step(this) is { } done) return done; System.Threading.Thread.Sleep(2); } return null; }
        public string Saw() { lock (Did) return string.Join("|", Did.Select(line => line.Split(" {")[0])); }
    }

    private static string K2BackHow(IReadOnlyList<ScriptBack>? done) => done == null ? "nothing" : string.Join("|", done.Select(one => $"{one.Of.Module}: {one.Why ?? "active"}"));

    // Every byte of the text, the digests, the script and the commands come back, in the order in which the rows came, and the key with them.
    private static void K2BackWhatWasActiveIsKept()
    {
        using var temp = new TestFolder(); var scripts = new SolveScripts(); Equal(scripts.Open(temp.Path), null, "a solve without a file"); Equal(scripts.Active.Count, 0);
        ActiveScript a = K2BackVersion("a"), b = K2BackVersion("b", script: null), other = K2BackVersion("a", "two");
        Equal(scripts.Activated(a, "tool.a.look"), null); scripts.Activated(b, "tool.a.look"); scripts.Activated(other, "tool.a.look");
        var again = new SolveScripts(); Equal(again.Open(temp.Path), null); Equal(K2BackKept(again), K2BackKept(scripts)); Equal(again.Key, "tool.a.look");
        Equal(K2BackKept(again), $"a untitled-1 {other.Digest[..8]} closure of a own look,other|b none {b.Digest[..8]} closure of b own look,other", "an earlier version has the place of the newer one");
        Equal(again.Active[0].Text, other.Text, "the exact text"); Equal(ServiceAnswers.Hash(again.Active[0].Text), other.Digest); Check(!File.Exists(Path.Combine(temp.Path, SolveScripts.Name + ".part")), "a half file stays");
        // Named values and the versions do not lose each other.
        again.Keep(ScriptControls.Of(K2InputsAnswer(K2InputsCommand(K2InputsNumber())))[0], "x"); scripts.Open(temp.Path); Equal(scripts.Active.Count, 2);
    }

    private static void K2BackEachSolveHasItsOwn()
    {
        using var temp = new TestFolder(); string Made(string name) => Directory.CreateDirectory(Path.Combine(temp.Path, name)).FullName; var scripts = new SolveScripts();
        scripts.Open(Made("a")); scripts.Activated(K2BackVersion("a"), "tool.a.look"); scripts.Open(Made("b")); Equal((scripts.Active.Count, scripts.Key), (0, null)); scripts.Activated(K2BackVersion("b"), null);
        scripts.Open(Made("a")); Equal(string.Join(",", scripts.Active.Select(one => one.Module)), "a");
        // No solve: nothing is written anywhere, and nobody is told of it at each activation.
        scripts.Open(null); Equal((scripts.Active.Count, scripts.Activated(K2BackVersion("c"), null)), (0, null)); scripts.Open(Made("a")); Equal(string.Join(",", scripts.Active.Select(one => one.Module)), "a");
    }

    // Whatever stands in the file: the opening goes on with nothing active, says it in one sentence and keeps the bytes beside it.
    private static void K2BackABrokenFileStopsNothing()
    {
        using var temp = new TestFolder(); string file = Path.Combine(temp.Path, SolveScripts.Name), damaged = Path.Combine(temp.Path, SolveScripts.Damaged); var scripts = new SolveScripts();
        scripts.Open(temp.Path); scripts.Activated(K2BackVersion("a"), "tool.a.look"); string whole = File.ReadAllText(file);
        foreach (string broken in new[] { "", "{", "[]", "null", "7", "{}", whole[..(whole.Length / 2)], whole.Replace("magic600-solve-scripts", "x"), whole.Replace("\"text\"", "\"t\""), whole.Replace("\"look\"", "null"), whole.Replace("\"look\"", "7"), whole.Replace("\"sets\":{}", "\"sets\":{\"a\":[{\"name\":\"x\",\"values\":[1.5]}]}"), whole.Replace("\"version\":1", "\"version\":\"1\"") })
        {
            File.WriteAllText(file, broken); string? said = scripts.Open(temp.Path);
            Equal(said, "scripts.json is damaged and was kept as scripts.json.damaged: activate your scripts again", broken); Equal((scripts.Active.Count, scripts.Key, File.ReadAllText(damaged), File.Exists(file)), (0, null, broken, false), broken);
            Equal(scripts.Activated(K2BackVersion("b"), null), null); scripts.Open(temp.Path); Equal(scripts.Active.Count, 1, "it is written anew"); File.Delete(damaged);
        }
        // A file that another program holds is not taken for a damaged one, and is not written over.
        File.WriteAllText(file, whole); using (File.Open(file, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { Equal(scripts.Open(temp.Path), "scripts.json cannot be read: activate your scripts again"); scripts.Activated(K2BackVersion("c"), null); }
        Equal(File.ReadAllText(file), whole, "it was written over");
    }

    // The second damaged file has a place of its own, and the sentence names it: the first one's text may be the only copy of a script.
    private static void K2BackEachDamagedFileStays()
    {
        using var temp = new TestFolder(); string At(string name) => Path.Combine(temp.Path, name); var scripts = new SolveScripts(); var kept = new[] { "scripts.json.damaged", "scripts.json.damaged.2", "scripts.json.damaged.3" };
        for (int at = 0; at < 3; at++) { File.WriteAllText(At(SolveScripts.Name), "broken " + at); Equal(scripts.Open(temp.Path), $"scripts.json is damaged and was kept as {kept[at]}: activate your scripts again"); }
        Equal(string.Join("|", kept.Select(name => File.Exists(At(name)) ? File.ReadAllText(At(name)) : "gone")), "broken 0|broken 1|broken 2", "a damaged file is written over");
    }

    // Never: one version that cannot be written keeps the others from it, or stops the solver's press. An earlier version of its module does not come back in its place.
    private static void K2BackAnOddVersionIsToldAndSkipped()
    {
        using var temp = new TestFolder(); var scripts = new SolveScripts(); scripts.Open(temp.Path); scripts.Activated(K2BackVersion("a"), null); scripts.Activated(K2BackVersion("b"), null);
        foreach (string odd in new[] { "", "{" })
        {
            Equal(scripts.Activated(K2BackVersion("b", "two", identity: odd), "tool.b.look"), "the identity of its puzzle does not read"); Equal(scripts.Activated(K2BackVersion("c"), null), null, "it is told at each later one");
            var again = new SolveScripts(); Equal(again.Open(temp.Path), null); Equal(string.Join(",", again.Active.Select(one => one.Module)), "a,c"); scripts.Activated(K2BackVersion("b"), null);
        }
    }

    // The file is whole or is not there: what was begun beside it goes.
    private static void K2BackAFailedWriteLeavesNothing()
    {
        using var temp = new TestFolder(); var scripts = new SolveScripts(); scripts.Open(temp.Path); Directory.CreateDirectory(Path.Combine(temp.Path, SolveScripts.Name));
        Equal(scripts.Activated(K2BackVersion("a"), null), "scripts.json cannot be written"); Sequence(Directory.GetFiles(temp.Path), Array.Empty<string>(), "a half file stays");
        Check(K2P4Body(Repo("renderer/shell/project/Editor/ScriptsKept.cs").Replace("\r\n", "\n"), "private string? Write()").Contains("WholeFile.Write(file, ", StringComparison.Ordinal), "it is renamed before it is on the disk");
    }

    private static void K2BackALaterFileIsLeftAlone()
    {
        using var temp = new TestFolder(); string file = Path.Combine(temp.Path, SolveScripts.Name); const string Later = """{"format":"magic600-solve-scripts","version":2,"more":[]}"""; File.WriteAllText(file, Later);
        var scripts = new SolveScripts(); Equal(scripts.Open(temp.Path), "scripts.json is of a later version: activate your scripts again"); scripts.Activated(K2BackVersion("a"), null); Equal(File.ReadAllText(file), Later);
    }

    // Each version is checked and then given to the host with its kept digests, one after the other in the kept order, and all are told at once. Nothing else is asked of the host.
    private static void K2BackComesBackThroughTheWholeCheck()
    {
        var window = new K2BackWindow(); Equal(window.Back.Step(window), null, "nothing was kept"); ActiveScript a = K2BackVersion("a"), b = K2BackVersion("b"); window.Back.Begin(new[] { a, b });
        Equal(K2BackHow(window.Frames()), "a: active|b: active"); Equal(window.Saw(), "check a|restore a|check b|restore b"); Equal(window.Back.Step(window), null, "it is told twice");
        Equal(window.Did[1], "restore a " + $$"""{"text":"{{a.Digest}}","closure":"closure of a","author":"own","script":"untitled-1"}""");
        Check(a.Kept(null).EndsWith("\"script\":null}", StringComparison.Ordinal), a.Kept(null));
        // While keys have the session the host cannot say whose the text is: it is asked again.
        window = new K2BackWindow { Away = true }; window.Back.Begin(new[] { a }); Equal(window.Frames(5), null); Equal(window.Saw(), ""); window.Away = false; Equal(K2BackHow(window.Frames()), "a: active");
    }

    private static void K2BackNoFrameWaitsForTheCheck()
    {
        var window = new K2BackWindow(); while (window.Go.Wait(0)) { } window.Back.Begin(new[] { K2BackVersion("a") }); var clock = System.Diagnostics.Stopwatch.StartNew();
        for (int frame = 0; frame < 5; frame++) Equal(window.Back.Step(window), null); Check(clock.ElapsedMilliseconds < 250, $"the frames waited {clock.ElapsedMilliseconds} ms"); Equal(window.There.Count, 0);
        window.Go.Release(1000); Equal(K2BackHow(window.Frames()), "a: active"); Check(window.Thread != 0 && window.Thread != Environment.CurrentManagedThreadId, "the check runs in the frame's own thread"); window.Back.End();
    }

    // Never: another text than the kept digest is of, or one that does not check any more, becomes active.
    private static void K2BackAnotherTextIsNotTaken()
    {
        var window = new K2BackWindow(); window.Back.Begin(new[] { K2BackVersion("a") with { Text = "module a\nchanged" }, K2BackVersion("b") });
        Equal(K2BackHow(window.Frames()), "a: its kept text is damaged|b: active"); Equal(window.Saw(), "check b|restore b");
        window = new K2BackWindow { Checks = ask => new TextFound(ask, "", Refused: "1 mistake") }; window.Back.Begin(new[] { K2BackVersion("a") }); Equal(K2BackHow(window.Frames()), "a: 1 mistake");
        window = new K2BackWindow { Checks = ask => throw new InvalidOperationException("no library") }; window.Back.Begin(new[] { K2BackVersion("a") }); Equal(K2BackHow(window.Frames()), "a: no library");
        window = new K2BackWindow { Checks = ask => K2BackWindow.Made(ask, "z", "closure of a") }; window.Back.Begin(new[] { K2BackVersion("a") }); Equal(K2BackHow(window.Frames()), "a: its kept text is damaged"); Equal(window.There.Count, 0);
        window = new K2BackWindow { Refuses = "the host's word" }; window.Back.Begin(new[] { K2BackVersion("a") }); Equal(K2BackHow(window.Frames()), "a: the host's word");
    }

    private static void K2BackAnotherClosureIsNotTaken()
    {
        var window = new K2BackWindow { Checks = ask => K2BackWindow.Made(ask, "a", "another closure") }; window.Back.Begin(new[] { K2BackVersion("a") });
        Equal(K2BackHow(window.Frames()), "a: what it imports has another text now"); Equal(window.Saw(), "check a", "the host was given it");
    }

    private static void K2BackAnotherPuzzleIsNotTaken()
    {
        var window = new K2BackWindow { Identity = K2BackJumble }; window.Back.Begin(new[] { K2BackVersion("a"), K2BackVersion("j", identity: K2BackJumble) });
        Equal(K2BackHow(window.Frames()), "a: it was active for the other puzzle|j: active"); Equal(window.Saw(), "check j|restore j");
        // The same identity in another order of its words is the same.
        window = new K2BackWindow { Identity = """{ "menu": null, "model": "600-cell-Full" }""" }; window.Back.Begin(new[] { K2BackVersion("a") }); Equal(K2BackHow(window.Frames()), "a: active");
    }

    // Never: a script that came from another person is the solver's own after a restart. It is checked as what the host says it is.
    private static void K2BackAnImportStaysAnImport()
    {
        TextAsk? asked = null; var window = new K2BackWindow { Author = "imported" }; window.Checks = ask => { asked = ask; return K2BackWindow.Made(ask, "a", "closure of a"); };
        window.Back.Begin(new[] { K2BackVersion("a", author: "imported") }); Equal(K2BackHow(window.Frames()), "a: active"); Equal((asked!.Author, asked.Candidate), ("imported", true)); Check(window.Did[^1].Contains("\"author\":\"imported\"", StringComparison.Ordinal), window.Did[^1]);
        window = new K2BackWindow { Author = "imported" }; window.Back.Begin(new[] { K2BackVersion("a", author: "own") }); Equal(K2BackHow(window.Frames()), "a: whose script it is has changed"); Equal(window.Saw(), "");
    }

    // The solver was faster, before the check or during it: their version stays, and nobody says anything of the other.
    private static void K2BackWhatTheSolverActivatedStays()
    {
        var window = new K2BackWindow(); window.There.Add("a"); window.Back.Begin(new[] { K2BackVersion("a"), K2BackVersion("b") }); Equal(K2BackHow(window.Frames()), "b: active"); Equal(window.Saw(), "check b|restore b");
        window = new K2BackWindow(); while (window.Go.Wait(0)) { } window.Back.Begin(new[] { K2BackVersion("a") }); window.Back.Step(window); window.There.Add("a"); window.Go.Release(1000); Equal(window.Frames(100), null); Equal(window.Saw(), "check a");
    }

    // Another solve is open by the time a check ends: nothing of the first reaches it.
    private static void K2BackAnotherSolveEndsIt()
    {
        var window = new K2BackWindow(); while (window.Go.Wait(0)) { } window.Back.Begin(new[] { K2BackVersion("a"), K2BackVersion("b") }); window.Back.Step(window); window.Back.Begin(new[] { K2BackVersion("c") }); window.Go.Release(1000);
        Equal(K2BackHow(window.Frames()), "c: active"); Check(!window.Saw().Contains("restore a", StringComparison.Ordinal) && !window.Saw().Contains("check b", StringComparison.Ordinal), window.Saw());
        window.Back.Told(5); window.Back.Begin(Array.Empty<ActiveScript>()); Check(!window.Back.Shown(9), "the rows of another solve come");
    }

    // The rows, and with them the keys that customisations give them, come only after a frame that was made after the words is on the screen.
    private static void K2BackTheKeysComeAfterTheWords()
    {
        var back = new ScriptsBack(ask => new TextFound(ask, "")); Check(!back.Shown(1), "rows without words"); back.Told(7);
        Check(!back.Shown(6) && !back.Shown(7), "a frame from before the words counts"); Check(back.Shown(9), "the words are on the screen"); Check(!back.Shown(10), "the rows come twice");
    }

    // What needs the engine: the versions are told of before their rows come, a hand activation is kept in the folder of the solve that took it, the check
    // has a handle of its own, and nothing of the way back runs a row, writes in the field or reads what it shows.
    private static void K2BackTheWindowsOwnPart()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs").Replace("\r\n", "\n"), come = K2P4Body(panel, "private void ComeBack(ulong frame)");
        K2P4InOrder(come, "a frame", "Placed();", "if (_rowsCome)", "Register(one.Module, one.Entries)", "Overlay.Session.Registered();", "_back.Step(_backHost)", "Notice(ScriptsBack.Line(done)", "_back.Told(frame);");
        Check(panel.Contains("public void OnPresented(HostLibrary.Presented row) => _rowsCome |= _back.Shown(row.Sequence);", StringComparison.Ordinal), "the rows do not wait for the screen");
        K2P4InOrder(K2P4Body(panel, "private void Activate()"), "the solver's press", ".SetProgram(", "Follow();", "Placed();", "_active[candidate.Module] = candidate.Document;", "Register(candidate.Module, candidate.Entries)", "_saved.Activated(");
        string back = K2P4Body(panel, "private sealed class BackHost(EditorPanel panel) : IScriptsBackHost") + come + K2P4Body(panel, "private void Placed()") + K2P4Body(panel, "private TextFound ReadBack(TextAsk ask)");
        foreach (string never in new[] { "Invoke(", "_code", "_ask", "SetProgram(", "ProgramText(", "_library.Activate(_editor", "Read(_editor" }) Check(!back.Contains(never, StringComparison.Ordinal), "the way back does " + never);
    }

    private static void K2BackIsSaidInOneLine()
    {
        ScriptBack Of(string module, string? why = null) => new(K2BackVersion(module), why);
        Equal(ScriptsBack.Line(new[] { Of("a"), Of("b") }), "Active again: a, b"); Equal(ScriptsBack.Line(new[] { Of("a"), Of("b", "1 mistake") }), "Active again: a. b is not active any more: 1 mistake. Activate it again");
        Equal(ScriptsBack.Line(new[] { Of("a", "x"), Of("b", "y") }), "2 scripts are not active any more: the Console says why");
        Sequence(ScriptsBack.Lines(new[] { Of("a"), Of("b", "1 mistake") }), new[] { $"a is active again: the version of {K2BackVersion("a").Digest[..12]}", "b is not active any more: 1 mistake" });
    }
}
