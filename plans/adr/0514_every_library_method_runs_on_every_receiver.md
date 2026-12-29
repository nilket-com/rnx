# ADR 0514: Every library method runs on every receiver

Status: Proposed

Base: main at da5ec329.

## Problem

The execution engine refuses a program when one method call in it has a
form that it does not know. The whole program then runs on the legacy
VM. On main this still happens for ordinary calls:

1. A method without a body in the engine: 24 on numbers, six on options
   and results, and most comparisons by name, such as `1.lt(2)`.
2. A script method with the name of a library method, such as `get` or
   `len`, when the type of the receiver is not proven. The choice at run
   time needs a body for every type that has the name.
3. A wrong number of arguments. The legacy VM reports it when the call
   runs. The engine refuses the program, also when the call never runs.
4. Type arguments on a method that takes none, and an argument that is
   not a function where one is expected.

While this was measured, seven faults of the engine on main were found:

- `[1] == En::B(1)` is `true`, and so is `[] == U` for a struct `U`. The
  legacy VM reports that the right side is no sequence.
- `let it = [].iter(); it.any(1)` is `false`. The legacy VM reports that
  `1` is no function.
- `any` through a variable leaves a native function in place that the
  legacy VM takes.
- `unwrap` or `expect` on an `Err` that contains itself does not end. It
  uses memory until none is left. The legacy VM reports an error after
  64 levels.
- `next()`, `iter()` or `chars()` on a function or on a type value ends
  with the internal error `store: Type`. The legacy VM names the missing
  method.
- The type of a generator, or of what `resume` returns, cannot be
  printed or compared. The program ends with an internal error.
- A file that uses host values names a missing method in the words of
  the engine and not in those of rnx. More such calls run on the engine
  now, so the difference would show more often.

## Decision

1. Every library method of every type that a value of the engine can
   have gets a body. The exceptions are named, each with its reason, in
   a test that reads the methods from the context. The test fails on a
   method without a body and on an exception that has one.
2. A call goes to the choice at run time when its receiver is not
   proven, when its number of arguments fits no proven method, or when a
   script has a method of the same name. The order is that of the legacy
   VM: the library, then the script, then the error.
3. The number of arguments is checked when the call runs. Programs with
   a wrong call that never runs now run. A script method named `extend`
   takes an iterator chain written in the call as a value. The
   library's own `extend` draws it in place, as before.
4. A receiver that is not proven has a type of the engine or of the
   program. A host value or a packed array never gets there: a program
   that passes one on, stores it or captures it is refused, and a test
   holds that for each way. So the methods of a host type refuse no
   call. On main they do: with the Polars adapter, `x.map(f)`,
   `x.get(0)` and `x.sort()` on a parameter are refused, because types
   of Polars have such methods or a comparison. A call with type
   arguments that no type accepts gives the error of a missing method.
5. The proven paths of the library stay as they are. A program that runs
   today keeps its instructions, but for Decision 6 and Control 7.
6. The seven faults are repaired. Only a vector, a tuple and the
   library's own sequences can equal a list. `any` checks and takes its
   function before the first step, as `all` and `find` do. The value of
   an `Err` is walked to the depth of the legacy VM.
7. `resize` no longer needs a proof of its fill value. Instead the
   context must have the library's own `clone` for its types.
8. Not in this record, and still refused:
   - `keys` and `values` of an object, the packed `Array` as a value,
     `HashMap`, `HashSet` and `VecDeque`;
   - library functions called by their path, and a function called by
     its name with a wrong number of arguments;
   - `split` with a function. So `split` and `split_str` are refused
     with any argument that is not proven to be text or a character,
     such as a parameter;
   - `keys`, `values` and `of_val` on a receiver that is not proven, or
     with a wrong number of arguments. The choice at run time has no
     body for them. This holds for a script method of such a name too.

## Deliberate differences

- `clamp` with a lower limit above the upper one, or with NaN as a
  limit. The legacy VM's process ends in a Rust panic. The engine
  reports an error at the call.
- The counts in the error for a wrong number of arguments of a closure
  that captures. The legacy VM counts the captures as one argument on
  both sides. The engine does not.
- A function can be used again after it was passed to a method such as
  `map`, or dropped. The legacy VM has moved it. The engine on main does
  this already.
- After `a.eq(b)` has moved a generator `b`, `a.partial_cmp(b)` says
  that the value has been moved. The legacy VM says that it expected a
  vector. Both are errors at the same place.
- Type names have no leading `::`.
- The text that a function value prints.

## Controls

1. Every method of the library on every receiver, with 19 forms of
   arguments, known and as an element of a vector: the legacy answer or
   a named difference.
2. The numbers over their edge cases, the comparisons over nested
   values, ties, NaN, depth and cycles, and `resize` with every fill.
   `parse::<T>` with a wrong number of arguments. A failed `unwrap` and
   `expect` with nested values around the limit of 64 levels.
3. Callbacks that fail, wait, take too few or too many arguments, or are
   no function.
4. The test of Decision 1.
5. A script method wins over a library method of its name, as in the
   legacy VM. The test takes the names from the library, so a later
   method is in it.
6. No program of earlier records that ran before gives another result,
   but for Decision 6.
7. Cost: `42` rises by at most 0.2%, and each loop in the cost table by
   at most 2%. There are two exceptions. `any` with a function that
   captures costs about 170 instructions more for each call of `any`,
   and none for each element. That is the price of holding the function,
   as in Decision 6. With native code off, a script method with the name
   of a library method, called through a parameter, rises from about
   1,600 instructions to about 2,250. A method of any other name costs
   2,165 there today. With native code on both cost the same.
8. All suites, all shared contracts, the gate, and one complete final.
   Before the hand-off every stage of the final runs, also those of the
   adapters, the demos and the packages.
