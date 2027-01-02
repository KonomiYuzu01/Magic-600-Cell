using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// Window package P2 (docs/progress/1.0/adr-round/P2.md): the preview in the two views, its slider, the commit of what it shows, what holds a
// word back and what just moved. The host here answers with the answers that the real one wrote (host_preview_answers.json, K2P4AnswerTests)
// and keeps its rules (renderer/bridge/host/src/preview.rs and tests/preview_commit.rs): one place for a preview, a beginning that takes the
// place of the whole, a commit of nothing that no frame showed whole, no preview in a pane when it holds none over the views' revision.
// Program.cs registers this list once.
internal static partial class Program
{
    static partial void AdrP2Tests(List<(string Name, Action Run)> tests) { tests.AddRange(AdrP2All()); tests.AddRange(AdrP2Models()); tests.AddRange(AdrP2Repairs()); tests.AddRange(AdrP2Slider()); tests.AddRange(AdrP2Commit()); tests.AddRange(AdrP2Seats()); }

    private static IEnumerable<(string Name, Action Run)> AdrP2All() => new (string, Action)[]
    {
        ("AdrP2BothViewsCarryThePreview", AdrP2BothViewsCarryThePreview),
        ("AdrP2TheMarkStaysAsLongAsThePreview", AdrP2TheMarkStaysAsLongAsThePreview),
        ("AdrP2ABeginningIsWhatIsCommitted", AdrP2ABeginningIsWhatIsCommitted),
        ("AdrP2NothingElseIsCommitted", AdrP2NothingElseIsCommitted),
        ("AdrP2ABeginningThatWasLetGo", AdrP2ABeginningThatWasLetGo),
        ("AdrP2ARefusedBeginningIsSaid", AdrP2ARefusedBeginningIsSaid),
        ("AdrP2ACommitThatRunsOn", AdrP2ACommitThatRunsOn),
        ("AdrP2AWordOfAnOlderRow", AdrP2AWordOfAnOlderRow),
        ("AdrP2BothViewsMustHaveDrawnIt", AdrP2BothViewsMustHaveDrawnIt),
        ("AdrP2TheSameWordTwice", AdrP2TheSameWordTwice),
        ("AdrP2APickIsAPlaceOrAPiece", AdrP2APickIsAPlaceOrAPiece),
        ("AdrP2EscPutsBothViewsBack", AdrP2EscPutsBothViewsBack),
        ("AdrP2AScrambleHasTwoEnds", AdrP2AScrambleHasTwoEnds),
        ("AdrP2ARepairIsWholeOnly", AdrP2ARepairIsWholeOnly),
        ("AdrP2TheFlipAndTheSides", AdrP2TheFlipAndTheSides),
        ("AdrP2AShadowHasTheMarkAndNoSlider", AdrP2AShadowHasTheMarkAndNoSlider),
        ("AdrP2TheRowMakesItsOwnBeginning", AdrP2TheRowMakesItsOwnBeginning),
        ("AdrP2TheRowWaitsForBothViews", AdrP2TheRowWaitsForBothViews),
        ("AdrP2ABeginningOfTheRowThatWasLetGo", AdrP2ABeginningOfTheRowThatWasLetGo),
        ("AdrP2TheLooseStepIsMadeWithTheRow", AdrP2TheLooseStepIsMadeWithTheRow),
        ("AdrP2EachViewSaysWhatItLeavesOut", AdrP2EachViewSaysWhatItLeavesOut),
        ("AdrP2OnlyTheSolverActs", AdrP2OnlyTheSolverActs),
        ("AdrP2WhatHoldsAWordBack", AdrP2WhatHoldsAWordBack),
        ("AdrP2AReasonGoesWithItsWord", AdrP2AReasonGoesWithItsWord),
        ("AdrP2OnlyLookTurnsAView", AdrP2OnlyLookTurnsAView),
        ("AdrP2WhatJustMoved", AdrP2WhatJustMoved),
        ("AdrP2JustMovedIsOfItsOwnCommit", AdrP2JustMovedIsOfItsOwnCommit),
        ("AdrP2JustMovedIsNotDrawnOverAPreview", AdrP2JustMovedIsNotDrawnOverAPreview),
        ("AdrP2TheMarkIsForWhatTheViewsHave", AdrP2TheMarkIsForWhatTheViewsHave),
        ("AdrP2WhatTheCommitLeavesIsSaidBefore", AdrP2WhatTheCommitLeavesIsSaidBefore),
        ("AdrP2ASliderMovedWhileItBuildsKeepsTheWhole", AdrP2ASliderMovedWhileItBuildsKeepsTheWhole),
        ("AdrP2ARowsChangeIsForTheRowsPreview", AdrP2ARowsChangeIsForTheRowsPreview),
        ("AdrP2AFlipEndsWithItsPreview", AdrP2AFlipEndsWithItsPreview),
    };

    private static readonly PairView[] AdrP2Pair = { new("Global"), new("Local", Part: true) };
    private static UserEvent AdrP2Key(string key) => UserEvent.Key(key);

    // The host, the window's step and the frames. The letters of a word are plain numbers, so that a test sees which were committed.
    private sealed class AdrP2Host : IPairCalls
    {
        private readonly bool menu;
        private ulong next, end, sequence, confirmed;
        private int[] letters = Array.Empty<int>();
        private JsonNode? origin;
        private string? ended;
        private int shown, turning = 24;
        private float turned;
        private bool wasShown;
        private Action? job;
        private PairDrawn? drawn;
        public ulong Pending, Working;
        public int Letters { set => turning = value; }
        // A job's length in steps of the window; whether frames come; which views the window has flagged; what the next calls answer.
        public int Slow;
        // How many steps after the number the receipt of a job comes.
        public int Late; private readonly List<(int Steps, CommandReceipt Receipt)> post = new();
        // Takes: whether the host gives both views the preview that they are to draw (K2ViewSeatsTests). Where it does not, both keep the state.
        // Dark: for how many readings the host has no whole answer yet, and Asked how many there were. Says: what else its answer says. Keys: a key is on its way.
        public int Dark, Asked;
        public Func<string, string>? Says;
        public bool Keys;
        // The host knows no origin of its words: a macro beside typed turns, or the rest of a program's word.
        public bool Unnamed;
        public bool Frames = true, Takes = true, Confirms = true, Presented, Clears = true, RunsOn;
        // What the row of steps says, and the row itself where the real one stands behind the pair.
        public PairRow? Row;
        public AdrP2Row? Steps;
        public readonly List<int?> Yes = new();
        public int Dropped;
        public int Remaining;
        public string? Refuses;
        public PairStand At = new("o2", 2, 4);
        public ulong Adopted = 2;
        public PairView[] Views = AdrP2Pair;
        public readonly Dictionary<string, uint> Flags = new();
        public readonly List<(string Row, string Args, UserEvent Asked)> Sent = new();
        public readonly List<int[]> Made = new();
        public readonly BoundaryLedger Ledger = new();
        public readonly PreviewPair Pair;
        public int Cleared;
        private CommandReceipt? late;

        public AdrP2Host(bool menu = false) { this.menu = menu; Pair = new PreviewPair(this, Ledger); Step(); }

        uint IPairCalls.Flags => Flags.Count > 0 && Flags.Values.Distinct().Count() == 1 ? Flags.Values.First() : 0;
        // What both views have once the window has dressed them.
        public PairSight Sight { get { Dress(); return Pair.Sight; } }
        private bool Current => Pending != 0 && Adopted == At.Revision;

        // Another preview in the one place. The window asked for it at `asked`, or it came by itself.
        public ulong Hold(int turns, string kind = "typed", PairStand? asked = null)
        {
            if (asked is { } at) Pair.Requested(new SentCall(SentState.Running, 77), at);
            Put(Enumerable.Range(100, turns).ToArray(), K2P4Origin(kind));
            return Pending;
        }
        // Another beginning in the one place, which no press of this window asked for.
        public void Other(int first, int whole) => Put(Enumerable.Range(500, first).ToArray(), Part(K2P4Origin("typed"), first, whole));
        // As the host writes it (Origin::part in rust/c600-command/src/layer/preview.rs): a word without a named origin gives a beginning without one, and the
        // beginning of a beginning is one of the whole word.
        private static JsonNode? Part(JsonNode? of, int first, int turns)
        {
            if (of == null) return null;
            bool part = of["kind"]!.GetValue<string>() == "part"; JsonNode from = JsonNode.Parse($"{{\"first\":{first},\"kind\":\"part\",\"of\":{(part ? of["of"]!.GetValue<int>() : turns)}}}")!;
            from["from"] = (part ? of["from"] : of)!.DeepClone(); return from;
        }
        private void Put(int[] word, JsonNode? from, ulong? id = null)
        {
            if (Unnamed) from = null;
            // The settle interval counts from the frame that shows the new one, where a frame showed the one before.
            (Pending, letters, origin, ended, shown, Presented, Remaining) = (id ?? ++next, word, from, null, word.Length, false, Presented || wasShown ? 250 : 0);
            wasShown = false;
        }
        public void Stale() => (ended, end) = ("stale", Pending);
        // The host's clear drops the preview and a word that it still works out.
        public void Gone() { (ended, end) = ("dropped", Pending); (Pending, Working, job, Presented) = (0, 0, null, false); }
        // A turn, or any other change of the puzzle from elsewhere.
        public void Turned() { At = At with { Revision = At.Revision + 1 }; if (Pending != 0) Stale(); Presented = false; }
        public void Edited() => At = At with { Edition = At.Edition + 1 };
        public void Reopened() { At = new("o3", 2, 4); Adopted = 2; (Pending, next, ended, Presented, drawn, Working, job) = (0, 0, null, false, null, 0, null); }

        public string? Make(UserEvent asked, int? first) { Yes.Add(first); return Steps?.Model.Make(asked, first); }
        public bool Drop() { Dropped++; return Steps?.Model.Drop() ?? true; }
        public bool Clear() { Cleared++; if (Clears && Pending != 0) Gone(); return Clears; }

        public SentCall? Send(string row, string args, UserEvent asked)
        {
            Sent.Add((row, args, asked));
            if (Refuses is { } no) return new SentCall(SentState.Ended) { Receipt = Told("work ended", ("outcome", "refused"), ("message", no)) };
            using var read = JsonDocument.Parse(args);
            if (row == SolveMix.CancelRow && read.RootElement.GetProperty("preview").GetUInt64() == Pending) { Gone(); return new SentCall(SentState.Ended) { Receipt = Told("cut") }; }
            if (row == SolveMix.CancelRow) { Equal(read.RootElement.GetProperty("preview").GetUInt64(), Working, "the end of another word's work"); (Working, job) = (0, null); return new SentCall(SentState.Ended) { Receipt = Told("cut") }; }
            if (row == PreviewWords.BuildRow)
            {
                // The row's own word: with Jumble on the turns themselves.
                if (read.RootElement.GetProperty("draft").TryGetProperty("letters", out JsonElement turns))
                {
                    Put(turns.EnumerateArray().Select(turn => AdrP2Row.Number(turn.GetProperty("cap").GetInt32(), int.Parse(turn.GetProperty("letter").GetProperty("request").GetString()!.Trim().Split('|')[1]))).ToArray(), K2P4Origin("typed"));
                    return new SentCall(SentState.Ended) { Receipt = Told("cut", ("preview", Pending), ("job", 3)) };
                }
                JsonElement part = read.RootElement.GetProperty("draft").GetProperty("part");
                int first = part.GetProperty("first").GetInt32();
                Check(part.GetProperty("preview").GetUInt64() == Pending && first > 0 && first < letters.Length, "the host has no such beginning: " + args);
                JsonNode? from = Part(origin, first, letters.Length);
                int[] word = letters[..first];
                if (Slow == 0) { Put(word, from); return new SentCall(SentState.Ended) { Receipt = Told("cut", ("preview", Pending), ("job", 3)) }; }
                int wait = Slow; ulong whole = Pending; (Working, turning) = (++next, first); ulong mine = Working;
                // A part of a preview that is gone or out of date by then is refused.
                job = () =>
                {
                    if (--wait > 0) return;
                    (Working, job) = (0, null);
                    bool there = Pending == whole && ended == null;
                    if (there) Put(word, from, mine);
                    CommandReceipt told = there ? Told("cut", ("preview", Pending), ("job", 3)) : Told("cut", ("outcome", "refused"), ("message", "the preview is not there any more"));
                    if (Late > 0) post.Add((Late, told)); else if (Steps != null) Steps.Take(told); else Pair.Take(told);
                };
                return new SentCall(SentState.Running, 3);
            }
            // The commit, by the number of the preview. The host refuses what no frame showed whole, also where the window should have known.
            JsonElement named = read.RootElement.GetProperty("preview");
            Check(row == (menu ? "jumble.word.commit" : "operation.execute") && named.GetUInt64() == Pending && Presented && Remaining == 0 && ended == null && Working == 0 && Current,
                $"the host refuses this commit: {row} {named} of {Pending}, presented {Presented}, {Remaining} ms, {ended}");
            late = Told("committed", ("preview", Pending), ("row", row), ("display.engine_revision", At.Revision + 1));
            if (RunsOn) return new SentCall(SentState.Running);
            Land();
            return new SentCall(SentState.Ended) { Receipt = late };
        }
        public CommandReceipt Land()
        {
            Made.Add(letters);
            (ended, end, Pending, Presented) = ("committed", Pending, 0, false);
            // The commit empties the row.
            At = At with { Revision = At.Revision + 1, Edition = At.Edition + 1 };
            return late!;
        }
        public static CommandReceipt Told(string name, params (string, object?)[] set) =>
            CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P4Real(name, "receipt", set) + "]}").Single();

        public HostWord? Result(ulong id) { Asked++; return Dark-- <= 0 && Answer(id) is { } answer ? HostWord.Read(Says?.Invoke(answer) ?? answer, id) : null; }
        public string? Answer(ulong id)
        {
            if (id != Pending) return null;
            return menu ? K2P4Real("menu word", "result", ("preview", id), ("value.id", id), ("effect.preview", id), ("value.commit_args.preview", id), ("value.steps", letters.Length), ("value.origin", origin), ("effect.origin", origin))
                : K2P4Real("cut", "result", ("preview", id), ("value.id", id), ("effect.preview", id), ("value.primitive_count", letters.Length), ("effect.origin", origin));
        }
        // The host's file is large, and the window asks for the state at every step: one answer for each state is enough.
        private static readonly Dictionary<(ulong, bool, int, ulong, string?, ulong, int), HostPreview> states = new();
        public HostPreview State()
        {
            var key = (Pending, Presented, Remaining, ended == null ? 0 : end, ended, Working, turning);
            if (!states.TryGetValue(key, out HostPreview? state))
                states[key] = state = HostPreview.Read(K2P4State(Pending == 0 ? null : Pending, Presented, Remaining, ended == null ? null : K2P4End(end, ended), Working == 0 ? null : K2P4Work(Working, turning)))!;
            return state;
        }

        // One step of the window: what it reads, what it then sets, and the frame.
        public void Step(int times = 1)
        {
            for (int i = 0; i < times; i++)
            {
                for (int at = post.Count - 1; at >= 0; at--) { var (steps, receipt) = post[at]; if (steps > 1) post[at] = (steps - 1, receipt); else { post.RemoveAt(at); if (Steps != null) Steps.Take(receipt); else Pair.Take(receipt); } }
                job?.Invoke();
                Pair.Follow(new PairNow(At, State(), new PairReport(At.Revision, Adopted, drawn), confirmed, Views) { Row = Steps?.Row ?? Row, Keys = Keys }, Result);
                Steps?.Model.Step(Adopted, false);
                Dress();
                if (!Frames) continue;
                Frame(Flags);
            }
        }
        // The window gives every view what the pair says. The host refuses a preview's flag where it holds none over the views' revision.
        public void Dress()
        {
            foreach (string gone in Flags.Keys.Where(name => Views.All(view => view.Name != name)).ToArray()) Flags.Remove(gone);
            foreach (PairView view in Views)
            {
                uint flags = Takes ? Pair.Wish : 0;
                if (flags != 0 && (!Flags.TryGetValue(view.Name, out uint had) || had != flags)) Check(Current, "the host has no preview to draw in " + view.Name);
                Flags[view.Name] = flags;
            }
            if (Pair.Picture is not { } at || !Current) return;
            Check(at.Id == Pending && at.Step >= 0 && at.Step <= letters.Length && origin?["kind"]!.GetValue<string>() != "scramble", $"the host cannot draw {at}");
            Check(Pair.Phase is >= 0 and <= 1 && (Pair.Phase == 0 || at.Step < letters.Length), $"the host refuses the phase {Pair.Phase} of {at}");
            if (shown != at.Step) (shown, Presented) = (at.Step, false); turned = Pair.Phase;
        }
        public void Frame(IReadOnlyDictionary<string, uint> flags)
        {
            // Between a commit and its picture the last frame stays.
            if (flags.Values.Any(flag => flag != 0) && !Current) { if (Adopted == At.Revision - 1) return; Check(false, "a view with a preview's flag and no preview is not drawn"); }
            drawn = new PairDrawn(++sequence, Adopted, flags.Values.Any(flag => flag != 0) ? Pending : 0, shown, flags.Values.Count(flag => flag == 2), flags.Values.Count(flag => flag == 6));
            // The host counts one view that leaves nothing out.
            bool whole = Current && shown == letters.Length && turned == 0 && Views.Any(view => !view.Part && !view.Filtered && flags.GetValueOrDefault(view.Name) == 2);
            if (!whole) Presented = false;
            if (!Confirms) return;
            confirmed = sequence;
            if (whole && ended == null) { if (Presented) Remaining = 0; Presented = wasShown = true; }
        }
        public void Adopt() => Adopted = At.Revision;
    }

    // The real row of steps behind the pair, with Jumble on, where the row lives in the window. What stands here between the two is what the
    // window's adapter has to do: it notes which preview was built for the row, and the row reads the host through the pair.
    private sealed class AdrP2Row : IStepsSession
    {
        public readonly AdrP2Host Host = new(menu: true);
        public readonly StepsModel Model;
        public readonly List<string> Said = new();
        private ulong? picture;
        public AdrP2Row() { Model = new(this); Host.Steps = this; Take(AdrP2Host.Told("cut")); Frames(2); }

        public static int Number(int cap, int item) => cap * 100 + item;
        public PairRow Row => new(Model.Shadow, Model.State, picture, Model.Busy, Model.Refusal);
        private CommandReceipt Here(CommandReceipt receipt) => receipt with { Moment = SolveMoment.Of(Host.At.Opening, $"{{\"session\":\"solve\",\"epoch\":1,\"identity\":\"full\",\"mode\":\"{SolveCrossing.JumbleOn}\",\"head\":\"e{Host.At.Revision}\",\"state\":{Host.At.Revision},\"workspace\":0,\"protection\":0,\"digest\":\"d{Host.At.Revision}\"}}"),
            Opening = Host.At.Opening, EngineRevision = Host.At.Revision };
        public void Take(CommandReceipt receipt) { if (receipt.Row == PreviewWords.BuildRow && receipt.Preview is { } id) picture = id; Host.Pair.Take(receipt); Model.Take(Here(receipt)); }

        public void Frames(int count = 1)
        {
            for (int i = 0; i < count; i++)
            {
                Host.At = Host.At with { Edition = Model.Row.Edition };
                Host.Step(); Host.Adopt();
                if (Model is { State: ShadowState.Waits, Shadow: { Preview: null } alone }) Model.Drawn(alone.Edition);
            }
        }
        // Turns of cap 3 by the items 12, 13 and so on, each put and kept.
        public int[] Fill(int turns, int from = 12)
        {
            for (int item = from; item < from + turns; item++)
            {
                Equal(Model.Put(StepTurns.Of(3, item), AdrP2Key("t")), null); Frames(6);
                Equal(Model.State, ShadowState.Stands, "the shadow of step " + item); Equal(Model.Keep(AdrP2Key("+")), null); Frames(6);
            }
            return Enumerable.Range(from, turns).Select(item => Number(3, item)).ToArray();
        }
        public int[] Kept => Model.Row.Steps.Select(step => StepTurns.Read(step.Word, true) is var (cap, item) ? Number(cap, item) : 0).ToArray();

        public string? Prepare() => null;
        public SentCall Send(string row, string args, UserEvent? asked)
        {
            SentCall sent = Host.Send(row, args, asked!)!;
            if (sent.Receipt is not { } receipt) return sent;
            receipt = Here(receipt); Take(receipt);
            return sent with { Receipt = receipt };
        }
        public string? Run(string row, UserEvent asked) => throw new Exception("the row runs " + row);
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class => throw new Exception("with Jumble on the row reads no record");
        public HostPreview? Preview() => Host.Pair.Judged(Host.State());
        public string? Result(ulong preview) => Host.Answer(preview) is { } answer ? Host.Says?.Invoke(answer) ?? answer : null;
        public (string Name, long? Turns)? Macro(string record) => null;
        public string Letter(int item) => $"{{\"request\":\"M|{item}\\n\"}}";
        public void Say(string row, string why) => Said.Add(why);
        public void Tell(string words) => Said.Add(words);
    }

    // ----- 1. the flags, the mark and the slider -----

    private static void AdrP2BothViewsCarryThePreview()
    {
        foreach (bool menu in new[] { false, true })
            foreach (PairView[] room in new[] { AdrP2Pair, new[] { new PairView("Corner") } })
            {
                string where = $"Jumble {menu}, {room.Length} views: ";
                var host = new AdrP2Host(menu) { Views = room }; var pair = host.Pair;
                void All(string when, uint flags, PairMark mark, PairSlider? slider)
                {
                    host.Dress();
                    Sequence(room.Select(view => host.Flags[view.Name]), room.Select(_ => flags), where + when + ": a view draws something else");
                    Equal(host.Sight, new PairSight(flags, mark), where + when); Equal(pair.Slider, slider, where + when);
                }
                host.Step(); All("nothing", 0, PairMark.None, null); Equal((pair.Button, pair.Refusal), ("Commit", RepairPreview.NoPreview));
                ulong id = host.Hold(12); host.Step(2);
                All("a preview", 2, PairMark.Preview, new(12, 12, true, 12)); Equal((pair.Button, pair.Said), ("Commit", PreviewWords.Ready)); Equal(pair.Refusal, null, where + "it was drawn");
                Equal(pair.Move("start", AdrP2Key("Home")), null); All("before", 6, PairMark.Preview, new(0, 12, true, 12)); Equal((pair.Picture, pair.Refusal), (null, RepairPreview.AtTheStart));
                Equal(pair.Move("5", UserEvent.Click("stop.5")), null); All("a stop", 2, PairMark.Preview, new(5, 12, true, 12)); Equal((pair.Picture, pair.Button), ((id, 5), "Commit 5/12"));
                host.Step(3); Check(!host.Presented, "the test's host counts a stop as the whole"); Equal(pair.Refusal, null, where + "a stop between");
                // A beginning.
                host.Confirms = false; Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step();
                All("a beginning", 2, PairMark.Preview, new(5, 5, true, 12)); Equal((pair.Button, pair.Waits, pair.Said.Text), ("Commit 5/12", true, "Commit 5/12 waits for both views"));
                // Its commit. The picture of the end stays until the views have the new state, and it is the new state: no mark.
                host.Confirms = true; host.Step(4); Equal(host.Made.Count, 1, where + "commits"); All("a commit", 2, PairMark.None, null); Equal((pair.Said, pair.Refusal, pair.Waits), (PreviewWords.Done, HostPreview.Committed, false));
                host.Adopt(); host.Step(); All("the new state", 0, PairMark.None, null); Equal(pair.Said, PreviewWords.None);
                // A refusal takes nothing away.
                host.Hold(3); host.Step(4); host.Refuses = "no"; Equal(pair.Commit(AdrP2Key("Enter")), "no"); host.Step(); All("a refusal", 2, PairMark.Preview, new(3, 3, true, 3)); Equal(pair.Why, "no"); host.Refuses = null;
                // A drop, by the host and by the solver.
                host.Gone(); host.Step(); All("a drop", 0, PairMark.None, null);
                host.Hold(1); host.Step(2); All("one turn", 2, PairMark.Preview, new(1, 1, false, 1)); Equal(pair.Cancel(AdrP2Key("Esc")), null); All("put away", 0, PairMark.None, null);
            }
    }

    private static void AdrP2TheMarkStaysAsLongAsThePreview()
    {
        // A lock changes while the preview stands: the picture stands on, it is out of date, and it does not look like one that can be committed.
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(2); host.Stale(); host.Step();
        Equal((host.Sight, pair.Said, pair.Refusal), (new PairSight(2, PairMark.OutOfDate), PreviewWords.Old, HostPreview.OutOfDate)); Equal(pair.Move("3", AdrP2Key("Left")), HostPreview.OutOfDate);
        // The state changes: the host draws nothing over it, so the views show the state, without a mark, and the part says what became of the preview.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(2); host.Turned(); host.Step(); Equal((host.Sight, pair.Said), (new PairSight(0, PairMark.None), PreviewWords.Old));
        host.Adopt(); host.Step(2); Equal(host.Sight, new PairSight(0, PairMark.None), "the older preview comes back over the new state"); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Made.Count == 0, "an older preview is committed");
        // Another word still in work beside it.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(2); host.Working = 9; host.Step(); Equal((host.Sight, pair.Said, pair.Refusal), (new PairSight(2, PairMark.Preview), PreviewWords.Older, HostPreview.AtWork(24)));
        // Another solve has previews of its own under the same numbers.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(2); host.Reopened(); host.Step(); Equal((host.Sight, pair.Word), (new PairSight(0, PairMark.None), null));
        host.Hold(3); host.Step(2); Equal(pair.Slider, new PairSlider(3, 3, true, 3), "the other solve's preview 1 is taken for this one's");
    }

    private static void AdrP2TheMarkIsForWhatTheViewsHave()
    {
        foreach (string stop in new[] { "end", "start", "5" })
        {
            var host = new AdrP2Host { Takes = false }; var pair = host.Pair; int told = 0; host.Hold(12); host.Step(2); if (stop != "end") pair.Move(stop, AdrP2Key("x")); host.Step(3);
            // Both views keep the state's picture: no mark, a pick is one in the state, and nothing that no frame drew is committed.
            Check(pair.Wish != 0, "the pair asks for nothing"); Equal((host.Sight, pair.Picks, pair.Picked(7, 812)), (new PairSight(0, PairMark.None), PairPicks.State, (7, 812)), stop);
            if (stop == "end") { Check(pair.Refusal != null && pair.Commit(AdrP2Key("Enter")) != null && host.Sent.Count == 0, "what no view has is committed"); }
            // They have it: the mark comes with it, and the part is told.
            pair.Changed += () => told++; host.Takes = true; host.Step(2); Equal(host.Sight.Mark, PairMark.Preview, stop); Check(told > 0, "nobody is told that the views have it now");
        }
        // The views lose it while its beginning waits for its picture.
        var late = new AdrP2Host(); late.Hold(12); late.Step(3); late.Pair.Move("5", AdrP2Key("Left")); late.Step(); late.Confirms = false; late.Pair.Commit(AdrP2Key("Enter")); late.Step(); late.Takes = false; late.Confirms = true; late.Step(8);
        Equal((late.Made.Count, late.Sight.Mark), (0, PairMark.None), "a beginning that the views do not have is committed"); late.Takes = true; late.Step(6); Sequence(late.Made.Single(), Enumerable.Range(100, 5));
    }

    // ----- 2. "Commit 5/12" -----

    private static void AdrP2WhatTheCommitLeavesIsSaidBefore()
    {
        // A macro's or a program's preview: the host has one place, and the turns behind the beginning are gone with the whole.
        var host = new AdrP2Host(); var pair = host.Pair; Equal(pair.Rest, null); host.Hold(12); host.Step(3); Equal(pair.Rest, null, "the whole leaves something");
        foreach (var (stop, rest) in new[] { ("5", "The other 7 turns are not kept"), ("11", "The last turn is not kept"), ("start", null), ("end", null) }) { pair.Move(stop, AdrP2Key("x")); Equal(pair.Rest, rest, stop); }
        // It is said before the press, and is no news once the beginning stands.
        pair.Move("5", AdrP2Key("x")); host.Step(); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(2); Equal(pair.Rest, null);
        var long1 = new AdrP2Host(); long1.Hold(2000); long1.Step(3); long1.Pair.Move("5", AdrP2Key("x")); Equal(long1.Pair.Rest, "The other 1,995 turns are not kept");
        // A repair has no beginning that could be committed.
        var repair = new AdrP2Host(true); repair.Hold(12, "repair"); repair.Step(3); repair.Pair.Move("5", AdrP2Key("x")); Equal(repair.Pair.Rest, null);
        // The row of steps keeps them, and that is so.
        var row = new AdrP2Row(); int[] word = row.Fill(3); row.Host.Pair.Move("2", AdrP2Key("x")); Equal(row.Host.Pair.Rest, "The last step stays in the row"); row.Host.Pair.Move("1", AdrP2Key("x")); Equal(row.Host.Pair.Rest, "The other 2 steps stay in the row");
        row.Frames(2); row.Host.Pair.Commit(AdrP2Key("Enter")); row.Frames(8); Sequence(row.Kept, word[1..]);
    }

    private static void AdrP2ASliderMovedWhileItBuildsKeepsTheWhole()
    {
        foreach (string how in new[] { "slider", "flip" })
            // At once, before the host names its work, and while it works.
            foreach (int steps in new[] { 0, 1, 2, 5 })
            {
                var host = new AdrP2Host { Slow = 9 }; var pair = host.Pair; ulong whole = host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step(2); pair.Commit(AdrP2Key("Enter")); host.Step(steps);
                if (how == "slider") pair.Move("4", AdrP2Key("Left")); else { pair.Flip(true, AdrP2Key("o")); pair.Flip(false); }
                string where = $"{how}, {steps}: "; Equal((pair.Waits, pair.Why), (false, PreviewPair.LetGo), where); host.Step(20);
                Equal((host.Pending, pair.Slider), (whole, new PairSlider(how == "slider" ? 4 : 5, 12, true, 12)), where + "the beginning took the place of the whole"); Equal(host.Made.Count, 0);
                Sequence(host.Sent.Select(call => call.Row), new[] { PreviewWords.BuildRow, SolveMix.CancelRow }, where + "its work ends once"); Equal(host.Ledger.Unasked.Count, 0);
                // The next press is for what stands then.
                host.Slow = 2; pair.Move("7", AdrP2Key("x")); host.Step(2); Equal(pair.Commit(AdrP2Key("Enter")), null, where); host.Step(10); Sequence(host.Made.Single(), Enumerable.Range(100, 7));
            }
        // A press before the earlier work has ended asks for nothing beside it.
        var quick = new AdrP2Host { Slow = 9 }; quick.Hold(12); quick.Step(3); quick.Pair.Move("5", AdrP2Key("Left")); quick.Step(2); quick.Pair.Commit(AdrP2Key("Enter")); quick.Pair.Move("4", AdrP2Key("Left"));
        Equal(quick.Pair.Commit(AdrP2Key("Enter")), HostPreview.AtWork(5)); Equal(quick.Sent.Count, 1); quick.Step(3); Equal(quick.Pair.Refusal, null);
        // Another word in work is not the one that was let go.
        var other = new AdrP2Host { Slow = 9 }; other.Hold(12); other.Step(3); other.Pair.Move("5", AdrP2Key("Left")); other.Step(2); other.Pair.Commit(AdrP2Key("Enter")); other.Pair.Move("4", AdrP2Key("Left")); other.Working = 9; other.Letters = 24; other.Step(); Equal(other.Sent.Count, 1, "another word's work is ended");
    }

    private static void AdrP2ARowsChangeIsForTheRowsPreview()
    {
        // The preview of a macro or a program stands while the solver writes in the row.
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3); host.Edited(); host.Step(3); Equal((host.Sight.Mark, pair.Refusal), (PairMark.Preview, null), "an edit of the row ages another word's preview");
        Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Made.Single().Length, 12);
        // A beginning of it too, once it stands; a press that waits is let go by any other act.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("x")); host.Step(); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(2); host.Edited(); host.Step(); Equal((pair.Waits, pair.Why), (false, PreviewPair.LetGo));
        host.Confirms = true; host.Step(4); Equal((host.Made.Count, host.Sight.Mark, pair.Refusal), (0, PairMark.Preview, null)); host.Edited(); host.Step(2); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Made.Single().Length, 5);
        // A turn ages it all the same, and the row's own preview is as old as the row.
        host = new AdrP2Host(); host.Hold(12); host.Step(3); host.Turned(); host.Step(); Equal(host.Pair.Refusal, HostPreview.OutOfDate);
        host = new AdrP2Host(); host.Hold(12, asked: host.At); host.Step(3); Equal(host.Pair.Refusal, null); host.Edited(); host.Step(); Equal((host.Sight.Mark, host.Pair.Refusal), (PairMark.OutOfDate, HostPreview.OutOfDate));
    }

    private static void AdrP2AFlipEndsWithItsPreview()
    {
        // The key is let go over nothing, or never: the next preview stands at its end, as its slider says.
        foreach (string how in new[] { "Esc", "another", "another solve" })
        {
            var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3); pair.Flip(true, AdrP2Key("o")); host.Step(2);
            if (how == "Esc") { pair.Cancel(AdrP2Key("Esc")); host.Step(2); } if (how == "another solve") { host.Reopened(); host.Step(2); }
            host.Hold(3); host.Step(6); Equal((pair.At, host.Sight, pair.Refusal), (3, new PairSight(2, PairMark.Preview), null), how); Equal(pair.Flip(false), null); Equal(host.Sight.Flags, 2u, how);
        }
    }

    private static void AdrP2ABeginningIsWhatIsCommitted()
    {
        foreach (bool menu in new[] { false, true })
            foreach (int slow in new[] { 0, 2 })
                for (int stop = 1; stop <= 12; stop++)
                {
                    var host = new AdrP2Host(menu) { Slow = slow }; var pair = host.Pair; host.Hold(12); host.Step(3);
                    if (stop < 12) Equal(pair.Move(stop.ToString(), UserEvent.Click("stop")), null);
                    // Nothing is asked for while the slider stands or moves.
                    host.Step(3); Equal(host.Sent.Count, 0, "the slider asks the host"); Equal(pair.Button, stop < 12 ? $"Commit {stop}/12" : "Commit");
                    UserEvent press = AdrP2Key("Enter"); Equal(pair.Commit(press), null, $"stop {stop}");
                    for (int more = 0; more < 10; more++) { if (pair.Waits) Equal(pair.Commit(AdrP2Key("Ctrl+Enter")), null, "a press while it waits says something"); Check(host.Sent.Count <= (stop < 12 ? 2 : 1), "a second press asks again"); host.Step(); }
                    Equal(host.Made.Count, 1, $"stop {stop}: commits"); Sequence(host.Made[0], Enumerable.Range(100, stop), $"stop {stop}: another word was committed");
                    Sequence(host.Sent.Select(call => call.Row), stop < 12 ? new[] { "operation.preview", menu ? "jumble.word.commit" : "operation.execute" } : new[] { menu ? "jumble.word.commit" : "operation.execute" });
                    Check(host.Sent.All(call => ReferenceEquals(call.Asked, press)), "another act stands behind the commit than the one press"); Equal(host.Ledger.Unasked.Count, 0);
                }
        // The beginning of a beginning is counted in the whole word.
        var twice = new AdrP2Host(); twice.Hold(12); twice.Step(3); twice.Pair.Move("8", AdrP2Key("Left")); twice.Confirms = false; twice.Pair.Commit(AdrP2Key("Enter")); twice.Step(2); twice.Confirms = true;
        twice.Pair.Move("3", AdrP2Key("Left")); Equal((twice.Pair.Button, twice.Pair.Slider), ("Commit 3/12", new PairSlider(3, 8, true, 12))); twice.Pair.Commit(AdrP2Key("Enter")); twice.Step(6); Sequence(twice.Made.Single(), new[] { 100, 101, 102 });
        // A press that waited for its turn saw the whole. It is for the beginning by now, and the session is told so.
        var queued = new AdrP2Host(); ulong seen = queued.Hold(12); queued.Step(3); queued.Pair.Move("5", AdrP2Key("Left")); queued.Pair.Commit(AdrP2Key("Enter") with { Saw = new Sight(1, 2, seen) }); queued.Step(6);
        Equal((queued.Sent[0].Asked.Saw!.Value.Preview, queued.Sent[1].Asked.Saw!.Value.Preview), (seen, seen + 1), "the commit names what the press saw and not what it was for");
    }

    private static void AdrP2NothingElseIsCommitted()
    {
        var between = new (string Name, Action<AdrP2Host> Do)[]
        {
            ("a turn", host => host.Turned()), ("a change of the row", host => host.Edited()), ("a lock", host => { if (host.Pending != 0) host.Stale(); }), ("another preview", host => host.Hold(12)),
            ("the same number of turns", host => host.Hold(5)), ("a drop", host => host.Gone()), ("Esc", host => host.Pair.Cancel(AdrP2Key("Esc"))), ("the slider", host => host.Pair.Move("2", AdrP2Key("Left"))),
            ("the flip", host => host.Pair.Flip(true)), ("another solve", host => host.Reopened()),
        };
        foreach (var (name, act) in between)
            // The moments between the two steps: the beginning is asked for, worked out, stands, was drawn and not seen, settles.
            for (int moment = 0; moment < 5; moment++)
            {
                var host = new AdrP2Host { Slow = 2 }; var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Step();
                host.Confirms = false; Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(Math.Min(moment, 3)); if (moment == 4) { host.Confirms = true; host.Step(); }
                Check(pair.Waits && host.Made.Count == 0, $"{name}, {moment}: the test comes too late");
                act(host); host.Confirms = true;
                // What let the commit go stays let go, also when the views are free again.
                host.Step(4); if (host.Adopted != host.At.Revision) host.Adopt(); pair.Flip(false); host.Step(8); Equal(host.Made.Count, 0, $"{name}, {moment}: committed after it"); Check(!pair.Waits, $"{name}, {moment}: it still waits");
            }
    }

    private static void AdrP2ABeginningThatWasLetGo()
    {
        // The host has the beginning in the one place that it has. The whole is gone, so neither the slider nor the button offers it again.
        var host = new AdrP2Host(); var pair = host.Pair; ulong whole = host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(2);
        Equal(pair.Move("4", AdrP2Key("Left")), null); Equal((pair.Waits, pair.Why), (false, PreviewPair.LetGo)); host.Confirms = true;
        Equal(pair.Move("end", AdrP2Key("End")), null); Equal((pair.Slider, pair.Button), (new PairSlider(5, 5, true, 12), "Commit 5/12")); Equal(pair.Move("forward", AdrP2Key("Right")), RepairPreview.AtTheEnd);
        host.Step(4); Equal(host.Made.Count, 0, "it commits by itself"); Equal(pair.Commit(AdrP2Key("Enter")), null); Sequence(host.Made.Single(), Enumerable.Range(100, 5)); Check(host.Sent.Skip(1).All(call => !call.Args.Contains($"\"preview\":{whole}", StringComparison.Ordinal)), "the whole is named after its beginning took its place");
        // Two quick moves of the slider ask for nothing, and the press takes the stop on the screen.
        host = new AdrP2Host { Slow = 3 }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); pair.Move("6", AdrP2Key("Right")); host.Step(); Check(host.Sent.Count == 0 && host.Sight.Mark == PairMark.Preview, "a move asks for a beginning"); pair.Commit(AdrP2Key("Enter")); host.Step(9); Sequence(host.Made.Single(), Enumerable.Range(100, 6));
    }

    private static void AdrP2ARefusedBeginningIsSaid()
    {
        // At once.
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Refuses = "The word is refused at prefix 4: 2 pieces cross cap 57's cut";
        Equal(pair.Commit(AdrP2Key("Enter")), "The word is refused at prefix 4: 2 pieces cross cap C58's cut"); Equal((pair.Waits, pair.At, host.Sight.Mark), (false, 5, PairMark.Preview));
        // By the receipt of its job. Another job's receipt is none of it.
        CommandReceipt Ended(int job) => CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P4Real("cut", "receipt", ("outcome", "refused"), ("job", job), ("message", "no such word")) + "]}").Single();
        host = new AdrP2Host { Slow = 9 }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); pair.Commit(AdrP2Key("Enter")); host.Step();
        pair.Take(Ended(4)); Check(pair.Waits, "another job's end lets it go"); pair.Take(Ended(3)); Equal((pair.Waits, pair.Why), (false, "no such word"));
        // The beginning stands, and its own check holds it back.
        host = new AdrP2Host(); pair = host.Pair; host.Hold(12); host.Step(3); pair.Move("5", AdrP2Key("Left")); host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(); host.Confirms = true; host.Refuses = "no";
        host.Step(6); Equal((pair.Waits, pair.Why, host.Sent.Count), (false, "no", 2), "a refused commit is sent again");
    }

    private static void AdrP2ACommitThatRunsOn()
    {
        var host = new AdrP2Host { RunsOn = true }; var pair = host.Pair; host.Hold(12); host.Step(3); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(pair.Commit(AdrP2Key("Enter")), null); host.Step(2);
        Equal((host.Sent.Count, pair.Waits), (1, true), "a commit that runs is sent again"); Equal((pair.Cancel(AdrP2Key("Esc")), host.Cleared), (WordCommit.Runs, 0)); Equal(pair.Move("3", AdrP2Key("Left")), WordCommit.Runs);
        pair.Take(host.Land()); Equal((host.Sight.Mark, pair.Waits, pair.Refusal), (PairMark.None, false, HostPreview.Committed)); host.Step(); host.Adopt(); host.Step(); Equal((pair.Word, host.Made.Count), (null, 1));
        // The host's own state says it as well as the receipt does.
        host = new AdrP2Host { RunsOn = true }; pair = host.Pair; host.Hold(12); host.Step(3); pair.Commit(AdrP2Key("Enter")); host.Land(); host.Step(); Equal((host.Sight.Mark, pair.Said), (PairMark.None, PreviewWords.Done));
    }

    private static void AdrP2AWordOfAnOlderRow()
    {
        // The row is asked for at one edition and changed before the answer comes: it is the picture of a row that is no more.
        var host = new AdrP2Host(); var pair = host.Pair; PairStand asked = host.At; host.Edited(); host.Hold(12, asked: asked); host.Step(4);
        Equal((host.Sight.Mark, pair.Refusal), (PairMark.OutOfDate, HostPreview.OutOfDate)); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Sent.Count == 0, "the older row is committed");
        host.Hold(11, asked: host.At); host.Step(5); Equal((host.Sight.Mark, pair.Refusal), (PairMark.Preview, null), "the present row's picture is taken for the older one's");
        // A request that ended without a preview is not the next one's.
        host = new AdrP2Host(); pair = host.Pair; pair.Requested(new SentCall(SentState.Running, 3), host.At); host.Edited(); pair.Take(CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P4Real("cut", "receipt", ("outcome", "cancelled")) + "]}").Single());
        host.Hold(12); host.Step(4); Equal(pair.Refusal, null, "a word is out of date by the request of another");
    }

    // ----- what no frame has shown -----

    private static void AdrP2BothViewsMustHaveDrawnIt()
    {
        var host = new AdrP2Host { Frames = false }; var pair = host.Pair; host.Hold(12); host.Step(3); Equal(pair.Refusal, HostPreview.NotShown); Check(pair.Commit(AdrP2Key("Enter")) == HostPreview.NotShown && host.Sent.Count == 0, "a commit of what no frame has shown");
        // One view drew it. The host is content with that, and the solver has seen half of it.
        host.Frame(new Dictionary<string, uint> { ["Global"] = 2, ["Local"] = 0 }); host.Step(); Check(host.Presented, "the test's host asks for both"); Equal(pair.Refusal, PreviewPair.OneViewOnly); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Sent.Count == 0, "a commit of what one view shows");
        // Both drew it, and that frame is not on the screen yet.
        host.Confirms = false; host.Frame(host.Flags); host.Step(); Equal(pair.Refusal, PreviewPair.OneViewOnly, "a frame that nobody has seen counts"); host.Confirms = true; host.Frame(host.Flags); host.Step(); Equal(pair.Refusal, null);
        // A view in two halves has two panes, and each has to show it.
        var halves = new PairNow(host.At, host.State(), new PairReport(2, 2, new PairDrawn(90, 2, host.Pending, 12, 2, 0)), 90, AdrP2Pair) { Panes = 3 }; pair.Follow(halves, host.Result); Equal(pair.Refusal, PreviewPair.OneViewOnly);
        pair.Follow(halves with { Report = new PairReport(2, 2, new PairDrawn(91, 2, host.Pending, 12, 3, 0)), Confirmed = 91 }, host.Result); Equal(pair.Refusal, null);
        // Where every view leaves pieces out the host never counts it, so the button says what helps, at a stop between too.
        host = new AdrP2Host { Views = new[] { new PairView("Global", 40, Filtered: true), new PairView("Local", Part: true) } }; pair = host.Pair; host.Hold(12); host.Step(4); Equal(pair.Refusal, PreviewPair.PartsOnly); pair.Move("5", AdrP2Key("Left")); Equal(pair.Commit(AdrP2Key("Enter")), PreviewPair.PartsOnly); Equal((host.Sent.Count, pair.Waits), (0, false));
        // The report as the host writes it (renderer/bridge/host/src/preview.rs, m6h_preview_report; the recorded answers have none).
        const string report = "{\"adopted_revision\":2,\"drawn\":{\"panes\":[{\"vertex_evals\":9,\"view\":\"Preview after\"},{\"vertex_evals\":9,\"view\":\"Preview before\"},{\"vertex_evals\":9,\"view\":\"Preview after\"},{\"vertex_evals\":9,\"view\":\"Own\"}],\"prefix\":5,\"preview_id\":7,\"revision\":2,\"sequence\":41},\"head_revision\":3}";
        Equal(PairReport.Read(report), new PairReport(3, 2, new PairDrawn(41, 2, 7, 5, 2, 1))); Equal(PairReport.Read("{\"adopted_revision\":2,\"drawn\":null,\"head_revision\":2}"), new PairReport(2, 2, null)); Equal(PairReport.Read("{}"), null);
    }

    private static void AdrP2TheSameWordTwice()
    {
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3); Equal(pair.Refusal, null);
        // The same turns again are another preview: the frames and the interval of the first are not its own.
        host.Frames = false; host.Hold(12); host.Step(); Equal(pair.Refusal, HostPreview.NotShown); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Sent.Count == 0, "the second is committed on the first one's picture");
        host.Frame(host.Flags); host.Step(); Equal((pair.Refusal, host.Remaining), (PreviewModel.JustChanged, 250)); Check(pair.Commit(AdrP2Key("Enter")) != null && host.Sent.Count == 0, "the second is committed in the interval");
        host.Frame(host.Flags); host.Step(); Equal(pair.Refusal, null); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Sent.Single().Args, "{\"preview\":2}");
    }

    // ----- 3. picks -----

    private static void AdrP2APickIsAPlaceOrAPiece()
    {
        var host = new AdrP2Host(); var pair = host.Pair; Equal((pair.Picks, pair.Picked(7, 812)), (PairPicks.State, (7, 812)));
        host.Hold(12); host.Step(2);
        for (int stop = 12; stop >= 0; stop--)
        {
            host.Dress();
            Equal((pair.At, pair.Picks, pair.Picked(7, 812)), (stop, stop == 0 ? PairPicks.Place : PairPicks.Piece, stop == 0 ? ((int?)null, (int?)812) : (7, null)), "a pick at " + stop);
            if (stop > 0) pair.Move("back", AdrP2Key("Left"));
        }
        // It goes by what the views show: held at "before" the flip shows the end, and a piece is seen there.
        pair.Flip(true); Equal(pair.Picks, PairPicks.Place, "a pick before the views have the other end"); host.Dress(); Equal(pair.Picks, PairPicks.Piece); pair.Flip(false); host.Dress(); Equal(pair.Picks, PairPicks.Place);
        // Off the lattice there is no place, and no piece is taken for one.
        Equal(pair.Picked(7, null), (null, null)); pair.Cancel(AdrP2Key("Esc")); host.Dress(); Equal(pair.Picks, PairPicks.State);
    }

    // ----- 4. Esc -----

    private static void AdrP2EscPutsBothViewsBack()
    {
        foreach (string at in new[] { "end", "before", "between", "waiting" })
        {
            var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3);
            if (at == "before") pair.Move("start", AdrP2Key("Home")); if (at is "between" or "waiting") pair.Move("5", AdrP2Key("Left")); host.Step(); if (at == "waiting") { host.Confirms = false; pair.Commit(AdrP2Key("Enter")); host.Step(); }
            PairStand row = host.At; int sent = host.Sent.Count;
            Equal(pair.Cancel(AdrP2Key("Esc")), null, at); host.Dress(); Check(host.Flags.Count == 2 && host.Flags.Values.All(flags => flags == 0), at + ": a view keeps the preview"); Equal((host.Sight.Mark, pair.Slider, pair.Waits), (PairMark.None, null, false), at);
            // One call to the host and none about the row.
            Equal((host.Cleared, host.Sent.Count, host.At), (1, sent, row), at); host.Confirms = true; host.Step(4); Equal((pair.Word, host.Made.Count), (null, 0), at); Equal(pair.Cancel(AdrP2Key("Esc")), RepairPreview.NoPreview);
        }
        // Where the host keeps it, it stands, with its mark.
        var kept = new AdrP2Host { Clears = false }; kept.Hold(12); kept.Step(2); Equal(kept.Pair.Cancel(AdrP2Key("Esc")), HostPreview.Unread); kept.Step(); Equal(kept.Sight, new PairSight(2, PairMark.Preview));
        // A word that is still worked out ends first, and what stands stays.
        var work = new AdrP2Host { Slow = 9 }; work.Hold(12); work.Step(3); work.Pair.Move("5", AdrP2Key("Left")); work.Pair.Commit(AdrP2Key("Enter")); work.Step();
        Equal(work.Pair.Cancel(AdrP2Key("Esc")), null); Equal((work.Sent[^1].Row, work.Sent[^1].Args, work.Cleared), ("operation.preview.cancel", "{\"preview\":2}", 0)); work.Step(12); Equal((work.Pair.Slider, work.Pair.Waits, work.Made.Count), (new PairSlider(5, 12, true, 12), false, 0));
        // One that the window cannot read can still be put away.
        var dark = new AdrP2Host(); for (int step = 0; step < PreviewPair.Tries; step++) dark.Pair.Follow(new PairNow(dark.At, HostPreview.Read(K2P4State(4)), new PairReport(2, 2, null), 0, AdrP2Pair), _ => null); Equal((dark.Pair.Refusal, dark.Sight.Flags), (HostPreview.Unread, 0u)); Equal(dark.Pair.Cancel(AdrP2Key("Esc")), null); Equal(dark.Cleared, 1);
    }

    // ----- 8. a scramble; a repair; the flip; the loose step -----

    private static void AdrP2AScrambleHasTwoEnds()
    {
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(1000, "scramble"); host.Step(3); Equal((pair.Slider, pair.Picture), (new PairSlider(1000, 1000, false, 1000), null)); Equal(pair.Refusal, null);
        foreach (string stop in new[] { "1", "500", "999" }) Equal(pair.Move(stop, UserEvent.Click("stop")), PreviewPair.TwoEndsOnly); Equal(pair.At, 1000);
        // A key for one turn goes to the other end, and the host is asked for no turn between.
        Equal(pair.Move("back", AdrP2Key("Left")), null); Equal((pair.At, host.Sight.Flags, pair.Picture), (0, 6u, null)); host.Step(); Equal(pair.Move("forward", AdrP2Key("Right")), null); Equal((pair.At, host.Sight.Flags), (1000, 2u));
        host.Step(3); Equal(pair.Button, "Commit"); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal((host.Sent.Single().Row, host.Made.Single().Length), ("operation.execute", 1000));
        // The hidden word of the menu, whose letters the host does not tell.
        HostWord hidden = HostWord.Read(K2P4Real("menu word", "result", ("effect.origin", K2P4Origin("scramble")), ("value.letters", null)), 1)!; Check(hidden.TwoEnds, "a hidden scramble can be stepped through"); Check(!HostWord.Read(K2P4Real("menu word", "result"), 1)!.TwoEnds, "a word has no stops");
    }

    private static void AdrP2ARepairIsWholeOnly()
    {
        var host = new AdrP2Host(true); var pair = host.Pair; host.Hold(12, "repair"); host.Step(3); Equal(pair.Refusal, null); pair.Move("5", AdrP2Key("Left"));
        Equal((pair.Button, pair.Refusal), ("Commit", RepairPreview.WholeRepair)); Equal(pair.Commit(AdrP2Key("Enter")), RepairPreview.WholeRepair); Equal(host.Sent.Count, 0); pair.Move("end", AdrP2Key("End")); host.Step(2); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Made.Single().Length, 12);
        // The repair that the window staged is taken by the pair as the host built it.
        var staged = new K2P4Preview(7); HostWord word = staged.Preview.Shown!; Equal((word.Facts.Id, word.Steps, word.Source, word.Row, word.Whole, word.Refusal), (7ul, 3, RepairPreview.Repairs, "jumble.word.commit", RepairPreview.WholeRepair, null)); Equal(word.Args, staged.Preview.CommitArgs());
        HostWord other = HostWord.Read(K2P4Result(9), 9)!; staged.Preview.Take(other); Check(ReferenceEquals(staged.Preview.Shown, other), "another word goes to the pair as something else"); staged.Preview.Leave(); Equal(staged.Preview.Shown, null);
        // The origins as the host names them.
        HostWord Cut(JsonNode origin) => HostWord.Read(K2P4Real("cut", "result", ("effect.origin", origin)), 3)!;
        Equal((Cut(K2P4Origin("part", "typed")).Cut, Cut(K2P4Origin("part", "typed")).Length, Cut(K2P4Origin("part", "repair")).Whole), ((3, 7), 7, RepairPreview.WholeRepair)); Equal((Cut(K2P4Origin("typed")).Cut, Cut(K2P4Origin("typed")).Length), (null, 2)); Equal(Cut(K2P4Origin("way", "macro")).Whole, null);
    }

    private static void AdrP2TheFlipAndTheSides()
    {
        var host = new AdrP2Host(); var pair = host.Pair; Equal(pair.Flip(true), PreviewFlips.NoPreview); ulong id = host.Hold(12); host.Step(3);
        Equal(pair.Flip(true), null); Equal((host.Sight, pair.At, pair.Slider!.Value.At), (new PairSight(6, PairMark.Preview), 12, 12), "the flip moves the slider"); Check(pair.Refusal!.Contains("flip is held", StringComparison.Ordinal), pair.Refusal); host.Step(2); pair.Flip(false); Equal(host.Sight.Flags, 2u);
        Check(pair.Refusal != null, "the picture from before the flip counts"); host.Step(3); Equal(pair.Refusal, null);
        pair.Move("start", AdrP2Key("Home")); pair.Flip(true); Equal((host.Sight.Flags, pair.Picture, pair.Refusal), (2u, (id, 12), RepairPreview.AtTheStart)); pair.Flip(false);
        // The rows of the sides put the slider to its ends. The third view is P10's.
        Equal(pair.Side("preview.side.after", AdrP2Key("a")), null); Equal(pair.At, 12); Equal(pair.Side("preview.side.before", AdrP2Key("b")), null); Equal(pair.At, 0); pair.Side("preview.side.next", AdrP2Key("n")); Equal(pair.At, 12);
        Equal(pair.Side("preview.side.both", AdrP2Key("t")), "The third view is not there yet"); Equal((pair.At, host.Sight.Flags), (12, 2u));
    }

    private static void AdrP2AShadowHasTheMarkAndNoSlider()
    {
        PairRow Shadow(ShadowState state, ulong? preview = null) => new(new StepShadow(2, 4, 3, 5, 0, preview), state, preview, false, state == ShadowState.Held ? "layer 2 is closed" : null);
        var host = new AdrP2Host { Row = Shadow(ShadowState.Waits) }; var pair = host.Pair; host.Step(); Equal((host.Sight, pair.Slider, pair.Picks, pair.Stands), (new PairSight(0, PairMark.Preview), null, PairPicks.Piece, true));
        // The row says whether its loose step can be made, and makes it itself.
        Equal(pair.Commit(AdrP2Key("Enter")), StepsModel.Early); Equal(host.Yes.Count, 0); host.Row = Shadow(ShadowState.Stands); host.Step(); Equal((pair.Refusal, pair.Button), (null, "Commit")); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal((host.Yes.Single(), host.Sent.Count), (null, 0), "a loose step is committed as if it were a preview");
        // Where a layer holds it back nothing is drawn, so there is no mark; a turn that was made is drawn on and is a preview no more.
        host.Row = Shadow(ShadowState.Held); host.Step(); Equal((host.Sight.Mark, pair.Picks, pair.Refusal), (PairMark.None, PairPicks.State, "layer 2 is closed")); host.Row = Shadow(ShadowState.None); host.Step(); Equal((host.Sight.Mark, pair.Stands), (PairMark.None, true));
        // With kept steps the shadow is a preview of the row. It has the mark and no slider.
        host.Row = Shadow(ShadowState.Stands, 1); host.Hold(4); host.Step(3); Equal((host.Sight, pair.Slider, pair.Refusal), (new PairSight(2, PairMark.Preview), null, null)); Equal(pair.Move("2", AdrP2Key("Left")), PreviewPair.LooseStep); Equal(pair.Flip(true), PreviewFlips.NoPreview);
        // Esc is for the loose step first, and the preview stays the row's.
        Equal(pair.Cancel(AdrP2Key("Esc")), null); Equal((host.Dropped, host.Cleared), (1, 0));
        host.Row = null; host.Step(); Equal((pair.Slider, pair.Refusal), (new PairSlider(4, 4, true, 4), null)); host.Gone(); host.Step(); Equal((host.Sight.Mark, pair.Stands), (PairMark.None, false));
    }

    // The row keeps the steps behind a beginning. Made by its number alone, the beginning would stay in the row and be made twice.
    private static void AdrP2TheRowMakesItsOwnBeginning()
    {
        foreach (int slow in new[] { 0, 3 })
            foreach (int first in new[] { 1, 5, 11 })
            {
                var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); int[] word = row.Fill(12);
                Equal((pair.Slider, pair.Refusal, row.Model.Row.Steps.Count), (new PairSlider(12, 12, true, 12), null, 12)); host.Slow = slow;
                pair.Move($"{first}", AdrP2Key("Left")); row.Frames(2); Equal(pair.Button, $"Commit {first}/12");
                Equal(pair.Commit(AdrP2Key("Enter")), null); Check(pair.Waits, "the press does not wait"); Equal(pair.Commit(AdrP2Key("Enter")), null); Equal(host.Made.Count, 0, "made before a view drew it"); row.Frames(2); Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames(8);
                Sequence(host.Made.Single(), word[..first]); Sequence(row.Kept, word[first..]); Equal((pair.Waits, pair.Why, host.Yes.Count), (false, null, 1));
                // What is left stands in the views by itself, as a whole, and is made as one.
                Equal((pair.Slider, pair.Button, pair.Refusal), (new PairSlider(12 - first, 12 - first, first < 11, 12 - first), "Commit", null)); Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames(8);
                Sequence(host.Made.SelectMany(made => made).ToArray(), word, "a turn is made twice or never"); Equal((row.Model.Row.IsEmpty, host.Sight), (true, new PairSight(0, PairMark.None)));
            }
    }

    private static void AdrP2TheRowWaitsForBothViews()
    {
        var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); int[] word = row.Fill(3); pair.Move("2", AdrP2Key("Left")); row.Frames(2); Equal(pair.Commit(AdrP2Key("Enter")), null); host.Frames = false;
        for (int i = 0; i < 6; i++) { row.Frames(); host.Frame(new Dictionary<string, uint> { ["Global"] = 2, ["Local"] = 0 }); }
        Check(host.Presented && host.Remaining == 0, "the host counts one view"); Equal((host.Made.Count, pair.Waits), (0, true), "made after one view"); host.Frames = true; row.Frames(6); Sequence(host.Made.Single(), word[..2]);
        // The same for a whole row that Enter makes without the pair.
        host.Frames = false; row.Frames(4); row = new AdrP2Row(); host = row.Host; row.Fill(2); host.Frames = false; host.Frame(new Dictionary<string, uint> { ["Global"] = 2, ["Local"] = 0 }); row.Frames(2); row.Model.Make(AdrP2Key("Enter")); row.Frames(2); Equal(host.Made.Count, 0, "the row is made after one view");
    }

    // A beginning that was let go does not stay in the views: the row would empty itself with it, so the whole row stands there again.
    private static void AdrP2ABeginningOfTheRowThatWasLetGo()
    {
        foreach (string how in new[] { "slider", "flip", "slider, Esc and Enter" })
        {
            var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); int[] word = row.Fill(12); pair.Move("5", AdrP2Key("Left")); row.Frames(2); host.Confirms = false; Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames(3);
            if (how != "flip") pair.Move("4", AdrP2Key("Left")); else { pair.Flip(true); pair.Flip(false); }
            Equal((pair.Waits, pair.Why, host.Dropped), (false, PreviewPair.LetGo, 1), how); host.Confirms = true; row.Frames(6);
            // The row shows itself whole again, and its button commits all of it and nothing before the press.
            Equal((pair.Slider, host.Sight, pair.Button, pair.Refusal), (new PairSlider(12, 12, true, 12), new PairSight(2, PairMark.Preview), "Commit", null), how); Equal((host.Made.Count, row.Kept.Length), (0, 12), how);
            if (how.EndsWith("Enter", StringComparison.Ordinal)) { Equal(pair.Cancel(AdrP2Key("Esc")), null); row.Frames(2); Equal((host.Sight.Mark, row.Kept.Length), (PairMark.None, 12)); row.Model.Make(AdrP2Key("Enter")); row.Frames(6); Equal((pair.Slider?.Steps, pair.Refusal), (12, null)); }
            Equal(pair.Commit(AdrP2Key("Enter")), null, how); row.Frames(6); Sequence(host.Made.Single(), word, how); Check(row.Model.Row.IsEmpty, "the row keeps what was made");
        }
        // The puzzle changed while it waited, and a word that is still worked out.
        var other = new AdrP2Row(); other.Fill(4); other.Host.Slow = 5; other.Host.Pair.Move("2", AdrP2Key("Left")); other.Frames(2); Equal(other.Host.Pair.Commit(AdrP2Key("Enter")), null); other.Host.Turned(); other.Take(AdrP2Host.Told("cut", ("row", "session.undo"))); other.Frames(12);
        Equal((other.Host.Made.Count, other.Kept.Length, other.Host.Pair.Waits), (0, 4, false)); Check(other.Host.Pair.Why != null, "nothing says why it was not made");
    }

    private static void AdrP2TheLooseStepIsMadeWithTheRow()
    {
        var row = new AdrP2Row(); var (host, pair) = (row.Host, row.Host.Pair); int[] word = row.Fill(3); Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6);
        Equal((host.Sight, pair.Slider, pair.Refusal), (new PairSight(2, PairMark.Preview), null, null)); Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames(8); Sequence(host.Made.Single(), word.Append(AdrP2Row.Number(3, 20)).ToArray()); Check(row.Model.Row.IsEmpty, "the row keeps what was made");
        // The settle time is not over: the loose step joins the row at once and the same picture stands on, so it does not look out of date.
        word = row.Fill(2); Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6); host.Remaining = 250; Equal(pair.Commit(AdrP2Key("Enter")), null); row.Frames();
        Equal((host.Made.Count, row.Kept.Length, host.Sight), (1, 3, new PairSight(2, PairMark.Preview))); row.Frames(8); Sequence(host.Made[1], word.Append(AdrP2Row.Number(3, 20)).ToArray()); Check(row.Model.Row.IsEmpty, "the row keeps what was made");
        // Esc puts the loose step away and leaves the row and its picture.
        row.Fill(2); Equal(row.Model.Put(StepTurns.Of(3, 20), AdrP2Key("t")), null); row.Frames(6); Equal(pair.Cancel(AdrP2Key("Esc")), null); row.Frames(6); Equal((row.Kept.Length, pair.Slider, pair.Refusal), (2, new PairSlider(2, 2, true, 2), null));
    }

    // ----- 6. what a view does not show -----

    private static void AdrP2EachViewSaysWhatItLeavesOut()
    {
        var host = new AdrP2Host { Views = new[] { new PairView("Global", 3094, Filtered: true), new PairView("Local", 1, true) } }; var pair = host.Pair; host.Step(); Check(pair.Hidden.All(view => view.Line == null), "it is said without a preview");
        host.Hold(12); host.Step(2); Sequence(pair.Hidden, new (string, string?)[] { ("Global", "3,094 moved pieces are not in this view"), ("Local", HiddenEffect.Line(1, true)) }); Check(pair.Hidden[1].Line!.StartsWith("1 moved piece is not in this view; ", StringComparison.Ordinal), "a crop has no number");
        // It is said at every stop, and in the corner picture as in the pair.
        foreach (string stop in new[] { "5", "start" }) { pair.Move(stop, AdrP2Key("x")); Equal(pair.Hidden[0].Line, "3,094 moved pieces are not in this view", stop); }
        host.Views = new[] { new PairView("Corner", 12, Filtered: true) }; host.Step(); Sequence(pair.Hidden, new (string, string?)[] { ("Corner", "12 moved pieces are not in this view") });
        host.Views = AdrP2Pair; host.Step(); Equal(pair.Hidden[0].Line, null, "a view that shows all of them says something");
    }

    private static void AdrP2OnlyTheSolverActs()
    {
        var host = new AdrP2Host(); var pair = host.Pair; host.Hold(12); host.Step(3);
        Equal((pair.Commit(null), pair.Move("5", null), pair.Cancel(null)), (RepairPreview.NeedsSolver, RepairPreview.NeedsSolver, RepairPreview.NeedsSolver)); Equal((host.Sent.Count, host.Cleared, pair.At, host.Ledger.Unasked.Count), (0, 0, 12, 3));
        // Steps of the window commit nothing, however long the preview stands.
        host.Step(50); Equal((host.Sent.Count, host.Made.Count), (0, 0)); pair.Move("5", AdrP2Key("Left")); host.Step(50); Equal(host.Sent.Count, 0);
    }

    // ----- 5. what blocks -----

    // As rust/c600-command/src/layer/locks.rs writes it (Judged::touched, Closed::fields): an orbit that is locked by itself has a name too.
    private const string AdrP2Touched = "[{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":5,\"pieces\":[7],\"more\":0},{\"layer\":{\"record\":\"lock/4\",\"version\":1},\"name\":\"Inner ring\",\"step\":null,\"pieces\":[7,9],\"more\":1200},{\"layer\":null,\"name\":\"O03\",\"orbit\":3,\"step\":2,\"pieces\":[],\"more\":0}]";
    private static string AdrP2With(string answer, string at, string name, string value) { JsonNode root = JsonNode.Parse(answer)!; (at.Length == 0 ? root : root[at]!)[name] = JsonNode.Parse(value); return root.ToJsonString(); }

    // A refused word as rust/c600-command/src/layer/preview.rs `blocked` writes it (preview_commit.rs, a_blocked_letter_answers_its_reason_and_draws_nothing).
    private const string AdrP2Blocked = "{\"effect\":null,\"preview\":null,\"stale\":false,\"type\":\"preview_refused\",\"value\":{\"blocked_by\":[40,177119],\"cap\":57,\"code\":\"KN2:input.word_blocked_prefix\",\"commit_args\":null,\"conflicts\":[],\"first_refused_prefix\":2,"
        + "\"message\":\"The word is refused at prefix 2: its last letter is blocked, 2 pieces cross cap 57's cut\",\"steps\":2}}";

    private static void AdrP2WhatHoldsAWordBack()
    {
        var now = new PairStand("o2", 2, 4); string clear = K2P4Real("cut", "result"), older = K2P4Real("against the protection", "result"), receipt = K2P4Real("work ended", "receipt", ("outcome", "refused"));
        HeldPiece Of(string answer) { var held = new HeldPiece(); held.Take(answer, now, now, 3, true); return held; }
        // Two layers and an orbit, each with its turn and its pieces, wherever the host puts the list.
        foreach (string answer in new[] { AdrP2With(clear, "effect", "touched", AdrP2Touched), AdrP2With(clear, "value", "touched", AdrP2Touched), AdrP2With(clear, "", "touched", AdrP2Touched), AdrP2With(receipt, "", "error", "{\"touched\":" + AdrP2Touched + "}") })
        {
            HeldPiece held = Of(answer); string seven = PlaceNames.Piece(7), nine = PlaceNames.Piece(9);
            Sequence(held.Reasons.Select(reason => reason.Line), new[] { $"The closed layer Cross: turn 5 would move {seven}", $"The closed layer Inner ring: the whole word would move {seven}, {nine} and 1,200 more pieces", "The locked orbit O03: turn 2 would move pieces of it" });
            Sequence(held.Reasons.Select(reason => (reason.Layer, reason.Orbit, reason.Turn, reason.More)), new (string?, int?, int?, long)[] { ("Cross", null, 5, 0), ("Inner ring", null, null, 1200), (null, 3, 2, 0) });
            Check(held.Holds(7) && held.Holds(9) && !held.Holds(8), "the views outline other pieces");
        }
        // A layer that the host cannot judge is closed all the same.
        HeldReason blind = Of(AdrP2With(receipt, "", "error", "{\"touched\":[{\"layer\":{\"record\":\"lock/1\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[],\"more\":0,\"unjudged\":\"its group is gone\"}]}")).Reasons.Single();
        Equal((blind.Line, blind.Layer, blind.Things.Count), ("The layer Cross is closed and cannot be judged: its group is gone. Open it first", "Cross", 0));
        // A cap that cannot turn. The host counts caps from 0, and the screen names them from C1.
        HeldPiece blocked = Of(AdrP2Blocked); HeldReason why = blocked.Reasons.Single(); Check(why.Line.Contains("cap C58's cut", StringComparison.Ordinal) && !why.Line.Contains("KN2", StringComparison.Ordinal), why.Line);
        Equal((why.Turn, why.Things[0].Name, why.Things.Count), (2, "C58", 3)); Check(blocked.HoldsCap(57) && !blocked.HoldsCap(58) && blocked.Holds(40) && blocked.Holds(177119), "the outline is another one");
        // The host's own answer for an orbit that is locked by itself: it has a name there, and no layer.
        HeldReason alone = Of(older).Reasons.Single(); Equal((alone.Layer, alone.Orbit, alone.Turn, alone.More, alone.Things.Count), (null, 3, null, 31L, 8));
        Equal(alone.Line, "The locked orbit O03: the whole word would move " + string.Join(", ", alone.Things.Select(piece => piece.Name)) + " and 31 more pieces");
        // The older form names the orbit alone, in a preview's answer, and not even that in a receipt.
        Equal(Of(AdrP2With(older, "effect", "touched", "[]")).Reasons.Single().Line, "The locked orbit O03: the whole word would move pieces of it");
        foreach (var (code, line) in new[] { ("KN2:protection.orbit_would_move", "It would move a locked orbit"), ("KN2:protection.piece_would_move", "It would move a piece of a locked orbit") }) Equal(Of(AdrP2With(receipt, "", "code", $"\"{code}\"")).Reasons.Single().Line, line);
        // Nothing holds it back, or the answer does not read: no reason is made up.
        foreach (string none in new[] { clear, K2P4Real("menu word", "result"), K2P4Real("cut", "receipt"), "{}", "[]", "no", AdrP2Blocked.Replace("\"cap\":57", "\"cap\":600"), AdrP2Blocked.Replace("177119", "177120"), AdrP2With(clear, "effect", "touched", "[{\"layer\":null,\"orbit\":35,\"pieces\":[]}]"), AdrP2With(clear, "effect", "touched", "[{\"layer\":{},\"pieces\":[7]}]") })
            Equal((Of(none).Reasons.Count, Of(none).Holds(7), Of(none).Holds(40)), (0, false, false), none[..Math.Min(80, none.Length)]);
    }

    private static void AdrP2AReasonGoesWithItsWord()
    {
        var now = new PairStand("o2", 2, 4); HeldPiece Held() { var held = new HeldPiece(); Check(held.Take(AdrP2Blocked, now, now, 3, true), "the refusal is not taken"); return held; }
        // It is of the state, the row and the preview that it was said beside.
        var same = Held(); same.Follow(now, 3); Equal(same.Reasons.Count, 1, "a step of the window takes it away");
        foreach (var (at, preview) in new[] { (now with { Revision = 3 }, 3ul), (now with { Edition = 5 }, 3ul), (now with { Opening = "o3" }, 3ul), (now, 4ul), (now, 0ul) }) { var held = Held(); int told = 0; held.Changed += () => told++; held.Follow(at, preview); Equal((held.Reasons.Count, held.Holds(40), told), (0, false, 1), $"{at}, preview {preview}"); }
        // A refusal of an older state is not taken, and another word's answer takes the older reason away.
        var late = new HeldPiece(); Check(!late.Take(AdrP2Blocked, now, now with { Revision = 3 }, 3, true) && late.Reasons.Count == 0, "an older refusal is taken for this state"); var free = Held(); Check(!free.Take(K2P4Real("cut", "result"), now, now, 3, true) && free.Reasons.Count == 0, "the reason of another word stays");
    }

    private static void AdrP2OnlyLookTurnsAView()
    {
        var now = new PairStand("o2", 2, 4); var held = new HeldPiece(); var looked = new List<HeldThing>(); held.Looked += looked.Add;
        held.Take(AdrP2Blocked, now, now, 3, true); held.Follow(now, 3); _ = held.Holds(40); Check(!held.Look(0, 0, null) && !held.Look(0, 3, AdrP2Key("Enter")) && !held.Look(1, 0, AdrP2Key("Enter")), "a look at nothing"); Equal(looked.Count, 0, "the view turns by itself");
        Check(held.Look(0, 0, UserEvent.Click("look")) && held.Look(0, 1, AdrP2Key("Enter")), "a look does nothing"); Sequence(looked, new[] { new HeldThing(HeldKind.Cap, 57), new HeldThing(HeldKind.Piece, 40) }); Equal(held.Reasons.Count, 1, "a look takes the reason away");
    }

    // ----- 7. what just moved -----

    private static byte[] AdrP2Mask(params int[] pieces) { var mask = new byte[CorePlaces.Pieces]; foreach (int piece in pieces) mask[piece] = 1; return mask; }
    private static CommandReceipt AdrP2Receipt(long sequence, params (string Path, object? Value)[] set) =>
        CommandReceipt.Read("{\"version\":1,\"receipts\":[" + K2P4Real("committed", "receipt", set.Prepend(("sequence", sequence)).ToArray()) + "]}").Single();

    private static void AdrP2WhatJustMoved()
    {
        JustMoved After(params (string, object?)[] first)
        {
            var moved = new JustMoved(); moved.Follow(AdrP2Receipt(4, ("outcome", "no_effect"), ("history.changed", "none"), ("history.how", null), ("history.steps", 0))); moved.Note("o2", 5, AdrP2Mask(7, 9, 177119)); moved.Note("o2", 2, new Letter(57, 3), AdrP2Mask(1, 2));
            moved.Follow(AdrP2Receipt(5, first)); return moved;
        }
        // The commit of a preview, and a turn by a key, which has its letter in the receipt and no preview.
        Sequence(After().Shown(false)!, new[] { 7, 9, 177119 }); JsonNode turn = JsonNode.Parse("[{\"cap\":57,\"item\":3}]")!; Sequence(After(("preview", null), ("letters", turn), ("row", "twist.apply")).Shown(false)!, new[] { 1, 2 });
        // It stays while nothing is done to the puzzle.
        foreach (var (name, set) in new (string, (string, object?)[])[]
        {
            ("a refusal", new (string, object?)[] { ("outcome", "refused"), ("history.changed", "none"), ("history.how", null), ("history.steps", 0), ("preview", null) }), ("a change of the row", new (string, object?)[] { ("history.changed", "desk"), ("preview", null) }),
            ("a lock", new (string, object?)[] { ("history.changed", "mechanical"), ("preview", null), ("row", "protection.orbit.set") }),
        })
        {
            var moved = After(); JsonNode still = JsonNode.Parse(K2P4Real("committed", "receipt", set.Prepend(("sequence", 6)).ToArray()))!; still["after"] = still["before"]!.DeepClone();
            moved.Follow(CommandReceipt.Read("{\"version\":1,\"receipts\":[" + still.ToJsonString() + "]}").Single()); Equal(moved.Count, 3, name + " ends it");
        }
        // The next act on the puzzle ends it, and so does a jump. A receipt that comes twice is no act.
        foreach (var (name, set) in new (string, (string, object?)[])[]
        {
            ("a step back", new (string, object?)[] { ("history.how", "undo"), ("preview", null), ("row", "session.undo") }), ("a step forward", new (string, object?)[] { ("history.how", "redo"), ("preview", null), ("row", "session.redo") }),
            ("a jump", new (string, object?)[] { ("history.steps", 9), ("history.how", "undo"), ("preview", null), ("row", "session.rollback") }), ("a saved place", new (string, object?)[] { ("preview", null), ("row", "session.checkpoint.restore") }),
            ("another branch", new (string, object?)[] { ("history.steps", 4), ("preview", null), ("row", "session.branch.select") }), ("another solve", new (string, object?)[] { ("opening", "o3") }), ("nobody knows", new (string, object?)[] { ("outcome", "unknown") }),
        })
        {
            var moved = After(); int told = 0; moved.Changed += () => told++; CommandReceipt act = AdrP2Receipt(6, set); moved.Follow(act); Equal((moved.Count, moved.Shown(false), told), (0, null, 1), name + " leaves it");
            moved.Follow(act); Equal(told, 1);
        }
        var twice = After(); twice.Follow(AdrP2Receipt(5, ("history.how", "undo"), ("preview", null))); Equal(twice.Count, 3, "a receipt that was read again ends it");
        // Receipts that the window never got: what they did is not known.
        var lost = After(); lost.Follow(AdrP2Receipt(8, ("outcome", "refused"), ("preview", null))); Equal(lost.Count, 0, "it stays over acts that nobody knows");
    }

    private static void AdrP2JustMovedIsOfItsOwnCommit()
    {
        // The beginning was committed and what the whole moves was noted; a turn at another state, of another cap, of another entry; a preview of another
        // solve under the same number: nothing is shown rather than what another one moves.
        JsonNode turn = JsonNode.Parse("[{\"cap\":57,\"item\":3}]")!; (string, object?)[] byKey = { ("preview", null), ("letters", turn) };
        foreach (var (name, note, set) in new (string, Action<JustMoved>, (string, object?)[])[]
        {
            ("nothing noted", _ => { }, Array.Empty<(string, object?)>()), ("the whole", moved => moved.Note("o2", 4, AdrP2Mask(7)), Array.Empty<(string, object?)>()), ("another solve", moved => moved.Note("o1", 5, AdrP2Mask(7)), Array.Empty<(string, object?)>()),
            ("an older state", moved => moved.Note("o2", 1, new Letter(57, 3), AdrP2Mask(7)), byKey), ("another cap", moved => moved.Note("o2", 2, new Letter(58, 3), AdrP2Mask(7)), byKey), ("another entry", moved => moved.Note("o2", 2, new Letter(57, 4), AdrP2Mask(7)), byKey),
            ("a preview for a turn", moved => moved.Note("o2", 5, AdrP2Mask(7)), byKey),
        })
        {
            var moved = new JustMoved(); moved.Note("o2", 9, AdrP2Mask(1)); moved.Follow(AdrP2Receipt(4, ("preview", 9))); Equal(moved.Count, 1); note(moved); moved.Follow(AdrP2Receipt(5, set)); Equal(moved.Count, 0, name);
        }
        // The next commit has its own.
        var next = new JustMoved(); next.Note("o2", 5, AdrP2Mask(7, 8)); next.Follow(AdrP2Receipt(4)); next.Note("o2", 6, AdrP2Mask(9)); Sequence(next.Shown(false)!, new[] { 7, 8 }, "a note is shown before its commit"); next.Follow(AdrP2Receipt(5, ("preview", 6))); Sequence(next.Shown(false)!, new[] { 9 });
        bool refused = false; try { next.Note("o2", 7, new byte[3]); } catch (ArgumentException) { refused = true; } Check(refused, "a mask of another puzzle is taken");
    }

    private static void AdrP2JustMovedIsNotDrawnOverAPreview()
    {
        var moved = new JustMoved(); moved.Note("o2", 5, AdrP2Mask(1, 6)); moved.Follow(AdrP2Receipt(4)); var host = new AdrP2Host(); var pair = host.Pair;
        StatusPatterns table = StatusPatterns.Parse(Read("data/design/status-patterns.json"), new TokenSet(Design, Themes()[0], Design.Densities[0], 1));
        int[] none = Array.Empty<int>(); byte[] Drawn() => table.Encode(8, new[] { none, none, none, new[] { 6 }, none }, new[] { none, none, none, none }, moved.Shown(pair.Stands));
        Equal((Drawn()[1], Drawn()[6]), (StatusPatterns.JustMoved, StatusPatterns.Preview));
        host.Hold(12); host.Step(2); Equal((Drawn()[1], Drawn()[6]), ((byte)0, StatusPatterns.Preview), "it is drawn over a preview"); pair.Move("start", AdrP2Key("Home")); Equal(Drawn()[1], (byte)0); pair.Cancel(AdrP2Key("Esc")); Equal(Drawn()[1], StatusPatterns.JustMoved, "a preview that was put away takes it along");
        host.Row = new(new StepShadow(2, 4, 3, 5, 0, null), ShadowState.Stands, null, false, null); host.Step(); Equal(Drawn()[1], (byte)0, "it is drawn over a loose step's shadow");
    }
}
