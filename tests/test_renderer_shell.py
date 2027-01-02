"""Static checks of C9's product shell project (renderer/shell); never builds, launches Godot or touches a GPU.

The shell builds with renderer/shell/build_shell.py on a machine with the pinned Godot 4.7.2 .NET install; this check
runs everywhere and keeps the project's fixed points: Godot.NET.Sdk 4.7.2 on net10.0 (ADR-R01.5), an offline
package source only, the route-B window settings, and the core's export list and ABI version equal to the bridge's.
A pass is source evidence only.
"""
from __future__ import annotations

import hashlib
import importlib
import importlib.util
import json
import math
import os
import re
import shutil
import subprocess
import sys
import unittest
import unittest.mock
import xml.etree.ElementTree as ET
from contextlib import contextmanager
from pathlib import Path
from uuid import uuid4

import solve_state
from test_d02_drawing import fixture_folder, workspace_fixture

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
PROJECT = SHELL / "project"
FRAME = ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui"


def text(path: Path) -> str:
    return path.read_bytes().decode("utf-8")


def fresh_test_folder(prefix: str) -> Path:
    # Inherit the sandbox's temp-directory ACL. Python's private mkdtemp ACL on Windows excludes the sandbox.
    path = Path(tempfile.gettempdir()).resolve() / (prefix + uuid4().hex)
    path.mkdir()
    return path


@contextmanager
def temporary_test_folder():
    path = fresh_test_folder("c9-test-")
    try:
        yield path
    finally:
        if path.resolve() == path:
            shutil.rmtree(path)


def godot_settings(source: str) -> dict[str, str]:
    """project.godot as section/key -> raw value."""
    settings, section = {}, ""
    for line in source.splitlines():
        line = line.strip()
        if not line or line.startswith(";"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1]
        elif "=" in line:
            key, value = line.split("=", 1)
            settings[f"{section}/{key}" if section else key] = value
    return settings


def rust_symbols(table: str = "SYMBOLS") -> list[str]:
    source = text(ROOT / "renderer" / "bridge" / "src" / "lib.rs")
    block = re.search(rf"pub const {table}: \[&str; (\d+)\] = \[(.*?)\];", source, re.S)
    assert block, f"{table} in renderer/bridge/src/lib.rs"
    names = re.findall(r'"(sa2_[a-z_]+)"', block.group(2))
    assert len(names) == int(block.group(1))
    return names


def csharp_list(name: str, file: str = "CoreLibrary.cs") -> list[str]:
    source = text(PROJECT / file)
    block = re.search(rf"\b{name} = new(?: string)?\[\]\s*\{{(.*?)\}};", source, re.S)
    assert block, f"{name} in {file}"
    return re.findall(r'"((?:sa2|m6h|m6e)_[a-z_0-9]+)"', block.group(1))


def csharp_symbols() -> list[str]:
    return csharp_list("Symbols")


def header_exports() -> set[str]:
    header = text(ROOT / "renderer" / "core" / "include" / "sa2_interop.h")
    return set(re.findall(r"^SA2_API [^(]*?\b(sa2_[a-z0-9_]+)\(", header, re.M))


class ShellProject(unittest.TestCase):
    def test_the_project_is_godot_472_on_net10(self):
        root = ET.fromstring(text(PROJECT / "Magic600Shell.csproj"))
        self.assertEqual(root.get("Sdk"), "Godot.NET.Sdk/4.7.2")
        frameworks = [e.text for e in root.iter("TargetFramework")]
        self.assertEqual(frameworks, ["net10.0"])
        settings = godot_settings(text(PROJECT / "project.godot"))
        self.assertEqual(settings["dotnet/project/assembly_name"], '"Magic600Shell"')
        self.assertTrue(text(SHELL / "build_shell.py").count('ASSEMBLY = ".godot/mono/temp/bin/Debug/Magic600Shell.dll"'))

    def test_the_window_has_the_program_s_icon_in_every_size(self):
        named = godot_settings(text(PROJECT / "project.godot"))["application/config/windows_native_icon"].strip('"')
        data = (PROJECT / named.removeprefix("res://")).read_bytes()
        count = int.from_bytes(data[4:6], "little")
        sizes = {data[6 + 16 * at] or 256 for at in range(count)}
        self.assertEqual((data[:4], sizes), (b"\0\0\1\0", {16, 20, 24, 32, 40, 48, 64, 128, 256}))

    def test_packages_come_from_the_godot_install_only(self):
        root = ET.fromstring(text(PROJECT / "nuget.config"))
        sources = root.find("packageSources")
        self.assertEqual([child.tag for child in sources], ["clear", "add"])
        self.assertEqual(sources[1].get("value"), "%M600_GODOT_NUPKGS%")

    def test_the_window_lets_the_core_layer_show_beneath(self):
        settings = godot_settings(text(PROJECT / "project.godot"))
        for key, value in {
            "rendering/rendering_device/driver.windows": '"d3d12"',
            "rendering/rendering_device/fallback_to_vulkan": "false",
            "rendering/rendering_device/fallback_to_opengl3": "false",
            "display/window/per_pixel_transparency/allowed": "true",
            "display/window/size/transparent": "true",
            "rendering/viewport/transparent_background": "true",
            "rendering/environment/defaults/default_clear_color": "Color(0, 0, 0, 0)",
        }.items():
            self.assertEqual(settings.get(key), value, key)
        self.assertIn("route B, accepted for now by the owner on 18 Nov 2026, pending three owner-machine checks",
                      text(PROJECT / "project.godot"))

    def test_the_core_exports_and_abi_match_the_bridge(self):
        self.assertEqual(csharp_symbols(), rust_symbols())
        shell_abi = re.search(r"public const uint AbiVersion = (\d+);", text(PROJECT / "CoreLibrary.cs"))
        rust_abi = re.search(r"pub const ABI_VERSION: u32 = (\d+);", text(ROOT / "rust/c600-render/src/abi.rs"))
        header = re.search(r"#define SA2_ABI_VERSION (\d+)u", text(ROOT / "renderer/core/include/sa2_interop.h"))
        self.assertTrue(shell_abi and rust_abi and header)
        self.assertEqual({shell_abi.group(1), rust_abi.group(1), header.group(1)}, {"12"})

    def test_reference_table_matches_the_bridge_and_the_header(self):
        names = csharp_list("ReferenceSymbols")
        self.assertEqual(names, rust_symbols("REFERENCE_SYMBOLS"))
        self.assertEqual(len(set(names)), 9)
        self.assertLessEqual(set(names), header_exports() - set(rust_symbols()))
        self.assertIn("ReferenceFunctions = Resolve(handle, ReferenceSymbols);", text(PROJECT / "CoreLibrary.cs"))
        bridge = text(ROOT / "renderer/bridge/src/lib.rs")
        table = bridge.split("pub struct ReferenceFunctions {", 1)[1].split("}", 1)[0]
        self.assertEqual(["sa2_" + name for name in re.findall(r"pub (\w+):", table)], names)
        for name in names:
            self.assertIn("self.references()?." + name[4:], bridge)

    def test_the_stage_table_matches_the_bridge_and_the_header(self):
        names = csharp_list("StageSymbols")
        self.assertEqual(names, rust_symbols("STAGE_SYMBOLS"))
        self.assertEqual(len(set(names)), 5)
        self.assertLessEqual(set(names), header_exports() - set(rust_symbols()))
        bridge = text(ROOT / "renderer/bridge/src/lib.rs")
        table = bridge.split("pub struct StageFunctions {", 1)[1].split("}", 1)[0]
        self.assertEqual(["sa2_" + name for name in re.findall(r"pub (\w+):", table)], names)
        for name in names:
            self.assertIn("(self.stages()?." + name[4:] + ")", bridge)

    def test_the_shell_calls_are_route_b_exports_outside_the_table(self):
        calls = csharp_list("ShellCalls")
        exports = header_exports()
        self.assertIn("sa2_frame_submit", exports, "the header's exports are read")
        self.assertEqual(len(calls), len(set(calls)))
        for name in ["sa2_create", "sa2_surface_attach", "sa2_surface_move", "sa2_surface_detach"]:
            self.assertIn(name, calls)
        for name in calls:
            self.assertIn(name, exports, name)
            self.assertNotIn(name, rust_symbols(), name)

    def test_the_host_library_calls_match_its_rust_source(self):
        source = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lib.rs")
        csharp = text(PROJECT / "HostLibrary.cs")
        exports = re.findall(r'#\[no_mangle\]\s*pub (?:unsafe )?extern "C" fn (m6h_[a-z_]+)\(', source)
        preview = text(ROOT / "renderer" / "bridge" / "host" / "src" / "preview.rs")
        preview_exports = re.findall(r'#\[no_mangle\]\s*pub unsafe extern "C" fn (m6h_preview_[a-z_]+)\(', preview)
        self.assertEqual(preview_exports, ["m6h_preview_bind", "m6h_preview_build", "m6h_preview_scrub", "m6h_preview_clear",
                                           "m6h_preview_args", "m6h_preview_moved", "m6h_preview_prefix_moved", "m6h_preview_report",
                                           "m6h_preview_state", "m6h_preview_look", "m6h_preview_result"])
        results = text(ROOT / "renderer" / "bridge" / "host" / "src" / "results.rs")
        results_exports = re.findall(r'#\[no_mangle\]\s*pub unsafe extern "C" fn (m6h_[a-z_]+)\(', results)
        self.assertEqual(results_exports, ["m6h_receipts", "m6h_jobs", "m6h_job_result", "m6h_job_cancel", "m6h_record",
                                           "m6h_record_lines"])
        exports.extend(preview_exports)
        exports.extend(results_exports)
        self.assertIn("m6h_create", exports)
        self.assertIn("m6h_slice_check", exports)
        self.assertTrue({"m6h_grip_report", "m6h_grip_set"}.issubset(exports))
        # The key queue's calls; P4-02 adds the facts of a press and the post that takes them.
        queue = ["m6h_key_post", "m6h_press_facts", "m6h_key_post_as", "m6h_key_poll", "m6h_key_row", "m6h_key_drain"]
        self.assertEqual(exports[exports.index("m6h_key_post"):][:len(queue)], queue)
        self.assertEqual(csharp_list("Exports", "HostLibrary.cs"), exports)
        # K2 P1: each package's exports live in its own Rust module and are declared in its own partial class file.
        self.assertIn("public sealed unsafe partial class HostLibrary : IDisposable", csharp)
        for package, source_name in {"Services": "services", "Acts": "acts", "Filters": "filters", "Lifecycle": "lifecycle", "Import": "lifecycle/import", "Research": "research", "Overlay": "overlay",
                                     "Observation": "observation", "Views": "own_views", "Readings": "readings", "Place": "place",
                                     "Details": "jumble/mod", "Solves": "solves", "Evidence": "evidence", "Films": "films", "Past": "past",
                                     "Backup": "backup", "Pictures": "pictures", "Held": "held"}.items():
            module = text(ROOT / "renderer" / "bridge" / "host" / "src" / f"{source_name}.rs")
            partial_file = "HostLibrary.Films.cs" if package == "Past" else f"HostLibrary.{package}.cs"
            partial = text(PROJECT / partial_file)
            self.assertIn("public sealed unsafe partial class HostLibrary", partial)
            self.assertEqual(csharp_list(f"{package}Exports", partial_file),
                             re.findall(r'#\[no_mangle\]\s*pub (?:unsafe )?extern "C" fn (m6h_[a-z_]+)\(', module), package)
            self.assertIn(f"{package}Exports", csharp, "Load resolves the package's exports")
        rust_owners = dict(re.findall(r"pub const M6H_JOB_([A-Z]+): u32 = (\d+);", results))
        self.assertEqual(rust_owners, {"SESSION": "0", "VIEW": "1", "RESEARCH": "2", "OPENING": "3", "IMPORT": "4"})
        self.assertEqual({name.upper(): value for name, value in
                          re.findall(r"public const uint Job(\w+) = (\d+);", csharp)}, rust_owners)
        rust_version = re.search(r"pub const M6H_ABI_VERSION: u32 = (\d+);", source)
        csharp_version = re.search(r"public const uint AbiVersion = (\d+);", csharp)
        self.assertTrue(rust_version and csharp_version)
        self.assertEqual(rust_version.group(1), csharp_version.group(1))
        rust_codes = dict(re.findall(r"pub const M6H_(OK|E_[A-Z_]+): i32 = (\d+);", source))
        csharp_codes = dict(re.findall(r"public const int (\w+) = (\d+);", csharp))
        names = {"OK": "Ok", "E_INVALID_ARGUMENT": "InvalidArgument", "E_MODEL": "ModelNotLoaded",
                 "E_CORE": "CoreRefused", "E_HOST": "HostRefused", "E_UNAVAILABLE": "Unavailable",
                 "E_POISONED": "Poisoned", "E_SESSION": "SessionRefused", "E_RUNTIME": "RuntimeRefused"}
        self.assertEqual(set(rust_codes), set(names))
        for rust, name in names.items():
            self.assertEqual(csharp_codes.get(name), rust_codes[rust], rust)
        rust_presses = dict(re.findall(r"pub const M6H_PRESS_([A-Z]+): u32 = (\d+);", source))
        csharp_presses = dict(re.findall(r"public const uint Press(\w+) = (\d+);", csharp))
        self.assertEqual(set(rust_presses), {"NONE", "COMMITTED", "REFUSED", "OTHER"})
        self.assertEqual({name.upper(): value for name, value in csharp_presses.items()}, rust_presses)
        # The session's puzzle codes (LX-4's jumble-on half): the same values on both sides, each the index of its
        # name in the shell's puzzle list, which the host's turns name in the same order.
        rust_puzzles = dict(re.findall(r"pub const M6H_PUZZLE_([A-Z_]+): u32 = (\d+);", source))
        csharp_puzzles = dict(re.findall(r"public const uint Puzzle(\w+) = (\d+);", csharp))
        self.assertEqual(rust_puzzles, {"JUMBLE_OFF": "0", "JUMBLE_ON": "1"})
        self.assertEqual({re.sub(r"(?<!^)(?=[A-Z])", "_", name).upper(): value
                          for name, value in csharp_puzzles.items()}, rust_puzzles)
        shell_names = re.search(r"public static readonly string\[\] Puzzles = \{ (.*?) \};",
                                text(PROJECT / "EventLog.cs"))
        turns_names = re.search(r"pub const NAMES: \[&'static str; 2\] = \[(.*?)\];",
                                text(ROOT / "renderer" / "bridge" / "host" / "src" / "turns.rs"))
        self.assertTrue(shell_names and turns_names)
        names = re.findall(r'"([a-z-]+)"', shell_names.group(1))
        self.assertEqual(names, re.findall(r'"([a-z-]+)"', turns_names.group(1)))
        for rust, value in rust_puzzles.items():
            self.assertEqual(names.index(rust.lower().replace("_", "-")), int(value), rust)
        self.assertIn("(uint)Array.IndexOf(EventLog.Puzzles, puzzle)", text(PROJECT / "Shell.cs"))
        key = re.search(r"#\[repr\(C\)\][^{]*?pub struct M6hKey \{(.*?)\}", source, re.S)
        csharp_key = re.search(r"LayoutKind\.Sequential\)\]\s*public struct KeyResult\s*\{(.*?)\}", csharp, re.S)
        self.assertTrue(key and csharp_key)
        self.assertEqual(re.findall(r"pub (\w+): (u\d+),", key.group(1)),
                         [("press", "u32"), ("route", "u32"), ("engine_revision", "u64")])
        self.assertEqual(re.findall(r"public (\w+) (\w+);", csharp_key.group(1)),
                         [("uint", "Press"), ("uint", "Route"), ("ulong", "EngineRevision")])
        control = re.search(r'pub const CONTROL: &str = "([a-z-]+)";',
                            text(ROOT / "renderer" / "bridge" / "host" / "src" / "turns.rs"))
        self.assertTrue(control)
        self.assertIn(f'public const string CorrectnessControl = "{control.group(1)}";', csharp)
        rows = {"M6hFrame": ("Submitted", ["sequence", "device_epoch", "surface", "engine_revision",
                                           "publication_revision"]),
                "M6hPresented": ("Presented", ["sequence", "device_epoch", "surface", "engine_revision", "camera",
                                               "display_qpc"])}
        for rust_name, (csharp_name, fields) in rows.items():
            with self.subTest(row=rust_name):
                rust_row = re.search(rf"#\[repr\(C\)\][^{{]*?pub struct {rust_name} \{{(.*?)\}}", source, re.S)
                csharp_row = re.search(rf"LayoutKind\.Sequential\)\]\s*public struct {csharp_name}\s*\{{(.*?)\}}",
                                       csharp, re.S)
                self.assertTrue(rust_row and csharp_row)
                self.assertEqual(re.findall(r"pub (\w+): u64,", rust_row.group(1)), fields)
                pascal = ["".join(part.title() for part in field.split("_")) for field in fields]
                self.assertEqual(re.findall(r"public ulong (\w+);", csharp_row.group(1)), pascal)
        # C9 U8's view-job record: the same fields, types and order on both sides.
        rust_row = re.search(r"#\[repr\(C\)\][^{]*?pub struct M6hViewResult \{(.*?)\}", source, re.S)
        csharp_row = re.search(r"LayoutKind\.Sequential\)\]\s*public struct ViewResult\s*\{(.*?)\}", csharp, re.S)
        self.assertTrue(rust_row and csharp_row)
        rust_fields = re.findall(r"pub (\w+): (u32|u64|\[u8; 32\]),", rust_row.group(1))
        self.assertEqual([name for name, _ in rust_fields],
                         ["status", "kind", "revision", "source_digest", "frame", "cleared_frame", "has_value",
                          "reserved", "value_sha256"])
        types = {"u32": "uint", "u64": "ulong", "[u8; 32]": "byte[32]"}
        expected = [(types[kind], "".join(part.title() for part in name.split("_"))) for name, kind in rust_fields]
        csharp_fields = [(kind + (f"[{size}]" if size else ""), name) for kind, name, size in
                         re.findall(r"public (?:fixed )?(\w+) (\w+)(?:\[(\d+)\])?;", csharp_row.group(1))]
        self.assertEqual(csharp_fields, expected)
        self.assertIn("size_of::<M6hViewResult>() == 104", source)
        self.assertIn("sizeof(ViewResult) != 104", csharp)
        rust_views = dict(re.findall(r"pub const M6H_VIEW_((?:STATUS|KIND)_[A-Z]+): u32 = (\d+);", source))
        csharp_views = re.findall(r"public const uint View(Status|Kind)(\w+) = (\d+);", csharp)
        self.assertEqual(set(rust_views), {"STATUS_PENDING", "STATUS_PUBLISHED", "STATUS_REFUSED", "KIND_RUN",
                                           "KIND_DRAFT"})
        self.assertEqual({f"{group.upper()}_{name.upper()}": value for group, name, value in csharp_views},
                         rust_views)
        # P4-02: the facts of a press, the same 24 bytes on both sides; the chrome's model holds the C# row, so that a
        # queued key carries it.
        rust_row = re.search(r"#\[repr\(C\)\][^{]*?pub struct M6hPressFacts \{(.*?)\}", source, re.S)
        motion = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "MotionQueue.cs")
        csharp_row = re.search(r"\[StructLayout\(LayoutKind\.Sequential\)\]\s*public readonly record struct PressFacts\((.*?)\)",
                               motion)
        self.assertTrue(rust_row and csharp_row)
        self.assertEqual(re.findall(r"pub (\w+): (u\d+),", rust_row.group(1)),
                         [("place", "u32"), ("screen", "u32"), ("preview", "u64"), ("route", "u32"),
                          ("reserved", "u32")])
        self.assertEqual(csharp_row.group(1),
                         "uint Place, uint Screen, ulong Preview, uint Route = 0, uint Reserved = 0")
        self.assertIn("size_of::<M6hPressFacts>() == 24", source)
        self.assertIn("sizeof(PressFacts) != 24", csharp)
        # K2: where a turn goes, in each key's answer and in the facts of a press.
        rust_routes = dict(re.findall(r"pub const M6H_ROUTE_([A-Z]+): u32 = (\d+);", source))
        csharp_routes = dict(re.findall(r"\bRoute(\w+) = (\d+)[,;]", csharp))
        self.assertEqual(rust_routes, {"PREPARE": "1", "CORE": "2", "CLEANUP": "3", "DRAFT": "4"})
        self.assertEqual({name.upper(): value for name, value in csharp_routes.items()}, rust_routes)
        answers = (re.search(r"pub struct M6hKeyAnswer \{(.*?)\n\}", source, re.S),
                   re.search(r"public struct KeyAnswer\s*\{(.*?)\n    \}", csharp, re.S))
        self.assertTrue(all(answers))
        fields = [name.replace("_", "") for name in re.findall(r"pub (\w+): [ui]\d+,", answers[0].group(1))]
        self.assertEqual(fields, [name.lower() for name in re.findall(r"public \w+ (\w+);", answers[1].group(1))])
        rust_screens = dict(re.findall(r"pub const M6H_SCREEN_([A-Z]+): u32 = (\d+);", source))
        csharp_screens = dict(re.findall(r"public const uint Screen(\w+) = (\d+);", csharp))
        self.assertEqual(rust_screens, {"NOTHING": "0", "PREVIEW": "1", "SETTLING": "2"})
        self.assertEqual({name.upper(): value for name, value in csharp_screens.items()}, rust_screens)
        # LP4-3: the focus codes of m6h_set_focus.
        rust_focus = dict(re.findall(r"pub const M6H_FOCUS_([A-Z]+): u32 = (\d+);", source))
        csharp_focus = dict(re.findall(r"public const uint Focus(\w+) = (\d+);", csharp))
        self.assertEqual(rust_focus, {"PUZZLE": "0", "TEXT": "1", "EDITOR": "2", "VIEW": "3", "PANEL": "4"})
        self.assertEqual({name.upper(): value for name, value in csharp_focus.items()}, rust_focus)
        self.assertIn(f"public const uint Editor = {rust_focus['EDITOR']};", motion)

    def test_the_log_names_the_customisations_that_its_frames_were_drawn_with(self):
        """The overlay's digest in every run record (owner, 11 December 2026): the digest is asked for at every frame, and every
        change is in the run row with its first frame, also whether the window has changes that are not kept in it."""
        log, shell = text(PROJECT / "EventLog.cs"), text(PROJECT / "Shell.cs")
        frame = log[log.index("public void Frame("):log.index("private void Drain(")]
        self.assertIn("Told(frame.Sequence);", frame)
        self.assertIn('json.WriteStartArray("customised");', log[log.index('json.WriteString("t", "run");'):])
        described = shell.index("log.Describe(window, puzzle);")
        self.assertLess(shell.index("log.Customised(() => (ShellAdapters.Overlay.Session.Digest, ShellAdapters.Overlay.Session.Differs));", described) - described, 80)
        self.assertIn('json.WriteBoolean("not_kept", of.NotKept);', log)
        self.assertIn("public string? Digest => _laid?.Digest;", text(PROJECT / "OverlaySession.cs"))

    def test_the_editor_library_calls_match_its_rust_source(self):
        """LP4-3: the editor library's exports, version and codes, the same on both sides."""
        source = text(ROOT / "renderer" / "bridge" / "editor" / "src" / "lib.rs")
        csharp = text(PROJECT / "Editor" / "EditorLibrary.cs")
        notebook = text(ROOT / "renderer" / "bridge" / "editor" / "src" / "notebook.rs")
        exports = [name for of in (source, notebook)
                   for name in re.findall(r'#\[no_mangle\]\s*pub (?:unsafe )?extern "C" fn (m6e_[a-z_]+)\(', of)]
        self.assertIn("m6e_create", exports)
        self.assertIn("m6e_notebook_open", exports)
        self.assertEqual(csharp_list("Exports", "Editor/EditorLibrary.cs"), exports)
        rust_version = re.search(r"pub const M6E_ABI_VERSION: u32 = (\d+);", source)
        csharp_version = re.search(r"public const uint AbiVersion = (\d+);", csharp)
        self.assertTrue(rust_version and csharp_version)
        self.assertEqual(rust_version.group(1), csharp_version.group(1))
        rust_codes = dict(re.findall(r"pub const M6E_(OK|E_[A-Z_]+): i32 = (\d+);", source))
        csharp_codes = dict(re.findall(r"public const int (\w+) = (\d+);", csharp))
        names = {"OK": "Ok", "E_INVALID_ARGUMENT": "InvalidArgument", "E_REFUSED": "Refused",
                 "E_RUNTIME": "RuntimeRefused", "E_POISONED": "Poisoned"}
        self.assertEqual(set(rust_codes), set(names))
        for rust, name in names.items():
            self.assertEqual(csharp_codes.get(name), rust_codes[rust], rust)
        for group in ("UNITS",):
            with self.subTest(group=group):
                rust_values = dict(re.findall(rf"pub const M6E_{group}_([A-Z0-9]+): u32 = (\d+);", source))
                prefix = group.title()
                csharp_values = dict(re.findall(rf"public const uint {prefix}(\w+) = (\d+);", csharp))
                self.assertTrue(rust_values)
                self.assertEqual({name.upper(): value for name, value in csharp_values.items()}, rust_values)

    def test_the_editor_panel_keeps_the_write_check_run_flow_s_fixed_points(self):
        """The live editor: opened where the window has one, activation an explicit palette entry with no default key, a
        run that commits nothing, and keys that reach the code field while it has the focus."""
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("_editor = ShellAdapters.Editor.Open(new ShellContext(window, this, _log, hostLibrary, _host), FrameFolder() is not null);",
                      shell)
        self.assertIn("_modules.Add(_editor);", shell)
        self.assertIn("_editor?.TextFocused != true", shell)
        panel = text(PROJECT / "Editor" / "EditorPanel.cs")
        self.assertIn("public sealed class EditorPanel : IShellModule", panel)
        self.assertIn('GetEnvironmentVariable("M600_EDITOR_DLL")', panel)
        self.assertIn('GetEnvironmentVariable("M600_RUNTIME")', panel)
        self.assertIn("M600_EDITOR_DLL", self.shell_variables())
        # Check and Activate are the panel's own two buttons; only Activate registers a row, and only after the library
        # activated the candidate.
        self.assertIn('public const string CheckEntry = "editor.check";', panel)
        self.assertIn('own.AddChild(Press("Check", Check, ', panel)
        self.assertIn('own.AddChild(Press("Activate", Activate, ', panel)
        activate = panel[panel.index("private void Activate()"):panel.index("private void Pump()")]
        check = panel[panel.index("private void Check()"):panel.index("private void Activate()")]
        self.assertNotIn("RegisterRow", check)
        self.assertNotIn("Switch(", check)
        # The library's switch has one place, for the solver's press and for a version that was active when the solve was closed.
        self.assertEqual(panel.count("_library.Activate("), 1)
        self.assertIn("_library.Activate(", panel[panel.index("private (int Code, string Program) Switch("):panel.index("private void Take()")])
        self.assertLess(activate.index("Switch(_editor, "), activate.index("RegisterRow("))
        self.assertEqual(panel.count("RegisterRow("), 1)
        # The row's key is no default binding of the one checked key map (LP4-8 moved it to c600_command::keys, which
        # c600-input re-exports), and the panel's own entries have none.
        key = re.search(r'public const string Key = "([A-Za-z+]+)";', panel)
        self.assertTrue(key)
        self.assertNotIn(f'"{key.group(1)}"', text(ROOT / "rust" / "c600-command" / "src" / "keys" / "keymap.rs"))
        # The host checks the activated program again and runs it, so it gets it before its first row (SetProgram), and it is
        # told of each text and of how that came: typed, or opened with a script of the session (ProgramText). The library
        # checks for the author class that the host answers.
        # P7: a cell of a notebook hands its program over in the same way, in the session that Settle gives.
        self.assertEqual(panel.count(".SetProgram("), 2)
        give = panel[panel.index("public string? Give("):]
        self.assertLess(give.index("panel._registered.In(panel.Settle());"), give.index("Host.SetProgram("))
        self.assertLess(activate.index("Switch(_editor, "), activate.index("Context.Host.SetProgram("))
        self.assertLess(activate.index("Context.Host.SetProgram("), activate.index("RegisterRow("))
        changed = panel[panel.index("private void Changed()"):panel.index("private void SyncNow()")]
        self.assertIn("Context.Host.ProgramText(Context.HostHandle, string.Empty, Typed, string.Empty);", changed)
        self.assertIn("_code.TextChanged += Changed;", panel)
        sync = panel[panel.index("private void Sync(string route = Typed)"):panel.index("private void GoTo(")]
        self.assertLess(sync.index("Context.Host.ProgramText(Context.HostHandle, digest, route, opened)"),
                        sync.index("_library.SetAuthor(editor, "))
        show = panel[panel.index("private void Show(ScriptView view)"):panel.index("public void OnPresented(")]
        self.assertIn("Sync(Opened);", show)
        self.assertIn("Context.Host.ProgramText(Context.HostHandle, string.Empty, Opened, string.Empty);", show)
        self.assertNotIn("Typed", show)
        texts = text(ROOT / "renderer" / "bridge" / "host" / "src" / "programs" / "texts.rs")
        for route in re.search(r'private const string Typed = "(\w+)", Opened = "(\w+)";', panel).groups():
            self.assertRegex(texts, rf'"{route}" => |route == "{route}"')
        # The solver reads whose the script is and what the host says once of its record; a field without a script says neither.
        self.assertIn("Tell(_whose, ScriptField.Whose(author, lineage));", sync)
        self.assertIn('told.RootElement.GetProperty("notice").GetString() is { } notice', sync)
        self.assertIn("Tell(_record, notice);", sync)
        self.assertIn("Tell(_whose, null);", show)
        # A run commits nothing: the panel invokes rows only through the palette route and routes no key itself. The host
        # runs the program and makes its word the open preview, which the solver commits by key.
        for absent in ("KeyDown(", "operation.execute", "operation.preview\"", "Invoke(Context.HostHandle, \"operation"):
            self.assertNotIn(absent, panel)
        self.assertEqual(panel.count("SetDraftWord("), 0)
        pump = panel[panel.index("private void Pump()"):panel.index("private void Shown(")]
        for needle in ("host.TakeJob(", "host.FinishJob(", "host.ProgramResult("):
            self.assertIn(needle, pump)
        # The code field's focus is the editor's, whose own preview and commit keys act there (ADR-D03.32).
        self.assertIn("_code.FocusEntered += () => Focus(true);", panel)
        self.assertIn("HostLibrary.FocusEditor : HostLibrary.FocusPuzzle", panel)
        # The library counts positions in scalars, as Godot's columns do.
        self.assertIn("_library.Create(EditorLibrary.UnitsScalar, out _editor)", panel)

    def test_the_live_editor_stands_in_the_frame_s_pane(self):
        """K2 gap package 10: the pane `editor` has the live editor without a switch, a script has one place, and the
        switch is for a window without a frame. Where it stands is run in K2EditorTests.cs."""
        shell, chrome = text(PROJECT / "Shell.cs"), text(PROJECT / "ShellChrome.cs")
        adapter, panel = text(PROJECT / "ShellAdapters.Editor.cs"), text(PROJECT / "Editor" / "EditorPanel.cs")
        self.assertIn('GetEnvironmentVariable("M600_EDITOR") == "1"', adapter)
        self.assertNotIn('"M600_EDITOR"', shell)
        # The panel is there before the frame asks for it, and a frame's window stays open without the library.
        self.assertIn("pane.Id == Editor.EditorPlace.Pane ? ShellAdapters.Editor.Content(frame, pane.Title)", chrome)
        self.assertIn("catch (Exception error) when (pane)", adapter)
        self.assertLess(shell.index("Open(core, host, assets);"), shell.index("OpenChrome();\n        NoteSolve();"))
        # The body takes the size of its place: only the panel of a window without a frame has one of its own.
        self.assertEqual(panel.count("new Vector2(720, 860)"), 1)
        self.assertEqual([size for size in re.findall(r"CustomMinimumSize = new Vector2\((\d+), \d+\)", panel) if size != "0"], [])
        # The commit key goes to the window with the solver's press; nothing here commits, runs a row or prepares by itself.
        self.assertIn("OwnKey(key, name, row)", adapter)
        self.assertEqual(re.findall(r"\.(?:Send|Commit|Invoke\(Context)\w*\(", adapter), [])
        # New, Open and Modules are the panel's three buttons, each one press for its own row.
        presses = re.findall(r'Run\?\.Invoke\((\w+), [^()]*UserEvent\.Click\("editor"\)\)', adapter)
        self.assertEqual(presses, ["NewRow", "OpenRow", "ModulesRow"])
        self.assertEqual(re.findall(r'UserEvent\.\w+\("[^"]*"\)', adapter), ['UserEvent.Click("editor")'] * 3)
        # A script has no second, read-only copy beside the live editor. While its file has another text it stands in a pane of
        # its own instead, with the bar that chooses between the two (K2 A-01).
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn("EditorPlace.PaneOf(document, !sampleOn && ShellAdapters.Editor.Here && document.DiskText == null)", documents)

    def test_the_words_of_a_script_have_one_set_of_colours(self):
        """The eight classes of the owner's pick, from the tokens, in one class; the live editor's words are the language's."""
        ui = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "ScriptPanels.cs")
        classes = {"number", "operator", "identifier", "reference", "keyword", "type", "string", "comment"}
        self.assertEqual(set(re.findall(r't\.C\("syntax\.(\w+)"\)', ui)), classes)
        self.assertEqual(ui.count("new CodeHighlighter"), 1)
        self.assertIn("ScriptColours.Of(", text(PROJECT / "ShellAdapters.Editor.cs"))
        for path in PROJECT.rglob("*.cs"):
            self.assertNotIn("new CodeHighlighter", text(path), path.name)
        model = text(PROJECT / "Editor" / "EditorModel.cs")
        ours = {name: set(re.findall(r'"(\w+)"', body)) for name, body in
                re.findall(r"IReadOnlyList<string> (\w+) = Array\.AsReadOnly\(new\[\]\s*\{(.*?)\}\);", model, re.S)}
        rust = {name: set(re.findall(r'"(\w+)"', body)) for path in ("c600-syntax/src/lower.rs", "c600-editor/src/complete.rs")
                for name, body in re.findall(r"const (\w+): \[&str; \d+\] = \[(.*?)\];", text(ROOT / "rust" / path), re.S)}
        spoken = set().union(*(words for name, words in rust.items() if name.endswith("KEYWORDS"))) | {"edition", "module", "requires"}
        self.assertEqual(ours["Keywords"], spoken - rust["EFFECTS"] - {"_"})
        self.assertEqual(ours["Types"], rust["BASE_TYPES"] | rust["TYPE_CONSTRUCTORS"])
        self.assertEqual(ours["References"], rust["EFFECTS"])

    def shell_variables(self) -> tuple[str, ...]:
        return shell_module("launch").SHELL_VARIABLES

    def test_the_event_log_writes_the_rows_the_e2_timer_reads(self):
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "c9"))
        try:
            import key_to_frame
        finally:
            sys.path.pop(0)
        log = text(PROJECT / "EventLog.cs")
        self.assertIn(f'public const string Format = "{key_to_frame.LOG_FORMAT}";', log)
        self.assertIn(f'public const string FileName = "{key_to_frame.EVENTS}";', log)
        written = {}
        for block in re.findall(r'json\.WriteString\("t", "(\w+)"\);(.*?)\}\)', log, re.S):
            written[block[0]] = re.findall(r'json\.Write\w+\("(\w+)"', block[1])
        self.assertEqual(written["presented"], list(key_to_frame.FIELDS["presented"]))
        # ADR-D02 B18c: a composite frame's row adds its pane count and held flag; a one-view row is unchanged.
        self.assertEqual(written["frame"], [*key_to_frame.FIELDS["frame"], "engine_revision", "publication_revision",
                                            "returned_qpc", "panes", "held"])
        self.assertIn('if (frame.Panes > 0)\n            {\n                json.WriteNumber("panes", frame.Panes);', log)
        # A key row: seq and qpc, the QPC when m6h_key_down returned, then frame_id as a number or as null.
        self.assertEqual(written["key"][:2], list(key_to_frame.FIELDS["key"]))
        self.assertEqual(written["key"][2:], ["handled_qpc", "frame_id", "frame_id"])
        self.assertIn('json.WriteNull("frame_id");', log)
        run = written["run"]
        for field in ("format", "run_id", "build_identity", "qpc_frequency", "synthetic", "foreground_throughout",
                      "correctness", "correctness_control", "correctness_detail", "process_id"):
            self.assertIn(field, run)
        # Correctness passes only when the session's control passed; without a session it is "fail".
        self.assertIn('json.WriteString("correctness", _correct ? "pass" : "fail");', log)
        self.assertEqual(re.findall(r"_correct = (\w+);", log), ["pass"])
        self.assertIn('private string _control = "none";', log)
        self.assertIn("_log?.Correctness(pass, HostLibrary.CorrectnessControl, library.Check(_host));",
                      text(PROJECT / "Shell.cs"))
        self.assertIn('json.WriteBoolean("synthetic", false);', log)
        # A press waits for a frame that draws its revision over a publication of it; the rest close without one.
        self.assertIn("f.EngineRevision >= press.Revision && f.PublicationRevision >= press.Revision", log)
        self.assertIn("WriteKey(press.Qpc, press.Handled, null);", log)
        # handled_qpc is read as the key's commit answer arrives (m6h_key_poll, brief SF2) and returned_qpc as m6h_frame
        # returns, before anything else, so a slow core call shows in the log apart from a slow present.
        shell = text(PROJECT / "Shell.cs")
        turn = shell[shell.index("private void Turn("):shell.index("private void CreateEcho()")]
        self.assertLess(turn.index("if (library.KeyPoll(_host, out var answer) != HostLibrary.Ok)"),
                        turn.index("var handled = EventLog.Now();"))
        self.assertLess(turn.index("var handled = EventLog.Now();"), turn.index('Refused($"m6h_key_down {chord}: {answer.Code}'))
        self.assertEqual(turn.count("_log?.Press(qpc, handled, "), 2)
        process = shell[shell.index("public override void _Process"):shell.index("private void OnFramePreDraw")]
        self.assertLess(process.index("library.Frame(_host, out frame)"),
                        process.index("var returned = EventLog.Now();"))
        self.assertLess(process.index("var returned = EventLog.Now();"), process.index("if (code == HostLibrary.Ok)"))
        self.assertIn("_log?.Frame(frame, submitted, returned);", process)

    def test_each_adopted_head_writes_a_tint_row_that_e2_skips(self):
        """R5 row 4 (D02-18): the shell writes one "tint" row at each newly adopted revision, after its bind, while the
        event log is on; E2's reader lists the row kind among the other rows, so its runs still read."""
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "c9"))
        try:
            import key_to_frame
        finally:
            sys.path.pop(0)
        self.assertIn("tint", key_to_frame.OTHER_ROWS)
        head = {"t": "run", "format": key_to_frame.LOG_FORMAT, "run_id": "r", "build_identity": "b",
                "qpc_frequency": 10_000_000, "synthetic": False, "foreground_throughout": True, "correctness": "pass"}
        rows = [head, {"t": "tint", "qpc": 5, "revision": 3, "mode": "contact", "bound": "deep-2-k1", "drawn": True}]
        try:
            key_to_frame.check_rows(rows)
        except Exception as error:  # key_to_frame refuses a row kind it does not know
            self.fail(f"E2 refuses the tint row: {error}")
        tint = text(PROJECT / "D02" / "ShellTint.cs")
        adopted = tint[tint.index("public static void Adopted("):tint.index("public static int Tinted(")]
        self.assertIn('json.WriteString("t", "tint");', adopted)
        self.assertIn("ShellStyle.AppliedTint", adopted)
        self.assertIn("applied?.Revision == revision", adopted)
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        apply = style[style.index("public static int Apply("):style.index("private static (int? Hovered, int? Selected) PieceMarks")]
        self.assertLess(apply.index("AppliedTint = null;"), apply.index("if (!sendAdopted)"))
        outline = apply.index("library.SetPieceStyle(host, revision, HostLibrary.StyleOutline")
        self.assertIn("return code;", apply[outline:apply.index("library.SetPieceStyle(host, revision, HostLibrary.StyleFill")])
        self.assertGreater(apply.index("AppliedTint = (revision, tint, heights);"), apply.rindex("return code;"))
        shell = text(PROJECT / "Shell.cs")
        self.assertEqual(shell.count("D02.ShellTint.Adopted("), 1)
        self.assertLess(shell.index("library.Frame(_host, out frame)"), shell.index("D02.ShellTint.Adopted("))
        self.assertIn("code == HostLibrary.Ok && frame.EngineRevision == _adoptedRevision", shell)
        self.assertLess(shell.index("D02.ShellTint.Adopted("), shell.index("_adoptedRevision = frame.EngineRevision;"))

    def test_the_event_log_writes_the_rows_the_ui_skew_tool_reads(self):
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "c9"))
        try:
            import key_to_frame
        finally:
            sys.path.pop(0)
        self.assertIn("ui_frame", key_to_frame.OTHER_ROWS)
        log = text(PROJECT / "EventLog.cs")
        written = row_fields(log)
        self.assertEqual(written["ui_frame"], ["ui_seq", "qpc", "frame_id", "drawn_qpc"])
        self.assertIn("var seq = _uiFrames++;", log)
        # The run row names the one swap chain of the run, or null; Godot's own chain is never named.
        self.assertEqual([field for field in written["run"] if "swap_chain" in field],
                         ["swap_chain", "swap_chain", "ui_swap_chain"])
        self.assertIn("if (_swapChains is [{ } chain])", log)
        self.assertIn('json.WriteNull("swap_chain");', log)
        self.assertIn('json.WriteNull("ui_swap_chain");', log)
        self.assertIn('"0x" + address.ToString("X16", System.Globalization.CultureInfo.InvariantCulture)', log)
        shell = text(PROJECT / "Shell.cs")
        for line in ("RenderingServer.FramePreDraw += OnFramePreDraw;", "RenderingServer.FramePostDraw += OnFramePostDraw;",
                     "RenderingServer.FramePreDraw -= OnFramePreDraw;", "RenderingServer.FramePostDraw -= OnFramePostDraw;",
                     "_log?.UiFrame(_preDrawQpc, frameId, drawn);", "_submittedThisFrame = frame.Sequence;"):
            self.assertIn(line, shell)
        # K2 P1: the recovery is in Shell.Results.cs.
        shell += text(PROJECT / "Shell.Results.cs")
        self.assertEqual(shell.count("SwapChain(surface.SwapChain());"), 3, "after the attach, a resize and a recovery")
        process = shell[shell.index("public override void _Process"):shell.index("private void OnFramePreDraw")]
        self.assertLess(process.index("_submittedThisFrame = null;"), process.index("library.Frame(_host, out frame)"))
        close = shell[shell.index("private void CloseCore()"):]
        self.assertLess(close.index("StopFrameRows();"), close.index("_log?.Dispose();"))
        stop = shell[shell.index("private void StopFrameRows()"):shell.index("private void CloseCore()")]
        self.assertIn("FramePostDraw -= OnFramePostDraw", stop)
        # The core's diagnostic export is declared and resolved as optional.
        core = text(PROJECT / "CoreLibrary.cs")
        self.assertIn('public const string SwapChainCall = "sa2_surface_swap_chain";', core)
        self.assertIn("NativeLibrary.TryGetExport(handle, SwapChainCall, out var swapChain);", core)
        self.assertNotIn("sa2_surface_swap_chain", csharp_list("ShellCalls"))
        self.assertIn("sa2_surface_swap_chain", header_exports())

    def test_the_shell_gives_modules_the_window_and_its_frames(self):
        module = text(PROJECT / "ShellModule.cs")
        self.assertIn("public sealed record ShellContext(IntPtr Window, Control Root, EventLog? Log, HostLibrary Host, "
                      "IntPtr HostHandle);", module)
        for member in ("bool OnWindowMessage(uint message, nuint wParam, nint lParam, long qpc);",
                       "void OnFrame(HostLibrary.Submitted frame, long qpc);",
                       "void OnPresented(HostLibrary.Presented row);"):
            self.assertIn(member, module)
        hook = text(PROJECT / "WindowHook.cs")
        self.assertIn("private const int GwlpWndProc = -4;", hook)
        self.assertIn("[UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvStdcall) })]", hook)
        self.assertIn("return CallWindowProcW(_original, window, message, wParam, lParam);", hook)
        receive = hook[hook.index("private static nint Receive"):]
        self.assertLess(receive.index("var qpc = EventLog.Now();"), receive.index("foreach"))
        self.assertIn("catch (Exception error)", receive, "no exception crosses into the native caller")
        shell = text(PROJECT / "Shell.cs")
        self.assertIn('if (System.Environment.GetEnvironmentVariable("M600_LX4") == "1")', shell)
        self.assertIn("_modules.Add(new Lx4.Lx4Module(new ShellContext(window, this, _log, hostLibrary, _host)));", shell)
        self.assertIn('if (System.Environment.GetEnvironmentVariable("M600_LX2") == "1")', shell)
        self.assertIn("_modules.Add(new Lx2.Lx2Module(new ShellContext(window, this, _log, hostLibrary, _host)));", shell)
        self.assertLess(shell.index("new Lx2.Lx2Module"), shell.index("WindowHook.Install(window, _modules);"))
        self.assertIn("WindowHook.Install(window, _modules);", shell)
        self.assertIn("EachModule(module => module.OnFrame(frame, submitted));", shell)
        self.assertIn("EachModule(module => module.OnPresented(row));", shell)
        close = shell[shell.index("private void CloseCore()"):]
        self.assertLess(close.index("WindowHook.Remove();"), close.index("EachModule(module => module.Dispose());"))
        self.assertLess(close.index("EachModule(module => module.Dispose());"), close.index("_log?.Dispose();"))
        # The modules go before the host: a module may call the host until its Dispose.
        self.assertLess(close.index("EachModule(module => module.Dispose());"), close.index("library.Destroy(_host);"))
        # The run row names the window and the puzzle, and a module appends its own rows.
        log = text(PROJECT / "EventLog.cs")
        run = row_fields(log)["run"]
        self.assertIn("window", run)
        self.assertIn("puzzle", run)
        self.assertIn("public void Append(Action<Utf8JsonWriter> fields) => Write(fields);", log)
        self.assertIn("log.Describe(window, puzzle);", shell)
        # LX-4's module is the C9 measurement line's (tests/test_c9_measure.py checks it against its library): here
        # only that it is a module that takes LX-4's messages and writes its rows through the log.
        lx4 = text(PROJECT / "Lx4" / "Lx4Module.cs")
        self.assertIn("public sealed unsafe class Lx4Module : IShellModule", lx4)
        for needle in ('Register("Magic600.LX4.Reset")', 'Register("Magic600.LX4.Select")',
                       'json.WriteString("t", "lx4");', "Context.Log?.Append("):
            self.assertIn(needle, lx4)
        # LX-2's module likewise (tests/test_c9_measure.py checks its schedule): a module that takes LX-2's phase
        # message, writes its rows through the log and sets the fault variables only in the shell's process.
        lx2 = text(PROJECT / "Lx2" / "Lx2Module.cs")
        self.assertIn("public sealed class Lx2Module : IShellModule", lx2)
        for needle in ('Register("Magic600.LX2.Phase")', 'json.WriteString("t", "lx2");', "Context.Log?.Append(",
                       '"C600_LX2_CEILING"', '"C600_LX2_FAULT"'):
            self.assertIn(needle, lx2)

    def test_evidence_release_and_nested_key_restore_their_press(self):
        evidence = text(PROJECT / "Shell.Evidence.cs")
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("key.PhysicalKeycode", evidence)
        self.assertIn("_downs.Remove(", evidence)
        self.assertIn("_downs?.Clear()", shell)
        self.assertIn("finally { _evidence?.Evidence(8, _received = previous); }", evidence)
        self.assertIn("RunOwnKey(own, key.Qpc)", shell)
        self.assertIn("_received = posted.Qpc", shell)
        self.assertIn("finally { _evidence?.Evidence(8, _received = previous); }", shell)

    def test_evidence_of_what_was_found_and_shown(self):
        library, host = text(PROJECT / "HostLibrary.Evidence.cs"), text(ROOT / "renderer/bridge/host/src/evidence.rs")
        for export in ("m6h_evidence", "m6h_evidence_named"):
            self.assertIn(f'"{export}",', library)
            self.assertIn(f'extern "C" fn {export}(', host)
        named = host.split('extern "C" fn m6h_evidence_named(', 1)[1].split("\n}\n", 1)[0]
        self.assertIn("1 => Row::Help {", named)
        self.assertIn("2 => Row::Layout {", named)
        plain = host.split('extern "C" fn m6h_evidence(', 1)[1].split("\n}\n", 1)[0]
        for line in ("13 => { state.sought = state.press; return }", "Row::Located {", "15 => Row::Density {"):
            self.assertIn(line, plain)
        self.assertIn("piece: other & 0xF_FFFF, views: other >> 40, place: (other >> 20) & 0xF_FFFF", plain)

    def test_evidence_of_the_solvers_repair(self):
        host = text(ROOT / "tools/looklab/app/Chrome/Ui/JumbleHost.cs")
        self.assertIn("Evidence(9", host)
        self.assertLess(host.index("Stage.Stage(Repair"), host.index("11u : 0u, Repair.Job"))
        lists = text(ROOT / "tools/looklab/app/Chrome/Ui/JumbleLists.cs").split("class RepairListControl", 1)[1]
        error, content = lists.split("if (list.Rows.Count > 0)", 1)
        self.assertIn("return;", error.split("if (list.Error is string error)", 1)[1])
        self.assertIn("Mismatch != null ? Mismatch", text(ROOT / "tools/looklab/app/Chrome/Model/RepairList.cs"))
        shown = content.split("\n        }", 1)[0]
        self.assertLess(shown.index("AddChild(scroll)"), shown.index("TreeEntered"))
        self.assertIn("Evidence(10", shown)
        self.assertIn("jumble.Evidence = ", text(PROJECT / "Shell.cs"))

    def test_the_shell_routes_physical_keys_in_c600_inputs_chord_form(self):
        # The chord tables are c600_command::keys::chord's since LP4-8; c600-input re-exports them.
        chord = text(ROOT / "rust" / "c600-command" / "src" / "keys" / "chord.rs")
        known = set()
        for name in ("CHARACTER_KEYS", "NAMED_KEYS"):
            block = re.search(rf"const {name}: \[&str; (\d+)\] = \[(.*?)\];", chord, re.S)
            self.assertTrue(block, name)
            codes = re.findall(r'"(\w+)"', block.group(2))
            self.assertEqual(len(codes), int(block.group(1)))
            known.update(codes)
        source = text(PROJECT / "KeyChord.cs")
        named = set(re.findall(r'=> "(\w+)"', source))
        self.assertTrue(named and named <= known, sorted(named - known))
        self.assertIn('return "Key" + (char)value;', source)
        self.assertIn('return "Digit" + (char)value;', source)
        self.assertIn('return "F" + (value - (long)Key.F1 + 1);', source)
        self.assertTrue({f"Key{c}" for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ"} <= known)
        self.assertTrue({f"Digit{d}" for d in range(10)} | {f"F{n}" for n in range(1, 13)} <= known)
        # Modifiers in c600-input's order, the physical key, and the platform's repeat flag.
        self.assertIn('(key.CtrlPressed ? "Ctrl+" : "") + (key.ShiftPressed ? "Shift+" : "") + (key.AltPressed ? '
                      '"Alt+" : "")', source)
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("KeyChord.Code(key.PhysicalKeycode)", shell)
        # P4-02: the facts of a press are taken when the key goes down, before the motion queue can hold it back, and the
        # key is posted with them.
        turn = shell[shell.index("private void Turn(InputEventKey key, long qpc, Magic600.Chrome.PressFacts? saw = null, bool second = false)"):shell.index("private void SendTurn(")]
        self.assertLess(turn.index("library.KeyFacts(_host, out facts)"), turn.index("D02.ShellMotion.TryQueue(input, SendTurn)"))
        self.assertIn("library.KeyPost(_host, chord, key.Echo, arm is not null, arm?.Cap ?? 0, arm?.Item ?? 0, key.Facts, out var ticket)", shell)
        self.assertEqual(shell.count("library.KeyPost("), 1)
        self.assertIn("library.FocusLost(_host);", shell)
        close = shell[shell.index("private void Close()"):shell.index("private void CloseSession()")]
        self.assertLess(close.index("CloseSession();"), close.index("CloseCore();"),
                        "the control runs before the log closes")

    def test_the_surface_uses_every_shell_call_and_no_other(self):
        used = set(re.findall(r'Call\("(sa2_[a-z_]+)"\)', text(PROJECT / "CoreSurface.cs")))
        self.assertEqual(used, set(csharp_list("ShellCalls")))

    def test_the_build_never_launches(self):
        sys.path.insert(0, str(SHELL))
        try:
            import build_shell
        finally:
            sys.path.remove(str(SHELL))
        command = build_shell.build_command()
        self.assertEqual(command[:3], ["dotnet", "build", "Magic600Shell.csproj"])
        self.assertTrue(str(build_shell.BUILD_ROOT).replace("\\", "/").endswith("work/build/c9-shell"))
        source = text(SHELL / "build_shell.py")
        self.assertNotIn("Popen(", source)
        self.assertNotIn("launch_value", source)

    def test_the_bench_stays_out_of_the_program(self):
        sys.path.insert(0, str(SHELL))
        try:
            import build_shell
        finally:
            sys.path.remove(str(SHELL))
        style = build_shell.CHROME / "Ui" / "Style"
        self.assertTrue((style / "Bench").is_dir())
        self.assertEqual(build_shell.leave_out_chrome(str(style), ["Bench", "Forms", "__pycache__"]), ["Bench", "__pycache__"])
        self.assertEqual(build_shell.leave_out_chrome(str(style.parent), ["Bench", "Style"]), [])
        self.assertIn('project / "Chrome", ignore=leave_out_chrome)', text(SHELL / "build_shell.py"))

    def test_a_mismatched_export_list_is_seen(self):
        names = csharp_symbols()
        self.assertNotEqual(names[:-1] + ["sa2_device_state"], rust_symbols())


def shell_module(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return importlib.import_module(name)
    finally:
        sys.path.remove(str(SHELL))


def row_fields(source: str) -> dict[str, list[str]]:
    """The fields each JSON row kind of a C# log writes, in order."""
    return {kind: re.findall(r'json\.Write\w+\("(\w+)"', body)
            for kind, body in re.findall(r'json\.WriteString\("t", "(\w+)"\);(.*?)\}\)', source, re.S)}


class InputEcho(unittest.TestCase):
    """Route B's check B1: the echo's log is a file of its own that the E2 timer never reads."""

    def test_the_input_log_is_a_file_of_its_own(self):
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "c9"))
        try:
            import key_to_frame
        finally:
            sys.path.pop(0)
        log = text(PROJECT / "InputLog.cs")
        self.assertIn('public const string Format = "magic600-c9-shell-input-v1";', log)
        self.assertIn('public const string FileName = "input.jsonl";', log)
        self.assertNotEqual("input.jsonl", key_to_frame.EVENTS)
        written = row_fields(log)
        self.assertEqual(written["press"], ["seq", "qpc", "keycode", "label"])
        self.assertEqual(written["click"], ["seq", "qpc", "button", "x", "y"])
        self.assertEqual(written["run"], ["format", "run_id", "build_identity", "qpc_frequency", "synthetic",
                                          "foreground_throughout", "process_id", "presses", "clicks"])
        self.assertFalse(set(written) & set(key_to_frame.FIELDS), "no row kind of the E2 log")

    def test_the_shell_echoes_only_when_asked(self):
        shell = text(PROJECT / "Shell.cs")
        self.assertIn('GetEnvironmentVariable("M600_INPUT_ECHO") == "1"', text(PROJECT / "InputLog.cs"))
        self.assertIn("if (InputLog.Requested())", shell)
        self.assertIn("public override void _Input(InputEvent @event)", shell)
        self.assertIn("InputEventKey { Pressed: true, Echo: false }", shell, "a held key's repeats are not presses")
        self.assertIn("MouseButton.WheelUp", shell, "the wheel is not a click")
        # A core that does not open closes the core's parts only; the echo stays.
        ready = shell[shell.index("public override void _Ready()"):shell.index("private void Open(")]
        self.assertIn("CloseCore();", ready)
        self.assertNotIn("Close();", ready.replace("CloseCore();", ""))


class ProductBuild(unittest.TestCase):
    """build_product.py's record and verify, and launch.py, over a fake build; nothing is built or started."""

    def setUp(self):
        self.build_product = shell_module("build_product")
        self.launch = shell_module("launch")
        self.temp = fixture_folder(self, "c9-product-")
        self.build = self.temp / "20261118T000000Z"
        files = {"native/sa2_interop.dll": b"core", "native/draw_vs.dxil": b"vs", "native/build.ninja": b"rules",
                 "host/c600_shell_host.dll": b"host", "lx4/c600_shell_lx4.dll": b"lx4",
                 "editor/c600_shell_editor.dll": b"editor",
                 f"shell/project/{self.build_product.build_shell.ASSEMBLY}": b"asm",
                 "shell/project/Main.tscn": b"scene", "shell/project/obj/Generated.cs": b"generated",
                 "assets/manifest.json": b"{}", "menu/wj-I_a.json": b"{}", "runtime/c600-runtime.exe": b"runtime",
                 "session-fixture/fixture.json": b"{}", "session-fixture/session/lock": b"",
                 "session-fixture/session/journal": b"journal",
                 "session-fixture-jumble-on/fixture.json": b"{}", "session-fixture-jumble-on/session/lock": b"",
                 "session-fixture-jumble-on/session/journal": b"jumbled journal"}
        for name, data in files.items():
            (self.build / name).parent.mkdir(parents=True, exist_ok=True)
            (self.build / name).write_bytes(data)
        self.godot = self.temp / "godot" / self.build_product.prepare_host.GODOT_EXE
        self.godot.parent.mkdir()
        self.godot.write_bytes(b"godot")
        (self.build / self.build_product.KERNEL_LIST).write_text(
            json.dumps(self.build_product.kernel_list(self.build)), encoding="utf-8")
        record = self.build_product.record(self.build, self.godot, "0" * 40, False)
        (self.build / "product.json").write_text(json.dumps(record), encoding="utf-8")
        # LX-4's fixture folder as c600-lx4 --out writes it; the launcher reads only its manifest.
        self.fixtures = self.temp / "lx4-fixtures"
        self.fixtures.mkdir()
        (self.fixtures / "MANIFEST.json").write_bytes(b'{"format": "lx4 fixtures"}')
        (self.fixtures / "EDITS.json").write_bytes(b"{}")
        self.lx4 = ["--lx4", "--lx4-fixtures", str(self.fixtures)]

    def test_a_build_verifies_and_names_every_part_it_loads(self):
        product = self.build_product.verify(self.build)
        self.assertEqual(set(product["parts"]), {"core:sa2_interop.dll", "core:draw_vs.dxil", "host:c600_shell_host.dll",
                                                 "lx4:c600_shell_lx4.dll", "editor:c600_shell_editor.dll",
                                                 "shell:assembly", "shell:Main.tscn", "assets:manifest.json",
                                                 "menu:wj-I_a.json", "kernel:kernel.json",
                                                 "runtime:c600-runtime.exe", "fixture:fixture.json",
                                                 "fixture:session/lock", "fixture:session/journal",
                                                 "fixture-jumble-on:fixture.json", "fixture-jumble-on:session/lock",
                                                 "fixture-jumble-on:session/journal"})
        self.assertTrue(product["identity"].startswith("c9-product-"))
        self.assertTrue(all(not Path(part["path"]).is_absolute() for part in product["parts"].values()))

    def test_the_kernel_list_matches_an_independent_inventory_and_refuses_omitted_libraries(self):
        listed = json.loads((self.build / self.build_product.KERNEL_LIST).read_text(encoding="utf-8"))
        expected = {
            ("engine", "native/sa2_interop.dll"),
            ("engine", "native/draw_vs.dxil"),
            ("host libraries", "host/c600_shell_host.dll"),
            ("host libraries", "lx4/c600_shell_lx4.dll"),
            ("host libraries", "editor/c600_shell_editor.dll"),
            ("language runtime", "runtime/c600-runtime.exe"),
            ("model files", "assets/manifest.json"),
            ("twist menu", "menu/wj-I_a.json"),
        }
        self.assertEqual({(entry["part"], entry["path"]) for entry in listed["files"]}, expected)
        # Mutating classification to omit editor or lx4 must fail kernel_list and verify independently.
        original = self.build_product.kernel_part
        for omitted_prefix in ("editor:", "lx4:"):
            with self.subTest(omitted_prefix=omitted_prefix):
                def narrowed(name, _orig=original, _omit=omitted_prefix):
                    return None if name.startswith(_omit) else _orig(name)
                with unittest.mock.patch.object(self.build_product, "kernel_part", side_effect=narrowed):
                    with self.assertRaises(self.build_product.ProductError):
                        self.build_product.kernel_list(self.build)

    def test_the_pinned_compiler_goes_beside_the_core_and_no_other_does(self):
        product, native = self.build_product, self.build / "native"
        lock = json.loads(text(ROOT / "tools" / "toolchain.lock.json"))
        dxc = next(tool for tool in lock["tools"] if tool["id"] == "dxc")
        self.assertEqual(dxc["dest"], product.COMPILER_FOLDER)
        folder = self.build.parent / "dxc-release"
        with unittest.mock.patch.dict(os.environ, {product.COMPILER_ENV: str(folder)}):
            self.assertFalse(product.copy_compiler(native))
            self.assertEqual([p.name for p in native.iterdir() if p.name.startswith("dx")], [])
            (folder / "bin" / "x64").mkdir(parents=True)
            for name in product.COMPILER:
                (folder / "bin" / "x64" / name).write_bytes(name.encode())
            for name in product.COMPILER_LICENCES:
                (folder / name).write_text(name, encoding="utf-8")
            with self.assertRaisesRegex(product.ProductError, "not the pinned shader compiler"):
                product.copy_compiler(native)
            made = {name: hashlib.sha256(name.encode()).hexdigest() for name in product.COMPILER}
            with unittest.mock.patch.object(product, "COMPILER", made):
                self.assertTrue(product.copy_compiler(native))
        self.assertEqual({p.name for p in native.iterdir() if p.name.startswith("dx")},
                         set(product.COMPILER) | {"dxc-" + name for name in product.COMPILER_LICENCES})
        parts = product.part_paths(self.build)
        self.assertEqual({name for name in parts if name.startswith("compiler:")},
                         {"compiler:" + name for name in product.COMPILER})
        listed = {row["path"]: row["part"] for row in product.kernel_list(self.build)["files"]}
        self.assertEqual({listed["native/" + name] for name in product.COMPILER}, {"engine"})

    def test_the_faces_go_with_the_program_without_the_icon_font_and_none_may_be_missing(self):
        product, source = self.build_product, self.build.parent / "packages"
        names = product.font_files()
        # The signs are drawn from styles/<id>/icons.json: no font with signs is in the program.
        self.assertEqual([name for name in names if "lucide" in name or not name.endswith(".woff2")], [])
        self.assertGreater(len(names), 4)
        regular = names[0]
        for name in names:
            (source / name).parent.mkdir(parents=True, exist_ok=True)
            (source / name).write_bytes(name.encode())
        fonts = self.build / product.FONTS
        with self.assertRaisesRegex(product.ProductError, "has no licence beside it"):
            product.copy_fonts(fonts, [source])
        lock = json.loads(text(ROOT / "tools" / "toolchain.lock.json"))
        installed = {tool["id"]: tool for tool in lock["tools"]}
        for package in {name.split("/node_modules/")[0] for name in names}:
            self.assertEqual(installed[package]["prefix"], "tools/node/" + package)
        for name in names:
            package, inner = name.split("/node_modules/")
            folder = source / package / "node_modules" / Path(*inner.split("/")[:2 if inner.startswith("@") else 1])
            (folder / "LICENSE").write_text(package, encoding="utf-8")
        self.assertEqual(product.copy_fonts(fonts, [source]), len(names) + len({name.split("/node_modules/")[0] for name in names}))
        # The shell looks for tools/node in every folder above its design data.
        above = (self.build / product.PROJECT / "design").parents
        self.assertTrue(any((folder / "tools" / "node" / regular).is_file() for folder in above))
        parts = {name for name in product.part_paths(self.build) if name.startswith("fonts:")}
        self.assertLessEqual({"fonts:" + name for name in names}, parts)
        (source / regular).unlink()
        with self.assertRaisesRegex(product.ProductError, "bootstrap.py install " + regular.split("/node_modules/")[0]):
            product.copy_fonts(fonts, [source])

    def test_the_host_build_sets_product_mode(self):
        self.assertEqual(self.build_product.host_env({})["M600_PRODUCT_BUILD"], "1")
        source = text(SHELL / "build_product.py")
        self.assertIn("host_env(env)", source)

    def test_fixture_executable_is_built_apart_in_dev_mode_and_steps_run_in_order(self):
        self.assertIn("--lib", self.build_product.host_command())
        fb = self.build_product.fixture_build_command()
        self.assertIn("--target-dir", fb)
        self.assertIn("--bin", fb)
        self.assertIn("c600-shell-session-fixture", fb)
        self.assertNotIn("M600_PRODUCT_BUILD", self.build_product.fixture_env({"M600_PRODUCT_BUILD": "1"}))
        rec = self.build_product.record(self.build, self.godot, "0" * 40, False)
        self.assertIn("M600_PRODUCT_BUILD=1", rec["commands"]["host"])
        self.assertIn("--lib", rec["commands"]["host"])
        self.assertIn("fixture_builder", rec["commands"])
        self.assertIn("--target-dir", rec["commands"]["fixture_builder"])
        self.assertNotEqual(Path(self.build_product.fixture_command(self.build)[0]).parent,
                            self.build_product.BRIDGE / "target" / "release")

        # Exercise build() with mocked subprocess/copy calls to verify exact step order and environments.
        steps: list[tuple[str, str | None]] = []
        fake_root = self.temp / "build-order-out"
        fake_bridge = self.temp / "fake-bridge"
        fake_rust = self.temp / "fake-rust"
        fake_fixture_target = fake_bridge / "target" / "fixture-builder"
        (fake_bridge / "target" / "release").mkdir(parents=True)
        (fake_rust / "target" / "release").mkdir(parents=True)

        def fake_run_logged(cmd, cwd, env, timeout, log_prefix):
            name = Path(log_prefix).name
            steps.append((name, env.get("M600_PRODUCT_BUILD")))
            if name == "core":
                native = Path(cmd[-1])
                (native / "sa2_interop.dll").write_bytes(b"core")
                (native / "draw_vs.dxil").write_bytes(b"vs")
            elif name == "host":
                self.assertIn("--lib", cmd)
                (fake_bridge / "target" / "release" / "c600_shell_host.dll").write_bytes(b"host")
            elif name == "lx4":
                (fake_bridge / "target" / "release" / "c600_shell_lx4.dll").write_bytes(b"lx4")
            elif name == "editor":
                (fake_bridge / "target" / "release" / "c600_shell_editor.dll").write_bytes(b"editor")
            elif name == "runtime":
                (fake_rust / "target" / "release" / "c600-runtime.exe").write_bytes(b"runtime")
            elif name == "fixture-builder":
                self.assertIn("--bin", cmd)
                self.assertIn("c600-shell-session-fixture", cmd)
                self.assertIn(str(fake_fixture_target), cmd)
                (fake_fixture_target / "release").mkdir(parents=True, exist_ok=True)
                (fake_fixture_target / "release" / "c600-shell-session-fixture.exe").write_bytes(b"dev-fixture")
                self.assertIn("c600-k2-lessons", cmd)
            elif name == "lessons":
                self.assertEqual(cmd[0], str(fake_fixture_target / "release" / "c600-k2-lessons.exe"))
                flags = dict(zip(cmd[1::2], cmd[2::2]))
                self.assertEqual(Path(flags.pop("--assets")).name, "assets")
                self.assertTrue(Path(flags.pop("--menu")).is_file(), "the menu is staged before the starts are made")
                starts = Path(flags.pop("--out"))
                self.assertEqual((flags, starts.parts[-4:]), ({}, ("shell", "project", "learn", "practice")))
                (starts / "lv1").mkdir(parents=True)
                (starts / "lv1" / "fixture.json").write_bytes(b"{}")
            elif name in ("fixture", "fixture-jumble-on"):
                self.assertEqual(Path(cmd[0]), fake_fixture_target / "release" / "c600-shell-session-fixture.exe")
                out_dir = Path(cmd[cmd.index("--out") + 1])
                (out_dir / "session").mkdir(parents=True, exist_ok=True)
                (out_dir / "fixture.json").write_bytes(b"{}")
                (out_dir / "session" / "lock").write_bytes(b"")
                (out_dir / "session" / "journal").write_bytes(b"j")

        def fake_build_shell(_exe, shell_dir):
            steps.append(("shell", None))
            proj = Path(shell_dir) / "project"
            asm = proj / self.build_product.build_shell.ASSEMBLY
            asm.parent.mkdir(parents=True, exist_ok=True)
            asm.write_bytes(b"asm")
            (proj / "Main.tscn").write_bytes(b"scene")

        def fake_copy_assets(target):
            steps.append(("assets", None))
            target.mkdir(parents=True, exist_ok=True)
            (target / "manifest.json").write_bytes(b"{}")
            return 1

        def fake_copy_menu(target):
            steps.append(("menu", None))
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(b"{}")

        def fake_copy_fonts(target):
            steps.append(("fonts", None))
            target.mkdir(parents=True, exist_ok=True)
            (target / "icons.woff2").write_bytes(b"icons")
            return 1

        def fake_check_starts(learn):
            steps.append(("check_starts", None))
            self.assertTrue((learn / "practice" / "lv1" / "fixture.json").is_file())
            return 1

        real_write_new = self.build_product.prepare_host.write_new

        def fake_write_new(path, data):
            steps.append((Path(path).name, None))
            return real_write_new(path, data)

        with unittest.mock.patch.object(self.build_product, "BUILD_ROOT", fake_root), \
             unittest.mock.patch.object(self.build_product, "BRIDGE", fake_bridge), \
             unittest.mock.patch.object(self.build_product, "FIXTURE_TARGET", fake_fixture_target), \
             unittest.mock.patch.object(self.build_product, "RUST", fake_rust), \
             unittest.mock.patch.object(self.build_product.prepare_host, "locate_without_launch",
                                        return_value=(self.godot, "4.7.2")), \
             unittest.mock.patch.object(self.build_product.prepare_host, "git",
                                        side_effect=lambda *a: "0" * 40 if a[0] == "rev-parse" else ""), \
             unittest.mock.patch.object(self.build_product.prepare_host, "run_logged", side_effect=fake_run_logged), \
             unittest.mock.patch.object(self.build_product.prepare_host, "write_new", side_effect=fake_write_new), \
             unittest.mock.patch.object(self.build_product.build_shell, "build", side_effect=fake_build_shell), \
             unittest.mock.patch.object(self.build_product.build_shell, "check_starts", side_effect=fake_check_starts), \
             unittest.mock.patch.object(self.build_product, "copy_assets", side_effect=fake_copy_assets), \
             unittest.mock.patch.object(self.build_product, "copy_menu", side_effect=fake_copy_menu), \
             unittest.mock.patch.object(self.build_product, "copy_fonts", side_effect=fake_copy_fonts), \
             unittest.mock.patch.dict(self.build_product.os.environ, {"M600_PRODUCT_BUILD": "1"}):
            out = self.build_product.build(str(self.godot))

        self.assertEqual(
            steps,
            [
                ("fonts", None),
                ("core", None),
                ("host", "1"),
                ("lx4", None),
                ("editor", None),
                ("runtime", None),
                ("shell", None),
                ("assets", None),
                ("menu", None),
                ("fixture-builder", None),
                ("lessons", None),
                ("check_starts", None),
                ("fixture", None),
                ("fixture-jumble-on", None),
                ("kernel.json", None),
                ("product.json", None),
            ],
        )
        # Neither the fixture executable nor the maker of the lessons' starts is part of the product or the kernel list,
        # and a start that is changed or added after the build is refused like any other part.
        product = self.build_product.verify(out)
        self.assertIn("shell:learn/practice/lv1/fixture.json", product["parts"])
        self.assertFalse(any("k2-lessons" in p["path"] for p in product["parts"].values()))
        self.assertFalse(any("fixture.exe" in p["path"] for p in product["parts"].values()))
        listed = json.loads((out / self.build_product.KERNEL_LIST).read_text(encoding="utf-8"))
        self.assertFalse(any("fixture.exe" in e["path"] for e in listed["files"]))

    def test_a_changed_or_added_part_is_refused(self):
        host = self.build / "host" / "c600_shell_host.dll"
        host.write_bytes(b"other host")
        with self.assertRaises(self.build_product.ProductError):
            self.build_product.verify(self.build)
        host.write_bytes(b"host")
        self.build_product.verify(self.build)
        # The kernel's own list is held to the files even when product.json was written over the wrong list.
        listed = self.build / self.build_product.KERNEL_LIST
        whole = listed.read_bytes()
        wrong = json.loads(whole)
        wrong["files"][0]["sha256"] = "0" * 64
        listed.write_text(json.dumps(wrong), encoding="utf-8")
        product = self.build / "product.json"
        recorded = product.read_bytes()
        product.write_text(json.dumps(self.build_product.record(self.build, self.godot, "0" * 40, False)),
                           encoding="utf-8")
        with self.assertRaisesRegex(self.build_product.ProductError, "kernel zone"):
            self.build_product.verify(self.build)
        listed.write_bytes(whole)
        product.write_bytes(recorded)
        self.build_product.verify(self.build)
        (self.build / "shell" / "project" / "Extra.cs").write_bytes(b"extra")
        with self.assertRaises(self.build_product.ProductError):
            self.build_product.verify(self.build)

    def test_a_build_without_a_fixture_session_is_refused(self):
        for folder in ("session-fixture", "session-fixture-jumble-on"):
            with self.subTest(folder=folder):
                session = self.build / folder / "session"
                moved = self.temp / "moved"
                shutil.move(session, moved)
                with self.assertRaises(self.build_product.ProductError):
                    self.build_product.record(self.build, self.godot, "0" * 40, False)
                with self.assertRaises(self.build_product.ProductError):
                    self.build_product.verify(self.build)
                shutil.move(moved, session)
                self.build_product.verify(self.build)

    def test_the_build_writes_its_fixture_with_its_own_model_menu_and_runtime(self):
        # One fixture per puzzle the shell names, each in its own folder.
        self.assertEqual(tuple(self.build_product.FIXTURES), self.launch.PUZZLES)
        for puzzle, folder in (("jumble-off", "session-fixture"), ("jumble-on", "session-fixture-jumble-on")):
            command = self.build_product.fixture_command(self.build, puzzle)
            self.assertEqual(Path(command[0]).name, "c600-shell-session-fixture.exe")
            flags = dict(zip(command[1::2], command[2::2]))
            self.assertEqual(flags, {"--assets": str(self.build / "assets"),
                                     "--menu": str(self.build / "menu" / "wj-I_a.json"),
                                     "--out": str(self.build / folder), "--puzzle": puzzle,
                                     "--runtime": str(self.build / "runtime" / "c600-runtime.exe")})
            self.assertEqual(self.build_product.fixture_record(puzzle), folder + "/fixture.json")
            self.assertEqual(self.build_product.fixture_session(puzzle), folder + "/session")
        self.assertEqual(self.build_product.fixture_command(self.build),
                         self.build_product.fixture_command(self.build, "jumble-off"))
        self.assertEqual(self.build_product.runtime_command()[:6],
                         ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path"])
        self.assertEqual(self.build_product.runtime_command()[-2:], ["-p", "c600-runtime"])
        main = text(ROOT / "renderer" / "bridge" / "host" / "src" / "bin" / "c600-shell-session-fixture.rs")
        for flag in flags:
            self.assertIn(f'"{flag}" =>', main)

    def test_the_twist_menu_is_a_tracked_menu_record(self):
        source = ROOT / self.build_product.MENU_SOURCE
        self.assertIn("menu", json.loads(source.read_text(encoding="utf-8")))
        self.assertEqual(Path(self.build_product.MENU).name, source.name)

    def test_the_identity_follows_every_digest_and_no_order(self):
        identity = self.build_product.identity
        digests = {"a": "1" * 64, "b": "2" * 64}
        self.assertEqual(identity(digests), identity(dict(reversed(list(digests.items())))))
        self.assertNotEqual(identity(digests), identity({**digests, "b": "3" * 64}))

    def test_the_build_never_launches(self):
        for command, package in ((self.build_product.host_command(), "c600-shell-host"),
                                 (self.build_product.lx4_command(), "c600-shell-lx4"),
                                 (self.build_product.editor_command(), "c600-shell-editor")):
            self.assertEqual(command[:6], ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path"])
            self.assertEqual(command[-2:], ["-p", package])
        # The libraries the build copies are the ones that LX-4's crate and the editor's crate build, both members of
        # the bridge's workspace.
        for folder, package, dll, constant in (("lx4", "c600-shell-lx4", "lx4/c600_shell_lx4.dll", "LX4_DLL"),
                                               ("editor", "c600-shell-editor", "editor/c600_shell_editor.dll",
                                                "EDITOR_DLL")):
            manifest = text(ROOT / "renderer" / "bridge" / folder / "Cargo.toml")
            self.assertIn(f'name = "{package}"', manifest)
            self.assertIn('"cdylib"', manifest)
            self.assertEqual(getattr(self.build_product, constant), dll)
            self.assertIn(f'"{folder}"', text(ROOT / "renderer" / "bridge" / "Cargo.toml"))
        self.assertTrue(str(self.build_product.BUILD_ROOT).replace("\\", "/").endswith("work/build/c9-product"))
        source = text(SHELL / "build_product.py")
        self.assertNotIn("--path", source)
        self.assertNotIn("launch_value", source)

    def test_a_dry_run_creates_and_starts_nothing(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a dry run started a process")
        child = self.temp / "c600-lx2-child.exe"
        child.write_bytes(b"injection child")
        lx2 = ["--lx2-injection", str(child)]
        for flags in ([], ["--echo"], self.lx4, ["--puzzle", "jumble-off", *self.lx4, "--echo"], ["--cold-start"], lx2,
                      [*self.lx4, *lx2], ["--editor"], ["--frame"], ["--frame", "--editor"], ["--frame", "--sample"]):
            lines = []
            out = self.temp / "run"
            code = self.launch.main(["--out", str(out), "--build", str(self.build), "--dry-run", *flags],
                                    popen=refuse, out_stream=lines.append)
            self.assertEqual(code, 0, lines)
            self.assertFalse(out.exists())
            names = {line.split("=", 1)[0][len("env: "):] for line in lines if line.startswith("env: ")}
            expected = ({"M600_CORE_DLL", "M600_HOST_DLL", "M600_ASSETS", "M600_EVENTS_DIR", "M600_BUILD_IDENTITY",
                         "M600_RUN_ID", "M600_SESSION_DIR", "M600_TWIST_MENU", "M600_PUZZLE", "M600_SESSION_FIXTURE",
                         "M600_RUNTIME", "M600_MEASURED"}
                        | ({"M600_INPUT_ECHO"} if "--echo" in flags else set())
                        | ({"M600_LX4", "M600_LX4_DLL", "M600_LX4_FIXTURES"} if "--lx4" in flags else set())
                        | ({"M600_LX2"} if "--lx2-injection" in flags else set())
                        | ({"M600_EDITOR"} if "--editor" in flags else set())
                        | ({"M600_EDITOR_DLL"} if {"--editor", "--frame"} & set(flags) else set())
                        | ({"M600_CHROME"} if "--frame" in flags else set())
                        | ({"M600_SAMPLE"} if "--sample" in flags else set())
                        | ({"M600_EXIT_AT_FIRST_FRAME"} if "--cold-start" in flags else set()))
            self.assertEqual(names, expected)
            self.assertIn("env: M600_PUZZLE=jumble-off", lines)
            if "M600_EDITOR_DLL" in expected:
                self.assertIn(f"env: M600_EDITOR_DLL={self.build.resolve() / 'editor' / 'c600_shell_editor.dll'}",
                              lines)
            if "--lx2-injection" in flags:
                self.assertIn(f"env: M600_RUNTIME={child.resolve()}", lines)
                digest = hashlib.sha256(b"injection child").hexdigest()
                self.assertTrue(any(digest in line and "c600-lx2-child.exe" in line for line in lines), lines)

    def test_lx2_injection_is_refused_with_a_cold_start_or_without_its_file(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        child = self.temp / "c600-lx2-child.exe"
        child.write_bytes(b"injection child")
        for flags, says in ((["--lx2-injection", str(child), "--cold-start"], "--cold-start measures"),
                            (["--lx2-injection", str(self.temp / "missing.exe")], "no file missing.exe")):
            lines = []
            out = self.temp / "run"
            code = self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=refuse,
                                    out_stream=lines.append)
            self.assertEqual(code, 2)
            self.assertFalse(out.exists())
            self.assertIn(says, lines[-1])
            self.assertNotIn(str(self.temp), lines[-1])

    def test_lx4_is_refused_without_its_fixtures_and_hands_the_module_what_it_loads(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        empty = self.temp / "empty"
        empty.mkdir()
        for flags, says in ((["--lx4"], "go together"), (["--lx4-fixtures", str(self.fixtures)], "go together"),
                            (["--lx4", "--lx4-fixtures", str(empty)], "no MANIFEST.json"),
                            (["--lx4", "--lx4-fixtures", str(self.temp / "missing")], "no MANIFEST.json")):
            with self.subTest(flags=flags[:2]):
                lines = []
                out = self.temp / "run"
                code = self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=refuse,
                                        out_stream=lines.append)
                self.assertEqual(code, 2)
                self.assertFalse(out.exists())
                self.assertIn(says, lines[-1])
                self.assertNotIn(str(self.temp), lines[-1])
        # The variables are the ones the shell's module requires.
        module = text(PROJECT / "Lx4" / "Lx4Module.cs")
        for name in ("M600_LX4_DLL", "M600_LX4_FIXTURES"):
            self.assertIn(f'Required("{name}")', module)
            self.assertIn(name, self.launch.SHELL_VARIABLES)
        self.assertIn('GetEnvironmentVariable("M600_LX4") == "1"', text(PROJECT / "Shell.cs"))

    def test_an_lx2_launch_runs_the_child_and_records_its_digest_and_no_path(self):
        started = {}

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(arguments=arguments, cwd=cwd, env=env)
            return Process()
        child = self.temp / "c600-lx2-child.exe"
        child.write_bytes(b"injection child")
        out = self.temp / "run"
        machine = FakeMachine()
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--run-id", "r2", *self.lx4,
                                 "--lx2-injection", str(child)], popen=popen, out_stream=lambda line: None,
                                machine=machine, state=self.temp / "last-exit.json")
        self.assertEqual(code, 0)
        env = started["env"]
        self.assertEqual(env["M600_RUNTIME"], str(child.resolve()))
        self.assertEqual((env["M600_LX2"], env["M600_LX4"]), ("1", "1"))
        # LX-4's library from the verified build and the fixture folder, both resolved like --build.
        self.assertEqual(env["M600_LX4_DLL"], str(self.build.resolve() / "lx4" / "c600_shell_lx4.dll"))
        self.assertEqual(env["M600_LX4_FIXTURES"], str(self.fixtures.resolve()))
        record = json.loads((out / "launch.json").read_text(encoding="utf-8"))
        self.assertEqual(record["lx2_injection"],
                         {"name": "c600-lx2-child.exe", "sha256": hashlib.sha256(b"injection child").hexdigest()})
        self.assertTrue(record["lx4"])
        self.assertEqual(record["lx4_fixtures"],
                         {"manifest_sha256": hashlib.sha256(b'{"format": "lx4 fixtures"}').hexdigest()})
        for temp in {str(self.temp), str(self.temp.resolve())}:
            self.assertNotIn(temp, json.dumps(record))
            self.assertNotIn(temp.replace("\\", "/"), json.dumps(record))
        # A launch without the flag records null and keeps the build's runtime.
        self.assertIsNone(json.loads((self.run_plain() / "launch.json").read_text(encoding="utf-8"))["lx2_injection"])

    def run_plain(self) -> Path:
        class Process:
            def wait(self):
                return 0
        out = self.temp / "plain"
        self.assertEqual(self.launch.main(["--out", str(out), "--build", str(self.build), "--run-id", "r3"],
                                          popen=lambda arguments, cwd, env: Process(), out_stream=lambda line: None,
                                          machine=FakeMachine(), state=self.temp / "last-exit.json"), 0)
        return out

    def test_jumble_on_launches_on_its_own_fixture(self):
        started = {}

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(env=env)
            return Process()
        out = self.temp / "run"
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--run-id", "r4", "--puzzle",
                                 "jumble-on"], popen=popen, out_stream=lambda line: None, machine=FakeMachine(),
                                state=self.temp / "last-exit.json")
        self.assertEqual(code, 0)
        self.assertEqual(started["env"]["M600_PUZZLE"], "jumble-on")
        # main() resolves --build (a runner's temp folder may be an 8.3 short name).
        self.assertEqual(started["env"]["M600_SESSION_FIXTURE"],
                         str(self.build.resolve() / "session-fixture-jumble-on" / "fixture.json"))
        self.assertEqual((out / "session" / "journal").read_bytes(), b"jumbled journal")
        self.assertEqual(json.loads((out / "launch.json").read_text(encoding="utf-8"))["puzzle"], "jumble-on")
        # The launcher and the shell name the same puzzles, and both refuse every other one.
        log = text(PROJECT / "EventLog.cs")
        puzzles = re.search(r"public static readonly string\[\] Puzzles = \{ (.*?) \};", log)
        self.assertTrue(puzzles)
        self.assertEqual(tuple(re.findall(r'"([a-z-]+)"', puzzles.group(1))), self.launch.PUZZLES)
        self.assertFalse(hasattr(self.launch, "RUNNABLE_PUZZLES"), "every puzzle the launcher names runs")
        # The shell runs Jumble on only with a session, whose host opens the jumbled puzzle (LX-4's jumble-on half);
        # every launch passes one.
        shell = text(PROJECT / "Shell.cs")
        self.assertNotIn("does not run {puzzle} yet", shell)
        self.assertIn('$"the shell runs {puzzle} only with a session (M600_SESSION_DIR and M600_TWIST_MENU)");',
                      shell)

    def test_a_used_run_folder_or_a_changed_build_is_refused(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        used = self.temp / "used"
        used.mkdir()
        self.assertEqual(self.launch.main(["--out", str(used), "--build", str(self.build)], popen=refuse,
                                          out_stream=lambda line: None), 2)
        (self.build / "native" / "draw_vs.dxil").write_bytes(b"other shader")
        self.assertEqual(self.launch.main(["--out", str(self.temp / "fresh"), "--build", str(self.build)],
                                          popen=refuse, out_stream=lambda line: None), 2)
        self.assertFalse((self.temp / "fresh").exists())

    def test_a_launch_starts_godot_on_the_build_and_records_no_private_path(self):
        started = {}

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(arguments=arguments, cwd=cwd, env=env)
            return Process()
        out = self.temp / "run"
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--run-id", "r1"], popen=popen,
                                out_stream=lambda line: None, machine=FakeMachine(), state=self.temp / "last-exit.json")
        self.assertEqual(code, 0)
        product = self.build_product.verify(self.build)
        arguments, env = started["arguments"], started["env"]
        self.assertEqual(Path(arguments[0]).name, self.build_product.prepare_host.GODOT_EXE)
        # The launcher resolves --build; on Windows the temporary folder may be an 8.3 short path.
        build = self.build.resolve()
        self.assertEqual(arguments[arguments.index("--path") + 1], str(build / "shell" / "project"))
        self.assertEqual(env["M600_BUILD_IDENTITY"], product["identity"])
        self.assertEqual(env["M600_ASSETS"], str(build / "assets"))
        self.assertEqual(env["M600_EVENTS_DIR"], str(out.resolve()))
        self.assertEqual(env["M600_RUN_ID"], "r1")
        self.assertEqual(env["M600_SESSION_DIR"], str(out.resolve() / "session"))
        self.assertEqual(env["M600_TWIST_MENU"], str(build / "menu" / "wj-I_a.json"))
        self.assertEqual(env["M600_SESSION_FIXTURE"], str(build / "session-fixture" / "fixture.json"))
        self.assertEqual(env["M600_RUNTIME"], str(build / "runtime" / "c600-runtime.exe"))
        self.assertNotIn("M600_INPUT_ECHO", env)
        for name in ("M600_LX4", "M600_LX4_DLL", "M600_LX4_FIXTURES", "M600_EDITOR", "M600_EDITOR_DLL"):
            self.assertNotIn(name, env)
        self.assertNotIn("M600_EXIT_AT_FIRST_FRAME", env)
        self.assertEqual(env["M600_PUZZLE"], "jumble-off")
        # The run's session is a fresh copy of the fixture's, its lock file included.
        self.assertEqual((out / "session" / "journal").read_bytes(), b"journal")
        self.assertTrue((out / "session" / "lock").is_file())
        record = json.loads((out / "launch.json").read_text(encoding="utf-8"))
        self.assertEqual((record["format"], record["build_identity"], record["exit_code"], record["echo"],
                          record["puzzle"], record["lx4"], record["lx4_fixtures"], record["cold_start"]),
                         ("magic600-c9-launch-v1", product["identity"], 0, False, "jumble-off", False, None, False))
        self.assertIs(record["editor"], False)
        rows = [json.loads(line) for line in (out / "startup.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([row["t"] for row in rows], ["run", "process_start"])
        for temp in {str(self.temp), str(self.temp.resolve())}:
            self.assertNotIn(temp, json.dumps(record))
            self.assertNotIn(temp.replace("\\", "/"), json.dumps(record))

    def test_inherited_shell_variables_are_dropped(self):
        product = self.build_product.verify(self.build)
        env = self.launch.environment(product, self.build, self.temp / "run", "r1", False,
                                      base={"M600_INPUT_ECHO": "1", "m600_core_dll": "elsewhere", "PATH": "p",
                                            "M600_LX4": "1", "m600_puzzle": "jumble-on", "M600_LX2": "1",
                                            "C600_LX2_CEILING": "1", "c600_lx2_fault": "kill",
                                            "M600_LX4_DLL": "elsewhere", "m600_lx4_fixtures": "elsewhere",
                                            "M600_EDITOR": "1", "m600_editor_dll": "elsewhere"})
        for dropped in ("M600_LX2", "C600_LX2_CEILING", "c600_lx2_fault", "M600_LX4_DLL", "m600_lx4_fixtures",
                        "M600_EDITOR", "m600_editor_dll"):
            self.assertNotIn(dropped, env)
        self.assertNotIn("M600_INPUT_ECHO", env)
        self.assertNotIn("M600_LX4", env)
        self.assertNotIn("m600_puzzle", env)
        self.assertEqual(env["M600_PUZZLE"], "jumble-off")
        self.assertEqual(env["M600_SESSION_FIXTURE"], str(self.build / "session-fixture" / "fixture.json"))
        # With Jumble on the host reopens the jumbled fixture: a fixture opens only as its own puzzle.
        jumbled = self.launch.environment(product, self.build, self.temp / "run", "r1", False, base={},
                                          puzzle="jumble-on")
        self.assertEqual(jumbled["M600_PUZZLE"], "jumble-on")
        self.assertEqual(jumbled["M600_SESSION_FIXTURE"],
                         str(self.build / "session-fixture-jumble-on" / "fixture.json"))
        self.assertNotIn("m600_core_dll", env)
        self.assertEqual(env["PATH"], "p")
        self.assertEqual(env["M600_CORE_DLL"], str(self.build / "native" / "sa2_interop.dll"))


class FakeMachine:
    """A machine whose clocks the test sets: the counter at 10 MHz, the wall clock and the boot's tick count."""

    def __init__(self, wall=1_000_000.0, ticks_ms=5_000_000, images=()):
        self.now_wall, self.now_ticks, self.counter, self.images, self.slept = wall, ticks_ms, 1_000_000_000, images, []

    def qpc(self):
        self.counter += 1
        return self.counter

    def qpc_frequency(self):
        return 10_000_000

    def ticks_ms(self):
        return self.now_ticks

    def wall(self):
        return self.now_wall

    def sleep(self, seconds):
        self.slept.append(seconds)
        self.now_wall += seconds
        self.now_ticks += int(seconds * 1000)

    def process_images(self):
        if isinstance(self.images, Exception):
            raise self.images
        return list(self.images)

    def foreground(self):
        return 4242


class ColdStart(unittest.TestCase):
    """Charter E3's launch: the pause, the cold flags and the sealed startup log that cold_start.py reads."""

    setUp = ProductBuild.setUp

    def cold_start_tool(self):
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "c9"))
        try:
            return importlib.import_module("cold_start")
        finally:
            sys.path.remove(str(ROOT / "tools" / "perf" / "c9"))

    def launch_once(self, machine, state, name, shell_rows=None, flags=("--cold-start",)):
        started = {}

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(env=env, qpc=machine.counter)
            events = Path(env["M600_EVENTS_DIR"])
            if shell_rows is not None:
                body = "".join(json.dumps(row(machine.counter)) + "\n" for row in shell_rows)
                (events / self.launch.STARTUP_BODY).write_text(body, encoding="utf-8", newline="\n")
            return Process()
        out = self.temp / name
        lines = []
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--run-id", name, *flags], popen=popen,
                                out_stream=lines.append, machine=machine, state=state)
        self.assertEqual(code, 0, lines)
        return out, started, lines

    def test_a_cold_start_waits_seals_its_log_and_the_timer_reads_it(self):
        machine, state = FakeMachine(), self.temp / "last-exit.json"
        # The previous exit was 5 s ago: the launcher waits the other 15 s.
        state.write_text(json.dumps({"format": self.launch.LAST_EXIT_FORMAT, "wall": machine.now_wall - 5,
                                     "ticks_ms": machine.now_ticks - 5000}), encoding="utf-8")
        shell = [lambda start: {"t": "session_opened", "qpc": start + 2_000_000},
                 lambda start: {"t": "runtime_loaded", "qpc": start + 5_000_000},
                 lambda start: {"t": "first_correct_frame", "frame_id": 3, "display_qpc": start + 12_000_000,
                                "check": "pass"}]
        out, started, lines = self.launch_once(machine, state, "cold-1", shell)
        self.assertEqual(machine.slept, [15.0])
        self.assertIn("waiting 15.0 s", lines[0])
        self.assertEqual(started["env"]["M600_EXIT_AT_FIRST_FRAME"], "1")
        self.assertFalse((out / self.launch.STARTUP_BODY).exists(), "the body is removed once sealed")
        rows = [json.loads(line) for line in (out / "startup.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([row["t"] for row in rows],
                         ["run", "process_start", "session_opened", "runtime_loaded", "first_correct_frame"])
        self.assertEqual(rows[1]["qpc"], started["qpc"], "process_start is the counter right before the process")
        self.assertEqual(rows[0]["cold"], {"new_process": True, "no_product_process_at_launch": True,
                                           "fresh_session_copy": True, "seconds_since_previous_exit": 20.0})
        self.assertEqual((rows[0]["format"], rows[0]["synthetic"], rows[0]["qpc_frequency"]),
                         ("magic600-c9-startup-v1", False, 10_000_000))
        tool = self.cold_start_tool()
        self.assertEqual(tool.LOG_FORMAT, self.launch.STARTUP_FORMAT)
        self.assertEqual(tool.PAUSE_S, self.launch.PAUSE_S)
        run = tool.read_run(out)
        self.assertEqual((run["status"], run["within_bar"]), ("valid", True), run)
        self.assertAlmostEqual(run["seconds"], 1.2)
        self.assertTrue(json.loads((out / "launch.json").read_text(encoding="utf-8"))["cold_start"])
        # The exit is recorded, so a launch right after it waits the full pause.
        self.assertEqual(json.loads(state.read_text(encoding="utf-8"))["ticks_ms"], machine.now_ticks)
        out, _, _ = self.launch_once(machine, state, "cold-2", shell)
        self.assertEqual(machine.slept, [15.0, 20.0])
        self.assertEqual(tool.read_run(out)["status"], "valid")

    def test_a_shell_that_wrote_nothing_still_gives_a_failed_run(self):
        out, _, _ = self.launch_once(FakeMachine(), self.temp / "last-exit.json", "silent")
        rows = [json.loads(line) for line in (out / "startup.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([row["t"] for row in rows], ["run", "process_start"])
        self.assertIsNone(rows[0]["cold"]["seconds_since_previous_exit"])
        run = self.cold_start_tool().read_run(out)
        self.assertEqual(run["status"], "failed", run)

    def test_a_running_product_or_an_unread_process_list_is_not_cold(self):
        godot = json.loads((self.build / "product.json").read_text(encoding="utf-8"))["godot"]["executable"]
        for images in ([godot], [str(self.build.resolve() / "runtime" / "c600-runtime.exe")], OSError("no")):
            with self.subTest(images=images):
                name = f"busy-{len(list(self.temp.glob('busy-*')))}"
                out, _, _ = self.launch_once(FakeMachine(images=images), self.temp / "last-exit.json", name, [])
                head = json.loads((out / "startup.jsonl").read_text(encoding="utf-8").splitlines()[0])
                self.assertFalse(head["cold"]["no_product_process_at_launch"])
        self.assertFalse(self.launch.product_running(FakeMachine(images=["C:/other/godot.exe"]), {godot}))

    def test_a_previous_exit_from_another_boot_counts_as_none(self):
        machine, state = FakeMachine(), self.temp / "last-exit.json"
        since = self.launch.seconds_since_previous_exit
        self.assertIsNone(since(machine, state))
        self.launch.record_exit(machine, state)
        machine.sleep(30)
        self.assertEqual(since(machine, state), 30.0)
        machine.now_ticks = 1000  # the tick count restarted: another boot
        self.assertIsNone(since(machine, state))
        machine.now_ticks, machine.now_wall = 5_030_000 + 100_000, machine.now_wall + 10  # clocks 90 s apart
        self.assertIsNone(since(machine, state))
        state.write_text("not json", encoding="utf-8")
        self.assertIsNone(since(machine, state))
        # The record sits beside the builds, and the newest build is still found.
        self.assertEqual(self.launch.LAST_EXIT.parent, self.build_product.BUILD_ROOT)
        (self.temp / self.launch.LAST_EXIT.name).write_text("{}", encoding="utf-8")
        self.assertEqual(self.build_product.newest(self.temp), self.build)

    def test_the_shell_writes_the_rows_the_cold_start_timer_reads(self):
        startup = text(PROJECT / "StartupLog.cs")
        self.assertIn(f'public const string BodyName = "{self.launch.STARTUP_BODY}";', startup)
        for event in ("session_opened", "runtime_loaded"):
            self.assertIn(f'Event("{event}", qpc)', startup)
        for field in ('"t", "first_correct_frame"', '"frame_id"', '"display_qpc"', '"check", pass ? "pass" : "fail"'):
            self.assertIn(field, startup)
        shell = text(PROJECT / "Shell.cs")
        names = set(re.findall(r'GetEnvironmentVariable\("(M600_[A-Z0-9_]+)"\)', shell))
        self.assertTrue({"M600_SESSION_FIXTURE", "M600_RUNTIME", "M600_EXIT_AT_FIRST_FRAME"} <= names)
        self.assertTrue(names <= set(self.launch.SHELL_VARIABLES), names - set(self.launch.SHELL_VARIABLES))
        self.assertIn('GetEnvironmentVariable("M600_EXIT_AT_FIRST_FRAME") == "1"', shell)
        self.assertIn("_startup?.SessionOpened(EventLog.Now());", shell)
        self.assertIn("_startup?.RuntimeLoaded(EventLog.Now());", shell)


class D02Launch(unittest.TestCase):
    """ADR-D02 build step B4: the D02 switch, staging, the scripted runner and the watch command, over the fake build.
    Nothing is built, and the only process started is a trivial Python."""

    setUp = ProductBuild.setUp

    def launched(self, flags):
        started = {}

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env, **options):
            started.update(arguments=arguments, env=env, options=options)
            return Process()
        out = self.temp / "run"
        code = self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=popen,
                                out_stream=lambda line: None, machine=FakeMachine(), state=self.temp / "last-exit.json")
        return code, started, out

    def d02_inputs(self):
        fixture = self.temp / "d02-fixture"
        (fixture / "session").mkdir(parents=True)
        (fixture / "fixture.json").write_bytes(b'{"state": "wj-ia-300"}')
        (fixture / "session" / "journal").write_bytes(b"d02 journal")
        script = self.temp / "smoke.json"
        script.write_bytes(b'{"format": "magic600-d02-script/1"}')
        data = self.temp / "data"
        (data / "samples").mkdir(parents=True)
        return fixture, script, data

    def test_the_build_stages_the_samples_and_the_d02_sources(self):
        build_shell = shell_module("build_shell")
        project = self.temp / "staged"
        build_shell.stage(project)
        samples = ROOT / "tools" / "looklab" / "data" / "samples"
        self.assertEqual((project / "samples" / "jumble" / "states.json").read_bytes(),
                         (samples / "jumble" / "states.json").read_bytes())
        for name in ("command-rows-d02.json", "jumble-words.json", "command-table.json", "command-labels.json"):
            self.assertTrue((project / "design" / name).is_file(), name)
        for name in ("Chrome/Ui/ScreenText.cs", "Chrome/Model/ToolSlots.cs", "D02/ShellJumble.cs", "D02/D02Window.cs"):
            self.assertTrue((project / name).is_file(), name)
        self.assertIn("stage(project)", text(SHELL / "build_shell.py"))

    def test_d02_needs_the_frame_and_its_options_need_d02(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        fixture, script, data = self.d02_inputs()
        empty = self.temp / "empty-fixture"
        empty.mkdir()
        for flags in (["--d02"], ["--frame", "--d02-state", "wj-ia-300"], ["--frame", "--d02-script", str(script)],
                      ["--frame", "--d02-fixture", str(fixture)], ["--frame", "--d02-data", str(data)],
                      ["--frame", "--d02", "--cold-start"], ["--frame", "--d02", "--d02-fixture", str(empty)],
                      ["--frame", "--d02", "--d02-script", str(self.temp / "missing.json")],
                      ["--frame", "--d02", "--d02-data", str(empty)], ["--frame", "--d02", "--position", "12"]):
            out = self.temp / "refused"
            self.assertEqual(self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=refuse,
                                              out_stream=lambda line: None), 2, flags)
            self.assertFalse(out.exists(), flags)

    def test_a_d02_launch_shows_without_activation_and_records_no_private_path(self):
        fixture, script, data = self.d02_inputs()
        code, started, out = self.launched(["--frame", "--puzzle", "jumble-on", "--d02", "--d02-state", "wj-ia-300",
                                            "--d02-fixture", str(fixture), "--d02-script", str(script),
                                            "--d02-data", str(data), "--position", "100,80"])
        self.assertEqual(code, 0)
        env, options, arguments = started["env"], started["options"], started["arguments"]
        self.assertEqual((env["M600_D02"], env["M600_CHROME"], env["M600_D02_STATE"]), ("1", "1", "wj-ia-300"))
        self.assertEqual(env["M600_D02_SCRIPT"], str(script.resolve()))
        self.assertEqual(env["M600_D02_FIXTURE"], str(fixture.resolve() / "fixture.json"))
        self.assertEqual(env["M600_SESSION_FIXTURE"], env["M600_D02_FIXTURE"])
        self.assertEqual(env["M600_D02_DATA"], str(data.resolve()))
        # The window that had the foreground before the launch, which the shell hands it back to.
        self.assertEqual(env["M600_D02_FOREGROUND"], "4242")
        info = options["startupinfo"]
        self.assertTrue(info.dwFlags & self.launch.STARTF_USESHOWWINDOW)
        self.assertEqual((self.launch.STARTF_USESHOWWINDOW, self.launch.SW_SHOWNOACTIVATE, info.wShowWindow), (1, 4, 4))
        self.assertEqual(arguments[arguments.index("--position") + 1], "100,80")
        for flag in ("-t", "--always-on-top", "-f", "--fullscreen", "-m", "--maximized"):
            self.assertNotIn(flag, arguments)
        self.assertEqual((out / "session" / "journal").read_bytes(), b"d02 journal")
        record = json.loads((out / "launch.json").read_text(encoding="utf-8"))
        self.assertEqual(record["d02"], {
            "state": "wj-ia-300", "fixture": {"sha256": hashlib.sha256(b'{"state": "wj-ia-300"}').hexdigest()},
            "script": {"name": "smoke.json",
                       "sha256": hashlib.sha256(b'{"format": "magic600-d02-script/1"}').hexdigest()},
            "data_reload": True})
        for temp in {str(self.temp), str(self.temp.resolve())}:
            self.assertNotIn(temp, json.dumps(record))
            self.assertNotIn(temp.replace("\\", "/"), json.dumps(record))

    def test_the_gate_launcher_starts_the_shell_through_launch(self):
        # The sitting rehearsal of 9 December 2026: launch.main calls popen with cwd and env as keywords, and
        # gate_d02's launcher took env under another name, so every gate row and every PresentMon run stopped with a
        # TypeError before the shell started. This runs gate_d02's launcher over the real launch.main.
        gate_d02 = shell_module("gate_d02")
        fixture, script, data = self.d02_inputs()
        started, shells = {}, []

        class Process:
            pid = 7

            def wait(self):
                return 0

        def popen(arguments, cwd, env, **options):
            started.update(arguments=arguments, cwd=cwd, env=env, options=options)
            return Process()
        real = self.launch.main

        def main(arguments, popen, out_stream):
            return real(arguments, popen=popen, out_stream=out_stream, machine=FakeMachine(),
                        state=self.temp / "last-exit.json")
        self.assertIs(gate_d02.launch, self.launch)
        # The d02 launch's startupinfo is Windows-only; a stand-in keeps the call's shape on every platform.
        with unittest.mock.patch.object(gate_d02.launch, "main", main), \
                unittest.mock.patch.object(gate_d02.launch, "no_activation", lambda: "no activation"):
            launcher = gate_d02.gated_launcher(shells.append, {"M600_D02_CORE_SIMULATION": "1"})
            code = launcher(["--out", str(self.temp / "gate-run"), "--build", str(self.build), "--frame", "--puzzle",
                             "jumble-on", "--d02", "--d02-state", "wj-ia-300", "--d02-fixture", str(fixture),
                             "--d02-script", str(script)], popen=popen, out_stream=lambda line: None)
        self.assertEqual(code, 0)
        env = started["env"]
        self.assertEqual((env["M600_D02_GATE"], env["M600_D02_CORE_SIMULATION"], env["M600_D02"]), ("1", "1", "1"))
        self.assertEqual(started["options"], {"startupinfo": "no activation"})
        self.assertEqual([process.pid for process in shells], [7])

    def test_without_d02_a_launch_is_unchanged(self):
        code, started, out = self.launched(["--frame"])
        self.assertEqual(code, 0)
        self.assertEqual(started["options"], {}, "a measured run gets no STARTUPINFO")
        self.assertFalse([key for key in started["env"] if key.startswith("M600_D02")])
        self.assertIsNone(json.loads((out / "launch.json").read_text(encoding="utf-8"))["d02"])
        product = self.build_product.verify(self.build)
        env = self.launch.environment(product, self.build, self.temp / "run", "r1", False,
                                      base={"M600_D02": "1", "m600_d02_foreground": "9", "M600_D02_SCRIPT": "s"})
        self.assertFalse([key for key in env if key.upper().startswith("M600_D02")])

    def test_no_topmost_flag_and_no_activation_outside_the_gate_path(self):
        sources = list(SHELL.rglob("*.cs")) + list(SHELL.glob("*.py")) + list(
            (ROOT / "tools" / "looklab" / "app" / "Chrome").rglob("*.cs"))
        self.assertTrue(any(path.name == "D02Window.cs" for path in sources))
        for path in sources:
            body = text(path)
            for pattern in ("HWND_TOPMOST", "AlwaysOnTop", "always-on-top", "always_on_top", "BringWindowToTop",
                            "SetActiveWindow", "MoveToForeground", "AllowSetForegroundWindow",
                            "AttachThreadInput", "WindowFlags.NoFocus"):
                self.assertNotIn(pattern, body, f"{path.name}: {pattern}")
            # user32's SetFocus is never imported (HostLibrary.SetFocus is the router's text-field focus, not a window's).
            self.assertIsNone(re.search(r"extern\s+\w+\s+SetFocus\s*\(|EntryPoint\s*=\s*\"SetFocus\"", body), path.name)
            calls = re.findall(r"SetForegroundWindow\((\w+)\)", body)
            if calls:
                # Two activations, never of the shell's own window: the hand-back to the window that had the foreground,
                # and the practice copy's window, which is another process, at the solver's press on its line.
                self.assertIn((path.name, calls), (("D02Window.cs", ["previous"]), ("PracticeWindow.cs", ["window"])))
        window = text(PROJECT / "D02" / "D02Window.cs")
        # The window only ever goes behind another one (the previous or the current foreground window); behind a
        # topmost window it goes behind the launch's previous window, or to the bottom (checkpoint C1); never to the
        # top of the normal windows, and never activated. A topmost style that appears anyway is cleared, then bottom.
        self.assertEqual(re.findall(r"SetWindowPos\(own, (\w+), 0, 0, 0, 0, SwpNoSize \| SwpNoMove \| SwpNoActivate\);",
                                    window), ["after", "HwndNoTopmost", "HwndBottom"])
        self.assertEqual(len(re.findall(r"SetWindowPos\(", window)), 4)  # the import and the three calls
        self.assertIn("var after = !IsTopmost(other) ? other", window)
        self.assertIn(": previous != IntPtr.Zero && previous != own && IsWindow(previous) && !IsTopmost(previous) ? previous", window)
        self.assertIn("            : HwndBottom;", window)
        self.assertIn("private static readonly IntPtr HwndNoTopmost = new(-2);", window)
        self.assertIn("private static readonly IntPtr HwndBottom = new(1);", window)
        # Back in front after a check found another window there: only the owner brings it back, so the checks stop,
        # even after a long session open held them up (checkpoint C1).
        settle_body = window[window.index("public static void Settle()"):]
        self.assertLess(settle_body.index("if (!first && foreground == own && _sawElsewhere)"),
                        settle_body.index("SetForegroundWindow(previous);"))
        self.assertIn("_sawElsewhere = true;", settle_body)
        self.assertEqual(re.findall(r"Behind\(own, (\w+)\);", window), ["previous", "foreground"])
        # After the first check, a mouse button or a moved or resized window ends the checks for good: the owner's own
        # clicks and switches stand. Keys do not count.
        settle = window[window.index("public static void Settle()"):]
        self.assertLess(settle.index("else if (MouseButtonDown() || DisplayServer.WindowGetPosition() != _position || "
                                     "DisplayServer.WindowGetSize() != _size)"),
                        settle.index("SetForegroundWindow(previous);"))
        self.assertIn("if (own == IntPtr.Zero || OwnerActed)", settle)
        self.assertNotIn("GetKeyState", window.replace("GetAsyncKeyState(Vk", ""))
        self.assertNotIn("always_on_top", text(PROJECT / "project.godot"))
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("if (D02.ShellJumble.On)\n        {\n            D02.D02Window.Settle();", shell)

    def test_the_draft_rows_are_registered_only_with_d02_on(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        table_at = chrome.index("CommandRegistry.FromTable(")
        rows_at = chrome.index("ShellJumble.AddRows(registry, folder);")
        self.assertLess(table_at, rows_at)
        self.assertLess(rows_at, chrome.index("Keymap.Load("))
        self.assertLess(chrome.index("new CommandPalette("), chrome.index("ShellJumble.Attach(parent, frame, palette, () => cards?.ObservePicks());"))
        self.assertIn("_ when ShellJumble.On && ShellJumble.Drafts.Contains(command) => ShellJumble.DraftReason,", chrome)
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        # K2: --d02 or the solver's start (tests/test_k2_start.py has the starts, LookLab the rule).
        self.assertIn("private static readonly ShellStart Start = ShellStart.Of(System.Environment.GetEnvironmentVariable);", jumble)
        self.assertIn('bool watched = On("M600_D02");', text(PROJECT / "D02" / "ShellStart.cs"))
        # Relabel refuses a label for an unknown command: every label names a table row or a D02 draft row.
        design = ROOT / "tools" / "looklab" / "data" / "design"
        known = {row["id"] for row in json.loads((ROOT / "docs/progress/1.0/command-table.json").read_text(
            encoding="utf-8"))["commands"]} | {row["id"] for row in json.loads(
            (design / "command-rows-d02.json").read_text(encoding="utf-8"))["commands"]}
        labels = json.loads((design / "command-labels.json").read_text(encoding="utf-8"))["labels"]
        self.assertFalse(set(labels) - known)

    def smoke_dumps(self, source, d02_run):
        window = {"foreground": False, "topmost": False, "gave_back": 0}
        rows = d02_run.palette_matches("tuning.", source["rows"], source["table"])
        listed = [["overlay:CommandPalette", "tuning."]]
        for label in rows:
            listed += [["overlay:CommandPalette", label], ["overlay:CommandPalette", "draft row"],
                       ["overlay:CommandPalette", "tuning"]]
        return [{"step": 0, "do": "start", "window": window, "lines": [["frame", "D02 · no state"]]},
                {"step": 1, "do": "chord F1", "window": window, "lines": [["overlay:CommandPalette", "No command"]]},
                {"step": 2, "do": "text tuning.", "window": window, "lines": listed},
                {"step": 3, "do": "chord Escape", "window": window, "lines": [["frame", "D02 · no state"]]},
                {"step": 4, "do": "wait 6000 ms", "window": window, "lines": [["frame", "D02 · no state"]]}]

    def test_the_smoke_expectation_reads_the_data_and_sees_a_missing_row(self):
        d02_run = shell_module("d02_run")
        source = d02_run.data()
        script = json.loads((SHELL / "d02_scripts" / "smoke.json").read_text(encoding="utf-8"))
        self.assertEqual((script["format"], script["name"], len(script["steps"])), ("magic600-d02-script/1", "smoke", 4))
        dumps = self.smoke_dumps(source, d02_run)
        self.assertEqual(len(d02_run.palette_matches("tuning.", source["rows"], source["table"])), 9)
        self.assertEqual(d02_run.expect_smoke(dumps, source, None), [])
        self.assertEqual(d02_run.window_problems(dumps), [])
        # ADR-D03.9 (A19): the Settings group's rows follow, each marked while settings.show is a draft row (the
        # capture lane's first run of the scene read twelve marks for nine draft rows).
        self.assertTrue(source["settings_draft"])
        self.assertEqual(d02_run.PALETTE_ROWS, 12)
        self.assertIn("public const int Shown = 12;", (ROOT / "tools/looklab/app/Chrome/Ui/CommandPalette.cs").read_text(encoding="utf-8"))
        commands = list(dumps[2]["lines"])
        setting = [["overlay:CommandPalette", "Black level: 0.020"], ["overlay:CommandPalette", "draft row"],
                   ["overlay:CommandPalette", "Settings: Tuning"]]
        dumps[2]["lines"] = commands + [["overlay:CommandPalette", "SETTINGS"]] + setting * 3
        self.assertEqual(d02_run.expect_smoke(dumps, source, None), [])
        dumps[2]["lines"] = commands + setting * 2 + setting[::2]
        self.assertEqual(d02_run.expect_smoke(dumps, source, None),
                         ["step 2: 11 draft-row marks for 9 draft rows and 3 rows of the Settings group"])
        dumps[2]["lines"] = commands + setting * 4
        self.assertEqual(d02_run.expect_smoke(dumps, source, None), ["step 2: the palette shows 13 rows, more than its 12"])
        # Once the table has settings.show, the group's rows carry no mark.
        dumps[2]["lines"] = commands + setting[::2] * 3
        self.assertEqual(d02_run.expect_smoke(dumps, {**source, "settings_draft": False}, None), [])
        dumps[2]["lines"] = [line for line in commands if line[1] != "Tuning: swap compare slots"]
        self.assertTrue(d02_run.expect_smoke(dumps, source, None))
        dumps[4]["window"] = {"foreground": False, "topmost": True, "gave_back": 1}
        self.assertEqual(d02_run.window_problems(dumps), ["step 4: the shell's window is topmost"])

    def test_a_run_fails_when_the_foreground_moves(self):
        d02_run = shell_module("d02_run")
        source = d02_run.data()
        dumps = self.smoke_dumps(source, d02_run)

        def launcher(arguments, popen, out_stream):
            out = Path(arguments[arguments.index("--out") + 1])
            out.mkdir()
            popen([sys.executable, "-c", "pass"], cwd=str(self.temp), env=None).wait()
            (out / d02_run.SCREEN).write_text("".join(json.dumps(dump) + "\n" for dump in dumps), encoding="utf-8")
            return 0

        class Desktop:
            def __init__(self, windows):
                self.answers = list(windows)

            def foreground(self):
                return self.answers.pop(0)

            def windows_of(self, pid):
                return [77]

            def topmost(self, window):
                return False
        code, record = d02_run.run("smoke", self.temp / "kept", None, None, desktop=Desktop([5, 5]),
                                   launcher=launcher, sleep=lambda seconds: None)
        self.assertEqual((code, record["steps"], record["mismatches"], record["foreground_kept"]), (0, 5, [], True))
        code, record = d02_run.run("smoke", self.temp / "moved", None, None, desktop=Desktop([5, 6]),
                                   launcher=launcher, sleep=lambda seconds: None)
        self.assertEqual(code, 1)
        self.assertIn("the foreground changed during the first five seconds", record["mismatches"])
        with self.assertRaises(ValueError):
            d02_run.run("smoke", self.temp / "other", None, "no-such-state", desktop=Desktop([5, 5]),
                        launcher=launcher)

        # The outside review of 8 December 2026, B-10: a screen file that is there and empty held no dump to compare,
        # so the run passed with no step played.
        def silent(arguments, popen, out_stream):
            out = Path(arguments[arguments.index("--out") + 1])
            out.mkdir()
            popen([sys.executable, "-c", "pass"], cwd=str(self.temp), env=None).wait()
            (out / d02_run.SCREEN).write_text("", encoding="utf-8")
            return 0
        code, record = d02_run.run("smoke", self.temp / "empty", None, None, desktop=Desktop([5, 5]),
                                   launcher=silent, sleep=lambda seconds: None)
        self.assertEqual((code, record["steps"]), (1, 0))
        self.assertEqual(record["mismatches"], ["the shell wrote no dump: d02-screen.jsonl is empty"])

    def test_the_watch_command_starts_a_watched_window_and_follows(self):
        watch = shell_module("watch_d02")
        place = {"position": [10, 20], "size": [800, 600], "topmost": False, "gave_back": 0}
        arguments = watch.launch_arguments(self.build, self.temp / "watched", "wj-ia-300", place)
        for flag in ("--frame", "--d02", "--d02-data"):
            self.assertIn(flag, arguments)
        self.assertEqual(arguments[arguments.index("--puzzle") + 1], "jumble-on")
        self.assertEqual(arguments[arguments.index("--position") + 1], "10,20")
        self.assertEqual(arguments[arguments.index("--resolution") + 1], "800x600")
        for flag in ("-t", "--always-on-top", "--cold-start"):
            self.assertNotIn(flag, arguments)
        lines = []
        self.assertEqual(self.launch.main(arguments[3:] + ["--dry-run"], popen=None, out_stream=lines.append), 0, lines)
        self.assertIn("env: M600_D02=1", lines)
        # A data-only change is seen.
        data = self.temp / "data"
        (data / "samples").mkdir(parents=True)
        (data / "design").mkdir()
        (data / "design" / "system.json").write_text("{}", encoding="utf-8")
        before = watch.data_digest(data)
        (data / "samples" / "new.json").write_text("{}", encoding="utf-8")
        self.assertNotEqual(watch.data_digest(data), before)
        self.assertTrue(str(watch.WATCH_ROOT).replace("\\", "/").endswith("work/d02-watch"))

class ShellDocks(unittest.TestCase):
    """The shell's dock panels sit on the sides the layouts name (workspaces.json): a dock whose side lacks the
    named panel stays shut (Frame.cs), which left both Solve docks shut until B4a."""

    def test_every_dock_panel_a_layout_names_is_on_that_side(self):
        chrome = text(PROJECT / "ShellChrome.cs") + text(PROJECT / "ShellParts.cs")
        placed = {}
        for side, panel in re.findall(r"\(DockSide\.(\w+), \"([\w.]+)\"", chrome):
            placed.setdefault(panel, set()).add(side.lower())
        for side, panel in re.findall(r"AddDockPanel\(DockSide\.(\w+), \"([\w.]+)\"", chrome):
            placed.setdefault(panel, set()).add(side.lower())
        self.assertEqual(placed["history"], {"right"})
        layouts = json.loads((ROOT / "tools" / "looklab" / "data" / "design" / "workspaces.json").read_text(
            encoding="utf-8"))["workspaces"]
        for layout in layouts:
            for side, panel in layout["arrangement"]["docks"].items():
                if panel is not None:
                    self.assertIn(side, placed.get(panel, set()), f"{layout['name']}: {panel} is not in the {side} dock")
        self.assertEqual([layout["name"] for layout in layouts], ["Solve", "Write", "Research", "Learn", "Review", "Gallery"])

class SampleMode(unittest.TestCase):
    """B4a: ADR-D01's whole frame in the product shell on sample data (launch.py --sample), with Look Lab's sample
    wiring staged from its one copy, a visible sample chip, and the real session's parts kept apart."""

    setUp = ProductBuild.setUp
    launched = D02Launch.launched

    def test_the_build_stages_the_shared_wiring_and_its_data(self):
        build_shell = shell_module("build_shell")
        project = self.temp / "staged"
        build_shell.stage(project)
        live = ROOT / "tools" / "looklab" / "app" / "Live"
        for name in build_shell.LIVE_FILES:
            self.assertEqual((project / "Live" / name).read_bytes(), (live / name).read_bytes(), name)
        self.assertTrue((project / "sample-root" / "assets" / "seed_atlas.json").is_file())
        for pattern in build_shell.SAMPLE_ROOT_GLOBS:
            found = sorted(ROOT.glob(pattern))
            self.assertTrue(found, pattern)
            for path in found:
                self.assertTrue((project / "sample-root" / path.relative_to(ROOT)).is_file(), path.name)
        # Every place the staged wiring reads under its root is staged. The caret's sample states were not, so every
        # sample start reported a FileNotFoundException to the error lamp (the capture lane's finding).
        reads: set[str] = set()
        for name in build_shell.LIVE_FILES:
            reads.update(re.findall(r'Path\.Combine\(root, "([^"]+)"\)', (live / name).read_text(encoding="utf-8")))
        reads.discard("work/loop-memory/looklab/keymap-export.json")  # written by an export; nothing reads it at a start
        self.assertIn("tools/looklab/data/samples/caret-states.json", reads)
        for read in sorted(reads):
            self.assertTrue((project / "sample-root" / read).exists(), read)
        # One copy: the shell's own sources hold none of the shared wiring.
        for name in build_shell.LIVE_FILES:
            self.assertFalse(list(SHELL.rglob(name)), name)
        # The shared wiring needs nothing of Look Lab's engine.
        for name in build_shell.LIVE_FILES:
            self.assertNotIn("LookLab.Core", text(live / name), name)
            self.assertNotIn("LabApp", text(live / name), name)

    def test_sample_needs_the_frame_and_is_never_measured(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        for flags in (["--sample"], ["--frame", "--sample", "--cold-start"]):
            out = self.temp / "refused"
            self.assertEqual(self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=refuse,
                                              out_stream=lambda line: None), 2, flags)
            self.assertFalse(out.exists(), flags)

    def test_a_sample_launch_sets_the_switch_and_records_it(self):
        code, started, out = self.launched(["--frame", "--sample"])
        self.assertEqual(code, 0)
        self.assertEqual((started["env"]["M600_SAMPLE"], started["env"]["M600_CHROME"]), ("1", "1"))
        self.assertTrue(json.loads((out / "launch.json").read_text(encoding="utf-8"))["sample"])
        shutil.rmtree(out)
        code, started, out = self.launched(["--frame"])
        self.assertNotIn("M600_SAMPLE", started["env"])
        self.assertFalse(json.loads((out / "launch.json").read_text(encoding="utf-8"))["sample"])
        product = self.build_product.verify(self.build)
        env = self.launch.environment(product, self.build, self.temp / "run", "r1", False, base={"M600_SAMPLE": "1"})
        self.assertNotIn("M600_SAMPLE", env)

    def test_the_real_session_keeps_its_parts(self):
        mount = text(ROOT / "tools" / "looklab" / "app" / "Live" / "SampleMount.cs")
        self.assertIn('Kept = new HashSet<string>(StringComparer.Ordinal) { "session.undo", "session.redo" };', mount)
        self.assertIn("public bool Handles(string command) => !Kept.Contains(command) &&", mount)
        # The sample history is a panel of its own; the History dock stays the session's.
        self.assertIn('frame.AddDockPanel(DockSide.Right, HistoryPanel, "History (sample)", "panel.history", Demo.History);', mount)
        self.assertNotIn('SetContent("history"', mount)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn('public static bool SampleOn => System.Environment.GetEnvironmentVariable("M600_SAMPLE") == "1";', chrome)
        self.assertIn('SessionWidgets.Chip(frame, "sample", "text.dim", SampleWords);', chrome)
        # The outside review's U-11: a top-bar chip outlives a rebuild, so it is made with a colour role and the frame,
        # and reads the role again when the frame is rebuilt or recoloured. None is made with a colour.
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        for source in (chrome, jumble):
            self.assertNotRegex(source, r"SessionWidgets\.Chip\((?!frame, )")
        self.assertIn('SessionWidgets.Chip(frame, "D02 · " + state, "accent.strong",', jumble)
        widgets = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        self.assertIn("public static PanelContainer Chip(ChromeFrame frame, string text, string role, string tooltip = \"\")", widgets)
        self.assertIn("frame.Rebuilt += Paint; frame.Recoloured += Paint;", widgets)
        self.assertIn("_ when sample != null && sample.Handles(command) => sample.Unavailable(command, argument),", chrome)
        self.assertLess(chrome.index("_ when ShellJumble.On && ShellJumble.Drafts.Contains(command)"),
                        chrome.index("_ when sample != null && sample.Handles(command)"))
        # K2 P3: the list of the history is a part, and stands in the dock's place; the time line has a seat of its own. Only the sample
        # window has a list of its own. The position is the newest receipt's.
        self.assertIn("HistoryPanel? history = Moves == null ? null : new HistoryPanel(Moves, layouts, () => frame.Tokens);", chrome)
        self.assertIn('frame.AddDockPanel(DockSide.Right, "history", "History", "panel.history", history ?? ChromeBody.PaneState("notdrawn", "History: " + Stands));', chrome)
        parts = text(PROJECT / "ShellParts.cs")
        for name in ("Line", "List"):
            self.assertEqual(parts.count(f"ShellAdapters.History.{name}("), 1)
        self.assertIn("_position.Show(Moves == null ? HistoryReadouts.Position(Feed.Last?.Moves) : HistoryReadouts.Position(Moves));", chrome)
        # The Library dock is the host's library of the open solve; the sample window puts its own there after the frame stands.
        self.assertNotIn('ShellAdapters.Macros.Dock', chrome)
        self.assertIn('new(Parts.Shelf, chrome => ShellAdapters.Macros.Shelf(chrome.Frame, chrome.Registry)', text(PROJECT / "ShellParts.cs"))
        self.assertIn('frame.SetContent("library", Solve.LibraryView);', mount)
        # Look Lab builds its inspector on the shared one, with its own View fields.
        self.assertIn("inspect = LabInspect.Create(app, frame, demo);", text(ROOT / "tools" / "looklab" / "app" / "Live" / "LabFrame.cs"))

    def test_a_twist_key_reaches_a_live_session_in_sample_mode(self):
        # The owner's list: J did not twist in sample mode. The keymap binds J to the twist row, so the chrome took J. With a live session a twist key is not taken; the frame's own
        # keys are still asked first (Claims), and the twist scripts run in sample mode.
        keymap = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "keymap.json"))
        twists = [b for b in keymap["bindings"] if b["command"] == "twist.apply"]
        self.assertEqual([(b["key"], b["context"]) for b in twists], [("J", "global")])
        chrome = text(PROJECT / "ShellChrome.cs")
        takes = chrome[chrome.index("    public bool Takes(InputEventKey key)"):chrome.index("    private readonly TypedRun _typed")]
        # K2 P1: SessionRows.ChromeTakes (the core lane tests it) says whose a key is; in sample mode the rule is as before.
        self.assertIn("return Frame.Claims(name, binding => SessionRows.ChromeTakes(binding.Command, _carries(binding.Command, binding.Argument), "
                      "_sessionOpen(), SampleOn, chord) &&\n"
                      "            !(_live && KeyMapModel.IsTwist(binding.Command)) &&\n"
                      "            !(_live && binding.Command == ViewPanes.LocalRow && ShellTurn.ItemOf(PhysicalChord(name)) != null));",
                      takes)
        # B19: the Local row's L is the router's KeyL too; the twist keeps it in a live session.
        self.assertIn('return name.Substring(0, at) + "Key" + name.Substring(at);', chrome)
        frame = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        claims = frame[frame.index("    public bool Claims(string key"):frame.index("    public bool Press(string key)")]
        self.assertLess(claims.index("HostKeys.ContainsKey(key)) return true;"), claims.index("can(binding)"))
        self.assertLess(claims.index("is LineEdit or TextEdit or IOwnKeys) return true;"), claims.index("can(binding)"))
        run = shell_module("d02_run")
        self.assertTrue({"bind", "two-views"} <= run.IN_SAMPLE_MODE)

    def test_the_watch_command_starts_sample_mode(self):
        watch = shell_module("watch_d02")
        arguments = watch.launch_arguments(self.build, self.temp / "watched", None)
        self.assertIn("--sample", arguments)
        lines = []
        self.assertEqual(self.launch.main(arguments[3:] + ["--dry-run"], popen=None, out_stream=lines.append), 0, lines)
        self.assertIn("env: M600_SAMPLE=1", lines)

class D02Fixtures(unittest.TestCase):
    """ADR-D02 build step B5: the words the session fixtures are written from, the digest check that ties a fixture to
    its sample, the watch command's and the runner's use of a written fixture, the host's state-digest export, and the
    shell's binding by digests. Nothing is built, and the fixture writer is a fake."""

    def setUp(self):
        self.fixtures = shell_module("build_d02_fixtures")
        self.temp = fixture_folder(self, "d02-fixtures-")

    def test_each_sweep_head_is_its_base_and_k_at_the_sweep_cap(self):
        """R5 row 4: a sweep head's word is its base's word, then K (menu item 2) at the cap the gate's sweep turns,
        once per power, as make_d02_samples.py builds the head; the samples' index lists each head."""
        spec = importlib.util.spec_from_file_location("make_d02_samples", ROOT / "tools/looklab/fixtures/make_d02_samples.py")
        samples = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(samples)
        for name in ("SWEEPS", "SWEEP_ITEM", "SWEEP_ORDER"):
            self.assertEqual(getattr(self.fixtures, name), getattr(samples, name), name)
        self.assertEqual(dict(self.fixtures.SWEEPS), {"wj-ia-300": 91, "deep-2": 2})
        bases = {"wj-ia-300": [[57, 17]], "deep-2": [[1, 3], [4, 5]]}
        heads = self.fixtures.sweep_words(bases)
        self.assertEqual(sorted(heads), sorted(samples.SWEEP_DIGEST))
        self.assertEqual(heads["wj-ia-300-k1"], [[57, 17], [91, 2]])
        self.assertEqual(heads["wj-ia-300-k2"], [[57, 17], [91, 2], [91, 2]])
        self.assertEqual(heads["deep-2-k2"], [[1, 3], [4, 5], [2, 2], [2, 2]])
        self.assertEqual(bases, {"wj-ia-300": [[57, 17]], "deep-2": [[1, 3], [4, 5]]}, "a base's word was changed")
        index = json.loads((self.fixtures.SAMPLES / "states.json").read_text(encoding="utf-8"))
        self.assertLessEqual(set(heads), {state["state"] for state in index["states"]})
        self.assertIn("out.update(sweep_words(out))", text(ROOT / "renderer" / "shell" / "build_d02_fixtures.py"))

    def test_the_writer_is_the_one_the_product_build_makes(self):
        """The rehearsal of 27 December 2026: the product build had moved the writer to a target folder of its own, and
        this script still looked in the old one, so a clean checkout wrote no fixture."""
        product = shell_module("build_product")
        command = product.fixture_build_command()
        target = Path(command[command.index("--target-dir") + 1])
        self.assertEqual(self.fixtures.WRITER.parent, target / "release")
        self.assertEqual(self.fixtures.WRITER.stem, command[command.index("--bin") + 1])
        self.assertEqual(str(self.fixtures.WRITER), product.fixture_command(self.temp)[0])

    def test_the_words_rebuild_each_sample_from_its_records(self):
        words = self.fixtures.words()
        index = json.loads((self.fixtures.SAMPLES / "states.json").read_text(encoding="utf-8"))
        states = [state["state"] for state in index["states"]]
        self.assertEqual(sorted(set(states) - set(words)), sorted(self.fixtures.NOT_BUILT))
        self.assertFalse(set(words) - set(states))
        lengths = {state: len(words[state]) for state in ("on-zero", "wj-ia-300", "wj-ia-420", "wj-ia-end", "ia-40",
                                                          "deep-1", "s7001-0")}
        self.assertEqual(lengths, {"on-zero": 0, "wj-ia-300": 300, "wj-ia-420": 420, "wj-ia-end": 841, "ia-40": 102,
                                   "deep-1": 3000, "s7001-0": 10})
        self.assertEqual(words["wj-ia-300"], words["wj-ia-end"][:300])
        self.assertEqual(words["wj-ia-300"][0], [57, 17], "record 0: grip 57, label I_a[17]")
        self.assertEqual(words["deep-2"][:3000], words["deep-1"])
        self.assertEqual(words["deep-2"][-12:], self.fixtures.H4_LETTERS)
        self.assertEqual(words["s7001-9"][:10], words["s7001-0"])
        # The research records are the ones the samples were made from.
        spec = importlib.util.spec_from_file_location("make_d02_samples", ROOT / "tools/looklab/fixtures/make_d02_samples.py")
        samples = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(samples)
        for name in ("WJ", "DEEP", "S7001", "S7001_WORDS", "H4_LETTERS"):
            self.assertEqual(getattr(self.fixtures, name), getattr(samples, name), name)
        # The menu's identity item moves no piece; the stop-40 restorer has four of its letters.
        self.assertEqual(self.fixtures.identity_items(), {0})
        kept, left_out = self.fixtures.moving(words["ia-40"], {0})
        self.assertEqual((len(kept), left_out), (98, 4))
        self.assertEqual(self.fixtures.moving(words["wj-ia-end"], {0})[1], 0)

    def written(self, record):
        def run(command, **options):
            folder = Path(command[command.index("--out") + 1])
            (folder / "session").mkdir(parents=True)
            (folder / "fixture.json").write_text(json.dumps(record), encoding="utf-8")
            return subprocess.CompletedProcess(command, 0, stdout="fixture: jumble-on\nreopen_ms: 12\n", stderr="")
        return run

    def test_a_fixture_must_match_its_sample_by_all_three_digests(self):
        sample = self.fixtures.sample_digests("wj-ia-300")
        letters = [[57, 17]]
        good = {"digest": sample["adapter"], "word": letters,
                "state_digests": {"digest": sample["adapter"], "pose_ids_sha256": sample["pose_ids_sha256"],
                                  "pose_lattice_sha256": sample["pose_lattice_sha256"]}}
        out = self.temp / "fixtures"
        row = self.fixtures.write(Path("writer.exe"), "wj-ia-300", letters, out, run=self.written(good))
        self.assertEqual((row["kept"], row["reopen_ms"], row["digest"]), (False, 12, sample["adapter"]))
        word = json.loads((out / "wj-ia-300" / "word.json").read_text(encoding="utf-8"))
        self.assertEqual((word["format"], word["letters"]), (self.fixtures.WORD_FORMAT, letters))

        def refuse(command, **options):
            raise AssertionError("a matching fixture is written again")
        self.assertTrue(self.fixtures.write(Path("writer.exe"), "wj-ia-300", letters, out, run=refuse)["kept"])

        for name in ("digest", "pose_ids_sha256", "pose_lattice_sha256"):
            shutil.rmtree(out / "wj-ia-300")
            bad = json.loads(json.dumps(good))
            if name == "digest":
                bad["digest"] = "0" * 64
            else:
                bad["state_digests"][name] = "0" * 64
            with self.assertRaises(self.fixtures.FixtureError, msg=name):
                self.fixtures.write(Path("writer.exe"), "wj-ia-300", letters, out, run=self.written(bad))
            self.assertFalse((out / "wj-ia-300").exists(), name)
            (out / "wj-ia-300").mkdir()

    def good_record(self, state, letters):
        sample = self.fixtures.sample_digests(state)
        return {"digest": sample["adapter"], "word": letters,
                "state_digests": {"digest": sample["adapter"], "pose_ids_sha256": sample["pose_ids_sha256"],
                                  "pose_lattice_sha256": sample["pose_lattice_sha256"]}}

    @staticmethod
    def writer_like_the_host(record, during=None, code=0):
        """A fake c600-shell-session-fixture: `during` runs first (another builder at work), then an existing --out is
        refused as the host's writer refuses it (fixture.rs `start`); a failing writer leaves a partial folder."""
        def run(command, **options):
            folder = Path(command[command.index("--out") + 1])
            if during is not None:
                during()
            if folder.exists():
                return subprocess.CompletedProcess(command, 1, stdout="", stderr="the fixture folder already exists")
            folder.mkdir(parents=True)
            if code:
                (folder / "partial").write_bytes(b"half a session")
                return subprocess.CompletedProcess(command, code, stdout="", stderr="the control failed")
            (folder / "session").mkdir()
            (folder / "fixture.json").write_text(json.dumps(record), encoding="utf-8")
            return subprocess.CompletedProcess(command, 0, stdout="reopen_ms: 7\n", stderr="")
        return run

    def test_a_write_never_removes_a_folder_it_did_not_make(self):
        """D02-03: a writer's refusal, a failed replacement and a concurrent builder never cost a folder this run did not
        make. The fixture is written in a staging folder of the run's own, checked there and only then published; the
        copy it replaces is kept, and a failure removes only the run's own staging folder."""
        state, letters = "wj-ia-300", [[57, 17]]
        good = self.good_record(state, letters)
        out = self.temp / "fixtures"
        writer = Path("writer.exe")
        # Another run's staging folder, which no run of this test made.
        foreign = out / self.fixtures.STAGING / f"{state}-another-run"
        foreign.mkdir(parents=True)
        (foreign / "theirs").write_bytes(b"theirs")

        def staging_is_clean():
            self.assertEqual(sorted(p.name for p in (out / self.fixtures.STAGING).iterdir()), [foreign.name])
            self.assertEqual((foreign / "theirs").read_bytes(), b"theirs")

        # An occupied destination: unrelated files and no fixture.json. The writer is not run, and nothing is removed.
        (out / state).mkdir()
        sentinel = out / state / "sentinel.txt"
        sentinel.write_bytes(b"not a fixture")
        with self.assertRaises(self.fixtures.FixtureError):
            self.fixtures.write(writer, state, letters, out, run=self.writer_like_the_host(good))
        self.assertEqual(sentinel.read_bytes(), b"not a fixture")
        staging_is_clean()
        sentinel.unlink()
        (out / state).rmdir()

        # A published fixture of another word, then a replacement that fails in the writer or in the digest check:
        # the published copy stays as it was.
        self.fixtures.write(writer, state, [[1, 2]], out, run=self.writer_like_the_host(dict(good, word=[[1, 2]])))
        published = (out / state / "fixture.json").read_bytes()
        for failing in (self.writer_like_the_host(good, code=1),
                        self.writer_like_the_host(dict(good, digest="0" * 64))):
            with self.assertRaises(self.fixtures.FixtureError):
                self.fixtures.write(writer, state, letters, out, run=failing)
            self.assertEqual((out / state / "fixture.json").read_bytes(), published, "the last good copy stays")
            staging_is_clean()

        # A replacement that is checked is published, and the copy it replaces is kept, not deleted.
        row = self.fixtures.write(writer, state, letters, out, run=self.writer_like_the_host(good))
        self.assertFalse(row["kept"])
        self.assertEqual(json.loads((out / state / "fixture.json").read_text(encoding="utf-8"))["word"], letters)
        self.assertTrue((out / state / "word.json").is_file())
        kept = list((out / self.fixtures.RETIRED).glob(f"*/{state}/fixture.json"))
        self.assertEqual([path.read_bytes() for path in kept], [published])
        staging_is_clean()

        # A concurrent builder makes the destination while the writer runs: its files survive, ours are not published.
        other = "wj-ia-420"
        mine = self.good_record(other, letters)

        def occupies():
            (out / other).mkdir(exist_ok=True)
            (out / other / "theirs.txt").write_bytes(b"another builder")
        with self.assertRaises(self.fixtures.FixtureError):
            self.fixtures.write(writer, other, letters, out, run=self.writer_like_the_host(mine, during=occupies))
        self.assertEqual(sorted(p.name for p in (out / other).iterdir()), ["theirs.txt"])
        staging_is_clean()
        shutil.rmtree(out / other)

        # A concurrent builder publishes a fixture while the writer runs: ours is published, and theirs is kept.
        theirs = dict(mine, word=[[3, 4]])

        def publishes():
            (out / other / "session").mkdir(parents=True, exist_ok=True)
            (out / other / "fixture.json").write_text(json.dumps(theirs), encoding="utf-8")
        self.fixtures.write(writer, other, letters, out, run=self.writer_like_the_host(mine, during=publishes))
        self.assertEqual(json.loads((out / other / "fixture.json").read_text(encoding="utf-8"))["word"], letters)
        kept = [json.loads(path.read_text(encoding="utf-8"))["word"]
                for path in (out / self.fixtures.RETIRED).glob(f"*/{other}/fixture.json")]
        self.assertEqual(kept, [[[3, 4]]])
        staging_is_clean()

    def test_the_watch_command_and_the_runner_open_a_written_fixture(self):
        watch = shell_module("watch_d02")
        run = shell_module("d02_run")
        fixtures = self.temp / "d02-fixtures"
        for module in (watch, run):
            old = module.FIXTURES
            module.FIXTURES = fixtures
            self.addCleanup(setattr, module, "FIXTURES", old)
        build, out = self.temp / "build", self.temp / "out"
        self.assertNotIn("--d02-fixture", watch.launch_arguments(build, out, "wj-ia-300"))
        with self.assertRaises(ValueError):
            run.run("bind", out, build, "wj-ia-300", desktop=object(), launcher=None)
        (fixtures / "wj-ia-300").mkdir(parents=True)
        (fixtures / "wj-ia-300" / "fixture.json").write_text("{}", encoding="utf-8")
        arguments = watch.launch_arguments(build, out, "wj-ia-300")
        self.assertEqual(arguments[arguments.index("--d02-fixture") + 1], str(fixtures / "wj-ia-300"))
        self.assertNotIn("--d02-fixture", watch.launch_arguments(build, out, "wj-ia-420"))
        # B32 findings: the watch window replays a d02_scripts/ script the way d02_run.py --script plays it.
        played = watch.launch_arguments(build, out, "wj-ia-300", script="repair-keys")
        self.assertEqual(played[played.index("--d02-script") + 1], str(run.SCRIPTS / "repair-keys.json"))
        self.assertNotIn("--sample", played)
        self.assertIn("--sample", watch.launch_arguments(build, out, "wj-ia-300", script="two-views"))
        for state, script in (("wj-ia-420", "repair-keys"), ("wj-ia-300", "no-such-script")):
            with self.assertRaises(ValueError):
                watch.launch_arguments(build, out, state, script=script)

    def test_the_bind_expectation_needs_bound_unbound_bound(self):
        run = shell_module("d02_run")
        steps = ["start", "wait 3000 ms", "chord J", "wait 1500 ms", "chord Ctrl+Z", "wait 3000 ms"]

        def dumps(chips):
            return [{"do": do, "lines": [["frame", "D02 · wj-ia-300"]] + ([["frame", chip]] if chip else [])}
                    for do, chip in zip(steps, chips)]
        good = ["unbound · stale", "bound · wj-ia-300", None, "unbound · stale", None, "bound · wj-ia-300"]
        self.assertEqual(run.expect_bind(dumps(good), {}, "wj-ia-300"), [])
        stuck = good[:3] + ["bound · wj-ia-300"] + good[4:]
        self.assertEqual(len(run.expect_bind(dumps(stuck), {}, "wj-ia-300")), 1)
        self.assertEqual(len(run.expect_bind(dumps(good[:5] + ["unbound · stale"]), {}, "wj-ia-300")), 1)
        self.assertTrue(run.expect_bind(dumps(good)[:4], {}, "wj-ia-300"))
        self.assertTrue((SHELL / "d02_scripts" / "bind.json").is_file())
        self.assertEqual(run.BOUND, "bound · ")
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('public const string Unbound = "unbound · stale";', jumble)
        self.assertIn('public static string BoundWords(string state) => "bound · " + state;', jumble)

    def test_the_host_gives_the_state_digest_and_the_shell_binds_only_by_it(self):
        lib = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lib.rs")
        self.assertIn("pub const M6H_ABI_VERSION: u32 = 19;", lib)
        self.assertIn('pub unsafe extern "C" fn m6h_state_digest(handle: *mut ShellHost) -> i32', lib)
        self.assertIn("public const uint AbiVersion = 19;", text(PROJECT / "HostLibrary.cs"))
        self.assertIn("refuses another version than its `AbiVersion` (19 since the desk's history of ADR-D01.14; 18 since K2's draft route; 17 at K2 P1's receipts and jobs; 16 since the owner's pan over the core's ABI 11; "
                      "15 at brief SF2's key queue; 14 at ADR-D02 B17's "
                      "picks; 13 at B23's Hopf "
                      "rings; 12 at B18c's view focus; 11 at B18b's two views; 10 at B14's style, 9 at the view shape, 8 at B5)",
                      text(SHELL / "README.md"))
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        # A sample binds by its state digest and its two pose-array digests (checkpoint C1: pose ids are ranks in a
        # table compacted per state); the asked state only breaks a tie between equal states.
        self.assertIn('Key(root.GetProperty("digest").GetString(), root.GetProperty("pose_ids_sha256").GetString(),', jumble)
        self.assertIn('root.GetProperty("pose_lattice_sha256").GetString()), out var ids)', jumble)
        self.assertIn('var key = Key(digests.GetProperty("adapter").GetString(), digests.GetProperty("pose_ids_sha256").GetString(),', jumble)
        self.assertIn("bound = Asked is { } asked && ids.Contains(asked) ? asked : ids[0];", jumble)
        self.assertEqual(jumble.count("Bound = "), 1)
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("if (D02.ShellJumble.On && _session && _adoptedRevision != _boundRevision)", shell)
        self.assertIn("ShellStyle.Apply(library, _host, _adoptedRevision, _boundRevision);", shell)
        self.assertIn('read = report.RootElement.GetProperty("head_revision").GetUInt64() == _adoptedRevision;', shell)
        style = text(PROJECT / "D02" / "ShellStyle.cs")
        self.assertIn("bool stateStyle = JumbleStyle.BoundFor(bound, revision);", style)
        # ADR-D03 C16: the third send goes ahead to a revision handed out but not adopted yet, and it carries no style
        # of the bound state (tests/test_d03_c.py, C16StylesAfterAnAdoption).
        # K2 P5: so does the fourth, with what the solve's own filter leaves out, which is of the pieces and of no bound state.
        self.assertEqual(re.findall(r"library\.SetPieceStyle\(host, (\w+),", style), ["revision", "revision", "ahead", "ahead"])
        self.assertIn("_adoptedRevision = frame.EngineRevision;", shell)
        # One read binds. The other is K2 P2's, which binds nothing: the run row takes from it the puzzle of the solve that
        # the window's start opened.
        note = shell[shell.index("private void NoteSolve()"):shell.index("private void OpenChrome()")]
        self.assertEqual((shell.count("StateDigest("), note.count("StateDigest(")), (2, 1))
        self.assertNotIn("Bind", note)
        self.assertNotIn("_boundRevision", note)


class D02Shape(unittest.TestCase):
    """ADR-D02's view shape (host version 9 over the core's ABI 6): the shell sets the owner's opening values from Look
    Lab's opening file, only with D02 on; the values live in the file, never in the shell's code."""

    def test_the_host_and_the_shell_expose_the_view_shape(self):
        lib = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lib.rs")
        self.assertIn('pub unsafe extern "C" fn m6h_set_view_shape(handle: *mut ShellHost, view: u64, '
                      'shape: *const f32) -> i32', lib)
        self.assertIn("shell.host.backend.set_view_shape(id, shape)", lib)
        host = text(PROJECT / "HostLibrary.cs")
        self.assertIn("public int SetViewShape(IntPtr host, ulong view, float[]? shape)", host)
        self.assertIn('_exports["m6h_set_view_shape"])(host, view, s)', host)
        self.assertIn('"sa2_view_shape_set"', text(PROJECT / "CoreLibrary.cs"))

    def test_the_shell_reads_the_opening_values_only_with_d02_on(self):
        shape = text(PROJECT / "D02" / "ShellShape.cs")
        # Set sends the shape and keeps it as the opening the wheel zoom scales (owner, 26 November 2026).
        self.assertIn("ShellJumble.On ? Set(library, host, HostLibrary.View, Read(OpeningPath())) : "
                      "HostLibrary.Ok", shape)
        self.assertIn("var code = library.SetViewShape(host, view, shape);", shape)
        self.assertIn('return new[] { 1.0f - gap, sticker, D4, zoom };', shape)
        # B23: with the Hopf rings the file's field of view gives the zoom, as Look Lab's does.
        self.assertIn("zoom = (float)(1 / Math.Tan(fov.GetDouble() / 2));", shape)
        self.assertIn('GetProperty("gap")', shape)
        self.assertIn('GetProperty("stickerShrink")', shape)
        self.assertIn('ProjectSettings.GlobalizePath("res://look/opening.json")', shape)
        # The chain keeps the core's opening zoom. The chart layouts read the field of view as the base shape.
        # Only the ring sheet overrides that zoom at submission, using the current pane.
        self.assertIn("public const float Zoom = 1.15f;", shape)
        self.assertIn("ShellHopf.Opens(ShellHopf.KindOf(projection.GetString()))", shape)
        self.assertIn("ShellHopf.Drawn == ShellHopf.Sheet ? aspect : null", shape)
        # No opening value is a constant in code.
        self.assertNotRegex(shape, r"0\.3f?\b|0\.55f?\b|0\.7f?\b")
        opening = json.loads(text(ROOT / "tools" / "looklab" / "data" / "opening.json"))
        self.assertEqual(opening["format"], "magic600-look-opening")
        gap, sticker = opening["params"]["gap"], opening["params"]["stickerShrink"]
        self.assertTrue(0 < 1 - gap <= 1 and 0 < sticker <= 1, "the opening values lie in the core's range")
        self.assertLess(sticker, 0.82, "the opening stickers are smaller than the core's default")

    def test_the_build_stages_the_opening_file(self):
        build_shell = shell_module("build_shell")
        temp = fixture_folder(self, "c9-shape-")
        project = temp / "staged"
        build_shell.stage(project)
        self.assertEqual((project / "look" / "opening.json").read_bytes(),
                         (ROOT / "tools" / "looklab" / "data" / "opening.json").read_bytes())
        self.assertTrue((project / "D02" / "ShellShape.cs").is_file())



class D02Panes(unittest.TestCase):
    """ADR-D02 B18b (host version 11 over the core's ABI 8): Local and the composite frame, the same on both sides of
    the host library's C interface. The shell calls them from B18c on, only with --d02 (tests/test_d02_drawing.py)."""

    def test_the_frame_row_and_the_view_numbers_match(self):
        lib = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lib.rs")
        host = text(PROJECT / "HostLibrary.cs")
        rust_row = re.search(r"#\[repr\(C\)\][^{]*?pub struct M6hFrame \{(.*?)\}", lib, re.S)
        csharp_row = re.search(r"LayoutKind\.Sequential\)\]\s*public struct Submitted\s*\{(.*?)\}", host, re.S)
        self.assertTrue(rust_row and csharp_row)
        self.assertEqual(re.findall(r"pub (\w+): u32,", rust_row.group(1)), ["panes", "held"])
        self.assertEqual(re.findall(r"public uint (\w+);", csharp_row.group(1)), ["Panes", "Held"])
        self.assertIn("size_of::<M6hFrame>() == 48", lib)
        self.assertIn("pub const LOCAL: ViewId = ViewId(2);", lib)
        self.assertIn("public const ulong Local = 2;", host)
        self.assertIn("pub const M6H_PANES_MAX: u32 = 4;", lib)
        self.assertIn("public const uint PanesMax = 4;", host)
        self.assertIn("const _: () = assert!(M6H_PANES_MAX == PANES_MAX);", lib)

    def test_one_view_frames_stay_the_path_without_panes(self):
        lib = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lib.rs")
        self.assertIn("if shell.panes.iter().all(Option::is_none) { shell.frame_one() } else { shell.frame_panes() }",
                      lib)
        # B18c: Local opens only with --d02; without it the shell sets no pane and draws one-view frames.
        shell = text(PROJECT / "Shell.cs")
        self.assertEqual(shell.count("OpenLocal(hostLibrary);"), 1)
        self.assertIn("if (D02.ShellJumble.On)\n        {\n            OpenLocal(hostLibrary);", shell)
        self.assertIn("if (_localOpen && area == _area)", shell)


class D02Host(unittest.TestCase):
    """ADR-D02 build step B6: the Jumble host in Solve exists only with D02 on, is fed only from the host's state
    digests at a shown revision, switches the numerals on the exact lattice flag, clears each view's marks before it
    draws them, and the host script's expectation sees each part it checks. Nothing is built or launched."""

    def test_the_jumble_host_is_built_only_with_d02_on(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        start = chrome.index("        if (ShellJumble.On)\n        {\n            ShellJumble.Attach(parent, frame, palette, () => cards?.ObservePicks());")
        block = chrome[start:chrome.index("\n        }\n", start)]
        self.assertEqual(chrome.count("new JumbleHost("), 1)
        self.assertIn('Jumble = new JumbleHost(frame, ShellJumble.Feed, names, empty, nothing, sentences["totals.unit"], '
                      'sentences["totals.above"], samples: ShellJumble.Watched);', block)
        # B7: Global's totals follow the binding, pending while nothing is bound; B8: the cap map follows it too.
        changed = block[block.index("ShellJumble.BindingChanged += () =>"):block.index("};", block.index("ShellJumble.BindingChanged += () =>"))]
        self.assertIn("host.SetTotals(ShellJumble.Totals());", changed)
        self.assertIn("host.SetCapMap(layout, ShellJumble.CapMap());", changed)
        self.assertEqual(block.count("host.SetCapMap(layout, ShellJumble.CapMap());"), 2)
        self.assertIn("var (layout, meets) = (ShellJumble.Layout(), ShellJumble.Meeting());", block)
        self.assertIn("frame.SetMainViews(global, Jumble.Surface);", block)
        # The feed adopts only what m6h_state_digest answered at a newly shown revision.
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn("JumbleState next = JumbleFeed.Read(digests, revision);", jumble)
        self.assertIn("Feed.Adopt(next);", jumble)
        # An answer that does not read, or a failed call, unbinds and keeps the numerals undefined (checkpoint C1).
        self.assertIn("Feed.Adopt(Feed.State with { LatticeFlag = false, Revision = revision });", jumble)
        self.assertEqual(jumble.count("Feed.Adopt("), 2)
        self.assertIn("D02.ShellJumble.Unknown((long)_adoptedRevision);", text(PROJECT / "Shell.cs"))
        self.assertIn("D02.ShellJumble.Bind(digests!, (long)_adoptedRevision);", text(PROJECT / "Shell.cs"))

    def test_the_numerals_switch_on_the_lattice_flag_and_the_entry_is_chrome_only(self):
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Jumble.cs")
        self.assertIn("public static bool Undefined(JumbleState state) => state.Mode && !state.LatticeFlag;", model)
        self.assertIn('root.GetProperty("off_lattice").GetInt64() == 0', model)
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("bool undefined = JumbleNumerals.Undefined(state);", host)
        self.assertEqual(host.count("SetUndefined("), 2)
        # The host adds one panel to the existing bottom dock, and the Focus layer editor to the right dock (owner,
        # 26 November 2026: the 0.4 Piece Filter in the default view), and no layout and no command.
        # B25 adds the Word panel to the left dock beside the Library, and B26 the ν-corrections rows.
        self.assertEqual(host.count("AddDockPanel("), 4)
        self.assertIn('frame.AddDockPanel(DockSide.Left, NuCorrectionsPanel.PanelId, "ν-corrections", "library.tool", Corrections);', host)
        self.assertIn('frame.AddDockPanel(DockSide.Left, WordPanel.PanelId, "Word", "panel.history", Words);', host)
        self.assertIn('frame.AddDockPanel(DockSide.Right, FocusLayerEditor.PanelId, "Focus layer", "layer.cycle", FilterEditor);', host)
        for word in ("AddLayout", "Commands.", "Invoke("):
            self.assertNotIn(word, host)
        icons = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "icons.json"))
        self.assertIn("mark.jumble", json.dumps(icons))
        self.assertIn("panel.capmap", json.dumps(icons))

    def test_each_view_is_cleared_before_its_marks(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        describe = chrome[chrome.index("    private void Describe()"):]
        for view in ("Global", "Local"):
            clear = describe.index(f"Frame.{view}.ClearMarks();")
            self.assertLess(clear, describe.index(f"Jumble?.Marks(Frame.{view});"))
            self.assertLess(clear, describe.index(f"Sample?.Marks(Frame.{view});"))

    def test_the_host_expectation_sees_each_part(self):
        run = shell_module("d02_run")
        # ADR-D03's sidecars add their tracks' scripts, named d03-<track>-<name> (d02_scripts/); D02's part stays exact.
        d02 = {name for name in run.IN_SAMPLE_MODE if not name.startswith("d03-")}
        self.assertEqual(d02, {"host", "nu-band", "fit-2000", "fit-1280", "bind", "two-views",
                                              "library-branch", "research-pane", "research", "documents", "timer", "signature",
                                              "setup", "binding-chip", "rail-locks", "local-hide"})
        self.assertIs(run.EXPECT["signature"], run.expect_signature)  # ADR-D01.70
        self.assertIs(run.EXPECT["binding-chip"], run.expect_binding_chip)  # ADR-D01.42
        self.assertIs(run.EXPECT["rail-locks"], run.expect_rail_locks)  # ADR-D01.65
        self.assertIs(run.EXPECT["frame-layers"], run.expect_frame_layers)  # ADR-D01.77
        self.assertIn("frame-layers", run.ON_FIXTURE)
        self.assertIs(run.EXPECT["setup"], run.expect_setup)  # ADR-D01.68
        # CR-16's live selector and difference file: on a fixture as tuning-save is, the file read from the run folder.
        self.assertIs(run.EXPECT["tuning-revert"], run.expect_tuning_revert)
        self.assertIn("tuning-revert", run.ON_FIXTURE)
        self.assertIs(run.FOLDER_CHECKS["tuning-revert"], run.check_tuning_diff)
        revert = json.loads(text(SHELL / "d02_scripts" / "tuning-revert.json"))
        self.assertEqual((revert["name"], revert["resolution"]), ("tuning-revert", "1280x720"))
        self.assertEqual(revert["steps"].count({"chord": "Escape"}), 2)
        with workspace_fixture("d02-tuning-diff-") as folder:
            self.assertEqual(run.check_tuning_diff(Path(folder)), ["tuning.diff.export wrote no tuning-diff.txt into the run folder"])
            (Path(folder) / "tuning-diff.txt").write_bytes(
                b"format=magic600-tuning-diff/1\npreset=graphite\ntheme=graphite\nscene=solving\nknob.graphite.tone=0.05\n")
            self.assertEqual(run.check_tuning_diff(Path(folder)), [])
        self.assertIn("host", run.ON_FIXTURE)
        self.assertTrue((SHELL / "d02_scripts" / "host.json").is_file())
        steps = ["start", "wait 3000 ms", "wait 3000 ms"]

        samples = ROOT / "tools" / "looklab" / "data" / "samples" / "jumble"

        def dumps(cell, undefined, state="ia-40", drop=None, empty=False):
            # B8: the cap map's head and its class counts; a sample without rim rows leaves every cap pending.
            classes = json.loads(text(samples / state / "totals.json"))["cap_classes"]
            if not (samples / state / "rim.json").is_file():
                classes = {"blocked": 0, "closed": 0, "at_floor": 0, "above_floor": 0, "pending": 600}
            words = {"blocked": "blocked", "closed": "closed", "at_floor": "at floor (N_c = F_c > 0)",
                     "above_floor": "above floor", "pending": "pending"}
            # Local is never empty (owner, 26 November 2026): the default cap 0, its readout saying so; with
            # empty=True, the old empty Local.
            lines = [["frame", cell], ["view:Local", run.LOCAL_EMPTY if empty else run.LOCAL_DEFAULT],
                     ["panel:jumble.cap_map", "no cap named"], ["panel:jumble.cap_map", "Cap map · 20 rings of 30 caps"],
                     ["panel:jumble.cap_map", "contact classes · armed   never hidden · armed"]]
            lines += [["panel:jumble.cap_map", f"{words[key]} · {classes[key]}"] for key in words if key != drop]
            lines += [["view:Local", f"▸ {name} · 0"] for name in ("Named cap", "Twist check", "Cap covers", "Repair list")]
            lines += [["frame", "undefined"]] * undefined
            local = {"cap": -1 if empty else 0, "framed": -1, "opening": False, "words": "" if empty else run.LOCAL_DEFAULT}
            return [{"do": do, "lines": lines, "named": -1, "local": local} for do in steps]
        self.assertEqual(run.expect_host(dumps(run.JUMBLE_BAND[True], 2), {}, "ia-40"), [])
        self.assertEqual(len(run.expect_host(dumps(run.JUMBLE_BAND[True], 2, empty=True), {}, "ia-40")), 3)
        self.assertEqual(run.expect_host(dumps(run.JUMBLE_BAND[False], 0, state="on-zero"), {}, "on-zero"), [])
        self.assertEqual(len(run.expect_host(dumps(run.JUMBLE_BAND[True], 2, drop="blocked"), {}, "ia-40")), 1)
        self.assertEqual(len(run.expect_host(dumps(run.JUMBLE_BAND[False], 0, state="ia-40"), {}, "on-zero")), 5)
        self.assertEqual(len(run.expect_host(dumps(run.JUMBLE_BAND[False], 2), {}, "ia-40")), 1)
        self.assertEqual(len(run.expect_host(dumps(run.JUMBLE_BAND[False], 1, state="on-zero"), {}, "on-zero")), 1)
        self.assertTrue(run.expect_host(dumps(run.JUMBLE_BAND[False], 0, state="on-zero")[:2], {}, "on-zero"))
        self.assertTrue(run.expect_host(dumps(run.JUMBLE_BAND[False], 0), {}, None))


class D02NameCap(unittest.TestCase):
    """B9: the four CR-14 draft rows for naming and the threshold work through the palette, the host carries them out
    without invoking the command registry, and the name-cap expectation sees each part it checks."""

    def test_the_host_carries_the_naming_and_threshold_rows(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("_ when Jumble != null && Jumble.Handles(command) => Jumble.Unavailable(command, argument),", chrome)
        self.assertLess(chrome.index("Jumble.Handles(command) => Jumble.Unavailable"), chrome.index("ShellJumble.Drafts.Contains(command)"))
        self.assertIn("case var jumble when Jumble != null && Jumble.Handles(jumble): Jumble.Execute(command, argument); break;", chrome)
        self.assertIn("host.SetMeeting(meets);", chrome)
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        for row in ("jumble.cap.name", "jumble.cap.unname", "jumble.capmap.threshold.set", "jumble.capmap.threshold.clear"):
            self.assertIn(f'"{row}"', host)
        rows = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "command-rows-d02.json"))["commands"]
        self.assertTrue({"jumble.cap.name", "jumble.cap.unname", "jumble.capmap.threshold.set", "jumble.capmap.threshold.clear"}
                        <= {row["id"] for row in rows if row["request"] == "CR-14"})

    def test_the_over_views_expectation_sees_each_part(self):
        # K0: the run fails for a press that reaches the puzzle, for a button that is not there and for a look that was not written.
        run = shell_module("d02_run")
        script = json.loads(text(SHELL / "d02_scripts" / "k0-over-views.json"))
        self.assertEqual(sum("over_views" in step for step in script["steps"]), 5)
        self.assertIn("k0-over-views", run.ON_FIXTURE)
        self.assertNotIn("k0-over-views", run.IN_SAMPLE_MODE)
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('step.TryGetProperty("over_views", out _)', driver)
        self.assertIn("_doing = ShellOverViews.Play(_frame);", driver)
        look = "over views 2 (PairPlace, StateBand) wrong 0"
        steps = ["start", look, "command work.layout.set layout:script", look, "click PairPlace", "wait 1501 ms", look, "click PairPlace", "wait 1502 ms",
                 look, look]
        good = [{"do": step, "camera_turns": 4, "pick": {"clicked": 7}} for step in steps]
        self.assertEqual(run.EXPECT["k0-over-views"](good, {}, "wj-ia-300"), [])
        for at, change in ((3, {"do": "over views 1 (PairPlace) wrong 1: Button PairPlace: drag"}), (6, {"do": "over views 1 (StateBand) wrong 0"}),
                           (4, {"do": "click PairPlace (not found)"}), (9, {"do": "wait 9 ms"}), (5, {"pick": {"clicked": 8}}), (8, {"camera_turns": 5}),
                           (1, {"do": look + " no free picture"}), (10, {"do": "over views 0 () wrong 0 no free picture"})):
            with self.subTest(at=at, change=change):
                bad = [dict(row) for row in good]
                bad[at].update(change)
                self.assertNotEqual(run.EXPECT["k0-over-views"](bad, {}, "wj-ia-300"), [])

    def test_the_name_cap_expectation_sees_each_part(self):
        run = shell_module("d02_run")
        self.assertIn("name-cap", run.ON_FIXTURE)
        self.assertNotIn("name-cap", run.IN_SAMPLE_MODE)
        self.assertTrue((SHELL / "d02_scripts" / "name-cap.json").is_file())
        rows = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "ia-40" / "rim.json"))["rows"]
        row = rows[30]
        admissible = [r for r in rows if r["status"] == "admissible"]
        members = sum(1 for r in admissible if r["N_c"] >= 50)
        blocked = sum(1 for r in rows if r["status"] == "blocked")
        counts = f"members {members} · non-members {len(admissible) - members} · blocked {blocked} · pending 0"
        panel = "panel:jumble.cap_map"
        steps = ["start", "wait 2000 ms", "chord F1", "text > jumble.cap.name C31", "chord Enter", "wait 1500 ms", "chord F1",
                 "text > jumble.capmap.threshold.set N_c >= 50", "chord Enter", "wait 3000 ms"]
        # Local is never empty (owner, 26 November 2026): before the naming it draws the default cap C1 and says so.
        unnamed = [[panel, "no cap named"], ["view:Local", "▸ Named cap · 0"], ["view:Local", run.LOCAL_DEFAULT]]
        tier1 = [[panel, f"cap C31 · N_c {row['N_c']} · floor {row['F_c']} · u 0 · 80 meeting caps · 30 in a script"], ["view:Local", "▸ Named cap · 1"]]
        tier1 += [["view:Local", str(row[key])] for key in ("In_c", "Out_c", "A_c", "N_c")]

        def dumps(count=counts, empty=False, kept=30):
            default = {"named": -1, "local": {"cap": 0, "framed": 0, "opening": True, "words": run.LOCAL_DEFAULT}}
            if empty:
                default = {"named": -1, "local": {"cap": -1, "framed": -1, "opening": False, "words": ""}}
            before = [["view:Local", run.LOCAL_EMPTY] if empty and line[1] == run.LOCAL_DEFAULT else line for line in unnamed]
            after = {"named": 30, "local": {"cap": 30, "framed": kept, "opening": True, "words": ""}}
            out = [{"do": do, "lines": before, **default} for do in steps[:5]]
            out += [{"do": do, "lines": tier1, **after} for do in steps[5:9]]
            return out + [{"do": steps[9], "lines": tier1 + [[panel, count], [panel, "N_c ≥ 50"]], **after}]
        self.assertEqual(run.expect_name_cap(dumps(), {}, "ia-40"), [])
        self.assertEqual(len(run.expect_name_cap(dumps(empty=True), {}, "ia-40")), 4)
        self.assertEqual(len(run.expect_name_cap(dumps(kept=0), {}, "ia-40")), 2)
        self.assertEqual(len(run.expect_name_cap(dumps(counts.replace("blocked", "blocked 0 ·", 1)), {}, "ia-40")), 1)
        self.assertTrue(run.expect_name_cap(dumps()[:5], {}, "ia-40"))
        self.assertTrue(run.expect_name_cap(dumps(), {}, "on-zero"))


class D02CapPrompt(unittest.TestCase):
    """The owner's bug report of 26 November 2026: jumble.cap.name without a cap opens the cap prompt, its caps in
    cap-id order with nothing highlighted, and the run's expectation sees each part it checks."""

    def test_the_row_without_a_number_opens_the_prompt(self):
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn('case "jumble.cap.name" when argument == null: Prompt.Open(); break;', host)
        self.assertNotIn("it needs a cap number", host)
        self.assertIn("frame.Overlays.AddChild(Prompt);", host)
        prompt = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "CapPrompt.cs")
        for word in ("OrderBy", "Sort(", "Highlighted = 0"):
            self.assertNotIn(word, prompt)
        self.assertIn("Enumerable.Range(0, CapLayout.Caps)", prompt)

    def test_the_cap_prompt_expectation_sees_each_part(self):
        run = shell_module("d02_run")
        self.assertIn("cap-prompt", run.ON_FIXTURE)
        self.assertNotIn("cap-prompt", run.IN_SAMPLE_MODE)
        script = json.loads(text(SHELL / "d02_scripts" / "cap-prompt.json"))
        written = []
        for step in script["steps"]:
            (kind, value), = step.items()
            written.append({"wait_ms": f"wait {value} ms", "chord": f"chord {value}", "text": f"text {value}",
                            "click_control": f"click {value}"}[kind])
        self.assertEqual(["start"] + written, run.CAP_PROMPT_STEPS)
        rows = {row["cap"]: row for row in json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "ia-40" / "rim.json"))["rows"]}
        self.assertEqual(run.prompt_label(rows[0]), "cap C1 · blocked · N_c undefined")
        self.assertEqual(run.prompt_label(rows[1]), "cap C2 · closed · N_c 0")
        panel = "panel:jumble.cap_map"

        def dumps(first=None, window=None):
            out = []
            for index, do in enumerate(run.CAP_PROMPT_STEPS):
                prompt = {"open": index in (4, 5, 6, 7, 8, 13, 18), "rows": 600, "highlighted": -1, "window": list(range(12))}
                named, lines = -1, []
                if index in (4, 13, 18):
                    lines = [["overlay:CapPrompt", run.prompt_label(rows[cap])] for cap in range(12)]
                    lines.append(["overlay:CapPrompt", "Name a cap · cap C151 is named now" if index == 13 else "Name a cap"])
                if index == 4 and first is not None:
                    prompt["highlighted"] = first
                if index == 5:
                    prompt.update(rows=11, window=window or [14] + list(range(149, 159)))
                if index in (6, 7, 8):
                    prompt.update(rows=11, window=[14] + list(range(149, 159)), highlighted={6: 14, 7: 149, 8: 150}[index])
                if 9 <= index < 14:
                    named = 150
                    lines.append([panel, "cap C151 · N_c 0 · floor 0 · u 0 · 80 meeting caps"])
                if index >= 14:
                    named = 7
                out.append({"do": do, "lines": lines, "cap_prompt": prompt, "named": named})
            return out
        self.assertEqual(run.expect_cap_prompt(dumps(), {}, "ia-40"), [])
        self.assertEqual(len(run.expect_cap_prompt(dumps(first=0), {}, "ia-40")), 1)
        self.assertEqual(len(run.expect_cap_prompt(dumps(window=list(range(149, 159)) + [14]), {}, "ia-40")), 1)
        self.assertTrue(run.expect_cap_prompt(dumps()[:9], {}, "ia-40"))
        self.assertTrue(run.expect_cap_prompt(dumps(), {}, "on-zero"))


class D02CapHover(unittest.TestCase):
    """The owner's bug report of 26 November 2026: the cap map's cells say on hover that a click names the cap, and a
    click that names nothing says why; the run's expectation sees each part it checks."""

    def test_the_map_names_through_the_host(self):
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("CapMap.Map.Picked += cap => Click(cap);", host)
        self.assertIn("CapMap.Map.Refusal = Refusal;", host)
        self.assertIn("if (Refusal(cap) is { } why) { frame.Say(why, true); return false; }", host)
        cells = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "CapMapControl.cs")
        self.assertIn("MouseDefaultCursorShape = cap == null ? CursorShape.Arrow : CursorShape.PointingHand;", cells)
        self.assertIn("CapNaming.Tip(Refusal?.Invoke(cap), Describe(cap))", cells)

    def test_the_refusal_names_the_palettes_key_in_sample_mode(self):
        """B32's leftover: in sample mode the key map holds F1, so the refusal's "F1 › Un-name the cap" is routed to
        the palette's own key as Local's hint is (ShellJumble.PaletteRoute); outside sample mode it keeps F1."""
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("public Func<string, string>? PaletteWords { get; set; }", host)
        self.assertIn("CapNaming.Refusal(cap, Source.State.Mode, Naming.Named) is not { } why ? null : PaletteWords is { } route ? route(why) : why;", host)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("paletteWords = words => ShellJumble.PaletteRoute(words, taken, paletteKeys);", chrome)
        self.assertIn("empty = paletteWords(empty);", chrome)
        self.assertIn("Jumble.PaletteWords = paletteWords;", chrome)
        route = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('words.Replace(taken + " ›", key + " ›")', route)
        self.assertIn("F1 › Un-name the cap", text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "CapThreshold.cs"))

    def test_the_cap_hover_expectation_sees_each_part(self):
        run = shell_module("d02_run")
        self.assertIn("cap-hover", run.ON_FIXTURE)
        self.assertNotIn("cap-hover", run.IN_SAMPLE_MODE)
        script = json.loads(text(SHELL / "d02_scripts" / "cap-hover.json"))
        written = []
        for step in script["steps"]:
            (kind, value), = step.items()
            written.append({"wait_ms": f"wait {value} ms", "cap_hover": f"cap hover {value}", "cap_click": f"cap click {value}"}[kind])
        self.assertEqual(["start"] + written, run.CAP_HOVER_STEPS)
        refused = "cap C2 is already named; F1 › Un-name the cap takes the name away"
        panel = "panel:jumble.cap_map"

        def dumps(cursor="PointingHand", said=True, tip=run.HINT):
            out = []
            for index, do in enumerate(run.CAP_HOVER_STEPS):
                hovered = {2: 1, 3: 1, 4: 1, 5: 0, 6: 0}.get(index, -1)
                named = {3: 1, 4: 1, 5: 1, 6: 0}.get(index, -1)
                first = refused if index == 4 else tip
                cell = {"hovered": hovered, "cursor": cursor if hovered >= 0 else "Arrow",
                        "tooltip": f"{first}\ncap C{hovered + 1} · ring 1" if hovered >= 0 else ""}
                lines = [[panel, "no cap named"]] if named < 0 else [[panel, f"cap C{named + 1} · N_c 0"]]
                if index == 6:
                    lines = [[panel, "cap C1 · N_c undefined · floor undefined · u 231 · 80 meeting caps"],
                             ["view:Local", "231"]]
                    lines += [["view:Local", f"▸ {section} · unavailable"] for section in ("Twist check", "Cap covers", "Repair list")]
                if index == 4 and said:
                    lines.append(["frame", refused])
                straddlers = 231 if index in (5, 6) else 0
                out.append({"do": do, "lines": lines, "cap_map": cell, "named": named,
                            "overlay": {"never_hidden": straddlers, "kept": straddlers}})
            return out
        state = script["state"]
        self.assertEqual(run.expect_cap_hover(dumps(), {}, state), [])
        self.assertEqual(len(run.expect_cap_hover(dumps(cursor="Arrow"), {}, state)), 2)
        self.assertEqual(len(run.expect_cap_hover(dumps(said=False), {}, state)), 1)
        self.assertEqual(len(run.expect_cap_hover(dumps(tip="cap"), {}, state)), 2)
        self.assertTrue(run.expect_cap_hover(dumps()[:5], {}, state))
        wrong = dumps()
        wrong[5]["overlay"]["kept"] = 0
        self.assertEqual(len(run.expect_cap_hover(wrong, {}, state)), 1)


class D02LibraryBranch(unittest.TestCase):
    """The script player's command step runs a row as the palette does; in sample mode library.branch.toggle Built-in
    opens that Library branch and no error reaches the error lamp; the run's expectation sees each part it checks."""

    def test_the_player_runs_a_row_as_the_palette_does(self):
        player = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('step.TryGetProperty("command", out var command)', player)
        self.assertIn("if (ShellChrome.Run is { } run)", player)
        self.assertIn("Safe.Raise(run, row, argument);", player)
        self.assertIn("Run = Execute;", text(PROJECT / "ShellChrome.cs"))

    def test_the_library_branch_expectation_sees_each_part(self):
        run = shell_module("d02_run")
        self.assertIn("library-branch", run.IN_SAMPLE_MODE)
        self.assertNotIn("library-branch", run.ON_FIXTURE)
        script = json.loads(text(SHELL / "d02_scripts" / "library-branch.json"))
        written = []
        for step in script["steps"]:
            if "command" in step:
                written.append(" ".join(["command", step["command"]] + ([step["argument"]] if "argument" in step else [])))
            else:
                written.append(f"wait {step['wait_ms']} ms")
        self.assertEqual(["start"] + written, run.LIBRARY_BRANCH_STEPS)

        def dumps(opens=True, count=0, lamp=True, loop=False):
            out = []
            for index, do in enumerate(run.LIBRARY_BRANCH_STEPS):
                opened = opens and index >= 3
                library = {"left_dock": "library" if index >= 2 else "", "panel": index >= 2,
                           "open": ["Built-in"] if opened else [], "rows": list(run.BUILT_IN) if opened else []}
                errors = {"lamp": lamp, "count": count if index >= 3 else 0, "failures": 0, "last": ""}
                out.append({"step": index, "do": do, "library": library, "errors": errors,
                            "rebuilds": 3 + (20 * index if loop else min(index, 3) - 1 if index > 1 else 0)})
            return out
        self.assertEqual(run.expect_library_branch(dumps(), {}, None), [])
        self.assertEqual(len(run.expect_library_branch(dumps(loop=True), {}, None)), 1)
        self.assertEqual(len(run.expect_library_branch(dumps(opens=False), {}, None)), 4)
        self.assertEqual(len(run.expect_library_branch(dumps(count=1), {}, None)), 2)
        self.assertEqual(len(run.expect_library_branch(dumps(lamp=False), {}, None)), 5)
        self.assertTrue(run.expect_library_branch(dumps()[:4], {}, None))


class D02Documents(unittest.TestCase):
    def test_the_shell_mounts_and_routes_documents(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        mount = chrome.index("ShellDocuments.Load(frame, registry, sample);")
        self.assertLess(chrome.index("ShellResearch.Load(frame, registry"), mount)
        self.assertLess(mount, chrome.index("ChromeErrors.Mount(frame"))
        self.assertIn("ShellDocuments.Unavailable(command, argument)", chrome)
        self.assertIn("ShellDocuments.Execute(frame, command, argument);", chrome)
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn("frame.SetDocumentRow(tabs);", documents)
        # A document's pane comes and goes by the window, never as if the solver had rearranged the layout.
        self.assertIn("frame.Model.Bring(pane);", documents)
        self.assertIn("else Drop(pane, Pair, DropZone.Right); });", text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Frame.cs"))
        self.assertIn("ShellDocuments.Dump(json);", text(PROJECT / "D02" / "ShellJumble.cs"))

    def test_the_services_exports_are_called_with_the_hosts_arguments(self):
        # K2 P3: each export of services.rs has one call, whose form has as many arguments as the Rust function.
        module = text(ROOT / "renderer" / "bridge" / "host" / "src" / "services.rs")
        partial = text(PROJECT / "HostLibrary.Services.cs")
        rust = {name: given.count(":") for name, given in
                re.findall(r'extern "C" fn (m6h_[a-z_]+)\(\s*(.*?)\s*\) -> i32', module, re.S)}
        self.assertEqual(set(rust), set(csharp_list("ServicesExports", "HostLibrary.Services.cs")))
        forms = {**{name: types.count(",") + 1 for types, name in re.findall(r'<([^<>]*), int>\)_exports\["(m6h_[a-z_]+)"\]', partial)},
                 **{name: 3 for name in re.findall(r'=> Named\(host, "(m6h_[a-z_]+)"', partial)}}
        self.assertEqual(forms, rust)

    def test_the_session_owns_the_documents_outside_sample_mode(self):
        # K2 P3: the services' adapter answers for the rows, keeps the documents and says which are unsaved.
        adapter = text(PROJECT / "ShellAdapters.Services.cs")
        self.assertIn("public string? Missing => null;", adapter)
        self.assertIn("Solve = new SolveTexts(services);", adapter)
        self.assertIn("if (ShellChrome.SampleOn || seat.Library is not { } library || seat.Host == IntPtr.Zero)", adapter)
        documents = text(PROJECT / "D02" / "ShellDocuments.cs")
        self.assertIn("var set = documents = demo != null ? SampleSet(frame, demo.States) : ShellAdapters.Services.Set;", documents)
        # A change of the documents that no row of the solver's made leaves the panes where they are.
        refresh = documents[documents.index("internal static void Refresh(bool forward)"):documents.index("internal static void Search(")]
        self.assertLess(refresh.index("if (forward || PaneOf(set.Active) != shownPane)"), refresh.index("ShowActive(frame, set);"))
        # A closed document's pane goes before the document shown is, and a switch of the tab waits for a text that the session refused.
        self.assertLess(refresh.index("forward |= DropClosed(frame, set);"), refresh.index("if (forward || "))
        switch = documents[documents.index("tabs.Activated += "):documents.index("tabs.TabMade = ")]
        self.assertIn("if (sampleOn && !set.Activate(id)) return;", switch)
        self.assertLess(switch.index("ShellAdapters.Services.Select(id) is { } why"), switch.index("ShowActive(frame, set);"))
        self.assertIn("public string? Held() => _services?.Field.Held();", adapter)
        # The session has each change of the field in the same event.
        editor = text(PROJECT / "Editor" / "EditorPanel.cs")
        self.assertIn("ShellAdapters.Services.Edits(new CodeText(() => _code.Text, Takes, _code.Text));", editor)
        self.assertIn("_code.TextChanged += ShellAdapters.Services.Typed;", editor)
        self.assertIn("public void Typed() => _services?.Field.Typed();", adapter)

    def test_the_run_uses_sample_mode_and_the_document_expectation(self):
        run = shell_module("d02_run")
        self.assertIs(run.EXPECT["documents"], run.expect_documents)
        self.assertIn("documents", run.IN_SAMPLE_MODE)
        script = json.loads(text(SHELL / "d02_scripts" / "documents.json"))
        self.assertEqual(script["resolution"], "1280x720")
        written = ["start"]
        for step in script["steps"]:
            if "command" in step:
                written.append(" ".join(["command", step["command"]] + ([step["argument"]] if "argument" in step else [])))
            elif "click_control" in step:
                written.append(f"click {step['click_control']}")
            else:
                written.append(f"wait {step['wait_ms']} ms")
        self.assertEqual(written, run.DOCUMENT_STEPS)


class D02Session(unittest.TestCase):
    def test_the_shell_mounts_and_routes_the_session_rows(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        # K2 P1: the timer's buttons hand the solver's click on with their row.
        mount = chrome.index('ShellSession.Load(frame, registry, sample, history, Feed, (row, argument) => ExecuteAt(row, argument, null, UserEvent.Click("session timer")));')
        self.assertLess(chrome.index("ShellDocuments.Load(frame, registry, sample);"), mount)
        self.assertLess(mount, chrome.index("ChromeErrors.Mount(frame"))
        self.assertIn("_ when ShellSession.Handles(command) => ShellSession.Unavailable(command)", chrome)
        self.assertIn("case var session when ShellSession.Handles(session):", chrome)
        self.assertIn("ShellSession.Execute(frame, command, argument);", chrome)
        # K2 P2: the cell's revision is the open solve's, or none.
        self.assertIn("ShellSession.Describe(Revision is { } known && known <= int.MaxValue ? (int)known : null);", chrome)
        self.assertIn("private ulong? Revision => Feed.Shows(_shown);", chrome)
        # ADR-D03 A1: the History dock's one subscriber runs every row it raises, session.completion among them, through
        # ExecuteAt as the dock's press (tests/test_d03_a.py, class A1).
        history = chrome[chrome.index("history.Command += (command, argument)"):chrome.index("var find =")]
        self.assertIn("history.Command += (command, argument) => ExecuteAt(command, argument, null, RowsA.DockPress);", history)
        session = text(PROJECT / "D02" / "ShellSession.cs")
        rows = session[session.index("Rows.UnionWith"):session.index("ShellSession.frame = frame;")]
        for row in ("session.timer.start", "session.timer.stop", "session.practice", "session.completion"):
            self.assertIn(f'"{row}"', rows)
        self.assertIn("timerView.Command += row => execute(row, null);", session)
        self.assertIn("history.Completions = log;", session)
        dump = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertLess(dump.index("ShellDocuments.Dump(json);"), dump.index("ShellSession.Dump(json);"))

    def test_the_timer_run_uses_the_session_fixture_and_expectation(self):
        run = shell_module("d02_run")
        self.assertIs(run.EXPECT["timer"], run.expect_timer)
        self.assertIn("timer", run.IN_SAMPLE_MODE)
        self.assertIn("timer", run.ON_FIXTURE)
        script = json.loads(text(SHELL / "d02_scripts" / "timer.json"))
        self.assertEqual(script["resolution"], "1280x720")
        written = ["start"]
        for step in script["steps"]:
            if "command" in step:
                written.append(" ".join(["command", step["command"]] + ([step["argument"]] if "argument" in step else [])))
            elif "click_control" in step:
                written.append(f"click {step['click_control']}")
            else:
                written.append(f"wait {step['wait_ms']} ms")
        self.assertEqual(written, run.TIMER_STEPS)


class D02Q3b(unittest.TestCase):
    """B10: the q3b script's expectation is the Q3.b rhythm's own result, and it fails on a cancel that changed the
    screen or on a list that differs."""

    def test_the_q3b_expectation_follows_the_rhythm(self):
        run = shell_module("d02_run")
        self.assertIn("q3b", run.ON_FIXTURE)
        self.assertTrue((SHELL / "d02_scripts" / "q3b.json").is_file())
        self.assertEqual(run.SEAT_RHYTHM, [0, 1, 2, 6, 7, 12, 13, 14, 15, 20, 21, 22])
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        # D02-09: the rhythm lives in the test driver only; the host's hold releases nothing and its tick makes no release.
        self.assertNotIn("SeatRhythm", host)
        self.assertIn("private readonly SeatHold seat = new();", host)
        self.assertNotIn("jobs.Request(", host)
        steps = json.loads(text(SHELL / "d02_scripts" / "q3b.json"))["steps"]
        hold = steps.index({"text": "> jumble.seat.hold 1"})
        self.assertEqual(steps[hold + 1], {"chord": "Enter"})
        self.assertEqual(steps[hold + 2], {"seat_rhythm": run.SEAT_RHYTHM})
        self.assertEqual(sum("seat_rhythm" in step for step in steps), 1)
        rhythm_driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn('step.TryGetProperty("seat_rhythm", out var rhythm)', rhythm_driver)
        self.assertIn("seatHost.ReleaseSeatTwist(released);", rhythm_driver)
        self.assertIn("seatHost.Ticked -= ReleaseDue;", rhythm_driver)
        self.assertIn("private readonly SampleJobs jobs = new(" + str(run.CHECK_TICKS) + ");", host)
        record = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "wj-ia-300" / "cap-150.json"))
        kept = run.q3b_kept(record)
        self.assertEqual([line.startswith("not checked:") for line in kept], [True, False, True, False, True, False, True, False])
        self.assertEqual(kept[0], "not checked: C151(ad)(bc) C151(acb)")
        lines = [["view:Local", f"▾ Twist check · {len(kept)}"]] + [["view:Local", line] for line in kept if line.startswith("not")]

        closed = [["view:Local", f"▸ Twist check · {len(kept)}"]]

        def dumps(changed=False, rows=kept, control_after=closed):
            # C2-1: a cancel step carries the whole screen read before it; one that changed any region must count.
            after = lines + [["view:Global", "N 98,048"]] if changed else lines
            return [{"do": "start", "lines": []}, {"do": "wait 2000 ms", "lines": []},
                    {"do": "cancel older", "lines_before": lines, "lines": lines, "cancels": 4},
                    {"do": "cancel older", "lines_before": lines, "lines": after, "cancels": 99},
                    {"do": "wait 1000 ms", "lines": lines, "kept": rows, "cancels": 99},
                    {"do": "screen control", "lines_before": lines, "lines": control_after, "cancels": 99}]
        self.assertEqual(run.expect_q3b(dumps(), {}, "wj-ia-300"), [])
        # A change in a region other than the kept list counts too.
        changed = run.expect_q3b(dumps(changed=True), {}, "wj-ia-300")
        self.assertEqual(len(changed), 1)
        self.assertIn("cancel step 2 changed the screen", changed[0])
        # The negative control: a run whose two reads cannot see a change fails.
        blind = run.expect_q3b(dumps(control_after=lines), {}, "wj-ia-300")
        self.assertEqual(blind, ["the negative control's screen change was not counted; the two reads do not see the screen"])
        no_before = dumps()
        del no_before[2]["lines_before"]
        self.assertEqual(run.expect_q3b(no_before, {}, "wj-ia-300"), ["a cancel or control step's dump has no screen read before it"])
        self.assertEqual(len(run.expect_q3b(dumps(rows=kept[1:]), {}, "wj-ia-300")), 1)
        self.assertTrue(run.expect_q3b(dumps(), {}, "ia-40"))
        script = json.loads(text(SHELL / "d02_scripts" / "q3b.json"))
        self.assertEqual(script["steps"][-1], {"screen_control": True})
        # The cancel goes through the host, with the jobs' clock held; nothing compares only the kept list.
        driver = text(PROJECT / "D02" / "ShellJumble.cs")
        self.assertIn("_cancels += host.CancelOlder();", driver)
        self.assertIn("_screenBefore = ScreenText.Of(_frame);", driver)
        self.assertNotIn("kept.Cancel(", driver)
        self.assertIn("if (Paused) return;", host)


class D02Covers(unittest.TestCase):
    """B11: the covers script's expectation reads the record as CapCovers does, with the word record's heads, and it
    fails on a hover that marked the cap map or on a focus key without the sample's count."""

    def test_the_covers_expectation_follows_the_record(self):
        run = shell_module("d02_run")
        self.assertIn("covers", run.ON_FIXTURE)
        script = json.loads(text(SHELL / "d02_scripts" / "covers.json"))
        self.assertEqual(len(script["steps"]) + 1, len(run.COVERS_STEPS))
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "CapCovers.cs")
        words = {s["id"]: s["text"] for s in json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "jumble-words.json"))["sentences"]}
        for key in ("covers.covered_by", "covers.covers", "covers.undefined"):
            self.assertIn(f'("{words[key]} · "', model)
        samples = ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "wj-ia-300"
        record = json.loads(text(samples / "cap-150.json"))
        lines = run.covers_lines(record)
        self.assertEqual(lines[0], "The 80 caps that meet cap C151 · at least 10 aligned face pieces a side")
        self.assertTrue(lines[1].startswith("covered by · 36 of 80 answered: C9 C11 C15 "))
        self.assertEqual(lines[2], "covers · 0 of 3 answered")
        self.assertTrue(lines[3].startswith("undefined · 77 (blocked): covers · C9 C11 C15 "))
        style = json.loads(text(samples / "style.json"))
        lattice = style["lattice_domain"]
        n4 = sum(r["count"] for r in style["rows"] if r["heights"][0] >= 4)
        nd = sum(r["count"] for r in style["rows"] if r["domain"] == lattice)
        marks = "|150|" + ",".join(map(str, range(80))) + "|"

        def dumps(hover_marks=marks, straddlers="Straddlers · 0"):
            out = [{"do": do, "lines": []} for do in run.COVERS_STEPS]
            out[7].update(covers=lines, map_marks=marks, lines=[["view:Local", "▾ Cap covers · 80"], ["view:Local", lines[0]]])
            out[9].update(inspect="cap C9 · blocked · N_c undefined", map_marks=hover_marks)
            for step, key, focused in ((13, f"Height ≥ 4 · {n4:,}", "jumble.height"),
                                       (17, f"Domain {lattice} (lattice) · {nd:,}", "jumble.domain"),
                                       (21, straddlers, "jumble.straddlers")):
                out[step]["focus"] = [f"{key} | focused {focused} | Normal"] * 2
            return out
        self.assertEqual(run.expect_covers(dumps(), {}, "wj-ia-300"), [])
        self.assertEqual(len(run.expect_covers(dumps(hover_marks="|150||8"), {}, "wj-ia-300")), 1)
        self.assertEqual(len(run.expect_covers(dumps(straddlers="Straddlers · 12"), {}, "wj-ia-300")), 2)
        self.assertTrue(run.expect_covers(dumps(), {}, "ia-40"))

    def test_the_host_carries_the_three_focus_rows_and_no_new_key(self):
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        for row in ("jumble.focus.straddlers", "jumble.focus.domain", "jumble.focus.height"):
            self.assertIn(f'"{row}"', host)
        rows = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "command-rows-d02.json"))["commands"]
        ids = {row["id"] for row in rows}
        self.assertTrue({"jumble.focus.straddlers", "jumble.focus.domain", "jumble.focus.height"} <= ids)
        # The predicates join the existing cycling key (ADR-D01.46): the layer keys bind no new key.
        keys = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "Gallery.cs")
        self.assertIn("LayerPredicates", keys)
        self.assertNotIn("HostKeys", keys)


class D02Repair(unittest.TestCase):
    """B12: the repair script's expectation follows the record, the list takes its own keys in the shell (no digit
    reaches the session while it has focus), and the words are the word record's."""

    def test_the_repair_expectation_follows_the_record(self):
        run = shell_module("d02_run")
        self.assertIn("repair", run.ON_FIXTURE)
        script = json.loads(text(SHELL / "d02_scripts" / "repair.json"))
        self.assertEqual(len(script["steps"]) + 1, len(run.REPAIR_STEPS))
        record = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "wj-ia-300" / "cap-150.json"))
        rows = record["repair_list"]["completed"]["rows"]
        moving = {s["row"]: s for s in record["repair_steps"]}[2]["moving_sets"][1]["count"]
        local = [["view:Local", f"▾ Repair list · {len(rows)}"]] + [["view:Local", c] for c in
                 ("#", "first turn", "neighbour's turn", "last turn", "ΔN", "1", "C151(ad)(bc)", "C92(0ca) 120°", "C151(ad)(bc)", "-434")]

        letters = {s["row"]: s for s in record["repair_steps"]}[2]["letters"]
        # The dump's word holds the caps' IDs; Local shows the same letters as turns.
        staged, shown = ("[" + " ".join(write(cap, item) for cap, item in letters) + "]"
                         for write in (lambda cap, item: f"{cap}·{item}", run.menu_turn))

        def dumps(picks=(2,), opened_focus=0, unasked=0, said=shown):
            out = [{"do": do, "lines": []} for do in run.REPAIR_STEPS]
            out[7].update(lines=local, repair={"rows": len(rows), "focused": opened_focus, "step": "", "picks": []},
                          stage={"word": "", "bar": "", "spans": 0, "records": 0, "asked": 0, "unasked": 0})
            out[12]["repair"] = {"rows": len(rows), "focused": 2, "step": "Repair 1 of 3", "picks": []}
            out[14].update(repair={"rows": len(rows), "focused": 2, "step": "Repair 2 of 3", "picks": []},
                           lines=[["view:Local", f"Repair 2 of 3 · moving {moving:,}"]])
            out[16]["repair"] = {"rows": len(rows), "focused": 2, "step": "Repair 2 of 3", "picks": list(picks)}
            out[16]["stage"] = {"word": staged, "bar": "Whole repair only", "spans": 1, "records": 1, "asked": 3, "unasked": unasked}
            out[16]["lines"] = [["view:Local", "Whole repair only"], ["view:Local", "Staged: " + said]]
            out[16]["status_patterns"] = {"sample": False, "statuses": {"preview": {"source": "fed", "count": moving}}}
            out[run.REPAIR_STEPS.index("wait 801 ms")].update(
                repair={"focused": 10, "step": "Repair 2 of 3"}, overlay={"layer": "None", "outline_entries": 0},
                lines=[["view:Local", "Repair 2 of 3 · moving set not recorded in this sample, which keeps rows 1 to 9"]])
            out[run.REPAIR_STEPS.index("wait 802 ms")]["focus_layer"] = {"line": "moved unavailable for this sample"}
            out[-1]["focus_layer"] = {"line": f"{moving:,} of 177,120 pieces"}
            return out
        self.assertEqual(run.expect_repair(dumps(), {}, "wj-ia-300"), [])
        self.assertEqual(len(run.expect_repair(dumps(opened_focus=1), {}, "wj-ia-300")), 1)
        self.assertEqual(len(run.expect_repair(dumps(picks=()), {}, "wj-ia-300")), 1)
        # B13: an unasked act on the boundary ledger fails the run.
        self.assertEqual(len(run.expect_repair(dumps(unasked=1), {}, "wj-ia-300")), 1)
        wrong = dumps()
        wrong[run.REPAIR_STEPS.index("wait 801 ms")]["overlay"]["trace_cap"] = 150
        self.assertEqual(len(run.expect_repair(wrong, {}, "wj-ia-300")), 1)
        self.assertEqual((staged, shown), ("[150·1 215·21 150·1]", "[C151(ad)(bc) C216(0a)(bd) 180° C151(ad)(bc)]"))
        self.assertEqual(len(run.expect_repair(dumps(said=staged), {}, "wj-ia-300")), 1)

    def test_the_repair_key_route_expectation(self):
        """B32 findings: repair-keys opens the list by its palette row, with the keys and no row focused or staged."""
        run = shell_module("d02_run")
        self.assertIn("repair-keys", run.ON_FIXTURE)
        result = json.loads(text(run.SAMPLES / "wj-ia-300" / "cap-150.json"))["repair_list"]["completed"]
        rows, cells = result["rows"], run.repair_cells(result)
        # A menu that is not the pinned one, or its items in another order, keeps the items' numbers.
        self.assertEqual(cells[0], ["1", "C151(ad)(bc)", "C92(0ca) 120°", "C151(ad)(bc)", "-434"])
        other = {**result, "parameters": {**result["parameters"], "order_digest": "0" * 64}}
        self.assertEqual(run.repair_cells(other)[0], ["1", "C151 item 1", "C92 item 50", "C151 item 1", "-434"])
        script = json.loads(text(SHELL / "d02_scripts" / "repair-keys.json"))
        self.assertEqual(len(script["steps"]), max(run.REPAIR_KEYS_AT.values()))

        def dumps(key_focus="LocalBody_repair_list", picks_early=()):
            out = [{"lines": [], "repair": {}, "stage": {"spans": 0, "unasked": 0}} for _ in range(len(script["steps"]) + 1)]
            at = run.REPAIR_KEYS_AT
            local = [["view:Local", f"▾ Repair list · {len(rows)}"]] + [["view:Local", cell] for row in cells for cell in row]
            out[at["opened"]].update(lines=local, repair={"rows": len(rows), "focused": 0, "key_focus": key_focus,
                                                          "picks": list(picks_early)})
            out[at["arrowed"]]["repair"] = {"rows": len(rows), "focused": 2, "picks": []}
            out[at["digit"]].update(repair={"picks": [2]}, stage={"spans": 1, "unasked": 0})
            out[at["digit"]]["status_patterns"] = {"sample": False, "statuses": {"preview": {"source": "fed", "count": 1}}}
            # D02-07: the second pick replaces the first; D02-02: the word is row 1's witness at cap 150.
            out[at["staged"]].update(repair={"picks": [2, 1]}, stage={"spans": 1, "word": "[150·1 91·50 150·1]", "unasked": 0})
            for key in ("folded", "reopened"):
                out[at[key]].update(repair={"focused": 0, "step": ""}, overlay={"layer": "CutTrace"})
            return out
        self.assertEqual(run.expect_repair_keys(dumps(), {}, "wj-ia-300"), [])
        self.assertEqual(len(run.expect_repair_keys(dumps(key_focus="Query"), {}, "wj-ia-300")), 1)
        self.assertEqual(len(run.expect_repair_keys(dumps(picks_early=(1,)), {}, "wj-ia-300")), 1)
        appended = dumps()
        appended[run.REPAIR_KEYS_AT["staged"]]["stage"] = {"spans": 2, "word": "[150·1 215·21 150·1] [150·1 91·50 150·1]",
                                                           "unasked": 0}
        self.assertEqual(len(run.expect_repair_keys(appended, {}, "wj-ia-300")), 1)
        wrong = dumps()
        wrong[run.REPAIR_KEYS_AT["reopened"]]["repair"]["focused"] = 2
        self.assertEqual(len(run.expect_repair_keys(wrong, {}, "wj-ia-300")), 1)

    def test_only_the_pick_handler_stages(self):
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertEqual(host.count("Stage.Stage("), 1)
        pick = host[host.index("public void Pick(RepairRow row, UserEvent asked)"):]
        self.assertIn("Stage.Stage(Repair, row, RepairSteps, asked, Origin.Solver);", pick[:pick.index(chr(10) + "    }")])
        ui = "".join(text(path) for path in (ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui").glob("*.cs"))
        self.assertEqual(ui.count(".Stage("), 1)
        lists = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleLists.cs")
        self.assertIn('Picked?.Invoke(focused, UserEvent.Key("Enter"))', lists)
        # C2-1's nit: a UserEvent is made only by an input handler, in the list control.
        app = ROOT / "tools" / "looklab" / "app"
        makers = sorted(path.name for path in app.rglob("*.cs") if "UserEvent.Key(" in text(path) or "UserEvent.Click(" in text(path))
        # AdrP1Ui.cs and P6MacrosUi.cs are checks of the lab that play the person. The build of the shell takes the files of
        # app/Live by name, and these are none of them.
        # P2's four controls make theirs in the press of a button and in _GuiInput: the slider, the chip, Commit with Cancel,
        # and Look with Close beside what holds a turn back. P6's shelf makes them in the press of a tile, of a key on it
        # and of a button, PageRows in the press of each button of a page, the sockets in the keys of their fields, and the
        # layer of the hand in the press, the wheel and the keys that it takes. P7's box makes them in the press of a file.
        self.assertEqual(makers, ["AdrP1Ui.cs", "BeforeAfter.cs", "CapFactsView.cs", "CheckLine.cs", "ClaimPageView.cs", "CommitPart.cs", "FileBoxPanel.cs", "HeldLineUi.cs", "JumbleHost.cs",
                                  "JumbleLists.cs", "MakePages.cs", "P6MacrosUi.cs", "PageRows.cs", "PieceFilterUi.cs", "SettingsPage.cs", "ShelfPages.cs",
                                  "ShelfView.cs", "SocketsPage.cs", "StencilLayer.cs", "StepsRowView.cs", "TwistDialView.cs"])
        taken = re.search(r"^LIVE_FILES = \((.*?)\)$", text(SHELL / "build_shell.py"), re.M).group(1)
        self.assertIn('"LabSolve.cs"', taken)
        for check in ("AdrP1Ui.cs", "P6MacrosUi.cs", "P6Solve.cs"):
            self.assertNotIn(check, taken)
        # The host makes them only for the palette's Enter: on filter.apply, and (B32 findings) on the repair list's
        # focus and stage rows, where the solver names the row; the focus layer editor makes its Apply click.
        host_text = text(app / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertEqual(host_text.count("UserEvent."), 3)
        self.assertEqual(host_text.count('UserEvent.Key("palette Enter")'), 3)
        self.assertIn('case "filter.apply": Filter?.Apply(UserEvent.Key("palette Enter"));', host_text)

    def test_a_whole_repair_commits_in_one_word_commit_call(self):
        """D02-01: the product never commits a repair a twist at a time. Commit sends the whole word in one call of the
        word commit row, with the arguments one model function assembles in the row's form; the word is one engine
        revision, so LF1's pending sends cover it and History gets one entry; without the row Commit is off with its
        reason, which the preview script expects. D02-06: the preview's check reads the marks the status drawing reads."""
        preview = text(PROJECT / "D02" / "ShellPreview.cs")
        self.assertNotIn("jumble.twist.menu", preview)
        self.assertNotIn("PreviewArgs(", preview)
        # K2 P4-02: the call goes through the session's gate, with the solver's action behind it, and by no other way.
        self.assertEqual(preview.count("library.Invoke("), 0)
        # K2 P4-05: the preview's word names the row: the word commit row for a menu word, the host's own one for a program's word.
        self.assertEqual(preview.count("send(row, args, asked)"), 1)
        self.assertIn("(row, args) == (word.Row, word.Args) ? current.Make(word, go) : go();", preview)
        self.assertIn("string? error = WordCommit.Refused(sent);", preview)
        self.assertIn("protectedPieces: () => ShellStatus.ProtectedPieces, wordCommit: () => wordCommit ? null : WordCommit.Missing", preview)
        self.assertIn("wordCommit = library.Palette(host) == HostLibrary.Ok && WordCommit.Offered(library.Answer(host));", preview)
        self.assertIn('json.WriteBoolean("word_commit", current.wordCommit);', preview)
        self.assertIn('committed(Model.Pending is { } shown ? string.Join(" ", shown.Moves) : "", now);\n                ShellStyle.Committed(now);', preview)
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "RepairPreview.cs")
        self.assertEqual(model.count("WordCommit.Args("), 1)
        self.assertIn("public string CommitRow => Foreign?.Row ?? WordCommit.Row;", model)
        self.assertIn('public const string Row = "jumble.word.commit";', model)
        for field in ('json.WriteNumber("cap", letters[i].Cap);', 'json.WritePropertyName("letter");',
                      'json.WritePropertyName("revision");', 'json.WriteString("post", post);', 'json.WriteStartArray("orbits");'):
            self.assertIn(field, model)
        run = shell_module("d02_run")
        self.assertIn(f'public const string Missing = "{run.WORD_COMMIT_MISSING}";', model)
        status = text(PROJECT / "D02" / "ShellStatus.cs")
        self.assertIn("internal static IEnumerable<int> ProtectedPieces => Marks.SelectMany(set => set);", status)

    def test_the_live_repair_list_answers_the_active_request(self):
        """D02-08: the shell's list is the record's answer to the request for the named cap at the bound state; the
        host refuses a result for another cap, state, menu pin, tie rule or contract revision."""
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("RepairListModel.Answering(record, revision, RepairVariant, RequestSource is { } request ? request(requested) : null)", host)
        self.assertNotIn("RepairListModel.From(", host)
        self.assertIn("host.RequestSource = ShellJumble.Request;", text(PROJECT / "ShellChrome.cs"))
        self.assertIn("RepairRequest.Session(states, cap, StateDigest)", text(PROJECT / "D02" / "ShellJumble.cs"))

    def test_every_staging_entry_admits_its_origin(self):
        """C2-6: the preview, the repair stage and typed twists take a required origin and admit it themselves, with
        the session's own flag; no caller passes a solving flag in."""
        model = ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model"
        boundary, session = text(model / "Boundary.cs"), text(model / "Session.cs")
        self.assertIn("public SealedSpan? Stage(RepairListModel list, RepairRow row, RepairSteps steps, UserEvent? asked, Origin origin)", boundary)
        self.assertIn("public bool Type(Letter letter, Origin origin)", boundary)
        self.assertIn("internal void Type(Letter letter)", boundary)
        self.assertIn("string? refusal = PreviewAdmission.Admit(origin, solvingSession());", boundary)
        self.assertIn("public Preview Show(Origin origin, string statement,", session)
        self.assertIn("if (Admit(origin, SolvingSession?.Invoke() ?? true) is string refused)", session)
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn("new RepairStage(Ledger, () => Source.State.SessionKind == JumbleSessionKind.Solving)", host)
        # Admission is called only by the staging entries and the tests, never with a flag a caller chose.
        callers = sorted(path.name for path in (ROOT / "tools" / "looklab" / "app").rglob("*.cs") if "Admit(" in text(path))
        self.assertEqual(callers, ["Boundary.cs", "Session.cs"])

    def test_the_list_takes_its_own_keys_and_the_words_are_the_record(self):
        frame = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("is LineEdit or TextEdit or IOwnKeys", frame)
        lists = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleLists.cs")
        self.assertIn("public sealed partial class RepairListControl : VBoxContainer, IOwnKeys", lists)
        self.assertIn("public sealed partial class CapMapControl : Control, IOwnKeys", text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "CapMapControl.cs"))
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "RepairList.cs")
        words = {s["id"]: s for s in json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "jumble-words.json"))["sentences"]}
        self.assertIn('"' + words["repair.whole"]["text"] + '"', model)
        self.assertIn('public const string Context = "repair.list.focused";', model)
        # The preview's step keys walk a row's steps: view.preview.scrub is Left and Right in the keymap, and Home and End go to its ends.
        keymap = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "keymap.json"))
        scrub = sorted(b["key"] for b in keymap["bindings"] if b.get("command") == "view.preview.scrub")
        self.assertEqual(scrub, ["End", "Home", "Left", "Right"])
        self.assertIn('case Key.Left: scrub.Scrub("back"); break;', lists)
        self.assertIn('case Key.Right: scrub.Scrub("forward"); break;', lists)


class D02Rotation(unittest.TestCase):
    """The view rotation the owner asked for on 26 November 2026: with --d02 a right-button drag in the Global opening
    (right-drag rotates in 4D, the owner's binding of 1 December 2026) turns the core's 4D camera as Look Lab's drag
    does, a click stays a click, and without --d02 nothing changes."""

    def test_the_drag_turns_the_camera_only_with_d02(self):
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("var turned = !carried && D02.ShellJumble.On && (Turn(@event) | Pan(@event));", shell)
        self.assertIn("var global = _camera.Follow(input, InOpening);", shell)
        self.assertIn("if (D02.ShellJumble.On && (_camera.Dirty || turning.Dirty))", shell)
        self.assertEqual(shell.count("SetCamera("), 1)
        camera = text(PROJECT / "D02" / "ShellCamera.cs")
        # Look Lab's drag: x-w and y-w for the 4D camera, x-z and y-z for the layout spin, 0.004 rad per pixel.
        self.assertIn("public const double RadiansPerPixel = .004;", camera)
        # The owner's report of 26 November 2026: left-right was reversed. The core applies Q as it is, where Look
        # Lab's shader applies its transpose, so the x–w turn takes the opposite angle; the y–w turn keeps its own.
        self.assertIn("Rotate(Q, 0, 3, -ax);", camera)
        self.assertNotIn("Rotate(Q, 0, 3, ax);", camera)
        self.assertIn("Rotate(Q, 1, 3, ay);", camera)
        self.assertIn("public const float DragThreshold = 3;", camera)
        # The core reads a column-major float4x4 (sa2_interop.h's camera_matrix).
        self.assertIn("m[column * 4 + row] = (float)Q[row * 4 + column];", camera)
        self.assertIn("column-major float4x4", text(ROOT / "renderer" / "core" / "include" / "sa2_interop.h"))

    def test_the_rotate_expectation_needs_a_turn_per_drag_and_none_per_wait(self):
        run = shell_module("d02_run")
        steps = ["start", "wait 2000 ms", "drag 200 0 right", "wait 1000 ms", "drag 0 120 right", "wait 1000 ms"]

        # Each step's camera as ShellCamera.Turn builds it: the x–w turn by -ax, then the y–w turn by ay, column-major.
        # The drags are 200 and 120 pixels at 0.004 rad per pixel; `sign` 1 is the fix, -1 the reversed build.
        angles = [(0, 0), (0, 0), (.8, 0), (.8, 0), (.8, .48), (.8, .48)]

        def camera(ax, ay, sign):
            q = [[float(i == j) for j in range(4)] for i in range(4)]
            for a, angle in ((0, -sign * ax), (1, ay)):
                c, s = math.cos(angle), math.sin(angle)
                for j in range(4):
                    x, y = q[a][j], q[3][j]
                    q[a][j], q[3][j] = c * x - s * y, s * x + c * y
            return [q[row][column] for column in range(4) for row in range(4)]

        def dumps(turns, sign=1):
            return [{"do": do, "camera_turns": t, "lines": [], "camera": camera(ax, ay, sign)}
                    for do, t, (ax, ay) in zip(steps, turns, angles)]
        self.assertEqual(run.expect_rotate(dumps([0, 0, 1, 1, 2, 2]), {}, None), [])
        # The reversed build of 26 November 2026 fails on the rightward drag only.
        reversed_drag = run.expect_rotate(dumps([0, 0, 1, 1, 2, 2], sign=-1), {}, None)
        self.assertEqual(len(reversed_drag), 1)
        self.assertIn("rightward drag moved the near side left", reversed_drag[0])
        no_camera = dumps([0, 0, 1, 1, 2, 2])
        del no_camera[3]["camera"]
        self.assertEqual(run.expect_rotate(no_camera, {}, None), ["a step's dump has no camera"])
        self.assertEqual(len(run.expect_rotate(dumps([0, 0, 0, 0, 1, 1]), {}, None)), 1)
        self.assertEqual(len(run.expect_rotate(dumps([0, 0, 1, 2, 3, 3]), {}, None)), 1)
        self.assertTrue(run.expect_rotate(dumps([0, 0, 1, 1, 2, 2])[:5], {}, None))
        self.assertTrue((SHELL / "d02_scripts" / "rotate.json").is_file())


class D02Zoom(unittest.TestCase):
    """The wheel zoom the owner asked for on 26 November 2026 ("我现在没法zoom in"): with --d02 the wheel zooms the view
    under the pointer, wheel up in, within 0.5 to 16 times the opening zoom (the owner's item of 1 December 2026 raised
    the 4), and it takes no focus."""

    def test_wheel_up_zooms_in_within_the_limits(self):
        zoom = text(PROJECT / "D02" / "ShellZoom.cs")
        self.assertIn("public const double Step = 1.1;", zoom)
        self.assertIn("public const double MinFactor = .5;", zoom)
        self.assertIn("public const double MaxFactor = 16;", zoom)
        # The direction: wheel up multiplies the zoom by Step (> 1), and the core draws a larger picture for a larger
        # zoom (clip.xy = p.xy * zoom).
        self.assertIn("Wheel(view, button.ButtonIndex == MouseButton.WheelUp ? notches : -notches);", zoom)
        self.assertIn("Math.Clamp(before * Math.Pow(Step, notches), MinFactor, MaxFactor)", zoom)
        self.assertIn("result.clip = float4(p.x*zoom/aspect, p.y*zoom,", text(ROOT / "renderer" / "core" / "shaders" / "geometry.hlsl"))
        # The wheel never reaches the focus hand-back: no focus, no foreground, no window call.
        for word in ("GrabFocus", "GaveBack", "Foreground", "D02Window", "DisplayServer"):
            self.assertNotIn(word, zoom)

    def test_the_shell_zooms_the_view_under_the_pointer(self):
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("if (D02.ShellJumble.On && D02.ShellJumble.Zoom.Follow(@event, ViewAt))", shell)
        # Global in its opening; Local (B18c) in its drawn pane, through the pane layout's hit.
        self.assertIn("private ulong? ViewAt(Vector2 point)\n", shell)
        self.assertIn('ViewPanes.Hit(layout, (int)point.X, (int)point.Y) is { View: "Local" }', shell)
        self.assertIn("D02.ShellShape.ApplyZoom(library, _host, view, D02.ShellJumble.Zoom.Factor(view))", shell)
        shape = text(PROJECT / "D02" / "ShellShape.cs")
        self.assertIn("JumbleViews.OpeningZoom(opening[3], view == HostLibrary.View ? _sheetAspect : null)", shape)
        self.assertIn("shape[3] = (float)Math.Min(zoom * factor, CoreZoomMax);", shape)
        self.assertIn("public const float CoreZoomMax = 64f;", shape)
        # The opening shape goes through Set, so the zoom scales the view's own opening zoom.
        self.assertIn("ShellJumble.On ? Set(library, host, HostLibrary.View, Read(OpeningPath())) : HostLibrary.Ok;", shape)

    def test_the_zoom_expectation_pins_the_direction(self):
        run = shell_module("d02_run")
        factors = [1, 1, 1.1 ** 3, 1.1 ** 3, 1.1 ** -2, 1.1 ** -2, 16.0, 16.0]
        notches = [0, 0, 3, 3, 8, 8, 40, 40]

        def dumps(direction=1, factors=factors):
            drawn = [f ** direction for f in factors]
            for k in (2, 4, 6):
                drawn[k] = (drawn[k - 1] + drawn[k]) / 2
            return [{"do": do, "camera_turns": 0, "lines": [], "motion": {"zoom": {"target": target ** direction}},
                     "zoom": {"notches": n, "factor": f, "sent": 1.15 * f}}
                    for do, f, target, n in zip(run.ZOOM_STEPS, drawn, factors, notches)]
        self.assertEqual(run.expect_zoom(dumps(), {}, None), [])
        # A build whose wheel up zoomed out fails on the direction.
        reversed_wheel = run.expect_zoom(dumps(direction=-1), {}, None)
        self.assertTrue(any("wheel up zoomed out" in problem for problem in reversed_wheel), reversed_wheel)
        # A build without the upper limit fails at the forty notches.
        unclamped = run.expect_zoom(dumps(factors=factors[:6] + [1.1 ** 38, 1.1 ** 38]), {}, None)
        self.assertTrue(any("not 16.0000" in problem for problem in unclamped), unclamped)
        no_sent = dumps()
        del no_sent[2]["zoom"]["sent"]
        self.assertEqual(run.expect_zoom(no_sent, {}, None), ["a step's dump has no zoom sent to the core"])
        turned = dumps()
        turned[4]["camera_turns"] = 1
        self.assertIn("the wheel turned the camera", run.expect_zoom(turned, {}, None))
        self.assertTrue((SHELL / "d02_scripts" / "zoom.json").is_file())



class D02FocusLayer(unittest.TestCase):
    """The Focus layer, the 0.4 Piece Filter in the default view (owner, 26 November 2026: "Focus layer加别名就行"):
    ADR-D01's word on screen, "piece filter" a palette alias, exact counts before apply, and nothing narrowed."""

    def test_the_word_is_focus_layer_and_piece_filter_an_alias(self):
        design = ROOT / "tools" / "looklab" / "data" / "design"
        labels = json.loads(text(design / "command-labels.json"))
        rows = ("filter.open", "filter.preview", "filter.apply", "filter.edit", "filter.preset", "filter.save", "filter.load",
                "structure.filter.compose")
        for row in rows:
            self.assertIn("focus layer", labels["labels"][row].lower())
            self.assertNotIn("filter", labels["labels"][row].lower())
            self.assertIn("piece filter", labels["aliases"][row])
        commands = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "Commands.cs")
        # The acceptance run of 8 December 2026 (A6): a query's words match the starts of the words of the label and the
        # aliases, the shipped search words among them, so "piece filter" still finds the rows; a part of a word no longer does.
        self.assertIn("List<string> words = Words(row.Label); words.AddRange(Words(row.Alias)); words.AddRange(Words(row.Shipped));", commands)
        ui = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "PieceFilterUi.cs")
        self.assertIn('public const string Words = "Focus layer =";', ui)
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        self.assertIn('global.Tools.AddChild(new FocusLayerEntry(OpenFilter));', host)

    def test_the_filter_never_narrows_the_model(self):
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "PieceFilter.cs")
        # It reads pose rows and makes a focus layer; it names no totals, protection, collateral, key or label.
        for word in ("Totals", "Protection", "Collateral", "Keymap", "Bind(", "Relabel", "Readout"):
            self.assertNotIn(word, model)
        self.assertIn("public PredicateLayer? Layer()", model)
        self.assertIn('if (asked == null) return "a filter applies only on the solver' + chr(39) + 's key or click";', model)

    def test_the_focus_layer_expectation_counts_from_the_rows(self):
        run = shell_module("d02_run")
        self.assertIn("focus-layer", run.ON_FIXTURE)
        off, total = run.pose_count("wj-ia-300", lambda d, h, lattice: d != lattice)
        both, _ = run.pose_count("wj-ia-300", lambda d, h, lattice: d != lattice and h >= 4)
        inside = run.load(run.SAMPLES / "wj-ia-300" / "cap-150.json")["masks"]["inside"]["count"]
        self.assertEqual((off, total, both), (120343, 177120, 3128))

        def dumps(first_line=f"{off:,} of {total:,} pieces · replace · live query · rev 300", final=f"= not lattice and height >= 4 · {both:,}"):
            def layer(line="", keys=()):
                return {"entry": "Focus layer =", "dock": "focus_layer.editor", "editor_focused": True, "line": line,
                        "expression": "", "keys": list(keys)}
            palette = [["overlay:CommandPalette", label] for label in ("Open focus layer", "Preview focus layer counts", "Apply focus layer")]
            return [{"do": "start", "lines": []},
                    {"do": "wait 801 ms", "lines": [], "focus_layer": layer(first_line), "tint": {"modes": ["none", "none"]}},
                    {"do": "wait 802 ms", "lines": [], "focus_layer": layer(keys=[f"= not lattice · {off:,}"]),
                     "tint": {"modes": ["dimmed", "none"]}},
                    {"do": "wait 503 ms", "lines": [], "focus_layer": layer(keys=[f"= not lattice · {off:,}"])},
                    {"do": "wait 804 ms", "lines": [], "focus_layer": layer(f"{both:,} of {total:,} pieces · intersect · live query · rev 300")},
                    {"do": "wait 805 ms", "lines": [], "focus_layer": layer(keys=[final]), "tint": {"modes": ["dimmed", "none"]}},
                    {"do": "wait 806 ms", "lines": palette, "focus_layer": layer()},
                    {"do": "wait 807 ms", "focus_layer": layer(f"{inside:,} of {total:,} pieces")},
                    {"do": "wait 808 ms", "focus_layer": layer(f"{inside:,} of {total:,} pieces")},
                    {"do": "wait 809 ms", "focus_layer": layer("rim C151 unavailable for this sample")}]
        self.assertEqual(run.expect_focus_layer(dumps(), {}, "wj-ia-300"), [])
        self.assertEqual(len(run.expect_focus_layer(dumps(first_line="120,000 of 177,120 pieces"), {}, "wj-ia-300")), 1)
        self.assertEqual(len(run.expect_focus_layer(dumps(final="= height >= 4 · 3,128"), {}, "wj-ia-300")), 1)
        wrong = dumps()
        wrong[2]["tint"]["modes"] = ["none", "none"]
        self.assertEqual(len(run.expect_focus_layer(wrong, {}, "wj-ia-300")), 1)
        wrong = dumps()
        wrong[1]["focus_layer"]["editor_focused"] = False
        self.assertEqual(len(run.expect_focus_layer(wrong, {}, "wj-ia-300")), 1)
        self.assertTrue((SHELL / "d02_scripts" / "focus-layer.json").is_file())


class D02Words(unittest.TestCase):
    """B25: the seed7001 script's expectation follows the word files and the sample totals, part by part."""

    def test_the_seed7001_expectation_follows_the_word_files(self):
        run = shell_module("d02_run")
        words = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "seed7001-words.json"))
        parts = words["parts"]
        self.assertEqual(len(parts), 9)
        self.assertEqual(parts[-1]["output_digest"], words["solved_digest"])
        done = [1, 2, 2, 3, 4, 5, 6, 7, 8, 9]
        counters = ["part 1 of 9", "part 2 of 9", "part 3 of 9, twist 0 of 1", "part 3 of 9"] + [f"part {k} of 9" for k in range(4, 10)]

        def dumps(crossing_early=False, digest_shift=0):
            out = [{"do": "start", "lines": []}]
            for i, (k, c) in enumerate(zip(done, counters)):
                n = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / parts[k - 1]["after"] / "totals.json"))["N"]
                solved = i == len(done) - 1
                out.append({"do": "wait 300 ms", "lines": [], "word": {
                    "length": "9 twists · alphabet I_a", "counter": c, "state": f"N {n:,} · state x", "panel_focused": True,
                    "signature": "35 slots undefined (the word leaves the lattice) · 9 twists · alphabet I_a",
                    "log": "Log tab: N = 0 · no residual ticks" if solved else f"Log tab: undefined band · N {n:,}",
                    "crossing": "On the lattice, ν = 0: labels pass to 600-cell-Full (reachable)" if solved or (crossing_early and i == 3) else "",
                    "digest": parts[min(8, k - 1 + digest_shift)]["output_digest"]}})
            return out
        self.assertEqual(run.expect_seed7001(dumps(), {}, None), [])
        self.assertTrue(any("before solved" in p for p in run.expect_seed7001(dumps(crossing_early=True), {}, None)))
        self.assertTrue(any("digest" in p for p in run.expect_seed7001(dumps(digest_shift=1), {}, None)))
        self.assertTrue((SHELL / "d02_scripts" / "seed7001.json").is_file())


class D02Nu(unittest.TestCase):
    """B26: the nu-band script runs on nu-c0's fixture in sample mode, and its expectation follows the catalogue."""

    def test_the_nu_band_expectation_follows_the_catalogue(self):
        run = shell_module("d02_run")
        self.assertIn("nu-band", run.ON_FIXTURE)
        self.assertIn("nu-band", run.IN_SAMPLE_MODE)
        want = run.nu_words("nu-c0")
        self.assertEqual(want["band"], "ν band: b8 b25 · O17 dial 0 of 5 · O28 dial 0 of 5 · 9 fixed dots")
        good = {"band": want["band"], "band_visible": True, "band_width": 640.0, "cells": list(range(35)), "rows": "36",
                "selected": "c35 · card5:MB2-5", "set": "0:1 35:1", "preview": want["preview"], "check": want["check"],
                "panel_focused": True}
        self.assertEqual(run.expect_nu_band([{"do": "wait 1000 ms", "nu": good}], {}, "nu-c0"), [])
        self.assertTrue(run.expect_nu_band([{"do": "wait 1000 ms", "nu": dict(good, set="0:1")}], {}, "nu-c0"))
        self.assertTrue(run.expect_nu_band([{"do": "wait 1000 ms", "nu": dict(good, band_visible=False)}], {}, "nu-c0"))
        self.assertTrue(run.expect_nu_band([{"do": "wait 1000 ms", "nu": dict(good, panel_focused=False)}], {}, "nu-c0"))
        self.assertTrue(run.expect_nu_band([{"do": "wait 1000 ms", "nu": good}], {}, "on-zero"))
        self.assertTrue(want["check"].startswith("ν after this set: b25 · c00×+1 c35×+1, "))
        self.assertTrue((SHELL / "d02_scripts" / "nu-band.json").is_file())

    def test_the_correction_states_are_on_zero_plus_their_letters(self):
        fixtures = shell_module("build_d02_fixtures")
        words = fixtures.words()
        catalogue = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / "corrections.json"))
        letters = {row["id"]: row["letters"] for row in catalogue["catalogue"]["corrections"]}
        for state, cid in fixtures.CORRECTION_STATES.items():
            totals = json.loads(text(ROOT / "tools" / "looklab" / "data" / "samples" / "jumble" / state / "totals.json"))
            self.assertEqual(words[state], letters[cid], state)
            self.assertEqual(totals["correction"]["letters"], letters[cid], state)
        self.assertEqual(fixtures.NOT_BUILT, {})


class D02Fit(unittest.TestCase):
    """The frame fits the window (owner, 26 November 2026: "看不到"): the fit scripts and their expectation."""

    def frame(self, **change):
        frame = {"window": [2000, 1200], "top_bar": [0, 0, 2000, 39], "left_dock": [0, 39, 324, 1161],
                 "right_dock": [1676, 39, 324, 1161], "bottom_dock": [324, 984, 1352, 216],
                 "global": [324, 231, 672, 673], "local": [1211, 231, 465, 673], "min": {}}
        frame.update(change)
        return [{"do": "wait 1000 ms", "frame": frame}]

    def test_the_fit_expectation_finds_what_lies_outside(self):
        run = shell_module("d02_run")
        self.assertEqual(run.expect_fit(self.frame(), {}, "wj-ia-300"), [])
        self.assertTrue(any("local lies outside" in p for p in run.expect_fit(self.frame(local=[1850, 231, 465, 673]), {}, None)))
        self.assertTrue(any("under ADR-D01's 0.2" in p for p in run.expect_fit(self.frame(local=[1211, 231, 100, 673]), {}, None)))
        self.assertTrue(any("not on screen" in p for p in run.expect_fit([{"do": "x", "frame": {"window": [2000, 1200]}}], {}, None)))
        low = self.frame(bottom_dock=[324, 984, 1352, 400])
        self.assertTrue(run.expect_fit(low, {}, None))
        self.assertEqual(run.EXPECT["fit-1280"](low, {}, None), [], "the small window checks the width only")
        for name, size in (("fit-2000", "2000x1200"), ("fit-1280", "1280x720")):
            script = json.loads(text(SHELL / "d02_scripts" / f"{name}.json"))
            self.assertEqual(script["resolution"], size)
            self.assertIn(name, run.ON_FIXTURE)

    def test_the_frame_folds_and_scrolls_instead_of_widening(self):
        frame = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "ChromeFrame.cs")
        self.assertIn("public HFlowContainer Tools", frame)
        self.assertIn("public VBoxContainer Readouts", frame)
        self.assertIn("TopBarClip", frame)
        self.assertEqual(frame.count('Name = "DockScroll"'), 2)
        self.assertIn("public const float RightDockBelow = 1600, LeftDockBelow = 1440;", frame)
        readouts = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleReadouts.cs")
        self.assertIn("public sealed partial class ReadoutRow : HFlowContainer", readouts)

class D02TrackJ0(unittest.TestCase):
    """B33: J0 plants each defect in its own copy of the samples, replays seed 7001 through the host's fixture writer,
    reads every run's screens against the repository's samples, and writes the researcher's packet with a sealed key."""

    def test_the_session_and_the_defects_load_and_name_j0_rules(self):
        track = shell_module("track_j")
        session = track.load_j0_session()
        defects = track.load_defects([track.DEFECTS])
        self.assertEqual([d["id"] for d in defects], [f"opus-{n:02d}" for n in range(1, 11)])
        self.assertEqual({d["by"] for d in defects}, {"Opus"})
        self.assertEqual({entry["rule"] for entry in session["checks"]}, set(track.J0_CHECKS))
        self.assertEqual(set(track.J0_CHECKS), set(track.RULES))
        self.assertLessEqual({d["rule"] for d in defects}, set(track.J0_CHECKS))
        script, ops = track.expand(session["steps"], {}, track.J0_KINDS)
        self.assertTrue(all(set(step) <= {"chord", "text", "wait_ms", "open"} for step in script))
        self.assertEqual([step["open"] for step in script if "open" in step], ["cap_covers", "repair_list"])
        for entry in session["checks"]:
            at = entry.get("at", [])
            for ref in [r[0] if isinstance(r, list) else r for r in (at if isinstance(at, list) else [at])]:
                if ref != "start" and not ref.startswith("step "):
                    track.find(ops, ref)
        self.assertEqual(len(track.CLASSES), 15)
        self.assertLessEqual(set(track.NOT_PLANTABLE), set(track.CLASSES))
        self.assertTrue(all(track.NOT_PLANTABLE.values()), "each class J0 cannot plant names why")
        self.assertFalse({d["class"] for d in defects} & set(track.NOT_PLANTABLE))
        with workspace_fixture("d02-defects-") as temp:
            for defect in defects:
                folder = Path(temp) / defect["id"]
                files = track.plant(defect, folder)
                self.assertEqual(files, sorted({change["file"] for change in defect["change"]}))
                for name in files:
                    self.assertNotEqual(json.loads((folder / "samples" / name).read_text(encoding="utf-8")),
                                        json.loads((track.DATA / name).read_text(encoding="utf-8")), defect["id"])
                copied = {p.name for p in (folder / "samples").rglob("*.json")}
                self.assertFalse(copied & {"defects.json", "j0-session.json", "j1-session.json"})
                shutil.rmtree(folder)

    def test_a_change_must_change_its_value(self):
        track = shell_module("track_j")
        doc = {"rows": [{"n": -470, "s": "abc"}, {"n": 3, "s": "xyz"}]}
        track.plant_change(doc, {"path": ["rows", 0, "n"], "op": "negate"})
        track.plant_change(doc, {"path": ["rows"], "op": "swap", "i": 0, "j": 1})
        track.plant_change(doc, {"path": ["rows", 0, "s"], "op": "char", "at": 1, "to": "0"})
        track.plant_change(doc, {"path": ["rows", 1, "s"], "op": "set", "value": "new"})
        self.assertEqual(doc, {"rows": [{"n": 3, "s": "x0z"}, {"n": 470, "s": "new"}]})
        for change in ({"path": ["rows", 0, "s"], "op": "set", "value": "x0z"},
                       {"path": ["rows", 0, "s"], "op": "negate"},
                       {"path": ["rows", 0, "s"], "op": "char", "at": 1, "to": "0"},
                       {"path": ["rows", 0, "s"], "op": "char", "at": 9, "to": "q"},
                       {"path": ["rows", 0, "n"], "op": "grow"}):
            with self.assertRaises(ValueError, msg=change):
                track.plant_change(doc, change)
        import base64
        import zlib
        mask = {"data": base64.b64encode(zlib.compress(bytes([0b00000101, 0]))).decode("ascii"), "count": 2}
        flipped = track.flip_mask(mask, [0, 9])
        self.assertEqual(zlib.decompress(base64.b64decode(flipped["data"])), bytes([0b00000100, 0b00000010]))
        self.assertEqual(flipped["count"], 2)
        self.assertEqual(flipped["sha256"], hashlib.sha256(bytes([4, 2])).hexdigest())
        with self.assertRaises(ValueError):
            track.flip_mask(mask, [16])

    def test_the_replay_binds_each_word_and_checks_every_digest(self):
        track = shell_module("track_j")
        fixtures = shell_module("build_d02_fixtures")
        words = json.loads(track.WORDS.read_text(encoding="utf-8"))
        digest = {words["start"]: words["parts"][0]["input_digest"]}
        digest.update({part["after"]: part["output_digest"] for part in words["parts"]})

        def writer(fail):
            calls = []

            def write(path, state, letters, folder):
                calls.append(state)
                if fail(state, calls.count(state)):
                    raise fixtures.FixtureError(f"{state}: the writer exited with 1: ... (os error 32)")
                (folder / state).mkdir(parents=True, exist_ok=True)
                (folder / state / "fixture.json").write_text(json.dumps({"digest": digest[state]}), encoding="utf-8")
            return write

        with workspace_fixture("d02-replay-") as temp:
            done = track.replay(Path(temp) / "a", Path("writer"), writer(lambda state, n: False))
            self.assertEqual((done["bound"], done["words"], done["problems"]), (9, 9, []))
            done = track.replay(Path(temp) / "c", Path("writer"), writer(lambda state, n: state == "s7001-4"))
            self.assertEqual(done["bound"], 8, "word 4 fails; word 5's input digest is then not checked")
            self.assertIn("os error 32", done["rows"][3]["problem"])
            done = track.replay(Path(temp) / "b", Path("writer"), writer(lambda state, n: state == words["start"]))
            self.assertEqual(done["bound"], 9, "every word still binds")
            self.assertIn("does not bind", done["problems"][0])
            other = writer(lambda state, n: False)

            def wrong(path, state, letters, folder):
                other(path, state, letters, folder)
                if state == "s7001-2":
                    (folder / state / "fixture.json").write_text(json.dumps({"digest": "0" * 64}), encoding="utf-8")
            done = track.replay(Path(temp) / "d", Path("writer"), wrong)
            self.assertIn("not the word's output digest", done["rows"][1]["problem"])
            self.assertIn("input digest", done["rows"][2]["problem"])

    def test_total_n_flags_globals_n_as_the_sum_of_the_caps(self):
        """LF2: Global's total N is the state's own seam count, never the sum of the caps' N_c. A screen whose
        Global border reads the caps' sum (where it differs from the seam count) is flagged; one reading the seam
        count, with or without the change mark, is not."""
        track = shell_module("track_j")
        seams = track.sample("wj-ia-300", "totals.json")["N"]
        caps = sum(row["N_c"] for row in track.sample("wj-ia-300", "rim.json")["rows"] if row["status"] == "admissible")
        self.assertNotEqual(seams, caps, "the fixture must tell the two apart")

        def screen(n, mark=False):
            words = ["Global", "jumble", "N", *(["•"] if mark else []), str(n), "seam cells", "on grip", "84923"]
            return {"lines": [["frame", "N"], ["frame", "0"]] + [["view:Global", word] for word in words]}

        entry = {"at": ["step 1", "step 2"]}
        for mark in (False, True):
            self.assertEqual(track.J0_CHECKS["total-n"]([screen(seams, mark)] * 3, [], entry, "wj-ia-300"), [])
        faulted = track.J0_CHECKS["total-n"]([screen(seams), screen(caps), screen(caps, True)], [], entry, "wj-ia-300")
        self.assertEqual(len(faulted), 2)
        self.assertTrue(all("the sum of the caps' N_c" in problem for problem in faulted), faulted)
        other = track.J0_CHECKS["total-n"]([screen(seams), screen(seams + 1), screen(seams)], [], entry, "wj-ia-300")
        self.assertEqual(len(other), 1)
        self.assertNotIn("sum of the caps", other[0])
        missing = {"lines": [["view:Local", "N"], ["view:Local", str(seams)]]}
        self.assertEqual(track.J0_CHECKS["total-n"]([screen(seams), missing, missing], [], entry, "wj-ia-300"),
                         ["step 1: Global's border shows no N", "step 2: Global's border shows no N"])

    def test_the_repair_list_reads_past_the_column_rows_state_glyph(self):
        """J0's clean runs at a280229a: ADR-D01.25's check-state glyph ends the Repair list's column row, so the rows
        start one cell later; read past it, and still read no rows behind anything else."""
        track = shell_module("track_j")
        want = track.repair_record("wj-ia-300", 150)
        self.assertEqual(want[0], (("C151(ad)(bc)", "C92(0ca) 120°", "C151(ad)(bc)"), -434))
        self.assertEqual(len({turns for turns, _ in want}), len(want), "the shown turns tell the rows apart")

        def dump(after_columns):
            lines = ["▾ Repair list · %d" % len(want), "#", "first turn", "neighbour's turn", "last turn", "ΔN", *after_columns]
            for n, (turns, dn) in enumerate(want, 1):
                lines += [str(n), *turns, str(dn)]
            return {"lines": [["view:Local", text] for text in lines], "repair": {"rows": len(want), "focused": 0}}

        for glyph in (None, "Done", "Running", "Error", "Run again"):
            screen = dump([glyph] if glyph else [])
            self.assertEqual(track.repair_shown(screen)[0], len(want))
            self.assertEqual(len(track.repair_shown(screen)[1]), len(want), repr(glyph))
            for check in ("repair-rows", "repair-order", "delta-n"):
                self.assertEqual(track.J0_CHECKS[check]([screen] * 10, [], {"at": [["step 9", 150]]}, "wj-ia-300"),
                                 [], (check, repr(glyph)))
        self.assertEqual(track.repair_shown(dump(["?"]))[1], [], "only the state glyph is read past")
        self.assertEqual(track.repair_shown(dump(["Done", "Done"]))[1], [], "and only one of it")

    def test_j0_scores_the_runs_and_seals_the_packet_key(self):
        track = shell_module("track_j")
        session = {"format": track.J0_FORMAT, "state": "wj-ia-300", "resolution": "1280x720",
                   "steps": [{"wait_ms": 10}], "checks": [{"rule": "digest"}, {"rule": "covers"}]}
        defects = [{"id": f"opus-{n:02d}", "by": "Opus", "class": track.CLASSES[0], "rule": rule,
                    "change": [{"file": "jumble/wj-ia-300/cap-150.json", "op": "swap", "i": 0, "j": 1,
                                "path": ["repair_list", "completed", "rows"]}]}
                   for n, rule in ((1, "digest"), (2, "covers"), (3, "repair-order"))]
        shows = {"opus-01": "digest", "opus-02": "digest", "opus-03": None}

        def checks(rule):
            return lambda dumps, ops, entry, state: [f"{rule} differs"] if dumps[0].get("bad") == rule else []

        def player(label, data, runs, build, session, script, leak=None):
            self.assertTrue((data / "samples" / "jumble" / "states.json").is_file())
            return [{"do": "start", "bad": shows.get(label), "window": label, "text": leak or "a screen"},
                    {"do": "wait 10", "window": 1}], []

        def replayer(root, writer):
            return {"bound": 9, "words": 9, "start": "s7001-0", "rows": [], "problems": []}

        with workspace_fixture("d02-j0-") as temp, \
                unittest.mock.patch.dict(track.J0_CHECKS, {"digest": checks("digest"), "covers": checks("covers")}):
            out = Path(temp)
            code, record = track.j0(session, defects, out / "a", None, player=player, replayer=replayer, nonce="n1")
            self.assertEqual(code, 1, "three planted is under 20")
            self.assertEqual((record["planted"], record["caught_driver"], record["caught_any"]), (3, 1, 1))
            self.assertEqual([(r["id"], r["caught_driver"], r["flagged"]) for r in record["defects"]],
                             [("opus-01", True, ["digest"]), ("opus-02", False, ["digest"]), ("opus-03", False, [])])
            self.assertEqual((record["false_alarms"], record["run_problems"], record["packet"]["problems"]), ([], {}, []))
            root = out / "a" / "j0"
            key = json.loads((root / "sealed" / "key.json").read_text(encoding="utf-8"))
            self.assertEqual((key["format"], len(key["runs"]), record["packet"]["faulted"]), (track.KEY_FORMAT, 5, 3))
            packet = sorted(p.name for p in (root / "packet").iterdir())
            self.assertEqual(packet, sorted([f"run-{n:02d}.jsonl" for n in range(1, 6)] + ["rules.json", "steps.json"]))
            for name in packet:
                body = (root / "packet" / name).read_text(encoding="utf-8")
                self.assertNotIn("window", body)
                self.assertFalse([word for word in track.LEAKS if word in body.lower()], name)
            self.assertEqual(track.line_j0(record),
                             "M600_D02_J0_FAIL planted=3 caught_driver=1 caught_subagent=not_run caught_any=1 replay=9/9 "
                             "not_planted=14 reach=not_run driver=fail",
                             "F5, F7: the classes not planted and the reach half; D02-20: the driver's half")
            self.assertEqual(record["not_planted"], track.CLASSES[1:])
            report = (root / track.J0_REPORT).read_text(encoding="utf-8")
            self.assertIn("| opus-01 | Opus |", report)
            self.assertIn("reach=not_run", report)

            def light(defect, folder, source=None):
                """The later runs plant nothing: the run above copied and changed the real samples."""
                (folder / "samples" / "jumble").mkdir(parents=True)
                (folder / "samples" / "jumble" / "states.json").write_text("{}", encoding="utf-8")
                return sorted({change["file"] for change in defect["change"]})
            self.enterContext(unittest.mock.patch.object(track, "plant", light))

            # F3: the draw is seeded by the defects' digest and a nonce that only the sealed key keeps.
            self.assertEqual((key["nonce"], key["defects_sha256"]), ("n1", track.defects_digest(defects)))
            self.assertNotIn("seed", key)
            self.assertNotIn("nonce", record["packet"])
            labels = [truth["label"] for truth in key["runs"].values()]

            def draw(name, nonce):
                track.j0(session, defects, out / name, None, player=player, replayer=replayer, nonce=nonce)
                sealed = json.loads((out / name / "j0" / "sealed" / "key.json").read_text(encoding="utf-8"))
                return [truth["label"] for truth in sealed["runs"].values()]
            self.assertEqual(draw("same", "n1"), labels, "the same nonce draws the same packet")
            self.assertNotEqual(draw("other", "n2"), labels, "another nonce draws another packet")
            self.assertNotEqual(track.packet_seed("d", "n1"), track.packet_seed("d", "n2"))

            # F1, F7: a catch needs broken and the defect's rule; the answers' digest and the effort are recorded.
            effort = out / "effort.json"
            effort.write_text(json.dumps({"scripts": 2, "dumps": 10, "minutes": 60, "words": 1500}), encoding="utf-8")
            label = {run: truth["label"] for run, truth in key["runs"].items()}
            answers = {run: {"broken": label[run] in ("opus-02", "opus-03", "clean-1"),
                             "rules": ["covers"] if label[run] == "opus-02" else ["digest"]} for run in key["runs"]}
            (out / "answers.json").write_text(json.dumps(answers), encoding="utf-8")
            code, scored = track.score(out / "a", out / "answers.json", effort)
            self.assertEqual((code, scored["caught_subagent"], scored["caught_any"]), (1, 1, 2))
            first = scored["subagent"]
            self.assertEqual((first["wrong_rule"], first["missed"], first["over_cap"]), (1, 1, []),
                             "opus-03 said broken under another rule; opus-01 was not said broken")
            self.assertEqual(first["false_alarms"], [run for run in key["runs"] if label[run] == "clean-1"])
            self.assertEqual(first["answers_sha256"], hashlib.sha256((out / "answers.json").read_bytes()).hexdigest())
            self.assertEqual(first["effort"], {"scripts": 2, "dumps": 10, "minutes": 60, "words": 1500})
            self.assertIn("Effort: 2 scripts, 10 dumps, 60 minutes, 1500 words, within section 7's cap",
                          (root / track.J0_REPORT).read_text(encoding="utf-8"))
            (out / "all.json").write_text(json.dumps({run: {"broken": True} for run in key["runs"]}), encoding="utf-8")
            code, scored = track.score(out / "a", out / "all.json", effort)
            self.assertEqual((code, scored["caught_subagent"], scored["caught_any"]), (1, 0, 1),
                             "broken alone, naming no rule, catches nothing")
            self.assertEqual((scored["subagent"]["wrong_rule"], len(scored["subagent"]["false_alarms"])), (3, 2))
            self.assertEqual([old["answers_sha256"] for old in scored["history"]], [first["answers_sha256"]],
                             "the earlier scoring is kept")
            for bad in ({"broken": "no", "rules": []}, {"broken": 1}, {"rules": ["digest"]},
                        {"broken": True, "rules": "digest"}, {"broken": True, "rules": [3]}):
                (out / "bad.json").write_text(json.dumps({run: bad for run in key["runs"]}), encoding="utf-8")
                with self.assertRaises(ValueError, msg=bad):
                    track.score(out / "a", out / "bad.json", effort)
            (out / "short.json").write_text(json.dumps({"run-01": {}}), encoding="utf-8")
            with self.assertRaises(ValueError):
                track.score(out / "a", out / "short.json", effort)
            (out / "over.json").write_text(json.dumps({"scripts": 3, "dumps": 12, "minutes": 95, "words": 900}),
                                           encoding="utf-8")
            code, scored = track.score(out / "a", out / "answers.json", out / "over.json")
            self.assertEqual(scored["subagent"]["over_cap"], ["scripts 3 over 2", "minutes 95 over 90"])
            for vague in ({"scripts": "two", "dumps": 1, "minutes": 1, "words": 1}, {"scripts": 1}, [1, 2, 3, 4],
                          {"scripts": float("nan"), "dumps": 1, "minutes": 1, "words": 1}):
                (out / "vague.json").write_text(json.dumps(vague), encoding="utf-8")
                with self.assertRaises(ValueError, msg=vague):
                    track.score(out / "a", out / "answers.json", out / "vague.json")

            # F2: a defect whose rule is outside the driver's is planted; only the subagent catches it, in its words.
            outside = dict(defects[0], id="opus-04", rule="orbit-name", note="a rule the driver does not check")
            shows["opus-04"] = "digest"
            code, record = track.j0(session, defects + [outside], out / "e", None, player=player, replayer=replayer)
            row = record["defects"][-1]
            self.assertEqual((record["planted"], row["outside"], row["caught_driver"], row["flagged"]),
                             (4, True, False, ["digest"]))
            self.assertIn("| orbit-name | outside its rules |", (out / "e" / "j0" / track.J0_REPORT).read_text(encoding="utf-8"))
            sealed = json.loads((out / "e" / "j0" / "sealed" / "key.json").read_text(encoding="utf-8"))
            run = next(r for r, truth in sealed["runs"].items() if truth["label"] == "opus-04")
            words = "the orbit is named for another orbit"
            (out / "outside.json").write_text(json.dumps({r: {"broken": r == run, "rules": [words] if r == run else []}
                                                          for r in sealed["runs"]}), encoding="utf-8")
            code, scored = track.score(out / "e", out / "outside.json", effort)
            self.assertEqual((scored["caught_subagent"], scored["subagent"]["own_words"], scored["subagent"]["pending"]),
                             (0, {run: [words]}, [run]), "D02-21: words of its own stay pending until checked")
            checked = out / "outside-checked.json"
            checked.write_text(json.dumps({"format": track.CHECKED_FORMAT,
                                           "key_sha256": hashlib.sha256((out / "e/j0/sealed/key.json").read_bytes()).hexdigest(),
                                           "runs": {run: {"words": words, "names_defect": True}}}), encoding="utf-8")
            code, scored = track.score(out / "e", out / "outside.json", effort, checked)
            self.assertEqual((scored["caught_subagent"], scored["subagent"]["pending"]), (1, []))

            def defects_file(rows):
                path = out / "defects-test.json"
                path.write_text(json.dumps({"format": track.DEFECTS_FORMAT, "defects": rows}), encoding="utf-8")
                return [path]
            fable = dict(defects[0], id="fable-01", by="Fable", rule="orbit-name")
            self.assertEqual([d["rule"] for d in track.load_defects(defects_file([fable]))], ["orbit-name"])
            # F6: the same change under two ids, a fable- id written by Opus, and no rule are refused.
            for rows in ([fable, dict(fable, id="fable-02")], [dict(fable, by="Opus")], [dict(fable, rule=" ")]):
                with self.assertRaises(ValueError, msg=rows):
                    track.load_defects(defects_file(rows))

            code, record = track.j0(session, defects, out / "b", None, replayer=replayer,
                                    player=lambda *a: player(*a, leak="read from plant/opus-01/samples"))
            self.assertEqual(len(record["packet"]["problems"]), 5)
            self.assertFalse(list((out / "b" / "j0" / "packet").glob("run-*")))
            self.assertTrue(record["false_alarms"] == [] and not record["passed"])
            many = dict(record, planted=20, caught_any=16, packet={"problems": []},
                        replay={"bound": 9, "words": 9, "problems": []})
            self.assertEqual(track.j0_status(many), "incomplete", "D02-20: no researcher record is never an empty pass")
            many = dict(many, subagent={"false_alarms": [], "over_cap": [], "pending": []}, reach={"passed": True})
            self.assertTrue(track.j0_passed(many))
            self.assertFalse(track.j0_passed(dict(many, caught_any=15)))
            self.assertFalse(track.j0_passed(dict(many, false_alarms=["clean-1: [digest] x"])))
            self.assertFalse(track.j0_passed(dict(many, replay={"bound": 8, "words": 9, "problems": []})))
            self.assertFalse(track.j0_passed(dict(many, subagent={"false_alarms": ["run-04"], "over_cap": []})),
                             "F1: the subagent's false alarms on the clean runs fail J0")
            self.assertFalse(track.j0_passed(dict(many, subagent={"false_alarms": [], "over_cap": ["dumps 13 over 12"]})))
            self.assertTrue(track.j0_passed(dict(many, subagent={"false_alarms": [], "over_cap": []})))

            # F6: the out folder's path leaks also JSON-escaped (backslashes doubled) and in another case.
            for name, spell in (("f", str), ("h", lambda path: str(path).upper())):
                code, record = track.j0(session, defects, out / name, None, replayer=replayer,
                                        player=lambda label, data, runs, *rest: player(label, data, runs, *rest,
                                                                                       leak=f"wrote {spell(runs)}"))
                self.assertEqual(len(record["packet"]["problems"]), 5, name)
                self.assertFalse(list((out / name / "j0" / "packet").glob("run-*")))

            # F6: a check that throws is a run problem, not a catch of its rule; a screen with no ledger count is a problem.
            def boom(dumps, ops, entry, state):
                return [dumps[0]["missing"]]
            with unittest.mock.patch.dict(track.J0_CHECKS, {"covers": lambda dumps, ops, entry, state: [int("x")]}):
                self.assertEqual(track.j0_problems([{"do": "start"}], [], session)[1],
                                 ["[covers] the screens could not be read: ValueError(\"invalid literal for int() with "
                                  "base 10: 'x'\")"], "any exception, not only a missing field")
            with unittest.mock.patch.dict(track.J0_CHECKS, {"digest": boom}):
                self.assertEqual(track.j0_problems([{"do": "start"}], [], session),
                                 ([], ["[digest] the screens could not be read: KeyError('missing')"]))
                code, record = track.j0(session, defects, out / "g", None, player=player, replayer=replayer)
            self.assertEqual(sorted(record["run_problems"]), ["clean-1", "clean-2", "opus-01", "opus-02", "opus-03"])
            self.assertEqual((record["caught_driver"], record["passed"]), (0, False))
            self.assertEqual(track.j0_boundary([{"stage": {"unasked": 0}}, {"do": "x"}], [], {}, "wj-ia-300"),
                             ["1 screens carry no BoundaryLedger count"])
            self.assertEqual(track.main(["--reduced", "--only", "j0", "--out", str(out / "a")]), 2)
            self.assertEqual(track.main(["--score", str(out / "a")]), 2)
            self.assertEqual(track.main(["--score", str(out / "a"), "--subagent", str(out / "answers.json")]), 2,
                             "F7: scoring needs the effort record")

    def test_j0_stays_incomplete_until_the_researcher_results_exist(self):
        """D02-20: the driver's half is kept on its own, and the combined J0 result passes only when the driver's half,
        the researcher's scored answers (none pending a check) and its reach result all pass. A missing researcher
        record or reach result leaves J0 incomplete, never an empty pass."""
        track = shell_module("track_j")
        driver = {"planted": 20, "caught_driver": 16, "caught_subagent": None, "caught_any": 16,
                  "replay": {"bound": 9, "words": 9, "problems": []}, "false_alarms": [], "run_problems": {},
                  "packet": {"problems": []}, "subagent": None, "reach": None, "not_planted": []}
        self.assertEqual(track.j0_driver_problems(driver), [])
        sub = {"false_alarms": [], "over_cap": [], "pending": []}
        cases = [(None, None, "incomplete"), (sub, None, "incomplete"), (None, {"passed": True}, "incomplete"),
                 (dict(sub, pending=["run-04"]), {"passed": True}, "incomplete"),
                 (dict(sub, false_alarms=["run-03"]), None, "fail"), (dict(sub, over_cap=["dumps 13 over 12"]), None, "fail"),
                 (None, {"passed": False}, "fail"), (sub, {"passed": False}, "fail"), (sub, {"reached": 30}, "fail"),
                 (sub, {"passed": True}, "pass")]
        for researcher, reach, status in cases:
            record = dict(driver, subagent=researcher, reach=reach)
            self.assertEqual(track.j0_status(record), status, (researcher, reach))
            self.assertEqual(track.j0_passed(record), status == "pass", (researcher, reach))
        self.assertTrue(track.line_j0(driver).startswith("M600_D02_J0_INCOMPLETE planted=20 caught_driver=16 "
                                                         "caught_subagent=not_run caught_any=16"), track.line_j0(driver))
        self.assertTrue(track.line_j0(driver).endswith("reach=not_run driver=pass"))
        done = dict(driver, subagent=sub, reach={"passed": True}, caught_subagent=0)
        self.assertTrue(track.line_j0(done).startswith("M600_D02_J0_PASS "))
        self.assertTrue(track.line_j0(done).endswith("reach=pass driver=pass"))
        # A failing driver half fails J0 whatever the researcher found, and the line says so.
        for change in ({"planted": 19}, {"replay": {"bound": 8, "words": 9, "problems": []}},
                       {"false_alarms": ["clean-1: [digest] x"]}, {"run_problems": {"opus-01": ["x"]}},
                       {"packet": {"problems": ["a leak"]}}):
            record = dict(done, **change)
            self.assertTrue(track.j0_driver_problems(record), change)
            self.assertEqual(track.j0_status(record), "fail", change)
            self.assertTrue(track.line_j0(record).endswith("driver=fail"), change)
        self.assertEqual(track.j0_status(dict(done, caught_any=15)), "fail", "under 80% with every result in")

    def test_free_text_answers_stay_pending_until_checked(self):
        """D02-21: for a defect whose rule is outside the driver's, an answer in the researcher's own words is pending
        until the integrator's check names it as the defect's rule; an unchecked or rejected answer never counts as a
        catch, and a check of anything but such an answer is refused."""
        track = shell_module("track_j")
        session = {"format": track.J0_FORMAT, "state": "wj-ia-300", "resolution": "1280x720",
                   "steps": [{"wait_ms": 10}], "checks": [{"rule": "digest"}]}
        rules = {"opus-01": "wrong-unit", "opus-02": "caption-order", "opus-03": "orbit-name", "opus-04": "digest"}
        defects = [{"id": did, "by": "Opus", "class": track.CLASSES[0], "rule": rule,
                    "change": [{"file": "jumble/wj-ia-300/cap-150.json", "op": "set", "value": n,
                                "path": ["repair_list", "n"]}]} for n, (did, rule) in enumerate(rules.items())]

        def player(label, data, runs, build, session, script, leak=None):
            return [{"do": "start", "text": "a screen"}, {"do": "wait 10"}], []

        def plant(defect, folder, source=None):
            (folder / "samples").mkdir(parents=True)
            return sorted({change["file"] for change in defect["change"]})

        def replayer(root, writer):
            return {"bound": 9, "words": 9, "start": "s7001-0", "rows": [], "problems": []}

        with workspace_fixture("d02-j0-own-words-") as temp, \
                unittest.mock.patch.dict(track.J0_CHECKS, {"digest": lambda dumps, ops, entry, state: []}), \
                unittest.mock.patch.object(track, "plant", plant):
            out = Path(temp)
            code, record = track.j0(session, defects, out / "j", None, player=player, replayer=replayer, nonce="n1")
            self.assertEqual((record["caught_driver"], record["caught_any"]), (0, 0))
            key = json.loads((out / "j" / "j0" / "sealed" / "key.json").read_text(encoding="utf-8"))
            run = {truth["label"]: name for name, truth in key["runs"].items()}
            said = {"opus-01": "unrelated caption", "opus-02": "the readout is the wrong colour",
                    "opus-03": "the orbit is labelled with another orbit's name"}
            answers = {name: {"broken": truth["label"] in said or truth["label"] == "opus-04",
                              "rules": [said[truth["label"]]] if truth["label"] in said else
                              ["digest"] if truth["label"] == "opus-04" else []}
                       for name, truth in key["runs"].items()}
            (out / "answers.json").write_text(json.dumps(answers), encoding="utf-8")
            effort = out / "effort.json"
            effort.write_text(json.dumps({"scripts": 1, "dumps": 5, "minutes": 30, "words": 600}), encoding="utf-8")
            code, scored = track.score(out / "j", out / "answers.json", effort)
            self.assertEqual((scored["caught_subagent"], scored["caught_any"]), (1, 1), "only opus-04, by its rule name")
            self.assertEqual(scored["subagent"]["pending"], sorted(run[d] for d in said))
            self.assertEqual(scored["subagent"]["wrong_rule"], 0, "a pending answer is not yet wrong")
            self.assertIn("pending", (out / "j" / "j0" / track.J0_REPORT).read_text(encoding="utf-8"))

            checked = out / "checked.json"

            def check(entries):
                digest = hashlib.sha256((out / "j/j0/sealed/key.json").read_bytes()).hexdigest()
                checked.write_text(json.dumps({"format": track.CHECKED_FORMAT, "key_sha256": digest, "runs": entries}),
                                   encoding="utf-8")
                return track.score(out / "j", out / "answers.json", effort, checked)[1]
            scored = check({run["opus-03"]: {"words": said["opus-03"], "names_defect": True},
                            run["opus-01"]: {"words": said["opus-01"], "names_defect": False}})
            self.assertEqual((scored["caught_subagent"], scored["caught_any"]), (2, 2), "the paraphrase, once checked")
            self.assertEqual((scored["subagent"]["pending"], scored["subagent"]["wrong_rule"]), ([run["opus-02"]], 1))
            self.assertEqual(scored["subagent"]["checked"]["sha256"], hashlib.sha256(checked.read_bytes()).hexdigest())
            for entries in ({run["opus-03"]: {"words": "other words", "names_defect": True}},
                            {run["opus-03"]: {"words": said["opus-03"], "names_defect": "yes"}},
                            {run["opus-04"]: {"words": "digest", "names_defect": True}},
                            {run["clean-1"]: {"words": "", "names_defect": True}},
                            {"run-99": {"words": said["opus-03"], "names_defect": True}}):
                with self.assertRaises(ValueError, msg=entries):
                    check(entries)
            checked.write_text(json.dumps({"format": "another", "runs": {}}), encoding="utf-8")
            with self.assertRaises(ValueError):
                track.score(out / "j", out / "answers.json", effort, checked)
            check({run["opus-03"]: {"words": said["opus-03"], "names_defect": True}})
            self.assertEqual(track.main(["--score", str(out / "j"), "--subagent", str(out / "answers.json"), "--effort",
                                         str(effort), "--checked", str(checked)]), 1)
            self.assertEqual(json.loads((out / "j" / "j0" / track.J0_RECORD).read_text(encoding="utf-8"))
                             ["caught_subagent"], 2)


class D02TrackJ0Reach(unittest.TestCase):
    """Section 7's reach half: the researcher writes one key script over at most 30 display names, drawn from the rows
    J1 runs on one state; the driver plays it once and counts a name only when the palette lists its row alone for a
    query the script typed, runs it on Enter and counts no new failure. The result is J0's reach half."""

    COUNT_TAIL = " commands   ↑↓ choose   Enter run   right-click or Shift+F10: pin, alias, bind   Esc close"

    @classmethod
    def palette_lines(cls, track, query, rows, help_text="the row's help"):
        lines = ([query] if query else []) + [word for row in rows for word in (row, "jumble")]
        return [[track.PALETTE, line] for line in lines + [help_text, f"{len(rows)}{cls.COUNT_TAIL}"]]

    @staticmethod
    def screen(do="start", lines=()):
        return {"do": do, "lines": list(lines), "errors": {"count": 0, "failures": 0, "last": ""}, "stage": {"unasked": 0}}

    def fake_shell(self, track, rows_for):
        """A player whose palette opens on Space, takes typed text, runs the row on Enter when rows_for(query) lists
        it alone and available (else stays open) and closes on Escape."""
        def player(names, steps, out, build):
            dumps, query = [self.screen()], None
            for step in steps:
                key = step.get("chord")
                if key == "Space" and query is None:
                    query = ""
                elif "text" in step and query is not None:
                    query += step["text"]
                elif key == "Escape":
                    query = None
                elif key == "Enter" and query is not None:
                    rows, refusal = rows_for(query)
                    query = None if len(rows) == 1 and refusal is None else query
                if query is None:
                    lines = []
                else:
                    rows, refusal = rows_for(query)
                    lines = self.palette_lines(track, query, rows, "the row's help" if refusal is None
                                               else track.UNAVAILABLE + refusal + "\nthe row's help")
                dumps.append(self.screen(track.expected_do(step), lines))
            return dumps, []
        return player

    def test_names_are_drawn_from_the_rows_j1_runs_on_one_state(self):
        track = shell_module("track_j")
        source = shell_module("d02_run").data()
        session = track.load_session()
        part, rows = track.reach_rows(session, source)
        named = track.labels(source["table"], source["rows"])
        drawn = track.draw_names(session, source, nonce="n1")
        self.assertEqual(drawn, track.draw_names(session, source, nonce="n1"), "a nonce fixes the draw")
        self.assertNotEqual(drawn["names"], track.draw_names(session, source, nonce="n2")["names"])
        self.assertEqual((drawn["state"], drawn["resolution"], len(drawn["names"])),
                         (part["state"], part["resolution"], track.REACH_NAMES))
        self.assertEqual(drawn["names"], sorted(set(drawn["names"])), "sorted and distinct: no route order")
        self.assertLessEqual(set(drawn["names"]), {named[row] for row in rows})
        self.assertFalse({named[row] for row in session["not_run"] if row in named} & set(drawn["names"]))
        self.assertTrue(all(list(named.values()).count(name) == 1 for name in drawn["names"]), "one row per name")
        with workspace_fixture("d02-j0-names-") as temp:
            path = Path(temp) / "names.json"
            path.write_text(json.dumps(drawn), encoding="utf-8")
            doc, sha = track.load_reach_names(path)
            self.assertEqual((doc, sha), (drawn, hashlib.sha256(path.read_bytes()).hexdigest()))
            for change in ({"names": drawn["names"] + ["One more"]}, {"names": []}, {"names": ["Name a cap"] * 2},
                           {"names": [" Name a cap"]}, {"format": "another"}, {"state": "no-such-state"},
                           {"resolution": None}):
                path.write_text(json.dumps(dict(drawn, **change)), encoding="utf-8")
                with self.assertRaises(ValueError, msg=change):
                    track.load_reach_names(path)

    def test_the_example_is_a_valid_reach_input(self):
        """The fixed example of the driver's first product run (renderer/shell/j0_reach/) loads, names rows J1 runs on
        its state, and types only key steps."""
        track = shell_module("track_j")
        source = shell_module("d02_run").data()
        names, _ = track.load_reach_names(SHELL / "j0_reach" / "example-names.json")
        steps, _ = track.load_reach_script(SHELL / "j0_reach" / "example-script.json", names)
        part, rows = track.reach_rows(track.load_session(), source)
        named = track.labels(source["table"], source["rows"])
        self.assertEqual(names["state"], part["state"])
        self.assertLessEqual(set(names["names"]), {named[row] for row in rows})
        self.assertEqual(sum(1 for step in steps if step.get("chord") == "Enter"), len(names["names"]))

    def test_a_key_script_takes_key_steps_only(self):
        track = shell_module("track_j")
        names = {"state": "wj-ia-300"}
        good = [{"chord": "Space"}, {"text": "> jumble.cap.name C151"}, {"chord": "Enter"}, {"wait_ms": 500},
                {"hold": "Down"}, {"release": "Down"}]
        with workspace_fixture("d02-j0-script-") as temp:
            path = Path(temp) / "script.json"

            def load(doc):
                path.write_text(json.dumps(doc), encoding="utf-8")
                return track.load_reach_script(path, names)
            steps, sha = load({"steps": good, "note": "mine", "state": "wj-ia-300"})
            self.assertEqual((steps, sha), (good, hashlib.sha256(path.read_bytes()).hexdigest()))
            for doc in ({"steps": [{"click": [0.5, 0.5]}]}, {"steps": [{"command": "jumble.cap.name"}]},
                        {"steps": [{"open": "repair"}]}, {"steps": [{"op": "jumble.cap.name"}]},
                        {"steps": [{"chord": "F1", "wait_ms": 5}]}, {"steps": [{"text": ""}]},
                        {"steps": [{"wait_ms": True}]}, {"steps": [{"wait_ms": -1}]}, {"steps": [{"chord": 3}]},
                        {"steps": []}, {"steps": [{"wait_ms": 1}] * (track.REACH_STEPS + 1)},
                        {"steps": [{"wait_ms": track.REACH_WAIT_MS + 1}]}, {"steps": good, "state": "wj-ia-end"},
                        {"steps": good, "argument": "x"}, good):
                with self.assertRaises(ValueError, msg=doc):
                    load(doc)

    def test_a_name_counts_only_when_the_palette_lists_its_row_alone(self):
        track = shell_module("track_j")
        steps = [{"chord": "Space"}, {"text": "> jumble.cap.name C151"}, {"chord": "Enter"},
                 {"chord": "Space"}, {"text": "tint"}, {"chord": "Enter"},
                 {"chord": "Space"}, {"text": "> jumble.cap.unname"}, {"chord": "Enter"}, {"chord": "Escape"},
                 {"chord": "Space"}, {"text": "> view.preset.global.hopf_rings"}, {"chord": "Enter"},
                 {"chord": "Space"}, {"text": "> research.runs"}, {"chord": "Enter"}, {"wait_ms": 100}]
        all_rows = self.palette_lines(track, "", ["Undo", "Redo"])
        screens = {1: all_rows, 2: self.palette_lines(track, "> jumble.cap.name C151", ["Name a cap: C151"]),
                   4: all_rows, 5: self.palette_lines(track, "tint", ["Tint mode", "Cap map: set threshold"]),
                   7: all_rows,
                   8: self.palette_lines(track, "> jumble.cap.unname", ["Un-name the cap"],
                                         track.UNAVAILABLE + "no cap is named\nthe row's help"),
                   11: all_rows, 12: self.palette_lines(track, "> view.preset.global.hopf_rings",
                                                        ["Global chart: Hopf rings"]),
                   14: all_rows, 15: self.palette_lines(track, "> research.runs", ["Read research runs"])}
        screens[9] = screens[8]

        def played(changes=None):
            dumps = [self.screen()] + [self.screen(track.expected_do(step), screens.get(n, []))
                                       for n, step in enumerate(steps, 1)]
            for n, change in (changes or {}).items():
                dumps[n].update(change)
            return dumps
        names = ["Name a cap", "Tint mode", "Un-name the cap", "Global chart", "Read research runs"]
        known = {"Name a cap", "Tint mode", "Un-name the cap", "Global chart", "Global chart: Hopf rings",
                 "Read research runs", "Cap map: set threshold", "Undo", "Redo"}
        failed = {"errors": {"count": 1, "failures": 1, "last": "a row threw"}}
        reached, missed = track.reach_names(played({17: failed}), steps, names, known)
        self.assertEqual(reached, {"Name a cap": 3})
        self.assertEqual(missed, {
            "Tint mode": "step 6: the palette listed 2 rows; an Enter counts only when it lists the row alone",
            "Un-name the cap": "step 9: the palette refuses it: no cap is named",
            "Global chart": "no Enter in the palette ran it",
            "Read research runs": "step 16: the error lamp counted 1 new errors and 1 new failures: a row threw"})
        reached, _ = track.reach_names(played(), steps, names, known)
        self.assertEqual(reached, {"Name a cap": 3, "Read research runs": 16}, "no failure: the row ran")
        reached, _ = track.reach_names(played(), steps, names, set())
        self.assertIn("Global chart", reached, "without the known labels the Hopf rings row reads as Global chart")
        # A typed line with "(" runs as a script line (CommandPalette.Accept), even with one row listed.
        call = {2: {"lines": self.palette_lines(track, "> jumble.cap.name C151 (", ["Name a cap: C151 ("])}}
        called = [steps[0], {"text": "> jumble.cap.name C151 ("}] + steps[2:]
        self.assertEqual(track.reach_names(played(call), called, names, known)[1]["Name a cap"],
                         "step 3: a typed line with \"(\" runs as a script line, not as the row")
        with self.assertRaises(ValueError):
            track.reach_names(played()[:-1], steps, names, known)
        # The query line must be what the script typed after opening the palette with a key, and Enter must close it.
        typo = {2: {"lines": self.palette_lines(track, "> jumble.cap.nam C151", ["Name a cap: C151"])}}
        self.assertIn("not the typed", track.reach_names(played(typo), steps, names, known)[1]["Name a cap"])
        stays = {3: {"lines": screens[2]}}
        self.assertEqual(track.reach_names(played(stays), steps, names, known)[1]["Name a cap"],
                         "step 3: Enter left the palette open")
        by_text = [{"text": " "}] + steps[1:]
        self.assertIn("did not type after opening",
                      track.reach_names(played(), by_text, names, known)[1]["Name a cap"])
        pasted = steps[:1] + [{"chord": "Ctrl+V"}] + steps[2:]
        self.assertIn("did not type after opening",
                      track.reach_names(played(), pasted, names, known)[1]["Name a cap"],
                      "a key that may edit the query leaves it unknown")

    def test_the_reach_half_plays_once_and_feeds_j0(self):
        track = shell_module("track_j")
        session = {"format": track.J0_FORMAT, "state": "wj-ia-300", "resolution": "1280x720",
                   "steps": [{"wait_ms": 10}], "checks": [{"rule": "digest"}]}
        defects = [{"id": "opus-01", "by": "Opus", "class": track.CLASSES[0], "rule": "digest",
                    "change": [{"file": "jumble/wj-ia-300/cap-150.json", "op": "set", "value": 1,
                                "path": ["repair_list", "n"]}]}]

        def plant(defect, folder, source=None):
            (folder / "samples").mkdir(parents=True)
            return []

        def rows_for(query):
            if query == "> jumble.cap.name C151":
                return ["Name a cap: C151"], None
            if query == "> jumble.cap.name":
                return ["Name a cap"], "name a cap by its cell"
            return ["Undo", "Redo"], None

        def broken(names, steps, out, build):
            raise OSError("the shell stopped")

        with workspace_fixture("d02-j0-reach-") as temp, \
                unittest.mock.patch.dict(track.J0_CHECKS, {"digest": lambda dumps, ops, entry, state: []}), \
                unittest.mock.patch.object(track, "plant", plant), \
                unittest.mock.patch.object(track, "reach_fixture", lambda names: None), \
                unittest.mock.patch.object(track, "play_reach", self.fake_shell(track, rows_for)):
            out = Path(temp)
            for name in ("j", "k", "old"):
                track.j0(session, defects, out / name, None,
                         player=lambda *a: ([{"do": "start"}, {"do": "wait 10 ms"}], []),
                         replayer=lambda root, writer: {"bound": 9, "words": 9, "start": "s", "rows": [],
                                                        "problems": []},
                         nonce="n1")
            names = out / "names.json"
            names.write_text(json.dumps({"format": track.REACH_NAMES_FORMAT, "state": "wj-ia-300",
                                         "resolution": "1280x720", "names": ["Name a cap"]}), encoding="utf-8")
            sha = hashlib.sha256(names.read_bytes()).hexdigest()

            def script(argument):
                path = out / f"script-{argument or 'none'}.json"
                typed = "> jumble.cap.name" + (f" {argument}" if argument else "")
                path.write_text(json.dumps({"steps": [{"chord": "Space"}, {"text": typed}, {"chord": "Enter"},
                                                      {"wait_ms": 300}]}), encoding="utf-8")
                return str(path)

            def reach(argument, folder, *mode, j0="j"):
                mode = mode or ("--j0", str(out / j0))
                return track.main(["--reach", script(argument), "--names", str(names), "--out", str(out / folder),
                                   *mode])
            self.assertEqual(reach("C151", "neither", "--build", str(out)), 2, "--j0 or --trial")
            self.assertEqual(reach("C151", "both", "--trial", "--j0", str(out / "j")), 2)
            self.assertEqual(reach("C151", "trial", "--trial"), 0, "a trial runs on its own and counts for no J0")
            trial = json.loads((out / "trial" / track.REACH_RECORD).read_text(encoding="utf-8"))
            self.assertEqual((trial["passed"], trial["trial"], trial["reached_at"], trial["names_sha256"]),
                             (True, True, {"Name a cap": 3}, sha))
            self.assertTrue(track.line_reach(trial).endswith(" trial"))
            self.assertEqual(reach("C151", "undrawn"), 2, "J0 takes a result only for names drawn for it")
            self.assertFalse((out / "undrawn").exists(), "refused before the run")
            track.record_names(out / "j", names.name, sha, 1)
            with self.assertRaises(ValueError):
                track.record_names(out / "j", names.name, sha, 1)
            # A J0 record kept before the driver's half was written into it (27 November 2026) takes drawn names too.
            kept = out / "old" / "j0" / track.J0_RECORD
            older = json.loads(kept.read_text(encoding="utf-8"))
            del older["driver"]
            kept.write_text(json.dumps(older), encoding="utf-8")
            track.record_names(out / "old", names.name, sha, 1)
            record = track.load_j0_record(out / "old")
            self.assertEqual((record["reach_names"]["sha256"], "driver" in record), (sha, True))
            self.assertIn(" reach=not_run ", (out / "old" / "j0" / track.J0_REPORT).read_text(encoding="utf-8"))
            self.assertEqual(reach(None, "first"), 1)
            record = track.load_j0_record(out / "j")
            self.assertEqual((record["reach"]["passed"], record["reach"]["attempt"], record["reach"]["missed"],
                              record["reach"]["revision_open"]),
                             (False, 1, {"Name a cap": "step 3: the palette refuses it: name a cap by its cell"}, True))
            self.assertIn(" reach=revision ", track.line_j0(record), "a failed first script leaves its revision open")
            self.assertEqual(reach("C151", "second"), 0)
            record = track.load_j0_record(out / "j")
            self.assertEqual((record["reach"]["passed"], record["reach"]["attempt"], len(record["reach_attempts"])),
                             (True, 2, 2))
            self.assertIn(" reach=pass ", track.line_j0(record))
            report = (out / "j" / "j0" / track.J0_REPORT).read_text(encoding="utf-8")
            self.assertIn("Attempt 2 of 2 (second, build unknown): pass, 1 of 1 names reached", report)
            self.assertIsNone(record["reach"]["build"], "the fake player writes no launch record")
            self.assertEqual(reach("C151", "third"), 2, "nothing to revise after a pass")
            with self.assertRaisesRegex(ValueError, "not the ones drawn"):
                track.reach_attempt(out / "j", "0" * 64)
            # An attempt is opened before the window: a run that ends without a result still spends it.
            track.record_names(out / "k", names.name, sha, 1)
            with unittest.mock.patch.object(track, "play_reach", broken):
                self.assertEqual(reach("C151", "k1", j0="k"), 2)
                record = track.load_j0_record(out / "k")
                self.assertEqual((record["reach"]["attempt"], record["reach"]["passed"], record["reach"]["problems"]),
                                 (1, False, ["the run did not finish: no result was attached"]))
                self.assertIn(" reach=revision ", track.line_j0(record))
                self.assertEqual(reach("C151", "k2", j0="k"), 2)
            record = track.load_j0_record(out / "k")
            self.assertEqual((record["reach"]["attempt"], record["reach"]["revision_open"]), (2, False))
            self.assertIn(" reach=fail ", track.line_j0(record))
            self.assertEqual(reach("C151", "k3", j0="k"), 2, "one script and one revision")
            self.assertFalse((out / "k3").exists())
            for result, folder in ((trial, "late"), (trial, "k2"), (dict(trial, trial=False), "late")):
                with self.assertRaises(ValueError, msg=folder):
                    track.attach_reach(out / "k", result, folder, 2)
            # --draw-names writes a new file of drawn names, and keeps its sha256 in J0's record only once.
            self.assertEqual(track.main(["--draw-names", str(out / "drawn.json")]), 2, "--j0 or --trial")
            self.assertEqual(track.main(["--draw-names", str(out / "drawn.json"), "--trial"]), 0)
            drawn, _ = track.load_reach_names(out / "drawn.json")
            self.assertEqual(len(drawn["names"]), track.REACH_NAMES)
            self.assertEqual(track.main(["--draw-names", str(out / "drawn.json"), "--trial"]), 2)
            self.assertEqual(track.main(["--draw-names", str(out / "again.json"), "--j0", str(out / "j")]), 2)
            self.assertFalse((out / "again.json").exists())

    def test_a_failed_reach_with_its_revision_open_leaves_j0_incomplete(self):
        track = shell_module("track_j")
        record = {"planted": 20, "caught_driver": 16, "caught_subagent": 2, "caught_any": 18,
                  "replay": {"bound": 9, "words": 9, "problems": []}, "false_alarms": [], "run_problems": {},
                  "packet": {"problems": []}, "not_planted": [],
                  "subagent": {"false_alarms": [], "over_cap": [], "pending": []}}
        for reach, status, shown in (({"passed": False, "revision_open": True}, "incomplete", "revision"),
                                     ({"passed": False, "revision_open": False}, "fail", "fail"),
                                     ({"passed": False}, "fail", "fail"), ({"passed": True}, "pass", "pass")):
            self.assertEqual(track.j0_status(dict(record, reach=reach)), status, reach)
            self.assertIn(f" reach={shown} ", track.line_j0(dict(record, reach=reach)))


class D02SceneLook(unittest.TestCase):
    def test_the_scene_look_expectation_checks_changes_without_touching_state_or_style(self):
        run = shell_module("d02_run")
        self.assertIs(run.EXPECT["scene-look"], run.expect_scene_look)
        self.assertIn("scene-look", run.ON_FIXTURE)
        looks = run.load(run.DESIGN / "themes" / "graphite.json")["sceneLooks"]
        backgrounds = {"solving": "#04060b", "celebrating": "#040101", "inspecting": "#15161a"}
        scene_export, palette_export = "m6h_set_scene_look", "m6h_set_sticker_colours"
        dumps = []
        for step, look, palette in run.SCENE_LOOK_STEPS:
            lines = []
            if step == "chord Enter" or step.startswith("command look.scene.set "):
                name, export = ("Graphite B sticker palette", palette_export) if step == "chord Enter" else ("Scene look " + look, scene_export)
                lines.append(["frame", f"{name} sent through {export}"])
            if step == "command look.sticker_palette.set nosuch":
                lines.append(["frame", "Unknown sticker palette 'nosuch'. Choose graphite.a, graphite.b."])
            scene = {key: looks[look][key] for key in ("fog", "glow", "edgeBrightness", "edgeWeight")}
            dumps.append({"do": step, "lines": lines,
                          "scene_look": dict(scene, theme="graphite", look=look, background=backgrounds[look],
                                             sent=True, export=scene_export, status=0, drawn=["background"],
                                             held=["fog", "glow", "edgeBrightness", "edgeWeight"]),
                          "sticker_palette": dict({"id": palette, "passes": True, "sent": True, "export": palette_export, "status": 0,
                                                   "table": "core default" if palette == "graphite.a" else palette},
                                                  **({} if palette == "graphite.a" else {"table_sha256": "e" * 64})),
                          "tuning": {"state_digest": "a" * 64, "revision": 4},
                          "tint": {"outline_sha256": "b" * 64, "fill_sha256": "", "palette_sha256": "c" * 64}})
        self.assertEqual(run.expect_scene_look(dumps, {}, None), [])
        dumps[-1]["tint"]["palette_sha256"] = "d" * 64
        dumps[-1]["tuning"]["revision"] = 5
        next(dump for dump in dumps if dump["do"] == "command look.sticker_palette.set nosuch")["lines"] = []
        problems = run.expect_scene_look(dumps, {}, None)
        for message in ("tint style bytes changed", "state digest or revision changed", "explain the refusal"):
            self.assertTrue(any(message in problem for problem in problems), problems)

class D02TrackJ(unittest.TestCase):
    """B32: the reduced Track J driver types every jumble., research. and evidence. row and every D02 draft row in the
    palette by keys, and its session names the reason for each row and rule this build cannot carry out."""

    @staticmethod
    def screens(track, script, ops, outcome, named):
        """Synthetic screens for a played script: each op's palette as the shell shows it for outcome[row] (a run when
        the row is missing, else the refusal's reason, which keeps the palette open until Escape)."""
        dumps = [{"do": "start", "lines": [], "errors": {"count": 0, "failures": 0}, "stage": {"unasked": 0}}]
        dumps += [{"do": track.expected_do(step), "lines": [], "errors": {"count": 0, "failures": 0},
                   "stage": {"unasked": 0}} for step in script]
        for op in ops:
            listed = ["> " + op["row"] + (f" {op['argument']}" if op["argument"] is not None else ""),
                      track.shown(named.get(op["row"], op["row"]), op["argument"])]
            reason = outcome.get(op["row"])
            if reason is not None:
                listed.append(track.UNAVAILABLE + reason + "\nthe row's help")
            for i in range(op["text"], op["last"] if reason is not None else op["enter"]):
                dumps[i]["lines"] = [[track.PALETTE, words] for words in listed]
        return dumps

    def test_an_op_is_typed_in_the_palette_and_a_refusal_is_closed(self):
        track = shell_module("track_j")
        script, ops = track.expand([{"wait_ms": 100}, {"op": "jumble.cap.name", "argument": "C151", "wait_ms": 500},
                                    {"op": "jumble.on"}], {"jumble.on": {"palette": "not in this build yet"}})
        self.assertEqual(script, [{"wait_ms": 100}, {"chord": "Space"}, {"text": "> jumble.cap.name C151"},
                                  {"chord": "Enter"}, {"wait_ms": 500}, {"chord": "Space"}, {"text": "> jumble.on"},
                                  {"chord": "Enter"}, {"chord": "Escape"}])
        self.assertEqual([(op["open"], op["text"], op["enter"], op["last"], op["refused"]) for op in ops],
                         [(2, 3, 4, 5, None), (6, 7, 8, 9, "not in this build yet")])
        for step in ({"click": [1, 2]}, {"op": "jumble.on", "hover": 1}, {"chord": "F1", "wait_ms": 5}):
            with self.assertRaises(ValueError):
                track.expand([step])

    def test_reach_tells_a_run_from_a_refusal_and_a_miss(self):
        track = shell_module("track_j")
        named = {"jumble.cap.name": "Name a cap", "jumble.on": "Jumble on"}
        script, ops = track.expand([{"op": "jumble.cap.name", "argument": "C151"}, {"op": "jumble.on"}],
                                   {"jumble.on": {"palette": "not in this build yet"}})
        dumps = self.screens(track, script, ops, {"jumble.on": "not in this build yet"}, named)
        until = ops[1]["open"] - 1
        self.assertEqual(track.reach(dumps, ops[0], named["jumble.cap.name"], until), ("ran", None))
        self.assertEqual(track.reach(dumps, ops[1], named["jumble.on"], len(dumps) - 1),
                         ("refused", "not in this build yet"))
        self.assertIn("does not list", track.reach(dumps, ops[0], "Another label", until)[1])
        other = self.screens(track, script, ops, {"jumble.cap.name": "no cap is named C151", "jumble.on": "Jumble is off"},
                             named)
        self.assertEqual(track.reach(other, ops[0], named["jumble.cap.name"], until),
                         ("missed", "the palette refuses it: no cap is named C151"))
        self.assertIn("not 'not in this build yet'", track.reach(other, ops[1], named["jumble.on"], len(dumps) - 1)[1])
        ran = self.screens(track, script, ops, {}, named)
        self.assertEqual(track.reach(ran, ops[1], named["jumble.on"], len(dumps) - 1), ("ran", None),
                         "a row that runs is reached, refusal expected or not; j1 names the expected refusal")
        dumps[until]["errors"] = {"count": 1, "failures": 1, "last": "a row threw"}
        self.assertIn("1 new failures", track.reach(dumps, ops[0], named["jumble.cap.name"], until)[1])
        dumps[ops[1]["last"]]["lines"] = dumps[ops[1]["enter"]]["lines"]
        self.assertEqual(track.reach(dumps, ops[1], named["jumble.on"], len(dumps) - 1),
                         ("missed", "Escape left the palette open"))

    def test_the_session_types_every_row_and_names_its_reasons(self):
        track = shell_module("track_j")
        source = shell_module("d02_run").data()
        rows = track.operations(source["table"], source["rows"])
        session = track.load_session()
        rules = {rule["rule"] for rule in session["observation"]}
        typed = set()
        for part in session["parts"]:
            script, ops = track.expand(part["steps"], session["not_run"])
            typed |= {op["row"] for op in ops}
            self.assertTrue(all(set(step) <= {"chord", "text", "wait_ms", "hold", "release"} for step in script))
            for rule in (r for r in session["observation"] if r.get("part") == part["name"]):
                at = rule.get("at", [])
                refs = at if isinstance(at, list) else [at]
                for ref in [ref[0] if isinstance(ref, list) else ref for ref in refs] + \
                        [rule[key] for key in ("blocked", "named", "held", "released") if key in rule]:
                    if ref != "start" and not ref.startswith("step "):
                        track.find(ops, ref)
                if rule["check"] == "cut_trace":
                    step = {key: script[int(rule[key][5:]) - 2] for key in ("blocked", "held", "released")}
                    self.assertEqual(step, {"blocked": {"release": "Down"}, "held": {"hold": "Backslash"},
                                            "released": {"release": "Backslash"}})
        self.assertEqual(set(rows) - typed, set())
        for row, entry in session["not_run"].items():
            self.assertTrue(entry["why"], row)
            self.assertIn(row, set(rows) | rules | {track.REPAIR_PART})
            self.assertEqual("palette" in entry, row in rows, row)
        for row in ("view.mode.raw", "view.mode.raw.clip", "view.mode.raw.antipode", "view.preset.global.ring_sheet",
                    "view.preset.global.hopf_rings"):
            self.assertNotIn(row, session["not_run"], "B21 and B22's rest run these rows")
        for row in ("view.preset.jumble_entry", "jumble.slice.split", "jumble.slice.shell", "jumble.repair.focus",
                    "jumble.repair.stage"):
            self.assertNotIn(row, session["not_run"], "B32's findings give these draft rows their handlers")
        self.assertIn("repair-keys", session["not_run"][track.REPAIR_PART]["why"])
        self.assertIn("exposed-face geometry", session["not_run"]["exposed-faces"]["why"],
                      "C6 F4: section 7's own example of a rule J1 cannot show")
        checked = [rule["rule"] for rule in session["observation"] if rule["rule"] not in session["not_run"]]
        self.assertEqual(list(dict.fromkeys(checked)), ["1", "2", "4", "5", "6", "cut-trace"],
                         "J1 counts six rules, not its nine entries")

    def test_rule_one_admits_only_the_solvers_stage_row(self):
        """B32 findings: rule 1 counts a staged record against J1 unless the stage row the solver typed staged it."""
        track = shell_module("track_j")

        def screens(row):
            dumps = [{"do": "start", "named": -1, "tuning": {"state_digest": "d"}, "stage": {"records": 0}}] +                     [{"do": "x", "named": -1, "tuning": {"state_digest": "d"}, "stage": {"records": 1}} for _ in range(4)]
            return dumps, [{"row": row, "open": 1, "last": 4}]
        self.assertEqual(track.state_unchanged(*screens("jumble.repair.stage"), {}, "wj-ia-300"), [])
        self.assertEqual(track.state_unchanged(*screens("jumble.tint.mode"), {}, "wj-ia-300"), ["1 records were staged"])

    def test_j1_counts_reach_and_lists_what_it_does_not_run(self):
        track = shell_module("track_j")
        source = shell_module("d02_run").data()
        rows = track.operations(source["table"], source["rows"])
        named = track.labels(source["table"], source["rows"])
        refusal = "not in this build yet"

        def session(typed, not_run):
            return {"format": track.FORMAT, "observation": [], "not_run": {row: {"palette": refusal, "why": "a test"}
                                                                           for row in not_run},
                    "parts": [{"name": "part", "state": "wj-ia-300", "resolution": "1280x720", "note": "a test",
                               "steps": [{"op": row} for row in typed]}]}

        def player(part, out, build, scripts, not_run, unasked=0, ran=()):
            script, ops = track.expand(part["steps"], not_run)
            dumps = self.screens(track, script, ops, {row: refusal for row in not_run if row not in ran}, named)
            dumps[-1]["stage"] = {"unasked": unasked}
            return dumps, ops, []

        with workspace_fixture("d02-j1-") as temp:
            out = Path(temp)
            code, record = track.j1(session(rows, rows[1:]), out / "pass", None, player=player)
            self.assertEqual((code, record["operations"], record["reached"], record["boundary"], record["problems"]),
                             (0, 1, 1, 0, []))
            self.assertTrue(track.line(record, True).startswith(
                "M600_D02_J1_PASS operations=1 reached=1 boundary=0 observation=0/0 not_run="))
            self.assertTrue((out / "pass" / track.RECORD).is_file())
            code, record = track.j1(session(rows[1:-1], rows[1:]), out / "short", None,
                                    player=lambda *a: player(*a, unasked=2, ran=(rows[1],)))
            self.assertEqual(code, 1)
            self.assertEqual(record["problems"], [
                f"reach: {rows[0]} ({named[rows[0]]}): no step runs it",
                f"reach: {rows[1]} is not_run but ran: take it off not_run",
                f"reach: {rows[-1]} is not_run but no step types it",
                "boundary: the Jumble host's BoundaryLedger counted 2 unasked acts"])
            with self.assertRaises(ValueError):
                track.j1(dict(session(rows, rows[1:]), not_run={"9": {"why": "no such rule"}}), out / "bad", None,
                         player=player)
            self.assertEqual(track.main(["--reduced", "--only", "j1", "--out", str(out / "pass")]), 2)
            # C6 F4: a rule is observed once, however many entries check it, and only when all of them pass.
            observation = [{"rule": "1", "part": "part", "check": "fake"}, {"rule": "1", "part": "part", "check": "fake"},
                           {"rule": "2", "part": "part", "check": "fake", "fail": True}]
            with unittest.mock.patch.dict(track.CHECKS, {"fake": lambda dumps, ops, rule, state:
                                                         ["differs"] if rule.get("fail") else []}):
                code, record = track.j1(dict(session(rows, rows[1:]), observation=observation), out / "rules", None,
                                        player=player)
            self.assertEqual((code, record["observation"]), (1, [1, 2]), "rule 1's two entries count once")
            self.assertIn("observation=1/2", track.line(record, False))

            # C6 F6: a screen without the BoundaryLedger's count is a problem, never a zero.
            def unread(*a):
                dumps, ops, problems = player(*a)
                del dumps[1]["stage"]
                return dumps, ops, problems
            code, record = track.j1(session(rows, rows[1:]), out / "unread", None, player=unread)
            self.assertEqual((code, record["problems"]), (1, ["part: boundary: 1 screens carry no BoundaryLedger count"]))
            self.assertEqual(track.boundary([{"stage": {"unasked": 2}}, {"stage": {}}, {}]), (2, 2))

    def test_j1_counts_every_draft_section_the_product_registers(self):
        """D02-19: J1's rows are every row of every section of command-rows-d02.json, which the product registers
        (commands by ShellJumble.AddRows, grip by GripFrame.AddDraftRows). A session that never types one of them, or a
        build whose palette has no route to it, fails J1 by its name."""
        track = shell_module("track_j")
        source = shell_module("d02_run").data()
        drafts = json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / "command-rows-d02.json"))
        sections = {name: rows for name, rows in drafts.items() if isinstance(rows, list)}
        self.assertEqual(set(sections), {"commands", "grip"})
        rows = track.operations(source["table"], source["rows"])
        for name, section in sections.items():
            self.assertLessEqual({row["id"] for row in section}, set(rows), name)
        overlay = "grip.frame.next"
        named = track.labels(source["table"], source["rows"])
        steps = [{"op": row} for row in rows if row != overlay]
        session = {"format": track.FORMAT, "observation": [], "not_run": {},
                   "parts": [{"name": "part", "state": "wj-ia-300", "resolution": "1280x720", "note": "a test",
                              "steps": steps}]}

        def player(part, out, build, scripts, not_run, unrouted=()):
            script, ops = track.expand(part["steps"], not_run)
            dumps = self.screens(track, script, ops, {}, named)
            for op in (op for op in ops if op["row"] in unrouted):
                for i in range(op["text"], op["enter"]):
                    dumps[i]["lines"] = []
            return dumps, ops, []

        with workspace_fixture("d02-j1-sections-") as temp:
            out = Path(temp)
            code, record = track.j1(session, out / "untyped", None, player=player)
            self.assertEqual((code, record["operations"], record["reached"]), (1, len(rows), len(rows) - 1))
            self.assertEqual(record["problems"], [f"reach: {overlay} ({named[overlay]}): no step runs it"])
            session["parts"][0]["steps"] = steps + [{"op": overlay}]
            code, record = track.j1(session, out / "unrouted", None, player=lambda *a: player(*a, unrouted={overlay}))
            self.assertEqual((code, len(record["problems"])), (1, 1))
            self.assertTrue(record["problems"][0].startswith(f"part: {overlay}: "), record["problems"])
            code, record = track.j1(session, out / "typed", None, player=player)
            self.assertEqual((code, record["operations"], record["reached"], record["problems"]),
                             (0, len(rows), len(rows), []))


class D02TwistStallSF3(unittest.TestCase):
    """SF3 (27 Nov 2026): a binding change at a twist places the host's border rows and refreshes Local's sections once,
    a readout row given the same slots changes nothing, and a commit adds one History row instead of rebuilding the
    list twice; the bind's and the key's steps rows name their parts."""

    def test_the_bind_holds_the_host_and_names_its_parts(self):
        jumble = text(PROJECT / "D02" / "ShellJumble.cs")
        bind = jumble[jumble.index("public static void Bind(string digests, long revision)"):jumble.index("private static void Rebind(")]
        self.assertEqual(bind.count("_host?.Hold();"), 3)  # Bind, Unknown and, at a switch of the solve (K2 P2), Unbind
        self.assertEqual(bind.count("_host?.Release()"), 3)
        self.assertIn('Timed("flush", () => _host?.Release());', bind)
        self.assertLess(bind.index("_host?.Hold();"), bind.index("Feed.Adopt(next);"))
        self.assertIn('return Kept(path, text => text, "record");', jumble)
        host = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleHost.cs")
        place = host[host.index("    private void Place()"):]
        self.assertTrue(place.splitlines()[2].strip().startswith("if (holding > 0) { placeDue = true; return; }"))
        self.assertIn("if (holding > 0 && --holding == 0 && placeDue) { placeDue = false; Place(); }", host)
        surface = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleSurface.cs")
        self.assertEqual(surface.count("RefreshOrHold();"), 9)  # eight setters, W5's facts of the cap too, and the section counts
        readouts = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "JumbleReadouts.cs")
        self.assertIn("if (ReferenceEquals(t, shownTokens) && SameShape(slots))", readouts)
        shell = text(PROJECT / "Shell.cs")
        for part in ("state_digest", "bind"):
            self.assertIn(f'("{part}", ', shell)
        self.assertIn('keySteps.Add(("chrome." + group.Key, 0, group.Sum(p => p.To - p.From)));', shell)

    def test_a_commit_adds_one_history_row(self):
        panels = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "SessionPanels.cs")
        self.assertIn("moves.Changed += Update; moves.Asked += Refresh;", panels)
        update = panels[panels.index("    public void Update()"):panels.index("    private Control CompletionRow(")]
        self.assertIn("if (Moves.Revision == was.Revision) return;", update)
        self.assertIn('Moves.Actions[^1] == "commit " + entry.Id', update)
        self.assertIn("List.AddChild(row); List.MoveChild(row, 1);", update)
        self.assertEqual(update.count("Refresh();"), 2)
        chrome = text(PROJECT / "ShellChrome.cs")
        start = chrome.index("void HistoryChanged()")
        handler = chrome[start:chrome.index("\n        }\n", start)]
        self.assertIn("if (Moves != null) Moves.Changed += HistoryChanged;", chrome)
        self.assertIn("history.Update();", handler)
        self.assertNotIn("history.Refresh();", handler)


class OverlayShellTests(unittest.TestCase):
    """K2 C1/C2: the launcher's safe mode, over the fake build, and where the shell joins the solver's customisations. What
    the window decides is tested in LookLab's core lane (tools/looklab/tests/K2C1Tests.cs)."""

    setUp = ProductBuild.setUp
    launched = D02Launch.launched

    def test_overlay_exports_are_callable(self):
        module = text(ROOT / "renderer" / "bridge" / "host" / "src" / "overlay.rs")
        rust_exports = re.findall(r'#\[no_mangle\]\s*pub (?:unsafe )?extern "C" fn (m6h_overlay_[a-z_]+)\(', module)
        self.assertEqual(rust_exports, [
            "m6h_overlay_open", "m6h_overlay_state", "m6h_overlay_shown", "m6h_overlay_lay",
            "m6h_overlay_preview", "m6h_overlay_undo", "m6h_overlay_commit", "m6h_overlay_copies",
        ])
        self.assertEqual(csharp_list("OverlayExports", "HostLibrary.Overlay.cs"), rust_exports)
        partial = text(PROJECT / "HostLibrary.Overlay.cs")
        for method, export in (
            ("public int OverlayOpen(IntPtr host, string folder, bool safeMode)", "m6h_overlay_open"),
            ("public int OverlayState(IntPtr host)", "m6h_overlay_state"),
            ("public int OverlayShown(IntPtr host, string confirmation)", "m6h_overlay_shown"),
            ("public int OverlayLay(IntPtr host, string product)", "m6h_overlay_lay"),
            ("public int OverlayPreview(IntPtr host, string request, out ulong id)", "m6h_overlay_preview"),
            ("public int OverlayUndo(IntPtr host, out ulong id)", "m6h_overlay_undo"),
            ("public int OverlayCommit(IntPtr host, ulong id)", "m6h_overlay_commit"),
            ("public int OverlayCopies(IntPtr host, string request)", "m6h_overlay_copies"),
        ):
            self.assertIn(method, partial)
            self.assertIn(f'"{export}"', partial)

    def test_safe_mode_needs_the_frame_and_is_never_measured(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        for flags in (["--safe-mode"], ["--frame", "--safe-mode", "--cold-start"]):
            out, said = self.temp / "refused", []
            self.assertEqual(self.launch.main(["--out", str(out), "--build", str(self.build), *flags], popen=refuse,
                                              out_stream=said.append), 2, flags)
            self.assertRegex(said[-1], "--safe-mode needs --frame|a safe-mode start is not measured")
            self.assertFalse(out.exists(), flags)

    def test_a_safe_mode_launch_sets_the_switch_and_records_it(self):
        code, started, out = self.launched(["--frame", "--safe-mode"])
        self.assertEqual(code, 0)
        self.assertEqual((started["env"]["M600_SAFE_MODE"], started["env"]["M600_CHROME"]), ("1", "1"))
        self.assertTrue(json.loads((out / "launch.json").read_text(encoding="utf-8"))["safe_mode"])
        shutil.rmtree(out)
        # Another launch starts without it, whatever the launcher's own environment has.
        with unittest.mock.patch.dict("os.environ", {"M600_SAFE_MODE": "1"}):
            code, started, out = self.launched(["--frame"])
        self.assertNotIn("M600_SAFE_MODE", started["env"])
        self.assertFalse(json.loads((out / "launch.json").read_text(encoding="utf-8"))["safe_mode"])
        # It is the variable that the shell reads.
        self.assertIn('SafeModeVariable = "M600_SAFE_MODE"', text(PROJECT / "OverlaySession.cs"))
        asked = self.between("Shell.cs", "private bool SafeModeAsked()", ";")
        self.assertIn("GetEnvironmentVariable(OverlaySession.SafeModeVariable), _shiftAtStart, PlatformKeys.ShiftHeld()", asked)

    def test_shift_is_read_from_the_platform_at_the_start_and_before_the_file(self):
        shell, keys = text(PROJECT / "Shell.cs"), text(PROJECT / "PlatformKeys.cs")
        self.assertIn("private readonly bool? _shiftAtStart = PlatformKeys.ShiftHeld();", shell)
        self.assertNotIn("GetAsyncKeyState", shell)
        # Without Windows or its library the key is unknown, and the program starts normally.
        held = self.between("PlatformKeys.cs", "public static bool? ShiftHeld()", "\n    }\n")
        self.assertLess(held.index("if (!OperatingSystem.IsWindows())"), held.index("GetAsyncKeyState(VkShift)"))
        self.assertIn("catch (Exception failure) when (failure is DllNotFoundException or EntryPointNotFoundException)", held)
        self.assertEqual(held.count("return null;"), 2)
        self.assertIn("VkShift = 0x10", keys)

    def test_the_own_changes_have_one_number_and_one_list_and_a_drag_has_its_line(self):
        adapter, frame, drag = text(PROJECT / "ShellAdapters.Overlay.cs"), text(FRAME / "ChromeFrame.cs"), text(FRAME / "PaneDrag.cs")
        self.assertIn("(own.Count > 0, OwnChanges.Chip(own), OwnChanges.Tip(own, Standing))", adapter)
        for joint in ("seat.Frame.Rebuilt {} Count;", "seat.Frame.Recoloured {} Count;", "Session.Changed {} Count;", "seat.Frame.Dragged {} Session.Dragged;"):
            for way in ("+=", "-="):
                self.assertEqual(adapter.count(joint.format(way)), 1, joint.format(way))
        # Keep and put back are the solver's press, by the row that the palette runs too.
        self.assertIn("_sheet.Asked += (row, place) => _seat?.Run(row, place, UserEvent.Click(row));", adapter)
        # Safe mode stays on the screen, in the band above the views.
        self.assertIn("States.Say(Special.SafeMode, StateBand.SafeMode(Session.SafeMode, OverlaySession.SafeModeLine)", adapter)
        # A drop and both kinds of divider tell of the drag.
        self.assertEqual((frame.count("split.DragEnded += () =>"), frame.count("TellDrag(split);")), (2, 2))
        self.assertIn("frame.DragBegins();\n        bool dropped = Release(drop);\n        frame.DragEnds();\n        return dropped;", drag)
        # The key sets are laid over the keys that the program ships, not over the solver's.
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertLess(chrome.index("Keymap shippedKeys = keymap;"), chrome.index("keymap = laid.Keys;"))
        self.assertIn('KeySets.Load(Path.Combine(folder, "keymaps"), registry, shippedKeys).Presets', chrome)

    def between(self, name: str, start: str, end: str) -> str:
        """The part of a source of the shell from `start`, which it has once, to the `end` after it."""
        source = text(PROJECT / name)
        self.assertEqual(source.count(start), 1, start)
        return source[source.index(start):source.index(end, source.index(start)) + len(end)]

    def in_order(self, source: str, *parts: str) -> None:
        places = []
        for part in parts:
            self.assertEqual(source.count(part), 1, part)
            places.append(source.index(part))
        self.assertEqual(places, sorted(places), parts)

    def test_the_file_is_opened_before_a_session_and_only_for_the_frame(self):
        shell = text(PROJECT / "Shell.cs")
        self.in_order(shell, "if (FrameFolder() is not null && !ShellChrome.SampleOn)\n        {\n            ShellAdapters.Overlay.Open(",
                      "ShellAdapters.Lifecycle.Start(hostLibrary, _host)", "hostLibrary.OpenSession(_host, puzzleCode")
        self.assertIn('GetEnvironmentVariable("M600_CHROME") == "1" ? ShellChrome.DesignFolder() : null',
                      self.between("Shell.cs", "private static string? FrameFolder()", ";"))
        # The frame opens under the same condition, so an opened file always has a window to say what is wrong with it.
        self.assertIn("if (FrameFolder() is not { } folder)", self.between("Shell.cs", "private void OpenChrome()", "return;"))

    def test_the_customisations_are_laid_once_over_every_shipped_key(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        self.in_order(chrome, "keymap = Keymap.Load(Path.Combine(folder, RowsA.KeyOverlay), registry, keymap);",
                      # A frame whose core did not open has no host any more: the file's reader is not asked then.
                      "if (live && overlay.Lay(workspaces, keymap, registry, look) is { } laid)", "frame.TakeWorkspaces(laid.Layouts, laid.Show);",
                      "appearance.Edit(a => a.Restore(overlay.Look), true, true);", "KeySets.Load(Path.Combine(folder, \"keymaps\"), registry, keymap)",
                      "var tracker = layoutTracker = FrameLayout.Tracker(frame, layouts);", "ShellAdapters.Overlay.Bind(new OverlayChrome(")
        # The product's own look is what a released value goes back to, so it is read before anything lies over it.
        self.assertLess(chrome.index("string startTheme = look.Theme;"), chrome.index("overlay.Lay("))
        # Each step of the window's layout history has the mark of the customisations it was made under, and puts them back.
        track = chrome[chrome.index("tracker.Track("):chrome.index("CallDeferred();", chrome.index("tracker.Track("))]
        self.assertEqual(track.count(".With(overlay)"), 2)

    def test_only_the_solvers_press_commits(self):
        # The one call of the host's commit is behind Apply, which refuses without the solver's action (K2C2ApplyIsTheSolversPress).
        calls = {path.name: text(path).count("OverlayCommit(") for path in PROJECT.rglob("*.cs")}
        self.assertEqual({name: count for name, count in calls.items() if count},
                         {"HostLibrary.Overlay.cs": 1, "ShellAdapters.Overlay.cs": 1})
        session = text(PROJECT / "OverlaySession.cs")
        self.assertEqual(session.count("_host!.Commit("), 1)
        self.in_order(session[session.index("private string? Apply(UserEvent? asked)"):], "if (asked == null) return SessionGate.SolverOnly;", "_host!.Commit(")
        # The preview sheet's button and the chip are the frame's own controls, so their rows carry the solver's action.
        self.assertIn('frame.RowCommand += (command, argument) => ExecuteAt(command, argument, null, UserEvent.Click("frame"));', text(PROJECT / "ShellChrome.cs"))
        # A run that asks for a customisation is prepared, and is never taken for a word of twists.
        shown = self.between("Editor/EditorPanel.cs", 'if (result.GetProperty("customisation") is { ValueKind: JsonValueKind.Object } changes)', 'if (result.GetProperty("filter")')
        self.in_order(shown, "Say(ShellAdapters.Overlay.Session.Prepare(changes.GetRawText()));", "return;")

    def test_a_layout_is_confirmed_by_a_picture_of_the_built_frame(self):
        # When it is confirmed is K2C2LayoutIsConfirmedOnceItIsShown's; here is what tells the window of a picture.
        adapter = text(PROJECT / "ShellAdapters.Overlay.cs")
        self.in_order(adapter, "RenderingServer.FramePostDraw += Session.Drawn;", "RenderingServer.FramePostDraw -= Session.Drawn;")
        self.assertIn("bool IOverlayWindow.Built => Frame.Built;", adapter)
        self.assertIn("public bool Built => !dirty;", text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui" / "ChromeFrame.cs"))
        calls = {path.name: text(path).count("OverlayShown(") for path in PROJECT.rglob("*.cs")}
        self.assertEqual({name: count for name, count in calls.items() if count},
                         {"HostLibrary.Overlay.cs": 1, "ShellAdapters.Overlay.cs": 1})

    def test_a_preview_ends_with_its_session(self):
        switched = self.between("Shell.Results.cs", "private void Switched(ulong revision)", "\n    }\n")
        self.assertRegex(switched, r"ShellAdapters\.Overlay\.Session\.SessionChanged\(\);\n    }\n$")
        # What belonged to the retired session goes before its last receipts are read, and the new one is followed after its first.
        self.in_order(switched, "ShellAdapters.Overlay.Session.Forget();", "TakeReceipts();", "((ISessionHost)this).Read();", "ShellAdapters.Overlay.Session.SessionChanged();")

    def test_an_answer_is_taken_before_the_window_follows_the_host(self):
        # Following asks the host again. That a call may bring another session is run in K2C2AnotherSessionOnTheWayOfACall.
        host = self.between("ShellAdapters.Overlay.cs", "private sealed class NativeHost(", "\n}\n")
        calls = re.findall(r"=> (.*library\.Overlay\w+\(host.*);", host)
        self.assertEqual(len(calls), len(re.findall(r"public int ", host)))
        for call in calls:
            self.assertRegex(call, r"^Shows\(Told\(library\.Overlay\w+\(host[^()]*\)\), follow\(\)\)$")
        self.assertIn("=> (code, library.Answer(host), code == HostLibrary.Ok ? \"\" : library.LastError(host));", host)
        # What was taken is what the window reads: the library is asked for an answer there and nowhere else.
        self.assertEqual(re.findall(r"library\.(?:Answer|LastError)\(", host), ["library.Answer(", "library.LastError("])
        self.assertIn("public string Answer() => _answer;", host)
        self.assertIn("public string LastError() => _error;", host)
        self.in_order(host[host.index("private int Shows("):], "(_answer, _error) = (told.Answer, told.Error);", "return told.Code;")
        self.assertEqual(len(re.findall(r"\b_(?:answer|error)\b(?=[^;\n]*(?<![=!<>])=(?![=>]))", host)), 4)

    def test_nothing_is_decided_by_a_sentence(self):
        # Every text that OverlaySession compares is a name of a place; the host's sentences are only shown.
        session = text(PROJECT / "OverlaySession.cs")
        self.assertEqual(set(re.findall(r'\.(?:Contains|StartsWith|EndsWith|IndexOf|Equals)\("([^"]*)"', session)),
                         {"knob.", "override.", "router[", "theme.", "tools."})
        self.assertNotRegex(session, r"(?:Message|Reason|error|LastError\(\))\s*(?:==|!=|is)\s*\"")
        self.assertNotIn("using Godot;", session, "LookLab's core lane compiles OverlaySession")

    def test_the_sheet_draws_what_a_customisation_changes(self):
        ui = ROOT / "tools" / "looklab" / "app" / "Chrome" / "Ui"
        sheet = text(ui / "LayoutPreviewSheet.cs")
        block = sheet[sheet.index("if (Changes.Count > 0)"):sheet.index("if (stale != null)")]
        self.assertIn('ChromeWidgets.Text(LayoutPreviews.ChangeLine(change), "", true)', block)
        # With the text style that stands: no colour, font or icon of its own.
        self.assertNotRegex(block, r"Override|Color|Icon|Glyph")
        frame = text(ui / "ChromeFrame.cs")
        self.assertIn("PreviewSheet.Changes = previews.Changes;", frame)
        self.assertIn("!ReferenceEquals(sheet.Preview, previews?.Current)) sheet.Close();", frame)
        # A new layout's name and arrangement reach the frame without a restart.
        self.assertIn("public WorkspaceSet Workspaces { get; private set; }", frame)
        self.assertIn("Workspaces = next; dirty = true;", frame)


class K2P2Lifecycle(unittest.TestCase):
    """K2 P2, the shell's half: the solve's lifecycle reaches the host through one file, with the arguments that
    lifecycle.rs takes, and a measured run opens and closes its session as it did. The rules themselves run in
    tools/looklab/tests/K2P2Tests.cs."""

    def setUp(self):
        self.rust = text(ROOT / "renderer" / "bridge" / "host" / "src" / "lifecycle.rs")
        self.model = text(PROJECT / "SessionLifecycle.cs")
        self.adapter = text(PROJECT / "ShellAdapters.Lifecycle.cs")
        self.shell = text(PROJECT / "Shell.cs")

    def test_each_row_sends_only_arguments_the_host_takes(self):
        allowed = {row: set(re.findall(r'"([a-z]+)"', fields)) for row, fields in
                   re.findall(r'"(session\.(?:new|resume|practice|reset))" => &\[(.*?)\]', self.rust)}
        self.assertEqual(set(allowed), {"session.new", "session.resume", "session.practice", "session.reset"})
        names = dict(re.findall(r'(New|Resume|Reset|Practice) = "(session\.[a-z]+)"', self.model))
        request = self.model[self.model.index("private string Request("):self.model.index("private static string PracticeFolder(")]
        sent = {row: set() for row in allowed}
        for name, line in re.findall(r"case (New|Resume|Reset|Practice)\b[^\n]*?: (json[^\n]*)", request):
            sent[names[name]].update(re.findall(r'WriteString\("([a-z]+)"', line))
        for row in sent:
            self.assertTrue(sent[row], row)
            if row != "session.reset":
                sent[row].add("menu")
            if row != "session.resume":
                sent[row].add("confirm")
            self.assertLessEqual(sent[row], allowed[row], row)
        self.assertIn('if (menu != null && command != Reset && !Crosses(command)) json.WriteString("menu", menu);', request)
        self.assertIn('if (command != Resume) json.WriteBoolean("confirm", true);', request)

    def test_the_confirmation_is_the_solver_s_press(self):
        # The one place that writes the confirmation is the request, and a request of a row that needs one is built only
        # behind the press of the question's own button. The rescue of a damaged solve has a request of its own (K2 W12.2), which
        # is sent from one place, behind the same press.
        self.assertEqual(self.model.count('"confirm", true'), 1 + 1)
        rescue = self.model[self.model.index("private string Request(Rescue of,"):]
        self.assertIn('json.WriteBoolean("confirm", true);', rescue[:rescue.index("});")])
        rescued = self.model[self.model.index("private SolveCall Rescued("):self.model.index("private SolveCall? Hurt(")]
        self.assertEqual((self.model.count("Request(of"), rescued.count("Request(of")), (2, 2))
        self.assertEqual(self.model.count(" Rescued("), 1 + 1)
        run = self.model[self.model.index("public SolveCall Run("):self.model.index("private SolveCall Asking(")]
        self.assertIn('if (given == ConfirmArgument) return asked is { Kind: "click", Input: QuestionInput } ? Confirmed(command, asked) : '
                      'new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed);', run)
        # Without that press only rows that need none are sent: session.resume, session.practice when nothing is lost (B-42), and the solve that the start names.
        self.assertIn("if (command is Resume or Exit)", run)
        self.assertEqual(run.count("Send("), 2)
        self.assertLess(run.index("Confirmed("), run.index("Send(command, given)"))
        self.assertEqual(self.model.count(" Confirmed("), 2)
        # A question that names unsaved texts has one such answer too, and what it gives up is given up behind the same press.
        confirmed = self.model[self.model.index("private SolveCall Confirmed("):self.model.index("private IReadOnlyList<string> Tells(")]
        self.assertEqual(confirmed.count("Send("), 1)
        self.assertEqual(self.model.count("Send("), 5)
        self.assertEqual(confirmed.count(" Rescued("), 1)
        self.assertIn("return Send(Resume, folder, start: true);", self.model)
        # No text is closed by the window: the yes goes with the request of the switch, and is made of that question's texts alone.
        self.assertNotIn("file.document.close", self.model)
        self.assertEqual(self.model.count("new Yes("), 1)
        self.assertIn("Question.Texts.Count == 0 ? null : new Yes(Question.Texts)", confirmed)
        self.assertEqual(self.model.count("GivesUp(json, yes);"), 2)
        self.assertEqual(self.model.count("yes?.Gives"), 1)
        # Each of the two sheets makes the press's event where its own yes is pressed.
        self.assertEqual(self.adapter.count("UserEvent.Click("), 2)
        self.assertEqual(self.adapter.count("UserEvent.Click(SessionLifecycle.QuestionInput)"), 2)
        self.assertIn("button.Pressed += () => Answer(word, UserEvent.Click(SessionLifecycle.QuestionInput));", self.adapter)
        self.assertIn("ShellAdapters.Services.Asks(question, () => Answered(question, (question.Answers[0], "
                      "UserEvent.Click(SessionLifecycle.QuestionInput))),", self.adapter)
        asks = text(PROJECT / "ShellAdapters.Services.cs")
        self.assertIn("new(question.Answers[0], yes), left);", asks[asks.index("public void Asks("):asks.index("public void Switched()")])

    def test_only_the_adapter_calls_the_lifecycle(self):
        # The window writes no inventory of its own: the texts of a solve have one source, the host's documents, and the tabs of
        # workspace.json could bring the same text back beside it (SessionLifecycle.cs).
        for path in sorted(PROJECT.rglob("*.cs")):
            if ".godot" in path.parts or path.name == "HostLibrary.Lifecycle.cs":
                continue
            source = text(path)
            self.assertNotIn(".SessionInventory(", source, path.name)
            if path.name != "ShellAdapters.Lifecycle.cs":
                self.assertNotIn("ibrary.Lifecycle(", source, path.name)

    def test_a_measured_run_keeps_its_start_and_its_close(self):
        start = self.shell[self.shell.index("if (ShellAdapters.Lifecycle.Start(hostLibrary, _host) is { } started)"):]
        self.assertLess(start.index("else if (withSession)"), start.index("hostLibrary.OpenSession(_host, puzzleCode, session!, menu!,"))
        self.assertIn('var measured = ShellChrome.SampleOn || Named("M600_MEASURED") == "1";', self.adapter)
        begins = self.model[self.model.index("public void Begins("):]
        self.assertIn("if (measured) Runs = menu != null ? folder : null;", begins[:begins.index("\n    }")])
        self.assertIn("public bool Durable => _lifecycle?.Open.IsOpen == true;", self.adapter)
        # The switch is the launcher's, for every run that brings a session of its own: no folder and no file decides it.
        launch = shell_module("launch")
        self.assertIn("M600_MEASURED", launch.SHELL_VARIABLES)
        self.assertNotIn("File.Exists(", begins[:begins.index("\n    }")])
        disk = text(ROOT / "rust" / "c600-session" / "src" / "store.rs")
        self.assertIn('const JOURNAL: &str = "journal";', disk)

    def test_a_launch_opens_an_existing_solve_itself(self):
        # The build, the launcher and the machine of ProductBuild's launches.
        launches = ProductBuild("test_jumble_on_launches_on_its_own_fixture")
        launches.setUp()
        self.addCleanup(launches.doCleanups)
        launch, build, temp = launches.launch, launches.build, launches.temp
        started, lines = {}, []

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(env=env)
            return Process()

        def run(*flags, start=popen):
            return launch.main(["--out", str(temp / "run"), "--build", str(build), "--run-id", "r5", *flags],
                               popen=start, out_stream=lines.append, machine=FakeMachine(),
                               state=temp / "last-exit.json")

        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        solve = temp / "my solve"
        solve.mkdir()
        # A folder without a journal is no solve, and a launch that brings a session of its own opens none.
        self.assertEqual(run("--session", str(solve), start=refuse), 2)
        self.assertEqual(lines[-1], "launch: --session: no solve in my solve (a solve's folder holds a journal)")
        (solve / "journal").write_bytes(b"the solver's journal")
        for flags in (["--cold-start"], launches.lx4, ["--sample", "--frame"]):
            self.assertEqual(run("--session", str(solve), *flags, start=refuse), 2)
            self.assertIn(f"{flags[0]} runs on a session of its own", lines[-1])
        self.assertEqual(run("--session", str(build / "session-fixture" / "session"), start=refuse), 2)
        self.assertIn("the build's own fixture", lines[-1])
        self.assertFalse((temp / "run").exists())
        # The shell gets the folder itself and no fixture, and nothing is copied.
        self.assertEqual(run("--session", str(solve)), 0, lines)
        self.assertEqual(started["env"]["M600_SESSION_DIR"], str(solve.resolve()))
        self.assertNotIn("M600_SESSION_FIXTURE", started["env"])
        self.assertTrue(started["env"]["M600_TWIST_MENU"])
        # P2-03: only the frame can show what the host says about the solve, so the solve brings it.
        self.assertEqual(started["env"]["M600_CHROME"], "1")
        self.assertFalse((temp / "run" / "session").exists())
        self.assertEqual((solve / "journal").read_bytes(), b"the solver's journal")
        record = text(temp / "run" / "launch.json")
        self.assertIs(json.loads(record)["existing_solve"], True)
        self.assertNotIn("my solve", record)
        self.assertIs(json.loads(text(temp / "run" / "startup.jsonl").splitlines()[0])["cold"]["fresh_session_copy"], False)
        plain = launches.run_plain()
        self.assertIs(json.loads(text(plain / "launch.json"))["existing_solve"], False)
        self.assertTrue((plain / "session" / "journal").is_file())

    def test_a_solver_s_start_brings_no_session(self):
        # P2-16: the first solve is made in the window. The start gives the frame and the twist menu, which the host needs for a
        # solve of either puzzle, and no folder and no fixture; every start with a session of its own says that it has one.
        launches = ProductBuild("test_jumble_on_launches_on_its_own_fixture")
        launches.setUp()
        self.addCleanup(launches.doCleanups)
        launch, build, temp = launches.launch, launches.build, launches.temp
        started, lines = {}, []

        class Process:
            def wait(self):
                return 0

        def popen(arguments, cwd, env):
            started.update(env=env)
            return Process()

        def run(name, *flags, start=popen):
            return launch.main(["--out", str(temp / name), "--build", str(build), "--run-id", name, *flags],
                               popen=start, out_stream=lines.append, machine=FakeMachine(), state=temp / "last-exit.json")

        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        self.assertEqual(run("solver", "--solve"), 0, lines)
        env = started["env"]
        self.assertEqual((env["M600_CHROME"], env["M600_TWIST_MENU"]), ("1", str(build.resolve() / "menu" / "wj-I_a.json")))
        for name in ("M600_SESSION_DIR", "M600_SESSION_FIXTURE", "M600_MEASURED", "M600_SAMPLE"):
            self.assertNotIn(name, env)
        self.assertFalse((temp / "solver" / "session").exists())
        record = json.loads(text(temp / "solver" / "launch.json"))
        self.assertEqual((record["solver_start"], record["existing_solve"], record["opened"]), (True, False, None))
        self.assertIs(json.loads(text(temp / "solver" / "startup.jsonl").splitlines()[0])["cold"]["fresh_session_copy"], False)
        # An existing solve is the solver's too, and any other start is a run that brings its own session.
        solve = temp / "my solve"
        solve.mkdir()
        (solve / "journal").write_bytes(b"the solver's journal")
        self.assertEqual(run("named", "--session", str(solve)), 0, lines)
        self.assertNotIn("M600_MEASURED", started["env"])
        for name, flags in (("plain", []), ("frame", ["--frame"]), ("jumble", ["--frame", "--puzzle", "jumble-on"]),
                            ("sample", ["--frame", "--sample"]), ("d02", ["--frame", "--d02"])):
            started.clear()
            self.assertEqual(launch.main(["--out", str(temp / name), "--build", str(build), "--run-id", name, *flags],
                                         popen=lambda arguments, cwd, env, **options: popen(arguments, cwd, env),
                                         out_stream=lines.append, machine=FakeMachine(), state=temp / "last-exit.json"), 0, lines)
            self.assertEqual((name, started["env"].get("M600_MEASURED")), (name, "1"))
            self.assertEqual(started["env"]["M600_SESSION_DIR"], str((temp / name).resolve() / "session"))
            self.assertIs(json.loads(text(temp / name / "launch.json"))["solver_start"], False)
        # It goes with nothing that brings a session, and the puzzle is chosen where a solve is made.
        for flags, says in ((["--session", str(solve)], "--session"), (["--cold-start"], "--cold-start"), (launches.lx4, "--lx4"),
                            (["--sample", "--frame"], "--sample"), (["--puzzle", "jumble-on"], "when a solve is made")):
            self.assertEqual(run("refused", "--solve", *flags, start=refuse), 2)
            self.assertIn(says, lines[-1])
            self.assertFalse((temp / "refused").exists())

    def test_a_launch_records_what_was_opened(self):
        # P2-06: the puzzle that a solve runs and whether it opened are the shell's to say, from the host's answer. The
        # options are recorded as what the launch asked for, and the solve's folder is recorded nowhere.
        launches = ProductBuild("test_jumble_on_launches_on_its_own_fixture")
        launches.setUp()
        self.addCleanup(launches.doCleanups)
        launch, build, temp = launches.launch, launches.build, launches.temp
        solve = temp / "my solve"
        solve.mkdir()
        (solve / "journal").write_bytes(b"the solver's journal")

        def record(name, asked, row):
            out = temp / name

            class Process:
                def wait(self):
                    if row is not None:
                        (out / "events.jsonl").write_text(json.dumps(row) + '\n{"t": "key"}\n', encoding="utf-8")
                    return 0
            self.assertEqual(launch.main(["--out", str(out), "--build", str(build), "--run-id", name, "--puzzle", asked,
                                          "--session", str(solve)], popen=lambda arguments, cwd, env: Process(),
                                         out_stream=lambda line: None, machine=FakeMachine(),
                                         state=temp / "last-exit.json"), 0)
            body = text(out / "launch.json")
            self.assertNotIn("my solve", body)
            return {key: json.loads(body)[key] for key in ("puzzle", "existing_solve", "opened")}

        for ran, asked in (launch.PUZZLES, launch.PUZZLES[::-1]):
            self.assertEqual(record("ran-" + ran, asked, {"t": "run", "puzzle": ran, "opened": ran}),
                             {"puzzle": asked, "existing_solve": True, "opened": ran})
        refused = {"puzzle": "jumble-on", "existing_solve": True, "opened": None}
        self.assertEqual(record("refused", "jumble-on", {"t": "run", "puzzle": "jumble-on", "opened": None}), refused)
        self.assertEqual(record("no-log", "jumble-on", None), refused)
        self.assertEqual(record("other", "jumble-on", {"t": "run", "opened": str(solve)}), refused)
        # The shell writes the row's field when a session is open and from the host's own answer.
        log = text(PROJECT / "EventLog.cs")
        self.assertIn('json.WriteString("opened", _opened);', log)
        self.assertEqual(launch.EVENTS, re.search(r'const string FileName = "(.*?)";', log).group(1))
        note = self.shell[self.shell.index("private void NoteSolve()"):]
        note = note[:note.index("\n    }")]
        self.assertIn("if (!_session || !ShellAdapters.Lifecycle.Durable ||", note)
        self.assertLess(note.index("library.StateDigest(_host) == HostLibrary.Ok"), note.index("log.Opened("))
        ready = self.shell[self.shell.index("public override void _Ready()"):self.shell.index("private void NoteSolve()")]
        self.assertLess(ready.index("OpenChrome();"), ready.index("NoteSolve();"))

    def test_a_solve_is_never_opened_without_the_frame(self):
        # P2-03: the launcher says that the solve brings the frame, and a start without it leaves the solve closed.
        help_line = re.search(r'"--session".*?help="(.*?)"\)', re.sub(r'"\s*\n\s*"', "", text(SHELL / "launch.py")), re.S)
        self.assertTrue(help_line.group(1).endswith("; opens the frame too"), help_line.group(1))
        start = self.adapter[self.adapter.index("public OpenedSession? Start("):self.adapter.index("public void Attach(")]
        self.assertLess(start.index('if (folder != null && Named("M600_CHROME") != "1")'), start.index("GD.PushWarning("))
        self.assertNotIn(".Start(", start)

    def test_a_bad_close_is_told_before_the_quit(self):
        begin = self.shell[self.shell.index("private void BeginClose()"):self.shell.index("private void FinishClose(bool answered)")]
        self.assertLess(begin.index("if (!ShellAdapters.Services.Leaves(BeginClose))"), begin.index("HideWindow();"))
        finish = self.shell[self.shell.index("private void FinishClose(bool answered)"):self.shell.index("private bool TellClose(")]
        self.assertLess(finish.index("_log?.Correctness("), finish.index("if (TellClose(closed))"))
        self.assertLess(finish.index("if (TellClose(closed))"), finish.index("GetTree().Quit("))
        self.assertIn("var stays = closed.Code == HostLibrary.SessionRefused;", self.shell)


class SolveState(unittest.TestCase):
    """K2 P2, read 1: twice a surface kept something of the solve that was left. Each member of the window's classes that
    could is named in renderer/shell/solve-state.json with what a switch does with it (tests/solve_state.py)."""

    VERDICTS = ("cleared", "follows", "window", "texts", "sample", "value")

    def setUp(self):
        self.ledger = json.loads(text(SHELL / "solve-state.json"))
        self.cleared = {path: entry.split(": ") for path, entry in self.ledger["cleared"].items()}

    def unnamed(self, members):
        """What the ledger does not name, and what it names that is not there."""
        named = [(owner, name) for owner, names in self.cleared.values() for name in names.split()]
        named += [(owner, name) for verdict in self.VERDICTS[1:]
                  for owner, names in self.ledger[verdict].items() for name in names.split()]
        self.assertEqual(sorted({one for one in named if named.count(one) > 1}), [], "named with two verdicts")
        found = {(owner, name) for owner, names in members.items() for name in names}
        return sorted(found - set(named)), sorted(set(named) - found)

    def test_every_member_that_can_keep_a_solve_is_named(self):
        self.assertEqual(tuple(self.ledger)[2:], self.VERDICTS)
        new, gone = self.unnamed(solve_state.members())
        self.assertEqual(new, [], "does the next solve still see these? Clear them, or name them as kept, in "
                                  "renderer/shell/solve-state.json (the verdicts are in tests/solve_state.py)")
        self.assertEqual(gone, [], "renderer/shell/solve-state.json names members that are gone")

    def test_a_new_member_is_found(self):
        head = "public static class ShellPick\n{"
        source = text(PROJECT / "D02" / "ShellPick.cs")
        self.assertEqual(source.count(head), 1)
        added = """
            private static (int Piece, ulong At)? _earlier;   // a field
            private static readonly Dictionary<int, string> Kept = new() { [1] = "};" };
            internal static string? Last { get; private set; } = $"{(true ? "a;" : "b")}";
            private int one = 1, two;
            private static readonly string[] Words = { "a" };
            private static readonly int[] Selected = new int[4];
            private const int Three = 3;
            private static Func<int>? _asks;
            private static Label? _label;
            public static int Sum => Kept.Count + (Last == null ? 1 : 2);
            public static event Action? Told;
            private static int Twice(int value) { int local = value; return local * 2; }
            private sealed class Inner { public List<int> Held { get; } = new(); }
            private static readonly System.Collections.Concurrent.ConcurrentDictionary<int, string> Shared = new();
            private static readonly PriorityQueue<int, long> Ranked = new();
            private static readonly ImmutableArray<int> Fixed = ImmutableArray<int>.Empty;
            private static readonly ConditionalWeakTable<object, string> Tagged = new();
            private static readonly ObservableCollection<int> Watched = new();
            private sealed class Captured(List<int> given, int turn = 0, string only = "", string unused = "")
            {
                public int Next() => given.Count + only.Length + turn++;
            }
        """
        code = solve_state.blank(source.replace(head, head + added))
        before = solve_state.blank(source)
        new, _ = self.unnamed(solve_state.members(tuple(code if one == before else one for one in solve_state.project())))
        self.assertEqual(new, [("ShellPick", name) for name in ("Fixed", "Kept", "Last", "Ranked", "Selected", "Shared", "Tagged",
                                                                "Watched", "Words", "_earlier", "one", "two")]
                         + [("ShellPick.Captured", "given"), ("ShellPick.Captured", "turn"), ("ShellPick.Inner", "Held")])

    def test_what_is_cleared_is_cleared_by_the_calls_it_names(self):
        self.assertRegex(solve_state.method("LifecycleAdapter.Switched"), r"\{\s*var typed = [^;]*;\s*var filter = [^;]*;\s*Clear\(seat, lifecycle\);\s*seat\.Switched\(")
        self.assertEqual(solve_state.Reader().wrong(self.ledger), [], "renderer/shell/solve-state.json says of these what the "
                                                                      "code does not do")

    def test_a_wrong_entry_is_found(self):
        # P2-19. An entry of the list that the code does not bear out: what the method only reads, what another one clears, and
        # what a switch clears although it is named as kept.
        def said(change):
            ledger = json.loads(json.dumps(self.ledger))
            change(ledger)
            return solve_state.Reader().wrong(ledger)
        forget = "JumbleHost.ForgetSolve > LocalCap.Forget"
        self.assertEqual(said(lambda ledger: ledger["cleared"].update({forget: "LocalCap: Last Named Shown"})),
                         [f"{forget}: LocalCap.Forget does not clear LocalCap.Named"])
        marks = "ShellStatus.Switched > SolveMarks.Open"
        self.assertEqual(said(lambda ledger: ledger["cleared"].update({marks: "SolveMarks: PositionsAt solve suspended"})),
                         [f"{marks}: SolveMarks.Open does not clear SolveMarks.PositionsAt"])
        self.assertEqual(said(lambda ledger: ledger["window"].update({"ShellCards": "_locations"})),
                         ["ShellCards.Clear: ShellCards.Clear clears ShellCards._locations, which is named as window"])
        self.assertEqual(said(lambda ledger: ledger["cleared"].update({"ShellPick.Retire > ShellSlice.Forget": "ShellSlice: Restyle"}))[0],
                         "ShellPick.Retire > ShellSlice.Forget: ShellPick.Retire does not call ShellSlice.Forget")

    def test_a_method_that_only_names_a_member_clears_nothing(self):
        # P2-19. The same list over a source that keeps the member: read, compared, given back to itself, cleared on another
        # object, or left to a method of the same name on another class.
        def said(name, old, new):
            source = text(next(PROJECT.rglob(name)))
            self.assertEqual(source.count(old), 1, old)
            before, after = solve_state.blank(source), solve_state.blank(source.replace(old, new))
            return solve_state.Reader(tuple(after if one == before else one for one in solve_state.project())).wrong(self.ledger)
        retire = ["ShellPick.Retire: ShellPick.Retire does not clear ShellPick._pickedHoverAt"]
        for kept in ("Told(_pickedHoverAt);", "if (_pickedHoverAt == null) return;", "_pickedHoverAt = Later(_pickedHoverAt);",
                     "_pickedHoverAt ??= null;", "Pending._pickedHoverAt = null;", ""):
            with self.subTest(kept=kept):
                old = "        _pickedHoverAt = null;\n        Clear();"
                self.assertEqual(said("ShellPick.cs", old, f"        {kept}\n        Clear();"), retire)
        self.assertEqual(said("ShellStatus.cs", "        Solve.Open(folder, practiceOf);", "        ShellTint.Open(folder, practiceOf);"),
                         ["ShellStatus.Switched > SolveMarks.Open: ShellStatus.Switched does not call SolveMarks.Open",
                          "ShellStatus.Switched > SolveMarks.Open > SolveMarks.Clear: ShellStatus.Switched does not call SolveMarks.Open"])


class ControlRows(unittest.TestCase):
    """K2 SM-01: a control does what a row of the command table does, so the palette, the help and the history know it too."""

    CHROME = ROOT / "tools" / "looklab" / "app" / "Chrome"
    # Commands that a control hands over and that neither the table nor a file of draft rows has.
    WINDOW_ROWS = {
        "work.changes.open": "the list of the solver's own changes is a surface of the window (K2 C1)",
        "work.changes.keep": "it writes the solver's file of customisations by the rows that the host stages (K2 C1)",
        "work.changes.restore": "it is one step of the layout history, made of the rows of what it puts back (K2 C1)",
        "work.layout.retry": "it asks again for a change of the layout that waits (K2 C1)",
        "work.modules.open": "the list of the program's modules is a surface of the window; what is pressed in it is no row, so no key, script or macro has it (K2 gap 26w)",
        "work.modules.save": "it puts the script in hand into the solver's library by a write of the host, after the sheet (K2 P7)",
        "work.modules.package": "it writes a package of the solver's own scripts to the file that they choose (K2 P7)",
        "work.script.run": "it checks an open script and runs it as its own button does, which are rows of their own (K2 P7)",
        "work.tool.show": "it shows one of the solver's own tools over the script; the host keeps nothing of it (K2 P7)",
        "work.stage.show": "it shows the stage of the text in hand in a view of the window (K2 P7)",
        "work.notebook.pause": "it is the window's own wish not to run cells again by itself, for as long as it is open (K2 P7)",
        "view.left_pieces": "it shows or hides the window's own marks on the pieces that are left; the host keeps nothing of it (K2 W3)",
        "research.folder.open": "opens or starts a research session folder; takes a typed path or opens the file dialog (K2 M9)",
        "research.files.add": "grants files for reading in the open research session; takes a typed path or opens the file dialog (K2 M9)",
        "file.session.restore": "the host's own name for the job that opens a backup beside the solve; the solver presses it on the page of the backup, and no key, script or macro has it (K2 P9)",
        "script.layout.orbit_plan": "it is the shipped script of an orbit's plan, and a script's row has the script's name",
        "session.rescue": "it is the host's alone: it makes a new solve of a damaged one on the solver's yes, and no layer is open that could take it (K2 W12.2)",
    }
    # What the solver sets by a press or a gesture that has no row, or a draft row. Each has its reason.
    NO_ROW = {
        "ScaleSlider": "the display's scale belongs to the screen and is no command",
        "OtherCharacter": "a comparison of the two ways to draw a family, for the choice of a theme",
        "KnobReset": "the knobs of the family in force; theme.tune sets one, and token.override.reset puts a colour back",
        "Knob": "a drag of theme.tune, which takes the value at its end",
        "Scene look": "theme.select takes the family and its look in one argument; this is the look alone",
        "HighContrast": "the draft row appearance.high_contrast.set",
        "PieceButtons": "the draft row appearance.piece_buttons.set",
        "Names of buttons": "window setting for short names below icons (until I know them / always / never), kept in settings.json",
        "ButtonNamesReset": "resets the window's per-button use counts back to zero so short names show again",
        "EdgeSigns": "a setting of the look, kept as the others are; the row view.mark.next goes to a mark without it",
        "the two bodies to nudge": "a picture in the window for a new solve, with no state",
        "the window after a whole solve": "it follows an event of the session (T-13); its marks are reward.set's",
        "the position in an open replay": "a gesture of that view, like its camera; view.preview.scrub moves a preview only",
        "looking while a key is held": "R-18: the look ends with the key, so nothing is kept that a row could set",
    }
    # Each control of the solve that K2 draws: where it is drawn, its row, and where the window or the host carries it out.
    # A row whose control is None is not drawn yet.
    CONTROLS = (
        ("New solve", "SessionLifecycle.cs", 'New = "session.new"', "session.new", "SessionLifecycle.cs", "command is New or Resume"),
        ("Layout", "LayoutPreviews.cs", 'ApplyRow = "work.layout.set"', "work.layout.set", "RowsA.cs", "LayoutRow or FocusRow"),
        ("Reset the layout", "RowsC.cs", 'LayoutResetRow = "work.layout.reset"', "work.layout.reset", "RowsC.cs", "LayoutResetRow =>"),
        ("Go on from here", "SolveHistoryPanel.cs", "SolveHistory.RollRow, SolveHistory.Of(target)", "session.rollback", "SolveHistory.cs", "PartialRow or RollRow"),
        ("View after entry", "SolveHistoryPanel.cs", "PastView.Argument(entry)", "view.open", "PastView.cs", "HistoryViews.OpenRow"),
        ("Orbit", "OrbitRail.cs", 'Safe.Raise(Command, "orbit.switch"', "orbit.switch", "table.rs", '"orbit.switch",'),
        ("Theme", "AppearancePanel.cs", 'Choice("Theme"', "theme.select", "ShellChrome.cs", 'case "theme.select":'),
        ("Density", "AppearancePanel.cs", 'Choice("Density"', "density.preset.set", "ShellChrome.cs", 'case "density.preset.set":'),
        ("ReducedMotion", "AppearancePanel.cs", 'Name = "ReducedMotion"', "motion.reduced.set", "ShellChrome.cs", 'case "motion.reduced.set":'),
        ("Rewards", "AppearancePanel.cs", "Name = SettingsList.RewardsControl", "reward.set", "RowsSettings.cs", "or SettingRows.MarksRow"),
        ("Rewards of one moment", "AppearancePanel.cs", "Name = SettingsList.MarkControl(occasion)", "reward.set", "RowsSettings.cs", "or SettingRows.MarksRow"),
        ("List repairs", "JumbleLists.cs", '"RepairAsk"', "jumble.repair.list", "JumbleRepairs.cs", 'ListRow = "jumble.repair.list"'),
        ("Stop repair list", "JumbleLists.cs", '"RepairStop"', "job.stop", "JumbleRepairs.cs", "CancelRow = SessionRows.Stop"),
        (None, "AppearancePanel.cs", "Sound", "sound.set", "RowsSettings.cs", "command is SettingRows.SoundRow"),
        ("Export macros", "ShelfPages.cs", 'Row("MacrosExport"', "file.macro.export", "SessionServices.cs", "case MacroExport:"),
        ("Import macros", "ShelfPages.cs", 'Row("MacrosImport"', "file.macro.import", "SessionServices.cs", "case MacroImport:"),
        ("Confirm macro import", "MacroFilesSheet.cs", "importBtn.Name = ImportName", "file.macro.import", "SessionServices.cs", "case MacroImport:"),
    )

    @classmethod
    def setUpClass(cls):
        cls.table = {row["id"]: row for row in json.loads(text(ROOT / "docs" / "progress" / "1.0" / "command-table.json"))["commands"]}
        cls.drafts = {row["id"] for name in ("d02", "d03", "draft")
                      for rows in json.loads(text(ROOT / "tools" / "looklab" / "data" / "design" / f"command-rows-{name}.json")).values()
                      if isinstance(rows, list) for row in rows if isinstance(row, dict) and "id" in row}
        files = [path for folder in (PROJECT, cls.CHROME) for path in folder.rglob("*.cs") if not {"obj", "bin", ".godot"} & set(path.parts)]
        cls.sources = {}
        for path in [*files, ROOT / "rust" / "c600-command" / "src" / "table.rs"]:
            cls.sources[path.name] = cls.sources.get(path.name, "") + text(path)

    def test_SM01_every_visible_control_has_a_row_and_a_handler(self):
        # Every command that a control's code hands over by its name, and every name of a row that the code keeps.
        sent = {}
        for name, source in self.sources.items():
            for found in re.finditer(r'\b(?:Execute|ExecuteAt|Send|Run)(?:\?\.Invoke)?\(\s*"([a-z]+(?:\.[a-z_]+)+)"', source):
                sent.setdefault(found[1], name)
            for line in re.findall(r"\bconst string [^;]*;", source):
                for found in re.finditer(r'\b\w*Row\s*=\s*"([a-z]+(?:\.[a-z_]+)+)"', line):
                    sent.setdefault(found[1], name)
        self.assertGreater(len(sent), 100, "the names of the rows are no longer read")
        self.assertEqual({row: name for row, name in sent.items() if row not in self.table.keys() | self.drafts | self.WINDOW_ROWS.keys()}, {},
                         "a control asks for a row that nothing names")
        self.assertEqual(self.WINDOW_ROWS.keys() - sent.keys(), set(), "an exception for a row that no control asks for")
        self.assertEqual(self.WINDOW_ROWS.keys() & (self.table.keys() | self.drafts), set(), "an exception for a row that is named by now")
        # K2's own controls, each with its row and with who carries it out.
        for control, drawn, draws, row, handled, handles in self.CONTROLS:
            with self.subTest(control=control, row=row):
                self.assertIn(row, self.table)
                self.assertIn(handles, self.sources[handled], "nothing carries it out")
                (self.assertNotIn if control is None else self.assertIn)(draws, self.sources[drawn], "it is drawn, or not, against the list")
        # The Appearance panel is read whole: a control that is added there needs a line in one of the two lists.
        panel = self.sources["AppearancePanel.cs"]
        named = set(re.findall(r'\bChoice\("([^"]+)"', panel)) | set(re.findall(r'\bName = "(\w+)"', panel)) - {"AppearancePanel"}
        named |= {{"SettingsList.RewardsControl": "Rewards", "SettingsList.MarkControl(occasion)": "Rewards of one moment",
                   "SettingsList.ButtonsControl": "PieceButtons", "SettingsList.SignsControl": "EdgeSigns"}[name] for name in re.findall(r"\bName = (SettingsList\.(?!ChoiceControl)\w+(?:\(\w+\))?)", panel)}
        named |= {"Knob"} if 'slider.Name = id + "Knob"' in panel else set()
        known = {control for control, *_ in self.CONTROLS} | self.NO_ROW.keys()
        self.assertEqual(named - known, set(), "a control of the panel has no row and no reason")
        self.assertLessEqual({"Rewards", "Rewards of one moment", "ReducedMotion", "HighContrast", "PieceButtons", "Knob"}, named)
        self.assertEqual(len(re.findall(r"new (?:CheckButton|HSlider|OptionButton|Button)\b|ChromeWidgets\.Tool\(", panel)), 11, "a control of the panel has no name")
        self.assertEqual([name for name, why in {**self.WINDOW_ROWS, **self.NO_ROW}.items() if len(why) < 30], [], "an exception without a reason")

    def test_a_program_is_refused_the_settings(self):
        # Neither row is for a program, a macro or a key set from a file: the host grants a program a preview only, and the window
        # asks who wants it before it changes anything (SettingRows.Refused; the lab's SettingsAreTheSolversHandOnly).
        host = text(ROOT / "renderer" / "bridge" / "host" / "src" / "programs.rs")
        self.assertIn("Request::Propose { target, .. } if *target != PREVIEW_ROW => Err(NOT_GRANTED),", host)
        for source in (text(ROOT / "rust" / "c600-run" / "src" / "meter.rs"), self.sources["OwnSettings.cs"].replace("NotGranted", "NOT_GRANTED")):
            self.assertRegex(source, r'NOT_GRANTED(?:: &str)? = "LG3:capability\.not_granted"')
        for row in ("sound.set", "reward.set"):
            self.assertEqual((self.table[row]["kind"], self.table[row]["lane"], self.table[row]["undo"]), ("workspace", "none", "layout"))


class K2Hooks(unittest.TestCase):
    """K2 hooks (row faces, scene value, unified motion): the six guards."""

    DESIGN = ROOT / "tools" / "looklab" / "data" / "design"
    MODEL = ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model"

    # Single-row controls that keep a reasoned exception instead of a static <=12-char face.
    SINGLE_ROW_EXCEPTIONS = {
        ("ChromeFrame.cs", "Session layout"): "14 chars exceeds 12-char short-name limit; kept unchanged today",
        ("LibraryPanel.cs", "fold.open"): "toggles fold.open/fold.closed with dynamic branch title and count",
        ("SetupSlotView.cs", "Wanted's place"): "14 chars exceeds 12-char short-name limit; kept unchanged today",
        ("SolveHistoryPanel.cs", "Mark this place"): "15 chars exceeds 12-char short-name limit; kept unchanged today",
        ("SolveHistoryPanel.cs", "fold.open"): "toggles fold.open/fold.closed by entry expanded state",
    }

    @classmethod
    def known_rows(cls) -> set[str]:
        rows = set()
        for path in (ROOT / "docs" / "progress" / "1.0" / "command-table.json",
                     cls.DESIGN / "command-rows-draft.json",
                     cls.DESIGN / "command-rows-d02.json",
                     cls.DESIGN / "command-rows-d03.json"):
            rows |= {r["id"] for r in json.loads(text(path))["commands"]}
        own = text(cls.MODEL / "OwnChanges.cs")
        rows |= set(re.findall(r'\b\w+Row = "([a-z]+(?:\.[a-z_]+)+)"', own))
        return rows

    def test_k2_hooks_1_visible_picture_and_times_unchanged(self):
        labels = json.loads(text(self.DESIGN / "command-labels.json"))
        self.assertEqual(labels["version"], 2)
        self.assertIn("faces", labels)
        faces = labels["faces"]
        # Shipped icons and words must match before; default FaceStep is Quiet.
        expected = {
            "command.find": {"icon": "search"},
            "help.open": {"icon": "help.keys"},
            "theme.select@preset.next": {"icon": "preset.next"},
            "workspace.reset": {"icon": "workspace.reset"},
            "work.layout.reset": {"icon": "workspace.reset"},
            "workspace.set@focus": {"icon": "pair.focus"},
            "operation.execute": {"short": "Commit"},
            "operation.preview": {"icon": "preview.moves"},
            "operation.preview@history": {"icon": "history.replay"},
            "operation.preview@draft": {"short": "Preview"},
            "operation.preview.cancel": {"short": "Discard"},
            "operation.preview.cancel@stop": {"short": "Stop"},
            "view.preview.open": {"icon": "preview.moves"},
            "view.preview.scrub@back": {"icon": "step.back"},
            "view.preview.scrub@forward": {"icon": "step.forward"},
            "macro.save": {"icon": "preview.promote"},
            "macro.add": {"icon": "step.forward"},
            "history.copy": {"icon": "history.copy"},
            "layout.undo": {"icon": "history.undo"},
            "layout.redo": {"icon": "history.redo"},
            "layout.roll": {"icon": "history.roll"},
            "session.undo": {"icon": "history.undo"},
            "session.redo": {"icon": "history.redo"},
            "session.undo.partial": {"icon": "history.partial"},
            "session.rollback": {"icon": "history.roll"},
            "session.rollback@continue": {"short": "Go on"},
            "target.current.set": {"icon": "ref.pick"},
            "card.track": {"icon": "follow.goto"},
            "card.pin": {"icon": "palette.pin"},
            "protection.position.protect": {"icon": "mark.protected"},
            "operation.cleanup.from_prepare": {"icon": "step.back"},
            "operation.phase.edit": {"icon": "preview.discard"},
            "operation.phase.edit@write": {"icon": "step.forward"},
            "palette.show_all": {"short": "Show all"},
            "setup.search": {"short": "Run"},
            "work.changes.keep": {"short": "Keep"},
            "work.changes.keep@all": {"short": "Keep all"},
            "work.changes.restore": {"short": "Put back"},
        }
        for key, want in expected.items():
            self.assertIn(key, faces, key)
            for field, value in want.items():
                self.assertEqual(faces[key].get(field), value, f"{key}.{field}")
        motions = {m["id"]: m for m in json.loads(text(self.DESIGN / "motion.json"))["motions"]}
        self.assertEqual(motions["panel.open"]["duration"], "instant")
        self.assertEqual(motions["panel.close"]["duration"], "instant")
        for mid, dur in (("dock.open", "fast"), ("strip.change", "flash"), ("jumble.sweep", "twist"), ("view.transition", "view")):
            self.assertEqual(motions[mid]["duration"], dur, mid)
        self.assertIn("public FaceStep FaceStep { get; set; } = FaceStep.Quiet;", text(self.MODEL / "Appearance.cs"))

    def test_k2_hooks_2_control_face_matches_carried_row(self):
        # Every FaceTool call passes the same command row to face lookup and to its action/gate.
        panels = text(FRAME / "SessionPanels.cs")
        self.assertIn("public static Button RowTool(", panels)
        checked = 0
        for path in (*sorted(FRAME.glob("*.cs")), PROJECT / "ShellChrome.cs"):
            src = text(path)
            for m in re.finditer(r"SessionWidgets\.FaceTool\(([^,]+),\s*[^,]+,\s*[^,]+,\s*\(\)\s*=>\s*(?:Send|Safe\.Raise\(Command,)\s*\(?([^,)]+)", src):
                checked += 1
                self.assertEqual(m.group(1).strip(), m.group(2).strip(), f"{path.name}: face row != action row")
            for m in re.finditer(r"SessionWidgets\.RowTool\(([^,]+),", src):
                checked += 1
        self.assertGreaterEqual(checked, 20)

    def test_k2_hooks_3_faces_table_validates_icons_short_and_rows(self):
        labels = json.loads(text(self.DESIGN / "command-labels.json"))
        self.assertIn("faces", labels)
        icons = set(json.loads(text(self.DESIGN / "icons.json"))["icons"])
        rows = self.known_rows()
        for key, entry in labels["faces"].items():
            self.assertIsInstance(entry, dict, key)
            self.assertLessEqual(set(entry), {"icon", "short"}, key)
            row, _, place = key.partition("@")
            if "@" in key:
                self.assertTrue(place and "@" not in place, key)
            self.assertIn(row, rows, f"faces key {key} names unknown row {row}")
            if "icon" in entry:
                self.assertIn(entry["icon"], icons, f"faces key {key} names unknown icon {entry['icon']}")
            if "short" in entry:
                self.assertTrue(0 < len(entry["short"]) <= 12, f"faces key {key} short over 12 chars: {entry['short']!r}")
        row_faces = text(self.MODEL / "RowFaces.cs")
        self.assertIn("public const int MaxShort = 12;", row_faces)
        self.assertIn("unknown icon", row_faces)

    def test_k2_hooks_4_no_literal_icon_or_label_on_single_row_control(self):
        # Source guard: no single-row control in Chrome/Ui or ShellChrome names a literal icon or static label directly.
        bad = []
        row_action = re.compile(r"\b(?:Send|Execute|RowCommand|Press)\(|Safe\.Raise\(Command\b|Safe\.Raise\(Asked\b|palette\.Open|NextPreset|(?<!\.)\bAsk\(")
        lit_tool = re.compile(r'SessionWidgets\.Tool\(\s*"([^"]+)"|ChromeIcons\.Apply\([^,]+,\s*"([^"]+)"\s*,(?!\s*(?:t|tokens|Tokens|frame\.Tokens)\b)')
        lit_btn = re.compile(r'ChromeWidgets\.Tool\(\s*"([^"]+)"')
        lit_fold = re.compile(r'SessionWidgets\.Tool\([^,]*\?\s*"(fold\.open)"')
        lit_text = re.compile(r'\b(?:Press|FaceTool|RowTool)\([^;\n]*text:\s*"([^"]+)"')
        seen_exceptions = set()
        for path in (*sorted(FRAME.glob("*.cs")), PROJECT / "ShellChrome.cs"):
            lines = text(path).splitlines()
            for i, line in enumerate(lines):
                stripped = line.strip()
                if stripped.startswith("//"):
                    continue
                window = "\n".join(lines[i:min(len(lines), i + 6)])
                if not row_action.search(window):
                    continue
                for pat in (lit_tool, lit_btn, lit_fold, lit_text):
                    for m in pat.finditer(line):
                        lit = next(g for g in m.groups() if g is not None)
                        key = (path.name, lit)
                        if key in self.SINGLE_ROW_EXCEPTIONS:
                            seen_exceptions.add(key)
                        else:
                            bad.append(f"{path.name}:{i + 1}: literal {lit!r} on single-row control")
        self.assertEqual(bad, [], "\n".join(bad))
        self.assertEqual(seen_exceptions, set(self.SINGLE_ROW_EXCEPTIONS), "stale exception in SINGLE_ROW_EXCEPTIONS")

    def test_k2_hooks_5_scene_leaves_looking_on_all_four_ends(self):
        scene_model = text(self.MODEL / "Scene.cs")
        self.assertIn("public enum SceneKind { Solving, Looking, Display }", scene_model)
        self.assertIn("public sealed class SceneState", scene_model)
        # Only ShellScene.cs sets the scene value, and Apply hands it over in one place.
        setters = [p.name for p in sorted(PROJECT.rglob("*.cs"))
                   if not {"obj", "bin", ".godot"} & set(p.parts) and re.search(r"\b(?:SceneState|SceneKind|ShellScene\.State)\b", text(p))]
        self.assertEqual(setters, ["ShellScene.cs"])
        shell_scene = text(PROJECT / "D02" / "ShellScene.cs")
        self.assertIn("public static SceneState State { get; } = new();", shell_scene)
        self.assertIn("ShellExplore.Changed += FollowExplore;", shell_scene)
        self.assertIn("HandOverScene(State.Current);", shell_scene[shell_scene.index("public static void Apply("):])
        # Existing ways explore ends clear ShellExplore.State; Esc and focus loss must not silently re-enable commits.
        self.assertIn("State.SetArgument(argument)", text(PROJECT / "D02" / "ShellExplore.cs"))
        chrome = text(PROJECT / "ShellChrome.cs")
        esc = chrome.split('case "transient.close":')[1].split("break;")[0]
        self.assertNotIn("ShellExplore.State.Set(false)", esc)
        let_go = chrome[chrome.index("internal void LetGo()"):chrome.index("private bool Stray(")]
        self.assertNotIn("ShellExplore.State.Set(false)", let_go)
        self.assertIn("D02.ShellExplore.State.Set(false);", text(PROJECT / "ShellAdapters.Lifecycle.cs"))

    def test_k2_hooks_6_keyboard_motion_never_waits(self):
        gallery = text(self.MODEL / "Gallery.cs")
        self.assertIn("public (double Seconds, double[] Curve) Resolve(string id, DesignSystem system, bool reduced, bool byKeyboard = false)", gallery)
        self.assertIn("byKeyboard && IsInstantByKeyboard(id)", gallery)
        palette = text(FRAME / "CommandPalette.cs")
        # S7.9: what opens over the window and the panels ask the one player, which has them stand at once by keyboard.
        self.assertIn("Clock?.Invoke().Glide(\"over.\" + Name, MotionUses.DockOpen, true,", palette)
        strip = text(FRAME / "SolvingSurface.cs")
        self.assertIn("table.Resolve(MotionUses.StripChange, t.System, t.ReducedMotion)", strip)
        moves = text(FRAME / "FrameMoves.cs")
        self.assertIn("=> Moves(name, move, opens, edge, places, cell, lastKey);", moves)
        self.assertIn("WindowMoves.PanelOpen", moves)
        self.assertIn("WindowMoves.PanelClose", moves)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertIn("motions.Resolve(id, design, look.ReducedMotion)", chrome)

    def _row_labels(self) -> dict[str, str]:
        labels = {}
        for path in (ROOT / "docs" / "progress" / "1.0" / "command-table.json",
                     self.DESIGN / "command-rows-draft.json",
                     self.DESIGN / "command-rows-d02.json",
                     self.DESIGN / "command-rows-d03.json"):
            for r in json.loads(text(path))["commands"]:
                labels[r["id"]] = r["label"]
        for m in re.finditer(r'new\("([a-z.]+)",\s*"([^"]+)"', text(self.MODEL / "OwnChanges.cs")):
            labels[m.group(1)] = m.group(2)
        labels.update(json.loads(text(self.DESIGN / "command-labels.json")).get("labels", {}))
        return labels

    def _quiet_face(self, row: str, place: str | None, faces: dict, labels: dict) -> tuple[str | None, str | None]:
        entry = (faces.get(f"{row}@{place}") if place else None) or faces.get(row)
        if entry:
            if entry.get("icon"):
                return (entry["icon"], None)
            if entry.get("short"):
                return (None, entry["short"])
        return (None, labels.get(row, row))

    def test_k2_repair_1_macro_copy_words_match_row(self):
        faces = json.loads(text(self.DESIGN / "command-labels.json")).get("faces", {})
        labels = self._row_labels()
        self.assertEqual(self._quiet_face("macro.replace", None, faces, labels), (None, "Edit a copy"))
        self.assertEqual(self._quiet_face("macro.replace", "open", faces, labels), (None, "Open a copy"))

    def test_k2_repair_2_open_copy_has_no_gate(self):
        # The question of a copy that is put into the steps can always be answered: neither answer is off for a reason.
        shelf = text(FRAME / "ShelfView.cs")
        line = next(l for l in shelf.splitlines() if 'new PagePress("CopyYes"' in l)
        self.assertNotIn("Off:", line)
        self.assertNotIn("window.Why(", line)
        self.assertIn("by => window.Run(MacroBlocks.CopyRow, copy.Argument, by)", line)

    def test_k2_repair_3_word_only_tools_keep_icon_small_size(self):
        icons = text(FRAME / "ChromeIcons.cs")
        self.assertIn("bool textSize = false", icons)
        self.assertIn('if (textSize) button.AddThemeFontSizeOverride("font_size", size);', icons)
        for rel, needle in (
            ("SessionPanels.cs", 'private Button StopWork(TokenSet t)'),
            ("SessionPanels.cs", '"Discard the preview (Esc)"'),
            ("SessionPanels.cs", 'Commit = SessionWidgets.FaceTool("operation.execute"'),
            ("OwnChangesSheet.cs", 'all.Name = KeepAllName'),
            ("OwnChangesSheet.cs", 'keep.Name = KeepName'),
            ("OwnChangesSheet.cs", 'back.Name = BackName'),
            ("SolveHistoryPanel.cs", 'SolveHistory.RollRow, "", t, Send, SolveHistory.Of(target), "continue"'),
            ("SolveHistoryPanel.cs", 'Press(t, SolveHistory.ReturnRow,'),
        ):
            lines = text(FRAME / rel).splitlines()
            idx = next(i for i, l in enumerate(lines) if needle in l)
            stmt = "\n".join(lines[idx:min(len(lines), idx + 2)])
            self.assertIn("textSize: true", stmt, f"{rel}:{idx + 1} lost icon.small size")

    def test_k2_repair_4_explore_not_ended_by_esc_or_focus_loss(self):
        chrome = text(PROJECT / "ShellChrome.cs")
        esc = chrome.split('case "transient.close":')[1].split("break;")[0]
        self.assertNotIn("ShellExplore.State.Set(false)", esc)
        let_go = chrome[chrome.index("internal void LetGo()"):chrome.index("private bool Stray(")]
        self.assertNotIn("ShellExplore.State.Set(false)", let_go)

    def test_k2_repair_5_strip_change_always_keeps_time(self):
        strip = text(FRAME / "SolvingSurface.cs")
        self.assertNotIn("bool byKeyboard = Demo.By != null;", strip)
        self.assertIn("table.Resolve(MotionUses.StripChange, t.System, t.ReducedMotion)", strip)
        gallery = text(self.MODEL / "Gallery.cs")
        self.assertNotIn("byKeyboard && !IsTurn(id)", gallery)

    def test_k2_repair_6_overlay_cause_passed_at_open_not_flag(self):
        palette = text(FRAME / "CommandPalette.cs")
        self.assertNotIn("ByKeyboard", palette)
        self.assertIn("public virtual void Open(bool byKeyboard)", palette)
        chrome = text(PROJECT / "ShellChrome.cs")
        self.assertNotIn("ByKeyboard", chrome)
        self.assertIn('case "command.find": palette.Open(asked?.Kind == "key"); break;', chrome)
        self.assertIn('case "command.find" when argument != null && sample != null && asked?.Kind == "key": palette.OpenOver(sample.Solve.SelectionOf(argument), true); break;', chrome)

    def test_k2_repair_7_relabel_without_faces_keeps_existing(self):
        commands = text(self.MODEL / "Commands.cs")
        self.assertIn('if (d.RootElement.TryGetProperty("faces", out _)) Faces = RowFaces.Parse(text, this);', commands)


class K2UnitSignals(unittest.TestCase):
    """K2 unit signals: --unit in launch.py, .NET 10 runtime check, and shell wiring."""

    def setUp(self):
        self.build_product = shell_module("build_product")
        self.launch = shell_module("launch")
        self.temp = fixture_folder(self, "k2-unit-")
        self.build = self.temp / "20261226T000000Z"
        files = {"native/sa2_interop.dll": b"core", "native/draw_vs.dxil": b"vs",
                 "host/c600_shell_host.dll": b"host", "lx4/c600_shell_lx4.dll": b"lx4",
                 "editor/c600_shell_editor.dll": b"editor",
                 f"shell/project/{self.build_product.build_shell.ASSEMBLY}": b"asm",
                 "shell/project/Main.tscn": b"scene", "assets/manifest.json": b"{}",
                 "menu/wj-I_a.json": b"{}", "runtime/c600-runtime.exe": b"runtime",
                 "session-fixture/fixture.json": b"{}", "session-fixture/session/lock": b"",
                 "session-fixture/session/journal": b"journal",
                 "session-fixture-jumble-on/fixture.json": b"{}", "session-fixture-jumble-on/session/lock": b"",
                 "session-fixture-jumble-on/session/journal": b"jumbled journal"}
        for name, data in files.items():
            (self.build / name).parent.mkdir(parents=True, exist_ok=True)
            (self.build / name).write_bytes(data)
        self.godot = self.temp / "godot" / self.build_product.prepare_host.GODOT_EXE
        self.godot.parent.mkdir()
        self.godot.write_bytes(b"godot")
        (self.build / self.build_product.KERNEL_LIST).write_text(
            json.dumps(self.build_product.kernel_list(self.build)), encoding="utf-8")
        record = self.build_product.record(self.build, self.godot, "0" * 40, False)
        (self.build / "product.json").write_text(json.dumps(record), encoding="utf-8")
        self.solve = self.temp / "world" / "session"
        self.solve.mkdir(parents=True)
        (self.solve / "journal").write_bytes(b"solve")

    def test_unit_flag_sets_env_resolution_and_rejects_bad_combinations(self):
        def refuse(*args, **kwargs):
            raise AssertionError("a refused launch started a process")
        lines = []
        out = self.temp / "unit-dry"
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--session", str(self.solve),
                                 "--unit", "--dry-run"], popen=refuse, out_stream=lines.append)
        self.assertEqual(code, 0, lines)
        self.assertIn("env: M600_UNIT=1", lines)
        self.assertIn("env: M600_CHROME=1", lines)
        self.assertIn(f"env: M600_EVENTS_DIR={out.resolve()}", lines)
        self.assertIn("--resolution 1280x720", next(line for line in lines if line.startswith("command: ")))
        self.assertIn("M600_UNIT", self.launch.SHELL_VARIABLES)
        for bad, says in ((["--unit"], "--unit needs --session DIR"),
                          (["--session", str(self.solve), "--unit", "--d02"], "--d02"),
                          (["--session", str(self.solve), "--unit", "--resolution", "800x600"], "1280x720")):
            err = []
            self.assertEqual(self.launch.main(["--out", str(self.temp / "bad"), "--build", str(self.build), *bad],
                                              popen=refuse, out_stream=err.append), 2)
            self.assertIn(says, err[-1])

    def test_missing_dotnet10_runtime_reports_one_line_before_start(self):
        empty = self.temp / "no-dotnet"
        empty.mkdir()
        self.assertFalse(self.launch.has_dotnet10_runtime({"DOTNET_ROOT": str(empty), "PATH": ""}))
        net8 = self.temp / "dotnet8"
        (net8 / "shared" / "Microsoft.NETCore.App" / "8.0.10").mkdir(parents=True)
        self.assertFalse(self.launch.has_dotnet10_runtime({"DOTNET_ROOT": str(net8), "PATH": ""}))
        net10 = self.temp / "dotnet10"
        (net10 / "shared" / "Microsoft.NETCore.App" / "10.0.0").mkdir(parents=True)
        self.assertTrue(self.launch.has_dotnet10_runtime({"DOTNET_ROOT": str(net10), "PATH": ""}))

        class NoDotnet10(FakeMachine):
            def has_dotnet10(self, env):
                return False

        started = []

        class FakeProcess:
            def __init__(self, command, **kwargs):
                started.append((command, kwargs.get("env")))
            def wait(self):
                return 0

        lines = []
        out = self.temp / "run-no-net10"
        code = self.launch.main(["--out", str(out), "--build", str(self.build), "--session", str(self.solve), "--unit"],
                                popen=FakeProcess, out_stream=lines.append, machine=NoDotnet10(),
                                state=self.temp / "last-exit.json")
        self.assertEqual(code, 0)
        self.assertEqual(len(started), 1)
        self.assertTrue(any(".NET 10" in line for line in lines), lines)

    def test_shell_unit_wiring_and_chrome_env_line_preserved(self):
        shell = text(PROJECT / "Shell.cs")
        unit = text(PROJECT / "Shell.Unit.cs")
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "UnitSignals.cs")
        self.assertIn('System.Environment.GetEnvironmentVariable("M600_CHROME") == "1" ? ShellChrome.DesignFolder() : null;', shell)
        self.assertLess(shell.index("NoteUnitFrame(frame);"), shell.index("ReadPresented(_host"))
        self.assertIn("NoteUnitReady(library);", shell)
        self.assertIn("AdjustWindowRectExForDpi", unit)
        self.assertIn("Flush(false)", model)
        self.assertNotIn("Flush(true)", model)
        self.assertNotIn("WriteThrough", model)

    def test_m4_recorder_controls_and_jumble_stop_are_wired(self):
        panel = text(FRAME / "ShelfPages.cs")
        adapter = text(PROJECT / "ShellAdapters.Macros.cs")
        model = text(ROOT / "tools" / "looklab" / "app" / "Chrome" / "Model" / "SolveRecordings.cs")
        for control in ('Row("RecorderToggle"', 'Name = "RecordingName"', 'Row("RecordingConvert"',
                        'Row("RecordingPreview"', 'Row("RecordingSave"', 'new("RecordingDiscard"'):
            self.assertIn(control, panel)
        self.assertIn("SolveCrossing.OnRow", adapter)
        self.assertIn("RecordingCall.Stop", adapter)
        self.assertIn("draft/recording/", text(ROOT / "renderer" / "bridge" / "host" / "src" / "readings.rs").replace("DRAFT_PREFIX", "draft/recording/"))
        self.assertIn("Use as a macro", model)


class PracticeCopyComesAlong(unittest.TestCase):
    """W4: the sheet before a practice copy and the list after it are made by the running window, and only a press runs them."""

    def test_the_adapter_makes_the_sheets_and_the_lines(self):
        source = text(PROJECT / "ShellAdapters.Practice.cs")
        for made in ("new TakeAlongSheet(", "new CameAlongSheet(", "Overlays.AddChild(_choice)", "Overlays.AddChild(_list)",
                     "_choice.Asked += Makes"):
            self.assertEqual(source.count(made), 1, made)
        for line in ("ButtonName", "ChooseName", "LineName", "ListName", "AgainName"):
            self.assertEqual(source.count(f"Way(seat.Frame.Local.Readouts, CopyLines.{line}, "), 1, line)
        self.assertTrue("IPracticeAdapter Practice { get; } = new PracticeAdapter();" in source)

    def test_the_sheet_closes_only_over_a_copy_that_is_being_made(self):
        source = text(PROJECT / "ShellAdapters.Practice.cs")
        makes = source[source.index("private void Makes("):source.index("private void Lists()")]
        self.assertIn("if (_window.Stands) { sheet.Close(); return; }", makes)
        self.assertEqual(makes.count("Close()"), 1)
        self.assertIn("sheet.Tell(", makes)

    def test_the_switches_are_all_on_at_each_opening(self):
        source = text(FRAME / "AlongSheets.cs")
        opens = source[source.index("public override void Open()"):]
        self.assertIn("one.SetPressedNoSignal(true)", opens[:opens.index("base.Open()")])


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    unittest.main()
