# ADR 0422: The legacy file oracle moves from the product CLI into a test-owned executable

Status: Proposed

Base: published 5860be67 (ADR 0421).

## Problem

1. Tests, parity checks and the final compare the new engine
   with the old one by calling the shipped CLI with `run
   --engine=legacy` (Codex, seq 43288). The root routing and
   installed-file tests do this, as do the budget, async,
   numeric and packed controls, the shared adapter routing
   helper, the `file-adapter-parity` shell cases and `rnx-final
   stage cli`, which calls the release binary on both routes. As
   long as the oracle is a product flag, removing the flag
   removes the oracle, and the old engine cannot leave the
   product while the tests still need it.
2. Removing `--engine=legacy` from users has its own cost, which
   this record does not decide. It is the only remaining route
   for Polars and Candle programs that ADR 0421 now refuses in a
   project. A stock-image project's alias entry runs only
   through the automatic fallback. The flag's removal needs its
   own census and may need a ruling from the user, so it follows
   in a later record.

## Decision

1. A test-owned executable provides the legacy file oracle. It
   has one fixed legacy-file entry and reuses the product's
   loader, formatter, lifecycle, arguments, budget and provider
   path. It is built by the test harness and is not part of
   production packaging. Fixtures for the bare oracle and the
   matching-adapter oracles carry the stock provider
   registrations they need, including the Candle and Polars demo
   registry. The product CLI's parser gains no hidden flag or
   environment escape.
2. The explicit legacy calls of Problem 1 that serve as
   comparison oracles move to it. Explicit calls that witness
   the product's own contract stay on the real product
   executable or manager, even in a test file whose comparisons
   move: for example `tests/installed_file.rs`'s
   `legacy_explicit` route event, and explicit selection running
   when an installed-image cache is rejected. The oracle cannot
   witness launcher behavior. Live same-source comparisons stay
   live. A pinned historical runner may serve only as a labeled
   historical baseline for archived probes, never in place of
   same-source parity. The ordinary standalone and linked arms
   of `file-adapter-parity` stay beside the oracle. The routing
   benchmark's forced-legacy arm and the historical scripts are
   audited, and each is moved, kept with a reason, or retired,
   as the Results list. Tests that pass `--engine=legacy` as an
   ordinary script argument, and the `eval`, session, worker and
   notebook selectors, are not oracle calls and are unchanged.
3. Before any caller switches, a calibration shows that the
   product flag and the new oracle agree on stdout, stderr,
   status and effects for every migrated case, in both native
   modes. The cases, the compared surfaces and the comparison
   policy are frozen before it runs, and its receipt binds both
   binaries and the provider and source inputs. Deterministic
   output must match byte for byte. Fields that cannot repeat
   are declared one by one before the run, with today's
   assertion kept at its strength: for example, the stock
   routing inputs allow-23 and allow-24 check wall and monotonic
   timestamps against each invocation's own window. Budget,
   interrupt, argument and source-map controls stay live, since
   they also check the reused file entry.
4. Product behavior is unchanged: `--engine=legacy`, every
   automatic route, the paired refusal of ADR 0421 and the
   private resume receiver stay as they are. The source
   inventory tells the test oracle apart from product
   constructors; the product rows of `vm_constructors` are
   unchanged.
5. Receipts bind the oracle's build, provider inputs and
   executable digest. The complete final declares the oracle and
   builds it from a clean checkout.
6. No new engine value, payload variant, sealed entry or
   dependency in the product. The fixed-route gate keeps all 32
   plus 32 rows and their bands. No timing limit applies. One
   candidate, one scored gate, one complete final.

## Controls

1. The calibration of Decision 3, with its receipt.
2. Every migrated caller passes on the oracle, and
   `file-adapter-parity` keeps its cases and outcomes.
3. A clean production package contains no oracle fixture. The
   product CLI and manager still accept and honor
   `--engine=legacy`, with one real witness per applicable route
   of Decision 4, kept as the contract tests of Decision 2.
4. The source inventory shows the oracle as a test row and the
   product constructors unchanged.
5. The corpus in both native modes and the gate's rows are
   unchanged in outcome.
6. One complete final.
