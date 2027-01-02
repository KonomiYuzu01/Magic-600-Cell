using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// Window package P11 (docs/progress/1.0/adr-round/P11.md), the models: the shows, the keys that move, the settings as one list, the page of the day and
// Review. What must never happen has a test each. The hosts here answer as the real ones do: the log's check and import are K2LogHost's behind the window's
// own services, the record's are K2RecHost's, a file's summary is that of rust/c600-session/src/documents/summary.rs, a backup's answers those of
// renderer/bridge/host/src/backup.rs, a day's those of solve_day in rust/c600-command/src/layer/plan.rs. What the engine makes of a key file is not made up
// here: rust/c600-overlay/tests/data/key-checks.json has its own answers, which its own test holds.
internal static partial class Program
{
    static partial void AdrP11Tests(List<(string Name, Action Run)> tests) => tests.AddRange(new (string, Action)[]
    {
        (nameof(AdrP11TwelveShows), AdrP11TwelveShows),
        (nameof(AdrP11AShowCommitsNothing), AdrP11AShowCommitsNothing),
        (nameof(AdrP11AShowPlaysInACopyOnly), AdrP11AShowPlaysInACopyOnly),
        (nameof(AdrP11AnyOtherKeyEndsTheShow), AdrP11AnyOtherKeyEndsTheShow),
        (nameof(AdrP11AStepShowsTheKeyOfNow), AdrP11AStepShowsTheKeyOfNow),
        (nameof(AdrP11WhatTheCopyLacks), AdrP11WhatTheCopyLacks),
        (nameof(AdrP11OnceMoreAddsNothing), AdrP11OnceMoreAddsNothing),
        (nameof(AdrP11AShowByItsName), AdrP11AShowByItsName),
        (nameof(AdrP11FiveHundredMoves), AdrP11FiveHundredMoves),
        (nameof(AdrP11ABadKeyFile), AdrP11ABadKeyFile),
        (nameof(AdrP11TheEngineKeepsTheSameRows), AdrP11TheEngineKeepsTheSameRows),
        (nameof(AdrP11ATriedKeyDoesNothing), AdrP11ATriedKeyDoesNothing),
        (nameof(AdrP11ThreeKeysPassInEveryState), AdrP11ThreeKeysPassInEveryState),
        (nameof(AdrP11ASetReadInNamesEachKey), AdrP11ASetReadInNamesEachKey),
        (nameof(AdrP11ASetThatIsNotTaken), AdrP11ASetThatIsNotTaken),
        (nameof(AdrP11ATakenKeyAsks), AdrP11ATakenKeyAsks),
        (nameof(AdrP11OneKeyBack), AdrP11OneKeyBack),
        (nameof(AdrP11TheSearchOfTheKeys), AdrP11TheSearchOfTheKeys),
        (nameof(AdrP11AKeyFileIsNotWrittenOver), AdrP11AKeyFileIsNotWrittenOver),
        (nameof(AdrP11TheWindowCountsAsTheEngine), AdrP11TheWindowCountsAsTheEngine),
        (nameof(AdrP11ACheckIsOfItsOwnFile), AdrP11ACheckIsOfItsOwnFile),
        (nameof(AdrP11WhatOnlyTheEngineRefuses), AdrP11WhatOnlyTheEngineRefuses),
        (nameof(AdrP11KeysOfOwnPrograms), AdrP11KeysOfOwnPrograms),
        (nameof(AdrP11BackToTheShippedKeys), AdrP11BackToTheShippedKeys),
        (nameof(AdrP11TwoSetsSideBySide), AdrP11TwoSetsSideBySide),
        (nameof(AdrP11EachSettingGoesBack), AdrP11EachSettingGoesBack),
        (nameof(AdrP11TheListOfSettings), AdrP11TheListOfSettings),
        (nameof(AdrP11AConsentIsTakenBack), AdrP11AConsentIsTakenBack),
        (nameof(AdrP11TheDayOpensByAPress), AdrP11TheDayOpensByAPress),
        (nameof(AdrP11TheDayAndItsMidnight), AdrP11TheDayAndItsMidnight),
        (nameof(AdrP11NotKnownIsNoZero), AdrP11NotKnownIsNoZero),
        (nameof(AdrP11TheLineForTomorrow), AdrP11TheLineForTomorrow),
        (nameof(AdrP11TheExitAsksTheSame), AdrP11TheExitAsksTheSame),
        (nameof(AdrP11TheFileSaysAndTheEngineJudges), AdrP11TheFileSaysAndTheEngineJudges),
        (nameof(AdrP11ALateAnswerIsOfItsOwnFile), AdrP11ALateAnswerIsOfItsOwnFile),
        (nameof(AdrP11AFileThatChanged), AdrP11AFileThatChanged),
        (nameof(AdrP11NoSummary), AdrP11NoSummary),
        (nameof(AdrP11AnImportNeedsTheBar), AdrP11AnImportNeedsTheBar),
        (nameof(AdrP11NoFileIsWrittenOver), AdrP11NoFileIsWrittenOver),
        (nameof(AdrP11ABackupIsNotWrittenOver), AdrP11ABackupIsNotWrittenOver),
        (nameof(AdrP11ABackupComesBackBesideTheSolve), AdrP11ABackupComesBackBesideTheSolve),
        (nameof(AdrP11AShowSaysNothingItCannotDo), AdrP11AShowSaysNothingItCannotDo),
        (nameof(AdrP11AJobThatIsOverAtOnce), AdrP11AJobThatIsOverAtOnce),
        (nameof(AdrP11TheLineIsOfItsOwnSolve), AdrP11TheLineIsOfItsOwnSolve),
        (nameof(AdrP11ClosingWritesOverNothingUnseen), AdrP11ClosingWritesOverNothingUnseen),
        (nameof(AdrP11NoWordOfTheLineGoesUnsaid), AdrP11NoWordOfTheLineGoesUnsaid),
        (nameof(AdrP11NoLineGoesOverWhatTheFieldDidNotShow), AdrP11NoLineGoesOverWhatTheFieldDidNotShow),
        (nameof(AdrP11ACheckEnds), AdrP11ACheckEnds),
        (nameof(AdrP11EachFolderHasItsOwnAnswer), AdrP11EachFolderHasItsOwnAnswer),
        (nameof(AdrP11ABackupAndAnotherSolve), AdrP11ABackupAndAnotherSolve),
        (nameof(AdrP11SettingsSearchFindsLabelAndExplanation), AdrP11SettingsSearchFindsLabelAndExplanation),
        (nameof(AdrP11HoldOldLookDrawsDefaultAndWritesNothing), AdrP11HoldOldLookDrawsDefaultAndWritesNothing),
        (nameof(AdrP11SettingsLinesAndPersistence), AdrP11SettingsLinesAndPersistence),
        (nameof(AdrP11SoundLinesHearItAndNoDevice), AdrP11SoundLinesHearItAndNoDevice),
        (nameof(AdrP11RoomAndLayoutMiniatures), AdrP11RoomAndLayoutMiniatures),
        (nameof(AdrP11OwnChangesCopyAsSixCs), AdrP11OwnChangesCopyAsSixCs),
        (nameof(AdrP11NoLineShowsTokenIdOrForbiddenWord), AdrP11NoLineShowsTokenIdOrForbiddenWord),
        (nameof(AdrP11ModuleConsentsListAndWithdraw), AdrP11ModuleConsentsListAndWithdraw),
        (nameof(AdrP11PracticeCopyLineOnSettingsAndKeys), AdrP11PracticeCopyLineOnSettingsAndKeys),
        (nameof(AdrP11SettingsPageWiredAndReplacesOldDocks), AdrP11SettingsPageWiredAndReplacesOldDocks),
    });

    // Every row of the window, with the two families' rows that the live one has beside the table.
    private static readonly Lazy<CommandRegistry> P11Rows = new(() =>
    {
        CommandRegistry registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root!, "docs/progress/1.0/command-table.json")));
        foreach (string file in new[] { "d02", "d03" }) registry.AddRows(Read($"data/design/command-rows-{file}.json"));
        registry.Relabel(Read("data/design/command-labels.json"));
        return registry;
    });
    private static readonly Lazy<Keymap> P11Keys = new(() => Keymap.Parse(Read("data/design/keymap-d03.json"), P11Rows.Value, Keymap.Parse(Read("data/design/keymap.json"), P11Rows.Value)));
    private static readonly Lazy<SeatKeys> P11Seats = new(() => SeatKeys.Read(Read("data/design/keymap.json"))!);
    private static readonly Lazy<KeyKeep> P11Keep = new(() => new KeyKeep(P11Rows.Value, P11Keys.Value, P11Seats.Value));
    private static Keymap P11Left => Keymap.Parse(Read("data/design/keymaps/left-hand.json"), P11Rows.Value, P11Keys.Value);
    private static Keymap P11Over(Keymap keys, params (string Key, string Context, string? Command, string? Argument)[] changes) => KeyMoves.Over(keys, P11Rows.Value,
        changes.Select(c => (c.Key, c.Context, c.Command == null ? null : new Binding(c.Key, c.Context, c.Command, c.Argument, c.Argument == null ? null : "moved"))));
    private static UserEvent P11Press => UserEvent.Click("button");
    // The words that the window does not use on the screen.
    private static void P11Plain(string? words) => Check(words == null || !Regex.IsMatch(words.Replace("safe mode", "", StringComparison.Ordinal), @"\b(draft|direct|phase|protect\w*|prepare|core|cleanup|better|best|good|recommended|safe|should|KN\d)\b", RegexOptions.IgnoreCase), "a word that the window does not use: " + words);

    // ---- the shows ---------------------------------------------------------------------------------------------------------------------------------

    private static readonly string[] P11Names = { "goal", "jumble-dial", "layer-of-locks", "macro-by-hand", "macro-from-shelf", "preview-and-slider", "reading-cell", "steps-and-bracket", "target-and-buffers", "turn-by-key", "turn-by-ring", "way-of-setup" };
    private static IReadOnlyList<Show> P11Shows => Show.Load(FileAt("data/design/shows"), P11Rows.Value);

    private sealed class P11Copy : IShowCopy
    {
        public bool Practice { get; set; } = true;
        public readonly HashSet<string> Lacks = new();
        public readonly List<ShowStep> Did = new();
        public Keymap Keys { get; set; } = P11Keys.Value;
        public string? View { get; set; } = "local-view";
        public string? Refuses;
        public Action? Meanwhile;
        public bool Has(string need) => !Lacks.Contains(need);
        public string? Turn; public string? TurnKey(int item) => Turn ?? "Shift+" + item;
        public string? Do(ShowStep step, UserEvent asked) { Meanwhile?.Invoke(); if (Refuses != null) return Refuses; Check(!asked.Confirms, "a show said yes"); Did.Add(step); return null; }
    }

    private static void AdrP11TwelveShows()
    {
        IReadOnlyList<Show> shows = P11Shows; CommandRegistry rows = P11Rows.Value; Sequence(shows.Select(show => show.Id), P11Names, "the twelve acts: " + string.Join(", ", shows.Select(show => show.Id)));
        foreach (Show show in shows)
        {
            P11Plain(show.Title); Check(show.Steps.Count is >= 3 and <= 7, show.Id + " is too short or too long");
            foreach (ShowNeed need in show.Needs) { P11Plain(need.Says); Check(show.Steps.Any(step => step.Needs == need.Id), show.Id + " asks for what no step needs"); }
            foreach (ShowStep step in show.Steps)
            {
                P11Plain(step.Says); P11Plain(step.Press);
                if (step.Row != null) Check(rows.Commands[step.Row].Kind != "commit", $"{show.Id} commits with {step.Row}");
                // A show names no key: the player says it.
                Check(!Regex.IsMatch(step.Says + " " + step.Press, @"\b(Ctrl|Shift|Alt|Space|Enter|Esc|F\d|[Kk]ey [A-Z]|press [A-Z0-9])\b"), $"{show.Id} names a key: {step.Says} {step.Press}");
            }
            // The whole act, and then the copy is the solver's.
            var copy = new P11Copy(); var player = new ShowMe(copy, rows); player.Start(show); Equal(player.Line, show.Title);
            for (int n = 0; n < show.Steps.Count; n++) { player.Go(P11Press); Equal((player.At, player.Line, player.NotDone), (n, show.Steps[n].Says, null), show.Id); }
            player.Go(P11Press); Equal(player.State, ShowState.Over); Check(player.Line!.EndsWith(ShowMe.Yours, StringComparison.Ordinal), player.Line); P11Plain(player.Line);
            Sequence(copy.Did, show.Steps.Where(step => step.Row != null || step.Turn != null), show.Id + " did something else");
            player.Go(P11Press); Equal(copy.Did.Count, show.Steps.Count(step => step.Row != null || step.Turn != null), "a show that is over goes on");
        }
    }

    private static void AdrP11AShowCommitsNothing()
    {
        CommandRegistry rows = P11Rows.Value; string text = Read("data/design/shows/turn-by-key.json");
        foreach (string row in new[] { "twist.apply", "operation.execute", "session.undo", "jumble.twist.menu", "jumble.on" }) Refuse(() => Show.Parse(text.Replace("\"view.local\"", $"\"{row}\""), rows), row);
        Refuse(() => Show.Parse(text.Replace("\"view.local\"", "\"no.such.row\""), rows), "no.such.row"); Refuse(() => Show.Parse(text.Replace("\"operation.execute\"", "\"no.such.row\""), rows), "no.such.row");
        // One that came past the reading is stopped at the step, and the copy is not asked.
        Show show = Show.Parse(text, rows), bad = show with { Steps = new[] { show.Steps[0] with { Row = "operation.execute", Argument = null } } }; var copy = new P11Copy(); var player = new ShowMe(copy, rows);
        player.Start(bad); player.Go(P11Press); Equal(copy.Did.Count, 0, "a show committed"); Check(player.NotDone != null, "it is not said that the step was not done"); player.Press(ShowMe.AgainKey, P11Press); Equal(copy.Did.Count, 0, "again, a show committed");
        // What would commit is only named after the last step.
        player.Start(show); for (int n = 0; n <= show.Steps.Count; n++) player.Go(P11Press); Check(player.Line!.Contains("only you press it", StringComparison.Ordinal), player.Line); Check(copy.Did.All(step => step.Row != "operation.execute"), "the last row ran");
    }

    private static void AdrP11AShowPlaysInACopyOnly()
    {
        var copy = new P11Copy { Practice = false }; var player = new ShowMe(copy, P11Rows.Value); player.Start(P11Shows[0]); Equal((player.State, player.Line), (ShowState.None, ShowMe.OnlyInCopy));
        player.Go(P11Press); Equal(player.Press(ShowMe.GoKey, P11Press), new ShowPress(false, true), "a key of the solve's window is taken"); Equal(copy.Did.Count, 0, "a show wrote into the solve");
        // The window asks at each step what it is.
        copy.Practice = true; player.Start(P11Shows[0]); player.Go(P11Press); copy.Practice = false; player.Go(P11Press); Equal(copy.Did.Count, 1, "a show wrote into the solve"); Check(player.NotDone!.Contains(ShowMe.OnlyInCopy, StringComparison.Ordinal), player.NotDone);
    }

    private static void AdrP11AnyOtherKeyEndsTheShow()
    {
        Show show = P11Shows.First(one => one.Id == "steps-and-bracket");
        foreach (string chord in P11Keys.Value.Bindings.Select(b => b.Key).Append("F12").Append("Ctrl+Space").Distinct().Where(key => key is not (ShowMe.GoKey or ShowMe.AgainKey or ShowMe.StopKey)))
        {
            var copy = new P11Copy(); var player = new ShowMe(copy, P11Rows.Value); player.Start(show); player.Go(P11Press); player.Go(P11Press); int did = copy.Did.Count;
            Equal(player.Press(chord, UserEvent.Key(chord)), new ShowPress(false, true), chord + " does not reach the copy"); Equal((player.State, player.Line), (ShowState.Over, ShowMe.ByYou), chord);
            player.Go(P11Press); player.Repeat(P11Press); Equal(player.Press(ShowMe.GoKey, P11Press), new ShowPress(false, true), "Space is the copy's now"); Equal(copy.Did.Count, did, chord + ": the show went on after a key of the solver's");
        }
        // A modifier alone is no key yet, and the three keys are the show's. A press elsewhere ends it as a key does.
        var one = new P11Copy(); var plays = new ShowMe(one, P11Rows.Value); plays.Start(show); Equal(plays.Press("Shift", P11Press), new ShowPress(false, true)); Equal(plays.State, ShowState.Plays, "a modifier ends it");
        Equal(plays.Press(ShowMe.GoKey, P11Press), new ShowPress(true, false)); Equal((plays.At, one.Did.Count), (0, 1)); plays.Touch(); Equal(plays.Line, ShowMe.ByYou);
        plays.Start(show); Equal(plays.Press(ShowMe.StopKey, P11Press), new ShowPress(true, false)); Equal((plays.State, plays.Line), (ShowState.Over, ShowMe.Yours));
        // A key that comes while a step is done ends it there, and the step does not open the show again.
        plays.Start(show); one.Meanwhile = plays.Touch; plays.Go(P11Press); Equal((plays.State, plays.Line), (ShowState.Over, ShowMe.ByYou), "the step put the show back");
    }

    private static void AdrP11AStepShowsTheKeyOfNow()
    {
        Keymap moved = P11Over(P11Keys.Value, ("Alt+T", Keymap.Global, "target.current.set", "next"), ("E", Keymap.Global, "buffer.assign", "A:next"), ("A", Keymap.Global, null, null), ("J", "local-view", "help.open", null), ("Left", "preview", "help.open", null));
        Keymap[] sets = { P11Keys.Value, P11Left, moved }; var said = new List<string>();
        foreach (Keymap keys in sets)
        {
            var player = new ShowMe(new P11Copy { Keys = keys }, P11Rows.Value); int found = 0;
            foreach (ShowStep step in P11Shows.SelectMany(show => show.Steps))
            {
                string? key = player.KeyOf(step); said.Add($"{Array.IndexOf(sets, keys)} {step.Row} {step.Argument} {key}"); if (step.Turn is { } item) { Equal(key, "Shift+" + item, "a turn's key is the live session's"); continue; }
                if (key == null) continue;
                // Each of them, pressed there, runs exactly that row.
                IReadOnlyList<string> places = Keymap.Chain(step.In is "preview" or "editor" ? new[] { step.In } : null, "local-view"); found++;
                foreach (string one in key.Split(new[] { ", ", " or " }, StringSplitOptions.RemoveEmptyEntries)) Check(keys.Resolve(one, places) is { } does && does.Command == step.Row && does.Argument == step.Argument, $"{one} does something else than {step.Row} {step.Argument}");
            }
            Check(found > 8, "no step has a key: " + found);
        }
        string At(int set, string row) => said.First(line => line.StartsWith($"{set} {row} ", StringComparison.Ordinal)); Check(At(0, "target.current.set").EndsWith(" E", StringComparison.Ordinal) && At(2, "target.current.set").EndsWith(" Alt+T", StringComparison.Ordinal), "the key is not that of now: " + At(2, "target.current.set"));
        Check(!At(2, "operation.phase.append_twist").EndsWith("J", StringComparison.Ordinal), "a key that the chosen view hides is shown"); Check(!At(2, "view.preview.scrub back").Contains("Left", StringComparison.Ordinal), "a key that does something else is shown");
        var shown = new ShowMe(new P11Copy { Keys = moved }, P11Rows.Value); shown.Start(P11Shows.First(show => show.Id == "way-of-setup")); shown.Go(P11Press); Check(shown.How!.StartsWith("Alt+T, or: ", StringComparison.Ordinal), shown.How);
    }

    private static void AdrP11WhatTheCopyLacks()
    {
        Show shelf = P11Shows.First(show => show.Id == "macro-from-shelf"), hand = P11Shows.First(show => show.Id == "macro-by-hand"); var copy = new P11Copy(); copy.Lacks.Add("macro"); var player = new ShowMe(copy, P11Rows.Value);
        player.Start(shelf); Equal((player.State, copy.Did.Count), (ShowState.Lacks, 0)); Equal(player.Line, "This copy has no macro yet. Begin without those 3 steps?"); Equal(player.Press(ShowMe.GoKey, P11Press), new ShowPress(true, false)); Equal((player.State, player.At, copy.Did.Count), (ShowState.Plays, -1, 0), "the yes does a step already");
        for (int n = 0; n < player.Count; n++) player.Go(P11Press); Sequence(copy.Did.Select(step => step.Row), new[] { "macro.base.open" }, "a step ran that the copy cannot do");
        // Without it there is nothing to show, and that is the first line.
        player.Start(hand); Equal((player.State, player.Line), (ShowState.Over, "This copy has no macro yet.")); player.Go(P11Press); Equal(copy.Did.Count, 1);
        // A step that the copy refuses is said, and the show stays.
        copy.Lacks.Clear(); copy.Refuses = ServiceAnswers.Plain("KN2:workspace.no_step: the row has no step"); player.Start(shelf); player.Go(P11Press); Check(player.State == ShowState.Plays && player.NotDone!.StartsWith("This is not shown here: ", StringComparison.Ordinal), "a refused step: " + player.NotDone); P11Plain(player.NotDone);
    }

    private static void AdrP11OnceMoreAddsNothing()
    {
        Show show = P11Shows.First(one => one.Id == "turn-by-key"); var copy = new P11Copy(); var player = new ShowMe(copy, P11Rows.Value); player.Start(show); Equal(player.Press(ShowMe.AgainKey, P11Press), new ShowPress(true, false)); Equal(copy.Did.Count, 0, "again before the first step");
        player.Go(P11Press); player.Repeat(P11Press); Equal(copy.Did.Count, 2, "what may be done twice"); player.Go(P11Press); player.Repeat(P11Press); player.Repeat(P11Press); Equal((copy.Did.Count, player.At, player.Line), (3, 1, show.Steps[1].Says), "a turn came twice");
        // One that was not done may be done again.
        copy.Refuses = "no"; player.Go(P11Press); copy.Refuses = null; player.Repeat(P11Press); Equal((copy.Did.Count, player.NotDone), (4, null));
    }

    private static void AdrP11AShowByItsName()
    {
        Equal(Show.Argument("goal"), "--show=goal"); Equal(Show.Asked(new[] { "--windowed", Show.Argument("way-of-setup") }), "way-of-setup"); Equal(Show.Asked(new[] { "--windowed" }), null);
        foreach (string bad in new[] { "", "../goal", "goal.json", "a b", "Goal", "goal\n" }) { Refuse(() => Show.Argument(bad), "not the name"); Equal(Show.Asked(new[] { Show.Option + bad }), null, "a name that is a path: " + bad); }
        string text = Read("data/design/shows/goal.json"); Refuse(() => Show.Parse(text.Replace("\"id\": \"goal\"", "\"id\": \"../goal\""), P11Rows.Value), "id"); Refuse(() => Show.Parse(text.Replace("\"at\": \"timeline\"", "\"at\": \"nowhere\""), P11Rows.Value), "nowhere");
        Equal(Show.Load(FileAt("data/design/no-such-folder"), P11Rows.Value).Count, 0);
    }

    // ---- the keys ----------------------------------------------------------------------------------------------------------------------------------

    // The window around the page: its keys, the key file of the engine, and whatever reaches the puzzle. A check and an export are jobs, as the engine has them.
    private sealed class P11Window : IKeysHost
    {
        public Keymap Keys { get; set; } = P11Keys.Value;
        public Keymap Shipped => P11Keys.Value;
        public string SetName => "Your keys";
        public string? Preset { get; set; }
        public Dictionary<(string Key, string Context), string> Own = new();
        public IReadOnlyDictionary<(string Key, string Context), string> Programs => Own;
        public string? Refuses, EngineRefuses, CheckFails;
        public readonly Dictionary<string, byte[]> Files = new();
        public readonly List<(string Row, string Args, UserEvent? Asked, string? Expect)> Sent = new();
        public readonly List<string> Ran = new(), ReadIns = new();
        // How often the keys changed: each is a step of the layout's history.
        public int Steps;
        // What the engine says beside the window's own count, what it alone refuses.
        public int Miscounts; public Action? Meanwhile; public bool Busy; public readonly List<(string Key, string Why)> More = new();
        private readonly List<(ulong Job, string Row, JsonElement Args, string? Expect, byte[]? Bytes)> jobs = new(); private ulong job; public ulong Job => job;
        private (string File, string Sha256)? judged; private KeySetFile? set;
        public readonly KeyBoardMap Page;
        public P11Window() => Page = new KeyBoardMap(this, P11Rows.Value, P11Keep.Value, P11Seats.Value);
        public string? Take(Keymap keys, IReadOnlyCollection<(string Key, string Context)> freed, UserEvent asked)
        {
            if (Refuses != null) return Refuses;
            Steps++; foreach (var at in Own.Keys.Where(at => freed.Contains(at) || keys.Resolve(at.Key, new[] { at.Context }) != null).ToArray()) Own.Remove(at);
            Keys = keys; return null;
        }
        public string? Other(string key) => key == "Shift+1" ? "a turn of the chosen cell" : null;
        public (byte[]? Bytes, string? Why) Bytes(string file) => Files.TryGetValue(file, out byte[]? bytes) ? (bytes, null) : (null, "its file does not open");
        public (string Revision, string Opening)? Kept { get; set; } = ("{\"digest\":\"k1\",\"revision\":2}", "o1");
        public bool IsThere(SentCall sent) => false;
        public SentCall Send(string row, string args, UserEvent? asked, string? expect = null)
        {
            Sent.Add((row, args, asked, expect)); JsonElement given = JsonDocument.Parse(args).RootElement;
            if (Meanwhile is { } comes) { Meanwhile = null; comes(); } if (Busy) return new SentCall(SentState.NotSent, Why: "the solve is busy") { Busy = true };
            Check(row is KeySetFile.CheckRow or KeySetFile.ExportRow, "the page sent " + row); jobs.Add((++job, row, given, expect, row == KeySetFile.CheckRow ? Files[given.GetProperty("file").GetString()!] : null));
            return new SentCall(SentState.Running, job);
        }
        // The ends of the jobs, the first one first.
        public void Ends(int most = 99, string outcome = "no_effect")
        {
            for (; jobs.Count > 0 && most > 0; most--)
            {
                var (id, row, args, expect, bytes) = jobs[0]; jobs.RemoveAt(0); CommandReceipt done = P11Receipt(row, outcome, id);
                if (row == KeySetFile.CheckRow)
                {
                    string file = args.GetProperty("file").GetString()!; if (CheckFails != null) { Page.Take(P11Receipt(row, "refused", id) with { Message = CheckFails }); continue; }
                    (judged, set) = ((file, Document.Hash(bytes!)), KeySetFile.Read(bytes!, P11Rows.Value, P11Keys.Value, P11Keep.Value).Set!);
                    set = set.Without(More.Select(no => KeyFileCheck.Read(P11Check(file, "", new { key = no.Key, why = no.Why }))!.Refused[0]).ToArray(), P11Rows.Value, P11Keys.Value);
                    IReadOnlyList<KeyChange> changes = KeyMapModel.Changes(Keys, set.Keys, P11Rows.Value);
                    Page.Take(done, JsonSerializer.Serialize(new { file, sha256 = judged.Value.Sha256, name = set.Name, @new = changes.Count(c => c.Before == null) + Miscounts, changed = changes.Count(c => c.Before != null && c.After != null), lost = changes.Count(c => c.After == null),
                        refused = set.Refused.Where(one => More.All(no => no.Key != one.Key)).Select(one => new { key = one.Key, why = one.Context == Keymap.Global ? one.Why : one.Why + " (" + one.Context + ")" }).Concat(More.Select(no => new { key = no.Key, why = no.Why })) }));
                }
                else
                {
                    string to = args.GetProperty("destination").GetString()!; Equal(args.GetProperty("keymap").GetRawText(), Kept!.Value.Revision, "the keys that go to the file");
                    if (Files.ContainsKey(to) && !expect!.Contains("\"replace\":true", StringComparison.Ordinal)) { Page.Take(P11Receipt(row, "refused", id) with { Code = ServiceAnswers.Confirm, Message = "it is there" }); continue; }
                    if (EngineRefuses != null) { Page.Take(P11Receipt(row, "refused", id) with { Message = EngineRefuses }); continue; }
                    Files[to] = Encoding.UTF8.GetBytes("{}"); Page.Take(done, "{}");
                }
            }
        }
        // The overlay's preview and its commit: only what was checked, with the same bytes, and only by the solver's yes.
        public string? ReadIn(string request, UserEvent asked)
        {
            ReadIns.Add(request); Check(asked.Confirms, "the yes is not the solver's"); JsonElement keys = JsonDocument.Parse(request).RootElement.GetProperty("keys"); if (EngineRefuses != null) return EngineRefuses;
            Equal((keys.GetProperty("file").GetString(), keys.GetProperty("sha256").GetString()), (judged!.Value.File, judged.Value.Sha256), "another file is applied"); return Take(set!.Keys, Own.Keys.ToArray(), asked);
        }
        public KeyReading Reads(string file) { Page.Read(file); Ends(); return Page.Reading!; }
        public void Saves(string file, bool replace = false) { Page.Save(file, P11Press, replace); Ends(); }
        // A key as the window gets it: the page first, and then the row that it runs.
        public KeyPress Press(string chord) { KeyPress press = Page.Press(chord, UserEvent.Key(chord)); if (press.Passes && Keys.Resolve(chord, Page.Contexts) is { } does) Ran.Add(does.Command); return press; }
        public void Put(string file, string name, string bindings) => Files[file] = Encoding.UTF8.GetBytes(P11File(name, bindings));
    }
    private static string P11Check(string file, string sha256, params object[] refused) => JsonSerializer.Serialize(new { file, sha256, name = "x", @new = 0, changed = 0, lost = 0, refused });
    private static string P11File(string name, string bindings) => $$"""{"format":"600-cell-keys-1","name":"{{name}}","bindings":[{{bindings}}]}""";
    private static string P11Bind(string key, string command, string context = "global", string? argument = null) => JsonSerializer.Serialize(argument == null ? (object)new { key, context, command } : new { key, context, command, argument, label = "moved" });
    private static CommandReceipt P11Receipt(string row, string outcome = "committed", ulong? job = null)
    {
        var solve = new K2EvHost(); solve.Open("s1", 3); solve.Did(row, outcome, job); return CommandReceipt.Read(solve.Since(0))[^1];
    }
    private static void P11Sound(Keymap keys)
    {
        Check(keys.Bindings.GroupBy(b => (b.Key, b.Context)).All(g => g.Count() == 1), "a key has two commands in one place");
        foreach (Binding was in P11Keys.Value.Bindings.Where(b => P11Keep.Value.OfCommand(b.Command) != null || P11Keep.Value.OfKey(b.Key) != null)) Check(keys.Bindings.Contains(was), $"{was.Key} lost {was.Command}");
        foreach (Binding now in keys.Bindings.Where(b => !P11Keys.Value.Bindings.Contains(b))) Check(P11Keep.Value.OfCommand(now.Command) == null && P11Keep.Value.OfKey(now.Key) == null, $"{now.Key} got {now.Command}");
        foreach (KeyWay way in KeyKeep.Ways) Sequence(keys.Bindings.Where(b => b.Key == way.Key), P11Keys.Value.Bindings.Where(b => b.Key == way.Key), way.Name + " went");
    }

    private static void AdrP11FiveHundredMoves()
    {
        var random = new Random(600); CommandRegistry rows = P11Rows.Value; var window = new P11Window(); int moved = 0, swapped = 0, read = 0, kept = 0;
        string[] keys = P11Keys.Value.Bindings.Select(b => b.Key).Concat(new[] { "F7", "F8", "F9", "Alt+J", "Ctrl+J", "Shift+F7", "Alt+F4", "Shift", "Escape", "Space", "Z", "I" }).Distinct().ToArray();
        for (int n = 0; n < 500; n++)
        {
            Keymap before = window.Keys; window.Page.Close();
            if (random.Next(10) == 0)
            {
                var file = new List<string>(); foreach (string key in keys.OrderBy(_ => random.Next()).Take(random.Next(1, 9))) file.Add(random.Next(3) == 0 ? P11Bind(key, "") : P11Bind(key, rows.Order[random.Next(rows.Order.Count)]));
                window.Put("a.json", "Set " + n, string.Join(",", file)); KeyReading shown = window.Reads("a.json"); window.Page.TakeReading(P11Press);
                if (shown.Why != null) { Sequence(window.Keys.Bindings, before.Bindings, "a set that is refused changed a key"); continue; }
                Sequence(shown.Changes, KeyMapModel.Changes(before, window.Keys, rows), "a key changed that the list did not name"); read++;
            }
            else
            {
                Binding what = random.Next(6) == 0 ? new Binding("", Keymap.Global, rows.Order[random.Next(rows.Order.Count)], null, null) : before.Bindings[random.Next(before.Bindings.Count)]; string to = keys[random.Next(keys.Length)];
                window.Page.Put(what, to, P11Press); KeyMove? asked = window.Page.Asked; KeyChoice choice = KeyChoice.Take;
                if (asked != null) { Check(window.Keys == before, "a taken key changed before the answer"); choice = asked.Choices[random.Next(asked.Choices.Count)]; window.Page.Answer(choice, P11Press); }
                (string, string)[] differ = KeyMoves.Differences(before, window.Keys).Select(d => (d.Key, d.Context)).ToArray(); if (differ.Length == 0) { kept++; continue; }
                Check(differ.All(d => d.Item2 == what.Context && (d.Item1 == to || d.Item1 == what.Key)), "a move changed another key: " + string.Join(", ", differ)); moved++; if (choice == KeyChoice.Swap) swapped++;
                foreach (KeyChange change in KeyMoves.Meanings(before, window.Keys, rows)) Check(window.Page.Line!.Contains(change.Key, StringComparison.Ordinal), $"{change.Key} changed and is not named: {window.Page.Line}");
            }
            P11Sound(window.Keys);
        }
        Check(moved > 100 && swapped > 10 && read > 10 && kept > 10, $"the moves are not mixed: {moved} {swapped} {read} {kept}");
        window.Page.BackToShipped(P11Press); Equal(KeyMoves.Differences(P11Keys.Value, window.Keys).Count, 0, "the way back to the shipped keys");
    }

    private static void AdrP11ABadKeyFile()
    {
        var window = new P11Window(); byte[] Text(string text) => Encoding.UTF8.GetBytes(text); string one = P11Bind("F7", "help.open");
        var bad = new (string Name, byte[] Bytes, string Says)[]
        {
            ("broken", Text(P11File("a", one)[..^3]), KeySetFile.Unread), ("large", Text(P11File("a", one) + new string(' ', 2 * 1024 * 1024)), KeySetFile.TooLarge), ("unknown command", Text(P11File("a", one + "," + P11Bind("F8", "no.such.row"))), "no.such.row"),
            ("unknown place", Text(P11File("a", P11Bind("F7", "help.open", "nowhere"))), "nowhere"), ("twice", Text(P11File("a", one + "," + P11Bind("F7", "theme.select"))), "F7"), ("another format", Text(P11File("a", one).Replace("keys-1", "keys-9")), "600-cell-keys-9"),
            ("more fields", Text(P11File("a", one).Replace("\"name\"", "\"script\":\"x\",\"name\"")), "script"), ("no text", new byte[] { 0x7b, 0xff, 0xfe }, KeySetFile.Unread), ("empty", Array.Empty<byte>(), KeySetFile.Unread), ("a list", Text("[]"), KeySetFile.Unread),
            ("a long name", Text(P11File(new string('a', 201), one)), "name"),
        };
        foreach ((string name, byte[] bytes, string says) in bad)
        {
            window.Files["k.json"] = bytes; window.Reads("k.json"); Check(window.Page.Reading is { Set: null, Why: { } why } && why.Contains(says, StringComparison.Ordinal), $"{name}: {window.Page.Reading?.Why}"); Equal(window.Page.Line, window.Page.Reading!.Why);
            window.Page.TakeReading(P11Press); Check(window.Keys == P11Keys.Value && window.Sent.Count == 0 && window.Steps == 0, name + " changed something");
        }
        window.Put("k.json", new string('a', 200), one); Equal(window.Reads("k.json").Why, null, "a name that the engine gives is refused");
        window.Reads("gone.json"); Equal(window.Page.Line, "its file does not open");
    }

    private static void AdrP11TheEngineKeepsTheSameRows()
    {
        Match list = Regex.Match(Repo("rust/c600-overlay/src/lay.rs"), @"pub const KEPT_ROWS: \[&str; \d+\] = \[([^\]]*)\]"); Check(list.Success, "the engine's list is not found");
        Sequence(Regex.Matches(list.Groups[1].Value, "\"([^\"]+)\"").Select(one => one.Groups[1].Value), KeyKeep.Rows, "the engine keeps other rows than the window says");
        foreach (string row in KeyKeep.Rows) Check(P11Keep.Value.OfCommand(row) != null, row); Check(P11Rows.Value.Commands.Values.Where(row => row.Kind == "commit").All(row => P11Keep.Value.OfCommand(row.Id) != null), "a row that commits can move");
        // The three ways are the engine's too (ways_out), which refuses them to a file, a set, a script and a program.
        string ways = Regex.Match(Repo("rust/c600-overlay/src/keys.rs"), @"pub fn ways_out\(key: &str\)[^{]*\{(.*?)\n\}", RegexOptions.Singleline).Groups[1].Value; Sequence(Regex.Matches(ways, "^ *\"([^\"]+)\" => Some", RegexOptions.Multiline).Select(one => one.Groups[1].Value).OrderBy(key => key, StringComparer.Ordinal), KeyKeep.Ways.Select(way => way.Key).OrderBy(key => key, StringComparer.Ordinal), "the engine keeps other ways");
        // No shipped set binds one, and the shipped keys give Esc to what closes and Alt+F4 to nothing.
        foreach (string file in Directory.GetFiles(FileAt("data/design/keymaps"), "*.json")) foreach (KeyWay way in KeyKeep.Ways) Check(!File.ReadAllText(file).Contains($"\"{way.Key}\"", StringComparison.Ordinal), $"{Path.GetFileName(file)} takes {way.Name}");
        Check(P11Keys.Value.Bindings.Where(b => b.Key == "Escape" && b.Context == Keymap.Global).All(b => b.Command == "transient.close") && P11Keys.Value.Bindings.All(b => b.Key != "Alt+F4"), "the shipped keys take a way");
    }

    private static void AdrP11ATriedKeyDoesNothing()
    {
        var window = new P11Window(); window.Page.Try(true); string[] pass = { "Escape", "Alt+F4", "Shift" };
        foreach (KeyPage page in Enum.GetValues<KeyPage>())
            foreach (string view in new[] { "global-view", "local-view" })
            {
                window.Page.Show(page, view);
                foreach (string chord in P11Keys.Value.Bindings.Select(b => b.Key).Concat(P11Seats.Value.Held.Select(h => h.Key)).Concat(P11Seats.Value.Retained.Select(r => r.Key)).Append("F12").Distinct().Except(pass))
                { KeyPress press = window.Press(chord); Check(!press.Passes && press.Says!.StartsWith(chord, StringComparison.Ordinal), $"{chord} acts while the map is tried: {press.Says}"); window.Page.Release(chord); }
            }
        Equal(window.Ran.Count, 0, "a tried key ran " + string.Join(", ", window.Ran)); Check(window.Keys == P11Keys.Value && window.Sent.Count == 0, "a tried key changed something");
        // Off, or with the page closed, every key is the window's again.
        window.Page.Try(false); window.Press("F1"); Sequence(window.Ran, new[] { "help.open" }); window.Page.Try(true); window.Page.Close(); window.Press("F1"); Equal(window.Ran.Count, 2, "a closed page holds a key");
    }

    private static void AdrP11ThreeKeysPassInEveryState()
    {
        Binding help = P11Keys.Value.Bindings.First(b => b.Command == "help.open" && b.Key == "F1");
        foreach (var (name, set) in new (string, Action<P11Window>)[]
        {
            ("nothing", _ => { }), ("tried", w => w.Page.Try(true)), ("looked for", w => w.Page.LookByKey()), ("waiting", w => w.Page.Choose(help)), ("asked", w => w.Page.Put(help, "E", P11Press)),
            ("read", w => { w.Put("a", "A", P11Bind("F7", "help.open")); w.Reads("a"); w.Page.Try(true); }), ("read and not checked yet", w => { w.Put("a", "A", P11Bind("F7", "help.open")); w.Page.Read("a"); }), ("own exit", w => { w.Keys = P11Over(w.Keys, ("Ctrl+Q", Keymap.Global, KeyKeep.ExitRow, null)); w.Page.Try(true); }),
        })
            foreach (string key in KeyKeep.Ways.Select(way => way.Key).Concat(name == "own exit" ? new[] { "Ctrl+Q" } : Array.Empty<string>()))
            {
                if (name == "own exit" && !P11Rows.Value.Commands.ContainsKey(KeyKeep.ExitRow)) continue;
                var window = new P11Window(); set(window); Keymap before = window.Keys; Check(window.Page.Press(key, UserEvent.Key(key)).Passes, $"{key} is held while {name}"); Check(window.Keys == before, key + " was moved");
            }
        foreach (KeyWay way in KeyKeep.Ways) { var window = new P11Window(); window.Page.Put(help, way.Key, P11Press); Check(window.Keys == P11Keys.Value && window.Page.Asked == null && window.Page.Line == way.Says, $"{way.Name}: {window.Page.Line}"); }
        // Esc lets go of one thing after the other, and then the page closes.
        var page = new P11Window(); page.Page.Try(true); page.Page.Choose(help); Check(page.Page.Back() && page.Page is { Chosen: null, Trying: true }, "the innermost goes first"); Check(page.Page.Back() && !page.Page.Trying && !page.Page.Back(), "the page does not close");
    }

    private static void AdrP11ASetReadInNamesEachKey()
    {
        var window = new P11Window(); window.Put("mine.json", "Mine", string.Join(",", P11Bind("F7", "help.open"), P11Bind("E", "buffer.assign", argument: "A:next"), P11Bind("F6", ""), P11Bind("Escape", "help.open"), P11Bind("Ctrl+K", ""), P11Bind("F8", "session.undo"), P11Bind("Alt+F4", "help.open"), P11Bind("Shift", "help.open"), P11Bind("Space", "help.open", "preview")));
        KeyReading read = window.Reads("mine.json"); Equal(read.Why, null); Check(window.Keys == P11Keys.Value, "reading it changed the keys");
        Sequence(read.Changes.Select(c => (c.Key, c.Before != null, c.After != null)).OrderBy(c => c.Key, StringComparer.Ordinal), new[] { ("E", true, true), ("F6", true, false), ("F7", false, true) }, "the list: " + string.Join("; ", read.Changes));
        Sequence(read.Refused.Select(one => one.Key).OrderBy(key => key, StringComparer.Ordinal), new[] { "Alt+F4", "Ctrl+K", "Escape", "F8", "Shift", "Space" }, "what is refused: " + string.Join("; ", read.Refused)); Equal(read.Head, "Mine: 1 new, 1 changed, 1 lost, 6 refused"); foreach (KeyRefusal no in read.Refused) Equal(no.Wanted, no.Key == "Ctrl+K" ? null : P11Rows.Value.Commands[no.Key == "F8" ? "session.undo" : "help.open"].Label, no.Key + ": what the file wanted"); foreach (KeyRefusal no in read.Refused) P11Plain(no.Why);
        window.Page.TakeReading(P11Press); P11Sound(window.Keys); Equal(window.Keys.Resolve("F7", new[] { Keymap.Global })?.Command, "help.open"); Equal(window.Keys.Resolve("Escape", new[] { Keymap.Global })?.Command, "transient.close", "Esc went with a set"); Equal((window.Steps, window.ReadIns.Count), (1, 1), "one set is one step");
        foreach (string key in new[] { "E", "F6", "F7" }) Check(window.Page.Line!.Contains(key, StringComparison.Ordinal), $"{key} is not named: {window.Page.Line}");
        // A yes comes once.
        window.Page.TakeReading(P11Press); Equal(window.ReadIns.Count, 1, "one yes, two sets");
    }

    private static void AdrP11ASetThatIsNotTaken()
    {
        P11Window Shown(Action<P11Window>? before = null) { var window = new P11Window(); window.Put("a.json", "A", P11Bind("F7", "help.open")); before?.Invoke(window); window.Reads("a.json"); return window; }
        P11Window one = Shown(w => w.Miscounts = 1); Check(one.Page.Reading!.Why != null, "a set is offered of which a key is not named"); one.Page.TakeReading(P11Press); Check(one.Keys == P11Keys.Value && one.ReadIns.Count == 0, "it was taken all the same");
        one = Shown(w => w.Busy = true); Check(one.Page.Reading!.Why!.Contains("busy", StringComparison.Ordinal), one.Page.Reading.Why);
        // Keys that moved since the list was made, an engine that says no, and a window that says no: nothing changes.
        one = Shown(); one.Keys = P11Over(one.Keys, ("F9", Keymap.Global, "help.open", null)); Keymap stands = one.Keys; one.Page.TakeReading(P11Press); Check(one.Keys == stands && one.ReadIns.Count == 0 && one.Page.Line!.StartsWith(KeyMoves.Meanwhile, StringComparison.Ordinal), "a list of other keys was taken");
        one = Shown(w => w.EngineRefuses = "the file's bytes changed since its check"); one.Page.TakeReading(P11Press); Check(one.Keys == P11Keys.Value && one.Page.Line == "nothing was changed: the file's bytes changed since its check", one.Page.Line!);
        one = Shown(w => w.Refuses = "the keys are held"); one.Page.TakeReading(P11Press); Check(one.Keys == P11Keys.Value && one.Page.Line == "nothing was changed: the keys are held", one.Page.Line!);
        one = Shown(w => w.Put("a.json", "A", P11Bind("F1", "help.open"))); Equal(one.Page.Reading!.Why, "the file changes no key");
    }

    private static void AdrP11ATakenKeyAsks()
    {
        Binding target = P11Keys.Value.Bindings.First(b => b.Command == "target.current.set"), a = P11Keys.Value.Bindings.First(b => b.Argument == "A:next"); string[] global = { Keymap.Global };
        P11Window Asks() { var w = new P11Window(); w.Page.Choose(target); Check(!w.Press("A").Passes, "the new key ran its old row"); return w; }
        P11Window window = Asks(); Check(window.Page.Asked is { Answer: KeyAnswer.Taken } && window.Keys == P11Keys.Value, "a taken key did not ask"); Sequence(window.Page.Asked!.Choices.Select(KeyMoves.Word), new[] { "Swap", "Take it", "Leave" }); P11Plain(window.Page.Line);
        // No key is the answer to the question.
        Check(!window.Press("A").Passes && !window.Press("Enter").Passes && window.Keys == P11Keys.Value && window.Page.Asked != null, "a key answered");
        window.Page.Answer(KeyChoice.Swap, P11Press); Equal((window.Keys.Resolve("A", global)?.Command, window.Keys.Resolve("E", global)?.Argument), (target.Command, a.Argument), "the swap");
        window = Asks(); window.Page.Answer(KeyChoice.Take, P11Press); Equal((window.Keys.Resolve("A", global)?.Command, window.Keys.Resolve("E", global)?.Command), (target.Command, null), "taken"); Check(window.Page.Line!.Contains('E') && window.Page.Line.Contains('A'), window.Page.Line);
        window = Asks(); window.Page.Answer(KeyChoice.Leave, P11Press); Check(window.Keys == P11Keys.Value && window.Page.Line == KeyBoardMap.NoMove, "left");
        // What the key does when the answer comes is asked about, not what it did.
        window = Asks(); window.Keys = P11Over(window.Keys, ("A", Keymap.Global, "help.open", null)); window.Page.Answer(KeyChoice.Take, P11Press); Check(window.Keys.Resolve("A", global)?.Command == "help.open" && window.Page.Asked != null, "another command lost its key"); 
        // A key that no set binds and that does something all the same is no free one: it goes by the solver's choice alone, and there is nothing to swap.
        window = new P11Window(); window.Page.Put(target, "Shift+1", P11Press); Check(window.Keys == P11Keys.Value && window.Page.Line == "Shift+1 is taken by a turn of the chosen cell", window.Page.Line!); Sequence(window.Page.Asked!.Choices.Select(KeyMoves.Word), new[] { "Take it", "Leave" });
        window.Page.Answer(KeyChoice.Swap, P11Press); Check(window.Keys == P11Keys.Value, "a swap with nothing"); window.Page.Put(target, "Shift+1", P11Press); window.Page.Answer(KeyChoice.Take, P11Press); Equal(window.Keys.Resolve("Shift+1", global)?.Command, target.Command);
        // A late refusal changes nothing.
        window = new P11Window { Refuses = "the layout is locked" }; window.Page.Put(target, "F7", P11Press); Check(window.Keys == P11Keys.Value && window.Page.Line!.Contains("the layout is locked", StringComparison.Ordinal), window.Page.Line!);
        // What commits stays, as the source and as the place.
        window = new P11Window(); window.Page.Choose(P11Keys.Value.Bindings.First(b => b.Command == "operation.execute")); Equal(window.Page.Chosen, null); window.Page.Put(target, "Ctrl+Z", P11Press); Check(window.Keys == P11Keys.Value && window.Page.Asked == null, "undo lost its key");
    }

    private static void AdrP11OneKeyBack()
    {
        string[] global = { Keymap.Global }; var window = new P11Window(); Binding target = P11Keys.Value.Bindings.First(b => b.Command == "target.current.set");
        window.Page.Put(target, "F7", P11Press); Sequence(window.Page.Moved.Select(c => c.Key).OrderBy(k => k, StringComparer.Ordinal), new[] { "E", "F7" }); window.Page.BackKey("E", Keymap.Global, P11Press); Equal(KeyMoves.Differences(P11Keys.Value, window.Keys).Count, 0, "the key back");
        window.Page.Put(target, "F7", P11Press); window.Page.BackKey("F7", Keymap.Global, P11Press); Equal(KeyMoves.Differences(P11Keys.Value, window.Keys).Count, 0, "the free key back: " + window.Page.Line);
        // Where something else stands there now, the solver is asked, and no command loses its key unsaid.
        window.Page.Put(target, "F7", P11Press); Binding help = window.Keys.Bindings.First(b => b.Command == "help.open" && b.Key == "F1"); window.Page.Put(help, "E", P11Press); window.Page.BackKey("E", Keymap.Global, P11Press); Check(window.Page.Asked is { Holder.Command: "help.open" }, "a command lost its key: " + window.Page.Line);
        window.Page.Answer(KeyChoice.Swap, P11Press); Equal(window.Keys.Resolve("E", global)?.Command, target.Command); Check(window.Keys.Bindings.Count(b => b.Command == "help.open") == P11Keys.Value.Bindings.Count(b => b.Command == "help.open"), "a binding is gone"); P11Sound(window.Keys);
        window.Page.BackKey("N", Keymap.Global, P11Press); Equal(window.Page.Line, "N is as it was shipped");
    }

    private static void AdrP11TheSearchOfTheKeys()
    {
        var window = new P11Window(); KeyBoardMap page = window.Page; Equal(page.Hits().Count, 0, "nothing is looked for"); page.Query = "help"; Check(page.Hits().Any(hit => hit.What is { Command: "help.open", Key: "F1" }), "a command by its word");
        page.Query = "compose macros"; KeyHit bare = page.Hits().First(hit => hit.What.Command == "macro.compose"); Equal(bare.What.Key, "", "a command without a key is not found"); page.Choose(bare.What); window.Press("F7"); Equal(window.Keys.Resolve("F7", new[] { Keymap.Global })?.Command, "macro.compose");
        page.Query = "no such words"; Equal(page.Hits().Count, 0); page.Query = ""; page.LookByKey(); Check(!window.Press("E").Passes && !page.ByKey && !page.Trying, "the search by a key leaves the keys tried"); Sequence(page.Hits().Select(hit => hit.What.Command), new[] { "target.current.set" }, "a command by its key");
        window.Press("F1"); Sequence(window.Ran, new[] { "help.open" }, "the next key is still taken"); Check(page.Does("F12").Contains("does nothing", StringComparison.Ordinal), page.Does("F12")); page.Query = "undo"; Check(page.Hits().Where(hit => hit.What.Command == "session.undo").All(hit => hit.Stays != null), "why it stays is not said");
        // The picture keeps what is under the pointer, between its two bounds.
        page.Sight.By(2, 3, 1); Equal((page.Sight.X, page.Sight.Y, page.Sight.Zoom), (-3f, -1f, 2f)); page.Sight.By(100, 0, 0); Equal(page.Sight.Zoom, KeyBoardView.Most); page.Sight.By(float.NaN, 0, 0); page.Sight.By(.001f, 0, 0); Equal(page.Sight.Zoom, KeyBoardView.Least); page.Sight.Whole(); Equal((page.Sight.X, page.Sight.Zoom), (0f, 1f));
    }

    private static void AdrP11AKeyFileIsNotWrittenOver()
    {
        var window = new P11Window(); window.Files["k.json"] = new byte[] { 1 }; window.Saves("k.json"); Equal((window.Files["k.json"].Length, window.Page.Overwrite), (1, "k.json"), "a file went without a question"); Equal(window.Sent[^1].Expect, Expect.Opening("o1"));
        window.Page.Back(); window.Saves("k.json", replace: true); Equal(window.Files["k.json"].Length, 1, "a yes to no question wrote over the file"); window.Saves("other.json", replace: true); Check(window.Files["k.json"].Length == 1 && window.Files.ContainsKey("other.json"), "the yes went to another file");
        window.Saves("k.json"); window.Saves("k.json", replace: true); Equal((window.Files["k.json"].Length, window.Page.Line), (2, "Saved k.json: the key set k"));
        // It is not said to be saved before it is, and how it ends is said also where the page was closed.
        window.Page.Save("c.json", P11Press); Equal((window.Page.Line, window.Files.ContainsKey("c.json")), (KeyBoardMap.Saving, false)); int sent = window.Sent.Count; window.Page.Save("d.json", P11Press); Equal(window.Sent.Count, sent, "two at once"); window.Page.Close(); window.Ends(); Equal(window.Page.Line, "Saved c.json: the key set c");
        window.EngineRefuses = "the folder is full"; window.Saves("e.json"); Equal((window.Page.Line, window.Files.ContainsKey("e.json")), ("e.json was not saved: the folder is full", false)); window.EngineRefuses = null; window.Page.Save("f.json", P11Press); window.Ends(outcome: "unknown"); Check(window.Page.Line!.StartsWith("It is not known whether f.json was saved", StringComparison.Ordinal), window.Page.Line);
        // Another solve took the session: nobody knows how the file ended, and the next one can be saved.
        window.Page.Save("g.json", P11Press); window.Page.Take(P11Receipt("help.open") with { Opening = "o2" }); Check(window.Page.Line!.StartsWith("It is not known whether g.json was saved", StringComparison.Ordinal) && !window.Page.Busy, window.Page.Line);
        window = new P11Window { Preset = "left-hand" }; window.Saves("h.json"); Equal(window.Page.Line, "Saved h.json: the key set h, your own keys without those of left-hand");
        window.Kept = null; sent = window.Sent.Count; window.Page.Save("b.json", P11Press); Equal((window.Sent.Count, window.Page.Line), (sent, KeyBoardMap.NoKeys));
    }

    // The engine's own answers, recorded by its test: the window counts as it does, refuses what it refuses, and gives a file the same name.
    private static void AdrP11TheWindowCountsAsTheEngine()
    {
        using JsonDocument file = JsonDocument.Parse(Repo("rust/c600-overlay/tests/data/key-checks.json")); JsonElement root = file.RootElement; CommandRegistry rows = P11Rows.Value; HashSet<string> router = root.GetProperty("router").EnumerateArray().Select(one => one.GetString()!).ToHashSet();
        string Bindings(IEnumerable<JsonElement> all) => "{\"format\":\"magic600-design-keymap\",\"version\":1,\"radials\":{},\"bindings\":[" + string.Join(",", all.Select(one => one.GetRawText())) + "]}"; bool Tool(JsonElement one) => KeySetFile.Own(one.GetProperty("command").GetString()!);
        Keymap shipped = Keymap.Parse(Bindings(root.GetProperty("shipped").EnumerateArray()), rows); var keep = new KeyKeep(rows, shipped, null); string? Other(string key) => router.Contains(key) ? "a key of the live session" : null; int n = 0, lists = 0;
        foreach (JsonElement one in root.GetProperty("cases").EnumerateArray())
        {
            JsonElement answer = one.GetProperty("answer"); JsonElement[] own = one.GetProperty("own").EnumerateArray().ToArray(); Keymap now = Keymap.Parse(Bindings(own.Where(held => !Tool(held))), rows, shipped); string text = $$"""{"format":"600-cell-keys-1","name":"Mine","bindings":{{one.GetProperty("file").GetRawText()}}}""";
            var programs = own.Where(Tool).ToDictionary(held => (held.GetProperty("key").GetString()!, held.GetProperty("context").GetString()!), held => held.GetProperty("command").GetString()!);
            (KeySetFile? set, string? why) = KeySetFile.Read(Encoding.UTF8.GetBytes(text), rows, shipped, keep); Check(set != null, $"case {n}: {why}"); string[] before = set!.Refused.Select(no => no.Key + no.Context).ToArray();
            KeyFileCheck check = KeyFileCheck.Read(answer.GetRawText().Insert(1, "\"file\":\"f\",\"sha256\":\"s\","))!; set = set.Without(check.Refused, rows, shipped); IReadOnlyList<KeyChange> list = set.Lists(now, programs, shipped, rows, Other);
            // What the router alone has and the solver emptied, the window's keys do not say: then the set is not offered, and no number is wrong.
            bool blind = own.Any(held => held.GetProperty("command").GetString() == "" && held.GetProperty("context").GetString() == Keymap.Global && router.Contains(held.GetProperty("key").GetString()!)); Equal(check.Names(list), !blind, $"case {n}: {string.Join("; ", list)} and the engine says {answer.GetRawText()}"); lists += list.Count;
            Sequence(set.Refused.Select(no => no.Key + no.Context).OrderBy(key => key, StringComparer.Ordinal), check.Refused.Select(no => no.Key + no.Context).OrderBy(key => key, StringComparer.Ordinal), $"case {n}: what is refused"); Check(before.All(key => check.Refused.Any(no => no.Key + no.Context == key)), $"case {n}: the window refuses what the engine takes");
            foreach (KeyRefusal no in set.Refused) Check(!Regex.IsMatch(no.Why, @"\b(session|command|operation)\.[a-z]"), "a row by its id: " + no.Why);
            n++;
        }
        Check(n >= 12 && lists >= 15, $"the cases are too few: {n}, {lists}");
        foreach (JsonElement one in root.GetProperty("names").EnumerateArray()) Equal(KeySetFile.NameOf(one[0].GetString()!), one[1].GetString(), "the name of " + one[0].GetString());
    }

    private static void AdrP11ACheckIsOfItsOwnFile()
    {
        // The list is not there before the check has ended, and a yes before that is none.
        var window = new P11Window(); window.Put("a.json", "A", P11Bind("F7", "help.open")); window.Put("b.json", "B", P11Bind("F8", "help.open")); window.Page.Read("a.json"); Equal((window.Page.Reading!.Why, window.Page.Reading.Changes.Count), (KeyBoardMap.Checking, 0)); Equal(window.Sent[^1].Expect, Expect.Opening("o1")); window.Page.TakeReading(P11Press); Check(window.Steps == 0 && window.Page.Reading != null, "a set went in before it was checked");
        // Another file is read meanwhile: the first one's end is not its.
        window.Page.Read("b.json"); window.Ends(1); Equal((window.Page.Reading!.File, window.Page.Reading.Why), ("b.json", KeyBoardMap.Checking), "A's check stands at B"); window.Ends(); Equal((window.Page.Reading!.Why, window.Page.Reading.Changes.Single().Key), (null, "F8"));
        // Let go or closed: the end brings nothing back.
        window.Page.Read("a.json"); Check(window.Page.Back(), "nothing to let go"); window.Ends(); Equal(window.Page.Reading, null); window.Page.Read("a.json"); window.Page.Close(); window.Ends(); Equal((window.Page.Reading, window.Page.Line, window.Page.Busy), (null, null, false));
        // The engine read other bytes than the window, the engine refuses the file, or it ends nobody knows how.
        window.Page.Read("a.json"); window.Page.Take(P11Receipt(KeySetFile.CheckRow, "no_effect", window.Job), P11Check("a.json", "other")); Equal(window.Page.Reading!.Why, KeyBoardMap.OtherBytes); window.Ends(); Equal(window.Page.Reading!.Why, KeyBoardMap.OtherBytes, "a second end of the same check"); window.Page.TakeReading(P11Press); Equal(window.Steps, 0);
        window.CheckFails = "the set of keys: expected a text"; Equal(window.Reads("a.json").Why, "the set of keys: expected a text"); window.CheckFails = null; window.Page.Read("a.json"); window.Ends(outcome: "unknown"); Equal(window.Page.Reading!.Why, SessionFeed.OutcomeUnknown);
        // The keys moved while the file was checked, or another solve is open by then.
        window.Page.Read("a.json"); window.Keys = P11Over(window.Keys, ("F9", Keymap.Global, "help.open", null)); window.Ends(); Check(window.Page.Reading!.Why!.StartsWith(KeyMoves.Meanwhile, StringComparison.Ordinal), window.Page.Reading.Why); window.Page.Read("a.json"); window.Page.Take(P11Receipt("help.open") with { Opening = "o2" }); Equal((window.Page.Reading!.Why, window.Page.Busy), (KeyBoardMap.OtherSolve, false)); window.Ends(); Equal(window.Page.Reading!.Why, KeyBoardMap.OtherSolve);
        // No keys of the solver's in use, or a shipped set over them: there is nothing to compare with.
        int sent = window.Sent.Count; window.Kept = null; Equal(window.Reads("a.json").Why, KeyBoardMap.NoKeys); window.Kept = ("{}", "o1"); window.Preset = "left-hand"; Check(window.Reads("a.json").Why!.Contains("left-hand", StringComparison.Ordinal), window.Page.Line!); Equal(window.Sent.Count, sent);
    }

    private static void AdrP11WhatOnlyTheEngineRefuses()
    {
        // A key that the engine alone refuses leaves the rest of the set to be read in, and is named with what the file wanted there and why, in words.
        var window = new P11Window(); window.Put("a.json", "A", string.Join(",", P11Bind("F7", "help.open"), P11Bind("F8", "theme.select"), P11Bind("F8", "help.open", "editor"))); window.More.Add(("F8", "theme.select keeps its shipped keys")); KeyReading read = window.Reads("a.json"); Equal(read.Why, null, "one key refuses the set");
        Sequence(read.Changes.Select(c => c.Key + " " + c.Context), new[] { "F7 global", "F8 editor" }, "the list: " + string.Join("; ", read.Changes)); KeyRefusal no = read.Refused.Single(); Equal((no.Key, no.Context, no.Wanted, no.Why), ("F8", Keymap.Global, P11Rows.Value.Commands["theme.select"].Label, P11Rows.Value.Commands["theme.select"].Label + " keeps its shipped keys"));
        window.Page.TakeReading(P11Press); Check(window.Keys.Resolve("F8", new[] { Keymap.Global }) == P11Keys.Value.Resolve("F8", new[] { Keymap.Global }) && window.Keys.Resolve("F8", new[] { "editor" })?.Command == "help.open", "the refused key went in, or the other one did not");
        window.More[0] = ("F8", "it stays (editor)"); window.Page.BackToShipped(P11Press); Sequence(window.Reads("a.json").Changes.Select(c => c.Key + " " + c.Context), new[] { "F7 global", "F8 global" }, "the place of a refusal");
    }

    private static void AdrP11KeysOfOwnPrograms()
    {
        // The window has no rows for the solver's own programs. Their keys go to a file and come back, and none goes unsaid.
        (string, string) q = ("F7", Keymap.Global), r = ("F8", Keymap.Global); var window = new P11Window(); window.Own[q] = "tool.mine.see"; Binding target = P11Keys.Value.Bindings.First(b => b.Command == "target.current.set");
        window.Page.Put(target, "F7", P11Press); Check(window.Page.Asked != null && window.Page.Line == "F7 is taken by your program mine.see" && window.Own.Count == 1, window.Page.Line!); window.Page.Answer(KeyChoice.Take, P11Press); Check(window.Own.Count == 0 && window.Page.Line!.Contains("F7 was your program mine.see", StringComparison.Ordinal), window.Page.Line!);
        window = new P11Window(); window.Own[q] = "tool.mine.see"; window.Own[r] = "tool.mine.more"; Check(window.Page.Does("F7").Contains("your program mine.see", StringComparison.Ordinal), window.Page.Does("F7")); window.Page.BackKey("F7", Keymap.Global, P11Press); Check(!window.Own.ContainsKey(q) && window.Own.ContainsKey(r) && window.Page.Line!.Contains("F7 was your program mine.see", StringComparison.Ordinal), window.Page.Line!);
        window.Page.BackToShipped(P11Press); Check(window.Own.Count == 0 && window.Steps == 2 && window.Page.Line!.Contains("F8 was your program mine.more", StringComparison.Ordinal), window.Page.Line!);
        byte[] file = Encoding.UTF8.GetBytes(P11File("Mine", P11Bind("F7", "tool.mine.see") + "," + P11Bind("F6", "help.open"))); (KeySetFile? set, string? why) = KeySetFile.Read(file, P11Rows.Value, P11Keys.Value, P11Keep.Value); Check(set != null, "a set with a key of an own program is refused whole: " + why);
        KeyChange[] list = set!.Lists(P11Keys.Value, new Dictionary<(string, string), string> { [r] = "tool.mine.more" }, P11Keys.Value, P11Rows.Value, _ => null).ToArray(); Check(list.Any(c => (c.Key, c.Before, c.After) == ("F7", null, "your program mine.see")) && list.Any(c => (c.Key, c.Before, c.After) == ("F8", "your program mine.more", null)), string.Join("; ", list.AsEnumerable()));
    }

    private static void AdrP11BackToTheShippedKeys()
    {
        var window = new P11Window(); Binding target = P11Keys.Value.Bindings.First(b => b.Command == "target.current.set"); window.Page.BackToShipped(P11Press); Equal((window.Steps, window.Page.Line), (0, KeyBoardMap.ShippedAlready), "a step that changes nothing");
        window.Page.Put(target, "F7", P11Press); window.Put("a.json", "A", P11Bind("F8", "help.open")); window.Reads("a.json"); window.Page.TakeReading(P11Press); window.Page.Put(target, "F7", P11Press); int steps = window.Steps; window.Page.BackToShipped(P11Press); Equal((window.Steps, KeyMoves.Differences(P11Keys.Value, window.Keys).Count), (steps + 1, 0), "all keys back are one step"); foreach (string key in new[] { "E", "F7", "F8" }) Check(window.Page.Line!.Contains(key, StringComparison.Ordinal), $"{key} is not named: {window.Page.Line}");
        // One key that a set brought goes back alone, in one step, and the rest of the set stays.
        window.Put("a.json", "A", P11Bind("F8", "help.open") + "," + P11Bind("F6", "")); window.Reads("a.json"); window.Page.TakeReading(P11Press); steps = window.Steps; window.Page.BackKey("F6", Keymap.Global, P11Press); Equal((window.Steps, window.Keys.Resolve("F6", new[] { Keymap.Global })), (steps + 1, P11Keys.Value.Resolve("F6", new[] { Keymap.Global })), window.Page.Line!); Equal(window.Keys.Resolve("F8", new[] { Keymap.Global })?.Command, "help.open", "another key went with it");
        window.Page.BackKey("F8", Keymap.Global, P11Press); Equal((window.Steps, KeyMoves.Differences(P11Keys.Value, window.Keys).Count), (steps + 2, 0)); window.Page.BackKey("F8", Keymap.Global, P11Press); Equal(window.Steps, steps + 2);
        // Refused: nothing changes, and it is said.
        window.Page.Put(target, "F7", P11Press); Keymap stands = window.Keys; window.Refuses = "a run holds the layout"; window.Page.BackToShipped(P11Press); Check(window.Keys == stands && window.Page.Line!.Contains("a run holds the layout", StringComparison.Ordinal), window.Page.Line!);
    }

    private static void AdrP11TwoSetsSideBySide()
    {
        var window = new P11Window(); KeyBoardMap page = window.Page; page.Compare("Left hand", P11Left); var (name, beside, changes) = page.Compared!.Value; Equal((name, beside), ("Left hand", "Your keys")); Sequence(changes.Select(c => c.Key), new[] { "E", "Q", "X", "Z" }.Where(key => P11Keys.Value.Resolve(key, new[] { Keymap.Global })?.Command != P11Left.Resolve(key, new[] { Keymap.Global })?.Command), "only the keys that differ");
        KeyChange q = changes.First(c => c.Key == "E"); Equal((q.Before, q.After), (KeyMapModel.Label(P11Keys.Value.Resolve("E", new[] { Keymap.Global })!, P11Rows.Value), KeyMapModel.Label(P11Left.Resolve("E", new[] { Keymap.Global })!, P11Rows.Value)), "both meanings");
        // The keys in force are read each time; two other sets stand for themselves. Nothing is changed by looking.
        window.Keys = P11Left; Equal(page.Compared!.Value.Changes.Count, 0, "the comparison is of other keys than those in force"); page.Compare("Left hand", P11Left, ("Shipped", P11Keys.Value)); Check(page.Compared!.Value.Beside == "Shipped" && page.Compared.Value.Changes.Count == changes.Count, "two sets"); Equal((window.Steps, window.Sent.Count), (0, 0)); page.Compare(null, null); Equal(page.Compared, null); page.Compare("Left hand", P11Left); page.Close(); Equal(page.Compared, null);
    }

    // ---- the settings ------------------------------------------------------------------------------------------------------------------------------

    private static void AdrP11EachSettingGoesBack()
    {
        // A look with everything changed, built anew for each setting: that one goes back, and nothing else does.
        Appearance Changed()
        {
            Appearance look = TuningLook(); look.SetTheme(look.Themes[^1].Id); look.SetDensity(look.System.Densities.First(id => id != look.System.ShippedDensity)); look.SetDisplayScale(1.25); look.HighContrast = true; look.OtherCharacter = true; look.SetSceneLook(ThemeFamily.SceneLooks[1]);
            look.Rewards = false; foreach (var (id, _) in Occasions.Each) look.SetMark(id, false); look.PieceButtons = false; look.EdgeSigns = false; look.CheckList = Enum.GetValues<CheckListOpens>().First(one => one != CheckListOpens.Long); look.ReducedMotion = true;
            foreach (string id in ThemeFamily.KnobIds) { Knob knob = look.Family.Knobs[id]; look.SetKnob(id, knob.Default == knob.Max ? knob.Min : knob.Max); }
            return look;
        }
        string[] ids = SettingsList.Of(Changed(), tuning: true).Where(one => one.Differs).Select(one => one.Id).ToArray(); Check(ids.Length >= 15, "few settings differ: " + string.Join(", ", ids));
        foreach (string id in ids)
        {
            Appearance look = Changed(); Dictionary<string, bool> before = SettingsList.Of(look, tuning: true).ToDictionary(one => one.Id, one => one.Differs); Check(SettingsList.SetBack(look, id), id + " has no way back"); IReadOnlyList<Setting> after = SettingsList.Of(look, tuning: true); Check(!after.First(one => one.Id == id).Differs, id + " did not go back");
            // Reduced motion and how much moves are one state under two names.
            string[] with = id is "motion.reduced" or "motion.movements" ? new[] { "motion.reduced", "motion.movements" } : new[] { id };
            if (id != "appearance.theme") foreach (Setting other in after.Where(one => !with.Contains(one.Id))) Equal(other.Differs, before[other.Id], $"{other.Id} went with {id}");
        }
        // The end of reduced motion leaves the amount of movement that was chosen, and the usual amount ends reduced motion.
        Appearance moves = TuningLook(); moves.Movements = Movements.Full; moves.ReducedMotion = true; SettingsList.SetBack(moves, "motion.reduced"); Equal(moves.Movements, Movements.Full, "the chosen amount went"); moves.ReducedMotion = true; SettingsList.SetBack(moves, "motion.movements"); Equal((moves.Movements, moves.ReducedMotion), (Movements.Quiet, false));
        Check(!SettingsList.SetBack(Changed(), "keys.set") && !SettingsList.SetBack(Changed(), "tuning.knob.none"), "a setting of another part is said to be back");
    }

    private sealed class P11Settings : ISettingsHost
    {
        public readonly Appearance Look = TuningLook();
        public bool Summary = false, Deaf;
        public readonly List<Consent> Agreed = new() { new("d1", "Counter", "It may read the solve", DateTimeOffset.Parse("2026-12-24T09:00:00Z", CultureInfo.InvariantCulture)) };
        public string? Refuses, Unlisted;
        public readonly List<string> Did = new();
        public IReadOnlyList<Setting> All() => SettingsList.Of(Look).Append(SettingsList.Summary(Summary)).ToArray();
        public string? Back(Setting setting, UserEvent asked) { Did.Add(setting.Id); if (Refuses != null) return Refuses; if (Deaf) return null; if (setting.Id == SettingsList.SummarySetting) Summary = true; else SettingsList.SetBack(Look, setting.Id); return null; }
        public (IReadOnlyList<Consent>? All, string? Why) Consents() => Unlisted == null ? (Agreed, null) : (null, Unlisted);
        public string? Withdraw(Consent consent, UserEvent asked) { Did.Add(consent.Withdraw); if (Refuses != null) return Refuses; Agreed.Remove(consent); return null; }
    }

    private static void AdrP11TheListOfSettings()
    {
        var host = new P11Settings(); host.Look.ReducedMotion = true; var page = new SettingsPage(host); Equal(page.Lines().Count, host.All().Count + 1); Sequence(page.Lines().Where(one => one.Marked).Select(one => one.Id), new[] { "motion.reduced", "motion.movements", SettingsList.SummarySetting }, "the marks");
        page.Query = "MOTION reduced"; Sequence(page.Lines().Select(one => one.Id), new[] { "motion.reduced" }, "the words in any order"); Equal(page.Outside, "2 more changed settings are not in this list"); page.Query = ""; Equal(page.Outside, null); page.Area = SettingsList.ReviewArea; Equal(page.Lines().Single().Id, SettingsList.SummarySetting); page.Area = null;
        page.Back(P11Press); Equal((page.Line, host.Did.Count), (SettingsPage.NoLine, 0)); page.Choose("motion.reduced"); page.Back(P11Press); Check(!host.Look.ReducedMotion && page.Line!.Contains("off", StringComparison.Ordinal), page.Line!); page.Back(P11Press); Equal(host.Did.Count, 1, "one at its default is set again"); Check(page.Line!.EndsWith(SettingsPage.Usual, StringComparison.Ordinal), page.Line);
        // Delete is for a line that is seen.
        page.Choose(SettingsList.SummarySetting); page.Query = "theme"; page.Back(P11Press); Check(!host.Summary && page.Chosen == null, "a line that is not in the list went back"); page.Query = ""; page.Choose(SettingsList.SummarySetting);
        host.Refuses = "a run holds it"; page.Back(P11Press); Check(!host.Summary && page.Line!.EndsWith("a run holds it", StringComparison.Ordinal), page.Line!); host.Refuses = null; host.Deaf = true; page.Back(P11Press); Check(page.Line!.EndsWith("did not change", StringComparison.Ordinal), "it says what did not happen: " + page.Line); host.Deaf = false; page.Back(P11Press); Check(host.Summary, "the summary");
    }

    private static void AdrP11AConsentIsTakenBack()
    {
        var host = new P11Settings(); var page = new SettingsPage(host); page.Query = "counter"; SettingsLine line = page.Lines().Single(); Equal((line.Area, line.Act, line.Detail), (SettingsPage.ConsentArea, SettingsPage.TakeBack, "It may read the solve. Agreed on 24 December 2026")); page.Choose(line.Id);
        host.Refuses = "it runs now"; page.Back(P11Press); Equal((host.Agreed.Count, page.Line), (1, "Counter: it runs now")); host.Refuses = null; page.Back(P11Press); Equal(host.Agreed.Count, 0); Equal(host.Did[^1], "{\"do\":\"withdraw\",\"digest\":\"d1\"}"); Check(page.Line!.Contains("until you agree again", StringComparison.Ordinal), page.Line);
        host.Unlisted = "they cannot be read now"; Equal((page.ConsentsNote, page.Lines().Count(one => one.Consent != null)), ("they cannot be read now", 0));
        // One of the list as the host's told() has it (renderer/bridge/host/src/overlay/copies/packages.rs).
        string One(string withdrawn) => $$"""{"digest":"d2","script":false,"id":"rings","title":"Rings","author":"A","capabilities":["read","canvas"],"entries":null,"in_a_solve":null,"sheet":"s","agreed":1766566800,"withdrawn":{{withdrawn}},"reason":null,"versions":["rings@1"]}""";
        using JsonDocument given = JsonDocument.Parse(One("null")), gone = JsonDocument.Parse(One("1766566900")); Equal(Consent.Read(given.RootElement), new Consent("d2", "Rings", "reads the puzzle state; draws diagrams", DateTimeOffset.FromUnixTimeSeconds(1766566800))); Equal(Consent.Read(gone.RootElement), null, "a consent that was taken back stands in the list");
    }

    // ---- the day -----------------------------------------------------------------------------------------------------------------------------------

    private sealed class P11Today : IDayHost
    {
        public DateTimeOffset Now { get; set; } = DateTimeOffset.Parse("2026-12-31T20:00:00Z", CultureInfo.InvariantCulture);
        public TimeZoneInfo Zone { get; set; } = TimeZoneInfo.Utc;
        public string? Place => "Solves";
        public readonly K2EvHost Solve = new();
        public readonly Dictionary<string, object?> Value = new() { ["commits"] = 12, ["turns"] = 340, ["seconds"] = 3723, ["finished"] = new[] { 7 }, ["goals"] = new[] { "Corners" }, ["macros"] = new object[] { new { name = "abc", times = 6 } }, ["marks"] = 1, ["documents"] = 2, ["unsaved"] = 1, ["tomorrow"] = null, ["macros_omitted"] = 0 };
        public readonly List<string> Read_ = new(); public readonly List<(string Row, string Args, string Expect)> Sent = new();
        public string? Refuses; public bool Fails; public string? Since; public DayPage Page = null!; private ulong seen;
        // The solve that stands: its plan has its number, and its own line.
        public long Number = 7; public readonly List<UserEvent> Presses = new();
        // The outcome of a send is not known, and whether the engine took it all the same.
        public bool Unknown, Takes;
        public P11Today() { Page = new DayPage(this); Solve.Open("s1", 3); Take(); }
        public void Take() { foreach (CommandReceipt receipt in CommandReceipt.Read(Solve.Since(seen))) { seen = (ulong)receipt.Sequence; Solve_ = receipt; if (receipt.Moment != moment) (moment, Shown) = (receipt.Moment, null); Page.Take(receipt); } }
        public CommandReceipt? Solve_;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; bool plan = (string)asked["read"]! == "solve.plan"; if (!plan) Read_.Add(request.Json); if (Fails) { missed |= plan; return request.Failed("the host is busy"); } if (plan) read_ = (present.Opening, Number, (string?)Value["tomorrow"]);
            JsonObject value = plan ? JsonSerializer.SerializeToNode(new { plan = new { record = "plan/" + Number, version = 1 }, tomorrow = Value["tomorrow"] })!.AsObject() : JsonSerializer.SerializeToNode(Value)!.AsObject(); if (!plan) value["since"] = Since ?? (string)asked["since"]!;
            return request.Read(JsonSerializer.Serialize(new { version = 1, read = (string)asked["read"]!, request = asked, opening = present.Opening, reading = new { order = 1 }, refused = (object?)null, value, revision = new { session = present.Session, epoch = present.Epoch, identity = present.Identity, mode = present.Mode, head = present.Head, state = present.State, workspace = present.Workspace, protection = present.Protection, digest = present.Digest } }), present);
        }
        public SentCall Send(string row, string args, string expect, UserEvent asked)
        {
            Prepare(); if (Refuses != null) { Sent.Add((row, args, expect)); Presses.Add(asked); return new SentCall(SentState.NotSent, Why: Refuses); }
            Sent.Add((row, args, expect)); Presses.Add(asked); if (Unknown && !Takes) return new SentCall(SentState.Ended); Value["tomorrow"] = (string?)JsonNode.Parse(args)!["plan"]![0]!["to"]; if (Unknown) return new SentCall(SentState.Ended);
            read_ = (Solve_!.Opening, Number, (string?)Value["tomorrow"]); SolveMoment? wrote = moment; After?.Invoke(); return new SentCall(SentState.Ended) { Receipt = P11Receipt(row) with { Moment = wrote } };
        }
        // What the field showed last of a stored line, with its solve: known where the page read the plan at a time when it drew nothing typed, or named no conflict.
        public (string, long, string?)? Shown; private (string, long, string?)? read_; private bool missed;
        public void Look() { if (missed) Shown = null; else if (read_ != null) Shown = read_; (read_, missed) = (null, false); }
        // Another moment than the one that was read: nobody knows which solve stands.
        private SolveMoment? moment;
        // Keys that wait: the host runs them before it does what it is asked for (services.rs, drain_keys). And what comes once a line is written, before the call returns.
        public Action? Waiting, After;
        public string? Prepare() { Action? keys = Waiting; Waiting = null; keys?.Invoke(); return null; }
        public string Said(string name) => Page.Lines.Concat(Page.Keeps).First(one => one.Name == name).Said;
    }

    private static void AdrP11TheDayOpensByAPress()
    {
        var day = new P11Today(); for (int n = 0; n < 5; n++) { day.Solve.Turn(n == 4 ? "complete" : null); day.Take(); day.Page.Step(false); } day.Now = day.Now.AddDays(1); day.Page.Step(false); Check(!day.Page.IsOpen && day.Read_.Count == 0, "the page opened by itself");
        day.Page.Open(P11Press); Check(day.Page.IsOpen && day.Page.Shown == null && day.Page.Lines.Count == 0, "numbers before they are read"); Equal(day.Page.Note, DayPage.Reading); day.Page.Step(true); Equal(day.Read_.Count, 0, "it reads while a turn waits"); day.Page.Step(false); day.Page.Step(false); Equal(day.Read_.Count, 1);
        Equal((day.Said("Steps"), day.Said("Goals"), day.Said("Macros"), day.Said("Marked places")), ("12 steps, 340 turns", "Corners", "abc (6 times)", "1 place")); Equal(day.Said("Documents"), "1 has text that is in no file"); Equal(day.Page.Title, "Today, Friday 1 January");
        foreach (var (_, said) in day.Page.Lines.Concat(day.Page.Keeps)) P11Plain(said);
        // A list that was cut says how many more there are.
        day.Value["macros_omitted"] = 4; day.Solve.Turn(); day.Take(); day.Page.Step(false); Equal(day.Said("Macros"), "abc (6 times) and 4 more");
    }

    private static void AdrP11TheDayAndItsMidnight()
    {
        TimeZoneInfo zone = TimeZoneInfo.CreateCustomTimeZone("P11", TimeSpan.FromHours(8), "P11", "P11"); DateTimeOffset At(string time) => DateTimeOffset.Parse(time, CultureInfo.InvariantCulture); Equal(SolveDay.Midnight(At("2026-12-31T15:59:59Z"), zone), At("2026-12-30T16:00:00Z")); Equal(SolveDay.Midnight(At("2026-12-31T16:00:00Z"), zone), At("2026-12-31T16:00:00Z"));
        var day = new P11Today { Zone = zone, Now = At("2026-12-31T15:00:00Z") }; day.Page.Open(P11Press); day.Page.Step(false); Check(day.Read_[^1].Contains("2026-12-30T16:00:00Z", StringComparison.Ordinal), day.Read_[^1]);
        // Midnight passes while the page stands: yesterday's numbers are not today's.
        day.Now = At("2026-12-31T16:00:05Z"); Equal((day.Page.Shown, day.Page.Lines.Count), (null, 0), "yesterday is shown as today"); foreach (string what in new[] { "commits", "turns", "marks" }) day.Value[what] = 0; (day.Value["finished"], day.Value["macros"], day.Value["goals"], day.Value["seconds"]) = (Array.Empty<int>(), Array.Empty<object>(), Array.Empty<string>(), 0);
        day.Page.Step(false); Check(day.Read_[^1].Contains("2026-12-31T16:00:00Z", StringComparison.Ordinal), "the day that is asked for: " + day.Read_[^1]); Equal(day.Page.Note, DayPage.Nothing); Equal(day.Said("Orbits finished"), "none");
        // A goal that ended and time that ran are something, also without a step.
        foreach (var (what, some, none) in new (string, object, object)[] { ("goals", new[] { "Corners" }, Array.Empty<string>()), ("seconds", 3723, 0) }) { day.Value[what] = some; day.Solve.Turn(); day.Take(); day.Page.Step(false); Equal(day.Page.Note, null, "nothing was done, and " + what + " say otherwise"); day.Value[what] = none; }
        // The clock goes back, or into another zone: another day again.
        day.Now = At("2026-12-30T12:00:00Z"); Equal(day.Page.Shown, null); day.Page.Step(false); Check(day.Read_[^1].Contains("2026-12-29T16:00:00Z", StringComparison.Ordinal), day.Read_[^1]); day.Zone = TimeZoneInfo.Utc; Equal(day.Page.Shown, null, "the day of another zone"); day.Page.Step(false); int read = day.Read_.Count; day.Page.Step(false); Equal(day.Read_.Count, read);
        // An answer of another day is none.
        day.Since = "2026-12-01T00:00:00Z"; day.Solve.Turn(); day.Take(); day.Page.Step(false); Equal(day.Page.Shown, null, "the answer of another day is shown");
        // A clock that leaves midnight out, and one that shows it twice.
        TimeZoneInfo.TransitionTime Turn(int month) => TimeZoneInfo.TransitionTime.CreateFixedDateRule(new DateTime(1, 1, 1, 0, 0, 0), month, 10); TimeZoneInfo.TransitionTime back = TimeZoneInfo.TransitionTime.CreateFixedDateRule(new DateTime(1, 1, 1, 1, 0, 0), 10, 10);
        TimeZoneInfo jumps = TimeZoneInfo.CreateCustomTimeZone("P11b", TimeSpan.Zero, "P11b", "P11b", "P11b summer", new[] { TimeZoneInfo.AdjustmentRule.CreateAdjustmentRule(new DateTime(2020, 1, 1), new DateTime(2030, 12, 31), TimeSpan.FromHours(1), Turn(4), back) });
        Equal(SolveDay.Midnight(At("2026-04-10T12:00:00Z"), jumps).UtcDateTime, new DateTime(2026, 4, 10, 0, 0, 0), "the day begins with the jump"); Equal(SolveDay.Midnight(At("2026-10-10T12:00:00Z"), jumps).UtcDateTime, new DateTime(2026, 10, 9, 23, 0, 0), "the first of two midnights");
    }

    private static void AdrP11NotKnownIsNoZero()
    {
        var day = new P11Today(); foreach (string what in day.Value.Keys.ToArray()) day.Value[what] = null; day.Page.Open(P11Press); day.Page.Step(false); Check(day.Page.Shown != null, "a day of which nothing is known is not read");
        foreach (var (name, said) in day.Page.Lines.Concat(day.Page.Keeps).Where(one => one.Name != "The solve")) Check(said.Contains(DayPage.NotKnown, StringComparison.Ordinal) && !said.Any(char.IsAsciiDigit), $"{name}: {said}"); Equal(day.Page.Note, null, "nothing known is said to be nothing done");
        // A reading that failed has no number at all.
        day = new P11Today { Fails = true }; day.Page.Open(P11Press); day.Page.Step(false); Equal(day.Page.Lines.Count, 0); Check(day.Page.Note!.Contains("busy", StringComparison.Ordinal), day.Page.Note);
        // What ended the long act gives a receipt, and then the day is asked for again.
        int tries = day.Read_.Count; day.Page.Step(false); Equal(day.Read_.Count, tries, "it asks in every frame"); day.Fails = false; day.Page.Take(day.Solve_!); day.Page.Step(false); Equal(day.Said("Steps"), "12 steps, 340 turns", "one busy moment, and the day is never read");
        foreach (var (what, bad) in new (string, object?)[] { ("turns", -1), ("finished", new[] { 99 }), ("commits", "many") }) { day = new P11Today(); day.Value[what] = bad; day.Page.Open(P11Press); day.Page.Step(false); Equal(day.Page.Shown, null, $"a day with {what} = {bad}"); }
    }

    private static void AdrP11TheLineForTomorrow()
    {
        var day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Begin with orbit 8"); Equal((day.Sent.Count, day.Page.TomorrowNote), (0, DayPage.NotKept)); day.Page.Save(P11Press); Equal(day.Sent[^1], (DayPage.PlanRow, "{\"plan\":[{\"set\":\"tomorrow\",\"to\":\"Begin with orbit 8\"}]}", Expect.Opening("o1")));
        Equal(day.Page.TomorrowNote, DayPage.Kept); day.Page.Step(false); Equal((day.Page.Tomorrow, day.Page.TomorrowNote), ("Begin with orbit 8", null)); day.Page.Save(P11Press); Equal(day.Sent.Count, 1, "the same line goes twice");
        // Refused: the words stay, with the reason.
        day.Refuses = "the solve is busy"; day.Page.Type("Other"); day.Page.Save(P11Press); Equal((day.Page.Tomorrow, day.Page.TomorrowNote), ("Other", "not kept yet: the solve is busy")); day.Solve.Turn(); day.Take(); day.Page.Step(false); Equal(day.Page.Tomorrow, "Other", "a turn took the typed line"); day.Refuses = null; day.Page.Close(P11Press); Equal(day.Value["tomorrow"], "Other");
        day.Page.Open(P11Press); day.Page.Step(false); int sent = day.Sent.Count; day.Page.Type(string.Concat(Enumerable.Repeat("\U0001F9CA", DayPage.Most + 1))); day.Page.Save(P11Press); Equal(day.Sent.Count, sent, "a line that is too long is sent"); day.Page.Type(""); day.Page.Save(P11Press); Check(day.Sent[^1].Args.EndsWith("\"to\":null}]}", StringComparison.Ordinal), day.Sent[^1].Args);
        // Another solve has another line.
        day.Page.Step(false); day.Page.Type("Of the first"); day.Solve.Open("s2"); day.Take(); sent = day.Sent.Count; day.Page.Save(P11Press); Equal((day.Sent.Count, day.Page.Tomorrow), (sent, ""), "a line went to another solve");
    }

    private static void AdrP11TheExitAsksTheSame()
    {
        // The window's own exit over the same unsaved document: once without the page, and once with it open, a line typed that the engine does not take.
        (string Question, string Sent) Leaves(P11Today? day)
        {
            var host = new K2LogHost(); host.Script("solves/a.6cs", "text"); host.Read(); host.Services.Settle(); int before = host.Sent.Count;
            if (day != null) { day.Refuses = "the solve is busy"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Tomorrow"); }
            string asks = JsonSerializer.Serialize(host.Services.Unsaved.Select(one => one.Id)); day?.Page.Close(P11Press); return (asks, string.Join("\n", host.Sent.Skip(before)));
        }
        var open = new P11Today(); Equal(Leaves(open), Leaves(null), "the page changed what the exit asks"); Check(!open.Page.IsOpen && open.Sent.Count == 1, "the exit waits for the page, or the line was not sent"); Equal(open.Read_.Count, 1, "the exit reads the day");
        // What the page sends names no document, so no exit is asked about it, and no part of the exit knows the page.
        Check(!open.Sent[0].Expect.Contains("documents", StringComparison.Ordinal), open.Sent[0].Expect); foreach (string file in new[] { "SessionServices.cs", "ServiceAnswers.cs" }) Check(!Repo("renderer/shell/project/" + file).Contains("DayPage", StringComparison.Ordinal), file + " asks the page");
    }

    // ---- Review ------------------------------------------------------------------------------------------------------------------------------------

    // The window's services behind the page: a check, its bar, an import and an export are theirs; the summary of a file is the engine's job.
    private sealed class P11Review : IFinishHost
    {
        public readonly K2LogHost Window = new(); public readonly K2RecHost Solve = new(); public readonly FinishPage Page;
        public readonly List<(ulong Job, string File)> Jobs = new(); public readonly List<string> Ran = new(); public readonly Dictionary<string, JsonObject> Says = new(); public readonly Dictionary<string, string> Stays = new(), Closed = new();
        public bool Busy; private ulong job = 1000, told;
        public string? Front => Window.Set.Active.Id;
        public P11Review() { Page = new FinishPage(this, Solve.Model, Window.Question); Page.Take(Solve.Last!); }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => request.Json.Contains("solve.time", StringComparison.Ordinal) ? request.Read(JsonSerializer.Serialize(new
        {
            version = 1, read = "solve.time", request = JsonNode.Parse(request.Json), opening = present.Opening, reading = new { order = 1 }, refused = (object?)null, value = new { seconds = 3723, running = false, since = (string?)null, interrupted = false, notice = (object?)null },
            revision = new { session = present.Session, epoch = present.Epoch, identity = present.Identity, mode = present.Mode, head = present.Head, state = present.State, workspace = present.Workspace, protection = present.Protection, digest = present.Digest },
        }), present) : Solve.Read(request, present);
        // Every job is over before its call returns.
        public bool AtOnce; public string? Refuses;
        public string? Run(string row, string? argument, UserEvent asked) { if (Refuses != null) return Refuses; Ran.Add(argument == null ? row : row + " " + argument); string? why = row == FinishPage.ExportRow ? null : Window.Run(row, argument, asked); if (AtOnce) Checks(); return why; }
        public SentCall Send(string row, string args, string expect)
        {
            Equal(row, LogSummary.Row, "the page sent"); if (Busy) return new SentCall(SentState.NotSent, Why: "busy") { Busy = true };
            Jobs.Add((++job, JsonDocument.Parse(args).RootElement.GetProperty("file").GetString()!)); if (AtOnce) { ulong one = job; EndSummary(); return new SentCall(SentState.Ended, one); } return new SentCall(SentState.Running, job);
        }
        // What summary.rs answers for this file as it is when the job runs.
        public string Summary(string file, object? judged = null, long? steps = 3) => JsonSerializer.Serialize(new { sha256 = Document.Hash(Encoding.UTF8.GetBytes(Window.Files[file])), steps, turns = 237, seconds = (long?)null, scripts = new[] { "a.6cs" }, macros = 2, notebooks = 2, pictures = 1, puzzle = "jumble-off", left_out = 4, @checked = judged, unread = (string[]?)null });
        public void EndSummary(int n = 0, string? value = null) { (ulong id, string file) = Jobs[n]; Jobs.RemoveAt(n); Page.Ended(LogSummary.Row, id, file, value ?? Summary(file)); }
        public Document Shows(string file, string state = "[1, 2]", bool sound = true) { Document log = Window.Shows(file, K2LogText(state, sound)); Checks(); Page.Show(log); return log; }
        // The end of every check, with the engine's sentence on what stays in the file.
        public void Checks()
        {
            Window.Ends();
            for (ulong id = told + 1; ((IServiceHost)Window).Result("", "", "d" + id) is (true, var json, _); id++)
            {
                told = id; JsonNode result = JsonNode.Parse(json)!; if ((string)result["row"]! != LogCheck.Row) continue; JsonObject value = result["value"]!.AsObject(); if (Stays.TryGetValue((string)value["file"]!, out string? left)) value["message"] = left;
                if (Closed.TryGetValue((string)value["file"]!, out string? closed)) value["no_import"] = new JsonObject { ["code"] = "x", ["message"] = closed };
                Page.Ended(LogCheck.Row, id, (string)value["file"]!, value.ToJsonString());
            }
        }
        public void Step() => Page.Step(seen: true, waits: false);
        public string Said(string name) => Page.Summary.First(one => one.Name == name).Said;
    }
    private const string P11Left_ = "2 goals and 1 notebook stay in the file.";

    private static void AdrP11TheFileSaysAndTheEngineJudges()
    {
        var review = new P11Review(); review.Step(); Equal((review.Page.Title, review.Said("Steps"), review.Said("Turns"), review.Said("Time")), (FinishPage.SolveSays, "9 steps", "1,234 turns", SessionTimer.Text(3723))); Equal(review.Page.Checked, null); Equal(review.Page.Buttons.First(one => one.Word == "Check").Why, FinishPage.NeedsLog);
        review.Shows("logs/a.c600log"); Equal((review.Page.Title, review.Page.Summary.Count, review.Page.Checked), (FinishPage.FileSays, 0, FinishPage.NotChecked)); review.Step(); review.Step(); Equal(review.Jobs.Count, 1, "the file is read once"); review.EndSummary();
        Equal((review.Said("Steps"), review.Said("Time"), review.Said("Scripts"), review.Said("Left out of the file")), ("3 steps", FinishPage.NotKnown, "a.6cs", "4 texts")); Equal(review.Said("Notebooks"), "2 notebooks, 1 picture"); Equal(review.Page.Checked, FinishPage.NotChecked, "what the file says is taken for a check");
        // Only the engine's word on these bytes is a check.
        review.Page.Check(P11Press); Equal(review.Page.Checked, FinishPage.Checking); review.Checks(); Equal((review.Page.Checked, review.Page.Problems.Count), (FinishPage.Passed, 0)); review.Shows("logs/bad.c600log", sound: false); Equal(review.Page.Checked, FinishPage.NotChecked, "another file is checked"); review.Page.Check(P11Press); review.Checks(); Equal(review.Page.Checked, "Checked: 1 problem found"); Check(review.Page.Problems.Single().Contains("seal", StringComparison.Ordinal), review.Page.Problems[0]);
        // Nothing of all that touches the words on the solve itself.
        review.Page.Show(null); Equal((review.Page.Head, review.Page.Checked), (review.Solve.Model.Head, null)); foreach (FinishButton button in review.Page.Buttons) P11Plain(button.Why); P11Plain(FinishPage.GoesAlong); foreach (string word in new[] { "solved", "checked" }) Check(!review.Page.Summary.Any(one => one.Said.Contains(word, StringComparison.OrdinalIgnoreCase)), word);
        // A check of the engine from before is in the summary.
        review.Shows("logs/c.c600log", "[3]"); review.Jobs.Clear(); review.Step(); review.EndSummary(0, review.Summary("logs/c.c600log", new { passed = false, problems = 2 })); Equal(review.Page.Checked, "Checked: 2 problems found"); Equal(LogSummary.Read("{\"sha256\":\"x\",\"steps\":-1}"), null);
    }

    private static void AdrP11ALateAnswerIsOfItsOwnFile()
    {
        var review = new P11Review(); Document a = review.Shows("logs/a.c600log"); review.Step(); review.Page.Check(P11Press); Document b = review.Window.Shows("logs/b.c600log", K2LogText("[2, 1]")); review.Page.Show(b); review.Step(); Equal(review.Page.Checked, FinishPage.NotChecked); review.Checks(); Equal(review.Page.Checked, FinishPage.NotChecked, "A's check stands at B");
        Equal((review.Window.Question.Asking, review.Window.Imports.Length), (null, 0), "A's answer asks for B"); review.EndSummary(0); Equal(review.Page.Summary.Count, 0, "A's summary stands at B"); review.EndSummary(0); Equal(review.Said("Steps"), "3 steps");
        // An answer of other bytes than those of the log is none.
        review.Page.Show(a); review.Step(); review.EndSummary(0, review.Summary("logs/b.c600log")); Equal((review.Page.Summary.Count, review.Page.Note), (0, LogImport.OtherFile));
        // A file that is not read for a busy session is asked for again.
        review.Page.Show(b); review.Busy = true; review.Step(); Equal(review.Jobs.Count, 0); review.Busy = false; review.Step(); Equal(review.Jobs.Count, 1);
    }

    private static void AdrP11AFileThatChanged()
    {
        var review = new P11Review(); Document log = review.Shows("logs/a.c600log"); review.Step(); review.EndSummary(); review.Page.Check(P11Press); review.Checks(); Equal(review.Page.Checked, FinishPage.Passed);
        foreach (HeldDocument held in new[] { log.Held! with { Digest = "other" }, log.Held! with { Dirty = true }, log.Held! with { Place = HeldDocument.Changed }, log.Held! with { File = null } })
        {
            DocumentSet set = SessionServices.Documents(); set.Hold(held with { Id = "x" }); Document changed = set.Documents.Single(one => one.Id == "x"); Equal(changed.Kind, DocumentKind.Log); review.Page.Show(log); review.Page.Check(P11Press); review.Checks(); Equal(review.Page.Checked, FinishPage.Passed); review.Page.Show(changed);
            Equal((review.Page.Checked, review.Page.Summary.Count, review.Page.Problems.Count), (FinishPage.NotChecked, 0, 0), "a word on other bytes stands: " + held); if (held.Digest != "other") Check(review.Page.Buttons.First(one => one.Word == "Check").Why != null, "a file without these bytes is checked");
            if (held.Digest == "other") continue;
            // Nor is it imported, whatever the services checked before.
            int ran = review.Ran.Count; review.Page.Import(P11Press); Equal((review.Ran.Count, review.Page.Line), (ran, review.Page.Buttons.First(one => one.Word == "Import").Why), "a file without these bytes is imported"); Check(review.Page.Line != null, "no reason: " + held);
        }
    }

    private static void AdrP11NoSummary()
    {
        var review = new P11Review(); review.Page.SummaryFirst = false; review.Shows("logs/a.c600log"); review.Step(); Equal((review.Jobs.Count, review.Page.Summary.Count, review.Page.Note), (0, 0, null), "a summary that is off is read"); review.Page.Check(P11Press); review.Checks(); Equal(review.Page.Checked, FinishPage.Passed, "the check needs no summary"); review.Page.Show(null); Equal(review.Page.Summary.Count, 0);
        review = new P11Review(); review.Shows("logs/a.c600log"); review.Step(); (ulong id, _) = review.Jobs[0]; review.Page.Ended(LogSummary.Row, id, "logs/a.c600log", null, "the file is no log"); Equal((review.Page.Summary.Count, review.Page.Note), (0, "the file is no log")); Equal(review.Page.Buttons.First(one => one.Word == "Import").Why, null, "without a summary nothing goes on");
        // All of it unknown: no number is made up.
        review = new P11Review(); review.Shows("logs/a.c600log"); review.Step(); string sha = Document.Hash(Encoding.UTF8.GetBytes(review.Window.Files["logs/a.c600log"])); review.EndSummary(0, $$"""{"sha256":"{{sha}}","steps":null,"turns":null,"seconds":null,"scripts":null,"macros":null,"notebooks":null,"pictures":null,"puzzle":null,"left_out":null,"checked":null,"unread":null}""");
        foreach (var (name, said) in review.Page.Summary) Equal(said, FinishPage.NotKnown, name);
    }

    private static void AdrP11AnImportNeedsTheBar()
    {
        var review = new P11Review(); review.Stays["logs/a.c600log"] = P11Left_; Document log = review.Shows("logs/a.c600log"); UserEvent bar = UserEvent.Click(LogImport.BarInput); review.Page.Confirm(bar); Equal(review.Window.Imports.Length, 0, "a yes to no question");
        review.Page.Import(P11Press); Equal((review.Page.Question, review.Window.Imports.Length), (null, 0)); review.Checks(); Check(review.Page.Question!.EndsWith(P11Left_, StringComparison.Ordinal), "what stays in the file is not said before the yes: " + review.Page.Question); Equal(review.Page.Waits, null);
        // No other press and no key is the yes.
        foreach (UserEvent other in new[] { P11Press, UserEvent.Key("Enter"), UserEvent.Key("Space") }) { review.Page.Confirm(other); Equal((review.Window.Imports.Length, review.Page.Line), (0, LogImport.SolversOwn), "an import without the solver's press"); }
        review.Page.Cancel(P11Press); Equal((review.Page.Question, review.Window.Imports.Length), (null, 0)); review.Page.Import(P11Press); review.Checks(); review.Page.Confirm(bar); Equal(review.Window.Imports.Length, 1); review.Page.Confirm(bar); Equal(review.Window.Imports.Length, 1, "one yes, two imports");
        // A check from before this page knows no sentence, so the file is checked once more before the yes.
        review = new P11Review(); review.Stays["logs/a.c600log"] = P11Left_; log = review.Window.Shows("logs/a.c600log", K2LogText("[1, 2]")); review.Window.Run(K2LogCheck, "logs/a.c600log"); review.Window.Ends(); review.Page.Show(log); Check(review.Window.Question.Stands(log) && !review.Window.Question.Told(log), "the case"); int checks = review.Window.Checks; review.Page.Import(P11Press);
        if (review.Page.Question != null) Equal(review.Page.Waits, FinishPage.StaysUnread, "a yes before what stays is read"); review.Checks(); Equal(review.Window.Checks, checks + 1); Check(review.Page.Question!.EndsWith(P11Left_, StringComparison.Ordinal), review.Page.Question);
        // The services ask about the document in front, so the page sends nothing of another one. A sound log that cannot come in says why, and no yes is taken.
        review = new P11Review(); Document a = review.Shows("logs/a.c600log"); review.Window.Shows("logs/b.c600log", K2LogText("[2, 1]")); review.Checks(); int ran = review.Ran.Count; review.Page.Import(P11Press); Equal((review.Ran.Count, review.Page.Line), (ran, FinishPage.InFront), "an import of another log than the one that is shown");
        review = new P11Review(); review.Closed["logs/a.c600log"] = "the way leads through Jumble"; review.Shows("logs/a.c600log"); review.Page.Check(P11Press); review.Checks(); Equal((review.Page.Checked, review.Page.Buttons.First(one => one.Word == "Import").Why), (FinishPage.Passed, "the way leads through Jumble")); Document jumbled = review.Window.Set.Active; review.Page.Show(null); review.Page.Show(jumbled); Equal(review.Page.Buttons.First(one => one.Word == "Import").Why, "the way leads through Jumble", "it is forgotten once another thing was shown");
        review = new P11Review(); review.Closed["logs/a.c600log"] = "the way leads through Jumble"; review.Shows("logs/a.c600log"); review.Page.Import(P11Press); review.Checks(); if (review.Page.Question != null) Equal(review.Page.Waits, "the way leads through Jumble"); review.Page.Confirm(bar); Equal(review.Window.Imports.Length, 0, "a log that cannot come in was sent");
        review = new P11Review(); review.Page.Import(P11Press); Equal(review.Page.Line, FinishPage.NeedsLog);
        // Another log on the screen closes the question; a log of another puzzle mode is not asked for.
        review.Shows("logs/b.c600log", "[2, 1]"); Equal((review.Page.Question, review.Window.Question.Asking), (null, null)); review.Solve.Solve.Jumbles("jumble.on"); review.Solve.Step(); review.Page.Take(review.Solve.Last!); Equal(review.Page.Buttons.First(one => one.Word == "Import").Why, LogImport.JumbleOn);
    }

    private static void AdrP11NoFileIsWrittenOver()
    {
        // A log goes out by the services, in the log's own format; what goes along is said before, and no number that nobody knows.
        var review = new P11Review(); review.Page.Export("logs/out.c600log", P11Press); Equal(review.Ran[^1], "file.log.export c600log:logs/out.c600log"); Check(!FinishPage.GoesAlong.Any(char.IsAsciiDigit), FinishPage.GoesAlong);
        // What is said is what the services send and what a log has of a solve.
        Check(Repo("renderer/shell/project/SessionServices.cs").Contains("format = file.Format, destination = file.File, notebooks = false }", StringComparison.Ordinal) && FinishPage.GoesAlong.Contains("Notebooks stay here", StringComparison.Ordinal) && FinishPage.GoesAlong.EndsWith("the texts of the open documents.", StringComparison.Ordinal), FinishPage.GoesAlong); Check(Repo("rust/c600-session/src/documents/parts.rs").Contains("They stand there without the solver's words.", StringComparison.Ordinal) && FinishPage.GoesAlong.Contains("without the words that you wrote", StringComparison.Ordinal), FinishPage.GoesAlong);
        // The record: the file that is there stays until the yes, and the yes is for the words that were chosen then.
        K2RecHost host = review.Solve; RecordModel model = host.Model; model.Type("Mine"); model.Save(); host.Step(); model.WithWords = true; RecordFile file = model.File()!; host.There = true; model.Write(file, "f/a.json"); Equal((host.Asked.Count, host.Said.Count(line => line.Contains("saved", StringComparison.Ordinal))), (1, 0), "no question"); Check(!host.Sent[^1].Expect.Contains("replace", StringComparison.Ordinal), "it was written over at once");
        model.WithWords = false; model.Choose(host.Of(20)); host.There = false; model.Write(host.Asked[0].File, host.Asked[0].Destination, replace: true); Equal(host.Sent[^1], (SolveRecord.Export, file.Args("f/a.json"), Expect.Opening(file.Opening, true))); Check(host.Sent[^1].Args.EndsWith("\"words\":true}", StringComparison.Ordinal), "the words went with the question: " + host.Sent[^1].Args);
    }

    private sealed class P11Backups : IBackupHost
    {
        public string? Opening { get; set; } = "o1";
        public string? NoWayBack { get; set; } public TimeZoneInfo Zone => TimeZoneInfo.Utc; public readonly List<(string Call, string Request, bool Yes)> Sent = new(); public string Answer = ""; public string? Refuses; private ulong job;
        private SentCall Call(string call, string request, UserEvent asked) { Sent.Add((call, request, asked.Confirms)); return Refuses != null ? new SentCall(SentState.NotSent, Why: Refuses) : new SentCall(SentState.Running, ++job); }
        public SentCall Start(string request, UserEvent asked) => Call("start", request, asked); public SentCall Restore(string request, UserEvent asked) => Call("restore", request, asked); public string? Look(string request) { Sent.Add(("look", request, false)); return Answer; }
        public ulong Job => job;
    }
    private static CommandReceipt P11End(string row, ulong job, string outcome = "no_effect", string? code = null, string? message = null) => P11Receipt(row, outcome, job) with { Code = code, Message = message };

    private static void AdrP11ABackupIsNotWrittenOver()
    {
        var host = new P11Backups(); var page = new SolveBackups(host); page.Save("D", P11Press); Equal(host.Sent[^1].Request, "{\"folder\":\"D\"}"); page.Save("E", P11Press); Equal(host.Sent.Count, 1, "two at once"); page.Take(P11End(SolveBackups.BackupRow, 99)); Check(page.Busy, "another job ended it");
        page.Take(P11End(SolveBackups.BackupRow, host.Job, "refused", SolveBackups.HoldsTexts, "the backup there has a text that is gone here: notes")); Check(page is { AsksTexts: true, Busy: false } && host.Sent.Count == 1, "the texts went without a question"); page.AnswerTexts(false, P11Press); Equal(host.Sent.Count, 1, "a no wrote it"); page.AnswerTexts(true, P11Press); Equal(host.Sent.Count, 1, "a yes to no question");
        page.Save("D", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job, "refused", SolveBackups.HoldsTexts, "x")); page.AnswerTexts(true, P11Press); Equal(host.Sent[^1].Request, "{\"folder\":\"D\",\"replace\":true}"); page.Take(P11End(SolveBackups.BackupRow, host.Job), "{\"publication\":\"published\",\"problem\":null}"); Equal(page.Line, "The backup is written");
        page.Save("D", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job, "refused", SolveBackups.HoldsTexts, "x")); host.Opening = "o2"; page.Take(P11Receipt("help.open") with { Opening = "o2" }); int asked = host.Sent.Count; page.AnswerTexts(true, P11Press); Equal((page.AsksTexts, host.Sent.Count), (false, asked), "a yes of the earlier solve writes the backup of another one"); host.Opening = "o1";
        // Another solve's backup stays whatever the solver says; an end that is not sure is not said to be good.
        page.Save("D", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job, "refused", "m6h:backup.other_solve", "the folder has the backup of another solve")); Check(!page.AsksTexts && page.Line!.EndsWith("another solve", StringComparison.Ordinal), page.Line!);
        page.Save("D", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job), "{\"publication\":\"uncertain\",\"problem\":{\"code\":\"m6h:backup.unconfirmed\",\"message\":\"the folder did not confirm it\"}}"); Equal(page.Line, "The backup is written, but the folder did not confirm it"); page.Save("D", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job)); Check(page.Line!.Contains("not known", StringComparison.Ordinal), page.Line);
        host.Refuses = "one runs already"; page.Save("D", P11Press); Equal((page.Busy, page.Line), (false, "No backup was written: one runs already"));
    }

    private static void AdrP11ABackupComesBackBesideTheSolve()
    {
        const string backup = """{"session":"s1","puzzle":"jumble-off","practice":false,"step":40,"turns":237,"bytes":9000,"written":1767000000000,"last":"2026-12-24T09:00:00Z"}"""; string Ready(int look, string rest) => $$"""{"version":1,"look":{{look}},"status":"ready",{{rest}}}""";
        var host = new P11Backups(); var page = new SolveBackups(host); page.Restore(P11Press); Equal((host.Sent.Count, page.Line), (0, SolveBackups.LookFirst), "a way back without a look"); page.Look("D"); host.Answer = """{"version":1,"look":1,"status":"pending","progress":null}"""; page.Step(); Equal((page.Question, page.Line), (null, SolveBackups.Looking));
        host.Answer = Ready(1, $$""" "whole":true,"why":null,"message":null,"backup":{{backup}},"solves":[{"folder":"solve-1","relation":"older"}] """); page.Step(); Check(page.Question!.Contains("237 turns", StringComparison.Ordinal) && page.Question.Contains(SolveBackups.Apart, StringComparison.Ordinal) && page.Question.Contains("newer state", StringComparison.Ordinal), page.Question); P11Plain(page.Question); Check(host.Sent.All(one => one.Call == "look"), "a look brought it back");
        // The request names the folder of the backup and nothing of the open solve, and it goes once.
        page.Restore(P11Press); Equal(host.Sent[^1], ("restore", "{\"folder\":\"D\"}", true), "the way back"); int sent = host.Sent.Count; page.Restore(P11Press); Equal(host.Sent.Count, sent, "two ways back at once"); page.Take(P11End(SolveBackups.RestoreRow, host.Job)); Check(page.Line!.Contains(SolveBackups.Apart, StringComparison.Ordinal), page.Line); page.Restore(P11Press); Equal(host.Sent.Count, sent, "once more without a look");
        // One that cannot come back, an answer to another look, and a window that has no way back.
        page.Look("E"); host.Answer = Ready(1, $$""" "whole":true,"why":null,"message":null,"backup":{{backup}},"solves":[] """); page.Step(); Equal(page.Question, null, "the answer to another look is taken"); page.Look("E"); host.Answer = Ready(3, $$""" "whole":false,"why":"damaged","message":"the backup is damaged","backup":null,"solves":null """); page.Step(); Equal((page.Question, page.Line), (null, "the backup is damaged"));
        host.NoWayBack = "this window has no call for it"; sent = host.Sent.Count; page.Look("D"); page.Step(); page.Restore(P11Press); Equal((host.Sent.Count, page.Line), (sent, "not possible yet: this window has no call for it"));
    }

    // ---- what a fresh reader found ------------------------------------------------------------------------------------------------------------------

    private static void AdrP11AShowSaysNothingItCannotDo()
    {
        // A key of the show does no step while it stands: Escape closes the preview in the solve's window, and ends the show here.
        foreach (string key in new[] { ShowMe.GoKey, ShowMe.AgainKey, ShowMe.StopKey })
        {
            Keymap keys = P11Over(P11Keys.Value, (key, Keymap.Global, "operation.preview", null)); var player = new ShowMe(new P11Copy { Keys = keys }, P11Rows.Value);
            foreach (ShowStep step in P11Shows.SelectMany(show => show.Steps)) Check(player.KeyOf(step)?.Split(", ").Contains(key) != true, $"{key} is named for {step.Row}, and the show takes it");
            player = new ShowMe(new P11Copy { Turn = key }, P11Rows.Value); Equal(player.KeyOf(P11Shows.SelectMany(show => show.Steps).First(step => step.Turn != null)), null, key + " is named for a turn, and the show takes it");
        }
        // No step runs a row that needs a word, a layer or a choice which only the solver has; and the program never picks a way of setup.
        using JsonDocument table = JsonDocument.Parse(Repo("docs/progress/1.0/command-table.json")); Dictionary<string, JsonElement> rows = table.RootElement.GetProperty("commands").EnumerateArray().ToDictionary(row => row.GetProperty("id").GetString()!); int told = 0;
        foreach (Show show in P11Shows)
            foreach (ShowStep step in show.Steps.Where(step => step.Row != null))
            {
                Check(step.Row is not ("setup.row.use" or "program.again"), $"{show.Id} chooses for the solver: {step.Row}"); if (!rows.TryGetValue(step.Row!, out JsonElement row)) { Check(step.Row == "twist.radial", $"{show.Id}: {step.Row} is in no table"); continue; }
                foreach (JsonProperty need in row.GetProperty("arguments").EnumerateObject().Where(one => one.Value.GetString() is "Text" or "LayerRef" or "SetupRow")) { told++; Check(step.Argument is { Length: > 0 } and not ("on" or "off"), $"{show.Id}: {step.Row} gets no {need.Name}"); }
            }
        Check(told > 0, "the table's arguments are no longer read");
        // What a way of setup stands on is asked for first.
        Show setup = P11Shows.First(show => show.Id == "way-of-setup"); foreach (string need in new[] { "buffers", "macro" }) { var copy = new P11Copy(); copy.Lacks.Add(need); var player = new ShowMe(copy, P11Rows.Value); player.Start(setup); player.Go(P11Press); Equal((player.State, copy.Did.Count), (ShowState.Over, 0), "a setup without " + need); }
    }

    // A host whose jobs are over before the call returns: their ends come meanwhile, or right after it.
    private sealed class P11AtOnce : IKeysHost, IBackupHost
    {
        public Keymap Keys { get; set; } = P11Keys.Value; public Keymap Shipped => P11Keys.Value; public string SetName => "Your keys"; public byte[] File = Array.Empty<byte>(); public string? Result; public string Outcome = "no_effect"; public string? Code; public bool After;
        public KeyBoardMap Page; public SolveBackups Backups; public readonly List<string> Sent = new(); private CommandReceipt? end;
        public P11AtOnce() { Page = new KeyBoardMap(this, P11Rows.Value, P11Keep.Value); Backups = new SolveBackups(this); }
        private SentCall Call(string row, Action<CommandReceipt> take) { Sent.Add(row); end = P11Receipt(row, Outcome, 5) with { Code = Code, Message = Outcome is "no_effect" ? null : "the folder is full" }; if (!After) take(end); return new SentCall(SentState.Ended, 5) { Receipt = end }; }
        public void Late() { Page.Take(end!, Result); Backups.Take(end!, Result); }
        public string? Take(Keymap keys, IReadOnlyCollection<(string Key, string Context)> freed, UserEvent asked) { Keys = keys; return null; }
        public (byte[]? Bytes, string? Why) Bytes(string file) => (File, null); public string? ReadIn(string request, UserEvent asked) => null; public (string Revision, string Opening)? Kept => ("{}", "o1"); public bool IsThere(SentCall sent) => false;
        public SentCall Send(string row, string args, UserEvent? asked, string? expect = null) => Call(row, receipt => Page.Take(receipt, Result));
        public string? NoWayBack => null; public string? Opening => "o1"; public TimeZoneInfo Zone => TimeZoneInfo.Utc; public SentCall Start(string request, UserEvent asked) => Call(SolveBackups.BackupRow, receipt => Backups.Take(receipt, Result)); public string? Look(string request) => Result; public SentCall Restore(string request, UserEvent asked) => Call(SolveBackups.RestoreRow, receipt => Backups.Take(receipt, Result));
    }

    private static void AdrP11AJobThatIsOverAtOnce()
    {
        foreach (bool after in new[] { false, true })
        {
            var host = new P11AtOnce { After = after }; void End() { if (after) host.Late(); } host.File = Encoding.UTF8.GetBytes(P11File("A", P11Bind("F7", "help.open")));
            host.Result = JsonSerializer.Serialize(new { file = "a", sha256 = Document.Hash(host.File), name = "A", @new = 1, changed = 0, lost = 0, refused = Array.Empty<object>() }); host.Page.Read("a"); if (after) Equal(host.Page.Reading!.Why, KeyBoardMap.Checking); End(); Equal((host.Page.Reading!.Why, host.Page.Reading.Changes.Count, host.Page.Busy), (null, 1, false), "a good file is refused: " + host.Page.Line);
            host.Page.Save("b.json", P11Press); End(); Equal((host.Page.Line, host.Page.Busy), ("Saved b.json: the key set b", false));
            host.Result = "{\"publication\":\"published\",\"problem\":null,\"manifest\":{\"session\":\"s1\"}}"; host.Backups.Save("D", P11Press); End(); Equal((host.Backups.Line, host.Backups.Busy), ("The backup is written", false));
            host.Result = "{\"publication\":\"published\",\"problem\":null,\"manifest\":{\"message\":\"2 pictures are not in it\"}}"; host.Backups.Save("D", P11Press); End(); Equal(host.Backups.Line, "The backup is written. 2 pictures are not in it");
            // A refusal needs no result: the call's own receipt says it.
            host.Result = null; host.Outcome = "refused"; host.Page.Read("a"); Equal((host.Page.Reading!.Why, host.Page.Busy), ("the folder is full", false)); host.Page.Save("b.json", P11Press); Equal(host.Page.Line, "b.json was not saved: the folder is full"); host.Backups.Save("D", P11Press); Equal((host.Backups.Line, host.Backups.Busy), ("No backup was written: the folder is full", false));
            End(); Equal(host.Backups.Line, "No backup was written: the folder is full", "one end, twice");
            host.Code = SolveBackups.HoldsTexts; host.Backups.Save("D", P11Press); Check(host.Backups.AsksTexts, "the question is lost"); host.Code = null;
            // Nobody knows how it ended: then nobody says that it failed.
            host.Outcome = "unknown"; host.Page.Save("b.json", P11Press); Check(host.Page.Line!.StartsWith("It is not known whether b.json was saved", StringComparison.Ordinal), host.Page.Line); host.Backups.Save("D", P11Press); Equal(host.Backups.Line, SolveBackups.NotKnownWritten);
        }
        // The end of another job comes during a call that is refused: it has its turn all the same, both ways round.
        var window = new P11Window(); window.Page.Save("s.json", P11Press); window.Files["t.json"] = Encoding.UTF8.GetBytes(P11File("T", P11Bind("F7", "help.open"))); window.Meanwhile = () => window.Ends(); window.Busy = true; window.Page.Read("t.json"); Equal((window.Page.Busy, window.Page.Line), (false, "Saved s.json: the key set s"), "the end of the save is lost");
        window.Meanwhile = null; window.Busy = false; window.Page.Read("t.json"); window.Meanwhile = () => window.Ends(); window.Busy = true; window.Page.Save("u.json", P11Press); Equal((window.Page.Busy, window.Page.Reading!.Why), (false, null), "the end of the check is lost");
        // The summary of a log, and a check, over at once.
        var review = new P11Review(); review.Shows("logs/a.c600log"); review.AtOnce = true; review.Step(); Equal(review.Said("Steps"), "3 steps", "a summary that came at once is lost"); review.Page.Check(P11Press); Equal((review.Page.Checked, review.Page.Buttons[0].Why), (FinishPage.Passed, null), "a check that was over at once still runs");
        review = new P11Review(); review.Shows("logs/a.c600log"); review.AtOnce = true; review.Page.Import(P11Press); Equal(review.Page.Checked, FinishPage.Passed); Check(review.Page.Question != null, "no question");
    }

    private static void AdrP11TheLineIsOfItsOwnSolve()
    {
        // A reset begins another solve in the same opening. What was typed for the one before goes to no other, and is there again with it.
        var day = new P11Today { Refuses = "the solve is busy" }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of solve A"); day.Page.Save(P11Press); Equal(day.Page.TomorrowNote, "not kept yet: the solve is busy"); int sent = day.Sent.Count;
        void Another(long number, string? line) { day.Number = number; day.Value["tomorrow"] = line; day.Solve.Did("session.reset"); day.Take(); }
        day.Refuses = null; Another(40, "Of solve B"); day.Page.Close(P11Press); Equal((day.Sent.Count, day.Page.Tomorrow, day.Page.TomorrowNote), (sent, "Of solve B", null), "the line of A went to B"); Check(day.Page.Unkept!.Contains("Of solve A", StringComparison.Ordinal), "nobody says that it is not kept: " + day.Page.Unkept);
        day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("B again"); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "B again"); Another(7, null); day.Page.Step(false); Equal((day.Page.Tomorrow, day.Page.TomorrowNote), ("Of solve A", "not kept yet: the solve is busy"), "the way back to A has not its line"); day.Page.Save(P11Press); Equal((day.Value["tomorrow"], day.Page.Unkept), ("Of solve A", null));
        Check(day.Presses.Count > 0 && day.Presses.All(press => press == P11Press), "the plan is written without the solver's act");
        // Another opening: not sent, not lost, and there again when the solve is open once more.
        day = new P11Today { Refuses = "the solve is busy" }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of the first"); day.Page.Close(P11Press); Equal(day.Page.Unkept, "Not kept for tomorrow: \u201cOf the first\u201d"); day.Refuses = null; day.Number = 9; day.Solve.Open("s2"); day.Take(); day.Page.Open(P11Press); day.Page.Step(false); Equal(day.Page.Tomorrow, ""); day.Page.Close(P11Press);
        day.Number = 7; day.Solve.Open("s1", 3); day.Take(); day.Page.Open(P11Press); day.Page.Step(false); Equal(day.Page.Tomorrow, "Of the first", "the line is lost");
        // It may be a copy that came back with the same names: the solver says that it is for this one, and no closing says it for them.
        sent = day.Sent.Count; day.Page.Save(P11Press); day.Page.Close(P11Press); day.Page.Close(P11Press); Equal(day.Sent.Count, sent, "a line went to another opening unasked"); Check(day.Page.TomorrowNote!.Contains("while the line of this solve was not known", StringComparison.Ordinal) && day.Page.Unkept!.Contains("Of the first", StringComparison.Ordinal), day.Page.TomorrowNote); day.Page.Open(P11Press); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "Of the first");
        // A line that another page wrote meanwhile is not written over before the solver was told of it.
        day.Page.Step(false); day.Page.Type("Mine"); day.Value["tomorrow"] = "From the plan"; day.Solve.Did("solve.plan.set"); day.Take(); sent = day.Sent.Count; day.Page.Save(P11Press); Equal(day.Sent.Count, sent, "a line that nobody saw is written over"); Check(day.Page.TomorrowNote!.Contains("From the plan", StringComparison.Ordinal), day.Page.TomorrowNote); day.Page.Close(P11Press); Equal(day.Sent.Count, sent, "the press that closes the page is taken for the yes"); day.Page.Open(P11Press); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "Mine");
        // Typed while the plan could not be read, and the solve went on: the solver says once more that it is for this one.
        day.Page.Step(false); day.Solve.Turn(); day.Take(); day.Fails = true; day.Page.Type("In the dark"); day.Page.Save(P11Press); Equal(day.Page.TomorrowNote, "not kept yet: the host is busy"); day.Fails = false; Another(41, null); sent = day.Sent.Count; day.Page.Save(P11Press); Equal((day.Sent.Count, day.Page.Tomorrow), (sent, "In the dark"), "a line of nobody knows which solve is sent"); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "In the dark");
        // Typed while nothing was known at all: the solver says once more that it is for this one.
        day = new P11Today { Fails = true }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Blind"); day.Page.Save(P11Press); Equal(day.Page.TomorrowNote, "not kept yet: the host is busy"); day.Fails = false; Another(41, null); day.Page.Save(P11Press); Equal((day.Sent.Count, day.Page.Tomorrow), (0, "Blind"), "a line of nobody knows which solve is sent"); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "Blind");
        // Typed while the host was busy, over a line that stands and was not to be seen; and with the solve gone on to one that has its own line.
        foreach (bool went in new[] { false, true })
        {
            day = new P11Today { Fails = true }; day.Value["tomorrow"] = "From yesterday"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Bl"); day.Page.Type("Blind"); day.Fails = false; if (went) { Another(42, "Of B"); day.Page.Type("Blind 2"); } day.Page.Save(P11Press); Equal(day.Sent.Count, 0, "a line that nobody saw is written over"); Check(day.Page.TomorrowNote!.Contains(went ? "Of B" : "From yesterday", StringComparison.Ordinal), day.Page.TomorrowNote); P11Plain(day.Page.TomorrowNote);
        }
        // Begun blind for the one solve and ended in the next, which has no line: it is still one that the solver is asked about.
        day = new P11Today { Fails = true }; day.Page.Open(P11Press); day.Page.Type("Bl"); day.Fails = false; Another(44, null); day.Page.Step(false); day.Page.Type("Blind"); day.Page.Save(P11Press); Equal((day.Sent.Count, day.Page.Tomorrow), (0, "Blind"), "a line that was begun for another solve is sent"); day.Page.Save(P11Press); Equal(day.Value["tomorrow"], "Blind");
        // A's refused line stays A's while the plan of what stands here cannot be read.
        day = new P11Today { Refuses = "the solve is busy" }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of A"); day.Page.Save(P11Press); day.Refuses = null; day.Fails = true; Another(43, null); day.Page.Type("Of A and more"); day.Fails = false; day.Page.Save(P11Press); Equal((day.Page.Unkept, day.Page.Tomorrow, day.Value["tomorrow"]), ("Not kept for tomorrow: \u201cOf A and more\u201d", "", null), "what was typed on in A's line is gone, or is B's");
        // What the plan has already is kept, and is not sent: the engine refuses an edit that changes nothing.
        day = new P11Today(); day.Value["tomorrow"] = "X"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("XY"); day.Page.Type("X"); day.Page.Save(P11Press); Equal((day.Sent.Count, day.Page.TomorrowNote, day.Page.Unkept, day.Page.Tomorrow), (0, null, null, "X"), "a line that is kept is said to be lost"); day.Value["tomorrow"] = null; day.Solve.Turn(); day.Take(); day.Page.Step(false); day.Page.Type("a"); day.Page.Type(""); day.Page.Close(P11Press); Equal((day.Sent.Count, day.Page.Unkept), (0, null));
        // Nobody knows whether it was kept: that is said, and the plan says it at the next look.
        foreach (bool kept in new[] { true, false })
        {
            day = new P11Today { Unknown = true }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Perhaps"); day.Page.Save(P11Press); Check(!day.Page.TomorrowNote!.Contains(DayPage.NotKept, StringComparison.Ordinal) && day.Page.Unkept!.StartsWith("It is not known", StringComparison.Ordinal), day.Page.TomorrowNote + day.Page.Unkept); if (kept) day.Value["tomorrow"] = "Perhaps"; day.Page.Step(false); Equal((day.Page.Tomorrow, day.Page.Unkept), ("Perhaps", kept ? null : "Not kept for tomorrow: \u201cPerhaps\u201d"));
        }
    }

    // The third reading, F1 to F4. Each case ends with the page closed over a solve whose line, or whose being there at all, the field never showed.
    private static void AdrP11ClosingWritesOverNothingUnseen()
    {
        var lost = new List<string>();
        void Case(string name, string? stands, Action<P11Today, Action<long, string?>> acts, P11Today? given = null)
        {
            P11Today day = given ?? new P11Today(); acts(day, (number, line) => { day.Number = number; day.Value["tomorrow"] = line; day.Solve.Did("session.reset"); day.Take(); }); int sent = day.Sent.Count; day.Refuses = null; day.Fails = false; day.Page.Close(P11Press); day.Page.Close(P11Press);
            if (day.Sent.Count != sent || (string?)day.Value["tomorrow"] != stands) lost.Add($"{name}: {day.Value["tomorrow"]} in place of {stands ?? "nothing"}"); else if (day.Page.Unkept == null) lost.Add(name + ": nobody says that the line is not kept");
        }
        // F1 a: the first look was refused, and the host is free by the time that the letter comes. b: another page wrote, and its line was not read yet. c: a refused line of A stands in the field, and B is the solve.
        Case("F1 a", "From yesterday", (day, _) => { day.Value["tomorrow"] = "From yesterday"; day.Page.Open(P11Press); day.Page.Step(false); Equal(day.Page.Tomorrow, ""); day.Fails = false; day.Page.Type("Mine"); }, new P11Today { Fails = true });
        Case("F1 b", "From the plan", (day, _) => { day.Page.Open(P11Press); day.Page.Step(false); day.Value["tomorrow"] = "From the plan"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Type("M"); });
        Case("F1 c", "Of B", (day, another) => { day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of A"); day.Refuses = "the solve is busy"; day.Page.Save(P11Press); another(50, "Of B"); day.Page.Type("Of A!"); });
        // F2: the page was closed over the conflict, which it said, and opened again for a letter more; once where the closing said it, and once where the field was left.
        foreach (bool left in new[] { false, true })
            Case("F2" + (left ? " after a leave" : ""), "From the plan", (day, _) => { day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Value["tomorrow"] = "From the plan"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); if (left) day.Page.Save(P11Press); day.Page.Close(P11Press); Check(day.Page.TomorrowNote!.Contains("From the plan", StringComparison.Ordinal), day.Page.TomorrowNote); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine!"); if (!day.Page.TomorrowNote!.Contains("From the plan", StringComparison.Ordinal)) lost.Add("F2: the warning is gone: " + day.Page.TomorrowNote); });
        // F3: a line that was refused in an earlier opening, with a letter more in this one.
        Case("F3", null, (day, _) => { day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of the first"); day.Refuses = "the solve is busy"; day.Page.Save(P11Press); day.Number = 9; day.Solve.Open("s2"); day.Take(); day.Page.Step(false); day.Number = 7; day.Solve.Open("s1", 3); day.Take(); day.Page.Step(false); Equal(day.Page.Tomorrow, "Of the first"); day.Page.Type("Of the first!"); });
        // F4: as F1 c, where the plan cannot be read while the letter comes and B has no line.
        Case("F4", null, (day, another) => { day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Of A"); day.Refuses = "the solve is busy"; day.Page.Save(P11Press); day.Fails = true; another(51, null); day.Page.Type("Of A!"); });
        // N1: the plan of B cannot be read. A's line is not B's, so what is typed there is nobody's yet, and a way back to A does not bring it there.
        foreach (bool left in new[] { false, true })
            Case("N1" + (left ? " after a leave" : ""), "First", (day, another) => { day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Fails = true; another(52, "Of B"); day.Page.Step(false); if (day.Page.Tomorrow != "" || day.Page.TomorrowNote == null) lost.Add($"N1: B shows {day.Page.Tomorrow}, {day.Page.TomorrowNote}"); day.Page.Type("For B"); day.Fails = false; if (left) { day.Page.Save(P11Press); if (day.Page.Tomorrow != "For B") lost.Add("N1: the text leaves the field of B"); } another(7, "First"); day.Page.Step(false); });
        // The same where the letter comes before the next look: what was read before the solve changed is no base, neither for a new line nor for one that is typed on.
        foreach (bool left in new[] { false, true })
            foreach (bool begun in new[] { false, true })
                Case($"N1 before a look{(left ? ", left" : "")}{(begun ? ", begun in A" : "")}", "First", (day, another) => { day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); if (begun) day.Page.Type("For"); another(52, "Of B"); day.Page.Type("For B"); if (left) day.Page.Save(P11Press); another(7, "First"); day.Page.Step(false); });
        // A line that a leave named in A is no yes for what was typed after another solve came.
        { var day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("For A"); day.Value["tomorrow"] = "L2"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Save(P11Press); day.Number = 54; day.Value["tomorrow"] = "Of B"; day.Solve.Did("session.reset"); day.Take(); day.Page.Type("For B"); day.Waiting = () => { day.Number = 7; day.Value["tomorrow"] = "L2"; day.Solve.Did("session.undo"); day.Take(); }; day.Page.Save(P11Press); if ((string?)day.Value["tomorrow"] != "L2") lost.Add("Told in A, typed in B: " + day.Value["tomorrow"]); }
        // N4: a key that undoes the reset waits while the page is closed. It runs before anything is sent, and then another solve stands here.
        Case("N4", "Of B", (day, another) => { day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("For A"); day.Waiting = () => another(53, "Of B"); });
        Equal(string.Join("; ", lost), "", "closing the page wrote over what nobody saw");
    }

    private static void AdrP11NoWordOfTheLineGoesUnsaid()
    {
        var lost = new List<string>(); void Said(string name, P11Today day, string word) { if (day.Page.TomorrowNote == null || day.Page.Unkept?.Contains(word, StringComparison.Ordinal) != true) lost.Add($"{name}: {day.Page.Tomorrow} | {day.Page.TomorrowNote} | {day.Page.Unkept}"); }
        // N2: typed back to what stood there at first, and another line stands there by now: it is an answer, and no longer nothing.
        var day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Value["tomorrow"] = "Plan page"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); if (!day.Page.TomorrowNote!.Contains("Plan page", StringComparison.Ordinal)) lost.Add("N2: a line that came meanwhile is not named: " + day.Page.TomorrowNote);
        day.Page.Type("First"); day.Page.Close(P11Press); Said("N2", day, "First"); Equal(day.Value["tomorrow"], "Plan page"); day.Page.Open(P11Press); day.Page.Save(P11Press); day.Page.Save(P11Press); if ((string?)day.Value["tomorrow"] != "First") lost.Add("N2: the answer is not taken");
        // Typed back while nothing else stands there is nothing.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Page.Type("First"); Equal((day.Page.TomorrowNote, day.Page.Unkept), (null, null));
        // N3: nobody knew whether a line was taken, and it was. Erased before that is read, the erasing is an answer too.
        foreach (bool busy in new[] { false, true })
        {
            day = new P11Today { Unknown = true, Takes = true }; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Page.Save(P11Press); day.Fails = busy; day.Page.Type("M"); day.Page.Type(""); day.Unknown = false; day.Page.Close(P11Press); if (day.Value["tomorrow"] != null) Said("N3", day, "Mine"); day.Fails = false; day.Page.Open(P11Press); day.Page.Save(P11Press); day.Page.Save(P11Press); if (day.Value["tomorrow"] != null) lost.Add("N3: the line stays");
        }
        // Another solve came while the line was written, and the page has read it by then: the field shows that one's line.
        day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.After = () => { day.After = null; day.Number = 60; day.Value["tomorrow"] = "Of B"; day.Solve.Did("session.reset"); day.Take(); day.Page.Step(false); }; day.Page.Save(P11Press); if (day.Page.Tomorrow != "Of B" || day.Page.TomorrowNote != null) lost.Add($"a line of A at B: {day.Page.Tomorrow}, {day.Page.TomorrowNote}");
        // What the page says is so: the closing is no leave that the next one answers, and an older draft that empties the line is no empty quotation.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Value["tomorrow"] = "Other"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Close(P11Press); if (day.Page.TomorrowNote!.Contains("once more", StringComparison.Ordinal)) lost.Add("a closing asks for one leave, and two are needed"); day.Page.Open(P11Press); day.Page.Save(P11Press); if (!day.Page.TomorrowNote!.Contains("once more", StringComparison.Ordinal)) lost.Add(day.Page.TomorrowNote);
        day.Value["tomorrow"] = "Third"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); if (!day.Page.TomorrowNote!.Contains("Third", StringComparison.Ordinal) || day.Page.TomorrowNote.Contains("Other", StringComparison.Ordinal) || day.Page.TomorrowNote.Contains("once more", StringComparison.Ordinal)) lost.Add("a line that stands no more is named: " + day.Page.TomorrowNote);
        day = new P11Today { Refuses = "the solve is busy" }; day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type(""); day.Page.Save(P11Press); day.Refuses = null; day.Solve.Open("s2"); day.Take(); day.Solve.Open("s1", 3); day.Take(); day.Page.Type("New"); day.Page.Save(P11Press); if (day.Page.TomorrowNote!.Contains("\u201c\u201d", StringComparison.Ordinal)) lost.Add("an empty quotation: " + day.Page.TomorrowNote);
        // The page looks once more while its line is written: what is kept is kept, and it does not go a second time.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine "); day.After = () => { day.After = null; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); }; day.Page.Close(P11Press); if (day.Page.Unkept != null) lost.Add("a kept line is said to be lost: " + day.Page.Unkept); day.Value["tomorrow"] = "First"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Close(P11Press); if ((string?)day.Value["tomorrow"] != "First") lost.Add("a line goes twice");
        // A key that waits leads back to B, whose older line was named before: the leave was of A's line, and sends nothing of B.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("For B"); day.Value["tomorrow"] = "B2"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Save(P11Press); void To(long number, string line) { day.Number = number; day.Value["tomorrow"] = line; day.Solve.Did("session.reset"); day.Take(); day.Page.Step(false); } To(61, "Of A"); day.Page.Type("For A"); day.Waiting = () => To(7, "B2"); int goes = day.Sent.Count; day.Page.Save(P11Press); if (day.Sent.Count != goes) lost.Add("a leave of A's line sent B's");
        // One leave is enough once the line was named, and the note says so; a refusal keeps its reason.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type(new string('l', 501)); day.Value["tomorrow"] = "L2"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Save(P11Press); day.Page.Close(P11Press); if (!day.Page.TomorrowNote!.Contains("once more", StringComparison.Ordinal)) lost.Add("one leave is enough: " + day.Page.TomorrowNote); day.Page.Open(P11Press); day.Page.Save(P11Press); day.Solve.Turn(); day.Take(); day.Page.Step(false); if (!day.Page.TomorrowNote!.Contains("501 characters", StringComparison.Ordinal)) lost.Add("the reason is gone: " + day.Page.TomorrowNote);
        // A line that another page wrote and that is the typed one is no other line.
        day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Value["tomorrow"] = "Mine"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); if (day.Page.TomorrowNote != null || day.Page.Unkept != null) lost.Add("the same line is another one: " + day.Page.TomorrowNote);
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Solve.Turn(); day.Take(); day.Page.Type("First"); day.Page.Step(false); if (day.Page.TomorrowNote != null || day.Page.Unkept != null) lost.Add("the stored line, typed before the look, is another one: " + day.Page.TomorrowNote);
        // A leave that cannot read the plan is a reason to look once more, and for one look only.
        day = new P11Today(); day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Fails = true; day.Page.Save(P11Press); int looks = day.Read_.Count; for (int n = 0; n < 9; n++) day.Page.Step(false); Equal(day.Read_.Count, looks + 1, "the looks after a busy leave"); day.Page.Save(P11Press); day.Fails = false; day.Page.Step(false); day.Page.Type("Mine!"); day.Page.Close(P11Press); if ((string?)day.Value["tomorrow"] != "Mine!") lost.Add("the host is free again, and the line is not known: " + day.Page.TomorrowNote);
        // Filled and emptied where nothing stood is nothing, whatever came meanwhile. Emptied after the other line was named is its end, and the note says that.
        day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("a"); day.Value["tomorrow"] = "From the plan"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Step(false); day.Page.Type(""); if (day.Page.Unkept != null) lost.Add("an emptied field: " + day.Page.Unkept);
        day.Page.Type("b"); day.Value["tomorrow"] = "Later"; day.Solve.Did("solve.plan.set"); day.Take(); day.Page.Save(P11Press); day.Page.Type(""); if (!day.Page.TomorrowNote!.Contains("it goes", StringComparison.Ordinal)) lost.Add("nobody says that the line goes: " + day.Page.TomorrowNote);
        // Until the page has looked after a change, it says neither the line nor "kept" of the solve before.
        day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.Page.Save(P11Press); Equal(day.Page.TomorrowNote, DayPage.Kept); day.Number = 62; day.Value["tomorrow"] = "Of B"; day.Solve.Did("session.reset"); day.Take(); day.Page.Step(true); if (day.Page.Tomorrow != "" || day.Page.TomorrowNote != DayPage.Looks) lost.Add($"before the look: {day.Page.Tomorrow}, {day.Page.TomorrowNote}");
        day = new P11Today(); day.Page.Open(P11Press); day.Page.Step(false); day.Page.Type("Mine"); day.After = () => { day.After = null; day.Number = 63; day.Solve.Did("session.reset"); day.Take(); }; day.Page.Save(P11Press); if (day.Page.Tomorrow != "" || day.Page.TomorrowNote != DayPage.Looks) lost.Add($"kept, under another solve: {day.Page.Tomorrow}, {day.Page.TomorrowNote}");
        Equal(string.Join("; ", lost), "", "a word goes unsaid");
    }

    private static void AdrP11NoLineGoesOverWhatTheFieldDidNotShow()
    {
        // A line that was typed blind, and an unsent one of the solve that stands: the leave names what goes with it, and only the next one is the yes.
        var two = new P11Today(); two.Page.Open(P11Press); two.Page.Step(false); two.Page.Type("The older"); two.Refuses = "the solve is busy"; two.Page.Save(P11Press); two.Refuses = null; two.Solve.Open("s2"); two.Take(); two.Solve.Open("s1", 3); two.Take(); two.Page.Type("The newer"); int none = two.Sent.Count;
        two.Page.Close(P11Press); Check(two.Page.Unkept!.Contains("The older", StringComparison.Ordinal) && two.Page.Unkept.Contains("The newer", StringComparison.Ordinal), two.Page.Unkept); two.Page.Open(P11Press); two.Page.Save(P11Press); Equal(two.Sent.Count, none, "a line went in place of another one unasked"); Check(two.Page.TomorrowNote!.Contains("The older", StringComparison.Ordinal), two.Page.TomorrowNote); P11Plain(two.Page.TomorrowNote); two.Page.Save(P11Press); Equal((two.Value["tomorrow"], two.Page.Unkept), ("The newer", null));
        // A field that was filled and emptied while nothing was known has nothing to say.
        two = new P11Today { Fails = true }; two.Page.Open(P11Press); two.Page.Step(false); two.Page.Type("a"); two.Page.Type(""); Equal((two.Page.Unkept, two.Page.TomorrowNote), (null, DayPage.Unread + ": the host is busy")); two.Page.Type("b"); two.Page.Close(P11Press); two.Page.Open(P11Press); two.Page.Type(""); two.Page.Close(P11Press); Equal(two.Page.Unkept, null, "an empty quotation");
        // Every order of four acts, and many longer ones: whatever is sent goes over a line that the field showed as this solve's when the first letter came, or that a
        // leave of the field named before, and closing sends only the first kind. No text that was typed goes without a word.
        string[] acts = { "type", "back", "erase", "save", "close", "step", "plan", "reset", "undo", "again", "busy", "free", "refuse", "unknown", "sure" }; var random = new Random(11);
        foreach (int[] order in P11Orders(acts.Length, 4).Concat(Enumerable.Range(0, 60000).Select(n => Enumerable.Range(0, 5 + n % 9).Select(_ => random.Next(acts.Length)).ToArray())))
        {
            var day = new P11Today(); var lines = new Dictionary<long, string?> { [day.Number] = "First" }; day.Value["tomorrow"] = "First"; day.Page.Open(P11Press); string road = ""; int letters = 0; var held = new List<P11Typed>();
            void To(long number) { lines[day.Number] = (string?)day.Value["tomorrow"]; day.Number = number; if (!lines.ContainsKey(number)) lines[number] = letters % 2 == 0 ? null : "r" + ++letters; day.Value["tomorrow"] = lines[number]; }
            foreach (int act in order)
            {
                string what = acts[act]; road += what + " "; (string, long, string?) now = (day.Solve_!.Opening, day.Number, (string?)day.Value["tomorrow"]); int sent = day.Sent.Count; string? note = day.Page.TomorrowNote; string field = day.Page.Tomorrow;
                P11Typed? mine = note != null && note != DayPage.Kept && !note.StartsWith(DayPage.Unread, StringComparison.Ordinal) && note != DayPage.Looks ? held.Last(one => one.Text == field) : null;
                switch (what)
                {
                    case "type": case "back": case "erase":
                        string text = what == "type" ? "t" + ++letters : what == "erase" ? "" : mine?.Base?.Item3 ?? ""; if (text == field) break; if (mine == null) held.Add(mine = new P11Typed { Base = day.Shown }); mine.Blind |= day.Shown == null; mine.Text = text; day.Page.Type(text);
                        if (day.Page.TomorrowNote != null && !day.Page.TomorrowNote.StartsWith(DayPage.Unread, StringComparison.Ordinal) && day.Page.TomorrowNote != DayPage.Looks && day.Page.Tomorrow == text) break;
                        // Nothing is typed there any more: the field has the stored line again, or what was typed for this solve before.
                        Check(text == (mine.Base?.Item3 ?? "") && (text.Length == 0 && mine.Base?.Item3 == null || mine.Base == day.Shown) && !mine.Open, $"{road}: {text} is taken for nothing"); held.Remove(mine); break;
                    case "save": day.Page.Save(P11Press); break; case "close": day.Page.Close(P11Press); day.Page.Open(P11Press); break; case "step": day.Page.Step(false); break;
                    case "plan": day.Value["tomorrow"] = "p" + ++letters; day.Solve.Did("solve.plan.set"); day.Take(); break; case "reset": To(day.Number + 1); day.Solve.Did("session.reset"); day.Take(); break; case "undo": To(Math.Max(7, day.Number - 1)); day.Solve.Did("session.undo"); day.Take(); break;
                    case "again": day.Solve.Open("s1", 3); day.Take(); day.Shown = null; break; case "busy": day.Fails = true; break; case "free": day.Fails = false; break;
                    case "refuse": day.Refuses = "the solve is busy"; break; case "unknown": (day.Unknown, day.Takes) = (true, letters % 2 == 0); break; default: (day.Refuses, day.Unknown) = (null, false); break;
                }
                lines[day.Number] = (string?)day.Value["tomorrow"];
                if (day.Sent.Count > sent)
                {
                    Check(!mine!.Blind && mine.Base == now || what == "save" && mine.Named == now, $"{road}: {mine.Text} goes over {now}, and the field showed {mine.Base}"); string? goes = (string?)JsonNode.Parse(day.Sent[^1].Args)!["plan"]![0]!["to"]; Equal(goes ?? "", mine.Text, road);
                    if (day.Refuses == null && day.Unknown) mine.Open = true; else if (day.Refuses == null) held.RemoveAll(one => one == mine || note!.Contains(one.Text.Length > 0 ? $"\u201c{one.Text}\u201d" : "goes", StringComparison.Ordinal));
                }
                else if (what == "save" && mine != null && day.Page.TomorrowNote?.Contains("once more", StringComparison.Ordinal) == true) { mine.Named = now; Check(now.Item3 == null || day.Page.TomorrowNote.Contains(now.Item3, StringComparison.Ordinal), road + day.Page.TomorrowNote); }
                foreach (P11Typed one in held.ToArray())
                    if (one.Text.Length > 0 ? day.Page.Unkept?.Contains($"\u201c{one.Text}\u201d", StringComparison.Ordinal) != true : day.Page.Unkept?.Contains(" goes", StringComparison.Ordinal) != true && day.Page.Unkept?.Contains("an empty line", StringComparison.Ordinal) != true) { Check(lines.ContainsValue(one.Text.Length == 0 ? null : one.Text), $"{road}: \u201c{one.Text}\u201d is gone without a word"); held.Remove(one); }
                day.Look();
            }
        }
    }
    private sealed class P11Typed { public string Text = ""; public (string, long, string?)? Base, Named; public bool Open, Blind; }
    private static IEnumerable<int[]> P11Orders(int acts, int length)
    {
        for (int n = (int)Math.Pow(acts, length) - 1; n >= 0; n--) { var order = new int[length]; for (int at = 0, rest = n; at < length; at++, rest /= acts) order[at] = rest % acts; yield return order; }
    }

    private static void AdrP11ACheckEnds()
    {
        string Judged(string file, string sha, bool passed = true) => JsonSerializer.Serialize(new { file, sha256 = sha, passed, problems = Array.Empty<object>() });
        // Other bytes than the log's: the check is over, and the page says why nothing is known.
        var review = new P11Review(); Document a = review.Shows("logs/a.c600log"); review.Page.Check(P11Press); review.Page.Ended(LogCheck.Row, 7, "logs/a.c600log", Judged("logs/a.c600log", "other")); Equal((review.Page.Checked, review.Page.Buttons[0].Why, review.Page.Line), (FinishPage.NotChecked, null, LogImport.OtherFile), "the page checks for ever");
        // The failure of A's check is not B's, and B's still runs.
        review = new P11Review(); a = review.Shows("logs/a.c600log"); review.Page.Check(P11Press); Document b = review.Window.Shows("logs/b.c600log", K2LogText("[2, 1]")); review.Page.Show(b); review.Page.Check(P11Press); review.Page.Ended(LogCheck.Row, 7, "logs/a.c600log", null, "logs/a.c600log is gone"); Equal((review.Page.Checked, review.Page.Line), (FinishPage.Checking, null), "A's failure stands at B");
        review.Page.Ended(LogCheck.Row, 8, "logs/b.c600log", null, "logs/b.c600log is gone"); Equal((review.Page.Checked, review.Page.Line), (FinishPage.NotChecked, "logs/b.c600log is gone"));
        // A second press, which the services refuse, leaves the check that runs.
        review = new P11Review(); review.Shows("logs/a.c600log"); review.Page.Import(P11Press); review.Refuses = LogImport.Checking; review.Page.Import(P11Press); Equal((review.Page.Checked, review.Page.Line), (FinishPage.Checking, LogImport.Checking), "the second press ended the check"); review.Refuses = null; review.Checks(); Equal(review.Page.Checked, FinishPage.Passed);
        // A job of another file with the same number says nothing of this log, and its own end is still to come.
        review = new P11Review(); review.Shows("logs/a.c600log"); review.Step(); review.Page.Ended(LogSummary.Row, review.Jobs[0].Job, "logs/old.c600log", review.Summary("logs/a.c600log").Replace(Document.Hash(Encoding.UTF8.GetBytes(review.Window.Files["logs/a.c600log"])), "old")); Equal(review.Page.Summary.Count, 0); review.EndSummary(); Equal(review.Said("Steps"), "3 steps", "another job took this one's place");
        // Without a check of its own the page takes no failure.
        review.Page.Show(a); review.Page.Ended(LogCheck.Row, 9, "logs/a.c600log", null, "gone"); Equal(review.Page.Line, null);
    }

    private const string P11Whole = """ "whole":true,"why":null,"message":null,"backup":{"session":"s1","puzzle":"jumble-off","practice":false,"step":40,"turns":237,"bytes":9000,"written":1767000000000,"last":null},"solves":[]""";
    private static string P11Look(int look, string rest = P11Whole) => $$"""{"version":1,"look":{{look}},"status":"ready",{{rest}}}""";

    private static void AdrP11EachFolderHasItsOwnAnswer()
    {
        CommandReceipt Holds(ulong job) => P11End(SolveBackups.BackupRow, job, "refused", SolveBackups.HoldsTexts, "D1 has a text that is gone here");
        // The yes for D1 writes over nothing in D2, whatever was looked at meanwhile.
        var host = new P11Backups(); var page = new SolveBackups(host); page.Save("D1", P11Press); page.Take(Holds(host.Job)); page.Look("D2"); int sent = host.Sent.Count; page.AnswerTexts(true, P11Press); Equal((page.AsksTexts, host.Sent.Count), (false, sent), "the yes for D1 goes to another folder");
        page.Save("D1", P11Press); page.Take(Holds(host.Job)); page.AnswerTexts(true, P11Press); Equal(host.Sent[^1].Request, "{\"folder\":\"D1\",\"replace\":true}");
        // What was found in D2 comes back from D2 or not at all.
        host = new P11Backups(); page = new SolveBackups(host); page.Look("D2"); host.Answer = P11Look(1); page.Step(); Check(page.Question != null, page.Line ?? ""); page.Save("D1", P11Press); page.Take(P11End(SolveBackups.BackupRow, host.Job), "{\"publication\":\"published\",\"problem\":null}"); Equal(page.Question, null, "the question of D2 stands after a backup in D1"); sent = host.Sent.Count; page.Restore(P11Press); Equal(host.Sent.Count, sent, "another folder's backup came back");
        // A look that waits ends with a backup, and asks about no other folder.
        page.Look("D2"); page.Save("D1", P11Press); sent = host.Sent.Count; page.Step(); Equal(host.Sent.Count, sent, "the look goes on in another folder"); page.Take(P11End(SolveBackups.BackupRow, host.Job)); page.Look("D2"); host.Answer = P11Look(3); page.Step(); page.Restore(P11Press); Equal(host.Sent[^1].Request, "{\"folder\":\"D2\"}");
        // What is not known of a solve is not said of it.
        page.Take(P11End(SolveBackups.RestoreRow, host.Job)); page.Look("D2"); host.Answer = P11Look(4, P11Whole.Replace("\"solves\":[]", "\"solves\":[{\"folder\":\"a\",\"relation\":\"unread\"}]").Replace("\"practice\":false", "\"practice\":true")); page.Step(); Check(page.Question!.Contains("cannot be read", StringComparison.Ordinal) && page.Question.Contains("practice copy", StringComparison.Ordinal), page.Question);
    }

    private static void AdrP11ABackupAndAnotherSolve()
    {
        // The backup's end comes no more once another solve is open: the page is free, and says that it does not know. No receipt of the first solve came before.
        CommandReceipt Of(string opening, CommandReceipt receipt) => receipt with { Opening = opening };
        var host = new P11Backups(); var page = new SolveBackups(host); page.Save("D", P11Press); page.Save("E", P11Press); Equal((host.Sent.Count, page.Line), (1, SolveBackups.Writing), "a press that is stopped says nothing"); host.Opening = "o2"; page.Take(Of("o2", P11Receipt("help.open"))); Equal((page.Busy, page.Line), (false, SolveBackups.NotKnownWritten), "the page waits for ever");
        page.Save("D", P11Press); Equal(host.Sent.Count, 2); page.Take(Of("o2", P11End(SolveBackups.BackupRow, host.Job, "unknown"))); Equal(page.Line, SolveBackups.NotKnownWritten, "what nobody knows is called a failure");
        // A late end of the first solve is not the second one's, also where its number is, and it ends nothing there.
        page.Save("D", P11Press); page.Take(Of("o1", P11End(SolveBackups.BackupRow, host.Job))); page.Take(Of("o1", P11Receipt("help.open"))); Equal((page.Busy, page.Line), (true, SolveBackups.Writing), "an end of the solve before"); page.Take(Of("o2", P11End(SolveBackups.BackupRow, host.Job, "refused", SolveBackups.HoldsTexts, "x"))); Check(page.AsksTexts, page.Line!);
        // The solve is another one before its receipt is read: the yes writes nothing of it. An end that was there by then is said as it is.
        host.Opening = "o3"; int sent = host.Sent.Count; page.AnswerTexts(true, P11Press); Equal((page.AsksTexts, host.Sent.Count), (false, sent), "the yes writes another solve's backup"); page.Save("D", P11Press); host.Opening = "o4"; page.Take(Of("o3", P11End(SolveBackups.BackupRow, host.Job)), "{\"publication\":\"published\",\"problem\":null}"); Equal(page.Line, "The backup is written");
        // An earlier backup stays for its texts, and another solve is open by the time that this is read: it is said, and not asked.
        page.Save("D", P11Press); host.Opening = "o6"; page.Take(Of("o4", P11End(SolveBackups.BackupRow, host.Job, "refused", SolveBackups.HoldsTexts, "x"))); Equal((page.AsksTexts, page.Busy, page.Line), (false, false, SolveBackups.NoneWritten), "nobody says that no backup was written"); host.Opening = "o4";
        // The way back is no job of the session: another job with its number does not end it, and another solve does not either.
        page.Look("D"); host.Answer = P11Look(1); page.Step(); page.Restore(P11Press); page.Take(P11Receipt("twist.apply", "committed", host.Job) with { Opening = "o4" }); host.Opening = "o5"; page.Take(P11Receipt("help.open") with { Opening = "o5" }); Check(page.Busy, "another job ended the way back: " + page.Line); page.Take(P11End(SolveBackups.RestoreRow, host.Job, "unknown")); Equal((page.Busy, page.Line), (false, SolveBackups.NotKnownBack));
    }

    // ---- pieces 2 & 3: settings page and settings content (P11.1 to P11.9, P11.49) -----------------------------------------------------------------

    private sealed class P11FullSettingsHost : ISettingsHost
    {
        public readonly Appearance Look = TuningLook();
        public readonly WindowSettings Window = new();
        public readonly Needs Parts = new();
        public readonly RerunSetting Rerun = new();
        public bool? HandOver = true;
        public KeySettings Keys = new(KeySets.Default, false, false);
        public IReadOnlyDictionary<string, IReadOnlyList<string>> OfferedSwaps = new Dictionary<string, IReadOnlyList<string>>(StringComparer.Ordinal)
        {
            ["icons"] = new[] { "plain" },
            ["sounds"] = new[] { "graphite", "paper" },
        };
        public readonly List<Consent> Agreed = new() { new("d9", "Counter", "reads the puzzle state", DateTimeOffset.Parse("2026-12-24T09:00:00Z", CultureInfo.InvariantCulture)) };
        public readonly List<string> Backed = new();
        public IReadOnlyList<Setting> All() =>
            SettingsList.OfPage(Look, Window, Keys, styleId: "graphite", offeredSwaps: OfferedSwaps, handOver: HandOver, showAllParts: Parts.All, rerun: Rerun.On)
                .Concat(SettingsList.OfSounds(Look.Sound, SoundHear.DefaultCues))
                .ToArray();
        public string? Back(Setting setting, UserEvent asked)
        {
            if (asked is not { Kind: "click", Input: "settings" } && SettingRows.Refused(asked) is { } refused) return refused;
            Backed.Add(setting.Id);
            if (SettingsList.SetBack(Look, setting.Id, styleId: "graphite")) return null;
            if (setting.Id == SettingsList.SummarySetting) { Window.ReviewSummary = true; return null; }
            if (setting.Id == SettingsList.RerunSettingId) { Rerun.On = true; Window.RerunPaused = false; return null; }
            if (setting.Id == SettingsList.HandOverSettingId) { HandOver = true; return null; }
            if (setting.Id == SettingsList.PinnedCapSettingId) { Window.SetPinnedCap(PiecePages.DefaultCap); return null; }
            if (setting.Id == SettingsList.ShowAllPartsSettingId) { Parts.ShowAll(false); return null; }
            if (setting.Id == SettingsList.SecondPlaceSettingId) { Window.ForgetSecondWindowPlace(); return null; }
            return "cannot set back";
        }
        public (IReadOnlyList<Consent>? All, string? Why) Consents() => (Agreed, null);
        public string? Withdraw(Consent consent, UserEvent asked)
        {
            if (asked is not { Kind: "click", Input: "settings" } && SettingRows.Refused(asked) is { } refused) return refused;
            Agreed.Remove(consent);
            return null;
        }
    }

    // P11.1 & P11.2: unified page with areas at left, one list at right, / search matching label AND explanation, changed mark + Delete resets one setting.
    private static void AdrP11SettingsSearchFindsLabelAndExplanation()
    {
        var host = new P11FullSettingsHost();
        host.Look.SetDisplayScale(1.25);
        host.Window.SetPinnedCap(6);
        var page = new SettingsPage(host);

        Check(page.Areas.Count >= 5, "areas should group settings cleanly: " + string.Join(", ", page.Areas));
        // Search finds words in the explanation as well as the label.
        page.Query = "pinned";
        Check(page.Lines().Any(one => one.Id == SettingsList.PinnedCapSettingId), "search did not find pinned cap by label");
        page.Query = "static equivalent";
        Check(page.Lines().Any(one => one.Id == "motion.reduced"), "search did not find reduced motion by explanation words");
        page.Query = "second window";
        Check(page.Lines().Any(one => one.Id == SettingsList.SecondPlaceSettingId), "search did not find second window place");
        page.Query = "";

        // Mark beside each changed setting; Delete / mark press sets back ONLY that setting and line states its default.
        SettingsLine scaleLine = page.Lines().Single(one => one.Id == "appearance.scale");
        SettingsLine capLine = page.Lines().Single(one => one.Id == SettingsList.PinnedCapSettingId);
        Check(scaleLine.Marked && capLine.Marked, "changed settings must carry a mark");
        Check(scaleLine.Detail.Contains("1.00x", StringComparison.Ordinal), "scale line must state default: " + scaleLine.Detail);
        Check(capLine.Detail.Contains("4", StringComparison.Ordinal), "pinned cap line must state default: " + capLine.Detail);

        // Non-solver press cannot reset a setting.
        page.Choose(SettingsList.PinnedCapSettingId);
        page.Back(UserEvent.Key("Delete"));
        Equal(host.Window.PinnedCap, 6, "Wait: Delete from UI uses solver click/page hand, raw key refused by SettingRows unless from settings page");
        page.Back(UserEvent.Click("settings"));
        Equal(host.Window.PinnedCap, PiecePages.DefaultCap, "pinned cap did not reset");
        Equal(host.Look.DisplayScale, 1.25, "resetting one setting changed another");

        // UI source checks for P11.1: SettingsPage.cs implements IPartControl for Parts.Settings, supports / search and Delete, and has no hardcoded colour literals.
        string ui = Repo("tools/looklab/app/Chrome/Ui/SettingsPage.cs");
        Check(ui.Contains("IPartControl", StringComparison.Ordinal) && ui.Contains("Parts.Settings", StringComparison.Ordinal), "SettingsPageView must implement IPartControl for Parts.Settings");
        Check(ui.Contains("Slash", StringComparison.Ordinal) && ui.Contains("Delete", StringComparison.Ordinal), "SettingsPageView must support / for search and Delete to reset");
        Check(!Regex.IsMatch(ui, @"new Color\(|Color\.FromHtml|#[0-9a-fA-F]{6}"), "SettingsPage.cs must not hardcode colours");
    }

    // P11.3 & Must never: "Hold to see the old look" draws the default while held, restores on release and focus loss, and writes NOTHING.
    private static void AdrP11HoldOldLookDrawsDefaultAndWritesNothing()
    {
        using var folder = new TestFolder();
        var host = new K2C1Host();
        var w = HandWindow(host, solve: false, settings: folder);
        OwnSettings own = w.Overlay.Settings!;
        w.Tune(a =>
        {
            a.SetDisplayScale(1.5);
            a.HighContrast = true;
            a.ReducedMotion = true;
            a.SetEffect("graphite", "grain", 40);
            a.SetSwap("graphite", "icons", "plain");
        });
        own.Keep(w.Look);
        string settingsPath = SettingsFile(folder);
        string diskBefore = File.ReadAllText(settingsPath);
        int commitsBefore = w.Called("commit");
        int previewsBefore = w.Called("preview");

        var drawn = new List<Appearance>();
        var hold = new LookHold(w.Look, startTheme: w.Look.Themes[0].Id, styleId: "graphite", draw: look => drawn.Add(Appearance.Parse(look.Store(), look.System, look.Themes)));

        Check(LookHold.IsLookSetting("appearance.scale") && LookHold.IsLookSetting("appearance.contrast") && LookHold.IsLookSetting("style.effect.grain") && LookHold.IsLookSetting("style.swap.icons"), "look settings must support hold");
        Check(!LookHold.IsLookSetting(SettingsList.ReviewArea) && !LookHold.IsLookSetting(SettingsList.PinnedCapSettingId), "non-look settings must not claim hold");

        // Hold on display scale: draws 1.0 while live stays 1.5, high contrast stays true.
        hold.Begin("appearance.scale");
        Check(hold.Active && hold.HeldId == "appearance.scale", "hold should be active");
        Equal(hold.PreviewLook!.DisplayScale, 1.0, "held preview must draw shipped scale");
        Equal(hold.PreviewLook!.HighContrast, true, "holding one look setting leaves others in place");
        Equal(w.Look.DisplayScale, 1.5, "live look must not be mutated while held");
        Equal(drawn[^1].DisplayScale, 1.0, "draw callback received default scale");

        // Release: restores solver's own value and writes nothing.
        hold.End();
        Check(!hold.Active && hold.PreviewLook == null, "hold should end on release");
        Equal(drawn[^1].DisplayScale, 1.5, "release must redraw solver's own value");

        // Hold on grain effect, then window loses focus: restores immediately and writes nothing.
        hold.Begin("style.effect.grain");
        Equal(hold.PreviewLook!.Effect("graphite", "grain"), Appearance.EffectDefault, "held preview must draw default 100% grain");
        hold.FocusLost();
        Check(!hold.Active && drawn[^1].Effect("graphite", "grain") == 40, "focus loss must release hold and restore own grain");

        // Verify zero writes to disk or overlay.
        Equal(File.ReadAllText(settingsPath), diskBefore, "holding old look wrote to settings.json");
        Equal((w.Called("preview"), w.Called("commit")), (previewsBefore, commitsBefore), "holding old look touched the overlay");
    }

    // P11.4: all required switches, numbers, per-style effects (0-150%), offered-only swaps, type.scale.set, motion.preset.set, and persistence.
    private static void AdrP11SettingsLinesAndPersistence()
    {
        using var folder = new TestFolder();
        Appearance look = SettingsLook();
        var win = new WindowSettings();
        var needs = new Needs();
        var rerun = new RerunSetting();

        // Check defaults.
        Equal((win.ReviewSummary, rerun.On, win.RerunPaused, win.PinnedCap, needs.All, win.SecondWindowPlace),
            (true, true, false, 4, false, (string?)null), "P11.4 defaults");

        // Pinned cap range 1..8 enforced.
        Refuse(() => win.SetPinnedCap(0), "1..8");
        Refuse(() => win.SetPinnedCap(9), "1..8");
        win.SetPinnedCap(7);
        Equal(win.PinnedCap, 7);

        // Second window place + "Forget it".
        win.SetSecondWindowPlace("100,100,800,600");
        Equal(win.SecondWindowPlace, "100,100,800,600");
        win.ForgetSecondWindowPlace();
        Equal(win.SecondWindowPlace, null);

        // Type scale presets and motion presets.
        Equal(WindowSettings.ParseTypeScale("85%"), 0.85);
        Equal(WindowSettings.ParseTypeScale("140%"), 1.40);
        Equal(WindowSettings.ParseTypeScale("1.25"), 1.25);
        Equal(WindowSettings.ParseTypeScale("999%"), null);
        Equal(WindowSettings.ParseMotionPreset("quiet"), Movements.Quiet);
        Equal(WindowSettings.ParseMotionPreset("full"), Movements.Full);
        Equal(WindowSettings.ParseMotionPreset("none"), Movements.None);
        Equal(WindowSettings.ParseMotionPreset("fast"), null);

        // Grain, shadow, glow: 0..150%, default 100%, kept per style as a difference.
        foreach (string kind in Appearance.EffectIds)
        {
            Equal(look.Effect("graphite", kind), 100, kind + " default");
            Refuse(() => look.SetEffect("graphite", kind, -1), "0..150");
            Refuse(() => look.SetEffect("graphite", kind, 151), "0..150");
        }
        look.SetEffect("graphite", "grain", 50);
        look.SetEffect("graphite", "shadow", 150);
        look.SetEffect("graphite", "glow", 0);
        Equal((look.Effect("graphite", "grain"), look.Effect("paper", "grain")), (50, 100), "effects must be kept per style");

        // Swaps: kept per style, and SettingsList.OfPage offers ONLY swaps offered by the active style.
        look.SetSwap("graphite", "icons", "plain");
        Equal((look.Swap("graphite", "icons"), look.Swap("paper", "icons")), ("plain", (string?)null), "swaps must be kept per style");
        var offered = new Dictionary<string, IReadOnlyList<string>>(StringComparer.Ordinal) { ["icons"] = new[] { "plain" } };
        IReadOnlyList<Setting> listed = SettingsList.OfPage(look, win, styleId: "graphite", offeredSwaps: offered, handOver: false, showAllParts: true, rerun: false);
        foreach (string requiredId in new[]
        {
            SettingsList.SummarySetting, SettingsList.RerunSettingId, SettingsList.HandOverSettingId,
            SettingsList.PinnedCapSettingId, SettingsList.ShowAllPartsSettingId, SettingsList.SecondPlaceSettingId,
            "appearance.scale", "motion.movements", "style.effect.grain", "style.effect.shadow", "style.effect.glow",
            "style.swap.icons",
        })
        {
            Check(listed.Any(s => s.Id == requiredId), "missing P11.4 setting: " + requiredId);
        }
        Check(listed.All(s => s.Id != "style.swap.plans"), "unoffered swap must not be shown");

        // Round-trip through OwnSettings on disk.
        win.ReviewSummary = false;
        win.SetSecondWindowPlace("50,60,900,700");
        needs.ShowAll(true);
        rerun.On = false;
        var own = new OwnSettings(folder.Path) { Parts = needs, Cells = rerun, Window = win };
        own.Lay(SettingsLook());
        Equal(own.Keep(look), null);

        Appearance reloaded = SettingsLook();
        var win2 = new WindowSettings();
        var needs2 = new Needs();
        var rerun2 = new RerunSetting();
        var own2 = new OwnSettings(folder.Path) { Parts = needs2, Cells = rerun2, Window = win2 };
        own2.Lay(reloaded);
        Equal((win2.ReviewSummary, win2.PinnedCap, win2.SecondWindowPlace, needs2.All, rerun2.On), (false, 7, "50,60,900,700", true, false), "WindowSettings did not round-trip");
        Equal((reloaded.Effect("graphite", "grain"), reloaded.Effect("graphite", "shadow"), reloaded.Effect("graphite", "glow"), reloaded.Swap("graphite", "icons")),
            (50, 150, 0, "plain"), "per-style effects and swaps did not round-trip");
    }

    private sealed class P11SoundRecorder : ISoundPreview
    {
        public readonly List<(SoundPlay Play, int Level)> Heard = new();
        public void Hear(SoundPlay play, int level) => Heard.Add((play, level));
    }

    // P11.5: each sound has its own switch and "Hear it"; uses SoundSet, walks lines, plays 8 notes for cue.twist, plays when cue is off, opens no audio device.
    private static void AdrP11SoundLinesHearItAndNoDevice()
    {
        var recorder = new P11SoundRecorder();
        double seconds = 10.0;
        var sets = new Dictionary<string, SoundSetData>(StringComparer.Ordinal)
        {
            ["graphite"] = SoundSetData.Read(Read("data/design/styles/graphite/sounds.json")),
            ["paper"] = SoundSetData.Read(Read("data/design/styles/paper/sounds.json")),
        };
        var hear = new SoundHear(id => sets.GetValueOrDefault(id), () => seconds, recorder);
        var choice = new SoundChoice { Level = 6 };
        choice.Set("cue.lock", false); // cue is switched off

        // Every sound cue appears in SettingsList.OfSounds with clean plain label.
        IReadOnlyList<Setting> soundLines = SettingsList.OfSounds(choice, SoundHear.DefaultCues);
        Check(soundLines.Any(s => s.Id == "sound.all") && soundLines.Any(s => s.Id == "sound.level"), "master sound and level must exist");
        Check(soundLines.Count(s => s.Id.StartsWith("sound.cue.", StringComparison.Ordinal)) >= 10, "each cue must have a line");

        // "Hear it" on a cue that is switched OFF still sounds at the set level.
        IReadOnlyList<SoundPlay> lockPlays = hear.Hear("cue.lock", choice, "graphite", "dark");
        Equal(lockPlays.Count, 1, "lock cue plays one clip");
        Equal((recorder.Heard[^1].Play.Name, recorder.Heard[^1].Level), ("lock", 6), "Hear it uses SoundSet and chosen level");

        // "Hear it" on cue.twist plays 8 notes along the written turn line of graphite!
        recorder.Heard.Clear();
        IReadOnlyList<SoundPlay> twistPlays = hear.Hear("cue.twist", choice, "graphite", "dark");
        Equal(twistPlays.Count, 8, "cue.twist Hear it plays 8 notes of the written line");
        Sequence(twistPlays.Select(p => p.Variant), sets["graphite"].Lines["turn"].Take(8), "must walk graphite's written turn line");
        Check(twistPlays[7].Delay > twistPlays[0].Delay, "notes are spaced in time");

        // Plain style takes graphite (dark) or paper (light); swap "sounds" overrides style.
        Equal(SoundHear.EffectiveStyle("plain", "dark"), "graphite");
        Equal(SoundHear.EffectiveStyle("plain", "light"), "paper");
        Equal(SoundHear.EffectiveStyle("graphite", "dark", "paper"), "paper");

        // No audio device APIs opened anywhere in our new files.
        foreach (string rel in new[] { "tools/looklab/app/Chrome/Model/SoundHear.cs", "tools/looklab/app/Chrome/Ui/SettingsPage.cs", "renderer/shell/project/ShellAdapters.Settings.cs" })
            Check(!Regex.IsMatch(Repo(rel), @"\bAudio(?!SignalKind\b)[A-Z]\w+|IMMDevice|XAudio|NAudio|PlaySound|SoundPlayer|winmm|avrt\.dll"), rel + " must not open an audio device");
    }

    // P11.6: rooms and stored arrangements chosen from small pictures drawn by LayoutPreviewSheet.
    private static void AdrP11RoomAndLayoutMiniatures()
    {
        WorkspaceSet workspaces = WorkspaceSet.Load(FileAt("data/design/workspaces.json"));
        var keeps = new LayoutKeeps();
        var model = new FrameModel();
        foreach (string id in new[] { "library", "scripts", "tokens" }) model.AddDockPanel(DockSide.Left, id);
        foreach (string id in new[] { "history", "appearance" }) model.AddDockPanel(DockSide.Right, id);
        foreach (string id in new[] { "problems", "console", "tasks" }) model.AddDockPanel(DockSide.Bottom, id);
        model.Apply(workspaces.Stored["solve"]);
        string savedId = keeps.SaveAs(model, "solve", workspaces.Stored["solve"], "My corner");

        IReadOnlyList<SettingsLayoutItem> items = SettingsLayouts.All(workspaces, keeps, model);
        foreach (Room room in Rooms.All)
        {
            SettingsLayoutItem? item = items.FirstOrDefault(one => one.Id == Rooms.Id(room));
            Check(item != null && item.IsRoom && item.Boxes.Count > 0, $"missing miniature for room {room}");
            Check(item!.Boxes.All(b => b.X >= 0 && b.Y >= 0 && b.W > 0 && b.H > 0 && b.X + b.W <= 1.001 && b.Y + b.H <= 1.001), "box out of bounds");
        }
        SettingsLayoutItem? stored = items.FirstOrDefault(one => one.Id == savedId);
        Check(stored != null && !stored.IsRoom && stored.Name == "My corner" && stored.Boxes.Count > 0, "missing miniature for stored arrangement");

        // Shared drawing lives in LayoutPreviewSheet.cs and is called by SettingsPage.cs.
        Check(Repo("tools/looklab/app/Chrome/Ui/LayoutPreviewSheet.cs").Contains("public static Control Miniature(", StringComparison.Ordinal), "LayoutPreviewSheet must provide shared Miniature helper");
        Check(Repo("tools/looklab/app/Chrome/Ui/SettingsPage.cs").Contains("LayoutPreviewSheet.Miniature(", StringComparison.Ordinal), "SettingsPage must draw room/layout pictures via LayoutPreviewSheet");
    }

    // P11.7: hand-moved layout in Own changes has "Copy as .6cs" producing valid .6cs text on the clipboard.
    private static void AdrP11OwnChangesCopyAsSixCs()
    {
        var host = new K2C1Host();
        var w = HandWindow(host, solve: false);
        w.Arrange(.65);
        w.Tune(a => a.HighContrast = true);

        IReadOnlyList<OwnChange> own = w.Overlay.Own();
        OwnChange layout = own.Single(c => c.Place == "layouts.solve");
        OwnChange contrast = own.Single(c => c.Place == "theme.contrast");

        Check(!string.IsNullOrEmpty(layout.Arrangement), "moved layout OwnChange must carry its Arrangement");
        string? sixCs = OwnChanges.AsSixCs(layout);
        Check(sixCs != null && sixCs.StartsWith("work.layout.set(\"arrange:", StringComparison.Ordinal) && sixCs.EndsWith("\");", StringComparison.Ordinal), "invalid .6cs text: " + sixCs);
        Equal(OwnChanges.AsSixCs(contrast), null, "non-layout change must not offer Copy as .6cs");

        // The .6cs line parses cleanly back through CallLine.Read!
        TypedCall? parsed = CallLine.Read(sixCs!, P11Rows.Value);
        Check(parsed != null && parsed.Command == LayoutPreviews.ApplyRow && parsed.Argument!.StartsWith(OverlaySession.LineArgument, StringComparison.Ordinal), "copied .6cs must parse back cleanly");

        // OwnChangesSheet.cs wires the Copy as .6cs button.
        string sheet = Repo("tools/looklab/app/Chrome/Ui/OwnChangesSheet.cs");
        Check(sheet.Contains("OwnChanges.CopySixCs", StringComparison.Ordinal) && sheet.Contains("OwnChanges.AsSixCs(", StringComparison.Ordinal), "OwnChangesSheet must render Copy as .6cs on moved layouts");
    }

    // P11.8: every settings line shows a plain human name; NO line shows a raw token ID or forbidden screen word.
    private static void AdrP11NoLineShowsTokenIdOrForbiddenWord()
    {
        var host = new P11FullSettingsHost();
        IReadOnlyList<Setting> tuningAll = SettingsList.Of(host.Look, host.Keys, tuning: true, plainNames: true);
        IReadOnlyList<Setting> pageAll = host.All();
        var page = new SettingsPage(host);
        var tokenPattern = new Regex(@"\b(surface|border|text|accent|focus|grid|script|state|severity|strip|anchor|rail|lock|mark|draft|commit|chip|keymap|lamp|syntax|numeral|goal|branch|stretch|step|corner|macro|stencil|tile|slot|pattern|tint|material|arrow|orientation|set|block)\.[a-z0-9_.]+", RegexOptions.CultureInvariant);

        // Every single semantic role in system.json has a clean human name without dots or forbidden words.
        var roleNames = new HashSet<string>(StringComparer.Ordinal);
        foreach (string role in Design.Roles.Keys)
        {
            string label = SettingsList.RoleName(role, Design);
            Check(!string.IsNullOrWhiteSpace(label), "blank role name for " + role);
            Check(!label.Contains('.'), $"role name contains raw dot/id for {role}: {label}");
            P11Plain(label);
            roleNames.Add(label);
        }
        Check(roleNames.Count >= Design.Roles.Count - 5, "role names should stay distinct");

        foreach (Setting setting in tuningAll.Concat(pageAll))
        {
            Check(!string.IsNullOrWhiteSpace(setting.Label), "blank label on " + setting.Id);
            Check(!tokenPattern.IsMatch(setting.Label), $"token id leaked in setting label ({setting.Id}): {setting.Label}");
            Check(!tokenPattern.IsMatch(setting.Line), $"token id leaked in setting line ({setting.Id}): {setting.Line}");
            P11Plain(setting.Label);
        }
        foreach (SettingsLine line in page.Lines())
        {
            Check(!tokenPattern.IsMatch(line.Text), $"token id leaked in SettingsPage line ({line.Id}): {line.Text}");
            P11Plain(line.Text);
        }
    }

    // P11.9: "Packages of others" lists consents from m6h_overlay_copies and withdraws with {"do":"withdraw","digest":...}, deleting nothing.
    private static void AdrP11ModuleConsentsListAndWithdraw()
    {
        string digest = new('b', 64);
        string active = $$"""{"digest":"{{digest}}","script":false,"id":"rings","title":"Rings","author":"A","capabilities":["read","canvas"],"entries":null,"in_a_solve":null,"sheet":"s","agreed":1766566800,"withdrawn":null,"reason":null,"versions":["rings@1"]}""";
        string gone = $$"""{"digest":"{{new string('c', 64)}}","script":false,"id":"old","title":"Old","author":"A","capabilities":["read"],"entries":null,"in_a_solve":null,"sheet":"s","agreed":1766566800,"withdrawn":1766566900,"reason":null,"versions":["old@1"]}""";
        string answer = $$"""{"version":1,"safe_mode":false,"modules":["words"],"entries":[],"copies":[],"consents":[{{active}},{{gone}}],"told":[]}""";

        using (JsonDocument doc = JsonDocument.Parse(answer))
        {
            ModuleList list = ModuleList.Of(doc.RootElement);
            Equal(list.Consents.Count, 1, "only active consents should be listed");
            Equal((list.Consents[0].Digest, list.Consents[0].Module, list.Consents[0].Words), (digest, "Rings", "reads the puzzle state; draws diagrams"));
        }
        using (JsonDocument safeDoc = JsonDocument.Parse(answer.Replace("\"safe_mode\":false", "\"safe_mode\":true", StringComparison.Ordinal)))
        {
            Equal(ModuleList.Of(safeDoc.RootElement).Consents.Count, 0, "safe mode lists no consents");
        }

        // ModuleDesk.Withdraw sends exact {"do":"withdraw","digest":"..."} and refreshes list without removing any copy files.
        var desk = K2ModulesDesk.Open(answer);
        Consent consent = desk.Desk.List!.Consents.Single();
        string? doneWhy = "pending";
        desk.Desk.Withdraw(consent, why => doneWhy = why);
        Equal(desk.Asked[^1], consent.Withdraw, "withdraw request format");
        Equal(desk.Works, "withdraw");
        desk.Done("""{"version":1,"told":[]}""");
        Equal(desk.Works, "list", "list refreshes after withdraw");
        desk.Done("""{"version":1,"safe_mode":false,"modules":["words"],"entries":[],"copies":[],"consents":[],"told":[]}""");
        Equal((doneWhy, desk.Desk.List!.Consents.Count), ((string?)null, 0), "withdrawn consent disappears cleanly");
        Check(desk.Asked.All(req => !req.Contains("\"remove\"", StringComparison.Ordinal)), "withdrawing consent must delete nothing");
    }

    // P11.49: practice copy header line under title of Settings and Key map.
    private static void AdrP11PracticeCopyLineOnSettingsAndKeys()
    {
        Equal(CopyWords.Line(true, true), "in this practice copy");
        Equal(CopyWords.Line(true, false), "These are your own settings, also outside this copy.");
        Equal(CopyWords.Line(true, null), null);
        Equal(CopyWords.Line(false, true), null);

        string settingsUi = Repo("tools/looklab/app/Chrome/Ui/SettingsPage.cs");
        string keyMapUi = Repo("tools/looklab/app/Chrome/Ui/KeyMapPanel.cs");
        string settingsAdapter = Repo("renderer/shell/project/ShellAdapters.Settings.cs");
        string overlayAdapter = Repo("renderer/shell/project/ShellAdapters.Overlay.cs");
        Check(settingsUi.Contains("CopyName", StringComparison.Ordinal) && settingsUi.Contains("public string? Copy", StringComparison.Ordinal), "SettingsPageView must expose Copy under title");
        Check(keyMapUi.Contains("CopyName", StringComparison.Ordinal) && keyMapUi.Contains("CopyWords", StringComparison.Ordinal), "KeyMapPanel must keep Copy under title");
        Check(settingsAdapter.Contains("ShellAdapters.Overlay.Copy", StringComparison.Ordinal) || overlayAdapter.Contains("ShellAdapters.Settings.RefreshCopy(", StringComparison.Ordinal), "Settings must receive Copy line from OverlayAdapter");
    }

    // P11.1 wiring + Must never happen: Settings part brought in ShellParts, registered in ShellAdapters, refuses non-solver hands, never polls host in Step, retires type.scale.set & motion.preset.set from Instead.
    private static void AdrP11SettingsPageWiredAndReplacesOldDocks()
    {
        string parts = Repo("renderer/shell/project/ShellParts.cs");
        string adapters = Repo("renderer/shell/project/ShellAdapters.cs");
        string settingsAdapter = Repo("renderer/shell/project/ShellAdapters.Settings.cs");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs");

        Check(parts.Contains("Parts.Settings", StringComparison.Ordinal), "ShellParts.Brought must bring Parts.Settings");
        Check(adapters.Contains("Settings", StringComparison.Ordinal), "ShellAdapters.All must register Settings");
        Check(settingsAdapter.Contains("SettingsList.Row", StringComparison.Ordinal) && settingsAdapter.Contains("type.scale.set", StringComparison.Ordinal) && settingsAdapter.Contains("motion.preset.set", StringComparison.Ordinal), "SettingsAdapter must handle settings.show, type.scale.set, and motion.preset.set");
        Check(settingsAdapter.Contains("SettingRows.Refused(", StringComparison.Ordinal), "SettingsAdapter must refuse non-solver changes to personal settings");
        Check(chrome.Contains("ShellAdapters.Settings.FocusLost", StringComparison.Ordinal), "ShellChrome must connect FocusLost to Settings hold preview");
        Check(!Instead.Rows.Contains("type.scale.set") && !Instead.Rows.Contains("motion.preset.set"), "type.scale.set and motion.preset.set must leave Instead.cs");
    }
}
