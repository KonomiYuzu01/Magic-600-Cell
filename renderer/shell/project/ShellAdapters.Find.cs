using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

internal static partial class ShellAdapters
{
    public static FindAdapter Find { get; } = new();
}

/// <summary>K2 gap package 12: a piece or a place by its name (<see cref="SolveFind"/>), from the palette or the inspector's field.
/// A found piece is selected as by a click, where the picture has it. A found place has a ring in both views until the next
/// click. No row goes to the session, and a view turns only when it was named (a chart that does not turn is moved). The row orbit.unfinished.next selects the next
/// unfinished piece of an orbit in the same way.</summary>
internal sealed class FindAdapter : IShellAdapter
{
    private const string NextRow = Found.NextRow;
    private readonly SolveFind _find = new();
    private readonly FoundSight _sight = new();
    private AdapterSeat? _seat;
    private StripMarks? _ring;
    private LineEdit? _field;
    private HelpCatalog? _help;
    private int _clicks;
    private ulong _adopted;
    // The solver was typing in the editor when they opened the palette for this find.
    private bool _typing;

    public string? Missing => null;

    /// <summary>Whether what the solver asked for is not selected yet.</summary>
    public bool Seeks => _find.Seeks;

    /// <summary>The cell of the found place, which Local frames as the cell of a picked sticker, or null.</summary>
    public int? Cell => _find.Place?.Cell;

    /// <summary>The stickers of the found place, whose ring is in the views, or null.</summary>
    public IReadOnlyList<int>? Slots => _find.Place?.Slots;

    public void Attach(AdapterSeat seat)
    {
        if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero) return;
        _seat = seat;
        var ring = _ring = new StripMarks(() => seat.Frame.Tokens) { Name = "FoundPlace" };
        seat.Frame.OnViews.AddChild(ring); seat.Frame.OnViews.MoveChild(ring, 0);
        seat.Feed.Received += _find.Take;
        seat.Feed.Closed += _find.Close;
        seat.Frame.Rebuilt += Entries;
        seat.Frame.Recoloured += ring.QueueRedraw;
        if (seat.Feed.Last is { } last) _find.Take(last);
        Entries();
    }

    public void Detach()
    {
        if (_seat is { } seat && _ring is { } ring)
        {
            seat.Feed.Received -= _find.Take;
            seat.Feed.Closed -= _find.Close;
            seat.Frame.Rebuilt -= Entries;
            seat.Frame.Recoloured -= ring.QueueRedraw;
        }
        _find.Close();
        _sight.Follow(null);
        (_seat, _ring, _field) = (null, null, null);
    }

    private static CommandPalette? Palette(AdapterSeat seat) => seat.Frame.Overlays.GetChildren().OfType<CommandPalette>().FirstOrDefault();

    // Q3.2: the one unified finder (commands, pieces, places, caps, scripts, macros, help) wired onto CommandPalette,
    // and the old Find field opens this one instead of running a second search.
    private void Entries()
    {
        if (_seat is not { } seat) return;
        if (Palette(seat) is { } palette)
        {
            palette.Model.Forms = LiveArguments.Form;
            palette.Model.Finder = (query, wanted) => FinderSources.Search(query, wanted, PlaceNames.Beginning, CapLabel, OpenScripts(), ReadMacros(), HelpOf(seat), seat.Frame.Ways(), ShellAdapters.Editor.Panel?.Tools.Names, true);
            palette.Model.Complete = (field, typed) => FinderSources.Names(field, typed, PlaceNames.Beginning);
            palette.Model.Prerequisite = (row, why) => LivePrerequisite(seat, row, why);
            // A file is typed by the rule of a typed line, and asked for in the window's one dialog; a unit has its own rule and none.
            palette.ResolveFile = SessionServices.Typed;
            palette.Files = FileDialogs.Files;
            // What the frame says of a run: a refused one leaves the palette open, with the sentence and what was typed.
            palette.Notices = () => (seat.Frame.Said, seat.Frame.Message, seat.Frame.MessageWarns);
        }
        if (_field != null || seat.Frame.FindChild("InspectorStrip", true, false) is not InspectorStrip strip) return;
        var field = _field = new PlainField { Name = "FindField", PlaceholderText = "Find (Ctrl+K)", TooltipText = "Find commands, pieces, caps (C58, or 57 as in a script), scripts, macros and help (Ctrl+K)", CustomMinimumSize = new Vector2(220, 0) };
        PlainField.Search(field);
        PlainField.Asks(field, (text, byKeyboard) => OpenUnified(seat, text, byKeyboard));
        strip.Model.Changed += () => field.Visible = strip.Model.Piece == null;
        // The strip keeps the field's height without it, so the views below do not move with a selection.
        field.MinimumSizeChanged += () => strip.Tools.CustomMinimumSize = new Vector2(0, field.GetCombinedMinimumSize().Y);
        strip.Tools.AddChild(field);
    }

    private void OpenUnified(AdapterSeat seat, string text, bool byKeyboard)
    {
        if (_field is { } field && GodotObject.IsInstanceValid(field)) { field.Clear(); field.ReleaseFocus(); }
        if (Palette(seat) is { } palette) palette.OpenWith(text, byKeyboard);
    }

    private static string CapLabel(int cap) =>
        D02.ShellJumble.Host?.CapMap.Map.Map is { } map ? CapPrompt.Label(map, cap) : CapNaming.Cell(cap);

    // The open scripts, each with the word that names its tab alone.
    private static IEnumerable<(string Word, string Name)> OpenScripts()
    {
        var open = ShellAdapters.Services.Set.Documents;
        return open.Where(doc => doc.Kind == DocumentKind.Script)
            .Select(doc => (open.Count(other => other.Id == doc.Name || string.Equals(other.Name, doc.Name, StringComparison.OrdinalIgnoreCase)) == 1 ? doc.Name : doc.Id, doc.Name));
    }

    private static IEnumerable<string> ReadMacros() => ShellAdapters.Macros.KnownNames();

    private HelpCatalog? HelpOf(AdapterSeat seat)
    {
        if (_help != null) return _help;
        if (ShellChrome.DesignFolder() is not { } folder) return null;
        string glossary = System.IO.Path.Combine(folder, "glossary-terms.json"), figures = System.IO.Path.Combine(folder, "help-figures.json");
        return System.IO.File.Exists(glossary) && System.IO.File.Exists(figures) ? _help = HelpCatalog.Load(glossary, figures, seat.Registry) : null;
    }

    private static PalettePrerequisite? LivePrerequisite(AdapterSeat seat, PaletteRow row, string? why)
    {
        if (string.IsNullOrEmpty(why)) return null;
        if (why.Contains("history", StringComparison.OrdinalIgnoreCase) && (why.Contains("not open", StringComparison.OrdinalIgnoreCase) || why.Contains("no history", StringComparison.OrdinalIgnoreCase)))
            return seat.Registry.Commands.ContainsKey(SolveHistory.OpenRow) ? new PalettePrerequisite(why, "Open History first", SolveHistory.OpenRow) : null;
        return null;
    }

    public bool Handles(string command, string? argument) => _seat != null && command is Found.Row or NextRow || _seat != null && SeatWays.Asked(command, argument) != null;

    public string? Unavailable(string command, string? argument) => SeatWays.Asked(command, argument) is { } part ? _seat?.Frame.Ways().Any(one => one.Id == part) == true ? null : "this window has no such part" : !_find.Open ? SessionRows.NoSession : command == Found.Row ? null
        : _find.Jumble ? SolveRail.JumbleOff : Orbit(argument, out _);

    // The orbit of the argument, or the working orbit: why there is none, or null with the orbit.
    private static string? Orbit(string? argument, out int? orbit)
    {
        orbit = ShellAdapters.Filters.Orbit;
        return argument != null ? SolveFilter.WorkingOrbit(argument, out orbit) : orbit == null ? "there is no working orbit" : null;
    }

    public void Execute(string command, string? argument, UserEvent? asked)
    {
        if (_seat is not { } seat) return;
        // A part of the window comes to the front where it stands: nothing of the solve is asked for.
        if (SeatWays.Asked(command, argument) is { } part) { seat.Frame.ShowPart(part); return; }
        _typing = asked is { Input: "command palette" } && Palette(seat)?.Model.From?.Contains(Editor.EditorPlace.Pane) == true;
        if (command == NextRow)
        {
            if ((seat.Prepare() ?? Orbit(argument, out _)) is { } no) { Say(seat, no, true, NextRow); return; }
            Clicked();
            if (Orbit(argument, out var orbit) is null) _find.AskNext(orbit!.Value, (int?)D02.ShellPick.Selection?.Piece);
            Try(seat);
            return;
        }
        if ((SolveFind.Read(argument).Name.Length == 0 ? "it takes " + Found.Form : seat.Prepare()) is { } why) { Say(seat, why, true); return; }
        Clicked();
        seat.Evidence?.Invoke(13, 0, 0);
        _sight.Follow(null);
        _find.Ask(argument, _field?.Text);
        Try(seat);
    }

    public void Step(ulong adopted)
    {
        if (_seat is not { } seat) return;
        _adopted = adopted;
        Clicked();
        if (_field is { } field && GodotObject.IsInstanceValid(field) && field.HasFocus()) _find.Typing(field.Text);
        if (Palette(seat) is { IsOpen: true } openPalette && openPalette.Query.HasFocus()) _find.Typing(openPalette.Query.Text);
        // A reading would end the keys on their way.
        if (!D02.ShellTurn.Runs && !seat.Waits() && D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count == 0) Try(seat);
        Ring(seat);
        if (_sight.Piece != null) Sight(seat);
    }

    // For the private record of a unit alone: which views show the piece that was found by its name, while it stays selected.
    private void Sight(AdapterSeat seat)
    {
        if (D02.ShellPick.Selection?.Piece != (uint?)_sight.Piece) { _sight.Follow(null); return; }
        if (D02.ShellPick.Places.Of(_sight.Piece!.Value) is not { Slots: { } slots } place || place.Revision != _adopted || ShellAdapters.Strip.Places() is not { } tables) return;
        int views = 0;
        foreach (var pane in seat.Panes(tables.Core).Whole)
            if (slots.Any(slot => tables.Core.Place(slot, pane.View) != null)) views |= pane.Name == "Global" ? FoundSight.Global : FoundSight.Local;
        if (_sight.Step(_adopted, views) && tables.Core.PlaceOf(slots) is { } at)
            seat.Evidence?.Invoke(14, (long)_adopted, FoundSight.Told(place.Piece, at, views));
    }

    private void Clicked()
    {
        if (D02.ShellPick.Clicks != _clicks) { _find.Drop(); _clicks = D02.ShellPick.Clicks; }
    }

    private void Try(AdapterSeat seat)
    {
        if (seat.Library is not { } library) return;
        SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment at) where T : class => library.SolveRead(seat.Host, request, at) is var answer && seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;
        bool selected = false;
        if (_find.StepNext(Read, piece => selected = Show(seat, library, new Found("piece", piece, "", [], null, null, null), null)) is { } next) Say(seat, next.Text, next.Refused, NextRow);
        if (selected) Back(seat);
        string? turn = null;
        var said = _find.Step(Read, (found, view) =>
        {
            if (!Show(seat, library, found, turn = view)) return false;
            if (seat.Evidence != null && found.Kind == "piece") _sight.Follow(found.Id);
            return true;
        });
        if (said is not { } end) return;
        // What a view does not show is said in one sentence: which piece or place it is, also under the name that was typed, and its cell.
        Say(seat, end.Refused || !Turn(seat, turn) ? end.Text : Outside(end.Text[..end.Text.IndexOf(':')], (D02.ShellPick.Selection?.Cell ?? Cell)!.Value), end.Refused);
        if (end.Refused) return;
        if (_field is { } field && GodotObject.IsInstanceValid(field)) { field.Clear(); field.ReleaseFocus(); }
        Back(seat);
    }

    private static string Outside(string what, int cell) => $"{what}{(what.Contains(' ') ? "," : " is")} on {CapNaming.Cell(cell)}, outside Global's picture";

    // What was found is there for the keys of a view, so the view that was chosen last has the keyboard again, unless the solver went on
    // to another text or panel meanwhile, or wrote in the editor: the next letters would turn the puzzle.
    private void Back(AdapterSeat seat)
    {
        var owner = seat.Frame.GetViewport()?.GuiGetFocusOwner();
        if (seat.Frame.Choice?.Back(_typing || owner != null && owner != _field || seat.Frame.OpenOverlay != null, seat.Frame.LocalHide.Hidden) is { } view) seat.Frame.Choose(view);
    }

    private static void Say(AdapterSeat seat, string text, bool warning, string row = Found.Row) =>
        seat.Frame.Say(warning ? $"{seat.Registry.Commands[row].Label}: {RowWords.Plain(text)}" : text, warning);

    // The host gives the slots of a piece for the picture's own revision only, so none is shown where it was before.
    private bool Show(AdapterSeat seat, HostLibrary library, Found found, string? view)
    {
        if (view == ViewPresets.Global && ShellAdapters.Strip.Places() is null) return false;
        D02.ShellPick.Picked? picked = null;
        if (found.Kind == "piece")
        {
            var answer = library.PiecePlaces(seat.Host, _adopted, [found.Id]) == HostLibrary.Ok ? library.Answer(seat.Host) : null;
            if (seat.Follow() || answer is null || PiecePlaces.Read(answer, _adopted, [found.Id])?.Places is not [var place]) return false;
            var sticker = place.Stickers.Min();
            picked = new((uint)found.Id, (uint)sticker, (uint?)place.SlotOf(sticker), place.Lattice, view == ViewPresets.Local ? HostLibrary.Local : HostLibrary.View, _adopted);
        }
        D02.ShellPick.Choose(picked);
        _clicks = D02.ShellPick.Clicks;
        return true;
    }

    // Turns the view that the solver named to what was found. True where it stays outside Global's picture.
    private bool Turn(AdapterSeat seat, string? view)
    {
        if (view == ViewPresets.Local) D02.ShellLocal.Aim();
        return view == ViewPresets.Global && (D02.ShellPick.Selection?.Cell ?? Cell) is { } cell && ShellAdapters.Strip.Places() != null && !Toward(seat, cell);
    }

    /// <summary>Turns Global, and no other view, so that this cell is in front. Whether it is in the picture then: a chart that does not turn is moved, and only so
    /// far. False also while the puzzle's geometry is still read.</summary>
    internal bool Toward(AdapterSeat seat, int cell)
    {
        if (ShellAdapters.Strip.Places() is not { } tables) return false;
        if (D02.ShellHopf.Drawn != D02.ShellHopf.Chain) return Bring(seat, tables.Core, cell);
        var camera = D02.ShellJumble.Camera;
        SolveFind.Toward(camera.Q, tables.Core.CellCentre(cell)).CopyTo(camera.Q, 0);
        camera.Dirty = true;
        return true;
    }

    // A chart that does not turn is moved in its pane instead, as Ctrl+drag moves it and no further. Whether the cell is in the picture then.
    private static bool Bring(AdapterSeat seat, CorePlaces core, int cell)
    {
        foreach (var pane in seat.Panes(core).Whole.Where(pane => pane.Name == "Global"))
        {
            var at = core.SeenCell(cell, pane.View);
            if (at.Kind == PlaceKind.None) return false;
            var (pan, size, from) = (D02.ShellJumble.Pan, pane.Rect.Size, D02.ShellJumble.Pan.Offset(HostLibrary.View));
            var (x, y) = SolveFind.Into(at);
            if (x != 0 || y != 0) pan.Move(HostLibrary.View, new Vector2((float)x, (float)y) * size, size, D02.ShellJumble.Zoom.Factor(HostLibrary.View));
            var by = (pan.Offset(HostLibrary.View) - from) / size;
            return at.X + by.X is >= 0 and <= 1 && at.Y + by.Y is >= 0 and <= 1;
        }
        return false;
    }

    // The ring stands on the first sticker of the place that a view draws, and follows the view.
    private void Ring(AdapterSeat seat)
    {
        if (_ring is not { } ring || !GodotObject.IsInstanceValid(ring)) return;
        ring.Visible = _find.Place != null;
        if (_find.Place is not { Slots: { } slots } || ShellAdapters.Strip.Places() is not { } tables) return;
        ring.Put(seat.Panes(tables.Core).Whole.SelectMany(pane => slots.Select(slot => tables.Core.Place(slot, pane.View)).Where(at => at != null).Take(1)
            .Select(at => (SolveOrbit.Mark, pane.Rect.Position + new Vector2((float)at!.Value.X, (float)at.Value.Y) * pane.Rect.Size, true))).ToArray());
    }
}
