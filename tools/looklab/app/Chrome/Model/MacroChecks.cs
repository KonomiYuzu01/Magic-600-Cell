using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// Window package P6, P6.22 to P6.24 (PLAN section 11): what the engine says of the solver's own macros, and the word that the solver keeps as their reference.
// Each question goes out for a press, runs as a job, and is answered for the versions that it names alone. Nothing here sums several macros up, weighs one
// or says what one is good for. The forms are those of rust/c600-command/src/layer/compare.rs and reference.rs.

public sealed record MacroSide(string Record, long Version, string Name, long Turns, long Pieces, long Stickers, IReadOnlyDictionary<int, long> Orbits, IReadOnlyList<SocketForm> Sockets);
public sealed record OrbitSame(int Orbit, bool Same, bool Undoes);
// macro.compare: two macros in the order in which they were named.
public sealed record MacroComparison(MacroSide A, MacroSide B, bool SameEffect, bool Undoes, bool SameTurns, IReadOnlyList<OrbitSame> Orbits)
{
    public static MacroComparison Read(JsonElement value)
    {
        static MacroSide Side(JsonElement one) => new(one.GetProperty("macro").GetProperty("record").GetString()!, one.GetProperty("macro").GetProperty("version").GetInt64(), one.GetProperty("name").GetString()!, one.GetProperty("turns").GetInt64(),
            one.GetProperty("moved_pieces").GetInt64(), one.GetProperty("moved_stickers").GetInt64(), MacroVerdict.Support(one.GetProperty("support"))!, SocketForm.Read(one.GetProperty("sockets")));
        JsonElement[] two = value.GetProperty("macros").EnumerateArray().ToArray(); if (two.Length != 2) throw J.Error("macros", "a comparison of other than two");
        return new(Side(two[0]), Side(two[1]), value.GetProperty("same_effect").GetBoolean(), value.GetProperty("undoes").GetBoolean(), value.GetProperty("same_turns").GetBoolean(),
            value.GetProperty("orbits").EnumerateArray().Select(one => new OrbitSame(one.GetProperty("orbit").GetInt32(), one.GetProperty("same").GetBoolean(), one.GetProperty("undoes").GetBoolean())).ToArray());
    }

    // "The same effect" stands only where the engine says that every sticker goes the same way.
    public string Effect => SameEffect ? SameTurns ? "The same effect, by the same turns" : "The same effect" : Undoes ? "Not the same effect: each undoes the other" : "Not the same effect";
    public IReadOnlyList<string> Lines => [Effect, Turns, .. Orbits.Select(By), .. Sockets()];
    private string Turns => $"{A.Name}: {SolveHistory.Counted(A.Turns, "turn")}, {SolveHistory.Counted(A.Pieces, "piece")}. {B.Name}: {SolveHistory.Counted(B.Turns, "turn")}, {SolveHistory.Counted(B.Pieces, "piece")}";
    private string By(OrbitSame one)
    {
        string Count(MacroSide side) => SolveMacroWords.Number(side.Orbits.GetValueOrDefault(one.Orbit)); string name = one.Orbit < 0 ? "centres" : OrbitAtlas.Name(one.Orbit);
        return $"{name}: {Count(A)} and {Count(B)} pieces, {(one.Same ? "the same way" : one.Undoes ? "each undoes the other" : "other ways")}";
    }
    private IEnumerable<string> Sockets()
    {
        if (A.Sockets.Count == 0 && B.Sockets.Count == 0) yield break;
        static string Of(MacroSide side) => side.Sockets.Count == 0 ? "none" : string.Join(", ", side.Sockets.Select(one => one.Words));
        yield return $"Sockets of {A.Name}: {Of(A)}"; yield return $"Sockets of {B.Name}: {Of(B)}";
    }
}

public enum MacroStatus { Passed, Failed, Unchecked }
// What a check says of one macro; why it did not pass, or why nobody can say.
public sealed record MacroVerdict(string Record, long Version, string Name, MacroStatus Status, string? Reason, long? Turns)
{
    public static MacroVerdict Read(JsonElement one)
    {
        string status = one.GetProperty("status").GetString()!; var reason = one.GetProperty("reason"); var turns = one.GetProperty("turns");
        return new(one.GetProperty("macro").GetProperty("record").GetString()!, one.GetProperty("macro").GetProperty("version").GetInt64(), one.GetProperty("name").GetString()!,
            status switch { "passed" => MacroStatus.Passed, "failed" => MacroStatus.Failed, "unchecked" => MacroStatus.Unchecked, _ => throw J.Error("status", "a check that says something else") },
            reason.ValueKind == JsonValueKind.Null ? null : reason.GetString(), turns.ValueKind == JsonValueKind.Null ? null : turns.GetInt64());
    }
    internal static IReadOnlyDictionary<int, long>? Support(JsonElement rows) => rows.ValueKind == JsonValueKind.Null ? null : rows.EnumerateArray().ToDictionary(row => row.GetProperty("orbit").GetInt32(), row => row.GetProperty("pieces").GetInt64());
    public static string Word(MacroStatus status) => status switch { MacroStatus.Passed => "passed", MacroStatus.Failed => "failed", _ => "unchecked" };
    public string Words => $"{Name}: {Word(Status)}{(Reason is { } why ? ", " + RowWords.Plain(why) : "")}";
}

// macro.library.check. The three numbers stand beside each other, and nothing is one sign for all of them.
public sealed record ShelfVerdict(IReadOnlyList<MacroVerdict> Macros, long Passed, long Failed, long Unchecked)
{
    public static ShelfVerdict Read(JsonElement value) => new(value.GetProperty("macros").EnumerateArray().Select(MacroVerdict.Read).ToArray(), value.GetProperty("passed").GetInt64(), value.GetProperty("failed").GetInt64(), value.GetProperty("unchecked").GetInt64());
    public string Counts => $"{SolveMacroWords.Number(Passed)} passed, {SolveMacroWords.Number(Failed)} failed, {SolveMacroWords.Number(Unchecked)} unchecked";
}

// macro.reference.check: whether a changed copy still is what its source and the change give.
public sealed record VariantVerdict(MacroVerdict Of, long? Expected, bool? SameTurns, bool? SameEffect, bool Named)
{
    public static VariantVerdict Read(JsonElement value)
    {
        bool? Said(string name) => value.GetProperty(name) is var said && said.ValueKind == JsonValueKind.Null ? null : said.GetBoolean(); JsonElement turns = value.GetProperty("expected_turns");
        return new(MacroVerdict.Read(value), turns.ValueKind == JsonValueKind.Null ? null : turns.GetInt64(), Said("same_turns"), Said("same_effect"), value.GetProperty("named").GetBoolean());
    }
    public IReadOnlyList<string> Lines => [Of.Words, .. new[] { Expected is { } turns && SameTurns == false ? $"Its source and the change give {SolveHistory.Counted(turns, "turn")}, and not these" + (SameEffect == true ? "; they do the same" : "") : null,
        Named ? null : "The macro names another change as its own" }.OfType<string>()];
}

// The word R that the solver keeps as the reference (reference.set), as a transform takes it. Why: no row would take it now.
public sealed record KeptReference(string Word, long? Turns, string? Why)
{
    public static readonly SolveRequest<KeptAnswer> Request = new("{\"read\":\"reference.word\"}", root =>
    {
        JsonElement held = root.GetProperty("value").GetProperty("reference"); if (held.ValueKind == JsonValueKind.Null) return new(null);
        JsonElement turns = held.GetProperty("turns"), refusal = held.GetProperty("refusal");
        return new(new(held.GetProperty("word").GetRawText(), turns.ValueKind == JsonValueKind.Null ? null : turns.GetInt64(), refusal.ValueKind == JsonValueKind.Null ? null : refusal.GetProperty("message").GetString()));
    });
    // A macro by its name, otherwise typed turns.
    public string Name { get { using JsonDocument word = JsonDocument.Parse(Word); return word.RootElement.TryGetProperty("record", out JsonElement record) ? record.GetString()!.Split('/', 2)[^1] : "a word"; } }
    public string Words => Why is { } why ? $"{Name}, which cannot be used: {RowWords.Plain(why)}" : Turns == 0 ? "no turns, the reference that changes nothing" : $"{Name}, {SolveHistory.Counted(Turns ?? 0, "turn")}";
}
public sealed record KeptAnswer(KeptReference? Kept);

// One question that runs as a job of the engine. Its result is fetched by the command and the request that asked for it. ages: another state or another
// version of a macro makes the answer old, which the engine alone can tell, so it is asked after each receipt.
public sealed class JobQuestion<T>(string row, string type, Func<JsonElement, T> read, bool ages = true) where T : class
{
    public const string Lost = "What the engine answered is there no more; ask again.", Older = "Something that this was asked about has changed; ask again.";
    private bool runs, sending, due; private ulong? job; private (string Command, string Request, string Digest)? ended; private string? about, why; private readonly List<CommandReceipt> meanwhile = new();

    public T? Answer { get; private set; }
    public bool Runs => runs;
    internal bool Due => due;
    // What is said beside the answer: that the engine works on it, or why there is none. Null: nothing was asked, or the answer stands.
    public string? Says => runs ? about + "\u2026" : why;
    public void Forget() => (runs, job, ended, due, Answer, why, about) = (false, null, null, false, null, null, null);

    internal string? Ask(IMacroDeskHost host, string args, string what, UserEvent by)
    {
        Forget(); (about, runs, sending) = (what, true, true); meanwhile.Clear(); SentCall sent;
        try { sent = host.Send(row, args, by); } finally { sending = false; }
        if (!runs) return null;
        if (SolveHistory.NotRun(sent) is { } not) { Forget(); return why = RowWords.Plain(not); }
        job = sent.Job;
        if (sent.Receipt is { } receipt) Ends(receipt); else if (meanwhile.Find(one => one.Job == job) is { } early) Ends(early);
        return why;
    }

    private void Ends(CommandReceipt receipt)
    {
        Forget();
        if (receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect && receipt.Result is { } result && result.Type == type) (ended, due) = ((receipt.Command ?? "", receipt.Request ?? "", result.Digest), true);
        else why = RowWords.Plain(receipt.Message) ?? Lost;
    }

    // Whether it says something else now.
    internal bool Take(CommandReceipt receipt)
    {
        if (runs && receipt.Row == row) { if (sending) meanwhile.Add(receipt); else if (receipt.Job == job) { Ends(receipt); return true; } }
        else if (ended != null && ages) due = true;
        return false;
    }

    // Fetches the answer, once after it came and once after each receipt.
    internal void Fetch(IMacroDeskHost host)
    {
        due = false; if (ended is not var (command, request, digest)) return;
        bool had = Answer != null, stale = false; string? answer = host.Result(command, request, digest); T? got = answer == null ? null : CommandReceipt.Tried(() =>
        {
            using JsonDocument document = J.Parse(answer); JsonElement root = document.RootElement, value = root.GetProperty("value"); stale = ages && root.GetProperty("stale").GetBoolean();
            return stale || root.GetProperty("type").GetString() != type || value.ValueKind != JsonValueKind.Object ? null : read(value);
        });
        if (got != null) { Answer = got; return; }
        Forget(); why = stale || had ? Older : Lost;
    }
}

public sealed class MacroChecks(IMacroDeskHost host)
{
    public const string CompareRow = "macro.compare", CheckRow = "macro.library.check", VariantRow = "macro.reference.check", KeepRow = "reference.set", CertificateRow = "file.certificate.export",
        NoVariant = "This macro is no changed copy of another one.", OneOther = "Mark one other macro to compare with: Space marks the one that is chosen.",
        // What the certificate says of itself (PROVES_NOT in certificate.rs), before the press.
        ProvesNot = "A certificate says which word the macro is and what it does. It does not say that the macro solves anything.";
    public const int Most = 1000;
    private readonly SolveOne<KeptAnswer> reference = new(KeptReference.Request);

    public event Action? Changed;

    public JobQuestion<MacroComparison> Compared { get; } = new(CompareRow, "macro_comparison", MacroComparison.Read);
    public JobQuestion<ShelfVerdict> Checked { get; } = new(CheckRow, "macro_check", ShelfVerdict.Read);
    public JobQuestion<VariantVerdict> Held { get; } = new(VariantRow, "reference_check", VariantVerdict.Read);
    public KeptReference? Reference => reference.Shown?.Kept;
    public string? ReferenceWhy => reference.Untold?.Why;

    private string? Told(string? why) { Safe.Raise(Changed); return why; }
    internal string? Compare(SolveMacro first, SolveMacro second, UserEvent by) => Told(Compared.Ask(host, $"{{\"macros\":[{first.Reference},{second.Reference}]}}", $"{first.Name} and {second.Name} are compared", by));
    internal string? Check(IReadOnlyList<SolveMacro> macros, UserEvent by) => macros.Count is 0 or > Most ? macros.Count == 0 ? SolveMacroWords.NoneChosen : $"At most {SolveMacroWords.Number(Most)} macros are checked at once."
        : Told(Checked.Ask(host, $"{{\"macros\":[{string.Join(",", macros.Select(one => one.Reference))}]}}", macros.Count == 1 ? macros[0].Name + " is checked" : $"{SolveHistory.Counted(macros.Count, "macro")} are checked", by));
    internal string? Hold(SolveMacro macro, UserEvent by) => macro.Origin?.Transform is not { } transform ? NoVariant : Told(Held.Ask(host, $"{{\"macro\":{macro.Reference},\"transform\":{transform}}}", macro.Name + " is held against its source", by));
    // word: a macro at its version, what macro.add takes, or a stretch of the history.
    internal string? Keep(string word, UserEvent by) { string? why = SolveHistory.NotRun(host.Send(KeepRow, $"{{\"word\":{word}}}", by)); reference.Due(); return Told(why); }

    internal void Take(CommandReceipt receipt) { reference.Due(); if (Compared.Take(receipt) | Checked.Take(receipt) | Held.Take(receipt)) Safe.Raise(Changed); }
    public void Forget() { Compared.Forget(); Checked.Forget(); Held.Forget(); reference.Forget(); }

    // Whether it asked the host: for an answer that came, otherwise for the reference.
    internal bool Step(ISolveReader reader, SolveMoment present)
    {
        if (Compared.Due) Compared.Fetch(host); else if (Checked.Due) Checked.Fetch(host); else if (Held.Due) Held.Fetch(host);
        else { if (!reference.Wants) return false; if (!reference.Step(reader, present)) return true; }
        Safe.Raise(Changed); return true;
    }
}
