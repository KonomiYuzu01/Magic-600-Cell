using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// W4: what a practice copy takes along. Each "never" of docs/progress/1.0/k2-round/W4.md that a window can break has its test here, against the
// rules of SessionLifecycle, PracticeWindow, CameAlong and OverlaySession, with the hosts of K2PracticeTests and K2C1Tests. That a change in the
// copy stays there, and that a stranger's script does not run without its consent, is the host's: renderer/bridge/host/tests/openings/.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ComesAlongTests() => new (string, Action)[]
    {
        (nameof(K2AlongThePlainPressSaysNothingOfThings), K2AlongThePlainPressSaysNothingOfThings),
        (nameof(K2AlongTheCopyIsMadeWithTheSwitchesOfTheSheet), K2AlongTheCopyIsMadeWithTheSwitchesOfTheSheet),
        (nameof(K2AlongARefusalLeavesNothing), K2AlongARefusalLeavesNothing),
        (nameof(K2AlongWhatStayedIsAlwaysSaid), K2AlongWhatStayedIsAlwaysSaid),
        (nameof(K2AlongTheLineReadsAsWritten), K2AlongTheLineReadsAsWritten),
        (nameof(K2AlongEveryKindOfTheHostHasWords), K2AlongEveryKindOfTheHostHasWords),
        (nameof(K2AlongNothingStrangeStopsTheCopy), K2AlongNothingStrangeStopsTheCopy),
        (nameof(K2AlongBusyIsNoFault), K2AlongBusyIsNoFault),
        (nameof(K2AlongACopyThatDoesNotOpenIsKept), K2AlongACopyThatDoesNotOpenIsKept),
        (nameof(K2AlongTheLineBelongsToItsSolve), K2AlongTheLineBelongsToItsSolve),
    };

    private static bool K2AlongSends(K2PracticeDesk desk) => desk.Copies.Last.TryGetProperty("things", out _);
    private static SolveCall K2AlongPress(K2PracticeDesk desk, params string[] left) => desk.Life.Run(SessionLifecycle.Practice, TakeAlong.Argument(left), UserEvent.Click("practice sheet"));

    // W4.1, W4.4: the first button, a program and the finder's row send no word of it, also after a press that left something out.
    private static void K2AlongThePlainPressSaysNothingOfThings()
    {
        using var desk = new K2PracticeDesk(); desk.Press(); Check(!K2AlongSends(desk), "the plain press says something of the things"); desk.Steps(); desk.Started[^1].Ended = 0; desk.Steps();
        Equal(K2AlongPress(desk, "scripts"), new SolveCall(SolveEnd.Beside)); Check(K2AlongSends(desk), "the choice is not sent"); desk.Steps(); desk.Started[^1].Ended = 0; desk.Steps();
        desk.Press(); Check(!K2AlongSends(desk), "the last choice is remembered");
        Equal(TakeAlong.Argument(Array.Empty<string>()), null, "all on is a choice"); Equal(desk.Life.Question, null);
        // A program without the solver's press makes no copy this way either.
        Equal(desk.Life.Run(SessionLifecycle.Practice, TakeAlong.Argument(new[] { "keys" }), null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly));
    }

    // Never 5: the copy is made with just the switches of the sheet. W4.4: only what is switched off is sent, by the host's own names.
    private static void K2AlongTheCopyIsMadeWithTheSwitchesOfTheSheet()
    {
        string[] kinds = TakeAlong.Switches.Select(one => one.Kind).ToArray(); string rust = Repo("renderer/bridge/host/src/lifecycle/things.rs").Split("pub(super) fn taken(")[1].Split("\n}")[0];
        Sequence(kinds, Regex.Matches(rust, "\"([a-z]+)\" => &mut kinds").Select(m => m.Groups[1].Value), "the sheet has other kinds than the host");
        for (int mask = 1; mask < 32; mask++)
        {
            string[] off = kinds.Where((_, at) => (mask >> at & 1) == 1).ToArray(); using var desk = new K2PracticeDesk(); Equal(K2AlongPress(desk, off).End, SolveEnd.Beside);
            JsonElement args = desk.Copies.Last, things = args.GetProperty("things"); Sequence(things.EnumerateObject().Select(one => one.Name), off); Check(things.EnumerateObject().All(one => one.Value.ValueKind == JsonValueKind.False), "a kind that comes is sent");
            Equal((args.GetProperty("open").GetBoolean(), args.TryGetProperty("fixture", out _)), (false, false), "things beside a fixture");
        }
        // A level's fixture is a path, whatever its name, and never goes with things.
        foreach (string path in new[] { "fixture.json", "/levels/without keys/fixture.json", @"C:\without\fixture.json" }) Equal(TakeAlong.Left(path), null, path);
    }

    // W4.5, never 5: a refusal says the host's sentence; there is no folder, no window, and the sheet is told why.
    private static void K2AlongARefusalLeavesNothing()
    {
        foreach (string why in new[] { "`things` has no kind `tiles`", "`keys` must be true or false", "`things` are those of the open solve: a fixture has none" })
        {
            using var desk = new K2PracticeDesk(); desk.Copies.Refuses = why; Equal(K2AlongPress(desk, "keys", "tiles"), new SolveCall(SolveEnd.Refused, why)); desk.Steps();
            Equal((desk.Beside.Refusal, desk.Beside.At, desk.Started.Count, Directory.Exists(desk.Copy(1))), (why, CopyAt.None, 0, false)); desk.Copies.Refuses = null; Equal(K2AlongPress(desk, "keys").End, SolveEnd.Beside); Equal(desk.Beside.Refusal, null);
        }
    }

    private static CameAlong K2Along(string things) => CameAlong.Read(JsonDocument.Parse("{\"things\":" + things + "}").RootElement)!;
    private static string K2Stayed(string kind, long count, string reason, string why, params string[] names) => $$"""{"count":{{count}},"kind":{{JsonSerializer.Serialize(kind)}},"names":{{JsonSerializer.Serialize(names)}},"reason":{{JsonSerializer.Serialize(reason)}},"why":{{JsonSerializer.Serialize(why)}}}""";

    // Never 1: whatever stayed, of every kind, for every reason and with every number, stands in the list with its reason, and the line says it or how many more there are.
    private static void K2AlongWhatStayedIsAlwaysSaid()
    {
        string[] kinds = CameAlong.Known.Append("a_new_kind").Append("").ToArray(), reasons = { "unusable", "safe_mode", "of_the_solve", "left_out", "a_new_reason", "" };
        foreach (string kind in kinds) foreach (string reason in reasons) foreach (long count in new long[] { 0, 1, 7 })
        {
            CameAlong one = K2Along($$"""{"came":[],"stayed":[{{K2Stayed(kind, count, reason, "the reason why", "first", "second")}}]}"""); AlongRow row = one.Rows.Single();
            Check(row is { Stays: true, Words.Length: > 0, Names: "first, second", Why: "the reason why" }, $"{kind}, {reason}, {count}: {row}"); Check(count < 2 || !row.Words.Any(char.IsDigit) || row.Words.Contains('7'), row.Words);
            Check(one.Line.StartsWith(CameAlong.Nothing + " Stayed: ", StringComparison.Ordinal) && one.Line.Contains("the reason why", StringComparison.Ordinal), one.Line); Check(!row.Words.Contains('#') && !one.Line.Contains('#'), one.Line); if (count == 0) Check(!one.Line.Any(char.IsDigit), one.Line);
        }
        // Many: two are said, and the number of the rest; each is in the list.
        CameAlong many = K2Along("{\"came\":[],\"stayed\":[" + string.Join(",", reasons.Select((reason, at) => K2Stayed("script", at + 1, reason, "why " + at))) + "]}"); Equal(many.Rows.Count, reasons.Length);
        Equal(many.Line, "Nothing came along. Stayed: 1 script (why 0), 2 scripts (why 1), and 4 more.");
        Sequence(many.Rows.Select(row => row.Why), new[] { "why 0", "why 1", "why 4", "why 5", "why 2", "why 3" }, "the order is not: what does not read, safe mode, what belongs to the solve, what was left out");
    }

    // W4.6: the line as the package writes it.
    private static void K2AlongTheLineReadsAsWritten()
    {
        Equal(K2Along("""{"came":[{"count":12,"kind":"macro"},{"count":3,"kind":"script"}],"stayed":[""" + K2Stayed("script", 1, "unusable", "its file is not there", "tools/away.6cs") + "]}").Line, "12 macros, 3 scripts. Stayed: 1 script (its file is not there).");
        Equal(K2Along("""{"came":[{"count":2,"kind":"script"},{"count":1,"kind":"theme"},{"count":4,"kind":"key_binding"},{"count":1,"kind":"set"},{"count":1,"kind":"macro"},{"count":0,"kind":"named_layout"},{"count":9,"kind":"macro_note"}],"stayed":[]}""").Line, "1 macro, 1 set, 4 keys of your own, 2 scripts.");
        Equal(K2Along("""{"came":[{"count":3,"kind":"theme"}],"stayed":[]}""").Line, "The look."); Equal(K2Along("""{"came":[],"stayed":[]}""").Line, "Nothing came along.");
        Equal(K2Along("""{"came":[{"count":1,"kind":"macro"}],"stayed":[""" + K2Stayed("customisations", 0, "safe_mode", "safe mode does not read your customisations, so the copy begins with the built-in ones") + "]}").Line, "1 macro. Stayed: safe mode does not read your customisations, so the copy begins with the built-in ones.");
        Equal(K2Along("""{"came":[],"stayed":[""" + K2Stayed("macro", 2, "left_out", "it was left out") + "]}").Line, "Nothing came along. Stayed: 2 macros (it was left out).");
        // The sheet, in the words of the package.
        Sequence(TakeAlong.Switches.Select(one => one.Words), new[] { "Macros, with their notes, tiles and sockets", "Sets and filters", "Keys, with the grip map", "Layouts, with parts moved by hand", "Scripts, with active versions, values, own modules and consents" });
        Check(TakeAlong.Never.Contains("contact classes of Jumble", StringComparison.Ordinal) && TakeAlong.Always.Contains("each set that a lock needs", StringComparison.Ordinal), "the sheet does not say what no switch changes");
    }

    // W4.7: every name that the host can give a kind has its words here, and each word is a name of the host's.
    private static void K2AlongEveryKindOfTheHostHasWords()
    {
        string things = Repo("renderer/bridge/host/src/lifecycle/things.rs"), scripts = Repo("renderer/bridge/host/src/lifecycle/things/scripts.rs"), practice = Repo("renderer/bridge/host/src/overlay/practice.rs");
        var host = Regex.Matches(things.Split("fn name_of(")[1].Split("\n}")[0], "=> \"([a-z_]+)\"").Select(m => m.Groups[1].Value).ToHashSet(StringComparer.Ordinal); int layer = host.Count; Check(layer >= 14, "things.rs names its kinds another way");
        foreach (string source in new[] { things, scripts, practice }) foreach (string kind in CameAlong.Known) if (source.Contains("\"" + kind + "\"", StringComparison.Ordinal)) host.Add(kind);
        Sequence(CameAlong.Known.OrderBy(one => one, StringComparer.Ordinal), host.OrderBy(one => one, StringComparer.Ordinal));
        foreach (string source in new[] { things, scripts, practice }) foreach (Match named in Regex.Matches(source, "(?:stays\\(\"|kind\\(\\(\"|, \"|\\(\")([a-z]+_[a-z_]+)\"")) if (named.Groups[1].Value is not ("left_out" or "of_the_solve" or "safe_mode")) Check(CameAlong.Known.Contains(named.Groups[1].Value), named.Groups[1].Value + " has no words");
    }

    // Never 6: an unknown kind, a number of 0, no number, a wrong form or no word of the things at all: the copy opens.
    private static void K2AlongNothingStrangeStopsTheCopy()
    {
        foreach (string? things in new[] { null, "null", "[]", "{}", """{"came":null,"stayed":7}""", """{"came":[7,null,{"kind":"macro"},{"count":-3,"kind":"set"},{"count":"2","kind":"set"},{"count":5,"kind":"from_tomorrow"}],"stayed":[null,{},{"kind":3,"names":{}},{"count":1e99,"kind":"script","names":[1,"a"],"reason":null}]}""" })
        {
            using var desk = new K2PracticeDesk(); desk.Copies.Things = things; desk.Opens(); Equal((desk.Beside.At, desk.Said.Count), (CopyAt.Open, 0), things ?? "no things"); CameAlong? along = desk.Beside.Along(desk.Life.Open, false); Equal(along == null, things is null or "null" or "[]", things ?? "no things");
            if (things?.Contains("tomorrow", StringComparison.Ordinal) == true) { Equal(along!.Rows.Count(row => row.Stays), 4, "what does not read is left out of the list"); Check(along.Rows.Any(row => row.Words == "5 from_tomorrow"), "a kind of a later host is not named"); Check(along.Line.Contains("and 2 more", StringComparison.Ordinal), along.Line); }
        }
    }

    // Never 4 and 8: busy once, twice or for a hundred looks says nothing, and no second copy is made.
    private static void K2AlongBusyIsNoFault()
    {
        foreach (int busy in new[] { 1, 2, 100 })
        {
            using var desk = new K2PracticeDesk(); (desk.Copies.Busy, desk.Copies.Places) = (busy, true); K2AlongPress(desk, "filters"); desk.Steps(busy * 10); Equal((desk.Beside.At, desk.Said.Count, desk.Started.Count, desk.Copies.Requests.Count), (CopyAt.Making, 0, 0, 1), "busy " + busy);
            Equal(desk.Life.Reason(SessionLifecycle.Reset, null), null, "the solve waits for the copy"); desk.Steps(10); Equal((desk.Beside.At, desk.Said.Count, desk.Started.Count, desk.Copies.Requests.Count), (CopyAt.Open, 0, 1, 1));
        }
    }

    // W4.13: a copy that has its place stays there when the job ends, the program goes or its window does not start, and one line says under which name.
    private static void K2AlongACopyThatDoesNotOpenIsKept()
    {
        using var stopped = new K2PracticeDesk(); (stopped.Copies.Busy, stopped.Copies.Places, stopped.Copies.Breaks) = (1, true, "KN7:cancelled.by_user: the opening was stopped"); stopped.Press(); stopped.Steps();
        Equal(stopped.Said.Single(), "The practice copy did not open: the opening was stopped. The practice copy is kept as one-practice-1"); Equal(stopped.Beside.Back(stopped.Life.Open, false), PracticeWindow.AgainWords); stopped.Copies.Breaks = null;
        Equal(stopped.Life.Run(SessionLifecycle.Practice, SessionLifecycle.AgainArgument, UserEvent.Click("practice line")), new SolveCall(SolveEnd.Beside)); Equal((stopped.Started.Single().Of("M600_SESSION_DIR"), stopped.Copies.Requests.Count), (stopped.Copy(1), 1), "the kept copy is made again");
        // One that got no place is not promised.
        using var none = new K2PracticeDesk(); none.Copies.Breaks = "KN4:resource_limit.disk_full: the disk is full"; none.Press(); none.Steps(); Equal(none.Said.Single(), "The practice copy did not open: the disk is full"); Equal(none.Beside.Back(none.Life.Open, false), null);
        // The window goes while the copy is made.
        using var goes = new K2PracticeDesk(); (goes.Copies.Busy, goes.Copies.Places) = (9, true); goes.Press(); goes.Beside.Goes(); Equal(goes.Said.Count, 0, "a copy without a place is said"); goes.Steps(10); goes.Beside.Goes(); Equal(goes.Said.Single(), "The practice copy is kept as one-practice-1");
    }

    // W4.7: the line and the list stand while the copy is open beside its own solve, also when it is opened again, and never for another copy.
    private static void K2AlongTheLineBelongsToItsSolve()
    {
        using var desk = new K2PracticeDesk(); desk.Copies.Things = """{"came":[{"count":2,"kind":"macro"}],"stayed":[]}"""; string? Line() => desk.Beside.Along(desk.Life.Open, false)?.Line; Equal(Line(), null); desk.Opens(); Equal(Line(), "2 macros.");
        desk.Host.Opens(Path.Combine(desk.Temp.Path, "two"), "s9"); desk.Life.Follow(); Equal(Line(), null, "the line stands beside another solve"); desk.Host.Opens(desk.Solve, "s1"); desk.Life.Follow(); Equal(Line(), "2 macros.");
        desk.Started[^1].Ended = 0; desk.Steps(); Equal(Line(), null, "the copy is closed"); desk.Again(); Equal(Line(), "2 macros."); desk.Started[^1].Ended = 0; desk.Steps();
        // The next copy of an older host says nothing, and the earlier line does not stand for it.
        desk.Copies.Things = null; desk.Opens(); Equal(Line(), null, "the line is of an earlier copy");
    }
}
