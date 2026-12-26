# ADR 0505: The text functions of strings and characters run on the execution engine

Status: Proposed

Base: published 155e9c99 (ADR 0504).

## Problem

1. Eight functions of `String` are not on the engine: `to_lowercase`,
   `to_uppercase`, `trim_end`, `split_once`, `split_str`, `char_at`,
   `parse::<char>` and `String::from_str`. A program that uses one goes
   to the legacy VM. A settings file has had no legacy VM since 0504, so
   there it gives a warning and rnx starts with its default settings.
   0504 promised them for this record.
2. `contains` runs only where the compiler can see that its receiver is
   no range. `fn f(s) { s.contains("a") }` is refused, since the engine
   has no `contains` for the six ranges.
3. The same gap exists for eight functions of `char` (`is_alphabetic`,
   `is_alphanumeric`, `is_control`, `is_lowercase`, `is_numeric`,
   `is_uppercase`, `is_whitespace`, `to_digit`), for the free functions
   `i64::parse`, `u64::parse` and `f64::parse`, and for
   `String::contains`, `String::split` and `String::parse::<i64>` or
   `::<f64>` written with their path.
4. `split` with a delimiter that the compiler cannot see, such as a
   parameter, is refused too. Its cause is another one. The delimiter
   may be a function, `split` calls it only when the next piece is asked
   for, and the engine has no stored iterator that runs script code.
   Stored `map` and `filter` iterators are refused for the same reason.

## Decision

1. Scope. The eight functions of Problem 1, the eight of `char`,
   `contains` of `String` and of the six ranges, and the three free
   functions. Each runs in every form the legacy VM accepts: as a method
   on any receiver, with its path, and as a function taken as a value.
   `String::split`, `String::split_str` and `String::parse` get the path
   form as well.
2. Not in this record, each with today's refusal:
   - `split` and `split_str` with a delimiter that is not proven to be a
     string or a `char`. The record of stored iterators that run script
     code is its place, and it comes next. `split_str` is the same
     function as `split` on the legacy VM and gets the same proof here.
   - The formats `{:x}`, `{:X}` and `{:b}`, and `chars().rev()`.
   - The comparison functions called by name, such as `String::eq`.
3. Receivers. A receiver of unknown type is dispatched at run time, as
   for the other shared names. The proof in
   `execution/lower/text_methods.rs` that a receiver of `contains` is no
   range is deleted. A script's own method of one of the names, and a
   context with another provider of it, follow today's rules. A context
   where one of the providers is missing or replaced refuses its use,
   with today's text and position.
4. Meaning. The legacy VM decides the value, output, error text and
   position, except for the two points of Decision 5. In particular:
   - `to_lowercase` has the rule for a sigma at the end of a word, and a
     result may be longer than its argument (`"İ"`, `"ß"`).
   - `char_at` counts bytes. It gives `None` inside a character and at
     or after the end. Its argument is converted to `usize` first, so -1
     is an error.
   - `split_once` takes a string, a `char` or a function. An empty
     string is found at the start, and in an empty text a function is
     never called. The text is being read while the function runs, so
     the function cannot write to it. It may read it.
   - The capacity of each result, visible through `capacity()`, is the
     legacy VM's.
   - `contains` of a range compares the start first and does not look at
     the end if the start decides. It runs no script code. Its errors
     name what the comparison names today, such as "Cannot apply
     `PARTIAL_CMP` to `i64` and `String`". A range that a loop has
     started on answers by its bounds.
   - `ParseCharError` becomes a value of the engine, with the treatment
     that `ParseIntError` has. The map lists what a script can do with
     it and with both of its kinds: `{}`, `{:?}`, `type_name_of_val`,
     `Type::of_val`, `==`, `drop`, a capture, `unwrap`, a host function,
     and the result of `main`.
5. Two deliberate differences, since the legacy VM is wrong there:
   - If the function given to `split_once` fails, or returns no `bool`,
     the legacy VM goes on to call it for every later character and then
     reports the first error. So
     `"abc".split_once(|c| { println!("{c}"); panic!("x") })` prints
     three lines. The engine stops at the first error and prints one.
     The error, its text and its position are the same.
   - `'7'.to_digit(0)` and `'7'.to_digit(1)` end the whole process with
     exit 101 and a Rust panic. The engine gives an ordinary error,
     "Panicked: to_digit: invalid radix -- radix must be in the range 2
     to 36 inclusive", and exit 1. A radix over 36 has an ordinary error
     already and keeps it.
6. Limits. Every result is checked against the limits of the store
   before it is made, or while it grows if its length is not known, and
   a failure leaves the store as it was. Each function is linear in its
   text, except that the sigma rule looks around each sigma as the
   standard library does. The calls that `split_once` makes are charged
   like other calls. The map gives the work units of each function
   beside the legacy VM's.
7. Sessions and settings files get what the engine gets. No text of a
   refusal changes. A session on the engine must be able to hold a
   `ParseCharError` in a binding or refuse it as it does a
   `ParseIntError`.
8. Cost.
   - The gate, its limits and its cumulative cap do not change. The map
     names the scored bodies that change, with the reason.
   - The program `42` is counted once per side. The record stops if it
     rises by more than 0.2%. The last count is 31,483,484.
   - The loops of 0503 and a new loop each for `trim`, `replace`,
     `starts_with`, `contains` on a known string and `split(",")` are
     counted on both sides. A rise over 1% stops the record.
   - Each new function is counted at 1, 2 and 4 MiB. From 2 to 4 MiB it
     may grow by at most 2.2 times its growth from 1 to 2 MiB. Texts
     full of sigmas are counted and reported without a limit, beside the
     legacy VM.
9. If the map shows that one group of Decision 1 needs a new kind of
   value, frame or instruction beyond `ParseCharError`, the record stops
   there, and the plan is revised.

## Controls

1. Step 1 is the map, with a pilot, accepted by both reviewers before
   the candidate. It has: the providers and keys, the frozen results of
   the legacy VM, the list of changed files checked against this plan's
   exclusions, and the scored bodies.
2. Differential. The frozen set has each function with texts of ASCII,
   of characters of 2, 3 and 4 bytes, with sigmas and with characters
   that change their length, with every kind of value as receiver and as
   argument, with a moved one and one in use, with a wrong number of
   arguments, in each form, both native requests. The survey for this
   plan had 5,346 programs, without functions as values, ranges beyond
   `0..3` or `char` functions. The map adds these, and macros, constants
   and attributes around them.
3. Replay. The census of 0504 runs again as settings files. Only
   programs with a function of Decision 1 change, and each of them to
   the legacy result. The replay of the 687,095 programs of earlier
   records has no change in compiled code, apart from the programs the
   map names.
4. Dispatch. The `object_methods`, `object_order`, `object_keys` and
   `dynamic_methods` contracts run on the pilot, and all 56 shared
   contracts and then `wrong_arity` alone on the candidate. `cross` runs
   on the pilot, with a witness for the new type.
5. The suites of the library, of the roots and of the adapters run on
   the pilot and on the candidate. The library runs with the `doc`
   feature too.
6. Each departure from this plan or from one of its controls stands
   under "Departures" in the Results, also if a control was only done in
   another way.
7. One complete final, after the checks of the signed commit that 0504
   had.
