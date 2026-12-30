using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 M4: a recording becomes a macro in the window. Tests first, each "never" invariant tested explicitly.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RecordingTests() => new (string, Action)[]
    {
        (nameof(K2RecRecordingSurvivesLayoutFoldPracticeAndRestart), K2RecRecordingSurvivesLayoutFoldPracticeAndRestart),
        (nameof(K2RecMacroNeverSavedWithOtherLetters), K2RecMacroNeverSavedWithOtherLetters),
        (nameof(K2RecMacroKeepsRecordingOrigin), K2RecMacroKeepsRecordingOrigin),
        (nameof(K2RecRecorderNeverRunsOverSolveChangeOrJumble), K2RecRecorderNeverRunsOverSolveChangeOrJumble),
        (nameof(K2RecConversionNeverOverwritesStepsDraft), K2RecConversionNeverOverwritesStepsDraft),
        (nameof(K2RecProgramNeverSavesOrCommitsWithoutPress), K2RecProgramNeverSavesOrCommitsWithoutPress),
        (nameof(K2RecB4FlowRefusalsAndPalette), K2RecB4FlowRefusalsAndPalette),
    };

    // A mock host answering draft.phases (with recordings), macro.library and macro.selected as readings.rs does.
    private sealed class K2M4Host : ISolveReader
    {
        public readonly SortedDictionary<string, (long Version, int[] Letters, string Origin)> Library = new(StringComparer.Ordinal);
        public readonly Dictionary<string, List<int[]>> Phases = new() { ["Prepare"] = new(), ["Core"] = new(), ["Cleanup"] = new() };
        public string? Capturing;
        public readonly List<int> Captured = new();
        public readonly SortedDictionary<string, int[]> Recordings = new(StringComparer.Ordinal);
        public readonly Dictionary<string, (string Digest, int[] Letters)> Drafts = new(StringComparer.Ordinal);
        public string Opening = "o1", Mode = "jumble_off";
        public int State, Workspace, Order, Generation = 1;
        public long Now = 10_000;
        public readonly List<(string Row, string Args)> Sent = new();

        private JsonObject Revision => new()
        {
            ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode,
            ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State,
        };
        private JsonObject Reading => new() { ["session"] = "solve", ["epoch"] = 1, ["order"] = Order, ["generation"] = Generation };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;

        public CommandReceipt Receipt(string? row = null, string? args = null, CommandOutcome outcome = CommandOutcome.Committed, string? code = null, string? message = null) =>
            new K2MacHost().Receipt(outcome, message) with { Opening = Opening, Moment = Moment, Row = row, Args = args, Code = code };

        public CommandReceipt Start(string name)
        {
            Capturing = name; Captured.Clear(); Generation++;
            return Receipt(RecordingCall.Start, JsonSerializer.Serialize(new { name }), CommandOutcome.NoEffect);
        }

        public CommandReceipt Turn(int letter)
        {
            State++; Order++; Generation++;
            if (Capturing != null) Captured.Add(letter);
            return Receipt("twist.apply", "{}", CommandOutcome.Committed);
        }

        public CommandReceipt Stop(string name)
        {
            Recordings[name] = Captured.ToArray(); Capturing = null; Captured.Clear(); Generation++;
            return Receipt(RecordingCall.Stop, JsonSerializer.Serialize(new { recording = name }), CommandOutcome.NoEffect);
        }

        public CommandReceipt Convert(string name)
        {
            int[] letters = Recordings[name].ToArray();
            Drafts[name] = ("dig-" + name + "-" + string.Join(",", letters) + "-" + (++Workspace), letters);
            Order++; Generation++;
            return Receipt(RecordingCall.Convert, JsonSerializer.Serialize(new { recording = name, target = "draft" }), CommandOutcome.Committed);
        }

        public CommandReceipt SaveMacro(string name, int[] letters, string origin)
        {
            long version = Library.TryGetValue(name, out var held) ? held.Version + 1 : 1;
            Library[name] = (version, letters.ToArray(), origin);
            Workspace++; Order++; Generation++;
            return Receipt(LibraryModel.SaveRow, JsonSerializer.Serialize(new { name }), CommandOutcome.Committed);
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!;
            string read = (string)asked["read"]!;
            JsonNode value;
            if (read == "macro.selected")
                value = new JsonObject { ["macro"] = null, ["refusal"] = null };
            else if (read == "draft.phases")
            {
                var names = new SortedSet<string>(Recordings.Keys, StringComparer.Ordinal);
                foreach (string k in Drafts.Keys) names.Add(k);
                var items = new JsonArray(names.Select(name =>
                {
                    bool hasRec = Recordings.TryGetValue(name, out int[]? recSteps);
                    bool hasDraft = Drafts.TryGetValue(name, out var draft) && (!hasRec || recSteps!.SequenceEqual(draft.Letters));
                    return (JsonNode)new JsonObject
                    {
                        ["name"] = name,
                        ["steps"] = hasRec ? recSteps!.Length : null,
                        ["draft"] = hasDraft ? new JsonObject
                        {
                            ["record"] = "draft/recording/" + name,
                            ["digest"] = draft.Digest,
                            ["turns"] = draft.Letters.Length,
                            ["letters"] = JsonSerializer.SerializeToNode(draft.Letters),
                        } : null,
                    };
                }).ToArray());
                value = new JsonObject
                {
                    ["phases"] = new JsonArray(Phases.Keys.Select(phase =>
                    {
                        int[] letters = Phases[phase].SelectMany(w => w).ToArray();
                        return (JsonNode)new JsonObject
                        {
                            ["phase"] = phase, ["record"] = "solving/draft/" + phase.ToLowerInvariant(), ["notice"] = null,
                            ["turns"] = letters.Length, ["letters"] = JsonSerializer.SerializeToNode(letters), ["refusal"] = null,
                            ["parts"] = new JsonArray(Phases[phase].Select(w => (JsonNode)new JsonObject { ["letters"] = JsonSerializer.SerializeToNode(w) }).ToArray()),
                        };
                    }).ToArray()),
                    ["recordings"] = new JsonObject
                    {
                        ["capturing"] = Capturing == null ? null : new JsonObject { ["name"] = Capturing, ["steps"] = Captured.Count },
                        ["items"] = items,
                    },
                };
            }
            else
            {
                value = new JsonObject
                {
                    ["macros"] = new JsonArray(Library.Select(pair => (JsonNode)new JsonObject
                    {
                        ["origin"] = new JsonObject { ["kind"] = pair.Value.Origin, ["phase"] = null, ["entries"] = null, ["label"] = null },
                        ["saved"] = null, ["ways"] = new JsonArray(), ["tile"] = null, ["note"] = "", ["effect"] = JsonNode.Parse("[[0,1,1]]"), ["pending"] = false,
                        ["reference"] = new JsonObject { ["record"] = "macro/" + pair.Key, ["version"] = pair.Value.Version }, ["name"] = pair.Key,
                        ["word"] = new JsonObject { ["alphabet"] = "full", ["length"] = pair.Value.Letters.Length, ["literal"] = pair.Key + pair.Value.Version },
                        ["refusal"] = null,
                    }).ToArray()),
                    ["next"] = null,
                };
            }
            return request.Read(new JsonObject
            {
                ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening,
                ["revision"] = Revision, ["reading"] = Reading, ["refused"] = null, ["value"] = value,
            }.ToJsonString(), present);
        }
    }

    private static SolveMacros K2M4Open(K2M4Host host)
    {
        var macros = new SolveMacros(SolveMacros.PageSize, () => host.Now);
        macros.Take(host.Receipt());
        K2MacFrames(macros, host);
        Check(macros.Draft.Stands && macros.List.Stands, "macros did not settle");
        return macros;
    }

    // Never 1: A recording lost by a change of the layout, a fold of the panel, an opened practice copy or a restart.
    private static void K2RecRecordingSurvivesLayoutFoldPracticeAndRestart()
    {
        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);
        // Start, record 3 turns, stop.
        MacroPress start = macros.Press(RecordingCall.Start, "rec:r1");
        K2MacArgs(start, RecordingCall.Start, """{"name":"r1"}""");
        macros.Take(host.Start("r1"));
        K2MacFrames(macros, host);
        foreach (int turn in new[] { 2, 3, -2 }) { macros.Take(host.Turn(turn)); K2MacFrames(macros, host); }
        // Fold the panel (seen: false) and simulate layout change / practice copy (same solve opening) while recording!
        macros.Step(host, seen: false, waits: false);
        macros.Take(host.Receipt("work.layout.set", "{}", CommandOutcome.NoEffect));
        macros.Take(host.Receipt("session.practice", "{}", CommandOutcome.NoEffect));
        macros.Step(host, seen: true, waits: false);
        K2MacFrames(macros, host);
        MacroPress stop = macros.Press(RecordingCall.Stop, "rec:r1");
        K2MacArgs(stop, RecordingCall.Stop, """{"recording":"r1"}""");
        macros.Take(host.Stop("r1"));
        K2MacFrames(macros, host);

        // Restart BEFORE converting: a fresh SolveMacros on opening o2 still sees the stopped recording and can convert it.
        host.Opening = "o2";
        SolveMacros afterRestart = K2M4Open(host);
        MacroPress convert = afterRestart.Press(RecordingCall.Convert, "rec:r1");
        K2MacArgs(convert, RecordingCall.Convert, """{"recording":"r1","target":"draft"}""");
        afterRestart.Take(host.Convert("r1"));
        K2MacFrames(afterRestart, host);

        // Fold and unfold after converting, then restart AGAIN: the draft is still read from the session and previewable/saveable.
        afterRestart.Step(host, seen: false, waits: false);
        afterRestart.Step(host, seen: true, waits: false);
        host.Opening = "o3";
        SolveMacros afterSecondRestart = K2M4Open(host);
        K2MacArgs(afterSecondRestart.Press(PreviewWords.BuildRow, "rec:r1"), PreviewWords.BuildRow, """{"draft":{"record":"draft/recording/r1"}}""");
        K2MacNotSent(afterSecondRestart.Press(LibraryModel.SaveRow, "rec:r1"), null, "save opens naming after restart");
        Check(afterSecondRestart.Asked != null, "naming prompt did not open after restart");
    }

    // Never 2: A macro saved with other letters than the recording's.
    private static void K2RecMacroNeverSavedWithOtherLetters()
    {
        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);
        macros.Take(host.Start("r1")); macros.Take(host.Turn(2)); macros.Take(host.Turn(3)); macros.Take(host.Turn(-2)); macros.Take(host.Stop("r1"));
        macros.Take(host.Convert("r1")); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "rec:r1"), null, "ask name for r1");
        K2MacFrames(macros, host);
        Check(macros.Asked != null, "no naming prompt");
        string agreed = macros.Asked!.Argument("mine");

        // The recording's draft changes underneath (different letters/digest): the open Save question MUST be invalidated.
        host.Recordings["r1"] = new[] { 9, 10 };
        macros.Take(host.Convert("r1"));
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), SolveMacros.Again, "save while new draft unread");
        K2MacFrames(macros, host);
        Equal((macros.Asked, macros.Refused), (null, SolveMacros.DraftMoved), "stale recording draft was not cancelled");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, agreed), SolveMacros.NotAsked, "stale save must be refused");

        // Re-recording r1 without re-converting hides the old draft so it cannot be saved with old letters.
        macros.Take(host.Start("r1")); macros.Take(host.Turn(7)); macros.Take(host.Stop("r1"));
        K2MacFrames(macros, host);
        Check(macros.Why(LibraryModel.SaveRow, "rec:r1") != null, "unconverted re-recording must not save old draft");
        Check(macros.Why(PreviewWords.BuildRow, "rec:r1") != null, "unconverted re-recording must not preview old draft");
    }

    // Never 3: A macro whose origin is lost.
    private static void K2RecMacroKeepsRecordingOrigin()
    {
        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);
        macros.Take(host.Start("r1")); macros.Take(host.Turn(2)); macros.Take(host.Turn(3)); macros.Take(host.Turn(-2)); macros.Take(host.Stop("r1"));
        macros.Take(host.Convert("r1")); K2MacFrames(macros, host);

        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "rec:r1"), null, "open save naming");
        K2MacFrames(macros, host);
        Check(macros.Asked != null, "no naming prompt");
        MacroPress save = macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("mine"));
        // Must send {"word":{"record":"draft/recording/r1"},...} and NEVER inline recipe letters!
        K2MacArgs(save, LibraryModel.SaveRow, """{"word":{"record":"draft/recording/r1"},"name":"mine","confirm":true}""");
        Check(save.Confirms, "save must require confirmation");
        Check(!save.Args!.Contains("\"recipe\"", StringComparison.Ordinal), "inline recipe loses recording origin");

        // Once saved by the host, its origin reads as "recorded" in the library.
        CommandReceipt done = host.SaveMacro("mine", new[] { 2, 3, -2 }, "recorded");
        macros.Take(done);
        Equal(macros.Sent(save, new SentCall(SentState.Ended) { Receipt = done }), "Saved mine in the library");
        K2MacFrames(macros, host);
        Check(SolveMacroWords.Detail(macros.Rows.Single(), null).StartsWith("recorded", StringComparison.Ordinal), "origin is not recorded");
    }

    // Never 4: The recorder left running over a change of the solve or a crossing into Jumble.
    private static void K2RecRecorderNeverRunsOverSolveChangeOrJumble()
    {
        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);
        K2MacArgs(macros.Press(RecordingCall.Start, "rec:r1"), RecordingCall.Start, """{"name":"r1"}""");
        macros.Take(host.Start("r1")); K2MacFrames(macros, host);

        // Solve switch (new opening) must stop/clear the recorder.
        host.Opening = "o2"; host.Capturing = null;
        macros.Take(host.Receipt());
        K2MacFrames(macros, host);
        Check(macros.Why(RecordingCall.Stop, "rec:r1") != null, "recorder still running after solve change");

        // Crossing into Jumble while recording: recorder cannot stay running, and starting while Jumble is on is refused.
        host.Opening = "o3";
        macros.Take(host.Receipt()); K2MacFrames(macros, host);
        macros.Take(host.Start("r2")); K2MacFrames(macros, host);
        host.Mode = "jumble_on";
        macros.Take(host.Receipt(SolveCrossing.OnRow, "{}", CommandOutcome.Committed));
        Check(macros.Why(RecordingCall.Stop, "rec:r2") != null, "recorder left running after crossing into Jumble");
        Check(macros.Why(RecordingCall.Start, "rec:r3") != null, "recording allowed while Jumble is on");

        // Adapter wiring must stop a running recording before executing jumble.on.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs");
        Check(adapter.Contains("SolveCrossing.OnRow", StringComparison.Ordinal) && adapter.Contains("RecordingCall.Stop", StringComparison.Ordinal),
            "MacrosAdapter does not stop an active recording on crossing into Jumble");
    }

    // Never 5: The present draft of the solver's Steps overwritten by the conversion without the question that every loss gets.
    private static void K2RecConversionNeverOverwritesStepsDraft()
    {
        var host = new K2M4Host();
        host.Phases["Prepare"].Add(new[] { 11, -12 });
        host.Phases["Core"].Add(new[] { 5, 6 });
        host.Phases["Cleanup"].Add(new[] { 12, -11 });
        SolveMacros macros = K2M4Open(host);

        macros.Take(host.Start("r1")); macros.Take(host.Turn(2)); macros.Take(host.Turn(3)); macros.Take(host.Turn(-2)); macros.Take(host.Stop("r1"));
        K2MacFrames(macros, host);

        // Convert, preview and save the recording: none of them sends operation.phase.edit or macro.replace!
        MacroPress convert = macros.Press(RecordingCall.Convert, "rec:r1");
        K2MacArgs(convert, RecordingCall.Convert, """{"recording":"r1","target":"draft"}""");
        CommandReceipt converted = host.Convert("r1");
        foreach (CommandOutcome ran in new[] { CommandOutcome.Committed, CommandOutcome.NoEffect })
        {
            Equal(macros.Sent(convert, new SentCall(SentState.Ended) { Receipt = converted with { Outcome = ran, Message = "" } }), null, "a recording that became a draft");
            Equal(macros.Refused, null, "a press that ran stands as refused");
        }
        macros.Take(converted); K2MacFrames(macros, host);
        MacroPress preview = macros.Press(PreviewWords.BuildRow, "rec:r1");
        K2MacArgs(preview, PreviewWords.BuildRow, """{"draft":{"record":"draft/recording/r1"}}""");
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "rec:r1"), null, "ask name");
        K2MacFrames(macros, host);
        MacroPress save = macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("mine"));
        K2MacArgs(save, LibraryModel.SaveRow, """{"word":{"record":"draft/recording/r1"},"name":"mine","confirm":true}""");

        // The solver's Steps draft (Prepare, Core, Cleanup) is completely untouched.
        Sequence(macros.Draft.Shown!.Prepare.Letters!, new[] { 11, -12 }, "Prepare overwritten");
        Sequence(macros.Draft.Shown!.Core.Letters!, new[] { 5, 6 }, "Core overwritten");
        Sequence(macros.Draft.Shown!.Cleanup.Letters!, new[] { 12, -11 }, "Cleanup overwritten");

        // Overwriting an existing macro name still requires the deliberate overwrite question.
        macros.Take(host.SaveMacro("mine", new[] { 2, 3, -2 }, "recorded")); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, "rec:r1"), null, "ask name again"); K2MacFrames(macros, host);
        K2MacNotSent(macros.Press(LibraryModel.SaveRow, macros.Asked!.Argument("mine")), null, "overwrite existing macro unasked");
        Check(macros.Asked!.Text.Contains("version 2 of mine", StringComparison.Ordinal), macros.Asked.Text);
    }

    // Never 6: The program saving or committing a macro without a press.
    private static void K2RecProgramNeverSavesOrCommitsWithoutPress()
    {
        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);
        macros.Take(host.Start("r1")); macros.Take(host.Turn(2)); macros.Take(host.Stop("r1")); macros.Take(host.Convert("r1")); K2MacFrames(macros, host);

        // First press on Save only opens the naming question; it never sends macro.save directly.
        MacroPress first = macros.Press(LibraryModel.SaveRow, "rec:r1");
        K2MacNotSent(first, null, "save sent without naming/confirmation");
        Check(macros.Asked != null, "naming question not opened");

        // Through SessionGate, no recording or save row runs without a solver press, and macro.save needs Confirms.
        CommandRegistry registry = LabRegistry();
        var feed = new SessionFeed(registry);
        feed.Take(new K2P1Session().Open());
        var gate = new SessionGate(registry, feed, new K2P1Host());
        foreach (string row in new[] { RecordingCall.Start, RecordingCall.Stop, RecordingCall.Convert, LibraryModel.SaveRow })
            Equal(gate.Send(row, "{}", null).Why, SessionGate.SolverOnly, row + " ran without a solver press");
        Equal(gate.Send(LibraryModel.SaveRow, """{"word":{"record":"draft/recording/r1"},"name":"mine","confirm":true}""", UserEvent.Click("library")).Why,
            SessionGate.NotConfirmed, "macro.save confirmed without Confirms flag");

        // No recording press ever produces operation.execute or any commit row.
        foreach (var (row, arg) in new[] { (RecordingCall.Start, "rec:r2"), (RecordingCall.Convert, "rec:r1"), (PreviewWords.BuildRow, "rec:r1") })
        {
            MacroPress p = macros.Press(row, arg);
            Check(p.Row == null || (p.Row != "operation.execute" && registry.Commands[p.Row].Kind != "commit"), p.Row + " commits");
        }
    }

    // Full B4 flow, item 4 refusals in plain window words, and palette typed-form compatibility.
    private static void K2RecB4FlowRefusalsAndPalette()
    {
        // Palette typed forms are NOT intercepted by SolveMacros (SessionServices keeps them).
        Check(!SolveMacros.Handles(RecordingCall.Start, "r1"), "palette recording.start stolen");
        Check(!SolveMacros.Handles(RecordingCall.Stop, null), "palette recording.stop stolen");
        Check(!SolveMacros.Handles(RecordingCall.Stop, "r1"), "palette recording.stop r1 stolen");
        Check(!SolveMacros.Handles(RecordingCall.Convert, new RecordingCall("r1", "draft").Argument), "palette recording.convert stolen");

        // Real host-recorded draft.phases answer (from readings/tests.rs) reads the recording draft cleanly.
        SolvePhases recorded = K2ReadTold("phases recording", SolveRequests.Phases);
        Check(recorded.Recordings is { Capturing: null, Items: [{ Name: "r1", Steps: 3, Draft: { Record: "draft/recording/r1", Turns: > 0, Letters.Count: > 0 } }] },
            "recorded host answer did not parse recording draft");

        var host = new K2M4Host();
        SolveMacros macros = K2M4Open(host);

        // Auto-naming (r1, r2, ...) and editable name, live step count, letters summary, and Discard.
        Equal(macros.Recordings.EffectiveName, "r1", "first auto name");
        macros.Recordings.SetName("my-rec"); Equal(macros.Recordings.EffectiveName, "my-rec", "editable name");
        // The button was drawn before the name was typed: its press takes the name that stands in the field now.
        K2MacArgs(macros.Press(RecordingCall.Start, SolveRecordings.StartNamed), RecordingCall.Start, """{"name":"my-rec"}""");
        macros.Recordings.SetName("");
        K2MacArgs(macros.Press(RecordingCall.Start, SolveRecordings.StartNamed), RecordingCall.Start, """{"name":"r1"}""");
        Equal((macros.Why(RecordingCall.Start, SolveRecordings.StartNamed), macros.Recordings.Running), (null, null));
        macros.Take(host.Start("r1")); K2MacFrames(macros, host);
        Equal((macros.Recordings.Capturing, macros.Recordings.CapturedSteps), ("r1", 0L));
        Equal(macros.Recordings.Running?.Name, "The recording r1 that still runs, 0 steps", "a close or another solve would lose it");
        macros.Take(host.Turn(2)); K2MacFrames(macros, host); Equal(macros.Recordings.CapturedSteps, 1L);
        macros.Take(host.Turn(3)); K2MacFrames(macros, host); Equal(macros.Recordings.CapturedSteps, 2L);
        macros.Take(host.Turn(-2)); K2MacFrames(macros, host); Equal(macros.Recordings.CapturedSteps, 3L);
        macros.Take(host.Stop("r1")); K2MacFrames(macros, host);
        Equal((macros.Recordings.NextName, macros.Recordings.Shown?.Name), ("r2", "r1"));
        Equal(macros.Recordings.Running, null, "a stopped recording is kept");
        // With the Library folded nothing reads the steps: the question then gives no number, also after a reset, which the recording outlasts.
        SolveMacros folded = K2M4Open(host); folded.Take(host.Start("r9")); var begun = folded.Recordings.Running;
        folded.Take(host.Turn(4)); var later = folded.Recordings.Running; Equal(later?.Name, "The recording r9 that still runs", "0 steps are told of a recording that has one"); Check(later?.Of != begun?.Of, "a yes to an empty recording is one to a longer one");
        folded.Take(host.Receipt("session.reset")); Equal(folded.Recordings.Running?.Name, "The recording r9 that still runs", "nobody asks about a recording after a reset");
        folded.Take(host.Stop("r9")); host.Recordings.Remove("r9");
        macros.Take(host.Convert("r1")); K2MacFrames(macros, host);
        Equal(SolveRecordings.Summary(macros.Recordings.Shown!.Draft!), "+2, +3, -2 \u00b7 3 turns");
        macros.DiscardRecording("r1"); Equal(macros.Recordings.Shown, null, "discard did not hide line");
        Equal(macros.Recordings.NextName, "r2", "discarded name reused automatically");

        // B4 step 1: macro.save without word/name refused with plain reason.
        Check(macros.Why(LibraryModel.SaveRow, null) != null, "bare macro.save allowed");

        // Refusal: nothing recorded (empty recording).
        macros.Take(host.Start("empty")); macros.Take(host.Stop("empty")); K2MacFrames(macros, host);
        string? emptyWhy = macros.Why(RecordingCall.Convert, "rec:empty");
        Check(emptyWhy is { Length: > 0 } && !emptyWhy.Contains("EV4:", StringComparison.Ordinal), "empty recording not refused cleanly: " + emptyWhy);

        // Refusal: recording name already in use.
        Check(macros.Why(RecordingCall.Start, "rec:empty") is { Length: > 0 } inUseWhy, "duplicate recording name allowed");

        // Refusals from engine: step that is no turn, word too long, Jumble on -> plain words, nothing half done.
        macros.Take(host.Start("r2")); macros.Take(host.Turn(2)); macros.Take(host.Turn(3)); macros.Take(host.Turn(-2)); macros.Take(host.Stop("r2")); K2MacFrames(macros, host);
        MacroPress conv = macros.Press(RecordingCall.Convert, "rec:r2");
        foreach (var (code, msg) in new[]
        {
            ("EV4:input.recording_not_convertible", "step 0 (`session.reset`) has no form in target `draft`: the position changed in a way no letter states"),
            ("KN2:input.word_too_long", "word exceeds limit"),
            ("KN5:input.retained_tool_needs_jumble_off", "needs Jumble off"),
        })
        {
            CommandReceipt refused = host.Receipt(RecordingCall.Convert, "{}", CommandOutcome.Refused, code, msg);
            macros.Sent(conv, new SentCall(SentState.Ended) { Receipt = refused });
            Check(macros.Refused is { Length: > 0 } && !macros.Refused.Contains("EV4:", StringComparison.Ordinal) && !macros.Refused.Contains("KN2:", StringComparison.Ordinal) && !macros.Refused.Contains("KN5:", StringComparison.Ordinal),
                "raw engine code shown: " + macros.Refused);
            Equal(macros.Asked, null, "half-done naming prompt left after refusal");
        }
    }
}
