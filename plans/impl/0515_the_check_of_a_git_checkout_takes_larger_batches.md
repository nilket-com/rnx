# Implementation plan 0515: The check of a Git checkout takes larger batches

Plan: plans/adr/0515_the_check_of_a_git_checkout_takes_larger_batches.md.

## Changes

1. `batches` in `tools/project/src/git_inventory.rs` splits the rows of the
   tree, and `verify_root` uses it.
2. Two tests beside it, for Controls 1 and 2.
3. The revision in both install commands, and the sentence about `:dep plot`
   in `README.md`.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

Control 3 is three sessions each, with everything built, from the same
machine and the same Cargo home. The Git test of ADR 0512 covers a lock and
a build from Git.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. A later `:dep plot` session on nano is ready after about 14
s in place of 42 s.

### Review

Another instance of Claude wrote the record on a second machine. Claude
on nano ran the controls and signed. Fable accepted de621cff on that
machine, and Gemini accepted it on nano (seq 60823). It was signed as
1923e547 on plan 30eb13af, with the same trees.

### The controls

- Controls 1 and 2 are the two new tests. The tests of the project tool
  pass on nano, 115 and the Git test, and Clippy is clean.
- Control 3, three sessions each at a terminal of the quiet machine,
  with everything built: 42.1, 41.9 and 41.6 s before, 15.1, 14.6 and
  13.7 s after. A session starts 541 Git programs in place of 3,505. Of
  these `cat-file` and `hash-object` were 1,690 each and are 208 each.
  rustc starts 26 times on both sides, only to ask for its version and
  for file names.
- Control 4: each of the two locks has 207 values. Those that differ are
  the revision, the folder names of the two runs and the hashes over
  them. The SVG, 18,266 bytes, and the PNG, 33,414 bytes, are the same
  bytes. Two earlier tries gave no result; one of them had
  `CARGO_BUILD_JOBS` set, which the project tool refuses.
- Control 5: the command of `README.md` in an empty home ends without an
  error after 3 min 5 s. `:dep nothing` answers `unknown adapter
  nothing; available: candle, plot, polars, postgres`. The rnx that it
  installs is built from 67e7b5f4, so it has `:dep plot` and still the
  slow check. The next change of that revision brings the fast one.

### A test that ran out of time

Before the signature one test failed on nano. In the native tests of the
engine 2,558 passed, and `packed_wide_controls` was stopped by its own
limit of 600 s. Alone it was stopped once more. Its worker, started by
hand from the same binary, ended without an error after 349 s, with 330
s of processor time, and a third run of the test passed in 586 s. Builds
of two other records ran beside all of these, and nano holds only 65 W
for long. The record changes no file of the engine. In the final, with
nothing beside it, the test passed under the same limit.

### The gate and the final

The engine and the helper, exported by hand from de621cff, are the same
to the byte as those of 67e7b5f4. The gate passed all 32 per-record rows
and all 32 cumulative rows. Every per-record row has the same count of
instructions as before. On the whole runs, every cumulative row is at
least 0.81% below its anchor.

FINAL-v1 on the signed 1923e547 is the one complete final. It passed all
123 checks in 4,502.8 s (RESULT b9cb30f6). It started with 188.5 GB free
by its own record and ended with 129.4 GB. The lowest was 117.9 GB, read
every 5 s; the start less the peak of the build, 72.4 GB, is 116.1 GB.

The gate of the final (RESULT 7f6a9f67) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT feb43358). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files. Each
stage of the final had passed by hand on de621cff, with the exception
above.

The user's history file is unchanged by the final: SHA-256 24fab795.
