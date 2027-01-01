# Implementation plan 0524 — Remaining file bindings for Polars and Candle

## Registration and execution

1. Capture both module registries on signed ADR 0522 and the candidate.
   Match names to the production registry. Require the 36 transitions
   below from an unsupported conversion or call form to a typed handler.
   Check the five test registrations separately. Reject other changes.
2. Test conversion plans before erasure, then seal each reader against
   the installed registry. Check a missing external descriptor, a
   substituted reader, a wrong arity and a stored function. Run direct
   calls inside a helper and closure with native code off and on.
3. Check a raised error, both inner result variants, two mutable aliases,
   a repeated child, a temporary escaping from an argument and byte
   readback. Exercise the real cast, writer, Dense and tensor paths.
   Compare failures against the forced VM and count the effect before
   each terminal failure exactly once.
4. Compare direct model execution, the model with a direct version call,
   and the model holding that function as a value. Require pre-effect
   fallback for the stored call. Retain the installed version refusal,
   source spans and effect checks.
5. Replay the Polars user guide and 3,880 generated programs on the
   baseline and candidate. Retain both streams, status and route for
   every input. Inspect all differences. No prior execution may fall
   back and no prior success may fail.
6. Check the fixed route declaration for `Executor::host_call`.
   Run the routing controls, Polars session controls, file parity, lint,
   the complete Rune suite and its exclusive contracts. Keep the
   recursive operator and formatting frames unchanged. Require both
   stack regressions to pass at their existing limits.

## Production names

| Module | Name | Argument conversions | Wrapper return |
| --- | --- | --- | --- |
| polars | `CategoricalNameSpace::to` | `W_polars_plan__dsl__cat__CategoricalNameSpace, rune::Value, bool` | `rune::runtime::VmResult<Expr>` |
| polars | `Expr::cast` | `&Expr, rune::Value` | `rune::runtime::VmResult<Expr>` |
| polars | `Expr::cast_with_options` | `&Expr, rune::Value, &W_polars_core__chunked_array__cast__CastOptions` | `rune::runtime::VmResult<Expr>` |
| polars | `Expr::strict_cast` | `&Expr, rune::Value` | `rune::runtime::VmResult<Expr>` |
| polars | `LazyCsvReader::new` | `rune::Value` | `rune::runtime::VmResult<W_polars_lazy__scan__csv__LazyCsvReader>` |
| polars | `LazyFrame::cast_all` | `&LazyFrame, rune::Value, bool` | `rune::runtime::VmResult<LazyFrame>` |
| polars | `LazyFrame::scan_parquet` | `rune::Value, &W_polars_lazy__scan__parquet__ScanArgsParquet` | `rune::runtime::VmResult<Result<LazyFrame, Error>>` |
| polars | `LazyJsonLineReader::new` | `rune::Value` | `rune::runtime::VmResult<W_polars_lazy__scan__ndjson__LazyJsonLineReader>` |
| polars | `cast` | `&Expr, rune::Value` | `rune::runtime::VmResult<Expr>` |
| polars | `CsvWriter::finish` | `&mut W_polars_io__csv__write__writer__CsvWriter_support__Sink, &mut DataFrame` | `Result<(), Error>` |
| polars | `IpcWriter::finish` | `&mut W_polars_io__ipc__write__IpcWriter_support__Sink, &mut DataFrame` | `Result<(), Error>` |
| polars | `ParquetWriter::finish` | `W_polars_io__parquet__write__writer__ParquetWriter_support__Sink, &mut DataFrame` | `Result<i64, Error>` |
| candle | `NliModel::score` | `&NliModel, rune::Value, rune::Value` | `Result<Dense, String>` |
| candle | `TextEncoder::embed` | `&TextEncoder, rune::Value` | `Result<Dense, String>` |
| candle | `similarity` | `&Dense, &Dense, rune::Value` | `Result<Dense, String>` |
| polars | `DataFrame::from_dense` | `&Dense` | `Result<DataFrame, String>` |
| candle | `Tensor::to_scalar` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::to_vec` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::to_vec0` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::to_vec1` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::to_vec2` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::to_vec3` | `&Tensor` | `Result<Value, String>` |
| candle | `Tensor::write_bytes` | `&Tensor` | `Result<Bytes, String>` |
| candle | `TextGenerator::chat` | `&TextGenerator, rune::Value, rune::Value, rune::Value` | `Result<rune::Value, String>` |
| candle | `TextGenerator::chat_many` | `&TextGenerator, rune::Value, rune::Value, rune::Value` | `Result<Vec<rune::Value>, String>` |
| polars | `Sink::bytes` | `&Sink` | `Result<rune::runtime::Bytes, Error>` |
| polars | `Expr::over_with_options` | `&Expr, Option<rune::Value>, Option<(rune::Value, rune::Value)>, &W_polars_plan__dsl__options__WindowMapping` | `Result<Expr, Error>` |
| candle | `Tensor::write_npz` | `Value, &str` | `Result<(), String>` |
| polars | `deregister_object_store_builder` | `&str` | `()` |
| polars | `fmt_group_by_column` | `&str, &W_polars_core__frame__group_by__GroupByMethod` | `String` |
| polars | `get_concurrency_limit` | `()` | `i64` |
| polars | `get_request_budget` | `()` | `i64` |
| polars | `register_polars_abort_mechanism` | `()` | `()` |
| polars | `set_callback_budget` | `i64` | `()` |
| polars | `try_raise_polars_abort` | `()` | `()` |
| polars | `version` | `()` | `String` |

The five test-only transitions are `oracle_repr`, `engine_counts`,
`set_materialize_limit`, `set_json_limit` and
`DataFrame::wide_control_vm_typed`. The control must also retain the
raw registration as a negative case.

## Replay controls

Use separate scratch directories for the two builds. In particular,
a CSV created by one program must be absent when the other starts.
Preserve every output and exit status. The reference is the ADR 0522
build with both stack fixes. The published Results change only text.

| Set | Inputs | On the engine in 0522 | On the engine here | Successful on both |
| --- | ---: | ---: | ---: | ---: |
| Guide | 198 | 160 | 180 | 182 |
| Generated and fixture programs | 3,880 | 3,771 | 3,831 | 3,807 |

Count each remaining fallback once by its first reason.

| Set | Reason | Count | Cases |
| --- | --- | ---: | --- |
| Guide | Native | 11 | Seven shared `map` names, two host callbacks and two stored functions |
| Guide | FrontendDiagnostic | 3 | g174, g175 and g178 fail on both builds |
| Guide | Condition | 2 | g148 and g191 use `if let` or `while let` with a fallible call |
| Guide | Match | 1 | g190 matches on `s.get(0)?` |
| Guide | OpaqueEntry | 1 | g181 tests a host type with `is` |
| Generated | Native | 36 | 32 callback programs and four column kernel programs, including the script case |
| Generated | FrontendDiagnostic | 13 | Source rejected by both builds |

Compare the address and thread ID fields separately from the rest
of a diagnostic. The intended spelling of a displayed object on the
engine has no leading `::`. Check this change only on the error
markers of `arrow_values-0006` and `generated_oracle-3764` and the
lazy frames of `generated_oracle-1748`. Require the other text and
the successful status to agree.

In `clone_contract-0004` the call to `polars::oracle_repr` inside
`view` at line 4, column 26 panics because blocking requires a
multithreaded runtime. Require the same panic text, empty stdout and
a caught error at that call with exit 1. The legacy process exits
101. This is the same change as the 34 caught panics in ADR 0522.

## Stack controls

Use the unoptimized `engine-dev` library configurations with serde
and native code. At the boundary of 127 binary operators the native
0522 measurement was 1,797 KiB against a limit of 1,843 KiB.
Formatting 10,000 nested lists used 63 KiB on a 64 KiB thread.
Measure both on the candidate in a separate test checkout. Keep the
unchanged limit tests in the full Rune suite.

## Results

The candidate is 48f83b0f on the plan 00bfaa37, both on ADR 0523 as
published, 12d92485. The long runs used states before it:

- 27bab422, on ADR 0522, ran the programs, the registry and the routes.
- 9ec2bc21 has the published ADR 0522 below it. Documents, the route policy
  and two routing tests differ from 27bab422. It ran the library suites,
  the parity and the stacks, and Fable and Gemini reviewed it.
- 4489bc5d has ADR 0523 below it. One test file is formatted anew.
- 48f83b0f allows the size of the route policy, which grew by 504 bytes. Two
  lines in `ci/data_consumers.json` changed. The preflight of the first
  signed commit had failed on this.

### Programs

The two sets above ran on 0522 and on the candidate. On the engine run
4,011 of the 4,078 programs, 80 more than on 0522. No program lost the
engine, and no successful run was lost. Of the 80, 76 have the output,
diagnostics and status of the VM. The other four are the three
spellings and the caught panic that are named above.

Fable computed this again from the kept output and ran 80 programs of its
own: writers used twice and after `finish`, lists that contain themselves,
results changed after the call, wrong arguments. Apart from the address of
an error object in three of them, nothing differs from the VM. Gemini read
the identity of handlers and types, the calls of plain functions and the
controls of installed providers.

### Suites

Before signing, 106 of the 123 stages of the final ran by hand.
`rune-suite` and `rune-contracts-exclusive` passed on 9ec2bc21, and so did
`file-adapter-parity` with its 162 cases, four of them new. The others
passed on ce15e8c4, which is 4489bc5d before the formatting, or on 4489bc5d
itself. Five stages for the format failed on ce15e8c4. `cargo fmt` at
the root does not reach a file that only tests of the adapters include.

With native code the stacks are those of ADR 0522: 1,797 KiB for 127 nested
operators and 63 KiB for 10,000 nested lists.

The 17 others are ten downloads, four builds of the oracles, `cross`,
the gate and the check of the commits. The last two ran on the signed
commit before the final.

### The gate and the final

The gate passed all 32 per-record rows and all 32 cumulative rows. Per
record all 32 counts equal those of ADR 0523. Every cumulative row is at
least 0.9% below its anchor.

FINAL-v1 on the signed 9d0360af is the one complete final. It passed all
123 checks in 4,490.6 s (RESULT 40372d80). It started with 227.9 GB
free by its own record and ended with 167.1 GB. The lowest was 155.6 GB,
read every 5 s. The peak of memory was 37.3 GiB.

The gate of the final (RESULT 8ad907bc) equals in all 64 rows the run by
hand on the signed commit in the final's mode (RESULT 52c0c5bd). Before
the start, that commit also passed the subjects, the preflight, the check
of the approvals and the comparison of nano's pinned files.

The user's history file is unchanged by the final: SHA-256 0f747977.

Codex wrote this record. Fable and Gemini accepted 48f83b0f. Plan and
candidate were signed as 8a6c5fb8 and 9d0360af, with the same trees.
