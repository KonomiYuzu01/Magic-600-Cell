using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Godot;
using LookLab.App.Live;
using Magic600.Chrome;
using Magic600.Shell.Editor;

namespace Magic600.Shell.D02;

internal static class ShellDocuments
{
    // The outside review's T-4 (8 December 2026): a reason on screen names no milestone and no clause. The rows wait
    // for LP4's document services and K2's wiring (ADR-D01.84); the screen says what is not here.
    private const string Waiting = "the document services are not in this build yet";
    private const string SampleModel = "600-cell-Full sample";
    private static readonly HashSet<string> Rows = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, DocumentBody> Bodies = new(StringComparer.Ordinal);
    // K2 P3: the document that each pane's body was made for, outside sample mode.
    private static readonly Dictionary<string, Document> Shown = new(StringComparer.Ordinal);
    // ADR-D03 D14: each log pane's view of its saved state. A pane keeps its view while it shows the same log at the
    // same bytes, so the scrub stays where it was put.
    private static readonly Dictionary<string, LogView> Views = new(StringComparer.Ordinal);
    private static DocumentSet? documents;
    private static DocumentRow? row;
    private static bool sampleOn;
    private static string? shownPane;
    private static (string Name, string? Binding) shownAs;
    private const string ChangedSinceExit = "sweep.6cs";
    // ADR-D03 D10 (ADR-D03.40): the import of a checked log, on sample data. K2: the live solve's import is the services'
    // (SessionServices), and this shows its bar. The row comes here only where the window has no solve, and waits.
    private const string ImportWaiting = "the import of a log into the session is not in this build yet";
    private static LogImport? imports;
    private static SolvingDemo? sampleDemo;
    private static ChromeFrame? owner;
    private static string? imported;
    // ADR-D03 D11 (ADR-D03.41): "Use this log's layout", on sample data; outside sample mode the row waits.
    // It waits for K2's LayoutRef that names a log's layout and its stored layout value (ADR-D03.41).
    private const string LayoutWaiting = "a log's stored layout is not in this build yet";
    // ADR-D03 D12 (ADR-D03.42): comparing two logs, on sample data; outside sample mode the row waits. The log
    // compared with the log shown (its document id) and the result, or null.
    // It waits for K2's replay of two logs (ADR-D03.42).
    private const string CompareWaiting = "the replay of two logs is not in this build yet";
    private const string TabDragInput = "log tab drag", CompareBoxInput = "compare box";
    private static string? compared;
    private static LogComparison? comparison;
    /// <summary>Runs a row for a control of a document's pane, with the user event that asked (ShellChrome sets it).</summary>
    internal static Action<string, string?, UserEvent?>? Run { get; set; }

    public static void Load(ChromeFrame frame, CommandRegistry registry, SampleMount? sample)
    {
        Rows.Clear();
        foreach (string id in registry.Order)
            if (DocumentSet.Handles(id)) Rows.Add(id);
        Bodies.Clear();
        Shown.Clear();
        Views.Clear();
        shownPane = null;
        sampleOn = sample != null;
        owner = frame;
        imported = null;
        compared = null;
        comparison = null;
        LogImport gate = imports = sampleOn ? new LogImport() : ShellAdapters.Services.Question;
        // The live solve's question outlives a frame that is built anew.
        gate.Asked -= AskImport;
        gate.Asked += AskImport;
        // ADR-D03 D4: in sample mode, picks, rail cells and the caret reach the inspector and the editor.
        if (sample != null) D03.SamplePicks.Mount(frame, sample);

        OrbitRail? rail = sample?.Solve.Rail;
        SolvingDemo? demo = sample?.Solve.Demo;
        sampleDemo = demo;
        // K2 P3: the session's own documents, which its services keep (ShellAdapters.Services.cs); the sample's in sample mode.
        var set = documents = demo != null ? SampleSet(frame, demo.States) : ShellAdapters.Services.Set;
        // ADR-D03 D3: compile problems go to the shared Problems tab (D03/RowsD.cs, DocumentProblems).
        D03.DocumentProblems.Report(set);

        var tabs = row = new DocumentRow(set, () => frame.Tokens, () => demo?.State, () => rail?.ByOrbitId ?? false)
            { Shows = demo != null ? null : document => document.Kind != DocumentKind.Session && (document.Pinned || document == set.Active) };
        tabs.Activated += id =>
        {
            // K2 P3: the session has the editor's text before another document is shown.
            if (sampleOn && !set.Activate(id)) return;
            if (!sampleOn && ShellAdapters.Services.Select(id) is { } why) frame.Say(why, true);
            ShowActive(frame, set);
        };
        // ADR-D03 D12: in sample mode a log's tab drags into a split of the pane of the log shown (C18's zones).
        if (demo != null)
            tabs.TabMade = (tab, document) =>
            {
                if (document.Kind == DocumentKind.Log && frame.PaneDrags) frame.PaneDrag.Follow(tab, PaneOf(document)!, () => TabDrag(frame, set, document));
            };
        frame.SetDocumentRow(tabs);
        frame.Rebuilt += tabs.Refresh;
        frame.Recoloured += tabs.Refresh;
        if (demo != null) demo.Changed += tabs.Refresh;
        if (rail != null) rail.OrderChanged += tabs.Refresh;
    }

    private static DocumentSet SampleSet(ChromeFrame frame, IReadOnlyList<SolvingState> states)
    {
        string folder = ProjectSettings.GlobalizePath("res://samples");
        var scripts = new Dictionary<string, string>
        {
            ["census.6cs"] = File.ReadAllText(Path.Combine(folder, "census.6cs")),
            ["sweep.6cs"] = File.ReadAllText(Path.Combine(folder, "sweep.6cs")),
        };
        // ADR-D03 D11: two sample logs carry a layout, one of this model and one of another model's identity.
        MemoryDocumentStore store = SampleDocuments.Store(SampleModel, states, scripts, LogLayout.Sample(frame.Workspaces));
        var compiler = new SampleDocumentCompiler(SampleModel, states);
        // ADR-D03 D3 (D03-E-13): in sample mode the documents come back by the model's restore, from the sample
        // session's exit inventory on the sample store; one file changed on disk since that exit.
        return DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, ChangedSinceExit), store, compiler);
    }

    /// <summary>K2 P3: the session's documents changed, by a row, a program or an answer (ServicesAdapter). A row of the
    /// solver's brings the document shown forward; any other change leaves the panes where they are, and only the pane of
    /// the document shown takes the new text.</summary>
    internal static void Refresh(bool forward)
    {
        if (sampleOn || documents is not { } set || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return;
        D03.DocumentProblems.Report(set);
        row?.Refresh();
        forward |= DropClosed(frame, set);
        if (forward || PaneOf(set.Active) != shownPane)
        {
            ShowActive(frame, set);
            return;
        }
        if (shownPane is not { } pane || !Bodies.TryGetValue(pane, out DocumentBody? body)) return;
        body.Show(set.Active, set.Problems());
        // The pane's head changes with the document's name and its chip only, not with each change of its text.
        if (shownAs != (set.Active.Name, set.Active.Binding)) ShowActive(frame, set);
    }

    // K2 P3: a document that was closed, and each one of an earlier session, takes its pane's body, its text and the frame's
    // registration with it, also when another document has its name now. A restored layout then shows the frame's empty pane.
    // So does the pane that a script had while its file had another text (PaneOf), once the solver chose. Whether the pane shown went.
    private static bool DropClosed(ChromeFrame frame, DocumentSet set)
    {
        bool went = false;
        foreach (string pane in Shown.Where(one => !set.Documents.Contains(one.Value) || PaneOf(one.Value) != one.Key).Select(one => one.Key).ToArray())
        {
            Shown.Remove(pane);
            Views.Remove(pane);
            went |= shownPane == pane;
            frame.RemovePane(pane);
            if (Bodies.Remove(pane, out DocumentBody? body)) body.QueueFree();
        }
        return went;
    }

    /// <summary>K2 gap package 11: a press on a row of Problems shows its document, and the editor goes to its line. A failure
    /// of the program has none.</summary>
    internal static void Open(Problem row)
    {
        if (sampleOn || documents is not { } set || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return;
        if (row.At is not { } at || !set.Documents.Contains(at.Of)) return;
        if (ShellAdapters.Services.Select(at.Of.Id) is { } why)
        {
            frame.Say(why, true);
            return;
        }
        ShowActive(frame, set);
        // A script that waits for a choice stands in a pane of its own.
        if (at.Of.DiskText == null) ShellAdapters.Editor.GoTo(row);
    }

    /// <summary>K2 C5 (ADR-D01.4 item 4): shows the open script that drew, at its line (<see cref="OwnView.Where"/>), or says why not.</summary>
    internal static string? Open(OwnDrawing drawing, string? pick)
    {
        if (sampleOn || documents is not { } set) return SessionRows.NoSession;
        Document[] scripts = set.Documents.Where(one => one.Kind == DocumentKind.Script).ToArray();
        string[] texts = scripts.Select(one => one.Text).ToArray();
        if (OwnView.Where(drawing, pick, texts) is not { } at) return OwnView.NotOpen(drawing, texts);
        Document of = scripts[at.Script];
        Open(new Problem(0, default, "", of.Name, at.Line, null, 1) { At = new TextPlace(of, of.Digest, at.Column, false, null) });
        return null;
    }

    internal static void Checked() => row?.Refresh();

    /// <summary>K2 P3: the open row's argument matches open documents only, so the searchable list opens with it.</summary>
    internal static void Search(string argument) => row?.ShowList(argument);

    public static bool Handles(string command) => Rows.Contains(command);

    internal static bool Recording => documents is { } set && set.Documents[0].Signature(null, false).Recording;

    public static string? Unavailable(string command, string? argument) =>
        sampleOn ? documents?.Unavailable(command, argument) : Waiting;

    public static void Execute(ChromeFrame frame, string command, string? argument)
    {
        if (documents is not { } set) return;
        // ADR-D03 D3 (D03-E-20): an argument that names no file but matches open documents opens the searchable list.
        if (command == "file.document.open" && row is { } tabs && set.Route(argument) == OpenRoute.List)
        {
            tabs.ShowList(argument!);
            return;
        }
        string line = set.Execute(command, argument);
        D03.DocumentProblems.Report(set);
        ShowActive(frame, set);
        frame.Say(line);
    }

    /// <summary>ADR-D03 D10: why the import row cannot run now, or null. Outside sample mode the services answer first.</summary>
    internal static string? ImportReason(string? argument) =>
        !sampleOn ? ImportWaiting : documents is { } set && imports is { } gate ? gate.Reason(set.Active, argument) : LogImport.NeedsLog;

    /// <summary>
    /// ADR-D03 D10: the import row on sample data. No argument asks on the log's pane; cancel closes the question;
    /// confirm, by the bar's press only, shows the log's saved state as the sample session's. The layout, the view
    /// and the preferences are not touched.
    /// </summary>
    internal static void Import(string? argument, UserEvent? asked)
    {
        if (!sampleOn || documents is not { } set || imports is not { } gate || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return;
        Document shown = set.Active;
        switch (LogImport.Word(argument))
        {
            case LogImport.CancelWord:
                if (gate.Close()) frame.Say(LogImport.CancelledLine(shown));
                break;
            case LogImport.ConfirmWord:
                if (gate.Confirm(shown, asked) is not { } facts) { frame.Say(LogImport.SolversOwn, true); break; }
                if (sampleDemo is { } demo) LogImport.Sample(demo, facts);
                imported = shown.Id;
                frame.Say(LogImport.ImportedLine(shown, facts));
                break;
            default:
                frame.Say(gate.Ask(shown));
                break;
        }
    }

    // The import's bar shows on the pane of the log that is asked about, and on no other.
    private static void ShowImport()
    {
        if (documents is not { } set || imports is not { } gate) return;
        foreach (KeyValuePair<string, DocumentBody> body in Bodies)
        {
            if (!GodotObject.IsInstanceValid(body.Value)) continue;
            bool asks = body.Key == "document:" + set.Active.Id && gate.AskingOf(set.Active);
            body.Value.AskImport(asks);
            // K2: on the live solve the bar says what the import will do.
            if (asks && gate.Line is { } line && body.Value.GetNode<ImportGateBar>(ImportGateBar.BarName).GetChild(0) is Label ask)
            {
                ask.AutowrapMode = TextServer.AutowrapMode.WordSmart;
                ask.Text = line;
            }
        }
    }

    // A question opened or closed. K2: the live solve's comes up on the log's pane, wherever it was asked for.
    private static void AskImport()
    {
        ShowImport();
        if (!sampleOn && imports?.Asking != null && shownPane is { } pane && owner is { } frame && GodotObject.IsInstanceValid(frame)) frame.Model.Bring(pane);
    }

    // K2: a script is shown by the live editor, whose pane is the layout's own. Sample mode, and a window whose editor did not open,
    // have a pane for each script. So has a script whose file has another text (K2 A-01): there the solver reads the two and chooses.
    private static string? PaneOf(Document document) => EditorPlace.PaneOf(document, !sampleOn && ShellAdapters.Editor.Here && document.DiskText == null);

    // ADR-D03 D14 (ADR-D01.82; D03-E-16): in sample mode the pane of a checked log is the view of its saved state,
    // with the scrub over its history. A log whose check did not pass, a script and the session have no view, and
    // outside sample mode a log's pane is its text, as it was. The view reads the log: the session is not touched.
    private static void ShowView(string pane, DocumentBody body, Document document)
    {
        LogView? view = !sampleOn ? null : Views.TryGetValue(pane, out LogView? kept) && kept.Shows(document) ? kept : LogView.Of(document);
        if (view != null) Views[pane] = view; else Views.Remove(pane);
        // ADR-D03 D16: the view is of the contents at exit, the version that was checked. While the pane shows the
        // file on disk the view's block is not shown; it keeps its place in the history.
        body.View(document.ShowsDisk ? null : view);
    }

    /// <summary>ADR-D03 D11: why "Use this log's layout" cannot run now, or null. Outside sample mode it waits for K2.</summary>
    internal static string? LayoutReason(string? argument) =>
        !sampleOn ? LayoutWaiting
        : documents is { } set && owner is { } frame && GodotObject.IsInstanceValid(frame) ? LogLayout.Reason(set.Active, frame.Model, PaneOf(set.Active), argument) : LogLayout.NeedsLog;

    /// <summary>
    /// ADR-D03 D11: the layout the log shown carries becomes the frame's arrangement, as one named step of the layout
    /// history; the log's pane stays. The log's view and preferences are not read, and the session is not touched.
    /// </summary>
    internal static void UseLayout()
    {
        if (!sampleOn || documents is not { } set || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return;
        Document shown = set.Active;
        if (LogLayout.Of(shown) is not { } value) return;
        bool applied = false;
        void Apply() => applied = LogLayout.Apply(frame.Model, value, PaneOf(shown));
        if (D03.RowsC.LayoutStep is { } step) step(LogLayout.StepName(shown), Apply); else Apply();
        if (applied) frame.Say(LogLayout.UsedLine(shown)); else frame.Say(frame.Model.Refusal ?? LogLayout.NoLayout, true);
    }

    // The window shows the document that is active: none of its panes comes or goes by the solver's hand.
    private static void ShowActive(ChromeFrame frame, DocumentSet set) => frame.Model.Itself(() => Show(frame, set));

    private static void Show(ChromeFrame frame, DocumentSet set)
    {
        Document document = set.Active;
        // ADR-D03 D10: a question about another log, or about other bytes of this one, closes.
        imports?.Shown(document);
        string? pane = PaneOf(document);
        // ADR-D03 D12: a comparison is of the log shown at the bytes both logs have: another document, or other
        // bytes, ends it.
        if (compared != null && (pane != shownPane || !StillCompared(set))) EndCompare(frame);
        if (shownPane is { } old && old != pane && old != EditorPlace.Pane && frame.Model.IsOpen(old)) frame.Model.Close(old);
        shownPane = pane;
        if (pane == null)
        {
            frame.Model.Activate(FrameModel.Pair);
            return;
        }
        shownAs = (document.Name, document.Binding);
        if (pane == EditorPlace.Pane)
        {
            // The editor has the text already (ScriptField); its pane only comes forward.
            frame.Model.Bring(pane);
            return;
        }
        DocumentBody body = BodyOf(pane);
        if (!sampleOn) Shown[pane] = document;
        body.Show(document, set.Problems());
        ShowView(pane, body, document);
        ShowImport();
        // A verified log opens as a free view bound to its saved state (ADR-D01.42, rev5); a log whose compile fails
        // carries no chip (rev6), and a script is an editor pane, no view of a state.
        // ADR-D03 D16: the chip is the checked version's; the file on disk shown in its place carries none.
        frame.AddPane(pane, document.Name, body, ViewBinding.Of(document.ShowsDisk ? null : document.Binding));
        frame.Model.Bring(pane);
    }

    private static DocumentBody BodyOf(string pane)
    {
        if (Bodies.TryGetValue(pane, out DocumentBody? body)) return body;
        body = new DocumentBody();
        body.ImportAnswered += word => Run?.Invoke(LogImport.Row, word, UserEvent.Click(LogImport.BarInput));
        // ADR-D03 D12: Close on the comparison's block runs the row with no argument.
        body.CompareClosed += () => Run?.Invoke(LogCompare.Row, null, UserEvent.Click(CompareBoxInput));
        // ADR-D03 D16: a button of the disk choice's bar runs the row with its word. On the live solve it names the pane's document.
        body.DiskChosen += word => Run?.Invoke(DiskChoice.Row, Shown.TryGetValue(pane, out Document? of) ? of.Id + ":" + word : word, UserEvent.Click(DiskChoice.BarInput));
        Bodies.Add(pane, body);
        return body;
    }

    // ADR-D03 D12: whether the result held is still of the log shown and the log compared, at the bytes they have.
    private static bool StillCompared(DocumentSet set) =>
        compared is { } id && comparison is { } result && set.Documents.FirstOrDefault(document => document.Id == id) is { } other && result.Of(set.Active, other);

    // Whether the two logs are side by side now: the comparison holds and both panes are open.
    private static bool Comparing(ChromeFrame frame, DocumentSet set) =>
        StillCompared(set) && PaneOf(set.Active) is { } pane && frame.Model.IsOpen(pane) && frame.Model.IsOpen("document:" + compared);

    /// <summary>ADR-D03 D12: why "Compare with log" cannot run now, or null. Outside sample mode it waits for K2.</summary>
    internal static string? CompareReason(string? argument)
    {
        if (!sampleOn) return CompareWaiting;
        if (documents is not { } set || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return LogCompare.NeedsLog;
        (DropZone zone, string? name) = LogCompare.Read(argument);
        // No name closes the comparison shown; with none shown the row needs the other log's name.
        if (name == null) return Comparing(frame, set) ? null : LogCompare.Reason(set.Active, null, zone);
        Document? other = Other(set, name);
        if (LogCompare.Reason(set.Active, other, zone) is { } why) return why;
        if (!Comparing(frame, set) || other!.Id != compared) return null;
        FrameModel probe = LayoutPreviews.CopyOf(frame.Model);
        LogCompare.Lay(probe, PaneOf(other)!, PaneOf(set.Active)!, zone);
        return probe.Plain() == frame.Model.Plain() ? LogCompare.Already : null;
    }

    /// <summary>
    /// ADR-D03 D12: the log named opens beside the log shown, at the edge named, as one named step of the layout
    /// history, and its pane shows the result of comparing the two. No argument closes the comparison. It reads the
    /// two logs: the session is not touched.
    /// </summary>
    internal static void Compare(string? argument)
    {
        if (!sampleOn || documents is not { } set || owner is not { } frame || !GodotObject.IsInstanceValid(frame)) return;
        (DropZone zone, string? name) = LogCompare.Read(argument);
        if (name == null)
        {
            if (EndCompare(frame)) frame.Say(LogCompare.Ended);
            return;
        }
        Document shown = set.Active;
        if (Other(set, name) is not { } other || LogCompare.Compare(shown, other) is not { } result) return;
        if (PaneOf(shown) is not { } beside || PaneOf(other) is not { } pane) return;
        DocumentBody body = BodyOf(pane);
        body.Show(other, set.Problems());
        ShowView(pane, body, other);
        frame.AddPane(pane, other.Name, body, ViewBinding.Of(other.Binding));
        string? before = compared is { } old && old != other.Id ? "document:" + old : null;
        bool dropped = false;
        void Apply() => frame.Model.Itself(() =>
        {
            // A log compared before gives its place to this one, in the same step.
            if (before != null && frame.Model.IsOpen(before)) frame.Model.Close(before);
            dropped = LogCompare.Lay(frame.Model, pane, beside, zone);
        });
        if (D03.RowsC.LayoutStep is { } step) step(LogCompare.StepName(shown, other), Apply); else Apply();
        if (!dropped)
        {
            frame.Say(frame.Model.Refusal ?? LogCompare.NeedsOther, true);
            return;
        }
        compared = other.Id;
        comparison = result;
        ShowCompare();
        frame.Say(result.Said);
    }

    // The comparison's block shows on the pane of the log compared, and on no other.
    private static void ShowCompare()
    {
        foreach (KeyValuePair<string, DocumentBody> body in Bodies)
            if (GodotObject.IsInstanceValid(body.Value)) body.Value.Compare(compared != null && body.Key == "document:" + compared ? comparison : null);
    }

    // Ends the comparison: the compared log's pane closes, as one named layout step, and its tab stays.
    private static bool EndCompare(ChromeFrame frame)
    {
        if (compared is not { } old) return false;
        compared = null;
        comparison = null;
        string pane = "document:" + old;
        if (frame.Model.IsOpen(pane))
        {
            void Close() => frame.Model.Itself(() => frame.Model.Close(pane));
            if (D03.RowsC.LayoutStep is { } step) step(LogCompare.EndStep, Close); else Close();
        }
        ShowCompare();
        return true;
    }

    // The rules of a log's tab dragged over the centre's panes: the drop is on the pane of the log shown, at an
    // edge, and it runs the row with the edge and the log, by the pointer's own release.
    private static PaneDragRules TabDrag(ChromeFrame frame, DocumentSet set, Document dragged)
    {
        string? Reason(string target, DropZone zone) => LogCompare.DropReason(set.Active, dragged, target == PaneOf(set.Active), zone);
        return new PaneDragRules(dragged.Name, Reason, (target, zone) =>
        {
            if (Reason(target, zone) is { } why)
            {
                frame.Say(why, true);
                return false;
            }
            // The row's argument is the name the solver reads; the handler takes the dragged document itself.
            draggedLog = dragged;
            try
            {
                Run?.Invoke(LogCompare.Row, LogCompare.EdgeWord(zone) + ":" + dragged.Name, UserEvent.Click(TabDragInput));
            }
            finally
            {
                draggedLog = null;
            }
            return compared == dragged.Id;
        });
    }

    // The outside review's B-4: two open logs may have one file name (the same name in two folders), and a name
    // finds the first of them. A dragged tab is its own document, so while its drop runs the row, the row's handler
    // takes that document for its name. A typed row names a log as before: its path first, then its id or name.
    private static Document? draggedLog;

    private static Document? Other(DocumentSet set, string name) =>
        draggedLog is { } dragged && set.Documents.Contains(dragged) && string.Equals(dragged.Name, name, StringComparison.OrdinalIgnoreCase)
            ? dragged : set.Named(name);

    public static void Dump(Utf8JsonWriter json)
    {
        json.WriteStartObject("documents");
        json.WriteBoolean("row", row != null && GodotObject.IsInstanceValid(row) && row.IsInsideTree());
        if (documents is { } set && row is { } tabs)
        {
            // The outside review's B-5: a dump names a document by DocumentSet.ScreenId, never by its path.
            json.WriteString("active", DocumentSet.ScreenId(set.Active.Id));
            json.WriteStartArray("tabs");
            foreach (Document document in set.Documents)
            {
                DocumentSignature signature = tabs.Signature(document);
                json.WriteStartObject();
                json.WriteString("id", DocumentSet.ScreenId(document.Id));
                json.WriteString("kind", document.Kind.ToString());
                json.WriteString("name", document.Name);
                json.WriteBoolean("dirty", document.Dirty);
                json.WriteBoolean("pinned", document.Pinned);
                json.WriteString("lamp", signature.Lamp?.ToString());
                json.WriteNumber("ticks", signature.Ticks?.Count ?? 0);
                json.WriteString("binding", document.Binding);
                json.WriteBoolean("readOnly", document.ReadOnly);
                json.WriteBoolean("recording", signature.Recording);
                json.WriteBoolean("diskChanged", document.DiskChanged);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteNumber("overflow", tabs.OverflowCount);
            // ADR-D03 D3: the searchable list, when it is open, and the documents it lists.
            json.WriteBoolean("list", tabs.ListOpen);
            json.WriteStartArray("list_rows");
            foreach (string name in tabs.ListOpen ? tabs.ListRows : Array.Empty<string>()) json.WriteStringValue(name);
            json.WriteEndArray();
            json.WriteStartArray("problems");
            foreach (DocumentProblem problem in set.Problems()) json.WriteStringValue(problem.Text);
            json.WriteEndArray();
            // ADR-D03 D10: the log the import asks about, whether its bar shows, and the log last imported.
            json.WriteString("import", imports?.Asking is { } asking ? DocumentSet.ScreenId(asking) : null);
            json.WriteBoolean("import_bar", Bodies.Values.Any(body => GodotObject.IsInstanceValid(body) && body.ImportAsked && body.IsVisibleInTree()));
            json.WriteString("imported", imported is { } taken ? DocumentSet.ScreenId(taken) : null);
            // ADR-D03 D12: the log compared with the log shown, whether its block shows, and the result's lines.
            bool comparing = owner is { } frame && GodotObject.IsInstanceValid(frame) && Comparing(frame, set);
            json.WriteString("compared", comparing && compared is { } other ? DocumentSet.ScreenId(other) : null);
            json.WriteBoolean("compare_box", Bodies.Values.Any(body => GodotObject.IsInstanceValid(body) && body.Compared && body.IsVisibleInTree()));
            json.WriteStartArray("compare");
            foreach (string line in comparing && comparison is { } result ? result.Lines : Array.Empty<string>()) json.WriteStringValue(line);
            json.WriteEndArray();
            // ADR-D03 D14: the view of the log shown, where its block shows: the scrub's position in the log's
            // history, whether that is the saved state, and the view's words.
            LogView? viewed = PaneOf(set.Active) is { } pane && Bodies.TryGetValue(pane, out DocumentBody? shown) && GodotObject.IsInstanceValid(shown) && shown.IsVisibleInTree()
                ? shown.Viewing : null;
            if (viewed == null) json.WriteNull("view");
            else
            {
                json.WriteStartObject("view");
                json.WriteString("log", viewed.Log);
                json.WriteNumber("position", viewed.Position);
                json.WriteNumber("count", viewed.Count);
                json.WriteBoolean("saved", viewed.AtSaved);
                json.WriteStartArray("lines");
                foreach (string line in viewed.Lines) json.WriteStringValue(line);
                json.WriteEndArray();
                json.WriteEndObject();
            }
            // ADR-D03 D16: the choice the pane of the document shown offers, where its bar shows: the document, the
            // version the pane shows, the bar's line, and the lengths of the two versions and of the pane's text.
            DocumentBody? choosing = set.Active.DiskText != null && PaneOf(set.Active) is { } diskPane && Bodies.TryGetValue(diskPane, out DocumentBody? offering) &&
                GodotObject.IsInstanceValid(offering) && offering.IsVisibleInTree() && offering.DiskOffered ? offering : null;
            if (choosing == null) json.WriteNull("disk");
            else
            {
                json.WriteStartObject("disk");
                json.WriteString("document", DocumentSet.ScreenId(set.Active.Id));
                json.WriteString("shows", set.Active.ShowsDisk ? DiskChoice.FileWord : DiskChoice.KeepWord);
                json.WriteString("line", choosing.DiskLine);
                json.WriteNumber("kept_chars", set.Active.Text.Length);
                json.WriteNumber("file_chars", set.Active.DiskText!.Length);
                json.WriteNumber("pane_chars", choosing.ShownText.Length);
                json.WriteEndObject();
            }
        }
        json.WriteEndObject();
    }
}
