using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;

// Product calls cannot run inside sa2_scene_trace_begin/end. Keep their evidence separate from the
// built-in scene's label probe. The same surface, PresentMon capture and display statistics are used.
internal sealed unsafe class ReferenceScene
{
    private const int Slots = 259800, Pieces = 177120;
    private readonly Native _api;
    private readonly nint _ctx, _adapter;
    private readonly Action<string, int> _require;
    private readonly Level2Arguments _args;
    private readonly int _width, _height;
    private readonly long _frequency;
    private readonly uint[][] _labels = { new uint[Slots], new uint[Slots] };
    private readonly byte[][] _hash = new byte[2][];
    private readonly byte[] _moving = new byte[Pieces];
    private readonly Sa2Pane[] _panes;
    private readonly ulong[] _slots;
    private readonly byte[][] _source;
    private float[] _u, _v;
    private float _angle;
    private ulong _revision = ulong.MaxValue, _ticket, _peakBytes;
    private byte[] _capture;
    private string _captureDigest;
    private long _start, _stop, _choice, _captureStart;

    private sealed class Frame
    {
        public int frame { get; init; }
        public long qpc { get; init; }
        public ulong id { get; init; }
        public ulong sequence { get; init; }
        public ulong turn { get; init; }
        public double phase { get; init; }
        public bool references { get; init; }
        public ulong? revision { get; set; }
        public ulong? gpu_ns { get; set; }
        public ulong? display_qpc { get; set; }
        public string selected_digest { get; set; }
    }

    private readonly List<Frame> _frames = new();

    public ReferenceScene(Native api, nint ctx, Action<string, int> require, Level2Arguments args,
        ulong adapter, int width, int height, long frequency)
    {
        _api = api; _ctx = ctx; _require = require; _args = args;
        _adapter = (nint)adapter; _width = width; _height = height; _frequency = frequency;
        int count = args.reference_panes;
        _panes = new Sa2Pane[count + 1];
        _slots = new ulong[count + 1];
        _source = new byte[count + 1][];
        for (int i = 0; i <= count; i++)
        {
            int x = i == 0 ? 0 : width / 2, y = i == 0 ? 0 : height * (i - 1) / count;
            _panes[i] = new Sa2Pane {
                view = (ulong)i + 1, view_generation = 1, x = x, y = y,
                width = (uint)(i == 0 ? width / 2 : width - x),
                height = (uint)(i == 0 ? height : height * i / count - y),
                style = i == 0 ? 1u : 0u
            };
        }
    }

    private static Stream Input(string name) => typeof(ReferenceScene).Assembly.GetManifestResourceStream(name)
        ?? throw new InvalidDataException("missing W3 resource");

    public void Initialize()
    {
        using var json = Input("turn.json");
        using var doc = JsonDocument.Parse(json);
        var turn = doc.RootElement;
        _u = turn.GetProperty("plane_u").Deserialize<float[]>();
        _v = turn.GetProperty("plane_v").Deserialize<float[]>();
        _angle = turn.GetProperty("angle").GetSingle();
        var src = turn.GetProperty("move_src").Deserialize<int[]>();
        var dst = turn.GetProperty("move_dst").Deserialize<int[]>();
        if (_u.Length != 4 || _v.Length != 4 || src.Length != 4600 || dst.Length != src.Length)
            throw new InvalidDataException("W3 turn");
        for (uint i = 0; i < Slots; ++i) _labels[0][i] = _labels[1][i] = i;
        for (int i = 0; i < src.Length; ++i) _labels[1][dst[i]] = _labels[0][src[i]];
        for (int i = 0; i < 2; ++i)
        {
            _hash[i] = SHA256.HashData(MemoryMarshal.AsBytes(_labels[i].AsSpan()));
            string oracle = i == 0 ? "revision_even_sha256" : "revision_odd_sha256";
            if (!_hash[i].AsSpan().SequenceEqual(Convert.FromHexString(turn.GetProperty("labels").GetProperty(oracle).GetString())))
                throw new InvalidDataException("W3 label digest");
        }
        using var pieces = Input("slot_piece.u32");
        uint[] piece = new uint[Slots];
        pieces.ReadExactly(MemoryMarshal.AsBytes(piece.AsSpan()));
        foreach (var slot in turn.GetProperty("moving_slots").EnumerateArray()) _moving[piece[slot.GetInt32()]] = 1;
        if (_moving.Count(b => b == 1) != 3097 || piece.Count(p => _moving[p] == 1) != 4605)
            throw new InvalidDataException("W3 moving pieces");
        Sa2ViewStyle style = new() { struct_size = Native.ViewStyleSize, tint_mode = 2, outline_width = 0.08f };
        style.matrix[0] = style.matrix[4] = style.matrix[8] = 1;
        style.palette[4] = style.palette[5] = style.palette[7] = 1;
        _require("sa2_view_style_set", _api.sa2_view_style_set(_ctx, 1, &style));
    }

    // One synthetic off-lattice image at half a W3 turn, then the two exact lattice endpoints.
    private void Choose()
    {
        int[] index = Array.ConvertAll(_moving, b => (int)b), lattice = { 0, -1 };
        float[] poses = new float[32];
        double c = Math.Cos(_angle / 2), s = Math.Sin(_angle / 2);
        for (int r = 0; r < 4; ++r)
        for (int k = 0; k < 4; ++k)
        {
            int j = r * 4 + k;
            poses[j] = r == k ? 1 : 0;
            poses[16 + j] = (float)(poses[j] + (c - 1) * (_u[r] * _u[k] + _v[r] * _v[k])
                + s * (_v[r] * _u[k] - _u[r] * _v[k]));
        }
        using var digest = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        digest.AppendData(MemoryMarshal.AsBytes(_labels[0].AsSpan()));
        digest.AppendData(MemoryMarshal.AsBytes(index.AsSpan()));
        digest.AppendData(MemoryMarshal.AsBytes(poses.AsSpan()));
        digest.AppendData(MemoryMarshal.AsBytes(lattice.AsSpan()));
        _source[1] = digest.GetHashAndReset();
        fixed (int* indices = index, keys = lattice)
        fixed (float* matrices = poses)
        for (int i = 1; i < _panes.Length; i++)
        {
            int parity = i == 3 ? 1 : 0;
            if (i != 1) _source[i] = _hash[parity];
            fixed (uint* labels = _labels[parity])
            {
                Sa2EngineImage image = new() { struct_size = Native.EngineImageSize, labels = labels, revision = (ulong)i };
                if (i == 1)
                {
                    image.pose_count = 2; image.pose_index = indices; image.poses = matrices; image.pose_lattice = keys;
                }
                _source[i].CopyTo(new Span<byte>(image.digest, 32));
                ulong slot = 0;
                _require("sa2_reference_create", _api.sa2_reference_create(_ctx, image.pose_count, &slot));
                _slots[i] = slot;
                _require("sa2_reference_prepare", _api.sa2_reference_prepare(_ctx, slot, &image));
            }
        }
    }

    private void Capture(float* camera)
    {
        uint w = Math.Min(4096u, _panes[1].width), h = Math.Min(4096u, _panes[1].height);
        _capture = new byte[w * h * 4];
        ulong ticket = 0;
        _require("sa2_reference_render", _api.sa2_reference_render(_ctx, _slots[1], camera, w, h, &ticket));
        _ticket = ticket;
    }

    public void Draw(ulong sequence, long origin, long traceStart)
    {
        _start = traceStart;
        long now = Level2Windows.Clock();
        double elapsed = (now - origin) * 1000.0 / (_frequency * _args.turn_ms);
        ulong turn = (ulong)elapsed;
        double phase = elapsed - turn;
        Sa2FrameInput input = new() {
            struct_size = Native.FrameInputSize, target = Native.SA2_TARGET_SURFACE, device_epoch = 1,
            surface = 1, surface_generation = 1, sequence = sequence, engine_revision = turn, view = 1,
            view_generation = 1, camera = sequence, viewport_width = (uint)_width, viewport_height = (uint)_height
        };
        double angle = sequence * 0.002;
        input.camera_matrix[0] = input.camera_matrix[15] = (float)Math.Cos(angle);
        input.camera_matrix[3] = (float)Math.Sin(angle);
        input.camera_matrix[12] = -input.camera_matrix[3];
        input.camera_matrix[5] = input.camera_matrix[10] = 1;
        // Select before the measured interval so its first present already has the requested layout.
        if (_choice == 0 && _start != 0 && now >= _start + 9 * _frequency)
        {
            _choice = now;
            Choose();
        }
        if (_captureStart == 0 && _choice != 0 && now >= _start + 11 * _frequency)
        {
            _captureStart = now;
            Capture(input.camera_matrix);
        }
        fixed (byte* moving = _moving)
        fixed (float* u = _u, v = _v)
        {
            if (_revision != turn)
            {
                int parity = (int)(turn & 1);
                fixed (uint* labels = _labels[parity])
                {
                    Sa2EngineImage image = new() { struct_size = Native.EngineImageSize, revision = turn, labels = labels };
                    _hash[parity].CopyTo(new Span<byte>(image.digest, 32));
                    ulong adopted = 0;
                    _require("sa2_engine_adopt", _api.sa2_engine_adopt(_ctx, &image, &adopted));
                    if (adopted != turn) throw new InvalidDataException("W3 adoption");
                    _revision = turn;
                }
                _require("sa2_style_set", _api.sa2_style_set(_ctx, turn, moving, 1));
            }
            // The product rotates back from the adopted pose. W3 starts at that pose.
            float t = (float)(phase * phase * (3 - 2 * phase));
            _require("sa2_transform_set", _api.sa2_transform_set(_ctx, turn, u, v, turn % 2 == 0 ? -_angle : _angle, moving, 1 - t));
        }
        ulong id = 0;
        uint count = (uint)_panes.Length;
        fixed (Sa2Pane* panes = _panes)
        fixed (ulong* slots = _slots)
        {
            for (int i = 0; i < count; ++i)
                new ReadOnlySpan<float>(input.camera_matrix, 16).CopyTo(new Span<float>(panes[i].camera_matrix, 16));
            if (_choice == 0)
                _require("sa2_frame_submit_panes", _api.sa2_frame_submit_panes(_ctx, &input, panes, count, &id));
            else
                _require("sa2_frame_submit_references", _api.sa2_frame_submit_references(_ctx, &input, panes, slots, count, &id));
        }
        if (_start != 0)
        {
            _frames.Add(new Frame { frame = _frames.Count, qpc = now, id = id, sequence = sequence,
                turn = turn, phase = phase, references = _choice != 0 });
            SampleMemory();
        }
        Collect();
    }

    private Frame Find(ulong id, ulong sequence)
    {
        if (_frames.Count == 0 || id < _frames[0].id) return null; // preroll
        Frame f = _frames[checked((int)(id - _frames[0].id))];
        if (f.id != id || f.sequence != sequence) throw new InvalidDataException("unknown frame");
        return f;
    }

    private void Collect()
    {
        const int capacity = 16;
        Sa2FrameReport* reports = stackalloc Sa2FrameReport[capacity];
        Sa2PresentedRow* shown = stackalloc Sa2PresentedRow[capacity];
        for (int i = 0; i < capacity; ++i)
        {
            reports[i].struct_size = Native.FrameReportSize;
            shown[i].struct_size = Native.PresentedRowSize;
        }
        uint n = 0;
        _require("sa2_frame_reports", _api.sa2_frame_reports(_ctx, reports, capacity, &n));
        for (int i = 0; i < n; ++i)
        {
            var row = reports[i];
            _require("product frame", row.error);
            var frame = Find(row.frame_id, row.sequence);
            if (frame == null) continue;
            frame.gpu_ns = row.gpu_time_ns;
            frame.revision = row.engine_revision;
            CheckSources(frame);
        }
        _require("sa2_presented", _api.sa2_presented(_ctx, shown, capacity, &n));
        for (int i = 0; i < n; ++i)
        {
            var frame = Find(shown[i].frame_id, shown[i].sequence);
            if (frame != null) frame.display_qpc = shown[i].display_qpc;
        }
        if (_ticket == 0) return;
        fixed (byte* rgba = _capture)
        {
            int status = _api.sa2_reference_read(_ctx, _ticket, rgba, (uint)_capture.Length);
            if (status == Native.SA2_E_UNAVAILABLE) return;
            _require("sa2_reference_read", status);
            _captureDigest = Convert.ToHexStringLower(SHA256.HashData(_capture));
            _ticket = 0;
        }
    }

    private void CheckSources(Frame frame)
    {
        Sa2PaneRow* rows = stackalloc Sa2PaneRow[4];
        for (int i = 0; i < 4; ++i) rows[i].struct_size = Native.PaneRowSize;
        uint count = 0;
        _require("sa2_frame_panes", _api.sa2_frame_panes(_ctx, frame.id, rows, 4, &count));
        if (count != _panes.Length) throw new InvalidDataException("pane count");
        for (uint i = 0; i < count; ++i)
        {
            Sa2ReferenceRow source = new() { struct_size = Native.ReferenceRowSize };
            _require("sa2_frame_reference", _api.sa2_frame_reference(_ctx, frame.id, i, &source));
            bool reference = frame.references && i != 0;
            var digest = new ReadOnlySpan<byte>(source.digest, 32);
            if (rows[i].pane != i || rows[i].view != _panes[i].view || rows[i].vertex_evals != 18288000
                || source.slot != (reference ? _slots[i] : 0) || source.revision != (reference ? i : frame.turn)
                || !digest.SequenceEqual(reference ? _source[i] : _hash[frame.turn % 2]))
                throw new InvalidDataException("pane source or vertex count");
            if (reference && i == 1) frame.selected_digest = Convert.ToHexStringLower(digest);
        }
    }

    // IDXGIAdapter3::QueryVideoMemoryInfo, node 0, local segment, as in Scene::sample_vram.
    private void SampleMemory()
    {
        Guid iid = new("645967A4-1392-4310-A798-8053CE3E93FD");
        Marshal.ThrowExceptionForHR(Marshal.QueryInterface(_adapter, in iid, out nint adapter3));
        try
        {
            var query = (delegate* unmanaged[Stdcall]<nint, uint, uint, ulong*, int>)(*(nint**)adapter3)[14];
            ulong* info = stackalloc ulong[4];
            Marshal.ThrowExceptionForHR(query(adapter3, 0, 0, info));
            _peakBytes = Math.Max(_peakBytes, info[1]);
        }
        finally { Marshal.Release(adapter3); }
    }

    public void Stop() => _stop = Level2Windows.Clock();

    public void Finish(object identity)
    {
        Collect(); // after the core's drain
        if (_ticket != 0 || _captureDigest == null || _frames.Any(f => !f.gpu_ns.HasValue))
            throw new InvalidDataException("incomplete reference trace");
        string[] names = { "Live", "Half turn", "Solved", "Turned" };
        var panes = _panes.Select((p, i) => new {
            name = names[i], p.x, p.y, p.width, p.height, slot = _slots[i],
            digest = i == 0 ? null : Convert.ToHexStringLower(_source[i])
        }).ToArray();
        for (int i = 1; i < _slots.Length; ++i)
            _require("sa2_reference_retire", _api.sa2_reference_retire(_ctx, _slots[i]));
        using var file = new FileStream(Path.Combine(_args.out_path, "reference-trace.json"), FileMode.CreateNew);
        JsonSerializer.Serialize(file, new {
            format = "magic600-reference-trace-v1", identity, panes, qpc_frequency = _frequency,
            markers = new { trace_start_qpc = _start, trace_stop_qpc = _stop }, choice_qpc = _choice,
            capture_qpc = _captureStart, capture_sha256 = _captureDigest, capture_rgba_bytes = _capture.Length,
            target = new { width = _width, height = _height },
            viewport = new { width = _width, height = _height }, turn_ms = _args.turn_ms,
            vram_peak_mb = _peakBytes / 1048576.0, frames = _frames
        });
    }
}
