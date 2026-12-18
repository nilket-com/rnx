//! Declared Cargo producers for the test-owned file comparators.
use crate::catalog::{Command, Stage, cargo_arg};

pub const STOCK: &str = "file-oracle-stock-build";
pub const POLARS: &str = "file-oracle-polars-build";
pub const CANDLE: &str = "file-oracle-candle-build";
pub const POSTGRES: &str = "file-oracle-postgres-build";
pub const PATH: &str = "RNX_TEST_LEGACY_FILE_ORACLE";
pub const SHA256: &str = "RNX_TEST_LEGACY_FILE_ORACLE_SHA256";

pub fn producer(stage: &str) -> Option<(&'static str, &'static str)> {
	Some(match stage {
		"root-tests"
		| "root-tests-builtin-only"
		| "root-tests-no-defaults"
		| "async-test-support"
		| "generated-projects" => (STOCK, "legacy_file_oracle_stock"),
		"adapter-polars" | "polars-suite" | "production-cli-controls" => {
			(POLARS, "legacy_file_oracle_polars")
		}
		"adapter-candle" | "suite-adapter-candle" => (CANDLE, "legacy_file_oracle_candle"),
		"adapter-postgres" | "suite-adapter-postgres" => (POSTGRES, "legacy_file_oracle_postgres"),
		_ => return None,
	})
}

pub fn commands() -> Vec<Stage> {
	[
		(
			STOCK,
			"Cargo.toml",
			"legacy_file_oracle_stock",
			"legacy-file-oracle,project-sources,test-support",
		),
		(
			POLARS,
			"adapters/polars/Cargo.toml",
			"legacy_file_oracle_polars",
			"legacy-file-oracle",
		),
		(
			CANDLE,
			"adapters/candle/Cargo.toml",
			"legacy_file_oracle_candle",
			"legacy-file-oracle",
		),
		(
			POSTGRES,
			"adapters/postgres/Cargo.toml",
			"legacy_file_oracle_postgres",
			"legacy-file-oracle",
		),
	]
	.into_iter()
	.map(|(name, manifest, example, features)| {
		let mut command: Command = [
			"cargo",
			cargo_arg(),
			"build",
			"--locked",
			"--offline",
			"--manifest-path",
			manifest,
			"--example",
			example,
			"--features",
			features,
		]
		.map(str::to_owned)
		.into();
		if name == POLARS {
			command.push("--release".into());
		}
		(name.into(), command)
	})
	.collect()
}
