using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Magic600.Chrome;

namespace Magic600.Shell.Editor;

/// <summary>One text for the editor library: its bytes by their digest, and the author class and lineage that the host gave it.
/// Candidate: the solver pressed Check. Caret: the solver asked for the words that fit there.</summary>
internal sealed record TextAsk(string Text, string Digest, string? Author, string Lineage, bool Candidate = false, ulong? Caret = null, string Modules = "")
{
    /// <summary>Whether what is found in the one holds for the other: the same bytes of the same author class, with the
    /// same copies in the place of built-in modules and for the same puzzle (m6e_set_modules).</summary>
    public bool Same(TextAsk? other) => other is { } one && (Digest, Author, Lineage, Modules) == (one.Digest, one.Author, one.Lineage, one.Modules);
}

/// <summary>What the imports of a script use (K2 gap 26b): the built-in module, or the solver's confirmed copy in its place.</summary>
internal static class ScriptImports
{
    /// <summary>The question to m6h_overlay_copies whose answer m6e_set_modules takes.</summary>
    public const string Ask = """{"do":"stands"}""";

    /// <summary>Whether <paramref name="text"/> may import a module, so that the question is worth asking.</summary>
    public static bool In(string text) => text.Contains("import", StringComparison.Ordinal);

    /// <summary>What m6e_set_modules takes: the identity of the puzzle that the text is read for, and the host's answer to
    /// <see cref="Ask"/>. Either may be empty; without an identity the library reads for the full puzzle.</summary>
    public static string With(string puzzle, string stands)
    {
        if (puzzle.Length == 0)
        {
            return stands;
        }
        if (stands.Length == 0)
        {
            return $$"""{"identity":{{puzzle}}}""";
        }
        using var told = JsonDocument.Parse(stands);
        return $$"""{"identity":{{puzzle}},"stands":{{told.RootElement.GetProperty("stands").GetRawText()}}}""";
    }

    /// <summary>The part of the check's sentence that says for which puzzle, where it is not the full one.</summary>
    public static string For(JsonElement check) =>
        check.TryGetProperty("puzzle", out var puzzle) && puzzle.GetString() == "jumbling" ? " for the jumbled puzzle" : string.Empty;

    /// <summary>The end of the check's sentence: which text each import uses. Empty for a script that imports nothing.</summary>
    public static string Line(JsonElement check) => !check.TryGetProperty("imports", out var imports) ? string.Empty
        : "; " + string.Join(", ", imports.EnumerateArray().Select(Use));

    private static string Use(JsonElement import)
    {
        string? Of(string key) => import.GetProperty(key).GetString();
        return Of("copy") is { } copy ? $"{Of("alias")} is your own {copy} ({Of("digest")![..12]}) in the place of {Of("module")}"
            : $"{Of("alias")} is the built-in {Of("module")}{(import.GetProperty("pinned").GetBoolean() ? " by its digest" : string.Empty)}";
    }
}

/// <summary>What the panel's line says of a text that was read (K2 gap 26w). Until a command ran, it names the key that runs one.</summary>
internal static class EditorWords
{
    public const string First = "First mistake", Empty = "nothing to run yet", RunKey = "Ctrl+Enter runs the command at the cursor",
        Waits = "the script waits for your click: the views say for what", WaitsNoMore = "the script no longer waits for a click",
        ChecksFirst = "checking the text; it becomes active once the check is clean", ShowAll = "Show all",
        LeftUnchecked = "not activated: another script was shown before the check ended; press Activate again",
        ClosedUnchecked = "not activated: the script was closed before the check ended; press Activate again",
        ChangedUnchecked = "not activated: the text changed before the check ended; press Activate again",
        OtherSolve = "not activated: another solve or puzzle is open; press Activate again",
        OtherUses = "not activated: its imports or its author changed before the check ended; press Activate again";
    private static readonly Regex Code = new(@"\b[A-Z]{2,3}\d*:[a-z0-9_]+(?:\.[a-z0-9_]+)+(?::\s*)?", RegexOptions.CultureInvariant),
        Comments = new(@"\A(?:[ \t\r\n]|#[^\n]*)*\z", RegexOptions.CultureInvariant | RegexOptions.NonBacktracking);

    /// <summary>Whether a text holds nothing but blanks and comments, as a new script does: that is no mistake yet.</summary>
    public static bool IsEmpty(string text) => Comments.IsMatch(text);

    /// <summary>The answer to a press that began a run.</summary>
    public static string Runs(string row) => $"{row} is running";

    /// <summary>How a run ended, in a sentence. Its job and its code are in the Console's record (<see cref="RunLines"/>).</summary>
    public static string Ended(string status, string? detail)
    {
        var words = Code.Replace(detail ?? string.Empty, string.Empty).Trim();
        return "the run ended: " + RunLines.Shown(words.Length > 0 ? words : status == "cancelled" ? "you stopped it" : status);
    }

    /// <summary>The runs that ended, by an answer of m6h_program_ends: the row of each, and how it ended.</summary>
    public static IReadOnlyList<(string Row, string Words)> Ends(string answer)
    {
        using var json = JsonDocument.Parse(answer);
        return json.RootElement.GetProperty("ends").EnumerateArray().Select(end =>
        {
            string? Of(string name) => end.GetProperty(name).GetString();
            return ($"tool.{Of("module")}.{Of("entry")}", Ended(Of("status")!, Of("code") == null ? null : Of("detail")));
        }).ToArray();
    }

    /// <summary>One mistake in a sentence, with its place in front (K2 A-05, A-08).</summary>
    public static string Mistake(int line, int column, string what) => line <= 0 ? what : $"{TextWords.Place(line, column)}: {what}";

    /// <summary>Why a press made no candidate. mistakes: what was found in the text, of which the first with a place is said. Only a text without
    /// one can be told that it exports nothing (exports); of any other it is what the library refused.</summary>
    public static string Unchecked(bool activates, IReadOnlyList<(int Line, int Column, string What)> mistakes, bool exports, string? refused)
    {
        if (mistakes.Count == 0 && !exports)
        {
            return (activates ? "not activated: " : string.Empty) + "the macro exports no function or command to check";
        }
        var (line, column, what) = mistakes.Where(at => at.Line > 0).Concat(mistakes).FirstOrDefault();
        return (activates ? "not activated: " : "not checked: ") + (mistakes.Count == 0 ? refused : Mistake(line, column, what));
    }

    /// <summary>The signs of a line that the mark of a mistake is drawn under, from and to, in scalars as Godot's columns: the word that begins at
    /// the column, one sign where none does, and the last sign where the line ends before it. Only an empty line has nothing to mark.</summary>
    public static (int From, int To) Marked(string line, int column)
    {
        var signs = line.EnumerateRunes().ToArray();
        var from = Math.Clamp(column - 1, 0, Math.Max(0, signs.Length - 1));
        var to = from;
        while (to < signs.Length && (Rune.IsLetterOrDigit(signs[to]) || signs[to].Value == '_'))
        {
            to++;
        }
        return (from, Math.Min(Math.Max(to, from + 1), signs.Length));
    }

    /// <summary>Q9.4: from where to where a word stands in a line, in scalars, or null where another word is at that column by now.</summary>
    public static (int From, int To)? Stands(string line, int column, string word)
    {
        var (from, to) = Marked(line, column);
        return column == from + 1 && string.Concat(line.EnumerateRunes().Skip(from).Take(to - from)) == word ? (from, to) : null;
    }

    /// <summary>Q9.4: the marks of a word whose signs have these places: one for each row that wrapping gave it. A sign out of sight has a
    /// place below 0 and no mark. The field has no width for the last sign of a row that goes on: it is as wide as the one before.</summary>
    public static IReadOnlyList<BoxRect> Marks(IEnumerable<BoxRect> signs)
    {
        var rows = new List<BoxRect>();
        var wide = 0f;
        foreach (var sign in signs.Where(sign => sign.X >= 0 && sign.Y >= 0))
        {
            if (rows.Count > 0 && (sign.Width <= 0 || rows[^1].Y == sign.Y))
            {
                var row = rows[^1];
                rows[^1] = row with { Width = sign.Width <= 0 ? row.Width + wide : Math.Max(row.X + row.Width, sign.X + sign.Width) - row.X };
            }
            else
            {
                rows.Add(sign);
            }
            wide = sign.Width > 0 ? sign.Width : wide;
        }
        return rows;
    }

    private const string Outside = "is outside the admitted base tier";
    private static readonly Regex Rules = new(@"\s*\((?:[A-Z]+[-.]?\d[\w.]*(?:, )?)+\)$", RegexOptions.CultureInvariant),
        Quoted = new("`[^`]+`", RegexOptions.CultureInvariant);

    /// <summary>Why the library refused (m6e_last_error): the reason in words, each command that it holds for, and last the codes.
    /// Commands whose reasons differ only in what they name are told together. author: the class that the text was checked in.</summary>
    public static string Refused(string error, string? author = null)
    {
        try
        {
            using var json = JsonDocument.Parse(error);
            var codes = new List<string>();
            string Reason(JsonElement one)
            {
                var detail = one.GetProperty("detail").GetString()!;
                var rules = Rules.Match(detail).Value;
                codes.Add(one.GetProperty("code").GetString() + rules);
                return detail[..^rules.Length].Replace(Outside, author switch
                {
                    "imported" => "may not be used by an imported script",
                    "own" or "forked_built_in" => "may not be used by a script",
                    _ => Outside,
                }, StringComparison.Ordinal);
            }
            var entries = json.RootElement.TryGetProperty("entries", out var told) ? told.EnumerateArray().ToArray() : Array.Empty<JsonElement>();
            var said = entries.Length == 0 ? Reason(json.RootElement) : string.Join("; ", entries
                .Select(one => (Entry: one.GetProperty("entry").GetString()!, Why: Reason(one)))
                .GroupBy(one => Quoted.Replace(one.Why, "`", 1))
                .Select(alike => Together(alike.ToArray())));
            return $"{said}. {string.Join(", ", codes.Distinct())}";
        }
        catch (Exception why) when (why is JsonException or KeyNotFoundException or InvalidOperationException)
        {
            return error;
        }
    }

    // One reason, with the commands behind what it names in each of them, or behind the whole of it where it names nothing.
    private static string Together((string Entry, string Why)[] alike)
    {
        static string Names(IEnumerable<(string Entry, string Why)> of) => $"({string.Join(", ", of.Select(one => one.Entry))})";
        var named = Quoted.Match(alike[0].Why);
        return !named.Success ? $"{alike[0].Why} {Names(alike)}" : alike[0].Why[..named.Index]
            + string.Join(", ", alike.GroupBy(one => Quoted.Match(one.Why).Value).Select(of => $"{of.Key} {Names(of)}"))
            + alike[0].Why[(named.Index + named.Length)..];
    }

    public static string Of(string verdict, int mistakes, string names, bool ran, string? draws = null) =>
        verdict != "checked" ? mistakes switch { 0 => verdict, 1 => "1 mistake", _ => $"{mistakes} mistakes" }
        // A stage of the renderer (`map` or `colour`) is no program: Check makes no candidate of it (RPI.68, RPI.73).
        : draws is { } stage ? $"no mistakes; a {stage} for your own 3D view, not a program to activate"
        : $"no mistakes; Check makes {names} a candidate" + (ran ? string.Empty : $". Once it is active, {RunKey}");
}

/// <summary>Whether the line that says that a script waits for a click still holds. The wait ends without a word from the run: by Escape,
/// the stop key or another puzzle. The views may read a wait some frames after the run says it, so only one that they had can end.</summary>
internal sealed class ClickWait
{
    private uint? _said;
    private bool _seen;

    /// <summary>The line says it now; says: the number of what it said.</summary>
    public void Begins(uint says) => (_said, _seen) = (says, false);

    /// <summary>Once a frame: true when the wait is over and the line still says that there is one.</summary>
    public bool Over(bool waits, uint says)
    {
        if (_said != says)
        {
            _said = null;
            return false;
        }
        if (waits || !_seen)
        {
            _seen |= waits;
            return false;
        }
        _said = null;
        return true;
    }
}

/// <summary>The preview that lines call the open one. It ends without a word from the run that made it: the solver commits or cancels it, or another
/// one takes its place. Then no line says any more that it can be committed.</summary>
internal sealed class OpenWord
{
    public const string Open = "it is the open preview: commit it with Ctrl+Enter, in the code field with Ctrl+Shift+Enter",
        Committed = "its preview is committed", Over = "its preview is not open any more";
    private ulong? _id;

    /// <summary>By the result that the host has now: what lines say of the preview of before, or null while they hold.</summary>
    public string? Now(JsonElement result)
    {
        var (id, state) = result.ValueKind != JsonValueKind.Object ? (null, null)
            : (result.GetProperty("preview") is { ValueKind: JsonValueKind.Number } number ? number.GetUInt64() : (ulong?)null, result.GetProperty("state").GetString());
        var before = _id;
        _id = state == "preview" ? id : null;
        return before == null || before == _id ? null : state == "committed" && id == before ? Committed : Over;
    }

    /// <summary>The line with what it says of the preview now.</summary>
    public static string Said(string line, string now) => line.Replace(Open, now, StringComparison.Ordinal);
}

/// <summary>The panel's poll of the newest run, without the panel (K2): it takes each answer of the host, and before anything new is told, no
/// line says any more of an earlier preview that it can be committed.</summary>
internal sealed class RunPoll
{
    private readonly OpenWord _word = new();

    /// <summary>The answer that was taken last.</summary>
    public string Answer { get; private set; } = string.Empty;

    /// <summary>What that answer told.</summary>
    public ProgramLeft Newest { get; private set; } = ProgramLeft.None;

    /// <summary>Whether this answer tells something new. lines: what the scripts have that are not shown. line: what the panel's line says; where
    /// it speaks of a preview that is open no more, says gets its new words.</summary>
    public bool Takes(string answer, ScriptLines lines, string line, Action<string> says)
    {
        Answer = answer;
        // What a turned control makes of the last result is no other end of a run (EditorPanel.Beside).
        var told = Newest.Told;
        Newest = ProgramLeft.Of(answer);
        if (Newest.Told == told)
        {
            return false;
        }
        using var newest = JsonDocument.Parse(answer);
        if (_word.Now(newest.RootElement.GetProperty("result")) is { } over)
        {
            lines.Previews(over);
            if (OpenWord.Said(line, over) is var now && now != line)
            {
                says(now);
            }
        }
        return true;
    }

    /// <summary>The next answer is read anew, whatever it is.</summary>
    public void Again() => Answer = string.Empty;

    /// <summary>Another solve is open.</summary>
    public void Leave() => (Answer, Newest) = (string.Empty, ProgramLeft.None);
}

/// <summary>Whether what the panel's line would say of a run is about the script that the field shows (K2): a line about one script's run never
/// stands on another. The Console and the views tell of every run. A run is of the script that its version was activated from, and of any
/// script that has the text of that version, as one that was closed and opened again.</summary>
internal sealed class RunScripts
{
    private readonly Dictionary<string, (string? Script, string Text)> _versions = new(StringComparer.Ordinal);
    private (ulong Job, (string? Script, string Text)? Of)? _newest;

    /// <summary>The rows of a version that was activated now. script: the open script that the field showed, by its id, or null where the
    /// field is no script of a session. text: the digest of its text.</summary>
    public void Activated(string module, IEnumerable<string> entries, string? script, string text)
    {
        foreach (var entry in entries)
        {
            _versions[$"tool.{module}.{entry}"] = (script, text);
        }
    }

    /// <summary>The newest run, once for each answer about it. It keeps the version that it began with.</summary>
    public void Follow(ulong job, string row)
    {
        if (_newest?.Job != job)
        {
            _newest = (job, _versions.TryGetValue(row, out var version) ? version : null);
        }
    }

    /// <summary>Whether that run is of the script that is shown.</summary>
    public bool Here(string? script, string text) => Is(_newest?.Of, script, text);

    /// <summary>Whether a run of this row that begins now is of the script that is shown (K2 A3). The list of rows has those of every script.</summary>
    public bool Here(string row, string? script, string text) => Is(_versions.TryGetValue(row, out var version) ? version : null, script, text);

    /// <summary>The script that the newest run is of, and the one that a row runs, or null.</summary>
    public string? Script => _newest?.Of?.Script;
    public string? ScriptOf(string row) => _versions.TryGetValue(row, out var version) ? version.Script : null;

    private static bool Is((string? Script, string Text)? run, string? script, string text) => run is not { } of || of.Script == script || of.Text == text;

    /// <summary>What the line says once a run of another script has ended: what it said, without that the run goes on.</summary>
    public static string Left(string line, string row) => line == EditorWords.Runs(row) ? string.Empty : line;

    /// <summary>Another session has none of these versions.</summary>
    public void Clear()
    {
        _versions.Clear();
        _newest = null;
    }
}

/// <summary>What the panel's line says: two lines of Text. Value: what a run returned, whose beginning they show, or null. Opens: the whole of it
/// comes into view by itself, as of a refusal that names several commands.</summary>
internal sealed record SaidLine(string Text, RunLeft? Value = null, bool Opens = false)
{
    public static readonly SaidLine None = new(string.Empty);
    /// <summary>As much as the box under the text shows (K2 A-06). Copy has the rest too.</summary>
    public const int Longest = 20_000;

    /// <summary>What the box shows: the value as a script writes it, or the sentence itself.</summary>
    public string Whole => Value is not { } left ? Text : left.Text is { } whole ? RunLines.Shown(whole, Longest) : RunLeft.Gone;
}

/// <summary>What the line says of each script that is open and not shown (K2 A3): it goes with its script and comes back with it, and the end of a
/// run that falls meanwhile takes its place there. It is of the text that the script had, by its digest: with another text it says nothing.</summary>
internal sealed class ScriptLines
{
    private readonly Dictionary<string, (string Text, SaidLine Line)> _kept = new(StringComparer.Ordinal);

    /// <summary>Another script takes the place of this one, whose text had this digest.</summary>
    public void Leaves(string? script, string text, SaidLine line)
    {
        if (script != null)
        {
            _kept[script] = (text, line);
        }
    }

    /// <summary>What the line says of a script that is shown again.</summary>
    public SaidLine Back(string? script, string text) => script != null && _kept.TryGetValue(script, out var kept) && kept.Text == text ? kept.Line : SaidLine.None;

    /// <summary>The digest of the text that a script had when it was left, or null.</summary>
    public string? Of(string? script) => script != null && _kept.TryGetValue(script, out var kept) ? kept.Text : null;

    /// <summary>Something is said of a script that is not shown.</summary>
    public void Tells(string? script, SaidLine line)
    {
        if (Of(script) is { } text)
        {
            _kept[script!] = (text, line);
        }
    }

    /// <summary>A run of this row has ended: no line says any more that it goes on.</summary>
    public void Ended(string row, string words)
    {
        foreach (var script in _kept.Where(kept => kept.Value.Line.Text == EditorWords.Runs(row)).Select(kept => kept.Key).ToArray())
        {
            Tells(script, new SaidLine(words));
        }
    }

    /// <summary>The preview that lines called the open one is not open any more (<see cref="OpenWord"/>).</summary>
    public void Previews(string now)
    {
        foreach (var (script, (text, line)) in _kept.ToArray())
        {
            _kept[script] = (text, line with { Text = OpenWord.Said(line.Text, now) });
        }
    }

    /// <summary>A script that is closed takes its line along: another one may get its id.</summary>
    public void Only(IEnumerable<string> open)
    {
        var there = open.ToHashSet(StringComparer.Ordinal);
        foreach (var gone in _kept.Keys.Where(script => !there.Contains(script)).ToArray())
        {
            _kept.Remove(gone);
        }
    }

    /// <summary>Another solve has none of these scripts' lines.</summary>
    public void Forget() => _kept.Clear();
}

/// <summary>Keeps the last job whose void result was written to the Console, so two events in one frame never repeat it.</summary>
internal sealed class VoidOnce
{
    private ulong? _job;

    public bool Take(ulong runJob, ulong resultJob)
    {
        if (runJob != resultJob || _job == resultJob)
        {
            return false;
        }
        _job = resultJob;
        return true;
    }

    public void Reset() { _job = null; }
}

/// <summary>What a press on Activate does next.</summary>
internal enum ActivateStep
{
    /// <summary>The text has its own clean check: it becomes the active version now.</summary>
    Switch,
    /// <summary>The text has none, so it is checked first.</summary>
    Check,
    /// <summary>It has one, and the library is still at work.</summary>
    Wait,
    /// <summary>Another script, solve or puzzle is there than the press was made on: it ends.</summary>
    Gone,
    /// <summary>The text changed while the press waited for its check: it ends without activating the newer text.</summary>
    Changed,
}

/// <summary>
/// The solver's one press on Activate (K2 A-07): it checks the text itself and goes on once that check is clean. What must never happen: a text
/// becomes active without its own clean check; a press activates text typed after the press; a press goes on in another script, solve or puzzle;
/// one press activates twice; a press ends without a sentence. The panel asks once at the press, and then in each frame in which the library is
/// free, until the press has ended.
/// </summary>
internal sealed class ActivatePress
{
    private object? _on;
    private TextAsk? _for;

    /// <summary>Whether a press is on its way.</summary>
    public bool Waits => _on != null;

    /// <summary>Whether the waiting press is still for <paramref name="shown"/>.</summary>
    public bool For(TextAsk? shown) => _for != null && _for.Same(shown);

    /// <summary>Why the press that waits does not go on: it is <paramref name="on"/> another place, the solver typed, or what the same
    /// text imports or whose it is changed.</summary>
    public string Why(object on, TextAsk shown) => _on != null && !_on.Equals(on) ? EditorWords.OtherSolve
        : _for?.Digest != shown.Digest ? EditorWords.ChangedUnchecked : EditorWords.OtherUses;

    /// <param name="on">Where the press is made, compared by value: the script, the opening of the solve and the puzzle.</param>
    /// <param name="shown">The text that the field shows.</param>
    /// <param name="clean">The text whose check was clean last, or null.</param>
    /// <param name="busy">Whether the library reads a text.</param>
    public ActivateStep Step(object on, TextAsk shown, TextAsk? clean, bool busy)
    {
        if (_on == null)
        {
            (_on, _for) = (on, shown);
        }
        if (!_on.Equals(on))
        {
            Ends();
            return ActivateStep.Gone;
        }
        if (!_for!.Same(shown))
        {
            Ends();
            return ActivateStep.Changed;
        }
        if (!shown.Same(clean))
        {
            return ActivateStep.Check;
        }
        if (busy)
        {
            return ActivateStep.Wait;
        }
        Ends();
        return ActivateStep.Switch;
    }

    /// <summary>The press goes no further: whether there was one, so that its end is said.</summary>
    public bool Ends()
    {
        var waited = Waits;
        (_on, _for) = (null, null);
        return waited;
    }
}

/// <summary>Whether Enter takes a word from the list that is open, or begins a line. The words come a frame or more after the letter, so
/// that a list can open while Enter is on its way: it takes none before the list stood for a moment. Tab takes one at once.</summary>
internal sealed class OfferedWords
{
    public const double Moment = 0.3;
    private double? _since;

    /// <summary>Once a frame, before that frame's words are laid in: a list counts from the first look at it, since it was drawn by then.</summary>
    public void Look(bool open, double now) => _since = open ? _since ?? now : null;

    public bool EnterTakes(double now) => _since is { } since && now - since >= Moment;
}

/// <summary>What the library found in one text: its diagnosis, the checked candidate or why there is none, the words at the caret,
/// wrong-name suggestions from the service, or why the library could not read it at all.</summary>
internal sealed record TextFound(TextAsk Of, string Diagnosis, string? Checked = null, string? Refused = null, string? Completion = null, string? Failed = null,
    IReadOnlyList<(int Line, int Column, string Wrong, IReadOnlyList<string> Candidates)>? Suggestions = null);

/// <summary>
/// The library's reads of the field's text, on a thread of their own: a long text takes the library some hundred milliseconds,
/// and no frame waits for that. One read runs at a time, since the library's handle is for one caller. Of the texts that
/// wait only the newest is read. An answer is taken only for the text that the field shows then; every other one is dropped.
/// </summary>
internal sealed class TextChecks
{
    private readonly object _gate = new();
    private readonly Func<TextAsk, TextFound> _read;
    private readonly List<TextFound> _found = new();
    private TextAsk? _now, _next;
    private Task? _works;
    private bool _ended;

    /// <param name="read">Reads one text with the library. It runs on another thread, so it touches neither the window nor the host.</param>
    public TextChecks(Func<TextAsk, TextFound> read) => _read = read;

    /// <summary>Whether a read runs or waits: the library's handle is not the window's then.</summary>
    public bool Busy
    {
        get
        {
            lock (_gate)
            {
                return _works != null;
            }
        }
    }

    public void Ask(TextAsk ask)
    {
        lock (_gate)
        {
            if (_ended)
            {
                return;
            }
            // The read that runs answers this too.
            if (_next == null && ask.Same(_now) && ask.Caret == null && (!ask.Candidate || _now!.Candidate))
            {
                return;
            }
            // What the solver asked of a text that still waits stays asked.
            _next = ask.Same(_next) ? ask with { Candidate = ask.Candidate || _next!.Candidate, Caret = ask.Caret ?? _next!.Caret } : ask;
            _works ??= Task.Run(Work);
        }
    }

    private void Work()
    {
        while (true)
        {
            TextAsk ask;
            lock (_gate)
            {
                if (_next is not { } next)
                {
                    _works = null;
                    return;
                }
                (ask, _now, _next) = (next, next, null);
            }
            TextFound found;
            try
            {
                found = _read(ask);
            }
            catch (Exception error)
            {
                found = new TextFound(ask, string.Empty, Failed: error.Message);
            }
            // Both at once: a question after this one is read anew, and none is taken for answered whose answer the window may have dropped.
            lock (_gate)
            {
                _found.Add(found);
                _now = null;
            }
        }
    }

    /// <summary>What was found in the text that is shown, in its order; null is no text.</summary>
    public IReadOnlyList<TextFound> Take(TextAsk? shown)
    {
        lock (_gate)
        {
            var found = _found.Where(one => one.Of.Same(shown)).ToArray();
            _found.Clear();
            return found;
        }
    }

    /// <summary>No text is read from here on. The read that runs ends first: the library goes after it.</summary>
    public void End()
    {
        Task? works;
        lock (_gate)
        {
            (_ended, _next, works) = (true, null, _works);
        }
        works?.Wait();
    }
}

/// <summary>Where a window has the live editor.</summary>
internal enum EditorStand
{
    None,
    /// <summary>A panel at the window's edge, without a frame: launch.py --editor.</summary>
    Window,
    /// <summary>The frame's pane <see cref="EditorPlace.Pane"/>.</summary>
    Pane,
}

internal static class EditorPlace
{
    public const string Pane = "editor";

    /// <summary>The frame has the live editor in its pane, without a switch; sample mode has the sample's.</summary>
    public static EditorStand Of(bool frame, bool sample, bool asked) =>
        sample ? EditorStand.None : frame ? EditorStand.Pane : asked ? EditorStand.Window : EditorStand.None;

    /// <summary>The pane that shows a document: a script's is the live editor, where there is one. The live session has none.</summary>
    public static string? PaneOf(Document document, bool live) => document.Kind switch
    {
        DocumentKind.Session => null,
        DocumentKind.Script when live => Pane,
        _ => "document:" + document.Id,
    };

    /// <summary>Why the editor's library cannot be loaded, by its file's name, or null.</summary>
    public static string? Missing(string? file, Func<string, bool> exists) =>
        string.IsNullOrEmpty(file) ? "the start did not name the editor's library" : exists(file) ? null : $"the file {Path.GetFileName(file)} is missing";
}

/// <summary>The language's words by the class that colours them (rust/c600-syntax and rust/c600-editor; tests/test_renderer_shell.py
/// compares the lists).</summary>
internal static class ScriptWords
{
    public static readonly IReadOnlyList<string> Keywords = Array.AsReadOnly(new[]
    {
        "charge", "command", "contract", "edition", "effects", "export", "false", "fn", "import", "let", "match", "menu", "module", "q5", "record",
        "requires", "return", "true", "word",
    });
    public static readonly IReadOnlyList<string> Types = Array.AsReadOnly(new[]
    {
        "Approx", "ApproxBool", "Bool", "Budget", "Bytes", "Colour", "CompressedWord", "Cost", "Derivation", "Digest", "Display", "Evidence", "F2", "F5",
        "Generator", "Holds", "Int", "LabelCheckpointVerdict", "LevelValue", "List", "Map", "MenuWord", "Nat", "Partial", "Piece", "Pose", "PoseTable",
        "PoseTableIndex", "Q5", "Rat", "Reachability", "Receipt", "RetainedCheckpointVerdict", "RotationRequest", "Set", "Slot", "State", "Status",
        "Sticker", "StickerTestVerdict", "Target", "Text", "TraceEqualityKey", "Unit", "Verdict", "Word", "WordEqualityKey", "WordStream",
    });
    /// <summary>What a program reads or changes: the words of an effects list.</summary>
    public static readonly IReadOnlyList<string> References = Array.AsReadOnly(new[] { "budget", "preview", "snapshot", "view", "workspace" });
}

/// <summary>Q9.4: category order for the F1 cursor reference.</summary>
internal enum RefKind { Fits, Read, Operation, Record, Ink, Statement }

/// <summary>Q9.4: one entry in the F1 cursor reference. Template uses «gap» markers stripped for display and insertion.</summary>
internal sealed record RefEntry(string Name, RefKind Kind, string Template, string Summary, string? Fields = null)
{
    public string Form => LookupInsert.Parse(Template).Text;
}

/// <summary>Q9.4: 600 Cell Script reference catalogue (reads with fields, operations, records, chart inks, statements)
/// ordered with cursor completions first.</summary>
internal static class ScriptReference
{
    private static RefEntry R(string n, string rt, string arg, string s, string f) =>
        new(n, RefKind.Read, arg.Length == 0 ? $"read_snapshot<{rt}>(\"{n}\")" : $"read_snapshot<{rt}>(\"{n}\", {arg})", s, f);
    private static RefEntry O(string n, string t, string s) => new(n, RefKind.Operation, t, s);
    private static RefEntry Rec(string n, string t, string s, string f) => new(n, RefKind.Record, t, s, f);
    private static RefEntry Ink(string n, string s) => new(n, RefKind.Ink, $"\"{n}\"", s);
    private static RefEntry S(string n, string t, string s) => new(n, RefKind.Statement, t, s);

    public static readonly IReadOnlyList<RefEntry> All = Array.AsReadOnly(new[]
    {
        // Reads (standard and jumble read_snapshot queries, with their fields).
        R("positions", "List<record { home: List<Nat>, orbit: Int, piece: Nat, position: Int, slots: List<Nat> }>", "«pieces»", "Position and slots of named pieces", "piece: Nat, orbit: Int, home: List<Nat>, slots: List<Nat>, position: Int"),
        R("labels", "List<Nat>", "«slots»", "Home sticker label of each named slot", "List<Nat> (one home slot per queried slot)"),
        R("orbits", "List<record { orbit: Int, pieces: List<Nat> }>", "«orbits»", "Pieces belonging to named orbits", "orbit: Int, pieces: List<Nat>"),
        R("effect", "record { moved_pieces: Nat, moved_stickers: Nat, support: List<record { orbit: Int, pieces: Nat, stickers: Nat }> }", "«recipe»", "Net map and orbit support of a recipe", "source, destination, net_sha256, expansion_sha256, moved_stickers, moved_pieces, primitive_count, support"),
        R("protection", "record { checked: Nat, conflicts: List<Nat>, expansion_sha256: Text, level: Text, primitive_count: Nat, refused_prefix: Int }", "record { lock = «lock», mode = \"net\", recipe = «recipe» }", "Judges a captured lock against a recipe", "level, checked, conflicts, refused_prefix, expansion_sha256, primitive_count"),
        R("replay", "record { conflicts: List<Int>, expansion_sha256: Text, level: Text, net_sha256: Text, primitive_count: Nat, protected: List<Int>, refused_prefix: Int }", "«recipe»", "Replays a recipe under protected orbits", "level, conflicts, protected, refused_prefix, net_sha256, expansion_sha256, primitive_count"),
        R("setups", "record { buffers: List<Nat>, family: Text, orbit: Nat, position: Nat, setups: List<record { frame: List<Nat>, node: Nat, setup: Word }>, table_sha256: Text }", "record { orbit = «0», position = «0» }", "Certified setups for a target position", "orbit, position, family, buffers, setups (frame, node, setup), table_sha256"),
        R("structure.compare", "record { first: Nat, second: Nat, steps: Nat }", "record { first = «0», second = «1» }", "Distance in steps between two cells", "first: Nat, second: Nat, steps: Nat"),
        R("filter.preview", "record { cell: Nat, layer: Nat, pieces: Nat, slots: Nat }", "record { cell = «0», layer = «0» }", "Piece and slot counts in a cell layer", "cell: Nat, layer: Nat, pieces: Nat, slots: Nat"),
        R("structure.layer", "record { cell: Nat, layer: Nat, pieces: List<Nat>, slots: List<Nat> }", "record { cell = «0», layer = «0» }", "Pieces and slots in a cell layer", "cell: Nat, layer: Nat, pieces: List<Nat>, slots: List<Nat>"),
        R("journal", "record { entries: List<record { event: Text, exit: Text, kind: Text, letters: Nat, solved: Bool }>, next: Text }", "record { cursor = «\"\"», from = \"\", limit = 4 }", "Page of the session move history", "entries (event, exit, kind, letters, solved), next: Text"),
        R("choices", "record { buffer_a: List<Nat>, buffer_b: List<Nat>, locked_orbits: List<Nat>, orbit: List<Nat>, picked: List<Nat>, target: List<Nat>, wanted: List<Nat> }", "()", "Current target, buffers, locks, and picks", "target, buffer_a, buffer_b, orbit, locked_orbits, picked, wanted"),
        R("heights", "record { max_left_height: Nat, off: Nat, phi: Nat }", "", "Jumble height summary and optional poses map", "max_left_height: Nat, off: Nat, phi: Nat, poses: Map<Text, record { count: Nat, heights: List<Nat> }>"),
        R("height_counts", "record { max_above_6: List<Nat>, n_0: Nat, n_2: Nat, n_4: Nat, n_6: Nat, n_above_6: Nat }", "", "Piece counts by jumble height bucket", "n_0, n_2, n_4, n_6, n_above_6, max_above_6"),
        R("nu", "record { reason: List<Text>, values: List<Int> }", "", "Jumble nu invariant values and reasons", "values: List<Int>, reason: List<Text>"),
        R("rim_summary", "record { complete: Bool, rows: List<record { N_c: List<Nat>, cap: Nat, status: Text }> }", "", "Rim status and N_c for every cap", "complete: Bool, rows (cap: Nat, status: Text, N_c: List<Nat>)"),
        R("covers", "record { answers: List<record { cap: Nat }>, status: Text }", "«0»", "Covering caps for one cap", "answers (cap: Nat), status: Text"),
        R("straddlers", "record { cap: Nat, pieces: List<Nat>, status: Text, uncertain: Nat }", "«0»", "Straddler pieces at a cap", "cap: Nat, pieces: List<Nat>, status: Text, uncertain: Nat"),
        R("units", "record { units: List<record { members: List<Nat> }> }", "«\"all\"»", "Jumble units and their member pieces", "units (members, heights, branches, domain, pose)"),

        // Operations (6cs built-ins and indexed tower operations).
        O("read_snapshot", "read_snapshot<«Type»>(\"«query»\", «arg»)", "Reads a kernel or session query without mutating state"),
        O("publish_view", "publish_view(«drawing»)", "Publishes a drawing or customisation preview record"),
        O("propose", "propose(«moves», target(\"«id»\"))", "Stages a word as a preview; never commits"),
        O("if", "if(«cond», «then_val», «else_val»)", "Chooses between two values by a boolean"),
        O("repeat", "repeat(«count», «init», fn(«acc»: «Nat») -> «Nat» { return «acc»; })", "Runs a bounded fold loop"),
        O("list", "list<«Nat»>(«item»)", "Builds a typed list"), O("length", "length(«items»)", "Count of elements or letters"),
        O("index", "index(«items», «i»)", "Element at 0-based index"), O("push", "push(«items», «item»)", "Appends item to list"),
        O("concat", "concat(«a», «b»)", "Concatenates two lists or words"), O("set", "set<«Nat»>(«item»)", "Builds a set of exact values"),
        O("map", "map<«Nat», «Text»>(«key», «value»)", "Builds a map from key-value pairs"), O("contains", "contains(«col», «item»)", "Whether set or map holds item"),
        O("insert", "insert(«col», «item»)", "Adds element or key-value entry"), O("lookup", "lookup(«table», «key»)", "Looks up a key in a map"),
        O("elements", "elements(«items», ascending)", "Ordered list of set elements"), O("keys", "keys(«table», ascending)", "Ordered list of map keys"),
        O("entries", "entries(«table», ascending)", "Ordered key-value records"), O("exact_add", "exact_add(«a», «b»)", "Exact addition"),
        O("exact_mul", "exact_mul(«a», «b»)", "Exact multiplication"), O("exact_less", "exact_less(«a», «b»)", "Exact less-than test"),
        O("exact_eq", "exact_eq(«a», «b»)", "Exact equality test"), O("and", "and(«a», «b»)", "Boolean conjunction"),
        O("or", "or(«a», «b»)", "Boolean disjunction"), O("not", "not(«a»)", "Boolean negation"),
        O("inverse", "inverse(«moves»)", "Inverse of a word"), O("conjugate", "conjugate(«setup», «core»)", "Conjugates core by setup"),
        O("commutator", "commutator(«a», «b»)", "Commutator [a, b] of two words"), O("compose", "compose(«a», «b»)", "Composes two words"),
        O("compress", "compress(«moves»)", "Compresses a word"), O("expand", "expand(«packed», «start», «count»)", "Letters of a compressed word from start"),
        O("word_key", "word_key(«moves»)", "Canonical equality key of a word"), O("trace_key", "trace_key(«moves»)", "Trace equality key of a word"),
        O("q5_of", "q5_of(«a», «b», «d»)", "Builds (a + b*sqrt(5))/d in Q5"), O("q5_parts", "q5_parts(«q»)", "Canonical triple of a Q5 number"),
        O("snapshot", "snapshot<«Full»>()", "Captures current puzzle state"), O("project", "project<«labels»>(«state»)", "Projects a state to a level"),
        O("compare", "compare<«labels»>(«a», «b»)", "Compares two states at a level"), O("check", "check<«sticker_test»>(«state»)", "Checks goal predicate on state"),
        O("derive", "derive(«state», «moves»)", "Applies a word to a state"), O("digest", "digest(«value»)", "Canonical digest of level value"),
        O("reachability", "reachability(«state»)", "Reachability status of a state"), O("resolve", "resolve(«request»)", "Resolves rotation request to word"),
        O("rotation", "rotation<menu_direct>(«0», \"«LX9B1|H|1:0|0:0|0:0\\n»\")", "Rotation request literal"), O("imply", "imply<«sticker_test»>(«holds»)", "Derives goal verdict from Holds"),
        O("to_cost", "to_cost<Full, generator>(«n»)", "Converts count to typed Cost"), O("cost_value", "cost_value(«cost»)", "Numeric value of a Cost"),
        O("approx24", "approx24(«x»)", "24-bit approximate display value"), O("approx53", "approx53(«x»)", "53-bit approximate display value"),
        O("approx113", "approx113(«x»)", "113-bit approximate display value"), O("to_exact", "to_exact(«x»)", "Display value to exact where allowed"),
        O("approx_add", "approx_add(«a», «b»)", "Adds two approximate numbers"), O("approx_less", "approx_less(«a», «b»)", "Compares approximate numbers"),
        O("approx_and", "approx_and(«a», «b»)", "Conjunction of ApproxBool"), O("approx_not", "approx_not(«a»)", "Negation of ApproxBool"),
        O("display_if", "display_if(«cond», «a», «b»)", "Conditional for display values"), O("assert", "assert(«cond»)", "Stops the run unless the condition holds"),
        O("to_f2", "to_f2(«n»)", "Reduces integer modulo 2"), O("to_f5", "to_f5(«n»)", "Reduces integer modulo 5"),
        O("residue", "residue(«f»)", "Integer residue of F2 or F5"), O("field_add", "field_add(«a», «b»)", "Addition in F2 or F5"),
        O("field_sub", "field_sub(«a», «b»)", "Subtraction in F2 or F5"), O("field_neg", "field_neg(«a»)", "Negation in F2 or F5"),
        O("field_mul", "field_mul(«a», «b»)", "Multiplication in F2 or F5"), O("field_inverse", "field_inverse(«a»)", "Inverse in F2 or F5"),
        O("rng_init", "rng_init(\"«name»\")", "Starts the generator of a named stream"), O("rng_draw", "rng_draw(«gen»)", "Draws next value from generator"),
        O("bytes", "bytes(\"«00»\")", "Captured literal bytes"), O("text_decode", "text_decode(«data»)", "Decodes UTF-8 bytes to text"),
        O("text_decode_hex", "text_decode_hex(\"«00»\")", "Decodes hex bytes to text"), O("word_stream", "word_stream(«packed», «chunk»)", "Streams a compressed word in chunks"),
        O("stream_digest", "stream_digest(«stream»)", "Digest of a word stream"), O("tag", "tag(\"«label»\")", "Tag literal"),
        O("colour", "colour(\"«token»\")", "Colour value from a theme token"), O("target", "target(\"«id»\")", "Target identifier value"),
        O("write_workspace", "write_workspace<«Nat»>(\"«key»\", «value»)", "Writes a workspace entry"), O("use_budget", "use_budget(«amount»)", "Takes an exact number as a budget"),
        O("used_steps", "used_steps()", "Steps spent so far"), O("unused_steps", "unused_steps()", "Remaining steps in budget"),
        O("budget_status", "budget_status()", "Current status of the budget"), O("declassified", "declassified<«Nat»>(\"«id»\")", "Reads the value of a named declassifier"),
        O("child", "child(record { steps = «8» }, fn() -> «Nat» { return «value»; }, fn(s: Status) -> «Nat» { return «fallback»; })", "Runs a bounded child scope"),
        O("receipt_id", "receipt_id(«receipt»)", "Identifier of a receipt"), O("receipt_base", "receipt_base(«receipt»)", "Base state digest of receipt"),
        O("receipt_effect", "receipt_effect(«receipt»)", "Effect summary of a receipt"), O("receipt_protection", "receipt_protection(«receipt»)", "Protection verdict of receipt"),
        O("receipt_end_state", "receipt_end_state(«receipt»)", "End state digest of receipt"), O("receipt_n", "receipt_n(«receipt»)", "Step count of a receipt"),
        O("receipt_error", "receipt_error(«receipt»)", "Error text of failed receipt"), O("ascending", "ascending", "Ascending collection order"),
        O("descending", "descending", "Descending collection order"),

        // Records and their fields.
        Rec("drawing", "record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = \"«piece»\", label = \"\", layout = \"xy\", link = \"\", radii = list<Nat>(), rows = «rows», size = \"\", status = \"\", v = 1, value = \"\", x = \"«piece»\", y = \"«position»\" }", "View record for publish_view (15 fields)", "cuts, edges, ink, kind (piece|cap|step|none), label, layout (xy|caps|table|puzzle), link, radii, rows, size, status, v, value, x, y"),
        Rec("record", "record { «field» = «value» }", "Constructs a record literal", "named fields: field = value, ..."),
        Rec("step", "record { kind = \"word\", moves = «word[1]», node = 0, orbit = 0, sign = 0 }", "Recipe step record (word or star)", "kind: Text, moves: Word, node: Nat, orbit: Nat, sign: Int"),
        Rec("lock", "record { kind = \"position\", labels = «labels», slots = «slots» }", "Captured protection lock record", "kind: Text, labels: List<Nat>, slots: List<Nat>"),
        Rec("customise.pair", "record { direction = \"«side»\", op = \"pair\", share_permille = 500, version = 1 }", "Stages main-view pair split", "op, direction (side|stacked), share_permille (200..800), version"),
        Rec("customise.density", "record { op = \"density\", preset = \"«default»\", version = 1 }", "Stages interface density", "op, preset (compact|default|comfortable), version"),
        Rec("customise.bind", "record { chord = \"«Ctrl+F10»\", context = \"global\", op = \"bind\", target = \"«row»\", version = 1 }", "Stages a key binding", "op, context, chord, target, version"),

        // Colours and inks (LOOKLAB_CHART_TOKENS + chart roles from host panels/record.rs).
        Ink("text", "Primary foreground ink"), Ink("text.dim", "Muted secondary ink"), Ink("text.primary", "Primary chart text ink"),
        Ink("text.secondary", "Secondary chart text ink"), Ink("text.disabled", "Disabled or missing ink"), Ink("border.subtle", "Subtle hairline ink"),
        Ink("border.strong", "Strong border or relation ink"), Ink("grid.line", "Chart gridline ink"), Ink("script.frame", "Script frame accent ink"),
        Ink("accent.base", "Theme base accent ink"), Ink("accent.strong", "Theme strong accent ink"),
        Ink("tint.jumble.height.2", "Jumble height 2 ink"), Ink("tint.jumble.height.4", "Jumble height 4 ink"),
        Ink("tint.jumble.height.6", "Jumble height 6 ink"), Ink("tint.jumble.height.above", "Jumble height above 6 ink"),
        Ink("tint.jumble.contact_class.1", "Contact class 1 ink"), Ink("tint.jumble.contact_class.2", "Contact class 2 ink"),
        Ink("tint.jumble.contact_class.3", "Contact class 3 ink"), Ink("tint.jumble.contact_class.4", "Contact class 4 ink"),
        Ink("tint.jumble.contact_class.5", "Contact class 5 ink"), Ink("tint.jumble.contact_class.6", "Contact class 6 ink"),
        Ink("tint.jumble.contact_class.overflow", "Contact class overflow ink"),
        Ink("sticker", "Chart role: sticker mark"), Ink("highlight", "Chart role: emphasised mark"),
        Ink("dim", "Chart role: muted mark"), Ink("missing", "Chart role: missing measurement"), Ink("relation", "Chart role: edge or link"),

        // Statements and top-level declarations.
        S("let", "let «name» = «value»;", "Binds a local immutable name"), S("return", "return «value»;", "Returns the block result"),
        S("match", "match «value» {\n    «true» => «result»;\n    _ => «other»;\n}", "Branches on constructors or values"),
        S("export command", "export command «name»() -> «Unit» effects [snapshot] {\n    return «()»;\n}", "Declares an exported runnable command"),
        S("export view", "export view «draw»() -> Unit effects [snapshot, view] {\n    return publish_view(«record»);\n}", "Declares an exported drawing view"),
        S("export fn", "export fn «name»(«x»: «Nat») -> «Nat» effects [] {\n    return «x»;\n}", "Declares an exported helper function"),
        S("fn", "fn «name»(«x»: «Nat») -> «Nat» effects [] {\n    return «x»;\n}", "Declares a private helper function"),
        S("import", "import «alias» \"«module»\";", "Imports a shipped or copied module"), S("edition", "edition \"6cs-1\";", "Declares script edition"),
        S("module", "module «name» requires [];", "Declares module name and capabilities"), S("word", "word[«1»]", "Standard puzzle literal word"),
        S("menu", "menu[«0:1»]", "Jumble literal menu word (cap:item)"), S("q5", "q5(«1/1», «0/1»)", "Exact Q(sqrt 5) literal"),
    });

    private static readonly Dictionary<string, RefEntry> ByName = All.GroupBy(e => e.Name, StringComparer.Ordinal).ToDictionary(g => g.Key, g => g.First(), StringComparer.Ordinal);

    public static string KindLabel(RefKind kind) => kind switch { RefKind.Fits => "fits", RefKind.Read => "read", RefKind.Operation => "operation", RefKind.Record => "record", RefKind.Ink => "ink", _ => "statement" };

    public static IReadOnlyList<(string Label, string Kind)> ParseCompletions(string? json)
    {
        if (string.IsNullOrWhiteSpace(json)) return Array.Empty<(string, string)>();
        try
        {
            using var doc = JsonDocument.Parse(json);
            return doc.RootElement.TryGetProperty("candidates", out var arr) && arr.ValueKind == JsonValueKind.Array
                ? arr.EnumerateArray().Select(c => (c.GetProperty("label").GetString() ?? "", c.TryGetProperty("kind", out var k) ? k.GetString() ?? "" : "")).Where(c => c.Item1.Length > 0).ToArray()
                : Array.Empty<(string, string)>();
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { return Array.Empty<(string, string)>(); }
    }

    /// <summary>The word that a choice completes, in scalars. It is the one that began before the caret: with the caret at its start every
    /// name fits there, and a choice goes in front of the word.</summary>
    public static (int Start, int End)? ParseReplace(string? json, int caret)
    {
        if (string.IsNullOrWhiteSpace(json)) return null;
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (doc.RootElement.TryGetProperty("replace", out var rep) && rep.ValueKind == JsonValueKind.Object && rep.GetProperty("start").GetInt32() is var start && start < caret)
                return (start, rep.GetProperty("end").GetInt32());
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException) { }
        return null;
    }

    /// <summary>What a name is that fits at the caret, by the library's word for it (c600-editor's CandidateKind).</summary>
    public static string KindWords(string kind) => kind switch
    {
        "local(let)" => "Name bound with let", "local(parameter)" or "local(closureparameter)" => "Parameter", "local(matchbinder)" => "Name bound by match",
        "local(generic)" => "Type parameter", "declaration" => "Function of this script", "import" => "Imported module", "member" => "Function of the imported module",
        "field" => "Field of the record", "type" => "Type", "effect" => "Effect", "capability" => "Capability", "order" => "Order", "keyword" => "Keyword",
        "builtin" => "Operation", _ => "Fits here",
    };

    /// <summary>Whether <paramref name="text"/> starts with a GLSL stage header (edition string; stage ... glsl;), matching c600-syntax's lex rule.</summary>
    public static bool IsGlslStage(string? text)
    {
        if (string.IsNullOrEmpty(text)) return false;
        const char Quote = '\u0022';
        var tokens = new List<(bool Id, bool Str, string Text)>();
        int i = 0, semis = 0;
        while (i < text.Length && semis < 2)
        {
            char c = text[i];
            if (c is ' ' or '\t' or '\r' or '\n') { i++; continue; }
            if (c == '#') { while (i < text.Length && text[i] != '\n') i++; continue; }
            if (c == Quote)
            {
                int start = i++;
                while (i < text.Length && text[i] != Quote && text[i] != '\n') { if (text[i] == '\\' && i + 1 < text.Length) i += 2; else i++; }
                if (i >= text.Length || text[i] != Quote) return false;
                tokens.Add((false, true, text[start..++i]));
                continue;
            }
            if (char.IsAsciiLetter(c) || c == '_')
            {
                int start = i++;
                while (i < text.Length && (char.IsAsciiLetterOrDigit(text[i]) || text[i] == '_')) i++;
                tokens.Add((true, false, text[start..i]));
                continue;
            }
            if (c == ';') semis++;
            tokens.Add((false, false, text[i..(i + 1)]));
            i++;
        }
        int n = tokens.Count;
        return semis == 2 && n > 5
            && tokens[0].Id && tokens[0].Text == "edition"
            && tokens[1].Str
            && tokens[2].Text == ";"
            && tokens[3].Id && tokens[3].Text == "stage"
            && tokens[n - 2].Id && tokens[n - 2].Text == "glsl"
            && tokens[n - 1].Text == ";";
    }

    public static IReadOnlyList<RefEntry> List(IReadOnlyList<(string Label, string Kind)> fits, string? query) => List(fits, query, false);

    public static IReadOnlyList<RefEntry> List(IReadOnlyList<(string Label, string Kind)> fits, string? query, bool glsl)
    {
        var entries = new List<RefEntry>(glsl ? fits.Count : fits.Count + All.Count);
        if (glsl)
        {
            foreach (var (label, kind) in fits.DistinctBy(fit => fit.Label))
                entries.Add(new RefEntry(label, RefKind.Fits, label, KindWords(kind)));
        }
        else
        {
            var formed = new HashSet<RefEntry>();
            // The script's own names may be those of forms, such as `lock` or `step`: only the language's words bring their form. Where an
            // operation fits, `fn` begins a closure and not a declaration.
            bool inside = fits.Any(fit => fit.Kind == "builtin");
            foreach (var (label, kind) in fits.DistinctBy(fit => fit.Label))
                if (kind is "builtin" or "keyword" or "order" && !(inside && label == "fn") && ByName.TryGetValue(label, out var known)) { formed.Add(known); entries.Add(known with { Kind = RefKind.Fits }); }
                else entries.Add(new RefEntry(label, RefKind.Fits, label, KindWords(kind)));
            entries.AddRange(All.Where(entry => !formed.Contains(entry)));
        }
        string[] terms = (query ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        return terms.Length == 0 ? entries : entries.Where(e => terms.All(t =>
            e.Name.Contains(t, StringComparison.OrdinalIgnoreCase) || e.Form.Contains(t, StringComparison.OrdinalIgnoreCase) ||
            e.Summary.Contains(t, StringComparison.OrdinalIgnoreCase) || KindLabel(e.Kind).Contains(t, StringComparison.OrdinalIgnoreCase) ||
            (e.Fields?.Contains(t, StringComparison.OrdinalIgnoreCase) == true))).ToArray();
    }
}

/// <summary>Q9.4: the names near each wrong one of a diagnosis. Each asks the library to read the text once more, so only the first few are asked.</summary>
internal static class WrongNames
{
    public const int Asks = 5;

    /// <param name="completeAt">The library's words at a place: at a word's start all that may stand there.</param>
    public static IReadOnlyList<(int Line, int Column, string Wrong, IReadOnlyList<string> Candidates)> Near(string diagnosis, Func<ulong, string?> completeAt)
    {
        var list = new List<(int, int, string, IReadOnlyList<string>)>();
        using var doc = JsonDocument.Parse(diagnosis);
        var wrong = doc.RootElement.GetProperty("diagnostics").EnumerateArray().Where(d => d.GetProperty("at").ValueKind == JsonValueKind.Object)
            .Select(d => (At: d.GetProperty("at"), Name: NameSuggestions.WrongName(d.GetProperty("summary").GetString()))).Where(one => one.Name != null);
        foreach (var (at, name) in wrong.Take(Asks))
        {
            if (completeAt(at.GetProperty("start").GetUInt64()) is not { } words) continue;
            var near = NameSuggestions.Nearest(name, ScriptReference.ParseCompletions(words).Select(c => c.Label));
            if (near.Count > 0) list.Add((at.GetProperty("line").GetInt32(), at.GetProperty("column").GetInt32(), name!, near));
        }
        return list;
    }
}

/// <summary>Q9.4: the key whose press the editor took. Its repeats and its release are taken too, whatever has the focus by then. A new
/// press is judged anew: the release of the one before was lost, as when another window came in front.</summary>
internal sealed class TakenKey
{
    private long? _held;

    public void Take(long key) => _held = key;

    /// <summary>Whether this belongs to the press that was taken.</summary>
    public bool Holds(long key, bool pressed, bool echo)
    {
        if (_held != key) return false;
        if (!pressed || !echo) _held = null;
        return !pressed || echo;
    }
}

/// <summary>Q9.4: axis-aligned rectangle in panel coordinates for testable popup placement.</summary>
internal readonly record struct BoxRect(float X, float Y, float Width, float Height);

/// <summary>Q9.4: places the F1 reference beside the caret line without ever covering that line.</summary>
internal static class LookupPlace
{
    public static BoxRect Place(BoxRect caret, float desiredW, float desiredH, float areaW, float areaH, float gap = 4f)
    {
        float w = Math.Max(1f, Math.Min(desiredW, areaW)), belowTop = caret.Y + caret.Height + gap;
        float belowRoom = Math.Max(0f, areaH - belowTop), aboveRoom = Math.Max(0f, caret.Y - gap);
        bool putBelow = belowRoom >= Math.Min(desiredH, 120f) || belowRoom >= aboveRoom;
        float h = Math.Max(1f, Math.Min(desiredH, putBelow ? belowRoom : aboveRoom));
        return new BoxRect(Math.Clamp(caret.X, 0f, Math.Max(0f, areaW - w)), putBelow ? belowTop : Math.Max(0f, caret.Y - gap - h), w, h);
    }
}

/// <summary>Q9.4: parsed insertion text and the first gap span to select after inserting.</summary>
internal readonly record struct InsertPlan(string Text, int GapStart, int GapLength);

/// <summary>Q9.4: strips «gap» markers from reference forms and computes selection bounds in scalar offsets.</summary>
internal static class LookupInsert
{
    public static InsertPlan Parse(string template)
    {
        var sb = new StringBuilder(template.Length); int gapStart = -1, gapLen = 0, openAt = -1;
        foreach (char c in template)
        {
            if (c == '«') { if (gapStart < 0) openAt = sb.Length; }
            else if (c == '»') { if (gapStart < 0 && openAt >= 0) { gapStart = openAt; gapLen = sb.Length - openAt; } }
            else sb.Append(c);
        }
        string text = sb.ToString();
        return gapStart >= 0 ? new InsertPlan(text, gapStart, gapLen) : new InsertPlan(text, text.Length, 0);
    }

    public static (string Result, int SelectStart, int SelectEnd) Apply(string text, int replaceStart, int replaceEnd, string template)
    {
        InsertPlan plan = Parse(template); int s = Math.Clamp(replaceStart, 0, text.Length), e = Math.Clamp(replaceEnd, s, text.Length);
        return (text[..s] + plan.Text + text[e..], s + plan.GapStart, s + plan.GapStart + plan.GapLength);
    }

    public static (int Line, int Column) LineCol(string text, int scalarOffset)
    {
        int line = 0, col = 0, seen = 0;
        foreach (Rune r in text.EnumerateRunes()) { if (seen >= scalarOffset) break; if (r.Value == '\n') { line++; col = 0; } else col++; seen++; }
        return (line, col);
    }
}

/// <summary>Q9.4: one match in a script for Find and Replace, with scalar offsets and 0-based line/column endpoints.</summary>
internal readonly record struct TextMatch(int Start, int End, int Line, int Column, int EndLine, int EndColumn);

/// <summary>Q9.4: pure find-next, find-previous, and single-step replace-all logic with match counts.</summary>
internal static class EditorSearch
{
    public static IReadOnlyList<TextMatch> FindAll(string text, string query)
    {
        if (string.IsNullOrEmpty(text) || string.IsNullOrEmpty(query)) return Array.Empty<TextMatch>();
        var matches = new List<TextMatch>(); int idx = 0, pos = 0, line = 0, col = 0, scalar = 0;
        void AdvanceTo(int target) { while (pos < target) { Rune.DecodeFromUtf16(text.AsSpan(pos), out Rune r, out int consumed); if (r.Value == '\n') { line++; col = 0; } else col++; pos += consumed; scalar++; } }
        while (idx <= text.Length - query.Length && (idx = text.IndexOf(query, idx, StringComparison.Ordinal)) >= 0)
        {
            AdvanceTo(idx); int sScalar = scalar, sLine = line, sCol = col;
            AdvanceTo(idx + query.Length); matches.Add(new TextMatch(sScalar, scalar, sLine, sCol, line, col)); idx += query.Length;
        }
        return matches;
    }

    public static int NextIndex(IReadOnlyList<TextMatch> matches, int caretOffset, bool forward)
    {
        if (matches.Count == 0) return -1;
        if (forward) { for (int i = 0; i < matches.Count; i++) if (matches[i].Start >= caretOffset) return i; return 0; }
        for (int i = matches.Count - 1; i >= 0; i--) if (matches[i].Start < caretOffset) return i;
        return matches.Count - 1;
    }

    /// <summary>The match that a step goes to, from the selection or the caret (<paramref name="at"/>). The match that is selected is
    /// where the step starts from; one that begins where it ends is the next.</summary>
    public static int Step(IReadOnlyList<TextMatch> matches, (int Start, int End) at, bool forward) =>
        NextIndex(matches, forward && matches.Any(match => (match.Start, match.End) == at) ? at.Start + 1 : at.Start, forward);

    public static (string Result, int Replaced) ReplaceAll(string text, string query, string replacement)
    {
        if (string.IsNullOrEmpty(text) || string.IsNullOrEmpty(query)) return (text, 0);
        var sb = new StringBuilder(text.Length); int idx = 0, count = 0;
        while (true)
        {
            int found = text.IndexOf(query, idx, StringComparison.Ordinal);
            if (found < 0) { sb.Append(text, idx, text.Length - idx); break; }
            sb.Append(text, idx, found - idx).Append(replacement); idx = found + query.Length; count++;
        }
        return (sb.ToString(), count);
    }

    public static string MatchCount(int currentIndex, int total, string query) => string.IsNullOrEmpty(query) ? string.Empty : total == 0 ? "0 places" : $"{Math.Clamp(currentIndex, 0, total - 1) + 1} of {total}";
    public static string ReplacedCount(int count) => count == 0 ? "no places replaced" : count == 1 ? "replaced 1 place" : $"replaced {count} places";
}

/// <summary>Q9.4: editor line-wrapping preferences (off by default for scripts, on for notes), stored in settings.json alongside OwnSettings.</summary>
internal sealed class EditorWrapSettings
{
    public const bool DefaultScriptWrap = false, DefaultNoteWrap = true;
    private const string Section = "editor", ScriptsKey = "wrap_scripts", NotesKey = "wrap_notes";
    private readonly string _path;
    public bool Scripts { get; private set; } = DefaultScriptWrap;
    public bool Notes { get; private set; } = DefaultNoteWrap;

    public EditorWrapSettings(string folder) { _path = Path.Combine(folder, OwnSettings.FileName); Load(); }

    public static bool IsNote(string? name) => !string.IsNullOrEmpty(name) && !name.EndsWith(".6cs", StringComparison.OrdinalIgnoreCase) &&
        (name.EndsWith(".md", StringComparison.OrdinalIgnoreCase) || name.EndsWith(".txt", StringComparison.OrdinalIgnoreCase) || name.EndsWith(".note", StringComparison.OrdinalIgnoreCase));

    public bool For(string? name) => IsNote(name) ? Notes : Scripts;
    public string? Set(string? name, bool wrap) { if (IsNote(name)) Notes = wrap; else Scripts = wrap; return Save(); }

    private void Load()
    {
        try
        {
            if (File.Exists(_path) && JsonNode.Parse(File.ReadAllText(_path)) is JsonObject root && root[Section] is JsonObject ed)
            {
                if (ed[ScriptsKey] is JsonValue sv && sv.TryGetValue(out bool s)) Scripts = s;
                if (ed[NotesKey] is JsonValue nv && nv.TryGetValue(out bool n)) Notes = n;
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException or ArgumentException) { }
    }

    private string? Save()
    {
        try
        {
            JsonObject root = File.Exists(_path) && JsonNode.Parse(File.ReadAllText(_path)) is JsonObject existing ? existing
                : new JsonObject { ["format"] = OwnSettings.Format, ["version"] = OwnSettings.Version, ["sound"] = new JsonObject { ["on"] = true, ["level"] = null, ["cues"] = new JsonObject() }, ["marks"] = new JsonObject() };
            var ed = root[Section] as JsonObject ?? new JsonObject();
            (ed[ScriptsKey], ed[NotesKey], root[Section]) = (Scripts, Notes, ed);
            Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
            string part = _path + ".part";
            using (var file = new FileStream(part, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                file.Write(Encoding.UTF8.GetBytes(root.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n"));
                file.Flush(true);
            }
            File.Move(part, _path, overwrite: true);
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException or ArgumentException) { return $"{OwnSettings.FileName} cannot be written"; }
    }
}
