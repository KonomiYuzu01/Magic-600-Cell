using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The round of the ADR changes, P9: the solver's own claims, their list and pages, and the page of examples. P9Engine answers as
// rust/c600-research/src/claims.rs does, by the cases of that crate's tests/claims.rs and of renderer/bridge/host/tests/research.rs;
// AdrP9TheFakeSpeaksAsTheEngine holds its sentences against the engine's source. What must never happen has a test each.
internal static partial class Program
{
    static partial void AdrP9Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP9All().Concat(AdrP9WindowAll()));

    private static IEnumerable<(string Name, Action Run)> AdrP9All() => new (string, Action)[]
    {
        (nameof(AdrP9TheFakeSpeaksAsTheEngine), AdrP9TheFakeSpeaksAsTheEngine),
        (nameof(AdrP9TheVerdictIsTheEngines), AdrP9TheVerdictIsTheEngines),
        (nameof(AdrP9AnotherTextTakesTheVerdictAway), AdrP9AnotherTextTakesTheVerdictAway),
        (nameof(AdrP9APageThatContradictsItselfIsNotShown), AdrP9APageThatContradictsItselfIsNotShown),
        (nameof(AdrP9ACheckGoesToTheClaimItWasStartedFor), AdrP9ACheckGoesToTheClaimItWasStartedFor),
        (nameof(AdrP9TwoChecksOfOneClaim), AdrP9TwoChecksOfOneClaim),
        (nameof(AdrP9AClaimWrittenWhileItsCheckRan), AdrP9AClaimWrittenWhileItsCheckRan),
        (nameof(AdrP9ACheckThatDidNotEndLeavesTheOldVerdict), AdrP9ACheckThatDidNotEndLeavesTheOldVerdict),
        (nameof(AdrP9WhoStartedTheCheckIsAlwaysSaid), AdrP9WhoStartedTheCheckIsAlwaysSaid),
        (nameof(AdrP9TypingStaysWithItsClaim), AdrP9TypingStaysWithItsClaim),
        (nameof(AdrP9TypingOnWhileItIsSaved), AdrP9TypingOnWhileItIsSaved),
        (nameof(AdrP9ANewerRevisionKeepsTheText), AdrP9ANewerRevisionKeepsTheText),
        (nameof(AdrP9ALimitSaysHowManyAreTooMany), AdrP9ALimitSaysHowManyAreTooMany),
        (nameof(AdrP9TheListHidesNothing), AdrP9TheListHidesNothing),
        (nameof(AdrP9AHostWithoutClaimsSaysSo), AdrP9AHostWithoutClaimsSaysSo),
        (nameof(AdrP9TheOriginIsWrittenOnce), AdrP9TheOriginIsWrittenOnce),
        (nameof(AdrP9AMissingPictureSaysSo), AdrP9AMissingPictureSaysSo),
        (nameof(AdrP9AfterARestartTheRunIsMadeAgain), AdrP9AfterARestartTheRunIsMadeAgain),
        (nameof(AdrP9NothingLeadsIntoASolve), AdrP9NothingLeadsIntoASolve),
        (nameof(AdrP9NothingIsAskedWhileTheClaimsAreNotShown), AdrP9NothingIsAskedWhileTheClaimsAreNotShown),
        (nameof(AdrP9TheDeskCarriesTheClaims), AdrP9TheDeskCarriesTheClaims),
        (nameof(AdrP9TheDeskStopsAndKeepsWhatIsTyped), AdrP9TheDeskStopsAndKeepsWhatIsTyped),
        (nameof(AdrP9WhatIsTypedIsListedUntilItIsSaved), AdrP9WhatIsTypedIsListedUntilItIsSaved),
        (nameof(AdrP9ASaveOnItsWayAtACloseIsMadeOnce), AdrP9ASaveOnItsWayAtACloseIsMadeOnce),
        (nameof(AdrP9ASaveThatNobodySawEndIsNotMadeTwice), AdrP9ASaveThatNobodySawEndIsNotMadeTwice),
        (nameof(AdrP9AnUnsavedPictureOutlivesAClose), AdrP9AnUnsavedPictureOutlivesAClose),
        (nameof(AdrP9AClaimsPictureIsNoFileOfAnImport), AdrP9AClaimsPictureIsNoFileOfAnImport),
        (nameof(AdrP9ExamplesAreRightAtBothEnds), AdrP9ExamplesAreRightAtBothEnds),
        (nameof(AdrP9TheKeysOfThePage), AdrP9TheKeysOfThePage),
        (nameof(AdrP9AFieldKeepsWhatIsTypedInIt), AdrP9AFieldKeepsWhatIsTypedInIt),
        (nameof(AdrP9ARunGoesWithItsLine), AdrP9ARunGoesWithItsLine),
        (nameof(AdrP9AnActOfTheRowIsOfTheClaimItNames), AdrP9AnActOfTheRowIsOfTheClaimItNames),
        (nameof(AdrP9EveryMarkIsFoundWhereItStands), AdrP9EveryMarkIsFoundWhereItStands),
        (nameof(AdrP9TheTilesStandBesideEachOther), AdrP9TheTilesStandBesideEachOther),
        (nameof(AdrP9AnExampleOfAnEarlierStateSaysSo), AdrP9AnExampleOfAnEarlierStateSaysSo),
        (nameof(AdrP9AnExampleThatIsNotReadIsNotTheNewNumbers), AdrP9AnExampleThatIsNotReadIsNotTheNewNumbers),
        (nameof(AdrP9ThePictureFollowsTheLastMovement), AdrP9ThePictureFollowsTheLastMovement),
        (nameof(AdrP9TheStepOfNStaysOrGoesWithTheLast), AdrP9TheStepOfNStaysOrGoesWithTheLast),
        (nameof(AdrP9NothingIsAskedWhileTheExamplesAreNotShown), AdrP9NothingIsAskedWhileTheExamplesAreNotShown),
        (nameof(AdrP9ANumberIsTypedAsTheProgramWritesIt), AdrP9ANumberIsTypedAsTheProgramWritesIt),
        (nameof(AdrP9AnOwnViewHasThePicturesNumbers), AdrP9AnOwnViewHasThePicturesNumbers),
        (nameof(AdrP9AnOwnViewSaysWhatItLeavesOut), AdrP9AnOwnViewSaysWhatItLeavesOut),
        (nameof(AdrP9ATextSaysWhichNumbersGoTogether), AdrP9ATextSaysWhichNumbersGoTogether),
        (nameof(AdrP9AClaimOfANumberHasItsState), AdrP9AClaimOfANumberHasItsState),
    };

    private static readonly UserEvent P9Press = UserEvent.Click("P9");
    private static string P9Hex(string tag) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(tag))).ToLowerInvariant();
    private const string P9Changed = "The sentence was changed after the check.", P9Elsewhere = "The check was made on another state than the claim's own.", P9NotStarted = "The run was not started for this sentence.",
        P9Gone = "The run is not there.", P9Torn = "The run's record is there, but the run could not be read from it.", P9NoReport = "a check reached no report";
    // The words of a part (WINDOW.md) and what reads like a check that passed.
    private static readonly Regex P9NoWords = new(@"\b(draft|direct|phase|protection|prepare|core|cleanup|better|best|good|recommended|next|safe)\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
    private static readonly Regex P9Passed = new(@"\b(pass|passed|passes|holds|proved|proven|true|correct|verified|valid)\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    // --- the engine ----------------------------------------------------------------------------------------------------

    // What a run's checks said together (claims.rs, said) and how the session holds the run.
    private sealed class P9Run
    {
        public string Name = "", Claim = "", Claims = "", By = "solver", Held = "ran", Digest = P9Hex("input");
        public string Kind = "pass";
        public string? Start = "read", Scope = "on one instance", Claimed, Code, Reason, Covered;
        public string[] Lines = [];
    }

    private sealed class P9Engine
    {
        public readonly SortedDictionary<int, JsonObject> Records = new();
        public readonly Dictionary<int, string> Damaged = new();
        public readonly Dictionary<string, P9Run> Runs = new();
        // The pictures in the session's folder, and those that were given since it was opened: a write takes them into the folder.
        public readonly HashSet<string> Pictures = new(), Granted = new();
        public bool Own = true;
        // Grows with every write, as the session's revision does.
        public int Writes, Made;
        public Func<P9Run> Says = () => new P9Run();
        public string Claims(int id) => P9Hex(new JsonObject { ["assumes"] = Records[id]["assumes"]!.DeepClone(), ["sentence"] = Records[id]["sentence"]!.DeepClone() }.ToJsonString() + "\n");
        public int Revision(int id) => (int)Records[id]["revision"]!;

        // Somebody else writes: a script of the solver's own, beside the window.
        public int Script(string sentence, JsonObject? origin = null) => int.Parse(((string)Make(new JsonObject { ["sentence"] = sentence }, origin)["record"]!)[7..]);
        public void Script(int id, string member, JsonNode value) { Records[id][member] = value; Records[id]["revision"] = Revision(id) + 1; Writes++; }
        // The check of claim `id` as it stands: this run.
        public P9Run Checked(int id, P9Run run)
        {
            (run.Name, run.Claim, run.Claims) = (P9Hex("run " + ++Made), "claim/c" + id, Claims(id)); Runs[run.Name] = run;
            Script(id, "check", new JsonObject { ["kind"] = "run", ["run"] = "research.run/" + run.Name, ["claims"] = run.Claims });
            return run;
        }

        private JsonObject Make(JsonObject claim, JsonNode? origin)
        {
            int id = Records.Keys.Concat(Damaged.Keys).DefaultIfEmpty(0).Max() + 1;
            var record = new JsonObject { ["format"] = "research-claim-1", ["check"] = new JsonObject { ["kind"] = "none" }, ["origin"] = origin?.DeepClone(), ["revision"] = 1 };
            foreach (string list in new[] { "assumes", "tried", "pictures", "links" }) record[list] = new JsonArray();
            foreach (var (name, value) in claim) record[name] = value!.DeepClone();
            Records[id] = record; Writes++;
            return new JsonObject { ["record"] = "claim/c" + id, ["version"] = 1 };
        }

        private static JsonObject NotChecked(params string[] lines) => new() { ["kind"] = "not_checked", ["scope"] = null, ["lines"] = new JsonArray(lines.Select(line => (JsonNode)line).ToArray()) };

        private (JsonObject Verdict, string? Start, string? By, JsonNode? Checked) Answer(int id)
        {
            JsonNode check = Records[id]["check"]!;
            if ((string)check["kind"]! == "none") return (NotChecked(), null, null, null);
            if ((string)check["claims"]! != Claims(id)) return (NotChecked(P9Changed), null, null, null);
            string name = ((string)check["run"]!)["research.run/".Length..];
            if (!Runs.TryGetValue(name, out P9Run? run)) return (NotChecked(P9Gone), null, null, null);
            if (run.Held == "recorded") return (NotChecked(ClaimPage.OnlyRecorded), null, null, null);
            if (run.Held == "damaged") return (NotChecked(P9Torn), null, null, null);
            if (run.Claim != "claim/c" + id || run.Claims != Claims(id)) return (NotChecked(P9NotStarted), null, null, null);
            bool decided = run.Kind is "pass" or "fail";
            JsonObject verdict = NotChecked(run.Lines); verdict["kind"] = run.Kind; verdict["scope"] = decided ? run.Scope : null;
            foreach (var (member, value) in new[] { ("claim", run.Claimed), ("code", run.Code), ("reason", run.Reason), ("covered", run.Covered) }) if (value != null) verdict[member] = value;
            string? start = decided ? run.Start : null;
            var about = new JsonObject
            {
                ["run"] = "research.run/" + name, ["started_by"] = run.By, ["input"] = new JsonObject { ["level"] = "poses", ["digest"] = run.Digest },
                ["checks"] = new JsonArray(new JsonObject { ["at"] = "check[0]", ["checker"] = "s15.macro", ["certificate"] = P9Hex("certificate"), ["start"] = start == "read" ? run.Digest : null }),
            };
            if (Records[id]["origin"] is JsonObject origin && (string)origin["from"]! == "solve" && (string)origin["state"]! != run.Digest) (verdict, start) = (NotChecked([P9Elsewhere, "there: " + run.Kind, .. run.Lines]), null);
            return (verdict, start, run.By, about);
        }

        private JsonObject Entry(int id)
        {
            if (Damaged.TryGetValue(id, out string? why))
                return new JsonObject { ["id"] = "c" + id, ["state"] = "damaged", ["reason"] = why, ["revision"] = null, ["sentence"] = null, ["verdict"] = NotChecked(), ["start"] = null, ["started_by"] = null };
            var (verdict, start, by, _) = Answer(id);
            return new JsonObject { ["id"] = "c" + id, ["state"] = State(id), ["reason"] = null, ["revision"] = Revision(id), ["sentence"] = (string)Records[id]["sentence"]!, ["verdict"] = verdict, ["start"] = start, ["started_by"] = by };
        }
        private string State(int id) => Damaged.ContainsKey(id) ? "damaged" : Records[id]["away"] != null ? "put_away" : "there";
        private string Picture(string digest) => Pictures.Contains(digest) ? "there" : "missing";

        public JsonObject Page(int id)
        {
            JsonObject page = Entry(id);
            foreach (string name in new[] { "record", "claims", "checked", "links", "tried", "pictures", "origin_picture" }) page[name] = null;
            if (Damaged.ContainsKey(id)) return page;
            JsonObject record = Records[id];
            page["record"] = record.DeepClone(); page["claims"] = Claims(id); page["checked"] = Answer(id).Checked;
            page["links"] = new JsonArray(record["links"]!.AsArray().Select(link => (JsonNode)new JsonObject { ["link"] = (string)link!, ["state"] = !((string)link!).StartsWith('c') ? "there"
                : int.Parse(((string)link!)[1..]) is var of && (Records.ContainsKey(of) || Damaged.ContainsKey(of)) ? State(of) : "missing" }).ToArray());
            page["tried"] = new JsonArray(record["tried"]!.AsArray().Select(line => (string?)line!["run"] is { } run ? (JsonNode)(Runs.TryGetValue(run["research.run/".Length..], out var held) ? held.Held == "damaged" ? "damaged" : "there" : "missing") : null).ToArray());
            page["pictures"] = new JsonArray(record["pictures"]!.AsArray().Select(picture => (JsonNode)Picture((string)picture!["digest"]!)).ToArray());
            page["origin_picture"] = record["origin"] is JsonObject origin && (string?)origin["picture"] is { } taken ? Picture(taken) : null;
            return page;
        }

        // A check that has begun is stopped by no edit: it is for the text that it began with.
        public const int Begun = -1;
        // What a check has when it is asked for (panel/host.rs): the claim as it stands then.
        public object? Asked(string row, JsonNode args) => row == ClaimRows.Check && Id(args["group"]) is { } id && Records.ContainsKey(id) ? (id, Revision(id), Claims(id)) : null;
        // claim_pictures: each one is in the folder already, or given and goes there with the write.
        private string? NotGiven(JsonNode? pictures, string? origin)
        {
            string[] named = (pictures?.AsArray() ?? []).Select(picture => (string)picture!["digest"]!).Concat(origin == null ? [] : [origin]).ToArray();
            if (named.FirstOrDefault(digest => !Pictures.Contains(digest) && !Granted.Contains(digest)) is { } lacks) return "picture/" + lacks + " was not granted";
            Pictures.UnionWith(named);
            return null;
        }
        private static int? Id(JsonNode? named) => (string?)named is { } name && name.StartsWith("claim/c", StringComparison.Ordinal) ? int.Parse(name["claim/c".Length..]) : null;

        // A row's answer, or its code and its sentence.
        public (JsonNode? Answer, string? Code, string? Detail) Row(string row, JsonNode args, object? asked)
        {
            (JsonNode?, string?, string?) Refused(string code, string why) => (null, code, why);
            switch (row)
            {
                case ClaimRows.Read when args["group"] == null:
                    Equal((int?)args["stage"], ClaimRows.NoStage, "the list is asked for with the shipped claims");
                    return Own ? (new JsonObject { ["bindings"] = P9Hex("bindings"), ["rows"] = new JsonArray(), ["own"] = new JsonArray(Records.Keys.Concat(Damaged.Keys).Order().Select(id => (JsonNode)Entry(id)).ToArray()) }, null, null)
                        : (new JsonObject { ["bindings"] = P9Hex("bindings"), ["rows"] = new JsonArray() }, null, null);
                case ClaimRows.Read:
                    int of = Id(args["group"])!.Value;
                    return Records.ContainsKey(of) || Damaged.ContainsKey(of) ? (Page(of), null, null) : Refused("KN5:input.named_object_invalid", "there is no claim c" + of);
                case ClaimRows.Make:
                    if (NotGiven(args["claim"]!["pictures"], (string?)(args["origin"] as JsonObject)?["picture"]) is { } lacks) return Refused("LG3:capability.not_granted", lacks);
                    return (new JsonObject { ["claim"] = Make(args["claim"]!.AsObject(), args["origin"]) }, null, null);
                case ClaimRows.Edit:
                    int id = Id(args["claim"]!["record"])!.Value; int at = (int)args["claim"]!["version"]!; JsonObject edit = args["edit"]!.AsObject();
                    if (Damaged.TryGetValue(id, out string? damage)) return Refused("KN4:persistence.format", $"c{id} cannot be edited: {damage}");
                    if (at != Revision(id)) return Refused("KN5:stale.revision_changed", $"c{id} is at revision {Revision(id)}; this edit was made at revision {at}");
                    if (edit.Count == 0 || edit.Any(member => member.Key is not ("sentence" or "assumes" or "tried" or "pictures" or "check" or "links" or "away"))) return Refused("KN5:input.argument_form", "only these members can be written");
                    if (edit["check"] is JsonObject check)
                    {
                        P9Run? run = Runs.GetValueOrDefault(((string)check["run"]!)["research.run/".Length..]);
                        if (edit.ContainsKey("sentence") || edit.ContainsKey("assumes")) return Refused("KN5:input.argument_form", "check: a run is made for a sentence that is written; change the sentence first");
                        if ((string)check["claims"]! != Claims(id)) return Refused("KN5:input.argument_form", "check: its claims are not the digest of the claim's sentence and assumptions");
                        if (run?.Claim != "claim/c" + id) return Refused("KN5:input.argument_form", $"check: this run was not started from c{id}; a run that was started elsewhere can only be named among what was tried");
                        if (run.Claims != Claims(id)) return Refused("KN5:input.argument_form", $"check: this run was started for another text of c{id}; start it again for the present one");
                    }
                    if (NotGiven(edit["pictures"], null) is { } none) return Refused("LG3:capability.not_granted", none);
                    foreach (var (name, value) in edit) Records[id][name] = value!.DeepClone();
                    if (edit["away"] is { } away && !(bool)away) Records[id].Remove("away");
                    Records[id]["revision"] = at + 1; Writes++;
                    return (new JsonObject { ["claim"] = new JsonObject { ["record"] = "claim/c" + id, ["version"] = at + 1 } }, null, null);
                case ClaimRows.Check:
                    P9Run made = Says(); made.Name = P9Hex("run " + ++Made);
                    if (asked is (int from, int revision, string claims))
                    {
                        if (revision != Begun && revision != Revision(from)) return Refused("KN5:stale.revision_changed", $"c{from} was written since this check was asked for; ask once more");
                        (made.Claim, made.Claims) = ("claim/c" + from, claims);
                    }
                    Runs[made.Name] = made; Writes++;
                    return (new JsonObject { ["run"] = made.Name, ["record"] = "research.run/" + made.Name, ["group"] = null, ["outcome"] = "completed", ["code"] = null,
                        ["claim"] = made.Claim.Length == 0 ? null : new JsonObject { ["record"] = made.Claim, ["claims"] = made.Claims, ["started_by"] = made.By } }, null, null);
                case ClaimRows.Reproduce:
                    string named = (string)args["run"]!;
                    if (!Runs.TryGetValue(named, out P9Run? again)) return Refused("KN5:input.named_object_invalid", "no run has this name");
                    again.Held = "ran"; Writes++;
                    return (new JsonObject { ["run"] = named, ["answer"] = new JsonObject { ["kind"] = "same", ["payload"] = P9Hex("payload") } }, null, null);
                default: throw new InvalidOperationException("a claim sends " + row);
            }
        }
    }

    // The session as the claims see it. A row ends when a test lets it; checks may be held back while others go on.
    private sealed class P9Host : IClaimHost
    {
        public readonly P9Engine Engine = new();
        public readonly List<(string Row, JsonNode Args, object? Asked, Action<ClaimTold> Told)> Waiting = new();
        public readonly List<(string Row, JsonNode Args)> Sent = new();
        public readonly Dictionary<string, string> Off = new();
        public readonly List<string> Shown = new();
        public bool HoldChecks, Hold;
        public int Looks;
        public string? NoGrant;
        public string? Unavailable(string row) => Off.GetValueOrDefault(row);
        public string? Send(string row, Func<object> args, Action<ClaimTold> told)
        {
            Check(ClaimRows.All.Contains(row), "a claim sends " + row);
            if (Unavailable(row) is { } why) return why;
            JsonNode given = JsonNode.Parse(JsonSerializer.Serialize(args()))!;
            Sent.Add((row, given)); Waiting.Add((row, given, Engine.Asked(row, given), told));
            return null;
        }
        // One job runs at a time and the next one begins as it ends, before a row that is sent at the answer: a claim that was
        // written since it was asked for refuses it there.
        public void Begin(int at) { if (Waiting[at].Asked is (int id, int revision, string claims) && revision == Engine.Revision(id)) Waiting[at] = Waiting[at] with { Asked = (id, P9Engine.Begun, claims) }; }
        public void End(int at) { var one = Waiting[at]; Waiting.RemoveAt(at); ClaimTold told = Told(Engine.Row(one.Row, one.Args, one.Asked)); if (Waiting.Count > 0) Begin(0); one.Told(told); }
        public static ClaimTold Told((JsonNode? Answer, string? Code, string? Detail) said) => said.Answer is { } answer ? new(JsonDocument.Parse(answer.ToJsonString()).RootElement) : new(null, said.Detail, Changed: said.Code == "KN5:stale.revision_changed");
        public void Pump() { if (Hold) return; for (int at; (at = Waiting.FindIndex(one => !HoldChecks || one.Row != ClaimRows.Check)) >= 0;) End(at); }
        public string? Show(string digest, string file) { if (NoGrant != null) return NoGrant; Engine.Granted.Add(digest); Shown.Add(file); return null; }
        public bool Has(string digest) => Engine.Granted.Contains(digest);
        public void Look() => Looks++;
        public void Halt() { var left = Waiting.ToArray(); Waiting.Clear(); foreach (var one in left) one.Told(new ClaimTold(null, ResearchDesk.Stopped, true)); }
        public string FileOf(string words) => words;
        public string NameNow(string name) => name;
        public string StartOf(string checker, string certificate) => checker == "s15.macro" && certificate == "R01.json" ? P9Hex("input") : "";
        public JsonNode Last(string row) => Sent.Last(one => one.Row == row).Args;
        public int Count(string row) => Sent.Count(one => one.Row == row);
    }

    private sealed class P9Window
    {
        public readonly P9Host Host = new();
        public ClaimPages Pages;
        public double Now;
        public P9Window(Action<P9Engine>? engine = null) { engine?.Invoke(Host.Engine); Pages = new ClaimPages(Host); Pages.Shown(true); Step(); }
        public P9Engine Engine => Host.Engine;
        public P9Window Step(int times = 4)
        {
            for (int i = 0; i < times; i++) { Pages.Moved("s" + Engine.Writes); Pages.Step(Now += .1); Host.Pump(); P9Reads(Pages); }
            return this;
        }
        public ClaimSheet Open(string id) { Pages.Open(id); Step(); return Pages.Sheet()!; }
        public void Type(string id, string sentence) => Equal(Pages.Type(id, Pages.Text(id)! with { Sentence = sentence }), null, "typing in " + id);
        public void StartCheck(string id) { Pages.Fill(id, Pages.Form(id) with { Checker = "s15.macro", Certificate = "R01.json", Inputs = "table=T.json, menu=M.json" }); Equal(Pages.Check(id, P9Press), null, "the check of " + id); }
        public ClaimLine Line(string id) => Pages.Lines().Single(line => line.Id == id);
    }

    // Every word that the claims show, at each step of every test: none that a part may not say, and nothing that reads like a check
    // that passed but the engine's own verdict of this text.
    private static void P9Reads(ClaimPages pages)
    {
        ClaimLine[] lines = pages.Lines().ToArray();
        foreach (string words in lines.SelectMany(line => new[] { line.Verdict, line.Start, line.By, pages.Note }.OfType<string>().Concat(line.Marks ?? []))) Check(!P9NoWords.IsMatch(words), "the list says: " + words);
        foreach (string id in lines.Where(line => line.Id.Length > 0).Select(line => line.Id))
        {
            ClaimSheet sheet = pages.Sheet(id);
            foreach (string words in sheet.Notes.Concat(sheet.Acts.SelectMany(act => new[] { act.Label, act.Why ?? "" })).Append(sheet.VerdictOf ?? "").Append(sheet.By ?? "").Append(sheet.Running ?? ""))
            {
                Check(!P9NoWords.IsMatch(words) && !P9Passed.IsMatch(words), $"{id} says: {words}");
                Check(!Regex.IsMatch(words, @"\b[A-Z]{2}\d:"), $"{id} shows a code: {words}");
            }
        }
    }

    // --- the verdict ---------------------------------------------------------------------------------------------------

    private static void AdrP9TheFakeSpeaksAsTheEngine()
    {
        string engine = Regex.Replace(Repo("rust/c600-research/src/claims.rs"), @"\\\r?\n\s*", ""), tests = Repo("rust/c600-research/tests/claims.rs");
        foreach (string line in new[] { P9Changed, P9Elsewhere, P9NotStarted, P9Gone, P9Torn, P9NoReport, ClaimPage.OnlyRecorded, "was started for another text of", "a run that was started elsewhere can only be named among what was tried" })
            Check(engine.Contains(line, StringComparison.Ordinal), "the engine does not say: " + line);
        foreach (string line in new[] { "covered 9", "open: KN7:cancelled.by_user", "code: KN7:budget.kernel_cost" }) Check(tests.Contains(line, StringComparison.Ordinal), "the engine's tests do not say: " + line);
        foreach (string limit in new[] { "LINE: usize = 500", "LINES: usize = 32", "PICTURES: usize = 16", "LINKS: usize = 64", "FILE_NAME: usize = 255" }) Check(engine.Contains(limit, StringComparison.Ordinal), "the engine has another limit than " + limit);
        Equal((ClaimLimits.Line, ClaimLimits.Lines, ClaimLimits.Pictures, ClaimLimits.Links, ClaimLimits.FileName), (500, 32, 16, 64, 255));
        string rows = Repo("rust/c600-research/src/panel/rows.rs");
        foreach (string row in ClaimRows.All) Check(rows.Contains('"' + row + '"', StringComparison.Ordinal) || Repo("rust/c600-command/src/lib.rs").Contains(row, StringComparison.Ordinal) || Directory.GetFiles(Path.Combine(Root, "rust/c600-command/src"), "*.rs").Any(file => File.ReadAllText(file).Contains('"' + row + '"', StringComparison.Ordinal)), "the engine has no row " + row);
    }

    // Each answer that the engine's tests have, with what the page and the list say of it.
    private static void AdrP9TheVerdictIsTheEngines()
    {
        (string State, P9Run? Run, string Line, string? Start, string[] Why)[] cases =
        [
            ("no check", null, "not checked", null, []),
            ("passed", new(), "holds within on one instance", "start state: read", []),
            ("passed for its certificate", new() { Start = "not read" }, "holds within on one instance", "start state: not read", []),
            ("failed", new() { Kind = "fail", Claimed = "expansion.net", Code = "KN6:claim.false", Reason = "the net differs" }, "fails within on one instance", "start state: read",
                ["first claim that does not hold: expansion.net", "code: KN6:claim.false", "checker's reason: the net differs"]),
            ("not applicable", new() { Kind = "not_applicable", Reason = "another certificate" }, "not applicable (scope only)", null, ["counted as no check", "reason: another certificate"]),
            ("cut off", new() { Kind = "cut_off", Covered = "9", Lines = ["covered 9"] }, "not found within budget", null, ["the run stopped at its budget: no verdict (covered 9)"]),
            ("cut off at once", new() { Kind = "not_checked", Lines = ["the check did not run"] }, "not checked", null, ["the check did not run"]),
            ("stopped", new() { Kind = "not_checked", Lines = ["open: KN7:cancelled.by_user"] }, "not checked", null, ["open: KN7:cancelled.by_user"]),
            ("without a report", new() { Kind = "not_checked", Lines = [P9NoReport, "code: KN7:budget.kernel_cost"] }, "not checked", null, [P9NoReport, "code: KN7:budget.kernel_cost"]),
            ("a missing run", new() { Held = "gone" }, "not checked", null, [P9Gone]),
            ("a run of an earlier launch", new() { Held = "recorded" }, "not checked", null, [ClaimPage.OnlyRecorded]),
            ("a torn run", new() { Held = "damaged" }, "not checked", null, [P9Torn]),
            ("started for another claim", new() { Held = "elsewhere" }, "not checked", null, [P9NotStarted]),
        ];
        foreach (var (state, run, line, start, why) in cases)
        {
            var window = new P9Window(engine =>
            {
                engine.Script("N falls by one"); if (run == null) return;
                engine.Checked(1, run); if (run.Held == "gone") engine.Runs.Clear(); if (run.Held == "elsewhere") run.Claim = "claim/c2";
            });
            ClaimSheet sheet = window.Open("c1"); ClaimLine row = window.Line("c1");
            Equal(sheet.Verdict, line, state); Equal(sheet.Start, start, state); Sequence(sheet.Why, why, $"{state}: {string.Join(" | ", sheet.Why)}");
            Equal((row.Verdict, row.Start, row.By), (sheet.Verdict, sheet.Start, sheet.By), state + ": the list says something else than the page");
            bool speaks = run is { Held: "ran" }, decided = run is { Held: "ran", Kind: "pass" or "fail" };
            Equal(sheet.By, decided ? "checked by you" : speaks ? "started by you" : null, state); Equal(sheet.Checked.Count > 0, speaks, state + ": what the check was about");
            if (state is not ("passed" or "passed for its certificate")) Check(!sheet.Words.Concat([row.Verdict!]).Any(words => P9Passed.IsMatch(words.Replace("does not hold", "", StringComparison.Ordinal))), state + " reads like a check that passed");
        }

        // A claim of a number of the solve is checked at the state of the number, and at no other.
        var apart = new P9Window(engine => { engine.Script("N is 14", P9SolveOrigin(P9Hex("state"))); engine.Checked(1, new()); });
        ClaimSheet other = apart.Open("c1");
        Equal((other.Verdict, other.Start, other.By), ("not checked", null, "started by you")); Sequence(other.Why, [P9Elsewhere, "there: pass"]);
        var same = new P9Window(engine => { engine.Script("N is 14", P9SolveOrigin(P9Hex("input"))); engine.Checked(1, new()); });
        Equal(same.Open("c1").Verdict, "holds within on one instance");
    }

    private static JsonObject P9SolveOrigin(string state, string? picture = null) =>
        new() { ["from"] = "solve", ["value"] = "N = 14", ["state"] = state, ["turns"] = 1204, ["step"] = 1204, ["jumble"] = true, ["picture"] = picture, ["taken"] = 1_767_170_000 };

    private static void AdrP9AnotherTextTakesTheVerdictAway()
    {
        var window = new P9Window(engine => { engine.Script("text A"); engine.Checked(1, new()); });
        Equal(window.Open("c1").Verdict, "holds within on one instance");
        // Typed and not saved: the verdict is of the saved text and says so.
        window.Type("c1", "text B"); ClaimSheet typed = window.Pages.Sheet()!;
        Equal((typed.Text!.Sentence, typed.Verdict, typed.VerdictOf), ("text B", "holds within on one instance", ClaimWords.OfSaved));
        // Saved, and the page of the new text is not there yet: no verdict of the old one stands beside it.
        window.Host.Hold = true; Equal(window.Pages.Save("c1", P9Press), null); window.Host.End(0);
        ClaimSheet between = window.Pages.Sheet()!; Equal((between.Text!.Sentence, between.Verdict, between.Start, between.By), ("text B", ClaimWords.NotYet, null, null));
        window.Host.Hold = false; window.Step(); ClaimSheet changed = window.Pages.Sheet()!;
        Equal((changed.Text!.Sentence, changed.Typed, changed.Verdict, changed.VerdictOf), ("text B", false, "not checked", null)); Sequence(changed.Why, [P9Changed]);
        // An assumption counts as the sentence does, and the old words bring the verdict back.
        window.Type("c1", "text A"); window.Pages.Save("c1", P9Press); window.Step(); Equal(window.Pages.Sheet()!.Verdict, "holds within on one instance");
        Equal(window.Pages.Type("c1", window.Pages.Text("c1")! with { Assumes = ["Jumble is on"] }), null); Equal(window.Pages.Sheet()!.VerdictOf, ClaimWords.OfSaved);
        window.Pages.Save("c1", P9Press); window.Step(); Equal(window.Pages.Sheet()!.Verdict, "not checked");
        // What was tried is no part of what a check is made for.
        window.Pages.Type("c1", window.Pages.Text("c1")! with { Assumes = [] }); window.Pages.Save("c1", P9Press); window.Step();
        Equal(window.Pages.Try("c1", "by hand", null, P9Press), null); Equal((window.Pages.Sheet()!.Verdict, window.Pages.Sheet()!.VerdictOf), ("holds within on one instance", null));
        // A script writes another text while the page is open: until it is read again the page is an earlier state's.
        window.Pages.Drop("c1", P9Press); window.Engine.Script(1, "sentence", "text C"); window.Pages.Moved("s" + window.Engine.Writes);
        Check(window.Pages.Sheet()!.Notes.Contains(ResearchWords.Earlier) && window.Pages.Note == ResearchWords.Earlier, "an earlier page stands as one of now");
        window.Step(); Equal((window.Pages.Sheet()!.Text!.Sentence, window.Pages.Sheet()!.Verdict), ("text C", "not checked"));
    }

    private static void AdrP9APageThatContradictsItselfIsNotShown()
    {
        P9Engine engine = new(); engine.Script("text A"); engine.Checked(1, new());
        ClaimPage Read(Action<JsonNode> change, string id = "c1") { JsonNode page = engine.Page(1); change(page); return ClaimReadings.Page(JsonDocument.Parse(page.ToJsonString()).RootElement, id); }
        Equal(Read(page => page["newer"] = "a member that this window does not know").Entry.Sentence, "text A");
        foreach (var (what, change) in new (string, Action<JsonNode>)[]
        {
            ("a verdict without who started it", page => page["started_by"] = null), ("a verdict without its start", page => page["start"] = null), ("a verdict without its scope", page => page["verdict"]!["scope"] = null),
            ("a verdict without its check", page => page["checked"] = null), ("a kind that is none", page => page["verdict"]!["kind"] = "passed"), ("a start beside no verdict", page => page["verdict"]!["kind"] = "not_checked"),
            ("a run of another check", page => page["checked"]!["run"] = "research.run/" + P9Hex("another")), ("a sentence twice", page => page["sentence"] = "text B"), ("a picture too many", page => page["pictures"] = new JsonArray("there")),
            ("a state that is none", page => page["state"] = "gone"),
        }) { bool read = true; try { Read(change); } catch (Exception wrong) when (ClaimReadings.Unreadable(wrong)) { read = false; } Check(!read, what + " is shown"); }
        // The list has no page beside it: a row that hides who started the check is a damaged one there.
        JsonNode row = engine.Page(1); row["started_by"] = null; Equal(ClaimReadings.List(JsonDocument.Parse(new JsonObject { ["own"] = new JsonArray(row) }.ToJsonString()).RootElement)!.Single().State, ClaimState.Damaged, "a list hides who started a check");
        bool other = false; try { Read(_ => { }, "c2"); } catch (FormatException) { other = true; }
        Check(other, "the page of c1 is shown as that of c2");
    }

    // --- the check -----------------------------------------------------------------------------------------------------

    private static void AdrP9ACheckGoesToTheClaimItWasStartedFor()
    {
        var window = new P9Window(engine => { engine.Script("claim A"); engine.Script("claim B"); }); window.Host.HoldChecks = true;
        window.Open("c1"); window.StartCheck("c1");
        JsonNode sent = window.Host.Last(ClaimRows.Check);
        Check(JsonNode.DeepEquals(sent, JsonNode.Parse($$$"""{"group":"claim/c1","checker":"s15.macro","certificate":"R01.json","inputs":{"table":"T.json","menu":"M.json"},"level":"poses","digest":"{{{P9Hex("input")}}}","puzzle":"jumbling"}""")), "the check goes out as " + sent.ToJsonString());
        Equal((window.Pages.Sheet()!.Running, window.Pages.Sheet()!.Verdict), (ClaimWords.Running, "not checked"));
        // B is open when the run of A ends.
        ClaimSheet b = window.Open("c2"); Equal(b.Running, null); window.Type("c2", "claim B, typed on"); JsonNode before = window.Engine.Records[2].DeepClone();
        window.Host.End(0); window.Step();
        Check(JsonNode.DeepEquals(before, window.Engine.Records[2]), "the end of A's check wrote B");
        JsonNode attached = window.Host.Last(ClaimRows.Edit);
        Equal(((string)attached["claim"]!["record"]!, (int)attached["claim"]!["version"]!, (string)attached["edit"]!["check"]!["claims"]!), ("claim/c1", 1, window.Engine.Claims(1))); Equal(attached["edit"]!.AsObject().Count, 1);
        Equal((window.Line("c1").Verdict, window.Line("c2").Verdict), ("holds within on one instance", "not checked")); Equal(window.Pages.Text("c2")!.Sentence, "claim B, typed on");
        Equal(window.Open("c1").Verdict, "holds within on one instance"); Equal(window.Pages.Sheet()!.Running, null);
        // An answer that names another claim is not put into either.
        int edits = window.Host.Count(ClaimRows.Edit);
        window.StartCheck("c1"); var one = window.Host.Waiting.Single(); window.Host.Waiting.Clear();
        one.Told(P9Host.Told((new JsonObject { ["record"] = "research.run/" + P9Hex("x"), ["claim"] = new JsonObject { ["record"] = "claim/c2", ["claims"] = window.Engine.Claims(2), ["started_by"] = "solver" } }, null, null))); window.Step();
        Equal(window.Host.Count(ClaimRows.Edit), edits, "a run of another claim was put in"); Check(window.Pages.Sheet()!.Notes.Contains(ClaimWords.OfAnother), "nothing is said of it");
        // A text that is not saved has no check.
        window.Type("c1", "claim A, typed on"); Equal(window.Pages.Check("c1", P9Press), ClaimWords.SaveFirst); Equal(window.Host.Count(ClaimRows.Check), 2);
    }

    private static void AdrP9TwoChecksOfOneClaim()
    {
        P9Window Two(out P9Host host) { var window = new P9Window(engine => engine.Script("claim A")); host = window.Host; host.HoldChecks = true; window.Open("c1"); window.StartCheck("c1"); window.StartCheck("c1"); Equal(host.Waiting.Count, 2); return window; }
        // In the order of their start: the mark stays till the second has ended, and the second one stands.
        P9Window window = Two(out P9Host host);
        window.Engine.Says = () => new() { Kind = "fail" }; host.End(0); window.Step();
        Equal((window.Pages.Sheet()!.Running, window.Pages.Sheet()!.Verdict), (ClaimWords.Running, "fails within on one instance"), "the end of the first check"); Check(window.Line("c1").Marks!.Contains(ClaimWords.Running), "the list lost the mark");
        window.Engine.Says = () => new(); host.End(0); window.Step();
        Equal((window.Pages.Sheet()!.Running, window.Pages.Sheet()!.Verdict), (null, "holds within on one instance"), "the end of the second check");
        // The later one ends first: the earlier one does not take its place.
        window = Two(out host); host.Begin(0); host.Begin(1);
        window.Engine.Says = () => new() { Kind = "fail" }; host.End(1); window.Step(); Equal((window.Pages.Sheet()!.Running, window.Pages.Sheet()!.Verdict), (ClaimWords.Running, "fails within on one instance"));
        window.Engine.Says = () => new(); host.End(0); window.Step(); Equal((window.Pages.Sheet()!.Running, window.Pages.Sheet()!.Verdict), (null, "fails within on one instance"));
        Check(window.Pages.Sheet()!.Notes.Contains(ClaimWords.LaterCheck), "nothing is said of the earlier check");
        // And so it is where the earlier one ends before the later one is written.
        window = Two(out host); host.Begin(0); host.Begin(1); window.Engine.Says = () => new() { Kind = "fail" }; host.End(1); window.Engine.Says = () => new(); host.End(0); window.Step();
        Equal((window.Pages.Sheet()!.Verdict, host.Count(ClaimRows.Edit)), ("fails within on one instance", 1), "the earlier check was written over the later one");
    }

    private static void AdrP9AClaimWrittenWhileItsCheckRan()
    {
        // The window's own edits wait for no check, and the run goes in at the revision that they made.
        P9Window Ran(Action<P9Window> meanwhile)
        {
            var window = new P9Window(engine => engine.Script("claim A")); window.Open("c1"); window.Host.HoldChecks = true; window.StartCheck("c1");
            // The run has ended in the engine, and its answer is on the way when the claim is written.
            var one = window.Host.Waiting.Single(); window.Host.Waiting.Clear(); ClaimTold told = P9Host.Told(window.Engine.Row(one.Row, one.Args, one.Asked));
            meanwhile(window); one.Told(told); window.Step(8);
            return window;
        }
        P9Window tried = Ran(window => window.Engine.Script(1, "tried", new JsonArray(new JsonObject { ["text"] = "by hand", ["run"] = null })));
        Equal(tried.Pages.Sheet()!.Verdict, "holds within on one instance", "a claim whose text is the same"); Equal(tried.Engine.Revision(1), 3);
        P9Window text = Ran(window => window.Engine.Script(1, "sentence", "another sentence"));
        Equal(text.Pages.Sheet()!.Verdict, "not checked"); Check(text.Pages.Sheet()!.Notes.Contains(ClaimWords.TextChanged), "nothing is said of the check: " + string.Join(" | ", text.Pages.Sheet()!.Notes));
        Equal((string)text.Engine.Records[1]["check"]!["kind"]!, "none", "a check of another text was put in");
        // The engine itself refuses a check whose claim was written between the press and its start.
        var early = new P9Window(engine => engine.Script("claim A")); early.Open("c1"); early.Host.HoldChecks = true; early.StartCheck("c1"); early.Engine.Script(1, "sentence", "claim B"); early.Step();
        Equal(early.Pages.Sheet()!.Running, ClaimWords.RunningEarlier, "the mark of a check of the earlier text"); early.Host.End(0); early.Step();
        Check(early.Pages.Sheet()!.Notes.Any(note => note.Contains("was written since this check was asked for", StringComparison.Ordinal)), "the refusal is not said"); Equal(early.Pages.Sheet()!.Running, null);
    }

    private static void AdrP9ACheckThatDidNotEndLeavesTheOldVerdict()
    {
        var window = new P9Window(engine => { engine.Script("claim A"); engine.Checked(1, new()); }); window.Open("c1"); window.Host.HoldChecks = true;
        window.StartCheck("c1"); window.Step(); ClaimSheet runs = window.Pages.Sheet()!;
        Equal((runs.Verdict, runs.Running, runs.By), ("holds within on one instance", ClaimWords.Running, "checked by you"), "a running check stands in the place of the old verdict");
        Check(runs.Acts.Any(act => act.Act == ClaimPages.StopAct), "a check cannot be stopped");
        window.Pages.Stop(P9Press); window.Step(); ClaimSheet stopped = window.Pages.Sheet()!;
        Equal((stopped.Verdict, stopped.Running), ("holds within on one instance", null)); Check(stopped.Notes.Contains("the check was stopped"), "nothing is said of the stop"); Equal(window.Host.Count(ClaimRows.Edit), 0);
        // What a check needs is said before the press, and nothing goes out.
        window.Pages.Fill("c1", ClaimForm.Empty); int sent = window.Host.Sent.Count; Equal(window.Pages.Check("c1", P9Press), "fill in checker");
        window.Pages.Fill("c1", new("s15.macro", "R01.json", "table=", "poses", "", "jumbling")); Equal(window.Pages.Form("c1").Digest, P9Hex("input"), "the certificate's own start is not filled in"); Equal(window.Pages.Check("c1", P9Press), "Inputs: name a file for table");
        window.Host.Off[ClaimRows.Check] = ResearchDesk.Busy; window.Pages.Fill("c1", new("s15.macro", "R01.json", "", "poses", "", "jumbling")); Equal(window.Pages.Check("c1", P9Press), ResearchDesk.Busy); Equal(window.Host.Sent.Count, sent);
    }

    private static void AdrP9WhoStartedTheCheckIsAlwaysSaid()
    {
        P9Run made = new() { By = "script" }; var window = new P9Window(engine => { engine.Script("claim A"); engine.Checked(1, made); });
        Equal(window.Open("c1").By, "checked by a script"); Equal(window.Line("c1").By, "checked by a script");
        window.Pages.Name("research.run/" + made.Name, "ring-search"); Equal((window.Pages.Sheet()!.By, window.Line("c1").By), ("checked by the script ring-search", "checked by the script ring-search"));
        // Another script's check of the same claim has not this name.
        window.Engine.Checked(1, new() { By = "script" }); window.Pages.Moved("s" + window.Engine.Writes); Equal(window.Line("c1").By, "checked by a script", "the list has the name of an earlier run's script");
        window.Step(); Equal(window.Pages.Sheet()!.By, "checked by a script"); window.Engine.Checked(1, new()); window.Step(); Equal(window.Pages.Sheet()!.By, "checked by you");
    }

    // --- typing and saving ---------------------------------------------------------------------------------------------

    private static void AdrP9TypingStaysWithItsClaim()
    {
        var window = new P9Window(engine => { engine.Script("claim A"); engine.Script("claim B"); });
        window.Open("c1"); window.Type("c1", "claim A, typed"); window.Open("c2"); window.Type("c2", "claim B, typed");
        Equal((window.Pages.Text("c1")!.Sentence, window.Pages.Text("c2")!.Sentence), ("claim A, typed", "claim B, typed")); Sequence(window.Pages.UnsavedIds.Order(), ["c1", "c2"]);
        Equal(window.Pages.Save("c1", P9Press), null); window.Step(); JsonNode edit = window.Host.Last(ClaimRows.Edit);
        Check(JsonNode.DeepEquals(edit, JsonNode.Parse("""{"claim":{"record":"claim/c1","version":1},"edit":{"sentence":"claim A, typed"}}""")), "the save goes out as " + edit.ToJsonString());
        Equal(((string)window.Engine.Records[1]["sentence"]!, (string)window.Engine.Records[2]["sentence"]!), ("claim A, typed", "claim B")); Sequence(window.Pages.UnsavedIds, ["c2"]);
        Equal(window.Pages.Save("c1", P9Press), ClaimWords.NothingTyped); Equal(window.Host.Count(ClaimRows.Edit), 1);
        // Typed back to the saved text: nothing is left to save.
        window.Type("c2", "claim B"); Equal(window.Pages.UnsavedIds.Count, 0); Equal(window.Pages.Sheet("c2").Typed, false);
        // Nothing is written without the solver.
        foreach (Action act in new Action[] { () => window.Pages.Save("c2", null!), () => window.Pages.New(null!), () => window.Pages.PutAway("c2", true, null!), () => window.Pages.Check("c2", null!), () => window.Pages.Over("c2", null!), () => window.Pages.Reproduce("c2", null!) })
        { bool refused = false; try { act(); } catch (ArgumentNullException) { refused = true; } Check(refused, "an act goes without the solver's press"); }
        Equal(window.Host.Count(ClaimRows.Edit), 1);
    }

    private static void AdrP9TypingOnWhileItIsSaved()
    {
        var window = new P9Window(engine => engine.Script("claim A")); window.Open("c1"); window.Host.Hold = true;
        window.Type("c1", "one"); window.Pages.Save("c1", P9Press); Equal(window.Pages.Save("c1", P9Press), ClaimWords.BeingSaved); window.Type("c1", "one and two");
        window.Host.Hold = false; window.Step(); Equal((window.Pages.Text("c1")!.Sentence, window.Pages.Sheet()!.Typed, (string)window.Engine.Records[1]["sentence"]!), ("one and two", true, "one"));
        // The second save is of the revision that the first one made.
        Equal(window.Pages.Save("c1", P9Press), null); window.Step(); Equal(((string)window.Engine.Records[1]["sentence"]!, window.Engine.Revision(1), window.Pages.Sheet()!.Typed), ("one and two", 3, false));
        // Two writes of the window behind one another: the second names what the first made.
        window.Host.Hold = true; window.Type("c1", "three"); window.Pages.Save("c1", P9Press); window.Pages.PutAway("c1", true, P9Press); window.Host.Hold = false; window.Step();
        Equal(((string)window.Engine.Records[1]["sentence"]!, window.Engine.Revision(1), window.Engine.Records[1]["away"] != null), ("three", 5, true));
        window.Type("c1", "four"); Equal(window.Pages.PutAway("c1", false, P9Press), null); window.Step(); Equal(window.Pages.Save("c1", P9Press), null); window.Step(); Equal(((string)window.Engine.Records[1]["sentence"]!, window.Engine.Records[1]["away"] == null), ("four", true), "the window's own edit made its typed text old");
    }

    private static void AdrP9ANewerRevisionKeepsTheText()
    {
        var window = new P9Window(engine => engine.Script("claim A")); window.Open("c1");
        window.Type("c1", "typed over revision 1"); window.Engine.Script(1, "assumes", new JsonArray("a script's assumption"));
        Equal(window.Pages.Save("c1", P9Press), null); window.Host.Pump();
        Check(window.Pages.Sheet()!.Notes.Contains("not saved: c1 is at revision 2; this edit was made at revision 1"), "the refusal does not name the newer revision: " + string.Join(" | ", window.Pages.Sheet()!.Notes));
        window.Step(); ClaimSheet sheet = window.Pages.Sheet()!; Equal((sheet.Text!.Sentence, sheet.Typed), ("typed over revision 1", true), "a refusal took the text"); Check(sheet.Notes.Contains(ClaimWords.Newer("c1", 2, 1)), "the newer revision is not said");
        Equal((string)window.Engine.Records[1]["sentence"]!, "claim A");
        // Saved over it, what the solver did not touch stays the newer one's.
        Check(sheet.Acts.Any(act => act.Act == ClaimPages.OverAct), "there is no way on"); Equal(window.Pages.Over("c1", P9Press), null); window.Step();
        Equal(((string)window.Engine.Records[1]["sentence"]!, (string)window.Engine.Records[1]["assumes"]![0]!, window.Engine.Revision(1)), ("typed over revision 1", "a script's assumption", 3)); Equal(window.Pages.Sheet()!.Typed, false);
    }

    private static void AdrP9ALimitSaysHowManyAreTooMany()
    {
        string wide = string.Concat(Enumerable.Repeat("\U0001D538", 500)); ClaimText text = ClaimText.Of("x");
        Equal(ClaimLimits.Refusal(ClaimText.Of(wide)), null, "500 characters of four bytes"); Equal(ClaimLimits.Refusal(ClaimText.Of(wide + "a")), "The sentence has 501 characters, 1 too many");
        Equal(ClaimLimits.Refusal(text with { Assumes = Enumerable.Repeat("a", 32).ToArray() }), null); Equal(ClaimLimits.Refusal(text with { Assumes = Enumerable.Repeat("a", 34).ToArray() }), "34 assumptions, 2 too many");
        Equal(ClaimLimits.Refusal(text with { Tried = Enumerable.Repeat(new ClaimTried("a"), 33).ToArray() }), "33 lines of what was tried, 1 too many"); Equal(ClaimLimits.Refusal(text with { Links = Enumerable.Repeat("c1", 65).ToArray() }), "65 links, 1 too many");
        Equal(ClaimLimits.Refusal(text with { Pictures = Enumerable.Repeat(new ClaimPicture(P9Hex("p"), "a"), 17).ToArray() }), "17 pictures, 1 too many"); Equal(ClaimLimits.Refusal(text with { Assumes = ["a", new string('b', 503)] }), "Assumption 2 has 503 characters, 3 too many");
        foreach (string blank in new[] { "", "  ", "\u3000\u200b", "\u2800" }) Equal(ClaimLimits.Refusal(ClaimText.Of(blank)), "The sentence is blank");
        foreach (string broken in new[] { "a\nb", "a\u2028b", "a\u0007", "a\ud800" }) Equal(ClaimLimits.Refusal(ClaimText.Of(broken)), "The sentence has a line break or another character that cannot be written");
        // Nothing is cut and nothing goes out: the text stays as it was typed.
        var window = new P9Window(engine => engine.Script("claim A")); window.Open("c1"); string longer = new('a', 501); window.Type("c1", longer);
        Equal(window.Pages.Save("c1", P9Press), "The sentence has 501 characters, 1 too many"); window.Step(); Equal((window.Host.Count(ClaimRows.Edit), window.Pages.Text("c1")!.Sentence), (0, longer));
        Equal(window.Pages.Sheet()!.Acts.Single(act => act.Act == ClaimPages.SaveAct).Why, "The sentence has 501 characters, 1 too many");
    }

    // --- the list ------------------------------------------------------------------------------------------------------

    private static void AdrP9TheListHidesNothing()
    {
        const string why = "verdict: no claim of this program has it; a newer program may have written it";
        var window = new P9Window(engine => { for (int id = 1; id <= 10; id++) engine.Script("claim number " + id); engine.Records.Remove(4); engine.Damaged[4] = why; engine.Script(7, "away", true); engine.Script(9, "links", new JsonArray("c4", "c7", "c1", "c99")); });
        ClaimLine[] lines = window.Pages.Lines().ToArray(); Equal(lines.Length, 10); Sequence(lines.Select(line => line.Id), ["c1", "c2", "c3", "c4", "c5", "c6", "c8", "c9", "c10", ""]);
        ClaimLine damaged = lines[3]; Check(damaged.Damaged && damaged.Words == "c4 is damaged: " + why && damaged.Verdict == null && damaged.By == null, "a damaged claim is shown as a sound one: " + damaged.Words);
        Equal((lines[9].Kind, lines[9].Words), (ClaimLineKind.Away, "put away · 1")); window.Pages.ToggleAway(); Equal(window.Pages.Lines()[^1].Id, "c7"); Check(window.Line("c7").Marks!.Contains("put away"), "a claim that was put away looks like the others"); window.Pages.ToggleAway();
        // The damaged page has its reason, no text and no act that would write it.
        ClaimSheet page = window.Open("c4"); Check(page.Text == null && page.Verdict == null && page.Notes.Contains("c4 is damaged") && page.Why.SequenceEqual([why]) && page.Acts.Count == 0, "the page of a damaged claim");
        Equal(window.Pages.Type("c4", ClaimText.Of("mended")), ClaimWords.NoText); Equal(window.Pages.PutAway("c4", true, P9Press), ClaimWords.NoText); Equal(window.Pages.Check("c4", P9Press), ClaimWords.NoText); Equal(window.Host.Count(ClaimRows.Edit) + window.Host.Count(ClaimRows.Check), 0);
        Sequence(window.Open("c9").Links, ["c4: damaged", "c7: put away", "c1", "c99: missing"]);
        // What the window looks for: the sentence or the number, the damaged and the put away among them.
        window.Pages.Find("number 1"); Sequence(window.Pages.Lines().Select(line => line.Id), ["c1", "c10"]); window.Pages.Find("C4"); Equal(window.Pages.Lines().Single().Id, "c4"); window.Pages.Find("number 7"); Equal(window.Pages.Lines().Single().Kind, ClaimLineKind.Away);
        window.Pages.Find("nothing"); Equal(window.Pages.Lines().Single().Kind, ClaimLineKind.Note); window.Pages.Find("");
        // Put away and brought back. It is never deleted.
        Equal(window.Pages.PutAway("c1", true, P9Press), null); window.Step(); Equal(window.Pages.Lines()[^1].Words, "put away · 2"); Equal(window.Pages.PutAway("c1", false, P9Press), null); window.Step(); Equal(window.Pages.Lines()[^1].Words, "put away · 1"); Equal(window.Engine.Records.Count, 9);
        // A row that this window cannot read hides no other.
        JsonElement torn = JsonDocument.Parse(new JsonObject { ["own"] = new JsonArray(window.Engine.Page(1), new JsonObject { ["id"] = "c2", ["state"] = "newer" }, 3, window.Engine.Page(3)) }.ToJsonString()).RootElement;
        IReadOnlyList<ClaimEntry> read = ClaimReadings.List(torn)!; Sequence(read.Select(entry => (entry.Id, entry.State)), [("c1", ClaimState.There), ("c2", ClaimState.Damaged), ("?", ClaimState.Damaged), ("c3", ClaimState.There)]);
        // A claim that is not there says so.
        Check(window.Open("c99").Notes.Contains("not read: there is no claim c99"), "a missing claim says nothing");
    }

    private static void AdrP9AHostWithoutClaimsSaysSo()
    {
        var window = new P9Window(engine => engine.Own = false); Equal(window.Pages.Note, RowWords.NotBuilt); Equal(window.Pages.Lines().Count, 0);
        string id = window.Pages.New(P9Press, "a claim"); Equal(window.Pages.Save(id, P9Press), RowWords.NotBuilt); Equal(window.Pages.Text(id)!.Sentence, "a claim"); Equal(window.Host.Count(ClaimRows.Make), 0);
        var none = new P9Window(); Equal((none.Pages.Note, none.Pages.Lines().Single().Words), (null, ClaimWords.NoClaims));
        // Before the first answer nothing is said to be empty.
        var early = new ClaimPages(new P9Host()); Equal((early.Note, early.Lines().Count), (ClaimWords.NotYet, 0));
    }

    // --- where a claim comes from ---------------------------------------------------------------------------------------

    private static void AdrP9TheOriginIsWrittenOnce()
    {
        var window = new P9Window(); string digest = P9Hex("state"), picture = P9Hex("screen"); window.Engine.Pictures.Add(picture);
        string number = window.Pages.New(P9Press, "N is 14 at step 1204", new ClaimOrigin.Solve("N is 14", digest, 1204, 1204, true, picture, 1_767_170_000));
        Equal((window.Pages.Current, window.Pages.Lines()[0].Words, window.Pages.Sheet()!.Typed), (number, "N is 14 at step 1204", true)); Check(window.Pages.Sheet()!.Origin!.Contains("N is 14 · step 1,204 · 1,204 turns · Jumble on · 2025-12-31", StringComparison.Ordinal), window.Pages.Sheet()!.Origin!);
        Equal(window.Pages.Check(number, P9Press), ClaimWords.SaveFirst); Equal(window.Pages.Save(number, P9Press), null); window.Step(); Equal((window.Pages.Current, window.Pages.UnsavedIds.Count, window.Pages.Lines().Count), ("c1", 0, 1));
        Check(JsonNode.DeepEquals(window.Host.Last(ClaimRows.Make), new JsonObject { ["claim"] = new JsonObject { ["sentence"] = "N is 14 at step 1204" },
            ["origin"] = new JsonObject { ["from"] = "solve", ["value"] = "N is 14", ["state"] = digest, ["turns"] = 1204, ["step"] = 1204, ["jumble"] = true, ["picture"] = picture, ["taken"] = 1_767_170_000 } }), "the claim is made as " + window.Host.Last(ClaimRows.Make).ToJsonString());
        // The check of it starts at the state of the number, and another state is said before the press.
        Equal(window.Pages.Form("c1").Digest, digest); Equal(window.Pages.FormNote("c1"), null); window.Pages.Fill("c1", window.Pages.Form("c1") with { Digest = P9Hex("other") }); Equal(window.Pages.FormNote("c1"), ClaimWords.OtherState);
        // By hand, with no origin; and from a file, by its bare name.
        string hand = window.Pages.New(P9Press); Equal(window.Pages.Save(hand, P9Press), "The sentence is blank"); window.Type(hand, "by hand"); window.Pages.Save(hand, P9Press); window.Step(); Check(!window.Host.Last(ClaimRows.Make).AsObject().ContainsKey("origin"), "an origin that is none is sent");
        byte[] bytes = Encoding.UTF8.GetBytes("a table"); string file = window.Pages.New(P9Press, "from a table", ClaimOrigin.Of(@"C:\Users\someone\tables\table.txt", bytes)); window.Pages.Save(file, P9Press); window.Step();
        Check(JsonNode.DeepEquals(window.Host.Last(ClaimRows.Make)["origin"], new JsonObject { ["from"] = "file", ["name"] = "table.txt", ["digest"] = Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant() }), "the file is named as " + window.Host.Last(ClaimRows.Make)["origin"]!.ToJsonString());
        // Whatever is edited, no edit names the origin, the revision or a verdict.
        window.Open("c1"); window.Type("c1", "another sentence"); window.Pages.Try("c1", "a run from elsewhere", P9Hex("elsewhere"), P9Press); window.Pages.Save("c1", P9Press); window.Step(); window.Pages.PutAway("c1", true, P9Press); window.Step();
        Check(window.Host.Sent.Where(one => one.Row == ClaimRows.Edit).SelectMany(one => one.Args["edit"]!.AsObject()).All(member => member.Key is "sentence" or "assumes" or "tried" or "pictures" or "links" or "check" or "away"), "an edit names another member");
        Equal((string)window.Engine.Records[1]["origin"]!["value"]!, "N is 14"); Sequence(window.Pages.Sheet()!.Tried, ["a run from elsewhere: missing"]);
        // Dropped before it was made: nothing was written, and nothing is left.
        int made = window.Engine.Records.Count; string gone = window.Pages.New(P9Press, "not kept"); Equal(window.Pages.Drop(gone, P9Press), null); window.Step(); Equal((window.Engine.Records.Count, window.Pages.Current, window.Pages.UnsavedIds.Count), (made, null, 0));
    }

    private static void AdrP9AMissingPictureSaysSo()
    {
        byte[] png = [0x89, (byte)'P', (byte)'N', (byte)'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]; string digest = ClaimLimits.Digest(png), screen = P9Hex("screen");
        var window = new P9Window(engine => engine.Script("N is 14", P9SolveOrigin(P9Hex("input"), P9Hex("screen")))); window.Open("c1"); Equal(window.Pages.Sheet()!.OriginPicture, ClaimWords.Missing); window.Engine.Pictures.Add(screen); window.Engine.Writes++; window.Step(); Equal(window.Pages.Sheet()!.OriginPicture, null);
        Equal(window.Pages.AddPicture("c1", @"C:\Users\someone\shot.png", "no picture"u8, P9Press), "it is no PNG picture"); Equal(window.Pages.AddPicture("c1", "shot.png", png.Concat(new byte[16 << 20]).ToArray(), P9Press), "the picture has 16,777,227 bytes, 11 too many");
        window.Host.NoGrant = "the file is gone"; Equal(window.Pages.AddPicture("c1", "shot.png", png, P9Press), "the file is gone"); Equal(window.Pages.Sheet()!.Pictures.Count, 0); window.Host.NoGrant = null;
        Equal(window.Pages.AddPicture("c1", @"C:\Users\someone\shot.png", png, P9Press), null); Equal(window.Pages.AddPicture("c1", "shot.png", png, P9Press), "the claim has this picture already"); window.Pages.Save("c1", P9Press); window.Step();
        Check(JsonNode.DeepEquals(window.Host.Last(ClaimRows.Edit)["edit"], new JsonObject { ["pictures"] = new JsonArray(new JsonObject { ["digest"] = digest, ["caption"] = "shot.png" }) }), "the picture goes out as " + window.Host.Last(ClaimRows.Edit).ToJsonString());
        Sequence(window.Pages.Sheet()!.Pictures, ["shot.png"]); window.Engine.Pictures.Remove(digest); window.Engine.Writes++; window.Step(); Sequence(window.Pages.Sheet()!.Pictures, ["shot.png: " + ClaimWords.Missing]);
        // Without a picture of the views the claim is made without one, and says so.
        var without = new P9Window(engine => engine.Script("N is 14", P9SolveOrigin(P9Hex("input")))); Equal(without.Open("c1").OriginPicture, ClaimWords.NoPicture);
    }

    private static void AdrP9AfterARestartTheRunIsMadeAgain()
    {
        P9Run run = new(); var window = new P9Window(engine => { engine.Script("claim A"); engine.Checked(1, run); run.Held = "recorded"; }); ClaimSheet sheet = window.Open("c1");
        Equal(sheet.Verdict, "not checked"); Check(sheet.Acts.Any(act => act.Act == ClaimPages.ReproduceAct), "the run cannot be made again");
        Equal(window.Pages.Reproduce("c1", P9Press), null); Equal((string)window.Host.Last(ClaimRows.Reproduce)["run"]!, run.Name); window.Step();
        Equal((window.Pages.Sheet()!.Verdict, window.Pages.Sheet()!.By), ("holds within on one instance", "checked by you")); Check(window.Pages.Sheet()!.Notes.Contains(ResearchWords.BytesEqual) && window.Pages.Sheet()!.Acts.All(act => act.Act != ClaimPages.ReproduceAct), "the page after the run was made again");
        Equal(window.Engine.Revision(1), 2, "making the run again wrote the claim");
    }

    // --- what never happens ---------------------------------------------------------------------------------------------

    // No row, no word and no type of this package leads into a solve. The list of rows is here on purpose: another one is a decision.
    private static void AdrP9NothingLeadsIntoASolve()
    {
        Sequence(ClaimRows.All, ["research.claim.make", "research.claim.edit", "research.claims", "research.check.run", "research.run.reproduce"]);
        IClaimHost desk = new ResearchDesk(new P9Session(), (_, _) => { }); bool refused = false; try { desk.Send("operation.preview", () => new { }, _ => { }); } catch (ArgumentException) { refused = true; } Check(refused, "the desk sends a row of the solve for a claim");
        foreach (string file in new[] { "ClaimPage.cs", "Examples.cs" })
        {
            string source = Regex.Replace(Read("app/Chrome/Model/" + file), @"//[^\n]*", "");
            foreach (string word in new[] { "IStepsHost", "SentCall", "IRailHost", "operation.", "session.", "macro.", "target.", "\"twist", "protection.", "Commit", "Preview", "using Godot", "File.Read", "File.Write" }) Check(!source.Contains(word, StringComparison.Ordinal), $"{file} has {word}");
        }
        // Every act of a page, whatever the claim's state, is one of this list.
        string[] acts = [ClaimPages.SaveAct, ClaimPages.CheckAct, ClaimPages.StopAct, ClaimPages.PictureAct, ClaimPages.AwayAct, ClaimPages.BackAct, ClaimPages.ReproduceAct, ClaimPages.DropAct, ClaimPages.OverAct];
        var window = new P9Window(engine => { engine.Script("claim A"); engine.Checked(1, new() { Held = "recorded" }); engine.Script("claim B"); engine.Script(2, "away", true); }); window.Open("c1"); window.Host.HoldChecks = true; window.StartCheck("c1"); window.Type("c1", "typed"); window.Engine.Script(1, "tried", new JsonArray()); window.Step(); window.Open("c2"); window.Pages.New(P9Press);
        string[] seen = new[] { "c1", "c2", "new 1" }.SelectMany(id => window.Pages.Sheet(id).Acts).Select(act => act.Act).Distinct().ToArray(); Check(seen.All(acts.Contains) && seen.Length == acts.Length, "the acts are " + string.Join(", ", seen));
    }

    private static void AdrP9NothingIsAskedWhileTheClaimsAreNotShown()
    {
        var window = new P9Window(engine => engine.Script("claim A")); window.Open("c1"); window.Step(); int asked = window.Host.Sent.Count, looks = window.Host.Looks;
        window.Step(20); Equal(window.Host.Sent.Count, asked, "a list that stands is asked for again"); Check(window.Host.Looks > looks, "the session is not asked whether a script moved it on");
        window.Pages.Shown(false); window.Engine.Script(1, "sentence", "claim B"); looks = window.Host.Looks; window.Step(20); Equal((window.Host.Sent.Count, window.Host.Looks), (asked, looks), "asked while it is not shown");
        Check(window.Pages.Sheet()!.Notes.Contains(ResearchWords.Earlier), "what was read before says nothing"); window.Pages.Shown(true); window.Step(); Equal(window.Pages.Sheet()!.Text!.Sentence, "claim B");
        // A save that was sent goes on to its end while the page is away.
        window.Host.Hold = true; window.Type("c1", "claim C"); window.Pages.Save("c1", P9Press); window.Pages.Shown(false); window.Host.Hold = false; window.Step(); Equal((string)window.Engine.Records[1]["sentence"]!, "claim C");
    }

    // --- the desk ------------------------------------------------------------------------------------------------------

    // The host's research session over the same engine, one job at a time, with the envelopes that the host recorded.
    private sealed class P9Session : IResearchHost
    {
        public readonly P9Engine Engine = new();
        public readonly List<(string Row, string Args)> Sent = new();
        public readonly Dictionary<string, string> Files = new();
        /// <summary>Hold: a claim's row is at work. Late: a stop comes after the row was written, and stops nothing. Gone: the worker died.</summary>
        public bool Hold, Late;
        public string? Gone;
        private bool open;
        private readonly JsonObject cases = ResearchCases(), grants = new();
        private readonly Dictionary<string, (string Row, JsonNode Args, object? Asked, JsonNode? Reading)> jobs = new();
        private readonly HashSet<string> stopped = new();
        private ulong job = 200;
        private JsonNode Revision { get { JsonNode at = cases["open"]!["revision"]!.DeepClone(); at["workspace"] = Engine.Writes; return at; } }
        private static ResearchReply Told(JsonNode answer) => new(answer.ToJsonString(), null);
        public bool? Session(string folder) => true;
        public ResearchReply Open(string folder, bool again) { grants.Clear(); Engine.Granted.Clear(); jobs.Clear(); open = true; return Told(new JsonObject { ["job"] = ++job }); }
        // What is at work is done or stopped before the session goes, and nothing of it can be read then.
        public ResearchReply Close() { Work(true); open = false; return Told(new JsonObject()); }
        public ResearchReply Cancel(ulong of) { if (!Late) stopped.Add("c" + of); return Told(new JsonObject()); }
        private bool Works(string command) => jobs[command] is (var row, _, _, null) && !stopped.Contains(command) && ClaimRows.All.Contains(row);
        private void Work(bool all) { foreach (string command in jobs.Keys.ToArray()) if (Works(command) && (all || !Hold || jobs[command].Row == ClaimRows.Read)) Do(command); }
        private void Do(string command)
        {
            var (row, args, asked, _) = jobs[command];
            var (answer, code, detail) = ClaimRows.All.Contains(row) && !(row == ClaimRows.Read && args["stage"] == null && args["group"] == null) ? Engine.Row(row, args, asked)
                : (cases[row == ResearchRows.Claims ? "claims, ready" : row == ResearchRows.Runs ? "runs, checked" : row == ResearchDesk.Import ? "import" : "inventory"]!["answer"]!["answer"]!.DeepClone(), null, null);
            jobs[command] = (row, args, asked, new JsonObject { ["answer"] = answer, ["code"] = code, ["detail"] = detail });
        }
        public ResearchReply Grant(string name, string path, bool write) { if (name.StartsWith("picture/", StringComparison.Ordinal)) { if (!File.Exists(path)) return new(null, "KN4:persistence.io: cannot read " + path); Engine.Granted.Add(name["picture/".Length..]); } Files[name] = path; grants[name] = new JsonObject { ["job"] = ++job, ["name"] = name, ["state"] = "ready", ["sha256"] = P9Hex(name) }; return Told(new JsonObject { ["job"] = job }); }
        public ResearchReply Palette() => Told(cases["palette"]!.DeepClone());
        public ResearchReply Invoke(string row, string args) { Sent.Add((row, args)); JsonNode given = JsonNode.Parse(args)!; jobs["c" + ++job] = (row, given, Engine.Asked(row, given), null); return Told(new JsonObject { ["command"] = "c" + job, ["request"] = "r", ["job"] = job }); }
        public ResearchReply Status() { if (Gone != null) return new(null, Gone); Work(false); JsonNode status = cases["open"]!.DeepClone(); status["revision"] = Revision; status["live_jobs"] = jobs.Keys.Count(Works); status["grants"] = grants.DeepClone(); return Told(status); }
        public ResearchReply Read(string command, string request)
        {
            if (!open) return new(null, "KN5:input.no_session: no research session is open");
            Work(false); var row = jobs[command].Row;
            JsonNode reading = cases["claims, ready"]!.DeepClone(); (reading["state"], reading["code"], reading["detail"], reading["answer"]) = ("loading", null, null, null);
            if (stopped.Contains(command)) (reading["state"], reading["code"]) = ("error", "KN7:cancelled.by_user");
            else if (!Hold || !ClaimRows.All.Contains(row) || row == ClaimRows.Read)
            {
                if (jobs[command].Reading == null) Do(command);
                JsonNode done = jobs[command].Reading!;
                if (done["answer"] is { } told) (reading["state"], reading["answer"]) = ("current", new JsonObject { ["row"] = row, ["revision"] = Revision, ["research"] = "name 0", ["answer"] = told.DeepClone() });
                else (reading["state"], reading["code"], reading["detail"]) = ("error", (string)done["code"]!, (string)done["detail"]!);
            }
            reading["current_revision"] = Revision; reading["current_research"] = "name 0";
            return Told(reading);
        }
    }

    private sealed class P9Desk
    {
        public readonly P9Session Host = new(); public readonly List<string> Said = new(); public readonly ResearchDesk Desk; public double Now;
        public P9Desk() => Desk = new ResearchDesk(Host, (words, _) => Said.Add(words));
        public ClaimPages Claims => Desk.Claims ?? throw new InvalidOperationException("no research is open: " + Desk.Why);
        public P9Desk Step(int times = 60) { for (int i = 0; i < times; i++) { Desk.Step(Now += .25); Desk.Claims?.Step(Now); } return this; }
        public P9Desk Open(string folder) { Desk.Open(ResearchHome + folder, true); Step(4); Claims.Shown(true); return Step(); }
    }

    private static void AdrP9TheDeskCarriesTheClaims()
    {
        var desk = new P9Desk(); desk.Host.Engine.Script("claim A"); desk.Host.Engine.Script("claim B"); desk.Open("first"); ClaimPages claims = desk.Claims;
        Sequence(claims.Lines().Select(line => line.Words), ["claim A", "claim B"]); Equal(claims.Note, null); claims.Open("c1"); desk.Step(); Equal(claims.Sheet()!.Verdict, "not checked");
        claims.Type("c1", claims.Text("c1")! with { Sentence = "claim A, saved" }); Equal(claims.Save("c1", P9Press), null); desk.Step(); Equal(((string)desk.Host.Engine.Records[1]["sentence"]!, claims.Sheet()!.Typed), ("claim A, saved", false));
        // The whole way of a check: run, put in, read. The pane's own lists go on beside it.
        claims.Fill("c1", ClaimForm.Empty with { Checker = "s15.macro", Certificate = "R01.json", Digest = P9Hex("input") }); desk.Host.Hold = true; Equal(claims.Check("c1", P9Press), null); desk.Step(); Equal(claims.Sheet()!.Running, ClaimWords.Running);
        Equal(claims.Check("c1", P9Press), ResearchDesk.Busy, "a second check beside the first"); Equal(claims.Sheet()!.Running, ClaimWords.Running); claims.Open("c2"); desk.Host.Hold = false; desk.Step();
        Equal((claims.Lines()[0].Verdict, claims.Lines()[0].By, claims.Lines()[1].Verdict, claims.Sheet()!.Text!.Sentence), ("holds within on one instance", "checked by you", "not checked", "claim B")); Check(desk.Desk.Model!.Claims.Count > 0, "the shipped claims are gone");
        // A refusal is said without its code, and the text stays.
        claims.Open("c2"); desk.Step(); claims.Type("c2", claims.Text("c2")! with { Sentence = "claim B, typed" }); desk.Host.Engine.Script(2, "sentence", "a script's"); claims.Save("c2", P9Press); desk.Step();
        Check(claims.Sheet()!.Notes.Contains("not saved: c2 is at revision 2; this edit was made at revision 1") && claims.Text("c2")!.Sentence == "claim B, typed", "the refusal: " + string.Join(" | ", claims.Sheet()!.Notes)); P9Reads(claims);
        // A script's own row moves the session on, and the shown list follows without a press.
        desk.Host.Engine.Script("claim C"); desk.Step(); Equal(claims.Lines().Count, 3, "a claim that a script made is not listed");
        Check(desk.Host.Sent.All(one => ClaimRows.All.Contains(one.Row) || one.Row.StartsWith("research.", StringComparison.Ordinal)), "another row went out");
    }

    private static void AdrP9TheDeskStopsAndKeepsWhatIsTyped()
    {
        var desk = new P9Desk(); desk.Host.Engine.Script("claim A"); desk.Open("first"); ClaimPages first = desk.Claims; first.Open("c1"); desk.Step();
        first.Fill("c1", ClaimForm.Empty with { Checker = "s15.macro", Certificate = "R01.json", Digest = P9Hex("input") }); desk.Host.Hold = true; first.Check("c1", P9Press); desk.Step(4);
        // A save waits behind the check. The stop ends both, and says so of both; the text is not lost.
        first.Type("c1", first.Text("c1")! with { Sentence = "typed" }); first.Save("c1", P9Press); first.Stop(P9Press); desk.Host.Hold = false; desk.Step();
        Equal((first.Sheet()!.Running, first.Text("c1")!.Sentence, first.Sheet()!.Typed, (string)desk.Host.Engine.Records[1]["check"]!["kind"]!), (null, "typed", true, "none")); Check(first.Sheet()!.Notes.Any(note => note.Contains("stopped", StringComparison.Ordinal)), "nothing is said of the stop");
        // The session closes with a text that is not saved. It is not in another folder's claims, and there again in its own.
        string made = first.New(P9Press, "not made yet"); desk.Desk.Close(); desk.Step(); Equal(desk.Desk.Claims, null); desk.Open("second"); Equal(desk.Claims.UnsavedIds.Count, 0); desk.Desk.Close(); desk.Step();
        desk.Open("first"); ClaimPages again = desk.Claims; Check(!ReferenceEquals(first, again), "the claims of a closed session go on"); Sequence(again.UnsavedIds.Order(), ["c1", made]); Equal((again.Text("c1")!.Sentence, again.Text(made)!.Sentence), ("typed", "not made yet"));
        again.Open("c1"); desk.Step(); Equal(again.Save("c1", P9Press), null); Equal(again.Save(made, P9Press), null); desk.Step(); Equal(((string)desk.Host.Engine.Records[1]["sentence"]!, (string)desk.Host.Engine.Records[2]["sentence"]!, again.UnsavedIds.Count), ("typed", "not made yet", 0));
        Check(again.New(P9Press) != made, "a new claim has the number of one before");
    }

    // What the window asks about before it ends: every claim that is typed in, with its folder.
    private static string P9Unsaved(P9Desk desk) => string.Join("; ", desk.Desk.Unsaved.Select(one => one.Folder[ResearchHome.Length..] + ": " + string.Join(", ", one.Claims)).Order(StringComparer.Ordinal));

    private static void AdrP9WhatIsTypedIsListedUntilItIsSaved()
    {
        var desk = new P9Desk(); desk.Host.Engine.Script("claim A"); Equal(P9Unsaved(desk), ""); desk.Open("first"); desk.Claims.Open("c1"); desk.Step(); Equal(P9Unsaved(desk), "");
        desk.Claims.Type("c1", desk.Claims.Text("c1")! with { Sentence = "typed" }); Equal(P9Unsaved(desk), "first: c1");
        desk.Desk.Close(); Equal((desk.Desk.Phase, P9Unsaved(desk)), (DeskPhase.Closing, "first: c1"), "a close loses what was typed"); desk.Step(); Equal((desk.Desk.Phase, P9Unsaved(desk)), (DeskPhase.Closed, "first: c1"), "a closed session loses what was typed");
        // Another folder's stand beside it, also where its worker died or its opening fails.
        desk.Open("second"); string made = desk.Claims.New(P9Press, "b"); Equal(P9Unsaved(desk), "first: c1; second: " + made); desk.Host.Gone = "the worker is gone"; desk.Step(); Equal((desk.Desk.Phase, P9Unsaved(desk)), (DeskPhase.Closed, "first: c1; second: " + made));
        desk.Desk.Open(ResearchHome + "first", true); desk.Step(); Equal((desk.Desk.Phase, P9Unsaved(desk)), (DeskPhase.Closed, "first: c1; second: " + made), "an opening that failed loses it"); desk.Host.Gone = null;
        // The program's end is the last of it, and until then it is listed. Only a save or the solver's own Drop takes one out.
        desk.Open("first"); Equal(P9Unsaved(desk), "first: c1; second: " + made); desk.Claims.Open("c1"); desk.Step(); Equal(desk.Claims.Save("c1", P9Press), null); desk.Step(); Equal(P9Unsaved(desk), "second: " + made); desk.Desk.Close(); desk.Step();
        desk.Open("second"); desk.Claims.Drop(made, P9Press); Equal(P9Unsaved(desk), ""); desk.Desk.Shut(); Equal(P9Unsaved(desk), "");
        // The question at the window's end names the folder by its own name alone, and a yes to it is for these texts and no later one.
        desk.Open("second"); made = desk.Claims.New(P9Press, "b"); var asked = desk.Desk.Losing; Equal((asked.Count, asked[0].Words), (1, "1 claim not saved in second")); Check(desk.Desk.Losing.SequenceEqual(asked), "a look at it changes it");
        desk.Claims.Type(made, desk.Claims.Text(made)! with { Assumes = ["N is even"] }); Check(!desk.Desk.Losing.SequenceEqual(asked), "a yes to the text before"); desk.Claims.New(P9Press, "d"); asked = desk.Desk.Losing;
        desk.Desk.Close(); desk.Step(); Equal(string.Join("; ", desk.Desk.Losing.Select(one => one.Words)), "2 claims not saved in second"); Equal(desk.Desk.Losing[0].Of, asked[0].Of); Check(!asked[0].Of.Contains(ResearchHome, StringComparison.Ordinal), "a place in it");
        // The window's own question has them: the line of the shell is there, and only there, as another solve takes none of them.
        Equal(Regex.Count(Repo(K2P4Shell + "ShellAdapters.Services.cs"), @"ShellAdapters\.Research\.Unsaved"), 1); Check(Regex.IsMatch(Repo(K2P4Shell + "ShellAdapters.Services.cs").Split("private static IEnumerable<Loss> OfTheWindow()")[1], @"^\s*\{[^{}]*foreach \(var claim in ShellAdapters\.Research\.Unsaved\)\s*\{\s*yield return claim;"), "the quit does not ask");
    }

    private static void AdrP9ASaveOnItsWayAtACloseIsMadeOnce()
    {
        // The stop that a close sends comes too late: the claim is written. It is known as soon as the session is closed.
        var desk = new P9Desk(); desk.Open("first"); string made = desk.Claims.New(P9Press, "N falls"); desk.Host.Hold = desk.Host.Late = true; Equal(desk.Claims.Save(made, P9Press), null); desk.Step(4);
        desk.Desk.Close(); Equal(P9Unsaved(desk), "first: " + made, "nothing says that it is written yet"); desk.Step(4); Equal(desk.Desk.Phase, DeskPhase.Closing); desk.Host.Hold = false; desk.Step(); Equal((desk.Desk.Phase, P9Unsaved(desk), desk.Host.Engine.Records.Count), (DeskPhase.Closed, "", 1));
        desk.Open("first"); Equal((desk.Claims.UnsavedIds.Count, desk.Claims.Lines().Count(line => line.Kind == ClaimLineKind.Claim), desk.Host.Engine.Records.Count), (0, 1, 1), "the claim is there twice");
        // What was typed on the way is typed in the claim that was made.
        string next = desk.Claims.New(P9Press, "N stays"); desk.Host.Hold = true; desk.Claims.Save(next, P9Press); desk.Step(4); desk.Claims.Type(next, desk.Claims.Text(next)! with { Sentence = "N stays at 9" }); desk.Desk.Close(); desk.Host.Hold = false; desk.Step(); Equal(P9Unsaved(desk), "first: c2");
        desk.Open("first"); desk.Claims.Open("c2"); desk.Step(); Equal((desk.Claims.Text("c2")!.Sentence, desk.Claims.Save("c2", P9Press)), ("N stays at 9", null)); desk.Step(); Equal(((string)desk.Host.Engine.Records[2]["sentence"]!, desk.Host.Engine.Records.Count, desk.Claims.UnsavedIds.Count), ("N stays at 9", 2, 0));
        // A stop that came in time: nothing was written, and the text waits.
        desk.Host.Late = false; string left = desk.Claims.New(P9Press, "N grows"); desk.Host.Hold = true; desk.Claims.Save(left, P9Press); desk.Step(4); desk.Desk.Close(); desk.Host.Hold = false; desk.Step(); Equal((P9Unsaved(desk), desk.Host.Engine.Records.Count), ("first: " + left, 2));
        desk.Open("first"); Equal(desk.Claims.Save(left, P9Press), null); desk.Step(); Equal((desk.Host.Engine.Records.Count, desk.Claims.UnsavedIds.Count), (3, 0));
    }

    private static void AdrP9ASaveThatNobodySawEndIsNotMadeTwice()
    {
        // The worker died over the save, and the claim may be written: the same press again asks first.
        var desk = new P9Desk(); desk.Open("first"); string made = desk.Claims.New(P9Press, "N falls"); desk.Host.Hold = desk.Host.Late = true; desk.Claims.Save(made, P9Press); desk.Step(4); desk.Host.Gone = "the worker is gone"; desk.Step(); Equal((desk.Desk.Phase, P9Unsaved(desk), desk.Host.Engine.Records.Count), (DeskPhase.Closed, "first: " + made, 1));
        desk.Host.Gone = null; desk.Host.Hold = desk.Host.Late = false; desk.Open("first"); string? why = desk.Claims.Save(made, P9Press); desk.Step(); Equal((why, desk.Host.Engine.Records.Count, desk.Claims.Text(made)!.Sentence), ("c1 has this sentence: press Save again for another claim", 1, "N falls"));
        Equal(desk.Claims.Save(made, P9Press), null); desk.Step(); Equal(desk.Host.Engine.Records.Count, 2);
        // Where the claim was not written, one press is enough; and nothing is asked before the list is there to tell.
        string other = desk.Claims.New(P9Press, "N grows"); desk.Host.Hold = true; desk.Claims.Save(other, P9Press); desk.Step(4); desk.Host.Gone = "the worker is gone"; desk.Step(); int records = desk.Host.Engine.Records.Count; foreach (int id in desk.Host.Engine.Records.Where(one => (string)one.Value["sentence"]! == "N grows").Select(one => one.Key).ToArray()) { desk.Host.Engine.Records.Remove(id); records--; }
        desk.Host.Gone = null; desk.Host.Hold = false; desk.Desk.Open(ResearchHome + "first", true); desk.Step(2); Equal(desk.Claims.Save(other, P9Press), ClaimWords.NotRead); desk.Claims.Shown(true); desk.Step(); Equal(desk.Claims.Save(other, P9Press), null); desk.Step(); Equal(desk.Host.Engine.Records.Count, records + 1);
    }

    private static void AdrP9AnUnsavedPictureOutlivesAClose()
    {
        using var folder = new TestFolder(); byte[] png = [0x89, (byte)'P', (byte)'N', (byte)'G', 0x0d, 0x0a, 0x1a, 0x0a, 7], view = [.. png, 8]; string digest = ClaimLimits.Digest(png), shot = Path.Combine(folder.Path, "shot.png"), seen = Path.Combine(folder.Path, "view.png"); File.WriteAllBytes(shot, png); File.WriteAllBytes(seen, view);
        var desk = new P9Desk(); desk.Open("first"); string made = desk.Claims.New(P9Press, "N falls"); Equal(desk.Claims.AddPicture(made, shot, png, P9Press), null); Equal(desk.Claims.AddPicture(made, shot, png, P9Press), "the claim has this picture already"); desk.Step(); desk.Desk.Close(); desk.Step();
        // The session gets it again by itself as long as its file is there.
        desk.Open("first"); Equal(desk.Claims.Save(made, P9Press), null); desk.Step(); Equal((desk.Claims.UnsavedIds.Count, desk.Host.Engine.Pictures.Contains(digest)), (0, true), string.Join(" ", desk.Claims.Sheet("c1").Notes));
        // Its file is gone: the save says which one is wanted, and the picture that is added again is taken, and is there once.
        byte[] late = [.. png, 9]; string lost = Path.Combine(folder.Path, "lost.png"); File.WriteAllBytes(lost, late); string next = desk.Claims.New(P9Press, "N stays"); desk.Claims.AddPicture(next, lost, late, P9Press); desk.Step(); desk.Desk.Close(); desk.Step(); File.Delete(lost);
        desk.Open("first"); desk.Claims.Save(next, P9Press); desk.Step(); Equal(P9Unsaved(desk), "first: " + next); Check(desk.Claims.Sheet(next).Notes.Contains("not saved: add the picture lost.png again"), string.Join(" | ", desk.Claims.Sheet(next).Notes));
        File.WriteAllBytes(lost, late); Equal(desk.Claims.AddPicture(next, lost, late, P9Press), null); Equal(desk.Claims.Text(next)!.Pictures.Count, 1); desk.Step(); Equal(desk.Claims.Save(next, P9Press), null); desk.Step(); Equal((desk.Claims.UnsavedIds.Count, desk.Host.Engine.Records.Count), (0, 2));
        // The picture of the view that a number was taken from cannot be taken a second time: without its file the claim is made without it, and says so before.
        string sight = ClaimLimits.Digest(view); Equal(((IClaimHost)desk.Desk).Show(sight, seen), null); string of = desk.Claims.New(P9Press, "N is 9", new ClaimOrigin.Solve("N is 9", P9Hex("state"), 40, 12, false, sight, 1_767_170_000)); desk.Step(); desk.Desk.Close(); desk.Step(); File.Delete(seen);
        desk.Open("first"); desk.Claims.Save(of, P9Press); desk.Step(); Check(desk.Claims.Sheet(of).Notes.Contains("not saved: the picture of the view is gone, press Save again to go without it"), string.Join(" | ", desk.Claims.Sheet(of).Notes)); Equal(desk.Claims.Sheet(of).OriginPicture, ClaimWords.NoPicture);
        desk.Claims.Save(of, P9Press); desk.Step(); Equal((desk.Claims.UnsavedIds.Count, (string?)desk.Host.Engine.Records[3]["origin"]!["picture"], (string)desk.Host.Engine.Records[3]["origin"]!["value"]!), (0, null, "N is 9"));
        Check(desk.Said.Concat(desk.Claims.Sheet(next).Words).All(words => !words.Contains(folder.Path, StringComparison.OrdinalIgnoreCase)), "a place of the disk is said");
    }

    private static void AdrP9AClaimsPictureIsNoFileOfAnImport()
    {
        using var folder = new TestFolder(); byte[] png = [0x89, (byte)'P', (byte)'N', (byte)'G', 0x0d, 0x0a, 0x1a, 0x0a, 7]; string digest = ClaimLimits.Digest(png), shot = Path.Combine(folder.Path, "shot.png"); File.WriteAllBytes(shot, png);
        var desk = new P9Desk(); desk.Host.Engine.Script("claim A"); desk.Desk.Open(folder.Path, true); desk.Step(4); desk.Claims.Shown(true); desk.Step(); desk.Claims.Open("c1"); desk.Step();
        Equal(desk.Claims.AddPicture("c1", shot, png, P9Press), null); desk.Step(); Equal(desk.Host.Files["picture/" + digest], shot); Equal(desk.Claims.Save("c1", P9Press), null); desk.Step(); Sequence(desk.Claims.Sheet()!.Pictures, ["shot.png"]);
        Equal(desk.Desk.Controls().Single(control => control.Action == ResearchDesk.ImportAction).Why, "add files first", "a picture counts as a file of the archive"); Equal(desk.Desk.FileOf(digest), digest, "a check may name a claim's picture");
        desk.Desk.ImportBy(Path.Combine(folder.Path, "MANIFEST.json")); desk.Step(); JsonNode import = JsonNode.Parse(desk.Host.Sent.Last(one => one.Row == ResearchDesk.Import).Args)!; Equal(import["members"]!.AsArray().Count, 0, "an import takes a claim's picture along");
        // The picture comes back from the session's folder as it was put in, or not at all.
        string kept = Path.Combine(folder.Path, "research", "pictures"); Directory.CreateDirectory(kept); Equal(desk.Desk.Picture(digest), null); File.WriteAllBytes(Path.Combine(kept, digest + ".png"), png); Check(desk.Desk.Picture(digest)!.SequenceEqual(png), "the picture is another one");
        File.WriteAllBytes(Path.Combine(kept, digest + ".png"), [.. png, 1]); Equal(desk.Desk.Picture(digest), null, "a changed picture is shown"); Equal(desk.Desk.Picture("../../shot"), null); Check(desk.Said.Concat(desk.Claims.Sheet()!.Words).All(words => !words.Contains(folder.Path, StringComparison.OrdinalIgnoreCase)), "a place of the disk is said");
    }

    // --- the examples --------------------------------------------------------------------------------------------------

    private static IReadOnlyDictionary<string, string> P9Texts => Examples.Ids.ToDictionary(id => id, id => Read($"data/design/examples/{id}.6cs").Replace("\r\n", "\n", StringComparison.Ordinal));
    private static readonly Lazy<StripPlaces> P9Tables = new(() => StripPlaces.Load(Path.Combine(Root!, "assets")));

    private sealed class P9Page
    {
        public readonly K2RailHost Host = new(); public readonly Examples Examples; public ExampleTrend? Line; public bool Tables = true; public double Now; public long Step1 = 12;
        public P9Page()
        {
            Examples = new(new(Host, CapLayout.Read(Repo("tools/looklab/data/samples/jumble/cap-layout.json")), MeetingCaps.Read(Repo("tools/looklab/data/samples/jumble/meeting-caps.json")), () => Tables ? P9Tables.Value : null, () => Line, () => new(Host.Moment.Digest, 40, Step1, false)), P9Texts);
            Examples.Shown(true); Examples.Take(Host.Moment); Step();
        }
        public P9Page Step(double seconds = .2) { Examples.Step(Now += seconds); return this; }
        public ExampleTile Set(string id, params int[] to) { for (int i = 0; i < to.Length; i++) Examples.Drag(id, i, to[i]); Step(); return Examples.Tile(id); }
        public void N(params long?[] all) { Line = new(Host.Moment.Digest, all.Select((n, i) => ((long)(10 + 2 * i), n)).ToArray()); Step1 = 10 + 2 * (all.Length - 1); }
    }

    // Each number at both ends, against a count of the test's own from the program's files.
    private static void AdrP9ExamplesAreRightAtBothEnds()
    {
        var page = new P9Page(); page.N(9, 7, 5); page.Step(); Examples examples = page.Examples; JsonNode orbits = page.Host.Counts["facts"]!["orbits"]!;
        foreach (int orbit in new[] { 0, 34 })
        {
            ExamplePicture picture = page.Set(Examples.Orbits, orbit).Picture!; Equal(picture.Marks.Count, 35);
            for (int of = 0; of < 35; of++) { JsonNode row = orbits[of]!; Equal(picture.Marks[of].Value, (int)row["moved"]! + (int)row["turned"]! + (int)row["off_lattice"]!, OrbitAtlas.Name(of)); }
            Equal(picture.Marks.Single(mark => mark.Chosen).Of, orbit); Check(picture.Words.StartsWith(OrbitAtlas.Name(orbit) + ": ", StringComparison.Ordinal), picture.Words);
        }
        foreach (var (at, words) in new[] { (0, "N is 9 at step 10"), (2, "N is 5 at step 14") }) Equal(page.Set(Examples.Trend, at).Picture!.Words, words);

        // The normals of the cells: a cell's four nearest share a face with it. Meeting caps are the relation of the file, both ways.
        float[] normals = System.Runtime.InteropServices.MemoryMarshal.Cast<byte, float>(File.ReadAllBytes(Path.Combine(Root, "assets/cell_normals.f32"))).ToArray(); double Dot(int a, int b) => Enumerable.Range(0, 4).Sum(i => (double)normals[4 * a + i] * normals[4 * b + i]);
        int[][] near = Enumerable.Range(0, 600).Select(cell => Enumerable.Range(0, 600).Where(other => other != cell).OrderByDescending(other => Dot(cell, other)).Take(4).ToArray()).ToArray(); JsonNode meeting = JsonNode.Parse(Repo("tools/looklab/data/samples/jumble/meeting-caps.json"))!["caps"]!;
        foreach (int cell in new[] { 0, 599 })
        {
            ExamplePicture meets = page.Set(Examples.Meeting, cell).Picture!; int[] slow = Enumerable.Range(0, 600).Where(other => meeting[other]!.AsArray().Any(one => (int)one! == cell)).ToArray();
            Sequence(meets.Marks.Where(mark => !mark.Chosen).Select(mark => (int)mark.Of).Order(), slow, "the caps that meet " + CapNaming.Cell(cell)); Equal(meets.Words, $"80 caps meet {CapNaming.Cell(cell)}"); Equal(slow.Length, 80);
            var reached = new HashSet<int> { cell }; int[] slowSteps = new int[600]; for (int step = 1; reached.Count < 600; step++) foreach (int next in reached.SelectMany(at => near[at]).Except(reached).ToArray()) { slowSteps[next] = step; reached.Add(next); }
            foreach (int steps in new[] { 0, 1, 15 })
            {
                ExamplePicture shells = page.Set(Examples.Shells, cell, steps).Picture!; Sequence(shells.Marks.Select(mark => (int)mark.Value!.Value), slowSteps, "the steps from " + CapNaming.Cell(cell)); Equal(shells.Marks.Count(mark => mark.Chosen), slowSteps.Count(step => step == steps));
                Equal(shells.Words, (steps == 1 ? "4 cells are 1 step from " : $"1 cell is {steps} steps from ") + CapNaming.Cell(cell));
            }
        }
        foreach (int ring in new[] { 0, 19 })
        {
            int[] cells = page.Set(Examples.Ring, ring).Picture!.Marks.Select(mark => (int)mark.Of).ToArray(); Equal(cells.Distinct().Count(), 30); Check(cells.Select((cell, i) => near[cell].Contains(cells[(i + 1) % 30])).All(beside => beside), "a cell of the ring is not beside the one before");
        }
        // The turns: each cycle taken as a permutation of the five corners is even, all sixty differ, and its order gives its angle.
        ExamplePicture turns = page.Set(Examples.Turns, 59).Picture!; var seen = new HashSet<string>(); int kept = 0;
        foreach (ExampleMark mark in turns.Marks)
        {
            string cycles = mark.Of == 0 ? "" : mark.Words[..mark.Words.IndexOf(' ')]; int[] to = Enumerable.Range(0, 5).ToArray(); foreach (string group in cycles.Trim('(', ')').Split(")(")) for (int i = 0; i < group.Length; i++) to["0abcd".IndexOf(group[i])] = "0abcd".IndexOf(group[(i + 1) % group.Length]);
            int order = 1; for (int[] at = to; !at.SequenceEqual(Enumerable.Range(0, 5)); at = at.Select(x => to[x]).ToArray()) order++; int swaps = Enumerable.Range(0, 5).Sum(i => Enumerable.Range(i + 1, 4 - i).Count(j => to[i] > to[j]));
            Check(seen.Add(string.Concat(to)) && swaps % 2 == 0 && mark.Value * order % 360 == 0 && (order == 1) == (mark.Value == 0), $"turn {mark.Of}: {mark.Words}"); Equal(Examples.Turn((int)mark.Of).Lattice, to[0] == 0, mark.Words); kept += to[0] == 0 ? 1 : 0;
        }
        Equal((seen.Count, kept), (60, 12)); Equal(page.Set(Examples.Turns, 0).Picture!.Words, "no turn: every corner stays"); Check(examples.Tiles.All(tile => tile is { Stands: true, Note: null }), "a tile stands that says something: " + string.Join(" | ", examples.Tiles.Select(tile => tile.Note)));
        Check(examples.Tiles.SelectMany(tile => tile.Picture!.Marks.Select(mark => mark.Words).Append(tile.Picture.Words).Append(tile.Title)).All(words => !P9NoWords.IsMatch(words)), "an example says a word that no part says");
    }

    // After a commit, and after its undo, the picture is an earlier state's until it is read again.
    private static void AdrP9AnExampleOfAnEarlierStateSaysSo()
    {
        var page = new P9Page(); page.N(9, 7); page.Step(); ExampleTile orbits = page.Examples.Tile(Examples.Orbits), trend = page.Examples.Tile(Examples.Trend); Check(orbits.Stands && trend.Stands, "the pictures are not there"); long left = orbits.Picture!.Marks[0].Value!.Value;
        foreach (int home in new[] { 0, 1 })
        {
            page.Host.Home(0, home); page.Examples.Take(page.Host.Moment); Equal((orbits.Note, trend.Note, orbits.Stands, trend.Stands), (SolveRail.EarlierState, SolveRail.EarlierState, false, false)); Check(page.Examples.OwnView(Examples.Orbits).Text == null && page.Examples.Claim(Examples.Orbits, 1, null).Sentence == null, "an earlier state's number goes on");
            page.Step(); Equal(orbits.Note, null); Equal(orbits.Picture!.Marks[0].Value, (int)page.Host.Counts["facts"]!["orbits"]![0]!["pieces"]! - home); Equal(trend.Note, SolveRail.EarlierState, "the line of the state before stands as the present one"); page.N(9, 7, 6); page.Step(); Equal((trend.Note, trend.Picture!.Words), (null, "N is 6 at step 14"));
        }
        // The line that is being read again says so, and one that stops says why.
        page.Line = page.Line! with { Earlier = true }; page.Step(); Equal(trend.Note, SolveRail.EarlierState); page.Line = new(page.Host.Moment.Digest, [], Why: "the host is gone"); page.Step(); Check(trend.Note!.StartsWith("the host is gone", StringComparison.Ordinal), trend.Note);
        // Another solve leaves nothing of the one before, and no solve says so.
        page.Host.Opening = "o2"; page.Examples.Take(page.Host.Moment); Check(orbits.Picture == null && trend.Picture == null, "the picture of another solve stands"); page.Examples.Take(null); page.Step(); Equal((orbits.Picture, orbits.Note), (null, SessionRows.NoSession)); Check(page.Examples.Tile(Examples.Ring).Stands, "the geometry waits for a solve");
    }

    private static void AdrP9AnExampleThatIsNotReadIsNotTheNewNumbers()
    {
        var page = new P9Page(); ExampleTile orbits = page.Examples.Tile(Examples.Orbits); page.Host.Fails = "the disk is gone"; page.Host.State++; page.Examples.Take(page.Host.Moment); page.Set(Examples.Orbits, 5);
        Check(!orbits.Stands && orbits.Picture!.Numbers[0] == 0 && orbits.Note!.Contains("the picture is of O00", StringComparison.Ordinal) && orbits.Note.Contains(SolveRail.EarlierState, StringComparison.Ordinal) && orbits.Note.StartsWith("not read: ", StringComparison.Ordinal), "the new number stands over the old picture: " + orbits.Note);
        Check(page.Examples.OwnView(Examples.Orbits).Text == null, "an own view has numbers that were not read"); int reads = page.Host.Reads; for (int i = 0; i < 20; i++) page.Step(); Equal(page.Host.Reads, reads, "a reading that failed is asked for at every step");
        // Unknown is not zero.
        var unknown = new P9Page(); unknown.Host.Counts["facts"] = null; unknown.Host.State++; unknown.Examples.Take(unknown.Host.Moment); unknown.Step(); Check(unknown.Examples.Tile(Examples.Orbits).Note!.StartsWith(SolveRail.NotKnown, StringComparison.Ordinal), "an unknown count is shown"); Equal(unknown.Examples.OwnView(Examples.Orbits).Text, null);
        unknown.N(4, null); unknown.Step(); ExampleTile trend = unknown.Examples.Tile(Examples.Trend); Equal((trend.Picture!.Words, trend.Picture.Marks[1].Value), ("N at step 12 is not known yet", null)); Equal(unknown.Examples.OwnView(Examples.Trend), ((string?)null, "an N is not known yet")); Equal(unknown.Examples.Claim(Examples.Trend, 1, null).Sentence, null);
        // The tables of the model may come later than the page.
        var late = new P9Page(); late.Tables = false; ExampleTile shells = late.Set(Examples.Shells, 3, 2); Check(!shells.Stands && shells.Note!.StartsWith(Examples.NotYet, StringComparison.Ordinal), "shells without the tables"); late.Tables = true; late.Step(); Check(shells.Stands, "the tables came and the picture did not follow");
    }

    private static void AdrP9ThePictureFollowsTheLastMovement()
    {
        var page = new P9Page(); ExampleTile meeting = page.Examples.Tile(Examples.Meeting); int news = 0; page.Examples.Changed += () => news++;
        for (int cap = 1; cap <= 20; cap++) { page.Examples.Drag(Examples.Meeting, 0, cap); page.Step(.05); Equal(meeting.Picture!.Numbers[0], 0, "the picture is made at every movement"); Equal(meeting.Note, "the picture is of C1"); }
        page.Step(.05); Equal(meeting.Picture!.Numbers[0], 0); page.Step(.06); Equal((meeting.Picture!.Numbers[0], meeting.Note), (20, null)); int settled = news; page.Step(); page.Step(); Equal(news, settled, "the page is drawn again without news");
        // The number stops at its ends, by the arrows too.
        page.Examples.Arrow(Examples.Meeting, 0, -1, true); Equal(meeting.At[0], 10); page.Examples.Arrow(Examples.Meeting, 0, 1, false); Equal(meeting.At[0], 11); page.Examples.Drag(Examples.Meeting, 0, 5000); Equal(meeting.At[0], 599); page.Examples.Arrow(Examples.Meeting, 0, 1, true); Equal(meeting.At[0], 599); page.Examples.Drag(Examples.Meeting, 0, -3); Equal(meeting.At[0], 0);
    }

    private static void AdrP9TheStepOfNStaysOrGoesWithTheLast()
    {
        var page = new P9Page(); ExampleTile trend = page.Examples.Tile(Examples.Trend); Equal((trend.Picture, trend.Note, trend.Words(0)), (null, Examples.NotYet, Examples.NotYet)); page.Examples.Drag(Examples.Trend, 0, 3); Equal(trend.At[0], 0);
        page.N(9, 7, 5); page.Step(); Equal((trend.At[0], trend.Words(0)), (2, "step 14"), "the number does not stand on the last step"); page.N(9, 7, 5, 4); page.Step(); Equal(trend.Words(0), "step 16", "it does not go with the last step");
        page.Set(Examples.Trend, 1); page.N(9, 7, 5, 4, 3); page.Step(); Equal((trend.Words(0), trend.Picture!.Words), ("step 12", "N is 7 at step 12"), "it left the step that the solver chose"); page.N(9); page.Step(); Equal(trend.Words(0), "step 10", "the chosen step was undone"); page.N(); page.Step(); Check(trend.Note!.StartsWith(Examples.NoSteps, StringComparison.Ordinal), trend.Note);
    }

    private static void AdrP9NothingIsAskedWhileTheExamplesAreNotShown()
    {
        var page = new P9Page(); int reads = page.Host.Reads; Equal(reads, 1); for (int i = 0; i < 10; i++) page.Step(); Equal(page.Host.Reads, 1, "a picture that stands is asked for again");
        page.Examples.Shown(false); for (int i = 0; i < 10; i++) { page.Host.State++; page.Examples.Take(page.Host.Moment); page.Step(); } Equal(page.Host.Reads, 1, "asked while it is not shown"); Equal(page.Examples.Tile(Examples.Orbits).Note, SolveRail.EarlierState);
        page.Examples.Shown(true); page.Step(); Equal(page.Host.Reads, 2, "asked once when it is shown"); Equal(page.Examples.Tile(Examples.Orbits).Note, null); Check(page.Host.Asked.All(read => read == "solve.completion") && page.Host.Sent.Count == 0, "the examples ask for something else, or send a row");
    }

    private static void AdrP9ANumberIsTypedAsTheProgramWritesIt()
    {
        var page = new P9Page(); page.N(9, 7, 5); page.Step(); Examples examples = page.Examples;
        foreach (var (id, which, typed, at) in new[] { (Examples.Meeting, 0, "C92", 91), (Examples.Shells, 0, "c600", 599), (Examples.Shells, 1, "15", 15), (Examples.Orbits, 0, "O33", 33), (Examples.Orbits, 0, "7", 7), (Examples.Ring, 0, "20", 19), (Examples.Turns, 0, "59", 59), (Examples.Trend, 0, "12", 1) })
        { Equal(examples.Type(id, which, typed), null, typed); Equal(examples.Tile(id).At[which], at, id + " " + typed); }
        foreach (var (id, which, typed, why) in new[] { (Examples.Meeting, 0, "C601", "Cap: C1 to C600"), (Examples.Meeting, 0, "", "Cap: C1 to C600"), (Examples.Shells, 1, "16", "Steps: 0 steps to 15 steps"), (Examples.Orbits, 0, "O35", "Orbit: O00 to O34"), (Examples.Ring, 0, "0", "Ring: ring 1 to ring 20"), (Examples.Trend, 0, "13", "Step: step 10 to step 14") })
        { int before = examples.Tile(id).At[which]; Equal(examples.Type(id, which, typed), why, typed); Equal(examples.Tile(id).At[which], before, "a number that is none was changed into another one"); }
    }

    // The texts that the language's checker takes (rust/c600-run/tests/window_examples.rs) with the numbers of the picture in them.
    private static void AdrP9AnOwnViewHasThePicturesNumbers()
    {
        var page = new P9Page(); Examples examples = page.Examples; IReadOnlyDictionary<string, string> texts = P9Texts; string Line(string text, string name) => text.Split('\n').Single(line => line.StartsWith($"    let {name} = ", StringComparison.Ordinal))[$"    let {name} = ".Length..].TrimEnd(';');
        // The files as they are shipped are the pictures of the first numbers, so the program's own numbering is what stands in them.
        page.Set(Examples.Shells, 0, 0); foreach (string id in new[] { Examples.Meeting, Examples.Shells, Examples.Ring, Examples.Turns }) Equal(examples.OwnView(id).Text, texts[id], id);
        string List(IEnumerable<ExampleMark> marks, Func<ExampleMark, long> number) => "list<Nat>(" + string.Join(", ", marks.Select(number)) + ")";
        foreach (int cap in new[] { 0, 599 }) { ExamplePicture made = page.Set(Examples.Meeting, cap).Picture!; string text = examples.OwnView(Examples.Meeting).Text!; Equal((Line(text, "cap"), Line(text, "meets")), (cap.ToString(), List(made.Marks.Where(mark => !mark.Chosen), mark => mark.Of))); }
        foreach (int cell in new[] { 0, 599 }) { ExamplePicture made = page.Set(Examples.Shells, cell, 15).Picture!; string text = examples.OwnView(Examples.Shells).Text!; Equal((Line(text, "cell"), Line(text, "steps"), Line(text, "from_cell")), (cell.ToString(), "15", List(made.Marks, mark => mark.Value!.Value))); }
        page.Set(Examples.Ring, 19); Equal(Line(examples.OwnView(Examples.Ring).Text!, "ring"), "20"); page.Set(Examples.Turns, 59); Equal(Line(examples.OwnView(Examples.Turns).Text!, "turn"), "59");
        for (int turn = 0; turn < 60; turn++) Check(Line(texts[Examples.Turns], "words").Contains('"' + Examples.Turn(turn).Words.Replace("°", " degrees", StringComparison.Ordinal) + '"', StringComparison.Ordinal), "the text names turn " + turn + " otherwise");
        // The solve's numbers go with the step that they were read at, and none that was not read is written.
        page.Set(Examples.Orbits, 34); string orbits = examples.OwnView(Examples.Orbits).Text!; Equal(Line(orbits, "orbit"), "34"); Equal(Line(orbits, "left"), List(page.Examples.Tile(Examples.Orbits).Picture!.Marks, mark => mark.Value!.Value)); Equal(Regex.Count(Line(orbits, "words"), "left, step 12\""), 35);
        Equal((Line(texts[Examples.Orbits], "left"), Line(texts[Examples.Trend], "all_n")), ("list<Nat>()", "list<Nat>()"), "a number that nobody read stands in a text"); Equal(examples.OwnView(Examples.Trend), ((string?)null, Examples.NotYet));
        page.N(9, 7, 5); page.Step(); string trend = examples.OwnView(Examples.Trend).Text!; Equal((Line(trend, "step"), Line(trend, "steps"), Line(trend, "all_n")), ("14", "list<Nat>(10, 12, 14)", "list<Nat>(9, 7, 5)"));
        // A line that is longer than a drawing takes keeps the chosen step in it.
        page.N(Enumerable.Range(0, 5000).Select(n => (long?)n).ToArray()); page.Step(); foreach (int at in new[] { 0, 2500, 4999 }) { page.Set(Examples.Trend, at); string text = examples.OwnView(Examples.Trend).Text!; string[] steps = Line(text, "steps")["list<Nat>(".Length..^1].Split(", "); Equal((steps.Length, steps.Contains((10 + 2 * at).ToString())), (Examples.MostRows, true), "the step " + at); }
        // The step is of the state that was read, or there is none.
        page.Host.State++; page.Examples.Take(page.Host.Moment); page.Step(); Check(page.Examples.OwnView(Examples.Orbits).Text != null, "the state's own step"); string head = page.Host.Mode; Equal(head, "jumble_off");
        foreach (string id in Examples.Ids) { string text = texts[id]; Check(text.StartsWith("edition \"6cs-1\";\nmodule example_" + id + " requires [];\n", StringComparison.Ordinal) && text.All(c => c < 128 && c != '\r') && !P9NoWords.IsMatch(text), "the text of " + id); }
    }

    private static void AdrP9AnOwnViewSaysWhatItLeavesOut()
    {
        var page = new P9Page(); Examples examples = page.Examples; page.N(9, 7, 5); page.Step(); Equal(examples.LeftOut(Examples.Trend), null); Check(!examples.OwnView(Examples.Trend).Text!.Contains("drawing takes", StringComparison.Ordinal), "a whole line says that it is cut");
        page.N(Enumerable.Range(0, 5000).Select(n => (long?)n).ToArray()); page.Step();
        foreach (var (at, from, to) in new[] { (0, "10", "8,200"), (2500, "914", "9,104"), (4999, "1,818", "10,008") })
        {
            page.Set(Examples.Trend, at); string words = $"steps {from} to {to}: a drawing takes 4,096 of the 5,000"; Equal(examples.LeftOut(Examples.Trend), words); string text = examples.OwnView(Examples.Trend).Text!;
            Equal(text.Split('\n').Count(line => line == "# Only " + words + "."), 1, "the script does not say what it lacks"); Check(text.All(c => c < 128), "a sign that a script has not");
        }
        foreach (string id in Examples.Ids.Where(id => id != Examples.Trend)) Equal(examples.LeftOut(id), null);
    }

    private static void AdrP9ATextSaysWhichNumbersGoTogether()
    {
        // A number that is changed alone must leave the picture true, or its text says what goes with it.
        foreach (var (id, free, bound) in new[] { (Examples.Orbits, "orbit", "left words"), (Examples.Trend, "step", "steps all_n"), (Examples.Meeting, "", "cap meets"), (Examples.Shells, "steps", "cell from_cell"), (Examples.Ring, "", "ring cells"), (Examples.Turns, "turn", "words") })
        {
            string text = P9Texts[id]; string[] comment = text.Split('\n').Where(line => line.StartsWith('#')).ToArray(), lets = Regex.Matches(text, "^    let ([a-z_]+) = ", RegexOptions.Multiline).Select(found => found.Groups[1].Value).Where(name => name is not ("rows" or "all")).ToArray();
            Sequence(lets.Order(), (free + " " + bound).Split(' ', StringSplitOptions.RemoveEmptyEntries).Order(), id + " has other numbers"); string said = string.Join(" ", comment.Select(line => line[2..]));
            if (free.Length > 0) Check(said.Contains($"Change {free} here", StringComparison.Ordinal), $"{id} does not say that {free} can be changed"); else Check(said.Contains("Change nothing here alone", StringComparison.Ordinal), $"{id} invites to a change");
            foreach (string name in bound.Split(' ')) Check(Regex.IsMatch(said, $@"\b{name}\b"), $"{id} does not say what {name} goes with");
        }
    }

    private static void AdrP9AClaimOfANumberHasItsState()
    {
        var page = new P9Page(); page.Host.State++; page.N(9, 7, 5); page.Examples.Take(page.Host.Moment); page.Step(); Examples examples = page.Examples; string digest = page.Host.Moment.Digest;
        var (sentence, origin, why) = examples.Claim(Examples.Trend, 1_767_170_000, null); Equal((sentence, why), ("N is 5 at step 14", null)); Equal(origin, new ClaimOrigin.Solve("N is 5 at step 14", digest, 40, 14, false, null, 1_767_170_000));
        // The state of an earlier step is not on the screen, so its number would go with a state that is not its own.
        page.Set(Examples.Trend, 0); Equal(examples.Claim(Examples.Trend, 1, null), (null, null, Examples.OtherStep)); page.Set(Examples.Orbits, 3); var count = examples.Claim(Examples.Orbits, 1, null); Check(count.Sentence!.StartsWith("O03: ", StringComparison.Ordinal) && count.Sentence.EndsWith(" at step 14", StringComparison.Ordinal) && count.Origin is ClaimOrigin.Solve { State: var state } && state == digest, "the claim of a count: " + count);
        Equal(examples.Claim(Examples.Meeting, 1, null), ("80 caps meet C1", null, null)); examples.Drag(Examples.Meeting, 0, 5); Equal(examples.Claim(Examples.Meeting, 1, null).Sentence, null, "a number whose picture is not there yet goes on");
        // And it is one that the claims take as it is.
        var window = new P9Window(); string id = window.Pages.New(P9Press, sentence!, origin); Equal(window.Pages.Save(id, P9Press), null); window.Step(); Equal((string)window.Engine.Records[1]["origin"]!["state"]!, digest);
    }

    // --- the page and the pictures without a window ----------------------------------------------------------------------

    private static void AdrP9TheKeysOfThePage()
    {
        // A field keeps every key that moves or writes in a text: only the save and the way out are the page's there.
        string[] of = ["Up", "Down", "Home", "End", "Enter", "Kp Enter", "Space", "Insert", "Delete", "F2", "Slash", "Ctrl+Left", "Ctrl+Right"];
        foreach (string key in of) { Equal(ClaimView.Key(key, false), null, key + " in a text"); Check(ClaimView.Key(key, true) != null, key + " in the list"); }
        foreach (bool list in new[] { true, false }) Equal((ClaimView.Key("Ctrl+S", list), ClaimView.Key("Escape", list), ClaimView.Key("J", list), ClaimView.Key("Ctrl+Z", list)), ((ClaimStep?)ClaimStep.Save, (ClaimStep?)ClaimStep.Out, (ClaimStep?)null, (ClaimStep?)null));
        // The arrows go through the claims alone, and stop at both ends.
        ClaimLine Claim(string id) => new(ClaimLineKind.Claim, id, id); ClaimLine[] lines = [Claim("new 1"), Claim("c1"), new(ClaimLineKind.Away, "", "put away · 1"), Claim("c2")];
        foreach (var (at, step, to) in new[] { ("c1", ClaimStep.Down, "c2"), ("c2", ClaimStep.Down, "c2"), ("c2", ClaimStep.Up, "c1"), ("new 1", ClaimStep.Up, "new 1"), ("c2", ClaimStep.First, "new 1"), ("new 1", ClaimStep.Last, "c2"), (null, ClaimStep.Down, "new 1"), (null, ClaimStep.Up, "c2"), ("gone", ClaimStep.Down, "new 1") })
            Equal(ClaimView.To(lines, at, step), to, $"{step} from {at}");
        Equal(ClaimView.To([lines[2]], null, ClaimStep.Down), null);
        // Every tab has a row that brings it, and no other row brings one; the tabs go round.
        foreach (var tab in ClaimView.Tabs) Equal((ClaimView.Of(tab.Row, tab.Argument), ClaimView.Beside(ClaimView.Beside(tab.Tab, 1), -1)), ((ClaimTab?)tab.Tab, tab.Tab)); Equal((ClaimView.Beside(ClaimTab.Claims, -1), ClaimView.Beside(ClaimTab.Obligations, 1)), (ClaimTab.Obligations, ClaimTab.Claims));
        Equal((ClaimView.Of(ResearchRows.Claims, "c3"), ClaimView.Of(ResearchRows.CheckRun, null), ClaimView.Of(ResearchRows.Claims, "")), ((ClaimTab?)null, (ClaimTab?)null, (ClaimTab?)ClaimTab.Claims)); Equal(ClaimView.Tabs.Count, Enum.GetValues<ClaimTab>().Length);
        PartSize least = Parts.Of(Parts.Claim)!.Least, wants = Parts.Of(Parts.Claim)!.Wants; Equal((ClaimView.Two(least.Width, least.Width), ClaimView.Two(wants.Width, least.Width)), (false, true));
    }

    private static void AdrP9AFieldKeepsWhatIsTypedInIt()
    {
        // What stands in the field and says the same lines is never written anew: the caret, an empty line that was just begun and its undo stay.
        foreach (string shown in new[] { "", "a\nb", "a\n\nb\n", "a\r\nb", "  a \n b" }) Equal(ClaimView.Put(shown, ClaimView.Lines(shown)), null, shown);
        Equal(ClaimView.Put("a\n", ["a", "b"]), "a\nb"); Equal(ClaimView.Put("a", []), ""); Sequence(ClaimView.Lines("a\n \n\tb"), ["a", "\tb"]);
    }

    private static void AdrP9ARunGoesWithItsLine()
    {
        var field = new ClaimTriedLines(); ClaimTried[] was = [new("one", "r1"), new("two"), new("three", "r3")];
        IReadOnlyList<ClaimTried> Type(params string[] lines) => field.Read(string.Join("\n", lines), was); void Said(IReadOnlyList<ClaimTried> read, params string?[] runs) => Sequence(read.Select(line => line.Run), runs);
        Said(Type("one", "two", "three"), "r1", null, "r3"); Said(Type("one b", "two", "three"), "r1", null, "r3"); Said(Type("one", "new", "two", "three"), "r1", null, null, "r3"); Said(Type("new", "one", "two", "three"), null, "r1", null, "r3");
        // A swap takes the runs along, and a run is never another line's.
        Said(Type("three", "two", "one"), "r3", null, "r1"); Said(Type("two", "three"), null, "r3"); Said(Type("one", "three", "x"), "r1", "r3", null); Said(Type("x", "y"), null, null);
        // A line that went and comes back, by an undo or from the clipboard, has its run again.
        was = Type("two", "three").ToArray(); Said(Type("one", "two", "three"), "r1", null, "r3"); was = field.Read("", was).ToArray(); Equal(was.Length, 0); Said(Type("three", "other", "one"), "r3", null, "r1");
    }

    private static void AdrP9AnActOfTheRowIsOfTheClaimItNames()
    {
        var window = new P9Window(engine => { engine.Script("claim A"); engine.Script("claim B"); }); ClaimPages pages = window.Pages;
        Equal((pages.Edit(null).Why, pages.Edit("c1 away").Why, pages.Edit("c9 away").Why), (ClaimView.OpenFirst, null, "no claim is named c9")); Check(pages.Edit("c1").Why!.StartsWith("say what to do", StringComparison.Ordinal) && pages.Edit("c1 pass").Why != null, "a word that is no act");
        window.Open("c1"); window.Open("c2"); Equal((pages.Edit("").Id, pages.Edit("").Act, pages.Edit("away").Id, pages.Edit("c1 away").Id), ("c2", ClaimPages.SaveAct, "c2", "c1"));
        window.Type("c2", "claim B2"); Equal(pages.Do("c1", ClaimPages.AwayAct, P9Press), null); window.Step(); Equal((window.Line("c2").Words, (string)window.Engine.Records[2]["sentence"]!, pages.Lines().Any(line => line.Id == "c1")), ("claim B", "claim B", false), "an act of c1 wrote c2");
        Equal(pages.Do("c2", ClaimPages.SaveAct, P9Press), null); window.Step(); Equal((string)window.Engine.Records[2]["sentence"]!, "claim B2"); string made = pages.New(P9Press, "a third"); Equal((pages.Edit(made + " save").Id, pages.Edit(made + " save").Why, pages.Edit("save").Id), (made, null, made));
        Equal(pages.Do(made, ClaimPages.DropAct, P9Press), null); Check(!pages.Has(made) && pages.Edit(made + " save").Why != null, "a claim that was dropped is still there");
        // Each button of a page is an act of the row, and nothing is done without the solver's press.
        foreach (ClaimAct act in window.Open("c2").Acts) Equal((act.Act, pages.Edit("c2 " + act.Act).Why), (pages.Edit("c2 " + act.Act).Act, null)); bool refused = false; try { pages.Do("c2", ClaimPages.AwayAct, null!); } catch (ArgumentNullException) { refused = true; } Check(refused, "an act goes without the solver's press");
    }

    private static void AdrP9EveryMarkIsFoundWhereItStands()
    {
        var page = new P9Page(); page.N(9, 0, null, 5); page.Step(); CapLayout layout = CapLayout.Read(Repo("tools/looklab/data/samples/jumble/cap-layout.json"));
        foreach (string id in Examples.Ids)
            foreach (var (width, height) in new[] { (300f, 160f), (64f, 40f) })
            {
                ExamplePicture picture = page.Set(id, id == Examples.Shells ? [7, 2] : [3]).Picture!; IReadOnlyList<ExampleShape> shapes = ExampleShapes.Of(picture, layout, width, height);
                Check(shapes.All(one => one.X >= 0 && one.Y >= -.01f && one.X + one.Width <= width + .01f && one.Y + one.Height <= height + .01f), $"{id}: a mark stands outside its picture");
                Sequence(shapes.Select(one => one.Mark), Enumerable.Range(0, picture.Marks.Count).Where(mark => picture.Form != ExampleForm.Line || picture.Marks[mark].Value != null), id);
                foreach (ExampleShape one in shapes)
                {
                    Equal(ExampleShapes.At(picture, shapes, one.X + one.Width / 2, one.Y + one.Height / 2), one.Mark, id + ": the mark under the pointer");
                    // A press on it is its number: what is chosen then is that mark, or the ring that it lies in.
                    int to = ExampleShapes.Number(id, picture, layout, one.Mark)!.Value; if (one.Mark % 97 != 0 && one.Mark != picture.Marks.Count - 1) continue;
                    ExamplePicture then = page.Set(id, to).Picture!; Check(id == Examples.Shells ? then.Numbers[0] == picture.Marks[one.Mark].Of : then.Marks.Any(mark => mark.Chosen && mark.Of == picture.Marks[one.Mark].Of), $"{id}: a press on {picture.Marks[one.Mark].Words} chooses another");
                }
                Check(!P9NoWords.IsMatch(ExampleShapes.Kind(picture.Form)), "a word that no part says");
            }
        // No bar for nothing, and a bar that is seen for one piece beside many; an N that is not known is no point.
        ExampleMark Mark(int of, long? value) => new(of, value, of == 0, ""); var bars = ExampleShapes.Of(new(ExampleForm.Bars, [0], [Mark(0, 0), Mark(1, 1), Mark(2, 90000)], ""), layout, 90, 50); Sequence(bars.Select(bar => bar.Height), [0f, 1f, 50f]);
        Equal(ExampleShapes.Of(new(ExampleForm.Line, [0], [], ""), layout, 90, 50).Count, 0); Equal(ExampleShapes.Of(page.Examples.Tile(Examples.Orbits).Picture!, layout, 0, 50).Count, 0); Equal(ExampleShapes.At(page.Examples.Tile(Examples.Trend).Picture!, [], 1, 1), null);
    }

    private static void AdrP9TheTilesStandBesideEachOther()
    {
        var least = new PartSize(170, 150); IReadOnlyList<PartPoint> middle = Enumerable.Repeat(new PartPoint(10, 10), 6).ToArray();
        void Apart(IReadOnlyList<PaneRect> tiles, int width, int height, string what)
        {
            Equal(tiles.Count, 6, what); foreach (PaneRect tile in tiles) Check(tile.X >= 0 && tile.Y >= 0 && tile.Width > 0 && tile.X + tile.Width <= width && tile.Y + tile.Height <= height, $"{what}: {tile} stands outside");
            for (int i = 0; i < 6; i++) for (int j = i + 1; j < 6; j++) Check(!tiles[i].Overlaps(tiles[j]), $"{what}: {i} lies over {j}");
        }
        foreach (var size in new PartSize[] { new(180, 140), new(300, 600), new(700, 400), new(1900, 1000) })
        {
            var (tiles, height) = ExampleShapes.Tiles(size, least, 8, middle); Apart(tiles, size.Width, height, $"{size}"); Check(tiles.All(tile => tile.Height >= least.Height && tile.Width >= Math.Min(size.Width, least.Width)), $"{size}: a tile is smaller than it can be read");
            // Points round a middle, as a ring has them: each tile stands on its own, where there is room for it, and in rows where there is none.
            PartPoint[] ring = Enumerable.Range(0, 6).Select(i => new PartPoint((float)(size.Width / 2 + size.Width * .36 * Math.Cos(i * Math.PI / 3)), (float)(size.Height / 2 + size.Height * .36 * Math.Sin(i * Math.PI / 3)))).ToArray();
            (tiles, height) = ExampleShapes.Tiles(size, least, 8, ring); Apart(tiles, size.Width, height, $"{size}, a ring");
            if (size.Width > 1000) for (int i = 0; i < 6; i++) Check(Math.Abs(tiles[i].X + tiles[i].Width / 2f - ring[i].X) < 2 && Math.Abs(tiles[i].Y + tiles[i].Height / 2f - ring[i].Y) < 2, $"tile {i} is not at its point");
        }
    }
}
