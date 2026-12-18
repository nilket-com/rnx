# Implementation plan 0460: Code and paths spell catalog and the missing-method wording check drops its record code

Plan: plans/adr/0460_code_and_paths_spell_catalog_and_the_missing_method_wording_check_drops_its_record_code.md.

## Steps

1. Map on the published base 5626ae96, read-only, handed over for
   review before any edit. It lists:
   - every "catalogue" outside `plans/`, by file and line, with
     its kind and its verdict, rename or stay with the reason;
   - every reader of each moved path, and whether it resolves the
     path in another revision;
   - the missing-method sites: the declaration, the re-export, the
     `#[path]` include, both callers and the test;
   - the changed RE and R files and the predicted `inputs.tsv`
     diff;
   - the Miri pins that change, and the naming baseline delta;
   - the design of the compatibility rule, with its negative
     controls.
   The reviewed map and its hash stay in scratch.
2. The change, one unsigned commit on the plan: the map applied,
   the generated module regenerated, and the compatibility rule,
   proven inside the existing test
   `export::tests::manifest_approval_follows_export_layout`. On
   nano: formatting, Clippy, the guard's and the tools' tests, the
   preflight, `ci/commit_subjects.py --development`, the final's
   controls and `python-list`, the affected library tests and the
   measurement cases pass. A compile-only sweep of every
   configuration the final builds for a touched package, with
   dependency info, covers every touched Rust file.
3. Controls 1 to 5 on the exact unsigned candidate, then the
   identities, the gate and the corpus on nano, with commands and
   output hashes kept for the Results.
4. Hand-off: the complete unsigned candidate with the command and
   result of every check and the attribution of any per-record gate
   difference.
5. Review and signing. The signed commit is checked to have the
   reviewed tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. Paths and code now spell "catalog": the three
Rust modules moved to `catalog.rs`, and the public paths became
`rnx_final::catalog`, `selection::catalog_check`,
`contracts::shared_catalog_check` and
`rnx_polars::generated::catalog` with `CATALOG`. The missing-method
module is `execution::missing_method_wording`, and its predicate
`is_missing_method_wording_change(generic_message, named_message)`.
No alias remains. The export check admits exactly the three
manifest layouts of Decision 4. As Decision 5 expected, all four
identities changed; the engine and the bare helper stayed
byte-identical, and the gate counted every per-record row the same.

The map (Step 1) has the ID 2d8758b6, the SHA-256 of its
`SHA256SUMS`. Claude and Gemini accepted it before any edit, and
the candidate applies it unchanged:
- It lists 344 occurrences of "catalogue" on 318 lines of 91 files
  outside `plans/`. 301 change: 127 in public module paths, 20 in
  public functions, 11 in public constants, 57 in private names,
  15 in private modules, 30 in prose, 26 in locals, and 15 in
  paths, private functions, tests and diagnostics. 43 stay: 13 in frozen witness
  payloads, 10 in the probes that read historical commits, six
  receipt keys, six witness names and their lookups, the native
  contract error and its substring assertion, three in frozen
  gap-hunt notes, the two STYLE counterexamples and the 0133
  finding.
- The commit changes 82 files outside `plans/`, four of them
  moves that Git detects at 74% to 99% similarity.
- The missing-method module keeps its evidence token
  `d1-missing-method` at all seven sites, since receipts carry it.
  Its test keeps its name; only its module path changes.
- Eight listed test names change. Six change only by their module
  path, one only by its own name (`catalogue_names_the_clones`
  became `catalog_names_the_clones`), and one by both
  (`catalogue::witness::the_catalogue_keeps_inherited_gates_and_early_lints`).
  The wording test counts twice, once in the Rune library and once
  in xtask, which compiles the file through `#[path]`.

Controls on the candidate, unsigned 7186aa2a:
- Control 1. The candidate's delta from the plan 9db0ba68 is the
  map applied and the compatibility rule. After the four moves in
  `paths.tsv`, applying the map's `rename.diff` to the plan
  reproduces all 81 projected files, and the result differs from
  the candidate only in `tools/final/src/export.rs`, the one file
  the map left to its design; Claude checked this independently.
- Control 2. On the candidate, `git grep -i catalogue` outside
  `plans/` finds 44 occurrences on 42 lines in 24 files, equal as
  a multiset of path and text to the map's prediction. The one
  line beyond the base's 43 stays is the historical path that
  Decision 4 needs, `PROJECT_BEFORE` in `export.rs`, named once
  for the rule and its test. `WORDING_BEFORE = "d1_message.rs"` is
  the other historical literal there.
- Control 3. The updated generator rewrote the module from the
  local Polars 0.55.2 adapter inventory and then passed `--check`.
  All 4,940 `CATALOG` and 131 `CONSUMING` tuples equal the base's
  in order and bytes.
- Control 4. `approve_roles` derives each expected manifest from
  the controller's own bytes and compares the submission without
  sorting it. It reads the two file pairs on disk, requires
  exactly one regular file per pair and both on the same side, and
  allows the prior pair under either root layout and the current
  pair only under the current roots.
  `export::tests::manifest_approval_follows_export_layout`
  approves each of the three layouts with real files, refuses the
  six crossings of manifest and disk, and refuses half moves on
  disk and in sorted manifests, both names or neither, a
  directory, a symlink (dangling, to a file, or at an ancestor), a
  near name, duplicates, wrong order and a changed role, kind or
  mode. The role tables reproduced from the candidate match those
  of 5626ae96 and 4971151f.
- Control 5. The 20 excluded files are byte-identical against
  5626ae96, including the five witness payloads, the Miri
  manifest, the recipe approval, both STYLE guides, the historical
  probes and the module map. No file under `plans/` changed except
  this record's two documents. `ci/hygiene.py` passed on the
  candidate and with `--revision 5626ae96`.
- Control 6. See the final, below.

Checks before hand-off, on nano: development subjects, formatting,
the static and full preflight, the naming guard, the guard's 15,
xtask's 56, the final's 447 tests and controls, `python-list` and
all 155 measurement cases passed (`binding.json` 6d2fb5eb). The
project tool passed 110 tests, Candle 81, Polars 104, the
generator 55, the root library 440, the REPL 26 and the REPL with
`test-support` 27. The Rune library passed 649 legacy, 2,073
execution-serde, 2,431 native and 2,401 optimized tests and the
four `embedding-inventory-doc` tests. The final's diagnostic
comparison found no warning added or removed for the generator,
Candle, Polars or the project tool. A compile-only build of 57
configurations covered all 75 touched Rust files, and the
compiler's dependency files list them. Each side has 265 listings
with 10,930 entries, 816 ignored; only the eight reviewed names
differ, and all 68 filtered subsets and the seven default doctests
are unchanged (`discovery/RESULT.json` 181dc0cd). The manifest
checks validated all 98 Miri pins in 78 groups; no Miri field
changed.

Naming. The recount equals the committed baseline at 4,151 keys
and 4,290 occurrences, down from 4,153 and 4,292: the two
parameter keys of the old predicate retired, the moved files'
keys changed path, and `naming.exceptions.tsv` is empty.

Identities (`identity/manifest.json` 9e7a8706). Four RE and seven
R inputs changed, and `tools/identity/inputs.tsv` moved its two
rows with their roles, kinds and modes. The engine, helper,
runner and worker identities reproduce independently, match every
interface that exposes them, and all four differ from 5626ae96's.
In bytes (`identity/components.json` 81bef81a), the installed
`rnx` went from daac6406 to e15186ce and the worker's ready ID
from 60d0c308 to ffbc94b5. The engine stayed 13fb0150 and the
bare helper 7fff618d.

The gate, on nano: all 32 per-record rows against 5626ae96 and all
32 cumulative rows against the anchor pass with the ordinary bands
under the 0453 approval, with the anchor capture 3871a447 from
cache, no recapture and no timing (RESULT 410e0f99). No
per-record difference needed attribution: every row is equal in W
and T in every phase and in dispatch (`gate-review.json`
c154c134), and no inner function's self count changed. The corpus
passed all 118 programs in each mode against that gate (CORPUS
e36a4fdc).

The signed 84c6da8a has the tree of 7186aa2a (f06c38d0) and the
plan 9db0ba68 as its parent; Claude checked both before the final.

The complete final on nano, FINAL-v1 on the signed 84c6da8a,
passed all 113 checks in 3,537.5 s (RESULT bf1c95b1). Its export
coverage (98f08f63) reproduced all four candidate identities, and
its `candidate-EXPORT.json` (b7ce63bd) matched the three
identities it exposes. Its fixed-route gate (RESULT 69c9300e)
passed all 32 per-record rows against 5626ae96 and all 32
cumulative rows against the anchor, with every per-record count
equal, dispatch included. Its `final-controls` check ran
`export::tests::manifest_approval_follows_export_layout`, and its
`package-xtask` check ran
`miri::tests::committed_manifest_matches_fixture_sources`; both
passed.

Follow-ups, unnumbered:
- Decision 11's records, in order: the built-in CLI's `stock`
  names; legacy VM retirement, which removes the wording check
  with its callers if nothing else uses it by then.
- The receipt key `catalogue`, the two witness file names and the
  native contract error keep the old spelling, for the reasons
  Problem 2 gives. `export.rs` names the two pre-move paths for as
  long as older layouts must export.
- An extra Clippy probe of the Polars generator with
  `-D warnings` fails on warnings that predate this record; the
  final's own lint comparison is unchanged.
- The follow-ups of 0453, 0454 and 0459 stay open.
