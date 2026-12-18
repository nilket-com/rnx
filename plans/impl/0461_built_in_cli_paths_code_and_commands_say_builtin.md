# Implementation plan 0461: Built-in CLI paths, code and commands say builtin

Plan: plans/adr/0461_built_in_cli_paths_code_and_commands_say_builtin.md.

## Steps

1. Map on the published base f933fd75, read-only, handed over for
   review before any edit. It lists:
   - every tracked file outside `plans/` that contains "stock",
     with its whole-file reason or, for every other file, every
     occurrence by line with its kind and its verdict;
   - every historical literal the candidate adds or moves, with its
     path, location, reason and consumer;
   - every reader of each moved path, and whether it resolves the
     path in another revision;
   - the feature's sites and configurations, the commands, the
     public functions and their callers;
   - the ABI sites with the exported symbol sets, and the persisted
     values;
   - the changed identity inputs and the predicted `inputs.tsv`
     diff, the pin proof, the Miri pins, the naming baseline delta
     and the test-name changes;
   - the design of the layout steps, with their negative controls.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied and
   the layout steps, proven inside the existing test
   `export::tests::manifest_approval_follows_export_layout`. On
   nano, these pass:
   - formatting, Clippy, the guard's and the tools' tests, the
     preflight and `ci/commit_subjects.py --development`;
   - the final's controls and `python-list`, the engine image's
     controls, the affected library tests, the feature
     configurations and commands of Control 6, `cross`, and the
     measurement cases.

   A compile-only sweep of every configuration the final builds for
   a touched package, with dependency info, covers every touched
   Rust file.
3. On the exact unsigned candidate, on nano: Controls 1 to 7,
   including the three historical exports; then the identities,
   the gate and the corpus. Commands and output hashes are kept for
   the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. The built-in CLI's names now say "builtin": the
three paths moved to `engine/image/src/builtin.rs`,
`engine/image/tests/builtin.c` and
`engine/image/tests/builtin-file.sh`; the feature is `builtin-cli`;
the commands are `rnx-project image builtin` and `rnx project image
builtin`; and the public functions are `dispatch_builtin`,
`mark_builtin_runner`, `is_builtin_runner` and
`Context::image_builtin_surface`. No alias remains. The ABI names,
the `stock-file` helper protocol, the persisted values and the
VM-bound names keep "stock", as Decision 2 requires. The export
check decides one layout depth and admits exactly the four layouts
of Decision 5. As Decision 6 expected, all four identities changed,
and the gate counted every per-record row the same. Control 6 holds
in a form the three agents agreed during the record; see below.

The map (Step 1) has the ID 8cc3d776, the SHA-256 of its
`SHA256SUMS`. Claude and Gemini accepted it before any edit. It was
written against plan v2 64dcbdf9; the accepted plan d5abd0f3
changed only the two documents' file names, both headings and the
implementation plan's link to the ADR, and `rebind.json` (3acec29f)
binds the map to it. The candidate applies the map unchanged:
- On f933fd75, "stock" in any case appears 23,025 times on 19,852
  lines of 594 files outside `plans/`. 535 files stay whole. The
  other 59 list every occurrence: 178 are renamed, 59 retire with
  their naming keys, and 7,661 stay.
- `historical.tsv` adds six literals that older layouts need: the
  prior image path in `export-identity.sh`, `export-repro.sh`,
  `export_identity.rs` and `export.rs`, and in `export.rs` the
  prior R feature string and the prior watcher.
- The commit changes 50 files, none under `plans/`. Git detects the
  three moves at 98%, 86% and 100% similarity.
- Two listed test names change:
  `http_server::tests::stock_only_refusal_precedes_opening_the_source_or_building_extensions`
  and the ignored measurement
  `http_server::worker::measurements::stock_slot_pool_startup_cost`
  now begin with `builtin_`.

Controls on the candidate, unsigned 4c81a691:
- Control 1. Outside `tools/final/src/export.rs` and
  `tools/final/src/export_coverage.rs`, the two files the map left
  to the layout design, all 48 projected files match the map's
  hashes. Claude reproduced the candidate's tree from its own
  replay of the map, and Gemini checked the 48 hashes.
- Control 2. `git grep -i stock` outside `plans/` finds 22,794
  occurrences on 19,664 lines of 566 files. This equals the map's
  residue as a multiset of path and text, including the six
  historical literals, and all 535 whole-file stays are
  byte-identical.
- Control 3. The engine's seven, the helper's one and the installed
  client's zero defined dynamic symbols equal f933fd75's, as do the
  image's five ordinary and six observed symbols. The header
  changed only in a comment; its declarations and layout assertions
  are unchanged (`exports.json` 35f448ef).
- Control 4. The base slice hashes to 2e41c5e1 and the candidate's
  to the committed 02cb9a09. Substituting `stock_dense` back for
  the two `include_dense` gives 2e41c5e1; Claude recomputed all
  three. The registry-only refresh returned the manifest unchanged.
- Control 5. `approve_roles` checks the three steps newest first
  and returns one undo depth, which drives the manifest projection,
  `options`, the post-build tool check and the coverage audit. A
  step that is undone while a newer one is not is refused as out
  of order. `export::tests::manifest_approval_follows_export_layout`
  approves the four layouts at depths 0 to 3. It refuses partial
  and out-of-order undos, mixed manifests, a path at both names or
  neither, a directory, symlinks, a near name, a missing, extra or
  duplicated row, wrong order, a trimmed final newline, and a
  changed role, kind or mode. It also refuses a feature list, E
  read or watcher from the other side of this record's step, and a
  missing, duplicate, extra or wrong watcher. The candidate's
  controller exported f933fd75, 5626ae96 and 4971151f at depths 1, 2
  and 3. The first two match the identities of the 0460 and 0459
  Results; the third matches the 0452 Results and its own
  controller's export. f933fd75's export coverage is 98f08f63, the
  same as 0460's final.
- Control 6, in a changed form. The root package builds and passes
  its tests with default features (768 passed, 10 ignored). With
  `builtin-cli` alone and with no default features it builds, but
  the same 11 tests fail in each. The same 11 fail on f933fd75 with
  `stock-management` alone and, separately, with no default
  features. After the map's renames and a normalization that strips
  checkout roots and trailing newlines, drops thread IDs and sorts
  by name, all four lists of test names, panic locations and
  messages hash to fe1a4b33 (`comparison.json` ac06dbb6). Each
  test assumes allocation accounting, which both configurations
  compile out: two library tests of the ceiling latch, one in
  `tests/env.rs`, six REPL tests that wait for a tracked figure or
  a ceiling, and two Python worker checks that expect an
  `over_ceiling` failure.
  The final runs only the root library's `column::` tests without
  default features and never builds `builtin-cli` alone, so the
  failures went unseen. Fixing the tests is not naming work, so
  Claude, Codex and Gemini agreed to leave them unchanged here, to
  hold Control 6 as equality with the base, and to fix them in the
  next record. The same piped REPL input under
  `RNX_MEMORY_CEILING=1` made the default binary refuse `40 + 2` at
  the ceiling, while each reduced binary reported accounting
  disabled and answered 42 (`ceiling.json` f028a035). Cargo refuses
  `--features stock-management`. `rnx-project image builtin` and
  `rnx project image builtin` each built an image package from a
  fresh engine bundle, `recipe.kind` stayed `stock`, and `image
  stock` printed the usage line naming `image builtin` in both.
- Control 7. The spellings, values and bytes of Decision 2 are
  unchanged against f933fd75, and the 0452 fixture still hashes to
  6114e990. `ci/hygiene.py` passed on the candidate and with
  `--revision f933fd75`.

Checks before hand-off, on nano: development subjects, formatting,
Clippy, the preflight, the naming guard, the guard's 15, xtask's
56, the final's 447 tests and controls, `python-list`, `cross` and
all 155 measurement cases passed (`binding.json` dbc6c3fd). The
project tool passed 111 tests, the root library 440, the REPL 26
and the REPL with `test-support` 27. The Rune library passed 649
legacy, 2,073 execution-serde, 2,431 native and 2,401 optimized
tests and the four `embedding-inventory-doc` tests. A compile-only
build of 57 configurations covered all 28 touched Rust files, and
the compiler's dependency files list them. Each side has 265
listings with 10,930 entries, 816 ignored; only the two reviewed
names differ, and all 68 filtered subsets and the seven default
doctests are unchanged (`discovery/RESULT.json` 481f7a94). All 98
Miri pins are unchanged.

Naming. The recount equals the committed baseline at 4,123 keys
and 4,261 occurrences, down from 4,151 and 4,290: 28 keys retired,
the seven ABI keys of the moved image module changed path, and
`naming.exceptions.tsv` is empty.

Identities (`identity/manifest.json` a7e3b083). 26 inputs changed,
and `tools/identity/inputs.tsv` moved the E row of the image module
from row 13 to row 10 of 808 with its role, kind and mode. The
engine, helper, runner and worker identities reproduce
independently, match every interface that exposes them, and all
four differ from f933fd75's. In bytes (`identity/components.json`
3fc9f89f), the engine went from 13fb0150 to 06be6152, the installed
`rnx` from e15186ce to ffb50b0f and the worker's ready ID from
ffbc94b5 to 96ad1545. The bare helper stayed 7fff618d.

The gate, on nano: all 32 per-record rows against f933fd75 and all
32 cumulative rows against the anchor pass with the ordinary bands
under the 0453 approval, with the anchor from cache, no recapture
and no timing (RESULT c9dbad7b). Every per-record row is equal in W
and T in every phase and in dispatch (`gate-review.json` 42b66b79).
Codex's stricter comparison of the unscored raw profiles found an
outer difference of W −6 and T −2,202 in each native mode. All of
it lies inside the startup stack query the gate excludes, where
glibc parses the process's memory map; the rnx subtotal is
unchanged. The corpus passed all 118 programs in each mode against
that gate (CORPUS 7140ae70).

The signed a84da024 has the tree of 4c81a691 (f142d9e0) and the
plan d5abd0f3 as its parent; Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed a84da024,
passed all 113 checks in 3,661.6 s (RESULT ae2cfee4). Its export
coverage (3ebc62c2, byte-identical to the coverage of Codex's
controller export of the candidate) reproduced all four candidate
identities, and its `candidate-EXPORT.json` (a9fcdb32) matched the
three identities it exposes. Its fixed-route gate (RESULT cab07248)
passed all 32 per-record rows against f933fd75 and all 32
cumulative rows against the anchor 48fe3b15, with its capture
3871a447 from cache, and every per-record count equal, dispatch
included. Its `final-controls` check ran
`export::tests::manifest_approval_follows_export_layout`, and its
`package-xtask` check ran
`miri::tests::committed_manifest_matches_fixture_sources`; both
passed.

Follow-ups, unnumbered:
- Next record: the root tests hold in every supported feature
  configuration, and the final runs the reduced configurations.
  Then legacy VM retirement.
- Not placed: the ABI's `stock` names at the next ABI version, the
  helper protocol with versioned rules, the persisted values with a
  format version, and retiring older export layouts. `export.rs`
  names the prior image path, feature string and watcher for as
  long as older layouts must export.
- The follow-ups of 0453, 0454, 0459 and 0460 stay open.
