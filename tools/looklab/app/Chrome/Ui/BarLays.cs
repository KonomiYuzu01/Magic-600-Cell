namespace Magic600.Chrome;

// Which style lays the frame's bar (ChromeFrame.BarForm), without Godot so that it is tested: the one on screen, unless its plans could not be laid
// out in this window (FrameSeats.PutPlansAway). That one lays no bar either: the window stands as the solver arranged it until another style is chosen.
public static class BarLays
{
    public static T? By<T>(T? now, T? unlaid) where T : class => now is null || ReferenceEquals(now, unlaid) ? null : now;
}
