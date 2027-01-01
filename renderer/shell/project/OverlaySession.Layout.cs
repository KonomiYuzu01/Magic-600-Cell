using System;
using System.Collections.Generic;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell;

public sealed partial class OverlaySession
{
    private Func<bool>? _solve, _busy, _dragging;
    private Func<JsonElement?>? _layouts;
    private Func<string, bool>? _pane;
    private LayoutStep? _home;
    private UserEvent? _input;
    private readonly List<(LayoutStep Step, UserEvent Press, long By, bool Hand)> _pending = new();
    // How the data of an arrangement by hand begin, which the solve keeps and which is no step of its history (layer.rs, BY_HAND).
    private const string HandMark = "AAAA";
    private long _by;
    private bool _warned;
    // The steps that this window has sent to the open solve. They alone bring back the look that they were made in.
    private readonly HashSet<string> _sent = new(StringComparer.Ordinal);

    /// <summary>Whether the window takes up the arrangement of a solve that it opens, or leaves one: what it shows then is no
    /// change by the solver, unlike a step of the layout history that they take back.</summary>
    internal bool TakesUp { get; private set; }

    private void TakingUp(Action change)
    {
        bool outer = TakesUp;
        TakesUp = true;
        try { change(); }
        finally { TakesUp = outer; }
    }

    internal void BindLayouts(Func<bool> solve, Func<JsonElement?> read, Func<bool> busy, Func<bool> dragging, Func<string, bool> pane)
    {
        (_solve, _layouts, _busy, _dragging, _pane) = (solve, read, busy, dragging, pane);
        Within(() => TakingUp(OpenLayout));
    }

    internal void LayoutInput(UserEvent press) { if (_home != null) _input = press; }

    /// <summary>For the private record alone: the number of the input at work, 0 for none, and who hears which input changed the layout
    /// that is stored next. The frame is laid out again only in the next frame, when that input is over, so its number is kept at the
    /// change. Where nobody knows the input, 0 is told: the last press before a change need not be the one that made it.</summary>
    internal Func<long>? PressNow { get; set; }
    internal Action<long>? TellsPress { get; set; }
    internal void LayoutChangesNow() { if (PressNow?.Invoke() is > 0 and var at) _by = at; }
    internal void LayoutTaken() => _by = 0;

    private void OpenLayout()
    {
        if (_solve?.Invoke() != true || _window?.Tracker is not { Tracking: true } tracker) return;
        _home = new LayoutStep("Opened", tracker.Capture());
        (tracker.Journal, tracker.Arranged) = (Ran, Arranged);
        ReadLayouts();
    }

    private void LeaveLayout()
    {
        _pending.Clear();
        _sent.Clear();
        _input = null;
        _by = 0;
        _warned = false;
        if (_home != null && _window is { } window)
        {
            (window.Tracker.Journal, window.Tracker.Arranged) = (null, null);
            var home = _home.State.Split(LayoutTracker.Cut);
            home[0] = AsNow(InForce != null ? Over(LaidLook()) : home[0]);
            // The layout of before stands at its own arrangement: what was arranged is the left solve's.
            if (OwnPanes(home[1]) is { } own) (home[2], home[5]) = (own, "");
            home[^1] = _mark;
            window.Tracker.Picture(new[] { _home with { State = string.Join(LayoutTracker.Cut, home) } }, 0);
            window.Keeps?.LeaveSolve();
        }
        _home = null;
    }

    // A named run is a step of the solve. Changes with a new overlay mark already have their own transaction.
    private bool Ran(LayoutStep step)
    {
        if (MarkOf(_window!.Tracker.Current) != MarkOf(step)) return false;
        Waits(step, false);
        return true;
    }

    // What is arranged by hand is no step: the solve keeps it in its record. A run that waits to be stored has it too.
    private void Arranged(string state)
    {
        if (_pending.Count > 0 && !_pending[^1].Hand) { _pending[^1].Step.State = state; return; }
        _window!.Tracker.Layout.Arrange(state);
        Waits(_window.Tracker.Current, true);
    }

    // ----- the record: what stands, and after which step of the solve's log -----

    // The solve has one record (HandMark), written after each change of the layout, whoever made it. Its old parts are what stands, as
    // the programs before this one read them, and in the place of a step's name, beside what the customisations say of the look, this
    // line has the rest: the step of the log that it came after, by its number; the words of the sixth part; the arrangement that the
    // layout had of its own; and for each step that can go back or forth what that one did (LayoutWork), as places in the list of
    // arrangements. Which of two came last is said by the log's numbers alone.
    private const string RecordLine = "steps";
    private sealed record Row(string? Order, int Before, int Made, string Parts);
    private sealed record Stood(string? Order, int At, string Words, string? Given, Row[] Rows, string[] All);

    // The number of the log's step that the next undo or redo takes: "0" where it has none, null where no receipt says it.
    private string? StepNumber(string way)
    {
        if (_window!.Feed.Last == null) return null;
        if (Hint(way) is not { } hint) return "0";
        using JsonDocument read = JsonDocument.Parse(hint);
        return read.RootElement.TryGetProperty("target", out JsonElement target) ? target.GetRawText() : null;
    }

    // The steps of this window get their numbers in the log. While a change waits for the file, the log is a step away from them, but for
    // a run that it has taken just now, `made`.
    private void Numbered(bool made = false)
    {
        LayoutHistory layout = _window!.Tracker.Layout;
        if (Waiting != null && !made || StepNumber(UndoRow) is not { } number) return;
        layout.Steps[layout.Cursor].Order = number;
        if (layout.Cursor + 1 < layout.Steps.Count) layout.Steps[layout.Cursor + 1].Order = StepNumber(RedoRow);
    }

    // The step of this window that the log stands at: the one with its number. Else, after a way back or forth, the next one, where no
    // number of it is known; -1 where the log has a step that this window does not.
    private int Towards(string? way)
    {
        LayoutHistory layout = _window!.Tracker.Layout; string? number = StepNumber(UndoRow);
        for (int i = 0; number != null && i < layout.Steps.Count; i++) if (layout.Steps[i].Order == number) return i;
        int next = way == null ? -1 : layout.Cursor + (way == RedoRow ? 1 : -1);
        return number != null && next >= 0 && next < layout.Steps.Count && layout.Steps[next].Order != null ? -1 : next;
    }

    private string? Record()
    {
        LayoutHistory layout = _window!.Tracker.Layout; IReadOnlyList<LayoutStep> steps = layout.Steps; int at = layout.Cursor;
        string look = string.Join("\n", LaidLook().Select(value => value.Key + "=" + value.Value)), stands = steps[at].State;
        string[] parts = stands.Split(LayoutTracker.Cut);
        Numbered();
        // It has a bound (layer.rs, hand_data): the steps furthest away go first.
        for (int from = 0, to = steps.Count - 1; ;)
        {
            var all = new List<string>();
            int Place(string state) { string kept = string.Join(LayoutTracker.Cut, state.Split(LayoutTracker.Cut).Take(6)); int place = all.IndexOf(kept); if (place < 0) { place = all.Count; all.Add(kept); } return place; }
            Row[] rows = Enumerable.Range(from, to - from + 1).Select(i => i > from && steps[i].Work is { } work
                ? new Row(steps[i].Order, Place(work.Before), Place(work.Made), string.Join(" ", work.Parts.Where(part => part is not ("6" or "7")))) : new Row(steps[i].Order, -1, -1, "")).ToArray();
            string line = RecordLine + "=" + JsonSerializer.Serialize(new Stood(steps[at].Order, at - from, parts[5], Given(parts[1]), rows, all.ToArray()), Plainly);
            if (Pack(look.Length == 0 ? line : look + "\n" + line, stands, stands) is { } packed) return HandMark + packed;
            if (from == at && to == at) return null;
            if (to > at) to = at + (to - at) / 2; else from = at - (at - from) / 2;
        }
    }
    private static readonly JsonSerializerOptions Plainly = new() { Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    // What stands is kept again, when nothing runs and no button is down: now, or with the next picture.
    private void Keeps(UserEvent? press)
    {
        if (_home != null && press != null && (_pending.Count == 0 || !_pending[^1].Hand)) _pending.Add((_window!.Tracker.Current, press, 0, true));
    }

    // What the customisations say of the look: nothing where none are in force.
    private IReadOnlyDictionary<string, string> LaidLook() => InForce == null ? new Dictionary<string, string>() : Here().Look;
    // The arrangement that a layout has of its own now: the customisations', the program's, or a saved one's.
    private string? OwnPanes(string layout) => _window!.Layouts.Stored.GetValueOrDefault(InWindow(layout)) ?? _window.Keeps?.Stored(layout);
    private string? Given(string layout) => OwnPanes(layout) is { } own ? Stored(LayoutPreviews.CopyOf(_window!.Model), own) : null;

    private void Waits(LayoutStep step, bool hand)
    {
        if (_input == null) return;
        long by = _by;
        _by = 0;
        if (_pending.Count > 0 && ReferenceEquals(_pending[^1].Press, _input) && _pending[^1].Hand == hand)
        {
            if (by == 0) by = _pending[^1].By;
            _pending.RemoveAt(_pending.Count - 1);
        }
        if (hand || step.State != (_pending.Count == 0 ? _window!.Tracker.Current : _pending[^1].Step).State)
            _pending.Add((step, _input, by, hand));
        if (!_busy!() && !_dragging!()) Within(FlushLayout);
    }

    private void FlushLayout()
    {
        var tracker = _window!.Tracker;
        while (_pending.Count > 0)
        {
            var (step, press, by, hand) = _pending[0];
            _pending.RemoveAt(0);
            string? data = hand ? Record() : Pack(step.Name, tracker.Current.State, step.State);
            TellsPress?.Invoke(by);
            var sent = data == null ? null : Send("work.layout.set", JsonSerializer.Serialize(new { layout = new { hand1 = data } }), press);
            if (sent?.Receipt?.KeptLayout(hand) != true)
            {
                _pending.Clear();
                // What stands in the window by the solver's own hand stays there.
                if (!hand) tracker.Restore(tracker.Current);
                _window.Say(sent?.Why ?? sent?.Receipt?.Message ?? "The layout change could not be recorded", true);
                return;
            }
            _sent.Add(data!);
            if (hand) continue;
            tracker.Layout.Record(step.Name, step.State);
            Numbered(made: true);
            Keeps(press);
        }
    }

    // hand1 is a name and both arrangements, six parts each, Brotli in base64. Of the sixth part it has the maximised pair alone.
    private static string? Pack(string name, string from, string to)
    {
        static IEnumerable<string> Parts(string state)
        {
            string[] parts = state.Split(LayoutTracker.Cut)[..6]; parts[5] = LayoutTracker.Says(parts, LayoutTracker.Maximised) ? LayoutTracker.Maximised : "";
            return parts;
        }
        byte[] bytes = Encoding.UTF8.GetBytes(string.Join(LayoutTracker.Cut, Parts(from).Concat(Parts(to)).Prepend(name)));
        byte[] packed = new byte[6141];
        return bytes.Length <= 65536 && BrotliEncoder.TryCompress(bytes, packed, out int n, 5, 16)
            ? Convert.ToBase64String(packed, 0, n) : null;
    }

    private static bool Personal(string line) => OwnSettings.Holds("theme." + line.Split('=')[0]);
    private static string ForSolve(string look) => string.Join("\n", look.Split('\n').Where(line => !Personal(line)));
    private string WithSettings(string look) => string.Join("\n", ForSolve(look).Split('\n').Concat(_window!.Look.Store().Split('\n').Where(Personal)));

    // A solve brings back its arrangement and the density of its panels. The theme, the text size and the fine tuning are the
    // person's, as the settings are (owner, 28 December 2026): of a look that a solve was left in, the density alone is taken.
    private string AsNow(string look)
    {
        static bool Dense(string line) => line.StartsWith("density=", StringComparison.Ordinal);
        string? density = look.Split('\n').FirstOrDefault(Dense);
        return string.Join("\n", _window!.Look.Store().Split('\n').Select(line => Dense(line) ? density ?? line : line));
    }

    private void MissingPart()
    {
        if (!_warned) _window!.Say("Some parts of this layout are unavailable. The rest are in use.", true);
        _warned = true;
    }

    // `sent`: this window made the step since the solve was opened, so its theme is one that was chosen here.
    private string[] Known(string[] parts, bool sent)
    {
        IOverlayWindow w = _window!;
        if (!sent) parts[0] = ForSolve(AsNow(parts[0]));
        try { LookIn(parts[0], w.Look, null); }
        catch (FormatException) { MissingPart(); parts[0] = ForSolve(w.Look.Store()); }
        if (!w.Layouts.Stored.ContainsKey(InWindow(parts[1])) && w.Keeps?.Stored(parts[1]) == null)
        { parts[1] = w.Layout; MissingPart(); }
        var model = LayoutPreviews.CopyOf(w.Model);
        if (!model.Apply(parts[2]) || model.Arranged() != parts[2]) MissingPart();
        foreach (string pane in model.Centre.Panes().Where(id => id != FrameModel.Pair && !_pane!(id)).ToArray())
        { model.Itself(() => model.Close(pane)); MissingPart(); }
        parts[2] = model.Plain();
        if (parts[4] is not ("" or KeySets.Default) && !w.KeySets.ContainsKey(parts[4])) { parts[4] = w.KeySet ?? ""; MissingPart(); }
        return parts;
    }

    private static Stood? StoodOf(string? line)
    {
        try { return line == null || JsonSerializer.Deserialize<Stood>(line) is not { Rows: { } rows, All: { } all, Words: not null } read || read.At < 0 || read.At >= rows.Length
            || rows.Any(row => row.Parts == null || row.Before >= all.Length || row.Made >= all.Length) ? null : read; }
        catch (JsonException) { return null; }
    }

    // The steps of the solve's log, and what stands. The record says both where it came after the log's step of now, or has that step
    // among its own, as after a stop between a step and its record. Else the log's step has been made without this window, and what it
    // left stands. A record that names no step is one of a program before this one: what the solver arranged in it stands.
    private void ReadLayouts()
    {
        LayoutTracker tracker = _window!.Tracker;
        if (Ask(_layouts!) is not { } page) { _window.Say("The layout history could not be read", true); return; }
        int at = page.GetProperty("at").GetInt32();
        var steps = page.GetProperty("steps").EnumerateArray().Select(item => item.GetString()).ToArray();
        string? now = page.TryGetProperty("now", out JsonElement hand) ? hand.GetString() : null;
        string here = tracker.Capture();
        string[] live = here.Split(LayoutTracker.Cut);
        // An arrangement is its solve's (ADR-D01.38, ADR-D03.4). What a practice copy had here before is none of the one that opens, so
        // without an arrangement of its own that one begins with the layout's.
        if (TakesUp && Given(live[1]) is { } begins) (live[2], live[5]) = (begins, LayoutTracker.Own);
        byte[] bytes = new byte[65536], compressed = new byte[6144];
        string[]? Parts(string packed)
        {
            if (Convert.TryFromBase64String(packed, compressed, out int size) && BrotliDecoder.TryDecompress(compressed.AsSpan(0, size), bytes, out int n)
                && Encoding.UTF8.GetString(bytes, 0, n).Split(LayoutTracker.Cut) is { Length: 13 } parts) return parts;
            MissingPart(); return null;
        }
        // An arrangement, as this window can show it; each is looked at once.
        var known = new Dictionary<(string, bool), string>();
        string Shown(string state, bool sent) => known.TryGetValue((state, sent), out string? shown) ? shown : known[(state, sent)] = string.Join(LayoutTracker.Cut, Known(state.Split(LayoutTracker.Cut), sent));

        // The record.
        bool ours = now != null && _sent.Contains(now);
        string[]? stood = now == null ? null : Parts(now[HandMark.Length..]);
        var then = stood == null ? new() : Values(string.Join("\n", stood[0].Split('\n').Where(line => line.Contains('='))));
        then.Remove(RecordLine, out string? line);
        Stood? record = StoodOf(line);
        string? stands = null, number = StepNumber(UndoRow);
        // While a step waits for the file, the window stands where it stood before that step, as in the sitting: a step away from the log.
        string? waits = record == null || record.Order == number ? null : Waiting?.Step;
        if (waits == UndoStep && at < steps.Length) at++;
        else if (waits != null && waits != UndoStep && at > 0) { at--; if (waits != RedoStep) steps = steps[..at]; }
        LayoutStep[] rows = Array.Empty<LayoutStep>(); int row = -1;
        if (stood != null)
        {
            string[] parts = stood[7..];
            // The customisations may say something else of the look by now. That goes over the solver's own, as when it came into force.
            parts[0] = ForSolve(LookOver(parts[0], _shippedLook, then, LaidLook()));
            if (record != null) parts[5] = record.Words;
            stands = Shown(string.Join(LayoutTracker.Cut, parts), ours);
        }
        if (record != null)
        {
            // Of the look that an earlier sitting's step changed, the density alone is the solve's.
            rows = record.Rows.Select((one, i) => new LayoutStep("", i == record.At ? stands! : "")
            {
                Order = one.Order, Work = one.Before < 0 || one.Made < 0 ? null : new LayoutWork(Shown(record.All[one.Before], ours), Shown(record.All[one.Made], ours),
                    one.Parts.Split(' ', StringSplitOptions.RemoveEmptyEntries).Where(part => ours || part[0] != '.' || part == ".density").ToArray()),
            }).ToArray();
            LayoutHistory.Follow(rows, record.At);
            row = waits != null || number == null || record.Order == number ? record.At : Array.FindIndex(rows, one => one.Order == number);
            stands = row >= 0 && rows[row].State.Length > 0 ? rows[row].State : null;
        }

        // The steps. A prepared one separates two runs of the window's own; only the run in force has the live mark.
        int runs = ++_taken, segment = steps.Take(at).Count(step => step == null);
        string Mark(int i) => steps.Take(i).Count(step => step == null) is var run && run == segment ? _mark : "prepared " + runs + "." + run;
        string Marked(string state, int i) => state + LayoutTracker.Cut + live[^2] + LayoutTracker.Cut + Mark(i);
        string plain = string.Join(LayoutTracker.Cut, live.Take(6)), before = plain;
        bool forth = row >= 0 && row + 1 < rows.Length && (waits == UndoStep || rows[row + 1].Order is { } next && next == (waits == RedoStep ? number : StepNumber(RedoRow)));
        string? Numbers(int i) => row + i - at is var kept && row >= 0 && kept >= 0 && kept < rows.Length && (i <= at || forth) ? rows[kept].Order : null;
        var picture = new List<LayoutStep> { new("Opened", "") { Order = Numbers(0) } };
        for (int i = 1; i <= steps.Length; i++)
        {
            string name = "Prepared layout"; LayoutWork? work = null; int kept = row + i - at;
            bool told = row >= 0 && kept > 0 && kept < rows.Length && (i <= at || forth);
            if (told) work = rows[kept].Work;
            if (steps[i - 1] is { } packed && Parts(packed) is { } parts)
            {
                name = parts[0]; bool sent = _sent.Contains(packed);
                work ??= LayoutWork.Of(Shown(string.Join(LayoutTracker.Cut, parts[1..7]), sent), Shown(string.Join(LayoutTracker.Cut, parts[7..]), sent));
            }
            // A prepared step that no record tells of: the customisations give its look and its keys, and the panes stay as they were.
            if (work == null) { string[] made = before.Split(LayoutTracker.Cut); (made[0], made[4]) = (live[0], live[4]); work = LayoutWork.Of(before, string.Join(LayoutTracker.Cut, made)); }
            before = work.Made;
            bool sure = Mark(i - 1) == Mark(i);
            picture.Add(new LayoutStep(name, "") { Work = new(Marked(work.Before, i - 1), Marked(work.Made, i), sure ? work.Parts : work.Parts.Append("7").ToArray()), Order = Numbers(i) });
        }

        // No record says what stands: what the log's step left.
        if (stands == null && steps.Length > 0 && steps[Math.Max(at - 1, 0)] is { } last && Parts(last) is { } ends) stands = Shown(string.Join(LayoutTracker.Cut, at > 0 ? ends[7..] : ends[1..7]), _sent.Contains(last));
        else if (stands == null && at > 0 && (stood?[7..12].Append(record!.Words).ToArray() ?? (steps.Take(at).LastOrDefault(step => step != null) is { } run && Parts(run) is { } made ? made[7..] : null)) is { } left)
        {
            // A prepared one, which a script or another window made: it gives the look and the keys. A layout that it shows, or gives another
            // arrangement than it had, stands at that one, and so does one that stood at its own; what the solver had arranged stays.
            if (_owed?.Layout is { } shows) (left[1], left[5]) = (InSteps(shows), LayoutTracker.Own);
            (left[0], left[4]) = (live[0], live[4]);
            if (Given(left[1]) is { } own && LayoutTracker.Says(left, LayoutTracker.Own) is var stoodSo && (stoodSo || record != null && record.Given != own)) (left[2], left[5]) = (own, stoodSo ? left[5] : LayoutTracker.Own);
            stands = Shown(string.Join(LayoutTracker.Cut, left), ours);
        }
        picture[at] = picture[at] with { State = Marked(stands ?? plain, at), Order = waits == null ? number : Numbers(at) };
        tracker.Picture(picture, at, stands != null || picture[at].State != here);
    }
}
