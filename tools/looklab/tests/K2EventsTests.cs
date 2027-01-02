using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 SM-02, the one stream of what happened in the open solve (SolveEvents.cs, SolveEventsLive.cs). First what must never happen.
// K2EvHost writes receipts and readings in the host's form; the last tests hold that form to the host's own answers and source.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2EventsTests() => new (string, Action)[]
    {
        ("SM02_overtaken_completion", SM02_overtaken_completion),
        ("SM02NothingIsToldTwice", SM02NothingIsToldTwice),
        ("SM02AnUncertainWriteIsToldOnceItLanded", SM02AnUncertainWriteIsToldOnceItLanded),
        ("SM02NothingCrossesASwitch", SM02NothingCrossesASwitch),
        ("SM02JumbleIsTheSameSolve", SM02JumbleIsTheSameSolve),
        ("SM02ASolveThatDidNotReadGoesOn", SM02ASolveThatDidNotReadGoesOn),
        ("SM02OnlyTheHostsMomentsCount", SM02OnlyTheHostsMomentsCount),
        ("SM02WhatComesHomeIsToldOnce", SM02WhatComesHomeIsToldOnce),
        ("SM02TheRouteIsTheHosts", SM02TheRouteIsTheHosts),
        ("SM02ALostReceiptIsNotPassedOver", SM02ALostReceiptIsNotPassedOver),
        ("SM02NothingStaysAfterASwitch", SM02NothingStaysAfterASwitch),
        ("SM02NoFrameWaitsForAReading", SM02NoFrameWaitsForAReading),
        ("SM02AnEventChangesNothing", SM02AnEventChangesNothing),
        ("SM02EveryKindNamesItsSource", SM02EveryKindNamesItsSource),
        ("SM02APictureComesLaterThanASound", SM02APictureComesLaterThanASound),
        ("SM02TheHostsOwnAnswers", SM02TheHostsOwnAnswers),
        ("SM02TheWindowMakesOneForEachSolve", SM02TheWindowMakesOneForEachSolve),
    };

    // A host with one solve open: its receipts, of which it keeps the newest, and its reading solve.completion.
    private sealed class K2EvHost : ISolveReader
    {
        private readonly List<(long Number, string Json)> receipts = new();
        private readonly List<(string Moment, object Json)> earned = new();
        private object? left;
        private long sequence, cursor;
        private int state, workspace;

        public string Session = "", Digest = "", Mode = "jumble_off";
        public int Epoch;
        public long Order;
        public ulong Revision = 1;
        public bool Complete, Fails;
        // Where the next turn goes, as m6h_press_facts numbers it: a phase, 4 more while turns go into the draft, 0 for none.
        public int Route = 1, Routed;
        public readonly List<string> Asked = new();
        public Action? Meanwhile;

        public string EpochText => Epoch.ToString(CultureInfo.InvariantCulture);
        private object At() => new { session = Session, epoch = Epoch, identity = "600-cell-Full", mode = Mode, head = "e" + Order, state, workspace, protection = 0, digest = Digest };

        // Another opening: of another solve, or of the same one, whose actions keep their numbers.
        public void Open(string session, long order = 0)
        {
            left = Session.Length == 0 ? null : At();
            if (session != Session) earned.Clear();
            (Session, Order, cursor) = (session, order, order); Epoch++; Revision++; Digest = session + " at " + order;
            Add(null, "none", null, 0, "committed", "session", null, null, left, Array.Empty<object>());
        }

        // The same solve opened again, where the write of the last turn had landed after all.
        public void Lands(string? moment = null)
        {
            object before = At(); Epoch++; Revision++; Order++; cursor++; state++; Digest = Session + " at " + Order;
            Add(null, "mechanical", "step", 1, "committed", "session", null, null, before, Earn(moment, 0));
        }

        public void Turn(string? moment = null, long pieces = 0, string how = "step", int steps = 1, string row = "twist.apply", string source = "key", ulong? job = null, ulong? preview = null)
        {
            object before = At(); Order += steps; cursor += how == "undo" ? -steps : steps; Revision++; state++; Digest = Session + " at " + Order;
            Add(row, "mechanical", how, steps, "committed", source, job, preview, before, Earn(moment, pieces));
        }

        // Jumble on or off, by its row or by an undo or a redo over it: one step that gives the head the other mode.
        public void Jumbles(string row, string how = "step")
        {
            object before = At(); Order++; cursor += how == "undo" ? -1 : 1; Revision++; Mode = Mode == "jumble_on" ? "jumble_off" : "jumble_on"; Digest = Session + " at " + Order;
            Add(row, "mechanical", how, 1, "committed", "invoke", null, null, before, Array.Empty<object>());
        }

        // A command that moves no piece: a change of the workspace, or one that did not run.
        public void Did(string row, string outcome = "committed", ulong? job = null, object? args = null)
        {
            object before = At(); bool changed = outcome == "committed" && job == null; if (changed) { Order++; workspace++; }
            Add(row, changed ? "workspace" : "none", changed ? "step" : null, changed ? 1 : 0, outcome, job == null ? "invoke" : "job", job, null, before, Array.Empty<object>(), args);
        }

        // One moment, or several with a space between them; an orbit's with its number, as orbit_finished:33, and a block's with its name, as block_joined:home. The host keeps every
        // one but those of the pieces, of which it keeps the newest.
        private object[] Earn(string? moments, long pieces)
        {
            if (moments == null) return Array.Empty<object>();
            (string Moment, object Json)[] all = moments.Split(' ').Select(one => one.Split(':')).Select(one => (one[0], (object)new { moment = one[0], entry = Order, left = pieces, orbit = one.Length > 1 && int.TryParse(one[1], NumberStyles.None, CultureInfo.InvariantCulture, out int orbit) ? orbit : (int?)null, block = one.Length > 1 && !char.IsDigit(one[1][0]) ? one[1] : null })).ToArray();
            if (all.Any(one => one.Moment == "piece_placed")) earned.RemoveAll(one => one.Moment == "piece_placed");
            earned.AddRange(all); Complete = all.Any(one => one.Moment == "complete");
            return all.Select(one => one.Json).ToArray();
        }

        private void Add(string? row, string changed, string? how, int steps, string outcome, string source, ulong? job, ulong? preview, object? before, object[] moments, object? args = null)
        {
            object? hint = Order > 0 ? new { order = Order, target = Order } : null;
            object Side(object? undo) => new { before = before == null ? null : new { cursor = 0, length = 0 }, after = new { cursor = 0, length = 0 }, undo, redo = (object?)null };
            receipts.Add((++sequence, JsonSerializer.Serialize(new
            {
                version = 1, sequence, opening = "o" + Epoch, source, ticket = (int?)null, command = "c" + sequence, request = "r", row, args = args ?? new { }, letters = (object?)null, outcome, status = "x",
                code = (string?)null, message = (string?)null, before, after = At(), history = new { changed, how, steps, mechanical = Side(hint), workspace = Side(null) }, preview, job, result = (object?)null,
                moments, rollback = (object?)null, document = (object?)null, display = new { state = "pending", engine_revision = Revision },
            })));
        }

        // m6h_receipts. The host has let go of the numbers up to `gone`.
        public long Gone;
        public string Since(ulong after) => "{\"version\":1,\"oldest\":1,\"latest\":" + sequence + ",\"receipts\":[" + string.Join(",", receipts.Where(one => one.Number > Gone && (ulong)one.Number > after).Select(one => one.Json)) + "]}";

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Asked.Add(request.Json); Meanwhile?.Invoke();
            if (Fails) return request.Failed("the host is busy");
            object? none = null;
            return request.Read(JsonSerializer.Serialize(new
            {
                version = 1, read = "solve.completion", request = JsonNode.Parse(request.Json), opening = "o" + Epoch, revision = At(), reading = new { order = Order }, refused = none,
                value = new { facts = new { complete = Complete, colours_restored = Complete, left = Complete ? 0 : 7 }, solve = new { entry = 0, start = "mixed", practice = false }, moments = earned.Select(one => one.Json), pieces = Array.Empty<int>(), next = none },
            }), present);
        }
    }

    // The window around the stream, as SolveEventsLive, SessionLifecycle.Follows and Shell.TakeReceipts drive it.
    private sealed class K2EvWindow
    {
        private readonly List<string> told = new(), drawn = new();
        public readonly SessionFeed Feed = K2P1Feed();
        public readonly List<SolveEvent> All = new();
        public readonly K2EvHost Host;
        public SolveEvents Events;
        public int Learned;
        // The opening as the window compares it, the puzzle included.
        private (string, string, string) open;

        public K2EvWindow(K2EvHost host)
        {
            Host = host; Events = new SolveEvents("", "");
            Feed.Received += receipt => Events.Take(receipt);
            Switch();
        }

        // The host's opening is not the window's, or it is reset.
        public void Switch() { open = (Host.Session, Host.EpochText, Host.Mode); Go(Events.After(Host.Session, Host.EpochText)); Take(); }
        // The solve that the host has did not read.
        public void Loses() { open = default; Go(Events.After(null, null)); }

        private void Go(SolveEvents? next)
        {
            if (next == null) return;
            Events = next;
            Events.Happened += events => { All.AddRange(events); told.AddRange(events.Select(one => one.Kind + "@" + one.Order)); };
            Events.Shown += (one, stands) => drawn.Add(one.Kind + "@" + one.Order + (stands ? "" : " gone"));
            Events.Learned += () => Learned++;
        }

        public void Take()
        {
            string answer = Host.Since(Feed.Latest); Go(Events.AfterReset(answer)); Events.Read(answer);
            if (open != (Host.Session, Host.EpochText, Host.Mode)) Switch(); else Feed.Take(answer);
        }
        // A frame that drew `adopted`, or the newest state.
        public void Frame(ulong? adopted = null, bool busy = false)
        {
            Take(); Events.Step(adopted ?? Host.Revision, Host, busy);
            if (!busy && Events.AsksRoute()) { Host.Routed++; Events.Route(Host.Route == 0 ? null : Host.Route >= 4); }
        }
        public string Told() { string all = string.Join(" ", told); told.Clear(); return all; }
        public string Drawn() { string all = string.Join(" ", drawn); drawn.Clear(); return all; }
    }

    private static (K2EvHost Host, K2EvWindow Window) K2EvOpen(long order = 10)
    {
        var host = new K2EvHost(); host.Open("s1", order); var window = new K2EvWindow(host); window.Frame();
        Equal((window.Told(), window.Drawn(), window.Learned), ("", "", 1), "an opening tells something as new");
        return (host, window);
    }

    private static HostPreview K2EvPreview(ulong? id, bool presented = false, ulong? ended = null, string? how = null) => new(id, presented, 0, ended is { } was ? new PreviewEnd(was, how!) : null, null);

    // Never 1. The turn that finishes the puzzle and another one come before the next frame.
    private static void SM02_overtaken_completion()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen();
        host.Turn("complete"); (ulong revision, string digest) = (host.Revision, host.Digest); host.Turn();
        window.Frame();
        Equal(window.Told(), "Committed@11 Solved@11 Committed@12", "the finish that was overtaken");
        SolveEvent solved = window.All.Single(one => one.Kind == SolveKind.Solved);
        Equal((solved.Revision, solved.Of?.Digest, solved.Left, solved.Id), (revision, digest, 0L, "s1:11:solve.finished"), "it is told of another state than its own");
        Equal(window.Drawn(), "Committed@11 gone Solved@11 gone Committed@12", "the finish is drawn on the later picture");
        for (int n = 0; n < 3; n++) window.Frame();
        Equal((window.Told(), window.Drawn()), ("", ""), "it is told again");
        // Where a frame shows it, it stands there, also when the next turn has come by then.
        (host, window) = K2EvOpen(); host.Turn("complete"); revision = host.Revision; host.Turn(); window.Frame(revision);
        Equal(window.Drawn(), "Committed@11 Solved@11"); window.Frame(); Equal(window.Drawn(), "Committed@12");
    }

    // Never 2.
    private static void SM02NothingIsToldTwice()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); var receipts = new List<CommandReceipt>(); window.Feed.Received += receipts.Add;
        host.Turn("colours_restored", 6); window.Frame(); Equal(window.Told(), "Committed@11 ColoursRestored@11"); Equal(window.All[^1].Left, 6L);
        string again = host.Since(0); window.Events.Read(again); foreach (CommandReceipt receipt in receipts.ToArray()) window.Events.Take(receipt); window.Frame();
        Equal(window.Told(), "", "a receipt that comes again");
        // A recovery draws the head anew, with a higher revision and no receipt.
        window.Frame(host.Revision + 5); window.Drawn(); window.Frame(host.Revision + 6); Equal((window.Told(), window.Drawn()), ("", ""), "a recovery");
        // The solve opened again, at the same action: the reading has the moment that a receipt told in the opening before.
        host.Open("s1", 11); window.Switch(); window.Frame(); Equal(window.Learned, 2); Equal(window.Events.Facts!.Earned.Single(), new SolveEarned(SolveKind.ColoursRestored, 11, 6, null)); Equal(window.Told(), "", "a solve that was opened again");
        host.Turn(); window.Frame(); Equal(window.Told(), "Committed@12");
        Equal(window.All.Select(one => one.Id).Distinct().Count(), window.All.Count, "two events have one name");
    }

    // Never 2, and what makes an event durable: a write whose end was not known is told when the solve's opening finds that it landed.
    private static void SM02AnUncertainWriteIsToldOnceItLanded()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen();
        host.Did("twist.apply", "unknown"); window.Frame(); Equal(window.Told(), "", "an end that is not known is told as one");
        host.Lands("complete"); window.Switch(); window.Frame();
        Equal(window.Told(), "Committed@11 Solved@11", "the turn that landed"); Check(window.All.All(one => one.Settled && one.Of?.Opening == "o2"), "it does not say when it was settled");
        host.Open("s1", 11); window.Switch(); window.Frame(); Equal(window.Told(), "", "the same turn again");
        // A write that did not land is none, and another program's turn is not this command's.
        host.Did("twist.apply", "unknown"); window.Frame(); host.Open("s1", 11); window.Switch(); window.Frame(); Equal(window.Told(), "", "a turn that did not land");
        host.Lands(); window.Switch(); window.Frame(); Equal(window.Told(), "", "a turn that nobody here sent");
        // The row of the command is known although the opening does not name it.
        host.Did("session.reset", "unknown"); window.Frame(); host.Lands(); window.Switch(); Equal(window.Told(), "Jumped@13");
    }

    // Never 3. New, resume, practice and an undone opening give another opening; a reset goes on in the same one.
    private static void SM02NothingCrossesASwitch()
    {
        SessionJob Job(ulong id) => new("view", id, "c", "r", null, true); TaskState End(SessionJob job) => TaskState.Ok;
        foreach ((string name, Action<K2EvHost> opens) in new (string, Action<K2EvHost>)[] { ("new", host => host.Open("s2")), ("resume", host => host.Open("s0", 40)), ("practice", host => host.Open("copy", 2)), ("undo of the opening", host => host.Open("earlier", 9)) })
        {
            (K2EvHost host, K2EvWindow window) = K2EvOpen(); SolveEvents before = window.Events; CommandReceipt? turned = null;
            window.Events.Jobs(new[] { Job(1) }, End); window.Events.Preview(K2EvPreview(5, true)); Equal(window.Told(), "PreviewShown@10");
            host.Turn(); window.Take(); turned = window.Feed.Last; window.Told();
            // The last turn's receipt is not read when the switch comes, and the turn before it waits for its picture.
            host.Turn("complete"); opens(host); window.Switch(); window.Frame(host.Revision);
            Equal((window.Told(), window.Drawn()), ("", ""), name + ": an event of the solve before");
            window.Events.Take(turned!); window.Events.Jobs(new[] { Job(1), Job(2) }, End); window.Events.Jobs(Array.Empty<SessionJob>(), End); window.Events.Preview(K2EvPreview(null, ended: 5, how: "dropped"));
            Equal(window.Told(), "", name + ": a late receipt, job or preview");
            before.Take(turned!); before.Jobs(Array.Empty<SessionJob>(), End); before.Preview(K2EvPreview(6, true)); before.Step(99, host, false); Equal((window.Told(), window.Drawn()), ("", ""), name + ": the events that ended go on");
            host.Turn(); window.Frame(); Equal((window.Told(), window.Drawn()), ("Committed@" + host.Order, "Committed@" + host.Order), name + ": the next solve's own turn");
            Equal(window.All[^1].Of!.Session, host.Session, name);
        }
        (K2EvHost same, K2EvWindow reset) = K2EvOpen();
        same.Turn(); reset.Take(); reset.Told(); same.Turn("complete"); same.Turn(row: "session.reset"); reset.Switch(); reset.Frame();
        Equal((reset.Told(), reset.Drawn()), ("Jumped@13", "Jumped@13"), "reset: an event of the solve before");
        same.Turn(); reset.Frame(); Equal(reset.Told(), "Committed@14");
        // Where the reset's receipt was taken before the switch, the next turn is still the solve's own.
        reset.Switch(); reset.Frame(); same.Turn(); reset.Frame(); Equal(reset.Told(), "Committed@15", "the first turn after a reset is lost");
    }

    // The other half of never 3: a change of the mode is a switch of the window, and the same solve all the same.
    private static void SM02JumbleIsTheSameSolve()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); SolveEvents one = window.Events;
        void Is(string told, string what) { window.Frame(); string all = window.Told(); Equal(all, told, what); Equal(window.Drawn().Replace(" gone", ""), told, what + ", drawn"); Check(ReferenceEquals(window.Events, one), what + ": another stream"); Equal(window.Learned, 1, what + ": the facts are read again"); }
        host.Turn(); host.Jumbles("jumble.on"); Is("Committed@11", "on"); host.Jumbles("session.undo", "undo"); Is("TurnedBack@13", "undo over on"); host.Jumbles("session.redo", "redo"); Is("Redone@14", "redo over on");
        host.Turn("complete"); host.Jumbles("jumble.off"); Is("Committed@15 Solved@15", "off"); host.Jumbles("session.undo", "undo"); Is("TurnedBack@17", "undo over off"); host.Jumbles("session.redo", "redo"); Is("Redone@18", "redo over off");
        // Each of them with something unread before it, and after it.
        host.Did("protection.orbit.set"); host.Jumbles("jumble.on"); host.Turn(); Is("LockSet@19 Committed@21", "on, with a turn after it"); host.Turn(); host.Turn(how: "undo"); host.Jumbles("session.undo", "undo"); Is("Committed@22 TurnedBack@23 TurnedBack@24", "undo over on, with two before it");
        host.Did("orbit.switch"); host.Jumbles("session.redo", "redo"); Is("StripChanged@25 Redone@26", "redo over on, with one before it");
        // The facts of an opening are read once, also where the mode changes before the window has time for them; and a preview and a job go on.
        host = new K2EvHost(); host.Open("s1", 10); window = new K2EvWindow(host); one = window.Events; window.Frame(busy: true); window.Events.Preview(K2EvPreview(5, true)); host.Jumbles("jumble.on"); window.Frame(); Equal((window.Learned, host.Asked.Count), (1, 1), "the facts wait for the next receipt"); window.Events.Preview(K2EvPreview(null, ended: 5, how: "stale")); Equal(window.Told(), "PreviewShown@10 PreviewStale@11");
        // A reset may leave Jumbling too, and is one all the same: by its receipt, and not by what the window compares.
        window.Drawn(); one = window.Events; host.Turn(); window.Take(); window.Told(); host.Turn("complete"); host.Jumbles("session.reset"); window.Frame(); Equal((window.Told(), window.Drawn()), ("Jumped@14", "Jumped@14"), "a reset that leaves Jumbling: an event of the solve before"); Check(!ReferenceEquals(window.Events, one), "a reset keeps who listened");
        one = window.Events; for (int n = 0; n < 3; n++) window.Frame(); host.Turn(); window.Frame(); Equal(window.Told(), "Committed@15"); Check(ReferenceEquals(window.Events, one), "the reset is made again");
    }

    // A solve that did not read, and then the same opening of it does: what came meanwhile is its own.
    private static void SM02ASolveThatDidNotReadGoesOn()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); host.Turn(); window.Frame(); window.Told(); window.Drawn();
        window.Loses(); host.Turn("colours_restored", 4); host.Jumbles("jumble.on"); host.Turn(); window.Take(); Equal(window.Told(), "Committed@12 ColoursRestored@12 Committed@14", "what came while the solve did not read");
        window.Frame(); Equal((window.Learned, window.Told()), (2, ""), "the reading tells it again"); Equal(window.All.Select(one => one.Id).Distinct().Count(), window.All.Count, "an event is told twice");
    }

    // Never 4. The puzzle may be whole, and be so by the reading too: without the host's moment nothing is finished.
    private static void SM02OnlyTheHostsMomentsCount()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(0); host.Complete = true;
        host.Turn(); host.Digest = "s1 at 0"; host.Turn(how: "undo"); window.Frame(); Equal(window.Told(), "Committed@1 TurnedBack@2", "a puzzle that was mixed by hand from home is finished");
        host.Did("file.log.import"); host.Turn(row: "session.checkpoint.restore", steps: 3); window.Frame(); Equal(window.Told(), "Jumped@6", "an import is a finish");
        host.Open("s1", 6); window.Switch(); window.Frame(); Check(window.Events.Facts is { Complete: true, Earned.Count: 0 } && window.Told() == "", "the facts of an opening are told as an event");
        host.Turn("a_later_one"); window.Frame(); Equal(window.Told(), "Committed@7", "a moment that this build does not know");
        SolveKind[] waits = SolveEvents.Sources.Where(one => one.From == SolveEvents.NoneYet).Select(one => one.Kind).ToArray(); Check(!window.All.Any(one => waits.Contains(one.Kind)), "a kind without a source is told");
        // Nothing here counts pieces or compares digests.
        string source = Regex.Replace(Repo("tools/looklab/app/Chrome/Model/SolveEvents.cs"), @"//[^\n]*", ""); foreach (string word in new[] { "Digest", "off_lattice", "\"orbits\"", "\"home\"", "\"pieces\"" }) Check(!source.Contains(word, StringComparison.Ordinal), "the window finds out for itself: " + word);
        // A block is together by the host's moment alone: its kind stands in the list of the moments' names and in the list of the sources.
        Equal(Regex.Matches(source, @"SolveKind\.BlockJoined\b").Count, 2, "a joined block is told without the host's moment");
    }

    // Never 2 and 4, for a piece and an orbit. The host says which commit brought them home, and says it once.
    private static void SM02WhatComesHomeIsToldOnce()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); host.Turn("piece_placed", 8); window.Frame();
        Equal((window.Told(), window.Drawn()), ("Committed@11 PiecePlaced@11", "Committed@11 PiecePlaced@11"), "a piece"); Equal((window.All[^1].Id, window.All[^1].Left, window.All[^1].Orbit), ("s1:11:piece.placed", (long?)8, (int?)null));
        // One commit may finish two orbits: each is an event of its own, with its number.
        host.Turn("piece_placed orbit_finished:7 orbit_finished:33", 5); window.Frame(); Equal(window.Told(), "Committed@12 PiecePlaced@12 OrbitFinished@12 OrbitFinished@12", "two orbits of one commit");
        Sequence(window.All.TakeLast(2).Select(one => (one.Id, one.Orbit, one.Left)), new (string, int?, long?)[] { ("s1:12:orbit.finished:7", 7, 5), ("s1:12:orbit.finished:33", 33, 5) });
        // Back and on again bring them home again, and the host says nothing of it.
        host.Turn(how: "undo"); host.Turn(how: "redo"); window.Frame(); Equal(window.Told(), "TurnedBack@13 Redone@14", "a turn that is repeated places a piece");
        // The solve opened again: what was earned is known, and no news.
        host.Open("s1", 14); window.Switch(); window.Frame(); Equal((window.Told(), window.Events.Facts!.Earned.Count), ("", 3), "an old orbit is finished again");
        // Their receipts are lost: the reading has the orbits and the newest piece.
        window.Drawn(); host.Turn("piece_placed", 4); host.Turn("piece_placed orbit_finished:2", 3); host.Gone = 8; host.Turn(); window.Frame(); Equal(window.Told(), "Committed@17 PiecePlaced@16 OrbitFinished@16", "what the lost receipts told");
        Equal((window.All[^1].Orbit, window.All[^1].Id, window.All[^1].Of), ((int?)2, "s1:16:orbit.finished:2", null)); Equal(window.All.Select(one => one.Id).Distinct().Count(), window.All.Count, "two events have one name");
        // One turn may bring both of the solver's blocks together: each is an event of its own, with its name.
        (host, window) = K2EvOpen(); host.Turn("block_joined:current block_joined:home", 5); window.Frame(); Equal(window.Told(), "Committed@11 BlockJoined@11 BlockJoined@11", "two blocks of one commit");
        Sequence(window.All.TakeLast(2).Select(one => (one.Id, one.Block, one.Orbit)), new (string, string?, int?)[] { ("s1:11:block.joined:current", "current", null), ("s1:11:block.joined:home", "home", null) });
    }

    // Never 4, for the place where the next turn goes: a receipt that moved nothing does not say whether it changed, and the host does.
    private static void SM02TheRouteIsTheHosts()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); Equal(host.Routed, 1, "the route of an opening is asked once"); for (int n = 0; n < 20; n++) window.Frame(); Equal(host.Routed, 1, "the route is asked in each frame");
        void Goes(int to, string told, bool? draft, string what) { host.Route = to; host.Did("input.destination.set", "no_effect"); window.Frame(); Equal(window.Told(), told, what); if (told.Length > 0) Equal(window.All[^1].Draft, draft, what); }
        Goes(1, "", null, "the row that changes nothing"); Goes(5, "RouteSwitched@10", true, "into the draft"); Goes(6, "", null, "another phase of the draft"); Goes(2, "RouteSwitched@10", false, "back to the puzzle");
        SolveEvent[] both = window.All.Where(one => one.Kind == SolveKind.RouteSwitched).ToArray(); Check(both.Length == 2 && both[0].Id != both[1].Id && both.All(one => one.Id.StartsWith("s1:1:", StringComparison.Ordinal)), "two changes have one name, or a passing one is told of for ever"); window.Frame(); Equal(window.Drawn(), "RouteSwitched@10 RouteSwitched@10", "it is not drawn once each");
        // Without a route, as with Jumble on, there is none to change: the next one is learned.
        Goes(0, "", null, "no route"); Goes(5, "", null, "the first one after it"); Goes(1, "RouteSwitched@10", false, "and then a change");
        // Another solve has its own, and what the window waits for is asked later and not lost.
        host.Route = 5; host.Open("s2"); window.Switch(); window.Frame(); Equal(window.Told(), "", "another solve's route is a change"); int asked = host.Routed; host.Route = 1; host.Turn(); window.Frame(busy: true); Equal((window.Told(), host.Routed), ("Committed@1", asked), "a key on its way is not waited for");
        window.Frame(); Equal((window.Told(), host.Routed), ("RouteSwitched@1", asked + 1));
        // The window asks the host for its own number, once a receipt, and never while a key is on its way.
        string live = Repo(K2P2Source + "SolveEventsLive.cs"); Check(Regex.IsMatch(live, @"!seat\.Waits\(\) && _now\.AsksRoute\(\)\s*&& library\.KeyFacts\(seat\.Host, out var facts\) == HostLibrary\.Ok"), "the route is asked otherwise"); Check(live.Contains("_now.Route(facts.Route == 0 ? null : (facts.Route & HostLibrary.RouteDraft) != 0);", StringComparison.Ordinal), "the route is not the host's");
    }

    // Never 5. The host keeps a limited number of receipts, and lets go of the oldest.
    private static void SM02ALostReceiptIsNotPassedOver()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); host.Turn(); window.Frame(); window.Told(); window.Drawn();
        host.Turn("complete"); host.Gone = 3; host.Turn(); window.Frame();
        Equal((window.Told(), window.Drawn(), window.Learned), ("Committed@13 Solved@12", "Committed@13", 2), "the finish whose receipt is lost"); SolveEvent solved = window.All[^1];
        Equal((solved.Of, solved.Id, solved.Receipt), (null, "s1:12:solve.finished", null), "a state is made up for it"); window.Frame(); Equal(window.Drawn(), "Solved@12 gone");
        for (int n = 0; n < 5; n++) { host.Turn(); window.Frame(); } Equal(host.Asked.Count, 2, "the facts are read again without a gap"); Check(!window.Told().Contains("Solved", StringComparison.Ordinal), "it is told again");
        // What cannot be dated is learned, and is no news: here nothing says which action the window saw last.
        (host, window) = K2EvOpen(0); host.Turn("complete"); host.Turn(); host.Gone = 2; window.Frame(); Equal((window.Told(), window.Learned), ("Committed@2", 2)); Equal(window.Events.Facts!.Earned.Count, 1); window.Frame(); Equal(window.Told(), "");
        // A listener of the feed reads on before the stream has the receipt: none is lost, and the later one is first.
        host = new K2EvHost(); host.Open("s1", 10); SessionFeed feed = K2P1Feed(); var events = new SolveEvents(); var told = new List<string>(); events.Happened += all => told.AddRange(all.Select(one => one.Kind + "@" + one.Order));
        bool nests = false; void Take() { string answer = host.Since(feed.Latest); events.Read(answer); feed.Take(answer); }
        feed.Received += _ => { if (nests) { nests = false; Take(); } }; feed.Received += events.Take; Take(); events.Step(1, host, false); host.Turn("colours_restored", 3); host.Turn(); nests = true; Take(); Take(); events.Step(host.Revision, host, false);
        Equal(host.Asked.Count, 1, "nothing was lost, and the facts are read again");
        Equal(string.Join(" ", told.OrderBy(one => one, StringComparer.Ordinal)), "ColoursRestored@11 Committed@11 Committed@12");
        // An answer that does not read takes nothing away.
        events.Read("{\"moment\":"); Equal(told.Count, 3);
    }

    // Never 6, the first half.
    private static void SM02NothingStaysAfterASwitch()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); SolveEvents before = window.Events; host.Turn("complete"); window.Take(); before.Jobs(new[] { new SessionJob("view", 1, "c", "r", null, true) }, _ => TaskState.Ok); host.Open("s2"); window.Switch();
        foreach (FieldInfo field in typeof(SolveEvents).GetFields(BindingFlags.Instance | BindingFlags.NonPublic))
        {
            object? value = field.GetValue(before);
            if (value is Delegate) throw new Exception("somebody still listens to the solve that was left: " + field.Name);
            if (field.Name is "waiting" or "told" or "missing" or "moved" or "jobs") Equal(((System.Collections.IEnumerable)value!).Cast<object>().Count(), 0, field.Name + " stays");
        }
        // Without a picture for long, what waits has an end, and nothing of it is left untold.
        window.Frame(); window.Drawn(); for (int n = 0; n < SolveEvents.Kept + 3; n++) host.Turn(); for (int n = 0; n < 2; n++) window.Take(); Equal(window.Drawn(), "Committed@1 gone Committed@2 gone Committed@3 gone");
    }

    // Never 6, the second half.
    private static void SM02NoFrameWaitsForAReading()
    {
        var host = new K2EvHost(); host.Open("s1", 10); var window = new K2EvWindow(host); for (int n = 0; n < 20; n++) window.Frame(busy: true); Equal(host.Asked.Count, 0, "a reading ends the keys on their way");
        for (int n = 0; n < 20; n++) { if (n == 10) host.Turn(); window.Frame(); } Equal(host.Asked.Count, 1, "the facts are read more than once");
        // One that fails, or that the solve has outrun, waits for the next receipt.
        host.Open("s2", 5); host.Fails = true; window.Switch(); for (int n = 0; n < 20; n++) window.Frame(); Equal(host.Asked.Count, 2, "a reading that fails is asked for in each frame");
        host.Fails = false; host.Meanwhile = () => { host.Meanwhile = null; host.Turn(); }; host.Turn(); for (int n = 0; n < 20; n++) window.Frame(); Equal((host.Asked.Count, window.Learned), (4, 2), "a reading that the solve has outrun");
        // The host is asked about a preview after a change of it, and until it was shown.
        (host, window) = K2EvOpen(); int Asks(int frames, int? id, PreviewStatus? status, HostPreview now) { int asks = 0; for (int n = 0; n < frames; n++) if (window.Events.AsksPreview(id, status, false)) { asks++; window.Events.Preview(now); } return asks; }
        Equal(Asks(9, null, null, K2EvPreview(null)), 0, "without a preview"); Equal(Asks(3, 1, PreviewStatus.Ready, K2EvPreview(7)), 3); Equal(Asks(3, 3, PreviewStatus.Ready, K2EvPreview(null) with { Working = new WordAtWork(7, 1000) }), 3, "a preview that the host still works out"); Equal(Asks(9, 1, PreviewStatus.Ready, K2EvPreview(7, true)), 1); Equal(Asks(9, 1, PreviewStatus.Stale, K2EvPreview(7, true, 7, "stale")), 1); Equal(Asks(9, null, null, K2EvPreview(null, ended: 7, how: "stale")), 1);
        Equal(window.Told(), "PreviewShown@10 PreviewStale@10"); Equal(Asks(SolveEvents.Tries + 5 * SolveEvents.Rarely, 2, PreviewStatus.Ready, K2EvPreview(8)), SolveEvents.Tries + 5, "a preview that no frame shows is asked about in each frame");
        // Its pane was out of sight for long: once it is there, that it was shown is told, and once.
        Equal(Asks(999, 2, PreviewStatus.Ready, K2EvPreview(8, true)), 1); Equal(window.Told(), "PreviewShown@10", "a preview that came on the screen late is never told of");
    }

    // Never 7. The stream has the reader and nothing else, and asks it for the facts alone.
    private static void SM02AnEventChangesNothing()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); host.Turn("complete"); host.Did("orbit.switch"); window.Frame();
        Check(host.Asked.Count > 0 && host.Asked.All(asked => JsonNode.Parse(asked)!["read"]!.GetValue<string>() == "solve.completion"), "the stream asks for something else");
        string model = Repo("tools/looklab/app/Chrome/Model/SolveEvents.cs"), live = Repo(K2P2Source + "SolveEventsLive.cs");
        foreach (string call in new[] { ".Send", ".Run(", ".Invoke(_", "InvokeOn", "Lifecycle(", "UserEvent", ".Cancel(", "ClearPreview", ".Recover", "DllImport" }) Check(!model.Contains(call, StringComparison.Ordinal) && !live.Contains(call, StringComparison.Ordinal), "an event can do more than tell: " + call);
        Sequence(Regex.Matches(live, @"\blibrary\.(\w+)\(").Select(call => call.Groups[1].Value).Distinct().OrderBy(name => name, StringComparer.Ordinal), new[] { "Answer", "KeyFacts", "PreviewState", "SolveRead" }, "the host is asked for something else");
        // A listener that fails keeps nobody else from hearing.
        int heard = 0; window.Events.Happened += _ => throw new InvalidOperationException("a listener"); window.Events.Happened += _ => heard++; int failures = Safe.Failures; host.Turn(); window.Frame(); Equal(heard, 1); Check(Safe.Failures > failures, "the failure is not reported"); Safe.Reset();
    }

    private static void SM02EveryKindNamesItsSource()
    {
        // K0 of the ADR round: seven kinds that parts and styles are built for before anything raises them. They stand at the end, so that no kind from before has another number.
        string[] later = { "shadow.shown", "shadow.kept", "goal.named", "branch.opened", "branch.taken", "branch.dropped", "layer.touched" }, still = Array.Empty<string>(); Equal((int)SolveKind.JobDone, 18); Equal(Enum.GetValues<SolveKind>().Length, 26);
        Sequence(SolveEvents.Sources.Select(one => one.Kind), Enum.GetValues<SolveKind>().OrderBy(kind => Array.IndexOf(SolveEvents.Sources.Select(one => one.Kind).ToArray(), kind)), "a kind is in no list, or in it twice"); Check(SolveEvents.Sources.All(one => one.From.Length > 0), "a kind says nothing of its source");
        Sequence(SolveEvents.Sources.Where(one => one.From == SolveEvents.NoneYet).Select(one => one.Name), still);
        Sequence(SolveEvents.Sources.Where(one => !one.Durable).Select(one => one.Name), new[] { "route.switched", "preview.shown", "preview.dropped", "preview.stale", "command.refused", "job.done" }.Concat(later.Except(new[] { "branch.taken" })));
        // The table of sounds has the same names, with its own rows for commits, jumps, running/faulting jobs and window acts.
        string[] names = SolveEvents.Sources.Select(one => one.Name).ToArray(), heard = SmTable().Events.Select(one => one.Id).ToArray();
        Sequence(names.Except(heard), new[] { "route.switched", "preview.dropped", "preview.stale" }.Concat(later));
        Sequence(heard.Except(names), new[] { "operation.committed", "history.jumped.forward", "job.running", "job.fault", "preview.gone", "steps.ready", "hand.taken", "dial.stop", "turn.settled", "room.changed", "find.opened", "filter.changed", "part.unfolded" });
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); void Is(string told, Action does) { does(); window.Frame(); Equal(window.Told(), told); }
        Is("Committed@11", () => host.Turn()); Is("TurnedBack@12", () => host.Turn(how: "undo")); Is("Redone@13", () => host.Turn(how: "redo")); Is("Jumped@15", () => host.Turn(how: "undo", steps: 2)); Is("Jumped@16", () => host.Turn(row: "session.rollback"));
        Is("LockSet@17", () => host.Did("protection.orbit.set")); Is("LockReleased@18", () => host.Did("protection.orbit.unlock")); foreach (string row in new[] { "orbit.switch", "buffer.assign", "target.current.set" }) Is("StripChanged@" + (host.Order + 1), () => host.Did(row));
        Is("Refused@21", () => host.Did("twist.apply", "refused")); Is("", () => host.Did("twist.apply", "no_effect")); Is("", () => host.Did("protection.orbit.set", "cancelled")); Is("", () => host.Did("jumble.on")); Is("JobDone@22", () => host.Did("operation.preview", "cancelled", 4)); Equal(window.All[^1].Job, new SolveJobEnd("session", 4, "operation.preview", TaskState.Cancelled));
        Is("JobDone@23 Committed@23", () => host.Turn(row: "recording.play", source: "job", job: 5));
        // P3: a goal that is named, and a line that is opened, taken or hidden. One that is shown again is not told of, and neither is the end of a goal.
        foreach (var (row, kind, sent) in new (string, string, object?)[] { ("solve.goal.begin", "GoalNamed", new { name = "ring" }), ("solve.goal.name", "GoalNamed", null), ("session.branch.open", "BranchOpened", null), ("session.branch.take", "BranchTaken", null), ("session.branch.drop", "BranchDropped", new { line = 3, on = true }), ("session.branch.drop", "", new { line = 3, on = false }), ("solve.goal.end", "", null) })
        {
            (K2EvHost lines, K2EvWindow seen) = K2EvOpen(); lines.Did(row, args: sent); seen.Frame(); Equal(seen.Told().Split('@')[0], kind, row);
        }
        SessionJob view = new("view", 9, "c", "r", "filter.preview", true); window.Events.Jobs(Array.Empty<SessionJob>(), _ => TaskState.Ok); window.Events.Jobs(new[] { view }, _ => TaskState.Ok); Equal(window.Told(), ""); window.Events.Jobs(Array.Empty<SessionJob>(), _ => TaskState.Failed); Equal(window.Told(), "JobDone@23"); Equal(window.All[^1].Job, new SolveJobEnd("view", 9, "filter.preview", TaskState.Failed));
        // A preview that is committed is no dropped one, and neither is told of one that no frame showed.
        window.Events.Preview(K2EvPreview(3)); window.Events.Preview(K2EvPreview(null, ended: 3, how: "dropped")); Equal(window.Told(), ""); window.Events.Preview(K2EvPreview(4, true)); window.Events.Preview(K2EvPreview(4, true)); window.Events.Preview(K2EvPreview(6)); window.Events.Preview(K2EvPreview(6, true)); Equal(window.Told(), "PreviewShown@23 PreviewDropped@23 PreviewShown@23");
        host.Turn(preview: 6); window.Frame(); window.Events.Preview(K2EvPreview(8)); Equal(window.Told(), "Committed@24", "a committed preview is dropped");
        // Next becomes the Target by its own row, and by no other: a press on the strip names another one.
        Is("NextActivated@25", () => host.Did("target.next.activate"));
        // A row of a layer locks or lets go by what was sent with it, and an open layer that is made or named does neither.
        long at = host.Order; void Layer(string told, string row, object args) { at++; Is(told.Length == 0 ? "" : $"{told}@{at}", () => host.Did("protection.layer." + row, args: args)); }
        Layer("LockSet", "save", new { name = "Ring", on = true }); Layer("", "save", new { name = "Ring", on = false }); Layer("LockReleased", "save", new { name = "Ring", on = true, confirm = true }); Layer("LockSet", "switch", new { on = true }); Layer("LockReleased", "switch", new { on = false, confirm = true }); Layer("LockReleased", "switch", new { on = false }); Layer("LockReleased", "remove", new { confirm = true });
        Is("", () => host.Did("protection.layer.switch", "cancelled", args: new { on = true }));
        // The host's result of a preview that stands says that a closed layer holds what it would move. It is told once, and of no other preview.
        window.Events.Touched(6); window.Events.Preview(K2EvPreview(9, true)); window.Events.Touched(8); window.Events.Touched(9); window.Events.Touched(9); Equal(window.Told(), $"PreviewShown@{at} LayerTouched@{at}"); Equal(window.All[^1].Preview, (ulong?)9);
    }

    private static void SM02APictureComesLaterThanASound()
    {
        (K2EvHost host, K2EvWindow window) = K2EvOpen(); ulong before = host.Revision; host.Turn("complete"); window.Frame(before); Equal((window.Told(), window.Drawn()), ("Committed@11 Solved@11", ""), "the picture before it has it"); window.Frame(before); Equal(window.Drawn(), "");
        window.Frame(); Equal(window.Drawn(), "Committed@11 Solved@11"); window.Frame(); Equal(window.Drawn(), "");
        // Nobody who asks for the picture: nothing waits. Who asks later is told of nothing that was before.
        host.Open("s2"); window.Switch(); var quiet = new SolveEvents(host.Session, host.EpochText); foreach (CommandReceipt receipt in CommandReceipt.Read(host.Since(0))) quiet.Take(receipt); host.Turn(); quiet.Take(CommandReceipt.Read(host.Since(0))[^1]); int late = 0; quiet.Shown += (_, _) => late++; quiet.Step(host.Revision, host, true); Equal(late, 0);
    }

    // The answers of the real host for a solve that is mixed, stopped and dropped (mixed_answers.rs), and its reading (readings/tests.rs).
    private static void SM02TheHostsOwnAnswers()
    {
        foreach (var (name, expected) in new[] { ("mixed", "JobDone PreviewShown Committed"), ("stopped when shown", "JobDone PreviewShown PreviewDropped"), ("stopped at work", "JobDone") })
        {
            SessionFeed feed = K2P1Feed(); var events = new SolveEvents("one session", "1"); var told = new List<SolveEvent>(); var drawn = new List<string>(); feed.Received += events.Take; events.Happened += told.AddRange; events.Shown += (one, stands) => drawn.Add(one.Kind + (stands ? "" : " gone"));
            foreach (JsonNode? step in JsonNode.Parse(Read("tests/host_mixed_answers.json"))![name]!.AsArray())
            {
                string receipts = step!["receipts"]!.ToJsonString(); events.Read(receipts); feed.Take(receipts); events.Step(feed.Last!.EngineRevision, new K2EvHost { Fails = true }, false);
                events.Preview(HostPreview.Read(step["state"]!.ToJsonString()) ?? throw new Exception("the preview does not read"));
            }
            events.Step(feed.Last!.EngineRevision, new K2EvHost { Fails = true }, false);
            Equal(string.Join(" ", told.Select(one => one.Kind)), expected, name); Equal(string.Join(" ", drawn.Order()), string.Join(" ", expected.Split(' ').Order()), name + ", drawn");
            Check(told.All(one => one.Of is { Session: "one session", Mode: "jumble_off", Digest.Length: 64 } && one.Order > 0 && one.Revision > 0), name + ": an event does not say where it is from");
        }
        // The mix is one commit, of the action that the host counts as the third.
        (string asked, SolveMoment present, string answer) = K2ReadCase("completion"); var request = new SolveRequest<SolveFacts>(asked, SolveFacts.Request.Value); JsonNode mine = JsonNode.Parse(SolveFacts.Request.Json)!, its = JsonNode.Parse(asked)!; mine["limit"] = its["limit"]!.DeepClone(); Check(JsonNode.DeepEquals(mine, its), "the window asks in another form");
        SolveFacts facts = ((SolveTold<SolveFacts>)request.Read(answer, present)).Value; Equal((facts.Entry, facts.Start, facts.Practice, facts.Complete, facts.Colours, facts.Left, facts.Earned.Count), (0L, "home", false, (bool?)false, (bool?)false, (long?)8892, 0));
        // No kept answer has a moment, so the names are held to the host's source.
        string layer = Repo("rust/c600-command/src/layer/completion.rs"), results = Repo("renderer/bridge/host/src/results.rs").Split("pub(crate) fn moment_json(")[1].Split("\n}")[0];
        Sequence(Regex.Matches(layer, "MomentKind::(\\w+)(?: \\{ \\.\\. \\})? => \"(\\w+)\"").Select(name => name.Groups[1].Value + " " + name.Groups[2].Value), new[] { "PiecePlaced piece_placed", "OrbitFinished orbit_finished", "ColoursRestored colours_restored", "Complete complete", "BlockJoined block_joined" }, "the host names a moment otherwise"); Sequence(Regex.Matches(results, "\\(\"(\\w+)\",").Select(field => field.Groups[1].Value), new[] { "moment", "entry", "left", "orbit", "block" });
    }

    // One place makes the events and lets go of them, at every switch. The step of the window serves no switch.
    private static void SM02TheWindowMakesOneForEachSolve()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), live = Repo(K2P2Source + "SolveEventsLive.cs"); string Body(string text, string head) => text.Split(head)[1].Split("\n    }")[0];
        Check(Body(adapter, "private void Clear(AdapterSeat seat, SessionLifecycle lifecycle)").Contains("Events.Drop(lifecycle.Open.Opening);", StringComparison.Ordinal), "a switch keeps the events of the solve before");
        Check(Regex.IsMatch(Body(adapter, "public bool Follows(string? receipts)"), @"Events\.Read\(receipts\);\s*var switched = lifecycle\.Follows\("), "the moments of the receipts are not read"); Check(Body(adapter, "private void LetGo()").Contains("Events.Detach();", StringComparison.Ordinal) && Body(live, "public void Detach()").Contains("seat.Feed.Received -= Take;", StringComparison.Ordinal), "the window's end leaves the stream at the feed");
        Check(Body(live, "public void Drop(SolveOpening next)").Contains("Go(_now.After(next.Session, next.Epoch));", StringComparison.Ordinal) && Regex.IsMatch(Body(live, "public void Read(string? receipts)"), @"Go\(_now\.AfterReset\(receipts\)\);\s*_now\.Read\(receipts\);"), "the window has another rule of what makes new events");
        // Its start lets go of every listener, so the private record listens after every package has its seat: before, no unit told that a preview was seen.
        Check(Regex.IsMatch(Repo(K2P2Source + "Shell.Results.cs"), @"adapter\.Attach\(seat\)\);\s*ListenEvidence\(\);") && !Body(Repo(K2P2Source + "Shell.Evidence.cs"), "private void BeginEvidence(HostLibrary library)").Contains("Begins(", StringComparison.Ordinal), "the private record listens before the start lets go of its listeners");
        // What else it does is the opening of the last solve at a plain start, which comes after the step of every package.
        Check(Regex.IsMatch(adapter, @"void IShellAdapter\.Step\(ulong adopted\)\s*\{\s*Events\.Step\(adopted\);[^;{}]*\{\s*Callable\.From\(OpensLast\)\.CallDeferred\(\);\s*\}\s*\}") && adapter.Split("Step(ulong ").Length == 2, "the lifecycle does more in a frame than tell the stream of it");
        Sequence(Directory.GetFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories).Where(file => Regex.IsMatch(File.ReadAllText(file), @"new SolveEvents\(|SolveEvents\??\s+\w+\s*=\s*new\(|\.After(Reset)?\((next|receipts)")).Select(Path.GetFileName), new[] { "SolveEventsLive.cs" }, "another place makes events");
    }
}
