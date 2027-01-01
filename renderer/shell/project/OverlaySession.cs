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
    /// <summary>Confirms the layout that an answer owed, once the frame shows it: <c>{"layout", "token"}</c> and no more.</summary>
    int Shown(string confirmation);
    /// <summary>What the last of these calls answered. It is read before any other call.</summary>
    string Answer();
    string LastError();
}

/// <summary>The window's parts that a customisation is prepared over, and the ones that it goes to.</summary>
public interface IOverlayWindow
{
    /// <summary>The layout in use.</summary>
    string Layout { get; }
    /// <summary>Whether the frame is built as it was last told to be, so that its next picture shows it.</summary>
    bool Built { get; }
    WorkspaceSet Layouts { get; }
    FrameModel Model { get; }
    LayoutKeeps? Keeps { get; }
    LayoutPreviews? Previews { get; }
    Appearance Look { get; }
    LayoutTracker Tracker { get; }
    /// <summary>The layout in use does not stand at its own arrangement: what its tab is marked by.</summary>
    bool Rearranged { get; }
    /// <summary>The keys in force, with the key set in use over the laid ones; its name, or null without key sets; and every
    /// key set over the keys that the program ships.</summary>
    Keymap Keys { get; }
    string? KeySet { get; }
    IReadOnlyDictionary<string, Keymap> KeySets { get; }
    SessionFeed Feed { get; }
    /// <summary>Whether a warning stands in the notice's place.</summary>
    bool Warned { get; }
    void TakeLayouts(WorkspaceSet layouts, string? show);
    void TakeKeys(Keymap keys);
    void TakeLook(string stored);
    void UseKeySet(string name);
    /// <summary>A layout, in use or not, stands in its own arrangement again.</summary>
    void ResetLayout(string id);
    /// <summary>Opens the list of the solver's own changes.</summary>
    void ShowOwn();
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
/// <paramref name="ToolKeys"/> has the row of each key that runs one of the solver's own tools, by <c>context.key</c>: the
/// session's router runs it, and <paramref name="Keys"/> lets go of it. <paramref name="Show"/> is the layout that the change
/// shows, or null, and <paramref name="Token"/> what confirms that it was shown.</summary>
public sealed record OverlayLaid(string Digest, WorkspaceSet Layouts, Keymap Keys, IReadOnlyDictionary<string, string> ToolKeys,
    IReadOnlyDictionary<string, string> Look, IReadOnlyList<OverlayLeft> Left, string? Show, string? Token);

/// <summary>What a commit did. <paramref name="Code"/> is null when it simply succeeded, and <paramref name="Laid"/> is null
/// when it put nothing in force.</summary>
public sealed record OverlayOutcome(string? Code, string? Recorded, string? Message, OverlayLaid? Laid);

/// <summary>A change of the session's history that the solver's file does not have yet: the entry that made it, the step of
/// the history (change, undo or redo), why it waits, and what it changes, in the window's words.</summary>
public sealed record OverlayWaiting(string Name, string Step, string? Reason, IReadOnlyList<PreviewChange> Changes);

/// <summary>How the customisations stand. <paramref name="Word"/> is how the session's last change does, in the window's words,
/// or null without one, and <paramref name="Reason"/> why; <paramref name="NoEffect"/> has the parts of it that are not in use.
/// <paramref name="Fault"/> is what this call could not do, told once. <paramref name="Digest"/> names what is in force, and
/// <paramref name="Applied"/> is what the host has put in force since the window was last told.</summary>
public sealed record OverlayStanding(bool SafeMode, bool Unreadable, string? Line, string? Word, string? Reason, IReadOnlyList<OverlayLeft> NoEffect,
    string? Fault, OverlayWaiting? Waiting, string? Digest, OverlayLaid? Applied, JsonObject? File, string? Base);

/// <summary>
/// The solver's customisations in this window (K2 C1, C2): opened once, laid once over what the program ships, changed only
/// by a preview that the solver applies, and stepped back and forth by the session's layout history. The host decides and
/// writes; this class turns its answers into what the window shows, by their codes and fields and never by a sentence.
/// </summary>
public sealed partial class OverlaySession
{
    public const int Ok = 0, Version = 1;
    public const string ProductFormat = "magic600-overlay-product";
    public const string FolderVariable = "M600_OVERLAY_DIR", SafeModeVariable = "M600_SAFE_MODE";
    public const string UndoRow = "layout.undo", RedoRow = "layout.redo", RollRow = "layout.roll", NothingHere = "; this step changes nothing here now";
    /// <summary>The row that prepares a waiting change again (a draft row: the command table has none for it).</summary>
    public const string RetryRow = "work.layout.retry", RetryLabel = "Apply waiting change";
    public const string RetryHelp = "Prepares the change that is in this session's history and not in your customisations yet; nothing moves before Apply";
    public const string SafeModeLine = "Safe mode: your customisations are not in use";
    public const string NoneWaits = "no change waits to be applied again", NotInUse = "Not in use";
    /// <summary>The words for how the session's last change stands. A word of the host that this window does not know is
    /// <see cref="Unknown"/>, never a success.</summary>
    public const string InUse = "In use", Unconfirmed = "Delivery not confirmed", NotYet = "Not in use yet", Partly = "Partly in use", Other = "Other settings in use", Unknown = "Unknown";
    public const string UnreadableLine = "Your customisations cannot be read now; what is in use stays", UnknownLine = "It is not known whether your last change is in use";
    public const string TakenLine = "Your customisations changed and are in use now", NoRun = "This change comes from no run of your programs; run the program again";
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
    // How the last change stands by the host's last answer, and the line of what is wrong that the window said last.
    private string? _word, _wrong;
    // The layout that the host has shown to the window and waits to hear of, and whether that was tried since the last answer.
    private (string Layout, string Token, bool Tried)? _owed;
    // The step that was on its way when its session went, until the window has said what it leaves out of the file.
    private Crossing? _left;

    public OverlaySession(IOverlayHost? host) => _host = host;

    /// <summary>Why the service is not here, or null.</summary>
    public string? Missing => _host is { MissingExport: null } ? null : RowWords.NotBuilt;
    /// <summary>Why the customisations are out of use in this window, or null once they are laid.</summary>
    public string? Off { get; private set; } = RowWords.NotBuilt;
    public bool SafeMode { get; private set; }
    /// <summary>The customisations in force, or null while the product stands alone. Which keys run a tool, and what is left
    /// out, go by the tools of the session: until the open one has said it, those keys are the file's and nothing is left out.</summary>
    public OverlayLaid? InForce { get => _laid is { } laid && _told != _session ? laid with { ToolKeys = ToolKeysOf(_known), Left = Array.Empty<OverlayLeft>() } : _laid; private set => _laid = value; }
    private OverlayLaid? _laid;
    /// <summary>The digest of the customisations in force, or null while the product stands alone: what a run's record names.</summary>
    public string? Digest => _laid?.Digest;
    /// <summary>Whether the window goes by other settings than that digest names: a change that no file has, as the number in the
    /// bar last counted it.</summary>
    public bool Differs { get; private set; }
    public OverlayWaiting? Waiting { get; private set; }
    /// <summary>How the session's last change of the customisations stands, in the window's words, or null without one. Until
    /// the frame has shown the layout of a change, its delivery is not confirmed.</summary>
    public string? State => _owed != null && _word is null or InUse ? Unconfirmed : _word;
    /// <summary>The product's appearance with the customisations' values on it: what the window starts with.</summary>
    public string Look => Over(InForce!.Look);
    private string Over(IReadOnlyDictionary<string, string> look) => LookOver(_shippedLook, _shippedLook, new Dictionary<string, string>(), look);

    /// <summary>The overlay's folder: M600_OVERLAY_DIR, else a folder beside the shell's user data.</summary>
    public static string ResolveFolder(string? named, string userData) =>
        string.IsNullOrWhiteSpace(named) ? Path.Combine(userData, "overlay") : named.Trim();

    /// <summary>Whether this start leaves the solver's file alone: the launch switch, or Shift held at every look, from the
    /// start on. A key that could not be read (null) is not held.</summary>
    public static bool AsksSafeMode(string? variable, params bool?[] shift) => variable == "1" || shift.Length > 0 && shift.All(held => held == true);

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
        else { _open = true; SafeMode |= now.SafeMode; _notice = now.Unreadable ? _wrong = UnreadableLine : now.Line; }
        if (SafeMode) Stop(SafeModeLine);
    }

    private void Stop(string why) { _open = false; Off = _notice = why; }

    /// <summary>Lays the customisations over what the program ships, once, while the frame is made. The answer is what the
    /// frame takes over, or null: then the product stands as it is.</summary>
    public OverlayLaid? Lay(WorkspaceSet layouts, Keymap keys, CommandRegistry registry, Appearance look)
    {
        _shippedLook = look.Store();
        if (!_open) return null;
        (_registry, _shippedKeys, _appearance, _shippedLayouts) = (registry, keys, look, layouts);
        if (_host!.Lay(BuildProductJson(layouts, keys, registry, look)) != Ok) Stop(Plain(_host.LastError()));
        else if (Read(Laid, out string? unread) is not { } laid) Stop(unread!);
        else { (InForce, Off, _mark) = (laid, null, laid.Digest); _marks[_mark] = new Mark(laid.Digest, null); Owes(laid); }
        return InForce;
    }

    /// <summary>The frame stands: what the start has to say, once, and how the open session's changes stand.</summary>
    public void Attach(IOverlayWindow window)
    {
        _window = window;
        IReadOnlyList<OverlayLeft> left = InForce?.Left ?? Array.Empty<OverlayLeft>();
        foreach (OverlayLeft entry in left) window.Feed.Console.Log(Line(entry));
        if (_notice != null) window.Feed.Console.Log(_notice);
        window.Feed.Jobs.Changed += JobsChanged;
        // Safe mode is already said by the band above the views, in SafeModeLine; Console keeps the line.
        string? said = SafeMode ? null : _notice ?? (left.Count == 0 ? null : left.Count == 1 ? Line(left[0]) : left.Count + " customisations are not in use; the Console says why");
        _notice = null;
        // A warning of the start itself keeps its place; the Console has every line.
        if (said != null && !window.Warned) window.Say(said, true);
        Within(() => Follow(null, again: false));
    }

    public void Detach()
    {
        if (_window != null) _window.Feed.Jobs.Changed -= JobsChanged;
        // A step that is still on its way ends without this window: its receipt finds nothing to go on with.
        (_window, _crossing) = (null, null);
    }

    // ----- one operation, one session -----

    // A call of the host ends the keys on their way, and one of them may open another session. So an operation is bound to the
    // session in which it was asked: it comes in by Within, and each of its ways to the host is an Ask, which compares the
    // session before the call and after the answer. Where it is another one, or was, Gone ends the whole operation, past every
    // loop, and the open session is asked how it stands only then (Next). What the window changes for the operation comes after
    // its last call, or is `done`: with the answer of the call that did it, and whole, whatever session is open by then.
    private sealed class Gone : Exception { }
    // The numbers of this window's own for the session that is open, for the one that the operation was asked in, for the one
    // that was last asked how it stands, and for the one that has said so; and how deep in operations the window is.
    private int _session, _asked, _followed, _told, _within;
    // What an answer that came with another session has put in force. The host tells that once.
    private OverlayLaid? _late;
    // What the operation has done and what is to be said of it, should it end on the way.
    private (string Line, bool Warns)? _did;

    private void Within(Action operation, Action? gone = null)
    {
        int outer = _asked; bool ended = false;
        (_asked, _within) = (_session, _within + 1);
        try { operation(); }
        catch (Gone) { ended = gone != null; gone?.Invoke(); }
        finally { (_asked, _within) = (outer, _within - 1); }
        if (_within == 0 && _followed != _session) Next(ended);
    }

    private T Ask<T>(Func<T> call, Action<T>? done = null)
    {
        Same();
        T answer = call();
        done?.Invoke(answer);
        Same();
        return answer;
    }

    private void Same() { if (_session != _asked) throw new Gone(); }

    // The ways that go by the window, and the calls that answer how things stand.
    private void Settle() => Ask(() => { _window!.SettleKeys(); return true; });
    private void TakeReceipts() => Ask(() => { _window!.TakeReceipts(); return true; });
    private SentCall Send(string row, string args, UserEvent? asked) => Ask(() => _window!.Send(row, args, asked));
    private bool Stand(Func<int> call) => Ask(() => call() == Ok, told => { if (told && _session != _asked) _late = Read(Standing, out _)?.Applied ?? _late; });

    // The solver's operation ended on the way: what it leaves out of the file, or what it had done, and why it goes no further.
    private void Ended()
    {
        OwnChange[] lost = Unkept(); (_crossing, _left) = (null, null);
        Leaves(lost.Length > 0 ? OwnChanges.NotKeptLine(lost, SessionRows.OtherSession) : (_did is { } did ? did.Line + "; " : "") + SessionRows.OtherSession, lost.Length > 0 || _did?.Warns != false);
    }

    // The last word of the earlier session. A warning of the open one may take its place at once, so the Console has it too.
    private void Leaves(string line, bool warns)
    {
        _window?.Feed.Console.Log(line);
        _window?.Say(line, warns);
    }

    /// <summary>The host runs another session, or none, and the receipts are still to be read. What belonged to the earlier one
    /// goes: its preview, its change that waits, what its last change was and the write after that, its step on the way, the
    /// layout that it waits to hear of, why it left an entry out, and the files that its steps left. The solver's own stays:
    /// what is in force, and what was kept. LeaveLayout retires the solve's arrangement and pending gestures.</summary>
    public void Forget()
    {
        _session++;
        TakingUp(() => LeaveLayout());
        if (_late is { } late) _late = late with { Show = null, Token = null };
        Clear();
    }

    private void Clear()
    {
        if (_window?.Previews is { Overlay: not null } previews) previews.Dismiss();
        _left = _crossing ?? _left;
        (_crossing, Waiting, _change, _written, _owed) = (null, null, null, null, null);
        _refused.Clear();
        _marks.Clear();
        if (InForce is { } laid) _marks[_mark] = new Mark(laid.Digest, null);
    }

    /// <summary>The other session is open, or none is, and its first receipts are read. How the customisations stand in it is
    /// asked at once, or when the operation has ended that met it on the way.</summary>
    public void SessionChanged()
    {
        Forget();
        if (_within == 0) Next(false);
    }

    /// <summary>The open session has a program's rows now, and the host the keys that the customisations give them. The window
    /// takes that over without a word: it lets go of those keys, and no longer says that they are not in use.</summary>
    public void Registered()
    {
        if (_within == 0 && _followed == _session) Within(() => Follow(null, again: false, quiet: true));
    }

    // What the ended operation took over last was still the earlier session's. What that one's step had set aside is named,
    // since the step is not waited for, and then the open session has its word: what is wrong there, or, where nothing was
    // `said` just now, that other customisations are in use.
    private void Next(bool said)
    {
        Clear();
        _followed = _session;
        OwnChange[] lost = Unkept(); (_left, _did) = (null, null);
        Within(() => TakingUp(() =>
        {
            if (lost.Length > 0) Leaves(OwnChanges.NotKeptLine(lost, null), true);
            Follow(null, quiet: said || lost.Length > 0);
            OpenLayout();
        }));
    }

    // ----- the layout that a change shows -----

    // An answer that shows a layout has a token: the window owes the host the word that its frame has shown it.
    private void Owes(OverlayLaid laid)
    {
        if (laid is { Show: { } layout, Token: { } token } && _owed?.Token != token) _owed = (layout, token, false);
    }

    /// <summary>A picture of the frame is on the screen. Where it is the first one of a layout that the host waits to hear of,
    /// this confirms it, once for each answer: a confirmation that the host refuses is said and not repeated with every picture.</summary>
    public void Drawn()
    {
        if (_pending.Count > 0 && !_busy!() && !_dragging!()) Within(FlushLayout);
        if (Off != null || _owed is not { Tried: false } owed || _window is not { Built: true } window || window.Layout != owed.Layout) return;
        _owed = owed with { Tried = true };
        Within(() =>
        {
            if (Stand(() => _host!.Shown("{\"layout\":" + JsonSerializer.Serialize(owed.Layout) + ",\"token\":" + JsonSerializer.Serialize(owed.Token) + "}")))
            {
                _owed = null;
                Stands(null, null, true);
                // The host waits on: this picture is not tried again before another answer.
                if (_owed?.Token == owed.Token) _owed = owed with { Tried = true };
            }
            else Wrong(Plain(_host!.LastError()));
            Changed?.Invoke();
        });
    }

    // ----- a change: prepared, applied -----

    /// <summary>Holds what a run asked for as a preview, whose chip the frame shows: nothing moves and nothing is written before
    /// the solver's Apply. <paramref name="run"/> tells of the run: its number (<c>run</c>), its <c>module</c> and its
    /// <c>entry</c>. The host has the changes by that number and takes them from nobody else. The answer is the line that says
    /// so, or why there is none; the frame's notice has it too.</summary>
    public string Prepare(string run)
    {
        string line = SessionRows.OtherSession;
        Within(() => line = Told(Staged(run)), () => Leaves(line, true));
        return line;
    }

    /// <summary>The same for a press in the list of the modules: <paramref name="request"/> puts one of the solver's copies in the place of a
    /// module, or takes modules back. <paramref name="scripts"/> are the open ones that import such a module by its name.</summary>
    public string PrepareModule(string request, string name, IReadOnlyList<string> scripts)
    {
        string line = SessionRows.OtherSession;
        Within(() => line = Told(Off ?? Ready() ?? Preview(request, "modules." + name, name, FromModules, scripts.Select(script => new PreviewChange(script, null, "check it again")))), () => Leaves(line, true));
        return line;
    }

    private string Told(string? why)
    {
        string line = why == null ? LayoutPreviews.PreparedLine(_window!.Previews!.Current!) : RowWords.Plain(why)!;
        _window?.Say(line, why != null);
        return line;
    }

    private string? Staged(string run)
    {
        if (Off != null) return Off;
        using var told = JsonDocument.Parse(run);
        if (At(told.RootElement, "run") is not { ValueKind: JsonValueKind.Number } number) return NoRun;
        string entry = Text(told.RootElement, "entry") ?? "";
        return Preview("{\"run\":" + number.GetRawText() + ",\"layout\":" + JsonSerializer.Serialize(_window?.Layout) + "}", Text(told.RootElement, "module") + "." + entry, entry, "script");
    }

    private string? Preview(string request, string id, string name, string source, IEnumerable<PreviewChange>? more = null)
    {
        if (_window?.Previews is not { } previews) return RowWords.NotBuilt;
        Settle();
        // What came into force meanwhile is taken over and said first, so that the change is shown over what the solver sees.
        Follow(null, again: false);
        ulong number = 0;
        if (!Ask(() => _host!.Preview(request, out number) == Ok))
        {
            // The refusal may tell of a step that the call could not put in the file: what waits now is asked for.
            string refused = Plain(_host!.LastError());
            Follow(null, again: false);
            return refused;
        }
        // The host holds one preview, so the one that this window showed is over.
        if (previews.Overlay != null) previews.Dismiss();
        string? why = null;
        bool read = Read(root =>
        {
            // A step back or forth that is tried again goes under what is set aside: nothing changes there.
            bool under = source == FromSession && WaitingWay != null;
            IReadOnlyList<OverlayChange> In(string field) => Changes(root, field).Where(change => !under || !_aside.ContainsKey(change.Place)).ToArray();
            IReadOnlyList<OverlayChange> changes = In("changes");
            string? show = Text(root, "layout");
            string look = LookOver(_window.Look.Store(), _shippedLook, Here().Look, Here(Map(root.GetProperty("look")), under));
            why = NewIssues(_window.Look, look) is { Count: > 0 } issues ? "Low contrast: " + string.Join("; ", issues)
                : previews.Prepare(id, name, source, Arrangement(show ?? _window.Layout, changes), Lines(changes, In("stored"), look, show).Concat(more ?? []).ToArray(), show, number);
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
        if (preview.Source == FromModules) return ApplyModules(preview, number);
        Settle();
        // A key that was on its way may have changed the layout.
        if (previews.ApplyReason(preview.Id) is { } late) return late;
        // A step back or forth that waited is taken over as that step; another change that is applied meanwhile is none.
        string? way = preview.Source == FromSession ? WaitingWay : null;
        OverlayOutcome outcome = Ask(() => Outcome(_host!.Commit(number)), told =>
        {
            // The session has another last change now, or may have.
            if (told.Laid != null || told.Recorded != "no") (_written, _change, _did) = (null, told.Laid != null ? (_file, null) : null, (told.Message ?? LayoutPreviews.AppliedLine(preview), told.Code != null));
            if (told.Laid is not { } laid) return;
            // The file has the change, and an entry of it may not be in use all the same.
            if (laid.Left.Except(_laid!.Left).ToArray() is { Length: > 0 } left) _did = (_did!.Value.Line + "; " + LeftWords(left), true);
            Waiting = null;
            Take(laid, LayoutPreviews.StepName(preview), way, way != null, preview.Source != FromSession);
        });
        TakeReceipts();
        Keeps(asked);
        if (outcome.Code != NotRecorded) previews.Dismiss();
        (string line, bool warns) = _did ?? (outcome.Message!, true);
        _window.Say(line, warns);
        // The answer tells of this call; how the change stands, and what of it is not in use, the state does.
        Follow(null, outcome.Message);
        return null;
    }

    // Where a change comes from that is tried again, and the row of the step back or forth that waits.
    private const string FromSession = "session", FromModules = "modules";
    private const string UndoStep = "undo", RedoStep = "redo";
    private string? WaitingWay => Waiting?.Step switch { UndoStep => UndoRow, RedoStep => RedoRow, _ => null };

    private static string LeftWords(IReadOnlyList<OverlayLeft> left) =>
        left.Count == 1 ? "not in use: " + left[0].Place + ": " + left[0].Reason : left.Count + " parts are not in use, the Console says which";

    // ----- the rows -----

    /// <summary>In a solve every layout step goes to the session, including in safe mode.</summary>
    public bool Handles(string command, string? argument) => _home != null && LayoutTracker.Handles(command)
        || _window != null && (LineOf(command, argument) != null ? _window.Previews != null : Off == null && command switch
    {
        RetryRow or OwnChanges.OpenRow or OwnChanges.KeepRow or OwnChanges.BackRow => _window.Tracker.Tracking,
        LayoutPreviews.ApplyRow => _window.Previews is { Overlay: not null, Current: { } preview } && LayoutPreviews.IdOf(argument) == preview.Id,
        UndoRow or RedoRow => Waiting != null || (Beyond(command) is { } mark ? mark != _mark || Between(_window.Tracker.Layout.Cursor + (command == RedoRow ? 1 : -1)).Any(Written) : Hint(command) != null),
        RollRow => Crosses(argument),
        _ => false,
    });

    public string? Unavailable(string command, string? argument) => command switch
    {
        RetryRow => Waiting == null && _word != Partly ? NoneWaits : null,
        OwnChanges.OpenRow => Own().Count == 0 ? OwnChanges.NoChange : null,
        OwnChanges.KeepRow => KeepReason(argument),
        OwnChanges.BackRow => argument == null ? OwnChanges.NeedsPlace : Own().All(change => change.Place != argument) ? OwnChanges.NoChange + " at " + argument : null,
        LayoutPreviews.ApplyRow when LineOf(command, argument) == null => _window!.Previews!.ApplyReason(LayoutPreviews.IdOf(argument)),
        _ => null,
    };

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (command == OwnChanges.OpenRow) { _window!.ShowOwn(); return; }
        if (LineOf(command, argument) is { } arrangement) { Told(_window!.Previews!.Prepare(LineId, LineName, "console", arrangement)); return; }
        _did = null;
        Within(() => Does(command, argument, asked), Ended);
    }

    private void Does(string command, string? argument, UserEvent? asked)
    {
        if (_home != null && _pending.Count > 0) { Settle(); FlushLayout(); }
        // The waiting change, prepared again: the solver asks for it, and applies it as any other.
        if (command == RetryRow) { Told(Preview("{\"retry\":true}", RetryLabel, Waiting?.Name ?? "your last change", FromSession)); return; }
        string? why = command switch
        {
            OwnChanges.KeepRow or OwnChanges.BackRow when asked == null => SessionGate.SolverOnly,
            OwnChanges.KeepRow => Keep(argument),
            OwnChanges.BackRow => PutBack(argument),
            LayoutPreviews.ApplyRow => Apply(asked),
            RollRow => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int to)
                && to < _window!.Tracker.Layout.Steps.Count ? Roll(to, asked) : "Choose a layout step",
            _ => Step(command, asked),
        };
        if (why != null) _window!.Say(RowWords.Plain(why)!, true);
        else if (command != LayoutPreviews.ApplyRow) _window!.Unsay();
        if (_home != null && _pending.Count > 0 && !_busy!() && !_dragging!()) FlushLayout();
    }

    // ----- the layout history -----

    /// <summary>A step of the window's layout history also has the mark of the customisations that it was made under, as its
    /// last part. Another mark means the step between them is a prepared change.</summary>
    internal IReadOnlyList<string> Beside(IReadOnlyList<string> parts)
    {
        string[] all = parts.Append(_own.ToString(CultureInfo.InvariantCulture)).Append(_mark).ToArray(); all[1] = InSteps(all[1]);
        if (_home != null) { all[0] = ForSolve(all[0]); all[2] = _window!.Model.Arranged(); if (!_window.Rearranged) all[5] = (all[5] + " " + LayoutTracker.Own).Trim(); }
        return all;
    }

    /// <summary>Before a step's own parts go back: what the session's step, or a write that goes with it, has put in force. The
    /// answer is the parts as the window takes them.</summary>
    internal IReadOnlyList<string> Taking(IReadOnlyList<string> parts)
    {
        _own = int.Parse(parts[^2], CultureInfo.InvariantCulture);
        _taking?.Invoke();
        string[] here = parts.ToArray(); here[1] = InWindow(here[1]);
        if (_home == null) return here;
        // A way back or forth brings those lines of the look alone that its step had changed: the others are as the customisations left
        // them just now. A layout that stood at its own arrangement does so again, whatever that is now.
        here[0] = WithSettings(_window!.Tracker.Passing is { } passed ? LayoutWork.Over(_window.Look.Store(), parts[0], passed.Where(part => part[0] == '.')) : parts[0]);
        if (LayoutTracker.Says(parts, LayoutTracker.Own) && OwnPanes(parts[1]) is { } own) here[2] = own;
        return here;
    }

    private static string MarkOf(LayoutStep step) => step.State.Split(LayoutTracker.Cut)[^1];

    // The mark of the window's step before or after the one in force, or null past the first or the last.
    private string? Beyond(string way)
    {
        LayoutHistory layout = _window!.Tracker.Layout;
        int at = layout.Cursor + (way == RedoRow ? 1 : -1);
        return at >= 0 && at < layout.Steps.Count ? MarkOf(layout.Steps[at]) : null;
    }

    private string? Hint(string way) => way == RedoRow ? _window!.Feed.Last?.Layout.Redo : _window!.Feed.Last?.Layout.Undo;

    // One step: the window's own with what was written with it, or one that the session holds, whose receipt brings the window
    // along (Received).
    private string? Step(string way, UserEvent? asked)
    {
        Settle();
        if (_home != null)
        {
            if (Hint(way) is not { } target) return "No layout change to " + (way == RedoRow ? "redo" : "undo");
            string args = "{\"hint\":" + target + "}";
            return Beyond(way) == _mark || Off != null ? Send(way, args, asked).Why : Across(way, asked, args);
        }
        if (Waiting == null && Beyond(way) == _mark)
        {
            Follow(null, again: false);
            if (Beyond(way) == _mark) return Walk(_window!.Tracker.Layout.Cursor + (way == RedoRow ? 1 : -1), asked);
        }
        return Hint(way) is { } hint ? Across(way, asked, "{\"hint\":" + hint + "}")
            : "No layout change to " + (way == RedoRow ? "redo" : "undo");
    }

    private bool Crosses(string? argument)
    {
        LayoutHistory layout = _window!.Tracker.Layout;
        return layout.Cursor >= 0 && int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int to) && to < layout.Steps.Count
            && (Between(to).Any(Written) || Enumerable.Range(Math.Min(to, layout.Cursor), Math.Abs(to - layout.Cursor) + 1).Any(i => MarkOf(layout.Steps[i]) != _mark));
    }

    // A roll over steps that the session holds: each of those by itself, the window's own between them at once. It ends where
    // the session goes no further.
    private string? Roll(int to, UserEvent? asked)
    {
        LayoutHistory layout = _window!.Tracker.Layout; string mark = _mark;
        Settle();
        Follow(null, again: false);
        // Something else came into force meanwhile, which is a step of its own and is said: the steps are others now.
        if (_mark != mark) return null;
        while (layout.Cursor != to)
        {
            int by = Math.Sign(to - layout.Cursor), next = layout.Cursor + by;
            LayoutStep wanted = layout.Steps[next];
            if (_home != null)
            {
                int from = layout.Cursor;
                if (Step(by < 0 ? UndoRow : RedoRow, asked) is { } stop) return stop;
                if (layout.Cursor != from + by) return null;
            }
            else if (MarkOf(wanted) == _mark)
            {
                while (next != to && MarkOf(layout.Steps[next + by]) == _mark) next += by;
                if (Walk(next, asked) is { } late) return late;
            }
            else if (Step(by < 0 ? UndoRow : RedoRow, asked) is { } why) return why;
            else if (!ReferenceEquals(layout.Steps[layout.Cursor], wanted)) return null;
        }
        return null;
    }

    /// <summary>A receipt: a step back or forth of the session's layout history is followed, whoever asked for it. One that is
    /// read while the window goes over to another session is no step of what is in force then: that is followed as a whole.</summary>
    public void Received(CommandReceipt receipt)
    {
        if (_followed != _session) return;
        Within(() =>
        {
            if (receipt is { Outcome: CommandOutcome.Committed, Changed: HistoryChange.Workspace, Way: HistoryWay.Undo or HistoryWay.Redo })
            {
                string way = receipt.Way == HistoryWay.Undo ? UndoRow : RedoRow;
                if (_home != null) Moved(way);
                else { _written = null; Follow(way); }
            }
            Came(receipt);
        });
    }

    // The solve's log went one step back or forth, and the window goes there.
    private void Moved(string way)
    {
        LayoutTracker tracker = _window!.Tracker; LayoutHistory layout = tracker.Layout; int at = layout.Cursor, to = Towards(way);
        bool here = to >= 0 && to < layout.Steps.Count;
        if (here && to != at && MarkOf(layout.Steps[to]) == _mark)
        {
            // A step that has nothing left to change, such as an earlier sitting's theme, which is no solve's: the press is answered.
            string? nothing = layout.Steps[at].State == layout.Steps[to].State ? layout.Steps[Math.Max(at, to)].Name + NothingHere : null;
            if (Walk(to, _input) is { } why) _window.Say(why, true);
            else if (nothing != null) _window.Say(nothing, false);
        }
        else
        {
            _written = null;
            Follow(way);
            // Without the customisations nothing comes into force with the step: the window goes there by itself.
            if (here && to != at && layout.Cursor == at && Waiting == null) Goes(to, null);
            // The log goes on past the steps that the window had read.
            else if (!here) ReadLayouts();
        }
        Keeps(_input);
    }

    // To a step that was made under other customisations; `over` puts in force what is in the file now.
    private void Goes(int to, Action? over)
    {
        (_mark, _taking) = (MarkOf(_window!.Tracker.Layout.Steps[to]), over);
        _marks.TryAdd(_mark, new Mark(InForce?.Digest ?? "", null));
        try { _window.Tracker.Execute(RollRow, to.ToString(CultureInfo.InvariantCulture)); } finally { _taking = null; }
    }

    // Asks how the customisations stand: after each opening of a session, before a change is shown and after it is committed,
    // and after a step of the session's history, `way`. `why` is what a call before this one said of a change that waits, and
    // `quiet` that its line stands, which only a warning covers.
    private void Follow(string? way, string? why = null, bool again = true, bool quiet = false)
    {
        if (Off != null || _window == null) return;
        if (!Stand(_host!.State)) Untold(Plain(_host.LastError()));
        else
        {
            Stands(way, why, again, quiet);
            if (_owed is { } owed) _owed = owed with { Tried = false };
        }
        Changed?.Invoke();
    }

    // The host's answer of how things stand: what it has put in force meanwhile is taken over, as the step that the session
    // took or by itself, and then the window says it; a change that waits is named, and so is what is not in use. Nothing is
    // sent again without the solver. What is wrong as before is said once more only where `again` asks for it.
    private void Stands(string? way, string? why, bool again, bool quiet = false)
    {
        if (Read(Standing, out string? unread) is not { } now) { Untold(unread!); return; }
        IOverlayWindow window = _window!; bool waited = Waiting != null, taken = false; JsonObject? before = _file;
        Waiting = now.Waiting;
        OverlayLaid? applied = now.Applied ?? _late;
        (_late, _told) = (null, _session);
        if (applied is { } laid)
        {
            Owes(laid);
            // A layout that comes again, or the way back of a change that waited, puts in force what this window has already.
            taken = laid.Digest != InForce!.Digest || laid.Show != null && laid.Show != window.Layout || way != null && !waited;
            if (taken) Take(laid, way == null ? FollowStep : _registry!.Commands[way].Label, way, way != null && InFile(now.Word));
            else { LogNew(laid); InForce = laid; }
        }
        (_file, _known, _base) = (now.File, now.File ?? _known, now.Base);
        Settled();
        _marks[_mark].To ??= _file;
        // What the change is shows by the file before and after it, where the host says that the file has it.
        if (way != null || _change is { To: null }) _change = InFile(now.Word) ? (way != null ? before : _change!.Value.From, _file) : null;
        // The solver's hand wrote the file after the session's last change. That is no surprise, and where it took the change out
        // the change waits for nothing: the host goes by the file alone and calls it one that has still to come.
        bool byHand = _written != null && now.Digest == _written && now.Word is Other or NotYet;
        if (byHand) Waiting = null;
        _word = now.Digest != InForce!.Digest ? Unknown : byHand ? now.Word == Other && Holds() ? InUse : Other : now.Word;
        foreach (OverlayLeft left in now.NoEffect) window.Feed.Console.Log(Line(left));
        if (Waiting is { } waits) foreach (PreviewChange change in waits.Changes) window.Feed.Console.Log(LayoutPreviews.ChangeLine(change));
        string? wrong = Waiting is { } one ? WaitingLine(one, why ?? now.Fault ?? now.Reason) : now.Fault ?? (now.Unreadable ? UnreadableLine
            : now.Word == Partly ? Partly + "; " + LeftWords(now.NoEffect) : now.Word == Unknown ? UnknownLine + (now.Reason == null ? "" : ": " + now.Reason) : null);
        if (wrong == null) _wrong = null;
        else if (again || taken || wrong != _wrong) { Wrong(wrong); return; }
        if (taken && way == null && !quiet) window.Say(TakenLine, false);
    }

    // The host does not say how things stand: the file is not known either until it does.
    private void Untold(string why) { (_word, _file) = (Unknown, null); Wrong(why); }

    // Whether the host says that the file has the session's last change.
    private static bool InFile(string? word) => word is InUse or Unconfirmed or Partly;

    private void Wrong(string line)
    {
        _wrong = line;
        _window!.Feed.Console.Log(line);
        _window.Say(line, true);
    }

    private void LogNew(OverlayLaid laid)
    {
        foreach (OverlayLeft left in laid.Left.Except(_laid!.Left)) _window!.Feed.Console.Log(Line(left));
    }

    private string WaitingLine(OverlayWaiting waits, string? why) =>
        (waits.Step == "change" ? "" : "The " + waits.Step + " of ") + waits.Name + " is not in use yet" + (why == null ? "" : ": " + why)
        + "; run " + RetryLabel + " or " + _registry!.Commands[waits.Step == "undo" ? RedoRow : UndoRow].Label;

    // The window takes over what is in force, as one step of its layout history: the step that it went back or forth to, when
    // that one was made under the same customisations, else a new one under `name`.
    // `under`: it is the session's own step, which goes under what this window has set aside. `made`: the step is made just now.
    private void Take(OverlayLaid laid, string name, string? way, bool under, bool made = false)
    {
        OverlayLaid before = Here(); IOverlayWindow window = _window!;
        LogNew(laid); Owes(laid);
        if (!under) Yield(laid);
        _refused.Clear();
        InForce = laid;
        OverlayLaid here = Here();
        void Over()
        {
            window.TakeKeys(here.Keys);
            string live = window.Look.Store(), look = LookOver(live, _shippedLook, before.Look, here.Look);
            if (look != live) window.TakeLook(look);
            window.TakeLayouts(here.Layouts, laid.Show);
        }
        LayoutHistory layout = window.Tracker.Layout;
        // In an open solve the log says which step this is: one of the window's, or one that it does not have yet, as a change that
        // waited for the file. What came into force by no step of the log is none of the window's either.
        int to = _home != null && !made ? Towards(way) : way == null ? -1 : layout.Cursor + (way == RedoRow ? 1 : -1);
        string? mark = to != layout.Cursor && to >= 0 && to < layout.Steps.Count ? MarkOf(layout.Steps[to]) : null;
        // It is that step, whatever is in the file by now.
        if (_home != null && mark != null && mark != _mark && _marks.GetValueOrDefault(mark)?.Digest != laid.Digest) _marks[mark] = new Mark(laid.Digest, null);
        if (mark != null && mark != _mark && _marks.GetValueOrDefault(mark)?.Digest == laid.Digest) { Goes(to, Over); return; }
        _mark = laid.Digest + " " + ++_taken;
        _marks[_mark] = new Mark(laid.Digest, _file);
        if (_home != null && (way != null || to >= 0)) window.Tracker.Change(Over); else window.Tracker.Run(name, Over);
        if (way == null && !made) Keeps(_input);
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
        stored.Split('\n', StringSplitOptions.RemoveEmptyEntries).Select(line => line.Split('=', 2)).ToDictionary(line => line[0], line => line[1], StringComparer.Ordinal);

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
            // In force, and nothing there changes by it: what the entry says stands already. A copy that is not in use goes all the same.
            else if (changes.All(c => c.Place != place)) lines.Add(LineOf(place.StartsWith("tools.", StringComparison.Ordinal) ? entry : new OverlayChange(place, entry.After ?? entry.Before, entry.After ?? entry.Before, null), look));
        }
        return lines.OfType<PreviewChange>().ToArray();
    }

    private PreviewChange? LineOf(OverlayChange change, string look)
    {
        static string Tool(JsonElement? of) => of is { } copy && Text(copy, "module") is { } module ? module + " (" + Text(copy, "digest")?[..12] + ")" : "built-in";
        string[] at = change.Place.Split('.', 3);
        return at[0] switch
        {
            // The order follows the layouts, and the session's own router the keys: their lines say it.
            "layouts" => at[1] == "#order" ? null : LayoutLine(at[1], change),
            _ when at[0].StartsWith("router[", StringComparison.Ordinal) => null,
            "keymap" => KeyLine(at[1], at[2], change),
            "theme" => LookLine(change.Place["theme.".Length..], look, _window!.Look.Store()),
            "tools" => new PreviewChange("Tool " + change.Place["tools.".Length..], Tool(change.Before), Tool(change.After)),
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

    // One value of the appearance `look`, and the one in the appearance `stood`.
    private PreviewChange LookLine(string name, string look, string stood)
    {
        string[] at = name.Split('.', 3); string? family = at.Length == 3 ? at[1] : null;
        string id = at[0] == "knob" ? "tuning.knob." + at[^1] : at[0] == "override" ? "tuning.role." + at[^1] : name == "motion" ? "motion.reduced" : "appearance." + name;
        Setting? In(string stored) => SettingsList.Named(SettingsList.Of(LookIn(stored, _window!.Look, family), null, true), id);
        Setting? now = In(look);
        return new PreviewChange((now?.Label ?? SoundChoice.Words(name) ?? name) + (family == null ? "" : " (" + _window!.Look.Themes.First(t => t.Id == family).Name + ")"), In(stood)?.Value,
            now?.Value ?? Values(look).GetValueOrDefault(name, ""));
    }

    private static string Line(OverlayLeft left) => NotInUse + ": " + left.Place + ": " + left.Reason;

    // ----- the host's answers, one small reader each -----

    // `recorded` is how the session's last change stands and `reason` why; `fault` is what this call could not publish. A word
    // that this window does not know, for the change or for the file, is no success, and neither is a wait for nothing.
    private OverlayStanding Standing(JsonElement root)
    {
        JsonElement pending = At(root, "pending"), applied = At(root, "applied"); string? file = Text(root, "file"), reason = Text(root, "reason");
        bool unreadable = file == "unreadable", waits = pending.ValueKind == JsonValueKind.Object;
        string? word = unreadable || file is not ("none" or "used" or "set-aside" or "safe-mode" or "not-open") ? Unknown : Text(root, "recorded") switch
        {
            null => null, "in-use" => InUse, "unconfirmed" => Unconfirmed, "incomplete" => Partly, "other" => Other, "pending" when waits => NotYet, _ => Unknown,
        };
        return new OverlayStanding(root.GetProperty("safe_mode").GetBoolean(), unreadable, Text(root, "line"), word, reason,
            At(root, "no_effect") is { ValueKind: JsonValueKind.Array } left ? left.EnumerateArray().Select(entry => new OverlayLeft(entry.GetProperty("place").GetString()!, Text(entry, "reason") ?? "")).ToArray() : Array.Empty<OverlayLeft>(),
            Text(root, "fault"), word == NotYet ? new OverlayWaiting(pending.GetProperty("name").GetString()!, pending.GetProperty("step").GetString()!, reason, WaitingLines(pending)) : null,
            Text(root, "digest"), applied.ValueKind == JsonValueKind.Object ? Laid(applied) : null, At(root, "overlay") is { ValueKind: JsonValueKind.Object } own ? (JsonObject)JsonNode.Parse(own.GetRawText())! : null, Text(root, "base"));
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
        return new(root.GetProperty("digest").GetString()!, WorkspaceSet.Parse(root.GetProperty("layouts").GetRawText()), KeysOver(JsonNode.Parse(root.GetProperty("keymap").GetRawText())!, _shippedKeys!, out var toolKeys), toolKeys, look,
            LeftIn(root), Text(root, "layout"), Text(root, "token"));
    }

    private static OverlayLeft[] LeftIn(JsonElement root) =>
        root.GetProperty("dropped").EnumerateArray().Select(entry => new OverlayLeft(entry.GetProperty("place").GetString()!, entry.GetProperty("message").GetString()!)).ToArray();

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

    // The overlay's bindings `keys` over others, those of the solver's own tools among them. A key that runs a row of a tool
    // is the session's, whose router runs it: this window has no such row, lets go of the key and keeps the row's name.
    private Keymap KeysOver(JsonNode keys, Keymap over, out IReadOnlyDictionary<string, string> toolKeys)
    {
        var tools = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (JsonNode? binding in keys["bindings"]!.AsArray())
        {
            if (ToolRow(binding!) is not { } row) continue;
            tools[binding!["context"] + "." + binding["key"]] = row;
            binding["command"] = ""; binding.AsObject().Remove("argument"); binding.AsObject().Remove("label");
        }
        toolKeys = tools;
        return Keymap.Parse(keys.ToJsonString(), _registry!, over);
    }

    private string? ToolRow(JsonNode binding) => (string?)binding["command"] is { Length: > 0 } row && !_registry!.Commands.ContainsKey(row) ? row : null;

    // The keys of an overlay file that run a tool, whichever tools the session has.
    private IReadOnlyDictionary<string, string> ToolKeysOf(JsonObject? file)
    {
        var tools = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (JsonNode? binding in file?["keymap"] as JsonArray ?? new JsonArray()) if (ToolRow(binding!) is { } row) tools[binding!["context"] + "." + binding["key"]] = row;
        return tools;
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
    public static Action<IReadOnlyList<string>> With(this Action<IReadOnlyList<string>> put, OverlaySession overlay) => parts => put(overlay.Taking(parts));
}
