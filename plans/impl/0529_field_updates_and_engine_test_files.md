# Implementation plan 0529 — Field updates beside a native operator, and the test files of the engine

1. Show the fault on the base: an object and a tuple with `-=`, `&=`,
   `|=` and `^=`, in a file that can use Polars. Keep the output and the
   exit status of each.
2. Record the numbers of the assignment functions in `Builder` when
   `file_operators::install` makes them. Accept a call to one of them in
   both forms of a field update. Test that these are still errors: a
   call to a function that is not in the list, a wrong slot, a wrong
   number of arguments, and a jump, a branch or an iterator step into
   the group.
3. Compare the engine with the old VM, native code off and on: numbers
   and a native value in a field and in a tuple, an operand of the wrong
   type, overflow, a container that is being read, a value taken from
   itself, a loop, a generator, and a file with a native subtraction, a
   native `-=` and a native index at once. Do the same for each of the
   ten operators and its assignment.
4. Test that a file with `-x`, `!x` or `v[i] = x` is refused before it
   starts if a type in reach brings the operator, and not otherwise.
   Run the programs of step 1 again. Run the Polars guide on the base
   and on the candidate. No program may change except those that the
   fault stopped.
5. Repair the two tests, and run each file in `tests/` of `rune` and
   `rune-macros`.
   Add a test of the product that gives each script in `tests/` of `rune`
   a `main` which calls its tests, runs it as a file, and reads the
   route. Count the files and the tests, so that a lost one is seen.
6. Add the stage `rune-integration` to the catalogue, to the order of
   admission and to the selection by path. Write the expectations of the
   tests of the final by hand. Test that no package of the engine with
   files in `tests/` is missing.
7. Run the unit suite of the engine, the contracts, Clippy, the controls
   of the final and the fixed route. The instructions of the programs of
   the fixed route must not change, except those of loading a program.

## Before the review

These ran by hand on the unsigned candidate, on ADR 0528 as published,
3c464173.

Step 1, with a Polars build of the base: of twelve programs with `-=`, `&=`,
`|=` and `^=` on a variable, a field and a tuple, in a file that can use
Polars, the eight with a field or a tuple end with `validate code:
InvalidCode`. So does `p.n -= p`. With the candidate all of them run. They and
twelve more that start from `polars::col` give the same output, message and
exit status as the old VM, with native code on and off: 50 comparisons.

The gate passed all 32 per-record rows and all 32 cumulative rows (RESULT
4904aaf8). Per record every row equals that of ADR 0528 in every count.

`rune-suite` passes in 2,090 s and `rune-contracts-exclusive` in 85 s. The new
stage `rune-integration` takes 153 s and leaves 0.7 GB in `target/tests`. The
test of the language scripts runs 48 files with 182 tests in 0.5 s, each on the
execution engine.

The Polars guide, 198 programs, gives the same route, exit status and output
on the base and on the candidate, with native code on and off. Only the number
of the thread in one panic differs. None of these programs had the fault.
`file-adapter-parity` passes with the stock and the Polars oracle.

Of the 124 stages of the final, 113 ran by hand and passed. The ten that fetch
packages and the check of the signed commits are left for the final.

The first review asked for `RNX_HISTORY` in the test of the scripts, which now
has it. Five stages failed at first, since one line in
`tests/support/adapter_routing.rs` was not formatted. They passed after the
repair. The suite, the contracts and 43 stages that had passed ran on the tree
before it; the gate and all others ran on the tree after it. The two trees
differ in the breaks of that line only.

After all these runs the check of names asked for another name for a variable
of one closure in `code/file_operators.rs`. It is renamed, and the format, the
check of names and Clippy of `rune` passed again. Nothing else changed.

A loop over numbers with `v[i] - s`, 20 million rounds, takes 1,200 ms in a
file that can use Polars, 52 ms in one that cannot, and 3,000 ms on the old
VM. This record does not change it; the repair gets its own record.

## Results

The candidate is 926332c7 on the plan e5427fbe, both on ADR 0528 as
published, 3c464173.

### Before signing

- The pair accepted first was 61304099. Its signed commit failed the check of
  names, as said above, and no final ran on it. The signed commits of the
  second pair are 7569ea5f and e8f0be5d, with the trees of the plan and of the
  candidate.
- All 124 stages but the ten that fetch packages passed by hand, the check of
  the commits on the signed candidate.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. In the
per-record rows the counts B and C are equal, in W and in T. Every cumulative
row is at least 0.91% below its anchor. The process that starts the engine with
native code off takes 702,210 instructions instead of 701,862 in the T rows.
These are 348 more, and 3,509 are allowed.

FINAL-v1 on the signed e8f0be5d is the one complete final of the candidate. It
passed all 124 checks in 4,767.8 s (RESULT 990cc167). It started with
190.1 GB free by its own record and ended with 127.9 GB. The lowest was
116.2 GB, read every 5 s. The peak of memory was 35 GiB.

In it `rune-suite` took 2,740 s (RESULT 100f67a0) and
`rune-contracts-exclusive` 68 s (RESULT 4076e6d1). The new stage
`rune-integration` took 294 s, and `root-tests` with the scripts 378 s.

The gate of the final (RESULT fb410ae7) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT bb4024fd). Before the
start, the signed commit also passed the subjects, the preflight, the check
of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

Codex wrote the changes of the engine, and Claude the stage, the two tests and
the test of the scripts. Gemini and Fable reviewed the pair and accepted it.
