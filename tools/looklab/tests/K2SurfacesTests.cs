using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;
using Magic600.Shell.Editor;

// K2 gap package 9a: one of four surfaces may stand in a second window. The rules are tools/looklab/app/Chrome/Model/Surfaces.cs, run here
// on the session's own documents (K2P3Host); the controls need Godot, so the window's own part is read from its source. The five "never" of
// the package are named at their tests. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SurfacesTests() => new Action[]
    {
        K2SurfacesTheLastCharacterComesHome, K2SurfacesARefusedTextComesHome, K2SurfacesTheBodyIsTheSameOne, K2SurfacesAFailureKeepsTheBody, K2SurfacesAReasonKeepsTheBody, K2SurfacesOneBodyInOnePlace,
        K2SurfacesTheOlderTextIsNeverShown, K2SurfacesARowOfThePuzzleIsRefused, K2SurfacesAKeyCountsWhereItWentDown, K2SurfacesTheMainWindowsKeysAreItsOwn,
        K2SurfacesTheCloseNamesATextOnce, K2SurfacesNobodyHearsOfWindows, K2SurfacesALateAnswerFindsItsPlace, K2SurfacesTheRowsHaveOneForm, K2SurfacesTheWindowsOwnPart,
    }.Select(run => (run.Method.Name, run));

    // A surface's one control. For the editor it is over the session's field (K2P3Box). Middle: what stands in the middle of an input method,
    // which the field's text does not have yet. Place: where it stands, or null outside every window; a control that a window took along is gone.
    private sealed class K2SurfacesBody : ISurfaceBody
    {
        private readonly Surfaces surfaces;
        private readonly string surface;
        private readonly (K2P3Host Host, K2P3Box Box)? of;
        public string Middle = "", Failing = "";
        public string? Place = "main";
        public readonly List<string> Did = new();
        public Action? During;
        public K2SurfacesBody(Surfaces surfaces, string surface, (K2P3Host, K2P3Box)? of = null) { (this.surfaces, this.surface, this.of) = (surfaces, surface, of); surfaces.Put(surface, this, surface == Surfaces.Editor ? "Editor" : null); }
        private void Do(string what) { Did.Add(what); if (Failing == what) throw new InvalidOperationException(surface + " cannot " + what); }
        public string? Stays;
        public string? Settle()
        {
            Do("settle"); Check(Place != "gone", "a control that is gone is asked for its text");
            if (of is { } text) { if (Middle.Length > 0) { text.Box.Type(text.Box.Text + Middle, false); Middle = ""; } text.Host.Services.Field.Read(); }
            Action? during = During; During = null; during?.Invoke(); return Stays;
        }
        public void Leave() { Do("leave"); Check(Place != "gone", "a control that is gone leaves"); Place = null; }
        public bool Home() { Do("home"); Check(Place == null, $"the {surface} goes home from {Place}"); if (Failing == "stay") return false; Place = "main"; return true; }
        public string Where => $"{Place} {surfaces.Of(surface)}";
    }

    // The second window: it frees what stands in it when it goes, as Godot does.
    private sealed class K2SurfacesWindow : ISecondWindow
    {
        private K2SurfacesBody? body;
        public string? Why;
        public bool Throws, Open;
        public int Fronts, Closes;
        public Action? During;
        public string? Take(string surface, ISurfaceBody of)
        {
            var taken = (K2SurfacesBody)of; Check(taken.Place == null, $"the {surface} is taken from {taken.Place}"); if (Throws) throw new InvalidOperationException("no window");
            if (Why != null) return Why;
            (body, Open, taken.Place) = (taken, true, "second"); Action? during = During; During = null; during?.Invoke(); return null;
        }
        public void Front() => Fronts++;
        public void Close() { Open = false; Closes++; if (body is { Place: "second" }) body.Place = "gone"; body = null; }
    }

    private static (Surfaces Surfaces, K2SurfacesWindow Window) K2SurfacesOf() { var window = new K2SurfacesWindow(); return (new Surfaces { Window = window }, window); }

    // The editor in the second window, with a script of a file, or with an untitled one.
    private static (K2P3Host Host, K2P3Box Box, Surfaces Surfaces, K2SurfacesWindow Window, K2SurfacesBody Body) K2SurfacesEditor(bool untitled = false)
    {
        var (host, box) = K2P3Script(); if (untitled) host.Run("file.document.new", "script");
        var (surfaces, window) = K2SurfacesOf(); var body = new K2SurfacesBody(surfaces, Surfaces.Editor, (host, box)); host.Services.Gather = surfaces.Settle;
        Equal(surfaces.Show(Surfaces.Editor), null, "the editor's way"); Equal((body.Where, window.Open), ("second Second", true), "the editor in the second window"); return (host, box, surfaces, window, body);
    }

    private static readonly SurfaceEnd[] K2SurfacesEnds = Enum.GetValues<SurfaceEnd>();

    // Never 1: the last character, which the field has not told of, and a text in the middle of an input method are in the session's document
    // before the control goes, whichever way the window ends, and on the way there too. An untitled document is one like every other.
    private static void K2SurfacesTheLastCharacterComesHome()
    {
        foreach (SurfaceEnd end in K2SurfacesEnds)
            foreach (bool untitled in new[] { false, true })
            {
                var (host, box, surfaces, window, body) = K2SurfacesEditor(untitled); string id = untitled ? "untitled-1" : "solves/a.6cs"; box.Type("typed", false); body.Middle = "語";
                surfaces.Home(end); Equal((host.Doc(id).Text, box.Text, body.Where, window.Open), ("typed語", "typed語", "main Main", false), $"{id}, {end}");
            }
        var (one, field) = K2P3Script(); var (way, _) = K2SurfacesOf(); var there = new K2SurfacesBody(way, Surfaces.Editor, (one, field)); field.Type("typed", false); there.Middle = "語";
        way.Show(Surfaces.Editor); Equal((one.Doc("solves/a.6cs").Text, there.Where), ("typed語", "second Second"), "on the way to the second window");
    }

    // Never 1: a text that the session refuses, also one that it refuses only on the way, comes home as it is, and the solver still decides on it.
    private static void K2SurfacesARefusedTextComesHome()
    {
        foreach (SurfaceEnd end in K2SurfacesEnds)
            foreach (bool late in new[] { false, true })
            {
                var (host, box, surfaces, _, body) = K2SurfacesEditor(); host.NoEdit = "the store is busy"; box.Type("typed", !late); if (late) body.Middle = "語"; string text = late ? "typed語" : "typed";
                surfaces.Home(end); Equal((box.Text, host.Services.Field.Kept?.Text, body.Where), (text, text, "main Main"), $"a refused text, {end}, late {late}");
                string? clipboard = null; host.Services.Field.Copy(copied => clipboard = copied); Equal(clipboard, text, "the copy of it");
            }
    }

    // Never 1: the control moves and is not made anew, so its caret, its selection, its place and its own undo go with it: no text is given to it.
    private static void K2SurfacesTheBodyIsTheSameOne()
    {
        var (host, box, surfaces, _, body) = K2SurfacesEditor(); box.Type("two"); box.Type("three"); string history = box.History; int others = box.Others;
        surfaces.Home(SurfaceEnd.Asked); surfaces.Show(Surfaces.Editor); surfaces.Home(SurfaceEnd.ScreenGone); Equal((box.History, box.Others), (history, others), "the text's own undo");
        Equal(box.Back(), true, "a step back at home"); Equal((box.Text, host.Doc("solves/a.6cs").Text), ("two", "two"), "the text after it");
        // Each way is read, left and stood in, in this order: the text first, the control last.
        Equal(string.Join(" ", body.Did), "settle leave settle leave home settle leave settle leave home", "the order of the ways");
    }

    // Never 1: whatever fails on a way, the control is never in a window that goes. Where it cannot come home, its window stays.
    private static void K2SurfacesAFailureKeepsTheBody()
    {
        foreach (string what in new[] { "refuses", "throws", "fails at once" })
        {
            var (host, box) = K2P3Script(); var (surfaces, window) = K2SurfacesOf(); var body = new K2SurfacesBody(surfaces, Surfaces.Editor, (host, box)); box.Type("typed", false);
            if (what == "refuses") window.Why = "there is no second screen"; if (what == "throws") window.Throws = true; if (what == "fails at once") window.During = () => surfaces.Home(SurfaceEnd.Failed);
            string? why = surfaces.Show(Surfaces.Editor); Equal((body.Where, host.Doc("solves/a.6cs").Text, window.Open), ("main Main", "typed", false), "a window that " + what);
            Equal(why, what == "refuses" ? "there is no second screen" : what == "throws" ? surfaces.NotMoved(Surfaces.Editor) : "Editor is back in the main window: the second one failed", "what is said of a window that " + what); window.Why = null; window.Throws = false; Equal((surfaces.Show(Surfaces.Editor), body.Where), (null, "second Second"), "the next way");
        }
        foreach (string failing in new[] { "settle", "leave", "home", "stay" })
        {
            var (_, _, surfaces, window, body) = K2SurfacesEditor(); body.Failing = failing; string? said = surfaces.Home(SurfaceEnd.Asked);
            if (failing == "settle") { Equal((body.Where, window.Open), ("main Main", false), "a text that cannot be read"); continue; }
            Equal((body.Where, window.Open, said), ("second Second", true, surfaces.NotMoved(Surfaces.Editor)), "a control that cannot " + failing); body.Failing = "";
            surfaces.Home(SurfaceEnd.Asked); Equal((body.Where, window.Open), ("main Main", false), "the second try after " + failing);
        }
        Safe.Reset();
    }

    // K0: a control that cannot tell of its text says why in a sentence. It stays where it stands, in either window, and so does what it would
    // have taken the place of; a window that goes for another reason than the solver's press brings it home all the same.
    private static void K2SurfacesAReasonKeepsTheBody()
    {
        const string why = "The claim is being written: finish its name first"; Safe.Reset();
        var (surfaces, window) = K2SurfacesOf(); var claim = new K2SurfacesBody(surfaces, Surfaces.Analysis); var help = new K2SurfacesBody(surfaces, Surfaces.Textbook);
        claim.Stays = why; Equal((surfaces.Show(Surfaces.Analysis), claim.Where, window.Open), (why, "main Main", false), "on the way there"); Equal(string.Join(" ", claim.Did), "settle", "what it was asked");
        surfaces.Show(Surfaces.Textbook); int ways = help.Did.Count; Equal((surfaces.Show(Surfaces.Analysis), help.Where, help.Did.Count, window.Open), (why, "second Second", ways, true), "what stands there goes home for nothing");
        claim.Stays = null; Equal(surfaces.Show(Surfaces.Analysis), null); claim.Stays = why; Equal((surfaces.Home(SurfaceEnd.Asked), claim.Where, window.Open), (why, "second Second", true), "on the way home");
        Equal((surfaces.Run(Surfaces.CloseRow, null), surfaces.Show(Surfaces.Textbook), claim.Where, help.Where), (why, why, "second Second", "main Main"), "another one takes its place");
        foreach (SurfaceEnd end in K2SurfacesEnds.Where(end => end != SurfaceEnd.Asked)) { surfaces.Home(end); Equal((claim.Where, window.Open), ("main Main", false), "a window that goes: " + end); claim.Stays = null; surfaces.Show(Surfaces.Analysis); claim.Stays = why; }
        // The screen of the window goes while it says so: it comes home.
        claim.During = () => surfaces.Home(SurfaceEnd.ScreenGone); Check(surfaces.Home(SurfaceEnd.Asked) is { } gone && gone != why, "nothing is said of the screen"); Equal((claim.Where, window.Open), ("main Main", false), "a screen that goes meanwhile");
        // In a unit the first reason counts, and every part tells of its text; a question about all texts moves nothing.
        var second = new K0Part(Parts.Box); var unit = new PartsTogether(new ISurfaceBody[] { claim, second }); Equal((unit.Settle(), second.Settled), (why, 1), "a unit"); surfaces.Settle(); Equal(claim.Where, "main Main"); Equal(Safe.Failures, 0, "a reason is a fault");
    }

    // Never 2: one surface at a time stands there, once, and a control that takes another's place meets it at home.
    private static void K2SurfacesOneBodyInOnePlace()
    {
        var (surfaces, window) = K2SurfacesOf(); var bodies = Surfaces.All.ToDictionary(one => one, one => new K2SurfacesBody(surfaces, one)); int told = 0; surfaces.Changed += () => told++;
        Sequence(Surfaces.All, Parts.Units.Select(unit => unit.Id), "the surfaces"); Sequence(Surfaces.All, new[] { "notebook", "claim", "history", "help" }, "the surfaces' names");
        foreach (string one in Surfaces.All)
        {
            Equal(surfaces.Show(one), null, one); Equal(string.Join(",", bodies.Where(body => body.Value.Place == "second").Select(body => body.Key)), one, "what stands in the second window"); Equal((surfaces.Second, surfaces.Of(one)), (one, SurfacePlace.Second), "where the model says it is");
            Check(bodies.All(body => body.Key == one || body.Value.Where == "main Main"), "another surface is not at home");
        }
        int ways = bodies[Surfaces.Textbook].Did.Count, before = told; Equal((surfaces.Show(Surfaces.Textbook), window.Fronts, bodies[Surfaces.Textbook].Did.Count, told), (null, 1, ways, before), "a surface that is there already"); Equal((window.Closes, told), (0, 4), "the window closed between two surfaces, or a way was not told");
        // A frame that is built anew brings new controls.
        var next = new K2SurfacesBody(surfaces, Surfaces.Textbook); Equal((bodies[Surfaces.Textbook].Place, next.Where, window.Open), ("main", "main Main", false), "a control that takes the place of another"); surfaces.Show(Surfaces.Textbook); Equal(next.Place, "second", "the new control's way");
        surfaces.Put(Surfaces.Textbook, null); Equal((next.Place, surfaces.Second, surfaces.Show(Surfaces.Textbook)), ("main", null, surfaces.NotOpen(Surfaces.Textbook)), "a control that is no more");
    }

    // Never 2: the editor in the second window is the session's one field. A change from elsewhere, a save and another script show there, and
    // nothing in the main window has a text of it.
    private static void K2SurfacesTheOlderTextIsNeverShown()
    {
        var (host, box, surfaces, _, _) = K2SurfacesEditor(); host.Put("solves/a.6cs", "another's"); Equal(box.Text, "another's", "a change from elsewhere"); host.Opened("b.6cs", "b"); Equal(box.Text, "b", "another script"); box.Type("b typed"); host.Show("solves/a.6cs"); host.Show("solves/b.6cs"); Equal((box.Text, host.Doc("solves/b.6cs").Text), ("b typed", "b typed"), "the script again");
        Sequence(host.Set.Documents.Where(one => one.Kind == DocumentKind.Script).Select(one => EditorPlace.PaneOf(one, true)).Distinct(), new[] { EditorPlace.Pane }, "a script has a pane of its own in the main window"); surfaces.Home(SurfaceEnd.Closing); Equal(box.Text, "b typed", "the text at home");
    }

    // Never 3: from the second window a row runs only where it edits, reads, chooses or saves. Every other one of the table, also one that is
    // added later, is refused there with what to do instead, and at home nothing changes.
    private static void K2SurfacesARowOfThePuzzleIsRefused()
    {
        var (surfaces, _) = K2SurfacesOf(); foreach (string one in Surfaces.All) new K2SurfacesBody(surfaces, one);
        string[] rows = K2P3Registry.Value.Order.Concat(new[] { "history.show", "history.entry.toggle", "learn.card.open", "learn.level.try", "research.run.declare", "research.run.start", "tool.mine.shown", "a.row.of.tomorrow" }).Distinct().ToArray(); Check(rows.Length > 200, "the table");
        foreach (string row in rows) Equal(surfaces.Refuses(Surfaces.Editor, row), null, "at home: " + row);
        string[] runs = { "file.document.save", "file.document.save_as", "file.document.open", "file.document.new", "file.box.set", "work.surface.show", "work.surface.close", "session.history", "history.show", "history.entry.toggle", "learn.card.open", "list.row.copy", "object.inspect", "research.archive.inventory", "research.claims", "research.claim.make", "research.claim.edit", "research.runs", "research.obligations", "research.record.read", "research.run.declare", "research.bundle.export", "research.obligation.export" };
        foreach (string one in Surfaces.All)
        {
            surfaces.Show(one); Sequence(rows.Where(row => surfaces.Refuses(one, row) == null).OrderBy(row => row, StringComparer.Ordinal), runs.Where(rows.Contains).OrderBy(row => row, StringComparer.Ordinal), $"what runs from the {one} in the second window: " + string.Join(" ", rows.Where(row => surfaces.Refuses(one, row) == null)));
            Check(rows.Where(row => !runs.Contains(row)).All(row => surfaces.Refuses(one, row) == Surfaces.MainOnly), "a refusal without what to do instead"); Equal(surfaces.Refuses(Surfaces.All.First(other => other != one), "session.undo"), null, "a surface that is at home");
        }
        foreach (string row in new[] { "session.undo", "session.redo", "desk.undo", "desk.redo", "session.rollback", "operation.execute", "operation.preview", "operation.check", "file.document.compile", "session.new", "tool.mine.shown", "learn.level.try", "workspace.set" }) Equal(surfaces.Refuses(Surfaces.Textbook, row), Surfaces.MainOnly, row);
        foreach (string row in runs) Check(!SessionGate.Takes(row) && !SessionRows.Handles(row), "a row of the puzzle runs: " + row);
        // A name for a record of the research is an edit of it, though its row is the workspace's.
        surfaces.Show(Surfaces.Analysis); Equal((surfaces.Refuses(Surfaces.Analysis, ResearchRows.Name, ResearchRows.NamesRecord + ":research.record/one=first"), surfaces.Refuses(Surfaces.Analysis, ResearchRows.Name, "layout:solve")), (ResearchRows.ParseName(ResearchRows.NamesRecord + ":research.record/one=first") == null ? Surfaces.MainOnly : null, Surfaces.MainOnly), "a record's name");
    }

    // Never 3: a key belongs to the window in which it went down. Its repeats and its release in the other one are nobody's, there and back.
    private static void K2SurfacesAKeyCountsWhereItWentDown()
    {
        var keys = new HeldInput(); const long enter = 13, a = 65;
        Check(!keys.Counts(enter, true, true) && !keys.Counts(enter, true, true) && !keys.Counts(enter, false, false), "a key that went down in the main window writes in the second one"); Check(keys.Counts(enter, true, false) && keys.Counts(enter, true, true) && keys.Counts(enter, false, false), "the next press of it");
        Check(keys.Counts(a, true, false), "a letter"); keys.LetGo(); Check(!keys.Counts(a, true, true) && !keys.Counts(a, false, false) && keys.Counts(a, true, false), "a key that was held while the focus was away");
        foreach (var (down, now, acts) in new[] { (SurfacePlace.Main, SurfacePlace.Main, true), (SurfacePlace.Main, SurfacePlace.Second, false), (SurfacePlace.Second, SurfacePlace.Main, false), (SurfacePlace.Second, SurfacePlace.Second, false) }) Equal(Surfaces.Acts(down, now), acts, $"the commit key, down in {down}, now in {now}");
    }

    // Never 3: while the editor stands in the second window with the caret in it, the main window's keys are the puzzle's, and at home the text's.
    private static void K2SurfacesTheMainWindowsKeysAreItsOwn()
    {
        var (surfaces, window) = K2SurfacesOf(); var body = new K2SurfacesBody(surfaces, Surfaces.Editor); var typing = new List<bool>(); surfaces.Changed += () => typing.Add(surfaces.Typing(Surfaces.Editor, true));
        Equal((surfaces.Typing(Surfaces.Editor, true), surfaces.Typing(Surfaces.Editor, false)), (true, false), "at home"); bool? during = null; window.During = () => during = surfaces.Typing(Surfaces.Editor, true); surfaces.Show(Surfaces.Editor);
        Equal((during, surfaces.Typing(Surfaces.Editor, true)), (false, false), "in the second window, and while it opens"); surfaces.Home(SurfaceEnd.Asked); Equal(surfaces.Typing(Surfaces.Editor, true), true, "at home again"); Sequence(typing, new[] { false, true }, "each way is told, once it is done");
    }

    // Never 4: the close asks about each text once, also about one that stands in the second window in the middle of an input method, and says
    // the same whether the window went first or not.
    private static void K2SurfacesTheCloseNamesATextOnce()
    {
        const string refused = "a.6cs: the text that the session did not take [copy]";
        foreach (bool home in new[] { false, true })
        {
            var (host, box, surfaces, _, body) = K2SurfacesEditor(); box.Type("typed", false); body.Middle = "語"; if (home) surfaces.Home(SurfaceEnd.Closing); Equal((host.Leaves(), host.Own), ("", "the session\nsolves/a.6cs* typed語"), $"the close, home first {home}");
            (host, box, surfaces, _, body) = K2SurfacesEditor(); host.NoEdit = "the store is busy"; box.Type("typed", false); body.Middle = "語"; if (home) surfaces.Home(SurfaceEnd.Closing); Equal((host.Leaves(), box.Text), (refused, "typed語"), $"a refused text, home first {home}"); if (!home) surfaces.Home(SurfaceEnd.Closing); Equal((host.Decides(), host.Leaves()), ("", refused), "the solver's word, and a close after it");
            // A switch of the solve asks for the texts too (SolveTexts).
            (host, box, surfaces, _, body) = K2SurfacesEditor(true); body.Middle = "語"; if (home) surfaces.Home(SurfaceEnd.Asked); Equal(string.Join(",", new SolveTexts(host.Services).Read().Unsaved.Select(one => one.Id + " " + one.Text)), "untitled-1 語", $"the question of a switch, home first {home}");
        }
    }

    // Never 5: a way says nothing to the host but the text that was typed: no row, no record, no word of a window.
    private static void K2SurfacesNobodyHearsOfWindows()
    {
        var (host, box, surfaces, _, body) = K2SurfacesEditor(); string picture = host.Picture; int calls = host.Calls.Count, sent = host.Sent.Count;
        foreach (SurfaceEnd end in K2SurfacesEnds) { Equal(surfaces.Run(Surfaces.CloseRow, null), null); surfaces.Run(Surfaces.ShowRow, "editor"); surfaces.Home(end); surfaces.Show(Surfaces.Editor); }
        Equal((host.Picture, host.Calls.Count, host.Sent.Count), (picture, calls, sent), "a way without a new text"); Check(body.Did.Count(one => one == "settle") >= 4 * K2SurfacesEnds.Length, "no way was gone"); box.Type("typed", false); surfaces.Home(SurfaceEnd.Asked); Sequence(host.Calls.Skip(calls), new[] { "edit solves/a.6cs" }, "a way with one"); Equal(host.Sent.Count, sent, "a row was sent");
        foreach (string row in new[] { Surfaces.ShowRow, Surfaces.CloseRow }) Check(!SessionRows.Handles(row) && !SessionGate.Takes(row) && !SessionServices.Handles(row), "the session gets " + row);
    }

    // Item 4: an answer that comes on the way, or after it, meets the surface where it is then, and nothing that has gone.
    private static void K2SurfacesALateAnswerFindsItsPlace()
    {
        // A key on its way opens another solve inside the edit that a way sends: the second window is not opened for it, or closes after it.
        foreach (bool there in new[] { false, true })
        {
            var (host, box) = K2P3Script(); var (surfaces, window) = K2SurfacesOf(); var body = new K2SurfacesBody(surfaces, Surfaces.Editor, (host, box)); if (there) surfaces.Show(Surfaces.Editor); box.Type("typed", false);
            body.During = () => { host.Switch("s2"); surfaces.Home(SurfaceEnd.OtherSolve); }; string? why = there ? surfaces.Home(SurfaceEnd.Asked) : surfaces.Show(Surfaces.Editor); Equal((body.Where, window.Open), ("main Main", false), $"another solve on the way, there {there}"); if (!there) Equal(why, SessionRows.OtherSession, "why nothing moved"); Equal(body.Did.Count(one => one == "home"), there ? 1 : 0, "it came home twice"); Equal(surfaces.Show(Surfaces.Editor), null, "the way in the next solve");
        }
        // What the library found in the text is shown wherever the text is now; the text of a document that has gone gets nothing.
        var (one, field, moved, second, control) = K2SurfacesEditor(); var reads = new K2EditorReads(); TextAsk ask = K2EditorText("one"); reads.Checks.Ask(ask); reads.Began(); moved.Home(SurfaceEnd.Failed); reads.Go(9); reads.Idle(); Equal((reads.Checks.Take(ask).Count, control.Place), (1, "main"), "an answer after the way");
        moved.Show(Surfaces.Editor); one.Run("file.document.close", null); Equal((field.Text, field.Editable, one.Services.Field.Shows, control.Place), ("", false, null, "second"), "a document that was closed meanwhile"); int fronts = second.Fronts; moved.Front(Surfaces.Editor); moved.Front(Surfaces.History); Equal(second.Fronts, fronts + 1, "the window of the surface that an answer is for comes forward");
    }

    // Item 5: the form of the two rows, and why one cannot run.
    private static void K2SurfacesTheRowsHaveOneForm()
    {
        var (surfaces, window) = K2SurfacesOf(); var body = new K2SurfacesBody(surfaces, Surfaces.Editor); foreach (string row in new[] { Surfaces.ShowRow, Surfaces.CloseRow }) { Check(Surfaces.Handles(row) && K2P3Registry.Value.Commands.ContainsKey(row), row); foreach (string wrong in new[] { "", "global", "editor history" }) if (row == Surfaces.ShowRow || wrong != "") Equal(surfaces.Why(row, wrong), Surfaces.NeedsName, $"{row} {wrong}"); }
        Check(!Surfaces.Handles("view.open") && Surfaces.NeedsName.Split(' ', ',').Intersect(Surfaces.All).Count() == 4, "the names"); Equal((surfaces.Why(Surfaces.ShowRow, "editor"), surfaces.Why(Surfaces.ShowRow, "history")), (null, "History is not open here"), "what can be shown"); Equal((surfaces.Why(Surfaces.CloseRow, "editor"), surfaces.Why(Surfaces.CloseRow, null)), (surfaces.IsMain(Surfaces.Editor), Surfaces.NeedsName), "what can be closed");
        Equal((surfaces.Run(Surfaces.ShowRow, "editor"), body.Place), (null, "second"), "shown"); Equal((surfaces.Why(Surfaces.CloseRow, "editor"), surfaces.Why(Surfaces.CloseRow, null), surfaces.Why(Surfaces.ShowRow, "editor")), (null, null, null), "while it is there"); Equal((surfaces.Run(Surfaces.CloseRow, null), body.Place), (null, "main"), "closed");
        surfaces.Show(Surfaces.Editor); Check(surfaces.Home(SurfaceEnd.ScreenGone) is { } gone && gone.Contains("Editor", StringComparison.Ordinal) && gone.Contains("screen", StringComparison.Ordinal), "a screen that is gone is not said"); surfaces.Show(Surfaces.Editor); Check(surfaces.Home(SurfaceEnd.Failed) is { Length: > 0 }, "a failure is not said"); surfaces.Show(Surfaces.Editor); Equal((surfaces.Home(SurfaceEnd.Closing), surfaces.Home(SurfaceEnd.Asked)), (null, null), "what needs no word");
        // The names of today, those from before, and a part that leaves with another one.
        foreach (var (name, surface) in new[] { ("notebook", Surfaces.Editor), ("editor", Surfaces.Editor), ("box", Surfaces.Editor), ("claim", Surfaces.Analysis), ("analysis", Surfaces.Analysis), ("history", Surfaces.History), ("help", Surfaces.Textbook), ("textbook", Surfaces.Textbook), ("timeline", null), ("commit", null), ("Editor", null) }) Equal(Surfaces.Named(name), surface, name);
        Check(surfaces.Body == null, "nothing is away, and something has the keys there"); foreach (string name in new[] { "notebook", "editor", "box" }) { Equal((surfaces.Run(Surfaces.ShowRow, name), surfaces.Second), (null, Surfaces.Editor), name); Check(surfaces.Body != null && surfaces.Refuses(Surfaces.Editor, "desk.undo") != null, "what is away is not told"); Equal((surfaces.Run(Surfaces.CloseRow, name), surfaces.Second), (null, null), name + " back"); }
        bool taken = true; try { surfaces.Put(Parts.Global, body); } catch (ArgumentException) { taken = false; } Check(!taken, "a view may leave the main window");
        // Who has a text in a part that never leaves is asked for it too, and the words for a surface are those of the main window.
        int asked = 0; surfaces.Settling += () => asked++; surfaces.Settle(); Equal(asked, 1, "a text of a part that never leaves"); Equal((surfaces.Label(Surfaces.Editor), surfaces.Label(Surfaces.Analysis), surfaces.Label(Surfaces.Textbook)), ("Editor", "Research", "Help"), "the names"); surfaces.Put(Surfaces.Editor, body); Equal(surfaces.Label(Surfaces.Editor), "Notebook", "the name of the part");
        surfaces.Window = null; Equal((surfaces.Why(Surfaces.ShowRow, "editor"), surfaces.Show(Surfaces.Editor), body.Place), (Surfaces.NoWindow, Surfaces.NoWindow, "main"), "without a second window"); Equal(window.Open, false);
    }

    // The part of the window that needs Godot, read from its source.
    private static void K2SurfacesTheWindowsOwnPart()
    {
        static string Body(string text, string head) => text.Split(head).ElementAtOrDefault(1)?.Split("\n    }\n")[0] ?? throw new Exception("no " + head);
        static void InOrder(string body, string what, params string[] words) { int at = 0; foreach (string word in words) { int next = body.IndexOf(word, at, StringComparison.Ordinal); Check(next >= 0, $"{what}: no \"{word}\" in its place"); at = next + word.Length; } }
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Editor.cs"), services = Repo("renderer/shell/project/ShellAdapters.Services.cs"), session = Repo("renderer/shell/project/SessionServices.cs"), seat = Read("app/Chrome/Ui/LeavingSeat.cs");
        // Never 1: the text in the middle of an input method first, then the session; and a control that leaves by any other way tells of its text too.
        InOrder(Body(seat, "public string? Settle()"), "a surface's text", "HasImeText()", "ApplyIme();", "tells?.Invoke();", "part?.Settle();"); InOrder(panel, "a field that leaves the window", "_code.TreeExiting +=", "ShellAdapters.Services.Typed();");
        InOrder(Body(seat, "public void Leave()"), "the selection goes along", "keep = new PartKeep(", "Detach(Held)"); InOrder(Body(seat, "public bool Stand("), "the selection comes along", "AddChild(Held)", "keep?.Back(into)"); InOrder(Body(panel, "public void Dispose()"), "the end of the core", "ShellAdapters.Surfaces.Put(Surfaces.Editor, null);", "ShellAdapters.Services.Edits(null);");
        // Never 2: the frame has the surface's seat, and never the body itself, so that a rebuild leaves the second window alone.
        InOrder(Body(adapter, "public Control Content("), "what the frame gets", "return ShellAdapters.Seat(Surfaces.Editor, \"Editor\", panel.Body, ShellAdapters.Services.Typed);"); Check(!Regex.IsMatch(Body(adapter, "public Control Content("), @"return panel\.Body"), "the frame gets the body");
        // Never 3: the panel's own entries, its two keys and its buttons ask first, and the host hears of the text's focus at home only.
        InOrder(Body(panel, "private string? Held()"), "the panel's entries", "ShellAdapters.Surfaces.Refuses(Surfaces.Editor"); InOrder(Body(panel, "private void Focus(bool text)"), "the host's focus", "_focused = text;", "TextFocused ? HostLibrary.FocusEditor : HostLibrary.FocusPuzzle"); Check(Regex.IsMatch(panel, @"public bool TextFocused =>\s*ShellAdapters\.Surfaces\.Typing\(Surfaces\.Editor, _focused\)"), "the main window leaves its keys to the second one's text");
        string commit = adapter.Split("partial class EditorCommitKey").ElementAtOrDefault(1)?.Split("\n}\n")[0] ?? ""; InOrder(commit, "the commit key", "SetInputAsHandled();", "Surfaces.Acts(", "Take?.Invoke("); Equal(Regex.Matches(commit, @"Take\?\.Invoke\(").Count, 1, "a second way to the commit"); InOrder(adapter, "the editor's buttons", "ShellAdapters.Surfaces.Refuses(Surfaces.Editor, row) is { } why", "return;", "run();", "Press(NewRow, ", "Press(OpenRow, ");
        string keys = Repo("renderer/shell/project/SurfaceKeys.cs").Split("partial class SurfaceWindowKeys").ElementAtOrDefault(1)?.Split("\n}\n")[0] ?? ""; InOrder(keys, "the second window's keys", "_Input(", "_keys.Counts(", "SetInputAsHandled();", "_UnhandledKeyInput(", "SetInputAsHandled();", "Refuses(surface, row.Command", "return;", "Run?.Invoke(");
        // Never 4: both questions about all texts gather them first.
        Check(services.Contains("Gather = ShellAdapters.Surfaces.Settle", StringComparison.Ordinal), "nobody gathers the texts"); InOrder(Body(session, "public Parting Leave("), "the close", "Give();", "Refresh(true);"); InOrder(Body(session, "public void Give()"), "every text", "Gather?.Invoke();", "ReadTexts();", "Unsent.Go();"); InOrder(Body(session, "public void Look()"), "a question", "Gather?.Invoke();", "_host.Prepare();");
        // Never 5: neither the host nor a log is told of a window.
        Check(!Regex.IsMatch(adapter + seat + Repo("tools/looklab/app/Chrome/Model/Surfaces.cs"), @"EventLog|\.Send\(|Invoke(?:On)?\([^)]*Host|File\.(?:Write|Append|Open|Create)|OverlaySession"), "a surface's way is written down");
    }
}
