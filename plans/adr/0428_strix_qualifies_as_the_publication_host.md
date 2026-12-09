# ADR 0428: Strix qualifies as the publication host

Status: Proposed

Base: published 6a1f62e6 (ADR 0427).

## Problem

1. ADR 0427 ran both finals of one signed candidate. The strix
   final passed in 2,164.3 s and the nano reference final in
   3,444.9 s, and every fixed-route count was exactly equal on
   the two hosts. The two-host control of Decision 8 still
   failed, so nano stayed the publication host.
2. 310 receipt fields differed after contract v1's exclusions.
   Most belong to classes that 0427 Decision 8 already lists as
   normalized but contract v1 did not cover: the pool width in
   the `cross` job count, the usable-CPU count that one polars
   oracle case reports, the `file-adapter-parity` peak RSS, the
   `cross` host-path elapsed time, each fixed-route record's raw
   `valgrind_sha256` and `config_sha256`, the
   `boundary.input_threads`, `image_boundary.input_threads` and
   `image_boundary.thread` IDs, and
   `RESULT.finalization.file_adapter_parity_sha256`. That last
   digest covers the whole stage result, including its `seconds`
   and peak RSS, so it differs whenever they do.
3. Four outcomes differed between the hosts and also between
   nano FINAL-v3 and FINAL-v4. Decision 8 requires them to be
   equal:
   - `rune-suite`'s `passed` for the rune library (2,439 on
     nano, 2,440 on strix). `executed()` in
     `tools/final/src/child.rs` sums every libtest summary in
     the log, including the summaries of about 100 subprocess
     tests. On nano, output landed inside one subprocess summary
     line, so that line was not counted. The outer library
     summary is intact in both logs: 2,340 passed and 276
     ignored.
   - A `root-tests` discovery name. The `--list` output is
     parsed from a log that also receives Cargo's "Running"
     lines, and one landed inside a name: entry 632 between the
     hosts, and entry 541 between two nano finals.
   - Polars oracle row 1917, `LazyFrame::unique` without a kept
     order. Its row order is unspecified, so the case reported
     `match` in one run and `row_order_differs` in another, and
     the tallies moved with it.
   - The `stderr_sha256` of 11 refusal cases in
     `file-adapter-parity`. Each changed between the observed
     runs, while the stock and linked sides of each case still
     agreed. They have differed in every compare since 0407.

## Decision

1. Run-varying outcomes are fixed at their source, not
   normalized:
   - Test counts come from each test binary's outer summary,
     with passed plus ignored equal to that binary's discovered
     list, as `optimized_core_passed` already does. Subprocess
     summaries and output never count. A damaged or ambiguous
     outer summary fails the stage, unless the implementation
     captures an independently framed outer result.
   - Discovery reads the list from the test binary's own
     standard output, separate from Cargo's messages.
   - Row 1917's status is a function of its inputs. The
     implementer either makes the case's order defined or gives
     unordered results one stable outcome; another run must not
     flip it.
   - The refusal stderr is the same bytes on every run. The
     implementer finds the varying bytes and removes their
     cause.
   If a cause cannot be removed, the plan comes back to me
   before anything is normalized.
2. Contract v2. A committed, versioned comparison contract
   replaces v1 in host mode, including the comparator's global
   rules:
   - Each normalized field is named by its exact receipt path
     and class: host and CPU identity, pool width and affinity,
     unit names, run-local paths and IDs, timestamps, or
     resource measurements. Array-index wildcards are allowed;
     prefix, stage-wide and object-map wildcards are not.
   - Run-token substitution applies only to tokens the contract
     lists with their source, such as the unit name or the owner
     token, in values and in object keys. Object keys that embed
     such a token are matched after that substitution. Any other
     key difference is a difference.
   - A per-record thread ID, taken from `boundary.thread` or
     `image_boundary.thread`, is a listed run token, so the
     thread count and every inner count stay exact.
   - One array entry may be selected by its exact stable case ID
     instead of its index. The polars usable-CPU case
     `polars_io__pl_async__get_concurrency_limit` normalizes
     only its `detail`, which must still be a positive integer,
     and its status must still be `match`.
   - A digest of a whole stage result is normalized only when
     `--revalidate` binds it to that file and the comparison
     checks the file field by field, as for
     `file_adapter_parity_sha256`.
   - The contract lists required fields. One missing on either
     side, or on both, fails.
   - Raw capture files are not excluded whole. From 0428 on, the
     fixed-route receipt binds a stable-content digest of each
     record's `CONFIG.json` and `valgrind.log`, with only the
     lines shown to vary masked, such as PIDs, thread IDs and
     timings. It keeps that evidence through payload release.
     Contract v2 compares the stable digests exactly, so a
     changed budget, option or Valgrind diagnostic fails. The
     raw digests are then run-local.
   Everything Decision 8 of ADR 0427 requires to be equal stays
   exact, with no tolerance. A field the contract does not name,
   a named field at another path, or a missing required field
   fails.
3. Contract v2 is first checked against the retained 0427 pair,
   in a replay mode that can never qualify a host or publish.
   Applied to nano FINAL-v4 and strix FINAL-v4, it must leave
   exactly the four run-varying groups of Problem 3, plus one
   named entry per record for the stable-content evidence the
   0427 receipts lack. Those receipts predate the fixes, so a
   smaller set means the contract hides too much, and any other
   field means it covers too little.
   The masks need evidence, because the 0427 finals released
   their vector payloads. Before implementing them, the
   implementer runs one focused fixed-route capture of the same
   candidate on each host, keeps the payloads, and shows from
   the pair which lines of `CONFIG.json` and `valgrind.log`
   vary. A live qualification gets no replay exception.
4. Two finals, under the same bend as 0427, agreed by Claude and
   Codex: one complete final of the signed candidate on each
   host. The nano final is the reference. The strix final is the
   publication final if contract v2 passes. Then the docs
   successor runs on strix, `strix.sh collect` brings the
   receipts home, and nano revalidates them before the push. If
   contract v2 fails, nano publishes and the failure goes to the
   user, with no third attempt in a new record.
5. After qualification, strix is the publication host, and later
   records run one complete final there. The nano reference
   final ends with this record. nano keeps the dev loop, signing
   and the push. A later toolchain or anchor change requalifies
   strix through ADR 0427 Decision 4.
6. Each host resolves its own anchor. Today nano's gate finds
   its anchor through the latest publication, and its recipe
   check refuses a strix capture. After a strix publication,
   nano's dev gate resolves the frozen, authenticated nano
   anchor through a committed per-host binding: the original
   publication and capture key f18f4926. It does not go through
   the latest publication's index. The current host-recipe and
   baseline bindings stay. strix resolves the approved strix
   anchor the same way.

Out of scope: the stage set, the bands, the anchor's counts, the
final's speed-ups (ADR 0429), and any stage split across hosts.
The strix final must finish under 5,100 s. The Results report
both finals' wall time, CPU time, memory peak and build bytes
against 0427's nano FINAL-v4.

## Controls

1. Counts and discovery, with committed fixture logs:
   - a corrupted subprocess summary is discarded and the intact
     outer result counts;
   - a damaged or ambiguous outer summary is rejected;
   - a route with several test binaries counts each outer
     summary against that binary's discovery;
   - a live listing whose stderr carries Cargo's "Running" lines
     while stdout carries the names yields exact names.
2. Row 1917: repeated runs of the case give one status.
3. Refusal stderr: two runs of the 11 cases give identical bytes
   on each side.
4. Contract v2 rejects:
   - a one-count difference in any fixed-route row,
     `numeric_calls`/on/1 included;
   - a field it does not name;
   - a named field at another path;
   - a run-token difference planted in a semantic field outside
     its list;
   - a required field missing on both sides;
   - a changed `CONFIG.json` option, and an added Valgrind
     diagnostic, under the stable-content digests.
5. Contract v2's replay of the 0427 pair reports exactly the
   four run-varying groups and the named missing stable-content
   entries, and refuses to qualify.
6. On nano, a gate whose baseline is a strix publication admits
   the frozen nano anchor, and refuses the strix capture, with
   the host-recipe and baseline bindings unchanged. This check
   needs no complete final.
7. The gate and corpus on the candidate pass, both finals pass,
   and contract v2 passes on their receipts.
