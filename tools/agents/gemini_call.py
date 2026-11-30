"""Send one prompt to Google's Gemini API (generateContent) under the project's task, file and spend rules.

  python tools/agents/gemini_call.py --task code-read --prompt-file <path> [--file <path> ...]
      [--allow-ignored <path> ...] [--out <file>] [--max-output-tokens N] [--hard-cap-gbp X] [--dry-run]

tools/agents/gemini_models.json maps each task to its pool and model (owner, 30 November 2026) and holds each model's
thinking level, which every request sets explicitly, its dated USD prices (a call is priced on its UTC day), the
exchange rate and the GBP pools. The key is read from GEMINI_API_KEY only when a request is made and travels only in
the x-goog-api-key header: never in a URL, the ledger or any output, and error text is scrubbed of it.

Files, the prompt file included, are paths relative to the checkout root and inside it. Always refused: anything
under work/loop-memory/ or .git, and any path with a part matching *.db, *.sqlite*, *-wal, *-shm, .env*, *.key,
*.pem, *credential* or *secret*, in any case. Any other git-ignored file needs its exact path in --allow-ignored.
Images (png, jpeg, webp, heic, heif, gif, avif) go as base64 inline data; any other file must be UTF-8 text.

Spend: countTokens counts the input first, and the call is refused when its worst case exceeds the pool's cap minus
its ledger total, or the hard cap. That pre-call check is an estimate: the input, plus --max-output-tokens and the
model's thinking allowance at the output price, a margin: maxOutputTokens bounds thinking and answer together (on 30
November 2026 a code read's High thinking took 32,765 of 32,768 tokens and left a 3-token answer), so the default
leaves room for an answer, and an answer cut off at the limit ends with exit code 11. A request that stops at the
model's per-request cap (32,768 tokens for gemini-4-carbon without streaming) ends with finishReason CONTINUATION
and a continuationToken; the call then resends the same request with that token (the API's long decode,
https://ai.google.dev/gemini-api/docs/generate-content/long-decode) until the answer ends, at most
ceil(maxOutputTokens / 32768) requests, each billed with its prompt again and counted that many times in the
worst case. The
ledger, work/loop-memory/ledgers/gemini-spend.jsonl in the main checkout (shared by every worktree, so the pools hold
across sessions), holds the actual cost from the reported usage (thinking tokens
bill as output) and the file paths, never their contents; a request that may have been billed without a readable
usage block is recorded at its worst case. A dry run makes every local check, prints the files and a worst case at
one input token per request byte, and sends nothing.

Loop code calls call(task, prompt=..., files=[...], hard_cap_gbp=<its cap minus its spend so far>); each result
carries its "gbp", and a refusal or failure raises GeminiError, whose .code is the CLI exit code.

Exit codes: 0 done, 2 bad arguments, 3 unknown task, 4 no key, 5 path refused, 6 git-ignored file not allowed,
7 over the pool's budget, 8 over the hard cap, 9 API or network error, 10 config or ledger problem, 11 answer cut off
at --max-output-tokens (the text so far is still written, and the call is billed and recorded).
"""
from __future__ import annotations

import argparse
import base64
import fnmatch
import http.client
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
from datetime import date, datetime, timezone
from pathlib import Path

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
HOP_TOKENS = 32768  # gemini-4-carbon's per-request cap without streaming; gemini-4-neon's is 65536
IMAGE_TYPES = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp",
               ".heic": "image/heic", ".heif": "image/heif", ".gif": "image/gif", ".avif": "image/avif"}
DENIED_PARTS = ("*.db", "*.sqlite*", "*-wal", "*-shm", ".env*", "*.key", "*.pem", "*credential*", "*secret*")
USAGE_FIELDS = ("promptTokenCount", "cachedContentTokenCount", "toolUsePromptTokenCount", "candidatesTokenCount",
                "thoughtsTokenCount", "totalTokenCount")
EXIT_USAGE, EXIT_TASK, EXIT_NO_KEY, EXIT_DENIED, EXIT_IGNORED = 2, 3, 4, 5, 6
EXIT_POOL, EXIT_CAP, EXIT_API, EXIT_CONFIG, EXIT_CUT_OFF = 7, 8, 9, 10, 11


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


def pool_spent(pool: str) -> float:
    """The GBP that the ledger records against a pool; a ledger that cannot be read refuses the call."""
    try:
        lines = LEDGER.read_text(encoding="utf-8").splitlines() if LEDGER.exists() else []
        return sum(float(entry["gbp"]) for entry in map(json.loads, lines) if entry["pool"] == pool)
    except (OSError, ValueError, KeyError, TypeError):
        raise GeminiError(EXIT_CONFIG, f"cannot read every line of {LEDGER.name}; nothing was sent") from None


def write_ledger(entry: dict) -> None:
    LEDGER.parent.mkdir(parents=True, exist_ok=True)
    with LEDGER.open("a", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(entry) + "\n")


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
            detail = exc.read().decode("utf-8", "replace")[:2000]
        except (OSError, http.client.HTTPException):
            detail = ""
        message, unknown = f"{method}: HTTP {exc.code}: {detail}", False
    except (OSError, ValueError, http.client.HTTPException) as exc:  # no readable answer
        message, unknown = f"{method}: {type(exc).__name__}: {exc}", True
    raise GeminiError(EXIT_API, message.replace(key, "[redacted]"), cost_unknown=unknown)


def hops_for(max_output_tokens: int) -> int:
    """The most requests one call may make: maxOutputTokens counts every hop together, and each hop gives at least
    HOP_TOKENS of them (the smallest per-request cap of the configured models' non-streaming calls)."""
    return max(1, -(-max_output_tokens // HOP_TOKENS))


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
    left = cfg["pools_gbp"][pool] - pool_spent(pool)
    summary = {"task": task, "model": model, "pool": pool, "thinking_level": level, "files": sent}
    if dry_run:  # no count without sending: one token per byte of the request bounds the input
        input_bound = len(json.dumps(contents)) * hops_for(max_output_tokens)
        worst_usd, worst_gbp = cost(cfg, price, input_bound, output_bound)
        return {**summary, "dry_run": True, "input_bound_tokens": input_bound, "output_bound_tokens": output_bound,
                "worst_case_usd": worst_usd, "worst_case_gbp": worst_gbp, "pool_left_gbp": left}

    counted = post(model, "countTokens", {"contents": contents}).get("totalTokens")
    if type(counted) is not int:
        raise GeminiError(EXIT_API, "countTokens gave no totalTokens; nothing was generated")
    worst_usd, worst_gbp = cost(cfg, price, counted * hops_for(max_output_tokens), output_bound)
    if not worst_gbp <= left:  # written so that a NaN refuses too
        raise GeminiError(EXIT_POOL, f"worst case GBP {worst_gbp:.4f} exceeds pool {pool}'s remaining GBP {left:.4f}")
    if hard_cap_gbp is not None and not worst_gbp <= hard_cap_gbp:
        raise GeminiError(EXIT_CAP, f"worst case GBP {worst_gbp:.4f} exceeds the hard cap GBP {hard_cap_gbp:.4f}")
    record = {"time": started.isoformat(timespec="seconds"), **summary, "price_day": started.date().isoformat(),
              "usd_per_1m": {"input": price["input"], "output": price["output"]}, "counted_input_tokens": counted,
              "max_output_tokens": max_output_tokens, "thinking_allowance_tokens": entry["thinking_allowance_tokens"],
              "worst_case_gbp": worst_gbp}
    body = {"contents": contents,
            "generationConfig": {"maxOutputTokens": max_output_tokens, "thinkingConfig": {"thinkingLevel": level}}}
    # Long decode: a hop that stops at the per-request cap ends with finishReason CONTINUATION and a
    # continuationToken; the next hop resends the same body with that token at the top level. Every hop is billed
    # (its prompt again) and gets its own ledger line, so the pools stay right if a later hop fails.
    texts, totals, tier, paid_usd, paid_gbp, finish = [], dict.fromkeys(USAGE_FIELDS, 0), None, 0.0, 0.0, None
    for hop in range(1, hops_for(max_output_tokens) + 1):
        try:
            response = post(model, "generateContent", body)
        except GeminiError as exc:
            if exc.cost_unknown:
                write_ledger({**record, "hop": hop, "outcome": "no readable answer; worst case recorded",
                              "tokens": None, "service_tier": None, "usd": worst_usd - paid_usd,
                              "gbp": worst_gbp - paid_gbp})
            raise
        usage = response.get("usageMetadata")
        try:
            tokens = {field: int(usage.get(field) or 0) for field in USAGE_FIELDS}
            billed_in = tokens["promptTokenCount"] + tokens["toolUsePromptTokenCount"]
            billed_out = max(tokens["candidatesTokenCount"] + tokens["thoughtsTokenCount"],
                             tokens["totalTokenCount"] - billed_in)
            (hop_usd, hop_gbp), outcome = cost(cfg, price, billed_in, billed_out), "ok"
            tier = usage.get("serviceTier")
            for field in USAGE_FIELDS:  # an earlier hop without usage ended the loop, so totals is a dict here
                totals[field] += tokens[field]
        except (AttributeError, TypeError, ValueError):  # no usable usage block
            tokens, hop_usd, hop_gbp, totals = None, worst_usd - paid_usd, worst_gbp - paid_gbp, None
            outcome = "usage missing; worst case recorded"
        write_ledger({**record, "hop": hop, "outcome": outcome, "tokens": tokens, "service_tier": tier,
                      "usd": hop_usd, "gbp": hop_gbp})
        paid_usd, paid_gbp = paid_usd + hop_usd, paid_gbp + hop_gbp
        text, finish = answer_text(response)
        texts.append(text)
        token = ((response.get("candidates") or [{}])[0]).get("continuationToken")
        if finish != "CONTINUATION" or not isinstance(token, str) or not token or totals is None:
            break
        body["continuationToken"] = token
    if tier is not None and str(tier).lower() not in ("standard", "unspecified"):
        print(f"gemini_call: warning: service tier {tier} is priced here at the Standard table", file=sys.stderr)
    if paid_gbp > worst_gbp:
        print(f"gemini_call: warning: billed GBP {paid_gbp:.4f} exceeds the worst case GBP {worst_gbp:.4f}",
              file=sys.stderr)
    return {**summary, "text": "".join(texts), "finish_reason": finish, "tokens": totals, "hops": len(texts),
            "service_tier": tier, "usd": paid_usd, "gbp": paid_gbp, "worst_case_gbp": worst_gbp,
            "pool_left_gbp": left - paid_gbp}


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
    try:
        result = call(args.task, files=args.file, prompt_file=args.prompt_file, dry_run=args.dry_run,
                      max_output_tokens=args.max_output_tokens, hard_cap_gbp=args.hard_cap_gbp,
                      allow_ignored=args.allow_ignored)
    except GeminiError as exc:
        print(f"gemini_call: {exc}", file=sys.stderr)
        return exc.code
    head = f"task {result['task']}: {result['model']} at thinking level {result['thinking_level']}, pool {result['pool']}"
    if args.dry_run:
        print(f"dry run, nothing sent; {head}")
        print("\n".join(f"would send {path}" for path in result["files"]))
        print(f"worst case GBP {result['worst_case_gbp']:.4f} (USD {result['worst_case_usd']:.4f}): at most "
              f"{result['input_bound_tokens']} input tokens (one per request byte) and {result['output_bound_tokens']} "
              f"output tokens with the thinking allowance; the pool has GBP {result['pool_left_gbp']:.4f} left")
        return 0
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(result["text"], encoding="utf-8", newline="\n")
    else:
        print(result["text"])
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
