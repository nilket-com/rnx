# Implementation plan 0489: Bytes is a method receiver on the execution engine

Plan: plans/adr/0489_bytes_is_a_method_receiver_on_the_execution_engine.md.

## Steps

1. Map on the published base 5c604854, read-only, with everything
   Control 1 asks for. Both reviewers accept it before any edit. The map
   and its hash stay in scratch.
2. The receiver, the certificate and the ten adapters, one unsigned
   commit on the plan. On nano, stopping at the first failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight and `ci/commit_subjects.py --development`;
   - the exact exports, with the list of scored bodies that changed and
     the cause of each;
   - the differential, the compiled-code digests, the engine tests, the
     context tests, both stack headroom tests, the frame bounds and the
     allocation comparison;
   - the guard's tests, the Rune library's tests in every configuration
     the final runs for it, the root suites, the final's controls, the
     engine image's controls, the adapters, `cross` and the measurement
     cases;
   - a compile-only sweep of every configuration the final builds for a
     touched package, with dependency info, that covers every touched
     Rust file.
3. On the exact unsigned candidate, on nano: Controls 3 and 4, the
   identities, the gate, the startup measurement of Decision 6 and the
   corpus. Commands and output hashes are kept for the Results. No log
   is overwritten: each step writes to its own directory.
4. Hand-off: the complete unsigned candidate with the command and result
   of every check and the attribution of each gate difference.
5. Review and signing. The signed commit is checked to have the reviewed
   tree and parent.
6. One complete final on nano, then Results.

## Results

Outcome: accepted. `Bytes` is a method receiver on the execution engine.
A call on a value of unknown type now accounts for byte strings, either
with a proof that `Bytes` has no such method or with one of ten
certified adapters. As planned, no file changes its engine, since a file
still cannot bring a live byte value to these calls, and the next record
opens that. Every program of the differential gives the forced legacy
result. Starting `rnx` costs 0.39% more instructions, against a limit of
1%. One complete final passed all 115 checks.

### Plan, map and change

Gemini and Codex held the first draft, ae0bafc7 (seq 57055 and 57058).
It missed the ninth name at risk, `from_vec`, named the wrong provider
for `reserve`, and was unclear on argument counts and resource limits.
Codex held the second, 3425b51a (seq 57070), on custom contexts, trait
names and frame slots. Both accepted the third, f51cacbc (seq 57079 and
57083).

The map (Step 1) has the ID 29e11b5a, the SHA-256 of its `SHA256SUMS`;
`MAP.md` is ee92bb9f. Claude and Gemini accepted it (seq 57094 and
57100). It froze 1,691 programs per native request on 5c604854 with
their forced legacy results from the oracle `legacy_file_oracle_stock`,
100 observations on live values, 936 compilations and the base's startup
count.

The change, unsigned 0547de45 (tree 3ba9e2a9), touches the 19 files the
map names, with 1,467 lines added and 47 removed:
- `function/methods.rs` and `compile/context.rs` hold the receiver and
  the certificate: fixed-size bit masks over 23 original registrations,
  computed without a heap allocation.
- `execution/code/missing_methods.rs` and the two files under `lower/`
  that emit these calls choose between the absence proof and an adapter.
  An upgraded call reuses the slot of its lookup key, so no frame
  widens.
- `execution/execute/literal_bytes.rs` and
  `execution/heap/literal_bytes.rs` hold the adapters. `is_empty` uses
  the existing object instruction.
- `execution/receiver_domain.rs` lets `Bytes` be a receiver and still
  refuses a script or host type that claims its hash.
- The other files hold tests, one new test of the routes and the Miri
  fixture digests.

### Stops and corrections

| Attempt | Evidence | Cause | Correction |
| --- | --- | --- | --- |
| e51b4b14 | `step2/STOP.md` | Clippy, an unused value in the build without execution | The value is consumed there |
| a2a3f23d | STOP cc59ed8c, review seq 57107 | A test waited for a halt where the engine has no charge point. Claude's review found the two product defects below | Both fixed, the test given a real charge point |
| 98371b98 | `step2b/naming-attempt` | The naming check, a test variable | Renamed |
| 8fdcb91f | STOP aec77d2b | A test built a store with zero entries, which its constructor refuses | The test expects that refusal |
| 0547de45 | STOP 98de12b4 | The allocation comparison, below | The prediction corrected, the commit unchanged |

The review of a2a3f23d found that a type could claim the hash of
`Bytes`, because the check read the shorter of the two lists. Three
tests failed on that commit and confirmed it; the focused run had not
included them, and now does. It also found that `extend_str` copied the
whole byte string even when the text fit in the spare capacity, so
repeated appends would have been quadratic. Appends that fit now stay in
place: 4,000 appends of one byte reallocate ten times. Last, an adapter
was bound before the other receivers had been checked, and Gemini found
the same order in the direct `is_empty` path. Both now bind after the
check.

Decision 6 and the map were wrong in one prediction, that compiling the
scored workloads allocates exactly as before. Decision 3 makes `Bytes` a
receiver, so each method name called on an unknown value records one
more absence, eight bytes, which is checked again against the runtime.
Sieve has two such names and Permute four. The one allocation that holds
these proofs grows from 1,744 to 1,760 bytes in the four Sieve
compilations and from 3,488 to 3,520 in the four of Permute. Claude and
Gemini agreed to exactly these eight sizes (seq 57171 and 57180), with
no tolerance. The expected stream was frozen (1329a712) before the
comparison, and the other 111,586 of its 111,594 events are unchanged.
No charge against a limit changes.

### Controls

Controls on 0547de45 (Step 2 seal ed113673; hand-off `SHA256SUMS`
03fcbdb9, `HANDOFF.md` 752137a2):
- Control 1. The map, above, with the one wrong prediction.
- Control 2. Differential. All 1,691 programs in each native request
  keep the base's engine and first refusal and give the forced legacy
  result. The 100 observations on live values match. Of 924 compiled
  programs, 395 that must not change have the base's exact digest. The
  other 529 were inspected: 13 are identical, 189 add only an adapter's
  entry, and 327 turn a certain failure into a call. Twelve programs in
  custom contexts now refuse with `Method`, as the map predicted.
- Control 3. Scope. The change stays within the map's 19 files. All 51
  core examples keep their engine, stdout and exit in both native
  requests (`step1/core.tsv` cddfe698). The corpus passed all 118
  programs in each mode (CORPUS a765a960). The defined dynamic symbols
  equal 5c604854's.
- Control 4. Exclusions. No file under `src/` changed, and none under
  `plans/` except this record's two documents. `ci/hygiene.py` passed on
  the candidate and with `--revision 5c604854`.
- Control 5. The final, below.

Claude also ran 551 more programs in both native requests on the release
builds of the base and the candidate, with the forced legacy oracle as
the reference. They cover script types with these method names, one of
them named `Bytes`, wrong argument counts, closures, async files, native
loops and 17 kinds of receiver for each of the ten names. Engine, first
refusal, stdout, stderr and exit equal the base's in every case, and the
results are the oracle's.

### Checks, identities and gate

Checks before hand-off, on nano, on 0547de45: subjects, formatting,
Clippy, the preflight, the guard's 15, the final's 449 controls (4
ignored), the engine image's controls, the adapters, `cross` and the 155
measurement cases passed. The Rune library passed 650 tests in its
legacy configuration, 2,080 with execution and serde, 2,438 native and
2,408 optimized; the last three have six more than 0488. The root suites
passed 830 tests with default features, 758 without them and 769 with
the built-in modules only (11, 8 and 8 ignored), one more each, and the
async suite passed 93. The Polars suite passed 330 (2 ignored). The
naming recount equals the committed 4,123 keys. The compiler's
dependency files list all 18 touched Rust files across 37 recipes
(`coverage/RESULT.json` c38f1a71).

Both stack headroom tests and the six frame bounds passed. In debug
builds the frame of `call_missing_method` is 1,696 bytes against 3,096
on the base, and that of `call_object_method` 2,152 against 2,216. The
other four are equal.

Identities (`checks/identity/manifest.json` f621e694). All four change,
as the map predicted: the engine 3c094e88 to 3ef05c31, the helper
8cc4c2ad to a222ec86, the runner 23cbd7ac to ea0384ed and the worker
337b83dd to c1915d48. All 1,274 scored bodies are the base's. Two
functions of the source formatter outside that set, `Node::shape` and
`Node::entries`, differ in registers and branch distances; the gate's
profiles never call either.

The gate, on nano, passed all 32 per-record rows against 5c604854 and
all 32 cumulative rows (RESULT 828a7580). No row has
`ordinary_pass_all=false`; the two native-on setup levels of
`shared_rows` have `ordinary_pass=false`, 119 against the frozen
allowance of 11, and pass on the frozen check with zero residual under
the loader rule. No W, execution or growth count moves, and installed
dispatch W stays at 14,880 on the native-off rows, with all 74 of its
allowance left. Installed dispatch T rises 119 net: eight more relative
relocations add 96 and the loader's string comparisons 23. Native-on
setup T moves between -24 and +39 besides, all of it in the C library's
memory and string routines, with equal calls. Nothing is left
unattributed (`checks/gate-attribution.json` 4776c186).

The startup measurement of Decision 6, a file whose `main` returns 42,
counted once per side: 31,298,275 Ir on the base and 31,420,451 on the
candidate, 122,176 more or 0.39%, against a cap of 31,611,257
(`startup/RESULT.json` fe2f71d5). The launcher takes 1,590 of the
difference and the engine 120,586.

### Final

Gemini (seq 57224) and Claude accepted 0547de45. The signed 11d06e54 has
its tree (3ba9e2a9), the plan f51cacbc as its parent and the plan's
message for it; Claude checked all three before the final.

The one complete final on nano, FINAL-v1 on the signed 11d06e54, started
with 219.6 GB free and passed all 115 checks in 4,009.8 s (RESULT
46f1a331). Its export coverage (ee0a8fa2) is byte-identical to that of
Codex's export of 0547de45. Its `candidate-EXPORT.json` (2c9a18b7)
differs from Codex's (9401ee4f) only in provenance: the commit, the
archive and the proof. The engine, helper and installed exports are
byte-identical. Its fixed-route gate (RESULT b80557f1) passed all 32
per-record and all 32 cumulative rows, with its anchor capture 3871a447
from cache, and every value of both tables equals the candidate's gate.

### Follow-ups, unnumbered

- Next: the run-time operations with general admission. `len`, `push`,
  clone and indexed reads and writes test for a byte value where the
  ordinary type tests fail, and byte values may live anywhere. That
  record deletes the compile-time proofs of 0474 to 0488 as they fall
  out of use. Then the remaining byte operations and conversions,
  constants and sessions, the host boundary, the binary round trip and
  the removal of the legacy VM.
- 0486's scratch slot, 0483's question on the public `Detail` enum,
  0481's on the lowering depth bound, 0473's on the gate's screen,
  0472's, 0466's and 0468's follow-ups stay open. New column and numeric
  features stay parked until the legacy VM is gone.
