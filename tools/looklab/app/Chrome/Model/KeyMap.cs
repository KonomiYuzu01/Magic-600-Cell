using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Disclosed (ADR-D03 A8, D03-L-04): a key a level has opened and the solver has not yet used (KeyDisclosure).
// Armed (ADR-D03 A11, ADR-D03.53): the key of transient.close after a first Esc armed a job's stop (EscArm).
public enum KeyCapState { Bound, Unbound, Held, OutOfContext, Twist, Disclosed, Armed }

// One keycap of the key map: what the key does now, in the contexts and with the modifiers given.
public sealed record KeyCap(string Key, string Legend, float Width, KeyCapState State, bool Down, string? Label, string? Context)
{
    // The last keymap change gave this key, under the modifiers held, another meaning (ADR-D01.74).
    public bool Changed { get; init; }
    // The selected grip's twist this key types: its chord's item and its cycle over the grip's numbered marks
    // (ADR-D01.74/.75). Null for any other key.
    public GripKey? Grip { get; init; }
}

// One key a keymap change gave another meaning in one context: what it did before and what it does now (null: unbound).
public sealed record KeyChange(string Key, string Context, string? Before, string? After);

// The key map (ADR-D01.74): the keymap in force drawn as a keyboard. What a key does depends only on the key set,
// the contexts, the held modifiers and, for a twist key, the selected grip (ADR-D01.75); the header names them all, so
// a key never changes meaning silently.
public static class KeyMapModel
{
    private static IReadOnlyList<(string Key, string Legend, float Width)> Row(string spec) => spec.Split(' ').Select(s =>
    {
        string[] p = s.Split('|');
        return (p[0], p.Length > 1 ? p[1] : p[0], p.Length > 2 ? float.Parse(p[2], CultureInfo.InvariantCulture) : 1f);
    }).ToArray();

    public static readonly IReadOnlyList<IReadOnlyList<(string Key, string Legend, float Width)>> Rows = new[]
    {
        Row("Escape|Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12"),
        Row("QuoteLeft|` 1 2 3 4 5 6 7 8 9 0 Minus|- Equal|="),
        Row("Tab|Tab Q W E R T Y U I O P BracketLeft|[ BracketRight|]"),
        Row("A A|A|0 S D F G H J K L Semicolon|; Apostrophe|' Enter|Enter|1.5").Where(k => k.Width > 0).ToArray(),
        Row("Z Z|Z|0 X C V B N M Comma|, Period|. Slash|/").Where(k => k.Width > 0).ToArray(),
        Row("Space|Space|5 Left Right Up Down Home End"),
    };

    public const string Host = "host";
    public static readonly IReadOnlyDictionary<string, string> Where = new Dictionary<string, string>
    {
        ["global-view"] = "with Global chosen", ["local-view"] = "with Local chosen", ["editor"] = "in the editor", ["preview"] = "a preview is open", [Host] = "this window",
    };

    // K2 P2 (the owner's pick B1.7): the same where the keys follow the view that was chosen and not the pointer.
    public const string NoView = "no view is chosen";
    public static string ChosenPlace(string? view, IReadOnlyList<string> contexts) => string.Join(", ",
        contexts.Where(c => c is "editor" or "preview").Select(c => Where[c]).Prepend(view == null ? NoView : view + " is chosen"));

    // While no view is chosen a letter or a digit runs nothing, so its cap says that it acts in another place.
    public static IReadOnlyList<IReadOnlyList<KeyCap>> Waiting(IReadOnlyList<IReadOnlyList<KeyCap>> caps, bool ctrl, bool alt) =>
        caps.Select(row => (IReadOnlyList<KeyCap>)row.Select(cap => cap.State is KeyCapState.Bound or KeyCapState.Twist or KeyCapState.Disclosed
            && InputRoutes.Single(ctrl, alt, false, cap.Key, null) ? cap with { State = KeyCapState.OutOfContext } : cap).ToArray()).ToArray();

    // Twist keys have their own mark: they change the puzzle or the draft, the others do not.
    public static bool IsTwist(string command) => command == "twist.apply";

    // ADR-D02.42 beside ADR-D03.30: while a seat is held its four keys are the seat's, so a plain seat key runs no
    // keymap row then (over a view, C and X carry block and protection rows). With a modifier it is no seat key.
    public static bool SeatTakes(SeatKeys? seats, bool held, string key) => held && seats?.OfKey(key) != null;

    // A key that types a character: no Ctrl, Alt or Meta, and a printing character. While a text field holds the
    // focus such a key runs no row, whether or not the field is editing.
    public static bool TypesText(bool ctrl, bool alt, bool meta, long unicode) => !ctrl && !alt && !meta && unicode >= 32;

    // The keys of a text that is only read: a modifier alone, those that move and select, and those that copy.
    public static bool ReadKeeps(string name) => Keymap.KeyOf(name) is "Shift" or "Ctrl" or "Alt" or "Meta" or "CapsLock" or "NumLock" || name is "Ctrl+C" or "Ctrl+A" or "Ctrl+Insert"
        || !name.Contains("Alt+", StringComparison.Ordinal) && Keymap.KeyOf(name) is "Left" or "Right" or "Up" or "Down" or "Home" or "End" or "PageUp" or "PageDown";

    // The keys that copy, and those that a line of a run's result keeps: these, a modifier alone, and the way to the next control.
    public static bool Copies(string name) => name is "Ctrl+C" or "Ctrl+Insert";
    public static bool LineKeeps(string name) => Copies(name) || Keymap.KeyOf(name) is "Shift" or "Ctrl" or "Alt" or "Meta" or "CapsLock" or "NumLock" || name is "Tab" or "Shift+Tab";

    // The keys that a field keeps where it only shows a text: those that type, move or edit, Enter in each form, and of the Ctrl keys
    // the text's own, so that Ctrl+Z there undoes no turn. A function key and every other Ctrl key are the window's.
    public static bool FieldKeeps(string name)
    {
        string key = Keymap.KeyOf(name);
        if (key.Length > 1 && key[0] == 'F' && key.Skip(1).All(char.IsAsciiDigit)) return false;
        return !name.StartsWith("Ctrl+", StringComparison.Ordinal) || key is "Enter" or "Kp Enter" or "Left" or "Right" or "Up" or "Down" or "Home" or "End" or "Delete" or "Backspace" or "Insert"
            || key is "Z" or "Y" or "X" or "C" or "V" or "A" && !name.Contains("Alt+", StringComparison.Ordinal);
    }

    // The context a cap names when it carries the selected grip's twist (ADR-D01.75).
    public const string GripContext = "grip";

    // A key map name (Shift+J) as the host writes the chord (Shift+KeyJ): a letter key is KeyX there.
    public static string GripChord(string name)
    {
        int at = name.LastIndexOf('+') + 1;
        string key = name[at..];
        return key.Length == 1 && key[0] is >= 'A' and <= 'Z' ? name[..at] + "Key" + key : name;
    }

    // The host's chord (Shift+KeyJ) as the key map names it (Shift+J).
    public static string GripName(string chord)
    {
        int at = chord.LastIndexOf('+') + 1;
        string key = chord[at..];
        return key.Length == 4 && key.StartsWith("Key", StringComparison.Ordinal) ? chord[..at] + key[3..] : chord;
    }

    // ADR-D01.75: a frame change re-binds twist keys. Each chord whose item or cycle changed is a key that changed
    // meaning; the cycle over the marks stays, since the marks turn with the frame, and the item says the new twist.
    public static IReadOnlyList<KeyChange> GripChanges(IReadOnlyList<GripKey> before, IReadOnlyList<GripKey> after)
    {
        static string Typed(GripKey key) => $"menu item {key.Item}, {key.Meaning}";
        var changes = new List<KeyChange>();
        foreach (string chord in before.Select(k => k.Chord).Union(after.Select(k => k.Chord), StringComparer.Ordinal))
        {
            GripKey? was = before.FirstOrDefault(k => k.Chord == chord), now = after.FirstOrDefault(k => k.Chord == chord);
            if (was?.Item == now?.Item && was?.Meaning == now?.Meaning) continue;
            changes.Add(new KeyChange(GripName(chord), GripContext, was == null ? null : Typed(was), now == null ? null : Typed(now)));
        }
        return changes;
    }

    public static string Label(Binding binding, CommandRegistry registry) =>
        binding.Label ?? (registry.Commands.TryGetValue(binding.Command, out ChromeCommand? c) ? c.Label : binding.Command);

    // ADR-D02.42: holding seat k shows its twelve twist keys, the seat key alone first, each with its rotation order.
    public static IReadOnlyList<SeatTwistKey> HeldSeat(SeatKeys seats, int seat)
    {
        SeatEntry entry = seats.Seat(seat);
        return entry.Twists.Select(t => t.With == null ? new SeatTwistKey(entry.Key, entry.Key, t.Item, t.Order) : new SeatTwistKey(t.With, entry.Key + "+" + t.With, t.Item, t.Order)).ToArray();
    }

    public static IReadOnlyList<IReadOnlyList<KeyCap>> Caps(Keymap keymap, CommandRegistry registry, IReadOnlyList<string> contexts, bool ctrl, bool alt, bool shift,
        IReadOnlyCollection<string> down, IReadOnlyDictionary<string, string>? host = null, SeatKeys? seats = null, GripFrame? grip = null)
    {
        // One held seat key with no modifier lights its seat's twelve twist keys with their orders (ADR-D02.42).
        bool plain = !ctrl && !alt && !shift;
        SeatEntry? seat = seats != null && plain ? seats.Down(down) : null;
        Dictionary<string, SeatTwistKey> lit = seat != null ? HeldSeat(seats!, seat.Seat).ToDictionary(t => t.Key, StringComparer.Ordinal) : new Dictionary<string, SeatTwistKey>(StringComparer.Ordinal);
        return Rows.Select(row => (IReadOnlyList<KeyCap>)row.Select(k =>
        {
            string full = Keymap.KeyName(ctrl, alt, shift, k.Key); bool held = down.Contains(k.Key);
            KeyCap Cap(KeyCapState state, string? label, string? context) => new(k.Key, k.Legend, k.Width, held ? KeyCapState.Held : state, held, label, context);
            if (seat != null && lit.TryGetValue(k.Key, out SeatTwistKey? twist))
                return k.Key == seat.Key
                    ? new KeyCap(k.Key, k.Legend + " " + seat.Glyph, k.Width, KeyCapState.Held, true, seat.Label + " · " + twist.Numeral, SeatKeys.Context)
                    : new KeyCap(k.Key, k.Legend, k.Width, KeyCapState.Twist, held, twist.Numeral, SeatKeys.Context);
            Binding? here = keymap.Resolve(full, contexts);
            // ADR-D01.75: the chrome leaves a twist chord to the live session where the key binds nothing here or binds
            // a twist, and is no host key; there the cap carries the selected grip's twist over its marks.
            if (grip is { Ready: true } && grip.Key(GripChord(full)) is { } turn && (here == null || IsTwist(here.Command)) && host?.ContainsKey(full) != true)
                return Cap(KeyCapState.Twist, turn.Meaning, GripContext) with { Grip = turn };
            if (here is { } binding) return Cap(IsTwist(binding.Command) ? KeyCapState.Twist : KeyCapState.Bound, Label(binding, registry), binding.Context);
            if (host != null && host.TryGetValue(full, out string? own)) return Cap(KeyCapState.Bound, own, Host);
            if (seats != null && plain && seats.OfKey(k.Key) is { } entry) return Cap(KeyCapState.Bound, entry.Label, SeatKeys.Context) with { Legend = k.Legend + " " + entry.Glyph };
            // Bound, but not in the chosen place: the cap says where it acts.
            if (keymap.Bindings.FirstOrDefault(b => b.Key == full) is { } other) return Cap(KeyCapState.OutOfContext, Label(other, registry), other.Context);
            return Cap(KeyCapState.Unbound, null, null);
        }).ToArray()).ToArray();
    }

    public static string Place(IReadOnlyList<string> contexts)
    {
        string[] named = contexts.Where(c => c != Keymap.Global && Where.ContainsKey(c)).Select(c => Where[c]).Distinct().ToArray();
        return named.Length == 0 ? "everywhere" : string.Join(", ", named);
    }

    public static string Header(string keySet, IReadOnlyList<string> contexts, bool ctrl, bool alt, bool shift, GripFrame? grip = null, string? place = null)
    {
        string[] held = new[] { ctrl ? "Ctrl" : null, alt ? "Alt" : null, shift ? "Shift" : null }.Where(m => m != null).ToArray()!;
        return $"Key set: {keySet} · {place ?? Place(contexts)} · " + (held.Length == 0 ? "no modifier held" : "with " + string.Join("+", held))
            + (grip is { Ready: true } ? $" · grip: cap {CapNaming.Cell(grip.Cap)}, frame {grip.Frame.ToString(CultureInfo.InvariantCulture)}" : "");
    }

    // ADR-D01.74's "never silently": every key a keymap change gave another meaning, in each context it changed in.
    // The same command with the same argument is the same meaning, whatever its label.
    public static IReadOnlyList<KeyChange> Changes(Keymap before, Keymap after, CommandRegistry registry)
    {
        // Resolve takes a key's first binding in a context, so the first one is its meaning.
        static Dictionary<(string Key, string Context), Binding> Of(Keymap keymap) =>
            keymap.Bindings.GroupBy(b => (b.Key, b.Context)).ToDictionary(g => g.Key, g => g.First());
        Dictionary<(string Key, string Context), Binding> was = Of(before), now = Of(after);
        var changes = new List<KeyChange>();
        foreach ((string key, string context) in was.Keys.Union(now.Keys).OrderBy(k => k.Key, StringComparer.Ordinal).ThenBy(k => Keymap.Contexts.ToList().IndexOf(k.Context)))
        {
            was.TryGetValue((key, context), out Binding? a); now.TryGetValue((key, context), out Binding? b);
            if (a?.Command == b?.Command && a?.Argument == b?.Argument) continue;
            changes.Add(new KeyChange(key, context, a == null ? null : Label(a, registry), b == null ? null : Label(b, registry)));
        }
        return changes;
    }

    // The line a key set change says: the set, how many keys changed meaning, and the first few with what each did.
    public static string Said(string keySet, IReadOnlyList<KeyChange> changes, int named = 3)
    {
        if (changes.Count == 0) return $"Key set: {keySet} · no key changed meaning";
        string One(KeyChange c) => $"{c.Key} was {c.Before ?? "unbound"}, now {c.After ?? "unbound"}" + (Where.TryGetValue(c.Context, out string? place) ? $" ({place})" : "");
        string more = changes.Count > named ? $"; {changes.Count - named} more marked on the key map" : "";
        return $"Key set: {keySet} · {changes.Count} {(changes.Count == 1 ? "key changed" : "keys changed")} meaning: {string.Join("; ", changes.Take(named).Select(One))}{more}";
    }

    // ADR-D03 A8 (D03-L-04): soft disclosure over the caps, while it is on. A cap bound here to a command a level opened
    // reads disclosed until the key's first use, then bound. ADR-D03 A12 (ADR-D03.46; T5-Q2 (2), T5-K1, the owner's
    // pick): every key that can act shows its label, so a cap bound to a command no level opened stays as it is, and
    // disclosure adds only the mark. Held, twist, host and seat caps are the chrome's own and stay as they are.
    public static IReadOnlyList<IReadOnlyList<KeyCap>> Disclose(IReadOnlyList<IReadOnlyList<KeyCap>> caps, Keymap keymap, IReadOnlyList<string> contexts,
        bool ctrl, bool alt, bool shift, KeyDisclosure? disclosure)
    {
        if (disclosure is not { On: true }) return caps;
        return caps.Select(row => (IReadOnlyList<KeyCap>)row.Select(cap =>
        {
            if (cap.State is not (KeyCapState.Bound or KeyCapState.OutOfContext) || cap.Context is Host or SeatKeys.Context) return cap;
            string full = Keymap.KeyName(ctrl, alt, shift, cap.Key);
            Binding? binding = cap.State == KeyCapState.Bound ? keymap.Resolve(full, contexts) : keymap.Bindings.FirstOrDefault(b => b.Key == full);
            return disclosure!.State(binding?.Command, full) == KeyCapState.Disclosed && cap.State == KeyCapState.Bound ? cap with { State = KeyCapState.Disclosed } : cap;
        }).ToArray()).ToArray();
    }

    // ADR-D03 A11 (ADR-D03.53): while a job's stop is armed, the cap whose key, under the held modifiers, runs
    // transient.close here reads armed: the next press of it stops the job. Proposed slot keymap.key.armed; until the
    // owner accepts it the cap draws as bound with the word "armed".
    public static IReadOnlyList<IReadOnlyList<KeyCap>> Arm(IReadOnlyList<IReadOnlyList<KeyCap>> caps, Keymap keymap, IReadOnlyList<string> contexts,
        bool ctrl, bool alt, bool shift, bool armed)
    {
        if (!armed) return caps;
        return caps.Select(row => (IReadOnlyList<KeyCap>)row.Select(cap =>
            cap.State is (KeyCapState.Bound or KeyCapState.Disclosed) && keymap.Resolve(Keymap.KeyName(ctrl, alt, shift, cap.Key), contexts)?.Command == StopRow
                ? cap with { State = KeyCapState.Armed } : cap).ToArray()).ToArray();
    }
    public const string StopRow = "transient.close";

    // The caps a change marks under the held modifiers: each cap whose key, with them, changed meaning in any context.
    public static IReadOnlyList<IReadOnlyList<KeyCap>> Mark(IReadOnlyList<IReadOnlyList<KeyCap>> caps, IReadOnlyList<KeyChange> changes, bool ctrl, bool alt, bool shift)
    {
        if (changes.Count == 0) return caps;
        // A grip frame change marks only a cap that carries the grip's twist: elsewhere the key's meaning is the chrome's.
        var keys = changes.Where(c => c.Context != GripContext).Select(c => c.Key).ToHashSet(StringComparer.Ordinal);
        var turns = changes.Where(c => c.Context == GripContext).Select(c => c.Key).ToHashSet(StringComparer.Ordinal);
        return caps.Select(row => (IReadOnlyList<KeyCap>)row.Select(cap =>
        {
            string name = Keymap.KeyName(ctrl, alt, shift, cap.Key);
            return keys.Contains(name) || (cap.Grip != null && turns.Contains(name)) ? cap with { Changed = true } : cap;
        }).ToArray()).ToArray();
    }
}

// One twist a held seat carries: the seat key alone (With null) or with one retained twist key. Item indexes the pinned
// menu, and Order is the twist's rotation order.
public sealed record SeatTwist(string? With, int Item, int Order);

// A held seat entry (ADR-D02.42): its key, glyph and label, placeholders until XM1 and G6, and its twelve twists.
public sealed record SeatEntry(int Seat, string Key, string Glyph, string Label, IReadOnlyList<SeatTwist> Twists);

// A retained twist key: held with a seat key it types that seat's twist through this item of the cap's retained group.
public sealed record RetainedKey(string Key, int Item, int Order);

// One of a held seat's twist keys as the key map lights it: the key, the chord it routes as, the item and its order.
public sealed record SeatTwistKey(string Key, string Chord, int Item, int Order)
{
    public string Numeral => Order.ToString(CultureInfo.InvariantCulture);
}

// ADR-D02.42's four held seat keys, read from keymap.json's "seats" section. Seat k is the right coset A4_c·g^k of the
// cap's retained group for the pinned fifth-turn g: its key tapped alone types g^k, and held with retained twist key r
// it types r·g^k, g^k performed first. The four seats carry the menu's 48 jumble twists. CR-19 routes a held seat key
// with a twist key as one chord; until it lands the key map shows the form and no chord routes.
public sealed class SeatKeys
{
    public const string Section = "seats";
    public const string Context = "jumble";
    public const int Seats = 4, PerSeat = 12, RetainedKeys = 11, MenuItems = 60;
    public string Menu { get; }
    public string MenuIdentity { get; }
    public int FifthTurn { get; }
    public IReadOnlyList<RetainedKey> Retained { get; }
    public IReadOnlyList<SeatEntry> Held { get; }

    private SeatKeys(string menu, string identity, int fifthTurn, IReadOnlyList<RetainedKey> retained, IReadOnlyList<SeatEntry> held)
    {
        Menu = menu; MenuIdentity = identity; FifthTurn = fifthTurn; Retained = retained; Held = held;
    }

    public SeatEntry Seat(int seat) => seat is >= 1 and <= Seats ? Held[seat - 1] : throw new ArgumentOutOfRangeException(nameof(seat), "seats are 1 to 4");
    public SeatEntry? OfKey(string key) => Held.FirstOrDefault(h => h.Key == key);

    // The one seat whose key is held; none while no seat key, or more than one, is held.
    public SeatEntry? Down(IReadOnlyCollection<string> down)
    {
        SeatEntry[] held = Held.Where(h => down.Contains(h.Key)).ToArray();
        return held.Length == 1 ? held[0] : null;
    }

    // The default keymap's held seat entries, or null when its text has none.
    public static SeatKeys? Read(string keymapText)
    {
        using JsonDocument d = J.Parse(keymapText);
        if (d.RootElement.ValueKind != JsonValueKind.Object || !d.RootElement.TryGetProperty(Section, out JsonElement s)) return null;
        J.Keys(s, Section, "note", "menu", "menu_identity", "fifth_turn", "retained", "held");
        J.Text(s, "note");
        int fifth = Int(s.GetProperty("fifth_turn"), "seats.fifth_turn", RetainedKeys + 1, MenuItems - 1);
        RetainedKey[] retained = List(s, "retained", RetainedKeys).Select((r, i) =>
        {
            J.Keys(r, "seats.retained", "key", "item", "order");
            var key = new RetainedKey(Key(r, "seats.retained"), Int(r.GetProperty("item"), "seats.retained.item", 1, RetainedKeys), Int(r.GetProperty("order"), "seats.retained.order", 2, 3));
            return key.Item == i + 1 ? key : throw J.Error("seats.retained", "retained twist keys follow items 1 to 11 in order");
        }).ToArray();
        string[] keys = retained.Select(r => r.Key).ToArray();
        if (keys.Distinct(StringComparer.Ordinal).Count() != RetainedKeys) throw J.Error("seats.retained", "repeated retained twist key");
        SeatEntry[] held = List(s, "held", Seats).Select((h, i) =>
        {
            J.Keys(h, "seats.held", "seat", "key", "glyph", "label", "twists");
            int seat = Int(h.GetProperty("seat"), "seats.held.seat", 1, Seats);
            if (seat != i + 1) throw J.Error("seats.held", "seats follow 1 to 4 in order");
            string key = Key(h, "seats.held");
            if (keys.Contains(key)) throw J.Error("seats.held", "seat key " + key + " is a retained twist key");
            SeatTwist[] twists = List(h, "twists", PerSeat).Select((t, j) =>
            {
                if (j == 0) J.Keys(t, "seats.held.twists", "item", "order"); else J.Keys(t, "seats.held.twists", "with", "item", "order");
                string? with = j == 0 ? null : J.Text(t, "with");
                if (j > 0 && with != keys[j - 1]) throw J.Error("seats.held.twists", "seat " + seat + "'s twists follow the retained twist keys in order");
                int order = Int(t.GetProperty("order"), "seats.held.twists.order", 2, 5);
                if (order == 4) throw J.Error("seats.held.twists.order", "a rotation order of the menu is 2, 3 or 5");
                return new SeatTwist(with, Int(t.GetProperty("item"), "seats.held.twists.item", RetainedKeys + 1, MenuItems - 1), order);
            }).ToArray();
            return new SeatEntry(seat, key, J.Text(h, "glyph"), J.Text(h, "label"), twists);
        }).ToArray();
        if (held.Select(h => h.Key).Distinct(StringComparer.Ordinal).Count() != Seats) throw J.Error("seats.held", "repeated seat key");
        if (held.SelectMany(h => h.Twists).Select(t => t.Item).Distinct().Count() != Seats * PerSeat) throw J.Error("seats.held", "a jumble twist on two seats, or twice on one");
        if (held[0].Twists[0].Item != fifth) throw J.Error("seats.held", "seat 1's key alone types the fifth-turn");
        return new SeatKeys(J.Text(s, "menu"), J.Text(s, "menu_identity"), fifth, retained, held);
    }

    private static JsonElement[] List(JsonElement parent, string name, int count)
    {
        JsonElement list = parent.GetProperty(name);
        if (list.ValueKind != JsonValueKind.Array || list.GetArrayLength() != count) throw J.Error("seats." + name, $"expected {count} entries");
        return list.EnumerateArray().ToArray();
    }

    private static int Int(JsonElement value, string id, int low, int high) =>
        value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out int v) && v >= low && v <= high ? v : throw J.Error(id, $"expected a whole number from {low} to {high}");

    // A plain key of the key map's keyboard: no modifier, and drawn there.
    private static string Key(JsonElement parent, string id)
    {
        string key = J.Text(parent, "key");
        return !key.Contains('+') && KeyMapModel.Rows.Any(r => r.Any(k => k.Key == key)) ? key : throw J.Error(id, key + " is not a plain key of the keyboard");
    }
}

// Shown while its key is held; a short press pins it and the next short press lets it go.
public sealed class KeyMapShow
{
    public const double Tap = .3;
    private double since;
    public bool Held { get; private set; }
    public bool Pinned { get; private set; }
    public bool Visible => Held || Pinned;
    public event Action? Changed;
    public void Press(double now) { if (Held) return; Held = true; since = now; Safe.Raise(Changed); }
    public void Release(double now) { if (!Held) return; Held = false; if (now - since < Tap) Pinned = !Pinned; Safe.Raise(Changed); }
    public void Pin(bool on) { if (Pinned == on) return; Pinned = on; Safe.Raise(Changed); }
}

// ADR-D01.74's key sets: the default keymap and the presets under keymaps/, each a set of bindings over the defaults.
// One is chosen by name, or the next in order. Whoever chooses one says KeyMapModel.Said with the changes it made.
public sealed class KeySets
{
    public const string Default = "default";
    private readonly Keymap defaults; private readonly CommandRegistry registry;
    private readonly SortedDictionary<string, string> presets = new(StringComparer.Ordinal);
    public IReadOnlyList<string> Names => presets.Keys.Prepend(Default).ToArray();
    public string Name { get; private set; } = Default;
    public Keymap Keys { get; private set; }

    public KeySets(Keymap defaults, IEnumerable<(string Name, string Text)> files, CommandRegistry registry)
    {
        this.defaults = defaults; this.registry = registry; Keys = defaults;
        foreach ((string name, string text) in files)
        {
            if (name == Default) throw new FormatException("a keymap preset may not be named " + Default);
            Keymap.Parse(text, registry, defaults); presets[name] = text;
        }
    }

    public static KeySets Load(string folder, CommandRegistry registry, Keymap defaults) =>
        new(defaults, Directory.Exists(folder)
            ? Directory.GetFiles(folder, "*.json").OrderBy(p => p, StringComparer.Ordinal).Select(p => (Path.GetFileNameWithoutExtension(p), File.ReadAllText(p))).ToArray()
            : Array.Empty<(string, string)>(), registry);

    // Each preset over the defaults, by its name.
    public IReadOnlyDictionary<string, Keymap> Presets => presets.ToDictionary(preset => preset.Key, preset => Keymap.Parse(preset.Value, registry, defaults), StringComparer.Ordinal);

    // Why the key set row cannot run here: no key sets, or none with that name. Null: it runs; no name takes the next.
    // ADR-D03 A7 (ADR-D01.14): a key set is a layout-history step. Step names it; LayoutPart is the key set's part of
    // the layout state where the host keeps it there (kept), else empty; Restores says whether a restored part names a
    // key set other than the one in force; AsLayoutStep applies one as a single step, or at once where no layout
    // history runs yet.
    public const string Step = "Key bindings";
    public static string LayoutPart(KeySets? sets, bool kept) => kept ? sets?.Name ?? "" : "";
    public static bool Restores(KeySets? sets, bool kept, string part) => kept && sets != null && part.Length > 0 && part != sets.Name;
    public static void AsLayoutStep(LayoutTracker? steps, Action apply)
    {
        if (steps != null) steps.Run(Step, apply);
        else apply();
    }

    public static string? Unavailable(IReadOnlyList<string>? names, string? argument) =>
        names == null ? "no key sets are loaded here"
        : argument == null || names.Contains(argument) ? null
        : $"no key set is named {argument}; the key sets are {string.Join(", ", names)}";

    public Keymap Choose(string? name)
    {
        IReadOnlyList<string> names = Names;
        string next = name ?? names[(names.ToList().IndexOf(Name) + 1) % names.Count];
        if (next != Default && !presets.ContainsKey(next)) throw new ArgumentException("no key set is named " + next);
        Name = next; Keys = next == Default ? defaults : Keymap.Parse(presets[next], registry, defaults);
        return Keys;
    }
}

// ADR-D03 A8 (D03-L-04; the level-game learning sequence, rule R1): soft key disclosure. To disclose never grants: a key
// acts whether or not it is disclosed, and the palette offers every command. A level opens commands; while disclosure is
// on, a key bound to an opened command reads disclosed until the solver's first use of that key, which quietens it. The
// first opening starts disclosure, unless the solver has already chosen; keyboard.disclosure.set turns the marks off or
// on again, and the solver's choice stands. Provisional (PV-3): the state draws as bound with the word "new" until the
// owner accepts a slot.
// ADR-D03 A12 (ADR-D03.46; T5-Q2 (2), T5-K1): "open" in the owner's rule of 2 October 2026 means "marked as newly
// disclosed". A key that acts is never drawn as unbound: a command no level opened leaves its key as it is. The used
// keys are kept as text (Store, Restore) for the host's store; the learning store keeps them from K2.
public sealed class KeyDisclosure
{
    public const string Row = "keyboard.disclosure.set";
    // The word the cap carries while disclosed (PV-3).
    public const string Word = "new";
    private readonly HashSet<string> opened = new(StringComparer.Ordinal);
    private readonly HashSet<string> used = new(StringComparer.Ordinal);
    private bool chosen;
    public bool On { get; private set; }
    // ADR-D03.9 (A19): what disclosure is while the solver has not chosen: on once a level has opened keys.
    public bool Default => opened.Count > 0;
    public IReadOnlyCollection<string> Opened => opened;
    public IReadOnlyCollection<string> Used => used;
    public int Version { get; private set; }
    public event Action? Changed;

    // A level opens its commands' keys.
    public void Open(IEnumerable<string> commands)
    {
        bool added = false;
        foreach (string command in commands) added |= opened.Add(command);
        if (!chosen) On = true;
        if (added || !chosen) Bump();
    }

    // keyboard.disclosure.set: "on", "off", or none to toggle; why another argument does nothing, or null.
    public static string? Unavailable(string? argument) => argument is null or "on" or "off" ? null : "nothing to do for " + argument;

    public void Set(string? argument)
    {
        if (Unavailable(argument) != null) return;
        chosen = true; On = argument == null ? !On : argument == "on"; Bump();
    }

    // A key's use (its full name, as Keymap.KeyName writes it): the first one quietens a disclosed key.
    public void Use(string key) { if (used.Add(key)) Bump(); }

    // What disclosure makes of a key bound to this command, or null when it changes nothing.
    public KeyCapState? State(string? command, string key) =>
        !On || command == null || !opened.Contains(command) ? null : used.Contains(key) ? KeyCapState.Bound : KeyCapState.Disclosed;

    // The used keys, one per line in ordinal order, for the host's store; Restore adds a stored set back.
    public string Store() => string.Join("\n", used.OrderBy(k => k, StringComparer.Ordinal));
    public void Restore(string stored)
    {
        bool added = false;
        foreach (string key in stored.Split('\n', StringSplitOptions.RemoveEmptyEntries)) added |= used.Add(key.Trim());
        if (added) Bump();
    }

    private void Bump() { Version++; Safe.Raise(Changed); }
}

// The round of the ADR changes, P11 (ADR-D01.74, revision 7): a command goes to another key, two key sets are compared, and a set is read in
// from a file. Nothing here has keys of its own: each step makes a new Keymap from the one in force, which the window takes or refuses.

// One of the three ways that no key set takes away: its name, its key, and why it stays.
public sealed record KeyWay(string Name, string Key, string Says);

// What stays on its key, in one place. The engine keeps the same and refuses the rest when the keys are written (rust/c600-overlay/src/lay.rs, kept
// and bind); the window says so before the move. A test reads the engine's list, so that the two cannot drift apart.
public sealed class KeyKeep
{
    public static readonly KeyWay Esc = new("Esc", "Escape", "Esc closes what is open and stops what runs, so it stays as it is");
    public static readonly KeyWay Exit = new("The exit", "Alt+F4", "Alt+F4 closes the program, so it stays as it is");
    // No key of a set: a modifier alone binds nothing, and while the program starts no set is read yet.
    public static readonly KeyWay SafeMode = new("The way into safe mode", "Shift", "Shift held while the program starts is the way into safe mode, so it stays as it is");
    public static readonly IReadOnlyList<KeyWay> Ways = Array.AsReadOnly(new[] { Esc, Exit, SafeMode });
    public static readonly IReadOnlyList<string> Rows = Array.AsReadOnly(new[] { "command.find", "settings.show" });
    public const string ExitRow = "app.exit";
    private readonly CommandRegistry registry;
    private readonly Dictionary<string, string> kept = new(StringComparer.Ordinal);

    public KeyKeep(CommandRegistry registry, Keymap shipped, SeatKeys? seats)
    {
        this.registry = registry;
        foreach (Binding binding in shipped.Bindings.Where(b => OfCommand(b.Command) != null)) kept.TryAdd(binding.Key, $"{binding.Key} stays with {KeyMapModel.Label(binding, registry)}");
        foreach (string key in seats == null ? Array.Empty<string>() : seats.Retained.Select(r => r.Key).Concat(seats.Held.Select(h => h.Key))) kept.TryAdd(key, $"{key} stays with the twists of Jumble");
    }

    public static bool Modifier(string key) => key is "Shift" or "Ctrl" or "Alt" or "Meta";

    /// <summary>Why nothing else goes on this key and its command does not leave it, or null. It holds in every place: the engine keeps a key, not a place.</summary>
    public string? OfKey(string key) => Ways.FirstOrDefault(way => way.Key == key)?.Says ?? (Modifier(Keymap.KeyOf(key)) ? $"{key} alone is no key for a command" : kept.GetValueOrDefault(key));

    /// <summary>Why this command stays on its keys, or null.</summary>
    public string? OfCommand(string command) => !registry.Commands.TryGetValue(command, out ChromeCommand? row) ? null
        : row.Kind == "commit" ? $"{row.Label} changes the solve, so it stays on its keys" : Rows.Contains(command) ? $"{row.Label} stays on its keys" : null;

    /// <summary>Whether a press goes to the window also while the keys are tried: the three ways, and a key of the solver's own for the exit.</summary>
    public static bool Passes(Keymap keys, string chord, IEnumerable<string> contexts) =>
        Ways.Any(way => way.Key == chord) || Modifier(Keymap.KeyOf(chord)) || keys.Resolve(chord, contexts)?.Command == ExitRow;
}

// What a move would do, before anything is changed. Free: nothing stands there. Taken: Holder does, and the solver chooses. Same: it is there already.
// Kept: it cannot be done, and Says is why. Notes name what the key does in other places.
public enum KeyAnswer { Free, Taken, Same, Kept }
public enum KeyChoice { Swap, Take, Leave }
public sealed record KeyMove(KeyAnswer Answer, Binding What, string To, Binding? Holder, string Says)
{
    public IReadOnlyList<string> Notes { get; init; } = Array.Empty<string>();
    // A command without a key has none to give in return, and what no set binds can take none.
    public IReadOnlyList<KeyChoice> Choices => Answer != KeyAnswer.Taken ? Array.Empty<KeyChoice>() : What.Key.Length > 0 && Holder != null ? new[] { KeyChoice.Swap, KeyChoice.Take, KeyChoice.Leave } : new[] { KeyChoice.Take, KeyChoice.Leave };
}

public static class KeyMoves
{
    public const string Meanwhile = "the keys changed meanwhile";
    public static string Word(KeyChoice choice) => choice switch { KeyChoice.Swap => "Swap", KeyChoice.Take => "Take it", _ => "Leave" };
    private static string In(string context) => KeyMapModel.Where.TryGetValue(context, out string? place) ? " (" + place + ")" : "";

    /// <summary>What moving this command to that key would do. A command that has no key yet comes with the empty one. Other names what this window
    /// does with a key that no set binds: a program of the solver's own, a chord of the live session, or a turn of the grip. Such a key is taken too, and
    /// never goes without the solver's choice.</summary>
    public static KeyMove Ask(Keymap now, KeyKeep keep, CommandRegistry registry, Binding what, string to, Func<string, string?>? other = null)
    {
        KeyMove No(string why) => new(KeyAnswer.Kept, what, to, null, why);
        if (what.Key.Length > 0 && !now.Bindings.Contains(what)) return No(Meanwhile);
        string name = KeyMapModel.Label(what, registry);
        if (keep.OfCommand(what.Command) is { } stays) return No(stays);
        if (what.Key == to) return new(KeyAnswer.Same, what, to, null, $"{to} runs {name} already");
        if ((what.Key.Length > 0 ? keep.OfKey(what.Key) : null) is { } from) return No(from);
        if (keep.OfKey(to) is { } there) return No(there);
        Binding? holder = now.Bindings.FirstOrDefault(b => b.Key == to && b.Context == what.Context);
        if (holder != null && keep.OfCommand(holder.Command) is { } held) return No($"{to} is taken: {held}");
        if (holder != null && holder.Command == what.Command && holder.Argument == what.Argument) return new(KeyAnswer.Same, what, to, holder, $"{to} runs {name} already");
        try { _ = Over(now, registry, new[] { (to, what.Context, (Binding?)what) }); }
        catch (FormatException) { return No($"{to} is no key for a command"); }
        // Said before the yes: where the key goes on doing something else, and what it hides where the command goes.
        var notes = new List<string>();
        if (what.Context == Keymap.Global)
            notes.AddRange(now.Bindings.Where(b => b.Key == to && b.Context != Keymap.Global).Select(b => $"{to} stays {KeyMapModel.Label(b, registry)}{In(b.Context)}"));
        else if (now.Bindings.FirstOrDefault(b => b.Key == to && b.Context == Keymap.Global) is { } hidden) notes.Add($"It hides {KeyMapModel.Label(hidden, registry)} there");
        if (holder == null && other?.Invoke(to) is { } own) return new(KeyAnswer.Taken, what, to, null, $"{to} is taken by {own}") { Notes = notes.Append($"\"{Word(KeyChoice.Take)}\" leaves {own} without this key").ToArray() };
        if (holder == null) return new(KeyAnswer.Free, what, to, null, $"{to} is free{In(what.Context)}") { Notes = notes };
        string[] left = now.Bindings.Where(b => b.Command == holder.Command && b.Argument == holder.Argument && b != holder).Select(b => b.Key).Distinct().ToArray();
        string label = KeyMapModel.Label(holder, registry);
        notes.Add(left.Length == 0 ? $"\"{Word(KeyChoice.Take)}\" leaves {label} without a key" : $"{label} also has {string.Join(", ", left)}");
        return new(KeyAnswer.Taken, what, to, holder, $"{to} is taken by {label}{In(holder.Context)}") { Notes = notes };
    }

    /// <summary>The keys after the move, or null where there is none. Only the two keys that the move names change.</summary>
    public static Keymap? Done(Keymap now, CommandRegistry registry, KeyMove move, KeyChoice choice)
    {
        if (choice == KeyChoice.Leave || move.Answer is KeyAnswer.Kept or KeyAnswer.Same || move.Answer == KeyAnswer.Taken && !move.Choices.Contains(choice)) return null;
        var changes = new List<(string Key, string Context, Binding? What)> { (move.To, move.What.Context, move.What) };
        if (move.What.Key.Length > 0) changes.Add((move.What.Key, move.What.Context, choice == KeyChoice.Swap ? move.Holder : null));
        return Over(now, registry, changes);
    }

    /// <summary>These keys with other bindings at the named places; null takes one away. The radial menus stay.</summary>
    public static Keymap Over(Keymap keys, CommandRegistry registry, IEnumerable<(string Key, string Context, Binding? What)> changes) =>
        Keymap.Parse("{\"format\":\"magic600-design-keymap\",\"version\":1,\"radials\":{},\"bindings\":" + Json(changes) + "}", registry, keys);

    /// <summary>Bindings in the form that the solver's customisations and a key file keep: an empty command takes the shipped one away.</summary>
    public static string Json(IEnumerable<(string Key, string Context, Binding? What)> changes) => JsonSerializer.Serialize(changes.Select(change =>
    {
        var one = new Dictionary<string, string> { ["key"] = change.Key, ["context"] = change.Context, ["command"] = change.What?.Command ?? "" };
        if (change.What?.Argument is { } argument) one["argument"] = argument;
        if (change.What?.Label is { } label) one["label"] = label;
        return one;
    }));

    /// <summary>What makes these keys out of the shipped ones, in one order.</summary>
    public static IReadOnlyList<(string Key, string Context, Binding? What)> Differences(Keymap shipped, Keymap keys)
    {
        static Dictionary<(string, string), Binding> Of(Keymap map) => map.Bindings.GroupBy(b => (b.Key, b.Context)).ToDictionary(g => g.Key, g => g.First());
        Dictionary<(string, string), Binding> was = Of(shipped), now = Of(keys);
        return was.Keys.Union(now.Keys).OrderBy(k => k.Item2, StringComparer.Ordinal).ThenBy(k => k.Item1, StringComparer.Ordinal)
            .Where(k => was.GetValueOrDefault(k) != now.GetValueOrDefault(k)).Select(k => (k.Item1, k.Item2, now.GetValueOrDefault(k))).ToArray();
    }

    // The editor and a preview lie over the chosen view, whose key comes through where they have none.
    public const string Under = "what the chosen view has";

    /// <summary>Every key that does something else with the other set, place by place, and what it does there: also where a key of everywhere comes
    /// through or is hidden. KeyMapModel.Changes compares the lists; this compares what the solver meets.</summary>
    public static IReadOnlyList<KeyChange> Meanings(Keymap before, Keymap after, CommandRegistry registry)
    {
        string? Does(Keymap keys, string key, string context)
        {
            if (keys.Resolve(key, new[] { context }) is { } own) return KeyMapModel.Label(own, registry);
            return context is "editor" or "preview" ? Under : context != Keymap.Global && keys.Resolve(key, new[] { Keymap.Global }) is { } through ? KeyMapModel.Label(through, registry) : null;
        }
        Binding? Runs(Keymap keys, string key, string context) => keys.Resolve(key, context is "editor" or "preview" ? new[] { context } : new[] { context, Keymap.Global });
        return Differences(before, after).Where(d => Runs(before, d.Key, d.Context) is var a && Runs(after, d.Key, d.Context) is var b && (a?.Command != b?.Command || a?.Argument != b?.Argument))
            .Select(d => new KeyChange(d.Key, d.Context, Does(before, d.Key, d.Context), Does(after, d.Key, d.Context))).ToArray();
    }
}

// A key set as a file (rust/c600-overlay/src/keys.rs): {"format":"600-cell-keys-1","name","bindings"}, the bindings over the shipped keys, in the form of
// the solver's customisations. The engine writes, checks and applies it; the window reads the same bytes only to name each key that changes.

// A binding of the file that is not read in: Wanted is what the file has there, in words, and null where it takes the key's command away.
public sealed record KeyRefusal(string Key, string Why, string Context = Keymap.Global) { public string? Wanted { get; init; } }

// A set that was read. Taken: its bindings over the shipped keys without those that are refused, an empty command for a key that it empties, and the keys of
// the solver's own programs, which Keys cannot have because the window has no such rows.
public sealed record KeySetFile(string Name, string Sha256, Keymap Keys, IReadOnlyList<KeyRefusal> Refused, IReadOnlyList<Binding> Taken)
{
    public const string Format = "600-cell-keys-1", ExportRow = "file.keymap.export", CheckRow = "file.keymap.check", ApplyRow = "file.keymap.apply", Programs = "tool.";
    // A name has as many characters as the engine gives one.
    public const int Most = 256 * 1024, LongestName = 200;
    public const string TooLarge = "the file is larger than a key set can be", Unread = "the file does not read as a key set";

    public static bool Own(string command) => command.StartsWith(Programs, StringComparison.Ordinal);
    public static string LabelOf(Binding binding, CommandRegistry registry) => Own(binding.Command) ? "your program " + binding.Command[Programs.Length..] : KeyMapModel.Label(binding, registry);

    /// <summary>The set in these bytes, or why there is none. A command that this build does not have, a key bound twice or a broken file refuses the whole
    /// file. A key that stays where it is only refuses itself, by name.</summary>
    public static (KeySetFile? Set, string? Why) Read(byte[] bytes, CommandRegistry registry, Keymap shipped, KeyKeep keep)
    {
        if (bytes.Length > Most) return (null, TooLarge);
        try
        {
            using JsonDocument file = J.Parse(new System.Text.UTF8Encoding(false, true).GetString(bytes));
            JsonElement root = file.RootElement;
            J.Keys(root, "the key set", "format", "name", "bindings");
            if (J.Text(root, "format") is var format && format != Format) return (null, $"the file has the format {format}, and this program reads {Format}");
            string name = J.Text(root, "name");
            if (name.EnumerateRunes().Count() > LongestName || name.Any(char.IsControl)) return (null, "the key set's name is too long or has a line break");
            Binding[] all = root.GetProperty("bindings").EnumerateArray().Select(One).ToArray();
            // All of it has to read, also what is refused after. Of the three ways nothing is asked: a modifier alone is no key that could be bound.
            _ = Over(all.Where(one => KeyKeep.Ways.All(way => way.Key != one.Key)), registry, shipped);
            var refused = new List<KeyRefusal>(); var taken = new List<Binding>();
            foreach (Binding one in all)
            {
                Binding? stands = shipped.Resolve(one.Key, new[] { one.Context });
                if (stands != null && stands.Command == one.Command && stands.Argument == one.Argument) continue;
                if ((keep.OfKey(one.Key) ?? keep.OfCommand(one.Command)) is { } why) refused.Add(new KeyRefusal(one.Key, why, one.Context) { Wanted = one.Command.Length == 0 ? null : LabelOf(one, registry) }); else taken.Add(one);
            }
            return (new KeySetFile(name, Document.Hash(bytes), Over(taken, registry, shipped), refused, taken), null);
        }
        catch (Exception wrong) when (wrong is JsonException or FormatException or KeyNotFoundException or InvalidOperationException or ArgumentException)
        { return (null, wrong is FormatException ? Unread + ": " + wrong.Message : Unread); }
    }

    private static Binding One(JsonElement one)
    {
        foreach (JsonProperty part in one.EnumerateObject()) if (part.Name is not ("key" or "context" or "command" or "argument" or "label")) throw J.Error(part.Name, "unknown in a binding");
        string? Given(string name) => one.TryGetProperty(name, out JsonElement given) ? J.String(given, name) : null;
        return new Binding(J.Text(one, "key"), J.Text(one, "context"), one.GetProperty("command").GetString() ?? throw J.Error("command", "expected a text"), Given("argument"), Given("label"));
    }

    // The window has no row of an own program: its key is empty there.
    private static Keymap Over(IEnumerable<Binding> bindings, CommandRegistry registry, Keymap shipped) =>
        KeyMoves.Over(shipped, registry, bindings.Select(one => (one.Key, one.Context, one.Command.Length == 0 || Own(one.Command) ? null : one)).ToArray());

    /// <summary>The same set without what the engine refuses, which has the last word. Its reasons name the place where that is not everywhere.</summary>
    public KeySetFile Without(IReadOnlyList<KeyRefusal> engine, CommandRegistry registry, Keymap shipped)
    {
        bool Gone(Binding one) => engine.Any(no => no.Key == one.Key && no.Context == one.Context);
        Binding[] left = Taken.Where(one => !Gone(one)).ToArray();
        // The engine names a row by its id, and the screen by its label.
        string Said(string why) => System.Text.RegularExpressions.Regex.Replace(why, @"[a-z0-9_]+(?:\.[a-z0-9_]+)+", id => registry.Commands.TryGetValue(id.Value, out ChromeCommand? row) ? row.Label : Own(id.Value) ? "your program " + id.Value[Programs.Length..] : id.Value);
        KeyRefusal[] more = engine.Where(no => !Refused.Any(own => own.Key == no.Key && own.Context == no.Context)).Select(no => Taken.FirstOrDefault(one => one.Key == no.Key && one.Context == no.Context) is { Command.Length: > 0 } wanted ? no with { Why = Said(no.Why), Wanted = LabelOf(wanted, registry) } : no with { Why = Said(no.Why) }).ToArray();
        return this with { Keys = Over(left, registry, shipped), Taken = left, Refused = Refused.Concat(more).ToArray() };
    }

    /// <summary>Every key that does something else once the set stands over the shipped keys in place of the solver's own, in the engine's way of counting:
    /// one for each key in each place, whose command or argument is another one. Programs: the keys of the solver's own programs now, by key and place. Other:
    /// what the window does everywhere with a key that no set binds.</summary>
    public IReadOnlyList<KeyChange> Lists(Keymap now, IReadOnlyDictionary<(string Key, string Context), string> programs, Keymap shipped, CommandRegistry registry, Func<string, string?> other)
    {
        // The command that stands for what no set binds: no row has the empty one.
        Binding? Else(string key, string context) => context == Keymap.Global && other(key) is { } own ? new Binding(key, context, "", null, own) : null;
        static Binding? At(Keymap keys, string key, string context) => keys.Resolve(key, new[] { context });
        string Said(Binding one) => one.Command.Length == 0 ? one.Label! : LabelOf(one, registry);
        var own = KeyMoves.Differences(shipped, now).ToDictionary(one => (one.Key, one.Context), one => one.What); var file = Taken.ToDictionary(one => (one.Key, one.Context));
        var changes = new List<KeyChange>(); List<string> places = Keymap.Contexts.ToList();
        foreach (var (key, context) in own.Keys.Union(programs.Keys).Union(file.Keys).OrderBy(at => at.Key, StringComparer.Ordinal).ThenBy(at => places.IndexOf(at.Context)))
        {
            // A key that the solver emptied does nothing, also where the window has something of its own there.
            Binding? was = programs.TryGetValue((key, context), out string? program) ? new Binding(key, context, program, null, null) : own.TryGetValue((key, context), out Binding? mine) ? mine : At(now, key, context) ?? Else(key, context);
            Binding? will = file.TryGetValue((key, context), out Binding? one) ? one.Command.Length == 0 ? null : one : At(shipped, key, context) ?? Else(key, context);
            if (was?.Command != will?.Command || was?.Argument != will?.Argument) changes.Add(new KeyChange(key, context, was == null ? null : Said(was), will == null ? null : Said(will)));
        }
        return changes;
    }

    /// <summary>What the overlay's preview takes to read a checked set in (m6h_overlay_preview): the file and the digest of the bytes that the check was of.
    /// Its commit is the row file.keymap.apply, one step of the layout's history.</summary>
    public string Request(string file) => JsonSerializer.Serialize(new { keys = new { file, sha256 = Sha256 } });
    public static string CheckArgs(string file) => JsonSerializer.Serialize(new { file });
    public static string ExportArgs(string revision, string file) => $"{{\"destination\":{JsonSerializer.Serialize(file)},\"keymap\":{revision}}}";

    /// <summary>The name that the engine gives a set which is saved as this file (name_of): the file's name without its folder and its last ending.</summary>
    public static string NameOf(string file)
    {
        string last = file[(file.LastIndexOfAny(new[] { '/', '\\' }) + 1)..]; int dot = last.LastIndexOf('.');
        string name = string.Concat((dot < 0 ? last : last[..dot]).EnumerateRunes().Where(one => !System.Text.Rune.IsControl(one)).Take(LongestName));
        return string.IsNullOrWhiteSpace(name) ? "Keys" : name;
    }
}

// The engine's word on a key file, of which bytes of which file it is, how many keys are new, changed and lost, one for each key in each place, and what it
// refuses. It ends its reason with the place where that is not everywhere.
public sealed record KeyFileCheck(string File, string Sha256, string Name, long New, long Changed, long Lost, IReadOnlyList<KeyRefusal> Refused)
{
    public static KeyFileCheck? Read(string? answer) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument told = J.Parse(answer);
        JsonElement root = told.RootElement;
        long Count(string name) => root.GetProperty(name).GetInt64() is >= 0 and var n ? n : throw new FormatException(name);
        string Text(JsonElement of, string name) => of.GetProperty(name).GetString() ?? throw new FormatException(name);
        KeyRefusal One(JsonElement one)
        {
            string why = Text(one, "why"); string? place = Keymap.Contexts.FirstOrDefault(context => why.EndsWith(" (" + context + ")", StringComparison.Ordinal));
            return new KeyRefusal(Text(one, "key"), RowWords.Plain(place == null ? why : why[..^(place.Length + 3)]) ?? "it cannot be changed", place ?? Keymap.Global);
        }
        return new KeyFileCheck(Text(root, "file"), Text(root, "sha256"), Text(root, "name"), Count("new"), Count("changed"), Count("lost"), root.GetProperty("refused").EnumerateArray().Select(One).ToArray());
    });

    /// <summary>Whether the window can name every key that the engine counts. Where it cannot, the set is not offered.</summary>
    public bool Names(IReadOnlyList<KeyChange> lists) => lists.Count(c => c.Before == null) == New && lists.Count(c => c.Before != null && c.After != null) == Changed && lists.Count(c => c.After == null) == Lost;
}
