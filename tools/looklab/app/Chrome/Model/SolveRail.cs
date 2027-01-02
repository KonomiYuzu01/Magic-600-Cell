using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Magic600.Chrome;

// K2 gap package 5: what the one orbit rail draws and what a press on it comes to. The sample and the open solve each give a
// source; the drawing (OrbitRail) is the same for both. This file draws nothing and calls no host.

// The question over a press, in one line, with its two answers. Keep is what the second one leaves.
public sealed record RailQuestion(int Orbit, string Words, string Yes, string No, string Keep);

// What a press on a cell came to: nothing more; the cell of the working orbit, which may open in place; or the row
// orbit.switch, which the rail itself raises (the sample).
public enum RailPress { Done, Open, Switch }

public interface IRailSource
{
    event Action? Changed;
    // The sample, or null for a live solve. Only the sample opens a cell and has the words of its demo state.
    SolvingDemo? Sample => null;
    OrbitAtlas Atlas { get; }
    IReadOnlyList<RailCell> Cells(bool byId);
    // How the cells stand where they are not as of now, or null; and whether they are of the state before.
    string? Note => null;
    bool Earlier => false;
    // Whether the lower part of a cell is its lock.
    bool Locks => false;
    // Whether the cells have their locks alone, since Jumble is on: no numbers, no working orbit and no page.
    bool Off => false;
    // The working orbit that became finished in this solve, and the line that says so.
    int? Finished => null;
    string FinishedWords => "";
    RailQuestion? Question { get; }
    RailPress Press(int orbit);
    void Lock(int orbit) { }
    // The answer to the question: the orbit that the rail then raises orbit.switch for, or null.
    int? Answer(bool yes);
    // The hover text and the words of a cell; null leaves them to the rail, which has the sample's. mark: over the lock.
    string? Tip(int orbit, bool mark) => null;
    string? Words(RailCell cell) => null;
    // Q3.1: how far the working orbit is, for the words below the cells ("O33: 4 of 120 home"), or null.
    string? BarSummary() => null;
    // Raised where a press of the rail switched the orbit, by a rail that sends the switch itself.
    event Action? Switched { add { } remove { } }
    // Raised where a press was on a lock that holds only a part of its orbit: the layers that hold it are the locks' own.
    event Action? Layers { add { } remove { } }
}

// The demo session behind the rail, with the question that it always had (OrbitGate).
public sealed class SampleRail : IRailSource
{
    private readonly SolvingDemo demo;
    private readonly OrbitGate gate;
    // The gate is made first: it closes its question before the rail draws the change.
    public SampleRail(SolvingDemo demo) { this.demo = demo; gate = new OrbitGate(demo); }

    public event Action? Changed { add => demo.Changed += value; remove => demo.Changed -= value; }
    public SolvingDemo? Sample => demo;
    public OrbitAtlas Atlas => demo.Atlas;
    public IReadOnlyList<RailCell> Cells(bool byId) => OrbitRailModel.Cells(demo.State, byId);
    public RailQuestion? Question => gate.Asking is { } orbit ? new(orbit, gate.Question, "Confirm", "Cancel", "Keep the working orbit") : null;

    public RailPress Press(int orbit)
    {
        if (orbit == demo.State.Orbit) { gate.Decline(); return RailPress.Open; }
        return gate.Ask(orbit) ? RailPress.Done : RailPress.Switch;
    }

    public int? Answer(bool yes) { if (yes) return gate.Confirm(); gate.Decline(); return null; }

    public string? BarSummary()
    {
        SolvingState s = demo.State; OrbitFacts f = s.Atlas.Orbits[s.Orbit]; OrbitResidual r = s.Residuals[s.Orbit];
        if (r.NotHome is not { } away) return null;
        int home = Math.Max(0, f.Pieces - away);
        return $"{OrbitAtlas.Name(s.Orbit)}: {(away == 0 ? $"finished, {f.Pieces} home" : $"{home} of {f.Pieces} home")}";
    }
}

// What the host counts of one orbit, and of all 35 (solve.completion): null where it does not know them now. Solved is the
// host's own word, every piece of the orbit home.
public sealed record OrbitCount(int Pieces, int Home, bool Solved);
public sealed record SolveCounts(IReadOnlyList<OrbitCount>? Orbits);

// The orbit that is worked on, which of its roles are named, the locked orbits, and the orbit of the piece that the solver keeps for
// afterwards, Next (solve.roles).
public sealed record SolveRoles(int? Orbit, bool Target, bool BufferA, bool BufferB, IReadOnlyList<int> Locked, int? Next = null)
{
    // What a switch to another orbit lets go, in the words that the host has for it after the switch (filters.rs), or null.
    public string? LetGo()
    {
        string[] roles = new[] { Target ? "the Target" : null, BufferA ? "buffer A" : null, BufferB ? "buffer B" : null }.OfType<string>().ToArray();
        return roles.Length == 0 ? null : roles.Length == 1 ? $"Let go: {roles[0]}. Undo brings it back." : $"Let go: {string.Join(", ", roles[..^1])} and {roles[^1]}. Undo brings them back.";
    }
}

public static class SolveRailRequests
{
    // No page of the pieces that are left: the counts of the orbits come with every answer.
    public static readonly SolveRequest<SolveCounts> Counts = new("""{"read":"solve.completion","limit":0,"after":null,"at":null}""", root =>
    {
        JsonElement facts = root.GetProperty("value").GetProperty("facts");
        if (facts.ValueKind == JsonValueKind.Null) return new SolveCounts(null);
        OrbitCount[] orbits = facts.GetProperty("orbits").EnumerateArray().Select((row, at) =>
        {
            int pieces = row.GetProperty("pieces").GetInt32(), home = row.GetProperty("home").GetInt32(); bool solved = row.GetProperty("solved").GetBoolean();
            int away = new[] { "moved", "turned", "off_lattice" }.Sum(field => row.GetProperty(field).GetInt32());
            if (row.GetProperty("orbit").GetInt32() != at || home < 0 || away < 0 || home + away != pieces || solved != (away == 0)) throw J.Error("orbits", "a count contradicts itself");
            return new OrbitCount(pieces, home, solved);
        }).ToArray();
        return orbits.Length == OrbitAtlas.Count ? new SolveCounts(orbits) : throw J.Error("orbits", "35 orbits required");
    });

    public static readonly SolveRequest<SolveRoles> Roles = new("""{"read":"solve.roles"}""", root =>
    {
        JsonElement value = root.GetProperty("value"), buffers = value.GetProperty("buffers"), orbit = value.GetProperty("orbit");
        static bool Named(JsonElement of, string role) => of.GetProperty(role).ValueKind != JsonValueKind.Null;
        static int Orbit(JsonElement of) => of.GetInt32() is >= 0 and < OrbitAtlas.Count and int id ? id : throw J.Error("orbit", "no orbit has this number");
        return new SolveRoles(orbit.ValueKind == JsonValueKind.Null ? null : Orbit(orbit), Named(value, "target"), Named(buffers, "a"), Named(buffers, "b"), value.GetProperty("locked").EnumerateArray().Select(Orbit).ToArray(),
            value.TryGetProperty("next", out JsonElement next) && next.ValueKind != JsonValueKind.Null ? Orbit(next.GetProperty("orbit")) : null);
    });
}

// The shell behind the rail: Prepare answers the keys on their way and gives why that failed; Send sends a row for the
// solver's press, confirms: their second one; Say puts a refusal on the status line.
public interface IRailHost : ISolveReader
{
    string? Prepare();
    SentCall Send(string row, string args, bool confirms);
    void Say(string row, string why);
    // What a row that ran has to say.
    void Tell(string row, string words) => Say(row, words);
}

// The rail of the open solve. Its numbers are the host's of one moment. After a change they are shown as the earlier state's
// until the next reading; another solve, or a reading that failed, leaves nothing of them. The order is the setting's alone,
// Next is the solver's own, and nothing is sent without a press.
public sealed class SolveRail : IRailSource
{
    public const string SwitchRow = "orbit.switch", LockRow = BlockKeys.OrbitSetRow, UnlockRow = BlockKeys.OrbitUnlockRow;
    public const string NotRead = "not read yet", NotKnown = "not known", EarlierState = "earlier state", JumbleOff = "off while Jumble is on", Moved = "the solve changed meanwhile; press again";
    // The palette's protection.pick.set draws a mark on pieces. "Locked" is the word of what refuses a commit.
    public const string MarkWords = """
        {"labels": {"protection.pick.set": "Mark piece"},
         "help": {"protection.pick.set": "Draws a mark on the picked piece. Argument: orbit, position, identity or block; clear takes every mark away. A mark holds back only a repair that would move it. Lock orbit holds back every commit."}}
        """;

    private readonly IRailHost host;
    private readonly SolveOne<SolveCounts> counts = new(SolveRailRequests.Counts);
    private readonly SolveOne<SolveRoles> roles = new(SolveRailRequests.Roles);
    private SolveMoment? present;
    // The question: the orbit, and the row that a yes sends.
    private (int Orbit, string Row, string Words)? asked;
    // The working orbit that the last exact answers showed unfinished, and the one that became finished since.
    private int? unfinished, finished;
    // The orbits that a commit finished, as the host told of them, the newest last, each with the opening that it is of. They stand
    // until they are locked or the solver works on another orbit.
    private readonly List<(string? Opening, int Orbit)> told = new();
    // The working orbit by the last reading or switch, or null where an undo or a redo may have changed it since.
    private int? works;

    public SolveRail(OrbitAtlas atlas, IRailHost host) => (Atlas, this.host) = (atlas, host);

    public event Action? Changed, Switched, Layers;
    // Whether layers hold a part of this orbit, by the plan's tiles (OrbitPlan.Tile). The host's list of locked orbits has the whole ones only.
    public Func<int, bool>? Partly { get; set; }
    public OrbitAtlas Atlas { get; }
    public bool Locks => true;
    public int? Finished => Due ? null : finished;
    public string FinishedWords => Finished is { } orbit ? OrbitAtlas.Name(orbit) + " is finished" : "";
    // The orbit that a typed row names, as O07, or null.
    public static int? Named(string? argument) => Enumerable.Range(0, OrbitAtlas.Count).Where(id => OrbitAtlas.Name(id) == argument).Select(id => (int?)id).FirstOrDefault();
    // The counts and the working orbit belong to the puzzle without Jumble. The locks are the session's, and the layer opens them in
    // both (roles.rs, roles_gate), so with Jumble on the rail has them alone.
    public bool Off => present is { Mode: not "jumble_off" };
    public bool Due => roles.Wants || !Off && counts.Wants;
    public bool Earlier => roles.Wants && roles.Shown != null || !Off && counts.Wants && counts.Shown != null;
    public string? Note => Off ? JumbleOff : Earlier ? EarlierState : Missing;
    private IReadOnlyList<OrbitCount>? Known => Off || roles.Shown == null ? null : counts.Shown?.Orbits;
    // Why there are no numbers, or null where there are.
    private string? Missing => present == null && roles.Untold == null ? SessionRows.NoSession : roles.Shown == null ? roles.Untold?.Why ?? NotRead : counts.Shown == null ? counts.Untold?.Why ?? NotRead : counts.Shown.Orbits == null ? NotKnown : null;

    // A receipt says where the solve stands. What changed nothing leaves the numbers and the question; what moved no piece
    // leaves the counts, which are the state's.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        // The strip's Clear is a switch to the orbit that the solver works on already.
        if (receipt is { Row: SwitchRow, Outcome: CommandOutcome.Committed }) { int? to = SwitchedTo(receipt.Args); if (to == null || to != works) told.Clear(); works = to; }
        else if (receipt.Way is HistoryWay.Undo or HistoryWay.Redo) works = null;
        if (now != null && now == was) return;
        if (now == null || now.Opening != was?.Opening || now.Mode != was.Mode) Forget();
        else
        {
            roles.Due();
            if ((now.Epoch, now.Identity, now.State, now.Digest) != (was.Epoch, was.Identity, was.State, was.Digest) || counts.Shown?.Orbits == null) counts.Due();
        }
        (present, asked) = (now, null);
        if (now == null) { var why = new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable); counts.Fail(why); roles.Fail(why); }
        Safe.Raise(Changed);
    }

    private static int? SwitchedTo(string? args) => args == null ? null : (int?)JsonNode.Parse(args)?["orbit"];

    // The host told of an orbit that a commit finished (SolveEvents). at is where the solve stood then, or null where only a later
    // reading said it. It may come before the receipt's own Take, or after the numbers were read.
    public void Done(SolveMoment? at, int orbit)
    {
        told.Add(((at ?? present)?.Opening, orbit));
        if (Off || Due || present == null) return;
        Finish();
        Safe.Raise(Changed);
    }

    // Why one of the rail's rows cannot run now, or null: the window, the palette and the keys ask here.
    public string? Why(string command, string? argument) => present == null ? SessionRows.NoSession : command == SolveStrip.TargetRow ? null
        : command == SwitchRow && Off ? JumbleOff : Named(argument) is null ? BlockKeys.BadOrbit : null;

    public void Close() { Forget(); told.Clear(); Safe.Raise(Changed); }

    private void Forget() { (present, asked, unfinished, finished, works) = (null, null, null, null, null); counts.Forget(); roles.Forget(); }

    // Once a frame, after it was drawn: at most one reading, only after a change, and none while the rail is out of sight
    // (seen), a turn moves or a key is on its way (waits).
    public void Step(bool seen, bool waits)
    {
        if (!seen || waits || !Due || present is not { } at) return;
        Reads(at);
    }

    // One reading, by a frame or by a press, and all that follows from it.
    private void Reads(SolveMoment at)
    {
        bool changed = roles.Wants ? roles.Step(host, at) : counts.Step(host, at);
        if (!roles.Wants && roles.Shown is { } read) works = read.Orbit;
        if (!Due && present == at) { Finish(); changed = true; }
        if (changed) Safe.Raise(Changed);
    }

    // The working orbit becomes finished between two exact answers. One that was finished when the solver came to it does not. After
    // it comes the newest orbit that the host told of and that the counts still have as finished.
    private void Finish()
    {
        if (roles.Shown is not { } now || Known is not { } known) { finished = null; return; }
        told.RemoveAll(one => one.Opening != present?.Opening || now.Locked.Contains(one.Orbit));
        int? own = now.Orbit is { } orbit && known[orbit].Solved && !now.Locked.Contains(orbit) && (unfinished == orbit || finished == orbit) ? orbit : null;
        unfinished = now.Orbit is { } works && !known[works].Solved ? works : null;
        finished = own ?? told.Where(one => known[one.Orbit].Solved).Select(one => (int?)one.Orbit).LastOrDefault();
    }

    public IReadOnlyList<RailCell> Cells(bool byId)
    {
        SolveRoles? now = roles.Shown; IReadOnlyList<OrbitCount>? known = Known;
        return OrbitRailModel.Order(Atlas, byId).Select(orbit =>
        {
            OrbitCount? count = known?[orbit]; ProtectionKinds held = now?.Locked.Contains(orbit) == true ? ProtectionKinds.Orbit : ProtectionKinds.None;
            OrbitLock stands = now != null && held == ProtectionKinds.None && Partly?.Invoke(orbit) == true ? OrbitLock.Partial : Protections.Lock(held);
            return new RailCell(orbit, OrbitAtlas.Name(orbit), Atlas.Orbits[orbit].Orientation, count == null ? null : (double)(count.Pieces - count.Home) / count.Pieces, count?.Solved == true,
                stands, !Off && now?.Orbit == orbit, !Off && now?.Next == orbit, count == null ? "unknown_frame" : count.Solved ? "solved" : "open", held);
        }).ToArray();
    }

    // At most two lines: how far the orbit is, and what it is now or what a press does.
    public string? Tip(int orbit, bool mark)
    {
        string name = OrbitAtlas.Name(orbit); SolveRoles? now = roles.Shown; OrbitCount? count = Known?[orbit]; bool held = now?.Locked.Contains(orbit) == true;
        static string N(int number) => number.ToString("N0", CultureInfo.InvariantCulture);
        string far = Off ? JumbleOff : count == null ? Missing ?? NotKnown : count.Solved ? $"finished, {N(count.Pieces)} home" : $"{N(count.Home)} of {N(count.Pieces)} home";
        bool here = !Off && now?.Orbit == orbit, partly = now != null && !held && Partly?.Invoke(orbit) == true;
        string[] stands = new[] { here ? "you work here" : null, held ? "locked" : partly ? "part locked" : null, !Off && now?.Next == orbit ? "your Next is here" : null, here ? "press: what is left" : Off ? "its lock works" : null }.OfType<string>().ToArray();
        string line = $"{name} · {far}{(Earlier ? " · " + EarlierState : "")}";
        return now == null ? line : line + "\n" + (mark ? partly ? "Press: the locks that hold a part of it" : $"Press: {(held ? "unlock" : "lock")} {name}" : stands.Length > 0 ? string.Join(" · ", stands) : "Press: work here");
    }

    public string? Words(RailCell cell) => Tip(cell.Orbit, false)!.Replace("\n", " · ", StringComparison.Ordinal);

    public string? BarSummary()
    {
        if (Off || roles.Shown?.Orbit is not { } orbit || Known is not { } known) return null;
        OrbitCount count = known[orbit];
        static string N(int number) => number.ToString("N0", CultureInfo.InvariantCulture);
        return $"{OrbitAtlas.Name(orbit)}: {(count.Solved ? $"finished, {N(count.Pieces)} home" : $"{N(count.Home)} of {N(count.Pieces)} home")}";
    }

    public RailQuestion? Question => asked is not var (orbit, row, words) ? null
        : row == SwitchRow ? new(orbit, words, "Switch", "Stay", "Keep the working orbit") : new(orbit, words, "Unlock", "Cancel", "Leave the lock as it is");

    // A press on a cell. What a switch lets go is asked first; the working orbit itself sends nothing.
    public RailPress Press(int orbit)
    {
        if (Settled(SwitchRow) is not { } now) return RailPress.Done;
        if (now.Orbit == orbit) { Ask(null); return RailPress.Open; }
        if (now.LetGo() is { } goes) Ask((orbit, SwitchRow, $"Switch to {OrbitAtlas.Name(orbit)}? {goes}"));
        else Send(SwitchRow, orbit, now);
        return RailPress.Done;
    }

    // A press on the lock of a cell, which does the other of what is there now, or a row that says which one it wants. It closes at once; only what
    // opens is asked first. Where layers hold a part of the orbit, the press leads to them.
    public void Lock(int orbit) => Lock(orbit, null);
    public void Lock(int orbit, bool? closes)
    {
        if (Settled(closes == false ? UnlockRow : LockRow) is not { } now) return;
        string name = OrbitAtlas.Name(orbit); bool held = now.Locked.Contains(orbit);
        if (closes == held) { Ask(null); host.Say(held ? LockRow : UnlockRow, name + (held ? " is already locked" : " is not locked")); }
        else if (held) Ask((orbit, UnlockRow, $"Unlock {name}? Commits can move it again."));
        else
        {
            Ask(null);
            if (closes == null && Partly?.Invoke(orbit) == true) Safe.Raise(Layers); else Send(LockRow, orbit, now);
        }
    }

    // The answer is to what was asked: a solve that changed meanwhile took the question away, and then nothing is sent.
    public int? Answer(bool yes)
    {
        if (asked is not { } question) return null;
        if (yes && Settled(question.Row) is { } now)
        {
            if (asked == question) { Ask(null); Send(question.Row, question.Orbit, now); }
            else host.Say(question.Row, Moved);
        }
        else Ask(null);
        return null;
    }

    private void Ask((int, string, string)? question) { asked = question; Safe.Raise(Changed); }

    // The keys on their way come first, and then the roles as they stand: a press or an answer is for the solve that the
    // solver saw, and not for one that opened meanwhile. Null: why was said, and nothing is to be sent.
    private SolveRoles? Settled(string row)
    {
        string? opening = present?.Opening, why = host.Prepare();
        bool off = Off && row == SwitchRow;
        if (why == null && present?.Opening == opening && !off && roles.Wants && present is { } at) { Reads(at); if (roles.Wants) why = Moved; }
        why = present?.Opening != opening ? SessionRows.OtherSession : off ? JumbleOff : present == null ? SessionRows.NoSession : why ?? (roles.Shown == null ? roles.Untold?.Why ?? NotRead : null);
        if (why == null) return roles.Shown;
        host.Say(row, why);
        return null;
    }

    // A lock sends the whole list that the host told for this moment, with this orbit. It never confirms, so the layer refuses
    // a list that would open another orbit.
    private void Send(string row, int orbit, SolveRoles now)
    {
        string args = row == LockRow ? $"{{\"orbits\":[{string.Join(",", now.Locked.Append(orbit).Distinct().Order())}]}}" : row == UnlockRow ? $"{{\"orbit\":{orbit},\"confirm\":true}}" : $"{{\"orbit\":{orbit}}}";
        SentCall sent = host.Send(row, args, row == UnlockRow);
        // A receipt says its own refusal.
        string? not = SolveHistory.NotRun(sent);
        if (not != null) { if (sent.Receipt is null) host.Say(row, not); }
        else if (row == SwitchRow) Safe.Raise(Switched);
    }
}
