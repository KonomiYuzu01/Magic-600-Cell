using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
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
        ("K2C2FaultsAreSaidAndNothingIsTakenSilently", K2C2FaultsAreSaidAndNothingIsTakenSilently),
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
        ("K2C2ByHandIsWrittenOnlyOnKeep", K2C2ByHandIsWrittenOnlyOnKeep),
        ("K2C2UndoTakesBackWhatWasWritten", K2C2UndoTakesBackWhatWasWritten),
        ("K2C2KeptUnderAScriptsChange", K2C2KeptUnderAScriptsChange),
        ("K2C2PutBackIsOneStep", K2C2PutBackIsOneStep),
        ("K2C2KeepThatCannotBe", K2C2KeepThatCannotBe),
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
        public Action? KeyOnItsWay, BeforePreview, BeforeShown;
        /// <summary>Another word in an answer of the state.</summary>
        public Action<JsonObject>? Tells;
        public SessionFeed? Feed;
        /// <summary>The layout of the session's last change that no window has confirmed. It is owed once the file has had the
        /// settings of that change.</summary>
        public string? Owed;
        private string? owedWith;
        private void Selects() { if (goal.Shown != start.Shown) (Owed, owedWith, token) = (goal.Shown, start.Text == goal.Text ? null : goal.Text, null); }
        private readonly List<string> receipts = new();
        private readonly SortedDictionary<string, JsonNode> keys = new(StringComparer.Ordinal);
        private WorkspaceSet? layouts;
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
            (start, goal, File) = (Steps[0], Steps[At], Steps[At]);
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
        int IOverlayHost.State() { Calls.Add("state"); return Tell("state", () => Standing(Settle(), true)); }

        // m6h_overlay_shown: exactly the two fields; a token that is not the delivery's confirms nothing.
        public int Shown(string confirmation)
        {
            Calls.Add("shown " + confirmation); BeforeShown?.Invoke(); BeforeShown = null;
            JsonObject? asked = null; try { asked = JsonNode.Parse(confirmation) as JsonObject; } catch (JsonException) { }
            if (asked is not { Count: 2 } || asked["layout"] is not JsonValue || asked["token"] is not JsonValue) return Fail("confirm the layout with both its layout id and the token delivered with it");
            string? fault = Settle();
            if ((string?)asked["layout"] == Owed && (string?)asked["token"] == token && token != null)
            {
                if (Refuses.TryGetValue("shown", out string? why)) return Fail("cannot confirm this layout: " + why);
                (Owed, token) = (null, null);
            }
            return Tell("shown", () => Standing(fault, true));
        }

        int IOverlayHost.Lay(string product)
        {
            Calls.Add("lay"); Product = product;
            JsonNode shipped = JsonNode.Parse(product)!;
            layouts = K2C1Layouts((JsonArray)shipped["layouts"]!.DeepClone());
            foreach (JsonNode? binding in shipped["keymap"]!.AsArray()) keys["keymap." + binding!["context"] + "." + binding["key"]] = binding;
            (held, unseen) = (null, "again");
            // An unreadable file is no answer: the product's own settings are laid, and the file's once it can be read.
            if (Unreadable != null) (readable, File) = (File, Steps[0]);
            string? word = Recorded().Word; return Tell("lay", () => Take(ref word)!);
        }
        private K2C1Custom? readable;

        int IOverlayHost.Preview(string request, out ulong id)
        {
            Calls.Add("preview"); (Request, id) = (request, 0); BeforePreview?.Invoke(); BeforePreview = null;
            if (Settle() is { } fault) return Fail(fault);
            if (Unreadable != null) return Fail(Unreadable);
            JsonObject asked = JsonNode.Parse(request)!.AsObject(); K2C1Custom after; string how, layout = ""; bool shows;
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
                var json = new JsonObject { ["version"] = 1, ["id"] = next, ["digest"] = Digest(after), ["changes"] = changes, ["stored"] = JsonNode.Parse(Stored), ["look"] = Texts(after.Look), ["dropped"] = JsonNode.Parse(Dropped) };
                return Showing(json, shows ? after.Shown : null);
            });
            if (code == OverlaySession.Ok) id = next;
            return code;
        }

        int IOverlayHost.Commit(ulong id)
        {
            Calls.Add("commit " + id);
            var shown = held is { } last && last.Id == id ? held : null; if (shown != null) held = null;
            if (Settle() is { } fault) return Failed("not-written", false, "pending", fault);
            if (Unreadable != null) return Failed("not-written", false, "no");
            if (shown is not { } it || it.Base != File.Text) return Failed("stale", false, "no");
            if (CommitFails is { Published: false } refusal)
            {
                if (refusal.Code == "not-recorded") held = it;
                return Failed(refusal.Code, false, refusal.Recorded);
            }
            if (it.Way == "run")
            {
                (start, goal) = (File with { Shown = it.InUse }, it.After);
                if (owedWith == File.Text) owedWith = null;
                Steps.RemoveRange(At + 1, Steps.Count - At - 1); Steps.Add(goal); before[++At] = start;
                Selects();
                way = "change"; Receipt("work.layout.set", "step");
            }
            if (WriteFails != null && it.After.Text != File.Text) return it.Way == "file" ? Failed("not-written", false, "no", WriteFails) : Failed("not-written", false, "pending", "the step is in this session's history: " + WriteFails);
            (File, unseen) = (it.After, it.Way == "file" ? unseen ?? "again" : "live");
            string? word = Recorded().Word;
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
        // keeps it out of the file is told once, too.
        private string? Settle()
        {
            if (readable is { } file && Unreadable == null) (File, readable, unseen) = (file, null, "again");
            if (!follows || Safe || layouts == null) return null;
            follows = false;
            if (Unreadable != null) return Unreadable;
            bool only = start.Text == goal.Text;
            if (!only && Recorded().Word == "other") return "your customisations changed since this step";
            if (!only && WriteFails != null && goal.Text != File.Text) return "the step is in this session's history: " + WriteFails;
            if (!only) File = goal;
            unseen = "live";
            return null;
        }

        // The session's last change of the customisations, and the file: the host's seven words, and why.
        private (string? Word, string? Reason) Recorded()
        {
            if (Steps.Count == 1) return (null, null);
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
            string? line = Safe ? null : Line; Line = null;
            (string? word, string? reason) = Safe ? (null, null) : Recorded();
            JsonObject? pending = word != "pending" ? null
                : Showing(new JsonObject { ["name"] = "studio", ["source"] = "customise", ["step"] = way, ["changes"] = Changes(File, goal), ["stored"] = new JsonArray() }, goal.Shown == start.Shown ? null : goal.Shown);
            JsonObject? applied = taking && !Safe ? Take(ref word) : null;
            if (word == "unconfirmed") reason = Unshown;
            var state = new JsonObject
            {
                ["version"] = 1, ["safe_mode"] = Safe, ["file"] = Safe ? "safe-mode" : Unreadable != null ? "unreadable" : line != null ? "set-aside" : "used", ["line"] = line, ["overlay"] = Unreadable != null ? null : K2C1File(File),
                ["digest"] = layouts == null ? null : Digest(File), ["kernel"] = new JsonObject { ["state"] = "unlisted", ["part"] = null }, ["recorded"] = word, ["reason"] = reason,
                ["no_effect"] = new JsonArray(word == "incomplete" ? NoEffect.Select(entry => new JsonObject { ["place"] = entry.Place, ["reason"] = entry.Reason }).ToArray() : Array.Empty<JsonNode>()),
                ["pending"] = pending, ["applied"] = applied, ["fault"] = fault,
            };
            Tells?.Invoke(state);
            return state;
        }

        private static string Digest(K2C1Custom of) => Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(of.Text))).ToLowerInvariant();
        private static JsonObject Texts(Dictionary<string, string> texts) => new(texts.Select(text => KeyValuePair.Create(text.Key, (JsonNode?)text.Value)));
        private static JsonObject Showing(JsonObject json, string? layout) { if (layout != null) json["layout"] = layout; return json; }
        private IEnumerable<JsonObject> Layouts(K2C1Custom of) => layouts!.Order.Union(of.Layouts.Keys).Select(id =>
            K2C1Layout(id, of.Layouts.TryGetValue(id, out var own) ? own.Name : layouts.Names[id], own.Arrangement ?? layouts.Stored[id]));

        private JsonObject Laid() => new()
        {
            ["version"] = 1, ["digest"] = Digest(File),
            ["layouts"] = new JsonObject { ["format"] = "magic600-design-workspaces", ["version"] = 1, ["workspaces"] = new JsonArray(Layouts(File).ToArray()) },
            ["keymap"] = new JsonObject { ["format"] = "magic600-design-keymap", ["version"] = 1, ["radials"] = new JsonObject(), ["bindings"] = new JsonArray(File.Keys.Select(key => K2C1Bound(key.Key, key.Value)).ToArray()) },
            ["look"] = Texts(File.Look), ["dropped"] = JsonNode.Parse(Dropped),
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
                    JsonObject bound = K2C1Bound(key, row); string place = "keymap." + bound["context"] + "." + bound["key"];
                    if (row == "") places.Remove(place); else places[place] = places["router[0]." + place] = bound;
                }
                foreach (var (name, value) in of.Look) places["theme." + name] = value;
                return places;
            }
            var (was, now) = (Places(before), Places(after));
            return new JsonArray(was.Keys.Union(now.Keys).Where(place => !JsonNode.DeepEquals(was.GetValueOrDefault(place), now.GetValueOrDefault(place))).OrderBy(place => place, StringComparer.Ordinal)
                .Select(place => new JsonObject { ["place"] = place, ["before"] = was.GetValueOrDefault(place)?.DeepClone(), ["after"] = now.GetValueOrDefault(place)?.DeepClone() }).ToArray());
        }

        // ----- the session behind the gate -----

        public bool Open => true;
        void ISessionHost.SettleKeys() { Action? key = KeyOnItsWay; KeyOnItsWay = null; key?.Invoke(); }
        (bool Taken, bool Ended, string? Why) ISessionHost.Cancel(SessionJob job) => (false, false, null);
        string? ISessionHost.Recover() => null;
        (bool Taken, ulong Job, string? Why) ISessionHost.Invoke(string row, string args)
        {
            Calls.Add(row); int by = row == OverlaySession.UndoRow ? -1 : 1;
            Equal(args, "{\"hint\":" + Hint(At + by) + "}", "a step of the session's history does not go with the session's hint");
            Step(by);
            return (true, 0, null);
        }

        /// <summary>One step back or forth of the session's layout history, whoever asked for it.</summary>
        public void Step(int by)
        {
            (start, goal) = by < 0 ? (Steps[At], before[At]) : (before[At + 1], Steps[At + 1]); At += by;
            (way, follows) = (by < 0 ? "undo" : "redo", true);
            Selects();
            Receipt(by < 0 ? OverlaySession.UndoRow : OverlaySession.RedoRow, way);
        }

        /// <summary>Another program writes the file.</summary>
        public void Foreign(K2C1Custom file) => (File, unseen) = (file, "again");

        /// <summary>The session is opened again, by this window or the next one: every delivery is made anew.</summary>
        public K2C1Host Reopened() { (token, repeat, unseen, follows, held) = (null, true, null, false, null); return this; }

        public void Read()
        {
            if (receipts.Count == 0) return;
            string text = string.Join(",", receipts); receipts.Clear();
            Feed!.Take("{\"version\":1,\"oldest\":1,\"latest\":" + sequence + ",\"receipts\":[" + text + "]}");
        }

        private string Hint(int to) => to >= 0 && to < Steps.Count ? "{\"to\":" + to + "}" : "null";
        /// <summary>A receipt of the layout history as it stands; without a row, the session's opening.</summary>
        public void Receipt(string? row, string? how)
        {
            const string revision = "{\"session\":\"s\",\"mode\":\"full\",\"digest\":\"d\",\"epoch\":1}", none = "{\"cursor\":0,\"length\":0}";
            static string Text(string? text) => text == null ? "null" : "\"" + text + "\"";
            receipts.Add("{\"version\":1,\"sequence\":" + ++sequence + ",\"source\":" + Text(row == null ? "session" : "invoke") + ",\"ticket\":null,\"row\":" + Text(row) + ",\"args\":null,\"letters\":null,\"outcome\":\"committed\",\"code\":null,\"message\":null,\"preview\":null,\"job\":null,\"before\":" + (row == null ? "null" : revision)
                + ",\"after\":" + revision + ",\"display\":{\"state\":\"current\",\"engine_revision\":" + sequence + "},\"history\":{\"changed\":" + Text(row == null ? "none" : "workspace") + ",\"how\":" + Text(how) + ",\"steps\":1,\"mechanical\":{\"before\":null,\"after\":" + none + ",\"undo\":null,\"redo\":null},"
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

        public K2C1Window(K2C1Host host, bool safeMode = false, bool previews = true)
        {
            Host = host; Overlay = new OverlaySession(host);
            Overlay.Open("user", safeMode);
            (Layouts, keys, CommandRegistry registry, Look) = K2C1Product();
            over = laidKeys => Magic600.Chrome.KeySets.Load(FileAt("data/design/keymaps"), registry, laidKeys);
            KeySets = over(keys).Presets;
            foreach (var (side, panel) in new[] { (DockSide.Left, "library"), (DockSide.Left, "scripts"), (DockSide.Right, "history"), (DockSide.Right, "inspector"), (DockSide.Bottom, "problems") }) Model.AddDockPanel(side, panel);
            if (Overlay.Lay(Layouts, keys, registry, Look) is { } laid) { (keys, Layouts, Layout) = (laid.Keys, laid.Layouts, laid.Show ?? Layout); Look.Restore(Overlay.Look); }
            sets = over(keys);
            Model.Apply(Layouts.Stored[Layout]);
            Previews = previews ? new LayoutPreviews(Model) { Rest = () => Layout + Look.Density } : null;
            Func<IReadOnlyList<string>> state = () => new[] { Look.Store(), Layout, Model.Store(), "off", sets.Name, "" };
            Action<IReadOnlyList<string>> put = parts => { Look.Restore(parts[0]); if (Layouts.Stored.ContainsKey(parts[1])) Pick(parts[1]); Model.Apply(parts[2]); if (parts[4] != sets.Name) UseKeySet(parts[4]); };
            Tracker.Track(state.With(Overlay), put.With(Overlay));
            Feed = host.Feed = new SessionFeed(registry, () => "12:00");
            gate = new SessionGate(registry, Feed, host);
            Feed.Received += Overlay.Received;
            host.Receipt(null, null); host.Read();
            Overlay.Attach(this);
        }

        public string Layout { get; private set; } = "solve";
        public WorkspaceSet Layouts { get; private set; }
        public FrameModel Model { get; } = new();
        public LayoutKeeps? Keeps { get; } = new();
        public LayoutPreviews? Previews { get; }
        public Appearance Look { get; }
        public LayoutTracker Tracker { get; } = new(id => id, () => { });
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
        public void ResetLayout(string id) => Keeps!.Reset(id == Layout ? Model : null, id, Layouts.Stored[id]);
        public int Lists;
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
            if (shown != Layout) { Pick(shown); foreach (string id in changed) Keeps!.Forget(id); } else if (changed.Contains(shown)) Model.Apply(next.Stored[shown]);
        }
        // ShellChrome.TakeLaidKeys: the key set in use lies over the laid keys.
        public void TakeKeys(Keymap taken) { string inUse = sets.Name; sets = over(taken); keys = sets.Choose(inUse); }
        public void TakeLook(string stored) => Look.Restore(stored);
        public void SettleKeys() => ((ISessionHost)Host).SettleKeys();
        public void TakeReceipts() => Host.Read();
        public SentCall Send(string row, string args, UserEvent? asked) => gate.Send(row, args, asked);
        public void Say(string text, bool warns) => Said.Add((text, warns));
        public void Unsay() { if (LayoutPreviews.IsApplied(Notice)) Said.Add(("", false)); }

        /// <summary>The layout in use, the row on F8, the theme and the density.</summary>
        public string Shows => Layout + " | " + (Row("F8") ?? "-") + " | " + Look.Theme + " | " + Look.Density;
        /// <summary>The solver picks a layout, with no step of the session.</summary>
        public void Pick(string layout)
        {
            if (layout == Layout) return;
            if (Layouts.Stored.TryGetValue(Layout, out string? own)) Keeps!.Keep(Layout, Model.Store(), LayoutPreviews.CopyOf(Model) is var probe && probe.Apply(own) ? probe.Store() : own);
            Layout = layout; Model.Apply(Keeps!.Working(layout) ?? Layouts.Stored[layout]);
        }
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
        /// <summary>A change of the appearance by the solver's hand: one layout step, or one more of a dragged knob.</summary>
        public void Tune(Action<Appearance> change) { change(Look); Tracker.Record(); }
        public void Keep(string? place = null) => Press(OwnChanges.KeepRow, place);
        public void Back(string place) => Press(OwnChanges.BackRow, place);
        /// <summary>The list of own changes: the place, what stands now, what the program ships, and the note.</summary>
        public string[] Own => Overlay.Own().Select(own => own.Place + " | " + own.Now + " | " + own.Before + (own.Note == null ? "" : " | " + own.Note)).ToArray();
        /// <summary>A layout step of the window's own.</summary>
        public void Arrange(double ratio) { Model.SetPairArrangement(Model.PairArrangement, ratio); Tracker.Record(); }
    }

    // What the window is told of a run that customises: its number, and what it was. The host has the changes themselves.
    private static readonly string K2C1Run = "{\"run\":7,\"operations\":[{\"op\":\"density\",\"preset\":\"comfortable\",\"version\":1}],\"module\":\"customise\",\"entry\":\"studio\",\"author\":\"own\",\"closure\":\"" + new string('c', 64) + "\",\"source\":\"" + new string('5', 64) + "\",\"policy\":null}";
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
            Sequence(window.Said, new[] { (OverlaySession.SafeModeLine, true) }, "safe mode is not said once");
            Equal(window.Shows, K2C1Shipped, "safe mode uses the solver's file"); Check(window.Overlay.SafeMode, "the window does not know of its safe mode");
            Equal(window.Script(K2C1Dense), OverlaySession.SafeModeLine, "a script's change in safe mode");
            Check(!window.Overlay.Handles(OverlaySession.RetryRow, null), "safe mode has a change to try again"); window.Overlay.SessionChanged();
            // The window's own layout history goes on, and the session's stays where it is.
            window.Arrange(.7); Check(!window.Press(K2C1Undo) && window.Model.PairRatio == .5, "the window's own layout step in safe mode");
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
            "Key C (pointer over Global): Show or hide 600-cell frame → unbound", "panels.mine: changed",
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
        Sequence(window.Steps, new[] { "Opened", "Arrange panes", "Layout preview: studio" }, "Apply is not one step of the layout history: " + string.Join("; ", window.Steps));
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
        window.Arrange(.7); window.Arrange(.4); host.Calls.Clear();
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
        window.Arrange(.3); Check(window.Press(K2C1Redo) && window.Shows == K2C1InStudio, "the session's redo after a step of the window's own");
    }

    private static void K2C2UndoAfterARestart()
    {
        // The change is of an earlier window: this one's layout history knows nothing of it.
        var host = new K2C1Host(K2C1Studio); var window = new K2C1Window(host);
        Check(window.Press(K2C1Undo) && window.Shows == K2C1Shipped && host.File.Digest == '0', "a customisation cannot be undone after a restart: " + window.Shows);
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
        window.Apply(); Equal(window.Layout, "reference"); window.Arrange(.7);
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
        Check(window.Press(K2C1Undo) && host.At == 0 && window.Overlay.Waiting == null, "a waiting change cannot be undone"); Check(window.Cursor == 1 && window.Steps.Length == 2 && window.Model.PairRatio == .7, "the undo of a waiting change steps the window's own history: " + window.Cursor);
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
        Sequence(Taking("solve", null).Changed, new[] { "script", "analyse", "reference", "gallery", "mine" }, "the layouts whose own arrangement is another: " + string.Join(" ", Taking("solve", null).Changed));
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
        window.Arrange(.7); window.Tune(a => a.SetDensity("comfortable")); window.Tune(a => a.SetKnob("blackLevel", a.Family.Knobs["blackLevel"].Default)); window.UseKeySet("left-hand"); window.Tracker.Record(); window.Tune(a => a.HighContrast = true);
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped | Not kept", "keys.left-hand | left-hand | default | Not kept", "theme.density | Comfortable | Compact | Not kept", "theme.contrast | on | off | Cannot be kept yet" }, "the list by hand: " + string.Join("; ", window.Own));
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
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped | Not kept", "theme.density | Comfortable | Compact" }, "after keep: " + string.Join("; ", window.Own)); Equal(window.Steps.Length, 3, "keep is a step of its own"); Equal(window.Model.PairRatio, .7, "keep moves a pane");
        window.Press(OwnChanges.KeepRow, "theme.density"); Equal(window.Notice, OwnChanges.NothingToKeep); window.Press(OwnChanges.KeepRow, "theme.scale"); Equal(window.Notice, "nothing is changed at theme.scale");
        // All that is left, the key set too. The next start has it.
        window.UseKeySet("left-hand"); window.Tracker.Record(); window.Arrange(.65); window.Keep(); Equal(window.Said[^1], ("Kept: 2 changes", false)); Equal(window.Overlay.NotKept.Count, 0);
        int bound = window.Keys.Bindings.Except(new K2C1Window(new K2C1Host()).Keys.Bindings).Count(); Check(bound > 0 && host.File.Keys.Count == bound, "the key set's keys: " + host.File.Keys.Count);
        window = new K2C1Window(host.Reopened()); Equal((window.Look.Density, window.Model.PairRatio, window.KeySet), ("comfortable", .65, "default"));
        Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped", "keys.left-hand | left-hand | default", "theme.density | Comfortable | Compact" }, "the next start: " + string.Join("; ", window.Own));
        // What the file has beside it stays as it is: a tool of the solver's, a layout of theirs.
        host = new K2C1Host(new K2C1Custom('t') { Tools = new[] { "residuals" }, Layouts = new() { ["mine"] = ("Mine", K2C1Stacked) } }); window = new K2C1Window(host); window.Tune(a => a.SetKnob("blackLevel", a.Family.Knobs["blackLevel"].Max)); window.Keep();
        Check(host.File.Tools.Length == 1 && host.File.Layouts.ContainsKey("mine") && host.File.Look.Count == 1, "keep loses an entry of the file: " + host.File.Text);
    }

    private static void K2C2UndoTakesBackWhatWasWritten()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); string before = host.File.Text;
        window.Tune(a => a.SetDensity("comfortable")); window.Keep(); string kept = host.File.Text; Check(kept != before, "nothing is written");
        window.Press(K2C1Undo); Equal(window.Look.Density, "compact"); Equal(host.File.Text, before, "the undo leaves what was written"); Equal(window.Own.Length, 0);
        window.Press(K2C1Redo); Equal((window.Look.Density, host.File.Text), ("comfortable", kept)); Equal(window.Own[0], "theme.density | Comfortable | Compact");
        // Two changes that were kept at once: each undo takes back its own.
        window.Arrange(.7); window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal(host.File.Look.Count, 2);
        window.Press(K2C1Undo); Equal((window.Look.DisplayScale, host.File.Look.Count, host.File.Layouts.Count), (1.0, 1, 1), "the undo of one change"); Equal(window.Overlay.NotKept.Count, 0, "a change that is still kept: " + string.Join("; ", window.Own));
        window.Press(K2C1Undo); Equal((window.Model.PairRatio, host.File.Layouts.Count), (new K2C1Window(new K2C1Host()).Model.PairRatio, 0), "the undo of the other");
        // A roll goes all the way with it, and without the solver's press nothing is written.
        window.Press(K2C1Roll, "3"); Equal((window.Look.DisplayScale, host.File.Look.Count, host.File.Layouts.Count), (1.25, 2, 1), "a roll forth"); window.Press(K2C1Roll, "0"); Equal(host.File.Text, before, "a roll back"); window.Press(K2C1Redo);
        int commits = window.Called("commit"); window.Press(K2C1Undo, solver: false); Equal((window.Look.Density, window.Called("commit")), ("compact", commits), "a script's undo writes"); Sequence(window.Own, new[] { "theme.density | Compact | Compact | Not kept" }, "what the file still has: " + string.Join("; ", window.Own));
        // A knob that is dragged on after keep is another step.
        window = new K2C1Window(host = new K2C1Host()); double low = window.Look.Family.Knobs["blackLevel"].Min, high = window.Look.Family.Knobs["blackLevel"].Max;
        window.Tune(a => a.SetKnob("blackLevel", high)); window.Keep(); window.Tune(a => a.SetKnob("blackLevel", (low + high) / 2)); window.Press(K2C1Undo); Equal(window.Look.Knob("blackLevel"), high); Equal(window.Overlay.NotKept.Count, 0); window.Press(K2C1Undo); Equal(host.File.Text, before, "the drag before keep");
        // Another program has written that place since: it keeps what it has.
        window = new K2C1Window(host = new K2C1Host()); window.Tune(a => a.SetDensity("comfortable")); window.Keep(); host.Foreign(new K2C1Custom('o') { Look = new() { ["density"] = "comfortable", ["scale"] = "1.5" } }); window.Overlay.SessionChanged();
        Equal(window.Look.DisplayScale, 1.5); window.Press(K2C1Undo); Check(host.File.Look.ContainsKey("scale"), "the undo takes back another program's entry: " + host.File.Text);
        // The write fails: the step is made, and the window says why the file has not followed.
        window = new K2C1Window(host = new K2C1Host()); window.Tune(a => a.SetDensity("comfortable")); window.Keep(); host.WriteFails = "the disk is full"; window.Press(K2C1Undo); Equal(window.Look.Density, "compact"); Equal(window.Said[^1], ("the disk is full", true)); Equal(window.Overlay.NotKept.Count, 1);
    }

    private static void K2C2KeptUnderAScriptsChange()
    {
        // A change by hand, then a script's, then keep: the session's undo still finds the file that its step left.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Tune(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); window.Apply(); string dense = host.File.Text;
        window.Keep(); Equal((host.File.Look.Count, window.State), (2, OverlaySession.InUse), "keep over a script's change");
        window.Press(K2C1Undo); Equal((window.Look.Density, window.Look.DisplayScale, host.At), ("compact", 1.25, 0), "the undo of the script's change: " + window.Notice); Sequence(host.File.Look.Keys, new[] { "scale" }, "the file after it: " + host.File.Text); Equal(window.Overlay.NotKept.Count, 0);
        window.Press(K2C1Redo); Equal((window.Look.Density, window.Look.DisplayScale, host.At), ("comfortable", 1.25, 1), "the redo: " + window.Notice); Equal(host.File.Look.Count, 2);
        window.Press(K2C1Undo); window.Press(K2C1Undo); Equal((window.Look.DisplayScale, host.File.Look.Count), (1.0, 0), "the undo of the change by hand: " + host.File.Text); Equal(window.Cursor, 0); Equal(window.Steps.Length, 3, "a write is a step of its own");
        // Written over the script's change, on its own places: undone first.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); window.Frame(); window.Tune(a => a.SetDensity("compact")); window.Keep(); Check(!host.File.Look.ContainsKey("density"), "a script's value that the solver took back is kept: " + host.File.Text);
        window.Press(K2C1Undo); Equal((window.Look.Density, host.File.Text), ("comfortable", K2C1Studio.Text)); window.Press(K2C1Undo); Equal((window.Shows, host.At), (K2C1Shipped, 0));
        // The session refuses its undo: what was written is written again.
        host = new K2C1Host(); window = new K2C1Window(host); window.Tune(a => a.SetDisplayScale(1.25)); window.Script(K2C1Dense); window.Apply(); window.Keep(); string both = host.File.Text;
        window.Press(K2C1Undo, solver: false); Equal(host.File.Text, both, "a refused undo loses what was kept"); Equal(window.Look.DisplayScale, 1.25);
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
        host = new K2C1Host(); window = new K2C1Window(host); window.Arrange(.7); window.Pick("reference"); window.Tracker.Record(); window.UseKeySet("left-hand"); window.Tracker.Record(); host.Calls.Clear();
        window.Back("layouts.solve"); Sequence(window.Own, new[] { "keys.left-hand | left-hand | default | Not kept" }, "a layout that is not in use: " + string.Join("; ", window.Own)); window.Press(K2C1Undo); Equal(window.Own.Length, 2, "its undo"); Equal(window.Layout, "reference"); window.Press(K2C1Redo); Equal(window.Own.Length, 1, "its redo");
        window.Back("keys.left-hand"); Equal((window.KeySet, window.Own.Length), ("default", 0)); window.Press(K2C1Undo); Equal(window.KeySet, "left-hand"); Check(window.Called("commit") == 0, "putting back what was never kept writes: " + string.Join("; ", host.Calls));
        // The layout in use, kept, and another change after it.
        host = new K2C1Host(); window = new K2C1Window(host); double shipped = window.Model.PairRatio; window.Arrange(.7); window.Keep(); window.Tune(a => a.SetDensity("comfortable")); window.Back("layouts.solve"); Equal((window.Model.PairRatio, host.File.Layouts.Count, window.Look.Density), (shipped, 0, "comfortable"));
        window.Press(K2C1Undo); Equal((window.Model.PairRatio, host.File.Layouts.Count), (.7, 1)); Sequence(window.Own, new[] { "layouts.solve | panes rearranged | as shipped", "theme.density | Comfortable | Compact | Not kept" }, "after its undo: " + string.Join("; ", window.Own));
        // Nothing there, and what the file has no place for.
        window.Back("theme.scale"); Equal(window.Notice, "nothing is changed at theme.scale"); window.Press(OwnChanges.BackRow); Equal(window.Notice, OwnChanges.NeedsPlace); window.Tune(a => a.HighContrast = true); window.Back("theme.contrast"); Check(!window.Look.HighContrast, "high contrast is not put back");
    }

    private static void K2C2KeepThatCannotBe()
    {
        // The file cannot be read now: nothing is written over it, and what was never kept goes back all the same.
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Tune(a => a.SetDensity("comfortable")); host.Unreadable = "overlay.json: access is denied"; window.Keep(); Equal(window.Said[^1], (OverlaySession.UnreadableLine, true)); Equal(window.Called("commit"), 0);
        window.Back("theme.density"); Equal(window.Look.Density, "compact");
        // What was kept before stays on the list as kept. It is not put back past the file, and an undo says that the file has not followed.
        host = new K2C1Host(); window = new K2C1Window(host); window.Tune(a => a.SetDensity("comfortable")); window.Keep(); string kept = host.File.Text; host.Unreadable = "overlay.json: access is denied"; window.Overlay.SessionChanged(); Sequence(window.Own, new[] { "theme.density | Comfortable | Compact" }, "a kept change while the file cannot be read: " + string.Join("; ", window.Own));
        window.Back("theme.density"); Equal((window.Look.Density, window.Said[^1]), ("comfortable", (OverlaySession.UnreadableLine, true))); window.Press(K2C1Undo); Equal((window.Look.Density, window.Said[^1]), ("compact", (OverlaySession.UnreadableLine, true))); Equal(window.Overlay.NotKept.Count, 1);
        host.Unreadable = null; window.Press(K2C1Redo); Equal((window.Look.Density, host.File.Text, window.Overlay.NotKept.Count), ("comfortable", kept, 0), "the redo once the file can be read again");
        // The host refuses the write: the change stays, and it is not kept.
        host = new K2C1Host { WriteFails = "the disk is full" }; window = new K2C1Window(host); window.Tune(a => a.SetDensity("comfortable")); window.Keep(); Equal(window.Said[^1], ("the disk is full", true)); Equal((window.Look.Density, window.Overlay.NotKept.Count), ("comfortable", 1));
        // Another program wrote the file meanwhile: keep is over what it has now.
        host = new K2C1Host(); window = new K2C1Window(host); window.Tune(a => a.SetDensity("comfortable")); host.Foreign(new K2C1Custom('o') { Look = new() { ["scale"] = "1.5" } }); window.Keep(); Equal((host.File.Look.Count, window.Look.DisplayScale), (2, 1.5), "keep writes over another program's file: " + host.File.Text);
        // A script's change that waits goes first: the file must stay as its step found it.
        host = new K2C1Host { WriteFails = "the disk is full" }; window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply(); host.WriteFails = null; window.Tune(a => a.SetDisplayScale(1.25)); int commits = window.Called("commit"); window.Keep();
        Check(window.Notice.StartsWith("studio is not in use yet") && window.Called("commit") == commits && window.Overlay.Waiting != null, "keep takes a waiting change's way: " + window.Notice);
        // The host keeps one of the keys: the window says so, and it cannot be kept.
        host = new K2C1Host(); window = new K2C1Window(host); window.UseKeySet("left-hand"); window.Tracker.Record(); host.Dropped = "[{\"place\":\"keymap[0]\",\"code\":\"kept-key\",\"message\":\"it stays with another row\"}]"; window.Keep();
        Check(window.Warned && window.Notice.Contains("not in use: keymap[0]: it stays with another row"), "a key that the host keeps: " + window.Notice); Equal(window.Own[0], "keys.left-hand | left-hand | default | Cannot be kept: it stays with another row"); Equal(window.Overlay.NotKept.Count, 0);
        // A script's prepared change is over: the host holds one preview.
        host = new K2C1Host(); window = new K2C1Window(host); window.Script(K2C1Studio); window.Tune(a => a.SetDisplayScale(1.25)); window.Keep(); Equal(window.Previews!.Current, null, "a preview that the host no longer holds");
        // In safe mode there is no list, and nothing to keep.
        window = new K2C1Window(new K2C1Host(K2C1Studio), safeMode: true); window.Tune(a => a.SetDensity("comfortable")); Equal((window.Own.Length, window.Press(OwnChanges.KeepRow)), (0, false));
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
        var host = new K2C1Host(K2C1Studio); string file = host.File.Text; var window = new K2C1Window(host, safeMode: true); Equal(window.Shows, K2C1Shipped); Check(window.Said.Any(line => line.Text == OverlaySession.SafeModeLine), "safe mode is not said"); Check(window.Overlay.SafeMode, "no standing sign of it");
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
