"""The plans of the six styles in the real window (docs/progress/1.0/k2-round/S5.md, S5.14): each style's arrangement in the material of
`plain`, in all four rooms and the five windows that the plans are proved in, with one picture of each (app/Live/K2StylePlansUi.cs).
The first bench of every style.

  python tools/looklab/lane_k2_style_plans.py <folder>            builds Look Lab in the folder and takes the 120 pictures, on the graphics card
  python tools/looklab/lane_k2_style_plans.py <folder> headless   without a card: the same checks without pictures, and a seat whose contents are too wide is found

The folder stands outside the checkout. The pictures are in <folder>/k2-style-plans, and beside them faults.txt with a line for each fault.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench

MODE, FAULT = "k2-style-plans", "k2-style-plans-wide"


def main(argv):
    if not argv or set(argv[1:]) - {"headless"}:
        raise SystemExit(__doc__)
    bench.main([argv[0], "build"])
    if "headless" in argv:
        bench.main([argv[0], "mode", MODE])
        return bench.main([argv[0], "mode", MODE, FAULT])
    return bench.main([argv[0], "mode", MODE, "card"])


if __name__ == "__main__":
    main(sys.argv[1:])
