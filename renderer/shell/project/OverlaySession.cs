using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The host's side of the solver's customisations (<c>renderer/bridge/host/src/overlay.rs</c>). This file names no Godot
/// type, so LookLab's core lane tests every decision in it with a fake host and a window of models alone.
/// </summary>
public interface IOverlayHost
{
    /// <summary>The first export that the loaded library lacks, or null.</summary>
    string? MissingExport { get; }
    int Open(string folder, bool safeMode);
    int State();
    int Lay(string product);
    int Preview(string request, out ulong id);
    int Commit(ulong id);
    /// <summary>What the last of these calls answered. It is read before any other call.</summary>
    string Answer();
    string LastError();
}

/// <summary>The window's parts that a customisation is prepared over, and the ones that it goes to.</summary>
public interface IOverlayWindow
{
    /// <summary>The layout in use.</summary>
    string Layout { get; }
    WorkspaceSet Layouts { get; }
    FrameModel Model { get; }
    LayoutKeeps? Keeps { get; }
    LayoutPreviews? Previews { get; }
    Appearance Look { get; }
    LayoutTracker Tracker { get; }
    SessionFeed Feed { get; }
    /// <summary>Whether a warning stands in the notice's place.</summary>
    bool Warned { get; }
    void TakeLayouts(WorkspaceSet layouts, string? show);
    void TakeKeys(Keymap keys);
    void TakeLook(string stored);
    /// <summary>Answers the keys on their way, so that the next call meets the state that the solver sees.</summary>
    void SettleKeys();
    void TakeReceipts();
    SentCall Send(string row, string args, UserEvent? asked);
    void Say(string text, bool warns);
    /// <summary>Withdraws the line of an applied layout, which a step of the layout history makes untrue.</summary>
    void Unsay();
}

/// <summary>What changes at one place, in the host's own values (null: nothing there), and why an entry of the solver's file
/// is not in force.</summary>
public sealed record OverlayChange(string Place, JsonElement? Before, JsonElement? After, string? Reason);

/// <summary>An entry of the overlay file that is not in force, and why.</summary>
public sealed record OverlayLeft(string Place, string Reason);

/// <summary>The customisations over the product, as the host has put them in force: what the window takes over.
/// <paramref name="Show"/> is the layout that the change shows, or null.</summary>
public sealed record OverlayLaid(string Digest, WorkspaceSet Layouts, Keymap Keys, IReadOnlyDictionary<string, string> Look,
    IReadOnlyList<OverlayLeft> Left, string? Show);

/// <summary>What a commit did. <paramref name="Code"/> is null when it simply succeeded, and <paramref name="Laid"/> is null
/// when it put nothing in force.</summary>
public sealed record OverlayOutcome(string? Code, string? Recorded, string? Message, OverlayLaid? Laid);

/// <summary>A change of the session's history that the solver's file does not have yet: the entry that made it, the step of
/// the history (change, undo or redo), why it waits, and what it changes, in the window's words.</summary>
public sealed record OverlayWaiting(string Name, string Step, string? Reason, IReadOnlyList<PreviewChange> Changes);

/// <summary>How the customisations stand. <paramref name="Wrong"/> is what went wrong or is not known, when no change waits;
/// <paramref name="Applied"/> is what the host has put in force since the window was last told.</summary>
public sealed record OverlayStanding(bool SafeMode, string? Line, string? Wrong, OverlayWaiting? Waiting, OverlayLaid? Applied);

/// <summary>
/// The solver's customisations in this window (K2 C1, C2): opened once, laid once over what the program ships, changed only
/// by a preview that the solver applies, and stepped back and forth by the session's layout history. The host decides and
/// writes; this class turns its answers into what the window shows, by their codes and fields and never by a sentence.
/// </summary>
public sealed class OverlaySession
{
    public const int Ok = 0, Version = 1;
    public const string ProductFormat = "magic600-overlay-product";
    public const string FolderVariable = "M600_OVERLAY_DIR", SafeModeVariable = "M600_SAFE_MODE";
    public const string UndoRow = "layout.undo", RedoRow = "layout.redo", RollRow = "layout.roll";
    /// <summary>The row that prepares a waiting change again (a draft row: the command table has none for it).</summary>
    public const string RetryRow = "work.layout.retry", RetryLabel = "Apply waiting change";
    public const string RetryHelp = "Prepares the change that is in this session's history and not in your customisations yet; nothing moves before Apply";
    public const string SafeModeLine = "Safe mode: your customisations are not in use";
    public const string NoneWaits = "no change waits to be applied again", NotInUse = "Not in use";
    /// <summary>The layout step of customisations that came into force by no step that this window saw.</summary>
    public const string FollowStep = "Customisations";
    // The one failed commit that leaves its preview for another press: the session's journal did not take the change.
    private const string NotRecorded = "not-recorded";
    private const string Refused = "m6h:overlay.refused: ";

    private readonly IOverlayHost? _host;
    private IOverlayWindow? _window;
    private CommandRegistry? _registry;
    private Keymap? _shippedKeys;
    private Appearance? _appearance;
    private string _shippedLook = "";
    private bool _open;
    private string? _notice;
    // Names the customisations that a step of the window's layout history was made under: the digest in force, and a number
    // of its own for each change that the window has taken over.
    private string _mark = "";
    private int _taken;
    private Action? _taking;

    public OverlaySession(IOverlayHost? host) => _host = host;

    /// <summary>Why the service is not here, or null.</summary>
    public string? Missing => _host is { MissingExport: null } ? null : RowWords.NotBuilt;
    /// <summary>Why the customisations are out of use in this window, or null once they are laid.</summary>
    public string? Off { get; private set; } = RowWords.NotBuilt;
    public bool SafeMode { get; private set; }
    /// <summary>The customisations in force, or null while the product stands alone.</summary>
    public OverlayLaid? InForce { get; private set; }
    public OverlayWaiting? Waiting { get; private set; }
    /// <summary>The product's appearance with the customisations' values on it: what the window starts with.</summary>
    public string Look => Over(InForce!.Look);
    private string Over(IReadOnlyDictionary<string, string> look) => LookOver(_shippedLook, _shippedLook, new Dictionary<string, string>(), look);

    /// <summary>The overlay's folder: M600_OVERLAY_DIR, else a folder beside the shell's user data.</summary>
    public static string ResolveFolder(string? named, string userData) =>
        string.IsNullOrWhiteSpace(named) ? Path.Combine(userData, "overlay") : named.Trim();

    /// <summary>What the program ships, in the form that <c>c600_overlay::Product::parse</c> reads.</summary>
    public static string BuildProductJson(WorkspaceSet workspaces, Keymap keymap, CommandRegistry registry, Appearance appearance)
    {
        using var memory = new MemoryStream();
        using (var w = new Utf8JsonWriter(memory, new JsonWriterOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping }))
        {
            void Names(string field, IEnumerable<string> names)
            {
                w.WriteStartArray(field);
                foreach (var name in names) w.WriteStringValue(name);
                w.WriteEndArray();
            }
            void Range(string field, double low, double high)
            {
                w.WriteStartArray(field);
                w.WriteNumberValue(low);
                w.WriteNumberValue(high);
                w.WriteEndArray();
            }
            w.WriteStartObject();
            w.WriteString("format", ProductFormat);
            w.WriteNumber("version", Version);
            w.WriteStartArray("layouts");
            foreach (var id in workspaces.Order)
            {
                w.WriteStartObject();
                w.WriteString("id", id);
                w.WriteString("name", workspaces.Names[id]);
                w.WritePropertyName("arrangement");
                using (var arrangement = JsonDocument.Parse(workspaces.Stored[id])) arrangement.RootElement.WriteTo(w);
                w.WriteEndObject();
            }
            w.WriteEndArray();
            w.WriteStartArray("keymap");
            foreach (var binding in keymap.Bindings)
            {
                w.WriteStartObject();
                w.WriteString("key", binding.Key);
                w.WriteString("context", binding.Context);
                w.WriteString("command", binding.Command);
                if (binding.Argument != null) w.WriteString("argument", binding.Argument);
                if (binding.Label != null) w.WriteString("label", binding.Label);
                w.WriteEndObject();
            }
            w.WriteEndArray();
            w.WriteStartObject("commands");
            foreach (var row in registry.Commands.OrderBy(p => p.Key, StringComparer.Ordinal)) w.WriteString(row.Key, row.Value.Kind);
            w.WriteEndObject();
            w.WriteStartObject("theme");
            w.WriteStartObject("families");
            foreach (var family in appearance.Themes.OrderBy(t => t.Id, StringComparer.Ordinal))
            {
                w.WriteStartObject(family.Id);
                foreach (var knob in family.Knobs.OrderBy(k => k.Key, StringComparer.Ordinal)) Range(knob.Key, knob.Value.Min, knob.Value.Max);
                w.WriteEndObject();
            }
            w.WriteEndObject();
            Names("densities", appearance.System.Densities);
            Names("scenes", ThemeFamily.SceneLooks);
            Names("roles", appearance.System.Roles.Keys.OrderBy(r => r, StringComparer.Ordinal));
            // The range that DesignSystem.Density takes.
            Range("scale", 0.5, 4);
            w.WriteEndObject();
            w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(memory.ToArray());
    }

    // ----- the start -----

    /// <summary>Reads the overlay file, before a session opens with its keys. In safe mode the host is told to leave it
    /// alone, and this window asks nothing more of it. A file that cannot be used never stops the start.</summary>
    public void Open(string folder, bool safeMode)
    {
        if (Missing != null) return;
        SafeMode = safeMode;
        if (_host!.Open(folder, safeMode) != Ok) Stop(Plain(_host.LastError()));
        else if (Read(Standing, out string? unread) is not { } now) Stop(unread!);
        else { _open = true; SafeMode |= now.SafeMode; _notice = now.Line; }
        if (SafeMode) Stop(SafeModeLine);
    }

    private void Stop(string why) { _open = false; Off = _notice = why; }

    /// <summary>Lays the customisations over what the program ships, once, while the frame is made. The answer is what the
    /// frame takes over, or null: then the product stands as it is.</summary>
    public OverlayLaid? Lay(WorkspaceSet layouts, Keymap keys, CommandRegistry registry, Appearance look)
    {
        if (!_open) return null;
        (_registry, _shippedKeys, _appearance, _shippedLook) = (registry, keys, look, look.Store());
        if (_host!.Lay(BuildProductJson(layouts, keys, registry, look)) != Ok) Stop(Plain(_host.LastError()));
        else if (Read(Laid, out string? unread) is not { } laid) Stop(unread!);
        else (InForce, Off, _mark) = (laid, null, laid.Digest);
        return InForce;
    }

    /// <summary>The frame stands: what the start has to say, once, and how the open session's changes stand.</summary>
    public void Attach(IOverlayWindow window)
    {
        _window = window;
        IReadOnlyList<OverlayLeft> left = InForce?.Left ?? Array.Empty<OverlayLeft>();
        foreach (OverlayLeft entry in left) window.Feed.Console.Log(Line(entry));
        if (_notice != null) window.Feed.Console.Log(_notice);
        string? said = _notice ?? (left.Count == 0 ? null : left.Count == 1 ? Line(left[0]) : left.Count + " customisations are not in use; the Console says why");
        _notice = null;
        // A warning of the start itself keeps its place; the Console has every line.
        if (said != null && !window.Warned) window.Say(said, true);
        Follow(null);
    }

    public void Detach() => _window = null;

    // ----- a change: prepared, applied -----

    /// <summary>Holds a script's changes as a preview, whose chip the frame shows: nothing moves and nothing is written before
    /// the solver's Apply. The answer is the line that says so, or why there is none; the frame's notice has it too.</summary>
    public string Prepare(string customisation) => Told(Staged(customisation));

    private string Told(string? why)
    {
        string line = why == null ? LayoutPreviews.PreparedLine(_window!.Previews!.Current!) : RowWords.Plain(why)!;
        _window?.Say(line, why != null);
        return line;
    }

    private string? Staged(string customisation)
    {
        if (Off != null) return Off;
        using var run = JsonDocument.Parse(customisation);
        string entry = Text(run.RootElement, "entry") ?? "";
        return Preview("{\"customisation\":" + customisation + ",\"layout\":" + JsonSerializer.Serialize(_window?.Layout) + "}", Text(run.RootElement, "module") + "." + entry, entry, "script");
    }

    private string? Preview(string request, string id, string name, string source)
    {
        if (_window?.Previews is not { } previews) return RowWords.NotBuilt;
        _window.SettleKeys();
        if (_host!.Preview(request, out ulong number) != Ok) return Plain(_host.LastError());
        // The host holds one preview, so the one that this window showed is over.
        if (previews.Overlay != null) previews.Dismiss();
        string? why = null;
        bool read = Read(root =>
        {
            IReadOnlyList<OverlayChange> changes = Changes(root, "changes");
            string? show = Text(root, "layout");
            string look = LookOver(_window.Look.Store(), _shippedLook, InForce!.Look, Map(root.GetProperty("look")));
            why = NewIssues(_window.Look, look) is { Count: > 0 } issues ? "Low contrast: " + string.Join("; ", issues)
                : previews.Prepare(id, name, source, Arrangement(show ?? _window.Layout, changes), Lines(changes, Changes(root, "stored"), look, show), show, number);
            return id;
        }, out string? unread) != null;
        return read ? why : unread;
    }

    // The arrangement that stands after Apply: a layout whose own arrangement changes shows the new one, any other what it
    // would show now (ChromeFrame.TakeWorkspaces does the same).
    private string Arrangement(string layout, IReadOnlyList<OverlayChange> changes) =>
        changes.FirstOrDefault(c => c.Place == "layouts." + layout)?.After is { } after ? after.GetProperty("arrangement").GetRawText()
        : layout == _window!.Layout ? _window.Model.Store() : _window.Keeps?.Working(layout) ?? _window.Layouts.Stored[layout];

    // Apply, the solver's press: the held preview is committed, and the window takes over what the host put in force.
    private string? Apply(UserEvent? asked)
    {
        if (asked == null) return SessionGate.SolverOnly;
        LayoutPreviews previews = _window!.Previews!; LayoutPreview preview = previews.Current!; ulong number = previews.Overlay!.Value;
        _window.SettleKeys();
        // A key that was on its way may have changed the layout or the session.
        if (previews.ApplyReason(preview.Id) is { } late) return late;
        OverlayOutcome outcome = Outcome(_host!.Commit(number));
        _window.TakeReceipts();
        if (outcome.Code != NotRecorded) previews.Dismiss();
        if (outcome.Laid is { } laid)
        {
            // A step back or forth that waited is taken over as that step.
            string? way = Waiting?.Step switch { "undo" => UndoRow, "redo" => RedoRow, _ => null };
            Waiting = null;
            Take(laid, LayoutPreviews.StepName(preview), way);
        }
        _window.Say(outcome.Message ?? LayoutPreviews.AppliedLine(preview), outcome.Code != null);
        // The session has a change that the file has not, or cannot say: the state names it, and what the solver can do.
        if (outcome.Recorded is "pending" or "unknown" || outcome.Code is "behind" or "unknown") Follow(null);
        return null;
    }

    // ----- the rows -----

    /// <summary>Whether a row is this package's now. A step of the layout history is, when the session holds it: the window's
    /// own steps stay the window's.</summary>
    public bool Handles(string command, string? argument) => Off == null && _window != null && command switch
    {
        RetryRow => true,
        LayoutPreviews.ApplyRow => _window.Previews is { Overlay: not null, Current: { } preview } && LayoutPreviews.IdOf(argument) == preview.Id,
        UndoRow or RedoRow => Waiting != null || (Beyond(command) is { } mark ? mark != _mark : Hint(command) != null),
        RollRow => Crosses(argument),
        _ => false,
    };

    public string? Unavailable(string command, string? argument) => command switch
    {
        RetryRow => Waiting == null ? NoneWaits : null,
        LayoutPreviews.ApplyRow => _window!.Previews!.ApplyReason(LayoutPreviews.IdOf(argument)),
        _ => null,
    };

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        // The waiting change, prepared again: the solver asks for it, and applies it as any other.
        if (command == RetryRow) { Told(Preview("{\"retry\":true}", RetryLabel, Waiting!.Name, "session")); return; }
        string? why = command switch
        {
            LayoutPreviews.ApplyRow => Apply(asked),
            RollRow => Roll(int.Parse(argument!, CultureInfo.InvariantCulture), asked),
            _ => Step(command, asked),
        };
        if (why != null) _window!.Say(RowWords.Plain(why)!, true);
        else if (command != LayoutPreviews.ApplyRow) _window!.Unsay();
    }

    // ----- the layout history: the window's own steps, and the session's -----

    /// <summary>A step of the window's layout history also has the mark of the customisations that it was made under, as its
    /// last part. Where the next step has another mark, the step between them is the session's.</summary>
    internal IReadOnlyList<string> Beside(IReadOnlyList<string> parts) => parts.Append(_mark).ToArray();

    /// <summary>Before a step's own parts go back: what the session's step has put in force.</summary>
    internal void Taking() => _taking?.Invoke();

    private static string MarkOf(LayoutStep step) => step.State.Split(LayoutTracker.Cut)[^1];

    // The mark of the window's step before or after the one in force, or null past the first or the last.
    private string? Beyond(string way)
    {
        LayoutHistory layout = _window!.Tracker.Layout;
        int at = layout.Cursor + (way == RedoRow ? 1 : -1);
        return at >= 0 && at < layout.Steps.Count ? MarkOf(layout.Steps[at]) : null;
    }

    private string? Hint(string way) => way == RedoRow ? _window!.Feed.Last?.Layout.Redo : _window!.Feed.Last?.Layout.Undo;

    // One step that the session holds. Its receipt brings the window along (Received).
    private string? Step(string way, UserEvent? asked)
    {
        _window!.SettleKeys();
        return Hint(way) is { } hint ? _window.Send(way, "{\"hint\":" + hint + "}", asked).Why
            : "No layout change to " + (way == RedoRow ? "redo" : "undo");
    }

    private bool Crosses(string? argument)
    {
        LayoutHistory layout = _window!.Tracker.Layout;
        return layout.Cursor >= 0 && int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int to) && to < layout.Steps.Count
            && Enumerable.Range(Math.Min(to, layout.Cursor), Math.Abs(to - layout.Cursor) + 1).Any(i => MarkOf(layout.Steps[i]) != _mark);
    }

    // A roll over steps that the session holds: each of those by itself, the window's own between them at once. It ends where
    // the session goes no further.
    private string? Roll(int to, UserEvent? asked)
    {
        LayoutTracker tracker = _window!.Tracker; LayoutHistory layout = tracker.Layout;
        while (layout.Cursor != to)
        {
            int by = Math.Sign(to - layout.Cursor), next = layout.Cursor + by;
            LayoutStep wanted = layout.Steps[next];
            if (MarkOf(wanted) == _mark)
            {
                while (next != to && MarkOf(layout.Steps[next + by]) == _mark) next += by;
                tracker.Execute(RollRow, next.ToString(CultureInfo.InvariantCulture));
            }
            else if (Step(by < 0 ? UndoRow : RedoRow, asked) is { } why) return why;
            else if (!ReferenceEquals(layout.Steps[layout.Cursor], wanted)) return null;
        }
        return null;
    }

    /// <summary>A receipt: a step back or forth of the session's layout history is followed, whoever asked for it.</summary>
    public void Received(CommandReceipt receipt)
    {
        if (receipt is { Outcome: CommandOutcome.Committed, Changed: HistoryChange.Workspace, Way: HistoryWay.Undo or HistoryWay.Redo })
            Follow(receipt.Way == HistoryWay.Undo ? UndoRow : RedoRow);
    }

    /// <summary>The host runs another session, or none: a preview ends with the session it was made in.</summary>
    public void SessionChanged()
    {
        if (_window?.Previews is { Overlay: not null } previews) previews.Dismiss();
        Follow(null);
    }

    // Asks how the customisations stand: what the host has put in force meanwhile is taken over, as `way`, the step that the
    // session took, or by itself, and a change that waits is named. Nothing is sent again without the solver.
    private void Follow(string? way)
    {
        if (Off != null || _window == null) return;
        if (_host!.State() != Ok) { _window.Say(Plain(_host.LastError()), true); return; }
        if (Read(Standing, out string? unread) is not { } now) { _window.Say(unread!, true); return; }
        bool waited = Waiting != null;
        Waiting = now.Waiting;
        // The way back of a change that waited puts in force what this window has already.
        if (now.Applied is { } laid && !(waited && laid.Digest == InForce!.Digest)) Take(laid, way == null ? FollowStep : _registry!.Commands[way].Label, way);
        if (Waiting is { } waits)
        {
            foreach (PreviewChange change in waits.Changes) _window.Feed.Console.Log(LayoutPreviews.ChangeLine(change));
            _window.Say(WaitingLine(waits), true);
        }
        else if (now.Wrong != null) _window.Say(now.Wrong, true);
    }

    private string WaitingLine(OverlayWaiting waits) =>
        (waits.Step == "change" ? "The change " : "The " + waits.Step + " of ") + waits.Name + " is in this session's history, but not in your customisations yet"
        + (waits.Reason == null ? "" : ": " + waits.Reason) + "; run " + RetryLabel + " or " + _registry!.Commands[waits.Step == "undo" ? RedoRow : UndoRow].Label;

    // The window takes over what is in force, as one step of its layout history: the step that it went back or forth to, when
    // that one was made under the same customisations, else a new one under `name`.
    private void Take(OverlayLaid laid, string name, string? way = null)
    {
        OverlayLaid before = InForce!; IOverlayWindow window = _window!;
        InForce = laid;
        void Over()
        {
            window.TakeKeys(laid.Keys);
            string live = window.Look.Store(), look = LookOver(live, _shippedLook, before.Look, laid.Look);
            if (look != live) window.TakeLook(look);
            window.TakeLayouts(laid.Layouts, laid.Show);
        }
        if (way != null && Beyond(way) is { } mark && mark != _mark && mark.Split(' ')[0] == laid.Digest)
        {
            (_mark, _taking) = (mark, Over);
            try { window.Tracker.Execute(way, null); } finally { _taking = null; }
        }
        else
        {
            _mark = laid.Digest + " " + ++_taken;
            window.Tracker.Run(name, Over);
        }
        foreach (OverlayLeft left in laid.Left.Except(before.Left)) window.Feed.Console.Log(Line(left));
    }

    // ----- the look -----

    /// <summary>The appearance in force with the difference of two overlays put on it. What the solver chose in this window
    /// stays where the overlay changes nothing, and a value that the overlay lets go is the product's again.</summary>
    public static string LookOver(string live, string shipped, IReadOnlyDictionary<string, string> before, IReadOnlyDictionary<string, string> after)
    {
        var values = Values(live); var product = Values(shipped);
        foreach (string name in before.Keys.Union(after.Keys))
        {
            string? now = after.GetValueOrDefault(name);
            if (now == before.GetValueOrDefault(name)) continue;
            if ((now ?? product.GetValueOrDefault(name)) is { } value) values[name] = value; else values.Remove(name);
        }
        return string.Join("\n", values.Select(value => value.Key + "=" + value.Value));
    }

    private static Dictionary<string, string> Values(string stored) =>
        stored.Split('\n').Select(line => line.Split('=', 2)).ToDictionary(line => line[0], line => line[1], StringComparer.Ordinal);

    private static Appearance LookIn(string stored, Appearance like, string? family)
    {
        Appearance look = Appearance.Parse(stored, like.System, like.Themes);
        if (family != null) look.SetTheme(family);
        return look;
    }

    // The contrast pairs that a change would break, in the theme that it leaves in use and in each family that it tunes. A
    // pair that fails already is not the change's.
    private static IReadOnlyList<string> NewIssues(Appearance live, string after)
    {
        string before = live.Store(), theme = LookIn(after, live, null).Theme;
        static string Pair(string issue) => issue[..issue.LastIndexOf(':')];
        IEnumerable<string> tuned = Values(before).Except(Values(after)).Concat(Values(after).Except(Values(before)))
            .Where(value => value.Key.StartsWith("knob.", StringComparison.Ordinal) || value.Key.StartsWith("override.", StringComparison.Ordinal)).Select(value => value.Key.Split('.')[1]);
        return tuned.Prepend(theme).Distinct().SelectMany(family =>
        {
            var stood = LookIn(before, live, family).Resolve().ContrastIssues().Select(Pair).ToHashSet(StringComparer.Ordinal);
            return LookIn(after, live, family).Resolve().ContrastIssues().Where(issue => !stood.Contains(Pair(issue)));
        }).ToArray();
    }

    // ----- what a change does, in the words that the window has for it -----

    // One line for the layout that the change shows, for each place that it changes in force, and for each entry of the
    // solver's file that changes and is not among those: with the reason, for one that is not in force.
    private IReadOnlyList<PreviewChange> Lines(IReadOnlyList<OverlayChange> changes, IReadOnlyList<OverlayChange> stored, string look, string? show)
    {
        string NameOf(string id) => changes.FirstOrDefault(c => c.Place == "layouts." + id)?.After is { } own ? Text(own, "name") ?? id
            : _window!.Layouts.Names.GetValueOrDefault(id) ?? _window.Keeps?.Name(id) ?? id;
        var lines = new List<PreviewChange?>();
        if (show != null && show != _window!.Layout) lines.Add(new PreviewChange("Layout", NameOf(_window.Layout), NameOf(show)));
        lines.AddRange(changes.Select(change => LineOf(change, look)));
        foreach (OverlayChange entry in stored)
        {
            // The file names three of the theme's values otherwise than the appearance does.
            string place = entry.Place == "theme.family" ? "theme.theme" : entry.Place.Replace("theme.knobs.", "theme.knob.").Replace("theme.colours.", "theme.override.");
            if (entry.Reason != null) lines.Add(new PreviewChange(NotInUse, null, entry.Place + ": " + entry.Reason));
            // In force, and nothing there changes by it: what the entry says stands already.
            else if (changes.All(c => c.Place != place)) lines.Add(LineOf(new OverlayChange(place, entry.After ?? entry.Before, entry.After ?? entry.Before, null), look));
        }
        return lines.OfType<PreviewChange>().ToArray();
    }

    private PreviewChange? LineOf(OverlayChange change, string look)
    {
        string[] at = change.Place.Split('.', 3);
        return at[0] switch
        {
            // The order follows the layouts, and the session's own router the keys: their lines say it.
            "layouts" => at[1] == "#order" ? null : LayoutLine(at[1], change),
            _ when at[0].StartsWith("router[", StringComparison.Ordinal) => null,
            "keymap" => KeyLine(at[1], at[2], change),
            "theme" => LookLine(change.Place["theme.".Length..], look),
            // A place that this window has no word for is named as the host names it.
            _ => new PreviewChange(change.Place, null, "changed"),
        };
    }

    private static PreviewChange LayoutLine(string id, OverlayChange change)
    {
        static string? NameOf(JsonElement? side) => side is { } layout ? Text(layout, "name") : null;
        static string? PairOf(JsonElement? side) => side is { } layout ? Text(At(At(layout, "arrangement"), "pair"), "arrangement") : null;
        string? was = NameOf(change.Before), now = NameOf(change.After);
        if (was == null || now == null) return new PreviewChange("Layout " + (now ?? was), null, was == null ? "new" : "removed");
        if (was != now) return new PreviewChange("Layout " + id, was, now);
        return new PreviewChange("Layout " + now, null, change.Before!.Value.GetRawText() == change.After!.Value.GetRawText() ? LayoutPreviews.Same
            : PairOf(change.Before) == PairOf(change.After) ? LayoutChanges.Rearranged : PairOf(change.After) == "side" ? LayoutChanges.SideBySide : LayoutChanges.Stacked);
    }

    // The host names the row that is on the key, the shipped ones among them, and nothing for a key that is let go.
    private PreviewChange KeyLine(string context, string key, OverlayChange change)
    {
        string Row(JsonElement? side) => side is not { } bound || Text(bound, "command") is not { Length: > 0 } command ? "unbound"
            : Text(bound, "label") ?? (_registry!.Commands.TryGetValue(command, out ChromeCommand? row) ? row.Label : command);
        return new PreviewChange("Key " + key + (KeyMapModel.Where.TryGetValue(context, out string? place) ? " (" + place + ")" : ""), Row(change.Before), Row(change.After));
    }

    private PreviewChange LookLine(string name, string look)
    {
        string[] at = name.Split('.', 3); string? family = at.Length == 3 ? at[1] : null;
        string id = at[0] == "knob" ? "tuning.knob." + at[^1] : at[0] == "override" ? "tuning.role." + at[^1] : "appearance." + name;
        Setting? In(string stored) => SettingsList.Named(SettingsList.Of(LookIn(stored, _window!.Look, family), null, true), id);
        Setting? now = In(look);
        return new PreviewChange((now?.Label ?? name) + (family == null ? "" : " (" + _window!.Look.Themes.First(t => t.Id == family).Name + ")"), In(_window!.Look.Store())?.Value,
            now?.Value ?? Values(look).GetValueOrDefault(name, ""));
    }

    private static string Line(OverlayLeft left) => NotInUse + ": " + left.Place + ": " + left.Reason;

    // ----- the host's answers, one small reader each -----

    // `reason` tells of the session's last change for as long as it waits or its fate is not known, `fault` of what this
    // call could not publish.
    private OverlayStanding Standing(JsonElement root)
    {
        string? reason = Text(root, "reason"), fault = Text(root, "fault");
        JsonElement pending = At(root, "pending"), applied = At(root, "applied");
        OverlayWaiting? waits = Text(root, "recorded") == "pending"
            ? new OverlayWaiting(pending.GetProperty("name").GetString()!, pending.GetProperty("step").GetString()!, reason ?? fault, WaitingLines(pending)) : null;
        return new OverlayStanding(root.GetProperty("safe_mode").GetBoolean(), Text(root, "line"), waits == null ? fault ?? reason : null, waits,
            applied.ValueKind == JsonValueKind.Object ? Laid(applied) : null);
    }

    private IReadOnlyList<PreviewChange> WaitingLines(JsonElement pending)
    {
        if (_window == null) return Array.Empty<PreviewChange>();
        IReadOnlyList<OverlayChange> changes = Changes(pending, "changes");
        IReadOnlyDictionary<string, string> Look(Func<OverlayChange, JsonElement?> side) => changes.Where(c => c.Place.StartsWith("theme.", StringComparison.Ordinal) && side(c) != null)
            .ToDictionary(c => c.Place["theme.".Length..], c => side(c)!.Value.GetString()!, StringComparer.Ordinal);
        return Lines(changes, Changes(pending, "stored"), LookOver(_window.Look.Store(), _shippedLook, Look(c => c.Before), Look(c => c.After)), Text(pending, "layout"));
    }

    // Each part is read whole here, the appearance too, so an answer that this window cannot use is refused before anything of
    // it is taken over.
    private OverlayLaid Laid(JsonElement root)
    {
        IReadOnlyDictionary<string, string> look = Map(root.GetProperty("look"));
        LookIn(Over(look), _appearance!, null);
        return new(root.GetProperty("digest").GetString()!, WorkspaceSet.Parse(root.GetProperty("layouts").GetRawText()), KeysOver(root.GetProperty("keymap")), look,
            root.GetProperty("dropped").EnumerateArray().Select(entry => new OverlayLeft(entry.GetProperty("place").GetString()!, entry.GetProperty("message").GetString()!)).ToArray(), Text(root, "layout"));
    }

    // A commit that did not simply succeed says what it did by its code and its fields; without them only the call's error.
    private OverlayOutcome Outcome(int code)
    {
        if (code == Ok) return Read(Laid, out string? unread) is { } laid ? new OverlayOutcome(null, null, null, laid) : new OverlayOutcome("unread", null, unread, null);
        string error = Plain(_host!.LastError());
        return Read(root => new OverlayOutcome(root.GetProperty("code").GetString()!, Text(root, "recorded"), Text(root, "message") ?? error,
            root.GetProperty("published").GetBoolean() ? Laid(root) : null), out _) ?? new OverlayOutcome("refused", null, error, null);
    }

    // The two lists are null for a waiting change that this program cannot read.
    private static IReadOnlyList<OverlayChange> Changes(JsonElement root, string field) =>
        At(root, field) is { ValueKind: JsonValueKind.Array } all
            ? all.EnumerateArray().Select(c => new OverlayChange(c.GetProperty("place").GetString()!, Value(c, "before"), Value(c, "after"), Text(c, "reason"))).ToArray() : Array.Empty<OverlayChange>();

    // The overlay's bindings over the shipped ones. A key that runs a language-defined row is the session's, whose router
    // runs it: this window has no such row, and lets go of the key.
    private Keymap KeysOver(JsonElement keymap)
    {
        JsonNode keys = JsonNode.Parse(keymap.GetRawText())!;
        foreach (JsonNode? binding in keys["bindings"]!.AsArray())
            if (!_registry!.Commands.ContainsKey((string?)binding!["command"] ?? "")) binding["command"] = "";
        return Keymap.Parse(keys.ToJsonString(), _registry!, _shippedKeys);
    }

    private static IReadOnlyDictionary<string, string> Map(JsonElement values) =>
        values.EnumerateObject().ToDictionary(value => value.Name, value => value.Value.GetString()!, StringComparer.Ordinal);
    private static JsonElement At(JsonElement of, string field) => of.ValueKind == JsonValueKind.Object && of.TryGetProperty(field, out JsonElement value) ? value : default;
    private static string? Text(JsonElement of, string field) => At(of, field) is { ValueKind: JsonValueKind.String } text ? text.GetString() : null;
    private static JsonElement? Value(JsonElement of, string field) => At(of, field) is { ValueKind: not (JsonValueKind.Null or JsonValueKind.Undefined) } value ? value.Clone() : null;

    // Reads the last answer. One that this build cannot read stops nothing: `unread` says so.
    private T? Read<T>(Func<JsonElement, T> reader, out string? unread) where T : class
    {
        try
        {
            using var answer = JsonDocument.Parse(_host!.Answer());
            if (answer.RootElement.GetProperty("version").GetInt32() != Version) throw new FormatException("only version 1 is supported");
            unread = null;
            return reader(answer.RootElement);
        }
        catch (Exception error) when (error is JsonException or FormatException or KeyNotFoundException or InvalidOperationException)
        {
            unread = "Your customisations could not be read: " + error.Message;
            return null;
        }
    }

    private static string Plain(string error) => error.StartsWith(Refused, StringComparison.Ordinal) ? error[Refused.Length..] : error;
}

/// <summary>The parts of a layout step (FrameLayout) with the mark of the customisations in force beside them.</summary>
public static class OverlayParts
{
    public static Func<IReadOnlyList<string>> With(this Func<IReadOnlyList<string>> parts, OverlaySession overlay) => () => overlay.Beside(parts());
    public static Action<IReadOnlyList<string>> With(this Action<IReadOnlyList<string>> put, OverlaySession overlay) => parts => { overlay.Taking(); put(parts); };
}
