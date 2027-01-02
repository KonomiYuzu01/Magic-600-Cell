"""The sheet of all signs (docs/progress/1.0/k2-round/S6.md, S6.12): every sign in every style at 12, 16, 20, 24 and 32 pixels, at rest,
chosen and off, on the program's own buttons (app/Live/K2SignsUi.cs).

  python tools/looklab/lane_k2_signs.py <folder>            builds Look Lab in the folder and takes the pictures, on the graphics card
  python tools/looklab/lane_k2_signs.py <folder> show=1     the same pages, each until a key or a press
  python tools/looklab/lane_k2_signs.py <folder> headless   without a card: every button has its sign or its label, and a sign that is taken away is found

The folder stands outside the checkout, and the pictures are in <folder>/k2-signs.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench

MODE, FAULT = "k2-signs", "k2-signs-empty"


def main(argv):
    if not argv or set(argv[1:]) - {"show=1", "headless"}:
        raise SystemExit(__doc__)
    bench.main([argv[0], "build"])
    if "headless" in argv:
        bench.main([argv[0], "mode", MODE])
        return bench.main([argv[0], "mode", MODE, FAULT])
    return bench.main([argv[0], "mode", MODE, "card", *argv[1:]])


if __name__ == "__main__":
    main(sys.argv[1:])
