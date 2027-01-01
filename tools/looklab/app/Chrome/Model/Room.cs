using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// The rooms of the one main window (ADR-D01.36, revision 7). In Solve the two main views are large; in the other three their own work
// fills the window and the views are one live picture in a corner. A room changes places and never what a command does (ADR-D01.39).
public enum Room { Solve, Write, Research, Review }

public static class Rooms
{
    // The ids are those of the layouts from before revision 7, so that everything that was stored or written with them still opens.
    private static readonly (Room Room, string Id, string Name, string Main)[] Table =
    {
        (Room.Solve, "solve", "Solve", Seats.Views), (Room.Write, "script", "Write", Seats.Page),
        (Room.Research, "analyse", "Research", Seats.Page), (Room.Review, "finish-", "Review", Seats.Page),
    };
    // The layout of the lessons from before: it is Solve with Help open.
    public const string Lessons = "reference";
    // The one row that changes a room (ADR-D03.7): it has no undo, and no history keeps the change.
    public const string Row = "work.layout.set", Argument = "layout:";

    public static readonly IReadOnlyList<Room> All = Array.AsReadOnly(Table.Select(row => row.Room).ToArray());
    public static string Id(Room room) => Table[(int)room].Id;
    public static string Name(Room room) => Table[(int)room].Name;
    // The seat that a room is for. It keeps the most of the window.
    public static string MainSeat(Room room) => Table[(int)room].Main;
    public static string Asks(Room room) => Argument + Id(room);

    // The room of a layout, or null for one that a solver named. That one opens in Solve, whatever stands in it.
    public static Room? Of(string layout) => layout == Lessons ? Room.Solve : Table.Where(row => row.Id == layout).Select(row => (Room?)row.Room).FirstOrDefault();
    // The part that opens with the layout, or null.
    public static string? Opens(string layout) => layout == Lessons ? Parts.Help : null;
    // The room that a row asks for, or null where it asks for something else.
    public static Room? Asked(string row, string? argument) => row == Row && argument?.StartsWith(Argument, StringComparison.Ordinal) == true ? Of(argument.Substring(Argument.Length)) : null;
}
