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
