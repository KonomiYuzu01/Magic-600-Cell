using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Godot;

namespace Magic600.Chrome;

// Bodies with depth, lit once and then only shown (row GB1 of docs/progress/1.0/k2-style-format.md; the bodies are Model/Style/LightSet.cs).
// How a part uses it:
//   1. Build the set in a function that touches nothing of Godot, since it runs beside the window:
//      LitSet Pit() { var set = new LitSet(width, height, lamps); set.Use("steel").Plate(LitOutline.Octagon(x, y, r), -8, 0); ...; return set; }
//   2. Put a LitView where the set lies, below the controls, and give it the function: view.Show(Pit). Again with every new size or content.
//      Until the light is there the bodies stand as plain outlines; what stood before stays. view.Came says that another picture is shown.
//   3. What moves or glows is a part of the set: set.Part("step", 1, box, LitWay.Right, () => ...). Then view.State["step"].Come = .4; and
//      view.Send() once after all changes of a frame. That is a few numbers, in every frame if need be: no light is made for it.
//   4. What is drawn on the lit set by a shader of its own, such as the disc of a dial: LitPane dial = view.Pane("dial", place). Its material
//      includes bodies.gdshaderinc and bodies.set.gdshaderinc and gets all that the set has; its own numbers go in with dial.Number(...).
//   5. A piece of the set on its way to another place: view.Pane("bodies", place) with Carry(...).
//   6. Openings let the puzzle below the window show: set.Open(x, y, radius).
//   7. Two parts of one layer that take turns at the same place would hide each other, since a layer is lit with all its parts: one of the two
//      goes into the other layer.
//   8. From Show to its first light a small set needs about six frames, a whole window about twenty. What must open at once is a part
//      of a set that stands, or a view that was shown while it was hidden.
//   9. The first LitView reads the live material, which holds that frame: make it under the first page, or while a style is being chosen.
//
// The card lights for at most LitPace.FrameMs in a frame, and only when Baker.cs has nothing to do; at rest nothing is done.
public sealed partial class LightBaker : Node
{
    // The processor's share of a frame, in milliseconds; one step is always done.
    public const double CpuMs = 1;
    private static LightBaker? now;
    public static LightBaker Now
    {
        get
        {
            if (now != null && IsInstanceValid(now)) return now;
            now = new LightBaker { Name = "LightBaker" }; if (Engine.GetMainLoop() is SceneTree { Root: { } root }) root.CallDeferred(Node.MethodName.AddChild, now);
            return now;
        }
    }

    public LitPace Pace { get; } = new();
    // Since the start, in milliseconds: the processor's work, the longest of it in one frame, and the compiler, which runs beside the window.
    public double Spent { get; private set; }
    public double Longest { get; private set; }
    public double Learning { get; private set; }
    // The pictures that stand, and what is needed only while light is made.
    public long Bytes => pictures.Sum(one => one.Bytes);
    public long Needed => room?.Bytes ?? 0;
    public int Count => pictures.Count;
    public bool Busy => jobs.Count > 0 || Pace.Open > 0 || waiting > 0;

    private RenderingDevice? card; private bool looked, awake; private volatile bool closed; private LitMachine? machine; private Task<LitMachine>? making; private LitRoom? room; private LitPlan? plan; private ulong go, stampsOf = ulong.MaxValue; private int waiting; private long touched;
    private readonly List<Task> running = new();
    private readonly List<LitPicture> pictures = new(), jobs = new(); private readonly Queue<(ulong Id, ulong Frame)> goes = new(); private readonly Queue<(ulong Frame, Action Free)> bin = new(); private readonly ConcurrentQueue<Action> came = new();
    private readonly Dictionary<string, Shader?> live = new(StringComparer.Ordinal); private readonly Stopwatch cpu = new();

    public LightBaker() { ProcessMode = ProcessModeEnum.Always; SetProcess(false); }

    // Why nothing can be lit, or null.
    public string? Gone
    {
        get
        {
            if (!looked) { looked = true; card = RenderingServer.GetRenderingDevice(); }
            return closed ? "the light baker is closed" : card == null || !IsInstanceValid(card) ? "there is no graphics device: bodies stand as plain outlines" : fault;
        }
    }
    private string? fault;

    // ---- who wants which set
    internal void Ask(LitHold hold, Func<LitSet> build)
    {
        hold.Turn++; hold.Wanted = build; hold.Last = build; if (Gone is { } gone)
        {
            // The old light would stand for what is no longer there, so it goes, and the outlines are the new ones.
            Once(gone); Bare(hold); try { hold.Lay(build()); } catch (Exception ex) { Safe.Report(ex); } hold.Tell(); return;
        }
        if (!hold.Building) Start(hold);
    }

    // One build at a time for a view, always of what it wants last: a drag of the window's edge wishes a new size in every frame.
    private void Start(LitHold hold)
    {
        RenderingDevice on = card!; int turn = hold.Turn; Func<LitSet> build = hold.Wanted!; hold.Building = true; waiting++; Rise(); string folder = Folder; if (machine == null && making == null) making = Task.Run(() => new LitMachine(on, name => Text(folder, name)));
        // The bodies are built, and their corners sent to the card, beside the window.
        Track(Task.Run(() =>
        {
            try
            {
                LitSet set = build(); string key = set.Digest(); var plain = LitHold.Drawn(set); came.Enqueue(() =>
                {
                    waiting--; hold.Building = false; if (hold.Gone || closed) return;
                    if (Gone != null)
                    {
                        Func<LitSet>? next = hold.Turn != turn ? hold.Wanted : null; hold.Wanted = null;
                        if (closed || hold.Now is not { Stands: true } had || had.Key != key || next != null) Bare(hold);
                        if (next != null) { try { hold.Lay(next()); } catch (Exception ex) { Safe.Report(ex); } } else hold.Lay(set, plain);
                        hold.Tell(); return;
                    }
                    if (hold.Turn != turn) { Start(hold); return; }
                    hold.Wanted = null;
                    hold.Lay(set, plain); if (hold.Now?.Key == key) { hold.Tell(); return; }
                    LitPicture? picture = pictures.FirstOrDefault(one => one.Key == key); if (picture == null) { picture = new LitPicture(set, key) { Asked = Time.GetTicksMsec() }; pictures.Add(picture); jobs.Add(picture); picture.Load(on, this); }
                    picture.Touched = ++touched; picture.Users.Add(hold); if (hold.Now is { } before) { if (before.Stands && hold.Old == null) hold.Old = before; else Drop(hold, before); } hold.Now = picture; if (picture.Stands) { Drop(hold, hold.Old); hold.Old = null; } hold.Tell();
                });
            }
            catch (Exception ex) { came.Enqueue(() => { waiting--; hold.Building = false; Safe.Report(ex); if (closed || hold.Gone || hold.Turn == turn) return; if (Gone != null) { Func<LitSet>? next = hold.Wanted; hold.Wanted = null; Bare(hold); if (next != null) try { hold.Lay(next()); } catch (Exception more) { Safe.Report(more); } hold.Tell(); return; } Start(hold); }); }
        }));
    }

    internal void Later(Action work) => came.Enqueue(work);
    internal void Track(Task task) => running.Add(task);
    internal bool Closed => closed;
    internal void Wait() { waiting++; Rise(); }
    internal void Done() => waiting--;
    internal void Drop(LitHold hold, LitPicture? picture)
    {
        if (picture == null || !picture.Users.Remove(hold) || picture.Users.Count > 0) return;
        pictures.Remove(picture); if (jobs.IndexOf(picture) is var at && at >= 0) { jobs.RemoveAt(at); if (at == 0) { plan = null; room?.Forget(); } }
        picture.Free(this); Count_(); Rise();
    }
    private void Bare(LitHold hold) { LitPicture? a = hold.Now, b = hold.Old; hold.Now = hold.Old = null; Drop(hold, a); if (!ReferenceEquals(a, b)) Drop(hold, b); }
    internal void Leave(LitHold hold) { if (hold.Gone) return; hold.Gone = true; hold.Last = null; Bare(hold); }

    // The style's other pictures share one budget with what stays, and the light's own cap sits inside it. What is only needed for the work is
    // not in it: for that short time it would push out every picture that is hidden and leave the new ones in flat ink.
    private void Count_() => Count_(null);
    internal void Count_(LitPicture? keep)
    {
        IReadOnlyList<LitPicture> gone = LitBudget.Evict(pictures, one => one.Bytes, one => one.Users.Any(user => user.Seen), one => one.Touched, keep);
        var tell = new List<LitHold>();
        foreach (LitPicture one in gone)
        {
            pictures.Remove(one); if (jobs.IndexOf(one) is var at && at >= 0) { jobs.RemoveAt(at); if (at == 0) { plan = null; room?.Forget(); } }
            foreach (LitHold user in one.Users) { if (ReferenceEquals(user.Now, one)) user.Now = null; if (ReferenceEquals(user.Old, one)) user.Old = null; tell.Add(user); }
            one.Users.Clear(); one.Free(this);
        }
        if (Bytes > LitBudget.Full) Once($"the light's pictures fill their {LitBudget.Full / 1048576.0:0} MB");
        Baker.Now.Book.Beside = Bytes;
        foreach (LitHold user in tell.Distinct()) user.Tell();
    }
    internal void Seen(LitHold hold)
    {
        if (hold.Gone) return;
        if (hold.Now != null) hold.Now.Touched = ++touched;
        if (hold.Old != null) hold.Old.Touched = ++touched;
        if (hold.Now == null && !hold.Building && hold.Last is { } build && Gone == null) Ask(hold, build);
    }

    // ---- its time in the frame, as in Baker.cs
    internal void Rise() { if (awake || closed) return; awake = true; SetProcess(true); RenderingServer.FramePreDraw += BeforeDrawing; }
    private void Sleep() { if (!awake) return; awake = false; SetProcess(false); RenderingServer.FramePreDraw -= BeforeDrawing; }

    public override void _Process(double delta)
    {
        while (came.TryDequeue(out Action? work)) try { work(); } catch (Exception ex) { Safe.Report(ex); }
        running.RemoveAll(one => one.IsCompleted);
        ulong frame = Engine.GetProcessFrames(); Hear(frame); while (bin.TryPeek(out var old) && old.Frame + 3 <= frame) { bin.Dequeue(); old.Free(); }
        if (making is { IsCompleted: true }) { LitMachine? made = making.IsCompletedSuccessfully ? making.Result : null; making = null; Learning += made?.Took ?? 0; if (made?.Fault == null && made != null) machine = made; else { string why = made?.Fault ?? "the light baker's own shaders cannot be made"; made?.Free(); Stop(why); } }
        // What is only needed for the work goes when there is none.
        if (jobs.Count == 0 && waiting == 0 && room != null) { LitRoom done = room; room = null; Bin(done.Free); Count_(); }
        if (!Busy && making == null && bin.Count == 0 && came.IsEmpty) Sleep();
    }

    internal void Bin(Action free) { bin.Enqueue((Engine.GetProcessFrames(), free)); Rise(); }
    // No light can be made any more: what was to be lit stands in plain outlines, what is lit already stays until it is to be something else.
    internal void Stop(string why)
    {
        fault ??= why; Once(why); plan = null;
        foreach (LitPicture one in jobs.ToArray()) { jobs.Remove(one); foreach (LitHold user in one.Users.ToArray()) { Bare(user); user.Tell(); } }
    }
    private readonly HashSet<string> told = new(); private void Once(string line) { if (told.Add(line)) Safe.Report(line); }

    private void BeforeDrawing()
    {
        if (jobs.Count == 0 || machine == null || Baker.Now.Book.Busy || !Settled(jobs[0])) return;
        cpu.Restart(); try { Work(jobs[0]); } catch (Exception ex) { Stop("the light baker stopped: " + ex.Message); }
        double took = cpu.Elapsed.TotalMilliseconds; Spent += took; Longest = Math.Max(Longest, took);
    }

    // A set of another size than the one that stands waits a moment: each size needs a room of its own, and the next one may be on its way.
    private const ulong SizeMs = 150;
    private static bool Settled(LitPicture one) => Time.GetTicksMsec() - one.Asked >= SizeMs || one.Users.All(user => user.Old is not { } old || old.Set.Width == one.Set.Width && old.Set.Height == one.Set.Height);

    private void Work(LitPicture one)
    {
        if (one.Corners == null) return;
        if (room == null || !room.Fits(one.Set)) { if (room != null) Bin(room.Free); room = new LitRoom(card!, machine!, one.Set); plan = null; }
        // Its making and the first look are not done in one frame: each of the two takes the processor some milliseconds.
        for (bool some = false; ; some = true) { if (!room.Make()) { if (some) return; break; } if (cpu.Elapsed.TotalMilliseconds > CpuMs) return; }
        if (plan == null) { plan = new LitPlan(one.Set.Layers); room.Begin(one); }
        var did = new Dictionary<LitWork, int>(); double left = LitPace.FrameMs; bool begun = false;
        while (!plan.Done)
        {
            LitStep step = plan.Now; if (step.Work == LitWork.Lay && !room.Found) break;
            double cost = Pace.Of(step.Work); if (begun && (cost > left || cpu.Elapsed.TotalMilliseconds > CpuMs)) break;
            if (!begun) { begun = true; card!.CaptureTimestamp($"light {++go} from"); }
            bool seen = one.Stands; room.Do(step, plan.Passes, one, this); left -= cost; did[step.Work] = did.GetValueOrDefault(step.Work) + 1; plan.Next(); one.Passes = plan.Seen ? Math.Max(one.Passes, LitLight.First) : 0; if (!seen && plan.Seen) { one.Stands = true; Came(one); }
        }
        if (begun) { card!.CaptureTimestamp($"light {go} to"); goes.Enqueue((go, Engine.GetProcessFrames())); Pace.Did(did); }
        if (plan.Done) { one.Passes = plan.Passes; jobs.Remove(one); plan = null; one.Unload(this); Count_(); foreach (LitHold user in one.Users.ToArray()) user.Tell(); }
    }

    private void Came(LitPicture one) { Count_(); foreach (LitHold user in one.Users.ToArray()) { if (ReferenceEquals(user.Now, one)) { Drop(user, user.Old); user.Old = null; } user.Tell(); } }

    private void Hear(ulong frame)
    {
        if (goes.Count == 0) return;
        var stamps = new Dictionary<string, ulong>(StringComparer.Ordinal);
        if (card != null && card.GetCapturedTimestampsFrame() is var of && of != stampsOf) { stampsOf = of; for (uint i = 0, count = card.GetCapturedTimestampsCount(); i < count; i++) if (card.GetCapturedTimestampName(i) is { } name && name.StartsWith("light ", StringComparison.Ordinal)) stamps[name] = card.GetCapturedTimestampGpuTime(i); }
        double? took(ulong id) => stamps.TryGetValue($"light {id} from", out ulong from) && stamps.TryGetValue($"light {id} to", out ulong to) && to >= from ? (to - from) / 1e6 : null;
        ulong last = goes.Where(one => took(one.Id) != null).Select(one => one.Id).DefaultIfEmpty().Max();
        while (goes.TryPeek(out var one) && (one.Id <= last || one.Frame + 8 <= frame)) { goes.Dequeue(); Pace.Timed(took(one.Id)); }
    }

    // ---- the live shaders
    private static string Folder => Baker.Folder.Length > 0 ? Baker.Folder : ProjectSettings.GlobalizePath("res://design/styles/materials");
    private static string? Text(string folder, string name) => Path.Combine(folder, name) is var path && File.Exists(path) ? File.ReadAllText(path) : null;
    internal Shader? Live(string name)
    {
        if (live.TryGetValue(name, out Shader? known)) return known;
        try
        {
            string folder = Folder; var made = new Shader { Code = BakeText.Live(name, file => Text(folder, file)) }; if (RenderingServer.GetShaderParameterList(made.GetRid()).Any(one => one["name"].AsString() == "set_size")) return live[name] = made;
            Once($"the live material {name} does not compile, or does not show a set");
        }
        catch (Exception ex) when (ex is FormatException or IOException or UnauthorizedAccessException) { Once(ex is FormatException ? ex.Message : $"the live material {name} cannot be read: {ex.GetType().Name}"); }
        return live[name] = null;
    }

    public override void _ExitTree() { if (IsQueuedForDeletion() || GetTree()?.Root is { } root && root.IsQueuedForDeletion()) Close(); }
    public override void _Notification(int what) { if (what == NotificationPredelete) Close(); }
    private void Close()
    {
        if (closed) return;
        closed = true; Sleep();
        // Work on a thread that never ends must not keep the window open: after ten seconds what it may still touch is left to the end of the process.
        Task[] all = making != null ? running.Append(making).ToArray() : running.ToArray(); running.Clear(); bool rests; try { rests = Task.WaitAll(all, 10000); } catch (AggregateException) { rests = all.All(one => one.IsCompleted); }
        if (!rests) { if (ReferenceEquals(now, this)) now = null; return; }
        if (making is { IsCompletedSuccessfully: true }) making.Result.Free(); making = null;
        foreach (LitPicture one in pictures) one.Free(this); pictures.Clear(); jobs.Clear();
        while (came.TryDequeue(out Action? work)) try { work(); } catch (Exception ex) { Safe.Report(ex); }
        if (room != null) { room.Free(); room = null; }
        if (machine != null) { machine.Free(); machine = null; }
        while (bin.TryDequeue(out var old)) old.Free(); live.Clear(); if (ReferenceEquals(now, this)) now = null;
    }
}

// A view's hold on one set at a time. It keeps the last one until the next one can be seen.
internal sealed class LitHold
{
    private readonly Func<bool>? seen;
    internal LitHold(Func<bool>? seen = null) { this.seen = seen; }
    public bool Seen { get { try { return seen?.Invoke() ?? true; } catch (Exception) { return true; } } }
    public int Turn; public bool Gone, Building; public Func<LitSet>? Wanted, Last; public LitSet? Plain; public LitPicture? Now, Old; public event Action? Changed;
    // The plain outlines as the window draws them, one call for what stands still and one for each part.
    public IReadOnlyList<(string? Part, int[] Triangles, Vector2[] Corners, Color[] Inks)> Flats = Array.Empty<(string?, int[], Vector2[], Color[])>();
    public void Lay(LitSet set, IReadOnlyList<(string?, int[], Vector2[], Color[])>? drawn = null) { Plain = set; Flats = drawn ?? Drawn(set); }
    public static IReadOnlyList<(string? Part, int[] Triangles, Vector2[] Corners, Color[] Inks)> Drawn(LitSet set)
    {
        Color[] inks = set.Stuffs.Select(one => one.Flat).Select(ink => new Color((float)ink.R, (float)ink.G, (float)ink.B)).ToArray();
        return set.Plain().Select(one => (one.Part > 0 ? set.Parts[one.Part - 1].Name : null, one.Triangles, one.Corners.Select(at => new Vector2(at.X, at.Y)).ToArray(), one.Stuffs.Select(stuff => inks[stuff]).ToArray())).ToArray();
    }
    public LitPicture? Shown => Now is { Stands: true } ? Now : Old;
    internal void Tell() => Safe.Raise(Changed);
}

// What stays of a set: its light. What stands still has four pictures, each layer of parts six, of which only the squares are kept that hold something.
internal sealed class LitPicture
{
    public LitPicture(LitSet set, string key) { Set = set; Key = key; }
    public readonly LitSet Set; public readonly string Key; public readonly List<LitHold> Users = new(); public bool Stands; public int Passes; public ulong Asked; public long Touched; public readonly Dictionary<string, (Rid Card, Rid Window, long Bytes)> Pictures = new(StringComparer.Ordinal); public readonly LitTiles?[] Tiles = new LitTiles?[LitSet.MostLayers + 1];
    public (Rid Buffer, Rid[] Arrays)? Corners; private volatile bool gone;
    public long Bytes => Pictures.Values.Sum(one => one.Bytes);

    public void Load(RenderingDevice card, LightBaker baker)
    {
        LitSet set = Set; baker.Wait(); baker.Track(Task.Run(() =>
        {
            try
            {
                int layers = set.Layers + 1, all = 0; for (int i = 0; i < layers; i++) all += set.Corners(i).Length; byte[] bytes = new byte[Math.Max(1, all) * LitCorner.Bytes]; var from = new int[layers]; int at = 0;
                for (int i = 0; i < layers; i++) { from[i] = at; MemoryMarshal.AsBytes(set.Corners(i)).CopyTo(bytes.AsSpan(at * LitCorner.Bytes)); at += set.Corners(i).Length; }
                if (gone || baker.Closed) { baker.Later(baker.Done); return; }
                Rid buffer = card.VertexBufferCreate((uint)bytes.Length, bytes); if (!buffer.IsValid) throw new InvalidOperationException("the card gives no room for the light baker's corners");
                baker.Later(() =>
                {
                    baker.Done();
                    if (gone || baker.Closed) { if (buffer.IsValid) RenderingServer.GetRenderingDevice()?.FreeRid(buffer); return; }
                    try { Corners = (buffer, from.Select((first, i) => LitMachine.Corners(card, buffer, first, set.Corners(i).Length)).ToArray()); }
                    catch (Exception ex) { if (buffer.IsValid) RenderingServer.GetRenderingDevice()?.FreeRid(buffer); baker.Stop("the light baker stopped: " + ex.Message); }
                });
            }
            catch (Exception ex) { baker.Later(() => { baker.Done(); if (!baker.Closed) baker.Stop("the light baker stopped: " + ex.Message); }); }
        }));
    }

    public Rid Put(RenderingDevice card, LightBaker baker, string name, int width, int height, RenderingDevice.DataFormat format, int bytes, byte[]? data = null)
    {
        Take(baker, name); var (made, _) = LitRoom.Texture(card, width, height, format, bytes, data); Pictures[name] = (made, RenderingServer.TextureRdCreate(made), (long)width * height * bytes); baker.Count_(this); return made;
    }
    private void Take(LightBaker baker, string name) { if (Pictures.Remove(name, out var old)) baker.Bin(() => { RenderingServer.FreeRid(old.Window); RenderingServer.GetRenderingDevice()?.FreeRid(old.Card); }); }
    // The corners are only needed while light is made.
    public void Unload(LightBaker baker) { if (Corners is { } had) { Corners = null; baker.Bin(() => RenderingServer.GetRenderingDevice()?.FreeRid(had.Buffer)); } }
    public void Free(LightBaker baker) { gone = true; Unload(baker); foreach (string one in Pictures.Keys.ToArray()) Take(baker, one); }
}

// ---- what stands in the window

// Shows a set. Its size may differ from the set's for a while, as during a drag of the window's edge: then it is drawn out.
public sealed partial class LitView : Control
{
    private readonly LitHold hold; private readonly List<LitPane> panes = new(); private readonly LightBaker baker; private LitPicture? shown; private readonly float[] come = new float[4 * LitSet.MostParts], glow = new float[4 * LitSet.MostParts];

    public LitView() { MouseFilter = MouseFilterEnum.Ignore; baker = LightBaker.Now; hold = new LitHold(() => IsInstanceValid(this) && IsVisibleInTree()); hold.Changed += Changed; VisibilityChanged += OnVisible; Ground = Pane("bodies", default); Ground.SetAnchorsPreset(LayoutPreset.FullRect); Ground.Visible = false; }
    private void OnVisible() { if (IsInstanceValid(this) && IsVisibleInTree()) baker.Seen(hold); }
    public LitPane Ground { get; }
    public LitState State { get; } = new();
    // The set whose light is shown, or whose plain outlines; null before the first.
    public LitSet? Lies => shown?.Set ?? hold.Plain;
    public bool Lit => shown != null;
    // How often it has been seen in the light: the quick picture has few looks, the one that stays has LitLight.Full.
    public int Looks => shown?.Passes ?? 0;
    public event Action? Came;

    public void Show(Func<LitSet> build) => baker.Ask(hold, build);

    // A place on the set that a live material of its own draws, over the ground and in its light.
    public LitPane Pane(string material, Rect2 at) { var pane = new LitPane(this, material) { Position = at.Position, Size = at.Size, MouseFilter = MouseFilterEnum.Ignore }; panes.Add(pane); AddChild(pane); pane.Fill(shown); return pane; }
    internal void Forget(LitPane pane) => panes.Remove(pane);

    private void Changed()
    {
        if (!IsInstanceValid(this)) return;
        bool other = !ReferenceEquals(shown, hold.Shown); shown = hold.Shown; foreach (LitPane one in panes) one.Fill(shown); Ground.Visible = shown != null; Send(); QueueRedraw(); if (other) Safe.Raise(Came);
    }

    // After State was changed, once in a frame.
    public void Send()
    {
        if (shown == null) { if (hold.Plain != null) QueueRedraw(); return; }
        State.Pack(shown.Set, come, glow); foreach (LitPane one in panes) one.Take(State, shown.Set, MemoryMarshal.Cast<float, Vector4>(come).ToArray(), MemoryMarshal.Cast<float, Vector4>(glow).ToArray());
    }

    public override void _Draw()
    {
        if (shown != null || hold.Plain is not { } set) return;
        // Without light: every outline in the plain colour of its stuff, lowest first, each part whole or not there.
        DrawSetTransform(Vector2.Zero, 0, new Vector2(Size.X / set.Width, Size.Y / set.Height));
        foreach (var (part, triangles, corners, inks) in hold.Flats) if (part == null || State.There(part)) RenderingServer.CanvasItemAddTriangleArray(GetCanvasItem(), triangles, corners, inks);
        DrawSetTransform(Vector2.Zero, 0, Vector2.One);
    }

    public override void _Notification(int what) { if (what == NotificationEnterTree) OnVisible(); if (what == NotificationPredelete) { VisibilityChanged -= OnVisible; hold.Changed -= Changed; if (IsInstanceValid(baker)) baker.Leave(hold); } }
}

// One place in which a live material draws a lit set.
public sealed partial class LitPane : Control
{
    private readonly LitView view; private readonly ShaderMaterial? material; private LitPicture? picture; private Vector4[] come = Array.Empty<Vector4>(), glow = Array.Empty<Vector4>(); private readonly Dictionary<string, Variant> sent = new(StringComparer.Ordinal); private readonly HashSet<string> names = new(StringComparer.Ordinal);
    internal LitPane(LitView view, string shader)
    {
        this.view = view; if (LightBaker.Now.Live(shader) is not { } live) return;
        Material = material = new ShaderMaterial { Shader = live }; foreach (var one in RenderingServer.GetShaderParameterList(live.GetRid())) names.Add(one["name"].AsString());
    }

    // A number of the pane's own material.
    public void Number(string name, Variant value) => Put(name, value);
    // A piece of the set, drawn at another place of the pane. form: 0 corners cut by `cut`, 1 a ring of eight sides whose hole has the share `inner`,
    // 2 eight sides. up: how high it is over the ground, in pixels; its shadow needs about twice that around it.
    public void Carry(Rect2 from, Rect2 to, int form = 0, double cut = 0, double inner = 0, double up = 0)
    {
        Put("piece_from", new Vector4(from.Position.X, from.Position.Y, from.Size.X, from.Size.Y)); Put("piece_to", new Vector4(to.Position.X, to.Position.Y, to.Size.X, to.Size.Y)); Put("piece_form", new Vector4(form, (float)inner, (float)cut, (float)up));
    }

    private void Put(string name, Variant value)
    {
        if (material == null || !names.Contains(name) || sent.TryGetValue(name, out Variant old) && old.VariantType != Variant.Type.Rid && old.Equals(value)) return;
        sent[name] = value; RenderingServer.MaterialSetParam(material.GetRid(), name, value);
    }

    internal void Fill(LitPicture? other)
    {
        bool had = picture != null; picture = other; if (picture == null || material == null) { if (had && material != null) QueueRedraw(); return; }
        foreach (var (name, one) in picture.Pictures) Put(name, one.Window);
        LitSet set = picture.Set; Put("set_layers", set.Layers); Put("set_size", new Vector2(set.Width, set.Height)); Put("set_unit", (float)set.Unit); Put("pane_size", Size); Put("openings", set.Openings.Count); var open = new Vector4[LitSet.MostOpenings]; for (int i = 0; i < set.Openings.Count; i++) { LitOpening o = set.Openings[i]; open[i] = new Vector4((float)o.X, (float)o.Y, (float)o.Radius, o.Round ? 1 : 0); } Put("open_at", open); QueueRedraw();
    }

    private static Vector4[] Boxes(int most, IEnumerable<Vector4> some) { var all = new Vector4[most]; int i = 0; foreach (Vector4 one in some) if (i < most) all[i++] = one; return all; }
    internal void Take(LitState s, LitSet set, Vector4[] c, Vector4[] g)
    {
        if (!c.AsSpan().SequenceEqual(come)) { come = c; Put("part_come", c); } if (!g.AsSpan().SequenceEqual(glow)) { glow = g; Put("part_glow", g); }
        Put("exposure", (float)s.Exposure); Put("guide", (float)s.Guide); Put("pit", new Vector4((float)s.Pit.X, (float)s.Pit.Y, (float)s.Pit.Radius, 0)); Put("scan", new Vector2((float)s.Scan, (float)s.ScanStrength));
        Put("touched", new Vector4((float)s.Touched.X, (float)s.Touched.Y, (float)s.Touched.Width, (float)s.Touched.Height)); Put("touch", (float)s.Touch); Put("change", new Vector4((float)s.Changed, s.FromRight ? 1 : 0, (int)s.Change, 0)); Put("hold", new Vector2((float)s.HoldTop, (float)s.HoldFoot));
        int shifts = Math.Min(s.Shifts.Count, LitState.MostShifts), gives = Math.Min(s.Gives.Count, LitState.MostGives); Put("shifts", shifts); Put("gives", gives);
        if (shifts > 0) { Put("shift_box", Boxes(LitState.MostShifts, s.Shifts.Select(b => new Vector4((float)b.X, (float)b.Y, (float)b.Width, (float)b.Height)))); Put("shift_by", Boxes(LitState.MostShifts, s.Shifts.Select(b => new Vector4((float)b.ByX, (float)b.ByY, 0, 0)))); }
        if (gives > 0) { Put("give_box", Boxes(LitState.MostGives, s.Gives.Select(b => new Vector4((float)b.X, (float)b.Y, (float)b.Width, (float)b.Height)))); Put("give_gone", Boxes(LitState.MostGives, s.Gives.Select(b => new Vector4((float)b.Gone, 0, 0, 0)))); }
    }

    public override void _Draw() { if (material == null || picture == null) return; Put("pane_size", Size); DrawRect(new Rect2(Vector2.Zero, Size), Colors.White); }
    public override void _Notification(int what) { if (what == NotificationResized) QueueRedraw(); if (what == NotificationPredelete && IsInstanceValid(view)) view.Forget(this); }
}
