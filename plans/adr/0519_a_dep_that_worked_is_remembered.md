# ADR 0519: A `:dep` that worked is remembered

Status: Proposed

Base: ADR 0518 at 5311f577.

## Problem

A later `:dep plot` session on a quiet nano is ready after about 14 s
(ADR 0515), with nothing to compile. Each session makes a new scratch
project, resolves Cargo's graph again and checks the whole Git checkout
thirteen times, to reach a program that is already built. The user wants to
pay that once, and again only when something changed, such as rnx or Rust.

## Decision

1. When a `:dep` of a new scratch project has passed its last check, the
   tool writes a record, `remembered/<name>.json` in the cache root. The
   name is the hash of the declarations, which hold the Git revision of the
   runtime and of each adapter. The content is a format number and the key
   of the cache entry that they led to.
2. The record copies nothing. The entry holds the identity in `ready.json`,
   Cargo's lock in `assembly/`, and the program. `cache_entry::published`
   reads the first two and accepts them only if the identity has the key of
   the record and the lock has the hash in the identity.
3. A later new scratch project with the same declarations gets its lock from
   there. Only its own sources and its source map are made new. Before
   anything is written, the tool checks:
   - what `rnx project session` checks, with the same `git_verify_inputs`
     and `cache_entry::ready`: the declarations, the wrapper, the settings,
     variables and configuration files of Cargo and rustup, the toolchain
     files above the project, and that the checkouts are in their places;
   - that `rustc -Vv` and `cargo -V` are those of the identity;
   - the hash of the program, once.

   Then it publishes the lock, Cargo's lock and the receipt. The startup
   check follows as before, and the second look at the lock after it.
4. A refusal up to there, before the startup check, is a miss. What was
   published is removed again, a line `not remembered:` with the reason goes
   to the output, which `:dep` keeps in its log, and the request takes the
   way of today. If it works, it replaces the record. A refusal of the
   startup check or after it ends the request, as today: the other way would
   reach the same program. The record stays.
5. A record that cannot be written is no failure of the request.
6. `cache list` knows the directory. `cache remove` leaves the record of a
   removed entry: it is some hundred bytes, the next request misses, and it
   is replaced then.
7. The revision in the install commands of `README.md` becomes 5311f577,
   which has the fast check of ADR 0515 and the charts of ADR 0518.

## Why this is safe

The sources were checked in full when the program was built. A remembered
session checks at least what opening a project checks, which already starts
such a program without reading its Git sources again. The hash of the
program is new work compared with that. The declarations are compared twice:
by the name of the record, and by the wrapper in the identity.

Who can write the record can also write `ready.json` and the program beside
it. Both must be private files of the user, as now.

## Limits

- Only a new scratch project, and only an rnx with a Git revision. `:dep` in
  an open project locks and builds as today, also in a scratch project that
  a `:dep` made. So does `RNX_DEP_RUNTIME`.
- A crate that the runtime's `Cargo.lock` does not fix keeps the version of
  the first request until a miss. Today a later session can get a newer one.
- A changed file in Cargo's checkout is found by the full check of today and
  not by this one. The program does not come from the changed file.
- Cargo removes a checkout that it has not used for a month. A remembered
  session starts no Cargo command that counts as a use. The next request is
  then a miss, which makes the checkout again from Cargo's database, checks
  it in full, and compiles nothing.
- `rnx project lock`, `build` and `--verify` do not read the record.

## Controls

1. Three later `:dep plot` sessions each on the quiet nano, before and
   after. The aim is under 1 s.
2. A second request starts no Git, and of Cargo and rustc only the two
   version calls. It gives the same program, the same Cargo lock and, but
   for the sources of the project, the same lock as the first.
3. `rnx project run --verify` works in both scratch projects.
4. A record that is cut short, and one of an entry that is not there, are
   misses. The request works and the record is as before.
5. Another compiler version is a miss.
6. A program that was changed and kept its size and time is not started.
7. The output of the project of ADR 0513, Control 2, is the same bytes from
   a first and from a remembered session.
