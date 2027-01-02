using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell.D02
{
    /// <summary>The program's preview (ADR-D01.10, revision 7): the staged repair, or any word that the host previewed. It stands in the two views and has no
    /// pane of its own. <see cref="PreviewPair"/> has the rules: what the views draw, the slider, and what a commit makes. This class brings it the host's
    /// answers once a step, sends what it asks for by the one way to the session, puts the mark on both borders, and has the two parts of the window for it
    /// (<see cref="PreviewParts"/>). <see cref="RepairPreview"/> stays the record of what the shown word moves, which the drawing of states, the filters and
    /// the signs read.</summary>
    internal sealed class ShellPreview : IPairCalls, ICommitHost
    {
        internal const string CommitRow = CommitHand.OldRow, CancelRow = "operation.preview.cancel", OpenRow = "view.preview.open",
            EndRow = "view.forecast.select";
        private const string SidePrefix = "preview.side.";
        private const string NotRead = "The session holds a preview whose effect could not be read, so it is not shown and cannot be committed; Esc drops it.";
        private static readonly (string Text, string Colour) NotReadMark = ("Preview not readable", "severity.error");
        private static ShellPreview? active;

        private readonly ChromeFrame frame;
        private readonly HostLibrary library;
        private readonly IntPtr host;
        private readonly RepairPreview preview;
        private readonly PreviewPair pair;
        private readonly PreviewParts parts;
        private readonly HeldPiece held = new();
        private readonly JustMoved justMoved = new();
        private long? locks;
        private int? turnedCap;
        private (string Opening, ulong Revision, int Cap, int Item) noted;
        private readonly Action<string, ulong> committed;
        // K2 P4-02: the one way to the session, or null before it stands.
        private readonly Func<string, string, UserEvent?, SentCall?> send;
        // The opening of the solve that is open, and the revision that the views draw.
        private readonly Func<ulong> opening, revision;
        // K2 P4-05: whether a key is on its way or no session is open: the host's answer would wait for the key.
        private readonly Func<bool> waits;
        private readonly Action receipts;
        private readonly Func<SolveMoment?> stands;
        private readonly Func<PairSeats> seats;
        // What the host said last. While a key is on its way it is not asked, and this stands.
        private HostPreview? told;
        private PairReport? report;
        private ulong confirmed;
        // The word of the preview that was read at this step: the pair and the record both ask for it.
        private (ulong Id, HostWord? Word) read;
        // The revision whose first frame the committed preview's picture waits for.
        private ulong? closing;
        // The host has nothing to drop: the preview is gone there already, or the solve of it is.
        private bool leaves;
        private PairView global = new("Global"), local = new("Local", Part: true);
        private readonly List<Control> marks = new();
        private readonly MarkedViews marked = new();
        private string[] digests = Array.Empty<string>();
        private int shownId;
        // What the host was told to draw last: of which preview, how many turns, and how much of the next.
        private (ulong Id, int Prefix, float Phase) sent;
        private byte[]? moved, cycle;
        private IReadOnlyList<int>? cycleOf;
        private byte[]? uncheckedPrefix;
        private CommitResult? lastCommit;
        private sealed record CommitResult(int Letters, string Expected, string Actual, string? Error);
        // D02-01: whether the session's palette offers the word commit, read at each build.
        private bool wordCommit;

        private PreviewModel Model => preview.Model;
        /// <summary>What the shown word is and what became of it, for what reads the record and not the pair.</summary>
        internal PreviewModel Stage => Model;
        internal static PreviewModel? Record => active?.Model;
        internal bool Pending => Model.Pending != null || pair.Holds;
        internal ulong? WholePreview(ulong shownRevision) => UnitSignals.WholePreview(
            Model.Done, Model.Working is not null, Model.Pending?.Status, preview.Facts?.Id ?? 0,
            preview.Facts?.Refusal is not null, (ulong)(Model.Pending?.Head ?? -1), shownRevision,
            sent.Id == Id ? sent.Prefix : pair.Word?.Steps ?? 0, Model.Pending?.Moves.Count ?? 0, sent.Id == Id ? sent.Phase : 0, Model.WholeCommit?.Invoke());
        /// <summary>Whether the preview's keys are read: a preview stands, also one that cannot be shown, or the host works a word out.</summary>
        internal bool Holds => Pending || Model.Working != null;
        // The number of the preview that waits for the solver, or null: the host says it, since a key may have made one that no frame has
        // shown yet. One that is committed is lost by nothing, though its picture still stands.
        internal ulong? Held => (HostNow() ?? told)?.Id is { } id && !(pair.Committed && id == Id) ? id : null;
        internal StopsHand Slider => parts.Slider;
        internal string Keys { set => parts.Hand.Keys = value; }
        /// <summary>Whether both views have a preview now, so that what it moves is drawn in their own inks.</summary>
        internal static bool InViews => active is { } current && current.pair.Sight is { Mark: not PairMark.None, Flags: not PairFlags.State };
        /// <summary>The views have the puzzle as it stands, and not a preview, so that a turn alone is drawn over it.</summary>
        internal static bool StateInViews => active is not { } current || current.pair.Sight.Flags == PairFlags.State;
        /// <summary>The views show the pieces where the preview has them, and not where the state does.</summary>
        internal static bool AfterInViews => active is { } current && current.pair.Sight.Flags == PairFlags.After;
        /// <summary>What the preview moves: all of it, or the one cycle that the solver marked in the list.</summary>
        internal static byte[]? MovingAt(ulong revision) =>
            active is { } current && !current.pair.Aside && current.Model.Pending is { Status: PreviewStatus.Ready } pending &&
            (ulong)pending.Head == revision ? current.cycle ?? current.moved : null;
        // Those pieces by number, or none where they are more than one question about their places holds.
        internal static int[] FewMovingAt(ulong revision)
        {
            var mask = MovingAt(revision);
            if (!ReferenceEquals(mask, few.Of)) few = (mask, mask != null && mask.Count(one => one != 0) <= PiecePlaces.Most ? [.. Enumerable.Range(0, mask.Length).Where(piece => mask[piece] != 0)] : []);
            return few.Pieces;
        }
        private static (byte[]? Of, int[] Pieces) few = (null, []);
        internal static StatusPatterns.PreviewFeed StatusAt(ulong revision) =>
            active is not { } current || current.Model.Pending is { } done && current.Model.Done && (ulong)done.Head != revision ? default
                : StatusPatterns.RepairFeed(current.Model.Pending, (long)revision, current.moved, current.uncheckedPrefix, current.pair.Sight.Mark == PairMark.OutOfDate);
        // What is bright in both views while the preview stands in them, also one that is out of date: what it moves, or the one cycle that the list marks.
        private static byte[]? BrightAt(ShellPreview current, ulong revision) =>
            current.pair.Aside || current.Model.Done || current.Model.Pending is not { } pending || (ulong)pending.Head != revision ? null : current.cycle ?? current.moved;
        /// <summary>How a view shows its pieces once the rest is dimmed for the preview that stands in it (<see cref="PairDim"/>).</summary>
        /// <remarks>The core's ID pass has no answer for a dimmed sticker (styledIdPs, ADR-D01.46), so beside a preview no press could take a cap that it does not
        /// move, and no word could be made by mouse alone. Until the core tells this dimming from the solver's own, the rest is not dimmed.</remarks>
        internal static (InactiveMode Mode, bool[]? Outside) Over((InactiveMode Mode, bool[]? Outside) view, ulong revision) =>
            active is { } current ? PairDim.Over(view, current.pair.Sight, BrightAt(current, revision), current.held, PicksDimmed) : view;
        /// <summary>Whether a press takes a sticker that is dimmed for a preview.</summary>
        private static readonly bool PicksDimmed = false;
        /// <summary>What just moved in the picture of this revision, or null. next: it is the picture that comes, and no view has it yet.</summary>
        internal static int[]? SettledAt(ulong revision, bool next) => active is { } current ? current.justMoved.Shown(next ? current.pair.StandsNext : current.pair.Stands, revision) : null;
        internal static Rgb? PreviewColour => active is { Pending: true } current ? current.frame.Tokens.Colour("state.preview") : null;
        private static double Now() => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        // ----- what the other packages take -----

        /// <summary>The two parts of this window's frame, or null where no preview can stand (<see cref="ShellParts"/>).</summary>
        internal static PreviewParts? PartsOf(ChromeFrame frame) => active is { } current && current.frame == frame ? current.parts : null;
        internal static PreviewPair? Pair => active?.pair;
        internal static ShellPreview? Here => active;
        /// <summary>The goal that the steps have, with the solver's words for when it is reached. Empty until the goals' package sets it.</summary>
        internal static Func<OpenGoal?>? Goal { get; set; }
        /// <summary>The host's preview as the row of steps reads it: shown once both views have shown it.</summary>
        internal static HostPreview? Judged(HostPreview? seen) => active is { } current ? current.pair.Judged(seen) : seen;
        /// <summary>What just moved, for the drawing of states.</summary>
        internal static JustMoved? Moved => active?.justMoved;
        /// <summary>What holds a word or a turn back. The line and the outlines of it read this.</summary>
        internal static HeldPiece? Back => active?.held;
        /// <summary>Where the solve stands for a word that is asked for now: the host's own revision, which a commit of this very step has changed.</summary>
        internal static PairStand? Stand => active is { } current ? current.At with { Revision = current.Head() ?? current.At.Revision } : null;
        /// <summary>A frame was on the screen.</summary>
        internal void Seen(ulong sequence) => confirmed = Math.Max(confirmed, sequence);
        /// <summary>One receipt, in its turn: before the row of steps takes it, which then reads what the pair says.</summary>
        internal static void Took(CommandReceipt receipt)
        {
            if (active is not { } current) return;
            current.pair.Take(receipt);
            current.justMoved.Follow(receipt);
            // Another lock: what was said of the closed ones may be true no more.
            if (receipt.Moment?.Protection is { } locks) { if (current.locks != null && current.locks != locks) current.held.Forget(); current.locks = locks; }
            if (current.held.Take(receipt, current.At, current.Id)) current.turnedCap = null;
        }
        /// <summary>The result of a refused word's own job. Its receipt has the sentence alone; here is every piece that crosses the cut, and every layer.</summary>
        internal static void WordHeld(string answer)
        {
            if (active is { } current && current.held.TakeTurn(answer, null, current.At, current.Id)) current.turnedCap = null;
        }
        /// <summary>The receipt that came before the frame stood, as the one that opens a solve.</summary>
        internal static void Opened(CommandReceipt receipt) => active?.justMoved.Follow(receipt);
        /// <summary>The loose step has no picture: the host's answer says why (m6h_turn_held). turn: what the window calls the step.</summary>
        internal static void TurnHeld(string answer, string turn, int cap)
        {
            if (active is not { } current) return;
            current.turnedCap = cap;
            if (!current.held.TakeTurn(answer, turn, current.At, current.Id)) current.turnedCap = null;
        }
        /// <summary>The cap of the turn that was held back last, for where a key's line stands.</summary>
        internal static int? TurnedCap => active?.turnedCap;
        /// <summary>Where a piece stands in the picture that the views have now, by its place in the puzzle: where the preview puts it at its end, else where it stands.
        /// Between two stops of a word the host does not say where, and then whole is false.</summary>
        internal static (int? Place, bool Whole)? Standing(int piece) => active is { pair: { Sight.Flags: PairFlags.After, Slider: var at } } current && ((ICommitHost)current).Goes(current.Id, piece) is { } goes
            ? at is { } slider && slider.At != slider.Steps ? (goes.From, false) : (goes.To ?? goes.From, true) : null;
        /// <summary>What the loose step moves that is drawn now, so that its commit can show it. It is noted once for each step.</summary>
        internal static void TurnDrawn(int cap, int item, ulong revision, byte[] moving)
        {
            if (active is not { } current || current.stands()?.Opening is not { } opening || current.noted == (opening, revision, cap, item)) return;
            current.noted = (opening, revision, cap, item);
            current.justMoved.Note(opening, revision, new Letter(cap, item), moving);
        }

        internal ShellPreview(ChromeFrame frame, JumbleHost jumble, string keys, HostLibrary library, IntPtr host,
            Func<ulong> revision, Action<string, ulong> committed, Action<string, string?, UserEvent> run,
            Func<string, string, UserEvent?, SentCall?> send, Func<ulong> opening, Func<bool> waits, Action receipts, Func<SolveMoment?> stands, Func<PairSeats> seats)
        {
            this.frame = frame; this.library = library; this.host = host; this.seats = seats; this.stands = stands; this.receipts = receipts;
            this.committed = committed; this.send = send; this.opening = opening; this.revision = revision; this.waits = waits;
            // ADR-D03 B3 (C1, minor 2; R6 N-1): previews, twist checks and tool jobs take one release sequence.
            var model = new PreviewModel { Head = () => (int)revision(), Releases = jumble.Releases };
            pair = new PreviewPair(this, jumble.Ledger);
            // D02-06: the preview checks the marks the palette's protection row sets and the status drawing draws.
            // D02-01: a whole repair commits through the word commit only; without it Commit is off with its reason.
            preview = new RepairPreview(jumble.Stage, jumble.Ledger, model, Now, Build,
                protectedPieces: () => ShellStatus.ProtectedPieces, wordCommit: () => wordCommit ? null : WordCommit.Missing);
            preview.Left += jumble.LeaveRepair;
            model.Truth = () => pair.Waits ? null : pair.Refusal;
            parts = new PreviewParts(frame, pair, this, run);
            parts.Hand.Keys = keys;
            parts.Hand.List.Setting = () => D03.RowsA.Look is { } look && GodotObject.IsInstanceValid(look) ? look.Look.CheckList : CheckListOpens.Long;
            parts.Hand.Changed += Marked;
            model.Changed += Changed;
            pair.Changed += Followed;
            held.Changed += ShellStyle.Invalidate; held.Changed += ShellStatus.Touch;
            justMoved.Changed += ShellStatus.Touch;
            frame.Rebuilt += Dress;
            frame.Recoloured += Recoloured;
            PartStyles.Changed += Dress;
            var contexts = frame.Contexts;
            frame.Contexts = () => Holds ? new[] { "preview" }.Concat(contexts?.Invoke() ?? Array.Empty<string>()).ToArray()
                : contexts?.Invoke() ?? Array.Empty<string>();
            active = this;
            Shell.PairWish = () => active?.pair.Wish ?? PairFlags.State;
            frame.TreeExiting += () =>
            {
                PartStyles.Changed -= Dress;
                if (active == this) (active, Shell.PairWish) = (null, null);
            };
        }
        private void Recoloured() { Dress(); ShellStyle.Invalidate(); }

        internal static IReadOnlyList<string> AddRows(CommandRegistry registry, string folder)
        {
            var draft = new CommandRegistry();
            draft.AddRows(File.ReadAllText(Path.Combine(folder, "command-rows-draft.json")));
            var ids = draft.Order.Where(id => id.StartsWith(SidePrefix, StringComparison.Ordinal)).ToArray();
            foreach (string id in ids) registry.Add(draft.Commands[id]);
            return ids;
        }

        internal static bool Handles(string command) => command is CommitRow or OpenRow or EndRow || PreviewParts.Handles(command);

        // The row that cut a beginning for the old pane can be typed, and a typed line never commits: the press on Commit makes what the slider shows.
        private const string ByPress = "Commit makes the turns that the slider shows";
        /// <summary>Whether the row names the beginning at which the slider stands (its other forms are not the preview's).</summary>
        internal static bool Cuts(string command, string? argument) => command == PreviewWords.BuildRow && PreviewWords.FirstOf(argument) != null;

        /// <summary>Whether this row is about what stands in the views, or about a loose step there. With neither, the commit row is the row of steps'.</summary>
        internal static bool Takes(string command, string? argument) => active is { } current && command switch
        {
            CommitHand.CommitRow => current.pair.Holds || current.pair.Now.Row is { State: not ShadowState.None } || ShellAdapters.Steps.Model is null,
            CommitHand.MenuRow => current.pair.Holds,
            _ => Handles(command) || Cuts(command, argument),
        };

        // The row of steps works out its picture, and the press is for the whole of it: the row keeps the press until both views have that picture.
        private bool IsRows => !pair.Waits && pair.Refusal != null && (pair.Slider is not { } at || at.At == at.Steps)
            && ShellAdapters.Steps.Model is { Busy: true, HasLoose: false, Row.IsEmpty: false };

        internal string? Unavailable(string command, string? argument = null) => command switch
        {
            _ when Presses.Commits(command) => IsRows ? null : pair.Unread ? NotRead : parts.Reason(CommitHand.CommitRow, null),
            PreviewWords.BuildRow => ByPress,
            // Staged letters that the host refused stand in the window alone.
            CancelRow => !pair.Holds && Model.Pending != null ? null : parts.Reason(command, argument),
            OpenRow => pair.Slider != null ? null : RepairPreview.NoPreview,
            EndRow => EffectRows.End(argument, pair.Slider, Bracket()).Why,
            _ => parts.Reason(command, argument),
        };

        internal void Execute(string command, string? argument, UserEvent? asked)
        {
            string? why = command switch
            {
                // What the slider shows is committed once both views have shown it.
                _ when Presses.Commits(command) => IsRows && asked != null ? ShellAdapters.Steps.Make(asked, null) : parts.Run(CommitHand.CommitRow, null, asked),
                PreviewWords.BuildRow => ByPress,
                CancelRow => Cancel(asked),
                OpenRow => Open(),
                EndRow => EffectRows.End(argument, pair.Slider, Bracket()) is { Stop: { } stop } ? pair.At == stop ? null : parts.Run(StopsHand.ScrubRow, stop.ToString(CultureInfo.InvariantCulture), asked) : EffectRows.NoBracket,
                _ => parts.Run(command, argument, asked),
            };
            if (why != null) Refuse(command, why);
        }

        private (int, int)? Bracket() => ShellAdapters.Steps.Model is { } row && pair.Slider is { } slider && Id != 0 && pair.Now.Row?.Preview == Id ? EffectRows.Bracket(row.Row, slider.Steps) : null;

        private string? Open()
        {
            string part = parts.Commit.HasSlider ? Parts.Commit : Parts.Stops;
            frame.ShowPart(part);
            if (part == Parts.Stops && parts.Stops.IsVisibleInTree()) parts.Stops.GrabFocus();
            return null;
        }

        private string? Cancel(UserEvent? asked)
        {
            WordAtWork? work = Model.Working;
            // Staged letters that have just come back are not taken away by the press that took the word before them.
            if (work == null && preview.Unseen() is { } unseen) return unseen;
            // Staged letters that the host refused stand in the window alone.
            if (!pair.Holds && work == null && Model.Pending != null) { if (asked == null) return RepairPreview.NeedsSolver; preview.Close(); return null; }
            if (parts.Run(CancelRow, null, asked) is { } why) return why;
            if (work is { } word) frame.Say(HostPreview.Ended(word.Letters));
            return null;
        }

        private RepairPreviewFacts Build(IReadOnlyList<Letter> letters)
        {
            lastCommit = null;
            beforeDigest = "";
            digests = Array.Empty<string>();
            wordCommit = library.Palette(host) == HostLibrary.Ok && WordCommit.Offered(library.Answer(host));
            // K2 P7: the repair list at this cap takes seconds to most of a minute, so nothing here asks for it: the word stands in the
            // history as a typed one unless the solver had the session list the cap.
            int code = library.BuildPreview(host, letters);
            if (code != HostLibrary.Ok)
            {
                // The staged word takes the place of the older preview also where the host refuses it.
                string why = library.LastError(host);
                Clear();
                pair.Told(RowWords.Plain(why) ?? HostPreview.Unread);
                return new(0, "", Array.Empty<int>(), Array.Empty<OrbitEffect>(), "Protection follows the preview check.", 0, why);
            }
            using var answer = JsonDocument.Parse(library.Answer(host));
            var root = answer.RootElement;
            beforeDigest = root.GetProperty("before").GetString()!;
            var steps = root.GetProperty("steps").EnumerateArray().ToArray();
            digests = steps.Select(step => step.GetProperty("digest").GetString()!).ToArray();
            var effects = root.GetProperty("orbits").EnumerateArray().Select(orbit =>
            {
                int id = orbit.GetProperty("orbit").GetInt32();
                var name = id < 0 ? "Centres" : $"Orbit {id}";
                return new OrbitEffect(name, orbit.GetProperty("moved").GetInt32(), orbit.GetProperty("total").GetInt32())
                    { Net = orbit.GetProperty("net").GetInt32() };
            }).ToArray();
            string protection = root.GetProperty("protection").GetString()!;
            if (steps.Any(step => !step.GetProperty("sweep").GetBoolean())) protection += " · A sweep waits for the J03 plane.";
            ulong previewId = root.GetProperty("id").GetUInt64();
            string after = root.GetProperty("after").GetString()!;
            int[] stepMoved = steps.Select(step => step.GetProperty("moved").GetInt32()).ToArray();
            int total = root.GetProperty("moved").GetInt32();
            string layerRevision = root.TryGetProperty("layer_revision", out var layer) ? layer.GetRawText() : "null";
            int[] orbits = root.TryGetProperty("protected_orbits", out var held)
                ? held.EnumerateArray().Select(orbit => orbit.GetInt32()).ToArray() : Array.Empty<int>();
            // D02-01: each step's menu row letter, which the word commit names as the menu twist row would.
            string[]? menuLetters = steps.All(step => step.TryGetProperty("letter", out var bound) && bound.ValueKind == JsonValueKind.Object)
                ? steps.Select(step => step.GetProperty("letter").GetRawText()).ToArray() : null;
            // D02-06: the moved set the protection check reads, from the host's preview.
            var mask = new byte[ShellStyle.PieceCount];
            byte[]? movedMask = library.PreviewMoved(host, previewId, mask) == HostLibrary.Ok ? mask : null;
            return new(previewId, after, stepMoved, effects, protection, total, MovedMask: movedMask, LayerRevision: layerRevision,
                ProtectedOrbits: orbits, MenuLetters: menuLetters);
        }

        // ----- what the pair calls -----

        private ulong Id => pair.Word?.Facts.Id ?? 0;
        /// <summary>The opening, the revision and the edition of the row of steps that stand now.</summary>
        private PairStand At => new(opening().ToString(CultureInfo.InvariantCulture), report?.Head ?? 0, ShellAdapters.Steps.Model?.Row.Edition ?? 0);

        uint IPairCalls.Flags => seats().Flags;
        string? IPairCalls.Make(UserEvent asked, int? first) => ShellAdapters.Steps.Make(asked, first);
        bool IPairCalls.Drop() => ShellAdapters.Steps.Model?.Drop() ?? false;
        bool IPairCalls.Clear()
        {
            if (!Clear()) return false;
            // The record follows. Staged letters behind another word's preview have their own again, as a new one.
            leaves = true;
            try { preview.Close(); }
            finally { leaves = false; }
            return true;
        }
        SentCall? IPairCalls.Send(string row, string args, UserEvent asked) => Make(row, args, () => send(row, args, asked));

        /// <summary>The one call that commits a word, whoever asks for it: every turn or none, as one engine revision and one undo step (D02-01). The host's
        /// digest afterwards is the one that the preview named, or the window says so. Any other call just goes.</summary>
        internal static SentCall? Make(string row, string args, Func<SentCall?> go) => active is { pair.Word: { } word } current && (row, args) == (word.Row, word.Args) ? current.Make(word, go) : go();
        private SentCall? Make(HostWord word, Func<SentCall?> go)
        {
            if (word.Row == WordCommit.Row && !wordCommit) return new SentCall(SentState.NotSent, Why: WordCommit.Missing);
            string before = HeadDigest();
            SentCall? sent = go();
            string? error = WordCommit.Refused(sent);
            // A long word is committed beside the frame, and the host's own answer ends its preview then (Take).
            if (error == WordCommit.Runs) return sent;
            if (error == null)
            {
                // The host defers the word's one revision for adoption as it does a twist's, and LF1's slice and status sends cover its first frame.
                ulong now = Head() ?? (report?.Head ?? 0) + 1;
                committed(Model.Pending is { } shown ? string.Join(" ", shown.Moves) : "", now);
                ShellStyle.Committed(now);
                closing = now;
            }
            string actual = HeadDigest(), expected = word.Facts.AfterDigest;
            string? differs = error == null && expected.Length > 0 && actual != expected ? "The committed digest differs from the preview." : null;
            lastCommit = new(error == null ? word.Steps : 0, expected, actual, error ?? differs);
            if ((error ?? differs) is { } wrong)
            {
                ChromeErrors.Log.Add($"Preview #{word.Facts.Id}: {wrong}");
                if (differs != null) frame.Say(differs, true);
                if (error != null && actual == before) Model.MarkStale(error);
            }
            // The views keep the end of the word until a frame draws the new state (Follow), so the picture does not jump back.
            if (error == null) Model.MarkDone();
            return sent;
        }

        // K2 P4-05: the host's answer now. It is asked only while no key is on its way, or after the keys have ended.
        private HostPreview? HostNow() => library.PreviewState(host) == HostLibrary.Ok ? HostPreview.Read(library.Answer(host)) : null;

        // The host's clear drops its preview and a word that it still works out.
        private bool Clear()
        {
            var word = Model.Working;
            if (library.ClearPreview(host) != HostLibrary.Ok) return false;
            if (word is { } ended) frame.Say(HostPreview.EndedToo(ended.Letters));
            return true;
        }

        // The word of a preview: the staged letters' own, or the host's answer for its number. None where it does not read or its pieces are not told.
        private HostWord? Result(ulong id)
        {
            if (preview.Shown is { } own && own.Facts.Id == id) return own;
            if (read.Id == id) return read.Word;
            HostWord? word = ((ICommitHost)this).Result(id) is { } answer ? HostWord.Read(answer, id) : null;
            if (word != null && library.PreviewMoved(host, id, new byte[ShellStyle.PieceCount]) != HostLibrary.Ok) word = null;
            read = (id, word);
            return word;
        }

        // ----- what the part `commit` reads -----

        string? ICommitHost.Result(ulong id) => library.PreviewResult(host, id) == HostLibrary.Ok ? library.Answer(host) : null;
        CommitLook? ICommitHost.Look(ulong id) => library.PreviewLook(host, id, ShellAdapters.Piece.Picked?.Piece ?? -1) == HostLibrary.Ok ? CommitLook.Read(library.Answer(host), id) : null;
        object? ICommitHost.LookOf => (ShellAdapters.Piece.Picked?.Piece, stands());
        IReadOnlyList<int> ICommitHost.Moved(ulong id, int orbit) => id == Id && moved is { } mask && (ShellAdapters.Piece as PieceAdapter)?.Places is { } places
            ? places.PiecesIn(orbit).Where(piece => mask[piece] != 0).ToArray() : Array.Empty<int>();
        (int? From, int? To)? ICommitHost.Goes(ulong id, int piece) => library.PreviewLook(host, id, piece) == HostLibrary.Ok ? EffectRows.Goes(library.Answer(host), id, piece) : null;
        SolveAnswer<T> ISolveReader.Read<T>(SolveRequest<T> request, SolveMoment present) => ShellAdapters.Draft.Read(request, present);

        /// <summary>The policy, for the solver's yes. The keys on their way come first. Where one of them changed the solve, its locks or its puzzle, the yes was for
        /// another question. The yes of the row is the press in the part, which is the only way here (<see cref="UserEvent.Confirms"/>).</summary>
        string? ICommitHost.Policy(string args, UserEvent asked)
        {
            SolveMoment? was = stands();
            if (ShellAdapters.Draft.Prepare() is { } why) return why;
            SolveMoment? now = stands();
            if (now?.Opening != was?.Opening) return SessionRows.OtherSession;
            if (now?.Protection != was?.Protection || now?.Mode != was?.Mode) return CommitCheck.Moved;
            SentCall? sent = send(CommitHand.PolicyRow, args, asked with { Confirms = true });
            return sent is null ? SessionRows.NoSession : RowWords.Plain(SolveHistory.NotRun(sent));
        }

        // The record follows the host's pending preview once the views draw the state that it was built on.
        private void Take(HostPreview now)
        {
            bool show;
            leaves = now.Id is null;
            try { show = preview.Follow(now); }
            finally { leaves = false; }
            if (Model.Done && closing is null) closing = Head() ?? revision() + 1;
            if (!show || now.Id is not { } id || pair.Unread || Head() != revision() || Result(id) is not { } word) return;
            lastCommit = null; closing = null;
            digests = Array.Empty<string>();
            wordCommit = library.Palette(host) == HostLibrary.Ok && WordCommit.Offered(library.Answer(host));
            beforeDigest = HeadDigest();
            preview.Take(word, ShellAdapters.Draft.Steps(word));
        }

        /// <summary>Another solve is open: the preview and the word at work go with theirs, and this one is told nothing.</summary>
        internal void Forget()
        {
            leaves = true;
            try { preview.Forget(); }
            finally { leaves = false; }
            (told, report, closing, read, sent) = (null, null, null, default, default);
            pair.Follow(new PairNow(new PairStand("", 0, 0), null, null, 0, Array.Empty<PairView>()), _ => null);
            held.Forget(); locks = null;
            parts.Step(null);
            Dress();
        }

        // Why a press about the preview did nothing: in the frame's line. The part has it from the pair (PreviewPair.Why).
        private void Refuse(string row, string why) => frame.Say(row switch
        {
            CommitRow or CommitHand.CommitRow or CommitHand.MenuRow or PreviewWords.BuildRow => "Not committed: " + why,
            CancelRow => "Not dropped: " + why,
            _ when StopsHand.Handles(row) || row == EndRow => "Not moved: " + why,
            _ => why,
        }, true);

        internal void Refused(string row, string why)
        {
            if (Presses.OfPreview(row) || row is StopsHand.ScrubRow or PreviewWords.BuildRow) pair.Told(why);
        }

        // ----- a step of the window -----

        /// <summary>Before the openings are asked for, so that the flags of this step are of what stands now. The receipts come directly before the host's
        /// preview: one that ends between the two would bring a beginning whose number nobody knows yet.</summary>
        internal void Tick()
        {
            bool keys = waits();
            if (!keys)
            {
                receipts();
                read = default;
                told = HostNow() ?? told;
                if (told is { } now) Take(now);
                report = library.PreviewReport(host) == HostLibrary.Ok ? PairReport.Read(library.Answer(host)) : report;
            }
            PairSeats seat = seats();
            PairView[] views = seat.Panes < 0 ? [] : seat.Local ? [global, local] : [global];
            held.Follow(At, Id);
            pair.Follow(new PairNow(At, told, report, confirmed, views) { Keys = keys, Panes = Math.Max(0, seat.Panes), Row = ShellAdapters.Steps.PairRow }, Result);
            parts.Hand.Goal = Goal;
            parts.Step(stands());
            if (!keys) Draw();
            // The window takes every mark off a view at each new state, and it makes the views anew.
            if (marked.Anew(frame.Global, frame.Local, pair.Sight.Mark) || marks.Exists(mark => !GodotObject.IsInstanceValid(mark) || mark.IsQueuedForDeletion())) Dress();
        }

        // The turn that the views are to have. Nothing moves here by itself: between two stops the hand is (PreviewPair.Phase).
        private void Draw()
        {
            if (pair.Picture is not { } picture || pair.Slider is not { } slider) return;
            // A preview that the host has just made stands at its end.
            if (sent.Id != picture.Id) (sent, uncheckedPrefix) = ((picture.Id, slider.Steps, 0), null);
            var draw = (picture.Id, picture.Step, pair.Phase);
            if (draw == sent) return;
            if (picture.Step != sent.Prefix)
            {
                uncheckedPrefix = null;
                if (picture.Step > 0 && picture.Step < slider.Steps)
                {
                    var mask = new byte[ShellStyle.PieceCount];
                    if (library.PreviewPrefixMoved(host, picture.Id, picture.Step, mask) == HostLibrary.Ok) uncheckedPrefix = mask;
                }
                ShellStatus.Touch();
            }
            if (library.ScrubPreview(host, picture.Id, picture.Step, pair.Phase) == HostLibrary.Ok) sent = draw;
            else Model.MarkStale(RowWords.Plain(library.LastError(host)) ?? HostPreview.OutOfDate);
        }

        /// <summary>A frame was drawn. The record of a committed preview goes once the new state's own picture is there.</summary>
        internal void Follow()
        {
            if (closing is { } awaited && revision() >= awaited)
            {
                closing = null;
                // The host has dropped its picture itself; a clear would end a word that it works out by now.
                leaves = true;
                try { preview.Close(); }
                finally { leaves = false; }
            }
            Model.Follow();
        }

        // The pair says something else now: the record, the colours and the marks follow it.
        private (ulong Id, PairSight Sight, bool Unread, string? Global, string? Local) followed;
        private void Followed()
        {
            if (preview.Facts?.Id == Id && Id != 0)
            {
                Model.SetSide(pair.At == 0 ? PreviewSide.Before : PreviewSide.After);
                Model.SetScrub(pair.At);
            }
            if (followed.Id != Id && Id != 0 && ((ICommitHost)this).Result(Id) is { } answer && held.Take(answer, At, At, Id, pair.OfRow)) turnedCap = null;
            var hidden = pair.Hidden;
            var now = (Id, pair.Sight, pair.Unread, hidden.FirstOrDefault(view => view.View == "Global").Line, hidden.FirstOrDefault(view => view.View == "Local").Line);
            if (now == followed) return;
            followed = now;
            ShellStatus.Touch(); ShellStyle.Invalidate(); Dress();
        }

        // The list marks one cycle: it alone is bright then.
        private void Marked()
        {
            if (ReferenceEquals(cycleOf, parts.Hand.Marked)) return;
            cycleOf = parts.Hand.Marked; cycle = null;
            if (cycleOf is { } pieces) { cycle = new byte[ShellStyle.PieceCount]; foreach (int piece in pieces) cycle[piece] = 1; }
            SetMoved();
        }

        private void Changed()
        {
            var pending = Model.Pending;
            if (pending == null)
            {
                // A word at work changes the model too, and with no preview there is nothing to drop.
                if (shownId == 0) return;
                (shownId, closing, moved, uncheckedPrefix) = (0, null, null, null);
                if (!leaves && !Clear()) Refuse(CancelRow, RowWords.Plain(library.LastError(host)) ?? HostPreview.Unread);
            }
            else if (shownId != pending.Id) (shownId, closing, moved, uncheckedPrefix) = (pending.Id, null, null, null);
            else if (pending.Status == PreviewStatus.Ready && moved != null) return;
            SetMoved();
        }

        /// <summary>How many of the host's moved pieces each view hides, whatever hides them, counted from what the views are sent at each send.</summary>
        internal static void Counted((InactiveMode Mode, bool[]? Outside) global, (InactiveMode Mode, bool[]? Outside) local)
        {
            if (active is not { } current) return;
            byte[]? moving = current.Model is { Done: false, Pending: not null } ? current.moved : null;
            (current.global, current.local) = (PairView.Sent("Global", global, moving, ShellStatus.Conflict, false), PairView.Sent("Local", local, moving, ShellStatus.Conflict, true));
        }

        private void SetMoved()
        {
            if (moved == null && Model.Pending is { Status: PreviewStatus.Ready } && preview.Facts is { } facts)
            {
                var mask = new byte[ShellStyle.PieceCount];
                if (library.PreviewMoved(host, facts.Id, mask) == HostLibrary.Ok)
                {
                    moved = mask;
                    // The receipts name the solve's own opening, and the number that the window has for it is another one.
                    if (stands()?.Opening is { } opening) justMoved.Note(opening, facts.Id, mask);
                }
            }
            ShellJumble.Host?.Filter?.RefreshFields();
            ShellTint.RefreshFocus();
            ShellStyle.Invalidate();
        }

        // ADR-D01.10: the mark of a preview stands on the border of both views for as long as one is in them, in a line and in a word.
        private void Dress()
        {
            foreach (var mark in marks)
                if (GodotObject.IsInstanceValid(mark)) { ChromeWidgets.Detach(mark); mark.QueueFree(); }
            marks.Clear();
            frame.States.Say(Special.Unread, StateBand.Unread(pair.Unread, NotReadMark.Text, NotRead, NotReadMark.Colour), () => frame.RunRow(CancelRow));
            PairMark said = pair.Sight.Mark;
            marked.Marked(frame.Global, frame.Local, said);
            if (said == PairMark.None || !PartStyles.Stands) return;
            var hidden = pair.Hidden;
            foreach (var (view, part, name) in new[] { (frame.Global, Parts.Global, "Global"), (frame.Local, Parts.Local, "Local") })
            {
                if (view == null || !GodotObject.IsInstanceValid(view)) continue;
                bool old = said == PairMark.OutOfDate; Color ink = ChromeBody.Engine(PartStyles.Now.Ink(part, old ? "state.stale" : "mark.preview"));
                var word = SessionWidgets.Chip(old ? "Preview out of date" : "Preview", ink, old ? HostPreview.OutOfDate : "This view shows a preview and not the puzzle as it stands");
                // Over the picture: a view of a floor plan is its opening and nothing else, and has no foot for words.
                word.Name = "PreviewMark"; word.MouseFilter = Control.MouseFilterEnum.Pass; view.Marks.AddChild(word); marks.Add(word);
                Border(view, part, ink, old);
                if (hidden.FirstOrDefault(one => one.View == name).Line is not { } missing) continue;
                var note = SessionWidgets.Chip(missing, ChromeBody.Engine(PartStyles.Now.Ink(part, "severity.warning")), missing);
                note.Name = "PreviewHidden"; note.MouseFilter = Control.MouseFilterEnum.Pass; NumberKeeper.Wrap(note, frame.Tokens.Px("dock.width") / 2f);
                view.Marks.AddChild(note); marks.Add(note);
            }
        }

        // The line follows the outline that the style gives the view. An old preview has a broken one.
        private void Border(ViewFrame view, string part, Color ink, bool broken)
        {
            var edge = new Control { Name = "PreviewBorder", MouseFilter = Control.MouseFilterEnum.Ignore };
            view.Slot.AddChild(edge); edge.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
            edge.Draw += () =>
            {
                float wide = PartStyles.Now.Of(part).Gap; var size = new PartSize((int)edge.Size.X, (int)edge.Size.Y); var middle = edge.Size / 2;
                if (size.IsNone) return;
                // Half of the line would lie outside the view.
                Vector2[] corners = PartStyles.Now.Form(part).Outline(size).Corners.Select(at => middle + (new Vector2(at.X, at.Y) - middle) * new Vector2(1 - wide / size.Width, 1 - wide / size.Height)).ToArray();
                for (int i = 0; i < corners.Length; i++)
                {
                    Vector2 from = corners[i], to = corners[(i + 1) % corners.Length];
                    if (broken) edge.DrawDashedLine(from, to, ink, wide, wide * 4); else edge.DrawLine(from, to, ink, wide);
                }
            };
            marks.Add(edge);
        }

        private string HeadDigest() => ReadAnswer(library.StateDigest, root => root.GetProperty("digest").GetString()!) ?? "";

        // The engine revision the host handed out last (the preview report's head_revision), or null.
        private ulong? Head() =>
            ulong.TryParse(ReadAnswer(library.PreviewReport, root => root.GetProperty("head_revision").GetRawText()),
                NumberStyles.None, CultureInfo.InvariantCulture, out ulong head) ? head : null;

        private T? ReadAnswer<T>(Func<IntPtr, int> call, Func<JsonElement, T> read) where T : class
        {
            if (call(host) != HostLibrary.Ok) return null;
            using var answer = JsonDocument.Parse(library.Answer(host));
            return read(answer.RootElement);
        }

        private string beforeDigest = "";

        internal static void Dump(Utf8JsonWriter json)
        {
            if (active is not { } current) return;
            json.WriteStartObject("preview");
            var pending = current.Model.Pending;
            CommitFace face = current.parts.Hand.Face;
            // What both views have: whether their panes draw the preview, with which flags, and the mark on their borders.
            json.WriteBoolean("pane", current.pair.Sight.Flags != Magic600.Chrome.PairFlags.State);
            json.WriteNumber("flags", current.pair.Sight.Flags);
            json.WriteString("mark", current.pair.Sight.Mark.ToString());
            json.WriteString("side", current.pair.At == 0 && current.pair.Slider != null ? "Before" : "After");
            json.WriteNumber("scrub", current.pair.At);
            // D02-01: whether the session's palette offered the word commit at the last build.
            json.WriteBoolean("word_commit", current.wordCommit);
            if (pending != null)
            {
                // D02-06: the protection line and the marked pieces the repair would move.
                json.WriteString("protection", pending.Protection);
                json.WriteNumber("conflicts", current.preview.Conflicts().Count);
                json.WriteNumber("id", pending.Id);
                json.WriteString("status", pending.Status.ToString().ToLowerInvariant());
                json.WriteString("reason", current.Model.CommitRefusal(Now()));
                // ADR-D01.9/.66: the settle interval and what the part shows of it.
                json.WriteBoolean("settling", PreviewWords.Settles(current.pair.Refusal));
                json.WriteStartObject("bar");
                json.WriteString("status", current.pair.Said.Text);
                json.WriteBoolean("lamp", face.Lamp);
                json.WriteBoolean("commit", face.On);
                json.WriteString("commit_tip", face.Tip);
                json.WriteEndObject();
                json.WriteBoolean("whole_only", pending.WholeOnly);
                json.WriteNumber("letters", pending.Moves.Count);
                if (current.preview.Facts is { } facts)
                {
                    json.WriteNumber("host_id", facts.Id);
                    json.WriteString("after", facts.AfterDigest);
                    json.WriteNumber("moved", facts.Moved);
                    json.WriteStartArray("prefix_digests");
                    foreach (string digest in current.digests) json.WriteStringValue(digest);
                    json.WriteEndArray();
                    json.WriteStartArray("step_moved");
                    foreach (int moved in facts.MovedPerStep) json.WriteNumberValue(moved);
                    json.WriteEndArray();
                }
            }
            if (current.lastCommit is { } commit)
            {
                json.WriteStartObject("commit");
                json.WriteNumber("letters", commit.Letters);
                json.WriteString("expected", commit.Expected);
                json.WriteString("actual", commit.Actual);
                json.WriteString("error", commit.Error);
                json.WriteEndObject();
            }
            current.ReadAnswer(current.library.PreviewReport, root => { json.WritePropertyName("host"); root.WriteTo(json); return ""; });
            current.ReadAnswer(current.library.StateDigest, root => { json.WritePropertyName("head"); root.WriteTo(json); return ""; });
            json.WriteEndObject();
        }
    }
}

namespace Magic600.Shell
{
    /// <summary>What the two views have at this step: their flags (ViewSeats.PairFlags), how many panes they have, or -1 where no view is drawn, and whether Local
    /// is one.</summary>
    internal readonly record struct PairSeats(uint Flags, int Panes, bool Local);

    public partial class Shell
    {
        private D02.ShellPreview? repairPreview;

        internal D02.ShellPreview? AttachPreview(ChromeFrame frame, JumbleHost jumble, string keys,
            Action<string, ulong> committed, Action<string, string?, UserEvent> run, Func<string, string, UserEvent?, SentCall?> send) =>
            // K2 P2: a window that starts without a solve can open one later, and the preview attaches only here.
            (_session || ShellAdapters.Lifecycle.Missing is null) && _hostLibrary is { } library
                ? repairPreview = new D02.ShellPreview(frame, jumble, keys, library, _host, () => _adoptedRevision, committed, run, send, () => _openRevision,
                    () => !_session || KeysWaiting, () => TakeReceipts(), () => _chrome?.Feed.Last?.Moment, PairNow)
                : null;

        // The corner picture is a view like another while it has an opening. Without one nothing is drawn.
        private PairSeats PairNow() => _chrome is not { } chrome || At(chrome.Opening()).IsEmpty ? new(0, -1, false)
            : new(_seats.PairFlags, _seats.Pair is null ? 1 : (D02.ShellRaw.On ? D02.ShellRaw.PaneKey.Antipode : D02.ShellSlice.Split) ? 3 : 2, _seats.Pair is not null);
    }
}
