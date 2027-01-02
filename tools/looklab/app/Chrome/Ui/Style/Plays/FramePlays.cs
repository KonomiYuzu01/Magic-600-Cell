using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The plays in the window: the frame has one player for all its parts, and a clock that stands still while nothing plays. A part that the frame holds and
// that is IPlayed is attached when it comes; a layer, or a detail with a name of its own, attaches itself: frame.Plays.Attach("window.over", this).
public sealed partial class ChromeFrame
{
    private Player? player;
    // Nobody who plays, no player: an event then costs one look at a null.
    public Player Plays
    {
        get
        {
            if (player != null) return player; player = new Player(() => Time.GetTicksUsec() / 1e6, () => PartStyles.Now) { Where = PlaceOf };
            AddChild(new PlayClock(this, player), false, InternalMode.Back); return player;
        }
    }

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
        private readonly ChromeFrame frame; private readonly Player player; private bool awake;
        public PlayClock(ChromeFrame frame, Player player) { this.frame = frame; this.player = player; Name = "PlayClock"; player.Woke += Wake; }
        private void Wake(bool on) { awake = on; SetProcess(on); SetProcessInput(on); }
        public override void _Ready() => Wake(player.Runs);
        public override void _EnterTree() 
        {
            PartStyles.Changed += player.Cut;
            frame.WorkspaceSelected += Left;
        }
        public override void _ExitTree() { PartStyles.Changed -= player.Cut; frame.WorkspaceSelected -= Left; player.Cut(); }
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
