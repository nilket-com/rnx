//! Explicit dev-only cross-repository observer and controller process.
#![deny(clippy::all)]
mod binding;
mod census;
mod census_execution;
use crate::clock_properties as clock;
mod enrollment;
mod host_paths;
mod journey;

use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub(super) const COMPILED_PINS: &str =
	include_str!(concat!(env!("OUT_DIR"), "/verification-source-pins.tsv"));

fn write_exclusive(path: &Path, value: &Value) -> Result<()> {
	let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
	serde_json::to_writer_pretty(&mut file, value)?;
	file.write_all(b"\n")?;
	Ok(())
}

fn controller(path: &str) -> Result<()> {
	let request: Value = serde_json::from_slice(&fs::read(path)?)?;
	let output = Path::new(request["out"].as_str().ok_or("missing output root")?);
	write_exclusive(
		&output.join("LAUNCHER-SELF-CHECK.json"),
		&binding::launcher_self_check()?,
	)?;
	let before = binding::before(&request)?;
	let args = vec![
		"--fixtures-root".to_owned(),
		request["fixtures_root"]
			.as_str()
			.ok_or("missing fixtures root")?
			.to_owned(),
		"--out".to_owned(),
		output.to_str().ok_or("non-UTF8 output")?.to_owned(),
	];
	let suite = request["suite"].as_str().ok_or("missing suite")?;
	let registration = if request["registration_fixture"].is_null() {
		"actual"
	} else {
		"explicit registration-fixture control"
	};
	let mut results = serde_json::Map::new();
	if matches!(suite, "census" | "all") {
		write_exclusive(
			&output.join("CENSUS-SELF-CHECK.json"),
			&census::self_check()?,
		)?;
	}
	match suite {
		"census" => {
			results.insert("census".into(), census::run(&args)?);
		}
		"enrollment" => {
			results.insert("enrollment".into(), enrollment::run(&args)?);
		}
		"all" => {
			results.insert("census".into(), census::run(&args)?);
			results.insert("enrollment".into(), enrollment::run(&args)?);
		}
		_ => return Err("unknown suite; expected census, enrollment, or all".into()),
	}
	if suite == "all" {
		let inventory = crate::routing_inventory::run(
			Path::new(request["rnx_root"].as_str().ok_or("missing rnx root")?),
			Path::new(request["rune_root"].as_str().ok_or("missing Rune root")?),
		)?;
		write_exclusive(&output.join("R1B-INVENTORY.json"), &inventory)?;
		results.insert("embedding_inventory".into(), inventory);
		results.insert("host_paths".into(), host_paths::run(output)?);
	}
	binding::after(&request, &before)?;
	write_exclusive(
		&output.join("RESULT.json"),
		&json!({
			"status":"PASS", "suite":suite, "registration":registration,
			"binding":before, "results":results,
			"roles":"controller and isolated observers use the same bound dev executable"
		}),
	)
}

pub(crate) fn main() -> Result<()> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	match args.as_slice() {
		[mode, suite, work, receipt] if mode == "--child" && suite == "host-paths" => {
			host_paths::sweep(Path::new(work), Path::new(receipt))
		}
		[mode, suite, source, engine, output] if mode == "--child" && suite == "host-path-exit" => {
			host_paths::exit_child(source, engine, Path::new(output))
		}
		[mode, path] if mode == "--host-check" => {
			let request = serde_json::from_slice(&fs::read(path)?)?;
			binding::host_check(&request)
		}
		[mode, path] if mode == "--controller" => controller(path),
		[mode, suite, rest @ ..] if mode == "--child" && suite == "census" => {
			let value = census::child(rest)?;
			serde_json::to_writer(std::io::stdout().lock(), &value)?;
			Ok(())
		}
		[mode, suite, case] if mode == "--child" && suite == "census-module-tree" => {
			let value = census::module_trees::child(case)?;
			serde_json::to_writer(std::io::stdout().lock(), &value)?;
			Ok(())
		}
		[mode, suite, input, engine, clock, output]
			if mode == "--child" && suite == "census-exec" =>
		{
			let value = census_execution::child(Path::new(input), engine, clock, "")?;
			write_exclusive(Path::new(output), &value)
		}
		[mode, suite, input, engine, clock, output, fixture]
			if mode == "--child" && suite == "census-exec" =>
		{
			let value = census_execution::child(Path::new(input), engine, clock, fixture)?;
			write_exclusive(Path::new(output), &value)
		}
		[mode, config, output] if mode == "enrollment-child" => {
			let value = enrollment::child(&[config.clone(), output.clone()])?;
			write_exclusive(Path::new(output), &value)
		}
		_ => Err(
			"explicit verifier role required: --controller, --child census, or enrollment-child"
				.into(),
		),
	}
}
