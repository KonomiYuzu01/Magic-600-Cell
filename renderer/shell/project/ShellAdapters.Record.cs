using System;
using System.Collections.Generic;
using System.IO;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>K2 gap package 11w: the record of the open solve, in the pane of the layout Finish and in a window beside the puzzle.</summary>
internal interface IRecordAdapter : IShellAdapter
{
    /// <summary>Whether the window stands, and its close, which says whether it stood.</summary>
    bool InView { get; }
    bool Escape();

    /// <summary>The switch of the small marks for a whole solve: the light and the sentence.</summary>
    bool Rewards { set; }

    /// <summary>The record as it was read last, for the words on the steps in the list of the history, and the step whose words are written next.</summary>
    SolveRecord? Told { get; }
    void Choose(long step);

    /// <summary>The words that the host has not got yet, for the question of a close or a change of the solve.</summary>
    IReadOnlyList<(string Name, string Of)> Unsaved { get; }
}

internal static partial class ShellAdapters
{
    public static IRecordAdapter Record { get; } = new RecordAdapter();
}

/// <summary>Brings the receipts, the events and at most one reading a frame to <see cref="RecordModel"/> and
/// <see cref="RecordWindow"/>, and sends what the solver presses or types in the record. No row, key or program writes here.</summary>
internal sealed class RecordAdapter : IRecordAdapter, IRecordHost
{
    private const string Pane = "record";
    private readonly RecordModel _model;
    private AdapterSeat? _seat;
    private RecordWindow? _window;
    private RecordPanel? _panel;
    private RecordView? _view;

    public RecordAdapter() => _model = new RecordModel(this) { Leaves = line => ShellAdapters.History.Leaves(line) };

    public string? Missing => null;
    public bool Rewards { private get; set; } = true;
    public bool InView => _window?.InView == true;
    public IReadOnlyList<(string Name, string Of)> Unsaved => _model.Unsaved;
    public SolveRecord? Told => _model.Shown;
    public void Choose(long step) { if (_model.Shown is { } record) _model.Choose(new RecordPlace(record.Solve, step)); else _chosen = step; }
    // A step that was chosen before the record was read.
    private long? _chosen;
    public Unsent Unsent => ShellAdapters.Unsent;
    /// <summary>The light of a whole solve, for the art round: called once, before the window opens. Its time is solve.light.</summary>
    internal Action? Light { get; set; }

    private static double Now => Time.GetTicksMsec() / 1000.0;
    public bool Escape() => _window?.Close() == true;
    public bool Handles(string command, string? argument) => command is SolveRecord.Row or SolveRecord.Note or SolveRecord.Export;

    public string? Unavailable(string command, string? argument) => command switch
    {
        SolveRecord.Note => RecordText.NoteHere, SolveRecord.Export => RecordText.FileHere,
        _ => _model.Present is null ? SessionRows.NoSession : null,
    };

    /// <summary>session.completion: the window opens once the record of the present state is read, or the line says why not.</summary>
    public void Execute(string command, string? argument, UserEvent? asked) => _window?.Ask();

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero) return;
        var motions = MotionTable.Parse(File.ReadAllText(Path.Combine(ShellChrome.DesignFolder()!, "motion.json")), seat.Frame.Tokens.System);
        double time(string id) => motions.Seconds(id, seat.Frame.Tokens.System, false);
        RecordView view(Action? open) => new(_model, seat.Frame, ShellAdapters.Macros.Macro, Export, open, ShellAdapters.History.GoTo);
        _seat = seat;
        _window = new RecordWindow(time(RecordWindow.StillMotion), time(RecordWindow.LightMotion));
        seat.Frame.SetContent(Pane, _view = view(_window.Ask));
        seat.Frame.Overlays.AddChild(_panel = new RecordPanel(view(null), () => Escape()));
        // Under every overlay of the frame, the palette and the questions among them.
        seat.Frame.Overlays.MoveChild(_panel, 0);
        _panel.Heard += _window.Skip;
        seat.Feed.Received += Take;
        seat.Feed.Closed += _model.Close;
        ShellAdapters.Lifecycle.Events.Begins(events => events.Shown += Happened);
        if (seat.Feed.Last is { } last) Take(last);
    }

    public void Detach()
    {
        if (_seat is { } seat)
        {
            seat.Feed.Received -= Take;
            seat.Feed.Closed -= _model.Close;
        }
        (_seat, _window, _panel, _view) = (null, null, null, null);
        _model.Close();
    }

    private void Take(CommandReceipt receipt)
    {
        if (receipt.Opens) _chosen = null;
        _model.Take(receipt);
        if (_window?.Follow(_model.Present) is { } line) _seat?.Frame.Unsay(said => said == line);
    }

    // An event that the present picture shows. Only the host's moments of a finished puzzle say something here.
    private void Happened(SolveEvent one, bool stands)
    {
        if (_window?.Show(one, stands, _model.Present, ShellAdapters.Lifecycle.Open.Copy, Now) == true) _seat?.Frame.Say(_window.Line!);
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat || _window is not { } window || _panel is not { } panel) return;
        var busy = D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;
        _model.Step(_view?.IsVisibleInTree() == true || window.InView || window.Wants, busy);
        if (_chosen is { } step && _model.Shown is { } read) { _chosen = null; _model.Choose(new RecordPlace(read.Solve, step)); }
        _view?.WaitingFor(seat.ActLine());
        switch (window.Step(Now, busy, _model.Known, _model.Now && _model.Shown!.Whole, Rewards))
        {
            case RecordAct.Light: Light?.Invoke(); break;
            case RecordAct.Refuse: seat.Frame.Say(_model.Refusal, true); break;
        }
        Rect2 frame = seat.Frame.GetGlobalRect(), views = seat.Frame.Global.GetGlobalRect();
        // Half again as wide as a side panel, for the line and the words.
        var width = seat.Frame.Tokens.Px("dock.width") * 1.5f;
        panel.Stand(window.InView, window.Sentence && Rewards, new Rect2(frame.End.X - width, views.Position.Y, width, views.Size.Y));
    }

    // The dialog answers later, and by then another solve may be open.
    private void Export()
    {
        if (_seat is not { } seat || _model.File() is not { } file) return;
        FileDialogs.Ask(seat, SolveRecord.Export, new FileQuestion(FileAsk.Save, "Save the record as a file", file.Name, new FileKind("Record", ".json")), paths =>
        {
            if (!ReferenceEquals(_seat, seat) || seat.Library is not { } library) return;
            var opened = library.OpenFolder(seat.Host, Path.GetDirectoryName(paths[0]) ?? "") == HostLibrary.Ok;
            if (opened && ServiceAnswers.Folder(library.Answer(seat.Host)) is { } folder) _model.Write(file, folder + "/" + Path.GetFileName(paths[0]), FileDialogs.Files.DialogConfirmed);
            else Say(opened ? ServiceAnswers.Unreadable : ServiceAnswers.Plain(library.LastError(seat.Host)), true);
        });
    }

    public void Ask(RecordFile file, string destination) => ShellAdapters.Services.Asks(
        new SolveQuestion(SolveAsks.Row, SolveRecord.Export, QuestionSheet.Replace, new[] { Path.GetFileName(destination) + " is there already." }, new[] { QuestionSheet.ReplaceWord, QuestionSheet.StayWord }),
        () => _model.Write(file, destination, true), () => { });
    public bool IsThere(SentCall sent) => ServiceAnswers.IsThere(sent.Answer) || sent.Receipt is { Outcome: CommandOutcome.Refused, Code: ServiceAnswers.Confirm };
    public SentCall Send(string row, string args, string expect) =>
        _seat is { } seat ? seat.SendOn(row, args, UserEvent.Click("record"), expect) : new SentCall(SentState.NotSent, Why: SessionRows.NoSession);
    public void Say(string words, bool warns) => _seat?.Frame.Say(words, warns);

    public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
    {
        if (_seat is not { Library: { } library } seat) return request.Failed(SessionRows.NoSession);
        var answer = library.SolveRead(seat.Host, request, present);
        return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
    }
}
