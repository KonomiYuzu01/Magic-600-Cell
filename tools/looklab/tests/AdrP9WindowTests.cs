using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// Window package P9 (pieces a & b: P9.1-P9.8, P9.11, P9.12, P9.26): claim page, list, tabs, wiring,
// measured-run unsaved exit, and second-window surface rules.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP9WindowAll() => new (string, Action)[]
    {
        (nameof(AdrP9UnsavedClaimEndsMeasuredRunAsUnsaved), AdrP9UnsavedClaimEndsMeasuredRunAsUnsaved),
        (nameof(AdrP9SecondWindowAllowsClaimEditsAndRefusesChecks), AdrP9SecondWindowAllowsClaimEditsAndRefusesChecks),
        (nameof(AdrP9ResearchSessionWiresMakeEditAndOpensTwice), AdrP9ResearchSessionWiresMakeEditAndOpensTwice),
        (nameof(AdrP9ListOrderSearchDamagedAndPutAway), AdrP9ListOrderSearchDamagedAndPutAway),
        (nameof(AdrP9PageFieldsKeysLimitsAndTriedRuns), AdrP9PageFieldsKeysLimitsAndTriedRuns),
        (nameof(AdrP9VerdictCheckRunningAndExternalTriedRuns), AdrP9VerdictCheckRunningAndExternalTriedRuns),
        (nameof(AdrP9SharedRegistriesAndNoInsteadLeftBehind), AdrP9SharedRegistriesAndNoInsteadLeftBehind),
    };

    private sealed class P9SecondStub : ISecondWindow
    {
        public string? Take(string surface, ISurfaceBody body) => null;
        public void Front() { }
        public void Close() { }
    }

    private sealed class P9ClaimBodyStub : ISurfaceBody
    {
        public readonly P9Desk Desk = new();
        private readonly Dictionary<string, ClaimTriedLines> triedByClaim = new(StringComparer.Ordinal);
        public string? BufferedId, BufferedSentence, BufferedTried;
        public bool AtHome = true;

        public ClaimTriedLines TriedOf(string id)
        {
            if (!triedByClaim.TryGetValue(id, out var lines)) triedByClaim[id] = lines = new ClaimTriedLines();
            return lines;
        }

        public string? Settle()
        {
            if (BufferedId is { } id && Desk.Claims?.Text(id) is { } current)
            {
                string sentence = BufferedSentence ?? current.Sentence;
                IReadOnlyList<ClaimTried> tried = BufferedTried is { } raw ? TriedOf(id).Read(raw, current.Tried) : current.Tried;
                Desk.Claims.Type(id, current with { Sentence = sentence, Tried = tried });
            }
            BufferedId = BufferedSentence = BufferedTried = null;
            return null;
        }

        public void Leave() { Settle(); AtHome = false; }
        public bool Home() { AtHome = true; return true; }
    }

    // P9.12 & Must never happen 3: a typed claim that a measured run closes over ends as UnsavedExit (4),
    // with its own Written flag so no button offers to copy the editor's script.
    private static void AdrP9UnsavedClaimEndsMeasuredRunAsUnsaved()
    {
        var desk = new P9Desk();
        desk.Host.Engine.Script("Claim A");
        desk.Open("study");
        desk.Claims.Open("c1");
        desk.Step();
        desk.Claims.Type("c1", desk.Claims.Text("c1")! with { Sentence = "Claim A unsaved" });
        var losing = desk.Desk.Losing;
        Equal((losing.Count, losing[0].Words), (1, "1 claim not saved in study"));

        // Loss must carry a Written flag distinct from Copies/SaveAs/Saved so Text is true without offering editor Copy.
        var writtenProp = typeof(Loss).GetProperty("Written");
        Check(writtenProp != null && writtenProp.PropertyType == typeof(bool), "Loss lacks a dedicated Written flag (P9.12)");
        var ctor = typeof(Loss).GetConstructors().Single();
        var claimLoss = (Loss)ctor.Invoke(new object?[] { losing[0].Words, null, false, false, losing[0].Of, true });
        Equal((claimLoss.Text, claimLoss.Copies, claimLoss.Saved, claimLoss.SaveAs), (true, false, false, (string?)null), "claim Loss flags");
        // Stands under "This would be lost:", not "This would be saved:".
        Sequence(Loss.Under(new[] { claimLoss }).Select(part => part.Heading), new[] { Loss.Lost });

        // Measured close over unsaved claim text exits with UnsavedExit (4).
        UnitEnd.Begins(_ => "kept-file");
        try
        {
            Check(new K2P3Host().Services.Leave(UserEvent.Click("window close"), new[] { claimLoss }).Goes, "measured close must not block on a sheet");
            Equal(UnitEnd.Code, SessionLifecycle.UnsavedExit, "measured close over unsaved claim must set UnsavedExit (4)");
        }
        finally { UnitEnd.Clear(); }

        // ShellAdapters.Research.cs must construct claim losses with Written: true (never Copies: true) and flush before reading Losing.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Research.cs");
        Check(adapter.Contains("Written: true", StringComparison.Ordinal), "ResearchAdapter.Unsaved does not mark claim losses Written: true");
        Check(!adapter.Contains("Copies: true", StringComparison.Ordinal), "ResearchAdapter.Unsaved must not set Copies: true (copies editor text)");
        Check(adapter.Contains("Settle()", StringComparison.Ordinal), "ResearchAdapter.Unsaved does not flush buffered fields before reading Losing");
    }

    // P9.26 & Must never happen 1, 2, 3: making and editing a claim work in the second window; running a check or
    // reproducing does not; ClaimPageView implements Settle/Leave/Home/MayLeave and never asks where it stands.
    private static void AdrP9SecondWindowAllowsClaimEditsAndRefusesChecks()
    {
        var surfaces = new Surfaces { Window = new P9SecondStub() };
        var body = new P9ClaimBodyStub();
        body.Desk.Host.Engine.Script("Claim A");
        body.Desk.Open("study");
        body.Desk.Claims!.Open("c1");
        body.Desk.Step();
        surfaces.Put(Surfaces.Analysis, body);

        // Moving to the second window and back flushes buffered text without losing it.
        body.BufferedId = "c1";
        body.BufferedSentence = "Claim A in second";
        Equal(surfaces.Show(Surfaces.Analysis), null, "claim could not move to second window");
        Equal((surfaces.Of(Surfaces.Analysis), body.AtHome, body.Desk.Claims.Text("c1")!.Sentence), (SurfacePlace.Second, false, "Claim A in second"));

        // Making and editing a claim are allowed in the second window; checks, reproductions, and solve rows are refused.
        Equal(surfaces.Refuses(Surfaces.Analysis, ClaimRows.Make), null, "research.claim.make must be allowed in second window");
        Equal(surfaces.Refuses(Surfaces.Analysis, ClaimRows.Edit), null, "research.claim.edit must be allowed in second window");
        foreach (string allowedEdit in new[] { "save", "c1 save", "c1 over", "c1 drop", "c1 away", "c1 back" })
            Equal(surfaces.Refuses(Surfaces.Analysis, ClaimRows.Edit, allowedEdit), null, "second window refused edit: " + allowedEdit);
        foreach (string refusedRow in new[] { ClaimRows.Check, ClaimRows.Reproduce, "operation.execute", "operation.preview", "twist.apply", "session.undo" })
            Equal(surfaces.Refuses(Surfaces.Analysis, refusedRow), Surfaces.MainOnly, "second window allowed: " + refusedRow);
        foreach (string refusedEdit in new[] { "check", "c1 check", "reproduce", "c1 reproduce" })
            Equal(surfaces.Refuses(Surfaces.Analysis, ClaimRows.Edit, refusedEdit), Surfaces.MainOnly, "second window allowed edit act: " + refusedEdit);

        Equal(surfaces.Home(SurfaceEnd.Asked), null, "claim could not come home");
        Equal((surfaces.Of(Surfaces.Analysis), body.AtHome, body.Desk.Claims.Text("c1")!.Sentence), (SurfacePlace.Main, true, "Claim A in second"));

        // ClaimPageView implements IPartControl with MayLeave => true and never asks where it stands.
        string path = Path.Combine(Root, "tools/looklab/app/Chrome/Ui/ClaimPageView.cs");
        Check(File.Exists(path), "Ui/ClaimPageView.cs does not exist");
        string view = File.ReadAllText(path);
        Check(view.Contains("IPartControl", StringComparison.Ordinal) && view.Contains("Parts.Claim", StringComparison.Ordinal), "ClaimPageView must implement IPartControl for Parts.Claim");
        Check(view.Contains("MayLeave => true", StringComparison.Ordinal), "ClaimPageView.MayLeave must be true");
        foreach (string member in new[] { "string? Settle()", "void Leave()", "bool Home()", "void Shown(bool" })
            Check(view.Contains(member, StringComparison.Ordinal), "ClaimPageView missing " + member);
        foreach (string forbidden in new[] { "Surfaces", "SecondWindow", "LeavingSeat", "GetWindow(" })
            Check(!view.Contains(forbidden, StringComparison.Ordinal), "ClaimPageView must never ask where it stands: found " + forbidden);
    }

    // P9.1 & Must never happen 2: ResearchDesk, ResearchLive, ShellAdapters.Research, and ShellParts wire make/edit,
    // Claims.Shown, Claims.Step, per-claim ClaimTriedLines, safe pane mapping (open twice), and never send a solve row.
    private static void AdrP9ResearchSessionWiresMakeEditAndOpensTwice()
    {
        foreach (string row in ClaimRows.All)
            Check(ResearchDesk.Handles(row, null), "ResearchDesk.Handles rejected " + row);

        // Whitelist check: no solve row is handled or emitted.
        var whitelist = new HashSet<string>(
            ResearchDesk.Rows.Concat(ClaimRows.All).Concat(new[]
            {
                ResearchDesk.OpenRow, ResearchDesk.FilesRow, ResearchRows.RecordRead,
                ResearchRows.Open, ResearchRows.Copy, ResearchRows.Name,
                ResearchRows.Declare, ResearchRows.Start, SessionRows.Stop,
            }),
            StringComparer.Ordinal);
        foreach (string solveRow in new[] { "twist.apply", "jumble.word.commit", "operation.execute", "operation.preview", "session.undo", "session.redo", "macro.add", "target.current.set" })
        {
            Check(!whitelist.Contains(solveRow), "whitelist leaked " + solveRow);
            Check(!ResearchDesk.Handles(solveRow, null), "ResearchDesk handles solve row " + solveRow);
        }

        // Open the research session twice: unsaved claims survive close/reopen, second opening gets fresh ClaimPages, and only whitelisted rows go out.
        var desk = new P9Desk();
        desk.Host.Engine.Script("First claim");
        desk.Open("study");
        ClaimPages first = desk.Claims;
        first.Open("c1");
        desk.Step();
        first.Type("c1", first.Text("c1")! with { Sentence = "First claim edited" });
        string fresh = first.New(P9Press, "Second unsaved");
        desk.Desk.Close();
        desk.Step();
        Equal(desk.Desk.Claims, null, "closing must drop open ClaimPages");

        desk.Open("study");
        ClaimPages second = desk.Claims;
        Check(!ReferenceEquals(first, second), "second opening reused closed ClaimPages");
        Sequence(second.UnsavedIds.Order(StringComparer.Ordinal), new[] { "c1", fresh });
        second.Open("c1");
        desk.Step();
        Equal(second.Save("c1", P9Press), null);
        Equal(second.Save(fresh, P9Press), null);
        desk.Step();
        Equal(((string)desk.Host.Engine.Records[1]["sentence"]!, (string)desk.Host.Engine.Records[2]["sentence"]!), ("First claim edited", "Second unsaved"));
        Check(desk.Host.Sent.All(sent => whitelist.Contains(sent.Row)), "ResearchDesk sent non-research row");

        // Shell wiring: ShellParts brings Parts.Claim; live part creates its own ResearchPane and sets ShellResearch.Pane;
        // ResearchLive wires make/edit/archive tab and calls Claims.Shown and Claims.Step.
        string parts = Repo("renderer/shell/project/ShellParts.cs");
        Check(parts.Contains("Parts.Claim", StringComparison.Ordinal) && parts.Contains("ShellAdapters.Research", StringComparison.Ordinal), "ShellParts.Brought does not bring Parts.Claim");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Research.cs");
        Check(adapter.Contains("new ClaimPageView(", StringComparison.Ordinal) && adapter.Contains("ShellResearch.Use(", StringComparison.Ordinal), "ResearchAdapter does not build ClaimPageView with its own ResearchPane");
        string live = Repo("renderer/shell/project/ResearchLive.cs");
        foreach (string expected in new[] { "ClaimRows.Make", "ClaimRows.Edit", "ClaimView.Of(", ".Shown(", ".Step(" })
            Check(live.Contains(expected, StringComparison.Ordinal), "ResearchLive missing " + expected);
    }

    // P9.2, P9.3, P9.8 & Must never happen 4: neutral list order (number first), search filter, damaged claim shown with
    // reason and no edit page, 5 tabs with Ctrl+Left/Ctrl+Right, and put-away toggle + Bring back without deletion.
    private static void AdrP9ListOrderSearchDamagedAndPutAway()
    {
        var window = new P9Window(engine =>
        {
            engine.Script("Zebra sentence");
            engine.Script("Alpha sentence");
            engine.Script("Middle sentence");
            engine.Damaged[4] = "record truncated";
            engine.Script(3, "away", true);
        });
        window.Open("c2");
        window.StartCheck("c2");
        window.Step();
        string draft = window.Pages.New(P9Press, "Unsaved draft");

        // ClaimView.Order must exist with Number (default), Verdict, and Sentence neutral orderings.
        var orderType = typeof(ClaimView).Assembly.GetType("Magic600.Chrome.ClaimOrder");
        Check(orderType != null && orderType.IsEnum, "ClaimOrder enum missing in Model/ClaimView.cs (P9.2)");
        var orderMethod = typeof(ClaimView).GetMethod("Order");
        Check(orderMethod != null, "ClaimView.Order method missing in Model/ClaimView.cs (P9.2)");

        var lines = window.Pages.Lines();
        object numOrder = Enum.Parse(orderType!, "Number");
        object sentOrder = Enum.Parse(orderType!, "Sentence");
        object verdOrder = Enum.Parse(orderType!, "Verdict");

        // Number order keeps unsaved first, then c1, c2, c4 (damaged), then put-away summary.
        var byNum = (IReadOnlyList<ClaimLine>)orderMethod!.Invoke(null, new object[] { lines, numOrder })!;
        Sequence(byNum.Select(l => l.Id), new[] { draft, "c1", "c2", "c4", "" }, "Number order");
        Check(byNum.Single(l => l.Id == "c4") is { Damaged: true, Verdict: null } dmg && dmg.Words.Contains("record truncated", StringComparison.Ordinal), "damaged row hidden or shown as sound");

        // Sentence order keeps unsaved first, puts c2 (Alpha) before c1 (Zebra), keeps damaged visible and put-away summary at end.
        var bySent = (IReadOnlyList<ClaimLine>)orderMethod.Invoke(null, new object[] { lines, sentOrder })!;
        Equal(bySent[0].Id, draft, "unsaved must stay at top");
        Equal(bySent[^1].Kind, ClaimLineKind.Away, "put-away toggle must stay at list end");
        Check(bySent.Select(l => l.Id).ToList().IndexOf("c2") < bySent.Select(l => l.Id).ToList().IndexOf("c1"), "Sentence order did not sort Alpha before Zebra");
        Check(bySent.Any(l => l.Id == "c4" && l.Damaged), "Sentence order hid damaged claim");

        // Verdict order groups neutrally and keeps put-away summary at list end.
        var byVerd = (IReadOnlyList<ClaimLine>)orderMethod.Invoke(null, new object[] { lines, verdOrder })!;
        Equal(byVerd[0].Id, draft);
        Equal(byVerd[^1].Kind, ClaimLineKind.Away);
        Check(byVerd.Any(l => l.Id == "c4" && l.Damaged), "Verdict order hid damaged claim");

        // Put-away toggle opens put-away claims and Bring back restores without deletion.
        window.Pages.ToggleAway();
        var withAway = (IReadOnlyList<ClaimLine>)orderMethod.Invoke(null, new object[] { window.Pages.Lines(), sentOrder })!;
        Equal(withAway[^1].Id, "c3", "put-away claim must follow put-away summary line");
        Equal(window.Pages.PutAway("c3", false, P9Press), null);
        window.Step();
        Equal(window.Engine.Records.Count, 3, "put-away/bring-back must never delete a claim");

        // ClaimPageView wires 5 tabs, Ctrl+Left/Right, '/' search, Delete/menu Put away, Bring back, and no hardcoded colours.
        string view = Read("app/Chrome/Ui/ClaimPageView.cs");
        foreach (string required in new[] { "ClaimView.Tabs", "ClaimView.Beside(", "ClaimView.Key(", "ClaimView.Order(", "ToggleAway()", "ClaimPages.AwayAct", "ClaimPages.BackAct" })
            Check(view.Contains(required, StringComparison.Ordinal), "ClaimPageView missing " + required);
        Check(!Regex.IsMatch(view, @"new Color\(|Colors\."), "ClaimPageView must not hardcode colours");
    }

    // P9.4, P9.5, P9.11 & Must never happen 3, 4: per-claim ClaimTriedLines isolation, Enter/Tab field rules,
    // no truncation on over-limit text, revision conflict kept intact, Origin read-only, link states and missing pictures named.
    private static void AdrP9PageFieldsKeysLimitsAndTriedRuns()
    {
        // Per-claim ClaimTriedLines keeps A's runs separate from B and preserves text across switches.
        var body = new P9ClaimBodyStub();
        body.Desk.Host.Engine.Script("Claim A");
        body.Desk.Host.Engine.Script("Claim B");
        body.Desk.Open("study");
        body.Desk.Claims!.Open("c1");
        body.Desk.Step();
        Equal(body.Desk.Claims.Try("c1", "tried alpha", "r111", P9Press), null);
        body.BufferedId = "c1";
        body.BufferedTried = "tried alpha revised";
        body.Settle();
        body.BufferedId = "c1";
        body.BufferedSentence = "Claim A draft";
        body.BufferedTried = "tried alpha revised\ntried two";

        // Switch to c2 after settling c1: c1 keeps its draft and run attachment; c2 stays untouched.
        body.Settle();
        body.Desk.Claims.Open("c2");
        body.Desk.Step();
        Equal(body.Desk.Claims.Text("c1")!.Sentence, "Claim A draft");
        Sequence(body.Desk.Claims.Text("c1")!.Tried.Select(t => (t.Text, t.Run)), new[] { ("tried alpha revised", (string?)"research.run/r111"), ("tried two", null) });
        Equal(body.Desk.Claims.Text("c2")!.Sentence, "Claim B");
        Check(!ReferenceEquals(body.TriedOf("c1"), body.TriedOf("c2")), "ClaimTriedLines must be separate per claim");

        // Over-limit sentence/assumes/tried/links are refused and never cut.
        string over500 = new('x', 501);
        Equal(body.Desk.Claims.Type("c2", body.Desk.Claims.Text("c2")! with { Sentence = over500 }), null);
        Check(body.Desk.Claims.Save("c2", P9Press) is { } overWhy && overWhy.Contains("501", StringComparison.Ordinal), "501-char sentence was not refused");
        Equal(body.Desk.Claims.Text("c2")!.Sentence.Length, 501, "over-limit sentence was cut");

        // ClaimPageView enforces P9.4, P9.5, P9.11 field rules in its control implementation.
        string view = Read("app/Chrome/Ui/ClaimPageView.cs");
        foreach (string required in new[] { "ClearUndoHistory()", "ClaimTriedLines", "ClaimView.Put(", "ClaimView.Two(", "ClaimLimits.Refusal(", "Key.Tab", "FindNextValidFocus()", "ClaimPages.OverAct" })
            Check(view.Contains(required, StringComparison.Ordinal), "ClaimPageView missing " + required);
        Check(!view.Contains("MaxLength = 500", StringComparison.Ordinal) && !view.Contains("MaxLength = ClaimLimits", StringComparison.Ordinal),
            "ClaimPageView must never cut text with MaxLength (P9.11)");
        // Top-to-bottom section order in ClaimPageView: sentence, Assumes, Tried, Pictures, Links, Origin, Check, Verdict.
        K2P4InOrder(view, "P9.4 page section order", "\"Sentence\"", "\"Assumes\"", "\"Tried\"", "\"Pictures\"", "\"Links\"", "\"Origin\"", "\"Check\"", "\"Verdict\"");
    }

    // P9.6, P9.7 & Must never happen 1, 2: verdict is strictly engine's word for word, never typed/chosen,
    // no colour role on verdicts, "a check is running" beside prior verdict, external run counts only in Tried.
    private static void AdrP9VerdictCheckRunningAndExternalTriedRuns()
    {
        var window = new P9Window(engine => engine.Script("O00 has 4 left."));
        ClaimSheet fresh = window.Open("c1");
        Equal((fresh.Verdict, fresh.Start, fresh.By), ("not checked", (string?)null, (string?)null));

        // Adding an external run under Tried never grants a verdict or alters check.
        Equal(window.Pages.Try("c1", "run from Runs tab", P9Hex("external-run"), P9Press), null);
        Equal(window.Pages.Save("c1", P9Press), null);
        window.Step();
        ClaimSheet withTried = window.Pages.Sheet("c1");
        Equal((withTried.Verdict, withTried.Start, withTried.By), ("not checked", (string?)null, (string?)null), "external run in Tried must never count as a check");
        Check(withTried.Tried.Count == 1 && withTried.Tried[0].StartsWith("run from Runs tab", StringComparison.Ordinal), "external run not shown under Tried");

        // Starting a check keeps prior verdict and shows "a check is running" beside it.
        window.Host.HoldChecks = true;
        window.StartCheck("c1");
        window.Step();
        Equal((window.Pages.Sheet("c1").Verdict, window.Pages.Sheet("c1").Running), ("not checked", ClaimWords.Running));

        // Finishing check shows exact verdict, start state, and who started it.
        window.Host.HoldChecks = false;
        window.Step();
        Equal((window.Pages.Sheet("c1").Verdict, window.Pages.Sheet("c1").Start, window.Pages.Sheet("c1").By),
            ("holds within on one instance", "start state: read", "checked by you"));

        // ClaimPageView displays verdict read-only (no colour role), running beside verdict, start, by, and Check/Stop/Tried-run controls.
        string view = Read("app/Chrome/Ui/ClaimPageView.cs");
        foreach (string required in new[] { "sheet.Verdict", "sheet.Running", "sheet.Start", "sheet.By", "sheet.VerdictOf", "ClaimPages.CheckAct", "ClaimPages.StopAct", "ClaimPages.ReproduceAct", ".Try(" })
            Check(view.Contains(required, StringComparison.Ordinal), "ClaimPageView missing " + required);
        // No solve rows or commit calls anywhere in ClaimPageView, ResearchLive, or ShellAdapters.Research.
        foreach (string file in new[] { "tools/looklab/app/Chrome/Ui/ClaimPageView.cs", "renderer/shell/project/ResearchLive.cs", "renderer/shell/project/ShellAdapters.Research.cs" })
        {
            string source = Regex.Replace(Repo(file), @"//[^\n]*", "");
            foreach (string forbidden in new[] { "operation.execute", "operation.preview", "twist.apply", "session.undo", "session.redo", "macro.add", "IStepsHost", "IRailHost" })
                Check(!source.Contains(forbidden, StringComparison.Ordinal), $"{file} contains solve symbol {forbidden}");
        }
    }

    // Shared registries: research.claim.make and .edit leave Instead.cs; ClaimPageView fields stand in solve-state.json;
    // ResearchAdapter's live gate stands in start-surfaces.json.
    private static void AdrP9SharedRegistriesAndNoInsteadLeftBehind()
    {
        Check(!Instead.Rows.Contains(ClaimRows.Make), "research.claim.make is still in Instead.Rows");
        Check(!Instead.Rows.Contains(ClaimRows.Edit), "research.claim.edit is still in Instead.Rows");
        string solveState = Repo("renderer/shell/solve-state.json");
        Check(solveState.Contains("\"ClaimPageView\"", StringComparison.Ordinal), "ClaimPageView missing from solve-state.json");
        string startSurfaces = Repo("renderer/shell/start-surfaces.json");
        Check(startSurfaces.Contains("ShellAdapters.Research.cs", StringComparison.Ordinal), "ShellAdapters.Research.cs gate missing from start-surfaces.json");
    }
}
