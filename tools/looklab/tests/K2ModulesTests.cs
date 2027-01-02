using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 gap 26w: the solver's own copies of the program's modules in the window (Chrome/Model/OwnModules.cs), and the small repairs of the
// editor's panel. What needs Godot is read from its source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ModulesTests() => new Action[]
    {
        K2ModulesTheLineCountsMistakes, K2ModulesAKeyIsNamedAsOnItsCap, K2ModulesSearchOffersBothNewDocuments, K2ModulesASelectedRowIsReadUnderThePointer,
        K2ModulesThePanelHasButtonsAndALineThatStays,
        K2ModulesTheListSaysWhatStands, K2ModulesSafeModeOffersNothing, K2ModulesAnAnswerIsTakenByItsNumber, K2ModulesAnotherSessionGetsNoText, K2ModulesACopysTextIsOpened,
        K2ModulesUseSendsWhatTheRowShows, K2ModulesAChangeWaitsForApply, K2ModulesKeepChecksSavesAndKeeps, K2ModulesARefusedKeepLosesNothing, K2ModulesOnlyTheSolversHand,
        K2ModulesTheExamplesAreOfTheOpenPuzzle, K2ModulesAnExampleIsTheSolversOwnScript, K2ModulesARefusedCheckNamesEveryCommand,
    }.Select(run => (run.Method.Name, run));

    private const string K2ModulesPanel = "renderer/shell/project/Editor/EditorPanel.cs";

    // C 6: how many mistakes, and until a command ran the key that runs one.
    private static void K2ModulesTheLineCountsMistakes()
    {
        Equal(EditorWords.Of("refused", 1, "", false), "1 mistake"); Equal(EditorWords.Of("refused", 3, "", true), "3 mistakes"); Equal(EditorWords.Of("refused", 0, "", true), "refused", "a refusal without a place");
        Equal(EditorWords.Of("checked", 0, "words.once", true), "no mistakes; Check makes words.once a candidate");
        // A stage is no program: no candidate is promised, and no run (RPI.68, RPI.73).
        foreach (bool ran in new[] { false, true })
            Equal(EditorWords.Of("checked", 0, "ball.main", ran, "map"), "no mistakes; a map for your own 3D view, not a program to activate");
        Equal(EditorWords.Of("refused", 2, "ball.main", true, "colour"), "2 mistakes");
        Equal(EditorWords.Of("checked", 0, "words.once", false), "no mistakes; Check makes words.once a candidate. Once it is active, Ctrl+Enter runs the command at the cursor");
        Equal(EditorWords.RunKey, "Ctrl+Enter runs the command at the cursor");
        foreach (string empty in new[] { "", "\n \t\n", "# to do", "# one\n\n  # two # three\n", new string('#', 200_000) }) Check(EditorWords.IsEmpty(empty), "something to run: " + empty[..Math.Min(empty.Length, 20)]);
        foreach (string some in new[] { "module a requires [];", "# one\nm", "\"# no comment\"" }) Check(!EditorWords.IsEmpty(some), "nothing to run: " + some);
        string found = Repo(K2ModulesPanel).Split("private void Diagnosed(string diagnosis)")[1].Split("private void Late()")[0];
        K2P4InOrder(found, "a text without anything to run", "EditorWords.IsEmpty(_ask!.Text)", "GetProperty(\"diagnostics\").EnumerateArray().Where(_ => !empty)", "Say(empty ? EditorWords.Empty : EditorWords.Of(");
    }

    // C 5: the other way round of ShellChrome.PhysicalChord, for every key that the host has a name for (KeyChord.cs).
    private static void K2ModulesAKeyIsNamedAsOnItsCap()
    {
        foreach (var (host, cap) in new[] { ("Ctrl+Shift+KeyR", "Ctrl+Shift+R"), ("KeyL", "L"), ("Digit5", "5"), ("Ctrl+Digit0", "Ctrl+0"), ("ArrowUp", "Up"), ("Shift+ArrowLeft", "Shift+Left"), ("F5", "F5"), ("Ctrl+Enter", "Ctrl+Enter"),
            ("Minus", "Minus"), ("Space", "Space"), ("", "") }) Equal(Keymap.CapName(host), cap, host);
        foreach (Match code in Regex.Matches(Repo("renderer/shell/project/KeyChord.cs"), "=> \"(\\w+)\"")) Check(!Regex.IsMatch(Keymap.CapName(code.Groups[1].Value), "^(Key|Digit|Arrow)"), "a key's code is shown: " + code.Groups[1].Value);
        string panel = Repo(K2ModulesPanel); Check(panel.Contains("public const string Key = \"Ctrl+Shift+KeyR\";", StringComparison.Ordinal), "the host's form is another");
        Check(panel.Contains("Keymap.CapName(", StringComparison.Ordinal), "the panel shows the host's name of a key");
    }

    // C 4: "New Document" needs a word, so the live window lists both of them, and one press runs either.
    private static void K2ModulesSearchOffersBothNewDocuments()
    {
        PaletteModel model = D03RunFixPalette(true); model.Forms = LiveArguments.Form; const string row = "file.document.new"; string label = model.Label(row);
        foreach (string query in new[] { label, "new doc", row }) Sequence(model.Find(query).Where(one => one.Command == row).Select(one => (one.Argument, one.Label)), new (string?, string)[] { ("log", label + ": Log"), ("script", label + ": Script"), ("notebook", label + ": Notebook"), ("note", label + ": Note") }, query);
        Equal(model.Find("new doc script").First().Id, row + "|script"); Check(model.Find(label).All(one => !model.Lacks(one)), "a press asks for the word once more");
        Equal((model.Find("> " + row + " script").Single().Argument, model.Lacking("> " + row)?.Command), ("script", row), "typed whole, and with no word"); Check(model.Needs(row, null).EndsWith("it needs log, script, notebook or note, as in " + row + "(\"notebook\");", StringComparison.Ordinal), model.Needs(row, null));
        model.Forms = SampleArguments.Form; Equal(model.Find(label).Single().Id, row + "|", "the sample's list");
    }

    // C 3: the engine draws a row that is selected and under the pointer with a style and a colour of its own. The theme has to give both.
    private static void K2ModulesASelectedRowIsReadUnderThePointer()
    {
        string lists = Repo("tools/looklab/app/Chrome/Ui/ChromeTheme.cs").Split("foreach (string type in new[] { \"Tree\", \"ItemList\" })")[1].Split("\n        }")[0];
        foreach (string name in new[] { "hovered_selected", "hovered_selected_focus", "font_hovered_color", "font_hovered_selected_color" }) Check(lists.Contains('"' + name + '"', StringComparison.Ordinal), "the engine's own " + name + " is drawn");
        foreach (ThemeFamily theme in Themes()) foreach (bool high in new[] { false, true })
        {
            var tokens = new TokenSet(Design, theme, Design.ShippedDensity, 1, null, null, high); double Read(string on, string under) => Oklch.Contrast(tokens.Colour(on), tokens.Colour(under));
            Check(Read("selection.text", "selection.background") >= 4.5, $"{theme.Id}, high {high}: a selected row"); Check(Read("text", "control.hover") >= 4.5, $"{theme.Id}, high {high}: a row under the pointer");
        }
    }

    // C 1, 2 and 6, and never 8: one press runs one command, the line has a place of its own height, and Check starts nothing.
    private static void K2ModulesThePanelHasButtonsAndALineThatStays()
    {
        string panel = Repo(K2ModulesPanel); static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0].Split("\n    }\r\n")[0];
        foreach (string gone in new[] { "\"Invoke\"", "_palette", "ItemActivated", " diagnostics\"" }) Check(!panel.Contains(gone, StringComparison.Ordinal), "still there: " + gone);
        K2P4InOrder(panel, "the buttons", "Press(\"Check\", Check", "Press(\"Activate\", Activate"); K2P4InOrder(Body(panel, "private void RefreshPalette()"), "the session's commands", "language_defined", "Keymap.CapName(", "() => Invoke(row)");
        K2P4InOrder(Body(panel, "private void Hold()"), "the line's height", "GetLineHeight()", "CustomMinimumSize"); K2P4InOrder(panel, "the line", "MaxLinesVisible = Lines", "TextOverrunBehavior"); Check(Body(panel, "internal void Say(string text)").Contains("_status.TooltipText", StringComparison.Ordinal), "the whole sentence is nowhere");
        Check(!Regex.IsMatch(Body(panel, "private void Check()"), @"Activate\(|Invoke\(|SetProgram"), "Check does more");
        K2P4InOrder(Body(panel, "private void Diagnosed(string diagnosis)"), "the first mistake", "_first.Visible = ", "EditorWords.Of("); Check(panel.Contains("Press(EditorWords.First, () => GoTo(_places.FindIndex(", StringComparison.Ordinal), "the press leads nowhere");
        K2P4InOrder(Body(panel, "private void Activate()"), "until a command ran", "activated: ", "EditorWords.RunKey");
    }

    // ----- the list of the modules -----

    private static string K2ModulesDigest(char of) => new(of, 64);
    private const string K2ModulesOld = "words has another text in this version";

    // What m6h_overlay_copies answers to a list (overlay/copies.rs, list): words has a copy in use, an old one and an unused one; pick has an
    // entry whose copy is gone; two files do not read.
    private static string K2ModulesList(string more = "", bool safe = false) => """{"version":1,"safe_mode":SAFE,"modules":["pick","words"],"entries":["""
        .Replace("SAFE", safe ? "true" : "false") + $$"""{"replaces":"words","module":"words_2","digest":"{{K2ModulesDigest('a')}}","in_use":true,"reason":null},{"replaces":"pick","module":"pick_2","digest":"{{K2ModulesDigest('e')}}","in_use":false,"reason":"it is not there"}"""
        + "],\"copies\":[" + string.Join(",", K2ModulesCopy('a', "whole", "words_2", used: true), K2ModulesCopy('b', "whole", "words_3", old: true), K2ModulesCopy('c', "whole", "words_4", line: "words_2"), K2ModulesCopy('d', "damaged", null),
            K2ModulesCopy('f', "set-aside", null, name: "archive.json.damaged-1")) + more + "],\"told\":[]}";
    private static string K2ModulesCopy(char digest, string state, string? module, bool used = false, bool old = false, string? line = null, string? name = null) => JsonSerializer.Serialize(new Dictionary<string, object?>
    {
        ["name"] = name ?? K2ModulesDigest(digest), ["state"] = state, ["module"] = module, ["replaces"] = module == null ? null : "words", ["line"] = module == null ? Array.Empty<string>() : new[] { line, "words" }.OfType<string>().ToArray(),
        ["outdated"] = old, ["in_use"] = used, ["reason"] = old ? K2ModulesOld : module == null ? "its text is not the one that was kept" : null,
    });
    private static ModuleList K2ModulesRead(string answer) { using JsonDocument told = JsonDocument.Parse(answer); return ModuleList.Of(told.RootElement); }

    // The window and the host's numbered answers (overlay.rs, m6h_overlay_copies): one request is worked on, the others wait, and a newer list
    // takes the place of one that waits.
    private sealed class K2ModulesDesk : IModulesWindow
    {
        public readonly List<string> Asked = new(), Fresh = new(), Own = new(), Prepared = new(), Said = new();
        public readonly ModuleDesk Desk;
        private readonly List<(int Number, string Request)> waits = new();
        private readonly Queue<string> done = new();
        private int last;
        public int Takes;
        public string? Opening { get; set; } = "1";
        public string? Script { get; set; }
        public IReadOnlyList<(string Name, string Text)> Scripts { get; set; } = Array.Empty<(string, string)>();
        public string? NotFresh, NotSaved, Refuses;
        public int Saves;
        public Action? Saving;
        public K2ModulesDesk() => Desk = new ModuleDesk(this);
        public (string? Answer, string? Why) Ask(string request)
        {
            if (request == "{\"do\":\"take\"}") { Takes++; bool more = done.Count > 1 || waits.Count > 0; return (done.Count > 0 ? done.Dequeue().Replace("MORE", more ? "true" : "false") : K2ModulesAnswer("null", null, null, waits.Count > 0), null); }
            if (Refuses is { } why) return (null, why);
            if (request == "{\"do\":\"list\"}" && waits.FindIndex(1.CompareTo(waits.Count) < 0 ? 1 : waits.Count, one => one.Request == request) is >= 0 and var at) waits.RemoveAt(at);
            Asked.Add(request); waits.Add((++last, request)); return ("{\"version\":1,\"number\":" + last + "}", null);
        }
        private static string K2ModulesAnswer(string number, string? answer, string? refused, bool? more) =>
            "{\"version\":1,\"number\":" + number + ",\"answer\":" + (answer ?? "null") + ",\"refused\":" + JsonSerializer.Serialize(refused) + ",\"waits\":" + (more == null ? "MORE" : more == true ? "true" : "false") + "}";
        public string Works => waits.Count == 0 ? "" : JsonDocument.Parse(waits[0].Request).RootElement.GetProperty("do").GetString()!;
        // The host is done with the request that it works on, and the window takes one step.
        public void Done(string? answer, string? refused = null, bool step = true) { done.Enqueue(K2ModulesAnswer(waits[0].Number.ToString(), answer, refused, null)); waits.RemoveAt(0); if (step) Desk.Step(); }
        public void Foreign(string answer) => done.Enqueue(K2ModulesAnswer("977", answer, null, null));
        string? IModulesWindow.Fresh(string text) { if (NotFresh == null) Fresh.Add(text); return NotFresh; }
        string? IModulesWindow.Own(string text) { if (NotFresh == null) Own.Add(text); return NotFresh; }
        public void Save(Action<string?> then) { Saves++; Saving?.Invoke(); then(NotSaved); }
        public void Prepare(string request, string name, IReadOnlyList<string> scripts) => Prepared.Add(request + " " + name + " [" + string.Join(", ", scripts) + "]");
        public void Say(string words, bool warns) => Said.Add((warns ? "! " : "") + words);
        // K2 P7.38 to P7.41: the sheet that stands, its yes, and the texts whose drawings went.
        public ConsentAsk? Sheet; public Action? Agrees; public readonly List<string> Gone = new();
        public void Consents(ConsentAsk ask, Action agrees) => (Sheet, Agrees) = (ask, agrees);
        public void Withdrawn(string digest) => Gone.Add(digest);
        public ModulePress Find(string line, string word) => Desk.List!.Lines.First(one => one.Name.StartsWith(line, StringComparison.Ordinal)).Presses.Single(press => press.Word == word);
        public static K2ModulesDesk Open(string? answer = null) { var window = new K2ModulesDesk(); window.Desk.Look(); window.Done(answer ?? K2ModulesList()); return window; }
    }

    private static string K2ModulesText(string module, string text) => JsonSerializer.Serialize(new { version = 1, module, digest = K2ModulesDigest('9'), replaces = "words", line = new[] { "words" }, text, told = Array.Empty<string>() });

    // B 1 and 2: each module with what stands in its place, the copies under it with their state in words, and what may be pressed.
    private static void K2ModulesTheListSaysWhatStands()
    {
        ModuleList list = K2ModulesRead(K2ModulesList()); string a = K2ModulesDigest('a')[..12], b = K2ModulesDigest('b')[..12];
        Sequence(list.Lines.Select(line => (line.Under ? "  " : "") + line.Name + " | " + line.Stands + " | " + string.Join(" ", line.Presses.Select(press => press.Word))), new[]
        {
            "pick | built-in; pick_2 cannot be used | Copy Built-in", $"words | your words_2 ({a}) | Copy Built-in", $"  words_2 ({a}) | in use | Open Copy", $"  words_3 ({b}) | old | Open Copy", $"  words_4 ({K2ModulesDigest('c')[..12]}) |  | Open Copy Use",
            $"{K2ModulesDigest('d')[..12]} | damaged | ", "archive.json.damaged-1 | set aside | Remove",
        });
        Equal((list.Lines[0].Why, list.Lines[3].Why, list.Lines[5].Why), ("it is not there", K2ModulesOld, "its text is not the one that was kept"), "the reasons are the host's words"); Equal(list.AllBack?.Request, """{"shipped":null}""");
        Equal(list.Lines[4].Presses[2].Request, $$$"""{"tool":{"replaces":"words","module":"words_4","digest":"{{{K2ModulesDigest('c')}}}"}}"""); Equal(list.Lines[4].Presses[0].Request, $$"""{"do":"text","module":"words_4","digest":"{{K2ModulesDigest('c')}}"}""");
        Equal((list.Lines[1].Presses[0].Request, list.Lines[1].Presses[1].Request, list.Lines[6].Presses[0].Request), ("""{"do":"copy","module":"words"}""", """{"shipped":"words"}""", """{"do":"remove","name":"archive.json.damaged-1"}"""));
        ModuleList none = K2ModulesRead("""{"version":1,"safe_mode":false,"modules":["words"],"entries":[],"copies":[],"told":["a line"]}"""); Equal((none.Lines.Single().Stands, none.Lines.Single().Presses.Single().Word, none.AllBack, none.Told.Single()), ("built-in", "Copy", null, "a line"));
    }

    // Never 7: whatever the host lists.
    private static void K2ModulesSafeModeOffersNothing()
    {
        ModuleList list = K2ModulesRead(K2ModulesList(safe: true)); Sequence(list.Lines.Select(line => line.Name), new[] { "pick", "words" }); Check(list.Lines.All(line => line.Presses.Count == 0) && list.AllBack == null, "safe mode offers more than the names");
        Check(Repo("renderer/shell/project/ShellAdapters.Modules.cs").Contains("ShellAdapters.Overlay.Session.Off", StringComparison.Ordinal), "the row runs in safe mode");
    }

    // Never 3 and 4: an answer goes to who asked, by its number; one of nobody is dropped; and a window that waits for nothing asks nothing.
    private static void K2ModulesAnAnswerIsTakenByItsNumber()
    {
        var window = new K2ModulesDesk(); int changed = 0; window.Desk.Changed += () => changed++; window.Desk.Step(); Equal(window.Takes, 0, "a frame asks for an answer that nobody waits for");
        window.Desk.Look(); Check(window.Desk.Waits, "it does not know that it waits"); window.Desk.Step(); Equal((window.Desk.List, window.Takes), (null, 1), "one question a frame");
        window.Foreign(K2ModulesList(safe: true)); window.Done(K2ModulesList()); Equal((window.Desk.List, changed), (null, 0), "the answer of another request was taken"); window.Desk.Step(); Equal((window.Desk.List!.Lines.Count, changed, window.Desk.Waits), (7, 1, false));
        // A newer list takes the place of one that waits: what asked for either goes on with the newer one, and nothing is waited for after it.
        window.Desk.Press(window.Find("words_4", "Copy")); window.Desk.Look(); window.Desk.Look(); Equal(window.Works, "copy"); window.Done(K2ModulesText("words_5", "x")); window.Done(K2ModulesList()); while (window.Works != "") window.Done(K2ModulesList());
        Check(!window.Desk.Waits, "it waits for a list that never comes"); int asked = window.Takes; window.Desk.Step(); Equal(window.Takes, asked);
        window.Refuses = "the host says no"; window.Desk.Look(); Equal(window.Said[^1], "! the host says no"); Check(!window.Desk.Waits, "a request that was not taken is waited for");
        Equal(new[] { "Copy", "Copy" }.Count(_ => { window.Refuses = null; int before = window.Asked.Count; window.Desk.Press(window.Find("words", "Copy")); return window.Asked.Count > before; }), 1, "a second press makes a second copy");
    }

    // Never 4: a text that was asked for in another session goes into no script, whatever the host says.
    private static void K2ModulesAnotherSessionGetsNoText()
    {
        K2ModulesDesk window = K2ModulesDesk.Open(); window.Desk.Press(window.Find("words_4", "Open")); window.Opening = "2"; window.Done(K2ModulesText("words_4", "text")); Equal(window.Fresh.Count, 0, "a text goes into another session"); Equal(window.Said[^1], "! " + SessionRows.OtherSession);
        window.Desk.Press(window.Find("words_4", "Use")); window.Opening = "3"; window.Done(K2ModulesList()); Equal(window.Prepared.Count, 0, "a change of another session's press");
        window.Desk.Press(window.Find("words", "Copy")); window.Done(null, "the folder is held"); Equal((window.Said[^1], window.Fresh.Count), ("! the folder is held", 0), "a refusal is not the host's words");
    }

    // B 3 and never 2: a new script, then the session's edit, and only then the field shows the text, as opened: it never reads it as typed.
    private static void K2ModulesACopysTextIsOpened()
    {
        K2ModulesDesk window = K2ModulesDesk.Open(); window.Desk.Press(window.Find("words", "Copy")); Equal(window.Asked[^1], """{"do":"copy","module":"words"}"""); window.Done(K2ModulesText("words_5", "the text")); Equal(window.Fresh.Single(), "the text"); Equal(window.Works, "list", "the new copy is not in the list");
        window.Done(K2ModulesList()); window.NotFresh = "the text went into no script"; window.Desk.Press(window.Find("words_4", "Open")); window.Done(K2ModulesText("words_4", "x")); Equal(window.Said[^1], "! the text went into no script");
        var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", "mine"); int edits = host.Count("edit untitled-1");
        const string text = "edition \"6cs-1\";\r\nmodule words_2 requires [];\r\n"; Equal(host.Services.Field.Fresh(text, K2P3Press), null, "the text has no script");
        Equal((host.Doc("untitled-1").Text, host.Set.Active.Id, host.Doc("untitled-1").Dirty), (text, "untitled-1", true)); Equal((box.Text, box.Editable), (text.Replace("\r\n", "\n"), true)); Equal((host.Count("edit untitled-1") - edits, box.Back()), (1, null), "the field typed it, or its way back ends in another text");
        Equal(host.Doc(host.Docs.Keys.First(id => id != "untitled-1")).Text, "mine", "the script that was there"); Equal(host.Disk.Raw.Count, 1, "a file was written");
        // What the field holds and the session did not take is lost by nothing: no script is made over it.
        box.Type("typed"); host.Fail("edit untitled-1", "no"); box.Type("typed more"); int docs = host.Docs.Count; Check(host.Services.Field.Fresh(text, K2P3Press) != null && host.Docs.Count == docs && box.Text == "typed more", "a refused text went");
        Equal(ScriptField.Whose("forked_built_in", """["words"]"""), "copy of words"); Equal(ScriptField.Whose("forked_built_in", """["words_2","words"]"""), "copy of words_2, from words"); Equal((ScriptField.Whose("own", "[]"), ScriptField.Whose("imported", "[]")?[..23]), (null, "This script is imported"));
        InOrder(Repo(K2ModulesPanel).Split("private void Show(ScriptView view)")[1], "a text that is shown", "Sync(Opened);");
        static void InOrder(string body, string what, params string[] words) => K2P4InOrder(body, what, words);
    }

    // Never 5: the change has the digest that the row showed, and only while the list is still the one that the solver saw.
    private static void K2ModulesUseSendsWhatTheRowShows()
    {
        K2ModulesDesk window = K2ModulesDesk.Open(); window.Scripts = new[] { ("a.6cs", "import w \"words\";\n"), ("b.6cs", "import p \"pick\";"), ("c.6cs", "// words"), ("d.6cs", "import   other  \"words\";") };
        ModulePress use = window.Find("words_4", "Use"); window.Desk.Press(use); Equal((window.Works, window.Prepared.Count), ("list", 0), "a change is prepared from a list that may be old"); window.Done(K2ModulesList());
        Equal(window.Prepared.Single(), use.Request + " words_4 for words [a.6cs, d.6cs]");
        window.Desk.Press(use); window.Done(K2ModulesList("," + K2ModulesCopy('7', "whole", "words_6"))); Equal(window.Prepared.Count, 1, "a list that nobody saw goes into a change"); Check(window.Desk.List!.Lines.Any(line => line.Name.StartsWith("words_6", StringComparison.Ordinal)), "the changed list is not shown"); Equal(window.Said[^1], "! your modules changed meanwhile: look at the list and press again");
        window.Desk.Press(window.Find("words", "Built-in")); window.Done(K2ModulesList("," + K2ModulesCopy('7', "whole", "words_6"))); Equal(window.Prepared[^1], """{"shipped":"words"} built-in words [a.6cs, d.6cs]""");
        window.Desk.Press(window.Desk.List!.AllBack!); window.Done(K2ModulesList("," + K2ModulesCopy('7', "whole", "words_6"))); Equal(window.Prepared[^1], """{"shipped":null} all built-in [a.6cs, b.6cs, d.6cs]""");
    }

    // Never 1: the change is a preview like any other. Only the solver's Apply commits it, and one undo of the layout history takes it back.
    private static void K2ModulesAChangeWaitsForApply()
    {
        var host = new K2C1Host(K2C1Studio); var window = new K2C1Window(host); string request = K2ModulesRead(K2ModulesList()).Lines[4].Presses[2].Request;
        string line = window.Overlay.PrepareModule(request, "words_4 for words", new[] { "a.6cs" }); Equal(line, LayoutPreviews.PreparedLine(window.Previews!.Current!)); Equal((host.Request, window.Called("commit"), host.File.Tools.Length), (request, 0, 0), "the host's request, and nothing in use");
        Check(window.Lines.Any(one => one.StartsWith("Tool words: built-in", StringComparison.Ordinal)) && window.Lines.Contains("a.6cs: check it again"), "the preview says: " + string.Join(" | ", window.Lines));
        window.Apply(solver: false); Equal((window.Called("commit"), host.File.Tools.Length), (0, 0), "a script applies it"); window.Apply(); Equal((window.Called("commit"), host.File.Tools.Single()), (1, "words"), "Apply");
        // No session has a step of it, so the window's own step has it: one undo takes back this change and nothing before it.
        int at = host.At; string[] steps = window.Steps; Equal(steps[^1], "Layout preview: words_4 for words"); window.Press(K2C1Undo); Equal((host.File.Tools.Length, host.At, window.Row("F8"), window.Notice), (0, at, "display.frame.toggle", ""), "the undo"); window.Press(K2C1Redo); Equal((host.File.Tools.SingleOrDefault(), host.At), ("words", at), "the redo");
        window.Overlay.PrepareModule("""{"shipped":"words"}""", "built-in words", Array.Empty<string>()); Equal(host.File.Tools.Length, 1, "a built-in is back without Apply"); window.Apply(); Equal(host.File.Tools.Length, 0); window.Press(K2C1Undo); Equal(host.File.Tools.SingleOrDefault(), "words", "the undo of a built-in");
        // A copy that cannot be used has nothing in force: the line says that it goes, and not that it stands.
        host.Stored = $$"""[{"place":"tools.pick","before":{"module":"pick_2","digest":"{{K2ModulesDigest('e')}}"},"after":null,"reason":null}]"""; window.Overlay.PrepareModule("""{"shipped":"pick"}""", "built-in pick", Array.Empty<string>());
        Check(window.Lines.Contains("Tool pick: pick_2 (eeeeeeeeeeee)" + StripDelta.Arrow + "built-in"), "the line says: " + string.Join(" | ", window.Lines)); host.Stored = "[]"; window.Previews.Dismiss();
        // The file is another one by now: nothing is applied over what the solver did not see.
        window.Overlay.PrepareModule("""{"shipped":"words"}""", "built-in words", Array.Empty<string>()); host.File = host.File with { Look = new() { ["density"] = "compact" } }; window.Apply(); Equal(host.File.Tools.Length, 1, "a change over another file");
        var safe = new K2C1Window(new K2C1Host(K2C1Studio), safeMode: true); Equal((safe.Overlay.PrepareModule(request, "words_4 for words", Array.Empty<string>()), safe.Called("preview")), (OverlaySession.SafeModeLine, 0), "safe mode");
    }

    private static string K2ModulesChecked(bool fits, string? reason = null) => JsonSerializer.Serialize(new { version = 1, module = "words_4", replaces = "words", fits, reason, exports = new[] { new { name = "power", became = "other" }, new { name = "concat", became = "same" }, new { name = "twice", became = "added" } } });

    // B 4 and never 8: the script is checked, then saved, then kept under its own name, and what differs is named. Nothing is in use by it.
    private static void K2ModulesKeepChecksSavesAndKeeps()
    {
        const string text = "edition \"6cs-1\";\nmodule words_4 requires [];\n"; Equal(OwnModules.NameOf(text), "words_4"); Equal((OwnModules.NameOf("// module x"), OwnModules.NameOf("")), (null, null));
        K2ModulesDesk window = K2ModulesDesk.Open(); window.Script = text; window.Desk.Keep(new[] { "words_2", "words" }); window.Done(K2ModulesList());
        Equal((window.Works, window.Saves), ("check", 0)); Equal(JsonDocument.Parse(window.Asked[^1]).RootElement.GetProperty("digest").GetString(), K2ModulesDigest('c')); Equal(JsonDocument.Parse(window.Asked[^1]).RootElement.GetProperty("text").GetString(), text);
        window.Done(K2ModulesChecked(true)); Equal((window.Works, window.Saves), ("keep", 1), "it is kept before it was checked and saved"); window.Done(K2ModulesText("words_4", text)); Equal(window.Said[^1], $"kept as words_4 ({K2ModulesDigest('9')[..12]}), not in use yet. Not as in words: power; only here: twice");
        Equal((window.Prepared.Count, window.Fresh.Count, window.Works), (0, 0, "list"), "it did more than keep");
    }

    // Never 6: the reasons are the host's words, the script stays as it is, and a text that changed meanwhile is not kept.
    private static void K2ModulesARefusedKeepLosesNothing()
    {
        string text = "module words_4 requires [];"; K2ModulesDesk Pressed(string lineage = "words_2") { K2ModulesDesk made = K2ModulesDesk.Open(); made.Script = text; made.Desk.Keep(new[] { lineage, "words" }); made.Done(K2ModulesList()); return made; }
        K2ModulesDesk window = Pressed(); window.Done(K2ModulesChecked(false, "it does more than words")); Equal((window.Said[^1], window.Works, window.Saves), ("! not kept: it does more than words", "", 0));
        window = Pressed(); window.NotSaved = "it is not saved"; window.Done(K2ModulesChecked(true)); Equal((window.Said[^1], window.Works), ("! not kept: it is not saved", ""));
        window = Pressed(); window.Script = text + " "; window.Done(K2ModulesChecked(true)); Equal((window.Said[^1], window.Works, window.Saves), ("! not kept: the text changed meanwhile, so press again", "", 0));
        window = Pressed(); window.Saving = () => window.Script = null; window.Done(K2ModulesChecked(true)); Equal((window.Said[^1], window.Works), ("! not kept: the text changed meanwhile, so press again", ""));
        window = Pressed(); window.Done(K2ModulesChecked(true)); window.Done(null, "this text is not kept as words_4: it was imported"); Equal((window.Said[^1], window.Script), ("! this text is not kept as words_4: it was imported", text));
        window = Pressed("words_3"); Equal((window.Said[^1], window.Works), ("! not kept: there is no copy words_4 of words_3, from words among your modules", ""), "another copy's line");
    }

    // Never 1 and 8, in the window's own part: one row, which opens the list for the solver alone; the presses are no rows, and nothing here commits,
    // applies, activates or runs. From the second window it is refused, as New and Open are.
    private static void K2ModulesOnlyTheSolversHand()
    {
        Sequence(OwnModules.Rows.Select(row => row.Id), new[] { OwnModules.OpenRow, OwnModules.SaveRow, OwnModules.PackageRow }, "the rows"); string adapter = Repo("renderer/shell/project/ShellAdapters.Modules.cs"), editor = Repo("renderer/shell/project/ShellAdapters.Editor.cs"), sheet = Repo("tools/looklab/app/Chrome/Ui/OwnModulesSheet.cs");
        Check(!Regex.IsMatch(adapter + sheet, @"Commit\(|ApplyRow|Activate\(|SetProgram|RegisterRow|Services\.Invoke|\.Send\("), "the list does more than prepare"); K2P4InOrder(adapter, "the row", "public void Execute(", "asked == null", "SessionGate.SolverOnly");
        K2P4InOrder(adapter, "a call to the host", "OverlayCopies(", "Answer(", "Follow()"); K2P4InOrder(adapter, "a step", "public void Step(ulong adopted)", "Step();"); K2P4InOrder(editor, "the button", "Press(ModulesRow, ", "UserEvent.Click(\"editor\")");
        K2P4InOrder(Repo(K2ModulesPanel).Split("private void Keep()")[1], "the offer to keep", "Held() ?? ShellAdapters.Overlay.Session.Off", "return;", "ShellAdapters.Modules.Keep("); Check(Repo("renderer/shell/project/ShellAdapters.cs").Split("IShellAdapter[] { ")[1].Split(" }")[0].Split(", ").Contains("Modules"), "the list has no seat");
    }

    // ----- the examples -----

    private const string K2ModulesExamples = """[{"name":"Reads, standard puzzle","puzzle":"full","text":"one\n"},{"name":"Draw points, standard puzzle","puzzle":"full","text":"two\n"},{"name":"Reads, Jumble","puzzle":"jumbling","text":"three\n"}]""";

    // The list offers the examples that run on the open puzzle and no other. A press opens one, and the host is asked nothing.
    private static void K2ModulesTheExamplesAreOfTheOpenPuzzle()
    {
        static string[] Lines(bool jumble) => OwnModules.Samples(K2ModulesExamples, jumble).Select(line => $"{line.Name} | {line.Stands} | " + string.Join(" ", line.Presses.Select(press => press.Word))).ToArray();
        Sequence(Lines(false), new[] { "Reads, standard puzzle | example | Open", "Draw points, standard puzzle | example | Open" }); Sequence(Lines(true), new[] { "Reads, Jumble | example | Open" }); Equal(OwnModules.Samples("[]", true).Count, 0, "without the live editor");
        K2ModulesDesk window = K2ModulesDesk.Open(); int asked = window.Asked.Count; ModulePress press = OwnModules.Samples(K2ModulesExamples, false)[1].Presses.Single(); window.Desk.Press(press);
        Sequence(window.Own, new[] { "two\n" }); Equal((window.Asked.Count, window.Fresh.Count, window.Said.Count), (asked, 0, 0), "an example goes another way");
        window.NotFresh = "no solve is open"; window.Desk.Press(press); Equal((window.Own.Count, window.Said.Single()), (1, "! no solve is open"));
        PaletteModel model = D03RunFixPalette(true); if (model.Find("modules").Any(row => row.Command == OwnModules.OpenRow)) Check(model.Find("example").Any(row => row.Command == OwnModules.OpenRow), "the finder does not know the word");
        // The host names the puzzle as the library of the editor does.
        foreach (string name in new[] { "full", "jumbling" }) Check(Repo("renderer/bridge/editor/src/examples.rs").Contains($"puzzle: \"{name}\"", StringComparison.Ordinal), name);
    }

    // A refused Check says in words which command may not do what, every one of them, and the codes last; the panel gives that line more place.
    private static void K2ModulesARefusedCheckNamesEveryCommand()
    {
        const string code = "LG3:capability.not_granted", rules = " (OV-5, BND.64, BND.67)";
        static string Row(string row) => "read row `" + row + "` is outside the admitted base tier" + rules;
        string Refusal(params (string Entry, string Detail)[] entries) => JsonSerializer.Serialize(new { code, detail = $"m.{entries[0].Entry} at entry: {entries[0].Detail}",
            entries = entries.Select(one => new { entry = one.Entry, code, detail = one.Detail }) });
        Equal(EditorWords.Refused(Refusal(("nu", Row("nu"))), "imported"), $"read row `nu` (nu) may not be used by an imported script. {code}{rules}");
        Equal(EditorWords.Refused(Refusal(("one", Row("heights")), ("two", Row("nu")), ("draw", Row("heights")), ("go", "`seeds.rank` is outside the admitted base tier" + rules), ("last", "the entry is no command")), "own"),
            $"read row `heights` (one, draw), `nu` (two) may not be used by a script; `seeds.rank` (go) may not be used by a script; the entry is no command (last). {code}{rules}, {code}");
        // A refusal of the whole text has no commands, and one that is no JSON stays as it is.
        Equal(EditorWords.Refused("""{"code":"EV1:input.module_not_checked","detail":"the draft does not check yet: no value"}"""), "the draft does not check yet: no value. EV1:input.module_not_checked");
        Equal(EditorWords.Refused("no text"), "no text"); Equal(EditorWords.Refused("{}"), "{}");
        string panel = Repo(K2ModulesPanel); K2P4InOrder(panel.Split("private void Candidate(TextFound found)")[1], "the place of a refusal", "EditorWords.Unchecked(activates, _places, _entries.Length > 0, found.Refused)", "_opens = _entries.Length > 0;", "return;");
        Check(panel.Contains("EditorWords.Refused(_library.LastError(editor), ask.Author)", StringComparison.Ordinal), "whose script was refused");
    }

    // An example is a new script of the solver's own: the field shows the empty script, the session gets the text, the host hears of it as of one that is
    // written here, and only then the field shows it. A text that the host gave has nothing of that. The script that was open stays as it is.
    private static void K2ModulesAnExampleIsTheSolversOwnScript()
    {
        var host = new K2P3Host(); var box = new K2P3Box(host); var click = UserEvent.Click("editor"); Equal(host.Services.Field.Fresh("mine\n", click), null); Equal(box.Text, "mine\n");
        var steps = new List<string>(); int others = box.Others; Equal(host.Services.Field.Fresh("two\n", click, () => steps.Add($"{box.Text}|{box.Others - others}|{host.Set.Active?.Held?.Text}")), null);
        Sequence(steps, new[] { "|1|two\n" }, "what the field and the session have when the host hears of it"); Equal((box.Text, box.Editable, box.Others, host.Services.Field.Shows?.Held?.Text), ("two\n", true, others + 1, "two\n"));
        Sequence(host.Set.Documents.Where(one => one.Held?.Kind == DocumentKind.Script).Select(one => one.Held!.Text), new[] { "mine\n", "two\n" }, "the scripts");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Modules.cs"); K2P4InOrder(adapter.Split("string? IModulesWindow.Own(string text)")[1].Split("\n    }\n")[0], "an example", "Services.Fresh(text, () => ShellAdapters.Editor.Own(text))", "why == null", "Close()");
        Check(adapter.Split("string? IModulesWindow.Fresh(string text)")[1].Split("\n    }\n")[0].Contains("Services.Fresh(text);", StringComparison.Ordinal), "a text of the host is the solver's own");
        Check(Repo(K2ModulesPanel).Contains("internal void Own(string text) => Context.Host.ProgramText(Context.HostHandle, ServiceAnswers.Hash(text), Typed, string.Empty);", StringComparison.Ordinal), "the route of an example");
        // Two scripts can have one text, so the host is told which of them the field shows.
        Check(Repo(K2ModulesPanel).Contains("route == Opened && _script != null && !NotebookField.IsCell(_script) ? JsonSerializer.Serialize(new[] { _script }) : string.Empty", StringComparison.Ordinal), "the script that was opened");
    }
}
