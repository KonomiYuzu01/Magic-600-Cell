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
    // Whether the open solve keeps such an arrangement.
    private bool _held;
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
        _warned = _held = false;
        if (_home != null && _window is { } window)
        {
            (window.Tracker.Journal, window.Tracker.Arranged) = (null, null);
            var home = _home.State.Split(LayoutTracker.Cut);
            home[0] = AsNow(InForce != null ? Over(LaidLook()) : home[0]);
            if (window.Layouts.Stored.TryGetValue(InWindow(home[1]), out string? own)) home[2] = own;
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

    // What is arranged by hand is no step: the solve keeps it for its next opening. A run that waits to be stored has it too.
    private void Arranged(string state)
    {
        if (_pending.Count > 0 && !_pending[^1].Hand) { _pending[^1].Step.State = state; return; }
        _window!.Tracker.Layout.Arrange(state);
        Waits(ByHand(state), true);
    }

    // What the customisations say of the look: nothing where none are in force.
    private IReadOnlyDictionary<string, string> LaidLook() => InForce == null ? new Dictionary<string, string>() : Here().Look;
    // The panes that they give a layout as its own, as this frame stores them; null where it has the program's.
    private string? LaidPanes(string layout)
    {
        string id = InWindow(layout);
        if (InForce == null || !_window!.Layouts.Stored.TryGetValue(id, out string? own)) return null;
        FrameModel probe = LayoutPreviews.CopyOf(_window.Model);
        string panes = Stored(probe, own);
        return _shippedLayouts!.Stored.TryGetValue(id, out string? shipped) && Stored(probe, shipped) == panes ? null : panes;
    }
    // An arrangement by hand has both, as they were then, in the place of a step's name.
    private const string PanesThen = "layout";
    private LayoutStep ByHand(string state)
    {
        var said = LaidLook().Select(value => value.Key + "=" + value.Value);
        return new(string.Join("\n", LaidPanes(state.Split(LayoutTracker.Cut)[1]) is { } panes ? said.Append(PanesThen + "=" + panes) : said), state);
    }

    // The panes of a layout that were arranged while the customisations gave it `then` as its own. Where they give it others by now,
    // those came after the hand and stand, as when they came into force (ChromeFrame.TakeWorkspaces). While none are in force, as in
    // safe mode, what the solver had arranged over theirs stays.
    private string PanesNow(string layout, string panes, string? then)
    {
        if (!_window!.Layouts.Stored.TryGetValue(InWindow(layout), out string? own)) return panes;
        string? now = LaidPanes(layout);
        return now == then || InForce == null && panes != then ? panes : now ?? Stored(LayoutPreviews.CopyOf(_window.Model), own);
    }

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
            string? data = !hand ? Pack(tracker.Current, step) : Pack(step, step) is { } kept ? HandMark + kept : null;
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
        // stay as the hand left them before it. Of a layout that stood there as the program ships it, the file gives the panes too.
        for (int i = 1; i < states.Length; i++)
            if (states[i] == null && states[i - 1] is { } before)
            {
                bool shipped = _shippedLayouts?.Stored.GetValueOrDefault(InWindow(before[1])) is { } own && Stored(LayoutPreviews.CopyOf(_window.Model), own) == before[2];
                string panes = PanesNow(before[1], before[2], shipped ? null : LaidPanes(before[1]));
                states[i] = new[] { live[0], before[1], panes, before[3], live[4], panes == before[2] ? before[5] : "" };
            }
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
            // The customisations may say something else of the look and of the panes by now. That goes over the solver's own, as when it
            // came into force.
            var then = Values(string.Join("\n", newest[0].Split('\n').Where(line => line.Contains('='))));
            then.Remove(PanesThen, out string? gave);
            newest[7] = ForSolve(LookOver(newest[7], _shippedLook, then, LaidLook()));
            if (PanesNow(newest[8], newest[9], gave) is var panes && panes != newest[9]) (newest[9], newest[12]) = (panes, "");
            tracker.Layout.Arrange(string.Join(LayoutTracker.Cut, Known(newest[7..], _sent.Contains(now)).Append(live[^2]).Append(_mark)));
        }
        tracker.Restore(tracker.Current);
    }
}
