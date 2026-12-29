# ADR 0515: The check of a Git checkout takes larger batches

Status: Proposed

Base: main at 67e7b5f4 (ADR 0514).

## Problem

With everything built, a further `:dep plot` session is ready after 42 s on
a quiet machine (ADR 0513, Control 1). No compiler runs in that time.

The project tool checks the checkout that Cargo made: every tracked file
against its object, by bytes and by object name. `verify_root` does this in
batches of 64 files and starts two Git commands for each. At da5ec329 the
checkout has 8,243 files, so the batches of one check start 258 commands,
and `commands.rs` looks for the end of each one every 10 ms.

A lock does this check four times, the build of a ready entry seven times,
and `:dep` twice more, before and after the startup check. So a session
does it thirteen times.

A script on strix ran the same Git commands on a clone of da5ec329 with
that wait. A check takes 3.0 s with batches of 64 files and 1.1 s with the
limits below. Seven of the first are 21 s, and nano measured 20.5 s for the
second build. Thirteen are 39 s of the 42 s.

There is a second fault, in the way to `:dep plot`. The install command in
`README.md` and `tools/project/README.md` names revision 7ae88630 of
September. An rnx installed with it has no `:dep plot`. `README.md` says
that the revision is older, and names no other.

## Decision

1. A batch ends at 8 MiB of file content or 64 KiB of names, whichever
   comes first, and no longer at 64 files. A file above a limit is a batch
   alone. A name counts with 16 bytes more, for its end and its pointer on
   the command line. This checkout then has 15 batches in place of 129.
2. The check itself does not change. It reads the same objects and files
   and compares the same bytes, names, modes and index.
3. The number of checks does not change. Each one guards its own moment of
   a lock or a build, and leaving one out needs its own reasons.
4. Both install commands name the revision that is main before this record.
   A README cannot name its own commit. The evidence of record 0067 keeps
   the revision that it was made with.

The limit on content bounds what a check holds in memory. A batch of 64
files had no such limit of its own.

## What a check refuses

| Difference | Found by | Uses batches |
|---|---|---|
| missing file, or no regular file | the walk over the tree | no |
| changed mode | the walk over the tree | no |
| extra file that no ignore rule hides | `git ls-files --others` | no |
| staged difference | `git ls-files --stage` | no |
| missing object | `git fsck --connectivity-only` | no |
| changed bytes in the file or the object | comparison of the two | yes |
| other length of the file or the object | header of the object | yes |
| object and file changed alike | object name | yes |

Everything without batches, with HEAD, the commit and the routing of the
worktree, is complete before the first batch starts. In a batch, each file
is still compared by itself.

A file can change while it is read. `read_regular` compares the length
before and after its read, then the bytes are compared, and then
`git hash-object` reads the file again. A change that stays is refused if
it comes before the second read. Two changes were not found by that check
before and are not found now: one after both reads, and one that is taken
back between them. The two reads are further apart in a larger batch. That
leaves more time for both a change that is found and one that is taken
back. What a check shows is the same as before: each file had the right
bytes when it was read, and not that all of them had at one moment.

## Not in this record

The copy of the runtime sources in `runtime_install/git.rs` has batches of
64 files too. Its batches also write objects, so it is a case of its own.

## Controls

1. In a checkout with three batches, each of these is refused for a file in
   every batch: changed bytes, a longer file, a shorter file, a missing
   file, another mode, and an object changed like its file, which only the
   object name shows. So is an extra file. The restored checkout passes.
2. Every file is in exactly one batch, in the order of the tree, within
   both limits.
3. A second `:dep plot` session on a quiet machine, before and after.
4. The lock and the output of the project of ADR 0513, Control 2, are the
   same bytes before and after, except for the revision and what is
   derived from it.
5. The install command, copied from `README.md` and run in an empty home,
   gives an rnx whose `:dep nothing` lists `plot`.
