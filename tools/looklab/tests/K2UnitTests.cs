using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell;

// K2 unit signals: the eight "must never happen" rules, the ready/previews contract, the sibling `files` folder,
// and the external close of a unit start. Program.cs registers this list once.
// What the end of a unit adds to them (UnitEnd.cs). It never happens that:
//   9. a text is lost and the exit code says that nothing was left, or that the text was kept;
//  10. a full disk or a folder that takes no file keeps the window open, takes long, or leaves a part of a text as the text;
//  11. a file that was still being written, or a solve that did not close whole, ends the program with 0.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2UnitTests() => new (string, Action)[]
    {
        (nameof(K2UnitEveryCommittablePreviewGetsExactlyOneLine), K2UnitEveryCommittablePreviewGetsExactlyOneLine),
        (nameof(K2UnitUncommittablePreviewsNeverGetALine), K2UnitUncommittablePreviewsNeverGetALine),
        (nameof(K2UnitReadyWaitsForScreenAndAnsweringServices), K2UnitReadyWaitsForScreenAndAnsweringServices),
        (nameof(K2UnitOffWithoutBothVariables), K2UnitOffWithoutBothVariables),
        (nameof(K2UnitFilesHoldNoPrivateOrStateData), K2UnitFilesHoldNoPrivateOrStateData),
        (nameof(K2UnitOutsideCloseKeepsDraftsAndNeverAsks), K2UnitOutsideCloseKeepsDraftsAndNeverAsks),
        (nameof(K2UnitPreviewWriteNeverOpensOrFlushesToPlatter), K2UnitPreviewWriteNeverOpensOrFlushesToPlatter),
        (nameof(K2UnitPracticeWindowNeverTouchesFirstFiles), K2UnitPracticeWindowNeverTouchesFirstFiles),
        (nameof(K2UnitRepair1OutsideCloseNeverLosesText), K2UnitRepair1OutsideCloseNeverLosesText),
        (nameof(K2UnitRepair2ReadyAllowedWithOpenOverlay), K2UnitRepair2ReadyAllowedWithOpenOverlay),
        (nameof(K2UnitRepair3WindowCloseDistinguishesSystemCloseFromOutside), K2UnitRepair3WindowCloseDistinguishesSystemCloseFromOutside),
        (nameof(K2UnitRepair4OutsideCloseWaitsForWriteJobsAndCancelsCompute), K2UnitRepair4OutsideCloseWaitsForWriteJobsAndCancelsCompute),
        (nameof(K2UnitRepair5SiblingFilesNeverOverwritesOrdinaryDialogFile), K2UnitRepair5SiblingFilesNeverOverwritesOrdinaryDialogFile),
        (nameof(K2UnitRepair6MinimizedWindowStaysMinimized), K2UnitRepair6MinimizedWindowStaysMinimized),
        (nameof(K2UnitATextThatNoFileTakesIsLost), K2UnitATextThatNoFileTakesIsLost),
        (nameof(K2UnitTheEndSaysWhatTheCloseLost), K2UnitTheEndSaysWhatTheCloseLost),
    };

    private static Dictionary<string, string?> K2UnitEnv(string dir, string? unit = "1", string? practice = null) =>
        new(StringComparer.OrdinalIgnoreCase) { ["M600_EVENTS_DIR"] = dir, [UnitSignals.Variable] = unit, [PracticeWindow.Variable] = practice };

    private static string K2UnitReadShared(string path)
    {
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        using var reader = new StreamReader(stream, Encoding.UTF8);
        return reader.ReadToEnd();
    }

    // Must never happen 1: a preview can be committed and has no line, or has two.
    private static void K2UnitEveryCommittablePreviewGetsExactlyOneLine()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        string previews = Path.Combine(folder.Path, UnitSignals.PreviewsFile);
        Check(File.Exists(previews), "previews file was not created at start");
        Equal(K2UnitReadShared(previews), "", "previews must start empty");

        // Each committable preview gets one line, and repeated draws/scrubs/resizes never add a second line.
        Check(signals!.RecordPreview(new UnitFrame(true, false, 3, true, 5, 1)), "first preview got no line");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 3, true, 5, 1)), "same preview wrote a second line");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 4, true, 5, 1)), "resized draw wrote a second line");
        Equal(K2UnitReadShared(previews), "1\n", "first preview line");

        // A replacement preview gets a new line, and a new session counts from 1 again.
        Check(signals.RecordPreview(new UnitFrame(true, false, 3, true, 5, 2)), "replacement preview got no line");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 3, true, 5, 2)), "replacement preview wrote twice");
        Equal(K2UnitReadShared(previews), "1\n2\n", "replacement line");

        signals.ResetSession();
        Check(signals.RecordPreview(new UnitFrame(true, false, 3, true, 1, 1)), "new session preview 1 got no line");
        Equal(K2UnitReadShared(previews), "1\n2\n1\n", "new session line");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 7, false, 4, 4, 3, 3, 0f, null), (ulong?)7, "ready whole preview id");
    }

    // Must never happen 2: a line without a preview that can be committed (refused, out of date, turn's sweep).
    private static void K2UnitUncommittablePreviewsNeverGetALine()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        string previews = Path.Combine(folder.Path, UnitSignals.PreviewsFile);

        // Refused, stale, working, done, partial scrub, mid-sweep, or protection conflict all yield null.
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Refused, 1, false, 4, 4, 3, 3, 0f, null), null, "refused status");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 1, true, 4, 4, 3, 3, 0f, null), null, "build refusal");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Stale, 1, false, 4, 4, 3, 3, 0f, null), null, "stale status");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 1, false, 4, 5, 3, 3, 0f, null), null, "head advanced (out of date)");
        Equal(UnitSignals.WholePreview(false, true, PreviewStatus.Ready, 1, false, 4, 4, 3, 3, 0f, null), null, "long word still computing");
        Equal(UnitSignals.WholePreview(true, false, PreviewStatus.Ready, 1, false, 4, 4, 3, 3, 0f, null), null, "already committed");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 1, false, 4, 4, 2, 3, 0f, null), null, "scrubbed prefix");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 1, false, 4, 4, 3, 3, 0.5f, null), null, "mid-sweep phase");
        Equal(UnitSignals.WholePreview(false, false, PreviewStatus.Ready, 1, false, 4, 4, 3, 3, 0f, "1 protected piece would move"), null, "protection conflict");

        // Turn's sweep (no Preview after pane), held frame, one-view frame, failed frame, null/0 id never write a line.
        Check(!signals!.RecordPreview(new UnitFrame(true, false, 2, false, 4, 1)), "turn sweep / no Preview after pane");
        Check(!signals.RecordPreview(new UnitFrame(true, true, 3, true, 4, 1)), "held frame");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 0, true, 4, 1)), "one-view frame");
        Check(!signals.RecordPreview(new UnitFrame(false, false, 3, true, 4, 1)), "failed frame");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 3, true, 4, null)), "null preview id");
        Check(!signals.RecordPreview(new UnitFrame(true, false, 3, true, 4, 0)), "zero preview id");
        Equal(K2UnitReadShared(previews), "", "uncommittable previews wrote a line");
    }

    // Must never happen 3: ready.json stands before solve is on screen, before previews, twice, half written, or naming absent service.
    private static void K2UnitReadyWaitsForScreenAndAnsweringServices()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        string readyPath = Path.Combine(folder.Path, UnitSignals.ReadyFile);
        string previewsPath = Path.Combine(folder.Path, UnitSignals.PreviewsFile);
        Check(File.Exists(previewsPath) && !File.Exists(readyPath), "previews must exist before ready.json");

        const string partialServices = """{"version":1,"services":{"documents":null,"modules":null,"provenance":null,"recording":{"code":"KN5:x","message":"off"},"views":null}}""";
        var good = new UnitReadyState(true, "session-5c1e", true, 3, true, false, "c9-product-abc123", partialServices);

        Check(!signals!.TryWriteReady(good with { Open = false }), "wrote ready before solve open");
        Check(!signals.TryWriteReady(good with { Confirmed = false }), "wrote ready before confirmed frame");
        Check(!signals.TryWriteReady(good with { TakesKeys = false }), "wrote ready before keys taken");
        Check(!signals.TryWriteReady(good with { Build = "" }), "wrote ready with empty build");
        Check(!signals.TryWriteReady(good with { Session = null }), "wrote ready with null session");
        Check(!signals.TryWriteReady(good with { ServicesJson = null }), "wrote ready when services did not answer");
        Check(!signals.TryWriteReady(good with { ServicesJson = """{"version":2,"services":{}}""" }), "wrote ready on wrong services version");
        Check(!File.Exists(readyPath), "ready.json exists before ready");

        Check(signals.TryWriteReady(good), "ready.json was not written when ready");
        Check(File.Exists(readyPath), "ready.json missing on disk");
        Check(!File.Exists(readyPath + ".partial"), "partial file was left behind");
        string written = File.ReadAllText(readyPath, Encoding.UTF8);
        using (JsonDocument doc = JsonDocument.Parse(written))
        {
            JsonElement root = doc.RootElement;
            string[] keys = root.EnumerateObject().Select(p => p.Name).OrderBy(k => k, StringComparer.Ordinal).ToArray();
            Sequence(keys, new[] { "build", "epoch", "sample", "services", "session" }, "ready.json fields");
            Equal(root.GetProperty("build").GetString(), "c9-product-abc123");
            Equal(root.GetProperty("session").GetString(), "session-5c1e");
            Equal(root.GetProperty("epoch").GetUInt64(), 3UL);
            Equal(root.GetProperty("sample").GetBoolean(), false);
            string[] services = root.GetProperty("services").EnumerateArray().Select(e => e.GetString()!).ToArray();
            Sequence(services, new[] { "documents", "modules", "provenance", "views" }, "answering services only");
        }

        // Never written twice.
        Check(!signals.TryWriteReady(good with { DeviceEpoch = 9, Session = "other" }), "ready.json written twice");
        Equal(File.ReadAllText(readyPath, Encoding.UTF8), written, "ready.json changed after first write");
    }

    // Must never happen 4: without M600_EVENTS_DIR or without M600_UNIT anything is written or window behaves differently.
    private static void K2UnitOffWithoutBothVariables()
    {
        using var folder = new TestFolder();
        var noUnit = K2UnitEnv(folder.Path, unit: null);
        Equal(UnitSignals.TryOpen(name => noUnit.GetValueOrDefault(name)), null, "opened without M600_UNIT");
        var zeroUnit = K2UnitEnv(folder.Path, unit: "0");
        Equal(UnitSignals.TryOpen(name => zeroUnit.GetValueOrDefault(name)), null, "opened with M600_UNIT=0");
        var noDir = new Dictionary<string, string?>(StringComparer.OrdinalIgnoreCase) { [UnitSignals.Variable] = "1" };
        Equal(UnitSignals.TryOpen(name => noDir.GetValueOrDefault(name)), null, "opened without M600_EVENTS_DIR");
        var missingDir = K2UnitEnv(Path.Combine(folder.Path, "nope"));
        Equal(UnitSignals.TryOpen(name => missingDir.GetValueOrDefault(name)), null, "opened with missing M600_EVENTS_DIR");
        Equal(Directory.GetFiles(folder.Path).Length, 0, "files written without both variables");

        // Close behavior and window style stripping rules.
        Check(!UnitSignals.ShouldSkipCloseQuestion(false, true), "non-unit close must not skip question");
        Check(!UnitSignals.ShouldSkipCloseQuestion(true, false), "solver app.exit must keep its question");
        Check(UnitSignals.ShouldSkipCloseQuestion(true, true), "unit external close must skip question");
        Equal(UnitSignals.StripResizeStyles(0x14CF0000L) & 0x00050000L, 0L, "WS_THICKFRAME and WS_MAXIMIZEBOX must be cleared");
        Check(UnitSignals.IsBlockedSystemCommand(0xF030UL) && UnitSignals.IsBlockedSystemCommand(0xF000UL), "SC_MAXIMIZE and SC_SIZE blocked");
        Check(!UnitSignals.IsBlockedSystemCommand(0xF060UL), "SC_CLOSE must not be blocked");
    }

    // Must never happen 5: the files hold a path, a user's name, a document's title or text, or the solve's state.
    private static void K2UnitFilesHoldNoPrivateOrStateData()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        const string okServices = """{"version":1,"services":{"documents":null,"modules":null,"provenance":null,"recording":null,"views":null}}""";

        Check(!signals!.TryWriteReady(new UnitReadyState(true, @"C:\Users\alice\solve", true, 1, true, false, "b1", okServices)), "accepted Windows path as session");
        Check(!signals.TryWriteReady(new UnitReadyState(true, "world/session", true, 1, true, false, "b1", okServices)), "accepted slash path as session");
        Check(!signals.TryWriteReady(new UnitReadyState(true, "s1", true, 1, true, false, @"C:\build\out", okServices)), "accepted path as build");

        Check(signals.TryWriteReady(new UnitReadyState(true, "session-42", true, 2, true, false, "c9-product-deadbeef", okServices)), "rejected clean ready state");
        Check(signals.RecordPreview(new UnitFrame(true, false, 3, true, 1, 9)), "clean preview rejected");

        string readyText = File.ReadAllText(Path.Combine(folder.Path, UnitSignals.ReadyFile), Encoding.UTF8);
        string previewsText = K2UnitReadShared(Path.Combine(folder.Path, UnitSignals.PreviewsFile));
        Check(!readyText.Contains('\\') && !readyText.Contains('/') && !readyText.Contains('\r'), "ready.json has path separator or CR");
        Check(!previewsText.Contains('\r') && previewsText == "9\n", "previews holds only the preview number and LF");
    }

    // Must never happen 6: an outside close waits for an answer nobody gives, loses a draft, or ends with != 0.
    // Also checks Requirement 5: sibling `files` folder granted once when present, silent when absent.
    private static void K2UnitOutsideCloseKeepsDraftsAndNeverAsks()
    {
        // Case A: unsaved text + open preview + running job.
        var host = new K2P3Host();
        host.Run("file.document.new", "script");
        var losses = new[] { new Loss("A preview that is not committed"), new Loss("A running job: Check") };

        // Solver's own app.exit keeps its question.
        Parting asked = host.Services.Leave(UserEvent.Click("window close"), losses);
        Check(!asked.Goes && asked.Losses.Count == 2, "solver app.exit did not keep its question");

        // Outside close in unit mode keeps drafts (via app.exit) and asks nothing.
        var host2 = new K2P3Host();
        host2.Run("file.document.new", "script");
        UnitEnd.Begins(null);
        Parting quiet;
        try { quiet = host2.Services.Leave(UserEvent.Click("window close"), losses); }
        finally { UnitEnd.Clear(); }
        Check(quiet.Goes, "unit outside close asked a question");
        Check(host2.Sent.Any(call => call.StartsWith("app.exit ", StringComparison.Ordinal)), "unit outside close skipped app.exit");
        Equal(host2.Logged.Length, 1, "unit outside close did not save draft via app.exit");

        // Even when the first app.exit hits stale unsaved marks, unit outside close retries with host's current unsaved list.
        var host3 = new K2P3Host();
        host3.Elsewhere(("file.document.new", """{"kind":"script"}"""));
        UnitEnd.Begins(null);
        Parting retried;
        try { retried = host3.Services.Leave(UserEvent.Click("window close"), losses); }
        finally { UnitEnd.Clear(); }
        Check(retried.Goes, "stale unit outside close asked a question");
        Equal(host3.Logged.Length, 1, "stale unit outside close lost an unsaved draft");

        // Sibling `files` folder: granted once when present; nothing happens when absent.
        using var world = new TestFolder();
        string solveDir = Directory.CreateDirectory(Path.Combine(world.Path, "session")).FullName;
        Equal(UnitSignals.SiblingFilesFolder(solveDir), null, "reported files folder when absent");
        string filesDir = Directory.CreateDirectory(Path.Combine(world.Path, "files")).FullName;
        Equal(UnitSignals.SiblingFilesFolder(solveDir), filesDir, "missed sibling files folder");
        SessionServices.StartFolder = filesDir;
        try
        {
            var host4 = new K2P3Host();
            Check(host4.Folders.Values.Any(p => string.Equals(p, filesDir, StringComparison.OrdinalIgnoreCase)), "sibling files folder was not opened via m6h_open_folder");
            Equal(host4.Said.Count, 0, "opening sibling files folder said something");
        }
        finally { SessionServices.StartFolder = null; }
    }

    // Must never happen 7 (Repair 8): a frame waits for the disk; real OS lock + real flush callback, no fake always-constant counters.
    private static void K2UnitPreviewWriteNeverOpensOrFlushesToPlatter()
    {
        string model = Repo("tools/looklab/app/Chrome/Model/UnitSignals.cs");
        Check(!model.Contains("OpenCount", StringComparison.Ordinal) && !model.Contains("DiskFlushCount", StringComparison.Ordinal),
            "fake always-constant OpenCount/DiskFlushCount still present");
        string recordBody = model.Split("public bool RecordPreview(")[1].Split("\n    }")[0];
        Check(recordBody.Contains("_previews.Flush(false);", StringComparison.Ordinal)
            && !recordBody.Contains("Flush(true)", StringComparison.Ordinal) && !recordBody.Contains("new FileStream", StringComparison.Ordinal),
            "RecordPreview flushes to platter or opens a file");
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        var flushes = new List<bool>();
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name), toDisk => flushes.Add(toDisk));
        Check(signals != null, "unit signals did not open");
        string previews = Path.Combine(folder.Path, UnitSignals.PreviewsFile);
        // Exclusive write share (FileShare.Read | FileShare.Delete) proves RecordPreview cannot reopen the file for writing.
        bool blocked = false;
        try { using var _ = new FileStream(previews, FileMode.Open, FileAccess.Write, FileShare.ReadWrite); }
        catch (IOException) { blocked = true; }
        Check(blocked, "previews file did not hold exclusive write share");
        Check(signals!.RecordPreview(new UnitFrame(true, false, 3, true, 2, 4)), "preview line not written");
        Check(signals.RecordPreview(new UnitFrame(true, false, 3, true, 2, 5)), "second preview line not written");
        Sequence(flushes, new[] { false, false }, "flushes must be non-platter only");
        Equal(K2UnitReadShared(previews), "4\n5\n", "shared reader did not see written lines");
    }

    // Must never happen 8: a practice copy writes into the first window's files.
    private static void K2UnitPracticeWindowNeverTouchesFirstFiles()
    {
        using var folder = new TestFolder();
        string firstEvents = Directory.CreateDirectory(Path.Combine(folder.Path, "events")).FullName;
        string copyEvents = PracticeWindow.Events(firstEvents)!;
        Check(copyEvents != firstEvents && Path.GetFileName(copyEvents) == "practice-1", "practice copy lost its own events folder");

        var copyVars = PracticeWindow.Variables(
            new[] { "M600_UNIT", "M600_EVENTS_DIR", "M600_SESSION_DIR", "M600_CHROME", "M600_BUILD_IDENTITY" },
            Path.Combine(folder.Path, "copy-solve"), copyEvents, false);
        Check(!copyVars.ContainsKey(UnitSignals.Variable), "a unit's practice copy is no unit's window");
        Equal(copyVars[PracticeWindow.Variable], "1", "practice copy missing M600_PRACTICE=1");
        Equal(copyVars["M600_EVENTS_DIR"], copyEvents, "practice copy kept first window's events folder");

        // A copy counts its previews in its own folder. In the first window's folder it opens nothing.
        var firstEnv = K2UnitEnv(firstEvents, unit: "1");
        using UnitSignals? first = UnitSignals.TryOpen(name => firstEnv.GetValueOrDefault(name));
        Check(first != null, "first window did not open unit signals");
        Check(first!.RecordPreview(new UnitFrame(true, false, 3, true, 1, 1)), "first window preview not written");
        var forced = K2UnitEnv(firstEvents, unit: "1", practice: "1");
        Equal(UnitSignals.TryOpen(name => forced.GetValueOrDefault(name)), null, "practice window opened the first window's signals");
        var copyEnv = K2UnitEnv(copyEvents, unit: "1", practice: "1");
        using (UnitSignals? copy = UnitSignals.TryOpen(name => copyEnv.GetValueOrDefault(name)))
            Check(copy?.RecordPreview(new UnitFrame(true, false, 3, true, 1, 7)) == true, "a unit's practice copy does not count its previews");
        Equal(K2UnitReadShared(Path.Combine(copyEvents, UnitSignals.PreviewsFile)), "7\n", "the practice copy counted elsewhere");
        // Its window has the size of a unit's, whole on the screen.
        var screen = new CopyPlace(0, 0, 2560, 1392);
        Equal(PracticeWindow.Beside(new CopyPlace(0, 40, 1280, 720), screen, 32, true), new CopyPlace(1280, 40, 1280, 720));
        Equal(PracticeWindow.Beside(new CopyPlace(640, 40, 1280, 720), screen, 32, true), new CopyPlace(1280, 672, 1280, 720));
        Check(Repo("renderer/shell/project/ShellAdapters.Practice.cs").Contains("System.Environment.GetEnvironmentVariable(UnitSignals.Variable) == \"1\");"), "a unit's practice copy has another size");
        Check(Repo("renderer/shell/project/FileDialogs.cs").Contains("|| System.Environment.GetEnvironmentVariable(UnitSignals.Variable) == \"1\")"), "a unit opens a dialog that shows the person's folders");
        Equal(K2UnitReadShared(Path.Combine(firstEvents, UnitSignals.PreviewsFile)), "1\n", "practice window touched first window's previews");
    }

    // Repair 1: outside close never loses text on refused/busy/write-fail/twice-stale/Field.Kept/SessionRefused, and sets UnsavedExit.
    private static void K2UnitRepair1OutsideCloseNeverLosesText()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        var losses = new[] { new Loss("A preview that is not committed") };
        (Parting Part, bool Unsaved) RunOutside(K2P3Host h)
        {
            UnitEnd.Begins(signals!.SaveUnsaved);
            try { return (h.Services.Leave(UserEvent.Click("window close"), losses), UnitEnd.Code == SessionLifecycle.UnsavedExit); }
            finally { UnitEnd.Clear(); }
        }
        // Clean app.exit saves drafts normally: no fallback file and exit code 0 (Unsaved == false).
        var clean = new K2P3Host();
        clean.Run("file.document.new", "script");
        clean.Put(clean.Docs.Keys.First(), "clean-draft");
        var cleanRes = RunOutside(clean);
        Check(cleanRes.Part.Goes && !cleanRes.Unsaved, "clean outside close flagged unsaved or asked");
        Equal(Directory.GetFiles(folder.Path, "unsaved-*.txt").Length, 0, "clean outside close wrote fallback file");

        // With Jumble on the session has no log and keeps the draft with the solve: nothing is lost here either.
        var logless = new K2P3Host { Jumble = true };
        logless.Run("file.document.new", "script");
        logless.Put(logless.Docs.Keys.First(), "logless-draft");
        var loglessRes = RunOutside(logless);
        Check(loglessRes.Part.Goes && !loglessRes.Unsaved && logless.Logged.SequenceEqual(new[] { "logless-draft" }), "an outside close without a log flagged unsaved or asked");
        Equal(Directory.GetFiles(folder.Path, "unsaved-*.txt").Length, 0, "an outside close without a log wrote a fallback file");

        // 1a: app.exit refused (nothing keeps the draft).
        var refused = new K2P3Host();
        refused.Refuse();
        refused.Run("file.document.new", "script");
        refused.Put(refused.Docs.Keys.First(), "refused-draft");
        var r1 = RunOutside(refused);
        Check(r1.Part.Goes && r1.Unsaved, "refused outside close did not flag unsaved or asked");
        Equal(File.ReadAllText(Path.Combine(folder.Path, "unsaved-1.txt"), Encoding.UTF8), "refused-draft", "refused draft text");

        // 1b: app.exit busy.
        var busy = new K2P3Host();
        busy.Run("file.document.new", "script");
        busy.Put(busy.Docs.Keys.First(), "busy-draft");
        busy.Refuses = "KN7:busy.lane_full: busy";
        var r2 = RunOutside(busy);
        Check(r2.Part.Goes && r2.Unsaved, "busy outside close did not flag unsaved or asked");
        Equal(File.ReadAllText(Path.Combine(folder.Path, "unsaved-2.txt"), Encoding.UTF8), "busy-draft", "busy draft overwrote or missing");

        // 1c: app.exit write failure (disk full).
        var diskFull = new K2P3Host();
        diskFull.Run("file.document.new", "script");
        diskFull.Put(diskFull.Docs.Keys.First(), "disk-full-draft");
        diskFull.Unwritable["session.c600log"] = "disk full";
        var r3 = RunOutside(diskFull);
        Check(r3.Part.Goes && r3.Unsaved, "write-failure outside close did not flag unsaved or asked");
        Equal(File.ReadAllText(Path.Combine(folder.Path, "unsaved-3.txt"), Encoding.UTF8), "disk-full-draft", "write-failure draft missing");

        // 1d: app.exit twice out of date (stale twice).
        var stale2 = new K2P3Host();
        stale2.Elsewhere(("file.document.new", """{"kind":"script"}"""));
        string staleId = stale2.Docs.Keys.First();
        stale2.Writes(staleId, "stale-once");
        stale2.After("documents", () => stale2.Writes(staleId, "stale-twice-draft"));
        var r4 = RunOutside(stale2);
        Check(r4.Part.Goes && r4.Unsaved, "twice-stale outside close did not flag unsaved or asked");
        Check(Directory.GetFiles(folder.Path, "unsaved-*.txt").Any(p => File.ReadAllText(p, Encoding.UTF8) is "stale-once" or "stale-twice-draft"),
            "twice-stale draft not saved to unsaved-*.txt");

        // 1e: script field holds text that the session did not take (Field.Kept).
        var kept = new K2P3Host();
        kept.Opened("a.6cs", "old");
        kept.Show("solves/a.6cs");
        var box = new K2P3Box(kept);
        kept.NoEdit = "too long";
        box.Type("refused-by-session", false);
        var r5 = RunOutside(kept);
        Check(r5.Part.Goes && r5.Unsaved, "Field.Kept outside close did not flag unsaved or asked");
        Check(Directory.GetFiles(folder.Path, "unsaved-*.txt").Any(p => File.ReadAllText(p, Encoding.UTF8) == "refused-by-session"),
            "Field.Kept text not saved to unsaved-*.txt");
        Equal(File.ReadAllText(Path.Combine(folder.Path, "unsaved-1.txt"), Encoding.UTF8), "refused-draft", "earlier unsaved file was overwritten");

        // 1f: the host refuses to close over unsaved texts: the window's own go into files, and the exit code says so.
        UnitEnd.Begins(signals!.SaveUnsaved);
        try { UnitEnd.Closed(false, true, new[] { "refused-by-host" }); Equal(new SessionLifecycle(new K2P2Host(), null).ExitCode, SessionLifecycle.UnsavedExit); }
        finally { UnitEnd.Clear(); }
        Check(Directory.GetFiles(folder.Path, "unsaved-*.txt").Any(p => File.ReadAllText(p, Encoding.UTF8) == "refused-by-host"), "a text that the host still had is lost");
        Equal(SessionLifecycle.UnsavedExit, 4, "UnsavedExit code");
    }

    // A file of a disk that takes only the first bytes.
    private sealed class K2UnitFullDisk(string path) : FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.Read)
    {
        public override void Write(ReadOnlySpan<byte> bytes) { base.Write(bytes[..1]); throw new IOException("There is not enough space on the disk."); }
    }

    // Must never happen 9 and 10: a full disk, a folder that takes no file and one that is gone. The window goes all the same, after one
    // try for each text, and nothing stays that looks like the text.
    private static void K2UnitATextThatNoFileTakesIsLost()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        int tries = 0;
        Func<string, Stream>? disk = null;
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name), null, path => { tries++; return disk!(path); });
        int? Ends()
        {
            var host = new K2P3Host();
            host.Refuse();
            host.Run("file.document.new", "script");
            host.Put(host.Docs.Keys.First(), "a draft");
            tries = 0;
            UnitEnd.Begins(signals!.SaveUnsaved);
            try { Check(host.Services.Leave(UserEvent.Click("window close"), Array.Empty<Loss>()).Goes, "the window stays"); return UnitEnd.Code; }
            finally { UnitEnd.Clear(); }
        }
        foreach (Func<string, Stream> broken in new Func<string, Stream>[] { path => new K2UnitFullDisk(path), _ => throw new UnauthorizedAccessException(), _ => throw new DirectoryNotFoundException() })
        {
            disk = broken;
            Equal((Ends(), tries), (SessionLifecycle.LostExit, 1), "a text that no file took");
            Equal(Directory.GetFiles(folder.Path, "unsaved-*.txt").Length, 0, "a part of a text stands there as the text");
        }
        // One that another program made in that very moment is passed by, and never written over.
        disk = path => { if (path.EndsWith("-1.txt", StringComparison.Ordinal)) File.WriteAllText(path, "theirs"); return new FileStream(path, FileMode.CreateNew); };
        Equal((Ends(), tries), (SessionLifecycle.UnsavedExit, 2));
        Equal((File.ReadAllText(Path.Combine(folder.Path, "unsaved-1.txt")), File.ReadAllText(Path.Combine(folder.Path, "unsaved-2.txt"))), ("theirs", "a draft"));
        // The worst counts: a text that was kept before does not hide the lost one.
        UnitEnd.Begins(text => text == "kept" ? "file" : null);
        try { UnitEnd.Keeps("kept"); Equal(UnitEnd.Code, 4); UnitEnd.Keeps("lost"); UnitEnd.Keeps("kept"); Equal(UnitEnd.Code, 6); }
        finally { UnitEnd.Clear(); }
        Equal(UnitEnd.Code, null, "the next unit begins with this one's end");
    }

    // Must never happen 9 and 11: what the solver typed and never entered, a file that was not whole when the time was over, and what the
    // host says of its close.
    private static void K2UnitTheEndSaysWhatTheCloseLost()
    {
        int? After(Action close) { UnitEnd.Begins(_ => "file"); try { close(); return UnitEnd.Code; } finally { UnitEnd.Clear(); } }
        int? Leaving(Loss loss) => After(() => Check(new K2P3Host().Services.Leave(UserEvent.Click("window close"), new[] { loss }).Goes, "a unit asks"));
        Equal(Leaving(new Loss("a.6cs", SaveAs: "7")), 4, "an unsaved text is lost without a word");
        // A word that only stands typed leaves the end of a unit whole: at any other code the judge can prove nothing of it.
        foreach (var none in new[] { new Loss("A word of the draft", Of: "U R"), new Loss("A preview that is not committed"), new Loss("A running job: Check") }) Equal(Leaving(none), null, none.Words);
        // whole; refused over unsaved texts, with and without one that the window has; any other failure.
        Equal(After(() => UnitEnd.Closed(true, false, new[] { "x" })), null);
        Equal(After(() => UnitEnd.Closed(false, true, new[] { "x" })), 4);
        Equal(After(() => UnitEnd.Closed(false, true, Array.Empty<string>())), 6, "the host had a text that nobody has now");
        Equal(After(() => { UnitEnd.Keeps("x"); UnitEnd.Closed(false, true, Array.Empty<string>()); }), 4, "the text was kept before the close");
        Equal(After(() => { UnitEnd.Unentered(); UnitEnd.Closed(false, true, Array.Empty<string>()); }), 6, "a typed word hides a lost text");
        int files = 0; UnitEnd.Begins(_ => $"file {++files}"); try { UnitEnd.Unentered(); UnitEnd.Closed(false, true, new[] { "x", "y" }); UnitEnd.Closed(false, true, new[] { "x" }); Equal((files, UnitEnd.Code), (2, (int?)4), "each text gets one file"); } finally { UnitEnd.Clear(); }
        Equal(After(() => UnitEnd.Closed(false, false, new[] { "x" })), 6, "a solve that did not close whole passes for one that did");
        // What only the window knows: which failure it was, and that the time for a file is over.
        string tell = Repo("renderer/shell/project/Shell.cs").Split("private bool TellClose(")[1].Split("private void QuitNow()")[0], prep = Repo("renderer/shell/project/Shell.Unit.cs").Split("private bool PrepareUnitClose()")[1].Split("\n    }")[0];
        Check(tell.Contains("UnitEnd.Closed(closed.Code == HostLibrary.Ok && closed.Pass, stays && closed.Error.StartsWith(ServiceAnswers.Confirm, StringComparison.Ordinal)", StringComparison.Ordinal), "the end of the close is not told");
        K2P4InOrder(prep, "the wait for a file", "Any(UnitSignals.MustWaitOnClose)", "CloseJobWaitSeconds", "return false;", "UnitEnd.Loses();", "UnitEnd.Begins(");
    }

    // Repair 2: ready.json must be written even while an overlay is open.
    private static void K2UnitRepair2ReadyAllowedWithOpenOverlay()
    {
        string unit = Repo("renderer/shell/project/Shell.Unit.cs");
        string ready = unit.Split("private void NoteUnitReady(")[1].Split("\n    }")[0];
        Check(!ready.Contains("OpenOverlay", StringComparison.Ordinal), "NoteUnitReady still blocks ready.json when an overlay is open");
    }

    // Repair 3: window close distinguishes WM_SYSCOMMAND(SC_CLOSE) (cross / Alt+F4) from outside WM_CLOSE.
    private static void K2UnitRepair3WindowCloseDistinguishesSystemCloseFromOutside()
    {
        using var folder = new TestFolder();
        var env = K2UnitEnv(folder.Path);
        using UnitSignals? signals = UnitSignals.TryOpen(name => env.GetValueOrDefault(name));
        Check(signals != null, "unit signals did not open");
        // Cross / Alt+F4: WM_SYSCOMMAND(SC_CLOSE) followed by WM_CLOSE -> not external.
        Check(!signals!.OnWindowMessage(0x0112, 0xF060), "SC_CLOSE was blocked");
        Check(!signals.OnWindowMessage(0x0010, 0), "WM_CLOSE was blocked");
        Check(!signals.TakeExternalClose(), "cross/Alt+F4 was mistaken for outside WM_CLOSE");
        // Solver app.exit: no WM_CLOSE at all -> not external.
        Check(!signals.TakeExternalClose(), "app.exit was mistaken for outside WM_CLOSE");
        // Outside WM_CLOSE (after a prior cancelled manual close): bare WM_CLOSE -> external.
        Check(!signals.OnWindowMessage(0x0010, 0), "outside WM_CLOSE was blocked");
        Check(signals.TakeExternalClose(), "outside WM_CLOSE was not recognized");
        Check(!signals.TakeExternalClose(), "external close flag was not cleared after take");
        // SC_MAXIMIZE / SC_SIZE remain blocked.
        Check(signals.OnWindowMessage(0x0112, 0xF030) && signals.OnWindowMessage(0x0112, 0xF000), "maximize/size not blocked");
    }

    // Repair 4: outside close waits for save/export/backup jobs (up to 30s) and cancels only computations/programs/searches.
    private static void K2UnitRepair4OutsideCloseWaitsForWriteJobsAndCancelsCompute()
    {
        Equal(UnitSignals.CloseJobWaitSeconds, 30.0, "wait limit must be 30s");
        foreach (string row in new[] { "file.document.save", "file.document.save_as", "file.log.export", "file.session.backup", "app.exit" })
            Check(UnitSignals.MustWaitOnClose(new SessionJob("session", 1, "c", "r", row, true)), row + " must be waited for");
        foreach (var (owner, row) in new[] { ("session", "file.document.compile"), ("session", "file.log.check"), ("session", "program.run"),
            ("session", "search.setup"), ("view", (string?)null), ("research", "research.run") })
            Check(!UnitSignals.MustWaitOnClose(new SessionJob(owner, 2, "c", "r", row, true)), $"{owner}/{row} must be cancelled");
        string unit = Repo("renderer/shell/project/Shell.Unit.cs");
        string prep = unit.Split("PrepareUnitClose(")[1].Split("\n    }")[0];
        Check(prep.Contains("MustWaitOnClose", StringComparison.Ordinal) && prep.Contains("CloseJobWaitSeconds", StringComparison.Ordinal),
            "PrepareUnitClose does not wait up to 30s for save/export/backup jobs");
    }

    // Repair 5: launch.py --unit without M600_OVERLAY_DIR must not overwrite the person's ordinary -files.txt.
    private static void K2UnitRepair5SiblingFilesNeverOverwritesOrdinaryDialogFile()
    {
        Equal(UnitSignals.DialogFolderFile(null), null, "null overlay dir must not yield -files.txt");
        Equal(UnitSignals.DialogFolderFile(""), null, "empty overlay dir must not yield -files.txt");
        Equal(UnitSignals.DialogFolderFile(@"C:\unit\overlay\"), @"C:\unit\overlay-files.txt", "explicit unit overlay dir");
        string unit = Repo("renderer/shell/project/Shell.Unit.cs");
        Check(!unit.Contains("OS.GetUserDataDir()", StringComparison.Ordinal), "InitUnit still writes ordinary userDataDir -files.txt");
    }

    // Repair 6: a minimized unit window stays minimized.
    private static void K2UnitRepair6MinimizedWindowStaysMinimized()
    {
        Check(!UnitSignals.NeedsWindowRelock(minimized: true, windowed: false, width: 0, height: 0), "minimized window was relocked");
        Check(!UnitSignals.NeedsWindowRelock(minimized: false, windowed: true, width: 1280, height: 720), "correct 1280x720 window was relocked");
        Check(UnitSignals.NeedsWindowRelock(minimized: false, windowed: true, width: 800, height: 600), "resized window was not relocked");
        Check(UnitSignals.NeedsWindowRelock(minimized: false, windowed: false, width: 1280, height: 720), "maximized window was not relocked");
        string unit = Repo("renderer/shell/project/Shell.Unit.cs");
        string step = unit.Split("private void StepUnitWindow()")[1].Split("\n    }")[0];
        Check(step.Contains("Minimized", StringComparison.Ordinal), "StepUnitWindow restores a minimized window");
    }
}
