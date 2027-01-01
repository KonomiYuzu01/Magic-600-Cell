"""P13, the picture of the fourth direction: what a push of the nearer cells uncovers, and how many pieces it takes along.

    python docs/progress/1.0/adr-round/P13-push.py

It prints the three tables of P13-push.md. It needs NumPy and the files in assets/, and draws the cells by itself: 600
tetrahedra at the program's size, 360 by 360 pixels, the nearest one in each pixel. It is a count of what covers what, and
no picture of the program: no stickers, no light, no measure of time.
"""

import json
from pathlib import Path

import numpy as np

ASSETS = Path(__file__).resolve().parents[4] / "assets"
SHAPE = json.loads((ASSETS / "mesh.json").read_text(encoding="utf-8"))
# The eye of the fourth direction, the camera's place and its zoom, and the size of a cell, as the views have them.
EYE, CAMERA, ZOOM, SIZE = 1.18, 5.0, 1.15, 0.76
WIDTH = 0.25  # of the rise from "stays" to "pushed"
PIXELS = 360
DEPTHS = (0.75, 0.35, 0.0, -0.5)
FACES = ((0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3))


def cells():
    """The middle of each cell, of length 1, and its four corners."""
    normal, length = np.array(SHAPE["normal"]), SHAPE["normal_length"]
    points = np.fromfile(ASSETS / "mesh_vertices.f32", "<f4").reshape(-1, 4).astype(float)
    frames = np.fromfile(ASSETS / "cell_frames.f32", "<f4").reshape(600, 4, 4).astype(float)  # by columns
    points = np.unique(points.round(6), axis=0)
    far = np.linalg.norm(points - normal, axis=1)
    corners = (normal + SIZE * (points[far > far.max() - 1e-3] - normal)) / length
    return np.einsum("cki,k->ci", frames, normal / length), np.einsum("cki,jk->cji", frames, corners)


def turns(count, seed=5):
    """The view as it opens, and turns of the whole fourth-dimensional space beside it."""
    random, made = np.random.default_rng(seed), [np.eye(4)]
    while len(made) < count:
        q, r = np.linalg.qr(random.normal(size=(4, 4)))
        q = q * np.sign(np.diag(r))
        if np.linalg.det(q) < 0:
            q[:, 3] *= -1
        made.append(q)
    return made


def ordinary(corners):
    return EYE * corners[..., :3] / (EYE - corners[..., 3:])


def pushed(corners, depth, outwards, back):
    """Outwards in the picture, and back along the line of sight; the stage readings/fourth.6cs."""
    plain = ordinary(corners)
    rise = np.clip((corners[..., 3:] - depth) / WIDTH, 0, 1)
    return np.concatenate([plain[..., :2] * (1 + outwards * rise), plain[..., 2:] - back * rise], -1)


def drawn(points, mask):
    """Which of the cells in `mask` is seen in each pixel, or -1."""
    nearest, seen = np.full((PIXELS, PIXELS), 1e9), np.full((PIXELS, PIXELS), -1)
    away = CAMERA - points[..., 2]
    across = (points[..., 0] * ZOOM / away * 0.5 + 0.5) * PIXELS
    down = (0.5 - points[..., 1] * ZOOM / away * 0.5) * PIXELS
    for cell in np.nonzero(mask)[0]:
        for face in FACES:
            x, y, w = across[cell][list(face)], down[cell][list(face)], 1 / away[cell][list(face)]
            left, right = int(max(0, np.floor(x.min()))), int(min(PIXELS - 1, np.ceil(x.max())))
            top, bottom = int(max(0, np.floor(y.min()))), int(min(PIXELS - 1, np.ceil(y.max())))
            area = (y[1] - y[2]) * (x[0] - x[2]) + (x[2] - x[1]) * (y[0] - y[2])
            if right < left or bottom < top or abs(area) < 1e-9:
                continue
            px, py = np.meshgrid(np.arange(left, right + 1) + 0.5, np.arange(top, bottom + 1) + 0.5)
            a = ((y[1] - y[2]) * (px - x[2]) + (x[2] - x[1]) * (py - y[2])) / area
            b = ((y[2] - y[0]) * (px - x[2]) + (x[0] - x[2]) * (py - y[2])) / area
            c = 1 - a - b
            distance = 1 / np.where(a * w[0] + b * w[1] + c * w[2] > 0, a * w[0] + b * w[1] + c * w[2], 1e-9)
            window = np.s_[top : bottom + 1, left : right + 1]
            hit = (a >= 0) & (b >= 0) & (c >= 0) & (distance < nearest[window])
            nearest[window] = np.where(hit, distance, nearest[window])
            seen[window] = np.where(hit, cell, seen[window])
    return seen


def scene(views):
    """For each depth and view: the corners after the turn, and what covers what before anything is pushed."""
    middles, corners = CELLS
    every = np.ones(600, bool)
    for depth in DEPTHS:
        for turn in views:
            turned, stays = corners @ turn.T, (middles @ turn.T)[:, 3] <= depth
            plain = ordinary(turned)
            yield depth, turned, stays, drawn(plain, stays), drawn(plain, every)


def table_of_the_push(views):
    print("| outwards | back | open, mean | open, least | pushed cells seen, mean | least | edge of the picture |")
    print("|---|---|---|---|---|---|---|")
    scenes = list(scene(views))
    for outwards, back in [(0, 0), (1, 0), (2, 0), (1, 4), (2, 3), (2, 4), (2, 5), (2, 6), (2, 9), (3, 6), (3, 9)]:
        opened, seen, edge = [], [], 0.0
        for depth, turned, stays, alone, _ in scenes:
            points = pushed(turned, depth, outwards, back)
            edge = max(edge, np.abs(points[..., :2] * ZOOM / (CAMERA - points[..., 2:])).max())
            now = drawn(points, np.ones(600, bool))
            behind = alone >= 0
            opened.append((behind & (now >= 0) & stays[now]).sum() / max(1, behind.sum()))
            seen.append(len(set(np.unique(now)) & set(np.nonzero(~stays)[0])) / max(1, (~stays).sum()))
        row = [np.mean(opened), np.min(opened), np.mean(seen), np.min(seen), edge]
        print(f"| {outwards} | {back} | " + " | ".join(f"{value:.2f}" for value in row) + " |")


def table_of_the_cells(views, outwards, back):
    print("| depth | cells that stay | seen in the ordinary picture | seen now | seen if they were drawn alone |")
    print("|---|---|---|---|---|")
    rows = {}
    for depth, turned, stays, alone, before in scene(views):
        now = drawn(pushed(turned, depth, outwards, back), np.ones(600, bool))
        count = lambda picture: sum(1 for cell in np.unique(picture) if cell >= 0 and stays[cell])
        rows.setdefault(depth, []).append([int(stays.sum()), count(before), count(now), count(alone)])
    for depth, row in rows.items():
        least, most = np.min(row, axis=0), np.max(row, axis=0)
        print(f"| {depth} | " + " | ".join(f"{a}" if a == b else f"{a} to {b}" for a, b in zip(least, most)) + " |")


def table_of_the_count():
    """Cells and pieces in front of a depth: what the test of readings/fourth.rs holds the program to."""
    middles, _ = CELLS
    piece = np.fromfile(ASSETS / "slot_piece.u32", "<u4")
    cell = np.arange(len(piece)) // 433
    cells_of = np.bincount(piece)
    print("| eye | depth | cells | pieces | partly |")
    print("|---|---|---|---|---|")
    for eye in ((0.0, 0.0, 0.0, 1.0), (0.5, -0.1, 0.7, 0.5)):
        for depth in (0.75, 0.25, -0.125, -0.6875):
            front = middles @ np.array(eye) > depth
            in_front = np.bincount(piece, weights=front[cell]).astype(int)
            whole, some = in_front == cells_of, (in_front > 0) & (in_front < cells_of)
            print(f"| {eye} | {depth} | {front.sum()} | {whole.sum()} | {some.sum()} |")


CELLS = cells()

if __name__ == "__main__":
    five = turns(5)
    table_of_the_push(five)
    print()
    table_of_the_cells(five, 2, 5)
    print()
    table_of_the_count()
