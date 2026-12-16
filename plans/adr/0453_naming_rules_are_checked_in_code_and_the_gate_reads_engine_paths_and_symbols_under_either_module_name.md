# ADR 0453: Naming rules are checked in code, and the gate reads engine paths and symbols under either module name

Status: Proposed

Base: published 4971151f (ADR 0452).

## Problem

1. False names. Three Rune modules carry a status word that is
   no longer true:
   - `rune::experimental_core` is the execution engine, and every
     `rnx run` tries it first;
   - the `experimental_native` directory is the engine's native
     backend;
   - the single file `experimental_column_primitives.rs` holds
     precompiled column kernels.

   Codex's inventory counts 506 files and 1,538 lines naming the
   first, 69 and 130 the second, and 14 and 18 the third. 821
   tracked paths sit under the two directories and the file
   (746, 74, 1).
2. Two words for one thing, and one word for two.
   - The root STYLE.md calls the old interpreter the "stock VM".
     `rune/STYLE.md` calls it the "legacy VM" and bans "stock VM",
     and the code and CLI say `legacy` (`--engine=legacy`,
     `EngineChoice::Legacy`).
   - "stock" also names the rnx executable without extensions:
     the `stock-management` feature, `engine/image/src/stock.rs`
     and `rnx_engine_stock_*`.
   - Section 4 of both files still gives `plan: rnx NNNN` and
     `CNN oracle:` subjects, which `ci/commit_subjects.py` no
     longer accepts.
3. Layers. Rune has three layers, not two.
   - The engine shares the compiler front end ("The ordinary
     Rune compiler front end resolves and checks the sources",
     `frontend.rs:3`).
   - It shares the runtime's value, host-function and error
     types. `git grep -h 'crate::runtime'` finds 698 matching
     lines in `rune/crates/rune/src/experimental_core`. 157 lines
     remain after excluding files under `tests/` and files named
     `*tests.rs`; that filter leaves in `cfg(test)` modules inside
     other files.
   - Its direct uses of VM execution are few. `UnitBuilder` is
     metadata scratch (`frontend.rs:1294`), and
     `error_class.rs:101` reads the VM's last instruction to
     classify a VM error.
   - The shared error types still carry VM state.
     `VmErrorLocation` keeps the unit, the instruction pointer and
     the frames (`runtime/vm_error.rs:407`).

   The user ruled on 2026-12-16 that the legacy/experimental
   split is transient and `legacy` is the VM's one name. Shared
   code must not be named for either side of a split that will go
   away.
4. Readers keyed by path. The rename moves files that other files
   name:
   - `tools/identity/inputs.tsv` lists 193 rows under the three
     (159, 33, 1);
   - `tools/column/fixed_route_policy.json` holds 40 inventory
     selectors and 25 source transitions keyed by file path. The
     gate stops on an inventory change (`fixed_route.rs:444-488`).
   - `i64_compare_identity.py:123-150` and
     `masked_float_identity.py:103-122` match source and panic
     locations;
   - 47 JSON files carry 2,466 matching lines. Some are active
     selectors and some are frozen records, for example the
     column pin files.

   Frozen TSV and stdout fixtures name the paths too: for example,
   `experimental_core/tests/gap_corpus.tsv` has 5 matching lines.
5. Readers keyed by symbol. 63 code files under `tools/`, `ci/`
   and `rune/tools/` name the modules, counted by
   `git grep -l -E 'experimental_(core|native|column_primitives)'
   -- tools ci rune/tools ':!*.json' ':!*.tsv' ':!*.md'
   ':!*.stdout' ':!rune/tools/xtask/corpus'`. They include:
   - the gate's symbol readers, which find measured functions by
     their `rune::experimental_core::` path, for example
     `tools/column/cli_symbols.py:36-68`,
     `fixed_route_vectors.py:200-204`, `old_path.py:52,119` and
     `tools/final/src/fixed_route_phases.rs:205`;
   - the instance, identity and shape scripts;
   - the callgrind measurement scripts;
   - `rune/tools/xtask/src/layout.gdb:5-6` and `native_layout.rs`;
   - the Miri and control scripts;
   - the guard's source paths;
   - the final's test selectors (`tools/final/src/contracts.rs:702,756`).

   A missed match drops measured work. The gate scripts are in the
   fixed-route recipe digest (`fixed_route_stage.rs:20-28,
   283-292`). The anchor check requires the approved nano capture's
   recipe to equal the candidate's, and binds nano to ADR 0452's
   `nm`-only slot (`strix_anchor.rs:138-183`,
   `fixed_route.rs:728-763`). So any change to those scripts needs
   its own anchor capture.

   A record that moved the modules and taught the tools the new
   path together would change the recipe and every symbol in one
   comparison. The gate could not attribute a difference to
   either.
6. Rules live in prose. Nothing stops a new `fresh_`, `_v2` or
   `experimental_` name. `tools/python-files.txt` may only shrink
   (`ci/preflight.py:69`), so a new check cannot be a new Python
   file.
7. Hosts. Builds, the gate, the corpus and the complete final run
   on nano. No product source changes, so this record takes no
   timing.

## Decision

1. Vocabulary. Section 2 of both STYLE.md and `rune/STYLE.md`
   names the layers, one term each:
   - **compile**: the front end that parses, resolves and checks;
   - **runtime**: value, host-function and error types both
     engines use;
   - **execution engine**: admission, refusal, the heap and the
     executor;
   - **native backend**: not "native" alone, which Rune uses for
     Rust host functions (42 mentions, for example
     `module/module.rs:49`);
   - **column primitives**: precompiled column kernels;
   - **legacy VM**: the bytecode interpreter and its fallback
     routes, scheduled for retirement;
   - **built-in CLI**: the rnx executable without extensions.

   Shared runtime code is never called legacy. VM-bound code keeps
   its names, including its `stock` spellings, until it retires.
   Module paths in both files name the code as it is at each
   commit.

   Section 4 states what `ci/commit_subjects.py` enforces: `plan:
   adr NNNN` and `impl: adr NNNN` with a paired number, and `fix:`
   between closed records. Repeating the plan's title in the impl
   subject is a style rule.
2. Names, decided here and applied by the next record:
   - `rune::experimental_core` becomes `rune::execution`: public,
     still documented unstable;
   - `experimental_native` becomes `native_backend`;
   - `experimental_column_primitives` becomes `column_primitives`.

   No crate-root binding uses these names today. Nested
   `execution` modules exist in rnx (`config`, `format`,
   `runner`), so callers use qualified paths. The move rewrites
   visibility rooted at `crate::experimental_core` (6 files,
   including one nested test scope in
   `tests/gap_hunt/d1b_diagnostics.rs:111`) and at
   `crate::experimental_native` (16 files).

   No alias. An alias-only pass would keep the defining symbols
   stable, but it defers the move, which still needs every reader
   made ready, and meanwhile leaves two import paths the naming
   check would have to excuse. Downstream repositories update
   their imports at their next pin bump, after the move.
3. Naming check in code. A Rust pass in `ci/execute_guard` (`syn`
   is already a dependency) runs in the preflight before product
   builds.
   - It splits names into components (snake, kebab, Camel,
     acronym and digit boundaries, raw prefixes) and rejects these
     components in new first-party names: experimental, fresh,
     new, old, stock, legacy, compat, shim, temporary, temp, tmp,
     and version suffixes used as generation labels.
   - Rust: declarations, fields, variants, parameters, bindings,
     and module and path segments. The covered string literals
     are CLI options (a literal starting with `--` and a letter);
     environment names (a literal starting with `RNX_` or
     `RUNE_`, or the argument of `env::var`, `env::var_os`,
     `Command::env`, `env!` or `option_env!`); and `export_name`
     and `link_name` values. Other string contents, comments and
     prose are not read.
   - Python, shell, C headers and Cargo manifests are read for
     declared names only: functions, classes, module-level names,
     exported variables, macros, features, targets and file paths.
     The design note gives the extraction rule for each, with
     tests.
   - Exceptions are committed entries naming path, owner, spelling
     and reason, for: conventional constructors (`new`,
     `new_with_*`); a before/after pair of two real states;
     storage with a temporary lifetime; persisted format and ABI
     versions; upstream and generated APIs; and `legacy` only
     under owners listed as VM-bound.
   - Existing occurrences are a committed baseline that may only
     fall. Each occurrence is keyed by exact spelling, component,
     file, owner and kind.
   - Keys in an unmoved file are compared directly.
   - The move rule is one-to-one and covers only carry across
     paths. An occurrence carries over only into the file Git
     pairs with its old file as a rename, rewritten files
     included, and each old occurrence covers at most one new
     one. Everything else is new, so debt never transfers.
   - The check pins Git's rename-detection settings so the result
     is reproducible.
4. Path readers. Every reader of a source path under the two
   directories and the one file is classified before edits, and
   the classification goes in the Results.
   - Live inputs are edited in place by the move: identity rows,
     data-consumer keys, test selectors and source includes.
   - Baseline readers resolve per revision and per namespace,
     repo-relative or Rune-relative. These are the fixed-route
     selectors and transitions (read by `fixed_route.rs` and
     `gate_inputs.rs`), measurement pins, and the source and panic
     location matchers. They use one committed map of two
     directory prefixes and one exact file. They keep raw names,
     and they reject missing, mixed or ambiguous trees. A valid
     old key is told apart from a stale live path.
   - The 40 canonical selectors and the historical transitions
     stay unchanged; translation happens at lookup only.
   - Frozen records, JSON, TSV and stdout alike, stay
     byte-identical, listed in a machine-readable hash manifest
     the Results cite. Their readers translate and never rewrite
     them.
5. Symbol roles. All 63 readers are inventoried and classified
   before edits. Each one is either taught both roots or marked
   as a live input that the move edits, with the reason.
   - Each role resolves to exactly one symbol per binary: the
     entry and the seven closure specializations, including
     nested type paths.
   - Sets and workload predicates keep their multiplicity,
     coverage and nonzero rules: `reuse_instances` counts
     families, and `ir_pool` sums costs.
   - Raw `nm` names and addresses are kept, and only comparison
     keys are translated.
   - Mixed roots and collisions are rejected before merging, and
     each binary's root is bound to its source revision.
   - Python files are edited in place; none is added.
6. Rehearsal, in an isolated, unscored pair harness. A scratch
   commit on the candidate moves the live inputs mechanically
   (`git mv` plus the path rewrite). It never rewrites frozen
   bytes, never enters production evidence or caches, and is
   never published.

   The ordinary gate cannot run these pairs. It derives its
   baseline from ancestry (`selection.rs:172-226`) and skips
   `executor_identity` on a pair with one source commit
   (`fixed_route_stage.rs:842`). So the harness runs the readers
   explicitly.
   - The full applicable reader suite runs on three pairs:
     published/candidate, candidate/rehearsal and
     rehearsal/rehearsal.
   - The approved anchor, ADR 0238's 48fe3b15, runs against the
     rehearsal for the fixed-route contract only. It predates
     the count and fill kernels that `simd_shape.py` needs on
     both sides (`simd_shape.py:186-196`), and today's exact test
     selectors cannot be assumed on the archive.
   - Before any edit, the design note freezes a matrix of readers
     against artifacts and roles. Each cell is either required or
     not applicable, with a reason. An exclusion is never
     inferred from a failed discovery, and every required role
     and exact selector must resolve.

   The harness builds the moved artifacts, including the test
   binaries that the DWARF and selector checks read. It requires
   nonzero exact selector discovery, and it keeps each command
   with the hashes of its outputs. Per-function tables are
   compared by role.
7. Anchor recapture. No product source changes; the recipe digest
   changes because the tools change. This follows ADR 0452's
   tool-only recapture, without moving the anchor revision.
   - Nano captures the same approved archived anchor bytes, with
     the same launch, into a new immutable tool-recipe slot keyed
     by the new measurement inputs, including the directory map.
   - Old tools and new tools must give identical results on the
     same artifacts for every role: all 32 cases, witnesses,
     phase counts and function tables.
   - A signed approval binds the predecessor slot, the changed
     tooling digests, the capture key and the receipt hash. Prior
     slots and the policy are kept, and stale approvals are
     rejected.
   - The candidate is then scored against its base and the anchor
     under the new recipe with the ordinary bands. Strix is
     untouched and is unqualified for this recipe until it is
     separately recaptured.
8. Hosts. Nano builds, gates and runs one complete final, the
   record's only final. The docs successor runs before
   publication.
9. Following records, in order, numbered when planned:
   1. the move with the names of decision 2, migrating every
      caller and live input;
   2. test helpers, files named after records, and `catalogue`
      to `catalog`;
   3. the built-in CLI's `stock` names as a public transition;
   4. legacy VM retirement.

   Retirement's acceptance is a build with no VM that keeps
   Rune's language and host contracts. That includes:
   - a permanent owner for column entry and arity validation,
     which `src/column/prepare.rs:91-106` performs today by
     starting a VM;
   - owners and names for the shared error semantics that
     `VmError` and `VmErrorKind` carry today, not necessarily the
     whole VM-specific enum. The engine names them on 115 lines
     outside `tests/` and `*tests.rs` files.

## Controls

1. Rejected names. Each of these fails the check:
   - `LegacyReader` outside a VM-bound owner;
   - `fresh_audit_copy`, `runStock`, `engine_v2`,
     `--experimental-mode`, `RNX_NEW_ENGINE`;
   - `temporary_dir` with no exception;
   - a deletion in one file paired with an addition in another;
   - an occurrence moved into a file Git does not pair as a
     rename;
   - two new occurrences covered by one old one.
2. Accepted names. Each of these passes the check: `new`,
   `new_from_index` (upstream), a documented v2 format decoder,
   `refresh_census`, `Temporary` owning cleanup (through its
   exception), Cargo's `fresh` field, `legacy` inside a VM-bound
   owner, a file renamed by Git with its names unchanged, and
   comments or data quoting a banned word.
3. Exceptions. A missing, stale or directory-wide exception entry
   is an error.
4. Baseline. The committed counts equal a recount at the
   candidate, and the published tree passes.
5. Symbols. The Results give all 63 readers with their classes
   and the frozen matrix.
   - published/candidate resolves the same roles and counts as
     the published tools on the same binaries.
   - Every required cell of the matrix resolves its roles and
     exact selectors, with nonzero discovery.
   - Each planted fault stops with a named error: a missing role,
     an ambiguous role, mixed roots, and a collision.
6. Paths. Selectors and transitions resolve in every cell the
   matrix requires.
   - Each planted fault stops with a named error: a stale live
     path, a path under both names, and a path under neither.
   - Every frozen record matches its hash manifest.
7. Subjects. `ci/commit_subjects.py` passes on the candidate, and
   section 4 of both STYLE files states its rules.
8. Gate.
   - The recapture shows identical old-tool and new-tool results
     on all 32 cases.
   - Per-record rows show the candidate equal to its base, since
     no product source changes.
   - Cumulative rows pass the ordinary bands against the
     recaptured anchor.
9. Final. One complete final on nano passes. The docs successor
   runs on the signed Results before the push.
