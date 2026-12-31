"""Headless checks of the renderer core's product copy (renderer/core/, S-A2 with ABI 12).

The core builds only on Windows with MSVC (renderer/core/check_core.py). These checks need only the
Python standard library and run anywhere. They check that:
- every source digest in renderer/core/PROVENANCE.md still matches the selection evidence under
  work/experiments/, and every "verbatim" product file equals its source;
- the provenance table lists exactly the files under renderer/core/;
- the CMake build names no source outside renderer/core/;
- the ABI header pins version 12, keeps every ABI 2 declaration, layout and constant and the ABI 3
  additions, pins the ABI 4 product declarations, struct sizes and constants, and pins ABI 5's
  route B declarations and constants (route B is accepted for now by the owner on 18 Nov 2026,
  pending three owner-machine checks), and pins C9 U5's user-stage declarations, constants and
  report layout, added to ABI 5 without changing it, and pins ABI 6's view shape (ADR-D02), whose
  defaults are the scene's ABI 5 constants, and ABI 7's piece style (ADR-D02 B14), whose styled pass
  is embedded in the DLL and leaves the identity's shader list unchanged, and ABI 8's composite frame
  (ADR-D02 B18a).
"""
from __future__ import annotations

import ast
import hashlib
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT / "renderer" / "core"
SOURCE_COMMIT = "0f067202ae16ee981db7eef2ece05b54fe226b98"
SA2_HEADER = ROOT / "work" / "experiments" / "renderer-sa2" / "native" / "include" / "sa2_interop.h"
# Files whose source has CRLF line endings that the product copy keeps.
CRLF_FILES = {"renderer/core/build.cmd", "renderer/core/code_layout.json"}
ROW = re.compile(r"^\| `(renderer/core/[^`]+)` \| (?:`(work/experiments/[^`]+)`|(new)) \| (?:`([0-9a-f]{64})`|-) \| (.+) \|$")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def provenance() -> list[dict]:
    rows = []
    for line in (CORE / "PROVENANCE.md").read_text(encoding="utf-8").splitlines():
        if not line.startswith("| `renderer/core/"):
            continue
        match = ROW.match(line)
        if not match:
            raise AssertionError(f"malformed provenance row: {line}")
        product, source, new, digest, change = match.groups()
        rows.append({"product": product, "source": source, "new": bool(new), "digest": digest, "change": change.strip()})
    return rows


def text(path: Path) -> str:
    return path.read_bytes().decode("utf-8").replace("\r\n", "\n")


def structs(header: str) -> dict[str, str]:
    return {m.group(1): m.group(0) for m in re.finditer(r"typedef struct (\w+) \{.*?\} \1;", header, re.S)}


def declarations(header: str) -> set[str]:
    return {" ".join(decl.split()) for decl in re.findall(r"^SA2_API [^;]+;", header, re.M)}


def defines(header: str) -> dict[str, str]:
    return dict(re.findall(r"^#define (SA2_\w+) (\S+)", header, re.M))


class ProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.rows = provenance()

    def test_names_the_source_commit(self):
        self.assertIn(SOURCE_COMMIT, (CORE / "PROVENANCE.md").read_text(encoding="utf-8"))

    def test_rows_are_consistent(self):
        self.assertTrue(self.rows)
        for row in self.rows:
            with self.subTest(product=row["product"], source=row["source"]):
                if row["new"]:
                    self.assertIsNone(row["digest"], "a new file has no source digest")
                    self.assertNotEqual(row["change"], "verbatim")
                else:
                    self.assertIsNotNone(row["digest"], "a copied file needs its source digest")
        pairs = [(row["product"], row["source"]) for row in self.rows]
        self.assertEqual(len(pairs), len(set(pairs)), "duplicate provenance row")

    def test_source_digests_match_the_evidence(self):
        for row in self.rows:
            if row["new"]:
                continue
            with self.subTest(source=row["source"]):
                source = ROOT / row["source"]
                self.assertTrue(source.is_file(), f"missing source {row['source']}")
                self.assertEqual(sha256(source), row["digest"], "the selection evidence changed")

    def test_verbatim_files_equal_their_source(self):
        verbatim = [row for row in self.rows if row["change"].split(" (")[0] == "verbatim"]
        self.assertTrue(verbatim)
        for row in verbatim:
            with self.subTest(product=row["product"]):
                self.assertEqual(sha256(ROOT / row["product"]), row["digest"])

    def test_changed_files_differ_from_their_source(self):
        for row in self.rows:
            if row["new"] or row["change"].startswith("verbatim"):
                continue
            with self.subTest(product=row["product"], source=row["source"]):
                self.assertNotEqual(sha256(ROOT / row["product"]), row["digest"], "an unchanged copy should say verbatim")

    def test_table_lists_exactly_the_product_files(self):
        listed = {row["product"] for row in self.rows}
        present = {path.relative_to(ROOT).as_posix() for path in CORE.rglob("*")
                   if path.is_file() and "__pycache__" not in path.parts}
        self.assertEqual(sorted(listed - present), [], "listed product files that do not exist")
        self.assertEqual(sorted(present - listed), [], "product files missing from PROVENANCE.md")

    def test_line_endings(self):
        for row in self.rows:
            data = (ROOT / row["product"]).read_bytes()
            with self.subTest(product=row["product"]):
                if row["product"] in CRLF_FILES:
                    self.assertNotIn(b"\n", data.replace(b"\r\n", b""), "mixed line endings")
                    self.assertNotIn(b"\r", data.replace(b"\r\n", b""), "mixed line endings")
                else:
                    self.assertNotIn(b"\r", data, "repository text files are LF")


class BuildTests(unittest.TestCase):
    def setUp(self):
        self.cmake = text(CORE / "CMakeLists.txt")

    def test_names_no_experiment_path(self):
        self.assertNotIn("work/experiments", self.cmake.replace("\\", "/").lower())

    def test_every_compiled_source_is_a_product_file(self):
        sources = []
        for match in re.finditer(r"add_(?:library|executable)\((\w+)([^)]*)\)", self.cmake):
            sources += [token for token in match.group(2).split() if token not in ("STATIC", "SHARED")]
        self.assertIn("src/scene.cpp", sources)
        for match in re.finditer(r"^compile_shader\(\S+ (\S+) ", self.cmake, re.M):
            sources.append("shaders/" + match.group(1))
        self.assertIn("shaders/lattice.hlsl", sources)
        self.assertIn("shaders/product.hlsl", sources)
        self.assertIn("src/product.cpp", sources)
        for source in sources:
            with self.subTest(source=source):
                self.assertNotIn("..", source)
                self.assertTrue((CORE / source).is_file(), f"{source} is not under renderer/core")
        self.assertIn('set(CORE_SHADERS "${CMAKE_CURRENT_SOURCE_DIR}/shaders")', self.cmake)

    def test_check_core_expects_every_built_shader(self):
        built = sorted(re.findall(r"^compile_shader\((\S+\.dxil) ", self.cmake, re.M))
        tree = ast.parse((CORE / "check_core.py").read_text(encoding="utf-8"))
        values = {node.targets[0].id: ast.literal_eval(node.value) for node in tree.body
                  if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name)
                  and node.targets[0].id in ("SHADERS", "CPU_CHECKS")}
        self.assertEqual(values["SHADERS"], built)
        self.assertEqual(len(built), 8)
        self.assertTrue({"id_ps.dxil", "lattice_cs.dxil", "product_ps.dxil", "product_vs.dxil"} <= set(built))
        self.assertEqual(len(values["CPU_CHECKS"]), 44)
        self.assertIn("reference reservation and fences", values["CPU_CHECKS"])
        # The self-test's own check names, so a check added to selftest.cpp without its name here fails on Linux too.
        selftest = (CORE / "src" / "selftest.cpp").read_text(encoding="utf-8")
        self.assertEqual(set(re.findall(r'suite\.check\("([^"]+)"', selftest)), values["CPU_CHECKS"])
        self.assertIn("view pan", values["CPU_CHECKS"])  # the owner's pan of 1 December 2026, ABI 11
        self.assertIn("preview poses and panes", values["CPU_CHECKS"])
        self.assertIn("raw view", values["CPU_CHECKS"])  # ADR-D02 B21, the stereographic projection and the antipode pane
        self.assertIn("pane arguments", values["CPU_CHECKS"])  # ADR-D02 B18a, ABI 8
        self.assertIn("piece style", values["CPU_CHECKS"])  # ADR-D02 B14, ABI 7
        self.assertIn("view shape", values["CPU_CHECKS"])  # ADR-D02, ABI 6
        self.assertIn("preparation reuse", values["CPU_CHECKS"])  # C9, 26 Nov 2026
        self.assertTrue({"wj arguments", "wj scene state", "wj reader refusals", "wj protocol controls",
                         "wj native writer"} <= values["CPU_CHECKS"])
        self.assertTrue({"product arguments", "product adopt", "product tickets", "product frames", "product reports",
                         "product picks", "product device lost", "product describe"} <= values["CPU_CHECKS"])
        self.assertTrue({"route b arguments", "present matching", "recovery bookkeeping"} <= values["CPU_CHECKS"])
        self.assertTrue({"stage arguments", "raster bound"} <= values["CPU_CHECKS"])
        # C9 (26 Nov 2026): the in-wait statistics sample of a product frame on the surface.
        self.assertIn("latency wait", values["CPU_CHECKS"])

    def test_stage_sources_are_embedded_from_the_core(self):
        # C9 U5: the core's own HLSL is embedded at build time from renderer/core/shaders.
        self.assertIn('"${CORE_SHADERS}/stages.hlsl"', self.cmake)
        self.assertIn('-P "${CMAKE_CURRENT_SOURCE_DIR}/embed.cmake"', self.cmake)
        self.assertTrue((CORE / "shaders" / "stages.hlsl").is_file())

    def test_default_build_directory_is_ignored_work(self):
        batch = (CORE / "build.cmd").read_bytes().decode("ascii")
        self.assertIn(r'set "BUILD=%HERE%..\..\work\build\renderer-core"', batch)


ABI3 = {
    "SA2_API int32_t sa2_scene_load_wj(sa2_context* ctx, const sa2_wj_config* config);",
    "SA2_API int32_t sa2_scene_lattice_check(sa2_context* ctx, const char* directory_utf8);",
}
ABI4 = {
    "SA2_API int32_t sa2_describe(sa2_context* ctx, char* buffer, uint32_t buffer_size, uint32_t* out_size);",
    "SA2_API int32_t sa2_engine_adopt(sa2_context* ctx, const sa2_engine_image* image, uint64_t* out_revision);",
    "SA2_API int32_t sa2_prepare(sa2_context* ctx, const sa2_preparation* preparation, uint64_t* out_ticket);",
    "SA2_API int32_t sa2_poll(sa2_context* ctx, uint64_t ticket, sa2_poll_row* out);",
    "SA2_API int32_t sa2_activate(sa2_context* ctx, uint64_t resource_set, const uint8_t stamp_digest[32]);",
    "SA2_API int32_t sa2_cancel(sa2_context* ctx, uint64_t ticket, int32_t reason, uint64_t superseded_by);",
    "SA2_API int32_t sa2_retire(sa2_context* ctx, uint64_t resource_set);",
    "SA2_API int32_t sa2_frame_submit(sa2_context* ctx, const sa2_frame_input* input, uint64_t* out_frame_id);",
    "SA2_API int32_t sa2_frame_reports(sa2_context* ctx, sa2_frame_report* rows, uint32_t capacity, uint32_t* out_count);",
    "SA2_API int32_t sa2_presented(sa2_context* ctx, sa2_presented_row* rows, uint32_t capacity, uint32_t* out_count);",
    "SA2_API int32_t sa2_pick_request(sa2_context* ctx, uint64_t frame_id, uint32_t x, uint32_t y, uint64_t* out_ticket);",
    "SA2_API int32_t sa2_pick_poll(sa2_context* ctx, uint64_t ticket, sa2_pick_row* out);",
    "SA2_API int32_t sa2_recover(sa2_context* ctx, char* buffer, uint32_t buffer_size, uint32_t* out_size);",
    "SA2_API int32_t sa2_resize(sa2_context* ctx, uint32_t width, uint32_t height);",
    "SA2_API int32_t sa2_counters(sa2_context* ctx, sa2_counter_values* out);",
    "SA2_API int32_t sa2_device_status(sa2_context* ctx, int32_t* out_removed_reason);",
}
# sa2_presented_row was 48 bytes in ABI 4, which never wrote one; ABI 5 extends it with display_qpc.
ABI4_STRUCTS = {
    "sa2_engine_image": 80, "sa2_preparation": 112, "sa2_poll_row": 32, "sa2_frame_input": 264,
    "sa2_frame_report": 104, "sa2_presented_row": 56, "sa2_pick_row": 112, "sa2_counter_values": 64,
}
ABI4_DEFINES = {
    "SA2_E_UNAVAILABLE": "10", "SA2_SLOTS": "259800u", "SA2_PIECES": "177120u", "SA2_MAX_POSES": "177120u",
    "SA2_POSE_GROUP_ORDER": "7200", "SA2_TICKET_PENDING": "0", "SA2_TICKET_READY": "1", "SA2_TICKET_CANCELLED": "2",
    "SA2_TICKET_FAILED": "3", "SA2_CANCEL_BY_USER": "0", "SA2_CANCEL_SUPERSEDED": "1", "SA2_CANCEL_REPLACED_REVISION": "2",
    "SA2_CANCEL_BUDGET": "3", "SA2_PICK_PENDING": "0", "SA2_PICK_READY": "1", "SA2_PICK_STALE": "2",
    "SA2_PICK_STALE_SURFACE": "1", "SA2_PICK_STALE_VIEW": "2", "SA2_PICK_STALE_TARGET": "3", "SA2_PICK_STALE_ENGINE": "4",
    "SA2_PICK_STALE_PUBLICATION": "5", "SA2_FRAME_PREVIEW": "1u",
}
# ABI 5: route B (accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks).
ABI5 = {
    "SA2_API int32_t sa2_create(uint64_t adapter_luid, const sa2_config* config, sa2_context** out);",
    "SA2_API int32_t sa2_surface_attach(sa2_context* ctx, uint64_t hwnd, int32_t x, int32_t y, uint32_t width, uint32_t height);",
    "SA2_API int32_t sa2_surface_move(sa2_context* ctx, int32_t x, int32_t y);",
    "SA2_API int32_t sa2_surface_detach(sa2_context* ctx);",
    "SA2_API int32_t sa2_surface_swap_chain(sa2_context* ctx, uint64_t* out);",
}
ABI5_DEFINES = {
    "SA2_TARGET_SURFACE": "0xFFFFFFFFu", "SA2_SURFACE_SYNC_INTERVAL": "1u", "SA2_SURFACE_BUFFERS": "3u",
    "SA2_SURFACE_MAX_PX": "16384u",
}
# C9 U5: user shader stages, additive in ABI 5 (the U5 design names ABI 6; the version stays 5).
ABI5_U5 = {
    "SA2_API int32_t sa2_stage_compile(sa2_context* ctx, uint32_t kind, const char* hlsl_utf8, uint32_t hlsl_size, uint64_t* out_handle, char* record, uint32_t record_size, uint32_t* out_record_size);",
    "SA2_API int32_t sa2_scene_stages(sa2_context* ctx, uint64_t vertex_stage, uint64_t fragment_stage, uint32_t overdraw, const uint32_t* vertex_arrays, uint32_t vertex_count, const uint32_t* fragment_arrays, uint32_t fragment_count);",
    "SA2_API int32_t sa2_stage_report(sa2_context* ctx, sa2_stage_frame* out);",
    "SA2_API int32_t sa2_stage_release(sa2_context* ctx, uint64_t handle);",
}
ABI5_U5_DEFINES = {
    "SA2_STAGE_VERTEX": "1u", "SA2_STAGE_FRAGMENT": "2u", "SA2_STAGE_RECORD_BYTES": "65536u",
    "SA2_STAGE_HLSL_MAX_BYTES": "1048576u", "SA2_STAGE_ARRAY_MAX": "1048576u",
}
# ABI 6: a view's shape (ADR-D02's build, a candidate behind --d02). Its defaults are ABI 5's scene constants.
ABI6 = {
    "SA2_API int32_t sa2_view_shape_set(sa2_context* ctx, uint64_t view, const sa2_view_shape* shape);",
}
ABI6_DEFINES = {
    "SA2_SHAPE_DEFAULT_CELL_SHRINK": "0.76f", "SA2_SHAPE_DEFAULT_STICKER_SHRINK": "0.82f",
    "SA2_SHAPE_DEFAULT_D4": "1.18f", "SA2_SHAPE_DEFAULT_ZOOM": "1.15f", "SA2_SHAPE_D4_MAX": "64.0f",
    "SA2_SHAPE_ZOOM_MAX": "64.0f",
}
# ABI 7: per-piece style (ADR-D02 B14, a candidate behind --d02).
ABI7 = {
    "SA2_API int32_t sa2_style_set(sa2_context* ctx, uint64_t revision, const uint8_t* piece_style, uint32_t channel);",
    "SA2_API int32_t sa2_view_style_set(sa2_context* ctx, uint32_t slot, const sa2_view_style* style);",
}
ABI7_DEFINES = {
    "SA2_STYLE_CHANNEL_FILL": "0u", "SA2_STYLE_CHANNEL_OUTLINE": "1u", "SA2_STYLE_INDEX": "0x0Fu", "SA2_STYLE_DIM": "0x80u",
    "SA2_STYLE_SLOTS": "4u", "SA2_STYLE_PALETTE": "16u", "SA2_STYLE_TINT_FILL": "1u", "SA2_STYLE_TINT_OUTLINE": "2u",
    "SA2_STYLE_DIM_NONE": "0u", "SA2_STYLE_DIM_MARKED": "1u", "SA2_STYLE_DIM_UNMARKED": "2u",
    "SA2_STYLE_OUTLINE_MAX": "0.5f", "SA2_STYLE_MATRIX_MAX": "8.0f",
}
# ABI 8: the composite frame (ADR-D02 B18a, a candidate behind --d02).
ABI8 = {
    "SA2_API int32_t sa2_frame_submit_panes(sa2_context* ctx, const sa2_frame_input* frame, const sa2_pane* panes, uint32_t count, uint64_t* out_frame_id);",
    "SA2_API int32_t sa2_frame_panes(sa2_context* ctx, uint64_t frame_id, sa2_pane_row* rows, uint32_t capacity, uint32_t* out_count);",
}
# ABI 9: a view's focus (ADR-D02 B18c, Local's own shape, a candidate behind --d02).
ABI9 = {
    "SA2_API int32_t sa2_view_focus_set(sa2_context* ctx, uint64_t view, const sa2_view_focus* focus);",
}
ABI9_DEFINES = {"SA2_PROJECTION_PERSPECTIVE": "0u", "SA2_PROJECTION_ORTHOGRAPHIC": "1u", "SA2_FOCUS_NONE": "0xFFFFFFFFu"}
# ABI 10: a view's layout, the Hopf-ring opening (ADR-D02 B23, bare; a candidate behind --d02).
ABI10 = {
    "SA2_API int32_t sa2_view_layout_set(sa2_context* ctx, uint64_t view, const sa2_view_layout* layout);",
    # ADR-D02 B18 (added to ABI 10 before any release): a twist's transform, for its sweep and a turn preview.
    "SA2_API int32_t sa2_transform_set(sa2_context* ctx, uint64_t revision, const float plane_u[4], const float plane_v[4], float angle, const uint8_t* moving_mask, float phase);",
    "SA2_API int32_t sa2_sticker_colours_set(sa2_context* ctx, const float* rgb, uint32_t count);",
    "SA2_API int32_t sa2_scene_look_set(sa2_context* ctx, const sa2_scene_look* look);",
    # ADR-D02 B22 item 1: the per-revision chart channel, appended inside ABI 10.
    "SA2_API int32_t sa2_charts_set(sa2_context* ctx, uint64_t revision, const uint32_t* charts, uint32_t count);",
    "SA2_API int32_t sa2_preview_poses_set(sa2_context* ctx, uint64_t revision, const int32_t* pose_index, uint32_t piece_count, const float* poses, const int32_t* pose_lattice, uint32_t pose_count, const uint8_t* outlined);",
    "SA2_API int32_t sa2_preview_transform_set(sa2_context* ctx, uint64_t revision, const float plane_u[4], const float plane_v[4], float angle, const uint8_t* moving_mask, uint32_t moving_count, float phase);",
    "SA2_API int32_t sa2_status_style_set(sa2_context* ctx, const sa2_status_style* style);",
    "SA2_API int32_t sa2_status_drawn(sa2_context* ctx, uint32_t pane, uint32_t* words, uint32_t count);",
    # 1 December 2026, appended inside ABI 10: a host adapter's LUID for the shell's adapter check.
    "SA2_API int32_t sa2_adapter_luid(uint64_t adapter, uint64_t* out_luid);",
}
# ABI 11: a view's pan (the owner's item of 1 December 2026; a candidate behind --d02).
ABI11 = {
    "SA2_API int32_t sa2_view_pan_set(sa2_context* ctx, uint64_t view, int32_t dx, int32_t dy);",
}
ABI12 = {
    "SA2_API int32_t sa2_stage_compile_begin(sa2_context* ctx, uint32_t kind, const char* hlsl_utf8, uint32_t hlsl_size);",
    "SA2_API int32_t sa2_stage_compile_poll(sa2_context* ctx, uint64_t* out_handle, char* record, uint32_t record_size, uint32_t* out_record_size);",
    "SA2_API int32_t sa2_view_stages_set(sa2_context* ctx, uint64_t view, uint64_t vertex_stage, uint64_t fragment_stage, uint32_t overdraw, const uint32_t* vertex_arrays, uint32_t vertex_count, const uint32_t* fragment_arrays, uint32_t fragment_count);",
    "SA2_API int32_t sa2_view_stage_report(sa2_context* ctx, uint64_t frame_id, sa2_view_stage_frame* out);",
    "SA2_API int32_t sa2_reference_create(sa2_context* ctx, uint32_t pose_count, uint64_t* out_slot);",
    "SA2_API int32_t sa2_reference_prepare(sa2_context* ctx, uint64_t slot, const sa2_engine_image* image);",
    "SA2_API int32_t sa2_reference_retire(sa2_context* ctx, uint64_t slot);",
    "SA2_API int32_t sa2_frame_submit_references(sa2_context* ctx, const sa2_frame_input* input, const sa2_pane* panes, const uint64_t* slots, uint32_t count, uint64_t* out_frame_id);",
    "SA2_API int32_t sa2_frame_reference(sa2_context* ctx, uint64_t frame_id, uint32_t pane, sa2_reference_row* out);",
    "SA2_API int32_t sa2_pick_poll_reference(sa2_context* ctx, uint64_t ticket, sa2_pick_row* out, sa2_reference_row* source);",
    "SA2_API int32_t sa2_reference_render(sa2_context* ctx, uint64_t slot, const float* camera, uint32_t width, uint32_t height, uint64_t* out_ticket);",
    "SA2_API int32_t sa2_reference_read(sa2_context* ctx, uint64_t ticket, uint8_t* rgba, uint32_t bytes);",
    "SA2_API int32_t sa2_reference_stop(sa2_context* ctx, uint64_t ticket);",
    "SA2_API int32_t sa2_role_style_set(sa2_context* ctx, const sa2_role_style* style);",
}
ABI11_DEFINES = {"SA2_VIEW_PAN_MAX": "8191"}
ABI10_DEFINES = {"SA2_LAYOUT_CHAIN": "0u", "SA2_LAYOUT_HOPF_RINGS": "1u", "SA2_LAYOUT_RING_SHEET": "2u", "SA2_HOPF_RINGS": "20u",
                 "SA2_STYLE_HIDE_MARKED": "3u", "SA2_STYLE_HIDE_UNMARKED": "4u", "SA2_STYLE_ERROR": "0x10u",
                 "SA2_STICKER_CLASSES": "600u", "SA2_PANE_PREVIEW": "2u", "SA2_PANE_PREVIEW_BEFORE": "4u",
                 "SA2_STYLE_CHANNEL_STATUS": "3u"}


class AbiTests(unittest.TestCase):
    def setUp(self):
        self.header = text(CORE / "include" / "sa2_interop.h")
        self.abi2 = text(SA2_HEADER)

    def test_version_is_12(self):
        self.assertEqual(re.findall(r"^#define SA2_ABI_VERSION (\S+)$", self.header, re.M), ["12u"])
        self.assertEqual(re.findall(r"^#define SA2_ABI_VERSION (\S+)$", self.abi2, re.M), ["2u"])

    def test_abi2_scene_config_layout_is_pinned(self):
        self.assertIn('static_assert(sizeof(sa2_scene_config) == 32, "sa2_scene_config requires the x64 ABI");', self.header)
        self.assertIn("static_assert(sizeof(sa2_scene_config) == 32);", text(CORE / "src" / "scene_record.h"))

    def test_abi2_declarations_layouts_and_constants_are_kept(self):
        self.assertEqual(sorted(declarations(self.abi2) - declarations(self.header)), [])
        old, new = structs(self.abi2), structs(self.header)
        self.assertTrue(old)
        for name, body in old.items():
            with self.subTest(struct=name):
                self.assertEqual(new.get(name), body)
        old_defines, new_defines = defines(self.abi2), defines(self.header)
        for name, value in old_defines.items():
            if name != "SA2_ABI_VERSION":
                with self.subTest(define=name):
                    self.assertEqual(new_defines.get(name), value)

    def test_abi3_additions_are_kept(self):
        self.assertTrue(ABI3 <= declarations(self.header))
        self.assertIn("sa2_wj_config", structs(self.header))
        self.assertIn('static_assert(sizeof(sa2_wj_config) == 48, "sa2_wj_config requires the x64 ABI");', self.header)

    def test_abi4_and_abi5_additions(self):
        added = declarations(self.header) - declarations(self.abi2)
        self.assertEqual(added, ABI3 | ABI4 | ABI5 | ABI5_U5 | ABI6 | ABI7 | ABI8 | ABI9 | ABI10 | ABI11 | ABI12)

    def test_abi12_reference_limits_and_source_are_pinned(self):
        constants = defines(self.header)
        for name, value in {"SA2_REFERENCE_BYTES": "12800000u", "SA2_REFERENCE_MAX_PX": "4096u",
                            "SA2_E_REFERENCE_BUDGET": "11", "SA2_E_REFERENCE_LOST": "12"}.items():
            self.assertEqual(constants[name], value)
        self.assertIn("static_assert(sizeof(sa2_reference_row) == 56,", self.header)

    def test_abi11_view_pan_is_pinned(self):
        values = defines(self.header)
        for name, value in ABI11_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        # No shader changes: the pan moves the viewport (the scissor stays at the pane) and scales the zoom.
        product = text(CORE / "src" / "product.cpp")
        self.assertIn("out.zoom = grow_y == 0 ? shape.zoom : float(double(shape.zoom) * double(height) / double(out.height));",
                      product)
        scene = text(CORE / "src" / "scene.cpp")
        self.assertEqual(scene.count("const auto placed = placement("), 2)
        self.assertEqual(scene.count("drawn.zoom = placed.zoom;"), 3)

    def test_abi10_view_layout_is_pinned(self):
        values = defines(self.header)
        for name, value in ABI10_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        self.assertTrue(structs(self.header).get("sa2_view_layout", "").startswith(
            "typedef struct sa2_view_layout {\n    uint32_t struct_size;"))
        self.assertIn('static_assert(sizeof(sa2_view_layout) == 1560, "sa2_view_layout requires the x64 ABI");', self.header)
        # The Hopf table is read only by the product passes, at t18 of both product root signatures.
        self.assertIn("#define SA2_LAYOUT 1", text(CORE / "shaders" / "product.hlsl"))
        self.assertIn("StructuredBuffer<float4> hopfRows : register(t18);", text(CORE / "shaders" / "geometry.hlsl"))

    def test_abi9_view_focus_is_pinned(self):
        values = defines(self.header)
        for name, value in ABI9_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        self.assertTrue(structs(self.header).get("sa2_view_focus", "").startswith(
            "typedef struct sa2_view_focus {\n    uint32_t struct_size;"))
        self.assertIn('static_assert(sizeof(sa2_view_focus) == 24, "sa2_view_focus requires the x64 ABI");', self.header)
        self.assertIn("static_assert(sizeof(sa2_view_focus) == 24);", text(CORE / "src" / "product.h"))

    def test_abi4_struct_sizes_are_pinned(self):
        layouts = structs(self.header)
        product = text(CORE / "src" / "product.h")
        for name, size in ABI4_STRUCTS.items():
            with self.subTest(struct=name):
                self.assertIn(name, layouts)
                self.assertTrue(layouts[name].startswith(f"typedef struct {name} {{\n    uint32_t struct_size;"),
                                "every ABI 4 struct starts with struct_size")
                self.assertIn(f'static_assert(sizeof({name}) == {size}, "{name} requires the x64 ABI");', self.header)
                self.assertIn(f"static_assert(sizeof({name}) == {size});", product)

    def test_abi4_constants_are_pinned(self):
        values = defines(self.header)
        for name, value in ABI4_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)

    def test_abi5_constants_are_pinned(self):
        values = defines(self.header)
        for name, value in ABI5_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        self.assertIn("static_assert(SA2_SURFACE_BUFFERS == SA2_RING_SLOTS", text(CORE / "src" / "interop.cpp"))

    def test_u5_stage_additions_are_pinned(self):
        values = defines(self.header)
        for name, value in ABI5_U5_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        layout = structs(self.header).get("sa2_stage_frame", "")
        self.assertTrue(layout.startswith("typedef struct sa2_stage_frame {\n    uint32_t struct_size;"))
        self.assertIn('static_assert(sizeof(sa2_stage_frame) == 64, "sa2_stage_frame requires the x64 ABI");', self.header)

    def test_abi6_view_shape_is_pinned_to_the_abi5_constants(self):
        values = defines(self.header)
        for name, value in ABI6_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        layout = structs(self.header).get("sa2_view_shape", "")
        self.assertTrue(layout.startswith("typedef struct sa2_view_shape {\n    uint32_t struct_size;"))
        self.assertIn('static_assert(sizeof(sa2_view_shape) == 24, "sa2_view_shape requires the x64 ABI");', self.header)
        self.assertIn("static_assert(sizeof(sa2_view_shape) == 24);", text(CORE / "src" / "product.h"))
        # A view without a shape draws with exactly the constants ABI 5 hard-coded in the scene's constants().
        scene = text(CORE / "src" / "scene.cpp")
        self.assertIn("s.radius, 0.76f, 0.82f, 1.18f, 1.15f, aspect", scene)
        self.assertIn("c.cs = view.cell_shrink; c.ss = view.sticker_shrink; c.d4 = view.d4; c.zoom = view.zoom;", scene)

    def test_abi7_style_is_pinned_and_its_pass_is_embedded(self):
        values = defines(self.header)
        for name, value in ABI7_DEFINES.items():
            with self.subTest(define=name):
                self.assertEqual(values.get(name), value)
        layout = structs(self.header).get("sa2_view_style", "")
        self.assertTrue(layout.startswith("typedef struct sa2_view_style {\n    uint32_t struct_size;"))
        self.assertIn('static_assert(sizeof(sa2_view_style) == 348, "sa2_view_style requires the x64 ABI");', self.header)
        self.assertIn("static_assert(sizeof(sa2_view_style) == 348);", text(CORE / "src" / "product.h"))
        # The styled pass is compiled and embedded in the DLL, never shipped beside it: the identity's eight shader
        # files and the acceptance harness's copied set stay as they are, and the product pipelines are untouched.
        cmake = text(CORE / "CMakeLists.txt")
        self.assertIn("compile_embedded_shader(styled_vs.dxil styled.hlsl styledVs vs_6_0)", cmake)
        self.assertIn("compile_embedded_shader(styled_ps.dxil styled.hlsl styledPs ps_6_0)", cmake)
        self.assertNotRegex(cmake, r"(?m)^compile_shader\(styled")
        self.assertNotIn("styled", text(CORE / "src" / "scene_record.cpp"))
        self.assertIn('#include "product.hlsl"', text(CORE / "shaders" / "styled.hlsl"))
        self.assertNotIn("pieceStyle", text(CORE / "shaders" / "product.hlsl"))

    def test_abi8_panes_are_pinned(self):
        self.assertEqual(defines(self.header).get("SA2_PANES_MAX"), "4u")
        layouts = structs(self.header)
        self.assertTrue(layouts.get("sa2_pane", "").startswith("typedef struct sa2_pane {\n    uint64_t view;"))
        self.assertTrue(layouts.get("sa2_pane_row", "").startswith("typedef struct sa2_pane_row {\n    uint32_t struct_size;"))
        for name, size in (("sa2_pane", 112), ("sa2_pane_row", 32)):
            with self.subTest(struct=name):
                self.assertIn(f'static_assert(sizeof({name}) == {size}, "{name} requires the x64 ABI");', self.header)
                self.assertIn(f"static_assert(sizeof({name}) == {size});", text(CORE / "src" / "product.h"))


class CoreStatesNeverTests(unittest.TestCase):
    def setUp(self):
        self.header = text(CORE / "include" / "sa2_interop.h")

    def test_never1_conflict_and_protection_not_replaced_by_new_states(self):
        hlsl = text(CORE / "shaders" / "styled.hlsl")
        self.assertIn("bool statusConflict(uint style) {\n    return statusOn != 0 && ((style >> 24) & 7u) == 2u;\n}", hlsl)
        ps = hlsl[hlsl.index("float4 styledPs("):hlsl.index("uint styledIdPs(")]
        self.assertIn("rolesOn != 0", ps)
        self.assertLess(ps.index("if (roled) colour.rgb = "), ps.index("if (status != 0)"),
                        "roles must draw before status patterns and marks so conflict/protection are never replaced")
        patterns = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "StatusPatterns.cs")
        self.assertIn("JustMoved = 6", patterns)

    def test_never2_reference_pane_carries_no_role_or_just_moved(self):
        scene = text(CORE / "src" / "scene.cpp")
        self.assertIn("pane.source.slot ? nullptr : plan.roles", scene)
        self.assertIn("pane.source.slot ? nullptr : plan.status", scene)
        product = text(CORE / "src" / "product.cpp")
        self.assertIn("style_.reset();", product)

    def test_never3_hidden_piece_never_visible_or_pickable_through_role(self):
        hlsl = text(CORE / "shaders" / "styled.hlsl")
        hides = hlsl[hlsl.index("bool hides("):hlsl.index("bool jumbleOptions(")]
        self.assertNotIn("rolesOn", hides)
        self.assertNotIn(">> 30", hides)
        ps = hlsl[hlsl.index("float4 styledPs("):hlsl.index("uint styledIdPs(")]
        self.assertIn("role = referenceOnly ? 0 : input.style >> 30;", ps)
        id_ps = hlsl[hlsl.index("uint styledIdPs("):]
        self.assertNotIn("rolesOn", id_ps)
        self.assertNotIn(">> 30", id_ps)

    def test_never5_role_table_and_reserved_byte_validation(self):
        self.assertIn("typedef struct sa2_role_style {", self.header)
        self.assertIn("static_assert(sizeof(sa2_status_style) == 520,", self.header)
        self.assertIn("static_assert(sizeof(sa2_role_style) == 136,", self.header)
        self.assertIn("sa2_role_style_set(sa2_context* ctx, const sa2_role_style* style);", self.header)
        product = text(CORE / "src" / "product.cpp")
        self.assertIn("void Product::set_role_style(const sa2_role_style* style)", product)
        self.assertIn("(b & 7u) <= 6", product)
        self.assertIn("((b >> 3) & 7u) <= 4", product)

    def test_never6_no_pixel_branch_without_roles_and_cbuffer_layout_fixed(self):
        hlsl = text(CORE / "shaders" / "styled.hlsl")
        cb = hlsl[hlsl.index("cbuffer ViewStyle : register(b1) {"):hlsl.index("};", hlsl.index("cbuffer ViewStyle : register(b1) {"))]
        expected_fields = [
            "float4 palette[16];",
            "float4 matrixRows[3];",
            "uint tintMode, dimMode;",
            "float dimAmount, outlineWidth;",
            "uint matrixOn, sliceMode;",
            "float sliceShrink, shellMinCos;",
            "float shellMaxCos;",
            "uint statusOn, rolesOn, slicePad2;",
            "float4 ghost;",
            "StatusPattern patterns[8];",
            "StatusPattern marks[8];",
            "RoleEntry roles[4];",
        ]
        pos = -1
        for field in expected_fields:
            nxt = cb.find(field)
            self.assertGreater(nxt, pos, f"cbuffer field missing or moved: {field}")
            pos = nxt
        ps = hlsl[hlsl.index("float4 styledPs("):hlsl.index("uint styledIdPs(")]
        before_roles, after_roles = ps.split("if (rolesOn != 0)", 1)
        self.assertNotIn("roleInk", before_roles)
        self.assertNotIn(">> 30", before_roles)
        self.assertNotIn("roles[", before_roles)
        self.assertIn("roles_on", text(CORE / "src" / "product.h"))
        self.assertIn("static_assert(sizeof(ViewStyle) == 368);", text(CORE / "src" / "product.h"))
        self.assertNotIn("rolesOn", text(CORE / "shaders" / "product.hlsl"))


class CoreStatesRepairTests(unittest.TestCase):
    """Failing-first regression checks for K2 core-state repair items 1, 3, 5, 6, 7, 9."""

    def test_repair1_shell_status_is_hook_only(self):
        cs = text(ROOT / "renderer" / "shell" / "project" / "D02" / "ShellStatus.cs")
        for forbidden in ("TakeReceipt", "justMoved", "lastMoment", "rolesRead", "SetRoles", "SolveStripRequests.Roles"):
            self.assertNotIn(forbidden, cs)
        state = text(ROOT / "renderer" / "shell" / "solve-state.json")
        for forbidden in ("justMoved", "lastMoment", "rolesRead"):
            self.assertNotIn(forbidden, state)

    def test_repair3_role_table_bounds_guard(self):
        host_cs = text(ROOT / "renderer" / "shell" / "project" / "HostLibrary.cs")
        self.assertIn("e.Code is < 1 or > 3", host_cs)
        patterns_cs = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "StatusPatterns.cs")
        self.assertIn("private RoleTable(", patterns_cs)

    def test_repair4_six_patterns_supported(self):
        patterns_cs = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "StatusPatterns.cs")
        self.assertIn('"just_moved"', patterns_cs)
        host_cs = text(ROOT / "renderer" / "shell" / "project" / "HostLibrary.cs")
        self.assertIn("entry.Code is < 1 or > 6", host_cs)

    def test_repair5_only_the_ink_of_a_role_stays_in_a_slices_opening(self):
        hlsl = text(CORE / "shaders" / "styled.hlsl")
        ps = hlsl[hlsl.index("float4 styledPs("):hlsl.index("uint styledIdPs(")]
        self.assertIn("roled = role != 0 && roles[role].colour.a > 0 && roleInk(roles[role], input.corner, edge - base);", ps)
        self.assertIn("if (sliceHole(input.style, input.corner) && !marked && !roled) discard;", ps)
        self.assertEqual(ps.count("roleInk("), 1)  # what stays in the opening and what is inked are one question

    def test_repair6_every_style_has_one_version(self):
        # A second version for the role bits let a pick key move on without a new copy, so the newest frame answered no pick.
        self.assertNotIn("role_version", text(CORE / "src" / "product.h") + text(CORE / "src" / "product.cpp"))
        self.assertIn("a new pick key went without a new copy", text(CORE / "src" / "selftest.cpp"))

    def test_repair7_capture_reaches_plan_for_role_only(self):
        prod = text(CORE / "src" / "product.cpp")
        self.assertIn("style_->any[SA2_STYLE_CHANNEL_STATUS] || has_roles", prod)
        self.assertIn("role-only bytes with capture did not carry status table", text(CORE / "src" / "selftest.cpp"))

    def test_repair9_pick_and_reference_tests_use_real_targets(self):
        bridge = text(ROOT / "rust" / "c600-render" / "tests" / "bridge.rs")
        never4 = bridge[bridge.index("fn never4_"):bridge.index("fn never5_")]
        self.assertIn("set_role_style", never4)
        self.assertIn("slot_piece", never4)
        held = text(ROOT / "renderer" / "bridge" / "host" / "tests" / "style_held.rs")
        never2 = held[held.index("fn never2_"):]
        self.assertIn("references::install", never2)
        self.assertIn("pane_source(1)", never2)


if __name__ == "__main__":
    result = unittest.main(exit=False, verbosity=2).result
    sys.exit(0 if result.wasSuccessful() else 1)
