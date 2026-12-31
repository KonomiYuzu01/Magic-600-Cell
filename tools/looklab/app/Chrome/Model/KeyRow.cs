using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>One entry of the row of key caps: the key or the keys, and what they do in the chosen pane now.</summary>
public sealed record KeyHint(string Keys, string Words);

// The owner's answer Q2.2 of 31 December 2026 (it changes ADR-D01.19): one row of key caps at the bottom says what the keys do in the
// chosen pane now. Few, the most useful first; what does not fit in the row's width is left out from the end. While Ctrl, Alt or
// Shift is held the row has the keys with it. The key map ("all keys") has every key.
public static class KeyRow
{
    public const string AllKeys = "all keys", Turn = "turn", TurnBack = "turn back";
    public const int Most = 6, TurnKeys = 6;

    // With no modifier held the row has the plain keys, and of the others those marked here.
    private static readonly (string Row, string? Argument, string Words, bool Always)[] Order =
    {
        ("operation.execute", null, "commit", true), ("operation.preview.cancel", null, "cancel the preview", false),
        ("view.preview.scrub", "back", "one move back", false), ("view.preview.scrub", "forward", "one move on", false), ("view.compare.flip", null, "compare", false),
        ("operation.phase.append_twist", null, Turn, false),
        ("target.current.set", null, "target", false), ("target.block.next", null, "next in the block", false), ("operation.preview", null, "preview", true),
        ("session.undo", null, "undo", true), ("session.redo", null, "redo", false), ("desk.undo", null, "undo the desk change", false), ("desk.redo", null, "redo the desk change", false),
        ("command.find", null, "commands", false), ("radial.view", null, "view menu", false), ("view.reset", null, "reset the view", false), ("view.preset.radial", null, "saved views", false),
        ("protection.position.protect", null, "protect the piece", false), ("protection.position.release", null, "release the piece", false),
        ("block.add_current", null, "add to the block", false), ("block.remove", null, "take from the block", false),
        ("orbit.unfinished.next", null, "next unfinished orbit", false), ("file.document.compile", null, "check the script", false),
        ("layout.focus.toggle", null, "only the puzzle", false), ("view.global", null, "choose Global", false), ("view.local", "choose", "choose Local", false),
    };

    /// <summary>waits: no view is chosen, so a letter or a digit does nothing. turns: the keys that turn the named grip now with what is
    /// held; they are the turns' and no row's. can: whether the row can run now; a key that would only be refused is not in the row.
    /// own: the keys that the window answers itself, with what they do.</summary>
    public static IReadOnlyList<KeyHint> Of(Keymap keys, IReadOnlyList<string> contexts, bool waits, bool ctrl, bool alt, bool shift,
        IReadOnlyList<string>? turns = null, Func<Binding, bool>? can = null, IDictionary<string, string>? own = null)
    {
        string held = Keymap.KeyName(ctrl, alt, shift, "");
        bool Shown(string key, bool always) => Held(key) == held || (held.Length == 0 && always);
        string[] turning = waits || turns == null ? Array.Empty<string>() : turns.ToArray();
        bool Acts(Binding b) => !turning.Contains(b.Key) && ReferenceEquals(keys.Resolve(b.Key, contexts), b) && !(waits && InputRoutes.Single(b.Key)) && (own?.ContainsKey(b.Key) == true || can?.Invoke(b) != false);
        var row = new List<KeyHint>();
        foreach (var (id, argument, words, always) in waits ? Order.OrderByDescending(one => one.Row is "view.global" or "view.local") : Order.AsEnumerable())
        {
            if (words == Turn && turning.Length > 0)
            {
                row.Add(new KeyHint(string.Join(" ", turning.Take(TurnKeys).Select(Keymap.KeyOf)), shift ? TurnBack : Turn));
                continue;
            }
            if (keys.Bindings.FirstOrDefault(b => b.Command == id && (argument == null || b.Argument == argument) && Shown(b.Key, always) && Acts(b)) is { } hit)
                row.Add(new KeyHint(hit.Key, own != null && own.TryGetValue(hit.Key, out string? label) && label.Length > 0 ? char.ToLowerInvariant(label[0]) + label[1..] : words));
        }
        // The way to every other key has its place whatever else is there.
        KeyHint[] all = keys.Bindings.Where(b => b.Command == "help.open" && b.Argument == "keys").Take(1).Select(b => new KeyHint(b.Key.Replace("Slash", "/"), AllKeys)).ToArray();
        return row.Take(Most - all.Length).Concat(all).ToArray();
    }

    private static string Held(string key) => key[..^Keymap.KeyOf(key).Length];

    /// <summary>How many of the entries stand in the row, whose last one keeps its place at the end.</summary>
    public static int Fits(IReadOnlyList<int> widths, int between, int width) =>
        widths.Count < 2 || widths[0] > width - widths[^1] - between ? 0 : FrameFit.OnOneLine(widths.Take(widths.Count - 1).ToArray(), between, width - widths[^1] - between);
}
