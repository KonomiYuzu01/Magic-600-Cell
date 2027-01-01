using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 macro export, check and import: parses file.macro.check, holds one check for the active solve and library revision,
// validates conflict resolutions (leave out or rename), and gates import confirmation to one press on MacroFilesSheet.
public sealed record MacroCheckProblem(string At, string Code, string Message);
public sealed record MacroCheckRow(string Action, string Name, long? Turns, string? Who, string? Import, SolveMacroTile? Tile, string Note, long? MovedPieces, string? Problem);
public sealed record MacroCheck(string Opening, string File, string Sha256, string Check, string Library, bool Passed, IReadOnlyList<MacroCheckProblem> Problems, IReadOnlyList<MacroCheckRow> Macros, long Workspace, string Scope);
public sealed record MacroImportRequest(string File, string Sha256, string Check, IReadOnlyList<string> LeaveOut, IReadOnlyDictionary<string, string> Rename);

public sealed class MacroFiles
{
    public const string ExportRow = "file.macro.export", CheckRow = "file.macro.check", ImportRow = "file.macro.import", Extension = ".c600macros";
    public const string ConfirmWord = "confirm", CancelWord = "cancel", SheetInput = "macro import sheet", UnknownSource = "source unknown";
    public const string JumbleOn = "the retained workflow needs Jumble off", CheckingWords = "a macro file is being checked", NeedsCheck = "check a macro file first";
    public const string SolversOwn = "Confirm is the solver's own action: press Import on the sheet", Unresolved = "resolve every conflict before importing", Damaged = "the file has damaged macros and cannot be imported", NoMacros = "nothing to import";
    // A file has the word, the tile and the note of a macro, and no list of sockets.
    public const string NoSockets = "A macro file carries no sockets.";

    private ulong checkingJob;
    private string? checkingOpening;
    private readonly HashSet<string> leaveOut = new(StringComparer.Ordinal), existing = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> rename = new(StringComparer.Ordinal);

    public MacroCheck? Shown { get; private set; }
    public bool Checking => checkingJob != 0;
    public bool Importing { get; private set; }
    public event Action? Changed, ResolutionsChanged;

    public static bool IsSheetPress(UserEvent? asked) => asked is { Kind: "click", Input: SheetInput };
    public static string? Word(string? argument) => string.IsNullOrWhiteSpace(argument) ? null : argument.Trim();
    public static string DoneLine(MacroImportRequest plan) => "Imported macros from " + SafeText(Path.GetFileName(plan.File));
    public static (int First, int Count) VisibleRange(int total, double rowHeight, double scroll, double viewHeight) => VirtualRows.Range(total, Math.Max(1, rowHeight), scroll, viewHeight, 2);
    public static string? ReadImport(JsonElement of) => of.ValueKind == JsonValueKind.Object && of.TryGetProperty("import", out JsonElement v) && v.ValueKind != JsonValueKind.Null ? (v.ValueKind == JsonValueKind.String ? v.GetString() : "") : null;
    public static string? ImportLabel(string? import) => import switch { null => null, "whole" => "imported", "parts" => "partly imported", _ => UnknownSource };
    public static string WhoLabel(string? who, string? import) => ImportLabel(import) is var imp && imp == UnknownSource ? UnknownSource : who switch
    {
        "own" => imp == null ? "own" : "own \u00b7 " + imp, "program" => imp == null ? "program" : "program \u00b7 " + imp, "imported" => imp ?? "imported", _ => UnknownSource,
    };

    // Strips bidi/control marks, collapses line breaks, and bounds length so untrusted file strings never break a row.
    public static string SafeText(string? text, int max = 80)
    {
        if (string.IsNullOrEmpty(text)) return "";
        var sb = new StringBuilder(Math.Min(text.Length, max + 1));
        foreach (char c in text)
        {
            if (c is '\u061C' or '\u200E' or '\u200F' or >= '\u202A' and <= '\u202E' or >= '\u2066' and <= '\u2069') continue;
            char clean = c is '\r' or '\n' or '\t' ? ' ' : c;
            if (char.IsControl(clean)) continue;
            if (sb.Length == max) { sb.Append('\u2026'); break; }
            sb.Append(clean);
        }
        return sb.ToString();
    }

    private static string ScopeOf(SolveMoment? m) => m == null ? "" : $"{m.Session}\n{m.Epoch}\n{m.Identity}\n{m.Mode}";
    private void Clear() { leaveOut.Clear(); rename.Clear(); existing.Clear(); }

    public static MacroCheck? ReadCheck(JsonElement value, string opening, SolveMoment? moment) => CommandReceipt.Tried(() =>
    {
        MacroCheckProblem[] problems = value.GetProperty("problems").EnumerateArray().Select(p =>
            new MacroCheckProblem(p.GetProperty("at").GetString()!, p.GetProperty("code").GetString()!, RowWords.Plain(p.GetProperty("message").GetString()) ?? "")).ToArray();
        MacroCheckRow[] rows = value.GetProperty("macros").EnumerateArray().Select(r =>
        {
            string? Opt(string f) => r.TryGetProperty(f, out JsonElement v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
            long? Num(string f) => r.TryGetProperty(f, out JsonElement v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : null;
            SolveMacroTile? tile = r.TryGetProperty("tile", out JsonElement t) && t.ValueKind == JsonValueKind.Object ? new(t.GetProperty("lit").GetInt32(), t.GetProperty("colour").GetInt32()) : null;
            long? moved = r.TryGetProperty("effect", out JsonElement ef) && ef.ValueKind == JsonValueKind.Object && ef.TryGetProperty("moved_pieces", out JsonElement mp) && mp.ValueKind == JsonValueKind.Number ? mp.GetInt64() : null;
            string? prob = r.TryGetProperty("problem", out JsonElement pr) && pr.ValueKind == JsonValueKind.Object ? RowWords.Plain(pr.GetProperty("message").GetString()) : null;
            return new MacroCheckRow(r.GetProperty("action").GetString()!, r.GetProperty("name").GetString()!, Num("turns"), Opt("who"), ReadImport(r), tile, Opt("note") ?? "", moved, prob);
        }).ToArray();
        return new MacroCheck(opening, value.GetProperty("file").GetString()!, value.GetProperty("sha256").GetString()!, value.GetProperty("check").GetString()!, value.GetProperty("library").GetString()!, value.GetProperty("passed").GetBoolean(), problems, rows, moment?.Workspace ?? 0, ScopeOf(moment));
    });

    public void BeginCheck(ulong job, string file, string opening) { (checkingJob, checkingOpening, Shown) = (job, opening, null); Clear(); Safe.Raise(Changed); }
    public void EndCheck(ulong job) { if (checkingJob == job) { checkingJob = 0; Safe.Raise(Changed); } }
    public bool TakeCheck(ulong job, MacroCheck check, IEnumerable<string>? known = null)
    {
        if (job == 0 || job != checkingJob || check.Opening != checkingOpening) return false;
        (checkingJob, Shown) = (0, check); Clear();
        if (known != null) existing.UnionWith(known);
        foreach (MacroCheckRow row in check.Macros) if (row.Action is "same" or "conflict") existing.Add(row.Name);
        Safe.Raise(Changed); return true;
    }

    public void Follow(CommandReceipt receipt)
    {
        if ((Shown != null || checkingJob != 0) && (receipt.Opens || (checkingJob != 0 && receipt.Opening != checkingOpening)
            || (Shown != null && (receipt.Opening != Shown.Opening || receipt.Row is "session.reset" or "session.new" or LogImport.Row
                || receipt.Changed == HistoryChange.Workspace || (receipt.Moment is { } m && (ScopeOf(m) != Shown.Scope || m.Workspace != Shown.Workspace))))))
            Forget();
    }

    public void Forget() { (checkingJob, checkingOpening, Shown, Importing) = (0, null, null, false); Clear(); Safe.Raise(Changed); }
    public bool Close() { if (Shown == null) return false; Shown = null; Clear(); Safe.Raise(Changed); return true; }
    public bool IsLeftOut(string name) => leaveOut.Contains(name);
    public string? RenameOf(string name) => rename.GetValueOrDefault(name);
    public void ToggleLeaveOut(string name) { if (!leaveOut.Add(name)) leaveOut.Remove(name); else rename.Remove(name); Safe.Raise(Changed); }
    public void SetRename(string name, string typed)
    {
        string trimmed = (typed ?? "").Trim();
        if (trimmed.Length == 0) rename.Remove(name); else { rename[name] = trimmed; leaveOut.Remove(name); }
        Safe.Raise(ResolutionsChanged);
    }

    public string? ConflictReason(string name)
    {
        if (leaveOut.Contains(name)) return null;
        if (!rename.TryGetValue(name, out string? to)) return Unresolved;
        if (LibraryModel.NameRuleOf(to) is { } rule) return rule;
        if (to == name || existing.Contains(to)) return "the library already has " + SafeText(to, 40);
        return Shown != null && Shown.Macros.Any(r => r.Name != name && !leaveOut.Contains(r.Name) && (rename.GetValueOrDefault(r.Name) ?? r.Name) == to) ? "duplicate name " + SafeText(to, 40) : null;
    }

    public int ImportCount() => Shown == null ? 0 : Shown.Macros.Count(r => r.Action == "new" || (r.Action == "conflict" && !leaveOut.Contains(r.Name)));
    public string? ImportReason(bool jumbleOn = false)
    {
        if (jumbleOn) return JumbleOn;
        if (Importing) return CheckingWords;
        if (Shown == null) return NeedsCheck;
        if (!Shown.Passed || Shown.Macros.Any(r => r.Action == "damaged"))
            return Shown.Problems.FirstOrDefault()?.Message is { Length: > 0 } msg ? SafeText(msg) : Damaged;
        return Shown.Macros.Where(r => r.Action == "conflict").Select(r => ConflictReason(r.Name)).FirstOrDefault(w => w != null) ?? (ImportCount() == 0 ? NoMacros : null);
    }

    public MacroImportRequest? Take(UserEvent? asked, bool jumbleOn = false)
    {
        if (!IsSheetPress(asked) || ImportReason(jumbleOn) != null) return null;
        MacroCheck check = Shown!;
        var request = new MacroImportRequest(check.File, check.Sha256, check.Check, leaveOut.OrderBy(n => n, StringComparer.Ordinal).ToArray(),
            rename.Where(kv => !leaveOut.Contains(kv.Key)).OrderBy(kv => kv.Key, StringComparer.Ordinal).ToDictionary(kv => kv.Key, kv => kv.Value, StringComparer.Ordinal));
        Importing = true; Shown = null; Clear(); Safe.Raise(Changed);
        return request;
    }

    public void EndImport() { if (Importing) { Importing = false; Safe.Raise(Changed); } }
}
