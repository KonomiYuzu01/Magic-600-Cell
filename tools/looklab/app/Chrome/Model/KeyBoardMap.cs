using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The page "Keys" (ADR-D01.74, revision 7; window package P11): the key board with its three pages, the search by word and by a key, the
// keys that are only tried, a command that goes to another key, two sets side by side, and a set as a file. It keeps no keys: what stands is the
// window's, read each time. What a press says and where it goes is decided here, so the frame asks Press before it routes a key.

public enum KeyPage { Views, Editor, Jumble }

// What the page asks of the window.
public interface IKeysHost
{
    // The keys in force, and the shipped ones, where "Back" goes.
    Keymap Keys { get; }
    Keymap Shipped { get; }
    string SetName { get; }
    // A shipped set that lies over the solver's own keys now, by its name, or null. No file has its keys.
    string? Preset => null;
    // The keys of the solver's own programs, by key and place. The window has no rows for them, so Keys has an empty key there.
    IReadOnlyDictionary<(string Key, string Context), string> Programs => NoPrograms;
    private static readonly IReadOnlyDictionary<(string Key, string Context), string> NoPrograms = new Dictionary<(string, string), string>();
    // These keys from now on, as one step of the layout's history. Null: they are in force. Else why not, and then nothing has changed. A key of an own
    // program goes where these keys have a command there, and where it is one of the freed ones; every other one stays.
    string? Take(Keymap keys, IReadOnlyCollection<(string Key, string Context)> freed, UserEvent asked);
    // What this window does everywhere with a key that no set binds, or null: a key of the live session, a turn of the grip.
    string? Other(string key) => null;
    // Whether the finder offers this command here. One that it does not gets no key.
    bool Offers(string command) => true;
    // The bytes of a file, or why they cannot be read.
    (byte[]? Bytes, string? Why) Bytes(string file);
    // file.keymap.export and file.keymap.check. Both are jobs: their end comes to KeyBoardMap.Take.
    SentCall Send(string row, string args, UserEvent? asked, string? expect = null);
    // Puts a checked set in force as one step of the layout's history: the overlay's preview of this request, and its commit at the solver's yes
    // (file.keymap.apply). Null: it is in force, and Keys has it. Else why not, and then nothing has changed.
    string? ReadIn(string request, UserEvent asked);
    // The solver's own keys as file.keymap.export names them ("keymap" of m6h_overlay_state), as JSON text, and the opening that a call is for; null while
    // no solve is open or the program runs without the solver's changes.
    (string Revision, string Opening)? Kept { get; }
    // Whether the file is there already, so that the solver is asked (services.rs, "exists").
    bool IsThere(SentCall sent);
}

// A press: whether it goes on to the window, and what the page says of it.
public sealed record KeyPress(bool Passes, string? Says);
// A command that the search found: with its key, or with none. Stays is why it has no other key, or null.
public sealed record KeyHit(Binding What, string Label, KeyPage Page, string? Stays);
// A set that was read from a file, before the yes: every key that changes, what is refused, and why it cannot be taken, or null. Over and OverPrograms are
// the keys that it was compared with.
public sealed record KeyReading(string File, KeySetFile? Set, Keymap Over, IReadOnlyList<KeyChange> Changes, IReadOnlyList<KeyRefusal> Refused, string? Why)
{
    public IReadOnlyDictionary<(string Key, string Context), string> OverPrograms { get; init; } = new Dictionary<(string, string), string>();
    public string Head => Set == null ? Why! : Why ?? $"{Set.Name}: {Counted(Changes.Count(c => c.Before == null), "new")}, {Counted(Changes.Count(c => c.Before != null && c.After != null), "changed")}, "
        + $"{Counted(Changes.Count(c => c.After == null), "lost")}, {Counted(Refused.Count, "refused")}";
    private static string Counted(int n, string what) => (n == 0 ? "none" : n.ToString(System.Globalization.CultureInfo.InvariantCulture)) + " " + what;
}

// Moving and growing of the picture, in units of a key's width.
public sealed class KeyBoardView
{
    public const float Least = .5f, Most = 3f;
    public float X { get; private set; }
    public float Y { get; private set; }
    public float Zoom { get; private set; } = 1;
    public void Pan(float x, float y) { if (float.IsFinite(x) && float.IsFinite(y)) (X, Y) = (X + x, Y + y); }
    // What lies under the pointer stays there.
    public void By(float factor, float atX, float atY)
    {
        if (!float.IsFinite(factor) || factor <= 0 || !float.IsFinite(atX) || !float.IsFinite(atY)) return;
        float next = Math.Clamp(Zoom * factor, Least, Most);
        (X, Y, Zoom) = (atX - (atX - X) / Zoom * next, atY - (atY - Y) / Zoom * next, next);
    }
    public void Whole() => (X, Y, Zoom) = (0, 0, 1);
}

public sealed class KeyBoardMap(IKeysHost host, CommandRegistry registry, KeyKeep keep, SeatKeys? seats = null)
{
    public const string TryWord = "Try keys", BackWord = "Back to the shipped keys", NoMove = "nothing was changed";
    public const string NoKeys = "Your keys go to a file and come from one while a solve is open and the program runs with your changes", Checking = "Checking the file\u2026", Saving = "Saving the keys\u2026";
    public const string Changes = "the file changes no key", Uncounted = "the program counts other keys in this file than can be named here, so it is not read in", OtherBytes = "the file changed while it was read: read it in again";
    public const string OtherSolve = "another solve is open now: read the file in again", ShippedAlready = "All keys are the shipped ones already";
    private readonly HashSet<string> down = new(StringComparer.Ordinal);
    private string query = "";
    // The jobs on their way, and the opening of the solve that they are for. Shipped goes with the check, for the keys that the set stands over.
    private readonly EarlyEnds<(CommandReceipt Receipt, string? Result)> early = new();
    private (ulong Job, string File)? saves; private ulong? checks; private string? opening;
    private (string Name, Keymap Keys, (string Name, Keymap Keys)? Beside)? compared;

    public event Action? Changed;
    public KeyPage Page { get; private set; }
    public string View { get; private set; } = "global-view";
    public bool Preview { get; private set; }
    public (bool Ctrl, bool Alt, bool Shift) Held { get; private set; }
    public KeyBoardView Sight { get; } = new();
    // A press only says what the key does.
    public bool Trying { get; private set; }
    // The next key is what is looked for; it leaves "Try keys" as it is.
    public bool ByKey { get; private set; }
    // The command that waits for its new key.
    public Binding? Chosen { get; private set; }
    // A taken key: the solver chooses.
    public KeyMove? Asked { get; private set; }
    public KeyReading? Reading { get; private set; }
    // Two sets side by side: only the keys that differ, with what each does in the one (Before) and in the other (After). Beside is null for the keys in
    // force, which are read each time.
    public (string Name, string Beside, IReadOnlyList<KeyChange> Changes)? Compared =>
        compared is not { } of ? null : (of.Name, of.Beside?.Name ?? host.SetName, KeyMoves.Meanings(of.Beside?.Keys ?? host.Keys, of.Keys, registry));
    public bool Busy => saves != null || checks != null;
    // The key that was pressed last while the keys are tried or looked for, and what the page says.
    public string? Pressed { get; private set; }
    public string? Line { get; private set; }
    // The file that an export would write over, until the solver says yes or leaves it.
    public string? Overwrite { get; private set; }

    public string Query { get => query; set { if (query == value) return; (query, Pressed) = (value, null); Draw(); } }

    private void Draw() => Safe.Raise(Changed);
    private void Say(string? line) { Line = line; Draw(); }

    public void Show(KeyPage page, string? view = null, bool preview = false)
    {
        (Page, View, Preview) = (page, view is "local-view" or "global-view" ? view : View, preview);
        Draw();
    }
    public void Hold(bool ctrl, bool alt, bool shift) { Held = (ctrl, alt, shift); Draw(); }

    // The places whose keys the page shows, the first one first.
    public IReadOnlyList<string> Contexts => Keymap.Chain(Page == KeyPage.Editor ? new[] { "editor" } : Preview ? new[] { "preview" } : null, View);

    // Every key that is not as it was shipped.
    public IReadOnlyList<KeyChange> Moved => KeyMoves.Meanings(host.Shipped, host.Keys, registry);
    private string? Other(string key) => host.Programs.TryGetValue((key, Keymap.Global), out string? own) ? Program(own) : host.Other(key);

    public IReadOnlyList<IReadOnlyList<KeyCap>> Caps() => KeyMapModel.Mark(KeyMapModel.Caps(host.Keys, registry, Contexts, Held.Ctrl, Held.Alt, Held.Shift, down, seats: Page == KeyPage.Jumble ? seats : null),
        KeyMapModel.Changes(host.Shipped, host.Keys, registry), Held.Ctrl, Held.Alt, Held.Shift);

    /// <summary>Why this key of the picture stays as it is, or null.</summary>
    public string? Stays(string cap)
    {
        string key = Keymap.KeyName(Held.Ctrl, Held.Alt, Held.Shift, cap);
        return keep.OfKey(key) ?? (host.Keys.Resolve(key, Contexts) is { } here ? keep.OfCommand(here.Command) : null);
    }

    // ---- presses --------------------------------------------------------------------------------------------------------------------------------

    /// <summary>The page's word on a press, before the window routes it. Esc, the way into safe mode and the exit go on in every state; a page that is not
    /// tried, asked or waiting leaves every key alone.</summary>
    public KeyPress Press(string chord, UserEvent asked)
    {
        if (KeyKeep.Passes(host.Keys, chord, Contexts)) return new(true, null);
        if (Chosen is { } what) { Chosen = null; Put(what, chord, asked); return new(false, Line); }
        // A question waits for its answer and not for a key that could be one.
        if (Asked != null) return new(false, Line);
        if (!Trying && !ByKey) return new(true, null);
        (ByKey, Pressed) = (false, chord);
        if (Trying) down.Add(Keymap.KeyOf(chord));
        Say(Does(chord));
        return new(false, Line);
    }

    public void Release(string key) { if (down.Remove(Keymap.KeyOf(key))) Draw(); }

    /// <summary>What the key does on this page, or where else it does something.</summary>
    public string Does(string chord)
    {
        if (host.Keys.Resolve(chord, Contexts) is { } here) return $"{chord}: {KeyMapModel.Label(here, registry)}{(KeyMapModel.Where.TryGetValue(here.Context, out string? place) ? " (" + place + ")" : "")}";
        if (Page == KeyPage.Jumble && seats != null && (seats.OfKey(chord) != null || seats.Retained.Any(r => r.Key == chord))) return keep.OfKey(chord)!;
        if (Other(chord) is { } own) return $"{chord}: {own}";
        string[] there = host.Keys.Bindings.Where(b => b.Key == chord).Select(b => KeyMapModel.Label(b, registry) + (KeyMapModel.Where.TryGetValue(b.Context, out string? at) ? " " + at : "")).ToArray();
        return there.Length == 0 ? $"{chord} does nothing" : $"{chord} does nothing here: {string.Join(", ", there)}";
    }

    public void Try(bool on) { (Trying, ByKey) = (on, false); Loose(); Draw(); }
    public void LookByKey() { ByKey = true; Draw(); }
    private void Loose() { down.Clear(); Pressed = null; }

    /// <summary>Esc and a press beside the page: lets go of the innermost thing that is open, and says whether there was one. Then the page closes.</summary>
    public bool Back()
    {
        if (Overwrite != null) Overwrite = null;
        else if (Asked != null) Asked = null;
        else if (Chosen != null) Chosen = null;
        else if (ByKey) ByKey = false;
        else if (Reading != null) (Reading, checks) = (null, null);
        else if (Trying) { Trying = false; Loose(); }
        else return false;
        Say(null);
        return true;
    }

    // Nothing of an open page goes on after it: no tried key, no question, no waiting command, no check. A file that is being written is, and how that ends
    // is still said.
    public void Close() { (Trying, ByKey, Chosen, Asked, Reading, compared, checks, Overwrite, query) = (false, false, null, null, null, null, null, null, ""); Loose(); Say(null); }

    // ---- the search ----------------------------------------------------------------------------------------------------------------------------

    /// <summary>The commands that the words or the pressed key name, by page and in the order of the command table. A command without a key comes too, so
    /// that it can be given one.</summary>
    public IReadOnlyList<KeyHit> Hits()
    {
        string[] words = query.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        Keymap keys = host.Keys;
        if (words.Length == 0 && Pressed == null) return Array.Empty<KeyHit>();
        KeyHit Hit(Binding one) => new(one, KeyMapModel.Label(one, registry), one.Context == "editor" ? KeyPage.Editor : KeyPage.Views, (one.Key.Length > 0 ? keep.OfKey(one.Key) : null) ?? keep.OfCommand(one.Command));
        if (words.Length == 0) return keys.Bindings.Where(b => b.Key == Pressed).Select(Hit).OrderBy(hit => hit.Page).ToArray();
        var at = registry.Order.Select((id, index) => (id, index)).ToDictionary(one => one.id, one => one.index, StringComparer.Ordinal);
        HashSet<string> bound = keys.Bindings.Select(b => b.Command).ToHashSet(StringComparer.Ordinal);
        return keys.Bindings.Concat(registry.Order.Where(id => !bound.Contains(id) && host.Offers(id)).Select(id => new Binding("", Keymap.Global, id, null, null))).Select(Hit)
            .Where(hit => WordSearch.Has(words, hit.Label, hit.What.Command, registry.ShippedAlias(hit.What.Command), hit.What.Key))
            .OrderBy(hit => hit.Page).ThenBy(hit => at.GetValueOrDefault(hit.What.Command, int.MaxValue)).ToArray();
    }

    // ---- moving --------------------------------------------------------------------------------------------------------------------------------

    /// <summary>Enter on a command: the next key is its new one.</summary>
    public void Choose(Binding what)
    {
        if ((keep.OfCommand(what.Command) ?? (what.Key.Length > 0 ? keep.OfKey(what.Key) : null)) is { } stays) { Say(stays); return; }
        (Chosen, Asked) = (what, null);
        Say($"Press the new key for {KeyMapModel.Label(what, registry)}");
    }

    /// <summary>A command on a key, by a drag or by a press. A free key takes it at once; a taken one asks.</summary>
    public void Put(Binding what, string key, UserEvent asked)
    {
        KeyMove move = KeyMoves.Ask(host.Keys, keep, registry, what, key, Other); (Chosen, Asked) = (null, null);
        if (move.Answer == KeyAnswer.Free) { Do(move, KeyChoice.Take, asked); return; }
        if (move.Answer == KeyAnswer.Taken) Asked = move;
        Say(move.Says);
    }

    /// <summary>The answer to the question. Keys that changed since it was asked ask again.</summary>
    public void Answer(KeyChoice choice, UserEvent asked)
    {
        if (Asked is not { } was) return;
        Asked = null;
        if (choice == KeyChoice.Leave) { Say(NoMove); return; }
        KeyMove now = KeyMoves.Ask(host.Keys, keep, registry, was.What, was.To, Other);
        if (now.Answer != was.Answer || now.Holder != was.Holder || !now.Notes.SequenceEqual(was.Notes)) { Asked = now.Answer == KeyAnswer.Taken ? now : null; Say($"{KeyMoves.Meanwhile}: {now.Says}"); return; }
        Do(now, choice, asked);
    }

    private void Do(KeyMove move, KeyChoice choice, UserEvent asked)
    {
        if (KeyMoves.Done(host.Keys, registry, move, choice) is { } after) Take(after, asked); else Say(NoMove);
    }

    // One way to the window for every change, which names each key that does something else now, those of own programs too.
    private bool Take(Keymap after, UserEvent asked, IReadOnlyCollection<(string Key, string Context)>? freed = null)
    {
        Keymap before = host.Keys; var programs = host.Programs.ToArray();
        if (host.Take(after, freed ?? Array.Empty<(string, string)>(), asked) is { } why) { Say($"{NoMove}: {why}"); return false; }
        string[] gone = programs.Where(one => !host.Programs.ContainsKey(one.Key)).OrderBy(one => one.Key.Key, StringComparer.Ordinal).Select(one => $"{one.Key.Key} was {Program(one.Value)}").ToArray();
        Say(string.Join("; ", gone.Prepend(KeyMapModel.Said(host.SetName, KeyMoves.Meanings(before, host.Keys, registry)))));
        return true;
    }
    private string Program(string row) => KeySetFile.LabelOf(new Binding("", "", row, null, null), registry);

    /// <summary>All keys as they were shipped, in one step. Nothing is written where they are so already.</summary>
    public void BackToShipped(UserEvent asked)
    {
        (Asked, Chosen) = (null, null);
        if (KeyMoves.Differences(host.Shipped, host.Keys).Count == 0 && host.Programs.Count == 0) { Say(ShippedAlready); return; }
        Take(host.Shipped, asked, host.Programs.Keys.ToArray());
    }

    /// <summary>One key as it was shipped, in one step. Its command comes back by a move as any other: where that takes a key from something, the solver is
    /// asked.</summary>
    public void BackKey(string key, string context, UserEvent asked)
    {
        string[] place = { context }; Keymap now = host.Keys, shipped = host.Shipped;
        Binding? was = shipped.Resolve(key, place), stands = now.Resolve(key, place);
        bool program = host.Programs.ContainsKey((key, context));
        if (was == stands && !program) { Say($"{key} is as it was shipped"); return; }
        static bool Same(Binding? a, Binding? b) => a?.Command == b?.Command && a?.Argument == b?.Argument && a?.Context == b?.Context;
        // Where the command stands now and did not stand before.
        Binding? Strayed(Binding of) => now.Bindings.FirstOrDefault(b => Same(b, of) && !Same(shipped.Resolve(b.Key, place), of));
        if (was != null) { Put(Strayed(was) ?? was with { Key = "" }, key, asked); return; }
        // Nothing stood here: what does goes to the key that it had, or has none again.
        if (stands != null && shipped.Bindings.FirstOrDefault(b => Same(b, stands) && !Same(now.Resolve(b.Key, place), stands)) is { } home) { Put(stands, home.Key, asked); return; }
        if (keep.OfKey(key) is { } stays) { Say(stays); return; }
        Take(KeyMoves.Over(now, registry, new[] { (key, context, (Binding?)null) }), asked, program ? new[] { (key, context) } : null);
    }

    // ---- sets --------------------------------------------------------------------------------------------------------------------------------------

    /// <summary>Puts another set beside the keys in force, or two sets side by side. Nothing changes by it; a null name puts the comparison away.</summary>
    public void Compare(string? name, Keymap? other, (string Name, Keymap Keys)? beside = null) { compared = name == null || other == null ? null : (name, other, beside); Draw(); }

    /// <summary>Reads a set in, for the solver to look at. Nothing changes by it. The engine checks the file as a job, and the list stands once that has ended.</summary>
    public void Read(string file)
    {
        (Asked, Chosen, Overwrite, Reading, checks) = (null, null, null, null, null);
        KeyReading Of(KeySetFile? set, string why) => new(file, set, host.Keys, Array.Empty<KeyChange>(), set?.Refused ?? Array.Empty<KeyRefusal>(), why) { OverPrograms = host.Programs };
        void No(string why) { Reading = Of(null, why); Say(why); }
        if (host.Kept is not { } kept) { No(NoKeys); return; }
        if (host.Preset is { } preset) { No($"{preset} lies over your own keys: choose the key set {KeySets.Default} first"); return; }
        (byte[]? bytes, string? unread) = host.Bytes(file);
        (KeySetFile? set, string? why) = bytes == null ? (null, unread ?? KeySetFile.Unread) : KeySetFile.Read(bytes, registry, host.Shipped, keep);
        if (set == null) { No(why!); return; }
        SentCall call = early.Around(() => host.Send(KeySetFile.CheckRow, KeySetFile.CheckArgs(file), null, Expect.Opening(kept.Opening)), out var ends);
        if (EarlyEnds<int>.Job(call) is { } job) { (checks, opening) = (job, kept.Opening); Reading = Of(set, Checking); Say(Checking); Early(call, ends, false); return; }
        if (SolveHistory.NotRun(call) is { } not) No(RowWords.Plain(not)!); else { Reading = Of(set, Checking); Told(call.Answer, null); }
        Early(ends);
    }

    // The ends that came while a call was under way, of its own job or of another one: each has its turn, whatever the call became.
    private void Early(IReadOnlyList<(CommandReceipt Receipt, string? Result)> ends) { foreach (var end in ends) Take(end.Receipt, end.Result); }

    // What came of a job before its call returned. The call's own receipt says it too, but for the result of a check that passed.
    private void Early(SentCall call, IReadOnlyList<(CommandReceipt Receipt, string? Result)> ends, bool whole)
    {
        Early(ends);
        if (call is { State: SentState.Ended, Receipt: { } over } && (whole || over.Outcome is not (CommandOutcome.Committed or CommandOutcome.NoEffect))) Take(over);
    }

    // The engine is the judge. What it refuses is said, and a set is not offered where the window cannot name key by key what the engine counts.
    private void Told(string? answer, string? failed)
    {
        if (Reading is not { Set: { } set } read) return;
        KeyFileCheck? check = failed == null ? KeyFileCheck.Read(answer) : null; string? why = failed ?? (check == null ? SessionFeed.Unreadable : check.File != read.File || check.Sha256 != set.Sha256 ? OtherBytes : Since(read));
        IReadOnlyList<KeyChange> lists = Array.Empty<KeyChange>();
        if (why == null)
        {
            set = set.Without(check!.Refused, registry, host.Shipped); lists = set.Lists(host.Keys, host.Programs, host.Shipped, registry, host.Other);
            why = !check.Names(lists) ? Uncounted : lists.Count == 0 ? Changes : null;
        }
        Reading = read with { Set = set, Changes = lists, Refused = set.Refused, Why = why };
        Say(Reading.Head);
    }

    // Why the keys are not those any more that the file was compared with, or null.
    private string? Since(KeyReading read) => KeyMoves.Differences(read.Over, host.Keys).Count == 0 && read.OverPrograms.Count == host.Programs.Count && read.OverPrograms.All(one => host.Programs.TryGetValue(one.Key, out string? program) && program == one.Value)
        ? null : $"{KeyMoves.Meanwhile}: read the file in again";

    /// <summary>The yes to what was shown, of the bytes that were checked and over the keys that they were compared with. It is one step.</summary>
    public void TakeReading(UserEvent asked)
    {
        if (Reading is not { Why: null, Set: { } set } read) return;
        Reading = null;
        if (Since(read) is { } moved) { Say(moved); return; }
        if (host.ReadIn(set.Request(read.File), asked with { Confirms = true }) is { } why) { Say($"{NoMove}: {RowWords.Plain(why)}"); return; }
        // What the window has now, and not what was promised.
        int other = KeyMoves.Differences(set.Keys, host.Keys).Count;
        Say(KeyMapModel.Said(set.Name, read.Changes) + (other == 0 ? "" : $"; {other} {(other == 1 ? "key is" : "keys are")} not as the file has {(other == 1 ? "it" : "them")}"));
    }

    /// <summary>Saves the solver's own keys as a file, whose name is the set's. A file that is there stays until the solver says that it goes.</summary>
    public void Save(string file, UserEvent asked, bool replace = false)
    {
        bool yes = replace && Overwrite == file; Overwrite = null;
        if (saves != null) { Say(Saving); return; }
        if (host.Kept is not { } kept) { Say(NoKeys); return; }
        SentCall call = early.Around(() => host.Send(KeySetFile.ExportRow, KeySetFile.ExportArgs(kept.Revision, file), asked, Expect.Opening(kept.Opening, yes)), out var ends);
        if (host.IsThere(call)) { There(file); Early(ends); return; }
        if (EarlyEnds<int>.Job(call) is { } job) { (saves, opening) = ((job, file), kept.Opening); Say(Saving); Early(call, ends, true); return; }
        Saved(file, SolveHistory.NotRun(call)); Early(ends);
    }

    private void There(string file) { Overwrite = file; Say($"{file} is there already. Write over it?"); }
    private void Saved(string file, string? why) => Say(why == SessionFeed.OutcomeUnknown ? $"It is not known whether {file} was saved: look at the file before you rely on it" : why != null ? $"{file} was not saved: {RowWords.Plain(why)}"
        : $"Saved {file}: the key set {KeySetFile.NameOf(file)}" + (host.Preset is { } preset ? $", your own keys without those of {preset}" : ""));

    /// <summary>A receipt of the session, with the result of its job as JSON text where it has one. The end of a check brings the list, and that of an export
    /// says what became of the file. Of a solve that went meanwhile no end comes any more.</summary>
    public void Take(CommandReceipt receipt, string? result = null)
    {
        if (receipt.Job != null && early.Keep((receipt, result))) return;
        bool done = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect; string why = receipt.Outcome == CommandOutcome.Unknown ? SessionFeed.OutcomeUnknown : RowWords.Plain(receipt.Message) ?? SolveAction.NotNow;
        if (receipt.Job is { } job && saves is { } save && save.Job == job)
        {
            saves = null;
            if (receipt is { Outcome: CommandOutcome.Refused, Code: "KN5:input.confirmation_required" } || host.IsThere(new SentCall(SentState.Ended, job) { Receipt = receipt })) There(save.File); else Saved(save.File, done ? null : why);
        }
        else if (receipt.Job is { } read && read == checks) { checks = null; Told(result, done ? null : why); }
        else if (Busy && receipt.Opening.Length > 0 && receipt.Opening != opening)
        {
            if (saves is { } lost) { saves = null; Saved(lost.File, SessionFeed.OutcomeUnknown); }
            if (checks != null) { checks = null; Reading = Reading is { } of ? of with { Why = OtherSolve } : null; Say(OtherSolve); }
        }
    }
}
