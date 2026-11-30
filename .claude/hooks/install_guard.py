"""PreToolUse hook for Bash: allow allowlisted installs only for the owner-approved installer revision.

An exact `python tools/toolchain/bootstrap.py install <id>`, `install --profile <p>`
or `install-skill <id>` command, run from the project root, is allowed without a
prompt when the digest of the installer and its lockfiles matches the owner's
approval record. Otherwise it falls back to asking the owner. Every other command
that may run the installer's `install` or `install-skill` is asked as well: any
command whose text, lowercased and without `$'`, quote characters and backslashes,
holds `bootstrap` followed later by `install` (other arguments, another
interpreter or `python -m`, another letter case, quoting or escaping, a variable
holding the path, a compound command). Every other command gets no decision from
this hook. A text check cannot follow every shell expansion; it errs towards asking.

The hook fails closed: a call whose input it cannot decode or parse, or on which
deciding fails in any way (RecursionError included), is asked. It runs under
`python -I`, which ignores PYTHONUTF8 and PYTHONIOENCODING, so it reads stdin as
bytes and decodes UTF-8, and writes UTF-8 bytes, whatever the console code page.

The hook never imports or runs repository code: the digest is computed here, so
an unapproved installer cannot execute before approval is checked. The digest
algorithm must match tools/repo_digest.py (tests enforce this).
"""
from __future__ import annotations

import hashlib
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(os.environ.get("CLAUDE_PROJECT_DIR") or Path(__file__).resolve().parents[2])
APPROVAL_PATH = ROOT / "work" / "loop-memory" / "approvals" / "toolchain.json"
INSTALL_RE = re.compile(
    r"^python3? tools/toolchain/bootstrap\.py "
    r"(?:install (?:--profile )?[a-z0-9][a-z0-9-]{0,63}|install-skill [a-z0-9][a-z0-9-]{0,63})$"
)
# Dropped before looking for `bootstrap ... install`: first every `$'` (ANSI-C quoting), then quote characters (the
# backquote too, whose empty command substitution splits a word as quotes do) and backslashes.
UNQUOTED = str.maketrans("", "", "'\"`\\")
RULE = ("Installs run without a prompt only as an exact install command from the project root and only for the "
        "owner-approved installer revision; the owner can review and run "
        "`python tools/toolchain/bootstrap.py approve` in a terminal.")
UNREADABLE = ("The install guard could not read or decide on this Bash call (its hook input must be a UTF-8 JSON "
              "object naming its tool, and a Bash call needs a command), so it asks instead of letting the command "
              "run unchecked.")


def _sha256(path: Path) -> str:
    data = path.read_bytes()
    if b"\0" not in data:
        data = data.replace(b"\r\n", b"\n")
    return hashlib.sha256(data).hexdigest()


def approval_inputs(root: Path = ROOT) -> list[str]:
    spec = json.loads((root / "tools" / "toolchain" / "approval_inputs.json").read_text(encoding="utf-8"))
    for rel in [*spec["files"], *spec["globs"]]:
        parts = Path(rel).parts
        if not isinstance(rel, str) or not rel or Path(rel).is_absolute() or Path(rel).drive or ".." in parts or "\\" in rel or ":" in rel:
            raise ValueError(f"approval input {rel!r} must be a repository-relative path")
    inputs = set(spec["files"])
    for pattern in spec["globs"]:
        inputs.update(p.relative_to(root).as_posix() for p in root.glob(pattern))
    return sorted(inputs)


def approval_digest(root: Path = ROOT) -> str:
    h = hashlib.sha256()
    for rel in approval_inputs(root):
        p = root / rel
        h.update(f"{rel}\0{_sha256(p) if p.is_file() else 'missing'}\n".encode())
    return h.hexdigest()


def _is_link(p: Path) -> bool:
    """True for a symlink or a Windows junction (realpath resolves both, on every supported Python)."""
    real = os.path.normcase(os.path.realpath(p))
    return p.is_symlink() or real != os.path.normcase(os.path.join(os.path.realpath(p.parent), p.name))


def linked_inputs(root: Path = ROOT) -> list[str]:
    """Approval inputs that are, or sit below, a symlink or junction inside the project."""
    base = root.resolve()
    linked = []
    for rel in approval_inputs(root):
        probe = base
        for part in Path(rel).parts:
            probe = probe / part
            if _is_link(probe) or (probe.exists() and probe.resolve() != probe):
                linked.append(rel)
                break
    return linked


def approval_state() -> str:
    try:
        if linked_inputs():
            return "blocked (an approved input is a link)"
        record = json.loads(APPROVAL_PATH.read_text(encoding="utf-8"))
        return "approved" if isinstance(record, dict) and record.get("digest") == approval_digest() else "stale"
    except (OSError, ValueError, KeyError, TypeError):
        return "not-approved"


def _decision(decision: str, reason: str) -> dict:
    return {"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": decision,
                                   "permissionDecisionReason": reason}}


def may_run_installer(command: str) -> bool:
    """True when the command's text, lowercased and without `$'`, quote characters and backslashes, holds `bootstrap`
    followed later by `install`: `boot"strap.py" \\install`, `bootstrap.py $'install'`, `Bootstrap.py install`,
    `python -m tools.toolchain.bootstrap install` and `B=...bootstrap.py; python "$B" install` all run the installer."""
    text = command.lower().replace("$'", "").translate(UNQUOTED)
    start = text.find("bootstrap")
    return start >= 0 and text.find("install", start + len("bootstrap")) >= 0


def decide(command: str, cwd: str | None = None) -> dict | None:
    command = command.strip()
    if not INSTALL_RE.match(command):
        if may_run_installer(command):
            return _decision("ask", "This command may run the installer but is not an exact install command. " + RULE)
        return None  # not an install: normal permission rules apply
    try:
        same_root = cwd is not None and Path(cwd).resolve() == ROOT.resolve()
    except OSError:
        same_root = False
    state = approval_state() if same_root else "bound to another directory"
    if state == "approved":
        return _decision("allow", "Installer and lockfiles match the owner-approved revision.")
    return _decision("ask", f"Automatic installation is {state}. " + RULE)


def read_command() -> tuple[str, str | None] | None:
    """(command, cwd) of a Bash call, None for another tool. Raises ValueError (UnicodeDecodeError included)
    when the input is not a UTF-8 JSON object naming its tool, or a Bash call without a command."""
    event = json.loads(sys.stdin.buffer.read().decode("utf-8"))
    if not isinstance(event, dict) or not isinstance(event.get("tool_name"), str):
        raise ValueError("the hook input is not a tool call")
    if event["tool_name"] != "Bash":
        return None
    tool_input = event.get("tool_input")
    command = tool_input.get("command") if isinstance(tool_input, dict) else None
    if not isinstance(command, str):
        raise ValueError("the Bash call has no command")
    cwd = event.get("cwd")
    return command, cwd if isinstance(cwd, str) else None


def emit(result: dict) -> None:
    """One JSON line as UTF-8 bytes, whatever the console code page."""
    sys.stdout.buffer.write((json.dumps(result) + "\n").encode("utf-8"))
    sys.stdout.flush()


def main() -> int:
    try:
        call = read_command()
        result = decide(*call) if call else None
    except Exception:  # unreadable or malformed input, or any failure while deciding (RecursionError too): fail closed
        result = _decision("ask", UNREADABLE)
    if result:
        emit(result)
    return 0


if __name__ == "__main__":
    sys.exit(main())
