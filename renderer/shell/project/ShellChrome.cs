using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using Godot;
using LookLab.App.Live;
using Magic600.Chrome;
using Magic600.Shell.D02;
using Magic600.Shell.D03;

namespace Magic600.Shell;

/// <summary>
/// The shell's frame: the chrome library and the design data that Look Lab uses (tools/looklab/app/Chrome and
/// tools/looklab/data/design), which build_shell.py stages into the build's project as Chrome/ and design/. There is
/// no second copy in the repository.
/// </summary>
/// <remarks>
/// On route B the core presents beneath the window, so the Global view is an opening in the frame's ground and every
/// other region is opaque chrome. The core draws one view; the Local view and every pane whose content the shell does
/// not have yet show the designed "not drawn yet" state. Real here: the History dock's entries (the twists this run
/// committed, and its undos and redos), and the readouts of the engine revision and the history position.
/// </remarks>
public sealed class ShellChrome
{
    public const string NotHere = "not in this build yet";
    // K2: what an empty place says in the solver's start.
    private static string Stands => ShellJumble.Solving ? RowWords.NotBuilt : NotHere;

    public ChromeFrame Frame { get; }
    /// <summary>The styles of this window: who draws a form registers its maker here, and the chooser asks it for a look.</summary>
    public StyleResolver Styles { get; }
    // The style that the window has on, with what the person has on besides. A start asks for one by M600_STYLE; the settings ask the same.
    private readonly StyleOn _style;
    public bool PutStyle(string id) => _style.Put(id, Frame.Tokens);
    /// <summary>Runs a row as the palette does (unavailable reason, echo, then the row): the D02 script player's command step.</summary>
    public static Action<string, string?>? Run { get; private set; }
    /// <summary>K2 P1: what the session's receipts say. History, the availability of the session's rows, the echo, the line
    /// and the jobs all come from it.</summary>
    internal SessionFeed Feed { get; }
    internal CommandRegistry Registry { get; }
    /// <summary>K2 P1: the one question whether a row can run now: the reason why not in plain words, or null. Keys, the
    /// palette, the radial menus, the docks and the bars all ask it.</summary>
    internal Func<string, string?, string?> Why => _unavailable;
    /// <summary>K2 P2: <see cref="Why"/> for rows that hold no window, as <see cref="Run"/> is.</summary>
    internal static Func<string, string?, string?>? WhyNot { get; private set; }
    /// <summary>K2 P1: runs a row as <see cref="Run"/> does, with the solver's action behind it. Run has none (a script's
    /// step), and a row that changes the session is then refused.</summary>
    internal Action<string, string?, UserEvent?> RunAsked { get; }
    /// <summary>K2 P4: the sample window's own move history, or null: the open solve's is the host's (ShellAdapters.History).</summary>
    public MoveHistory? Moves => Feed.Moves;
    /// <summary>
    /// Sample mode (B4a): ADR-D01's whole frame on sample data, behind launch.py --sample, or null when it is off. The
    /// views, the History dock, the readouts and the session's undo and redo stay the real session's.
    /// </summary>
    internal SampleMount? Sample { get; }
    /// <summary>ADR-D02's Jumble host in Solve (B6), with D02 on.</summary>
    internal JumbleHost? Jumble { get; }
    /// <summary>ADR-D02.47's tuning panel (B30), with D02 on: a tab of the right dock that the palette opens.</summary>
    internal TuningPanel? Tuning { get; }
    /// <summary>For the private record of a unit (Shell.Evidence.cs): the topic of a help card that opened, and the places in the
    /// design system's list of the density before a change and after it. Nobody hears of them in ordinary use.</summary>
    internal Action<string>? HelpOpened { get; set; }
    internal Action<int, int>? DensityChanged { get; set; }
    /// <summary>Whether sample mode is on: launch.py --sample sets M600_SAMPLE=1.</summary>
    public static bool SampleOn => System.Environment.GetEnvironmentVariable("M600_SAMPLE") == "1";
    /// <summary>K2 P2: who gets a key or a press of the pointer (<see cref="InputRoutes"/>).</summary>
    internal WindowInput Routes { get; }
    public const string SampleWords = "Sample mode: the strip, the rail, the draft line, the Library, the inspector, Problems, Console, Tasks, the scripts, History (sample) and Research hold sample data. The views, History, the revision and the history position are this session's.";
    private readonly bool _live;
    // ADR-D01.41: the rotation link's state from the host: null with no Local view, true linked, false unlinked.
    private readonly Func<bool?> _rotationLink;
    private readonly Readout _revision, _position;
    private readonly Readout? _queue;
    private readonly KeyOwners _owners = new();
    private readonly Func<string, string?, string?> _unavailable;
    // The same before the explore state's gate: whether the window carries the row at all, so a key of a row that only the
    // gate refuses stays the window's, which says why (Takes).
    private readonly Func<string, string?, string?> _carries;
    private readonly Func<bool> _sessionOpen;
    private ViewPresets? _presets;
    private readonly ShellPreview? _preview;
    // K2 P4-02: the keys that a preview took, each with the row it had when it went down.
    private readonly Dictionary<Key, Binding> _previewKeys = new();
    private readonly Action<InputEventKey, string, Binding>? _ownKey;
    /// <summary>K2 P4-02: runs the row of a key of the preview once it has its turn, for what the solver saw at the press.</summary>
    internal Action<OwnPress>? RunOwn { get; }
    /// <summary>Commits the menu's turn of a press that has its turn now (<see cref="MenuTurn"/>).</summary>
    internal Action<OwnPress> RunTurn { get; }
    private readonly Action<Vector2>? _openContextMenu;
    // ADR-D03 A11 (ADR-D03.53): the sample jobs whose stop a first Esc arms, with D02 on; null otherwise.
    private FeedbackModel? _stopArm;
    // ADR-D03 B8 (ADR-D03.29): the sample strip's commands, whose change record the next command settles; with D02 on.
    private readonly SolvingDemo? _strip;
    private ulong _shown;
    /// <summary>K2 P1: the feed's picture has changed since the marks were made.</summary>
    private bool _pictureStale;
    private NoticeRecord? _notices;

    /// <summary>The folders installed font and icon packages are looked for in: tools/node of every folder above the
    /// project and, from a linked worktree, of its main checkout.</summary>
    private static IEnumerable<string> PackageFolders(string start)
    {
        for (var at = new DirectoryInfo(Path.GetFullPath(start)); at != null; at = at.Parent)
        {
            yield return Path.Combine(at.FullName, "tools", "node");
            var link = Path.Combine(at.FullName, ".git");
            if (!File.Exists(link))
            {
                continue;
            }
            var text = File.ReadAllText(link).Trim().Replace((char)92, '/');
            var cut = text.IndexOf("/.git/worktrees/", StringComparison.Ordinal);
            if (text.StartsWith("gitdir: ", StringComparison.Ordinal) && cut > 8)
            {
                yield return Path.Combine(text.Substring(8, cut - 8), "tools", "node");
            }
        }
    }

    /// <summary>
    /// The design folder of this build, or null when the build was staged without it. ADR-D03 (E4): with M600_D02_DATA
    /// set, its design/ folder when that folder holds both system.json and command-table.json, as a unit's planted data
    /// root does (solve_test.py stages it as build_shell.py stages design/); the checkout's tools/looklab/data/design has
    /// no command-table.json, so the watch command's --d02-data keeps reading the build's own design/.
    /// </summary>
    public static string? DesignFolder()
    {
        if (System.Environment.GetEnvironmentVariable("M600_D02_DATA") is { Length: > 0 } data
            && Path.Combine(data, "design") is var planted
            && File.Exists(Path.Combine(planted, "system.json")) && File.Exists(Path.Combine(planted, "command-table.json")))
        {
            return planted;
        }
        var folder = ProjectSettings.GlobalizePath("res://design");
        return File.Exists(Path.Combine(folder, "system.json")) ? folder : null;
    }

    public ShellChrome(Control parent, string folder, bool live, Func<bool?>? rotationLink = null)
    {
        _live = live;
        _rotationLink = rotationLink ?? (() => Frame?.LocalDrawn == true ? true : null);
        ChromeFonts.SetRoots(PackageFolders(folder));
        var iconSet = IconSet.Load(Path.Combine(folder, "icons.json"));
        ChromeIcons.Use(iconSet, folder);
        ChromeIcons.Faces = RowFaces.Parse(File.ReadAllText(Path.Combine(folder, "command-labels.json")), null, iconSet);
        var design = DesignSystem.Load(Path.Combine(folder, "system.json"));
        var themes = Directory.GetFiles(Path.Combine(folder, "themes"), "*.json").OrderBy(p => p, StringComparer.Ordinal)
            .Select(p => ThemeFamily.Load(p, design)).ToArray();
        var motions = MotionTable.Parse(File.ReadAllText(Path.Combine(folder, "motion.json")), design);
        string paletteFile = File.ReadAllText(Path.Combine(folder, "palettes.json"));
        var palettes = StickerPalette.Parse(paletteFile);
        string iconRows = File.ReadAllText(Path.Combine(folder, "command-icons.json"));
        var commandIcons = CommandIcons.Parse(ShellJumble.On ? StatusPatterns.AddCommandLabels(iconRows) : iconRows);
        ChromeBody.Commands = commandIcons;
        var look = new Appearance(design, themes);
        // ADR-D02 B18 rest: the sweep and the half-turn read their rows' seconds (none under reduced motion) and curves.
        D02.ShellTurn.MotionRow = id => motions.Resolve(id, design, look.ReducedMotion);
        if (ShellJumble.On && parent is Shell shell) ShellMotion.ApplyRawClip = shell.FollowRawClip;
        if (DisplayServer.IsDarkModeSupported())
        {
            look.FollowSystem(DisplayServer.IsDarkMode());
        }
        look.SetSystemScale(Math.Clamp(Math.Round(DisplayServer.ScreenGetDpi() / 96.0 * 4) / 4, 1, 3));
        string startTheme = look.Theme;
        var workspaces = WorkspaceSet.Load(Path.Combine(folder, "workspaces.json"));
        // K2: a solver has no use for the page of the program's own parts: neither the layout, nor its keys, nor the pane below.
        if (ShellJumble.Solving) workspaces = workspaces.Without(WorkspaceSet.Parts);
        // The one reader of the styles. `plain` comes out of its file from now on, and where that cannot be used the built-in one stands.
        Styles = new StyleResolver(folder, design, themes, motions); Controls.Into(Styles); PartStyles.Plain = (tokens, _) => Styles.Look(PlainStyle.Id, tokens);
        Baker.Folder = Path.Combine(folder, "styles", "materials");
        var frame = Frame = new ChromeFrame(look.Resolve(), workspaces) { OpenGround = live, LocalDrawn = live && ShellJumble.On, Motions = motions, PlansOf = PlanSet.From(folder, Safe.Report) };
        frame.Overlays.ChildEnteredTree += child => { if (child is ChromeOverlay overlay) overlay.Motions = motions; };
        frame.Name = "ShellChrome";
        _style = new StyleOn(Styles, line => { Safe.Report(line); frame.Say(line, true); });
        // ADR-D03 D8: with D02 on, the lamp and Problems show a failure's file by its name; the log file keeps its path.
        ChromeErrors.FileNames = ShellJumble.On;
        // C17 (ADR-D03.10): with D02 on a panel's content and its activity are two axes, so a stale panel can be busy.
        frame.PanelStates.TwoAxes = ShellJumble.On;
        // C18 (ADR-D03.3): with D02 on a free pane's tab starts a drag, which draws its drop zones.
        frame.PaneDrags = ShellJumble.On;
        // C19 (ADR-D03.4, .5): with D02 on each layout keeps its working arrangement, "Save as" alone writes the
        // user's store, and the bar's Reset runs the layout history's reset row.
        if (ShellJumble.On) { frame.Keeps = new LayoutKeeps(); frame.ResetRow = RowsC.LayoutResetRow; }
        // C20 (ADR-D03.6): with D02 on a program's layout is held as a preview, a chip in the layout row.
        if (ShellJumble.On) frame.Previews = new LayoutPreviews(frame.Model);
        parent.AddChild(frame);
        // A check's aid: M600_FRAME_PICTURE names a file that gets the window's own picture (the frame without the
        // core's picture, which lies beneath the window) a few seconds after the start.
        if (System.Environment.GetEnvironmentVariable("M600_FRAME_PICTURE") is { Length: > 0 } picture)
        {
            parent.GetTree().CreateTimer(5).Timeout += () => parent.GetViewport().GetTexture().GetImage().SavePng(picture);
        }
        frame.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);

        var registry = Registry = CommandRegistry.FromTable(File.ReadAllText(Path.Combine(folder, "command-table.json")));
        Feed = new SessionFeed(registry, SampleOn ? () => DateTime.Now.ToString("HH:mm", CultureInfo.InvariantCulture) : null);
        // The steps that scripts and applied previews made of the layout, for the layout rows and the sample's History dock.
        var layouts = new LayoutHistory();
        HistoryPanel? history = Moves == null ? null : new HistoryPanel(Moves, layouts, () => frame.Tokens);
        // ADR-D03 B9 (ADR-D03.35): with D02 on, a completion stands only while its step is applied, its mark sits on the
        // History entry that earned it, and rewards off hides only the mark's drawing.
        if (history != null) history.EarnedMarks = ShellJumble.On;
        frame.AddDockPanel(DockSide.Right, "history", "History", "panel.history", history ?? ShellAdapters.History.Dock(frame, registry));
        foreach (var panel in ShellParts.Panels.Where(panel => ShellParts.Here(panel.Id)))
        {
            // K2 P4: the Library is the open solve's own. The sample window puts its library there itself.
            frame.AddDockPanel(panel.Side, panel.Id, panel.Title, panel.Glyph, panel.Id == "library" && !SampleOn ? ShellAdapters.Macros.Dock(frame, registry)
                : ChromeBody.PaneState("notdrawn", panel.Title + ": " + Stands), draws: panel.Id is "slot.1" or "slot.2");
        }
        var appearance = new AppearancePanel(look);
        frame.AddDockPanel(DockSide.Right, "appearance", "Appearance", "panel.appearance", appearance);
        // B30: the tuning panel beside History and Appearance; its knobs edit the appearance through the Appearance panel.
        if (ShellJumble.On)
        {
            // B31: the shipped presets; the held simulation's matrix goes to the core's view style only with the G8
            // switch on (the look-cost row), and over the chrome always.
            var presetFile = Path.Combine(folder, "tuning-presets.json");
            var presets = File.Exists(presetFile) ? TuningPreset.Parse(File.ReadAllText(presetFile), look) : null;
            // CR-16's tuning.diff.export writes into the run folder (M600_EVENTS_DIR), beside the run's other files; a build
            // started without one has no place to write, and the row says so.
            var runFolder = System.Environment.GetEnvironmentVariable("M600_EVENTS_DIR");
            Tuning = ShellJumble.TuningHost = new TuningPanel(appearance, frame, presets)
            {
                CoreSimulation = ShellStyle.CoreSimulation,
                ExportFolder = !string.IsNullOrEmpty(runFolder) && Directory.Exists(runFolder) ? runFolder : null,
            };
            var tuning = Tuning;
            tuning.Simulated += () => ShellStyle.SetSimulation(tuning.Model.Simulating == null ? null : tuning.Model.Matrix);
            frame.AddDockPanel(DockSide.Right, Magic600.Chrome.Tuning.PanelId, Magic600.Chrome.Tuning.Title, Magic600.Chrome.Tuning.Glyph, Tuning);
        }
        var specimen = new TokenSpecimen();
        frame.AddDockPanel(DockSide.Left, "tokens", "Tokens", "panel.tokens", specimen);
        foreach (var pane in ShellParts.Panes.Where(pane => ShellParts.Here(pane.Id)))
        {
            if (pane.Id == ShellPreview.Pane && live && ShellJumble.On && !SampleOn) continue;
            // The preview view is a free view bound to the preview (ADR-D01.10, ADR-D01.42), drawn or not.
            // The live editor stands in its own pane; sample mode puts the sample's there.
            frame.AddPane(pane.Id, pane.Title, pane.Id == Editor.EditorPlace.Pane ? ShellAdapters.Editor.Content(frame, pane.Title)
                    : ChromeBody.PaneState("notdrawn", pane.Title + ": " + Stands),
                pane.Id == "preview" ? ViewBinding.Preview : null);
        }
        // The core draws one view, beneath the window: the Global view is an opening. The Local view is not drawn yet.
        Control global = live
            ? new Control { Name = "CoreOpening", MouseFilter = Control.MouseFilterEnum.Pass }
            : ChromeBody.PaneState("notdrawn", "Global view: the core is not loaded");
        frame.SetMainViews(global, ChromeBody.PaneState("notdrawn", "Local view: not drawn yet"));

        // ADR-D02's build (B4): with D02 on, its draft rows follow the table's and the Jumble rows show their display names.
        // ADR-D03 (A0): its draft rows follow D02's, with D02 on only; the palette marks each one "draft row".
        IReadOnlyList<string> d03Drafts = Array.Empty<string>();
        if (ShellJumble.On)
        {
            ShellJumble.AddRows(registry, folder);
            d03Drafts = ShellRows.AddDrafts(registry, folder);
            ChromeIcons.Faces = registry.Faces;
        }
        // Sample mode registers the draft rows Look Lab registers (Library branches, replay, preview sides, History and the
        // layout roll), so the sample's controls reach a row; the palette marks each one "draft row" (owner's bug list,
        // 26 November 2026: the Library branches would not open).
        string[] sampleDrafts = [];
        IReadOnlyList<string> previewDrafts = Array.Empty<string>();
        if (SampleOn)
        {
            var draftRows = File.ReadAllText(Path.Combine(folder, "command-rows-draft.json"));
            var drafts = new CommandRegistry();
            drafts.AddRows(draftRows);
            registry.AddRows(draftRows);
            sampleDrafts = drafts.Order.ToArray();
        }
        else if (live && ShellJumble.On)
        {
            previewDrafts = ShellPreview.AddRows(registry, folder);
        }
        // ADR-D03 A7 (CR-D03-4): the older draft rows that no step above registered, with D02 on outside sample mode.
        d03Drafts = [.. d03Drafts, .. ShellRows.AddOlderDrafts(registry, folder)];
        // B28: the research pane, a centre peer of the pair in Analyse; it registers its draft rows in either mode (C5-5),
        // and in sample mode reads the synthetic sample.
        ShellResearch.Load(frame, registry, folder, SampleOn, () => Moves?.Entries.Count ?? Feed.Last?.Moves.Length ?? 0);
        var keymap = Keymap.Load(Path.Combine(folder, "keymap.json"), registry);
        // ADR-D03 A13 (ADR-D03.7, .50): with D02 on, the D03 key overlay lies over the default keys: T and D are let go,
        // and the layout keys run layout-history rows, never workspace.set. Key sets and sample mode start from it.
        if (ShellJumble.On) keymap = Keymap.Load(Path.Combine(folder, RowsA.KeyOverlay), registry, keymap);
        // K2: the solver's start has no key and no menu entry for a row that only a sample carries out.
        if (ShellJumble.Solving) keymap = keymap.Without(SampleRows.Has);
        if (!workspaces.Stored.ContainsKey(WorkspaceSet.Parts)) keymap = keymap.WithoutLayout(WorkspaceSet.Parts);
        // K2 C1, C2: the solver's customisations lie over the layouts, the keys and the appearance that the program ships, once
        // every row is known. The row that prepares a waiting change again is a draft row beside them. A frame without the
        // core has no host to ask: it opened the file and went again.
        var overlay = ShellAdapters.Overlay.Session;
        Keymap shippedKeys = keymap;
        frame.SafeLook = live && overlay.SafeMode;
        if (live && overlay.Lay(workspaces, keymap, registry, look) is { } laid)
        {
            registry.Add(new ChromeCommand(OverlaySession.RetryRow, OverlaySession.RetryLabel, "view", ["any"], OverlaySession.RetryHelp));
            foreach (ChromeCommand row in OwnChanges.Rows) registry.Add(row);
            keymap = laid.Keys;
            frame.TakeWorkspaces(laid.Layouts, laid.Show);
            appearance.Edit(a => a.Restore(overlay.Look), true, true);
            frame.ApplyTokens(look.Resolve());
        }
        if (live) foreach (ChromeCommand row in OwnModules.Rows) registry.Add(row);
        if (live) foreach (ChromeCommand row in LeftPieces.Rows) registry.Add(row);
        if (live && !SampleOn) foreach (ChromeCommand row in ResearchDesk.WindowRows) registry.Add(row);
        var contextMenus = ShellJumble.On ? ContextMenuSet.Parse(File.ReadAllText(Path.Combine(folder, "context-menus.json")), registry, ShellJumble.Solving ? SampleRows.Has : null) : null;
        var helpCatalog = HelpCatalog.Load(Path.Combine(folder, "glossary-terms.json"), Path.Combine(folder, "help-figures.json"), registry);
        // ADR-D03 (E2): the Learn ladder, with D02 on only; without --d02 the pane is as it was.
        var learnPane = new LearnPane(new LearnModel(helpCatalog, findLadder: ShellJumble.On), () => frame.Tokens);
        frame.AddPane("reference", "Learn", learnPane);
        SampleMount? sample = null;
        ShellPreview? preview = null;
        // ADR-D01.74: the key map in either mode; outside sample mode the keymaps folder's key sets.
        KeyMapPanel? keyMap = null;
        KeySets? keySets = null;
        Action<Keymap>? keysTaken = null;
        LayoutTracker? layoutTracker = null;
        ShellCards? cards = null;
        Action? pickedTarget = null;
        var gallery = workspaces.Stored.ContainsKey(WorkspaceSet.Parts) ? new ComponentGallery(() => frame.Tokens, motions, palettes, iconSet, commandIcons, registry.Order.ToArray()) : null;
        if (gallery != null) frame.AddPane(WorkspaceSet.Parts, "Gallery", gallery);
        // ADR-D03 A22 (ADR-D01.18; D03-L-08): the palette's list, for the "Show all" row's gate (made below).
        PaletteModel? listed = null;
        // K2 P1: the rows of the session that the shell sends itself (SessionRows). Sample mode keeps its own history rows
        // and its own jobs; the picture is the core's in every mode.
        Shell? turns = live ? parent as Shell : null;
        _sessionOpen = () => turns?.SessionOpen == true;
        bool SessionRow(string command) => SessionRows.Handles(command) && (SampleOn ? turns != null && command == SessionRows.Reconnect : true);
        string? Unavailable(string command, string? argument) => command switch
        {
            // K2 P1: a package that is built answers for its rows first, then the session's receipts for its own.
            _ when ShellAdapters.Owner(command, argument) is { } package => package.Unavailable(command, argument),
            _ when ShellAdapters.Repairs.Handles(command) => ShellAdapters.Repairs.Unavailable(command, argument),
            // K2: then a row that only a sample carries out is not in the solver's start, whatever would answer for it below.
            _ when ShellJumble.Solving && SampleRows.Has(command) => NotHere,
            _ when SessionRow(command) => Feed.Why(command, argument, turns?.KeysWaiting == true),
            // B28: a research row naming a research object (or a tab row) is the research pane's. B29: the pane says
            // why one is unavailable (a start before its budget, the two CR-17 rows).
            _ when ShellResearch.Model is { } research && ResearchModel.Handles(command, argument) => research.Unavailable(command, argument),
            _ when ShellDocuments.Handles(command) => ShellDocuments.Unavailable(command, argument),
            _ when ShellSession.Handles(command) => ShellSession.Unavailable(command),
            _ when ShellExplore.Handles(command) => ShellExplore.Unavailable(argument),
            _ when ShellScene.Handles(command) => null,
            _ when preview != null && (ShellPreview.Handles(command) || ShellPreview.Cuts(command, argument)) => preview.Unavailable(command, argument),
            _ when ShellStatus.Handles(command) => null,
            // ADR-D03 A22: the finder with an argument opens over the selection it names, which only the sample has;
            // the "Show all" switch is a row of a palette that is open over a selection.
            "command.find" when argument != null => sample != null ? sample.Solve.SelectionReason(argument) : "it takes no argument here; type what you look for",
            PaletteSelection.ShowAllRow => listed?.Selection != null ? null : PaletteSelection.NotOver,
            "command.find" or "transient.close" or "help.open" or "motion.reduced.set" or "workspace.reset" => null,
            SessionLifecycle.Exit => null,
            "menu.context.open" when contextMenus != null => null,
            "target.current.set" when pickedTarget != null && argument == null => null,
            // K2 P4-09: Reset view is the window's own in every start, so it asks no switch.
            CameraRows.ResetRow when parent is Shell => CameraRows.ResetReason(argument, frame.LocalDrawn),
            _ when layoutTracker != null && LayoutTracker.Handles(command) => null,
            // ADR-D03 A17 (ADR-D03.49): with D02 on, radial.edit is a row of the D03 list, which gives its refusals.
            _ when command.StartsWith("radial.", StringComparison.Ordinal) && !(ShellJumble.On && command == RadialEdits.Row) => null,
            // ADR-D03 A13 (ADR-D03.50): theme and density are palette rows with no key; with no argument each steps on.
            // ADR-D03 A20 (D03-P-02): theme.select also takes a family's id, and an id that names none is refused.
            ThemeRows.Row when ShellJumble.On => ThemeRows.Reason(themes.Select(t => t.Id).ToArray(), argument),
            "density.preset.set" when ShellJumble.On => null,
            // ADR-D03 C19 (ADR-D03.4, .5): the record write's two layout forms, "Save as" and the session's switch.
            "workspace.set" when frame.Keeps != null && LayoutKeeps.SaveName(argument) is { } saveName => LayoutKeeps.NameReason(saveName, frame.PresetNames),
            "workspace.set" when frame.Keeps is { } kept && argument != null && argument.StartsWith(LayoutKeeps.SessionArgument, StringComparison.Ordinal) => kept.SwitchReason(argument),
            "workspace.set" or "theme.select" or "density.preset.set" => argument != null ? null : "it needs an argument; choose one of its rows",
            // B9: the naming and threshold draft rows work; the other draft rows wait for their steps.
            _ when Tuning != null && Tuning.Handles(command) => Tuning.Unavailable(command, argument),
            _ when Jumble != null && Jumble.Handles(command) => Jumble.Unavailable(command, argument),
            _ when cards != null && ShellCards.Handles(command) => cards.Unavailable(command, argument),
            // ADR-D01.68: the setup rows run on the sample's solving surface, D02 on or off.
            _ when sample != null && SetupSearch.Ids.Contains(command) => sample.Unavailable(command, argument),
            // ADR-D01.74: the key set row runs where key sets are loaded: the sample's presets, or the keymaps folder's.
            "keymap.preset.set" => KeySets.Unavailable(sample != null ? sample.Scripts.Presets : keySets?.Names, argument),
            _ when ShellJumble.On && ShellJumble.Drafts.Contains(command) => ShellJumble.DraftReason,
            _ when sample != null && sample.Handles(command) => sample.Unavailable(command, argument),
            // ADR-D01's Local row: the Local hide, where the frame draws Local (the D02 product).
            ViewPanes.LocalRow => frame.LocalDrawn ? null : ViewPanes.NotDrawn,
            ViewChoice.GlobalRow => null,
            // ADR-D03 (A0): the tracks' rows, after every existing arm, with D02 on only.
            _ when ShellRows.Answers(command, argument) => ShellRows.Unavailable(command, argument),
            _ => NotHere,
        };
        // ADR-D01.39: the explore state's gate runs first for every caller; it adds a refusal, never removes one.
        // K2 P1: whoever wrote a reason, it reaches the solver in plain words (RowWords).
        _carries = Unavailable;
        var explored = ShellExplore.State.Compose(Unavailable, registry);
        // K2: and in the solver's start a row that this build has not says what to do instead (Instead).
        string? gated(string command, string? argument) =>
            ShellJumble.Solving ? Instead.Told(command, RowWords.Plain(explored(command, argument))) : RowWords.Plain(explored(command, argument));
        _unavailable = gated;
        // K2 P4-02: what the preview asks besides, such as a repair's list, is no call of the row that staged it.
        long besides = 0;
        // K2 P4-02: what a press does is said here, whoever asks. Without the shell nothing moves under a press.
        var window = parent as Shell;
        var presses = new Presses(gated, () => window?.Seen() ?? default, () => window?.Stands() ?? default, () => ((ISessionHost?)window)?.Opening ?? 0);
        var commands = new PaletteModel(registry, keymap, gated);
        listed = commands;
        var palette = new CommandPalette(commands, () => frame.Tokens);
        palette.DraftRows.UnionWith(sampleDrafts);
        palette.DraftRows.UnionWith(previewDrafts);
        palette.DraftRows.UnionWith(d03Drafts);
        palette.DraftRows.UnionWith(ShellResearch.DraftIds);
        palette.DraftRows.Add(OverlaySession.RetryRow);
        palette.DraftRows.UnionWith(OwnChanges.Rows.Concat(OwnModules.Rows).Concat(LeftPieces.Rows).Concat(ResearchDesk.WindowRows).Select(row => row.Id));
        // K2: what no build has answered yet is not offered to the solver. A row of the command table stays, with its reason.
        if (ShellJumble.Solving) commands.Leaves = row => palette.DraftRows.Contains(row.Command) && RowWords.Plain(Unavailable(row.Command, row.Argument)) == NotHere;
        palette.Contexts = () => frame.KeyPort?.GuiGetFocusOwner() is TextEdit ? [Editor.EditorPlace.Pane, .. frame.KeyContexts()] : frame.KeyContexts();
        frame.Overlays.AddChild(palette);
        // The acceptance run of 8 December 2026 (A15): the key's notice "Space · Find command" stood after the palette
        // had closed; it is withdrawn when the palette closes, and a notice a row said since is kept.
        palette.Closed += () => frame.Unsay(line => line.EndsWith(KeyNotice.Separator + registry.Commands["command.find"].Label, StringComparison.Ordinal));
        var sheet = new ShortcutSheet(registry, keymap, () => frame.Tokens);
        frame.Overlays.AddChild(sheet);
        var helpCard = new HelpCard(() => frame.Tokens);
        frame.Overlays.AddChild(helpCard);
        var radial = new RadialOverlay(registry, gated, () => frame.Tokens);
        frame.Overlays.AddChild(radial);
        // ADR-D03 A15 (ADR-D03.47): the Grip frame radial opens at the pointer, as a keymap radial does.
        if (ShellJumble.On) RowsA.OpenRadial = menu => radial.Open(menu, frame.LocalPointer);
        // ADR-D03.17 by a key: the flip lasts while the key that ran its row stays down.
        var keyHold = new KeyHold { Name = "KeyHold" };
        frame.AddChild(keyHold);
        var contextMenu = contextMenus == null ? null : new ContextMenuOverlay(registry, gated, () => frame.Tokens);
        if (contextMenu != null) frame.Overlays.AddChild(contextMenu);
        frame.OverlayCommands.Add("transient.close");
        frame.OverlayCommands.Add("help.open");
        frame.OverlayCommands.Add("command.find");
        frame.OverlayCommands.Add(PaletteSelection.ShowAllRow);
        // Every keymap change reaches each reader of the keys; keysTaken adds the readers made later.
        void TakeKeys(Keymap k) { keymap = k; frame.Keys = k; commands.Keymap = k; sheet.Keymap = k; keysTaken?.Invoke(k); }
        if (SampleOn)
        {
            sample = Sample = new SampleMount(frame, registry, keymap, ProjectSettings.GlobalizePath("res://sample-root"),
                id => motions.Seconds(id, design, look.ReducedMotion), Execute,
                TakeKeys, palette, sheet, layouts);
            sample.Look = appearance;
            sample.Solve.Strip.Motions = motions;
            // ADR-D01.70: the shell's History draws its entries' effect signatures in the sample rail's order.
            history!.RailOrder = sample.Solve.LibraryView.RailOrder;
            sample.Solve.Rail.OrderChanged += history.Refresh;
            history.Refresh();
        }
        // ADR-D01.74: outside sample mode the key map's key is the key list's (Shift+/), so F1 keeps contextual
        // help; its List button opens the list, and the key sets are the keymaps folder's presets.
        if (sample == null)
        {
            keyMap = new KeyMapPanel(frame, registry) { ShowArgument = HelpCatalog.Keys, Refuses = (row, argument) => gated(row, argument) is { } why && why != HostPreview.KeysFirst ? why : null, SeatsTurn = () => ShellJumble.Host?.Naming.Named != null };
            keyMap.List += sheet.Open;
            frame.Overlays.AddChild(keyMap);
            keySets = KeySets.Load(Path.Combine(folder, "keymaps"), registry, keymap);
        }
        else
        {
            keyMap = sample.Keys;
        }
        // K2 P2: the letters and digits go to the view that was chosen, and one table says who gets a key or a press.
        Routes = new WindowInput(frame, () => keyMap, () => Tuning, WindowInput.Measured);
        // K2 P0 (R4 of ADR-D03's acceptance): the window's lost focus lets a held radial menu and a held key map go; their
        // keys' releases never arrive. The endless time keeps the release from being the short press that pins the map.
        keyHold.FocusLost += () =>
        {
            if (radial.Held) radial.Close();
            if (keyMap is { Shown.Held: true }) keyMap.Shown.Release(double.PositiveInfinity);
        };
        // ADR-D03 A8: keyboard.disclosure.set acts on this key map (RowsA, D02 on).
        RowsA.Keys = keyMap;
        // ADR-D03 A7 (D03-P-02): file.keymap.apply applies a key set file as one layout-history step (ADR-D01.14).
        RowsA.KeySetNames = () => sample != null ? sample.Scripts.Presets : keySets?.Names;
        RowsA.ApplyKeySet = name => KeySets.AsLayoutStep(sample != null ? sample.Demo.Tracker : layoutTracker, () => UseKeySet(name));
        // ADR-D03 track E, M2's start (Fable's answer; integrator's exception): the levels the ladder's store marks passed
        // start opened and used in the key map's disclosure, so their keys read quiet; the rest start unopened.
        if (ShellJumble.On && learnPane.Ladder is { } startLadder && keyMap != null) startLadder.StartDisclosure(keyMap.Disclosure, keymap.Bindings);
        // K2 gap package 11: one list of problems for all who write it: the documents, the live editor and the program's own failures.
        FeedbackModel problems = sample?.Inspect.Feedback ?? LiveProblems(frame);
        DocumentProblems.Mount(problems, sample == null ? Feed.Console : null);
        ShellDocuments.Load(frame, registry, sample);
        ShellSession.Load(frame, registry, sample, history, Feed, (row, argument) => ExecuteAt(row, argument, null, UserEvent.Click("session timer")));
        ShellExplore.Load(frame);
        // Failures show in Problems with the error lamp, in every mode, and go to the run's errors.log.
        ChromeErrors.Mount(frame, problems, "shell",
            System.Environment.GetEnvironmentVariable("M600_EVENTS_DIR") is { Length: > 0 } events ? Path.Combine(events, "errors.log") : null);

        void ApplyLook(bool rebuild, bool scene)
        {
            if (look.ReducedMotion && !frame.Tokens.ReducedMotion)
            {
                (parent as Shell)?.FlushMotion(reduced: true);
                foreach (var overlay in frame.Overlays.GetChildren().OfType<ChromeOverlay>()) overlay.FinishOpening();
            }
            if (gallery != null) gallery.Motion.Rewards = look.Rewards;
            // E8: with rewards off, the Learn card's reward surface keeps its place and hides its words. K2 SM-01: each occasion
            // has a switch of its own.
            learnPane.Marks = look.Marks;
            learnPane.Rewards = look.Rewards;
            ShellAdapters.Record.Rewards = look.Marks(Occasions.Whole);
            frame.ApplyTokens(look.Resolve(), rebuild);
            _style.Follow(frame.Tokens);
            if (history != null && history.Rewards != look.Marks(Occasions.Orbit))
            {
                history.Rewards = look.Marks(Occasions.Orbit);
                history.Refresh();
            }
        }
        // K2 SM-12: the program's own settings, kept after each change; safe mode has them too, and sample data does not.
        OwnSettings? own = live && !SampleOn ? RowsSettings.Follow(frame, appearance, Feed, overlay) : null;
        appearance.Changed += ApplyLook;
        if (own != null) appearance.Edit(own.Lay, true, true);
        ShellScene.Load(frame, palettes, StylePalette.Parse(paletteFile), () => (look.Family, look.SceneLook),
            name => appearance.Edit(a => a.SetSceneLook(name), true, true));
        appearance.Changed += (rebuild, scene) => ShellScene.Refresh();
        var (style, noStyle) = StyleOn.Asked(System.Environment.GetEnvironmentVariable("M600_STYLE"), System.Environment.GetEnvironmentVariable("M600_UNIT"));
        if (style != null) PutStyle(style); else if (noStyle != null) Safe.Report(noStyle);
        int Dense() => design.Densities.ToList().IndexOf(look.Density);
        int dense = Dense();
        // What a solve brings along as the window opens it, or takes away again, is no change of the solver's.
        appearance.Changed += (_, _) =>
        {
            int was = dense;
            dense = Dense();
            if (was != dense && !overlay.TakesUp) DensityChanged?.Invoke(was, dense);
        };
        if (ShellJumble.On) ShellStatus.Load(frame, folder);
        void NextPreset()
        {
            var all = themes.SelectMany(t => ThemeFamily.SceneLooks.Select(l => (t.Id, Look: l))).ToArray();
            var at = (Array.FindIndex(all, x => x.Id == look.Theme && x.Look == look.SceneLook) + 1) % all.Length;
            appearance.Edit(a => { a.SetTheme(all[at].Id); a.SetSceneLook(all[at].Look); }, true, true);
            frame.Say($"preset {at + 1}/{all.Length}: {look.Family.Name} · {look.SceneLook}");
        }
        void NextDensity() => appearance.Edit(a => a.SetDensity(design.Densities[(design.Densities.ToList().IndexOf(a.Density) + 1) % design.Densities.Count]), true, false);
        void Execute(string command, string? argument) => ExecuteAt(command, argument, null);
        // ADR-D03 C24 (ADR-D01.41; D03-C-04): a click on the link's mark, on either frame, runs camera.link. Only
        // where the row is registered (D02 on): without it the mark takes no click and is as it was.
        if (d03Drafts.Contains(ViewLink.Row)) ViewLink.TakeClicks(frame, () => Execute(ViewLink.Row, null));
        // ADR-D01.74: a key set change never changes a key's meaning silently: the status line names each key it gave
        // another meaning, and the key map marks them until it has been shown with them.
        void UseKeySet(string? name)
        {
            if (sample != null)
            {
                IReadOnlyList<string> all = sample.Scripts.Presets;
                sample.Scripts.SetPreset(name ?? all[(all.ToList().IndexOf(sample.Scripts.Preset) + 1) % all.Count]);
            }
            else if (keySets != null)
            {
                Keymap before = keymap;
                TakeKeys(keySets.Choose(name));
                if (keyMap != null) keyMap.KeySet = keySets.Name;
                frame.Say(KeyMapModel.Said(keySets.Name, KeyMapModel.Changes(before, keymap, registry)));
            }
        }
        void ExecuteAt(string command, string? argument, Vector2? pointer, UserEvent? asked = null)
        {
            // K0: a room is changed by one row, which has no undo and stands in no history (ADR-D03.7); an older call is led to it.
            if (ShellJumble.On && Rooms.Older(command, argument)) command = Rooms.Row;
            if (asked != null) overlay.LayoutInput(asked);
            // K2 P4-02: a press is for what the solver saw, so that is taken before anything that waits goes to the session. A
            // key that waited itself has its turn now, and what waits behind it stays behind it.
            RowPress press = presses.Take(command, argument, asked?.Saw);
            if (asked is not { Queued: true } && (registry.Commands[command].Kind == "commit" || command is "session.resume" or "explore.set" or "operation.phase.append_twist"))
                (parent as Shell)?.FlushMotion();
            if (ShellJumble.On) ShellGrip.CancelGesture();
            // ADR-D03 A11 (ADR-D03.53): any row other than the stop key's own lets a standing stop arm go.
            if (command != KeyMapModel.StopRow) _stopArm?.Disarm();
            // ADR-D03 B8 (ADR-D03.29): a changed strip cell keeps its edge until the next command, whichever row that is.
            _strip?.Settle();
            // K2 P2: a key that was on its way has opened another solve, and this row was asked for in the one before it.
            if (turns?.FollowSolve() == true)
            {
                frame.Say($"{registry.Commands[command].Label}: {SessionRows.OtherSession}", true);
                return;
            }
            // K2: while a long act runs the session cannot say what stands, and takes no other act.
            if ((turns?.Held(command) ?? presses.Old(press)) is { } old)
            {
                frame.Say($"{registry.Commands[command].Label}: {old}", true);
                preview?.Refused(command, old);
                return;
            }
            if (gated(command, argument) is { } why)
            {
                frame.Say($"{registry.Commands[command].Label}: {why}", true);
                preview?.Refused(command, why);
                return;
            }
            // S7.6: the commit key answers the press, before the session has done anything.
            if (command is ShellPreview.CommitRow or RowsA.CommitRow) frame.Pressed(Parts.Commit, "in");
            // K2 P0 (R5 of ADR-D03's acceptance): the console's echo says that a call ran, so it follows the row's handler,
            // and a call that its handler refused is not echoed. A script row's own commands are echoed first; a program's
            // run is echoed at its turn (LabScripts).
            bool script = command.StartsWith("script.", StringComparison.Ordinal); int saidBefore = frame.Said;
            if (script) Echo(command, argument);
            long sentBefore = Sent() - besides;
            switch (command)
            {
                case var built when ShellAdapters.Owner(built, argument) is { } package: package.Execute(command, argument, asked); break;
                case var repairs when ShellAdapters.Repairs.Handles(repairs): ShellAdapters.Repairs.Execute(command, argument, asked); break;
                case var ofSession when SessionRow(ofSession): SendRow(command, argument, asked); break;
                // ADR-D03 A1 (D03-P-27): a press in the shell's History dock acts on the history that dock shows (ADR-D01.15):
                // its own view rows go to the track that carries them out on this dock, before sample mode's History.
                case var own when asked == RowsA.DockPress && ShellRows.Handles(own, argument): ShellRows.Execute(command, argument, asked); break;
                case var p when preview != null && (ShellPreview.Handles(p) || ShellPreview.Cuts(p, argument)):
                    preview.Execute(command, argument, asked);
                    break;
                // B28: the research rows (a rename is workspace.set research.names:<ref>=<name>), before workspace.set.
                case var research when ShellResearch.Model != null && ResearchModel.Handles(research, argument):
                    ShellResearch.Execute(frame, command, argument);
                    // B29: a research row run from another layout (the palette, a script) brings its pane into view.
                    if (ShellResearch.Pane is { } shown && GodotObject.IsInstanceValid(shown) && !shown.IsVisibleInTree())
                    {
                        Execute("workspace.set", "layout:analyse");
                    }
                    break;
                case var document when ShellDocuments.Handles(document):
                    ShellDocuments.Execute(frame, command, argument);
                    break;
                case var session when ShellSession.Handles(session):
                    ShellSession.Execute(frame, command, argument);
                    break;
                case var explore when ShellExplore.Handles(explore): ShellExplore.Execute(frame, argument); break;
                case var scene when ShellScene.Handles(scene): ShellScene.Execute(frame, command, argument); break;
                case var status when ShellStatus.Handles(status): ShellStatus.Execute(command, argument); break;
                case "command.find" when argument != null && sample != null && asked?.Kind == "key": palette.OpenOver(sample.Solve.SelectionOf(argument), true); break;
                case "command.find" when argument != null && sample != null: palette.OpenOver(sample.Solve.SelectionOf(argument)); break;
                case "command.find": palette.Open(asked?.Kind == "key"); break;
                case PaletteSelection.ShowAllRow: palette.SetShowAll(!commands.ShowAll); break;
                // K2 P2 (the owner's pick B1.7): the keys that choose a view. A chosen view shows, so Local comes back.
                case ViewChoice.GlobalRow: Routes.Choose(ViewChoice.Global); break;
                case ViewPanes.LocalRow when argument == ViewChoice.Choose: frame.LocalHide.Set(false); Routes.Choose(ViewChoice.Local); break;
                case ViewPanes.LocalRow: frame.LocalHide.Toggle(); frame.Say(frame.LocalHide.Hidden ? "Local hidden" : "Local shown"); break;
                case "keymap.preset.set": UseKeySet(argument); break;
                case "menu.context.open" when contextMenu != null && contextMenus != null:
                    Vector2 at = argument switch
                    {
                        "global" => frame.Global.GetGlobalRect().GetCenter() - frame.GlobalPosition,
                        "local" => frame.Local.GetGlobalRect().GetCenter() - frame.GlobalPosition,
                        _ => pointer is { } point ? point - frame.GlobalPosition : frame.GetLocalMousePosition(),
                    };
                    contextMenu.Open(ShellPick.Selection == null ? contextMenus.View : contextMenus.Pick, keymap, at, asked?.Kind == "key");
                    break;
                case "target.current.set" when pickedTarget != null && argument == null: pickedTarget(); break;
                case CameraRows.ResetRow when parent is Shell pictured:
                    string opened = CameraRows.Resets(argument, ReferenceEquals(frame.RoutedView, frame.Local) ? ViewPresets.Local : ViewPresets.Global);
                    frame.Say(CameraRows.Opened(opened, pictured.ResetView(opened)));
                    break;
                case "help.open":
                    // K2 P0 (R7 of ADR-D03's acceptance): F1 answers for the control under the pointer, else for the focused
                    // one, and with no help for it says so. It opens the palette no more (ADR-D02.12's F1 route).
                    var topic = HelpRoute.Topic(argument, HelpTopics.At(frame.KeyPort), HelpTopics.Of(frame.KeyPort.GuiGetFocusOwner()));
                    // ADR-D01.74: the key list's topic pins the key map, or lets it go; its List button opens the list.
                    if (topic == HelpCatalog.Keys) { if (keyMap != null) keyMap.Shown.Pin(!keyMap.Shown.Pinned); else if (sheet.IsOpen) sheet.Close(); else { sheet.Open(); if (asked?.Kind == "key") sheet.FinishOpening(); } }
                    else if (topic == null) frame.Say(HelpRoute.None, true);
                    else if (helpCatalog.Resolve(topic) is { } resolved)
                    {
                        helpCard.Open(helpCatalog.Card(resolved), frame.GetLocalMousePosition(), asked?.Kind == "key");
                        HelpOpened?.Invoke(resolved.Id);
                    }
                    else frame.Say("No help topic named " + topic, true);
                    break;
                case var menu when keymap.Radials.ContainsKey(menu):
                    radial.Open(sample != null ? sample.WithContext(keymap.Radials[menu]) : keymap.Radials[menu], frame.LocalPointer, asked?.Kind == "key");
                    break;
                case "transient.close":
                    // One Escape does one thing: it closes the topmost transient, and cancels only when none is open
                    // (ADR-D01.26). An open overlay closes first: it holds the keys. Then the pinned key map lets go.
                    if (frame.OpenOverlay is { } open) open.Close();
                    else if (ShellAdapters.Record.Escape()) { }
                    else if (keyMap is { Shown.Pinned: true }) keyMap.Shown.Pin(false);
                    // Q2.1: a side panel that lies over the views lies under the key map.
                    else if (frame.CloseDrawer()) { }
                    // ADR-D01.50: Esc reverts the tuning panel's live change and is spent on it; the other transients
                    // close only when no change is pending.
                    else if (Tuning != null && Tuning.Escape()) { }
                    // K2 P7: then the turn that was let go comes down, before anything that may stand longer.
                    else if (ShellSlice.Escape()) { }
                    // ADR round, P1: what the row of steps has that is not kept.
                    else if (ShellAdapters.Steps.Escape()) { }
                    // K2 P2 (the owner's pick B1.3): then the preview goes, before any job's stop is made ready (EscOrder).
                    else if (_preview is { Pending: true }) ExecuteAt(ShellPreview.CancelRow, null, null, asked);
                    else if (ShellAdapters.Rail.Escape()) { }
                    // Then the script that waits for a click waits no more.
                    else if (ShellAdapters.Views.Escape()) { }
                    // ADR-D03 A11 (ADR-D03.53): with D02 on the first Esc arms the job's stop and the second stops it.
                    // K2 P1: outside sample mode the jobs are the session's.
                    else if (sample != null ? (sample.Inspect.Feedback.ArmsFirst ? EscStops(sample.Inspect.Feedback) : sample.Inspect.Feedback.CancelLatest()) : (Feed.Jobs.Feedback.ArmsFirst ? EscStops(Feed.Jobs.Feedback) : Feed.Jobs.Feedback.CancelLatest())) { }
                    else if (frame.Model.FocusMode) frame.Model.SetFocusMode(false);
                    else if (frame.Model.PairMaximised) frame.Model.SetPairMaximised(false);
                    break;
                case "workspace.set" when argument == "layout:focus": frame.Model.SetFocusMode(!frame.Model.FocusMode); break;
                case "workspace.set" when argument == "layout:maximise": frame.Model.SetPairMaximised(!frame.Model.PairMaximised); break;
                // The layout reset button and the row are one path (owner's bug list, 26 November 2026).
                case "workspace.reset": ShellAdapters.LayoutBack(frame, null); break;
                // C19: "Save as" writes the user's store and the frame shows the saved layout; the switch says its state.
                case "workspace.set" when frame.Keeps != null && LayoutKeeps.SaveName(argument) is { } saveName:
                    if (frame.SaveWorkspace(saveName) is { } unsaved) frame.Say(unsaved, true);
                    break;
                case "workspace.set" when frame.Keeps is { } kept && LayoutKeeps.SwitchOf(argument) is { } load: frame.Say(kept.SetLoadSession(load)); break;
                case var layout when layoutTracker != null && LayoutTracker.Handles(layout):
                    // The outside review's U-13: a step that was taken withdraws the notice of the layout it left
                    // ("Applied the layout Stacked" beside the views side by side); the layout line says the rest.
                    // Any other notice stays: a warning that stands is not the layout's to take away.
                    if (layoutTracker.Execute(command, argument) is { } still) frame.Say(still, true); else frame.Unsay(LayoutPreviews.IsApplied);
                    break;
                case "workspace.set":
                    if (!frame.SelectWorkspace(argument!.Substring(argument.IndexOf(':') + 1))) frame.Say("No workspace is named " + argument, true);
                    break;
                case SessionLifecycle.Exit:
                    if (asked == null) frame.Say($"{registry.Commands[command].Label}: {SessionGate.SolverOnly}", true);
                    else ShellAdapters.Lifecycle.Leave();
                    break;
                case "motion.reduced.set": RowsSettings.Edit("reduced_motion", asked, appearance, a => a.ReducedMotion = argument == null ? !a.ReducedMotion : argument == "on", true, false); break;
                case "theme.select" when argument == "preset.next": NextPreset(); break;
                case "theme.select": appearance.Edit(a => a.SetTheme(ThemeRows.Family(themes.Select(t => t.Id).ToArray(), a.Theme, argument)), true, true); break;
                case "density.preset.set": NextDensity(); break;
                // The reset row also takes role=reset. The tuning panel appends =reset to the role it receives.
                case "token.override.reset" when Tuning != null && argument?.Trim() is { } reset && reset.EndsWith("=reset", StringComparison.Ordinal):
                    Tuning.Execute(command, reset[..^"=reset".Length]); break;
                case var tuned when Tuning != null && Tuning.Handles(tuned): Tuning.Execute(command, argument); break;
                case var jumble when Jumble != null && Jumble.Handles(jumble): Jumble.Execute(command, argument); break;
                case var card when cards != null && ShellCards.Handles(card): cards.Execute(command, argument); break;
                case var handled when sample != null && sample.Handles(handled): sample.Execute(command, argument); break;
                // ADR-D03 (A0): the tracks' rows, after every existing arm, with D02 on only.
                case var d03 when ShellRows.Handles(d03, argument): ShellRows.Execute(command, argument, asked); break;
            }
            // K2 P2: whichever call of the host the row made, the keys on their way may have ended with it.
            turns?.FollowSolve();
            // Q3.1: a press of the row's button or key that was carried out: its short name goes when it is known.
            if (ButtonNames.IsUse(asked) && !CallResult.Refused(saidBefore, (frame.Said, frame.Message, frame.MessageWarns)))
                ButtonNames.Record(look.ButtonNames, registry.Faces, command, argument);
            // K2 P1: a call that went to the session is echoed from its receipt, so one that still runs is not echoed yet; any
            // other by its handler's result. The receipt of a key that was on its way says nothing of this call.
            sentBefore += besides;
            if (sample == null && Sent() != sentBefore) return;
            // K2 P2: a switch of the solve is echoed from its opening receipt, and a question that it asks first is no run.
            if (ShellAdapters.Owner(command, argument) is ILifecycleAdapter or IStripAdapter { Reads: true }) return;
            if (!script && !CallResult.Refused(saidBefore, (frame.Said, frame.Message, frame.MessageWarns))) Echo(command, argument);
        }
        // The console's echo of a call the window carried out itself: the sample's console, or the session's.
        void Echo(string command, string? argument)
        {
            if (sample != null) sample.Echo(command, argument);
            else Feed.Console.Log(CallLine.Echo(command, ResearchDesk.IsPathRow(command) ? FileChoice.Redacted(argument) : argument));
        }
        // K2 P1: the calls that went to the session so far: the gate's, and those the preview sends itself.
        long Sent() => turns?.Gate?.Sent ?? Feed.Invoked;
        // K2 P1: a row of the session, from the palette, a dock, a menu, a key of a preset or a script, with the solver's action
        // that raised it. The host's own chords go to the session's key queue instead (Shell.SendTurn).
        void SendRow(string command, string? argument, UserEvent? asked)
        {
            string? why = turns?.Gate is { } gate ? gate.Run(command, argument, asked, gated) : gated(command, argument);
            if (RowWords.Plain(why) is { } words) frame.Say($"{registry.Commands[command].Label}: {words}", true);
        }
        // ADR-D03 A11 (ADR-D03.53): Esc with nothing open and a job running. The first press arms the stop of the job
        // started last and stops nothing; the second stops the armed job. The notice names the job; the key names itself.
        bool EscStops(FeedbackModel feedback)
        {
            TaskItem? job = feedback.Tasks.LastOrDefault(t => t.State == TaskState.Running);
            // K2 P2: an Esc that comes before a frame has shown the readiness stops nothing.
            if (Routes.TooSoon(feedback.Armed)) return true;
            switch (EscArm.Press(feedback))
            {
                case EscStep.Armed: Routes.Readied(feedback.Armed); frame.Say(EscArm.ArmedWords(job!)); return true;
                // K2 P1: a host's job has stopped only once the host says so.
                case EscStep.Stopped when feedback.Asks != null: if (EscArm.AskedWords(feedback, job!) is { } asked) frame.Say(asked); return true;
                case EscStep.Stopped: frame.Say(EscArm.StoppedWords(job!)); return true;
                default: return false;
            }
        }
        if (ShellJumble.On && sample != null)
        {
            FeedbackModel jobs = sample.Inspect.Feedback;
            jobs.ArmsFirst = true; _stopArm = jobs;
            if (keyMap != null) keyMap.StopArmed = () => jobs.Armed != null;
            // ADR-D03 B7, B8 (ADR-D03.28, .29): the strip's cells read their sentences, and a change says who made it.
            _strip = sample.Solve.Demo; sample.Solve.Strip.Reads = true;
            // ADR-D03 D8: the rail's screen text names all 35 cells, each by the name a click by text takes.
            sample.Solve.Rail.NamesAll = true;
            // ADR-D03 B12 (ADR-D03.32): the Draft line and the commit bar are one line, two at the compact density.
            if (sample.Solve.Both is { } commitLine) commitLine.OneLine = true;
            // ADR-D03 D7 (ADR-D03.54; T5-Q10): a stopped job's Tasks row offers Rerun; each origin's host runs it again.
            SampleMount mount = sample;
            jobs.Reruns["script"] = mount.Scripts.Rerun; jobs.Reruns["tasks"] = _ => mount.Inspect.StartTask();
            // ADR-D03 D6 (ADR-D03.36, .37; T4-Q1, T4-Q7): the command bar opens in the status line of the view it is
            // routed to, without dimming, and its call is echoed there with what the row's handler said.
            CommandBar commandBar = sample.Scripts.Bar; ViewFrame? barView = null; int barSaid = 0;
            commandBar.Place = () => { barView = frame.RoutedView; return barView.FooterRect; };
            commandBar.Entering += _ => barSaid = frame.Said;
            commandBar.Ran += typedLine =>
            {
                bool spoke = frame.Said != barSaid;
                TypedCall? typedCall = CallLine.Read(typedLine, registry);
                frame.SayIn(barView, KeyNotice.Bar(typedCall != null ? CallLine.Echo(typedCall.Command, typedCall.Argument) : typedLine,
                    typedCall != null ? registry.Commands[typedCall.Command].Label : null, spoke ? frame.Message : null, CallResult.Refused(barSaid, (frame.Said, frame.Message, frame.MessageWarns))), spoke && frame.MessageWarns);
            };
            // C8 (ADR-D03.21): each view draws the block map of the solver's blocks.
            sample.Solve.DrawsBlocks = true;
            // D15 (ADR-D03.23): the placeholder instruments on the rail's cells and on the Library's set rows.
            sample.Solve.Rail.Instruments = true; sample.Solve.LibraryView.SetKinds = true;
            // C22 (ADR-D03.23): a block's state marks beside its outline in each view and before its Library row's name.
            sample.Solve.DrawsBlockMarks = true;
            // C11 (ADR-D03.15): a Local plan sets the shell's own framing rule, and its pending overlay is the script
            // overlay the preview already has: the row runs where the two differ and a preview can show one.
            if (sample.Scripts.Plans is { } plans)
            {
                plans.Framing = ShellLocal.Plan;
                plans.Changed += () =>
                {
                    if (_preview is { } shown && shown.ScriptOverlay != plans.Current.Pending) Execute(ShellPreview.OverlayRow, null);
                };
            }
            // C10 (ADR-D03.24): each main view draws the state arrow, by the case of its own two points.
            sample.DrawArrows(() => ShellHopf.Drawn == ShellHopf.Rings ? "rings" : ShellHopf.Drawn == ShellHopf.Sheet ? "sheet" : "chain");
            // C14 (ADR-D03.16): a selected entry of the sample's History drives the history view and the main pair's
            // outline of the pieces it moved, where they are now. Hover drives nothing, and the pair stays committed.
            // The style asks for the pieces each time it is sent, so the outline follows the bound state as well.
            HistoryPanel sampleHistory = sample.Demo.History;
            ShellStyle.MovedNow = () => HistoryViews.Moved(sampleHistory.Moves, sampleHistory.Selected, StatusDraft.Map(), ShellStyle.PieceCount);
            // C15 (ADR-D03.17): the free views' sources and pins, and the held flip on the sample's preview view.
            var freeViews = new FreeViews();
            RowsC.Views = freeViews;
            // U-9: a layout that names the history view opens it again, except in a Jumble session, which has none.
            RowsC.HistoryView = HistoryViewPanel.Follow(frame, sampleHistory, freeViews, _ => ShellStyle.Invalidate(), ShellStyle.MovedNow,
                () => !ShellLocal.Plan.Jumble);
            sample.Demo.PreviewView.Flips = true; sample.Demo.PreviewView.Refresh();
            RowsC.Compared = () => sample.Demo.Preview;
            // C20 (ADR-D03.6): applying a prepared layout is one named step of the sample's layout history.
            RowsC.LayoutStep = (name, change) => sample.Demo.Tracker.Run(name, change);
            RowsC.LayoutSteps = () => (sample.Demo.Layout.Steps.Count, sample.Demo.Layout.Cursor >= 0 ? sample.Demo.Layout.Steps[sample.Demo.Layout.Cursor].Name : null);
            // C19 (ADR-D03.5): the sample session holds a layout for Gallery, which takes effect when Gallery first
            // opens; and the sample store holds two layout files for file.layout.check, one of them damaged.
            if (frame.Keeps is { } layoutKeeps)
            {
                if (LayoutKeeps.SampleSession(frame.Workspaces) is { } left) layoutKeeps.SetSession(LayoutKeeps.SampleLayout, left);
                foreach (var file in LayoutKeeps.SampleFiles(frame.Workspaces)) RowsC.LayoutFiles.Write(file.Key, System.Text.Encoding.UTF8.GetBytes(file.Value));
            }
            // C17 (ADR-D03.10, .53): the sample's jobs show on their panels' tabs. Tasks is busy with a running task and
            // Scripts with a running script; the armed stop closes the ring; Cancel beside the tab stops that job.
            var jobPanels = new Dictionary<string, string>(StringComparer.Ordinal) { ["tasks"] = "tasks", ["script"] = "scripts" };
            PanelStates panelStates = frame.PanelStates;
            jobs.Changed += () => PanelJobs.Show(panelStates, jobs, jobPanels);
            panelStates.Asked += (id, action) => { if (action == PanelStates.Cancel && PanelJobs.Cancel(panelStates, jobs, id) is { } cancelled) frame.Say(cancelled); };
            PanelJobs.Show(panelStates, jobs, jobPanels);
        }
        AttachFeed(history, Execute, live && sample == null, keyMap, registry, (row, argument, asked) => ExecuteAt(row, argument, null, asked),
            () => turns is { SessionOpen: true } open ? ((ISessionHost)open).Prepare() : null);
        Run = Execute;
        WhyNot = Why;
        _openContextMenu = contextMenu == null ? null : at => ExecuteAt("menu.context.open", null, at);
        if (ShellResearch.Pane is { } researchPane)
        {
            researchPane.Command += (row, argument) => ExecuteAt(row, argument, null, UserEvent.Click("research pane"));
        }
        // The palette never commits a preview: it passes no user event for either commit row (PV-7).
        // K2 P4-02: an open menu shows what was there when it opened, so its entry is a press for that.
        Sight menuSaw = default;
        foreach (ChromeOverlay menu in frame.Overlays.GetChildren().OfType<ChromeOverlay>()) menu.Opening += () => menuSaw = presses.Look();
        palette.Run += row => ExecuteAt(row.Command, row.Argument, null,
            row.Command is ShellPreview.CommitRow or RowsA.CommitRow ? null : UserEvent.Click("command palette") with { Saw = menuSaw });
        // ADR-D03 A17 (ADR-D03.49): the palette's row menu adds its row to a radial menu, where the sample store keeps the keys.
        if (ShellJumble.On && sample != null)
        {
            palette.RadialTargets = () => keymap.Radials.Values;
            palette.Radial += (row, menu) => Execute(RadialEdits.Row, row.Command == menu ? menu : RadialEdits.Add(menu, row.Command, row.Argument));
            // ADR-D03 A18 (ADR-D03.49): the radial drag editor. Each gesture is one radial.edit, so one layout step; the
            // editor draws the ring again after it, and after a layout undo or redo.
            var radialEditor = new RadialEditor(registry, commands, () => keymap, () => frame.Tokens);
            frame.Overlays.AddChild(radialEditor);
            radialEditor.Edit += edit => Execute(RadialEdits.Row, edit);
            sample.Demo.Tracker.Restored += radialEditor.Refresh;
            RowsA.OpenRadialEditor = radialEditor.Open;
        }
        // ADR-D03 A19 (ADR-D03.9): the palette's "Settings" group lists every setting of appearance, motion, keys and
        // tuning; settings.show opens a setting's panel at its live control; each control carries the mark while its
        // value differs from its default. The family the window started with is the theme's default here, because the
        // shell follows the system.
        if (ShellJumble.On)
        {
            appearance.StartTheme = startTheme; appearance.DefaultMarks = true;
            if (Tuning != null) Tuning.DefaultMarks = true;
            KeySettings? KeysNow() => keyMap == null ? null : new KeySettings(sample != null ? sample.Scripts.Preset : keySets?.Name ?? KeySets.Default, keyMap.Disclosure.On, keyMap.Disclosure.Default,
                sample != null, sample?.Scripts.Overrides.Bindings.Count ?? 0, sample?.Scripts.Overrides.Radials.Count ?? 0);
            IReadOnlyList<Setting> SettingsNow() => SettingsList.Of(appearance.Look, KeysNow(), Tuning != null, startTheme, id => overlay.Settings?.IsRunOnly(id) == true);
            commands.Settings = SettingsNow; RowsA.Settings = SettingsNow;
            if (keyMap != null) { keyMap.Settings = () => KeysNow()!; keyMap.Ask += (askedRow, askedWith) => Execute(askedRow, askedWith); }
            RowsA.ShowSetting = picked =>
            {
                if (picked.Panel == SettingsList.KeysPanel) { keyMap?.Reveal(picked.Control); return; }
                Control? itsControl = picked.Panel == Magic600.Chrome.Tuning.PanelId ? Tuning?.ControlOf(picked) : appearance.FindChild(picked.Control, true, false) as Control;
                if (itsControl != null) frame.RevealAndFocus(DockSide.Right, picked.Panel, itsControl);
                else frame.Say(picked.Line + ": its control is not drawn here");
            };
        }
        // K2 P1: a chosen entry is the solver's action, as a palette row is, and as the palette a menu never commits a preview.
        void RunEntry(string command, string? argument, string from) =>
            ExecuteAt(command, argument, null, command is ShellPreview.CommitRow or RowsA.CommitRow ? null : UserEvent.Click(from) with { Saw = menuSaw });
        helpCard.Learn += link => { RunEntry(link.Command, link.Argument, "help card"); learnPane.Select(link.TopicId); };
        if (ShellJumble.On) learnPane.Command += (command, argument) => RunEntry(command, argument, "learn pane");
        radial.Chosen += entry => RunEntry(entry.Command, entry.Argument, "radial menu");
        radial.Let += menu => frame.Say(RadialHold.Let(menu.Label));
        if (contextMenu != null) contextMenu.Chosen += entry => RunEntry(entry.Command, entry.Argument, "context menu");
        frame.Keys = keymap;
        // ADR-D01.20: a radial menu opened by its key follows the pointer while that key stays down.
        // ADR-D03 A10 (ADR-D03.43; T4-Q6): every key reports itself. With D02 on, a key that runs a row writes one notice
        // with the key, the row's label, its argument and what the row's handler said, in labels.
        void RunKey(string key, string command, string? argument, string? label, UserEvent? asked)
        {
            // The row takes the picked piece, and a click has not brought it yet: the press waits behind that click.
            if (window != null && asked is not { Queued: true } && Presses.Picks(command, argument)
                && window.BehindClick(new OwnPress(key, new Binding(key, Keymap.Global, command, argument, label), window.Seen()))) return;
            int said = frame.Said;
            // ADR-D03 B8: a strip change made by a key names that key in its record.
            if (_strip != null) _strip.By = key;
            // ADR-D03 C21: a layout change made by a key names that key in its line.
            if (frame.Changes is { } keyed) keyed.By = key;
            try { ExecuteAt(command, argument, null, asked); }
            finally { if (_strip != null) _strip.By = null; if (frame.Changes is { } ran) ran.By = null; }
            if (!ShellJumble.On) return;
            bool spoke = frame.Said != said;
            string row = registry.Commands[command].Label;
            if (!spoke && (command == RowsA.FocusRow || command == "workspace.set" && argument == "layout:focus"))
                label = frame.Model.FocusMode ? "Focus mode on" : "Focus mode off";
            frame.SayKey(KeyNotice.Line(key, label ?? row, label == null ? argument : null, spoke ? KeyNotice.Result(row, frame.Message) : null), spoke && frame.MessageWarns);
        }
        RunOwn = own => RunKey(own.Key, own.Binding.Command, own.Binding.Argument, own.Binding.Label, UserEvent.Key(own.Key) with { Saw = own.Seen, Queued = true });
        RunTurn = own =>
        {
            // A key that went before it may have opened another solve, and the turn was asked for in the one before that.
            (window as ISessionHost)?.SettleKeys();
            if (presses.Old(presses.Take(JumbleTurnRow.Row, null, own.Seen)) is { } old) frame.Say($"{registry.Commands[JumbleTurnRow.Row].Label}: {old}", true);
            // A turn with its revision is the one that Local's slice showed: this press is the yes to it. A held seat's key shows its turn first.
            else if (own.Turn is { Revision: null } first && ShellAdapters.Steps.Takes) ShellAdapters.Steps.Turn(first.Cap, first.Item, first.Asked);
            else if (own.Turn is { } turn) ShellAdapters.CrossingTurn.CommitMenuTurn(turn.Cap, turn.Item, turn.Revision, turn.Asked, own.Still);
        };
        _ownKey = window == null ? null : window.OwnKey;
        frame.KeyCommand += binding =>
        {
            // K2 P2: Esc closes what lies nearer than the preview first.
            if (binding.Command == ShellPreview.CancelRow && Routes.BeforePreview) binding = binding with { Command = KeyMapModel.StopRow, Label = null };
            // ADR-D03.30 (A14): X on a hovered rail cell is that orbit's lock, and the key's notice names the row that ran.
            Binding row = sample?.KeyRow(binding) ?? binding;
            RunKey(binding.Key, row.Command, row.Argument, row.Label, UserEvent.Key(binding.Key));
            if (radial.IsOpen && radial.Menu?.Id == binding.Command) radial.Hold(binding.Key);
            keyHold.HoldFlip(row, RowsC.Compared?.Invoke());
        };
        // K2 C2: a row of the frame's own controls is the solver's press, so the preview sheet's Apply is one.
        frame.RowCommand += (command, argument) => ExecuteAt(command, argument, null, UserEvent.Click("frame"));
        // K2 C2: the key sets lie over the solver's keys, so they are read again over new ones; the one in use stays.
        void TakeLaidKeys(Keymap laidKeys)
        {
            string inUse = keySets!.Name;
            keySets = KeySets.Load(Path.Combine(folder, "keymaps"), registry, laidKeys);
            TakeKeys(keySets.Choose(inUse));
        }
        // Without the sample mount the shell tracks the layout itself (with it, SampleMount does).
        if (sample == null)
        {
            var tracker = layoutTracker = FrameLayout.Tracker(frame, layouts);
            if (history != null) tracker.Restored += history.Refresh;
            // ADR-D03 A7: with D02 on, the layout history keeps the key set in force (ADR-D01.14: a keymap is a layout step).
            Callable.From(() =>
            {
                tracker.Track(FrameLayout.State(frame, () => look.Store(), () => KeySets.LayoutPart(keySets, ShellJumble.On)).With(overlay),
                FrameLayout.Apply(frame, v => { if (v.Length > 0) appearance.Edit(a => a.Restore(v), true, true); },
                    v => { if (KeySets.Restores(keySets, ShellJumble.On, v)) UseKeySet(v); }).With(overlay));
                if (turns == null) return;
                tracker.Restored += ShellAdapters.History.Redraw;
                var request = new SolveRequest<string>("{\"read\":\"layout.hand\"}", root => root.GetProperty("value").GetRawText());
                JsonElement? Read() => Feed.Last?.Moment is { } at && ShellAdapters.History.Read(request, at) is SolveTold<string> page
                    ? JsonSerializer.Deserialize<JsonElement>(page.Value) : null;
                overlay.BindLayouts(() => turns.SessionOpen && !ShellAdapters.Lifecycle.Open.Copy, Read,
                    () => turns.KeysWaiting || ShellTurn.Runs || ShellMotion.Posted + ShellMotion.Keys.Count > 0,
                    () => Input.IsMouseButtonPressed(MouseButton.Left), id => frame.PaneIds.Contains(id));
            }).CallDeferred();
            if (turns != null) ShellAdapters.Overlay.Bind(new OverlayChrome(appearance, TakeLaidKeys, tracker, ((ISessionHost)turns).SettleKeys, () => turns.TakeReceipts(),
                () => keymap, () => keySets?.Name, UseKeySet, KeySets.Load(Path.Combine(folder, "keymaps"), registry, shippedKeys).Presets));
        }
        if (gallery != null) gallery.Asked += what =>
        {
            if (what == "preset") NextPreset();
            // ADR-D03 A3: with D02 on, the gallery's ask runs the high contrast row (CR-D03-1).
            else if (what == "contrast" && ShellRows.Handles(RowsA.ContrastRow, null)) ExecuteAt(RowsA.ContrastRow, null, null, UserEvent.Click("gallery"));
            else if (what == "contrast") appearance.Edit(a => a.HighContrast = !a.HighContrast, true, false);
            else if (what == "character") appearance.Edit(a => a.OtherCharacter = !a.OtherCharacter, true, false);
            else NextDensity();
        };
        if (gallery != null) gallery.PaletteChosen += ShellScene.ChoosePalette;
        if (gallery != null) gallery.MotionChanged += () => appearance.Edit(a =>
        {
            a.ReducedMotion = gallery.Motion.Reduced;
            a.Rewards = gallery.Motion.Rewards;
        }, true, false);

        var bar = new CommitBar(new PreviewModel(), () => frame.Tokens) { CommitKeys = keymap.KeysFor(KeyRules.Commit, null) };
        bar.Command += (row, argument) => ExecuteAt(row, argument, null, UserEvent.Click("commit bar"));
        // ADR-D03 D10: a control of a document's pane runs its row with the user event that pressed it.
        ShellDocuments.Run = (row, argument, asked) => ExecuteAt(row, argument, null, asked);
        RunAsked = ShellDocuments.Run;
        keysTaken += k => bar.CommitKeys = k.KeysFor(KeyRules.Commit, null);
        if (sample == null)
        {
            frame.SetStrip(bar);
            ShellAdapters.Place(frame, registry);
        }
        // ADR-D03 A1 (D03-P-27, D03-P-29; ADR-D01.15, ADR-D01.17): the History dock's one subscriber, in every mode. Each
        // button raises its row, and the row runs through ExecuteAt as the dock's press. The dock reads each row's state
        // before the press: a row the shell has not registered, or a move-history row that only sample mode's own
        // History carries out (on its sample moves, not on the history this dock shows), is off with its reason.
        // C21 (ADR-D03.8): with D02 on a layout change that the pointer did not make says what changed, in the layout
        // row and on each changed cell. It starts once the window's first arrangement stands, so opening the window
        // names nothing.
        if (ShellJumble.On) Callable.From(() => { if (GodotObject.IsInstanceValid(frame)) frame.Changes = new LayoutChanges(); }).CallDeferred();
        RowsA.Owner = frame;
        RowsA.Frame = frame;
        RowsA.Dock = history;
        RowsA.Look = appearance;
        frame.TreeExiting += () => RowsA.Forget(frame);
        string? DockUnavailable(string command, string? argument) =>
            !registry.Commands.ContainsKey(command) ? NotHere
            : sample != null && sample.Handles(command) && !LayoutTracker.Handles(command) && !ShellRows.Handles(command, argument) ? NotHere
            : gated(command, argument);
        if (history != null)
        {
            history.Unavailable = DockUnavailable;
            history.Command += (command, argument) => ExecuteAt(command, argument, null, RowsA.DockPress);
            history.Refresh();
        }
        // The commit bars read each row's state before the press as well; Commit keeps the preview's own state.
        string? BarUnavailable(string command, string? argument) => registry.Commands.ContainsKey(command) ? gated(command, argument) : NotHere;
        bar.Unavailable = BarUnavailable;
        // ADR-D03 A5 (D03-S-08): the frame-mode bar carries the check-mode chip; with no check source on sample data it
        // reads unchecked (K2 gives it the policy in force and the preview's results). Until then the solver's bar
        // has none, since "unchecked" would be said of a preview that the host has checked.
        bar.ShowCheck = ShellJumble.Watched;
        if (sample != null) sample.Demo.Bar.Unavailable = BarUnavailable;

        void Pressed(string command, string? argument) => ExecuteAt(command, argument, null, UserEvent.Click("frame"));
        var find = SessionWidgets.RowTool("command.find", $"Find a command ({keymap.KeysFor("command.find", null)})", frame.Tokens, Pressed);
        find.Name = "FindButton";
        HelpTopics.Mark(find, "command.find");
        // ADR-D01.74: the shortcuts button pins the key map, or lets it go, as a short press of its key does.
        string KeysTip() => $"Key map: hold {keyMap?.ShowKey ?? keymap.KeysFor("help.open", HelpCatalog.Keys)} to see it, press it shortly to pin it";
        var help = SessionWidgets.RowTool("help.open", KeysTip(), frame.Tokens, Pressed, HelpCatalog.Keys);
        help.Name = "ShortcutsButton";
        HelpTopics.Mark(help, "help.open");
        keysTaken += k => { find.TooltipText = $"Find a command ({k.KeysFor("command.find", null)})"; help.TooltipText = KeysTip(); };
        var preset = SessionWidgets.RowTool("theme.select", $"Next of the six presets ({keymap.KeysFor("theme.select", "preset.next")})", frame.Tokens, Pressed, "preset.next", "preset.next");
        preset.Name = "PresetButton";
        HelpTopics.Mark(preset, "theme.select");
        _revision = new Readout("RevisionReadout", "readout.revision", "Engine revision, counted since this opening", () => frame.Tokens);
        _position = new Readout("PositionReadout", "readout.position", "History position: the entry in view, of the entries of the solve", () => frame.Tokens);
        foreach (Control tool in new Control[] { _revision, _position, preset, find, help })
        {
            frame.BarTools.AddChild(tool);
        }
        var core = SessionWidgets.Chip(frame, live ? "core" : "no core", live ? "severity.ok" : "severity.warning",
            live ? "The core draws the Global view beneath the window" : "The shell was started without the core: nothing is drawn");
        core.Name = live ? "CoreChip" : "NoCoreChip";
        frame.BarTools.AddChild(core);
        if (sample != null)
        {
            var chip = SessionWidgets.Chip(frame, "sample", "text.dim", SampleWords);
            chip.Name = "SampleChip";
            frame.BarTools.AddChild(chip);
            _queue = new Readout("QueueReadout", "readout.queue", "Script runs waiting or running (sample)", () => frame.Tokens);
            frame.BarTools.AddChild(_queue);
            frame.BarTools.MoveChild(_queue, 0);
            var clock = new Godot.Timer { WaitTime = .25, Autostart = true, Name = "SampleQueueClock" };
            clock.Timeout += () => { if (GodotObject.IsInstanceValid(_queue)) _queue.Show(HistoryReadouts.Queue(sample.Scripts.Queue.Active.Count())); };
            frame.AddChild(clock);
            sample.Changed += Describe;
        }
        if (ShellJumble.On)
        {
            ShellJumble.Attach(parent, frame, palette, () => cards?.ObservePicks());
            // The live Target key and the menu share the shell's existing picked-cell action.
            if (frame.HostKeys.TryGetValue("E", out pickedTarget))
                frame.HostKeys["E"] = () => RunKey("E", "target.current.set", null, null, null);
            // B6: the Jumble host in Solve, fed at each shown revision; Local shows its sections.
            var (names, empty, nothing) = ShellJumble.Words(folder);
            // B32 findings: Local's hint and the cap map's refusal name a row by F1, the key that once opened the palette.
            // The acceptance run of 8 December 2026 (A13), and K2 P0 (R7): F1 is contextual help alone, in every mode, so
            // these words name the palette's own key.
            string? taken = keymap.Bindings.FirstOrDefault(b => b.Command == "help.open" && b.Argument == null)?.Key;
            string paletteKeys = keymap.KeysFor("command.find", null);
            Func<string, string> paletteWords = words => ShellJumble.PaletteRoute(words, taken, paletteKeys);
            if (ShellJumble.Solving) empty = CapNaming.HowTo("E");
            empty = paletteWords(empty);
            var sentences = ShellJumble.Sentences(folder);
            Jumble = new JumbleHost(frame, ShellJumble.Feed, names, empty, nothing, sentences["totals.unit"], sentences["totals.above"], samples: ShellJumble.Watched);
            Jumble.PaletteWords = paletteWords;
            // ADR-D03 D15 (ADR-D03.23): the set-kind glyphs lead the kinds of the focus-layer editor.
            if (sample != null) Jumble.FilterEditor.SetKinds = true;
            // B7: Global's totals follow the bound state, pending while none is bound; B8: so does the cap map.
            var host = Jumble;
            if (sample == null && parent is Shell owner)
            {
                Jumble.Surface.SetStretch(new TwistStretchView(ShellSlice.Stretch, () => frame.Tokens, ShellSlice.CheckStretch));
                _preview = preview = owner.AttachPreview(frame, host, bar,
                    () => motions.Resolve("twist.preview", design, look.ReducedMotion),
                    (_, _) => owner.TakeReceipts(), (row, argument) => ExecuteAt(row, argument, null, UserEvent.Click("preview")),
                    (row, args, asked) =>
                    {
                        long before = Sent();
                        try { return owner.Gate?.Send(row, args, asked); }
                        finally { if (asked == null) besides += Sent() - before; }
                    });
                // PV-7: the bar's operation.execute commits this preview (RowsA).
                RowsA.Presented = preview;
                // ADR-D03.17 by a key: the flip row flips this preview's stage. A session with no core has no preview
                // (AttachPreview gives none), and the flip row then has no stage: it is not handled here. A stage
                // read from no preview threw in every dump, so a scripted run without a core never left its start.
                if (preview is { } flips) RowsC.Compared = () => flips.Stage;
                ShellAdapters.Repairs.Attach(owner, frame, Feed, host);
            }
            var (layout, meets) = (ShellJumble.Layout(), ShellJumble.Meeting());
            // B11: the focus layers of Global and Local take the three predicates; the pose rows count them.
            if (sample != null)
            {
                host.Layers = sample.Layers.Values.ToArray();
            }
            else
            {
                // ADR-D03.19 (C12): on the base puzzle the views carry the pick-layer keys in frame mode; a Jumble
                // session keeps ADR-D02's views, which draw no pick layer.
                bool pickKeys = !ShellLocal.Plan.Jumble;
                host.OwnLayers(pickKeys);
                // ADR-D01.74: the key map names the shell's own keys, as the sample's names its own.
                if (keyMap != null && frame.HostKeys.ContainsKey("E") && registry.Commands.TryGetValue("target.current.set", out var targetRow)) keyMap.Host["E"] = targetRow.Label;
                if (keyMap != null && frame.HostKeys.ContainsKey("F10")) keyMap.Host["F10"] = host.Samples || !pickKeys ? "Inactive cells" : FilterRest.KeyWord;
                if (keyMap != null && pickKeys && host.Samples)
                    foreach (var layer in FocusLayers.Layers) keyMap.Host[PickLayer.KeyOf(layer.Id)] = "Pick " + layer.Name.ToLowerInvariant();
                // K2 P2: the head shows the other puzzle now. The pick keys, their names in the key map and Local's sections
                // are what a window started on that puzzle has.
                void FollowPuzzle()
                {
                    bool picks = !ShellLocal.Plan.Jumble;
                    host.ShowPicks(picks);
                    // K2 P7: a live solve has layers to focus on the jumbled puzzle alone. On the other one the key is the filter's.
                    if (keyMap != null && !host.Samples)
                    {
                        keyMap.Host["F10"] = picks ? FilterRest.KeyWord : "Inactive cells";
                        keyMap.Seats = picks ? null : _seatKeys;
                    }
                    if (keyMap != null)
                        foreach (var layer in FocusLayers.Layers)
                        {
                            if (picks && host.Samples) keyMap.Host[PickLayer.KeyOf(layer.Id)] = "Pick " + layer.Name.ToLowerInvariant();
                            else keyMap.Host.Remove(PickLayer.KeyOf(layer.Id));
                        }
                    host.SetDrawnWithoutCap(live && picks);
                    _liveSeats.Cancel();
                    ShellSlice.Forget();
                    if (picks) ShellRaw.Forget();
                }
                ShellLocal.PuzzleChanged += FollowPuzzle;
                frame.TreeExiting += () => ShellLocal.PuzzleChanged -= FollowPuzzle;
                _seatKeys = SeatKeys.Read(File.ReadAllText(Path.Combine(folder, "keymap.json")));
                host.Naming.Changed += _ => _liveSeats.Cancel();
                Feed.Closed += () => _liveSeats.Cancel();
                Feed.Received += receipt => { if (receipt.Opens) _liveSeats.Cancel(); };
                ShellSlice.Window = () => new SliceNow(Here: Routes.Place() is InputPlace.View or InputPlace.Nowhere && _sessionOpen(),
                    Local: Routes.Views.Chosen == ViewChoice.Local, Hidden: Frame.LocalHide.Hidden, Jumble: ShellLocal.Plan.Jumble,
                    Named: Jumble?.Naming.Named != null, Shown: _sliceShown is { Action: not null }, Record: ShellAdapters.Record.InView,
                    Preview: _preview is { Holds: true }, Button: Frame.GetViewport()?.GuiGetFocusOwner() is BaseButton);
                ShellSlice.Say = words => Frame.SayIn(Frame.Local, words, true);
                ShellSlice.LayerRevision = () => ShellAdapters.CrossingTurn.LayerRevision;
                // A turn by hand has its turn among the presses, as a twist key has.
                ShellSlice.Commit = (code, turn) =>
                {
                    ShellGrip.CancelGesture();
                    window?.TurnOfMenu(code, turn);
                };
            }
            // B27: the key map's four held seat entries (ADR-D02.42), from this build's keymap, in either mode.
            // A held seat's twelve checks are a sample's, so the solver's key map names no seat.
            if (keyMap != null && ShellJumble.Watched) keyMap.Seats = SeatKeys.Read(File.ReadAllText(Path.Combine(folder, "keymap.json")));
            // ADR-D03 A14 beside ADR-D02.42: C, X and S are seat keys too. While the Jumble host holds a seat, a plain
            // seat key is the seat's and runs no view row; with no seat held it runs only the view's row.
            // Both are set only here, with D02 on, because the D03 key overlay (keymap-d03.json) loads only with D02 on
            // (RowsA.KeyOverlay, where the keymap is read above): without it no letter key runs a view row. If the
            // overlay ever loads without D02, these two lines move with it.
            frame.KeyHeldBack = seatKey => KeyMapModel.SeatTakes(keyMap?.Seats, ShellJumble.Host?.SeatHeld == true, seatKey);
            // A key that types runs no row while a text field holds the focus.
            frame.TextFocusKeepsKeys = true;
            if (keyMap != null && !host.Samples && ShellLocal.Plan.Jumble) keyMap.Seats = _seatKeys;
            frame.LocalBusy = () => ShellSlice.Previews || _liveSeats.Active;
            host.CoversSource = ShellJumble.Covers;
            host.RecordSource = ShellJumble.Record;
            host.RequestSource = ShellJumble.Request;
            ShellJumble.BindingChanged += () =>
            {
                // SF3 (27 Nov 2026): each update is one part of the bind's "steps" row.
                var at = EventLog.Now();
                host.SetTotals(ShellJumble.Totals());
                at = ShellJumble.Part("totals", at);
                host.SetStyle(ShellJumble.Style());
                at = ShellJumble.Part("style", at);
                // K2 P7: a live solve's first facts name the model that the ring sheet and the meeting caps must be of.
                layout ??= ShellJumble.Layout();
                if (meets == null && (meets = ShellJumble.Meeting()) != null) host.SetMeeting(meets);
                host.SetCapMap(layout, ShellJumble.CapMap());
                at = ShellJumble.Part("capmap", at);
                host.SetNu(ShellJumble.Corrections(), ShellJumble.Bound is { } nuBound ? ShellJumble.StateAfter(nuBound) : null);
                ShellJumble.Part("nu", at);
            };
            host.SetTotals(ShellJumble.Totals());
            host.SetStyle(ShellJumble.Style());
            host.SetCapMap(layout, ShellJumble.CapMap());
            // B26: the ν band and the ν-corrections, from the samples' catalogue and the bound state's totals.
            host.SetNu(ShellJumble.Corrections(), ShellJumble.Bound is { } nuBound ? ShellJumble.StateAfter(nuBound) : null);
            // B9: the 80 meeting caps of a named cap.
            host.SetMeeting(meets);
            // B10: the kept twist checks, from the cap record's release checks, on the sample jobs' tick clock.
            host.CheckSource = ShellJumble.TwistChecks;
            // B22 rest: the palette's Global chart rows switch Global's layout; its border names the chart it draws.
            host.ChartRow = ShellHopf.Request;
            host.Chart = ShellHopf.ChartName;
            // ADR-D03.18 (C12): the views' presets. Global's are its charts and, on sample data, Local's are its plans.
            // Each is called by its own palette row, by the radial row and by the switcher on the view's border.
            var presets = new ViewPresets();
            presets.Give(ViewPresets.Global, () => ViewPresets.Charts(ShellHopf.ChartName()));
            if (sample?.Scripts.Plans is { } localPlans) presets.Give(ViewPresets.Local, () => ViewPresets.Plans(localPlans));
            RowsC.Presets = _presets = presets;
            void DressPresets() => PresetSwitcher.Dress(frame, presets, Execute, (command, argument) => _unavailable(command, argument));
            DressPresets(); frame.Rebuilt += DressPresets;
            ShellHopf.Applied += Describe;
            // B21: the palette's raw view rows and Local's raw view marks.
            host.RawRow = ShellRaw.Request;
            // B32 findings: the palette's cut slice rows, beside the held split key.
            host.SliceRow = ShellSlice.Request;
            host.Raw = () => ShellRaw.Shown;
            ShellRaw.Applied += Describe;
            var jumbleClock = new Godot.Timer { Name = "JumbleClock", WaitTime = 0.15, Autostart = true };
            jumbleClock.Timeout += host.Tick;
            frame.AddChild(jumbleClock);
            // Step C-.40: on the base puzzle Local draws cell 0 without a Jumble cap, so the Jumble empty sentence stays hidden.
            host.SetDrawnWithoutCap(live && !ShellLocal.Plan.Jumble);
            ShellJumble.Host = host;
            // B15: the tint channel and the focus layers, drawn by the core.
            ShellTint.Attach(host, frame);
            ShellError.Attach(host, frame);
            ShellGrip.Attach(host, frame);
            // ADR-D01.74: the key map's twist keycaps read the same grip.
            ShellGripKeys.Attach(keyMap);
            cards = new ShellCards(frame, host, sentences["totals.unit"]);
            frame.SetMainViews(global, Jumble.Surface);
            Jumble.Solving(sample?.Solve.Strip, sample?.Solve.Rail);
            Jumble.Changed += Describe;
        }

        void Dress()
        {
            if (GodotObject.IsInstanceValid(specimen)) specimen.Show(frame.Tokens);
            if (GodotObject.IsInstanceValid(gallery)) gallery!.Rebuild();
            if (GodotObject.IsInstanceValid(history)) history!.Refresh();
            if (GodotObject.IsInstanceValid(bar)) bar.Refresh();
            Describe();
        }
        void Icons()
        {
            _revision.Dress(); _position.Dress(); _queue?.Dress();
            ChromeIcons.Apply(find, "command.find", frame.Tokens, frame.Tokens.Px("icon.small")); ChromeIcons.Apply(help, "help.open", frame.Tokens, frame.Tokens.Px("icon.small"));
            ChromeIcons.Apply(preset, "theme.select", frame.Tokens, frame.Tokens.Px("icon.small"), "preset.next");
        }
        // The views are new ones then, without the lines that stood below the old.
        frame.Rebuilt += () => { _liveSeats.Cancel(); (_sliceShown, _localWords) = (null, null); Icons(); ViewReset.Dress(frame, Execute); Dress(); };
        frame.Recoloured += Dress;
        ShellExplore.Changed += Describe;
        frame.TreeExiting += () => ShellExplore.Changed -= Describe;
        // SF3 (27 Nov 2026): History's own Update has added the row, so this one finds nothing changed (it rebuilt the
        // whole list a second time); each call is one part of the key's "steps" row.
        void HistoryChanged()
        {
            if (history != null) ShellJumble.Timed("history", () => { if (GodotObject.IsInstanceValid(history)) history.Update(); });
            ShellJumble.Timed("describe", Describe);
            ShellJumble.Timed("research", () => ShellResearch.Model?.Committed());
        }
        if (Moves != null) Moves.Changed += HistoryChanged;
        else
        {
            Feed.Received += receipt => { if (receipt.Opens || receipt.Changed is HistoryChange.Mechanical or HistoryChange.Desk) HistoryChanged(); };
            Feed.Closed += HistoryChanged;
        }
        ShellParts.Bring(this);
        frame.SelectWorkspace(frame.Workspaces.Order[0]);
        frame.MarkBaseline();
        frame.Flush();
        Describe();
    }

    // K2 P1: what the window draws of the feed. The line a receipt gives is the frame's notice; the mark of a picture that
    // awaits recovery runs the recovery row; the dock's undo and redo follow the receipts; the jobs are the Tasks panel's
    // rows and its tab's busy sign, whose Cancel stops the job. Sample mode keeps its own Console, Tasks and jobs.
    private const string RecoveryGlyph = "severity.warning";

    // K2 gap package 11: the live window's one list of problems, in the frame's Problems, with its count on the dock's tab
    // while that is shut too (ADR-D01.27). A count that was shown stays at 0: a badge that comes or goes lays the frame out
    // again, and the editor checks after each change.
    private static FeedbackModel LiveProblems(ChromeFrame frame)
    {
        var problems = new FeedbackModel();
        var panel = new FeedbackPanel(problems, FeedbackPanel.Kind.Problems, () => frame.Tokens);
        panel.Opened += ShellDocuments.Open;
        frame.SetContent("problems", panel);
        void Dress() { if (GodotObject.IsInstanceValid(panel)) panel.Refresh(); }
        frame.Rebuilt += Dress; frame.Recoloured += Dress;
        problems.Changed += () =>
        {
            int errors = problems.Count(Severity.Error), warnings = problems.Count(Severity.Warning);
            if (GodotObject.IsInstanceValid(frame)) frame.SetBadge("problems", (errors > 0 ? errors : warnings).ToString(CultureInfo.InvariantCulture),
                errors > 0 ? "severity.error" : warnings > 0 ? "severity.warning" : "text.dim", $"{SolveHistory.Counted(errors, "error")}, {SolveHistory.Counted(warnings, "warning")}");
        };
        return problems;
    }

    private void AttachFeed(HistoryPanel? history, Action<string, string?> execute, bool own, KeyMapPanel? keyMap, CommandRegistry registry, Action<string, string?, UserEvent> press, Func<string?> settle)
    {
        ChromeFrame frame = Frame;
        Feed.Said += (line, warns) =>
        {
            if (GodotObject.IsInstanceValid(frame))
                frame.Say(ShellAdapters.Repairs.BusyNotice(Feed.Last) ?? line, warns);
        };
        // The marks follow at the end of the step (Shown), or with the history's own change, whichever is first.
        Feed.PictureChanged += () => _pictureStale = true;
        // K2 P2: what they say is of the open solve, so they follow its opening and its end too.
        Feed.Closed += () => _pictureStale = true;
        Feed.Received += receipt => _pictureStale |= receipt.Opens;
        ShellAdapters.Past.Shown = () => _pictureStale = true;
        frame.PressMarks.Add(RecoveryGlyph);
        frame.MarkPressed += (_, mark) => { if (mark.Glyph == RecoveryGlyph) execute(SessionRows.Reconnect, null); };
        (bool Undo, bool Redo)? offered = null;
        void Offer()
        {
            var now = (Feed.Why(SessionRows.Undo, null) == null, Feed.Why(SessionRows.Redo, null) == null);
            if (now == offered) return;
            offered = now;
            if (GodotObject.IsInstanceValid(history)) history!.Refresh();
        }
        Feed.Received += _ => { Offer(); frame.LookAtKeys(); };
        Feed.Closed += () => { Offer(); frame.LookAtKeys(); };
        if (!own) return;
        var tasks = new FeedbackPanel(Feed.Jobs.Feedback, FeedbackPanel.Kind.Tasks, () => frame.Tokens);
        frame.SetContent("tasks", tasks);
        // The Console panel is made when it is first seen. The owner's answer of 31 December 2026 (Q3.4): it is the record of what
        // happened, with the frame's notices, and a typed line runs its row as the palette's typed mode does.
        Feed.Console.Clock = () => DateTime.Now.ToString("HH:mm:ss", CultureInfo.InvariantCulture);
        _notices = new NoticeRecord(Feed.Console); frame.Spoke += _notices.Said;
        var acts = new RecordActs(Feed.Console, registry, settle, press, ShellAdapters.CrossingTurn.TurnAgain, words => frame.Say(words, true));
        var place = new VBoxContainer { Name = "ConsolePlace" };
        FeedbackPanel? console = null;
        place.VisibilityChanged += () =>
        {
            if (console != null || !place.IsVisibleInTree()) return;
            console = new FeedbackPanel(Feed.Console, FeedbackPanel.Kind.Console, () => frame.Tokens) { SizeFlagsVertical = Control.SizeFlags.ExpandFill };
            console.Registry = registry;
            console.Input.PlaceholderText = "A command, as view.reset(), then Enter"; console.Entered += line => acts.Enter(line, UserEvent.Key("Enter"));
            console.Completer = text => registry.Commands.Values.Where(row => row.Kind != "commit").Select(row => row.Id).Where(row => row.StartsWith(text, StringComparison.Ordinal)).Order(StringComparer.Ordinal).Take(1).ToArray();
            console.Repeats += row => acts.Again(row, UserEvent.Click("record again")); console.Undoes += row => acts.Undo(row, UserEvent.Click("record undo"));
            console.Copies = left => { var said = left.Copy(DisplayServer.ClipboardSet); frame.Say(said, said == RunLeft.Gone); };
            console.Saves = left => { if (ShellAdapters.Macros.NameWord(left.Text, left.Text == null ? RunLeft.Gone : null) is { } why) frame.Say(why, true); };
            place.AddChild(console);
        };
        frame.SetContent("console", place);
        void Dress()
        {
            if (GodotObject.IsInstanceValid(tasks)) tasks.Refresh();
            if (console != null && GodotObject.IsInstanceValid(console)) console.Refresh();
        }
        frame.Rebuilt += Dress; frame.Recoloured += Dress;
        var panels = new Dictionary<string, string>(StringComparer.Ordinal) { [SessionJobs.Origin] = "tasks" };
        FeedbackModel jobs = Feed.Jobs.Feedback;
        jobs.Changed += () => PanelJobs.Show(frame.PanelStates, jobs, panels);
        frame.PanelStates.Asked += (id, action) => { if (action == PanelStates.Cancel && PanelJobs.Cancel(frame.PanelStates, jobs, id) is { } cancelled) frame.Say(cancelled); };
        if (!ShellJumble.On) return;
        jobs.ArmsFirst = true; _stopArm = jobs;
        if (keyMap != null) keyMap.StopArmed = () => jobs.Armed != null;
    }

    // ADR-D03 C23 (ADR-D01.36, .45; D03-F-02): each drawn view's line. Its gestures are the shell's own, as icons
    // with their words on the line's row: the pointer's with D02 on, the pick and the menu with a session. The keys
    // stand in the row of key caps (Q2.2). Its values end with the view's zoom, set and effective where the two differ. Local
    // has the same line as Global, without the revision.
    private void DescribeViewLines()
    {
        if (!GodotObject.IsInstanceValid(Frame)) return;
        _linesSaid = LinesNow();
        bool session = _linesSaid.Session;
        if (_live)
            Frame.Global.SetStatus(null, ViewLines.Gestures(ShellJumble.On, session),
                ViewValues.Join(Revision is { } shown ? "revision " + shown.ToString(CultureInfo.InvariantCulture) : null, ViewLines.Zoom(HostLibrary.View)));
        else
            Frame.Global.SetStatus("not drawn", Array.Empty<ViewGesture>(), null);
        if (Frame.LocalDrawn)
            Frame.Local.SetStatus(null, ViewLines.Gestures(ShellJumble.On, session), ViewLines.Zoom(HostLibrary.Local));
        else
            Frame.Local.SetStatus("not drawn yet", Array.Empty<ViewGesture>(), null);
    }

    private ((double Asked, double? Limit) Global, (double Asked, double? Limit) Local, bool Session) _linesSaid;
    private static ((double Asked, double? Limit) Global, (double Asked, double? Limit) Local, bool Session) LinesNow() =>
        (ViewLines.ZoomOf(HostLibrary.View), ViewLines.ZoomOf(HostLibrary.Local), ViewLines.Session?.Invoke() == true);

    /// <summary>C23: the views' lines again when what they say changed outside a new revision: a view's zoom or its
    /// limit (the wheel, a new opening shape), and the session opening after the chrome was made. The shell asks once a
    /// frame, and nothing is written while all three are as last said.</summary>
    public void FollowViewLines()
    {
        if (_linesSaid == LinesNow()) return;
        DescribeViewLines();
    }

    // K2 P2: the revision on the screen, where it is one of the open solve's: a window without a solve, and one whose picture is
    // still the earlier solve's, say none.
    private ulong? Revision => Feed.Shows(_shown);

    private void Describe()
    {
        if (!GodotObject.IsInstanceValid(Frame))
        {
            return;
        }
        _pictureStale = false;
        _revision.Set(Revision is { } shown ? "r " + shown.ToString("0000", CultureInfo.InvariantCulture) : "");
        _position.Show(Moves == null ? HistoryReadouts.Position(Feed.Last?.Moves) : HistoryReadouts.Position(Moves));
        ShellSession.Describe(Revision is { } known && known <= int.MaxValue ? (int)known : null);
        Frame.Global.ClearMarks();
        // K2 P1: a picture that awaits recovery is the last confirmed one, not the committed state's, and its mark says so;
        // so does the mark of one that no presented frame has shown yet. K2 P2: without an open solve there is no committed state.
        bool awaits = Feed.Marked == PictureState.AwaitingRecovery;
        if (awaits)
        {
            Frame.Global.AddMark(RecoveryGlyph, "awaiting recovery", "severity.warning", Feed.RecoveryWords);
        }
        else if (Feed.Marked == PictureState.Pending)
        {
            Frame.Global.AddMark("mark.pending", "pending", "state.pending", "This view does not show the committed state yet.");
        }
        else if (Feed.Marked == PictureState.Current)
        {
            // Beside an earlier state the present one is headed by the word that tells the two apart.
            Frame.Global.AddMark("mark.committed", ShellAdapters.Past.Compared == null ? "committed" : "now", "state.committed", "This view shows the committed state.");
        }
        Frame.Local.ClearMarks();
        DescribeViewLines();
        if (awaits && Frame.LocalDrawn) Frame.Local.AddMark(RecoveryGlyph, "awaiting recovery", "severity.warning", Feed.RecoveryWords);
        ViewLink.Mark(Frame, _rotationLink);
        // C12: the switchers read the present presets' names again.
        _presets?.Refresh();
        Jumble?.Marks(Frame.Global);
        Jumble?.Marks(Frame.Local);
        Sample?.Marks(Frame.Global);
        Sample?.Marks(Frame.Local);
        foreach (ViewFrame view in new[] { Frame.Global, Frame.Local })
        {
            foreach (ViewMark mark in ColourMark.BorderMarks(Frame.Tokens, view.ViewName))
                view.AddMark(mark.Glyph, mark.Words, mark.Colour, mark.Tooltip).SetMeta("slot", ColourMark.Slot);
        }
    }

    private string? _localWords;

    /// <summary>Step C-.40: Local's readout from its plan (the base puzzle's), shown only while Local is drawn.</summary>
    internal void LocalLine(string? words)
    {
        words = Frame.LocalDrawn ? words : null;
        if (words == _localWords)
        {
            return;
        }
        _localWords = words;
        ViewLine.Set(Frame.Local, "LocalPlanLine", words, LocalPlan.Hint, Frame.Tokens.C("text.dim"));
    }

    private (string? Words, string? Tip, string? Action)? _sliceShown;

    internal void SliceLine(string? words)
    {
        if (Jumble is { Samples: false } host) words = host.SliceWords(words);
        string? seat = _liveSeats.Words;
        string? LocalWords(string? slice) => slice != null && Jumble?.Naming.Named is int named && !SampleOn
            ? $"Seat keys turn {CapNaming.Cell(named)} · {slice}" : slice;
        words = seat ?? words;
        words = LocalWords(words);
        var tip = seat == null ? ShellSlice.Model.Crossing : null;
        var ready = seat == null && words != null && !SampleOn && ShellSlice.Model.Ready is { } offer && offer.Cap == ShellTurn.Cap ? offer : null;
        string? action = ready != null ? "Apply" : null;
        var state = (words, tip, action);
        if (state == _sliceShown) return;
        _sliceShown = state;
        var brief = LocalWords(seat == null && words != null ? ShellSlice.Brief : null);
        ViewLine.SetAction(Frame.Local, "CutSliceLine", words, tip, Frame.Tokens.C("text.dim"),
            action, ready != null ? $"Apply {PinnedMenu.Turn(ready.Cap, ready.Item)} (Enter)" : null,
            ready != null ? () => ShellSlice.CommitReady(UserEvent.Click("slice apply")) : null,
            brief);
    }

    /// <summary>The window pixels of the Global view's opening; empty while the view is not on screen.</summary>
    public Rect2I Opening() => Pixels(Frame.Opening);

    /// <summary>
    /// SF5: the Global frame's footer rows in order with their heights in pixels (each readout row by name, then the
    /// name line, the whole footer and the Global frame), for the event log's surface row.
    /// </summary>
    public List<(string Name, float Height)> FooterRows()
    {
        var rows = new List<(string Name, float Height)>();
        var view = Frame.Global;
        if (view is null || !GodotObject.IsInstanceValid(view))
        {
            return rows;
        }
        foreach (var row in view.Readouts.GetChildren().OfType<Control>())
        {
            rows.Add((row.Name, row.Size.Y));
        }
        if (view.Status.GetParent() is Control line)
        {
            rows.Add(("NameLine", line.Size.Y));
        }
        if (view.Readouts.GetParent()?.GetParent() is Control footer)
        {
            rows.Add(("Footer", footer.Size.Y));
        }
        rows.Add(("GlobalFrame", view.Size.Y));
        return rows;
    }

    /// <summary>
    /// The window pixels of Local's drawn opening (ADR-D02 B18c): the top of Local's slot while a cap is named; empty
    /// without --d02, while no cap is named, or while Local is not on screen.
    /// </summary>
    public Rect2I LocalOpening() => Pixels(Frame.LocalOpening);

    internal void OpenContextMenu(Vector2 at) => _openContextMenu?.Invoke(at);

    private static Rect2I Pixels(Rect2 area) =>
        new((int)Math.Round(area.Position.X), (int)Math.Round(area.Position.Y), (int)Math.Floor(area.Size.X), (int)Math.Floor(area.Size.Y));

    /// <summary>
    /// The one router's question (no key does both): whether the chrome takes this key event. A key-down the chrome
    /// takes keeps its repeats and its key-up as well, and one the session got keeps them there (KeyOwners). A bound
    /// command the shell's chrome cannot carry out is not taken, so the session answers for it; an undo or a redo by the
    /// host's own chord reaches the session's key queue unless its receipts say there is nothing to undo or redo, and by
    /// any other chord it is a row of the window; without a session every key's reason is said here. With a live session a
    /// twist key is the session's too: sample mode's
    /// draft phase carries out the twist row, and taking J for it would keep the router from twisting. The frame's
    /// own keys (a key capture, an open overlay, the host keys and text focus) are still taken first.
    /// </summary>
    public bool Takes(InputEventKey key)
    {
        if (key.Pressed && key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta or Key.None)
        {
            return false;
        }
        return _owners.Window((long)key.PhysicalKeycode, key.Pressed, key.Echo, () => TakesPress(key));
    }

    private bool TakesPress(InputEventKey key)
    {
        var name = WindowInput.KeyNamed(key);
        if (LocalHas(name)) return false;
        // The Local row's key (L in Global) is also the router's twist key KeyL: in a live session the twist keeps it,
        // and the row runs from the palette or a script.
        // K2 P1: SessionRows.ChromeTakes says which of the two answers a key that has a row.
        var chord = KeyChord.Code(key.PhysicalKeycode) is { } code ? KeyChord.Chord(key, code) : null;
        return Frame.Claims(name, binding => SessionRows.ChromeTakes(binding.Command, _carries(binding.Command, binding.Argument), _sessionOpen(), SampleOn, chord) &&
            !(_live && KeyMapModel.IsTwist(binding.Command)) &&
            !(_live && binding.Command == ViewPanes.LocalRow && ShellTurn.ItemOf(PhysicalChord(name)) != null));
    }

    // K2 P0 (R4 of ADR-D03's acceptance): the printing keys of a run of typed text with no text field focused (TypedRun).
    // SawInput reads every event once, before anything here acts on it; TakePreviewKey keeps such a key, and its
    // release, from the preview, the host keys, the keymap and the session.
    private readonly TypedRun _typed = new();
    private readonly HashSet<Key> _stray = new();
    private readonly LiveSeatHold _liveSeats = new();
    private SeatKeys? _seatKeys;
    private string? _seatWorkspace;
    // When the last frame's process step began: a key is timed when it is handled, so a long frame hides when it was pressed.
    private double _steppedAt;
    internal void FrameBegan()
    {
        _steppedAt = Time.GetTicksMsec() / 1000.0;
        // A release that a field or the editor took leaves no seat held.
        if (_seatWorkspace != Frame.Workspace || _liveSeats.Active && Routes.Place() != InputPlace.View) { _seatWorkspace = Frame.Workspace; _liveSeats.Cancel(); }
        Routes.Follow();
    }

    private void ReadTyping(InputEvent input)
    {
        if (input is InputEventMouseButton { Pressed: true }) { _typed.End(); return; }
        if (input is not InputEventKey { Pressed: true, Echo: false } key || key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta or Key.None) return;
        _stray.Remove(key.PhysicalKeycode);
        var name = WindowInput.KeyNamed(key);
        var owner = Frame.GetViewport()?.GuiGetFocusOwner();
        var field = owner is LineEdit or TextEdit;
        // A twist key is the session's.
        var own = ShellTurn.ItemOf(PhysicalChord(name)) != null
            || (Frame.Keys?.Resolve(name, Frame.KeyContexts()) is { } binding && KeyMapModel.IsTwist(binding.Command));
        var other = !field && (Frame.KeyCapture != null || Frame.OpenOverlay != null || owner is IOwnKeys || ShellJumble.Host?.SeatHeld == true || _liveSeats.Active);
        var ran = _typed.Running; var now = Time.GetTicksMsec() / 1000.0;
        if (!_typed.Press(now, name, KeyMapModel.TypesText(key.CtrlPressed, key.AltPressed, key.MetaPressed, key.Unicode), field, own, other, now - _steppedAt)) return;
        _stray.Add(key.PhysicalKeycode);
        if (!ran) Frame.Say("No text field has the focus: typed text runs no keys", true);
    }

    /// <summary>K2 P4-09: the window lost the focus. Which side a key belongs to, the keys a preview or typed text keeps and a
    /// key capture all end, and none of them sends anything. The held radial menu and key map hear it by KeyHold.</summary>
    internal void LetGo()
    {
        _owners.LetGo();
        _previewKeys.Clear();
        _liveSeats.Reset();
        _typed.End();
        _stray.Clear();
        Routes.LetGo();
        _stopArm?.Disarm();
        Frame.EndCapture();
    }

    private bool Stray(InputEventKey key) => key.Pressed ? _stray.Contains(key.PhysicalKeycode) : _stray.Remove(key.PhysicalKeycode);

    /// <summary>ADR-D03 A11 (ADR-D03.53): any input other than the stop key lets a standing stop arm go.</summary>
    internal void SawInput(InputEvent input)
    {
        if (input is InputEventMouseButton { Pressed: true } or InputEventKey { Pressed: true, Echo: false }
            || input is InputEventKey { Pressed: false } up && (up.PhysicalKeycode == Key.Down || up.Keycode == Key.Down)
               && Frame.Message is SliceKeys.LetGoFirst or SliceKeys.LetGoToCheck)
            Frame.EndKeyNotice();
        if (input is InputEventMouseButton { Pressed: true }) ShellAdapters.Overlay.Session.LayoutInput(UserEvent.Click("layout"));
        if (input is InputEventKey { Pressed: true } pressed) ShellAdapters.Overlay.Session.LayoutInput(UserEvent.Key(pressed.Keycode.ToString()));
        ReadTyping(input);
        if (_stopArm is not { Armed: not null } jobs) return;
        if (input is InputEventMouseButton { Pressed: true }) { jobs.Disarm(); return; }
        // K2 P2 (the owner's pick B1.3): any other key, a modifier too, and an Esc that closes something else.
        if (input is not InputEventKey { Pressed: true, Echo: false } key) return;
        if (Frame.OpenOverlay != null || Routes.BeforePreview) { jobs.Disarm(); return; }
        var name = WindowInput.KeyNamed(key);
        if (Frame.Keys?.Resolve(name, Frame.KeyContexts())?.Command != KeyMapModel.StopRow) jobs.Disarm();
    }

    // The rows a pending preview takes a key for: its own, and the commit row.
    internal static bool PreviewRow(string command) => ShellPreview.Handles(command) || command == RowsA.CommitRow;

    // Whether Z, X, C and S are the seats' now, and what keeps every seat from turning. K2 (run 1, A-13): the second says why.
    private bool SeatsHere() =>
        !SampleOn && _live && _seatKeys != null && _sessionOpen() && ShellLocal.Plan.Jumble
        && Routes.Place() == InputPlace.View && Frame.KeyCapture == null && Frame.OpenOverlay == null;

    private string? CanUseSeat() => ShellAdapters.Record.InView ? LiveSeatHold.Record : _preview is { Holds: true } && !ShellAdapters.Steps.OwnPreview ? LiveSeatHold.Preview
        : Jumble?.Naming.Named == null ? LiveSeatHold.NoCap : null;

    private bool TakeSeatKey(InputEventKey key)
    {
        // A modifier on its way to another key is no key yet.
        if (_seatKeys == null || SampleOn || key.Keycode is Key.Shift or Key.Ctrl or Key.Alt or Key.Meta) return false;
        if (_seatWorkspace != Frame.Workspace) { _seatWorkspace = Frame.Workspace; _liveSeats.Cancel(); }
        string? seatKey = LiveSeatHold.NormalizeKey(KeyChord.Code(key.PhysicalKeycode), OS.GetKeycodeString(key.Keycode));
        bool modified = key.CtrlPressed || key.AltPressed || key.MetaPressed;
        SeatResult result = _liveSeats.Key(_seatKeys, seatKey, key.Pressed, key.Echo, modified, SeatsHere(), CanUseSeat(), key.ShiftPressed, RowOf(key) != null,
            KeyChord.Code(key.PhysicalKeycode) is { } place && ShellTurn.ItemOf(place) != null);
        var window = Frame.GetParent() as Shell;
        switch (result.Act)
        {
            case SeatAct.Consume:
                if (!key.Pressed && KeyChord.Code(key.PhysicalKeycode) is { } up) window?.KeyCameUp(up);
                return true;
            case SeatAct.Commit:
                if (Jumble?.Naming.Named is int cap)
                    ShellSlice.Commit?.Invoke(KeyChord.Code(key.PhysicalKeycode), new MenuTurn(cap, result.Item, null, UserEvent.Key(result.Chord!)));
                return true;
            case SeatAct.PlainTurn:
                window?.Tap(key);
                return true;
            case SeatAct.PlainRelease:
                // Its row is the one that the solver's own keyboard names, as for a key that is no seat.
                if (result.PlainKey != null && SeatsHere() && !(LiveSeatHold.RunsAlone(RowOf(key)) && Frame.Press(Keymap.KeyName(false, false, false, OS.GetKeycodeString(key.Keycode)))))
                    Frame.SayKey(CanUseSeat() ?? LiveSeatHold.Alone(_seatKeys, result.PlainKey), true);
                return true;
            case SeatAct.Refuse:
                Frame.SayKey(result.Words!, true);
                return true;
            default: return false;
        }
    }

    // The binding of a key that makes the row or keeps its turn, where a view has the keys (StepKeys). In a text, a list or a menu the key is
    // theirs, and while a seat is held its keys are the seat's.
    private bool LocalHas(string name) => _live && name == "Enter" && Routes.Place() == InputPlace.View && ShellAdapters.Steps.EnterIsLocals;

    private Binding? StepKey(string name, bool echo) => ShellAdapters.Steps.Takes && _live && _sessionOpen() && Frame.KeyCapture == null && Frame.OpenOverlay == null
        && Frame.Keys?.Resolve(name, Frame.KeyContexts()) is { Command: StepsModel.KeepRow or PreviewWords.CommitRow } binding
        && StepKeys.Of(Routes.Place(), echo, false, _liveSeats.Active, binding.Command == StepsModel.KeepRow, binding.Command == PreviewWords.CommitRow) != StepAct.None ? binding : null;

    // Preview bindings take precedence over a focused repair list. Text and transients keep their own keys.
    internal bool TakePreviewKey(InputEventKey key)
    {
        if (Stray(key)) return true;
        var name = WindowInput.KeyNamed(key);
        if (!key.Pressed)
        {
            if (_previewKeys.Remove(key.PhysicalKeycode, out var pressed))
            {
                _ownKey?.Invoke(key, name, pressed);
                return true;
            }
            return TakeSeatKey(key);
        }
        if (_previewKeys.ContainsKey(key.PhysicalKeycode)) return true;
        // ADR round, P1: Enter is Local's while a turn is on its way there, so it makes neither the row nor the preview that waits.
        if (LocalHas(name)) return false;
        // Enter and the plus of the row wait among the keys that turn, in the order of the presses; held, they say it once.
        if (StepKey(name, key.Echo) is { } ofSteps)
        {
            _previewKeys.Add(key.PhysicalKeycode, ofSteps);
            _ownKey?.Invoke(key, name, ofSteps);
            return true;
        }
        if (_preview is not { Holds: true } && TakeSeatKey(key)) return true;
        if (_preview is not { Holds: true }) return false;
        // The commit key raises operation.execute, which commits this preview through RowsA (D03-P-24). The frame
        // decides (ChromeFrame.PreviewKey), so the d03-ui lane drives the same decision.
        // K2 P4-02: its row is the one that it has now, and it waits for its turn among the session's keys (Shell.OwnKey).
        // A seat key that is none of the preview's keys says that the preview waits.
        if (Frame.PreviewKey(name, PreviewRow) == null && TakeSeatKey(key)) return true;
        if (Frame.PreviewKey(name, PreviewRow) is not { } binding) return false;
        if (binding.Command == ShellPreview.CancelRow && Routes.BeforePreview) return false;
        _previewKeys.Add(key.PhysicalKeycode, binding);
        if (!key.Echo) _ownKey?.Invoke(key, name, binding);
        return true;
    }

    /// <summary>K2 P2: whether nobody gets this key (<see cref="InputRoutes"/>). The solver was told so where it means something.
    /// A run of typed text has its own words.</summary>
    internal bool NobodyTakes(InputEventKey key) => Routes.NobodyTakes(key, _stray.Contains(key.PhysicalKeycode));

    /// <summary>The row that the window's key map gives a key press now, or null.</summary>
    internal string? RowOf(InputEventKey key) =>
        Frame.Keys?.Resolve(WindowInput.KeyNamed(key), Frame.KeyContexts())?.Command;

    /// <summary>A key name of the key map ("L", "Shift+L") as the router's physical chord ("KeyL", "Shift+KeyL").</summary>
    internal static string PhysicalChord(string name)
    {
        var at = name.LastIndexOf('+') + 1;
        return name.Substring(0, at) + "Key" + name.Substring(at);
    }

    /// <summary>The engine revision of the newest presentation the core confirmed. Asked once a step, after the frame.</summary>
    public void Shown(ulong revision)
    {
        _notices?.Step();
        if (revision != _shown || _pictureStale)
        {
            _shown = revision;
            Describe();
        }
    }
}
