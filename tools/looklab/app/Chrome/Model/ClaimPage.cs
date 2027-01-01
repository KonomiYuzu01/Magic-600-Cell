using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The round of the ADR changes, P9 (ADR-D02.44, .45, .46): the solver's own claims, their list and the page of each. The page is
// the engine's (rust/c600-research/src/claims.rs): the verdict, who started the check and what it read are its answer, and nothing
// here works one out, types one or keeps one for a text that it was not made for. What the solver types is kept per claim until it
// is saved. This file sends the rows of ClaimRows and no other, draws nothing, and knows no solve: a number that a claim is made of
// is given to it as words.

public static class ClaimRows
{
    public const string Make = "research.claim.make", Edit = "research.claim.edit", Read = ResearchRows.Claims, Check = ResearchRows.CheckRun, Reproduce = ResearchRows.Reproduce;
    public static readonly IReadOnlyList<string> All = Array.AsReadOnly(new[] { Make, Edit, Read, Check, Reproduce });
    // No shipped claim is of this stage, so research.claims answers with the solver's own alone (renderer/bridge/host/tests/research.rs).
    public const int NoStage = 99;
    public static string Record(string id) => "claim/" + id;
}

/// <summary>How a row that a claim sent ended: its answer, or why there is none. Earlier: the answer is of a state before.
/// Changed: the claim was written since the version that the row named.</summary>
public sealed record ClaimTold(JsonElement? Answer, string? Why = null, bool Stopped = false, bool Changed = false, bool Earlier = false)
{
    public const string RevisionChanged = "stale.revision_changed";
}

/// <summary>The research session behind the claims (ResearchDesk). One row at a time; each end comes once.</summary>
public interface IClaimHost
{
    string? Unavailable(string row);
    /// <summary>Null once the row is on its way, or why it is not. The arguments are made when it goes out.</summary>
    string? Send(string row, Func<object> args, Action<ClaimTold> told);
    /// <summary>Gives the session this PNG under its digest; null, or why not.</summary>
    string? Show(string digest, string file);
    /// <summary>Whether the session was given this picture since it was opened.</summary>
    bool Has(string digest);
    /// <summary>Asks at the next step whether the session has moved on, as after a script's own row.</summary>
    void Look();
    void Halt();
    string FileOf(string words);
    string NameNow(string name);
    string StartOf(string checker, string certificate);
}

// --- what a claim is ---------------------------------------------------------------------------------------------------

public sealed record ClaimTried(string Text, string? Run = null);
public sealed record ClaimPicture(string Digest, string Caption);

/// <summary>What the solver writes in a claim.</summary>
public sealed record ClaimText(string Sentence, IReadOnlyList<string> Assumes, IReadOnlyList<ClaimTried> Tried, IReadOnlyList<ClaimPicture> Pictures, IReadOnlyList<string> Links)
{
    public static ClaimText Of(string sentence) => new(sentence, [], [], [], []);
    /// <summary>Whether a check of one is a check of the other: the sentence and what it assumes.</summary>
    public bool Says(ClaimText other) => Sentence == other.Sentence && Assumes.SequenceEqual(other.Assumes);
    public bool Same(ClaimText other) => Says(other) && Tried.SequenceEqual(other.Tried) && Pictures.SequenceEqual(other.Pictures) && Links.SequenceEqual(other.Links);

    // The members that differ, as the rows take them. The engine wants a tried line's run named, null where there is none.
    internal SortedDictionary<string, object> Against(ClaimText was)
    {
        var edit = new SortedDictionary<string, object>(StringComparer.Ordinal);
        if (Sentence != was.Sentence) edit["sentence"] = Sentence;
        if (!Assumes.SequenceEqual(was.Assumes)) edit["assumes"] = Assumes;
        if (!Tried.SequenceEqual(was.Tried)) edit["tried"] = Tried.Select(line => new { text = line.Text, run = line.Run });
        if (!Pictures.SequenceEqual(was.Pictures)) edit["pictures"] = Pictures.Select(picture => new { digest = picture.Digest, caption = picture.Caption });
        if (!Links.SequenceEqual(was.Links)) edit["links"] = Links;
        return edit;
    }

    // This text on a newer one: what the solver did not touch since `was` is the newer one's.
    internal ClaimText On(ClaimText was, ClaimText newer) => new(Sentence == was.Sentence ? newer.Sentence : Sentence, Assumes.SequenceEqual(was.Assumes) ? newer.Assumes : Assumes,
        Tried.SequenceEqual(was.Tried) ? newer.Tried : Tried, Pictures.SequenceEqual(was.Pictures) ? newer.Pictures : Pictures, Links.SequenceEqual(was.Links) ? newer.Links : Links);
}

/// <summary>Where a claim came from. It is written once, when the claim is made: nothing here changes it.</summary>
public abstract record ClaimOrigin
{
    /// <summary>A file by its bare name and the digest of its bytes.</summary>
    public sealed record File(string Name, string Digest) : ClaimOrigin;
    /// <summary>A number of the solve: the digest of the state it was taken at, its turns and its step, and the picture beside it.</summary>
    public sealed record Solve(string Value, string State, long Turns, long Step, bool Jumble, string? Picture, long Taken) : ClaimOrigin;

    public static File Of(string file, ReadOnlySpan<byte> bytes) => new(file[(file.LastIndexOfAny(['/', '\\']) + 1)..], ClaimLimits.Digest(bytes));

    internal object Json => this switch
    {
        File file => new { from = "file", name = file.Name, digest = file.Digest },
        Solve at => new { from = "solve", value = at.Value, state = at.State, turns = at.Turns, step = at.Step, jumble = at.Jumble, picture = at.Picture, taken = at.Taken },
        _ => throw new InvalidOperationException(),
    };

    public string Words => this switch
    {
        File file => "from the file " + file.Name,
        Solve at => string.Create(CultureInfo.InvariantCulture, $"from the solve: {at.Value} · step {at.Step:N0} · {at.Turns:N0} turns · Jumble {(at.Jumble ? "on" : "off")} · {DateTimeOffset.FromUnixTimeSeconds(at.Taken).UtcDateTime:yyyy-MM-dd HH:mm} UTC"),
        _ => "",
    };
}

/// <summary>The engine's limits. A text over one is refused and never cut, and the words say how many are too many.</summary>
public static class ClaimLimits
{
    public const int Line = 500, Lines = 32, Pictures = 16, Links = 64, FileName = 255;
    public const long PictureBytes = 16L << 20;
    private static ReadOnlySpan<byte> Png => [0x89, (byte)'P', (byte)'N', (byte)'G', 0x0d, 0x0a, 0x1a, 0x0a];

    public static string Digest(ReadOnlySpan<byte> bytes) => Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();

    public static string? Refusal(ClaimText text) =>
        OfLine("The sentence", text.Sentence)
        ?? Many("assumptions", text.Assumes.Count, Lines) ?? Each("Assumption", text.Assumes)
        ?? Many("lines of what was tried", text.Tried.Count, Lines) ?? Each("What was tried, line", text.Tried.Select(line => line.Text))
        ?? Many("pictures", text.Pictures.Count, Pictures) ?? Each("The caption of picture", text.Pictures.Select(picture => picture.Caption))
        ?? Many("links", text.Links.Count, Links) ?? Each("Link", text.Links);

    public static string? Refusal(ClaimOrigin origin) => origin switch
    {
        ClaimOrigin.File file => file.Name.EnumerateRunes().Count() is > FileName and var count ? Over("The file's name", count, FileName) : null,
        ClaimOrigin.Solve at => OfLine("The number", at.Value),
        _ => null,
    };

    public static string? OfPicture(ReadOnlySpan<byte> bytes) => !bytes.StartsWith(Png) ? "it is no PNG picture"
        : bytes.Length > PictureBytes ? string.Create(CultureInfo.InvariantCulture, $"the picture has {bytes.Length:N0} bytes, {bytes.Length - PictureBytes:N0} too many") : null;

    private static string Over(string what, int count, int most) => string.Create(CultureInfo.InvariantCulture, $"{what} has {count:N0} characters, {count - most:N0} too many");
    private static string? Many(string what, int count, int most) => count > most ? string.Create(CultureInfo.InvariantCulture, $"{count} {what}, {count - most} too many") : null;
    private static string? Each(string what, IEnumerable<string> lines) => lines.Select((line, at) => OfLine($"{what} {at + 1}", line)).FirstOrDefault(why => why != null);

    // claims.rs, plain: 1 to 500 characters of Unicode, no control character and no line break, and something to see.
    private static string? OfLine(string what, string line)
    {
        int count = 0; bool seen = false;
        for (ReadOnlySpan<char> rest = line; rest.Length > 0; count++)
        {
            if (Rune.DecodeFromUtf16(rest, out Rune rune, out int used) != System.Buffers.OperationStatus.Done || Rune.IsControl(rune) || rune.Value is 0x2028 or 0x2029)
                return what + " has a line break or another character that cannot be written";
            seen |= !Rune.IsWhiteSpace(rune) && !Unseen(rune.Value);
            rest = rest[used..];
        }
        return count > Line ? Over(what, count, Line) : seen ? null : what + " is blank";
    }

    private static bool Unseen(int c) => c is 0xad or 0x34f or 0x61c or 0x115f or 0x1160 or 0x17b4 or 0x17b5 or 0x180e or 0x2800 or 0x3164 or 0xfeff or 0xffa0
        or (>= 0x200b and <= 0x200f) or (>= 0x202a and <= 0x202e) or (>= 0x2060 and <= 0x206f) or (>= 0xfe00 and <= 0xfe0f) or (>= 0xe0000 and <= 0xe0fff);
}

// --- what the engine says of one ---------------------------------------------------------------------------------------

public enum ClaimState { There, PutAway, Damaged }

/// <summary>What a row of the list and a page share. The verdict and its lines are the engine's.</summary>
public sealed record ClaimEntry(string Id, ClaimState State, string? Reason, long Revision, string Sentence, ResearchVerdict Verdict, string? Scope,
    IReadOnlyList<string> Lines, string? Start, string? StartedBy)
{
    // The words of ADR-D02.46 for the engine's verdict, or null where the claim is damaged and has none.
    public string? Line => State == ClaimState.Damaged ? null : ResearchWords.VerdictLine(Verdict, Scope ?? "");
    public IReadOnlyList<string> Why => State == ClaimState.Damaged ? [Reason!]
        : (Verdict.Kind == VerdictKind.NotChecked ? [] : ResearchWords.Expanded(Verdict)).Concat(Lines).ToArray();
}

public sealed record ClaimCheckRead(string Checker, string Certificate, bool Start);
/// <summary>What the check was about: its run, its input, and each check with its certificate.</summary>
public sealed record ClaimChecked(string Run, string? StartedBy, string Level, string Digest, IReadOnlyList<ClaimCheckRead> Checks);

/// <summary>A claim's page. Claims is the digest of the text that a check is started for. Run is the run that the record names,
/// whether or not it speaks for this text. The states stand in the order of the text's own lists.</summary>
public sealed record ClaimPage(ClaimEntry Entry, string Claims, ClaimText Text, ClaimOrigin? Origin, string? Run, ClaimChecked? Checked,
    IReadOnlyList<string> Links, IReadOnlyList<string?> Tried, IReadOnlyList<string> Pictures, string? OriginPicture)
{
    // claims.rs: the line of a run that this launch has not made. Reproduce makes it again.
    public const string OnlyRecorded = "The run is only a record of an earlier launch; it has to be reproduced first.";
    public bool Reproduces => Run != null && Entry.Lines.Contains(OnlyRecorded);
}

public static class ClaimReadings
{
    private const string RunName = ResearchModel.RunRef;

    /// <summary>The solver's own claims, or null from a host that has none yet. One that does not read is damaged, and hides no other.</summary>
    public static IReadOnlyList<ClaimEntry>? List(JsonElement answer) => !answer.TryGetProperty("own", out JsonElement own) ? null : own.EnumerateArray().Select(row =>
    {
        try { return Entry(row); }
        catch (Exception wrong) when (Unreadable(wrong))
        {
            string id = row.ValueKind == JsonValueKind.Object && row.TryGetProperty("id", out JsonElement named) && named.ValueKind == JsonValueKind.String ? named.GetString()! : "?";
            return new ClaimEntry(id, ClaimState.Damaged, "this window cannot read it", 0, "", new ResearchVerdict(VerdictKind.NotChecked), null, [], null, null);
        }
    }).ToArray();

    internal static bool Unreadable(Exception wrong) => wrong is FormatException or JsonException or InvalidOperationException or KeyNotFoundException or ArgumentException or OverflowException;

    public static ClaimEntry Entry(JsonElement row)
    {
        string id = J.Text(row, "id");
        ClaimState state = J.Text(row, "state") switch { "there" => ClaimState.There, "put_away" => ClaimState.PutAway, "damaged" => ClaimState.Damaged, _ => throw J.Error("state", "no state of a claim") };
        JsonElement verdict = row.GetProperty("verdict");
        string kind = J.Text(verdict, "kind");
        string? start = Text(row, "start"), by = Text(row, "started_by"), scope = Text(verdict, "scope");
        var said = new ResearchVerdict(kind switch
        {
            "pass" => VerdictKind.Pass, "fail" => VerdictKind.Fail, "not_applicable" => VerdictKind.NotApplicable, "cut_off" => VerdictKind.CutOff, "not_checked" => VerdictKind.NotChecked,
            _ => throw J.Error("verdict", "no kind of a verdict"),
        }, Text(verdict, "claim"), Text(verdict, "code"), Text(verdict, "reason") ?? (Text(verdict, "covered") is { } covered ? "covered " + covered : null));
        // A check that decided says what it covers, whether it read the start state and who started it; no other verdict says the first two.
        if (said.CountsAsCheck != (start != null) || said.CountsAsCheck && (scope == null || by == null) || start is not (null or "read" or "not read") || by is not (null or "solver" or "script")
            || state == ClaimState.Damaged && (said.Kind != VerdictKind.NotChecked || Text(row, "reason") == null)) throw J.Error(id, "the claim contradicts itself");
        return new(id, state, Text(row, "reason"), state == ClaimState.Damaged ? 0 : row.GetProperty("revision").GetInt64(), state == ClaimState.Damaged ? "" : J.Text(row, "sentence"), said, scope,
            Lines(verdict.GetProperty("lines")).Where(line => said.Kind != VerdictKind.CutOff || line != said.Reason).ToArray(), start, by);
    }

    /// <summary>The page of claim <paramref name="id"/>. A damaged one has its reason and nothing else.</summary>
    public static ClaimPage Page(JsonElement answer, string id)
    {
        ClaimEntry entry = Entry(answer);
        if (entry.Id != id) throw J.Error("id", "the page is of another claim");
        if (entry.State == ClaimState.Damaged) return new(entry, "", ClaimText.Of(""), null, null, null, [], [], [], null);
        JsonElement record = answer.GetProperty("record"), check = record.GetProperty("check"), about = answer.GetProperty("checked"), origin = record.GetProperty("origin");
        var text = new ClaimText(J.Text(record, "sentence"), Lines(record.GetProperty("assumes")), record.GetProperty("tried").EnumerateArray().Select(line => new ClaimTried(J.Text(line, "text"), Text(line, "run"))).ToArray(),
            record.GetProperty("pictures").EnumerateArray().Select(picture => new ClaimPicture(J.Text(picture, "digest"), J.Text(picture, "caption"))).ToArray(), Lines(record.GetProperty("links")));
        var links = answer.GetProperty("links").EnumerateArray().Select(link => (Link: J.Text(link, "link"), State: J.Text(link, "state"))).ToArray();
        string?[] tried = answer.GetProperty("tried").EnumerateArray().Select(state => state.GetString()).ToArray();
        string[] pictures = Lines(answer.GetProperty("pictures"));
        ClaimChecked? made = about.ValueKind == JsonValueKind.Null ? null : new(J.Text(about, "run"), Text(about, "started_by"), J.Text(about.GetProperty("input"), "level"), J.Text(about.GetProperty("input"), "digest"),
            about.GetProperty("checks").EnumerateArray().Select(one => new ClaimCheckRead(J.Text(one, "checker"), J.Text(one, "certificate"), Text(one, "start") != null)).ToArray());
        string? run = Text(check, "run");
        if (text.Sentence != entry.Sentence || !links.Select(link => link.Link).SequenceEqual(text.Links) || tried.Length != text.Tried.Count || pictures.Length != text.Pictures.Count
            || entry.Verdict.CountsAsCheck && made == null || made != null && (made.Run != run || made.StartedBy != entry.StartedBy)) throw J.Error(id, "the page contradicts itself");
        return new(entry, J.Text(answer, "claims"), text, Origin(origin), run, made, links.Select(link => link.State).ToArray(), tried, pictures, Text(answer, "origin_picture"));
    }

    private static ClaimOrigin? Origin(JsonElement origin) => origin.ValueKind == JsonValueKind.Null ? null : J.Text(origin, "from") switch
    {
        "file" => new ClaimOrigin.File(J.Text(origin, "name"), J.Text(origin, "digest")),
        "solve" => new ClaimOrigin.Solve(J.Text(origin, "value"), J.Text(origin, "state"), origin.GetProperty("turns").GetInt64(), origin.GetProperty("step").GetInt64(), origin.GetProperty("jumble").GetBoolean(),
            Text(origin, "picture"), origin.GetProperty("taken").GetInt64()),
        _ => throw J.Error("origin", "no place that a claim comes from"),
    };

    private static string[] Lines(JsonElement list) => list.EnumerateArray().Select(line => line.GetString() ?? throw J.Error("lines", "a line is no text")).ToArray();
    internal static string? Text(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement value) && value.ValueKind != JsonValueKind.Null ? value.GetString() : null;
    /// <summary>The digest of a run's name.</summary>
    public static string Bare(string run) => run.StartsWith(RunName, StringComparison.Ordinal) ? run[RunName.Length..] : run;
}

public static class ClaimWords
{
    public const string NotYet = "not known yet", Running = "a check is running", RunningEarlier = "a check of the earlier text is running", NoClaims = "no claims yet", NothingTyped = "nothing to save",
        BeingSaved = "it is being saved", SaveFirst = "save the text first: a check is made of the saved text", OfSaved = "of the saved text, not of what is typed", NoText = "a damaged claim stays as it is",
        NotRead = "its page is not read yet", Missing = "the picture is missing", NoPicture = "no picture was taken", OtherState = "this digest is not that of the state the number was taken at",
        TextChanged = "The text was changed while the check ran, so it is no check of this text. Start it again.", LaterCheck = "a check that was started later stands", OfAnother = "the run is of another claim";

    /// <summary>Who started the check: always said, by name where the window knows the script's. Only a check that decided has checked
    /// the claim; any other was started.</summary>
    public static string? By(ClaimEntry? entry, string? script) => entry?.StartedBy is not { } by ? null
        : (entry.Verdict.CountsAsCheck ? "checked by " : "started by ") + (by == "solver" ? "you" : script == null ? "a script" : "the script " + script);
    public static string? Start(string? start) => start == null ? null : "start state: " + start;
    public static string State(string what, string? state) => state switch { null or "there" => what, "put_away" => what + ": put away", _ => $"{what}: {state}" };
    public static string Newer(string id, long now, long typed) => string.Create(CultureInfo.InvariantCulture, $"{id} is at revision {now} by now; what you typed is on revision {typed}");
}

// --- what the window shows ---------------------------------------------------------------------------------------------

/// <summary>What the solver typed in a claim: the text, the saved one that it began with and its revision, 0 for a claim that is not
/// made yet.</summary>
public sealed class ClaimTyping
{
    internal ClaimText Text = ClaimText.Of(""), Was = ClaimText.Of("");
    internal long Base;
    internal ClaimOrigin? Origin;
    // On its way to the session; and the revision that it was saved as, until the page of that revision is there.
    internal ClaimText? Sent;
    internal long? Saved;
    // It was sent, and nobody has read how that ended: the session may have it.
    internal bool Doubt;
}

/// <summary>What a check takes, as the solver types it (the fields of LiveResearch).</summary>
public sealed record ClaimForm(string Checker, string Certificate, string Inputs, string Level, string Digest, string Puzzle)
{
    public static readonly ClaimForm Empty = new("", "", "", "poses", "", "jumbling");
    internal IEnumerable<(string Role, string File)> Files => Inputs.Split(',', StringSplitOptions.RemoveEmptyEntries).Select(pair => pair.Split('=', 2)).Select(pair => (pair[0].Trim(), pair.Length == 2 ? pair[1].Trim() : ""));
    public string? Refusal => new[] { (Checker, "checker"), (Certificate, "certificate"), (Digest, "digest"), (Level, "level"), (Puzzle, "puzzle") }.FirstOrDefault(one => one.Item1.Trim().Length == 0).Item2 is { } missing ? "fill in " + missing
        : Files.FirstOrDefault(one => one.File.Length == 0 || one.Role.Length == 0).Role is { } role ? $"Inputs: name a file for {role}" : null;
}

public enum ClaimLineKind { Claim, Away, Note }

/// <summary>A line of the list. Verdict, Start and By are of the saved text; Marks says what else is so: a check that runs, a text
/// that is not saved, an earlier state.</summary>
public sealed record ClaimLine(ClaimLineKind Kind, string Id, string Words, string? Verdict = null, string? Start = null, string? By = null, IReadOnlyList<string>? Marks = null, bool Chosen = false, bool Damaged = false);

/// <summary>A control of the page, with the reason where it cannot run now.</summary>
public sealed record ClaimAct(string Label, string Act, string? Why = null);

/// <summary>All that the page shows of one claim.</summary>
public sealed record ClaimSheet(string Id, string Title, ClaimText? Text, bool Typed, IReadOnlyList<string> Notes, string? Verdict, string? VerdictOf, string? Start, string? By, string? Running,
    IReadOnlyList<string> Why, IReadOnlyList<string> Checked, IReadOnlyList<string> Tried, IReadOnlyList<string> Links, IReadOnlyList<string> Pictures, string? Origin, string? OriginPicture, IReadOnlyList<ClaimAct> Acts)
{
    // Every word of the page, for a reader of the screen and for the tests.
    public IEnumerable<string> Words => new[] { Title, Text?.Sentence, Verdict, VerdictOf, Start, By, Running, Origin, OriginPicture }.OfType<string>().Concat(Notes).Concat(Why).Concat(Checked).Concat(Tried).Concat(Links).Concat(Pictures)
        .Concat(Acts.SelectMany(act => new[] { act.Label, act.Why ?? "" }));
}

/// <summary>The claims of one opening of the research session: the list, the page of the chosen one, what is typed in each and the
/// checks that run. Nothing is asked while neither is shown; what the solver sent goes on to its end.</summary>
public sealed class ClaimPages
{
    public const string SaveAct = "save", CheckAct = "check", StopAct = "stop", PictureAct = "picture", AwayAct = "away", BackAct = "back", ReproduceAct = "reproduce", DropAct = "drop", OverAct = "over";
    /// <summary>How often the session is asked whether a script moved it on, in seconds.</summary>
    public const double Look = 1;
    private const int Tries = 3;

    // One answer that the window holds: due until it is asked for, asked until it is there.
    private sealed class Held<T> where T : class { public T? Is; public string? Why; public bool Due = true, Asked; }
    private sealed record Write(string Id, string Row, Func<object> Args, Action<ClaimTold> Told);
    // A check that runs: its claim and the digest of the text that it was started for.
    private sealed record Running(int Number, string Id, string Claims);

    private readonly IClaimHost host;
    private readonly Held<IReadOnlyList<ClaimEntry>> list = new();
    private readonly Dictionary<string, Held<ClaimPage>> pages = new(StringComparer.Ordinal);
    private readonly Dictionary<string, ClaimTyping> typing = new(StringComparer.Ordinal);
    private readonly Dictionary<string, ClaimForm> forms = new(StringComparer.Ordinal);
    private readonly Dictionary<string, long> versions = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> said = new(StringComparer.Ordinal), scripts = new(StringComparer.Ordinal);
    private readonly Dictionary<string, int> attached = new(StringComparer.Ordinal);
    private readonly List<Write> writes = new();
    private readonly HashSet<string> writing = new(StringComparer.Ordinal);
    private readonly List<Running> checks = new();
    private string? at;
    private bool shown, unbuilt;
    private double look;
    private int fresh, started;

    /// <summary><paramref name="unsaved"/> is what an earlier opening of the same folder left (<see cref="Unsaved"/>).</summary>
    public ClaimPages(IClaimHost host, IReadOnlyDictionary<string, ClaimTyping>? unsaved = null)
    {
        this.host = host;
        foreach (var (id, text) in unsaved ?? new Dictionary<string, ClaimTyping>()) typing[id] = text;
        fresh = typing.Keys.Where(IsNew).Select(id => int.Parse(id[4..], CultureInfo.InvariantCulture)).DefaultIfEmpty(0).Max();
    }

    public event Action? Changed;
    /// <summary>The claim whose page is open, or null.</summary>
    public string? Current { get; private set; }
    /// <summary>What the solver looks for in the list, over the sentence and the number.</summary>
    public string Search { get; private set; } = "";
    /// <summary>Whether the claims that were put away are listed under their line.</summary>
    public bool AwayOpen { get; private set; }

    // --- the readings --------------------------------------------------------------------------------------------------

    public void Shown(bool now) => shown = now;

    /// <summary>The session's state as its status says it: what was read at another one is of an earlier state from here on.</summary>
    public void Moved(string state) { if (at == state) return; at = state; Due(); Raise(); }

    private void Due() { list.Due = true; foreach (var page in pages.Values) page.Due = true; }

    /// <summary>One step of the window. It asks for the list and the open page where they are shown and not of now.</summary>
    public void Step(double seconds)
    {
        if (!shown) return;
        if (seconds >= look) { look = seconds + Look; host.Look(); }
        if (list is { Due: true, Asked: false }) Ask(list, () => new { stage = ClaimRows.NoStage }, answer =>
        {
            IReadOnlyList<ClaimEntry>? own = ClaimReadings.List(answer);
            unbuilt = own == null;
            foreach (ClaimEntry entry in own ?? []) if (entry.State != ClaimState.Damaged) versions[entry.Id] = entry.Revision;
            return own ?? [];
        });
        if (Current is { } id && !IsNew(id) && pages.TryGetValue(id, out var page) && page is { Due: true, Asked: false }) Page(id, page);
    }

    private void Page(string id, Held<ClaimPage> held, Action<bool>? then = null) => Ask(held, () => new { group = ClaimRows.Record(id) }, answer =>
    {
        ClaimPage page = ClaimReadings.Page(answer, id);
        if (page.Entry.State != ClaimState.Damaged) versions[id] = page.Entry.Revision;
        // The page has the text that was saved by now, so what was typed has gone into it.
        if (typing.TryGetValue(id, out var typed) && typed.Saved <= page.Entry.Revision) typing.Remove(id);
        return page;
    }, then);

    // Asks once, and shows the older answer till the next one is there. A refusal is said and not asked again by itself: the next
    // change of the session, or a press, asks anew.
    private void Ask<T>(Held<T> held, Func<object> args, Func<JsonElement, T> read, Action<bool>? then = null) where T : class
    {
        (held.Due, held.Asked) = (false, true);
        void Told(ClaimTold told)
        {
            held.Asked = false; bool taken = false;
            if (told.Answer is { } answer)
            {
                try { (held.Is, held.Why) = (read(answer), null); held.Due |= told.Earlier; taken = true; }
                catch (Exception wrong) when (ClaimReadings.Unreadable(wrong)) { held.Why = "the answer does not read"; }
            }
            // A Stop was for what ran: the reading that waited behind it is asked for again.
            else if (told.Stopped) held.Due = true;
            else held.Why = RowWords.Plain(told.Why);
            Raise();
            then?.Invoke(taken);
        }
        if (host.Send(ClaimRows.Read, args, Told) is { } why) Told(new ClaimTold(null, why));
    }

    // --- the list -----------------------------------------------------------------------------------------------------

    /// <summary>Why the list is not there, or that it is of an earlier state; null when it stands.</summary>
    public string? Note => unbuilt ? RowWords.NotBuilt : list.Why is { } why ? "not read: " + why : list.Is == null ? ClaimWords.NotYet : list.Due || list.Asked ? ResearchWords.Earlier : null;

    /// <summary>The claims that are not made yet, then those of the session by their number, the damaged among them, and one line for
    /// those that were put away, which opens them.</summary>
    public IReadOnlyList<ClaimLine> Lines()
    {
        var lines = new List<ClaimLine>();
        bool Fits(string id, string words) => Search.Length == 0 || id.Equals(Search, StringComparison.OrdinalIgnoreCase) || words.Contains(Search, StringComparison.OrdinalIgnoreCase);
        foreach (var (id, typed) in typing.Where(one => IsNew(one.Key) && Fits(one.Key, one.Value.Text.Sentence)).OrderBy(one => one.Key.Length).ThenBy(one => one.Key, StringComparer.Ordinal))
            lines.Add(new(ClaimLineKind.Claim, id, typed.Text.Sentence.Length == 0 ? "New claim" : typed.Text.Sentence, Marks: ["not saved"], Chosen: id == Current));
        if (list.Is is not { } entries) return lines;
        ClaimLine Line(ClaimEntry entry)
        {
            var marks = new List<string>();
            if (RunningOf(entry.Id) is { } running) marks.Add(running);
            if (Typed(entry.Id)) marks.Add("not saved");
            if (entry.State == ClaimState.PutAway) marks.Add("put away");
            bool damaged = entry.State == ClaimState.Damaged;
            return new(ClaimLineKind.Claim, entry.Id, damaged ? $"{entry.Id} is damaged: {entry.Reason}" : entry.Sentence, entry.Line, ClaimWords.Start(entry.Start), ClaimWords.By(entry, ScriptOf(entry.Id)), marks, entry.Id == Current, damaged);
        }
        ClaimEntry[] found = entries.Where(entry => Fits(entry.Id, entry.State == ClaimState.Damaged ? entry.Reason! : entry.Sentence)).ToArray(), away = found.Where(entry => entry.State == ClaimState.PutAway).ToArray();
        lines.AddRange(found.Where(entry => entry.State != ClaimState.PutAway).Select(Line));
        if (away.Length > 0) lines.Add(new(ClaimLineKind.Away, "", $"put away · {away.Length}"));
        if (AwayOpen) lines.AddRange(away.Select(Line));
        if (lines.Count == 0 && Note == null) lines.Add(new(ClaimLineKind.Note, "", entries.Count == 0 ? ClaimWords.NoClaims : $"no claim has \"{Search}\""));
        return lines;
    }

    public void Find(string? words) { if (Search == (words ?? "").Trim()) return; Search = (words ?? "").Trim(); Raise(); }
    public void ToggleAway() { AwayOpen = !AwayOpen; Raise(); }

    /// <summary>Opens the page of a claim. What is typed in the one before stays there.</summary>
    public void Open(string? id)
    {
        if (id != null && !IsNew(id) && !pages.ContainsKey(id)) pages[id] = new();
        // A page that could not be read is asked for once more.
        if (id != null && pages.TryGetValue(id, out var page) && page.Why != null) page.Due = true;
        Current = id == null || !IsNew(id) || typing.ContainsKey(id) ? id : null;
        Raise();
    }

    // --- the page -----------------------------------------------------------------------------------------------------

    private static bool IsNew(string id) => id.StartsWith("new ", StringComparison.Ordinal);
    private ClaimPage? Read(string id) => pages.TryGetValue(id, out var page) ? page.Is : null;
    private bool Typed(string id) => typing.TryGetValue(id, out var typed) && typed.Saved == null;
    private string? ScriptOf(string id) => pages.TryGetValue(id, out var page) && page is { Due: false, Asked: false, Is.Checked.Run: var run } ? scripts.GetValueOrDefault(ClaimReadings.Bare(run)) : null;
    /// <summary>The text of a claim as the window shows it: what is typed, or what is saved; null where neither is there.</summary>
    public ClaimText? Text(string id) => typing.TryGetValue(id, out var typed) ? typed.Text : Read(id) is { Entry.State: not ClaimState.Damaged } page ? page.Text : null;
    private string? RunningOf(string id) => checks.LastOrDefault(check => check.Id == id) is not { } check ? null : Read(id) is { } page && page.Claims != check.Claims ? ClaimWords.RunningEarlier : ClaimWords.Running;

    /// <summary>The script that started this run, which the engine does not name: it says only that a script did.</summary>
    public void Name(string run, string script) { scripts[ClaimReadings.Bare(run)] = script; Raise(); }

    public ClaimSheet? Sheet() => Current is { } id ? Sheet(id) : null;
    public ClaimSheet Sheet(string id)
    {
        Held<ClaimPage>? held = pages.GetValueOrDefault(id); ClaimPage? page = held?.Is; ClaimText? text = Text(id);
        bool isNew = IsNew(id), damaged = page?.Entry.State == ClaimState.Damaged, typed = Typed(id);
        ClaimTyping? own = typing.GetValueOrDefault(id);
        var notes = new List<string>();
        if (!isNew && held?.Why is { } wrong) notes.Add("not read: " + wrong);
        else if (!isNew && page == null) notes.Add(ClaimWords.NotYet);
        else if (!isNew && (held!.Due || held.Asked)) notes.Add(ResearchWords.Earlier);
        if (damaged) notes.Add($"{id} is damaged");
        if (page?.Entry.State == ClaimState.PutAway) notes.Add("put away");
        if (!isNew && typed && page is { } newer && newer.Entry.Revision > own!.Base && own.Sent == null) notes.Add(ClaimWords.Newer(id, newer.Entry.Revision, own.Base));
        if (said.TryGetValue(id, out string? words)) notes.Add(words);
        // The verdict is of the saved text. Beside another one it says so, and a page from before a save says none.
        bool waits = own?.Saved != null && page != null && !own.Text.Says(page.Text);
        ClaimEntry? entry = damaged || waits ? null : page?.Entry;
        ClaimOrigin? origin = isNew ? own?.Origin : page?.Origin;
        string? taken = page?.OriginPicture;
        return new(id, isNew ? "New claim" : id, text, typed, notes, waits ? ClaimWords.NotYet : entry?.Line, entry != null && typed && !own!.Text.Says(page!.Text) ? ClaimWords.OfSaved : null,
            ClaimWords.Start(entry?.Start), ClaimWords.By(entry, ScriptOf(id)), RunningOf(id), damaged ? page!.Entry.Why : entry?.Why ?? [], entry == null ? [] : About(page!.Checked),
            Beside(text?.Tried.Select(line => line.Text), page?.Text.Tried.Select(line => line.Text), page?.Tried), Beside(text?.Links, page?.Text.Links, page?.Links),
            Beside(text?.Pictures.Select(picture => picture.Caption), page?.Text.Pictures.Select(picture => picture.Caption), page?.Pictures.Select(state => state == "there" ? null : ClaimWords.Missing).ToArray()),
            origin?.Words, origin is ClaimOrigin.Solve from ? from.Picture == null ? ClaimWords.NoPicture : taken == "missing" ? ClaimWords.Missing : null : null, Acts(id, page));
    }

    // Each line with the state that the page gives the saved one in its place; a line that was typed since has none yet.
    private static IReadOnlyList<string> Beside(IEnumerable<string>? lines, IEnumerable<string>? saved, IReadOnlyList<string?>? states)
    {
        string[] had = (saved ?? []).ToArray();
        return (lines ?? []).Select((line, i) => Array.IndexOf(had, line) is >= 0 and var first && states != null ? ClaimWords.State(line, states[i < had.Length && had[i] == line ? i : first]) : line).ToArray();
    }

    private static IReadOnlyList<string> About(ClaimChecked? made) => made == null ? []
        : new[] { $"input: {made.Level} · {made.Digest}" }.Concat(made.Checks.Select(check => $"{check.Checker} · {check.Certificate} · {(check.Start ? "read the start state" : "did not read the start state")}")).ToArray();

    private IReadOnlyList<ClaimAct> Acts(string id, ClaimPage? page)
    {
        var acts = new List<ClaimAct>();
        if (page?.Entry.State == ClaimState.Damaged) { if (Typed(id)) acts.Add(new("Drop text", DropAct)); return acts; }
        acts.Add(new("Save", SaveAct, SaveRefusal(id)));
        if (IsNew(id)) { acts.Add(new("Add picture", PictureAct)); acts.Add(new("Drop", DropAct)); return acts; }
        if (page != null && Typed(id) && page.Entry.Revision > typing[id].Base) acts.Add(new("Save over", OverAct, SaveRefusal(id)));
        if (Typed(id)) acts.Add(new("Drop text", DropAct));
        acts.Add(new("Add picture", PictureAct, page == null ? ClaimWords.NotRead : null));
        acts.Add(new("Check", CheckAct, CheckRefusal(id)));
        if (checks.Any(check => check.Id == id)) acts.Add(new("Stop", StopAct));
        if (page?.Reproduces == true) acts.Add(new("Reproduce", ReproduceAct, host.Unavailable(ClaimRows.Reproduce)));
        acts.Add(page?.Entry.State == ClaimState.PutAway ? new("Bring back", BackAct, host.Unavailable(ClaimRows.Edit)) : new("Put away", AwayAct, page == null ? ClaimWords.NotRead : host.Unavailable(ClaimRows.Edit)));
        return acts;
    }

    // --- typing and saving --------------------------------------------------------------------------------------------

    /// <summary>What was typed and is not saved, by claim. An opening leaves it to the next one of the same folder; the window asks
    /// before it ends while there is any.</summary>
    public IReadOnlyDictionary<string, ClaimTyping> Unsaved()
    {
        // A save whose end nobody has read may be written. The reading of its end takes the doubt away, also when it comes now.
        foreach (ClaimTyping typed in typing.Values) { typed.Doubt |= typed.Sent != null; typed.Sent = null; }
        return NotSavedYet;
    }
    /// <summary>The same without a word about a save that is on its way: a look at it changes nothing.</summary>
    public IReadOnlyDictionary<string, ClaimTyping> NotSavedYet => typing.Where(one => one.Value.Saved == null).ToDictionary(one => one.Key, one => one.Value, StringComparer.Ordinal);
    public IReadOnlyList<string> UnsavedIds => NotSavedYet.Keys.ToArray();
    /// <summary>The pictures that only the unsaved texts name: the session has them once it is given them.</summary>
    public IReadOnlyList<string> UnsavedPictures => typing.Values.Where(typed => typed.Saved == null).SelectMany(typed => New(typed).Select(picture => picture.Digest).Concat(typed.Origin is ClaimOrigin.Solve { Picture: { } view } ? [view] : [])).Distinct().ToArray();
    private static IEnumerable<ClaimPicture> New(ClaimTyping typed) => typed.Text.Pictures.Where(picture => typed.Was.Pictures.All(had => had.Digest != picture.Digest));

    /// <summary>A claim that is not made yet: by hand, from a file or from a number, whose words may stand in it already. It is made
    /// when the solver saves it.</summary>
    public string New(UserEvent asked, string sentence = "", ClaimOrigin? origin = null)
    {
        ArgumentNullException.ThrowIfNull(asked);
        string id = "new " + ++fresh;
        typing[id] = new ClaimTyping { Text = ClaimText.Of(sentence), Origin = origin };
        Current = id; Raise();
        return id;
    }

    /// <summary>What the solver typed in this claim, and in no other: the field gives the claim that it is of. Null, or why not.</summary>
    public string? Type(string id, ClaimText text)
    {
        if (typing.TryGetValue(id, out var typed))
        {
            if (typed.Saved != null) (typed.Was, typed.Saved) = (typed.Text, null);
            typed.Text = text;
            // Typed back to what is saved: nothing is left to save, and the page has the text, or will have it.
            if (!IsNew(id) && typed.Sent == null && text.Same(typed.Was)) { if (Read(id)?.Entry.Revision >= typed.Base) typing.Remove(id); else typed.Saved = typed.Base; }
        }
        else if (Read(id) is not { } page) return IsNew(id) ? "it is not there" : ClaimWords.NotRead;
        else if (page.Entry.State == ClaimState.Damaged) return ClaimWords.NoText;
        else if (!text.Same(page.Text)) typing[id] = new ClaimTyping { Text = text, Was = page.Text, Base = page.Entry.Revision };
        said.Remove(id); Raise();
        return null;
    }

    /// <summary>One more line of what was tried, with its run where there is one: a run that was started elsewhere counts only here.</summary>
    public string? Try(string id, string words, string? run, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        return Text(id) is not { } text ? ClaimWords.NotRead : Type(id, text with { Tried = [.. text.Tried, new(words, run == null ? null : ResearchModel.RunRef + ClaimReadings.Bare(run))] });
    }

    /// <summary>Puts a PNG into the claim. The session has it before the claim is saved, and the claim names it only then.</summary>
    public string? AddPicture(string id, string file, ReadOnlySpan<byte> bytes, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (Text(id) is not { } text) return Say(id, ClaimWords.NotRead);
        if (ClaimLimits.OfPicture(bytes) is { } wrong) return Say(id, wrong);
        string digest = ClaimLimits.Digest(bytes), name = file[(file.LastIndexOfAny(['/', '\\']) + 1)..];
        // One that the claim names is taken again where the session has it no more: after another opening, or when its file is gone.
        bool named = text.Pictures.Any(picture => picture.Digest == digest);
        if (named && (host.Has(digest) || There(id, digest))) return Say(id, "the claim has this picture already");
        if (!named && text.Pictures.Count >= ClaimLimits.Pictures) return Say(id, $"{text.Pictures.Count + 1} pictures, 1 too many");
        if (host.Show(digest, file) is { } why) return Say(id, RowWords.Plain(why)!);
        if (named) { said.Remove(id); if (Of(id, digest) is { }) said[id] = "the picture goes back with the claim's other changes"; Raise(); return null; }
        return Type(id, text with { Pictures = [.. text.Pictures, new(digest, name)] });
    }

    // What the page says of this picture of the saved text, or null where the saved text does not name it.
    private string? Of(string id, string digest) => Read(id) is { } page ? page.Text.Pictures.Zip(page.Pictures).Where(one => one.First.Digest == digest).Select(one => one.Second).FirstOrDefault() : null;
    private bool There(string id, string digest) => Of(id, digest) == "there";

    private string? SaveRefusal(string id) => !Typed(id) ? ClaimWords.NothingTyped : typing[id] is var typed && typed.Sent != null ? ClaimWords.BeingSaved : unbuilt ? RowWords.NotBuilt
        : ClaimLimits.Refusal(typed.Text) ?? (typed.Origin is { } origin ? ClaimLimits.Refusal(origin) : null) ?? host.Unavailable(IsNew(id) ? ClaimRows.Make : ClaimRows.Edit);

    /// <summary>Saves what is typed in this claim: one edit, of the revision that it was typed on. A refusal keeps the text.</summary>
    public string? Save(string id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (SaveRefusal(id) is { } why) return Say(id, why);
        ClaimTyping typed = typing[id]; ClaimText text = typed.Text;
        if (typed.Doubt && IsNew(id))
        {
            if (list is not { Is: { } there, Due: false, Asked: false }) return Say(id, ClaimWords.NotRead);
            typed.Doubt = false;
            if (there.FirstOrDefault(entry => entry.State != ClaimState.Damaged && entry.Sentence == text.Sentence) is { } same) return Say(id, $"{same.Id} has this sentence: press Save again for another claim");
        }
        typed.Sent = text; said.Remove(id);
        if (IsNew(id)) Send(new(id, ClaimRows.Make, () => typed.Origin is { } origin ? new { claim = text.Against(ClaimText.Of("")), origin = origin.Json } : new { claim = text.Against(ClaimText.Of("")) }, told => Made(id, typed, text, told)));
        else Send(new(id, ClaimRows.Edit, () => Edit(id, typed.Base, text.Against(typed.Was)), told =>
        {
            typed.Sent = null;
            if (Version(id, told) is not { } version) { Say(id, "not saved: " + NotSaved(typed, told)); return; }
            (typed.Was, typed.Base) = (text, version);
            if (typed.Text.Same(text)) typed.Saved = version;
            Raise();
        }));
        Raise();
        return null;
    }

    /// <summary>Saves the typed text over the newer revision that the page shows: what the solver did not touch stays the newer one's.</summary>
    public string? Over(string id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (!Typed(id) || Read(id) is not { Entry.State: not ClaimState.Damaged } page) return Say(id, ClaimWords.NothingTyped);
        ClaimTyping typed = typing[id];
        if (typed.Sent != null) return Say(id, ClaimWords.BeingSaved);
        (typed.Text, typed.Was, typed.Base) = (typed.Text.On(typed.Was, page.Text), page.Text, page.Entry.Revision);
        return Save(id, asked);
    }

    /// <summary>Gives up what is typed; a claim that is not made yet goes with it.</summary>
    public string? Drop(string id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (!typing.TryGetValue(id, out var typed)) return ClaimWords.NothingTyped;
        if (typed.Sent != null) return Say(id, ClaimWords.BeingSaved);
        typing.Remove(id); said.Remove(id);
        if (Current == id && IsNew(id)) Current = null;
        Raise();
        return null;
    }

    // The engine names a picture that it was not given by its digest. One in the text can be added again; the picture of the view that
    // a number was taken from cannot be taken a second time, so the claim goes without it.
    private static string? NotSaved(ClaimTyping typed, ClaimTold told)
    {
        bool Lacks(string digest) => told.Why?.Contains(digest, StringComparison.Ordinal) == true;
        if (typed.Text.Pictures.FirstOrDefault(picture => Lacks(picture.Digest)) is { } wanted) return $"add the picture {wanted.Caption} again";
        if (typed.Origin is not ClaimOrigin.Solve { Picture: { } view } taken || !Lacks(view)) return told.Why;
        typed.Origin = taken with { Picture = null };
        return "the picture of the view is gone, press Save again to go without it";
    }

    private void Made(string id, ClaimTyping typed, ClaimText text, ClaimTold told)
    {
        (typed.Sent, typed.Doubt) = (null, false);
        if (told.Answer is not { } answer) { Say(id, "not saved: " + NotSaved(typed, told)); return; }
        JsonElement claim = answer.GetProperty("claim");
        string made = J.Text(claim, "record")["claim/".Length..]; long version = claim.GetProperty("version").GetInt64();
        typing.Remove(id); said.Remove(id);
        (typed.Was, typed.Base, typed.Origin) = (text, version, null);
        if (typed.Text.Same(text)) typed.Saved = version;
        typing[made] = typed; versions[made] = version;
        if (!pages.ContainsKey(made)) pages[made] = new();
        if (Current == id) Current = made;
        Due(); Raise();
    }

    /// <summary>Puts a claim away, or brings it back. It is never deleted.</summary>
    public string? PutAway(string id, bool away, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (IsNew(id)) return Say(id, "it is not saved yet");
        if (list.Is?.FirstOrDefault(entry => entry.Id == id)?.State == ClaimState.Damaged || Read(id)?.Entry.State == ClaimState.Damaged) return Say(id, ClaimWords.NoText);
        if (!versions.ContainsKey(id)) return Say(id, ClaimWords.NotRead);
        if (host.Unavailable(ClaimRows.Edit) is { } why) return Say(id, why);
        said.Remove(id);
        Send(new(id, ClaimRows.Edit, () => Edit(id, versions[id], new { away }), told => { if (Version(id, told) == null) Say(id, (away ? "not put away: " : "not brought back: ") + told.Why); }));
        Raise();
        return null;
    }

    private static object Edit(string id, long version, object edit) => new { claim = new { record = ClaimRows.Record(id), version }, edit };

    // One write of a claim at a time: the next one names the revision that this one makes.
    private void Send(Write write) { writes.Add(write); Go(); }
    private void Go()
    {
        while (writes.FirstOrDefault(one => !writing.Contains(one.Id)) is { } write)
        {
            writes.Remove(write); writing.Add(write.Id);
            void Told(ClaimTold told) { writing.Remove(write.Id); if (told.Changed) Due(); write.Told(told with { Why = RowWords.Plain(told.Why) }); Go(); }
            if (host.Send(write.Row, write.Args, Told) is { } why) Told(new ClaimTold(null, why));
        }
    }

    // The revision that an edit made. What is typed on the one before is typed on this one now: the edit was the window's own.
    private long? Version(string id, ClaimTold told)
    {
        if (told.Answer is not { } answer) return null;
        long before = versions.GetValueOrDefault(id), now = answer.GetProperty("claim").GetProperty("version").GetInt64();
        if (typing.TryGetValue(id, out var typed) && typed.Base == before) typed.Base = now;
        versions[id] = now; Due(); Raise();
        return now;
    }

    private static readonly IReadOnlyList<string> EditActs = Array.AsReadOnly(new[] { SaveAct, OverAct, DropAct, PictureAct, CheckAct, StopAct, ReproduceAct, AwayAct, BackAct });
    public bool Has(string id) => typing.ContainsKey(id) || pages.ContainsKey(id) || list.Is?.Any(entry => entry.Id == id) == true;

    /// <summary>The claim and the act that stand after the row of an edit: "c3 away", or the act alone for the claim that is open, or
    /// nothing, which saves that one. Why says what is missing.</summary>
    public (string Id, string Act, string? Why) Edit(string? argument)
    {
        string[] words = (argument ?? "").Split(' ', StringSplitOptions.RemoveEmptyEntries);
        string act = words.Length == 0 ? SaveAct : words[^1], id = words.Length > 1 ? string.Join(' ', words[..^1]) : Current ?? "";
        return (id, act, !EditActs.Contains(act) ? "say what to do: " + string.Join(", ", EditActs) : id.Length == 0 ? ClaimView.OpenFirst : Has(id) ? null : "no claim is named " + id);
    }

    /// <summary>Does an act of <see cref="Edit(string)"/>, but for a picture, whose file the window asks for. Null, or why not.</summary>
    public string? Do(string id, string act, UserEvent asked) => act switch
    {
        SaveAct => Save(id, asked), OverAct => Over(id, asked), DropAct => Drop(id, asked), CheckAct => Check(id, asked), ReproduceAct => Reproduce(id, asked),
        AwayAct or BackAct => PutAway(id, act == AwayAct, asked), StopAct => Stopped(asked), _ => throw new ArgumentException("no act of a claim: " + act),
    };
    private string? Stopped(UserEvent asked) { Stop(asked); return null; }

    private string Say(string id, string words) { said[id] = words; Raise(); return words; }
    private void Raise() => Safe.Raise(Changed);

    // --- the check ----------------------------------------------------------------------------------------------------

    /// <summary>The form of a claim's check: what the solver typed, else what the page says of the last one, which names its certificate
    /// by a digest and not by a file. A claim that is of a number starts at the state that the number was taken at.</summary>
    public ClaimForm Form(string id)
    {
        ClaimPage? page = Read(id);
        ClaimForm form = forms.TryGetValue(id, out var typed) ? typed : page?.Checked is { Checks: [var check, ..] } made ? ClaimForm.Empty with { Checker = check.Checker, Level = made.Level, Digest = made.Digest } : page?.Origin is ClaimOrigin.Solve { Jumble: false } ? ClaimForm.Empty with { Level = "labels", Puzzle = "full" } : ClaimForm.Empty;
        return form.Digest.Trim().Length > 0 ? form : form with { Digest = page?.Origin is ClaimOrigin.Solve from ? from.State : host.StartOf(form.Checker, form.Certificate) };
    }
    public void Fill(string id, ClaimForm form) { forms[id] = form; Raise(); }
    /// <summary>What the solver should know of the form before the press, or null.</summary>
    public string? FormNote(string id) => Read(id)?.Origin is ClaimOrigin.Solve from && Form(id).Digest.Trim() != from.State ? ClaimWords.OtherState : null;

    private string? CheckRefusal(string id) => IsNew(id) ? ClaimWords.SaveFirst : Read(id) is not { } page ? ClaimWords.NotRead : page.Entry.State == ClaimState.Damaged ? ClaimWords.NoText
        : typing.TryGetValue(id, out var typed) && !typed.Text.Says(page.Text) ? ClaimWords.SaveFirst : Form(id).Refusal ?? host.Unavailable(ClaimRows.Check);

    /// <summary>Starts a check from this claim. Its run is the check of the text that stands now, and of no other.</summary>
    public string? Check(string id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (CheckRefusal(id) is { } why) return Say(id, why);
        ClaimForm form = Form(id); var run = new Running(++started, id, Read(id)!.Claims);
        string certificate = host.FileOf(form.Certificate.Trim());
        var files = form.Files.GroupBy(one => one.Role).ToDictionary(one => one.Key, one => host.FileOf(one.First().File));
        checks.Add(run); said.Remove(id); forms[id] = form;
        object Args() => new { group = ClaimRows.Record(id), checker = form.Checker.Trim(), certificate = host.NameNow(certificate), inputs = files.ToDictionary(one => one.Key, one => host.NameNow(one.Value)),
            level = form.Level.Trim(), digest = form.Digest.Trim(), puzzle = form.Puzzle.Trim() };
        if (host.Send(ClaimRows.Check, Args, told => Ended(run, told)) is { } refused) Ended(run, new ClaimTold(null, refused));
        Raise();
        return null;
    }

    /// <summary>Stops what the session works on, as the pane's own Stop does.</summary>
    public void Stop(UserEvent asked) { ArgumentNullException.ThrowIfNull(asked); host.Halt(); }

    private void Ended(Running run, ClaimTold told)
    {
        checks.Remove(run);
        if (told.Answer is not { } answer) { Say(run.Id, told.Stopped ? "the check was stopped" : "the check did not run: " + RowWords.Plain(told.Why)); return; }
        try
        {
            string name = J.Text(answer, "record"); JsonElement of = answer.GetProperty("claim");
            if (of.ValueKind != JsonValueKind.Object || J.Text(of, "record") != ClaimRows.Record(run.Id)) { Say(run.Id, ClaimWords.OfAnother); return; }
            Attach(run, name, J.Text(of, "claims"), 1);
        }
        catch (Exception wrong) when (ClaimReadings.Unreadable(wrong)) { Say(run.Id, "the check ended, and its answer does not read"); }
        Raise();
    }

    // Makes the run the check of the claim that it was started for, whichever page is open by now. The engine takes it only for the
    // text that it was started for; here a claim that was written meanwhile is read once more, and the run goes in if the text is
    // still that one.
    private void Attach(Running run, string name, string claims, int tries)
    {
        if (attached.GetValueOrDefault(run.Id) > run.Number) { Say(run.Id, ClaimWords.LaterCheck); return; }
        attached[run.Id] = run.Number;
        Send(new(run.Id, ClaimRows.Edit, () => Edit(run.Id, versions[run.Id], new { check = new { kind = "run", run = name, claims } }), told =>
        {
            if (Version(run.Id, told) != null) return;
            if (!told.Changed || tries >= Tries) { Say(run.Id, "the check ended and was not put in: " + told.Why); return; }
            Page(run.Id, pages[run.Id], read =>
            {
                if (!read) Say(run.Id, "the check ended and was not put in: " + pages[run.Id].Why);
                else if (Read(run.Id)!.Claims == claims) Attach(run, name, claims, tries + 1);
                else Say(run.Id, ClaimWords.TextChanged);
            });
        }));
    }

    /// <summary>Makes the run of an earlier launch again, so that its verdict stands again.</summary>
    public string? Reproduce(string id, UserEvent asked)
    {
        ArgumentNullException.ThrowIfNull(asked);
        if (Read(id) is not { Reproduces: true, Run: { } run }) return Say(id, "there is no run to reproduce");
        if (host.Unavailable(ClaimRows.Reproduce) is { } why) return Say(id, why);
        said.Remove(id);
        void Told(ClaimTold told)
        {
            Due();
            string words = told.Stopped ? "the run was stopped" : "not reproduced: " + RowWords.Plain(told.Why);
            try { if (told.Answer is { } answer) words = ResearchModel.ReproductionLine(ResearchModel.ReproductionOf(answer.GetProperty("answer"))); }
            catch (Exception wrong) when (ClaimReadings.Unreadable(wrong)) { words = "not reproduced: the answer does not read"; }
            Say(id, words);
        }
        if (host.Send(ClaimRows.Reproduce, () => new { run = ClaimReadings.Bare(run) }, Told) is { } refused) Told(new ClaimTold(null, refused));
        Raise();
        return null;
    }
}
