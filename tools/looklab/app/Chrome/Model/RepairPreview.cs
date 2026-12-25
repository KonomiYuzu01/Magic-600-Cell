using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// Id is the command layer's number of the preview, which its commit names; MovedMask is the host's moved set, one byte
// per piece; LayerRevision is the command layer's revision the preview was built at, as JSON; ProtectedOrbits are the
// command layer's protected orbits it was checked under; MenuLetters are the steps' menu row letters
// (`jumble.twist.menu`'s `letter`), as JSON, one per step.
public sealed record RepairPreviewFacts(
    ulong Id, string AfterDigest, IReadOnlyList<int> MovedPerStep, IReadOnlyList<OrbitEffect> Effects,
    string Protection, int Moved, string? Refusal = null, byte[]? MovedMask = null, string LayerRevision = "null",
    IReadOnlyList<int>? ProtectedOrbits = null, IReadOnlyList<string>? MenuLetters = null);

// D02-01: the command layer's single-transaction word commit (`jumble.word.commit`, on main since PR 458). A whole
// repair commits through it in one call, every twist or none, as one engine revision and one undo step; while the
// session's palette lacks the row, Commit stays off with Missing as its reason and the preview stays readable.
public static class WordCommit
{
    public const string Row = "jumble.word.commit";
    public const string Missing = "a whole repair commits in one transaction, and this session's command layer has no word commit (jumble.word.commit) yet";

    // Whether a palette answer ({"entries": [{"row": ...}]}) carries the row.
    public static bool Offered(string palette)
    {
        using JsonDocument document = JsonDocument.Parse(palette);
        return document.RootElement.TryGetProperty("entries", out JsonElement entries) && entries.ValueKind == JsonValueKind.Array
            && entries.EnumerateArray().Any(entry => entry.TryGetProperty("row", out JsonElement row) && row.ValueKind == JsonValueKind.String
                && row.GetString() == Row);
    }

    // K2 P4-02: why the session did not commit the word, by the receipt of its one call, or null when it did.
    public const string NotOpen = "no session takes the word now", Lost = "the session gave no answer, so nobody can say whether the word was committed; the history shows it",
        Runs = "the session still works on the word; the history shows it once it is committed", Refusal = "the session did not commit the word";
    public static string? Refused(SentCall? sent) => sent switch
    {
        null => NotOpen,
        { State: SentState.NotSent } => RowWords.Plain(sent.Why) ?? Refusal,
        { State: SentState.Running } => Runs,
        { Receipt: null } => Lost,
        { Receipt.Outcome: CommandOutcome.Committed } => null,
        _ => RowWords.Plain(sent.Receipt!.Message) ?? Refusal,
    };

    // The row's arguments, assembled here only: each letter as `jumble.twist.menu`'s `cap` and `letter` (the menu row's
    // letter the preview step carries), the command layer's revision the preview was built at, the word's final pose
    // digest (`post`), the protected orbits it was judged under (`orbits`), and the number of the preview that shows the
    // word (`preview`): the layer commits only a word that a frame showed. The token is the shell's to add.
    public static string Args(IReadOnlyList<Letter> letters, IReadOnlyList<string> menuLetters, string layerRevision, string post,
        IReadOnlyList<int> protectedOrbits, ulong preview)
    {
        if (menuLetters.Count != letters.Count) throw new ArgumentException("one menu letter per letter", nameof(menuLetters));
        using var buffer = new MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteStartArray("letters");
            for (int i = 0; i < letters.Count; i++)
            {
                json.WriteStartObject();
                json.WriteNumber("cap", letters[i].Cap);
                json.WritePropertyName("letter");
                using (JsonDocument letter = JsonDocument.Parse(menuLetters[i])) letter.RootElement.WriteTo(json);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WritePropertyName("revision");
            using (JsonDocument revision = JsonDocument.Parse(layerRevision)) revision.RootElement.WriteTo(json);
            json.WriteString("post", post);
            json.WriteStartArray("orbits");
            foreach (int orbit in protectedOrbits) json.WriteNumberValue(orbit);
            json.WriteEndArray();
            json.WriteNumber("preview", preview);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(buffer.ToArray());
    }
}

// The product's staged word is the source of truth. Only a word edit rebuilds its preview.
public sealed class RepairPreview
{
    private readonly StagedWord word;
    private readonly BoundaryLedger ledger;
    private readonly Func<double> now;
    private readonly Func<IReadOnlyList<Letter>, RepairPreviewFacts> build;
    // D02-06: the one protection source the palette's protection row writes and the status drawing reads: the marked
    // pieces at the adopted revision. Null reads as none marked.
    private readonly Func<IEnumerable<int>>? protectedPieces;
    // D02-01: why the session cannot commit a whole word in one transaction now, or null when it can.
    private readonly Func<string?>? wordCommit;
    public PreviewModel Model { get; }
    public RepairPreviewFacts? Facts { get; private set; }
    // The letters the shown preview was built from.
    public IReadOnlyList<Letter> Letters { get; private set; } = Array.Empty<Letter>();
    public bool Overlay { get; private set; }

    public RepairPreview(RepairStage stage, BoundaryLedger ledger, PreviewModel model, Func<double> now,
        Func<IReadOnlyList<Letter>, RepairPreviewFacts> build, Func<IEnumerable<int>>? protectedPieces = null, Func<string?>? wordCommit = null)
    {
        word = stage.Word; this.ledger = ledger; Model = model; this.now = now; this.build = build;
        this.protectedPieces = protectedPieces; this.wordCommit = wordCommit;
        word.Changed += Rebuild;
        Model.SetSide(PreviewSide.After);
        Model.WholeCommit = Gate;
    }

    // The protected pieces the shown preview moves, from the one protection source, read now.
    public IReadOnlyList<int> Conflicts()
    {
        if (Facts?.MovedMask is not { } mask || protectedPieces?.Invoke() is not { } pieces) return Array.Empty<int>();
        return pieces.Where(p => p >= 0 && p < mask.Length && mask[p] != 0).Distinct().OrderBy(p => p).ToArray();
    }

    public static string ConflictReason(int count) => count.ToString("N0", CultureInfo.InvariantCulture)
        + (count == 1 ? " protected piece would move" : " protected pieces would move");

    // The check fails closed (D02-06, the fix round's read R-P1): with a marked piece and no moved set from the host,
    // the preview cannot show that the repair leaves the mark alone, so Commit stays off with this reason.
    public const string NoMovedSet = "the moved set could not be read, so protection cannot be checked";

    public bool ProtectionUnchecked() =>
        Facts is { MovedMask: null } && protectedPieces?.Invoke() is { } pieces && pieces.Any(p => p >= 0);

    // D02-06: the protection line the preview shows, from the same source as the gate.
    public static string ProtectionLine(string host, int conflicts, int marked) =>
        conflicts > 0 ? "Conflict: " + ConflictReason(conflicts) + " · " + host
        : marked > 0 ? "Marked protection unchanged (" + marked.ToString("N0", CultureInfo.InvariantCulture) + (marked == 1 ? " piece) · " : " pieces) · ") + host
        : host;

    // The commit gate of the whole-only preview: a protection conflict or an unchecked mark first, then the word
    // commit's availability.
    private string? Gate()
    {
        if (Conflicts() is { Count: > 0 } conflicts) return ConflictReason(conflicts.Count);
        if (ProtectionUnchecked()) return NoMovedSet;
        return wordCommit == null ? PreviewModel.NoWholeCommit : wordCommit();
    }

    private void Rebuild()
    {
        if (word.Letters.Count == 0)
        {
            Facts = null;
            Letters = Array.Empty<Letter>();
            Model.Discard();
            return;
        }
        string[] moves = word.Letters.Select(letter => letter.ToString()).ToArray();
        Letters = word.Letters.ToArray();
        var facts = Facts = build(word.Letters);
        int marked = protectedPieces?.Invoke().Distinct().Count() ?? 0;
        string protection = ProtectionUnchecked() ? "Protection unchecked: " + NoMovedSet + " · " + facts.Protection
            : ProtectionLine(facts.Protection, Conflicts().Count, marked);
        Model.Show(Origin.Solver, word.Text(), "Repair list", moves,
            facts.Refusal == null ? PreviewStatus.Ready : PreviewStatus.Refused, facts.Refusal,
            facts.Effects, protection, now(), wholeOnly: true,
            movedPerStep: facts.MovedPerStep, movedTotal: facts.Refusal == null ? facts.Moved : null);
    }

    public void Cancel() => word.Clear();
    public void ToggleOverlay() => Overlay = !Overlay;

    public void Scrub(string? argument, UserEvent? asked)
    {
        if (Model.Pending is not { Status: PreviewStatus.Ready } pending) return;
        int step = argument switch
        {
            "back" => Model.Scrub - 1,
            "forward" => Model.Scrub + 1,
            "start" => 0,
            "end" => pending.Moves.Count,
            _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int position) ? position : Model.Scrub,
        };
        if (Math.Clamp(step, 0, pending.Moves.Count) != Model.Scrub && ledger.Record("scrub", "repair preview", asked))
            Model.SetScrub(step);
    }

    public string? CommitRefusal(UserEvent? asked)
    {
        Model.Follow();
        string? refusal = Model.CommitRefusal(now());
        if (refusal != null) return refusal;
        return ledger.Record("apply", "whole repair", asked) ? null : "Commit needs the solver's action.";
    }

    // D02-01: the whole word's one commit call, as WordCommit.Args assembles it; null while nothing can commit (no
    // word, a refused preview, or a preview without one menu letter per step).
    public string? CommitArgs() => Facts is { Refusal: null, MenuLetters: { } menu } facts && Letters.Count > 0 && menu.Count == Letters.Count
        ? WordCommit.Args(Letters, menu, facts.LayerRevision, facts.AfterDigest, facts.ProtectedOrbits ?? Array.Empty<int>(), facts.Id)
        : null;
}
