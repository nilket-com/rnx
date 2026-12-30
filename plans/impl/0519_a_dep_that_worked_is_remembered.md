# Implementation plan 0519: A `:dep` that worked is remembered

Plan: plans/adr/0519_a_dep_that_worked_is_remembered.md.

## Changes

1. `tools/project/src/workflow/remembered.rs`: the record, `recall` and
   `remember`, with tests of the record and its name.
2. `workflow/transition.rs`: a request asks `recall` first, and calls
   `remember` after its last check. `prepared_session` takes whether the Git
   sources are read in full.
3. `cache_entry.rs`: `published`, and `compiler` as a function of its own.
4. `maintenance/linux.rs`: the name of the directory.
5. `tests/git_runtime.rs`: the test program can be the built-in tool, and
   Controls 2 to 6 run in the sandbox of ADR 0512, without a network. A
   request chooses its crates anew and refuses a withdrawn version, so the
   sandbox clears these marks in its copy of the index.
6. `tools/project/README.md` and the install commands of `README.md`.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

Controls 1 and 7 need an rnx that is installed from a Git revision, so they
run by hand on nano, as those of ADR 0515 did.

## Results

Controls 1 and 7 ran by hand on the quiet nano. "Before" is an rnx of
17c3cb99, and "after" is one of that commit with this change, each from a
clean clone with its own home, Cargo home and cache. A session is timed from
Enter after `:dep plot` to the last output before the prompt.

| Session | Before | After |
|---|---|---|
| first, with compilation | 86.0 s | 85.8 s |
| later | 14.48, 14.47, 13.96 s | 0.10, 0.09, 0.10 s |

`plot::svg` of a small page gives the same bytes in every session. The page
of ADR 0513, Control 2, is the same from a first and from a remembered
session: 18,266 bytes of SVG and 33,414 bytes of PNG.

Departure: the plan does not name `tools/identity/inputs.tsv` and
`tools/final/src/export.rs`. The gate copies the sources by that list and
refuses a file that is not on it. So `remembered.rs` has a row there, and
the export has a step for it, which is tested as those before it.

These times are of the same code on the base 17c3cb99. On the base of
this record, with an rnx from a clean clone of the signed commit, again
on the quiet nano, the first session takes 94.0 s, three remembered ones
0.10, 0.13, 0.10 s, and an ordinary later one, after the directory
`remembered` was emptied, 14.8 s. The page is again the same bytes from
a first and from a remembered session.

On a second machine, on the base of this record, the tests with Controls
2 to 6 and Clippy pass. In Control 5 the other version is a script in
the place of `rustc`, not a second real compiler.

Three parts of the decision have no automatic test. They were tried on
nano in real sessions of the same rnx:

- Decision 5: with a directory `remembered` that cannot be written, the
  session works in 16.8 s, and there is no record.
- Decision 4, second half: a preloaded library ended the process of the
  startup check, and no other. The request ended with "startup exited
  unsuccessfully", without the phase `resolve`. The record stayed, the
  session went on, and the next `:dep plot` took 0.14 s.
- Decision 6: `cache list` knows the directory. After `cache remove` of
  the entry the record stays. The next session tells the reason in its
  log, resolves and builds the entry again in 18.5 s, and leaves the
  same record.

On the candidate ad21b26b the stages of the final for the project tool
pass, with 118 tests and the two of `git_runtime.rs`, and its Clippy, as
do the tests of the final's own tool, the tests of the Jupyter package
and the production build of the Polars adapter with its controls. On
2b66414f, which differs from it only by the row and the step of the
departure and this document, the tests of the root package pass with the
default features, with `builtin-cli` alone and with none, as do the
notebook, the HTTP tests, the generated projects and Clippy with the
test features.

`42` takes 31,477,581 instructions in place of 31,479,862 on main, and
the REPL 2,287 to 2,302 fewer. The sources of the engine and the
compiler do not change, so their library suites were run by the final
only.

Fable accepted the candidate ad21b26b on the second machine, and Gemini
on the first (seq 61594). Plan and candidate were signed as 9966a373 on
plan 2b2278e9, with the same trees.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record every count is that of ADR 0518. Every cumulative row is at least
0.91% below its anchor.

FINAL-v1 on the signed 9966a373 is the one complete final. It passed all
123 checks in 4,451.5 s (RESULT 42c1a9a6). It started with 188.5 GB free
by its own record and ended with 129.3 GB. The lowest was 117.8 GB, read
every 5 s; the start less the peak of the build, 72.6 GB, is 115.9 GB.

The gate of the final (RESULT 6b15dac4) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 36f1c461). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
