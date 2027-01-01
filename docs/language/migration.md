# Migration outcomes: bringing a 0.4 session into 1.0

A 0.4 session moves one way into 1.0 (path B; owner, 2 October 2026). The importer `c600-import` reads a locked copy
of the 0.4 session database. It never writes to the 0.4 session folder. It converts what 1.0 can hold, records what it
cannot hold yet, writes and re-reads a `C600-MIGRATE` package, replays the head and every checkpoint it offers, and
publishes the result as a new 1.0 session. The contracts are chapter 05's PS3.1 to PS3.9 and the format packet's
FP.24 to FP.29. The full account of the build, with its review, is the
[LP6 exit packet](../progress/1.0/language-lp6-exit-packet.md), section 1.3.

Status: **as built for the owner's language-product freeze card.** Several outcomes below are LP6 readings or
departures that the card puts to the owner (exit packet, section 3). They are marked. Every result here is a headless
source or fixture result. The actual Windows lock, watch and publication path runs on the owner's machine, and none of
it is claimed here.

## Running it

```text
c600-import --source <folder> --destination <folder> --assets <folder>
            [--no-raw-copy] [--log <file>]... [--report <new file>]
```

- `--source` is the 0.4 session folder. It is read under the session lock and watched while it is copied. The
  original is never modified (`tests/test_path_b_import.py::test_source_folder_is_never_written`).
- `--destination` is the 1.0 session store. A second import keeps the previous generation
  (`tests/test_path_b_import.py::test_second_import_keeps_the_previous_generation`).
- `--assets` is the model folder. A 0.4 session of another model is refused before conversion, with
  `KN1:input.unknown_model` (`tests/test_path_b_import.py::test_f16_model_mismatch_is_refused_before_conversion`).
- The package keeps a raw copy of the 0.4 database by default. `--no-raw-copy` leaves it out, and then a session with
  anything that only the raw copy can keep is refused.
- `--log` carries a selected saved log's bytes, unexecuted
  (`tests/test_path_b_import.py::test_f8_selected_log_bytes_are_carried`).
- `--report` writes the report, which names every target's outcome: `converted`, `recorded` (kept in the raw copy,
  named, not converted) or `refused`.

## Exit status

| Exit | Meaning | Codes in the report |
| --- | --- | --- |
| 0 | Published | none |
| 1 | Refused, or confirmed not published | the stage's code: `KN1:input.unknown_model`; `PS3:input.source_preservation_unverified`, `PS3:busy.legacy_session_locked`; `PS1:input.persistence_format`, `PS1:input.digest_mismatch`, `PS1:input.noncanonical_value`, `PS1:resource_limit.persistence_size`, `PS1:resource_limit.word_expansion`, `PS2:input.persistence_version`, `PS3:input.checkpoint_replay`; `KN4:busy.session_locked`, `KN4:resource_limit.disk_full` |
| 2 | Invalid arguments: no report; prints `PS1:input.persistence_format` | none |
| 3 | The publication's outcome is unknown | `PS3:unknown_outcome.import_publication` |
| 4 | Published, but the requested report was not written | none |

An unknown outcome means exactly that: the import may or may not have published, and the store's read-only recovery
says which. It never means that the import failed. The [error catalogue](errors.md) gives each code's category and
retry.

## What each part of a 0.4 session becomes

| 0.4 data (PS3.3 target) | In 1.0 | Shown by |
| --- | --- | --- |
| Head and recipes | Converted: word and star steps with the 0.4 pre/post hashes, replayed with the 1.0 engine. A head that does not verify refuses the import. A star whose expansion passes the primitive ceiling refuses with `PS1:resource_limit.persistence_size`, with or without the raw copy | `tests/test_path_b_import.py::test_f1_linear_session`, `tests/test_path_b_import.py::test_ct_ps3_02_replay_hashes_survive_conversion`, `rust/c600-migrate/tests/convert.rs::lp6_12_a_star_over_the_primitive_ceiling_refuses_the_import_under_both_raw_copy_settings` |
| Checkpoints | Converted when the checkpoint's own path from the root replays and its full labels match, with the preferences it captured; otherwise recorded and kept in the raw copy, not offered | `tests/test_path_b_import.py::test_f10_abandoned_branch_checkpoint_verifies_by_its_own_path`, `tests/test_path_b_import.py::test_f10_checkpoints_restore_their_own_preferences`, `tests/test_path_b_import.py::test_f11_exchanged_labels_are_not_offered` |
| Protected orbits | Converted to an exact protection set. Any failure refuses the whole import, raw copy or not, so protection is never weakened | `tests/test_path_b_import.py::test_f14_failed_protection_publishes_nothing`, `rust/c600-migrate/tests/convert.rs::ct_ps3_04_live_position_locks_in_the_workspace_refuse_even_with_the_raw_copy` |
| Preferences | Typed values converted. A saved camera and unknown workspace data are recorded and need the raw copy (a reading the card confirms: 0.4 saves a camera whenever it moves, so most sessions need the default raw copy) | `rust/c600-migrate/tests/convert.rs::lp6_07_recorded_camera_and_unknown_empty_workspace_fields_need_the_raw_copy`, `tests/test_path_b_import.py::test_f13_unknown_workspace_section_needs_the_raw_copy` |
| Macro sets | Saved macros become `c600-macro` records in one set, each labelled as the solver's own, imported, with its 0.4 recipe as origin. Its effect and support are checked against the replay; other claims stay unverified. One invalid macro records its whole section; a recipe over a limit refuses. An empty library stays empty | `rust/c600-migrate/tests/convert.rs::ct_ps3_05_saved_macros_replay_to_the_expansion_of_their_legacy_recipe`, `rust/c600-migrate/tests/convert.rs::lp6_08_path_b_macros_carry_their_own_author_class_and_recipe_origin`, `rust/c600-migrate/tests/convert.rs::ct_ps3_04_one_failing_macro_records_its_whole_section`, `tests/test_path_b_import.py::test_f12_fresh_session_imports_zero_macros` |
| 0.4 twist keys and command keys | Recorded, each key named, with no guessed word. A command key that the alias table `en4-2026-11-05.3` would translate says so. 1.0's frozen format has no key-map family yet, so a later format and converter version converts them (exit packet, section 3) | `rust/c600-migrate/tests/convert.rs::ct_ps3_05_command_keys_cite_the_alias_pin_and_obsolete_bindings_are_never_guessed` |
| Filters | **Recorded departure** (exit packet, section 3): 1.0 has no filter form that holds 0.4's filter meaning yet. Every non-default filter (rules, named sets, filter sequences, the workspace's saved filters) is recorded and needs the raw copy, so without it the import refuses with `PS1:input.persistence_format`. The built-in default converts as implicit | `rust/c600-migrate/tests/convert.rs::lp6_14_non_default_filters_are_a_recorded_departure_that_needs_the_raw_copy`, `rust/c600-migrate/tests/convert.rs::legacy_fixtures_match_their_expected_outcomes` (the default) |
| Preview tokens and contextual checks | Never imported | `tests/test_path_b_import.py::test_ct_ps3_06_no_preview_token_or_contextual_check_is_imported` |
| Raw copy and logs | Carried as the options say | `tests/test_path_b_import.py::test_f2_scrambled_session_keeps_unoffered_branch_in_raw_copy`, `tests/test_path_b_import.py::test_f8_selected_log_bytes_are_carried` |

Every package the importer writes is read back by the format packet's frozen reference reader
(`tests/test_path_b_import.py::test_frozen_reader_reads_every_emitted_package`), and corrupt packages are refused by
it (`tests/test_path_b_import.py::test_f6_corrupt_packages_are_refused_by_frozen_reader`).

## Not in this build

- `c600-import` publishes an import and does not open it as a live session (exit packet, section 3, LP6-15). The
  program's own import does, with the journal and the protection set restored
  ([K2 import host](../progress/1.0/k2-import-host.md)).
- The converters for filters, twist keys and command keys come with a later format version.
