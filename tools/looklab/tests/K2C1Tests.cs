using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 packages C1 and C2, the window half: OverlaySession with a fake host that answers in the shapes of
// renderer/bridge/host/src/overlay.rs, and a window of the real models alone (layout history, previews, keeps, receipts,
// gate). Where the window has to decide by a code or a field, the host's sentence is nonsense.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2C1Tests() => new (string, Action)[]
    {
        ("K2C1ProductDescription", K2C1ProductDescription),
        ("K2C1OpenedOnceAndLaidOnce", K2C1OpenedOnceAndLaidOnce),
        ("K2C1DamagedMissingAndUnreadable", K2C1DamagedMissingAndUnreadable),
        ("K2C1FileThatCannotBeReadNow", K2C1FileThatCannotBeReadNow),
        ("K2C1EveryWordOfTheState", K2C1EveryWordOfTheState),
        ("K2C1KeysOfToolRows", K2C1KeysOfToolRows),
        ("K2C1SafeModeAsksNothing", K2C1SafeModeAsksNothing),
        ("K2C2PreviewSaysWhatApplyChanges", K2C2PreviewSaysWhatApplyChanges),
        ("K2C2EveryPlaceAndStoredEntryIsSaid", K2C2EveryPlaceAndStoredEntryIsSaid),
        ("K2C2LowContrastOfTheChangeAlone", K2C2LowContrastOfTheChangeAlone),
        ("K2C2ApplyIsTheSolversPress", K2C2ApplyIsTheSolversPress),
        ("K2C2CommitByCodeNeverBySentence", K2C2CommitByCodeNeverBySentence),
        ("K2C2PublishedIsNotAllInUse", K2C2PublishedIsNotAllInUse),
        ("K2C2LayoutIsConfirmedOnceItIsShown", K2C2LayoutIsConfirmedOnceItIsShown),
        ("K2C2ConfirmationIsAChangeOfTheState", K2C2ConfirmationIsAChangeOfTheState),
        ("K2C2FaultsAreSaidAndNothingIsTakenSilently", K2C2FaultsAreSaidAndNothingIsTakenSilently),
        ("K2C2WordsOfTheRealHost", K2C2WordsOfTheRealHost),
        ("K2C2OnePreviewAtATime", K2C2OnePreviewAtATime),
        ("K2C2UndoRedoAndRollReachTheSession", K2C2UndoRedoAndRollReachTheSession),
        ("K2C2UndoAfterARestart", K2C2UndoAfterARestart),
        ("K2C2ChangeThatOnlyShowsALayout", K2C2ChangeThatOnlyShowsALayout),
        ("K2C2WaitingChangeIsTriedAgainOnlyByTheSolver", K2C2WaitingChangeIsTriedAgainOnlyByTheSolver),
        ("K2C2WaitingUndo", K2C2WaitingUndo),
        ("K2C2UnknownFateOffersNoRetry", K2C2UnknownFateOffersNoRetry),
        ("K2C2LayoutsTakenOver", K2C2LayoutsTakenOver),
        ("K2C2LookKeepsTheSolversOwn", K2C2LookKeepsTheSolversOwn),
        ("K2C2OwnChangesAreOneList", K2C2OwnChangesAreOneList),
        ("K2C2NotKeptIsWhole", K2C2NotKeptIsWhole),
        ("K2C2ByHandIsWrittenOnlyOnKeep", K2C2ByHandIsWrittenOnlyOnKeep),
        ("K2C2UndoTakesBackWhatWasWritten", K2C2UndoTakesBackWhatWasWritten),
        ("K2C2UndoLeavesWhatNoStepMade", K2C2UndoLeavesWhatNoStepMade),
        ("K2C2KeptUnderAScriptsChange", K2C2KeptUnderAScriptsChange),
        ("K2C2KeptWhenTheSecondWriteFails", K2C2KeptWhenTheSecondWriteFails),
        ("K2C2KeptWhileTheUndoRuns", K2C2KeptWhileTheUndoRuns),
        ("K2C2KeptWhenTheUndoIsRefused", K2C2KeptWhenTheUndoIsRefused),
        ("K2C2RedoOfPutBackReachesTheFile", K2C2RedoOfPutBackReachesTheFile),
        ("K2C2HeldStaysOverTheSessionsOwnStep", K2C2HeldStaysOverTheSessionsOwnStep),
        ("K2C2AnotherProgramWritesWhileTheUndoRuns", K2C2AnotherProgramWritesWhileTheUndoRuns),
        ("K2C2KeptIsSaidOnlyOfAWrite", K2C2KeptIsSaidOnlyOfAWrite),
        ("K2C2ReceiptAfterDetach", K2C2ReceiptAfterDetach),
        ("K2C2SavedNameIsNoPresetsName", K2C2SavedNameIsNoPresetsName),
        ("K2C2InUseIsTheSessionsLastChange", K2C2InUseIsTheSessionsLastChange),
        ("K2C2PutBackIsOneStep", K2C2PutBackIsOneStep),
        ("K2C2KeepThatCannotBe", K2C2KeepThatCannotBe),
        ("K2C2AWaitingChangeEndsWithItsSession", K2C2AWaitingChangeEndsWithItsSession),
        ("K2C2TheNextSessionsChangeIsNamed", K2C2TheNextSessionsChangeIsNamed),
        ("K2C2InUseIsOfTheOpenSession", K2C2InUseIsOfTheOpenSession),
        ("K2C2UndoIsOfTheOpenSession", K2C2UndoIsOfTheOpenSession),
        ("K2C2ARunningUndoEndsWithItsSession", K2C2ARunningUndoEndsWithItsSession),
        ("K2C2ReceiptsAtASwitchAreNoSteps", K2C2ReceiptsAtASwitchAreNoSteps),
        ("K2C2AnotherSessionOnTheWayOfACall", K2C2AnotherSessionOnTheWayOfACall),
        ("K2C2AnOperationEndsWithItsSession", K2C2AnOperationEndsWithItsSession),
        ("K2C2AnOperationMeetsMoreThanOneSwitch", K2C2AnOperationMeetsMoreThanOneSwitch),
        ("K2C2EveryWayToTheHostIsBound", K2C2EveryWayToTheHostIsBound),
        ("K2C2TheNextSessionsLayoutIsConfirmed", K2C2TheNextSessionsLayoutIsConfirmed),
        ("K2C2TheNextSessionHasToolsOfItsOwn", K2C2TheNextSessionHasToolsOfItsOwn),
        ("K2C2AnOwnKeyComesWithItsProgram", K2C2AnOwnKeyComesWithItsProgram),
        ("K2C2TheCloseNamesWhatIsNotKept", K2C2TheCloseNamesWhatIsNotKept),
        ("K2C2KeptFileMeetsTheRealParser", K2C2KeptFileMeetsTheRealParser),
        ("K2C2DraggedLayoutIsOneLine", K2C2DraggedLayoutIsOneLine),
        ("K2C1ShiftFromTheStart", K2C1ShiftFromTheStart),
    };

    /// <summary>The solver's customisations at one time: what the file sets over the product, and the layout in use. A look has
    /// the stored appearance's names; a key is one of the global keys, or `context|key`, and its row `command|argument|label`,
    /// or "" where the key is let go.</summary>
    private sealed record K2C1Custom(char Digest)
    {
        public Dictionary<string, string> Look { get; init; } = new();
        public Dictionary<string, string> Keys { get; init; } = new();
        public Dictionary<string, (string Name, string Arrangement)> Layouts { get; init; } = new();
        public string[] Tools { get; init; } = Array.Empty<string>();
        public string Shown { get; init; } = "solve";
        /// <summary>The overlay file that says so, as c600_overlay writes it (form.rs).</summary>
        public string Text => K2C1File(this).ToJsonString();
    }

    private static string K2C1Number(JsonNode? value) => double.Parse(value!.ToJsonString(), CultureInfo.InvariantCulture).ToString("R", CultureInfo.InvariantCulture);
    private static JsonNode K2C1Number(string value) => JsonValue.Create(double.Parse(value, CultureInfo.InvariantCulture))!;
    private static JsonObject K2C1Bound(string place, string row)
    {
        string[] at = place.Split('|'), bound = row.Split('|');
        var json = new JsonObject { ["key"] = at[^1], ["context"] = at.Length > 1 ? at[0] : "global", ["command"] = bound[0] };
        if (bound.Length > 1) (json["argument"], json["label"]) = (bound[1], bound[2]);
        return json;
    }

    private static JsonObject K2C1File(K2C1Custom of)
    {
        var theme = new JsonObject();
        foreach (var (name, value) in of.Look.OrderBy(value => value.Key, StringComparer.Ordinal))
        {
            string[] at = name.Split('.', 3);
            if (at.Length < 3) { theme[name == "theme" ? "family" : name] = name == "scale" ? K2C1Number(value) : value; continue; }
            var families = (JsonObject)(theme[at[0] == "knob" ? "knobs" : "colours"] ??= new JsonObject());
            ((JsonObject)(families[at[1]] ??= new JsonObject()))[at[2]] = at[0] == "knob" ? K2C1Number(value) : new JsonArray(value.Split(' ').Select(K2C1Number).ToArray());
        }
        return new JsonObject
        {
            ["format"] = "magic600-overlay", ["version"] = 1, ["layouts"] = new JsonArray(of.Layouts.Select(own => K2C1Layout(own.Key, own.Value.Name, own.Value.Arrangement)).ToArray()),
            ["keymap"] = new JsonArray(of.Keys.Select(key => K2C1Bound(key.Key, key.Value)).ToArray()), ["theme"] = theme,
            ["tools"] = new JsonArray(of.Tools.Select(tool => new JsonObject { ["replaces"] = tool, ["module"] = "mine", ["digest"] = new string('d', 64) }).ToArray()),
        };
    }

    /// <summary>The way back. A file with a field that form.rs does not know, or without its format, is refused.</summary>
    private static K2C1Custom K2C1Read(JsonObject file, string shown)
    {
        string[] fields = { "format", "version", "layouts", "keymap", "theme", "tools" }, themes = { "family", "density", "scale", "scene", "character", "knobs", "colours" };
        if ((string?)file["format"] != "magic600-overlay" || (int?)file["version"] != 1) throw new FormatException("not a customisation overlay");
        JsonObject theme = file["theme"]?.AsObject() ?? new JsonObject();
        foreach (var unknown in file.Select(f => f.Key).Except(fields).Concat(theme.Select(f => f.Key).Except(themes))) throw new FormatException(unknown + ": an unknown field");
        var look = new Dictionary<string, string>();
        foreach (var (name, value) in theme)
        {
            if (value is not JsonObject families) { look[name == "family" ? "theme" : name] = name == "scale" ? K2C1Number(value) : (string)value!; continue; }
            foreach (var (family, values) in families) foreach (var (id, one) in values!.AsObject())
                look[(name == "knobs" ? "knob." : "override.") + family + "." + id] = one is JsonArray colour ? string.Join(" ", colour.Select(K2C1Number)) : K2C1Number(one);
        }
        string Row(JsonNode bound) => (string)bound["command"]! + (bound["argument"] == null ? "" : "|" + bound["argument"] + "|" + (bound["label"] ?? throw new FormatException("a binding with an argument needs a label")));
        return new K2C1Custom('f')
        {
            Look = look, Shown = shown, Tools = file["tools"]?.AsArray().Select(tool => (string)tool!["replaces"]!).ToArray() ?? Array.Empty<string>(),
            Keys = file["keymap"]?.AsArray().ToDictionary(b => ((string)b!["context"]! == "global" ? "" : b["context"] + "|") + b["key"], b => Row(b!)) ?? new(),
            Layouts = file["layouts"]?.AsArray().ToDictionary(l => (string)l!["id"]!, l => ((string)l!["name"]!, l["arrangement"]!.ToJsonString())) ?? new(),
        };
    }

    /// <summary>The host's overlay (renderer/bridge/host/src/overlay.rs, as its tests/overlay.rs expects it), and the session
    /// behind the gate. Each change by a run is one step of the session's layout history, and the file follows it, unless a test
    /// breaks the write. A file written by hand is no step.</summary>
    private sealed class K2C1Host : IOverlayHost, ISessionHost
    {
        public const string Nonsense = "zzz qqq", Starts = "the file holds the starting settings of this step", Unshown = "this change is recorded, but it is not confirmed that its layout is shown";
        public const string NoRun = "a change of your customisations comes from a run that this program made itself, and this version does not run your programs yet";
        /// <summary>The run whose changes <see cref="Asked"/> are.</summary>
        public const int Run = 7;
        public readonly List<string> Calls = new();
        public string? MissingExport { get; set; }
        public string Folder = "", Product = "", Request = "";
        // The customisations at each place of the session's layout history, and the ones that the file has.
        public readonly List<K2C1Custom> Steps = new() { new K2C1Custom('0') };
        public readonly Dictionary<int, string> Hand = new();
        /// <summary>What the record of the layout holds, what it held before each step, and the arrangement by hand in it.</summary>
        public string? Record;
        /// <summary>The session that is open is a practice copy, which keeps no arrangement.</summary>
        public bool Copy;
        private readonly Dictionary<int, string?> earlier = new();
        public string? Now => Record?.StartsWith("AAAA", StringComparison.Ordinal) == true ? Record : null;
        // The number of the action that made each step of the history, which the hint of an undo or a redo names (layer.rs, ActionHint).
        private readonly List<int> numbers = new();
        private int numbered;
        private int Number(int at) { while (numbers.Count < Steps.Count) numbers.Add(++numbered); return numbers[at]; }
        private void Cut() { Number(0); Steps.RemoveRange(At + 1, Steps.Count - At - 1); numbers.RemoveRange(At + 1, numbers.Count - At - 1); }
        public int At;
        public K2C1Custom File;
        // What the next script asks for, and what the host tells of it beside the changes that follow from it.
        public K2C1Custom? Asked;
        public string Extra = "[]", Stored = "[]", Dropped = "[]";
        // What a test breaks: a call that is refused, or answered otherwise; the write of the file; the file's reading; the
        // journal's fate; the entries of a change without an effect; a commit; and what comes just before the next command.
        public readonly Dictionary<string, string> Refuses = new(), Answers = new();
        public string? Line, WriteFails, Unreadable, FateUnknown, Fits;
        public readonly List<(string Place, string Reason)> NoEffect = new();
        public (string Code, bool Published, string Recorded)? CommitFails;
        public bool Safe;
        public Action? KeyOnItsWay, BeforePreview, BeforeShown, BeforeCommit, BeforeStep;
        /// <summary>Another word in an answer of the state.</summary>
        public Action<JsonObject>? Tells;
        public Action? AfterCommit;
        public SessionFeed? Feed;
        /// <summary>The layout of the session's last change that no window has confirmed. It is owed once the file has had the
        /// settings of that change.</summary>
        public string? Owed;
        private string? owedWith;
        private void Selects() { if (goal.Shown != start.Shown) (Owed, owedWith, token) = (goal.Shown, start.Text == goal.Text ? null : goal.Text, null); }
        private readonly List<string> receipts = new();
        private readonly SortedDictionary<string, JsonNode> keys = new(StringComparer.Ordinal);
        private WorkspaceSet? layouts;
        // c600_overlay::lay: the kinds of the rows, and the keys that no entry of a file gets, each with the row that keeps it.
        private readonly Dictionary<string, string> kinds = new(), keepers = new();
        /// <summary>The rows of tools that the open session does not have.</summary>
        public readonly HashSet<string> Gone = new();
        private static bool KeepsKeys(string row) => row is "command.find" or "settings.show";
        private (string Code, string Message)? Refused(JsonObject bound)
        {
            string key = (string)bound["key"]!, row = (string)bound["command"]!;
            return Gone.Contains(row) ? ("unknown-row", "there is no row " + row) : keepers.TryGetValue(key, out string? keeper) ? ("kept-key", key + " stays with " + keeper) : kinds.GetValueOrDefault(row) == "commit" ? ("commit-row", row + " commits, so it keeps its shipped keys")
                : KeepsKeys(row) ? ("kept-row", row + " keeps its shipped keys") : null;
        }
        private JsonArray LeftOut(K2C1Custom of)
        {
            var left = JsonNode.Parse(Dropped)!.AsArray(); int at = 0;
            foreach (var (key, row) in of.Keys) { if (Refused(K2C1Bound(key, row)) is { } why) left.Add(new JsonObject { ["place"] = "keymap[" + at + "]", ["code"] = why.Code, ["message"] = why.Message }); at++; }
            return left;
        }
        private int sequence;
        // What the file had before each step of the history; and the last step's start and goal.
        private readonly Dictionary<int, K2C1Custom> before = new();
        private K2C1Custom start, goal;
        private ulong previews;
        private (ulong Id, K2C1Custom After, string Way, string Base, string InUse)? held;
        // The history's last step: its way, and whether the file has still to follow it. What the window was not told yet
        // ("live" for a step of this opening, "again" otherwise), and the delivery of the owed layout.
        private string way = "change", answer = "", error = "";
        private bool follows, repeat;
        private string? unseen, token;
        private int tokens;

        public K2C1Host(K2C1Custom? earlier = null)
        {
            if (earlier != null) { Steps.Add(earlier); At = 1; before[1] = Steps[0]; }
            (start, goal, File, found) = (Steps[0], Steps[At], Steps[At], earlier == null ? "none" : "used");
        }

        public string Answer() => answer;
        public string LastError() => error;

        private int Fail(string why) { (answer, error) = ("", "m6h:overlay.refused: " + why); return 4; }
        private int Tell(string call, Func<JsonObject> json)
        {
            if (Refuses.TryGetValue(call, out string? why)) return Fail(why);
            (answer, error) = (json().ToJsonString(), "");
            if (Answers.TryGetValue(call, out string? other)) answer = other;
            return OverlaySession.Ok;
        }

        int IOverlayHost.Open(string folder, bool safeMode) { Calls.Add(safeMode ? "open safe" : "open"); (Folder, Safe) = (folder, Safe || safeMode); return Tell("open", () => Standing(null, false)); }
        int IOverlayHost.State() => Passes(() => Ends(() => { Calls.Add("state"); return Tell("state", () => { string? fault = Settle()?.Message; Middle(); return Standing(fault, true); }); }), true);
        /// <summary>The window's ways to this host, counted: at number <see cref="Place"/> another session comes with a key. The host
        /// ends the keys before a call acts, and once more before it answers (overlay.rs, commit_with_hook and settle), so it comes
        /// before the call acts (<see cref="Side"/> 0), when it has acted and has still to answer (1), or after the answer (2). The
        /// window goes over to it before it reads the answer, and <see cref="Since"/> are the calls after that.</summary>
        public int Passed, Place, Side;
        public Action? Comes, Over;
        public int Since = -1;
        public int Openings { get; private set; }
        private Action? middle;
        private void Middle() { Action? comes = middle; middle = null; comes?.Invoke(); }
        public T Passes<T>(Func<T> call, bool acts = false)
        {
            if (++Passed != Place) return call();
            if (Side == 0) Comes!(); else if (Side == 1 && acts) middle = Comes;
            T code = call();
            if (Side == 2 || Side == 1 && !acts) Comes!(); else Middle();
            var told = (answer, error); Over!(); (answer, error) = told; Since = Calls.Count;
            return code;
        }
        /// <summary>The session as it is now, to come back to: it is opened again then.</summary>
        public Action Leaves()
        {
            Number(0); var was = (Steps: Steps.ToArray(), Before: before.ToArray(), At, start, goal, Owed, owedWith, way); var had = (Hand: Hand.ToArray(), Earlier: earlier.ToArray(), Record, Numbers: numbers.ToArray());
            return () =>
            {
                Another(null, null, false); Steps.Clear(); Steps.AddRange(was.Steps); foreach (var (at, one) in was.Before) before[at] = one;
                foreach (var (at, one) in had.Hand) Hand[at] = one; foreach (var (at, one) in had.Earlier) earlier[at] = one; Record = had.Record; numbers.Clear(); numbers.AddRange(had.Numbers);
                (At, start, goal, Owed, owedWith, way) = (was.At, was.start, was.goal, was.Owed, was.owedWith, was.way);
            };
        }
        /// <summary>Another session comes with a key that ends in a call, <see cref="InCall"/> calls from now. The answer is about that
        /// one, and the window has gone over to it before it reads the answer (ShellAdapters.Overlay, NativeHost).</summary>
        public int InCall;
        public Action? Opens, Followed;
        private int Ends(Func<int> call)
        {
            if (InCall == 0 || --InCall > 0) return call();
            Opens!(); int code = call(); var told = (answer, error); Followed!(); (answer, error) = told; return code;
        }

        // m6h_overlay_shown: exactly the two fields; a token that is not the delivery's confirms nothing.
        public int Shown(string confirmation) => Passes(() => Ends(() => Confirmed(confirmation)), true);
        private int Confirmed(string confirmation)
        {
            Calls.Add("shown " + confirmation); BeforeShown?.Invoke(); BeforeShown = null;
            JsonObject? asked = null; try { asked = JsonNode.Parse(confirmation) as JsonObject; } catch (JsonException) { }
            if (asked is not { Count: 2 } || asked["layout"] is not JsonValue || asked["token"] is not JsonValue) return Fail("confirm the layout with both its layout id and the token delivered with it");
            string? fault = Settle()?.Message;
            if ((string?)asked["layout"] == Owed && (string?)asked["token"] == token && token != null)
            {
                if (Refuses.TryGetValue("shown", out string? why)) return Fail("cannot confirm this layout: " + why);
                (Owed, token) = (null, null);
            }
            Middle(); return Tell("shown", () => Standing(fault, true));
        }

        int IOverlayHost.Lay(string product)
        {
            Calls.Add("lay"); Product = product;
            JsonNode shipped = JsonNode.Parse(product)!;
            layouts = K2C1Layouts((JsonArray)shipped["layouts"]!.DeepClone());
            foreach (var (row, kind) in shipped["commands"]!.AsObject()) kinds[row] = (string)kind!;
            foreach (JsonNode? binding in shipped["keymap"]!.AsArray())
            {
                keys["keymap." + binding!["context"] + "." + binding["key"]] = binding; string row = (string)binding["command"]!;
                if (KeepsKeys(row) || kinds.GetValueOrDefault(row) == "commit") keepers[(string)binding["key"]!] = row;
            }
            JsonNode seats = JsonNode.Parse(System.IO.File.ReadAllText(FileAt("data/design/keymap.json")))!["seats"]!;
            foreach (JsonNode? seat in seats["held"]!.AsArray().Concat(seats["retained"]!.AsArray())) keepers.TryAdd((string)seat!["key"]!, "twist.apply");
            (held, unseen) = (null, "again");
            // An unreadable file is no answer: the product's own settings are laid, and the file's once it can be read.
            if (Unreadable != null) (readable, File) = (File, Steps[0]);
            string? word = Recorded().Word; return Tell("lay", () => Take(ref word)!);
        }
        private K2C1Custom? readable;
        // What the host found: no file until one was written, and "set-aside" stands until then too.
        private string found;
        // The digest of the file, which a change of it names.
        private string? Base => Unreadable == null && found == "used" ? Digest(File) : null;

        int IOverlayHost.Preview(string request, out ulong id) { ulong given = 0; int code = Passes(() => Ends(() => Prepared(request, out given)), true); id = given; return code; }
        private int Prepared(string request, out ulong id)
        {
            Calls.Add("preview"); (Request, id) = (request, 0); BeforePreview?.Invoke(); BeforePreview = null;
            if (Settle() is { } fault) return Fail(fault.Message);
            Middle(); if (Unreadable != null) return Fail(Unreadable);
            JsonObject asked = JsonNode.Parse(request)!.AsObject(); K2C1Custom after; string how, layout = ""; bool shows;
            if (asked["to"] is JsonObject to)
            {
                if ((string?)asked["base"] != Base) return Fail("another window changed your customisations meanwhile; nothing was written: try again");
                (asked, Request) = (to, to.ToJsonString());
            }
            if (asked.ContainsKey("customisation")) return Fail(NoRun);
            if (asked.ContainsKey("run"))
            {
                if (asked.Count != 2 || asked["run"] is not JsonValue number) return Fail("the script's changes: expected the number of a run");
                if (asked["layout"] is not JsonValue inUse) return Fail("the script's changes: the layout in use is missing");
                if ((int)number != Run) return Fail("this run is not one of the open session; run it again");
                (after, how, layout) = (Asked!, "run", (string)inUse!); shows = after.Shown != layout;
            }
            else if (asked.ContainsKey("retry"))
            {
                if (asked.Count != 1 || (bool?)asked["retry"] != true) return Fail("expected {\"retry\": true}");
                var (word, reason) = Recorded();
                if (word is not ("pending" or "incomplete")) return Fail(word == "unknown" ? reason! : "no change waits to be applied again");
                if (Fits != null) return Fail(Fits);
                (after, how, shows) = (goal, "retry", goal.Shown != start.Shown);
            }
            else if (asked.ContainsKey("tool") || asked.ContainsKey("shipped"))
            {
                // K2 gap 26w: a copy in the place of a module, one module back, or all (overlay/copies.rs, asked).
                string[] tools = asked["tool"] is { } tool ? goal.Tools.Append((string)tool["replaces"]!).Distinct().ToArray() : asked["shipped"] is { } back ? goal.Tools.Where(one => one != (string)back!).ToArray() : Array.Empty<string>();
                (after, how, shows) = (goal with { Tools = tools }, "file", false);
            }
            else
            {
                try { (after, how, shows) = (K2C1Read(asked, goal.Shown), "file", false); } catch (FormatException broken) { return Fail("the overlay: " + broken.Message); }
            }
            ulong next = previews + 1;
            int code = Tell("preview", () =>
            {
                (previews, held) = (next, (next, after, how, File.Text, layout));
                JsonArray changes = Changes(File, after);
                foreach (JsonNode? more in JsonNode.Parse(Extra)!.AsArray()) changes.Add(more!.DeepClone());
                var json = new JsonObject { ["version"] = 1, ["id"] = next, ["digest"] = InForce(after), ["changes"] = changes, ["stored"] = JsonNode.Parse(Stored), ["look"] = Texts(after.Look), ["dropped"] = LeftOut(after) };
                return Showing(json, shows ? after.Shown : null);
            });
            if (code == OverlaySession.Ok) id = next;
            return code;
        }

        int IOverlayHost.Commit(ulong id) { int code = Passes(() => Ends(() => Commits(id)), true); AfterCommit?.Invoke(); return code; }
        private int Commits(ulong id)
        {
            Calls.Add("commit " + id); BeforeCommit?.Invoke(); BeforeCommit = null;
            var shown = held is { } last && last.Id == id ? held : null; if (shown != null) held = null;
            if (Settle() is { } fault) return Failed(fault.Code, false, fault.Recorded, fault.Message);
            if (Unreadable != null) return Failed("not-written", false, "no", Unreadable);
            if (shown is not { } it) return Failed("stale", false, "no");
            if (it.Base != File.Text) return Failed("stale", false, it.Way == "retry" && Recorded().Word is "pending" or "incomplete" ? Recorded().Word! : "no");
            if (CommitFails is { Published: false } refusal)
            {
                if (refusal.Code == "not-recorded") held = it;
                return Failed(refusal.Code, false, refusal.Recorded);
            }
            if (it.Way == "run")
            {
                (start, goal) = (File with { Shown = it.InUse }, it.After);
                if (owedWith == File.Text) owedWith = null;
                Cut(); Steps.Add(goal); before[++At] = start; Hand.Remove(At);
                Selects();
                way = "change"; Receipt("work.layout.set", "step");
            }
            if (WriteFails != null && it.After.Text != File.Text) return it.Way == "file" ? Failed("not-written", false, "no", WriteFails) : Failed("not-written", false, "pending", "the step is in this session's history: " + WriteFails);
            if (it.Way == "file" || it.After.Text != File.Text) found = "used";
            (File, unseen) = (it.After, it.Way == "file" ? unseen ?? "again" : "live");
            Middle(); string? word = Recorded().Word;
            return CommitFails is { } late ? Failed(late.Code, true, late.Recorded) : Tell("commit", () => Take(ref word)!);
        }

        // A commit that does not simply succeed: its sentence says nothing that the window could go by.
        private int Failed(string code, bool published, string recorded, string? message = null)
        {
            string? word = Recorded().Word; message ??= Nonsense + " " + code;
            JsonObject json = published ? Take(ref word)! : new JsonObject { ["version"] = 1 };
            (json["code"], json["published"], json["recorded"], json["message"]) = (code, published, recorded, message);
            Fail(message); answer = Answers.GetValueOrDefault("commit") ?? json.ToJsonString();
            return 4;
        }

        // Every call that prepares or tells settles first: a step back or forth of this opening goes to the file once. What
        // keeps it out of the file is told once, too, with the code and the word that a commit gives it.
        private (string Code, string Recorded, string Message)? Settle()
        {
            if (readable is { } file && Unreadable == null) (File, readable, unseen) = (file, null, "again");
            if (!follows || Safe || layouts == null || FateUnknown != null) return null;
            follows = false;
            if (Unreadable != null) return ("not-written", "unknown", Unreadable);
            bool only = start.Text == goal.Text;
            if (!only && Recorded().Word == "other") return ("stale", "other", "your customisations changed since this step");
            if (!only && WriteFails != null && goal.Text != File.Text) return ("not-written", Recorded().Word!, "the step is in this session's history: " + WriteFails);
            if (!only && goal.Text != File.Text) (File, found) = (goal, "used");
            unseen = "live";
            return null;
        }

        // The session's last change of the customisations, and the file: the host's seven words, and why.
        private (string? Word, string? Reason) Recorded()
        {
            if (Steps.Count == 1) return (null, null);
            if (Safe) return ("unknown", "safe mode does not read your customisations");
            if ((FateUnknown ?? Unreadable) is { } why) return ("unknown", why);
            if (File.Text == goal.Text) return NoEffect.Count == 0 ? ("in-use", null) : ("incomplete", string.Join("; ", NoEffect.Select(entry => entry.Reason)));
            return File.Text == start.Text ? ("pending", Fits ?? Starts) : ("other", null);
        }

        // Overlay::take: what the window takes over, with the layout that no window has confirmed. A live delivery is given
        // once; any other comes again until it is confirmed.
        private JsonObject? Take(ref string? word)
        {
            string? fresh = unseen; unseen = null;
            JsonObject? plain = fresh == null ? null : Laid();
            if (layouts == null || Owed == null || owedWith != null && owedWith != File.Text) return plain;
            if (Layouts(File).All(layout => (string?)layout["id"] != Owed))
            {
                plain?["dropped"]!.AsArray().Add(new JsonObject { ["place"] = "layout", ["code"] = "unknown-layout", ["message"] = "there is no layout " + Owed });
                return plain;
            }
            if (token != null && !repeat) return plain;
            token ??= "token-" + ++tokens; repeat = fresh != "live";
            if (repeat && word == "in-use") word = "unconfirmed";
            JsonObject laid = Laid(); (laid["layout"], laid["token"]) = (Owed, token);
            return laid;
        }

        private JsonObject Standing(string? fault, bool taking)
        {
            string? line = Safe ? null : Line; Line = null; if (line != null) found = "set-aside";
            // The file is opened before the session: there is no change to tell of then.
            (string? word, string? reason) = taking ? Recorded() : (null, null);
            JsonObject? pending = word != "pending" ? null
                : Showing(new JsonObject { ["name"] = "studio", ["source"] = "customise", ["step"] = way, ["changes"] = Changes(File, goal), ["stored"] = new JsonArray() }, goal.Shown == start.Shown ? null : goal.Shown);
            JsonObject? applied = taking && !Safe ? Take(ref word) : null;
            if (word == "unconfirmed") reason = Unshown;
            var state = new JsonObject
            {
                ["version"] = 1, ["safe_mode"] = Safe, ["file"] = Safe ? "safe-mode" : Unreadable != null ? "unreadable" : found, ["line"] = line, ["overlay"] = Unreadable != null ? null : K2C1File(File), ["base"] = Safe ? null : Base,
                ["digest"] = layouts == null ? null : InForce(File), ["kernel"] = new JsonObject { ["state"] = "unlisted", ["part"] = null }, ["recorded"] = word, ["reason"] = reason,
                ["no_effect"] = new JsonArray(word == "incomplete" ? NoEffect.Select(entry => new JsonObject { ["place"] = entry.Place, ["reason"] = entry.Reason }).ToArray() : Array.Empty<JsonNode>()),
                ["pending"] = pending, ["applied"] = applied, ["fault"] = fault,
            };
            Tells?.Invoke(state);
            return state;
        }

        // Laid::digest: what is in force, so the same file has another one when a program's row comes or goes.
        private string InForce(K2C1Custom of) => Digest(Gone.Count == 0 ? of : of with { Keys = new(of.Keys.Where(key => !Gone.Contains(key.Value))) });
        private static string Digest(K2C1Custom of) => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(of.Text))).ToLowerInvariant();
        private static JsonObject Texts(Dictionary<string, string> texts) => new(texts.Select(text => KeyValuePair.Create(text.Key, (JsonNode?)text.Value)));
        private static JsonObject Showing(JsonObject json, string? layout) { if (layout != null) json["layout"] = layout; return json; }
        private IEnumerable<JsonObject> Layouts(K2C1Custom of) => layouts!.Order.Union(of.Layouts.Keys).Select(id =>
            K2C1Layout(id, of.Layouts.TryGetValue(id, out var own) ? own.Name : layouts.Names[id], own.Arrangement ?? layouts.Stored[id]));

        private JsonObject Laid() => new()
        {
            ["version"] = 1, ["digest"] = InForce(File),
            ["layouts"] = new JsonObject { ["format"] = "magic600-design-workspaces", ["version"] = 1, ["workspaces"] = new JsonArray(Layouts(File).ToArray()) },
            ["keymap"] = new JsonObject { ["format"] = "magic600-design-keymap", ["version"] = 1, ["radials"] = new JsonObject(), ["bindings"] = new JsonArray(File.Keys.Select(key => K2C1Bound(key.Key, key.Value)).Where(bound => Refused(bound) == null).ToArray()) },
            ["look"] = Texts(File.Look), ["dropped"] = LeftOut(File),
        };

        // c600_overlay::changes: every place in force that is another one after, the shipped keys among them.
        private JsonArray Changes(K2C1Custom before, K2C1Custom after)
        {
            SortedDictionary<string, JsonNode> Places(K2C1Custom of)
            {
                var places = new SortedDictionary<string, JsonNode>(keys, StringComparer.Ordinal);
                foreach (JsonObject layout in Layouts(of)) places["layouts." + layout["id"]] = layout;
                places["layouts.#order"] = new JsonArray(Layouts(of).Select(layout => layout["id"]!.DeepClone()).ToArray());
                foreach (var (key, row) in of.Keys)
                {
                    JsonObject bound = K2C1Bound(key, row); if (Refused(bound) != null) continue; string place = "keymap." + bound["context"] + "." + bound["key"];
                    if (row == "") places.Remove(place); else places[place] = places["router[0]." + place] = bound;
                }
                foreach (var (name, value) in of.Look) places["theme." + name] = value;
                foreach (string tool in of.Tools) places["tools." + tool] = new JsonObject { ["module"] = "mine", ["digest"] = new string('d', 64) };
                return places;
            }
            var (was, now) = (Places(before), Places(after));
            return new JsonArray(was.Keys.Union(now.Keys).Where(place => !JsonNode.DeepEquals(was.GetValueOrDefault(place), now.GetValueOrDefault(place))).OrderBy(place => place, StringComparer.Ordinal)
                .Select(place => new JsonObject { ["place"] = place, ["before"] = was.GetValueOrDefault(place)?.DeepClone(), ["after"] = now.GetValueOrDefault(place)?.DeepClone() }).ToArray());
        }

        // ----- the session behind the gate -----

        public bool Open => true;
        string? ISessionHost.Command => "c" + sequence;
        void ISessionHost.SettleKeys() { Action? key = KeyOnItsWay; KeyOnItsWay = null; key?.Invoke(); }
        (bool Taken, bool Ended, string? Why) ISessionHost.Cancel(SessionJob job) => (false, false, null);
        string? ISessionHost.Recover() => null;
        // Shell.Results.cs ends the keys first: a row that was meant for another opening is not sent.
        (bool Taken, ulong Job, string? Why) ISessionHost.Invoke(string row, string args)
        {
            int opened = Openings; return Passes(() => Openings != opened ? (false, 0ul, SessionRows.OtherSession) : Takes(row, args));
        }
        private (bool Taken, ulong Job, string? Why) Takes(string row, string args)
        {
            if (row == "work.layout.set")
            {
                Calls.Add(row);
                string hand = JsonNode.Parse(args)!["layout"]!["hand1"]!.GetValue<string>();
                // rust/c600-command (layer.rs, BY_HAND): what is arranged by hand is kept and is no step.
                if (hand.StartsWith("AAAA", StringComparison.Ordinal)) { Record = hand; Receipt(row, null); return (true, 0, null); }
                Cut();
                Steps.Add(File);
                Hand[++At] = hand; (earlier[At], Record) = (Record, hand);
                Receipt(row, "step");
                return (true, 0, null);
            }
            Calls.Add(row); int by = row == OverlaySession.UndoRow ? -1 : 1;
            Equal(args, "{\"hint\":" + Hint(At + by) + "}", "a step of the session's history does not go with the session's hint");
            BeforeStep?.Invoke(); BeforeStep = null;
            if (StepFails != null) return (false, 0, StepFails);
            if (StepRuns != 0) { running = by; return (true, StepRuns, null); }
            if (StepEnds != "committed") Receipt(row, null, StepEnds); else Step(by);
            return (true, 0, null);
        }
        /// <summary>What becomes of a step that the window asks for: the call fails, the receipt has another outcome, or the step
        /// runs on under this number until <see cref="Ends"/>.</summary>
        public string? StepFails;
        public string StepEnds = "committed";
        public ulong StepRuns;
        private int running;
        public void Ends(string outcome)
        {
            ulong job = StepRuns; StepRuns = 0;
            if (outcome == "committed") Step(running, job); else Receipt(running < 0 ? OverlaySession.UndoRow : OverlaySession.RedoRow, null, outcome, job);
            Read();
        }

        /// <summary>One step back or forth of the session's layout history, whoever asked for it.</summary>
        public void Step(int by, ulong job = 0)
        {
            if (Hand.ContainsKey(by < 0 ? At : At + 1))
            {
                Record = by < 0 ? earlier.GetValueOrDefault(At) : Hand[At + 1];
                At += by;
                Receipt(by < 0 ? OverlaySession.UndoRow : OverlaySession.RedoRow, by < 0 ? "undo" : "redo", job: job);
                return;
            }
            (start, goal) = by < 0 ? (Steps[At], before[At]) : (before[At + 1], Steps[At + 1]); At += by;
            (way, follows) = (by < 0 ? "undo" : "redo", true);
            Selects();
            Receipt(by < 0 ? OverlaySession.UndoRow : OverlaySession.RedoRow, way, job: job);
        }

        /// <summary>Another program writes the file.</summary>
        public void Foreign(K2C1Custom file) => (File, found, unseen) = (file, "used", "again");

        /// <summary>The session is opened again, by this window or the next one: every delivery is made anew.</summary>
        public K2C1Host Reopened() { (token, repeat, unseen, follows, held) = (null, true, null, false, null); return this; }

        /// <summary>Another session is open, over the same file. It has a layout history of its own: none, or one change from
        /// <paramref name="from"/> to <paramref name="to"/>, which its solver may have taken back.</summary>
        public void Another(K2C1Custom? from, K2C1Custom? to, bool undone)
        {
            Hand.Clear(); Record = null; numbers.Clear();
            Openings++; Steps.Clear(); before.Clear(); Steps.Add(from ?? new K2C1Custom('0')); (At, start, goal, Owed, owedWith, StepRuns) = (0, Steps[0], Steps[0], null, null, 0);
            if (to != null) { Steps.Add(to); before[1] = Steps[0]; (At, start, goal, way) = undone ? (0, to, Steps[0], "undo") : (1, Steps[0], to, "change"); }
            // What the window was not told yet of the file, the next answer still tells.
            string? untold = unseen == null ? null : "again"; Reopened(); unseen = untold; Selects();
        }

        public void Read()
        {
            if (receipts.Count == 0) return;
            string text = string.Join(",", receipts); receipts.Clear();
            Feed!.Take("{\"version\":1,\"oldest\":1,\"latest\":" + sequence + ",\"receipts\":[" + text + "]}");
        }

        private string Hint(int to) => to >= 0 && to < Steps.Count ? "{\"to\":" + to + ",\"target\":" + Number(Math.Max(to, At)) + "}" : "null";
        /// <summary>A receipt of the layout history as it stands; without a row, the session's opening.</summary>
        public void Receipt(string? row, string? how, string outcome = "committed", ulong job = 0)
        {
            const string revision = "{\"session\":\"s\",\"mode\":\"full\",\"digest\":\"d\",\"epoch\":1}", none = "{\"cursor\":0,\"length\":0}";
            static string Text(string? text) => text == null ? "null" : "\"" + text + "\"";
            receipts.Add("{\"version\":1,\"sequence\":" + ++sequence + ",\"command\":\"c" + sequence + "\",\"source\":" + Text(row == null ? "session" : "invoke") + ",\"ticket\":null,\"row\":" + Text(row) + ",\"args\":null,\"letters\":null,\"outcome\":" + Text(outcome) + ",\"code\":null,\"message\":null,\"preview\":null,\"job\":" + (job == 0 ? "null" : job) + ",\"before\":" + (row == null ? "null" : revision)
                + ",\"after\":" + revision + ",\"display\":{\"state\":\"current\",\"engine_revision\":" + sequence + "},\"history\":{\"changed\":" + Text(row == null || how == null || outcome != "committed" ? "none" : "workspace") + ",\"how\":" + Text(how) + ",\"steps\":1,\"mechanical\":{\"before\":null,\"after\":" + none + ",\"undo\":null,\"redo\":null},"
                + "\"workspace\":{\"before\":null,\"after\":{\"cursor\":" + At + ",\"length\":" + (Steps.Count - 1) + "},\"undo\":" + Hint(At - 1) + ",\"redo\":" + Hint(At + 1) + "}}}");
        }
    }

    private static JsonObject K2C1Layout(string id, string name, string arrangement) => new() { ["id"] = id, ["name"] = name, ["arrangement"] = JsonNode.Parse(arrangement) };
    private static WorkspaceSet K2C1Layouts(JsonArray layouts) => WorkspaceSet.Parse(new JsonObject { ["format"] = "magic600-design-workspaces", ["version"] = 1, ["workspaces"] = layouts }.ToJsonString());

    private static (WorkspaceSet Layouts, Keymap Keys, CommandRegistry Registry, Appearance Look) K2C1Product()
    {
        var design = DesignSystem.Load(FileAt("data/design/system.json"));
        var themes = Directory.GetFiles(FileAt("data/design/themes"), "*.json").OrderBy(p => p, StringComparer.Ordinal).Select(p => ThemeFamily.Load(p, design)).ToArray();
        var registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/command-table.json")));
        return (WorkspaceSet.Load(FileAt("data/design/workspaces.json")), Keymap.Load(FileAt("data/design/keymap.json"), registry), registry, new Appearance(design, themes));
    }

    /// <summary>The window as Shell and ShellChrome join it: the file is opened before the session, laid once while the frame is
    /// made, and the overlay is asked first who owns a row.</summary>
    private sealed class K2C1Window : IOverlayWindow
    {
        public readonly K2C1Host Host;
        public readonly OverlaySession Overlay;
        public readonly List<(string Text, bool Warns)> Said = new();
        private readonly SessionGate gate;
        private Keymap keys;

        /// <summary><paramref name="keySteps"/>: a key set is a step of the layout history (KeySets.LayoutPart), as it is with
        /// --d02 alone.</summary>
        public K2C1Window(K2C1Host host, bool safeMode = false, bool previews = true, bool keySteps = true)
        {
            Host = host; Overlay = new OverlaySession(host); Tracker = new(Rebuilt);
            Overlay.Open("user", safeMode);
            (Layouts, keys, CommandRegistry registry, Look) = K2C1Product(); shipped = Layouts;
            // The shipped key set, and one whose keys the host gives away.
            over = laidKeys => new KeySets(laidKeys, new[] { ("left-hand", File.ReadAllText(FileAt("data/design/keymaps/left-hand.json"))), ("own-keys", K2C1OwnKeys) }, registry);
            KeySets = over(keys).Presets;
            foreach (var (side, panel) in new[] { (DockSide.Left, "library"), (DockSide.Left, "scripts"), (DockSide.Right, "history"), (DockSide.Right, "inspector"), (DockSide.Bottom, "problems") }) Model.AddDockPanel(side, panel);
            if (Overlay.Lay(Layouts, keys, registry, Look) is { } laid) { (keys, Layouts, Layout) = (laid.Keys, laid.Layouts, laid.Show ?? Layout); Look.Restore(Overlay.Look); }
            sets = over(keys);
            Model.Apply(Layouts.Stored[Layout]);
            Previews = previews ? new LayoutPreviews(Model) { Rest = () => Layout + Look.Density } : null;
            Func<IReadOnlyList<string>> state = () => new[] { Look.Store(), Layout, Model.Store(), "off", Magic600.Chrome.KeySets.LayoutPart(sets, keySteps), LayoutTracker.MaximisedPart(Model, Bared) };
            Action<IReadOnlyList<string>> put = parts => { string was = Look.Density; Look.Restore(parts[0]); if (Look.Density != was) Densities.Add((Look.Density, Overlay.TakesUp)); if (OwnArrangement(parts[1]) != null) Pick(parts[1]); LayoutTracker.ApplyPanes(Model, parts, closed => { if (column?.Takes(Layout, closed, WorkspaceSet.Holds(OwnArrangement(Layout), OrbitMap.Pane)) == true) furnished = true; }); if (Magic600.Chrome.KeySets.Restores(sets, keySteps, parts[4])) UseKeySet(parts[4]); };
            Tracker.Track(state.With(Overlay), put.With(Overlay));
            Feed = host.Feed = new SessionFeed(registry, () => "12:00");
            gate = new SessionGate(registry, Feed, host);
            Feed.Received += Overlay.Received;
            Overlay.Changed += () => Told = (Overlay.State, Overlay.Own().Count);
            host.Receipt(null, null); host.Read();
            Overlay.Attach(this);
        }

        /// <summary>Each density that a stored layout brought, and whether it came with a solve that opened or closed.</summary>
        public readonly List<(string Density, bool TakenUp)> Densities = new();
        public string Layout { get; private set; } = "solve";
        public WorkspaceSet Layouts { get; private set; }
        /// <summary>ChromeFrame.PresetNames.</summary>
        public IEnumerable<string> PresetNames => new LayoutKeeps.TakenNames(shipped, Layouts);
        private readonly WorkspaceSet shipped;
        public FrameModel Model { get; } = new();
        public LayoutKeeps? Keeps { get; } = new();
        public LayoutPreviews? Previews { get; }
        public Appearance Look { get; }
        public LayoutTracker Tracker { get; }
        public SessionFeed Feed { get; }
        public bool Warned => Said.Count > 0 && Said[^1].Warns;
        public string Notice => Said.Count > 0 ? Said[^1].Text : "";
        public bool Built { get; set; } = true;
        public Keymap Keys => keys;
        public string? KeySet => sets.Name;
        public IReadOnlyDictionary<string, Keymap> KeySets { get; }
        private Magic600.Chrome.KeySets sets;
        private readonly Func<Keymap, KeySets> over;
        public void UseKeySet(string name) => keys = sets.Choose(name);
        public void ResetLayout(string id) { Keeps!.Reset(id == Layout ? Model : null, id, OwnArrangement(id)!); if (id == Layout) furnished = false; }
        private string? OwnArrangement(string id) => Layouts.Stored.GetValueOrDefault(id) ?? Keeps!.Stored(id);
        private string Framed(string own) => LayoutPreviews.CopyOf(Model) is var probe && probe.Apply(own) ? probe.Store() : own;
        /// <summary>"Save as" (ChromeFrame.SaveWorkspace): the layout in use has a name of its own, and the one that it was keeps
        /// its edits.</summary>
        public void SaveAs(string name) { Equal(LayoutKeeps.NameReason(name, PresetNames), null); Layout = Keeps!.SaveAs(Model, Layout, Framed(OwnArrangement(Layout)!), name); Tracker.Record(); }
        /// <summary>The tabs of the bar, as ChromeFrame shows them.</summary>
        public string Tabs => string.Join(", ", Layouts.Order.Select(id => Layouts.Names[id]).Concat(Keeps!.Alone(Layouts).Select(id => Keeps.Name(id)! + "*")));
        public int Lists;
        /// <summary>What the number, its tooltip and an open list go by (ShellAdapters.Overlay.Count), as of the last word that
        /// something changed.</summary>
        public (string? State, int Own) Told;
        public void ShowOwn() => Lists++;
        /// <summary>The frame's picture is on the screen, as it was last built.</summary>
        public void Frame() => Overlay.Drawn();
        public string? State => Overlay.State;
        public string ToolKeys => string.Join(", ", Overlay.InForce!.ToolKeys.Select(key => key.Key + " " + key.Value));
        public bool Logged(string line) => Feed.Console.Console.Any(logged => logged.Contains(line));
        // ChromeFrame.TakeWorkspaces, on the models.
        public void TakeLayouts(WorkspaceSet next, string? show)
        {
            (IReadOnlyList<string> changed, string shown) = LayoutPreviews.Taking(Model, Layouts, next, Layout, show);
            Layouts = next;
            foreach (string id in changed) Keeps!.Forget(id);
            if (shown != Layout) { Pick(shown); foreach (string id in changed) Keeps!.Forget(id); } else if (changed.Contains(shown)) { Model.Apply(next.Stored[shown]); furnished = false; }
        }
        // ShellChrome.TakeLaidKeys: the key set in use lies over the laid keys.
        public void TakeKeys(Keymap taken) { string inUse = sets.Name; sets = over(taken); keys = sets.Choose(inUse); }
        public void TakeLook(string stored) => Look.Restore(stored);
        public void SettleKeys() => Host.Passes(() => { ((ISessionHost)Host).SettleKeys(); return 0; });
        public void TakeReceipts() => Host.Passes(() => { Host.Read(); return 0; });
        public SentCall Send(string row, string args, UserEvent? asked) => gate.Send(row, args, asked);
        public void Say(string text, bool warns) => Said.Add((text, warns));
        public void Unsay() { if (LayoutPreviews.IsApplied(Notice)) Said.Add(("", false)); }

        /// <summary>The host has gone over to another session (<see cref="K2C1Host.Another"/>), and the window follows it as
        /// Shell.Switched does. The receipts that it reads on the way are the earlier session's last ones, the next one's opening
        /// and what <paramref name="then"/> adds.</summary>
        public void Switch(K2C1Custom? from = null, K2C1Custom? to = null, bool undone = false, Action? then = null)
        {
            Host.Another(from, to, undone); Host.Receipt(null, null); then?.Invoke(); Follows();
        }
        public void Follows() { Overlay.Forget(); Host.Read(); Overlay.SessionChanged(); }
        /// <summary>The same in the host's call that is <paramref name="call"/> calls from now.</summary>
        public void SwitchIn(int call, Func<K2C1Custom> from, Func<K2C1Custom> to) => (Host.InCall, Host.Opens, Host.Followed) = (call, () => { Host.Another(from(), to(), false); Host.Receipt(null, null); }, Follows);

        /// <summary>The layout in use, the row on F8, the theme and the density.</summary>
        public string Shows => Layout + " | " + (Row("F8") ?? "-") + " | " + Look.Theme + " | " + Look.Density;
        /// <summary>The solver picks a layout, with no step of the session.</summary>
        public void Pick(string layout)
        {
            if (layout == Layout) return;
            if (OwnArrangement(Layout) is { } own) Keeps!.Keep(Layout, Model.Store(), Framed(own));
            Layout = layout; Model.Apply(Keeps!.Working(layout) ?? OwnArrangement(layout)!); furnished = false; Rebuilt();
        }
        /// <summary>The steps of a live solve in the right column (ShellAdapters.Place), which the window stands there by itself.</summary>
        public K2C1Window WithSteps()
        {
            column = new SolvingSteps(Model); Model.Changed += column.Follow; Keeps!.Left += column.Forget; Rebuilt();
            Previews!.Stands = layout => column.Comes(layout ??= Layout, WorkspaceSet.Holds(OwnArrangement(layout), OrbitMap.Pane)) ? SolvingSteps.Pane : null;
            return this;
        }
        private SolvingSteps? column;
        private bool furnished;
        private void Rebuilt() { if (column == null) return; if (column.Stand(Layout, Rearranged, WorkspaceSet.Holds(OwnArrangement(Layout), OrbitMap.Pane))) furnished = true; if (column.Owed) column.Give(Layout); }
        /// <summary>ChromeFrame.WorkspaceModified: the layout in use is marked as rearranged.</summary>
        public bool Rearranged => Model.Arranged() != Framed(OwnArrangement(Layout)!) || Bared;
        private bool Bared => furnished && !Model.IsOpen(SolvingSteps.Pane);
        /// <summary>The solver's hand changes the panes, and the frame is built again.</summary>
        public void Panes(Action<FrameModel> change) { change(Model); Rebuilt(); Tracker.Record(); Frame(); }
        public string? Row(string key) => keys.Resolve(key, new[] { "global" })?.Command;
        public string? LastCommit => Host.Calls.LastOrDefault(call => call.StartsWith("commit "));
        public int Called(string call) => Host.Calls.Count(c => c.Split(' ')[0] == call);
        public int Cursor => Tracker.Layout.Cursor;
        public string[] Steps => Tracker.Layout.Steps.Select(step => step.Name).ToArray();
        public string[] Lines => Previews!.Changes.Select(LayoutPreviews.ChangeLine).ToArray();

        /// <summary>ShellChrome.ExecuteAt: the overlay's row, its reason first, else the window's own. Whether it was the overlay's.</summary>
        public bool Press(string row, string? argument = null, bool solver = true)
        {
            if (!Overlay.Handles(row, argument)) { if (LayoutTracker.Handles(row)) Tracker.Execute(row, argument); return false; }
            if (Overlay.Unavailable(row, argument) is { } why) Say(why, true); else Overlay.Execute(row, argument, solver ? UserEvent.Click("test") : null);
            return true;
        }
        public bool Apply(bool solver = true) => Press(LayoutPreviews.ApplyRow, LayoutPreviews.Argument + Previews!.Current?.Id, solver);
        public string Script(K2C1Custom asked) { Host.Asked = asked; return Overlay.Prepare(K2C1Run); }
        /// <summary>A change of the appearance by the solver's hand, which is no step.</summary>
        public void Tune(Action<Appearance> change) { change(Look); Tracker.Record(); }
        public void Keep(string? place = null) => Press(OwnChanges.KeepRow, place);
        public void Back(string place) => Press(OwnChanges.BackRow, place);
        /// <summary>The list of own changes: the place, what stands now, what the program ships, and the note.</summary>
        public string[] Own => Overlay.Own().Select(own => own.Place + " | " + own.Now + " | " + own.Before + (own.Note == null ? "" : " | " + own.Note)).ToArray();
        /// <summary>A named run of a script, which is one step of the layout history.</summary>
        public void Runs(Action change) => Tracker.Run("Script", change);
        public void RunLook(Action<Appearance> change) => Runs(() => change(Look));
        public void RunPair(double ratio) => Runs(() => Model.SetPairArrangement(Model.PairArrangement, ratio));
        /// <summary>The panes, arranged by hand.</summary>
        public void Arrange(double ratio) { Model.SetPairArrangement(Model.PairArrangement, ratio); Tracker.Record(); }
    }

    // What the window is told of a run that customises: its number, and what it was. The host has the changes themselves.
    private static readonly string K2C1Run = "{\"run\":7,\"operations\":[{\"op\":\"density\",\"preset\":\"comfortable\",\"version\":1}],\"module\":\"customise\",\"entry\":\"studio\",\"author\":\"own\",\"closure\":\"" + new string('c', 64) + "\",\"source\":\"" + new string('5', 64) + "\",\"policy\":null}";
    private const string K2C1OwnKeys = """{"format":"magic600-design-keymap","version":1,"radials":{},"bindings":[{"key":"F9","context":"global","command":"help.open"},{"key":"Ctrl+F9","context":"global","command":"theme.select","argument":"next","label":"Next theme"},{"key":"F7","context":"global-view","command":"display.frame.toggle"},{"key":"Shift+Slash","context":"global","command":""}]}""";
    private const string K2C1Stacked = """{"docks":{"left":"library","right":"history","bottom":null},"pair":{"arrangement":"stacked","ratio":0.6},"focus":false,"centre":{"tabs":["pair"],"active":0}}""";
    private const string K2C1Shipped = "solve | - | graphite | compact", K2C1InStudio = "reference | display.frame.toggle | paper | comfortable";
    private const string K2C1Undo = OverlaySession.UndoRow, K2C1Redo = OverlaySession.RedoRow, K2C1Roll = OverlaySession.RollRow;
    private static K2C1Custom K2C1Studio => new('a')
    {
        Look = new() { ["density"] = "comfortable", ["theme"] = "paper" }, Keys = new() { ["F8"] = "display.frame.toggle" },
        Layouts = new() { ["reference"] = ("Learn", K2C1Stacked) }, Shown = "reference",
    };
    private static K2C1Custom K2C1Dense => new('b') { Look = new() { ["density"] = "comfortable" } };
    private static bool K2C1Same(string a, string b) => JsonNode.DeepEquals(JsonNode.Parse(a), JsonNode.Parse(b));

    // ----- C1: the start -----

    private static void K2C1ProductDescription()
    {
        var (layouts, keys, registry, look) = K2C1Product();
        JsonNode product = JsonNode.Parse(OverlaySession.BuildProductJson(layouts, keys, registry, look))!, theme = product["theme"]!;
        string[] Fields(JsonNode? of) => of!.AsObject().Select(field => field.Key).ToArray();
        string[] Texts(JsonNode? of) => of!.AsArray().Select(text => (string)text!).ToArray();
        Sequence(Fields(product), new[] { "format", "version", "layouts", "keymap", "commands", "theme" }, "the product has other fields than c600_overlay::Product::parse reads");
        Equal((string?)product["format"], "magic600-overlay-product"); Equal((int)product["version"]!, 1);
        Sequence(product["layouts"]!.AsArray().Select(l => (string?)l!["id"] + " " + l["name"]), layouts.Order.Select(id => id + " " + layouts.Names[id]), "the shipped layouts");
        Check(product["layouts"]!.AsArray().All(l => JsonNode.DeepEquals(l!["arrangement"], JsonNode.Parse(layouts.Stored[(string)l["id"]!]))), "a shipped arrangement is another one in the product");
        Sequence(product["keymap"]!.AsArray().Select(b => (string?)b!["context"] + " " + b["key"] + " " + b["command"] + " " + b["argument"] + " " + b["label"]),
            keys.Bindings.Select(b => b.Context + " " + b.Key + " " + b.Command + " " + b.Argument + " " + b.Label), "the shipped keys");
        Sequence(product["commands"]!.AsObject().Select(row => row.Key + " " + row.Value), registry.Commands.Values.OrderBy(row => row.Id, StringComparer.Ordinal).Select(row => row.Id + " " + row.Kind), "the rows and their kinds");
        Sequence(Fields(theme), new[] { "families", "densities", "scenes", "roles", "scale" }, "the theme has other fields than the host reads");
        Sequence(Fields(theme["families"]), look.Themes.Select(family => family.Id), "the theme families");
        Check(look.Themes.All(family => family.Knobs.All(knob => theme["families"]![family.Id]![knob.Key]!.ToJsonString() == JsonSerializer.Serialize(new[] { knob.Value.Min, knob.Value.Max }))), "a knob's range is another one in the product");
        Sequence(Texts(theme["densities"]), look.System.Densities); Sequence(Texts(theme["scenes"]), ThemeFamily.SceneLooks);
        Sequence(Texts(theme["roles"]), look.System.Roles.Keys.OrderBy(role => role, StringComparer.Ordinal));
        Equal(theme["scale"]!.ToJsonString(), "[0.5,4]", "the range of the display scale");
    }

    private static void K2C1OpenedOnceAndLaidOnce()
    {
        Equal(OverlaySession.ResolveFolder(null, "user"), Path.Combine("user", "overlay"), "the folder beside the shell's user data");
        Equal(OverlaySession.ResolveFolder(" D:/mine ", "user"), "D:/mine", "M600_OVERLAY_DIR does not name the folder");
        // The solver's file of an earlier session, with a key let go, and one on a language-defined row that this window has not.
        var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F8"] = "display.frame.toggle", ["F6"] = "", ["F9"] = "tool.mine.count" } });
        var window = new K2C1Window(host);
        Sequence(host.Calls, new[] { "open", "lay", "state" }, "the start asks the host otherwise than once each");
        Equal(host.Folder, "user"); Equal(window.Overlay.Off, null);
        Equal(window.Shows, "solve | display.frame.toggle | paper | comfortable", "the customisations are not in force at the start");
        Check(K2C1Same(window.Layouts.Stored["reference"], K2C1Stacked), "the solver's layout is not in force at the start");
        Equal(window.Row("F6"), null, "a key that the solver let go runs its shipped row"); Equal(window.Row("F9"), null, "a key of a row that this window has not");
        Equal(window.Row("F1"), "help.open", "a key that the solver left alone lost its row");
        Equal(window.Said.Count, 0, "a start with nothing to say says something");
        window.Overlay.SessionChanged();
        Sequence(host.Calls, new[] { "open", "lay", "state", "state" }, "another session opens or lays the customisations again");
    }

    private static void K2C1DamagedMissingAndUnreadable()
    {
        const string damage = "Your customisations are not in use: overlay.json is damaged (line 2, column 22, keymap[0].key: expected a text). It was kept as overlay.set-aside-1.json.";
        var window = new K2C1Window(new K2C1Host { Line = damage });
        Sequence(window.Said, new[] { (damage, true) }, "a file that was set aside is not said once, as a warning");
        Check(window.Feed.Console.Console.Any(line => line.Contains(damage)), "the Console has not the line of a file that was set aside");
        window.Overlay.SessionChanged(); Equal(window.Said.Count, 1, "the line of the start is said again");
        Equal(window.Shows, K2C1Shipped, "a damaged file changes the product");
        // Entries that are left out have their reason: the one, or all of them in the Console.
        const string tool = "{\"place\":\"tools[0]\",\"code\":\"not-built\",\"message\":\"tool replacements are not in this build\"}", key = "{\"place\":\"keymap[0]\",\"code\":\"unknown\",\"message\":\"there is no row gone\"}";
        const string said = "Not in use: tools[0]: tool replacements are not in this build";
        Equal(new K2C1Window(new K2C1Host(K2C1Dense) { Dropped = "[" + tool + "]" }).Notice, said, "one entry that is left out");
        window = new K2C1Window(new K2C1Host(K2C1Dense) { Dropped = "[" + tool + "," + key + "]" });
        Sequence(window.Said, new[] { ("2 customisations are not in use; the Console says why", true) }, "two entries that are left out");
        Check(window.Feed.Console.Console.Any(line => line.Contains(said)) && window.Feed.Console.Console.Any(line => line.Contains("Not in use: keymap[0]: there is no row gone")), "the Console does not say why");
        // An answer that this build cannot read, or a call that is refused, leaves the product as it is and stops nothing.
        foreach (var (call, answer) in new[] { ("open", "no json"), ("open", "{}"), ("open", "[]"), ("lay", "{\"version\":2}"), ("lay", "{\"version\":1}"), ("lay", "{\"version\":1,\"digest\":7}"), ("open", ""), ("lay", "") })
        {
            var host = new K2C1Host(K2C1Studio);
            if (answer == "") host.Refuses[call] = "the folder cannot be read"; else host.Answers[call] = answer;
            window = new K2C1Window(host);
            Check(window.Said.Count == 1 && window.Warned && (answer == "" ? window.Notice == "the folder cannot be read" : window.Notice.StartsWith("Your customisations could not be read: ")), "an unreadable " + call + " is not said once: " + window.Notice);
            Equal(window.Shows, K2C1Shipped, "an unreadable " + call + " changes the product"); Equal(host.Calls[^1], call, "the host is asked on after an unreadable " + call);
            Equal(window.Script(K2C1Dense), window.Overlay.Off); Check(!window.Overlay.Handles(K2C1Undo, null), "the layout history of a window without customisations is the session's");
        }
        // A look that this window does not know is found before any part of the answer is taken over.
        window = new K2C1Window(new K2C1Host(K2C1Studio with { Look = new() { ["theme"] = "nobody" } }));
        Check(window.Said.Count == 1 && window.Warned && window.Notice.StartsWith("Your customisations could not be read: "), "a look that the window does not know is not said once: " + window.Notice);
        Equal(window.Shows, K2C1Shipped, "half of an answer is taken over");
        // A state that cannot be had is said, and nothing moves.
        window = new K2C1Window(new K2C1Host(K2C1Studio)); string before = window.Shows;
        window.Host.Refuses["state"] = "the journal is busy"; window.Overlay.SessionChanged(); Equal(window.Notice, "the journal is busy"); Equal(window.Shows, before);
        // A library without the exports, and no library.
        foreach (IOverlayHost? none in new IOverlayHost?[] { new K2C1Host { MissingExport = "m6h_overlay_preview" }, null })
        {
            var overlay = new OverlaySession(none); overlay.Open("user", false); var (layouts, keys, registry, look) = K2C1Product();
            Equal(overlay.Lay(layouts, keys, registry, look), null); Equal(overlay.Missing, RowWords.NotBuilt); Equal(overlay.Prepare(K2C1Run), RowWords.NotBuilt); overlay.SessionChanged();
            Equal((none as K2C1Host)?.Calls.Count ?? 0, 0, "a library without the exports is called");
        }
    }

    private static void K2C1FileThatCannotBeReadNow()
    {
        var host = new K2C1Host(K2C1Studio) { Unreadable = "overlay.json: access is denied" }; var window = new K2C1Window(host);
        Sequence(window.Said, new[] { (OverlaySession.UnreadableLine, true) }, "a file that cannot be read is not said once, as a warning: " + string.Join("; ", window.Said));
        Check(window.Shows == K2C1Shipped && window.Overlay.Off == null && window.State == OverlaySession.Unknown, "an unreadable file is a state of its own: " + window.State);
        // The host refuses each change over it; the window says why and moves nothing.
        Equal(window.Script(K2C1Dense), "overlay.json: access is denied"); Equal(window.Said[^1], ("overlay.json: access is denied", true)); Check(window.Previews!.Current == null, "a change over an unreadable file is held");
        // Once it can be read, it is taken over, and the window says so.
        host.Unreadable = null; window.Overlay.SessionChanged();
        Equal(window.Shows, "solve | display.frame.toggle | paper | comfortable"); Equal(window.Said[^1], (OverlaySession.TakenLine, false), "the file is taken over silently"); Equal(window.State, OverlaySession.InUse);
        // A file that goes away later leaves what is in use.
        host.Unreadable = "overlay.json: access is denied"; window.Overlay.SessionChanged(); Check(window.Shows == "solve | display.frame.toggle | paper | comfortable" && window.Notice == OverlaySession.UnreadableLine, "an unreadable file takes away what is in use: " + window.Notice);
    }

    private static void K2C1EveryWordOfTheState()
    {
        const string gone = "there is no command tool.mine.see";
        static JsonNode Left(params string[] places) => new JsonArray(places.Select(place => new JsonObject { ["place"] = place, ["reason"] = gone }).ToArray());
        foreach (var (word, left, state, notice) in new (string?, string[], string?, string?)[]
        {
            (null, [], null, null), ("in-use", [], OverlaySession.InUse, null), ("unconfirmed", [], OverlaySession.Unconfirmed, null), ("other", [], OverlaySession.Other, null),
            ("incomplete", ["keymap.global.F9"], OverlaySession.Partly, "Partly in use; not in use: keymap.global.F9: " + gone), ("incomplete", ["keymap.global.F9", "tools.residuals"], OverlaySession.Partly, "Partly in use; 2 parts are not in use, the Console says which"),
            ("unknown", [], OverlaySession.Unknown, OverlaySession.UnknownLine + ": " + K2C1Host.Nonsense), ("published", [], OverlaySession.Unknown, OverlaySession.UnknownLine + ": " + K2C1Host.Nonsense),
        })
        {
            var host = new K2C1Host(K2C1Studio); var window = new K2C1Window(host);
            host.Tells = json => (json["recorded"], json["no_effect"], json["reason"]) = (word, Left(left), word == null ? null : K2C1Host.Nonsense); window.Overlay.SessionChanged();
            Equal(window.State, state, "the state for " + word); Sequence(window.Said, notice == null ? Array.Empty<(string, bool)>() : new[] { (notice, true) }, "what the window says of " + word + ": " + window.Notice);
            Check(left.All(place => window.Logged("Not in use: " + place + ": " + gone)), "the Console does not name each part that is not in use");
        }
        // A waiting change without what waits, a word for the file, and settings that this window has not: none is a success.
        foreach (Action<JsonObject> strange in new Action<JsonObject>[] { json => (json["recorded"], json["pending"]) = ("pending", null), json => json["file"] = "somewhere", json => json["digest"] = new string('9', 64) })
        {
            var host = new K2C1Host(K2C1Studio); var window = new K2C1Window(host); host.Tells = strange; window.Overlay.SessionChanged(); Equal(window.State, OverlaySession.Unknown);
        }
    }

    private static void K2C1KeysOfToolRows()
    {
        // A row of the solver's own tools is the session's: its router runs the key, and the window knows which it is.
        var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F8"] = "tool.mine.count", ["F9"] = "tool.mine.see" } }); var window = new K2C1Window(host);
        Equal(window.ToolKeys, "global.F8 tool.mine.count, global.F9 tool.mine.see", "the keys of tool rows"); Equal(window.Row("F8"), null, "a key of a tool row runs a row of the window");
        window.Press(K2C1Undo); Equal(window.ToolKeys, "", "the undo leaves a tool's key");
    }

    private static void K2C1SafeModeAsksNothing()
    {
        foreach (bool asked in new[] { true, false })
        {
            // Asked for by this window, or found by the host itself.
            var host = new K2C1Host(K2C1Studio) { Safe = !asked }; var window = new K2C1Window(host, asked);
            Equal(window.Said.Count, 0, "safe mode is said twice in the bar"); Check(window.Logged(OverlaySession.SafeModeLine), "safe mode is not logged");
            Equal(window.Shows, K2C1Shipped, "safe mode uses the solver's file"); Check(window.Overlay.SafeMode, "the window does not know of its safe mode"); Equal(window.Overlay.Digest, null, "a run in safe mode names customisations");
            Equal(window.Script(K2C1Dense), OverlaySession.SafeModeLine, "a script's change in safe mode");
            Check(!window.Overlay.Handles(OverlaySession.RetryRow, null), "safe mode has a change to try again"); window.Overlay.SessionChanged();
            // The window's own layout history goes on, and the session's stays where it is.
            window.RunPair(.7); Check(!window.Press(K2C1Undo) && window.Model.PairRatio == .5, "the window's own layout step in safe mode");
            Check(!window.Press(K2C1Undo) && host.At == 1, "safe mode steps the session's customisations");
            Sequence(host.Calls, new[] { asked ? "open safe" : "open" }, "safe mode asks more of the host than to leave the file alone");
        }
    }

    // ----- C2: a change -----

    private static void K2C2PreviewSaysWhatApplyChanges()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host);
        string line = window.Script(K2C1Studio); LayoutPreview held = window.Previews!.Current!;
        Equal(host.Request, "{\"run\":7,\"layout\":\"solve\"}", "the host does not get the run's number with the layout in use, and these alone");
        Equal((held.Id, held.Name, held.Source, window.Previews.Overlay), ("customise.studio", "studio", "script", (ulong?)1), "the preview's names and the host's number");
        Sequence(window.Lines, new[] { "Layout: Solve → Learn", "Key F8: unbound → Show or hide 600-cell frame", "Layout Learn: views stacked", "Density: Compact → Comfortable", "Theme: Graphite → Paper" }, "the lines of the preview: " + string.Join("; ", window.Lines));
        Check(K2C1Same(held.Value, K2C1Stacked), "the schematic does not show the layout that Apply shows");
        Equal((line, false), (LayoutPreviews.PreparedLine(held), false)); Sequence(window.Said, new[] { (line, false) }, "a prepared change is not said once");
        Check(window.Shows == K2C1Shipped && window.Steps.Length == 1 && window.Called("commit") == 0, "a preview changes something");
        // A change that does not touch the arrangement keeps the solver's own.
        window.Arrange(.7); string arranged = window.Model.Store();
        window.Script(K2C1Dense); Equal(window.Previews.Current!.Value, arranged, "a change of the density shows another arrangement"); Sequence(window.Lines, new[] { "Density: Compact → Comfortable" });
        window.Apply(); Equal(window.Model.Store(), arranged, "a change of the density re-tiles the window"); Equal(window.Look.Density, "comfortable");
        // What the host refuses is said in its words, without the code.
        host.Refuses["preview"] = "change 1: there is no row gone"; Equal(window.Script(K2C1Studio), "change 1: there is no row gone"); Check(window.Warned && window.Previews.Current == null, "a refused script is no warning, or is held");
        // A run without a number, as the editor tells of one until the program runs its own: the host would refuse it.
        host.Refuses.Clear(); int asked = window.Called("preview"); Equal(window.Overlay.Prepare(K2C1Run.Replace("\"run\":7,", "")), OverlaySession.NoRun); Check(window.Warned && window.Called("preview") == asked, "the host is asked for a run that has no number");
    }

    private static void K2C2EveryPlaceAndStoredEntryIsSaid()
    {
        var host = new K2C1Host(new K2C1Custom('e') { Layouts = new() { ["old"] = ("Old", K2C1Stacked) } }); var window = new K2C1Window(host);
        host.Extra = """[{"place":"keymap.global-view.C","before":{"key":"C","context":"global-view","command":"display.frame.toggle"},"after":null},{"place":"panels.mine","before":null,"after":{}}]""";
        host.Stored = """
            [{"place":"theme.density","before":null,"after":"comfortable","reason":null},{"place":"theme.family","before":null,"after":"graphite","reason":null},{"place":"theme.knobs.paper.contrast","before":null,"after":1,"reason":null},
             {"place":"tools.residuals","before":null,"after":{},"reason":"tool replacements are not in this build"}]
            """;
        string side = window.Layouts.Stored["solve"];
        window.Script(new K2C1Custom('d')
        {
            Look = new() { ["density"] = "comfortable", ["knob.graphite.contrast"] = "1.1", ["override.paper.state.stale"] = "0.5 0.12 80" }, Keys = new() { ["F6"] = "", ["F9"] = "tool.mine.count" },
            Layouts = new() { ["solve"] = ("Puzzle", side), ["reference"] = ("Learn", K2C1Stacked), ["script"] = ("Script", side), ["gallery"] = ("Gallery", side), ["mine"] = ("Mine", K2C1Stacked) },
        });
        string[] expected =
        {
            "Key F6: Theme: next of the six presets → unbound", "Key F9: unbound → tool.mine.count", "Layout Gallery: views side by side", "Layout Mine: new", "Layout Old: removed", "Layout Learn: views stacked",
            "Layout Script: panes rearranged", "Layout solve: Solve → Puzzle", "Density: Compact → Comfortable", "Contrast (Graphite): 1.000 → 1.100", "Colour of state.stale (Paper): shipped → 0.5 0.12 80",
            "Key C (with Global chosen): Show or hide 600-cell frame → unbound", "panels.mine: changed",
            // Of the file's entries, those that no line above says: one that stands already, and one that is not in force.
            "Theme: Graphite", "Contrast (Paper): 1.000", "Not in use: tools.residuals: tool replacements are not in this build",
        };
        Sequence(window.Lines, expected, "the lines of the preview:\n" + string.Join("\n", window.Lines));
    }

    private static void K2C2LowContrastOfTheChangeAlone()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host);
        // Dark text on Graphite's dark panels, and light text on Paper's light ones, which is not the theme in use.
        foreach (var (family, colour) in new[] { ("graphite", "0.3 0 0"), ("paper", "0.95 0 0") })
        {
            string line = window.Script(new K2C1Custom('c') { Look = new() { ["override." + family + ".text.primary"] = colour } });
            Check(line.StartsWith("Low contrast: text.primary on ") && window.Warned && window.Previews!.Current == null, "an unreadable text of " + family + " is offered: " + line);
        }
        // The solver's own colours are the solver's: a change that leaves them alone is not refused for them.
        window.Look.SetOverride("text.primary", new Oklch(.3, 0, 0));
        window.Script(K2C1Dense); Check(window.Previews!.Current != null, "a change of the density is refused for a colour of the solver's own: " + window.Notice);
    }

    private static void K2C2ApplyIsTheSolversPress()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host);
        window.Script(K2C1Studio); window.Apply(solver: false);
        Check(window.Notice == SessionGate.SolverOnly && window.Called("commit") == 0 && window.Shows == K2C1Shipped && window.Previews!.Current != null, "a change is applied with nobody's press: " + window.Notice);
        // A key that was on its way arranges the panes: the preview is of another window now.
        host.KeyOnItsWay = () => window.Arrange(.7); window.Apply();
        Check(window.Notice == LayoutPreviews.StaleReason(window.Previews!.Current!) && window.Called("commit") == 0, "a stale preview is applied: " + window.Notice);
        window.Apply(); Equal(window.Called("commit"), 0, "a preview that is stale already is applied");
        window.Script(K2C1Studio); window.Apply();
        Equal(window.LastCommit, "commit 2", "the host commits another preview than the one shown"); Equal(window.Shows, K2C1InStudio, "Apply does not put everything in force");
        Check(K2C1Same(window.Model.Store(), K2C1Stacked), "Apply shows another arrangement"); Equal(window.Previews.Current, null, "a spent preview stays");
        Sequence(window.Steps, new[] { "Opened", "Layout preview: studio" }, "Apply is not one step of the layout history: " + string.Join("; ", window.Steps));
        Equal(window.Said[^1], ("Applied the layout studio", false));
    }

    private static void K2C2CommitByCodeNeverBySentence()
    {
        // The host's six codes with what each says of the file and of the session, and one that this window does not know;
        // whether the preview stays, and whether the window takes the change over. It asks how things stand after each.
        foreach (var (code, published, recorded, stays) in new[]
        {
            ("not-synced", true, "yes", false), ("not-synced", true, "no", false), ("not-recorded", false, "no", true), ("not-written", false, "no", false), ("not-written", false, "pending", false),
            ("stale", false, "no", false), ("stale", false, "pending", false), ("stale", false, "other", false), ("unknown", false, "unknown", false), ("unknown", false, "no", false), ("refused", false, "no", false), ("done", false, "yes", false),
        })
        {
            string of = code + ", recorded " + recorded; var host = new K2C1Host(); var window = new K2C1Window(host);
            window.Script(K2C1Studio); host.CommitFails = (code, published, recorded); host.Calls.Clear(); window.Apply();
            Equal(window.Said[^1], (K2C1Host.Nonsense + " " + code, true), of + ": the host's line"); Equal(window.Previews!.Current != null, stays, of + ": the preview stays");
            Equal(window.Shows, published ? K2C1InStudio : K2C1Shipped, of + ": what is in force"); Sequence(host.Calls, new[] { "commit 1", "state" }, of + ": what the window asks: " + string.Join("; ", host.Calls));
            if (!stays) continue;
            // The journal takes it at the next press.
            host.CommitFails = null; window.Apply(); Equal(host.Calls[^2], "commit 1"); Equal(window.Shows, K2C1InStudio, of + ": another press");
        }
        // Without a code that can be read, a failure is a refusal, and a success that cannot be read is no change here.
        foreach (bool fails in new[] { true, false })
        {
            var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio);
            host.Answers["commit"] = "{}"; if (fails) host.CommitFails = ("refused", false, "no"); window.Apply();
            Check(fails ? window.Notice == K2C1Host.Nonsense + " refused" : window.Notice.StartsWith("Your customisations could not be read: "), window.Notice);
            Check(window.Warned && window.Shows == K2C1Shipped && window.Previews!.Current == null, "an answer that cannot be read is taken over");
        }
    }

    private static void K2C2PublishedIsNotAllInUse()
    {
        // The file has the change and one entry of it is not in force: the window says which.
        const string left = "[{\"place\":\"keymap[0]\",\"code\":\"commit-row\",\"message\":\"this row commits a move\"}]";
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); host.Dropped = left; window.Apply();
        Equal(window.Said[^1], ("Applied the layout studio; not in use: keymap[0]: this row commits a move", true), "a part that is not in use is a success"); Equal(window.Shows, K2C1InStudio); Check(window.Logged("Not in use: keymap[0]: this row commits a move"), "the Console does not name it");
        // It was so before the next change, which has every part in use.
        window.Script(K2C1Dense); window.Apply(); Equal(window.Said[^1], ("Applied the layout studio", false), "a part of an earlier change is told as this one's");
        // The host's own word for it, by the entries that have no effect. It can be tried again.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); host.NoEffect.Add(("keymap.global.F8", "the session keeps this key")); window.Apply();
        Equal(window.Said[^1], ("Partly in use; not in use: keymap.global.F8: the session keeps this key", true)); Equal(window.State, OverlaySession.Partly);
        window.Press(OverlaySession.RetryRow); Equal(host.Request, "{\"retry\":true}", "a change that is in use in part cannot be tried again: " + window.Notice); Check(window.Previews!.Current != null, "its preview: " + window.Notice);
        // A file that is in use and may not survive a power cut: taken over, with the host's line.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); host.CommitFails = ("not-synced", true, "yes"); window.Apply(); Check(window.Shows == K2C1InStudio && window.Warned && window.State == OverlaySession.Unconfirmed, "a change that is in use all the same: " + window.State);
    }

    // ----- the layout that a change shows -----

    private static void K2C2LayoutIsConfirmedOnceItIsShown()
    {
        string Confirms(string layout, int token) => "shown {\"layout\":\"" + layout + "\",\"token\":\"token-" + token + "\"}";
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Frame(); Equal(window.Called("shown"), 0, "a layout that no change shows is confirmed");
        window.Script(K2C1Studio); window.Apply(); Equal((window.Layout, window.State), ("reference", OverlaySession.Unconfirmed), "a layout that the frame has not shown yet"); Equal(window.Called("shown"), 0, "the layout is confirmed before the frame shows it");
        window.Built = false; window.Frame(); Equal(window.Called("shown"), 0, "a picture of the old layout confirms the new one");
        window.Built = true; window.Frame(); Equal(host.Calls[^1], Confirms("reference", 1), "the frame shows the layout"); Equal((host.Owed, window.State), (null, OverlaySession.InUse)); window.Frame(); Equal(window.Called("shown"), 1, "a layout is confirmed twice");
        // The way back shows a layout too.
        window.Press(K2C1Undo); Equal(window.State, OverlaySession.Unconfirmed); window.Frame(); Equal(host.Calls[^1], Confirms("solve", 2)); Equal(window.Called("shown"), 2);
        // A frame that stands in another layout by now has not shown it, until it does.
        window.Press(K2C1Redo); window.Pick("solve"); window.Frame(); Equal(window.Called("shown"), 2, "another layout is confirmed"); window.Pick("reference"); window.Frame(); Equal(host.Calls[^1], Confirms("reference", 3));
        // One that stayed unconfirmed comes again at the next start, once with the lay and once with the state, and is shown.
        window.Press(K2C1Undo); host.Reopened(); host.Calls.Clear(); window = new K2C1Window(host);
        Equal((window.Layout, window.State), ("solve", OverlaySession.Unconfirmed)); Equal(window.Said.Count, 0, "a layout that the window shows already is said"); Equal(window.Steps.Length, 1, "it is a step of the layout history");
        window.Frame(); Sequence(host.Calls, new[] { "open", "lay", "state", Confirms("solve", 5) }, "the start with a layout to confirm: " + string.Join("; ", host.Calls)); Equal(window.State, OverlaySession.InUse);
        // The host cannot write it down: said once, not with every picture, and tried again after the next answer of the state.
        window.Press(K2C1Redo); host.Refuses["shown"] = "storage full"; window.Frame(); window.Frame(); Equal(window.Called("shown"), 2, "each picture asks again"); Equal(window.Said[^1], ("cannot confirm this layout: storage full", true)); Equal(window.State, OverlaySession.Unconfirmed);
        host.Refuses.Clear(); window.Script(K2C1Dense); window.Frame(); Equal(window.State, OverlaySession.InUse, "a layout stays unconfirmed: " + host.Owed);
        // A layout that is gone is named, and the rest is in use.
        host = new K2C1Host(K2C1Studio) { Owed = "gone" }.Reopened(); window = new K2C1Window(host); Equal(window.Said[0], ("Not in use: layout: there is no layout gone", true)); window.Frame(); Equal(window.Called("shown"), 0);
    }

    private static void K2C2ConfirmationIsAChangeOfTheState()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); Equal(window.Told, (OverlaySession.Unconfirmed, 4)); window.Frame(); Equal(window.Told, (OverlaySession.InUse, 4), "the number still says that the layout is not confirmed");
        // The confirmation's answer has a step of the host's own key: what it put in force is told with it.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.BeforeShown = () => host.Step(-1); window.Frame(); Equal(window.Told, (window.State, 0), "what a confirmation takes over is not told");
        // One that the host refuses, and a state that cannot be had: what the window says is what it tells.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Told = default; host.Refuses["shown"] = "storage full"; window.Frame(); Equal(window.Told, (OverlaySession.Unconfirmed, 4), "a refused confirmation");
        host.Refuses.Clear(); window.Overlay.SessionChanged(); window.Frame(); Equal(window.Told, (OverlaySession.InUse, 4)); host.Refuses["state"] = "the journal is busy"; window.Overlay.SessionChanged(); Equal((window.Told, window.State), ((OverlaySession.Unknown, 4), OverlaySession.Unknown), "a state that cannot be had");
        host.Refuses.Clear(); window.Overlay.SessionChanged(); Equal(window.Told, (OverlaySession.InUse, 4));
    }

    private static void K2C2FaultsAreSaidAndNothingIsTakenSilently()
    {
        const string full = "the step is in this session's history: the disk is full", waits = "The undo of studio is not in use yet: " + full + "; run Apply waiting change or Redo layout change";
        // The host's own key steps back just before the window's call, and the file cannot follow: the call's refusal says it.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Frame(); window.Said.Clear();
        host.BeforePreview = () => { host.WriteFails = "the disk is full"; host.Step(-1); }; Equal(window.Script(K2C1Dense), full, "the fault of a preview");
        Equal(window.Said[^1], (full, true), "the fault of a preview is not said"); Check(window.Shows == K2C1InStudio && window.Previews!.Current == null && window.Overlay.Waiting is { Step: "undo" }, "what waits is not known: " + window.Shows);
        // The same before a layout is confirmed: its answer tells of the fault and of what waits.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply();
        host.BeforeShown = () => { host.WriteFails = "the disk is full"; host.Step(-1); }; window.Frame();
        Equal(window.Said[^1], (waits, true), "the fault of a confirmation is not said"); Equal(window.Shows, K2C1InStudio);
        // Where the file follows, that answer has what is in force now: it is taken over, and said.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.BeforeShown = () => host.Step(-1); window.Frame();
        Equal(window.Shows, K2C1Shipped, "what a confirmation tells is not taken over"); Equal(window.Said[^1], (OverlaySession.TakenLine, false), "it is taken over silently");
        // Another program's file is taken over before the next change is shown, and said: the change is over what is seen.
        host = new K2C1Host(); window = new K2C1Window(host); host.Foreign(K2C1Dense); window.Script(K2C1Studio);
        Equal(window.Said[0], (OverlaySession.TakenLine, false), "another program's file is taken over silently"); Equal(window.Shows, "solve | - | graphite | comfortable"); Check(!window.Lines.Any(line => line.StartsWith("Density")), "the change is told over a file that is gone"); Check(!window.Previews!.Stale, "the change is stale at once");
        // A step that the file has gone past: the host says why, and nothing moves.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.Foreign(K2C1Dense); window.Overlay.SessionChanged(); string shows = window.Shows; window.Press(K2C1Undo);
        Equal(window.Said[^1], ("your customisations changed since this step", true)); Equal((window.Shows, window.State), (shows, OverlaySession.Other));
    }

    private static void K2C2WordsOfTheRealHost()
    {
        // The words of renderer/bridge/host/src/overlay.rs where a window meets them seldom, and what it makes of each.
        static string Says(K2C1Host host, params string[] fields) { ((IOverlayHost)host).State(); JsonNode json = JsonNode.Parse(host.Answer())!; return string.Join(" | ", fields.Select(field => (string?)json[field] ?? "-")); }
        // No file until one is written, and one that was set aside is that until then.
        var host = new K2C1Host(); var window = new K2C1Window(host); Equal(Says(host, "file", "recorded"), "none | -"); Equal((window.State, window.Said.Count, window.Overlay.Own().Count), (null, 0, 0), "a start without a file");
        window.Tune(a => a.SetDisplayScale(1.25)); Equal(window.Overlay.NotKept.Single().CanKeep, true); window.Keep(); Equal((Says(host, "file", "recorded"), window.Notice, window.Overlay.NotKept.Count), ("used | -", "Kept: Display scale", 0), "the first file");
        host = new K2C1Host { Line = "a line" }; window = new K2C1Window(host); Equal(Says(host, "file", "line"), "set-aside | -"); window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((Says(host, "file"), window.Overlay.NotKept.Count), ("used", 0), "a file after the one that was set aside");
        // Safe mode reads no file, so it cannot say how the session's change stands. The window has said what it is, and says no more.
        host = new K2C1Host(K2C1Studio) { Safe = true }; window = new K2C1Window(host); Equal(Says(host, "file", "recorded", "reason"), "safe-mode | unknown | safe mode does not read your customisations"); window.Overlay.SessionChanged(); Equal((window.Said.Count, window.Notice, window.State, window.Shows), (0, "", null, K2C1Shipped)); Check(window.Logged(OverlaySession.SafeModeLine), "safe mode is not logged");
        // A key steps back just before the commit, which has to settle that step first, and cannot: the change of the press is not made, and its fields say how the step stands.
        const string changed = "your customisations changed since this step", denied = "overlay.json: access is denied", full = "the step is in this session's history: the disk is full";
        foreach (var (breaks, code, recorded, message, state) in new (Action<K2C1Host>, string, string, string, string)[]
        {
            (h => h.Foreign(new K2C1Custom('o') { Keys = new() { ["F8"] = "help.open" } }), "stale", "other", changed, OverlaySession.Other),
            (h => h.Unreadable = denied, "not-written", "unknown", denied, OverlaySession.Unknown), (h => h.WriteFails = "the disk is full", "not-written", "pending", full, OverlaySession.NotYet),
        })
            foreach (bool keeps in new[] { false, true })
            {
                string of = code + ", recorded " + recorded + (keeps ? ", keep" : ", apply"), answer = "";
                host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Frame(); window.Tune(a => a.SetDisplayScale(1.25));
                if (!keeps) window.Script(K2C1Dense);
                host.BeforeCommit = () => { breaks(host); host.Step(-1); }; host.AfterCommit = () => answer = host.Answer(); int commits = window.Called("commit"); window.Said.Clear();
                if (keeps) window.Keep(); else window.Apply();
                JsonNode told = JsonNode.Parse(answer)!; Equal(((string?)told["code"], (string?)told["recorded"], (bool?)told["published"], (string?)told["message"]), (code, recorded, false, message), of);
                Check(window.Said.Any(said => said.Text.Contains(message) && said.Warns) && window.Warned && !window.Said.Any(said => said.Text.StartsWith("Kept") || LayoutPreviews.IsApplied(said.Text)), of + ": what is said: " + string.Join("; ", window.Said));
                host.Read(); Equal((window.Called("commit") - commits, window.State, window.Previews!.Current == null, window.Look.DisplayScale), (1, state, true, 1.25), of);
                Check(window.Overlay.NotKept.Any(change => change.Place == "theme.scale"), of + ": the solver's own change is not in the list: " + string.Join("; ", window.Own));
                // What was in the way is gone: the solver's press works.
                (host.Unreadable, host.WriteFails) = (null, null); window.Overlay.SessionChanged(); if (window.Overlay.Waiting != null) { window.Press(OverlaySession.RetryRow); window.Apply(); }
                window.Keep(); Equal((window.Overlay.NotKept.Count, window.Look.DisplayScale, host.File.Look["scale"]), (0, 1.25, "1.25"), of + ": kept later: " + window.Notice);
            }
    }

    private static void K2C2OnePreviewAtATime()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); LayoutPreviews previews = window.Previews!;
        void Local() => previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5));
        window.Script(K2C1Studio); window.Script(K2C1Dense); Equal(previews.Overlay, 2ul); window.Apply(); Equal(window.LastCommit, "commit 2", "a replaced preview is committed");
        // Dismissed, or in the place of another program's layout: the host's preview is out of reach.
        window.Script(K2C1Studio); previews.Dismiss(); Check(!window.Overlay.Handles(LayoutPreviews.ApplyRow, "preview:customise.studio"), "a dismissed preview can be applied");
        window.Script(K2C1Studio); Local(); Check(!window.Apply() && !window.Overlay.Handles(LayoutPreviews.ApplyRow, "preview:customise.studio") && window.Called("commit") == 1, "a layout of the frame's own is applied as a customisation");
        // A preview of the host that this window cannot show ends the one before it.
        window.Script(K2C1Studio); window.Script(new K2C1Custom('c') { Look = new() { ["override.graphite.text.primary"] = "0.3 0 0" } }); Equal(previews.Current, null, "the host holds another preview than the window shows");
        // It ends with its session; a layout of the frame's own does not.
        window.Script(K2C1Studio); window.Overlay.SessionChanged(); Equal(previews.Current, null, "a preview outlives its session"); Local(); window.Overlay.SessionChanged(); Check(previews.Current != null, "a layout of the frame's own ends with the session");
        // A frame without previews is asked nothing.
        host = new K2C1Host(); window = new K2C1Window(host, previews: false); Equal(window.Script(K2C1Dense), RowWords.NotBuilt); Equal(window.Called("preview"), 0, "a change is prepared that no control can show");
    }

    // ----- the way back and forth -----

    private static void K2C2UndoRedoAndRollReachTheSession()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); string learn = window.Layouts.Stored["reference"];
        window.Script(K2C1Studio); window.Apply(); Check(window.Press(K2C1Undo) && window.Notice == "", "the line of an applied change stays after its undo: " + window.Notice); window.Press(K2C1Redo);
        window.RunPair(.7); window.RunPair(.4); host.Calls.Clear();
        // The window's own steps stay its own, and the change is the session's step.
        Check(!window.Press(K2C1Undo) && !window.Press(K2C1Undo) && window.Cursor == 1 && window.Model.PairRatio == .6 && host.Calls.Count == 0, "the window's own steps are the session's");
        Check(window.Press(K2C1Undo) && window.Called(K2C1Undo) == 1, "the undo of a customisation does not reach the session");
        Check(window.Shows == K2C1Shipped && K2C1Same(window.Layouts.Stored["reference"], learn) && host.File.Digest == '0', "the undo of a customisation leaves some of it: " + window.Shows);
        Equal((window.Cursor, window.Steps.Length), (0, 4), "the window's layout history is not where the session's is");
        Check(window.Press(K2C1Redo) && window.Called(K2C1Redo) == 1 && window.Shows == K2C1InStudio && window.Cursor == 1, "the redo of a customisation: " + window.Shows);
        Check(!window.Press(K2C1Redo) && window.Model.PairRatio == .7, "the window's own step after it");
        // A roll goes through both kinds.
        Check(window.Press(K2C1Roll, "0") && window.Shows == K2C1Shipped && window.Cursor == 0 && window.Called(K2C1Undo) == 2, "a roll back over a customisation: " + window.Shows);
        Check(window.Press(K2C1Roll, "3") && window.Shows == K2C1InStudio && window.Cursor == 3 && window.Model.PairRatio == .4 && window.Called(K2C1Redo) == 2, "a roll forth over a customisation: " + window.Shows);
        Check(!window.Press(K2C1Roll, "1") && window.Cursor == 1, "a roll over the window's own steps is the session's");
        // Nobody's press sends nothing, and a step by the host's own key is followed by its receipt.
        window.Press(K2C1Undo, solver: false); Check(window.Notice == SessionGate.SolverOnly && host.At == 1 && window.Cursor == 1, "a step of the session with nobody's press");
        host.Step(-1); host.Read(); Check(window.Shows == K2C1Shipped && window.Cursor == 0, "a step by the host's own key is not followed: " + window.Shows);
        // What the solver does next takes the place of the undone change.
        window.RunPair(.3); Check(window.Press(K2C1Redo) && window.Shows == K2C1InStudio, "the session's redo after a step of the window's own");
    }

    private static void K2C2UndoAfterARestart()
    {
        // The change is of an earlier window: this one's layout history knows nothing of it.
        var host = new K2C1Host(K2C1Studio); var window = new K2C1Window(host);
        string? before = window.Overlay.Digest; Equal(before, window.Overlay.InForce!.Digest, "the run names other customisations than those in force");
        Check(window.Press(K2C1Undo) && window.Shows == K2C1Shipped && host.File.Digest == '0', "a customisation cannot be undone after a restart: " + window.Shows);
        Check(window.Overlay.Digest is { } now && now != before && now == window.Overlay.InForce!.Digest, "the run names the customisations before the undo");
        Check(window.Press(K2C1Undo) && window.Notice == "No layout change to undo" && window.Shows == K2C1Shipped, "an undo past the session's first change: " + window.Notice);
        Check(window.Press(K2C1Redo) && window.Shows == K2C1InStudio, "the redo after a restart: " + window.Shows);
        Sequence(window.Steps, new[] { "Opened", "Undo layout change", "Redo layout change" }, string.Join("; ", window.Steps));
        // The next window has what the last one left in force.
        window.Press(K2C1Undo); Equal(new K2C1Window(host.Reopened()).Shows, K2C1Shipped, "an undone customisation comes back at the next start");
    }

    private static void K2C2ChangeThatOnlyShowsALayout()
    {
        // The file stays as it is, so the digest in force does too.
        var host = new K2C1Host(); var window = new K2C1Window(host);
        window.Script(new K2C1Custom('0') { Shown = "reference" }); Sequence(window.Lines, new[] { "Layout: Solve → Learn" });
        window.Apply(); Equal(window.Layout, "reference"); window.RunPair(.7);
        Check(!window.Press(K2C1Undo) && window.Press(K2C1Undo) && window.Layout == "solve" && window.Called(K2C1Undo) == 1 && host.At == 0, "the undo of a change that only shows a layout does not reach the session");
        Check(window.Press(K2C1Redo) && window.Layout == "reference" && host.At == 1, "its redo");
    }

    // ----- a change that waits -----

    private static void K2C2WaitingChangeIsTriedAgainOnlyByTheSolver()
    {
        const string retry = OverlaySession.RetryRow, waits = "studio is not in use yet: the step is in this session's history: the disk is full; run Apply waiting change or Undo layout change";
        var host = new K2C1Host(); var window = new K2C1Window(host);
        Check(window.Press(retry) && window.Notice == OverlaySession.NoneWaits, "the retry row with nothing to try again: " + window.Notice);
        host.WriteFails = "the disk is full"; window.Script(K2C1Studio); window.Apply();
        Equal(window.Said[^1], (waits, true), "a change that waits is not named"); Check(window.Shows == K2C1Shipped && window.Steps.Length == 1, "a change that waits is in force here");
        Check(window.Feed.Console.Console.Any(line => line.Contains("Theme: Graphite → Paper")), "the Console does not say what waits");
        // Nothing tries again by itself, not with another session either. Another change can be shown meanwhile.
        host.WriteFails = null; host.Calls.Clear(); window.Overlay.SessionChanged(); Sequence(host.Calls, new[] { "state" }, "the window tries again by itself: " + string.Join(" ", host.Calls));
        Equal(window.Notice, "studio is not in use yet: " + K2C1Host.Starts + "; run Apply waiting change or Undo layout change"); window.Script(K2C1Dense); Check(window.Previews!.Current != null, "no other change over one that waits: " + window.Notice); window.Previews.Dismiss();
        // Tried again by the solver, it is a preview as any other: nothing moves before Apply.
        host.WriteFails = "the disk is full"; window.Press(retry); LayoutPreview held = window.Previews!.Current!;
        Equal(host.Request, "{\"retry\":true}"); Equal((held.Id, held.Name, held.Source), (OverlaySession.RetryLabel, "studio", "session")); Check(window.Lines.Contains("Theme: Graphite → Paper") && window.Called("commit") == 0, "a retry says not what it changes, or is applied by itself");
        window.Apply(solver: false); Check(window.Notice == SessionGate.SolverOnly && window.Called("commit") == 0, "a waiting change is applied with nobody's press");
        window.Apply(); Equal(window.Notice, waits, "it waits on, and is not named again");
        host.WriteFails = null; window.Press(retry); window.Apply();
        Check(window.Shows == K2C1InStudio && window.Overlay.Waiting == null && window.Notice == "Applied the layout studio", "a waiting change is not applied: " + window.Notice); Sequence(window.Steps, new[] { "Opened", "Layout preview: studio" });
        Check(window.Press(retry) && window.Notice == OverlaySession.NoneWaits, "nothing waits any more: " + window.Notice);
        // Taken back instead, it leaves the window where it is: it never was in force here.
        host = new K2C1Host { WriteFails = "the disk is full" }; window = new K2C1Window(host); window.Arrange(.7); window.Script(K2C1Studio); window.Apply(); host.WriteFails = null;
        Check(window.Press(K2C1Undo) && host.At == 0 && window.Overlay.Waiting == null, "a waiting change cannot be undone"); Check(window.Cursor == 0 && window.Steps.Length == 1 && window.Model.PairRatio == .7, "the undo of a waiting change steps the window's own history: " + window.Cursor);
    }

    private static void K2C2WaitingUndo()
    {
        const string waits = "The undo of studio is not in use yet: the step is in this session's history: the disk is full; run Apply waiting change or Redo layout change";
        foreach (bool again in new[] { true, false })
        {
            var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply();
            host.WriteFails = "the disk is full"; window.Press(K2C1Undo);
            Check(window.Notice == waits && window.Shows == K2C1InStudio && window.Cursor == 1 && host.At == 0, "an undo that waits: " + window.Notice); host.WriteFails = null;
            // Tried again it is that step back, no new one; and the redo takes it back, with nothing to move here.
            if (again) { window.Press(OverlaySession.RetryRow); window.Apply(); } else window.Press(K2C1Redo);
            Equal((window.Shows, window.Cursor, window.Steps.Length), again ? (K2C1Shipped, 0, 2) : (K2C1InStudio, 1, 2), "an undo that waited"); Equal(window.Overlay.Waiting, null);
        }
        // One that cannot be put in force now says why, and the host's refusal to prepare it is said too.
        const string gone = "there is no command tool.mine.see";
        var stuck = new K2C1Host { WriteFails = "the disk is full" }; var at = new K2C1Window(stuck); at.Script(K2C1Studio); at.Apply(); stuck.Fits = gone; at.Overlay.SessionChanged();
        Equal(at.Notice, "studio is not in use yet: " + gone + "; run Apply waiting change or Undo layout change"); at.Press(OverlaySession.RetryRow); Equal(at.Said[^1], (gone, true)); Check(at.Previews!.Current == null && at.Overlay.Waiting != null, "a change that does not fit is held");
    }

    private static void K2C2UnknownFateOffersNoRetry()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio);
        host.CommitFails = ("unknown", false, "unknown"); host.Steps.Add(K2C1Studio); host.FateUnknown = "it is not known whether the last change was recorded; open the session again"; window.Apply();
        Equal(window.Said[^1], (OverlaySession.UnknownLine + ": " + host.FateUnknown, true), "the state's reason is not said"); Equal(window.State, OverlaySession.Unknown); Equal(window.Overlay.Waiting, null);
        Check(window.Press(OverlaySession.RetryRow) && window.Notice == OverlaySession.NoneWaits && window.Called("preview") == 1, "a change of an unknown fate is offered again: " + window.Notice);
    }

    // ----- what the window takes over -----

    private static void K2C2LayoutsTakenOver()
    {
        WorkspaceSet shipped = K2C1Product().Layouts; var model = new FrameModel(); model.AddDockPanel(DockSide.Left, "library"); model.AddDockPanel(DockSide.Right, "history"); model.Apply(shipped.Stored["solve"]);
        // Solve has another name and the same arrangement, written otherwise; Learn is another one, Mine is new, and the rest are gone.
        string spaced = JsonNode.Parse(shipped.Stored["solve"])!.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
        WorkspaceSet next = K2C1Layouts(new JsonArray(K2C1Layout("solve", "Puzzle", spaced), K2C1Layout("reference", "Learn", K2C1Stacked), K2C1Layout("mine", "Mine", K2C1Stacked)));
        (IReadOnlyList<string> Changed, string Show) Taking(string inUse, string? show) => LayoutPreviews.Taking(model, shipped, next, inUse, show);
        Sequence(Taking("solve", null).Changed, new[] { "script", "analyse", "reference", "finish-", "gallery", "mine" }, "the layouts whose own arrangement is another: " + string.Join(" ", Taking("solve", null).Changed));
        Equal(Taking("solve", null).Show, "solve"); Equal(Taking("solve", "reference").Show, "reference", "the layout that a change shows"); Equal(Taking("solve", "gone").Show, "solve", "a layout that is not there is shown");
        Equal(Taking("gallery", null).Show, "solve", "the layout in use is gone"); Equal(Taking("user:Blocks", null).Show, "user:Blocks", "a layout that the solver saved in this window is left");
        Equal(model.Store(), JsonNode.Parse(shipped.Stored["solve"])!.ToJsonString(), "the frame moves while the layouts are compared");
    }

    // ----- the solver's own changes: one list, keep, put back -----

    private static void K2C2OwnChangesAreOneList()
    {
        var window = new K2C1Window(new K2C1Host()); Sequence(window.Own, Array.Empty<string>(), "a window as the program ships it has own changes: " + string.Join("; ", window.Own));
        window.Press(OwnChanges.OpenRow); Equal((window.Notice, window.Lists), (OwnChanges.NoChange, 0));
        // By hand, in this window: a layout, a key set, the density, a knob, and what the file has no place for.
        window.Arrange(.7); window.Tune(a => a.SetDensity("comfortable")); window.Tune(a => a.SetKnob("blackLevel", a.Family.Knobs["blackLevel"].Default)); window.UseKeySet("own-keys"); window.Tracker.Record(); window.Tune(a => a.HighContrast = true);
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped | Not kept", "keys.own-keys | own-keys | default | Not kept", "theme.density | Comfortable | Compact | Not kept", "theme.contrast | on | off | Not kept: settings.json is not read" }, "the list by hand: " + string.Join("; ", window.Own));
        Equal(OwnChanges.Tip(window.Overlay.Own(), window.State), "4 own changes, 3 not kept"); window.Press(OwnChanges.OpenRow); Equal(window.Lists, 1, "the list does not open");
        // Focus mode is no change of a layout; a change taken back by hand is none.
        window.Model.SetFocusMode(true); Check(window.Own.Contains("layouts.solve | panes rearranged | as shipped | Not kept"), "focus mode"); window.Model.SetFocusMode(false); window.Arrange(.5); window.Tune(a => { a.SetDensity("compact"); a.HighContrast = false; });
        window.ResetLayout("solve"); window.UseKeySet("default"); Sequence(window.Own, Array.Empty<string>(), "changes that are gone: " + string.Join("; ", window.Own));

        // From the file: a layout of its own and one of the program's, keys, one of them let go, one of a tool; a tool that this
        // build does not have, and a key that the host keeps, by their numbers in the file.
        var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F8"] = "display.frame.toggle", ["F9"] = "tool.mine.see", ["Q"] = "" , ["Enter"] = "layout.undo" }, Tools = new[] { "residuals" }, Layouts = new() { ["reference"] = ("Learn", K2C1Stacked), ["mine"] = ("Mine", K2C1Stacked) } })
            { Dropped = "[{\"place\":\"keymap[3]\",\"code\":\"kept-key\",\"message\":\"Enter stays with twist.commit\"},{\"place\":\"tools[0]\",\"code\":\"not-built\",\"message\":\"tool replacements are not in this build\"}]" };
        host.File.Keys.Remove("Enter"); window = new K2C1Window(host); host.File.Keys["Enter"] = "layout.undo"; window.Overlay.SessionChanged();
        string[] own = window.Own; Sequence(own.Where(line => line.Contains("Not kept")), Array.Empty<string>(), "what the file has is not kept: " + string.Join("; ", own));
        foreach (string line in new[] { "layouts.mine | new | none", "layouts.reference | views stacked | as shipped", "keymap.global.F9 | tool.mine.see | unbound", "theme.density | Comfortable | Compact", "tools.residuals | mine | built-in | Not in use: tool replacements are not in this build" })
            Check(own.Contains(line), "the list has not " + line + ": " + string.Join("; ", own));
        Check(own.Any(line => line.StartsWith("keymap.global.Enter | ") && line.EndsWith(" | Not in use: Enter stays with twist.commit")), "a key that the host keeps: " + string.Join("; ", own));
        Equal(own[^1].Split(' ')[0], "tools.residuals", "the list's order");
    }

    private static void K2C2NotKeptIsWhole()
    {
        // One of each: a layout of the program's, one that was saved under a name, a value of the look, and four of the program's own settings, whose file this window has not read.
        const string rearranged = "layouts.solve | panes rearranged | as shipped | Not kept", saved = "layouts.my-blocks | new | none | Not kept";
        var host = new K2C1Host(); var window = new K2C1Window(host); string shipped = window.Tabs; double ratio = window.Model.PairRatio;
        window.Arrange(.7); window.SaveAs("My Blocks"); window.Tune(a => a.SetDensity("comfortable")); window.Tune(a => { a.HighContrast = true; a.ReducedMotion = true; a.Rewards = !a.Rewards; a.PieceButtons = false; });
        string[] Lines(IEnumerable<OwnChange> own) => own.Select(change => change.Place + (change.CanKeep ? "" : " | " + change.Note)).ToArray();
        string[] without = { "theme.buttons | Not kept: settings.json is not read", "theme.contrast | Not kept: settings.json is not read", "theme.motion | Not kept: settings.json is not read", "theme.rewards | Not kept: settings.json is not read" };
        Sequence(Lines(window.Overlay.NotKept), new[] { "layouts.my-blocks", "layouts.solve", "theme.density" }.Concat(without), "what closing lets go: " + string.Join("; ", window.Own));
        Check(window.Own.Contains(rearranged) && window.Own.Contains(saved), "the two layouts: " + string.Join("; ", window.Own));
        // Kept, it is a layout of the file: one tab, nothing moves, no step, and what cannot be kept is still said.
        (string arranged, int steps) = (window.Model.Store(), window.Steps.Length); window.Keep(); Equal(window.Said[^1], ("Kept: 3 changes", false));
        Sequence(Lines(window.Overlay.NotKept), without, "after keep: " + string.Join("; ", window.Own)); Check(window.Overlay.NotKept.All(change => !change.CanKeep), "one of them can be kept");
        Sequence(host.File.Layouts.Select(own => own.Key + " " + own.Value.Name).OrderBy(id => id, StringComparer.Ordinal), new[] { "my-blocks My Blocks", "solve " + window.Layouts.Names["solve"] }, "the file's layouts");
        Equal((window.Layout, window.Tabs, window.Model.Store(), window.Steps.Length), ("my-blocks", shipped + ", My Blocks", arranged, steps), "the layout after keep"); window.Tracker.Record(); Equal(window.Steps.Length, steps, "keep is a step");
        // "Save as" is no step either: an undo says so, and the layout stays, in the file too.
        string kept = host.File.Text; Equal((window.Tracker.Execute(K2C1Undo, null), window.Layout, host.File.Text), ("No layout change to undo", "my-blocks", kept), "the undo of what the hand did");
        // Rearranged by a script and kept again: the undo gives back the arrangement that was kept before.
        window.RunPair(.3); Sequence(window.Own.Where(own => own.EndsWith("Not kept")), new[] { saved }, "rearranged: " + string.Join("; ", window.Own)); window.Keep(); Check(host.File.Text != kept, "it is not kept again"); window.Press(K2C1Undo); Equal((window.Model.PairRatio, host.File.Text), (.7, kept), "the undo of the second keep"); window.Press(K2C1Redo); window.Press(K2C1Undo);
        // Put back: the layout is gone, in the file too, and one undo brings back both.
        window.Back("layouts.my-blocks"); Equal((window.Layout, window.Tabs, host.File.Layouts.Count), ("solve", shipped, 1), "put back: " + window.Notice); Check(window.Own.All(own => !own.StartsWith("layouts.my")), "the list after it: " + string.Join("; ", window.Own));
        window.Press(K2C1Undo); Equal((window.Layout, window.Tabs, host.File.Text), ("my-blocks", shipped + ", My Blocks", kept), "the undo of put back"); window.Press(K2C1Redo); Equal((window.Tabs, host.File.Layouts.Count), (shipped, 1), "its redo");
        Equal(new K2C1Window(host.Reopened()).Tabs, shipped); window.Press(K2C1Undo); Equal(new K2C1Window(host.Reopened()).Tabs, shipped + ", My Blocks", "the next start");

        // Never kept: put back and its undo write nothing. Names that make the same id, or one that is there, stay apart.
        host = new K2C1Host(new K2C1Custom('m') { Layouts = new() { ["mine"] = ("Mine", K2C1Stacked) } }); window = new K2C1Window(host); shipped = window.Tabs;
        window.Arrange(.7); window.SaveAs("A b"); window.SaveAs("a-B"); window.Arrange(.35); window.SaveAs("\u7a4d\u6728"); window.SaveAs("Mine-"); window.Pick("solve"); window.Tracker.Record(); string[] own = window.Own;
        Sequence(Lines(window.Overlay.NotKept), new[] { "layouts.a-b", "layouts.a-b-2", "layouts.layout", "layouts.mine-2", "layouts.solve" }, "the ids: " + string.Join("; ", own));
        window.Pick("user:a-B"); window.Tracker.Record(); window.Back("layouts.a-b-2"); Equal((window.Layout, window.Tabs), ("solve", shipped + ", A b*, \u7a4d\u6728*, Mine-*"), "a saved layout that is put back"); window.Press(K2C1Undo); Equal((window.Layout, window.Tabs, window.Model.PairRatio), ("user:a-B", shipped + ", A b*, a-B*, \u7a4d\u6728*, Mine-*", .35), "its undo"); Sequence(window.Own, own, "the list after it: " + string.Join("; ", window.Own)); Equal(window.Called("commit"), 0);
        // One of them alone; the undo of the arrangement that was kept leaves the saved layout, not kept as it was before.
        window.Keep("layouts.a-b-2"); Equal((window.Layout, window.Tabs), ("a-b-2", shipped + ", a-B, A b*, \u7a4d\u6728*, Mine-*")); Check(host.File.Layouts.ContainsKey("mine"), "keep loses a layout of the file");
        // Another program takes it out of the file: the solver's layout is still here, and it is not kept.
        host.Foreign(new K2C1Custom('n')); window.Overlay.SessionChanged(); Check(window.Overlay.NotKept.Any(change => change.Place == "layouts.a-b-2") && window.Tabs.Contains("a-B*"), "a layout is lost without a word: " + window.Tabs);
    }

    private static void K2C2ByHandIsWrittenOnlyOnKeep()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); host.Calls.Clear();
        window.Tune(a => a.SetDensity("comfortable")); window.Arrange(.7);
        // It works at once, and no call of the host goes with it; the end of the program is none.
        Equal(window.Look.Density, "comfortable"); Check(host.Calls.Count == 0 && window.Overlay.NotKept.Count == 2, "a change by hand reaches the host: " + string.Join("; ", host.Calls));
        window.Overlay.Detach(); Equal(host.Calls.Count, 0, "the end of the program writes"); Equal(new K2C1Window(host.Reopened()).Shows, K2C1Shipped, "a change that was not kept is back");

        window = new K2C1Window(host.Reopened()); window.Tune(a => a.SetDensity("comfortable")); window.Arrange(.7); host.Calls.Clear();
        window.Press(OwnChanges.KeepRow, "theme.density", solver: false); Equal(window.Notice, SessionGate.SolverOnly); Equal(window.Called("commit"), 0, "a script keeps a change");
        window.Keep("theme.density"); Equal(window.Said[^1], ("Kept: Density", false)); Sequence(host.Calls, new[] { "state", "preview", "commit 1", "state" }, "keep: " + string.Join("; ", host.Calls));
        Check(K2C1Same(host.Request, new K2C1Custom('x') { Look = new() { ["density"] = "comfortable" } }.Text), "keep writes another file: " + host.Request);
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped | Not kept", "theme.density | Comfortable | Compact" }, "after keep: " + string.Join("; ", window.Own)); Equal(window.Steps.Length, 1, "a change by hand, or its keep, is a step"); Equal(window.Model.PairRatio, .7, "keep moves a pane");
        window.Press(OwnChanges.KeepRow, "theme.density"); Equal(window.Notice, OwnChanges.NothingToKeep); window.Press(OwnChanges.KeepRow, "theme.scale"); Equal(window.Notice, "nothing is changed at theme.scale");
        // All that is left, the key set too. The next start has it.
        window.UseKeySet("own-keys"); window.Tracker.Record(); window.Arrange(.65); window.Keep(); Equal(window.Said[^1], ("Kept: 2 changes", false)); Equal(window.Overlay.NotKept.Count, 0);
        Sequence(host.File.Keys.Select(key => key.Key + " " + key.Value), new[] { "global-view|F7 display.frame.toggle", "Ctrl+F9 theme.select|next|Next theme", "F9 help.open", "Shift+Slash " }, "the key set's keys: " + host.File.Text);
        window = new K2C1Window(host.Reopened()); Equal((window.Look.Density, window.Model.PairRatio, window.KeySet), ("comfortable", .65, "default"));
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped", "keys.own-keys | own-keys | default", "theme.density | Comfortable | Compact" }, "the next start: " + string.Join("; ", window.Own));
        // What the file has beside it stays as it is: a tool of the solver's, a layout of theirs.
        host = new K2C1Host(new K2C1Custom('t') { Tools = new[] { "residuals" }, Layouts = new() { ["mine"] = ("Mine", K2C1Stacked) } }); window = new K2C1Window(host); window.Tune(a => a.SetKnob("blackLevel", a.Family.Knobs["blackLevel"].Max)); window.Keep();
        Check(host.File.Tools.Length == 1 && host.File.Layouts.ContainsKey("mine") && host.File.Look.Count == 1, "keep loses an entry of the file: " + host.File.Text);
    }

    private static void K2C2UndoTakesBackWhatWasWritten()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); string before = host.File.Text;
        window.RunLook(a => a.SetDensity("comfortable")); window.Keep(); string kept = host.File.Text; Check(kept != before, "nothing is written");
        window.Press(K2C1Undo); Equal(window.Look.Density, "compact"); Equal(host.File.Text, before, "the undo leaves what was written"); Equal(window.Own.Length, 0);
        window.Press(K2C1Redo); Equal((window.Look.Density, host.File.Text), ("comfortable", kept)); Equal(window.Own[0], "theme.density | Comfortable | Compact");
        // Two changes that were kept at once: each undo takes back its own.
        window.RunPair(.7); window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); Equal(host.File.Look.Count, 2);
        window.Press(K2C1Undo); Equal((window.Look.DisplayScale, host.File.Look.Count, host.File.Layouts.Count), (1.0, 1, 1), "the undo of one change"); Equal(window.Overlay.NotKept.Count, 0, "a change that is still kept: " + string.Join("; ", window.Own));
        window.Press(K2C1Undo); Equal((window.Model.PairRatio, host.File.Layouts.Count), (new K2C1Window(new K2C1Host()).Model.PairRatio, 0), "the undo of the other");
        // A roll goes all the way with it, and without the solver's press nothing is written.
        window.Press(K2C1Roll, "3"); Equal((window.Look.DisplayScale, host.File.Look.Count, host.File.Layouts.Count), (1.25, 2, 1), "a roll forth"); window.Press(K2C1Roll, "0"); Equal(host.File.Text, before, "a roll back"); window.Press(K2C1Redo);
        int commits = window.Called("commit"); window.Press(K2C1Undo, solver: false); Equal((window.Look.Density, window.Called("commit")), ("compact", commits), "a script's undo writes"); Sequence(window.Own, new[] { "theme.density | Compact | Compact | Not kept" }, "what the file still has: " + string.Join("; ", window.Own));
        // A knob that is dragged on after keep is another step.
        window = new K2C1Window(host = new K2C1Host()); double low = window.Look.Family.Knobs["blackLevel"].Min, high = window.Look.Family.Knobs["blackLevel"].Max;
        window.RunLook(a => a.SetKnob("blackLevel", high)); window.Keep(); window.RunLook(a => a.SetKnob("blackLevel", (low + high) / 2)); window.Press(K2C1Undo); Equal(window.Look.Knob("blackLevel"), high); Equal(window.Overlay.NotKept.Count, 0); window.Press(K2C1Undo); Equal(host.File.Text, before, "the drag before keep");
        // Another program has written that place since: it keeps what it has.
        window = new K2C1Window(host = new K2C1Host()); window.RunLook(a => a.SetDensity("comfortable")); window.Keep(); host.Foreign(new K2C1Custom('o') { Look = new() { ["density"] = "comfortable", ["scale"] = "1.5" } }); window.Overlay.SessionChanged();
        Equal(window.Look.DisplayScale, 1.5); window.Press(K2C1Undo); Check(host.File.Look.ContainsKey("scale"), "the undo takes back another program's entry: " + host.File.Text);
        // The write fails: the step is made, and the window says why the file has not followed.
        window = new K2C1Window(host = new K2C1Host()); window.RunLook(a => a.SetDensity("comfortable")); window.Keep(); host.WriteFails = "the disk is full"; window.Press(K2C1Undo); Equal(window.Look.Density, "compact"); Equal(window.Said[^1], ("the disk is full", true)); Equal(window.Overlay.NotKept.Count, 1);
    }

    private static void K2C2UndoLeavesWhatNoStepMade()
    {
        // Without --d02 a key set is no step of the layout history, so no step made the kept keys, and no undo takes them.
        var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.RunLook(a => a.SetDensity("comfortable")); window.UseKeySet("own-keys"); window.Tracker.Record(); Equal(window.Steps.Length, 2, "a key set is a step");
        window.Keep("keys.own-keys"); string kept = host.File.Text; Check(host.File.Keys.Count > 0, "the keys are not kept: " + window.Notice);
        window.Press(K2C1Undo); Equal(window.Look.Density, "compact"); Equal(host.File.Text, kept, "the undo of another change takes the kept keys"); window.Press(K2C1Redo); Equal(host.File.Text, kept, "and its redo");
        // The change that a step did make still goes with it.
        window.Keep(); window.Press(K2C1Undo); Equal(host.File.Text, kept, "the undo of the density: " + host.File.Text); window.Press(K2C1Redo);
        // Put back is the way out, and a step: its undo gives back the keys and what the file had, and so for a key set that was never kept.
        string all = host.File.Text; window.Back("keys.own-keys"); Equal((window.KeySet, host.File.Keys.Count), ("default", 0), "put back: " + window.Notice); window.Press(K2C1Undo); Equal((window.KeySet, host.File.Text), ("own-keys", all), "the undo of put back"); window.Press(K2C1Redo); Equal((window.KeySet, host.File.Keys.Count), ("default", 0), "its redo");
        host = new K2C1Host(); window = new K2C1Window(host, keySteps: false); window.UseKeySet("own-keys"); window.Back("keys.own-keys"); Equal(window.KeySet, "default"); window.Press(K2C1Undo); Equal(window.KeySet, "own-keys", "the undo of a key set that was never kept"); Equal(window.Called("commit"), 0);
        // An undo down to the first step leaves what the file had before it.
        host = new K2C1Host(K2C1Dense); window = new K2C1Window(host); window.RunPair(.7); window.Keep(); window.RunPair(.4); window.Press(K2C1Undo); window.Press(K2C1Undo); Equal(host.File.Text, K2C1Dense.Text, "an undo past the first step");
    }

    private static void K2C2KeptUnderAScriptsChange()
    {
        // A change by hand, then a script's, then keep: the session's undo still finds the file that its step left.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.RunLook(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); window.Apply(); string dense = host.File.Text;
        window.Keep(); Equal((host.File.Look.Count, window.State), (2, OverlaySession.InUse), "keep over a script's change");
        window.Press(K2C1Undo); Equal((window.Look.Density, window.Look.DisplayScale, host.At), ("compact", 1.25, 0), "the undo of the script's change: " + window.Notice); Sequence(host.File.Look.Keys, new[] { "scale" }, "the file after it: " + host.File.Text); Equal(window.Overlay.NotKept.Count, 0);
        window.Press(K2C1Redo); Equal((window.Look.Density, window.Look.DisplayScale, host.At), ("comfortable", 1.25, 1), "the redo: " + window.Notice); Equal(host.File.Look.Count, 2);
        window.Press(K2C1Undo); window.Press(K2C1Undo); Equal((window.Look.DisplayScale, host.File.Look.Count), (1.0, 0), "the undo of the change by hand: " + host.File.Text); Equal(window.Cursor, 0); Equal(window.Steps.Length, 3, "a write is a step of its own");
        // Written over the script's change, on its own places: undone first.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Frame(); window.RunLook(a => a.SetDensity("compact")); window.Keep(); Check(!host.File.Look.ContainsKey("density"), "a script's value that the solver took back is kept: " + host.File.Text);
        window.Press(K2C1Undo); Equal((window.Look.Density, host.File.Text), ("comfortable", K2C1Studio.Text)); window.Press(K2C1Undo); Equal((window.Shows, host.At), (K2C1Shipped, 0));
        // The session refuses its undo: what was written is written again.
        host = new K2C1Host(); window = new K2C1Window(host); window.RunLook(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); window.Apply(); window.Keep(); string both = host.File.Text;
        window.Press(K2C1Undo, solver: false); Equal(host.File.Text, both, "a refused undo loses what was kept"); Equal(window.Look.DisplayScale, 1.25);
    }

    private const string K2C1Scaled = "theme.scale | 1.25x | 1.00x | Not kept";
    /// <summary>A script's change with kept changes over it: a value of the look alone, or one of every kind.</summary>
    private static (K2C1Host Host, K2C1Window Window) K2C1Under(bool every = false)
    {
        var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.RunLook(a => a.SetDisplayScale(1.25));
        if (every) { window.Arrange(.7); window.SaveAs("Blocks"); window.Pick("reference"); window.Arrange(.6); }
        window.Script(every ? K2C1Dense with { Shown = "reference" } : K2C1Dense); window.Apply(); if (every) window.UseKeySet("own-keys"); window.Keep(); Equal((window.Overlay.NotKept.Count, window.Warned), (0, false), window.Notice);
        // The kept keys stand by the file alone: the solver chose the default set since.
        if (every) window.UseKeySet("default");
        return (host, window);
    }

    private const string K2C1Full = "the disk is full", K2C1Runs = "{\"version\":1,\"jobs\":[{\"owner\":\"session\",\"job\":5,\"command\":\"layout.undo\",\"request\":\"r\",\"row\":\"layout.undo\",\"state\":\"running\"}],\"results\":[]}", K2C1NoJobs = "{\"version\":1,\"jobs\":[],\"results\":[]}";
    /// <summary>The session takes its step back, and what was kept over it cannot be written again.</summary>
    private static void K2C1UndoFails(K2C1Host host, K2C1Window window)
    {
        void Fails(CommandReceipt _) => host.WriteFails = K2C1Full;
        window.Feed.Received += Fails; window.Press(K2C1Undo); window.Feed.Received -= Fails; host.WriteFails = null;
    }
    private const string K2C1First = "display.frame.toggle", K2C1Second = "theme.select|next|Next theme", K2C1Third = "workspace.set|layout:reference|Reference", K2C1OwnSet = "keys.own-keys | own-keys | default | Not kept";
    /// <summary>Three rows on F9: a script's first change has one and its second change another, and a key set is kept over
    /// that. No step of the layout history says so, so the next undo is the session's.</summary>
    private static (K2C1Host Host, K2C1Window Window) K2C1Three()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.Script(new K2C1Custom('a') { Keys = new() { ["F9"] = K2C1First } }); window.Apply();
        window.Script(K2C1Dense with { Keys = new() { ["F9"] = K2C1Second } }); window.Apply(); window.UseKeySet("own-keys"); window.Keep(); window.UseKeySet("default");
        Equal((host.At, host.File.Keys["F9"], window.Row("F9"), window.Overlay.NotKept.Count, window.Notice), (2, "help.open", "help.open", 0, "Kept: Key set")); return (host, window);
    }
    /// <summary>The same, and the session's step cannot be put into the file.</summary>
    private static void K2C1UndoWaits(K2C1Host host, K2C1Window window)
    {
        host.BeforeStep = () => host.WriteFails = K2C1Full; window.Press(K2C1Undo); host.WriteFails = null;
        Check(window.Overlay.Waiting is { Step: "undo" } && window.Own.Contains(K2C1OwnSet), "an undo that waits: " + window.Notice + "; " + string.Join("; ", window.Own));
    }

    private static void K2C2KeptWhenTheSecondWriteFails()
    {
        const string full = K2C1Full; string before = new K2C1Host().File.Text; Action<K2C1Host, K2C1Window> UndoFails = K2C1UndoFails;
        // The step is made, and the second write fails: what was kept stands here with its values, not kept, and the window says so.
        foreach (var (every, back) in new[] { (false, false), (false, true), (true, false), (true, true) })
        {
            var (host, window) = K2C1Under(every); K2C1Custom had = host.File; string[] own = window.Own.Where(line => !line.StartsWith("theme.density")).ToArray(); string tabs = window.Tabs; double ratio = window.Model.PairRatio; string? key = window.Row("F9");
            UndoFails(host, window);
            Equal((host.At, window.Look.Density, host.File.Text), (0, "compact", before), "one press takes the script's change back: " + window.Notice); Equal(window.Said[^1], ("Not kept: " + (every ? "5 changes" : "Display scale") + "; " + full, true));
            Sequence(window.Own, own.Select(line => line + " | Not kept"), "what was kept: " + string.Join("; ", window.Own)); Check(window.Own.Contains(K2C1Scaled), "its value: " + string.Join("; ", window.Own));
            Equal((window.Look.DisplayScale, window.Model.PairRatio, window.Tabs, window.Row("F9")), (1.25, ratio, tabs, key), "what was kept is gone from the window");
            // Each can be put back here, with its undo, and no write goes with it: the file has none of them.
            int commits = window.Called("commit"); own = window.Own;
            foreach (string place in back ? own.Select(line => line.Split(' ')[0]).ToArray() : Array.Empty<string>())
            {
                window.Back(place); Check(window.Own.All(line => !line.StartsWith(place + " ")), place + " is not put back: " + string.Join("; ", window.Own));
                window.Press(K2C1Undo); Sequence(window.Own, own, "the undo of " + place + ": " + string.Join("; ", window.Own));
            }
            Equal((window.Called("commit"), host.File.Text), (commits, before), "putting back what the file has not writes it");
            // Keep writes them again; the session's redo and undo go on from there, where no other step came after it.
            window.Keep(); Equal((window.Overlay.NotKept.Count, host.File.Look.Count, host.File.Layouts.Count, host.File.Keys.Count), (0, 1, had.Layouts.Count, had.Keys.Count), "keep: " + window.Notice); if (back) continue;
            window.Press(K2C1Redo); Equal((host.At, window.Look.Density, host.File.Look.Count, host.File.Layouts.Count, host.File.Keys.Count, window.Overlay.NotKept.Count), (1, "comfortable", 2, had.Layouts.Count, had.Keys.Count, 0), "the redo: " + window.Notice);
            window.Press(K2C1Undo); Equal((host.At, window.Look.Density, host.File.Look.Count, window.Overlay.NotKept.Count, window.Warned), (0, "compact", 1, 0, false), "the undo after it: " + window.Notice);
        }
        // The undo of the step that made the change takes it back here and writes nothing. What another program writes at that place is the file's.
        {
            var (host, window) = K2C1Under(); UndoFails(host, window); int commits = window.Called("commit"); window.Press(K2C1Undo); Equal((window.Look.DisplayScale, window.Own.Length, window.Called("commit"), host.File.Text), (1.0, 0, commits, before), "the undo of what is not kept: " + window.Notice);
            (host, window) = K2C1Under(); UndoFails(host, window); host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.5" } }); window.Overlay.SessionChanged(); Equal((window.Look.DisplayScale, window.Overlay.NotKept.Count), (1.5, 0), "another program's value: " + string.Join("; ", window.Own));
        }
    }

    private static void K2C2KeptWhileTheUndoRuns()
    {
        // The step runs on: nothing further is written before its own receipt has come, and what came of it decides.
        const string still = "Undo layout change is still running", running = K2C1Runs, none = K2C1NoJobs;
        foreach (string end in new[] { "committed", "refused", "unknown", "never", "another session" })
        {
            var (host, window) = K2C1Under(); string kept = host.File.Text; int commits = window.Called("commit"); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(running);
            Equal((host.At, window.Look.Density, window.Look.DisplayScale, host.File.Text, window.Called("commit")), (1, "comfortable", 1.25, K2C1Dense.Text, commits + 1), "an undo that runs: " + window.Notice);
            Equal(window.Said[^1], ("Not kept: Display scale; " + still, true)); Check(window.Own.Contains(K2C1Scaled), "its value: " + string.Join("; ", window.Own));
            host.Receipt(K2C1Undo, null, "refused", 4); host.Read(); window.Keep(); Equal((window.Notice, window.Called("commit")), (still, commits + 1), "something is written before the undo has ended");
            if (end == "never") window.Feed.Jobs.Take(none); else if (end == "another session") { window.Overlay.SessionChanged(); window.Feed.Jobs.Take(none); } else host.Ends(end);
            if (end is "committed" or "refused")
            {
                Equal((host.At, window.Look.Density, window.Look.DisplayScale), end == "refused" ? (1, "comfortable", 1.25) : (0, "compact", 1.25)); Equal((window.Called("commit"), window.Overlay.NotKept.Count, window.Said[^1]), (commits + 2, 0, ("Kept: Display scale", false)), end);
                Equal(host.File.Text, end == "refused" ? kept : new K2C1Custom('x') { Look = new() { ["scale"] = "1.25" } }.Text, end); continue;
            }
            Equal(window.Called("commit"), commits + 1, end + ": something is written"); Check(window.Own.Contains(K2C1Scaled) && window.Warned, end + ": " + window.Notice + "; " + string.Join("; ", window.Own));
            window.Keep(); Equal((host.File.Text, window.Overlay.NotKept.Count, window.Notice), (kept, 0, "Kept: Display scale"), end + ", and keep");
        }
    }

    private static void K2C2KeptWhenTheUndoIsRefused()
    {
        // The session refuses the undo, by its call or by its receipt: nothing has moved, and the file is as it was.
        foreach (bool call in new[] { true, false })
        {
            var (host, window) = K2C1Under(); string kept = host.File.Text; if (call) host.StepFails = "another step came first"; else host.StepEnds = "refused"; window.Press(K2C1Undo);
            Equal((host.At, window.Look.Density, window.Look.DisplayScale, host.File.Text, window.Overlay.NotKept.Count), (1, "comfortable", 1.25, kept, 0), "a refused undo: " + window.Notice); if (call) Equal(window.Said[^1], ("another step came first", true));
        }
    }

    private static void K2C2RedoOfPutBackReachesTheFile()
    {
        // The file has one row on the key and another one lies over it, not kept. Put back takes both, and its undo and redo do too.
        var (host, window) = K2C1Three(); K2C1UndoFails(host, window); Equal((host.At, host.File.Keys["F9"], window.Row("F9")), (1, K2C1First, "help.open"), window.Notice); Sequence(window.Own, new[] { K2C1OwnSet });
        window.Back("keys.own-keys"); Equal((host.File.Keys.Count, window.Row("F9"), window.Own.Length), (0, null, 0), "put back: " + host.File.Text);
        foreach (int turn in new[] { 1, 2 })
        {
            window.Press(K2C1Undo); Equal((host.File.Keys.GetValueOrDefault("F9"), window.Row("F9")), (K2C1First, "help.open"), "its undo, " + turn + ": " + window.Notice); Sequence(window.Own, new[] { K2C1OwnSet });
            window.Press(K2C1Redo); Equal((host.File.Keys.Count, window.Row("F9"), window.Own.Length), (0, null, 0), "its redo, " + turn + ": " + host.File.Text + "; " + string.Join("; ", window.Own));
        }
    }

    private static void K2C2HeldStaysOverTheSessionsOwnStep()
    {
        // The step itself cannot be put into the file: what lies over it stays through the retry, whose preview says no other.
        var (host, window) = K2C1Three(); K2C1UndoWaits(host, window);
        window.Press(OverlaySession.RetryRow); Check(window.Previews!.Current != null && window.Lines.Contains("Density: Comfortable → Compact") && !window.Lines.Any(line => line.Contains("F9")), "the retry: " + window.Notice + "; " + string.Join("; ", window.Lines));
        window.Apply(); Equal((host.At, host.File.Keys["F9"], window.Look.Density, window.Row("F9")), (1, K2C1First, "compact", "help.open"), "the retry: " + window.Notice); Sequence(window.Own, new[] { K2C1OwnSet });
        // The step is in the file and what lay over it is not: the redo goes under it as well.
        (host, window) = K2C1Three(); K2C1UndoFails(host, window); window.Press(K2C1Redo);
        Equal((host.At, host.File.Keys["F9"], window.Look.Density, window.Row("F9")), (2, K2C1Second, "comfortable", "help.open"), "the redo: " + window.Notice); Check(window.Own.Contains(K2C1OwnSet), "the redo: " + string.Join("; ", window.Own));
        window.Keep(); Equal((host.File.Keys["F9"], window.Overlay.NotKept.Count), ("help.open", 0), "keep after the redo: " + window.Notice);
        // Another hand's row on that key is theirs: a script's change, also one that is applied while an undo waits, and another program's.
        K2C1Custom theirs = new('o') { Keys = new() { ["F9"] = K2C1Third } };
        foreach (string hand in new[] { "a script", "a script while the undo waits", "another program" })
        {
            (host, window) = K2C1Three(); if (hand == "a script while the undo waits") K2C1UndoWaits(host, window); else K2C1UndoFails(host, window);
            if (hand == "another program") { host.Foreign(theirs); window.Press(K2C1Redo); } else { window.Script(theirs); window.Apply(); }
            Equal((host.File.Keys["F9"], window.Row("F9")), (K2C1Third, "workspace.set"), hand + ": " + window.Notice + "; " + string.Join("; ", window.Own));
        }
    }

    private static void K2C2AnotherProgramWritesWhileTheUndoRuns()
    {
        // The step itself changes the kept place: that is no other program, and what was kept is written again.
        {
            var (host, window) = K2C1Three(); window.Press(K2C1Undo); Equal((host.At, window.Look.Density, host.File.Keys["F9"], window.Row("F9"), window.Overlay.NotKept.Count, window.Warned), (1, "compact", "help.open", "help.open", 0, false), "the undo: " + window.Notice);
            window.Press(K2C1Redo); Equal((host.At, window.Look.Density, host.File.Keys["F9"], window.Overlay.NotKept.Count), (2, "comfortable", "help.open", 0), "the redo: " + window.Notice);
        }
        // What another program writes at a kept place while the step runs is not written over, however the step ends.
        foreach (string end in new[] { "committed", "refused" })
        {
            var (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); int commits = window.Called("commit");
            host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.75", ["theme"] = "paper" } }); string theirs = host.File.Text; host.Ends(end);
            Equal((host.File.Text, window.Called("commit")), (theirs, commits), end + ": another program's file is written over: " + window.Notice);
            Check(window.Own.Contains(K2C1Scaled) && window.Look.DisplayScale == 1.25 && window.Warned && window.Said.Any(said => said.Text.StartsWith("Not kept: Display scale; another program")), end + ", what was kept: " + window.Notice + "; " + string.Join("; ", window.Own));
            window.Keep("theme.scale"); Equal((host.File.Look["scale"], host.File.Look["theme"], window.Look.Theme), ("1.25", "paper", "paper"), end + ", and keep: " + window.Notice);
            // It wrote elsewhere: what was kept goes beside it.
            (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); host.Foreign(new K2C1Custom('o') { Look = new() { ["theme"] = "paper" } }); host.Ends(end);
            Equal((host.File.Look.Count, host.File.Look["scale"], host.File.Look["theme"], window.Look.DisplayScale), (2, "1.25", "paper", 1.25), end + ", written elsewhere: " + host.File.Text + "; " + window.Notice);
        }
    }

    private static void K2C2KeptIsSaidOnlyOfAWrite()
    {
        // The only kept change is put back while the undo runs: nothing is written at its end, and nothing is said to be kept.
        foreach (string end in new[] { "committed", "refused", "never" })
        {
            var (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); int commits = window.Called("commit"); window.Said.Clear();
            window.Back("theme.scale"); if (end == "never") window.Feed.Jobs.Take(K2C1NoJobs); else host.Ends(end);
            Check(window.Called("commit") == commits && window.Said.All(said => !said.Text.StartsWith("Kept")), end + ": " + string.Join("; ", window.Said)); Equal((window.Look.DisplayScale, host.File.Look.ContainsKey("scale")), (1.0, false), end);
        }
        // One of two is put back: the other one is written, and it alone is named.
        {
            var host = new K2C1Host(); var window = new K2C1Window(host); window.Tune(a => a.SetDisplayScale(1.25)); window.Tune(a => a.SetTheme("paper")); window.Script(K2C1Dense); window.Apply(); window.Keep();
            host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); window.Back("theme.scale"); host.Ends("committed");
            Equal(window.Said[^1], ("Kept: Theme", false)); Sequence(host.File.Look.Keys, new[] { "theme" }, host.File.Text);
        }
    }

    private static void K2C2ReceiptAfterDetach()
    {
        // The window goes while an undo of the session runs: its receipt finds nobody, and nothing is written.
        var (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); int said = window.Said.Count; string file = host.File.Text;
        CommandReceipt? last = null; window.Feed.Received += receipt => last = receipt; window.Overlay.Detach(); host.Calls.Clear();
        // The feed keeps a handler's fault to itself, so the receipt is given once more by hand.
        host.Ends("refused"); Equal(last?.Job, 5ul); window.Overlay.Received(last!); window.Feed.Jobs.Take(K2C1NoJobs); Equal((host.Calls.Count, window.Said.Count, host.File.Text), (0, said, file), "a receipt after the window is gone: " + string.Join(" ", host.Calls));
    }

    private static void K2C2SavedNameIsNoPresetsName()
    {
        // A layout that was saved here and kept is among the frame's own: its name is taken, and it is no preset's.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Arrange(.7); window.SaveAs("Blocks"); window.Keep(); Check(window.Layouts.Names.Values.Contains("Blocks"), window.Notice);
        const string saved = "the name Blocks is saved already; choose another"; Equal(LayoutKeeps.NameReason("Blocks", window.PresetNames), saved); Equal(LayoutKeeps.NameReason("Blocks 2", window.PresetNames), null);
        foreach (string preset in new[] { "Solve", "solve", "REFERENCE" }) Equal(LayoutKeeps.NameReason(preset, window.PresetNames), preset + " is a preset's name; a saved layout takes another");
        // A layout file with that name is refused with the same words.
        string file = "{\"format\":\"" + LayoutKeeps.Format + "\",\"version\":1,\"layouts\":[{\"name\":\"Blocks\",\"arrangement\":" + window.Model.Store() + "}]}";
        Equal(LayoutKeeps.Read(file, window.PresetNames).Reason, "Blocks: " + saved); Equal(LayoutKeeps.CheckLine("mine.json", file, window.PresetNames, out bool refused), LayoutKeeps.Refused("mine.json", "Blocks: " + saved)); Check(refused, "the file is not refused");
        // The next window has it from the file: it was never saved there, and the words are as true.
        var next = new K2C1Window(host.Reopened()); Equal((next.Keeps!.Saved.Count, LayoutKeeps.NameReason("Blocks", next.PresetNames)), (0, saved)); Equal(LayoutKeeps.NameReason("Solve", next.PresetNames), "Solve is a preset's name; a saved layout takes another");
    }

    private static void K2C2InUseIsTheSessionsLastChange()
    {
        // What is kept beside a script's change leaves it in use; what takes a part of it away does not.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Frame(); Equal(window.State, OverlaySession.InUse);
        window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((host.File.Look.Count, window.State), (3, OverlaySession.InUse), "a change that is kept beside it");
        window.Back("theme.density"); Equal((window.State, window.Warned), (OverlaySession.Other, false), "a part of it is put back: " + window.Notice); window.Press(K2C1Undo); Equal(window.State, OverlaySession.InUse, "the undo of put back");
        window.RunLook(a => a.SetTheme("graphite")); Equal(window.State, OverlaySession.InUse, "a change that is not kept"); window.Keep(); Equal(window.State, OverlaySession.Other, "another value is kept at its place"); window.Press(K2C1Undo); Equal(window.State, OverlaySession.InUse);
        // The way back is the session's last change then; and a new window does not know which places it was.
        window.Press(K2C1Undo); Equal(window.Look.DisplayScale, 1.0); window.Press(K2C1Redo); Equal(window.State, OverlaySession.InUse); Equal(new K2C1Window(host.Reopened()).State, OverlaySession.Other, "after a restart");
        // The whole of it is put back: the file is as before the change, and the host calls that a change that waits. It waits for nothing.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); string dense = host.File.Text; window.Back("theme.density");
        Equal((window.State, window.Overlay.Waiting, window.Warned, window.Look.Density), (OverlaySession.Other, null, false, "compact"), "all of it is put back: " + window.Notice); window.Press(OverlaySession.RetryRow); Equal(window.Notice, OverlaySession.NoneWaits);
        window.Press(K2C1Undo); Equal((window.State, window.Look.Density, host.File.Text, window.Called(K2C1Undo), host.At), (OverlaySession.InUse, "comfortable", dense, 0, 1), "one undo takes back put back alone: " + window.Notice); window.Press(K2C1Redo); Equal(window.State, OverlaySession.Other);
        window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((window.Notice, window.State, window.Overlay.NotKept.Count), ("Kept: Display scale", OverlaySession.Other, 0), "keep after it");
        // An undo that found another program's file: what the solver keeps after it does not make it the one in use.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.5" } }); window.Press(K2C1Undo); Equal((host.At, window.State, window.Look.DisplayScale), (0, OverlaySession.Other, 1.5), "an undo over another program's file: " + window.Notice);
        window.RunLook(a => a.SetTheme("paper")); window.Keep(); Equal((window.State, host.File.Look.Count), (OverlaySession.Other, 2), "keep after it: " + window.Notice);
        // A script's change that the file never got does wait, also where the solver's hand wrote the file last before it.
        host = new K2C1Host(); window = new K2C1Window(host); window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); host.WriteFails = "the disk is full"; window.Script(K2C1Dense with { Look = new() { ["density"] = "comfortable", ["scale"] = "1.25" } }); window.Apply(); host.WriteFails = null;
        Check(window.State == OverlaySession.NotYet && window.Overlay.Waiting != null, "a change that waits: " + window.State); window.Press(OverlaySession.RetryRow); window.Apply(); Equal((window.State, window.Look.Density), (OverlaySession.InUse, "comfortable"));
    }

    private static void K2C2PutBackIsOneStep()
    {
        var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F8"] = "display.frame.toggle" }, Tools = new[] { "residuals" }, Layouts = new() { ["reference"] = ("Learn", K2C1Stacked), ["mine"] = ("Mine", K2C1Stacked) } }); var window = new K2C1Window(host); string all = host.File.Text;
        // Each kind: the window stands as the program ships it, the file has the entry no more, and one undo takes back both.
        foreach (var (place, line, entries) in new (string, string, Func<int>)[]
        {
            ("theme.theme", "Put back: Theme: Paper → Graphite", () => host.File.Look.Count), ("keymap.global.F8", "Put back: Key F8: " , () => host.File.Keys.Count), ("tools.residuals", "Put back: Tool residuals: mine → built-in", () => host.File.Tools.Length),
            ("layouts.reference", "Put back: Layout Learn: ", () => host.File.Layouts.Count), ("layouts.mine", "Put back: Layout Mine: new → none", () => host.File.Layouts.Count),
        })
        {
            string[] own = window.Own; int had = entries(), step = window.Cursor; window.Press(OwnChanges.BackRow, place, solver: false); Equal((window.Notice, entries()), (SessionGate.SolverOnly, had), "a script puts back");
            window.Back(place); Check(window.Notice.StartsWith(line) && !window.Warned, place + ": " + window.Notice); Equal((entries(), window.Cursor), (had - 1, step + 1), place + " is put back"); Sequence(window.Own, own.Where(change => !change.StartsWith(place + " ")), "the list without " + place + ": " + string.Join("; ", window.Own));
            window.Press(K2C1Undo); Sequence(window.Own, own, "the undo of " + place + ": " + string.Join("; ", window.Own)); Equal(host.File.Text, all, "the file after the undo of " + place);
            window.Press(K2C1Redo); Equal(entries(), had - 1, "the redo of " + place); window.Press(K2C1Undo);
        }
        // What was never kept goes back without a write: a layout that is not in use too.
        host = new K2C1Host(); window = new K2C1Window(host); window.Arrange(.7); window.Pick("reference"); window.Tracker.Record(); window.UseKeySet("own-keys"); window.Tracker.Record(); host.Calls.Clear();
        window.Back("layouts.solve"); Sequence(window.Own, new[] { "keys.own-keys | own-keys | default | Not kept" }, "a layout that is not in use: " + string.Join("; ", window.Own)); window.Press(K2C1Undo); Equal(window.Own.Length, 2, "its undo"); Equal(window.Layout, "reference"); window.Press(K2C1Redo); Equal(window.Own.Length, 1, "its redo");
        window.Back("keys.own-keys"); Equal((window.KeySet, window.Own.Length), ("default", 0)); window.Press(K2C1Undo); Equal(window.KeySet, "own-keys"); Check(window.Called("commit") == 0, "putting back what was never kept writes: " + string.Join("; ", host.Calls));
        // The layout in use, kept, and another change after it.
        host = new K2C1Host(); window = new K2C1Window(host); double shipped = window.Model.PairRatio; window.Arrange(.7); window.Keep(); window.Tune(a => a.SetDensity("comfortable")); window.Back("layouts.solve"); Equal((window.Model.PairRatio, host.File.Layouts.Count, window.Look.Density), (shipped, 0, "comfortable"));
        window.Press(K2C1Undo); Equal((window.Model.PairRatio, host.File.Layouts.Count), (.7, 1)); Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped", "theme.density | Comfortable | Compact | Not kept" }, "after its undo: " + string.Join("; ", window.Own));
        // A key of the file beside the key set in use: the set stays.
        host = new K2C1Host(new K2C1Custom('k') { Look = new() { ["density"] = "comfortable" }, Keys = new() { ["F8"] = "display.frame.toggle" } }); window = new K2C1Window(host); window.UseKeySet("own-keys"); window.Tracker.Record();
        window.Back("keymap.global.F8"); Equal((window.KeySet, window.Row("F8"), host.File.Keys.Count), ("own-keys", null, 0), "one key that is put back takes the key set with it"); window.Press(K2C1Undo); Equal((window.KeySet, window.Row("F8")), ("own-keys", "display.frame.toggle"));
        // Nothing there, and what the file has no place for.
        window.Back("theme.scale"); Equal(window.Notice, "nothing is changed at theme.scale"); window.Press(OwnChanges.BackRow); Equal(window.Notice, OwnChanges.NeedsPlace); window.Tune(a => a.HighContrast = true); window.Back("theme.contrast"); Check(!window.Look.HighContrast, "high contrast is not put back");
    }

    private static void K2C2KeepThatCannotBe()
    {
        // The file cannot be read now: nothing is written over it, and what was never kept goes back all the same.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.RunLook(a => a.SetDensity("comfortable")); host.Unreadable = "overlay.json: access is denied"; window.Keep(); Equal(window.Said[^1], (OverlaySession.UnreadableLine, true)); Equal(window.Called("commit"), 0);
        window.Back("theme.density"); Equal(window.Look.Density, "compact");
        // What was kept before stays on the list as kept. It is not put back past the file, and an undo says that the file has not followed.
        host = new K2C1Host(); window = new K2C1Window(host); window.RunLook(a => a.SetDensity("comfortable")); window.Keep(); string kept = host.File.Text; host.Unreadable = "overlay.json: access is denied"; window.Overlay.SessionChanged(); Sequence(window.Own, new[] { "theme.density | Comfortable | Compact" }, "a kept change while the file cannot be read: " + string.Join("; ", window.Own));
        window.Back("theme.density"); Equal((window.Look.Density, window.Said[^1]), ("comfortable", (OverlaySession.UnreadableLine, true))); window.Press(K2C1Undo); Equal((window.Look.Density, window.Said[^1]), ("compact", (OverlaySession.UnreadableLine, true))); Equal(window.Overlay.NotKept.Count, 1);
        host.Unreadable = null; window.Press(K2C1Redo); Equal((window.Look.Density, host.File.Text, window.Overlay.NotKept.Count), ("comfortable", kept, 0), "the redo once the file can be read again");
        // The host refuses the write: the change stays, and it is not kept.
        host = new K2C1Host { WriteFails = "the disk is full" }; window = new K2C1Window(host); window.RunLook(a => a.SetDensity("comfortable")); window.Keep(); Equal(window.Said[^1], ("the disk is full", true)); Equal((window.Look.Density, window.Overlay.NotKept.Count), ("comfortable", 1));
        // Another program wrote the file meanwhile: keep is over what it has now.
        host = new K2C1Host(); window = new K2C1Window(host); window.RunLook(a => a.SetDensity("comfortable")); host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.5" } }); window.Keep(); Equal((host.File.Look.Count, window.Look.DisplayScale), (2, 1.5), "keep writes over another program's file: " + host.File.Text);
        // A script's change that waits goes first: the file must stay as its step found it.
        host = new K2C1Host { WriteFails = "the disk is full" }; window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.WriteFails = null; window.RunLook(a => a.SetDisplayScale(1.25)); int commits = window.Called("commit"); window.Keep();
        Check(window.Notice.StartsWith("studio is not in use yet") && window.Called("commit") == commits && window.Overlay.Waiting != null, "keep takes a waiting change's way: " + window.Notice);
        // The host leaves out keys of the shipped key set. Nothing of that change is written, the window says why, and the list has it as one that cannot be kept; it stands here all the same.
        const string stays = "command.find keeps its shipped keys", cannot = "keys.left-hand | left-hand | default | Cannot be kept: " + stays;
        host = new K2C1Host(); window = new K2C1Window(host); window.UseKeySet("left-hand"); window.Tracker.Record(); string none = host.File.Text; window.Keep(); Equal((window.Said[^1], host.File.Text, window.Called("commit")), (("Not kept: Key set; " + stays, true), none, 0), "a key set that the host leaves out");
        Sequence(window.Own, new[] { cannot }, "the list after it: " + string.Join("; ", window.Own)); Equal((window.Overlay.NotKept.Single().CanKeep, window.KeySet, window.Row("E")), (false, "left-hand", "help.open")); window.Keep(); Equal(window.Notice, "Cannot be kept: " + stays);
        // What can be kept beside it is kept, and its undo is its own. Another session may have other keys: then it can be asked again.
        window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((window.Said[^1], host.File.Look.Count, host.File.Keys.Count), (("Kept: Display scale", false), 1, 0)); Sequence(window.Own, new[] { cannot, "theme.scale | 1.25x | 1.00x" }, "beside it: " + string.Join("; ", window.Own)); window.Press(K2C1Undo); Equal(host.File.Text, none);
        window.Overlay.SessionChanged(); Equal(window.Overlay.NotKept.Single().CanKeep, true, "another session"); window.RunLook(a => a.SetDisplayScale(1.5)); window.Keep(); Equal((window.Said[^1], host.File.Look.Count, host.File.Keys.Count), (("Kept: Display scale; Not kept: Key set; " + stays, true), 1, 0), "both at once"); window.Back("keys.left-hand"); Equal((window.KeySet, window.Overlay.NotKept.Count), ("default", 0));
        // An entry that the file has and that goes out of use later is named by the host.
        host = new K2C1Host(); window = new K2C1Window(host); window.UseKeySet("own-keys"); window.Tracker.Record(); window.Keep(); host.Dropped = "[{\"place\":\"keymap[0]\",\"code\":\"kept-key\",\"message\":\"it stays with another row\"}]"; window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep();
        Check(window.Warned && window.Notice.Contains("not in use: keymap[0]: it stays with another row"), "a key that the host keeps: " + window.Notice); Equal(window.Own[0], "keys.own-keys | own-keys | default | Cannot be kept: it stays with another row"); Equal(window.Overlay.NotKept.Single().CanKeep, false);
        // A script's prepared change is over: the host holds one preview.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.RunLook(a => a.SetDisplayScale(1.25)); window.Keep(); Equal(window.Previews!.Current, null, "a preview that the host no longer holds");
        // In safe mode there is no list, and nothing to keep.
        window = new K2C1Window(new K2C1Host(K2C1Studio), safeMode: true); window.RunLook(a => a.SetDensity("comfortable")); Equal((window.Own.Length, window.Press(OwnChanges.KeepRow)), (0, false));
    }

    // ----- the join with P2: another solve is open -----

    // The solver's own stays over a switch. What belonged to the earlier session is not there for the next one, also where the
    // host cannot say at that moment how things stand.
    private static void K2C2AWaitingChangeEndsWithItsSession()
    {
        foreach (Action<K2C1Host> mute in new Action<K2C1Host>[] { host => host.Refuses["state"] = "the journal is busy", host => host.Answers["state"] = "{}" })
        {
            var host = new K2C1Host { WriteFails = K2C1Full }; var window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); Check(window.Overlay.Waiting != null, "no change waits: " + window.Notice); host.WriteFails = null;
            mute(host); window.Switch(); Equal((window.Overlay.Waiting, window.State), (null, OverlaySession.Unknown), "the change of the earlier session waits on"); Equal(window.Overlay.Unavailable(OverlaySession.RetryRow, null), OverlaySession.NoneWaits);
            // Nobody has told of the file since: it is not written over.
            host.Foreign(new K2C1Custom('o') { Look = new() { ["theme"] = "paper" } }); string theirs = host.File.Text; window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((host.File.Text, window.Warned), (theirs, true), "a file that was not told of is written over: " + window.Notice); Check(window.Own.Contains(K2C1Scaled), string.Join("; ", window.Own));
            host.Refuses.Clear(); host.Answers.Clear(); host.Foreign(host.File); window.Switch(); Equal((window.State, window.Look.Theme, window.Look.DisplayScale), (null, "paper", 1.25)); window.Keep(); Equal((host.File.Look.Count, window.Overlay.NotKept.Count), (2, 0), window.Notice);
        }
    }

    private static void K2C2TheNextSessionsChangeIsNamed()
    {
        // The file is as the solver's hand left it in the earlier session, and the next one's change is not in it.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal(window.Notice, "Kept: Display scale");
        window.Switch(host.File, K2C1Dense); Check(window.Overlay.Waiting is { Step: "change" } && window.Notice.StartsWith("studio is not in use yet", StringComparison.Ordinal), "the next session's change is taken for the solver's own write: " + window.Notice); Equal(window.State, OverlaySession.NotYet);
    }

    private static void K2C2InUseIsOfTheOpenSession()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); Equal(window.State, OverlaySession.InUse);
        window.Switch(new K2C1Custom('0'), new K2C1Custom('p') { Look = new() { ["theme"] = "paper" } }); Equal(window.State, OverlaySession.Other); window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal((window.Notice, window.State), ("Kept: Display scale", OverlaySession.Other), "the earlier session's change answers for the next one's");
        // A layout that the earlier session waited to hear of is not confirmed to the next one.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); Equal(window.State, OverlaySession.Unconfirmed); window.Switch(); window.Frame(); Equal((window.State, window.Called("shown")), (null, 0));
    }

    private static void K2C2UndoIsOfTheOpenSession()
    {
        // The next session's change is what the solver kept in the earlier one. Its undo takes that back, and writes no file that a step of the earlier session left.
        var (host, window) = K2C1Under(); int commits = window.Called("commit"); window.Switch(K2C1Dense, host.File); string both = host.File.Text;
        window.Press(K2C1Undo); Equal((window.Look.Density, window.Look.DisplayScale, host.File.Text, window.Overlay.NotKept.Count, window.Called("commit")), ("comfortable", 1.0, K2C1Dense.Text, 0, commits), "the undo of the next session: " + window.Notice);
        window.Press(K2C1Redo); Equal((window.Look.DisplayScale, host.File.Text, window.Called("commit")), (1.25, both, commits), "and its redo: " + window.Notice);
        // A change that was taken back in the earlier session, and one in the next.
        (host, window) = (new K2C1Host(), null!); window = new K2C1Window(host); window.RunLook(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); window.Apply(); window.Press(K2C1Undo); window.Keep(); Equal((host.At, host.File.Look.Count, window.Overlay.NotKept.Count), (0, 1, 0), window.Notice);
        commits = window.Called("commit"); K2C1Custom over = K2C1Dense with { Look = new() { ["density"] = "comfortable", ["scale"] = "1.25", ["theme"] = "paper" } }; window.Switch(host.File, over, undone: true);
        window.Press(K2C1Redo); Equal((window.Look.Theme, host.File.Text, window.Called("commit")), ("paper", over.Text, commits), "the redo of the next session: " + window.Notice);
        // It has no step at all: nothing goes back, nothing is written, and the solver's own stays.
        (host, window) = K2C1Under(); both = host.File.Text; commits = window.Called("commit"); window.Switch(); window.Press(K2C1Undo); Equal((window.Notice, host.File.Text, window.Called("commit"), window.Look.DisplayScale), ("No layout change to undo", both, commits, 1.25));
        // The window's own steps are the solver's, with what was written with them.
        window.RunLook(a => a.SetDisplayScale(1.5)); window.Keep(); window.Switch(); window.Press(K2C1Undo); Equal((window.Look.DisplayScale, host.File.Text), (1.25, both), "a step of the window ends with the session: " + window.Notice);
    }

    private static void K2C2ARunningUndoEndsWithItsSession()
    {
        // The next session's jobs may have the same numbers: a receipt of one of them is not the end of this undo.
        var (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); int commits = window.Called("commit"); string file = host.File.Text;
        window.Switch(then: () => host.Receipt(K2C1Undo, null, "refused", 5)); Equal((window.Called("commit"), host.File.Text), (commits, file), "a receipt of the next session ends the earlier one's undo: " + window.Notice);
        Equal(window.Said[^1], ("Not kept: Display scale", true)); Check(window.Own.Contains(K2C1Scaled), string.Join("; ", window.Own)); int said = window.Said.Count; window.Feed.Jobs.Take(K2C1NoJobs); Equal(window.Said.Count, said, "it is waited for: " + window.Notice);
        window.Switch(); Equal(window.Said.Count, said, "it is said at each switch: " + window.Notice); window.Keep(); Equal((window.Notice, window.Overlay.NotKept.Count), ("Kept: Display scale", 0));
    }

    private static void K2C2ReceiptsAtASwitchAreNoSteps()
    {
        // The earlier session took its step back, and the receipt is read when the next one is open already: what is in force then is no step back.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); host.Step(-1); window.Switch(K2C1Dense, K2C1Dense with { Shown = "reference" });
        Equal((window.Layout, window.Look.Density, window.Steps[^1], window.State), ("reference", "comfortable", OverlaySession.FollowStep, OverlaySession.Unconfirmed), "the steps: " + string.Join(", ", window.Steps)); window.Frame(); Equal(window.State, OverlaySession.InUse);
        // Later receipts are the next session's own.
        window.Press(K2C1Undo); Equal(window.Layout, "solve", window.Notice);
    }

    private static void K2C2AnotherSessionOnTheWayOfACall()
    {
        const string other = SessionRows.OtherSession; string both = K2C1Under().Host.File.Text;
        // A key opens another session while the row begins, or in one of the calls that the row makes: 0 is the keys' end, any other one the number of the call. Where no such call is made, nothing came.
        bool Goes(K2C1Host host, K2C1Window window, int call, Func<K2C1Custom> from, Func<K2C1Custom> to, Action row)
        {
            if (call == 0) host.KeyOnItsWay = () => window.Switch(from(), to()); else window.SwitchIn(call, from, to); row(); bool went = host.KeyOnItsWay == null && host.InCall == 0; host.InCall = 0; return went;
        }
        int[] Over(Func<int, bool> run, int calls) { int[] went = Enumerable.Range(0, 12).Where(run).ToArray(); Equal(went.Length, calls, "the calls"); return went; }
        // The change that waits is the earlier session's, and nothing of the next one's is prepared.
        Over(call =>
        {
            var host = new K2C1Host { WriteFails = K2C1Full }; var window = new K2C1Window(host); window.Script(K2C1Dense); window.Apply(); host.WriteFails = null;
            if (!Goes(host, window, call, () => host.File, () => K2C1Studio, () => window.Press(OverlaySession.RetryRow))) return false;
            Equal((window.Said[^2].Text, window.Previews!.Current, window.Overlay.Waiting?.Step, window.State), (other, null, "change", OverlaySession.NotYet), call + ": a change of the next session is prepared"); Check(window.Notice.StartsWith("studio is not in use yet", StringComparison.Ordinal), call + ": the next session's own line is covered: " + window.Notice); return true;
        }, 3);
        // The undo, by its own row and as a roll. Each call of it in turn: the next session's step does not go back, what is in force is told, and what was kept is in the file or on the list.
        foreach (string row in new[] { K2C1Undo, K2C1Roll }) Over(call =>
        {
            var (host, window) = K2C1Under(); int undos = window.Called(K2C1Undo);
            if (!Goes(host, window, call, () => K2C1Dense, () => host.File, () => window.Press(row, row == K2C1Roll ? "1" : null))) return false;
            string at = row + " " + call + ": " + window.Notice; bool sent = window.Called(K2C1Undo) > undos; Equal((host.At, window.Look.DisplayScale, window.State), (1, 1.25, OverlaySession.InUse), at);
            Check(host.File.Look.ContainsKey("scale") ? window.Overlay.NotKept.Count == 0 : window.Own.Contains(K2C1Scaled) && window.Said.Any(said => said.Warns && said.Text.StartsWith("Not kept: Display scale", StringComparison.Ordinal)), at + "; " + string.Join("; ", window.Own)); if (!sent) Check(window.Warned && window.Notice.EndsWith(other, StringComparison.Ordinal), at);
            window.Keep(); Equal((window.Overlay.NotKept.Count, host.File.Look["scale"]), (0, "1.25"), at); return true;
        }, row == K2C1Undo ? 10 : 11);
        // What the solver keeps is theirs in any session: it is in the file, or the window says why not and it stands on the list.
        Over(call =>
        {
            var (host, window) = K2C1Under(); window.RunLook(a => a.SetDensity("compact")); if (!Goes(host, window, call, () => K2C1Dense, () => host.File, () => window.Keep())) return false;
            Equal((window.Look.Density, host.File.Text == both ? window.Overlay.NotKept.Count : 0, window.Warned), ("compact", host.File.Text == both ? 1 : 0, host.File.Text == both), call + ": " + window.Notice); return true;
        }, 5);
        // An undo of the window's own step, with what was written with it: whole, or not at all. The next session shows another layout, which is a step more, or the same one.
        foreach (string shown in new[] { "reference", "solve" }) Over(call =>
        {
            var (host, window) = K2C1Under(); window.RunLook(a => a.SetDisplayScale(1.5)); window.Keep(); string kept = host.File.Text; int cursor = window.Cursor; if (!Goes(host, window, call, () => K2C1Dense, () => host.File with { Shown = shown }, () => window.Press(K2C1Undo))) return false;
            bool back = call == 4; Equal((window.Look.DisplayScale, host.File.Text == kept, window.Overlay.NotKept.Count, window.Layout), (back ? 1.25 : 1.5, !back, 0, shown), call + ": " + window.Notice); if (!back) Equal((window.Notice, window.Cursor), (other, cursor + (shown == "solve" ? 0 : 1))); return true;
        }, 5);
        // A step that ran when the other session came, before its number was known: it is not waited for and nothing is written for it.
        {
            var (host, window) = K2C1Under(); int commits = window.Called("commit"); host.BeforeStep = () => { window.Switch(K2C1Dense, host.File); host.StepFails = other; }; window.Press(K2C1Undo); Equal((window.Called("commit"), host.File.Text), (commits + 1, K2C1Dense.Text), window.Notice); Check(window.Own.Contains(K2C1Scaled) && window.Said.Contains(("Not kept: Display scale; " + other, true)), string.Join("; ", window.Own));
            // The state is asked for after a step of the session, and the answer is another session's: its layout is shown, and it is no step back.
            (host, window) = K2C1Under(); window.SwitchIn(1, () => host.File, () => host.File with { Shown = "reference" }); host.Step(-1); host.Read(); Equal((window.Layout, window.Steps[^1], window.State), ("reference", OverlaySession.FollowStep, OverlaySession.Unconfirmed), "the steps: " + string.Join(", ", window.Steps));
            // The same with a confirmation: the next session waits to hear of a layout of its own.
            host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.SwitchIn(1, () => K2C1Studio with { Shown = "reference" }, () => K2C1Studio with { Shown = "solve" }); window.Frame(); Equal((window.Layout, window.State), ("solve", OverlaySession.Unconfirmed), "the next session's layout is confirmed with the earlier one's"); window.Frame(); Equal((window.State, host.Owed), (OverlaySession.InUse, null));
            host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.Refuses["shown"] = K2C1Full; window.SwitchIn(1, () => host.File, () => host.File); window.Frame(); Equal(window.Said.Count(said => said.Warns), 0, window.Notice);
            // What the call says is the next session's too. What came into force with it is told once, and is taken over from the call; a failure says nothing of what was told since.
            (host, window) = K2C1Under(); window.SwitchIn(1, () => { host.Foreign(new K2C1Custom('o') { Look = new() { ["theme"] = "paper" } }); return host.File; }, () => host.File); window.Overlay.SessionChanged(); Equal((window.Look.Theme, window.State), ("paper", OverlaySession.InUse), window.Notice);
            (host, window) = K2C1Under(); window.SwitchIn(1, () => K2C1Dense, () => host.File); host.Refuses["state"] = K2C1Full; Action follows = host.Followed!; host.Followed = () => { host.Refuses.Clear(); follows(); }; window.Overlay.SessionChanged(); Equal((window.State, window.Warned), (OverlaySession.InUse, false), window.Notice);
        }
    }

    // ----- one operation, one session -----

    /// <summary>A change that no operation of the table makes, beside whatever the file has.</summary>
    private static K2C1Custom K2C1Scene(K2C1Custom file) => file with { Look = new(file.Look) { ["scene"] = "inspecting" } };
    private const string K2C1Scale = "theme.scale", K2C1Panes = "layouts.solve";
    private static readonly string[] K2C1Scales = { K2C1Scale };

    /// <summary>Every operation that calls the host: how the window stands before it, the operation, the places of the solver's own
    /// changes that it moves, and the number of its ways to the host.</summary>
    private static (string Name, Func<(K2C1Host, K2C1Window)> Before, Action<K2C1Host, K2C1Window> Run, string[] Own, int Calls)[] K2C1Operations()
    {
        static (K2C1Host, K2C1Window) Prepared() { var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.Tune(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); return (host, window); }
        static (K2C1Host, K2C1Window) Waits(bool again) { var (host, window) = Prepared(); host.WriteFails = K2C1Full; window.Apply(); host.WriteFails = null; if (again) window.Press(OverlaySession.RetryRow); return (host, window); }
        static (K2C1Host, K2C1Window) Under(Action<K2C1Host, K2C1Window> then) { var (host, window) = K2C1Under(); then(host, window); return (host, window); }
        // Two of the solver's values in one step of the layout history: the file has the one, and the other one is set aside.
        static (K2C1Host, K2C1Window) Aside(bool undone)
        {
            var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.Runs(() => { window.Model.SetPairArrangement(window.Model.PairArrangement, .7); window.Look.SetDisplayScale(1.25); }); window.Script(K2C1Dense); window.Apply(); window.Keep(); K2C1UndoFails(host, window); window.Keep(K2C1Scale);
            Equal((host.File.Look.ContainsKey("scale"), host.File.Layouts.Count, window.Overlay.NotKept.Single().Place, window.Cursor), (true, 0, K2C1Panes, 1), window.Notice); if (undone) window.Press(K2C1Undo); return (host, window);
        }
        static (K2C1Host, K2C1Window) Three()
        {
            var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); window.RunLook(a => a.SetDisplayScale(1.25));
            foreach (string key in new[] { "F8", "F9", "F10" }) { window.Script(new K2C1Custom('a') { Keys = new() { [key] = K2C1First } }); window.Apply(); }
            window.Keep(); Equal((host.At, window.Cursor), (3, 4), window.Notice); return (host, window);
        }
        string[] none = Array.Empty<string>();
        return new (string, Func<(K2C1Host, K2C1Window)>, Action<K2C1Host, K2C1Window>, string[], int)[]
        {
            ("apply", Prepared, (_, window) => window.Apply(), K2C1Scales, 4),
            ("apply a change that waited", () => Waits(true), (_, window) => window.Apply(), K2C1Scales, 4),
            ("put back", () => K2C1Under(), (_, window) => window.Back(K2C1Scale), K2C1Scales, 5),
            ("put back what is not kept", Prepared, (_, window) => window.Back(K2C1Scale), K2C1Scales, 3),
            ("keep", () => Under((_, window) => window.Tune(a => a.SetDisplayScale(1.5))), (_, window) => window.Keep(), K2C1Scales, 5),
            ("keep all but one", () => Under((_, window) => { window.UseKeySet("left-hand"); window.Tune(a => a.SetDisplayScale(1.5)); }), (_, window) => window.Keep(), new[] { K2C1Scale, "keys.left-hand" }, 6),
            ("retry", () => Waits(false), (_, window) => window.Press(OverlaySession.RetryRow), K2C1Scales, 3),
            ("undo", () => K2C1Under(), (_, window) => window.Press(K2C1Undo), K2C1Scales, 11),
            ("redo", () => Under((_, window) => window.Press(K2C1Undo)), (_, window) => window.Press(K2C1Redo), K2C1Scales, 11),
            ("roll over three steps", Three, (_, window) => window.Press(K2C1Roll, "1"), K2C1Scales, 35),
            ("window undo", () => Under((_, window) => { window.RunLook(a => a.SetDisplayScale(1.5)); window.Keep(); }), (_, window) => window.Press(K2C1Undo), K2C1Scales, 5),
            ("window redo", () => Under((_, window) => { window.RunLook(a => a.SetDisplayScale(1.5)); window.Keep(); window.Press(K2C1Undo); }), (_, window) => window.Press(K2C1Redo), K2C1Scales, 5),
            ("window undo, one set aside", () => Aside(false), (_, window) => window.Press(K2C1Undo), new[] { K2C1Scale, K2C1Panes }, 5),
            ("window redo, one set aside", () => Aside(true), (_, window) => window.Press(K2C1Redo), new[] { K2C1Scale, K2C1Panes }, 5),
            ("prepare", () => { var host = new K2C1Host(); var window = new K2C1Window(host); window.Tune(a => a.SetDisplayScale(1.25)); return (host, window); }, (_, window) => window.Script(K2C1Dense), K2C1Scales, 3),
            ("confirm after a frame", () => { var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); return (host, window); }, (_, window) => window.Frame(), none, 1),
            ("a step by the session's keys", () => { var (host, window) = Prepared(); window.Apply(); return (host, window); }, (host, _) => { host.Step(-1); host.Read(); }, K2C1Scales, 1),
            ("the end of a running undo", () => Under((host, window) => { host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); }), (host, _) => host.Ends("committed"), K2C1Scales, 5),
        };
    }

    // Each operation is bound to the session in which it was asked. It is run once to count its ways to the host, and then once for
    // each of them and each side of it, with a switch there to a solve whose change waits, whose change is in use or which shows
    // another layout, and with one there and back.
    private static void K2C2AnOperationEndsWithItsSession()
    {
        var failed = new List<string>(); var table = new List<string>(); int all = 0;
        foreach (var (name, before, run, own, calls) in K2C1Operations())
        {
            string[] Values(K2C1Window window) => own.Select(place => place + "=" + window.Overlay.Own().FirstOrDefault(change => change.Place == place)?.Now).ToArray();
            string Solver(K2C1Window window) => string.Join("; ", Values(window).Zip(own, (value, place) => value + (window.Overlay.NotKept.Any(change => change.Place == place) ? " not kept" : "")));
            var (host, window) = before(); string none = Solver(window), as0 = string.Join(";", Values(window)); host.Passed = 0; run(host, window); int ways = host.Passed; string whole = Solver(window), as1 = string.Join(";", Values(window)); int bad = 0, tried = 0;
            if (ways != calls) failed.Add(name + ": " + ways + " ways to the host, not " + calls);
            foreach (int place in Enumerable.Range(1, ways)) foreach (int side in new[] { 0, 1, 2 }) foreach (string next in new[] { "waits", "in use", "shows", "back" })
            {
                (host, window) = before(); int said = window.Said.Count; string file = "", history = ""; var at = host; var here = window; tried++; string where = name + ", way " + place + " " + new[] { "before", "inside", "after" }[side] + ", " + next + ": ", shows = window.Layout == "reference" ? "script" : "reference";
                string History() => at.At + " " + string.Join(" ", at.Steps.Select(step => step.Text + step.Shown));
                (host.Passed, host.Place, host.Side) = (0, place, side);
                host.Comes = () =>
                {
                    K2C1Custom now = at.File with { Shown = here.Layout };
                    if (next == "back") { Action back = at.Leaves(); at.Another(now, K2C1Scene(now), false); at.Receipt(null, null); back(); }
                    else at.Another(next == "in use" ? K2C1Scene(now) : now, next == "waits" ? K2C1Scene(now) : next == "shows" ? now with { Shown = shows } : now, false);
                    at.Receipt(null, null); (file, history) = (at.File.Text, History());
                };
                host.Over = window.Follows;
                try
                {
                    run(host, window); Check(host.Since >= 0, "nothing came"); string[] later = host.Calls.Skip(host.Since).ToArray(), words = window.Said.Skip(said).Select(line => line.Text).ToArray();
                    // The operation goes no further, and the open solve is as it came: what is asked for since is how that one stands.
                    Check(later.Length <= 1 && later.All(call => call == "state"), "[later call] " + string.Join(", ", later)); Equal((host.File.Text, History()), (file, history), "[solve] its file or its history");
                    // The solver's own changes: none of the step or all of it, and what an undo had taken out of the file stands here and is named.
                    string stands = Solver(window), values = string.Join(";", Values(window)); bool named = words.Any(line => line.StartsWith("Not kept: ", StringComparison.Ordinal));
                    Check(stands == none || stands == whole || named && (values == as0 || values == as1), "[solver] " + stands + ", from " + none + " to " + whole + "; said: " + string.Join(" / ", words));
                    // What the window says is what the open solve says when it is asked again.
                    Equal(window.Previews!.Current, null, "[solve] a preview of the earlier one");
                    string Told() => string.Join(" # ", here.Shows, here.Look.SceneLook, here.State, here.Overlay.Waiting?.Step, here.Overlay.InForce!.Digest, string.Join(", ", here.Own), string.Join(", ", here.Steps), here.Cursor);
                    if (next != "back") Equal((window.State, window.Overlay.Waiting?.Step), next == "waits" ? (OverlaySession.NotYet, "change") : (next == "shows" ? OverlaySession.Unconfirmed : OverlaySession.InUse, null), "[solve] in use");
                    if (next == "shows") { Equal(window.Layout, shows, "[solve] its layout"); window.Frame(); Equal((window.State, host.Owed), (OverlaySession.InUse, null), "[solve] its layout is not confirmed"); }
                    string told = Told(); window.Overlay.SessionChanged(); Equal(Told(), told, "[solve] asked again");
                    // The solver goes on. What did not go goes whole when it is asked for again; what the earlier operation did is no answer for the
                    // open solve's change; and another program's write takes nothing of the solver's with it.
                    if (next == "in use")
                    {
                        if (stands == none && none != whole && (name.StartsWith("keep", StringComparison.Ordinal) || name.StartsWith("put back", StringComparison.Ordinal) || name.StartsWith("window", StringComparison.Ordinal))) { run(host, window); Equal(Solver(window), whole, "[solver] asked for again"); }
                        else { window.RunLook(a => a.OtherCharacter = true); window.Keep(); Equal(window.State, OverlaySession.Other, "[solve] the earlier one's change answers for it"); }
                    }
                    values = string.Join(";", Values(window)); var look = new Dictionary<string, string>(host.File.Look); if (!look.Remove("density")) look["density"] = "comfortable"; host.Foreign(host.File with { Look = look }); window.Overlay.SessionChanged(); Equal(string.Join(";", Values(window)), values, "[solver] another program wrote elsewhere");
                    // The words: nothing of the earlier one's refusal, and the open solve's own come last.
                    Check(!words.Any(line => line.Contains(K2C1Host.Nonsense, StringComparison.Ordinal)), "[words] " + string.Join(" / ", words));
                    if (name is not ("confirm after a frame" or "a step by the session's keys" or "the end of a running undo")) Check(words.Any(line => line.EndsWith(SessionRows.OtherSession, StringComparison.Ordinal)), "[words] nobody says why it ends: " + string.Join(" / ", words));
                    if (next == "waits") Check(words[^1].StartsWith("studio is not in use yet", StringComparison.Ordinal), "[words] the open solve's are covered: " + string.Join(" / ", words));
                }
                catch (Exception error) { bad++; failed.Add(where + error.Message.Split('\n')[0]); }
            }
            table.Add(name + " " + ways + " ways, " + bad + " of " + tried); all += tried;
        }
        if (Environment.GetEnvironmentVariable("K2C2_TABLE") is { Length: > 0 } to) File.WriteAllLines(to, table.Append(failed.Count + " of " + all).Concat(failed));
        Check(failed.Count == 0, failed.Count + " of " + all + " places: " + string.Join(" || ", failed.Take(3)) + " || " + string.Join("; ", table));
    }

    // What the table's one switch at a way to the host does not meet.
    private static void K2C2AnOperationMeetsMoreThanOneSwitch()
    {
        const string other = SessionRows.OtherSession;
        // The switch comes between two calls, with a listener of the window's: the next call does not go out.
        var (host, window) = K2C1Under(); window.Tune(a => a.SetDisplayScale(1.5)); string file = host.File.Text; int previews = window.Called("preview"); bool gone = false;
        window.Overlay.Changed += () => { if (gone) return; gone = true; window.Switch(K2C1Dense, host.File); }; window.Keep();
        Equal((window.Called("preview"), host.File.Text, window.Notice, window.Overlay.NotKept.Count), (previews, file, other, 1), "a call after a switch between two calls");
        // Another operation runs in the next session before the first one has ended: that one still belongs to its own session.
        (host, window) = K2C1Under(); window.Tune(a => a.SetDisplayScale(1.5)); file = host.File.Text; int commits = window.Called("commit"); window.SwitchIn(1, () => K2C1Dense, () => host.File); Action follows = host.Followed!; host.Followed = () => { follows(); window.Script(K2C1Studio); };
        window.Keep(); Equal((window.Called("commit"), host.File.Text, window.Overlay.NotKept.Count), (commits, file, 1), "an operation goes on in the session of another one: " + window.Notice); Check(window.Said.Contains((other, true)), string.Join(" / ", window.Said));
        // Two switches, one in the question of the other. The layout that the second session waited to hear of is not shown in the third.
        host = new K2C1Host(); window = new K2C1Window(host); string layout = window.Layout; host.Foreign(new K2C1Custom('o') { Look = new() { ["theme"] = "paper" } });
        window.SwitchIn(1, () => host.File, () => host.File with { Shown = "reference" }); follows = host.Followed!; host.Followed = () => { follows(); (host.InCall, host.Opens, host.Followed) = (1, () => { host.Another(host.File, null, false); host.Receipt(null, null); }, follows); };
        window.Overlay.SessionChanged(); Equal((window.Layout, window.Look.Theme, window.State, host.InCall), (layout, "paper", null, 0), "the second session's layout: " + window.Notice); window.Frame(); Equal(window.Called("shown"), 0);
        // The solver's own words are not covered by the news of the open session, and the Console has them where its warning covers them.
        foreach (bool waits in new[] { false, true })
        {
            (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); window.Feed.Jobs.Take(K2C1Runs); window.Switch(host.File, waits ? K2C1Studio : host.File with { Shown = "reference" });
            Check(window.Said.Contains(("Not kept: Display scale", true)) && window.Feed.Console.Console.Any(line => line.Contains("Not kept: Display scale", StringComparison.Ordinal)), "nobody says what is not kept: " + string.Join(" / ", window.Said));
            Check(waits ? window.Notice.StartsWith("studio is not in use yet", StringComparison.Ordinal) : (window.Notice, window.Layout) == ("Not kept: Display scale", "reference"), "the last word: " + window.Notice);
        }
    }

    // No call of the host, and none of the window that reaches it, goes round the one place that compares the session.
    private static void K2C2EveryWayToTheHostIsBound()
    {
        static string[] Methods(Type of) => of.GetMethods().Where(method => !method.IsSpecialName).Select(method => method.Name).Distinct().OrderBy(name => name, StringComparer.Ordinal).ToArray();
        // The start calls before a session is open; an answer is read from the call before it. A new method of either belongs to a list here.
        string[] bound = { "Commit", "Preview", "Shown", "State" }, start = { "Lay", "Open" }, read = { "Answer", "LastError" }, reach = { "Send", "SettleKeys", "TakeReceipts" };
        string[] here = { "ResetLayout", "Say", "ShowOwn", "TakeKeys", "TakeLayouts", "TakeLook", "Unsay", "UseKeySet" };
        Sequence(Methods(typeof(IOverlayHost)), bound.Concat(start).Concat(read).OrderBy(name => name, StringComparer.Ordinal), "the calls of the host");
        Sequence(Methods(typeof(IOverlayWindow)), reach.Concat(here).OrderBy(name => name, StringComparer.Ordinal), "the calls of the window");
        string source = string.Join("\n", new[] { "", ".Own", ".Under" }.Select(part => Repo("renderer/shell/project/OverlaySession" + part + ".cs")).SelectMany(text => text.Split('\n')).Where(line => !line.TrimStart().StartsWith("//", StringComparison.Ordinal)));
        source = source[source.IndexOf("public sealed partial class OverlaySession", StringComparison.Ordinal)..];
        int Count(string pattern) => System.Text.RegularExpressions.Regex.Matches(source, pattern).Count;
        foreach (string call in bound) { int all = Count(@"\." + call + @"\b(?=\(|\))"), by = Count(@"\b(Ask|Stand)\((\(\) => )?(Outcome\()?_host!\." + call + @"\b"); Check(all > 0 && by == all, call + ": " + by + " of " + all + " calls are bound"); }
        foreach (string call in reach) Equal((Count(@"\." + call + @"\("), Count(@"\bAsk\(\(\) => (\{ )?_window!\." + call + @"\(")), (1, 1), call);
        foreach (string call in start) Equal(Count(@"\." + call + @"\("), 1, call);
        // The host and the window go nowhere else, one place compares, one place ends the operation, and each entry that calls the host binds it.
        Equal((Count(@"_host\b(?!!?\.\w|;| is \{| = host)"), Count(@"new Gone\("), Count(@"catch \(Gone\)"), Count(@"catch \{|catch \(Exception\)")), (0, 1, 1, 0), "the one place");
        foreach (string entry in new[] { "public void Attach(", "public void Drawn(", "public string Prepare(", "public void Execute(", "public void Received(", "private void JobsChanged(", "private void Next(" })
        {
            string body = source[source.IndexOf(entry, StringComparison.Ordinal)..]; body = body[..body.IndexOf("\n    }\n", StringComparison.Ordinal)];
            Check(body.Contains("Within(", StringComparison.Ordinal), entry + ") binds no session");
        }
    }

    private static void K2C2TheNextSessionsLayoutIsConfirmed()
    {
        // The other session comes in the confirmation of a layout, and the answer says nothing of the layout that this one owes: what the window was told of it stands, and the next picture confirms it with its own token.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); string[] Shown() => host.Calls.Where(call => call.StartsWith("shown", StringComparison.Ordinal)).ToArray();
        host.Tells = state => { if (host.Calls[^1].StartsWith("shown", StringComparison.Ordinal)) state["applied"] = null; };
        window.SwitchIn(1, () => K2C1Studio with { Shown = "reference" }, () => K2C1Studio with { Shown = "solve" }); window.Frame(); Equal((window.Layout, window.State, Shown().Length), ("solve", OverlaySession.Unconfirmed, 1), window.Notice);
        window.Frame(); Equal((window.State, host.Owed, Shown().Length), (OverlaySession.InUse, null, 2), "the next session's layout is not confirmed"); Check(Shown()[0] != Shown()[1] && Shown()[1].Contains("\"solve\""), string.Join(" ", Shown()));
    }

    private static void K2C2TheNextSessionHasToolsOfItsOwn()
    {
        // Which keys run a tool, and what the host leaves out, go by the tools of the session. F9 runs one of the earlier session's; F10 none, and Enter stays with its shipped row.
        const string see = "tool.mine.see", count = "tool.mine.count"; string[] Out(K2C1Window window) => window.Own.Where(line => line.Contains(OverlaySession.NotInUse) || line.Contains(OwnChanges.NotKept) || line.Contains(OwnChanges.CannotKeep)).Select(line => line.Split(' ')[0]).ToArray();
        var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F9"] = see, ["F10"] = count, ["Enter"] = "layout.undo" } }); host.Gone.Add(count); var window = new K2C1Window(host);
        Equal((window.ToolKeys, string.Join(" ", Out(window)), window.State), ("global.F9 " + see, "keymap.global.Enter keymap.global.F10", OverlaySession.InUse), string.Join("; ", window.Own)); int own = window.Own.Length;
        // The next session has the other tool, and does not say how things stand: nothing that the earlier one said of its tools is said of this one, and nothing that the file has is called lost.
        host.Gone.Clear(); host.Gone.Add(see); host.Refuses["state"] = "the journal is busy"; window.Switch(host.File, host.File); string all = string.Join("; ", window.Own);
        Equal((window.State, window.Notice, window.Overlay.InForce!.Left.Count, string.Join(" ", Out(window)), window.Overlay.NotKept.Count, window.Own.Length), (OverlaySession.Unknown, "the journal is busy", 0, "", 0, own), "the earlier session's tools: " + all);
        Equal(window.ToolKeys, "global.F10 " + count + ", global.F9 " + see, "the keys of tools are the file's until the host says so"); string text = host.File.Text; window.Keep(); Equal((host.File.Text, window.Warned), (text, true), window.Notice);
        // It says so, and the list has its reasons.
        host.Refuses.Clear(); host.Foreign(host.File); window.Overlay.SessionChanged(); Equal((window.ToolKeys, string.Join(" ", Out(window))), ("global.F10 " + count, "keymap.global.Enter keymap.global.F9"), string.Join("; ", window.Own));
    }

    // F6 has a shipped row, and the file gives it to a program that is not active when the session opens. The host gives the
    // key with the program's row (`overlay::came`), and the window follows then: until it does, F6 runs the shipped row.
    private static void K2C2AnOwnKeyComesWithItsProgram()
    {
        const string see = "tool.mine.see"; var host = new K2C1Host(K2C1Studio with { Keys = new() { ["F6"] = see } }); host.Gone.Add(see); var window = new K2C1Window(host);
        string? shipped = window.Row("F6"); Check(shipped != null, "F6 has no shipped row"); Equal(window.ToolKeys, "", "a key without its program");
        Check(window.Own.Any(line => line.Contains(OverlaySession.NotInUse)), string.Join("; ", window.Own)); int said = window.Said.Count;
        host.Gone.Clear(); host.Foreign(host.File); window.Overlay.Registered();
        Equal((window.Row("F6"), window.ToolKeys, window.State, window.Said.Count), (null, "global.F6 " + see, OverlaySession.InUse, said), window.Notice);
        Check(!window.Own.Any(line => line.Contains(OverlaySession.NotInUse)), string.Join("; ", window.Own));
        // A row without such a key changes nothing, the layout history neither.
        int step = window.Tracker.Layout.Cursor; window.Overlay.Registered(); Equal((window.Tracker.Layout.Cursor, window.Said.Count), (step, said), "a step for nothing");
        // The panel asks after the last row, and before it says that one was refused.
        string activate = Repo("renderer/shell/project/Editor/EditorPanel.cs").Split("private void Activate()")[1].Split("\n    }\n")[0];
        const string asks = "ShellAdapters.Overlay.Session.Registered();"; string[] parts = activate.Split(asks);
        Check(parts.Length == 2 && parts[0].Contains("var no = Register(candidate.Module, candidate.Entries);", StringComparison.Ordinal) && !parts[0].Contains("no != null", StringComparison.Ordinal) && parts[1].TrimStart().StartsWith("if (no != null)", StringComparison.Ordinal)
            && parts[1].Split("return;")[1].Contains("RefreshPalette();", StringComparison.Ordinal), "the window does not follow a registration");
    }

    // ----- the join with P3: the question of a close -----

    private static void K2C2TheCloseNamesWhatIsNotKept()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host, keySteps: false); var docs = new K2P3Host(); Loss[] Lost() => window.Overlay.Lost.ToArray();
        Equal(docs.Leaves(Lost()), "", "a close with nothing to lose asks");
        // A look at the list of problems is no change to ask about, though the solver may keep it; a moved pane beside it is one.
        var other = new K2C1Window(new K2C1Host(), keySteps: false); Loss[] Looked() => other.Overlay.Lost.ToArray();
        Check(other.Model.ShowDock(DockSide.Left, "library") && other.Model.ToggleDock(DockSide.Left, "library"), "the dock"); other.Tracker.Record();
        Equal((other.Overlay.NotKept.Count, docs.Leaves(Looked())), (1, ""), "a dock's panel alone asks"); other.Arrange(.7); Equal(docs.Leaves(Looked()), "Layout Solve: panes rearranged");
        // One key change and one layout, not kept: both are named, with what stands now, and a yes closes.
        window.UseKeySet("own-keys"); window.Arrange(.7); const string both = "Layout Solve: panes rearranged | Key set: own-keys"; Equal(docs.Leaves(Lost()), both, "the question"); Equal(docs.Decides(Lost()), "", "the solver's yes does not close");
        // The answer is for these: a change since is asked about.
        docs.Leaves(Lost()); window.Tune(a => a.SetDisplayScale(1.25)); Equal(docs.Decides(Lost()), both + " | Display scale: 1.25x", "a change since the question"); window.Tune(a => a.SetDisplayScale(1));
        // Another solve loses none of them: they are named at the close and nowhere else. What is asked of no document is no unsaved text.
        window.Switch(); Equal(docs.Leaves(Lost()), both, "after another solve"); Check(Lost().All(loss => !loss.Text && !loss.Saved && !loss.Copies), "a kept text");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs"); Equal(Regex.Matches(adapter, @"_losses!\(\)").Count, 1, "the questions that name them"); Check(adapter.Split("private IReadOnlyList<Loss> Losses()")[1].Split("return lost;")[0].Contains("lost.AddRange(ShellAdapters.Overlay.Session.Lost);", StringComparison.Ordinal), "the window's own list has them not");
        // Kept: nothing is asked. One that cannot be kept is named beside one that can, and asks nothing alone.
        window.Keep(); Equal((window.Overlay.NotKept.Count, docs.Leaves(Lost())), (0, ""), "after Keep: " + window.Notice); window.Tune(a => a.HighContrast = true); Equal((window.Overlay.NotKept.Count, docs.Leaves(Lost())), (1, ""), "a question that no Keep can end");
        window.Tune(a => a.SetDensity("comfortable")); Equal(docs.Leaves(Lost()), "Density: Comfortable | High contrast: on; Not kept: settings.json is not read", "all of them");
        // A step of the session that did not end holds kept changes: they would be lost too.
        (host, window) = K2C1Under(); host.StepRuns = 5; window.Press(K2C1Undo); Equal(docs.Leaves(Lost()), "Display scale: 1.25x", window.Notice);
    }

    // Every kind of change that Keep writes, as one file. The host's tests (renderer/bridge/host/tests/overlay.rs) open the same file
    // with the real parser and lay it over the shipped product.
    private static void K2C2KeptFileMeetsTheRealParser()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); FrameModel model = window.Model;
        // A collapsed dock, another panel in a dock, a pane that is closed and one that is moved; the sizes at their limits, and one that a drag gives.
        window.Pick("analyse"); Check(model.ToggleDock(DockSide.Left, "library") && model.ShowDock(DockSide.Right, "history") && model.Close("canvas") && model.MoveToEdge("research", DropZone.Left), "a panel stays: " + model.Refusal);
        Check(model.Resize(model.Centre, 0) && model.Resize(model.Centre.B!, 1) && model.SetPairArrangement("stacked", .2), "a size stays: " + model.Refusal); window.Tracker.Record();
        window.Pick("gallery"); Check(model.Drop("history", "gallery", DropZone.Tab) && model.SetPairArrangement("side", .8) && model.Resize(model.Centre, 1 / 3.0), "a drag: " + model.Refusal); window.Tracker.Record();
        window.Pick("script"); window.SaveAs("Bl\u00f6cke 4D"); window.UseKeySet("own-keys"); window.Tracker.Record();
        window.Tune(a =>
        {
            a.SetDensity("comfortable"); a.SetDisplayScale(4); a.SetSceneLook("inspecting"); a.OtherCharacter = true;
            foreach (string family in new[] { "graphite", "paper" })
            {
                a.SetTheme(family); int side = family == "paper" ? 1 : 0;
                foreach (var (knob, range) in a.Family.Knobs) a.SetKnob(knob, side == 1 ? range.Max : range.Min);
                a.SetOverride("text.primary", new Oklch(side, side * .4, side * 360)); a.SetOverride("border.subtle", new Oklch(1 / 3.0, .1, 7));
            }
        });
        window.Keep(); Check(!window.Warned && window.Overlay.NotKept.Count == 0, "not everything is kept: " + window.Notice + "; " + string.Join("; ", window.Own));
        JsonNode file = JsonNode.Parse(host.Request)!; Equal((file["layouts"]!.AsArray().Count, file["keymap"]!.AsArray().Count, file["theme"]!.AsObject().Count), (3, 4, 7), "the kinds in the file");
        const string kept = "renderer/bridge/host/tests/data/window-kept.json"; string path = Path.Combine(Root, kept), now = file.ToJsonString(new JsonSerializerOptions { WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping }).Replace("\r\n", "\n") + "\n";
        if (File.Exists(path) && File.ReadAllText(path) == now) return;
        string other = Path.Combine(Path.GetTempPath(), "window-kept.json"); File.WriteAllText(other, now);
        Check(false, "Keep writes another file than " + kept + ", which the host's tests read: it is at " + other);
    }

    private static void K2C2DraggedLayoutIsOneLine()
    {
        CommandRegistry registry = K2C1Product().Registry; string row = LayoutPreviews.ApplyRow;
        if (!registry.Commands.ContainsKey(row)) registry.Add(new ChromeCommand(row, "Layout", "view", new[] { "any" }, "Shows a layout"));
        foreach (bool safeMode in new[] { false, true })
        {
            // A pane is dropped and a divider let go: one line for the whole layout, by the frame's own words of it.
            var window = new K2C1Window(new K2C1Host(), safeMode: safeMode);
            Check(window.Model.Drop(window.Model.Docks[DockSide.Left].Open ?? "history", FrameModel.Pair, DropZone.Right) || window.Model.SetPairArrangement("stacked", .6), "nothing is dragged"); window.Model.SetPairArrangement("stacked", .35); window.Overlay.Dragged();
            string[] logged = window.Feed.Console.Console.Where(line => line.Contains("arrange:")).ToArray(); Equal(logged.Length, 1, "a drag has its line: " + string.Join("; ", logged)); Check(!logged[0].Contains('\\') && logged[0].StartsWith(row + "(\"arrange:{"), "the line: " + logged[0]);
            // The solver runs it in another window: a preview as any other, and nothing moves before Apply.
            TypedCall call = CallLine.Read(logged[0], registry)!; Equal(call.Command, row); var other = new K2C1Window(new K2C1Host(), safeMode: safeMode); string before = other.Model.Store(); Check(before != window.Model.Store(), "both windows have the same layout");
            Check(other.Press(call.Command, call.Argument, solver: false), "the line is not taken"); Equal((other.Model.Store(), other.Previews!.Current?.Name, other.Notice), (before, "Layout line", LayoutPreviews.PreparedLine(other.Previews.Current!)));
            Equal(other.Previews.Apply(OverlaySession.LineId), null); Equal(other.Model.Store(), window.Model.Store(), "the line makes another layout"); Check(other.Previews.Overlay == null && other.Called("preview") + other.Called("commit") == 0, "a layout line reaches the host");
            other.Press(call.Command, call.Argument); Equal(other.Notice, LayoutPreviews.Same); other.Press(row, "arrange:{'docks':1}"); Check(other.Warned && other.Previews.Current == null, "a line that is no layout: " + other.Notice); other.Press(row, "arrange:{"); Check(other.Warned && other.Previews.Current == null, "a broken line: " + other.Notice);
            Check(CallLine.Read(CallLine.Echo(row, "arrange:" + window.Model.Store()), registry)!.Argument is { } full && new K2C1Window(new K2C1Host()) is var third && third.Press(row, full) && third.Previews!.Current != null, "the frame's own quotes are not taken");
        }
        // A named layout and a held preview stay the rows of others.
        var plain = new K2C1Window(new K2C1Host()); Check(!plain.Overlay.Handles(row, "layout:solve") && !plain.Overlay.Handles(row, "preview:layout.line") && !plain.Overlay.Handles(row, null), "the row of a named layout is taken");
    }

    private static void K2C1ShiftFromTheStart()
    {
        // Held at every look, or asked for by the launch. A key that cannot be read, or that was let go, starts the program normally.
        foreach (var (variable, shift, safe) in new (string?, bool?[], bool)[]
        {
            (null, [true, true], true), (null, [true, false], false), (null, [false, true], false), (null, [null, null], false), (null, [true, null], false), (null, [], false),
            ("1", [false, false], true), ("1", [null, null], true), ("0", [false, false], false), ("", [true, true], true),
        })
            Equal(OverlaySession.AsksSafeMode(variable, shift), safe, (variable ?? "-") + " " + string.Join(",", shift));
        // Then all own changes are out, the window says so, and the file is neither read for them nor written.
        var host = new K2C1Host(K2C1Studio); string file = host.File.Text; var window = new K2C1Window(host, safeMode: true); Equal(window.Shows, K2C1Shipped); Equal(window.Said.Count, 0, "safe mode is said in the bar notice"); Check(window.Logged(OverlaySession.SafeModeLine), "safe mode is not logged"); Check(window.Overlay.SafeMode, "no standing sign of it");
        window.Tune(a => a.SetDensity("comfortable")); window.Press(OwnChanges.KeepRow); window.Press(K2C1Undo); Equal(host.File.Text, file); Sequence(host.Calls, new[] { "open safe" }, "safe mode asks the host: " + string.Join("; ", host.Calls));
        host.Safe = false; Equal(new K2C1Window(host.Reopened()).Shows, new K2C1Window(new K2C1Host(K2C1Studio)).Shows, "the next start");
    }

    private static void K2C2LookKeepsTheSolversOwn()
    {
        const string shipped = "theme=graphite\ndensity=compact\nscale=1\ncontrast=standard\nscene=working", live = "theme=paper\ndensity=compact\nscale=1.25\ncontrast=high\nscene=working\nknob.paper.contrast=1.1";
        static Dictionary<string, string> Of(params string[] values) => values.Select(value => value.Split('=')).ToDictionary(value => value[0], value => value[1]);
        Equal(OverlaySession.LookOver(live, shipped, Of(), Of("density=comfortable")), live.Replace("compact", "comfortable"), "a value that the customisations set");
        Equal(OverlaySession.LookOver(live, shipped, Of("theme=graphite"), Of("theme=graphite", "scale=1.5")), live.Replace("1.25", "1.5"), "the solver's own choice is lost to a value that stands as before");
        Equal(OverlaySession.LookOver(live, shipped, Of("theme=paper", "knob.paper.contrast=1.1"), Of()), "theme=graphite\ndensity=compact\nscale=1.25\ncontrast=high\nscene=working", "a value that is let go is not the product's again");
        // The same in the window: what the solver chose by hand stays through a change of something else.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Look.HighContrast = true; window.Look.SetTheme("paper"); window.Tracker.Record();
        window.Script(K2C1Dense); window.Apply(); Check(window.Look.HighContrast && window.Shows == "solve | - | paper | comfortable", "a change of the density resets the solver's own look: " + window.Shows);
    }
}
