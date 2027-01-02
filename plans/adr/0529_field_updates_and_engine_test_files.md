# ADR 0529 — Field updates beside a native operator, and the test files of the engine

Status: Proposed

Based on ADR 0528 at `3c4641733`.

## Problem

A type of Rust can bring its own `-=`, `&=`, `|=` or `^=` to a script.
Several types of Polars do. In a file that can use such a type, this
program ends before its first line:

    let o = #{n: 5};
    o.n -= 2;

It prints `error: validate code: InvalidCode` and exits with status 1.
A field of a tuple fails in the same way, and so does any object or
tuple, also one that holds only numbers. The old VM runs both. Nothing
falls back to it, since the error is not a refusal.

ADR 0522 caused it. The compiler puts a call to a small function in the
place of the operator. That function looks at the left operand and calls
the operator of Rust or the one of the engine. The check of the
finished code still wants the instruction of the engine between the
read of the field and its write.

The same check stops `p.n -= p` in any file, also without a native type.
For an object that holds a number this is an error on the VM too, but
one at that line, after everything before it has run.

A native type can also bring an operator that the compiler does not know:
`<<`, `>>`, `+=`, `*=`, `/=`, `%=`, `<<=` and `>>=`. Then the file
starts and ends with a type error at the operator, where the VM calls
the function of the type. No adapter of this repository has such a
type, but a module of a user can.

No test found any of these faults. Seven test files of Rust in
`rune/crates/rune/tests` and one in `rune/crates/rune-macros/tests` hold
tests of the public interface of the engine and of the derive macros.
Clippy compiles the files of `rune`, but no stage of the final runs any
of them. Two tests there had been wrong for some time. Beside them lie
48 scripts with 182 tests of the language itself. A test of the product
reads three of them. All of them run only in an ignored test of the
engine that compares it with the old VM, when someone starts it by hand.

## Decision

1. While a program is built, the builder keeps the numbers of the
   functions that the compiler made for an assignment operator. The
   check of a field update accepts a call in the place of the
   instruction only if the call is to one of these functions, has two
   arguments, and uses the same slots as the instruction. A call to any
   other function is still an error, and so is a jump into the group.
   The list is not a part of the finished program. The right side may be
   the object itself, as it may be for a tuple.
2. All ten binary operators and their assignments call the function of a
   native type, in the forms that ADR 0522 accepts: an assignment takes
   the type itself on the right and returns nothing. The registration of
   a module and the compiler read the same table. An operator with
   another form, `-x`, `!x` and `v[i] = x`, is refused before the file
   starts if a native type that the file can reach brings it.
3. A new stage, `rune-integration`, runs every Rust test file in
   `tests/` of `rune` and `rune-macros`. It names no file, so that a new
   one runs too. A test of the final fails if another package of the
   engine gets such files and the stage does not name the package.
4. A test of the product runs each of the 48 scripts as a file. All tests
   of a script must pass, and the script must run on the execution
   engine, without the old VM.
5. A change to a package of the engine requires the stage, as it
   requires `rune-suite`.

## Consequences

A complete final has 124 stages.

The two wrong tests expect what the engine does now. One listed programs
as outside of the engine that run on it since later records. The other
wanted the kind of error that a wrong number of arguments had before it
got a kind of its own.

## Limits

A file is refused before it starts, and runs on the old VM, in two cases
where it ran on the engine before:

- It contains `-x`, `!x` or `v[i] = x`, and a native type in reach brings
  that operator, also if the operand is a number or a vector.
- It contains one of the operators that are new in the table, and a
  native type in reach brings it in another form. With a type that has
  `+= i64`, a file is refused for `i += 1` on a counter. ADR 0522 has
  the same rule for `-=`.

Both need a call of their own before the old VM goes away. No type of an
adapter in this repository is affected.

An operator that is a call is not a part of a loop that runs as native
code. That is so since ADR 0522 and stays so here.
