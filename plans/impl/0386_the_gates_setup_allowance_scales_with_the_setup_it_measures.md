# Implementation plan 0386: The gate's setup allowance scales with the setup it measures

Status: Proposed

Paired ADR:
../adr/0386_the_gates_setup_allowance_scales_with_the_setup_it_measures.md.

1. Commit the calibration's specification and the plants,
   unopened. Send their digests.
2. The scorer and policy of Decisions 1, 5 and 6, the training
   set, then the reserve and the plants, in that order.
   Controls. fmt, Clippy, the final tool's tests and preflight.
   Commit unsigned.
3. Review, signing, one complete final, Results.

## Results

The per-record native-on setup level now uses the base's own setup count
at each size. Both metrics use integer arithmetic, rounding 5 parts per
thousand down. T uses the raw setup delta and separately enforces the
loader limit. The receipt preserves each frozen allowance and verdict.
The full policy digest changes. The scoring change does not change the
measurement key. A baseline with the new policy refuses a downgrade.

### Calibration

All four layout pairs passed on published fd75cf0f. The two text-section
shuffles moved 1,174 measured engine symbols apiece. The two cold-body
changes moved 389 apiece. All W setup deltas were zero. The largest T
setup delta was eight instructions. The measured phase call counts,
conditional branch outcomes, program output, route and phase boundary
matched in each pair. The second pair of variants was withheld until
both training variants passed. These observations validate the chosen
rule on the specified perturbations. They do not estimate 0.5% from
their spread. The parked float changes supplied no calibration inputs.

On shared_rows, the matched plant ELF's W setup cap was 661 at each
size. Adding 1,322 instructions at both sizes failed both setup levels
and passed setup growth. Adding two instructions only at the larger
size passed both levels and failed the zero-instruction growth allowance.
The execution plant added 1,380 execution instructions at the larger
size against a 690-instruction allowance, and both setup levels passed.
Before scoring each case, the phase profiles showed one call per
phase and the exact expected additional work in the helper itself.
The full phase W delta agreed with the helper in each measurement.
The row tables and profile-proof digests are in
`probes/setup-scale/MEASUREMENTS.md`.

The pre-count freeze is `evidence/0386-setup-freeze`
(a1f31582f4227fd4c7c05c443c4e5cf8c67e6f90). The specification's
SHA-256 is bbdc12d50141973a9709478135355553263118f16805ede83c8af3b825993e17,
the generator's is 1b45266bb9dafebf23eb2e5e3386acb26dca6a8e56988d98f132d08f245015fa,
and the literal plant's is a96d6f8066195fd3dc19c0bddbf3ec83a8753d7787963a4c3ff6435366523870.
The first generator placed the assembly shim in a module that forbids
unsafe code. Before building or counting the plant, its definition moved
to the scratch crate root and the existing call sites imported it. The
second freeze, `evidence/0386-setup-plant-freeze`
(887eabc530cc350a2cf2fec6e98568a6b2a9e53b), fixes the generator digest
at fb73dec6b39c77871acef2aa3aa4a7e3ecc81aeedb7f56b2f29a91b79ccc841a.
The helper and specification digests match the first freeze. The five
zero-context patches in `probes/setup-scale` apply independently to
fd75cf0f with `git apply --unidiff-zero`.

From an evidence checkout of `evidence/0386-setup-driver`
(f7da8c3892a8a09df72aa21ccd7aa8e1830adcd1), run
`probes/setup-scale/replay.sh /path/to/new-output` on the specified
host with the locked toolchain, verified downloads and
`RNX_VALGRIND_ROOT` set. The runner accepts the reviewed loader cache
through `RNX_LOADER_CACHE` when the host cache differs. The command
rebuilds the base, applies each frozen perturbation in its own checkout,
then builds and measures the three same-image plants.

### Retained published gates

Rescoring the stored baseline, candidate and anchor measurements gave
the same publication verdict and the same per-row pass/fail verdicts
for all ten retained phase-era finals. They cover 0375 (b77fdfdf), the
recovery-test fix (b66b1887), 0378 (baff4cf2), 0379 (a391dff9), 0380
(e1eddaaa), 0381 (545933d8), 0382 (1361b827), 0383 (ee8da271), 0384
(4ddf70e2) and 0385 (fd75cf0f). All cumulative rows matched. Ten
individual levels in 0385 passed under its signed exception and under the
general rule despite failing the frozen check. They are both sizes of
shared_rows W and T, awfy_sieve W, vec_iter_i64 W and vec_iter_bool W.
The general rule fully accounts for that record's pass.

Earlier phase-era published finals lack retained gate inputs here. The
separately retained 0281 complete final predates phase capture. Its
whole-run verdicts reproduce from the saved profiles, but it has no
native setup counts to which the new cap can be applied.

The candidate controller's public `--revalidate` entry passed on both
0385 FINAL-v1 and SUCCESSOR-v2. Receipt revalidation uses the policy
stored in the original gate and recomputes its signed exception. The
historical comparison separately scores the original counts under the
new policy. New complete runs use the candidate policy.

During pre-sign, an unrestricted parallel controller-test run reported
a live owner in a fixture that simulates release failure. A sibling
thread can fork while the lock is open, leaving the descriptor live
until exec. Both tests that immediately recover after simulated release
failure now run their complete exercise in a single-test child process.
Twenty-four concurrent-batch invocations of the controller failure tests
passed with both recovery assertions enabled. The full tool suite passed
336 tests with two ignored.

### Process

The record was planned with provisional number 0388 while a record on
float subtraction, division, negation and comparison held 0386. That
record failed seven setup rows of the ordinary gate on its first run,
with execution, growth and the cumulative rows passing, and after one
repair still spent 96 to 1,103 instructions more in setup, in the
analysis of headers that knows more operations. It is parked and is
judged again under this rule on its own gate run. This record was ready
first and took 0386, its plan changed by the number alone. The rule of
Decision 1 was chosen by Claude before any calibration was collected,
and Codex agreed it in writing before the calibration was frozen. The
calibration was run on the measurement host while no other work ran on
it.

### Final

One complete final, FINAL-v1, ran on
e808da6735d4feb6c422d44db90d935247f5b728 and passed all 108 stages in
4,072.4 s, 144.7 s more than ADR 0385's and 1,027.6 s under the limit,
with the ordinary verdict. The product is unchanged: on every native-on
row setup and execution moved by zero instructions at both sizes, the 16
native-off rows have the base's counts, and the installed runner and the
engine image keep 31,669 and 29,829 relative relocations. All 32
per-record rows passed under both the frozen allowances and the new
caps, and all 32 cumulative rows passed. Notable stages: rune-suite took
2,149.6 s, file-adapter-parity 956.3 s, production-cli-build 653.0 s,
cross 647.8 s, adapter-clippy 482.4 s, fixed-route 275.0 s, root-tests
201.9 s and final-controls 124.3 s. The parity stage passed with 146
cases. file-adapter-parity/RESULT.json sha256
4cc70d6544848319cf47de07e5c411440177a6ab00b9ee811c891f5a45b0ca9b.
fixed-route/RESULT.json sha256
f15d2e3aee6dc7678ae08d45ab502ca38c02b87b4fba8675711d863accd6cfdc.
RESULT.json sha256:
b834636e0fe907e1a4e78846427495850d19a4c3491715f67976806ce3bd2514
