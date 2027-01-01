//! Build both provider variants and compare the linked file adapters with stock.
use crate::failure::Environment;
use crate::receipt::{atomic_json, digest};
use crate::stage::{Invoke, Live};
use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const NAME: &str = "file-adapter-parity";
const ARCHIVE: &str = "libfile_provider.a";

pub(crate) fn input(p: &str) -> bool {
	matches!(
		p,
		"Cargo.toml"
			| "Cargo.lock"
			| "build.rs"
			| "tools/build_identity.rs"
			| "tools/identity/inputs.tsv"
			| "tools/identity/sha256.rs"
			| "tools/identity/inputs.rs"
			| "rune/rust-toolchain.toml"
			| "rust-toolchain"
			| "rust-toolchain.toml"
			| "rune/Cargo.toml"
			| "rune/Cargo.lock"
			| "demos/data/features.csv"
			| "demos/data/mlp.safetensors"
	) || [
		".cargo/",
		"src/",
		"engine/image/",
		"engine/launcher/",
		"demos/candle/",
		"adapters/candle/",
		"adapters/polars/",
		"adapters/file-provider/",
		"rune/crates/",
		"rune/tools/budget/",
		"tools/final/",
	]
	.iter()
	.any(|dir| p.starts_with(dir) && !p.ends_with(".md"))
}

pub(crate) fn recipes() -> Vec<Vec<String>> {
	[
		&[
			"--manifest-path",
			"demos/candle/Cargo.toml",
			"--features",
			"image-controls,legacy-file-oracle",
			"--bin",
			"rnx-candle-demo",
			"--example",
			"file_provider",
			"--example",
			"stock_file_inventory",
			"--example",
			"legacy_file_oracle_candle_polars",
		][..],
		&[
			"--manifest-path",
			"demos/candle/Cargo.toml",
			"--features",
			"image-controls,image-witness",
			"--example",
			"file_provider",
		],
		&[
			"--manifest-path",
			"Cargo.toml",
			"-p",
			"rnx-engine-image",
			"--example",
			"engine_image",
			"--features",
			"image-controls,project-files",
		],
	]
	.iter()
	.enumerate()
	.map(|(i, args)| {
		let mut command: Vec<_> = [
			"cargo",
			crate::toolchain::cargo_arg(),
			if i == 2 { "rustc" } else { "build" },
			"--locked",
			"--offline",
			"--release",
			"--message-format=json-render-diagnostics",
		]
		.iter()
		.chain(args.iter())
		.map(|s| (*s).to_owned())
		.collect();
		if i == 2 {
			command.extend(["--", "--cfg", "rnx_installed_start"].map(str::to_owned));
		}
		command
	})
	.collect()
}

// The filename must have been reported by this invocation for the named target.
fn product(log: &str, target: &str, basename: &str, lane: &Path) -> Result<PathBuf> {
	let mut paths = Vec::new();
	for line in log.lines() {
		let row: Value = serde_json::from_str(line)?;
		if row["reason"] == "compiler-artifact" && row["target"]["name"] == target {
			for path in row["filenames"]
				.as_array()
				.context("artifact without filenames")?
			{
				let path = Path::new(path.as_str().context("invalid artifact path")?);
				if path.file_name() == Some(basename.as_ref()) {
					ensure!(
						path.is_file() && path.canonicalize()? == path && path.starts_with(lane),
						"artifact outside build lane: {path:?}"
					);
					paths.push(path.to_owned());
				}
			}
		}
	}
	ensure!(
		paths.len() == 1,
		"expected one {target} artifact named {basename}"
	);
	Ok(paths.remove(0))
}

fn hex_digest(s: &str) -> bool {
	s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

// Each id and status pair is independent of the shell loop that produces it.
fn expected_cases() -> BTreeMap<String, String> {
	let mut cases = BTreeMap::new();
	let mut add = |names: &str, codes: &str| {
		for name in names.split_whitespace() {
			cases.insert(name.to_owned(), codes.to_owned());
		}
	};
	add(
		"inventory inventory-extra-stock inventory-missing-provider inventory-extended-provider observer-width forward-cells extended-copy model-provider-variants append-session-refusal options-session-refusal",
		"",
	);
	add(
		"frame-width frame-display dense-shape dense-names dense-dtype dense-display tensor-rank tensor-elem_count tensor-display model-dims forward",
		"0/0",
	);
	add(
		"ordinary-copy height empty-frame panic-mode version sort-options unregistered model-refusal",
		"0/2",
	);
	add("missing-model bad-schema", "1/3");
	for op in "exp log sqrt sqr abs neg recip tanh relu gelu gelu_erf silu sin cos floor ceil round sign erf".split_whitespace() {
		add(&format!("unary-{op}"),"0/0");
	}
	for mode in ["off", "on"] {
		add(&format!("direct-ordinary-copy-{mode}"), "1/1");
		for case in ["height", "empty-frame", "sort-options", "version"] {
			add(&format!("direct-{case}-{mode}"), "0/0");
		}
		add(&format!("append-model-direct-{mode}"), "0/0");
		add(&format!("append-model-version-{mode}"), "0/0");
		add(&format!("append-model-fallback-{mode}"), "0/0");
		add(&format!("paired-model-refusal-{mode}"), "0/1");
		for case in ["file", "other", "script-method"] {
			add(&format!("options-{case}-{mode}"), "0/0");
		}
		for case in ["flag", "receiver", "arity", "factory-arity"] {
			add(&format!("options-{case}-{mode}"), "1/1");
		}
		for case in [
			"model",
			"frame-f32",
			"frame-f64",
			"tensor-f32",
			"tensor-f64",
		] {
			add(&format!("append-{case}-{mode}"), "0/0");
		}
		for problem in ["height", "duplicate", "both"] {
			add(&format!("append-{problem}-caught-{mode}"), "0/0");
			add(&format!("append-{problem}-propagated-{mode}"), "1/1");
		}
		for case in ["model", "f32", "f64", "sqrt-caught", "recip-caught"] {
			add(&format!("export-{case}-{mode}"), "0/0");
		}
		for case in [
			"sqrt-propagated",
			"sqrt-bad-names",
			"recip-propagated",
			"recip-bad-names",
		] {
			add(&format!("export-{case}-{mode}"), "1/1");
		}
		for kind in "scalar empty mixed duplicate short mixed-duplicate moved-string moved-list too-many long".split_whitespace() {
			for (status, codes) in [(0,"0/0"), (1,"1/1")] { add(&format!("export-names-{kind}-{status}-{mode}"), codes); }
		}
	}
	cases
}

fn read_cases(log: &str) -> Result<Map<String, Value>> {
	let mut rows = Map::new();
	for line in log.lines().filter_map(|l| l.strip_prefix("PARITY\t")) {
		let fields: Vec<_> = line.split('\t').collect();
		let row = match fields.as_slice() {
			[_] => json!({"status":"PASS"}),
			[_, old, new, stdout, stderr] if hex_digest(stdout) && hex_digest(stderr) => json!({
				"status":"PASS","stock_exit":old.parse::<u8>()?,"linked_exit":new.parse::<u8>()?,
				"stdout_sha256":stdout,"stderr_sha256":stderr}),
			_ => anyhow::bail!("malformed parity row: {line}"),
		};
		ensure!(
			rows.insert(fields[0].into(), row).is_none(),
			"duplicate case: {}",
			fields[0]
		);
	}
	Ok(rows)
}

pub(crate) fn validate(r: &Value, candidate: &Value) -> Result<()> {
	ensure!(
		r["schema"] == 1
			&& r["stage"] == NAME
			&& r["status"] == "PASS"
			&& candidate
				.as_str()
				.is_some_and(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
			&& r["candidate"] == *candidate,
		"wrong parity source or verdict"
	);
	ensure!(
		r["seconds"].as_f64().is_some_and(|n| n > 0.0)
			&& r["peak_child_rss_bytes"].as_u64().is_some_and(|n| n > 0),
		"missing parity measurements"
	);
	let artifacts = r["artifacts"]
		.as_object()
		.context("missing parity artifacts")?;
	for key in [
		"stock",
		"oracle",
		"legacy_file_oracle",
		"ordinary",
		"witness",
		"image",
		"plain",
		"extended",
		"observed",
		"product",
		"paired",
	] {
		ensure!(
			artifacts
				.get(key)
				.and_then(Value::as_str)
				.is_some_and(hex_digest),
			"missing artifact {key}"
		);
	}
	ensure!(
		artifacts["ordinary"] != artifacts["witness"]
			&& artifacts["observed"] != artifacts["plain"]
			&& artifacts["extended"] != artifacts["plain"]
			&& artifacts["extended"] != artifacts["observed"],
		"missing provider or observer variant"
	);
	let cases = r["cases"].as_object().context("missing parity cases")?;
	let expected = expected_cases();
	ensure!(
		cases.len() == expected.len(),
		"unexpected case count: {}",
		cases.len()
	);
	for (name, codes) in expected {
		let row = cases
			.get(&name)
			.with_context(|| format!("missing parity case {name}"))?;
		ensure!(row["status"] == "PASS", "failed case {name}");
		if !codes.is_empty() {
			ensure!(
				format!("{}/{}", row["stock_exit"], row["linked_exit"]) == codes
					&& ["stdout_sha256", "stderr_sha256"]
						.iter()
						.all(|key| row[key].as_str().is_some_and(hex_digest)),
				"invalid comparison for {name}"
			);
		}
	}
	Ok(())
}

fn run(root: &Path, work: &Path, env: Environment) -> Result<Value> {
	let started = Instant::now();
	let candidate = crate::child::head(root).context("no candidate HEAD")?;
	let mut live = Live { env };
	let mut builds = Vec::new();
	for (i, recipe) in recipes().iter().enumerate() {
		let route = crate::build_targets::lookup(&live.env, root, recipe)?;
		ensure!(
			route.is_some() || !live.env.contains_key(crate::child::CONTEXT),
			"undeclared parity build inside final"
		);
		let lane = route.map(|r| r.target).unwrap_or_else(|| {
			work.join(if i == 2 {
				"image-target"
			} else {
				"demo-target"
			})
		});
		let mut build_env = vec![("CARGO_TARGET_DIR".into(), lane.display().to_string())];
		if i == 2 {
			let start = work.join("installed-start");
			fs::create_dir(&start)?;
			live.invoke(
				&[
					"sh".into(),
					"engine/launcher/installed/image.sh".into(),
					start.display().to_string(),
					"--start-only".into(),
				],
				root,
				&work.join("installed-start.log"),
				&[
					("RUSTC".into(), "rustc".into()),
					("TARGET".into(), "x86_64-unknown-linux-gnu".into()),
				],
			)?;
			let mut flags = live
				.env
				.get("CARGO_ENCODED_RUSTFLAGS")
				.cloned()
				.unwrap_or_else(|| {
					live.env.get("RUSTFLAGS").map_or_else(String::new, |flags| {
						flags.split_whitespace().collect::<Vec<_>>().join("\u{1f}")
					})
				});
			if !flags.is_empty() {
				flags.push('\u{1f}');
			}
			flags.push_str(&format!("-Lnative={}", start.display()));
			build_env.extend([
				("CARGO_ENCODED_RUSTFLAGS".into(), flags),
				(
					"RNX_INSTALLED_RUNTIME_IMPORTS".into(),
					start.join("runtime_imports.rs").display().to_string(),
				),
			]);
		}
		let log = live.invoke(
			recipe,
			root,
			&work.join(format!("build-{i}.log")),
			&build_env,
		)?;
		let products = match i {
			0 => vec![
				("stock", "rnx-candle-demo", "rnx-candle-demo"),
				("oracle", "stock_file_inventory", "stock_file_inventory"),
				(
					"legacy_file_oracle",
					"legacy_file_oracle_candle_polars",
					"legacy_file_oracle_candle_polars",
				),
				("ordinary", "file_provider", ARCHIVE),
			],
			1 => vec![("witness", "file_provider", ARCHIVE)],
			_ => vec![("image", "engine_image", "libengine_image.so")],
		};
		for (role, target, name) in products {
			let published = product(&log, target, name, &lane)?;
			// Cargo overwrites the example archive when the witness feature changes.
			let path = if role == "ordinary" {
				let copy = work.join("ordinary.a");
				fs::copy(published, &copy)?;
				copy
			} else {
				published
			};
			builds.push((role, path));
		}
	}
	let products: BTreeMap<_, _> = builds.into_iter().collect();
	let mut artifacts = Map::new();
	for (key, path) in &products {
		artifacts.insert((*key).into(), json!(digest(path)?));
	}
	ensure!(
		artifacts["ordinary"] != artifacts["witness"],
		"provider variants have the same digest"
	);
	for (name, archive) in [
		("plain", "ordinary"),
		("extended", "witness"),
		("observed", "ordinary"),
	] {
		let mut cmd = vec![
			"sh".into(),
			"engine/image/build-adapter-launcher.sh".into(),
			products["image"].display().to_string(),
			products[archive].display().to_string(),
			work.join(name).display().to_string(),
			products["oracle"].display().to_string(),
		];
		if name == "observed" {
			cmd.push("--observe".into());
		}
		live.invoke(&cmd, root, &work.join(format!("link-{name}.log")), &[])?;
		let sha = digest(&work.join(name).join("rnx"))?;
		let receipt = fs::read_to_string(work.join(name).join("artifacts.sha256"))?;
		let hashes: Vec<_> = receipt
			.lines()
			.map(|l| l.split_once("  ").map(|p| p.0))
			.collect();
		ensure!(
			hashes.len() == 5
				&& hashes[0] == artifacts["oracle"].as_str()
				&& hashes[2] == artifacts[archive].as_str()
				&& hashes[3] == Some(&sha)
				&& hashes[4] == artifacts["image"].as_str(),
			"incorrect inputs in {name} link"
		);
		artifacts.insert(name.into(), json!(sha));
	}
	let path = |name: &str| work.join(name).join("rnx").display().to_string();
	let args = vec![
		"sh".into(),
		"engine/image/tests/file-adapters.sh".into(),
		products["stock"].display().to_string(),
		path("plain"),
		path("extended"),
		root.join("demos/data").display().to_string(),
		products["oracle"].display().to_string(),
		path("observed"),
		products["image"].display().to_string(),
		products["legacy_file_oracle"].display().to_string(),
	];
	let log = live.invoke(&args, root, &work.join("parity.log"), &[])?;
	ensure!(
		artifacts["legacy_file_oracle"] == json!(digest(&products["legacy_file_oracle"])?),
		"the legacy file oracle changed during parity"
	);
	for (role, prefix) in [("product", "PRODUCT\t"), ("paired", "PAIRED\t")] {
		let hashes: Vec<_> = log.lines().filter_map(|l| l.strip_prefix(prefix)).collect();
		ensure!(
			hashes.len() == 1 && hex_digest(hashes[0]),
			"missing {role} launcher identity"
		);
		artifacts.insert(role.into(), json!(hashes[0]));
	}
	let cases = read_cases(&log)?;
	let mut usage = std::mem::MaybeUninit::uninit();
	// SAFETY: getrusage initializes the struct on success. On Linux, the
	// children figure includes reaped descendants and is expressed in KiB.
	ensure!(
		unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) } == 0,
		"getrusage: {}",
		std::io::Error::last_os_error()
	);
	let peak = unsafe { usage.assume_init() }.ru_maxrss as u64 * 1024;
	let receipt = json!({"schema":1,"stage":NAME,"candidate":candidate,"status":"PASS","cases":cases,"artifacts":artifacts,"seconds":started.elapsed().as_secs_f64(),"peak_child_rss_bytes":peak});
	validate(&receipt, &json!(candidate))?;
	Ok(receipt)
}

/// Invoked as a guarded child inside its network namespace.
pub fn worker(root: &Path, args: &[OsString]) -> Result<i32> {
	let [work] = args else {
		anyhow::bail!("file-parity-worker needs its work directory")
	};
	let work = Path::new(work);
	let mut env: Environment = std::env::vars().collect();
	env.insert("CARGO_NET_OFFLINE".into(), "true".into());
	for (key, dir) in [
		("TMPDIR", "tmp"),
		("XDG_CACHE_HOME", "cache"),
		("RNX_PROJECT_CACHE", "projects"),
	] {
		let owned = work.join(dir);
		fs::create_dir(&owned)?;
		env.insert(key.into(), owned.display().to_string());
	}
	let result = run(root, work, env)?;
	atomic_json(&work.join("parity.json"), &result)?;
	Ok(0)
}

fn keep_failure_logs(work: &Path, out: &Path) -> Result<()> {
	use std::io::{Read as _, Seek as _, SeekFrom};
	for entry in fs::read_dir(work)? {
		let path = entry?.path();
		if path.extension().is_some_and(|ext| ext == "log") {
			let mut file = fs::File::open(&path)?;
			let end = file.metadata()?.len();
			file.seek(SeekFrom::Start(end.saturating_sub(4096)))?;
			let mut tail = Vec::new();
			file.read_to_end(&mut tail)?;
			fs::write(
				out.join(path.file_name().context("missing log name")?),
				tail,
			)?;
		}
	}
	Ok(())
}

pub fn stage(root: &Path, out: &Path, env: &Environment) -> Result<i32> {
	let started = Instant::now();
	let standalone = !env.contains_key(crate::child::CONTEXT);
	let stop = if standalone {
		Some(crate::cross::interruptible()?)
	} else {
		None
	};
	fs::create_dir_all(out.parent().context("--out needs parent")?)?;
	fs::create_dir(out)?;
	let parent = if standalone {
		out.to_owned()
	} else {
		env.get("RNX_FINAL_PARITY_ROOT")
			.context("parity root not assigned")?
			.into()
	};
	let build = crate::owned::Owned::new(&parent.canonicalize()?, "work")?;
	fs::create_dir(build.path())?;
	let result = (|| -> Result<Value> {
		let work = build.path();
		let groups = match env.get("RNX_FINAL_GROUPS") {
			Some(path) => PathBuf::from(path),
			None => {
				let p = work.join("groups");
				fs::create_dir(&p)?;
				p
			}
		};
		let exe = fs::canonicalize("/proc/self/exe")?;
		let mut command: Vec<String> = [
			"bwrap",
			"--die-with-parent",
			"--unshare-net",
			"--dev-bind",
			"/",
			"/",
			"--",
		]
		.map(String::from)
		.into();
		command.extend([
			exe.display().to_string(),
			"file-parity-worker".into(),
			work.display().to_string(),
		]);
		let log = fs::File::create_new(out.join("worker.log"))?;
		let vars = env
			.iter()
			.map(|(k, v)| (k.into(), v.into()))
			.collect::<Vec<_>>();
		let guarded =
			crate::guardian::spawn(&exe, &groups, &command, root, &vars, log.try_clone()?, log)?;
		let done = guarded.wait_until(None, stop)?;
		if standalone {
			crate::cross::interrupted()?;
		}
		ensure!(
			done.stopped.is_none() && done.status == 0,
			"parity worker failed ({}, {:?})",
			done.status,
			done.stopped
		);
		let r = serde_json::from_slice(&fs::read(work.join("parity.json"))?)?;
		validate(&r, &json!(crate::child::head(root)))?;
		Ok(r)
	})();
	let diagnostics = if result.is_err() {
		keep_failure_logs(build.path(), out)
	} else {
		Ok(())
	};
	build.release(result.as_ref().err(), env)?;
	diagnostics?;
	let mut r = result.unwrap_or_else(|e| json!({"schema":1,"stage":NAME,"candidate":crate::child::head(root),"status":"FAIL","error":format!("{e:#}")}));
	r["seconds"] = json!(started.elapsed().as_secs_f64());
	let receipt = out.join("RESULT.json");
	crate::producer::publish(&receipt, &r, env)?;
	println!(
		"{} {}",
		r["status"].as_str().unwrap_or("FAIL"),
		receipt.display()
	);
	Ok(if r["status"] == "PASS" { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::process::Command;

	#[test]
	fn parity_selects_each_build_or_comparison_input() {
		for path in [
			"demos/data/features.csv",
			"demos/data/mlp.safetensors",
			"demos/candle/model.rn",
			"engine/image/tests/tensor-export.sh",
			"adapters/file-provider/registry.c",
			"engine/launcher/registration.sh",
			"tools/final/src/build_targets.rs",
			"rune/crates/rune/src/lib.rs",
			"rust-toolchain.toml",
			"tools/build_identity.rs",
			"tools/identity/inputs.tsv",
			"tools/identity/sha256.rs",
			"tools/identity/inputs.rs",
		] {
			assert!(
				crate::catalog::required(&[path.into()], None, None)
					.unwrap()
					.iter()
					.any(|s| s == NAME),
				"{path}"
			);
		}
		for path in [
			"README.md",
			"plans/adr/example.md",
			"adapters/postgres/src/lib.rs",
		] {
			assert!(
				!crate::catalog::required(&[path.into()], None, None)
					.unwrap()
					.iter()
					.any(|s| s == NAME),
				"{path}"
			);
		}
		let graph = crate::catalog::Graph::from([
			(
				"engine/image/Cargo.toml".into(),
				vec!["tools/project/Cargo.toml".into()],
			),
			("tools/project/Cargo.toml".into(), vec![]),
		]);
		for pair in [
			[graph.clone(), Default::default()],
			[Default::default(), graph],
		] {
			assert!(
				crate::catalog::required(&["tools/project/Cargo.lock".into()], Some(&pair), None)
					.unwrap()
					.iter()
					.any(|s| s == NAME)
			);
		}
	}

	#[test]
	fn parity_receipt_requires_all_inputs_variants_and_cases() {
		let mut artifacts = Map::new();
		for (i, role) in [
			"stock",
			"oracle",
			"legacy_file_oracle",
			"ordinary",
			"witness",
			"image",
			"plain",
			"extended",
			"observed",
			"product",
			"paired",
		]
		.iter()
		.enumerate()
		{
			artifacts.insert((*role).into(), json!(format!("{i:064x}")));
		}
		let sha = "0".repeat(64);
		let mut log = String::new();
		for (name, codes) in expected_cases() {
			log.push_str(&format!("PARITY\t{name}"));
			if let Some((a, b)) = codes.split_once('/') {
				log.push_str(&format!("\t{a}\t{b}\t{sha}\t{sha}"));
			}
			log.push('\n');
		}
		let candidate = json!("1".repeat(40));
		let r = json!({"schema":1,"status":"PASS","stage":NAME,"candidate":candidate,"seconds":1.5,"peak_child_rss_bytes":10,"cases":read_cases(&log).unwrap(),"artifacts":artifacts});
		validate(&r, &candidate).unwrap();
		for (pointer, replace) in [
			("/artifacts/stock", Value::Null),
			("/artifacts/legacy_file_oracle", Value::Null),
			("/artifacts/paired", Value::Null),
			("/artifacts/observed", Value::Null),
			("/artifacts/observed", r["artifacts"]["plain"].clone()),
			("/artifacts/witness", r["artifacts"]["ordinary"].clone()),
			("/cases/missing-model/stock_exit", json!(0)),
		] {
			let mut planted = r.clone();
			*planted.pointer_mut(pointer).unwrap() = replace;
			assert!(validate(&planted, &candidate).is_err(), "{pointer}");
		}
		let mut omitted = r.clone();
		omitted["cases"]
			.as_object_mut()
			.unwrap()
			.remove("export-sqrt-caught-on");
		assert!(validate(&omitted, &candidate).is_err());
		assert!(read_cases(&(log + "PARITY\tinventory\n")).is_err());
		assert!(
			product(
				"",
				"engine_image",
				"libengine_image.so",
				Path::new("/unused")
			)
			.is_err()
		);
	}

	#[test]
	fn checked_error_comparison_rejects_status_only_and_output_only_differences() {
		let work_dir = std::env::temp_dir().join(crate::receipt::invocation_id());
		fs::create_dir(&work_dir).unwrap();
		let lib =
			Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine/image/tests/parity-case.sh");
		let verify = |expected_status: &str, actual_status: &str| {
			Command::new("sh")
				.args([
					"-ec",
					r#". "$1"; compare_host_error example "$2" "$3" "$4""#,
					"sh",
				])
				.arg(&lib)
				.args([expected_status, actual_status])
				.arg(&work_dir)
				.output()
				.unwrap()
		};
		for file in ["got", "want"] {
			fs::write(work_dir.join(file), "prior output\n").unwrap();
		}
		for file in ["err", "stock-error"] {
			fs::write(work_dir.join(file), "located failure\n").unwrap();
		}
		let good = verify("1", "3");
		assert!(good.status.success());
		assert!(
			read_cases(std::str::from_utf8(&good.stdout).unwrap())
				.unwrap()
				.contains_key("example")
		);
		assert!(!verify("0", "3").status.success());
		assert!(!verify("1", "0").status.success());
		fs::write(work_dir.join("got"), "changed\n").unwrap();
		assert!(!verify("1", "3").status.success());
		fs::remove_dir_all(work_dir).unwrap();
	}
}
