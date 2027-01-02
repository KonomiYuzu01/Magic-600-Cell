using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The acceptance run of 8 December 2026 (A14): one Enter in a macro name field saved the macro and also opened the
// Command bar, since the save took the field away before the key was spent. A name field spends Enter and the keypad's
// Enter itself, and saves once the key is done (SubmitLater); a held key's repeats save nothing more.
internal static class NameFieldKeys
{
    public static bool Spends(InputEvent e) => e is InputEventKey { Pressed: true, Keycode: Key.Enter or Key.KpEnter };

    public static void SubmitLater(LineEdit field, InputEvent e, Action<string> submit)
    {
        if (!Spends(e)) return;
        field.AcceptEvent();
        if (e.IsEcho()) return;
        string typed = field.Text;
        Callable.From(() => submit(typed)).CallDeferred();
    }
}

internal static class SessionWidgets
{
    public static readonly IReadOnlyDictionary<PreviewStatus, (string Text, string Colour)> Status = new Dictionary<PreviewStatus, (string, string)>
    {
        [PreviewStatus.Ready] = ("ready", "state.preview"), [PreviewStatus.Impossible] = ("impossible", "state.invalid"),
        [PreviewStatus.Stale] = ("stale", "state.stale"), [PreviewStatus.Refused] = ("refused", "severity.error"),
    };

    public static Button Tool(string icon, string tooltip, TokenSet tokens, Action pressed, string? text = null)
    {
        Button button = ChromeWidgets.Tool("", tooltip);
        ChromeIcons.Apply(button, icon, tokens.Px("icon.small"));
        if (text != null) ChromeIcons.Instead(button, text);
        button.Pressed += pressed;
        return button;
    }

    public static Button FaceTool(string command, string tooltip, TokenSet tokens, Action pressed, string? place = null, string? text = null, string variation = "ToolButton", bool toggle = false, bool textSize = false)
    {
        Button button = ChromeWidgets.Tool("", tooltip, toggle, variation);
        ChromeIcons.Apply(button, command, tokens, tokens.Px("icon.small"), place, textSize);
        if (text != null) ChromeIcons.Instead(button, text);
        button.Pressed += pressed;
        return button;
    }

    // Q3.1: an icon button that is no command row, with its short name. Its icon is its key, and a press is a use.
    public static Button Named(string icon, string word, string tooltip, TokenSet tokens, Action pressed)
    {
        Button button = Tool(icon, tooltip, tokens, () => { tokens.ButtonNames.Use(icon); pressed(); });
        ChromeIcons.Named(button, icon, tokens, tokens.Px("icon.small"), icon, word);
        return button;
    }

    public static Button FaceToolAt(string command, string place, string tooltip, TokenSet tokens, Action pressed) =>
        FaceTool(command, tooltip, tokens, pressed, place);

    public static Button RowTool(string command, string tooltip, TokenSet tokens, Action<string, string?> send, string? argument = null, string? place = null, string? text = null, string variation = "ToolButton", bool toggle = false, bool textSize = false) =>
        FaceTool(command, tooltip, tokens, () => send(command, argument), place, text, variation, toggle, textSize);

    // ADR-D03 A1: a control whose row the host cannot carry out now is off, with the host's reason (RowGate).
    public static Button Gate(Button button, Func<string, string?, string?>? unavailable, string command, string? argument = null)
    {
        if (RowGate.Tip(unavailable, command, argument) is { } tip) { button.Disabled = true; button.TooltipText = tip; }
        return button;
    }

    // The room a chip's label keeps above and below its text, in pixels.
    public const float ChipInset = 2;

    public static PanelContainer Chip(string text, Color colour, string tooltip = "")
    {
        var chip = new PanelContainer { ThemeTypeVariation = "Chip", TooltipText = tooltip };
        Label label = ChromeWidgets.Text(text, "MicroLabel"); label.AddThemeColorOverride("font_color", colour); chip.AddChild(label);
        // ADR-D03 (C6's fit check, GS row 8): the label keeps its own room above and below, so its text never touches the
        // chip's edge, also where a caller replaces the chip's panel style with one that has no content margin.
        label.AddThemeStyleboxOverride("normal", new StyleBoxEmpty { ContentMarginTop = ChipInset, ContentMarginBottom = ChipInset });
        return chip;
    }

    // A chip that outlives a rebuild, in a colour role of the frame's tokens (ADR-D03 outside review, U-11). The top
    // bar's chips are made once and moved from one build to the next, so a chip made with a colour kept the theme it was
    // made under: dark blue on near-black after a change to a dark theme. This one reads its role again when the frame
    // is rebuilt or recoloured.
    public static PanelContainer Chip(ChromeFrame frame, string text, string role, string tooltip = "")
    {
        PanelContainer chip = Chip(text, frame.Tokens.C(role), tooltip);
        var label = chip.GetChild<Label>(0);
        void Paint()
        {
            if (!GodotObject.IsInstanceValid(label)) { frame.Rebuilt -= Paint; frame.Recoloured -= Paint; return; }
            label.AddThemeColorOverride("font_color", frame.Tokens.C(role));
        }
        frame.Rebuilt += Paint; frame.Recoloured += Paint;
        return chip;
    }

    public static void Clear(Node node) { foreach (Node child in node.GetChildren()) { node.RemoveChild(child); child.QueueFree(); } }
    // What the last refresh made and put nowhere: a control without a parent goes with no other one.
    public static void Loose(params Control?[] made)
    { foreach (Control? one in made) if (one != null && GodotObject.IsInstanceValid(one) && one.GetParent() == null && !one.IsQueuedForDeletion()) one.QueueFree(); }

    // The settling lamp (ADR-D01.66, token commit.status.settling): lit while the settle interval of ADR-D01.9 runs, an
    // unlit ring otherwise. The draft line and the commit bar draw the same lamp.
    public static Control SettlingLamp(Func<TokenSet> tokens, Func<bool> lit, string tooltip)
    {
        var lamp = new Control { Name = "SettlingLamp", CustomMinimumSize = new Vector2(tokens().Px("icon.small"), 0), TooltipText = tooltip };
        lamp.Draw += () =>
        {
            Vector2 c = lamp.Size / 2; float r = Math.Min(lamp.Size.X, lamp.Size.Y) * .22f;
            if (lit()) lamp.DrawCircle(c, r, tokens().C("commit.status.settling")); else lamp.DrawArc(c, r, 0, Mathf.Tau, 16, tokens().C("panel.border"), 1, true);
        };
        return lamp;
    }

    // ADR-D01.70: one effect signature, drawn with the Library rows' marks and its facts in the tooltip; `owner`
    // names whose signature it is (the preview, or a History entry's id).
    public static SignatureMarks Signature(TokenSet tokens, EffectSignature signature, string owner)
    {
        var marks = new SignatureMarks(signature, tokens) { TooltipText = LibraryModel.SignatureText(signature) };
        marks.SetMeta("slot", "signature.slot"); marks.SetMeta("signature", owner);
        return marks;
    }
}

// The commit bar (ADR-D01.11): one slim bar that summarises the pending preview and carries commit, discard
// and promote. Commit is disabled with its reason shown when the preview is impossible, stale or refused.
public sealed partial class CommitBar : PanelContainer
{
    public PreviewModel Model { get; }
    public Button Commit { get; private set; } = null!;
    public Label State { get; private set; } = null!;
    public Label Reason { get; private set; } = null!;
    public HSlider? Scrub { get; private set; }
    // The host's own buttons, at the right end of the bar.
    public HBoxContainer Tools { get; } = new();
    public string CommitKeys { get; set; } = "";
    public Func<double>? Clock { get; set; }
    // ADR-D03 A1: the host's answer for a row the bar raises, read before the press; Commit keeps its own state, the
    // preview's (ADR-D01.9).
    public Func<string, string?, string?>? Unavailable { get; set; }
    // ADR-D03 A5 (D03-S-08; R4's ADR-D01.65): the check-mode chip, where the host shows it (the frame-mode bar; in sample
    // mode the draft line above the bar carries its own). Check gives the mode in force and each mode's result; without
    // it the chip reads unchecked (CheckChipWords.None).
    public bool ShowCheck { get; set; }
    public Func<(CheckMode Mode, CheckResult Net, CheckResult Strict)>? Check { get; set; }
    public Button? CheckChip { get; private set; }
    // K2 gap package 15: what a check said of the draft, or null where there is none. A preview has a verdict of its own instead.
    public Func<(string Text, string Tip, string Colour)?>? DraftMark { get; set; }
    public event Action<string, string?>? Command;
    // Inline parameters (ADR-D01.11): the numbers of the staged statement, edited in place. The host rebuilds the
    // preview when one changes; the bar never does.
    public event Action<int, int>? Parameter;
    public IReadOnlyList<StatementParameter> Parameters { get; private set; } = Array.Empty<StatementParameter>();
    public HBoxContainer ParameterRow { get; private set; } = new();
    // ADR-D03 B15 (ADR-D01.11; D03-P-21): Promote raises the save row, and the host asks for the macro's name in the
    // bar (AskName) when the row names none. Enter raises the row with the name, Escape lets go, and the field goes
    // with its preview or when the host lets it go after a save. The typed text is kept while the bar repaints.
    public const string PromoteField = "PromoteName";
    public bool Naming => naming != null;
    private Preview? naming;
    private string named = "";
    private readonly Func<TokenSet> tokens;
    private readonly HBoxContainer row = new();
    private Preview? painted;
    private Label? position;
    // What the bar shows of the settle interval (ADR-D01.9): null until FollowSettle has read it for the painted bar.
    private bool? shownSettling;
    // Why the commit is off, as the bar says it.
    private string? shownWhy;
    // Whether the commit is on has changed.
    public event Action? Allowed;
    private Control? lamp;
    public bool Settling => shownSettling == true;
    // The acceptance run of 8 December 2026 (A8): a click on Commit said what it committed only in the frame's notice,
    // which was gone by the next look. The bar keeps the host's commit line where the preview was, until the next one.
    public const string CommittedName = "LastCommit", SinceName = "Since";
    public string? LastCommit { get; private set; }
    public void Committed(string? line) { LastCommit = string.IsNullOrWhiteSpace(line) ? null : line; Refresh(); }

    // K2 (the owner, 31 December 2026, Q5.1): the check list that opens over the bar before a commit.
    public CheckListUi Look { get; }
    public override void _Notification(int what) { if (what == NotificationTransformChanged || what == NotificationResized) Look?.Place(); }

    public CommitBar(PreviewModel model, Func<TokenSet> tokens)
    {
        Model = model; this.tokens = tokens; Name = "CommitBar"; ThemeTypeVariation = "BarBottom";
        AddChild(row); AddChild(Look = new CheckListUi(model, tokens, this)); SetNotifyTransform(true); model.Changed += Follow; model.Refusing += () => ShowRefusal(refusal, model); Refresh();
    }

    // K2 P4-05: what the preview is called now, and why the last press about it did nothing, where that press was made.
    private (string Text, string Colour) Mark => PreviewWords.Of(Model);
    private (string Text, string Colour) shownMark;
    private Label refusal = null!;
    internal static void ShowRefusal(Label label, PreviewModel model)
    {
        if (!IsInstanceValid(label)) return;
        label.Text = label.TooltipText = model.Refused ?? ""; label.Visible = model.Refused != null;
    }
    internal static Label RefusalLabel(TokenSet t, PreviewModel model)
    {
        Label label = ChromeWidgets.Text("", "DimLabel", true); label.Name = "PreviewRefusal"; label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        label.MouseFilter = MouseFilterEnum.Pass; label.AddThemeColorOverride("font_color", t.C("severity.warning")); ShowRefusal(label, model);
        return label;
    }
    // A preview that is older, committed or being worked out is called so; any other has the word of its status, in the stale colour once something
    // changed since.
    private (string Text, string Colour) Said(Preview p) => Said(Model, p);
    internal static (string Text, string Colour) Said(PreviewModel model, Preview p) => model.Working != null || model.Done ? PreviewWords.Of(model)
        : p.Since.Length > 0 ? (SessionWidgets.Status[p.Status].Text, "state.stale") : SessionWidgets.Status[p.Status];

    private void Follow()
    {
        if (painted is { WholeOnly: true } && ReferenceEquals(painted, Model.Pending) && shownMark == Mark)
        {
            FollowPosition();
            return;
        }
        Refresh();
    }

    private void FollowPosition()
    {
        if (Model.Pending is not { } p || position is null) return;
        position.Text = $"{p.Source} · {Model.Scrub}/{p.Moves.Count} turns · #{p.Id}";
        Scrub?.SetValueNoSignal(Model.Scrub);
        if (part == null || !IsInstanceValid(part)) return;
        bool inside = Model.Scrub > 0 && Model.Scrub < p.Moves.Count && p.Status == PreviewStatus.Ready && Model.Working == null && !Model.Done;
        part.Visible = inside; part.Text = $"First {Model.Scrub:N0} only";
    }

    // K2 P4-05: a word that is not a repair can be cut at the letter that is shown. The host checks the first letters as a word
    // of their own and shows them as a new preview, which is then committed like any other.
    private Button? part;

    // ADR-D01.9, ADR-D01.66 and rev4's ADR-D01.11: while the settle interval after a new preview runs, the commit is
    // ignored, and the bar says so: the status reads settling, the lamp is lit and Commit is off with its reason. All
    // three go back when the interval ends.
    public void FollowSettle()
    {
        if (Clock == null || Model.Pending is not { WholeOnly: true } p || !IsInstanceValid(Commit)) return;
        string? refusal = Model.CommitRefusal(Clock());
        // A key is on its way for some frames only: the bar stays as it is, and a click in that time is answered in words.
        if (refusal == HostPreview.KeysFirst && shownSettling != null) return;
        Commit.Disabled = refusal != null && refusal != HostPreview.KeysFirst;
        Commit.TooltipText = PreviewWords.CommitTip(refusal, p.Source == RepairPreview.Repairs ? "repair" : "word", CommitKeys) + (p.Since.Length > 0 ? '\n' + p.Since : "");
        bool settling = PreviewWords.Settles(refusal);
        if (shownSettling == settling && shownWhy == refusal) return;
        (shownSettling, shownWhy) = (settling, refusal);
        // What held the last press back is over.
        if (!settling) Model.Refuse(null);
        Safe.Raise(Allowed);
        TokenSet t = tokens();
        (string text, string colour) = settling ? ("settling", "text.dim") : Said(p);
        if (IsInstanceValid(State))
        {
            State.Text = text; State.AddThemeColorOverride("font_color", t.C(colour));
            if (State.GetParent() is Control chip)
                chip.TooltipText = settling ? "Settling: the preview has just changed, and the commit key is ignored until the lamp goes out" : refusal ?? "The preview can be committed.";
        }
        if (Commit.Disabled) Commit.RemoveThemeColorOverride("font_color"); else Commit.AddThemeColorOverride("font_color", t.C("accent.strong"));
        lamp?.QueueRedraw();
    }

    // A press raises its row when the host can carry it out (RowGate); otherwise the bar shows the row's state again.
    private void Send(string command, string? argument = null)
    {
        if (RowGate.Why(Unavailable, command, argument) != null) { Refresh(); return; }
        Safe.Raise(Command, command, argument);
    }

    private Button Gate(Button button, string command, string? argument = null) => SessionWidgets.Gate(button, Unavailable, command, argument);

    // K2 P4-05: while a word is worked out the cancel row ends that work alone; the older preview is dropped by the next one.
    private Button StopWork(TokenSet t) => Gate(SessionWidgets.RowTool("operation.preview.cancel", "Stop working the word out (Esc); nothing else is dropped", t, Send, null, "stop", textSize: true), "operation.preview.cancel");

    // The host's answer to the save row with no name: the name field opens for the pending preview.
    public void AskName()
    {
        if (Model.Pending is { WholeOnly: false } p) { naming = p; named = ""; }
        Refresh();
    }

    // Enter in the name field raises the row with the name. A name the host refuses keeps the field, so that another
    // can follow: the host says why where it says every refusal.
    public void SubmitName(string text)
    {
        if (naming != null && text.Trim() is { Length: > 0 } name) Safe.Raise(Command, LibraryModel.SaveRow, name);
    }

    public void LetNameGo()
    {
        if (naming == null) return;
        naming = null; named = ""; Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        ChromeWidgets.Detach(Tools); SessionWidgets.Loose(ParameterRow, State, Reason); SessionWidgets.Clear(row); Scrub = null; Parameters = Array.Empty<StatementParameter>(); ParameterRow = new HBoxContainer { Name = "InlineParameters" };
        TokenSet t = tokens();
        CustomMinimumSize = new Vector2(0, t.Px("bar.height"));
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
        Preview? p = painted = Model.Pending;
        if (!ReferenceEquals(naming, p)) { naming = null; named = ""; }
        position = null; lamp = null; shownSettling = null; shownWhy = null; shownMark = Mark; refusal = RefusalLabel(t, Model); part = null;
        State = ChromeWidgets.Text("", "MicroLabel"); Reason = ChromeWidgets.Text("", "DimLabel", true);
        // A new preview takes the commit line's place for good.
        if (p != null) LastCommit = null;
        if (p == null)
        {
            row.AddChild(SessionWidgets.Chip(Model.Working == null ? "no preview" : shownMark.Text, t.C(shownMark.Colour)));
            if (Model.Working != null) row.AddChild(StopWork(t));
            else if (DraftMark?.Invoke() is { } mark)
            {
                Button draft = ChromeWidgets.Tool(mark.Text, mark.Tip); draft.Name = "DraftMark";
                // The mark keeps its words where a check cannot be asked for: the reason follows them.
                if (RowGate.Tip(Unavailable, SolveDraft.CheckRow, null) is { } off) { draft.Disabled = true; draft.TooltipText += '\n' + off; }
                foreach (string part in new[] { "font_color", "font_disabled_color" }) draft.AddThemeColorOverride(part, t.C(mark.Colour));
                draft.Pressed += () => Send(SolveDraft.CheckRow);
                row.AddChild(draft);
            }
            row.AddChild(refusal);
            if (LastCommit != null)
            {
                Label done = ChromeWidgets.Text(LastCommit, "DimLabel", true); done.Name = CommittedName;
                row.AddChild(done);
            }
            row.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
            Commit = ChromeWidgets.Tool(ChromeIcons.FaceOf("operation.execute", t).Text ?? "Commit", Model.Working is { } word ? "Commit is off: " + HostPreview.AtWork(word.Letters) : "There is no preview"); Commit.Disabled = true;
        }
        else
        {
            if (Clock != null)
            {
                lamp = SessionWidgets.SettlingLamp(tokens, () => Settling, "Settling lamp: lit while the settle interval runs after the preview changed");
                row.AddChild(lamp);
            }
            (string text, string colour) = Said(p);
            PanelContainer chip = SessionWidgets.Chip(text, t.C(colour), p.Reason ?? "The preview can be committed."); row.AddChild(chip);
            State = (Label)chip.GetChild(0);
            if (Model.Working is { } word) { row.AddChild(SessionWidgets.Chip(HostPreview.WorkingOut(word.Letters), t.C("text.dim"), HostPreview.AtWork(word.Letters))); row.AddChild(StopWork(t)); }
            Label statement = ChromeWidgets.Text(p.Statement, "CodeLabel", true); statement.TooltipText = p.Statement;
            statement.SizeFlagsHorizontal = SizeFlags.ExpandFill; statement.SizeFlagsStretchRatio = 2; row.AddChild(statement);
            Parameters = InlineParameters.Find(p.Statement); row.AddChild(ParameterRow);
            for (int i = 0; i < Math.Min(Parameters.Count, InlineParameters.Shown); i++)
            {
                int index = i; StatementParameter q = Parameters[i];
                var box = new SpinBox { Name = "Parameter" + i, MinValue = q.Min, MaxValue = q.Max, Step = 1, Value = q.Value, Prefix = q.Name, SizeFlagsVertical = SizeFlags.ShrinkCenter,
                    TooltipText = $"{q.Name}: {q.Min} to {q.Max}. A change rebuilds the preview." };
                box.ValueChanged += v => { if ((int)v != q.Value) Safe.Raise(Parameter, index, (int)v); };
                PlainField.Keep(box.GetLineEdit()); ParameterRow.AddChild(box);
            }
            if (Parameters.Count > InlineParameters.Shown) ParameterRow.AddChild(ChromeWidgets.Text($"+{Parameters.Count - InlineParameters.Shown}", "DimLabel"));
            position = ChromeWidgets.Text("", "DimLabel"); row.AddChild(position);
            if (p.Since.Length > 0)
            {
                // It has the statement's room: the statement is whole in its tooltip, and so is this where the bar is narrow.
                Label since = ChromeWidgets.Text(p.Since, "DimLabel", true); since.Name = SinceName; since.SizeFlagsHorizontal = SizeFlags.ExpandFill; since.SizeFlagsStretchRatio = 12;
                since.AddThemeColorOverride("font_color", t.C("state.stale")); row.AddChild(since);
            }
            if (p.WholeOnly && p.Source == RepairPreview.Repairs) row.AddChild(ChromeWidgets.Text(RepairListModel.WholeOnly, "DimLabel"));
            else if (p.WholeOnly && p.Source != RepairPreview.Staged)
            {
                part = ChromeWidgets.Tool("", "Preview only the turns up to here; they are checked and shown as a word of their own before you commit them");
                part.Pressed += () => Send(PreviewWords.BuildRow, PreviewWords.First(Model.Scrub));
                row.AddChild(part);
            }
            FollowPosition();
            if (p.Moves.Count > 0)
            {
                Scrub = new HSlider { MinValue = 0, MaxValue = p.Moves.Count, Step = 1, Value = Model.Scrub, CustomMinimumSize = new Vector2(t.Px("dock.width") * .5f, 0),
                    SizeFlagsVertical = SizeFlags.ShrinkCenter,
                    TooltipText = p.WholeOnly ? "Scrub from before to after" : "Scrub from before to after; Commit takes the moves up to here", FocusMode = FocusModeEnum.None };
                Scrub.ValueChanged += v =>
                {
                    if (p.WholeOnly) Safe.Raise(Command, "view.preview.scrub", ((int)v).ToString(CultureInfo.InvariantCulture));
                    else Model.SetScrub((int)v);
                };
                row.AddChild(Scrub);
            }
            if (p.Reason != null)
            {
                Reason.Text = p.Reason; Reason.TooltipText = p.Reason; Reason.SizeFlagsHorizontal = SizeFlags.ExpandFill;
                Reason.AddThemeColorOverride("font_color", t.C(colour)); row.AddChild(Reason);
            }
            row.AddChild(refusal);
            row.AddChild(Gate(SessionWidgets.FaceTool("view.preview.open", "Open the preview view with the move strip", t, () => Send("view.preview.open")), "view.preview.open"));
            if (!p.WholeOnly && naming != null)
            {
                var field = new LineEdit { Name = PromoteField, Text = named, CaretColumn = named.Length, PlaceholderText = "Macro name", MaxLength = LibraryModel.NameLength,
                    CustomMinimumSize = new Vector2(t.Px("control.height") * 5, 0), SizeFlagsVertical = SizeFlags.ShrinkCenter,
                    TooltipText = "Save this preview as a macro: Enter saves it, Escape lets go" };
                field.TextChanged += text => named = text;
                field.TextSubmitted += SubmitName;
                field.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { field.AcceptEvent(); Callable.From(LetNameGo).CallDeferred(); } };
                // The acceptance run of 8 December 2026 (A14): Enter here is spent by the save alone (NameFieldKeys).
                field.GuiInput += e => NameFieldKeys.SubmitLater(field, e, SubmitName);
                row.AddChild(field); field.CallDeferred(Control.MethodName.GrabFocus);
            }
            else if (!p.WholeOnly)
                row.AddChild(Gate(SessionWidgets.FaceTool(LibraryModel.SaveRow, "Promote: name this preview and save it as a macro", t, () => Send(LibraryModel.SaveRow)), LibraryModel.SaveRow));
            if (Model.Working == null) row.AddChild(Gate(SessionWidgets.FaceTool("operation.preview.cancel", "Discard the preview (Esc)", t, () => Send("operation.preview.cancel"), textSize: true), "operation.preview.cancel"));
            if (Look.Switch(p) is { } list) row.AddChild(list);
            string? prefix = Model.AtPrefix && Model.Scrub > 0 ? $"Commit {Model.Scrub}" : null;
            Commit = SessionWidgets.FaceTool("operation.execute", p.Status == PreviewStatus.Ready ? $"Commit one labelled entry ({CommitKeys})" : "Commit is off: " + p.Reason, t,
                () => Safe.Raise(Command, "operation.execute", null), text: prefix, textSize: true);
            Commit.Disabled = p.Status != PreviewStatus.Ready || (!p.WholeOnly && Model.Scrub == 0);
            FollowSettle();
            if (!Commit.Disabled) Commit.AddThemeColorOverride("font_color", t.C("accent.strong"));
        }
        CheckChip = null;
        if (ShowCheck)
        {
            var check = Check?.Invoke() ?? CheckChipWords.None;
            string other = check.Mode == CheckMode.Net ? "strict" : "net";
            CheckChip = new Button { Name = "CheckChip", ThemeTypeVariation = "ToolButton", Text = CheckChipWords.Text(check), TooltipText = CheckChipWords.Tip(check) };
            // The chip keeps its words when its row is unavailable: the reason follows them, and the chip is off.
            if (RowGate.Tip(Unavailable, "protection.policy.set", other) is { } off) { CheckChip.Disabled = true; CheckChip.TooltipText += "\n" + off; }
            CheckChip.AddThemeColorOverride("font_color", t.C(CheckChipWords.Colour(check)));
            // The chip sets the policy through the command table's row, as the draft line's chip does.
            CheckChip.Pressed += () => Send("protection.policy.set", other);
            row.AddChild(CheckChip);
        }
        Commit.Name = "CommitButton"; row.AddChild(Commit);
        row.AddChild(new VSeparator()); row.AddChild(Tools);
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
        Look.Follow(true);
    }
}

// The preview view (ADR-D01.10): the witness sequence with move-by-move stepping, the effect on every orbit
// and on protection. The previewed state itself is drawn by the core into Stage; the comparison above it sets
// before beside after, and one line names the range the preview touches. Nothing here commits.
public sealed partial class PreviewPanel : VBoxContainer
{
    public PreviewModel Model { get; }
    public Control Stage { get; } = new PanelContainer { ThemeTypeVariation = "ViewFrame", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };
    public VBoxContainer Moves { get; } = new() { Name = "PreviewMoves" };
    public VBoxContainer Effects { get; } = new() { Name = "PreviewEffects" };
    public PreviewCompare Compare { get; }
    public Label Title { get; } = ChromeWidgets.Text("", "HeadingLabel");
    private readonly Func<TokenSet> tokens;
    // It wraps in a narrow pane, as the lines under it are shortened: the pane gets no bar to scroll sideways.
    private readonly HFlowContainer head = new() { Name = "PreviewHead" };
    private readonly HSplitContainer body = new() { SizeFlagsVertical = SizeFlags.ExpandFill };
    private readonly Label stageNote = ChromeWidgets.Text("", "DimLabel");
    private readonly bool drawn;
    private readonly Control? beforeOpening, afterOpening;
    private PreviewSide comparison;
    private string? comparisonNote;
    // Every action the view offers is a command of the registry (ADR-D01.17): the side of the comparison and the
    // move steps. A click on a move line is direct manipulation of the scrub.
    public event Action<string, string?>? Command;
    // ADR-D01.70: the rail order the effect signature is laid out in (the Library's), or null where no rail is shown.
    public Func<IReadOnlyList<int>?>? RailOrder { get; set; }
    // ADR-D03.17 (C15): whether the view offers the held flip. Off until a host turns it on.
    public bool Flips { get; set; }
    public const string FlipName = "PreviewFlip", FlipTip = "Hold to see the other state in the same place; let go to come back";

    public PreviewPanel(PreviewModel model, Func<TokenSet> tokens, bool drawn = false)
    {
        Model = model; this.tokens = tokens; this.drawn = drawn; Name = "PreviewPanel";
        AddChild(head); AddChild(new HSeparator());
        var left = new ScrollContainer { CustomMinimumSize = new Vector2(120, 0), SizeFlagsHorizontal = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        Moves.SizeFlagsHorizontal = SizeFlags.ExpandFill; Moves.AddThemeConstantOverride("separation", 0); left.AddChild(Moves);
        var right = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsStretchRatio = 1.6f };
        stageNote.AutowrapMode = TextServer.AutowrapMode.WordSmart; stageNote.HorizontalAlignment = HorizontalAlignment.Center; stageNote.VerticalAlignment = VerticalAlignment.Center;
        Compare = new PreviewCompare(model, tokens);
        var stageBox = new VBoxContainer(); stageBox.AddChild(stageNote);
        Stage.AddChild(stageBox);
        if (drawn)
        {
            Stage.ThemeTypeVariation = "FrameOpen"; Stage.SizeFlagsStretchRatio = 2;
            var openings = new HBoxContainer { SizeFlagsVertical = SizeFlags.ExpandFill };
            stageBox.AddChild(openings);
            beforeOpening = Opening(openings, "Before");
            afterOpening = Opening(openings, "After");
            AddChild(Stage);
            var facts = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
            Effects.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            facts.AddChild(Effects); right.AddChild(facts);
        }
        else
        {
            stageBox.AddChild(Compare); stageBox.MoveChild(Compare, 0);
            right.AddChild(Stage); right.AddChild(Effects);
        }
        AddChild(body);
        body.AddChild(left); body.AddChild(right);
        model.Changed += Refresh; model.Refusing += () => CommitBar.ShowRefusal(refusal, model); Refresh();
    }

    private Label refusal = null!;

    private static Control Opening(HBoxContainer row, string side)
    {
        var column = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        var label = ChromeWidgets.Text(side, "MicroLabel"); label.HorizontalAlignment = HorizontalAlignment.Center;
        var hole = new Control { Name = "Preview" + side + "Opening", SizeFlagsVertical = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore };
        column.AddChild(label); column.AddChild(hole); row.AddChild(column);
        return hole;
    }

    public IEnumerable<(bool Before, Rect2 Rect)> DrawnOpenings()
    {
        if (Model.Pending is not { Status: PreviewStatus.Ready }) yield break;
        if (beforeOpening is { } before && before.IsVisibleInTree()) yield return (true, before.GetGlobalRect());
        if (afterOpening is { } after && after.IsVisibleInTree()) yield return (false, after.GetGlobalRect());
    }

    public void SetComparison(PreviewSide side, string? note)
    {
        if (!drawn || (comparison == side && comparisonNote == note)) return;
        comparison = side; comparisonNote = note;
        StageStatus();
    }

    // K2 P4-05: whether the drawn panes lie in the window.
    private bool fits = true;
    public bool Fits => fits;
    public void SetRoom(bool room) { if (room == fits) return; fits = room; StageStatus(); }

    private void StageStatus()
    {
        var p = Model.Pending;
        bool ready = p?.Status == PreviewStatus.Ready;
        if (beforeOpening != null) ((Control)beforeOpening.GetParent()).Visible = ready && comparison != PreviewSide.After;
        if (afterOpening != null) ((Control)afterOpening.GetParent()).Visible = ready && comparison != PreviewSide.Before;
        stageNote.Text = p == null ? "no preview staged" : ready && !fits ? PreviewWords.NoRoom : ready
            ? (Model.Scrub == 0 ? "Before twist 1" : $"Twist {Model.Scrub} of {p.Moves.Count}")
                + (comparisonNote == null ? "" : " · " + comparisonNote)
            : p.Reason ?? "";
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); Preview? p = Model.Pending;
        ChromeWidgets.Detach(Title); SessionWidgets.Clear(head); SessionWidgets.Clear(Moves); SessionWidgets.Clear(Effects);
        head.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.2"), 0) });
        Title.Text = p == null ? "No preview" : $"Preview #{p.Id}"; ChromeWidgets.Detach(Title); head.AddChild(Title);
        Compare.Visible = !drawn && p is { Status: PreviewStatus.Ready };
        if (drawn) StageStatus();
        if (p == null)
        {
            stageNote.Text = "no preview staged";
            return;
        }
        (string text, string colour) = CommitBar.Said(Model, p);
        head.AddChild(SessionWidgets.Chip(text, t.C(colour), p.Reason ?? ""));
        head.AddChild(refusal = CommitBar.RefusalLabel(t, Model));
        if (Model.Replaced) head.AddChild(SessionWidgets.Chip("replaced the earlier preview", t.C("state.stale"), "The earlier preview can no longer be committed."));
        head.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
        if (p.Status == PreviewStatus.Ready)
        {
            Button side = ChromeWidgets.Tool(Model.Side.ToString(), "What the stage compares: both, before or after. Press for the next."); side.Name = "PreviewSide";
            side.Pressed += () => Safe.Raise(Command, "preview.side.next", null); head.AddChild(side);
            // ADR-D03.17 (C15): the held flip. Held, by the pointer or by Space on the focused control, the stage
            // shows the other end in the same place; let go, it shows the first again. It is direct manipulation
            // of the stage, as a click on a move line is of the scrub, and it changes no side and no preview.
            if (Flips)
            {
                bool both = Model.Side == PreviewSide.Both;
                Button flip = ChromeWidgets.Tool("Flip", both ? "Flip: " + PreviewModel.FlipsNothing + ". Choose before or after first." : FlipTip); flip.Name = FlipName;
                flip.Disabled = both;
                flip.ButtonDown += () => Model.Flip(true);
                flip.ButtonUp += () => Model.Flip(false);
                flip.TreeExiting += () => Model.Flip(false);
                flip.VisibilityChanged += () => { if (!flip.IsVisibleInTree()) Model.Flip(false); };
                head.AddChild(flip);
            }
        }
        head.AddChild(ChromeWidgets.Text($"{Model.Scrub} of {p.Moves.Count}", "DimLabel"));
        head.AddChild(SessionWidgets.FaceTool("view.preview.scrub", "One move back (Left)", t, () => Safe.Raise(Command, "view.preview.scrub", "back"), "back"));
        head.AddChild(SessionWidgets.FaceTool("view.preview.scrub", "One move forward (Right)", t, () => Safe.Raise(Command, "view.preview.scrub", "forward"), "forward"));
        if (!drawn)
            stageNote.Text = p.Status == PreviewStatus.Ready
                ? $"after move {Model.Scrub} of {p.Moves.Count}"
                : "Nothing to draw: " + p.Reason;
        // K2 P4-05: a long word has hundreds of letters; the lines around the place are made, and the others are counted.
        (int from, int to) = PreviewWords.Rows(p.Moves.Count, Model.Scrub);
        if (from > 0) Moves.AddChild(ChromeWidgets.Text($"{from:N0} before these", "DimLabel"));
        for (int i = from; i < to; i++)
        {
            int index = i; bool done = i < Model.Scrub, at = i == Model.Scrub - 1;
            var holder = new PanelContainer { ThemeTypeVariation = at ? "RowSelected" : "Row" }; holder.SetMeta("move", i);
            var line = new HBoxContainer(); holder.AddChild(line);
            Label number = ChromeWidgets.Text((i + 1).ToString(System.Globalization.CultureInfo.InvariantCulture), "MicroLabel");
            number.CustomMinimumSize = new Vector2(t.Px("icon.medium") * 1.5f, 0); number.HorizontalAlignment = HorizontalAlignment.Right; line.AddChild(number);
            Label move = ChromeWidgets.Text(p.Moves[i], "CodeLabel", true); move.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            if (!done) move.AddThemeColorOverride("font_color", t.C("text.off"));
            line.AddChild(move);
            if (drawn && i < p.MovedPerStep.Count)
            {
                var count = ChromeWidgets.Text($"{p.MovedPerStep[i]:N0}", "DimLabel");
                count.TooltipText = "Pieces moved by this twist"; count.MouseFilter = MouseFilterEnum.Pass; line.AddChild(count);
            }
            holder.GuiInput += e =>
            {
                if (e is not InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) return;
                if (drawn) Safe.Raise(Command, "view.preview.scrub", (index + 1).ToString(CultureInfo.InvariantCulture));
                else Model.SetScrub(index + 1);
            };
            Moves.AddChild(holder);
        }
        if (to < p.Moves.Count) Moves.AddChild(ChromeWidgets.Text($"{p.Moves.Count - to:N0} after these", "DimLabel"));
        if (Model.Range() is { } range && p.Status == PreviewStatus.Ready)
        {
            string summary = drawn && RepairPreview.MovedSummary(p) is { } counted ? counted : $"{range.Orbits} of {range.OrbitsTotal} orbits, {range.Moved:N0} of {range.Total:N0} pieces";
            Label touched = ChromeWidgets.Text(summary, "CodeLabel"); touched.Name = "PreviewRange"; touched.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            touched.TooltipText = "The range this preview touches over its whole sequence"; touched.MouseFilter = MouseFilterEnum.Pass; Effects.AddChild(touched);
        }
        Effects.AddChild(ChromeWidgets.Text("EFFECT ON EVERY ORBIT", "MicroLabel", drawn));
        // ADR-D01.70: the preview's complete effect as the one effect signature, in the rail's order; a preview that
        // was not evaluated reads every orbit unknown, never untouched.
        if (RailOrder?.Invoke() is { } order) Effects.AddChild(SessionWidgets.Signature(t, LibraryModel.Signature(p.Effects, order), "preview"));
        // Only evaluated effects may say an orbit is untouched: a preview refused before anything was prepared
        // says that nothing was evaluated, and lists no orbit.
        if (!p.Evaluated)
        {
            // It wraps and is not clipped: a label that does both has a minimum height of one pixel (U-8).
            Label none = ChromeWidgets.Text("Not evaluated: " + (p.Reason ?? "no effect was computed"), "DimLabel"); none.Name = "EffectsNotEvaluated";
            none.AutowrapMode = TextServer.AutowrapMode.WordSmart; none.SizeFlagsHorizontal = SizeFlags.ExpandFill; Effects.AddChild(none);
        }
        foreach (OrbitEffect effect in p.Effects)
        {
            var line = new HBoxContainer();
            Label name = ChromeWidgets.Text(effect.Orbit, "", true); name.CustomMinimumSize = new Vector2(t.Px("dock.width") * (drawn ? .2f : .45f), 0); line.AddChild(name);
            if (drawn) name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            var bar = new ProgressBar { MinValue = 0, MaxValue = effect.Total, Value = effect.Moved, ShowPercentage = false, SizeFlagsHorizontal = SizeFlags.ExpandFill,
                SizeFlagsVertical = SizeFlags.ShrinkCenter, CustomMinimumSize = new Vector2(0, t.Px("space.2")) };
            // The host of a long word gives no size of an orbit, so nothing is drawn as a share of it.
            bar.Visible = effect.Total > 0; line.AddChild(bar);
            Label count = ChromeWidgets.Text(effect.Moved == 0 ? "untouched" : effect.Total > 0 ? $"{effect.Moved:N0} of {effect.Total:N0}" : $"{effect.Moved:N0} moved", effect.Moved == 0 ? "DimLabel" : "CodeLabel");
            if (effect.Net is int net) { count.TooltipText = $"{net:N0} pieces changed at the end"; count.MouseFilter = MouseFilterEnum.Pass; }
            if (!drawn) count.CustomMinimumSize = new Vector2(t.Px("dock.width") * .5f, 0); count.HorizontalAlignment = HorizontalAlignment.Right; line.AddChild(count);
            Effects.AddChild(line);
        }
        Label protection = ChromeWidgets.Text(p.Protection);
        protection.AutowrapMode = TextServer.AutowrapMode.WordSmart; protection.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        protection.AddThemeColorOverride("font_color", t.C(p.Status == PreviewStatus.Impossible ? "state.invalid" : "state.protected"));
        var guard = new HBoxContainer(); Label lockMark = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(lockMark, "mark.protected", t.Px("icon.small"));
        lockMark.AddThemeColorOverride("font_color", t.C("state.protected")); guard.AddChild(lockMark); guard.AddChild(protection);
        Effects.AddChild(guard);
        if (drawn) Effects.MoveChild(guard, Math.Min(1, Effects.GetChildCount() - 1));
    }
}

// The History dock (ADR-D01.15): the move history as .6cs, one header row per transaction that opens to its
// move lines, with a rollback cursor; and the layout history beside it, with its own undo and redo.
public sealed partial class HistoryPanel : VBoxContainer
{
    public MoveHistory Moves { get; }
    public LayoutHistory Layout { get; }
    public bool ShowLayout { get; private set; }
    // The plain list of named transactions a script may switch the dock to (history.dock.mode).
    public bool PlainList { get; private set; }
    public VBoxContainer List { get; } = new() { Name = "HistoryRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    // ADR-D01.70: the rail order of the entries' effect signatures (the Library's), or null where no rail is shown.
    public Func<IReadOnlyList<int>?>? RailOrder { get; set; }
    public bool Rewards { get; set; } = true;
    // ADR-D03.35 (B9): a host turns the reward rule on. A completion entry then shows only while the step that earned it
    // is applied, the moment's mark sits on that step's History entry, and with rewards off the mark's slot keeps its
    // room and draws nothing. Off, the list is as ADR-D01.72 built it.
    public bool EarnedMarks { get; set; }
    private string? earner;
    // ADR-D03 A1 (D03-P-27; ADR-D01.15, ADR-D01.17): the host's answer for a row the dock raises, read before the press.
    // A row the host cannot carry out on the history this dock shows is off on its control, with the host's reason.
    public Func<string, string?, string?>? Unavailable { get; set; }
    public event Action<string, string?>? Command;
    // ADR-D03.16 (C14): the selected entry of the move history, by its id, or null. A press on an entry's row selects
    // it, and a press on the selected row clears it. Hover selects nothing. The host draws what a selection drives
    // (the history views and the main pair's outline); the dock only marks the row. Rows take a press only where a
    // host follows the selection (HistoryViewPanel.Follow turns Selects on), so a dock nobody follows is as it was.
    public bool Selects { get; set; }
    public string? Selected { get; private set; }
    public event Action? SelectionChanged;
    public void Select(string? entry)
    {
        if (entry != null && Moves.Entries.All(e => e.Id != entry)) entry = null;
        if (Selected == entry) return;
        Selected = entry;
        if (IsInstanceValid(this)) Refresh();
        Safe.Raise(SelectionChanged);
    }
    // An entry that is no longer in the line (a commit after an undo moved it to a branch) is no selection.
    private void DropStaleSelection()
    {
        if (Selected is { } id && Moves.Entries.All(e => e.Id != id)) { Selected = null; Safe.Raise(SelectionChanged); }
    }
    private readonly Func<TokenSet> tokens;
    private readonly HBoxContainer head = new();
    private readonly HashSet<string> open = new(StringComparer.Ordinal);
    private readonly ScrollContainer scroll;
    // ADR-D03 A6: the entries the moves list built, by their place from the newest (LongLists.History).
    private (int First, int Count) built;
    // ADR-D03 A6: past LongLists.From entries, builds again when the entries in view are not the ones built.
    private void Follow()
    {
        if (IsInstanceValid(this) && !ShowLayout && Moves.Entries.Count > LongLists.From && Window() != built) Refresh();
    }

    // The dock's scroll, so a check can bring entries into view.
    public ScrollContainer Scroll => scroll;

    // A method body, not an arrow: A5's scan reads every "() =>" on the History dock as a widget's action.
    private (int First, int Count) Window()
    {
        return LongLists.History(Moves.Entries.Count, tokens().Px("row.height"), scroll.ScrollVertical, scroll.Size.Y);
    }
    private CompletionLog? completions;
    public CompletionLog? Completions
    {
        get => completions;
        set
        {
            if (completions == value) return;
            if (completions != null) completions.Changed -= Refresh;
            completions = value;
            if (completions != null) completions.Changed += Refresh;
            Refresh();
        }
    }
    // The confirm gate of a branch switch is the move history's own (ADR-D01.16): the branch being asked about,
    // or -1. The panel only shows the question and sends the answer.
    public int Asking => Moves.Asking;
    public void Ask(int branch) => Moves.Ask(branch);

    public HistoryPanel(MoveHistory moves, LayoutHistory layout, Func<TokenSet> tokens)
    {
        Moves = moves; Layout = layout; this.tokens = tokens; Name = "HistoryPanel";
        AddChild(head); AddChild(new HSeparator());
        scroll = new ScrollContainer { SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        // ADR-D03 A6: past LongLists.From entries, a scroll that brings other entries into view builds them.
        scroll.GetVScrollBar().ValueChanged += _ => Follow();
        // The dock's first layout and every resize change what is in view.
        scroll.Resized += Follow;
        List.AddThemeConstantOverride("separation", 0); scroll.AddChild(List); AddChild(scroll);
        moves.Changed += Update; moves.Asked += Refresh; layout.Changed += Refresh; Refresh();
    }

    public void Show(bool layout) { ShowLayout = layout; Refresh(); }
    public void SetPlainList(bool plain) { PlainList = plain; Refresh(); }
    public void Toggle(string entry)
    {
        if (!open.Add(entry)) { open.Remove(entry); if (NamingAt(entry)) { Naming = null; named = ""; } }
        Refresh();
    }
    public bool IsOpen(string entry) => open.Contains(entry);

    // ADR-D03 B16 (D03-P-27; ADR-D01.15 to ADR-D01.17): an open entry carries three tools, and each raises a row with
    // the entry as "history:<id>" (HistoryWord): Copy raises history.copy, Save raises macro.save and Replay raises
    // operation.preview. The save row with no name has the host ask for one here (AskName): the field takes the
    // tool's place, Enter raises the row with the name, Escape lets go, and the host lets the field go once it has
    // saved. A name the host refuses keeps the field, so that another can follow. A reference of several entries
    // (a typed row) is named in the last of them. Any other row the dock raises lets the field go.
    public const string ToolsName = "EntryTools", NameField = "EntryMacroName";
    // The ids being named, as the reference spells them ("t-0002" or "t-0002,t-0004"), or null.
    public string? Naming { get; private set; }
    private string named = "";
    private bool NamingAt(string entry) => Naming != null && HistoryWord.Split(Naming).Ids[^1] == entry;
    private bool NamesTheLine(string ids) => HistoryWord.Reason(Moves, ids) == null;
    public void AskName(string ids)
    {
        if (!NamesTheLine(ids)) return;
        IReadOnlyList<string> asked = HistoryWord.Find(Moves, ids).Select(e => e.Id).ToArray();
        open.Add(asked[^1]); Naming = string.Join(",", asked); named = ""; Refresh();
    }
    public void SubmitName(string text)
    {
        if (Naming is { } ids && text.Trim() is { Length: > 0 } name) Send(LibraryModel.SaveRow, $"{HistoryWord.Prefix}{ids} {name}");
    }
    public void LetNameGo()
    {
        if (Naming == null) return;
        Naming = null; named = ""; Refresh();
    }

    private Control EntryTools(TokenSet t, HistoryEntry entry)
    {
        string word = HistoryWord.Of(entry);
        var row = new HBoxContainer { Name = ToolsName }; row.SetMeta("tools_of", entry.Id);
        row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("space.4"), 0) });
        row.AddChild(Gate(SessionWidgets.FaceTool(HistoryWord.CopyRow, "Copy this entry's moves as script text", t, () => Send(HistoryWord.CopyRow, word)), HistoryWord.CopyRow, word));
        if (NamingAt(entry.Id))
        {
            var field = new LineEdit { Name = NameField, Text = named, CaretColumn = named.Length, PlaceholderText = "Macro name", MaxLength = LibraryModel.NameLength,
                SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ShrinkCenter,
                TooltipText = "Save this entry's moves as a macro: Enter saves it, Escape lets go" };
            field.TextChanged += text => named = text;
            field.TextSubmitted += SubmitName;
            field.GuiInput += e => { if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { field.AcceptEvent(); Callable.From(LetNameGo).CallDeferred(); } };
            // The acceptance run of 8 December 2026 (A14): Enter here is spent by the save alone (NameFieldKeys).
            field.GuiInput += e => NameFieldKeys.SubmitLater(field, e, SubmitName);
            row.AddChild(field); field.CallDeferred(Control.MethodName.GrabFocus);
        }
        else
            row.AddChild(Gate(SessionWidgets.FaceTool(LibraryModel.SaveRow, "Save this entry's moves as a macro: it asks for the name", t, () => Send(LibraryModel.SaveRow, word)), LibraryModel.SaveRow, word));
        row.AddChild(Gate(SessionWidgets.FaceToolAt("operation.preview", "history", "Bring this entry's moves back as a preview you commit; the replay itself never commits", t, () => Send("operation.preview", word)), "operation.preview", word));
        return row;
    }

    // A press raises its row when the host can carry it out (RowGate); otherwise the dock shows the row's state again.
    private void Send(string command, string? argument = null)
    {
        if (RowGate.Why(Unavailable, command, argument) != null) { Refresh(); return; }
        // B16: the name field is one question; another row from the dock lets it go.
        if (Naming != null && command != LibraryModel.SaveRow) { Naming = null; named = ""; Refresh(); }
        Safe.Raise(Command, command, argument);
    }

    private Button Gate(Button button, string command, string? argument = null) => SessionWidgets.Gate(button, Unavailable, command, argument);

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        DropStaleSelection();
        if (Naming is { } asked && !NamesTheLine(asked)) { Naming = null; named = ""; }
        SessionWidgets.Clear(head); SessionWidgets.Clear(List);
        foreach ((bool layout, string title, string tip) in new[] { (false, "Moves", "The move history: committed transactions"), (true, "Layout", "The layout history: views, workspaces and appearance") })
        {
            string argument = layout ? "layout" : "moves";
            Button tab = SessionWidgets.FaceTool("history.show", tip, t, () => Send("history.show", argument), argument, variation: "TabButton", toggle: true); tab.SetPressedNoSignal(ShowLayout == layout); tab.SetMeta("history", title);
            head.AddChild(Gate(tab, "history.show", argument));
        }
        head.AddChild(new Control { SizeFlagsHorizontal = SizeFlags.ExpandFill });
        if (ShowLayout)
        {
            head.AddChild(Gate(SessionWidgets.FaceTool("layout.undo", "Undo the last layout change", t, () => Send("layout.undo")), "layout.undo"));
            head.AddChild(Gate(SessionWidgets.FaceTool("layout.redo", "Redo the layout change", t, () => Send("layout.redo")), "layout.redo"));
            for (int i = Layout.Steps.Count - 1; i >= 0; i--)
            {
                int index = i;
                Control row = Row(t, i == Layout.Cursor, i > Layout.Cursor, null, Layout.Steps[i].Name, i == Layout.Cursor ? "now" : "", null, () => Send("layout.roll", index.ToString(System.Globalization.CultureInfo.InvariantCulture)),
                    rollRow: ("layout.roll", index.ToString(System.Globalization.CultureInfo.InvariantCulture)));
                row.SetMeta("layout", i); List.AddChild(row);
            }
            if (Layout.Steps.Count == 0) List.AddChild(ChromeWidgets.Text("No layout change yet.", "DimLabel"));
            shown = null;
            return;
        }
        head.AddChild(Gate(SessionWidgets.FaceTool("session.undo.partial", "Step back one move inside the last entry", t, () => Send("session.undo.partial")), "session.undo.partial"));
        head.AddChild(Gate(SessionWidgets.FaceTool("session.undo", "Undo the last entry (Ctrl+Z)", t, () => Send("session.undo")), "session.undo"));
        head.AddChild(Gate(SessionWidgets.FaceTool("session.redo", "Redo (Ctrl+Y)", t, () => Send("session.redo")), "session.redo"));
        ILookup<string?, CompletionEntry>? completedAfter = null; earner = null;
        if (Completions is { Entries.Count: > 0 } log)
        {
            var moveIds = Moves.Entries.Select(entry => entry.Id).ToHashSet(StringComparer.Ordinal);
            // ADR-D03.35: with the reward rule on, only the entries whose step is applied stand.
            IReadOnlyList<CompletionEntry> standing = EarnedMarks ? log.Standing(Moves.Applied) : log.Entries;
            if (EarnedMarks) earner = CompletionLog.Earner(standing);
            // Keep entries whose anchor is on a kept branch visible at the bottom of the move list.
            completedAfter = standing.Reverse().ToLookup(e => e.AfterEntry is { } id && moveIds.Contains(id) ? id : null);
        }
        IReadOnlyList<int>? order = RailOrder?.Invoke();
        // ADR-D03 A6: a long history builds only the entries in view; spacers stand in for the others' height.
        built = Window();
        float rowHeight = t.Px("row.height");
        if (built.First > 0) List.AddChild(new Control { Name = "HistoryAbove", CustomMinimumSize = new Vector2(0, built.First * rowHeight) });
        // Newest first; the rollback cursor sits between the applied entries and the undone ones.
        for (int i = Moves.Entries.Count - 1; i >= 0; i--)
        {
            int place = Moves.Entries.Count - 1 - i;
            if (!LongLists.Built(place, built)) continue;
            HistoryEntry entry = Moves.Entries[i]; bool undone = i >= Moves.Cursor;
            if (i == Moves.Cursor - 1) List.AddChild(CursorLine(t));
            if (completedAfter != null)
                foreach (CompletionEntry completion in completedAfter[entry.Id]) List.AddChild(CompletionRow(t, completion));
            bool partial = i == Moves.Cursor - 1 && Moves.Inner > 0;
            List.AddChild(EntryRow(t, i, undone, order));
            if (!PlainList && IsOpen(entry.Id)) List.AddChild(EntryTools(t, entry));
            if (PlainList || !(IsOpen(entry.Id) || partial)) continue;
            for (int m = 0; m < entry.Moves.Count; m++)
            {
                bool off = undone || m >= entry.Moves.Count - (partial ? Moves.Inner : 0);
                Label move = ChromeWidgets.Text("    " + entry.Moves[m], "CodeLabel", true); move.SetMeta("move_of", entry.Id);
                if (off) move.AddThemeColorOverride("font_color", t.C("text.off"));
                List.AddChild(move);
            }
        }
        int below = Moves.Entries.Count - built.First - built.Count;
        if (below > 0) List.AddChild(new Control { Name = "HistoryBelow", CustomMinimumSize = new Vector2(0, below * rowHeight) });
        if (Moves.Cursor == 0 && Moves.Entries.Count > 0) List.AddChild(CursorLine(t));
        if (completedAfter != null)
            foreach (CompletionEntry completion in completedAfter[null]) List.AddChild(CompletionRow(t, completion));
        Control start = Row(t, false, false, null, "Start of the session", "", null, () => Send("session.rollback", "0"), rollRow: ("session.rollback", "0")); List.AddChild(start);
        for (int b = 0; b < Moves.Branches.Count; b++)
        {
            HistoryBranch branch = Moves.Branches[b]; int at = b;
            var line = new HBoxContainer(); line.SetMeta("branch", branch.From);
            Label mark = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(mark, "history.branch", t.Px("icon.small")); mark.AddThemeColorOverride("font_color", t.C("state.stale")); line.AddChild(mark);
            Label text = ChromeWidgets.Text($"branch after {branch.From} \u00b7 {branch.Entries.Count} {(branch.Entries.Count == 1 ? "entry" : "entries")}, {branch.Entries.Sum(e => e.Moves.Count)} moves: {string.Join(", ", branch.Entries.Select(e => e.Name))}", "DimLabel", true);
            text.SizeFlagsHorizontal = SizeFlags.ExpandFill; text.TooltipText = "Abandoned redo steps stay recoverable; nothing is rewritten."; line.AddChild(text);
            var tools = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End }; tools.SetMeta("branch_tools", at);
            if (Asking == at)
            {
                Label ask = ChromeWidgets.Text("Switch lines?", "AccentLabel"); tools.AddChild(ask);
                string confirm = "confirm " + at.ToString(System.Globalization.CultureInfo.InvariantCulture);
                Button yes = SessionWidgets.FaceTool("session.branch.select", "Make this branch the line. The later entries of the current line are kept as a branch.", t, () => Send("session.branch.select", confirm), "confirm"); yes.Name = "BranchConfirm";
                tools.AddChild(Gate(yes, "session.branch.select", confirm));
                Button no = SessionWidgets.FaceTool("session.branch.select", "Keep the current line", t, () => Send("session.branch.select", "cancel"), "cancel"); no.Name = "BranchCancel"; tools.AddChild(Gate(no, "session.branch.select", "cancel"));
            }
            else
            {
                string branchAt = at.ToString(System.Globalization.CultureInfo.InvariantCulture);
                Button replay = SessionWidgets.FaceTool("session.branch.replay", "Bring this branch's moves back as a preview you commit; the replay itself never commits", t, () => Send("session.branch.replay", branchAt)); replay.Name = "BranchReplay";
                tools.AddChild(Gate(replay, "session.branch.replay", branchAt));
                string? why = Moves.SelectRefusal(at);
                Button swap = SessionWidgets.FaceTool("session.branch.select", why == null ? "Switch to this branch; it asks first" : "Not now: " + why, t, () => Send("session.branch.select", branchAt)); swap.Name = "BranchSwitch"; swap.Disabled = why != null;
                tools.AddChild(why == null ? Gate(swap, "session.branch.select", branchAt) : swap);
            }
            List.AddChild(line); List.AddChild(tools);
        }
        shown = Snapshot(t, order);
    }

    // An entry's row: its origin, name, id and time, its toggle and rollback, and its signature in the rail's order.
    public static string EntryName(int index) => "HistoryEntry" + index.ToString(CultureInfo.InvariantCulture);

    private Control EntryRow(TokenSet t, int index, bool undone, IReadOnlyList<int>? order)
    {
        HistoryEntry entry = Moves.Entries[index];
        string rollTo = (index + 1).ToString(System.Globalization.CultureInfo.InvariantCulture);
        Control row = Row(t, Selected == entry.Id, undone, entry.Origin, entry.Name, $"{entry.Id}  {entry.Time}", PlainList ? null : () => Send("history.entry.toggle", entry.Id),
            () => Send("session.rollback", rollTo), IsOpen(entry.Id),
            order == null ? null : SessionWidgets.Signature(t, LibraryModel.Signature(entry.Moves, order), entry.Id),
            ("history.entry.toggle", entry.Id), ("session.rollback", rollTo));
        row.SetMeta("entry", entry.Id);
        // ADR-D03.16 (C14): where a host follows the selection, a press on the row selects the entry, and a press on
        // the selected row clears it; the row takes the keyboard focus, and Enter or Space does the same. The row's
        // words let the press through. Hover does nothing here.
        if (Selects)
        {
            row.FocusMode = FocusModeEnum.All;
            // A window script's click finds an entry's name by the entry's place in the list (EntryName); the press
            // on the name is a press on the row.
            if (row.FindChild("EntryWords", true, false)?.GetChild(0) is Label named) named.Name = EntryName(index);
            foreach (Label word in row.FindChildren("*", "Label", true, false).OfType<Label>())
                if (word.MouseFilter == MouseFilterEnum.Stop) word.MouseFilter = MouseFilterEnum.Pass;
            row.GuiInput += input =>
            {
                bool pressed = input is InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } || (row.HasFocus() && input.IsActionPressed("ui_accept"));
                if (!pressed) return;
                row.AcceptEvent();
                Select(Selected == entry.Id ? null : entry.Id);
            };
        }
        // ADR-D03.35: the first-completed-orbit moment is a mark on the History entry that earned it, before its roll button.
        if (earner == entry.Id && row.GetChild(0) is HBoxContainer line)
        {
            Control mark = MomentMark(t, MotionSettings.Shows(MotionUses.OrbitComplete, Rewards));
            line.AddChild(mark); line.MoveChild(mark, line.GetChildCount() - 2);
        }
        return row;
    }

    // SF3 (27 Nov 2026): what the moves list shows, as Refresh last built it or Update last changed it; null on the
    // layout list.
    private (int Revision, int Count, int Cursor, int Inner, int Branches, int Asking, int[]? Order, TokenSet Tokens, bool Plain)? shown;

    private (int, int, int, int, int, int, int[]?, TokenSet, bool) Snapshot(TokenSet t, IReadOnlyList<int>? order) =>
        (Moves.Revision, Moves.Entries.Count, Moves.Cursor, Moves.Inner, Moves.Branches.Count, Moves.Asking, order?.ToArray(), t, PlainList);

    // A move history change (SF3, 27 Nov 2026). A commit at the end of an unbranched line with no question open (the
    // one action since the list was shown) adds its row right below the cursor line, where Refresh would put it; the
    // same history revision changes nothing; anything else rebuilds the list. The rebuild of the whole list cost 8-16 ms per twist, twice (the shell refreshed it again).
    public void Update()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens();
        DropStaleSelection();
        IReadOnlyList<int>? order = RailOrder?.Invoke();
        // ADR-D03 A6: a long history is built by its window, so any change builds it again.
        if (ShowLayout || shown is not { } was || !ReferenceEquals(was.Tokens, t) || was.Plain != PlainList || Moves.Entries.Count > LongLists.From
            || (was.Order == null) != (order == null) || (order != null && !order.SequenceEqual(was.Order!)))
        {
            Refresh();
            return;
        }
        if (Moves.Revision == was.Revision) return;
        int count = Moves.Entries.Count;
        HistoryEntry? entry = count > 0 ? Moves.Entries[count - 1] : null;
        bool appended = entry != null && Moves.Revision == was.Revision + 1 && Moves.Actions.Count > 0 && Moves.Actions[^1] == "commit " + entry.Id
            && count == was.Count + 1 && was.Cursor == was.Count && Moves.Cursor == count
            && Moves.Inner == 0 && was.Inner == 0 && Moves.Branches.Count == 0 && was.Branches == 0 && Moves.Asking == -1 && was.Asking == -1
            && !IsOpen(entry.Id) && Completions?.Entries.Any(c => c.AfterEntry == entry.Id) != true;
        if (!appended)
        {
            Refresh();
            return;
        }
        if (was.Count == 0) { Control line = CursorLine(t); List.AddChild(line); List.MoveChild(line, 0); }
        Control row = EntryRow(t, count - 1, false, order);
        List.AddChild(row); List.MoveChild(row, 1);
        shown = Snapshot(t, order);
    }

    private Control CompletionRow(TokenSet t, CompletionEntry entry)
    {
        var row = new PanelContainer { ThemeTypeVariation = "Row", CustomMinimumSize = new Vector2(0, t.Px("row.height")) };
        row.SetMeta("completion", entry.Name);
        row.SetMeta("slot", "history.entry.completion");
        var line = new HBoxContainer(); row.AddChild(line);
        string text = CompletionLog.Line(entry) + (entry.Sample ? " · sample" : "");
        Button read = ChromeWidgets.Tool(text, text + "\nRead recorded completion");
        read.Alignment = HorizontalAlignment.Left;
        read.ClipText = true; read.TextOverrunBehavior = TextServer.OverrunBehavior.TrimWordEllipsisForce;
        read.Flat = true;
        read.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        read.Pressed += () => Send("session.completion", entry.Name);
        line.AddChild(Gate(read, "session.completion", entry.Name));
        // ADR-D03.35: with the reward rule on, the mark is on the History entry that earned it (EntryRow); a moment earned
        // before any entry keeps its slot here, drawn or not.
        if (EarnedMarks)
        {
            if (entry.Moment && entry.AfterEntry == null) line.AddChild(MomentMark(t, MotionSettings.Shows(MotionUses.OrbitComplete, Rewards)));
        }
        else if (entry.Moment && MotionSettings.Shows(MotionUses.OrbitComplete, Rewards)) line.AddChild(MomentMark(t, true));
        return row;
    }

    // The first-completed-orbit moment's slot (ADR-D01.72). Not drawn (ADR-D03.35: rewards off), it keeps its room and
    // shows nothing: the switch hides the reward's drawing, never the slot.
    private Control MomentMark(TokenSet t, bool drawn)
    {
        var moment = new Label
        {
            Name = "MomentSlot",
            CustomMinimumSize = new Vector2(t.Px("icon.small"), 0),
            MouseFilter = MouseFilterEnum.Pass,
        };
        if (!drawn) return moment;
        moment.TooltipText = "The first-completed-orbit moment";
        ChromeIcons.Apply(moment, "task.ok", t.Px("icon.small"));
        moment.AddThemeColorOverride("font_color", t.C("rail.cell.solved"));
        moment.SetMeta("moment", MotionUses.OrbitComplete);
        moment.SetMeta("cue", "cue.orbit");
        return moment;
    }

    private static Control CursorLine(TokenSet t)
    {
        var line = new HBoxContainer { Name = "RollbackCursor" };
        var rule = new ColorRect { Color = t.C("accent.base"), CustomMinimumSize = new Vector2(0, t.Px("focus.width")), SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ShrinkCenter };
        Label label = ChromeWidgets.Text("committed state", "MicroLabel"); label.AddThemeColorOverride("font_color", t.C("accent.strong"));
        line.AddChild(label); line.AddChild(rule);
        return line;
    }

    // A row of either list. Its fold and its Roll to here raise their rows through Send; toggleRow and rollRow name
    // those rows, so each control shows its row's state before the press.
    private Control Row(TokenSet t, bool selected, bool dim, string? origin, string name, string detail, Action? toggle, Action roll, bool opened = false,
        Control? signature = null, (string Command, string? Argument)? toggleRow = null, (string Command, string? Argument)? rollRow = null)
    {
        var holder = new PanelContainer { ThemeTypeVariation = selected ? "RowSelected" : "Row", CustomMinimumSize = new Vector2(0, t.Px("row.height")) };
        var line = new HBoxContainer(); holder.AddChild(line);
        if (toggle != null)
        {
            Button fold = SessionWidgets.Tool(opened ? "fold.open" : "fold.closed", opened ? "Hide the moves" : "Show the moves", t, toggle); line.AddChild(toggleRow is { } folded ? Gate(fold, folded.Command, folded.Argument) : fold);
        }
        if (origin != null) line.AddChild(SessionWidgets.Chip(origin, t.C(origin == "hand" ? "text.dim" : origin == "macro" ? "accent.strong" : "state.preview"), "Origin: " + origin));
        if (signature != null) line.AddChild(signature);
        // ADR-D03 (C6's fit check, GS row 8): the name takes the row's whole middle width, with its id and time on a line
        // below it, so a narrow dock shortens the name only when the name itself does not fit (ADR-D01.7).
        var words = new VBoxContainer { Name = "EntryWords", SizeFlagsHorizontal = SizeFlags.ExpandFill }; words.AddThemeConstantOverride("separation", 0);
        Label label = ChromeWidgets.Text(name, dim ? "DimLabel" : "", true); label.SizeFlagsHorizontal = SizeFlags.ExpandFill; label.TooltipText = name; words.AddChild(label);
        if (detail.Length > 0) words.AddChild(ChromeWidgets.Text(detail, "MicroLabel", true));
        line.AddChild(words);
        Button here = rollRow is { } rolled ? Gate(SessionWidgets.FaceTool(rolled.Command, "Roll to here", t, roll), rolled.Command, rolled.Argument) : SessionWidgets.Named("history.roll", "Roll", "Roll to here", t, roll); here.SetMeta("roll", true); line.AddChild(here);
        return holder;
    }
}
