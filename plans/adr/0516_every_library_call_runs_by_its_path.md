# ADR 0516: Every library call runs by its path

Status: Proposed

Base: main at 17c3cb99.

## Problem

Since ADR 0514 every library method runs on every receiver when it is
called as a method. The same method called by its path is still refused,
and the whole program then runs on the legacy VM. On main:

1. Of 387 method names that give a value on the legacy VM when they are
   called by their path, such as `Option::ok_or(x, 1)`, the engine
   admits 89. The same holds for the path as a value, as in
   `v.iter().map(Option::is_some)`.
2. `keys` and `values` of an object, and `split` with a function or
   with a delimiter that is not proven to be text.
3. The functions `std::ops::{eq, partial_eq, cmp, partial_cmp}`,
   `std::cmp::{min, max}`, `std::iter::{once, empty}` and
   `is_writable`, and the type `ControlFlow`.
4. A script function called by its name with a wrong number of
   arguments. The legacy VM reports it when the call runs. The engine
   refuses the program, also when the call never runs.
5. `as` with a type that is no number, for 12 of the 37 types tried,
   and `is` with an iterator type.

While this was measured, eleven faults of the engine on main were found:

- An adapter over a generator can be drawn from its back. The program
  `g().iter().map(|x| x).rev().next()` gives the first element. The
  legacy VM fails, because a generator has no back.
- `x.and_then(f)` with an `x` of unknown type fails with a wrong
  argument count in a program that also calls `join`. The two functions
  that the compiler adds for them had the same key. Each has a name of
  its own now, so that the compiler refuses a second use.
- A moved operand of a comparison is reported as moved. The legacy VM
  looks at the types first and names the missing comparison. Of 2,112
  programs with a moved operand, 672 differ. The same holds for the
  operands of `-`, `&`, `<<`, `+=`, for `x?`, a call of a value that is
  no function, and `panic`, `print` or `String::from` of a value that
  is no text.
- A clone of a closure with captures shares the closure. After
  `let g = f.clone(); drop(f);` a call of `g` fails.
- `len` of a moved iterator that has no `len` says that it was moved.
  The legacy VM names the missing method.
- `nth` on a moved iterator of a vector names the wrong kind of access.
- `k is std::ops::generator::Iter` ends with an internal error.
- `"a" as Vec` says that the target is wrong. The legacy VM says that a
  text cannot be converted at all.
- An index into a `ControlFlow` names the wrong operation.
- `is_some`, `is_none`, `is_ok`, `is_err`, `unwrap`, `expect` and
  `unwrap_or` on a moved value of another type say that it was moved.
  The legacy VM names the missing method.
- `skip` and `take` on a moved `split` or `chars` fail at once. The
  legacy VM makes the iterator, which fails when it draws.

## Decision

1. A library function called by its path runs the body that the method
   runs. The count of the arguments is checked first and the type of the
   receiver second, both when the call runs. The path as a value has the
   same body and the same checks.
2. A path of a method that only wraps an iterator, such as
   `std::iter::Rev::map`, takes any value, as on the legacy VM. What
   the value lacks is reported when the result is drawn. `size_hint` of
   a type without one of its own looks at nothing. A method that draws,
   such as `count`, takes its own type. The operators of `i64` and
   `u64` convert an integer of the other type. A draw from the back
   of a generator fails, also below adapters.
3. The free comparisons compare two values as two elements of a list are
   compared. `eq` compares the lengths of two sequences first.
4. `keys` and `values` are iterators of their own types over the object,
   with the lease that `iter` has. `split` takes text, a character or a
   function, and looks at which one when it runs.
5. A script function called with a wrong count is called as a value. The
   arguments run, then the call fails with the counts.
6. An operation that cannot take the type of an operand names the type,
   also when the operand was moved. A clone of a closure with captures
   is a closure of its own over the same captured values.
7. `as` accepts every type as its target and fails when it runs. If the
   value is no number the error names the value, else the target.
8. The front end finds the number of a function by its hash. It searched
   the list of all functions for each one, so the time to compile grew
   with the square of their number.
9. No host value and no packed array reaches a receiver that is not
   proven. The test of ADR 0514 for this gets 25 more ways: patterns,
   generators, `await`, paths, and calls with a wrong count. It also
   shows for each way that another value takes it.
10. Not in this record, and still refused:
    - the packed `Array` and its iterator as values, and
      `std::mem::snapshot`. They need types of their own;
    - `HashMap`, `HashSet`, `VecDeque` and `std::ops::hash`, which have
      a record of their own;
    - `of_val` written as a method, as in `x.of_val()`.

## Deliberate differences

- The legacy VM does not check the count when a function calls itself,
  or one that was compiled before it. Arguments that are too many are
  dropped, one that is missing is an empty value, and `main` that calls
  itself with an argument never ends. The engine fails with the counts.
- When the receiver and an argument both have a wrong type, the engine
  names the receiver. The legacy VM names the argument.
- A budget that runs out inside a library function such as `count` gives
  the text that a loop gives, with the budget and the option to raise
  it. The legacy VM gives another text for the two cases.
- `Object::with_capacity` with a number that cannot fit counts 16 bytes
  for an entry in its error. The legacy VM counts 40.
- After `x.iter().rev().collect()`, or a `match` on `x.iter()`, the
  legacy VM can keep a lease of `x` in a register, so that a following
  `x.pop()` or `drop(x)` fails. The engine has given it back.
- An object that holds a moved value cannot be printed. The legacy VM
  prints the error in the place of the value. A list with a moved value
  fails on both.
- As decided in ADR 0344, `s += s` and `s.push_str(s)` append the text
  to itself. The legacy VM refuses to read what it writes.
- As in ADR 0514: a function that was passed or dropped can be used
  again, type names have no leading `::`, and the text of a function
  value.
- As on main: a field that a moved struct with named fields never had is
  reported as moved. The legacy VM says that the field is missing.

## Controls

1. Every method by its path, directly, as a value, in a callback, with a
   moved receiver, with a receiver of another type, and with zero to
   three arguments: the legacy answer or a named difference.
2. `collect`, `sum` and `product` with a type, by path, on every
   iterator type.
3. The free functions with 24 by 24 values. `keys`, `values` and `split`
   with every use of an iterator.
4. Script calls with a wrong count: reached, not reached, in a method,
   in a module, in a closure, and with arguments that fail or print.
5. Every operator with a moved operand on each side. Every cast.
6. The test of Decision 9.
7. No program of earlier records that ran before gives another result,
   but for Decisions 6 and 7 and a draw from the back of a generator.
8. Cost: `42` rises by at most 0.2%, and each loop in the cost table of
   ADR 0514 by at most 2%.
9. The stage `cross` of the final calls every library function with a
   value of every type at every position. It gets a value for each of
   the six types that are new here and for each iterator type. No call
   differs from the legacy VM, but for the two wordings that the stage
   already allows: the budget error, and the argument count of a
   closure with captures.
