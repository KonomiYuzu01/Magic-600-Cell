using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The plays in the window: the frame has one player for all its parts, and a clock that stands still while nothing plays. A part that the frame holds and
// that is IPlayed is attached when it comes; a layer, or a detail with a name of its own, attaches itself: frame.Plays.Attach("window.over", this).
public sealed partial class ChromeFrame
{
    private Player? player; private PlayClock? playClock;
    // Nobody who plays, no player: an event then costs one look at a null.
    public Player Plays
    {
        get
        {
            if (player != null) return player; playClock = new PlayClock(this); player = playClock.Player; AddChild(playClock, false, InternalMode.Back); return player;
        }
    }

    // Counts from now on when each picture of a play is shown, into this file (S7.12). The program asks for it when it is started with `-- --play-times <file>`.
    public PlayTimes CountPlays(string file) { _ = Plays; return playClock!.Count(new PlayTimes(file, PlayClock.Machine)); }
    // How fast the plays go: 1, or a tenth of it on the bench. It may change at any time, and nothing jumps.
    internal double PlayPace { get => playClock?.Pace ?? 1; set { _ = Plays; playClock!.Pace = value; } }
    // The parts that play by themselves.
    internal IEnumerable<string> PlayingParts => player?.Who ?? Enumerable.Empty<string>();
    // Whether the window asks for frames because of a play.
    internal bool PlaysAwake => playClock?.IsProcessing() == true;

    // What the solver pressed, before the program has done it: the key answers at once.
    public void Pressed(string part, string? point = null) => player?.Press(part, point);
    // Another solve, another room, another style: what plays stands at its end.
    public void CutPlays() => player?.Cut();

    // The part with its control, whatever name the frame holds it under.
    private Control? BodyOf(string part) => PartsNow().FirstOrDefault(one => one.Id == part).Body is { } body && body.IsVisibleInTree() ? body : null;
    private readonly HashSet<string> middles = new(StringComparer.Ordinal);
    private PartPoint? PlaceOf(string part, string point)
    {
        if (BodyOf(part) is not { } body) return null; var size = new PartSize((int)body.Size.X, (int)body.Size.Y); IPartForm form = PartStyles.Now.Form(part); string name = point;
        // A part that lacks the point gives its middle, and the log says it once (S7.2).
        if (Parts.Of(part) != null && !Parts.HasPoint(part, point)) { name = "centre"; if (point != name && middles.Add(part + "." + point)) GD.Print($"a play asks for the point {point} of {part}, and gets its middle"); }
        PartPoint at = form.Point(name, size); Vector2 on = body.GetGlobalRect().Position - GlobalPosition; return new PartPoint(on.X + at.X, on.Y + at.Y);
    }

    // Asks for frames, and looks at presses, only while something plays.
    private sealed partial class PlayClock : Node
    {
        private readonly ChromeFrame frame; private readonly Player player; private bool awake; private double pace = 1, since = Machine(), stood; private PlayTimes? times;
        public Player Player => player;
        // The clock of the machine in seconds, which PresentMon's list has too.
        public static double Machine() => Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency;
        private double Clock() => stood + (Machine() - since) * pace;
        public double Pace { get => pace; set { double now = Machine(); stood += (now - since) * pace; since = now; pace = value; } }
        public PlayClock(ChromeFrame frame) { this.frame = frame; player = new Player(Clock, () => PartStyles.Now) { Where = frame.PlaceOf }; Name = "PlayClock"; player.Woke += Wake; }
        public PlayTimes Count(PlayTimes counter) { Uncount(); times = player.Times = counter; RenderingServer.FramePostDraw += Shown; return counter; }
        private void Uncount() { if (times == null) return; RenderingServer.FramePostDraw -= Shown; player.Times = null; times.Close(); times = null; }
        // After the engine has handed the picture over to be shown.
        private void Shown() => times?.Shown(player.Runs);
        private void Wake(bool on) { awake = on; SetProcess(on); SetProcessInput(on); }
        public override void _Ready() => Wake(player.Runs);
        public override void _EnterTree() 
        {
            PartStyles.Changed += player.Cut;
            frame.WorkspaceSelected += Left;
        }
        public override void _ExitTree() { PartStyles.Changed -= player.Cut; frame.WorkspaceSelected -= Left; player.Cut(); Uncount(); }
        private void Left(string _) => player.Cut();
        public override void _Process(double delta) { if (awake) player.Tick(); }

        // A press on a part that plays ends the play (S7.5). It takes nothing: the press goes on to the part.
        public override void _Input(InputEvent input)
        {
            if (!awake) return; Control? on = null;
            if (input is InputEventMouseButton { Pressed: true } mouse) { foreach (var (id, body) in frame.PartsNow()) if (body.IsVisibleInTree() && body.GetGlobalRect().HasPoint(mouse.GlobalPosition)) player.Press(id); }
            else if (input is InputEventKey { Pressed: true, Echo: false } && (on = GetViewport().GuiGetFocusOwner()) != null) { foreach (var (id, body) in frame.PartsNow()) if (body == on || body.IsAncestorOf(on)) player.Press(id); }
        }
    }
}
