"""Make a long solve with the retained 0.4 Session, for the time of an import. It is never committed.

Run with python -B rust/c600-migrate/fixtures/legacy/long_solve.py <new folder> [commits].

The solver turns one to three times a commit, saves a checkpoint of their own now and then, and goes back a few commits to
try another way every so often. 0.4 adds a checkpoint of its own at every fiftieth depth.
"""

from contextlib import closing
from itertools import count
from pathlib import Path
import random
import sys
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[4]))

from core import Model
from session import Session


def main():
    folder, commits = Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 3000
    folder.mkdir()
    turns = random.Random(600)
    # What the solver sees after a commit is nothing that the database keeps, and most of the time.
    with patch("session.time.time", side_effect=count(1_700_000_000.125, 0.125)), patch.object(Session, "status"):
        with closing(Session(Model(), folder)) as session:
            while session.event()["depth"] < commits:
                depth = session.event()["depth"]
                moves = [turns.choice([-1, 1]) * turns.randint(1, 1200) for _ in range(turns.randint(1, 3))]
                preview = session.preview([{"kind": "word", "moves": moves}], note="Long solve")
                session.commit(preview["token"])
                if depth % 700 == 699:
                    session.checkpoint(f"Attempt {session.head}")
                    for _ in range(20):
                        session.undo()
                    # The same depth comes again, and this time the solver goes past it.
                    preview = session.preview([{"kind": "word", "moves": [1, 2, 3]}], note="Long solve")
                    session.commit(preview["token"])
                    while session.event()["depth"] <= depth + 1:
                        preview = session.preview([{"kind": "word", "moves": [turns.randint(1, 1200)]}])
                        session.commit(preview["token"])
            print(session.event()["depth"], session.event()["total_primitives"], session.st.hash)


if __name__ == "__main__":
    main()
