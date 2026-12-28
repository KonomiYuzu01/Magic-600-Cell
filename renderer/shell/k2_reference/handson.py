"""Short unscored hands-on runner for K2's outside readers (packet.md, section 12).

    python -B renderer/shell/k2_reference/handson.py SCRIPT.json PROGRAM OUT [--fixtures DIR]
    python -B renderer/shell/k2_reference/handson.py --check SCRIPT.json

Starts the program in a temporary world of its own, runs each step in order, saves a picture
after each (step-01.png ...), closes the program, and writes sheet.md. Uses neither the
spending ledger nor a sealed run's marks. Standard library only.
"""
from __future__ import annotations

import argparse, functools, hashlib, json, os, re, shutil, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
for _dir in (str(HERE), str(HERE.parent)):
    if _dir not in sys.path:
        sys.path.insert(0, _dir)

import build_product, check, driver, fixtures, launch, surroundings, window  # noqa: E402

FORMAT, MAX_STEPS, MAX_MINUTES, MAX_QUESTIONS = "m600-handson/1", 30, 5, 6
MAX_MS = MAX_MINUTES * 60_000
TOP_FIELDS = {"format", "name", "minutes", "start", "steps", "questions"}
STEP_FIELDS = {"say", "actions", "see", "settle_ms"}
ACT_SCHEMA = driver.TOOLS["act"]["input_schema"]
PATH_RE = re.compile(r"(?i)(?:\b[a-z]:[\\/](?!/)|[\\/](?:users|home)[\\/]|\\\\)")
HIDDEN_EJ_RE = re.compile(r"(?i)\b(?:" + "|".join(map(re.escape, fixtures.EJ_HIDDEN)) + r")\b")
FORBIDDEN_MARKERS = ("journal", "log-1.jsonl", "unit.json", "ledger.jsonl")


class HandsOnError(Exception):
    """Refused script, unsafe target folder, or stopped hands-on run."""


@functools.cache
def _reference() -> tuple[dict, list[dict], frozenset[str]]:
    tasks, scripts = check.load_all()
    return tasks, scripts, check.public_forms(scripts)


def valid_starts() -> frozenset[str]:
    return frozenset({"plain", *_reference()[0]["order"], *fixtures.EJ_VISIBLE})


def private_texts(extra: list[str] | None = None, machine: dict[str, str] | None = None) -> list[str]:
    env = os.environ if machine is None else machine
    raw = [v for k, v in env.items() if k.upper() in surroundings.NAMING and v] + [str(Path.home()), str(check.ROOT), *(extra or ())]
    return list(dict.fromkeys(t for t in raw if isinstance(t, str) and len(t) >= 3))


def find_leaks(text: str, extra_private: list[str] | None = None, machine: dict[str, str] | None = None) -> list[str]:
    """Return reasons if text names a solution, benchmark target, hidden EJ task, person, or path."""
    _, scripts, public = _reference()
    found = [f"names solution ({hit})" for ref in scripts for hit in check.leaks(ref, text)]
    found += ["names a benchmark target"] if any(re.search(form, text) for form in public) else []
    found += ["names a hidden EJ task"] if HIDDEN_EJ_RE.search(text) else []
    found += ["contains a computer path"] if PATH_RE.search(text) else []
    low = text.lower()
    for idx, secret in enumerate(private_texts(extra_private, machine), 1):
        if secret.lower() in low or secret.replace("\\", "/").lower() in low:
            found.append(f"contains private text {idx}")
    return list(dict.fromkeys(found))


def _leaves_program(actions: list[dict]) -> bool:
    """Extra check beyond driver.refusal: Alt+F4 also leaves the program."""
    held: list[str] = []
    for action in actions:
        key = action.get("key")
        if {"Alt", "F4"} <= {key, *held, *action.get("with", ())}:
            return True
        if action["do"] == "hold":
            held.append(key)
        elif action["do"] == "release" and key in held:
            held.remove(key)
    return False


def _nonempty(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _check_step(idx: int, step: object, errors: list[str], open_steps: list[str]) -> int:
    if not isinstance(step, dict):
        errors.append(f"step {idx}: must be an object"); return 0
    if extra := sorted(set(step) - (STEP_FIELDS | {"open"})):
        errors.append(f"step {idx}: unknown field(s): {', '.join(extra)}")
    if miss := sorted(STEP_FIELDS - set(step)):
        errors.append(f"step {idx}: missing field(s): {', '.join(miss)}")
    errors += [f"step {idx}: {f} must be a non-empty string" for f in ("say", "see") if not _nonempty(step.get(f))]
    settle, waited = step.get("settle_ms"), 0
    if type(settle) is not int or not 0 <= settle <= 60_000:
        errors.append(f"step {idx}: settle_ms must be an integer in 0..60000")
    else:
        waited += settle
    is_open, actions = step.get("open", False), step.get("actions")
    if type(is_open) is not bool:
        errors.append(f"step {idx}: open must be true or false")
    if not isinstance(actions, list):
        errors.append(f"step {idx}: actions must be a list"); return waited
    if is_open:
        errors += [f"step {idx}: open step must have empty actions"] if actions else []
        open_steps.append(f"step {idx:02d}: {step.get('say', '')}")
    else:
        why = driver.misfit({"actions": actions}, ACT_SCHEMA, ACT_SCHEMA["$defs"], f"step {idx}") \
            or driver.refusal(actions, driver.ACTIONS) or ("leaves the program" if _leaves_program(actions) else None)
        if why:
            errors.append(f"step {idx}: {why}")
        else:
            waited += sum(a["ms"] for a in actions if a["do"] == "wait")
    return waited


def check_script(data: object, *, extra_private: list[str] | None = None,
                 machine: dict[str, str] | None = None) -> tuple[list[str], list[str]]:
    """Validate a parsed hands-on script; return (errors, open_steps)."""
    if not isinstance(data, dict):
        return ["script must be a JSON object"], []
    errors, open_steps, total_ms = [], [], 0
    errors += [f"unknown field(s): {', '.join(u)}"] if (u := sorted(set(data) - TOP_FIELDS)) else []
    errors += [f"missing field(s): {', '.join(m)}"] if (m := sorted(TOP_FIELDS - set(data))) else []
    errors += [f"format must be {FORMAT}"] if data.get("format") != FORMAT else []
    errors += ["name must be a non-empty string"] if not _nonempty(data.get("name")) else []
    minutes = data.get("minutes")
    minutes_ok = isinstance(minutes, (int, float)) and not isinstance(minutes, bool) and 0 < minutes <= MAX_MINUTES
    errors += [f"minutes must be a number in (0, {MAX_MINUTES}]"] if not minutes_ok else []
    errors += ["start must be 'plain' or a public fixtures.py start state"] if data.get("start") not in valid_starts() else []
    steps = data.get("steps")
    if not isinstance(steps, list) or not 1 <= len(steps) <= MAX_STEPS:
        errors.append(f"steps must be a list of 1 to {MAX_STEPS} items")
    else:
        total_ms = sum(_check_step(i, step, errors, open_steps) for i, step in enumerate(steps, 1))
    if total_ms > MAX_MS or (minutes_ok and total_ms > minutes * 60_000):
        errors.append("total waits exceed the time limit")
    questions = data.get("questions")
    if not isinstance(questions, list) or not 1 <= len(questions) <= MAX_QUESTIONS or not all(_nonempty(q) for q in questions):
        errors.append(f"questions must be 1 to {MAX_QUESTIONS} non-empty strings")
    return errors + find_leaks(json.dumps(data, ensure_ascii=False), extra_private, machine), open_steps


def render_sheet(script: dict, pictures: list[str]) -> str:
    """Format sheet.md from completed steps and questions; holds no paths of this computer."""
    out = [f"# Hands-on: {script['name']}", "", f"Start: {script['start']}", ""]
    for idx, (step, pic) in enumerate(zip(script["steps"], pictures, strict=True), 1):
        out += [f"## Step {idx:02d}", f"- Done: {step['say']}", f"- Should see: {step['see']}", f"- Picture: {pic}", ""]
    out += ["## Questions", ""]
    for idx, q in enumerate(script["questions"], 1):
        out += [f"{idx}. {q}", "", "Answer:", ""]
    return "\n".join(out) + "\n"


def _check_out(out: Path, program: Path, fixtures_dir: Path | None) -> Path:
    resolved = out.resolve()
    if resolved.exists():
        raise HandsOnError("result folder already exists")
    if resolved.is_relative_to(program.resolve()) or (fixtures_dir and resolved.is_relative_to(fixtures_dir.resolve())):
        raise HandsOnError("result folder lies inside program or fixtures")
    if any((parent / m).exists() for parent in resolved.parents for m in FORBIDDEN_MARKERS):
        raise HandsOnError("result folder lies inside a solve, unit evidence, or ledger")
    return resolved


def _prepare_world(world: Path, start: str, program: Path, fixtures_dir: Path | None) -> None:
    if start == "plain":
        src = program / build_product.fixture_session("jumble-off")
        shutil.copytree(src, world / "session") if src.is_dir() else (world / "session").mkdir(parents=True)
        for name in surroundings.FOLDERS:
            (world / name).mkdir(parents=True, exist_ok=True)
        for path in (*world.rglob("*"), world):
            surroundings.stamp(path)
        return
    root = fixtures_dir or ((program / "fixtures") if (program / "fixtures" / f"{start}.json").is_file() else None)
    if root is None:
        raise HandsOnError(f"start state {start} needs --fixtures DIR")
    surroundings.prepare(world, root / start, check.load(root / f"{start}.json"))


def _sha_file(path: Path) -> str:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError as error:
        raise HandsOnError(f"cannot read script: {error}") from None


def run(script_path: Path, program: Path, out: Path, *, fixtures_dir: Path | None = None,
        api=None, clock=time, stream=print, extra_private: list[str] | None = None) -> Path:
    """Validate and play one complete hands-on script, writing step-XX.png and sheet.md into out."""
    script_path, digest = script_path.resolve(), _sha_file(script_path.resolve())
    try:
        script = json.loads(script_path.read_text(encoding="utf-8"))
    except (OSError, ValueError, UnicodeError) as error:
        raise HandsOnError(f"script unreadable: {error}") from None
    errors, open_steps = check_script(script, extra_private=extra_private)
    if errors or open_steps:
        raise HandsOnError("; ".join(errors) if errors else "script is incomplete; open steps: " + "; ".join(open_steps))
    program = program.resolve()
    try:
        product = build_product.verify(program)
    except build_product.ProductError as error:
        raise HandsOnError(f"program invalid: {error}") from None
    out = _check_out(out, program, fixtures_dir)
    out.mkdir(parents=True)
    world = out / ".world"
    _prepare_world(world, script["start"], program, fixtures_dir)

    def started() -> tuple[list[str], dict[str, str], Path, Path]:
        events = world / "events" / "1"
        events.mkdir(parents=True, exist_ok=True)
        cmd = launch.command(product, program, events, "1280x720")
        added = launch.environment(product, program, events, "handson", False, base={}, frame=True, solve=world / "session", unit=True)
        return cmd, surroundings.environment(world, added), world, events / "ready.json"

    win, deadline = window.Window(started, api=api, clock=clock), clock.monotonic() + min(float(script["minutes"]), MAX_MINUTES) * 60.0
    pictures, sheet_text, cleanup_errors = [], "", []

    def guard(idx: int, extra_s: float = 0.0) -> None:
        if _sha_file(script_path) != digest:
            raise HandsOnError("script changed while running")
        if clock.monotonic() + extra_s > deadline or (extra_s == 0.0 and clock.monotonic() >= deadline):
            raise HandsOnError(f"step {idx:02d}: time limit reached")
        if win.handle is not None and win.api.front() != win.handle:
            raise HandsOnError(f"step {idx:02d}: lost focus (window is not in front)")

    try:
        guard(0); win.open()
        if down := win.neutral():
            raise HandsOnError(f"keys still down at start: {', '.join(down)}")
        for idx, step in enumerate(script["steps"], 1):
            guard(idx)
            for action in step["actions"]:
                guard(idx)
                if action["do"] == "wait":
                    wait_s = action["ms"] / 1000.0; guard(idx, wait_s); clock.sleep(wait_s)
                elif (outcome := win.do(action, deadline)) != driver.DONE:
                    raise HandsOnError(f"step {idx:02d}: action not done ({outcome})")
            if down := win.neutral():
                raise HandsOnError(f"step {idx:02d}: keys still down ({', '.join(down)})")
            if step["settle_ms"]:
                settle_s = step["settle_ms"] / 1000.0; guard(idx, settle_s); clock.sleep(settle_s)
            pic = f"step-{idx:02d}.png"
            (out / pic).write_bytes(win.see()[0])
            pictures.append(pic); stream(f"step {idx:02d}: {pic} - {step['say']}")
        guard(len(script["steps"]))
        sheet_text = render_sheet(script, pictures)
        if leaks := find_leaks(sheet_text, extra_private):
            raise HandsOnError("sheet refused: " + "; ".join(leaks))
    finally:
        if win.process is not None or win.down:
            for call, label in ((win.neutral, "release"), (win.close, "close")):
                try:
                    res = call()
                    if label == "release" and res:
                        cleanup_errors.append(f"keys still down: {', '.join(res)}")
                except BaseException as error:
                    cleanup_errors.append(f"{label} failed: {error}")
        shutil.rmtree(world, ignore_errors=True)
    if cleanup_errors:
        raise HandsOnError("; ".join(cleanup_errors))
    sheet = out / "sheet.md"
    sheet.write_text(sheet_text, encoding="utf-8", newline="\n")
    stream(str(sheet))
    return sheet


def main(argv: list[str] | None = None, *, api=None, clock=time, stream=print) -> int:
    parser = argparse.ArgumentParser(description="Play a short K2 hands-on script.")
    parser.add_argument("script", type=Path, help="hands-on script JSON")
    parser.add_argument("program", type=Path, nargs="?", help="program build folder")
    parser.add_argument("out", type=Path, nargs="?", help="new result folder")
    parser.add_argument("--fixtures", type=Path, default=None, help="fixtures.py output folder")
    parser.add_argument("--check", action="store_true", help="check the script and list open steps")
    args = parser.parse_args(argv)
    if args.check:
        try:
            errors, open_steps = check_script(json.loads(args.script.read_text(encoding="utf-8")))
        except (OSError, ValueError, UnicodeError) as error:
            stream(f"handson: {error}"); return 1
        for line in [*(f"error: {e}" for e in errors), *(f"open: {o}" for o in open_steps)] or ["ok: complete"]:
            stream(line)
        return 1 if errors else 0
    if args.program is None or args.out is None:
        stream("handson: usage: handson.py <script.json> <program> <out>"); return 2
    try:
        run(args.script, args.program, args.out, fixtures_dir=args.fixtures, api=api, clock=clock, stream=stream)
    except KeyboardInterrupt:
        stream("handson: stopped: interrupted"); return 1
    except (HandsOnError, driver.Stop, driver.Exited) as error:
        stream(f"handson: stopped: {error}"); return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
