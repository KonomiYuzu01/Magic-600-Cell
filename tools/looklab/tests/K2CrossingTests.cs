using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// K2: into Jumble and out again, in the window. Each of the six "must never happen" lines has its own test here.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2CrossingTests() => new (string, Action)[]
    {
        (nameof(K2CrossingOffLatticeReachesHost), K2CrossingOffLatticeReachesHost),
        (nameof(K2CrossingRefusedExitChangesNothing), K2CrossingRefusedExitChangesNothing),
        (nameof(K2CrossingNoOtherModeDataStands), K2CrossingNoOtherModeDataStands),
        (nameof(K2CrossingNoDoubleCrossing), K2CrossingNoDoubleCrossing),
        (nameof(K2CrossingDraftAndScriptStay), K2CrossingDraftAndScriptStay),
        (nameof(K2CrossingStaleRevisionNeverAutoRetries), K2CrossingStaleRevisionNeverAutoRetries),
    };

    private sealed class K2CrossHost : ISessionHost
    {
        public string OpeningId = "o1", Mode = SolveCrossing.JumbleOff;
        public long State, Sequence;
        public int Cursor, Length;
        public int OffLattice;
        public string? RefuseCode, RefuseMessage;
        public bool AsyncRunning;
        public readonly List<(string Row, string Args)> Invoked = new();
        public readonly CommandRegistry Registry = K2KeysRegistry();
        public readonly SessionFeed Feed;
        public readonly SessionGate Gate;
        public readonly SolveCrossing Crossing = new();
        public readonly List<string> Notices = new();
        public Action? BeforeSend;
        private string? lastCommand;
        private readonly Queue<string> pendingReceipts = new();

        public K2CrossHost()
        {
            Feed = new SessionFeed(Registry, () => "10:00");
            Gate = new SessionGate(Registry, Feed, this);
            Feed.Received += receipt =>
            {
                Crossing.Take(receipt);
                if (SolveCrossing.LogLine(receipt) is { } line) Feed.Console.Log(line);
            };
            Feed.Closed += Crossing.Close;
            EmitOpening();
        }

        public bool Open => true;
        public string? Command => lastCommand;
        public void SettleKeys() { }
        public void Read()
        {
            while (pendingReceipts.Count > 0) Feed.Take(pendingReceipts.Dequeue());
        }
        public string? Recover() => null;
        public (bool Taken, bool Ended, string? Why) Cancel(SessionJob job) => (false, false, "none");

        public JsonObject RevisionObj(long? stateOverride = null, string? modeOverride = null) => new()
        {
            ["session"] = "solve",
            ["epoch"] = 1,
            ["identity"] = "full",
            ["mode"] = modeOverride ?? Mode,
            ["head"] = "e" + (stateOverride ?? State),
            ["state"] = stateOverride ?? State,
            ["workspace"] = 0,
            ["protection"] = 0,
            ["digest"] = "d" + (stateOverride ?? State) + (modeOverride ?? Mode),
        };

        private string ReceiptsJson(string source, string? row, string? args, string outcome, string? code, string? message,
            JsonObject beforeRev, JsonObject afterRev, int cursorBefore, int lengthBefore, string changed, string? how, ulong? job = null)
        {
            Sequence++;
            var undoHint = Cursor > 0 ? new JsonObject { ["order"] = Cursor, ["target"] = "t" + Cursor } : null;
            var redoHint = Cursor < Length ? new JsonObject { ["order"] = Cursor + 1, ["target"] = "t" + (Cursor + 1) } : null;
            var receipt = new JsonObject
            {
                ["version"] = 1,
                ["sequence"] = Sequence,
                ["source"] = source,
                ["ticket"] = null,
                ["opening"] = OpeningId,
                ["command"] = lastCommand,
                ["request"] = "req" + Sequence,
                ["row"] = row,
                ["args"] = args == null ? null : JsonNode.Parse(args),
                ["letters"] = new JsonArray(),
                ["outcome"] = outcome,
                ["code"] = code,
                ["message"] = message,
                ["before"] = beforeRev,
                ["after"] = afterRev,
                ["history"] = new JsonObject
                {
                    ["changed"] = changed,
                    ["how"] = how,
                    ["steps"] = changed == "none" ? 0 : 1,
                    ["mechanical"] = new JsonObject
                    {
                        ["before"] = new JsonObject { ["cursor"] = cursorBefore, ["length"] = lengthBefore },
                        ["after"] = new JsonObject { ["cursor"] = Cursor, ["length"] = Length },
                        ["undo"] = undoHint,
                        ["redo"] = redoHint,
                    },
                    ["workspace"] = new JsonObject
                    {
                        ["before"] = new JsonObject { ["cursor"] = 0, ["length"] = 0 },
                        ["after"] = new JsonObject { ["cursor"] = 0, ["length"] = 0 },
                        ["undo"] = null,
                        ["redo"] = null,
                    },
                },
                ["preview"] = null,
                ["job"] = job is { } j ? JsonValue.Create(j) : null,
                ["display"] = new JsonObject { ["state"] = "current", ["engine_revision"] = Sequence },
            };
            return new JsonObject { ["version"] = 1, ["receipts"] = new JsonArray(receipt) }.ToJsonString();
        }

        private void EmitOpening()
        {
            var rev = RevisionObj();
            Feed.Take(ReceiptsJson("session", null, null, "committed", null, null, rev.DeepClone().AsObject(), rev, 0, 0, "none", null));
        }

        public (bool Taken, ulong Job, string? Why) Invoke(string row, string args)
        {
            Invoked.Add((row, args));
            BeforeSend?.Invoke();
            lastCommand = "cmd-" + (Invoked.Count);
            if (AsyncRunning) return (true, 77, null);
            var before = RevisionObj();
            int cb = Cursor, lb = Length;
            using var doc = JsonDocument.Parse(args);
            long askedState = doc.RootElement.TryGetProperty("revision", out var rev) ? rev.GetProperty("state").GetInt64() : -1;
            string? code = RefuseCode, msg = RefuseMessage;
            if (code == null && askedState != State)
            {
                code = SolveCrossing.StaleCode;
                msg = "the state revision changed";
            }
            else if (code == null && row == SolveCrossing.OffRow && OffLattice > 0)
            {
                code = SolveCrossing.OffLatticeCode;
                msg = $"Jumble off: pieces off the lattice: {OffLattice}";
            }
            else if (code == null && row == SolveCrossing.OnRow && Mode == SolveCrossing.JumbleOn)
            {
                code = SolveCrossing.NeedsOffCode;
                msg = "Jumble is on already";
            }
            else if (code == null && row == SolveCrossing.OffRow && Mode == SolveCrossing.JumbleOff)
            {
                code = SolveCrossing.NeedsOnCode;
                msg = "Jumble is off already";
            }
            if (code != null)
            {
                pendingReceipts.Enqueue(ReceiptsJson("invoke", row, args, "refused", code, msg, before, RevisionObj(), cb, lb, "none", null));
                return (true, 0, null);
            }
            Mode = row == SolveCrossing.OnRow ? SolveCrossing.JumbleOn : SolveCrossing.JumbleOff;
            State++;
            Cursor++;
            Length = Cursor;
            pendingReceipts.Enqueue(ReceiptsJson("invoke", row, args, "committed", null, null, before, RevisionObj(), cb, lb, "mechanical", "step"));
            return (true, 0, null);
        }

        public (string? Notice, string? Log) RunPress(string row, string? argument = null, UserEvent? asked = null, bool waiting = false)
        {
            CrossingPress press = Crossing.Press(row, argument, waiting);
            if (press.Why is { } why)
            {
                Notices.Add(why);
                return (why, null);
            }
            SentCall sent = Gate.Send(press.Row!, press.Args!, asked ?? UserEvent.Key("Enter"));
            var result = Crossing.Sent(press.Row!, sent);
            if (result.Notice is { } notice) Notices.Add(notice);
            return result;
        }
    }

    // Never 1: A press of jumble.off with pieces off the lattice answered by the window alone, so that no refusal reaches the host's records.
    private static void K2CrossingOffLatticeReachesHost()
    {
        var host = new K2CrossHost();
        Check(SolveCrossing.Handles(SolveCrossing.OnRow) && SolveCrossing.Handles(SolveCrossing.OffRow), "SolveCrossing does not handle both rows");
        Equal(host.Crossing.Why(SolveCrossing.OnRow, null), null, "jumble.on should be available when Jumble is off");
        host.RunPress(SolveCrossing.OnRow);
        Equal(host.Mode, SolveCrossing.JumbleOn, "jumble.on did not enter Jumble");

        // Now 3 pieces are off the lattice: Unavailable/Why MUST still return null so the press reaches the host.
        host.OffLattice = 3;
        Equal(host.Crossing.Why(SolveCrossing.OffRow, null), null, "jumble.off was blocked locally for pieces off the lattice");
        int before = host.Invoked.Count;
        var (notice, _) = host.RunPress(SolveCrossing.OffRow);
        Equal(host.Invoked.Count, before + 1, "jumble.off refusal did not reach the host");
        Equal(host.Invoked[^1].Row, SolveCrossing.OffRow);
        Check(notice != null && notice.Contains("3 pieces are off the lattice", StringComparison.Ordinal), "unexpected off-lattice notice: " + notice);
        Check(host.Feed.Console.Console.Any(line => line.Contains(SolveCrossing.OffLatticeCode, StringComparison.Ordinal)), "engine refusal code missing from console log");

        // Singular 1 piece, nonzero nu, and displaced centre each have their own short sentence.
        host.OffLattice = 1;
        var (oneNotice, _) = host.RunPress(SolveCrossing.OffRow);
        Check(oneNotice != null && oneNotice.Contains("1 piece is off the lattice", StringComparison.Ordinal), "unexpected singular notice: " + oneNotice);

        host.OffLattice = 0;
        host.RefuseCode = SolveCrossing.NuNonzeroCode;
        host.RefuseMessage = "Jumble off: ν is not zero";
        var (nuNotice, _) = host.RunPress(SolveCrossing.OffRow);
        Check(nuNotice != null && nuNotice.Contains("nu is not zero", StringComparison.Ordinal), "unexpected nu notice: " + nuNotice);
        Check(host.Feed.Console.Console.Any(line => line.Contains(SolveCrossing.NuNonzeroCode, StringComparison.Ordinal)), "nu code missing from console log");

        host.RefuseCode = SolveCrossing.NotShownReachableCode;
        host.RefuseMessage = "Jumble off: centre pieces outside their own chambers: 2";
        var (centreNotice, _) = host.RunPress(SolveCrossing.OffRow);
        Check(centreNotice != null && centreNotice.Contains("2 centre pieces are outside their own chambers", StringComparison.Ordinal), "unexpected centre notice: " + centreNotice);
        Check(host.Feed.Console.Console.Any(line => line.Contains(SolveCrossing.NotShownReachableCode, StringComparison.Ordinal)), "not_shown_reachable code missing from console log");

        // Adapter exists and is registered in ShellAdapters.All without checking LatticeFlag.
        string adapters = Repo("renderer/shell/project/ShellAdapters.cs");
        Check(adapters.Contains("Crossing", StringComparison.Ordinal), "Crossing missing from ShellAdapters.cs");
        string crossing = Repo("renderer/shell/project/ShellAdapters.Crossing.cs");
        Check(!crossing.Contains("LatticeFlag", StringComparison.Ordinal) && !crossing.Contains("OffLattice", StringComparison.Ordinal), "CrossingAdapter must not gate on off-lattice locally");
    }

    // Never 2: A refused exit that changes the revision, the history or the layout, or that says "not in this build yet".
    private static void K2CrossingRefusedExitChangesNothing()
    {
        var host = new K2CrossHost();
        var history = new SolveHistory();
        host.Feed.Received += history.Take;
        host.RunPress(SolveCrossing.OnRow);
        host.OffLattice = 3;

        SolveMoment beforeMoment = host.Crossing.Present!;
        int beforeCursor = host.Cursor, beforeLength = host.Length;
        var frame = new FrameModel();
        string layoutBefore = frame.Store();
        var said = new List<string>();
        host.Feed.Said += (text, _) => said.Add(text);

        var (notice, _) = host.RunPress(SolveCrossing.OffRow);
        Equal(host.Crossing.Present, beforeMoment, "refused exit changed revision moment");
        Equal((host.Cursor, host.Length), (beforeCursor, beforeLength), "refused exit changed history");
        Equal(frame.Store(), layoutBefore, "refused exit changed layout");
        Check(notice != null && !notice.Contains(RowWords.NotBuilt, StringComparison.OrdinalIgnoreCase), "refused exit said not in this build yet: " + notice);
        Check(said.All(line => !line.Contains(RowWords.NotBuilt, StringComparison.OrdinalIgnoreCase)), "feed said not in this build yet");
        Check(host.Crossing.Why(SolveCrossing.OffRow, null) != RowWords.NotBuilt, "Unavailable said not in this build yet");
    }

    // Never 3: A number, a mark or a list of the other mode still shown after a crossing or after its undo (heights, N, contact classes; orbit counts, Target, buffers, Wanted).
    private static void K2CrossingNoOtherModeDataStands()
    {
        // Standard-mode panels: SolveRail, SolveOrbit, SolveStrip, SolveDraft, SolveFilter must clear on jumble_on and restore on jumble_off.
        K2StripHost stripHost = K2StripOpen();
        Equal(stripHost.Strip.Marks().Count, 4, "strip should mark Target, A, B, Wanted in jumble_off");
        Check(stripHost.Strip.Cells().Any(c => c.Slot == "target" && c.Value == "431"), "strip should show Target in jumble_off");

        // Cross to jumble_on inside the same opening!
        stripHost.Change(() => stripHost.Mode = SolveCrossing.JumbleOn);
        stripHost.Frames();
        Equal(stripHost.Strip.Note, SolveRail.JumbleOff, "strip did not stand down in jumble_on");
        Equal(stripHost.Strip.Marks().Count, 0, "strip still shows Target/buffer/Wanted marks in jumble_on");
        Check(stripHost.Strip.Cells().All(c => c.Value == SolveRail.NotKnown && c.Detail == "" && c.State == "unset"),
            "strip still shows Target/buffers/Wanted numbers in jumble_on: " + string.Join(", ", stripHost.Strip.Cells().Select(c => $"{c.Slot}={c.Value}")));
        Equal(stripHost.Strip.Problems().Count, 0, "strip still shows tuple problems in jumble_on");

        // Undo crossing (back to jumble_off): Target, buffers, Wanted and marks return!
        stripHost.Change(() => stripHost.Mode = SolveCrossing.JumbleOff);
        stripHost.Frames();
        Equal(stripHost.Strip.Note, null, "strip did not recover after exit/undo");
        Equal(stripHost.Strip.Marks().Count, 4, "strip marks did not return after exit/undo");
        Check(stripHost.Strip.Cells().Any(c => c.Slot == "target" && c.Value == "431"), "Target did not return after exit/undo");

        // Rail and Orbit page clear orbit counts / unfinished lines on jumble_on and restore on jumble_off.
        K2RailHost railHost = K2RailOpen();
        Check(railHost.Rail.Cells(false).Any(c => c.Level != null), "rail should show counts in jumble_off");
        railHost.Mode = SolveCrossing.JumbleOn; railHost.Change(); railHost.Rail.Step(true, false);
        Check(railHost.Rail.Cells(false).All(c => c.Level == null && !c.Working && c.Lock == OrbitLock.None), "rail kept orbit counts/locks in jumble_on");
        Equal(railHost.Rail.Note, SolveRail.JumbleOff);
        railHost.Mode = SolveCrossing.JumbleOff; railHost.Change(); K2RailFrames(railHost);
        Check(railHost.Rail.Cells(false).Any(c => c.Level != null), "rail did not restore orbit counts after exit");

        K2OrbitHost orbitHost = K2OrbitOpen();
        Check(orbitHost.Page.Lines is { Count: > 0 }, "orbit page should list unfinished positions in jumble_off");
        orbitHost.Mode = SolveCrossing.JumbleOn; orbitHost.Turn(); orbitHost.Frames();
        Equal((orbitHost.Page.Lines, orbitHost.Page.Left, orbitHost.Page.Chosen, orbitHost.Page.Count), ((IReadOnlyList<OrbitLine>?)null, (int?)null, (OrbitPlace?)null, SolveRail.JumbleOff));
        orbitHost.Mode = SolveCrossing.JumbleOff; orbitHost.Turn(); orbitHost.Frames();
        Check(orbitHost.Page.Lines is { Count: > 0 }, "orbit page did not restore after exit");

        // Jumble-mode data (LiveReads heights, N, contact classes; EntrySlot contact classes) clears on jumble_off / undo of jumble_on.
        var reads = new LiveReads();
        Check(reads.Show("digest-j1", 5) == false, "starts unknown");
        var settings = new ChromeSettings();
        var slot = new EntrySlot(settings);
        slot.Follow(new JumbleState(true, false, null, 5, JumbleSessionKind.Solving), docks: false);
        Equal(JumbleTint.Mode(settings), TintMode.ContactClass, "contact classes should arm on jumble_on");
        slot.Follow(JumbleState.Off(6), docks: false);
        Equal(JumbleTint.Mode(settings), TintMode.None, "contact classes still armed after jumble_off");
        Equal(JumbleChrome.ModeCell(JumbleState.Off(6)), null, "mode cell still shown in jumble_off");

        // Live ShellFilter disables controls and hides retained filter text when Jumble is on; ShellCards follows Feed.Changed and ShellChrome drops preview slice on puzzle switch.
        string filterUi = Repo("renderer/shell/project/D02/ShellFilter.cs");
        Check(filterUi.Contains("now.Jumble ? SolveRail.JumbleOff", StringComparison.Ordinal), "ShellFilter must stand down when now.Jumble is true");
        string shellCards = Repo("renderer/shell/project/D02/ShellCards.cs");
        Check(shellCards.Contains("ShellJumble.Feed.Changed", StringComparison.Ordinal) && shellCards.Contains("LiveJumble.NoNumbers", StringComparison.Ordinal), "ShellCards must refresh on Feed.Changed and clear cap card when Jumble is off");
        string shellChrome = Repo("renderer/shell/project/ShellChrome.cs");
        Check(shellChrome.Contains("ShellSlice.Forget();", StringComparison.Ordinal) && shellChrome.Contains("ShellRaw.Forget();", StringComparison.Ordinal),
            "ShellChrome must drop preview slice and Jumble raw view on puzzle switch");
    }

    // Never 4: Two crossings from one press, a held key or a double Enter.
    private static void K2CrossingNoDoubleCrossing()
    {
        // Re-entrant / in-flight double press sends at most once.
        var host = new K2CrossHost();
        int reentrantBlocked = 0;
        host.BeforeSend = () =>
        {
            host.BeforeSend = null;
            var second = host.Crossing.Press(SolveCrossing.OnRow, null);
            Check(second.Row == null && second.Why == SolveCrossing.Busy, "re-entrant press was not blocked: " + second);
            reentrantBlocked++;
        };
        host.RunPress(SolveCrossing.OnRow);
        Equal((host.Invoked.Count, reentrantBlocked), (1, 1), "re-entrant press sent two crossings");

        // Double Enter right after the first Enter committed: second Enter sees mode is already on and sends nothing.
        var (secondNotice, _) = host.RunPress(SolveCrossing.OnRow);
        Equal(host.Invoked.Count, 1, "double Enter sent a second crossing");
        Equal(secondNotice, SolveCrossing.AlreadyOn);

        // Async in-flight crossing: second press before receipt is refused locally, never sent twice.
        var asyncHost = new K2CrossHost { AsyncRunning = true };
        asyncHost.RunPress(SolveCrossing.OnRow);
        Equal(asyncHost.Invoked.Count, 1);
        Equal(asyncHost.Crossing.Why(SolveCrossing.OnRow, null), SolveCrossing.Busy, "in-flight crossing did not block second press");
        asyncHost.RunPress(SolveCrossing.OnRow);
        Equal(asyncHost.Invoked.Count, 1, "second press during in-flight crossing reached host");

        // Key repeat (held key): KeyOwners keeps repeats on the window and ChromeFrame ignores Echo == true.
        var owners = new KeyOwners();
        Check(owners.Window(74, pressed: true, echo: false, () => true), "initial press owned by window");
        Check(owners.Window(74, pressed: true, echo: true, () => false), "key repeat must stay on window");
        Check(owners.Window(74, pressed: false, echo: false, () => false), "release ends ownership");
        Check(Read("app/Chrome/Ui/ChromeFrame.cs").Contains("InputEventKey { Pressed: true, Echo: false }", StringComparison.Ordinal), "ChromeFrame must ignore Echo");

        // Waiting key batch: Why refuses locally while another commit is on its way.
        var waitHost = new K2CrossHost();
        Equal(waitHost.Crossing.Why(SolveCrossing.OnRow, null, waiting: true), SolveCrossing.Busy);
    }

    // Never 5: A draft or a script that is gone after on, off or undo without a question.
    private static void K2CrossingDraftAndScriptStay()
    {
        // Draft phases and unentered typed words survive jumble.on -> jumble.off -> undo(jumble.off) -> redo(jumble.off) inside one opening.
        var draftHost = new K2DraftHost();
        draftHost.Writes("Core", K2DraftHost.Turns(1, -2, 3));
        draftHost.Settle();
        draftHost.Line.Type("Prepare", "+4, -5");
        Equal(draftHost.Line.Unentered.Count, 1, "unentered typed word should be tracked");

        // Cross to jumble_on: draft stands down cleanly without losing typed words or asking a discard question.
        draftHost.Mode = SolveCrossing.JumbleOn;
        draftHost.Turn();
        draftHost.Settle();
        Equal(draftHost.View.Off, SolveDraft.JumbleOff);
        Equal(draftHost.Line.Unentered.Count, 1, "unentered typed word lost on jumble.on");
        Equal(draftHost.Line.Field("Prepare").Text, "+4, -5", "Prepare typed text lost on jumble.on");

        // Cross back to jumble_off: both host Core draft and unentered Prepare text stand again.
        draftHost.Mode = SolveCrossing.JumbleOff;
        draftHost.Turn();
        draftHost.Settle();
        Equal(draftHost.View.Off, null);
        Check(draftHost.View.Phases.Single(p => p.Name == "Core").Counts.Contains("3 turns", StringComparison.Ordinal), "Core draft lost after jumble.off");
        Equal(draftHost.Line.Field("Prepare").Text, "+4, -5", "Prepare typed text lost after jumble.off");

        // Undo jumble.off -> jumble_on, then redo -> jumble_off: still intact.
        draftHost.Mode = SolveCrossing.JumbleOn; draftHost.Turn(); draftHost.Settle();
        draftHost.Mode = SolveCrossing.JumbleOff; draftHost.Turn(); draftHost.Settle();
        Check(draftHost.View.Phases.Single(p => p.Name == "Core").Counts.Contains("3 turns", StringComparison.Ordinal), "Core draft lost after undo/redo");
        Equal(draftHost.Line.Field("Prepare").Text, "+4, -5", "Prepare typed text lost after undo/redo");

        // An open script in DocumentSet stays untouched across in-opening receipts (crossing never calls Switched / Forget).
        var store = new MemoryDocumentStore();
        var docs = new DocumentSet(store, new SampleDocumentCompiler("model", Array.Empty<SolvingState>()));
        Document script = docs.New(DocumentKind.Script);
        docs.Edit(script.Id, "export fn keep() { return 1; }");
        Check(script.Dirty && script.Text.Contains("keep", StringComparison.Ordinal), "script should hold unsaved edit");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Crossing.cs");
        Check(!adapter.Contains("Switched", StringComparison.Ordinal) && !adapter.Contains("Forget", StringComparison.Ordinal), "crossing must never switch session or forget editor");
    }

    // Never 6: A crossing sent with an old revision that is then repeated by itself.
    private static void K2CrossingStaleRevisionNeverAutoRetries()
    {
        var host = new K2CrossHost();
        // Host state advances out from under the window's stale Present revision.
        host.State = 5;
        var (notice, _) = host.RunPress(SolveCrossing.OnRow);
        Equal(host.Invoked.Count, 1, "stale crossing retried by itself");
        Equal(host.Mode, SolveCrossing.JumbleOff, "stale crossing should not have changed mode");
        Check(notice != null && notice.Contains("changed meanwhile", StringComparison.Ordinal), "unexpected stale notice: " + notice);
        Check(host.Feed.Console.Console.Any(line => line.Contains(SolveCrossing.StaleCode, StringComparison.Ordinal)), "stale code missing from console log");

        // Without a UserEvent (program by itself), SessionGate refuses commit rows.
        CrossingPress press = host.Crossing.Press(SolveCrossing.OnRow, null);
        Check(press.Row == SolveCrossing.OnRow && press.Args != null, "press should build args");
        SentCall unasked = host.Gate.Send(press.Row!, press.Args!, asked: null);
        Equal(unasked.State, SentState.NotSent, "crossing sent without solver action");
        Equal(unasked.Why, SessionGate.SolverOnly);
        host.Crossing.Sent(press.Row!, unasked);
        Equal(host.Invoked.Count, 1, "unasked crossing reached host");
    }
}
