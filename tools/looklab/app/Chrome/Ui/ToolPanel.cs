using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 B14 (ADR-D01.76; ADR-D01.61): a built-in tool's panel. It holds the tool's slot with its state and word,
// Run, the result's lines where the slot shows a result (dimmed while it is stale), the effect signature of each
// macro the tool speaks of, drawn as the Library draws it (ADR-D01.70), and the tool's declaration. Compare macros
// also holds a button for each macro it can compare with. Run and those buttons ask the host; nothing here runs a
// tool, picks a macro by itself or changes a state.
public sealed partial class ToolPanel : VBoxContainer
{
    public const string PanelName = "ToolPanel", RunName = "ToolRun", OthersName = "ToolOthers", LineName = "ToolLine";
    public const string SignaturesName = "ToolSignatures", DeclarationName = "ToolDeclaration";
    public static string OtherName(string macro) => "ToolOther_" + macro.Replace(' ', '_');
    public event Action? Run;
    // The macro a button asks Compare macros to compare with.
    public event Action<string>? OtherChosen;
    public ToolShown Shown { get; private set; }
    private readonly Func<TokenSet> tokens;

    public ToolPanel(ToolShown shown, Func<TokenSet> tokens)
    {
        this.tokens = tokens; Shown = shown; Name = PanelName;
        Show(shown);
    }

    public void Show(ToolShown shown)
    {
        Shown = shown;
        foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
        var head = new HBoxContainer();
        head.AddChild(new ToolSlotBox(shown.Slot, shown.Name, null, tokens, () => Shown.Word));
        Button run = ChromeWidgets.Tool("Run", BuiltInTools.RunTip(shown.Name)); run.Name = RunName;
        run.Pressed += () => Safe.Raise(Run);
        head.AddChild(run); AddChild(head);
        if (shown.Others.Count > 0)
        {
            var others = new HFlowContainer { Name = OthersName };
            others.AddChild(ChromeWidgets.Text("with", "MicroLabel"));
            foreach (string macro in shown.Others)
            {
                Button pick = ChromeWidgets.Tool(macro, "Compare the macro selected in the Library with " + macro, true); pick.Name = OtherName(macro);
                pick.SetPressedNoSignal(macro == shown.Other);
                string asked = macro;
                pick.Pressed += () => { pick.SetPressedNoSignal(asked == Shown.Other); Safe.Raise(OtherChosen, asked); };
                others.AddChild(pick);
            }
            AddChild(others);
        }
        foreach (string words in shown.Lines)
        {
            Label line = ChromeWidgets.Text(words, shown.Stale ? "DimLabel" : ""); line.Name = LineName; line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            AddChild(line);
        }
        if (shown.Signatures.Count > 0)
        {
            var signatures = new VBoxContainer { Name = SignaturesName };
            foreach ((string macro, EffectSignature signature) in shown.Signatures)
            {
                var row = new HBoxContainer();
                row.AddChild(ChromeWidgets.Text(macro, "MicroLabel", true));
                row.AddChild(SessionWidgets.Signature(tokens(), signature, macro));
                signatures.AddChild(row);
            }
            AddChild(signatures);
        }
        Label declaration = ChromeWidgets.Text(shown.Tool.Line(), "MicroLabel"); declaration.Name = DeclarationName;
        declaration.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        AddChild(declaration);
    }
}
