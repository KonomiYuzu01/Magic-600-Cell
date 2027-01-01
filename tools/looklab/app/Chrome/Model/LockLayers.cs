using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The round of the ADR changes, P5 (ADR-D01.65, revision 7): the locks as layers. A layer has a name and a switch, and holds places,
// pieces, groups or whole orbits; an orbit that is locked by itself stands among them. All of it is the host's (solve.locks): no
// switch is ever drawn from what was pressed, only from the answer about the solve as it stands now. Whether a turn may be made
// is the host's to say too. This file draws nothing.

// A question before an act: its words, an answer for each thing that may be done, and what leaves all as it is.
public sealed record PressQuestion(string Words, IReadOnlyList<string> Answers, string Leave);

public sealed record LayerRef(string Record, long Version)
{
    public string Json => $"{{\"record\":{JsonSerializer.Serialize(Record)},\"version\":{Version.ToString(CultureInfo.InvariantCulture)}}}";
    internal static LayerRef Of(JsonElement of) => new(of.GetProperty("record").GetString() is { Length: > 0 } record ? record : throw J.Error("layer", "a layer has no record"), of.GetProperty("version").GetInt64());
}

// A stored set or a block that a layer holds. Missing: the host finds it no more.
public sealed record LockGroup(string Name, string Kind, int Members, bool Missing);

// One layer, or (Layer null) one orbit that is locked by itself. Why: the host cannot judge it while it is closed.
public sealed record LockLayer(LayerRef? Layer, int? Orbit, string Name, bool On, int Places, int Pieces, IReadOnlyList<int> Orbits, IReadOnlyList<LockGroup> Groups, int? Slots, string? Why)
{
    public string Key => LockRequests.KeyOf(Layer, Orbit);
}

// Policy: strict judges every turn of a word, net only its end. Omitted: how many layers the answer left out.
public sealed record LockList(CheckMode Policy, IReadOnlyList<LockLayer> Layers, int Omitted);

// What a layer holds, one by one. Groups are records, as set/ring.
public sealed record LockHolds(IReadOnlyList<int> Places, IReadOnlyList<int> Pieces, IReadOnlyList<string> Groups, IReadOnlyList<int> Orbits)
{
    public static LockHolds None { get; } = new([], [], [], []);
    public static LockHolds Place(int place) => None with { Places = [place] };
    public static LockHolds Piece(int piece) => None with { Pieces = [piece] };
    public static LockHolds Group(string record) => None with { Groups = [record] };
    public static LockHolds Orbit(int orbit) => None with { Orbits = [orbit] };

    public int Count => Places.Count + Pieces.Count + Groups.Count + Orbits.Count;
    public LockHolds With(LockHolds more) => new(Places.Union(more.Places).Order().ToArray(), Pieces.Union(more.Pieces).Order().ToArray(), Groups.Union(more.Groups).Order(StringComparer.Ordinal).ToArray(), Orbits.Union(more.Orbits).Order().ToArray());
    public LockHolds Without(LockHolds less) => new(Places.Except(less.Places).ToArray(), Pieces.Except(less.Pieces).ToArray(), Groups.Except(less.Groups).ToArray(), Orbits.Except(less.Orbits).ToArray());

    // Up to three by their names, and more by how many of each kind.
    public string Words => Count == 0 ? "nothing" : string.Join(", ", Count <= 3
        ? Places.Select(PlaceNames.Place).Concat(Pieces.Select(PlaceNames.Piece)).Concat(Groups.Select(PieceRequests.Bare)).Concat(Orbits.Select(OrbitAtlas.Name))
        : new[] { (Places.Count, "place"), (Pieces.Count, "piece"), (Groups.Count, "group"), (Orbits.Count, "orbit") }.Where(kind => kind.Count > 0).Select(kind => SolveHistory.Counted(kind.Count, kind.Item2)));

    internal string Json => $"{{\"places\":{JsonSerializer.Serialize(Places)},\"pieces\":{JsonSerializer.Serialize(Pieces)},\"groups\":{JsonSerializer.Serialize(Groups)},\"orbits\":{JsonSerializer.Serialize(Orbits)}}}";
}

// The members of one layer, and the slots that it holds now, where they were asked for.
public sealed record LockDetail(LayerRef Layer, LockHolds Holds, IReadOnlyList<int>? Slots);

// A closed layer, or an orbit locked by itself, that a word would touch: at which turn (null where only the end counts), and
// which pieces. More: how many are not listed.
public sealed record LockTouch(LayerRef? Layer, int? Orbit, string Name, int? Step, IReadOnlyList<int> Pieces, int More)
{
    public string Key => LockRequests.KeyOf(Layer, Orbit);
    public string Words => $"{Name} holds {(Pieces.Count == 0 ? "it" : string.Join(", ", Pieces.Select(PlaceNames.Piece)))}{(More > 0 ? $" and {More.ToString(CultureInfo.InvariantCulture)} more" : "")}{(Step is { } step ? ", at turn " + step.ToString(CultureInfo.InvariantCulture) : "")}";

    // The list that a preview's answer or a refused receipt carries, in the host's order, or null where it carries none.
    public static IReadOnlyList<LockTouch>? Of(JsonElement carrier)
    {
        if (carrier.ValueKind != JsonValueKind.Object) return null;
        // A refusal carries it in its error (P5-H.md); the receipts of the window have the fields of the error flat.
        if (carrier.TryGetProperty("error", out JsonElement error) && Of(error) is { } inner) return inner;
        return !carrier.TryGetProperty("touched", out JsonElement list) || list.ValueKind != JsonValueKind.Array ? null : list.EnumerateArray().Select(one =>
        {
            var (layer, orbit) = LockRequests.Holder(one);
            return new LockTouch(layer, orbit, LockRequests.NameOf(one, orbit), one.TryGetProperty("step", out JsonElement step) && step.ValueKind == JsonValueKind.Number ? step.GetInt32() : null,
                one.GetProperty("pieces").EnumerateArray().Select(piece => piece.GetInt32()).ToArray(), one.TryGetProperty("more", out JsonElement more) ? more.GetInt32() : 0);
        }).ToArray();
    }

    // Of a preview's answer as the host gives it. One that is stale says nothing of now.
    public static IReadOnlyList<LockTouch>? OfPreview(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer); JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.TryGetProperty("stale", out JsonElement stale) && stale.ValueKind == JsonValueKind.True) return null;
        return Of(root) ?? (root.TryGetProperty("effect", out JsonElement effect) ? Of(effect) : null) ?? (root.TryGetProperty("value", out JsonElement value) ? Of(value) : null);
    });

    // Of an answer of m6h_receipts, by the number of the receipt.
    public static IReadOnlyDictionary<long, IReadOnlyList<LockTouch>> OfReceipts(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer);
        return document.RootElement.GetProperty("receipts").EnumerateArray().Select(one => (At: one.GetProperty("sequence").GetInt64(), Touched: Of(one))).Where(one => one.Touched != null).ToDictionary(one => one.At, one => one.Touched!);
    }) ?? new Dictionary<long, IReadOnlyList<LockTouch>>();
}

public static class LockRequests
{
    // The host's code for a reading or a row that it does not have yet.
    public const string NotBuilt = "KN5:input.row_not_built", NoReason = "the host gives no reason";

    internal static string KeyOf(LayerRef? layer, int? orbit) => layer?.Record ?? "orbit/" + orbit!.Value.ToString(CultureInfo.InvariantCulture);
    private static int Orbit(JsonElement of) => of.GetInt32() is >= 0 and < OrbitAtlas.Count and int id ? id : throw J.Error("orbit", "no orbit has this number");
    // A row is of a layer or of an orbit, and never of both or of none.
    internal static (LayerRef? Layer, int? Orbit) Holder(JsonElement of)
    {
        LayerRef? layer = of.GetProperty("layer") is { ValueKind: not JsonValueKind.Null } named ? LayerRef.Of(named) : null;
        int? orbit = of.TryGetProperty("orbit", out JsonElement own) && own.ValueKind != JsonValueKind.Null ? Orbit(own) : null;
        return layer == null != (orbit == null) ? (layer, orbit) : throw J.Error("layer", "a row is of a layer or of an orbit");
    }
    internal static string NameOf(JsonElement of, int? orbit) => of.TryGetProperty("name", out JsonElement name) && name.GetString() is { Length: > 0 } text ? text : orbit is { } own ? OrbitAtlas.Name(own) : throw J.Error("name", "a layer has no name");
    private static CheckMode Policy(JsonElement of) => of.GetProperty("policy").GetString() switch { "net" => CheckMode.Net, "strict" => CheckMode.Strict, _ => throw J.Error("policy", "net or strict required") };
    private static int[] Numbers(JsonElement of) => of.EnumerateArray().Select(number => number.GetInt32()).ToArray();

    // Why a layer cannot be judged. Its form is not fixed yet, and whatever stands there, the layer is none that is judged.
    private static string? Unjudged(JsonElement of) => !of.TryGetProperty("unjudged", out JsonElement why) || why.ValueKind == JsonValueKind.Null ? null
        : RowWords.Plain(why.ValueKind == JsonValueKind.String ? why.GetString() : why.ValueKind == JsonValueKind.Object ? new[] { "why", "message" }.Select(field => why.TryGetProperty(field, out JsonElement said) && said.ValueKind == JsonValueKind.String ? said.GetString() : null).FirstOrDefault(said => said != null) : null) ?? NoReason;

    public static readonly SolveRequest<LockList> Layers = new("""{"read":"solve.locks"}""", root =>
    {
        JsonElement value = root.GetProperty("value");
        LockLayer[] layers = value.GetProperty("layers").EnumerateArray().Select(one =>
        {
            var (layer, orbit) = Holder(one);
            return new LockLayer(layer, orbit, NameOf(one, orbit), one.GetProperty("on").GetBoolean(), one.GetProperty("places").GetInt32(), one.GetProperty("pieces").GetInt32(), one.GetProperty("orbits").EnumerateArray().Select(Orbit).ToArray(),
                one.GetProperty("groups").EnumerateArray().Select(group => new LockGroup(group.GetProperty("name").GetString()!, group.GetProperty("kind").GetString()!, group.GetProperty("members").GetInt32(), group.GetProperty("missing").GetBoolean())).ToArray(),
                one.GetProperty("slots") is { ValueKind: JsonValueKind.Number } slots ? slots.GetInt32() : null, Unjudged(one));
        }).ToArray();
        if (layers.DistinctBy(one => one.Key).Count() != layers.Length) throw J.Error("layers", "a layer stands twice");
        return new LockList(Policy(value), layers, value.GetProperty("omitted").GetInt32());
    });

    // A host without layers locks whole orbits only, and tells them with the roles.
    public static readonly SolveRequest<LockList> Orbits = new("""{"read":"solve.roles"}""", root =>
    {
        JsonElement value = root.GetProperty("value");
        return new LockList(Policy(value), value.GetProperty("locked").EnumerateArray().Select(Orbit).Select(orbit => new LockLayer(null, orbit, OrbitAtlas.Name(orbit), true, 0, 0, [orbit], [], null, null)).ToArray(), 0);
    });

    public static SolveRequest<LockDetail> Of(LayerRef layer) => new($"{{\"read\":\"solve.locks\",\"layer\":{layer.Json},\"slots\":true}}", root =>
    {
        JsonElement value = root.GetProperty("value"), holds = value.GetProperty("holds");
        if (LayerRef.Of(value.GetProperty("layer")) != layer) throw J.Error("layer", "the answer is about another layer");
        return new LockDetail(layer, new LockHolds(Numbers(holds.GetProperty("places")), Numbers(holds.GetProperty("pieces")), holds.GetProperty("groups").EnumerateArray().Select(group => group.GetString()!).ToArray(), Numbers(holds.GetProperty("orbits"))),
            value.GetProperty("slots") is { ValueKind: JsonValueKind.Array } slots ? Numbers(slots) : null);
    });
}

// How a layer looks. NotKnown: the solve changed, or an act was refused, since the host was asked.
public enum LockLook { NotKnown, Open, Closed, Unjudged }

// One row of the part. Layer: it is a layer, which can be named and filled; otherwise an orbit locked by itself. Why: why every change
// is refused, and what ends that. Touched: the word that is prepared, or the one that was just refused, would move what it holds.
public sealed record LockRow(string Key, bool Layer, string Name, LockLook Look, string Holds, int? Slots, string? Why, bool Touched)
{
    public string Word => Look switch { LockLook.Open => "open", LockLook.Closed => "closed", LockLook.Unjudged => "closed, cannot be judged", _ => PiecePage.NotYet };
}

// The locks of the open solve. An act goes to the host as the solver pressed it: closing at once, letting something go after a
// question that names it. What stands is read again after every receipt that may have changed it.
public sealed class LockLayers(IRailHost host)
{
    public const string SaveRow = "protection.layer.save", SwitchRow = "protection.layer.switch", RemoveRow = "protection.layer.remove";
    public const string OrbitRow = BlockKeys.OrbitSetRow, UnlockRow = BlockKeys.OrbitUnlockRow, GroupRow = "set.save";
    public const string PiecesName = "Pieces", PlacesName = "Places", NewName = "Layer ";
    public const string NeedsName = "a layer needs a name", GroupName = "a group needs a name", GroupEmpty = "choose pieces or places first",
        OrbitsOnly = "only whole orbits can be locked in this build", OrbitIsOne = "an orbit that is locked by itself has no name and no members of its own; make a layer with it",
        PieceOrPlace = "The piece or its place?", NotAll = "not every lock is listed, so no orbit can be added to them here";

    private readonly SolveOne<LockList> layers = new(LockRequests.Layers), orbits = new(LockRequests.Orbits);
    // What single layers hold, of the present moment: of those that are touched, and of the one that the solver opened.
    private readonly Dictionary<string, SolveOne<LockDetail>> details = new();
    private SolveMoment? present;
    private bool unbuilt;
    // Whether a row of the locks ran since the last reading: only these rows change which locks there are.
    private bool news;
    private (PressQuestion Question, string Row, IReadOnlyList<Action> Acts)? asked;
    // The layer that was used last in this opening, and the layers that there were before a new one was made.
    private string? used;
    private HashSet<string>? before;
    private (ulong Preview, IReadOnlyList<LockTouch> Of)? previewed;
    private IReadOnlyList<LockTouch>? refused;

    public event Action? Changed;
    private SolveOne<LockList> List => unbuilt ? orbits : layers;
    private bool Due => List.Wants;
    // Whether the host has layers. Without them the part shows the locked orbits and offers no act on a layer.
    public bool Built => !unbuilt;
    public string Title => "Locks";
    // Whether there is something to show: the part comes with the first lock.
    public bool Filled => List.Shown is { Layers.Count: > 0 };
    public CheckMode? Policy => Due ? null : List.Shown?.Policy;
    public PressQuestion? Question => asked?.Question;
    // The layer whose members the solver looks at.
    public string? Opened { get; private set; }
    public string? Note => present == null ? SessionRows.NoSession : List.Shown is not { } list ? List.Untold?.Why ?? PiecePage.NotYet : Due ? SolveRail.EarlierState
        : list.Omitted > 0 ? SolveHistory.Counted(list.Omitted, "more layer") + " not listed" : list.Layers.Count == 0 ? "nothing is locked" : unbuilt ? OrbitsOnly : null;

    // In the host's order. After a change the names stay for as long as nobody has said how the layers stand now, and nothing else does.
    public IReadOnlyList<LockRow> Rows()
    {
        if (List.Shown is not { } list) return [];
        var touched = Touched.Select(one => one.Key).ToHashSet();
        return list.Layers.Select(one => Due ? new LockRow(one.Key, one.Layer != null, one.Name, LockLook.NotKnown, PiecePage.NotYet, null, null, false)
            : new LockRow(one.Key, one.Layer != null, one.Name, !one.On ? LockLook.Open : one.Why != null ? LockLook.Unjudged : LockLook.Closed, Held(one), one.Slots,
                one is { On: true, Why: { } why } ? $"Every change of the puzzle is refused while {one.Name} is closed: {why}. Open it to go on." : null, touched.Contains(one.Key))).ToArray();
    }

    private static string Held(LockLayer one) => string.Join(", ", new[] { one.Places > 0 ? SolveHistory.Counted(one.Places, "place") : null, one.Pieces > 0 ? SolveHistory.Counted(one.Pieces, "piece") : null }.OfType<string>()
        .Concat(one.Groups.Select(group => group.Name + (group.Missing ? " (missing)" : ""))).Concat(one.Orbits.Select(OrbitAtlas.Name))) is { Length: > 0 } words ? words : "nothing";

    // The layers that the prepared word would touch, or that the last act was refused for, in the host's order.
    public IReadOnlyList<LockTouch> Touched => refused ?? previewed?.Of ?? [];
    // What lights up in the views: the slots of the touched layers that are in, and the whole orbits that are locked by themselves.
    public (IReadOnlyList<int> Slots, IReadOnlyList<int> Orbits) Lit => (Touched.SelectMany(one => Detail(one.Key)?.Slots ?? []).Distinct().Order().ToArray(), Touched.Select(one => one.Orbit).OfType<int>().ToArray());
    // The members of a layer, or null while they are not read.
    public LockDetail? Detail(string key) => details.TryGetValue(key, out var one) ? one.Shown : null;
    public string? DetailNote(string key) => details.TryGetValue(key, out var one) ? one.Shown != null ? null : one.Untold?.Why ?? PiecePage.NotYet : null;

    // A receipt says where the solve stands, and that of a refused act which layers refused it. What was shown is not of now any more,
    // also after a refusal; what only changed the picture leaves it.
    public void Take(CommandReceipt receipt, IReadOnlyList<LockTouch>? touched = null)
    {
        SolveMoment? was = present, now = receipt.Moment;
        bool same = now != null && now == was, locks = receipt.Row?.StartsWith("protection.", StringComparison.Ordinal) == true;
        if (same && !locks && receipt.Outcome is (CommandOutcome.Committed or CommandOutcome.NoEffect)) return;
        news |= locks;
        if (now == null || now.Opening != was?.Opening) Forget();
        layers.Due(); orbits.Due(); details.Clear();
        (present, refused) = (now, receipt.Outcome == CommandOutcome.Refused ? touched : null);
        if (!same) (asked, previewed) = (null, null);
        if (now == null) List.Fail(new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable));
        Safe.Raise(Changed);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }
    private void Forget() { (present, asked, used, before, previewed, refused, Opened) = (null, null, null, null, null, null, null); layers.Forget(); orbits.Forget(); details.Clear(); }

    // What the preview that stands touches (LockTouch.OfPreview). Null: none stands.
    public void Preview(ulong? preview, IReadOnlyList<LockTouch>? touched)
    {
        (ulong, IReadOnlyList<LockTouch>)? now = preview is { } id && touched is { Count: > 0 } ? (id, touched) : null;
        if (previewed?.Preview == now?.Item1 && ReferenceEquals(previewed?.Of, now?.Item2) && (preview == null || refused == null)) return;
        // Another word is prepared now than the one that was refused. That one's preview goes with it, and its layers stay lit.
        previewed = now;
        if (preview != null) refused = null;
        Safe.Raise(Changed);
    }

    // Shows or hides what a layer holds, member by member.
    public void Look(string key)
    {
        Opened = Opened == key || unbuilt || List.Shown?.Layers.Any(one => one.Key == key && one.Layer != null) != true ? null : key;
        Safe.Raise(Changed);
    }

    // Once a frame, after it was drawn: at most one reading, only after a change, and none while a turn moves or a key is on its way
    // (waits). Out of sight (seen) it reads what the part needs to come up, and what lights up in the views.
    public void Step(bool seen, bool waits)
    {
        if (waits || present is not { } at || !seen && Touched.Count == 0 && List.Shown != null && !news) return;
        if (Due) { Reads(at); Safe.Raise(Changed); return; }
        if (unbuilt || List.Shown is not { } list) return;
        foreach (string key in Touched.Select(one => one.Key).Append(Opened).OfType<string>().Distinct())
        {
            if (list.Layers.FirstOrDefault(one => one.Key == key)?.Layer is not { } layer || !Asks(layer).Wants) continue;
            if (Asks(layer).Step(host, at)) Safe.Raise(Changed);
            return;
        }
    }

    private SolveOne<LockDetail> Asks(LayerRef layer) => details.TryGetValue(layer.Record, out var one) ? one : details[layer.Record] = new(LockRequests.Of(layer));

    private void Reads(SolveMoment at)
    {
        news = false;
        List.Step(host, at);
        if (!unbuilt && layers is { Wants: false, Untold.Code: LockRequests.NotBuilt }) unbuilt = true;
        if (Due || List.Shown is not { } list) return;
        if (before is { } had) (used, before) = (list.Layers.FirstOrDefault(one => one.Layer != null && !had.Contains(one.Key))?.Key ?? used, null);
        if (Opened != null && list.Layers.All(one => one.Key != Opened)) Opened = null;
    }

    // The keys on their way come first, and then the locks as they stand: a press is for the solve that the solver saw. Null: why was
    // said, and nothing is to be sent. layered: the act needs a host that has layers.
    private LockList? Settled(string row, bool layered)
    {
        string? opening = present?.Opening, why = host.Prepare();
        if (why == null && present?.Opening == opening)
        {
            for (int tries = 0; tries < 2 && Due && present is { } at; tries++) Reads(at);
            if (Due) why = SolveRail.Moved;
            Safe.Raise(Changed);
        }
        why = present?.Opening != opening ? SessionRows.OtherSession : present == null ? SessionRows.NoSession : why ?? (List.Shown == null ? List.Untold?.Why ?? SolveRail.NotRead : layered && unbuilt ? OrbitsOnly : null);
        if (why == null) return List.Shown;
        host.Say(row, why);
        return null;
    }

    // A press on the switch of a row. It is for what the solver saw there, so a layer that was opened or closed meanwhile does nothing.
    public void Switch(string key)
    {
        bool? saw = List.Shown?.Layers.FirstOrDefault(one => one.Key == key)?.On;
        string row = key.StartsWith("orbit/", StringComparison.Ordinal) ? UnlockRow : SwitchRow;
        if (Settled(row, false) is not { } list) return;
        if (list.Layers.FirstOrDefault(one => one.Key == key) is not { } layer || saw != layer.On) { host.Say(row, SolveRail.Moved); return; }
        if (layer.Layer is not { } of) AskOrbit(list, layer.Orbit!.Value);
        else if (!layer.On) Send(SwitchRow, $"{{\"layer\":{of.Json},\"on\":true}}", false, key);
        else Ask(SwitchRow, $"Open {layer.Name}? Let go: {Held(layer)}.{Stays(list, layer)}", "Open", "Leave it closed", () => Send(SwitchRow, $"{{\"layer\":{of.Json},\"on\":false,\"confirm\":true}}", true, key));
    }

    // Which of the orbits that a row lets go another closed one still holds.
    private static string Stays(LockList list, LockLayer goes) => string.Concat(goes.Orbits.Select(orbit => (orbit, By: list.Layers.FirstOrDefault(one => one.On && one.Key != goes.Key && one.Orbits.Contains(orbit))))
        .Where(one => one.By != null).Select(one => $" {OrbitAtlas.Name(one.orbit)} stays closed{(one.By!.Layer == null ? " by itself" : " in " + one.By.Name)}."));

    // An orbit by itself: closing sends all orbits that are closed by themselves with it, since the row's list is the whole of them,
    // and never one that only a layer holds.
    public void Lock(int orbit)
    {
        if (Settled(OrbitRow, false) is not { } list) return;
        int[] own = list.Layers.Where(one => one is { Layer: null, On: true }).Select(one => one.Orbit!.Value).ToArray();
        if (own.Contains(orbit)) host.Say(OrbitRow, OrbitAtlas.Name(orbit) + " is already closed");
        else if (list.Omitted > 0) host.Say(OrbitRow, NotAll);
        else Send(OrbitRow, $"{{\"orbits\":[{string.Join(",", own.Append(orbit).Order())}]}}", false, null);
    }

    private void AskOrbit(LockList list, int orbit) => Ask(UnlockRow, $"Open {OrbitAtlas.Name(orbit)}? Let go: the whole orbit.{Stays(list, list.Layers.Single(one => one.Layer == null && one.Orbit == orbit))}", "Open", "Leave it closed",
        () => Send(UnlockRow, $"{{\"orbit\":{orbit.ToString(CultureInfo.InvariantCulture)},\"confirm\":true}}", true, null));

    // A new layer, closed from the start, with what is chosen in it. Without a name it is the first Layer <n> that is free.
    public void New(LockHolds holds, string? name = null) { if (Settled(SaveRow, true) is { } list) Make(list, holds, name); }

    private void Make(LockList list, LockHolds holds, string? name)
    {
        string called = name?.Trim() ?? NewName + Enumerable.Range(1, list.Layers.Count + 1).First(n => list.Layers.All(one => one.Name != NewName + n.ToString(CultureInfo.InvariantCulture))).ToString(CultureInfo.InvariantCulture);
        if (called.Length == 0) { host.Say(SaveRow, NeedsName); return; }
        var had = list.Layers.Select(one => one.Key).ToHashSet();
        if (Send(SaveRow, Saved(null, called, holds, true), false, null)) { before = had; Safe.Raise(Changed); }
    }

    private static string Saved(LayerRef? layer, string name, LockHolds holds, bool on, bool confirm = false) =>
        $"{{{(layer == null ? "" : $"\"layer\":{layer.Json},")}\"name\":{JsonSerializer.Serialize(name)},\"holds\":{holds.Json},\"on\":{(on ? "true" : "false")}{(confirm ? ",\"confirm\":true" : "")}}}";

    // The layer as it stands and its members, which the next save is made from; or why was said.
    private (LockLayer Layer, LockHolds Holds)? Standing(LockList list, string key, string row)
    {
        if (list.Layers.FirstOrDefault(one => one.Key == key) is not { } layer) { host.Say(row, SolveRail.Moved); return null; }
        if (layer.Layer is not { } of) { host.Say(row, OrbitIsOne); return null; }
        SolveMoment at = present!; SolveOne<LockDetail> detail = Asks(of);
        if (detail.Wants) detail.Step(host, at);
        if (present == at && detail is { Wants: false, Shown.Holds: { } holds }) return (layer, holds);
        host.Say(row, present != at ? SolveRail.Moved : detail.Untold?.Why ?? SolveRail.NotRead);
        return null;
    }

    public void Rename(string key, string name)
    {
        if (Settled(SaveRow, true) is not { } list || Standing(list, key, SaveRow) is not var (layer, holds)) return;
        if (name.Trim() is not { Length: > 0 } called) host.Say(SaveRow, NeedsName);
        else if (called != layer.Name) Send(SaveRow, Saved(layer.Layer, called, holds, layer.On), false, key);
    }

    public void Add(string key, LockHolds more) { if (Settled(SaveRow, true) is { } list) Put(list, key, more); }

    private void Put(LockList list, string key, LockHolds more)
    {
        if (Standing(list, key, SaveRow) is not var (layer, holds)) return;
        LockHolds all = holds.With(more);
        if (all.Count == holds.Count) { host.Say(SaveRow, more.Count == 0 ? GroupEmpty : $"{layer.Name} holds {more.Words} already"); return; }
        // What goes into an open layer is held only once the layer is closed.
        if (Send(SaveRow, Saved(layer.Layer, layer.Name, all, layer.On), false, key) && !layer.On) host.Tell(SaveRow, $"{layer.Name} is open: it holds nothing until you close it");
    }

    public void TakeOut(string key, LockHolds less)
    {
        if (Settled(SaveRow, true) is not { } list || Standing(list, key, SaveRow) is not var (layer, holds)) return;
        LockHolds left = holds.Without(less);
        if (left.Count == holds.Count) host.Say(SaveRow, SolveRail.Moved);
        else if (!layer.On) Send(SaveRow, Saved(layer.Layer, layer.Name, left, false), false, key);
        else Ask(SaveRow, $"Take out of {layer.Name}? Let go: {less.Words}.", "Take out", "Leave it in", () => Send(SaveRow, Saved(layer.Layer, layer.Name, left, true, true), true, key));
    }

    // Removes a layer with all that it holds. An orbit by itself has only its switch.
    public void Remove(string key)
    {
        if (key.StartsWith("orbit/", StringComparison.Ordinal)) { Switch(key); return; }
        if (Settled(RemoveRow, true) is not { } list) return;
        if (list.Layers.FirstOrDefault(one => one.Key == key) is not { Layer: { } of } layer) { host.Say(RemoveRow, SolveRail.Moved); return; }
        Ask(RemoveRow, $"Remove {layer.Name}? {(layer.On ? $"Let go: {Held(layer)}.{Stays(list, layer)}" : "It is open and holds nothing now.")}", "Remove", "Keep it", () => Send(RemoveRow, $"{{\"layer\":{of.Json},\"confirm\":true}}", true, null));
    }

    // The button at a piece: the piece, and not its place, goes into the layer that was used last, or into the one of that name, which
    // is made where there is none.
    public void ProtectPiece(int piece) => Into(PiecesName, LockHolds.Piece(piece));

    private void Into(string name, LockHolds holds)
    {
        if (Settled(SaveRow, true) is not { } list) return;
        LockLayer? into = list.Layers.FirstOrDefault(one => one.Layer != null && one.Key == used) ?? list.Layers.FirstOrDefault(one => one.Layer != null && one.Name == name);
        if (into == null) Make(list, holds, name); else Put(list, into.Key, holds);
    }

    // A lock that is dragged onto a piece: of a layer, or a new one (null). Nothing is done until the solver has said which of the two
    // it is for.
    public void Drop(string? key, int piece, int? place)
    {
        if (Settled(SaveRow, true) == null) return;
        void Goes(string name, LockHolds holds) { if (key == null) Into(name, holds); else Add(key, holds); }
        Ask(SaveRow, new PressQuestion(PieceOrPlace, ["Piece", "Place"], "Neither"), [() => Goes(PiecesName, LockHolds.Piece(piece)),
            () => { if (place is { } at) Goes(PlacesName, LockHolds.Place(at)); else host.Say(SaveRow, "its place is " + PiecePage.NotYet); }]);
    }

    // A group from what is chosen, which a layer can hold by its name. places: the numbers are places; otherwise pieces.
    public void SaveGroup(string name, bool places, IReadOnlyList<int> members)
    {
        if (Settled(GroupRow, true) == null) return;
        if (name.Trim() is not { Length: > 0 } called) host.Say(GroupRow, GroupName);
        else if (members.Count == 0) host.Say(GroupRow, GroupEmpty);
        else Send(GroupRow, $"{{\"members\":{JsonSerializer.Serialize(members.Distinct().Order())},\"kind\":\"{(places ? "position" : "identity")}\",\"name\":{JsonSerializer.Serialize(called)}}}", false, null);
    }

    private void Ask(string row, string words, string yes, string leave, Action act) => Ask(row, new PressQuestion(words, [yes], leave), [act]);
    private void Ask(string row, PressQuestion question, IReadOnlyList<Action> acts) { asked = (question, row, acts); Safe.Raise(Changed); }

    // The solver's answer by its place in the question, or null to leave all as it is. It is to what was asked: a solve that changed
    // meanwhile took the question away, and then nothing is sent.
    public void Answer(int? which)
    {
        if (asked is not { } question) return;
        if (which is not { } at || at < 0 || at >= question.Acts.Count) { asked = null; Safe.Raise(Changed); return; }
        if (Settled(question.Row, false) == null) { asked = null; Safe.Raise(Changed); return; }
        if (asked?.Question != question.Question) { host.Say(question.Row, SolveRail.Moved); return; }
        asked = null;
        question.Acts[at]();
        Safe.Raise(Changed);
    }

    // Whether the row ran, or runs on. key: the layer that is used by it.
    private bool Send(string row, string args, bool confirms, string? key)
    {
        string? opening = present?.Opening; asked = null;
        SentCall sent = host.Send(row, args, confirms); string? not = SolveHistory.NotRun(sent);
        // A receipt says its own refusal.
        if (not != null && sent.Receipt is null) host.Say(row, not);
        if (present?.Opening != opening) return false;
        if (not == null && key != null) used = key;
        Safe.Raise(Changed);
        return not == null;
    }
}
