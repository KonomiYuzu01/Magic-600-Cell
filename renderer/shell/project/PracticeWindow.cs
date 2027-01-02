using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Magic600.Chrome;

namespace Magic600.Shell;

// K2 gap package 14: the practice copy's window beside the solve's. It is a second process of this program on the copy's folder,
// which the host made and leaves closed (session.practice with "open": false, renderer/bridge/host/src/lifecycle.rs). The solve's
// window starts it, sees whether it runs, and may bring it forward or ask it to close; nothing else goes between the two. This file
// knows no Godot: ShellAdapters.Practice.cs gives it the window, and tools/looklab/tests/K2PracticeTests.cs a process of its own.

/// <summary>Where the copy stands: the host makes it, its process runs, its window was closed, it ended by itself, or none started.
/// </summary>
internal enum CopyAt { None, Making, Open, Closed, Lost, Refused }

/// <summary>The host's worker, which makes the copy while the solve goes on.</summary>
internal interface ICopyHost
{
    /// <summary>Begins a copy by a request of session.practice: its job, or why none began.</summary>
    (ulong Job, string? Why) Begin(string request);
    /// <summary>The folder that the job made, with what came along, where the host says it, or why it made none. All null while it is at
    /// work, which the first answer always says: the copy is getting its place then.</summary>
    (string? Folder, string? Why, CameAlong? Things) Take(ulong job);
}

/// <summary>The copy's process. No member waits for it, whatever it does.</summary>
internal interface ICopyProcess
{
    /// <summary>Why the system started none, or null.</summary>
    string? Refused { get; }
    /// <summary>What it exited with, or null while it runs or starts.</summary>
    int? Ended { get; }
    /// <summary>Brings its window to the front. False where it shows none now.</summary>
    bool Forward();
    /// <summary>Asks its window to close as its own close button does: it asks about its unsaved texts first. False where it shows
    /// none to ask now.</summary>
    bool AskToClose();
}

/// <summary>How a copy ended, in the host's numbers (evidence.rs, Fate): closed, not started, died or did not open its solve, closed once
/// the program had asked it to, or still there when the program went. The code of a close is 0, or <see cref="SessionLifecycle.UnsavedExit"/>
/// where it left unsaved text; one that could not keep it, or did not close whole, failed.</summary>
internal enum CopyFate { Completed = 2, Refused = 3, Failed = 4, Cancelled = 5, Unknown = 7 }

/// <summary>The private-record pipe and launch ID for a practice copy started inside a unit.</summary>
internal readonly record struct CopyEvidence(ulong Launch, IntPtr Pipe);

/// <summary>What the copy's process is started with. A variable without a value is taken out.</summary>
internal sealed record CopyStart(string Program, IReadOnlyList<string> Arguments, IReadOnlyDictionary<string, string?> Variables, CopyEvidence? Evidence = null);

/// <summary>A rectangle of the screen in pixels.</summary>
internal readonly record struct CopyPlace(int X, int Y, int Width, int Height);

internal sealed class PracticeWindow
{
    /// <summary>The variable that says to a window that it is a practice copy's.</summary>
    public const string Variable = "M600_PRACTICE";
    public const string EvidenceVariable = "M600_EVIDENCE";
    public const string TryWords = "Try it on a practice copy", AgainWords = "Open the last practice copy again", MakingWords = "The practice copy is being made",
        OpenWords = "The practice copy is open: show its window", KeptWords = "The practice copy is kept as ",
        NoWindowYet = "the practice copy's window is just opening or closing", Gone = "that practice copy is not there any more", Unlike = "the host made another folder than the one it was asked for",
        LostWords = "The practice copy ended by itself. Your solve is as it was, and the copy can be opened again.", NotOpened = "The practice copy did not open: ",
        UnsavedWords = "The practice copy closed over unsaved text.", Held = "another window has it open";
    private const string TitleHead = "Practice copy - ", FolderTail = "-practice-", Journal = "journal";
    private const int Width = 1000, Height = 700, Every = 10, LockViolation = 33;
    internal const string NoRecord = "its record cannot be kept";
    /// <summary>How long the end of a unit's program waits for its copy. The driver gives the whole program 60 seconds.</summary>
    internal static readonly TimeSpan CloseLimit = TimeSpan.FromSeconds(30);

    // What makes the copy's window the same program with the same settings (launch.py). Every other M600_ variable is this window's own.
    private static readonly HashSet<string> Shared = new(StringComparer.OrdinalIgnoreCase)
    {
        "M600_CORE_DLL", "M600_HOST_DLL", "M600_EDITOR_DLL", "M600_RUNTIME", "M600_ASSETS", "M600_TWIST_MENU", "M600_BUILD_IDENTITY", "M600_RUN_ID", "M600_CHROME", UnitSignals.Variable, OverlaySession.FolderVariable,
    };

    private readonly Func<string, CopyStart> prepares;
    private readonly Func<CopyStart, ICopyProcess> starts;
    private ICopyProcess? process;
    private (ulong Job, string Folder) making;
    // The solve that the copy is of, by its folder.
    private string of = "";
    // What came along into the copy that was made last, by its folder. The host says it once.
    private (string Folder, CameAlong? Things) along = ("", null);
    private string opened = "";
    // The solve whose folder was looked at for its last copy, and whether one was there.
    private (string? Of, bool There) last;
    private int steps;
    private bool asked, leaving;
    // The launch of the copy whose end the record does not have yet, or 0.
    private ulong launch;

    private static readonly StrongBox<(bool Wanted, ulong Launch, IntPtr Pipe, uint Sequence)> evidence = new();

    static PracticeWindow()
    {
        Own = System.Environment.GetEnvironmentVariable(Variable) == "1";
        if (!OperatingSystem.IsWindows()) return;
        uint need = GetEnvironmentVariableW(EvidenceVariable, null, 0);
        MustOpen = Own && need != 0;
        if (Own || need == 0) return;
        char[] buffer = new char[need];
        uint got = GetEnvironmentVariableW(EvidenceVariable, buffer, need);
        TakeEvidence(got < need ? new string(buffer, 0, (int)got) : "");
    }

    /// <summary>Keeps what a copy's record needs of <paramref name="raw"/>, the variable that asks for one, or null without it.</summary>
    internal static void TakeEvidence(string? raw)
    {
        var (launch, pipe) = CaptureEvidence(raw);
        lock (evidence) evidence.Value = (raw != null, launch, pipe, 0);
    }

    /// <param name="prepares">What a copy in this folder is started with.</param>
    /// <param name="starts">Starts it.</param>
    public PracticeWindow(Func<string, CopyStart> prepares, Func<CopyStart, ICopyProcess> starts) => (this.prepares, this.starts) = (prepares, starts);

    /// <summary>Whether this process is a practice copy's window.</summary>
    public static bool Own { get; }
    /// <summary>Whether it is one that a private record tells of. Where its solve does not open, it ends at once with
    /// <see cref="SessionLifecycle.UnopenedExit"/>: closed later, it would stand there as a copy that was used.</summary>
    public static bool MustOpen { get; }

    /// <summary>Launch ID of practice copy <paramref name="copy"/> started by launch <paramref name="parent"/>.</summary>
    public static ulong CopyLaunch(ulong parent, uint copy) => (parent << 32) | copy;

    /// <summary>Duplicates the inherited evidence pipe handle as non-inheritable before the host consumes it. It stays until this process
    /// ends: a copy fetches it by its number, which must not come to mean another thing.</summary>
    internal static (ulong Launch, IntPtr Pipe) CaptureEvidence(string? raw)
    {
        if (!OperatingSystem.IsWindows() || string.IsNullOrEmpty(raw)) return (0, IntPtr.Zero);
        int space = raw.IndexOf(' ');
        if (space <= 0 || space + 1 >= raw.Length
            || !ulong.TryParse(raw.AsSpan(0, space), NumberStyles.None, CultureInfo.InvariantCulture, out ulong launch)
            || launch == 0 || launch >= (1UL << 21)
            || !ulong.TryParse(raw.AsSpan(space + 1), NumberStyles.None, CultureInfo.InvariantCulture, out ulong handle)
            || handle == 0) return (0, IntPtr.Zero);
        IntPtr self = GetCurrentProcess();
        return DuplicateHandle(self, (IntPtr)(long)handle, self, out IntPtr dup, 0, false, DuplicateSameAccess) ? (launch, dup) : (0, IntPtr.Zero);
    }

    /// <summary>Next copy launch ID and non-inheritable pipe handle, or null when nobody asked for a private record. Where one was asked
    /// for and cannot be kept, no copy opens.</summary>
    internal static CopyEvidence? NextEvidence()
    {
        lock (evidence)
        {
            var (wanted, launch, pipe, seq) = evidence.Value;
            if (!wanted) return null;
            if (pipe == IntPtr.Zero || launch == 0) throw new IOException(NoRecord);
            evidence.Value = (wanted, launch, pipe, ++seq);
            return new CopyEvidence(CopyLaunch(launch, seq), pipe);
        }
    }

    private const uint DuplicateSameAccess = 2;
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern uint GetEnvironmentVariableW(string name, char[]? buffer, uint size);
    [DllImport("kernel32.dll")] private static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool DuplicateHandle(IntPtr srcProcess, IntPtr srcHandle, IntPtr dstProcess, out IntPtr dstHandle, uint access, [MarshalAs(UnmanagedType.Bool)] bool inherit, uint options);
    /// <summary>The host that this window holds, or null.</summary>
    public ICopyHost? Host { get; set; }
    public CopyAt At { get; private set; }
    /// <summary>Whether a copy is being made or its process runs: no second one starts beside it.</summary>
    public bool Stands => At is CopyAt.Making or CopyAt.Open;
    /// <summary>Why the last press made no copy, in the host's words or the window's, or null.</summary>
    public string? Refusal { get; private set; }
    /// <summary>What the solver must be told of the copy.</summary>
    public Action<string> Says { get; set; } = _ => { };
    /// <summary>Tells the private record how the copy of a launch ended, and with which code: once for each copy that it was told of.</summary>
    public Action<ulong, CopyFate, uint> Tells { get; set; } = (_, _, _) => { };

    /// <summary>Opens the copy in <paramref name="folder"/> in a window of its own. With <paramref name="request"/> the host makes it
    /// first. Why not, or null.</summary>
    public string? Begin(string folder, string? request) => Refusal = Begins(folder, request);

    private string? Begins(string folder, string? request)
    {
        if (Stands) return At == CopyAt.Making ? MakingWords : OpenWords;
        // One that was opened before this program started may run still. Its window would only say that this one does not open.
        if (request == null) return !File.Exists(Path.Combine(folder, Journal)) ? Gone : InUse(folder) ? Held : Starts(folder);
        if (Host is not { } host) return SessionRows.NoSession;
        var (job, why) = host.Begin(request);
        if (why == null) (making, of, steps, At) = ((job, folder), SolveOf(folder), 0, CopyAt.Making);
        return why;
    }

    /// <summary>One step of the window: whether the copy is made, and whether its process runs. It looks and never waits.</summary>
    public void Step()
    {
        asked = false;
        if (!Stands || ++steps % Every != 0) return;
        if (At == CopyAt.Making)
        {
            var (folder, why, things) = Host?.Take(making.Job) ?? (null, SessionRows.NoSession, null);
            // Only the folder that was asked for is opened, which is never the solve's.
            bool made = folder != null && Path.GetFullPath(folder) == Path.GetFullPath(making.Folder);
            if (made) along = (making.Folder, things);
            if (folder != null) why = made ? Starts(making.Folder) : Unlike;
            if (why != null) Ends(CopyAt.Refused, NotOpened + SessionLifecycle.Plain(why) + Kept(making.Folder));
        }
        else Look();
    }

    private void Look()
    {
        if (process?.Refused is { } refused)
        {
            Tell(CopyFate.Refused);
            Ends(CopyAt.Refused, NotOpened + refused + Kept(opened));
        }
        else if (process?.Ended is { } code)
        {
            // A close over unsaved text is a close too. One that lost what it should have kept is a fault in the record.
            bool over = code is SessionLifecycle.UnsavedExit or SessionLifecycle.LostExit, closed = code is 0 or SessionLifecycle.UnsavedExit;
            Tell(!closed ? CopyFate.Failed : leaving ? CopyFate.Cancelled : CopyFate.Completed, unchecked((uint)code));
            Ends(closed || over ? CopyAt.Closed : CopyAt.Lost, over ? UnsavedWords : closed ? null : LostWords);
        }
    }

    private void Tell(CopyFate fate, uint code = 0)
    {
        if (launch != 0) Tells(launch, fate, code);
        launch = 0;
    }

    /// <summary>Brings the copy's window to the front. Why not, or null.</summary>
    public string? Forward() => At == CopyAt.Making ? MakingWords : process?.Forward() == true ? null : NoWindowYet;

    /// <summary>The solve's window goes and asks the copy's to close too. Nobody waits: it stays until its own question is answered.</summary>
    public void Leaves()
    {
        if (!asked && process != null) leaving |= asked = process.AskToClose();
    }

    /// <summary>In a unit, whether the copy that was asked to close still stands. The program's end looks here at each frame, for
    /// <see cref="CloseLimit"/> at most, so that the record gets the copy's own end. Outside a unit it goes once the copy was asked,
    /// which a copy that is only starting has no window for yet.</summary>
    public bool Holds()
    {
        if (launch == 0 && (leaving || process == null)) return false;
        Leaves();
        Look();
        return launch != 0 || !leaving && process != null;
    }

    /// <summary>The program goes: a copy that still stands has an end that nobody here will know.</summary>
    public void Goes()
    {
        Look();
        Tell(CopyFate.Unknown);
        // One that has its place already stays on the disk, and its window opens another time.
        if (At == CopyAt.Making && Kept(making.Folder) is { Length: > 0 } kept) Says(kept.TrimStart('.', ' '));
    }

    // The sentence for a copy that is on the disk although its window did not open, or nothing where none is there.
    private static string Kept(string folder) => File.Exists(Path.Combine(folder, Journal)) ? ". " + KeptWords + SolveFolders.Short(SolveFolders.NameOf(folder)) : "";

    private string? Starts(string folder)
    {
        try
        {
            CopyStart start = prepares(folder);
            (launch, asked, leaving) = (start.Evidence?.Launch ?? 0, false, false);
            process = starts(start);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Tell(CopyFate.Refused);
            return error.Message;
        }
        (At, of, opened) = (CopyAt.Open, SolveOf(folder), folder);
        return null;
    }

    // A solve that a program has open is told by its lock, as in the list of solves (renderer/bridge/host/src/solves.rs, held): the
    // system then refuses the reading. Nothing is locked here.
    private static bool InUse(string folder)
    {
        try
        {
            using var file = new FileStream(Path.Combine(folder, "lock"), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, 1);
            file.ReadByte();
        }
        catch (IOException error) { return (error.HResult & 0xFFFF) == LockViolation; }
        catch (UnauthorizedAccessException) { }
        return false;
    }

    /// <summary>The folder of the solve that the copy in this folder was made of.</summary>
    internal static string SolveOf(string copy) => copy.LastIndexOf(FolderTail, StringComparison.Ordinal) is > 0 and int end ? copy.Substring(0, end) : copy;

    // The words of a copy beside another solve than its own say whose it is.
    private string Whose(string words, OpenSolve open) => open.Folder is not { } here || Path.GetFullPath(of) == Path.GetFullPath(Path.TrimEndingDirectorySeparator(here)) ? words
        : words.Replace("The practice copy", "The practice copy of " + SolveFolders.Short(SolveFolders.NameOf(of)), StringComparison.Ordinal);

    private void Ends(CopyAt at, string? words)
    {
        (process, At) = (null, at);
        if (words != null) Says(words);
    }

    /// <summary>The words of the button under Local, or null for none, as in a copy, which the band above the views names.
    /// <paramref name="own"/>: this is the copy's window.</summary>
    public string? Line(OpenSolve open, bool own) =>
        own || open.Practice || open.Copy ? null : At == CopyAt.Making ? Whose(MakingWords, open) : At == CopyAt.Open ? Whose(OpenWords, open) : open.IsOpen ? TryWords : null;

    /// <summary>What came along into the copy that stands open beside its own solve, for the line under Local and for the list, or null: nothing
    /// is open, it is another solve's, or the host did not say it.</summary>
    public CameAlong? Along(OpenSolve solve, bool own) => Line(solve, own) == OpenWords && along.Folder == opened ? along.Things : null;

    /// <summary>The words of the way back to the solve's last copy, beside the line that makes a new one, or null where none is there.
    /// The disk is asked once for each solve, and once more after each copy.</summary>
    public string? Back(OpenSolve open, bool own)
    {
        if (Line(open, own) != TryWords || open.Folder is not { } solve) { last = default; return null; }
        if (last.Of != solve) Newest(solve);
        return last.There ? AgainWords : null;
    }

    /// <summary><see cref="Last"/>, for a press of that way: where the copy is gone meanwhile, the way goes too.</summary>
    public string? Newest(string solve)
    {
        string? copy = Last(solve);
        last = (solve, copy != null);
        return copy;
    }

    /// <summary>The newest copy of the solve in <paramref name="solve"/>, or null: NAME-practice-N beside its folder NAME.</summary>
    public static string? Last(string solve) => Copies(solve).Where(copy => File.Exists(Path.Combine(copy.Folder, Journal))).OrderBy(copy => copy.Number).LastOrDefault().Folder;

    /// <summary>The folder of its next copy.</summary>
    public static string Next(string solve) =>
        Path.TrimEndingDirectorySeparator(solve) + FolderTail + (Copies(solve).Select(copy => copy.Number).DefaultIfEmpty().Max() + 1).ToString(CultureInfo.InvariantCulture);

    private static IEnumerable<(int Number, string Folder)> Copies(string solve)
    {
        string named = Path.TrimEndingDirectorySeparator(solve), head = Path.GetFileName(named) + FolderTail;
        if (Path.GetDirectoryName(named) is not { } beside || !Directory.Exists(beside)) yield break;
        foreach (string found in Directory.EnumerateFileSystemEntries(beside, head + "*"))
            if (int.TryParse(Path.GetFileName(found).AsSpan(head.Length), NumberStyles.None, CultureInfo.InvariantCulture, out int number) && number > 0) yield return (number, found);
    }

    /// <summary>The folder of the copy that the host's answer names, or null.</summary>
    public static string? Made(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        return document.RootElement.TryGetProperty("made", out JsonElement made) ? OpenSolve.Text(made, "folder") : null;
    }

    /// <summary>What the host's answer says of the things of the solve (<see cref="CameAlong"/>), or null where it says nothing.</summary>
    public static CameAlong? Things(string answer)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        return CameAlong.Read(document.RootElement);
    }

    /// <summary>A window's title: a copy's begins with the words, so that they stand where it is cut too.</summary>
    public static string Titled(string title, bool copy)
    {
        string own = title.StartsWith(TitleHead, StringComparison.Ordinal) ? title.Substring(TitleHead.Length) : title;
        return copy ? TitleHead + own : own;
    }

    /// <summary>A new folder for the copy's log in this run's own, or null where this run has none.</summary>
    public static string? Events(string? run)
    {
        int n = 1;
        while (run != null && Directory.Exists(Path.Combine(run, FormattableString.Invariant($"practice-{n}")))) n++;
        return run == null ? null : Directory.CreateDirectory(Path.Combine(run, FormattableString.Invariant($"practice-{n}"))).FullName;
    }

    /// <summary>What the variables of this process, <paramref name="here"/>, are in the copy's.</summary>
    public static IReadOnlyDictionary<string, string?> Variables(IEnumerable<string> here, string folder, string? events, bool safeMode)
    {
        var there = new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase);
        foreach (string name in here.Where(name => name.StartsWith("M600_", StringComparison.OrdinalIgnoreCase) && !Shared.Contains(name))) there[name] = null;
        (there["M600_SESSION_DIR"], there["M600_EVENTS_DIR"], there[OverlaySession.SafeModeVariable], there[Variable]) = (folder, events, safeMode ? "1" : null, "1");
        return there;
    }

    /// <summary>The arguments that launch.py starts the program with. <paramref name="project"/> is null in a program that holds its
    /// project.</summary>
    public static IReadOnlyList<string> Arguments(string? project, string? events, CopyPlace at) =>
        (project == null ? Array.Empty<string>() : new[] { "--path", project }).Concat(new[] { "--rendering-driver", "d3d12", "--render-thread", "safe", "--windowed" })
        .Concat(events == null ? Array.Empty<string>() : new[] { "--log-file", Path.Combine(events, "godot.log") })
        .Concat(new[] { "--resolution", FormattableString.Invariant($"{at.Width}x{at.Height}"), "--position", FormattableString.Invariant($"{at.X},{at.Y}") }).ToArray();

    /// <summary>Where the copy's window stands on <paramref name="screen"/>: right of <paramref name="window"/>, else left of it, else in
    /// the lower right corner, where the solve's title stays free. A title bar of height <paramref name="title"/> stands over it. In a
    /// <paramref name="unit"/> it has the size of every unit's window.</summary>
    public static CopyPlace Beside(CopyPlace window, CopyPlace screen, int title, bool unit = false)
    {
        int width = Math.Min(unit ? UnitSignals.Width : Width, screen.Width), height = Math.Min(unit ? UnitSignals.Height : Height, screen.Height - title), end = screen.X + screen.Width, foot = screen.Y + screen.Height - height;
        int right = window.X + window.Width, left = window.X - width, level = Math.Clamp(window.Y, screen.Y + title, foot);
        return right + width <= end ? new(right, level, width, height) : left >= screen.X ? new(left, level, width, height) : new(end - width, foot, width, height);
    }
}

/// <summary>The copy's process as the system runs it. It is started on a worker, and no call waits for it or for its window.</summary>
internal sealed class CopyProcess : ICopyProcess
{
    private const int SwRestore = 9;
    private readonly Task<Process> made;

    public CopyProcess(CopyStart start) => made = Task.Run(() =>
    {
        var info = new ProcessStartInfo(start.Program) { UseShellExecute = false };
        foreach (string argument in start.Arguments) info.ArgumentList.Add(argument);
        foreach (var (name, value) in start.Variables)
        {
            if (value == null) info.Environment.Remove(name);
            else info.Environment[name] = value;
        }
        // The copy fetches the pipe from this process (evidence.rs, begin). A handle to inherit would go to any other child too that starts
        // at that moment, and the record would not end while that one runs.
        if (start.Evidence is { } evidence) info.Environment[PracticeWindow.EvidenceVariable] = FormattableString.Invariant($"{evidence.Launch} {(ulong)evidence.Pipe.ToInt64()} {System.Environment.ProcessId}");
        return Process.Start(info) ?? throw new InvalidOperationException("the system started no process");
    });

    private Process? Now => made.IsCompletedSuccessfully ? made.Result : null;
    public string? Refused => made.IsFaulted ? made.Exception!.GetBaseException().Message : null;
    public int? Ended => Now is { HasExited: true } ended ? ended.ExitCode : null;

    public bool Forward()
    {
        IntPtr window = Window();
        if (window == IntPtr.Zero) return false;
        // Not on this thread: the other window may not answer.
        Task.Run(() => { if (IsIconic(window)) ShowWindowAsync(window, SwRestore); SetForegroundWindow(window); });
        return true;
    }

    // The system puts the request into the window's queue and returns.
    public bool AskToClose() => Window() != IntPtr.Zero && Now!.CloseMainWindow();

    private IntPtr Window()
    {
        if (!OperatingSystem.IsWindows() || Now is not { HasExited: false } runs) return IntPtr.Zero;
        runs.Refresh();
        try { return runs.MainWindowHandle; }
        // It ended just now.
        catch (InvalidOperationException) { return IntPtr.Zero; }
    }

    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] private static extern bool ShowWindowAsync(IntPtr window, int show);
    [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr window);
}
