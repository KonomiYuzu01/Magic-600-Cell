using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 gap package 18: the list of the user's solves, as the host read it (m6h_solve_list). This file draws nothing and calls no host:
// while the list is open the shell sends Request once a frame and gives what comes back to Take. A folder stays in here. What is
// shown, and what a row is run with, is its name, because the Console and the record of a run repeat both.
// What stays of a damaged solve (K2 W12): it is whole up to the step Steps, Lost steps after it are known to be lost, and Least says
// that more may be. Says is the host's sentence, the only one that a question of it has: nothing here promises more.
public sealed record WholeSteps(long Steps, long Lost, bool Least, string Says)
{
    public static WholeSteps? Read(JsonElement whole) => whole.ValueKind != JsonValueKind.Object ? null
        : new(whole.GetProperty("steps").GetInt64(), whole.GetProperty("lost").GetInt64(), whole.GetProperty("least").GetBoolean(), whole.GetProperty("says").GetString()!);
}

// How a solve stands, as the host noted it at its close or when its record was read last (P3.30): finished or not, and the line where it is
// finished when that is another one than the solver's, with their name for it and the step at which it leaves another line.
public sealed record SolveStands(bool Finished, long? Line, string? Name, long? After)
{
    public static SolveStands? Read(JsonElement stands) => stands.ValueKind != JsonValueKind.Object ? null : new(stands.GetProperty("finished").GetBoolean(),
        stands.GetProperty("line") is { ValueKind: JsonValueKind.Number } line ? line.GetInt64() : null, stands.GetProperty("name").GetString(), stands.GetProperty("after") is { ValueKind: JsonValueKind.Number } after ? after.GetInt64() : null);
    // Nothing where it is known to be not finished: the list names what is, and leaves the rest to the solver.
    public string? Words => !Finished ? null : Line == null ? "finished" : RecordText.On(Name, After) is var on ? char.ToLowerInvariant(on[0]) + on[1..] : null;
}

public sealed record ListedSolve(string Folder, DateTime? Written, long Size, bool? Practice, string? Puzzle, bool InUse, string? Why)
{
    // Whether the host read the whole journal. Where it did not, a solve without a reason may still be damaged, and its opening says so.
    public bool Checked { get; init; }
    // What can go into a new solve, or null: of a solve that is not damaged, and of one without a whole step.
    public WholeSteps? Whole { get; init; }
    // Null: nobody knows it. That is not said as if it were known to be open.
    public SolveStands? Stands { get; init; }
    public const string Unknown = "finished: not known";
    public string Name => SolveFolders.NameOf(Folder);
    // Whether it stands with the practice copies: its journal says so, or its name where the journal says nothing.
    public bool Copy => Practice ?? Regex.IsMatch(Name, @"(^|-)practice-\d+$");
    // Whether its row can be pressed. The opening itself still reads the whole solve, and may refuse it.
    public bool Opens => Why == null && !InUse;
    // Whether a press of its row asks for a new solve of its whole steps.
    public bool Rescues => Why == "damaged" && Whole != null && !InUse;
    public override string ToString() => Name;
}

public sealed class SolveFolders
{
    public const string None = "No solve yet.", NoOther = "No other solve in this folder.", Looking = "Looking…", Unlike = "the list of the solves does not read";
    private readonly List<ListedSolve> solves = new();
    // The number of the look, new for each one, so that the host looks again and its answer to an earlier one is known.
    private long look;
    private bool waits;
    private int total;
    // The folder that the solver picked beside the list. It has its name until the next look.
    private string? picked;
    // Why the window opened the list by itself, until the next look.
    private string? told;
    // The folder of the solve that this window has open, and of every one that it had, the last one first.
    private string? stands;
    private bool open;
    private readonly List<string> stood = new();
    // The program's own folder of solves, from the first page that has one.
    private string? home;

    public IReadOnlyList<ListedSolve> Solves => solves;
    // How many more there are.
    public int Left => total - solves.Count;
    // Why the list is not whole, or null.
    public string? Why { get; private set; }
    // What stands under the title, or null.
    public string? State => (told, Why ?? (waits ? Looking : solves.Count == 0 && Elsewhere.Count == 0 ? open ? NoOther : None : null)) switch { (null, var of) => of, (var over, null) => over, var (over, of) => over + "\n" + of };
    // The folder of the solve that this window had open before that one. The list holds only the solves in the program's own folder,
    // so without this a solve from elsewhere had no way back after a new one.
    public string? Before { get; private set; }
    // The other solves that this window had open and that are not in the program's own folder, the last one first.
    public IReadOnlyList<string> Elsewhere => waits && home == null ? Array.Empty<string>() : stood.Where(folder => folder != stands && Parent(folder) != home).ToArray();
    public event Action? Changed;

    // What the host is asked now, or null: for one page, until it is there.
    public string? Request => waits ? JsonSerializer.Serialize(new { look, from = solves.Count }) : null;

    public void Look()
    {
        solves.Clear(); look++; (total, picked, told, Why, waits) = (0, null, null, null, true);
        Safe.Raise(Changed);
    }

    // Takes the folder of the solve that the window has open now. Between two solves there is none.
    public void Stands(string? folder)
    {
        open = folder != null;
        if (folder == null || folder == stands) return;
        (Before, stands) = (stands, folder);
        stood.Remove(folder); stood.Insert(0, folder);
    }

    public void Tell(string why) { told = why; Safe.Raise(Changed); }

    public void More()
    {
        if (waits || Left == 0) return;
        (Why, waits) = (null, true);
        Safe.Raise(Changed);
    }

    public void Refused(string why)
    {
        (Why, waits) = (why, false);
        Safe.Raise(Changed);
    }

    public void Take(string answer)
    {
        if (!waits) return;
        try
        {
            using JsonDocument document = JsonDocument.Parse(answer);
            JsonElement root = document.RootElement;
            if (root.GetProperty("look").GetInt64() != look || root.GetProperty("status").GetString() == "pending" || root.GetProperty("from").GetInt32() != solves.Count) return;
            ListedSolve[] page = root.GetProperty("solves").EnumerateArray().Select(Read).ToArray();
            solves.AddRange(page);
            home ??= page.Select(solve => Parent(solve.Folder)).FirstOrDefault();
            (total, waits) = (page.Length == 0 ? solves.Count : root.GetProperty("total").GetInt32(), false);
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { Refused(Unlike); return; }
        Safe.Raise(Changed);
    }

    private static ListedSolve Read(JsonElement one) => new(one.GetProperty("folder").GetString()!,
        one.GetProperty("written") is { ValueKind: JsonValueKind.Number } at ? DateTime.UnixEpoch.AddMilliseconds(at.GetInt64()) : null, one.GetProperty("size").GetInt64(),
        one.GetProperty("practice").ValueKind switch { JsonValueKind.True => true, JsonValueKind.False => false, _ => null }, one.GetProperty("puzzle").GetString(),
        one.GetProperty("open").ValueKind == JsonValueKind.True, one.GetProperty("why").GetString()) { Checked = one.GetProperty("checked").GetBoolean(), Whole = WholeSteps.Read(one.GetProperty("whole")), Stands = one.TryGetProperty("stands", out JsonElement stands) ? SolveStands.Read(stands) : null };

    // The host names a solve with 64 digits, of which the first eight tell it from the others.
    public static string Short(string name) => Regex.Replace(name, "^([0-9a-f]{8})[0-9a-f]{56}", "$1");

    public static string NameOf(string folder)
    {
        string whole = folder.TrimEnd('/', '\\');
        return whole[(whole.LastIndexOfAny(new[] { '/', '\\' }) + 1)..];
    }

    private static string Parent(string folder) => folder.TrimEnd('/', '\\') is var whole ? whole[..Math.Max(0, whole.LastIndexOfAny(new[] { '/', '\\' }))].Replace('\\', '/').ToUpperInvariant() : "";

    // Takes a folder that the solver picked, and gives the name that a row is run with.
    public string Pick(string folder) => NameOf(picked = folder);

    // The folder of a name, or null where the list has none.
    public string? Folder(string name) => picked != null && NameOf(picked) == name ? picked : solves.FirstOrDefault(solve => solve.Name == name)?.Folder;

    // What stays of a damaged solve that the list has under this name, or null. A folder that the solver picked beside the list is not
    // read before it is opened.
    public WholeSteps? Whole(string name) => picked != null && NameOf(picked) == name ? null : solves.FirstOrDefault(solve => solve.Name == name) is { Rescues: true } solve ? solve.Whole : null;

    // A row's words. `here` is the folder of the solve that this window has open.
    public static string Words(ListedSolve solve, string? here, TimeZoneInfo zone) => string.Join(", ", new[]
    {
        solve.Written is { } at ? TimeZoneInfo.ConvertTimeFromUtc(at, zone).ToString("yyyy-MM-dd HH:mm", CultureInfo.InvariantCulture) : null,
        solve.Puzzle switch { "jumble-off" => "Standard", "jumble-on" => "Jumbling", _ => null },
        solve.Size >= 1 << 20 ? FormattableString.Invariant($"{Math.Round(solve.Size / 1048576.0)} MB") : FormattableString.Invariant($"{Math.Ceiling(solve.Size / 1024.0)} KB"),
        Short(solve.Name),
        solve.Why != null || solve.Folder == here ? null : solve.Stands is { } known ? known.Words : ListedSolve.Unknown,
        solve.Why switch
        {
            null => !solve.InUse ? null : solve.Folder == here ? "open in this window" : "open in another window",
            "unfinished" => "its creation was not finished",
            "missing" => "its journal is missing",
            "damaged" when solve.Whole is { } whole => whole.Steps == 1 ? "damaged, 1 step is whole" : FormattableString.Invariant($"damaged, {whole.Steps:N0} steps are whole"),
            "damaged" => solve.Checked ? "damaged, and no whole step was found to go on from" : "damaged where its journal begins, so nothing of it can be read",
            "version" => "made by another version of the program",
            "other" => "not a solve",
            "link" => "a link to another place, which the list does not follow",
            "unread" => "the system does not let it be read",
            _ => "it does not read",
        },
    }.OfType<string>());
}
