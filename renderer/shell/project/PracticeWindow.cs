using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Magic600.Chrome;
using Microsoft.Win32.SafeHandles;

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
    /// <summary>The folder that the job made, or why it made none. Both null while it is at work.</summary>
    (string? Folder, string? Why) Take(ulong job);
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
    /// <summary>Asks its window to close as its own close button does: it asks about its unsaved texts first.</summary>
    void AskToClose();
}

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
    public const string TryWords = "Try it on a practice copy", LeaveWords = "Leave the practice copy", MakingWords = "The practice copy is being made",
        OpenWords = "The practice copy is open: show its window", CopyWords = "This is a practice copy.", OwnWords = CopyWords + " Close this window to return to your solve.",
        NoWindowYet = "the practice copy's window is just opening or closing", Gone = "that practice copy is not there any more", Unlike = "the host made another folder than the one it was asked for",
        LostWords = "The practice copy ended by itself. Your solve is as it was, and the copy can be opened again.", NotOpened = "The practice copy did not open: ";
    private const string TitleHead = "Practice copy - ", FolderTail = "-practice-", Journal = "journal";
    private const int Width = 1000, Height = 700, Every = 10;

    // What makes the copy's window the same program with the same settings (launch.py). Every other M600_ variable is this window's own.
    private static readonly HashSet<string> Shared = new(StringComparer.OrdinalIgnoreCase)
    {
        "M600_CORE_DLL", "M600_HOST_DLL", "M600_EDITOR_DLL", "M600_RUNTIME", "M600_ASSETS", "M600_TWIST_MENU", "M600_BUILD_IDENTITY", "M600_RUN_ID", "M600_CHROME", UnitSignals.Variable, OverlaySession.FolderVariable,
    };

    private readonly Func<string, CopyStart> prepares;
    private readonly Func<CopyStart, ICopyProcess> starts;
    private ICopyProcess? process;
    private (ulong Job, string Folder) making;
    private int steps;
    private bool asked;

    private static readonly StrongBox<(ulong Launch, IntPtr Pipe, uint Sequence)> evidence = new();

    static PracticeWindow()
    {
        Own = System.Environment.GetEnvironmentVariable(Variable) == "1";
        if (Own || !OperatingSystem.IsWindows()) return;
        uint need = GetEnvironmentVariableW(EvidenceVariable, null, 0);
        if (need == 0) return;
        char[] buffer = new char[need];
        uint got = GetEnvironmentVariableW(EvidenceVariable, buffer, need);
        if (got > 0 && got < need)
        {
            var (launch, pipe) = CaptureEvidence(new string(buffer, 0, (int)got));
            evidence.Value = (launch, pipe, 0);
        }
    }

    /// <param name="prepares">What a copy in this folder is started with.</param>
    /// <param name="starts">Starts it.</param>
    public PracticeWindow(Func<string, CopyStart> prepares, Func<CopyStart, ICopyProcess> starts) => (this.prepares, this.starts) = (prepares, starts);

    /// <summary>Whether this process is a practice copy's window.</summary>
    public static bool Own { get; }

    /// <summary>Launch ID of practice copy <paramref name="copy"/> started by launch <paramref name="parent"/>.</summary>
    public static ulong CopyLaunch(ulong parent, uint copy) => (parent << 32) | copy;

    /// <summary>Duplicates the inherited evidence pipe handle as non-inheritable before the host consumes it.</summary>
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

    /// <summary>Next copy launch ID and non-inheritable pipe handle, or null when no private record is active.</summary>
    internal static CopyEvidence? NextEvidence()
    {
        lock (evidence)
        {
            var (launch, pipe, seq) = evidence.Value;
            if (pipe == IntPtr.Zero || launch == 0) return null;
            evidence.Value = (launch, pipe, ++seq);
            return new CopyEvidence(CopyLaunch(launch, seq), pipe);
        }
    }

    /// <summary>Closes the parent's non-inheritable copy of the evidence pipe handle.</summary>
    internal static void CloseEvidence()
    {
        IntPtr pipe;
        lock (evidence)
        {
            pipe = evidence.Value.Pipe;
            evidence.Value = (evidence.Value.Launch, IntPtr.Zero, evidence.Value.Sequence);
        }
        if (pipe != IntPtr.Zero && OperatingSystem.IsWindows()) CloseHandle(pipe);
    }

    private const uint DuplicateSameAccess = 2;
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern uint GetEnvironmentVariableW(string name, char[]? buffer, uint size);
    [DllImport("kernel32.dll")] private static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool DuplicateHandle(IntPtr srcProcess, IntPtr srcHandle, IntPtr dstProcess, out IntPtr dstHandle, uint access, [MarshalAs(UnmanagedType.Bool)] bool inherit, uint options);
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool CloseHandle(IntPtr handle);
    /// <summary>The host that this window holds, or null.</summary>
    public ICopyHost? Host { get; set; }
    public CopyAt At { get; private set; }
    /// <summary>Whether a copy is being made or its process runs: no second one starts beside it.</summary>
    public bool Stands => At is CopyAt.Making or CopyAt.Open;
    /// <summary>What the solver must be told of the copy.</summary>
    public Action<string> Says { get; set; } = _ => { };

    /// <summary>Opens the copy in <paramref name="folder"/> in a window of its own. With <paramref name="request"/> the host makes it
    /// first. Why not, or null.</summary>
    public string? Begin(string folder, string? request)
    {
        if (Stands) return At == CopyAt.Making ? MakingWords : OpenWords;
        if (request == null) return File.Exists(Path.Combine(folder, Journal)) ? Starts(folder) : Gone;
        if (Host is not { } host) return SessionRows.NoSession;
        var (job, why) = host.Begin(request);
        if (why == null) (making, steps, At) = ((job, folder), 0, CopyAt.Making);
        return why;
    }

    /// <summary>One step of the window: whether the copy is made, and whether its process runs. It looks and never waits.</summary>
    public void Step()
    {
        asked = false;
        if (!Stands || ++steps % Every != 0) return;
        if (At == CopyAt.Making)
        {
            var (folder, why) = Host?.Take(making.Job) ?? (null, SessionRows.NoSession);
            // Only the folder that was asked for is opened, which is never the solve's.
            if (folder != null) why = Path.GetFullPath(folder) == Path.GetFullPath(making.Folder) ? Starts(making.Folder) : Unlike;
            if (why != null) Ends(CopyAt.Refused, NotOpened + SessionLifecycle.Plain(why));
        }
        else if (process?.Refused is { } refused) Ends(CopyAt.Refused, NotOpened + refused);
        else if (process?.Ended is { } code) Ends(code == 0 ? CopyAt.Closed : CopyAt.Lost, code == 0 ? null : LostWords);
    }

    /// <summary>Brings the copy's window to the front. Why not, or null.</summary>
    public string? Forward() => At == CopyAt.Making ? MakingWords : process?.Forward() == true ? null : NoWindowYet;

    /// <summary>The solve's window goes and asks the copy's to close too. Nobody waits: it stays until its own question is answered.</summary>
    public void Leaves()
    {
        if (!asked) process?.AskToClose();
        asked = true;
    }

    private string? Starts(string folder)
    {
        try { process = starts(prepares(folder)); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return error.Message; }
        At = CopyAt.Open;
        return null;
    }

    private void Ends(CopyAt at, string? words)
    {
        (process, At) = (null, at);
        if (words != null) Says(words);
    }

    /// <summary>What stands under Local, and whether a press of it runs the row, or null for no line. <paramref name="own"/>: this
    /// is the copy's window.</summary>
    public (string Words, bool Runs)? Line(OpenSolve open, bool own) =>
        own ? (OwnWords, false) : open.Practice ? (LeaveWords, true) : At == CopyAt.Making ? (MakingWords, true) : At == CopyAt.Open ? (OpenWords, true)
        : open.Copy ? (CopyWords, false) : open.IsOpen ? (TryWords, true) : null;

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
    private readonly Task<(Process Process, SafeProcessHandle? Handle)> made;

    public CopyProcess(CopyStart start) => made = Task.Run<(Process, SafeProcessHandle?)>(() =>
    {
        if (start.Evidence is { } evidence && OperatingSystem.IsWindows()) return StartWithEvidence(start, evidence);
        var info = new ProcessStartInfo(start.Program) { UseShellExecute = false };
        foreach (string argument in start.Arguments) info.ArgumentList.Add(argument);
        foreach (var (name, value) in start.Variables)
        {
            if (value == null) info.Environment.Remove(name);
            else info.Environment[name] = value;
        }
        return (Process.Start(info) ?? throw new InvalidOperationException("the system started no process"), null);
    });

    private static (Process, SafeProcessHandle) StartWithEvidence(CopyStart start, CopyEvidence evidence)
    {
        IntPtr self = GetCurrentProcess();
        if (!DuplicateHandle(self, evidence.Pipe, self, out IntPtr childHandle, 0, true, DuplicateSameAccess))
            throw new Win32Exception(Marshal.GetLastWin32Error(), "the evidence pipe could not be handed over");
        IntPtr attrList = IntPtr.Zero, handleBuf = IntPtr.Zero, envBlock = IntPtr.Zero;
        bool attrInit = false;
        try
        {
            handleBuf = Marshal.AllocHGlobal(IntPtr.Size);
            Marshal.WriteIntPtr(handleBuf, childHandle);
            IntPtr size = IntPtr.Zero;
            InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
            attrList = Marshal.AllocHGlobal(size);
            if (!InitializeProcThreadAttributeList(attrList, 1, 0, ref size)) throw new Win32Exception(Marshal.GetLastWin32Error());
            attrInit = true;
            if (!UpdateProcThreadAttribute(attrList, 0, (IntPtr)0x00020002, handleBuf, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            var env = new SortedDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            foreach (DictionaryEntry entry in System.Environment.GetEnvironmentVariables())
                if (entry.Key is string k && entry.Value is string v) env[k] = v;
            foreach (var (name, value) in start.Variables)
            {
                if (value == null) env.Remove(name);
                else env[name] = value;
            }
            env[PracticeWindow.EvidenceVariable] = FormattableString.Invariant($"{evidence.Launch} {(ulong)childHandle.ToInt64()}");
            var block = new StringBuilder();
            foreach (var (k, v) in env) block.Append(k).Append('=').Append(v).Append('\0');
            block.Append('\0');
            char[] chars = block.ToString().ToCharArray();
            envBlock = Marshal.AllocHGlobal(chars.Length * 2);
            Marshal.Copy(chars, 0, envBlock, chars.Length);
            var cmd = new StringBuilder(Quote(start.Program));
            foreach (string arg in start.Arguments) cmd.Append(' ').Append(Quote(arg));
            var si = new StartupInfoEx { StartupInfo = new StartupInfo { Cb = Marshal.SizeOf<StartupInfoEx>() }, AttributeList = attrList };
            if (!CreateProcessW(null, cmd, IntPtr.Zero, IntPtr.Zero, true, 0x00080404u, envBlock, null, ref si, out ProcessInformation pi))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            try
            {
                Process proc = Process.GetProcessById((int)pi.ProcessId);
                var handle = new SafeProcessHandle(pi.Process, ownsHandle: true);
                pi.Process = IntPtr.Zero;
                ResumeThread(pi.Thread);
                return (proc, handle);
            }
            finally
            {
                CloseHandle(pi.Thread);
                if (pi.Process != IntPtr.Zero) CloseHandle(pi.Process);
            }
        }
        finally
        {
            if (attrInit) DeleteProcThreadAttributeList(attrList);
            if (attrList != IntPtr.Zero) Marshal.FreeHGlobal(attrList);
            if (handleBuf != IntPtr.Zero) Marshal.FreeHGlobal(handleBuf);
            if (envBlock != IntPtr.Zero) Marshal.FreeHGlobal(envBlock);
            CloseHandle(childHandle);
        }
    }

    private static string Quote(string arg)
    {
        if (arg.Length > 0 && !arg.Any(c => c is ' ' or '\t' or '"')) return arg;
        var sb = new StringBuilder("\"");
        int slashes = 0;
        foreach (char c in arg)
        {
            if (c == '\\') slashes++;
            else if (c == '"') { sb.Append('\\', slashes * 2 + 1).Append('"'); slashes = 0; }
            else { sb.Append('\\', slashes).Append(c); slashes = 0; }
        }
        return sb.Append('\\', slashes * 2).Append('"').ToString();
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct StartupInfo { public int Cb; public IntPtr Reserved, Desktop, Title; public int X, Y, XSize, YSize, XCountChars, YCountChars, FillAttribute, Flags; public short ShowWindow, Reserved2; public IntPtr Reserved3, StdInput, StdOutput, StdError; }
    [StructLayout(LayoutKind.Sequential)]
    private struct StartupInfoEx { public StartupInfo StartupInfo; public IntPtr AttributeList; }
    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessInformation { public IntPtr Process, Thread; public uint ProcessId, ThreadId; }

    private const uint DuplicateSameAccess = 2;
    [DllImport("kernel32.dll")] private static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool DuplicateHandle(IntPtr srcProcess, IntPtr srcHandle, IntPtr dstProcess, out IntPtr dstHandle, uint access, [MarshalAs(UnmanagedType.Bool)] bool inherit, uint options);
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags, IntPtr attribute, IntPtr value, IntPtr size, IntPtr previous, IntPtr returnSize);
    [DllImport("kernel32.dll")] private static extern void DeleteProcThreadAttributeList(IntPtr list);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool CreateProcessW(string? app, StringBuilder cmd, IntPtr procAttr, IntPtr threadAttr, [MarshalAs(UnmanagedType.Bool)] bool inherit, uint flags, IntPtr env, string? cwd, ref StartupInfoEx si, out ProcessInformation pi);
    [DllImport("kernel32.dll", SetLastError = true)] private static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool GetExitCodeProcess(IntPtr process, out uint exitCode);

    private (Process Process, SafeProcessHandle? Handle)? Ready => made.IsCompletedSuccessfully ? made.Result : null;
    private Process? Now => Ready?.Process;
    public string? Refused => made.IsFaulted ? made.Exception!.GetBaseException().Message : null;
    public int? Ended
    {
        get
        {
            if (Ready is not { } ready) return null;
            if (ready.Handle is { IsInvalid: false, IsClosed: false } h)
                return GetExitCodeProcess(h.DangerousGetHandle(), out uint code) && code != 259u ? unchecked((int)code) : null;
            return ready.Process.HasExited ? ready.Process.ExitCode : null;
        }
    }

    public bool Forward()
    {
        IntPtr window = Window();
        if (window == IntPtr.Zero) return false;
        // Not on this thread: the other window may not answer.
        Task.Run(() => { if (IsIconic(window)) ShowWindowAsync(window, SwRestore); SetForegroundWindow(window); });
        return true;
    }

    // The system puts the request into the window's queue and returns.
    public void AskToClose() { if (Window() != IntPtr.Zero) Now!.CloseMainWindow(); }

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
