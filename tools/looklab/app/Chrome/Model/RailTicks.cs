namespace Magic600.Chrome;

// ADR-D03 D17 (ADR-D03.31, .63): the orbit rail's tick arm, which exists for the glance test's comparison only. With
// the arm on, a tick stands at the boundary before every fifth cell of the rail, in the rail's draw order: before the
// cells at 5, 10 and so on. The rail's default is no ticks.
public static class RailTicks
{
    public const int Every = 5;
    public static bool Before(int index) => index > 0 && index % Every == 0;
}
