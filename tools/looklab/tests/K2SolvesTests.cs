using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 18: the list of the user's solves in the window. The host's half of each "never" of its brief is in
// renderer/bridge/host/tests/solves.rs; here is what the list makes of the host's answers (Model/SolveList.cs) and what
// session.resume does with them (SessionLifecycle.cs). What only a real window shows is not here. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SolvesTests() => new (string, Action)[]
    {
        (nameof(K2SolvesEveryFolderStandsInTheList), K2SolvesEveryFolderStandsInTheList),
        (nameof(K2SolvesTheListSaysOnlyWhatWasRead), K2SolvesTheListSaysOnlyWhatWasRead),
        (nameof(K2SolvesAFolderStaysWithTheWindow), K2SolvesAFolderStaysWithTheWindow),
        (nameof(K2SolvesOnePageIsAskedForAtATime), K2SolvesOnePageIsAskedForAtATime),
        (nameof(K2SolvesPracticeCopiesStandApart), K2SolvesPracticeCopiesStandApart),
        (nameof(K2SolvesResumeWithoutAFolderShowsTheList), K2SolvesResumeWithoutAFolderShowsTheList),
        (nameof(K2SolvesAnEntryRunsAsItsFolder), K2SolvesAnEntryRunsAsItsFolder),
        (nameof(K2SolvesAnEntrySaysWhereItIsFinished), K2SolvesAnEntrySaysWhereItIsFinished),
    };

    private const string K2SolvesRoot = @"C:\Users\someone\Sessions\";
    private static readonly string K2SolvesLong = new('a', 56);
    // 2026-12-24 10:00 in UTC.
    private const long K2SolvesTime = 1_798_106_400_000;

    // One entry, as the host writes it.
    private static object K2SolvesEntry(string name, string? why = null, bool? practice = false, string? puzzle = "jumble-off", bool open = false, long? written = K2SolvesTime, long size = 52_400_000, object? stands = null, bool noted = true) =>
        new { folder = K2SolvesRoot + name, written, size, practice = why == null ? practice : null, puzzle = why == null ? puzzle : null, open = why == null ? open : (bool?)null, why, @checked = why == null, whole = (object?)null, stands = why != null || !noted ? null : stands ?? new { finished = false, line = (long?)null, name = (string?)null, after = (long?)null } };

    // The host's answer to what the list asks for now.
    private static string K2SolvesPage(SolveFolders list, int total, params object[] solves)
    {
        JsonElement asked = JsonDocument.Parse(list.Request!).RootElement;
        return JsonSerializer.Serialize(new { version = 1, look = asked.GetProperty("look").GetInt64(), status = "ready", from = asked.GetProperty("from").GetInt64(), total, solves });
    }

    private static SolveFolders K2SolvesList(params object[] solves)
    {
        var list = new SolveFolders(); list.Look(); list.Take(K2SolvesPage(list, solves.Length, solves));
        return list;
    }

    private static string K2SolvesWords(SolveFolders list, string name, string? here = null) => SolveFolders.Words(list.Solves.Single(solve => solve.Name == name), here, TimeZoneInfo.Utc);

    // Never 2: whatever is wrong with a folder, it stands in the list with a reason in plain words, and so do the others.
    // P3.30: finished, on which line where that is another one, and not known where no note says it. Nothing says "not finished".
    private static void K2SolvesAnEntrySaysWhereItIsFinished()
    {
        object on(string? name, long? after) => new { finished = true, line = (long?)118, name, after };
        SolveFolders list = K2SolvesList(K2SolvesEntry("here", stands: new { finished = true, line = (long?)null, name = (string?)null, after = (long?)null }), K2SolvesEntry("named", stands: on("other corner", 96)), K2SolvesEntry("unnamed", stands: on(null, 96)), K2SolvesEntry("open"), K2SolvesEntry("old", noted: false), K2SolvesEntry("bad", "missing"));
        string said(string name, string? here = null) => K2SolvesWords(list, name, here)["2026-12-24 10:00, Standard, 50 MB, ".Length..];
        Equal(said("here"), "here, finished"); Equal(said("named"), "named, finished on the line \u201cother corner\u201d"); Equal(said("unnamed"), "unnamed, finished on a line from step 96"); Equal(said("open"), "open"); Equal(said("old"), "old, finished: not known");
        // The open solve of this window says itself how it stands, and what does not open has its own reason.
        Equal(said("old", K2SolvesRoot + "old"), "old"); Equal(K2SolvesWords(list, "bad").Split(", ")[^1], "its journal is missing"); Check(list.Solves.All(one => !K2SolvesWords(list, one.Name).Contains("not finished", StringComparison.Ordinal)), "a solve is called not finished");
    }

    private static void K2SolvesEveryFolderStandsInTheList()
    {
        string host = Repo("renderer/bridge/host/src/solves.rs");
        string[] codes = Regex.Matches(host, "(?:Err|ok_or|map_err)\\((?:\\|_\\| )?\"([a-z]+)\"\\)|DAMAGED: &str = \"([a-z]+)\"").Select(m => m.Groups[1].Value + m.Groups[2].Value).Distinct().OrderBy(code => code, StringComparer.Ordinal).ToArray();
        Sequence(codes, new[] { "damaged", "link", "missing", "other", "unfinished", "unread", "version" }, "the host has other reasons");
        string[] all = codes.Append("something new").ToArray();
        SolveFolders list = K2SolvesList(all.Select((why, n) => K2SolvesEntry("bad" + n, why)).Append(K2SolvesEntry("good")).ToArray());
        Sequence(list.Solves.Select(solve => solve.Name), all.Select((_, n) => "bad" + n).Append("good")); Equal((list.Why, list.Left), (null, 0));
        string[] said = all.Select((_, n) => K2SolvesWords(list, "bad" + n)).Select(words => words.Split(", ")[^1]).ToArray();
        Equal(said.Distinct().Count(), all.Length, "two reasons are the same words: " + string.Join(" | ", said));
        foreach (string words in said) Check(words.Contains(' ') && !words.Contains("bad", StringComparison.Ordinal), "a reason is not in plain words: " + words);
        Check(list.Solves.All(solve => solve.Opens == (solve.Name == "good") && !solve.Rescues), "a folder that is no solve can be pressed");
        // A folder without a time, and a puzzle that a later host names, stop nothing.
        list = K2SolvesList(K2SolvesEntry("no time", written: null), K2SolvesEntry("new puzzle", puzzle: "a third"));
        Equal(K2SolvesWords(list, "no time"), "Standard, 50 MB, no time"); Equal(K2SolvesWords(list, "new puzzle"), "2026-12-24 10:00, 50 MB, new puzzle");
        // An answer that does not read, and the host's refusal, are said, and what was there stays.
        foreach (string broken in new[] { "", "{}", "[]", """{"status":"ready","look":2}""" })
        {
            list = K2SolvesList(K2SolvesEntry("one")); list.Take("late"); Equal((list.Why, list.Solves.Count), (null, 1), "an answer that nobody waits for");
            list.Look(); list.Take(broken); Check(list.Why is { Length: > 0 } && list.Request == null, "the list waits on after: " + broken);
        }
        list.Look(); Equal(list.Why, null); list.Refused("the folder of the solves does not read"); Equal((list.Why, list.Request), ("the folder of the solves does not read", null));
    }

    // Never 4: a row says when, which puzzle, how large, which one, whether it stands open, and where it stands finished. Nothing says how far it is else.
    private static void K2SolvesTheListSaysOnlyWhatWasRead()
    {
        string name = "0123abcd" + K2SolvesLong;
        SolveFolders list = K2SolvesList(K2SolvesEntry(name), K2SolvesEntry("two", puzzle: "jumble-on", open: true, size: 900), K2SolvesEntry("three", puzzle: null, size: 1_048_576));
        Equal(K2SolvesWords(list, name), "2026-12-24 10:00, Standard, 50 MB, 0123abcd"); Equal(K2SolvesWords(list, "three"), "2026-12-24 10:00, 1 MB, three");
        Equal(K2SolvesWords(list, "two"), "2026-12-24 10:00, Jumbling, 1 KB, two, open in another window"); Equal(K2SolvesWords(list, "two", K2SolvesRoot + "two"), "2026-12-24 10:00, Jumbling, 1 KB, two, open in this window");
        // A time is the solver's own clock.
        Equal(SolveFolders.Words(list.Solves[0], null, TimeZoneInfo.CreateCustomTimeZone("x", TimeSpan.FromHours(9), "x", "x")).Split(", ")[0], "2026-12-24 19:00");
        Sequence(typeof(ListedSolve).GetProperties().Select(one => one.Name).Where(one => one != "EqualityContract").OrderBy(one => one, StringComparer.Ordinal), new[] { "Checked", "Copy", "Folder", "InUse", "Name", "Opens", "Practice", "Puzzle", "Rescues", "Size", "Stands", "Whole", "Why", "Written" }, "an entry keeps something else");
        string shown = Repo("tools/looklab/app/Chrome/Model/SolveList.cs") + Repo("tools/looklab/app/Chrome/Ui/SolveListPanel.cs");
        foreach (Match words in Regex.Matches(shown.Replace("its creation was not finished", "").Replace("\"unfinished\"", "").Replace("\"finished\"", "").Replace("\"finished: not known\"", ""), "\"([^\"]*)\"")) Check(!Regex.IsMatch(words.Value, "solved|finish|progress|turns|percent|%", RegexOptions.IgnoreCase), "the list says how far a solve is: " + words.Value);
    }

    // Never 5: what is shown, said or repeated of a row is a name. The folder is only in the request to the host.
    private static void K2SolvesAFolderStaysWithTheWindow()
    {
        SolveFolders list = K2SolvesList(K2SolvesEntry("one"), K2SolvesEntry("two", "damaged"));
        foreach (ListedSolve solve in list.Solves) Check(!SolveFolders.Words(solve, null, TimeZoneInfo.Utc).Contains('\\') && !solve.Name.Contains('\\') && !solve.ToString().Contains("someone", StringComparison.Ordinal), "a row shows its folder: " + solve);
        // A folder that the solver picks has a name too, and it is that folder's until the next look.
        Equal(list.Pick(@"D:\kept\one\"), "one"); Equal((list.Folder("one"), list.Folder("two"), list.Folder("three")), (@"D:\kept\one\", K2SolvesRoot + "two", null));
        Equal(list.Pick("/mnt/kept/three"), "three"); Equal((list.Folder("three"), list.Folder("one")), ("/mnt/kept/three", K2SolvesRoot + "one"));
        list.Look(); Equal(list.Folder("three"), null);
        // The solve that the window had open before has a way back, wherever its folder is, and no solve open is no solve before.
        Equal(list.Before, null); list.Stands(null); list.Stands(@"D:\kept\one"); list.Stands(@"D:\kept\one"); Equal(list.Before, null, "a solve is its own way back");
        list.Stands(null); list.Stands(K2SolvesRoot + "new"); Equal(list.Before, @"D:\kept\one"); list.Look(); Equal(list.Before, @"D:\kept\one", "a look forgets the way back");
        Equal((list.Pick(list.Before!), list.Folder("one")), ("one", @"D:\kept\one")); list.Stands(@"D:\kept\one"); Equal(list.Before, K2SolvesRoot + "new");
        // The adapter runs a row with a name alone and writes nothing down.
        string adapter = Repo(K2P2Source + "ShellAdapters.Solves.cs"), panel = Repo("tools/looklab/app/Chrome/Ui/SolveListPanel.cs");
        Sequence(Regex.Matches(adapter, @"seat\.Run\(([^;]*)\);").Select(m => m.Groups[1].Value), new[] { "SessionLifecycle.Resume, name, UserEvent.Click(\"solve list\")" }, "a row is run with something else");
        Check(!Regex.IsMatch(adapter + panel, @"GD\.|Console\.|EventLog|File\.(Write|Append)"), "the list writes something down"); Check(!panel.Contains(".Folder", StringComparison.Ordinal), "the list draws a folder");
    }

    // Never 6: the window asks for one page at a time, and only while the list is open. Each look is a new one for the host.
    private static void K2SolvesOnePageIsAskedForAtATime()
    {
        var list = new SolveFolders(); int changes = 0; list.Changed += () => changes++;
        Equal(list.Request, null, "the list looks before anybody asked for it");
        list.Look(); string first = list.Request!; Equal(JsonDocument.Parse(first).RootElement.EnumerateObject().Select(one => one.Name).Order().Aggregate((a, b) => a + " " + b), "from look");
        // The host is still at it: the same request goes again, and nothing is drawn anew.
        int before = changes; long look = JsonDocument.Parse(first).RootElement.GetProperty("look").GetInt64();
        list.Take(JsonSerializer.Serialize(new { version = 1, look, status = "pending" })); Equal((list.Request, changes), (first, before));
        object[] page(int from, int count) => Enumerable.Range(from, count).Select(n => K2SolvesEntry("s" + n)).ToArray();
        string late = K2SolvesPage(list, 9, page(500, 1));
        list.Take(K2SolvesPage(list, 120, page(0, 50))); Equal((list.Solves.Count, list.Left, list.Request), (50, 70, null)); Equal(changes, before + 1);
        list.More(); Equal(JsonDocument.Parse(list.Request!).RootElement.GetProperty("from").GetInt32(), 50); list.Take(late); Equal(list.Solves.Count, 50, "a page is taken twice");
        list.Take(K2SolvesPage(list, 120, page(50, 50))); list.More(); list.Take(K2SolvesPage(list, 120, page(100, 20))); Equal((list.Solves.Count, list.Left), (120, 0)); Sequence(list.Solves.Select(solve => solve.Name), Enumerable.Range(0, 120).Select(n => "s" + n));
        list.More(); Equal(list.Request, null, "it asks for more than there is");
        list.Look(); Equal((list.Solves.Count, list.Left), (0, 0)); Check(JsonDocument.Parse(list.Request!).RootElement.GetProperty("look").GetInt64() != look, "the second look shows what the first one found"); list.Take(late); Equal(list.Solves.Count, 0, "an answer to an earlier look is shown");
        // A page that is empty before the end leaves nothing to ask for, so the window does not go round for ever.
        list.Take(K2SolvesPage(list, 5)); Equal((list.Left, list.Request), (0, null));
        string step = Repo(K2P2Source + "ShellAdapters.Solves.cs").Split("public void Step(ulong adopted)")[1].Split("\n    }\n")[0];
        Check(Regex.IsMatch(step, @"^\s*\{\s*_solves\.Stands\(ShellAdapters\.Lifecycle\.Folder\);\s*if \(_panel is not \{ IsOpen: true \} \|\| [^;]*\) return;") && Regex.Matches(step, @"library\.SolveList\(").Count == 1 && !Regex.IsMatch(step, @"\b(while|for|foreach)\b"), "a frame waits for the list, or asks while it is closed");
    }

    // The practice copies stand below the solves, in the host's order: by what the journal says, or by the name where it says nothing.
    private static void K2SolvesPracticeCopiesStandApart()
    {
        SolveFolders list = K2SolvesList(K2SolvesEntry("mine", practice: true), K2SolvesEntry("one"), K2SolvesEntry("two", "missing"), K2SolvesEntry("one-practice-2", "damaged"), K2SolvesEntry("practice-1", practice: true), K2SolvesEntry("the-practice-3", practice: false));
        Sequence(list.Solves.Where(solve => solve.Copy).Select(solve => solve.Name), new[] { "mine", "one-practice-2", "practice-1" }); Equal(K2SolvesWords(K2SolvesList(K2SolvesEntry("0123abcd" + K2SolvesLong + "-practice-2", practice: true)), "0123abcd" + K2SolvesLong + "-practice-2").Split(", ")[^1], "0123abcd-practice-2");
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveListPanel.cs"); K2P4InOrder(panel, "the list", "column.AddChild(solves)", "column.AddChild(copiesTitle)", "column.AddChild(copies)");
    }

    // session.resume alone: the list, at the solver's own key or click. Where the row cannot run, it says so as before.
    private static void K2SolvesResumeWithoutAFolderShowsTheList()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Reason(SessionLifecycle.Resume, null), SessionLifecycle.NeedsFolder);
        life.Listed = _ => null; int asked = host.Rows.Count;
        foreach (string? given in new[] { null, "", " " })
        {
            Equal(life.Reason(SessionLifecycle.Resume, given), null); Equal(life.Run(SessionLifecycle.Resume, given, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Listed));
            Equal(life.Run(SessionLifecycle.Resume, given, null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly), "a script opens the list");
        }
        Equal((host.Rows.Count, life.Question), (asked, null), "the list asks for something");
        var measured = new SessionLifecycle(host, "menu") { Listed = _ => null }; measured.Begins(true, "run"); Equal(measured.Reason(SessionLifecycle.Resume, null), SessionLifecycle.MeasuredRun);
        var copy = new SessionLifecycle(host, "menu") { Listed = _ => null, CopyWindow = true }; Equal(copy.Reason(SessionLifecycle.Resume, null), SessionLifecycle.CopysWindow);
        // The window: the lifecycle opens the panel, and the solve that stands open is marked by its folder.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"); Check(Regex.IsMatch(adapter, @"case SolveEnd\.Listed:\s*ShellAdapters\.Solves\.Show\(\);\s*break;"), "the row shows nothing");
        Check(adapter.Contains("lifecycle.Listed = ShellAdapters.Solves.Folder;", StringComparison.Ordinal), "the row does not know the list's names"); Check(Repo(K2P2Source + "ShellAdapters.cs").Contains(", Solves", StringComparison.Ordinal), "the shell does not know the package");
    }

    // An entry is what its folder typed after the row is, with the question about unsaved texts, which names it as the list does.
    private static void K2SolvesAnEntryRunsAsItsFolder()
    {
        var window = new K2P2Window(); SolveFolders list = K2SolvesList(K2SolvesEntry("two"), K2SolvesEntry("three")); window.Life.Listed = list.Folder;
        Equal(window.Asks(SessionLifecycle.Resume, "two"), new SolveCall(SolveEnd.Switched)); Equal((window.Host.Arg("session"), window.Life.Folder), (K2SolvesRoot + "two", K2SolvesRoot + "two"));
        string id = window.Text("let a = 1;"); Equal(window.Asks(SessionLifecycle.Resume, "three"), new SolveCall(SolveEnd.Asked)); Sequence(window.Life.Question!.Lines, new[] { "three" }); Sequence(window.Named, new[] { (id, (string?)"let a = 1;") });
        int sent = window.Host.Rows.Count; Equal(window.Yes(SessionLifecycle.Resume), new SolveCall(SolveEnd.Switched)); Equal((window.Host.Rows.Count, window.Host.Arg("session")), (sent + 1, K2SolvesRoot + "three"));
        // Any other argument is a folder, as before.
        Equal(window.Asks(SessionLifecycle.Resume, @"C:\solves\four"), new SolveCall(SolveEnd.Switched)); Equal(window.Host.Arg("session"), @"C:\solves\four");
    }
}
