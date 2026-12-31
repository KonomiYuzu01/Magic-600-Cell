# Opening a long solve again, faster

After a break in a long unit the solver must be back at the next preview within two minutes ([k2-expert-units.md](k2-expert-units.md)). Opening a
solve of the size of a whole restoration took 83.33 s on a fast desktop ([k2-small-tests.md](k2-small-tests.md), test B), because an opening
replays the whole journal. This page says what an opening must prove, which cases must never happen, where the time went, what was changed and what
each change gave. Everything here is measured headless, without a window; no number here is a Windows, input or long-session result.

**Aim.** The opening of that solve takes less than 15 s on the machine of the 83.33 s, and less than a fifth of its time before.

## 1. What an opening must do, by clause

| Clause | What it asks of an opening |
| --- | --- |
| KN5.23, V03.5 | A break in the journal, or a record that does not read, opens the solve in read-only recovery. Hashes are consistency checks. |
| KN4.1, KN4.2 | The store owns the journal and its lock. One action is one durable frame, and the cost of a status question does not grow. |
| KN2.7 | A word is executed by its literal letters. Protection under Strict is judged on every prefix of them. |
| KN2.9 | Nothing is reused from an earlier revision. A composed fast path is trusted only after an agreement test against the replay turn by turn. |
| KN3.9 | A twist's stored rotation is adopted as it stands; neither the producer nor the chooser runs again. |
| PS1.29 | A checkpoint keeps an independently checkable replay path; labels alone cannot establish that a state is reachable. |
| Owner, 18 November 2026, item 3 | A reopen checks again a commit that moved a protected orbit, and a release of a protection without its confirmation. A journal that fails is not opened as an intact, writable solve. |

No clause says that the *same work is done twice*, that the turns of a word are applied one after another on one thread, or that a stretch of
letters that a word repeats is worked out anew each time. KN2.9 names what a faster way needs: the agreement test.

## 2. What must never happen

The rule for anything that touches saves or recovery: these come first, and each has its test.

| | Never | Test |
| --- | --- | --- |
| N1 | The opening shows a state that the replay turn by turn does not reach. | `c600-kernel/tests/compose.rs`: `a_composed_word_is_the_word_played_turn_by_turn`, `stars_between_the_steps_keep_their_place`, `the_piece_in_a_position_is_that_of_the_inverse_state`; `c600-command/src/layer/ahead.rs`: `an_opening_is_the_live_session_however_its_words_were_played`, `a_word_that_was_not_the_one_played_is_played_by_the_replay` |
| N2 | A journal with one wrong letter, one wrong digest or one missing action opens as an intact solve, wherever in the solve it stands, also inside a stretch that its word repeats. | `c600-session/tests/persist_jumble.rs`: `a_wrong_letter_in_a_repeated_stretch_ends_the_opening_at_its_action` (both puzzles) |
| N3 | A commit that moves a protected orbit is let through, under Net or under Strict, because its word was composed and not walked. | `c600-kernel/tests/compose.rs`: `a_composed_word_is_judged_by_its_literal_letters` |
| N4 | The history, the undo or the redo is shorter than before the closing, or the last commit is lost. | `c600-session/tests/persist_jumble.rs`: `a_long_solve_opens_with_its_whole_history` (both puzzles); `ahead.rs`: `an_opening_is_the_live_session_however_its_words_were_played` |
| N5 | The journal is read once, changes before the opening is accepted, and is accepted all the same; or a torn end is cut without its copy, or taken for whole. | `c600-session/tests/persist_jumble.rs`: `an_opening_goes_on_from_the_journal_that_it_read_or_not_at_all` (both puzzles); the host's `torn_tail_resume_saves_recovery_copy_cuts_tail_and_reports_drop` and `every_step_of_the_copy_of_a_torn_journal`, which were there before |
| N6 | An error is reported at another action than the first bad one, or depends on the threads. | the test of N2, which has a second wrong action after the first; `ahead.rs`: `a_wrong_word_ends_the_opening_at_its_action_however_it_was_played`, for every commit and with 0, 1, 2 and 9 threads |
| N7 | A stop waits for the end of the opening, or a stopped opening leaves a trace on the disk. | `c600-kernel/tests/compose.rs`: `a_word_is_asked_for_every_letter_and_stops_at_a_no`; `ahead.rs`: `the_threads_end_with_the_replay`; the host's `an_opening_writes_nothing_before_it_is_taken_over_nor_after_a_stop`, which was there before |
| N8 | One commit or one preview takes noticeably longer than before, or takes the processor away from the window. | `ahead.rs`: `an_opening_is_the_live_session_however_its_words_were_played` (nothing that was played ahead outlives the opening) and `the_threads_end_with_the_replay`; measured by `a_commit_after_the_opening` in section 5 |
| N9 | Something that is kept beside the journal decides what an opening shows: of another journal, build, model or puzzle, or damaged. | Nothing is kept beside the journal (section 6); the host's `an_opening_writes_nothing_before_it_is_taken_over_nor_after_a_stop` |

Both puzzles count, the standard one and the jumbled one.

## 3. Where the time goes

The solve is made by `make_a_long_solve` in `renderer/bridge/host/tests/k2_fast_resume.rs`: the 618 commits of the round 11 schedule (88,352 factors,
15,761,436 turns), a scramble of 1,000 turns before them, and between the commits what a solver does: 35 working orbits with their buffers, a macro
and a lock each, 1,236 targets, 618 drafts, and an undo with its redo after every tenth commit. That makes 2,769 actions, 18,773,380 turns to
replay and a journal of 53.7 MB.

Machine of this table: a cloud container with 4 cores of an Intel Xeon at 2.1 GHz, Linux, release build. The opening of the same solve on the owner's
desktop is not measured here; test B's solve, which has no undo and no targets, took 83.33 s there.

| Part of `session.resume` | Before |
| --- | ---: |
| 619 commits: 15.8 million turns applied, one state digest each (5 ms) | 60.3 s |
| 61 undos and 61 redos: 3.0 million turns applied | 11.5 s |
| 1,236 targets: each works out a whole state and its digest to look at one position | 8.1 s |
| Every other action, and the start state | 0.3 s |
| Reading, checking and parsing the journal the first time | 2.1 s |
| The same a second time, for the store | 1.8 s |
| The digests of the files before and after, the look for the cut, the model of the menu, the services | 2.9 s |
| **`session.resume`, whole** | **87.0 s** |

One pass over the journal costs 0.02 s to read, 0.26 s to check its frames, 0.39 s to parse and 0.34 s to write canonically for the comparison. The
model of the kernel takes 0.34 s and is loaded before, with the host.

## 4. What was changed

1. **A stretch that a word repeats is composed once** (`c600-kernel/src/compose.rs`). A long commit is one seed after another in different setups. The
   seed's turns are worked out once, and its map is applied where the seed stands again. Two stretches count as one only when all their letters are
   equal, never by a hash alone. Strict still walks the literal letters, one after another. KN2.9's agreement test compares the effect, the digests,
   the verdict, the certificates and the refused prefix with the replay turn by turn.
2. **A target looks at its position directly** (`Kernel::occupants`). It worked out the whole inverse state and that state's digest before.
3. **The journal is read, checked and parsed once** (`SessionDisk::read_once`). The host's look at the solve and the store's replay go on from the same
   reading, under the same lock. Before the opening is accepted the journal is read again and its frames are compared by their checksums; a journal that
   changed is refused.
4. **Words are played ahead of the replay by other threads** (`c600-command/src/layer/ahead.rs`). What a word does to the stickers does not depend on the
   state before it, so it can be ready when its action comes. The replay itself stays on one thread, action after action: it compares the recipe with
   the one that was played, applies it, and checks permissions, digests and records as before. Up to four threads play ahead, one core is left to the
   window, and all of them end with the replay. A live preview or commit uses none.

Every action is still replayed, and every recorded digest is still compared with a digest that is worked out from the labels.

## 6. No checkpoint

None was needed, so nothing is kept beside the journal and N9 holds by construction. A checkpoint would have to answer KN2.9 (nothing is reused from an
earlier revision), PS1.29 (labels alone do not show that a state is reachable) and the owner's reading of 18 November 2026, item 3 (what a reopen checks
again), and that needs the owner. No clause has to change for what is described here.

What is left of the opening is mostly the digests of the states (741 of them, 5 ms each) and the words that repeat nothing.
