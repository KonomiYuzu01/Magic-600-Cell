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
    // K2 P4-05: the shown preview, where the host built it of a word that the window did not stage.
    public HostWord? Foreign { get; private set; }
    // The staged letters are gone with their preview.
    public event Action? Left;
    // When the staged letters' own preview came back, until it is built anew: no frame may have shown it yet.
    private double? back;
    // The session's state that the letters were staged at, or null where the host refused them there. The list found the repair for
    // that state: at any other the same letters are a word like another, which still commits as a whole.
    private string? stagedAt;
    public const string Repairs = "Repair list", Staged = "Staged word", WholeRepair = "a repair commits only as a whole", WholeStaged = "a staged word commits only as a whole", NoPart = "a part is at least one turn and not the whole word",
        OtherPart = "the preview stands at another turn now";
    public const string NoPreview = "no preview is staged", AtTheEnd = "the preview stands at its end", AtTheStart = "the preview stands at its start", AtThePlace = "the preview stands there already",
        NeedsSolver = "this needs the solver's action";

    public RepairPreview(RepairStage stage, BoundaryLedger ledger, PreviewModel model, Func<double> now,
        Func<IReadOnlyList<Letter>, RepairPreviewFacts> build, Func<IEnumerable<int>>? protectedPieces = null, Func<string?>? wordCommit = null)
    {
        word = stage.Word; this.ledger = ledger; Model = model; this.now = now; this.build = build;
        this.protectedPieces = protectedPieces; this.wordCommit = wordCommit;
        word.Changed += () => Rebuild(false);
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
        if (Foreign != null && (Foreign.Refusal != null || Foreign.Row != WordCommit.Row)) return Foreign.Refusal;
        return wordCommit == null ? PreviewModel.NoWholeCommit : wordCommit();
    }

    // again: the letters are the ones that were staged before, and their preview comes back.
    private void Rebuild(bool again)
    {
        if (word.Letters.Count == 0)
        {
            // The end of the staged word takes no preview of another word along.
            if (Foreign == null) Drop();
            return;
        }
        Foreign = null; back = again ? now() : null;
        string[] moves = word.Letters.Select(letter => letter.ToString()).ToArray();
        Letters = word.Letters.ToArray();
        var facts = Facts = build(word.Letters);
        if (!again) stagedAt = facts.Refusal == null ? facts.LayerRevision : null;
        int marked = protectedPieces?.Invoke().Distinct().Count() ?? 0;
        string protection = ProtectionUnchecked() ? "Protection unchecked: " + NoMovedSet + " · " + facts.Protection
            : ProtectionLine(facts.Protection, Conflicts().Count, marked);
        Model.Show(Origin.Solver, word.Text(), !again || facts.LayerRevision == stagedAt ? Repairs : Staged, moves,
            facts.Refusal == null ? PreviewStatus.Ready : PreviewStatus.Refused, facts.Refusal,
            facts.Effects, protection, now(), wholeOnly: true,
            movedPerStep: facts.MovedPerStep, movedTotal: facts.Refusal == null ? facts.Moved : null);
    }

    private void Drop()
    {
        Facts = null; Foreign = null;
        Letters = Array.Empty<Letter>();
        Model.Discard();
    }

    // Whether staged letters wait behind the preview of another word.
    public bool Behind => Foreign != null && word.Letters.Count > 0;

    // The solver cancels: one press, one word. After another word's preview the staged letters have their own again, and only a press
    // made once that one stands on the screen takes them away. The answer is why this one did not, or null.
    public string? Cancel()
    {
        if (Unseen() is { } why) return why;
        Close();
        return null;
    }

    // Why a press takes nothing away yet: the staged letters have only just come back behind another word's preview. Null otherwise.
    public string? Unseen()
    {
        if (back is not { } since || Foreign != null || Model.Done) return null;
        // The host counts the frames of a preview that it holds. One that it refused is in the window alone.
        bool unseen = Model.Pending is { Status: PreviewStatus.Ready } ? Model.CommitRefusal(now()) is { } why && (PreviewWords.Settles(why) || why == HostPreview.KeysFirst)
            : now() - since < PreviewModel.Settle;
        return unseen ? PreviewModel.JustChanged : null;
    }

    // The shown preview goes. Staged letters behind another word's have their own again, also after that word's commit: a build and no
    // commit, for which the host checks them anew at the state that there is now.
    public void Close()
    {
        if (Behind) Rebuild(true);
        else Leave();
    }

    // The preview's state is gone, or its pane is closed: the staged letters go with it.
    public void Leave()
    {
        bool staged = word.Letters.Count > 0;
        word.Clear();
        Drop();
        if (staged) Left?.Invoke();
    }

    // K2 P4-05: another solve opens. The preview and the word at work are the earlier one's.
    public void Forget()
    {
        Leave();
        Model.Refuse(null);
        Model.Work(null);
    }

    // A-43: the count of moved pieces and which turns it is for come from the same Preview record, never from
    // the scrub slider or a word still being worked out.
    public static string? MovedSummary(Preview? preview)
    {
        if (preview is not { Status: PreviewStatus.Ready, MovedTotal: int total }) return null;
        int turns = preview.Moves.Count;
        string pieces = total == 1 ? "1 piece moved" : FormattableString.Invariant($"{total:N0} pieces moved");
        string scope = preview.Source.StartsWith("First ", StringComparison.Ordinal)
            ? FormattableString.Invariant($"through turn {turns:N0}")
            : turns == 1 ? "1 turn" : FormattableString.Invariant($"all {turns:N0} turns");
        return $"{pieces}, {scope}";
    }

    // The preview that the host holds, of a word that is not the staged one: a program's draft, or any word a key previewed.
    // names: its turns by name, where the window knows them.
    public void Take(HostWord made, IReadOnlyList<string>? names = null)
    {
        Foreign = made; Facts = made.Facts;
        Letters = Array.Empty<Letter>();
        string[] moves = names?.ToArray() ?? Enumerable.Range(1, made.Steps).Select(step => "turn " + step.ToString(CultureInfo.InvariantCulture)).ToArray();
        Model.Show(Origin.Solver, "a word of " + moves.Length.ToString("N0", CultureInfo.InvariantCulture) + (moves.Length == 1 ? " turn" : " turns"), made.Source, moves,
            PreviewStatus.Ready, null, made.Facts.Effects, made.Facts.Protection, now(), wholeOnly: true, movedTotal: made.Facts.Moved);
    }

    // The shown preview follows the host's one. True where the host holds another that is to be shown (Take).
    public bool Follow(HostPreview host)
    {
        Model.Work(host.Working);
        switch (host.Of(Facts?.Id ?? 0, !Model.Done && Model.Pending is { Status: PreviewStatus.Ready }))
        {
            case PreviewFollow.Show:
                if (!Model.Done && Model.Pending is { Status: PreviewStatus.Ready }) Model.MarkStale(Presses.Replaced);
                return true;
            case PreviewFollow.Old: Model.MarkStale(HostPreview.OutOfDate); break;
            case PreviewFollow.Drop: Close(); break;
            case PreviewFollow.Done: Model.MarkDone(); break;
        }
        if (Foreign is { } made && host.Id == made.Facts.Id) Model.Said(host.Since);
        return false;
    }

    public void ToggleOverlay() => Overlay = !Overlay;

    // One step or a place of the scrub; the answer is why the picture stays as it is, or null.
    public string? Scrub(string? argument, UserEvent? asked)
    {
        if (Model.Pending is not { } pending) return NoPreview;
        if (Model.Done) return HostPreview.Committed;
        if (pending.Status != PreviewStatus.Ready) return pending.Reason;
        int step = argument switch
        {
            "back" => Model.Scrub - 1,
            "forward" => Model.Scrub + 1,
            "start" => 0,
            "end" => pending.Moves.Count,
            _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int position) ? position : Model.Scrub,
        };
        if (Math.Clamp(step, 0, pending.Moves.Count) == Model.Scrub) return Model.Scrub == pending.Moves.Count ? AtTheEnd : Model.Scrub == 0 ? AtTheStart : AtThePlace;
        if (!ledger.Record("scrub", "repair preview", asked)) return NeedsSolver;
        Model.SetScrub(step);
        Model.Refuse(null);
        return null;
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
    // Why the first letters of the shown preview cannot become a preview of their own, or null. They are the ones on the screen.
    public string? PartRefusal(int first) => Model switch
    {
        { Working: { } word } => HostPreview.AtWork(word.Letters),
        { Pending: null } => NoPreview,
        { Done: true } => HostPreview.Committed,
        { Pending: { Status: not PreviewStatus.Ready } old } => old.Reason,
        { Pending: { Source: Staged } } => WholeStaged,
        _ when Foreign == null || Foreign.Source == Repairs => WholeRepair,
        _ when Foreign.Refusal == HostWord.UnknownSource => HostWord.UnknownSource,
        _ when first != Model.Scrub => OtherPart,
        _ => first > 0 && first < Model.Pending.Moves.Count ? null : NoPart,
    };
    public string PartArgs(int first) => PreviewWords.PartArgs(Facts!.Id, first);

    // The shown preview as the two views take it (PreviewPair): another word as the host gave it, or the staged letters' own, which
    // the host built as a repair and which commits as a whole. Null where there is nothing to draw.
    public HostWord? Shown => Foreign ?? (Facts is { Refusal: null, Id: > 0 } facts && Model.Pending is { } pending && CommitArgs() is { } args
        ? new HostWord(facts, Letters.Count, pending.Source, CommitRow, args, Gate()) { Whole = pending.Source == Staged ? WholeStaged : WholeRepair } : null);

    // A word that the host previewed has its own call.
    public string CommitRow => Foreign?.Row ?? WordCommit.Row;
    public string? CommitArgs() => Foreign != null ? Foreign.Args : Facts is { Refusal: null, MenuLetters: { } menu } facts && Letters.Count > 0 && menu.Count == Letters.Count
        ? WordCommit.Args(Letters, menu, facts.LayerRevision, facts.AfterDigest, facts.ProtectedOrbits ?? Array.Empty<int>(), facts.Id)
        : null;
}
