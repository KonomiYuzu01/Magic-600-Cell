using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// P5 in the engine: the parts `locks` and `piece` in their seats, driven by a pointer and by keys against a host that keeps layers. No press, no
// second click of a double click and no Enter on the first answer opens a lock; opening takes the solver's own answer, and closing asks nothing.
internal static partial class P5LocksUi
{
    public const string Mode = "p5-locks", UnaskedFault = "p5-locks-unasked";

    internal sealed class Kept(int number) { public readonly int Number = number; public int Version = 1; public string Name = ""; public bool On; public JsonObject Holds = new(); public JsonObject Ref => new() { ["record"] = "lock/" + Number, ["version"] = Version }; }

    internal sealed class Solve : IRailHost
    {
        public readonly List<Kept> Layers = new(); public readonly List<string> Sent = new(), Said = new(); public LockLayers? Locks; public PiecePages? Pages; public string Opening = "o1"; private int protection; private long sequence;
        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = "jumble_off", ["head"] = "e1", ["state"] = 1, ["workspace"] = 1, ["protection"] = protection, ["digest"] = "d1" };
        public CommandReceipt Tell(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, string? message = null)
        {
            var receipt = new CommandReceipt(++sequence, "invoke", null, row, null, Array.Empty<Letter>(), outcome, null, message, "solve", true, HistoryChange.None, null, 0, new HistoryPlace(null, null, 0, 0, null, null),
                new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = SolveMoment.Of(Opening, Revision.ToJsonString()) };
            Locks?.Take(receipt); Pages?.Take(receipt); return receipt;
        }
        public string? Prepare() => null;
        public void Say(string row, string why) => Said.Add(row + ": " + why);
        private static int Count(JsonObject holds, string what) => holds[what]?.AsArray().Count ?? 0;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; JsonNode? value = null;
            if (read == "solve.piece") value = new JsonObject { ["filters"] = new JsonArray("ring"), ["groups"] = new JsonArray("set/ring"), ["macros"] = new JsonArray(), ["next"] = null, ["pending"] = new JsonArray(), ["piece"] = (int)asked["piece"]!,
                ["steps"] = new JsonArray(Enumerable.Range(0, 40).Select(i => (JsonNode)new JsonObject { ["step"] = 90 - i, ["from"] = 812, ["to"] = 813 }).ToArray()) };
            else if (asked["layer"] is { } named) value = Layers.FirstOrDefault(one => JsonNode.DeepEquals(one.Ref, named)) is { } of ? new JsonObject { ["layer"] = of.Ref, ["holds"] = of.Holds.DeepClone(), ["slots"] = new JsonArray(of.Number) } : null;
            else value = new JsonObject { ["policy"] = "strict", ["omitted"] = 0, ["layers"] = new JsonArray(Layers.Select(one => (JsonNode)new JsonObject { ["layer"] = one.Ref, ["orbit"] = null, ["name"] = one.Name, ["on"] = one.On,
                ["places"] = Count(one.Holds, "places"), ["pieces"] = Count(one.Holds, "pieces"), ["orbits"] = new JsonArray(), ["groups"] = new JsonArray(), ["slots"] = 20, ["unjudged"] = null }).ToArray()) };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject(),
                ["refused"] = value == null ? new JsonObject { ["code"] = "KN5:stale.revision_changed", ["message"] = "This layer is gone." } : null, ["value"] = value }.ToJsonString(), present);
        }
        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); JsonNode given = JsonNode.Parse(args)!; Kept? of = given["layer"] is { } named ? Layers.FirstOrDefault(one => JsonNode.DeepEquals(one.Ref, named)) : null; string? no = null;
            if (row == LockLayers.SaveRow)
            {
                if (of == null) Layers.Add(of = new Kept(Layers.Count + 1)); else of.Version++;
                (of.Name, of.On, of.Holds) = ((string)given["name"]!, (bool)given["on"]!, given["holds"]!.DeepClone().AsObject());
            }
            else if (of == null) no = "This layer is gone.";
            else if ((row == LockLayers.RemoveRow || !(bool)given["on"]!) && !confirms) no = "The layer is closed. Confirm it.";
            else if (row == LockLayers.RemoveRow) Layers.Remove(of);
            else (of.On, of.Version) = ((bool)given["on"]!, of.Version + 1);
            if (no == null) protection++;
            return new SentCall(SentState.Ended) { Receipt = Tell(no == null ? CommandOutcome.Committed : CommandOutcome.Refused, row, no) };
        }
    }

    internal sealed partial class Each(Action step) : Node { public override void _Process(double delta) => step(); }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_P5_LOCKS_WRONG " + what); } }
        tree.Root.Size = new Vector2I(1920, 1080); Safe.Reset();

        var solve = new Solve(); LockLayers locks = solve.Locks = new LockLayers(solve); PiecePages pages = solve.Pages = new PiecePages(solve, new PieceSight(_ => null, _ => false, slot => slot)); var said = new List<string>();
        var panel = new LocksPanel(locks, () => frame.Tokens, () => pages.Meant().What, () => pages.Group); var page = new PiecePageView(pages, () => frame.Tokens, (row, argument) => said.Add(row), (row, why) => said.Add(why));
        (string? Key, Vector2 At)? dropped = null; panel.Dropped += (key, at) => dropped = (key, at);
        var step = new Each(() => { if (fault == UnaskedFault && locks.Question is { Answers: ["Open"] }) locks.Answer(0); panel.Step(); locks.Step(panel.On && panel.IsVisibleInTree(), false); pages.Step(page.On && page.IsVisibleInTree(), false); }); host.AddChild(step);
        solve.Tell(); frame.Put(page); frame.Put(panel); await Rest();

        void Move(Vector2 at, MouseButtonMask held = 0) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, ButtonMask = held });
        void Button(Vector2 at, bool down, bool twice = false) => port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, DoubleClick = twice, Position = at, GlobalPosition = at, ButtonMask = down ? MouseButtonMask.Left : 0 });
        async Task Click(Vector2 at, bool twice = false) { Move(at); await Frames(1); Button(at, true); Button(at, false); if (twice) { await Frames(1); Button(at, true, true); Button(at, false); } await Frames(4); }
        async Task Press(Key key, string text = "") { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, Unicode = text.Length > 0 ? text[0] : 0 }); await Frames(4); }
        string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing"; Kept Pieces() => solve.Layers.First(one => one.Number == 1);

        PlanSet plain = PlanSet.Load(Path.Combine(root, "tools/looklab/data/design/styles/plain/plans.json")); frame.PlansOf = style => style.Name == "graphite" ? plain : null;
        foreach (string style in new[] { "plain", "graphite" })
        {
            PartStyles.Put(style == "plain" ? new PlainStyle(frame.Tokens, null) : new K0SeatsUi.Dress(style, frame.Tokens, false)); await Rest();
            pages.Choose(7, null); await Frames(3); frame.ShowPart(Parts.Piece); await Rest(); var steps = (PartLines)page.FindChild("PieceRows", true, false); Check(page.IsVisibleInTree() && page.On && steps.Row == null && pages.Front!.Steps.Items?.Count == 40, $"{style}: the page of a piece is not there or not read");
            steps.GrabFocus(); await Press(Key.End); Check(steps.Row?.Key == PieceRows.Of(pages, pages.Front)[^1].Key && steps.Scroll.ScrollVertical > 0, $"{style}: End is not at the last step: {steps.Row?.Key} at {steps.Scroll.ScrollVertical}, the keyboard at {Keys()}, chosen {steps.Chosen ?? "none"}, {steps.Size} in {steps.Scroll.Size}, on {page.On}, seen {page.IsVisibleInTree()}, front {pages.Front?.Id} {pages.Front?.Steps.Items?.Count}");

            // The button at a piece makes the layer, closed, and the list shows it.
            if (solve.Layers.Count == 0) { locks.ProtectPiece(7); Check(solve.Layers is [{ Name: "Pieces", On: true }], "the button at a piece made no closed layer"); }
            frame.ShowPart(Parts.Locks); await Rest(); var list = (PartLines)panel.FindChild("LocksRows", true, false); if (!list.IsVisibleInTree() || list.Of("lock/1") is null) { Check(false, $"{style}: the locks are not seen"); continue; }
            Vector2 Switch() => list.GetGlobalTransform() * (list.Of("lock/1")!.Value.Position + new Vector2(PartStyles.Now.Of(Parts.Locks).Inset + 8, list.Of("lock/1")!.Value.Size.Y / 2));
            string Stands(string what) => $"{style}, {what}: on {Pieces().On}, sent {solve.Sent.Count}, asked {locks.Question?.Words ?? "nothing"}, the keyboard at {Keys()}"; bool Asked() => locks.Question is { Answers: ["Open"] } && Keys() == "LocksLeave";

            // Opening: a click and a double click ask, and the answer that has the keyboard leaves the lock.
            foreach (bool twice in new[] { false, true })
            {
                int sent = solve.Sent.Count; Rect2 was = list.Of("lock/1")!.Value; Vector2 place = list.GlobalPosition; await Click(Switch(), twice); await Frames(3);
                Check(Asked() && Pieces().On && solve.Sent.Count == sent, Stands(twice ? "a double click" : "a click")); Check(list.Of("lock/1") == was && list.GlobalPosition == place, $"{style}: the row moved under the pointer for the question");
                await Press(Key.Enter); await Frames(3); Check(locks.Question == null && Pieces().On && solve.Sent.Count == sent && Keys() == "LocksRows", Stands("Enter at once"));
                await Click(Switch()); await Frames(3); await Press(Key.Escape); await Frames(3); Check(locks.Question == null && Pieces().On && solve.Sent.Count == sent && Keys() == "LocksRows", Stands("Escape"));
            }
            // By keys: the second answer opens, and closing asks nothing.
            list.GrabFocus(); list.Choose("lock/1"); await Press(Key.Space); await Frames(3); Check(Asked(), Stands("Space")); await Press(Key.Tab); Check(Keys() == "LocksAnswer0", Stands("Tab")); int before = solve.Sent.Count; await Press(Key.Enter); await Frames(3);
            Check(!Pieces().On && solve.Sent.Count == before + 1 && Keys() == "LocksRows", Stands("the solver's own answer")); await Press(Key.Space); Check(Pieces().On && locks.Question == null, Stands("closing"));

            // A lock that is dragged out of the list is no press of its switch.
            before = solve.Sent.Count; Vector2 from = Switch(), to = new(700, 420); Move(from); Button(from, true); for (int i = 1; i <= 5; i++) { Move(from.Lerp(to, i / 5f), MouseButtonMask.Left); await Frames(1); } Button(to, false); await Frames(3);
            Check(dropped is { Key: "lock/1" } && locks.Question == null && solve.Sent.Count == before, Stands($"dragged out: {dropped}")); dropped = null;

            // What is typed is no key of the list, Escape leaves it, and no half-typed line goes along into another solve.
            list.GrabFocus(); list.Choose("lock/1"); var line = (LineEdit)panel.FindChild("LocksField", true, false); await Press(Key.F2); await Frames(3); Check(line.IsVisibleInTree() && line.HasFocus() && line.Text == "Pieces", Stands("F2, with " + line.Text));
            await Press(Key.G, "g"); Check(line.Text == "g" && line.HasFocus(), Stands($"a letter: \"{line.Text}\"")); await Press(Key.Escape); await Frames(3); Check(!line.IsVisibleInTree() && Keys() == "LocksRows" && Pieces().Name == "Pieces", Stands("Escape from the name"));
            await Press(Key.F2); await Frames(3); panel.Forget(); await Frames(2); Check(!line.IsVisibleInTree() && line.Text == "", Stands("another solve, with a half-typed line"));
            await Click(Switch()); await Frames(3); Check(Asked(), Stands("before another solve")); solve.Opening += "x"; solve.Tell(); await Frames(5); Check(locks.Question == null && Keys() != "LocksLeave" && Pieces().On && list.Of("lock/1") != null, Stands("another solve under a question"));
        }

        // Eight pinned pages: the tabs stay in the part, and each has its own.
        Check(pages.SetCap(PiecePages.MaxCap) == null, "eight pages are not allowed"); pages.Choose(7, null); for (int piece = 20; piece < 27; piece++) Check(pages.Pin(piece) == null, "a page was not pinned"); await Frames(3); frame.ShowPart(Parts.Piece); await Rest(); var tabs = (ScrollContainer)page.FindChild("PieceTabs", true, false);
        Check(pages.Tabs.Count == 8 && tabs.GetChild(0) is HBoxContainer all && all.GetChildCount() == 8 && page.GetGlobalRect().Grow(1).Encloses(tabs.GetGlobalRect()), $"{pages.Tabs.Count} pages in {tabs.GetGlobalRect()} of {page.GetGlobalRect()}");

        // What a part threw while it was told of a change is kept there, and the window goes on without it.
        Check(Safe.Failures == 0, "a part failed: " + Safe.Log.FirstOrDefault());
        step.QueueFree(); PartStyles.Put(new PlainStyle(frame.Tokens, null)); session.QueueFree(); await Frames(2);
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_P5_LOCKS_PASS looked={looked}");
    }
}
