using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// P7 in the engine: the page of cells and the box, in their places in the window, driven by a pointer and by keys against a host that keeps the files and a
// runner that answers as a script would. Nothing runs but by the solver's press, and no typed text goes. With a real display and M600_P7_PICTURES, each
// state is kept as a picture there.
internal static class P7NotebookUi
{
    public const string Mode = "p7-notebook", UnaskedFault = "p7-notebook-unasked", Pictures = "M600_P7_PICTURES";

    private sealed class Solve : INotebookSeat, ICellHost, IBoxHost
    {
        public NotebookPage? Page { get; set; } public bool Script { get; set; } public string? Stops { get; set; } public string? NoRun => null; public CellAsks? Word; public Texture2D? Ring;
        public readonly List<string> Said = new(), Rows = new(); public readonly List<CellRun> Starts = new(); public readonly List<BoxFile> Held = new(); public int Asked = -1;
        public CellAsks? Asks(string cell) => Starts.LastOrDefault()?.Cell == cell ? Word : null; public void Picture(int at) => Asked = at; public void AsNotebook() => Rows.Add("as notebook"); public void Say(string words, bool warns = false) => Said.Add(words);
        public string? Missing => null; public bool Any => Page != null || Script; public string Name => Script ? "rings.6cs" : "ring-notes.6nb"; public bool Refused => Stops != null; public double Clock => Time.GetTicksMsec() / 1000.0;
        public void Copy() => Rows.Add("copy"); public void Take() => Rows.Add("take"); public void New(string kind) => Rows.Add("new " + kind); public CellPicture Look(PageCell cell) => cell.Name == "ring.png" ? new(Ring, null) : new(null, NotebookDesk.MissingPicture);
        public void More(string cell) => Rows.Add("more " + cell); public void Alone(string cell) => Rows.Add("alone " + cell);
        public string? Start(CellRun run) { Starts.Add(run); return null; } public void Stop(CellRun run) => Rows.Add("stop");
        public IReadOnlyList<BoxFile> Files => Held; public IReadOnlyList<Document> Open => Array.Empty<Document>(); public string? Opening => "o1"; public void Look() => Rows.Add("look");
        public string? Run(string row, string args, UserEvent by)
        {
            Rows.Add(row + " " + args); JsonNode of = JsonNode.Parse(args)!; int at = Held.FindIndex(one => one.File == (string?)of["document"]); if (at < 0) return "no such file";
            Held[at] = Held[at] with { Pinned = (bool?)of["pinned"] ?? Held[at].Pinned, Shelf = (string?)of["shelf"] ?? Held[at].Shelf }; return null;
        }
        public void Document(string row, string? argument, UserEvent by) => Rows.Add(row + " " + argument); public void ToCell(string file, string cell) => Rows.Add($"cell {file} {cell}");
    }

    private const string Ring = "edition \"6cs-1\";\nmodule ring requires [];\n\n// How many pieces of the ring are home.\nexport tool fn home(view: SolveView) -> Int {\n  let ring = view.orbit(11);\n  ring.pieces().filter(|p| p.home).count()\n}\n";

    private const string Library = """
        {"version":1,"safe_mode":false,"modules":["words"],"entries":[],"copies":[],"consents":[],"take":[],"told":[],"library":[
        {"name":"cycles","versions":[{"version":1,"digest":"a1","removed":true,"saved":1,"origin":null,"reason":null,"consent":null},{"version":2,"digest":"b2","removed":false,"saved":1,"origin":"own","reason":null,"consent":null},{"version":3,"digest":"c3","removed":false,"saved":1,"origin":"own","reason":null,"consent":null}],"used_by":[{"name":"rings","version":2,"on":2,"newest":true}]},
        {"name":"marks","versions":[{"version":1,"digest":"e5","removed":false,"saved":1,"origin":"imported","reason":null,"consent":{"digest":"e5","script":null,"id":"x","title":"Ring tools","author":"Ada","capabilities":["read","view"],"entries":null,"in_a_solve":null,"sheet":"s","agreed":null,"withdrawn":null,"reason":"another author wrote it, and you have not agreed to it"}}],"used_by":[]}]}
        """;

    private static string File_()
    {
        JsonObject Text(string id, string text) => new() { ["id"] = id, ["kind"] = "text", ["known"] = true, ["text"] = text };
        JsonObject Code(string id, string module, string text, JsonNode? result = null) => new() { ["id"] = id, ["kind"] = "script", ["known"] = true, ["module"] = module, ["text"] = text, ["digest"] = Document.Hash(System.Text.Encoding.UTF8.GetBytes(text)), ["result"] = result };
        JsonObject Shot(string id, string name, string caption) => new() { ["id"] = id, ["kind"] = "picture", ["known"] = true, ["name"] = name, ["sha256"] = new string('a', 64), ["bytes"] = 2048, ["caption"] = caption };
        return new JsonObject
        {
            ["version"] = 1, ["title"] = "Ring of orbit 11", ["size"] = 4096, ["cells"] = new JsonArray
            {
                Text("t1", "The ring of orbit 11 has 12 pieces. Two turns bring a piece to the buffer, and the way back leaves the corners alone. The buffer is the piece beside the grip, since no lock holds it."),
                Code("s1", "ring", Ring,
                    new JsonObject { ["text"] = "9", ["value"] = "9", ["step"] = 1204, ["state"] = "value", ["source"] = Document.Hash(System.Text.Encoding.UTF8.GetBytes(Ring)), ["run"] = "" }),
                Shot("p1", "ring.png", "The ring, seen from the grip"), Text("t2", "Next: the same for orbit 20."), Code("s2", "turns", "edition \"6cs-1\";\nmodule turns requires [];\n\nexport tool fn three(view: SolveView) -> Word {\n  word[+1, -3, +7]\n}\n"), Shot("p2", "corner.png", ""),
            },
        }.ToJsonString();
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0, shots = 0; string? kept = DisplayServer.GetName() == "headless" ? null : System.Environment.GetEnvironmentVariable(Pictures);
        tree.Root.Size = int.TryParse(System.Environment.GetEnvironmentVariable("M600_P7_WIDTH"), out int wide) && wide == 1280 ? new Vector2I(1280, 720) : new Vector2I(1920, 1080); Vector2I size = tree.Root.Size;
        var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport(); Safe.Reset();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_P7_NOTEBOOK_WRONG " + what); } }
        async Task Shot(string name)
        {
            shots++; if (string.IsNullOrEmpty(kept)) return;
            await Frames(3); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = tree.Root.GetTexture().GetImage();
            Directory.CreateDirectory(kept); image.SavePng(Path.Combine(kept, $"{size.X}-{shots:00}-{name}.png"));
        }
        if (!string.IsNullOrEmpty(kept)) foreach (Node port3 in session.FindChildren("*", nameof(SubViewport), true, false)) (((SubViewport)port3).RenderTargetUpdateMode, ((SubViewport)port3).Disable3D) = (SubViewport.UpdateMode.Disabled, true);

        var solve = new Solve(); using (var ring = Image.CreateEmpty(480, 270, false, Image.Format.Rgb8)) { ring.Fill(frame.Tokens.C("surface.raised")); ring.FillRect(new Rect2I(120, 60, 240, 150), frame.Tokens.C("accent.strong")); solve.Ring = ImageTexture.CreateFromImage(ring); }
        foreach (var (file, shelf, kind, pinned, there) in new[] { ("solves/ring-notes.6nb", FileBox.Notes, DocumentKind.Notebook, true, true), ("solves/plan-of-the-week.6nb", FileBox.Notes, DocumentKind.Notebook, false, true), ("solves/rings.6cs", FileBox.Tools, DocumentKind.Script, false, true), ("solves/first-try.6cs", FileBox.Trials, DocumentKind.Script, false, false) })
            solve.Held.Add(new BoxFile(file, shelf, pinned) { Kind = kind, There = there });
        var page = solve.Page = new NotebookPage(P7Reader.Of(File_()), solve, new RerunSetting()); page.Runs.Turned(new SolveNow("o1", "m1", 1204, "d1"));
        // The live editor of the window is the shell's own; here one code field stands for it.
        var code = new CodeEdit { Name = "P7Code", ScrollFitContentHeight = true, SizeFlagsHorizontal = Control.SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(0, 40) }; var body = new VBoxContainer(); body.AddChild(code); string? shown = null; bool puts = false;
        var desk = new NotebookDesk(solve); var view = new NotebookView(desk, solve, () => frame.Tokens, new LiveEditor(body, code, _ => { }, () => false, new ScriptInks(["edition", "module", "requires", "export", "fn", "let"], ["Int", "Word", "SolveView"], [])));
        code.TextChanged += () => { if (!puts && shown != null) page.Type(shown, code.Text, solve.Clock); }; var box = new FileBox(solve); var files = new FileBoxPanel(box, () => frame.Tokens);
        var step = new P5LocksUi.Each(() =>
        {
            string? now = page.Find(page.Chosen) is { Kind: PageCellKind.Script } cell ? cell.Id : null; if (now != shown || now != null && !code.HasFocus() && code.Text != page.Shown(now)) { shown = now; puts = true; if (now != null) code.Text = page.Shown(now); puts = false; }
            page.Runs.Tick(solve.Clock); if (fault == UnaskedFault && solve.Starts.Count == 0) page.Runs.Run("s1");
        }); host.AddChild(step);
        page.Changed += view.Again; frame.Put(view, "glyph.document"); frame.Put(files, "glyph.document"); PartStyles.Put(new PlainStyle(frame.Tokens, null)); await Rest(); frame.SelectWorkspace("script"); await Rest(); frame.ShowPart(Parts.Notebook); await Rest();

        Vector2 pointer = default; void Move(Vector2 at) { port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, Relative = at - pointer }); pointer = at; }
        async Task Click(Vector2 at) { Move(at); await Frames(1); foreach (bool down in new[] { true, false }) port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at, ButtonMask = down ? MouseButtonMask.Left : 0 }); await Frames(4); }
        async Task Press(Key key, string text = "", bool ctrl = false, bool alt = false, bool shift = false) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, CtrlPressed = ctrl, AltPressed = alt, ShiftPressed = shift, Unicode = text.Length > 0 ? text[0] : 0 }); await Frames(4); }
        string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing"; string Cells() => string.Join(" ", page.Cells.Select(cell => cell.Id)); string Stands(string what) => $"{what}: cells {Cells()}, chosen {page.Chosen}{(page.Inside ? " inside" : "")}, the keyboard at {Keys()}, ran {solve.Starts.Count}, said {solve.Said.LastOrDefault() ?? "nothing"}";
        Button Made(string name) => (Button)view.FindChild(name, true, false);

        Check(view.IsVisibleInTree() && view.On, "the notebook is not seen"); Check(port.GetVisibleRect().Encloses(view.GetGlobalRect()), $"the notebook stands at {view.GetGlobalRect()}"); Check(solve.Starts.Count == 0, Stands("something ran at the opening")); await Shot("notebook");
        // By keys: down to the script, into it, a letter, and out.
        view.Keys(); await Frames(3); page.Choose("t1"); await Press(Key.Down); Check(page.Chosen == "s1", Stands("Down")); await Rest(); await Shot("a-script-in-hand"); await Press(Key.Enter); Check(page.Inside && Keys() == "P7Code", Stands("Enter on a script"));
        code.SetCaretLine(3); code.SetCaretColumn(0); await Press(Key.X, "x"); Check(page.Shown("s1").Contains("\nx//", StringComparison.Ordinal), Stands("a letter")); await Press(Key.Escape); Check(!page.Inside, Stands("Escape")); Check(solve.Starts.Count == 0, Stands("an edit of a cell that never ran here ran it"));
        await Press(Key.Z, ctrl: true); Check(!page.Shown("s1").Contains("\nx//", StringComparison.Ordinal), Stands("Ctrl+Z")); await Press(Key.Enter, ctrl: true); Check(solve.Starts.Count == 1 && solve.Starts[0].Cell == "s1", Stands("Ctrl+Enter")); await Rest(); await Shot("running");
        solve.Word = new CellAsks("it stands still at its limit: 2,000,000 steps", "One more share"); view.Again(); await Rest(); await Shot("at-its-limit"); solve.Word = null; page.Runs.Ended(new CellEnd(solve.Starts[^1].Id, solve.Starts[^1].Digest, 1204, solve.Starts[^1].At.State, "10")); await Rest();
        Check(desk.Under(page.Find("s1")!).Select(line => line.Text).SequenceEqual(new[] { "10", "at step 1,204" }), "under the cell: " + string.Join(" | ", desk.Under(page.Find("s1")!).Select(line => line.Text)));
        // The solve goes on: the result dims and says so.
        page.Runs.Turned(new SolveNow("o1", "m2", 1205, "d2")); await Rest(); await Shot("an-older-result"); await Press(Key.Down, alt: true); Check(Cells() == "t1 p1 s1 t2 s2 p2", Stands("Alt+Down")); await Press(Key.Z, ctrl: true); Check(Cells() == "t1 s1 p1 t2 s2 p2", Stands("the way back of a move"));
        // A new text, by T; letters go in, and it is there after Escape.
        page.Choose("p1"); view.Keys(); await Frames(3); await Press(Key.B, "b"); string made = page.Chosen!; Check(page.Find(made)?.Kind == PageCellKind.Script && page.Inside && Keys() == "P7Code", Stands("B")); await Press(Key.Escape); await Press(Key.T, "t"); await Press(Key.Enter); Check(page.Find(made)?.Kind == PageCellKind.Text && page.Inside, Stands("T")); foreach (char letter in "a ring") await Press(letter == ' ' ? Key.Space : (Key)char.ToUpperInvariant(letter), letter.ToString()); await Shot("a-new-text"); await Press(Key.Escape); Check(page.Shown(made) == "a ring", Stands("the text has " + page.Shown(made)));
        await Press(Key.Delete); Check(page.Find(made) == null, Stands("Delete")); await Press(Key.Z, ctrl: true); Check(page.Shown(made) == "a ring", Stands("the way back of Delete")); await Press(Key.P, "p"); Check(solve.Asked >= 0, Stands("P"));
        // The search, and the name.
        await Press(Key.Slash, "/"); Check(desk.Searching, Stands("/")); foreach (char letter in "orbit") await Press((Key)char.ToUpperInvariant(letter), letter.ToString()); await Press(Key.Enter); Check(page.Chosen is "t1" or "t2" or "s1", Stands("the search")); await Shot("search"); await Press(Key.Escape); page.Choose("s2"); view.Keys(); await Frames(3); await Press(Key.F2); Check(desk.Naming == "s2", Stands("F2")); await Shot("naming"); await Press(Key.Escape);
        // The head by the pointer.
        await Click(Made("NotebookPause").GetGlobalRect().GetCenter()); Check(page.Runs.Paused, Stands("Pause")); await Click(Made("NotebookPause").GetGlobalRect().GetCenter()); int ran = solve.Starts.Count; await Click(Made("NotebookRun").GetGlobalRect().GetCenter()); Check(solve.Starts.Count == ran + 1, Stands("Run")); page.Runs.Ended(new CellEnd(solve.Starts[^1].Id, "", 1205, "", null, "line 5, column 3: this name is not known")); await Rest(); await Shot("a-fault");
        solve.Stops = "the session does not have what was typed in ring-notes.6nb: the store is full"; view.Again(); await Rest(); await Shot("a-refused-text"); solve.Stops = null; view.Again();

        // The box: its shelves, a pin, a press.
        frame.ShowPart(Parts.Box); await Rest(); Check(files.IsVisibleInTree(), "the box is not seen"); Check(box.Rows().Count(row => row.Key.StartsWith("shelf/", StringComparison.Ordinal)) == 5, "the shelves"); await Shot("box"); files.Lines.GrabFocus(); await Frames(3); for (int n = 0; n < 2; n++) await Press(Key.Down); await Shot("box-by-keys"); await Press(Key.Enter); Check(solve.Rows.Any(row => row.StartsWith("file.document.open", StringComparison.Ordinal)), "Enter opened nothing: " + string.Join(", ", solve.Rows));
        // A script file alone.
        solve.Script = true; solve.Page = null; frame.ShowPart(Parts.Notebook); view.Again(); await Rest(); await Shot("a-script-file"); solve.Script = false; view.Again(); await Rest(); await Shot("nothing-open");
        // The library: what the solver saved by its versions, and another author's module that waits for a yes.
        var sheet = new OwnModulesSheet(() => frame.Tokens); frame.Overlays.AddChild(sheet); var pressed = new List<ModulePress>(); sheet.Pressed += pressed.Add; using (var library = System.Text.Json.JsonDocument.Parse(Library)) sheet.Show(ModuleList.Of(library.RootElement), []); await Rest();
        Button[] presses = sheet.FindChildren("*", "Button", true, false).OfType<Button>().Where(one => one.IsVisibleInTree()).ToArray(); Check(presses.Any(one => one.Text == OwnLibrary.ReadWord) && presses.Any(one => one.Text == OwnLibrary.BackWord), "the library's presses: " + string.Join(", ", presses.Select(one => one.Text))); await Shot("library");
        if (presses.FirstOrDefault(one => one.Text == OwnLibrary.ReadWord) is { } read) { await Click(read.GetGlobalRect().GetCenter()); Check(pressed.Count == 1 && pressed[0].Consent != null, "a press at another author's module asks for no consent"); }

        step.QueueFree(); await Frames(2); foreach (string what in wrong) GD.PrintErr(what); if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault + ": " : "")}{wrong.Count} things are wrong, the first: {wrong[0]}");
        GD.Print($"LOOKLAB_P7_NOTEBOOK_PASS looked={looked} states={shots}"); page.Dispose(); session.QueueFree(); await Frames(3);
    }
}
