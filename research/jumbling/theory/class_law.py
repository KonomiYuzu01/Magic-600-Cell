"""Exact check of the class law of one cap (class-law.md) on random left positions.

    python research/jumbling/theory/class_law.py [positions per length] [out.json]

A piece's left position is x v0 for a product x of left factors of menu items. For each of the five
classes of caps (left factors n 2I n^-1, fixed place n v0) and each of the 60 items t the height of
t x is computed from the product itself, and compared with what class-law.md says from the counts of
x alone. Quaternion arithmetic is exact; a failure stops the run with an AssertionError.
"""
import json
import random
import sys
from collections import Counter

from trees import PHI, HALF, PUNITS, UNITS, Q5, dist, qconj, qdot, qmul


def cell_centre():
    """The sum of four mutually adjacent unit icosians: a pole direction at distance 1."""
    one = (Q5(1), Q5(0), Q5(0), Q5(0))
    near = PHI * HALF
    a = next(u for u in UNITS if qdot(u, one) == near)
    b = next(u for u in UNITS if qdot(u, one) == near and qdot(u, a) == near)
    c = next(u for u in UNITS if all(qdot(u, v) == near for v in (one, a, b)))
    return tuple(one[i] + a[i] + b[i] + c[i] for i in range(4))


def primitive(q):
    """The same rotation with small entries: the common denominator and the content removed."""
    from math import gcd, lcm
    m = lcm(*(x.d for x in q))
    ints = [(x.a * (m // x.d), x.b * (m // x.d)) for x in q]
    g = gcd(*(v for pair in ints for v in pair))
    return tuple(Q5(a // g, b // g) for a, b in ints)


def between(x, y):
    """Tree distance of x v0 and y v0."""
    return dist(qmul(qconj(x), y))


def share(h):
    return max(h - 2, 0)


def main(per_length=12, out=None):
    n = cell_centre()
    assert dist(n) == 1
    centres = []
    for g in PUNITS:
        c = primitive(qmul(g, n))
        if all(between(c, d) for d in centres):
            centres.append(c)
    assert len(centres) == 5 and all(between(a, b) == 2 for a in centres for b in centres if a is not b)

    # Step 1 and Theorem 1: the item classes.
    menus, places = [], []
    for c in centres:
        items = [primitive(qmul(qmul(c, u), qconj(c))) for u in PUNITS]
        assert all(between(qmul(t, c), c) == 0 for t in items)             # t fixes the place of the cap
        classes = []
        for t in items:
            back = qconj(t)
            for k, w in enumerate(classes):
                if between(back, w) == 0:
                    break
            else:
                k = len(classes)
                classes.append(back)
            menus.append((len(places), t, k))
        kept = next(k for k, w in enumerate(classes) if dist(w) == 0)
        sizes = Counter(k for p, _, k in menus if p == len(places))
        assert len(classes) == 5 and set(sizes.values()) == {12}
        assert all(dist(w) == 2 for k, w in enumerate(classes) if k != kept)
        places.append((c, classes, kept))

    rng = random.Random(600)
    letters = [t for _, t, _ in menus]
    positions = [primitive(UNITS[0])]
    for length in range(1, 9):
        for _ in range(per_length):
            x = UNITS[0]
            for _ in range(length):
                x = primitive(qmul(rng.choice(letters), x))
            positions.append(x)

    heights, products, kinds = Counter(), 0, Counter()
    for x in positions:
        h = dist(x)
        assert h % 2 == 0
        heights[h] += 1
        for p, (c, classes, kept) in enumerate(places):
            k = between(x, c)                       # distance to the place of the cap
            own = k == h - 1                        # the branch of the cap
            foreign = h >= 2 and not own            # F
            inner = h >= 4 and own                  # O
            to = [between(x, w) for w in classes]
            down = [inner and to[j] == h - 2 for j in range(5)]            # D(w)
            beyond = [k >= 3 and to[j] == k - 1 for j in range(5)]         # B(w)
            assert down[kept] is False and sum(down) == inner
            assert beyond[kept] == foreign and all(beyond[j] == down[j] for j in range(5) if j != kept)
            total = 0
            for q, t, j in menus:
                if q != p:
                    continue
                after = dist(qmul(t, x))
                products += 1
                assert after == to[j]                                       # Theorem 1
                change = share(after) - share(h)
                if j == kept:
                    assert after == h
                else:
                    assert change == 2 * foreign - 2 * down[j]              # Theorem 2
                    total += change
                    assert (after == 0) == (h == 2 and own and to[j] == 0)  # Theorem 3
                assert change == 2 * beyond[kept] - 2 * beyond[j]           # the symmetric form
            assert total == 96 * foreign - 24 * inner                       # the sum
            if h == 2 and own:                                              # lands in one class of four
                assert sum(to[j] == 0 for j in range(5)) == 1
            kinds['lattice' if h == 0 else 'foreign' if foreign else 'own, 2' if h == 2 else 'own, 4+'] += 1
    result = {'positions': len(positions), 'products': products, 'heights': dict(sorted(heights.items())),
              'position and cap class': dict(sorted(kinds.items())), 'result': 'every statement held'}
    print(json.dumps(result, indent=1))
    if out:
        with open(out, 'w', encoding='utf-8', newline='\n') as f:
            json.dump(result, f, indent=1)
            f.write('\n')


if __name__ == '__main__':
    main(int(sys.argv[1]) if len(sys.argv) > 1 else 12, sys.argv[2] if len(sys.argv) > 2 else None)
