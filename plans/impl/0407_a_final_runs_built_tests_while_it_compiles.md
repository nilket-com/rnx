# Implementation plan 0407: A final runs built tests while it compiles

Status: Proposed

Paired ADR:
../adr/0407_a_final_runs_built_tests_while_it_compiles.md.

1. Baseline. Record from the 0406 final directory the per-stage
   schedule, the `rune-suite` test names per command, the anchor
   disposition and the sources of ADR Decision 9, and send them
   before any change to the final tool.
2. Feasibility. Replay the 0406 schedule, in a committed test or
   a scratch witness, with the committed admission decision. The
   replay first reproduces the 0406 lanes, admissions and
   critical path. It then splits `rune-suite` into observed or
   explicitly bounded build, listing, test, contract and lease
   phases, keeps every projected overlap inside the same
   13-token accounting, and includes sensitivity to unknown
   nested Cargo borrowing and contention. The exclusive contract
   case (95.22 s in 0406) is a global barrier, and the 705.11 s
   of contract work includes its build and that case, so not all
   of it can move under another stage. The replay keeps
   `fixed-route` alone and the cleanup tail. Its conservative
   bound decides: above 0.90 times the before, stop and report
   before the final. The replay of seq 41486 put it at 0.873
   times for the lanes of Decision 4 without the engine image,
   which moving the engine image made worse. If the observations
   cannot support the bound, report feasibility as unproved, not
   as a pass.
3. The change and its controls. Before hand-off run fmt, Clippy
   of the changed crates, the final tool's tests, the budget
   tool's tests if it changed, preflight, and a `rune-suite`
   stage run on a host with no timed work whose test names per
   command equal the 0406 lists. Run the real `final-controls`
   entry in a final's environment and jobserver. Add no Python
   file. Commit the complete candidate unsigned and hand in that
   commit. A replacement candidate repeats these checks.
4. Before the final, update the replay of step 2 with what
   FINAL-v1 observed: the phases of `rune-suite`, the release of
   the root debug lane at 655.7 s, and the alone tail of the
   exclusive contract case (100.5 s) before `fixed-route`. Do
   not subtract the 643 s exclusive wait from the predicted wall
   time. Model 14 tokens with the debug build first, show its
   sensitivity to nested Cargo borrowing around the FINAL-v1
   fit, and report the conservative bound. Stop and report
   before launch if it is above 0.90 times the before. The
   amendment adds no complete final of its own.
5. Review, signing, one complete final, Results.
