using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The pictures of the styles' materials, without Godot (docs/progress/1.0/k2-style-format.md, row S2): who uses which picture, what the
// budget lets stand, and how much of the baking fits into one frame. The half that draws is Ui/Style/Materials/Baker.cs, whose head says
// how a part uses all this.

// The edges of a nine-slice, in pixels at text size 1.
public readonly record struct BakeEdges(int Left, int Top, int Right, int Bottom)
{
    public BakeEdges At(double scale) => new(Up(Left * scale), Up(Top * scale), Up(Right * scale), Up(Bottom * scale));
    // Up to a whole pixel, without the dust of a float.
    internal static int Up(double length) => (int)Math.Min(int.MaxValue, Math.Ceiling(Math.Max(0, length) - 1e-3));
}

// Numbers that are too many for a wish's list, such as the corners of an outline or the ways of the currents: a table of texels with four
// numbers each. The shader reads it as `uniform sampler2D <name> : filter_nearest;` with texelFetch.
public sealed class BakeTable
{
    public int Width { get; }
    public int Height { get; }
    public IReadOnlyList<float> Values => values;
    // A table is known by what it holds.
    public string Id { get; }
    private readonly float[] values;
    public BakeTable(int width, int height, float[] values)
    {
        if (width < 1 || height < 1 || (long)width * height * 4 != values.Length) throw new ArgumentException($"a table of {width} x {height} needs {(long)width * height * 4} numbers, not {values.Length}");
        Width = width; Height = height; this.values = (float[])values.Clone();
        byte[] bytes = new byte[values.Length * 4]; Buffer.BlockCopy(this.values, 0, bytes, 0, bytes.Length); Id = Convert.ToHexString(SHA256.HashData(bytes));
    }
}

// One picture that a part wants: a material (styles/materials/<Shader>.gdshader), its numbers, and the size, state, scale and seed.
// Everything but the flat ink is in the picture, and two wishes that are the same there have one picture.
public sealed record BakeWish
{
    // The middle of a nine-slice, which is drawn out, and the one that is repeated.
    public const int Middle = 16, Tile = 64, Most = 8192;
    private static readonly IReadOnlyDictionary<string, double[]> NoNumbers = new Dictionary<string, double[]>();
    private static readonly IReadOnlyDictionary<string, BakeTable> NoTables = new Dictionary<string, BakeTable>();

    public BakeWish(string shader, double width, double height) { Shader = shader; Width = BakeEdges.Up(width); Height = BakeEdges.Up(height); }
    public string Shader { get; }
    // The place that it fills, in pixels.
    public int Width { get; }
    public int Height { get; }
    public PartStates State { get; init; }
    // Text size times the display's scale.
    public double Scale { get; init; } = 1;
    public int Seed { get; init; }
    // A nine-slice: one picture for all places, whose edges keep their size. Tiled repeats the middle, for a material with a grain.
    public BakeEdges? Nine { get; init; }
    public bool Tiled { get; init; }
    public IReadOnlyDictionary<string, double[]> Numbers { get; init; } = NoNumbers;
    public IReadOnlyDictionary<string, BakeTable> Tables { get; init; } = NoTables;
    // What stands until the picture is there, and where there can be none. FlatCover 0 is for a shadow or a glow: nothing stands there.
    public Rgb Flat { get; init; }
    public double FlatCover { get; init; } = 1;

    public BakeWish With(string name, params double[] numbers) => this with { Numbers = new SortedDictionary<string, double[]>(Numbers.ToDictionary(one => one.Key, one => one.Value), StringComparer.Ordinal) { [name] = (double[])numbers.Clone() } };
    public BakeWish With(string name, Rgb ink, double cover = 1) => With(name, ink.R, ink.G, ink.B, cover);
    public BakeWish With(string name, BakeTable table) => this with { Tables = new SortedDictionary<string, BakeTable>(Tables.ToDictionary(one => one.Key, one => one.Value), StringComparer.Ordinal) { [name] = table } };

    // The size of the picture, and the edges in it that are not drawn out. A place that is no wider than its two edges has a picture as wide
    // as itself, so nothing is squeezed.
    public (int Width, int Height, BakeEdges Edges) Cut()
    {
        if (Nine is not { } nine) return (Width, Height, default);
        BakeEdges at = nine.At(Scale); int middle = BakeEdges.Up((Tiled ? Tile : Middle) * (Tiled ? Scale : 1));
        bool across = Width > at.Left + at.Right, down = Height > at.Top + at.Bottom;
        return (across ? at.Left + middle + at.Right : Width, down ? at.Top + middle + at.Bottom : Height, new BakeEdges(across ? at.Left : 0, down ? at.Top : 0, across ? at.Right : 0, down ? at.Bottom : 0));
    }

    public string Key()
    {
        var (width, height, edges) = Cut(); BakeEdges whole = Nine?.At(Scale) ?? default; var text = new StringBuilder();
        text.Append(CultureInfo.InvariantCulture, $"{Shader}|{width}x{height}|{(int)State}|{Scale:R}|{Seed}|{(Nine == null ? "one" : Tiled ? "tiled" : "nine")} {whole.Left} {whole.Top} {whole.Right} {whole.Bottom}/{edges.Left} {edges.Top} {edges.Right} {edges.Bottom}");
        foreach (var (name, numbers) in Numbers.OrderBy(one => one.Key, StringComparer.Ordinal)) { text.Append('|').Append(name).Append('='); foreach (double one in numbers) text.Append(one.ToString("R", CultureInfo.InvariantCulture)).Append(' '); }
        foreach (var (name, table) in Tables.OrderBy(one => one.Key, StringComparer.Ordinal)) text.Append('|').Append(name).Append('#').Append(table.Width.ToString(CultureInfo.InvariantCulture)).Append('x').Append(table.Id);
        return text.ToString();
    }
}

public enum BakeStage { Waiting, Laying, Stands, Failed }

// A part of a picture that is drawn in one go, at its own place in the picture.
public readonly record struct BakePiece(BakePicture Picture, int X, int Y, int Width, int Height) { public int Pixels => Width * Height; }

// One picture and who uses it.
public sealed class BakePicture
{
    internal BakePicture(BakeWish wish, string key, long asked) { Wish = wish; Key = key; Asked = Touched = asked; (Width, Height, Edges) = wish.Cut(); Bytes = BakeBook.BytesOf(Width, Height); }
    public BakeWish Wish { get; }
    public string Key { get; }
    public int Width { get; }
    public int Height { get; }
    // What a nine-slice does not draw out, in the picture's pixels; nothing for any other picture.
    public BakeEdges Edges { get; }
    public long Bytes { get; }
    public BakeStage Stage { get; internal set; }
    internal readonly List<BakeHold> Users = new();
    internal long Asked, Touched; internal bool Blocked;
    // It has its place on the card: in flat ink at first, then whole. `Early`: somebody draws it from the first frame on.
    public bool Placed { get; internal set; }
    internal bool Early;
    // The tile that is drawn now, and how far it is.
    private int across, down, x, y;

    // The next part, of at most about so many pixels: whole rows of its tile, or a piece of eight rows when even those are too much. Null:
    // nothing fits.
    internal BakePiece? Next(int pixels)
    {
        int width = Math.Min(BakeBook.Tile, Width - across), left = Math.Min(BakeBook.Tile, Height - down) - y, rows = pixels / width;
        if (rows < left) rows = rows / BakeBook.Step * BakeBook.Step;
        if (x == 0 && rows > 0) return new BakePiece(this, across, down + y, width, Math.Min(rows, left));
        rows = Math.Min(BakeBook.Step, left); int wide = Math.Min(width - x, pixels / rows / BakeBook.Step * BakeBook.Step);
        return wide <= 0 || wide < width - x && wide < BakeBook.Least ? null : new BakePiece(this, across + x, down + y, wide, rows);
    }

    internal void Advance(in BakePiece piece)
    {
        x = piece.X - across + piece.Width; if (x < Math.Min(BakeBook.Tile, Width - across)) return;
        x = 0; y += piece.Height; if (y < Math.Min(BakeBook.Tile, Height - down)) return;
        y = 0; across += BakeBook.Tile; if (across < Width) return;
        across = 0; down += BakeBook.Tile;
    }

    internal bool Whole => down >= Height;
}

// A part's hold on one picture at a time. It keeps the last one until the next one stands.
public sealed class BakeHold : IDisposable
{
    private readonly BakeBook book; private readonly Func<bool>? seen; internal bool Gone;
    internal BakeHold(BakeBook book, Func<bool>? seen) { this.book = book; this.seen = seen; }
    public BakeWish? Wish { get; internal set; }
    // The picture that is wished, in whatever stage it is, and the one that stands in for it.
    public BakePicture? Now { get; internal set; }
    public BakePicture? Old { get; internal set; }
    // What can be drawn, or null: the flat ink.
    public BakePicture? Shown => Now?.Stage == BakeStage.Stands ? Now : Old;
    // Another picture can be drawn, or none any more.
    public event Action? Changed;
    // Place() had no place to give, and now the picture is there after all: who drew the flat ink by hand draws again. A box of the theme
    // hears only this one, since a picture that had its place from the start needs no word.
    public event Action? Late;
    internal bool Flat;
    public void Ask(BakeWish? wish) => book.Ask(this, wish);
    // The same, and the picture gets its place at once, filled with the flat ink. Who draws that place need not be told when the picture is
    // there, which is what a box of the theme wants: a word from it would lay out the whole window again. It is for small pictures, since
    // one that takes several frames would be seen half done. Null: there is no place, and the flat ink is drawn by hand.
    public BakePicture? Place(BakeWish wish) => book.Place(this, wish);
    // It is drawn. What was let go while nobody saw it is wished again.
    public void Touch() => book.Touch(this);
    public void Dispose() => book.Leave(this);
    internal bool Seen { get { try { return seen?.Invoke() ?? true; } catch (Exception) { return true; } } }
    internal void Tell() => Safe.Raise(Changed);
    internal void Stands() { Tell(); if (!Flat || Gone || Now is not { Placed: true }) return; Flat = false; Safe.Raise(Late); }
}

// What draws the pictures: the graphics card (Baker.cs), or a test.
public interface IBakePress
{
    // Why no picture can be made at all, or null.
    string? Gone { get; }
    // The bytes that it needs for itself.
    long Own { get; }
    // Reads a material, which takes the compiler's time: null, or why it cannot be used.
    string? Learn(string shader);
    // The picture's place on the card: null, or why there is none.
    string? Make(BakePicture picture);
    // Draws one part now. False: the processor's share of this frame is used up, and the part is not drawn.
    bool Lay(in BakePiece piece);
    // Before the first and after the last part of one go; the time between them comes back through BakeBook.Timed, in this order.
    void Begin();
    void End();
    // All of it is drawn: what was only needed for that can go.
    void Whole(BakePicture picture);
    void Free(BakePicture picture);
}

// How many pixels of a material fit into a frame. The first part of a new one is small and alone in its frame; what the card says of it
// gives the next ones their size.
public sealed class BakePace
{
    // What the card may bake in one frame, in milliseconds. A style may cost 1 ms at rest and 2 ms in a play; while it bakes nothing plays.
    public const double FrameMs = 2;
    // The first part of a material, what a part costs beside its pixels, and what is taken for a pixel when the card has no clock.
    public const int First = 4096; internal const double PieceMs = .004, Careful = 100, Least = .02;
    private sealed class Cost { public double Ns; public bool Known; }
    private sealed record Go(Dictionary<string, int> Pixels, string? New);
    private readonly Dictionary<string, Cost> costs = new(StringComparer.Ordinal); private readonly Queue<Go> open = new(); private Go? now;
    public int Open => open.Count;
    // All that the card has needed since the start, in milliseconds, as far as it said.
    public double Spent { get; private set; }
    public bool Knows(string shader) => costs.TryGetValue(shader, out Cost? cost) && cost.Known;
    public bool Waits(string shader) => costs.TryGetValue(shader, out Cost? cost) && !cost.Known;
    // Nanoseconds for a pixel, or null for a material that has not been timed.
    public double? Ns(string shader) => costs.TryGetValue(shader, out Cost? cost) && cost.Known ? cost.Ns : null;
    public int Pixels(string shader, double left) => Knows(shader) ? (int)Math.Min(1 << 28, Math.Max(0, left - PieceMs) * 1e6 / costs[shader].Ns) : Waits(shader) ? 0 : First;
    public double Ms(string shader, int pixels) => PieceMs + pixels * (Ns(shader) ?? 0) / 1e6;
    internal void Begin() => now = new Go(new Dictionary<string, int>(StringComparer.Ordinal), null);
    internal void Laid(string shader, int pixels)
    {
        if (!costs.ContainsKey(shader)) { costs[shader] = new Cost(); now = now! with { New = shader }; }
        now!.Pixels[shader] = now.Pixels.GetValueOrDefault(shader) + pixels;
    }
    internal void End() { open.Enqueue(now!); now = null; }
    // What the card needed for the oldest go that is still open, or null when it does not say.
    internal void Timed(double? ms)
    {
        if (!open.TryDequeue(out Go? go)) return;
        if (ms is { } said && double.IsFinite(said)) Spent += said;
        if (go.New is { } shader) { costs[shader].Ns = ms is { } took && double.IsFinite(took) ? Math.Max(Least, took * 1e6 / go.Pixels[shader]) : Careful; costs[shader].Known = true; return; }
        double thought = go.Pixels.Sum(one => one.Value * costs[one.Key].Ns) / 1e6; if (ms is not { } real || !double.IsFinite(real) || thought < .01) return;
        // Dearer than thought counts at once, cheaper by halves: a picture's middle is often cheaper than its edge.
        double by = real > thought ? Math.Min(real / thought, 16) : Math.Max(Math.Sqrt(Math.Max(real, 0) / thought), .5);
        foreach (string one in go.Pixels.Keys) costs[one].Ns = Math.Max(Least, costs[one].Ns * by);
    }
}

// The book of all pictures of the window. What goes first when the budget is full, in this order:
//   1. what nobody uses: at once, budget or not;
//   2. what only hidden parts use: first what was not drawn for longest; they wish it again when they are drawn again;
//   3. the old picture that only stands in for the very one that needs the room: flat ink stands between the two.
// What is on screen never goes. A wish that finds no room keeps its flat ink until somebody leaves, and the developer is told once.
public sealed class BakeBook
{
    // Section 7 of the format: 96 MB for a style.
    public const long Full = 96L << 20;
    // Parts of a picture lie on a grid of eight, so that it is the same picture however it was cut; a part is at least so wide, and at most
    // as large as the press.
    public const int Step = 8, Least = 64, Tile = 512;
    private readonly IBakePress press; private readonly Action<string> tell; private readonly Dictionary<string, BakePicture> pictures = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string?> learnt = new(StringComparer.Ordinal); private readonly HashSet<string> told = new(StringComparer.Ordinal); private readonly List<BakeHold> bare = new();
    private long clock, pictured, frame = long.MinValue; private double left; private bool held, laying;

    public BakeBook(IBakePress press, Action<string> tell) { this.press = press; this.tell = tell; }
    public long Budget { get; set; } = Full;
    public BakePace Pace { get; } = new();
    // Pictures that are wished, in every stage; the bytes of those that have their place; and how many were baked since the start.
    public int Count => pictures.Count;
    public long Bytes => pictured + press.Own + beside;
    // What a style keeps on the card besides these pictures, such as the light of its bodies (LightBaker.cs): it has its share of the same budget.
    public long Beside { get => beside; set { long before = beside; beside = Math.Max(0, value); if (beside < before) Wake(); } }
    private long beside;
    public int Baked { get; private set; }
    public IEnumerable<BakePicture> Pictures => pictures.Values;
    // There is something to lay, or a time to hear of. At rest this is false and the press sleeps.
    public bool Busy => Pace.Open > 0 || pictures.Values.Any(Wants);
    // Busy may have become true.
    public event Action? Woke;

    // What a picture takes on the card, as measured with Direct3D 12: rows of whole 64 bytes, 128 rows at a time, in blocks of 64 KB.
    public static long BytesOf(int width, int height) => ((width * 4L + 63) / 64 * 64 * ((height + 127L) / 128 * 128) + 65535) / 65536 * 65536;
    public BakeHold Hold(Func<bool>? seen = null) => new(this, seen);
    // Reads materials before they are needed, after everything that is wished: under the first page, or while a style is being chosen. The
    // first time on a computer the compiler holds a frame for each of the two steps of a material.
    public void Warm(IEnumerable<string> shaders) { foreach (string one in shaders.Where(one => !learnt.ContainsKey(one))) { BakeHold hold = Hold(() => false); hold.Changed += hold.Dispose; hold.Ask(new BakeWish(one, Least, Least)); } }
    // Something was hidden, shown or freed: who found no room looks again.
    public void Wake() { foreach (BakePicture one in pictures.Values) one.Blocked = false; if (Busy) Safe.Raise(Woke); }
    private static bool Wants(BakePicture one) => one.Stage is BakeStage.Waiting or BakeStage.Laying && !one.Blocked;
    private static bool Seen(BakePicture one) => one.Users.Any(user => user.Seen);

    internal void Ask(BakeHold hold, BakeWish? wish)
    {
        if (hold.Gone) return;
        if (wish == null || wish.Width <= 0 || wish.Height <= 0) { hold.Wish = null; Drop(hold, hold.Now); Drop(hold, hold.Old); hold.Now = hold.Old = null; return; }
        string key = wish.Key(); hold.Wish = wish; if (hold.Now?.Key == key) return;
        BakePicture? before = hold.Now; if (before?.Stage == BakeStage.Stands) { Drop(hold, hold.Old, before); hold.Old = before; before = null; }
        if (!pictures.TryGetValue(key, out BakePicture? picture)) pictures[key] = picture = new BakePicture(wish, key, ++clock);
        hold.Now = picture; if (!picture.Users.Contains(hold)) picture.Users.Add(hold); Drop(hold, before); picture.Touched = ++clock;
        if (picture.Stage == BakeStage.Stands) { Drop(hold, hold.Old, picture); hold.Old = null; } else if (picture.Stage == BakeStage.Failed) { Drop(hold, hold.Old); hold.Old = null; } else if (!laying) Wake();
    }

    internal BakePicture? Place(BakeHold hold, BakeWish wish)
    {
        Ask(hold, wish); hold.Flat = false; if (hold.Now is not { } one) return null;
        one.Early = true; if (!one.Placed && one.Stage == BakeStage.Waiting && press.Gone == null && one.Width <= BakeWish.Most && one.Height <= BakeWish.Most && Room(one)) Put(one);
        hold.Flat = !one.Placed; Bare(); return one.Placed ? one : null;
    }

    // Null, or why there is no place for it.
    private string? Put(BakePicture one)
    {
        if (one.Placed) return null;
        if (press.Make(one) is { } no) return no;
        pictured += one.Bytes; one.Placed = true; return null;
    }

    internal void Touch(BakeHold hold)
    {
        if (hold.Old != null) hold.Old.Touched = ++clock;
        if (hold.Now != null) hold.Now.Touched = ++clock; else if (hold.Wish is { } wish) Ask(hold, wish);
    }

    internal void Leave(BakeHold hold) { if (hold.Gone) return; Ask(hold, null); hold.Gone = true; }

    // The hold no longer uses this picture, unless it is `but`. The last one to go frees it.
    private void Drop(BakeHold hold, BakePicture? picture, BakePicture? but = null)
    {
        if (picture == null || ReferenceEquals(picture, but) || !picture.Users.Remove(hold) || picture.Users.Count > 0) return;
        pictures.Remove(picture.Key); if (Free(picture)) Wake();
    }

    private bool Free(BakePicture picture)
    {
        if (!picture.Placed) return false;
        picture.Placed = false; pictured -= picture.Bytes; press.Free(picture); return true;
    }

    // The work of one frame. It may be called again in the same frame, by a part that draws and wants its picture now: the share of the
    // frame is not given twice. `number` is the frame's.
    public void Lay(long number)
    {
        if (number != frame) { frame = number; left = BakePace.FrameMs; held = false; }
        if (laying || left <= 0) return;
        laying = true; bool begun = false, full = false; var ready = new List<BakePicture>();
        try
        {
            if (press.Gone is { } gone) { foreach (BakePicture one in pictures.Values.Where(one => one.Stage != BakeStage.Failed).ToArray()) { Fail(one, gone); ready.Add(one); } return; }
            foreach (BakePicture one in pictures.Values.Where(Wants).Select(one => (one, seen: Seen(one))).OrderBy(at => at.seen ? 0 : 1).ThenBy(at => at.one.Stage == BakeStage.Laying ? 0 : 1).ThenBy(at => at.one.Asked).Select(at => at.one).ToArray())
            {
                if (full || left <= 0) break;
                // It may have made room for one before it a moment ago.
                if (!pictures.TryGetValue(one.Key, out BakePicture? still) || !ReferenceEquals(still, one)) continue;
                string shader = one.Wish.Shader;
                if (one.Width > BakeWish.Most || one.Height > BakeWish.Most) { Fail(one, $"{shader}: no card has a picture of {one.Width} x {one.Height}"); ready.Add(one); continue; }
                if (!learnt.TryGetValue(shader, out string? why))
                {
                    // One material in a frame, and its first part in a later one: each of the two takes the compiler's time.
                    if (held) continue;
                    held = true; learnt[shader] = why = press.Learn(shader); if (why == null) continue;
                }
                if (why != null) { Fail(one, why); ready.Add(one); continue; }
                bool first = !Pace.Knows(shader); if (first && (Pace.Waits(shader) || held || begun)) continue;
                if (one.Stage == BakeStage.Waiting)
                {
                    if (!one.Placed && !Room(one)) continue;
                    if (Put(one) is { } no) { Fail(one, no); ready.Add(one); continue; }
                    one.Stage = BakeStage.Laying;
                }
                // A material may be so dear that not even the least part fits into a whole frame's share. One such part goes through then, or it
                // would wait for ever.
                int fits(bool whole) => Math.Max(Pace.Pixels(shader, left), whole ? Least * Step : 0);
                while (!one.Whole && one.Next(fits(!begun && left >= BakePace.FrameMs)) is { } piece)
                {
                    if (!begun) { begun = true; press.Begin(); Pace.Begin(); }
                    if (!press.Lay(piece)) { full = true; break; }
                    left -= Pace.Ms(shader, piece.Pixels); Pace.Laid(shader, piece.Pixels); one.Advance(piece);
                    if (first) { held = true; left = 0; break; }
                }
                if (!one.Whole) continue;
                one.Stage = BakeStage.Stands; Baked++; press.Whole(one); ready.Add(one);
            }
        }
        finally { if (begun) { press.End(); Pace.End(); } laying = false; }
        // Told last, since a part that hears of its picture may wish the next one.
        foreach (BakePicture one in ready)
            foreach (BakeHold user in one.Users.ToArray())
                if (ReferenceEquals(user.Now, one)) { Drop(user, user.Old, one); user.Old = null; user.Stands(); }
        Bare();
    }

    // Who lost a picture that somebody sees draws itself again, in flat ink; a hidden part does that when it is shown.
    private void Bare() { BakeHold[] users = bare.ToArray(); bare.Clear(); foreach (BakeHold user in users) user.Tell(); }

    // What the card needed for the oldest go, in milliseconds, or null when it does not say.
    public void Timed(double? ms) => Pace.Timed(ms);

    // A place that somebody draws stays as it is: it holds the flat ink, unless the card is gone.
    private void Fail(BakePicture one, string why) { if (!one.Early || one.Stage != BakeStage.Waiting || press.Gone != null) Free(one); one.Stage = BakeStage.Failed; Once(why, why); }
    private void Once(string what, string line) { if (told.Add(what)) tell(line); }

    private bool Room(BakePicture one)
    {
        long over = Bytes + one.Bytes - Budget; if (over <= 0) return true;
        bool seen = Seen(one); var go = new List<BakePicture>();
        if (seen)
        {
            go.AddRange(pictures.Values.Where(other => other.Placed && !Seen(other)).OrderBy(other => other.Touched));
            go.AddRange(pictures.Values.Where(other => other.Placed && !go.Contains(other) && other.Users.All(user => ReferenceEquals(user.Old, other) && ReferenceEquals(user.Now, one))));
        }
        int count = 0; long got = 0; while (got < over && count < go.Count) got += go[count++].Bytes;
        if (got < over) { one.Blocked = true; if (seen) Once("full", $"the styles' pictures fill their {Budget / 1048576.0:0} MB: {one.Wish.Shader} of {one.Width} x {one.Height} stands in flat ink"); return false; }
        foreach (BakePicture other in go.Take(count))
        {
            pictures.Remove(other.Key); foreach (BakeHold user in other.Users) { if (ReferenceEquals(user.Now, other)) user.Now = null; if (ReferenceEquals(user.Old, other)) user.Old = null; }
            bare.AddRange(other.Users.Where(user => user.Seen)); other.Users.Clear(); Free(other);
        }
        return true;
    }
}

// A material's text, as the baker takes it: what it includes stands in it, and it holds only what a picture can have.
public static class BakeText
{
    private static readonly Regex Include = new(@"^[ \t]*#include[ \t]+""([^""]*)""[ \t]*\r?$", RegexOptions.Multiline | RegexOptions.CultureInvariant);
    private static readonly Regex Remark = new(@"/\*.*?\*/|//[^\n]*", RegexOptions.Singleline | RegexOptions.CultureInvariant);
    // What changes from frame to frame, or from one place in the window to another.
    private static readonly string[] Never = { "TIME", "FRAGCOORD", "SCREEN_UV", "SCREEN_PIXEL_SIZE", "POINT_COORD", "TEXTURE", "TEXTURE_PIXEL_SIZE", "hint_screen_texture", "varying" };

    // `file` gives the text of a file in the materials' folder, or null. What is wrong with the material is a FormatException in words.
    public static string Read(string shader, Func<string, string?> file)
    {
        if (!Regex.IsMatch(shader, @"^[A-Za-z0-9_\-]+(\.[A-Za-z0-9_\-]+)*$", RegexOptions.CultureInvariant)) throw new FormatException($"'{shader}' is no name of a material");
        var seen = new HashSet<string>(StringComparer.Ordinal); string text = Whole(shader, shader + ".gdshader", file, seen), bare = Remark.Replace(text, " ");
        if (!Regex.IsMatch(bare, @"\bshader_type\s+canvas_item\s*;")) throw new FormatException($"the material {shader} is no canvas_item shader");
        if (!seen.Contains("common.gdshaderinc")) throw new FormatException($"the material {shader} does not include common.gdshaderinc");
        if (!Regex.IsMatch(bare, @"\brender_mode\b[^;]*\bblend_disabled\b")) throw new FormatException($"the material {shader} has no render_mode blend_disabled: its transparent parts would be darkened");
        if (!Regex.IsMatch(bare, @"\bvoid\s+fragment\s*\(") || Regex.IsMatch(bare, @"\bvoid\s+(vertex|light)\s*\(")) throw new FormatException($"the material {shader} needs fragment() and can have neither vertex() nor light()");
        if (Regex.Match(bare, @"^[ \t]*(#\w+)", RegexOptions.Multiline) is { Success: true } line) throw new FormatException($"the material {shader} has a line {line.Groups[1].Value}; #include is the only one that the baker reads");
        foreach (string word in Never) if (Regex.IsMatch(bare, $@"\b{Regex.Escape(word)}(?!\w)")) throw new FormatException($"the material {shader} uses {word}, which no baked picture has; a place is bake_at(UV)");
        return text;
    }

    // A material that runs in the window, frame by frame (set.moving and the like): what it includes stands in it, and the rest is its own.
    public static string Live(string shader, Func<string, string?> file)
    {
        if (!Regex.IsMatch(shader, @"^[A-Za-z0-9_\-]+(\.[A-Za-z0-9_\-]+)*$", RegexOptions.CultureInvariant)) throw new FormatException($"'{shader}' is no name of a material");
        string text = Whole(shader, shader + ".gdshader", file, new HashSet<string>(StringComparer.Ordinal)); return Regex.IsMatch(Remark.Replace(text, " "), @"\bshader_type\s+canvas_item\s*;") ? text : throw new FormatException($"the material {shader} is no canvas_item shader");
    }

    // The same material as the card's picture-maker takes it. A style writes a canvas_item, which Look Lab and a live layer can show as it is;
    // on a picture it runs as a texture_blit, which has no window, no light and a tenth of the variants to compile.
    public static string ForCard(string text)
    {
        text = Regex.Replace(text, @"\bshader_type\s+canvas_item\s*;", "shader_type texture_blit;"); text = Regex.Replace(text, @"\brender_mode\b[^;]*;", "render_mode blend_disabled;"); text = Regex.Replace(text, @"\bCOLOR\b", "COLOR0");
        return Regex.Replace(text, @"\bvoid\s+fragment\s*\(\s*\)", "void blit()");
    }

    private static string Whole(string shader, string name, Func<string, string?> file, HashSet<string> seen)
    {
        string text = file(name) ?? throw new FormatException(name == shader + ".gdshader" ? $"there is no material {shader} ({name})" : $"the material {shader} includes {name}, which is not there");
        // Each file stands once, as `#include` with a guard has it.
        return Include.Replace(text, match => seen.Add(match.Groups[1].Value) ? Whole(shader, match.Groups[1].Value, file, seen) : throw new FormatException($"the material {shader} includes {match.Groups[1].Value} twice"));
    }
}

// A wish for one of the two shared forms, and how far its picture stands out over the body, in pixels.
public readonly record struct BakeForm(BakeWish Wish, BakeEdges Out);

public static class BakeForms
{
    // The one light, as common.gdshaderinc has it: above left, before the window.
    public static readonly (double X, double Y, double Z) Light = (-.45, -.60, .66);

    // The shadow below a body of width x height pixels that stands `rise` over the ground. rise and corner are in pixels at text size 1.
    // Draw it at the body's place, grown by Out, before the body.
    public static BakeForm Shade(double width, double height, double rise, double corner, Rgb ink, double strength, double scale)
    {
        // As in shade.gdshader: three times the softness of the wide shadow, moved away from the light; the narrow one lies within.
        double reach = rise * 1.5 + 2, x = -Light.X / Light.Z * rise * .5, y = -Light.Y / Light.Z * rise * .5; double out1(double side) => Math.Max(1, reach + side);
        var far = new BakeEdges(BakeEdges.Up(out1(-x) * scale), BakeEdges.Up(out1(-y) * scale), BakeEdges.Up(out1(x) * scale), BakeEdges.Up(out1(y) * scale));
        var nine = new BakeEdges(BakeEdges.Up(out1(-x) + corner + out1(x)), BakeEdges.Up(out1(-y) + corner + out1(y)), BakeEdges.Up(out1(x) + corner + out1(-x)), BakeEdges.Up(out1(y) + corner + out1(-y)));
        return new BakeForm((new BakeWish("shade", BakeEdges.Up(width) + far.Left + far.Right, BakeEdges.Up(height) + far.Top + far.Bottom) { Scale = scale, Nine = nine, Flat = ink, FlatCover = 0 })
            .With("shade_ink", ink).With("shade_strength", strength).With("shade_out", far.Left, far.Top, far.Right, far.Bottom).With("height", rise).With("corner", corner), far);
    }

    // A body of one ink with a lit and a shaded rim. Pressed, it is sunk. corner and rim are in pixels at text size 1.
    public static BakeForm Edge(double width, double height, double corner, double rim, Rgb tone, PartStates state, double scale)
    {
        int edge = BakeEdges.Up(Math.Max(corner, rim) + 2);
        return new BakeForm((new BakeWish("edge", width, height) { Scale = scale, State = state & PartStates.Pressed, Nine = new BakeEdges(edge, edge, edge, edge), Flat = tone }).With("tone", tone).With("corner", corner).With("width", rim), default);
    }
}
