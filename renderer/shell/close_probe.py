"""Measure how the product shell closes (D02-CU-01): the window's answers and the process's exit after a close.

  python -B renderer/shell/close_probe.py --out NEW_FOLDER [--build DIR] [--state ID] [--no-events]
                                          [--hidden-within S] [--exit-within S] [--open-within S]

It starts the newest product build (or --build) the way watch_d02.py starts a watched window (the frame, Jumble on,
sample mode and D02 on) on the named state's session fixture under work/build/d02-fixtures/ (default wj-ia-300),
never on top and never taking the foreground. It waits until the session is open, which is when the host has started
the language runtime (a child process of the shell) and the window answers again, lets it settle, and then posts
WM_CLOSE to the window: what Alt+F4 and the close button send. From then on it samples the window every 100 ms:
whether it is still shown, and whether it answers a WM_NULL within 500 ms (SendMessageTimeout, SMTO_ABORTIFHUNG).

A pass: the window leaves the screen within --hidden-within seconds of the close (default 2) and never stops
answering while it is shown; the shell's process exits within --exit-within seconds (default 1800); the launch ends
with 0; and with the event log (the default) the run row says the session's correctness control passed.
--no-events starts the shell without M600_EVENTS_DIR: it then has no event log and runs no control at the close.

It writes close-probe.json in the run folder and prints `M600_CLOSE_PROBE_PASS` or `M600_CLOSE_PROBE_FAIL` with the
close's times. A run opens a window on the GPU (machine mark W): never during a quiet-machine hold. Exit 0 on a pass,
1 on a failure, 2 for a usage error.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import json
import subprocess
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import launch  # noqa: E402

ROOT = HERE.parents[1]
FIXTURES = ROOT / "work" / "build" / "d02-fixtures"
RECORD = "close-probe.json"
FORMAT = "magic600-close-probe-v1"
RUNTIME_EXE = "c600-runtime.exe"
SAMPLE_S = 0.1
ANSWER_MS = 500
SETTLE_S = 5.0
FOREGROUND_AFTER_S = 5.0
WM_CLOSE, WM_NULL = 0x0010, 0x0000
CLASS = "Engine"  # of every window that Godot opens; a tip or a dialog of Windows in the same process is none


def launch_arguments(out: Path, build: Path | None, state: str) -> list[str]:
    """launch.py's arguments: a watched start (watch_d02.launch_arguments without the data reload) on the fixture."""
    arguments = ["--out", str(out), "--frame", "--puzzle", "jumble-on", "--sample", "--d02", "--d02-state", state,
                 "--d02-fixture", str(FIXTURES / state)]
    return arguments + (["--build", str(build)] if build else [])


def summarise(samples: list[dict]) -> dict:
    """The close's times from the samples after WM_CLOSE: each {t, window, shown, answered}, t in seconds since the
    close. `hidden_s` is the first sample with the window gone or not shown (None while it stays); `unanswered_s` is
    the longest run of shown samples that did not answer, measured from the first such sample to the next sample."""
    hidden = next((s["t"] for s in samples if not (s["window"] and s["shown"])), None)
    longest, began = 0.0, None
    for index, sample in enumerate(samples):
        if sample["window"] and sample["shown"] and not sample["answered"]:
            began = sample["t"] if began is None else began
            end = samples[index + 1]["t"] if index + 1 < len(samples) else sample["t"]
            longest = max(longest, end - began)
        else:
            began = None
    return {"hidden_s": hidden, "unanswered_s": round(longest, 3), "samples": len(samples)}


def verdict(summary: dict, exit_s: float | None, code: int | None, run_row: dict | None, events: bool,
            hidden_within: float, exit_within: float) -> list[str]:
    """The probe's problems: an empty list is a pass."""
    problems = []
    if summary["hidden_s"] is None or summary["hidden_s"] > hidden_within:
        problems.append(f"the window stayed on screen {summary['hidden_s']} s after the close (limit {hidden_within} s)")
    if summary["unanswered_s"] > 1.0:
        problems.append(f"the shown window did not answer for {summary['unanswered_s']} s after the close")
    if exit_s is None or exit_s > exit_within:
        problems.append(f"the shell's process did not exit within {exit_within} s of the close ({exit_s})")
    if code != 0:
        problems.append(f"the launch ended with {code}")
    if events:
        if not isinstance(run_row, dict):
            problems.append("the event log has no run row")
        elif run_row.get("correctness") != "pass" or run_row.get("correctness_control") in (None, "none"):
            problems.append(f"the run row's correctness is {run_row.get('correctness')} "
                            f"({run_row.get('correctness_control')})")
    return problems


def run_row(events: Path) -> dict | None:
    if not events.is_file():
        return None
    rows = [json.loads(line) for line in events.read_text(encoding="utf-8").splitlines() if line.strip()]
    return next((row for row in reversed(rows) if row.get("t") == "run"), None)


class Windows:
    """The shell's window, its answers and its child processes, through user32 and kernel32 (Windows only)."""

    def __init__(self):
        import ctypes
        from ctypes import wintypes
        self.ctypes, self.wintypes = ctypes, wintypes
        user32 = self.user32 = ctypes.WinDLL("user32")
        kernel32 = self.kernel32 = ctypes.WinDLL("kernel32")
        self.callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        user32.EnumWindows.argtypes = (self.callback, wintypes.LPARAM)
        user32.GetWindowThreadProcessId.argtypes = (wintypes.HWND, ctypes.POINTER(wintypes.DWORD))
        user32.IsWindowVisible.argtypes = (wintypes.HWND,)
        user32.IsWindow.argtypes = (wintypes.HWND,)
        user32.GetClassNameW.argtypes = (wintypes.HWND, wintypes.LPWSTR, ctypes.c_int)
        user32.PostMessageW.argtypes = (wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)
        user32.SendMessageTimeoutW.argtypes = (wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM,
                                               wintypes.UINT, wintypes.UINT, ctypes.POINTER(ctypes.c_size_t))
        user32.SendMessageTimeoutW.restype = ctypes.c_size_t
        user32.GetForegroundWindow.restype = wintypes.HWND
        kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE

        class Entry(ctypes.Structure):
            _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
                        ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD),
                        ("cntThreads", wintypes.DWORD), ("th32ParentProcessID", wintypes.DWORD),
                        ("pcPriClassBase", ctypes.c_long), ("dwFlags", wintypes.DWORD),
                        ("szExeFile", wintypes.WCHAR * 260)]
        self.Entry = Entry
        kernel32.Process32FirstW.argtypes = (wintypes.HANDLE, ctypes.POINTER(Entry))
        kernel32.Process32NextW.argtypes = (wintypes.HANDLE, ctypes.POINTER(Entry))
        kernel32.CloseHandle.argtypes = (wintypes.HANDLE,)

    def foreground(self) -> int:
        return int(self.user32.GetForegroundWindow() or 0)

    def windows_of(self, pid: int) -> list[int]:
        found = []

        def visit(window, _):
            owner = self.wintypes.DWORD()
            self.user32.GetWindowThreadProcessId(window, self.ctypes.byref(owner))
            name = self.ctypes.create_unicode_buffer(16)
            if owner.value == pid and self.user32.IsWindowVisible(window) and self.user32.GetClassNameW(window, name, 16) and name.value == CLASS:
                found.append(int(window))
            return True

        self.user32.EnumWindows(self.callback(visit), 0)
        return found

    def children(self, pid: int) -> list[str]:
        """The executable names of the processes whose parent is `pid`."""
        snapshot = self.kernel32.CreateToolhelp32Snapshot(0x2, 0)  # TH32CS_SNAPPROCESS
        if not snapshot or snapshot == self.wintypes.HANDLE(-1).value:
            return []
        names = []
        try:
            entry = self.Entry()
            entry.dwSize = self.ctypes.sizeof(self.Entry)
            more = self.kernel32.Process32FirstW(snapshot, self.ctypes.byref(entry))
            while more:
                if entry.th32ParentProcessID == pid:
                    names.append(entry.szExeFile)
                more = self.kernel32.Process32NextW(snapshot, self.ctypes.byref(entry))
        finally:
            self.kernel32.CloseHandle(snapshot)
        return names

    def sample(self, window: int) -> dict:
        alive = bool(self.user32.IsWindow(window))
        shown = alive and bool(self.user32.IsWindowVisible(window))
        result = self.ctypes.c_size_t()
        answered = alive and bool(self.user32.SendMessageTimeoutW(window, WM_NULL, 0, 0, 0x2, ANSWER_MS,
                                                                    self.ctypes.byref(result)))
        return {"window": alive, "shown": shown, "answered": answered}

    def close(self, window: int) -> bool:
        return bool(self.user32.PostMessageW(window, WM_CLOSE, 0, 0))


def probe(out: Path, build: Path | None, state: str, events: bool, hidden_within: float, exit_within: float,
          open_within: float, windows=None, launcher=launch.main, clock=time.monotonic,
          sleep=time.sleep) -> tuple[int, dict]:
    if not (FIXTURES / state / "fixture.json").is_file():
        raise ValueError(f"no session fixture of {state} under {FIXTURES} (renderer/shell/build_d02_fixtures.py)")
    windows = windows or Windows()
    started: dict = {}
    lines: list[str] = []

    def popen(arguments, cwd, env, **options):
        if not events:
            env = {key: value for key, value in env.items() if key != "M600_EVENTS_DIR"}
        process = subprocess.Popen(arguments, cwd=cwd, env=env, **options)
        started["process"], started["at"] = process, clock()
        return process

    result: dict = {}
    before = windows.foreground()
    thread = threading.Thread(target=lambda: result.update(code=launcher(launch_arguments(out, build, state),
                                                                         popen=popen, out_stream=lines.append)),
                              daemon=True)
    thread.start()
    while "at" not in started and thread.is_alive():
        sleep(0.1)
    record: dict = {"format": FORMAT, "state": state, "events": events}
    problems: list[str] = []
    if "process" not in started:
        thread.join(30)
        problems.append(f"the shell did not start: {' | '.join(lines[-3:])}")
        return 1, {**record, "problems": problems}
    process = started["process"]
    window, opened, answering, seen, held = 0, None, None, False, False
    # The open: the runtime starts after the host opened the session; the window then answers again.
    while clock() - started["at"] < open_within and process.poll() is None:
        shown = windows.windows_of(process.pid)
        window = shown[0] if shown else 0
        # The owner may switch windows meanwhile, and Godot may activate its new window for a moment before the shell
        # hands the foreground back (launch.py): only the shell's window still in front FOREGROUND_AFTER_S after the
        # start, or when the session has opened, is a fault (d02_run.py's rule).
        front = bool(shown) and windows.foreground() in shown
        seen = seen or front
        if front and clock() - started["at"] >= FOREGROUND_AFTER_S:
            held = True
        if opened is None and RUNTIME_EXE in windows.children(process.pid):
            opened = clock() - started["at"]
        if opened is not None and window and windows.sample(window)["answered"]:
            answering = clock() if answering is None else answering
            if clock() - answering >= SETTLE_S:
                break
        else:
            answering = None
        sleep(0.25)
    record["open_s"] = round(opened, 3) if opened is not None else None
    record["foreground_kept"] = windows.foreground() == before
    record["foreground_seen"] = seen
    record["foreground_taken"] = held or (bool(window) and windows.foreground() == window)
    if opened is None or not window or answering is None:
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
        thread.join(30)
        problems.append(f"the session did not open and settle within {open_within} s")
        return 1, {**record, "problems": problems}
    closed = clock()
    record["posted"] = windows.close(window)
    samples, exited = [], None
    while clock() - closed < exit_within:
        if process.poll() is not None:
            exited = clock() - closed
            break
        samples.append({"t": round(clock() - closed, 3), **windows.sample(window)})
        sleep(SAMPLE_S)
    if exited is None:
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
    thread.join(60)
    summary = summarise(samples)
    row = run_row(out / "events.jsonl") if events else None
    record.update(summary)
    record.update({"exit_s": round(exited, 3) if exited is not None else None, "launch_code": result.get("code"),
                   "correctness": (row or {}).get("correctness"),
                   "correctness_control": (row or {}).get("correctness_control")})
    problems += verdict(summary, exited, result.get("code"), row, events, hidden_within, exit_within)
    if record["foreground_taken"]:
        problems.append("the shell's window took the foreground while the session opened")
    record["problems"] = problems
    if out.is_dir():
        (out / RECORD).write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8", newline="\n")
    return (0 if not problems else 1), record


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, required=True, help="the run folder, which must not exist yet")
    parser.add_argument("--build", type=Path, help="the product build (default: the newest)")
    parser.add_argument("--state", default="wj-ia-300", help="the session fixture's state (default wj-ia-300)")
    parser.add_argument("--no-events", action="store_true", help="start the shell without its event log")
    parser.add_argument("--hidden-within", type=float, default=2.0, help="seconds the window may stay after the close")
    parser.add_argument("--exit-within", type=float, default=1800.0, help="seconds the process may take to exit")
    parser.add_argument("--open-within", type=float, default=900.0, help="seconds the session may take to open")
    args = parser.parse_args(argv)
    try:
        code, record = probe(args.out.resolve(), args.build, args.state, not args.no_events, args.hidden_within,
                             args.exit_within, args.open_within)
    except (ValueError, OSError) as error:
        print(f"close_probe: {error}")
        return 2
    times = (f"state={record['state']} events={int(record['events'])} open_s={record.get('open_s')} "
             f"hidden_s={record.get('hidden_s')} unanswered_s={record.get('unanswered_s')} exit_s={record.get('exit_s')} "
             f"correctness={record.get('correctness')}")
    print(("M600_CLOSE_PROBE_PASS " if code == 0 else "M600_CLOSE_PROBE_FAIL ") + times)
    for problem in record.get("problems", []):
        print("  " + problem)
    return code


if __name__ == "__main__":
    sys.exit(main())
