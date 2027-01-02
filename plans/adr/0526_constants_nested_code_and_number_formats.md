# ADR 0526: Constants, nested code and number formats run on the execution engine

Status: Proposed

Base: ADR 0525 at 0777dbac.

## Problem

A file that the execution engine refuses runs on the legacy VM. Before the
VM can go, no working file may need it. Two studies name what is left in the
language itself:

- A census of 240 programs had 24 that the engine refused and the VM ran.
  17 of them are code that nests deeply, number formats, `line!`, `file!`
  and `stringify!`, some values that `match` looks at, and the types of
  ranges as values.
- `const X = ..;` and a call of a `const fn` are evaluated while a file is
  compiled. The engine has an interpreter of its own for this, 2,300 lines
  that walk the tree of the expression. It knows 36 of the 90 kinds of
  constants that the VM can evaluate: no method call, no comparison of
  strings or lists, no `as`, `is`, `?` or slice, no loop that pushes.

## Decision

### Code, formats and source macros

1. Code in the first operand of an expression has no bound of depth: groups,
   method chains, field and index chains, binary chains and aliases. It is
   lowered in pieces, from the inside out. So generated code such as a sum
   of 10,000 terms runs. Such a run may start inside up to 95 levels.
2. Every other nesting keeps its bound of 128 levels, and the error names
   it. Brackets take no level: before, 64 steps of `x + (..)` were too many.
   Without optimization a nested method call takes up to 31 KiB of stack for
   each level, an operator 14 KiB.
3. `{:x}`, `{:X}`, `{:b}` and `{:p}` with sign, `#`, fill, alignment, width
   and zeros print as on the VM. A value of another type is an error that
   names the type and the format.
4. `line!()`, `file!()` and `stringify!(..)` are constants of the source.
5. `match`, `if let` and `while let` look at any expression, also one with
   `?`, `.await`, `return` or `break`, and at the name of a constant.
   A name that stands twice in a pattern keeps its last value, as on the
   VM: `let (a, a) = (1, 2)` makes `a` 2. Before, the engine refused it.
   That replaces the older ruling to reject the second name.
6. `x is std::ops::Range`, and the other range types, work as type values
   do.
7. A file is closed when its lifecycle fails, too.
8. A file of settings gets the same. A settings file that was refused for
   one of these forms now works.

### Constants

9. A constant is lowered as the body of a function without parameters, with
   every `const fn` that it reaches, into a program of its own. The engine
   runs that program at compile time and keeps the value. The interpreter of
   trees goes.
10. A constant that is a literal needs no program. So the format strings of
    `println!` cost what they did.
11. What a constant may hold does not change: numbers, `bool`, `char`,
    strings, byte strings, unit, lists, tuples, objects, `Option`, type
    values and orderings, up to 65,536 values and 128 levels.
12. A constant may take 10,000,000 units of work. Before it was 2,000,000
    for all constants of a program, and 1,000,000 instructions for each on
    the VM. While it is evaluated, a constant may hold 256 MiB. The values
    of all constants of a program may take 64 MiB. The VM has no such
    limits, and a file of six lines can take gigabytes there. A file over a
    limit runs on the VM until the fallback goes. The run of the program is
    not charged.
13. A call of a `const fn` in ordinary code is a value only if the program
    cannot tell it from the call. Its arguments are constant, it prints
    nothing, and its result stands alone: a number, `bool`, `char`, string,
    byte string, type, ordering or unit, or an `Option` of one. Any other
    call is an ordinary call. So two parts of a returned list can be the
    same list, and the keys of an object keep the order in which they were
    written, as for any function. The VM copies the parts and sorts the
    keys. A call can also take a local, which the VM refused with "Missing
    variable". The compiler tries a call with 20,000 units, then with
    2,000,000, and spends 40,000,000 on all calls of a program. After that
    calls are ordinary calls. Apart from time and the `capacity()` of a
    string or byte string, which no function promises, the program does the
    same.
14. An error in a constant has the place of the inner expression. The VM
    names the whole constant. If the error is in another file, it has the
    place of the call, and names the function that failed.
15. A constant that reaches a call of the host or a print is refused at
    that point, before the effect, and the file runs on the VM. One in a
    branch that the constant does not take is no reason to refuse. The
    record that removes the fallback makes constants that print or read the
    clock compile errors, and decides about functions of the host without an
    effect, such as `path::join`.
16. A `const fn` that ordinary code calls behaves like any function there.
    If it prints, it prints when it is called; the VM prints while it
    compiles. A `return` in one of its arguments leaves the function that
    contains the call; on the VM it ends the argument. So
    `println!("{}", add({ return 2; }, 3))` ends `main` with 2, where the VM
    prints 5.
17. A call in ordinary code that fails, for its number of arguments or
    inside its body, fails when it is reached, as for any function. On the
    VM it is a compile error even in code that never runs.

## Why not

- No bound of depth at all: lowering uses the stack of the compiler, and a
  program of 100,000 brackets would end the process without an error.
- A bound counted in bytes of stack: the same file would compile in one
  build and not in another.
- More cases in the interpreter of trees: each would be a second
  implementation of what the engine does.
- Every `const fn` call as an ordinary call: a loop that uses one with
  constant arguments would take longer than today.

## Limits

- A run of more than 30 first operands that starts inside more than 95 levels
  can pass the bound of Decision 2 and is refused.
- Four sizes stay refused and become errors that name the limit in the
  record that removes the fallback: nesting past the 128 levels of Decision
  2, more than 65,536 functions in a program, more than 65,536 locals in a
  function, and more than 4,096 struct and enum types. The table of types is
  searched from the start, so a larger one needs another design.
- `1 = 2` in code that is never reached is refused. The VM does not look at
  it. The record that removes the fallback makes it an error.
- A `main` that is not `pub` runs on the engine. The VM says "Missing entry".
- Closures, `async` blocks, and functions that are not `const fn` stay
  refused in constants, with the texts of before.

## Controls

1. The census: of its 240 programs the engine refuses only those of Decision
   15 and the four sizes under Limits.
2. 231 and 108 programs of values that `match` looks at, 326 of depth, and
   632 of formats and macros give the output and the status of the VM. Where
   both fail, the texts are read and each difference is named.
3. Without optimization, 127 levels of operators, calls, tuples and lists
   and 2,000 first operands fit in 90% of a stack of 2 MB. Nested method
   calls fit in the 8 MB of the main thread.
4. The routing tests, the 1,034 settings files and the library tests.
5. The instructions of a file whose `main` returns 42 do not grow, and the
   gate programs stay in their band. The cost of 50 constants is in the
   implementation plan.
6. 150 constants of the census: each that the VM runs is the same, apart
   from those of Decision 15.
7. 87 harder programs: copies, aliases, recursion, patterns, modules,
   errors, memory, endless loops. 10 programs in which a folded call and an
   ordinary call would differ: each does the same with constant and local
   arguments.
