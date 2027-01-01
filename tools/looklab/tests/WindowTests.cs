using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell.Editor;

internal static partial class Program
{
    private static IEnumerable<(string, Action)> WindowTests()
    {
        foreach (Action test in new Action[] { Window1Answers, Window1Replacement, Window1FirstDraw, Window1NewerLine,
            Window1Activate, Window1TwoTexts, Window1CheckedTab, Window1History, Window1Readouts, Window1Fields, Window1Details,
            Window2TheFrameHidesNoLetter, Window2NoRowShowsRawData, Window2AReceiptIsToldInWords, Window2ALineFollowsItsPreview, Window2TheMistakeComesFirst,
            Window2TheRawViewsKeysNeedAView, Window2TheBandTakesNoControl, Window3NoSignLiesOverADrawer, Window3ThePollTakesTheSentenceBack, Window3TheKeyboardStaysInASheet, Window3EscapeClosesTheWholeMessage })
            yield return (test.Method.Name, test);
    }

    private static string WindowUi(string file) => Repo("tools/looklab/app/Chrome/Ui/" + file + ".cs");
    private static string WindowShell(string file) => Repo("renderer/shell/project/" + file + ".cs");

    private static void Window1Answers()
    {
        foreach (var (w, h) in new[] { (960, 600), (1280, 720), (1920, 1080) })
        for (int size = 100; size <= 150; ++size)
        {
            int footer = 56 * size / 100, natural = 720 * size / 100 + footer;
            var (top, height) = FrameFit.Sheet(h, natural, .18);
            Check(top >= 0 && height > footer && top + height <= h, $"answers outside {w}x{h} at {size}%");
        }
        string solve = WindowShell("ShellAdapters.Lifecycle");
        K2P4InOrder(solve, "new solve answers scroll away", "button.FocusMode = FocusModeEnum.All", "column.AddChild(lines);",
            "Sheet(column, row)", "first.GrabFocus();");
        string overlay = WindowUi("CommandPalette");
        foreach (string part in new[] { "FollowFocus = true", "scroll.AddChild(body)", "stack.AddChild(answers)", "FrameFit.Sheet(", "MinimumSizeChanged +=", "Resized +=" })
            Check(overlay.Contains(part), "missing sheet rule " + part);
        foreach (string file in new[] { "ScriptWidgets", "LayoutPreviewSheet", "MacroFilesSheet", "OwnChangesSheet", "ShortcutSheet" })
            Check(WindowUi(file).Contains("Sheet(column"), file + " can run off the bottom");
    }

    private static void Window1Replacement()
    {
        foreach (string file in new[] { "ShellAdapters.Lifecycle", "ShellAdapters.Services" })
            Check(WindowShell(file).Contains("button.Draw +=") && WindowShell(file).Contains("button.IsVisibleInTree()"), file + " accepts a detached button");
        Check(WindowShell("ShellAdapters.Lifecycle").Contains("question.OnlyLinesOf(_question)"), "a count cancels a standing press");
    }

    private static void Window1FirstDraw()
    {
        var line = new ReadiedStop();
        line.Readied(3, 17);
        Check(!line.Seen(3, 17) && line.Seen(3, 18), "a release can erase its refusal in the input frame");
        Check(WindowUi("ChromeFrame").Contains("keyDraw.Seen(Said, Engine.GetFramesDrawn())"), "no draw guard on key expiry");
    }

    private static void Window1NewerLine()
    {
        var line = new ReadiedStop();
        line.Readied(3, 17);
        Check(!line.Seen(4, 18), "old expiry cleared a newer notice");
        var frame = WindowUi("ChromeFrame");
        Check(K2P4Body(frame, "public void Say(string text").Contains("ClearKeyNote();"), "a newer notice leaves the earlier key under Local");
        Check(frame.Contains("keyDraw.Readied(Said, Engine.GetFramesDrawn())"), "key expiry has no owner");
    }

    private static void Window1Activate()
    {
        var press = new ActivatePress();
        var before = K2EditorText("one");
        Equal(press.Step(1, before, null, false), ActivateStep.Check);
        Equal(press.Step(1, K2EditorText("two"), before, false), ActivateStep.Changed);
        Check(!press.Waits, "a changed text can still be activated");
        // Type, then restore the same bytes before the next frame. A digest comparison in Sync alone misses this.
        K2P4InOrder(K2P4Body(WindowShell("Editor/EditorPanel"), "private void Changed()"), "edit while Activate waits",
            "_press.Ends()", "EditorWords.ChangedUnchecked");
    }

    private static void Window1TwoTexts()
    {
        var host = K2Parted();
        var doc = K2Script(host);
        foreach (var (text, source) in new[] { ("theirs", "file on disk"), ("one", "session's") })
        {
            Equal(K2Disk(host, "show"), null);
            Equal(doc.Shown, text);
            foreach (string words in new[] { DiskChoice.Line(doc), host.Set.Rows().Single().Text, host.Set.Problems().Single().Text })
                Check(words.Contains(source) && (text == "one" || !words.Contains("session's")), text + " described as " + words);
        }
    }

    private static void Window1History()
    {
        var (history, host) = K2HistMarked();
        int Refuse()
        {
            history.Press(K2HistReturn, SolveHistory.Of(6), host);
            history.Press(K2HistReturn, history.Asked!.Argument, host);
            Equal(history.Refused?.Why, SolveHistory.NotAsked);
            return history.RefusalNumber;
        }
        int older = Refuse(), newer = Refuse();
        history.EndRefusal(older);
        Equal(history.Refused?.Why, SolveHistory.NotAsked, "an earlier scroll ate the new refusal");
        history.EndRefusal(newer);
        Check(history.Refused == null, "a scroll kept the old refusal");
        Refuse(); history.Watch(false);
        Check(history.Refused == null, "a refusal outlived the panel");
        K2P4InOrder(WindowUi("SolveHistoryPanel"), "a refusal went unseen", "line.HasMeta(\"drawn\")", "history.RefusalNumber", "history.EndRefusal(number)");
    }

    private static void Window1Readouts()
    {
        var left = new RunLeft(K2RunLeftNats(new[] { 1, 2 }), "List<Nat>");
        Equal(new SaidLine("", left).Whole, "list<Nat>(1, 2)");
        Equal(RunLines.Shown(left.Text!, 200), new SaidLine("", left).Whole);
        Check(WindowShell("Editor/EditorPanel").Contains("RunLines.Shown(left.Text ?? RunLeft.Gone, Said)"), "the editor shows the wire value");
        foreach (bool allowed in new[] { false, true })
        {
            var answer = SliceAnswer.Read($$"""{"status":"ok","admissible":{{(allowed ? "true" : "false")}}}""", 1);
            Equal(answer.Check!.Blocked, !allowed);
        }
        K2P4InOrder(WindowUi("JumbleLists"), "lost verdict", "table.AddChild(states)", "table.AddChild(across)", "done.Check.Blocked");
        string key = new string('a', 64);
        var pick = new PieceInspection(1, 2, 57, true, (1, key, 3)) { Turns = new CapTurns(57, 0, new[] { new CapTurn("J", 1, 72) }) };
        Check(pick.Tip.StartsWith("Turn keys use held cap C1 · Picked cap C58") && !pick.Tip.Contains(key), pick.Tip);
        Check(WindowShell("ShellChrome").Contains("Seat keys turn "), "the named cap has no role");
        const string call = "operation.preview.cancel(\"4294967300\")";
        Equal(K2RunLeftCopied(new RunLeft(call, null)).Text, call);
        RecordRow cancelled = ConsoleRecord.Of(call, null, K2KeysRegistry()); Equal((cancelled.What, cancelled.Form, cancelled.Again), ("Cancel preview", call, null), "the window's own number is read out, or the call lost it");
    }

    private static void Window1Fields()
    {
        foreach (string file in new[] { "CommandPalette", "DocumentTabs", "CapPromptOverlay" })
            Check(WindowUi(file).Contains("PlainField.Search("), file + " loses the first letter");
        Check(WindowShell("ShellAdapters.Find").Contains("PlainField.Search("), "Find loses the first letter");
        K2P4InOrder(WindowUi("DocumentTabs"), "search given a first letter", "query.Text = search;", "query.GrabFocus();", "query.CaretColumn = query.Text.Length;");
        K2P4InOrder(WindowUi("PlainField"), "later edits keep their place", "empty && text.Length > 0", "field.CaretColumn = text.Length", "empty = text.Length == 0");
    }

    private static void Window1Details()
    {
        K2P4InOrder(WindowUi("ChromeFrame"), "bar readouts", "TopBarClip", "TopBarTools", "tools.AddChild(BarTools)", "tools.AddChild(Health)", "tracks.Resized += FitTools");
        Check(WindowUi("ChromeFrame").Contains("paneHead.AddChild(close)"), "pane close scrolls behind the panel");
        Check(WindowShell("D02/ShellOwnView").Contains("table.Columns.Zip(table.Cells[row]"), "no second line for a cut number");
        K2P4InOrder(WindowUi("InspectorPanels"), "narrow Problems", "WholeProblem", "Show all", "detail.Text =", "detail.GrabFocus()");
        Check(WindowShell("ShellAdapters.Record").Contains("WaitingFor(seat.ActLine())"), "the Record has no notice of the wait");
        Check(WindowShell("ShellChrome").Contains("frame.Model.FocusMode ? \"Focus mode on\" : \"Focus mode off\""), "focus toast lacks the state");
        Check(WindowUi("SetupSlotView").Contains("hint.Visible = source.Opened && list is { Ways.Count: > 0 }"), "no way to click");
        Check(WindowShell("ShellAdapters.Practice").Contains("Naming.Named == null) line = null"), "practice before a cap");
        Check(WindowShell("Editor/EditorPanel").Contains("LastError(_editor), candidate.Of.Author"), "an import lost its author class");
        K2P4InOrder(WindowShell("ShellChrome"), "key notice expiry", "SliceKeys.LetGoToCheck", "Frame.EndKeyNotice();");
    }

    private static void Window1CheckedTab()
    {
        var host = K2Parted();
        var doc = K2Script(host);
        host.Set.Checked(doc, Array.Empty<TextFinding>());
        Equal(doc.Signature(null, false).Lamp, CompileLamp.Clean);
        host.Set.Checked(doc, new[] { new TextFinding("missing word", 1, 1) });
        Equal(doc.Signature(null, false).Lamp, CompileLamp.Problems);
        doc.Check = doc.Check! with { Digest = "earlier" };
        Equal(doc.Signature(null, false).Lamp, CompileLamp.NotCompiled);
    }

    // ----- what the second test in the real window found (31 December 2026) -----

    // The thick frame stood on the first letters of every line of a drawer. It is 4 px wide at 100 %, and a side panel's own style leaves none.
    private static void Window2TheFrameHidesNoLetter()
    {
        for (int focus = 1; focus <= 8; focus++)
            foreach (float own in new[] { 0f, 1f, 1.5f, 2f, 4f, 6f, 20f })
            {
                int room = FrameFit.RingRoom(focus, own); Check(own + room >= FrameFit.RingWidth(focus), $"a frame of {FrameFit.RingWidth(focus)} over a line at {own + room}");
                Check(room == 0 || own + room < FrameFit.RingWidth(focus) + 1, $"{room} px more than the frame needs beside {own}");
            }
        string parts = WindowUi("FrameParts"), frame = WindowUi("ChromeFrame");
        Check(K2P4Body(parts, "public override void _Draw()\n    {").Contains("float width = FrameFit.RingWidth(", StringComparison.Ordinal), "the frame has another width than the room that is left for it");
        // Every pane that gets the frame gets its room, whether the frame shows or not; the frame stays the pane's own child (ShowKeyboard).
        K2P4InOrder(K2P4Body(parts, "private T Ringed<T>(T pane) where T : PanelContainer\n    {"), "the room", "pane.RemoveChild(held); room.AddChild(held);", "pane.AddChild(room);", "FrameFit.RingRoom(Tokens.Px(\"focus.width\"), own.GetMargin(side))", "rings.Add(PaneRing.Over(pane, Tokens));");
        Equal(frame.Split("PaneRing.Over(").Length, 2, "a pane beside the two views has the frame without its room"); Equal(frame.Split("Ringed(").Length, 5, "the side panels and the drawer, the bottom dock twice, a free pane");
    }

    private const string Window2Digest = "cde8bd454fe7fd10cde8bd454fe7fd10cde8bd454fe7fd10cde8bd454fe7fd10";
    private static void Window2Plain(string what, string where)
    {
        Check(what.Trim().Length > 0, "no words: " + where);
        Check(!what.Contains('{') && !what.Contains('\0') && !System.Text.RegularExpressions.Regex.IsMatch(what, "[0-9a-f]{16}|4294967|job [0-9]|\"[a-z]+\":"), $"raw data in \"{what}\": {where}");
        Check(!System.Text.RegularExpressions.Regex.IsMatch(what, "[:·,]\\s*$|\\s{2}|\\(\\)"), $"something is left of it in \"{what}\": {where}");
    }

    // The second fault of this kind: whatever row it is, and whatever the session gave for its arguments, the Console says it in words.
    private static void Window2NoRowShowsRawData()
    {
        CommandRegistry rows = K2KeysRegistry(); int walked = 0;
        string[] numbered = { "PreviewId", "JobId", "FilterPreviewRef", "StateRef", "ResolvedDraftRef", "ResolvedDraftRef|WordRef", "ResultRef", "CheckedFileRef", "CheckedBindingsRef" };
        string data = "{\"digest\":\"" + Window2Digest + "\",\"job\":4294967300}";
        foreach (ChromeCommand row in rows.Commands.Values)
        {
            CommandArgument[] arguments = row.Arguments.Where(CallLine.Written).ToArray(); string Kind(CommandArgument one) => one.Kind.TrimEnd('?');
            string?[] samples =
            {
                null, data, "[" + data + "," + data + "]", Window2Digest, "sha256:" + Window2Digest,
                arguments.Length == 0 ? null : string.Join(CallLine.Join, arguments.Select(_ => data)),
                arguments.Length == 0 ? null : string.Join(CallLine.Join, arguments.Select(one => numbered.Contains(Kind(one)) ? "4294967300" : Kind(one).Contains("Digest", StringComparison.Ordinal) ? Window2Digest : data)),
            };
            foreach (string? argument in samples)
            {
                string line = CallLine.Echo(row.Id, argument);
                foreach (string? said in new[] { null, row.Label + ": " + data, row.Label + " · job 4294967300 · " + data, CallLine.Echo(row.Id, data) + " · it is done" })
                {
                    RecordRow told = ConsoleRecord.Of(line, said, rows); Window2Plain(told.What, line); Check(told.What.StartsWith(row.Label, StringComparison.Ordinal), $"\"{told.What}\" does not name {row.Id}");
                    // The form behind the row keeps it, and what the row does not say is not offered again.
                    if (told.Form != null) Equal(told.Form, line); Check(argument == null || told.Again == null, "offered again: " + line); walked++;
                }
            }
            // A small number is the program's own too, where the row's kind of argument says so; a name that the solver gave stays.
            if (arguments.Length > 0 && !RecordingCall.Is(row.Id) && !Presses.OfPreview(row.Id))
            {
                string[] parts = arguments.Select((one, at) => numbered.Contains(Kind(one)) ? "7" : "name" + (char)('a' + at)).ToArray();
                string what = ConsoleRecord.Of(CallLine.Echo(row.Id, string.Join(CallLine.Join, parts)), null, rows).What, names = string.Join(CallLine.Join, parts.Where(part => part != "7"));
                Equal(what, row.Label + (names.Length > 0 ? ": " + names : ""), row.Id);
            }
        }
        Check(walked > 3 * 6 * 200, $"{walked} rows");
        // A line that is of no row: a notice, a refusal, an error, a run's first line.
        foreach ((string line, string what) in new[]
        {
            ("- Filter: " + data + " · 30 pieces", "Filter · 30 pieces"), ("! " + data, ConsoleRecord.Wordless), ("x Repair preview #12: it is gone", "Repair preview: it is gone"), ("- the preview 4294967300 was dropped", "the preview was dropped"), ("! preview 3 is not presented", "preview is not presented"), ("- preview 12 was replaced by 13", "preview was replaced"), ("- Preview 7 is not pending", "Preview is not pending"),
            ("run of a.6cs · tool.m.e3 · job 13", "run of a.6cs · tool.m.e3"), ("- the library (" + Window2Digest + ") is read", "the library is read"), ("! it stopped: " + data[..40], "it stopped"),
            ("- members [\"a\",\"b\"]", "members a, b"), (CallLine.Echo("no.such.row", data + ":a"), "no.such.row(\"a\");"),
            // What only looks like it stays: a word of turns, a set, a list of numbers, a seed, steps and a short mark.
            ("- the macro returned word[+1, -12]", "the macro returned word[+1, -12]"), ("- {A, B} and [1,2]", "{A, B} and [1,2]"), ("- seed 12345678901234, 50 steps", "seed 12345678901234, 50 steps"), ("- words_1 (cde8bd454fe7)", "words_1 (cde8bd454fe7)"), ("- Macro job 7 is saved", "Macro job 7 is saved"),
            // And what a script returned is the solver's.
            ("= " + data, data),
        }) Equal(ConsoleRecord.Of(line, null, rows).What, what, line);
        Equal(ConsoleRecord.Of(CallLine.Echo("session.scramble", "12345678901234:50:2"), null, rows).What.EndsWith("12345678901234:50:2", StringComparison.Ordinal), true, "the solver's own seed");
        Equal(ConsoleRecord.Of(CallLine.Echo("macro.select", "job 7"), null, rows).What, rows.Commands["macro.select"].Label + ": job 7", "the name of the solver's macro");
        // A typed line stays as it was typed, and why it ran nothing is in words.
        Equal(ConsoleRecord.Of("> f(" + data + ")", "it is gone: " + data, rows).What, "f(" + data + ") did not run: it is gone");
    }

    // The same by a receipt of the session, as the window writes it.
    private static void Window2AReceiptIsToldInWords()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open());
        feed.Take(session.Did("filter.preview", null, args: new { predicate = new { digest = Window2Digest, job = 4294967300 }, revision = 3 }));
        feed.Take(session.Did("filter.apply", null, args: new { preview = 5 }));
        CommandRegistry rows = K2KeysRegistry(); foreach ((int at, string row) in new[] { (0, "filter.preview"), (1, "filter.apply") }) Equal(ConsoleRecord.Of(feed.Console, at, rows).What, rows.Commands[row].Label);
        Check(ConsoleRecord.Of(feed.Console, 0, K2KeysRegistry()).Form!.Contains(Window2Digest, StringComparison.Ordinal), "the form lost its argument");
        Check(WindowUi("InspectorPanels").Contains("RecordRow said = ConsoleRecord.Of(Model, at, rows);", StringComparison.Ordinal), "the panel has another place for its words");
    }

    // After Escape the line went on to say how to commit the preview that was gone.
    private static void Window2ALineFollowsItsPreview()
    {
        static string? Now(OpenWord word, string? result) { using var json = System.Text.Json.JsonDocument.Parse(result ?? "null"); return word.Now(json.RootElement); }
        static string Is(string state, ulong? id) => "{\"state\":\"" + state + "\",\"preview\":" + (id?.ToString() ?? "null") + "}";
        const string line = "the macro returned word[+1, +3] (process); ", older = " · it ran the activated version, not the text that is shown";
        foreach ((string? then, string? says) in new (string?, string?)[]
        {
            (Is("preview", 7), null), (Is("committed", 7), OpenWord.Committed), (Is("value", null), OpenWord.Over), (Is("void", null), OpenWord.Over), (Is("void", 7), OpenWord.Over),
            (Is("preview", 8), OpenWord.Over), (Is("committed", 8), OpenWord.Over), (null, OpenWord.Over),
        })
        {
            var word = new OpenWord(); Equal(Now(word, null), null); Equal(Now(word, Is("value", null)), null, "no preview was open"); Equal(Now(word, Is("preview", 7)), null, "it is open now");
            Equal(Now(word, then), says, then ?? "another solve"); Equal(Now(word, then), null, "it is said twice");
        }
        // The line that is shown, and the one that a script has that is not.
        var lines = new ScriptLines(); var left = new RunLeft("[1,3]", "Word"); lines.Leaves("a", "aa", new SaidLine(line + OpenWord.Open + older, left)); lines.Leaves("b", "bb", new SaidLine("activated: tree")); lines.Previews(OpenWord.Over);
        Equal(lines.Back("a", "aa"), new SaidLine(line + OpenWord.Over + older, left)); Equal(lines.Back("b", "bb").Text, "activated: tree"); Check(!lines.Back("a", "aa").Text.Contains("Ctrl+", StringComparison.Ordinal), "it names the key");
        Equal(OpenWord.Said("activated: tree", OpenWord.Over), "activated: tree");
        string panel = WindowShell("Editor/EditorPanel"), pump = K2P4Body(panel, "private void Pump()\n    {"); Check(panel.Contains("(process); {OpenWord.Open}", StringComparison.Ordinal) && !panel.Contains("it is the open preview", StringComparison.Ordinal), "the sentence is written in another place too");
        K2P4InOrder(pump, "before the newest run is told", "if (!_poll.Takes(answer, _lines, _status.Text, line =>", "Say(line);", "Holds(value);", "_says);", "Shown(run, result);");
    }

    // The seam's cross was drawn on an open drawer. Whatever is drawn over a view's picture stands in the one layer under the drawers: every
    // file of the window and of the shell is read, and what goes to the bottom of the overlays is a window, not a sign.
    private static void Window3NoSignLiesOverADrawer()
    {
        string frame = WindowUi("ChromeFrame"); K2P4InOrder(frame, "the layers of the frame", "Build();", "foreach (Control layer in new[] { Signs, drawers, Overlays })");
        Check(frame.Contains("Drawer(drawers, middle,", StringComparison.Ordinal), "the drawer stands in another layer");
        var signs = new List<string>();
        foreach (string file in new[] { "tools/looklab/app/Chrome/Ui", "renderer/shell/project" }.SelectMany(folder => Directory.GetFiles(Path.Combine(Root, folder), "*.cs", SearchOption.AllDirectories)).Where(file => !file.Contains(".godot", StringComparison.Ordinal)))
        {
            string text = File.ReadAllText(file), name = Path.GetFileName(file); if (text.Contains("Signs.AddChild(", StringComparison.Ordinal)) signs.Add(name);
            Check(name == "ShellAdapters.Record.cs" || !text.Contains("Overlays.MoveChild(", StringComparison.Ordinal), name + " puts a sign over the drawers");
        }
        signs.Sort(StringComparer.Ordinal); Sequence(signs.ToArray(), new[] { "ShellAdapters.Find.cs", "ShellAdapters.Marks.cs", "ShellAdapters.Piece.cs", "ShellAdapters.Signs.cs", "ShellAdapters.Strip.cs", "ShellGrip.cs" }, "the signs over a view");
    }

    // The same through the panel's poll, with the host's own answers: the preview of a run opens, and then it is committed, cancelled, replaced by the
    // next run's or left with its solve. The sentence goes each time, from the line that is shown and from that of a script that is not.
    private static void Window3ThePollTakesTheSentenceBack()
    {
        static string Left(params (string, object?)[] set) => K2P4Real("program with an input", "program", set);
        const string line = "the macro returned word[+1, +3] (process); ", none = """{"others":null,"result":null,"run":null,"session":2,"version":1}""";
        ulong other = JsonDocument.Parse(Left()).RootElement.GetProperty("result").GetProperty("preview").GetUInt64() + 5;
        foreach ((string what, string then, string says) in new[]
        {
            ("committed", Left(("result.state", "committed")), OpenWord.Committed), ("cancelled", Left(("result.state", "void")), OpenWord.Over), ("cancelled, and its value is left", Left(("result.state", "value"), ("result.preview", null)), OpenWord.Over),
            ("replaced", Left(("run.job", 77), ("result.job", 77), ("result.preview", other)), OpenWord.Over), ("another solve", none, OpenWord.Over),
        })
        {
            var poll = new RunPoll(); var lines = new ScriptLines(); string shown = "", before = none.Replace("\"session\":2", "\"session\":1", StringComparison.Ordinal);
            bool Polls(string answer) => answer != poll.Answer && poll.Takes(answer, lines, shown, now => shown = now);
            Polls(before); Check(Polls(Left()), "the preview is not told"); Equal(shown, "", "nothing was said of a preview");
            shown = line + OpenWord.Open; lines.Leaves("b", "bb", new SaidLine(line + OpenWord.Open)); Check(!Polls(Left()), "nothing new"); Equal(shown, line + OpenWord.Open, "it is open still");
            if (then == none) poll.Leave(); // the panel lets go of the solve that was left
            Check(Polls(then), what + " is not told"); Equal((shown, lines.Back("b", "bb").Text), (line + says, line + says), what); Check(!Polls(then), what + " is told twice");
        }
    }

    // A text with a mistake in line 3 was told that it exports nothing.
    private static void Window2TheMistakeComesFirst()
    {
        (int, int, string)[] none = Array.Empty<(int, int, string)>(), found = { (0, 0, "the text does not read"), (3, 41, "`;` is missing"), (5, 1, "another") };
        const string nothing = "the macro exports no function or command to check";
        foreach (bool exports in new[] { false, true })
        {
            Equal(EditorWords.Unchecked(true, found, exports, "refused"), "not activated: " + EditorWords.Mistake(3, 41, "`;` is missing")); Equal(EditorWords.Unchecked(false, found, exports, "refused"), "not checked: " + EditorWords.Mistake(3, 41, "`;` is missing"));
            Equal(EditorWords.Unchecked(true, found.Take(1).ToArray(), exports, null), "not activated: the text does not read");
        }
        Equal(EditorWords.Unchecked(true, none, false, "refused"), "not activated: " + nothing); Equal(EditorWords.Unchecked(false, none, false, "refused"), nothing);
        Equal(EditorWords.Unchecked(true, none, true, "refused"), "not activated: refused"); Equal(EditorWords.Unchecked(false, none, true, "refused"), "not checked: refused");
        string panel = WindowShell("Editor/EditorPanel"); Check(!panel.Contains("exports no function", StringComparison.Ordinal), "the panel has the sentence of its own");
        K2P4InOrder(K2P4Body(panel, "private void Take()\n    {"), "the mistakes of the text are there by then", "Diagnosed(found.Diagnosis);", "if (found.Of.Candidate) Candidate(found);");
    }

    // With no view chosen End and PageDown went to Local and changed it: the raw view's keys are in no key map, so rule (1) of the table missed them.
    private static void Window2TheRawViewsKeysNeedAView()
    {
        var raw = new RawView(); string[] all = { RawView.RawKey, RawView.AntipodeKey, RawView.NarrowKey, RawView.WidenKey }; string Has() => string.Join(" ", all.Where(key => raw.Has(key)));
        Equal(Has(), "Home End"); raw.Toggle(); Equal(Has(), "Home End PageUp PageDown"); raw.Toggle(); Equal(Has(), "Home End"); foreach (string? key in new[] { null, "ArrowUp", "KeyH" }) Check(!raw.Has(key), "the raw view has " + key);
        foreach (InputPlace place in new[] { InputPlace.Nowhere, InputPlace.Panel }) Equal(InputRoutes.Of(place, new(false, ViewOnly: true)), new KeyRoute(InputTo.Nobody, true), "a raw view's key acts from " + place);
        Equal(InputRoutes.Of(InputPlace.View, new(false, ViewOnly: true)).To, InputTo.Window, "a view that was chosen has them"); Equal(InputRoutes.Of(InputPlace.Editor, new(false, ViewOnly: true)).To, InputTo.Editor, "the text loses End");
        // A key that the solver bound in the whole window is that row's.
        K2P4InOrder(K2P4Body(WindowShell("Shell.Input"), "private KeyAsk Ask(InputEventKey key)\n    {"), "the key's asks", "var viewOnly = (rows.Any(", "|| ShellJumble.On && ShellRaw.Has(key))", "_frame.Keys?.Resolve(name, _frame.KeyContexts()) == null;");
        string shell = WindowShell("D02/ShellRaw"); K2P4InOrder(shell, "one answer to whose key it is", "public static bool Has(InputEventKey key)", "ShellTurn.Cap is not null && Model.Has(KeyChord.Code(key.PhysicalKeycode));", "public static bool Follow(InputEventKey key)", "key.Pressed ? !Has(key)", "return false;");
    }

    // The line "A script's drawing is out of date" lay over the views' two corner buttons, as every other state's did.
    private static void Window2TheBandTakesNoControl()
    {
        (float, float, float) global = (50, 248, 235), local = (258, 456, 235), under = (50, 456, 640);
        Equal((FrameFit.Covered(global, (50, 456, 266)), FrameFit.Covered(local, (50, 456, 266)), FrameFit.Covered(under, (50, 456, 266))), (31, 31, 0), "the views at the top, and one below them");
        Equal((FrameFit.Covered(global, (258, 456, 266.5f)), FrameFit.Covered(local, (258, 456, 266.5f))), (0, 32), "a drawer covers the first view"); Equal(FrameFit.Covered((50, 248, 240), (50, 456, 235)), 0);
        string parts = WindowUi("FrameParts"), frame = WindowUi("ChromeFrame"), place = K2P4Body(parts, "private void PlaceBand()\n    {");
        // Each time the band is laid out, and when it goes.
        K2P4InOrder(place, "the band", "if (bandPart is not { Visible: true } part)", "Cover(view, 0); return;", "part.Size = ", "FrameFit.Covered(");
        K2P4InOrder(frame, "the marks", "public int Covered {", "Marks.Position = new Vector2(tokens.Px(\"space.3\"), tokens.Px(\"space.3\") + value);"); Equal(frame.Split("Marks.Position").Length, 2, "the marks have another place too");
        K2P4InOrder(frame, "a closed opening's panel", "int below = Math.Max(height, frame.Local.Covered);", "new Rect2(0, below, Size.X,"); Check(parts.Contains("localLayout.QueueSort();", StringComparison.Ordinal), "the panel is not laid out again");
    }
    // Tab left the finder and the sheet of a new solve, and Enter then pressed what lay behind them. Each sheet, question, menu and finder is
    // walked in the engine by the mode k2-numbers (K2SmallUi.Sheets); here, that none of the window's own can be without their shared rule.
    private static void Window3TheKeyboardStaysInASheet()
    {
        string shared = WindowUi("CommandPalette"), rule = K2P4Body(shared, "public sealed override void _Input(InputEvent input)\n    {");
        K2P4InOrder(rule, "the keyboard", "Heard(input);", "if (!IsOpen ||", "if (owner != null && !Holds(owner))", "behind = owner; owner.ReleaseFocus(); owner = null;", "Round(owner, back); GetViewport().SetInputAsHandled();", "owner.SetFocusNeighbor(side, owner.GetPathTo(owner));");
        K2P4InOrder(K2P4Body(shared, "public void Close()\n    {"), "what had the keyboard", "Visible = false;", "had.GrabFocus();", "Safe.Raise(Closed);");
        var sheets = new List<string>();
        foreach (string folder in new[] { "tools/looklab/app/Chrome/Ui", "renderer/shell/project" })
            foreach (string file in Directory.GetFiles(Path.Combine(Root, folder), "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(Path.DirectorySeparatorChar + "obj" + Path.DirectorySeparatorChar, StringComparison.Ordinal)))
                foreach (Match sheet in Regex.Matches(File.ReadAllText(file), @"class (\w+) : (\w*(?:Overlay|Sheet|Question|Menu|Prompt|Dialog|PopupPanel))\b"))
                {
                    Equal(sheet.Groups[2].Value, "ChromeOverlay", sheet.Groups[1].Value + " is a sheet without the rule that they share"); sheets.Add(sheet.Groups[1].Value);
                }
        Check(sheets.Count >= 16 && sheets.Contains("QuestionSheet") && sheets.Contains("SolveQuestionSheet") && sheets.Contains("CommandPalette"), "the walk found only " + string.Join(", ", sheets));
    }

    // Esc said that it closed the innermost thing, and the whole message in Problems stood.
    private static void Window3EscapeClosesTheWholeMessage()
    {
        string panel = WindowUi("InspectorPanels");
        K2P4InOrder(panel, "the box", "public bool CloseWhole()", "Escaped = () => CloseWhole(),", "back.Pressed += () => CloseWhole();", "shut = () =>", "detail.Visible = back.Visible = false; scroll.Visible = true; shut = null;", "all.GrabFocus();");
        K2P4InOrder(WindowUi("ReadText"), "Esc in the text", "if (Escaped != null &&", "GetViewport().SetInputAsHandled(); Escaped(); return;", "bool goes");
    }
}
