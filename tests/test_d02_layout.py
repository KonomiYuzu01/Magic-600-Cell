"""D02-CU-05 and D02-CU-06 (Astra round 1): the 1280x720 layout scripts, checked headless.

renderer/shell/d02_layout.py plays layout-1280 (Research open, sample mode) and layout-1280-repair (a repair staged
under the open Focus layer editor) in the product window; this test checks the scripts' steps and the checker's
verdict on a fitted frame and on the overflow Astra recorded. Standard library only.
"""
import contextlib
import io
import json
from pathlib import Path
import sys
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


class LayoutScripts(unittest.TestCase):
    RESEARCH, REPAIR = 'layout-1280', 'layout-1280-repair'

    def setUp(self):
        self.layout = imported('d02_layout')
        self.scripts = {name: json.loads(text(SHELL / 'd02_scripts' / f'{name}.json')) for name in (self.RESEARCH, self.REPAIR)}

    def fitted(self, **override) -> dict:
        frame = {'window': [1280, 720], 'top_bar': [0, 0, 1280, 40], 'left_dock': [0, 40, 48, 520],
                 'right_dock': [1000, 40, 280, 520], 'bottom_dock': [0, 560, 1280, 160], 'global': [48, 80, 640, 400],
                 'local': [688, 80, 312, 400], 'global_opening': [48, 80, 640, 360]}
        frame.update(override)
        return frame

    def dumps(self, script: str, **frames) -> list[dict]:
        rows = []
        for step, name in self.layout.CHECKED[script].items():
            row = {'do': step, 'frame': frames.get(name, self.fitted())}
            if name in ('runs', 'analyse'):
                row['research'] = {'pane': True}
            if name == 'staged':
                row['preview'] = {'pane': True}
            rows.append(row)
        return rows

    def quiet(self, script: str, rows: list[dict]) -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return self.layout.expect(script)(rows, {}, 'wj-ia-300')

    def test_each_script_holds_its_checked_steps_once(self):
        for name, script in self.scripts.items():
            self.assertEqual(script['resolution'], '1280x720')
            self.assertEqual(script['name'], name)
            self.assertEqual(script['state'], 'wj-ia-300')
            waits = [f"wait {step['wait_ms']} ms" for step in script['steps'] if 'wait_ms' in step]
            for step in self.layout.CHECKED[name]:
                self.assertEqual(waits.count(step), 1, (name, step))
        research = [step.get('command') for step in self.scripts[self.RESEARCH]['steps']]
        repair = [step.get('command') for step in self.scripts[self.REPAIR]['steps']]
        self.assertIn('research.runs', research)
        self.assertIn('filter.apply', research)
        self.assertIn('filter.apply', repair)
        self.assertIn('jumble.repair.focus', repair)
        # Research's data lives in sample mode; the repair preview only on the session's own frame.
        self.assertEqual(self.layout.SAMPLE_MODE, {self.RESEARCH})

    def test_registering_adds_both_scripts(self):
        run = imported('d02_run')
        self.layout.register()
        self.assertIn(self.RESEARCH, self.layout.d02_run.IN_SAMPLE_MODE)
        self.assertNotIn(self.REPAIR, self.layout.d02_run.IN_SAMPLE_MODE)
        for name in (self.RESEARCH, self.REPAIR):
            self.assertIn(name, self.layout.d02_run.ON_FIXTURE)
            self.assertIn(name, self.layout.d02_run.EXPECT)
        self.assertTrue(run)

    def test_a_fitted_frame_passes(self):
        self.assertEqual(self.layout.frame_problems('solve', self.fitted()), [])
        for name in (self.RESEARCH, self.REPAIR):
            self.assertEqual(self.quiet(name, self.dumps(name)), [], name)

    def test_the_recorded_overflow_fails(self):
        # Astra's D02-CU-05: with Runs open at 1280x720 the frame grew to 1500x1021 and Global's opening to 375x0.
        runs = self.fitted(top_bar=[0, 0, 1500, 46], right_dock=[1452, 46, 48, 975], bottom_dock=[48, 805, 1404, 216],
                           global_opening=[51, 285, 375, 0])
        problems = self.layout.frame_problems('runs', runs)
        for part in ('top bar leaves', 'right dock leaves', 'bottom dock leaves', 'under the core'):
            self.assertTrue(any(part in p for p in problems), (part, problems))
        # D02-CU-06: with a repair staged under the open editor, the right dock ran past the 1280 px window.
        wide = self.fitted(right_dock=[1234, 46, 253, 674])
        self.assertTrue(any('right dock leaves' in p for p in self.layout.frame_problems('staged', wide)))
        self.assertTrue(self.quiet(self.REPAIR, self.dumps(self.REPAIR, staged=wide)))

    def test_a_squeezed_view_fails(self):
        squeezed = self.fitted(global_opening=[48, 80, 640, 90])
        self.assertTrue(any('under the core' in p for p in self.layout.frame_problems('runs', squeezed)))
        narrow = self.fitted(local=[688, 80, 100, 400])
        self.assertTrue(any('0.2' in p for p in self.layout.frame_problems('runs', narrow)))
        self.assertTrue(self.layout.frame_problems('runs', None))
        self.assertTrue(self.layout.frame_problems('runs', self.fitted(window=[1296, 720])))

    def test_the_panes_must_show(self):
        research = self.dumps(self.RESEARCH)
        for row in research:
            if row['do'] == 'wait 1500 ms':
                row['research'] = {'pane': False}
        self.assertTrue(any('research pane' in p for p in self.quiet(self.RESEARCH, research)))
        repair = self.dumps(self.REPAIR)
        for row in repair:
            if row['do'] == 'wait 1806 ms':
                row['preview'] = {'pane': False}
            if row['do'] == 'wait 1007 ms':
                row['preview'] = {'pane': True}
        problems = self.quiet(self.REPAIR, repair)
        self.assertTrue(any('no preview pane' in p for p in problems), problems)
        self.assertTrue(any('preview pane stayed' in p for p in problems), problems)
        self.assertTrue(self.quiet(self.REPAIR, repair[:2]), 'a run that wrote too few steps fails')


if __name__ == '__main__':
    unittest.main()
