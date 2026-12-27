# Implementation plan 0506: Stored iterators that call script functions run on the execution engine

Plan: plans/adr/0506_stored_iterators_that_call_script_functions_run_on_the_execution_engine.md.

## Steps

1. A pilot on the published base bf0a577a, compared with the sealed
   answers of Control 1 until each difference is one that the plan
   names.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano, stopping at the first failure: formatting,
   Clippy, the naming check, the preflight and the subjects; a build of
   the gate's controller on this exact commit, the exports, the counts
   of Decision 11 and the gate; Controls 1 to 6; the guard, the final's
   controls, the core examples, the notebook, the Jupyter kernel and the
   generated projects.
3. One hand-off for the map and the candidate together, with the command
   and the result of each check. It names what the plan decided, what
   the code decided since, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. All nine adapters and `rev` are values of the
execution engine. A program may store, pass, return, share, nest and
drop an iterator that calls its functions, draw from it from both ends,
and compare with it. Of the 687,095 programs of earlier records, 57,649
that were refused run now, and none that ran before gives another
result. The complete final of the signed commit passed all 115 checks.

### Plan, map and change

The user allowed one review of the map and the candidate together for
this phase, and both reviewers agreed (Fable seq 60195, Gemini seq
60197). Both answered questions on the design before the plan (seq
60205, 60207). Fable read the signed plan, bb3b8ad5, and gave four notes
(seq 60221). Claude wrote the pilots, the map and the candidates, and
ran the checks.

Six candidates came before the signed commit:

1. The gate refused the first, f38bd50e, since six changed items of its
   inventory were not declared. With them declared, it failed
   `shared_rows`: the scan for native loops cost 2,946 more instructions
   at the start, with a limit of 663. The compiler had put a question of
   this record into the loop of the scan. The question is out of line
   now, and the rise is 178.
2. The second failed twelve shared contracts, the frames of two lowering
   functions and Clippy. The contracts recorded refusals of calls that
   run now. The functions that call each other for nested expressions
   had grown by 352 and 432 bytes; both are smaller now than in 0505.
3. The third failed `wrong_arity`, with nine more such rows, and a
   Polars test that records the hash of an edited file.
4. The fourth, c2462b3c, was handed off. Fable accepted it (seq 60243).
   Gemini held it (seq 60239) for the leases of a comparison; see "Found
   by the review".
5. The fifth, 6d266800, has the repair, and failed Clippy.
6. The sixth, 20adf6c3, differs from it in that expression. Both
   accepted it (Fable seq 60266, Gemini seq 60269). It was signed as
   ebc0c1fb, with the same tree and parent.

The change touches 88 files, with 6,493 lines added and 2,347 removed.

- `function/held.rs`: the 22 operations of an adapter and the 16 methods
  that the compiler writes.
- `lower/held.rs`: the step functions, and the pass that completes every
  draw.
- `heap/held.rs`, `heap/comparison.rs`: the operations, the locks, and a
  comparison that stops and goes on.
- `execute.rs`, `execute/sliced.rs`: a program that waits for the end of
  a step. The interpreter's main loop and its sliced form have their
  published text.
- `lower/adapter_escape.rs` is deleted, with the refusals it made.

Decided in the code:

- `peek` gives an option of its own at each call. It shares the element
  with the adapter, not the option.
- `nth` past the end of a vector's or a tuple's own iterator leaves that
  iterator as it is, and uses up the other 19 kinds of source that were
  tried. This is an inconsistency of the legacy VM, kept.
- The records of format specifications must stay last in a function. The
  pass takes them off and puts them back.
- A direct chain of more than 64 adapters over a stored iterator was
  refused and gives its value now, up to the compiler's own limit on the
  depth of an expression. This follows from Decision 8.
- Some refusals have another category, such as `Arity` in place of
  `Method`. The same programs are refused.

### Found by the review

A comparison that waits for a step reads the values that it is inside
of, and holds a lease on them. Candidate 4 did not hold one on an
option, a result or a range. In `o == Some(it)`, a step could take or
drop `o`, and the comparison gave a result where the legacy VM gives an
error (Gemini). While Claude reproduced this, the opposite came out: the
bounds of a range were leased or read again when the comparison was not
at them, so `[1]..v == it..v` failed if a step pushed to `v`.

Both had one cause. The task of the comparison had copied the inner
values out. It now keeps the enclosing value and reads it again at each
step. Of 2,688 programs that change a value while a comparison waits,
candidate 4 gave another result than the legacy VM in 376, and the
signed commit in none. Fable's own set of 462 such programs, written
after Gemini's finding, gives no other result either.

### Departures

- **A write that is wrong by itself, to a value that a waiting
  comparison has leased, reports the lease before the kind of the
  write.** An example is a field that the value does not have. Both
  engines fail, with different texts. It shows in 56 of the 2,688
  programs and in 23 of Fable's 462.
- **The first candidate lacked the six declarations for the gate.** They
  are in `fixed_route_policy.json`: `Executor`, `invoke_ready`,
  `return_failure`, `enter`, `intrinsic` and `enrich_error`.

The three differences of Decision 8 are as planned.

### Defects and what holds them

| Defect | Found by | Held by |
| --- | --- | --- |
| a chain in one expression with an iterator as argument was refused | set 6 | set 6 |
| `Type::of_val` of an adapter ended with an internal error | `cross` | `cross`, a test |
| a loop over a stored iterator beside a format such as `{:02}` ended with an internal error | the notebook | set 7 |
| `peek().take()` emptied the adapter's own element | Codex | set 8 |
| `nth` past the end used up a vector's iterator | set 8 | set 8 |
| nested waiting comparisons took time with the square of the depth | a note of Fable | a test |
| the scan for native loops became slower | the gate | the gate |
| the leases of a waiting comparison | Gemini | set 10, a test |

### Controls

On the sixth candidate, unless another commit is named.

- Control 1. Each program runs with native code off and on. Sets 1 to 9
  are frozen (SHA256SUMS 6e7e1c70):

| Set | Programs | Different |
| --- | --- | --- |
| 1, the survey | 2,541 | 5 |
| 2, random pipelines | 5,087 | 7 |
| 3, cases of the reviewers | 344 | 45 |
| 4, around the depth limit | 2,728 | 561 |
| 5, dropped parts and views | 4,132 | 0 |
| 6, chains in one expression | 6,000 | 0 |
| 7, beside formats, matches and closures | 5,000 | 0 |
| 8, changed results of iterator methods | 6,000 | 0 |
| 9, `async` functions | 5,000 | 0 |
| 10, values changed while a comparison waits | 2,688 | 56, only the text: the first departure |

  Each difference in sets 1 to 4 is one of Decision 8 or a budget that
  the two sides count differently. Sets 7 to 10 were added after the
  plan. The prefix `::` is not counted.

- Control 2. Nests of up to 1,000,000 adapters end with a value or an
  ordinary error, also in Fable's own runs.
- Control 3. The sessions give the same on both engines, except for the
  wording of a missing method and a nest beyond the depth limit.
- Control 4. The compiled code was compared for all 687,095 programs.
  59,197 differ: 59,195 that the published engine refuses, and two that
  hold an adapter. The 2,967 program files of the repository compile to
  the same code, with 653 native loops on both sides.
- Control 5. With `IterNext`, or with the calls of `next` that the
  compiler writes, left out of the pass, 7 and 6 of the tests fail.
- Control 6. The suites, below. All 56 shared contracts passed, and then
  `wrong_arity` alone. `cross` passed.
- Control 7. "Departures", above.
- Control 8. The final, below.

### Cost

| Program | bf0a577a | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,506,478 | 31,538,562 | +0.102% |
| REPL without a file | 28,827,338 | 28,815,098 | -0.042% |
| REPL, the file of the README | 57,399,931 | 57,374,153 | -0.045% |

The worst of the loops rises by 0.37%, with a limit of 1%. A file that
holds no adapter pays nothing for the question of Decision 4. In a file
that holds one, it costs 59 to 520 instructions for one loop, and in a
session 279 to 498, with a limit of 600. For an empty inner loop in a
session that is 22%.

Instructions for each element, native code off. The last column leaves
out the vector and the loop on both sides; the limit is 50% for `map`.

| Adapter | Held | Direct chain | Legacy VM | Held / legacy |
| --- | --- | --- | --- | --- |
| `map` | 9,539 | 1,491 | 62,047 | 33% |
| `filter` | 9,339 | 1,483 | 62,115 | 32% |
| `filter_map` | 11,176 | 3,119 | 68,111 | 32% |
| `flat_map` | 17,695 | 4,766 | 106,005 | 24% |
| `enumerate` | 10,446 | 2,334 | 53,961 | 52% |
| `chain` | 7,990 | 7,990 | 47,900 | 58% |
| `skip` | 9,508 | 1,338 | 47,806 | 71% |
| `take` | 9,617 | 1,465 | 47,816 | 72% |
| `rev` | 1,158 | 2,106 | 47,799 | 2% |
| `peekable` | 8,881 | none | 47,867 | 66% |

### Checks, identities and gate

On the sixth candidate the Rune library passed 650 tests in its legacy
configuration, 2,180 with execution and serde, 2,538 native, 2,508
optimized and 2,207 with `doc`. The root suites passed 845, 773 and 784,
the async support 94 and the workers support 3. Polars passed 330,
Candle 115 and Postgres 7. The final's controls, the guard, the corpus
(CORPUS 13f120c1), the core examples, the notebook, `tests/http.rs`, the
generated projects and the Jupyter kernel passed.

The helper's image is byte-identical (7fff618d). The engine is 1d34445f
and the installed program 6f717a91 (`checks/exports.json` 574d384d).

The gate, on nano, passed all 32 per-record rows against bf0a577a and
all 32 cumulative rows (RESULT ca02b959). The largest rise of a scored
part is +0.134%: 178 instructions in the setup of `shared_rows`, against
an allowance of 663. The largest rise of a whole run is +0.172%, which
is 54 instructions in the smallest run of `shared_rows`. On the whole
runs, every cumulative row is at least 0.81% below its anchor.

### The final

FINAL-v1 on the signed ebc0c1fb did not start its checks. After the
static phase it stopped with exit 2: "scored final requires 14 tokens,
derived 13 (mem_available_bytes=50846875648, …)". No check ran, and it
has no RESULT.json. The `/tmp` of nano is in memory, and Claude's
scratch files held 8.5 GB there. Claude removed 6.1 GB of them. The rule
against a second final on an unchanged commit is there so that a result
is not drawn again. There was none, and no limit changed, so both
reviewers agreed to a start on the same commit (Gemini seq 60286, Fable
seq 60289).

FINAL-v2 on the same commit is the one complete final. It passed all 115
checks in 4,057.9 s (RESULT d0018a85). It started with 187.3 GB free by
its own record and ended with 131.7 GB. The lowest was 120.6 GB, read
every 5 s. The three programs are the ones named above.

The gate of the final (RESULT 8c0d942c) passed all 32 per-record and all
32 cumulative rows. All 64 equal those of the sixth candidate's gate and
of the run by hand on the signed commit in the final's mode (cded1765).
Before the start, that commit also passed the subjects, the preflight,
the check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.

### Follow-ups, unnumbered

- Held `skip`, `take` and `enumerate` cost 7.1, 6.6 and 4.5 times the
  direct chain, and `peekable` has no direct chain. None of the four
  calls a script function, so they should not pay for a step.
- Ask the question of Decision 4 only of a value that can be an adapter,
  so that the short loops of a session do not pay for it (Fable).
- Check the kind of a write before the lease.
- The functions of an adapter by path, and the other exclusions of
  Decision 10.
- Lesson: a lease is tested by changing the thing that is leased while
  it is held, at every level of nesting, and not by reading it (Fable).
  Fable's set for this came after Gemini's finding.
- Lesson: the declarations, the preflight, all of Clippy, the contracts
  and the frames run on the pilot, before a candidate is made. Four of
  the six candidates failed on one of these.
- Lesson: after every repair the whole tree is searched for the old hash
  of every changed file. A script does it now.
- Lesson: the room for a final is memory as well as disk. A script
  checks both before the start now.
- The open follow-ups of 0505 stay open, except its first. Of that one,
  `split` and `split_str` with a delimiter that is not proven are still
  to do.
