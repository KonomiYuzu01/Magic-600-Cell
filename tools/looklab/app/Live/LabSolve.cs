using System;
using System.Collections.Generic;
using System.Linq;
using System.IO;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The solving surface in the lab: the relationship strip on the pair's seam and its anchors in the two views, on
// demo states. The orbit facts are read from assets/seed_atlas.json; every other number is demo data.
internal sealed class LabSolve
{
    public SolvingDemo Demo { get; }
    public RelationStrip Strip { get; }
    public OrbitRail Rail { get; }
    public OperationDraft Draft { get; } = new();
    public DraftLine Line { get; }
    // The Library dock (ADR-D01.69): sample records; Enter adds a macro to the active phase, Shift+Enter previews it alone.
    public LibraryModel Library { get; } = new();
    public LibraryPanel LibraryView { get; }
    public const string MacroPreview = LibraryModel.PreviewArgument;
    // The setup slot under the Target (ADR-D01.68): the built-in setup search on demo data.
    public SetupSearch Setup { get; } = new();
    private readonly LabDemo session; private int sample; private bool staged;
    public AnchorLayer? GlobalAnchors { get; private set; }
    public AnchorLayer? LocalAnchors { get; private set; }
    // ADR-D03.21 (C8): the solver's blocks (sample data: one for each block record of the Library) and the block map
    // each view draws of them. The map is off until the host turns it on: Look Lab draws none.
    public BlockSet Blocks { get; }
    public BlockLayer? GlobalBlocks { get; private set; }
    public BlockLayer? LocalBlocks { get; private set; }
    private bool drawsBlocks;
    public bool DrawsBlocks
    {
        get => drawsBlocks;
        set
        {
            drawsBlocks = value;
            foreach (BlockLayer? layer in new[] { GlobalBlocks, LocalBlocks }) if (layer != null && GodotObject.IsInstanceValid(layer)) layer.Visible = value;
        }
    }

    // ADR-D03 C22 (ADR-D03.23; ADR-D01.69): the block marks. Off until a host asks, as the block map is: each view's
    // block layer then draws a block's state marks beside its role's square, and the Library before a block row's name.
    // What the sample says of a block is BlockStates' reading of the solver's blocks, the sample's state and the
    // positions the solver protected; a name that is no block's (the located object's box) has no state.
    public BlockState BlockStateOf(string name) =>
        Blocks.Find(name) is { } block ? BlockStates.Of(block, Demo.State, Locks, Blocks.Active(Library.Selected, Demo.State.Orbit)) : BlockState.None;
    private bool drawsBlockMarks;
    public bool DrawsBlockMarks
    {
        get => drawsBlockMarks;
        set
        {
            drawsBlockMarks = value;
            foreach (BlockLayer? layer in new[] { GlobalBlocks, LocalBlocks })
                if (layer != null && GodotObject.IsInstanceValid(layer)) { layer.States = value ? BlockStateOf : null; layer.Again(); }
            LibraryView.BlockMarks = value ? BlockStateOf : null;
        }
    }
    // ADR-D03.24, .25 (C10): the state arrow each main view draws, from the case StateArrow gives for that view's own
    // two points. A view draws one once the host describes it (DrawArrows): how the view sees a position, the name of
    // its chart, and the part of the view's slot it draws in (null: all of it). Look Lab describes none and draws none.
    public sealed record ArrowView(Func<int, int, SeenPoint> Seen, Func<string> Chart, Func<Rect2>? Pane = null);
    public ArrowLayer? GlobalArrow { get; private set; }
    public ArrowLayer? LocalArrow { get; private set; }
    private readonly ArrowMemory globalMemory = new(), localMemory = new();
    private ArrowView? globalArrow, localArrow;
    public void DrawArrows(ArrowView? global, ArrowView? local)
    {
        globalArrow = global; localArrow = local; globalMemory.Clear(); localMemory.Clear();
        if (GlobalArrow != null && GodotObject.IsInstanceValid(GlobalArrow)) { GlobalArrow.Visible = global != null; GlobalArrow.Again(); }
        if (LocalArrow != null && GodotObject.IsInstanceValid(LocalArrow)) { LocalArrow.Visible = local != null; LocalArrow.Again(); }
    }
    // The case one view is in now. The memory of case (c) holds for the committed revision, the view's chart and its
    // pane's size; the strip's own switch says where the numerals are undefined (ADR-D02.6), and no arrow is drawn there.
    private ArrowDrawing? ArrowOf(ArrowView? view, ArrowMemory memory, ArrowLayer? layer)
    {
        if (view == null || layer == null || !GodotObject.IsInstanceValid(layer)) return null;
        Vector2 size = layer.Pane().Size; SolvingState state = Demo.State;
        if (size.X <= 0 || size.Y <= 0) return null;
        memory.At(state.Revision, view.Chart(), FormattableString.Invariant($"{size.X:0}x{size.Y:0}"));
        SeenPoint End(int? position) => position is int p && p >= 0 && p < state.Facts.Pieces ? view.Seen(state.Orbit, p) : SeenPoint.None;
        return StateArrow.Of(state, Strip.Undefined, End(state.WantedAt), End(state.Target), new ArrowMetrics(size.X, size.Y, ArrowLayer.MinLength(frame.Tokens)), memory);
    }
    // ADR-D03.30 (A14): the core loop's keys on sample data (BlockKeys): the Target steps through the active block's
    // members, the piece at the Target joins or leaves that block, and a position is protected or released. Only a
    // host that binds the keys calls this; Look Lab does not.
    public PositionLocks Locks { get; } = new();

    // ADR-D03.30 (A14): the row a key runs. X while the pointer is on a rail cell is that orbit's lock, and the key's
    // notice then names the row that ran, so the binding's own label is dropped; every other key keeps its binding.
    // Only a host's key path asks: a row the palette or a menu runs keeps its meaning.
    public Binding KeyRow(Binding binding) =>
        BlockKeys.OnRail(binding.Command, binding.Argument, Rail.Hovered, Demo.State) is { } onRail
            ? binding with { Command = onRail.Command, Argument = onRail.Argument, Label = null } : binding;

    public void BlockKey(string command, string? argument, string label)
    {
        string? key = Demo.By; string? why; string said;
        Demo.By = key == null ? label : key + KeyNotice.Separator + label;
        try { why = BlockKeys.Run(command, argument, Demo, Blocks, Locks, Library.Selected, out said); }
        finally { Demo.By = key; }
        if (why != null) { frame.Say($"{label}: {why}", true); return; }
        Rail.Refresh(); frame.Say(said);
    }
    // Global outlines only the active block and anchors every other; Local outlines each block it shows a member of.
    public IReadOnlyList<BlockMark> GlobalBlockMarks() =>
        WithLocated(BlockPlaces.Of(Blocks.Global(Blocks.Active(Library.Selected, Demo.State.Orbit)), Demo.State, globalPlace), globalPlace);
    public IReadOnlyList<BlockMark> LocalBlockMarks() =>
        WithLocated(BlockPlaces.Of(Blocks.Local((orbit, piece) => localPlace?.Invoke(orbit, BlockPlaces.Where(Demo.State, orbit, piece)) != null), Demo.State, localPlace), localPlace);

    // ADR-D03 C25 (LV1; D03-C-17): the object that object.locate selected, a piece or a position of the orbit that was
    // the working one. Both views outline it at once, after their blocks, through the same layer and with the
    // placeholder a named block's outline has. It names a piece or a position of an orbit, which every sample state
    // has, so it stays through a commit, a change of the working orbit and another state; object.inspect.clear lets it go.
    public LocatedObject? Located { get; private set; }
    private IReadOnlyList<BlockMark> WithLocated(IReadOnlyList<BlockMark> marks, Func<int, int, (double X, double Y)?>? project) =>
        ObjectRows.MarkOf(Demo.State, Located, project) is { } mark ? marks.Append(mark).ToArray() : marks;
    // Why one of the three object rows cannot run now, or null, for a host's gate and for the row itself.
    public const string NotSelected = "nothing is selected";
    public string? ObjectReason(string command, string? argument) => command switch
    {
        // The acceptance run of 8 December 2026 (A2): Locate without its object is no longer unavailable. The palette
        // asks for the object (argument entry, PaletteModel.Lacks), and the row run without one is refused with its form.
        ObjectRows.LocateRow when argument == null => null,
        ObjectRows.LocateRow => ObjectRows.Reason(Demo.State, argument),
        ObjectRows.InspectRow => argument != null ? ObjectRows.Reason(Demo.State, argument) : Located == null ? ObjectRows.Nothing : null,
        _ => Located == null ? NotSelected : null,
    };
    // The views that outline the located object now, for a dump and a check: each needs a projection that shows its place.
    public (bool Global, bool Local) LocatedIn => (ObjectRows.MarkOf(Demo.State, Located, globalPlace) != null, ObjectRows.MarkOf(Demo.State, Located, localPlace) != null);
    private readonly ChromeFrame frame;

    public static bool Handles(string command) => command is "target.current.set" or "target.next.set" or "target.next.activate" or "target.next.clear" or
        "buffer.assign" or "target.frame.set" or "orbit.switch" or "input.destination.set" or "intent.set" or "operation.phase.select" or "operation.phase.edit" or "operation.phase.append_twist" or
        "macro.add" or "macro.select" or "macro.filter" or "macro.base.open" or "library.branch.toggle" or "protection.policy.set" or
        ObjectRows.LocateRow or ObjectRows.InspectRow or ObjectRows.ClearRow or
        LibraryModel.SaveRow or SetupSearch.Search or SetupSearch.Use;

    // ADR-D03 A22 (ADR-D01.18; D03-L-08): what the palette is opened over. The rail's cell under the pointer is its
    // orbit. Otherwise the Library's selected record is, while the pointer is on its row or the keyboard is in the
    // Library (LibraryPanel.OnSelected): a macro or a block (SampleSelections). No view keeps a piece yet, so a piece
    // is no selection here.
    public PaletteSelection? PaletteOver()
    {
        if (Rail.Hovered is int orbit && orbit >= 0 && orbit < OrbitAtlas.Count) return SampleSelections.Orbit(orbit);
        return Library.Current is { } record && LibraryView.OnSelected() ? SampleSelections.Record(record) : null;
    }
    // The finder's argument names a selection ("> command.find O12"): the palette then opens over it.
    public PaletteSelection? SelectionOf(string? reference) => SampleSelections.Of(reference, Library);
    public string? SelectionReason(string? reference) => SelectionOf(reference) == null ? SampleSelections.NoSelection : null;

    // ADR-D03 B15 (ADR-D01.11; D03-P-21): why macro.save cannot run now, or null. It saves the pending preview's word,
    // so it needs a ready preview with twists that is not a whole repair, and a name the Library can take. A preview
    // that is impossible, stale or refused is not saved: a macro is a word the check has passed (a finite legal
    // witness), and the bar's Commit is off for the same three (ADR-D01.11). With no name, or one of spaces alone,
    // the row is open: it asks for the name in the commit bar, where the preview is.
    public const string NoPreview = "there is no preview to save", WholeRepair = "a whole repair is not saved as a macro";
    public static string NotReady(Preview preview) => $"the preview is {SessionWidgets.Status[preview.Status].Text}, and only a ready preview is saved as a macro";
    public string? SaveReason(string? name) => HistoryWord.Names(name) ? SaveFromHistoryReason(name) : session.Preview.Pending switch
    {
        null => NoPreview,
        { WholeOnly: true } => WholeRepair,
        { Moves.Count: 0 } => LibraryModel.NoWord,
        // The acceptance run of 8 December 2026 (A14): a sample's word is not the solver's; it is refused, and says so.
        { } fromSample when session.SampleShown.Holds(fromSample) => SampleStaging.NothingToSave,
        { Status: not PreviewStatus.Ready } unready => NotReady(unready),
        _ => string.IsNullOrWhiteSpace(name) ? null : Library.NameReason(name),
    };

    // ADR-D03 B16 (D03-P-27; ADR-D01.15): the row with entries of the move history, "history:<ids> [name]", saves their
    // word instead, whatever the preview is. It needs entries of the line with twists and a name the Library can
    // take. With no name the row is open: it asks for the name in the History dock, where the entries are.
    // The copy row's and the replay's reasons, for a host's gate: each reads its entries before the press.
    public string? CopyReason(string? reference) => session.CopyReason(reference);
    public string? ReplayReason(string? reference) => HistoryWord.Reason(session.Moves, reference);
    private string? SaveFromHistoryReason(string? reference)
    {
        if (HistoryWord.Reason(session.Moves, reference) is { } why) return why;
        if (HistoryWord.Word(HistoryWord.Find(session.Moves, reference)).Count == 0) return LibraryModel.NoWord;
        return HistoryWord.Split(reference).Name is { } name ? Library.NameReason(name) : null;
    }

    // The two views' projections of a position of an orbit, for the anchors (LabFrame reads them from the views).
    private readonly Func<int, int, (double X, double Y)?>? globalPlace, localPlace;

    public LabSolve(ChromeFrame frame, string root, Func<string, double> seconds, Action<string, string?> run, LabDemo session,
        Func<int, int, (double X, double Y)?>? globalPlace = null, Func<int, int, (double X, double Y)?>? localPlace = null)
    {
        this.frame = frame; this.session = session; this.globalPlace = globalPlace; this.localPlace = localPlace;
        Line = new DraftLine(Draft, () => frame.Tokens); Line.Command += run;
        LibraryView = new LibraryPanel(Library, () => frame.Tokens); LibraryView.Command += run;
        // The draft is staged as the preview whenever it changes; the host's commit bar commits it. A commit or a
        // discard of that preview empties the draft.
        Draft.Changed += Stage;
        // A preview of something else (a library macro alone, a sample) replaces the draft's preview and leaves the
        // draft as it is: the draft stages itself again at its next change.
        session.Preview.Changed += () =>
        {
            if (!staged) return;
            if (session.Preview.Pending == null) { staged = false; Draft.Clear(); }
            else if (session.Preview.Pending.Source != "draft") staged = false;
        };
        session.Named = preview => preview.Source == "draft" ? ("hand", $"operation ({preview.Moves.Count} twists)") : null;
        // ADR-D03 B3 (D03-P-14, D03-P-06): a Library macro's preview names the Library and the record's inputs as its chain,
        // and a sample's names its author class; admission reads the chain and the overlay's frame follows the class.
        // C1, minor 2 (R6 N-1): the sample preview and the sample setup slot take one release sequence.
        session.Preview.Releases = Setup.Releases;
        session.Preview.SourceOf = (source, statement) => source == LibraryModel.Source ? Library.OriginOf(statement) : PreviewSamples.OriginOf(source);
        // A parameter of a staged draft belongs to one of its twists: the draft changes and stages itself again.
        session.Reparam = (preview, index, value) =>
        {
            if (preview.Source != "draft") return false;
            for (int phase = 0, seen = 0; phase < OperationDraft.Phases.Count; phase++)
                for (int i = 0; i < Draft.Twists(phase).Count; i++)
                {
                    string twist = Draft.Twists(phase)[i]; IReadOnlyList<StatementParameter> own = InlineParameters.Find(twist);
                    if (index >= seen + own.Count) { seen += own.Count; continue; }
                    string[] twists = Draft.Twists(phase).ToArray(); twists[i] = InlineParameters.With(twist, own[index - seen], value);
                    Draft.Edit(OperationDraft.Phases[phase] + ": " + string.Join("; ", twists)); return true;
                }
            return true;
        };
        Draft.HeldCleared += () => { Rail!.Armed.Release(); Rail.Refresh(); };
        Draft.Changed += () => { LocalAnchors?.QueueRedraw(); };
        Demo = new SolvingDemo(OrbitAtlas.Parse(File.ReadAllText(Path.Combine(root, "assets/seed_atlas.json")))) { Draft = Draft };
        Demo.Setup = Setup;
        // The setup rows answer one revision: when the state on screen changes they go stale (rev 6 J-7).
        Demo.Changed += () => Setup.Follow(Demo.State);
        Blocks = BlockSet.Sample(Demo.Atlas, Library.Records, Demo.State.Orbit);
        Strip = new RelationStrip(Demo, () => frame.Tokens, seconds);
        Strip.Command += run; Strip.DemoNext += Demo.NextState;
        Rail = new OrbitRail(Demo, () => frame.Tokens); Rail.Command += run;
        // The Library's signatures are laid out in the rail's order and follow its setting.
        LibraryView.RailOrder = () => OrbitRailModel.Order(Demo.Atlas, Rail.ByOrbitId); Rail.OrderChanged += LibraryView.Refresh; LibraryView.Refresh();
        // ADR-D01.70: the preview view and History draw the same signature in the same order.
        session.PreviewView.RailOrder = session.History.RailOrder = LibraryView.RailOrder;
        Rail.OrderChanged += session.PreviewView.Refresh; Rail.OrderChanged += session.History.Refresh; session.PreviewView.Refresh(); session.History.Refresh();
        frame.SetSeam(Strip); frame.SetPairHead(Rail); frame.HostKeys["F11"] = Demo.NextState;
        frame.SetContent(OrbitMap.Pane, new OrbitMapView(Rail.Source, Rail.Cells, null, null, null, () => frame.Tokens) { Sample = Rail.Open });
        frame.Rebuilt += Attach; frame.Recoloured += () => { Strip.Recolour(); Rail.Recolour(); GlobalBlocks?.Again(); LocalBlocks?.Again(); GlobalArrow?.Again(); LocalArrow?.Again(); };
    }

    // The anchors, the blocks and the arrow are laid over the views anew with every rebuild of the frame. Views that stayed give the last ones back first.
    private void Attach()
    {
        Strip.Recolour(); Rail.Recolour();
        foreach (Control? old in new Control?[] { GlobalAnchors, LocalAnchors, GlobalBlocks, LocalBlocks, GlobalArrow, LocalArrow })
            if (old != null && GodotObject.IsInstanceValid(old) && !old.IsQueuedForDeletion()) { old.GetParent()?.RemoveChild(old); old.QueueFree(); }
        GlobalAnchors = new AnchorLayer(Strip, () => frame.Tokens, true, () => frame.PairSideBySide ? new Vector2(1, .5f) : new Vector2(.5f, 1));
        LocalAnchors = new AnchorLayer(Strip, () => frame.Tokens, false, () => frame.PairSideBySide ? new Vector2(0, .5f) : new Vector2(.5f, 0));
        LocalAnchors.GripDraft = () => Draft.Route == InputRoute.Draft;
        GlobalAnchors.Project = globalPlace; LocalAnchors.Project = localPlace;
        // The block map lies under the strip's anchors, so an anchor stays readable on a block.
        GlobalBlocks = new BlockLayer(() => frame.Tokens, GlobalBlockMarks) { Visible = DrawsBlocks, States = DrawsBlockMarks ? BlockStateOf : null };
        LocalBlocks = new BlockLayer(() => frame.Tokens, LocalBlockMarks) { Visible = DrawsBlocks, States = DrawsBlockMarks ? BlockStateOf : null };
        frame.Global.Slot.AddChild(GlobalBlocks); frame.Local.Slot.AddChild(LocalBlocks);
        // The state arrow lies over the block map and under the anchors, which mark its two ends.
        GlobalArrow = new ArrowLayer(() => frame.Tokens, () => ArrowOf(globalArrow, globalMemory, GlobalArrow), () => globalArrow?.Pane?.Invoke() ?? default) { Visible = globalArrow != null };
        LocalArrow = new ArrowLayer(() => frame.Tokens, () => ArrowOf(localArrow, localMemory, LocalArrow), () => localArrow?.Pane?.Invoke() ?? default) { Visible = localArrow != null };
        frame.Global.Slot.AddChild(GlobalArrow); frame.Local.Slot.AddChild(LocalArrow);
        frame.Global.Slot.AddChild(GlobalAnchors); frame.Local.Slot.AddChild(LocalAnchors); Line.Refresh();
    }

    private static readonly string[] SampleTwists = { "twist(cell 5, axis 0, +1)", "twist(cell 40, axis 2, -1)", "twist(cell 77, axis 3, +1)", "twist(cell 117, axis 1, -1)" };

    private void Stage()
    {
        if (Draft.CanStage) { staged = true; session.StageDraft(Draft.Statement, Draft.Word, Draft.StagedCheck(), Draft.PrefixCheck()); Line.Settle(PreviewModel.Settle); }
        else if (staged && session.Preview.Pending is { Source: "draft" }) { staged = false; session.Preview.Discard(); }
    }

    // The bar under the views: the draft line over the host's commit bar, or beside it where the host asks for the one
    // commit bar of ADR-D03.32 (CommitLine.OneLine); it follows the density when the tokens change.
    public CommitLine? Both { get; private set; }

    public Control Bars(Control commitBar)
    {
        Both = new CommitLine(Line, commitBar, () => frame.Tokens);
        CommitLine both = Both;
        frame.Rebuilt += both.Arrange; frame.Recoloured += both.Arrange;
        return both;
    }

    private bool Drafting(string command, string? argument, string label)
    {
        string? why = null; string said = label;
        switch (command)
        {
            case "input.destination.set": why = Draft.SetRoute(argument); said = Draft.Route == InputRoute.Draft ? "Draft: twists join the active phase" : "Direct: a twist is one complete operation"; break;
            case "operation.phase.select": why = Draft.SelectPhase(argument); said = "Active phase: " + OperationDraft.Phases[Draft.Active]; break;
            case "operation.phase.edit": why = Draft.Edit(argument); said = $"{Draft.Count} twists in the draft"; break;
            case "intent.set": Draft.SetGoal(argument); said = Draft.Goal == null ? "Goal: unset" : $"Goal: {Draft.Goal} ({SolvingDemo.Mark})"; break;
            case "macro.add":
                // The macro by its own name: a Template's is its binding, so the screen says which Target the word is for.
                string? adding = Library.Macro(argument, Demo.State).Macro?.Name ?? argument ?? Library.Current?.Name; why = Library.Insert(Draft, argument, Demo.State);
                said = $"{OperationDraft.Phases[Draft.Active]}: {adding} added ({Draft.Count} twists in the draft)"; break;
            case "macro.select": why = Library.Select(argument); said = "Library: " + Library.Selected; break;
            // ADR-D03 B15: Promote. The pending preview's word becomes a macro of the Library under the name given; the
            // preview stays as it is, and nothing is selected, inserted or executed.
            // ADR-D03 B16: the entries' word becomes a macro under the name that follows them. The history and the
            // preview stay as they are, and nothing is selected, inserted or executed.
            case LibraryModel.SaveRow when HistoryWord.Names(argument):
                why = SaveReason(argument);
                if (why == null && HistoryWord.Split(argument).Name == null)
                {
                    if (frame.Reveal(DockSide.Right, session.HistoryDock)) frame.Flush();
                    session.History.AskName(argument!); return true;
                }
                IReadOnlyList<HistoryEntry> entries = HistoryWord.Find(session.Moves, argument); IReadOnlyList<string> word = HistoryWord.Word(entries);
                string? given = HistoryWord.Split(argument).Name;
                why ??= Library.Save(given, word, $"saved from history {HistoryWord.Said(entries)}");
                said = $"Library: saved {given} as a macro ({word.Count} twists, from history {HistoryWord.Said(entries)})";
                if (why == null)
                {
                    session.History.LetNameGo();
                    if (frame.Reveal(DockSide.Left, "library")) frame.Flush();
                }
                break;
            case LibraryModel.SaveRow:
                Preview? kept = session.Preview.Pending;
                why = SaveReason(argument);
                // The row with no name asks for one where the preview is: the commit bar's name field (Promote's press,
                // the finder's row and a typed line with no name all come here). Nothing is saved yet.
                if (why == null && string.IsNullOrWhiteSpace(argument)) { session.Bar.AskName(); return true; }
                why ??= Library.Save(argument, kept!.Moves, $"saved from preview #{kept.Id} ({kept.Source})", kept.Provenance);
                said = $"Library: saved {argument?.Trim()} as a macro ({kept?.Moves.Count} twists, from preview #{kept?.Id})";
                if (why == null)
                {
                    session.Bar.LetNameGo();
                    // Where the saved macro shows: the Library dock, opened if it is closed and shown over the fold in
                    // a window that folds it to its rail. The keyboard stays where it was.
                    if (frame.Reveal(DockSide.Left, "library")) frame.Flush();
                }
                break;
            // ADR-D03 C25: object.locate selects a piece or a position of the working orbit, and both views outline it
            // at once; object.inspect names what is selected, or the object its argument names, on the status line;
            // object.inspect.clear lets the selection go. None of the three touches the puzzle's state.
            case ObjectRows.LocateRow:
                // The acceptance run of 8 December 2026 (A2): the row's own reason, which names the object's form where
                // there is none; ObjectReason no longer refuses it for the gate.
                why = ObjectRows.Reason(Demo.State, argument);
                if (why == null) { Located = ObjectRows.Read(Demo.State, argument); said = ObjectRows.Said(Demo.State, Located!); GlobalBlocks?.Again(); LocalBlocks?.Again(); }
                break;
            case ObjectRows.InspectRow:
                why = ObjectReason(command, argument);
                if (why == null) said = ObjectRows.Line(Demo.State, argument != null ? ObjectRows.Read(Demo.State, argument)! : Located!);
                break;
            case ObjectRows.ClearRow:
                why = ObjectReason(command, argument);
                if (why == null) { said = "No longer selected: " + Located!.Name; Located = null; GlobalBlocks?.Again(); LocalBlocks?.Again(); }
                break;
            case "macro.filter": Library.SetFilter(argument ?? ""); OpenLibrary(); said = Library.Filtering ? $"Library: {Library.Shown.Count} records match" : "Library: no filter"; break;
            case "macro.base.open": OpenLibrary(); said = "Library"; break;
            case "library.branch.toggle": why = Library.Toggle(argument); said = "Library: " + argument; break;
            case "protection.policy.set": why = Draft.SetPolicy(argument); said = $"Check mode: {Draft.Mode}, {Draft.Checked.ToString().ToLowerInvariant()} (demo rule)"; break;
            // ADR-D01.68: the solver names the target; the search lists rows, and the solver picks one.
            case SetupSearch.Search:
                why = Setup.Run(Demo.State, argument);
                said = Setup.Current is { } found
                    ? found.Rows.Count == 0 ? "Setup search: " + Setup.EmptyLine() : $"Setup search: {found.Rows.Count} rows for {OrbitAtlas.Position(found.Place)} ({SolvingDemo.Mark})"
                    : "Setup search";
                break;
            case SetupSearch.Use:
                why = Setup.Fill(argument, Draft, new UserEvent("command", command + " " + argument));
                said = $"Setup row {argument}: Prepare and Cleanup set around Core ({Draft.Count} twists in the draft)"; break;
            case "operation.phase.append_twist":
                string twist = argument ?? SampleTwists[sample++ % SampleTwists.Length];
                // In Direct a twist key commits its twist; a typed line only stages it (ADR-D01.58).
                if (Draft.Route == InputRoute.Direct) { if (CommitPaths.DirectTwistCommits(session.Surface)) session.CommitDirect(twist); else session.StageTwist(twist); return true; }
                Draft.Append(twist); said = $"{OperationDraft.Phases[Draft.Active]}: {CapNaming.Beside(twist)}"; break;
            default: return false;
        }
        frame.Say(why != null ? $"{label}: {why}" : said, why != null); return true;
    }

    // The Library dock opens on the left, over the fold in a narrow window, with its filter ready for the keyboard.
    private void OpenLibrary()
    {
        frame.Reveal(DockSide.Left, "library");
        frame.Flush(); LibraryView.Focus();
    }

    // ADR-D03 B13 (ADR-D03.33; ADR-D01.76): the Cycles tool's panel, on the sample rule. Its operation is the
    // Library's selection (CyclesTool.For). Its orbit is the one picked in the panel, or the working orbit where the
    // read covers it. The panel reads: nothing here stages, previews or commits, and the Library's selection is not
    // changed.
    public const string CyclesWidgetId = "cycles";
    private int? cyclesOrbit;
    public CyclesShown CyclesNow() => CyclesTool.For(Library, Demo.State, cyclesOrbit);

    // ADR-D03 B14 (ADR-D01.76; ADR-D01.61): Residuals, Protection check, Macro facts, Compare macros and Structure,
    // each a tool slot on sample results. Their release numbers are the setup slot's, the session's one sequence.
    public const string ToolWidgetId = "tool";
    private BuiltInTools? tools;
    public BuiltInTools Tools => tools ??= new BuiltInTools(Setup.Releases);

    // A built-in tool's panel by its id, as a program's panel is given (ADR-D01.30); null for any other id.
    public ScriptPanelSpec? ToolPanel(string id)
    {
        PanelWidget? widget = id == CyclesTool.PanelId ? new CyclesWidget(CyclesWidgetId, "", CyclesNow())
            : BuiltInTools.Of(id) is { } kind ? new ToolWidget(ToolWidgetId, "", Tools.Shown(kind, Demo.State, Library)) : null;
        if (widget == null) return null;
        string name = id == CyclesTool.PanelId ? CyclesTool.Name : BuiltInTools.Name(BuiltInTools.Of(id)!.Value);
        return new ScriptPanelSpec(id, name, CyclesTool.Program, Array.Empty<(string, string)>(), Array.Empty<(string, double)>()) { Widgets = new[] { widget } };
    }

    // A tool panel's widget word: the Cycles panel's orbit; a tool's Run; the macro Compare macros compares with.
    public void ToolUsed(string panel, string widget, string value)
    {
        if (panel == CyclesTool.PanelId && widget == CyclesWidgetId && int.TryParse(value, System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out int orbit))
            cyclesOrbit = orbit;
        if (BuiltInTools.Of(panel) is not { } kind || widget != ToolWidgetId) return;
        if (value == BuiltInTools.RunWord) Tools.Run(kind, Demo.State, Library);
        else if (value.StartsWith(BuiltInTools.WithPrefix, StringComparison.Ordinal)) { Tools.Compare(value.Substring(BuiltInTools.WithPrefix.Length), Library); Tools.Follow(Demo.State, Library); }
    }

    // The scripts host mounts the tools' panels; a mounted panel follows the state and the Library's selection, and
    // a tool's shown result goes stale when its input is no longer the one on screen.
    public void MountTools(LabScripts scripts)
    {
        scripts.HostTools(ToolPanel, ToolUsed);
        void Follow()
        {
            Tools.Follow(Demo.State, Library);
            scripts.ToolChanged(CyclesTool.PanelId);
            foreach ((_, _, string panel, _) in BuiltInTools.Table) scripts.ToolChanged(panel);
        }
        Demo.Changed += Follow; Library.Changed += Follow;
    }

    // Shift+Enter in the Library: the macro alone as the preview; the draft keeps its twists.
    public void PreviewMacro(string name)
    {
        (LibraryRecord? macro, string? why) = Library.Macro(name, Demo.State);
        if (why != null) { frame.Say("Preview: " + why, true); return; }
        session.StageMacro(macro!.Name, macro.Word);
    }

    // operation.preview setup:<row>: the picked setup row alone as the preview; the draft keeps its twists. The host
    // submits the row's word; the program never picks or stages a row by itself (ADR-D01.68).
    public void PreviewSetup(string row)
    {
        string? why = Setup.Alone(row, new UserEvent("command", "operation.preview " + SetupSearch.PreviewArgument + row), out SetupRow? found);
        if (why != null) { frame.Say("Preview: " + why, true); return; }
        session.StageSetup(found!.Number, found.Word);
    }

    public void Execute(string command, string? argument, string label)
    {
        if (Drafting(command, argument, label)) return;
        // ADR-D03 B8: the change's record names who asked: the key, where the host named one, and the row's label.
        string? key = Demo.By; StripDelta? last = Demo.Delta; string? why;
        Demo.By = key == null ? label : key + KeyNotice.Separator + label;
        // The acceptance run of 8 December 2026 (A4): a buffer's step (the A and B keys) passes the Target and the other
        // buffer (BufferSteps), so it never makes an ill-formed tuple; E's step stays SetTarget's own.
        try
        {
            why = command switch
            {
                "target.current.set" => Demo.SetTarget(argument),
                "buffer.assign" => Demo.AssignBufferPassing(argument),
                "target.frame.set" => Demo.SetFrame(argument),
                "orbit.switch" => Demo.SwitchOrbit(argument),
                "target.next.set" => Demo.SetNext(argument),
                "target.next.clear" => Demo.ClearNext(),
                _ => Demo.ActivateNext(),
            };
        }
        finally { Demo.By = key; }
        if (why != null) { frame.Say($"{label}: {why}", true); return; }
        // A fact, never an instruction.
        SolvingState s = Demo.State; var bad = s.Problems();
        // ADR-D03 B8 (ADR-D03.29): with the strip's readings on, the notice says what changed, in the record's words; a
        // command that ran and left the strip as it was says so.
        string said = !Strip.Reads ? (s.Wanted != null && s.WantedPlace().Length > 0 ? "Wanted is " + s.WantedPlace() : label)
            : Demo.Delta is { } delta && !ReferenceEquals(delta, last) ? delta.Words() : StripDelta.Nothing;
        frame.Say(bad.Count > 0 ? "invalid: " + bad[0].Text : said, bad.Count > 0);
    }
}
