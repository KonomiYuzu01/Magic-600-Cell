"""Tests for tools/agents/gemini_call.py with the HTTP layer mocked: nothing reaches the network.

  python -I tests/test_gemini_call.py

Each test builds its own Git checkout in a temporary folder, and the machine's real key never takes part.
"""
from __future__ import annotations

import base64
import contextlib
import io
import json
import os
import stat
import subprocess
import sys
import tempfile
import traceback
import unittest
import urllib.error
from datetime import date, datetime, timezone
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "agents"))
import gemini_call  # noqa: E402

# Drop the real key before any test runs, so that a broken mock can never make a paid call.
if gemini_call.KEY_ENV in os.environ:
    del os.environ[gemini_call.KEY_ENV]

KEY = "test-key-9c41e7d2"
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
NOON = datetime(2026, 11, 30, 12, 0, tzinfo=timezone.utc)
# Owner, 23 December 2026: Neon at High is the default, Helium takes simple work, and no task uses Carbon.
TASKS = {"code-read": ("review", "gemini-4-neon"), "deep-read": ("review", "gemini-4-neon"),
         "debug": ("review", "gemini-4-neon"), "ui-check": ("review", "gemini-4-neon"),
         "text-check": ("review", "gemini-helium"), "simple": ("review", "gemini-helium"),
         "solver-assist": ("solver", "gemini-4-neon"),
         "solver-run1": ("run1", "gemini-4-neon"), "solver-run2": ("run2", "gemini-4-neon"),
         "stage3-batch": ("stage4", "gemini-4-neon"), "stage4-copy": ("stage4", "gemini-4-neon")}
REVIEW = 26.17  # the review pool in GBP
USAGE = {"promptTokenCount": 1000, "cachedContentTokenCount": 100, "toolUsePromptTokenCount": 0,
         "candidatesTokenCount": 200, "thoughtsTokenCount": 300, "totalTokenCount": 1500, "serviceTier": "standard"}
FILES = {".gitignore": b"work/\nignored.txt\nignored-dir/\n", "prompt.md": b"Review the notes.\n",
         "notes.md": b"# Notes\nhello from the notes\n", "pic.png": PNG, "ignored.txt": b"ignored\n",
         "ignored-dir/a.txt": b"a\n", "work/loop-memory/tastelab/x.png": PNG, "work/loop-memory/notes.txt": b"private\n",
         "data.db": b"x", "cache.sqlite3": b"x", "cache.sqlite3-wal": b"x", "journal-shm": b"x", ".env": b"A=1\n",
         ".env.local": b"A=1\n", "server.key": b"k\n", "cert.pem": b"p\n", "aws-credentials.txt": b"c\n",
         "my_SECRET.md": b"s\n", "secrets/plain.txt": b"s\n", "blob.bin": b"\xff\xfe\x00binary"}
# Cached input costs 5% of the standard input price (the long-decode page).
CACHED = 0.05
# USD per call at the 30 November prices: of the 1000 input tokens 900 at the input price and the 100 cached ones at
# CACHED of it, and 200 output and 300 thinking tokens billed as output.
CARBON_USD = ((900 + 100 * CACHED) * 2.0 + 500 * 10.0) / 1e6
NEON_USD = ((900 + 100 * CACHED) * 3.0 + 500 * 15.0) / 1e6
HELIUM_USD = ((900 + 100 * CACHED) * 1.5 + 500 * 7.5) / 1e6


class FakeAPI:
    """Stands in for urllib.request.urlopen: records every request and answers like the API."""

    def __init__(self, usage=None, answer=None, error=None, count=1000):
        self.requests, self.count, self.error = [], count, error
        self.answer = answer or {"candidates": [{"content": {"parts": [{"text": "the answer"}]}, "finishReason": "STOP"}],
                                 "usageMetadata": USAGE if usage is None else usage}

    def __call__(self, request, timeout=None):
        self.requests.append(request)
        if self.method(request) == "generateContent" and self.error is not None:
            raise self.error
        if self.method(request) == "countTokens":
            answer = {"totalTokens": self.count}
        else:  # a list holds one answer per hop, in order; an exception in it is raised
            answer = self.answer.pop(0) if isinstance(self.answer, list) else self.answer
            if isinstance(answer, BaseException):
                raise answer
        return io.BytesIO(json.dumps(answer).encode("utf-8"))

    @staticmethod
    def method(request) -> str:
        return request.full_url.rsplit(":", 1)[1]

    def methods(self) -> list[str]:
        return [self.method(r) for r in self.requests]

    def bodies(self, method: str) -> list[dict]:
        return [json.loads(r.data) for r in self.requests if self.method(r) == method]


class GeminiCallTests(unittest.TestCase):
    def setUp(self):
        base = Path(self.enterContext(tempfile.TemporaryDirectory(ignore_cleanup_errors=True))).resolve()
        self.repo = base / "repo"
        for rel, data in FILES.items():
            (self.repo / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.repo / rel).write_bytes(data)
        (base / "outside.txt").write_bytes(b"outside\n")
        (base / "gitconfig").write_bytes(b"")
        # Git reads no user or system settings, so that only the checkout's .gitignore decides.
        self.enterContext(mock.patch.dict(os.environ, {"GIT_CONFIG_GLOBAL": str(base / "gitconfig"),
                                                       "GIT_CONFIG_NOSYSTEM": "1", "XDG_CONFIG_HOME": str(base),
                                                       gemini_call.KEY_ENV: KEY}))
        subprocess.run(["git", "init", "-q", str(self.repo)], check=True, capture_output=True)
        self.ledger = self.repo / "work" / "loop-memory" / "ledgers" / "gemini-spend.jsonl"
        self.enterContext(mock.patch.object(gemini_call, "ROOT", self.repo))
        self.enterContext(mock.patch.object(gemini_call, "LEDGER", self.ledger))
        self.enterContext(mock.patch.object(gemini_call, "now", return_value=NOON))
        self.api = FakeAPI()
        self.enterContext(mock.patch("urllib.request.urlopen", lambda request, timeout=None: self.api(request, timeout)))

    def run_cli(self, *argv: str) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                code = gemini_call.main(list(argv))
            except SystemExit as exc:  # argparse
                code = exc.code
        return code, out.getvalue(), err.getvalue()

    def cli(self, *extra: str, task: str = "code-read") -> tuple[int, str, str]:
        return self.run_cli("--task", task, "--prompt-file", "prompt.md", *extra)

    def entries(self) -> list[dict]:
        if not self.ledger.exists():
            return []
        return [json.loads(line) for line in self.ledger.read_text(encoding="utf-8").splitlines()]

    @staticmethod
    def reservations() -> list[dict]:
        path = gemini_call.reservations_path()
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]

    def refused(self, code: int, *call_args, **call_kwargs) -> gemini_call.GeminiError:
        with self.assertRaises(gemini_call.GeminiError) as caught:
            gemini_call.call(*call_args, **call_kwargs)
        self.assertEqual(caught.exception.code, code)
        return caught.exception

    def test_config_follows_the_owner_decisions(self):
        cfg = gemini_call.load_config()
        self.assertEqual(set(cfg["models"]), {"gemini-4-carbon", "gemini-4-neon", "gemini-helium"})
        for model, entry in cfg["models"].items():
            with self.subTest(model=model):
                self.assertEqual((entry["thinking_level"], entry["thinking_allowance_tokens"]), ("HIGH", 32768))
        self.assertEqual({task: (t["pool"], t["model"]) for task, t in cfg["tasks"].items()}, TASKS)
        pools = cfg["pools_gbp"]
        self.assertEqual(pools, {"review": REVIEW, "solver": 5.4, "run1": 5.78, "run2": 30.21, "stage4": 3.44})
        self.assertAlmostEqual(sum(pools.values()), 71)
        for pool, usd in (("run1", 10), ("run2", 40)):  # the owner's shares, 27 December 2026
            self.assertLessEqual(pools[pool], usd * 71 / 94)
        self.assertEqual((cfg["usd_per_gbp"]["usd"], cfg["usd_per_gbp"]["gbp"]), (94, 71))
        self.assertEqual(gemini_call.cached_fraction(cfg), CACHED)
        self.assertIn("https://ai.google.dev/gemini-api/docs/generate-content/long-decode",
                      cfg["source"]["long_decode_page"])
        self.assertEqual((cfg["endpoint"], cfg["key_header"], cfg["key_env"]),
                         (gemini_call.ENDPOINT, gemini_call.KEY_HEADER, gemini_call.KEY_ENV))

    def test_carbon_price_doubles_on_1_december(self):
        cfg = gemini_call.load_config()

        def price(model: str, day: date) -> tuple[float, float]:
            entry = gemini_call.prices(cfg, model, day)
            return entry["input"], entry["output"]

        self.assertEqual(price("gemini-4-carbon", date(2026, 11, 30)), (2.0, 10.0))
        self.assertEqual(price("gemini-4-carbon", date(2026, 12, 1)), (4.0, 20.0))
        for day in (date(2026, 11, 30), date(2026, 12, 1), date(2027, 6, 1)):
            self.assertEqual(price("gemini-4-neon", day), (3.0, 15.0))
            self.assertEqual(price("gemini-helium", day), (1.5, 7.5))
        # A call is priced on its own UTC day: the same usage costs twice as much one second later. No task runs on
        # Carbon now, so the test points deep-read at it.
        cfg["tasks"]["deep-read"]["model"] = "gemini-4-carbon"
        for moment, expected in ((datetime(2026, 11, 30, 23, 59, 59, tzinfo=timezone.utc), CARBON_USD),
                                 (datetime(2026, 12, 1, 0, 0, 0, tzinfo=timezone.utc), 2 * CARBON_USD)):
            with (mock.patch.object(gemini_call, "now", return_value=moment),
                  mock.patch.object(gemini_call, "load_config", return_value=cfg)):
                self.assertAlmostEqual(gemini_call.call("deep-read", prompt="hi")["usd"], expected)
        self.assertEqual([e["price_day"] for e in self.entries()], ["2026-11-30", "2026-12-01"])

    def test_each_task_routes_to_its_pool_and_model(self):
        for task, (pool, model) in TASKS.items():
            with self.subTest(task=task):
                self.api = FakeAPI()
                result = gemini_call.call(task, prompt="hi")
                self.assertEqual((result["pool"], result["model"]), (pool, model))
                self.assertEqual(self.api.methods(), ["countTokens", "generateContent"])
                for request in self.api.requests:
                    self.assertTrue(request.full_url.startswith(
                        f"https://generativelanguage.googleapis.com/v1beta/models/{model}:"))
                entry = self.entries()[-1]
                self.assertEqual((entry["task"], entry["pool"], entry["model"]), (task, pool, model))
        # Each pool is charged for its own tasks only: review ran four neon and two helium calls, stage4 two neon,
        # and each other pool one.
        rate = 71 / 94
        self.assertAlmostEqual(gemini_call.pool_spent("review"), (4 * NEON_USD + 2 * HELIUM_USD) * rate)
        for pool, calls in (("solver", 1), ("run1", 1), ("run2", 1), ("stage4", 2)):
            self.assertAlmostEqual(gemini_call.pool_spent(pool), calls * NEON_USD * rate, msg=pool)

    def test_reads_run_on_neon_and_simple_work_on_helium(self):
        # Owner, 23 December 2026: Neon at High is the default, large content (deep-read) included; Helium at High takes
        # simple work.
        cfg = gemini_call.load_config()
        for task, pool, model, usd in (("code-read", "review", "gemini-4-neon", NEON_USD),
                                       ("deep-read", "review", "gemini-4-neon", NEON_USD),
                                       ("simple", "review", "gemini-helium", HELIUM_USD),
                                       ("solver-assist", "solver", "gemini-4-neon", NEON_USD)):
            with self.subTest(task=task):
                routed_pool, routed_model, entry = gemini_call.route(cfg, task)
                self.assertEqual((routed_pool, routed_model, entry["thinking_level"]), (pool, model, "HIGH"))
                self.api = FakeAPI()
                result = gemini_call.call(task, prompt="hi")
                self.assertEqual((result["pool"], result["model"], result["thinking_level"]), (pool, model, "HIGH"))
                self.assertAlmostEqual(result["usd"], usd)
                for request in self.api.requests:
                    self.assertIn(f"/models/{model}:", request.full_url)
                body, = self.api.bodies("generateContent")
                self.assertEqual(body["generationConfig"]["thinkingConfig"], {"thinkingLevel": "HIGH"})

    def test_every_generate_request_sets_the_thinking_level(self):
        for task in TASKS:
            with self.subTest(task=task):
                self.api = FakeAPI()
                gemini_call.call(task, prompt="hi", max_output_tokens=1234)
                body, = self.api.bodies("generateContent")
                self.assertEqual(body["generationConfig"],
                                 {"maxOutputTokens": 1234, "thinkingConfig": {"thinkingLevel": "HIGH"}})
                self.assertNotIn("serviceTier", json.dumps([body] + self.api.bodies("countTokens")))
                self.assertEqual(self.entries()[-1]["thinking_level"], "HIGH")

    def test_unknown_task_is_refused_before_anything_is_sent(self):
        for task in ("gemini-4-carbon", "review", "nope"):
            with self.subTest(task=task):
                code, _, err = self.cli(task=task)
                self.assertEqual(code, gemini_call.EXIT_TASK)
                self.assertIn("unknown task", err)
        self.refused(gemini_call.EXIT_TASK, "nope", prompt="hi")
        # --model and --pool are gone: the task names both.
        self.assertEqual(self.run_cli("--model", "gemini-4-carbon", "--pool", "review", "--prompt-file", "prompt.md")[0], 2)
        cfg = gemini_call.load_config()
        cfg["tasks"]["code-read"]["model"] = "gemini-3.8-flash"  # a model the owner did not allow
        with mock.patch.object(gemini_call, "load_config", return_value=cfg):
            self.assertEqual(self.cli()[0], gemini_call.EXIT_CONFIG)
        self.assertEqual(self.api.requests, [])

    def test_no_key_is_refused_without_printing_the_environment(self):
        del os.environ[gemini_call.KEY_ENV]
        code, out, err = self.cli("--file", "notes.md")
        self.assertEqual(code, gemini_call.EXIT_NO_KEY)
        self.assertIn("GEMINI_API_KEY is not set", err)
        self.assertNotIn(os.environ["GIT_CONFIG_GLOBAL"], out + err)
        self.assertEqual(self.api.requests, [])
        self.assertFalse(self.ledger.exists())

    def test_denied_paths_are_refused_even_when_allowed_as_ignored(self):
        denied = ["work/loop-memory/tastelab/x.png", "work/loop-memory/notes.txt", "WORK/Loop-Memory/notes.txt",
                  "data.db", "cache.sqlite3", "cache.sqlite3-wal", "journal-shm", ".env", ".env.local", "server.key",
                  "cert.pem", "aws-credentials.txt", "my_SECRET.md", "secrets/plain.txt", ".git/config",
                  "../outside.txt", str(self.repo / "notes.md"), "missing.md", "blob.bin", "."]
        for path in denied:
            with self.subTest(path=path):
                code, _, err = self.cli("--file", path, "--allow-ignored", path)
                self.assertEqual(code, gemini_call.EXIT_DENIED, err)
                code, _, err = self.run_cli("--task", "code-read", "--prompt-file", path, "--allow-ignored", path)
                self.assertEqual(code, gemini_call.EXIT_DENIED, err)
        self.assertEqual(self.api.requests, [])

    def test_ignored_files_need_their_exact_path(self):
        code, _, err = self.cli("--file", "ignored.txt", "--dry-run")
        self.assertEqual(code, gemini_call.EXIT_IGNORED, err)
        self.assertIn("--allow-ignored ignored.txt", err)
        # A folder does not allow the files in it, and the prompt file follows the same rule.
        self.assertEqual(self.cli("--file", "ignored-dir/a.txt", "--allow-ignored", "ignored-dir", "--dry-run")[0],
                         gemini_call.EXIT_IGNORED)
        self.assertEqual(self.run_cli("--task", "code-read", "--prompt-file", "ignored.txt", "--dry-run")[0],
                         gemini_call.EXIT_IGNORED)
        code, out, err = self.cli("--file", "ignored-dir/a.txt", "--allow-ignored", "ignored-dir/a.txt", "--dry-run")
        self.assertEqual(code, 0, err)
        self.assertIn("would send ignored-dir/a.txt", out)
        self.assertEqual(self.api.requests, [])

    def test_over_the_pools_budget_is_refused_after_counting(self):
        self.ledger.parent.mkdir(parents=True)
        self.ledger.write_text(json.dumps({"pool": "review", "gbp": REVIEW - 0.1}) + "\n"
                               + json.dumps({"pool": "solver", "gbp": 1.0}) + "\n", encoding="utf-8")
        code, _, err = self.cli("--file", "notes.md")
        self.assertEqual(code, gemini_call.EXIT_POOL, err)
        self.assertEqual(self.api.methods(), ["countTokens"])
        self.assertEqual(len(self.entries()), 2)
        # The thinking allowance alone (32768 tokens at gemini-4-neon's USD 15 per 1M) exceeds the GBP 0.10 left.
        self.assertEqual(self.cli("--max-output-tokens", "1")[0], gemini_call.EXIT_POOL)
        self.assertEqual(self.cli(task="solver-assist")[0], 0)
        self.ledger.write_text("not json\n", encoding="utf-8")
        self.api = FakeAPI()
        self.assertEqual(self.cli()[0], gemini_call.EXIT_CONFIG)
        self.assertEqual(self.api.requests, [])

    def test_over_the_hard_cap_is_refused_after_counting(self):
        self.refused(gemini_call.EXIT_CAP, "code-read", prompt="hi", hard_cap_gbp=0.10)
        self.assertEqual(self.api.methods(), ["countTokens"])
        self.assertEqual(self.cli("--hard-cap-gbp", "0.10")[0], gemini_call.EXIT_CAP)
        self.assertEqual(self.cli("--hard-cap-gbp", "nan")[0], gemini_call.EXIT_CAP)
        self.assertEqual(self.entries(), [])
        result = gemini_call.call("code-read", prompt="hi", hard_cap_gbp=1.5)  # a worst case of about GBP 1.12
        self.assertLess(result["gbp"], result["worst_case_gbp"])
        self.assertLessEqual(result["worst_case_gbp"], 1.5)

    def test_the_ledger_records_billed_usage_with_thinking_tokens(self):
        code, out, err = self.cli("--file", "notes.md", "--file", "pic.png")
        self.assertEqual((code, out), (0, "the answer\n"), err)
        entry, = self.entries()
        self.assertEqual(entry["tokens"], {k: v for k, v in USAGE.items() if k != "serviceTier"})
        self.assertAlmostEqual(entry["usd"], NEON_USD)
        self.assertAlmostEqual(entry["gbp"], NEON_USD * 71 / 94)
        self.assertEqual((entry["time"], entry["price_day"]), ("2026-11-30T12:00:00+00:00", "2026-11-30"))
        self.assertEqual((entry["task"], entry["pool"], entry["model"], entry["thinking_level"], entry["service_tier"]),
                         ("code-read", "review", "gemini-4-neon", "HIGH", "standard"))
        self.assertEqual(entry["files"], ["prompt.md", "notes.md", "pic.png"])
        self.assertEqual(entry["outcome"], "ok")
        text = self.ledger.read_text(encoding="utf-8")
        for content in ("hello from the notes", "Review the notes", base64.b64encode(PNG).decode("ascii"), KEY):
            self.assertNotIn(content, text)
        # Thinking tokens bill as output whether only their own count or only the total reports them.
        self.api = FakeAPI(usage={"promptTokenCount": 1000, "candidatesTokenCount": 200, "thoughtsTokenCount": 300})
        thinking = gemini_call.call("code-read", prompt="hi")
        self.assertAlmostEqual(thinking["usd"], (1000 * 3.0 + 500 * 15.0) / 1e6)
        self.api = FakeAPI(usage={"promptTokenCount": 1000, "candidatesTokenCount": 200, "totalTokenCount": 1700})
        result = gemini_call.call("code-read", prompt="hi")
        self.assertAlmostEqual(result["usd"], (1000 * 3.0 + 700 * 15.0) / 1e6)
        spent = entry["gbp"] + thinking["gbp"] + result["gbp"]
        self.assertAlmostEqual(gemini_call.pool_spent("review"), spent)
        self.assertAlmostEqual(result["pool_left_gbp"], REVIEW - spent)

    def test_unusual_answers_are_recorded_conservatively(self):
        self.api = FakeAPI(usage={**USAGE, "thoughtsTokenCount": 200000, "totalTokenCount": 201500,
                                  "serviceTier": "priority"})
        code, _, err = self.cli()
        self.assertEqual(code, 0, err)
        self.assertIn("service tier priority", err)
        self.assertIn("exceeds the worst case", err)
        self.assertGreater(self.entries()[-1]["gbp"], self.entries()[-1]["worst_case_gbp"])
        self.api = FakeAPI(answer={"promptFeedback": {"blockReason": "SAFETY"}})  # no usage block
        result = gemini_call.call("code-read", prompt="hi")
        self.assertEqual((result["text"], result["finish_reason"]), ("", "SAFETY"))
        self.assertEqual(self.entries()[-1]["outcome"], "usage missing; worst case recorded")
        self.assertAlmostEqual(result["gbp"], result["worst_case_gbp"])

    # Cached input: the long-decode page says input that hits the implicit cache costs 5% of the standard input price.

    def test_cached_input_bills_at_the_configured_fraction(self):
        usage = {"promptTokenCount": 1000, "cachedContentTokenCount": 400, "toolUsePromptTokenCount": 50,
                 "candidatesTokenCount": 200, "thoughtsTokenCount": 300, "totalTokenCount": 1550}
        self.api = FakeAPI(usage=usage)
        result = gemini_call.call("code-read", prompt="hi")  # gemini-4-neon: USD 3 per 1M in, 15 out
        # 600 uncached prompt and 50 tool-use prompt tokens at the full input price, the 400 cached ones at 5% of it.
        expected = ((600 + 50) * 3.0 + 400 * CACHED * 3.0 + 500 * 15.0) / 1e6
        self.assertAlmostEqual(result["usd"], expected)
        entry, = self.entries()
        self.assertAlmostEqual(entry["usd"], expected)
        self.assertAlmostEqual(entry["gbp"], expected * 71 / 94)
        self.assertEqual(entry["usd_per_1m"]["input"], 3.0)
        self.assertAlmostEqual(entry["usd_per_1m"]["cached_input"], 3.0 * CACHED)
        # The pre-call worst case still prices all input at the full price: the 1000 counted tokens for each of the
        # two requests that the default limit allows, plus the first request's output that the second one resends.
        self.assertAlmostEqual(entry["worst_case_gbp"],
                               ((2 * 1000 + 32768) * 3.0 + (gemini_call.DEFAULT_MAX_OUTPUT + 32768) * 15.0)
                               / 1e6 * 71 / 94)
        cfg = gemini_call.load_config()
        with mock.patch.object(gemini_call, "load_config", return_value=cfg):
            # The fraction comes from the config: at 1, cached input bills at the full price.
            cfg["cached_input_fraction"] = 1
            self.api = FakeAPI(usage=usage)
            self.assertAlmostEqual(gemini_call.call("code-read", prompt="hi")["usd"], (1050 * 3.0 + 500 * 15.0) / 1e6)
            # A fraction that is not a number from 0 to 1 is a config problem, found before anything is sent.
            self.api = FakeAPI()
            for bad in (-0.05, 1.5, "0.05", None, float("nan"), True):
                with self.subTest(fraction=bad):
                    cfg["cached_input_fraction"] = bad
                    self.refused(gemini_call.EXIT_CONFIG, "code-read", prompt="hi")
                    self.refused(gemini_call.EXIT_CONFIG, "code-read", prompt="hi", dry_run=True)
            self.assertEqual(self.api.requests, [])

    def test_a_cached_count_above_the_prompt_count_bills_nothing_negative(self):
        # Prompt less cached plus tool use, (100 - 10000 + 50) tokens at the full input price, would make the whole
        # request's cost negative. No uncached prompt tokens are left instead; the 50 tool-use prompt tokens bill at
        # the full input price and the 10000 cached ones at 5% of it.
        usage = {"promptTokenCount": 100, "cachedContentTokenCount": 10000, "toolUsePromptTokenCount": 50,
                 "candidatesTokenCount": 20, "thoughtsTokenCount": 30, "totalTokenCount": 200}
        self.api = FakeAPI(usage=usage)
        result = gemini_call.call("code-read", prompt="hi")
        expected = (50 * 3.0 + 10000 * CACHED * 3.0 + 50 * 15.0) / 1e6
        self.assertAlmostEqual(result["usd"], expected)
        entry, = self.entries()
        self.assertEqual(entry["outcome"], "ok")
        self.assertGreater(entry["gbp"], 0)
        self.assertAlmostEqual(entry["usd"], expected)
        self.assertAlmostEqual(gemini_call.pool_spent("review"), expected * 71 / 94)

    def test_the_key_travels_only_in_the_header(self):
        code, out, err = self.cli("--file", "notes.md", "--file", "pic.png")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.api.methods(), ["countTokens", "generateContent"])
        for request in self.api.requests:
            self.assertNotIn(KEY, request.full_url)
            self.assertNotIn("key=", request.full_url)
            self.assertEqual(request.get_header("X-goog-api-key"), KEY)
            self.assertNotIn(KEY.encode(), request.data)
        self.assertNotIn(KEY, out + err + self.ledger.read_text(encoding="utf-8"))
        contents = self.api.bodies("generateContent")[0]["contents"]
        self.assertEqual(self.api.bodies("countTokens"), [{"contents": contents}])
        self.assertEqual(contents, [{"role": "user", "parts": [
            {"text": "--- file: notes.md ---"}, {"text": "# Notes\nhello from the notes\n"},
            {"text": "--- file: pic.png ---"},
            {"inlineData": {"mimeType": "image/png", "data": base64.b64encode(PNG).decode("ascii")}},
            {"text": "Review the notes.\n"}]}])

    def test_the_key_is_scrubbed_from_errors(self):
        echo = json.dumps({"error": {"message": f"API key {KEY} not valid"}}).encode("utf-8")
        for attempt in ("cli", "call"):
            self.api = FakeAPI(error=urllib.error.HTTPError("https://x", 400, "Bad Request", {}, io.BytesIO(echo)))
            if attempt == "cli":
                code, out, err = self.cli()
                self.assertEqual(code, gemini_call.EXIT_API)
                self.assertIn("[redacted]", err)
                self.assertNotIn(KEY, out + err)
            else:
                exc = self.refused(gemini_call.EXIT_API, "code-read", prompt="hi")
                self.assertNotIn(KEY, "".join(traceback.format_exception(exc)) + repr(exc))
                self.assertIsNone(exc.__context__)
        self.assertFalse(self.ledger.exists())  # an error answer is not billed
        # No readable answer: the request may have been billed, so the ledger takes its worst case.
        self.api = FakeAPI(error=TimeoutError(f"timed out with key {KEY}"))
        code, out, err = self.cli()
        self.assertEqual(code, gemini_call.EXIT_API)
        self.assertNotIn(KEY, out + err + self.ledger.read_text(encoding="utf-8"))
        entry, = self.entries()
        self.assertEqual(entry["outcome"], "no readable answer; worst case recorded")
        self.assertAlmostEqual(entry["gbp"], entry["worst_case_gbp"])

    def test_a_dry_run_sends_nothing_and_needs_no_key(self):
        del os.environ[gemini_call.KEY_ENV]
        code, out, err = self.cli("--file", "notes.md", "--file", "pic.png", "--dry-run")
        self.assertEqual(code, 0, err)
        for line in ("dry run, nothing sent", "would send prompt.md", "would send notes.md", "would send pic.png",
                     "worst case GBP"):
            self.assertIn(line, out)
        result = gemini_call.call("code-read", prompt="hi", dry_run=True)
        # All input at gemini-4-neon's full USD 3 per 1M; the default output limit (thinking and answer) plus the
        # 32768-token thinking allowance at its USD 15 per 1M.
        self.assertAlmostEqual(result["worst_case_usd"], (result["input_bound_tokens"] * 3.0
                                                          + (gemini_call.DEFAULT_MAX_OUTPUT + 32768) * 15.0) / 1e6)
        self.assertEqual(self.api.requests, [])
        self.assertFalse(self.ledger.exists())

    def test_bad_arguments_are_refused(self):
        self.assertEqual(self.cli("--max-output-tokens", "0")[0], gemini_call.EXIT_USAGE)
        self.assertEqual(self.run_cli("--prompt-file", "prompt.md")[0], 2)
        self.assertEqual(self.run_cli("--task", "code-read")[0], 2)
        self.refused(gemini_call.EXIT_USAGE, "code-read")
        self.refused(gemini_call.EXIT_USAGE, "code-read", prompt="hi", prompt_file="prompt.md")
        self.assertEqual(self.api.requests, [])

    def test_an_answer_cut_off_at_the_limit_exits_11_and_is_still_written(self):
        self.api.answer = {"candidates": [{"content": {"parts": [{"text": "par"}]}, "finishReason": "MAX_TOKENS"}],
                           "usageMetadata": USAGE}
        out = self.repo / "answer.md"
        code, _, err = self.cli("--out", str(out))
        self.assertEqual(code, gemini_call.EXIT_CUT_OFF)
        self.assertIn("cut off", err)
        self.assertEqual(out.read_text(encoding="utf-8"), "par")
        self.assertEqual([e["outcome"] for e in self.entries()], ["ok"])
        self.assertEqual(self.api.bodies("generateContent")[0]["generationConfig"]["maxOutputTokens"],
                         gemini_call.DEFAULT_MAX_OUTPUT)

    @staticmethod
    def hop(text: str, finish: str, token: str | None = None) -> dict:
        candidate = {"content": {"parts": [{"text": "thinking", "thought": True}, {"text": text}]},
                     "finishReason": finish}
        if token:
            candidate["continuationToken"] = token
        return {"candidates": [candidate], "usageMetadata": USAGE}

    def test_the_worst_case_counts_the_output_each_later_hop_resends(self):
        self.assertEqual(gemini_call.hop_input_bound(1000, 32768), 1000)
        self.assertEqual(gemini_call.hop_input_bound(1000, 65536), 2 * 1000 + 32768)
        self.assertEqual(gemini_call.hop_input_bound(1000, 98304), 3 * 1000 + 32768 * 3)
        # On 30 November 2026 a third hop's prompt count was the first hop's plus two hops of output.
        self.assertGreaterEqual(gemini_call.hop_input_bound(36195, 98304), 36195 + 68963 + 101731)

    def test_a_continued_answer_resends_the_same_request_with_its_token(self):
        self.api.answer = [self.hop("", "CONTINUATION", "tok-1"), self.hop("the review", "STOP")]
        result = gemini_call.call("code-read", prompt="hi")
        first, second = self.api.bodies("generateContent")
        self.assertNotIn("continuationToken", first)
        self.assertEqual(second.pop("continuationToken"), "tok-1")
        self.assertEqual(second, first)  # the same contents and generationConfig, no partial output
        self.assertEqual((result["text"], result["finish_reason"], result["hops"]), ("the review", "STOP", 2))
        self.assertEqual(result["tokens"]["thoughtsTokenCount"], 2 * USAGE["thoughtsTokenCount"])
        entries = self.entries()
        self.assertEqual([e["hop"] for e in entries], [1, 2])
        self.assertAlmostEqual(sum(e["gbp"] for e in entries), result["gbp"])
        self.assertAlmostEqual(gemini_call.pool_spent("review"), result["gbp"])

    def test_a_call_stops_at_its_hop_limit_and_exits_11(self):
        self.api.answer = [self.hop("a", "CONTINUATION", "tok-1"), self.hop("b", "CONTINUATION", "tok-2")]
        code, _, err = self.cli("--max-output-tokens", "32768")
        self.assertEqual(code, gemini_call.EXIT_CUT_OFF)
        self.assertIn("cut off", err)
        self.assertEqual(len(self.api.bodies("generateContent")), 1)
        # A CONTINUATION without a token ends the call too.
        self.api.answer = [self.hop("a", "CONTINUATION")]
        self.assertEqual(gemini_call.call("code-read", prompt="hi")["hops"], 1)

    def test_a_fallback_line_records_no_negative_amount_and_no_tier(self):
        # The first request costs more than the call's whole worst case (thinking far past the allowance), at a
        # Priority tier, and asks for a second; that one has no usage block, or no readable answer at all. Its line
        # records the worst case less what the first cost, which is nothing here, and no tier.
        first = {"candidates": [{"content": {"parts": [{"text": "a"}]}, "finishReason": "CONTINUATION",
                                 "continuationToken": "tok-1"}],
                 "usageMetadata": {**USAGE, "thoughtsTokenCount": 200000, "totalTokenCount": 201500,
                                   "serviceTier": "priority"}}
        no_usage = {"candidates": [{"content": {"parts": [{"text": "b"}]}, "finishReason": "STOP"}]}
        for second in (no_usage, TimeoutError("timed out")):
            with self.subTest(second=type(second).__name__):
                self.api = FakeAPI(answer=[first, second])
                before = len(self.entries())
                with contextlib.redirect_stderr(io.StringIO()):  # the tier and over-the-worst-case warnings
                    if isinstance(second, BaseException):
                        self.refused(gemini_call.EXIT_API, "code-read", prompt="hi")
                    else:
                        self.assertEqual(gemini_call.call("code-read", prompt="hi")["hops"], 2)
                one, two = self.entries()[before:]
                self.assertGreater(one["gbp"], one["worst_case_gbp"])
                self.assertEqual((one["hop"], one["service_tier"]), (1, "priority"))
                self.assertEqual((two["hop"], two["tokens"], two["service_tier"], two["usd"], two["gbp"]),
                                 (2, None, None, 0.0, 0.0))
        self.assertAlmostEqual(gemini_call.pool_spent("review"), sum(e["gbp"] for e in self.entries()))

    def test_every_worktree_shares_the_main_checkouts_ledger(self):
        base = Path(self.enterContext(tempfile.TemporaryDirectory(ignore_cleanup_errors=True))).resolve()
        main = base / "main"
        (main / ".git" / "worktrees" / "wt").mkdir(parents=True)
        tree = main / ".claude" / "worktrees" / "wt"
        tree.mkdir(parents=True)
        (tree / ".git").write_text(f"gitdir: {(main / '.git' / 'worktrees' / 'wt').as_posix()}\n", encoding="utf-8")
        self.assertEqual(gemini_call.main_checkout(tree), main)
        self.assertEqual(gemini_call.main_checkout(main), main)
        relative = base / "rel"
        relative.mkdir()
        (relative / ".git").write_text("gitdir: ../main/.git/worktrees/wt\n", encoding="utf-8")
        self.assertEqual(gemini_call.main_checkout(relative), main)
        odd = base / "odd"
        odd.mkdir()
        (odd / ".git").write_text(f"gitdir: {(main / '.git').as_posix()}\n", encoding="utf-8")
        self.assertEqual(gemini_call.main_checkout(odd), odd)
        self.assertEqual(gemini_call.LEDGER.parents[3], gemini_call.main_checkout(gemini_call.ROOT))
        # The reservations and the lock sit next to the ledger, so every worktree shares them too.
        self.assertEqual([p.name for p in (gemini_call.reservations_path(), gemini_call.lock_path())],
                         ["gemini-spend.reservations.jsonl", "gemini-spend.lock"])
        for sibling in (gemini_call.reservations_path(), gemini_call.lock_path()):
            self.assertEqual(sibling.parent, gemini_call.LEDGER.parent)

    # Reservations (finding 5 of the 30 November 2026 Gemini read: concurrent calls could overrun a pool together).

    def test_an_open_reservation_counts_against_the_pool_and_its_release_returns_it(self):
        # Another call, in another worktree or session, holds all but GBP 0.1 of the review pool.
        held = {"time": "2026-11-30T11:59:00+00:00", "task": "debug", "model": "gemini-4-carbon", "id": "other",
                "pid": 1, "event": "reserve", "pool": "review", "gbp": REVIEW - 0.1}
        path = gemini_call.reservations_path()
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps(held) + "\n", encoding="utf-8")
        self.assertAlmostEqual(gemini_call.pool_spent("review"), REVIEW - 0.1)
        self.assertEqual(gemini_call.pool_spent("solver"), 0)
        self.assertAlmostEqual(gemini_call.call("code-read", prompt="hi", dry_run=True)["pool_left_gbp"], 0.1)
        code, _, err = self.cli()
        self.assertEqual(code, gemini_call.EXIT_POOL, err)
        self.assertEqual(self.api.methods(), ["countTokens"])
        self.assertEqual(self.reservations(), [held])  # the refused call reserved nothing
        self.assertEqual(self.cli(task="solver-assist")[0], 0)  # another pool is not touched
        with path.open("a", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps({**held, "event": "release", "gbp": 0.1 - REVIEW}) + "\n")
        self.assertAlmostEqual(gemini_call.pool_spent("review"), 0)
        self.assertEqual(self.cli()[0], 0)

    def test_a_call_holds_its_worst_case_while_it_generates_then_releases_it(self):
        seen = []

        class Spy(FakeAPI):
            def __call__(spy, request, timeout=None):
                if spy.method(request) == "generateContent":
                    seen.append(gemini_call.pool_spent("review"))
                return super().__call__(request, timeout)

        self.api = Spy()
        result = gemini_call.call("code-read", prompt="hi")
        self.assertEqual(len(seen), 1)
        self.assertAlmostEqual(seen[0], result["worst_case_gbp"])  # reserved before the billed request went out
        reserve, release = self.reservations()
        self.assertEqual((reserve["event"], release["event"]), ("reserve", "release"))
        self.assertEqual(release["id"], reserve["id"])
        self.assertEqual((reserve["pool"], reserve["task"], reserve["model"]), ("review", "code-read", "gemini-4-neon"))
        self.assertAlmostEqual(reserve["gbp"], result["worst_case_gbp"])
        self.assertEqual(release["gbp"], -reserve["gbp"])
        self.assertAlmostEqual(gemini_call.pool_spent("review"), result["gbp"])
        # The ledger's lines keep their format.
        entry, = self.entries()
        self.assertEqual(set(entry), {"time", "task", "model", "pool", "thinking_level", "files", "price_day",
                                      "usd_per_1m", "counted_input_tokens", "max_output_tokens",
                                      "thinking_allowance_tokens", "worst_case_gbp", "hop", "outcome", "tokens",
                                      "service_tier", "usd", "gbp"})

    def test_a_refused_call_leaves_no_reservation(self):
        self.refused(gemini_call.EXIT_CAP, "code-read", prompt="hi", hard_cap_gbp=0.01)
        self.api = FakeAPI(count=None)  # countTokens without totalTokens
        self.refused(gemini_call.EXIT_API, "code-read", prompt="hi")
        del os.environ[gemini_call.KEY_ENV]
        self.refused(gemini_call.EXIT_NO_KEY, "code-read", prompt="hi")
        self.ledger.parent.mkdir(parents=True, exist_ok=True)
        self.ledger.write_text(json.dumps({"pool": "review", "gbp": REVIEW - 0.1}) + "\n", encoding="utf-8")
        os.environ[gemini_call.KEY_ENV] = KEY
        self.api = FakeAPI()
        self.refused(gemini_call.EXIT_POOL, "code-read", prompt="hi")
        self.assertEqual(self.reservations(), [])

    def test_a_failed_request_releases_its_reservation(self):
        refused = urllib.error.HTTPError("https://x", 500, "Server Error", {}, io.BytesIO(b"{}"))
        self.addCleanup(refused.close)
        for error in (refused,  # an error answer, not billed
                      TimeoutError("timed out")):  # maybe billed: the ledger takes its worst case
            with self.subTest(error=type(error).__name__):
                self.api = FakeAPI(error=error)
                self.refused(gemini_call.EXIT_API, "code-read", prompt="hi")
                reserve, release = self.reservations()[-2:]
                self.assertEqual((reserve["event"], release["event"], release["id"]), ("reserve", "release", reserve["id"]))
                self.assertEqual(release["gbp"], -reserve["gbp"])
        self.assertEqual(len(self.reservations()), 4)
        entry, = self.entries()
        self.assertEqual(entry["outcome"], "no readable answer; worst case recorded")
        self.assertAlmostEqual(gemini_call.pool_spent("review"), entry["gbp"])

    def test_a_call_that_ends_with_a_cost_unrecorded_keeps_its_reservation(self):
        class Interrupted(BaseException):
            pass

        unwritable = gemini_call.GeminiError(gemini_call.EXIT_CONFIG, "cannot write gemini-spend.jsonl")
        for case in ("interrupted", "ledger"):
            with self.subTest(case=case):
                err = io.StringIO()
                with contextlib.redirect_stderr(err):
                    if case == "interrupted":  # stopped while the billed request was out
                        self.api = FakeAPI(error=Interrupted())
                        with self.assertRaises(Interrupted):
                            gemini_call.call("code-read", prompt="hi")
                    else:
                        self.api = FakeAPI()
                        with mock.patch.object(gemini_call, "write_ledger", side_effect=unwritable):
                            self.refused(gemini_call.EXIT_CONFIG, "code-read", prompt="hi")
                reserve = self.reservations()[-1]
                self.assertEqual(reserve["event"], "reserve")
                self.assertIn(f"reservation {reserve['id']} stays open", err.getvalue())
        self.assertEqual(self.entries(), [])
        self.assertAlmostEqual(gemini_call.pool_spent("review"), sum(r["gbp"] for r in self.reservations()))

    def test_a_held_lock_refuses_the_call_before_anything_is_generated(self):
        with mock.patch.object(gemini_call, "LOCK_WAIT", 0.3):
            with gemini_call.ledger_lock():  # another handle: this process waits for it like any other
                code, _, err = self.cli()
            self.assertEqual(code, gemini_call.EXIT_CONFIG)
            self.assertIn("gemini-spend.lock stayed locked for 0.3 s; nothing was sent", err)
            self.assertEqual(self.api.requests, [])
            # Taken between countTokens and the reservation: refused before anything billed.
            stack = contextlib.ExitStack()

            class LockAfterCount(FakeAPI):
                def __call__(spy, request, timeout=None):
                    answer = super().__call__(request, timeout)
                    if spy.method(request) == "countTokens":
                        stack.enter_context(gemini_call.ledger_lock())
                    return answer

            self.api = LockAfterCount()
            with stack:
                code, _, err = self.cli()
            self.assertEqual(code, gemini_call.EXIT_CONFIG)
            self.assertIn("nothing was generated", err)
            self.assertEqual(self.api.methods(), ["countTokens"])
        self.assertEqual((self.reservations(), self.entries()), ([], []))
        self.api = FakeAPI()
        self.assertEqual(self.cli()[0], 0)

    def test_a_dead_holder_releases_the_lock(self):
        hold = ("import sys, time\nfrom pathlib import Path\nsys.path.insert(0, sys.argv[1])\nimport gemini_call\n"
                "gemini_call.LEDGER = Path(sys.argv[2])\nwith gemini_call.ledger_lock():\n"
                "    print('locked', flush=True)\n    time.sleep(120)\n")
        holder = subprocess.Popen([sys.executable, "-I", "-c", hold, str(ROOT / "tools" / "agents"), str(self.ledger)],
                                  stdout=subprocess.PIPE)
        try:
            self.assertEqual(holder.stdout.readline().strip(), b"locked")
            with mock.patch.object(gemini_call, "LOCK_WAIT", 0.3):
                self.assertEqual(self.cli()[0], gemini_call.EXIT_CONFIG)
        finally:
            holder.kill()
            holder.wait(timeout=60)
            holder.stdout.close()
        self.assertEqual(self.cli()[0], 0)  # the OS dropped the dead process's lock
        self.assertEqual([r["event"] for r in self.reservations()], ["reserve", "release"])

    # --out, the error text and stdout (findings 4 and 6).

    def test_out_is_checked_before_anything_is_sent(self):
        for out in (self.repo, self.repo / "notes.md" / "answer.md"):  # a directory; a file where a folder must be
            for dry in ((), ("--dry-run",)):
                with self.subTest(out=out.name, dry=dry):
                    code, _, err = self.cli("--out", str(out), *dry)
                    self.assertEqual(code, gemini_call.EXIT_USAGE, err)
                    self.assertIn("nothing was sent", err)
        self.assertEqual(self.api.requests, [])
        self.assertEqual((self.entries(), self.reservations()), ([], []))
        # A dry run creates no folder; a call creates it before it sends anything, and the answer lands in it.
        self.assertEqual(self.cli("--out", str(self.repo / "dry" / "answer.md"), "--dry-run")[0], 0)
        self.assertFalse((self.repo / "dry").exists())
        out = self.repo / "new" / "deeper" / "answer.md"
        self.assertEqual(self.cli("--out", str(out))[0], 0)
        self.assertEqual(out.read_text(encoding="utf-8"), "the answer")

    def test_out_is_opened_for_append_before_any_request(self):
        # A call creates the answer's file, empty, before its first request goes out.
        out = self.repo / "fresh" / "answer.md"
        seen = []

        class Spy(FakeAPI):
            def __call__(spy, request, timeout=None):
                seen.append((spy.method(request), out.read_bytes() if out.is_file() else None))
                return super().__call__(request, timeout)

        self.api = Spy()
        self.assertEqual(self.cli("--out", str(out))[0], 0)
        self.assertEqual(seen, [("countTokens", b""), ("generateContent", b"")])
        self.assertEqual(out.read_text(encoding="utf-8"), "the answer")
        # Opened for append, an existing file keeps what it holds when the call is refused later.
        kept = self.repo / "kept.md"
        kept.write_bytes(b"an earlier answer\n")
        del os.environ[gemini_call.KEY_ENV]
        self.assertEqual(self.cli("--out", str(kept))[0], gemini_call.EXIT_NO_KEY)
        self.assertEqual(kept.read_bytes(), b"an earlier answer\n")

    def test_an_out_path_that_cannot_be_opened_is_refused_before_any_request(self):
        read_only = self.repo / "read-only.md"
        read_only.write_bytes(b"kept\n")
        os.chmod(read_only, stat.S_IREAD)
        self.addCleanup(os.chmod, read_only, stat.S_IREAD | stat.S_IWRITE)
        for out, problem in ((read_only, "it cannot be opened for append"),
                             (self.repo / "notes.md" / "answer.md", "its folder cannot be created")):  # under a file
            with self.subTest(out=out.name):
                if out == read_only and os.access(out, os.W_OK):
                    self.skipTest("this user can write to a read-only file")
                code, _, err = self.cli("--out", str(out))
                self.assertEqual(code, gemini_call.EXIT_USAGE, err)
                self.assertIn(f"{problem} (", err)
                self.assertIn("nothing was sent", err)
        self.assertEqual(self.api.requests, [])
        self.assertEqual((self.entries(), self.reservations()), ([], []))
        self.assertEqual(read_only.read_bytes(), b"kept\n")

    def test_a_dry_run_creates_no_out_file_or_folder(self):
        for out in (self.repo / "answer.md", self.repo / "dry" / "deeper" / "answer.md"):
            with self.subTest(out=out.relative_to(self.repo).as_posix()):
                code, stdout, err = self.cli("--out", str(out), "--dry-run")
                self.assertEqual(code, 0, err)
                self.assertIn("dry run, nothing sent", stdout)
                self.assertFalse(out.exists())
        self.assertFalse((self.repo / "dry").exists())
        self.assertEqual(self.api.requests, [])

    def test_an_out_path_that_names_a_file_to_send_is_refused(self):
        # The answer would overwrite the input; a missing input would be created empty by the check and then sent.
        for argv in (("--prompt-file", "prompt.md", "--out", str(self.repo / "prompt.md")),
                     ("--prompt-file", "prompt.md", "--file", "notes.md", "--out", str(self.repo / "notes.md")),
                     ("--prompt-file", "missing.md", "--out", str(self.repo / "missing.md"))):
            with self.subTest(argv=argv[1::2]):
                code, _, err = self.run_cli("--task", "code-read", *argv)
                self.assertEqual(code, gemini_call.EXIT_USAGE, err)
                self.assertIn("it names a file to send; nothing was sent", err)
        self.assertFalse((self.repo / "missing.md").exists())
        # The same file under another name: a hard link to the prompt.
        alias = self.repo / "alias.md"
        try:
            os.link(self.repo / "prompt.md", alias)
        except OSError:
            self.skipTest("this file system has no hard links")
        code, _, err = self.cli("--out", str(alias))
        self.assertEqual(code, gemini_call.EXIT_USAGE, err)
        self.assertIn("it names a file to send; nothing was sent", err)
        self.assertEqual((self.repo / "prompt.md").read_bytes(), FILES["prompt.md"])
        self.assertEqual(self.api.requests, [])
        self.assertEqual((self.entries(), self.reservations()), ([], []))

    def test_a_link_at_out_that_was_there_before_the_call_is_never_removed(self):
        # A link whose target is missing: the append check creates the target through it, and a failed call must not
        # take the link for a file it created.
        link = self.repo / "link.md"
        try:
            os.symlink(self.repo / "target.md", link)
        except (OSError, NotImplementedError):
            self.skipTest("this user cannot create symbolic links")
        del os.environ[gemini_call.KEY_ENV]
        self.assertEqual(self.cli("--out", str(link))[0], gemini_call.EXIT_NO_KEY)
        self.assertTrue(os.path.islink(link))

    def test_a_call_that_ends_with_no_answer_leaves_no_empty_out_file(self):
        out = self.repo / "fresh" / "answer.md"
        error = urllib.error.HTTPError("https://x", 400, "Bad Request", {}, io.BytesIO(b"refused"))
        self.addCleanup(error.close)
        for name, extra, expected in (("a denied file", ("--file", "work/loop-memory/notes.md"), gemini_call.EXIT_DENIED),
                                      ("an API error", (), gemini_call.EXIT_API)):
            with self.subTest(name):
                if expected == gemini_call.EXIT_API:
                    self.api = FakeAPI(error=error)
                code, _, err = self.cli(*extra, "--out", str(out))
                self.assertEqual(code, expected, err)
                self.assertFalse(out.exists())
        # A file that was there before the call stays, even an empty one.
        out.write_bytes(b"")
        self.assertEqual(self.cli("--out", str(out))[0], gemini_call.EXIT_API)
        self.assertTrue(out.is_file())

    def test_an_out_path_that_cannot_be_checked_is_refused_before_any_request(self):
        # Before Python 3.14, Path.is_dir raised PermissionError for a folder without search permission.
        real_is_dir = Path.is_dir

        def is_dir(path, *args, **kwargs):
            if path.name == "answer.md":
                raise PermissionError(13, "Permission denied")
            return real_is_dir(path, *args, **kwargs)

        with mock.patch.object(Path, "is_dir", is_dir):
            for dry in ((), ("--dry-run",)):
                with self.subTest(dry=dry):
                    code, _, err = self.cli("--out", str(self.repo / "answer.md"), *dry)
                    self.assertEqual(code, gemini_call.EXIT_USAGE, err)
                    self.assertIn("it cannot be checked (Permission denied); nothing was sent", err)
        self.assertFalse((self.repo / "answer.md").exists())
        self.assertEqual(self.api.requests, [])

    def test_the_key_is_scrubbed_before_the_error_text_is_cut(self):
        # The key starts ten characters before the 2000-character cut, which would otherwise keep "test-key-9".
        body = ("x" * 1990 + KEY + "y" * 100).encode("utf-8")
        error = urllib.error.HTTPError("https://x", 400, "Bad Request", {}, io.BytesIO(body))
        self.addCleanup(error.close)
        self.api = FakeAPI(error=error)
        code, out, err = self.cli()
        self.assertEqual(code, gemini_call.EXIT_API)
        self.assertNotIn(KEY[:6], out + err)
        self.assertIn("x[redacted]", err)
        self.assertNotIn("y", err.split("[redacted]", 1)[1])  # still cut at 2000 characters

    def test_the_answer_reaches_stdout_as_utf8_bytes(self):
        answer = "→ ≤ — φ 中文"  # cp1252, the code page a redirected stdout gets under python -I, has none of these
        self.api.answer = {"candidates": [{"content": {"parts": [{"text": answer}]}, "finishReason": "STOP"}],
                           "usageMetadata": USAGE}
        raw = io.BytesIO()
        stdout = io.TextIOWrapper(raw, encoding="cp1252")
        with mock.patch.object(sys, "stdout", stdout), contextlib.redirect_stderr(io.StringIO()):
            code = gemini_call.main(["--task", "code-read", "--prompt-file", "prompt.md"])
            stdout.flush()
            written = raw.getvalue()
        self.assertEqual(code, 0)
        self.assertEqual(written, (answer + "\n").encode("utf-8"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
