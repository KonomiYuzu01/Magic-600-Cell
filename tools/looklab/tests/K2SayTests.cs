using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// The owner's answers of 31 December 2026 that the program says in words. Q12.4: which pieces are shown is one sentence.
// Q3.4: the Console is a record. Q4.4: a cap has both numbers and a turn one notation. Q10.5: a stretch of turns is checked with one press.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2SayTests() => new (string, Action)[]
    {
        (nameof(K2SayASentenceIsItsFilter), K2SayASentenceIsItsFilter), (nameof(K2SayALayerTakesThreePresses), K2SayALayerTakesThreePresses),
        (nameof(K2SayTheSentenceIsWhatTheViewsShow), K2SayTheSentenceIsWhatTheViewsShow), (nameof(K2SayAChosenWordOutlivesTheApply), K2SayAChosenWordOutlivesTheApply), (nameof(K2SayAWordKeepsItsPlace), K2SayAWordKeepsItsPlace), (nameof(K2SayPresetsAndStoredOnesStart), K2SayPresetsAndStoredOnesStart),
        (nameof(K2SayTheRestHasOneWord), K2SayTheRestHasOneWord),
        (nameof(K2SayTypedFilterWordsAreAskedAbout), K2SayTypedFilterWordsAreAskedAbout), (nameof(K2SayEnterSavesWhatItsButtonSaves), K2SayEnterSavesWhatItsButtonSaves),
        (nameof(K2SayAFilterIsOnByItsCondition), K2SayAFilterIsOnByItsCondition),
        (nameof(K2SayACapHasBothNumbers), K2SayACapHasBothNumbers), (nameof(K2SayTheFinderTakesEither), K2SayTheFinderTakesEither),
        (nameof(K2SayAScriptsNumberHasItsCell), K2SayAScriptsNumberHasItsCell), (nameof(K2SayATurnIsWrittenOneWay), K2SayATurnIsWrittenOneWay),
        (nameof(K2SayTheRecordIsInPlainWords), K2SayTheRecordIsInPlainWords),
        (nameof(K2SayANoticeStaysInTheRecord), K2SayANoticeStaysInTheRecord),
        (nameof(K2SayEveryNoticeOfAStepStays), K2SayEveryNoticeOfAStepStays),
        (nameof(K2SayUndoIsOnTheNewestStep), K2SayUndoIsOnTheNewestStep), (nameof(K2SayUndoTakesItsOwnStep), K2SayUndoTakesItsOwnStep),
        (nameof(K2SayARowActsInItsOwnSolve), K2SayARowActsInItsOwnSolve), (nameof(K2SayAFullTurnIsMadeAgain), K2SayAFullTurnIsMadeAgain),
        (nameof(K2SayATypedLineRunsOrSaysWhy), K2SayATypedLineRunsOrSaysWhy),
        (nameof(K2SayAStretchIsCheckedInTheMenusOrder), K2SayAStretchIsCheckedInTheMenusOrder),
        (nameof(K2SayAnEndedStretchSaysWhatIsMissing), K2SayAnEndedStretchSaysWhatIsMissing),
    };

    private const int K2SayWhich = FilterSentence.WhichWord, K2SayWhere = FilterSentence.WhereWord, K2SayAnd = FilterSentence.AndWord;

    // The host as it answers: the candidate is the filter that was asked for.
    private static K2P5Host K2SayHost(string state = "nothing")
    {
        var host = new K2P5Host { Answers = row => K2P5Answered(row == "filter.preview" ? "preview, sent" : row == "filter.apply" ? "apply, sent" : "preset, sent") };
        host.Makes = request => { JsonNode made = K2P5Real("prepared"); made["candidate"]!["rules"]![0]!["text"] = JsonNode.Parse(request)!["text"]!.GetValue<string>(); return (made.ToJsonString(), null); };
        host.Goes(state); return host;
    }

    // Never: a sentence that says another filter than the one that is counted or applied.
    private static void K2SayASentenceIsItsFilter()
    {
        foreach ((string text, string said) in new[]
        {
            ("all", "Show all pieces of every orbit anywhere"), ("O33 & unsolved & adjacent(C58)", "Show unsolved pieces of O33 near C58"),
            ("(O30 | O34) & orientation_wrong", "Show misoriented pieces of O30 or O34 anywhere"), ("O30 | O34", "Show all pieces of O30 or O34 anywhere"),
            ("layer(C58, L2)", "Show all pieces of every orbit in layer 2 around C58"), ("O05 & position_wrong & home_cell(C600)", "Show misplaced pieces of O05 at home on C600"),
            ("unsolved & cap_of(C1) & !protected & !cell(C7)", "Show unsolved pieces of every orbit in the cap of C1 and not protected and not on C7"),
            ("(O00 | O01 | O02 | O34) & solved", "Show solved pieces of 4 orbits anywhere"),
        })
        {
            FilterSentence read = FilterSentence.Read(text);
            Equal(read.Other, null, text + " is not read"); Equal(read.Text, text, "another filter than was read"); Equal(read.Said, said);
        }
        // The same conditions in another order are the same sentence.
        Equal(FilterSentence.Read("adjacent(C58) & unsolved & O33").Text, "O33 & unsolved & adjacent(C58)");
        // "And" binds first: this one is O30, or the unsolved ones of O34. The sentence does not say it, and neither the others.
        foreach (string text in new[] { "O30 | O34 & unsolved", "unsolved | solved", "!(O30 & solved)", "rank > 3", "O30 & O34", "home_layer(C58, L2)", "set(\"a & b\")", "O30 (frozen)", "unsolved; reference O30",
            "solved & !solved & !cell(C1) & !cell(C2) & !cell(C3) & !cell(C4)", "O35", "cell(C601)", "layer(C5)", "cell(C5, L1)" })
        {
            FilterSentence read = FilterSentence.Read(text); Equal((read.Other, read.Text), (text, text), "the sentence says a filter that it cannot say");
            Equal(read.With(K2SayWhich, new("solved")).Text, "solved", "a word chosen there does not start a new sentence");
        }
        // Each word by itself, and one "and" after the last, up to four.
        FilterSentence one = FilterSentence.All.With(K2SayWhich, new("unsolved")).Of(33, false).With(K2SayWhere, new("adjacent", 57)); Equal(one.Text, "O33 & unsolved & adjacent(C58)");
        for (int at = 0; at < 6; at++) one = one.With(K2SayAnd + at, new("cell", at, 0, true));
        Equal(one.More.Count, FilterSentence.MostAnds); Equal(one.With(K2SayAnd + 1, null).Word(K2SayAnd + 1), "not on C3", "another condition is taken away"); Equal(one.With(K2SayWhere, null).With(K2SayWhich, null).Word(K2SayWhere), "anywhere");
        Equal(one.Of(30, true).Word(FilterSentence.OrbitsWord), "O30 or O33"); Equal(one.Of(33, true).Word(FilterSentence.OrbitsWord), "every orbit"); Equal(one.Of(30, false).Word(FilterSentence.OrbitsWord), "O30");
    }

    // The first press opens the word. The second chooses, and the number comes by itself; the third applies.
    private static void K2SayALayerTakesThreePresses()
    {
        K2P5Host host = K2SayHost("saved"); var panel = new SolveFilter(); panel.Follow(host, 2);
        panel.SetCell("C3"); panel.Place(host, K2SayWhere, "layer", 1, false); Equal(panel.Sentence.Text, "O30 & layer(C3, L1)"); Equal(host.Prepared.Count, 1, "a chosen word is not counted at once");
        // Started anew it is one layer alone, by the row that a script has for it, and nothing is applied by itself.
        host = K2SayHost("saved"); panel = new SolveFilter(); panel.Follow(host, 2); panel.Anew(); Equal((panel.Sentence.Text, host.Sent.Count + host.Prepared.Count, panel.Now!.Filter!.Text), ("all", 0, "O30"), "a new sentence changes what shows");
        panel.SetCell("C3"); panel.Place(host, K2SayWhere, "layer", 1, false); Equal((host.Sent[0].Row, host.Sent[0].Args), ("structure.layer", """{"cell":2,"layer":1}""")); Equal(panel.Amount, "counting");
        host.Goes("staged"); host.State["layer"] = new JsonObject { ["predicate"] = K2P5Real("prepared")["candidate"]!["predicate"]!.DeepClone(), ["cell"] = 2, ["layer"] = 1 }; panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2);
        host.Goes("counted"); panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2);
        Equal((panel.Amount, panel.Sentence.Said), ("104 pieces", "Show all pieces of every orbit in layer 1 around C3")); Equal(host.Sent.Count, 2, "something is applied without a press"); Check(panel.Differs, "a sentence that is not applied passes for the applied one");
        // The same word again counts nothing twice, while it is counted and after.
        panel.Place(host, K2SayWhere, "layer", 1, false); Equal(host.Sent.Count, 2, "one word is counted twice");
        panel.Apply(host, panel.Applicable!); Equal(host.Sent[^1].Row, "filter.apply"); Equal(host.Sent.Count, 3, "a new layer takes more than three presses");
        // No cell, or none that there is: one sentence, and nothing is sent.
        panel = new SolveFilter(); host.Goes("nothing"); panel.Follow(host, 2); host.Sent.Clear(); panel.Place(host, K2SayWhere, "adjacent", 0, false); Equal(panel.Problem, SolveFilter.NoCell); Equal(panel.Sentence.Text, "all"); Equal(host.Sent.Count, 0);
    }

    // Never: the views show one filter and the sentence says another without a sign of it.
    private static void K2SayTheSentenceIsWhatTheViewsShow()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); Equal((panel.Sentence.Said, panel.Amount, panel.Differs), ("Show all pieces of O30 or O34 near C3", "104 pieces", false)); Equal(panel.Sign!.Value.More, panel.Sentence.Said, "the views' sign says it otherwise");
        (host.Answers, host.Makes) = (K2SayHost().Answers, K2SayHost().Makes); panel.Word(host, panel.Sentence.With(K2SayWhich, new("unsolved")));
        Equal((panel.Differs, panel.Amount, panel.NoStore), (true, "counting", "Apply this sentence first"), "a changed sentence passes for the applied one"); Equal(panel.NoSave, null, "a script saves what is applied");
        // The state changes meanwhile: the solver's words stay.
        host.Twist(); panel.Follow(host, 3); Equal(panel.Sentence.Word(K2SayWhich), "unsolved", "the solver's sentence is gone"); panel.Back(); Equal((panel.Sentence.Text, panel.Differs), ("(O30 | O34) & adjacent(C3)", false));
        // A count that could not start is started by one press. The word that the solver chose stands.
        (host, panel) = K2P5Counted(); host.Answers = _ => K2P5Answered("apply, sent"); panel.Apply(host, panel.Applicable!); int sent = host.Prepared.Count; panel.Word(host, panel.Sentence.With(K2SayWhich, new("solved")));
        Check(panel.Problem != null && host.Prepared.Count == sent && panel.Sentence.Word(K2SayWhich) == "solved", "a word chosen while a filter is applied is lost or sent"); host.Goes("applied"); panel.Received(K2P5Receipt("apply, ended")); panel.Follow(host, 2);
        // Undo and an applied filter change the sentence that the solver has not touched.
        (host, panel) = K2P5Applied(); host.Goes("saved"); panel.Follow(host, 2); Equal(panel.Sentence.Text, "O30", "the sentence is of the filter before"); host.Goes("nothing"); panel.Follow(host, 2); Equal((panel.Sentence.Text, panel.Amount), ("all", "177,120 pieces"));
        // A filter that the words do not say stands as an expression, and a word starts a new sentence.
        host.Goes("applied"); host.State["applied"]!["filter"]!["rules"]![0]!["text"] = "rank > 3"; panel.Follow(host, 2); Equal((panel.Sentence.Other, panel.Sentence.Said), ("rank > 3", "Show rank > 3")); Check(panel.NoConditions != null, "an expression is counted as words");
        host.State["applied"]!["filter"]!["rules"]![0]!["text"] = "O30"; host.State["applied"]!["filter"]!["held"] = 104; host.Number++; panel.Follow(host, 2); Equal(panel.Sentence.Other, "O30 (frozen)", "a frozen filter passes for the living one");
    }

    // Never: a word that was chosen while another sentence was on its way to the views passes for the applied one.
    private static void K2SayAChosenWordOutlivesTheApply()
    {
        (K2P5Host host, SolveFilter panel) = K2P5Counted(); string applied = panel.Sentence.Text; host.Answers = _ => K2P5Answered("apply, sent"); panel.Apply(host, panel.Applicable!); host.Makes = K2SayHost().Makes;
        panel.Word(host, panel.Sentence.With(K2SayWhich, new("solved"))); string own = panel.Sentence.Text; int counted = host.Prepared.Count;
        host.Goes("applied"); Check(panel.Received(K2P5Receipt("apply, ended")), "the receipt is not the panel's"); Equal((panel.Sentence.Text, panel.Differs), (own, true), "directly after the receipt"); panel.Follow(host, 2);
        Equal((panel.Sentence.Text, panel.Differs, panel.Amount, panel.NoStore, panel.Problem), (own, true, "not counted", "Apply this sentence first", null), "the new words pass for the applied ones");
        Equal(panel.Now!.Filter!.Text, applied); Equal(host.Prepared.Count, counted); host.Answers = K2SayHost().Answers; Check(panel.Repeats, "it cannot be counted"); panel.Again(host); Check(host.Prepared.Count == counted + 1 && host.Prepared[^1].Contains("solved", StringComparison.Ordinal), "the count is of other words");
        // The word that was taken back meanwhile is the applied sentence again, and an apply that failed leaves the solver's words.
        (host, panel) = K2P5Counted(); host.Answers = _ => K2P5Answered("apply, sent"); panel.Apply(host, panel.Applicable!); FilterSentence was = panel.Sentence; panel.Word(host, was.With(K2SayWhich, new("solved"))); panel.Word(host, was);
        host.Goes("applied"); panel.Received(K2P5Receipt("apply, ended")); panel.Follow(host, 2); Equal((panel.Sentence.Text, panel.Differs), (applied, false), "the applied sentence passes for another one");
    }

    // Nothing moves under the pointer: a word stays where the solver put it, once it is counted and once it is applied.
    private static void K2SayAWordKeepsItsPlace()
    {
        K2P5Host host = K2SayHost(); var panel = new SolveFilter(); panel.Follow(host, 2);
        foreach (FilterCondition word in new FilterCondition[] { new("unsolved"), new("adjacent", 2) })
        {
            panel.Anew(); panel.Word(host, panel.Sentence.With(K2SayAnd, word)); Check(panel.AskedText != null, "it is not counted");
            Equal((panel.Sentence.At(K2SayWhich), panel.Sentence.At(K2SayWhere), panel.Sentence.At(K2SayAnd)), ((FilterCondition?)null, (FilterCondition?)null, (FilterCondition?)word), "the word went to another place with its own count");
            panel.Received(K2P5Receipt("preview, ended"));
        }
        // The same filter in another order of its words is applied: neither the place nor the sign says that it is another one.
        (host, panel) = K2P5Applied(); FilterSentence other = FilterSentence.All.Of(30, true).Of(34, true).With(K2SayAnd, new("adjacent", 2)); Check(other.Is(panel.Sentence) && !other.Is(panel.Sentence.Of(33, false)), "two orders are two filters");
        host.Answers = K2SayHost().Answers; host.Makes = K2SayHost().Makes; panel.Word(host, other); Check(!panel.Differs, "the applied filter passes for another one");
    }

    // The presets stay as one-press starts; a stored sentence is one press away. A script's row counts it and leaves Apply to the solver.
    private static void K2SayPresetsAndStoredOnesStart()
    {
        foreach ((string preset, string text) in new[] { ("orbit", "O30"), ("unsolved-in-orbit", "O30 & unsolved"), ("orientation-wrong-in-orbit", "O30 & orientation_wrong") })
        {
            var on = new K2P5Host(); var start = new SolveFilter(); on.Goes("saved"); start.Follow(on, 2); Check(start.Now!.Presets.Contains(preset), preset + " is gone"); on.Answers = row => K2P5Answered(row == "filter.preview" ? "preview, sent" : "preset, sent");
            Equal(start.NoPreset, null, "the applied sentence names one orbit"); start.Preset(on, preset); Equal((on.Sent.Count, on.Sent[0].Row), (1, "filter.preset"));
            on.Goes("staged"); on.State["draft"]!["rules"]![0]!["text"] = text; start.Received(K2P5Receipt("preset, ended")); start.Follow(on, 2); Equal((start.Sentence.Text, on.Sent[^1].Row), (text, "filter.preview"), "a preset starts another sentence");
        }
        K2P5Host host = null!; SolveFilter panel = null!;
        void Loaded(Action<string> load)
        {
            host = new K2P5Host(); panel = new SolveFilter(); host.Goes("saved"); panel.Follow(host, 2); host.Answers = row => K2P5Answered(row == "filter.preview" ? "preview, sent" : row == "filter.apply" ? "apply, sent" : "preset, sent");
            load("near three"); host.Goes("staged"); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2);
            host.Goes("preset, counted"); panel.Received(K2P5Receipt("preview, ended")); for (int i = 0; i < 3; i++) panel.Follow(host, 2);
        }
        Loaded(name => panel.Load(host, name)); Sequence(host.Sent.Select(one => one.Row), new[] { "filter.load", "filter.preview" }, "a script's row applies by itself"); Check(panel.Applicable != null, "Apply is not the solver's own press");
        Loaded(name => panel.Show(host, name)); Sequence(host.Sent.Select(one => one.Row), new[] { "filter.load", "filter.preview", "filter.apply" }, "a stored sentence takes more than one press, or is applied twice");
        // One that is not there is refused, and nothing is applied afterwards.
        host = new K2P5Host(); panel = new SolveFilter(); host.Goes("saved"); panel.Follow(host, 2); panel.Show(host, "none"); Check(panel.Problem != null, "it says nothing"); for (int i = 0; i < 3; i++) panel.Follow(host, 2); Equal(host.Sent.Count, 0);
        // The panel, which needs the shell: it has the presets of the host and presses the stored ones by this way, and the two rows stay.
        string shown = Repo(K2P5Project + "D02/ShellFilter.cs"), rows = Repo(K2P5Project + "ShellAdapters.Filters.cs");
        Check(shown.Contains("_filter.Preset(host, preset)", StringComparison.Ordinal) && shown.Contains("_filter.Show(host, name)", StringComparison.Ordinal), "the panel starts otherwise"); Check(rows.Contains("_filter.Load(host, argument!)", StringComparison.Ordinal) && !rows.Contains("_filter.Show(", StringComparison.Ordinal), "a script's row applies");
    }

    // One word for each way in the whole window, and the row takes the words that scripts have used before.
    private static void K2SayTheRestHasOneWord()
    {
        Appearance look = SettingsLook(); Sequence(FilterRest.Says, new[] { "full", "faint", "hidden" });
        foreach ((string said, string word) in FilterRest.Says.Zip(FilterRest.Words))
        {
            FilterRest.Set(look, "hidden"); FilterRest.Set(look, "full"); Equal(FilterRest.Why(said) ?? FilterRest.Why(word), null); FilterRest.Set(look, said); Equal((FilterRest.Said(look), FilterRest.Word(look)), (said, word));
            FilterRest.Set(look, said == "full" ? "hidden" : "full"); Check(FilterRest.Set(look, word) && FilterRest.Said(look) == said, "a script's word is not taken: " + word);
        }
        string window = Repo(K2P5Project + "ShellAdapters.Filters.cs") + Repo(K2P5Project + "D02/ShellFilter.cs"); Check(!window.Contains("FilterRest.Word(", StringComparison.Ordinal), "the window says the file's word");
        // A piece that the filter hides shows as soon as the finder selected it by its name.
        (_, SolveFilter panel) = K2P5Applied(); FilterPicture picture = panel.PictureAt(2)!; int hidden = Array.IndexOf(picture.Outside, true); Check(FilterPicture.Among(null, picture, null)![hidden] && !FilterPicture.Among(null, picture, null, hidden)![hidden], "a hidden piece stays hidden after it was found");
    }

    // Never: a close or another solve takes an expression or a name that was typed and that nothing has, without a question of just these words.
    private static void K2SayTypedFilterWordsAreAskedAbout()
    {
        const string expression = "Focus layer: a typed expression that is not counted", name = "Focus layer: a typed name that is not saved";
        K2P5Host host = K2SayHost("saved"); var panel = new SolveFilter(); panel.Follow(host, 2);
        void Lost(string what, params (string, string)[] typed) => Sequence(panel.Unentered, typed, what);
        Lost("nothing is typed"); panel.SetText("  "); panel.SetName(" "); Lost("blanks are words"); panel.SetText("rank > 3"); panel.SetName("Near"); Lost("typed", (expression, "rank > 3"), (name, "Near"));
        // The host has the expression once Enter counted it. A text that it does not take, or whose count did not come, is still only typed.
        panel.CountText(host); Lost("counted", (name, "Near")); panel.SetText("rank > 4"); Lost("typed on", (expression, "rank > 4"), (name, "Near")); panel.SetText("rank > 3 "); Lost("typed back", (name, "Near"));
        var makes = host.Makes; host.Makes = _ => (null, "no such word"); panel.SetText("rnak"); panel.CountText(host); Check(panel.Problem != null, "it says nothing"); Lost("refused", (expression, "rnak"), (name, "Near"));
        host.Makes = makes; panel.SetText("rank > 5"); panel.CountText(host); Lost("on its way", (name, "Near")); for (int i = 0; i < 200; i++) { host.Now += 100; panel.Follow(host, 2); } Check(!panel.Busy && panel.Problem != null, "it waits for ever"); Lost("its count did not come", (expression, "rank > 5"), (name, "Near"));
        // The applied filter's own text in the field is nobody's typing.
        panel.Edit(); Equal(panel.Text, "O30"); Lost("the applied filter's text", (name, "Near")); panel.SetText("O30 & solved"); Lost("changed", (expression, "O30 & solved"), (name, "Near")); panel.SetText("");
        // A name is typed until the session has the filter under it: not while it asks whether another one goes, and not after a refusal.
        (host, panel) = K2P5Applied(); panel.SetName(" Near "); host.Answers = _ => new SentCall(SentState.NotSent, Why: "busy"); panel.Store(host); Lost("refused", (name, " Near "));
        host.Answers = _ => K2P5Answered("save, sent"); panel.Store(host); Lost("on its way", (name, " Near ")); panel.Received(K2P5Receipt("save, ended")); Equal(panel.Done, "Saved as Near."); Lost("saved"); panel.SetName("Near 2"); Lost("another name", (name, "Near 2"));
        // The words go with their solve, and along where the host left it by itself and nobody was asked.
        panel.SetText("rank > 3"); (string, string) typed = panel.Typed; panel.Forget(); Equal((panel.Text, panel.Name), ("", "")); Lost("another solve"); panel.Type(typed); Equal((panel.Text, panel.Name), ("rank > 3", "Near 2"), "nobody said that they go"); Lost("they went along", (expression, "rank > 3"), (name, "Near 2"));
        // Another solve and the close of the window ask about the text that stood, and about a changed one once more.
        Loss[] Losses() => panel.Unentered.Select(one => new Loss(one.Name, Of: one.Of)).ToArray();
        var window = new K2P2Window(); window.Life.Drops = Losses; Equal(window.Asks(SessionLifecycle.New, SessionLifecycle.Standard).End, SolveEnd.Asked); Sequence(window.Life.Question!.Drops, Losses()); Check(window.Life.Question.Lines.Contains(expression) && window.Life.Question.Lines.Contains(name), "the question does not name them");
        panel.SetText("rank > 4"); Equal((window.Yes(SessionLifecycle.New).End, window.Host.Rows.Count), (SolveEnd.Asked, 0), "a changed text is lost"); Equal(window.Yes(SessionLifecycle.New).End, SolveEnd.Switched);
        var docs = new K2P3Host(); Equal(docs.Leaves(Losses()), expression + " | " + name); panel.SetName("Near 3"); Equal(docs.Decides(Losses()), expression + " | " + name, "the close loses it"); Equal(docs.Decides(Losses()), "", "the close asks for ever");
        // A reset names no typed word, since they stay; so does a solve that the host left. Only a switch that asked takes them.
        (K2P2Host solves, SessionLifecycle life) = K2P2Open(); var stay = new List<bool>(); life.Drops = Losses; life.Changed = () => stay.Add(life.Unasked);
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Reset }) { life.Run(row, null, UserEvent.Key("Enter")); Equal(life.Question!.Lines.Contains(expression), row == SessionLifecycle.New, row); Equal(life.Run(row, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Switched, row); }
        solves.Opens(@"C:\solves\before", "sb"); Check(life.Follows(solves.Receipts(), out _), "the opening is not followed"); Sequence(stay, new[] { false, true, true }, "words that no question named are gone");
        // The window, which needs the shell: both questions have the one list, the field's text is the model's, and a solve that the host left hands it on.
        Check(Repo(K2P5Project + "ShellAdapters.Services.cs").Contains("Draft.Unentered.Concat(Record.Unsaved).Concat(Filters.Unentered).Select(", StringComparison.Ordinal), "the close is silent about them");
        Check(Repo(K2P5Project + "ShellAdapters.Filters.cs").Contains("Unentered => _filter.Unentered;", StringComparison.Ordinal) && Repo(K2P5Project + "D02/ShellFilter.cs").Contains("_name.TextChanged += _filter.SetName;", StringComparison.Ordinal), "the list is of something else");
        K2P4InOrder(Repo(K2P5Project + "ShellAdapters.Lifecycle.cs"), "the switch", "var filter = lifecycle.Unasked ? ShellAdapters.Filters.Typed", "Clear(seat, lifecycle);", "seat.Switched(lifecycle.Open.EngineRevision);", "ShellAdapters.Filters.Type(filter);");
    }

    // Never: Enter in the name's field does what the button beside it refuses.
    private static void K2SayEnterSavesWhatItsButtonSaves()
    {
        static (K2P5Host, SolveFilter) At(string state)
        {
            K2P5Host at = K2SayHost(state); var of = new SolveFilter(); of.Follow(at, 2); return (at, of);
        }
        // A script asks for another filter while one is applied: from its press to the solver's Apply, the views do not show what the script asked for.
        (K2P5Host host, SolveFilter panel) = K2P5Applied(); (host.Answers, host.Makes) = (K2SayHost().Answers, K2SayHost().Makes); host.State["saved"] = K2P5Real("saved")["saved"]!.DeepClone(); host.Number++; panel.Follow(host, 2); panel.SetName("Mine");
        void Refuses(string when, string? why = null)
        {
            string? not = panel.NoStore; int sent = host.Sent.Count; Check(not is { Length: > 0 }, when + ": the button is on"); if (why != null) Equal(not, why, when);
            panel.Store(host); Equal((host.Sent.Count, panel.Problem), (sent, not), when + ": Enter saves the filter before, or says something else than the button");
        }
        Equal(panel.NoStore, null); panel.Load(host, "near three"); Check(panel.Busy, "it is not staged"); Refuses("staged"); JsonNode applied = host.State["applied"]!.DeepClone();
        host.Goes("staged"); host.State["applied"] = applied.DeepClone(); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2); Refuses("counting", "Apply this sentence first");
        host.Goes("preset, counted"); host.State["applied"] = applied.DeepClone(); panel.Received(K2P5Receipt("preview, ended")); panel.Follow(host, 2); Check(panel.Applicable != null, "it is not counted: " + panel.Problem); Refuses("counted", "Apply this sentence first");
        // What was refused while something was on its way is not said on once that has ended.
        (host, panel) = K2P5Applied(); host.Answers = K2SayHost().Answers; panel.SetName("Mine"); panel.CountConditions(host); Refuses("the applied sentence is counted once more"); host.Goes("applied"); panel.Received(K2P5Receipt("preview, ended")); Equal((panel.Problem, panel.NoStore), (null, null), "an old refusal stands");
        // In every state the two are one: nothing goes where the button is off, and it goes where that is on.
        foreach (string state in new[] { "nothing", "saved", "applied", "twisted", "jumble on" })
        {
            (host, panel) = At(state); panel.SetName("Mine"); bool on = panel.NoStore == null; Equal(on, state is "saved" or "applied" or "twisted", state); if (!on) { Refuses(state); continue; }
            host.Number++; Equal(panel.NoStore, null); host.Between = () => host.Number++; panel.Follow(host, 2, true); host.Between = null; Refuses(state + ", overtaken"); panel.Follow(host, 2, true); panel.SetName(" "); panel.Store(host); Equal((panel.Problem, host.Sent.Count), ("Type a name first", 0), state);
            panel.SetName("Mine"); host.Answers = _ => K2P5Answered("save, sent"); panel.Store(host); Equal((host.Sent.Count, host.Sent[^1].Row), (1, "filter.save"), state); Check(host.Sent[^1].Args.StartsWith("{\"name\":\"Mine\",", StringComparison.Ordinal), host.Sent[^1].Args); Refuses(state + ", saving");
        }
        panel = new SolveFilter(); host = K2SayHost(); Refuses("no solve");
        // The panel: the button, Enter and the button's reason are this one question, and the fields' other Enters ask by the model before they send.
        string shown = Repo(K2P5Project + "D02/ShellFilter.cs"); foreach (string way in new[] { "_save.Pressed += Save;", "_name.TextSubmitted += _ => Save();", "private void Save() => _press(_filter.Store);", "Can(_save, _filter.NoStore,", "_text.TextSubmitted += _ => _press(_filter.CountText);" }) Check(shown.Contains(way, StringComparison.Ordinal), "another way: " + way);
        Equal(Regex.Matches(shown + Read("app/Chrome/Ui/FilterSentenceView.cs"), "TextSubmitted").Count, 3, "a field has an Enter that nobody looked at");
    }

    // Never: a filter with a condition counts as none because it leaves nothing out at this moment, and the next turn hides pieces without a sign.
    private static void K2SayAFilterIsOnByItsCondition()
    {
        const string on = "Focus layer on", whole = "Focus layer on: every piece matches now";
        var host = new K2P5Host(); var panel = new SolveFilter(); ulong revision = 2;
        // The host after a step: the filter with this text is applied, and leaves so many pieces out.
        void Is(string text, int left, string opening = "o4", bool drawn = true)
        {
            host.Goes("applied"); host.Shows = opening; host.State["opening"] = opening; host.State["applied"]!["filter"]!["rules"]![0]!["text"] = text; JsonNode shown = host.State["applied"]!["shown"]!;
            (shown["work"]!["pieces"], shown["left_out"]!["pieces"]) = (SolveFilter.PieceCount - left, left); host.Bytes = _ => Enumerable.Range(0, SolveFilter.PieceCount).Select(piece => (byte)(piece < left ? 0 : 1)).ToArray();
            (host.NoPicture, host.Assigned) = (!drawn, ++revision); for (int i = 0; i < 4; i++) panel.Follow(host, revision);
        }
        void Says(string when, string? band) { Equal(panel.Sign?.Text, band, when); Equal(StateBand.Filter(panel.Sign)?.Words, band, when + ": the band"); Equal(panel.NoEverything, band == null ? "Every piece shows" : null, when + ": Show everything"); }
        Is("solved", 0); Says("a solved puzzle", whole); Equal((panel.Sign!.Value.Token, panel.Sign.Value.More), ("lamp.active", "Show solved pieces of every orbit anywhere"));
        // A turn, an undo of it, and a turn whose count is not there yet.
        Is("solved", 104); Says("after a turn", on); Is("solved", 0); Says("after an undo", whole); host.Twist(); panel.Follow(host, revision); Says("a turn that is being counted", "Focus layer: earlier state");
        // The solve is opened again, and its filter with it: before its first picture and after that.
        panel.Forget(); Says("no solve", null); Is("solved", 0, "o5", false); Says("opened again", "Focus layer: counting"); Is("solved", 0, "o5"); Says("opened again, drawn", whole);
        // A piece that is left out and only marked shows as well. That is no match.
        Is("solved", 1); host.Bytes = _ => Enumerable.Range(0, SolveFilter.PieceCount).Select(piece => piece == 0 ? FilterPicture.Selected : (byte)1).ToArray(); host.Number++; panel.Follow(host, revision); Check(!panel.PictureAt(revision)!.Outside.Contains(true), "the selected piece is hidden"); Says("one is kept", on);
        // One press puts it off. Every piece without a condition is no filter, before its picture and after it.
        host.Sent.Clear(); (host.Answers, host.Makes) = (K2SayHost().Answers, K2SayHost().Makes); panel.Everything(host); Equal(host.Sent.Count, 1, "Show everything does nothing"); Is("all", 0, drawn: false); Says("everything, not drawn", null); Is("all", 0); Says("everything", null); host.Goes("nothing"); panel.Follow(host, revision); Says("nothing is applied", null);
    }

    // Q4.4: the cell and the script's number stand side by side where a cap is named.
    private static void K2SayACapHasBothNumbers()
    {
        ReadoutSlot slot = new CapReadout(57, Numeral.Of(1), Numeral.Of(2), Numeral.Of(3), Numeral.Of(4), Numeral.Of(5), Numeral.Of(0)).Slots("seams")[0];
        Equal((slot.Label, slot.Shown, slot.Unit), ("cap", "C58", "57"), "Local's border"); Equal(CapNotes.InScript(57), " · 57 in a script");
        // The controls, which need a window: each writes the number by the one rule.
        Check(Read("app/Chrome/Ui/JumbleSurface.cs").Contains("both.AddChild(shown); both.AddChild(Script(cap, t));", StringComparison.Ordinal), "the named cap's facts have one number"); Check(Read("app/Chrome/Ui/CapPromptOverlay.cs").Contains("line.AddChild(JumbleSurface.Script(row.Cap, t));", StringComparison.Ordinal), "the prompt's rows have one number");
        Check(Read("app/Chrome/Ui/JumbleSurface.cs").Contains(", State) + CapNotes.InScript(cap)", StringComparison.Ordinal) && Read("app/Chrome/Ui/CapMapControl.cs").Contains("{CapNotes.InScript(cap)}", StringComparison.Ordinal), "the cap map has one number");
    }

    // Never: a number is taken for one of two caps without a word.
    private static void K2SayTheFinderTakesEither()
    {
        for (int cap = 0; cap < CapLayout.Caps; cap++) { Equal(CapNotes.Find(CapNaming.Cell(cap)), (cap, null)); (int? read, string? said) = CapNotes.Find(CapNotes.Number(cap)); Equal(read, cap); Equal(said == null, cap == 0, "a number that could be two caps"); }
        Equal(CapNotes.Find("57"), (57, "57 in a script is C58, not C57")); Equal(CapNotes.Find("600"), (599, null), "it is only a cell"); Equal(CapNotes.Find(" c58 "), (57, null));
        foreach (string no in new[] { "", " ", "601", "057", "00", "-1", "5 7", "C0", "C601", "57x", "\u0665", "1000", "O30.C1.abc" }) Equal(CapNotes.Find(no), (null, null), no);
        // The prompt that names a cap: both are in the list, in the caps' order and none is put forward; Enter names the one that it said.
        CapMapModel map = Rim("wj-ia-300"); var prompt = new CapPrompt(() => map, cap => CapNaming.Refusal(cap, true, null)); prompt.Type("57");
        Sequence(prompt.Rows.Select(row => row.Cap), new[] { 56, 57 }.Concat(Enumerable.Range(569, 10))); Equal((prompt.Highlighted, prompt.Reads), (null, "57 in a script is C58, not C57")); Equal(prompt.Accept(), 57);
        prompt.Type("C57"); Equal((prompt.Reads, prompt.Accept()), (null, 56)); prompt.Type("0"); Sequence(prompt.Rows.Select(row => row.Cap), new[] { 0 }); Equal(prompt.Accept(), 0); prompt.Type("601"); Equal((prompt.Accept(), prompt.Said), (null, CapNotes.None));
        // The field that finds a piece or a place goes to the place in the middle of the cap's cell, and says which cap it read.
        foreach ((string typed, string said) in new[] { ("57", "57 in a script is C58, not C57"), ("C58", "C58, 57 in a script"), ("c58:global", "C58, 57 in a script") })
        {
            var find = new SolveFind(); find.Take(K2FindReceipt(1)); find.Ask(typed); string? asked = null;
            (string Text, bool Refused)? told = find.Step((request, at) => { asked = request.Json; return new SolveTold<Tuple<Found?>>(at, new(new Found("position", 1, "@C58.0", [57], [57], 57, 1))); }, (_, _) => true);
            Check(asked!.Contains("\"@C58.0\"", StringComparison.Ordinal), "it asks for another place: " + asked); Equal(told, (said + ": its own piece stands there", false));
        }
        var other = new SolveFind(); other.Take(K2FindReceipt(1)); other.Ask("O30.C1.abc"); string? name = null; other.Step((request, at) => { name = request.Json; return new SolveTold<Tuple<Found?>>(at, new(null)); }, (_, _) => true); Check(name!.Contains("\"O30.C1.abc\"", StringComparison.Ordinal), "a piece's name is asked otherwise");
    }

    // A line of a script that names a cap by its number has the cell beside it, and no other line has a note.
    private static void K2SayAScriptsNumberHasItsCell()
    {
        foreach ((string line, string? note) in new (string, string?)[]
        {
            ("    let rows = covers_at(57);", "C58"), ("read_snapshot<record { cap: Nat }>(\"straddlers\", 57)", "C58"), ("let cap = 57;", "C58"), ("record { cap = 57, item = 2 }", "C58"), ("repair_list_at(57), repair_list_at(0)", "C58  C1"),
            ("let w = menu[150:1, 91:50, 150:1];", "C151(ad)(bc)  C92(0ca) 120°"), ("covers_at(57); covers_at(57);", "C58"), ("layer_predicate(57, 2)", "C58"), ("menu[0:1, 1:1, 2:1, 3:1, 4:1]", "C1(ad)(bc)  C2(ad)(bc)  C3(ad)(bc)  C4(ad)(bc) …"),
            ("let n = 57;", null), ("covers_at(600)", null), ("# covers_at(57)", null), ("say(\"cap 57\");", null), ("word[+57, -58]", null), ("(\"positions\", 57)", null), ("fn f(cap: Nat) -> Nat {", null), ("covers_at(cap)", null), ("", null),
        }) Equal(CapNotes.Of(line), note, line);
        // Never: the note gets into the text. It is drawn over it, when the text is drawn.
        string drawn = Read("app/Chrome/Ui/CapNoteLines.cs"), editor = Repo(K2P5Project + "Editor/EditorPanel.cs"); Check(!Regex.IsMatch(drawn, @"code\.(Text|SetLine|Insert)"), "the note is written into the script"); Check(editor.Contains("_mark.Draw += () => CapNoteLines.Draw(_code, _mark);", StringComparison.Ordinal), "the editor has no notes");
    }

    // One turn has one notation in the window: in the kept checks, a word, the history, Local's line and the repair list.
    private static void K2SayATurnIsWrittenOneWay()
    {
        const string turn = "C92(0ca) 120°"; Equal(PinnedMenu.Turn(91, 50), turn); Equal(KeptChecks.Glyph(91, 50), turn); Equal(new Letter(91, 50).ToString(), turn); Equal(new Letter(91, 50).Typed(), "C92:50"); Equal(JumbleTurnRow.Parse(new Letter(91, 50).Typed(), null), (91, 50, null), "the written argument is not read again");
        var slice = new CutSlice(); while (slice.Item != 50) slice.StepItem(1); Check(slice.Line(91, false).Contains("Menu item 50, " + turn, StringComparison.Ordinal), slice.Line(91, false)); slice.Press(91, .4); slice.Release(); Check(slice.Line(91, false).EndsWith("named: " + turn, StringComparison.Ordinal), slice.Line(91, false));
        slice.Check(300, 1, 0); Check(slice.Line(91, false, true, 1000).EndsWith("checking " + turn, StringComparison.Ordinal), slice.Line(91, false, true, 1000)); Check(CutSlice.NoState(91, 50).StartsWith(turn, StringComparison.Ordinal), "the refusal writes it otherwise");
        foreach (string file in new[] { "JumbleViews.cs", "SeatKeysLive.cs", "TwistChecks.cs", "Boundary.cs" }) Check(!Regex.IsMatch(Read("app/Chrome/Model/" + file), "\"[^\"]*[Tt]wist \\{"), file + " writes a turn by its number alone");
    }

    // Q3.4: a row of the record says what happened in the words of the window, whether it worked, and why not.
    private static void K2SayTheRecordIsInPlainWords()
    {
        CommandRegistry rows = K2KeysRegistry();
        foreach ((string line, string? said, string what, bool? worked, bool again) in new (string, string?, string, bool?, bool)[]
        {
            ("jumble.twist.menu(\"C92:50\");", null, "Apply menu twist: C92(0ca) 120°", true, true),
            ("twist.apply(\"C92:50\");", null, K2P1Label("twist.apply") + ": C92(0ca) 120°", true, true),
            ("session.undo();", "Ctrl+Z · Undo · 1 step back", "Undo. 1 step back", true, true),
            ("session.undo();", "Ctrl+Z · Undo", "Undo", true, true),
            ("session.undo();", "session.undo(); · 1 step back", "Undo. 1 step back", true, true),
            ("operation.preview.commit(\"7\");", null, "Preview and commit own macro", true, false), ("operation.execute(\"4294967299\");", null, "Execute", true, false),
            ("operation.preview.cancel(\"7\");", null, "Cancel preview", true, false),
            // A drag's row, whose "Again" could only say that it needs an argument.
            ("work.layout.set();", null, rows.Commands["work.layout.set"].Label, true, false), ("work.layout.set(\"preview:3\");", null, rows.Commands["work.layout.set"].Label + ": preview:3", true, false),
            ("> frobnicate(3)", "There is no command frobnicate", "frobnicate(3) did not run: There is no command frobnicate", false, false),
            ("Theme: Graphite → Paper", null, "Theme: Graphite → Paper", null, false),
            ("x Undo: there is nothing to undo", null, "Undo did not work: there is nothing to undo", false, false),
            ("x Ctrl+Z · Undo · there is nothing to undo", null, "Undo did not work: there is nothing to undo", false, false),
            ("x The file is gone: a.6cs", null, "The file is gone: a.6cs", false, false),
            ("- Focus mode on", null, "Focus mode on", null, false),
            ("~ " + CommitPaths.TypedNeverCommits, null, CommitPaths.TypedNeverCommits, false, false),
            ("! it stopped", null, "it stopped", false, false),
        })
        {
            RecordRow row = ConsoleRecord.Of(line, said, rows); Equal((row.What, row.Worked, row.Again != null), (what, worked, again), line);
            Equal(row.Form, line.StartsWith("> ", StringComparison.Ordinal) ? line[2..] : worked == true ? line : null, "the .6cs form of " + line);
        }
        RecordRow turn = ConsoleRecord.Of("jumble.twist.menu(\"C92:50\");", null, rows); Equal(turn.Again, new TypedCall("jumble.twist.menu", "C92:50"), "it would do another turn again");
        // A press on Again never ends in the news that this window does not do it.
        foreach (string row in Instead.Rows.Where(row => row != FullTurn.Row && rows.Commands.ContainsKey(row))) Equal(ConsoleRecord.Of(ConsoleRows.Write(ConsoleKind.Echo, CallLine.Echo(row, null)), null, rows).Again, null, row);
        foreach (string row in rows.Commands.Keys.Where(ResearchDesk.IsPathRow)) Equal(ConsoleRecord.Of(ConsoleRows.Write(ConsoleKind.Echo, CallLine.Echo(row, "a")), null, rows).Again, null, "a hidden path is asked for again: " + row);
    }

    // Q3.4: whatever the frame showed for a moment stands in the record afterwards, once, with its time, and the record stays bounded.
    private static void K2SayANoticeStaysInTheRecord()
    {
        string now = "10:00:00"; var record = new FeedbackModel { Clock = () => now }; var notices = new NoticeRecord(record); int changed = 0; record.Changed += () => changed++;
        void Say(string text, bool warns) { notices.Said(text, warns); notices.Step(); }
        for (int step = 0; step < 100; step++) notices.Step(); Equal((record.Logged, changed), (0L, 0), "a step with nothing said does something");
        Say("Focus mode on", false); Sequence(record.Console, new[] { "- Focus mode on" }); Equal(record.Beside(0), ("10:00:00", null));
        for (int step = 0; step < 100; step++) notices.Step(); Equal((record.Logged, changed), (1L, 1), "a notice that still shows is told again");
        // News of the command that has just run is on its row; a refusal has a row of its own; and what is logged already is not told twice.
        now = "10:00:05"; record.Log("> frobnicate(3)"); record.Notice("There is no command frobnicate", false, 1); Equal((record.Logged, record.Beside(1).Said), (2L, "There is no command frobnicate"), "a line that ran nothing has two rows");
        notices.Step(); record.Log("session.undo();"); Say("Ctrl+Z · Undo · 1 step back", false); Equal((record.Logged, record.Beside(2)), (3L, ("10:00:05", "Ctrl+Z · Undo · 1 step back")));
        Say("Undo: there is nothing to undo", true); Equal((record.Logged, record.Console[^1]), (4L, "x Undo: there is nothing to undo"), "the notice went to an older command");
        record.Log("! it stopped"); Say("it stopped", true); Equal(record.Logged, 5L, "one thing has two rows");
        // The same words a second later are another thing; many times in one second, as in a drag, they are one row.
        for (int said = 5; said < 60; said++) Say("Local hidden", false); Equal(record.Logged, 6L); now = "10:00:06"; Say("Local hidden", false); Equal(record.Logged, 7L);
        for (int said = 61; said < 1200; said++) Say("notice " + said, false); Equal((record.Console.Count, record.Console[^1], record.Beside(FeedbackModel.ConsoleKept - 1).Time), (FeedbackModel.ConsoleKept, "- notice 1199", "10:00:06"));
    }

    // Q3.4: of several notices in one step none is lost, whatever the last one says.
    private static void K2SayEveryNoticeOfAStepStays()
    {
        var record = new FeedbackModel(); var notices = new NoticeRecord(record);
        notices.Said("Local hidden", false); notices.Said("The file is gone: a.6cs", true); notices.Said("Focus mode on", false); notices.Step();
        Sequence(record.Console, new[] { "- Local hidden", "x The file is gone: a.6cs", "- Focus mode on" });
        // A row says it and is echoed; the notice of its key says it again, cut to a line. That is one row, with all of the words.
        const string all = "Undo: 1 step back, and the two views show the state before it as it was then, whole"; string key = KeyNotice.Line("Ctrl+Z", "Undo", null, all); Check(key.EndsWith("…", StringComparison.Ordinal), key);
        notices.Said(all, false); record.Log("session.undo();"); notices.Said(key, false); notices.Step(); Equal((record.Logged, record.Beside(3).Said), (4L, all));
        // Two commands of one step: each notice goes to its own line or has a row, and to no other command's.
        record.Log("session.undo();"); notices.Said("1 step back", false); record.Log("camera.center();"); notices.Said("Global: in the middle", false); notices.Step();
        Check(record.Beside(5).Said is null or "Global: in the middle" && record.Beside(4).Said is null or "1 step back", "a command has the news of another one");
        foreach (string news in new[] { "1 step back", "Global: in the middle" }) Equal(Enumerable.Range(4, record.Console.Count - 4).Count(at => record.Beside(at).Said == news || record.Console[at] == "- " + news), 1, news);
        long rest = record.Logged; for (int step = 0; step < 100; step++) notices.Step(); Equal(record.Logged, rest, "it works at rest");
    }

    // The Console as the shell joins it: what goes to the rows of the window, to the turn, and to the solver.
    private static (RecordActs Acts, List<string> Did) K2SayActs(SessionFeed feed, Func<string?>? settle = null, Action? ran = null)
    {
        var did = new List<string>();
        return (new RecordActs(feed.Console, K2KeysRegistry(), settle ?? (() => null), (row, argument, asked) => { did.Add($"{asked.Kind}: {row}({argument})"); ran?.Invoke(); },
            (receipt, asked) => did.Add($"{asked.Kind}: turn {receipt.Args}"), did.Add), did);
    }
    private static readonly UserEvent K2SayPress = UserEvent.Click("record");
    private static TypedCall? K2SayAgain(SessionFeed feed, int at) => ConsoleRecord.Of(feed.Console, at, K2KeysRegistry()).Again;

    // Never: a press on a row of one solve that turns, undoes or unlocks something in another one.
    private static void K2SayARowActsInItsOwnSolve()
    {
        SessionFeed feed = K2P1Feed(); var first = new K2P1Session(); feed.Take(first.Open()); feed.Take(first.Twist(3, 5)); feed.Take(first.Undo()); feed.Take(first.Redo()); feed.Take(first.Did("protection.orbit.set", null, args: new { orbits = new[] { 0 } }));
        FeedbackModel record = feed.Console; int rows = record.Console.Count; Equal(rows, 4); (RecordActs acts, List<string> did) = K2SayActs(feed);
        for (int at = 0; at < rows; at++) { Check(K2SayAgain(feed, at) != null, "no Again in the solve itself: " + record.Console[at]); acts.Again(at + 1, K2SayPress); }
        Equal((did.Count, did[0]), (4, "click: jumble.twist.menu(C4:5)")); long newest = record.Undoable; Equal(newest, 3L);
        // Another solve, the first one opened again, and none at all: no older row has a button, and a press that was made before it was drawn again does nothing.
        K2P1Session second = first.Next("s2");
        foreach (Action goes in new Action[] { () => feed.Take(second.Open()), () => feed.Take(second.Next("s1").Open()), feed.End })
        {
            int drawn = record.Openings; goes(); Equal(record.Openings, drawn + 1, "the panel is not told"); did.Clear();
            for (int at = 0; at < rows; at++) { Equal(K2SayAgain(feed, at), null, "offered in another solve: " + record.Console[at]); acts.Again(at + 1, K2SayPress); acts.Undo(at + 1, K2SayPress); }
            Equal(did.Count, 2 * rows); Check(did.All(said => said is "Again: " + SessionRows.OtherSession or "Undo: " + SessionRows.OtherSession), did[0]);
        }
        // The key that was on its way when the row was pressed opens the other solve.
        feed = K2P1Feed(); first = new K2P1Session(); feed.Take(first.Open()); feed.Take(first.Twist(3, 5)); (acts, did) = K2SayActs(feed, () => { feed.Take(first.Next("s2").Open()); return null; });
        Check(K2SayAgain(feed, 0) != null, "no Again"); acts.Again(1, K2SayPress); Sequence(did, new[] { "Again: " + SessionRows.OtherSession }, "the turn goes to the solve that a key opened"); did.Clear();
        // While the session answers nothing, a row of it says why, and one of the window alone goes on.
        feed = K2P1Feed(); first = new K2P1Session(); feed.Take(first.Open()); feed.Take(first.Twist(3, 5)); feed.Console.Log("view.reset();"); (acts, did) = K2SayActs(feed, () => "it is busy"); acts.Again(1, K2SayPress); acts.Undo(1, K2SayPress); acts.Again(2, K2SayPress);
        Sequence(did, new[] { "Again: it is busy", "Undo: it is busy", "click: view.reset()" });
    }

    // Again on a turn of the full puzzle makes the same turn: its rotation comes from its own receipt, one turn for one press.
    private static void K2SayAFullTurnIsMadeAgain()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); (RecordActs acts, List<string> did) = K2SayActs(feed);
        object Args(int item) => new { cap = 3, rotation = new { menu = new { order = "b", set = "a" }, operation = new { kind = "menu_direct" }, request = "a|" + item + "\n" } };
        foreach (int item in new[] { 5, 6 }) feed.Take(session.Did("twist.apply", "step", source: "key", args: Args(item), letters: new[] { (3, item) }));
        Equal(ConsoleRecord.Of(feed.Console, 0, K2KeysRegistry()).What, K2P1Label("twist.apply") + ": " + PinnedMenu.Turn(3, 5)); Check(K2SayAgain(feed, 0) != null && K2SayAgain(feed, 1) != null, "no Again on a turn of the full puzzle");
        acts.Again(1, K2SayPress); Equal(did.Count, 1, "one press is not one turn"); Equal(did[0], "click: turn " + System.Text.Json.JsonSerializer.Serialize(Args(5)), "another turn");
        // A line without its receipt has no rotation, so nothing is offered. With Jumble on it is another puzzle, and the reason is said.
        feed.Console.Log("twist.apply(\"C4:5\");"); Equal(K2SayAgain(feed, 2), null);
        SolveMoment off = JTurnMoment(SolveCrossing.JumbleOff);
        Equal(FullTurn.Why(off, false), null); Equal(FullTurn.Why(off, true), SolveCrossing.Busy); Equal(FullTurn.Why(off with { Mode = SolveCrossing.JumbleOn }, false), FullTurn.JumbleIsOn); Equal(FullTurn.Why(null, false), SessionRows.NoSession);
        // The shell, which no test here runs: it goes the way of every other turn that is pressed, and to nothing beside it.
        string crossing = Repo(K2P5Project + "ShellAdapters.Crossing.cs"); K2P4InOrder(crossing, "the turn has a way of its own", "=>\n        Turn(JumbleTurnRow.Row,", "Turn(FullTurn.Row, done.Letters[0].Cap, done.Letters[0].Item, null, done.Args, asked, false)",
            "SessionGate.SolverOnly", ".Gate(cmd)", "seat.Prepare()", "FullTurn.Why(moment, seat.Waits())", "seat.Send(row, rotation ??");
        Equal(crossing.Split("seat.Send(row,").Length, 2, "a turn is sent in two places");
    }

    // Never: a press on Undo that takes back a step which its row does not show.
    private static void K2SayUndoTakesItsOwnStep()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Twist(4, 5));
        // The first press is on its way. The second one comes before the row is drawn again: the answer of the first comes first.
        string? answer = null; (RecordActs acts, List<string> did) = K2SayActs(feed, () => { if (answer != null) feed.Take(answer); answer = null; return null; }, () => answer = session.Undo("invoke"));
        acts.Undo(2, K2SayPress); acts.Undo(2, K2SayPress); Sequence(did, new[] { "click: session.undo()", "Undo: " + RecordActs.NotNewest }, "the second press takes back the step before"); Equal(feed.Console.Undoable, 1L);
        // A turn by a key that was on its way is the newest step then.
        did.Clear(); answer = session.Twist(5, 5); acts.Undo(1, K2SayPress); Sequence(did, new[] { "Undo: " + RecordActs.NotNewest }); acts.Undo(feed.Console.Undoable, K2SayPress); Equal(did[^1], "click: session.undo()");
    }

    // Q3.4: Undo stands on the row of the newest step alone, and goes back with each undo to the row before it.
    private static void K2SayUndoIsOnTheNewestStep()
    {
        SessionFeed feed = K2P1Feed(); var session = new K2P1Session(); feed.Take(session.Open()); FeedbackModel record = feed.Console; Equal(record.Undoable, 0L);
        feed.Take(session.Twist(3, 5)); Equal(record.Undoable, 1L); feed.Take(session.Twist(4, 5)); Equal(record.Undoable, 2L); record.Log("- news"); Equal(record.Undoable, 2L, "news can be undone");
        feed.Take(session.Did("jumble.twist.menu", null, outcome: "refused")); Equal(record.Undoable, 2L, "a refused turn can be undone");
        feed.Take(session.Undo()); Equal(record.Undoable, 1L); feed.Take(session.Undo()); Equal(record.Undoable, 0L, "an undone step can be undone again");
        feed.Take(session.Twist(5, 5)); Check(record.Undoable == record.Logged, "the newest step has no Undo"); feed.End(); Equal(record.Undoable, 0L, "a closed solve has an Undo");
    }

    // Q3.4: a typed line runs its row, or one sentence says why it does not. It never commits, whatever its form.
    private static void K2SayATypedLineRunsOrSaysWhy()
    {
        CommandRegistry rows = K2KeysRegistry();
        foreach (string line in new[] { "view.reset();", "view.reset()", "> view.reset", " view.reset " }) Equal(ConsoleRecord.Typed(line, rows), (new TypedCall("view.reset", null), null), line);
        Equal(ConsoleRecord.Typed("protection.orbit.set(\"0,4\");", rows), (new TypedCall("protection.orbit.set", "0,4"), null));
        foreach (string line in new[] { "commit", "commit(7)", "operation.preview.commit(\"7\")", "operation.preview.commit 7", "jumble.word.commit(\"C4:5\")", "> jumble.word.commit C4:5", "jumble.twist.menu(\"C4:5\")", "twist.apply(\"a\")", "operation.execute()" }) Equal(ConsoleRecord.Typed(line, rows), (null, CommitPaths.TypedNeverCommits), line);
        Equal(ConsoleRecord.Typed("frobnicate(3)", rows), (null, "There is no command frobnicate"));
        // Every row whose kind is a commit is one, a redo and an undo among them.
        string[] commits = rows.Commands.Values.Where(row => row.Kind == "commit").Select(row => row.Id).ToArray(); Check(commits.Contains("session.redo") && commits.Contains("twist.apply") && commits.Length > 15, "the rows have no kinds");
        foreach (string row in commits) Equal(ConsoleRecord.Typed(row + "()", rows), (null, CommitPaths.TypedNeverCommits), row);
        // Enter: what runs goes to the window as a press of the solver's, and what does not has one row with the reason.
        SessionFeed feed = K2P1Feed(); (RecordActs acts, List<string> did) = K2SayActs(feed); acts.Enter("view.reset()", UserEvent.Key("Enter")); Sequence(did, new[] { "key: view.reset()" }); Equal(feed.Console.Logged, 0L, "a line that runs has two rows");
        acts.Enter("session.redo()", UserEvent.Key("Enter")); Equal(did.Count, 1, "a typed line puts a turn back"); Sequence(feed.Console.Console, new[] { "> session.redo()" }); Equal(feed.Console.Beside(0).Said, CommitPaths.TypedNeverCommits);
        // The shell, which no test here runs, joins the panel to this and has no rule of its own.
        string shell = Repo(K2P5Project + "ShellChrome.cs");
        K2P4InOrder(shell, "the live Console is no record", "frame.Spoke += _notices.Said", "new RecordActs(Feed.Console, registry, settle, press, ShellAdapters.CrossingTurn.TurnAgain,", "console.Registry = registry", "console.Entered += line => acts.Enter(line, UserEvent.Key(\"Enter\"))", "console.Repeats += row => acts.Again(row, UserEvent.Click(\"record again\")); console.Undoes += row => acts.Undo(row, UserEvent.Click(\"record undo\"));", "_notices?.Step();");
        Check(shell.Contains("\"A command, as view.reset(), then Enter\"", StringComparison.Ordinal), "the field shows a line that is refused");
    }

    // Q10.5: one press checks every marked item once, in the menu's order, and nothing else is asked of the host.
    private static void K2SayAStretchIsCheckedInTheMenusOrder()
    {
        foreach ((string text, (int, int)? read) in new (string, (int, int)?)[] { ("12-20", (12, 20)), (" 12 – 20 ", (12, 20)), ("20 to 12", (12, 20)), ("7", (7, 7)), ("0 59", (0, 59)), ("60", null), ("12-60", null), ("", null), ("12-", null), ("-3", null), ("C58", null) })
            Equal(TwistStretch.Read(text), read, "a stretch: " + text);
        var stretch = new TwistStretch(); Equal((stretch.From, stretch.To, stretch.Words), (0, 59, "")); Equal(stretch.Start(null, 1, 0), "Name a cap first."); Check(!stretch.Running, "it runs without a cap");
        stretch.Mark(15, 12); Equal((stretch.From, stretch.To), (12, 15)); Equal(stretch.Start(57, 9, 0), null);
        var asked = new List<(int, int)>(); bool pending = true;
        SliceAnswer Host(int cap, int item) { asked.Add((cap, item)); return pending ? SliceAnswer.Pending : K2SayVerdict(cap, item); }
        stretch.Step(57, 9, 0, true, Host); Equal(asked.Count, 0, "it takes the host from the turn that was let go"); stretch.Step(57, 9, 0, false, Host); stretch.Step(57, 9, 0, false, Host); Sequence(asked, new[] { (57, 12), (57, 12) }); Equal(stretch.Words, "Checking 0 of 4 at C58");
        // A mark that is made meanwhile is for the next check.
        pending = false; stretch.Mark(3, 4); asked.Clear(); while (stretch.Running) stretch.Step(57, 9, 0, false, Host);
        Sequence(asked, new[] { (57, 12), (57, 13), (57, 14), (57, 15) }); Equal(stretch.Words, "Checked 4 of 4 at C58"); Sequence(stretch.Items, new[] { 12, 13, 14, 15 });
        Sequence(stretch.Answers.Select(answer => answer.Allowed), new[] { true, false, true, false }); Sequence(stretch.Cells(2), new[] { "14", "C58(0a)(cd) 180°", "14", "undefined", "-14", "undefined", "undefined" });
        // At rest nothing is asked and nothing is told.
        int told = 0; stretch.Changed += () => told++; asked.Clear(); for (int step = 0; step < 50; step++) stretch.Step(57, 9, 0, false, Host); Equal((asked.Count, told), (0, 0), "it works at rest");
        // It never turns: neither the model nor its view names a row, a preview, an offer or a commit, and the host is asked for checks alone.
        foreach (string file in new[] { "Model/TwistStretch.cs", "Ui/TwistStretchView.cs" }) Check(!Regex.IsMatch(Read("app/Chrome/" + file), @"Commit|SliceOffer|MenuTurn|JumbleTurnRow|OrderBy|Sort"), file + " does more than check");
        string shell = Repo(K2P5Project + "D02/ShellSlice.cs"); K2P4InOrder(shell, "the stretch is not stepped", "Stretch.Forget();", "Judge(library, host, revision);\n        // The host", "Stretch.Step(ShellJumble.Host?.Naming.Named, revision, _locks, Model.Checking != null");
    }

    private static SliceAnswer K2SayVerdict(int cap, int item) => SliceAnswer.Read($$"""{"status":"ok","letter_cap":{{cap}},"admissible":{{(item % 2 == 0 ? "true" : "false")}},"rim_after":{"N_c":{{item}}},"delta_N":{{-item}}}""", item);

    // Q10.5: it can be stopped at any time, and a step of the solve in the meantime ends it and says from which one on it is missing.
    private static void K2SayAnEndedStretchSaysWhatIsMissing()
    {
        TwistStretch Two() { var made = new TwistStretch(); made.Mark(12, 20); made.Start(57, 9, 0); for (int step = 0; step < 2; step++) made.Step(57, 9, 0, false, K2SayVerdict); return made; }
        const string from = ": missing from 14 on, C58(0a)(cd) 180°";
        TwistStretch stretch = Two(); stretch.Stop(); Equal((stretch.Running, stretch.Words, stretch.Answers.Count), (false, "Stopped" + from, 2)); Equal(stretch.Cells(2)[2], "missing"); Equal(stretch.Cells(1)[2], "13");
        SliceAnswer Never(int cap, int item) => throw new InvalidOperationException("it asks about another state");
        stretch.Step(57, 10, 0, false, Never); Equal(stretch.Words, "Stopped" + from, "it goes on");
        foreach ((int? cap, ulong revision, ulong locks, string why) in new (int?, ulong, ulong, string)[] { (57, 10, 0, "A step was made"), (57, 9, 1, "A step was made"), (58, 9, 0, "Another cap is named"), (null, 9, 0, "Another cap is named") })
        { stretch = Two(); stretch.Step(cap, revision, locks, false, Never); Equal((stretch.Running, stretch.Words), (false, why + from)); }
        stretch = Two(); stretch.Step(57, 9, 0, false, (_, _) => SliceAnswer.Gone); Equal(stretch.Words, "A step was made" + from);
        // A whole one is of before too, once a step was made; an item without an answer has its row, and the next one is asked for.
        stretch = Two(); stretch.Step(57, 9, 0, false, (_, _) => SliceAnswer.Failed); Equal((stretch.Running, stretch.Cells(2)[2]), (true, "no answer")); while (stretch.Running) stretch.Step(57, 9, 0, false, K2SayVerdict);
        stretch.Step(57, 10, 0, false, Never); Equal(stretch.Words, "A step was made: this is from before"); stretch.Forget(); Equal((stretch.Words, stretch.Items.Count, stretch.Cap), ("", 0, null));
    }
}
