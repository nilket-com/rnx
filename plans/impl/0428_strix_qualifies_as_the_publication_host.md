# Implementation plan 0428: Strix qualifies as the publication host

Status: Proposed

Paired ADR:
../adr/0428_strix_qualifies_as_the_publication_host.md.

1. Before designing, read:
   - `rnx-final compare-hosts` and `HOST_ROUTE_RUN_SPECIFIC` in
     `tools/final/src/compare.rs`;
   - `executed`, `discovered` and the discovery run in
     `tools/final/src/child.rs`, and the same paths in
     `tools/final/src/two_phase.rs`;
   - the library count in `tools/final/src/rune_suite.rs` and
     `optimized_core_passed` in `tools/final/src/stage.rs`;
   - the polars oracle's ordered and unordered outcomes in
     `adapters/polars/src/oracle.rs`, and the row 1917 case;
   - the refusal cases in
     `tools/final/src/file_adapter_parity.rs`;
   - `Final::normalize`, its run-token substitution and
     object-map wildcards;
   - the gate's anchor lookup, `approved_anchor`, and the
     fixed-route payload release.
   The 0427 Results list every differing field. The design is
   the implementer's, within the decisions. Add no Python file
   to rnx.
2. Reproduce each run-varying outcome directly, before changing
   it:
   - the rune library tests' log, twice;
   - the root discovery, twice;
   - the row 1917 case, until both statuses appear;
   - the 11 refusal cases, twice.
   Record the varying bytes. If a cause cannot be removed, stop
   and report before normalizing anything.
3. Fix each cause (Decision 1) with Controls 1 to 3.
4. Run one focused fixed-route capture of the candidate on each
   host with the payloads kept, and show which lines of
   `CONFIG.json` and `valgrind.log` vary (Decision 3). Then
   write the stable-content digests and contract v2 (Decision 2)
   with Control 4, and the per-host anchor binding (Decision 6)
   with Control 6.
5. Replay contract v2 on the retained 0427 pair (Control 5) and
   hand in its output and the capture pair with the candidate.
6. Follow the 0426 order: warm direct reproduction,
   `--quality-only` green, the scoped stages the change touches
   on nano, and `jupyter-kernel` on strix. Then commit the
   candidate unsigned, run the gate and corpus once on nano, and
   hand in that commit.
7. Review and signing. I run the nano reference final, then the
   strix publication final, of the same signed commit, and
   contract v2 on their receipts. If contract v2 passes, the
   docs successor runs on strix after the Results are signed,
   and `strix.sh collect` and nano's revalidation come before
   the push. Both finals use the same `--out`, so I move nano's
   reference final aside before collect mirrors strix's final to
   that path. If it fails, nano publishes and the failure goes
   to the user.
