using System;
using System.Globalization;

namespace Magic600.Chrome;

// ADR-D03 C25 (the learning sequence's LV1; D03-C-17): the table's camera.zoom and camera.center, read for a host
// that has a zoom and a pan (the shell, with D02 on). camera.zoom takes "in", "out" or a factor of the view's opening
// zoom ("2", "1.5"), after the view's name where one is named ("local in", or "local:in" as a typed line joins its
// words); with no view named it is the view the keys go to. "in" and "out" are one notch of the wheel and a factor is
// the notches from the present zoom to it, so the row zooms by the wheel's own steps and within its limits.
// camera.center puts the view's picture back in the middle of its pane, which is the way back from a pan; it takes
// the view's name or nothing. A cell to centre on is not read: no view of this build turns to a cell by a row.
// The class reads and computes; the host moves the view. Neither row touches the puzzle's state.
public sealed record ZoomAsk(string? View, int Notch, double? Factor);

public static class CameraRows
{
    public const string ZoomRow = "camera.zoom", CenterRow = "camera.center";
    public const string ResetRow = "view.reset";
    public const string ZoomForm = "it takes in, out or a factor of the opening zoom such as 2, after global or local where a view is named";
    public const string CenterForm = "it takes global or local, or nothing for the view the keys go to; to see a cell, select a sticker of it: Local shows it";

    private static string[] Words(string? argument) => (argument ?? "").Split(new[] { ' ', ':' }, StringSplitOptions.RemoveEmptyEntries);
    private static string? ViewOf(string word) => word.ToLowerInvariant() switch { ViewPresets.Global => ViewPresets.Global, ViewPresets.Local => ViewPresets.Local, _ => null };

    public static string Title(string view) => view == ViewPresets.Local ? "Local" : "Global";
    public static string Number(double value) => Math.Round(value, 2).ToString("0.##", CultureInfo.InvariantCulture);
    public static string Times(double factor) => Number(factor) + " times its opening zoom";

    // The zoom the argument asks for, or null where it is in no form the row takes.
    public static ZoomAsk? Zoom(string? argument)
    {
        string[] words = Words(argument);
        string? view = words.Length == 2 ? ViewOf(words[0]) : null;
        if (words.Length == 0 || words.Length > 2 || (words.Length == 2 && view == null)) return null;
        string scale = words[^1].ToLowerInvariant();
        if (scale == "in") return new ZoomAsk(view, 1, null);
        if (scale == "out") return new ZoomAsk(view, -1, null);
        return double.TryParse(scale, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out double factor) && factor > 0 ? new ZoomAsk(view, 0, factor) : null;
    }

    // The wheel notches from the view's present zoom to the asked one: one in or out, or the notches to the factor.
    public static double Notches(ZoomAsk ask, double present, double step) => ask.Factor is double factor ? Math.Log(factor / present) / Math.Log(step) : ask.Notch;

    // Why the row cannot zoom now, or null: its form, a factor outside the wheel's limits, a view that is at the
    // factor already, or one at the limit a notch would pass. `present` is a view's zoom as a factor of its opening.
    public static string? ZoomReason(string? argument, string routed, Func<string, double> present, double min, double max)
    {
        if (Zoom(argument) is not { } ask) return ZoomForm;
        string view = ask.View ?? routed; double now = present(view);
        if (ask.Factor is double factor)
            return factor < min || factor > max ? $"the zoom stays between {Number(min)} and {Number(max)} times the opening zoom"
                : Math.Abs(factor - now) < 1e-6 ? $"{Title(view)} is at {Times(now)} already" : null;
        return ask.Notch > 0 && now >= max ? $"{Title(view)} is at its largest zoom, {Times(max)}"
            : ask.Notch < 0 && now <= min ? $"{Title(view)} is at its smallest zoom, {Times(min)}" : null;
    }

    public static string Zoomed(string view, double factor) => $"{Title(view)}: zoom {Times(factor)}";

    // The view the centre row names (null: the one the keys go to); false for anything else, a cell included.
    public static bool Center(string? argument, out string? view)
    {
        string[] words = Words(argument); view = words.Length == 1 ? ViewOf(words[0]) : null;
        return words.Length == 0 || view != null;
    }

    // Why the row cannot centre now, or null: its form, or a view whose picture has not been moved.
    public static string? CenterReason(string? argument, string routed, Func<string, bool> panned)
    {
        if (!Center(argument, out string? named)) return CenterForm;
        string view = named ?? routed;
        return panned(view) ? null : $"{Title(view)}'s picture is in the middle of its pane already";
    }

    // K2 P4-09, Reset view: the view's turn, spin, zoom and pan go back to the opening picture. It runs whether or not the
    // view has moved: a reason would hand its key to the session's router, which has another row on it.
    public const string ResetForm = "it takes global or local, or nothing for the view the keys go to";
    public static string? ResetReason(string? argument, bool localDrawn) =>
        !Center(argument, out string? view) ? ResetForm : view == ViewPresets.Local && !localDrawn ? ViewPanes.NotDrawn : null;

    // The view a reset acts on: the one it names, or the one the keys go to.
    public static string Resets(string? argument, string routed) => Center(argument, out string? view) && view != null ? view : routed;

    // Linked views turn with one camera, so a reset of either turns both back; the zoom and the pan are its own view's.
    public static string Opened(string view, bool linked) => $"{Title(view)}: the opening view is back"
        + (linked ? $", and {Title(view == ViewPresets.Local ? ViewPresets.Global : ViewPresets.Local)} turned with it" : "");

    public static string Centred(string view) => $"{Title(view)}: the picture is back in the middle of its pane";
}

// ADR-D03 C25: what the table's object.locate selects on sample data: a piece ("pc0012") or a position ("p0012") of
// the working orbit. It is the sample's selection. Both views outline it through the block map's layer, with the
// placeholder a named block's outline has (BlockPlaces.Role), and object.inspect names it. A piece is outlined where
// it is now, so the outline follows a commit; a position is outlined where it lies.
public sealed record LocatedObject(int Orbit, bool IsPiece, int Index)
{
    public string Name => IsPiece ? OrbitAtlas.Piece(Index) : OrbitAtlas.Position(Index);

    // The position the outline is drawn at: the piece's present place, or the position itself.
    public int Place(SolvingState state) => IsPiece ? BlockPlaces.Where(state, Orbit, Index) : Index;
}

public static class ObjectRows
{
    public const string LocateRow = "object.locate", InspectRow = "object.inspect", ClearRow = "object.inspect.clear";
    // The located object's box in a view's block map. No Library record has this name: a name holds no colon
    // (LibraryModel.NameRule).
    public const string Mark = ":located";
    // K2 P0 (R6 of ADR-D03's acceptance): schematic, as the palette's forms are: it offers no piece and no position.
    public const string Form = "it takes a piece pc#### or a position p#### of the working orbit";
    public const string Nothing = "nothing is selected; object.locate with a piece or a position selects one";

    // The piece or the position the argument names in the state's working orbit, or null: "pc" and digits is a piece,
    // "p" and digits a position, each below the orbit's count. The table's row also takes a view after the object
    // ("pc0012 local", or "pc0012:local" as a typed line joins its words): the name of a view is read and not
    // needed, since both views outline the object.
    public static LocatedObject? Read(SolvingState state, string? argument)
    {
        string[] words = (argument ?? "").Split(new[] { ' ', ':' }, StringSplitOptions.RemoveEmptyEntries);
        if (words.Length == 0 || words.Length > 2 || (words.Length == 2 && words[1].ToLowerInvariant() is not (ViewPresets.Global or ViewPresets.Local))) return null;
        string text = words[0];
        bool piece = text.StartsWith("pc", StringComparison.Ordinal);
        string digits = piece ? text.Substring(2) : text.StartsWith('p') ? text.Substring(1) : "";
        return digits.Length > 0 && int.TryParse(digits, NumberStyles.None, CultureInfo.InvariantCulture, out int index) && index < state.Facts.Pieces
            ? new LocatedObject(state.Orbit, piece, index) : null;
    }

    // Why the argument names nothing to locate, or null.
    public static string? Reason(SolvingState state, string? argument) =>
        Read(state, argument) != null ? null : string.IsNullOrWhiteSpace(argument) ? Form : $"{OrbitAtlas.Name(state.Orbit)} has no {argument!.Trim()}; {Form}";

    // The identity and the position of an object, as the status line says them. A piece: where it is, and its Home
    // when it is elsewhere. A position: the piece it holds, and whether that is its own.
    public static string Line(SolvingState state, LocatedObject located)
    {
        string orbit = OrbitAtlas.Name(located.Orbit);
        if (located.IsPiece)
        {
            int at = BlockPlaces.Where(state, located.Orbit, located.Index);
            return at == located.Index ? $"{located.Name} of {orbit} is at Home, {OrbitAtlas.Position(at)}"
                : $"{located.Name} of {orbit} is at {OrbitAtlas.Position(at)}; its Home is {OrbitAtlas.Position(located.Index)}";
        }
        int held = Held(state, located.Orbit, located.Index);
        return held == located.Index ? $"{located.Name} of {orbit} holds its own piece, {OrbitAtlas.Piece(held)}"
            : $"{located.Name} of {orbit} holds {OrbitAtlas.Piece(held)}; its own piece is at {OrbitAtlas.Position(BlockPlaces.Where(state, located.Orbit, located.Index))}";
    }

    // What object.locate says when it has selected the object: the same line, headed as the selection.
    public const string SaidHead = "Located: ";
    public static string Said(SolvingState state, LocatedObject located) => SaidHead + Line(state, located);

    // The piece a position of an orbit holds now: its own unless the state displaces it.
    public static int Held(SolvingState state, int orbit, int position) => state.Displaced(orbit).TryGetValue(position, out int piece) ? piece : position;

    // The located object's mark in a view, or none where the view does not show its place or no projection is given.
    public static BlockMark? MarkOf(SolvingState state, LocatedObject? located, Func<int, int, (double X, double Y)?>? project) =>
        located != null && project?.Invoke(located.Orbit, located.Place(state)) is { } at ? new BlockMark(Mark, BlockKind.Named, true, located.Index, at.X, at.Y) : null;
}
