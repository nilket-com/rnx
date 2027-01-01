# Host registry coverage

The `host_registry` tests build serving contexts with the real module
builders. Each installed function or protocol generates a case, even if
it has no help entry. A method and its item alias count once. A protocol
without an item uses the owner's path and protocol name. The test checks
handler presence and compares names and kinds in both directions.
A negative control installs an extra function with an empty help list.

Review every change to `host_registry.tsv`. Each name needs a profile,
kind and one group in `host_groups.tsv`. Check the signature, effects,
owner and limits before choosing the group. Update its count and the
union size in the test when registrations change. Keep the two CSV
arities under one name. List fixture-only functions explicitly in the
test for their builder.

Each profile includes `rnx`. Generated Polars also includes the minimal
`polars` profile. From the checkout root, run each profile separately.

```sh
cargo test --locked -p rnx --features file-inventory-controls --lib host_registry
cargo test --locked --manifest-path adapters/polars/Cargo.toml --lib host_registry
cargo test --locked --manifest-path adapters/polars/Cargo.toml --no-default-features --lib host_registry
cargo test --locked --manifest-path adapters/candle/Cargo.toml --lib host_registry
cargo test --locked --manifest-path adapters/plot/Cargo.toml --lib host_registry
cargo test --locked --manifest-path adapters/postgres/Cargo.toml --lib host_registry
cargo test --locked --manifest-path servers/http-postgres/Cargo.toml --bin rnx-http-postgres host_registry
```

The route columns describe eligibility. Plan requires a checked plan,
Keep preserves existing checked forms, Scope requires an authorized
caller, Wait requires a driver and No defers the grant. These fixtures
confer no execution permissions. Separate controls must verify arities,
conversions, handler identity and installed provider behavior.
