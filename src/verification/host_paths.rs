//! Exercise the actual installed file context in process, with a new store,
//! filesystem and instruction allowance for every invocation.
mod engines;
mod inputs;
mod keys;
mod outcome;
use outcome::Outcome;

use super::{Result, write_exclusive};
use engines::Engines;
use serde_json::{Value, json};
use std::{
	collections::{BTreeMap, BTreeSet},
	env, fs,
	path::Path,
	process::{Command, Stdio},
	time::Instant,
};

struct Probe {
	hash: rune::Hash,
	path: String,
	arguments: Vec<String>,
	awaited: bool,
}
impl Probe {
	// A reduction of an open range uses the small fuel control from the
	// original survey. Finite programs retain the normal file allowance.
	fn fuel(&self, args: &[String]) -> usize {
		let method = self.path.rsplit_once(">::").map(|(_, s)| s).unwrap_or("");
		let method = method.split("::<").next().unwrap();
		let consumes_open_range = self.path.contains("::RangeFromIter::<")
			&& matches!(
				method,
				"count" | "collect" | "reduce" | "fold" | "last" | "for_each" | "min" | "max"
			);
		let reduction = self.path.contains("::sum::<") || self.path.contains("::product::<");
		let extends_by_open_range =
			self.path.ends_with("::extend") && args.get(1).is_some_and(|s| s.contains("..)"));
		if (consumes_open_range || reduction)
			&& args.first().is_some_and(|s| s.contains("..).iter()"))
			|| extends_by_open_range
		{
			2048
		} else {
			crate::runner::BUDGET
		}
	}
	fn source(&self, args: &[String], discovery: bool, lookup: Option<&keys::Lookup>) -> String {
		let prefix = if self.awaited { "async " } else { "" };
		let suffix = if self.awaited { ".await" } else { "" };
		let call = format!("{}({}){suffix};", self.path, args.join(","));
		let body = if let Some(lookup) = lookup {
			lookup.body.clone()
		} else if discovery {
			format!("if args.len()==999 {{{call}}}")
		} else {
			call
		};
		format!("struct Probe {{n}}\nfn probe_fn(x){{x}}\npub {prefix}fn main(args){{\n{body}\n}}")
	}
}

fn registry(engines: &Engines) -> Result<Vec<Probe>> {
	let hints = crate::routing_inventory::host_path_arguments();
	let mut rows = BTreeMap::new();
	let mut unique = BTreeSet::new();
	let mut missing = BTreeSet::new();
	engines
		.context
		.visit_host_path_controls(|hash, mut path, owner, signature, mut awaited| {
			if !path.starts_with("::std::") {
				path = path.trim_start_matches("::").to_owned();
			}
			let method = path
				.strip_prefix(owner.as_deref().unwrap_or(""))
				.unwrap_or(&path)
				.trim_start_matches("::")
				.split("::<")
				.next()
				.unwrap()
				.rsplit("::")
				.next()
				.unwrap();
			let args = if let Some((args, is_async)) = hints.get(path.as_str()) {
				awaited |= is_async;
				if args.is_empty() {
					Vec::new()
				} else {
					args.split(',').map(str::to_owned).collect()
				}
			} else {
				match inputs::arguments(method, owner.as_deref(), signature) {
					Ok(args) => args,
					Err(error) => {
						missing.insert(format!("{path}: {error}"));
						return;
					}
				}
			};
			assert!(
				unique.insert(path.clone()),
				"duplicate generated path {path}"
			);
			assert!(
				rows.insert(
					hash,
					Probe {
						hash,
						path,
						arguments: args,
						awaited
					}
				)
				.is_none(),
				"duplicate installed hash {hash}"
			);
		});
	if !missing.is_empty() {
		return Err(missing.into_iter().collect::<Vec<_>>().join("\n").into());
	}
	if rows.is_empty() {
		return Err("empty installed host registry".into());
	}
	Ok(rows.into_values().collect())
}

// The worker owns its cwd; none of the stage controller's threads change cwd.
fn isolated<T>(root: &Path, run: impl FnOnce() -> Result<T>) -> Result<T> {
	let directory = root.join("invocation");
	fs::create_dir(&directory)?;
	env::set_current_dir(&directory)?;
	let result = run();
	env::set_current_dir(root)?;
	fs::remove_dir_all(directory)?;
	result
}

// process::exit may terminate the whole observer. Only its cells use a
// disposable worker; a normal language failure is reported through the file.
pub(super) fn exit_child(source: &str, mode: &str, output: &Path) -> Result<()> {
	let mut engines = Engines::new()?;
	crate::host::running_a_script();
	let ok = if mode == "stock" {
		engines.stock(source, crate::runner::BUDGET)?
	} else {
		let (program, entry) = engines
			.compile(source)?
			.ok_or("admitted exit probe refused")?;
		engines.execution(&program, entry, mode == "on", crate::runner::BUDGET)?
	};
	write_exclusive(output, &json!(ok))
}
fn exit_status(root: &Path, source: &str, mode: &str) -> Result<Outcome> {
	let output = root.join("exit-outcome.json");
	let status = Command::new(env::current_exe()?)
		.args(["--child", "host-path-exit", source, mode])
		.arg(&output)
		.status()?;
	if output.exists() {
		if !status.success() {
			return Err(format!("exit worker failed: {status}").into());
		}
		let ok = serde_json::from_slice(&fs::read(&output)?)?;
		fs::remove_file(output)?;
		return Ok(ok);
	}
	match status.code() {
		Some(0) => Ok(Outcome::Exit(0)),
		// The only nonzero integral input in this fixture is one.
		Some(1)
			if source.contains("process::exit(1);") || source.contains("process::exit(1u64);") =>
		{
			Ok(Outcome::Exit(1))
		}
		_ => Err(format!("exit worker terminated without a verdict: {status}, {source}").into()),
	}
}

pub(super) fn sweep(root: &Path, receipt: &Path) -> Result<()> {
	let result = compare_all(root, receipt);
	if let Err(error) = &result
		&& !receipt.exists()
	{
		write_exclusive(receipt, &json!({"status":"FAIL","error":error.to_string()}))?;
	}
	result
}

fn compare_all(root: &Path, receipt: &Path) -> Result<()> {
	let started = Instant::now();
	let root = fs::canonicalize(root)?;
	let mut engines = Engines::new()?;
	keys::check_controls();
	let kinds = inputs::kinds()?;
	let rows = registry(&engines)?;
	let mut positions = 0usize;
	let mut probed_positions = 0usize;
	let mut qualified = BTreeMap::new();
	let mut admitted = 0usize;
	let mut compared = 0usize;
	let mut refused = 0usize;
	let mut failing = Vec::new();
	let mut allowed = BTreeMap::from([("map key type", 0usize)]);
	let mut routes = Vec::new();
	for row in &rows {
		let discovery = row.source(&row.arguments, true, None);
		qualified.insert(row.hash.to_string(), row.path.as_str());
		if engines.compile(&discovery)?.is_some()
			&& isolated(&root, || engines.stock(&discovery, 2048))? == Outcome::Complete
		{
			admitted += 1;
			routes.push(row.hash.to_string());
			positions += row.arguments.len();
		}
		// A different argument can supply proof that the discovery source lacked.
		probed_positions += row.arguments.len();
		let substitutions = (0..row.arguments.len()).flat_map(|slot| {
			kinds
				.iter()
				.map(move |(kind, expr)| (Some(slot), kind.as_str(), *expr))
		});
		let no_arguments = row
			.arguments
			.is_empty()
			.then_some((None, "NoArguments", ""));
		for (slot, kind, expr) in substitutions.chain(no_arguments) {
			let mut args = row.arguments.clone();
			if let Some(slot) = slot {
				// The legacy VM ends its process for a radix of 0 or 1.
				let radix = slot == 1 && row.path.ends_with("::to_digit");
				// Exercise unlike integers with equal full hashes in a set.
				// Different hashes let legacy equality depend on a random tag.
				let set_input = matches!(
					(row.path.as_str(), slot),
					("::std::collections::hash_set::HashSet::from_iter", 0)
						| ("::std::collections::hash_set::HashSet::extend", 1)
				) || (slot == 0
					&& row
						.path
						.ends_with("::collect::<::std::collections::hash_set::HashSet>"));
				args[slot] = match expr {
					"1" if radix => "10",
					"1u64" if radix => "10u64",
					"[2,3u64].iter()" if set_input => "[2,2u64].iter()",
					_ => expr,
				}
				.to_owned();
			}
			let lookup = keys::lookup(&row.path, slot, &args);
			let text = row.source(&args, false, lookup.as_ref());
			let fuel = row.fuel(&args);
			let Some((program, mode)) = engines.compile(&text)? else {
				if lookup.is_some() {
					return Err(format!("mixed-key probe refused: {text}").into());
				}
				refused += 1;
				continue;
			};
			compared += 1;
			let exit = row.path == "process::exit";
			let stock = isolated(&root, || {
				if exit {
					exit_status(&root, &text, "stock")
				} else {
					engines.stock(&text, fuel)
				}
			})?;
			for native in [false, true] {
				let actual = isolated(&root, || {
					if exit {
						exit_status(&root, &text, if native { "on" } else { "off" })
					} else {
						engines.execution(&program, mode, native, fuel)
					}
				})?;
				match stock.compare(&actual, kind, fuel, text.find(&row.path), lookup.as_ref()) {
					Ok(None) => (),
					Ok(Some(reason)) => *allowed.entry(reason).or_insert(0usize) += 1,
					Err(()) => failing.push(json!({
						"hash": row.hash.to_string(),
						"path": row.path,
						"position": slot,
						"kind": kind,
						"native": native,
						"stock": stock,
						"execution": actual,
					})),
				}
			}
		}
	}
	let pass = failing.is_empty();
	write_exclusive(
		receipt,
		&json!({"status":if pass {"PASS"} else {"FAIL"}, "registry":rows.len(),"admitted":admitted,"positions":positions,"probed_positions":probed_positions,"identities":qualified,"kinds":kinds.keys().collect::<Vec<_>>(),"compared":compared,"refused":refused,"routes":routes,"pinned":0,"unexpected":failing,"allowed_by_cause_both_modes":allowed,"elapsed_seconds":started.elapsed().as_secs_f64()}),
	)?;
	if !pass {
		return Err(format!("host path sweep differs: {}", receipt.display()).into());
	}
	Ok(())
}
pub(super) fn run(output: &Path) -> Result<Value> {
	let output = fs::canonicalize(output)?;
	let work = output.join("host-path-work");
	fs::create_dir(&work)?;
	let receipt = output.join("HOST-PATHS.json");
	let status = Command::new(env::current_exe()?)
		.args(["--child", "host-paths"])
		.arg(&work)
		.arg(&receipt)
		.current_dir(&work)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status();
	fs::remove_dir_all(&work)?;
	if !status?.success() {
		return Err(format!("host path control failed: {}", receipt.display()).into());
	}
	Ok(serde_json::from_slice(&fs::read(receipt)?)?)
}
