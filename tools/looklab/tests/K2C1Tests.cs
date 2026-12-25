using System;
using System.Collections.Generic;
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
        ("K2C1SafeModeAsksNothing", K2C1SafeModeAsksNothing),
        ("K2C2PreviewSaysWhatApplyChanges", K2C2PreviewSaysWhatApplyChanges),
        ("K2C2EveryPlaceAndStoredEntryIsSaid", K2C2EveryPlaceAndStoredEntryIsSaid),
        ("K2C2LowContrastOfTheChangeAlone", K2C2LowContrastOfTheChangeAlone),
        ("K2C2ApplyIsTheSolversPress", K2C2ApplyIsTheSolversPress),
        ("K2C2CommitByCodeNeverBySentence", K2C2CommitByCodeNeverBySentence),
        ("K2C2OnePreviewAtATime", K2C2OnePreviewAtATime),
        ("K2C2UndoRedoAndRollReachTheSession", K2C2UndoRedoAndRollReachTheSession),
        ("K2C2UndoAfterARestart", K2C2UndoAfterARestart),
        ("K2C2ChangeThatOnlyShowsALayout", K2C2ChangeThatOnlyShowsALayout),
        ("K2C2WaitingChangeIsTriedAgainOnlyByTheSolver", K2C2WaitingChangeIsTriedAgainOnlyByTheSolver),
        ("K2C2WaitingUndo", K2C2WaitingUndo),
        ("K2C2UnknownFateOffersNoRetry", K2C2UnknownFateOffersNoRetry),
        ("K2C2LayoutsTakenOver", K2C2LayoutsTakenOver),
        ("K2C2LookKeepsTheSolversOwn", K2C2LookKeepsTheSolversOwn),
    };

    /// <summary>The solver's customisations at one time: what the file sets over the product, and the layout in use.</summary>
    private sealed record K2C1Custom(char Digest)
    {
        public Dictionary<string, string> Look { get; init; } = new();
        // The global keys: the row on each, or "" where the key is let go.
        public Dictionary<string, string> Keys { get; init; } = new();
        public Dictionary<string, (string Name, string Arrangement)> Layouts { get; init; } = new();
        public string Shown { get; init; } = "solve";
    }

    /// <summary>The host's overlay, and the session behind the gate. Each change is one step of the session's layout history,
    /// and the file follows it, unless a test breaks the write.</summary>
    private sealed class K2C1Host : IOverlayHost, ISessionHost
    {
        public const string Nonsense = "zzz qqq";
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
        // What a test breaks: a call that is refused, or answered otherwise; the write of the file; the journal's fate; a
        // commit; and what comes just before the next command.
        public readonly Dictionary<string, string> Refuses = new(), Answers = new();
        public string? Line, WriteFails, FateUnknown;
        public (string Code, bool Published, string Recorded)? CommitFails;
        public bool Safe;
        public Action? KeyOnItsWay;
        public SessionFeed? Feed;
        private readonly List<string> receipts = new();
        private readonly SortedDictionary<string, JsonNode> keys = new(StringComparer.Ordinal);
        private WorkspaceSet? layouts;
        private int sequence;
        private ulong previews;
        private (ulong Id, K2C1Custom After, bool Retry)? held;
        // The history's last step: its way, the layout that it shows, and whether the file has still to follow it.
        private string way = "change", answer = "", error = "";
        private string? shows;
        private bool follows;

        public K2C1Host(K2C1Custom? earlier = null) { if (earlier != null) { Steps.Add(earlier); At = 1; } File = Steps[At]; }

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

        int IOverlayHost.Open(string folder, bool safeMode) { Calls.Add(safeMode ? "open safe" : "open"); (Folder, Safe) = (folder, Safe || safeMode); return Tell("open", Standing); }
        int IOverlayHost.State() { Calls.Add("state"); return Tell("state", Standing); }

        int IOverlayHost.Lay(string product)
        {
            Calls.Add("lay"); Product = product;
            JsonNode shipped = JsonNode.Parse(product)!;
            layouts = K2C1Layouts((JsonArray)shipped["layouts"]!.DeepClone());
            foreach (JsonNode? binding in shipped["keymap"]!.AsArray()) keys["keymap." + binding!["context"] + "." + binding["key"]] = binding;
            return Tell("lay", () => Laid(null));
        }

        int IOverlayHost.Preview(string request, out ulong id)
        {
            Calls.Add("preview"); (Request, id) = (request, 0);
            bool retry = JsonNode.Parse(request)!["retry"] != null; ulong number = previews + 1;
            if (!retry && Waits) return Fail("a change in this session's history is not in your customisations yet; apply it again or undo it first");
            K2C1Custom after = retry ? Steps[At] : Asked!;
            int code = Tell("preview", () =>
            {
                (previews, held) = (number, (number, after, retry));
                JsonArray changes = Changes(File, after);
                foreach (JsonNode? more in JsonNode.Parse(Extra)!.AsArray()) changes.Add(more!.DeepClone());
                var json = new JsonObject { ["version"] = 1, ["id"] = number, ["digest"] = Digest(after), ["changes"] = changes, ["stored"] = JsonNode.Parse(Stored), ["look"] = Texts(after.Look), ["dropped"] = JsonNode.Parse(Dropped) };
                return Showing(json, retry ? shows : after.Shown == Steps[At].Shown ? null : after.Shown);
            });
            if (code == OverlaySession.Ok) id = number;
            return code;
        }

        int IOverlayHost.Commit(ulong id)
        {
            Calls.Add("commit " + id);
            if (held is not { } shown || shown.Id != id) return Failed("stale", false, "no");
            if (CommitFails is { Published: false } refusal)
            {
                if (refusal.Code != "not-recorded") held = null;
                return Failed(refusal.Code, false, refusal.Recorded);
            }
            held = null;
            if (!shown.Retry)
            {
                shows = shown.After.Shown == Steps[At].Shown ? null : shown.After.Shown;
                Steps.RemoveRange(At + 1, Steps.Count - At - 1); Steps.Add(shown.After); At++;
                way = "change"; Receipt("work.layout.set", "step");
            }
            if (WriteFails != null) return Failed("not-written", false, "pending");
            File = Steps[At];
            return CommitFails is { } late ? Failed(late.Code, true, late.Recorded) : Tell("commit", () => Laid(shows));
        }

        // A commit that does not simply succeed: its sentence says nothing that the window could go by.
        private int Failed(string code, bool published, string recorded)
        {
            JsonObject json = published ? Laid(shows) : new JsonObject { ["version"] = 1 };
            (json["code"], json["published"], json["recorded"], json["message"]) = (code, published, recorded, Nonsense + " " + code);
            Fail(Nonsense + " " + code); answer = Answers.GetValueOrDefault("commit") ?? json.ToJsonString();
            return 4;
        }

        private bool Waits => File.Digest != Steps[At].Digest;

        // m6h_overlay_state also publishes a step back or forth, and tells the window once what it has put in force.
        private JsonObject Standing()
        {
            JsonObject? applied = null, pending = null; string? recorded = null, reason = null, fault = null, line = Safe ? null : Line;
            Line = null;
            if (!Safe && layouts != null && Steps.Count > 1)
            {
                recorded = "published";
                if (follows && WriteFails == null) { File = Steps[At]; applied = Laid(shows); }
                if (Waits)
                {
                    (recorded, reason, fault) = ("pending", WriteFails, follows ? Nonsense + " fault" : null);
                    pending = Showing(new JsonObject { ["name"] = "studio", ["source"] = "customise", ["step"] = way, ["changes"] = Changes(File, Steps[At]), ["stored"] = new JsonArray() }, shows);
                }
                follows = false;
                if (FateUnknown != null) (recorded, reason, pending) = ("unknown", FateUnknown, null);
            }
            return new JsonObject
            {
                ["version"] = 1, ["safe_mode"] = Safe, ["file"] = Safe ? "safe-mode" : line != null ? "set-aside" : "used", ["line"] = line, ["overlay"] = new JsonObject(), ["digest"] = layouts == null ? null : Digest(File),
                ["kernel"] = new JsonObject { ["state"] = "unlisted", ["part"] = null }, ["recorded"] = recorded, ["reason"] = reason, ["pending"] = pending, ["fault"] = fault, ["applied"] = applied,
            };
        }

        private static string Digest(K2C1Custom of) => new(of.Digest, 64);
        private static JsonObject Texts(Dictionary<string, string> texts) => new(texts.Select(text => KeyValuePair.Create(text.Key, (JsonNode?)text.Value)));
        private static JsonObject Bound(string key, string command) => new() { ["key"] = key, ["context"] = "global", ["command"] = command };
        private static JsonObject Showing(JsonObject json, string? layout) { if (layout != null) json["layout"] = layout; return json; }
        private IEnumerable<JsonObject> Layouts(K2C1Custom of) => layouts!.Order.Union(of.Layouts.Keys).Select(id =>
            K2C1Layout(id, of.Layouts.TryGetValue(id, out var own) ? own.Name : layouts.Names[id], own.Arrangement ?? layouts.Stored[id]));

        private JsonObject Laid(string? show) => Showing(new JsonObject
        {
            ["version"] = 1, ["digest"] = Digest(File),
            ["layouts"] = new JsonObject { ["format"] = "magic600-design-workspaces", ["version"] = 1, ["workspaces"] = new JsonArray(Layouts(File).ToArray()) },
            ["keymap"] = new JsonObject { ["format"] = "magic600-design-keymap", ["version"] = 1, ["radials"] = new JsonObject(), ["bindings"] = new JsonArray(File.Keys.Select(key => Bound(key.Key, key.Value)).ToArray()) },
            ["look"] = Texts(File.Look), ["dropped"] = JsonNode.Parse(Dropped),
        }, show);

        // c600_overlay::changes: every place in force that is another one after, the shipped keys among them.
        private JsonArray Changes(K2C1Custom before, K2C1Custom after)
        {
            SortedDictionary<string, JsonNode> Places(K2C1Custom of)
            {
                var places = new SortedDictionary<string, JsonNode>(keys, StringComparer.Ordinal);
                foreach (JsonObject layout in Layouts(of)) places["layouts." + layout["id"]] = layout;
                places["layouts.#order"] = new JsonArray(Layouts(of).Select(layout => layout["id"]!.DeepClone()).ToArray());
                foreach (var (key, command) in of.Keys)
                    if (command == "") places.Remove("keymap.global." + key);
                    else places["keymap.global." + key] = places["router[0].Global." + key] = Bound(key, command);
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
            string was = Steps[At].Shown; At += by;
            (way, shows, follows) = (by < 0 ? "undo" : "redo", Steps[At].Shown == was ? null : Steps[At].Shown, true);
            Receipt(by < 0 ? OverlaySession.UndoRow : OverlaySession.RedoRow, way);
        }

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
            foreach (var (side, panel) in new[] { (DockSide.Left, "library"), (DockSide.Left, "scripts"), (DockSide.Right, "history"), (DockSide.Right, "inspector"), (DockSide.Bottom, "problems") }) Model.AddDockPanel(side, panel);
            if (Overlay.Lay(Layouts, keys, registry, Look) is { } laid) { (keys, Layouts) = (laid.Keys, laid.Layouts); Look.Restore(Overlay.Look); }
            Model.Apply(Layouts.Stored[Layout]);
            Previews = previews ? new LayoutPreviews(Model) { Rest = () => Layout + Look.Density } : null;
            Func<IReadOnlyList<string>> state = () => new[] { Look.Store(), Layout, Model.Store(), "off", "", "" };
            Action<IReadOnlyList<string>> put = parts => { Look.Restore(parts[0]); Layout = parts[1]; Model.Apply(parts[2]); };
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
        // ChromeFrame.TakeWorkspaces, on the models.
        public void TakeLayouts(WorkspaceSet next, string? show)
        {
            (IReadOnlyList<string> changed, string shown) = LayoutPreviews.Taking(Model, Layouts, next, Layout, show);
            Layouts = next;
            if (shown != Layout || changed.Contains(shown)) { Layout = shown; Model.Apply(next.Stored[shown]); }
        }
        public void TakeKeys(Keymap taken) => keys = taken;
        public void TakeLook(string stored) => Look.Restore(stored);
        public void SettleKeys() => ((ISessionHost)Host).SettleKeys();
        public void TakeReceipts() => Host.Read();
        public SentCall Send(string row, string args, UserEvent? asked) => gate.Send(row, args, asked);
        public void Say(string text, bool warns) => Said.Add((text, warns));
        public void Unsay() { if (LayoutPreviews.IsApplied(Notice)) Said.Add(("", false)); }

        /// <summary>The layout in use, the row on F8, the theme and the density.</summary>
        public string Shows => Layout + " | " + (Row("F8") ?? "-") + " | " + Look.Theme + " | " + Look.Density;
        public string? Row(string key) => keys.Resolve(key, new[] { "global" })?.Command;
        public int Called(string call) => Host.Calls.Count(c => c.Split(' ')[0] == call);
        public int Cursor => Tracker.Layout.Cursor;
        public string[] Steps => Tracker.Layout.Steps.Select(step => step.Name).ToArray();
        public string[] Lines => Previews!.Current!.Changes.Select(LayoutPreviews.ChangeLine).ToArray();

        /// <summary>ShellChrome.ExecuteAt: the overlay's row, its reason first, else the window's own. Whether it was the overlay's.</summary>
        public bool Press(string row, string? argument = null, bool solver = true)
        {
            if (!Overlay.Handles(row, argument)) { if (LayoutTracker.Handles(row)) Tracker.Execute(row, argument); return false; }
            if (Overlay.Unavailable(row, argument) is { } why) Say(why, true); else Overlay.Execute(row, argument, solver ? UserEvent.Click("test") : null);
            return true;
        }
        public bool Apply(bool solver = true) => Press(LayoutPreviews.ApplyRow, LayoutPreviews.Argument + Previews!.Current?.Id, solver);
        public string Script(K2C1Custom asked) { Host.Asked = asked; return Overlay.Prepare(K2C1Run); }
        /// <summary>A layout step of the window's own.</summary>
        public void Arrange(double ratio) { Model.SetPairArrangement(Model.PairArrangement, ratio); Tracker.Record(); }
    }

    // What the editor's run record says of a customisation: the host reads the whole of it.
    private static readonly string K2C1Run = "{\"operations\":[{\"op\":\"density\",\"preset\":\"comfortable\",\"version\":1}],\"module\":\"customise\",\"entry\":\"studio\",\"author\":\"own\",\"closure\":\"" + new string('c', 64) + "\",\"source\":\"" + new string('5', 64) + "\",\"policy\":null}";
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
        Equal(host.Request, "{\"customisation\":" + K2C1Run + ",\"layout\":\"solve\"}", "the host does not get the run's whole record with the layout in use");
        Equal((held.Id, held.Name, held.Source, held.Overlay), ("customise.studio", "studio", "script", (ulong?)1), "the preview's names and the host's number");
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
        Equal(host.Calls[^1], "commit 2", "the host commits another preview than the one shown"); Equal(window.Shows, K2C1InStudio, "Apply does not put everything in force");
        Check(K2C1Same(window.Model.Store(), K2C1Stacked), "Apply shows another arrangement"); Equal(window.Previews.Current, null, "a spent preview stays");
        Sequence(window.Steps, new[] { "Opened", "Arrange panes", "Layout preview: studio" }, "Apply is not one step of the layout history: " + string.Join("; ", window.Steps));
        Equal(window.Said[^1], ("Applied the layout studio", false));
    }

    private static void K2C2CommitByCodeNeverBySentence()
    {
        // The host's seven codes with what each says of the file and of the session; whether the preview stays, whether the
        // window takes the change over, and whether it asks how things stand.
        foreach (var (code, published, recorded, stays, asks) in new[]
        {
            ("not-synced", true, "yes", false, false), ("not-synced", true, "no", false, false), ("not-recorded", false, "no", true, false), ("not-written", false, "no", false, false), ("not-written", false, "pending", false, true),
            ("stale", false, "no", false, false), ("stale", false, "pending", false, true), ("behind", false, "no", false, true), ("unknown", false, "unknown", false, true), ("unknown", false, "no", false, true), ("refused", false, "no", false, false),
        })
        {
            string of = code + ", recorded " + recorded; var host = new K2C1Host(); var window = new K2C1Window(host);
            window.Script(K2C1Studio); host.CommitFails = (code, published, recorded); int states = window.Called("state"); window.Apply();
            Equal(window.Said[^1], (K2C1Host.Nonsense + " " + code, true), of + ": the host's line"); Equal(window.Previews!.Current != null, stays, of + ": the preview stays");
            Equal(window.Shows, published ? K2C1InStudio : K2C1Shipped, of + ": what is in force"); Equal(window.Called("state") - states, asks ? 1 : 0, of + ": the state is asked for");
            if (!stays) continue;
            // The journal takes it at the next press.
            host.CommitFails = null; window.Apply(); Equal(host.Calls[^1], "commit 1"); Equal(window.Shows, K2C1InStudio, of + ": another press");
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

    private static void K2C2OnePreviewAtATime()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); LayoutPreviews previews = window.Previews!;
        void Local() => previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement("stacked", .5));
        window.Script(K2C1Studio); window.Script(K2C1Dense); Equal(previews.Current!.Overlay, 2ul); window.Apply(); Equal(host.Calls[^1], "commit 2", "a replaced preview is committed");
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
        window.Press(K2C1Undo); Equal(new K2C1Window(host).Shows, K2C1Shipped, "an undone customisation comes back at the next start");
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
        const string retry = OverlaySession.RetryRow, waits = "The change studio is in this session's history, but not in your customisations yet: the disk is full; run Apply waiting change or Undo layout change";
        var host = new K2C1Host(); var window = new K2C1Window(host);
        Check(window.Press(retry) && window.Notice == OverlaySession.NoneWaits, "the retry row with nothing to try again: " + window.Notice);
        host.WriteFails = "the disk is full"; window.Script(K2C1Studio); window.Apply();
        Equal(window.Said[^1], (waits, true), "a change that waits is not named"); Check(window.Shows == K2C1Shipped && window.Steps.Length == 1, "a change that waits is in force here");
        Check(window.Feed.Console.Console.Any(line => line.Contains("Theme: Graphite → Paper")), "the Console does not say what waits");
        // Nothing tries again by itself, not with another session either, and the host takes no other change.
        host.WriteFails = null; host.Calls.Clear(); window.Overlay.SessionChanged(); Sequence(host.Calls, new[] { "state" }, "the window tries again by itself: " + string.Join(" ", host.Calls));
        Check(window.Script(K2C1Dense).StartsWith("a change in this session's history") && window.Previews!.Current == null, "another change over one that waits: " + window.Notice);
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
        const string waits = "The undo of studio is in this session's history, but not in your customisations yet: the disk is full; run Apply waiting change or Redo layout change";
        foreach (bool again in new[] { true, false })
        {
            var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio); window.Apply();
            host.WriteFails = "the disk is full"; window.Press(K2C1Undo);
            Check(window.Notice == waits && window.Shows == K2C1InStudio && window.Cursor == 1 && host.At == 0, "an undo that waits: " + window.Notice); host.WriteFails = null;
            // Tried again it is that step back, no new one; and the redo takes it back, with nothing to move here.
            if (again) { window.Press(OverlaySession.RetryRow); window.Apply(); } else window.Press(K2C1Redo);
            Equal((window.Shows, window.Cursor, window.Steps.Length), again ? (K2C1Shipped, 0, 2) : (K2C1InStudio, 1, 2), "an undo that waited"); Equal(window.Overlay.Waiting, null);
        }
    }

    private static void K2C2UnknownFateOffersNoRetry()
    {
        var host = new K2C1Host(); var window = new K2C1Window(host); window.Script(K2C1Studio);
        host.CommitFails = ("unknown", false, "unknown"); host.Steps.Add(K2C1Studio); host.FateUnknown = "it is not known whether the last change was recorded; open the session again"; window.Apply();
        Equal(window.Said[^1], (host.FateUnknown, true), "the state's reason is not said"); Equal(window.Overlay.Waiting, null);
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
