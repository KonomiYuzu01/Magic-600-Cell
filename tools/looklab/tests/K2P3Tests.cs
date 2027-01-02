using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 wiring package P3, the shell's half: the window's documents, recorder and views are the session's own. The rules are
// renderer/shell/project/SessionServices.cs, run here behind the shell's own gate and feed against K2P3Host.cs. The window's own
// wiring is read from its source, because the lab does not build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P3Tests() => new Action[]
    {
        K2P3TheWindowShowsTheSessionsOwnDocuments, K2P3AFileIsNamedByItsFolder, K2P3EachRowSendsWhatTheTableTakes, K2P3AnAbsentServiceGivesTheHostsReason,
        K2P3AJobIsAwaitedAndNotWaitedFor, K2P3AJobThatEndsAtOnceIsTaken, K2P3ACancelledJobLeavesNoAnswer, K2P3AnAnswerForOtherBytesIsDropped,
        K2P3AnAnswerOfAnEarlierSessionIsDropped, K2P3AnAnswerOfAnotherFolderIsDropped, K2P3UnsavedTextIsKnown, K2P3ANewSessionGetsItsFoldersAgain,
        K2P3TheRecorderIsTheSessions, K2P3AFurtherViewCanBeClosed, K2P3TheFieldIsAScriptOfTheSession, K2P3TheFieldSaysWhoseItsScriptIs, K2P3ARowTakesTheFieldsTextAlong,
        K2P3AChangeIsOfTheTextThatWasShown, K2P3AnEditNeedsItsOwnAnswer, K2P3ARefusedTextStopsWhatWouldLeaveIt, K2P3UnreadableIsNotThePreviousScript,
        K2P3ARowIsForWhatTheSolverSaw, K2P3OneFileIsOneDocument, K2P3AnUnknownDocumentIsRefusedByName, K2P3AFoldersNameStaysWithItsFolder,
        K2P3AClosedDocumentTakesItsPaneWithIt, K2P3ACheckSpeaksOfTheFileAsItWasRead, K2P3ARecordingsNameIsData, K2P3AResultNamesItsDocument,
        K2P3AResultIsWhollyItsJobs, K2P3AnAnswerThatIsNoneIsNotActedOn, K2P3AListThatIsNoneChangesNothing, K2P3AChoiceIsForTheListedTexts,
        K2P3TheWindowLeavesOnTheSolversWord, K2P3ASaveWithoutALogSaysWhereTheTextsAre, K2P3TheWayBackEndsWithItsScript, K2P3ACopiedTextStopsTheRowsOfItsScript, K2P3AFileIsReplacedOnTheSolversYes,
        K2P3ARefusedExitAsksAnew, K2P3TheQuestionsAnswersStayInView, K2P3TheWindowsOwnPartKeepsTheOrder, K2P3TheRowsScriptSaysWhatTheSessionSays, K2P3TheHostIsCalledInOnePlace,
        K2P3NoSampleOutsideSampleMode, K2P3ASaveThatNothingConfirmsSaysSo, K2P3TextsThatWereNotReadAreTold, K2P3UnconfirmedExitWarnsBeforeClosing,
        K2P3TextsThatCameBackAreNamedOnce, K2P3TroubleWithTheUnsavedTextsIsToldOnce, K2P3TheTextsAreKeptWhenTheWindowLosesTheFront,
    }.Select(run => (run.Method.Name, run));

    private const string K2P3Unknown = "refused: its outcome is unknown", K2P3Moved = "refused: " + SessionGate.Changed;
    private static readonly (string, string) K2P3NewScript = ("file.document.new", """{"kind":"script"}"""), K2P3CloseA = ("file.document.close", """{"document":"solves/a.6cs"}"""), K2P3OpenA = ("file.document.open", """{"file":"solves/a.6cs"}""");
    private static string K2P3Path(string name) => Path.Combine(K2P3Folder, name);
    private static string? K2P3Call(string line) => CallLine.Read(line, K2P3Registry.Value)!.Argument;
    // A script of a file is open and in the field.
    private static (K2P3Host Host, K2P3Box Box) K2P3Script(string text = "one") { var host = new K2P3Host(); var box = new K2P3Box(host); host.Opened("a.6cs", text); return (host, box); }

    // Item 1: the tabs are the store's documents, whoever opened them, and a document that stays keeps its tab.
    private static void K2P3TheWindowShowsTheSessionsOwnDocuments()
    {
        var host = new K2P3Host();
        Equal(host.Tabs, "Session", "a new session's documents");
        Equal(host.Run("file.document.new", "script"), null); Equal(host.Tabs, "Session, Untitled script 1*", "a new script");
        Equal((host.Set.Active.Id, host.Said[^1]), ("untitled-1", "opened Untitled script 1"), "the new script is not the one shown");
        host.Run("file.document.new", "log"); Equal((host.Doc("untitled-2").Text, host.Doc("untitled-2").Kind), ("a good log", DocumentKind.Log), "the log is not the store's");
        Document script = host.Doc("untitled-1"); host.Set.Pin("untitled-1"); host.Show("untitled-1");
        host.Elsewhere(K2P3NewScript);
        Equal(host.Tabs, "Session, Untitled script 1*, Untitled log 2*, Untitled script 3*", "a document that another part of the window made has no tab");
        Check(ReferenceEquals(host.Doc("untitled-1"), script) && script.Pinned && host.Set.Active == script, "a document that stayed lost its tab");
        int Reads() => host.Calls.Count(call => call.StartsWith("document ", StringComparison.Ordinal)); int reads = Reads();
        host.Elsewhere(("file.document.close", """{"document":"untitled-3","discard":true}"""));
        Equal((host.Tabs, Reads()), ("Session, Untitled script 1*, Untitled log 2*", reads), "a closed document keeps its tab, or text that did not change is read again");
        int calls = host.Calls.Count; host.Services.Settle(); host.Services.Settle(); Equal(host.Calls.Count, calls, "a step asks the host with nothing new");
        host.Refuses = "the lane is full"; host.Run("file.document.new", "script");
        Check(host.Tabs.EndsWith("Untitled log 2*", StringComparison.Ordinal) && host.Said[^1].EndsWith("the lane is full", StringComparison.Ordinal), "a refusal: " + host.Said[^1]);
    }

    // Item 1: a full path opens its folder and is named by it; a log is compiled once when it opens.
    private static void K2P3AFileIsNamedByItsFolder()
    {
        var host = new K2P3Host(); string path = host.File("mid.c600log", "a good log");
        Equal(host.Run("file.document.open", '"' + path + '"'), null);
        Equal((host.Folders["solves"], host.Sent[0]), (K2P3Folder, """file.document.open {"file":"solves/mid.c600log"}"""), "the folder and the call");
        Equal((host.Set.Active.Id, host.Set.Active.Name, host.Set.Active.Dirty), ("solves/mid.c600log", "mid.c600log", false), "the document shown");
        Equal(host.Sent[1], """file.document.compile {"document":"solves/mid.c600log"}""", "the log's compile");
        Check(host.Set.Active is { ReadOnly: true, Reason: "not compiled yet" }, "a log is verified before its check");
        host.Finish(1);
        Check(host.Set.Active is { Verified: true, Binding: "saved", Lamp: CompileLamp.Clean, Reason: null, Facts: null }, "the checked log is not bound to its state");
        Equal(host.Set.Active.Signature(null, false).Tip, "compiled clean", "the tab says more than the host found");
        int sent = host.Sent.Count; host.Show("session"); host.Run("file.document.open", "solves/mid.c600log");
        Equal((host.Docs.Count, host.Sent.Count, host.Set.Active.Name), (1, sent + 1, "mid.c600log"), "an open document is opened or compiled twice");
        host.Show("session"); host.Run("file.document.open", "mid.c600log"); Equal((host.Sent.Count, host.Set.Active.Name), (sent + 1, "mid.c600log"), "a name on the row of tabs");
        host.File("bad.c600log", "a broken log"); host.Run("file.document.open", "solves/bad.c600log"); host.Finish(2);
        Equal((host.Set.Active.Reason, host.Set.Problems().Single().Text), ("the final hash does not match", "the final hash does not match"), "the host's reason");
        Check(host.Services.Searches("mid") && !host.Services.Searches("mid.c600log") && !host.Services.Searches("solves/m"), "the searchable list");
    }

    // The arguments are those of the command table (the host checks each send), and an echoed call can be typed again.
    private static void K2P3EachRowSendsWhatTheTableTakes()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script");
        Equal(host.Run("file.document.save", null), "never saved · use Save as"); Equal(host.Run("file.document.save_as", " "), null); Equal(host.Said[^1], "refused: give a path");
        Equal(host.Run("file.document.save_as", K2P3Path("a.6cs")), null); Equal(host.Sent[^1], """file.document.save_as {"document":"untitled-1","destination":"solves/a.6cs"}""");
        Equal((host.Said[^1], host.Tabs), ("saved a.6cs", "Session, a.6cs"));
        host.Show("session"); host.Run("file.document.save", "untitled-1"); Equal(host.Sent[^1], """file.document.save {"document":"untitled-1"}""", "a document that the argument names");
        host.Run("file.document.save", null); Equal((host.Sent[^1], host.Said[^1]), ("""file.document.save {"document":"session"}""", "saved Session"), "the session's own log");
        // The words on solves and macros stay out of a log, and its line says how many, once.
        host.Change("receipt file.document.save", receipt => receipt["document"]!["left_out"] = 3); int lines = host.Said.Count;
        host.Run("file.document.save", null); Equal((host.Said[^1], host.Said.Count), ("saved Session, without your words on solves and macros (3)", lines + 1), "a save says nothing of the texts it leaves out");
        host.Run("file.document.close", "untitled-1:true"); Equal(host.Sent[^1], """file.document.close {"document":"untitled-1","discard":true}""");
        Equal(host.Run("file.document.close", null), "the session stays open"); Equal(host.Run("file.document.new", null), "choose log or script"); Equal(host.Run("file.document.disk", "keep"), DiskChoice.LiveNotChanged);
        ulong jobs = 0;
        foreach (var (typed, format) in new[] { ("b.c600log", "c600log"), ("b.c600.json", "c600"), ("b.c600.json.gz", "c600"), ("b.log", "mpult"), ("b", "c600log") })
        {
            Equal(host.Run("file.log.export", K2P3Path(typed)), null);
            Equal(host.Sent[^1], $$"""file.log.export {"history":"session","format":"{{format}}","destination":"solves/{{typed}}","notebooks":false}"""); host.Finish(++jobs); Equal(host.Said[^1], "saved " + typed, "an export's end");
        }
        host.Run("file.log.export", "session:mpult:solves/c.txt"); Equal(host.Sent[^1], """file.log.export {"history":"session","format":"mpult","destination":"solves/c.txt","notebooks":false}""", "an echoed export"); host.Finish(++jobs);
        Equal(host.Run("file.log.export", null), null); Equal((host.Said[^1], host.Run("file.log.check", null)), ("refused: give a path", "give a path"));
        host.File("m.c600log", "a good log"); host.Run("file.log.check", "solves/m.c600log"); Equal(host.Sent[^1], """file.log.check {"file":"solves/m.c600log"}"""); host.Finish(++jobs);
    }

    // Item 2: a service that is absent gives its own reason and no code; the others work. Without a session none does.
    private static void K2P3AnAbsentServiceGivesTheHostsReason()
    {
        var host = new K2P3Host(); host.Absent["documents"] = "the folder of the documents does not open"; host.Absent["recording"] = "the recorder does not open"; host.Absent["views"] = "the views do not open";
        host.Switch("s2"); int sent = host.Sent.Count;
        foreach (string row in new[] { "file.document.new", "file.document.open", "file.document.save", "file.document.compile", "file.document.close", "file.log.export", "file.log.check" })
            Equal(host.Run(row, "script"), "the folder of the documents does not open", row);
        foreach (string row in new[] { "recording.start", "recording.stop", "recording.play", "recording.convert" }) Equal(host.Run(row, "a"), "the recorder does not open", row);
        foreach (string row in new[] { "view.open", "view.close" }) Equal(host.Run(row, "a"), "the views do not open", row);
        Equal(host.Sent.Count, sent, "a row of an absent service was sent"); Check(!host.Set.Documents[0].Records, "an absent recorder runs");
        host.Absent.Remove("recording"); host.Services.ViewsChanged(); Equal(host.Run("recording.start", "a"), null, "the other services wait for the absent one");
        host.Feed.End(); Equal((host.Services.Reason("file.document.new", "script"), host.Tabs), (SessionRows.NoSession, "Session"));
        Equal(new K2P3Host(false).Services.Reason("recording.start", "a"), SessionRows.NoSession, "before any session");
    }

    // Item 3: the row returns while its job runs, and the answer is asked for only when the job's result is there.
    private static void K2P3AJobIsAwaitedAndNotWaitedFor()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); host.Put("untitled-1", "good");
        Equal(host.Run("file.document.compile", null), null); Equal(host.Feed.Jobs.Live.Count, 1, "the job does not run on");
        host.Services.Settle(); Equal((host.Count("result 1"), host.Set.Active.Lamp), (0, CompileLamp.NotCompiled), "a job that runs has an answer");
        host.Finish(1); Equal((host.Set.Active.Lamp, host.Said[^1]), (CompileLamp.Clean, "compiled clean"), "the answer");
        host.Services.Settle(); Equal(host.Count("result 1"), 1, "an answer is taken twice");
        host.Put("untitled-1", "poor"); host.Run("file.document.compile", null); host.Finish(2);
        Equal(host.Set.Active.Lamp, CompileLamp.Problems, "a script that did not pass and names no problem reads as clean");
    }

    // Item 3: a short job has ended when its call returns, and only its receipt names it, whose source is the job's (P3-09).
    private static void K2P3AJobThatEndsAtOnceIsTaken()
    {
        var host = new K2P3Host { Quick = true }; host.Run("file.document.new", "log");
        host.Run("file.document.compile", null); Equal((host.Set.Active.Lamp, host.Said[^1]), (CompileLamp.Clean, "compiled clean"), "the answer of a compile that ended at once is lost");
        host.Run("file.log.check", host.File("m.c600log", "a good log")); Check(host.Said[^1].Contains("m.c600log", StringComparison.Ordinal), "the answer of a check that ended at once is lost: " + host.Said[^1]);
        host.Run("file.log.export", "solves/x.c600log"); Equal(host.Said[^1], "saved x.c600log", "the answer of an export that ended at once is lost");
        Equal(host.Calls.Count(call => call.StartsWith("result", StringComparison.Ordinal)), 3, "an answer is taken twice");
        host.Change("result 4", one => one["value"]!["left_out"] = 1); host.Run("file.log.export", "solves/y.c600log");
        Equal(host.Said[^1], "saved y.c600log, without your words on solves and macros (1)", "an export says nothing of the texts it leaves out");
    }

    // Item 3: a job that is stopped by the session's own stop leaves nothing, and the next one is taken.
    private static void K2P3ACancelledJobLeavesNoAnswer()
    {
        // The host still has the answer of an earlier session's job of the same number and row.
        var host = new K2P3Host(); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Finish(1);
        host.Switch("s2"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null);
        Equal(host.Gate.Run(SessionRows.Stop, null, K2P3Press, (row, argument) => host.Feed.Why(row, argument)), null, "the stop"); host.Services.Settle();
        Equal((host.Feed.Jobs.Live.Count, host.Set.Active.Lamp), (0, CompileLamp.NotCompiled), "a stopped compile left an answer");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the compile after a stop");
    }

    // Item 3, P3-34: an answer is of the text it was asked for, by its number and its bytes, and of an open document.
    private static void K2P3AnAnswerForOtherBytesIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "script"); ulong job = 0;
        foreach (var texts in new[] { new[] { "good and more" }, new[] { "poor", "good" } })
        {
            foreach (bool read in new[] { true, false })
            {
                host.Put("untitled-1", "good"); host.Run("file.document.compile", null); if (read) host.Runs(job + 1);
                foreach (string text in texts) host.Put("untitled-1", text); int said = host.Said.Count; host.Finish(++job);
                Equal((host.Set.Active.Lamp, host.Set.Active.Compile, host.Said.Count), (CompileLamp.NotCompiled, null, said), $"an answer for another text than {texts[^1]} was taken, {read}");
            }
        }
        host.Run("file.document.compile", null); host.Runs(++job); host.Run("file.document.close", "discard"); host.Finish(job); Equal(host.Tabs, "Session", "an answer for a closed document");
    }

    // Item 3: the next session gives the same names and job numbers again, with the same bytes.
    private static void K2P3AnAnswerOfAnEarlierSessionIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); int calls = host.Count("result 1");
        host.Switch("s2"); Equal(host.Tabs, "Session", "the earlier session's documents stay");
        host.Run("file.document.new", "log"); Equal(host.Set.Active.Id, "untitled-1", "the same name");
        host.Run("file.log.export", K2P3Path("x.c600log")); host.Finish(1);
        Equal((host.Set.Active.Lamp, host.Said[^1], host.Count("result 1")), (CompileLamp.NotCompiled, "saved x.c600log", calls + 1), "the export's job was taken for the earlier session's compile");
        // The host still lists the export of s2 and, once it is compiled, the log of s3, when s4 asks for the same again.
        host.Switch("s3"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Finish(1); Equal(host.Set.Active.Lamp, CompileLamp.Clean);
        host.Switch("s4"); host.Run("file.document.new", "log"); host.Run("file.document.compile", null); host.Services.Settle();
        Equal(host.Set.Active.Lamp, CompileLamp.NotCompiled, "an earlier session's answer was taken for a job that still runs");
        host.Finish(1); Equal(host.Set.Active.Lamp, CompileLamp.Clean, "the session's own answer is lost");
    }

    // Item 3: a file's name stands for the folder it was granted with. When the name stands for another folder, an answer
    // that was asked for under it is dropped. The host keeps its names for a whole session, so the test takes them away.
    private static void K2P3AnAnswerOfAnotherFolderIsDropped()
    {
        var host = new K2P3Host(); host.Run("file.log.check", host.File("m.c600log", "a good log")); host.Runs(1); int said = host.Said.Count;
        host.Folders.Clear(); host.Run("file.document.open", host.File("n.6cs", "one", K2P3Other)); Equal(host.Folders["solves"], K2P3Other, "the name's folder now");
        host.Finish(1); Check(!host.Said.Skip(said).Any(line => line.Contains("m.c600log", StringComparison.Ordinal)), "an answer of the earlier folder was said: " + host.Said[^1]);
    }

    // Item 4: what a close asks about, from the store's own word.
    private static void K2P3UnsavedTextIsKnown()
    {
        var (host, box) = K2P3Script(); string path = K2P3Path("a.6cs"); Equal(host.Unsaved, "", "a file just opened");
        box.Type("two"); Equal((host.Unsaved, host.Docs["solves/a.6cs"].Text, host.Disk[path], host.Doc("solves/a.6cs").SavedDigest), ("a.6cs", "two", "one", K2P3Hash("one")), "changed text");
        Equal(host.Run("file.document.close", null), "unsaved changes · save or discard before closing");
        host.Run("file.document.new", "script"); Equal(host.Unsaved, "a.6cs, Untitled script 1", "a document that is in no file");
        Equal((host.Services.Done("file.document.save", "gone", K2P3Press), host.Services.Done("file.document.save", "solves/a.6cs", K2P3Press)), ("no open document `gone`", null)); Equal((host.Unsaved, host.Disk[path]), ("Untitled script 1", "two"), "after the save");
        host.Run("file.document.close", "discard"); Equal(host.Unsaved, "");
    }

    // The folders the solver opened belong to a session: each opening gets them again. A module's version comes with its program,
    // which the solver activates anew.
    private static void K2P3ANewSessionGetsItsFoldersAgain()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("b.6cs", "two", K2P3Other));
        host.Switch("s2");
        Equal((host.Folders["solves"], host.Folders["solves-2"]), (K2P3Folder, K2P3Other), "the folders' names");
        Equal(host.Tabs, "Session", "a document came with its folder"); Equal(host.Run("file.document.open", "solves-2/b.6cs"), null); Equal(host.Set.Active.Text, "two");
    }

    // Item 1: the lamp and the session's tab follow the recorder, whoever started it; a new session's is off.
    private static void K2P3TheRecorderIsTheSessions()
    {
        var host = new K2P3Host(); DocumentSignature Tab() => host.Set.Documents[0].Signature(null, false);
        Equal((Tab().Recording, Tab().Tip), (false, "Recording is off"), "a recorder that was not started"); Equal(host.Run("recording.start", null), "give the recording a name"); Equal(host.Run("recording.stop", null), "Recording is off");
        host.Services.Run("recording.start", "a", null); Check(!Tab().Recording && host.Said[^1].Contains(SessionGate.SolverOnly, StringComparison.Ordinal), "a recording started without the solver");
        host.Run("recording.start", "corner"); Equal((Tab().Recording, Tab().Tip, host.Services.Recording), (true, "recording", "corner")); Check(host.Services.TakeChange(), "the lamp is not told");
        host.Run("recording.stop", null); Equal(host.Sent[^1], """recording.stop {"recording":"corner"}"""); Check(!Tab().Recording, "a stopped recorder runs");
        host.Elsewhere(("recording.start", """{"name":"b"}""")); Check(Tab().Recording, "a recording that another part of the window started has no lamp"); host.Switch("s2"); Check(!Tab().Recording, "a new session records");
        host.Refuses = "a recording runs"; host.Run("recording.start", "c"); Check(!Tab().Recording, "a refused start records");
        var sample = new DocumentSet(new MemoryDocumentStore(), new SampleDocumentCompiler("m", Array.Empty<SolvingState>())); Check(sample.Documents[0].Signature(null, false).Recording, "the sample's session no longer records");
    }

    // The renderer has no surface for a further view, so none is opened; one that a program opened can be closed.
    private static void K2P3AFurtherViewCanBeClosed()
    {
        var host = new K2P3Host(); Equal(host.Run("view.open", "chart:state"), "it opens an entry of History, such as history:12"); Equal(host.Run("view.close", "main.global"), "no such view is open");
        host.Further.Add("chart"); host.Services.ViewsChanged(); host.Services.Settle(); Equal(host.Run("view.close", "chart"), null); Equal(host.Sent.Single(), """view.close {"view":"chart"}""");
        Equal(host.Run("view.close", "chart"), "no such view is open", "a view that is closed");
    }

    // Items 1 and 4, P3-25: the field is open for typing only with a session and one of its scripts, and each change is the session's
    // in the same event. Until then it is empty and takes nothing.
    private static void K2P3TheFieldIsAScriptOfTheSession()
    {
        var closed = new K2P3Box(new K2P3Host(false)); Equal((closed.Text, closed.View), ("", new ScriptView("", SessionRows.NoSession, true, false)), "the field without a session");
        var host = new K2P3Host(); var box = new K2P3Box(host); Equal((box.Text, box.View!.Unavailable), ("", ScriptField.NoScript), "the field without a script");
        host.Run("file.document.new", "script"); Equal((box.Text, box.Editable), ("", true), "a new script"); box.Type("typed"); Equal((host.Texts, host.Unsaved), ("typed", "Untitled script 1"), "the first change"); box.Type("typed more"); Equal((host.Docs.Count, host.Texts), (1, "typed more"), "the second");
        host.Opened("a.6cs", "one\r\ntwo\r\n"); Equal(box.Text, "one\ntwo\n", "the script the window shows"); int calls = host.Calls.Count; host.Services.Settle(); host.Services.Settle(); Equal(host.Calls.Count, calls, "a step asks the host with nothing new");
        box.Type("one\nthree\n"); Equal((host.Docs["solves/a.6cs"].Text, box.Text), ("one\r\nthree\r\n", "one\nthree\n"), "the file's line ends");
        host.Put("solves/a.6cs", "another's"); Equal(box.Text, "another's", "a change from elsewhere"); host.Show("session"); Equal((box.Text, box.Editable), ("another's", true), "the session has no text for the field");
        // Another solve has none of it, and after the session nobody has.
        host = new K2P3Host(); box = new K2P3Box(host); host.Run("file.document.new", "script"); box.Type("mine"); host.Switch("s2"); Equal((box.Text, box.Editable), ("", false), "the earlier solve's text stays");
        host.Switch("s1"); host.Show("untitled-1"); Equal((box.Text, box.Editable), ("mine", true), "the first solve's script again"); host.Feed.End(); host.Services.Settle(); Equal((box.Text, box.View!.Unavailable), ("", SessionRows.NoSession), "after the session");
        // P3-31: the next opening shows a script of the same name, number and text at once. It is another one, and nothing that was found
        // in the first is of it.
        host = new K2P3Host(starts: _ => new[] { ("x", "solves/x.6cs") }, files: disk => disk[K2P3Path("x.6cs")] = "mine"); box = new K2P3Box(host);
        foreach (string solve in new[] { "s2", "s2" }) { int others = box.Others; host.Switch(solve); Equal((box.Text, box.Editable, box.Others), ("mine", true, others + 1), "the script of the next opening is the earlier one"); }
    }

    // BND.18 to BND.21: the window says in plain words whose a script is and what the solver can do.
    private static void K2P3TheFieldSaysWhoseItsScriptIs()
    {
        Equal((ScriptField.Whose("own"), ScriptField.Whose("forked_built_in")), (null, null), "a script whose runs prepare previews");
        // Every other class, one that this window does not know included, says that no preview comes and what the solver can do.
        foreach (string? author in new[] { "imported", "unknown", "built_in", "", null })
        {
            string words = ScriptField.Whose(author) ?? throw new Exception("no word of the class " + author);
            Check(words.Contains("copy its text into a new script", StringComparison.Ordinal), author + " does not name the way out");
            Check(words.Contains(author == "imported" ? "another program changed it" : "Nobody can say", StringComparison.Ordinal), author + " does not say why");
        }
        Check(ScriptField.Whose("imported")!.Contains("prepare no preview", StringComparison.Ordinal), "an import does not say what its runs do");
    }

    // P3-04: the engine tells of a change at the end of the step. A row that comes before that acts on the text that the field shows.
    private static void K2P3ARowTakesTheFieldsTextAlong()
    {
        var (host, box) = K2P3Script(); string path = K2P3Path("a.6cs");
        box.Type("good two", false); host.Run("file.document.save", null); Equal((host.Disk[path], host.Said[^1]), ("good two", "saved a.6cs"), "the save is of the text before the change");
        box.Type("good three", false); host.Run("file.document.compile", null); host.Finish(1); Equal((host.Docs["solves/a.6cs"].Text, host.Set.Active.Lamp), ("good three", CompileLamp.Clean), "the compile is of the text before the change");
        box.Type("good four", false); Equal(host.Run("file.document.close", null), "unsaved changes · save or discard before closing", "the change went with the document");
        host.Opened("b.6cs", "b"); Equal((host.Docs["solves/a.6cs"].Text, box.Text), ("good four", "b"), "the change is not in its script when another is shown");
        box.Type("b2", false); host.Show("solves/a.6cs"); Equal((host.Docs["solves/b.6cs"].Text, box.Text), ("b2", "good four"), "a switch of the tab");
        box.Type("good five", false); host.Quick = true; host.Run("file.log.export", "solves/x.c600log"); Check(host.Disk[K2P3Path("x.c600log")].Contains("solves/a.6cs* good five", StringComparison.Ordinal), "an export without the text");
        box.Type("good six", false); host.Run("file.document.close", "discard"); Equal(host.Texts, "b2", "a discarded change comes back");
    }

    // P3-01, P3-22: a change is of one document of one opening at the text that the field showed. Where the session has something else
    // by now, whatever brought it, the change stays in the field alone until the solver chose, and nothing of the session's is touched.
    private static void K2P3AChangeIsOfTheTextThatWasShown()
    {
        const string a = "solves/a.6cs";
        foreach (var (what, make) in new (string, Action<K2P3Host>)[]
        {
            ("another text", one => one.Writes(a, "another's")), ("the same text, written again", one => { one.Writes(a, "another's"); one.Writes(a, "one"); }), ("closed", one => one.Beside(K2P3CloseA)),
            ("closed and opened again", one => one.Beside(K2P3CloseA, K2P3OpenA)), ("a key that opens another solve", one => one.Key("s2")), ("a key that opens the same one", one => one.Key("s1")),
            ("a key that opens the same one and its script", one => one.Posted.Enqueue(("s1", () => { one.Opens("s1"); one.Folders["solves"] = K2P3Folder; one.Beside(K2P3OpenA); }))), ("a key that writes", one => one.Posted.Enqueue(("text", () => one.Writes(a, "another's")))),
        })
        {
            var (host, box) = K2P3Script(); make(host); box.Type("typed"); string texts = host.Texts, why = $"the session does not have what was typed in a.6cs: {SessionGate.Changed}";
            for (int step = 0; step < 3; step++) { host.Read(); host.Services.Settle(); }
            Equal((host.Texts, texts.Contains("typed", StringComparison.Ordinal), box.Text, box.View), (texts, false, "typed", new ScriptView("typed", why + " · copy it or take the session's text", false, true)), what);
            int sent = host.Sent.Count; Equal((host.Run("file.document.new", "script"), host.Sent.Count), (box.View!.Unavailable, sent), "a row over the text, " + what);
            string? copy = null; host.Services.Field.Copy(text => copy = text); Equal((copy, box.Text, box.View.Unavailable, host.Services.Field.Held()), ("typed", "typed", why + " · copied · take the session's text", null), "a copy, " + what);
            host.Services.Take(); Check(!box.View.Refused && (box.Text == "" || texts.Split('|').Contains(box.Text)), $"the session's text, {what}: {box.Text}"); Equal(host.Texts, texts, "after it, " + what);
        }
        // Taken without a copy, and the next change is of what the field then shows.
        var (last, field) = K2P3Script(); last.Writes(a, "another's"); field.Type("typed"); last.Services.Take(); Equal((field.Text, field.Editable), ("another's", true), "the session's text"); field.Type("typed on it"); Equal(last.Texts, "typed on it");
    }

    // P3-14: the session has a text once it says so, for this document and these bytes. An answer that is none leaves the text in the
    // field, until the session's own list shows that it has it.
    private static void K2P3AnEditNeedsItsOwnAnswer()
    {
        const string a = "solves/a.6cs", text = "\u00e9\n\u4e2d\ud83d\ude00\n", bytes = "\u00e9\r\n\u4e2d\ud83d\ude00\r\n";
        foreach (var (what, make) in new (string, Action<K2P3Host>)[] { ("none", one => one.Crash = 1), ("another digest", one => one.Change("edit " + a, told => told["sha256"] = K2P3Hash("x"))), ("no digest", one => one.Change("edit " + a, told => told["sha256"] = null)),
            ("another document", one => one.Change("edit " + a, told => told["document"] = "solves/b.6cs")), ("another number", one => one.Change("edit " + a, told => told["number"] = 9)), ("another opening", one => one.Change("edit " + a, told => told["opening"] = "o9")) })
        {
            var (host, box) = K2P3Script("one\r\n"); make(host); box.Type(text); Check(box.View!.Refused && box.View.Unavailable!.Contains(SessionFeed.OutcomeUnknown, StringComparison.Ordinal), "an answer with " + what);
            host.Services.Settle(); Equal((box.View.Refused, box.Editable, box.Text, host.Docs[a].Hash, host.Count("edit " + a), host.Unsaved), (false, true, text, K2P3Hash(bytes), 1, "a.6cs"), "the session's list after it, " + what);
        }
        // Keys on their way are answered once, and the same edit goes again; while more of them come, the session is busy.
        var (last, field) = K2P3Script(); last.Posted.Enqueue(("nothing", () => { })); field.Type("typed"); Equal((last.Texts, last.Count("edit " + a)), ("typed", 2), "an edit over a key");
        last.Posted.Enqueue(("nothing", () => { })); last.After("prepare", () => last.Posted.Enqueue(("nothing", () => { }))); field.Type("typed on"); Equal((last.Texts, field.Editable, last.Services.Field.Held()), ("typed", true, SessionServices.BusyWords), "a busy session");
        last.Prepare(); last.Services.Settle(); Equal((last.Texts, field.Text, last.Services.Field.Held()), ("typed on", "typed on", null), "after it");
    }

    // P3-28: while the session does not have what was typed, nothing runs that would leave it behind or go without it: the rows of the
    // documents, another tab, the ways back in the history and a macro.
    private static void K2P3ARefusedTextStopsWhatWouldLeaveIt()
    {
        var host = new K2P3Host(moved: true); var box = new K2P3Box(host); host.Opened("a.6cs", "one"); host.File("b.6cs", "b"); host.NoEdit = "the store is busy"; box.Type("typed"); int sent = host.Sent.Count; string why = box.View!.Unavailable!;
        Equal(why, "the session does not have what was typed in a.6cs: the store is busy · copy it or take the session's text");
        foreach (var (row, argument) in new (string, string?)[] { ("file.document.new", "script"), ("file.document.open", "solves/b.6cs"), ("file.document.save", null), ("file.document.save", "session"), ("file.document.save_as", "solves/c.6cs"), ("file.document.compile", null), ("file.document.close", "discard"), ("file.log.export", "solves/x.c600log") })
            Equal(host.Run(row, argument), why, row);
        Equal((host.Services.Select("session"), host.Set.Active.Id), (why, "solves/a.6cs"), "another tab");
        foreach (string row in new[] { SessionRows.Undo, SessionRows.Redo }) Equal(host.Gate.Run(row, null, K2P3Press, (command, argument) => host.Feed.Why(command, argument)), why, row);
        foreach (string row in new[] { "session.rollback", "tool.mine.shown" }) Equal(host.Gate.Send(row, "{}", K2P3Press), new SentCall(SentState.NotSent, Why: why), row);
        Equal((host.Sent.Count, host.Disk.Raw.Count, box.Text), (sent, 2, "typed"), "something ran"); Check(!SessionGate.Takes("view.close") && !SessionGate.Takes("twist.apply"), "a row that reads no text waits for one");
        host.Services.Field.Copy(_ => { }); Equal((host.Services.Select("session"), box.Text), (null, "typed"), "after a copy"); host.Run("file.document.open", "solves/b.6cs"); Equal(box.Text, "b", "the next script"); Equal(host.Services.Select("gone"), "no open document `gone`");
    }

    // P3-16: the script that is shown decides what the field has, also when its bytes are no text or the documents do not come.
    private static void K2P3UnreadableIsNotThePreviousScript()
    {
        var (host, box) = K2P3Script(); host.Disk.Raw[K2P3Path("b.6cs")] = new byte[] { 0x6F, 0xFF, 0xFE }; host.Run("file.document.open", "solves/b.6cs");
        Equal((host.Set.Active.Id, box.View), ("solves/b.6cs", new ScriptView("", ServiceAnswers.NoText, true, false)), "a script that does not read");
        host.Show("session"); Equal((box.Text, box.Editable), ("", false), "the field beside the session"); host.Put("solves/b.6cs", "two"); Equal((box.Text, box.Editable), ("two", true), "a text that reads now");
        host.Run("file.document.open", host.File("c.6cs", "")); Equal((box.Text, box.Editable), ("", true), "an empty script"); box.Type("c"); Equal(host.Docs["solves/c.6cs"].Text, "c");
        host.Fail("documents"); host.Elsewhere(K2P3NewScript); Equal((box.Text, box.View!.Unavailable, host.Services.Unread), ("c", "the store is busy", "the store is busy"), "while the documents are not read"); host.Services.Settle(); host.Services.Settle(); Equal((box.Text, box.Editable), ("c", true), "after they are");
    }

    // P3-21, P3-23, P3-28: a row acts on what the solver saw, or not at all. A key on its way may open another solve, or the same one
    // again, and another part of the window may write, close or open the document. Nothing is sent later.
    private static void K2P3ARowIsForWhatTheSolverSaw()
    {
        var documents = new (string, string?)[] { ("file.document.save", null), ("file.document.save_as", "solves/c.6cs"), ("file.document.compile", null), ("file.document.close", "discard") };
        var others = new (string, string?)[] { ("file.document.new", "script"), ("file.document.open", "solves/b.6cs"), ("file.log.export", "solves/x.c600log"), ("file.log.check", "solves/b.c600log"), ("recording.start", "a"), ("recording.play", "corner"), ("recording.convert", new RecordingCall("corner", "draft").Argument), ("view.close", "chart") };
        foreach (var (what, make, rows) in new (string, Action<K2P3Host>, (string, string?)[])[]
        {
            ("another solve", one => one.Key("s2"), documents.Concat(others).ToArray()), ("the same solve again", one => one.Key("s1"), documents.Concat(others).ToArray()), ("another text", one => one.Writes("solves/a.6cs", "another's"), documents),
            ("the same text, written again", one => { one.Writes("solves/a.6cs", "x"); one.Writes("solves/a.6cs", "typed"); }, documents), ("a close and an opening", one => one.Beside(("file.document.close", """{"document":"solves/a.6cs","discard":true}"""), K2P3OpenA), documents),
        })
        {
            foreach (var (row, argument) in rows)
            {
                var (host, box) = K2P3Script(); host.File("b.6cs", "b"); host.Recordings["corner"] = 5; host.Further.Add("chart"); host.Services.ViewsChanged(); host.Services.Settle(); box.Type("typed"); int sent = host.Sent.Count;
                make(host); Equal(host.Run(row, argument), null, row); string texts = host.Texts; Equal((host.Sent.Count, host.Said[^1], host.Disk[K2P3Path("a.6cs")], host.Feed.Jobs.Live.Count), (sent, K2P3Moved, "one", 0), $"{row}, {what}");
                host.Services.Settle(); host.Services.Settle(); Equal((host.Sent.Count, host.Texts), (sent, texts), $"{row}, {what}, was done later");
            }
        }
        // The same for the history, a macro and the exit. A job that began before the key is the earlier session's.
        foreach (string to in new[] { "s2", "s1" })
        {
            foreach (string row in new[] { SessionRows.Undo, SessionRows.Redo }) { var one = new K2P3Host(moved: true); one.Key(to); Check(one.Gate.Run(row, null, K2P3Press, (command, argument) => one.Feed.Why(command, argument)) == SessionGate.Changed && one.Sent.Count == 0, row + " reached " + to); }
            var host = new K2P3Host(); host.Key(to); Equal((host.Gate.Send("tool.mine.shown", "{}", K2P3Press) with { Answer = null }, host.Sent.Count), (new SentCall(SentState.NotSent, Why: SessionGate.Changed), 0), "a macro in " + to);
            host = new K2P3Host(); host.Opened("a.6cs", "good"); host.After("invoke file.document.compile", () => host.Key(to)); host.Run("file.document.compile", null); host.Run("file.document.new", "log"); host.Run("file.log.export", "solves/x.c600log"); host.Services.Settle(); Equal(host.Count("result 1"), 0, "a job of the earlier session is awaited");
        }
    }

    // P3-02: the host says which file a path means. One file is one document, however its path is spelled, and the document
    // shown is the host's.
    private static void K2P3OneFileIsOneDocument()
    {
        var host = new K2P3Host(); string old = host.Opened("a.6cs", "one"); host.Run("file.document.save_as", "solves/b.6cs"); Equal(host.Set.Active.Path, "solves/b.6cs"); string path = K2P3Path("b.6cs");
        foreach (string typed in new[] { path, '"' + path + '"', " solves/b.6cs " })
        {
            host.Show("session"); host.Run("file.document.open", typed);
            Equal((host.Docs.Count, host.Set.Active.Path, host.Said[^1]), (1, "solves/b.6cs", "opened b.6cs"), "the open document of " + typed);
        }
        // The document's id is its first file's name, and that file is another one now.
        host.Run("file.document.open", "solves/a.6cs"); Equal((host.Docs.Count, host.Set.Active.Path, host.Set.Active.Text), (2, "solves/a.6cs", "one"), "the file of the first name");
        host.Run("file.document.open", old.ToUpperInvariant().Replace("SOLVES", "solves", StringComparison.Ordinal)); Check(host.Said[^1].Contains("is not a log or a script", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        host.Run("file.document.open", "solves\\b.6cs"); Check(host.Said[^1].EndsWith("`solves\\b.6cs` is not a file of an open folder", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        // A save over the file of another document is the host's to refuse, by either spelling.
        host.Run("file.document.new", "script"); host.Put(host.Set.Active.Id, "other");
        foreach (string typed in new[] { path, "solves/b.6cs" })
        {
            Equal(host.Run("file.document.save_as", typed), null, "the shell compares paths"); Check(host.Said[^1].EndsWith("`solves/b.6cs` is the file of another open document", StringComparison.Ordinal), "the host's refusal: " + host.Said[^1]);
        }
        Equal((host.Disk[path], host.Set.Active.Path), ("one", null), "a refused save wrote");
        // The session's own log is a document of its file too.
        host.Show("session"); host.Run("file.document.save_as", "solves/s.c600log"); host.Run("file.document.new", "log"); host.Run("file.document.open", K2P3Path("s.c600log"));
        Equal(host.Set.Active.Id, "session", "the session's own log is opened beside it");
        // The folder above gives the file a second name, and the session's log too. The host's answer names the document that has it.
        int open = host.Docs.Count; host.Run("file.document.open", host.File("n.6cs", "two", Path.GetDirectoryName(K2P3Folder))); host.Run("file.document.open", "k2p3/solves/b.6cs");
        Equal((host.Docs.Count, host.Set.Active.Path, host.Said[^1]), (open + 1, "solves/b.6cs", "opened b.6cs"), "one file has two documents");
        host.Run("file.document.open", "k2p3/solves/s.c600log"); Equal((host.Docs.Count, host.Set.Active.Id, host.Said[^1]), (open + 1, "session", "opened Session"), "the session's own log by its second name");
    }

    // P3-03: a document that the argument names and that is not open is refused by its name; only no name is the one shown.
    private static void K2P3AnUnknownDocumentIsRefusedByName()
    {
        var host = new K2P3Host(); string path = host.Opened("a.6cs", "one"); host.Put("solves/a.6cs", "two"); int sent = host.Sent.Count; string tabs = host.Tabs;
        foreach (var (row, typed) in new[] { ("save", "gone.6cs"), ("save", "solves/gone.6cs"), ("compile", "untitled-9"), ("close", "untitled-9"), ("close", "untitled-9:true"), ("close", "untitled-9:discard"), ("save_as", "untitled-9:solves/x.6cs") })
            Equal((host.Run("file.document." + row, typed), host.Sent.Count, host.Tabs, host.Disk[path]), ($"no open document `{typed.Split(':')[0]}`", sent, tabs, "one"), row + " " + typed);
        host.Show("session"); Equal(host.Run("file.document.close", "solves/a.6cs"), "unsaved changes · save or discard before closing", "a document that the argument names");
        Equal(host.Run("file.document.save", "solves/a.6cs"), null); Equal(host.Disk[path], "two"); host.Run("file.document.save_as", "solves/a.6cs:solves/c.6cs"); Equal(host.Sent[^1], """file.document.save_as {"document":"solves/a.6cs","destination":"solves/c.6cs"}""");
        host.Show("solves/a.6cs"); host.Put("solves/a.6cs", "three"); host.Run("file.document.close", "discard"); Equal(host.Tabs, "Session", "the document shown");
    }

    // P3-05: a folder's name stays tied to the folder it was given for.
    private static void K2P3AFoldersNameStaysWithItsFolder()
    {
        var host = new K2P3Host(); string path = host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("a.6cs", "the other's", K2P3Other)); Equal(host.Folders["solves-2"], K2P3Other);
        host.Gone.Add(K2P3Folder); host.Switch("s2"); Equal(host.Folders["solves"], K2P3Other, "the host gives the name to the other folder");
        host.Run("file.document.open", "solves/a.6cs"); Equal((host.Docs.Count, host.Said[^1]), (0, "refused: the folder of `solves/a.6cs` is not open"), "the name leads into the other folder");
        host.Run("file.document.new", "script"); host.Run("file.document.save_as", "solves/a.6cs"); Equal(host.Disk[Path.Combine(K2P3Other, "a.6cs")], "the other's", "the name writes into the other folder");
        host.Run("file.log.export", "solves/x.c600log"); Check(host.Said[^1].EndsWith("the folder of `solves/x.c600log` is not open", StringComparison.Ordinal), host.Said[^1]);
        // The solver names the folder again: the name is the host's of now.
        host.Run("file.document.open", Path.Combine(K2P3Other, "a.6cs")); Equal((host.Set.Active.Path, host.Set.Active.Text), ("solves/a.6cs", "the other's"));
        host.Gone.Clear(); host.Run("file.document.open", path); Equal((host.Set.Active.Path, host.Set.Active.Text), ("solves-2/a.6cs", "one"), "the first folder again");
        host.Show("session"); host.Run("file.document.open", "solves/a.6cs"); Equal(host.Set.Active.Text, "the other's", "a name that the solver gave again");
        // P3-20: a folder that is named again keeps its place, so each name leads to its first folder in every later opening.
        host = new K2P3Host(); path = host.Opened("a.6cs", "one"); host.Run("file.document.open", host.File("a.6cs", "the other's", K2P3Other)); host.Run("file.document.open", path); host.Run("file.document.open", Path.Combine(K2P3Folder.ToUpperInvariant(), ".", "a.6cs"));
        host.Switch("s2"); Equal((host.Folders["solves"], host.Folders["solves-2"]), (K2P3Folder, K2P3Other), "the folders changed names");
        host.Run("file.document.open", "solves/a.6cs"); Equal(host.Set.Active.Text, "one", "the first name"); host.Run("file.document.open", "solves-2/a.6cs"); Equal(host.Set.Active.Text, "the other's", "the second name");
    }

    // P3-06: a document that was closed is not the one that takes its name, and its pane's body goes with it. The window's own
    // part is read from its source.
    private static void K2P3AClosedDocumentTakesItsPaneWithIt()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "one"); Document first = host.Doc("solves/a.6cs");
        host.Elsewhere(K2P3CloseA, K2P3OpenA); Check(!ReferenceEquals(host.Doc("solves/a.6cs"), first), "a document that was opened again is the closed one");
        host.Run("file.document.new", "script"); Document mine = host.Set.Active; host.Switch("s2"); host.Run("file.document.new", "script"); Check(host.Set.Active.Id == mine.Id && !ReferenceEquals(host.Set.Active, mine), "a document of the next session is the earlier one's");
        string documents = Repo("renderer/shell/project/D02/ShellDocuments.cs"), refresh = documents.Split("internal static void Refresh(bool forward)")[1].Split("\n    }\n")[0];
        Check(refresh.IndexOf("DropClosed(frame, set);", StringComparison.Ordinal) is >= 0 and var drops && drops < refresh.IndexOf("ShowActive(frame, set);", StringComparison.Ordinal), "the bodies of closed documents stay");
        string drop = documents.Split("private static bool DropClosed(")[1].Split("\n    }\n")[0];
        foreach (string word in new[] { "set.Documents.Contains(", "frame.RemovePane(pane)", "Bodies.Remove(pane", "Views.Remove(pane)", ".QueueFree()" }) Check(drop.Contains(word, StringComparison.Ordinal), "a closed document's pane keeps something: " + word);
    }

    // P3-07: a check is of the file as it was read, in its folder, and a compile is of the opening of the document that it was asked for.
    private static void K2P3ACheckSpeaksOfTheFileAsItWasRead()
    {
        var host = new K2P3Host(); string path = host.File("m.c600log", "a good log"); host.Run("file.log.check", path); host.Runs(1); host.Disk[path] = "a broken log"; host.Finish(1);
        Equal(host.Said[^1], $"solves/m.c600log as read · {K2P3Hash("a good log")} · compiled clean", "the message of a file that changed since");
        host.Run("file.log.check", host.File("m.c600log", "a good log", K2P3Other)); host.Finish(2); Equal(host.Said[^1], $"solves-2/m.c600log as read · {K2P3Hash("a good log")} · compiled clean", "the same name in another folder");
        host = new K2P3Host(); path = host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Runs(1); host.Elsewhere(K2P3CloseA, K2P3OpenA); int said = host.Said.Count; host.Finish(1);
        Equal((host.Doc("solves/a.6cs").Lamp, host.Said.Count), (CompileLamp.NotCompiled, said), "the answer of a closed document is at the one that was opened after it");
    }

    // P3-08, P3-18, P3-30: a recording's name is data. What the solver typed goes to the host as it is, whatever it looks like, and the
    // step or the target beside it is a value of its own, from the call to the echo.
    private static void K2P3ARecordingsNameIsData()
    {
        CommandRegistry registry = K2P3Registry.Value; var palette = new PaletteModel(registry, Keymap.Parse(Read("data/design/keymap.json"), registry), (_, _) => null);
        const string play = RecordingCall.Play, convert = RecordingCall.Convert; var host = new K2P3Host(); ulong job = 0;
        foreach (string name in new[] { "corner", "corner:3", "corner:03", ":7", "b:c", "a corner, twice", "say \"hi\"", "\"hi\"", "back\\slash", "(a)", "a;", " a ", " ", "{\"recording\":\"x\"}", "{\"name\":\"x\",\"from\":3}", "null", "7", "corner:draft", "ecke \u00fc" })
        {
            Equal(host.Run("recording.start", new RecordingCall(name).Argument), null, name); Equal(host.Sent[^1], "recording.start " + JsonSerializer.Serialize(new { name }), "the start"); Equal(host.Services.Recording, name);
            Equal(host.Run("recording.stop", null), null, name); Equal((host.Sent[^1], host.Recordings.ContainsKey(name)), ("recording.stop " + JsonSerializer.Serialize(new { recording = name }), true), "the stop");
            foreach (var (row, beside) in new[] { (play, null), (play, "0"), (play, "4"), (convert, "draft"), (convert, "source") })
            {
                var call = new RecordingCall(name, beside); string line = call.Line(row), args = JsonSerializer.Serialize(beside == null ? (object)new { recording = name } : row == convert ? new { recording = name, target = beside } : new { recording = name, from = int.Parse(beside) });
                Equal((CallLine.Read(line, registry)?.Argument, RecordingCall.Of(call.Argument)), (call.Argument, call), "the call " + line);
                PaletteRow typed = palette.Find(line).Single(); Equal((typed.Command, typed.Argument), (row, call.Argument), "the palette's row of " + line);
                Equal(host.Run(typed.Command, typed.Argument), null, line); Equal(host.Sent[^1], row + " " + args, "what is sent for " + line);
                if (row == play) host.Finish(++job); Equal(host.Feed.Console.Console[^1], line, "the echo");
            }
        }
        // What is no step, no target or no call: nothing is sent.
        int sent = host.Sent.Count;
        foreach (string step in new[] { "-1", "x", "1.5", "99999999999999999999" }) Equal(host.Run(play, K2P3Call($"recording.play(\"corner\",{step});")), SessionServices.NoStep, step);
        foreach (string row in new[] { play, convert }) Equal(CallLine.Read(row + """("corner","draft",4);""", registry), null, "a call with three words");
        foreach (string argument in new[] { "corner", new RecordingCall("corner", "both").Argument }) Equal(host.Run(convert, argument), """choose draft or source: recording.convert("corner","draft");"""); Equal(host.Run(convert, null), "give the recording a name");
        // Whether a recording plays, and from which step, is the session's to say, at each call and in each opening, with a step and without.
        host.Unplayable["corner"] = "a module that it names is not active";
        foreach (string? beside in new[] { null, "3" }) { host.Run(play, new RecordingCall("corner", beside).Argument); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: a module that it names is not active"), "a recording that does not play, from " + beside); }
        host.Unplayable.Clear(); host.Run(play, new RecordingCall("corner", "5").Argument); Equal((host.Sent.Count, host.Said[^1]), (sent, "refused: `corner` has no step 5; its steps are counted from 0"), "a step after the last");
        host.Switch("s2"); host.Run(play, "corner"); Check(host.Said[^1].EndsWith("no recording named `corner`", StringComparison.Ordinal), "a recording of another solve: " + host.Said[^1]);
        host.Switch("s1"); host.Run(play, "corner"); Equal(host.Sent[^1], """recording.play {"recording":"corner"}""", "a recording that plays again without a receipt of its own");
    }

    // P3-10: an answer that comes while another document is shown names its own.
    private static void K2P3AResultNamesItsDocument()
    {
        var host = new K2P3Host(); host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); host.Run("file.document.open", host.File("a.6cs", "good", K2P3Other)); host.Finish(1);
        Equal((host.Said[^1], host.Doc("solves/a.6cs").Lamp, host.Set.Active.Path, host.Set.Active.Lamp), ("solves/a.6cs · compiled clean", CompileLamp.Clean, "solves-2/a.6cs", CompileLamp.NotCompiled), "the answer over another document");
        host.Run("file.document.compile", null); host.Finish(2); Equal(host.Said[^1], "compiled clean", "the answer of the document shown");
    }

    // P3-19: a result is taken once, for the job, the opening and the text that it names. Any other says nothing, and the solver
    // hears that the outcome is unknown.
    private static void K2P3AResultIsWhollyItsJobs()
    {
        foreach (var (what, make) in new (string, Action<JsonNode>)[] { ("owner", one => one["owner"] = "view"), ("job", one => one["job"] = 9), ("row", one => one["row"] = "file.log.check"), ("command", one => one["command"] = "x"), ("request", one => one["request"] = "x"), ("type", one => one["type"] = "x"),
            ("digest", one => one["digest"] = "x"), ("opening", one => one["opening"] = "o9"), ("no opening", one => one.AsObject().Remove("opening")), ("version", one => one["version"] = 2), ("dropped", one => (one["dropped"], one["value"]) = (true, null)), ("document", one => one["value"]!["document"] = "solves/b.6cs"), ("no edit", one => one["value"]!.AsObject().Remove("edit")) })
        {
            var host = new K2P3Host(); host.Opened("a.6cs", "good"); host.Run("file.document.compile", null); if (what == "no edit") host.Writes("solves/a.6cs", "good"); host.Change("result 1", make); host.Finish(1); host.Services.Settle(); host.Services.Settle();
            Equal((host.Set.Active.Lamp, host.Said[^1], host.Count("result 1")), (CompileLamp.NotCompiled, K2P3Unknown, 1), "a result of another " + what);
        }
        foreach (var (field, other) in new[] { ("file", "solves/y.c600log"), ("format", "c600") })
        {
            var host = new K2P3Host(); host.Run("file.log.export", K2P3Path("x.c600log")); host.Change("result 1", one => one["value"]![field] = other); host.Finish(1); Equal(host.Said[^1], K2P3Unknown, "an export of another " + field);
        }
        // The value that the host dropped before the window asked.
        var last = new K2P3Host { Quick = true }; last.After("invoke file.document.compile", last.Drops); last.Opened("a.6cs", "good"); last.Run("file.document.compile", null); Equal((last.Set.Active.Lamp, last.Said[^1]), (CompileLamp.NotCompiled, K2P3Unknown), "a dropped value");
    }

    // P3-13, P3-27: an answer that is missing, that is of something else or that lacks what its row has to say is none. Nothing is shown
    // or said to be done for it, and nothing is asked for again by itself.
    private static void K2P3AnAnswerThatIsNoneIsNotActedOn()
    {
        static Action<K2P3Host> Told(string row, string field, JsonNode? value) => one => one.Change("receipt file.document." + row, receipt => receipt["document"]![field] = value?.DeepClone());
        foreach (var (what, make) in new (string, Action<K2P3Host>)[] { ("no document", one => one.Change("receipt file.document.new", receipt => receipt["document"] = null)), ("another kind", Told("new", "kind", "log")), ("not made", Told("new", "made", false)), ("no number", Told("new", "number", null)), ("a file", Told("new", "file", "solves/z.6cs")),
            ("another command", one => one.Change("receipt file.document.new", receipt => receipt["command"] = "another")), ("no receipt", one => one.After("invoke file.document.new", one.Lose)), ("an answer that does not read", one => one.Crash = 1), ("a receipt that does not", one => one.Crash = 2) })
        {
            var host = new K2P3Host(); make(host); host.Run("file.document.new", "script"); for (int step = 0; step < 3; step++) { host.Read(); host.Services.Settle(); }
            Check(host.Said.Contains(K2P3Unknown) && !host.Said.Any(line => line.StartsWith("opened", StringComparison.Ordinal)), "New, " + what + ": " + host.Said[^1]); Equal((host.Set.Active.Id, host.Tabs, host.Rows("file.document.new")), ("session", "Session, Untitled script 1*", 1), "New, " + what);
        }
        foreach (var (row, argument, field, value) in new (string, string?, string, JsonNode?)[] { ("save", null, "number", 99), ("save", null, "edit", 99), ("save", null, "sha256", null), ("save", null, "sha256", K2P3Hash("x")), ("save", null, "file", "solves/z.6cs"), ("save", null, "file", null), ("save_as", "solves/b.6cs", "file", "solves/a.6cs"),
            ("save", "session", "sha256", null), ("save", "session", "dirty", true), ("save", "session", "document", "solves/a.6cs"), ("save", "session", "file", null), ("close", "discard", "number", 99), ("close", "discard", "edit", 99), ("close", "discard", "discarded", null), ("close", "discard", "discarded", false) })
        {
            var (host, box) = K2P3Script(); box.Type("typed"); Told(row, field, value)(host); host.Run("file.document." + row, argument); Equal((host.Said[^1], host.Rows("file.document." + row)), (K2P3Unknown, 1), $"{row} {argument} with {field} {value}");
        }
        // Another part of the window makes a script directly after the solver's own, or before it.
        var last = new K2P3Host(); last.After("invoke file.document.new", () => last.Beside(K2P3NewScript)); last.Run("file.document.new", "script"); Equal((last.Set.Active.Id, last.Docs.Count), ("untitled-1", 2), "the later receipt of the same row was taken");
        last = new K2P3Host(); last.Beside(K2P3NewScript); last.Run("file.document.new", "script"); Equal(last.Set.Active.Id, "untitled-2", "the earlier one was");
        // The document comes into view once the list has it.
        last = new K2P3Host(); last.Fail("documents"); last.Run("file.document.open", last.File("a.6cs", "one")); for (int step = 0; step < 4; step++) last.Services.Settle(); Equal((last.Set.Active.Id, last.Said[^1], last.Rows("file.document.open")), ("solves/a.6cs", "opened a.6cs", 1), "an open whose list came later");
    }

    // D1. Never: "saved" alone where the folder could not confirm the file (a network folder), nor these words of a save that was
    // confirmed, of another call's, or of one that failed.
    private static void K2P3ASaveThatNothingConfirmsSaysSo()
    {
        const string place = "written and read back, but this place can not confirm that it is durable", says = ", but the disk did not confirm that it outlasts a power cut";
        var (host, _) = K2P3Script();
        foreach (var (row, argument, name) in new[] { ("file.document.save", (string?)null, "a.6cs"), ("file.document.save_as", K2P3Path("b.6cs"), "b.6cs"), ("file.document.save", "session", "Session") })
        {
            host.Change("receipt " + row, receipt => receipt["document"]!["unconfirmed"] = place); int lines = host.Said.Count;
            Equal((host.Run(row, argument), host.Said[^1], host.Said.Count), (null, "saved " + name + says, lines + 1), row); Equal((host.Run(row, argument), host.Said[^1]), (null, "saved " + name), row + ", confirmed");
        }
        host.Change("receipt file.document.save", receipt => (receipt["document"]!["left_out"], receipt["document"]!["unconfirmed"]) = (3, place));
        host.Run("file.document.save", "session"); Equal(host.Said[^1], "saved Session, without your words on solves and macros (3)" + says, "both");
        host.Change("receipt file.document.save", receipt => receipt["document"]!["unconfirmed"] = null); host.Run("file.document.save", "session"); Equal(host.Said[^1], "saved Session", "a field with nothing in it");
        var quick = new K2P3Host { Quick = true }; quick.Run("file.log.check", quick.File("m.c600log", "a good log")); quick.Change("result 2", one => one["value"]!["unconfirmed"] = place); quick.Run("file.log.export", "solves/x.c600log"); Equal(quick.Said[^1], "saved x.c600log" + says, "an export");
    }

    // D1. Never: an opening whose last texts did not read, and nobody hears of it.
    private static void K2P3TextsThatWereNotReadAreTold()
    {
        static string List(string unread) => $$$"""{"version":1,"opening":"o1","session_file":null,"active":null,"documents":[],"recordings":null,"drafts":{"back":[],"kept":[],"unread":{{{unread}}}}}""";
        Equal(ServiceAnswers.Inventory(List("""{"code":"KN4:resource_limit.disk_full","message":"KN4:resource_limit.disk_full: the drive is not there"}"""))!.Unread, "the drive is not there", "the reason");
        Equal(ServiceAnswers.Inventory(List("null"))!.Unread, null, "texts that were read");
    }

    // The texts of a solve whose program ended without a word are there again, unsaved, and one line names them. It waits for its turn.
    private static void K2P3TextsThatCameBackAreNamedOnce()
    {
        static (string, string, byte[]) Text(int n) => ("untitled-" + n, "script", System.Text.Encoding.UTF8.GetBytes("typed " + n));
        var host = new K2P3Host(log: new[] { Text(1) }); int said = host.Said.Count;
        Equal((host.Tabs, host.Doc("untitled-1").Text, host.Unsaved), ("Session, Untitled script 1*", "typed 1", "Untitled script 1"), "the text after the start");
        Equal((host.Services.TakeLine(), host.Services.TakeLine(), host.Said.Count), ("Brought back, still unsaved: Untitled script 1", null, said), "the one line");
        host.Elsewhere(K2P3NewScript); host.Services.Settle(); Equal(host.Services.TakeLine(), null, "another document");
        host = new K2P3Host(log: Enumerable.Range(1, 5).Select(Text).ToArray()); Equal(host.Services.TakeLine(), "Brought back, still unsaved: Untitled script 1, Untitled script 2, Untitled script 3 and 2 more", "many");
        host = new K2P3Host(); Equal(host.Services.TakeLine(), null, "a solve without texts");
        // The line of a solve that was left before it was said is not said in the next one.
        host = new K2P3Host(log: new[] { Text(1) }); host.Switch("s2"); Equal(host.Services.TakeLine(), null, "another solve");
        InOrderOf(Repo("renderer/shell/project/ShellAdapters.Services.cs").Split("public void Step(")[1].Split("\n    }\n")[0], "services.Settle();", "{ Message: null } frame && services.TakeLine() is { } line", "frame.Say(line);");
    }

    private static void InOrderOf(string body, params string[] words)
    {
        int at = -1; foreach (string word in words) { int next = body.IndexOf(word, at + 1, StringComparison.Ordinal); Check(next > at, $"`{word}` is not there in its place"); at = next; }
    }

    // A full disk or a file that another program holds: one sentence when it begins, whatever else the host says of it, none when it ends,
    // and the field, its history and the marks stay as they are.
    private static void K2P3TroubleWithTheUnsavedTextsIsToldOnce()
    {
        const string line = "Unsaved text is not on the disk yet, and this is tried again: the disk is full"; var (host, box) = K2P3Script(); box.Type("typed"); int said = host.Said.Count, others = box.Others;
        string Stands() => string.Join("|", host.Tabs, host.Texts, host.Unsaved, box.Text, box.Editable, box.Others, host.Said.Count); string stands = Stands();
        host.Services.Settle(); Equal(host.Services.TakeLine(), null, "without trouble");
        host.Sticks("the disk is full"); host.Services.Settle(); Equal((host.Services.TakeLine(), host.Services.TakeLine(), Stands()), (line, null, stands), "the beginning");
        host.Sticks("another reason"); for (int step = 0; step < 3; step++) host.Services.Settle(); Equal((host.Services.TakeLine(), Stands()), (null, stands), "the same trouble");
        box.Type("typed on"); Equal((host.Texts, box.Editable, host.Said.Count), ("typed on", true, said), "the typing goes on"); Equal((box.Back(), box.Text, box.Others), (true, "typed", others), "the way back");
        host.Sticks(null); host.Services.Settle(); Equal(host.Services.TakeLine(), null, "the end"); host.Sticks("the disk is full"); host.Services.Settle(); Equal(host.Services.TakeLine(), line, "the next time");
        // One that is over before its line had a turn is not told, and none goes along to another solve.
        host.Sticks(null); host.Services.Settle(); host.Sticks("the disk is full"); host.Services.Settle(); host.Sticks(null); host.Services.Settle(); Equal(host.Services.TakeLine(), null, "trouble that is over");
        int calls = host.Calls.Count; host.Services.Settle(); host.Services.Settle(); Equal(host.Calls.Count, calls, "a step reads the documents with nothing new");
        Equal(ServiceAnswers.Inventory("""{"version":1,"opening":"o1","session_file":null,"active":null,"documents":[],"recordings":null,"drafts":{"back":[],"kept":[],"unread":null},"keeping":{"code":"KN4:resource_limit.disk_full","message":"KN4:resource_limit.disk_full: the disk is full"}}""")!.Keeping, "the disk is full", "the host's answer");
    }

    // The window loses the front: the text that waited goes first, then the host writes at once. A long act keeps the text where it is.
    private static void K2P3TheTextsAreKeptWhenTheWindowLosesTheFront()
    {
        var (host, box) = K2P3Script(); box.Type("typed", false); host.Services.KeepNow(); Equal((string.Join("|", host.AskedFor), host.Unsaved), ("typed", "a.6cs"), "the text that the field had");
        host.Act = "a long act"; box.Type("typed on"); host.Services.KeepNow(); Equal((string.Join("|", host.AskedFor), box.Text), ("typed|typed", "typed on"), "during a long act"); host.Act = null; host.Services.Settle(); Equal(host.Texts, "typed on", "after the long act");
        host = new K2P3Host(open: false); host.Services.KeepNow(); Equal(host.AskedFor.Count, 0, "without a solve");
        InOrderOf(Repo("renderer/shell/project/Shell.cs").Split("public override void _Notification(int what)")[1].Split("\n    }\n")[0], "if (_closeBegun)", "return;", "LetGo();", "what == NotificationWMWindowFocusOut || what == NotificationApplicationFocusOut", "ShellAdapters.Services.LeavesFront();");
        InOrderOf(Repo("renderer/shell/project/ShellAdapters.Services.cs"), "void LeavesFront();", "public void LeavesFront() => _services?.KeepNow();");
    }

    // P3-26: the window keeps what it has until a whole list comes whose texts are those of their digests. One that is none is read again.
    private static void K2P3AListThatIsNoneChangesNothing()
    {
        static JsonNode Twin(JsonNode list, string? name) { JsonNode twin = list["documents"]![0]!.DeepClone(); if (name != null) twin["document"] = name; else twin["number"] = 98; return twin; }
        const string list = "documents", made = "document untitled-1";
        foreach (var (what, call, make) in new (string, string, Action<JsonNode>)[] { ("two of a name", list, one => one["documents"]!.AsArray().Add(Twin(one, null))), ("two of a number", list, one => one["documents"]!.AsArray().Add(Twin(one, "z"))), ("another opening", list, one => one["opening"] = "o9"), ("no opening", list, one => one["opening"] = null),
            ("another version", list, one => one["version"] = 2), ("another kind", list, one => one["documents"]![0]!["kind"] = "x"), ("no digest", list, one => one["documents"]![0]!["sha256"] = "x"), ("no active document", list, one => one.AsObject().Remove("active")), ("no drafts", list, one => one.AsObject().Remove("drafts")),
            ("another state than the document's own", list, one => one["documents"]![1]!["edit"] = 99), ("a text of another digest", made, one => one["contents"] = "another's"), ("no text", made, one => one["contents"] = null), ("a document of another opening", made, one => one["opening"] = "o9") })
        {
            var (host, box) = K2P3Script(); host.Change(call, make); host.Elsewhere(K2P3NewScript); Equal((host.Services.Unread, host.Tabs, box.Editable, box.Text), (what == "another opening" ? SessionGate.Changed : ServiceAnswers.Unreadable, "Session, a.6cs", false, "one"), "a list with " + what);
            for (int step = 0; step < 4; step++) host.Services.Settle(); Equal((host.Services.Unread, host.Tabs, box.Editable, box.Text), (null, "Session, a.6cs, Untitled script 1*", true, "one"), "the next list after " + what);
        }
    }

    // P3-23, P3-33: what a switch of the solve asks about (P2's part) is the host's own list. The solver's choice is for exactly the
    // listed texts, and it is checked for all of them before the first goes.
    private static void K2P3AChoiceIsForTheListedTexts()
    {
        const string both = "typed|two, typed"; var (host, box) = K2P3Script(); box.Type("typed"); host.Opened("b.6cs", "two"); box.Type("two, typed"); IReadOnlyList<HeldDocument> listed = host.Solve.Read().Unsaved; int sent = host.Sent.Count;
        Equal((string.Join("|", listed.Select(one => one.Text)), host.Solve.Read().Refused, host.Solve.Choose(false, listed, null), host.Sent.Count), (both, null, SessionGate.SolverOnly, sent), "the list, and a choice without the solver");
        box.Type("two, typed on"); foreach (bool save in new[] { true, false }) Equal((host.Solve.Choose(save, listed, K2P3Press), host.Sent.Count, host.Texts, host.Unsaved), (SolveTexts.Stale, sent, "typed|two, typed on", "a.6cs, b.6cs"), "a choice about an earlier text, " + save);
        // The session has another text of the first by now, and the window does not know it yet.
        listed = host.Solve.Read().Unsaved; host.Writes("solves/a.6cs", "another's"); Equal((host.Solve.Choose(false, listed, K2P3Press), host.Texts, host.Solve.Read().Unsaved[0].Text), (SessionGate.Changed, "another's|two, typed on", "another's"), "a drop of a text that nobody listed");
        Equal((host.Solve.Choose(true, host.Solve.Read().Unsaved, K2P3Press), host.Disk[K2P3Path("a.6cs")], host.Disk[K2P3Path("b.6cs")], host.Unsaved), (null, "another's", "two, typed on", ""), "a save of both");
        host.Run("file.document.new", "script"); Equal(host.Solve.Choose(true, host.Solve.Read().Unsaved, K2P3Press), "never saved · use Save as"); Equal((host.Solve.Choose(false, host.Solve.Read().Unsaved, K2P3Press), host.Docs.Count), (null, 2), "a drop");
        // A refused text comes first. What the last exit kept comes back with its solve.
        host.Show("solves/a.6cs"); box.Type("kept"); listed = host.Solve.Read().Unsaved; host.NoEdit = "the store is busy"; box.Type("typed last"); SolveReading read = host.Solve.Read(); Check(read.Refused?.Contains("a.6cs: the store is busy", StringComparison.Ordinal) == true && host.Solve.Choose(false, listed, K2P3Press) == read.Refused, "a refused text: " + read.Refused);
        host.Services.Take(); host.Switch("s2"); Equal(host.Solve.Read().Unsaved.Count + host.Solve.Read().Back.Count, 0, "another solve"); host.Switch("s1"); Equal((string.Join("|", host.Solve.Read().Back), host.Texts), ("solves/a.6cs", "kept"), "the texts that came back");
    }

    // A session with Jumble on has no log: a save of it says where its texts are. One that kept nothing says why, and one whose receipt is of
    // something else says neither.
    private static void K2P3ASaveWithoutALogSaysWhereTheTextsAre()
    {
        K2P3Host host; K2P3Box box; (K2P3Host, K2P3Box) Typed() { var made = K2P3Script(); made.Host.Jumble = true; made.Box.Type("typed"); return made; }
        const string kept = "the open texts are saved with the solve, for its next opening"; static void Saves(K2P3Host one) => one.Run("file.document.save", "session");
        (host, box) = Typed(); Saves(host); Equal((host.Said[^1], host.Own, string.Join("|", host.Logged), host.Unsaved), (kept, null, "typed", "a.6cs"), "a save without a log");
        (host, box) = Typed(); host.Change("receipt file.document.save", receipt => receipt["document"]!["unconfirmed"] = "words"); Saves(host); Equal(host.Said[^1], kept + ServiceAnswers.Unconfirmed, "a folder that confirms nothing");
        (host, box) = Typed(); host.Refuse(); Saves(host); Equal((host.Said[^1].EndsWith("the disk is full", StringComparison.Ordinal), host.Said.Contains(kept), host.Logged.Length), (true, false, 0), "a save that kept nothing: " + host.Said[^1]);
        foreach (var (field, value) in new (string, JsonNode?)[] { ("sha256", K2P3Hash("x")), ("dirty", true), ("document", "solves/a.6cs") })
        {
            (host, box) = Typed(); host.Change("receipt file.document.save", receipt => receipt["document"]![field] = value); Saves(host); Equal(host.Said[^1], K2P3Unknown, "a save without a log, with " + field);
        }
    }

    // P3-24, P3-27, P3-29, P3-32: the window closes when the session says that it kept every text, or on the solver's decision about
    // exactly what would be lost, each thing by its name. Another close decides nothing, and no answer can keep them in.
    private static void K2P3TheWindowLeavesOnTheSolversWord()
    {
        const string own = "the session\nsolves/a.6cs* typed", refused = "The session was not saved: ", named = " | a.6cs [save as solves/a.6cs]", unread = " | Its documents cannot be read, and more may be unsaved: " + ServiceAnswers.Unreadable, text = "a.6cs: the text that the session did not take [copy]";
        static (K2P3Host Host, K2P3Box Box) Typed() { var made = K2P3Script(); made.Box.Type("typed"); return made; }
        static Action<K2P3Host> Told(string field, JsonNode? value) => one => one.Change("receipt app.exit", receipt => receipt["document"]![field] = value?.DeepClone());
        var (host, box) = Typed(); Equal((host.Leaves(), host.Sent[^1], host.Own), ("", "app.exit {}", own), "an exit"); host.Switch("s1"); Equal(host.Texts, "typed", "the solve's next opening");
        // With Jumble on there is no log: the texts are kept with the solve, so nothing is lost and the window says nothing of a loss.
        (host, box) = Typed(); host.Jumble = true; Equal((host.Leaves(), host.Sent[^1], host.Own, string.Join("|", host.Logged)), ("", "app.exit {}", null, "typed"), "an exit without a log"); host.Switch("s1"); Equal(host.Texts, "typed", "the next opening of a solve without a log");
        // No log can be made of a solve that is too long for one. A log that was chosen is behind then, and the exit says so; otherwise nothing is behind.
        foreach (string? chosen in new[] { null, "solves/far.c600log" })
        {
            (host, box) = Typed(); host.Jumble = true; host.NoLog = new { code = "KN2:resource_limit.log_size", file = chosen, message = "KN2:resource_limit.log_size: the log would be too large" };
            string left = host.Leaves(); Equal(left.Contains("The solve itself is saved; `solves/far.c600log` was not written: the log would be too large", StringComparison.Ordinal), chosen != null, left); Equal(left.Length > 0, chosen != null, left);
        }
        JsonElement Answer(string json) => JsonDocument.Parse(json).RootElement;
        Equal(ServiceAnswers.Without(Answer("""{"left_out":2,"closed_locks":1,"unread_locks":3}""")), ", without your words on solves and macros (2), without its closed locks (1), with closed locks that this version cannot read (3)");
        Equal(ServiceAnswers.Without(Answer("""{"no_log":{"code":"KN2:resource_limit.log_size","file":null,"message":"the log would be too large"}}""")), "; no log was written: the log would be too large");
        Equal(ServiceAnswers.Without(Answer("""{"left_out":0,"closed_locks":0,"unread_locks":null,"no_log":null}""")), "");
        Equal((new K2P3Host().Leaves(), new K2P3Host(false).Leaves()), ("", ""), "nothing is unsaved, or no solve is open");
        // Why the session did not say that it keeps the text.
        foreach (var (what, make, words) in new (string, Action<K2P3Host>, string)[]
        {
            ("a refusal", one => one.Refuses = "the lane is full", "the lane is full"), ("Jumble, and a folder that keeps nothing", one => one.Refuse(), "the disk is full"), ("a log that is not written", one => one.Unwritable["session.c600log"] = "the disk is full", "the disk is full"),
            ("the call", one => one.Fail("invoke app.exit", "KN5:resource_limit.engine_lost: the engine is lost"), "the engine is lost"), ("no receipt", one => one.After("invoke app.exit", one.Lose), SessionFeed.OutcomeUnknown), ("no answer", one => one.Change("receipt app.exit", receipt => receipt["document"] = null), SessionFeed.OutcomeUnknown),
            ("no count", Told("documents", null), SessionFeed.OutcomeUnknown), ("fewer documents", Told("documents", 0), SessionFeed.OutcomeUnknown), ("no digest", Told("sha256", null), SessionFeed.OutcomeUnknown), ("no word of the unsaved", Told("dirty", null), SessionFeed.OutcomeUnknown), ("an unsaved log", Told("dirty", true), SessionFeed.OutcomeUnknown),
            ("another document", Told("document", "solves/a.6cs"), SessionFeed.OutcomeUnknown), ("no word of the logs", one => one.Change("receipt app.exit", receipt => receipt["document"]!.AsObject().Remove("unwritten")), SessionFeed.OutcomeUnknown),
            // An exit without a log says that it kept the texts only with the count of them all, and with no word of a log.
            ("no log, and no count", one => { one.Jumble = true; Told("documents", null)(one); }, SessionFeed.OutcomeUnknown), ("no log, and fewer documents", one => { one.Jumble = true; Told("documents", 0)(one); }, SessionFeed.OutcomeUnknown),
            ("no log, and one that was not written", one => { one.Jumble = true; Told("unwritten", JsonNode.Parse("{\"code\":\"KN5:resource_limit.disk_full\",\"file\":\"session.c600log\",\"message\":\"the disk is full\"}"))(one); }, SessionFeed.OutcomeUnknown),
            ("no log, and its digest", one => { one.Jumble = true; Told("sha256", K2P3Hash("x"))(one); }, SessionFeed.OutcomeUnknown), ("no log, and something unsaved", one => { one.Jumble = true; Told("dirty", true)(one); }, SessionFeed.OutcomeUnknown),
            ("an answer that does not read", one => one.Crash = 1, SessionFeed.OutcomeUnknown), ("a receipt that does not", one => one.Crash = 2, SessionFeed.OutcomeUnknown), ("no answer that reads", one => one.Crash = -1, SessionFeed.OutcomeUnknown + unread),
        })
        {
            (host, box) = Typed(); make(host); string question = refused + words + named; Equal(host.Leaves(), question, what); int sent = host.Sent.Count; Equal((host.Decides(), host.Sent.Count, host.Texts), ("", sent, "typed"), "the decision, " + what); if (host.Refuses == null && host.Unwritable.Count == 0 && host.Crash == 0) continue;
            // Another close is no decision, and a decision is for the text that was named: neither for the next one, nor for one that came from elsewhere.
            (host, box) = Typed(); make(host); host.Leaves(); Equal(host.Leaves(), question, "a second close, " + what); if (host.Crash < 0) continue;
            box.Type("typed on", false); Equal(host.Decides(), question, "a text that was typed since, " + what); host.Writes("solves/a.6cs", "another's"); Equal(host.Decides(), question, "a text from elsewhere, " + what); Equal((host.Decides(), host.Texts), ("", "another's"), "the solver's word, " + what);
        }
        // What the field has and the session refused is named, until it is copied or given up.
        foreach (string way in new[] { "decide", "copy", "take" })
        {
            (host, box) = K2P3Script(); host.NoEdit = "the store is busy"; box.Type("typed"); Equal(host.Leaves(), text, "a refused text"); if (way == "copy") host.Services.Field.Copy(_ => { }); if (way == "take") host.Services.Take(); Equal(way == "decide" ? host.Decides() : host.Leaves(), "", way);
        }
        // The log that the solver chose: with nothing unsaved the session's own is enough, and they hear of the other.
        host = new K2P3Host(); host.Run("file.document.save_as", K2P3Path("x.c600log")); host.Unwritable["solves/x.c600log"] = "the disk is full"; Equal((host.Leaves(), host.Decides()), ("`solves/x.c600log` was not written: the disk is full", ""), "the chosen log");
        // The other parts' own, and a session without its documents.
        var job = new Loss("A running job: Compile"); (host, box) = Typed(); Equal((host.Leaves(job), host.Decides(job, new Loss("A preview")), host.Rows("app.exit")), (job.Words, job.Words + " | A preview", 0), "what the other parts lose"); Equal((host.Decides(job), host.Rows("app.exit"), host.Leaves()), ("", 1, ""), "the decision on it, where one thing ended since");
        host = new K2P3Host(); host.Absent["documents"] = "the folder of the documents does not open"; host.Switch("s2"); Equal((host.Leaves(), host.Sent.Count), ("", 0), "a session without its documents");
    }

    // Ruling 1 on the read of 05d0d609: the field's own way back ends where another script comes, also one of the same text. In the
    // script itself it stays.
    private static void K2P3TheWayBackEndsWithItsScript()
    {
        var (host, box) = K2P3Script(); host.File("b.6cs", "one"); box.Type("one, typed"); host.Run("file.document.save", null);
        Equal((box.Back(), host.Texts), (true, "one"), "the way back over a save"); Equal((box.Back(), host.Texts), (true, "one, typed"), "the way forward"); box.Back();
        host.Run("file.document.open", "solves/b.6cs"); Equal((box.Text, box.Back(), host.Texts), ("one", (bool?)null, "one|one"), "another script of the same text");
        box.Type("two"); box.Type("one"); host.Show("solves/a.6cs"); Equal((box.Back(), host.Texts), ((bool?)null, "one|one"), "the first script again");
        // The next opening of the solve shows a script of the same name and text.
        host = new K2P3Host(starts: _ => new[] { ("x", "solves/x.6cs") }, files: disk => disk[K2P3Path("x.6cs")] = "mine"); box = new K2P3Box(host); box.Type("typed"); box.Back(); host.Switch("s1");
        Equal((box.Text, box.Back(), host.Texts), ("mine", (bool?)null, "mine"), "the script of the next opening");
        // What was found in a script goes with it, and the next one is checked anew, also where it has the same text.
        (host, box) = K2P3Script(); host.File("b.6cs", "one"); box.Step(); Equal(box.Found, "one", "the first script"); host.Run("file.document.open", "solves/b.6cs"); box.Step(); Equal((box.Text, box.Found), ("one", "one"), "another script of the same text is not checked");
    }

    // Ruling 2: while the field shows a text that the session does not have, no row acts on that script, also once the text is copied.
    // The session's text or another script in the field ends it.
    private static void K2P3ACopiedTextStopsTheRowsOfItsScript()
    {
        foreach (var (row, argument) in new (string, string?)[] { ("save", null), ("save", "solves/a.6cs"), ("save_as", "solves/c.6cs"), ("save_as", "solves/a.6cs:solves/c.6cs"), ("compile", null), ("compile", "solves/a.6cs"), ("close", null), ("close", "discard"), ("close", "solves/a.6cs:discard") })
        {
            var (host, box) = K2P3Script(); box.Type("the session's"); host.NoEdit = "the store is busy"; box.Type("typed"); host.NoEdit = null; host.Services.Field.Copy(_ => { }); int sent = host.Sent.Count;
            Equal((host.Run("file.document." + row, argument), host.Sent.Count, box.Text), ("the session does not have what was typed in a.6cs: the store is busy · copied · take the session's text", sent, "typed"), $"{row} {argument}, after a copy");
            host.Services.Settle(); Equal(host.Solve.Choose(true, host.Services.Unsaved, K2P3Press), box.View!.Unavailable, "a choice for a switch of the solve");
            host.Services.Take(); host.Run("file.document." + row, argument); Equal((box.Text == "typed", host.Sent.Count), (false, row == "close" && argument == null ? sent : sent + 1), $"{row} {argument}, with the session's text");
        }
        var (last, field) = K2P3Script(); last.File("b.6cs", "b"); last.NoEdit = "the store is busy"; field.Type("typed"); last.NoEdit = null; last.Services.Field.Copy(_ => { });
        Equal((last.Run("file.document.open", "solves/b.6cs"), field.Text), (null, "b"), "another script"); Equal((last.Run("file.document.save", "solves/a.6cs"), last.Said[^1]), (null, "saved a.6cs"), "the first one beside it");
    }

    // Ruling 4: a Save As or an export onto a file that is there writes nothing, and the solver is asked once, by the file's name. Their
    // yes sends the same row for the marks that they saw. It is for that file, that text and that opening.
    private static void K2P3AFileIsReplacedOnTheSolversYes()
    {
        const string there = "solves/there.6cs", log = "solves/x.c600log"; string at = K2P3Path("there.6cs"), logged = K2P3Path("x.c600log");
        static (K2P3Host Host, K2P3Box Box) Typed() { var made = K2P3Script(); made.Host.File("there.6cs", "there"); made.Host.File("x.c600log", "a log"); made.Box.Type("typed"); return made; }
        var (host, box) = Typed(); Equal(host.Run("file.document.save_as", there), null); string call = host.Sent[^1], saw = host.Saw!; Equal((host.Asks(), host.Disk[at], host.Unsaved), (there, "there", "a.6cs"), "a file that is there");
        host.No(); Equal((host.Asks(), host.Disk[at], host.Sent.Count(one => one == call)), (null, "there", 1), "it is asked twice, or a no wrote");
        host.Run("file.document.save_as", there); host.Asks(); host.Yes(); Equal((host.Sent[^1], host.Saw, host.Disk[at], host.Said[^1], host.Tabs, host.Asks()), (call, saw[..^1] + ",\"replace\":true}", "typed", "saved there.6cs", "Session, there.6cs", null), "the solver's yes");
        host.Run("file.document.save_as", there); Equal((host.Asks(), host.Said[^1]), (null, "saved there.6cs"), "the document's own file"); host.Show("session"); host.Run("file.document.save_as", log); Equal((host.Asks(), host.Disk[logged]), (log, "a log"), "the session's own log"); host.Yes(); Check(host.Disk[logged].StartsWith("the session", StringComparison.Ordinal), "the yes for it");
        // The name of a file that another open document has is refused, and there is nothing to ask.
        (host, box) = Typed(); host.File("b.c600log", "a good log"); host.Run("file.document.open", there); host.Run("file.document.open", "solves/b.c600log"); host.Finish(1); host.Show("solves/a.6cs");
        foreach (var (row, file) in new[] { ("file.document.save_as", there), ("file.log.export", "solves/b.c600log") }) { host.Run(row, file); Equal((host.Asks(), host.Said[^1].EndsWith($"`{file}` is the file of another open document", StringComparison.Ordinal)), (null, true), row + ": " + host.Said[^1]); }
        // Whatever changed since the question, the yes is not for it.
        foreach (var (what, make) in new (string, Action<K2P3Host, K2P3Box>)[] { ("a text that was typed since", (_, field) => field.Type("typed on", false)), ("a text from elsewhere", (one, _) => one.Writes("solves/a.6cs", "another's")), ("another opening", (one, _) => one.Key("s1")), ("another solve", (one, _) => one.Key("s2")) })
        {
            (host, box) = Typed(); host.Run("file.document.save_as", there); Equal(host.Asks(), there, what); make(host, box); host.Yes(); Equal((host.Disk[at], host.Said[^1], host.Asks()), ("there", K2P3Moved, null), what);
        }
        // Nor is it where the field shows a text that the session does not have, copied or not.
        foreach (bool copied in new[] { false, true })
        {
            (host, box) = Typed(); host.Run("file.document.save_as", there); host.Asks(); host.NoEdit = "the store is busy"; box.Type("typed on"); if (copied) host.Services.Field.Copy(_ => { });
            host.Yes(); Equal((host.Disk[at], host.Said[^1]), ("there", "refused: " + box.View!.Unavailable), $"a text that the session refused since, copied: {copied}");
        }
        // An export asks when its row is refused, and also where the file came while its job ran.
        foreach (bool late in new[] { false, true })
        {
            (host, box) = Typed(); if (late) host.Disk.Raw.Remove(logged); host.Run("file.log.export", log); Equal((host.Feed.Jobs.Live.Count, host.Asks()), late ? (1, null) : (0, log), "an export"); saw = host.Saw!;
            if (late) { host.Disk[logged] = "a log"; host.Finish(1); Equal(host.Asks(), log, "a file that came meanwhile"); }
            Equal(host.Disk[logged], "a log", "nothing is written"); host.Yes(); host.Finish(late ? 2ul : 1ul); Equal((host.Saw, host.Disk[logged].Contains("a.6cs* typed", StringComparison.Ordinal), host.Said[^1], host.Asks()), (saw[..^1] + ",\"replace\":true}", true, "saved x.c600log", null), "the yes for an export");
            (host, box) = Typed(); host.Run("file.log.export", log); host.Asks(); host.Key("s2"); host.Yes(); Equal((host.Disk[logged], host.Said[^1]), ("a log", K2P3Moved), "the yes for another opening's export");
        }
        // The same where the job is over before its call returns.
        (host, box) = Typed(); host.Disk.Raw.Remove(logged); (host.Quick, host.Admitted) = (true, () => host.Disk[logged] = "a log"); host.Run("file.log.export", log);
        Equal((host.Asks(), host.Disk[logged], host.Feed.Jobs.Live.Count), (log, "a log", 0), "a file that came within the call"); host.Yes(); Equal((host.Disk[logged].Contains("a.6cs* typed", StringComparison.Ordinal), host.Said[^1], host.Asks()), (true, "saved x.c600log", null), "the yes for it");
        // One file is asked about once: a newer question about the same document and file takes the waiting one's place, with the text
        // that the solver saw last. Another file has a question of its own.
        (host, box) = Typed(); host.File("other.6cs", "other"); host.Run("file.document.save_as", there); host.Run("file.document.save_as", "solves/other.6cs"); box.Type("typed on"); host.Run("file.document.save_as", there);
        Equal(host.Asks(), there, "the first file"); host.Yes(); Equal((host.Disk[at], host.Said[^1]), ("typed on", "saved there.6cs"), "the yes is for the newer text"); Equal(host.Asks(), "solves/other.6cs", "the other file"); host.No(); Equal(host.Asks(), null, "one file is asked about twice");
        // An answer that does not say all of it asks nothing, and a question of an earlier opening is gone.
        foreach (var (what, make) in new (string, Action<JsonNode>)[] { ("no word of the file", one => one.AsObject().Remove("exists")), ("another word", one => one["exists"] = "yes"), ("another code", one => one["status"]!["error"]!["code"] = "KN5:input.argument_form"), ("no refusal", one => one["status"]!["name"] = "completed") })
        {
            (host, box) = Typed(); host.Change("answer file.document.save_as", make); host.Run("file.document.save_as", there); Equal((host.Asks(), host.Disk[at]), (null, "there"), what);
        }
        (host, box) = Typed(); host.Run("file.document.save_as", there); host.Switch("s2"); Equal(host.Asks(), null, "a question of the earlier opening");
    }

    // Ruling 5: an exit that was for another state of the session does nothing. The question then shows what would be lost now, and the
    // solver's yes asks for the exit once more, for exactly that; an earlier yes is not used.
    private static void K2P3ARefusedExitAsksAnew()
    {
        const string moved = "The session was not saved: " + SessionGate.Changed, a = " | saved: a.6cs [save as solves/a.6cs]", lost = " | a.6cs [save as solves/a.6cs]", text = "a.6cs: the text that the session did not take [copy]";
        static (K2P3Host Host, K2P3Box Box) Typed() { var made = K2P3Script(); made.Box.Type("typed"); return made; }
        K2P3Host host; K2P3Box box;
        foreach (var (what, make, named, kept) in new (string, Action<K2P3Host>, string, string)[] { ("a key that opens another solve", one => one.Key("s2"), "", ""), ("a key that opens the same one", one => one.Key("s1"), a, "typed"), ("a text from elsewhere", one => one.Writes("solves/a.6cs", "another's"), a, "another's"),
            ("a new document", one => one.Beside(K2P3NewScript), a + " | saved: Untitled script 1 [save as untitled-1]", "typed|"), ("a close", one => one.Beside(("file.document.close", """{"document":"solves/a.6cs","discard":true}""")), "", "") })
        {
            (host, box) = Typed(); make(host); Equal((host.Leaves(), host.Rows("app.exit")), (moved + named, 0), what);
            string next = JsonSerializer.Serialize(new { opening = host.Opening, unsaved = host.Docs.Where(one => one.Value.Dirty).Select(one => new { document = one.Key, number = one.Value.Number, edit = one.Value.Edit }) });
            Equal((host.Decides(), host.Saw, host.Rows("app.exit"), string.Join("|", host.Logged)), ("", next, 1, kept), "the yes, " + what);
        }
        // It changes again under the question: the yes was for what the question named, and is not used for the next one.
        (host, box) = Typed(); host.Writes("solves/a.6cs", "another's"); Equal(host.Leaves(), moved + a); host.Writes("solves/a.6cs", "a third"); Equal((host.Decides(), host.Rows("app.exit")), (moved + a, 0), "a yes for an earlier state"); Equal((host.Decides(), host.Logged[0]), ("", "a third"), "the yes for this one");
        // The exit that the yes asks for may fail. What it does not keep is asked about by its name, and then they leave.
        (host, box) = Typed(); host.Writes("solves/a.6cs", "another's"); host.Leaves(); host.Refuses = "the lane is full"; Equal(host.Decides(), "The session was not saved: the lane is full" + lost, "an exit that failed"); Equal((host.Decides(), host.Logged.Length), ("", 0), "the decision on it");
        // The yes is for the refused text and the other parts' losses too, as the question named them.
        var job = new Loss("A running job: Compile"); (host, box) = K2P3Script(); host.NoEdit = "the store is busy"; box.Type("typed"); host.Writes("solves/a.6cs", "another's"); Equal((host.Leaves(job), host.Rows("app.exit")), ($"{text} | {job.Words}", 0), "what no exit keeps"); Equal(host.Decides(job), $"{moved}{a} | {text} | {job.Words}", "all of it"); Equal((host.Decides(job, new Loss("A preview")), host.Rows("app.exit")), ($"{text} | {job.Words} | A preview", 0), "another loss since"); Equal(host.Decides(job), "", "the decision on it");
        (host, box) = K2P3Script(); host.NoEdit = "the store is busy"; box.Type("typed"); host.Writes("solves/a.6cs", "another's"); host.Leaves(job); host.Decides(job); Equal((host.Decides(job), host.Logged[0]), ("", "another's"), "one yes for all of it");
        // Each thing stands under what the yes really does with it: the exit writes the documents, and nothing keeps the rest.
        (host, box) = K2P3Script(); host.NoEdit = "the store is busy"; box.Type("typed"); host.Writes("solves/a.6cs", "another's"); host.Leaves(job); host.Decides(job); string Sheet() => string.Join(" / ", Loss.Under(host.Question!.Losses).Select(part => $"{part.Heading} {string.Join(", ", part.Things.Select(loss => loss.Words))}"));
        Equal(Sheet(), $"This would be lost: {text[..^7]}, {job.Words} / This would be saved: a.6cs", "the headings after a refused exit"); host.Refuses = "the lane is full"; host.Decides(job); Equal(Sheet(), $"This would be lost: a.6cs, {text[..^7]}, {job.Words}", "the headings after one that failed"); Equal(Loss.Under(Array.Empty<Loss>()).Count(), 0, "a heading of nothing");
        // The next exit says the host's own marks, also where the documents do not read. An answer that has none is an exit that did nothing.
        (host, box) = Typed(); host.Writes("solves/a.6cs", "another's"); host.Fail("documents"); Equal(host.Leaves(), moved + a, "documents that do not read"); Equal((host.Decides(), host.Logged[0]), ("", "another's"), "the yes for them");
        foreach (string answer in new[] { "{}", """{"code":"KN5:stale.revision_changed","current":null,"opening":"o1"}""", """{"code":"KN5:stale.revision_changed","current":[{"document":"a","edit":1}],"opening":"o1"}""", """{"code":"KN5:stale.revision_changed","current":[],"opening":""}""", """{"code":"KN5:busy","current":[],"opening":"o1"}""" }) Equal(ServiceAnswers.Unsaved(answer), null, answer);
        ToldUnsaved told = ServiceAnswers.Unsaved("""{"code":"KN5:stale.revision_changed","current":[{"document":"solves/a.6cs","edit":7,"number":2}],"opening":"o9"}""")!; Equal((told.Opening, told.Documents.Single()), ("o9", new UnsavedMark("solves/a.6cs", 2, 7)), "the host's form");
    }

    // Ruling 3: with any number of rows, the question's answers stay in the window. The lab does not build the sheet, so its part is read
    // from its source: the rows are in a list that scrolls, the answers are outside it, and the sheet takes no more than the window has.
    private static void K2P3TheQuestionsAnswersStayInView()
    {
        string adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs"), sheet = adapter.Split("sealed partial class QuestionSheet : ChromeOverlay").ElementAtOrDefault(1)?.Split("\n}\n")[0] ?? ""; Check(sheet.Length > 0, "there is no sheet whose rows scroll");
        foreach (var (window, natural, y, height) in new[] { (720, 200, 129, 200), (720, 591, 129, 591), (720, 650, 70, 650), (720, 9000, 0, 720), (128, 9000, 0, 128), (0, 200, 0, 0) }) Equal(FrameFit.Sheet(window, natural, .18), (y, height), $"{natural} px in {window}");
        foreach (string word in new[] { "HFlowContainer _answers", "_column.MinimumSizeChanged += Place;", "FollowFocus = true", "_scroll.AddChild(_rows);", "_column.AddChild(_title);", "_column.AddChild(_scroll);", "_column.AddChild(_answers);", "Resized += Place;", "_rows.MinimumSizeChanged += Place;", "FrameFit.Sheet((int)Size.Y, " })
            Check(sheet.Contains(word, StringComparison.Ordinal), "the sheet has not: " + word);
        Check(!sheet.Contains("_scroll.AddChild(_answers)", StringComparison.Ordinal) && !sheet.Contains("_rows.AddChild(_answers)", StringComparison.Ordinal), "the answers scroll away");
    }

    // The window's own part of all this, which the lab does not build: what comes before what.
    private static void K2P3TheWindowsOwnPartKeepsTheOrder()
    {
        static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        static void InOrder(string body, string what, params string[] words)
        {
            int at = -1; foreach (string word in words) { int next = body.IndexOf(word, at + 1, StringComparison.Ordinal); Check(next > at, $"{what}: `{word}` is not there in its place"); at = next; }
        }
        string shell = Repo("renderer/shell/project/Shell.cs"), results = Repo("renderer/shell/project/Shell.Results.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Services.cs"), editor = Repo("renderer/shell/project/Editor/EditorPanel.cs"), services = Repo("renderer/shell/project/SessionServices.cs");
        InOrder(Body(shell, "private void BeginClose()"), "the one way out", "if (!ShellAdapters.Services.Leaves(BeginClose))", "return;", "_closeBegun = true;", "GetTree().Quit(ShellAdapters.Lifecycle.ExitCode);", "HideWindow();", "library.CloseSession("); InOrder(shell, "the window's close is the shell's", "if (ControlOnClose || ShellAdapters.Lifecycle.Missing is null || ShellAdapters.Services.Missing is null)", "GetTree().AutoAcceptQuit = false;");
        InOrder(Body(adapter, "public bool Leaves(Action again)"), "the question", "services.Leave(UserEvent.Click(\"window close\"), AtStake(true), _decided, ShellAdapters.Lifecycle.Passes)", "_decided = null;", "if (parting.Goes)", "return true;", "Ask(seat, QuestionSheet.Leave, parting.Words, parting.Losses,", "_decided = parting;", "again();", "ShellAdapters.Lifecycle.Stays);", "return false;");
        InOrder(Body(adapter, "private void Ask(AdapterSeat seat, string title"), "each thing under its heading", "Sheet(seat).Ask(title, words, Loss.Under(losses).SelectMany(part => part.Things.Select(loss => new QuestionSheet.Row(loss.Words,", "loss.SaveAs is { } document ? new(saveAs, () => SaveAs(document)) : loss.Copies ? new(ScriptField.CopyLabel, Copy) : null", ".Prepend(new(part.Heading, null))", "yes, left, stay);");
        // A file that is there: the question comes when the row is done, over the palette that says its refusal, or once nothing is open.
        InOrder(Body(adapter, "public void Execute("), "a row that asks", "services.Choose(command, argument", "FileDialogs.Ask(seat, command, question", "services.Run(command, argument, asked);", "Ran(services, command);"); InOrder(Body(adapter, "private void Ran("), "a row that asks", "Show(services", "if (services.Asks)", "Callable.From(AskFile).CallDeferred();"); InOrder(Body(adapter, "public void Step("), "a job that asks", "services.Settle();", "services.Asks && _seat?.Frame.OpenOverlay == null", "AskFile();");
        InOrder(Body(adapter, "private void AskFile()"), "the question about a file", "services.TakeQuestion() is { } file", ".Ask(QuestionSheet.Replace,", "file.Words", "QuestionSheet.ReplaceWord", "services.Replace(file,"); InOrder(Body(adapter, "public void Ask(string title"), "the answers", "Answer(new(stay,", "_answers.AddChild(Answer(yes, true));", "stays.GrabFocus();");
        // The end of the window asks nobody and decides nothing (P3-32), and one place asks the session for its exit.
        string ends = Body(shell, "private void CloseSession()"); InOrder(ends, "a quit of the shell's own", "EndKeys(library);", "library.CloseSession("); InOrder(Body(shell, "private void EndKeys(HostLibrary library)"), "the keys at a quit", "library.KeyDrain(_host)"); Check(!ends.Contains("Services", StringComparison.Ordinal) && Regex.Matches(services + shell + results + adapter, "\"app\\.exit\"").Count == 1, "the exit is asked for in another place");
        InOrder(Body(shell, "private void SendTurn("), "a key of the history or of a macro", "SessionRows.HostBinds(Magic600.Chrome.SessionRows.Undo, chord)", "SessionRows.HostBinds(Magic600.Chrome.SessionRows.Redo, chord)", "chord == Editor.EditorPanel.Key", "ShellAdapters.Services.Held() is { } held", "return;", ".KeyPost(");
        InOrder(Body(results, "private void AttachResults("), "the rows of the window", "ShellAdapters.Services.Follows(Gate, Losses);", "Prepare = ((ISessionHost)this).Prepare", "adapter.Attach(seat)"); InOrder(Body(adapter, "public void Follows("), "the guard", "gate.Guard = Held;");
        InOrder(Body(adapter, "ISessionHost.InvokeOn("), "a call for what the solver saw", "library.Act(_host, expect, row, args, out var job, out var ticket) != HostLibrary.Ok", "_answer = library.Answer(_host);", "ServiceAnswers.IsStale(_answer)", "return (false, 0, SessionGate.Changed);", "CommandReceipt.CommandOf(_answer)"); Check(adapter.Contains("string? ISessionHost.Answer => _answer;", StringComparison.Ordinal), "the gate does not get the answer");
        InOrder(Body(editor, "private void RunAtCaret()"), "a run at the cursor", "Held() is { } held", "return;", "SyncNow();", "Invoke("); InOrder(Body(editor, "private void Invoke(string row)"), "a macro's row", "Held() is { } held", "return;", "ShellAdapters.Services.Invoke(row)"); InOrder(Body(editor, "private void Check()"), "a check of the macro", "Held() is { } held", "return;", "SyncNow();", "_checks.Ask("); InOrder(Body(editor, "private void Activate()"), "an activation", "Held() is { } held", "return;", "Switch(_editor, ");
        foreach (string row in new[] { "private void Complete()", "private void Sync(string route = Typed)" }) Check(Body(editor, row).Contains("_unavailable != null", StringComparison.Ordinal), row + " reads a field that has no text to edit");
        // P3-25, P3-31: without the services the field is empty and takes nothing, and what was checked goes with its script.
        InOrder(Body(adapter, "public void Edits("), "a field without the services", "field?.Show(new ScriptView(field.Empty, SessionRows.NoSession, true, false));"); InOrder(Body(editor, "private void Show(ScriptView view)"), "another text in the field", "var (sets, anew) = view.Over(_code.Text);", "if (sets)", "_code.Text = view.Text;", "if (anew)", "_dirty = true;", "_code.ClearUndoHistory();", "_code.Editable = view.Unavailable == null;", "if (view.Other)", "_checked = null;", "_diagnostics.Clear();");
        InOrder(editor, "a change is not taken when it is made", "_code.TextChanged += ShellAdapters.Services.Typed;", "ShellAdapters.Services.Edits(new CodeText("); InOrder(Repo("renderer/shell/project/D02/ShellDocuments.cs"), "another tab", "tabs.Activated += id =>", "ShellAdapters.Services.Select(id) is { } why", "ShowActive(frame, set);");
    }

    // The window script d03-d-document-rows runs on a session with Jumble on. What its steps expect to read (renderer/shell/d03_d.py) is
    // what the rows say here.
    private static void K2P3TheRowsScriptSaysWhatTheSessionSays()
    {
        var host = new K2P3Host { Jumble = true }; string expected = Repo("renderer/shell/d03_d.py"); CommandRegistry registry = K2P3Registry.Value; var said = new List<string>(); using JsonDocument script = JsonDocument.Parse(Repo("renderer/shell/d02_scripts/d03-d-document-rows.json"));
        foreach (JsonElement step in script.RootElement.GetProperty("steps").EnumerateArray())
        {
            if (!step.TryGetProperty("command", out JsonElement row)) { foreach (ulong job in host.Feed.Jobs.Live.Select(live => live.Job).ToArray()) host.Finish(job); said.Add(host.Said.LastOrDefault() ?? ""); continue; }
            string? why = host.Run(row.GetString()!, step.TryGetProperty("argument", out JsonElement argument) ? argument.GetString() : null); string label = registry.Commands[row.GetString()!].Label + ": ";
            said.Add(why != null ? label + why : host.Said[^1].Replace("refused: ", label, StringComparison.Ordinal));
        }
        Sequence(said, new[] { "", "opened Untitled log 1", "Open document: `census.6cs` is not a file of an open folder", "Save document: never saved · use Save as", "Save document as: the destination names another kind of document", said[5], "compiled clean",
            "Close document: unsaved changes · save or discard before closing", "closed Untitled log 1" }, "what the rows say: " + string.Join(" | ", said));
        foreach (string line in said.Skip(1).Where((_, at) => at != 4)) Check(expected.Contains('"' + line.Split(": ", 2)[^1].Replace("·", "\\u00b7", StringComparison.Ordinal) + '"', StringComparison.Ordinal), "the script's expectation has not: " + line);
        Equal((host.Tabs, host.Leaves()), ("Session", ""), "the end of the script");
    }

    private static void K2P3TheHostIsCalledInOnePlace()
    {
        string[] calls = { "_library.Services(_host)", "_library.OpenFolder(_host", "_library.Documents(_host)", "_library.Document(_host", "_library.EditDocumentOn(_host", "_library.KeepTexts(_host", "_library.Views(_host)", "_library.JobResult(_host", "ibrary.Act(_host" };
        foreach (string file in Directory.EnumerateFiles(Path.Combine(Root, "renderer", "shell", "project"), "*.cs", SearchOption.AllDirectories).Where(file => !file.Contains(Path.DirectorySeparatorChar + "obj" + Path.DirectorySeparatorChar, StringComparison.Ordinal)))
        {
            string text = File.ReadAllText(file), name = Path.GetFileName(file); bool adapter = name == "ShellAdapters.Services.cs";
            foreach (string call in calls) Equal(Regex.Matches(text, Regex.Escape(call)).Count, adapter ? 1 : 0, name + " " + call);
            // The host says the active version itself when it takes a program.
            Check(!text.Contains("ibrary.ActiveModule(", StringComparison.Ordinal), name + " says a module's version beside m6h_set_program");
            if (name is not "HostLibrary.Services.cs" and not "ShellAdapters.Services.cs") Check(!Regex.IsMatch(text, "\"m6h_(services|open_folder|documents|document|edit_document_on|keep_texts|invoke_on|active_module|views)\""), name + " names an export of the services");
        }
        // P3-11: an edit has an answer of its own, and reads no other call's.
        string host = Repo("renderer/shell/project/ShellAdapters.Services.cs").Split("private sealed class ServiceHost")[1].Split("\n}\n")[0]; Equal(Regex.Matches(host, @"_library\.Answer\(").Count, 1, "the places that read an answer");
        Check(host.Contains("Done(\"m6h_edit_document_on\"", StringComparison.Ordinal), "m6h_edit_document_on reads an answer that it does not give");
        Check(!host.Split("Done(string call, int code)")[1].Split("\n        }\n")[0].Contains("_library.Answer(", StringComparison.Ordinal), "a call without an answer reads one");
        string activate = Repo("renderer/shell/project/Editor/EditorPanel.cs").Split("private void Activate()")[1].Split("\n    }\n")[0];
        int At(string call) { int at = activate.IndexOf(call, StringComparison.Ordinal); Check(at >= 0, "Activate has no " + call); return at; }
        Check(At("Switch(_editor, ") < At("Context.Host.SetProgram(") && At("Context.Host.SetProgram(") < At("ShellAdapters.Services.Activated();"), "the services are not read again after the host took the version");
    }

    // Item 1: the sample's store and compiler are made for the sample's set alone, and the sample keeps them.
    private static void K2P3NoSampleOutsideSampleMode()
    {
        string documents = Repo("renderer/shell/project/D02/ShellDocuments.cs"), sample = documents.Split("private static DocumentSet SampleSet(")[1].Split("\n    }\n")[0], rest = documents.Replace(sample, "", StringComparison.Ordinal);
        foreach (string word in new[] { "SampleDocuments.Store(", "new SampleDocumentCompiler(", "SampleDocuments.ExitInventory(" }) Check(sample.Contains(word, StringComparison.Ordinal) && !rest.Contains(word, StringComparison.Ordinal), word + " is made outside the sample's set");
        Check(!rest.Contains("new MemoryDocumentStore", StringComparison.Ordinal) && rest.Contains("demo != null ? SampleSet(frame, demo.States) : ShellAdapters.Services.Set;", StringComparison.Ordinal), "the window's documents are not the session's");
        DocumentSet set = SessionServices.Documents(); Equal(set.Open("census.6cs"), null, "a sample file is there"); set.New(DocumentKind.Log);
        try { set.CompileDocument(set.Active.Id); throw new Exception("a sample compiler answered"); } catch (InvalidOperationException) { }
    }

    // Must never happen: an app.exit written to a folder that could not confirm durability closes silently without warning.
    private static void K2P3UnconfirmedExitWarnsBeforeClosing()
    {
        const string unconfirmed = "written and read back, but this place can not confirm that it is durable";
        foreach (bool jumble in new[] { false, true })
        {
            var (host, box) = K2P3Script();
            host.Jumble = jumble;
            box.Type("typed");
            host.Change("receipt app.exit", receipt => receipt["document"]!["unconfirmed"] = unconfirmed);
            string shown = host.Leaves();
            Check(shown.Contains(ServiceAnswers.Unconfirmed, StringComparison.Ordinal),
                $"unconfirmed exit (jumble={jumble}) closed silently: '{shown}'");
            Equal(host.Decides(), "", $"solver decision after unconfirmed exit (jumble={jumble})");
        }
    }
}
