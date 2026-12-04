# Implementation plan 0402: A file assigns into a packed array

Status: Proposed

Paired ADR: ../adr/0402_a_file_assigns_into_a_packed_array.md.

1. Baseline. Freeze the AXPY probe of Decision 7 by hash before
   any engine edit. On the published base 7bd2d9dc, witness the
   refusal of the packed-destination source on all three routes
   and measure the mixed baseline row on the installed runner,
   recording the runner's hash, the matching source and the
   host. Send the figures.
2. The change and its controls. One checked mutator beside
   `Array::element` in `packed_array.rs`, shared by the module's
   INDEX_SET protocol and the core Store leaf through the
   existing mutable owner API, is the suggested shape; proven
   file-local stores lower to an interpreter-only store that
   keeps ordinary Set's operand handling, kept out of native
   projections and inline summaries, with one charged store and
   no fallible result publication after the write in both
   checked executors. Existing error presentation is reused and
   non-Array dispatch is unchanged. Before hand-off run fmt,
   rune-clippy, the library tests of the changed code with the
   native and simulator tests, the gap_hunt lowering tests and
   both stack-boundary tests if lowering changed, the Miri
   subsets that cover the changed code if they exist, preflight,
   the comparison's parity, the corpus in both modes, and verify
   the source inventory against the base. Run the targeted
   packed_array root integration test through the
   execution-enabled configuration before hand-off. Rune-suite,
   project-suite, root-tests and cross run once, in the final.
   Commit the complete candidate unsigned, including its
   controls. Run the scored gate and the AXPY timing on the
   installed runner built from that commit, record the source
   commit and runner SHA-256 with both receipts, and hand in
   that commit.
3. Review, signing, one complete final, Results.

## Results

Scope: The execution core admits plain indexed assignment into proven
file-local `std::num::Array` values and their local aliases. The legacy
engine provides the same assignment through INDEX_SET. Both cover i64,
f64 and bool. One checked mutator, `Array::set_element`, is shared by
the new Array INDEX_SET protocol of the legacy engine and the core Store
leaf `Store::array_set`. The core lowers a store into a proven
file-local array or alias to a charged, interpreter-only certified call,
ARRAY_SET, with three arguments and a result slot set to unit before the
call, so nothing fallible is published after the write. A bare receiver
stays a deferred address and a grouped receiver is copied first, as for
ordinary Set. Native projections, the input ABI and inline summaries do
not admit the call, so a loop with a packed destination runs
interpreted. Compound assignment gains no core admission. No new engine
value, payload variant, storage layout, entry, memory permission or
dependency.

Controls:
- Control 1. `tests/packed_array.rs` runs each fixture under forced
  legacy and through the execution core with native code requested on
  and off, and requires the same exit, output and diagnostic.
  `plain_stores_are_shared_and_keep_normal_evaluation_order` covers a
  store through an alias, a right-hand side that rebinds the index local
  (`alias[j]={j=1; 50}` stores at index 1), a grouped receiver,
  independence of `to_vec` copies and of the source vector, and Boolean
  set and clear.
  `store_diagnostics_agree_and_follow_operand_and_validation_order`
  covers a negative index with a wrong value type (conversion error), a
  Boolean index with a wrong value type (expected number), an index at
  the length with a wrong value type (bounds), a far index, a wrong
  element type, a right-hand side that prints and then divides by zero,
  a store into an empty array, and a loop that is not entered around a
  store that would fail. A compound assignment and an Array stored in a
  vector pin the core admission and an unrelated fallback. The stale
  packed-assignment refusal pin was replaced.
- Control 2. The shifted overlap `y[j+1]=2.0*x[j]+y[j]` with `y` an
  alias of `x` yields `1.0 3.0 9.0 27.0`, and a second in-place loop
  over the same owner yields `3.0 9.0 27.0 81.0`. Signed zero is stored
  exactly, and the two-rounding product `1.0000000074505806 *
  0.9999999925494194 - 1.0` stores `0.0`, as two separate roundings
  give. `boolean_writes_keep_neighbor_and_padding_bits` sets and clears
  every bit at lengths 7, 8 and 9 and checks every bit of the backing
  bytes. `checked_store_preserves_owner_shape_and_exact_scalar_values`
  pins length, capacity and payload charge across stores and refuses a
  store during an active access with AccessConflict. Both candidate
  destinations matched scalar C in every output element at 1,000 and
  4,099 elements after three passes.
- Control 3.
  `store_commits_one_element_per_charged_instruction_on_every_exit`
  retains an owner and an alias and sweeps work fuel through completion,
  asserting the contents, location and fuel at each boundary, including
  immediately before and after the charged store.
  `sliced_store_can_cancel_on_both_sides_of_commit` cancels a sliced
  invocation at pauses immediately before and after a store and asserts
  the exact prefix through the retained alias.
  `legacy_fallback_and_forced_legacy_keep_the_visible_store_prefix`
  sweeps public budgets from 1 until completion, with 128 as the cap
  under forced legacy and under fallback with native requested on and
  off, observes every prefix of zero to four completed stores through
  the alias, and requires identical output and diagnostics. The
  `packed_assignment_is_interpreted` worker observes zero native entries
  for the update loop and at least one entry for packed dot over the
  same two arrays. A separate instrumented run of the frozen
  1,000-element, three-pass probes observes zero update entries for both
  AXPY variants and one normal native entry for each final checksum.
- Control 4. On the installed runner built from 4566c812 (sha256
  cfbc1c82382098a3a15158628f10ba21d75d5e71a7f4a127effd2d3c2a05139e), the
  scored gate passed 32 of 32 rows per record and 32 of 32 cumulative
  with the same 40 selectors (RESULT.json sha256
  578e25564e91e39358f3d8f8c2f626f1be7b83240b75e4b3eecd052772fd55dd). The
  one source transition was `Executor::intrinsic`, c4ed4fe4 to 47ab3dbf,
  confirmed in writing before scoring under Decision 6 (seq 41027); it
  adds one `id == ARRAY_SET` test after the packed range, dispatching to
  a cold, never-inlined handler. The data-hygiene cap grew from 25,399
  to 25,902 bytes for that pin; the numerical bands are unchanged. A
  first gate launch used a controller built in another checkout and
  aborted before scoring; the candidate was scored once.
- Control 5. The comparison follows.
- Control 6. One complete final.

Comparison. The probe was frozen by hash before any engine edit
(manifest sha256
c9b17fcfb884df9415324136554a1dc51a5693f6743b779f6d07a3dc7349d58f) and is
published in rnx-bench under `scripts/simd_crumble/axpy/`, because new
Python cannot enter rnx; its METHOD stages the source generator and the
scalar C reference from the published ADR 0401 benchmark commit
e9d0320f. Both sources read a packed f64 `x` and evaluate `y[j] = y[j] +
0.5 * x[j]` over 1,000,000 elements, then take a final checksum; the
mixed source keeps `y` an ordinary vector and the packed source packs
it. Nano CPU 4, ns per element, median of five within-round slopes
between k and 4k passes:
- Published base 7bd2d9dc, mixed destination: 69.866 with native
  requested on, 62.595 off. The packed destination refused on all three
  routes, at the same store.
- Candidate, mixed destination: 73.582 on, 68.733 off.
- Candidate, packed destination: 78.550 on, 74.987 off.

The Nano base used installed runner 3b57dfcc (built at 1468b193, with
only plans changes to 7bd2d9dc). Its timing receipt SHA-256 is
9f6faffc66e51ea0ad64ece37000d153a2b2550348007c8d0c686cc469ba1e69. The
candidate timing used the same 4566c812 runner as the scored gate. Its
timing and parity receipt SHA-256 is
abdf176930b48055a1772df36159017b4ce0dff595cae9346d67788809bf464e.

The two destinations were shuffled together within each candidate round
and are the matched comparison: the packed destination took 6.8% more
with native requested on and 9.1% more off, through checked packed loads
and stores and the final reduction. The base and candidate series were
separate sessions, so their mixed difference, +5.3% on and +9.8% off, is
descriptive, with no attribution and no limit. One-pass process times,
candidate: 326.7 and 330.5 ms mixed, 340.6 and 355.7 ms packed, on and
off. Timed checksums matched scalar C. For context, the ADR 0401 Strix
figures for the mixed row were 57.6 ns for rnx and 0.490 for numpy. This
record makes the packed AXPY expressible; its update loop remains
interpreted until native packed stores.

Process. Codex reported the boundary on 7bd2d9dc (seq 41004). Claude
drafted the plan, Codex agreed with three edits (seq 41011), applied
verbatim, and the plan was signed as 92c28278. Codex froze the probe and
measured the base (seq 41018), and handed in 4566c812 (seq 41030).
Claude's review found the store order, the Boolean bit update, the
lowering and the result-slot publication sound, and asked for the frozen
probe in Git. Codex committed it under `probes/packed-array/axpy/` as
036726dc, changing nothing else, and Claude signed that tree as c6e785d3
with the gate and timing receipts carried over by binding to 4566c812.
Its complete final failed at the `python-list` stage: the two Python
probe files were not listed in `tools/python-files.txt`, which may only
lose entries. By agreement (seq 41055) the probe moved to rnx-bench,
`plan: adr 0402 packed axpy probe` e405c63c and `impl: adr 0402 packed
axpy probe` f0f6a3bb, and Claude signed 4566c812's own tree, 0de66904,
unchanged as d9a8658e, the tree the gate and timing measured. Before
hand-off Codex ran fmt, rune-clippy, 10 packed-array unit tests, 135
region and simulator tests, 126 native tests, 144 gap_hunt tests, both
stack-boundary tests, the 8 targeted root packed_array tests, preflight,
hygiene and the corpus, 236 of 236 observations in both modes. No Miri
group covers the changed code.

Final: FINAL-v1 on c6e785d3 failed at `python-list` after 1,188.0 s with
no other failed stage (RESULT.json sha256
8e490a5069de6e3212d335dbb6d48ff5f67b29f563fa92460999803a008b5808).
FINAL-v2 ran on d9a8658eff9deeb1a898af9cd1b5b5ab1e40193f and passed all
108 stages in 4,041.8 s, with a build peak of 65,084,899,328 bytes and
no memory events. The four full rune-suite library runs passed 2,294
(debug native), 2,050 (engine-dev checked execution), 634 (engine-dev
stock), and 2,324 (engine-dev native) tests, against 2,289, 2,046, 633,
and 2,319 in ADR 0400. The storage-only Boolean test ran in all four.
The three execution-core store tests ran in the three execution
configurations. The native runs also passed
`packed_assignment_is_interpreted`, which launches the ignored child
worker. No library test was removed. Root tests passed 780, three more
than ADR 0400's final: the three tests of Control 1 to 3 in
`tests/packed_array.rs`. No test was lost. Gate rows passed 32 of 32 per
record and 32 of 32 cumulative. file-adapter-parity/RESULT.json sha256
05b69db2e922ca50b656a350d148bb624af875fdf62df63c25edf1c8fd8134d8.
fixed-route/RESULT.json sha256
8cfd56df8ef6e78c9bf318e9dd493cc4e8a9431c679b79a0f34c4a44bf8c0e10.
RESULT.json sha256:
2c927c3f974fd96dc9e75d6094e60926d118682b88421b325de59be7776f9fe2
