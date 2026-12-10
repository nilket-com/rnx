# Implementation plan 0434: A large packed array advises huge pages

Status: Proposed

Paired ADR:
../adr/0434_a_large_packed_array_advises_huge_pages.md.

1. Carry-over. Verify, by hash, the frozen comparison, witness
   procedure and A/A receipt of Decision 3 from the first plan,
   and the base 300f59af installed runner, and change none of
   them. Add no new A/A.
2. The change and its controls. Develop on nano with quality
   mode and the scoped stages green before any gate or corpus
   run (ADR 0426). Before hand-off run fmt, rune-clippy, the
   packed-array library and root integration tests, the column
   huge-page tests, the Miri subset and the build checks of
   Control 3 (recording the non-Linux target triple and its
   check command), the implementation of Control 4's import
   comparison, the CLIF and VCode capture comparison, preflight
   on the signed plan with the candidate changes in the
   worktree, the standalone xtask native suite, and verify the
   source inventory against the base. Add no Python file to rnx.
   Commit the complete candidate unsigned, including its
   controls.
3. Scoring, in the order of Decision 3: the witness on strix
   with the same installed candidate runner as the later timing;
   the import comparison of Control 4 on the exact base and
   candidate launcher and engine library that the gate will use,
   recording all four artifact hashes and verifying them against
   the gate receipt; the fixed-route gate on nano; then the
   corpus in both modes and the fresh comparison on idle strix
   CPU 4 with the installed runner built from that commit, bound
   before its first observation. Stop and report at the first
   failure. Hand in the commit with the command and result of
   every check and the source commit and runner SHA-256 with
   every receipt.
4. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. In builds with the `execution` feature,
`Array::reserve` now advises `MADV_HUGEPAGE` for every new F64,
I64 or Bool buffer of at least 4 MiB through ADR 0227's helper.
On Linux GNU x86_64 with 64-bit pointers the helper now reaches
the kernel through `sysconf` and `syscall`, so the launcher and
the engine library import exactly the dynamic symbols the base
imports. The fixed-route gate passed 32 of 32 per-record and 32
of 32 cumulative rows, the corpus passed all 236 cases in both
native modes, and the one complete final on strix passed all 113
stages in 1,871.8 s.

The comparison of Decision 3, on idle strix CPU 4, from the
frozen rnx-bench follower f5bc9762 (freeze
`0079c0fb707223777b81e7f546722587cb87eab3d6b79cd4e09bf695851aaf6f`):
the whole-process wall time of each 100M program over eleven
balanced pairs, every output equal between roles. The A/A ran
under the first plan against the base runner `cc8357e0`; the
candidate session ran the base runner against the runner built
on strix from 73e6e195, which has the same tree as the signed
impl commit.

| 100M program | A/A median | Base ms | Candidate ms | Median paired ratio | Highest pair | Limit | Scala jar ms | Scala warm ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| build only | 1.00076 | 356.2 | 226.3 | 0.63431 | 0.643 | 0.95 | 380.0 | 573.1 |
| sum | 1.00088 | 427.7 | 294.1 | 0.68848 | 0.694 | 1.03 | 435.9 | 645.0 |
| dot | 0.99976 | 764.9 | 496.5 | 0.64905 | 0.654 | 1.03 | 768.9 | 971.0 |
| filtered sum | 0.99942 | 445.3 | 313.8 | 0.70452 | 0.709 | 1.03 | 439.1 | 636.2 |
| axpy | 1.00047 | 820.5 | 549.2 | 0.66928 | 0.672 | 1.03 | 831.7 | 1,012.3 |
| fused | 1.00132 | 1,011.8 | 621.9 | 0.61461 | 0.620 | 1.03 | 1,099.9 | 1,281.7 |
| cumsum | 0.99848 | 631.2 | 361.6 | 0.57253 | 0.577 | 1.03 | 751.8 | 951.1 |

The A/A band was 0.97–1.03 for every program. Base and candidate
milliseconds are medians of the eleven per-role times. The Scala
columns are the published medians at rnx-bench 9fe62ec, for the
prebuilt jar and warm `scala run`, and were not rerun here.
Unscored: the `fused` user-mode cycle slope at 10,000,000
elements, with ADR 0433's protocol, had a median paired ratio of
1.044, base 5.54 and candidate 5.80 cycles per element and pass;
the 80 MB arrays there are touched once and reused over 88
passes, so fault cost is not in that slope.

The witness of Decision 3, on untimed `100M build only` runs
with the timed runners: the 800,002,048-byte array was fully
resident in both, with no huge-page-backed bytes in the base and
at least 796,915,712 in the candidate; in separate matched
invocations the minor faults of the workload fell from 196,741
to 2,548.

Scope: `Array::reserve` calls `advise_huge_capacity` on each
buffer right after the exact reservation and before any write;
the threshold applies to byte capacity, so a Bool array is
advised from 33,554,425 bits, 8(B−1)+1 for B = 4,194,304. In
`advise_large_capacity` on Linux GNU x86_64 LP64 the page size
comes from `sysconf(_SC_PAGESIZE)` (30) and the advice goes
through the C library's variadic `syscall` with `SYS_madvise`
(28), each argument one machine word; every other advised Linux
ABI, x32 included, keeps `getpagesize` and `madvise`, and the
threshold, the platform gate, the page-aligned interior, the
page-size check and the ignored result are unchanged.
`probes/packed-array/huge-page-imports.sh` compares the
versioned undefined dynamic symbols of a paired build's
launchers and engine libraries. The native and execution library
tests each rise by two and the native manifest pins the new
counts.

Controls:
- Control 1. Above, with the first candidate's gate failure
  below.
- Control 2. The existing packed-array tests pass. New tests
  reserve F64 and I64 arrays of 524,287, 524,288 and 524,289
  elements, and Bool arrays of 8(B−1), 8(B−1)+1, 8B−1, 8B and
  8B+1 bits for B = 4,194,304, and check capacity against the
  request, length, every value, the last logical bit and the
  zero padding of the last byte after filling.
- Control 3. Miri runs the four direct packed-array tests with
  the advice compiled out, with Bool padding cases of 4 bytes;
  the default-feature and no-std builds compile; `cargo check`
  for `x86_64-unknown-freebsd` with `execution`, the target
  installed first, compiles the no-op.
- Control 4. For the exact launcher and engine library that the
  gate scored, base and candidate, the versioned undefined
  dynamic symbols are equal, and all four artifact hashes match
  the gate receipt.
- Control 5. The corpus passed 118 cases in each native mode,
  and all 14 prefix captures, 42 listings of input CLIF,
  optimized CLIF and VCode, match the 300f59af base byte for
  byte.
- Control 6. The final below.

| Final | Result | Wall | Receipt |
|---|---|---:|---|
| FINAL-v1 on strix, daaadb9f | PASS, 113 of 113 stages | 1,871.8 s | `RESULT.json` `58eb41bf0bc7734cab9cdc5ec22ca1cbf3a26c52b298b3040c74292818f515e5` |

Receipts: the gate's `RESULT.json` SHA-256
`93d7670db7e0ca06e033640fb5c5cc3b4ec7579f7c501afe80680442ad1fe09a`,
the corpus
`7893494bbc2a98e565fff14b900820254ef4454b6115536dadbcc9caa73d0d65`,
the comparison
`2b471d08d0318f986c24ed41ebafd41529ed4f498f374411b9b2623ff4c7f243`,
the witness
`576bfd8934bd55e278d724601c8b3833b1c8fd25d77ceadfe092f6d87cd299c9`,
the import comparison
`7661d7482975f2e42e7d10dc717a6a71a2f7b5f808428779df820cd7d8183e00`
and its binding to the gate
`3fec282036c0d03190c609a7d8bd1b4532da2ea80100fe9bd327bcfb254800a1`,
the unscored cycles
`ced5eb57612e2699ff9f980c03beedaab29154f1a590a4432b427e1d3bf20b1d`,
the A/A
`283f1cc5d4edf29f2dd141ff6348156a5bf304daa4cb4ee03d97754cbc7b8b1b`,
the base runner
`cc8357e0f1454fc450395e9e2413da44655b72a31f05c51a1517c7e124fcf73e`,
the timed candidate runner
`3ffd02084480ca5b1ecf4fac403238941a4b14604bb8db43f9f9d761faace681`
and the gate runner
`46b86b38edcb08881ef2108ecbb74a7174bbc0f31bb54300347158a3fa84721e`,
kept outside git. The standalone `xtask native` suite and
preflight ran on the signed plan with the complete candidate
tree applied, every library at its pinned count.

The first plan, 613b4ea1, unpublished and superseded by this
one: its A/A passed; its prototype 8ee4df96, the reserve call
alone, ran `100M build only` at a median 0.6379 with all seven
programs between 0.570 and 0.707 (comparison
`59387f4615ecaec9a5ab16d5a92be2c91245a4e9d93c92f4b74ba318ccb42d79`,
witness
`147b236da818c42ab361cb83a071c690e84c253467557d3241a084357596e1bb`);
its candidate 728ea88f then passed only 16 of 32 per-record and
31 of 32 cumulative gate rows
(`644b4243b9a6319cc21f9890573fadb68b38894f2a63eaf8f6da6a05154db7d0`),
as recorded in Problem 4, while its timing still passed with
`100M build only` at 0.6355
(`7923972d736265516075d88fadd7cd4f32f4bfd230ee639045994d44559dfb53`).
It was not scored further and had no final.

Review: Codex held the first plan for the feature gate, the A/A
scope, the witness procedure and the Bool boundaries (seq
44898), and Gemini for the feature gate and the non-Linux target
(seq 44906); both accepted the revision (seq 44909, 44912).
After the gate failure Codex agreed to the import fix and scoped
it to the measured ABI (seq 44936), held the amendment for the
order of the import check and the gate counts in Problem 4 (seq
44945), and both accepted the revision (seq 44957, 44961).
Claude reviewed Codex's candidate 73e6e195, recomputed the
comparison from raw times, checked the import sets independently
and signed its tree unchanged; Gemini accepted the signed
implementation (seq 44980).
