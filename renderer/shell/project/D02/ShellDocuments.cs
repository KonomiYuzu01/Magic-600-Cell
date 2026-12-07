using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using Godot;
using LookLab.App.Live;
using Magic600.Chrome;

namespace Magic600.Shell.D02;

internal static class ShellDocuments
{
    private const string Waiting = "waits for LP4's document services and K2's wiring (ADR-D01.84)";
    private const string SampleModel = "600-cell-Full sample";
    private static readonly HashSet<string> Rows = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, DocumentBody> Bodies = new(StringComparer.Ordinal);
    private static DocumentSet? documents;
    private static DocumentRow? row;
    private static bool sampleOn;
    private static string? shownPane;
    private const string ChangedSinceExit = "sweep.6cs";
    // ADR-D03 D10 (ADR-D03.40): the import of a checked log, on sample data; outside sample mode the row waits.
    private const string ImportWaiting = "waits for K2's import commit, its recovery checkpoint and its undo journal (ADR-D01.82)";
    private static LogImport? imports;
    private static SolvingDemo? sampleDemo;
    private static ChromeFrame? owner;
    private static string? imported;
    // ADR-D03 D11 (ADR-D03.41): "Use this log's layout", on sample data; outside sample mode the row waits.
    private const string LayoutWaiting = "waits for K2's LayoutRef that names a log's layout and its stored layout value (ADR-D03.41)";
    /// <summary>Runs a row for a control of a document's pane, with the user event that asked (ShellChrome sets it).</summary>
    internal static Action<string, string?, UserEvent?>? Run { get; set; }

    public static void Load(ChromeFrame frame, CommandRegistry registry, SampleMount? sample)
    {
        Rows.Clear();
        foreach (string id in registry.Order)
            if (DocumentSet.Handles(id)) Rows.Add(id);
        Bodies.Clear();
        shownPane = null;
        sampleOn = sample != null;
        owner = frame;
        imported = null;
        LogImport gate = imports = new LogImport();
        gate.Asked += ShowImport;
        // ADR-D03 D3: compile problems go to the shared Problems tab (D03/RowsD.cs, DocumentProblems).
        D03.DocumentProblems.Mount(sample?.Inspect.Feedback);
        // ADR-D03 D4: in sample mode, picks, rail cells and the caret reach the inspector and the editor.
        if (sample != null) D03.SamplePicks.Mount(frame, sample);

        OrbitRail? rail = sample?.Solve.Rail;
        SolvingDemo? demo = sample?.Solve.Demo;
        sampleDemo = demo;
        IReadOnlyList<SolvingState> states = demo?.States ?? Array.Empty<SolvingState>();
        var store = new MemoryDocumentStore();
        if (demo != null)
        {
            string folder = ProjectSettings.GlobalizePath("res://samples");
            var scripts = new Dictionary<string, string>
            {
                ["census.6cs"] = File.ReadAllText(Path.Combine(folder, "census.6cs")),
                ["sweep.6cs"] = File.ReadAllText(Path.Combine(folder, "sweep.6cs")),
            };
            // ADR-D03 D11: two sample logs carry a layout, one of this model and one of another model's identity.
            store = SampleDocuments.Store(SampleModel, states, scripts, LogLayout.Sample(frame.Workspaces));
        }
        var compiler = new SampleDocumentCompiler(SampleModel, states);
        // ADR-D03 D3 (D03-E-13): in sample mode the documents come back by the model's restore, from the sample
        // session's exit inventory on the sample store; one file changed on disk since that exit.
        var set = documents = demo != null
            ? DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, ChangedSinceExit), store, compiler)
            : new DocumentSet(store, compiler);
        D03.DocumentProblems.Report(set);

        var tabs = row = new DocumentRow(set, () => frame.Tokens, () => demo?.State, () => rail?.ByOrbitId ?? false);
        tabs.Activated += id => { if (set.Activate(id)) ShowActive(frame, set); };
        frame.SetDocumentRow(tabs);
        frame.Rebuilt += tabs.Refresh;
        frame.Recoloured += tabs.Refresh;
        if (demo != null) demo.Changed += tabs.Refresh;
        if (rail != null) rail.OrderChanged += tabs.Refresh;
    }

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

    /// <summary>ADR-D03 D10: why the import row cannot run now, or null. Outside sample mode it waits for K2.</summary>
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
            if (GodotObject.IsInstanceValid(body.Value)) body.Value.AskImport(body.Key == "document:" + set.Active.Id && gate.AskingOf(set.Active));
    }

    private static string? PaneOf(Document document) => document.Kind == DocumentKind.Session ? null : "document:" + document.Id;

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

    private static void ShowActive(ChromeFrame frame, DocumentSet set)
    {
        Document document = set.Active;
        // ADR-D03 D10: a question about another log, or about other bytes of this one, closes.
        imports?.Shown(document);
        string? pane = PaneOf(document);
        if (shownPane is { } old && old != pane && frame.Model.IsOpen(old)) frame.Model.Close(old);
        shownPane = pane;
        if (pane == null)
        {
            frame.Model.Activate(FrameModel.Pair);
            return;
        }
        if (!Bodies.TryGetValue(pane, out DocumentBody? body))
        {
            body = new DocumentBody();
            body.ImportAnswered += word => Run?.Invoke(LogImport.Row, word, UserEvent.Click(LogImport.BarInput));
            Bodies.Add(pane, body);
        }
        body.Show(document, set.Problems());
        ShowImport();
        // A verified log opens as a free view bound to its saved state (ADR-D01.42, rev5); a log whose compile fails
        // carries no chip (rev6), and a script is an editor pane, no view of a state.
        frame.AddPane(pane, document.Name, body, ViewBinding.Of(document.Binding));
        if (!frame.Model.IsOpen(pane)) frame.Model.Drop(pane, FrameModel.Pair, DropZone.Right);
        else frame.Model.Activate(pane);
    }

    public static void Dump(Utf8JsonWriter json)
    {
        json.WriteStartObject("documents");
        json.WriteBoolean("row", row != null && GodotObject.IsInstanceValid(row) && row.IsInsideTree());
        if (documents is { } set && row is { } tabs)
        {
            json.WriteString("active", set.Active.Id);
            json.WriteStartArray("tabs");
            foreach (Document document in set.Documents)
            {
                DocumentSignature signature = tabs.Signature(document);
                json.WriteStartObject();
                json.WriteString("id", document.Id);
                json.WriteString("kind", document.Kind.ToString());
                json.WriteString("name", document.Name);
                json.WriteBoolean("dirty", document.Dirty);
                json.WriteBoolean("pinned", document.Pinned);
                json.WriteString("lamp", signature.Lamp?.ToString());
                json.WriteNumber("ticks", signature.Ticks?.Count ?? 0);
                json.WriteString("binding", document.Binding);
                json.WriteBoolean("readOnly", document.ReadOnly);
                json.WriteBoolean("recording", signature.Recording);
                json.WriteBoolean("diskChanged", document.DiskText != null);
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
            json.WriteString("import", imports?.Asking);
            json.WriteBoolean("import_bar", Bodies.Values.Any(body => GodotObject.IsInstanceValid(body) && body.ImportAsked && body.IsVisibleInTree()));
            json.WriteString("imported", imported);
        }
        json.WriteEndObject();
    }
}
