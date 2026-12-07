# ADR 0421: A refused project file stops with a compile error instead of running on the old engine

Status: Proposed

Base: published 7b474724 (ADR 0420).

## Problem

1. rnx still ships a second engine. Since ADR 0378 (2026-11-30)
   all 118 tracked public file entries admit on the new engine,
   byte strings, generators and async included; stock files
   outside those pinned successes can still refuse. Eight
   product sites construct the old VM (the allowlist at
   `src/routing_inventory.rs` beside `vm_constructors`), and
   they differ in kind (Codex, seq 43054). The file runner's
   `legacy_file`, sessions, config and the column engine's stock
   scalar path are fallbacks after a new-engine refusal or the
   explicit legacy flag, though sessions also run stock
   wrappers. `rnx serve`'s execution and selfcheck use the old
   VM as their only engine, and `rnx serve`'s handler check and
   the column engine's precheck use it for validation only.
2. The first real fallback edge is the paired project image. A
   generated project with the Polars and Candle adapters runs
   through `installed_pair`: when the new engine refuses a file
   before any effect, `route_event` records `legacy_refusal`,
   `continue_pair` forwards to the paired old-engine executable,
   and that executable resumes the file through the sealed
   resume entry (`src/image_file.rs`, `src/project_handoff.rs`).
   A user sees the program run either way and cannot tell which
   engine ran it.
3. The user decided on 2026-12-01 that adapter functions the new
   engine does not enroll may refuse once the fallback goes, and
   on 2026-12-07 that sunsetting the old core comes next. The
   adapters enroll only a small part of their registrations, so
   this record changes what such programs do: they stop with a
   compile-time error instead of running.
4. The first census for this cut, under the withdrawn plan
   bc8df2f7 on 03a1cbc6, found one unexpected lost success:
   `demos/01_mortgage.rn`, whose scalar `abs` and `round` were
   hidden by Candle's Tensor methods of the same names (Codex,
   seq 43115 and 43133). ADR 0420 fixed that cause. Decision 4's
   census runs again, in full, on this base.

## Decision

1. For the reviewed, current Polars and Candle installed image
   pair only, an automatic file run that the new engine refuses
   stops at that refusal. It does not start the legacy
   executable and captures no handoff, and the pair's generated
   executable refuses a sealed legacy resume before it reaches
   the legacy entry, since `main_with_project_files` accepts a
   resume ahead of the normal launch and `src/lib.rs` dispatches
   it to `legacy_file`. Other cohorts keep their routes in this
   record: bare stock files, standalone adapter CLIs,
   current-runtime generated files, an explicit
   `--engine=legacy`, Postgres and custom providers, sessions,
   config, serve, selfcheck and the column engine. The Polars
   and Candle ruling does not extend to them by implication.
2. The refusal is a compile-time diagnostic with a stable
   nonzero exit code, reported before the script is invoked and
   before any effect a script could see; reading sources and
   setting up providers still happen first. It keeps the typed
   reason and, when the refusal carries them, the source,
   revision and span; any pre-invocation refusal without a
   location, such as the frontend's source limit or the
   synthesized alias-entry refusal, reports the file and the
   reason. An unenrolled adapter call names the call. One
   explicit terminal route event replaces `legacy_refusal` on
   this path. A provider check that fails keeps its class and is
   reported in place of the ordinary refusal. Diagnostics are
   not weaker than today's for any refused form.
3. Everything that already runs on the new engine behaves
   exactly as today: output bits and text, arguments, debug
   source, native code on and off, budget, lifecycle, effects
   exactly once, and terminal runtime errors with their current
   classification. Genuine I/O, internal and runtime failures
   are not reclassified and are not retried. Provider faults
   keep their behavior.
4. A census comes first, before any product edit. It freezes an
   enumerated cohort of today's paired programs and its expected
   outcomes, then runs each twice on the same built pair,
   generated executable, inputs and flags: once normally and
   once with only a test observer or guard stopping
   continuation. The deliberate negative controls among stock
   forms are declared before the run; a stock program that
   succeeds today cannot be reclassified as a negative control
   after its refusal is seen. Outcomes are tabulated in four
   classes: unchanged, earlier failure, authorized Polars or
   Candle enrollment loss, and unexpected lost success. Any
   unexpected lost success stops the record before the edit and
   returns to the user. The census reuses the ADR 0378 trial's
   harness only where it applies, and the Results claim no more
   than this census measured.
5. Witnesses run through the actual project-manager and
   generated paired entry points in both native modes, not only
   the checked adapter harness. Positive: the enrolled model
   prefix and shape, the ADR 0383 sort-options builder, a
   module, source-map and arguments control with full bit and
   text parity and effects exactly once, and a terminal runtime
   failure with exactly one effect. Refusal: the shipped
   `model.rn` `scored.sort` call, the sales and search programs,
   representative unenrolled Polars and Candle calls and an
   unregistered method, each with its diagnostic and span, no
   output marker or file, and no continuation event or entry.
6. The explicit stock oracle stays available to tests in this
   record. `file-adapter-parity` keeps its established
   successes, fixture bits, provider inventory and
   checked-refusal comparisons, and gains the real paired
   terminal refusal where it expected a continuation. Root,
   cross and project route tests distinguish preserved outcomes,
   earlier failures that now refuse sooner, and the authorized
   lost adapter successes. The `vm_constructors` allowlist is
   unchanged in this record; the constructor removal starts with
   the next.
7. No new engine value, payload variant, sealed entry or
   dependency. The fixed-route gate keeps all 32 plus 32 rows
   and their bands; any changed pinned function is confirmed in
   writing as an exact pair before the gate is scored. No timing
   limit applies: no legacy performance row exists to drop, and
   launcher, loader and image size stay measured. One candidate,
   one scored gate, one complete final.

## Controls

1. The census of Decision 4, with its receipt, in the Results.
2. The positive and refusal witnesses of Decision 5 in both
   native modes, kept as tests.
3. A refused paired run leaves no output, no output file and no
   handoff capture, and crosses no legacy exec or resume
   boundary, counted at that boundary rather than by child
   processes, since the handoff can re-exec the same process.
   Its exit code and diagnostic match the declared ones,
   including for a refusal without a location and for a provider
   fault across the refusal edge. On the receiving end, an
   otherwise valid sealed resume planted for the reviewed pair
   is refused before the legacy entry, while the explicit
   `--engine=legacy` oracle and a retained cohort still reach
   it.
4. `file-adapter-parity` and the route tests as Decision 6
   describes.
5. The other cohorts of Decision 1 keep their routes, shown by
   one witness each.
6. The corpus in both native modes and the gate's rows are
   unchanged in outcome.
7. One complete final.
