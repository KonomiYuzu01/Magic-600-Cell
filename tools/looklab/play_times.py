"""How smooth the plays of a style were, by the times that the program or the bench wrote (S7.12, for JOINT-LOOK.30).

  python tools/looklab/play_times.py <program's file> [<page's file>]

The program writes such a file when it is started with `-- --play-times <file>` (`renderer/shell/launch.py --play-times`, `walk.py --play-times`), and the bench
with `bench.py <folder> run style=graphite plays=1 out=<folder>`. The page's file needs two columns of it, `play` and `frame_ms`, with one line for each picture:
the time since the picture before, as requestAnimationFrame gives it. Of each play stand here how often it ran, its pictures, the middle, the 99th percentile
and the longest of their times, and in how many of them .NET collected memory, which stops the window. Beside the page a play fails when its longest picture or its 99th percentile is more than 2 ms worse, or a picture is longer than 33.3 ms.

A time is that of handing the picture over to the screen. The picture's own way to the screen is PresentMon's to say: `shown_qpc` is the same count as in its list.
"""
import re
import sys
from pathlib import Path

WORSE, LONGEST = 2.0, 33.3


def short(play):
    """`graphite/scenes/reward-orbit.json` and the page's `play.reward-orbit` are both `reward-orbit`; a single move keeps its name."""
    return re.sub(r"^play\.", "", re.sub(r"\.json$", "", play.rsplit("/", 1)[-1]))


def late(times):
    """The 99th percentile: of a hundred pictures, one is longer (BenchTimes.Late in Bench.cs)."""
    return sorted(times)[(len(times) * 99 + 99) // 100 - 1]


def middle(times):
    line, half = sorted(times), len(times) // 2
    return line[half] if len(line) % 2 else (line[half - 1] + line[half]) / 2


def read(path):
    """Each play by its name: the time of every picture, how often it ran, and how often the next act cut it. And the pictures that found no room."""
    head, *lines = Path(path).read_text(encoding="utf-8-sig").splitlines()
    names, plays, missing = head.split("\t"), {}, 0
    for name in ("play", "frame_ms"):
        if name not in names:
            raise SystemExit(f"FAIL: {Path(path).name} has no column {name}")
    for line in lines:
        if line.startswith("#"):
            missing += int(line.split()[1])
            continue
        row = dict(zip(names, line.split("\t")))
        one = plays.setdefault(short(row["play"]), {"times": [], "turns": set(), "cut": 0, "collected": 0})
        one["turns"].add(row.get("turn", "1"))
        one["cut"] += row.get("state") == "cut"
        one["collected"] += row.get("collections", "0") != "0"
        if row["frame_ms"]:
            one["times"].append(float(row["frame_ms"]))
    return {name: one for name, one in plays.items() if one["times"]}, missing


def table(program, page=None):
    """The lines to print, and the plays that are not as smooth as the page."""
    head = ["play", "runs", "cut", "pictures", "middle", "99th", "longest", f"over {LONGEST}", "collected"] + (["page 99th", "page longest", ""] if page is not None else [])
    rows, worse = [head], []
    for name, one in sorted(program.items()):
        times = one["times"]
        row = [name, str(len(one["turns"])), str(one["cut"]), str(len(times)), f"{middle(times):.1f}", f"{late(times):.1f}", f"{max(times):.1f}", str(sum(time > LONGEST for time in times)), str(one["collected"])]
        if page is not None:
            beside = page.get(name)
            if beside is None:
                row += ["-", "-", "the page has no such play"]
            else:
                other = beside["times"]
                fails = [what for what, mine, its in (("99th", late(times), late(other)), ("longest", max(times), max(other))) if mine > its + WORSE]
                fails += [f"over {LONGEST}"] * (max(times) > LONGEST)
                row += [f"{late(other):.1f}", f"{max(other):.1f}", "worse: " + ", ".join(fails) if fails else "as smooth"]
                worse += [name] * bool(fails)
        rows.append(row)
    for name in sorted(set(page or ()) - set(program)):
        rows.append([name] + ["-"] * 8 + [f"{late(page[name]['times']):.1f}", f"{max(page[name]['times']):.1f}", "the program did not play it"])
        worse.append(name)
    widths = [max(len(row[at]) for row in rows) for at in range(len(head))]
    return ["  ".join(cell.ljust(width) if at in (0, 11) else cell.rjust(width) for at, (cell, width) in enumerate(zip(row, widths))).rstrip() for row in rows], worse


def main(argv):
    if len(argv) not in (1, 2):
        raise SystemExit(__doc__)
    program, missing = read(argv[0])
    lines, worse = table(program, read(argv[1])[0] if len(argv) == 2 else None)
    print("\n".join(lines))
    if missing:
        print(f"{missing} pictures found no room and are not in this table")
    if not program:
        print("no play was shown while it was counted")
    return 1 if worse or missing or not program else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
