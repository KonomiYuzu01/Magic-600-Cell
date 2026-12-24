using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D01's frame on sample data, for a host without Look Lab's engine: the product shell's sample mode. The shell's
// build stages Look Lab's sample wiring (LabDemo, LabSolve, LabScripts, SampleInspect) with this file
// (renderer/shell/build_shell.py), so there is one copy. It mounts the relationship strip on the seam and the orbit
// rail over the pair, the draft line with its Goal and Net/Strict chip over the sample commit bar, the Library dock with
// its signatures, the inspector's two tiers, the Problems, Console and Tasks panels, the editor, the Scripts dock and
// the script panel slots, the key map drawn as a keyboard, and the pick and focus layer keys. Every fact in them is
// sample data, and the sample history is a dock panel of its own. The host keeps what belongs to its real session:
// the views, its History dock, its readouts and the session's own undo and redo (Kept). The strip's anchors sit where
// the core draws their positions (ADR-D01.62, CorePlaces): in Global as the core draws it with no camera or shape set,
// until the host describes its views (GlobalView, LocalView).
internal sealed class SampleMount
{
    public const string HistoryPanel = "history.sample";
    public const int SampleCells = 20;
    // The source a failure names in Problems in the product.
    public const string ErrorSource = "shell";
    // Commands the host's real session carries out: sample mode never takes them.
    public static readonly IReadOnlySet<string> Kept = new HashSet<string>(StringComparer.Ordinal) { "session.undo", "session.redo" };
    public LabDemo Demo { get; }
    public SampleInspect Inspect { get; }
    public LabSolve Solve { get; }
    public LabScripts Scripts => scripts!;
    public KeyMapPanel Keys { get; }
    // The model's places for the anchors (the build's assets, M600_ASSETS), or null when they could not be read.
    public CorePlaces? Places { get; }
    // How the core draws each view, as the host describes it; null for Global: the core's view with no camera and no
    // shape set (the product without --d02), and no anchor under --d02 until the host describes Global. A view the
    // host describes as null draws no anchor; Local draws none until the host describes it.
    public Func<CoreView?>? GlobalView { get; set; }
    public Func<CoreView?>? LocalView { get; set; }
    // The host's appearance panel, so the layout history keeps the appearance (ADR-D01.14); without it the history
    // keeps the workspace, the pane layout, the labels and the key bindings.
    public AppearancePanel? Look { get; set; }
    // The inspector's View section (ADR-D01.22 with revision 6's Q3): projection, shrink and frame visibility, each kept
    // per view and edited for the chosen scope (Both, Global or Local). Global starts from the core's own view shape,
    // Local from Look Lab's local-view.json, as the shell's Local does.
    public ViewFields Views { get; }
    // The host draws a View edit on the core for one view ("Global" or "Local") and answers why it did not, or null.
    // Without it an edit is kept in the section and said to be sample only, and the anchors keep the core's view.
    public Func<string, ViewFields, string?>? ApplyView { get; set; }
    public IReadOnlyDictionary<string, FocusLayers> Layers => layers;
    // A pick layer, the inactive mode or the staged preview changed: the host draws its view marks again (Marks).
    public event Action? Changed;
    private readonly Dictionary<string, FocusLayers> layers = new(StringComparer.Ordinal) { ["global"] = new FocusLayers(), ["local"] = new FocusLayers() };
    private readonly ChromeFrame frame;
    private readonly CommandRegistry registry;
    private readonly LabScripts? scripts;
    private int panelState = -1;

    private static readonly (PanelCondition Condition, string Text)[] DemoStates =
    {
        (PanelCondition.Empty, "Nothing is here yet (demo state)"), (PanelCondition.Loading, "Reading the session (demo state)"),
        (PanelCondition.Error, "The file could not be read (demo state)"), (PanelCondition.Stale, "Older than the committed state (demo state)"), (PanelCondition.Busy, "A run is working here (demo state)"),
    };

    // `layout`: the host's own layout history (its History dock's); the sample session's own otherwise.
    public SampleMount(ChromeFrame frame, CommandRegistry registry, Keymap keymap, string root, Func<string, double> seconds,
        Action<string, string?> run, Action<Keymap> keysChanged, CommandPalette palette, ShortcutSheet sheet, LayoutHistory? layout = null)
    {
        this.frame = frame; this.registry = registry;
        Demo = new LabDemo(frame, keymap, SampleDockRun(() => Demo!, run), layout);
        frame.AddDockPanel(DockSide.Right, HistoryPanel, "History (sample)", "panel.history", Demo.History);
        Demo.HistoryDock = HistoryPanel;
        frame.SetContent(LabDemo.PreviewPane, Demo.PreviewView);
        ViewFields? views = null;
        Func<string, string, double> start = ViewStart();
        // ADR-D03.20 (C13): the View section also holds each element class's amount, bound to the views' own layers.
        Inspect = new SampleInspect(frame, Demo, SampleCells, inspector => views = new ViewFields(inspector, ViewFields.Product.Concat(ClassOpacities.Fields).ToArray(), true,
            (view, id) => ClassOpacities.ClassOf(id) is { } layer ? layers[view.ToLowerInvariant()].ClassOpacity(layer) : start(view, id)));
        Views = views!;
        Views.Changed += ViewEdited;
        ClassOpacities.Bind(Views, view => layers[view.ToLowerInvariant()]);
        // Failures show: the shared error lamp lists them in Problems beside the sample rows (ChromeErrors).
        ChromeErrors.Mount(frame, Inspect.Feedback, ErrorSource);
        Places = LoadPlaces(System.Environment.GetEnvironmentVariable("M600_ASSETS") is { Length: > 0 } assets ? assets : System.IO.Path.Combine(root, "assets"));
        Solve = new LabSolve(frame, root, seconds, run, Demo, Places?.Projector(Global), Places is { } local ? LocalPlace(local) : null);
        frame.SetContent("library", Solve.LibraryView);
        frame.SetStrip(Solve.Bars(Demo.Bar));
        // The key map: shown while its key is held, pinned by a short press. The acceptance run of 8 December 2026 (A13):
        // its key is the key list's (Shift+/), as keymap.json binds help.open "keys", so F1 reads contextual help here
        // too (ADR-D01.73), as it does outside sample mode.
        Keys = new KeyMapPanel(frame, registry) { ShowArgument = HelpCatalog.Keys }; frame.Overlays.AddChild(Keys); Keys.List += sheet.Open;
        foreach ((string key, string label) in new[] { ("O", "Orbit jump: hold, then two digits"), ("F4", "Command bar"), ("F10", "Inactive cells"), ("F11", "Next demo state"),
            ("F12", "Panel states (demo)"), ("6", "Pick layer"), ("7", "Pick layer"), ("8", "Pick layer"), ("9", "Pick layer"), ("0", "Pick layer") }) Keys.Host[key] = label;
        scripts = new LabScripts(frame, Demo, Inspect, registry, keymap, root, run, k =>
        {
            Demo.Bar.CommitKeys = k.KeysFor(KeyRules.Commit, null); keysChanged(k);
            if (scripts != null) { string set = scripts.Preset + (scripts.Overrides.Bindings.Count > 0 ? " with your bindings" : ""); if (Keys.KeySet != set) { Keys.KeySet = set; frame.Say("Key set: " + set); } }
        });
        // ADR-D03.15 (C11): the scripts shape Local through one plan, over Local's own focus layers.
        Scripts.ShapeLocal(layers["local"], () => OrbitAtlas.Name(Solve.Demo.State.Orbit), () => Safe.Raise(Changed));
        // ADR-D03 B13: the built-in tools' panels mount through the scripts' slots.
        Solve.MountTools(Scripts);
        palette.Bind += row => Scripts.Capture(row.Command);
        palette.TypedLine += Scripts.RunLine;
        // ADR-D03 A22 (ADR-D01.18; D03-L-08): the palette opens over the sample's selection, and its "Show all" switch
        // raises its row to the host.
        palette.Over = () => Solve.PaletteOver();
        palette.Command += run;
        // The acceptance run of 8 December 2026 (A1, A5): the sample rows' argument forms, so that a row that needs its
        // argument asks for it, and the frame's notices, so that a run its handler refuses keeps the palette open.
        palette.Model.Forms = SampleArguments.Form;
        palette.Notices = () => (frame.Said, frame.Message, frame.MessageWarns);
        frame.HostKeys["F4"] = () => run("script.bar", null);
        // The five panel states, on every dock panel at once: demo states, said so in their words.
        frame.HostKeys["F12"] = () => ShowPanelState(panelState + 1);
        // A busy panel's Cancel (ADR-D03.10) is its host's to answer, not the demo's.
        frame.PanelStates.Asked += (id, action) => { if (action == PanelStates.Cancel) return; frame.PanelStates.Set(id, PanelCondition.Ready); frame.Say($"{id}: {action} asked (demo state cleared)"); };
        // Pick-layer keys beside each view: 6 to 0 pick a layer in the view under the pointer, F10 cycles how the others show.
        DressViews(); frame.Rebuilt += DressViews;
        foreach (var layer in FocusLayers.Layers) { string id = layer.Id; frame.HostKeys[LayerKey(id)] = () => Aimed().SetPick(id); }
        frame.HostKeys["F10"] = () => Aimed().Cycle();
        foreach (FocusLayers changed in layers.Values) changed.Changed += () => { if (GodotObject.IsInstanceValid(frame)) Safe.Raise(Changed); };
        Demo.Preview.Changed += () => { if (GodotObject.IsInstanceValid(frame)) Safe.Raise(Changed); };
        frame.Contexts = () => Demo.Preview.Pending != null ? new[] { "preview" } : Array.Empty<string>();
        // The layout history is the product's own (ADR-D01.14): it starts once the host has opened its first workspace.
        Callable.From(TrackLayout).CallDeferred();
    }

    // ADR-D03 A2 (D03-P-28; ADR-D01.15, ADR-D01.17): what the sample session's controls raise. Of them only the sample
    // History dock raises the rows the host keeps for its real session (Kept: its Undo and Redo), and a control acts on
    // the history it shows, so those rows are carried out on the sample history (LabDemo.Execute, on Moves) and never
    // reach the host; every other row goes to the host's run. The keys and the palette keep session.undo and session.redo
    // for the real session, whose own dock follows them.
    internal static Action<string, string?> SampleDockRun(Func<LabDemo> demo, Action<string, string?> host) =>
        (command, argument) => { if (Kept.Contains(command)) demo().Execute(command, argument); else host(command, argument); };

    private void TrackLayout()
    {
        if (!GodotObject.IsInstanceValid(frame) || Demo.Tracker.Tracking) return;
        Demo.TrackLayout(FrameLayout.State(frame, () => Look?.Look.Store() ?? "", () => Scripts.Store()),
            FrameLayout.Apply(frame, v => { if (v.Length > 0) Look?.Edit(a => a.Restore(v), true, true); }, v => Scripts.Restore(v)));
    }

    // Each view's View values at the start: Global the core's default shape (perspective, its two shrinks, the frame
    // shown), Local the shell's local-view.json (under M600_D02_DATA when it holds one, else the build's copy).
    private static Func<string, string, double> ViewStart()
    {
        IReadOnlyDictionary<string, double>? local = null;
        string? data = System.Environment.GetEnvironmentVariable("M600_D02_DATA");
        string[] files =
        {
            data is { Length: > 0 } ? System.IO.Path.Combine(data.EndsWith("samples", StringComparison.Ordinal) ? System.IO.Path.GetDirectoryName(data)! : data, "local-view.json") : "",
            ProjectSettings.GlobalizePath("res://look/local-view.json"),
        };
        foreach (string file in files)
        {
            if (file.Length == 0 || !System.IO.File.Exists(file)) continue;
            try { local = ViewFields.LocalShape(System.IO.File.ReadAllText(file)); }
            catch (System.IO.IOException ex) { Safe.Report("View: " + file + " could not be read: " + ex.Message); }
            if (local != null) break;
        }
        return (view, id) => view == "Local" && local != null && local.TryGetValue(id, out double value) ? value : id switch
        {
            ViewFields.CellShrink => CoreView.DefaultCellShrink,
            ViewFields.StickerShrink => CoreView.DefaultStickerShrink,
            _ => 0,
        };
    }

    // A View edit: the host draws it on each view the scope writes; without a host it stays in the section.
    private void ViewEdited(ViewChange change)
    {
        // A class amount is the view's layers' own (ClassOpacities.Bind); their change redraws the views.
        if (ClassOpacities.ClassOf(change.Id) != null) return;
        string label = ViewFields.Product.First(f => f.Id == change.Id).Label;
        if (ApplyView == null) frame.Say($"{label} ({ViewFields.Note(change.Scope)}): kept here; the core does not draw it from the inspector yet (sample)", true);
        else
            foreach (string view in ViewFields.Written(change.Scope))
                if (ApplyView(view, Views) is { } why) frame.Say($"{label} ({view}): {why}", true);
        Safe.Raise(Changed);
    }

    private static CorePlaces? LoadPlaces(string folder)
    {
        try { return CorePlaces.Load(folder); }
        catch (Exception ex) when (ex is System.IO.IOException or UnauthorizedAccessException or System.IO.InvalidDataException or System.Text.Json.JsonException or InvalidOperationException or KeyNotFoundException)
        {
            Safe.Report("Anchors: the model's places could not be read from " + folder + ": " + ex.Message);
            return null;
        }
    }

    // Global: the host's description, else the core's own view at the opening's aspect (without --d02 the core draws
    // Global with no camera and no shape set).
    private CoreView? Global()
    {
        if (GlobalView != null) return GlobalView();
        if (System.Environment.GetEnvironmentVariable("M600_D02") == "1") return null;
        Vector2 size = frame.Global.Slot.Size;
        if (size.X <= 0 || size.Y <= 0) return null;
        CoreView core = CoreView.Default(size.X / size.Y);
        // The View section's Global values, once the host draws them.
        return ApplyView == null ? core : core with
        {
            CellShrink = Views.Value("Global", ViewFields.CellShrink), StickerShrink = Views.Value("Global", ViewFields.StickerShrink),
            Orthographic = Views.Value("Global", ViewFields.Projection) == 1,
        };
    }

    // ADR-D03.24 (C10): both main views draw the state arrow, each from its own two points as the model's places see
    // them. Global fills its slot; Local draws in its slot's opening. `globalChart` names the chart Global draws.
    // Without the model's places nothing is drawn.
    public void DrawArrows(Func<string> globalChart)
    {
        if (Places is not { } places) return;
        Solve.DrawArrows(new LabSolve.ArrowView(places.Seer(Global), globalChart),
            new LabSolve.ArrowView(places.Seer(() => LocalView?.Invoke()),
                () => LocalView?.Invoke() is { } local ? (local.RawSign != 0 ? "raw " + local.RawSign.ToString(System.Globalization.CultureInfo.InvariantCulture) : "cap") : "none",
                () => new Rect2(frame.LocalOpening.Position - frame.Local.Slot.GetGlobalRect().Position, frame.LocalOpening.Size)));
    }

    // Local's anchor layer covers Local's whole slot, and the core draws Local in the slot's opening (its top): a place
    // in the opening is moved to its place in the slot.
    private Func<int, int, (double X, double Y)?> LocalPlace(CorePlaces places)
    {
        Func<int, int, (double X, double Y)?> inOpening = places.Projector(() => LocalView?.Invoke());
        return (orbit, position) =>
        {
            if (LocalView == null || inOpening(orbit, position) is not { } at) return null;
            Rect2 slot = frame.Local.Slot.GetGlobalRect(), opening = frame.LocalOpening;
            if (slot.Size.X <= 0 || slot.Size.Y <= 0 || opening.Size.X <= 0 || opening.Size.Y <= 0) return null;
            return ((opening.Position.X - slot.Position.X + at.X * opening.Size.X) / slot.Size.X, (opening.Position.Y - slot.Position.Y + at.Y * opening.Size.Y) / slot.Size.Y);
        };
    }

    private static string LayerKey(string id) => PickLayer.KeyOf(id);

    private FocusLayers Aimed() => layers[frame.Local.Focused ? "local" : "global"];

    private void DressViews()
    {
        foreach ((ViewFrame view, string id) in new[] { (frame.Global, "global"), (frame.Local, "local") })
            if (view.Tools.GetNodeOrNull("LayerKeys") == null) { var keys = new LayerKeys(layers[id], () => frame.Tokens, LayerKey); view.Tools.AddChild(keys); view.Tools.MoveChild(keys, 0); }
    }

    private void ShowPanelState(int index)
    {
        panelState = index;
        if (index < 0 || index >= DemoStates.Length) { panelState = -1; frame.PanelStates.Clear(); frame.Say("Panels: ready"); return; }
        foreach (string id in frame.PanelStates.Known.ToArray()) frame.PanelStates.Set(id, DemoStates[index].Condition, DemoStates[index].Text);
        frame.Say($"Panels: {PanelStates.Word(DemoStates[index].Condition).ToLowerInvariant()} (demo state, F12 for the next)");
    }

    // Whether sample mode carries out the command: the sample session's, the solving surface's and the scripts'.
    public bool Handles(string command) => !Kept.Contains(command) &&
        (LabDemo.Handles(command) || LabSolve.Handles(command) || command.StartsWith("script.", StringComparison.Ordinal) ||
         command is "keymap.defaults" or "file.keymap.export" or "panel.mount" or "panel.unmount");

    // Why a command sample mode handles cannot run now, or null.
    public string? Unavailable(string command, string? argument) => command switch
    {
        "panel.mount" or "panel.unmount" => argument != null ? null : "it needs the id of a script panel",
        _ when command.StartsWith("script.", StringComparison.Ordinal) => Scripts.Unavailable(command),
        // ADR-D03 B15: Promote's row reads its state before the press: no preview, a whole repair, or a name in use.
        LibraryModel.SaveRow => Solve.SaveReason(argument),
        // ADR-D03 B16: the history rows name their entries, and a row that names none of the line says so.
        HistoryWord.CopyRow => Solve.CopyReason(argument),
        "operation.preview" when HistoryWord.Names(argument) => Solve.ReplayReason(argument),
        // ADR-D03 C25: the three object rows read the working orbit and the selection before the press.
        ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow => Solve.ObjectReason(command, argument),
        // The acceptance run of 8 December 2026 (A11): a switch that names the working orbit is refused before it runs.
        "orbit.switch" => OrbitSwitch.Reason(Solve.Demo.State, argument),
        // The acceptance run of 8 December 2026 (A8): a setup row's fill reads the draft before the press, as its button does.
        SetupSearch.Use => Solve.Setup.FillReason(Solve.Draft),
        _ => null,
    };

    // ADR-D03.30 (A14): one of the core loop's key rows (BlockKeys), on the sample's solving surface.
    public void BlockKey(string command, string? argument) => Solve.BlockKey(command, argument, registry.Commands[command].Label);

    // ADR-D03.30 (A14): the row a key runs (LabSolve.KeyRow): X while the pointer is on a rail cell is that orbit's
    // lock. Only a host's key path asks; a row the palette or a menu runs keeps its meaning.
    public Binding KeyRow(Binding binding) => Solve.KeyRow(binding);

    // ADR-D03.49 (A17): radial.edit on the sample's keys, as one layout-history step (ADR-D01.14). The layout state
    // holds the scripts' key store, so an undo puts the menu back. A refused edit records no step.
    public string? RadialEditReason(string? argument) =>
        RadialEdits.Opens(Scripts.Keys, argument, out string? missing) != null ? missing : Scripts.RadialEditReason(argument);
    public void EditRadial(string? argument)
    {
        string label = registry.Commands[RadialEdits.Row].Label;
        if (Scripts.RadialEditReason(argument) is { } why) { frame.Say(label + ": " + why, true); return; }
        string said = "";
        Demo.Tracker.Run(RadialEdits.Step, () => Scripts.EditRadial(argument, out said));
        frame.Say(said);
    }

    // Every command the host carries out is echoed in the sample console, as Look Lab does.
    public void Echo(string command, string? argument) => Scripts.Echo(command, argument);

    public RadialMenu WithContext(RadialMenu menu) => Scripts.WithContext(menu);

    // Esc in sample mode: the pinned key map closes, then the latest sample task is cancelled. True when it did that.
    public bool Close() { Keys.Shown.Pin(false); return Inspect.Feedback.CancelLatest(); }

    public void Execute(string command, string? argument)
    {
        switch (command)
        {
            // A19: the reset drops the own bindings and the own radial menu edits and goes back to the default key set
            // in one press, so it is one layout-history step, as a key set and a radial edit are (ADR-D01.14): an
            // undo puts all three back. With nothing of the solver's own the state is the same, and no step is kept.
            case "keymap.defaults": KeySets.AsLayoutStep(Demo.Tracker, Scripts.Defaults); break;
            case "file.keymap.export": Scripts.Export(); break;
            case "panel.mount": Scripts.Mount(argument!); break;
            case "panel.unmount": if (!Scripts.Slots.Unmount(argument!)) frame.Say("No script panel is named " + argument, true); break;
            case var entry when entry.StartsWith("script.", StringComparison.Ordinal): Scripts.Start(entry, argument); break;
            case "operation.preview" when argument != null && argument.StartsWith(LabSolve.MacroPreview, StringComparison.Ordinal): Solve.PreviewMacro(argument.Substring(LabSolve.MacroPreview.Length)); break;
            case "operation.preview" when argument != null && argument.StartsWith(SetupSearch.PreviewArgument, StringComparison.Ordinal): Solve.PreviewSetup(argument.Substring(SetupSearch.PreviewArgument.Length)); break;
            case var sample when LabDemo.Handles(sample): Demo.Execute(command, argument); break;
            case var solving when LabSolve.Handles(solving): Solve.Execute(command, argument, registry.Commands[command].Label); break;
        }
    }

    // The sample marks of a view: a staged preview, the scripts' marks, the picked layer and how the others show.
    public void Marks(ViewFrame view)
    {
        if (Demo.Preview.Pending != null) view.AddMark("mark.pending", "preview pending (sample)", "state.pending", "A sample preview waits in the preview view; this view still shows the committed state.");
        foreach (var mark in Scripts.ViewMarks()) view.AddMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);
        if (view == frame.Local) foreach (var mark in Scripts.LocalMarks()) view.AddMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);
        FocusLayers own = layers[view == frame.Global ? "global" : "local"];
        view.ShowPickLayer(own, named: true);
        if (own.Inactive != InactiveMode.Normal)
            view.AddMark("mark.protected", "shows through", "state.protected", $"The other layers are {own.Inactive.ToString().ToLowerInvariant()} and cannot be picked. A protection conflict still shows through every layer (sample).");
    }
}
