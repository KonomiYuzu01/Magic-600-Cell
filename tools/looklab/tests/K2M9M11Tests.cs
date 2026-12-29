using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 M9 and M11: typed paths and folder list in the research pane, and F1 contextual help on buttons carrying a command row.
// Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2M9M11Tests() => new (string, Action)[]
    {
        (nameof(K2M9RelativePathNeverEscapesRoot), K2M9RelativePathNeverEscapesRoot),
        (nameof(K2M9RefusedFileNeverLeavesPriorClaimAsNew), K2M9RefusedFileNeverLeavesPriorClaimAsNew),
        (nameof(K2M9SecondImportNeverRunsOverRunningOne), K2M9SecondImportNeverRunsOverRunningOne),
        (nameof(K2M9ClosedFolderNeverKeepsNames), K2M9ClosedFolderNeverKeepsNames),
        (nameof(K2M11F1NeverOpensWrongCommandHelp), K2M11F1NeverOpensWrongCommandHelp),
        (nameof(K2M11HelpCardNeverTakesTextFieldKeys), K2M11HelpCardNeverTakesTextFieldKeys),
        (nameof(K2M9NoFullPathOnScreenOrInRecord), K2M9NoFullPathOnScreenOrInRecord),
        (nameof(K2M9TypedPathsWorkInUnitAndOutsideUnit), K2M9TypedPathsWorkInUnitAndOutsideUnit),
        (nameof(K2M9ANameOfTheListIsThatFile), K2M9ANameOfTheListIsThatFile),
        (nameof(K2M9TheWholeFolderIsAddedAtOnce), K2M9TheWholeFolderIsAddedAtOnce),
        (nameof(K2M9ACheckNamesWhatItsCheckerTakes), K2M9ACheckNamesWhatItsCheckerTakes),
        (nameof(K2M9AClaimIsOpenedByItsName), K2M9AClaimIsOpenedByItsName),
    };

    private static bool MakeJunction(string linkPath, string targetPath)
    {
        if (!OperatingSystem.IsWindows())
        {
            Directory.CreateSymbolicLink(linkPath, targetPath);
            return true;
        }
        var psi = new ProcessStartInfo("cmd.exe", $"/c mklink /J \"{linkPath}\" \"{targetPath}\"")
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
        };
        using var proc = Process.Start(psi);
        proc?.WaitForExit(10000);
        return proc?.ExitCode == 0 && Directory.Exists(linkPath);
    }

    // A recursive delete of a folder with a junction in it needs rights that a plain account has not: the junction goes first, by itself.
    private sealed class Junction(string path) : IDisposable { public void Dispose() => Directory.Delete(path); }

    // Never 1: a file outside the opened folder or the unit's `files` is taken through .., a drive, a link or a device name.
    private static void K2M9RelativePathNeverEscapesRoot()
    {
        using var outer = new TestFolder();
        string filesDir = Path.Combine(outer.Path, "files");
        string secretDir = Path.Combine(outer.Path, "secret");
        string linkedSub = Path.Combine(filesDir, "linked");
        Directory.CreateDirectory(filesDir);
        Directory.CreateDirectory(secretDir);
        File.WriteAllText(Path.Combine(filesDir, "ok.c600log"), "good");
        File.WriteAllText(Path.Combine(secretDir, "escape.c600log"), "secret");
        bool hasRealLink = MakeJunction(linkedSub, secretDir);
        using Junction? link = hasRealLink ? new Junction(linkedSub) : null;
        if (!hasRealLink)
        {
            Directory.CreateDirectory(linkedSub);
            File.WriteAllText(Path.Combine(linkedSub, "escape.c600log"), "secret");
        }

        string[] bad =
        {
            "files/../secret/escape.c600log",
            "../secret/escape.c600log",
            @"..\secret\escape.c600log",
            "a/../../secret/escape.c600log",
            @"C:\Windows\System32\drivers\etc\hosts",
            "C:/outside.json",
            "C:escape.c600log",
            @"\secret\escape.c600log",
            "/etc/passwd",
            @"\\server\share\escape.json",
            @"\\?\C:\escape.json",
            @"\\.\NUL",
            "files/CON.c600log",
            "files/NUL",
            "files/COM1.json",
            "files/LPT9.txt",
            "files/aux .json",
            "files/CONIN$",
            "files/CLOCK$",
            "ok.c600log:stream",
            "files/ok.c600log.",
            "files/sub /ok.c600log",
            "files/sub./ok.c600log",
        };
        Func<string, bool> linkDetector = p => FileChoice.IsLink(p) || string.Equals(Path.TrimEndingDirectorySeparator(p), linkedSub, StringComparison.OrdinalIgnoreCase);

        // FileChoice.ResolveIn refuses every escape, drive, device name, and link.
        foreach (string path in bad)
        {
            var (full, _, why) = FileChoice.ResolveIn(filesDir, path, "files", false, linkDetector);
            Check(full == null && !string.IsNullOrWhiteSpace(why), $"ResolveIn accepted `{path}` -> `{full}`");
        }
        var (linkedFull, _, linkedWhy) = FileChoice.ResolveIn(filesDir, "files/linked/escape.c600log", "files", false, linkDetector);
        Check(linkedFull == null && linkedWhy!.Contains("link", StringComparison.Ordinal), "ResolveIn accepted link: " + linkedFull);
        var (okFull, okRel, okWhy) = FileChoice.ResolveIn(filesDir, "files/ok.c600log", "files", true, linkDetector);
        Equal((okRel, okWhy), ("ok.c600log", (string?)null), "valid unit file refused");
        Check(okFull != null && okFull.EndsWith("ok.c600log", StringComparison.Ordinal), "valid full path");

        // ResearchDesk in unit mode refuses every escape on OpenTyped, AddTyped, and ImportTyped.
        var window = new ResearchWindow();
        window.Desk.UnitMode = true;
        window.Desk.UnitRoot = filesDir;
        foreach (string path in bad.Append("files/linked/escape.c600log"))
        {
            Check(!window.Desk.OpenTyped(path, linkDetector), $"OpenTyped accepted `{path}`");
            Equal(window.Desk.Phase, DeskPhase.Closed, $"OpenTyped moved phase for `{path}`");
        }
        Check(window.Desk.OpenTyped("files/session-r1", linkDetector), "valid unit research folder refused");
        window.Step();
        Equal(window.Desk.Phase, DeskPhase.Open);
        int callsBefore = window.Host.Calls.Count;
        foreach (string path in bad.Append("files/linked/escape.c600log"))
        {
            Check(!window.Desk.AddTyped(path, linkDetector), $"AddTyped accepted `{path}`");
            Check(!window.Desk.ImportTyped(path, linkDetector), $"ImportTyped accepted `{path}`");
        }
        Equal(window.Host.Calls.Count, callsBefore, "refused relative paths reached host");

        // Outside a unit, relative names on an opened folder obey the exact same boundary.
        var outside = new ResearchWindow();
        outside.Desk.Open(filesDir, false);
        outside.Step();
        int outsideCalls = outside.Host.Calls.Count;
        foreach (string path in new[] { "../secret/escape.c600log", "C:escape.c600log", @"\secret\escape.c600log", "linked/escape.c600log", "CON.json", @"\\.\NUL" })
        {
            Check(!outside.Desk.AddTyped(path, linkDetector), $"non-unit relative AddTyped accepted `{path}`");
            Check(!outside.Desk.ImportTyped(path, linkDetector), $"non-unit relative ImportTyped accepted `{path}`");
        }
        Equal(outside.Host.Calls.Count, outsideCalls, "non-unit relative escapes reached host");

        // SessionServices in a unit (StartFolder set) also refuses every escape.
        string? prev = SessionServices.StartFolder;
        SessionServices.StartFolder = filesDir;
        try
        {
            var host = new K2P3Host();
            foreach (string path in bad)
            {
                int sentBefore = host.Sent.Count;
                int folderCalls = host.Calls.Count(c => c.StartsWith("folder ", StringComparison.Ordinal));
                host.Services.Run("file.document.open", path, UserEvent.Click("test"));
                Equal(host.Sent.Count, sentBefore, $"SessionServices sent command for escaped path `{path}`");
                Equal(host.Calls.Count(c => c.StartsWith("folder ", StringComparison.Ordinal)), folderCalls,
                    $"SessionServices opened folder for escaped path `{path}`");
            }
        }
        finally
        {
            SessionServices.StartFolder = prev;
        }
        string live = Repo("renderer/shell/project/ResearchLive.cs");
        Check(live.Contains("OpenTyped(", StringComparison.Ordinal) && live.Contains("AddTyped(", StringComparison.Ordinal)
            && live.Contains("ImportTyped(", StringComparison.Ordinal),
            "ResearchLive does not route typed paths through ResearchDesk");
    }

    // Never 2: a refused file leaves the claim of the one before as if it were new.
    private static void K2M9RefusedFileNeverLeavesPriorClaimAsNew()
    {
        using var dir = new TestFolder();
        string filesDir = Path.Combine(dir.Path, "files");
        Directory.CreateDirectory(filesDir);
        File.WriteAllText(Path.Combine(filesDir, "a.json"), "{}");

        var window = new ResearchWindow();
        window.Desk.UnitMode = true;
        window.Desk.UnitRoot = filesDir;
        Check(window.Desk.OpenTyped("files/r1"), "open unit folder");
        window.Step();
        LiveResearch model = window.Model;
        Equal(model.AnswerLine(), "current");

        // Refused OpenTyped while already open must warn and mark prior claims earlier.
        window.Said.Clear();
        Check(!window.Desk.OpenTyped("files/r2"), "second open while open should fail");
        Check(window.Said.Count > 0, "Desk.Open while already open silently kept prior claims");
        Check(model.AnswerLine().Contains(ResearchWords.Earlier, StringComparison.Ordinal),
            "refused open left prior claim as current: " + model.AnswerLine());

        // Read claims again so they are current, then pass a refused file to AddTyped and ImportTyped.
        window.Run(ResearchRows.Claims, null);
        window.Step();
        Equal(model.AnswerLine(), "current");
        Check(!window.Desk.AddTyped("../outside.json"), "escaped file was not refused");
        Check(model.AnswerLine().Contains(ResearchWords.Earlier, StringComparison.Ordinal),
            "refused AddTyped left prior claim as current: " + model.AnswerLine());
        Check(window.Desk.Line.Contains("not allowed", StringComparison.Ordinal), "Desk.Line hides refusal: " + window.Desk.Line);

        window.Run(ResearchRows.Claims, null);
        window.Step();
        Equal(model.AnswerLine(), "current");
        Check(!window.Desk.ImportTyped("../bad-manifest.json"), "escaped manifest was not refused");
        Check(model.AnswerLine().Contains(ResearchWords.Earlier, StringComparison.Ordinal),
            "refused ImportTyped left prior claim as current: " + model.AnswerLine());
        Equal(window.Host.Sent.Count(s => s.Row == ResearchDesk.Import), 0, "refused manifest ran an import");

        // Async grant failure where host echoes an earlier sha256 must drop sha256 and mark prior claims earlier.
        var asyncHost = new AsyncErrorGrantHost();
        var said = new List<string>();
        var desk = new ResearchDesk(asyncHost, (w, _) => said.Add(w));
        desk.Open(ResearchHome + "first", false);
        for (int i = 0; i < 10; i++) desk.Step(i + 1);
        Equal(desk.Model!.AnswerLine(), "current");
        desk.Add(new[] { ResearchHome + "a.json" });
        for (int i = 10; i < 20; i++) desk.Step(i + 1);
        Equal(desk.Files.Single().State, "error");
        Equal(desk.Files.Single().Sha256, null, "errored grant inherited earlier sha256");
        Equal(desk.Controls().Single(c => c.Action == ResearchDesk.ImportAction).Why, "add files first", "errored file counted as readable");
        Check(desk.Model.AnswerLine().Contains(ResearchWords.Earlier, StringComparison.Ordinal),
            "async grant error left prior claim as current: " + desk.Model.AnswerLine());
    }

    private sealed class AsyncErrorGrantHost : IResearchHost
    {
        private readonly JsonObject cases = ResearchCases();
        private readonly JsonObject grants = new();
        private ulong job = 300;
        public bool? Session(string folder) => false;
        public ResearchReply Open(string folder, bool again) => new(new JsonObject { ["job"] = ++job }.ToJsonString(), null);
        public ResearchReply Close() => new("{}", null);
        public ResearchReply Cancel(ulong j) => new("{}", null);
        public ResearchReply Palette() => new(cases["palette"]!.ToJsonString(), null);
        public ResearchReply Invoke(string row, string args) => new(new JsonObject { ["command"] = "c1", ["request"] = "r", ["job"] = ++job }.ToJsonString(), null);
        public ResearchReply Read(string command, string request)
        {
            JsonNode reading = cases["claims, ready"]!.DeepClone();
            reading["current_research"] = "data 1";
            reading["current_revision"] = cases["open"]!["revision"]!.DeepClone();
            return new(reading.ToJsonString(), null);
        }
        public ResearchReply Grant(string name, string path, bool write)
        {
            ulong id = ++job;
            // Simulates research.rs echoing an earlier file's sha256 even when the replacement grant fails.
            grants[name] = new JsonObject
            {
                ["job"] = id, ["name"] = name, ["state"] = "error",
                ["sha256"] = new string('b', 64), ["detail"] = "permission denied",
            };
            return new(new JsonObject { ["job"] = id }.ToJsonString(), null);
        }
        public ResearchReply Status()
        {
            JsonNode status = cases["open"]!.DeepClone();
            status["grants"] = grants.DeepClone();
            status["live_jobs"] = 0;
            status["research"] = "data 1";
            return new(status.ToJsonString(), null);
        }
    }

    // Never 3: a second import runs over a running one.
    private static void K2M9SecondImportNeverRunsOverRunningOne()
    {
        using var dir = new TestFolder();
        string filesDir = Path.Combine(dir.Path, "files");
        Directory.CreateDirectory(filesDir);
        string m1 = Path.Combine(filesDir, "MANIFEST.json");
        string m2 = Path.Combine(filesDir, "OTHER.json");
        string r01 = Path.Combine(filesDir, "R01.json");
        File.WriteAllText(m1, "{}");
        File.WriteAllText(m2, "{}");
        File.WriteAllText(r01, "{}");

        var window = new ResearchWindow();
        window.Desk.UnitMode = true;
        window.Desk.UnitRoot = filesDir;
        Check(window.Desk.OpenTyped("files/r1"), "open");
        window.Step();
        Check(window.Desk.AddTyped("files/R01.json"), "add R01");
        window.Step();

        // Start import 1 and hold it running on the host.
        window.Host.Ends = false;
        Check(window.Desk.ImportTyped("files/MANIFEST.json"), "first import");
        // Even before Step() dequeues it, a second import is refused.
        Equal(window.Desk.Unavailable(ResearchDesk.Import), ResearchDesk.Busy, "queued import not marked busy");
        Check(!window.Desk.ImportTyped("files/OTHER.json"), "second import queued over pending import");
        window.Step(2);
        Equal(window.Desk.Unavailable(ResearchDesk.Import), ResearchDesk.Busy, "running import not marked busy");
        int filesBefore = window.Desk.Files.Count;
        int importsBefore = window.Host.Sent.Count(s => s.Row == ResearchDesk.Import);
        window.Said.Clear();
        Check(!window.Desk.ImportTyped("files/OTHER.json"), "second typed import ran over running one");
        window.Desk.ImportBy(m2);
        Equal(window.Desk.Files.Count, filesBefore, "second import granted a file while first was running");
        Equal(window.Host.Sent.Count(s => s.Row == ResearchDesk.Import), importsBefore, "second import invoked over running one");
        Check(window.Said.Contains("Research: " + ResearchDesk.Busy), "second import did not report busy");

        // First import finishes cleanly.
        window.Host.Ends = true;
        window.Step();
        Equal(window.Host.Sent.Count(s => s.Row == ResearchDesk.Import), 1, "only the first import should have run");
        string live = Repo("renderer/shell/project/ResearchLive.cs");
        Check(live.Contains("Desk.Unavailable(ResearchDesk.Import)", StringComparison.Ordinal),
            "ResearchLive does not guard ImportAction against a running import");
    }

    // Never 4: the pane keeps names of a closed folder.
    private static void K2M9ClosedFolderNeverKeepsNames()
    {
        using var dir = new TestFolder();
        string sub = Path.Combine(dir.Path, "sub");
        string innerSession = Path.Combine(dir.Path, "existing-session");
        Directory.CreateDirectory(sub);
        Directory.CreateDirectory(innerSession);
        File.WriteAllText(Path.Combine(dir.Path, "MANIFEST.json"), "{}");
        File.WriteAllText(Path.Combine(sub, "R01.json"), "{}");
        File.WriteAllText(Path.Combine(innerSession, "journal"), "internal");
        File.WriteAllText(Path.Combine(innerSession, "hidden.json"), "{}");

        var window = new ResearchWindow();
        window.Desk.Open(dir.Path, false);
        window.Step();
        Sequence(window.Desk.FolderFiles.Select(f => f.Name), new[] { "MANIFEST.json", "R01.json" },
            "folder list should show bare names only and skip session internals");
        Check(window.Desk.FolderFiles.All(f => !f.Name.Contains('/') && !f.Name.Contains('\\') && !f.Name.Contains(':')),
            "folder list item contains path");

        // Closing immediately clears FolderFiles even while the worker is still closing.
        window.Host.Live = 1;
        window.Desk.Close();
        Equal(window.Desk.Phase, DeskPhase.Closing);
        Equal(window.Desk.FolderFiles.Count, 0, "closing folder kept file names");
        window.Host.Live = 0;
        window.Step();
        Equal(window.Desk.Phase, DeskPhase.Closed);
        Equal(window.Desk.FolderFiles.Count, 0, "closed folder kept file names");
        Equal(window.Desk.Line, "", "closed folder kept folder name in line");

        string pane = Read("app/Chrome/Ui/ResearchPane.cs");
        Check(pane.Contains("live.Phase == DeskPhase.Open ? live.FolderFiles : Array.Empty<FolderFile>()", StringComparison.Ordinal)
            && pane.Contains("SessionWidgets.Clear(folderFiles)", StringComparison.Ordinal),
            "ResearchPane does not clear folder file names when closed");
    }

    // Never 5: F1 opens the help of another command than the one under the pointer.
    private static void K2M11F1NeverOpensWrongCommandHelp()
    {
        CommandRegistry registry = LabRegistry();
        foreach (ChromeCommand row in ResearchDesk.WindowRows) registry.Add(row);
        var catalog = new HelpCatalog(
            File.ReadAllText(Path.Combine(Root, "docs/progress/1.0/glossary/terms.json")),
            Read("data/design/help-figures.json"),
            registry);

        // Every command row carried by buttons resolves in the help catalogue to its own help.
        foreach (string cmd in new[] { "work.layout.reset", "operation.preview", "session.undo", "protection.orbit.unlock",
            ResearchDesk.OpenRow, ResearchDesk.FilesRow, ResearchDesk.Import })
        {
            HelpTopic? topic = catalog.Resolve(cmd);
            Check(topic is { Kind: HelpTopicKind.Command } && topic.Id == cmd && !string.IsNullOrWhiteSpace(topic.Text),
                $"catalogue did not resolve help for `{cmd}`");
        }

        // Nearest-first precedence: button's own mark > button's row > parent's mark; pointer > keyboard focus > none.
        Equal(HelpCatalog.UnderCursor(new string?[] { "orbit", "orbit.switch" }), "orbit", "control mark must win over button row");
        Equal(HelpCatalog.UnderCursor(new string?[] { "operation.preview", "orbit" }), "operation.preview", "hovered button row must win over parent mark");
        Equal(HelpRoute.Topic(null, "session.undo", "session.redo"), "session.undo", "pointer command must win over focused command");
        Equal(HelpRoute.Topic(null, null, "operation.preview"), "operation.preview", "focused command counts when pointer has none");
        Equal(HelpRoute.Topic(null, null, null), null, "over nothing stays null");

        string icons = Read("app/Chrome/Ui/ChromeIcons.cs");
        string card = Read("app/Chrome/Ui/HelpCard.cs");
        Check(icons.Contains("public const string RowMeta = \"row\";", StringComparison.Ordinal),
            "ChromeIcons does not expose RowMeta");
        string ancestors = card.Split("Ancestors(Control? start)")[1].Split("\n    }\n")[0];
        Check(ancestors.Contains("ChromeIcons.RowMeta", StringComparison.Ordinal) && ancestors.Contains("control is Button", StringComparison.Ordinal),
            "HelpTopics.Ancestors does not read a Button's command row");
        Check(ancestors.IndexOf("HasMeta(Meta)", StringComparison.Ordinal) < ancestors.IndexOf("HasMeta(ChromeIcons.RowMeta)", StringComparison.Ordinal),
            "a control's own help_topic mark does not win over its button row");
    }

    // Never 6: a help card takes the text field's keys.
    private static void K2M11HelpCardNeverTakesTextFieldKeys()
    {
        string card = Read("app/Chrome/Ui/HelpCard.cs");
        string open = card.Split("public void Open(HelpCardModel card")[1].Split("\n    }\n")[0];
        Check(open.Contains("owner is LineEdit or TextEdit", StringComparison.Ordinal),
            "HelpCard.Open steals focus from a text field without checking LineEdit or TextEdit");
        Check(open.Contains("if (inText) previousFocus = null;\n        else GrabFocus();", StringComparison.Ordinal)
            || (open.Contains("if (inText)", StringComparison.Ordinal) && open.Contains("else GrabFocus();", StringComparison.Ordinal)),
            "HelpCard.Open still calls GrabFocus unconditionally");
        Check(card.Contains("Closed += RestoreFocus;", StringComparison.Ordinal) && card.Contains("private void RestoreFocus()", StringComparison.Ordinal),
            "HelpCard does not restore focus to a non-text control when closed");
    }

    // Never 7: a full path of the person's stands on the screen or in the record.
    private static void K2M9NoFullPathOnScreenOrInRecord()
    {
        using var outer = new TestFolder();
        string privateRoot = Path.Combine(outer.Path, "AdaPrivateHome");
        string filesDir = Path.Combine(privateRoot, "files");
        string archiveDir = Path.Combine(filesDir, "work", "experiments");
        Directory.CreateDirectory(archiveDir);
        string manifest = Path.Combine(archiveDir, "MANIFEST.json");
        string cert = Path.Combine(filesDir, "R01.json");
        File.WriteAllText(manifest, "{}");
        File.WriteAllText(cert, "{}");

        var window = new ResearchWindow();
        window.Desk.UnitMode = true;
        window.Desk.UnitRoot = filesDir;
        Check(window.Desk.OpenTyped("files/r1"), "open");
        window.Step();
        Check(window.Desk.AddTyped("files/R01.json"), "add R01");
        window.Desk.AddTyped(@"C:\Users\AdaPrivateHome\secret.json");
        window.Desk.AddTyped("../secret.json");
        window.Step();

        string screen = window.Screen() + "\n" + string.Join("\n", window.Desk.FolderFiles.Select(f => f.Name));
        Check(!Regex.IsMatch(screen, @"AdaPrivateHome|Users|[A-Za-z]:[\\/]|\\\\"),
            "full path leaked to screen: " + screen);

        // Redaction strips full disk paths for console echo while keeping relative archive paths.
        Equal(FileChoice.Redacted(@"C:\Users\AdaPrivateHome\archive\MANIFEST.json"), "MANIFEST.json");
        Equal(FileChoice.Redacted("/home/ada/archive/R01.json"), "R01.json");
        Equal(FileChoice.Redacted(@"\\server\share\notes\R01.json"), "R01.json");
        Equal(FileChoice.Redacted("files/work/experiments/MANIFEST.json"), "files/work/experiments/MANIFEST.json");

        string shell = Repo("renderer/shell/project/ShellChrome.cs");
        string echo = shell.Split("void Echo(string command, string? argument)")[1].Split("\n        }\n")[0];
        Check(echo.Contains("FileChoice.Redacted(", StringComparison.Ordinal),
            "ShellChrome.Echo writes unredacted full paths into the console record");
        string live = Repo("renderer/shell/project/ResearchLive.cs");
        Check(!Regex.IsMatch(live, @"GD\.|Log\b|PushError|PushWarning|e\.Message"),
            "ResearchLive writes a log or exception message");
    }

    // Positive M9 workflow: typed paths work relative to files/<name> in a unit and with any path outside a unit.
    private static void K2M9TypedPathsWorkInUnitAndOutsideUnit()
    {
        using var dir = new TestFolder();
        string filesDir = Path.Combine(dir.Path, "files");
        string manifestSub = Path.Combine(filesDir, "work", "experiments", "language-lx", "envelope-facts");
        string certSub = Path.Combine(filesDir, "research", "jumbling", "restoration", "15-lowering-machine", "results", "certificates");
        Directory.CreateDirectory(manifestSub);
        Directory.CreateDirectory(certSub);
        string manifestPath = Path.Combine(manifestSub, "MANIFEST.json");
        string certPath = Path.Combine(certSub, "R01.json");
        File.WriteAllText(manifestPath, "{}");
        File.WriteAllText(certPath, "{}");

        // In a unit: both `files/<rel>` and `<rel>` work, and FolderFiles lists bare names.
        var unit = new ResearchWindow();
        unit.Desk.UnitMode = true;
        unit.Desk.UnitRoot = filesDir;
        Check(unit.Desk.OpenTyped("files/r-session"), "unit open");
        unit.Step();
        Equal(unit.Desk.Phase, DeskPhase.Open);
        Sequence(unit.Desk.FolderFiles.Select(f => f.Name), new[] { "MANIFEST.json", "R01.json" }, "unit folder files");
        Check(unit.Desk.AddTyped("files/research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json"), "unit add with files/ prefix");
        unit.Step();
        Check(unit.Desk.ImportTyped("work/experiments/language-lx/envelope-facts/MANIFEST.json"), "unit import without files/ prefix");
        unit.Step();
        Equal(unit.Host.Sent.Count(s => s.Row == ResearchDesk.Import), 1, "unit import sent");

        // Outside a unit: full paths work on OpenTyped, AddTyped, and ImportTyped.
        var plain = new ResearchWindow();
        plain.Desk.UnitMode = false;
        Check(plain.Desk.OpenTyped(Path.Combine(dir.Path, "plain-session")), "non-unit full path open");
        plain.Step();
        Equal(plain.Desk.Phase, DeskPhase.Open);
        Check(plain.Desk.AddTyped(certPath), "non-unit full path add");
        plain.Step();
        Check(plain.Desk.ImportTyped(manifestPath), "non-unit full path import");
        plain.Step();
        Equal(plain.Host.Sent.Count(s => s.Row == ResearchDesk.Import), 1, "non-unit import sent");
    }

    // The claim files of M9 in a unit's `files`, two of them under names that the list shows twice or in other letters.
    private static ResearchWindow M9Files(TestFolder dir, string certificate = "{}")
    {
        foreach (var (name, text) in new[]
        {
            ("assets/manifest.json", "{}"), ("one/same.json", "{}"), ("two/same.json", "{}"), ("work/MANIFEST.json", "{}"), ("fixtures/wj-I_a.menu.json", "{}"),
            (ResearchR01, certificate), ("research/jumbling/restoration/16-six-jams/jams.json", "{}"),
            ("research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json", "{}"),
        })
        {
            string path = Path.Combine(dir.Path, "files", name);
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            File.WriteAllText(path, text);
        }
        var window = new ResearchWindow();
        (window.Desk.UnitMode, window.Desk.UnitRoot) = (true, Path.Combine(dir.Path, "files"));
        Check(window.Desk.OpenTyped("files/check"), "unit open");
        return window.Step();
    }

    // The list shows names without their folders, so a name of the list is all that somebody can type.
    private static void K2M9ANameOfTheListIsThatFile()
    {
        using var dir = new TestFolder();
        ResearchWindow window = M9Files(dir);
        Check(window.Desk.AddTyped("R01.json"), "a listed name was not taken: " + window.Desk.Why);
        window.Step();
        Check(window.Desk.ImportTyped("MANIFEST.json"), "the manifest was not taken by its name: " + window.Desk.Why);
        window.Step();
        // Never the other manifest, and never one of two files that have the name.
        Check(window.Host.Calls.Any(c => c.StartsWith("grant ", StringComparison.Ordinal) && c.EndsWith("MANIFEST.json", StringComparison.Ordinal))
            && !window.Host.Calls.Any(c => c.EndsWith("manifest.json", StringComparison.Ordinal)), string.Join(", ", window.Host.Calls.Where(c => c.StartsWith("grant", StringComparison.Ordinal))));
        Check(!window.Desk.AddTyped("same.json"), "one of two files with the name was taken");
        Check(!window.Desk.AddTyped("journal"), "a file that the list leaves out was taken by its name");
    }

    private static void K2M9TheWholeFolderIsAddedAtOnce()
    {
        using var dir = new TestFolder();
        ResearchWindow window = M9Files(dir);
        window.Desk.AddTyped("R01.json");
        window.Step();
        Check(!window.Desk.FolderTaken, "the list goes while files are left");
        int Grants() => window.Host.Calls.Count(c => c.StartsWith("grant ", StringComparison.Ordinal));
        int before = Grants();
        window.Desk.AddAll();
        window.Step();
        Equal(window.Desk.Files.Count, 8, "not every file was added once: " + string.Join(", ", window.Desk.Files.Select(f => f.Name)));
        Equal(Grants(), before + 7, "a file that was added is added again");
        Check(window.Desk.FolderTaken, "the list stays though nothing is left to add");
        window.Desk.AddAll();
        Equal(Grants(), before + 7);
        window.Desk.Close();
        window.Step();
        Check(!window.Desk.FolderTaken, "a closed folder is taken");
        window.Desk.AddAll();
        Equal(Grants(), before + 7, "files are added to a closed session");
        string pane = Read("app/Chrome/Ui/ResearchPane.cs"), live = Repo("renderer/shell/project/ResearchLive.cs");
        Check(pane.Contains("Safe.Raise(Asked, ResearchDesk.AllAction)", StringComparison.Ordinal) && live.Contains("case ResearchDesk.AllAction: Desk.AddAll(); break;", StringComparison.Ordinal)
            && pane.Contains("!live.FolderTaken", StringComparison.Ordinal), "the pane does not offer the whole folder, or keeps its list");
    }

    // The archive has some five hundred claims, and the one that somebody has the name of is found by it.
    private static void K2M9AClaimIsOpenedByItsName()
    {
        ResearchWindow window = new ResearchWindow().Open();
        JsonArray rows = window.Host.Cases["claims, ready"]!["answer"]!["answer"]!["rows"]!.AsArray();
        JsonNode twin = rows[0]!.DeepClone();
        twin["group"] = ((string)twin["group"]!).Replace("research/", "elsewhere/", StringComparison.Ordinal);
        rows.Add(twin);
        window.Desk.Read(ResearchRows.Claims);
        window.Step();
        LiveResearch live = window.Model;
        ResearchClaim r01 = live.Claims.Single(c => ResearchModel.Ref(c) == ResearchClaimR01);
        foreach (string words in new[] { "R01.json", " R01.json ", "certificates/R01.json", ResearchR01, r01.Group, "R01.json" })
        {
            if (words != "R01.json") window.Run(ResearchRows.Runs, null);
            window.Run(ResearchRows.Claims, words);
            Equal((live.Tab, live.Open), (ResearchTab.Claims, ResearchClaimR01), words);
        }
        // Never a guess: neither for a name that is no claim's, or a part of one, nor for one that two have.
        string both = live.Shown(live.Claims[0]);
        foreach (string words in new[] { "R99.json", "01.json", "R01", both })
        {
            window.Run(ResearchRows.Claims, words, false);
            Equal(live.Open, ResearchClaimR01, words);
        }
        Check(window.Said[^1].Contains("2 claims", StringComparison.Ordinal), window.Said[^1]);
        // The row without a name is the list, as before.
        window.Run(ResearchRows.Claims, null);
        Equal(live.Open, ResearchClaimR01);
    }

    // The preflight names the claim's files by the roles of the archive, the checker by its own, and one that no claim names: the menu.
    private static void K2M9ACheckNamesWhatItsCheckerTakes()
    {
        const string digest = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
        foreach (var (certificate, stated) in new[] { ("{\"table_digest\": \"" + digest + "\"}", digest), ("{\"table_digest\": \"none\"}", ""), ("[]", ""), ("{", ""), ("{\"table_digest\": 7}", "") })
        {
            using var dir = new TestFolder();
            ResearchWindow window = M9Files(dir, certificate);
            window.Desk.AddAll();
            window.Step();
            window.Desk.Read(ResearchRows.Claims);
            window.Step();
            window.Run(ResearchRows.Open, ResearchClaimR01);
            LiveResearch live = window.Model;
            string Stands(string label) => live.Lines().Where(l => l.Kind == ResearchLineKind.Declare).SelectMany(l => live.Controls(l)).First(c => c.Label == label).Value!;
            Equal(Stands("Inputs"), "table=00021.json, jams=jams.json, menu=");
            Equal(Stands("Digest"), stated, certificate);
            window.Run(ResearchRows.CheckRun, ResearchClaimR01, false);
            Equal(window.Said[^1], stated.Length > 0 ? "Inputs: name a file for menu" : "fill in digest", certificate);
            Equal(window.Host.Sent.Count(s => s.Row == ResearchRows.CheckRun), 0, "a check went out without its menu");
            if (stated.Length == 0) continue;
            window.Run(ResearchRows.CheckRun, "inputs=table=00021.json, jams=jams.json, menu=wj-I_a.menu.json");
            window.Run(ResearchRows.CheckRun, ResearchClaimR01);
            window.Step();
            JsonNode sent = JsonNode.Parse(window.Host.Sent.Last(s => s.Row == ResearchRows.CheckRun).Args)!, asked = JsonNode.Parse((string)window.Host.Cases["check, asked"]!)!;
            foreach (string field in new[] { "checker", "certificate", "digest", "level", "puzzle", "group" }) Equal((string)sent[field]!, (string)asked[field]!, field);
            Sequence(sent["inputs"]!.AsObject().Select(i => i.Key).Order(), asked["inputs"]!.AsObject().Select(i => i.Key).Order(), "the roles that the host's own check took");
        }
        // What is still to name stands at the end of the words, and the box shows that end.
        string pane = Read("app/Chrome/Ui/ResearchPane.cs");
        Check(pane.Contains("control.Argument == LiveResearch.InputsField ? 17 : 5", StringComparison.Ordinal)
            && pane.Contains("if (control.Argument == LiveResearch.InputsField) box.CaretColumn = box.Text.Length;", StringComparison.Ordinal), "the box of the inputs hides what is missing");
        // A checker that nobody wrote down here gets no words that might be wrong.
        var other = new ResearchWindow();
        other.Host.Cases["claims, ready"]!["answer"]!["answer"]!["rows"]!.AsArray().First(r => (string)r!["preflight"]!["kind"]! == "ready")!["preflight"]!["checkers"]![0]!["id"] = "s99.new";
        other.Open();
        other.Run(ResearchRows.Open, ResearchClaimR01);
        Equal(other.Controls().First(c => c.Label == "Inputs").Value, "");
        Equal(other.Controls().First(c => c.Label == "Digest").Value, "");
    }
}
