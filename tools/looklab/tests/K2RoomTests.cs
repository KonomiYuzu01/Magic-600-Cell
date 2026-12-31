using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2: what a solver could not see or read in a window of 1280 by 720. What a model can show is shown here; the rest is held in
// the source, and the pictures of the plays are its evidence.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RoomTests() => new (string, Action)[]
    {
        (nameof(K2RoomAPlaceHasTheHostsName), K2RoomAPlaceHasTheHostsName),
        (nameof(K2RoomTheScreenSaysNamesAndNoNumbers), K2RoomTheScreenSaysNamesAndNoNumbers),
        (nameof(K2RoomUseIsFollowedOnce), K2RoomUseIsFollowedOnce),
        (nameof(K2RoomALowViewFoldsItsNumbers), K2RoomALowViewFoldsItsNumbers),
        (nameof(K2RoomTheSliceLineKeepsWhatATaskNeeds), K2RoomTheSliceLineKeepsWhatATaskNeeds),
        (nameof(K2RoomTheSolverHasNoGallery), K2RoomTheSolverHasNoGallery),
        (nameof(K2RoomTheRailIsInEveryLayout), K2RoomTheRailIsInEveryLayout),
        (nameof(K2RoomNoTooltipHidesAnAnswer), K2RoomNoTooltipHidesAnAnswer),
        (nameof(K2RoomUseSaysWhatItNeeds), K2RoomUseSaysWhatItNeeds),
        (nameof(K2RoomTheNarrowLibraryIsWhole), K2RoomTheNarrowLibraryIsWhole),
    };

    private static JsonNode K2RoomNames() => JsonNode.Parse(File.ReadAllText(FileAt("tests/host_names.json")))!;

    // Never: a name that is wrong by one. The host's test holds the letters against every place, and wrote these names.
    private static void K2RoomAPlaceHasTheHostsName()
    {
        JsonNode host = K2RoomNames(); string source = Read("app/Chrome/Model/PlaceNames.cs");
        string[] letters = ((string)host["letters"]!).Split(' '); Equal(letters.Length, PlaceNames.Regions);
        for (int region = 0; region < letters.Length; region++) Equal(PlaceNames.Spell(null, 63 * PlaceNames.Regions + region), "C64." + letters[region]);
        StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); var known = host["names"]!.AsObject(); Check(known.Count >= 2 * OrbitAtlas.Count, "an orbit has no known name");
        Equal((PlaceNames.Known(20616), PlaceNames.Piece(20616), PlaceNames.Place(20616), PlaceNames.Listed(7)), (null, "20616", "20616", "pc0007"), "a name without the open solve's places");
        try
        {
            PlaceNames.Take(places);
            foreach (var (at, name) in known) { int piece = int.Parse(at); Equal((PlaceNames.Piece(piece), PlaceNames.Place(piece)), ((string)name!, "@" + (string)name!)); }
            Equal((PlaceNames.Piece(20616), PlaceNames.Known(-1), PlaceNames.Known(CorePlaces.Pieces)), ("O33.C64.d", null, null));
            Equal(Enumerable.Range(0, CorePlaces.Pieces).Select(PlaceNames.Known).Distinct().Count(), CorePlaces.Pieces, "two places have one name");
        }
        finally { PlaceNames.Take(null); }
    }

    // Never: a bare number of a piece, a place or a cell where a solver reads it.
    private static void K2RoomTheScreenSaysNamesAndNoNumbers()
    {
        StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); string Name(int at) { PlaceNames.Take(places); return PlaceNames.Piece(at); }
        try
        {
            string target = Name(431), wanted = Name(364), a = Name(115); K2StripHost host = K2StripListed();
            Equal(K2StripSays(host, "target"), $"Target @{target} holds {Name(77)}"); Equal(K2StripSays(host, "buffer_a").Split(' ')[2], "@" + a); Check(K2StripSays(host, "wanted").StartsWith("Wanted " + wanted + " ", StringComparison.Ordinal), K2StripSays(host, "wanted"));
            Equal(host.Strip.Head, $"3 ways to @{target}, the Target");
            Check(host.Strip.Cells().All(cell => !Regex.IsMatch(cell.Value + " " + cell.Detail, @"(^|\s)\d+(\s|$)")), "the strip says a bare number");
            Equal(new OrbitLine(431, 77, false).Text, $"@{target} · holds {Name(77)}"); Equal(OrbitPlace.Words(431, null), $"@{target} · holds not known");
            // A line of the orbit page is short enough for its column: a place that holds its own piece says that it is turned, and only that.
            Equal(new OrbitLine(431, 431, true).Text, $"@{target} · turned");
            K2P4InOrder(Read("app/Chrome/Ui/OrbitPage.cs"), "a longer line is cut without a word", "TooltipText = hovered >= 0 && hovered < Rows.Count ? Rows[hovered].Text + \"\\n\" + Press : Press;", "NumberKeeper.Words(this, font, size, rows[i].Text, pad, Size.X - 2 * pad)");
            Equal(new PieceInspection(20616, 27710, 27, false, null).Line, "O33.C64.d · sticker C64 · cell C28");
            Equal(StatusLine.PickName(20616, 27710, null), "O33.C64.d · sticker C64 · off lattice");
        }
        finally { PlaceNames.Take(null); }
        var plan = new LocalPlan(jumble: false); plan.Follow(null, null, null); Check(plan.Words!.StartsWith("Local shows cell C1's turning region", StringComparison.Ordinal), plan.Words!);
        Equal(MacroBlocks.Tip(new MacroBlock(new SolveTurn(-5, 4, "(0 2 1)"), false), 2), "Turn 3: cell C5, (0 2 1)");
        // The names come once the tables are read, for the solver's start alone, and the strip is written again then.
        string strip = Repo(K2P4Shell + "ShellAdapters.Strip.cs"); K2P4InOrder(strip, "the names", "if (!D02.ShellJumble.Solving) return null;", "_ = Tables();", "else PlaceNames.Take(read.Result);", "model.Placed();");
        // The host's sentences name a place as the window does.
        foreach (string file in new[] { "roles.rs", "setups.rs" }) Check(!Repo("rust/c600-command/src/layer/" + file).Contains("position {position}", StringComparison.Ordinal), file + " names a place by its number");
    }

    // After Use the filled phases come into sight, once, when they are read; a macro that is added moves nothing.
    private static void K2RoomUseIsFollowedOnce()
    {
        var host = new K2DraftHost(); Check(!host.Line.Filled(), "a draft that was not filled");
        host.Phases["Core"] = new() { K2DraftHost.Kept("macro/one") }; host.Workspace++; host.Line.Take(host.Receipt(SolveMacros.AddRow)); host.Settle(); Check(!host.Line.Filled(), "a macro that is added moves the pane");
        host.Phases["Cleanup"] = new() { K2DraftHost.Turns(1, 2) }; host.Workspace++; host.Line.Take(host.Receipt(SetupSearch.Use));
        Check(!host.Line.Filled(), "the pane moves before the phases are read"); host.Settle(); Check(host.Line.Filled(), "the filled phase stays out of sight"); Check(!host.Line.Filled(), "the pane moves twice");
        host.Line.Take(host.Receipt(SetupSearch.Use, CommandOutcome.Refused, "no")); host.Settle(); Check(!host.Line.Filled(), "a refused Use moves the pane");
        host.Line.Take(host.Receipt(SetupSearch.Use)); host.Opening = "o2"; host.Line.Take(host.Receipt()); host.Settle(); Check(!host.Line.Filled(), "another solve's Use moves the pane");
        Equal(Regex.Matches(Read("app/Chrome/Ui/DraftLine.cs"), @"if \(source\.Filled\(\)\) InSight\.Bring\(this, boxes\[\^1\]\.Head, Preview\);").Count, 1, "the line does not follow Use");
        // It is a place in a scroll: no layout, and no step of the layout's history.
        Check(!Regex.IsMatch(Read("app/Chrome/Ui/InSight.cs"), "Model|Layout|Keeps|_Process"), "the window's own move is more than a scroll");
    }

    // 1280 by 720 gives a view 456 pixels: its numbers take one line there. The maximised pair and a larger window have them all.
    private static void K2RoomALowViewFoldsItsNumbers()
    {
        Check(FrameFit.Folds(456) && FrameFit.Folds(511), "a low view does not fold"); Check(!FrameFit.Folds(589) && !FrameFit.Folds(512) && !FrameFit.Folds(0), "a high view folds, or one that is not laid out");
        Equal((FrameFit.OnOneLine(new[] { 100, 100, 100 }, 4, 300), FrameFit.OnOneLine(new[] { 100, 100, 100 }, 4, 308), FrameFit.OnOneLine(new[] { 100, 100 }, 4, 20), FrameFit.OnOneLine(Array.Empty<int>(), 4, 20)), (2, 3, 1, 0));
        // An open list has its room in a low slot too, and the picture the more of it; a closed list takes what it needs.
        Equal((ViewPanes.OpeningHeight(355, 290, true, 900), ViewPanes.OpeningHeight(355, 200, true, 900), ViewPanes.OpeningHeight(355, 290, true, 72)), (130, 80, 218));
        for (int high = 1; high < 900; high++) { int now = ViewPanes.OpeningHeight(900, high, true, 9999), next = ViewPanes.OpeningHeight(900, high + 1, true, 9999); Check(next >= now && next <= now + 1, $"the picture jumps at {high}"); }
        // N comes first in Global, and the cap in Local, so the one line has them.
        string host = Read("app/Chrome/Ui/JumbleHost.cs"), frame = Read("app/Chrome/Ui/ChromeFrame.cs"), row = Read("app/Chrome/Ui/JumbleReadouts.cs");
        K2P4InOrder(frame, "one press shows the rest, and it wraps with the tools", "Tools.AddChild(more);", "more.Pressed += () => { if (!Unfolded.Remove(name)) Unfolded.Add(name); Fold(); };", "private void Fold()"); Check(frame.Contains("Unfolded = unfoldedNumbers", StringComparison.Ordinal), "a rebuild folds what was unfolded"); Check(frame.Contains("Gestures.Visible = !(fold && parts > 0);", StringComparison.Ordinal), "what the mouse does has no way back");
        Check(row.Contains("public string Words => ReadoutSlot.Line(shownSlots);", StringComparison.Ordinal), "a folded number is gone from the screen's words"); Check(host.Contains("\"JumbleTotals\"", StringComparison.Ordinal), "the totals are gone");
    }

    private static void K2RoomTheSliceLineKeepsWhatATaskNeeds()
    {
        var slice = new CutSlice(); string all = slice.Line(57, false), brief = slice.Line(57, false, brief: true);
        Equal(brief, "Cap C58 · Item 1 (Shift+↑/↓) · hold Down to preview"); Check(all.Contains("Menu item 1, C58(ad)(bc) (Shift+↑/↓) · hold Down to preview", StringComparison.Ordinal) && all.Contains("shell ", StringComparison.Ordinal), all);
        // Both come of one cap: the frame asks for the line before the turn has that cap.
        K2P4InOrder(Read("../../renderer/shell/project/D02/ShellSlice.cs"), "the short line is of another cap", "_said = (cap, named);", "return Words(false);", "public static string? Brief => Words(true);"); Check(Read("../../renderer/shell/project/ShellChrome.cs").Contains("words != null ? ShellSlice.Brief : null);", StringComparison.Ordinal), "the line has no short form");
        // A cap that is blocked still leads to the pieces in the way, and a refusal stands in both.
        string bar = slice.Bar(CapClass.Blocked)!; Check(slice.Line(65, true, true, 0, bar, true).StartsWith($"Cap C66: {bar} · Item 1", StringComparison.Ordinal), slice.Line(65, true, true, 0, bar, true));
        slice.Refuse("Twist 1 cannot turn: 5 pieces cross the cut.", 57, 2); foreach (bool low in new[] { false, true }) Check(slice.Line(57, false, brief: low).EndsWith("Twist 1 cannot turn: 5 pieces cross the cut.", StringComparison.Ordinal), "the refusal is lost");
        Check(Read("app/Chrome/Ui/ViewLine.cs").Contains("folded && brief != null ? (brief, tip.Length > 0 ? words + \"\\n\" + tip : words) : (words, tip)", StringComparison.Ordinal), "the whole sentence is not in the tooltip");
    }

    private static void K2RoomTheSolverHasNoGallery()
    {
        (WorkspaceSet shipped, Keymap keys, _, _) = K2C1Product(); WorkspaceSet solving = shipped.Without(WorkspaceSet.Parts); Keymap without = keys.WithoutLayout(WorkspaceSet.Parts); string own = "layout:" + WorkspaceSet.Parts;
        Check(shipped.Stored.ContainsKey(WorkspaceSet.Parts) && !solving.Stored.ContainsKey(WorkspaceSet.Parts), "the page of the parts stays"); Sequence(solving.Order, shipped.Order.Where(one => one != WorkspaceSet.Parts), "another layout is gone");
        Check(keys.Radials.Values.Any(menu => menu.Entries.Any(entry => entry.Argument == own)) && !without.Radials.Values.Any(menu => menu.Entries.Any(entry => entry.Argument == own)) && !without.Bindings.Any(one => one.Argument == own), "a key or a ring still leads there");
        Equal(without.Bindings.Count, keys.Bindings.Count(one => one.Argument != own)); Sequence(without.Radials.Keys, keys.Radials.Keys, "a ring is gone");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"); K2P4InOrder(chrome, "the solver's start", "if (ShellJumble.Solving) workspaces = workspaces.Without(WorkspaceSet.Parts);", "keymap = keymap.WithoutLayout(WorkspaceSet.Parts);", "if (gallery != null) frame.AddPane(WorkspaceSet.Parts, \"Gallery\", gallery);");
    }

    // The question of the rail is asked in every layout, and scrolled into sight there.
    private static void K2RoomTheRailIsInEveryLayout()
    {
        JsonNode file = JsonNode.Parse(File.ReadAllText(FileAt("data/design/workspaces.json")))!; int layouts = 0;
        foreach (JsonNode? one in file["workspaces"]!.AsArray()) { layouts++; Check(one!.ToJsonString().Contains("\"pair\"", StringComparison.Ordinal), $"{one["id"]} has no views, so no rail"); }
        Check(layouts > 4, "no layouts"); string rail = Read("app/Chrome/Ui/OrbitRail.cs"); K2P4InOrder(rail, "the question comes into sight", "column.MoveChild(question, cells.GetIndex() + 1);", "TipWatch.Clear(this); InSight.Bring(this, question);");
    }

    private static void K2RoomNoTooltipHidesAnAnswer()
    {
        K2P4InOrder(Read("app/Chrome/Ui/CommandPalette.cs"), "every overlay", "private void FinishOpen(bool opening, bool byKeyboard)", "if (opening) TipWatch.Open(this);", "if (opening) Safe.Raise(Opening);");
        string tip = Read("app/Chrome/Ui/TipWatch.cs"); K2P4InOrder(tip, "an open overlay keeps its own tooltip alone", "public static bool Stands(bool open, bool own) => !open || own;", "tree.NodeAdded += Made;", "if (!Stands(true, over.IsAncestorOf(tip)))"); Check(!Regex.IsMatch(tip, @"QueueFree|\.Hide\(|_Process"), "a tooltip is only hidden, or freed after the step in which it still takes the Escape, or looked for in every frame"); Check(Read("app/Chrome/Ui/OrbitRail.cs").Contains("if (source.Question != null) return \"\";", StringComparison.Ordinal), "an orbit's tooltip comes over the question");
    }

    private static void K2RoomUseSaysWhatItNeeds()
    {
        K2StripHost host = K2StripListed(); Equal(host.Strip.NoUse, null); host.Change(() => host.Core = Array.Empty<int>()); host.Frames(); Equal(host.Strip.NoUse, "put your macro into Core first");
        string view = Read("app/Chrome/Ui/SetupSlotView.cs"); K2P4InOrder(view, "the line takes the list's own room", "UseNeeds = \"Use: \";", "needs.Visible = source.Opened && list is { Ways.Count: > 0 } && why != null;", "scroll.CustomMinimumSize = new Vector2(0,", "if (needs.Visible) scroll.CustomMinimumSize -= new Vector2(0, needs.GetCombinedMinimumSize().Y + 1);");
    }

    private static void K2RoomTheNarrowLibraryIsWhole()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), panel = Read("app/Chrome/Ui/SolveMacrosPanel.cs");
        K2P4InOrder(frame, "the dock tells the panel", "FrameFit.SideDockContentLeast(Tokens.Px(\"dock.width\"))", "if (open.Content.Content is INarrow fits) { fits.Narrow(folds && width < FrameFit.SideDockContentLeast(");
        // The part that any line of it may take is less than the least dock by hand has at the reference window.
        int dock = 230, least = FrameFit.SideDockWidth(dock, 1280, 720, .16, true); Check(.38 * dock <= least, $"a line of {.38 * dock} in a dock of {least}");
        K2P4InOrder(panel, "a name that is cut has no tooltip", "TooltipText = name + \"\\n\" + detail", "holder.TooltipText += \"\\n\" + SolveMacroWords.Effect(macro);", "(name.TooltipText, name.MouseFilter) = ");
        K2P4InOrder(panel, "a saved recording pushes the phases out of sight", "\"MicroLabel\", narrow); recLine.AddChild(told);", "if (narrow) told.CustomMinimumSize = new Vector2(Most, 0);", "place: narrow ? null : \"draft\", textSize: !narrow);");
        K2P4InOrder(panel, "the narrow list has one row", "scroll.CustomMinimumSize = new Vector2(0, tall);", "if (narrow) scroll.CustomMinimumSize = new Vector2(0, 2 * tall);"); Equal(Regex.Matches(panel, @"Fit\((naming, below|recTools, recLine|copy)\);").Count, 3, "a part does not fit the narrow dock");
    }
}
