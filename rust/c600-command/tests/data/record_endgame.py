"""Records what 0.4's endgame library answers, for tests/endgame.rs (K2 P6.26).

Run once, from anywhere, with NumPy: python rust/c600-command/tests/data/record_endgame.py
It reads the model and the retained library of 0.4 and no session. For each orbit: the digest of the fixed order of the
stickers at all of its positions, its orientation group, and each of the four constructions, `placement-star`, `transfer`
and `buffer-a` for every element at one position, and `final-b` for one pair of elements for each result that there is.
"""
from pathlib import Path
import json
import sys

ROOT = Path(__file__).resolve().parents[4]
sys.path[:0] = [str(ROOT / 'work' / 'experiments' / 'magic600-04'), str(ROOT)]

from core import Model, canonical, commp, digest  # noqa: E402
from endgame_library import VERSION, EndgameLibrary  # noqa: E402
from transported_frames import FRAME_VERSION, TransportedFrames  # noqa: E402


def row(answer):
    return dict(family=answer['family'], parameters={k: v for k, v in answer['parameters'].items() if k != 'result'},
                result=answer['parameters'].get('result'), turns=answer['cost'], net_sha256=answer['action_hash'],
                stars=[[step['node'], step['sign']] for step in answer['recipe']],
                support=[[r['orbit'], r['stickers'], r['pieces']] for r in answer['support']],
                collateral=[r['orbit'] for r in answer['collateral']],
                pairs_sha256=digest(canonical(answer['target_slot_pairs']).encode()),
                places_kept=answer['target_positions_preserved'], nothing_moves=answer['target_identity'])


def main():
    model = Model()
    library = EndgameLibrary(model, TransportedFrames(model))
    orbits = []
    for orbit in range(35):
        tree = model.trees[orbit]
        x = tree['third']
        y = next(int(p) for p in model.pids[model.oid == orbit] if p not in (*tree['buffers'], x))
        options = library.options(orbit, x)
        group = [choice['element'] for choice in options['choices']]
        witnesses = {}
        for q in group:
            for r in group:
                witnesses.setdefault(commp(q, r), (q, r))
        rows = [library.compose(orbit, family, x, q) for family in ('placement-star', 'transfer', 'buffer-a') for q in group]
        rows += [library.compose(orbit, 'final-b', x, q, y, r) for _, (q, r) in sorted(witnesses.items())]
        orbits.append(dict(orbit=orbit, buffers=tree['buffers'], x=x, y=y, group=options['group'], elements=group,
                           nodes=[choice['node'] for choice in options['choices']], frame=options['frame'],
                           frame_sha256=options['certificate']['frame_sha256'], rows=[row(answer) for answer in rows]))
    lines = ',\n'.join(json.dumps(entry, sort_keys=True, separators=(',', ':')) for entry in orbits)
    head = json.dumps(dict(version=VERSION, frames=FRAME_VERSION, model=model.model_id), sort_keys=True)
    target = Path(__file__).with_name('endgame-0.4.json')
    target.write_text(f'{head[:-1]}, "orbits": [\n{lines}\n]}}\n', encoding='utf-8', newline='\n')
    print(sum(len(entry['rows']) for entry in orbits), 'constructions')


if __name__ == '__main__':
    main()
