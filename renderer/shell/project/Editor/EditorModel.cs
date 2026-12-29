using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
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
        Waits = "the script waits for your click: the views say for what", WaitsNoMore = "the script no longer waits for a click";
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

    public static string Of(string verdict, int mistakes, string names, bool ran) =>
        verdict != "checked" ? mistakes switch { 0 => verdict, 1 => "1 mistake", _ => $"{mistakes} mistakes" }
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
    public bool Here(string? script, string text) => _newest?.Of is not { } of || of.Script == script || of.Text == text;

    /// <summary>What the line says once a run of another script has ended: what it said, without that the run goes on.</summary>
    public static string Left(string line, string row) => line == EditorWords.Runs(row) ? string.Empty : line;

    /// <summary>Another session has none of these versions.</summary>
    public void Clear()
    {
        _versions.Clear();
        _newest = null;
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
/// or why the library could not read it at all.</summary>
internal sealed record TextFound(TextAsk Of, string Diagnosis, string? Checked = null, string? Refused = null, string? Completion = null, string? Failed = null);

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
    private TextAsk? _next;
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
                (ask, _next) = (next, null);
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
            lock (_gate)
            {
                _found.Add(found);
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
