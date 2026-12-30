"""D02-CU-01 (Astra round 1): the shell's close, checked headless.

The close probe (renderer/shell/close_probe.py) runs the product window and times a close; this test checks its
verdict on recorded shapes of a close, and that the shell runs the correctness control of a window's close off its
main thread with the window hidden first. Standard library only.
"""
import ctypes
from ctypes import wintypes
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / 'renderer' / 'shell'
PROJECT = SHELL / 'project'


def text(path: Path) -> str:
    return path.read_text(encoding='utf-8')


def imported(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return __import__(name)
    finally:
        sys.path.remove(str(SHELL))


def samples(hidden_at: float | None, unanswered_until: float, end: float) -> list[dict]:
    """A close's samples every 100 ms: the window does not answer until `unanswered_until`, and leaves the screen at
    `hidden_at` (None: it stays)."""
    rows, t = [], 0.0
    while t <= end + 1e-9:
        gone = hidden_at is not None and t >= hidden_at
        rows.append({'t': round(t, 3), 'window': not gone, 'shown': not gone, 'answered': t >= unanswered_until})
        t += 0.1
    return rows


class TheProbesWindow(unittest.TestCase):
    def test_a_tooltip_or_a_dialog_of_the_process_is_not_its_window(self):
        """Windows puts tips and dialogs of its own into the program's process, and the first window that it lists may be one of them."""
        there = [(1, 77, True, 'tooltips_class32'), (2, 77, True, '#32770'), (3, 78, True, 'Engine'), (4, 77, False, 'Engine'), (5, 77, True, 'Engine')]
        by = {window: rest for window, *rest in there}

        def owner(window, out):
            out._obj.value = by[window][0]

        def named(window, out, size):
            out.value = by[window][2]
            return len(out.value)
        probe = imported('close_probe').Windows.__new__(imported('close_probe').Windows)
        probe.ctypes, probe.wintypes, probe.callback = ctypes, wintypes, lambda visit: visit
        probe.user32 = SimpleNamespace(EnumWindows=lambda visit, _: all(visit(window, 0) for window in by), GetWindowThreadProcessId=owner,
                                       IsWindowVisible=lambda window: by[window][1], GetClassNameW=named)
        self.assertEqual(probe.windows_of(77), [5])


class CloseProbeVerdict(unittest.TestCase):
    def setUp(self):
        self.probe = imported('close_probe')

    def test_a_window_held_by_the_control_fails(self):
        # Before the fix: deep-2 with the event log kept the window shown and not answering until the control ended.
        summary = self.probe.summarise(samples(None, 12.5, 12.9))
        problems = self.probe.verdict(summary, 12.9, 0, {'correctness': 'pass', 'correctness_control': 'x'}, True, 2.0, 1800.0)
        self.assertTrue(any('stayed on screen' in p for p in problems), problems)
        self.assertTrue(any('did not answer' in p for p in problems), problems)
        self.assertGreaterEqual(summary['unanswered_s'], 12.0)

    def test_a_hidden_window_and_a_passed_control_pass(self):
        summary = self.probe.summarise(samples(0.1, 0.0, 30.0))
        self.assertEqual(summary['hidden_s'], 0.1)
        self.assertEqual(summary['unanswered_s'], 0.0)
        row = {'correctness': 'pass', 'correctness_control': 'journal-reopen-and-kernel-replay'}
        self.assertEqual(self.probe.verdict(summary, 30.0, 0, row, True, 2.0, 1800.0), [])

    def test_the_control_must_still_pass(self):
        summary = self.probe.summarise(samples(0.1, 0.0, 1.0))
        for row in (None, {'correctness': 'fail', 'correctness_control': 'x'}, {'correctness': 'pass', 'correctness_control': 'none'}):
            self.assertTrue(self.probe.verdict(summary, 1.0, 0, row, True, 2.0, 1800.0), row)
        self.assertEqual(self.probe.verdict(summary, 1.0, 0, None, False, 2.0, 1800.0), [])
        self.assertTrue(self.probe.verdict(summary, None, 0, None, False, 2.0, 1800.0))
        self.assertTrue(self.probe.verdict(summary, 1.0, 3, None, False, 2.0, 1800.0))


class ShellCloseOffMainThread(unittest.TestCase):
    def test_a_window_close_runs_the_control_on_a_worker(self):
        shell = text(PROJECT / 'Shell.cs')
        self.assertIn('GetTree().AutoAcceptQuit = false;', shell)
        self.assertIn('Callable.From(BeginClose).CallDeferred();', shell)
        begin = shell.index('private void BeginClose()')
        hide = shell.index('HideWindow();', begin)
        worker = shell.index('System.Threading.Tasks.Task.Run(', begin)
        control = shell.index('library.CloseSession(host, shown, out var pass)', begin)
        self.assertLess(hide, worker, 'the window leaves the screen before the control starts')
        self.assertLess(worker, control, 'the control runs on the worker')
        self.assertIn('ProcessMode = ProcessModeEnum.Disabled;', shell[begin:worker])
        self.assertIn('WindowHook.Remove();', shell[begin:worker])
        # The control keeps its guarantee: its row is written from the worker's answer, and a bound ends the wait.
        self.assertIn('_log?.Correctness(closed.Pass, HostLibrary.CorrectnessControl, closed.Check);', shell)
        self.assertIn('internal static readonly TimeSpan CloseControlLimit', shell)
        # A failure inside the control is no pass, and the close still finishes.
        self.assertIn('return new ClosedSession(-1, false, error.Message, "");', shell[worker:])
        # Past the bound nothing frees what the worker may still use: the process ends without the tree's close.
        finish = shell[shell.index('private void FinishClose(bool answered)'):shell.index('private static void HideWindow()')]
        self.assertIn('System.Environment.Exit(3);', finish)
        self.assertNotIn('Destroy', finish)
        # A deferred key send after the close returns before it reaches the host.
        send = shell[shell.index('private void SendTurn('):]
        self.assertTrue(send.split('\n')[2].strip().startswith('if (!_session || _hostLibrary is not { } library) return;'))
        self.assertLess(shell.index('_session = false;', begin), worker)


if __name__ == '__main__':
    unittest.main()
