"""Send one prompt to Google's Gemini API (generateContent) under the project's task, file and spend rules.

  python tools/agents/gemini_call.py --task code-read --prompt-file <path> [--file <path> ...]
      [--allow-ignored <path> ...] [--out <file>] [--max-output-tokens N] [--hard-cap-gbp X] [--dry-run]

tools/agents/gemini_models.json maps each task to its pool and model (owner, 23 December 2026). The review pool runs
code-read (routine critical-path reads), deep-read (large content: a line's finished candidate, a freeze, a core
interface), debug and ui-check on gemini-4-neon, and text-check and simple (small, well-defined work) on
gemini-helium. On gemini-4-neon, the run1 and run2 pools run solver-run1 and solver-run2, the shares of K2's two formal
solver-agent runs (owner, 27 December 2026: USD 10 and USD 40 of the GBP 71); the solver pool holds what solver-assist
had spent before that, and the stage4 pool runs stage3-batch and stage4-copy with what is left.
The file also holds each model's thinking level (HIGH for all), which every request sets explicitly, its dated USD
prices (a call is priced on its UTC day), the share of the input price that cached input bills at, the exchange rate
and the GBP pools. The key is read from GEMINI_API_KEY only when a request is made and travels only in
the x-goog-api-key header: never in a URL, the ledger or any output, and error text is scrubbed of it.

Files, the prompt file included, are paths relative to the checkout root and inside it. Always refused: anything
under work/loop-memory/ or .git, and any path with a part matching *.db, *.sqlite*, *-wal, *-shm, .env*, *.key,
*.pem, *credential* or *secret*, in any case. Any other git-ignored file needs its exact path in --allow-ignored.
Images (png, jpeg, webp, heic, heif, gif, avif) go as base64 inline data; any other file must be UTF-8 text.

Spend: countTokens counts the input first, and the call is refused when its worst case exceeds the pool's cap minus
its ledger total and its open reservations, or the hard cap. That pre-call check is an estimate: all input at the
full input price, plus --max-output-tokens and the model's thinking allowance at the output price, a margin:
maxOutputTokens bounds thinking and answer together (on 30 November 2026 a code read's High thinking took 32,765 of
32,768 tokens and left a 3-token answer), so the default leaves room for an answer, and an answer cut off at the
limit ends with exit code 11. A request that stops at the model's per-request cap (32,768 tokens for gemini-4-carbon
without streaming) ends with finishReason CONTINUATION and a continuationToken; the call then resends the same
request with that token (the API's long decode, https://ai.google.dev/gemini-api/docs/generate-content/long-decode)
until the answer ends, at most ceil(maxOutputTokens / 32768) requests. Each later request resends the prompt and
the output so far and is billed for them again, so the worst case counts the prompt once per possible request plus
32768 tokens per earlier request. The ledger, work/loop-memory/ledgers/gemini-spend.jsonl in the main checkout
(shared by every worktree, so the pools hold across sessions), holds each request's actual cost from its reported
usage and the file paths, never their contents. Thinking tokens bill as output. Input that hit the implicit cache
(cachedContentTokenCount, as a long decode's repeated hop input does) bills at cached_input_fraction of the input
price (5%: the long-decode page says cached input costs 5% of the standard input price), and the rest of the input
(promptTokenCount less the cached count, never below zero, plus toolUsePromptTokenCount) at the full input price. A
request that may have been billed without a readable usage block is recorded at the call's worst case less what its
earlier requests cost, never below zero. A dry run makes every local check, prints the files and a worst case at one
input token per request byte, and sends nothing.

Concurrent calls (other worktrees, sessions or loop threads) reserve their budget before they generate (AGENTS.md:
reserve budget before concurrent paid calls). Under an exclusive OS lock on gemini-spend.lock next to the ledger
(msvcrt.locking on Windows, fcntl.flock elsewhere, so a dead process releases it), a call checks its pool and appends
a reservation of its worst case to gemini-spend.reservations.jsonl, also next to the ledger; when the call ends, on
success or failure, a line with the negative amount releases it. A pool counts its ledger lines and these lines, so a
running call holds its worst case (its hops' actual cost comes on top until it ends). A call that ends while a
request's cost is not in the ledger (interrupted, or the ledger could not be written) leaves its reservation open,
so the pool keeps counting its worst case until a release line is added by hand. A lock still held after LOCK_WAIT
seconds (two minutes) refuses the call with exit code 10 before anything is generated.

--out is checked before anything is sent. A call creates its folder and opens the file for append, which creates it
empty when it is missing, and closes it again; an existing directory, a folder that cannot be created or a file that
cannot be opened for append is refused with exit code 2. A dry run creates no file or folder and only checks that no
file stands where a folder has to be. Without --out the answer goes to stdout as UTF-8 bytes, whatever the console
code page.

Loop code calls call(task, prompt=..., files=[...], hard_cap_gbp=<its cap minus its spend so far>); each result
carries its "gbp", and a refusal or failure raises GeminiError, whose .code is the CLI exit code.

Exit codes: 0 done, 2 bad arguments, 3 unknown task, 4 no key, 5 path refused, 6 git-ignored file not allowed,
7 over the pool's budget, 8 over the hard cap, 9 API or network error, 10 config, ledger or ledger-lock problem,
11 answer cut off at --max-output-tokens (the text so far is still written, and the call is billed and recorded).
"""
from __future__ import annotations

import argparse
import base64
import contextlib
import fnmatch
import http.client
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from datetime import date, datetime, timezone
from pathlib import Path

if os.name == "nt":
    import msvcrt
else:
    import fcntl

ROOT = Path(__file__).resolve().parents[2]
CONFIG = ROOT / "tools" / "agents" / "gemini_models.json"


def main_checkout(root: Path) -> Path:
    """The main checkout of a linked worktree (its .git file reads "gitdir: <main>/.git/worktrees/<name>"), else root.

    The ledger lives there, so every worktree and session draws on the same pools."""
    dot_git = root / ".git"
    if dot_git.is_file():
        text = dot_git.read_text(encoding="utf-8").strip()
        if text.startswith("gitdir:"):
            gitdir = Path(text[len("gitdir:"):].strip())
            gitdir = gitdir if gitdir.is_absolute() else (root / gitdir).resolve()
            if gitdir.parent.name == "worktrees" and gitdir.parent.parent.name == ".git":
                return gitdir.parent.parent.parent
    return root


LEDGER = main_checkout(ROOT) / "work" / "loop-memory" / "ledgers" / "gemini-spend.jsonl"
# From the API reference (read 30 November 2026). Kept in code, so that a config edit cannot send the key elsewhere.
ENDPOINT = "https://generativelanguage.googleapis.com/v1beta/models/{model}:{method}"
KEY_HEADER = "x-goog-api-key"
KEY_ENV = "GEMINI_API_KEY"
THINKING_LEVELS = ("MINIMAL", "LOW", "MEDIUM", "HIGH", "XHIGH")
TIMEOUT = {"countTokens": 60, "generateContent": 1200}  # seconds; the long-decode guide asks for 20 minutes
DEFAULT_MAX_OUTPUT = 65536  # thinking and answer together, across every hop
HOP_TOKENS = 32768  # gemini-4-carbon's per-request cap without streaming; gemini-4-neon's and gemini-helium's is 65536
IMAGE_TYPES = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp",
               ".heic": "image/heic", ".heif": "image/heif", ".gif": "image/gif", ".avif": "image/avif"}
DENIED_PARTS = ("*.db", "*.sqlite*", "*-wal", "*-shm", ".env*", "*.key", "*.pem", "*credential*", "*secret*")
USAGE_FIELDS = ("promptTokenCount", "cachedContentTokenCount", "toolUsePromptTokenCount", "candidatesTokenCount",
                "thoughtsTokenCount", "totalTokenCount")
EXIT_USAGE, EXIT_TASK, EXIT_NO_KEY, EXIT_DENIED, EXIT_IGNORED = 2, 3, 4, 5, 6
EXIT_POOL, EXIT_CAP, EXIT_API, EXIT_CONFIG, EXIT_CUT_OFF = 7, 8, 9, 10, 11
LOCK_WAIT = 120  # seconds a call waits for the ledger lock before it gives up


class GeminiError(Exception):
    """A refused or failed call; .code is the CLI exit code."""

    def __init__(self, code: int, message: str, cost_unknown: bool = False):
        super().__init__(message)
        self.code = code
        self.cost_unknown = cost_unknown  # the request may have reached the API and been billed


def now() -> datetime:
    return datetime.now(timezone.utc)


def load_config() -> dict:
    try:
        return json.loads(CONFIG.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raise GeminiError(EXIT_CONFIG, f"cannot read {CONFIG.name}") from None


def route(cfg: dict, task: str) -> tuple[str, str, dict]:
    """The pool and model that a task names, and the model's entry."""
    if task not in cfg["tasks"]:
        raise GeminiError(EXIT_TASK, f"unknown task {task!r}; tasks: {', '.join(cfg['tasks'])}")
    pool, model = cfg["tasks"][task].get("pool"), cfg["tasks"][task].get("model")
    entry = cfg["models"].get(model) or {}
    if (pool not in cfg["pools_gbp"] or entry.get("thinking_level") not in THINKING_LEVELS
            or type(entry.get("thinking_allowance_tokens")) is not int):
        raise GeminiError(EXIT_CONFIG, f"task {task}: its pool, model or thinking settings are not in {CONFIG.name}")
    return pool, model, entry


def prices(cfg: dict, model: str, day: date) -> dict:
    """The model's USD prices per 1M tokens on a UTC day; an entry's 'from' and 'until' days are inclusive."""
    iso = day.isoformat()
    hits = [p for p in cfg["models"][model]["prices"] if p.get("from", iso) <= iso <= p.get("until", iso)]
    if len(hits) != 1:
        raise GeminiError(EXIT_CONFIG, f"{model} has {len(hits)} price entries for {iso}; it needs exactly one")
    return hits[0]


def cost(cfg: dict, price: dict, input_tokens: int, output_tokens: int) -> tuple[float, float]:
    """USD and GBP for input and output tokens at a day's prices."""
    usd = (input_tokens * price["input"] + output_tokens * price["output"]) / 1_000_000
    return usd, usd * cfg["usd_per_gbp"]["gbp"] / cfg["usd_per_gbp"]["usd"]


def cached_fraction(cfg: dict) -> float:
    """The share of the input price that input from the implicit cache bills at: cached_input_fraction, 0.05 after the
    long-decode page. Anything but a number from 0 to 1 refuses the call before anything is sent."""
    fraction = cfg.get("cached_input_fraction")
    if type(fraction) not in (int, float) or not 0 <= fraction <= 1:  # written so that a NaN refuses too
        raise GeminiError(EXIT_CONFIG, f"cached_input_fraction in {CONFIG.name} is not a number from 0 to 1")
    return fraction


def hop_cost(cfg: dict, price: dict, tokens: dict, fraction: float) -> tuple[float, float]:
    """USD and GBP for one request's reported usage. The input that hit the implicit cache (cachedContentTokenCount,
    a part of promptTokenCount) bills at `fraction` of the input price and the rest of the input at the full price; a
    cached count above the prompt count leaves no uncached prompt tokens, never a negative number of them. Thinking
    tokens bill as output, whether their own count or only the total reports them."""
    prompt, cached = tokens["promptTokenCount"], tokens["cachedContentTokenCount"]
    tool = tokens["toolUsePromptTokenCount"]
    billed_in = max(0, prompt - cached) + tool + cached * fraction
    billed_out = max(tokens["candidatesTokenCount"] + tokens["thoughtsTokenCount"],
                     tokens["totalTokenCount"] - prompt - tool)
    return cost(cfg, price, billed_in, billed_out)


def relative(given: str) -> str | None:
    """The checkout-relative POSIX form of a path given relative to the checkout root; None if it leaves it."""
    raw = Path(given)
    if raw.is_absolute() or raw.drive or raw.root:
        return None
    try:
        return (ROOT / raw).resolve().relative_to(ROOT).as_posix()
    except (OSError, ValueError):
        return None


def checked(given: str, allowed: set[str]) -> tuple[str, Path]:
    """Refuse a path that must not be sent; return its checkout-relative form and its full path."""
    rel = relative(given)
    if rel is None:
        raise GeminiError(EXIT_DENIED, f"{given}: not a path inside the checkout, relative to its root")
    parts = rel.lower().split("/")
    if parts[:2] == ["work", "loop-memory"] or ".git" in parts or any(
            fnmatch.fnmatchcase(part, pattern) for part in parts for pattern in DENIED_PARTS):
        raise GeminiError(EXIT_DENIED, f"{rel}: never sent (private, database, key-like or Git data)")
    full = ROOT / rel
    if not full.is_file():
        raise GeminiError(EXIT_DENIED, f"{rel}: not a file")
    if rel not in allowed and git_ignored(rel):
        raise GeminiError(EXIT_IGNORED, f"{rel}: git-ignored; pass --allow-ignored {rel} to send it")
    return rel, full


def git_ignored(rel: str) -> bool:
    try:
        code = subprocess.run(["git", "-c", "core.fsmonitor=false", "-C", str(ROOT), "check-ignore", "-q", "--", rel],
                              capture_output=True, timeout=60).returncode
    except (OSError, subprocess.SubprocessError):
        code = None
    if code not in (0, 1):
        raise GeminiError(EXIT_IGNORED, f"{rel}: cannot tell whether Git ignores it")
    return code == 0


def text_of(rel: str, data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        raise GeminiError(EXIT_DENIED, f"{rel}: neither UTF-8 text nor a supported image") from None


def reservations_path() -> Path:
    """gemini-spend.reservations.jsonl: each call's reservation and its release, next to the ledger."""
    return LEDGER.with_name(LEDGER.stem + ".reservations.jsonl")


def lock_path() -> Path:
    """gemini-spend.lock: the file whose OS lock guards every pool decision and every write, next to the ledger."""
    return LEDGER.with_name(LEDGER.stem + ".lock")


def _try_lock(fd: int) -> bool:
    try:
        if os.name == "nt":
            os.lseek(fd, 0, os.SEEK_SET)
            msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)  # the first byte; the region may lie beyond the end of the file
        else:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:  # held by another process, or by another handle of this one
        return False
    return True


def _unlock(fd: int) -> None:
    try:
        if os.name == "nt":
            os.lseek(fd, 0, os.SEEK_SET)
            msvcrt.locking(fd, msvcrt.LK_UNLCK, 1)
        else:
            fcntl.flock(fd, fcntl.LOCK_UN)
    except OSError:
        pass  # closing the file, which follows, releases the lock too


@contextlib.contextmanager
def ledger_lock(then: str = ""):
    """Hold the exclusive OS lock on lock_path(). Every read of the pools for a decision and every write to the ledger
    or the reservations runs under it, so concurrent calls never see a half-written line or overrun a pool together.
    The OS drops it when its process dies. Still held by another after LOCK_WAIT seconds: EXIT_CONFIG, with `then`
    saying what that means for the call. Not reentrant: a holder that asks again waits for itself."""
    path = lock_path()
    after = f"; {then}" if then else ""
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(path, os.O_RDWR | os.O_CREAT | getattr(os, "O_BINARY", 0), 0o600)
    except OSError:
        raise GeminiError(EXIT_CONFIG, f"cannot open {path.name}{after}") from None
    try:
        deadline = time.monotonic() + LOCK_WAIT
        while not _try_lock(fd):
            if time.monotonic() >= deadline:
                raise GeminiError(EXIT_CONFIG, f"{path.name} stayed locked for {LOCK_WAIT} s{after}")
            time.sleep(0.1)
        try:
            yield
        finally:
            _unlock(fd)
    finally:
        os.close(fd)


def pool_spent(pool: str, then: str = "nothing was sent") -> float:
    """The GBP held against a pool: its ledger lines plus its reservation lines (a reservation counts the call's worst
    case and its release takes it off again). A file that cannot be read in full refuses the call."""
    spent = 0.0
    for path in (LEDGER, reservations_path()):
        try:
            lines = path.read_text(encoding="utf-8").splitlines() if path.exists() else []
            spent += sum(float(entry["gbp"]) for entry in map(json.loads, lines) if entry["pool"] == pool)
        except (OSError, ValueError, KeyError, TypeError):
            raise GeminiError(EXIT_CONFIG, f"cannot read every line of {path.name}; {then}") from None
    return spent


def append(path: Path, entry: dict) -> None:
    """Append one JSON line to the ledger or the reservations; the caller holds the ledger lock."""
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(entry) + "\n")
    except OSError:
        raise GeminiError(EXIT_CONFIG, f"cannot write {path.name}") from None


def write_ledger(entry: dict) -> None:
    with ledger_lock("this request's cost is not in the ledger"):
        append(LEDGER, entry)


def reserve(cfg: dict, pool: str, worst_gbp: float, hard_cap_gbp: float | None, line: dict) -> tuple[dict, float]:
    """Under the ledger lock, refuse a call whose worst case exceeds what its pool has left (its ledger lines and open
    reservations taken off) or the hard cap; otherwise append a reservation of that worst case. Returns the reservation
    and what the pool had left before it."""
    then = "nothing was generated"
    with ledger_lock(then):
        left = cfg["pools_gbp"][pool] - pool_spent(pool, then)
        if not worst_gbp <= left:  # written so that a NaN refuses too
            raise GeminiError(EXIT_POOL,
                              f"worst case GBP {worst_gbp:.4f} exceeds pool {pool}'s remaining GBP {left:.4f}")
        if hard_cap_gbp is not None and not worst_gbp <= hard_cap_gbp:
            raise GeminiError(EXIT_CAP, f"worst case GBP {worst_gbp:.4f} exceeds the hard cap GBP {hard_cap_gbp:.4f}")
        reservation = {**line, "id": uuid.uuid4().hex, "pid": os.getpid(), "event": "reserve", "pool": pool,
                       "gbp": worst_gbp}
        append(reservations_path(), reservation)
    return reservation, left


def settle(reservation: dict, unrecorded: bool) -> None:
    """Release a call's reservation once the ledger holds every request it sent. Otherwise, or when the release cannot
    be written, the reservation stays open, so its pool keeps counting the call's worst case; a warning names it."""
    if unrecorded:
        problem = "the call ended while a request's cost was not in the ledger"
    else:
        try:
            with ledger_lock():
                append(reservations_path(), {**reservation, "time": now().isoformat(timespec="seconds"),
                                             "event": "release", "gbp": -reservation["gbp"]})
            return
        except GeminiError as exc:
            problem = str(exc)
    print(f"gemini_call: warning: {problem}; reservation {reservation['id']} stays open in "
          f"{reservations_path().name}, so pool {reservation['pool']} keeps counting this call's worst case "
          f"GBP {reservation['gbp']:.4f}", file=sys.stderr)


def post(model: str, method: str, body: dict) -> dict:
    """POST one request. The key is read here, sent only in the header and scrubbed from every error text."""
    key = os.environ.get(KEY_ENV, "").strip()
    if not key:
        raise GeminiError(EXIT_NO_KEY, f"{KEY_ENV} is not set in this environment; nothing was sent")
    request = urllib.request.Request(ENDPOINT.format(model=model, method=method), method="POST",
                                     data=json.dumps(body).encode("utf-8"),
                                     headers={"Content-Type": "application/json", KEY_HEADER: key})
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT[method]) as response:
            answer = json.loads(response.read().decode("utf-8"))
        if isinstance(answer, dict):
            return answer
        message, unknown = f"{method}: the answer is not a JSON object", True
    except urllib.error.HTTPError as exc:  # an error answer: the API refused the request
        try:
            detail = exc.read().decode("utf-8", "replace")
        except (OSError, http.client.HTTPException):
            detail = ""
        # Scrubbed whole, then cut: a cut through the key would leave a prefix that no longer matches it.
        message, unknown = f"{method}: HTTP {exc.code}: {detail.replace(key, '[redacted]')[:2000]}", False
    except (OSError, ValueError, http.client.HTTPException) as exc:  # no readable answer
        message, unknown = f"{method}: {type(exc).__name__}: {exc}", True
    raise GeminiError(EXIT_API, message.replace(key, "[redacted]"), cost_unknown=unknown)


def hops_for(max_output_tokens: int) -> int:
    """The most requests one call may make: maxOutputTokens counts every hop together, and each hop gives at least
    HOP_TOKENS of them (the smallest per-request cap of the configured models' non-streaming calls)."""
    return max(1, -(-max_output_tokens // HOP_TOKENS))


def hop_input_bound(prompt_tokens: int, max_output_tokens: int) -> int:
    """Input tokens over every possible hop: each later hop resends the prompt and the output so far (at most
    HOP_TOKENS per earlier hop), as the long-decode page says and the ledger shows."""
    hops = hops_for(max_output_tokens)
    return prompt_tokens * hops + HOP_TOKENS * hops * (hops - 1) // 2


def answer_text(response: dict) -> tuple[str, str | None]:
    """The answer without thought parts, and why generation stopped."""
    first = (response.get("candidates") or [{}])[0]
    parts = (first.get("content") or {}).get("parts") or []
    return ("".join(part.get("text") or "" for part in parts if not part.get("thought")),
            first.get("finishReason") or (response.get("promptFeedback") or {}).get("blockReason"))


def call(task: str, prompt: str | None = None, files=(), *, prompt_file: str | None = None,
         max_output_tokens: int = DEFAULT_MAX_OUTPUT, hard_cap_gbp: float | None = None,
         allow_ignored=(), dry_run: bool = False) -> dict:
    """Make one call for a task (see the module docstring); give the prompt as text or as prompt_file."""
    cfg = load_config()
    pool, model, entry = route(cfg, task)
    started = now()
    price = prices(cfg, model, started.date())
    fraction = cached_fraction(cfg)
    if (prompt is None) == (prompt_file is None):
        raise GeminiError(EXIT_USAGE, "give the prompt either as text or as a prompt file")
    if type(max_output_tokens) is not int or max_output_tokens < 1:
        raise GeminiError(EXIT_USAGE, "max_output_tokens must be a positive integer")
    allowed = {rel for rel in map(relative, allow_ignored) if rel}
    sent, parts = [], []
    if prompt_file is not None:
        rel, full = checked(prompt_file, allowed)
        prompt = text_of(rel, full.read_bytes())
        sent.append(rel)
    for given in files:
        rel, full = checked(given, allowed)
        data, mime = full.read_bytes(), IMAGE_TYPES.get(full.suffix.lower())
        content = ({"inlineData": {"mimeType": mime, "data": base64.b64encode(data).decode("ascii")}} if mime
                   else {"text": text_of(rel, data)})
        parts += [{"text": f"--- file: {rel} ---"}, content]
        sent.append(rel)
    contents = [{"role": "user", "parts": parts + [{"text": prompt}]}]
    level, output_bound = entry["thinking_level"], max_output_tokens + entry["thinking_allowance_tokens"]
    with ledger_lock("nothing was sent"):  # read under the lock: never a line that another call is writing
        left = cfg["pools_gbp"][pool] - pool_spent(pool)
    summary = {"task": task, "model": model, "pool": pool, "thinking_level": level, "files": sent}
    if dry_run:  # no count without sending: one token per byte of the request bounds the input
        input_bound = hop_input_bound(len(json.dumps(contents)), max_output_tokens)
        worst_usd, worst_gbp = cost(cfg, price, input_bound, output_bound)
        return {**summary, "dry_run": True, "input_bound_tokens": input_bound, "output_bound_tokens": output_bound,
                "worst_case_usd": worst_usd, "worst_case_gbp": worst_gbp, "pool_left_gbp": left}

    counted = post(model, "countTokens", {"contents": contents}).get("totalTokens")
    if type(counted) is not int:
        raise GeminiError(EXIT_API, "countTokens gave no totalTokens; nothing was generated")
    worst_usd, worst_gbp = cost(cfg, price, hop_input_bound(counted, max_output_tokens), output_bound)
    record = {"time": started.isoformat(timespec="seconds"), **summary, "price_day": started.date().isoformat(),
              "usd_per_1m": {"input": price["input"], "cached_input": price["input"] * fraction,
                             "output": price["output"]}, "counted_input_tokens": counted,
              "max_output_tokens": max_output_tokens, "thinking_allowance_tokens": entry["thinking_allowance_tokens"],
              "worst_case_gbp": worst_gbp}
    # The pool is checked again with every open reservation taken off, and this call's worst case reserved, before
    # anything billed is sent (see the module docstring).
    reservation, left = reserve(cfg, pool, worst_gbp, hard_cap_gbp,
                                {"time": record["time"], "task": task, "model": model})
    body = {"contents": contents,
            "generationConfig": {"maxOutputTokens": max_output_tokens, "thinkingConfig": {"thinkingLevel": level}}}
    # Long decode: a hop that stops at the per-request cap ends with finishReason CONTINUATION and a
    # continuationToken; the next hop resends the same body with that token at the top level. Every hop is billed
    # (its prompt again) and gets its own ledger line, so the pools stay right if a later hop fails.
    texts, totals, tier, paid_usd, paid_gbp, finish = [], dict.fromkeys(USAGE_FIELDS, 0), None, 0.0, 0.0, None
    unrecorded = False  # a generateContent request is out and the ledger does not hold its cost yet
    try:
        for hop in range(1, hops_for(max_output_tokens) + 1):
            # A request whose cost is not known records the worst case less what the earlier hops cost; never below
            # zero, as they may have cost more than the worst case, and with no service tier.
            rest_usd, rest_gbp = max(0.0, worst_usd - paid_usd), max(0.0, worst_gbp - paid_gbp)
            unrecorded = True
            try:
                response = post(model, "generateContent", body)
            except GeminiError as exc:
                if exc.cost_unknown:
                    write_ledger({**record, "hop": hop, "outcome": "no readable answer; worst case recorded",
                                  "tokens": None, "service_tier": None, "usd": rest_usd, "gbp": rest_gbp})
                unrecorded = False  # recorded at its worst case, or an error answer, which is not billed
                raise
            usage = response.get("usageMetadata")
            try:
                tokens = {field: int(usage.get(field) or 0) for field in USAGE_FIELDS}
                (hop_usd, hop_gbp), outcome = hop_cost(cfg, price, tokens, fraction), "ok"
                hop_tier = tier = usage.get("serviceTier")
                for field in USAGE_FIELDS:  # an earlier hop without usage ended the loop, so totals is a dict here
                    totals[field] += tokens[field]
            except (AttributeError, TypeError, ValueError):  # no usable usage block
                tokens, hop_tier, hop_usd, hop_gbp, totals = None, None, rest_usd, rest_gbp, None
                outcome = "usage missing; worst case recorded"
            write_ledger({**record, "hop": hop, "outcome": outcome, "tokens": tokens, "service_tier": hop_tier,
                          "usd": hop_usd, "gbp": hop_gbp})
            unrecorded = False
            paid_usd, paid_gbp = paid_usd + hop_usd, paid_gbp + hop_gbp
            text, finish = answer_text(response)
            texts.append(text)
            token = ((response.get("candidates") or [{}])[0]).get("continuationToken")
            if finish != "CONTINUATION" or not isinstance(token, str) or not token or totals is None:
                break
            body["continuationToken"] = token
    finally:
        settle(reservation, unrecorded)
    if tier is not None and str(tier).lower() not in ("standard", "unspecified"):
        print(f"gemini_call: warning: service tier {tier} is priced here at the Standard table", file=sys.stderr)
    if paid_gbp > worst_gbp:
        print(f"gemini_call: warning: billed GBP {paid_gbp:.4f} exceeds the worst case GBP {worst_gbp:.4f}",
              file=sys.stderr)
    return {**summary, "text": "".join(texts), "finish_reason": finish, "tokens": totals, "hops": len(texts),
            "service_tier": tier, "usd": paid_usd, "gbp": paid_gbp, "worst_case_gbp": worst_gbp,
            "pool_left_gbp": left - paid_gbp}


def out_problem(out: Path, create: bool) -> str | None:
    """Why the answer could not be written to --out, found before anything is sent; None when it can. A call creates
    the folder and opens the file for append (which creates it empty when it is missing, and keeps what an existing
    one holds) and closes it again; a dry run creates nothing and only checks that no file stands where a folder has
    to be, not permissions (from Python 3.14 a folder it may not search reads as missing). A path that cannot even be
    checked (no permission on a folder, a name too long) is a problem too."""
    try:
        if out.is_dir():
            return "is a directory"
        if not create:
            folder = out.parent
            while not folder.exists() and folder != folder.parent:
                folder = folder.parent
            return None if folder.is_dir() else "its folder cannot be created (a file stands in its path)"
    except OSError as exc:
        return f"it cannot be checked ({exc.strerror or type(exc).__name__})"
    try:
        out.parent.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        return f"its folder cannot be created ({exc.strerror or type(exc).__name__})"
    try:
        with out.open("ab"):
            pass
    except OSError as exc:
        return f"it cannot be opened for append ({exc.strerror or type(exc).__name__})"
    return None


def names_input(out: Path, inputs: list[str]) -> bool:
    """Whether --out names one of the files to send (given relative to the checkout root), which the answer would
    overwrite, or which the check above would create empty and then send: the same path, or, once both exist, the
    same file under another name (a link, or other letter case on a disk that ignores case). Each input is checked on
    its own, so one that cannot be resolved does not hide a later match."""
    for given in inputs:
        with contextlib.suppress(OSError, ValueError):
            path = ROOT / given
            if os.path.normcase(str(out.resolve())) == os.path.normcase(str(path.resolve())):
                return True
            if out.exists() and path.exists() and os.path.samefile(out, path):
                return True
    return False


def discard_if_empty(path: Path | None) -> None:
    """Remove the --out file this call created when the call ends with no answer, so no empty answer is left. Only a
    path that did not exist at all before the call is passed here, so a link that was there is never removed."""
    if path is None:
        return
    with contextlib.suppress(OSError):
        if path.is_file() and path.stat().st_size == 0:
            path.unlink()


def write_stdout(text: str) -> None:
    """Write to stdout as UTF-8 bytes whatever the console code page: under python -I, or with stdout redirected,
    Windows Python encodes text in the code page (cp1252, cp936), which cannot hold every answer."""
    buffer = getattr(sys.stdout, "buffer", None)
    if buffer is None:  # a text-only stream, such as a test's StringIO
        sys.stdout.write(text)
        return
    sys.stdout.flush()
    buffer.write(text.encode("utf-8"))
    buffer.flush()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--task", required=True, help="a task in gemini_models.json; it names the pool and model")
    parser.add_argument("--prompt-file", required=True, help="the prompt: a UTF-8 text file inside the checkout")
    parser.add_argument("--file", action="append", default=[], help="a text or image file to send (repeatable)")
    parser.add_argument("--allow-ignored", action="append", default=[], help="an exact git-ignored path to allow")
    parser.add_argument("--out", type=Path, help="write the answer here instead of to stdout")
    parser.add_argument("--max-output-tokens", type=int, default=DEFAULT_MAX_OUTPUT)
    parser.add_argument("--hard-cap-gbp", type=float, help="refuse when this call's worst case exceeds it")
    parser.add_argument("--dry-run", action="store_true", help="make the local checks and estimate; send nothing")
    args = parser.parse_args(argv)
    created = None  # the --out file this call creates, removed again if the call ends with no answer
    if args.out is not None:
        # lexists: a link whose target is missing still counts as there, so it is never removed.
        fresh = not args.dry_run and not os.path.lexists(args.out)
        problem = out_problem(args.out, create=not args.dry_run)
        if problem is None and names_input(args.out, [args.prompt_file, *args.file]):
            problem = "it names a file to send"
        if problem:
            if fresh:
                discard_if_empty(args.out)
            print(f"gemini_call: --out {args.out}: {problem}; nothing was sent", file=sys.stderr)
            return EXIT_USAGE
        created = args.out if fresh else None
    try:
        result = call(args.task, files=args.file, prompt_file=args.prompt_file, dry_run=args.dry_run,
                      max_output_tokens=args.max_output_tokens, hard_cap_gbp=args.hard_cap_gbp,
                      allow_ignored=args.allow_ignored)
    except GeminiError as exc:
        discard_if_empty(created)
        print(f"gemini_call: {exc}", file=sys.stderr)
        return exc.code
    head = f"task {result['task']}: {result['model']} at thinking level {result['thinking_level']}, pool {result['pool']}"
    if args.dry_run:
        write_stdout("\n".join([
            f"dry run, nothing sent; {head}", *(f"would send {path}" for path in result["files"]),
            f"worst case GBP {result['worst_case_gbp']:.4f} (USD {result['worst_case_usd']:.4f}): at most "
            f"{result['input_bound_tokens']} input tokens (one per request byte) and {result['output_bound_tokens']} "
            f"output tokens with the thinking allowance; the pool has GBP {result['pool_left_gbp']:.4f} left"]) + "\n")
        return 0
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(result["text"], encoding="utf-8", newline="\n")
    else:
        write_stdout(result["text"] + "\n")
    tokens = result["tokens"] or {}
    print(f"gemini_call: {head}; tokens in {tokens.get('promptTokenCount')}, out {tokens.get('candidatesTokenCount')}, "
          f"thinking {tokens.get('thoughtsTokenCount')}; GBP {result['gbp']:.4f}, pool left GBP "
          f"{result['pool_left_gbp']:.4f}; tier {result['service_tier']}; finish {result['finish_reason']}",
          file=sys.stderr)
    if result["finish_reason"] in ("MAX_TOKENS", "CONTINUATION"):
        print(f"gemini_call: the answer was cut off at --max-output-tokens {args.max_output_tokens}, which counts "
              "thinking too; it is incomplete", file=sys.stderr)
        return EXIT_CUT_OFF
    return 0


if __name__ == "__main__":
    sys.exit(main())
