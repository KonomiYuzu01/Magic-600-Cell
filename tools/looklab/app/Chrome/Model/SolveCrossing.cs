using System;
using System.Globalization;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2: crossing into Jumble (jumble.on) and out again (jumble.off) inside one opening. Both rows take the current
// revision and need no confirmation. The window refuses locally only what it knows for sure (no solve, mode already
// set, another commit on its way); pieces off the lattice, nonzero nu and displaced centres are the host's refusal.
public sealed record CrossingPress(string? Row = null, string? Args = null, string? Why = null);

public sealed class SolveCrossing
{
    public const string OnRow = "jumble.on", OffRow = "jumble.off", JumbleOn = "jumble_on", JumbleOff = "jumble_off";
    public const string OffLatticeCode = "KN5:input.jumble_off_pieces_off_lattice",
        NuNonzeroCode = "KN5:input.jumble_off_nu_nonzero",
        NotShownReachableCode = "KN5:input.jumble_off_not_shown_reachable",
        LabelsOnlyCode = "KN5:input.jumble_on_labels_only",
        StaleCode = "KN5:stale.revision_changed",
        NeedsOffCode = "KN5:input.retained_tool_needs_jumble_off",
        NeedsOnCode = "KN5:input.menu_word_needs_jumble_on",
        BusyCode = "KN5:busy.commit_in_flight",
        NotBuiltCode = "KN5:input.row_not_built";

    public const string AlreadyOn = "Jumble is already on",
        AlreadyOff = "Jumble is already off",
        Busy = "another commit is on its way",
        NuNonzero = "Jumble stays on: nu is not zero.",
        Collision = "Two pieces share a chamber.",
        NotReachable = "The poses are not shown reachable.",
        LabelsOnly = "Jumble needs a solve started from solved, not labels alone.",
        Stale = "The puzzle changed meanwhile; press again.",
        NoMenu = "No twist menu is loaded for Jumble.";

    private static readonly Regex TrailingCount = new(@":\s*([0-9]+)\s*\)?\s*\z", RegexOptions.CultureInvariant);

    private bool sending;
    private ulong? job;

    public SolveMoment? Present { get; private set; }
    public bool InFlight => sending;

    public static bool Handles(string row) => row is OnRow or OffRow;

    public void Take(CommandReceipt receipt)
    {
        if (receipt.Moment?.Opening != Present?.Opening) (sending, job) = (false, null);
        Present = receipt.Moment;
        if (receipt.Row is OnRow or OffRow || (job != null && receipt.Job == job)) (sending, job) = (false, null);
    }

    public void Close() => (Present, sending, job) = (null, false, null);

    // Local refusal only for what the window knows for sure; never gates jumble.off on off-lattice pieces.
    public string? Why(string row, string? argument, bool waiting = false) =>
        !Handles(row) ? RowWords.NotBuilt
        : argument != null ? "nothing to do for " + argument
        : Present == null ? SessionRows.NoSession
        : waiting || sending ? Busy
        : row == OnRow && Present.Mode == JumbleOn ? AlreadyOn
        : row == OffRow && Present.Mode == JumbleOff ? AlreadyOff
        : null;

    // One press builds one revision-bound send and marks the crossing in flight until its send or receipt ends.
    public CrossingPress Press(string row, string? argument, bool waiting = false)
    {
        if (Why(row, argument, waiting) is { } why) return new(Why: why);
        sending = true;
        return new(Row: row, Args: $"{{\"revision\":{Present!.Revision()}}}");
    }

    // Handles the result of one send and never retries on a stale revision or refusal.
    public (string? Notice, string? Log) Sent(string row, SentCall sent)
    {
        if (sent.State == SentState.Running) { job = sent.Job; return (null, null); }
        (sending, job) = (false, null);
        if (sent.Receipt is { Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect }) return (null, null);
        if (sent.Receipt is { } receipt)
        {
            string sentence = Sentence(receipt);
            return (sentence, LogLine(receipt, sentence));
        }
        return (RowWords.Plain(SolveHistory.NotRun(sent)) ?? SessionFeed.OutcomeUnknown, null);
    }

    // One short plain-English sentence for every crossing refusal code the engine can return.
    public static string Sentence(CommandReceipt receipt)
    {
        if (receipt.Outcome == CommandOutcome.Unknown) return SessionFeed.OutcomeUnknown;
        long? count = CountIn(receipt.Message);
        return receipt.Code switch
        {
            OffLatticeCode => count switch
            {
                1 => "1 piece is off the lattice.",
                > 1 => $"{N(count.Value)} pieces are off the lattice.",
                _ => "Some pieces are off the lattice.",
            },
            NuNonzeroCode => NuNonzero,
            NotShownReachableCode when receipt.Message?.Contains("centre", StringComparison.OrdinalIgnoreCase) == true => count switch
            {
                1 => "1 centre piece is outside its own chamber.",
                > 1 => $"{N(count.Value)} centre pieces are outside their own chambers.",
                _ => "A centre piece is outside its own chamber.",
            },
            NotShownReachableCode when receipt.Message?.Contains("chamber", StringComparison.OrdinalIgnoreCase) == true
                || receipt.Message?.Contains("collision", StringComparison.OrdinalIgnoreCase) == true => Collision,
            NotShownReachableCode => NotReachable,
            LabelsOnlyCode => LabelsOnly,
            StaleCode => Stale,
            NeedsOffCode => AlreadyOn + ".",
            NeedsOnCode => AlreadyOff + ".",
            BusyCode => "Another commit is on its way.",
            NotBuiltCode => NoMenu,
            _ => RowWords.Plain(receipt.Message) ?? "Refused.",
        };
    }

    // The engine's refusal code in the window's console log for a refused crossing.
    public static string? LogLine(CommandReceipt receipt, string? sentence = null) =>
        receipt is { Outcome: CommandOutcome.Refused, Row: OnRow or OffRow, Code: { Length: > 0 } code }
            ? ConsoleRows.Write(ConsoleKind.Error, $"{receipt.Row}: {code} - {sentence ?? Sentence(receipt)}")
            : null;

    private static long? CountIn(string? message) =>
        message != null && TrailingCount.Match(message) is { Success: true } m
        && long.TryParse(m.Groups[1].Value, NumberStyles.None, CultureInfo.InvariantCulture, out long n) ? n : null;

    private static string N(long n) => n.ToString("N0", CultureInfo.InvariantCulture);
}
