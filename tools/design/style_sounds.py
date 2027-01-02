#!/usr/bin/env python3
"""Import and verify the six styles' Ogg Vorbis sound sets (SOUND.1, SOUND.2).

Usage:
  style_sounds.py <sets_dir> <styles_dir> [--checksums <file>] [--no-decoder]
  style_sounds.py --check <styles_dir> [--no-decoder]
  style_sounds.py --check <sets_dir> <styles_dir> [--checksums <file>] [--no-decoder]
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import zlib
from typing import Any

FORMAT_ID = "magic600-style-sounds"
FORMAT_VERSION = 1

BASE_VARIANTS: dict[str, int] = {
    "check-ok": 1,
    "commit": 2,
    "done": 1,
    "drop": 2,
    "fault": 1,
    "filter": 2,
    "find": 2,
    "lock": 1,
    "preview": 2,
    "redo": 2,
    "refuse": 2,
    "reward": 1,
    "room": 2,
    "run": 1,
    "settle": 3,
    "small-reward": 1,
    "stop": 3,
    "turn": 9,
    "undo": 2,
    "unlock": 1,
}

STYLE_VARIANTS: dict[str, dict[str, int]] = {
    "graphite": {**BASE_VARIANTS, "grow": 6, "take": 4},
    "graphite-bold": {**BASE_VARIANTS, "grow": 6, "take": 4},
    "graphite-expanded": {**BASE_VARIANTS, "grow": 6, "take": 4},
    "paper": {**BASE_VARIANTS, "grow": 5, "take": 5},
    "paper-bold": {**BASE_VARIANTS, "grow": 5, "take": 6},
    "paper-expanded": {**BASE_VARIANTS, "grow": 5, "take": 6},
}

KNOWN_STYLES: tuple[str, ...] = tuple(sorted(STYLE_VARIANTS))
KNOWN_NAMES: frozenset[str] = frozenset(STYLE_VARIANTS["graphite"])
OGG_NAME_RE = re.compile(r"^([a-z]+(?:-[a-z]+)*)-([0-9]+)\.ogg$")
FORBIDDEN_AUDIO_EXTS = frozenset({".wav", ".mp3"})


class SoundDataError(ValueError):
    """Raised when a sound set or generated style directory fails validation."""


_MIRROR = bytes(int(f"{i:08b}"[::-1], 2) for i in range(256))


def ogg_crc32(page: bytes) -> int:
    """Ogg's check sum is zlib's with the bits of each byte and of the sum mirrored, begun at 0 and not turned round."""
    crc = zlib.crc32(page.translate(_MIRROR), 0xFFFFFFFF) ^ 0xFFFFFFFF
    return int(f"{crc:032b}"[::-1], 2)


def read_ogg_vorbis_ms(path: Path) -> int:
    """Return length in milliseconds from the Ogg Vorbis identification header and last granule."""
    data = path.read_bytes()
    if len(data) < 27:
        raise SoundDataError(f"{path}: truncated ogg file")

    pos = 0
    sample_rate: int | None = None
    last_granule = -1
    page_index = 0

    while pos < len(data):
        if pos + 27 > len(data) or data[pos : pos + 4] != b"OggS":
            raise SoundDataError(f"{path}: invalid OggS page header at byte {pos}")
        if data[pos + 4] != 0:
            raise SoundDataError(f"{path}: unsupported Ogg version {data[pos + 4]}")
        granule = struct.unpack_from("<q", data, pos + 6)[0]
        stored_crc = struct.unpack_from("<I", data, pos + 22)[0]
        nseg = data[pos + 26]
        header_end = pos + 27 + nseg
        if header_end > len(data):
            raise SoundDataError(f"{path}: truncated Ogg segment table at byte {pos}")
        body_len = sum(data[pos + 27 : header_end])
        page_end = header_end + body_len
        if page_end > len(data):
            raise SoundDataError(f"{path}: truncated Ogg page body at byte {pos}")

        # Verify Ogg page CRC with bytes 22..26 zeroed.
        zeroed = data[pos : pos + 22] + b"\x00\x00\x00\x00" + data[pos + 26 : page_end]
        if ogg_crc32(zeroed) != stored_crc:
            raise SoundDataError(f"{path}: Ogg CRC mismatch on page {page_index}")

        if page_index == 0:
            body = data[header_end:page_end]
            if len(body) < 16 or not body.startswith(b"\x01vorbis"):
                raise SoundDataError(f"{path}: first Ogg packet is not a Vorbis identification header")
            sample_rate = struct.unpack_from("<I", body, 12)[0]
            if sample_rate == 0:
                raise SoundDataError(f"{path}: Vorbis sample rate is 0")

        if granule >= 0:
            last_granule = granule
        page_index += 1
        pos = page_end

    if sample_rate is None or last_granule <= 0:
        raise SoundDataError(f"{path}: missing valid Vorbis granule position")
    return round(last_granule * 1000 / sample_rate)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def find_decoder(allow_decoder: bool) -> str | None:
    if not allow_decoder or os.environ.get("STYLE_SOUNDS_NO_DECODER") == "1":
        return None
    return shutil.which("ffmpeg")


def decode_peak_ffmpeg(ffmpeg: str, path: Path) -> float:
    proc = subprocess.run(
        [ffmpeg, "-v", "error", "-i", str(path), "-f", "f32le", "-"],
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        msg = proc.stderr.decode("utf-8", errors="replace").strip()
        raise SoundDataError(f"{path}: ffmpeg decode failed: {msg}")
    raw = proc.stdout
    count = len(raw) // 4
    if count == 0:
        raise SoundDataError(f"{path}: decoded audio is empty")
    samples = struct.unpack(f"<{count}f", raw[: count * 4])
    peak = max(abs(s) for s in samples)
    return round(float(peak), 6)


def load_checksum_list(path: Path) -> dict[str, str]:
    """Load an accepted sha256 list from JSON ({'style/file.ogg': sha}) or sha256sum text."""
    text = path.read_text(encoding="utf-8").strip()
    if not text:
        raise SoundDataError(f"{path}: checksum list is empty")
    if text.startswith("{"):
        data = json.loads(text)
        if not isinstance(data, dict) or not all(
            isinstance(k, str) and isinstance(v, str) for k, v in data.items()
        ):
            raise SoundDataError(f"{path}: checksum JSON must map path strings to sha256 strings")
        return {k.replace("\\", "/"): v.lower() for k, v in data.items()}
    result: dict[str, str] = {}
    for lineno, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        parts = stripped.split(None, 1)
        if len(parts) != 2 or not re.fullmatch(r"[0-9a-fA-F]{64}", parts[0]):
            raise SoundDataError(f"{path}:{lineno}: invalid sha256 line")
        rel = parts[1].lstrip("*").replace("\\", "/")
        if rel in result:
            raise SoundDataError(f"{path}:{lineno}: duplicate entry {rel}")
        result[rel] = parts[0].lower()
    return result


def validate_ogg_directory(
    style: str,
    folder: Path,
    *,
    allow_line_json: bool,
) -> dict[str, dict[int, Path]]:
    """Validate filenames, sound names, contiguous variants, and expected counts."""
    expected = STYLE_VARIANTS[style]
    if not folder.is_dir():
        raise SoundDataError(f"{style}: missing directory {folder}")

    by_name: dict[str, dict[int, Path]] = {}
    for entry in sorted(folder.iterdir(), key=lambda p: p.name):
        name = entry.name
        if entry.is_dir():
            raise SoundDataError(f"{style}: unexpected subdirectory {name}")
        ext = entry.suffix.lower()
        if ext in FORBIDDEN_AUDIO_EXTS:
            raise SoundDataError(f"{style}: forbidden {ext} file {name} (only .ogg is allowed)")
        if allow_line_json and name == "line.json":
            continue
        if ext != ".ogg":
            raise SoundDataError(f"{style}: extra file {name}")
        m = OGG_NAME_RE.match(name)
        if not m:
            raise SoundDataError(f"{style}: invalid sound filename {name}")
        sound_name, raw_variant = m.group(1), m.group(2)
        if sound_name not in KNOWN_NAMES:
            raise SoundDataError(f"{style}: unknown sound name '{sound_name}' in {name}")
        variant = int(raw_variant)
        if str(variant) != raw_variant:
            raise SoundDataError(f"{style}: non-canonical variant number in {name}")
        by_name.setdefault(sound_name, {})[variant] = entry

    # Check gaps before missing/extra counts so a gap is always reported clearly.
    for sound_name in sorted(by_name):
        variants = sorted(by_name[sound_name])
        want_contig = list(range(variants[-1] + 1))
        if variants != want_contig:
            missing_indices = [v for v in want_contig if v not in variants]
            raise SoundDataError(
                f"{style}: gap in variants for '{sound_name}' (missing {missing_indices})"
            )

    missing_names = sorted(name for name in expected if name not in by_name)
    if missing_names:
        raise SoundDataError(f"{style}: missing sound name(s): {', '.join(missing_names)}")

    for sound_name in sorted(expected):
        got = len(by_name[sound_name])
        want = expected[sound_name]
        if got < want:
            raise SoundDataError(
                f"{style}: missing file(s) for '{sound_name}': got {got} variants, expected {want}"
            )
        if got > want:
            raise SoundDataError(
                f"{style}: extra file(s) for '{sound_name}': got {got} variants, expected {want}"
            )

    return by_name


def validate_lines(style: str, lines: Any, expected: dict[str, int]) -> dict[str, list[int]]:
    if not isinstance(lines, dict):
        raise SoundDataError(f"{style}: lines must be a JSON object")
    clean: dict[str, list[int]] = {}
    for sound_name in sorted(lines):
        if sound_name not in KNOWN_NAMES:
            raise SoundDataError(f"{style}: line names unknown sound '{sound_name}'")
        seq = lines[sound_name]
        if not isinstance(seq, list) or not seq:
            raise SoundDataError(f"{style}: line for '{sound_name}' must be a non-empty list")
        limit = expected[sound_name]
        out_seq: list[int] = []
        for idx, item in enumerate(seq):
            if isinstance(item, bool) or not isinstance(item, int):
                raise SoundDataError(f"{style}: line '{sound_name}'[{idx}] is not an integer")
            if item < 0 or item >= limit:
                raise SoundDataError(
                    f"{style}: line '{sound_name}'[{idx}] names variant {item}, outside 0..{limit - 1}"
                )
            out_seq.append(item)
        clean[sound_name] = out_seq
    return clean


def inspect_clip(path: Path, ffmpeg: str | None) -> tuple[str, int, float | None]:
    digest = sha256_file(path)
    ms = read_ogg_vorbis_ms(path)
    peak = decode_peak_ffmpeg(ffmpeg, path) if ffmpeg else None
    return digest, ms, peak


def build_style_manifest(
    style: str,
    by_name: dict[str, dict[int, Path]],
    lines: dict[str, list[int]],
    ffmpeg: str | None,
    checksums: dict[str, str] | None,
) -> dict[str, Any]:
    clip_tasks: list[tuple[str, int, Path]] = []
    for sound_name in sorted(by_name):
        for variant in sorted(by_name[sound_name]):
            clip_tasks.append((sound_name, variant, by_name[sound_name][variant]))

    if ffmpeg:
        with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 4)) as pool:
            results = list(pool.map(lambda t: inspect_clip(t[2], ffmpeg), clip_tasks))
    else:
        results = [inspect_clip(t[2], None) for t in clip_tasks]

    sounds_obj: dict[str, Any] = {}
    for (sound_name, variant, path), (digest, ms, peak) in zip(clip_tasks, results):
        key = f"{style}/{path.name}"
        if checksums is not None:
            if key not in checksums:
                raise SoundDataError(f"{style}: {path.name} is missing from checksum list")
            if checksums[key] != digest:
                raise SoundDataError(
                    f"{style}: sha256 mismatch for {path.name} (got {digest}, expected {checksums[key]})"
                )
        entry = sounds_obj.setdefault(sound_name, {"variants": len(by_name[sound_name]), "files": []})
        clip_record: dict[str, Any] = {
            "file": f"sounds/{path.name}",
            "sha256": digest,
            "ms": ms,
        }
        if peak is not None:
            clip_record["peak"] = peak
        entry["files"].append(clip_record)

    return {
        "format": FORMAT_ID,
        "version": FORMAT_VERSION,
        "style": style,
        "sounds": sounds_obj,
        "lines": lines,
    }


def serialize_manifest(manifest: dict[str, Any]) -> str:
    return json.dumps(manifest, indent=2, ensure_ascii=False) + "\n"


def validate_sets_dir(
    sets_dir: Path,
    ffmpeg: str | None,
    checksums: dict[str, str] | None,
) -> tuple[dict[str, dict[str, dict[int, Path]]], dict[str, dict[str, Any]]]:
    if not sets_dir.is_dir():
        raise SoundDataError(f"sets folder does not exist: {sets_dir}")

    found_styles = []
    for entry in sorted(sets_dir.iterdir(), key=lambda p: p.name):
        if entry.is_dir():
            if entry.name not in STYLE_VARIANTS:
                raise SoundDataError(f"unknown style folder in sets: {entry.name}")
            found_styles.append(entry.name)
        else:
            ext = entry.suffix.lower()
            if ext in FORBIDDEN_AUDIO_EXTS:
                raise SoundDataError(f"forbidden {ext} file in sets: {entry.name}")
            raise SoundDataError(f"extra file in sets folder: {entry.name}")

    missing_styles = [s for s in KNOWN_STYLES if s not in found_styles]
    if missing_styles:
        raise SoundDataError(f"missing style folder(s) in sets: {', '.join(missing_styles)}")

    if checksums is not None:
        expected_keys: set[str] = set()
        for style in KNOWN_STYLES:
            for name, count in STYLE_VARIANTS[style].items():
                for v in range(count):
                    expected_keys.add(f"{style}/{name}-{v}.ogg")
        extra_keys = sorted(set(checksums) - expected_keys)
        if extra_keys:
            raise SoundDataError(f"extra entry in checksum list: {extra_keys[0]}")

    all_files: dict[str, dict[str, dict[int, Path]]] = {}
    manifests: dict[str, dict[str, Any]] = {}
    for style in KNOWN_STYLES:
        style_dir = sets_dir / style
        by_name = validate_ogg_directory(style, style_dir, allow_line_json=True)
        line_path = style_dir / "line.json"
        if not line_path.is_file():
            raise SoundDataError(f"{style}: missing line.json")
        try:
            raw_lines = json.loads(line_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise SoundDataError(f"{style}: invalid line.json: {exc}") from exc
        lines = validate_lines(style, raw_lines, STYLE_VARIANTS[style])
        manifests[style] = build_style_manifest(style, by_name, lines, ffmpeg, checksums)
        all_files[style] = by_name

    return all_files, manifests


def import_sets(
    sets_dir: Path,
    styles_dir: Path,
    *,
    checksums_path: Path | None = None,
    allow_decoder: bool = True,
) -> dict[str, dict[str, Any]]:
    checksums = load_checksum_list(checksums_path) if checksums_path else None
    ffmpeg = find_decoder(allow_decoder)
    if ffmpeg is None:
        print("note: no Ogg Vorbis decoder found; leaving 'peak' out of sounds.json", file=sys.stderr)

    all_files, manifests = validate_sets_dir(sets_dir, ffmpeg, checksums)

    styles_dir.mkdir(parents=True, exist_ok=True)
    for style in KNOWN_STYLES:
        out_style = styles_dir / style
        out_sounds = out_style / "sounds"
        out_sounds.mkdir(parents=True, exist_ok=True)

        wanted_names: set[str] = set()
        for sound_name in sorted(all_files[style]):
            for variant, src in sorted(all_files[style][sound_name].items()):
                dst = out_sounds / src.name
                wanted_names.add(src.name)
                if not dst.is_file() or sha256_file(dst) != sha256_file(src):
                    shutil.copyfile(src, dst)

        for existing in list(out_sounds.iterdir()):
            if existing.name not in wanted_names:
                if existing.is_dir():
                    shutil.rmtree(existing)
                else:
                    existing.unlink()

        manifest_text = serialize_manifest(manifests[style])
        with (out_style / "sounds.json").open("w", encoding="utf-8", newline="\n") as f:
            f.write(manifest_text)

    return manifests


def check_styles(
    styles_dir: Path,
    *,
    sets_dir: Path | None = None,
    checksums_path: Path | None = None,
    allow_decoder: bool = True,
) -> None:
    if not styles_dir.is_dir():
        raise SoundDataError(f"styles folder does not exist: {styles_dir}")

    ffmpeg = find_decoder(allow_decoder)
    checksums = load_checksum_list(checksums_path) if checksums_path else None

    src_manifests: dict[str, dict[str, Any]] | None = None
    if sets_dir is not None:
        _, src_manifests = validate_sets_dir(sets_dir, ffmpeg, checksums)

    for style in KNOWN_STYLES:
        style_dir = styles_dir / style
        sounds_dir = style_dir / "sounds"
        manifest_path = style_dir / "sounds.json"
        if not manifest_path.is_file():
            raise SoundDataError(f"{style}: missing {manifest_path}")
        try:
            raw_text = manifest_path.read_text(encoding="utf-8")
            manifest = json.loads(raw_text)
        except json.JSONDecodeError as exc:
            raise SoundDataError(f"{style}: invalid sounds.json: {exc}") from exc

        if not isinstance(manifest, dict):
            raise SoundDataError(f"{style}: sounds.json root must be an object")
        if manifest.get("format") != FORMAT_ID:
            raise SoundDataError(f"{style}: format is {manifest.get('format')!r}, expected {FORMAT_ID!r}")
        if manifest.get("version") != FORMAT_VERSION:
            raise SoundDataError(f"{style}: version is {manifest.get('version')!r}, expected {FORMAT_VERSION}")
        if manifest.get("style") != style:
            raise SoundDataError(f"{style}: style field is {manifest.get('style')!r}, expected {style!r}")
        if set(manifest.keys()) != {"format", "version", "style", "sounds", "lines"}:
            raise SoundDataError(f"{style}: unexpected keys in sounds.json: {sorted(manifest.keys())}")

        by_name = validate_ogg_directory(style, sounds_dir, allow_line_json=False)
        lines = validate_lines(style, manifest["lines"], STYLE_VARIANTS[style])

        sounds_obj = manifest["sounds"]
        if not isinstance(sounds_obj, dict):
            raise SoundDataError(f"{style}: sounds must be a JSON object")
        expected = STYLE_VARIANTS[style]
        if set(sounds_obj.keys()) != set(expected.keys()):
            missing = sorted(set(expected) - set(sounds_obj))
            extra = sorted(set(sounds_obj) - set(expected))
            raise SoundDataError(f"{style}: sounds.json names mismatch (missing={missing}, extra={extra})")

        # Build verification list and inspect clips.
        tasks: list[tuple[str, int, Path, dict[str, Any]]] = []
        any_peak_present = False
        for sound_name in sorted(expected):
            entry = sounds_obj[sound_name]
            if not isinstance(entry, dict) or set(entry.keys()) != {"variants", "files"}:
                raise SoundDataError(f"{style}: malformed entry for '{sound_name}'")
            want_variants = expected[sound_name]
            if entry["variants"] != want_variants:
                raise SoundDataError(
                    f"{style}: '{sound_name}' variants is {entry['variants']}, expected {want_variants}"
                )
            files_list = entry["files"]
            if not isinstance(files_list, list) or len(files_list) != want_variants:
                raise SoundDataError(f"{style}: '{sound_name}' files list length mismatch")
            for variant, clip in enumerate(files_list):
                if not isinstance(clip, dict):
                    raise SoundDataError(f"{style}: '{sound_name}'[{variant}] must be an object")
                allowed_keys = {"file", "sha256", "ms", "peak"}
                required_keys = {"file", "sha256", "ms"}
                if not required_keys.issubset(clip.keys()) or not set(clip.keys()).issubset(allowed_keys):
                    raise SoundDataError(f"{style}: '{sound_name}'[{variant}] has invalid keys {sorted(clip.keys())}")
                expected_rel = f"sounds/{sound_name}-{variant}.ogg"
                if clip["file"] != expected_rel:
                    raise SoundDataError(
                        f"{style}: '{sound_name}'[{variant}] file is {clip['file']!r}, expected {expected_rel!r}"
                    )
                if "peak" in clip:
                    any_peak_present = True
                tasks.append((sound_name, variant, by_name[sound_name][variant], clip))

        use_ffmpeg = ffmpeg if any_peak_present else None
        if use_ffmpeg:
            with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 4)) as pool:
                measured = list(pool.map(lambda t: inspect_clip(t[2], use_ffmpeg), tasks))
        else:
            measured = [inspect_clip(t[2], None) for t in tasks]

        for (sound_name, variant, path, clip), (digest, ms, peak) in zip(tasks, measured):
            if clip["sha256"] != digest:
                raise SoundDataError(
                    f"{style}: sha256 mismatch for {path.name} (file={digest}, list={clip['sha256']})"
                )
            if checksums is not None:
                key = f"{style}/{path.name}"
                if key not in checksums or checksums[key] != digest:
                    raise SoundDataError(f"{style}: sha256 for {path.name} differs from accepted checksum list")
            if clip["ms"] != ms:
                raise SoundDataError(
                    f"{style}: ms mismatch for {path.name} (file={ms}, list={clip['ms']})"
                )
            if "peak" in clip:
                if not isinstance(clip["peak"], (int, float)) or isinstance(clip["peak"], bool) or clip["peak"] < 0:
                    raise SoundDataError(f"{style}: invalid peak value for {path.name}")
                if peak is not None and abs(float(clip["peak"]) - peak) > 1e-5:
                    raise SoundDataError(
                        f"{style}: peak mismatch for {path.name} (file={peak}, list={clip['peak']})"
                    )

        # Verify canonical serialization matches byte-for-byte.
        canonical = serialize_manifest(
            {
                "format": FORMAT_ID,
                "version": FORMAT_VERSION,
                "style": style,
                "sounds": {k: sounds_obj[k] for k in sorted(sounds_obj)},
                "lines": lines,
            }
        )
        if raw_text != canonical:
            raise SoundDataError(f"{style}: sounds.json is not in canonical byte-for-byte form")

        if src_manifests is not None:
            expected_manifest = src_manifests[style]
            if not any_peak_present:
                # Strip peak from source manifest if target was generated without a decoder.
                for entry in expected_manifest["sounds"].values():
                    for clip in entry["files"]:
                        clip.pop("peak", None)
            if raw_text != serialize_manifest(expected_manifest):
                raise SoundDataError(f"{style}: sounds.json differs from sets folder")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Copy and verify the six styles' Ogg Vorbis sound sets (SOUND.1)."
    )
    parser.add_argument("paths", nargs="+", help="<sets_dir> <styles_dir>, or <styles_dir> with --check")
    parser.add_argument("--check", action="store_true", help="Verify generated styles without modifying files")
    parser.add_argument("--checksums", type=Path, default=None, help="Optional accepted sha256 list")
    parser.add_argument("--no-decoder", action="store_true", help="Do not invoke external decoder for peak")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        if args.check:
            if len(args.paths) == 1:
                styles_dir = Path(args.paths[0])
                check_styles(
                    styles_dir,
                    checksums_path=args.checksums,
                    allow_decoder=not args.no_decoder,
                )
            elif len(args.paths) == 2:
                sets_dir, styles_dir = Path(args.paths[0]), Path(args.paths[1])
                check_styles(
                    styles_dir,
                    sets_dir=sets_dir,
                    checksums_path=args.checksums,
                    allow_decoder=not args.no_decoder,
                )
            else:
                raise SoundDataError("--check takes <styles_dir> or <sets_dir> <styles_dir>")
            print(f"OK: verified {len(KNOWN_STYLES)} styles (308 files) in {styles_dir}")
        else:
            if len(args.paths) != 2:
                raise SoundDataError("expected <sets_dir> <styles_dir>")
            sets_dir, styles_dir = Path(args.paths[0]), Path(args.paths[1])
            manifests = import_sets(
                sets_dir,
                styles_dir,
                checksums_path=args.checksums,
                allow_decoder=not args.no_decoder,
            )
            total = sum(
                entry["variants"]
                for m in manifests.values()
                for entry in m["sounds"].values()
            )
            print(f"OK: wrote {len(manifests)} styles ({total} files) to {styles_dir}")
    except SoundDataError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
