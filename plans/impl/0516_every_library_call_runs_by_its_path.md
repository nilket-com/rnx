# Implementation plan 0516: Every library call runs by its path

Plan: plans/adr/0516_every_library_call_runs_by_its_path.md.

## Steps

1. A pilot on the published base, compared with the legacy VM until each
   difference is one that the plan names. Random programs that mix the
   new calls run beside the tables, because they find what a table does
   not list.
2. The candidate, one unsigned commit on the plan, with the tests in the
   repository. On nano: formatting, Clippy for the engine, rnx and the
   adapters, the naming check, the preflight and the subjects; a build
   of the gate's controller on this exact commit, the exports, the
   counts of Control 8 and the gate; the contracts with nothing beside
   them; Controls 1 to 7, on the builds with Polars and Candle too; and
   each other stage of the final.
3. One hand-off for the map and the candidate together, with the command
   and the result of each check. It names what the plan decided, what
   the code decided since, and what was not done.
4. Review and signing. The signed commit has the reviewed tree and
   parent. The subjects, the preflight, the gate in the final's mode,
   the approvals and nano's pinned files are checked on it.
5. One complete final on nano, with nothing beside it, then Results.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. Of the 1,887 library functions that the stage `cross` lists,
1,439 now run on the engine by their path, in place of 529.

### Review

Fable (seq 61221) and Gemini (seq 61185) accepted the plan and the
candidate 096be7bd together. It was signed as 90d314af on plan f78808a7,
with the same trees. The hand-off went out while 31 of the 49 stages
that Step 2 runs by hand still ran. All 49 then passed.

### The controls

- Controls 1 to 5, on the sources of the candidate against the legacy
  VM. Methods and script calls with zero to three arguments: 2,191
  programs. Free functions: 5,228. `split`: 8,857. `keys` and `values`:
  2,750. `collect`, `sum` and `product` with a type: 1,064. Casts:
  2,035. Methods on a moved receiver: 2,560. Calls by path: 4,696 and
  5,752. Operators: 4,540. Each difference is one that the plan names.
- Sweeps with the source written inside the call, which the tables above
  lack: 7,125 programs with no difference, and 6,120 that draw from the
  back, of which 13 differ. Those 13 use an endless range and end at the
  budget.
- Random programs that mix the new calls: 8,988, of which 5 differ. Two
  name the receiver first, two concern a lease that the legacy VM keeps
  in a register, and one prints an object with a moved value. The plan
  names all three. One more program ends the legacy VM with a panic in
  `clamp`.
- Control 6 is the test of Decision 9, and passes.
- Control 7: 687,095 programs of earlier records, native code on and
  off. None that ran before gives another result. 2,502 run now that did
  not, and each gives the legacy result when it is run as a file. 48 are
  still refused, for another reason.
- Control 8: `42` takes 31,753,979 instructions in place of 31,733,334,
  which is 0.065% more. The worst loop of the cost table of ADR 0514
  takes 1.1% more.
- Control 9: `cross` made 151,976 comparisons, in place of 47,048 on
  main, with no unexpected difference. 398 have one of the two wordings
  that the stage allows: 292 the budget error and 106 the argument count
  of a closure. `cross` has no sample value for `Bytes`, a generator,
  its state, a future and a stream. The next record of the library adds
  the five.

### Cost outside the table

The cost table of ADR 0514 has no row for `rev`. Each step of a loop
over `rev()` of a list takes 1.4% more instructions than on main, of a
range 2.0%, of `map` 1.4% and of `enumerate` 1.1%. `rev().rev()` takes
3.3% more, which is 17 instructions a step. This pays for the question
whether the source can be drawn from its back. On main that question was
not asked, and a generator gave a wrong value there. The next record
that changes this path adds a row for `rev` to the table.

### Departures

- Six earlier candidates were replaced before the hand-off, by what the
  gate, the reviewers' early reading and the sweeps found.
- Codex wrote the repair by which an adapter by path takes any value.
  The question about the back of a source was then moved from each step
  to the draw, because it made `rev().rev()` 16% slower.
- The plan names the field that a moved struct never had. The form for
  tuple structs is repaired here. The form for named fields stays as on
  main, and is the difference that the plan names.
- Step 2 names Controls 1 to 7 on the builds with Polars and Candle too.
  Run there was a selection, on the signed commit and against main:
  14,003 programs for each adapter that hold a value of the adapter.
  None differs. With Polars 948 of them move to the engine, 211 ran
  there before, and the others stay on the legacy VM. With Candle each
  of them stays on the legacy VM, as on main.
- Nineteen frozen contracts of earlier records are run by no stage of
  the final. Run one by one, 13 pass and 6 fail, the same 6 on main:
  `len`, `host`, `patterns`, `scalar-methods`, `s0` and `output`. They
  are out of date, and get a commit of their own.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record the counts lie between -3.10% and +0.0003%. Every cumulative row
is at least 0.92% below its anchor.

FINAL-v1 on the signed 90d314af is the one complete final. It passed all
123 checks in 4,303.7 s (RESULT 5ffc98e5). It started with 192.3 GB free
by its own record and ended with 133.3 GB. The lowest was 121.5 GB, read
every 5 s; the start less the peak of the build, 72.6 GB, is 119.7 GB.

The gate of the final (RESULT 2b9538b5) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT f0262cd8). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
