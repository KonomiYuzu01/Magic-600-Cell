using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// A-23 to A-31 of run 1: words that were cut. The rule itself is here, over every cut of a line; what a label, a button, a field and a cap of the
// key map really show in each panel at 1280x720 is measured in the engine, with its own fonts (app/Live/K2WordsUi.cs, within the mode k2-numbers).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2WholeWordsTests() => new (string, Action)[]
    {
        (nameof(K2WordsNoLineEndsWithinAWord), K2WordsNoLineEndsWithinAWord), (nameof(K2WordsAScrolledLineBeginsWithAWord), K2WordsAScrolledLineBeginsWithAWord),
        (nameof(K2WordsTheRailCountsInFives), K2WordsTheRailCountsInFives), (nameof(K2WordsTwoCapsDoNotReadAlike), K2WordsTwoCapsDoNotReadAlike),
        (nameof(K2WordsOneRuleForEveryPanel), K2WordsOneRuleForEveryPanel), (nameof(K2WordsWhatWasCutIsLookedAtAgain), K2WordsWhatWasCutIsLookedAtAgain),
    };

    // Ten pixels a sign, as in K2NumbersTests. The texts of the points.
    private static readonly string[] K2WordsLines =
    {
        "Start of the session", "From where the piece is", "Buffer B is not named, and position 431 holds the wanted piece", "N_c undefined · F_c 12", "Moved pieces can lie outside this view",
        "29 Dec 13:16 · 1,510 turns", "locked/finished", "protection.position.release", "what's left (3 of 35)", "Schlüssel für die Ansicht",
    };

    private static void K2WordsNoLineEndsWithinAWord()
    {
        Equal(WholeNumbers.Line("Start of the session", K2NumbersWide, 0, 150), "Start of the…"); Equal(WholeNumbers.Line("N_c undefined", K2NumbersWide, 0, 100), "N_c…");
        Equal(WholeNumbers.Line("20 rings · of 30 caps", K2NumbersWide, 0, 130), "20 rings…", "a sign between two words is left at the end");
        Equal(WholeNumbers.Line("undefined", K2NumbersWide, 0, 60), "undef…", "a word that is wider than its line says nothing"); Equal(WholeNumbers.Line("undefined", K2NumbersWide, 0, 90), null);
        foreach (string line in K2WordsLines)
        {
            string first = Regex.Match(line, @"^\W*[\w'’]+").Value; int most = 0;
            for (int room = 10; room <= 10 * line.Length + 10; room++)
            {
                string? shown = WholeNumbers.Line(line, K2NumbersWide, 0, room); if (room >= 10 * line.Length) { Equal(shown, null, $"\"{line}\" fits {room}"); continue; }
                Check(shown != null && shown.EndsWith('…') && 10 * shown.Length <= room + 5, $"\"{line}\" in {room} is \"{shown}\""); string kept = shown![..^1];
                Check(line.StartsWith(kept, StringComparison.Ordinal) && kept.Length >= most, $"\"{line}\" in {room} says \"{shown}\""); most = kept.Length;
                bool whole = kept.Length == 0 || !(char.IsLetterOrDigit(line[kept.Length]) && char.IsLetterOrDigit(kept[^1]));
                Check(whole || kept.Length < first.Length && !kept.Any(char.IsAsciiDigit), $"\"{line}\" in {room} ends within a word: \"{shown}\"");
            }
        }
    }

    // One who scrolled to the right sees whole words from there on, each where it stood.
    private static void K2WordsAScrolledLineBeginsWithAWord()
    {
        foreach (string line in K2WordsLines)
            for (int left = 1; left < 10 * line.Length; left += 3)
            {
                if (WholeNumbers.Line(line, K2NumbersWide, left, 10 * line.Length, true) is not { } shown) continue;
                Equal(shown.Length, line.Length, $"\"{line}\" from {left} has another width"); int at = shown.TakeWhile(sign => sign == '\u00a0').Count();
                Check(at == line.Length || shown[at..] == line[at..], $"\"{line}\" from {left} is \"{shown}\"");
                Check(at == 0 || at == line.Length || !(char.IsLetterOrDigit(line[at]) && char.IsLetterOrDigit(line[at - 1])), $"\"{line}\" from {left} begins within a word: \"{shown[at..]}\"");
                Check(at == line.Length || 10 * at >= left - 10, $"\"{line}\" from {left} begins out of sight, at {10 * at}");
            }
    }

    private static void K2WordsTheRailCountsInFives()
    {
        const float Name = 12; const int All = OrbitAtlas.Count;
        for (float step = 2; step < 20; step += .25f)
            for (int working = -1; working < All; working++)
            {
                int? now = working < 0 ? null : working; float rail = step * All; int[] named = Enumerable.Range(0, All).Where(i => RailTicks.Named(i, now, Name, step)).ToArray();
                if (step >= Name + 2) { Equal(named.Length, All, $"a cell of {step} px has room for its number"); continue; }
                int[] others = named.Where(i => i != now).ToArray(); int every = others.Any(i => i % 10 != 0) ? 5 : 10;
                Check(others.All(i => i % 5 == 0), $"the numbers at {step}: {string.Join(" ", named)}");
                // Only what the working cell's number would touch is not there.
                foreach (int i in Enumerable.Range(0, All).Where(i => i % every == 0 && !named.Contains(i)))
                    Check(now is { } w && Math.Abs(RailTicks.From(i, Name, step, rail) - RailTicks.From(w, Name, step, rail)) < Name + 2, $"{i} is missing at {step}, working {working}: {string.Join(" ", named)}");
                Check(named.Zip(named.Skip(1)).All(two => RailTicks.From(two.Second, Name, step, rail) - RailTicks.From(two.First, Name, step, rail) >= Name), $"numbers touch at {step}, working {working}: {string.Join(" ", named)}");
            }
        Sequence(Enumerable.Range(0, All).Where(i => RailTicks.Named(i, 12, Name, 6)), new[] { 0, 5, 12, 15, 20, 25, 30 }.Where(i => i == 12 || Math.Abs(i - 12) * 6 >= 14), "a rail of 210 px");
    }

    private static void K2WordsTwoCapsDoNotReadAlike()
    {
        foreach (string file in new[] { "keymap.json", "keymap-d03.json" })
        {
            var bound = JsonNode.Parse(Repo("tools/looklab/data/design/" + file))!["bindings"]!.AsArray().Where(one => (string?)one!["label"] is { Length: > 0 }).Select(one => (Key: (string)one!["key"]!, Label: (string)one["label"]!)).ToArray();
            // A cap has room for the mark of a new key and about two words more.
            foreach (var alike in bound.GroupBy(one => string.Join(" ", one.Label.Split(' ').Take(2))).Where(alike => alike.Select(one => one.Label).Distinct().Count() > 1))
                Check(false, $"{file}: {string.Join(" and ", alike.Select(one => one.Key))} read alike: {alike.Key}");
        }
        string map = Read("app/Chrome/Ui/KeyMapPanel.cs");
        K2P4InOrder(map, "a cut cap has its words nowhere", "public override string _GetTooltip(Vector2 at)", "Shown(Said(cap), box).Contains('…') ? Said(cap)", "NumberKeeper.Flow(Face, FaceSize - 1, said, box.Size.X - 8, Most(box))", "Shown(Said(cap), box), HorizontalAlignment.Left");
    }

    // The keeper finds each control by itself. What a panel does for the rule is only to let a text wrap, or its content scroll.
    private static void K2WordsOneRuleForEveryPanel()
    {
        Equal(HiddenEffect.Line(0, true), "Moved pieces can lie outside this view", "the warning before a commit");
        string preview = Repo("renderer/shell/project/D02/ShellPreview.cs"), own = Repo("renderer/shell/project/D02/ShellOwnView.cs"), map = Read("app/Chrome/Ui/JumbleSurface.cs"), keeper = Read("app/Chrome/Ui/NumberKeeper.cs");
        K2P4InOrder(preview, "the warning is cut", "note.Name = \"PreviewHidden\"; NumberKeeper.Wrap(note,", "view.Tools.AddChild(note);"); K2P4InOrder(keeper, "a chip that wraps", "public static void Wrap(PanelContainer chip, float least)", "TextServer.AutowrapMode.WordSmart");
        K2P4InOrder(own, "a wide table is out of sight", "VerticalScrollMode = ScrollContainer.ScrollMode.Disabled", "across.AddChild(_sheet);", "_GetMinimumSize() => new(Math.Max(160, (float)Needs().Sum()), 160)", "press.ShiftPressed && view.Drawing is { Table: true }) done = false;");
        K2P4InOrder(map, "the lines beside the cap map", "counts.AutowrapMode = status.AutowrapMode = TextServer.AutowrapMode.WordSmart;", "legend.AutowrapMode = TextServer.AutowrapMode.WordSmart;");
        K2P4InOrder(Read("app/Live/K2NumbersUi.cs"), "the panels are not looked at in the engine", "await K2WordsUi.Run(frame);"); Check(Repo("tools/looklab/lane_d03.py").Contains("LOOKLAB_K2_WORDS_PASS", StringComparison.Ordinal), "the lane does not ask for it");
        // One place has the rule: no panel shortens a text to a number of signs of its own.
        K2P4InOrder(Read("app/Chrome/Model/WholeNumbers.cs"), "the numbers' rule has no words", "public static string? Line(", "FullText.Words(text, from, to, width, left)");
    }

    private static void K2WordsWhatWasCutIsLookedAtAgain()
    {
        string keeper = Read("app/Chrome/Ui/NumberKeeper.cs");
        K2P4InOrder(keeper, "an edge that moves away", "control.Resized += () => moved = true;", "field.ThemeChanged += () =>", "public override void _Process(double delta)", "if (!moved) return;", "Told.Where(told => told.Value.Edge is { } last && last != frame)");
        K2P4InOrder(keeper, "the ink of another theme", "Ink(field, true)", "private static void Ink(LineEdit field, bool anew = false)", "if (clear && (anew || !was))");
    }
}
