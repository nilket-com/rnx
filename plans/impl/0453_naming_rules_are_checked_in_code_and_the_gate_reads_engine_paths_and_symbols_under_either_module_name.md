# Implementation plan 0453: Naming rules are checked in code, and the gate reads engine paths and symbols under either module name

Plan:
plans/adr/0453_naming_rules_are_checked_in_code_and_the_gate_reads_engine_paths_and_symbols_under_either_module_name.md.

## Steps

1. Inventory on the published base 4971151f, read-only, handed
   over for review before any edit:
   - Problem 5's 63 code readers, each with file, line, what it
     matches (symbol, source path, panic location or selector)
     and its class under Decisions 4 and 5;
   - Problem 4's path-keyed data files, each classified live or
     frozen, with its hash;
   - the current naming debt, under Decision 3's keys.
2. Design note before any product edit, for review. It covers:
   - the naming check: its extraction for each language, its
     components, owners and kinds, the move rule with its pinned
     rename-detection settings, the exception format and the list
     of VM-bound owners;
   - the directory map: its format and where each reader loads
     it;
   - per-revision root resolution and its errors;
   - the role resolver and the multiplicity rule of each symbol
     reader;
   - the matrix of readers against artifacts and roles, each
     cell required or not applicable with a reason;
   - the pair harness: its pairs, builds and retained evidence,
     kept off tmpfs, and the committed procedure that produces
     the rehearsal commit, which the move record reuses;
   - the tool-recipe slot: its key, the approval's fields, and
     how the anchor check accepts the approval and refuses a
     stale one;
   - the text of section 2 and section 4 for both STYLE files;
   - the tests of the Controls, with their files.
3. Controls frozen before the change, in a test-only commit on
   4971151f. These are the planted names of Controls 1 to 3, and
   the path and symbol faults of Controls 5 and 6, with their
   expected outcomes as the accepted design note states them.
4. The change. It covers:
   - both STYLE files;
   - the check in `ci/execute_guard`, wired into the preflight
     with its committed baseline and exceptions;
   - the map;
   - each reader taught both roots, with Python edited in place.

   Formatting, Clippy, the guard's and the tools' tests and the
   preflight pass on nano.
5. Rehearsal on nano. The committed procedure makes the scratch
   move commit. The harness builds its artifacts, including the
   test binaries, and runs the matrix:
   - the full applicable reader suite on published/candidate,
     candidate/rehearsal and rehearsal/rehearsal;
   - the anchor against the rehearsal for the fixed-route
     contract only.

   Commands and output hashes are kept for the Results. The
   rehearsal commit is never published.
6. Anchor recapture on nano. It makes the new tool-recipe slot
   on the approved anchor bytes and launch, compares old and new
   tools on all 32 cases, and commits the approval. Then the
   fixed-route gate and the corpus run in both modes on the
   candidate.
7. Hand-off: the complete unsigned candidate commit with the
   command and result of every check.
8. Review, signing, one complete final on nano, Results.

## Results

Outcome: accepted. The naming rules are now checked in code, and
every reader of an engine path or symbol accepts either module
name. The naming check in `ci/execute_guard` runs in the preflight
before any product build. It rejects a new first-party name with a
banned component, and it holds existing names in a baseline that
may only fall. The committed map `ci/execute_guard/module-map.tsv`
names the two directories and the one file that the next record
renames: `experimental_core` to `execution`, `experimental_native`
to `native_backend`, and `experimental_column_primitives.rs` to
`column_primitives.rs`. No product source changed, and the gate
found the candidate equal to its base on all 32 per-record rows.

The candidate follows the design note accepted by both reviewers,
with its ownership and constant-operand refinements (DESIGN.md
4bdeb3ad):
- Vocabulary (`STYLE.md`, `rune/STYLE.md`). Section 2 of both
  guides gives one term for each layer, with a "Don't say" column:
  compile, runtime, execution engine, native backend, column
  primitives, legacy VM and built-in CLI. It keeps VM-bound names,
  including `stock`, until that code retires, and never calls
  shared runtime code legacy. Section 4 states what
  `ci/commit_subjects.py` enforces: `plan: adr NNNN` and `impl:
  adr NNNN` with the same number, and `fix:` only between closed
  records. Repeating the plan's title in the impl subject is a
  style rule.
- Naming check (`ci/execute_guard/src/naming.rs`). Names split
  into components at snake, kebab, Camel, acronym and digit
  boundaries, after stripping a raw prefix. A new name fails on
  experimental, fresh, new, old, stock, legacy, compat, shim,
  temporary, temp, tmp or a version suffix used as a generation
  label. The check counts only introduced names: Rust
  declarations, fields, variants, parameters, bindings, aliases,
  `mod` items and file and directory path segments; the covered
  string literals (CLI
  options, environment names, `export_name` and `link_name`); and
  declared names in Python, shell, C headers and Cargo manifests.
  A repeated reference never adds debt.
- Constructors. A receiver-free associated function named `new`,
  or starting with `new_`, whose declared return is `Self`, the
  impl type, or `Option` or `Result` of either, has its leading
  `new` exempt. `new_legacy`, `new_v2` and `new_new` keep their
  debt. This narrow rule replaces Decision 3's explicit entry
  for each constructor, by Claude and Codex agreement, so no type
  needs its own entry.
- Exceptions and baseline. `naming.exceptions.tsv` takes exact
  entries naming file, owner, kind, spelling, component, count,
  category and reason, and it refuses stale, unused, directory or
  glob entries. It is empty: no current name needs one. Existing
  `legacy` debt stays in the baseline, and a new `legacy`
  exception is allowed only under the two VM-bound owners listed
  in `naming.rs`. `naming.baseline.tsv` holds 5,432 keys in 542,952
  bytes, under a cap of 800,000. Each key is file, owner, kind,
  spelling and component. Retiring one occurrence edits one line.
- Move rule. Keys carry only into the file Git pairs with the old
  file as a rename. The pairing runs Git 2.53.0 with fixed settings
  (`-M50%`, no rename limit, no copies, no external diff or text
  conversion, C locale). Each old count is spent at most once. A
  copy, an unpaired add, a different owner and a second use all
  count as new. If the old path remains, the added path cannot
  inherit its debt; a clean addition is permitted.
- Path readers. Readers of the gate's fixed-route selectors and
  transitions, the measurement pins and the source and panic
  location matchers load the map and resolve the root of each
  revision. They refuse a missing, mixed or ambiguous tree. The 40
  canonical selectors and the 25 historical transitions keep their
  bytes; translation happens at lookup.
- Symbol readers. Each role resolves to exactly one symbol per
  binary under either root, nested type paths included. Sets and
  workload predicates keep their multiplicity, coverage and nonzero
  rules. Raw `nm` names and addresses are kept, and only comparison
  keys are translated. The canonical role keys keep the published
  spellings, so the existing captures stay valid without a second
  recapture. Mixed roots and collisions are refused before
  merging. No Python file was added.
- Inlined roles. Where a release build inlines a role
  (`column::plan::prepare` and `masked_float::run` with
  `never_canceled` in the rnx-polars CLI), the instance readers
  prove a unique owner. They derive the callee's source span from
  the revision's Git blob, pin the callee's body hash and bind its
  path to the module root. The complete reviewed set of line and
  column locations (20 and 13) and exactly one helper call must
  fall inside the owner's unaliased ELF extent, and a reference
  from the same file outside the callee's span is refused.
- Comparison constants. `i64_compare_identity.py` decodes the
  legacy-SSE `movd` (4 bytes), `por` and `pandn` (16 bytes) loads
  of a RIP-relative constant into an XMM register, in comparison
  symbols only. The whole operand must lie in one read-only
  `PT_LOAD` and one allocated, non-writable, non-executable
  `PROGBITS` section that agree on its file offset. The loaded
  bytes are compared. `executor_identity.py` keeps the strict
  default and refuses all three forms.
- Matrix (`tools/final/module-matrix/`). `readers.tsv` lists 85
  readers: Problem 5's 63 files (47 taught both roots, 16 live
  inputs the move edits) and 22 integration points found by
  following the data flow (16 both, 6 live). `data.tsv` classifies
  86 path-keyed data files: 24 live, and 62 frozen records with
  their SHA-256. `consumers.tsv` lists 1,507 live Rust lines in
  467 files, `selectors.tsv` 552 test selectors (451 exact, 47
  archive-exact, 47 current-exact, six filters and one required
  absence), and `pins.tsv` 228 measurement and Miri pins. These
  five tables give every pair cell as required or not applicable,
  with the reason. `move.tsv` is the inventory of the 821 paths
  the move renames (546 code, 275 payload).
- Rehearsal driver (`tools/final/examples/module_rehearsal.rs`).
  It makes the scratch move commit from `move.tsv` with `git mv`
  and the path rewrite, never touching a frozen record. The move
  record reuses it.
- Recipe anchor (`tools/final/src/recipe_anchor.rs`).
  `tools/final/nano-recipe-approval.json` binds the predecessor
  approval (248bef85) and capture (7b51e998), the changed tooling
  digests, the map, the new capture key (3871a447) and the receipt
  hash. The anchor check accepts the candidate's recipe only
  through it and refuses a stale approval. The anchor revision,
  prior slots and the policy are unchanged. Strix is untouched and
  is not qualified for this recipe.

Controls on the candidate:
- Controls 1 to 3. `ci/execute_guard/tests/naming.rs` and
  `ci/test_hygiene.py` reject `LegacyReader` outside a VM-bound
  owner, `fresh_audit_copy`, `runStock`, `engine_v2`,
  `--experimental-mode`, `RNX_NEW_ENGINE` and `temporary_dir`,
  with a planted hit for each language and declaration form. They
  reject `new_legacy`, `new_v2` and `new_new`, a deletion funding
  another file, a copy, an unmatched move and two declarations
  spending one count. They accept the constructors, repeated
  `Vec::new()`, references, the excepted upstream
  `new_from_index`, a persisted v2 decoder, `refresh_census`,
  `Temporary` with cleanup, Cargo's `fresh`, a listed VM use, exact
  and edited Git renames, and banned words in data, comments and
  prose. Stale, missing, wildcard, duplicate and overbroad
  exceptions fail.
- Control 4. The implementation recounted 5,432 keys and 542,952
  bytes on the published 4971151f, the plan 1d7ed76c and the
  candidate. The committed baseline round-trips, and the published
  tree passes.
- Control 5. Every required reader cell resolved its roles
  (Step 5). The positive selectors had nonzero discovery, and the
  retired negative had zero matches. Planted faults stop with
  named errors: a missing role, an ambiguous role, mixed roots and
  a collision. The family fixtures check missing and extra
  instances and an empty inventory, and further fixtures refuse an
  incorrect split and a zero workload.
- Control 6. Every required selector and transition cell resolved.
  All 62 frozen records matched their `data.tsv` hashes on the
  published/candidate, candidate/rehearsal and rehearsal/rehearsal
  pairs. A planted stale live path, a path under both names and
  a path under neither stop with named errors, as do the
  mixed-namespace, lookalike and wrong-import fixtures. A one-byte
  mutation changes the independent gap-corpus digest.
- Control 7. `ci/commit_subjects.py` passes on the signed plan and
  implementation, and its tests cover paired numbers, a misplaced
  `fix:` and the style-only title rule.
- Control 8 (Step 6). See below.
- Control 9. See the final, below.

Feasibility, in the impl plan's order:
- Step 1. The inventory (STEP1.sha256 2db0ae98) found Problem 5's
  63 files with 177 matching lines, and 22 further integration
  points, including loaders with no literal old root.
- Step 2. The design note was accepted by both reviewers. Steps 4
  and 5 refined it with the ownership proof, the comparison
  constants and the cross-revision rule below, each reviewed
  before use.
- Step 3. The controls were frozen test-only at 8bf0b044 on
  4971151f, with the deliberately failing pre-change cases.
- Step 4. The tools-only candidate d32abecf changes no product
  file. Formatting, Clippy, the guard's and the tools' tests and
  both preflights passed.

Step 5, the rehearsal, ran on nano with the published 4971151f
(P), the candidate d32abecf (C), the scratch move be77f15a (R,
never published) and the approved archived anchor 48fe3b15 (A).
All 7,195 required cells passed under the agreed rules: 4,521
consumer lines, 1,653 selectors, 498 pins, 264 reader cells and
259 data cells (MANIFEST 00582314, 5,333 files; RESULT
b9ae27e3). Across P, C and R, readers compare by role. Inventories,
sizes, multiplicities, the duplicate and unreviewed sets and the
resolved streams must be equal after translating only typed code
targets and source file names through the map. Raw address and
spelling differences are reported, and each must be attributed.
The 19 shifted instances under 16 keys follow the linker's order
of mangled names. The `fmt` functions of `BinarySymbol` and
`UnarySymbol` change only their module token, from
`17experimental_core` to `9execution`, which moves them after
`7runtime`. Changes in the padded slots preceding each instance
account for all 19 shifts, and the two `fmt` bodies
match except for two RIP-relative LEA displacements each
(SHIFTS.tsv cebd34c2). Claude and Codex agreed the study rules
for R4, R10, R41, R42, R45, R48 and the anchor pair below, and
Gemini reviewed each. The rules changed no threshold, score or
historical verdict. The reader additions they rest on, R41's
comparison-only decoder and R42's and R45's owner proof, are part
of the candidate's readers. The strict default decoder in
`executor_identity.py` and the historical checks are unchanged.

Three earlier rehearsals stopped, and this one paused once:
- The first stopped on R53. The candidate's `simd_shape.py` looked
  up the moved count kernel under the old prefix without
  translating it. The reader was fixed.
- The second stopped on R42 and R45, the third on R41, and this
  one paused on R4 before continuing under its rule. Each of these
  readers already fails on the published build.

The following five published checks failed on their real study
inputs at 4971151f:
- R4. The CK1 isolated build of `experimental_column_primitives.rs`
  with `--test -Dwarnings` fails with nine dead-code diagnostics
  covering twelve definitions, because the file alone lacks the
  crate's callers. The rehearsal ran it with `--force-warn=dead-code`
  and required exactly those diagnostics and spans, no other
  warning, and the same 23 passing tests on each build.
- R41. The published reader refuses the `movd` constant load, the
  same form on P, C and R. The candidate's decoder resolves 108
  comparison operands on each binary, with equal bytes.
- R42 and R45. Their roles are inlined on P, C and R alike, so the
  rename does not change inlining. The historical frame checks
  still record their failure, and the owner proof runs alongside
  them.
- R48. The frozen `tools/column/0223_shapes.json`, last changed at
  the 0223 implementation 8fd1e8f4, differs from current code in
  the same six functions on P and R. The pin is unchanged, and the
  normalized instructions of all seven roles are identical across
  P, C and R.

R10's historical 357-instruction qualification is false on every
build, on the installed engine and on the dedicated harness alike.
The harness measured `iterator_next` at 206 and 202 instructions
(one and sixteen codegen units), each with 36 self branches, and
no allowance was transferred. In all 72 harness traces the core
and backend counts and calls match by role within each workload,
mode and codegen configuration. The
strict Miri manifest check fails on P and C with 48 stale hashes,
and on R with 75. The 27 extra rows are the seven files the move
rewrites. A per-record source check with A as its base is refused,
because A predates the policy file. Instead, all 40 selectors were
hashed at A and R, the 25 transitions were each checked at their
recorded baseline, and they form unique chains from A to R over
eight changed items, with no entry unused.

The fixed-route accounting of R against C changed only outside
rnx's own code, which counted the same on every row:
- Dispatch fell by 2,002 dynamic and 6 other instructions in each
  mode. `std::rt::lang_start_internal` calls `pthread_getattr_np`,
  which reads `/proc/self/maps` up to the stack. Under Valgrind,
  `pthread_getattr_np` made 52 calls each to `getline` and
  `sscanf` on P and C and 51 on R. Native snapshots all had 32
  lines before `[stack]`.
- Fourteen native-on setup tables charge 8 fewer instructions to
  `memcmp`. Cranelift's `Configurable::set` compares the same five
  bytes, `speed`, on every build. glibc's `__memcmp_avx2_movbe`
  tests `((a | b) & 0xfff) > 0xfe0` on the two addresses. On P
  and C that value is 0xfef, which takes the page-boundary path
  (27 instructions); on R it is 0xaff, the short vector path
  (19).
- Four `awfy_permute` rows report the shared
  `RawVec::try_allocate_in` body under its other alias name
  (`ItemStorage` or `Frame`). Both names alias one 186-byte body.

The move record must refresh the Miri pins of its seven rewritten
files and recapture the four role identities (runner, engine,
file helper and worker), which change on R only.

Step 6 ran on nano. The first setup attempt stopped before any
anchor build or measurement: a fresh clone lacked the original 0426
implementation f1896ac0, which a successor check reads, because
publication replaced it with its docs successor. The objects of
f1896ac0 and of the original 0452 implementation 369b0269 were
imported from the Step 4 repository, and both docs successors
verified. The recapture then ran once. The new slot 88ab499e
captured the approved anchor bytes with the same launch. Old and
new tools agreed in all 32 cases, in roles, phase counts and
function tables (EQUALITY c69199c0, receipt 38364263). The
approval (156a944a) is the only change from d32abecf to the
candidate 8744372e.

The gate, on nano, for 8744372e: all 32 per-record rows equal
their base in W and T, in every phase and in dispatch, and all 32
cumulative rows pass against the anchor (RESULT ffb49c3c). A
scratch post-check after the gate first misread the relocation
summary as a list of phase rows. The receipt was intact, and the
corrected check confirms zero added relocations; the gate ran
once. The corpus passed all 118 programs in each mode (8bdc5799).

The first signed candidate, 6158460d (the tree of 8744372e,
a9543ed0), failed its complete final on nano. FINAL-v1 stopped at
the `python-list` stage after 1,939 s. The candidate had added one
test each to `test_callgrind.py` and `test_control_proof.py`
without raising their declared counts in
`rune/tools/xtask/src/measure_checks.rs` (4 to 5 and 3 to 4). With
the counts corrected, the final's own route test failed next,
because its temporary copy of the tree omitted
`ci/execute_guard/module-map.tsv`, which `callgrind.py` loads at
import. The replacement b3de8bc0 changes only those two counts and
adds the map to that test's copied files. Neither file is a recipe
input, so the approval and the recapture stand. Before signing,
the final's controls (446 tests), the xtask tests, the
`python-list` stage, all 155 measurement cases and the Python
suites of the touched directories passed on the exact tree.

The signed replacement c5048e8e has the tree of b3de8bc0
(76d276ef). The complete final on nano, FINAL-v2 on the signed
c5048e8e, passed all 113 checks in 3,561.7 s (RESULT 989ac29b).

Follow-ups, unnumbered:
- Isolated tests for the twelve uncovered definitions, including
  the four that write to uninitialized memory, restoring the
  strict CK1 build. They date from 0213 (a2347855: both
  `sub_pair`), 0215 (bce96e3b: `capacity`, `fused`, `floats`,
  `pair`) and 0229 (4773db17: `zero_masked_block`,
  `masked_block`, `masked_all_pair_uninit`,
  `masked_all_constant_uninit`, `masked_constant_uninit`,
  `masked_pair_uninit`).
- An inventory of which readers a final runs on release binaries
  and which it tests on fixtures only, starting with
  R4, R41, R42, R45 and R48 and the 0223 pin.
- The 48 stale Miri manifest hashes on main.
