using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P2, the shell's half: opening, resuming, closing, new, reset and practice of a solve. The rules are
// renderer/shell/project/SessionLifecycle.cs, run here against a host that takes and refuses requests as
// renderer/bridge/host/src/lifecycle.rs does. The window's own wiring is read from its source, because the lab does not
// build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P2Tests() => new (string, Action)[]
    {
        ("K2P2AStartResumesTheSolveInItsFolder", K2P2AStartResumesTheSolveInItsFolder),
        ("K2P2AFolderInUseOpensNothing", K2P2AFolderInUseOpensNothing),
        ("K2P2TheNoticeOfACutStepIsSaidOnce", K2P2TheNoticeOfACutStepIsSaidOnce),
        ("K2P2TheStartsNoticeWaitsForTheFrame", K2P2TheStartsNoticeWaitsForTheFrame),
        ("K2P2AnEndedHostIsLetGo", K2P2AnEndedHostIsLetGo),
        ("K2P2OnlyTheQuestionsOwnPressConfirms", K2P2OnlyTheQuestionsOwnPressConfirms),
        ("K2P2EachRowSendsWhatTheHostTakes", K2P2EachRowSendsWhatTheHostTakes),
        ("K2P2ARowSaysTheHostsReason", K2P2ARowSaysTheHostsReason),
        ("K2P2ACloseAsksAboutUnsavedTextFirst", K2P2ACloseAsksAboutUnsavedTextFirst),
        ("K2P2ASwitchAsksAboutUnsavedText", K2P2ASwitchAsksAboutUnsavedText),
        ("K2P2AnAnswerIsCarriedOutTextByText", K2P2AnAnswerIsCarriedOutTextByText),
        ("K2P2ASaveKeepsToItsOwnOpening", K2P2ASaveKeepsToItsOwnOpening),
        ("K2P2ARecoveryCopyBelongsToItsSolve", K2P2ARecoveryCopyBelongsToItsSolve),
        ("K2P2ACloseThatWasNotWholeIsTold", K2P2ACloseThatWasNotWholeIsTold),
        ("K2P2ASwitchTheHostMadeIsFollowed", K2P2ASwitchTheHostMadeIsFollowed),
        ("K2P2NothingOfTheEarlierSolveStays", K2P2NothingOfTheEarlierSolveStays),
        ("K2P2TheNextSolveStartsAnew", K2P2TheNextSolveStartsAnew),
        ("K2P2MarksBelongToTheirSolve", K2P2MarksBelongToTheirSolve),
        ("K2P2NoPickOrGripGoesAlong", K2P2NoPickOrGripGoesAlong),
        ("K2P2WhatTheStateListFoundIsCleared", K2P2WhatTheStateListFoundIsCleared),
        ("K2P2TheWindowFollowsThePuzzleThatIsOpen", K2P2TheWindowFollowsThePuzzleThatIsOpen),
        ("K2P2LearnsTryOpensItsLevelsFixture", K2P2LearnsTryOpensItsLevelsFixture),
        ("K2P2TheWindowClosesOnlyAfterItsQuestions", K2P2TheWindowClosesOnlyAfterItsQuestions),
        ("K2P2AnExitWithUnsavedTextKeepsTheWindow", K2P2AnExitWithUnsavedTextKeepsTheWindow),
        ("K2P2AnExitTheHostRefusedKeepsTheWindow", K2P2AnExitTheHostRefusedKeepsTheWindow),
        ("K2P2NoNewSurfaceIsMade", K2P2NoNewSurfaceIsMade),
    };

    private const string K2P2Source = "renderer/shell/project/";
    private static readonly UserEvent K2P2Press = UserEvent.Click(SessionLifecycle.QuestionInput);

    // The host as lifecycle.rs has it: the arguments that each row takes are read from its source, and what a row does
    // here is only the status that follows.
    private sealed class K2P2Host : ISolveHost
    {
        private static readonly string Rust = Repo("renderer/bridge/host/src/lifecycle.rs");
        public readonly List<string> Rows = new(), Inventories = new();
        public string? Folder, Session, Practice, Refuses, Notice, RefusesInventory;
        public ulong Revision = 7; public Func<int>? Unsaved;
        // The library and the handle that the window holds; Ended: they are gone, and no call may come. Before runs ahead of
        // a status, as the keys do that the host ends first.
        public readonly object Library = new(); public readonly IntPtr Handle = 5; public bool Ended; public Action? Before;
        public bool Is(object? library, IntPtr handle) => ReferenceEquals(library, Library) && handle == Handle;
        public string Stored = """{"active":null,"tabs":[],"preferences":{"theme":"ink"},"start_actions":["census"]}""";

        public static string[] Allowed(string row) =>
            Regex.Matches(Regex.Match(Rust, "\"" + Regex.Escape(row) + "\"(?: \\| \"[a-z.]+\")? => &\\[(.*?)\\]").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value).ToArray();

        private string Status(string more = "") => Folder == null ? """{"session":null,"root":"C:\\solves"}""" :
            $$"""{"folder":{{JsonSerializer.Serialize(Folder)}},"session":"{{Session}}","revision":{"session":"{{Session}}","epoch":{{Revision}}},"engine_revision":{{Revision}},"practice":{{(Practice == null ? "null" : $$"""{"session":{{JsonSerializer.Serialize(Practice)}},"fixture":"f1x"}""")}},"inventory":{{Stored}},"conflicts":[]{{more}}}""";

        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            Check(!Ended, "a call reaches the host after its end: " + request);
            using JsonDocument document = JsonDocument.Parse(request); JsonElement root = document.RootElement;
            if (!root.TryGetProperty("row", out JsonElement named)) { Equal(request, "{}", "a status asks for more"); Before?.Invoke(); return (true, Status(), ""); }
            string row = named.GetString()!; JsonElement args = root.GetProperty("args"); Rows.Add(request);
            string[] allowed = Allowed(row);
            Check(allowed.Length > 1, "lifecycle.rs names no arguments of " + row);
            foreach (JsonProperty argument in args.EnumerateObject()) Check(allowed.Contains(argument.Name), row + " does not take " + argument.Name);
            if (row != "session.resume" && !(args.TryGetProperty("confirm", out JsonElement confirm) && confirm.ValueKind == JsonValueKind.True))
                return (false, "", "KN5:input.confirmation_required: confirm the session action");
            // K2 P3, lifecycle.rs nothing_unsaved: no row leaves a session that has unsaved documents.
            if (row != "session.reset" && Unsaved?.Invoke() is > 0 and int unsaved) return (false, "", $"KN5:input.confirmation_required: this session has unsaved documents ({unsaved}): save or close them first");
            if (Refuses is { } why) return (false, "", why);
            if (row == "session.reset") Equal(args.GetProperty("session").GetString(), Session, "the reset names another session");
            else if (row == "session.practice" && Practice != null)
            {
                Equal((args.GetProperty("session").GetString(), args.GetProperty("fixture").GetString()), (Practice, "f1x"), "the practice copy is left for another solve");
                (Folder, Practice) = (Practice, null);
            }
            else
            {
                if (row == "session.practice") Practice = Folder;
                Folder = args.TryGetProperty("session", out JsonElement folder) ? folder.GetString() : "C:\\solves\\new";
                Session = "s" + Rows.Count;
            }
            Revision++;
            string more = Notice == null ? "" : ""","unfinished_step_dropped":true,"notice":"an unfinished step was dropped","recovery_folder":""" + JsonSerializer.Serialize(Notice);
            Notice = null;
            return (true, Status(more + ""","receipt":{}"""), "");
        }

        public (bool Taken, string Answer, string Why) Inventory(string request)
        {
            Check(!Ended, "a text reaches the host after its end");
            Inventories.Add(request);
            if (RefusesInventory is { } why) return (false, "", why);
            using JsonDocument document = JsonDocument.Parse(request);
            using JsonDocument now = JsonDocument.Parse(Status());
            Equal(document.RootElement.GetProperty("revision").GetRawText(), now.RootElement.GetProperty("revision").GetRawText(), "the text is written at another revision");
            Stored = document.RootElement.GetProperty("inventory").GetRawText();
            return (true, Status(), "");
        }

        public JsonElement Last => JsonDocument.Parse(Rows[^1]).RootElement;
        public string? Arg(string name) => Last.GetProperty("args").TryGetProperty(name, out JsonElement value) ? value.ToString() : null;
    }

    private static (K2P2Host Host, SessionLifecycle Life) K2P2Open(string folder = @"C:\solves\one", string? menu = @"C:\menu.json")
    {
        var host = new K2P2Host { Folder = folder, Session = "s0" };
        var life = new SessionLifecycle(host, menu) { Label = row => "[" + row + "]" };
        Equal(life.Follow(), null);
        return (host, life);
    }

    // The window's texts as P3 is to give them (ISolveTexts): the unsaved documents of a set, read from the solve that was
    // open then, one that still stands in an editor, and others that no open document has. Each call can be refused by the
    // text's name. A text without a file is left to the solve's folder, as where an opening shows those texts again.
    private sealed class K2P2Provider : ISolveTexts
    {
        private readonly DocumentSet set; private readonly string? session, epoch;
        public readonly List<Document> Apart = new(); public readonly List<string> Calls = new();
        public readonly Dictionary<string, string> NoSave = new(), NoDrop = new(), LosesDrop = new();
        public string? Held; public (string Id, string Text)? Typed; public Action<string>? During;
        public K2P2Provider(DocumentSet set, OpenSolve open) { this.set = set; (session, epoch) = (open.Session, open.Epoch); }
        public string? HandOver()
        {
            Calls.Add("hand over");
            if (Held == null && Typed is { } typed) { Equal(set.Edit(typed.Id, typed.Text), null); Typed = null; }
            return Held;
        }
        public IReadOnlyList<SolveText> Unsaved => set.Documents.Where(d => d.Dirty).Select(d => new SolveText(d, session, epoch)).Concat(Apart.Select(d => new SolveText(d, null, null))).ToArray();
        public string? Save(SolveText text, UserEvent? asked) => Do("save ", text, asked, NoSave) ?? (text.Document.Path == null ? null : set.Save(text.Document.Id));
        public string? DropRefusal(SolveText text) { Calls.Add("may drop " + text.Document.Name); return NoDrop.GetValueOrDefault(text.Document.Name); }
        public string? Drop(SolveText text, UserEvent? asked) => Do("drop ", text, asked, LosesDrop) ?? (Apart.Remove(text.Document) ? null : set.Close(text.Document.Id, true));
        private string? Do(string what, SolveText text, UserEvent? asked, Dictionary<string, string> refused)
        {
            Equal(asked, K2P2Press, "a text is saved or dropped without the press"); Calls.Add(what + text.Document.Name); During?.Invoke(Calls[^1]);
            return refused.GetValueOrDefault(text.Document.Name);
        }
    }

    private static K2P2Provider K2P2Give(K2P2Host host, SessionLifecycle life, DocumentSet set)
    {
        var texts = new K2P2Provider(set, life.Open); (string? session, ulong epoch) = (host.Session, host.Revision);
        life.Texts = () => texts; host.Unsaved = () => (host.Session, host.Revision) == (session, epoch) ? set.Documents.Count(d => d.Dirty) : 0;
        return texts;
    }

    private static DocumentSet K2P2Set(IDocumentStore? store = null) => new(store ?? new MemoryDocumentStore(), new SampleDocumentCompiler(DocumentTestModel, Array.Empty<SolvingState>()));

    // A script without a file, then a, b and c with theirs, each with one change that is not saved.
    private static (DocumentSet Set, MemoryDocumentStore Store) K2P2FourTexts()
    {
        var store = new MemoryDocumentStore(); DocumentSet set = K2P2Set(store); Equal(set.Edit(set.New(DocumentKind.Script).Id, "let u = 1;"), null);
        foreach (string name in new[] { "a", "b", "c" }) { store.Write(name + ".6cs", System.Text.Encoding.UTF8.GetBytes("old " + name)); Equal(set.Edit(set.Open(name + ".6cs")!.Id, "new " + name), null); }
        return (set, store);
    }

    // A text of the editor that no open document has: typed in no script, or in one of an earlier session.
    private static Document K2P2Loose() { DocumentSet set = K2P2Set(); set.New(DocumentKind.Script); Document loose = set.New(DocumentKind.Script); set.Edit(loose.Id, "let b = 2;"); return loose; }

    private static DocumentSet K2P2Texts()
    {
        DocumentSet set = K2P2Set();
        Document script = set.New(DocumentKind.Script);
        Equal(set.Edit(script.Id, "let a = 1;"), null);
        return set;
    }

    // Item 1: a start with a session folder resumes that solve; a new folder and a fixture's copy stay the measured run's.
    private static void K2P2AStartResumesTheSolveInItsFolder()
    {
        using var temp = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName;
        Check(!SessionLifecycle.Names(solve, null), "an empty folder is resumed"); Check(!SessionLifecycle.Names(null, null), "no folder is resumed");
        File.WriteAllText(Path.Combine(solve, "journal"), "");
        Check(SessionLifecycle.Names(solve, null) && SessionLifecycle.Names(solve, ""), "a solve's folder is not resumed");
        Check(!SessionLifecycle.Names(solve, "fixture.json"), "a fixture's copy is resumed as the solver's solve");
        var host = new K2P2Host(); var life = new SessionLifecycle(host, @"C:\menu.json");
        Equal(life.Start(), null, "a start that names no solve opens one");
        life.Named = solve; Equal(host.Rows.Count, 0, "the solve is opened before the window can show it"); Equal(life.Start(), new SolveCall(SolveEnd.Switched)); Equal((life.Open.Folder, life.Open.EngineRevision), (solve, 8ul));
        Equal(host.Last.GetProperty("row").GetString(), "session.resume"); Equal((host.Arg("session"), host.Arg("menu"), host.Arg("confirm")), (solve, @"C:\menu.json", null));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), shell = Repo(K2P2Source + "Shell.cs");
        Check(adapter.Contains("SessionLifecycle.Names(folder, Named(\"M600_SESSION_FIXTURE\"))", StringComparison.Ordinal) && adapter.Contains("lifecycle.Named = folder;", StringComparison.Ordinal), "the window's start resumes nothing");
        Check(shell.Contains("if (ShellAdapters.Lifecycle.Start(hostLibrary, _host) is { } started)", StringComparison.Ordinal), "the shell does not ask the lifecycle for its session");
    }

    // Item 1: a second start on a folder that is in use says so and opens nothing.
    private static void K2P2AFolderInUseOpensNothing()
    {
        var host = new K2P2Host { Refuses = "KN4:busy.session_locked: the session is open elsewhere: The process cannot access the file. (os error 33)" };
        var life = new SessionLifecycle(host, null);
        life.Named = @"C:\solves\one"; Equal(life.Start(), new SolveCall(SolveEnd.Refused, "the session is open elsewhere: The process cannot access the file."));
        Check(!life.Open.IsOpen, "a refused start opened a solve");
        Equal(life.Open.EngineRevision, 0ul, "a refused start has a revision, so the window takes it for a session");
        // A refused resume leaves the open solve as it is.
        (host, life) = K2P2Open(); host.Refuses = "KN4:busy.session_locked: the session is open elsewhere: in use";
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Refused); Equal(life.Open.Folder, @"C:\solves\one");
    }

    // Item 1: the notice about a cut last step is said with the opening that cut it, and names the recovery copy.
    private static void K2P2TheNoticeOfACutStepIsSaidOnce()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); host.Notice = @"C:\solves\two\recovery-1";
        Equal(life.Run(SessionLifecycle.Resume, "\"C:\\solves\\two\"", UserEvent.Key("Enter")).Words, @"an unfinished step was dropped. Recovery copy: C:\solves\two\recovery-1");
        Equal(life.Recovery, @"C:\solves\two\recovery-1"); Equal(host.Arg("session"), @"C:\solves\two", "a quoted path keeps its quotes");
        Equal(life.Follow(), null); Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", UserEvent.Key("Enter")).Words, null, "the notice is said again");
        // An opening that failed after it cut the step: the host's reason says both.
        host.Refuses = @"the menu differs; an unfinished step was dropped, recovery folder C:\solves\two\recovery-2";
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", UserEvent.Key("Enter")).Words, host.Refuses); Equal(life.Recovery, @"C:\solves\two\recovery-2");
    }

    // Read 1, P2-03: the host gives its notice, or its reason, to the first reader only. So the window's start asks for the
    // solve where the frame can show what comes back, asks once, and says it.
    private static void K2P2TheStartsNoticeWaitsForTheFrame()
    {
        var host = new K2P2Host { Notice = @"C:\solves\one\recovery-1" }; var life = new SessionLifecycle(host, null) { Named = @"C:\solves\one" };
        Equal((host.Rows.Count, life.Open.IsOpen), (0, false), "the notice is taken before it can be shown");
        Equal(life.Start(), new SolveCall(SolveEnd.Switched, @"an unfinished step was dropped. Recovery copy: C:\solves\one\recovery-1")); Equal(life.Start(), null, "the solve is opened twice"); Equal(host.Rows.Count, 1);
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string start = adapter.Split("public OpenedSession? Start(HostLibrary library, IntPtr host)")[1].Split("\n    }")[0], attach = adapter.Split("public void Attach(AdapterSeat seat)")[1].Split("\n    }")[0], ended = adapter.Split("private void Ended(")[1].Split("\n    }")[0];
        Check(!start.Contains(".Start(", StringComparison.Ordinal) && !start.Contains(".Run(", StringComparison.Ordinal) && start.Contains("return new OpenedSession(0);", StringComparison.Ordinal), "the solve is opened before the frame stands");
        int sheet = attach.IndexOf("seat.Frame.Overlays.AddChild(_sheet);", StringComparison.Ordinal), opens = attach.IndexOf("if (lifecycle.Start() is { } started)", StringComparison.Ordinal);
        Check(sheet > 0 && opens > sheet && attach.IndexOf("Ended(seat, lifecycle, started);", StringComparison.Ordinal) > opens, "the solve is opened before the window can ask or show, or its end is dropped");
        Check(Regex.IsMatch(ended, @"if \(call\.Words is \{ \} words\)\s*\{\s*seat\.Frame\.Say\(words, true\);"), "what the host says about the opening is not shown");
    }

    // Read 1, P2-01: a start that fails after the lifecycle began ends its host, and the frame that opens next finds no way to
    // it. A host that the lifecycle did not start with is no other way.
    private static void K2P2AnEndedHostIsLetGo()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); DocumentSet set = K2P2Texts(); K2P2Give(host, life, set); life.Named = @"C:\solves\two";
        Equal(life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", K2P2Press).End, SolveEnd.Asked);
        Check(life.StartedWith(host.Library, host.Handle), "the lifecycle does not know its own host");
        Check(!life.StartedWith(new object(), host.Handle) && !life.StartedWith(host.Library, 6) && !life.StartedWith(null, IntPtr.Zero), "another host passes for the one that it started with");
        life.LetGo(); host.Ended = true; int rows = host.Rows.Count;
        Check(!life.StartedWith(host.Library, host.Handle), "an ended host passes for a live one");
        Equal((life.Open, life.Question, life.Recovery, life.Fixture, life.Named), (OpenSolve.None, null, null, null, null), "something of the ended host's solve is kept");
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice })
        {
            Equal(life.Reason(row, @"C:\solves\two"), SessionRows.NoSession, row + " is offered without a host");
            Equal(life.Run(row, @"C:\solves\two", K2P2Press), new SolveCall(SolveEnd.Refused, SessionRows.NoSession));
        }
        Equal(life.Reason(SessionLifecycle.Exit, null), null, "the window cannot close"); Equal(life.Start(), null); Equal(life.Follow(), SessionRows.NoSession);
        Sequence(life.AskUnsaved()!.Answers, new[] { "Discard", "Cancel" }); Equal((host.Rows.Count, host.Inventories.Count), (rows, 0));
        // The window: every teardown detaches before the host is destroyed, and an attachment asks for its own host first.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), close = Repo(K2P2Source + "Shell.cs").Split("private void CloseCore()")[1].Split("\n    }")[0];
        int detach = close.IndexOf("\n        ShellAdapters.Each(adapter => adapter.Detach());", StringComparison.Ordinal);
        Check(detach > 0 && close.IndexOf("library.Destroy(_host);", StringComparison.Ordinal) > detach, "a teardown before the attachment leaves the adapter with a destroyed host");
        Check(Regex.IsMatch(adapter, @"public void Detach\(\)\s*\{\s*LetGo\(\);") && Regex.IsMatch(adapter, @"private void LetGo\(\)\s*\{\s*_lifecycle\?\.LetGo\(\);\s*_lifecycle = null;"), "the adapter keeps the lifecycle of an ended host");
        Check(Regex.IsMatch(adapter, @"public void Attach\(AdapterSeat seat\)\s*\{\s*_seat = seat;\s*if \(_lifecycle\?\.StartedWith\(seat\.Library, seat\.Host\) != true\)\s*\{\s*LetGo\(\);"), "the adapter attaches to a host that it did not start with");
    }

    // Item 2: new, reset and practice ask first. No key, palette click, script or second press sends one, and nothing but the
    // question's own press puts the confirmation into a request.
    private static void K2P2OnlyTheQuestionsOwnPressConfirms()
    {
        foreach (var (row, argument) in new[] { (SessionLifecycle.New, (string?)null), (SessionLifecycle.Reset, null), (SessionLifecycle.Practice, @"C:\f\fixture.json") })
        {
            (K2P2Host host, SessionLifecycle life) = K2P2Open();
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is confirmed before it asked");
            Equal(life.Run(row, argument, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Row, life.Question.Title), (row, "[" + row + "]"));
            Sequence(life.Question.Answers, new[] { "Confirm", "Cancel" });
            foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette"), new UserEvent("script", SessionLifecycle.QuestionInput) })
                Equal(life.Run(row, SessionLifecycle.ConfirmArgument, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is confirmed by " + other);
            Equal(life.Run(SessionLifecycle.Exit, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, "a press confirms another row");
            Equal(host.Rows.Count, 0, row + " was sent before its confirmation");
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal((host.Rows.Count, host.Arg("confirm")), (1, "True"));
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, row + " is confirmed twice"); Equal(host.Rows.Count, 1);
            Equal(life.Run(row, row == SessionLifecycle.Practice ? null : argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); life.Decline();
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused, row + " runs after Cancel"); Equal(host.Rows.Count, 1);
        }
        (K2P2Host open, SessionLifecycle solve) = K2P2Open();
        foreach (string row in new[] { SessionLifecycle.Resume, SessionLifecycle.Exit }) Equal(solve.Run(row, @"C:\solves\two", null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly));
        Equal(open.Rows.Count, 0); Equal(solve.Run(SessionLifecycle.Exit, null, UserEvent.Key("Ctrl+Q")).End, SolveEnd.Leaves);
        // The press becomes the event in the button's own handler, and nowhere else in the shell.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Equal(Regex.Matches(adapter, @"UserEvent\.Click\(").Count, 1); Check(adapter.Contains("button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));", StringComparison.Ordinal), "the confirmation does not come from the button's press");
        foreach (string file in Directory.GetFiles(Path.Combine(Root, "renderer", "shell", "project"), "*.cs", SearchOption.AllDirectories).Where(f => !f.Contains("Lifecycle.cs", StringComparison.Ordinal) && !f.Contains(Path.DirectorySeparatorChar + "."  , StringComparison.Ordinal)))
            Check(!File.ReadAllText(file).Contains("session question", StringComparison.Ordinal) && !File.ReadAllText(file).Contains("SessionLifecycle.QuestionInput", StringComparison.Ordinal), Path.GetFileName(file) + " can press the question's Confirm");
    }

    // Item 2: the arguments of each row, as lifecycle.rs takes them (K2P2Host refuses any other).
    private static void K2P2EachRowSendsWhatTheHostTakes()
    {
        using var temp = new TestFolder();
        string solve = Directory.CreateDirectory(Path.Combine(temp.Path, "solve")).FullName;
        (K2P2Host host, SessionLifecycle life) = K2P2Open(solve);
        void Sent(string row, string? argument) { Equal(life.Run(row, argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); }
        Sent(SessionLifecycle.Reset, null); Equal((host.Arg("session"), host.Arg("menu")), ("s0", null));
        // A practice copy is a new folder beside the solve's; the same row leaves it.
        Directory.CreateDirectory(Path.Combine(temp.Path, "practice-1"));
        Equal(life.Run(SessionLifecycle.Practice, @"C:\f\fixture.json", UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { @"C:\f\fixture.json" });
        Sent(SessionLifecycle.Practice, @"C:\f\fixture.json");
        Equal((host.Arg("session"), host.Arg("fixture"), host.Arg("menu")), (Path.Combine(temp.Path, "practice-2"), @"C:\f\fixture.json", @"C:\menu.json"));
        Check(life.Open.Practice && life.Open.PracticeOf == solve, "the practice copy is not known as one");
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(life.Reason(row, @"C:\solves\two"), SessionLifecycle.InPractice);
        Equal(life.Reason(SessionLifecycle.Reset, null), null, "the host resets a practice copy");
        Equal(life.Run(SessionLifecycle.Practice, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { "Leave the practice copy and return to the solve." });
        Sent(SessionLifecycle.Practice, null); Equal((life.Open.Folder, life.Open.Practice), (solve, false));
        // The puzzle of a new solve: Standard unless the solver names Jumbling, and the question says which.
        foreach (var (argument, puzzle, line) in new[] { (null, "jumble-off", "Puzzle: Standard"), ("jumble-off", "jumble-off", "Puzzle: Standard"), ("Jumble-On", "jumble-on", "Puzzle: Jumbling") })
        {
            Equal(life.Run(SessionLifecycle.New, argument, UserEvent.Key("Enter")).End, SolveEnd.Asked); Sequence(life.Question!.Lines, new[] { line });
            Sent(SessionLifecycle.New, argument); Equal((host.Arg("puzzle"), host.Arg("session"), host.Arg("menu")), (puzzle, null, @"C:\menu.json"));
        }
        // The palette's typed line gives a path whole, with its spaces, in quotes or without.
        CommandRegistry registry = LabRegistry();
        foreach (string line in new[] { @"> session.resume C:\my solves\one", "> session.resume \"C:\\my solves\\one\"" })
        {
            Equal(life.Run(SessionLifecycle.Resume, CallLine.Read(line, registry)!.Argument, UserEvent.Click("command palette")).End, SolveEnd.Switched); Equal(host.Arg("session"), @"C:\my solves\one");
        }
        Equal(CallLine.Read(@"> session.practice C:\my fixtures\fixture.json", registry)!.Argument, @"C:\my fixtures\fixture.json"); Equal(CallLine.Read("> session.new jumble-on", registry)!.Argument, "jumble-on");
        // The command table names the puzzle too (owner, 24 December 2026), in the host's own words and as optional.
        CommandArgument named = registry.Commands[SessionLifecycle.New].Arguments.Single(a => a.Name == "puzzle"); Check(named.Kind.EndsWith('?'), "a new solve needs its puzzle");
        Sequence(named.Kind.TrimEnd('?').Split('|'), Regex.Matches(Regex.Match(Repo("renderer/bridge/host/src/turns.rs"), @"pub const NAMES: \[&'static str; 2\] = \[(.*?)\];").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value), "the table names other puzzles than the host");
        // Without a twist menu of the window's own the host takes the open solve's.
        (host, life) = K2P2Open(solve, null); Sent(SessionLifecycle.New, null); Equal(host.Arg("menu"), null);
    }

    // Item 6: a refused row shows the host's own reason, and what the window knows before it says in the host's words.
    private static void K2P2ARowSaysTheHostsReason()
    {
        string rust = Repo("renderer/bridge/host/src/lifecycle.rs");
        foreach (string words in new[] { SessionLifecycle.NeedsFolder, SessionLifecycle.NeedsFixture, SessionLifecycle.NeedsSolve, SessionLifecycle.InPractice, SessionLifecycle.MeasuredRun, SessionLifecycle.NoSolve, SessionLifecycle.Puzzles })
            Check(rust.Contains(words, StringComparison.Ordinal), "the host does not say: " + words);
        Equal(SessionLifecycle.Plain("KN5:input.confirmation_required: confirm the session action"), "confirm the session action");
        Equal(SessionLifecycle.Plain("a twist menu is required"), "a twist menu is required"); Equal(SessionLifecycle.Plain("persistence.disk_full: no space (os error 112)"), "no space");
        Equal(SessionLifecycle.Plain(@"reset has unknown_outcome, recovery folder C:\r"), @"reset has an unknown outcome, recovery folder C:\r");
        Equal(SessionLifecycle.Plain("KN4:persistence.unknown_outcome: the write did not answer"), "its outcome is unknown: the write did not answer");
        var idle = new SessionLifecycle(new K2P2Host(), null); Equal(idle.Follow(), null); Equal(idle.Open.Root, @"C:\solves");
        Equal(idle.Reason(SessionLifecycle.Reset, null), SessionRows.NoSession); Equal(idle.Reason(SessionLifecycle.Practice, "f"), SessionLifecycle.NeedsSolve); Equal(idle.Reason(SessionLifecycle.Resume, " "), SessionLifecycle.NeedsFolder);
        Equal(idle.Reason(SessionLifecycle.New, "hard"), SessionLifecycle.Puzzles); Equal(idle.Reason(SessionLifecycle.New, null), null); Equal(idle.Reason(SessionLifecycle.Exit, null), null);
        var measured = new SessionLifecycle(new K2P2Host(), null) { Measured = true };
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(measured.Reason(row, null), SessionLifecycle.MeasuredRun);
        Equal(measured.Reason(SessionLifecycle.Reset, null), SessionLifecycle.NoSolve);
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Reason(SessionLifecycle.Practice, null), SessionLifecycle.NeedsFixture);
        life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")); host.Refuses = @"reset has unknown_outcome, recovery folder C:\solves\one\recovery-9";
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).Words, @"reset has an unknown outcome, recovery folder C:\solves\one\recovery-9"); Equal(life.Recovery, @"C:\solves\one\recovery-9");
        Check(Regex.IsMatch(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), @"private void Went\([^)]*\)\s*\{\s*if \(call is \{ End: SolveEnd\.Asked or SolveEnd\.Refused, Words: \{ \} why \}\)\s*\{\s*Refuse\(seat, command, why\);"), "a refused row says nothing");
    }

    // Item 3: unsaved text is asked about before anything ends.
    private static void K2P2ACloseAsksAboutUnsavedTextFirst()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.AskUnsaved(), null, "a window without documents asks");
        DocumentSet set = K2P2Texts(); K2P2Give(host, life, set); Document script = set.Documents[1]; string name = script.Name;
        SolveQuestion asks = life.AskUnsaved()!; Equal((asks.Row, asks.Title), (SessionLifecycle.Exit, "Unsaved changes")); Sequence(asks.Answers, new[] { "Save", "Discard", "Cancel" }); Sequence(asks.Lines, new[] { name, "Save keeps them with the solve." });
        Equal(life.AnswerUnsaved("Cancel", K2P2Press), new SolveCall(SolveEnd.Stays)); Check(life.AskUnsaved() != null, "a cancelled close is not asked about again"); Equal(host.Inventories.Count, 0);
        // A solve that cannot take the text closes nothing and says why; one that takes it keeps the text, and what the window
        // does not hold. The host's document goes only then.
        host.RefusesInventory = "the session revision changed"; Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Refused, name + ": the session revision changed")); Check(life.AskUnsaved() != null && set.Documents.Contains(script), "a failed save lets the window close, or drops the text");
        host.RefusesInventory = null; Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Leaves)); Check(!set.Documents.Contains(script), "the host still counts the text, so it refuses the close");
        using JsonDocument kept = JsonDocument.Parse(host.Stored); JsonElement tab = kept.RootElement.GetProperty("tabs")[0];
        Equal((tab.GetProperty("id").GetString(), tab.GetProperty("text").GetString(), tab.GetProperty("dirty").GetBoolean()), (script.Id, "let a = 1;", true));
        Equal((tab.GetProperty("file").ValueKind, tab.GetProperty("saved").ValueKind), (JsonValueKind.Null, JsonValueKind.Null)); Equal(kept.RootElement.GetProperty("tabs").GetArrayLength(), 1, "the session's own document is kept as a text");
        Equal((kept.RootElement.GetProperty("preferences").GetRawText(), kept.RootElement.GetProperty("start_actions").GetRawText()), ("""{"theme":"ink"}""", """["census"]"""));
        // Discard writes nothing. The answer is good for the close that it was given for, and for no later one.
        (host, life) = K2P2Open(); K2P2Give(host, life, K2P2Texts()); life.AskUnsaved(); Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Leaves)); Equal(host.Inventories.Count, 0);
        K2P2Give(host, life, K2P2Texts()); Equal(life.AskUnsaved(), null, "the answered question is asked again"); Check(life.AskUnsaved() != null, "one answer lets every later close go");
        // With no solve open there is nowhere to keep the text, and Save is not offered; nor does it do anything.
        var idle = new SessionLifecycle(host = new K2P2Host(), null); set = K2P2Texts(); K2P2Give(host, idle, set); asks = idle.AskUnsaved()!; Sequence(asks.Lines, new[] { name, "No solve is open to keep them." }); Sequence(asks.Answers, new[] { "Discard", "Cancel" });
        Equal(idle.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Stays)); Equal((host.Inventories.Count, set.Documents.Count), (0, 2));
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("Texts = () => _texts }", StringComparison.Ordinal) && adapter.Contains("public void Texts(ISolveTexts texts) => _texts = texts;", StringComparison.Ordinal) && adapter.Contains("Went(seat, lifecycle, question.Row, lifecycle.AnswerUnsaved(word, pressed), () => _close?.Invoke());", StringComparison.Ordinal), "the part that holds the documents cannot give them");
    }

    // Item 4: a switch loses no text. The row's question names what the row does and the unsaved texts of the solve that it
    // leaves, and only its own Save or Discard sends the row.
    private static void K2P2ASwitchAsksAboutUnsavedText()
    {
        foreach (var (row, argument, does) in new[] { (SessionLifecycle.New, "jumble-on", "Puzzle: Jumbling"), (SessionLifecycle.Resume, @"C:\solves\two", @"C:\solves\two"), (SessionLifecycle.Practice, @"C:\f\fixture.json", @"C:\f\fixture.json") })
        {
            (K2P2Host host, SessionLifecycle life) = K2P2Open(); DocumentSet set = K2P2Texts(); K2P2Provider texts = K2P2Give(host, life, set); string name = set.Documents[1].Name;
            Equal(life.Run(row, argument, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked), row);
            SolveQuestion asks = life.Question!; Equal((asks.Asks, asks.Row, asks.Title), (SolveAsks.Unsaved, row, "[" + row + "]")); Sequence(asks.Lines, new[] { does, "Unsaved changes", name, "Save keeps them with the solve." }); Sequence(asks.Answers, new[] { "Save", "Discard", "Cancel" });
            foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("command palette"), new UserEvent("script", SessionLifecycle.QuestionInput) })
                foreach (string word in new[] { "Save", "Discard" }) Equal(life.AnswerUnsaved(word, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is answered by " + other);
            Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed), row + " is confirmed past its texts"); Equal(life.AnswerUnsaved("Confirm", K2P2Press), new SolveCall(SolveEnd.Stays));
            Equal((life.Question, host.Rows.Count, host.Inventories.Count, string.Join(", ", texts.Calls)), (null, 0, 0, "hand over"), "a question that was left does something");
            // The solver's answer sends the row with its argument and, where the host wants it, with the confirmation.
            life.Run(row, argument, UserEvent.Key("Enter")); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Switched)); Equal((host.Rows.Count, host.Inventories.Count, host.Last.GetProperty("row").GetString()), (1, 1, row));
            Equal((host.Arg("confirm"), row == SessionLifecycle.New ? host.Arg("puzzle") : host.Arg(row == SessionLifecycle.Resume ? "session" : "fixture")), (row == SessionLifecycle.Resume ? null : "True", argument)); Equal(life.Fixture, row == SessionLifecycle.Practice ? argument : null);
            Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Stays), "one press sends the row twice"); Equal(host.Rows.Count, 1);
        }
        // A text that came after the question of a row is asked about before the row is sent. A reset leaves no session.
        (K2P2Host open, SessionLifecycle solve) = K2P2Open(); Equal(solve.Run(SessionLifecycle.New, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(solve.Question!.Asks, SolveAsks.Row); K2P2Give(open, solve, K2P2Texts());
        Equal(solve.Run(SessionLifecycle.New, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Asked)); Equal((solve.Question!.Asks, open.Rows.Count), (SolveAsks.Unsaved, 0)); Equal(solve.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Switched)); Equal((open.Rows.Count, open.Inventories.Count), (1, 0));
        K2P2Give(open, solve, K2P2Texts()); Equal(solve.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(solve.Question!.Asks, SolveAsks.Row); Equal(solve.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched);
        // The sheet: the answer's end goes the way of the row's, and the keyboard does not stand on Discard.
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("Went(seat, lifecycle, command, lifecycle.Run(command, argument, asked), () => Leave(seat));", StringComparison.Ordinal) && Regex.IsMatch(adapter, @"case SolveEnd\.Asked:\s*_sheet\?\.Ask\(lifecycle\.Question!\);\s*break;\s*case SolveEnd\.Leaves:\s*leaves\(\);\s*break;\s*case SolveEnd\.Switched:\s*Ended\(seat, lifecycle, call\);"), "the answer about texts ends another way than its row");
        Check(adapter.Contains("buttons[question.Answers[0] == SessionLifecycle.DiscardWord ? ^1 : 0].GrabFocus();", StringComparison.Ordinal), "Enter drops the texts of a question that was just shown");
    }

    // K2 P3 at the join: the answer goes to the owner of the texts one by one, for a switch and for a close. The row or the
    // close goes on only when every text has answered well. Else nothing is switched, closed or dropped, and the reason names
    // the text.
    private static void K2P2AnAnswerIsCarriedOutTextByText()
    {
        const string two = @"C:\solves\two", space = "KN4:persistence.disk_full: no space (os error 112)";
        foreach (string row in new[] { SessionLifecycle.Resume, SessionLifecycle.New, SessionLifecycle.Practice, SessionLifecycle.Exit })
        {
            bool close = row == SessionLifecycle.Exit; SolveCall goes = new(close ? SolveEnd.Leaves : SolveEnd.Switched); string? argument = row == SessionLifecycle.New ? null : two;
            K2P2Host host = null!; SessionLifecycle life = null!; DocumentSet set = null!; MemoryDocumentStore store = null!; K2P2Provider texts = null!; string untitled = "";
            void Begin() { (host, life) = K2P2Open(); (set, store) = K2P2FourTexts(); texts = K2P2Give(host, life, set); untitled = set.Documents[1].Name; }
            void Saved() { Begin(); foreach (string name in new[] { "a.6cs", "b.6cs", "c.6cs" }) Equal(set.Save(name), null); Equal(set.Close(set.Documents[1].Id, true), null); }
            // The names that the question lists, after the hand-over that comes first.
            string Asked()
            {
                texts.Calls.Clear();
                if (close) Check(life.AskUnsaved() != null, "the close does not ask"); else Equal(life.Run(row, argument, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Asked), row);
                Sequence(texts.Calls, new[] { "hand over" }, row + ": what was typed last is not taken over first"); texts.Calls.Clear(); return life.Question!.Lines[^2];
            }
            string File(string name) => System.Text.Encoding.UTF8.GetString(store.Read(name + ".6cs")!);
            void Stays(string when, int inventories = 0) => Equal((host.Rows.Count, host.Inventories.Count, life.Open.Folder, texts.Calls.Count(c => c.StartsWith("drop ", StringComparison.Ordinal)), set.Documents.Count), (0, inventories, @"C:\solves\one", 0, 5), row + ": something is switched, written or dropped after " + when);

            // All saved: each in its file, then all in the solve's folder as they are then. The text without a file goes last.
            Begin(); Equal(Asked(), untitled + ", a.6cs, b.6cs, c.6cs"); Equal(life.AnswerUnsaved("Save", K2P2Press), goes, row);
            Sequence(texts.Calls.Take(6), new[] { "save " + untitled, "save a.6cs", "save b.6cs", "save c.6cs", "may drop " + untitled, "drop " + untitled }, row); Equal((File("a"), File("b"), File("c")), ("new a", "new b", "new c")); Equal((host.Rows.Count, host.Inventories.Count), (close ? 0 : 1, 1));
            using (JsonDocument kept = JsonDocument.Parse(host.Inventories[0]))
                Sequence(kept.RootElement.GetProperty("inventory").GetProperty("tabs").EnumerateArray().Select(tab => (tab.GetProperty("text").GetString(), tab.GetProperty("dirty").GetBoolean(), tab.GetProperty("file").GetString())), new (string?, bool, string?)[] { ("let u = 1;", true, null), ("new a", false, "a.6cs"), ("new b", false, "b.6cs"), ("new c", false, "c.6cs") }, row + ": the solve keeps the texts as they were before the save");

            // One refused in the middle: what was saved stays saved, and the next answer is about the rest.
            Begin(); texts.NoSave["b.6cs"] = space; Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Refused, "b.6cs: no space"), row); Stays("a save that is refused");
            Sequence(texts.Calls, new[] { "save " + untitled, "save a.6cs", "save b.6cs" }, row); Equal((File("a"), File("b"), File("c"), life.Question, life.Answering), ("new a", "old b", "old c", null, false));
            texts.NoSave.Clear(); Equal(Asked(), untitled + ", b.6cs, c.6cs"); Equal(life.AnswerUnsaved("Save", K2P2Press), goes, row); Equal((File("b"), File("c"), host.Rows.Count), ("new b", "new c", close ? 0 : 1));
            // The same for a text that needs a file first, for a solve that takes none, and for one that cannot be read.
            Begin(); texts.NoSave[untitled] = "never saved · use Save as"; Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Refused, untitled + ": never saved · use Save as"), row); Stays("a text without a file");
            Begin(); host.RefusesInventory = "session inventory exceeds size limit"; Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Refused, untitled + ", a.6cs, b.6cs, c.6cs: " + host.RefusesInventory), row); Stays("a solve that takes no text", 1);
            // A save that says it went, over a text that still reads unsaved.
            Begin(); texts.During = call => { if (call == "save c.6cs") Equal(set.Edit("a.6cs", "newer a"), null); }; Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Refused, "a.6cs: its outcome is unknown"), row); Stays("a text that changed on the way");

            // A drop: every text is asked before the first one goes, and nothing is written.
            string[] names = { untitled, "a.6cs", "b.6cs", "c.6cs" };
            Begin(); Asked(); Equal(life.AnswerUnsaved("Discard", K2P2Press), goes, row); Sequence(texts.Calls.Take(8), names.Select(name => "may drop " + name).Concat(names.Select(name => "drop " + name)), row);
            Equal((File("a"), File("b"), File("c"), host.Inventories.Count, set.Documents.Count, host.Rows.Count), ("old a", "old b", "old c", 0, 1, close ? 0 : 1));
            Begin(); texts.NoDrop["b.6cs"] = "KN5:busy.document: a job of it runs"; Asked(); Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Refused, "b.6cs: a job of it runs"), row); Stays("a drop that is refused");
            texts.NoDrop.Clear(); Equal(Asked(), string.Join(", ", names)); Equal(life.AnswerUnsaved("Discard", K2P2Press), goes, row);
            // A drop that fails all the same stops there.
            Begin(); texts.LosesDrop["a.6cs"] = "KN9:x.y: gone"; Asked(); Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Refused, "a.6cs: gone"), row); Equal((host.Rows.Count, set.Documents.Count(d => d.Dirty), texts.Calls[^1]), (0, 3, "drop a.6cs"));

            // No text at all: nothing is asked about texts, and nothing is written.
            Saved();
            if (close) Equal(life.AskUnsaved(), null, "a close without unsaved text asks");
            else
            {
                Equal(life.Run(row, argument, UserEvent.Key("Enter")).End, row == SessionLifecycle.Resume ? SolveEnd.Switched : SolveEnd.Asked); Check(life.Question is null or { Asks: SolveAsks.Row }, row + " asks about no text");
                if (row != SessionLifecycle.Resume) Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press), goes); Equal(host.Rows.Count, 1);
            }
            Equal(host.Inventories.Count, 0); Check(texts.Calls.All(call => call == "hand over"), row + ": a text that is saved is saved or dropped");
            // What still stands in an editor is counted.
            Saved(); texts.Typed = ("b.6cs", "typed b"); Equal(Asked(), "b.6cs"); Equal(life.AnswerUnsaved("Save", K2P2Press), goes, row); Equal(File("b"), "typed b");

            // A second press while the first is carried out: another answer, a row and a close do nothing.
            Begin(); int during = 0;
            texts.During = call =>
            {
                during++; Check(life.Answering, "nothing says that an answer is carried out");
                foreach (string word in new[] { "Save", "Discard", "Cancel" }) Equal(life.AnswerUnsaved(word, K2P2Press), new SolveCall(SolveEnd.Stays), row + ": a second press is carried out during " + call);
                foreach (string other in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice, SessionLifecycle.Exit }) { Equal(life.Reason(other, two), SessionLifecycle.StillAnswering); Equal(life.Run(other, two, K2P2Press), new SolveCall(SolveEnd.Refused, SessionLifecycle.StillAnswering), other + " runs during " + call); }
                Equal(host.Rows.Count, 0, "the row is sent before every text has answered");
            };
            Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), goes, row); Equal((during, host.Rows.Count, host.Inventories.Count, life.Answering), (5, close ? 0 : 1, 1, false)); Equal(texts.Calls.Count(call => call.StartsWith("save ", StringComparison.Ordinal)), 4, "a text is saved twice");
            // An owner that fails stops the answer, and the window can ask again.
            Begin(); texts.During = _ => throw new InvalidOperationException("lost"); Asked(); bool thrown = false;
            try { life.AnswerUnsaved("Save", K2P2Press); } catch (InvalidOperationException) { thrown = true; }
            Check(thrown && !life.Answering, "a failed answer leaves the window waiting"); Stays("an owner that failed"); texts.During = null; Asked(); Equal(life.AnswerUnsaved("Save", K2P2Press), goes, row);
        }
        string holds = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("public bool Holds(Action close)")[1].Split("\n    }")[0];
        Check(Regex.IsMatch(holds, @"if \(lifecycle\.Answering\)\s*\{\s*return true;\s*\}\s*if \(lifecycle\.AskUnsaved\(\) is not \{ \} question\)"), "a close goes on while an answer is carried out");
    }

    // Read 1, P2-05: the host ends the keys on their way before it answers a status, and one of them may undo the opening. The
    // text of the solve that was left is not written into the one that is open then, and the solver is asked again.
    private static void K2P2ASaveKeepsToItsOwnOpening()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); DocumentSet set = K2P2Texts(); K2P2Provider texts = K2P2Give(host, life, set); string stored = host.Stored, name = set.Documents[1].Name;
        Sequence(life.AskUnsaved()!.Answers, new[] { "Save", "Discard", "Cancel" });
        host.Before = () => (host.Folder, host.Session, host.Revision) = (@"C:\solves\before", "sb", 40);
        Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Asked, SessionLifecycle.OtherTexts)); Equal(life.Open.Folder, @"C:\solves\before");
        Equal((host.Inventories.Count, host.Stored), (0, stored), "the text of one solve is written into another"); Check(set.Documents[1].Dirty && set.Documents[1].Text == "let a = 1;", "the text that was not saved is lost");
        Sequence(life.Question!.Lines, new[] { name, "The open solve does not have these texts." }); Sequence(life.Question.Answers, new[] { "Discard", "Cancel" }); Check(texts.Calls.All(call => call == "hand over"), "a text of the solve that was left is saved or dropped");
        Equal(life.AnswerUnsaved("Cancel", K2P2Press), new SolveCall(SolveEnd.Stays)); Check(life.AskUnsaved() != null, "the window closes without an answer");
        // A row that leaves this solve does not write that text into it either, and does not ask about it. It stays with its
        // owner, unsaved.
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Switched); Equal((host.Rows.Count, host.Inventories.Count, life.Question), (1, 0, null), "a question about the solve that was left stands"); Check(life.AskUnsaved() != null, "a text of an earlier opening is forgotten");
        // One that the undo leaves behind while the answer is on its way stops the row, whatever the answer was.
        foreach (string word in new[] { "Save", "Discard" })
        {
            (host, life) = K2P2Open(); texts = K2P2Give(host, life, set); Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Asked); host.Before = () => host.Revision = 41;
            Equal(life.AnswerUnsaved(word, K2P2Press), new SolveCall(SolveEnd.Refused, SessionLifecycle.OtherTexts)); Equal((host.Rows.Count, host.Inventories.Count, set.Documents.Count), (0, 0, 2)); Sequence(texts.Calls, new[] { "hand over" }, word);
        }
        // The same solve opened anew is another opening. Texts that were read from it are saved.
        (host, life) = K2P2Open(); K2P2Give(host, life, set); life.AskUnsaved(); host.Before = () => host.Revision = 41;
        Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Asked, SessionLifecycle.OtherTexts)); Equal(host.Inventories.Count, 0, "a text is written over a later opening of its solve");
        K2P2Give(host, life, set); Sequence(life.AskUnsaved()!.Answers, new[] { "Save", "Discard", "Cancel" }); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Leaves)); Equal(host.Inventories.Count, 1);
        // The solve goes between the last save and the write into its folder: nothing is written, and nothing is dropped.
        (host, life) = K2P2Open(); set = K2P2Texts(); texts = K2P2Give(host, life, set); life.AskUnsaved(); texts.During = _ => host.Revision = 41;
        Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Asked, SessionLifecycle.OtherTexts)); Equal((host.Inventories.Count, set.Documents.Count), (0, 2));
    }

    // Read 1, P2-02: the copy that a bad close names is one of the solve that is open, or the solve's own folder is named.
    private static void K2P2ARecoveryCopyBelongsToItsSolve()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open();
        string Where() => life.Closed(false, true, "the durable solve differs from the open solve", "")!.Lines[^1];
        void Resume(string folder, SolveEnd end = SolveEnd.Switched) => Equal(life.Run(SessionLifecycle.Resume, folder, K2P2Press).End, end);
        host.Notice = @"C:\solves\two\recovery-1"; Resume(@"C:\solves\two"); Equal(Where(), @"Recovery copy: C:\solves\two\recovery-1");
        Resume(@"C:\solves\three"); Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of the solve before");
        // The host goes back by itself.
        host.Notice = @"C:\solves\four\recovery-2"; Resume(@"C:\solves\four"); host.Folder = @"C:\solves\three"; Equal(life.Follow(), null);
        Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of the solve that an undo left");
        // A resume that failed after it made a copy: the solve that is open stays, and that copy is not its own.
        host.Refuses = @"the menu differs; an unfinished step was dropped, recovery folder C:\solves\five\recovery-3"; Resume(@"C:\solves\five", SolveEnd.Refused);
        Equal(Where(), @"Solve folder: C:\solves\three", "a failed close names the copy of a solve that did not open");
        host.Refuses = @"reset has unknown_outcome, recovery folder C:\solves\three\recovery-4"; life.Run(SessionLifecycle.Reset, null, K2P2Press); life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press);
        Equal(Where(), @"Recovery copy: C:\solves\three\recovery-4");
    }

    // Item 3: a close that was not whole, or whose end is unknown, is told in plain words with the copy to go back to.
    private static void K2P2ACloseThatWasNotWholeIsTold()
    {
        (_, SessionLifecycle life) = K2P2Open(); Equal(life.Closed(true, false, "", """{"pass":true,"whole":true}"""), null); Check(!life.Open.IsOpen, "a closed solve is open");
        (_, life) = K2P2Open(); SolveQuestion told = life.Closed(true, false, "", """{"pass":false,"whole":false,"reason":"KN4:persistence.disk_full: the journal could not be written (os error 112)"}""")!;
        Equal(told.Title, "The solve did not close whole"); Sequence(told.Lines, new[] { "the journal could not be written", @"Solve folder: C:\solves\one" }); Sequence(told.Answers, new[] { "Close" }); Check(!life.Open.IsOpen, "a released solve is open");
        // The host kept the solve: Cancel goes back to it.
        (K2P2Host host, life) = K2P2Open(); host.Notice = @"C:\solves\two\recovery-1"; life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press);
        told = life.Closed(false, true, "the durable solve differs from the open solve", "")!; Equal(told.Title, "The solve did not close");
        Sequence(told.Lines, new[] { "the durable solve differs from the open solve", @"Recovery copy: C:\solves\two\recovery-1" }); Sequence(told.Answers, new[] { "Close", "Cancel" }); Check(life.Open.IsOpen, "a solve that stayed open is gone");
        // Nobody knows: the control threw, or the host says so.
        Equal(life.Closed(false, true, "app.exit has unknown_outcome", "")!.Title, "It is not known whether the solve closed whole");
        Equal(life.Closed(false, false, "a call panicked", "")!.Title, "It is not known whether the solve closed whole"); Check(!life.Open.IsOpen, "a lost solve is open");
    }

    // An undo of session.new goes back to the earlier solve in the host; the window reads which solve that is.
    private static void K2P2ASwitchTheHostMadeIsFollowed()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); life.Run(SessionLifecycle.Reset, null, UserEvent.Key("Enter"));
        host.Folder = @"C:\solves\before"; host.Session = "sb"; host.Revision = 40;
        Equal(life.Follow(), null); Equal((life.Open.Folder, life.Open.Session, life.Open.EngineRevision), (@"C:\solves\before", "sb", 40ul)); Equal(life.Question, null, "a question about the earlier solve stands");
        Equal(life.Run(SessionLifecycle.Reset, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal(host.Rows.Count, 0);
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("seat.Feed.Received += receipt => _opened |= receipt.Opens;", StringComparison.Ordinal) && adapter.Contains("_lifecycle is not { Measured: false } lifecycle", StringComparison.Ordinal), "a switch that the host made is not noticed, or a measured run follows one");
    }

    // Item 4: every way to another solve goes through one function, which clears what the earlier one left.
    private static void K2P2NothingOfTheEarlierSolveStays()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), results = Repo(K2P2Source + "Shell.Results.cs"), shell = Repo(K2P2Source + "Shell.cs");
        string clear = adapter.Split("private void Clear(SessionLifecycle lifecycle)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "_sheet?.Close();", "ShellPick.Retire();", "ShellStatus.Switched(lifecycle.Open.Folder, lifecycle.Open.PracticeOf);", "ShellCards.Clear();", "ShellGrip.Drop();", "ShellSlice.Forget();", "ShellExplore.State.Set(false);", "ShellJumble.Host?.ForgetSolve();", "ShellSession.Restart();", "ShellSession.Practice(lifecycle.Open.Practice);", "RowsE.Leave();" })
            Check(clear.Contains(call, StringComparison.Ordinal), "a switch leaves what clears with " + call);
        Equal(Regex.Matches(adapter, @"seat\.Switched\(").Count, 2, "a switch goes round the one function");
        string switched = results.Split("private void Switched(ulong revision)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "ShellPreview.CancelRow", "_posted.Clear();", "ShellMotion.Forget();", "_editor?.Forget();", "_boundRevision = null;", "Feed.End();" }) Check(switched.Contains(call, StringComparison.Ordinal), "the shell's switch keeps what goes with " + call);
        Check(Regex.IsMatch(shell, @"if \(_boundRevision is null && ShellAdapters\.Lifecycle\.Durable\)\s*\{\s*WireGrip\(\);"), "the grip stays with the solve that the window started with");
        Check(Repo(K2P2Source + "D02/ShellPreview.cs").Contains("(_session || ShellAdapters.Lifecycle.Missing is null) && _hostLibrary is { } library", StringComparison.Ordinal), "a solve that opens later has no preview");
        Check(Repo(K2P2Source + "ShellChrome.cs").Contains("if (ShellAdapters.Owner(command, argument) is ILifecycleAdapter) return;", StringComparison.Ordinal), "a question is echoed as a row that ran");
    }

    // What the window's own models keep of a solve is gone with it: the time, the grip's marks, the cap that Local drew and
    // the cards.
    private static void K2P2TheNextSolveStartsAnew()
    {
        var timer = new SessionTimer(); int changed = 0; timer.Changed += () => changed++;
        timer.Start(10); timer.Restart(50); Equal((timer.Running, timer.Elapsed(53)), (true, 3d), "the time of the earlier solve runs on");
        timer.Stop(60); timer.Restart(70); Equal((timer.Running, timer.Elapsed(90)), (false, 0d), "a paused timer starts by itself, or keeps its time"); Equal(changed, 4);
        var grip = new GripFrame(); changed = 0; grip.Changed += () => changed++; grip.Clear(); Equal(changed, 0);
        Check(grip.Set(150, 0, new[] { new GripOrder(0, new[] { new GripMark(1, "1", 7, new double[4]) }, new[] { new GripKey("KeyJ", 1, "(14)(23)") }) }), "the grip is not set");
        grip.Clear(); Equal((grip.Ready, grip.Cap, grip.Marks.Count, grip.KeyMeanings.Count, grip.AdmissibleFrames.Count, grip.NextFrame), (false, 0, 0, 0, 0, (int?)null), "the grip of the earlier solve stays"); Equal(changed, 2);
        var local = new LocalCap(); local.Follow(7, true); local.Follow(null, true); Equal(local.Shown, 7);
        // Read 1, P2-08: at once, since a solve in the same state changes neither the naming nor the binding.
        local.Forget(); Equal(local.Shown, LocalCap.Default, "Local draws the cap that the earlier solve named"); local.Follow(null, false); local.Forget(); Equal(local.Shown, null, "Local draws with no state bound");
        string cards = Repo(K2P2Source + "D02/ShellCards.cs"), clear = cards.Split("public static void Clear()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "cards._locations.Clear();", "cards._cards.ClearReference();", "cards._cards.UnpinAll();", "cards._panel.Refresh();" }) Check(clear.Contains(call, StringComparison.Ordinal), "the cards keep what goes with " + call);
        Check(cards.Contains("_shown = this;", StringComparison.Ordinal), "no cards are cleared");
        Check(Repo(K2P2Source + "D02/ShellSession.cs").Contains("internal static void Restart() => timer.Restart(Now());", StringComparison.Ordinal), "the timer that is shown is not started again");
    }

    // Read 1, P2-04: two solves with marks of their own. What is drawn and what holds a repair back read the open solve's only;
    // a practice copy starts with none, and the solve it was made from has its own again on the way back.
    private static void K2P2MarksBelongToTheirSolve()
    {
        var table = StatusPatterns.Parse(Read("data/design/status-patterns.json"), new TokenSet(Design, Themes().First(), Design.Densities[0], 1));
        int identity = StatusPatterns.MarkCode(ProtectionKinds.Identity) - 1, position = StatusPatterns.MarkCode(ProtectionKinds.Position) - 1;
        var marks = new SolveMarks(4); byte[] mask = { 0, 1, 1, 1, 0, 0 };
        byte[] Bytes() => table.Encode(mask.Length, new int[5][].Select(_ => Array.Empty<int>()).ToArray(), marks.Marks.Select(set => set.ToArray()).ToArray());
        double clock = 0; var ledger = new BoundaryLedger(); var (list, steps) = RepairAt150(ledger); var stage = new RepairStage(ledger, () => true); var model = new PreviewModel { Head = () => 300 };
        var repair = new RepairPreview(stage, ledger, model, () => clock, word => PreviewFacts(1, word.Count) with { MovedMask = mask }, protectedPieces: () => marks.Marks.SelectMany(set => set), wordCommit: () => null);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver); clock = PreviewModel.Settle + 0.1;
        void Marked(string when, params int[] pieces)
        {
            Sequence(repair.Conflicts(), pieces, when + ": the repair's conflicts"); Equal(repair.CommitRefusal(UserEvent.Key("Ctrl+Enter")), pieces.Length == 0 ? null : RepairPreview.ConflictReason(pieces.Length), when + ": the commit");
            byte[] drawn = Bytes(); Sequence(Enumerable.Range(0, mask.Length).Where(p => drawn[p] != 0), pieces, when + ": the marks that are drawn");
        }
        const string one = @"C:\solves\one", two = @"C:\solves\two", copy = @"C:\solves\practice-1";
        marks.Open(one, null); marks.Marks[identity].Add(1); marks.Marks[position].Add(2); marks.Positions.Add(70); marks.PositionsAt = 300; Marked("the first solve", 1, 2);
        marks.Open(two, null); Marked("a resume"); Equal((marks.Positions.Count, marks.PositionsAt), (0, (ulong?)null), "the watched positions go along to another solve");
        marks.Marks[identity].Add(3); marks.Marks[position].Add(1); marks.Positions.Add(71); marks.PositionsAt = 310; byte[] own = Bytes(); Marked("the second solve", 1, 3);
        marks.Open(copy, two); Marked("the practice copy"); marks.Marks[identity].Add(2); marks.Positions.Add(72); Marked("a mark in practice", 2);
        marks.Open(copy, two); Marked("a reset in practice"); marks.Marks[identity].Add(2); marks.Clear(); Marked("the marks cleared in practice");
        marks.Open(two, null); Marked("the way back", 1, 3); Check(Bytes().SequenceEqual(own), "the solve's marks come back as other kinds"); Sequence(marks.Positions, new uint[] { 71 }); Equal(marks.PositionsAt, null, "the pieces in the positions are not read again");
        marks.Open(copy, two); marks.Open(one, null); Marked("a practice copy left for another solve"); marks.Open(two, null); Marked("a solve opened anew");
        marks.Marks[identity].Add(1); marks.Open(null, null); Marked("no solve");
        string status = Repo(K2P2Source + "D02/ShellStatus.cs");
        Check(status.Contains("private static HashSet<int>[] Marks => Solve.Marks;", StringComparison.Ordinal) && status.Contains("private static HashSet<uint> Positions => Solve.Positions;", StringComparison.Ordinal), "the window's marks are not the open solve's");
        string switched = status.Split("internal static void Switched(string? folder, string? practiceOf)")[1].Split("\n    }")[0];
        foreach (string call in new[] { "Solve.Open(folder, practiceOf);", "(preparedHeld, sentHeld, heldKey, heldPositions) = (null, null, null, null);", "dirty = true;", "conflicts = new();" }) Check(switched.Contains(call, StringComparison.Ordinal), "the window draws the earlier marks: " + call);
    }

    // Read 1, P2-07 and P2-09: a click or a pick on its way gives nothing in the next solve, no view is picked under the
    // question, and the grip's last marks are taken away.
    private static void K2P2NoPickOrGripGoesAlong()
    {
        string pick = Repo(K2P2Source + "D02/ShellPick.cs"), retire = pick.Split("public static void Retire()")[1].Split("\n    }")[0], step = pick.Split("Pending.RemoveAt(i);")[^1], shell = Repo(K2P2Source + "Shell.cs");
        foreach (string call in new[] { "_click = null;", "Pending[i] = Pending[i] with { Take = null, Retired = true };", "Point(null);", "Clear();" }) Check(retire.Contains(call, StringComparison.Ordinal), "a pick of the earlier solve stays: " + call);
        Check(!retire.Contains("Pending.Clear()", StringComparison.Ordinal), "the host keeps the picks that nobody reads");
        Check(Regex.IsMatch(step, @"\A\s*if \(retired\)\s*\{\s*continue;\s*\}"), "a pick of the earlier solve is given to this one");
        Check(pick.Contains("!Pending.Exists(p => p.HoverAt != null && !p.Retired)", StringComparison.Ordinal), "a pick of the earlier solve holds this one's hover back");
        Check(shell.Contains("bool contextMenuOpen = _chrome?.Frame.OpenOverlay is Magic600.Chrome.ContextMenuOverlay or SolveQuestionSheet;", StringComparison.Ordinal), "a press of the question picks the view under it");
        Check(Regex.IsMatch(Repo(K2P2Source + "D02/ShellGrip.cs"), @"public static void Drop\(\)\s*\{\s*Disconnect\(\);\s*Model\.Clear\(\);[^}]*_layer\?\.QueueRedraw\(\);\s*\}"), "the last grip stays drawn");
    }

    // What the list of the window's state found beside the read (renderer/shell/solve-state.json, checked by
    // tests/test_renderer_shell.py): each of these went along to the next solve.
    private static void K2P2WhatTheStateListFoundIsCleared()
    {
        // A key that waited for the earlier solve's sweep or answer.
        var keys = new MotionQueue { Waiting = true }; var sent = new List<MotionKey>(); Check(keys.TryQueue(new MotionKey("KeyK", "KeyK", true, false, 1), .11), "the key does not wait");
        keys.Forget(); keys.Drain(sent.Add); Equal((keys.Count, keys.Waiting, sent.Count), (0, false, 0), "a key of the earlier solve turns this one");
        // The staged repair, the picks that made it and the last refusal.
        var ledger = new BoundaryLedger(); var (list, steps) = RepairAt150(ledger); bool solving = true; var stage = new RepairStage(ledger, () => solving);
        stage.Stage(list, list.Rows[1], steps, UserEvent.Key("2"), Origin.Solver); Equal((stage.Records.Count, stage.Word.Spans.Count), (1, 1)); stage.Type(new Letter(1, 1), Origin.Research); Check(stage.Refusal != null, "a research word is staged");
        stage.Forget(); Equal((stage.Records.Count, stage.Word.Letters.Count, stage.Word.Spans.Count, stage.Refusal, stage.Bar), (0, 0, 0, null, ""), "the earlier solve's repair stays staged");
        // The corrections' marked set, with its preview and its check.
        NuCorrections set = Catalogue(); set.Mark(3, 2); set.Preview(); set.Check(null); set.Forget(); Equal((set.Set.Count, set.Previewed, set.Checked), (0, (NuCorrection?)null, (NuCorrectionCheck?)null), "the corrections marked for the earlier solve stay");
        // The slice's named turn and its refusal, but not its shell.
        var slice = new CutSlice(); slice.SetShell(.9); slice.Press(4, .5); slice.Release(); slice.Refuse("no"); slice.Forget(); Equal((slice.Named, slice.Previewing, slice.Refusal, slice.Shell.Max), ((NamedTwist?)null, (NamedTwist?)null, (string?)null, .9), "the slice names the earlier solve's turn");
        // The task of the level whose practice copy was left; what was passed stays.
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder); LearnLevel level = ladder.Levels.First(l => l.Fixture != null && ladder.Blocked(l.Id) == null); int changed = 0;
        ladder.Try(level.Id); ladder.Changed += () => changed++; ladder.Leave(); ladder.Leave(); Equal((ladder.OpenFixture, ladder.Selected?.Id, changed), ((LearnFixture?)null, level.Id, 1), "a level's task stands after its practice copy");
        string forget = Repo("tools/looklab/app/Chrome/Ui/JumbleHost.cs").Split("public void ForgetSolve()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "Naming.Unname();", "LocalCap.Forget();", "picks.Clear();", "Stage.Forget();", "Corrections.Model?.Forget();", "FollowLocal();", "Place();" }) Check(forget.Contains(call, StringComparison.Ordinal), "the Jumble host keeps what goes with " + call);
        // The runs of the editor's panel end jobs of the session they were started in, and its rows are registered there.
        string panel = Repo(K2P2Source + "Editor/EditorPanel.cs").Split("public void Forget()")[1].Split("\n    }")[0];
        foreach (string call in new[] { "_runs.Clear();", "_registered.Clear();", "RefreshPalette();", "Focus(_focused);" }) Check(panel.Contains(call, StringComparison.Ordinal), "the editor keeps what goes with " + call);
    }

    // The puzzle of the head decides Local, the grip and the pick keys, and M600_PUZZLE only what the window starts with.
    private static void K2P2TheWindowFollowsThePuzzleThatIsOpen()
    {
        string shell = Repo(K2P2Source + "Shell.cs"), chrome = Repo(K2P2Source + "ShellChrome.cs"), local = Repo(K2P2Source + "D02/ShellLocal.cs");
        int bound = shell.IndexOf("D02.ShellJumble.Bind(digests!, (long)_adoptedRevision);", StringComparison.Ordinal);
        Match follows = Regex.Match(shell, @"if \(!ShellChrome\.SampleOn && D02\.ShellLocal\.Runs\(D02\.ShellJumble\.Feed\.State\.Mode\)\)\s*\{\s*D02\.ShellGrip\.Drop\(\);\s*WireGrip\(\);\s*\}");
        Check(bound > 0 && follows.Success && follows.Index > bound, "a head of the other puzzle keeps the grip that the window started with");
        Check(Regex.IsMatch(local, @"if \(Plan\.Jumble == jumble\)\s*\{\s*return false;\s*\}\s*Plan = new\(jumble\) \{ AutoFrame = Plan\.AutoFrame \};\s*PuzzleChanged\?\.Invoke\(\);\s*return true;"), "Local keeps the puzzle that the window started with");
        string follow = chrome.Split("void FollowPuzzle()")[1].Split("ShellLocal.PuzzleChanged += FollowPuzzle;")[0];
        foreach (string call in new[] { "bool picks = !ShellLocal.Plan.Jumble;", "host.ShowPicks(picks);", "keyMap.Host[PickLayer.KeyOf(layer.Id)] = ", "keyMap.Host.Remove(PickLayer.KeyOf(layer.Id));", "host.SetDrawnWithoutCap(live && picks);" })
            Check(follow.Contains(call, StringComparison.Ordinal), "the pick keys or Local's sections keep the earlier puzzle: " + call);
        Check(chrome.Contains("ShellLocal.PuzzleChanged += FollowPuzzle;", StringComparison.Ordinal), "nothing follows the puzzle");
        string host = Repo("tools/looklab/app/Chrome/Ui/JumbleHost.cs"); Check(host.Contains("pickLayers = on ? own : null;", StringComparison.Ordinal) && host.Contains("if (!on) view.DropPickLayer();", StringComparison.Ordinal), "the views keep the pick keys, or the mark of a layer");
    }

    // Learn's Try makes the practice copy from its level's own fixture, says which file is missing, and opens the level only
    // with the copy.
    private static void K2P2LearnsTryOpensItsLevelsFixture()
    {
        using var temp = new TestFolder();
        LearnLadder ladder = LearnLadder.Load(D03ELearnFolder); LearnLevel level = ladder.Levels.First(l => l.Fixture != null);
        Equal(SessionLifecycle.LevelFixture(temp.Path, level), ((string?)null, level.Id + ": not in this build yet (practice fixture " + level.Fixture + ")"));
        Equal(SessionLifecycle.LevelFixture(null, level).Missing, level.Id + ": not in this build yet (practice fixture " + level.Fixture + ")");
        string file = Path.Combine(Directory.CreateDirectory(Path.Combine(temp.Path, "practice", level.Fixture!)).FullName, "fixture.json"); File.WriteAllText(file, "{}");
        Equal(SessionLifecycle.LevelFixture(temp.Path, level), (file, (string?)null));
        Equal(SessionLifecycle.LevelFixture(temp.Path, level with { Fixture = null }), ((string?)null, level.Id + ": " + SessionLifecycle.NeedsFixture));
        // The file the open copy was made from, which the host does not say; none before it, after it, or in another solve.
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); Equal(life.Fixture, null);
        Equal(life.Run(SessionLifecycle.Practice, file, UserEvent.Click("command palette")).End, SolveEnd.Asked); Equal(life.Fixture, null, "a copy that is asked about is open");
        Equal(life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal((life.Fixture, host.Arg("fixture")), (file, file));
        (string copy, string solve) = (host.Folder!, host.Practice!);
        (host.Folder, host.Practice) = (solve, null); Equal(life.Follow(), null); Equal(life.Fixture, null, "a copy that an undo left is open"); (host.Folder, host.Practice) = (copy, solve); Equal(life.Follow(), null);
        Equal(life.Run(SessionLifecycle.Practice, null, UserEvent.Key("Enter")).End, SolveEnd.Asked); Equal(life.Run(SessionLifecycle.Practice, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched); Equal(life.Fixture, null, "a copy that was left is open");
        host.Practice = @"C:\solves\other"; Equal(life.Follow(), null); Equal(life.Fixture, null, "a copy that the window did not make has a level's fixture");
        string rows = Repo(K2P2Source + "D03/RowsE.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string reason = rows.Split("public string? Unavailable(")[1].Split("public void Execute(")[0], run = rows.Split("case LearnPane.TryRow:")[1].Split("break;")[0];
        Check(reason.Contains("return ShellChrome.WhyNot?.Invoke(Practice, fixture);", StringComparison.Ordinal) && reason.Contains("return open == fixture ? null : SessionLifecycle.InPractice;", StringComparison.Ordinal), "Try does not ask whether a practice copy can open");
        Check(Regex.IsMatch(run, @"ShellAdapters\.Lifecycle\.Practise\(Fixture\(ladder, id\)\.Path!, Open\);"), "Try opens a level without its practice copy");
        Check(Regex.IsMatch(adapter, @"case SolveAsks\.Row when word == SessionLifecycle\.ConfirmWord:\s*seat\.Run\(question\.Row, SessionLifecycle\.ConfirmArgument, pressed\);\s*Practised\(lifecycle, opened\);") && Regex.IsMatch(adapter, @"if \(lifecycle\.Fixture != null\)\s*\{\s*opened\(\);\s*\}"), "the level opens without the copy");
        // Where the copy's question is about unsaved texts, or asks again, the level waits for that answer.
        Check(Regex.IsMatch(adapter, @"_practises = lifecycle\.Question is \{ Row: SessionLifecycle\.Practice \} asked && !ReferenceEquals\(asked, before\)") && Regex.IsMatch(adapter, @"lifecycle\.AnswerUnsaved\(word, pressed\), \(\) => _close\?\.Invoke\(\)\);\s*Practised\(lifecycle, opened\);") && Regex.IsMatch(adapter, @"else if \(lifecycle\.Question is \{ Row: SessionLifecycle\.Practice \} asked\)\s*\{\s*_practises = \(asked, opened\);"), "a level is forgotten where unsaved texts are asked about first");
    }

    // Item 3: the shell's close asks before it hides the window or ends anything, and tells a bad end before it quits.
    private static void K2P2TheWindowClosesOnlyAfterItsQuestions()
    {
        string shell = Repo(K2P2Source + "Shell.cs");
        string begin = shell.Split("private void BeginClose()")[1].Split("private void FinishClose(bool answered)")[0], finish = shell.Split("private void FinishClose(bool answered)")[1].Split("private bool TellClose(")[0];
        int holds = begin.IndexOf("if (ShellAdapters.Lifecycle.Holds(BeginClose))", StringComparison.Ordinal);
        foreach (string later in new[] { "_closeBegun = true;", "HideWindow();", "library.KeyDrain(_host)", "library.CloseSession(" }) Check(holds >= 0 && begin.IndexOf(later, StringComparison.Ordinal) > holds, later + " runs before the question");
        int tells = finish.IndexOf("if (TellClose(closed))", StringComparison.Ordinal);
        Check(tells > 0 && finish.LastIndexOf("GetTree().Quit();", StringComparison.Ordinal) > tells && finish.IndexOf("GetTree().Quit();", StringComparison.Ordinal) > tells, "the shell quits before it tells");
        Check(shell.Contains("if (ControlOnClose || ShellAdapters.Lifecycle.Missing is null)", StringComparison.Ordinal), "a window without a log closes past the question");
        Check(shell.Contains("(_log is not null || _startup is not null || ShellAdapters.Lifecycle.Durable)", StringComparison.Ordinal), "a solve's close is not checked without a log");
        string tell = shell.Split("private bool TellClose(")[1].Split("private void QuitNow()")[0];
        foreach (string back in new[] { "_closeBegun = false;", "_session = stays;", "ProcessMode = ProcessModeEnum.Inherit;", "ShowWindow(window, 5);" }) Check(tell.Contains(back, StringComparison.Ordinal), "the window does not come back: " + back);
    }

    // The host refuses to close or to leave a session with unsaved documents (K2 P3, lifecycle.rs nothing_unsaved). Every way
    // out of the window asks first; only the solver's answer drops a text, or the flag of a test that ends its own run.
    private static void K2P2AnExitWithUnsavedTextKeepsTheWindow()
    {
        (K2P2Host host, SessionLifecycle life) = K2P2Open(); DocumentSet set = K2P2Texts(); string name = set.Documents[1].Name;
        Equal(life.AskUnsaved(), null, "a window without a provider asks"); K2P2Provider texts = K2P2Give(host, life, set);
        // What was typed last is handed over first. That it could not be does not let the close go on: it is among the texts.
        texts.Held = "the text typed in a waits for its session"; Check(life.AskUnsaved() != null && life.AskUnsaved() != null, "an exit with an unsaved text goes on"); Sequence(texts.Calls, new[] { "hand over", "hand over" }); texts.Held = null;
        Equal(life.AnswerUnsaved("Cancel", K2P2Press), new SolveCall(SolveEnd.Stays)); Equal(texts.Calls.Count, 2, "Cancel saves or drops a text");
        // The host's document goes only when the solve has its text.
        texts.During = call => Check(call.StartsWith("save ", StringComparison.Ordinal) || host.Stored.Contains("let a = 1;", StringComparison.Ordinal), "the host's document goes before the solve has its text");
        life.AskUnsaved(); Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Leaves)); Equal((texts.Calls[^1], host.Inventories.Count), ("drop " + name, 1));
        // Texts that no open document has are asked about like the others, and never go into the solve that is open.
        (host, life) = K2P2Open(); texts = K2P2Give(host, life, K2P2Texts()); Document loose = K2P2Loose(); texts.Apart.Add(loose);
        SolveQuestion asks = life.AskUnsaved()!; Sequence(asks.Lines, new[] { name, "Save keeps them with the solve.", loose.Name, "The open solve does not have these texts." }); Sequence(asks.Answers, new[] { "Save", "Discard", "Cancel" });
        Equal(life.AnswerUnsaved("Save", K2P2Press), new SolveCall(SolveEnd.Asked)); Check(host.Stored.Contains("let a = 1;", StringComparison.Ordinal) && !host.Stored.Contains("let b = 2;", StringComparison.Ordinal), "a text of another session is written into this one");
        Sequence(life.Question!.Lines, new[] { loose.Name, "The open solve does not have these texts." }); Sequence(life.Question.Answers, new[] { "Discard", "Cancel" }); Check(loose.Name != name && !texts.Calls.Contains("save " + loose.Name), "a text of another session is saved");
        texts.NoDrop[loose.Name] = "KN5:busy.document: 1 is in use"; Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Refused, loose.Name + ": 1 is in use")); Check(life.AskUnsaved() != null, "a text that could not go lets the window close"); texts.NoDrop.Clear();
        Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Leaves)); Equal((texts.Calls[^1], texts.Unsaved.Count), ("drop " + loose.Name, 0));
        // A switch first takes over what was typed last, and stops where the session does not have it. A text of an earlier
        // session does not stop it, or the solver could not go back there.
        (host, life) = K2P2Open(); texts = K2P2Give(host, life, K2P2Set()); texts.Apart.Add(loose);
        texts.Held = "KN5:input.no_document: the text typed in a waits for its session"; Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press), new SolveCall(SolveEnd.Refused, "the text typed in a waits for its session")); Equal(host.Rows.Count, 0);
        texts.Held = null; Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\two", K2P2Press).End, SolveEnd.Switched); Equal((host.Inventories.Count, texts.Unsaved.Count), (0, 1));
        // The ways out: each quit of the project comes after the question, or a test's flag asked for it.
        string shell = Repo(K2P2Source + "Shell.cs"), driver = Repo(K2P2Source + "D02/ShellJumble.cs"), adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        string Body(string text, string head) => text.Split(head)[1].Split("\n    }")[0];
        var quits = Directory.EnumerateFiles(Path.Combine(Root, K2P2Source), "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(".godot", StringComparison.Ordinal))
            .Select(file => (Name: Path.GetFileName(file), Count: Regex.Matches(File.ReadAllText(file), @"\bQuit\(\d*\)|Environment\.Exit\(").Count)).Where(file => file.Count > 0).OrderBy(file => file.Name, StringComparer.Ordinal).ToArray();
        Sequence(quits, new[] { ("Shell.cs", 5), ("ShellAdapters.Lifecycle.cs", 1), ("ShellJumble.cs", 3) }, "a new way out of the window: ask about unsaved text first (ILifecycleAdapter.Holds), then name it here");
        Check(shell.Contains("if (_exitAtFirstFrame)\n                    {\n                        GetTree().Quit();", StringComparison.Ordinal) && shell.Contains("_exitAtFirstFrame = System.Environment.GetEnvironmentVariable(\"M600_EXIT_AT_FIRST_FRAME\") == \"1\";", StringComparison.Ordinal), "a quit at the first frame needs no flag of a test");
        Check(driver.Contains("if (RunFile(\"d02-quit\") is { } quit && File.Exists(quit))\n        {\n            GetTree().Quit();", StringComparison.Ordinal), "a run's quit needs no file of its test");
        Check(Regex.IsMatch(Body(adapter, "private static void Leave(AdapterSeat seat)"), @"PropagateNotification\(\(int\)Node\.NotificationWMCloseRequest\);\s*if \(tree\.AutoAcceptQuit\)"), "the exit row goes round the window's own close");
        string failed = Body(shell, "public override void _Ready()").Split("the core did not open")[1];
        Check(Regex.IsMatch(failed, @"if \(ShellAdapters\.Lifecycle\.Holds\(BeginClose\)\)\s*\{\s*GetTree\(\)\.AutoAcceptQuit = false;\s*\}\s*else\s*\{\s*CloseCore\(\);"), "a failed start ends its session without the question");
        string holds = Body(adapter, "public bool Holds(Action close)");
        Check(holds.Contains("if (ShellChrome.SampleOn || _lifecycle is not { } lifecycle)", StringComparison.Ordinal) && Regex.IsMatch(holds, @"_sheet\?\.Ask\(question\);\s*return true;"), "a window without a sheet yet drops the text");
        Check(Regex.IsMatch(Body(adapter, "public void Attach(AdapterSeat seat)"), @"if \(lifecycle\.Question is \{ Asks: SolveAsks\.Unsaved \} standing\)\s*\{\s*_sheet\.Ask\(standing\);"), "the question of a failed start is not shown");
    }

    // The host refused to close the session, whichever it is: the window comes back with the reason and the session.
    private static void K2P2AnExitTheHostRefusedKeepsTheWindow()
    {
        const string why = "KN5:input.confirmation_required: this session has unsaved documents (2): save or close them first", plain = "this session has unsaved documents (2): save or close them first";
        (_, SessionLifecycle life) = K2P2Open(); SolveQuestion told = life.Closed(false, true, why, "")!;
        Equal(told.Title, "The solve did not close"); Sequence(told.Lines, new[] { plain, @"Solve folder: C:\solves\one" }); Sequence(told.Answers, new[] { "Close", "Cancel" }); Check(life.Open.IsOpen, "the solve that the host kept is gone");
        // The next exit asks again, whatever was answered before.
        (K2P2Host host, life) = K2P2Open(); K2P2Give(host, life, K2P2Texts()); life.AskUnsaved(); Equal(life.AnswerUnsaved("Discard", K2P2Press), new SolveCall(SolveEnd.Leaves)); K2P2Give(host, life, K2P2Texts()); Equal(life.AskUnsaved(), null); life.Closed(false, true, why, ""); Check(life.AskUnsaved() != null, "a refused close forgets to ask at the next one");
        // A session without a folder of its own, as an environment's is. One that ended has nothing to tell.
        var measured = new SessionLifecycle(new K2P2Host(), null) { Measured = true }; told = measured.Closed(false, true, why, "")!;
        Sequence(told.Lines, new[] { plain }); Sequence(told.Answers, new[] { "Close", "Cancel" }); Equal(measured.Closed(true, false, "", """{"pass":false}"""), null); Equal(measured.Closed(false, false, "a call panicked", ""), null);
        string shell = Repo(K2P2Source + "Shell.cs"), tell = shell.Split("private bool TellClose(")[1].Split("\n    }")[0], tells = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Split("public bool Tells(")[1].Split("\n    }")[0];
        Check(tells.Contains("if (_lifecycle is not { } lifecycle || lifecycle.Closed(answered, stays, error, check) is not { } question)", StringComparison.Ordinal), "only a solve in its own folder is told");
        Check(Regex.IsMatch(tell, @"catch \(Exception error\)[^}]*\}""\);\s*if \(!stays\)\s*\{\s*return false;"), "a sheet that fails drops the session that the host kept");
        Check(tell.IndexOf("ShowWindow(window, 5);", StringComparison.Ordinal) > tell.IndexOf("_session = stays;", StringComparison.Ordinal), "the window does not come back with its session");
    }

    // Item 5: the questions use the window's one form for them, with its own label styles, and no icon or colour.
    private static void K2P2NoNewSurfaceIsMade()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        Check(adapter.Contains("class SolveQuestionSheet : ChromeOverlay", StringComparison.Ordinal) && adapter.Contains("base(tokens, .36f, .18f)", StringComparison.Ordinal), "the question is not the sheet that the window has");
        Check(Repo("tools/looklab/app/Chrome/Ui/ScriptWidgets.cs").Contains("base(tokens, .36f, .18f)", StringComparison.Ordinal), "the consent sheet has another form now");
        foreach (string look in new[] { "ChromeIcons", "AddTheme", "Color", "PaneSpec", "Dialog" }) Check(!adapter.Contains(look, StringComparison.Ordinal), "the adapter draws a look of its own: " + look);
    }
}
