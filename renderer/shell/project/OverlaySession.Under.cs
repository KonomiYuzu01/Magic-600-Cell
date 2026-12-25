using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// A step of the session under kept changes (K2 C2). The session's own change goes back or forth only from the file that its
/// step left, so what was kept over that is set aside, the step is made, and what was kept is written again. The host has no
/// call that does this in one write. Until the second write is done, the kept changes stand in this window as not kept, with
/// their values: when the step does not end, or that write fails, the list has them, the window says so, and Keep writes them.
/// </summary>
public sealed partial class OverlaySession
{
    // The step on its way: what was set aside for it, the job that it runs as once that is known, and its receipt, when that
    // came before the number did.
    private sealed class Crossing(string way, IReadOnlyDictionary<string, string?> kept, IReadOnlyDictionary<string, string?> left)
    {
        public string Way { get; } = way;
        public IReadOnlyDictionary<string, string?> Kept { get; } = kept;
        // What the file has at those places since the first write.
        public IReadOnlyDictionary<string, string?> Left { get; } = left;
        public OwnChange[] Changes { get; set; } = Array.Empty<OwnChange>();
        public ulong? Job { get; set; }
        public CommandReceipt? Receipt { get; set; }
    }

    private Crossing? _crossing;
    // What the solver's file had and has no more, since a step went under it: by its place, null where it had no entry. It
    // lies over whatever the host has in force, until the file has it again, it is put back, or another hand changes it.
    private readonly SortedDictionary<string, string?> _aside = new(StringComparer.Ordinal);

    private string? Across(string way, UserEvent? asked, string args)
    {
        int session = _session;
        // A step of the window's that an earlier session's change came with has no file any more.
        JsonObject? Wanted() => way == UndoRow ? _marks[_mark].To : Beyond(way) is { } next ? _marks.GetValueOrDefault(next)?.From : null;
        bool Over() => asked != null && _crossing == null && Waiting == null && _file != null && Wanted() is { } wanted && !JsonNode.DeepEquals(wanted, _file);
        if (Over()) Follow(null, again: false);
        if (session != _session) return SessionRows.OtherSession;
        if (!Over()) return _window!.Send(way, args, asked).Why;
        JsonObject wants = Wanted()!; SortedDictionary<string, string> had = Entries(_file), left = Entries(wants);
        if (Write((JsonObject)wants.DeepClone()) is { Laid: null, Why: var refused }) return refused;
        string[] places = had.Keys.Union(left.Keys).Where(place => had.GetValueOrDefault(place) != left.GetValueOrDefault(place)).ToArray();
        IReadOnlyDictionary<string, string?> At(SortedDictionary<string, string> file) => places.ToDictionary(place => place, place => file.GetValueOrDefault(place), StringComparer.Ordinal);
        var crossing = _crossing = new Crossing(way, At(had), At(left));
        foreach (var (place, value) in crossing.Kept) _aside[place] = value;
        Follow(null, again: false);
        crossing.Changes = Own().Where(change => !change.Kept && change.Covers.Any(crossing.Kept.ContainsKey)).ToArray();
        // The step is the earlier session's: it is not sent to the next one.
        if (session != _session) return OwnChanges.NotKeptLine(crossing.Changes, SessionRows.OtherSession);
        SentCall sent = _window!.Send(way, args, asked);
        // Another session came meanwhile, and said so.
        if (_crossing != crossing) return null;
        crossing.Job = sent.Job;
        return sent.State == SentState.Running ? OwnChanges.NotKeptLine(crossing.Changes, StillRuns(crossing))
            : sent.State == SentState.NotSent ? Crossed(true, sent.Why).Why : Crossed(Known(crossing.Receipt), null).Why;
    }

    private static bool Known(CommandReceipt? receipt) => receipt is { Outcome: not CommandOutcome.Unknown };
    private string StillRuns(Crossing crossing) => _registry!.Commands[crossing.Way].Label + " is still running";

    // The step has ended. Where it is known how, what was set aside is written again over the file as it is now, but not over
    // what another program has written there meanwhile; where it is not, or no receipt came, nothing further is done with the
    // file. What there is to say, and the changes that were written.
    private (string? Why, OwnChange[] Kept) Crossed(bool known, string? refused)
    {
        Crossing crossing = _crossing!; string? late = null; string[] written = Array.Empty<string>();
        string[] Held() => crossing.Kept.Keys.Where(_aside.ContainsKey).ToArray();
        OwnChange[] Of(string[] places) => crossing.Changes.Where(change => change.Covers.Any(places.Contains)).ToArray();
        int session = _session;
        if (known) { Follow(null, again: false); known = session == _session; }
        if (known && Held() is { Length: > 0 } held && (late = _file == null ? UnreadableLine : Waiting is { } waits ? WaitingLine(waits, null) : null) == null)
        {
            // The host says that the file is as the session's last change left it, or the place is still as the first write left it.
            SortedDictionary<string, string> file = Entries(_file); bool whole = InFile(_word);
            string[] ours = held.Where(place => whole || file.GetValueOrDefault(place) == crossing.Left[place]).ToArray(); OverlayLaid? laid = null;
            if (ours.Length > 0)
            {
                var again = (JsonObject)_file!.DeepClone();
                foreach (string place in ours) Put(again, place, crossing.Kept[place]);
                (laid, late) = Write(again);
            }
            if (laid != null)
            {
                foreach (string place in written = ours) _aside.Remove(place);
                _window!.Tracker.Record();
                StandOver();
            }
            if (ours.Length < held.Length) late ??= OwnChanges.Theirs;
        }
        _crossing = null;
        Follow(null, again: false);
        OwnChange[] lost = Of(Held());
        return (lost.Length == 0 ? refused ?? late : OwnChanges.NotKeptLine(lost, refused ?? late), Of(written).Except(lost).ToArray());
    }

    // A receipt while a step is on its way: before the step's number is known it can only be its own, and later the number says.
    private void Came(CommandReceipt receipt)
    {
        if (_crossing is not { } crossing) return;
        if (crossing.Job is not { } job) { if (receipt.Source == "invoke" && receipt.Row == crossing.Way) crossing.Receipt = receipt; return; }
        if (receipt.Job != job) return;
        (string? why, OwnChange[] kept) = Crossed(Known(receipt), null);
        if (why != null || kept.Length > 0) _window!.Say(why ?? OwnChanges.KeptLine(kept), why != null);
    }

    // The list of the jobs comes after the receipts: a step that it no longer has, and that had none, gets none.
    private void JobsChanged()
    {
        if (_crossing is not { Job: { } job } || Runs(job)) return;
        if (Crossed(false, null).Why is { } why) _window!.Say(why, true);
    }

    private bool Runs(ulong job) => _window!.Feed.Jobs.Live.Any(live => live.Owner == "session" && live.Job == job);

    // ----- what was set aside, over what the host has in force -----

    private OverlayLaid Here()
    {
        OverlayLaid laid = InForce!;
        if (_aside.Count == 0) return laid;
        var layouts = new JsonArray(); string[] own = _aside.Keys.Where(place => place.StartsWith("layouts.", StringComparison.Ordinal)).Select(place => place["layouts.".Length..]).ToArray();
        foreach (string id in laid.Layouts.Order.Union(own))
            if ((_aside.TryGetValue("layouts." + id, out string? text) ? text ?? LayoutOf(_shippedLayouts!, id) : LayoutOf(laid.Layouts, id)) is { } stands) layouts.Add(JsonNode.Parse(stands));
        var rows = new JsonArray();
        foreach (string place in _aside.Keys.Where(place => place.StartsWith("keymap.", StringComparison.Ordinal))) rows.Add(JsonNode.Parse(_aside[place] ?? KeyOf(_shippedKeys!, place) ?? Bound(new Binding(place.Split('.', 3)[2], place.Split('.', 3)[1], "", null, null))));
        Keymap keys = KeysOver(new JsonObject { ["format"] = "magic600-design-keymap", ["version"] = 1, ["radials"] = new JsonObject(), ["bindings"] = rows }, laid.Keys, out var toolKeys);
        return laid with
        {
            Layouts = WorkspaceSet.Parse(new JsonObject { ["format"] = "magic600-design-workspaces", ["version"] = 1, ["workspaces"] = layouts }.ToJsonString()),
            Keys = keys, ToolKeys = laid.ToolKeys.Where(key => !_aside.ContainsKey("keymap." + key.Key)).Concat(toolKeys).ToDictionary(key => key.Key, key => key.Value, StringComparer.Ordinal), Look = Here(laid.Look),
        };
    }

    // A look of the host's with the values that were set aside; one that `look` changes is the host's, unless the change is the
    // session's own step, which goes `under` them.
    private IReadOnlyDictionary<string, string> Here(IReadOnlyDictionary<string, string> look, bool under = false)
    {
        var all = look.ToDictionary(value => value.Key, value => value.Value, StringComparer.Ordinal);
        foreach (var (place, value) in _aside.Where(entry => entry.Key.StartsWith("theme.", StringComparison.Ordinal)))
        {
            string name = place["theme.".Length..];
            if (!under && look.GetValueOrDefault(name) != InForce!.Look.GetValueOrDefault(name)) continue;
            if (value == null || JsonNode.Parse(value) is not { } node) all.Remove(name);
            else all[name] = node is JsonArray parts ? string.Join(" ", parts.Select(part => part!.ToJsonString())) : node.GetValueKind() == JsonValueKind.String ? (string)node! : value;
        }
        return all;
    }

    private static string? LayoutOf(WorkspaceSet layouts, string id) => layouts.Stored.TryGetValue(id, out string? stored) ? LayoutText(id, layouts.Names[id], stored) : null;
    private static string? KeyOf(Keymap keys, string place) => keys.Bindings.FirstOrDefault(own => "keymap." + own.Context + "." + own.Key == place) is { } bound ? Bound(bound) : null;

    // What another hand changes at a place is theirs. A step of the session's is no other hand: it goes under what is set aside.
    private void Yield(OverlayLaid next)
    {
        string? At(OverlayLaid laid, string place) => place[..place.IndexOf('.')] switch
        {
            "theme" => laid.Look.GetValueOrDefault(place["theme.".Length..]), "layouts" => LayoutOf(laid.Layouts, place["layouts.".Length..]),
            "keymap" => laid.ToolKeys.GetValueOrDefault(place["keymap.".Length..]) ?? KeyOf(laid.Keys, place), _ => null,
        };
        if (_crossing == null) foreach (string place in _aside.Keys.Where(place => At(InForce!, place) != At(next, place)).ToArray()) _aside.Remove(place);
    }
    // What the file has again is no longer aside.
    private void Settled()
    {
        if (_aside.Count == 0 || _file == null) return;
        SortedDictionary<string, string> file = Entries(_file);
        foreach (string place in _aside.Keys.Where(place => _aside[place] == file.GetValueOrDefault(place)).ToArray()) _aside.Remove(place);
    }
}
