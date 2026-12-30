# rnx project

Local source packages and native extensions, dispatched by the built-in CLI.
The implementation remains a separate Cargo workspace with no runner
dependency. Defaults-off runner consumers omit management and its dependencies.

For first use, install one binary and open its session:

```sh
cargo install --git https://github.com/nilket-com/rnx \
  --rev 5311f57778f435e1f6be55d606decaac8de30c31 rnx --locked
rnx
```

At the prompt enter `:dep polars` and consent. Cargo, Rust, Git and native build
tools must be on PATH. There is no companion install or default runtime-store
setup. A cold build takes minutes; a cached assembly avoids compilation. The
restart clears bindings, retains history and prints a scratch reopen command.

For a project whose manifest you already have:

```sh
rnx project lock --manifest app/rnx.toml --offline
rnx project build --manifest app/rnx.toml --offline
rnx project session --manifest app/rnx.toml
rnx project eval --manifest app/rnx.toml -- '1 + 1'
rnx project run --manifest app/rnx.toml -- argument1 argument2
rnx project run --manifest app/rnx.toml --verify -- argument1 argument2
```

This is an unpublished Git/source distribution. `cargo package` refuses the
unpublished internal path dependency; no registry package is claimed. A separately
built `rnx-project` compatibility executable uses the same implementation with
the old argument grammar (`rnx-project lock`, `rnx-project runtime`, and so on).
It is not required beside the built-in CLI and is not a shell forwarding wrapper.

Git declarations now support the complete dependency transition. A clean built-in CLI
build with known repository coordinates can acquire its own revision through
Cargo after consent; dirty/unknown builds print an explicit path override.
No default runtime installation or companion executable is needed.

A format-2 manifest declares exactly one of `path` or `git` plus a full `rev`
for each runtime/native package. `rnx project add` uses the runtime's source form.
Format-1 path manifests and their existing lock/receipt/cache formats keep their
original readers and content checks. Relocking never promotes an old artifact.

For Git sources, ordinary launch trusts Cargo's checkout at the recorded URL and
revision: it reads no native source contents and invokes neither Git nor Cargo.
Editing bytes inside that checkout can go unnoticed until an explicit check.
Lock, build, attachment and `--verify` authenticate raw Git objects, working-tree
bytes, executable bits and tracked paths, without filters. Only the root regular,
bounded `.cargo-ok` marker is exempt as transport bookkeeping; ignored build
outputs retain the path inventory's limitations. Path dependencies still receive
full content checks on every launch, including in mixed projects.

**Lock may reset Cargo's Git checkout and discard edits made inside it.** Cargo
owns acquisition: a different HEAD or missing completion marker can cause Cargo
to recreate the checkout. Lock reports that reset and verifies the resulting
bytes against the resolved revision before publishing the lock pair. Build,
attachment and `--verify` never repair source content. Their refusal prints the
project's lock/build recovery commands. If Cargo considers an edited checkout
fresh, lock also refuses; restore those edits before retrying. No verification
step silently rewrites bytes to make its check pass.

`--manifest` is required; there is no upward search. Paths inside a manifest are
relative to that manifest. Only lock resolves the Cargo graph. Build uses
`--locked`, the release profile and the compiler's host target; run never invokes
Cargo or rustc, builds anything, repairs a lock or requires a network connection.
**Launch checks your Rune and path sources, trusts Cargo’s Git checkout and your build output unless you ask it to verify.**

By default, matching artifact size, modification time, executable-bit state and
Unix device/inode avoid rereading the executable. A mismatch triggers a full hash
against the known digest; matching contents refresh the receipt, different
contents refuse. `run --verify` always hashes the artifact. It is accepted once,
in either order with `--manifest`, before `--`; lock/build do not accept it.
Run passes everything after `--` as script arguments. Direct runner flags before
`--` are not exposed by this first project CLI. Build chatter goes to stderr.

## Inspect and remove retained storage (Linux)

List before choosing a full entry ID. Optionally name projects to see their
recorded references; repeat `--manifest` for each project you want checked.

```sh
rnx cache list --manifest app/rnx.toml
rnx runtime list --manifest app/rnx.toml
rnx cache remove "$ID" --dry-run --manifest app/rnx.toml
```

Listings and dry runs print bounded, sorted JSON with paths, pending entries,
logical sizes and allocated-byte estimates. They take no writer lock and do not
refresh receipts, hash artifacts, invoke Git/Cargo, or change project files.
Annotations read only the named manifests, locks and receipts. They describe
recorded paths, not authenticated or fresh builds. Missing, unsupported, corrupt
or observably changed project documents are marked indeterminate and return a
nonzero status. Local and override artifacts are distinguished from shared
entries. **Only the manifests named are checked; other consumers may exist.**
No search, reference registry or lifetime lease makes an unannotated entry safe
to remove. Allocated bytes are estimates, not promised reclaimed space.

Stop every consumer of the entry first: older tools and surviving build children,
direct executions, sessions, servers and notebook kernels. Update or abandon
projects and kernelspecs that still name it. Removing a runtime may delete the
only remaining source copy. Then acknowledge that quiescence explicitly:

```sh
rnx cache remove "$ID" --quiescent
rnx runtime remove "$RUNTIME_ID" --dry-run
rnx runtime remove "$RUNTIME_ID" --quiescent
```

Removal accepts one full lowercase 64-character hexadecimal ID, never a prefix
or a version sweep. The selected runtime is protected; select or install a
replacement first. An unreadable selection refuses. Busy build/install writers
also refuse, but their locks do not represent running consumers. `--manifest`
is accepted only for list and dry-run; it never authorizes deletion.

After a complete preflight, removal renames the whole entry to `removing/ID`
before deleting any contents. Interruption after that point may leave pending
data; the error prints the exact command to resume. Resume acts only on pending
data, preserving a new visible entry rebuilt under the same ID:

```sh
rnx cache remove "$ID" --resume --dry-run
rnx cache remove "$ID" --resume --quiescent
```

The same options apply to runtime removal. Lock files remain in place. Internal
symlinks are unlinked as leaves; control-path symlinks, special files and mount
crossings refuse. Linux must support the guarded `openat2` operations; there is
no path-based fallback. Other platforms refuse maintenance before writing.

An absolute `--root PATH` overrides the store for these maintenance commands
only. Otherwise cache selection uses `RNX_PROJECT_CACHE`, then `XDG_CACHE_HOME`,
then `HOME`; runtimes use `XDG_DATA_HOME`, then `HOME`, as for builds/installation.
The user's root symlink is canonicalized; managed paths below it are guarded.
An invalid selected root never falls back. Missing roots are reported without
creation. Unknown entry documents remain owned data that can be inspected and
removed; this is not an authentication or repair command. There is no automatic
pruning or deletion of local project/scratch directories.

In the Linux closing run, a whole copied Polars entry had 3,745 filesystem nodes:
listing took about 20 ms and removal about 0.59 s, freeing about 1.60 GiB.
A combined entry had 3,905 nodes; after interruption, resume took about 0.60 s.
The installed-runtime copy freed about 11 MiB in 0.24 s. These are single-host
observations on copies, not a speed or exact-space guarantee; the
[closing evidence](https://github.com/nilket-com/rnx/blob/main/plans/0066_removal_is_an_explicit_ownership_decision_closing_evidence.md)
separates node counts, logical/allocated estimates, wall time and measured free
space, including the bytes already deleted before resume.

### The shared build directory

Record 0069: an assembly whose runtime is a Git declaration and whose
natives are all Git declarations carrying `shared_build = true` compiles in
one directory per cache root and build context, `<root>/build/<key>`, so a
second assembly over the same natives compiles only its own wrapper. `rnx cache list` shows it as
`build-<key>` with its size and the number of local entries whose ready
document names it (what the tool recorded, not every consumer). Removing an
entry never touches it. `rnx cache remove build-<key> --quiescent` removes
it through the same rename-then-delete path; it refuses `busy` while any
build holds the directory's coordination lock (`locks/build-<key>.lock`),
and an interrupted removal is listed and resumed under the same name. The
shared directory is Cargo's intermediate output, and Cargo may rewrite a
build script's output there when its declared inputs change; an executable
that reads such output at runtime must not be built in it, which is what
the declaration promises (see "Add a known adapter"). Where that promise is
kept, executables published from shared builds hold no reference to the
directory and removing it breaks none of them; the tool refuses publication
of an executable that holds the directory's path, but cannot detect a reader
that learns the path another way, so the guarantee rests on the declaration,
not on the scan. Code that a build script generated is compiled from the
directory too. The tool lets the compiler write `rnx-build` for the directory in
source locations (ADR 0512), so a panic message in such code names
`rnx-build/release/build/...`, and a location is not a reference.


## Open the project's prompt

After the explicit lock and build above, `session` opens the assembled executable's
REPL with its native extensions, including Polars. `eval` takes exactly one source
argument after `--`; quote it in your shell. Neither command runs the manifest's
entry file, builds anything, or imports mapped Rune packages. Module declarations
remain unavailable in eval and sessions. Source dependencies are still checked
for changes even though these modes do not use a source map.

```sh
rnx project session --manifest app/rnx.toml --no-splash --color=never
rnx project eval --verify --manifest app/rnx.toml -- '1 + 1'
```

Session and eval accept `--verify` and `--color=auto|always|never` once, before
any `--` boundary, in either order with `--manifest`. Only session accepts
`--no-splash`. Session takes no positional arguments or trailing `--`; eval takes
exactly one source argument, including an empty string. `--offline` belongs only
to lock/build. Run's existing script-argument boundary is unchanged.

All three launch modes share the receipt and source checks described below.
They inherit your working directory: relative CSV and Parquet paths refer to
where you launched the command, not the manifest directory. Session loads your
usual rnx settings; eval does not. The executable owns the terminal, history,
signals and exit status, with no proxy process. Reset clears bindings and retains
extensions. A declaration with `presentation = true` shows a bare top-level
frame as its bounded preview; a frame inside a container, or any frame where
the field is absent, stays opaque and `preview()` gives the same text. Opening a session releases the project command lock, and verification
runs once before launch, not again between inputs. Rebuilding a project does not
change an already-running session.

## Add a known adapter

The tool ships a small catalog of adapter declarations:

```text
$ rnx project adapters
NAME      PACKAGE       HOOK       PATH BELOW RUNTIME
polars    rnx-polars    plain      adapters/polars
postgres  rnx-postgres  lifecycle  adapters/postgres
candle    rnx-candle    plain      adapters/candle
plot      rnx-plot      plain      adapters/plot
```

In an existing application with a `[runtime]` path, add a name, then explicitly
lock, build and open the new executable:

```sh
rnx project add --manifest app/rnx.toml polars
rnx project lock --manifest app/rnx.toml --offline
rnx project build --manifest app/rnx.toml --offline
rnx project session --manifest app/rnx.toml
```

Use `--offline` only when the needed Cargo dependency sources are already cached;
omit it from lock/build when they need to be fetched. `add` itself never fetches,
builds, invokes Cargo or starts a builder. Both `polars` and `postgres` can be
given in one add command, before or after `--manifest`. Names are case-sensitive.
Custom adapters still use explicit native tables; there is no registry lookup.

The adapter must exist under the project's declared runtime checkout, at the
listed path. Listing a name does not claim that its sources are installed. Add
checks the shipped Cargo layouts and their direct dependency on that runtime;
compilation and startup remain separate checks. A prebuilt executable override
or a source-only manifest cannot gain adapters with add.

For `[runtime] path = "../rnx"`, add writes a normal `[native.polars]` table with
`path = "../rnx/adapters/polars"`, package, builder and hook, and for Polars
`presentation = true`, which makes a bare top-level frame show its bounded
preview in a session or notebook (the adapter's exported `present` function
registers it; the wrapper calls `.present(name, ...)` beside the builder call).
The field is optional and defaults to false; an existing declaration keeps its
choice, and enabling it changes the generated wrapper, so the project relocks
and builds once. Relative paths stay relative, absolute paths stay absolute. No catalog selector remains in your
manifest or lock, so future catalog changes cannot reinterpret it. Moving a
relative source layout still requires relocking its canonical build identity.

For a Git runtime (`[runtime] git = …, rev = …`, the form `:dep` writes), add
also writes `shared_build = true` for both catalog adapters: the
maintainers' statement that nothing in the adapter's dependency graph reads
retained build output at runtime, so the assembly may compile in the shared
build directory (record 0069). An assembly shares only when its runtime and
every native are Git declarations and every native carries the field; a path
declaration keeps a private directory whatever it declares. The field is
optional, defaults to false, and is left alone on an existing declaration.
An adapter author who declares it for a graph that does read retained
output breaks their own executables when that output is rewritten or
removed; the tool refuses the detectable case (an executable that holds the
directory's path) and names the declaration to drop.

Add preserves existing text and appends missing tables in name order. An
equivalent existing declaration is a no-op that does not touch the manifest;
a different declaration under the same name refuses. A closed inline `native`
table may need to be rewritten as explicit tables by you before appending. All
names and the whole candidate are validated before one manifest replacement.
The original and candidate are each limited to 1 MiB, with at most 32 requested
names and the existing limit of 256 declarations per table.

The project command lock excludes other tool writers. Add rechecks bytes and
file identity before replacing the manifest, but cannot prevent an arbitrary
editor from racing the final rename. Before-rename failure leaves the original;
after-rename failure can leave the complete new file and reports that replacement
happened without confirmed durability. Ordinary permission bits are preserved;
other filesystem attributes are not copied. A stale `.rnx/add-manifest.new`
refuses rather than being followed or overwritten; remove it only when no project
command owns it. No lockfile, receipt or cache entry is updated by add: after an
addition, old launch refuses until explicit lock/build. An already running
session keeps its executable and bindings; add does not load into that process.

Listing is platform-independent. Manifest mutation retains the tool's existing
Unix supervision requirement; Linux is exercised and Windows add refuses.

## Files you commit

The generated form writes exactly **rnx.lock** and **rnx.Cargo.lock** beside
rnx.toml. The former is bounded, deterministic, readable JSON; the latter is
Cargo's own lockfile. Source and native inventories are separate, with package
associations separated from shared tree hashes. No generated wrapper, receipt,
source map or executable is written beside the manifest.

Project-local state is under `.rnx/`, which contains its own `.gitignore` with
`*`: command lock, derived source maps and receipt.json. New generated projects
build their assembly, target tree and executable in the shared cache described
below. Old local artifacts are retained under their project’s `.rnx/`.
An executable override writes only rnx.lock and removes an obsolete generated-form
rnx.Cargo.lock after publication. Run `build` to verify the locked binary and publish receipt 4; no Cargo is
needed for that override build. Launch refuses a missing or mismatched receipt.

## Shared assemblies and existing projects

An explicit `lock` now writes format 3 for generated and override projects. `build` reports
`built shared assembly` or `attached shared assembly`, naming its key and artifact.
Two projects with the same installed native dependencies and build context share
that artifact; application scripts and source mounts stay project-specific.
A ready hit skips compilation, but fully hashes the artifact before publishing
the project's receipt. Launch never builds, attaches or repairs a missing cache.

Locks 1–2 and receipts 1–3 are no longer accepted by this tool. A refusal names
the manifest and prints shell-quoted commands using the current tool's path:

```sh
rnx project lock --manifest path/to/rnx.toml
rnx project build --manifest path/to/rnx.toml
```

Refusing an old lock or receipt does not rewrite it, refresh its stamp or execute
its artifact. Explicit lock and build publish the current formats. Overrides
keep their declared executable path but also require both commands. A generated
assembly receives a new BLAKE3 key and is built at that key's retained location;
an old binary is never promoted, because its build location can affect behavior.
A second consumer can attach to a ready entry under the new key without compiling.

Relocking reclaims no disk space. Old local binaries, shared entries and runtime
installations stay: older tools, live sessions and kernels can still reference
them. A new Polars assembly can occupy another approximately 1.5 GB. Removal is
the record immediately after 0065; a superseded key is not proof of no users.
For an installed runtime from the SHA-256 format, `runtime show`, `runtime select`
and `:dep` in the built-in CLI print the exact command for its retained source, for example:

```sh
rnx runtime install --from '/your/data/rnx/runtimes/entries/OLD_ID/source'
```

That explicit command authenticates the old source against its recorded SHA-256
identity and checks its Git administration/objects before importing it under a
new BLAKE3 ID. It works after the original checkout is gone. Corrupt content is
refused; only validated Git permission drift may be tightened. The old entry and
its provenance stay in place. The new document records the original source
provenance, the new installing tool/time, and `migrated_from` outside its identity.
Repeating the migration reselects the new entry without rewriting its provenance.

Migrating the default does not retarget an existing project or scratch. An old
project still names its old retained source; explicit relock/build uses that path
with new identities. An older tool, live session, or kernelspec may keep using its
old artifact and retained build outputs. Migration removes none of them. It is
not a runtime-code upgrade or a launcher/runtime compatibility check.

To select a private root before locking:

```sh
export RNX_PROJECT_CACHE="$HOME/.cache/rnx/assemblies"
rnx project lock --manifest app/rnx.toml --offline
rnx project build --manifest app/rnx.toml --offline
rnx project session --manifest app/rnx.toml
```

Without that override, selection uses `$XDG_CACHE_HOME/rnx/assemblies`, then
`$HOME/.cache/rnx/assemblies`; relative paths refuse. A user symlink to the root
is allowed and canonicalized. That canonical root is part of the locked identity.
An explicit different selection requires relock. Managed descendants refuse
symlinks, special files and group/other-writable directories. Cargo's child gets
a private umask so its target directories follow that policy too.

Cargo resolves and builds from the cache, not the application's working directory.
A project-local Cargo config or toolchain file outside that search chain refuses
rather than being silently ignored. Canonical native paths, the locked graph,
allowed external inputs and toolchain selection participate in the shared key.
Moving a native package or the cache creates a different identity even when its
source bytes are identical.

The cache retains entire `entries/<key>/` directories: assembly sources, target
outputs (including files embedded through OUT_DIR), digest-addressed artifacts
and readiness. There is **no automatic eviction**. Disk use grows with distinct
assemblies and includes full Cargo targets, not just the executable. Remove a
whole entry only after all its sessions, kernels and other consumers have stopped;
the tool does not track that condition. Missing entries require an explicit build.
Never delete only a retained auxiliary build-output directory from a live entry.

The Cargo config audit permits `http`, `net`, `registry`, `registries` and
`term`, plus `linker` (a nonempty string) and `rustflags` (an array of strings)
under `[target.x86_64-unknown-linux-gnu]`. For example:

```toml
[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "link-arg=-fuse-ld=mold"]
```

The config bytes remain part of the assembly identity; changing them requires
relocking and building. External compiler and linker binaries are not
fingerprinted, including those selected by this config. Other target keys,
`build`, `env`, `profile`, `alias`, `source`, `patch`, `paths` and `unstable`
remain unsupported. Project-local Cargo config is not a workaround.

This is trusted, non-hermetic reuse. Build scripts and proc macros can observe
unrecorded external state; a hit reuses their earlier output rather than rerunning
them. Choose a fresh private root and relock/build when a fresh build is required.
Auxiliary outputs are retained, not recursively authenticated on each launch.
Shared startup and real Polars disk/attachment costs are measured in 0061 gate 5;
this integration does not claim that attachment is instantaneous.

The command lock is an OS advisory file lock, released even if a process dies.
The two public files cannot be replaced with one filesystem rename. Publication
stages and syncs the bytes, replaces Cargo's file first and rnx.lock last; the
JSON lock commits the exact Cargo digest. Cooperating commands serialize. An
interruption between replacements can leave a mismatched pair, which build/run
**refuse**, rather than accepting mixed generations. Run lock explicitly to
recover. A normal publication failure attempts to restore the old JSON first and then
the old Cargo bytes. There is no claim of an atomic snapshot against an editor or git.

Build first validates the lock, preserving the receipt on a format refusal, then
removes the old receipt before attempting work. A shared build rechecks
project and assembly inputs before attachment and publishes a version-4 receipt
binding the project-lock digest, assembly key, executable digest and metadata
stamp. Override build publishes version 4 without an assembly key. The shared
ready document (version 2) is committed
last under a per-key lock, after full artifact verification; a waiting builder
re-inspects readiness rather than treating lock release as success. A failed
project attachment can leave a valid shared entry without a project receipt.

All launch modes recheck lock pairs, declarations, source/native contents and
generated wrapper identity. Shared launches additionally validate the small ready
binding, but do not scan Cargo's target tree. Identical derived maps are compared
and reused; only run publishes or reads them. Missing generated receipts require
build even if a shared entry is already ready. Old local receipts are never
interpreted as shared attachments.

Old receipts require explicit lock and build. Malformed receipts refuse; launch never makes changed contents trusted by
changing the digest. Receipt refresh is atomic. A harmless touch or identical
replacement costs one full check, then subsequent launches become fast again.

This is trusted local build output, not a content-authentication boundary. The
default can miss a same-size in-place edit if its mtime is restored or the
filesystem cannot distinguish the timestamps. Identity reuse or manipulated
metadata/receipts can also defeat metadata checks. Use `--verify` for a full
content check. Neither mode makes verify-then-execute atomic against concurrent
replacement. Source edits, including same-size/restored-mtime edits, still use
content fingerprints and are refused until the project is refreshed.

In the 0059 per-project measurements on the small Polars application, the old
project launch took about
155 ms, the metadata default 29 ms, explicit `--verify` 95 ms, and generated-direct
11 ms. These are whole CLI runs on one pinned Linux host, not notebook timings
or universal latency bounds. At that 0059 checkpoint, native input checks were
about 17 ms. Legacy migration and metadata-mismatch refresh each took about 98 ms on this example;
they are separate first-use costs, not part of the warm default number.

The 0061 shared-cache measurement used two different applications with the same
Polars extension. A fresh entry with an empty Cargo target took 106 seconds to
build on that host, with dependency sources already cached and Cargo offline.
The second application attached to the existing entry without compilation:
566 ms for its first attachment, and a 315 ms median across ten subsequent
pinned measurements. Attachment includes a full executable hash, input checks,
tool-version checks and receipt publication; it is not free.

Everyday shared launches of the tiny pipeline took about 31 ms, versus 11 ms
direct and 97 ms with `--verify`. Eval and first prompt each added about 20 ms
over direct, within the same 25 ms gate. These are single-host measurements,
not latency promises. The complete retained entry occupied **1,570,058,240 bytes
(about 1.46 GiB)** on disk, including its assembly, Cargo target and 107 MB
artifact. Two applications shared that one entry. Distinct assembly keys retain
additional whole entries; there is no automatic eviction. Do not keep only the
executable: trusted build scripts can make it depend on retained build outputs.

The final 0065 measurement separates the runtime floor from adapter cost. These
are milliseconds added by project run/eval/first prompt over the matching direct
executable, summarized across two repeats on the same pinned Linux host:

| Native layout | Runtime only | +1 adapter | +2 | +3 |
|---|---:|---:|---:|---:|
| Eligible nested roots | 12.3 | 13.1 | 13.4 | 13.7 |
| External roots | 12.3 | 16.4 | 20.2 | 23.8 |
| `GIT_EDITOR` exported | 12.4 | 16.7 | 20.5 | 24.3 |
| Nested repositories | 12.3 | 16.4 | 19.7 | 23.1 |

The constant runtime contains 443 files and about 7 MB, including both shipped
adapters and a full-sized renamed PostgreSQL copy. Eligible reuse reads those
443 files once even with a 14,000-entry ignored adapter build directory. External
roots, repository boundaries and inherited Git variables retain independent
checks. These are observed costs, not a universal latency bound. The accepted
gate-5 first-adapter miss of 0.016205 ms stays recorded; all six closing comparisons
passed. At two adapters, deeper paths added about 1.2 ms, while an equally long
shallow path added about 0.3 ms.

For the one-native measurement, full `--verify` eval took about 55.5 ms against
95.4 ms at baseline. Full-hash attachment took about 170 ms against 265 ms, with
compilation trapped. Ordinary launches still read source content every time;
this work adds no persistent source-verification cache. Old assembly and runtime
entries remain on disk for their existing consumers; removal is the next record.

## Inputs and build policy

Source trees include regular files recursively, excluding `.git` directories and
only the project's own outputs at the application root. Native path packages use
Git-tracked **working-tree bytes**, so dirty edits count. Missing tracked files,
untracked non-ignored files, submodules, symlinks, special files and non-Unicode
names refuse. Ancestor workspace, config and toolchain candidates are recorded,
including absence. Shared native roots are hashed once with each association kept.

On Unix, overlapping native roots can reuse file observations within a single
inventory when they share a proven Git worktree. Each represented file is still
charged to each root. Repository boundaries on the child-root ancestry or paths
to tracked files prevent reuse. Ignored build directories are not walked and do
not prevent reuse. Any inherited `GIT_*` variable, including the common
`GIT_EDITOR`, still selects independent per-root inventory and its higher cost;
there is no whitelist yet. In the measured eligible Git topology, three
tool-issued Git calls create four Git processes because Git starts an internal
child; call counts are not process counts.

No observation is cached across commands. Every command reads source contents
anew, but this is not an atomic snapshot. Shared Git administration and directory
boundaries are rechecked once per enclosing observation before its first reuse;
each child rechecks its own files. A same-size edit with restored metadata after
the shared read, or a tracked addition after the shared index check, may be missed
until the next command. Record 0065 demonstrates both observation windows.

A native rnx path dependency covers the whole tracked repository, including plans
and nested adapters. A plan edit therefore invalidates a project's build identity.
Narrowing that input set would be a separate root decision. A project whose
lockfiles are inside a native package root refuses: hashing a lock into its own
native input digest would be self-referential. Put the project outside that root;
the tool does not invent an exclusion from the native contract. A source root
containing the project similarly refuses unless it is the application entry root
where the explicit output exclusions apply. Moving a project
preserves content hashes where bytes and modes match, but absolute paths in the
map, inventories and generated assembly change: relock and rebuild explicitly.

Configuration includes stop the audit. Build-affecting Cargo config overrides
are refused: only http, net, registry, registries and term tables are allowed.
CARGO_* environment overrides except absolute CARGO_HOME, and RUST* overrides
except RUSTUP_HOME/RUSTUP_TOOLCHAIN, are refused by name without printing values.
Toolchain selection is recorded through actual rustc -Vv and cargo -V output;
build compares it with the lock. Run needs no installed compiler and validates
the provenance of its already-built artifact instead. Arbitrary trusted build
scripts/proc macros can still read ignored files, environment and external inputs.
This is stale-build detection, not hermetic or bit-reproducible compilation.

Manifests are capped at 1 MiB, JSON control files and captured tool output at
16 MiB. Fingerprinting has a shared per-snapshot allowance of 100,000 entries and
512 MiB; compilation retains its separate 8 MiB source allowance. Native Git
inventory output also has a 16 MiB cap. Tree hashes use the record's versioned
single-core BLAKE3 framing: sorted names, executable mode, content lengths and
raw per-file BLAKE3 digests. Each reader hashes content once, with the unchanged
16 KiB buffer. Eligible nested roots reuse those observations within the current
inventory; other roots take the independent path described above.

## Platform and validation

Linux commands are exercised. On Unix, Cargo owns a separate process group;
SIGINT/SIGTERM kill that group and reap the direct child before returning 130/143.
Run execs the verified executable, preserving its process status and signal
semantics. Trusted programs that deliberately leave the group are not contained.

**Windows project commands currently refuse at startup.** The code type-checks,
but owned Windows subprocess supervision is not implemented; this is stronger
than simply saying execution is unverified. No orphan-prevention claim is made
for Windows. The root project-source loader remains separately type-checked.

```sh
cargo test --locked --manifest-path tools/project/Cargo.toml -- --test-threads=1
cargo test --locked --manifest-path tools/project/Cargo.toml --features test-support -- --test-threads=1
cargo clippy --locked --manifest-path tools/project/Cargo.toml --all-targets --features test-support -- -D warnings
python3 tools/project/scripts/notices.py --check
```

`tests/git_runtime.rs` compiles rnx in the release profile from a Git copy of
the working tree, which takes minutes and a few gigabytes in `TMPDIR`. The tool
refuses `CARGO_*` variables, so `CARGO_BUILD_JOBS` does not limit it; a job
pool in `MAKEFLAGS` does.
`-- --skip projects_with_a_git_runtime` leaves it out.

Test-support adds pause points for publication and post-build edits; they are
absent from the ordinary executable. The assembly probe remains a test-only
adapter over private functions, not a second product CLI. Full workflow fixtures
are in rnx-bench/probes/project-workflow. No tool implementation module is public.

## Requesting adapters from a live session

A session opened through this tool retains its project association. Type
`:dep polars postgres` to request catalog adapters: the tool adds, locks,
builds or attaches, and checks actual startup before replacement, printing
nothing unless it fails (record 0070). `:depv polars postgres` is the same
preparation shown in full: the description of the change, a confirmation,
the phases and Cargo's output. In quiet mode the tool's own output and
Cargo's go to `<project>/.rnx/dep.log` — first line the reopen command for a
scratch project, then the output up to a size limit with a marker naming
what was left out, then on failure the error and the recovery commands — and
a failure prints the error, the last lines of that output and the log's
path. The log is replaced by the next preparation of the same project and is
not an input to any identity. Already-installed names are a no-op (silent
under `:dep`). Use `:dep --offline polars` to forbid source downloads. The
built-in CLI remembers a request of a new session that worked: `remembered/`
in the cache root names the entry that these declarations led to. A later
session of the same rnx, Rust and Cargo settings then passes the checks of
opening a project and starts neither a resolution nor a build. Anything else,
such as a removed entry or a changed program, takes the ordinary way. A crate
whose version the runtime's `Cargo.lock` does not fix keeps the version of the
first request. Delete the directory to resolve again (ADR 0519). This is a
restart with
binding loss, not dynamic loading; saved history is reloaded but never
replayed.

A built-in CLI session delegates to its own executable. Associated sessions use their
recorded manager. An unassociated assembled session uses `RNX_PROJECT_TOOL` when
set, otherwise the built-in CLI on PATH after a bounded capability check. Invalid
explicit overrides refuse without fallback. `RNX_DEP_RUNTIME` selects a path
runtime; it never silently replaces an associated project. A retained scratch project is created
only after consent (the request itself under `:dep`). A `:depv` replacement
prints the quoted command to reopen it; under `:dep` that command is the log's
first line. Projects and scratch consumers reuse the same shared assembly when
their native inputs match. The working directory stays the caller's directory.
On Unix, scratch preparation makes existing user-owned `rnx` and `rnx/sessions`
state directories private, reporting any permission repair (into the log under
`:dep`). This accommodates
history directories created by older runners under a permissive umask. Describe
and decline change no permissions; symlinks and directories owned by another
user still refuse. New history directories are created with mode `0700`.
A private startup probe executes builders before the replacement executes them
again. Failed preparation preserves the old session, but project edits may remain;
cleanup or exec failure after the restart announcement (printed by `:depv`
only) is terminal and is named in both modes. An older management executable
that knows no quiet mode refuses `:dep` by name and still serves `:depv`.

## Retained runtime sources

Install a complete local runtime snapshot before removing its checkout:

```sh
rnx runtime install --from /path/to/rnx
rnx runtime show
rnx runtime select FULL_INSTALLATION_ID
```

The store is `$XDG_DATA_HOME/rnx/runtimes`, or
`$HOME/.local/share/rnx/runtimes`. A symlink to the store is allowed; managed
paths below its canonical root must be private owned directories/regular files.
Installation copies tracked working-tree bytes, including both shipped adapters,
and builds an independent Git index. Dirty tracked edits are supported; untracked
non-ignored files, conflicts, symlinks and escaping Cargo paths are refused.
No source file is rewritten. Git, Rust/Cargo and native build tools remain needed
for assembly. The installed index intentionally has an unborn HEAD: `git status`
shows every file as added. No commit is needed to make it usable. Git-aware tools
can rewrite index permissions under the host umask. Same-ID reinstall and
`runtime select` repair Git-administration modes only after object integrity and
source identity validate; corrupted content still refuses. Discovery and launch
do not repair permissions. A failed repair can leave some modes tightened but
does not select an unvalidated installation.

In the built-in CLI, `:dep` defaults to the manager's recorded Git revision and does not consult
this store. Install, select and show print the exact `RNX_DEP_RUNTIME` export
needed to use an installation explicitly. Selection still serves older tools and
the compatibility entrypoint. `RNX_DEP_RUNTIME` is an absolute-path override;
an invalid override refuses rather than falling back. Project sessions always use
their declared runtime. Before consent the notice identifies the runtime and its
provenance. Preparation rechecks the selection and the installed source contents
before creating a scratch. Changing the default does not retarget an old scratch.
Discovery does not search the working directory and does not install anything.

An identical reinstall validates and reselects the existing installation without
changing its original provenance. A different snapshot remains beside earlier
ones. Selecting a default does not alter existing projects or scratch sessions.
Canonical native paths are build inputs, so installing elsewhere gives a different
assembly identity and can require a fresh build. This does not make builds hermetic.

A failed copy/index step preserves the default. If entry publication succeeds but
selection fails, the tool reports **installed but not selected**; the retained ID
can be selected later. After the selection rename, a sync failure reports that the
selection may already have changed. Entries are retained whole; removal and automatic
upgrades are not implemented. Metadata records source provenance and the installing
tool's version and digest, but launcher/runtime compatibility is not checked.

### Measured installation costs

On the 0064 Linux host, a 420-file snapshot held 6.45 MB of source plus 1.99 MB
of independent Git data. Its full installed directory occupied 11.47 MB including
filesystem allocation and directories. Fresh-store installation medians were
about 1.5 seconds in the pinned-core experiment. Compiled assemblies are separate:
the retained Polars entry occupied about 1.72 GB, and Polars plus PostgreSQL about
1.75 GB. New identities can retain additional whole entries; eviction is not yet
implemented.

Cold, offline builds with registry sources already cached took about 111–116
seconds. Ready attachment, including full artifact hashing, took about 0.30–0.33
seconds with compilation trapped. For the small `polars::lit(1).is_ok()` launch
workload, installed projects took about 29 ms with Polars and 33 ms with both
adapters, versus about 6 ms direct. The matched checkout projects were roughly
1 ms faster. These are single-host observations, and launch overhead grows with
the declared native inventory; there is no adapter-independent latency guarantee.
Default source checks and explicit `--verify` retain their existing coverage.

### Running project files

On x86-64 GNU/Linux, `rnx project build` embeds the file engine and its
launcher in the generated executable for an empty native set or a reviewed
Candle and Polars pair. Move that executable on its own. Both
`rnx project run --manifest ./rnx.toml` and the app's own `run FILE` use
the embedded engine. Existing locks retain their generated wrapper. Update
an older runtime pin, then run `rnx project lock` and `rnx project build`
with the manifest to opt into the new recipe. Until then, the manager counts launches of historical locks as `historical_lock`. A fresh lock against a runtime that predates the handoff keeps using that runtime and reports `runtime_without_handoff`. These events belong to the manager. Old executables launched directly keep their original reporting behavior.

### Building explicit engine ABI clients

On x86_64 Linux, build a release engine bundle once and choose an output directory for each launcher. The parent directories must exist. The built-in CLI also accepts `rnx project image builtin` with the same arguments as `rnx-project image builtin`.

```sh
rnx-project image engine /path/to/rnx ./engine-bundle --offline
rnx-project image builtin /path/to/rnx ./engine-bundle ./builtin-package --offline
rnx-project image project ./rnx.toml ./engine-bundle ./project-package --offline
./project-package/rnx run script.rn 'first argument'
```

The project command uses the project's lock. It supports an empty native adapter set or the reviewed Candle and Polars pair from the same runtime checkout. Projects declaring source aliases need the ordinary build route. Each package can move as a directory. Keep the launcher and its adjacent engine together. A refused file exits before its script effects run.

An unchanged build verifies the destination and reuses it. A changed build assembles a private generation beside the destination and replaces the previous one after verification. Each destination retains one generation. The explicit engine bundle can be reused for provider-only builds.
