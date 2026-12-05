# Taste Lab: the reduced round (K2 step 1)

Status: built on 1 December 2026 for K2 step 1 (owner's K2 order of 27 November 2026). No Codex plan check under the
sprint rules.

## What the owner asked for (1 December 2026)

- The private library holds thousands of imported images: 5,862 of class A and 2,000 of class B. Reduce them to about
  250 of each class and let the owner choose among them. Record the results.
- The choice runs in the standalone rating window, not in a browser.
- The owner makes the Nexus cards in this step. Nexus cards are not put into the program later.

## The round

`python tools/tastelab/rate.py --round` opens the rating window on the reduced round. On first start it chooses the
round once and keeps it in the private data folder (`rounds/reduced.json`):

- **Class A:** k-means with 250 clusters, fitted on class A embeddings only, and the image nearest each cluster's
  centre. On the current library this takes about 6 seconds and covers all nine categories.
- **Class B:** never enters a fit and no embedding is read (TLPLAN-02 of the images plan). It is sampled evenly over its
  (source, search term) groups with a fixed seed. The canary test covers the round's fit.
- The two lists alternate in a seeded order.

Choosing uses the window's usual keys: Right like, Up love, Left dislike, Down skip, N note, Backspace undo, Delete
twice removes. The header counts the round per class. No search terms are proposed during the round. The owner can stop
at any time and continue later. A verdict counts for the round only when given after the round began. The verdicts are
ordinary ratings in the library, so the local taste map uses them as before.

Owner time: about 500 verdicts at two to three seconds each, so 20 to 25 minutes in one or more sittings.

## Nexus cards

C in the window opens the cards view: the images liked in the round, loved ones first. A card is one image with:
- one line on what interests the owner in it;
- a bridge to the 600-cell;
- a place where it could show;
- an optional note.

The bridges and places are the references page's (`refs/model.js`), and a test keeps the two lists equal. Each card is
saved at once to `cards.json` in the private data folder. Escape returns to rating.

Each save also rewrites the K2 brief, `reports/k2-nexus-cards.md` in the private data folder. The brief holds the
owner's card text. A class A card also gets the image's public credit: title, creator, source, licence and page. A
class B card gets only the owner's words. No rating is in the brief. `python tools/tastelab/cards.py` rewrites the
brief, and `python tools/tastelab/rounds.py` prints the round's progress.

## Privacy

- The round file, the ratings, the cards and the brief stay in `work/loop-memory/tastelab/`, which Git ignores. They
  are never committed, published or uploaded, and no API sees them.
- K2's art script may read the brief (owner, 1 December 2026). The rule above still holds for the brief and for
  everything else here.

## Not in this step

- A browser page. An earlier draft of a browser picks page was dropped on 1 December 2026, when the owner defined the
  reduction.
- K2's A1 to A4. That step waits until ADR-D03 and LP6 are done.
- Nexus cards in the product: the owner ruled them out.

## Files and checks

- `tools/tastelab/rounds.py` and `tools/tastelab/cards.py` (new).
- `tools/tastelab/rate.py`: `--round`, the C key and the cards controller.
- `tools/tastelab/store.py`: `last_rating_id` and `ratings_since`.
- `tools/tastelab/qml/Rate.qml` and `tools/tastelab/qml/Cards.qml`.
- Tests: `tests/test_tastelab_rounds.py`, `tests/test_tastelab_cards.py`, and additions to
  `tests/test_tastelab_rate_ui.py` and `tests/test_tastelab_canary.py`.
- The whole image suite runs with the Taste Lab interpreter:
  `python tests/test_tastelab_images.py --python <tastelab interpreter> --require`.
- The window runs in the checkout that holds the private library and the Taste Lab environment. That checkout needs
  this change checked out.
