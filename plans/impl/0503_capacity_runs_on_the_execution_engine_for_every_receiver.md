# Implementation plan 0503: Capacity runs on the execution engine for every receiver

Plan: plans/adr/0503_capacity_runs_on_the_execution_engine_for_every_receiver.md.

## Steps

1. The map of Control 1, on 2baa2ebd, with the frozen results and the
   pilot. It is sealed and named by the SHA-256 of its `SHA256SUMS`.
   Both reviewers accept it before the candidate.
2. The change, one unsigned commit on the plan, within the map's
   surface: the rules for the room of a vector first, then the three
   pairs in the dispatch at run time and the two forms of
   `Vec::capacity`. Its tests are in the repository. On nano, stopping
   at the first failure:
   - formatting, the naming check, the preflight, Clippy, the recorded
     hashes, hygiene and `ci/commit_subjects.py --development`;
   - the differential, the digests of compiled code, the contexts, the
     limits and failures, the sessions and the embedders;
   - the library in every configuration, the root package's tests with
     and without `test-support`, Miri for the pinned tests, the frames
     and the allocations;
   - all 56 shared contracts, then `wrong_arity` alone, `cross`, the
     adapters and the corpus.
3. A build of the gate's controller on this exact commit, the exact
   exports, the gate and the startup count.
4. Hand-off with the command and result of every check. Review, then
   signing. The signed commit is checked to have the reviewed tree and
   parent. Then the gate in the final's mode, `rnx-final approvals` and
   the comparison of nano's pinned files on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. `x.capacity()` runs on the execution engine for every
receiver, and so does `Vec::capacity`, as a path and as a value. The
engine makes and grows a vector by the legacy VM's rules, so the numbers
are equal but for the three groups listed below. The one complete final
passed all 115 checks.

### Plan, map and change

Both reviewers held the plan's first version, d6b6dd47 (Gemini seq
59975, Fable seq 59978). It gave `sort` a rule that had been read from
one length, and it said that strings had equal numbers already, which
formatted strings have not. Both accepted the second, e8fc5ed2 (Gemini
seq 59985, Fable seq 59988). It said that `collect` reserves what its
iterator promises, and a comparison above 1,000 elements showed that the
legacy VM stops at 1,024. The third, 71792cf4, has the limit. Both
accepted it (Gemini seq 59995, Fable seq 59997).

Claude wrote the map (Step 1) and its pilot, cd00c28b. The map is
`MAP.md` caf3e76c, sealed by `SHA256SUMS` 2973f88f, and its captures by
548b3f6b. Both accepted it, with its six points to decide by name
(Gemini seq 60005, Fable seq 60008).

Claude also wrote the two candidates and ran the checks. The first was
the pilot itself. The second, 91aac44f, differs from it in one word, see
"One departure from the map". Both accepted it (Gemini seq 60015, Fable
seq 60018). It was signed as 4a18136d, with the same tree and parent.

The change touches 44 files, 38 of them Rust, with 1,039 lines added and
245 removed.

- `execution/heap/growth.rs` holds all growth of a vector: for one
  element, for several at once, and for a literal.
- `execution/heap/vec_constructors.rs`, `vec_resize.rs` and `heap.rs`:
  `with_capacity(n)` reserves n, and `resize` and literals follow the
  rules.
- `execution/heap/iter_terminals.rs`,
  `execution/lower/iter_terminals.rs` and `function/iter_terminal.rs`:
  what an iterator promises, and the steps that reserve it for
  `collect`.
- `function/object.rs`, `function/string_builder.rs`,
  `compile/context.rs` and `execution/code.rs`: the three pairs of the
  method and a type, their evidence, and the checks of compiled code.
- `execution/heap/text_pipeline.rs`: `collect` into a string has no
  growth of its own any more.
- The tests, among them the new `frontend/capacity_tests.rs`, 20 hashes
  of the Miri manifest, and the declaration of `invoke_args` for the
  gate.

### One departure from the map

On the pilot `collect` into a string called `push_char`, which until
then only `Store::push` had called. The compiler had built it into
`push` and now kept it apart. That made `push` of a char to a string 4.9
to 5.8% slower in a loop of 5,000, and `push` to a vector one
instruction slower, which the gate showed as +0.026% in `vec_iter_i64`
and `vec_iter_bool`. The map named the second without a cause and had
not measured the first. The cause was found when Fable asked for it.

The second candidate calls `push`, which hands a string to `push_char`
as it does for a script. Native code off, in Ir for one round:

| Loop | 2baa2ebd | Pilot | Candidate |
| --- | --- | --- | --- |
| 5,000 pushes of a char to a string | 1,897,961 | 2,008,182 | 1,898,171 |
| 5,000 pushes to a vector | 2,644,864 | 2,649,185 | 2,644,209 |
| `collect` of 100 chars into a string | 281,330 | 274,611 | 279,506 |

So `collect` of 100 chars into a string gains 0.65%, and not the map's
2.39%.

### Behavior that changes

- `Vec::with_capacity(n)` reserves n. A size that no allocator can give
  is the legacy VM's error, "Failed to allocate … bytes of memory",
  where the engine went on.
- A store limit counts that room. A file and `rnx eval` have no limit. A
  session of the REPL, the worker or the notebook that is started on the
  engine (`--engine=execution`) has 512 MiB (`RNX_SESSION_STORE_BYTES`),
  so `with_capacity(n)` fails there from n = 33,554,433, with the
  store's error. The map names these sessions without saying that the
  engine has to be chosen. Their default is the legacy VM, on which
  nothing changes. The published engine gave less room and went on.
- `resize` reserves twice the present room where it reserved the length.
  In such a session a vector with room for more than 16,777,216 values
  reaches the limit when `resize` adds one to it, and on the published
  engine it did not. Measured on both: at 16,777,216 it passes, and at
  16,777,217 it is the store's error. `push` has done so before, and
  still does.
- A vector of one to three elements has room for four, from a literal or
  from pushes, as on the legacy VM. A million vectors of one element,
  each from a literal, take 206,196 KiB where they took 165,004, and the
  legacy VM takes 223,768. Of the 12 shapes measured none is above the
  legacy VM, the highest is 0.942 of it.

### What stays different from the legacy VM

All by the second point of Decision 3: room that only the Rust code of a
library function explains. The number is at least the length.

| Kind | Engine | Legacy VM |
| --- | --- | --- |
| `sort` and `sort_by` | keep the room | the length after an odd number of merge passes |
| `format!`, a template, `to_string` of a number | the length | 8 or 16 for a short text |
| `fs::read`, `fs::read_bytes` | the length | more, from the reading of the file |

The third was not known to the plan. A session after a `sort_by` that
fails shows the first kind too. `Bytes::capacity` as a path, and the
hash collections, stay refused (Decision 2).

### Controls

All on the second candidate, unless another commit is named.

- Control 1. The map, above, with the omission named there.
- Control 2. Differential, in both native requests. Of the 2,146 runs of
  the 1,073 captured programs 64 differ from the legacy VM, the 32
  programs of the first two kinds above, each with the number of the
  map. 35 programs are still refused, for other forms that they use, as
  in the map. Of the 687,095 programs of earlier records 11 change, all
  from a refusal to a result. Each names `capacity` and equals the
  legacy VM. 12,000 random chains of adapters, 28 fill values of
  `resize` and 24 expressions of `rnx eval` have no difference. The
  sessions are as in the map.
- Control 3. Compiled code, on the pilot. Of 4,551 programs that compile
  on 2baa2ebd 9 have another digest: 5 name `capacity`, and 4 collect
  into a vector, which now starts with the step that reserves. Both
  reviewers accepted that with the map. The one word that differs is in
  no part that compiles a program.
- Control 4. The map derives each number that changes in a test. No
  limit is raised.
- Control 5. All 56 shared contracts of `rune-suite` passed, with 10,699
  rows, and then `wrong_arity` alone, with 385.
- Control 6. Scope. The product files are the map's. The core examples
  keep their engine, stdout and exit. The corpus passed its 118 programs
  in each mode (CORPUS c7136d50). The defined dynamic symbols are equal.
- Control 7. Exclusions hold, and `ci/hygiene.py` passes on both
  revisions, 2baa2ebd and the signed commit.
- Control 8. The final, below.

`cross` passed. On the pilot it compared 31,377 programs and 57 kinds of
value at 1,887 host paths, with nothing unexpected.

### Cost

Startup, a file whose `main` returns 42: 31,498,584 Ir on 2baa2ebd and
31,486,067 on the candidate, 12,517 fewer (-0.040%).

A known cost: a very short `collect` into a vector takes 429 to 1,494
instructions more, for the step that reserves. It does not grow with the
length. From a range the step pays for itself from three elements on at
the latest. The queued record for a direct path can take it up. Native
code off:

| `collect` from | 0 elements | 1 element | 1,000 elements |
| --- | --- | --- | --- |
| a range | 3,335 to 4,001, +20.0% | 4,106 to 4,592, +11.8% | 512,555 to 470,836, -8.1% |
| a vector | 2,839 to 3,451, +21.6% | 3,730 to 4,162, +11.6% | 632,059 to 590,286, -6.6% |
| a range, `rev` | 4,764 to 5,420, +13.8% | 6,670 to 7,781, +16.7% | 1,759,873 to 1,723,774, -2.1% |
| a range, `take` | 4,375 to 5,728, +30.9% | 5,712 to 6,885, +20.5% | 1,079,595 to 1,038,563, -3.8% |
| a range, `chain` | 5,630 to 7,109, +26.3% | 7,269 to 8,244, +13.4% | 1,095,766 to 1,054,859, -3.7% |

Other loops, in the same way:

| One round of | 2baa2ebd | Candidate | Change |
| --- | --- | --- | --- |
| a literal of 1 | 1,593 | 1,615 | +1.38% |
| a literal of 5 | 2,100 | 2,114 | +0.67% |
| 1 push | 3,585 | 3,604 | +0.53% |
| 3 pushes | 5,206 | 4,540 | -12.79% |
| `extend` by 3 | 10,329 | 8,835 | -14.46% |
| `resize` to 1,000 | 60,501 | 60,548 | +0.08% |
| `with_capacity(1000)` | 1,806 | 1,998 | +10.63% |
| `with_capacity(10000000)` | 1,806 | 2,077 | +15.01% |

`clone` and `sort` of 1,000 elements are equal. `with_capacity(n)` costs
the same for 100,000 and for 10,000,000.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,161
with execution and serde, 2,519 native and 2,489 optimized. The root
suites passed 844, 772 and 783, with 11, 8 and 8 ignored. The async
support passed 94, the workers support 3, and Polars 330 (2 ignored).
The final's controls passed 457 (4 ignored) and the guard 15. The
notebook, the Jupyter kernel, the generated projects, `tests/http.rs`
and the frames of the 15 functions passed. On the pilot, and not
repeated: Miri for the 20 pinned tests in files that change, the
allocation table, which equals the base's, and the library with `doc`,
2,187 tests.

All four identities change: the engine f18945e6 to 7c7d97c2, the helper
953447b4 to e8e7df37, the runner 0887eefa to 769c9d6e and the worker
ac8987ee to 2b3c60ae (`checks/exports.json` 2544b1c1). The helper's
image is byte-identical (7fff618d). The engine is 47ceebbc and the
installed program da22271f.

The gate, on nano, passed all 32 per-record rows against 2baa2ebd and
all 32 cumulative rows (RESULT fab8af2e). The rows of this record go
from -2.21% (`awfy_sieve`, native code off) to +0.0037% (`awfy_sieve`,
native code on). Every cumulative row is at least 0.85% below its
anchor. `invoke_args`, one of the 40 items of the gate's inventory,
changes by a declared transition. 12 scored bodies of the engine change
and none of the launcher.

These steps were repeated, none for a fault in the product: seven steps
on the second candidate stopped before they tested anything, since a
script named the folder of the first.

### The final

One complete final on nano, FINAL-v1 on the signed 4a18136d, passed all
115 checks in 4,085.1 s (RESULT 932309cc). It started with 175.7 GB free
by its own record and ended with 120.2 GB. The three programs are the
ones named above.

The gate (RESULT 420b1b79) passed all 32 per-record and all 32
cumulative rows, and all 64 equal those of the accepted candidate's gate
and of the run by hand on the signed commit in the final's mode
(8d224b6b). Before the start, that commit also passed the subjects, the
preflight, the check of the approvals and the comparison of nano's
pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795
before and after, last written before the start.

### Follow-ups, unnumbered

- Next: the settings file, row 9 of the retirement.
- The cost of a short `collect`, above.
- Map lesson: a function that gets a second caller can leave the body of
  its first. A map that adds a caller to a function on a scored path
  measures the loops of the first caller too.
- `sort_by` on a vector that an iterator reads says "Cannot write the
  value", and the legacy VM "the receiver". The published engine has
  this too.
- `Bytes::capacity` and the other path forms on a byte string, byte
  strings in constants and sessions, and the binary round trip.
- The open follow-ups of 0493, 0498, 0499, 0500 and 0502 stay open.
