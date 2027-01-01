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
    /// <summary>The product's preview (ADR-D01.10): the staged repair, or any word that the host previewed (K2 P4-05). The host says
    /// which one is pending, what it moves and whether it can be committed; the window shows that and keeps no judgement of its own.</summary>
    internal sealed class ShellPreview
    {
        internal const string Pane = "preview", CommitRow = "operation.preview.commit", CancelRow = "operation.preview.cancel",
            ScrubRow = "view.preview.scrub", OpenRow = "view.preview.open", OverlayRow = "preview.overlay.script.toggle";
        private const string SidePrefix = "preview.side.";
        private const string NotRead = "The session holds a preview whose effect could not be read, so it is not shown and cannot be committed; Esc drops it.";
        private static readonly (string Text, string Colour) NotReadMark = ("Preview not readable", "severity.error");
        // The frames that the picture of a finished preview may take.
        private const int Tries = 120;
        private static ShellPreview? active;

        private readonly ChromeFrame frame;
        private readonly HostLibrary library;
        private readonly IntPtr host;
        private readonly PreviewPanel panel;
        private readonly CommitBar bar;
        // The chosen piece that the check list was read for.
        private readonly RepairPreview preview;
        private readonly Func<(double Seconds, double[] Curve)> motion;
        private readonly Action<string, ulong> committed;
        // K2 P4-02: the one way to the session, or null before it stands.
        private readonly Func<string, string, UserEvent?, SentCall?> send;
        // The opening of the solve that is open, and the revision that the views draw.
        private readonly Func<ulong> opening, revision;
        // K2 P4-05: whether a key is on its way or no session is open: the host's answer would wait for the key.
        private readonly Func<bool> waits;
        private readonly PreviewOrder order = new();
        // The host's preview that the window cannot show, or 0.
        private ulong unread;
        private int tries;
        // The revision whose first frame the committed preview's picture waits for.
        private ulong? closing;
        // The host has nothing to drop: the preview is gone there already, or the solve of it is.
        private bool leaves;
        private (string? Global, string? Local) hidden;
        private bool sliced;
        private readonly List<Control> marks = new();
        private string[] digests = Array.Empty<string>();
        private bool[] sweeps = Array.Empty<bool>();
        private int shownId, requested;
        private (int Prefix, float Phase) sent;
        private (int Prefix, bool AtEnd, double Started)? turn;
        private PreviewSide comparison = PreviewSide.After;
        private byte[]? moved;
        private byte[]? uncheckedPrefix;
        private byte[]? overlay => preview.Overlay && Model.Pending is { Status: PreviewStatus.Ready } ? moved : null;
        private CommitResult? lastCommit;
        private sealed record CommitResult(int Letters, string Expected, string Actual, string? Error);
        // D02-01: whether the session's palette offers the word commit, read at each build.
        private bool wordCommit;

        private PreviewModel Model => preview.Model;
        // ADR-D03.17 by a key: the model whose stage the flip row flips (RowsC.Compared).
        internal PreviewModel Stage => Model;
        internal bool Pending => Model.Pending != null;
        internal ulong? WholePreview(ulong shownRevision) => UnitSignals.WholePreview(
            Model.Done, Model.Working is not null, Model.Pending?.Status, preview.Facts?.Id ?? 0,
            preview.Facts?.Refusal is not null, (ulong)(Model.Pending?.Head ?? -1), shownRevision,
            sent.Prefix, Model.Pending?.Moves.Count ?? 0, sent.Phase, Model.WholeCommit?.Invoke());
        private bool Unshown => unread != 0 && !Pending;
        /// <summary>Whether the preview's keys are read: a preview stands, also one that cannot be shown, or the host works a word out.</summary>
        internal bool Holds => Pending || Model.Working != null || unread != 0;
        // The number of the preview that waits for the solver, or null: the host says it, since a key may have made one that no frame has
        // shown yet. One that is committed is lost by nothing, though its picture still stands.
        internal ulong? Held => (HostNow() is { } now ? now.Id : unread != 0 ? unread : preview.Facts?.Id) is { } id && !(Model.Done && id == preview.Facts?.Id) ? id : null;
        // ADR-D03 C11: whether the script's pending overlay is switched on (preview.overlay.script.toggle flips it).
        internal bool ScriptOverlay => preview.Overlay;
        // Whether the check list lies over a point of the frame.
        internal static bool Listed(Vector2 at) => active is { bar: { } bar } && GodotObject.IsInstanceValid(bar) && bar.Look.IsVisibleInTree() && bar.Look.GetGlobalRect().HasPoint(at);
        internal static byte[]? Overlay => active?.overlay;
        internal static byte[]? MovingAt(ulong revision) =>
            active is { } current && current.Model.Pending is { Status: PreviewStatus.Ready } pending &&
            (ulong)pending.Head == revision ? current.moved : null;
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
                : StatusPatterns.RepairFeed(current.Model.Pending, (long)revision, current.moved, current.uncheckedPrefix);
        internal static Rgb? OverlayColour => active?.frame.Tokens.Colour("pattern.preview");
        internal static Rgb? PreviewColour => active is { Pending: true } current ? current.frame.Tokens.Colour("state.preview") : null;
        private static double Now() => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;

        internal ShellPreview(ChromeFrame frame, JumbleHost jumble, CommitBar bar, HostLibrary library, IntPtr host,
            Func<ulong> revision, Func<(double, double[])> motion, Action<string, ulong> committed, Action<string, string?> execute,
            Func<string, string, UserEvent?, SentCall?> send, Func<ulong> opening, Func<bool> waits, Func<SolveMoment?> stands)
        {
            this.frame = frame; this.bar = bar; this.library = library; this.host = host;
            this.motion = motion; this.committed = committed; this.send = send; this.opening = opening; this.revision = revision; this.waits = waits;
            bar.Model.Head = () => (int)revision();
            // ADR-D03 B3 (C1, minor 2; R6 N-1): previews, twist checks and tool jobs take one release sequence.
            bar.Model.Releases = jumble.Releases;
            bar.Clock = Now;
            bar.Look.Read = () => preview?.Facts is { } facts && library.PreviewLook(host, facts.Id, ShellAdapters.Piece.Picked?.Piece ?? -1) == HostLibrary.Ok ? CommitLook.Read(library.Answer(host), facts.Id) : null;
            bar.Look.Of = () => (ShellAdapters.Piece.Picked?.Piece, stands());
            bar.Look.State.Setting = () => D03.RowsA.Look is { } look && GodotObject.IsInstanceValid(look) ? look.Look.CheckList : CheckListOpens.Long;
            bar.Allowed += frame.LookAtKeys;
            // D02-06: the preview checks the marks the palette's protection row sets and the status drawing draws.
            // D02-01: a whole repair commits through the word commit only; without it Commit is off with its reason.
            preview = new RepairPreview(jumble.Stage, jumble.Ledger, bar.Model, Now, Build,
                protectedPieces: () => ShellStatus.ProtectedPieces, wordCommit: () => wordCommit ? null : WordCommit.Missing);
            preview.Left += jumble.LeaveRepair;
            Model.Truth = () => waits() ? HostPreview.KeysFirst : HostPreview.Refusal(HostNow(), preview.Facts?.Id ?? 0, Away());
            panel = new PreviewPanel(Model, () => frame.Tokens, drawn: true) { Flips = true };
            panel.Command += execute;
            Model.Changed += Changed;
            frame.Model.Changed += () =>
            {
                if (Pending && !frame.Model.IsOpen(Pane)) preview.Leave();
            };
            frame.Rebuilt += Dress;
            frame.Recoloured += () => { Dress(); ShellStyle.Invalidate(); };
            var contexts = frame.Contexts;
            frame.Contexts = () => Holds ? new[] { "preview" }.Concat(contexts?.Invoke() ?? Array.Empty<string>()).ToArray()
                : contexts?.Invoke() ?? Array.Empty<string>();
            active = this;
            frame.TreeExiting += () => { if (active == this) active = null; };
        }

        internal static IReadOnlyList<string> AddRows(CommandRegistry registry, string folder)
        {
            var draft = new CommandRegistry();
            draft.AddRows(File.ReadAllText(Path.Combine(folder, "command-rows-draft.json")));
            var ids = draft.Order.Where(id => id.StartsWith(SidePrefix, StringComparison.Ordinal)).ToArray();
            foreach (string id in ids) registry.Add(draft.Commands[id]);
            using var d02 = JsonDocument.Parse(File.ReadAllText(Path.Combine(folder, "command-rows-d02.json")));
            registry.AddRows("{\"commands\":" + d02.RootElement.GetProperty("preview").GetRawText() + "}");
            return [.. ids, OverlayRow];
        }

        internal static bool Handles(string command) => command is CommitRow or CancelRow or ScrubRow or OpenRow or OverlayRow
            || command.StartsWith(SidePrefix, StringComparison.Ordinal);

        /// <summary>Whether the row cuts the shown preview at the letter it stands at (its other forms are not the preview's).</summary>
        internal static bool Cuts(string command, string? argument) => command == PreviewWords.BuildRow && PreviewWords.FirstOf(argument) != null;

        internal string? Unavailable(string command, string? argument = null) => command switch
        {
            OverlayRow => null,
            CommitRow => Unshown ? NotRead : Model.CommitRefusal(Now()),
            PreviewWords.BuildRow => preview.PartRefusal(PreviewWords.FirstOf(argument) ?? 0),
            CancelRow => Model.Done ? HostPreview.Committed : Holds ? null : "No preview is staged.",
            _ => Pending ? null : "No preview is staged.",
        };

        internal void Execute(string command, string? argument, UserEvent? asked)
        {
            switch (command)
            {
                case CommitRow: Commit(asked); break;
                case PreviewWords.BuildRow: Cut(argument, asked); break;
                case CancelRow when Model.Working is { } word: EndWork(word, asked); break;
                case CancelRow when Unshown: DropUnread(asked); break;
                case CancelRow: if (preview.Cancel() is { } unseen) Refuse(CancelRow, unseen); break;
                case ScrubRow when asked != null: if (preview.Scrub(argument, asked) is { } still) Refuse(ScrubRow, still); break;
                case ScrubRow: Refuse(ScrubRow, RepairPreview.NeedsSolver); break;
                case OpenRow when Pending: Open(); break;
                case "preview.side.both": Model.SetSide(PreviewSide.Both); break;
                case "preview.side.before": Model.SetSide(PreviewSide.Before); break;
                case "preview.side.after": Model.SetSide(PreviewSide.After); break;
                case "preview.side.next": Model.CycleSide(); break;
                case OverlayRow: preview.ToggleOverlay(); SetOverlay(false); Dress(); break;
            }
        }

        private RepairPreviewFacts Build(IReadOnlyList<Letter> letters)
        {
            lastCommit = null;
            beforeDigest = "";
            digests = Array.Empty<string>(); sweeps = Array.Empty<bool>();
            wordCommit = library.Palette(host) == HostLibrary.Ok && WordCommit.Offered(library.Answer(host));
            // K2 P7: the repair list at this cap takes seconds to most of a minute, so nothing here asks for it: the word stands in the
            // history as a typed one unless the solver had the session list the cap.
            int code = library.BuildPreview(host, letters);
            if (code != HostLibrary.Ok)
            {
                // The staged word takes the place of the older preview also where the host refuses it.
                string why = library.LastError(host);
                Clear();
                return new(0, "", Array.Empty<int>(), Array.Empty<OrbitEffect>(), "Protection follows the preview check.", 0, why);
            }
            using var answer = JsonDocument.Parse(library.Answer(host));
            var root = answer.RootElement;
            beforeDigest = root.GetProperty("before").GetString()!;
            var steps = root.GetProperty("steps").EnumerateArray().ToArray();
            digests = steps.Select(step => step.GetProperty("digest").GetString()!).ToArray();
            sweeps = steps.Select(step => step.GetProperty("sweep").GetBoolean()).ToArray();
            var effects = root.GetProperty("orbits").EnumerateArray().Select(orbit =>
            {
                int id = orbit.GetProperty("orbit").GetInt32();
                var name = id < 0 ? "Centres" : $"Orbit {id}";
                return new OrbitEffect(name, orbit.GetProperty("moved").GetInt32(), orbit.GetProperty("total").GetInt32())
                    { Net = orbit.GetProperty("net").GetInt32() };
            }).ToArray();
            string protection = root.GetProperty("protection").GetString()!;
            if (sweeps.Contains(false)) protection += " · A sweep waits for the J03 plane.";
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

        // Why no pane shows the whole end of the preview, or null: then a frame that is on its way does. The outline comes before the pane.
        private string? Away() => order.Result && Model.Pending is { } shown
            ? new PreviewPlace(panel.IsVisibleInTree(), panel.Fits, comparison, Model.Flipped, Model.Scrub, shown.Moves.Count).Away : null;

        // The window follows the host's pending preview. One that the window did not stage, whoever made it, is shown from the host's
        // answer for its number; until it is shown it cannot be committed, since no pane draws it.
        private void Take(HostPreview now)
        {
            bool show;
            leaves = now.Id is null;
            try { show = preview.Follow(now); }
            finally { leaves = false; }
            if (Model.Done && closing is null) closing = HeadRevision() ?? revision() + 1;
            if (unread != 0 && now.Id != unread)
            {
                unread = 0;
                Dress();
            }
            if (!show || now.Id is not { } id || id == unread)
            {
                tries = 0;
                return;
            }
            // The host draws it once the views draw the state that it was built on.
            if (HeadRevision() != revision()) return;
            HostWord? word = library.PreviewResult(host, id) == HostLibrary.Ok ? HostWord.Read(library.Answer(host), id) : null;
            if (word == null || library.PreviewMoved(host, id, new byte[ShellStyle.PieceCount]) != HostLibrary.Ok)
            {
                if (++tries < Tries) return;
                unread = id;
                Dress();
                frame.Say(NotRead, true);
                return;
            }
            lastCommit = null; closing = null;
            digests = Array.Empty<string>(); sweeps = Array.Empty<bool>();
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
            unread = 0; tries = 0;
            closing = null;
            Dress();
        }

        // Why a press about the preview did nothing: in the frame's line, and at the bar and the pane, where the press was made.
        private void Refuse(string row, string why)
        {
            string line = (row switch { CommitRow => "Not committed: ", CancelRow => "Not dropped: ", PreviewWords.BuildRow => "Not cut: ", _ => "Not moved: " }) + why;
            frame.Say(line, true);
            Model.Refuse(line);
        }

        internal void Refused(string row, string why)
        {
            if (Presses.OfPreview(row) || row is ScrubRow or PreviewWords.BuildRow) Model.Refuse(why);
        }

        // The first letters up to the shown one become a preview of their own, which the host checks and a frame shows before it can
        // be committed. The host's next answer brings it (Take); this one is out of date from then on.
        private void Cut(string? argument, UserEvent? asked)
        {
            if (asked == null)
            {
                Refuse(PreviewWords.BuildRow, RepairPreview.NeedsSolver);
                return;
            }
            int first = PreviewWords.FirstOf(argument) ?? 0;
            if (preview.PartRefusal(first) is { } why)
            {
                Refuse(PreviewWords.BuildRow, why);
                return;
            }
            SentCall? sent = send(PreviewWords.BuildRow, preview.PartArgs(first), asked);
            if (PreviewWords.NotBuilt(sent) is { } error) Refuse(PreviewWords.BuildRow, error);
        }

        // The first Esc ends the word at work and nothing else. Whether it ended is the host's to say.
        private void EndWork(WordAtWork word, UserEvent? asked)
        {
            if (asked == null)
            {
                Refuse(CancelRow, RepairPreview.NeedsSolver);
                return;
            }
            SentCall? sent = send(CancelRow, PreviewWords.Named(word.Id), asked);
            if (HostNow() is { } now) Take(now);
            if (Model.Working == word) Refuse(CancelRow, RowWords.Plain(sent?.Why ?? sent?.Receipt?.Message) ?? WordCommit.NotOpen);
            else frame.Say(HostPreview.Ended(word.Letters));
        }

        // The host's preview that the window cannot show has nothing but its number, so the host's clear is all there is to do.
        private void DropUnread(UserEvent? asked)
        {
            if (asked == null)
            {
                Refuse(CancelRow, RepairPreview.NeedsSolver);
                return;
            }
            if (!Clear())
            {
                Refuse(CancelRow, RowWords.Plain(library.LastError(host)) ?? HostPreview.Unread);
                return;
            }
            unread = 0;
            Dress();
            frame.Say("The preview that could not be read is dropped; nothing else was changed");
        }

        private void Open()
        {
            frame.Model.Bring(Pane);
            if (frame.Model.OnlyPairShown)
            {
                frame.Model.SetFocusMode(false);
                frame.Model.SetPairMaximised(false);
            }
        }

        private void Changed()
        {
            var pending = Model.Pending;
            if (pending == null)
            {
                // A word at work changes the model too, and with no preview there is nothing to drop.
                if (shownId != 0)
                {
                    shownId = 0; turn = null; closing = null;
                    moved = uncheckedPrefix = null;
                    order.Begin();
                    if (!leaves && !Clear())
                        Refuse(CancelRow, RowWords.Plain(library.LastError(host)) ?? HostPreview.Unread);
                    frame.RemovePane(Pane);
                    SetOverlay();
                }
                Dress();
                return;
            }
            if (shownId != pending.Id)
            {
                shownId = pending.Id; requested = Model.Scrub; sent = (requested, 0); turn = null; closing = null;
                moved = uncheckedPrefix = null;
                order.Begin();
                if (frame.Model.IsOpen(Pane)) frame.Bind(Pane, ViewBinding.PreviewOf(pending.Id));
                else frame.AddPane(Pane, "Preview", panel, ViewBinding.PreviewOf(pending.Id), () => panel.DrawnOpenings().Select(p => p.Rect));
                Open();
                SetOverlay(); Dress();
                return;
            }
            if (pending.Status != PreviewStatus.Ready)
            {
                turn = null; SetOverlay(); Dress();
                return;
            }
            if (moved == null) { SetOverlay(); Dress(); }
            else if (dressed != PreviewWords.Of(Model)) Dress();
            if (Model.Scrub != requested)
            {
                int to = Model.Scrub, prefix = Math.Min(to, requested);
                turn = Math.Abs(to - requested) == 1 && prefix < sweeps.Length && sweeps[prefix] && comparison != PreviewSide.Before
                    && panel.IsVisibleInTree() ? (prefix, to > requested, Now()) : null;
                requested = to;
                uncheckedPrefix = null;
                if (to > 0 && to < pending.Moves.Count && preview.Facts is { } facts)
                {
                    var mask = new byte[ShellStyle.PieceCount];
                    if (library.PreviewPrefixMoved(host, facts.Id, to, mask) == HostLibrary.Ok) uncheckedPrefix = mask;
                }
            }
        }

        /// <summary>A frame was drawn. The picture of a committed preview goes once the new state's own is there.</summary>
        internal void Follow()
        {
            order.Frame();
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

        internal void Tick()
        {
            if (!waits() && HostNow() is { } now) Take(now);
            bar.FollowSettle();
            bar.Look.Step();
            if (moved != null && sliced != ShellStyle.SliceSent) ShellTint.RefreshFocus();
            if (Model.Done || Model.Pending is not { Status: PreviewStatus.Ready } || preview.Facts is not { } facts) return;
            var draw = (Prefix: requested, Phase: 0f);
            if (turn is { } step)
            {
                var (seconds, curve) = motion();
                double t = seconds > 0 ? (Now() - step.Started) / seconds : 1;
                if (t < 1 && comparison != PreviewSide.Before && panel.IsVisibleInTree())
                {
                    float excursion = (float)MotionTable.Ease(curve, 1 - Math.Abs(2 * t - 1));
                    draw = (step.Prefix, step.AtEnd ? 1 - excursion : excursion);
                }
                else turn = null;
            }
            if (draw == sent) return;
            if (library.ScrubPreview(host, facts.Id, draw.Prefix, draw.Phase) == HostLibrary.Ok) sent = draw;
            else Model.MarkStale(RowWords.Plain(library.LastError(host)) ?? HostPreview.OutOfDate);
        }

        internal IEnumerable<PaneSpec> Openings(int mainPanes)
        {
            // ADR-D03.17 (C15): while the flip is held, a stage that shows one end shows the other in its place.
            PreviewSide plain = ViewPanes.Comparison(Model.Side, mainPanes);
            comparison = Model.Flipped ? PreviewModel.Other(plain) : plain;
            panel.SetComparison(comparison, comparison != plain ? "Flip held: showing " + comparison
                : plain == Model.Side ? null : "Showing After. The split uses three panes.");
            if (!order.Result) yield break;
            foreach (var (before, rect) in panel.DrawnOpenings())
            {
                var pixels = new PaneRect((int)Math.Round(rect.Position.X), (int)Math.Round(rect.Position.Y),
                    (int)Math.Floor(rect.Size.X), (int)Math.Floor(rect.Size.Y));
                // One without an area does not fit (Room), and the bar says so.
                yield return new(before ? "Preview before" : "Preview after", pixels);
            }
        }

        /// <summary>Whether the preview's panes lie in the window; without room the pane says so, and nothing can be committed.</summary>
        internal void Room(bool fits) => panel.SetRoom(fits);

        /// <summary>How many of the host's moved pieces each view's filter leaves out, counted at each change of a filter.</summary>
        internal static void Hides(JumbleHost host, FocusLayers? global, FocusLayers? local)
        {
            if (active is not { } current) return;
            byte[]? moving = current.Model.Pending is { Status: PreviewStatus.Ready } ? current.moved : null;
            long Out(FocusLayers? layers) => moving == null || layers == null ? 0
                : JumbleOverlay.Hidden(null, layers, host.FocusMember(layers), moving, ShellStatus.Conflict);
            current.sliced = ShellStyle.SliceSent;
            // Local draws the surroundings of one cap.
            var now = (HiddenEffect.Line(Out(global), moving != null && current.sliced), HiddenEffect.Line(Out(local), moving != null));
            if (now == current.hidden) return;
            current.hidden = now;
            current.Dress();
        }

        private void SetOverlay(bool movementChanged = true)
        {
            if (movementChanged)
            {
                if (moved == null && Model.Pending is { Status: PreviewStatus.Ready } && preview.Facts is { } facts)
                {
                    var mask = new byte[ShellStyle.PieceCount];
                    if (library.PreviewMoved(host, facts.Id, mask) == HostLibrary.Ok)
                    {
                        moved = mask;
                        order.Outline();
                    }
                }
                ShellJumble.Host?.Filter?.RefreshFields();
            }
            ShellTint.RefreshFocus();
            ShellStyle.Invalidate();
        }

        private (string Text, string Colour) dressed;

        private void Dress()
        {
            dressed = Unshown ? NotReadMark : PreviewWords.Of(Model);
            foreach (var mark in marks)
                if (GodotObject.IsInstanceValid(mark)) { ChromeWidgets.Detach(mark); mark.QueueFree(); }
            marks.Clear();
            // Q1.4: the preview's bar says what the preview is; what a view itself lacks stands on the view. One that cannot be shown has no bar.
            frame.States.Say(Special.Unread, StateBand.Unread(Unshown, NotReadMark.Text, NotRead, NotReadMark.Colour), () => frame.RunRow(CancelRow));
            if (!Holds) return;
            foreach (var view in new[] { frame.Global, frame.Local })
            {
                if (view == null || !GodotObject.IsInstanceValid(view)) continue;
                if ((view == frame.Global ? hidden.Global : hidden.Local) is { } missing)
                {
                    var note = SessionWidgets.Chip(missing, frame.Tokens.C("severity.warning"), missing);
                    note.Name = "PreviewHidden"; NumberKeeper.Wrap(note, frame.Tokens.Px("dock.width") / 2f);
                    view.Tools.AddChild(note); marks.Add(note);
                }
                if (overlay == null) continue;
                var script = SessionWidgets.Chip("script", frame.Tokens.C("script.frame"), "Pending preview overlay");
                // ADR-D03 B3 (D03-P-06): the overlay's frame follows the author class of what presents the word; a word no
                // program presents keeps the solver's own frame.
                script.ThemeTypeVariation = Model.Pending?.Frame ?? ScriptMarks.Frame(AuthorClass.Own);
                view.Tools.AddChild(script); marks.Add(script);
                var edge = new Control { MouseFilter = Control.MouseFilterEnum.Ignore };
                view.Slot.AddChild(edge); edge.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
                edge.Draw += () => edge.DrawRect(new Rect2(Vector2.Zero, edge.Size).Grow(-1), frame.Tokens.C("script.frame"), false, frame.Tokens.Px("border.width"));
                marks.Add(edge);
            }
        }

        private string HeadDigest() => ReadAnswer(library.StateDigest, root => root.GetProperty("digest").GetString()!) ?? "";

        // The engine revision the host handed out last (the preview report's head_revision), or null.
        private ulong? HeadRevision() =>
            ulong.TryParse(ReadAnswer(library.PreviewReport, root => root.GetProperty("head_revision").GetRawText()),
                NumberStyles.None, CultureInfo.InvariantCulture, out ulong head) ? head : null;

        private T? ReadAnswer<T>(Func<IntPtr, int> call, Func<JsonElement, T> read) where T : class
        {
            if (call(host) != HostLibrary.Ok) return null;
            using var answer = JsonDocument.Parse(library.Answer(host));
            return read(answer.RootElement);
        }

        private void Commit(UserEvent? asked)
        {
            if (asked == null) { Refuse(CommitRow, "use the commit key or button"); return; }
            if (preview.CommitRefusal(asked) is { } refusal) { Refuse(CommitRow, refusal); return; }
            var facts = preview.Facts!;
            var pending = Model.Pending!;
            // D02-01: the whole word in one call of the word commit, every twist or none; never a twist at a time.
            string? error = CommitWord(preview.CommitArgs(), asked);
            // A long word is committed beside the frame, and the host's own answer ends its preview then (Take).
            if (error == WordCommit.Runs) return;
            int done = error == null ? pending.Moves.Count : 0;
            ulong revision = 0;
            if (error == null)
            {
                // The word is one engine revision, which the host defers for adoption as it does a twist's: one History
                // entry, and LF1's slice and status sends cover its first frame.
                revision = HeadRevision() ?? (ulong)pending.Head + 1;
                committed(string.Join(" ", pending.Moves), revision);
                ShellStyle.Committed(revision);
            }
            string actual = HeadDigest();
            if (error == null && facts.AfterDigest.Length > 0 && actual != facts.AfterDigest) error = "The committed digest differs from the preview.";
            lastCommit = new(done, facts.AfterDigest, actual, error);
            if (error != null)
            {
                ChromeErrors.Log.Add($"Repair preview #{pending.Id}: {error}");
                frame.Say(error, true);
                if (done == 0 && actual == beforeDigest)
                {
                    Model.MarkStale(error);
                    return;
                }
                preview.Close();
                return;
            }
            // The pane keeps the end of the word until a frame draws the new state (Follow), so the picture does not jump back.
            Model.MarkDone();
            closing = revision;
        }

        // D02-01: the Commit seam. One invocation of the word commit row with the arguments WordCommit.Args assembles
        // (RepairPreview.CommitArgs); the receipt answers for the whole word. The answer is the refusal, or null.
        // K2 P4-02: it goes to the session as every row does, once, with the solver's action behind it.
        private string? CommitWord(string? args, UserEvent? asked)
        {
            if (preview.CommitRow == WordCommit.Row && !wordCommit) return WordCommit.Missing;
            if (args == null) return "The preview has no word to commit.";
            return WordCommit.Refused(send(preview.CommitRow, args, asked));
        }

        private string beforeDigest = "";

        internal static void Dump(Utf8JsonWriter json)
        {
            if (active is not { } current) return;
            json.WriteStartObject("preview");
            var pending = current.Model.Pending;
            json.WriteBoolean("pane", current.frame.Model.IsOpen(Pane));
            json.WriteBoolean("overlay", current.overlay != null);
            json.WriteString("side", current.comparison.ToString());
            json.WriteNumber("scrub", current.Model.Scrub);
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
                // ADR-D01.9/.66: the settle interval and what the commit bar shows of it.
                json.WriteBoolean("settling", current.Model.Settling(Now()));
                json.WriteStartObject("bar");
                json.WriteString("status", GodotObject.IsInstanceValid(current.bar.State) ? current.bar.State.Text : "");
                json.WriteBoolean("lamp", current.bar.Settling);
                json.WriteBoolean("commit", GodotObject.IsInstanceValid(current.bar.Commit) && !current.bar.Commit.Disabled);
                json.WriteString("commit_tip", GodotObject.IsInstanceValid(current.bar.Commit) ? current.bar.Commit.TooltipText : "");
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
    public partial class Shell
    {
        private D02.ShellPreview? repairPreview;
        // The style slot that no filter and no slice uses, so that a preview's pane leaves out nothing.
        private const uint PreviewSlot = 4;
        private PaneSpec[] previewPanes = Array.Empty<PaneSpec>(), panedPreview = Array.Empty<PaneSpec>();
        // The host's first pane for the preview, and whether it had no picture for them when they were asked last.
        private uint previewFirst;
        private bool previewWaits;

        internal D02.ShellPreview? AttachPreview(ChromeFrame frame, JumbleHost jumble, CommitBar bar,
            Func<(double, double[])> motion, Action<string, ulong> committed, Action<string, string?> execute, Func<string, string, UserEvent?, SentCall?> send) =>
            // K2 P2: a window that starts without a solve can open one later, and the preview attaches only here.
            (_session || ShellAdapters.Lifecycle.Missing is null) && _hostLibrary is { } library
                ? repairPreview = new D02.ShellPreview(frame, jumble, bar, library, _host, () => _adoptedRevision, motion, committed, execute, send, () => _openRevision,
                    () => !_session || KeysWaiting, () => _chrome?.Feed.Last?.Moment)
                : null;

        private (Rect2I Area, PaneLayout? Layout) PreviewOpenings(Rect2I global, Rect2I area, PaneLayout? main)
        {
            previewPanes = Array.Empty<PaneSpec>();
            if (repairPreview is not { Pending: true } preview || global.Size.X <= 0 || global.Size.Y <= 0) return (area, main);
            var primary = main is { } pair ? pair.Panes.Select(p => p with { Rect = p.Rect.Offset(pair.Surface.X, pair.Surface.Y) }).ToArray()
                : new[] { new PaneSpec("Global", new PaneRect(global.Position.X, global.Position.Y, global.Size.X, global.Size.Y)) };
            bool split = main != null && (D02.ShellRaw.On ? D02.ShellRaw.PaneKey.Antipode : D02.ShellSlice.Split);
            var extras = preview.Openings(primary.Length + (split ? 1 : 0)).ToArray();
            if (extras.Length == 0) return (area, main);
            // K2 P4-05: what lies outside the window is on no screen, so a pane that does not fit is not drawn at all.
            var size = DisplayServer.WindowGetSize();
            var room = new PaneRect(0, 0, size.X, size.Y);
            bool fits = extras.All(p => ViewPanes.Inside(room, p.Rect));
            preview.Room(fits);
            if (!fits) return (area, main);
            // Containers can be between layouts while a pane is opening or the window is being resized.
            if (extras.Any(p => primary.Any(o => p.Rect.Overlaps(o.Rect))) ||
                (extras.Length == 2 && extras[0].Rect.Overlaps(extras[1].Rect))) return (area, main);
            var all = ViewPanes.Layout(primary.Concat(extras).ToArray());
            var s = all.Surface;
            previewPanes = all.Panes.Skip(primary.Length).ToArray();
            return (new Rect2I(s.X, s.Y, s.Width, s.Height), main == null ? null : new PaneLayout(s, all.Panes.Take(primary.Length).ToArray()));
        }

        // The host gives a preview's picture only for the state that it draws: not between a commit and the first frame of the new state,
        // and not once the preview is stale. Panes that are laid out anew just then stay empty and are asked again at each step. The step
        // itself goes on: a frame has to be drawn, or the new state never comes.
        private void SetPreviewPanes(HostLibrary library, uint first)
        {
            previewFirst = first; previewWaits = false;
            foreach (var pane in previewPanes)
            {
                var rect = pane.Rect;
                Require(library, "m6h_set_pane", library.SetPane(_host, first, HostLibrary.View,
                    rect.X, rect.Y, (uint)rect.Width, (uint)rect.Height, PreviewSlot));
                uint flags = HostLibrary.PanePreview;
                if (pane.View == "Preview before") flags |= HostLibrary.PanePreviewBefore;
                if (library.SetPaneFlags(_host, first, flags) != HostLibrary.Ok)
                {
                    Require(library, "m6h_clear_pane", library.ClearPane(_host, first));
                    previewWaits = true;
                }
                first++;
            }
            panedPreview = previewPanes;
        }
    }
}
