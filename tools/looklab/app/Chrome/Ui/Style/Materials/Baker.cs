using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A material of a style becomes a picture, once for a size and a state (row S2 of docs/progress/1.0/k2-style-format.md). How a part uses it:
//   1. Write the material as styles/materials/slab.gdshader: shader_type canvas_item; render_mode blend_disabled, unshaded;
//      #include "common.gdshaderinc"; a place is bake_at(UV), a length px(3.0), a state state(PRESSED). No TIME, no window, no #define.
//   2. The part has one hold for each picture that it shows at a time:   private readonly Baked ground;   ground = new Baked(this);
//   3. It draws it in _Draw:   ground.Draw(new BakeWish("slab", Size.X, Size.Y) { State = states, Scale = scale, Flat = ink }.With("radius", 4));
//      The picture is baked when it is missing, stays while anybody draws it, and goes with its last user.
//   4. A key, a field or a list is a nine-slice: { Nine = new BakeEdges(8, 8, 8, 8) }, one picture for all sizes; with a grain, Tiled = true.
//   5. A box of the theme, shadow first: new BakedBox((w, h) => BakeForms.Shade(...), (w, h) => BakeForms.Edge(...)). Dispose it with the theme.
//   6. Flat is the ink that stands until the picture is there, and for good when the material fails: choose the material's middle tone.
//   7. Baker.Now.Book.Warm(names) reads a style's materials before they are needed; many numbers go in as a BakeTable; a live shader reads
//      a finished picture through Baked.Texture.
//
// In one frame the card bakes for at most BakePace.FrameMs and the processor for CpuMs and one part more; only a material that is new to
// the computer takes longer, once, for the compiler. At rest nothing is done at all.
public sealed partial class Baker : Node, IBakePress
{
    // The processor's share of a frame, in milliseconds; one part is always laid.
    public const double CpuMs = 1;
    private static Baker? now;
    // The one of the window. It comes into being with the first hold.
    public static Baker Now
    {
        get
        {
            if (now != null && IsInstanceValid(now)) return now;
            now = new Baker { Name = "Baker" }; if (Engine.GetMainLoop() is SceneTree { Root: { } root }) root.CallDeferred(Node.MethodName.AddChild, now);
            return now;
        }
    }

    // Where the materials are. The program stages the design folder beside itself; Look Lab sets its own.
    public static string Folder { get; set; } = "";
    public BakeBook Book { get; }
    // What the processor has needed since the start, in milliseconds: for the pictures, and for the compiler of new materials.
    public double Spent { get; private set; }
    public double Learning { get; private set; }

    // A picture's place: the texture on the card, the same as the window's drawing knows it, and what is needed until it is whole.
    private sealed class Place { public Rid Card, Window, Material; public readonly List<Rid> Tables = new(); }
    private readonly Dictionary<BakePicture, Place> places = new(); private readonly Dictionary<string, (Rid Shader, HashSet<string> Names)> shaders = new(StringComparer.Ordinal);
    private readonly Queue<(ulong Id, ulong Frame)> goes = new(); private readonly Queue<(ulong Frame, Rid Window, Rid Card)> bin = new(); private readonly List<Baked> holds = new();
    private readonly ConcurrentQueue<BakeHold> left = new(); private readonly Stopwatch cpu = new(); private readonly Godot.Collections.Array<Rid> sources = new(), press = new();
    private readonly List<(BakePiece Piece, int X, int Y)> printed = new(); private Rid pressCard; private int pressX, pressY, pressRow;
    private RenderingDevice? card; private bool looked, awake, closed; private ulong go, cpuFrame, laid = ulong.MaxValue, stampsOf = ulong.MaxValue;

    public Baker()
    {
        Book = new BakeBook(this, Safe.Report); Book.Woke += Rise; ProcessMode = ProcessModeEnum.Always; SetProcess(false);
    }

    internal void Add(Baked one) => holds.Add(one);
    internal void Remove(Baked one) => holds.Remove(one);
    // From the collector's thread: a hold whose box is gone.
    internal void Later(BakeHold hold) => left.Enqueue(hold);

    // ---- its time in the frame. It wakes with the first wish and sleeps when all stands, all times are known and nothing waits to be freed.
    internal void Rise()
    {
        if (awake || closed) return;
        awake = true; SetProcess(true); RenderingServer.FramePreDraw += BeforeDrawing;
    }

    private void Sleep() { if (!awake) return; awake = false; SetProcess(false); RenderingServer.FramePreDraw -= BeforeDrawing; }

    // The engine wakes every node that has a _Process when it enters the window.
    public override void _Ready() => SetProcess(awake);

    public override void _Process(double delta)
    {
        while (left.TryDequeue(out BakeHold? hold)) hold.Dispose();
        foreach (Baked one in holds.Where(one => one.Orphan).ToArray()) one.Dispose();
        ulong frame = Engine.GetProcessFrames(); Hear(frame);
        // What was drawn a moment ago may still be on its way to the card.
        while (bin.TryPeek(out var old) && old.Frame + 3 <= frame) { bin.Dequeue(); Burn(old.Window, old.Card); }
        // Without a card no frame is drawn, as in a run without a window: the flat ink is settled here.
        if (Gone != null) Lay();
        if (!Book.Busy && bin.Count == 0) Sleep();
    }

    // After all parts have been drawn and before the card gets the frame: what they wished a moment ago is laid now.
    private void BeforeDrawing() => Lay();
    internal void Lay()
    {
        try { Book.Lay((long)Engine.GetProcessFrames()); } catch (Exception ex) { Safe.Report(ex); }
    }

    // The card's own clock, as it stands for the frame that it has finished.
    private void Hear(ulong frame)
    {
        if (goes.Count == 0) return;
        var stamps = new Dictionary<string, ulong>(StringComparer.Ordinal);
        if (card != null && card.GetCapturedTimestampsFrame() is var of && of != stampsOf)
        {
            stampsOf = of;
            for (uint i = 0, count = card.GetCapturedTimestampsCount(); i < count; i++) if (card.GetCapturedTimestampName(i) is { } name && name.StartsWith("bake ", StringComparison.Ordinal)) stamps[name] = card.GetCapturedTimestampGpuTime(i);
        }
        // They come in their order. One is lost when a later one is there, as when somebody reads the window back from the card in between.
        double? took(ulong id) => stamps.TryGetValue($"bake {id} from", out ulong from) && stamps.TryGetValue($"bake {id} to", out ulong to) && to >= from ? (to - from) / 1e6 : null;
        ulong last = goes.Where(one => took(one.Id) != null).Select(one => one.Id).DefaultIfEmpty().Max();
        while (goes.TryPeek(out var one) && (one.Id <= last || one.Frame + 8 <= frame)) { goes.Dequeue(); Book.Timed(took(one.Id)); }
    }

    public override void _ExitTree() { if (IsQueuedForDeletion() || GetTree()?.Root is { } root && root.IsQueuedForDeletion()) Close(); }
    public override void _Notification(int what) { if (what == NotificationPredelete) Close(); }

    // The window ends: everything on the card goes now.
    private void Close()
    {
        if (closed) return;
        closed = true; Sleep(); foreach (BakePicture one in places.Keys.ToArray()) Free(one);
        while (bin.TryDequeue(out var old)) Burn(old.Window, old.Card);
        foreach (var (shader, _) in shaders.Values) RenderingServer.FreeRid(shader);
        foreach (Rid one in sources.Concat(press)) RenderingServer.FreeRid(one);
        shaders.Clear(); sources.Clear(); press.Clear(); if (ReferenceEquals(now, this)) now = null;
    }

    // ---- the press (IBakePress): one texture of 512 x 512 on which the parts are drawn, each then copied into its picture on the card. A
    // picture that is drawn on by itself would be filled and sent there by the processor first: 3 ms for a whole window against 0.03.
    public long Own => press.Count == 0 ? 0 : BakeBook.BytesOf(BakeBook.Tile, BakeBook.Tile);
    public string? Gone
    {
        get
        {
            if (!looked) { looked = true; card = RenderingServer.GetRenderingDevice(); }
            return closed ? "the baker is closed" : card == null || !IsInstanceValid(card) ? "there is no graphics device: the styles' materials stand in flat ink" : null;
        }
    }

    public string? Learn(string shader) { var time = Stopwatch.StartNew(); try { return Compile(shader); } finally { Learning += time.Elapsed.TotalMilliseconds; } }

    private string? Compile(string shader)
    {
        string folder = Folder.Length > 0 ? Folder : ProjectSettings.GlobalizePath("res://design/styles/materials"), text;
        try { text = BakeText.ForCard(BakeText.Read(shader, name => Path.Combine(folder, name) is var path && File.Exists(path) ? File.ReadAllText(path) : null)); }
        catch (FormatException ex) { return ex.Message; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return $"the material {shader} cannot be read: {ex.GetType().Name}"; }
        Rid made = RenderingServer.ShaderCreate(); RenderingServer.ShaderSetCode(made, text);
        // A shader that does not compile has no parameters. Godot has written the line and the reason into its own log.
        var names = RenderingServer.GetShaderParameterList(made).Select(one => one["name"].AsString()).ToHashSet(StringComparer.Ordinal);
        if (!names.Contains("bake_size")) { RenderingServer.FreeRid(made); return $"the material {shader} does not compile"; }
        shaders[shader] = (made, names); return null;
    }

    public string? Make(BakePicture picture) => Share(() =>
    {
        // As something that could be drawn on, though it is only copied to: any other texture is first filled by the processor, 0.2 ms each.
        BakeWish wish = picture.Wish; using var view = new RDTextureView();
        using var format = new RDTextureFormat { Width = (uint)picture.Width, Height = (uint)picture.Height, Format = RenderingDevice.DataFormat.R8G8B8A8Unorm, TextureType = RenderingDevice.TextureType.Type2D,
            UsageBits = RenderingDevice.TextureUsageBits.SamplingBit | RenderingDevice.TextureUsageBits.ColorAttachmentBit | RenderingDevice.TextureUsageBits.CanCopyToBit | RenderingDevice.TextureUsageBits.CanCopyFromBit };
        Rid made = card!.TextureCreate(format, view); if (!made.IsValid) return $"the card gives no room for {wish.Shader} of {picture.Width} x {picture.Height}";
        card.TextureClear(made, Flat(wish), 0, 1, 0, 1); places[picture] = new Place { Card = made, Window = RenderingServer.TextureRdCreate(made) }; return null;
    });

    // The numbers go into the material with the picture's first part, when the shader is known.
    private void Fill(BakePicture picture, Place place, Rid shader, HashSet<string> names)
    {
        BakeWish wish = picture.Wish; Rid to = place.Material = RenderingServer.MaterialCreate(); BakeEdges edges = wish.Nine?.At(wish.Scale) ?? default; RenderingServer.MaterialSetShader(to, shader);
        void set(string name, Variant value) { if (names.Contains(name)) RenderingServer.MaterialSetParam(to, name, value); else if (!name.StartsWith("bake_", StringComparison.Ordinal)) Safe.Report($"the material {wish.Shader} has no number {name}"); }
        set("bake_size", new Vector2(picture.Width, picture.Height)); set("bake_edge", new Vector4(edges.Left, edges.Top, edges.Right, edges.Bottom)); set("bake_scale", (float)wish.Scale); set("bake_seed", wish.Seed); set("bake_state", (int)wish.State);
        set("bake_tile", wish.Nine != null && wish.Tiled ? new Vector2(Math.Max(0, picture.Width - edges.Left - edges.Right), Math.Max(0, picture.Height - edges.Top - edges.Bottom)) : Vector2.Zero);
        foreach (var (name, n) in wish.Numbers)
            set(name, n.Length switch { 1 => (float)n[0], 2 => new Vector2((float)n[0], (float)n[1]), 3 => new Vector3((float)n[0], (float)n[1], (float)n[2]), 4 => new Vector4((float)n[0], (float)n[1], (float)n[2], (float)n[3]), _ => n.Select(one => (float)one).ToArray() });
        foreach (var (name, table) in wish.Tables)
        {
            float[] values = table.Values.ToArray(); byte[] bytes = new byte[values.Length * 4]; Buffer.BlockCopy(values, 0, bytes, 0, bytes.Length);
            using Image image = Image.CreateFromData(table.Width, table.Height, false, Image.Format.Rgbaf, bytes); Rid one = RenderingServer.Texture2DCreate(image); place.Tables.Add(one); set(name, one);
        }
    }

    public void Begin() { pressX = pressY = pressRow = 0; card!.CaptureTimestamp($"bake {++go} from"); }
    public void End() { Copy(); card!.CaptureTimestamp($"bake {go} to"); goes.Enqueue((go, Engine.GetProcessFrames())); }

    private void Clock() { if (Engine.GetProcessFrames() is var frame && frame != cpuFrame) { cpuFrame = frame; cpu.Reset(); } }
    private T Share<T>(Func<T> work) { Clock(); double before = cpu.Elapsed.TotalMilliseconds; cpu.Start(); try { return work(); } finally { cpu.Stop(); Spent += cpu.Elapsed.TotalMilliseconds - before; } }

    public bool Lay(in BakePiece piece)
    {
        Clock(); if (cpu.Elapsed.TotalMilliseconds > CpuMs && laid == cpuFrame) return false;
        BakePiece one = piece; laid = cpuFrame; return Share(() => Draw(one));
    }

    private bool Draw(BakePiece piece)
    {
        Place place = places[piece.Picture]; if (!place.Material.IsValid) { var (shader, names) = shaders[piece.Picture.Wish.Shader]; Fill(piece.Picture, place, shader, names); }
        if (press.Count == 0)
        {
            using Image white = Image.CreateEmpty(1, 1, false, Image.Format.Rgba8); white.Fill(Colors.White); sources.Add(RenderingServer.Texture2DCreate(white));
            press.Add(RenderingServer.TextureDrawableCreate(BakeBook.Tile, BakeBook.Tile, RenderingServer.TextureDrawableFormat.Rgba8, Colors.Transparent, false)); pressCard = RenderingServer.TextureGetRdTexture(press[0]);
        }
        // Side by side on the press, in rows; when it is full its parts are copied and it is used again.
        int wide = (piece.Width + BakeBook.Step - 1) / BakeBook.Step * BakeBook.Step, high = (piece.Height + BakeBook.Step - 1) / BakeBook.Step * BakeBook.Step;
        if (pressX + piece.Width > BakeBook.Tile) { pressX = 0; pressY += pressRow; pressRow = 0; }
        if (pressY + piece.Height > BakeBook.Tile) { Copy(); pressX = pressY = pressRow = 0; }
        RenderingServer.MaterialSetParam(place.Material, "bake_part", new Vector4(piece.X, piece.Y, piece.Width, piece.Height));
        RenderingServer.TextureDrawableBlitRect(press, new Rect2I(pressX, pressY, piece.Width, piece.Height), place.Material, Colors.White, sources, 0);
        printed.Add((piece, pressX, pressY)); pressX += wide; pressRow = Math.Max(pressRow, high); return true;
    }

    private void Copy()
    {
        foreach (var (piece, x, y) in printed)
            if (places.TryGetValue(piece.Picture, out Place? place) && card!.TextureCopy(pressCard, place.Card, new Vector3(x, y, 0), new Vector3(piece.X, piece.Y, 0), new Vector3(piece.Width, piece.Height, 1), 0, 0, 0, 0) is var error && error != Error.Ok) Safe.Report($"a part of {piece.Picture.Wish.Shader} was not copied: {error}");
        printed.Clear();
    }

    public void Whole(BakePicture picture) => Throw(places[picture]);
    public void Free(BakePicture picture) { if (!places.Remove(picture, out Place? place)) return; Throw(place); Bin(place.Window, place.Card); }
    private void Throw(Place place) { if (place.Material.IsValid) Bin(place.Material); foreach (Rid one in place.Tables) Bin(one); place.Material = default; place.Tables.Clear(); }
    private void Bin(Rid window, Rid onCard = default) { bin.Enqueue((Engine.GetProcessFrames(), window, onCard)); Rise(); }
    private void Burn(Rid window, Rid onCard) { RenderingServer.FreeRid(window); if (onCard.IsValid) card!.FreeRid(onCard); }

    internal Rid TextureOf(BakePicture? picture) => picture != null && places.TryGetValue(picture, out Place? place) ? place.Window : default;

    // The picture in its place. A nine-slice keeps its edges; every other picture that stands in for one of another size is drawn out.
    internal void Show(Rid item, BakePicture picture, Rect2 at, float cover = 1)
    {
        Rid texture = TextureOf(picture); BakeEdges edges = picture.Edges; Color? thin = cover < 1 ? new Color(1, 1, 1, cover) : null;
        if (picture.Wish.Nine == null) { RenderingServer.CanvasItemAddTextureRect(item, at, texture, false, thin); return; }
        var mode = picture.Wish.Tiled ? RenderingServer.NinePatchAxisMode.Tile : RenderingServer.NinePatchAxisMode.Stretch;
        RenderingServer.CanvasItemAddNinePatch(item, at, new Rect2(0, 0, picture.Width, picture.Height), texture, new Vector2(edges.Left, edges.Top), new Vector2(edges.Right, edges.Bottom), mode, mode, true, thin);
    }

    private static Color Flat(BakeWish wish, float cover = 1) => new((float)wish.Flat.R, (float)wish.Flat.G, (float)wish.Flat.B, (float)wish.FlatCover * cover);
    internal static void Flat(Rid item, BakeWish wish, Rect2 at, float cover = 1) { if (wish.FlatCover > 0) RenderingServer.CanvasItemAddRect(item, at, Flat(wish, cover)); }
}

// One picture of a part. It goes with the part; Dispose lets it go before.
public sealed class Baked : IDisposable
{
    private readonly BakeHold hold; private readonly Baker baker; private readonly CanvasItem? owner; private bool gone;

    // The owner is drawn again when its picture is there, and a picture of an owner that nobody sees may go when the budget is full. Without
    // an owner the picture always counts as seen, and Changed says when another one can be drawn.
    public Baked(CanvasItem? owner = null)
    {
        this.owner = owner; baker = Baker.Now; hold = baker.Book.Hold(owner == null ? null : () => GodotObject.IsInstanceValid(owner) && owner.IsVisibleInTree());
        hold.Changed += Later; baker.Add(this); if (owner == null) return;
        owner.VisibilityChanged += Wake; owner.TreeExited += Rise;
    }

    // Each hold's own, since two holds of one owner would be one connection, and the first that goes would take it from the other.
    private void Wake() => baker.Book.Wake();
    private void Rise() => baker.Rise();

    // A picture can be there while its owner, or another part, is being drawn: what is asked of a control within its own _Draw is lost.
    private bool told;
    private void Later() { if (told) return; told = true; Callable.From(Tell).CallDeferred(); }
    private void Tell()
    {
        told = false; if (gone) return;
        if (owner != null && GodotObject.IsInstanceValid(owner)) owner.QueueRedraw();
        Safe.Raise(Changed);
    }

    public event Action? Changed;
    internal bool Orphan => owner != null && !GodotObject.IsInstanceValid(owner);
    public BakePicture? Shown => hold.Shown;
    public BakeStage? State => hold.Now?.Stage;
    // For a live shader that reads the picture: RenderingServer.MaterialSetParam(material, name, Texture). Not valid while nothing stands.
    public Rid Texture => baker.TextureOf(hold.Shown);

    // The picture is wished and nothing is drawn: for what will be needed soon, or for a live shader.
    public void Ask(BakeWish? wish) => hold.Ask(wish);

    // In the owner's _Draw: the picture, or what stands in for it. A material that is known is often baked within this very call.
    public void Draw(BakeWish wish, Vector2 at = default)
    {
        if (owner != null) Draw(owner.GetCanvasItem(), wish, new Rect2(at, wish.Width, wish.Height));
    }

    public void Draw(Rid item, BakeWish wish, Rect2 at)
    {
        hold.Ask(wish); hold.Touch(); if (wish.Width <= 0 || wish.Height <= 0) return;
        if (hold.Now?.Stage is BakeStage.Waiting && baker.Book.Pace.Knows(wish.Shader)) baker.Lay();
        if (hold.Shown is { } picture) baker.Show(item, picture, at); else Baker.Flat(item, wish, at);
    }

    public void Dispose()
    {
        if (gone) return;
        gone = true; hold.Dispose(); baker.Remove(this); if (owner == null || !GodotObject.IsInstanceValid(owner)) return;
        owner.VisibilityChanged -= Wake; owner.TreeExited -= Rise;
    }
}

// A box of the theme from baked nine-slices, lowest first, such as a shadow and the body on it. Its pictures have their places at once, in
// flat ink, so nothing is drawn or laid out again when they are there. Dispose it when the theme is built anew.
public sealed partial class BakedBox : StyleBox
{
    // Places smaller than the two edges have pictures of their own; so many unseen ones are kept, beside those for all common sizes and any that
    // a visible control drew, which never go.
    private const int Most = 24;
    private sealed class Entry { public Entry(string key, BakeHold hold) { Key = key; Hold = hold; } public readonly string Key; public readonly BakeHold Hold; public readonly HashSet<ulong> Users = new(); }
    private readonly HashSet<string> common = new(StringComparer.Ordinal);
    private readonly Func<double, double, BakeForm>[] forms; private readonly List<Entry> holds = new(); private readonly Baker baker;

    public BakedBox(params Func<double, double, BakeForm>[] forms)
    {
        this.forms = forms; baker = Baker.Now;
        // The picture for all common sizes is wished now, so that the first key that is drawn finds it.
        foreach (var form in forms) { BakeWish wish = form(1000, 1000).Wish; common.Add(wish.Key()); Place(wish); }
    }

    private static bool Seen(Entry entry)
    {
        bool seen = false;
        entry.Users.RemoveWhere(id =>
        {
            if (InstanceFromId(id) is not CanvasItem item || !IsInstanceValid(item)) return true;
            if (item.IsVisibleInTree()) seen = true;
            return false;
        });
        return seen;
    }

    private BakeHold Place(BakeWish wish, CanvasItem? on = null)
    {
        string key = wish.Key(); int at = holds.FindIndex(one => one.Key == key);
        Entry use;
        if (at >= 0) { use = holds[at]; holds.RemoveAt(at); }
        else
        {
            while (holds.Count >= Most + common.Count && holds.FindIndex(one => !common.Contains(one.Key) && !Seen(one)) is >= 0 and var first) { holds[first].Hold.Dispose(); holds.RemoveAt(first); }
            use = new Entry(key, Hold());
        }
        if (on != null) use.Users.Add(on.GetInstanceId());
        holds.Add(use); use.Hold.Place(wish); return use.Hold;
    }

    // Who is drawn again when a picture changes its worth: where it found no room and was drawn in flat ink by hand, and where its material turns
    // out to be none. Only they are told; a word from the box itself would go through the theme and lay out the whole window again. The hold knows
    // the box weakly, so that one which is dropped is still collected.
    private readonly HashSet<ulong> waits = new(); private bool bare, told;
    private BakeHold Hold() { BakeHold hold = baker.Book.Hold(); var box = new WeakReference<BakedBox>(this); hold.Changed += () => { if (box.TryGetTarget(out BakedBox? one)) one.Late(hold); }; return hold; }
    private void Late(BakeHold hold)
    {
        if (!bare && hold.Now?.Stage != BakeStage.Failed) { if (holds.All(one => one.Hold.Now is not { Stage: BakeStage.Waiting or BakeStage.Laying })) waits.Clear(); return; }
        if (told) return;
        told = true; Callable.From(Tell).CallDeferred();
    }

    private void Tell()
    {
        told = false; if (!IsInstanceValid(this)) return;
        ulong[] all = waits.ToArray(); waits.Clear(); bare = false;
        foreach (ulong one in all) if (InstanceFromId(one) is CanvasItem item) item.QueueRedraw();
    }

    public override void _Draw(Rid toCanvasItem, Rect2 rect) => Show(toCanvasItem, rect, GetCurrentItemDrawn());

    // False: a material of it cannot be used, and whoever draws has to show by itself what the picture would say. `on` is who is drawn, cover how
    // much of it is seen.
    public bool Show(Rid to, Rect2 rect, CanvasItem? on, float cover = 1)
    {
        bool good = true, waiting = false; using var lap = Laps.In("baked ground");
        foreach (var form in forms)
        {
            var (wish, grown) = form(rect.Size.X, rect.Size.Y); if (wish.Width <= 0 || wish.Height <= 0) continue;
            var at = new Rect2(rect.Position - new Vector2(grown.Left, grown.Top), rect.Size + new Vector2(grown.Left + grown.Right, grown.Top + grown.Bottom)); BakeHold hold = Place(wish, on); BakeStage? stage = hold.Now?.Stage;
            if (hold.Now is { Placed: true } picture) baker.Show(to, picture, at, cover); else { bare |= stage != BakeStage.Failed; Baker.Flat(to, wish, at, cover); }
            good &= stage != BakeStage.Failed; waiting |= stage is null or BakeStage.Waiting or BakeStage.Laying;
        }
        if (waiting && on != null) waits.Add(on.GetInstanceId());
        return good;
    }

    // Everything of it that is drawn at any size stands.
    public bool Stands => holds.All(one => !common.Contains(one.Key) || one.Hold.Now?.Stage == BakeStage.Stands);

    public override Rect2 _GetDrawRect(Rect2 rect)
    {
        using var lap = Laps.In("its rect");
        foreach (var form in forms) { BakeEdges grown = form(rect.Size.X, rect.Size.Y).Out; rect = rect.Merge(rect.GrowIndividual(grown.Left, grown.Top, grown.Right, grown.Bottom)); }
        return rect;
    }

    protected override void Dispose(bool disposing) { foreach (Entry one in holds) { if (disposing) one.Hold.Dispose(); else baker.Later(one.Hold); } holds.Clear(); base.Dispose(disposing); }
}
