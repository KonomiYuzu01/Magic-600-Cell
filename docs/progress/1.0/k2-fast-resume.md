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
   the one that was played, applies it, and checks permissions, digests and records as before. Up to four threads play ahead. On more than two cores
   one core is left to the window; on two cores the opening uses both. All of them end with the replay, and a live preview or commit uses none.

Every action is still replayed, and every recorded digest is still compared with a digest that is worked out from the labels.

## 5. What it gave

The made solve of section 3, on the machine of section 3, after each change of section 4.

| | Before | Change 1 | Changes 1 and 2 | All four |
| --- | ---: | ---: | ---: | ---: |
| The replay, whole | 80.2 s | 24.6 s | 16.8 s | 6.5 s |
| of it 619 commits | 60.3 s | 13.6 s | | 4.8 s |
| of it 61 undos and 61 redos | 11.5 s | 2.5 s | | 0.9 s |
| of it 1,236 targets | 8.1 s | 8.1 s | 0.5 s | 0.5 s |
| Reading, checking and parsing the journal, in all | 3.8 s | 3.8 s | 3.8 s | 1.3 s |
| **`session.resume`, whole** | **87.0 s** | | | **9.1 s** |
| `session.resume`, the second time in one process | 85.2 s | | | 10.6 s |
| Closing it, with the host's own control of the journal | 85.3 s | | | 10.8 s |
| Most memory of the process | 2,663 MiB | | | 2,660 MiB |

The column "Changes 1 and 2" is today's program on one core, where no other thread helps.

| The replay today | One core | Two cores | Four cores |
| --- | ---: | ---: | ---: |
| | 16.8 s | 11.9 s | 6.5 s |

- **Less than a fifth:** 9.1 s of 87.0 s is about a tenth, and a fifth would be 17.4 s.
- **Less than 15 s on the machine of the 83.33 s:** not measured there. If the ratio holds, it is about 9 s. The commands are at the head of
  `renderer/bridge/host/tests/k2_fast_resume.rs`.
- **The agreement at full size:** the journal of the made solve was written by the program as it was before any of this. The new opening worked out the
  digests of its 741 new states again and found the recorded one each time.

One commit (N8), with its preview and the frame that shows it: the middle of nine, on a thirtieth of the solve.

| Word | Before | After |
| --- | ---: | ---: |
| One turn | 6.8 ms | 7.3 ms |
| The longest commit of the schedule, 239,400 turns | 873 ms | 148 ms |
| As many turns without any repeat | 1,280 ms | 1,358 ms |

In three runs the middle for one turn was 6.8 to 7.8 ms before and 7.2 to 7.6 ms after, which is no difference. The last row was 1,280 to 1,354 ms
before, so the search for repeats costs a word that has none 6 % at most.

A jumbled solve of 727 twists, committed one by one, as many as the longest start state of [k2-expert-units.md](k2-expert-units.md) has, opens in
13.7 s (`a_scrambled_jumbled_solve_opens` in `c600-session/tests/persist_jumble.rs`). Its twists are replayed by the jumbling engine, which was not
changed. A lead for later: in 40 samples of its replay about a fifth of the time went into the table of all poses that the check for a finished solve
builds after an action (`follow_poses` in `c600-command/src/layer/completion.rs`).

## 6. No checkpoint

None was needed, so nothing is kept beside the journal and N9 holds by construction. A checkpoint would have to answer KN2.9 (nothing is reused from an
earlier revision), PS1.29 (labels alone do not show that a state is reachable) and the owner's reading of 18 November 2026, item 3 (what a reopen checks
again), and that needs the owner. No clause has to change for what is described here.

What is left of the opening is mostly the digests of the states (741 of them, 5 ms each) and the words that repeat nothing.

## 7. What ran, and what did not

- Ran, on Linux without a window: every test of `c600-kernel`, `c600-session` and `c600-command`; every test of the host (`c600-shell-host`), those of the
  lifecycle and the openings among them; the kernel's differential oracle (`tests/test_kernel_oracle.py`); the language package and scan checks. Tests
  that need a file that cannot be read or written ran as a user that is not root.
- Nine host tests fail on Linux, and none of them by this change. Four need Windows itself: `program_initial_start_requires_checked_runtime`,
  `program_restart_requires_checked_runtime`, `a_script_that_draws_nothing_leaves_the_panel_to_a_tree` and
  `repair6_script_holds_panel_and_takes_over_from_tree`. Five fail in the same way in the program before this change:
  `the_saves_are_a_folder_of_the_session_and_no_other` in `services.rs`, and in `solves.rs` `a_solve_that_is_open_somewhere_is_marked`,
  `an_entry_says_only_what_was_looked_at`, `only_the_folder_of_the_solves_is_read` and
  `last::a_solve_that_does_not_open_is_told_and_nothing_takes_its_place`.
- Did not run: anything on Windows or with a window, the opening on the owner's desktop or on the laptop of run 2, and a solve that a person or an
  agent made over many hours.
- The change is on a critical path, so it needs its one read by somebody who did not write it before it merges.
