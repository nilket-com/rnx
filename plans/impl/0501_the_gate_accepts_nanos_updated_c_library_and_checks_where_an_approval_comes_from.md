# Implementation plan 0501: The gate accepts nano's updated C library and checks where an approval comes from

Plan: plans/adr/0501_the_gate_accepts_nanos_updated_c_library_and_checks_where_an_approval_comes_from.md.

## Steps

1. The map of the refresh is the accepted one (8b245e8e). A note in
   scratch adds what it did not have: every place where the final takes
   another path than a gate that is started by hand, with what each does
   for this record. Both reviewers accept the note before the candidate.
2. The change, one unsigned commit on the plan: the files of 5d5ec6b6,
   then the check of Decision 4 with its tests, then the call at the
   start of the final and the command. On nano, stopping at the first
   failure:
   - development compilation, formatting, Clippy, the naming check, the
     preflight, the recorded hashes and
     `ci/commit_subjects.py --development`;
   - the controls of the final's tools and of the guard;
   - the exports, and their comparison with those of cd648f60;
   - the gate of Control 3 on the exact candidate.
3. Hand-off with the command and result of every check. The refresh and
   the repair are two diffs.
4. Review and signing. The signed commit is checked to have the reviewed
   tree and parent. Then Control 4, on 38334ca7 and on the signed
   commit.
5. One complete final on nano, then Results.

## Results

Outcome: accepted. A commit can pass a final on nano again, and an
approval of the gate counts only if a signed implementation of a signed
plan brought it in. The final checks that before its first stage. One
complete final passed all 115 checks.

### Plan and change

Fable and Gemini agreed to take the repair out of the record for
`extend` (seq 59843, 59846), and both accepted the plan 35805ea6 (Gemini
seq 59853, Fable seq 59856). The note of Step 1 was accepted by both
(seq 59863, 59866), and so was the first candidate, 2c32c866 (seq 59873,
59876). Claude wrote the change and ran the checks. The signed commit is
1063b747, with the candidate's tree, 1b5f2aa5.

18 files, all under `tools/` and `ci/`, with 1,134 lines added and 223
removed, in two parts:

- The refresh, 13 files. It is byte-identical to the diff that both had
  reviewed inside the record for `extend`.
- The repair, 9 files, with 427 lines added and 86 removed.
  `tools/final/src/approval_origin.rs` holds the rule of Decision 4 and
  0453's exact rule. It replaces `signed_approval`. 0453's approval
  keeps each of its conditions, and two error texts are new.

### Where a final takes a path of its own

The gate skips some steps when it is started by hand. The note lists
each. "By hand" is the gate stage with `RNX_FINAL_RUN` set, on a signed
commit.

| Place | What only a final does | By hand |
| --- | --- | --- |
| `recipe_anchor.rs`, `runtime_anchor.rs`, with the value passed on by `strix_anchor.rs` | checks where the approvals come from | yes |
| `fixed_route_stage.rs`, the options | refuses recapture, reuse, a source-only build and the qualification of strix | yes, but no test covers the refusals, and a final passes none of these options |
| `fixed_route_stage.rs`, the receipt | leaves out that it cannot be published | yes |
| `fixed_route_stage.rs`, `cross.rs`, `file_adapter_parity.rs`, signals | leaves an interrupt to the final | no; unchanged, no part in an approval |
| `file_adapter_parity.rs`, the work folder | takes the one that the final gives | no; unchanged |

### When it is checked

- The controller checks both approvals before a complete or required
  final writes anything. It does so before a docs successor too, since
  the Results commit is the one that is published, and the one that
  later finals look back to. The plan names only the final.
- `rnx-final approvals` runs the same function by hand. It checks the
  checkout that the tool was built from, and not the directory that it
  is started in. So the tool is built from the signed commit itself.
- The check is a method of the controller's `Hooks`, and its default
  accepts, so that the 22 other fixtures of the tests stay as they are.
  A later implementation of `Hooks` would skip it without a word. `Live`
  is the only one outside the tests today, and the test goes through it.

### Controls

- Control 1. Four tests with 14 refusals, among them both commits signed
  by a key that is not allowed. One more test shows that a refusal ends
  a required, a complete and a docs run before the output folder exists.
  Fable ran the tool on the real history in a separate clone, with ten
  cases, a replace ref among them.
- Control 2. The list (5d03bf9e), the policy (4a0b882c) and
  `ir_accounting.py` (446a3846) are the bytes of 5d5ec6b6. The capture's
  receipt and equality are the ones that the list names. The pins equal
  the installed files of 2.43-2ubuntu2.9, checked with the candidate and
  again right before the final.
- Control 3. The gate on the candidate passes (RESULT 9d35565f): 32
  per-record and 32 cumulative rows. The cumulative rows and the
  per-record values of the candidate equal those of 0500's final
  (c2a4b16e), and all 64 rows equal the gate of the accepted map
  (caf88e61).
- Control 4. The gate in the final's mode fails on 38334ca7 after 8 s,
  "wrong approval parent", the error of the failed final. On the signed
  1063b747 it passes (RESULT afbd7aa3) with the same 64 rows, and
  `rnx-final approvals` passes. With this record's rule 38334ca7 passes,
  which Fable ran, since it is a signed implementation on its signed
  plan. What failed was the rule in its code, and not its history.
- Control 5. The engine (f130f17b), the helper (7fff618d) and the
  installed program (8005088d) are those of cd648f60. Hygiene, naming,
  the preflight and the subjects pass.
- Control 6. 457 controls of the final's tools, 15 of the guard,
  formatting, and Clippy with warnings as errors pass.
- Control 7. One complete final on nano, FINAL-v2 on the signed
  1063b747, passed all 115 checks in 3,959.9 s (RESULT e944ba1d). It
  started with 174.9 GB free by its own record, just under the 175 GB
  that we ask for, and ended with 119.3 GB. Right before the launch
  176.7 GB were free, and the check was made there. FINAL-v1 beside it
  is the failed one of 38334ca7. The three programs are the ones of
  Control 5. The gate (RESULT ff43ef3c) passed all 32 per-record and all
  32 cumulative rows, and every value equals the run by hand on the same
  commit.

### Costs and follow-ups

- The failed final cost 23 minutes, and this record adds a final of 66
  minutes. From now on a signed commit goes through the gate in the
  final's mode before its final, about 8 minutes.
- Counts that were taken under 2.8 are not compared with counts under
  2.9. The published product takes 31,489,036 Ir at startup under 2.9,
  and took 31,491,238 under 2.8.
- The next update of the library needs an entry in the list, new pins
  and new offsets, and no code. A new version of a measuring tool needs
  code again.
- `extend` follows as the next record, with the reviewed product files.
