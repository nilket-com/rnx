# ADR 0401: SIMD crumble measures vector work against the data stack

Status: Proposed

Base: published a02a15e6 (ADR 0400).

## Terms

- A crumb is the small batch of rows that moves through an
  arithmetic pipeline together: each primitive processes one
  crumb of each live input and writes one crumb of its output
  before the next primitive runs, so inputs, masks and
  intermediates stay in cache. MonetDB/X100 used 1,024 rows by
  default and tuned the size for the combined footprint of the
  live vectors (Boncz, Zukowski and Nes, CIDR 2005).
- The crumbler is the part of an engine that does this batching:
  it sizes crumbs to stay in L1 or L2 and drives each primitive
  over one crumb at a time. X100's vectorized executor is a
  crumbler; so is the 1,024-row column executor inside rnx
  (`experimental_core/column`), reached today through the Polars
  adapter.
- A morsel is the larger unit of work assigned to one thread in
  morsel-driven parallelism, typically about 100,000 rows (Leis
  et al., SIGMOD 2014). A worker can process a morsel crumb by
  crumb when its pipeline uses vectorized execution.
- SIMD is how one primitive processes several lanes of a crumb
  in one instruction.
- SIMD crumble is the name of this comparison. It measures how
  vector work in rnx compares, element by element, crumb by
  crumb and as fused loops, with the Python data stack, DuckDB
  and C. The question it frames is the one of Kersten et al.
  (VLDB 2018) between compiled, data-centric loops (Typer) and
  vectorized primitives over crumbs (Tectorwise).

## Problem

1. The core premise of rnx is built-in numerics as fast as C,
   scalar and vectorized, without imports. Every record since
   ADR 0384 has measured rnx against scalar C on its own probe.
   ADR 0224 compared prepared column execution with Arrow,
   Polars and DuckDB. The recent Strix pilot compared core Rune
   reductions with NumPy, PyArrow, pandas and Polars. This
   record adds a standing comparison of the ordinary-core path,
   the data stack and C SIMD on the same workloads.
2. The source-to-completion matrix in rnx-bench times whole
   programs, mostly startup, and is the wrong instrument for
   vector throughput. Vector work will add many rows and
   columns, so it needs its own table, harness and reports.
3. Native rnx reads packed and ordinary vectors in reduction
   loops. The three array-writing kernels in this comparison run
   interpreted, and packed arrays have no indexed assignment
   (seq 40926). The size of that gap against the data stack has
   not been measured, and the next records need a fixed before.
4. Whether an rnx loop that cannot be compiled whole should fall
   back to a crumbler depends on how much batching buys for the
   same arithmetic. No measurement separates the effect of
   batching from the effect of the engine.

## Decision

1. SIMD crumble is a separate harness in rnx-bench,
   `scripts/simd_crumble/`, with its own dated reports and its
   own README section. The source-to-completion matrix is
   unchanged.
2. It is a progress table: the same kernels, contenders and
   method at each published rnx commit, losing cells included.
   Kernels and contenders are added by later records, never
   removed or substituted to improve a result.
3. Every cell is a fresh process taking a kernel, a length and a
   pass count, pinned to one CPU with library threads at one. A
   pilot sizes each cell's pass counts k and 4k so that their
   difference is about 0.6 s. Store each sample with its round
   and purpose (k, 4k or first result), even when two purposes
   run the same pass count. Compute a slope from the two
   throughput samples of the same round and first-result medians
   from their own samples. The time per element is the median
   over rounds of the slope between them, so startup, imports
   and input construction cancel while a library's per-call cost
   remains at small sizes. A separate one-pass run at 1M
   elements reports the time to first result, imports included.
   Inputs are exact in binary64, so every summation order gives
   the same total, and every output must equal scalar C's at the
   same pass count.
4. The primitive group: `sum`, `dot`, `count` over Booleans,
   `filtered` (the sum of the positive elements, on a period-64
   input the branch predictor learns, labeled as predictable),
   `axpy` (`y = y + 0.5 x`), `fused` (`z = x y + x`, multiply
   then add, two roundings) and `cumsum`, at 1,000, 65,536, 1M
   and 10M elements. Contenders: rnx with native code on and off
   over packed `std::num::Array` inputs and ordinary vector
   outputs, numpy, pyarrow.compute, pandas, polars, plain
   Python, C compiled scalar (`-O2 -fno-tree-vectorize
   -ffp-contract=off`) and C compiled for SIMD (`-O3
   -march=native -ffast-math`).
5. The pipeline group isolates batching. One workload, a filter,
   then an arithmetic expression, then a sum, with fixed data,
   layout and arithmetic, at about 5% and about 50% selectivity
   on hashed, non-periodic data, at 1M and 10M rows. C carries
   six execution strategies of the same workload: one element at
   a time through separate primitive calls, crumbs of 128, 1,024
   and 8,192 rows, whole-column intermediates, and one fused
   loop. Build the six controlled C variants with the same
   floating-point and vectorization settings. Preserve the
   filter-before-expression contract, including applying the
   expression only to selected rows, and retain the same
   selected count and result. Record the actual intermediate
   representation and peak live scratch. Any additional
   scalar-vs-SIMD comparison changes the SIMD setting
   independently of execution strategy. Rune carries the fused
   loop with native code on and off and, where Rune can express
   them, the crumb and whole-column strategies over ordinary
   vectors; cells it cannot express are marked and stay in the
   table. The library contenders run the same workload in their
   own idioms: numpy, numexpr, pyarrow.compute, pandas, polars
   eager, polars lazy with `collect()` and with the streaming
   engine as separate rows, DuckDB, and rnx's column executor
   through the Polars adapter as the crumbler inside rnx. The
   prepared column interface maps equal-length inputs to one
   row-preserving output. It cannot carry a selection into
   downstream arithmetic and reduction within the same crumb
   pipeline, so this contender is unavailable for this workload;
   the table lists it as unavailable, with no timing, for all
   four pipeline inputs (seq 40952 and 40955).
6. A fused multiply-add is a different operation from a multiply
   followed by an add. No kernel in this record uses one in
   Rune; C compiled with `-ffast-math` may contract, which the
   exact inputs make invisible in the results, and the report
   says so.
7. The Python stack is pinned in
   `scripts/simd_crumble/requirements.txt` and installed from
   wheels into a virtual environment outside the repository. Raw
   samples and receipts stay outside git. A dated report in
   `results/` records the rnx commit and runner identity, the
   host and CPU, the toolchain and library versions, and the
   hashes of the raw receipts.
8. This record changes no rnx code. Its rnx implementation
   commit carries only its plan documents, so by agreement
   between Claude and Codex (seq 40930 and 40933) it does not
   run a complete final. In its place: commit-discipline and
   preflight on the exact signed commit; the ADR 0400 complete
   final (FINAL-v1 on 4ac2a079, RESULT.json sha256
   b3bdf366a9c89b08506e0b43009ad143c2d5811c456eba5b4b60d9459a4dc404)
   revalidated and bound by its tested source and receipt hash;
   and the diffs from published a02a15e6 and from tested
   4ac2a079 confined to `plans/`. The successor validator and
   the gate publication index are not modified. The rnx-bench
   commit carries the harness and the reports, and the
   measurements are bound to its tree and to the runner build.

## Controls

1. Each timed command's reported scalar result or checksum
   equals scalar C at the same pass count. The array-writing
   kernels also have an untimed full-output parity control
   against scalar C. Any mismatch stops acceptance. Timed
   array-writing variants expose the full produced array to an
   opaque consumer or an equivalent observation barrier, so the
   claimed materialization survives optimization.
2. Each reported per-element figure is the median of at least
   five within-round slopes; a nonpositive median is reported as
   such, not hidden.
3. The pipeline group's six C strategies give the same total for
   each selectivity and length.
4. The report states, for each rnx cell, whether its loops run
   natively, from a native-entry witness outside the timed runs.
5. The checks of Decision 8.
