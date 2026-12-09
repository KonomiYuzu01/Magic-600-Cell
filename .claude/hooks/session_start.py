"""SessionStart hook: print a bounded local project summary as session context.

It reads only repository files, Git metadata and whether Codex credentials
exist. It never calls models, installs tools, uses the network or reads
personal data.

It runs under `python -I`, which ignores PYTHONUTF8 and PYTHONIOENCODING, so it
reads stdin and Git's output as bytes and writes UTF-8 bytes: a non-ASCII branch
name, path or document line cannot depend on the console code page.
"""
from __future__ import annotations

import importlib.machinery
import importlib.util
import json
import os
import re
import shutil
import site
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(os.environ.get("CLAUDE_PROJECT_DIR") or Path(__file__).resolve().parents[2])


def git(*args: str) -> str:
    """Git's output decoded as UTF-8 (branch names and paths can be non-ASCII), or "" on failure."""
    try:
        out = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, timeout=3).stdout
    except (OSError, subprocess.SubprocessError):
        return ""
    return out.decode("utf-8", "replace").rstrip("\n")


def current_phase() -> str:
    briefing = ROOT / "docs" / "development-guide" / "AGENT_BRIEFING.md"
    try:
        m = re.search(r"^Current phase:\s*(.+)$", briefing.read_text(encoding="utf-8"), re.M)
    except OSError:
        return "unknown (briefing missing)"
    except ValueError:  # not UTF-8
        return "unknown (briefing unreadable)"
    return m.group(1).strip() if m else "unknown"


def wiki_log_tail(n: int = 5) -> list[str]:
    try:
        lines = (ROOT / "docs" / "wiki" / "log.md").read_text(encoding="utf-8").splitlines()
    except (OSError, ValueError):
        return []
    return [l for l in lines if l.startswith("## [")][-n:]


def open_findings() -> list[str]:
    out = []
    for meta_path in sorted((ROOT / "work" / "reviews").glob("*/meta.json"), reverse=True)[:5]:
        try:
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
            if meta.get("verdict") != "findings":
                continue
            result = json.loads((meta_path.parent / "review.json").read_text(encoding="utf-8"))
            answered = {}
            disp = meta_path.parent / "dispositions.json"
            if disp.is_file():
                answered = json.loads(disp.read_text(encoding="utf-8"))
            pending = [f["id"] for f in result.get("findings", []) if f.get("id") not in answered]
            if pending:
                out.append(f"{meta['call_id']} ({meta['kind']}): unanswered {', '.join(pending[:6])}")
        except (OSError, ValueError, KeyError, TypeError):
            continue
    return out


def python_module_present(module: str) -> bool:
    """The hook runs under `python -I`, which hides the user site where `pip --user` puts tools
    such as uv, so look there as well. Nothing is imported or run."""
    if importlib.util.find_spec(module) is not None:
        return True
    user_site = site.getusersitepackages()
    return isinstance(user_site, str) and importlib.machinery.PathFinder.find_spec(module, [user_site]) is not None


def missing_tools() -> str:
    """Presence of planning tools from the lockfile data only; repository code is never imported or run."""
    try:
        lock = json.loads((ROOT / "tools" / "toolchain.lock.json").read_text(encoding="utf-8"))
        platform = {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")
        bindir = "Scripts" if platform == "windows" else "bin"
        suffixes = [".exe", ".cmd", ""] if platform == "windows" else [""]
        missing = []
        for e in lock["tools"]:
            probe = e.get("probe")
            if "planning" not in e["profiles"] or platform not in e["platforms"] or not probe:
                continue
            name = probe[0]
            if name == "{python}":
                found = len(probe) < 3 or probe[1] != "-m" or python_module_present(probe[2])
            elif name.startswith(("{venv}/", "{prefix}/")):
                base = (ROOT / e["venv"] / bindir if name.startswith("{venv}/") else ROOT / e["prefix"]) / name.split("/", 1)[1]
                found = any(base.with_name(base.name + s).is_file() for s in suffixes)
            else:
                found = shutil.which(name) is not None
                if not found and e.get("method") == "winget":
                    found = winget_tool_recorded(e)
            if not found:
                missing.append(e["id"])
        return ", ".join(missing) if missing else "none"
    except Exception:
        return "unknown"


def winget_tool_recorded(entry: dict) -> bool:
    """A winget tool without a PATH command (such as draw.io) counts when its link exists or the
    install ledger records a successful install of the pinned version. No subprocess is run."""
    local = os.environ.get("LOCALAPPDATA")
    probe = (entry.get("probe") or [""])[0]
    if local and probe and any((Path(local) / "Microsoft" / "WinGet" / "Links" / (probe + s)).is_file() for s in (".exe", "")):
        return True
    try:
        lines = (ROOT / "work" / "loop-memory" / "ledgers" / "installs.jsonl").read_text(encoding="utf-8").splitlines()
    except OSError:
        return False
    for line in reversed(lines):
        try:
            rec = json.loads(line)
        except ValueError:
            continue
        if isinstance(rec, dict) and rec.get("tool") == entry["id"]:
            return rec.get("result") == "ok" and rec.get("version") == entry.get("version")
    return False


def codex_login() -> str:
    try:
        home = Path(os.environ.get("CODEX_HOME") or Path.home() / ".codex")
        return "ready" if (home / "auth.json").is_file() else "not-ready"
    except (OSError, RuntimeError):
        return "unknown"


def emit(text: str) -> None:
    """The summary as UTF-8 bytes, whatever the console code page."""
    sys.stdout.buffer.write((text + "\n").encode("utf-8", "replace"))
    sys.stdout.flush()


def main() -> int:
    try:
        sys.stdin.buffer.read()  # drained as bytes and not used: decoding could fail on a non-ASCII path
    except (OSError, ValueError, AttributeError):
        pass
    lines = ["Magic 600 Cell session summary (local, bounded):"]
    if struct.calcsize("P") * 8 != 64:
        lines.append("- WARNING: hook interpreter is not 64-bit; hooks report inconclusive results.")
    lines.append(f"- Branch {git('rev-parse', '--abbrev-ref', 'HEAD') or '?'} at {git('rev-parse', '--short', 'HEAD') or '?'}")
    changed = [l for l in git("status", "--porcelain=v1").splitlines() if l.strip()]
    lines.append(f"- Uncommitted changes: {len(changed)} path(s)" + (": " + ", ".join(l[3:] for l in changed[:8]) if changed else ""))
    lines.append(f"- Current phase: {current_phase()}")
    findings = open_findings()
    lines.append("- Open review findings: " + ("; ".join(findings) if findings else "none recorded"))
    lines.append(f"- Planning tools missing: {missing_tools()} (install: python tools/toolchain/bootstrap.py install <id>)")
    lines.append(f"- Codex login: {codex_login()}")
    tail = wiki_log_tail()
    if tail:
        lines.append("- Recent wiki log:")
        lines += [f"  {l[3:]}" for l in tail]
    lines.append("Look up what a task needs in docs/wiki/index.md; search it rather than reading it whole.")
    emit("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
