using System.Collections.Generic;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// K2: the acts of the solver's that take long (<see cref="LongAct"/>). The host does them on its key worker, as it does a
/// posted key, so the window has them among its posted keys until they are answered, and the receipt says what came of
/// them. The frame goes on meanwhile.
/// </summary>
public partial class Shell
{
    // The long act that runs, as the host said in this frame, the line that the window has for it, and the window's close,
    // which waits for it.
    private LongAct? _act;
    private string? _actLine;
    private readonly LongAct.Close _closesThen = new();
    // Whether the row of the last call runs on, and whether that call was refused because of an act that runs.
    private bool _runs, _kept;

    bool ISessionHost.Runs => _runs;

    bool ISessionHost.Busy => _kept;

    /// <summary>Why the session does nothing now, or null: a long act has it.</summary>
    internal string? Busy => _act?.Why;

    /// <summary>The same of a row, whichever it is: null for the few that need nothing of the session (<see cref="LongAct.Goes"/>).
    /// </summary>
    internal string? Held(string row) =>
        Busy is { } why && !LongAct.Goes(row, _chrome?.Registry.Commands.GetValueOrDefault(row)?.Kind) ? why : null;

    // A row that runs on is answered as a posted key is. It has no sweep, so no key waits for one.
    private void Runs(string row, ulong ticket) => _posted[ticket] = new PostedKey(row, _received, true, EventLog.Now(), EventLog.Now(), Row: true);

    // Once a frame, after the answers.
    private void FollowAct(HostLibrary library)
    {
        var act = _posted.Count > 0 && library.ActState(_host) == HostLibrary.Ok ? LongAct.Read(library.Answer(_host)) : null;
        if (act is null && _act is null)
        {
            return;
        }
        _act = act;
        // Its line stands above the views until the act ends. A refusal that comes meanwhile has the place for its time.
        var (old, line) = (_actLine, act?.Line);
        _actLine = line;
        if (_chrome?.Frame is { } frame && (line != old || frame.Message is null)
            && (frame.Unsay(said => said == old) || old is null || frame.Message is null) && line is not null)
        {
            frame.Say(line);
        }
        if (_closesThen.Goes(act))
        {
            Callable.From(BeginClose).CallDeferred();
        }
    }

    // The close of the window waits for a long act, which is whole then: the solver may have to be asked about texts that the
    // session has.
    private bool ClosesThen()
    {
        if (_hostLibrary is { } library)
        {
            FollowAct(library);
        }
        if (!_closesThen.Asked(_act))
        {
            return false;
        }
        _chrome?.Frame.Say(_act!.Closes);
        return true;
    }

    // What a call says that the host refused: of a long act the words alone, without the host's code.
    private static string Told(string why) => why.StartsWith(ServiceAnswers.Busy, System.StringComparison.Ordinal) ? ServiceAnswers.Plain(why) : why;

    // A key or a row that the host did not take. What a long act keeps away is said to the solver, and so is a row's own reason,
    // and why an undo does not come: over the start of the solve it would leave the solve, which the key alone cannot agree to.
    private void Refused(string of, string why, bool echo, bool row = false)
    {
        // Over the start of the solve the key cannot agree, and the solver can (W12.4, P3.9).
        if (!echo && ShellAdapters.Lifecycle.Leaves(why)) return;
        if (row || why != Told(why))
        {
            if (!echo) _chrome?.Frame.Say(ServiceAnswers.Plain(why), true);
            return;
        }
        GD.PushWarning($"{of}: {why}");
    }
}
