using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// What a package's adapter works with (K2 wiring package P1), the same for each one. The shell gives it once, when the
/// frame stands (<see cref="IShellAdapter.Attach"/>). Every call is on Godot's main thread, which is the host handle's.
/// </summary>
/// <param name="Frame">The frame: its panels, panes, views and lines.</param>
/// <param name="Registry">The command rows with their display names.</param>
/// <param name="Feed">What the session's receipts say: the history, the jobs, the picture, and every new receipt
/// (<see cref="SessionFeed.Received"/>).</param>
/// <param name="Library">The host library, or null in a window without the core.</param>
/// <param name="Host">The host's handle, or zero without the core.</param>
/// <param name="Why">The one question whether a row can run now: the reason why not, or null. Keys, the palette and every
/// control ask it.</param>
/// <param name="Run">Runs a row as the palette does: asks <paramref name="Why"/>, says a refusal, runs it. The last argument
/// is the solver's action behind it, or null.</param>
/// <param name="Send">Sends a row to the session's command layer with its arguments as JSON (m6h_invoke) and takes its
/// receipt. The last argument is the solver's action behind it: without one, a row that commits or writes to the workspace
/// is not sent. The answer says whether it was not sent, and why, runs on as a job, or ended; how a command ended is in
/// its receipt alone (<see cref="SessionGate"/>).</param>
/// <param name="Switched">The host now runs another session, or none (engine revision 0): the shell forgets the keys and
/// the state it held for the earlier one and reads the new one's receipts.</param>
internal sealed record AdapterSeat(ChromeFrame Frame, CommandRegistry Registry, SessionFeed Feed, HostLibrary? Library, IntPtr Host,
    Func<string, string?, string?> Why, Action<string, string?, UserEvent?> Run, Func<string, string, UserEvent?, SentCall> Send, Action<ulong> Switched)
{
    /// <summary>Answers the keys on their way and reads the receipts (<see cref="ISessionHost.Prepare"/>): why that failed, or
    /// null. A key may open another session, so a call that is meant for the open one comes directly after it.</summary>
    public Func<string?> Prepare { get; init; } = () => null;

    /// <summary><see cref="Send"/> for a row whose last argument says what the solver saw (<see cref="Expect"/>).</summary>
    public Func<string, string, UserEvent?, string?, SentCall> SendOn { get; init; } = (_, _, _, _) => new SentCall(SentState.NotSent, Why: SessionRows.NoSession);

    /// <summary>Whether a key has no answer yet. A call that writes to the session would wait for it.</summary>
    public Func<bool> Waits { get; init; } = () => false;

    /// <summary>Why the session does nothing now, or null: a long act has it (<see cref="LongAct.Why"/>). It takes nothing for later
    /// either.</summary>
    public Func<string?> Busy { get; init; } = () => null;
    public Func<string?> ActLine { get; init; } = () => null;

    /// <summary>Goes over to the solve that the host has open (Shell.FollowSolve), and whether it is another one: directly after
    /// each host call that ends the keys on their way.</summary>
    public Func<bool> Follow { get; init; } = () => false;

    /// <summary>The views as they are drawn now, and a number that every move of one changes (Shell.Piece.cs).</summary>
    public Func<CorePlaces, (long Seen, IReadOnlyList<D02.ShellGrip.GripPane> Panes, IReadOnlyList<D02.ShellGrip.GripPane> Whole)> Panes { get; init; } = _ => (0, [], []);

    /// <summary>The private record of a unit (<see cref="HostLibrary.Evidence"/>), or null while none is kept.</summary>
    public Action<uint, long, ulong>? Evidence { get; init; }

    /// <summary>For that record too: the solver's press that the window is at, or 0, and an act that a later frame does for an
    /// earlier press, or for none (Shell.Evidence.cs).</summary>
    public Func<long> Pressed { get; init; } = () => 0;
    public Action<long, Action> AsPress { get; init; } = (_, act) => act();
}

/// <summary>
/// The part that every package's adapter shares. Each member has a default, which says "not in this build": a package
/// overrides what it builds, and Shell.cs and ShellChrome.cs need no edit from it.
/// </summary>
internal interface IShellAdapter
{
    /// <summary>Why the package's service is not here, in plain words, or null once it is built. While it is not null
    /// the shell gives the adapter no row.</summary>
    string? Missing => ShellAdapters.NotBuilt;

    /// <summary>Whether the package carries out this row. Asked before the shell's own rows, never in sample mode.</summary>
    bool Handles(string command, string? argument) => false;

    /// <summary>Why a row the package handles cannot run now, in plain words, or null.</summary>
    string? Unavailable(string command, string? argument) => Missing;

    /// <summary>Runs a row the package handles, after <see cref="Unavailable"/> answered null. <paramref name="asked"/> is
    /// the solver's action that raised it, or null for a call that no action of the solver stands behind.</summary>
    void Execute(string command, string? argument, UserEvent? asked) { }

    /// <summary>The frame stands. Not called in a window without the frame (M600_CHROME).</summary>
    void Attach(AdapterSeat seat) { }

    /// <summary>One process step after its 3D frame; <paramref name="adopted"/> is the engine revision the frame drew.</summary>
    void Step(ulong adopted) { }

    /// <summary>The host ends, at the window's close or after a start that failed: no host call after this one, and nothing
    /// of its session is kept. Every teardown calls it, whether or not <see cref="Attach"/> came before.</summary>
    void Detach() { }
}

/// <summary>An adapter that draws a part of a live solve in a place of its own (<see cref="ShellAdapters.Place"/>).</summary>
internal interface IPartAdapter : IShellAdapter
{
    /// <summary>The part's control for this frame, or null while there is nothing to draw. Asked once, before
    /// <see cref="IShellAdapter.Attach"/>, and only of an adapter whose <see cref="IShellAdapter.Missing"/> is null.</summary>
    Control? Part(ChromeFrame frame, CommandRegistry registry) => null;
}

/// <summary>
/// One adapter for each later package of K2's wiring round 1. Each is made in the package's own file, beside its
/// interface: ShellAdapters.Lifecycle.cs (P2), ShellAdapters.Services.cs (P3), ShellAdapters.Research.cs (P8),
/// ShellAdapters.Overlay.cs (C1, C2), ShellAdapters.Views.cs (V1), ShellAdapters.Filters.cs (P5), ShellAdapters.Observation.cs (P7), ShellAdapters.History.cs and ShellAdapters.Macros.cs (P4). The history comes first: a
/// row that names one of its entries is its own. The draft comes before the library: the phase that a press chooses is the
/// host's, and the library follows it.
/// The live solve's parts have theirs in ShellAdapters.Rail.cs, ShellAdapters.Strip.cs and ShellAdapters.Draft.cs.
/// </summary>
internal static partial class ShellAdapters
{
    public const string NotBuilt = RowWords.NotBuilt;

    private static IShellAdapter[]? _all;
    public static IReadOnlyList<IShellAdapter> All => _all ??= new IShellAdapter[] { History, Draft, Macros, Lifecycle, Services, Research, Piece, Overlay, Views, Filters, Observation, Rail, Strip, Practice, Find, Solves, Record, Modules, Crossing, Signs };

    /// <summary>The built package that carries out this row, or null: then the shell's own rows answer for it. Sample mode
    /// keeps its own rows.</summary>
    public static IShellAdapter? Owner(string command, string? argument) =>
        ShellChrome.SampleOn ? null : All.FirstOrDefault(adapter => adapter.Missing == null && adapter.Handles(command, argument));

    /// <summary>Puts up what the parts of a live solve hand over: the rail over the two views, and in the right column the steps of
    /// solving from top to bottom. Where no part hands over a control, the frame is as if it had no such place: no pane, no
    /// gap. Never in sample mode, whose own parts stand there.</summary>
    public static void Place(ChromeFrame frame, CommandRegistry registry)
    {
        Control? part(IPartAdapter of) => of.Missing == null ? of.Part(frame, registry) : null;
        if (part(Rail) is { } rail) frame.SetPairHead(rail);
        Control[] parts = new[] { part(Strip), part(Draft) }.OfType<Control>().ToArray();
        if (parts.Length == 0) return;
        var column = new VBoxContainer { Name = "SolvingSteps" };
        foreach (Control step in parts) column.AddChild(step);
        frame.AddPane(SolvingSteps.Pane, "Steps", column);
        var steps = new SolvingSteps(frame.Model);
        frame.Model.Changed += steps.Follow;
        // A layout as the program ships it knows no steps, so each one gets them when it is shown or reset. One that the solver
        // edited gets them beside what they have, once.
        void show() { if (steps.Stand(frame.Workspace, frame.WorkspaceModified, frame.OwnHolds(OrbitMap.Pane))) frame.Furnished(SolvingSteps.Pane); }
        frame.Furnish = closed => { if (steps.Takes(frame.Workspace, closed, frame.OwnHolds(OrbitMap.Pane))) frame.Furnished(SolvingSteps.Pane); };
        if (frame.Previews is { } previews) previews.Stands = layout => steps.Comes(layout ??= frame.Workspace, frame.OwnHolds(OrbitMap.Pane, layout)) ? SolvingSteps.Pane : null;
        if (frame.Keeps is { } keeps) keeps.Left += steps.Forget;
        frame.WorkspaceSelected += _ => show();
        // After every handler of the rebuild, which stands on the frame as it is.
        frame.Rebuilt += () => { show(); if (steps.Owed) Callable.From(() => steps.Give(frame.Workspace)).CallDeferred(); };
    }

    /// <summary>Calls every adapter; one that throws is reported and never stops the shell's own work.</summary>
    public static void Each(Action<IShellAdapter> call)
    {
        foreach (var adapter in All)
        {
            try
            {
                call(adapter);
            }
            catch (Exception error)
            {
                GD.PushError($"a package's adapter failed: {error.Message}");
            }
        }
    }
}
