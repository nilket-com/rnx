# Implementation plan 0513: An rnx session asks for plot

Plan: plans/adr/0513_an_rnx_session_asks_for_plot.md.

## Changes

1. Add the entry to `tools/project/src/catalog.rs`, the name to the error
   for an unknown adapter, and both statements to the test that writes a
   Git declaration.
2. Add a test of three roots inside each other to the fingerprint tests. It
   counts the reused trees when `test-support` is on.
3. Say in the adapter's README how to get it, for the prompt and for a
   project, name it in the README of the repository, and correct the list
   of adapters in the README of the project tool, where Candle is missing.

## Checks

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- \
  --test-threads=1
cargo test --locked --manifest-path tools/project/Cargo.toml \
  --features test-support -- --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml \
  --all-targets --features test-support -- -D warnings
```

`:dep` fetches the revision that rnx was built from. So Controls 1 to 3
and 5 run against a private origin that holds the commit, as record 0067
did, or against `RNX_DEP_RUNTIME`, which shares no build directory and
cannot stand for Control 3.

The directory of Control 3 is `<cache>/build/<key>`, with the key of the
shared build in the lock. The trace is `strace -f -e trace=file` on
`rnx project run`, searched for that path and for `rnx-build`.

Measure the first `:dep plot` with an empty cache, a second session, a
second project, and the space of the entry on the disk.

## Results

Outcome: accepted. The complete final of the signed commit passed all
123 checks. `:dep plot`, `rnx project add plot` and mixtures with the
other adapters work.

### Before the signature

- A project that names `adapters/plot` by path, with rnx from 282f3ab5 on
  nano, offline, one run each: the first lock takes 1.6 s, the build
  69.9 s and the run 0.24 s. A second project builds in 1.4 s. The entry
  in the cache has 895 MB, of which 862 MB are Cargo's build directory.
  This is a private build. The shared one from Git is not measured yet.

- The library tests of the project tool on d8c8a66f, on nano: 113 pass,
  and 114 with `test-support`. The Git test was not run beside them; the
  final runs it. Clippy is clean both ways.
- The three child tests of the fingerprint tests pass on 37774bf7 with
  `GIT_PAGER=cat` set, without and with `test-support`. With a wrong
  name planted in one of them the parent test fails.

### Review

Another instance of Claude wrote the record. Claude on nano ran the
controls and signed. Fable and Gemini reviewed. Gemini held d8c8a66f
because a child test whose name matches nothing also ends without an
error (seq 60698). 37774bf7 checks that one test ran and passed. Both
accepted it, Gemini in seq 60703 and Fable by message. It was signed
with the same trees as c9a0a3ef on plan 0afd2f33.

### The controls

Controls 1 to 5 ran on d8c8a66f, whose product code is that of the
signed commit, from rnx and `rnx-plot` built in a clean clone. The
GitHub address led to a local bare copy that has the commit, with a
Cargo home and project caches of their own. The crates were already
downloaded. Each time is one run, and other builds ran beside most of
them.

- Control 1, at a terminal: the first `:dep plot` with an empty cache is
  ready after 119 s, a second session after 46 s. Three more sessions on
  the quiet machine, after the final, take 41.6, 42.1 and 42.3 s.
  `plot::svg(page)?` gives the same string in both sessions and in
  `rnx-plot`. `:dep nothing` answers `unknown adapter nothing;
  available: candle, plot, polars, postgres`. `:dep plot polars` gives
  both modules.
- Control 2: a first project from Git locks in 30.2 s, builds in 100.2 s
  and runs in 0.03 s. A second one locks in 15.6 s, builds in 20.5 s and
  runs in 0.03 s. Both write the bytes of `rnx-plot`. The cache then has
  855 MB.
- Control 3: with the shared build directory away the program writes the
  same bytes. None of the 525 lines of its trace names the directory.
- Control 4 is the new fingerprint test.
- Control 5: Candle and Polars build in 1,025 s and run on the embedded
  engine. With `plot` added the declaration before it is unchanged, the
  build takes 397 s, the output is the same, and the lock records
  `current` with the reason `native_set`. `df.height()?` works there, on
  the legacy VM.
- Control 6, on the two programs the gate built: a file that prints 42
  takes 31,727,540 instructions, against 31,727,528 from a023a165. The
  engine in both is the same to the byte.

### The gate and the final

The gate passed all 32 per-record rows against a023a165 and all 32
cumulative rows. Every per-record row has the same count of instructions
as before. On the whole runs, every cumulative row is at least 0.81%
below its anchor.

FINAL-v1 on the signed c9a0a3ef is the one complete final. It passed all
123 checks in 4,356.7 s (RESULT 26480daa). The stage `project-suite`
took 906 s in it. It started with 184.8 GB free by its own record and
ended with 125.7 GB. The lowest was 114.2 GB, read every 5 s; the start
less the peak of the build, 72.5 GB, is 112.3 GB.

The gate of the final (RESULT b7049ffd) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT c94e8de3). Before
the start, that commit also passed the subjects, the preflight, the
check of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 24fab795.
