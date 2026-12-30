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
    private readonly List<(LayoutStep Step, UserEvent Press, long By)> _pending = new();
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
        tracker.Journal = ByHand;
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
            window.Tracker.Journal = null;
            var home = _home.State.Split(LayoutTracker.Cut);
            home[0] = AsNow(InForce != null ? Over(Here().Look) : home[0]);
            if (window.Layouts.Stored.TryGetValue(InWindow(home[1]), out string? own)) home[2] = own;
            home[^1] = _mark;
            window.Tracker.Picture(new[] { _home with { State = string.Join(LayoutTracker.Cut, home) } }, 0);
            window.Keeps?.LeaveSolve();
        }
        _home = null;
    }

    // Changes with a new overlay mark already have their own transaction.
    private bool ByHand(LayoutStep step)
    {
        var tracker = _window!.Tracker;
        if (MarkOf(tracker.Current) != MarkOf(step)) return false;
        if (_input == null) return true;
        LayoutChangesNow();
        long by = _by;
        _by = 0;
        if (_pending.Count > 0 && ReferenceEquals(_pending[^1].Press, _input))
        {
            if (by == 0) by = _pending[^1].By;
            _pending.RemoveAt(_pending.Count - 1);
        }
        if (step.State != (_pending.Count == 0 ? tracker.Current : _pending[^1].Step).State)
            _pending.Add((step, _input, by));
        if (!_busy!() && !_dragging!()) Within(FlushLayout);
        return true;
    }

    private void FlushLayout()
    {
        var tracker = _window!.Tracker;
        while (_pending.Count > 0)
        {
            var (step, press, by) = _pending[0];
            _pending.RemoveAt(0);
            string? data = Pack(tracker.Current, step);
            TellsPress?.Invoke(by);
            var sent = data == null ? null : Send("work.layout.set", JsonSerializer.Serialize(new { layout = new { hand1 = data } }), press);
            if (sent?.Receipt is not { Outcome: CommandOutcome.Committed, Changed: HistoryChange.Workspace, Way: HistoryWay.Step })
            {
                _pending.Clear();
                tracker.Restore(tracker.Current);
                _window.Say(sent?.Why ?? sent?.Receipt?.Message ?? "The layout change could not be recorded", true);
                return;
            }
            _sent.Add(data!);
            tracker.Layout.Record(step.Name, step.State);
        }
    }

    // hand1 is a name and both arrangements, six parts each, Brotli in base64.
    // The previous position may be the start, or a preview with no hand data.
    private static string? Pack(LayoutStep from, LayoutStep to)
    {
        static IEnumerable<string> Parts(LayoutStep step) => step.State.Split(LayoutTracker.Cut).Take(6);
        byte[] bytes = Encoding.UTF8.GetBytes(string.Join(LayoutTracker.Cut, Parts(from).Concat(Parts(to)).Prepend(to.Name)));
        byte[] packed = new byte[6144];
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
        for (int i = 0; i < steps.Length; i++)
        {
            if (steps[i] is not { } packed) continue;
            if (!Convert.TryFromBase64String(packed, compressed, out int size)
                || !BrotliDecoder.TryDecompress(compressed.AsSpan(0, size), bytes, out int n)
                || Encoding.UTF8.GetString(bytes, 0, n).Split(LayoutTracker.Cut) is not { Length: 13 } parts)
            { MissingPart(); continue; }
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
        tracker.Picture(picture, at, states[at] != null);
    }
}
