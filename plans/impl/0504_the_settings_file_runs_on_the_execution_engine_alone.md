# Implementation plan 0504: The settings file runs on the execution engine alone

Plan: plans/adr/0504_the_settings_file_runs_on_the_execution_engine_alone.md.

## Steps

1. The map of Control 1, on ac45fc78, with the frozen results and the
   pilot. It is sealed and named by the SHA-256 of its `SHA256SUMS`.
   Both reviewers accept it before the candidate.
2. The change, one unsigned commit on the plan, within the map's
   surface: the texts from the engine's diagnostics first, then the
   warnings for refused forms, then the removal of the legacy path. Its
   tests are in the repository. On nano, stopping at the first failure:
   - formatting, the naming check, the preflight, Clippy, the recorded
     hashes, hygiene and `ci/commit_subjects.py --development`;
   - the differential, the trap and the REPL of Control 4;
   - the library in every configuration, and the root package's tests
     with and without `test-support`;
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

Outcome: accepted. A settings file runs on the execution engine alone,
and no product code for it calls the legacy compiler or makes a legacy
`Vm`. A file with a form or a function that the engine does not have
gives one warning, with the line and the source, and rnx starts with its
default settings. The one complete final passed all 115 checks.

**The loss, in one sentence: of the 5,694 census calls that are valid in
a settings file on the legacy VM, 3,714 are refused now, about two
thirds; most combine iterators, and of the 415 named and free functions
outside the iterators' own methods 225 are refused in every call and 40
in some.** This record admits none of them. Each comes back by itself
when a later record admits it.

### Plan, map and change

The first version of the plan, 7f5568c9, named 17 files as the loss.
Gemini accepted it (seq 60039), and Fable held it (seq 60042), since the
17 were examples of a class. The second, 1969e7c7, measures the class.
Both accepted it (Fable seq 60049, Gemini seq 60051).

Claude wrote the map (Step 1) and its three pilots, the last of them
9364c4b8. The map is `MAP.md` 63538b72, sealed by `SHA256SUMS` 24ad53bb,
and the results of the published program by 8f3b87dc and de38452a. Both
accepted it, with its six points to decide by name (Gemini seq 60059,
Fable seq 60061).

Claude also wrote the two candidates and ran the checks. Both accepted
the second, a63a0d28 (Gemini seq 60069, Fable seq 60071). It was signed
as 9c94ebf9, with the same tree and parent.

The change touches 19 files, with 1,484 lines added, 1,034 of them the
cases of the fixture, and 335 removed.

- `src/config.rs` and `src/config/execution.rs`: one path, the wrapper,
  the line and the quote of a warning, and the two kinds of message.
- `src/session/domain_session.rs`: the one table of names for sessions
  and settings files, with three clearer names.
- `src/routing_inventory.rs`: the settings file is no longer an allowed
  place for a `Vm`.
- `execution/constants.rs`: a constant has an error only where the
  legacy VM has one, with its text, and a refusal otherwise.
- `execution/lower.rs`: a refused format specification has the position
  of the whole macro. This line is an addition to the map's surface.
- `macros/format_args.rs`, `macros/macro_context.rs`,
  `compile/const_eval.rs`, `query/query.rs` and `worker/mod.rs`:
  internal messages are refusals with a name, and a macro or attribute
  that does not exist is an error first.
- `tests/fixtures/settings_files.json`: 1,034 settings files with their
  settings, warning or error, as data in place of the tests that
  compared two engines. Its row in `ci/data_consumers.json`, five names
  fewer in the naming baseline, and the expected texts of six test
  files.

### The second set of files

The sealed cases of Decision 9 were 6,799 files. The second pilot passed
all of them, its suites and the gate, and was wrong on others: it
reported 208 valid files with a constant as errors, 164 with integers of
two types and 44 with a comparison of compound values, and some texts
had internal words. A sweep over macros, format strings, attributes,
constants and the operators on two constants found that, 6,552 files
that Decision 9 did not ask for. The third pilot corrects them, and the
set is sealed with the map.

### Departures

- **Control 7.** It says that no file under `adapters/` changes. One
  assertion of `adapters/polars/tests/opaque_session.rs` does. It wanted
  the word "arity" in the refusal of a session, and Decision 4 has one
  table of names for both, so the plan's decision and its exclusion
  contradict each other there. No product file of an adapter changes.
  Both reviewers accepted it (Gemini seq 60069, Fable seq 60077). The
  map's list of tests with the old words had missed the file, and the
  first candidate, 92821c23, failed on it. The second differs from the
  first in this assertion only.
- **Decision 4** asks for the type of the receiver "if the compiler
  knows it". A refusal does not carry it. The warning quotes the source
  instead, at most 60 characters: `"Red".to_lowercase()`.
- **From the map**, by Fable's review of it: a refused number of
  arguments says "this call", because `Some(1).take()` has the right
  number, and a refused format specification quotes the whole
  `format!(…)`. A quote with a backtick in it gets none around it.

### Behavior that changes

| Set | Files | As before | Valid, now a warning | Error, now a warning |
| --- | --- | --- | --- | --- |
| Decision 9 | 6,799 | 2,429 | 3,999 | 371 |
| macros, formats, attributes, constants | 1,910 | 1,722 | 71 | 117 |
| an operator on two constants | 4,642 | 2,708 | 220 | 1,714 |

In the second row the map has 1,729 and 110. A mistake of its generator
had cut the helper in seven files short, and they are corrected here. No
valid file is reported as an error, and none gives other settings than
before. The last column had an error before and says now that the form
"cannot be used in a config yet". Decision 6 names two of its kinds. To
tell the others apart the engine would need the operation that it does
not have, and both reviewers accepted that with the map.

"Cannot be used in a config yet" also appears for a few names that no
type has, such as `step_by`. The engine cannot tell them from the ones
it lacks.

In a session on the engine (`--engine=execution`) the texts of these
refusals change too, as the map lists them, and the errors of constants
have the legacy VM's words, "Division by zero" for "primitive
operation". The default engine of a session is the legacy VM, on which
nothing changes.

### Controls

On the first candidate, unless another commit is named. The two differ
in no product source.

- Control 1. The map, above.
- Control 2. Differential, in both native requests: the table above,
  with no result outside the map's lists except the corrected texts
  named under "Departures".
- Control 3. The trap counts each entry to the legacy compiler and to
  `Vm`, where the plan ends the process, so that one run shows every
  file. On ac45fc78, 10,615 of the 13,351 files enter the compiler and
  9,291 the VM. On the second candidate none does. That the server and
  the worker do not read the settings was shown with `strace` on the
  first pilot, not in the trap's build, and by the tests of the
  repository that demand it.
- Control 4. The eight files, and 37 other starts of the REPL. Of the
  45, 34 are equal, 10 have the new warning, and `version` differs by
  its build identity.
- Control 5. All 56 shared contracts of `rune-suite` passed, and then
  `wrong_arity` alone. `cross` passed.
- Control 6. The compiled code of the 687,095 programs of earlier
  records is the same, in both native requests. The core examples keep
  their engine, stdout and exit. The corpus passed its 118 programs in
  each mode (CORPUS 45ee6034). The defined dynamic symbols are equal.
  The 6,552 files of the second set, run as program files on the third
  pilot, have the same exit, stdout and stderr as on ac45fc78.
- Control 7. The departure above. `ci/hygiene.py` passes on the second
  candidate and with `--revision ac45fc78`.
- Control 8. The final, below.

### Cost

| Start | ac45fc78 | Candidate | Change |
| --- | --- | --- | --- |
| the program `42` | 31,485,948 | 31,483,484 | -0.0078% |
| REPL without a file | 28,782,551 | 28,807,673 | +0.0873% |
| REPL, one key | 57,081,622 | 57,133,134 | +0.0902% |
| REPL, the file of the README | 57,309,531 | 57,360,778 | +0.0894% |
| REPL, a helper and a loop | 59,574,530 | 59,619,487 | +0.0755% |
| REPL, a missing name | 55,932,446 | 55,870,794 | -0.1102% |
| REPL, a syntax error | 55,917,214 | 55,862,998 | -0.0970% |

Decision 8 allows 0.2%. The rise of the REPL is in the release of the
compile context, which the compiler cut into other pieces. It happens
once for each context, and a start with a file makes two. It does not
grow with the file or the session.

The third pilot had 3,002 instructions more for `42`. None was in a
function of rnx: they were in the C library's `memcmp` and in 71 more
relocations of the loader, from the size and layout of the engine file.
The candidate does not have them. The 12 loops that push to a string or
a vector, which ADR 0503 measured, take the same number as before.

### Checks, identities and gate

The Rune library passed 650 tests in its legacy configuration, 2,161
with execution and serde, 2,519 native and 2,489 optimized. The root
suites passed 845, 773 and 784, with 11, 8 and 8 ignored. The async
support passed 94, the workers support 3, and Polars, on the second
candidate, 330 (2 ignored). The final's controls passed 457 (4 ignored)
and the guard 15. The notebook, the Jupyter kernel, the generated
projects, `tests/http.rs` and the frames of the 15 functions passed. Not
done, as the reviewers knew: a comparison of the scored bodies, the
library with the `doc` feature beyond its two documentation sets (6 and
4 tests), and the match of the final's build catalogue with recorded
builds.

All four identities change: the engine 7c7d97c2 to d281653c, the helper
e8e7df37 to 40d3c1f1, the runner 769c9d6e to 5bcbbda2 and the worker
2b3c60ae to 7553a074 (`checks/exports.json` d9280ce5). The helper's
image is byte-identical (7fff618d). The engine is 876b92e8 and the
installed program d5cec487.

The gate, on nano, passed all 32 per-record rows against ac45fc78 and
all 32 cumulative rows (RESULT a5470fc2). The rows of this record go
from -0.0004% to +0.00004%. Every cumulative row is at least 0.85% below
its anchor.

### The final

One complete final on nano, FINAL-v1 on the signed 9c94ebf9, passed all
115 checks in 4,079.0 s (RESULT f417e8fd). It started with 211.5 GB free
by its own record and ended with 156.0 GB. The three programs are the
ones named above.

The gate (RESULT fae60aaf) passed all 32 per-record and all 32
cumulative rows, and all 64 equal those of the first candidate's gate
and of the run by hand on the signed commit in the final's mode
(87ec6534). Before the start, that commit also passed the subjects, the
preflight, the check of the approvals and the comparison of nano's
pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795
before and after, last written before the start.

### Follow-ups, unnumbered

- Next: the standard functions that the engine lacks. The first record
  has the string functions of Problem 4: `to_lowercase`, `to_uppercase`,
  `trim_end`, `split_once`, `split_str`, `char_at`, `parse::<char>` and
  `String::from_str`. `format!("{:02x}", n)`, which a settings file can
  use for a color, is a candidate for it.
- A settings file has no memory limit, as before this record.
  `let t="a"; loop {t.push_str(t.clone())}` passed 3 GB before its
  100,000 work units ended. A session has 512 MiB.
- Lesson: when a text of the sessions changes, the pilot runs the
  adapters' suites too.
- Lesson: a set of cases for an engine change includes macros, format
  strings, attributes and constants, not only calls of functions.
- The open follow-ups of 0493, 0498, 0499, 0500, 0502 and 0503 stay
  open.
