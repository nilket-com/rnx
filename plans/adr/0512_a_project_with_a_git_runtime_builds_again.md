# ADR 0512: A project with a Git runtime builds again

Status: Proposed

Base: main at 282f3ab5 (ADR 0511).

## Problem

An installed rnx takes adapters from the Git revision that it was built
from. On main this fails for every adapter and also without one, at two
places, one after the other. Measured on nano with rnx from 282f3ab5:

1. `rnx project lock` and `:dep polars` stop with `No such file or
   directory (os error 2)`. A lock records the manifest of a Git package
   relative to its checkout. `project_files.rs`, from ADR 0326, reads that
   path as if it were absolute. For the runtime it is `Cargo.toml`, with an
   empty parent.
2. With that repaired, `rnx project build` compiles for 83 s and then
   refuses: `the executable references the shared build directory`.
   Record 0069 has a project from Git compile in a directory that others
   share, and publishes nothing that contains the directory's path. Since
   rnx has native code, every executable contains it five times:
   `cranelift-codegen` includes files that its build script generated
   there, and their panic locations hold the path.

Projects with a path runtime have neither fault. No suite builds a project
from Git, so nobody saw it.

The test for this record showed a third fault, which every project build
with the embedded engine has. `image.sh` replaces `MAKEFLAGS` with
`CARGO_MAKEFLAGS`, which exists only in a build script. When the project
tool calls the script, a caller's job pool is lost, and the engine image
compiles with one job per CPU.

## Decision

1. The recorded manifest is joined to the recorded checkout at the three
   places that use it. The lock does not change its form.
2. A build in the shared directory gets `--remap-path-prefix` for that
   directory, which becomes `rnx-build` in source locations. The path of a
   panic location is a name for a reader of the message, and nothing opens
   it. `env!("OUT_DIR")` keeps the real path, so the scan of record 0069
   still finds an adapter that reads the directory. The scan itself is not
   changed and has no exceptions. Build scripts see the flag in
   `CARGO_ENCODED_RUSTFLAGS`. One that copies its flags into the program
   copies the path too, and the scan refuses that program.
3. The flag goes on Cargo's command line as `target.<triple>.rustflags`,
   beside the build directory. Cargo joins it with the `rustflags` of the
   same table in the user's configuration, the only ones that record 0067
   admits, and puts it last, where rustc prefers it. `build.rustflags`
   would be dropped when the user has any. `RUSTFLAGS` stays refused.
4. The tag in the key of the shared directory goes from 1 to 2. The flag is
   the same for every build in one directory. A tool from before this
   record would compile the same units without it, and the two would undo
   each other's work. If such a tool builds a lock of a later one, it uses
   the new directory without the flag, and the scan refuses the result. The
   key is written into the lock and is not computed again, so an existing
   lock stays valid and keeps its directory, where Cargo compiles
   everything once more because the flag is new.
5. A program that uses `file!()` or a panic's location in generated code to
   find a file at run time gets `rnx-build/...` and does not find it.
   Before, the scan refused such a program. It is the reader of record 0069
   that the scan does not see, and the declaration `shared_build = true`
   rules it out. The name is relative, so the read fails unless there is an
   `rnx-build` in the directory where the program was started.
6. A test in the suite of the project tool takes real projects through
   lock, build and run. Its origin is a Git repository made from the
   working tree and named by a `file:///` URL. The suite runs in the stage
   `project-suite` of the final.
7. `image.sh` keeps `MAKEFLAGS` when `CARGO_MAKEFLAGS` is absent. For a
   build script nothing changes. Without this the new test would compile
   beside the other stages of a final and outside its job pool.
8. Not in this record: private builds, whose executables may name their
   own directory, and new adapters.

## Controls

1. A project with a Git runtime locks, builds and runs, without an adapter
   and with Postgres. Both locks record a shared build. Neither
   executable contains the path of the shared directory, and both contain
   `rnx-build/release/build/cranelift-codegen`.
2. An adapter that reads its `OUT_DIR` at run time and declares
   `shared_build = true` is refused with the text of record 0069. No
   receipt is written, and `run` fails.
3. With the shared directory removed, both programs of Control 1 run.
4. A Git package is found in the root of its checkout and below it. A
   missing and an ambiguous one are errors. A Git runtime selects the same
   file route as a path runtime, also with Candle and Polars.
5. The two settings are valid TOML and keep a path with spaces, quotes and
   an equals sign.
6. `:dep polars` at a terminal of an rnx built from the commit restarts the
   session with Polars. A project with Candle and Polars from Git builds
   and runs on the embedded engine. A user's own `rustflags` still apply.
7. Under a job pool of six, the test of Decision 6 never has more than six
   compilers at once.
