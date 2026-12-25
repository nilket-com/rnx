# ADR 0501: The gate accepts nano's updated C library and checks where an approval comes from

Status: Proposed

Base: published cd648f60 (ADR 0500).

## Problem

1. On 2026-12-25 an unattended security update replaced nano's C
   library, 2.43-2ubuntu2.8 by 2.43-2ubuntu2.9. The gate measures only
   with the library whose digests it has in its source and its policy.
   So no commit can pass a final on nano, whatever it contains.
2. The anchor of nano is a chain of three approvals, of 0442, 0452 and
   0453. Each is found in a directory that is named by the digests of
   the library. With another library all three are looked for in the
   wrong place, so new digests alone are not enough.
3. The refresh was made inside the open record for `extend`. Its proof
   is in that record's map, and both reviewers accepted it. The final on
   the signed 38334ca7 then failed in the gate (RESULT 6a70f25d): "wrong
   approval parent".
   - An approval file counts only if a signed implementation brought it
     in. `signed_approval` in `tools/final/src/gate_inputs.rs` checks
     that, and has the plan and the subject of 0453 in its source.
   - The refresh called it for a second file, which another commit
     brings in. So it always refused.
4. Nothing showed this before the final. The check is skipped in a gate
   that is started by hand, since such a gate also measures unsigned
   candidates. The final reaches it after 23 minutes.
5. The reviewers had set the rule for this case in advance: a final that
   fails in the gate's own code is repaired by a record of its own, and
   not by a second candidate of the record that it stopped. `extend`
   follows as the next record, with the same product files.

## Decision

1. Scope. This record changes the gate and nothing else. All files are
   under `tools/` and `ci/`, and no product file is among them.
2. The library. The pins, the six offsets in the allocator's start and
   the approved capture are those of the accepted map, named by the
   SHA-256 of its `SHA256SUMS`, 8b245e8e. A live gate takes 2.9 only.
   The digests of 2.8 stay for receipts that exist.
3. The list. `tools/final/nano-runtime-approval.json` lists the updates
   of the library that were approved, and each entry is checked by one
   rule:
   - The two captures come from recipes that differ in the digests of
     the same libraries and of `tools/column/ir_accounting.py`, and
     nowhere else.
   - All 32 cases of the anchor are equal in every function.
   - The entry names both captures, the receipt, the exact recipe and
     the exact changes.
   - The three approvals before the list are checked with the policy and
     the recipe of the commit whose library they were measured with.
4. Where an approval comes from. For the list, the commit that last
   changed the file on the first-parent line must meet all of these:
   - It has an SSH signature, and the signature is good for a key that
     this host allows.
   - It is `HEAD` or an ancestor of it.
   - Its subject starts with `impl: adr N `, where N has four digits. It
     has exactly one parent, a commit with a good SSH signature whose
     subject starts with `plan: adr N `, with the same four digits.
   - The file in the worktree is the file of that commit.
   - The last entry's `before`, the commit whose library it starts from,
     is an ancestor of that plan.

   No hash and no number is in the source for it. So the next update of
   the library adds an entry, pins and offsets, and no code. The
   approval of 0453 keeps the plan and the subject that are in the
   source today.
5. When it is checked.
   - The final checks where every approval comes from before its first
     build. A failure there costs seconds.
   - The same function can be run by hand. A signed commit goes through
     it before its final is started. If it fails there, no final has run
     on that commit, and the corrected one is a new candidate.
   - In the gate stage of the final the check stays where it is.
   - A gate that is started by hand still accepts an unsigned commit,
     and its receipt then says that this check was skipped.
6. No limit, band, cap or scored function changes. The count of the
   outer reference and the 32 cases are the ones of the map.

## Controls

1. Tests that are committed with the change, in a scratch repository
   with a key made for the test:
   - A signed plan and its signed implementation pass, also with later
     commits on top that do not touch the file. When two records changed
     the file one after the other, the later one is checked.
   - Each of these is refused with its own error: an implementation
     without a signature, one signed by a key that is not allowed, a
     plan without a signature, a plan of another number, a parent that
     is no plan, two parents, a subject of another kind, a `before`
     outside the history of the plan, and a file that differs from the
     commit.
   - The refusals of the accepted map stay.
2. The proof of the library. `nano-runtime-approval.json`,
   `fixed_route_policy.json`, `ir_accounting.py` and the captures are
   the same bytes as at 5d5ec6b6, shown by hash. The other files of the
   refresh are too, but for the ones that the repair edits. The pins and
   the offsets are compared again with the files that are installed on
   nano when the candidate is made.
3. The published product goes through the gate on both sides on the
   exact candidate: 32 per-record and 32 cumulative rows pass, and every
   value equals 0500's final (c2a4b16e).
4. The final's own way. On the signed commit, before its final, the
   whole check of the anchor runs as the final runs it, with nothing
   skipped. The Results name the command, its output, and each place
   where the final takes a path of its own, with whether this run took
   it. The signed 38334ca7 fails it, and the signed commit of this
   record passes.
5. Exclusions. The exported engine, helper and installed program are
   byte-identical to those of cd648f60. `ci/hygiene.py`, the naming
   check and the preflight pass.
6. The controls of the final's tools, the guard and the static checks
   run in full. The library, the adapters and the contracts are not
   touched, and the final runs them.
7. One complete final on nano passes, the record's only final.
