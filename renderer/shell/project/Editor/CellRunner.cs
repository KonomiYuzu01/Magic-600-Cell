using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>What a cell's run needs of the editor and the host: what the editor's own Activate and run do, step by step.</summary>
internal interface ICellBench
{
    /// <summary>Why nothing runs now, or null.</summary>
    string? Held { get; }

    /// <summary>Where the solve stands, or null without one.</summary>
    SolveNow? Solve { get; }

    /// <summary>The text with the author class that the host has for it, and what its imports use. The host was told of it as of an opened one.</summary>
    TextAsk? Ask(CellRun run);

    /// <summary>Checks and activates a text in the editor's library, beside the window. <see cref="Found"/> gives what came of it: in Checked the
    /// program for the host, in Completion what the check said of it.</summary>
    void Check(TextAsk ask);
    IEnumerable<TextFound> Found();

    /// <summary>Gives the host the program and its rows. It runs nothing. Why not, or null.</summary>
    string? Give(string program, string module, IReadOnlyList<string> entries, TextAsk of);

    SentCall Invoke(string row);
    void Stop(ulong job);
    /// <summary>A script waits for the solver's click no more.</summary>
    void Leave();
    /// <summary>Gives a run that stands at its limit one more share of it. Why not, or null.</summary>
    string? Share(ulong job, ulong share);

    /// <summary>The command at the caret, where the cell is in hand, or null.</summary>
    string? At(string cell);
}

/// <summary>
/// K2 P7: runs a cell as a script runs (ADR-D01.58, ADR-D03.38): the text is checked, its program is given to the host with its rows, and the
/// command's own row is sent. One at a time in the whole window. It commits nothing and chooses nothing: of several commands the one at the caret runs,
/// else the one that ran last, and otherwise the solver is asked. What became of a run is read from the host's answer about its newest one.
/// </summary>
internal sealed class CellRunner(ICellBench bench) : ICellHost
{
    public const string Other = "another cell is running", Moved = "the solve moved on before it began; run it again", More = "One more share", Kept = "the run was stopped";
    /// <summary>A longer result is cut in the notebook; its digest is of the whole.</summary>
    public const int Longest = 20_000;

    private enum Stage { Checks, Runs, Asks }
    private sealed record Now(CellRun Run, TextAsk Ask, Stage At, string Row = "", ulong Job = 0, string Words = "checking the text", (ulong Job, ulong Share)? Limit = null, bool Given = false);

    private Now? _now;
    // The command that ran last in each cell, and which cell each row was last given for, with the text of it.
    private readonly Dictionary<string, string> _last = new(StringComparer.Ordinal);
    private readonly Dictionary<string, (string Cell, string Digest)> _rows = new(StringComparer.Ordinal);
    private ulong _seen;

    /// <summary>A run ended.</summary>
    public event Action<CellEnd>? Ended;
    /// <summary>What is said of the run changed.</summary>
    public event Action? Changed;
    /// <summary>What the check says of a text with this digest: whether the command that would run only reads.</summary>
    public event Action<string, CellDoes>? Knows;
    /// <summary>Somebody else started the row of this cell, at this text of it: the cell's run, or null where it is none of it any more.</summary>
    public Func<string, string, CellRun?>? Takes { get; set; }

    public string? Cell => _now?.Run.Cell;
    public CellAsks? Asks(string cell) => _now is { } now && now.Run.Cell == cell ? new CellAsks(now.Words, now.Limit != null && !now.Given ? More : null) : null;

    public string? Start(CellRun run)
    {
        if (_now != null) return Other;
        if (bench.Held is { } held) return held;
        if (bench.Ask(run) is not { } ask) return SessionRows.NoSession;
        // Another author's cell has no consent of its own.
        if (ask.Author is not ("own" or "forked_built_in")) return NotebookDesk.Foreign;
        (_now, _looks) = (new Now(run, ask, Stage.Checks), null);
        bench.Check(ask with { Candidate = true });
        return null;
    }

    public void Stop(CellRun run)
    {
        if (_now is not { } now || now.Run.Id != run.Id) return;
        if (now.At == Stage.Runs && now.Job != 0) { bench.Stop(now.Job); return; }
        if (now.At == Stage.Asks) bench.Leave();
        End(null, Kept);
    }

    /// <summary>The solver gives the run that stands at its limit one more share.</summary>
    public string? Share(string cell)
    {
        if (_now is not { Limit: { } limit, Given: false } now || now.Run.Cell != cell) return null;
        if (bench.Share(limit.Job, limit.Share) is { } why) return why;
        _now = now with { Given = true, Words = "running" };
        Changed?.Invoke();
        return null;
    }

    // A text whose check is asked for to know whether it only reads. It is given to nobody and runs nothing.
    private (string Digest, string Cell)? _looks;
    /// <summary>Asks the checker whether a cell's text only reads. What it says comes by <see cref="Knows"/>.</summary>
    public void Look(PageCell cell)
    {
        if (_now != null || _looks?.Digest == cell.Digest || bench.Solve is not { } solve) return;
        if (bench.Ask(new CellRun("", cell.Id, cell.Module, cell.Text, cell.Digest, solve, true)) is not { } ask || ask.Author is not ("own" or "forked_built_in")) { Knows?.Invoke(cell.Digest, CellDoes.Unknown); return; }
        _looks = (cell.Digest, cell.Id);
        bench.Check(ask with { Candidate = true });
    }

    /// <summary>One step: what the checker found.</summary>
    public void Step()
    {
        foreach (var found in bench.Found().ToArray())
        {
            var reads = found.Completion is { } said ? Names(said, "reads") : Array.Empty<string>();
            if (_looks is { } looks && looks.Digest == found.Of.Digest)
            {
                _looks = null;
                Knows?.Invoke(found.Of.Digest, found.Completion is { } check && Pick(Names(check, "entries"), looks.Cell) is { } entry && reads.Contains(entry) ? CellDoes.Reads : CellDoes.More);
            }
            if (_now is not { At: Stage.Checks } now || found.Of.Digest != now.Ask.Digest) continue;
            if (found.Failed is { } failed) { End(null, $"the text was not checked: {failed}"); continue; }
            if (found.Checked is not { } program || found.Completion is not { } check2) { End(null, Refused(found)); continue; }
            Go(now, program, Names(check2, "entries"), reads);
        }
    }

    // Why a text made no program: its first mistake with its place, or what the library refused.
    private static string Refused(TextFound found)
    {
        if (found.Diagnosis.Length > 0)
        {
            using var read = JsonDocument.Parse(found.Diagnosis);
            foreach (var one in read.RootElement.GetProperty("diagnostics").EnumerateArray())
            {
                var at = one.GetProperty("at");
                return EditorWords.Mistake(at.ValueKind == JsonValueKind.Object ? at.GetProperty("line").GetInt32() : 0, at.ValueKind == JsonValueKind.Object ? at.GetProperty("column").GetInt32() : 0, ServiceAnswers.Plain(one.GetProperty("summary").GetString()));
            }
        }
        return found.Refused ?? "it exports no command and no function to run";
    }

    private static string[] Names(string json, string member)
    {
        using var read = JsonDocument.Parse(json);
        return read.RootElement.TryGetProperty(member, out var names) ? names.EnumerateArray().Select(name => name.GetString()!).ToArray() : Array.Empty<string>();
    }

    private string? Pick(IReadOnlyList<string> entries, string? cell)
    {
        if (cell != null && bench.At(cell) is { } at && entries.Contains(at)) return at;
        if (entries.Count == 1) return entries[0];
        return cell != null && _last.GetValueOrDefault(cell) is { } last && entries.Contains(last) ? last : null;
    }

    private void Go(Now now, string program, string[] entries, string[] reads)
    {
        using var given = JsonDocument.Parse(program);
        var module = given.RootElement.GetProperty("module").GetString()!;
        if (Pick(entries, now.Run.Cell) is not { } entry) { End(null, $"put the caret in the command to run: {string.Join(", ", entries)}"); return; }
        Knows?.Invoke(now.Run.Digest, reads.Contains(entry) ? CellDoes.Reads : CellDoes.More);
        if (now.Run.ByItself && !reads.Contains(entry)) { End(null, "it does more than read, so only your own press runs it"); return; }
        if (bench.Held is { } held) { End(null, held); return; }
        if (bench.Solve != now.Run.At) { End(null, Moved); return; }
        if (bench.Give(program, module, entries, now.Ask) is { } why) { End(null, why); return; }
        var row = $"tool.{module}.{entry}";
        _last[now.Run.Cell] = entry;
        foreach (var name in entries) _rows[$"tool.{module}.{name}"] = (now.Run.Cell, now.Run.Digest);
        _now = now = now with { At = Stage.Runs, Row = row, Words = "running" };
        var call = bench.Invoke(row);
        // The call may have brought its end with it.
        if (!ReferenceEquals(_now, now)) return;
        if (call.Job is { } job) _now = now with { Job = job };
        else { End(null, call.State == SentState.NotSent ? call.Why ?? SessionFeed.OutcomeUnknown : call.Receipt?.Message ?? SessionFeed.OutcomeUnknown); return; }
        Changed?.Invoke();
    }

    /// <summary>The host's answer about its newest run (m6h_program_result). Whether the run is a cell's, whose words stand under it.</summary>
    public bool See(JsonElement run, JsonElement result)
    {
        if (run.ValueKind != JsonValueKind.Object) return false;
        var (job, row, status) = (run.GetProperty("job").GetUInt64(), run.GetProperty("row").GetString()!, run.GetProperty("status").GetString()!);
        bool other = job != _seen;
        _seen = job;
        if (_now == null)
        {
            if (!other || !_rows.TryGetValue(row, out var of) || Takes?.Invoke(of.Cell, of.Digest) is not { } taken) return false;
            _now = new Now(taken, new TextAsk(taken.Text, taken.Digest, null, "[]"), Stage.Runs, row, job, "running");
        }
        if (_now is not { At: not Stage.Checks } now || now.Row != row || now.Job != job && now.At != Stage.Asks) return false;
        if (now.Job != job) now = now with { Job = job, Limit = null, Given = false };
        switch (status)
        {
            case "running":
                var stands = run.GetProperty("stands");
                (ulong, ulong)? limit = stands.ValueKind == JsonValueKind.Object ? (job, stands.GetProperty("share").GetUInt64()) : null;
                _now = now with { At = Stage.Runs, Limit = limit, Given = now.Given && limit == now.Limit, Words = limit != null && !(now.Given && limit == now.Limit) ? $"it stands still at its limit: {stands.GetProperty("detail").GetString()}" : "running" };
                Changed?.Invoke();
                return true;
            case "asks":
                _now = now with { At = Stage.Asks, Words = "waits for its values: set them above, or click in the puzzle" };
                Changed?.Invoke();
                return true;
            case "completed":
                _now = now;
                var (text, why) = CellWords.Of(run, result);
                if (text == null) { End(null, why); return true; }
                var source = result.GetProperty("document").GetString();
                End(text.Length <= Longest ? text : text[..Longest] + "\u2026", null, source ?? now.Run.Digest, text.Length <= Longest ? null : ServiceAnswers.Hash(text));
                return true;
            default:
                _now = now;
                End(null, CellWords.Of(run, result).Why);
                return true;
        }
    }

    private void End(string? text, string? why, string? source = null, string? value = null)
    {
        if (_now is not { } now) return;
        _now = null;
        Ended?.Invoke(new CellEnd(now.Run.Id, source ?? now.Run.Digest, now.Run.At.Step, now.Run.At.State, text, why, value));
        Changed?.Invoke();
    }

    /// <summary>Another solve is open: no run of the earlier one ends here any more, and its rows are no cell's.</summary>
    public void Forget()
    {
        _rows.Clear();
        _looks = null;
        if (_now != null) End(null, SessionRows.OtherSession);
    }
}

/// <summary>What a run left, as it stands under its cell.</summary>
internal static class CellWords
{
    /// <summary>The result as the solver reads it, or null and why there is none.</summary>
    public static (string? Text, string? Why) Of(JsonElement run, JsonElement result)
    {
        string status = run.GetProperty("status").GetString()!;
        var ended = status == "completed" ? result : run;
        if (ended.ValueKind != JsonValueKind.Object) return (null, EditorWords.Ended(status, null));
        if (ended.GetProperty("code").GetString() != null) return (null, EditorWords.Ended(status, ended.GetProperty("detail").GetString()));
        if (status != "completed") return (null, EditorWords.Ended(status, null));
        if (result.GetProperty("customisation").ValueKind == JsonValueKind.Object) return ("It asks for changes of the program. They wait for you in the window.", null);
        if (result.GetProperty("filter").ValueKind == JsonValueKind.Object) return ("It asks for a filter.", null);
        if (run.GetProperty("view").GetString() == "drawn") return ("It drew its view: Script panel 1 shows it.", null);
        var word = result.GetProperty("word");
        if (word.ValueKind == JsonValueKind.Array)
        {
            string turns = string.Join(", ", word.EnumerateArray().Select(one => one.GetInt32().ToString("+0;-0", System.Globalization.CultureInfo.InvariantCulture)));
            return result.GetProperty("state").GetString() is "preview" or "committed" ? ($"word[{turns}]\nIt stands as a preview of this state. Your commit key commits it, and nothing else does.", null) : ($"word[{turns}]", null);
        }
        return (result.GetProperty("output").GetString() ?? "", null);
    }
}
