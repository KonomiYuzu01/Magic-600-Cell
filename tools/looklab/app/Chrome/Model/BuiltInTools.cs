using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 B14 (ADR-D01.76; ADR-D01.61; ADR-D01.70; D03-S-17, D03-S-02, D03-S-13): the other shipped built-in tools, on
// sample results: Residuals, Protection check, Macro facts, Compare macros and Structure. Setup search has its slot
// under the Target cell and Cycles has its panel (B13).
// - Each fills a tool slot, the slot model the setup slot uses. A result is taken only when it answers the latest
//   request: the same release, input digest and parameters. When the tool's input changes, a shown result goes
//   stale; back at that input it shows again. Release numbers come from the session's one sequence.
// - Each ships with its BoundaryClass and its PrincipleRecord; without either it refuses every run.
// - A tool that speaks of a macro shows that macro's effect signature, the one the Library, the preview and History
//   show (ADR-D01.70).
// - The tools read. A run changes no mechanical state, stages nothing, ranks nothing and proposes no move. Compare
//   macros lists two macros' facts side by side, in orbit-id order, and names no better one.
// - Unknown is never zero: an orbit a tool has no fact about reads as unknown.
// Left for K2: the tools' modules and their kernel reads.
public enum BuiltInTool { Residuals, ProtectionCheck, MacroFacts, CompareMacros, Structure }

// What a tool's panel shows: its slot and the slot's word, the lines of the result it shows (none without one),
// whether that result is stale, the signatures of the macros it speaks of, the macros Compare macros can take with
// the one it has, and the tool's declaration.
public sealed record ToolShown(BuiltInTool Kind, string Name, ToolSlot Slot, (string Text, string Mark) Word, IReadOnlyList<string> Lines, bool Stale,
    IReadOnlyList<(string Macro, EffectSignature Signature)> Signatures, IReadOnlyList<string> Others, string? Other, ToolDeclaration Tool);

// The widget a host arranges for a tool's panel (ADR-D01.30).
public sealed record ToolWidget(string Id, string Label, ToolShown Shown) : PanelWidget(Id, Label);

public sealed class BuiltInTools
{
    // A panel's widget words: Run, and the macro Compare macros compares with.
    public const string RunWord = "run", WithPrefix = "with:";
    public const string NeedsMacro = CyclesTool.NoOperation;
    public const string NeedsOther = "it takes another macro: pick one in the panel";
    public const string SampleLine = "Sample results (demo data).";
    public const string OtherOrbits = "Other orbits: unknown";

    public static readonly IReadOnlyList<(BuiltInTool Kind, string Name, string PanelId, BoundaryClass Class)> Table = Array.AsReadOnly(new[]
    {
        (BuiltInTool.Residuals, "Residuals", "tools.residuals", BoundaryClass.Analysis),
        (BuiltInTool.ProtectionCheck, "Protection check", "tools.protection-check", BoundaryClass.Protection),
        (BuiltInTool.MacroFacts, "Macro facts", "tools.macro-facts", BoundaryClass.Analysis),
        (BuiltInTool.CompareMacros, "Compare macros", "tools.compare-macros", BoundaryClass.Analysis),
        (BuiltInTool.Structure, "Structure", "tools.structure", BoundaryClass.Analysis),
    });

    public static string Name(BuiltInTool kind) => Table.First(row => row.Kind == kind).Name;
    public static string PanelId(BuiltInTool kind) => Table.First(row => row.Kind == kind).PanelId;
    public static BuiltInTool? Of(string panel) => Table.Where(row => row.PanelId == panel).Select(row => (BuiltInTool?)row.Kind).FirstOrDefault();
    public static string RunTip(string name) => "Run " + name + " on what is shown now. It reads: nothing is staged or committed";

    private static PrincipleRecord Stub(string specification, string decomposition, string reason, string notMeant) => new(
        Specification: specification + " (sample results, demo data).",
        Justification: PrincipleRecord.None + "the results here are demo data; the shipped tool's certificate comes with its module.",
        Instance: PrincipleRecord.None + "this build has no engine; the real-geometry instance comes with the tool's module (LB6.1).",
        Decomposition: decomposition, Reason: reason, NotMeant: notMeant, Sample: true);

    // The sample principle-record stubs: each part is text or a typed "none, because".
    public static ToolDeclaration Declared(BuiltInTool kind) => new(Name(kind), Table.First(row => row.Kind == kind).Class, kind switch
    {
        BuiltInTool.Residuals => Stub("Each orbit's residual in the state on screen: pieces not home, in the wrong buffer, misoriented and with an unknown frame",
            "one read of the state's residuals, orbit by orbit.", "a residual counts the pieces of one class in one orbit, so an orbit is exactly solved when every class is known and zero.",
            "an orbit whose residual is unknown is not solved and not unsolved; the tool says nothing about how to lower a residual."),
        BuiltInTool.ProtectionCheck => Stub("Whether a macro moves a piece of a protected orbit",
            "one evaluation of the macro's effect on each protected orbit.", "a macro that moves no piece of a protected orbit leaves that orbit's pieces where they are.",
            "a pass says nothing about orbits that are not protected, and nothing about whether to run the macro."),
        BuiltInTool.MacroFacts => Stub("A macro's length and its effect on each orbit the check measures",
            "the macro's word, its reduction and one effect count per measured orbit.", "the effect of a word is the product of its twists' effects, in order.",
            "an orbit with no measurement is unknown, never untouched; the facts do not say when the macro is useful."),
        BuiltInTool.CompareMacros => Stub("Two macros' lengths, effects and effect signatures side by side",
            "the facts of each macro, read alone, then set beside each other in orbit-id order.", "two words with different effects on an orbit are different operations on it.",
            "it names no better macro and orders nothing by merit; equal signatures do not make two macros the same word."),
        _ => Stub("The working orbit's place in the puzzle: its pieces, its orientation group, its stage and the orbits it touches",
            "one read of the orbit atlas.", "the atlas is fixed by the model, so these facts do not change with the state.",
            "it describes the orbit and proposes no order of work."),
    });

    private readonly ReleaseRecord releases;
    private readonly Dictionary<BuiltInTool, ToolSlot> slots = new();
    private readonly Dictionary<BuiltInTool, ToolDeclaration> declared = new();
    // The macro Compare macros compares the selected one with.
    public string? Other { get; private set; }
    public event Action<BuiltInTool>? Changed;

    // `releases` is the session's one release sequence; `declare` replaces a tool's declaration (a test's).
    public BuiltInTools(ReleaseRecord releases, Func<BuiltInTool, ToolDeclaration>? declare = null)
    {
        this.releases = releases;
        foreach ((BuiltInTool kind, _, string panel, _) in Table)
        {
            slots[kind] = new ToolSlot(panel); declared[kind] = declare?.Invoke(kind) ?? Declared(kind);
        }
    }

    public ToolSlot Slot(BuiltInTool kind) => slots[kind];
    public ToolDeclaration Tool(BuiltInTool kind) => declared[kind];

    private static string N(int value) => value.ToString(CultureInfo.InvariantCulture);

    // The operation the Library selects, for the tools that read one: a macro as it is, or a Template bound to the
    // strip's roles (or why it does not bind). Any other record is no operation, and so is no selection: the tools
    // read the macro the solver selected and never one of their own choosing (the outside review's A-4; until then
    // the Library's first macro stood in while nothing was selected). The selection is read and never changed.
    public static (LibraryRecord? Macro, string? Name, string? Why) Operation(LibraryModel library, SolvingState state)
    {
        if (library.Current is not { } selected) return (null, null, NeedsMacro);
        if (!selected.IsMacro && !selected.IsTemplate) return (null, null, NeedsMacro);
        (LibraryRecord? macro, string? why) = library.Macro(selected.Name, state);
        return (macro, macro?.Name ?? selected.Name, why);
    }

    // The macros Compare macros can take beside the selected one: the Library's other macros, in its order.
    public static IReadOnlyList<string> Others(LibraryModel library, SolvingState state)
    {
        string? selected = Operation(library, state).Macro?.Name;
        return library.Records.Where(record => record.IsMacro && record.Name != selected).Select(record => record.Name).ToArray();
    }

    // Names the macro Compare macros compares with; null where the Library has no such macro.
    public string? Compare(string? name, LibraryModel library)
    {
        LibraryRecord? macro = library.Records.FirstOrDefault(record => record.IsMacro && string.Equals(record.Name, name?.Trim(), StringComparison.OrdinalIgnoreCase));
        if (macro == null) return NeedsOther;
        Other = macro.Name; Safe.Raise(Changed, BuiltInTool.CompareMacros);
        return null;
    }

    private LibraryRecord? Second(LibraryModel library, LibraryRecord first) =>
        library.Records.FirstOrDefault(record => record.IsMacro && record.Name == Other && record.Name != first.Name);

    // A tool's input now: its digest and parameters, or why it has none.
    private (string? Digest, string Parameters, string? Why) Input(BuiltInTool kind, SolvingState state, LibraryModel library)
    {
        string head = kind.ToString().ToLowerInvariant() + "/" + state.Id + "/";
        if (kind == BuiltInTool.Residuals) return (head + N(state.Revision), "orbits=all", null);
        if (kind == BuiltInTool.Structure) return (head + N(state.Orbit), "orbit=" + OrbitAtlas.Name(state.Orbit), null);
        (LibraryRecord? macro, _, string? why) = Operation(library, state);
        if (macro == null) return (null, "", why ?? NeedsMacro);
        string word = macro.Name + "=" + string.Join(";", macro.Word);
        if (kind != BuiltInTool.CompareMacros) return (head + word, "macro=" + macro.Name, null);
        if (Second(library, macro) is not { } other) return (null, "", NeedsOther);
        return (head + word + "|" + other.Name + "=" + string.Join(";", other.Word), "macros=" + macro.Name + "|" + other.Name, null);
    }

    // Runs a tool on what is shown now; returns the refusal, or null. The slot takes the result as the answer to
    // this request.
    public string? Run(BuiltInTool kind, SolvingState state, LibraryModel library)
    {
        ToolSlot slot = slots[kind];
        string? refused = declared[kind].Refusal();
        (string? digest, string parameters, string? why) = Input(kind, state, library);
        refused ??= why;
        IReadOnlyList<string>? lines = null; int examined = 0;
        if (refused == null) (lines, examined, refused) = Result(kind, state, library);
        if (refused != null || lines == null || digest == null) { slot.Refuse(refused ?? "the tool gave no result"); Safe.Raise(Changed, kind); return slot.Reason; }
        long release = releases.Next();
        slot.Request(release, digest, parameters);
        slot.Finish(new ToolResult(release, digest, parameters, JobEnd.Completed,
            new Coverage(parameters, state.Revision, "sample", "orbit-id order", "sample results", examined, examined), null, lines));
        Safe.Raise(Changed, kind);
        return null;
    }

    // The state or the Library changed: a shown result or a refusal whose input is no longer the one on screen goes
    // stale, and a result shows again back at its input.
    public void Follow(SolvingState state, LibraryModel library)
    {
        foreach ((BuiltInTool kind, _, _, _) in Table)
        {
            ToolSlot slot = slots[kind];
            string now = Input(kind, state, library).Digest ?? "none";
            if (now == slot.Shown || (slot.Shown == null && slot.State != SlotState.Refused)) continue;
            SlotState before = slot.State;
            slot.Invalidate(now);
            if (slot.State != before) Safe.Raise(Changed, kind);
        }
    }

    // A tool's sample result: its lines, how many things it examined, or why it has none.
    private (IReadOnlyList<string>? Lines, int Examined, string? Why) Result(BuiltInTool kind, SolvingState state, LibraryModel library)
    {
        var lines = new List<string>();
        (LibraryRecord? macro, _, _) = Operation(library, state);
        switch (kind)
        {
            case BuiltInTool.Residuals:
            {
                var orbits = state.Atlas.Orbits.Select(orbit => (Orbit: orbit, Residual: state.Residuals[orbit.Id])).ToArray();
                int unknown = orbits.Count(o => !o.Residual.Known);
                lines.Add("Orbits: " + N(orbits.Count(o => o.Residual.ExactlySolved)) + " of " + N(orbits.Length) + " exactly solved" + (unknown > 0 ? ", " + N(unknown) + " unknown" : ""));
                lines.AddRange(orbits.Select(o => LogView.OrbitWords(o.Orbit, o.Residual)).Where(words => words != null)!);
                lines.Add(SampleLine);
                return (lines, orbits.Length, null);
            }
            case BuiltInTool.Structure:
            {
                OrbitFacts facts = state.Facts;
                lines.Add(OrbitAtlas.Name(facts.Id) + ": " + LogCompare.Count(facts.Pieces, "piece"));
                lines.Add("Orientation group: " + facts.Orientation);
                lines.Add("Stage " + N(facts.Stage) + " of " + N(state.Atlas.Orbits.Count));
                lines.Add("Touches: " + (facts.Touches.Count == 0 ? "no other orbit" : string.Join(", ", facts.Touches.OrderBy(id => id).Select(OrbitAtlas.Name))));
                lines.Add(SampleLine);
                return (lines, 1, null);
            }
            case BuiltInTool.ProtectionCheck:
            {
                PreviewCheck check = SampleCheck.Check(macro!.Word);
                if (check.Status == PreviewStatus.Refused) return (null, 0, check.Reason ?? SampleCheck.NotTwists);
                lines.Add(macro.Name + ": " + check.Protection);
                lines.Add("Protected: " + OrbitAtlas.Name(SampleCheck.RailOrbits[SampleCheck.Locked]) + " (" + SampleCheck.Orbits[SampleCheck.Locked] + ", locked)");
                return (lines, 1, null);
            }
            case BuiltInTool.MacroFacts:
            {
                if (Facts(macro!) is not { } facts) return (null, 0, SampleCheck.NotTwists);
                lines.Add(macro!.Name + ": " + LogCompare.Count(macro.Word.Count, "twist") + ", " + N(facts.Reduced) + " after reduction");
                lines.AddRange(facts.Orbits.Select(o => OrbitAtlas.Name(o.Orbit) + ": " + (o.Moved == 0 ? "no piece moved" : N(o.Moved) + " of " + N(o.Total) + " pieces moved")));
                lines.Add(OtherOrbits); lines.Add(SampleCheck.Mark.Trim());
                return (lines, facts.Orbits.Count, null);
            }
            default:
            {
                LibraryRecord other = Second(library, macro!)!;
                if (Facts(macro!) is not { } a || Facts(other) is not { } b) return (null, 0, SampleCheck.NotTwists);
                lines.Add(macro!.Name + " and " + other.Name);
                lines.Add("Twists: " + N(macro.Word.Count) + " and " + N(other.Word.Count));
                for (int i = 0; i < a.Orbits.Count; i++)
                {
                    int left = a.Orbits[i].Moved, right = b.Orbits[i].Moved;
                    lines.Add(OrbitAtlas.Name(a.Orbits[i].Orbit) + ": " + (left == 0 && right == 0 ? "no piece moved by either" : N(left) + " and " + N(right) + " pieces moved"));
                }
                int differ = Enumerable.Range(0, a.Orbits.Count).Count(i => (a.Orbits[i].Moved == 0) != (b.Orbits[i].Moved == 0));
                lines.Add("Effect signatures: " + (differ == 0 ? LogCompare.Equal : LogCompare.Differ + " in " + LogCompare.Count(differ, "orbit")));
                lines.Add(OtherOrbits); lines.Add(SampleCheck.Mark.Trim());
                return (lines, a.Orbits.Count, null);
            }
        }
    }

    // A macro's sample facts: its reduced length and its effect on each measured orbit, in orbit-id order; null when
    // a move is not a typed twist.
    private static (int Reduced, IReadOnlyList<(int Orbit, int Moved, int Total)> Orbits)? Facts(LibraryRecord macro)
    {
        if (SampleCheck.Reduce(macro.Word) is not { } reduced || SampleCheck.Effects(macro.Word) is not { } effects) return null;
        return (reduced.Count, effects.Select((effect, i) => (Orbit: SampleCheck.RailOrbits[i], effect.Moved, effect.Total)).OrderBy(o => o.Orbit).ToArray());
    }

    // The slot's word and its mark: a result's own count, a refusal's reason.
    public (string Text, string Mark) Word(BuiltInTool kind)
    {
        ToolSlot slot = slots[kind]; string mark = SlotWords.Mark(slot.State);
        return slot.State switch
        {
            SlotState.Empty => ("not run", mark),
            SlotState.Pending => ("pending", mark),
            SlotState.Ready => (LogCompare.Count(slot.Result?.Lines?.Count ?? 0, "line"), mark),
            SlotState.Stale => ("stale", mark),
            SlotState.Refused => (slot.Reason ?? "refused", mark),
            _ => ("error: " + (slot.Reason ?? ""), mark),
        };
    }

    // What a tool's panel shows now. The signatures are of the macros the tool speaks of, in the rail's order.
    public ToolShown Shown(BuiltInTool kind, SolvingState state, LibraryModel library)
    {
        ToolSlot slot = slots[kind];
        bool shows = slot.State is SlotState.Ready or SlotState.Stale && slot.Result != null;
        var signatures = new List<(string, EffectSignature)>();
        (LibraryRecord? macro, _, _) = Operation(library, state);
        if (kind is BuiltInTool.ProtectionCheck or BuiltInTool.MacroFacts or BuiltInTool.CompareMacros && macro != null)
        {
            signatures.Add((macro!.Name, LibraryModel.Signature(macro.Word, state.Atlas.StageOrder)));
            if (kind == BuiltInTool.CompareMacros && Second(library, macro) is { } other) signatures.Add((other.Name, LibraryModel.Signature(other.Word, state.Atlas.StageOrder)));
        }
        IReadOnlyList<string> others = kind == BuiltInTool.CompareMacros ? Others(library, state) : Array.Empty<string>();
        return new ToolShown(kind, Name(kind), slot, Word(kind), shows ? slot.Result!.Lines ?? Array.Empty<string>() : Array.Empty<string>(), slot.State == SlotState.Stale,
            signatures, others, kind == BuiltInTool.CompareMacros && others.Contains(Other ?? "") ? Other : null, declared[kind]);
    }
}
