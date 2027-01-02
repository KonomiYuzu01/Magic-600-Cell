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
    // `Was`: the arrangement that stood before it. `Back`: the press `By` was the one back to the stored layout.
    private readonly List<(LayoutStep Step, UserEvent Press, long By, bool Hand, string Was, bool Back)> _pending = new();
    // How the data of an arrangement by hand begin, which the solve keeps and which is no step of its history (layer.rs, BY_HAND).
    private const string HandMark = "AAAA";
    // Whether the open solve keeps such an arrangement.
    private bool _held;
    private long _by;
    private bool _back;
    // The arrangement that was stored, waits to be stored or was laid last, and whether the solver has changed it since without a
    // store. What is stored next is told against it.
    private string _stands = "";
    private bool _loose;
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
    /// that is stored next, and what it changed. The frame is laid out again only in the next frame, when that input is over, so its
    /// number is kept at the change. Where nobody knows the input, 0 is told: the last press before a change need not be the one that
    /// made it.</summary>
    internal Func<long>? PressNow { get; set; }
    internal Action<long, LayoutParts>? TellsStore { get; set; }
    internal void LayoutChangesNow() { if (PressNow?.Invoke() is > 0 and var at && at != _by) (_by, _back) = (at, false); }
    /// <summary>The same of the press that has just brought the layout in use back to its stored arrangement.</summary>
    internal void LayoutBack() => (_by, _back) = (PressNow?.Invoke() ?? 0, true);
    internal void LayoutTaken() => (_by, _back) = (0, false);

    private void OpenLayout()
    {
        if (_solve?.Invoke() != true || _window?.Tracker is not { Tracking: true } tracker) return;
        _home = new LayoutStep("Opened", tracker.Capture());
        _stands = tracker.Capture();
        (tracker.Journal, tracker.Arranged) = (Ran, Arranged);
        tracker.Restored += Lies;
        ReadLayouts();
    }

    private void LeaveLayout()
    {
        _pending.Clear();
        _sent.Clear();
        _input = null;
        _by = 0;
        _rests = 0;
        _stands = "";
        _warned = _held = _back = _loose = false;
        if (_home != null && _window is { } window)
        {
            (window.Tracker.Journal, window.Tracker.Arranged) = (null, null);
            window.Tracker.Restored -= Lies;
            var home = _home.State.Split(LayoutTracker.Cut);
            home[0] = AsNow(InForce != null ? Over(LaidLook()) : home[0]);
            if (window.Layouts.Stored.TryGetValue(InWindow(home[1]), out string? own)) home[2] = own;
            home[^1] = _mark;
            window.Tracker.Picture(new[] { _home with { State = string.Join(LayoutTracker.Cut, home) } }, 0);
            window.Keeps?.LeaveSolve();
        }
        _home = null;
    }

    // The window has laid an arrangement: an opening, a step of the layout history or a customisation. The next one is told against it.
    private void Lies() { if (!_loose) _stands = _window!.Tracker.Capture(); }

    // A named run is a step of the solve. Changes with a new overlay mark already have their own transaction.
    private bool Ran(LayoutStep step)
    {
        if (MarkOf(_window!.Tracker.Current) != MarkOf(step)) return false;
        Waits(step, false);
        return true;
    }

    // What is arranged by hand is no step: the solve keeps it for its next opening. A run that waits to be stored has it too.
    private void Arranged(string state)
    {
        if (_pending.Count > 0 && !_pending[^1].Hand)
        {
            var run = _pending[^1];
            run.Step.State = _stands = state;
            // One row has both, so the input is the later one's.
            if (_by != 0 || _back || !ReferenceEquals(run.Press, _input)) (run.By, run.Back) = (_by, _back);
            _pending[^1] = run;
            LayoutTaken();
            return;
        }
        _window!.Tracker.Layout.Arrange(state);
        Waits(ByHand(state), true);
    }

    // What the customisations say of the look: nothing where none are in force.
    private IReadOnlyDictionary<string, string> LaidLook() => InForce == null ? new Dictionary<string, string>() : Here().Look;
    // An arrangement by hand has it, as it was then, in the place of a step's name.
    private LayoutStep ByHand(string state) => new(string.Join("\n", LaidLook().Select(value => value.Key + "=" + value.Value)), state);

    private void Waits(LayoutStep step, bool hand)
    {
        if (_input == null) { _loose = true; return; }
        var (by, back) = (_by, _back);
        LayoutTaken();
        if (_pending.Count > 0 && ReferenceEquals(_pending[^1].Press, _input) && _pending[^1].Hand == hand)
        {
            if (by == 0 && !back) (by, back) = (_pending[^1].By, _pending[^1].Back);
            _stands = _pending[^1].Was;
            _pending.RemoveAt(_pending.Count - 1);
        }
        if (hand || step.State != (_pending.Count == 0 ? _window!.Tracker.Current : _pending[^1].Step).State) Pends(step, by, hand, back);
        // To keep it is a write on the disk, which may take as long as a picture has. The picture of the change is a long one already, so what was
        // arranged by hand is kept after the next two, before anything else that the session is asked, and before the end.
        if (hand) _rests = Rest;
        else if (!_busy!() && !_dragging!()) Within(FlushLayout);
    }

    internal const int Rest = 2;
    private int _rests;

    /// <summary>What was arranged by hand and is not kept yet is kept now: the session is about to be asked something else, or to end.</summary>
    public void KeepArrangement() { if (_pending.Count > 0 && !_busy!() && !_dragging!()) { using var lap = Laps.In("the arrangement is kept"); _rests = 0; Within(FlushLayout); } }

    private void Pends(LayoutStep step, long by, bool hand, bool back)
    {
        _pending.Add((step, _input!, by, hand, _stands, back));
        (_stands, _loose) = (step.State, false);
    }

    // The gate asks for what is not kept yet before it sends any row (SessionGate.First), so also in the middle of this: the one that
    // is on its way goes to its end first, and those after it in their order.
    private bool _keeps;

    private void FlushLayout()
    {
        if (_keeps) return;
        _keeps = true;
        try { KeepInOrder(); } finally { _keeps = false; }
    }

    private void KeepInOrder()
    {
        var tracker = _window!.Tracker;
        while (_pending.Count > 0)
        {
            var (step, press, by, hand, was, back) = _pending[0];
            _pending.RemoveAt(0);
            string? data = !hand ? Pack(tracker.Current, step) : Pack(step, step) is { } kept ? HandMark + kept : null;
            LayoutParts parts = LayoutTracker.Changed(was, step.State);
            TellsStore?.Invoke(by, parts != 0 && back ? parts | LayoutParts.Back : parts);
            var sent = data == null ? null : Send("work.layout.set", JsonSerializer.Serialize(new { layout = new { hand1 = data } }), press);
            if (sent?.Receipt?.KeptLayout(hand) != true)
            {
                _pending.Clear();
                // What stands in the window by the solver's own hand stays there.
                if (!hand) tracker.Restore(tracker.Current);
                // And it is told with what the solve keeps next.
                (_stands, _loose) = (was, LayoutTracker.Changed(was, tracker.Capture()) != 0);
                _window.Say(sent?.Why ?? sent?.Receipt?.Message ?? "The layout change could not be recorded", true);
                return;
            }
            _sent.Add(data!);
            if (hand) _held = true; else tracker.Layout.Record(step.Name, step.State);
        }
    }

    // hand1 is a name and both arrangements, six parts each, Brotli in base64.
    // The previous position may be the start, or a preview with no hand data.
    private static string? Pack(LayoutStep from, LayoutStep to)
    {
        static IEnumerable<string> Parts(LayoutStep step) => step.State.Split(LayoutTracker.Cut).Take(6);
        byte[] bytes = Encoding.UTF8.GetBytes(string.Join(LayoutTracker.Cut, Parts(from).Concat(Parts(to)).Prepend(to.Name)));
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

    private void ReadLayouts()
    {
        LayoutTracker tracker = _window!.Tracker;
        if (Ask(_layouts!) is not { } page) { _window.Say("The layout history could not be read", true); return; }
        int at = page.GetProperty("at").GetInt32();
        var steps = page.GetProperty("steps").EnumerateArray().Select(item => item.GetString()).ToArray();
        string[] live = tracker.Capture().Split(LayoutTracker.Cut);
        var names = Enumerable.Repeat("Prepared layout", steps.Length + 1).ToArray();
        names[0] = "Opened";
        var states = new string[steps.Length + 1][];
        byte[] bytes = new byte[65536], compressed = new byte[6144];
        string[]? Parts(string packed)
        {
            if (Convert.TryFromBase64String(packed, compressed, out int size) && BrotliDecoder.TryDecompress(compressed.AsSpan(0, size), bytes, out int n)
                && Encoding.UTF8.GetString(bytes, 0, n).Split(LayoutTracker.Cut) is { Length: 13 } parts) return parts;
            MissingPart(); return null;
        }
        for (int i = 0; i < steps.Length; i++)
        {
            if (steps[i] is not { } packed || Parts(packed) is not { } parts) continue;
            names[i + 1] = parts[0];
            bool sent = _sent.Contains(packed);
            states[i] = Known(parts[1..7], sent);
            states[i + 1] = Known(parts[7..], sent);
        }
        // A prepared step holds no arrangement: the customisation file gives its look and its keys, as it stands now, and the panes
        // stay as the hand left them before it.
        for (int i = 1; i < states.Length; i++)
            if (states[i] == null && states[i - 1] is { } before) states[i] = new[] { live[0], before[1], before[2], before[3], live[4], before[5] };
        // A prepared step separates two runs. Only this run has the live mark.
        int segment = steps.Take(at).Count(x => x == null), run = 0;
        var picture = new List<LayoutStep>();
        for (int i = 0; i < states.Length; i++)
        {
            if (i > 0 && steps[i - 1] == null) run++;
            var parts = (states[i] ?? live).Take(6).Append(live[^2]).Append(run == segment ? _mark : "prepared " + run);
            picture.Add(new LayoutStep(names[i], string.Join(LayoutTracker.Cut, parts)));
        }
        string? now = page.TryGetProperty("now", out JsonElement hand) ? hand.GetString() : null;
        tracker.Picture(picture, at, states[at] != null && now == null);
        if (now == null) return;
        // What the solver arranged by hand after that step stands over it.
        _held = true;
        if (Parts(now[HandMark.Length..]) is { } newest)
        {
            // The customisations may say something else of the look by now. That goes over the solver's own, as when it came into force.
            var then = Values(string.Join("\n", newest[0].Split('\n').Where(line => line.Contains('='))));
            newest[7] = ForSolve(LookOver(newest[7], _shippedLook, then, LaidLook()));
            tracker.Layout.Arrange(string.Join(LayoutTracker.Cut, Known(newest[7..], _sent.Contains(now)).Append(live[^2]).Append(_mark)));
        }
        tracker.Restore(tracker.Current);
    }
}
