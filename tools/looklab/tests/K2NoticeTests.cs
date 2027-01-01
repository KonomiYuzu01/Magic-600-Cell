using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell.Editor;

// K2: a refusal can always be read. Where the notice stands is run here; that the frame does it, and does nothing else, is held in its source,
// since these tests have no engine.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2NoticeTests() => new (string, Action)[]
    {
        (nameof(K2NoticeStandsWhereItCanBeRead), K2NoticeStandsWhereItCanBeRead),
        (nameof(K2NoticeCardFitsEveryWindow), K2NoticeCardFitsEveryWindow),
        (nameof(K2NoticeIsReadOnItsGround), K2NoticeIsReadOnItsGround),
        (nameof(K2NoticeHasTwoLinesAndTheRestInItsTooltip), K2NoticeHasTwoLinesAndTheRestInItsTooltip),
        (nameof(K2NoticeMovesNothingAndTakesNothing), K2NoticeMovesNothingAndTakesNothing),
        (nameof(K2NoticeIsOneLabelThatFollowsTheFrame), K2NoticeIsOneLabelThatFollowsTheFrame),
        (nameof(K2NoticeSaysTheSameWords), K2NoticeSaysTheSameWords),
        (nameof(K2NoticeARunsLineIsOfItsScript), K2NoticeARunsLineIsOfItsScript),
        (nameof(K2NoticeTheEditorAsksWhoseTheRunIs), K2NoticeTheEditorAsksWhoseTheRunIs),
    };

    private static string K2NoticeFrame() => Read("app/Chrome/Ui/ChromeFrame.cs");
    private static string K2NoticePlace() => Read("app/Chrome/Ui/FrameNotice.cs");

    // Points 1 to 3. Never: words that the slot clips and nothing else shows, or a card for words that the slot has room for.
    private static void K2NoticeStandsWhereItCanBeRead()
    {
        // The refused command of 29 December: some 300 pixels of words in a slot of 35.
        Check(NoticeCard.Needed("the solve has no such turn", 300, 35), "the words are clipped away in the slot");
        Check(NoticeCard.Needed("no", 14, 1), "a slot of one pixel"); Check(NoticeCard.Needed("a word", 36, 35), "one pixel short");
        Check(!NoticeCard.Needed("the solve has no such turn", 300, 300) && !NoticeCard.Needed("the solve has no such turn", 300, 900), "words that fit leave the slot");
        // The same half pixel as everywhere: what the slot draws whole is not on the card, and what it shortens is.
        foreach (double room in new[] { 35.0, 299.4, 299.5, 299.6, 300, 301 }) Equal(NoticeCard.Needed("w", 300, room), FullText.Of("w", 300, room) != null, $"a slot of {room}");
        // Focus mode has no bar and no slot.
        Check(NoticeCard.Needed("focus mode is on", 90, null), "focus mode shows no notice");
        foreach (string? none in new[] { null, "", "  " }) foreach (double? slot in new double?[] { null, 0, 35, 900 }) Check(!NoticeCard.Needed(none, 0, slot), "an empty card stands");
        // A bar that is not laid out yet says nothing: the notice does not jump out and back.
        Check(!NoticeCard.Needed("the solve has no such turn", 300, 0), "a bar without a size sends the notice away");
    }

    // Point 1: just below the bar, at the right, whole in the window at every size, density and scale.
    private static void K2NoticeCardFitsEveryWindow()
    {
        ThemeFamily theme = Themes()[0];
        foreach (string density in Design.Densities) foreach (double scale in new[] { 1, 1.25, 1.5, 2 }) foreach (double window in new[] { 640.0, 1280, 1600, 2000, 3840 })
        {
            var tokens = new TokenSet(Design, theme, density, scale); double dock = tokens.Size("dock.width"), edge = tokens.Size("space.3"), gap = tokens.Size("space.1"), bar = tokens.Size("bar.height");
            string of = $"{density}, {scale}, {window}"; double most = NoticeCard.Most(window, dock, edge);
            Check(most > 0 && most <= window - 2 * edge, of + ": the card is wider than the window"); Check(most >= Math.Min(window - 2 * edge, window * .4), of + ": the card has less than its share");
            foreach (double width in new[] { 40, most / 2, most })
            {
                (int x, int y) = NoticeCard.At(window, bar, width, edge, gap);
                Check(x >= 0 && x + width <= window - edge + 1e-9 && x + width > window - edge - 1.01, of + ": the card is not at the right edge");
                Check(y >= bar && y <= bar + gap + 1, of + ": the card is not just below the bar"); Equal(NoticeCard.At(window, 0, width, edge, gap), (x, (int)Math.Ceiling(gap)), of + ": without a bar");
            }
        }
        // In the window of the report the card has half the width, and at 2000 the middle of the window stays free.
        Check(NoticeCard.Most(1280, 216, 12) == 648 && NoticeCard.Most(2000, 216, 12) == 800 && NoticeCard.Most(300, 216, 12) == 276, "the card's most width"); Equal(NoticeCard.Most(10, 216, 12), 0.0);
    }

    // Point 1: an opaque ground of the theme, on which both kinds of words are read.
    private static void K2NoticeIsReadOnItsGround()
    {
        foreach (ThemeFamily theme in Themes()) foreach (bool high in new[] { false, true })
        {
            var tokens = new TokenSet(Design, theme, Design.ShippedDensity, 1, null, null, high); double On(string ink) => Oklch.Contrast(tokens.Colour(ink), tokens.Colour("popup.background"));
            Check(On("text.dim") >= 4.5, $"{theme.Id}, high {high}: a message, {On("text.dim"):0.00}"); Check(Oklch.Contrast(tokens.Colour("text"), tokens.Colour("tooltip.background")) >= 4.5, $"{theme.Id}, high {high}: the tooltip"); Check(On("severity.warning") >= 3, $"{theme.Id}, high {high}: a refusal, {On("severity.warning"):0.00}");
        }
        Check(K2NoticePlace().Contains("Name = NoticeCard.Name, ThemeTypeVariation = \"OverlayBox\"", StringComparison.Ordinal), "the card's ground");
        Check(Read("app/Chrome/Ui/ChromeTheme.cs").Contains("theme.SetStylebox(\"panel\", \"OverlayBox\", Box(t, \"popup.background\", \"popup.border\"", StringComparison.Ordinal), "the ground is another one");
    }

    // Point 1: at most two lines, then "…", and the tooltip has the whole.
    private static void K2NoticeHasTwoLinesAndTheRestInItsTooltip()
    {
        Equal(NoticeCard.Lines, 2); string place = K2NoticePlace(), body = K2P4Body(place, "private void PlaceNotice()");
        K2P4InOrder(body, "the lines", "Notice.AutowrapMode = card ? TextServer.AutowrapMode.WordSmart : TextServer.AutowrapMode.Off;", "Notice.MaxLinesVisible = card ? NoticeCard.Lines : -1;", "NumberKeeper.Fold(", "noticeCut = lines > NoticeCard.Lines;", "noticeCard.Size =", "noticeCard.Position =");
        string frame = K2NoticeFrame(); Check(K2P4Body(frame, "public void Say(string text, bool warning = false)").Contains("Notice.TooltipText = text;", StringComparison.Ordinal), "the tooltip has not the whole text");
        // It ends with an ellipsis, as every label that is shortened; and the routed view's status line has the whole of it too.
        Check(frame.Contains("label.ClipText = true; label.TextOverrunBehavior = TextServer.OverrunBehavior.TrimEllipsis; label.TooltipText = text;", StringComparison.Ordinal), "the end of a shortened label");
        Check(K2P4Body(frame, "public void ShowFullText(Control? under)").Contains("if (OnCutNotice) full = FullText.OneLine(Notice.Text);", StringComparison.Ordinal), "the status line has not the whole of a cut notice");
        Equal(FullText.OneLine(" one\r\n\n two "), "one two");
        // The tooltip stands once the pointer was on the cut card for the engine's own half second, with every line that the window has room for.
        double rests = 0; for (int i = 0; i < 4; i++) rests = NoticeCard.Rested(true, rests, .125); Check(rests >= NoticeCard.Rest && NoticeCard.Rested(true, 0, .4) < NoticeCard.Rest, "when the tooltip comes"); Equal(NoticeCard.Rested(false, 9, .1), 0.0);
        Equal((NoticeCard.TipLines(170, 17), NoticeCard.TipLines(10, 17), NoticeCard.TipLines(-5, 17), NoticeCard.TipLines(100, 0)), (10, 2, 2, 2));
        K2P4InOrder(place, "the pointer on the card", "private bool OnCutNotice => noticeCut && pointer is { } at && noticeCard.GetGlobalRect().HasPoint(at);", "noticeRests = NoticeCard.Rested(OnCutNotice, noticeRests, delta);", "noticeWhole.Text = Notice.TooltipText;");
    }

    // Point 2. Never: a layout that moves for a notice, or a press, a wheel or a key that the notice takes from what is under it.
    private static void K2NoticeMovesNothingAndTakesNothing()
    {
        // The card, its words and its tooltip never have the pointer, not even for the tooltip: a button hears a press only where the pointer
        // was its own before the press, so one under a card that had it would lose the first.
        string frame = K2NoticeFrame(), place = K2NoticePlace(), body = K2P4Body(place, "private void PlaceNotice()");
        Check(body.Contains("Notice.MouseFilter = card ? MouseFilterEnum.Ignore : MouseFilterEnum.Pass;", StringComparison.Ordinal), "the words on the card have the pointer"); Equal(Regex.Matches(place, @"MouseFilterEnum\.Pass").Count, 1, "something else there has the pointer"); Equal(Regex.Matches(place, @"= new\(\) \{[^}]*MouseFilter = MouseFilterEnum\.Ignore").Count, 3, "the card, its tooltip and its words");
        Check(K2P4Body(frame, "public override void _Input(InputEvent input)").Contains("if (input is InputEventMouseButton) noticeRests = 0;", StringComparison.Ordinal), "a press leaves the tooltip up");
        Check(!Regex.IsMatch(place, @"GrabFocus|FocusMode|AcceptEvent|SetInputAsHandled|MouseFilterEnum\.Stop"), "the notice takes the focus or an input");
        // The slot has the same room whether the notice stands in it or not, so the bar never moves; and the card is no part of the laid out frame.
        Check(frame.Contains("noticeSlot = new HBoxContainer { Name = NoticeCard.SlotName, CustomMinimumSize = new Vector2(1, 0), SizeFlagsHorizontal = SizeFlags.ExpandFill };", StringComparison.Ordinal), "the slot closes behind the notice");
        Check(!Regex.IsMatch(place, @"\bdirty\b|Build\(\)|Invalidate"), "a notice lays the frame out again");
        K2P4InOrder(frame, "over what is there", "AddChild(Overlays); Overlays.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);", "AddChild(noticeCard); noticeTip.AddChild(noticeWhole); AddChild(noticeTip);", "AddChild(new NumberKeeper()");
    }

    // Points 2 and 4: one label, so never two; it has one time; and it finds its place again after all that changes the words, the room or the frame.
    private static void K2NoticeIsOneLabelThatFollowsTheFrame()
    {
        string frame = K2NoticeFrame(), place = K2NoticePlace(), build = K2P4Body(frame, "private void Build()");
        Equal(Regex.Matches(frame + place, @"\bNotice = ").Count, 1, "the notice is made in more than one place");
        K2P4InOrder(K2P4Body(place, "private void PlaceNotice()"), "one label in one place", "Control home = card || noticeSlot == null ? noticeCard : noticeSlot;", "ChromeWidgets.Detach(Notice); home.AddChild(Notice);", "noticeCard.Visible = card; noticeTip.Visible = false; noticeRests = 0;");
        // The old one goes with the frame that is made anew, from the card too, and the new one has the standing words.
        K2P4InOrder(build, "the frame is made anew", "ClearNotice();", "Notice = ChromeWidgets.Text(noticeLeft > 0 ? message ?? Model.Refusal ?? \"\" : \"\"", "Planned(set, wasBar);", "if (plans == null) Arranged();", "Safe.Raise(Rebuilt);", "SeatNotice();");
        K2P4InOrder(K2P4Body(frame, "private void Arranged()"), "the notice has a place in the frame", "if (focus) noticeCard.AddChild(Notice); else", "Control bar = TopBar(); column.AddChild(");
        // Another size of the window makes the frame anew, and the notice finds its place with it.
        K2P4InOrder(frame, "another size", "if (GetViewportRect().Size != builtFor) { builtFor = GetViewportRect().Size; dirty = true; }");
        K2P4InOrder(K2P4Body(place, "private void ClearNotice()"), "the old one", "noticeCard.Visible = noticeTip.Visible = noticeCut = false;", "topBar = noticeSlot = null;", "Notice.GetParent() != noticeCard) return;", "Notice.QueueFree();");
        K2P4InOrder(K2P4Body(frame, "private Control TopBar()"), "the slot's room changed", "topBar = bar;", "noticeSlot.AddChild(Notice); noticeSlot.Resized += SeatNotice; row.AddChild(noticeSlot);");
        Check(K2P4Body(frame, "public void Say(string text, bool warning = false)").Contains("SeatNotice();", StringComparison.Ordinal), "new words"); Check(K2P4Body(frame, "public bool Unsay(Func<string, bool>? which = null)").Contains("SeatNotice();", StringComparison.Ordinal), "words that are withdrawn");
        // One clock, for both places.
        Check(frame.Contains("if (noticeLeft > 0 && (noticeLeft -= delta) <= 0) { SeatNotice(); Notice.Text = \"\"; Notice.TooltipText = \"\"; message = null; ClearKeyNote(); }", StringComparison.Ordinal), "the end of its time"); Check(!place.Contains("noticeLeft", StringComparison.Ordinal), "the card has a time of its own");
        // A theme that only changes its colours keeps a message a message.
        Check(K2P4Body(frame, "public void ApplyTokens(TokenSet tokens, bool rebuild = true)").Contains("Notice.AddThemeColorOverride(\"font_color\", NoticeInk); SeatNotice();", StringComparison.Ordinal), "a message turns into a warning with the theme"); Check(build.Contains("Notice.AddThemeColorOverride(\"font_color\", NoticeInk);", StringComparison.Ordinal), "the ink of a new frame");
        K2P4InOrder(frame, "the ink", "private Color NoticeInk =>", "Model.Refusal is { } refusal && Notice.Text == refusal || messageWarns && Notice.Text == message ? \"severity.warning\" : \"text.dim\"");
    }

    // Point 5: what a test or a script reads of the notice.
    private static void K2NoticeSaysTheSameWords()
    {
        string frame = K2NoticeFrame(), place = K2NoticePlace();
        K2P4InOrder(K2P4Body(frame, "public void Say(string text, bool warning = false)"), "what is said", "message = text; messageWarns = warning; noticeLeft = 6; Said++;", "Notice.Text = text;", "Notice.Visible = true;");
        Check(frame.Contains("public int Said { get; private set; }", StringComparison.Ordinal) && frame.Contains("public string? Message => message;", StringComparison.Ordinal) && frame.Contains("public bool MessageWarns => messageWarns;", StringComparison.Ordinal), "the frame's words");
        Check(!Regex.IsMatch(place, @"Notice\.(Text|TooltipText|Visible) =|\bmessage\b|\bSaid\b"), "the place changes the words"); Check(frame.Contains("Notice.Name = \"FrameNotice\";", StringComparison.Ordinal), "the notice's name");
    }

    // The second part. Never: a line about one script's run that stands on another script.
    private static void K2NoticeARunsLineIsOfItsScript()
    {
        var runs = new RunScripts(); runs.Activated("tree", new[] { "draw", "count" }, "script-1", "aa"); runs.Follow(4, "tool.tree.draw");
        // On its own script, also while that has another text than the version that ran.
        Check(runs.Here("script-1", "aa") && runs.Here("script-1", "bb"), "the script that ran does not hear of its run");
        // The new, empty script of 29 December, one that was opened, and no script at all.
        Check(!runs.Here("script-2", "e3") && !runs.Here("script-3", "cc") && !runs.Here(null, ""), "the run's line stands on another script");
        // A script that was closed and opened again has another id and the same text: it is what ran.
        Check(runs.Here("script-9", "aa"), "a script that was opened again does not hear of its run");
        // The run keeps the version that it began with, also when another script's version takes its row while it runs.
        runs.Activated("tree", new[] { "draw" }, "script-2", "dd"); runs.Follow(4, "tool.tree.draw"); Check(!runs.Here("script-2", "dd") && runs.Here("script-1", "aa"), "a run changes its script");
        runs.Follow(5, "tool.tree.draw"); Check(runs.Here("script-2", "dd") && !runs.Here("script-1", "aa"), "the next run is of the old version"); runs.Follow(6, "tool.tree.count"); Check(runs.Here("script-1", "aa"), "a row that the other version has not");
        // A window whose field is no script of a session, and a run that no version of this session began, say what they said.
        var alone = new RunScripts(); alone.Activated("m", new[] { "e" }, null, "aa"); alone.Follow(1, "tool.m.e"); Check(alone.Here(null, "bb"), "a field without a session"); alone.Follow(2, "tool.other.e"); Check(alone.Here("script-1", "bb"), "a run of nobody");
        Check(new RunScripts().Here(null, ""), "no run yet"); runs.Clear(); Check(runs.Here("script-2", "e3"), "another session has the old run"); runs.Follow(6, "tool.tree.count"); Check(runs.Here("script-7", "77"), "another session has the old versions");
        // The answer to the press goes with the run's end, and any other line stays.
        Equal(RunScripts.Left(EditorWords.Runs("tool.tree.draw"), "tool.tree.draw"), ""); Equal(RunScripts.Left(EditorWords.Runs("tool.tree.draw"), "tool.tree.count"), "tool.tree.draw is running"); Equal(RunScripts.Left(EditorWords.Empty, "tool.tree.draw"), "nothing to run yet");
    }

    private static void K2NoticeTheEditorAsksWhoseTheRunIs()
    {
        string panel = Repo("renderer/shell/project/Editor/EditorPanel.cs"), show = K2P4Body(panel, "private void Show(ScriptView view)"), pump = K2P4Body(panel, "private void Pump()");
        // The line goes with the script that it was said on, before the next one's text is asked for: what it said then is what is read of it.
        K2P4InOrder(show, "another script is shown", "_script = ShellAdapters.Services.Shows?.Id ?? (view.Other ? null : _script);", "if (view.Other)", "Say(string.Empty);", "Unread(null);", "Sync(Opened);");
        K2P4InOrder(pump, "a run's end", "_runs.Follow(", "_aside = _runs.Here(_script, _document) ? null : SaidLine.None;", "Shown(run, result);", "(other, _aside) = (_aside, null);", "_lines.Tells(_runs.Script, ", "return;", "it ran the activated version, not the text that is shown");
        // The Console has every end, whatever script is shown.
        K2P4InOrder(pump, "the Console", "host.ProgramEnds(", "D03.DocumentProblems.Ran(_ends.Read(", "Shown(run, result);");
        K2P4InOrder(K2P4Body(panel, "private void Activate()"), "the version", "_active[candidate.Module] = candidate.Document;", "_runs.Activated(candidate.Module, candidate.Entries, _script, candidate.Document);");
        K2P4InOrder(K2P4Body(panel, "private void Invoke(string row)"), "the answer to a press", "ShellAdapters.Services.Invoke(row);", "call.Job != null ? EditorWords.Runs(row)"); Check(K2P4Body(panel, "public void Forget()").Contains("_runs.Clear();", StringComparison.Ordinal), "another session");
    }
}
