# Implementation plan 0439: Builds without the doc feature carry no registration documentation

Status: Proposed

Paired ADR:
../adr/0439_builds_without_the_doc_feature_carry_no_registration_documentation.md.

1. Baseline. On the published base 8c6c2eac, record the
   installed rnx ELF hash, its relative relocation count and the
   census of Problem 2 by emitter, and the doc-enabled
   documentation lines and argument names of every registration
   in Rune's own modules, as the reference for Control 2.
2. Read the registration macros and every consumer of their
   documentation and argument-name fields, and list the emitters
   in scope under Decision 3 before changing code. Send the
   list.
3. The change, with the tests of Controls 2 to 4, including the
   external test crate.
4. Feasibility per Decision 5: the unscored ELF census of the
   candidate and the reading of the gate's bands. Stop and
   report at the first that fails.
5. Before hand-off run fmt, rune-clippy, the library tests for
   rune-macros, and for rune with and without `rune/doc`, the
   documentation and language-server tests, preflight on the
   signed plan with the candidate changes in the worktree, and
   the standalone xtask native suite, and verify the source
   inventory against the base. Add no Python file to rnx. Commit
   the complete candidate unsigned. Run the fixed-route gate on
   nano, then, after it passes, the corpus in both modes, and
   hand in that commit with the command and result of every
   check. A replacement unsigned candidate requires fresh
   scores.
6. Review, signing, one complete final on strix, Results.

## Results

Outcome: accepted. Without Rune's `doc` feature, the
registration macros no longer copy documentation lines or
argument-name lists into the binary. A hidden Rune macro,
`__rune_registration_strings!`, chooses by Rune's own `doc`
feature: with it, the original slice; without it, an empty
slice, before any static string table is formed.
`#[rune::function]`, including the macro-generated numeric
methods, `#[rune::macro_]` and `#[rune::attribute_macro]`,
`#[rune::module]` and the `Any` derive's struct, variant and
enum `static_docs` all expand through it. Doc-enabled builds
carry exactly what they carried before. The fixed-route gate
passed 32 of 32 per-record and 32 of 32 cumulative rows, the
corpus passed all 118 cases in each of the two native modes, and
the complete final on strix passed all 113 stages in 1,784.7 s
(FINAL-v1, RESULT `a4d312fa`, STORAGE `0921520e`); its receipts
index all 39 wait logs.

The installed rnx ELF, from the census of Control 1:

| Measure | 8c6c2eac | Candidate | Change |
|---|---:|---:|---:|
| Relative relocations | 32,072 | 26,923 | −5,149 |
| Documentation-line slots, `#[rune::function]` | 4,275 | 0 | −4,275 |
| Documentation-line slots, numeric methods through `#[rune::function]` | 511 | 0 | −511 |
| Documentation-line slots, `#[rune::macro_]` | 69 | 0 | −69 |
| `.rodata` bytes | 30,467,816 | 30,013,160 | −454,656 |
| `.data.rel.ro` bytes | 505,544 | 393,128 | −112,416 |

The 4,855 documentation-line slots account for 4,855 of the
5,149 fewer relocations. The other 294 were not attributed, and
the census claims nothing about them. Module and `Any`
documentation had no surviving slots in either binary. The
census script reads both installed ELFs and the pinned source,
compares slots by content rather than address, and lives with
its inputs' hashes in the evidence, outside the repository,
since no Python enters rnx.

The fixed-route gate, on nano: against 8c6c2eac, at both sizes,
per-record T setup fell by 61,814 instructions with native code
on (61,788 for `shared_rows`). With native code off, T dispatch
fell by 61,788. W, native-on execution and per-record growth
were unchanged. The whole columns measure the inner capture
alone; T there fell by 26 with native code on except for
`shared_rows`, and was unchanged otherwise. The cumulative
`shared_rows` native-on setup row, which stopped the Array `sum`
and `dot` candidate at +494 against an allowance of 11, now
stands at −62,020 against its anchor. Before the gate ran,
Claude and Codex read the gate's code (Decision 5): every level
axis scores a signed change against an upper limit and the
loader budget allows decreases, so no band penalizes a decrease
on its own axis, while the growth axes stay independent.

Controls:
- Control 1. Above. Feasibility passed in Decision 5's order
  before the candidate was committed: the unscored census of the
  step 4 export showed all 4,855 slots gone, and the band
  reading found no band that rejects a decrease.
- Control 2. The ordered `Docs` input of every registration in
  Rune's own modules, including blank lines, lines built with
  `concat!`, macro-generated methods and argument names, and the
  manifest of the 163 rendered documentation assets, are byte
  for byte those of 8c6c2eac in a doc-enabled build. A unit test
  in `compile/docs.rs` checks the stored blank lines, `concat!`
  lines, argument names and `Any` struct, enum and variant
  documentation with the feature on, and empty function slices
  and a zero-sized `Docs` without it.
- Control 3. `probes/registration-docs` registers a function,
  macro, attribute macro, module and `Any` struct, enum and
  variant. It checks eight unique documentation strings and one
  argument name in both binaries; all nine occur only with
  Rune's documentation enabled. It also checks five metadata
  slices directly: function documentation and arguments, and
  macro, attribute macro and module documentation. The Rune unit
  test of Control 2 checks the stored `Any` struct, enum and
  variant documentation with the feature on and a zero-sized
  `Docs` without it.
- Control 4. The same probe is a separate Cargo package with its
  own `doc` feature. Built with its feature on and Rune's off,
  and with its feature off and Rune's on, it follows Rune's
  feature both times.
- Control 5. The gate and corpus above. The Rune library tests
  passed with `workspace,fmt` and with
  `workspace,fmt,doc,languageserver`, which includes the
  existing documentation visitor and language-server tests.
  `rune-macros --lib` has no unit tests and discovered none. The
  standalone xtask native suite needed three exact count pins
  raised by one each for the new unit test, at 2,058
  execution-serde, 637 legacy and 2,360 native.
- Control 6. The final above.

The observable change is deliberate and stated in the macro:
without Rune's `doc` feature, the documentation and
argument-name fields of the hidden public registration metadata
are empty. No code in the tree reads them in such a build.
Names, hashes, signatures, deprecations, fields, types,
handlers, the order of installation, the Rust documentation
attributes, doctests, the standalone `docstring!` macro and
documentation supplied at run time through `.docs(...)` are
unchanged.

| Final | Candidate | Outcome | Seconds | Cause |
|---|---|---|---:|---|
| FINAL-v1 | aed16b2a | PASS | 1,784.7 | — |

Plan history. This number was first given to "Array sum and dot
add in a fixed chunked order", signed as f8395dda and never
published. Its prototype cleared its feasibility limits at
65,536 elements, with method-over-loop cycle ratios of 0.182 for
`sum` and 0.293 for `dot` against 0.50, but its candidate failed
the gate's cumulative setup limit for `shared_rows` with native
code on, by 483 instructions. An unscored attribution traced 29
of its 49 added relative relocations to its own documentation
lines, which the binary carried although nothing read them.
Following the user's 2026-11-19 ruling that an attributed gate
failure is fixed at its source before the original design
proceeds, Claude, Codex and Gemini agreed to stop that candidate
unchanged, with no rerun or replacement, and to fix the
mechanism first as this record. The stopped plan is kept as
refs/claude/0439-sum-dot-plan-stopped, and Array `sum` and `dot`
return as the next record on this base, with a fresh gate and a
fresh comparison.
