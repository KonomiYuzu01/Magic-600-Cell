using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// Which part stands where, in a style that has floor plans (ADR-D01.85; the arrangement of `plain` is the solver's own, a FrameModel). Every
// part that the window has is in one seat and in one only: where the plan puts it, or, for one that the plan does not name, as a tab in the
// seat that it belongs to, or in the drawer of that seat. Several parts of a seat are tabs, and each seat keeps the one that was last in front.

// One seat with what stands in it. Front is the part on the screen, or null for a seat that is empty. An open drawer has a place; a closed
// one has none, and its parts wait in it.
public sealed record SeatNow(string Key, Place Place, IReadOnlyList<string> Parts, string? Front, bool Drawer, bool Open)
{
    public bool Shows(string part) => Open && Front == part;
}

public sealed class Seating
{
    // The parts of the window, with the seat that each belongs to, in the order in which they came.
    private readonly List<(string Part, string Home)> parts = new();
    private readonly Dictionary<string, string> front = new(StringComparer.Ordinal);
    private Places? places;

    // Whether a part has something to show, or null: then each has. One that has nothing is in no seat but in its drawer.
    public Func<string, bool>? Filled { get; set; }
    private bool Full(string part) => Filled?.Invoke(part) != false;

    public IReadOnlyList<SeatNow> Now { get; private set; } = Array.Empty<SeatNow>();
    // The seat whose drawer is open, or null. There is one at a time.
    public string? Drawer { get; private set; }

    public bool Has(string part) => parts.Any(one => one.Part == part);
    // Another part, once: one that is there twice would have two carets, and a change in one would not be in the other.
    public void Put(string part, string home)
    {
        if (Has(part)) throw new ArgumentException(part + " is in the window already");
        if (!Seats.All.Contains(home)) throw new ArgumentException($"{part} belongs to no seat: {home}");
        parts.Add((part, home)); Again();
    }
    public bool Remove(string part) { bool was = parts.RemoveAll(one => one.Part == part) > 0; if (was) Again(); return was; }

    // Another layout: another window size, room or style.
    public IReadOnlyList<SeatNow> Take(Places next) { places = next; Again(); return Now; }

    public SeatNow? Of(string part) => Now.FirstOrDefault(seat => seat.Parts.Contains(part));
    // Whether the part is on the screen.
    public bool Shows(string part) => Of(part)?.Shows(part) == true;

    // The part comes to the front of its seat; where the seat is a drawer, that one opens and any other goes. False where the window has no
    // such part, or it is there already.
    public bool Show(string part)
    {
        if (Of(part) is not { } seat || seat.Shows(part)) return false;
        front[seat.Key] = part; if (seat.Drawer) Drawer = seat.Key;
        Again(); return true;
    }
    public bool CloseDrawer() { if (Drawer == null) return false; Drawer = null; Again(); return true; }

    private void Again()
    {
        if (places is not { } stand) return;
        var left = parts.ToList(); var seats = new List<(string Key, Place Place, List<string> Parts, bool Drawer)>();
        void Seat(Place place, bool drawer)
        {
            // A plan's two views are two places of one seat, each with its own opening.
            string key = Seats.IsView(place.Seat.Id) && place.Parts.Count > 0 ? place.Seat.Id + "." + place.Parts[0] : place.Seat.Id;
            if (drawer && seats.Any(seat => seat.Key == key)) key += ".drawer";
            var own = new List<string>();
            foreach (string part in place.Parts) if ((drawer || Seats.Stays(place.Seat.Id) || Full(part)) && left.RemoveAll(one => one.Part == part) > 0) own.Add(part);
            // A second leaf of a seat has its parts in the first: one seat is one box with tabs, unless it has two places.
            seats.Add((seats.Any(seat => seat.Key == key) ? key + "." + seats.Count : key, place, own, drawer));
        }
        foreach (Place place in stand.All) Seat(place, false);
        foreach (Place place in stand.Drawers) Seat(place, true);
        foreach ((string part, string home) in left)
        {
            // Nothing joins an opening of the core as a tab: the view would lie under it. The place of the third view is no opening itself: the
            // panes that draw beside the pair are tabs of it, each with its own.
            int at = home == Seats.Third ? seats.FindIndex(seat => !seat.Drawer && seat.Place.Parts.Contains(Parts.Further)) : Seats.IsView(home) ? -1 : seats.FindIndex(seat => seat.Place.Seat.Id == home);
            if (at >= 0 && !seats[at].Drawer && !Full(part)) at = -1;
            if (at < 0)
            {
                at = seats.FindIndex(seat => seat.Drawer && seat.Key == home + ".drawer");
                if (at < 0) { at = seats.Count; seats.Add((home + ".drawer", new Place(new Seat(home, SeatKind.Drawer), PlanSet.Drawer, default, Array.Empty<string>(), 0, null, null), new List<string>(), true)); }
            }
            seats[at].Parts.Add(part);
        }
        if (Drawer != null && !seats.Any(seat => seat.Drawer && seat.Key == Drawer && seat.Parts.Count > 0)) Drawer = null;
        Now = seats.Select(seat =>
        {
            string? shown = seat.Parts.Count == 0 ? null : front.TryGetValue(seat.Key, out string? last) && seat.Parts.Contains(last) ? last : seat.Parts[0];
            bool open = !seat.Drawer || seat.Key == Drawer;
            return new SeatNow(seat.Key, seat.Drawer ? seat.Place with { At = open && shown != null ? stand.DrawerAt(seat.Place.Seat.Id, Parts.Of(shown)?.Wants ?? new PartSize(240, 160)) : default, Z = open ? int.MaxValue : 0 } : seat.Place, seat.Parts, shown, seat.Drawer, open);
        }).ToArray();
    }
}

// The forms of the parts, each with what it worked out for the size that the part has: made anew when the size or the style is another one,
// and at no other time. A form that bakes a picture does it once for each of these.
public sealed class PartForms
{
    public sealed record Made(IPartForm Form, PartSize Size, PartOutline Outline, IReadOnlyList<PaneRect> Room)
    {
        private IReadOnlyList<PaneRect>? outside;
        public IReadOnlyList<PaneRect> Outside => outside ??= Outline.Outside(Size);
    }
    private readonly Dictionary<string, (IPartStyle Style, Made Made)> made = new(StringComparer.Ordinal);
    // How many were made since the window began.
    public int Count { get; private set; }

    public Made Of(string part, PartSize size)
    {
        IPartStyle style = PartStyles.Now;
        if (made.TryGetValue(part, out var had) && ReferenceEquals(had.Style, style) && had.Made.Size == size) return had.Made;
        IPartForm form = had.Made != null && ReferenceEquals(had.Style, style) ? had.Made.Form : style.Form(part);
        var now = new Made(form, size, form.Outline(size), form.Room(size)); made[part] = (style, now); Count++;
        return now;
    }
}
