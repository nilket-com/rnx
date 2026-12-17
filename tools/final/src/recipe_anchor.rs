//! A tool-only recapture is usable only for its exact recipe and approved predecessor.
use crate::{
	fixed_route as fr,
	pyjson::identity,
	receipt::{atomic_json, digest},
	strix_anchor::{runtime_capture, runtime_directory},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
};

const PREVIOUS: &str = "tools/final/nano-binutils-approval.json";
const APPROVAL: &str = "tools/final/nano-recipe-approval.json";
const MAP: &str = "ci/execute_guard/module-map.tsv";
pub const INPUTS: [&str; 6] = [
	MAP,
	"tools/column/ir_resources.py",
	"tools/column/child_result.py",
	"rune/tools/xtask/supplemental/memory_resources.py",
	"rune/tools/xtask/supplemental/receipts.py",
	"tools/column/old_path_gdb.py",
];

fn read(p: &Path) -> Result<Value> {
	Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}

fn slot(area: &Path, recipe: &Value) -> Result<PathBuf> {
	Ok(area
		.join("tool-recipes")
		.join(identity(&fr::measurement_recipe(recipe)?)?))
}

pub fn directory(area: &Path, policy: &Value, recipe: &Value) -> Result<PathBuf> {
	runtime_directory(&slot(area, recipe)?, policy, "nano")
}

fn calls(path: &Value) -> Result<BTreeMap<String, u64>> {
	let data = std::fs::read_to_string(path.as_str().context("missing profile")?)?;
	let mut names = BTreeMap::new();
	let mut counts = BTreeMap::<_, u64>::new();
	let mut callee = None;
	for line in data.lines() {
		if let Some(row) = line
			.strip_prefix("cfn=(")
			.or_else(|| line.strip_prefix("fn=("))
		{
			let (id, name) = row.split_once(')').context("function syntax")?;
			callee = line.starts_with("cfn=").then_some(id);
			if let Some(name) = name.strip_prefix(' ') {
				ensure!(
					names.insert(id, name).is_none_or(|seen| seen == name),
					"inconsistent profile symbol"
				);
			}
		} else if let Some(rest) = line.strip_prefix("calls=") {
			let count = rest
				.split_whitespace()
				.next()
				.context("empty count")?
				.parse::<u64>()?;
			let n = counts
				.entry(callee.take().context("missing callee")?)
				.or_default();
			*n = n.checked_add(count).context("call overflow")?;
		}
	}
	let mut rows = BTreeMap::<String, u64>::new();
	for (id, n) in counts {
		let amount = rows
			.entry(names.get(id).context("unresolved function")?.to_string())
			.or_default();
		*amount = amount.checked_add(n).context("call overflow")?;
	}
	Ok(rows)
}

pub fn same_lane(left: &Value, right: &Value) -> Result<()> {
	for name in ["rnx_functions", "other_functions", "dynamic_functions"] {
		ensure!(
			left[name].is_object() && left[name] == right[name],
			"function table differs: {name}"
		);
	}
	ensure!(left == right, "accounting differs");
	Ok(())
}

fn witness(mut b: Value) -> Result<Value> {
	let threads = b["input_threads"]
		.as_object()
		.context("missing input threads")?;
	let mut rows = threads.values().cloned().collect::<Vec<_>>();
	rows.sort_by_key(|v| v.to_string());
	// The kernel assigns fresh task IDs. Preserve every thread's input counts.
	if let Some(t) = b.get("thread") {
		let ids = t.as_array().context("missing invocation thread")?;
		ensure!(
			ids.len() == 3
				&& threads.contains_key(&format!("({}, {}, {})", ids[0], ids[1], ids[2])),
			"unbound thread"
		);
		b.as_object_mut().unwrap().remove("thread");
	}
	b["input_threads"] = json!(rows);
	Ok(b)
}

pub fn equality(before: &Value, after: &Value, policy: &Value) -> Result<Value> {
	for item in [before, after] {
		fr::validate_capture_matrix(&item["records"], policy)?;
		ensure!(
			item["revision"] == policy["anchor"] && item["status"] == "PASS",
			"wrong anchor"
		);
	}
	for key in [
		"binary_sha256",
		"measurement_policy_sha256",
		"policy_sha256",
	] {
		ensure!(
			before[key].is_string() && before[key] == after[key],
			"anchor changed {key}"
		)
	}
	for key in ["measured", "launch_sha256"] {
		ensure!(
			before["capture_paths"][key].is_object()
				&& before["capture_paths"][key] == after["capture_paths"][key],
			"descriptor changed {key}"
		)
	}
	let a = crate::strix_anchor::cases(before)?;
	let b = crate::strix_anchor::cases(after)?;
	ensure!(a.keys().eq(b.keys()), "different cases");
	let mut evidence = vec![];
	for (key, x) in a {
		let y = b[&key];
		for field in [
			"status",
			"role",
			"fixture_sha256",
			"stdout_sha256",
			"stderr_sha256",
			"launch_sha256",
		] {
			ensure!(x[field] == y[field], "changed {key:?} {field}");
		}
		let which = if x.get("phases").is_some() {
			"boundary"
		} else {
			"image_boundary"
		};
		let marker = witness(x[which].clone())?;
		ensure!(
			x["stable_content"] == y["stable_content"] && x["stable_content"].is_object(),
			"stable evidence changed"
		);
		ensure!(
			marker == witness(y[which].clone())?
				&& x.get("phases").is_some() == y.get("phases").is_some(),
			"changed witness"
		);
		for lane in ["whole", "setup", "execution"] {
			let (u, v) = if lane == "whole" {
				(x, y)
			} else if which == "boundary" {
				(&x["phases"][lane], &y["phases"][lane])
			} else {
				continue;
			};
			same_lane(&u["accounting"], &v["accounting"])?;
			// A phase capture has two raw profiles. Whole accounting is their sum.
			if lane == "whole" && which == "boundary" {
				ensure!(
					u.get("profile").is_none() && v.get("profile").is_none(),
					"extra phase profile"
				);
				evidence.push(json!({"case":key,"lane":lane,"functions":identity(&u["accounting"])?,"calls_from":["setup","execution"],"boundary":identity(&marker)?}));
				continue;
			}
			let counts = calls(&u["profile"])?;
			ensure!(
				!counts.is_empty() && counts == calls(&v["profile"])?,
				"call counts differ {key:?}/{lane}"
			);
			evidence.push(json!({"case":key,"lane":lane,"functions":identity(&u["accounting"])?,"calls":identity(&counts)?,"boundary":identity(&marker)?}));
		}
	}
	Ok(json!({"schema":"nano-recipe-equality-v1","status":"PASS","rows":evidence}))
}

pub fn projection(prior: &Value, current: &Value) -> Result<Value> {
	let mut left = fr::measurement_recipe(prior)?;
	let right = fr::measurement_recipe(current)?;
	let a = &left["tooling"];
	let b = &right["tooling"];
	let mut changes = BTreeMap::new();
	for key in a
		.as_object()
		.context("prior tools")?
		.keys()
		.chain(b.as_object().context("current tools")?.keys())
	{
		if a[key] == b[key] {
			continue;
		}
		ensure!(
			INPUTS.contains(&key.as_str())
				|| matches!(
					key.as_str(),
					"tools/column/cli_symbols.py"
						| "tools/column/fixed_route_vectors.py"
						| "tools/column/ir_pool.py"
						| "rune/tools/xtask/measure/callgrind.py"
				),
			"unreviewed tool change {key}"
		);
		ensure!(
			b[key]
				.as_str()
				.is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
			"missing tool"
		);
		changes.insert(key, json!([a[key], b[key]]));
	}
	ensure!(
		changes.contains_key(&MAP.to_string()),
		"missing map transition"
	);
	let result = json!({"prior_tooling":a,"tooling":b,"diff":changes,"map_sha256":b[MAP],"recipe":right,"slot":identity(&right)?});
	left["tooling"] = b.clone();
	ensure!(
		left == right
			&& prior["build"] == current["build"]
			&& prior["toolchain"] == current["toolchain"],
		"non-tool change"
	);
	Ok(result)
}

fn derive(
	area: &Path,
	root: &Path,
	policy: &Value,
	expected: &Value,
	prior: &Value,
	create: bool,
) -> Result<(Value, Value)> {
	let prev = digest(&root.join(PREVIOUS))?;
	ensure!(
		prev == "248bef85eb26a9047114ef00101673958595202ca76ba33e50e83c5d8e6d70fe"
			&& digest(&root.join("tools/final/nano-anchor-approval.json"))?
				== "ccf19d995613b6c6a8ebcc37dc93d9e3a66bce6ec5b0faebe767b001424edf99",
		"unapproved predecessor"
	);
	let tool = read(&root.join(PREVIOUS))?;
	let dir = directory(area, policy, expected)?;
	ensure!(dir.canonicalize()? == dir, "redirected slot");
	for path in INPUTS {
		ensure!(
			expected["tooling"][path] == digest(&root.join(path))?,
			"unbound runtime helper {path}"
		);
	}
	let receipt = dir.join("RESULT.json");
	let packet = read(&receipt)?;
	let mut approval = projection(&prior["recipe"], expected)?;
	ensure!(
		digest(&root.join(MAP))? == approval["map_sha256"]
			&& std::fs::read(root.join(MAP))? == crate::module_paths::MAP.as_bytes(),
		"wrong map"
	);
	ensure!(
		packet["previous_capture_key"] == tool["previous_capture_key"]
			&& prior["capture_key"] == tool["capture_key"],
		"wrong predecessor"
	);
	let key = &packet["runtime_capture_key"];
	let receipt_hash = digest(&receipt)?;
	let binding = json!({"capture_key":key,"runtime_receipt_sha256":receipt_hash,"publication":tool["publication"]});
	let (capture, _) = runtime_capture(&slot(area, expected)?, policy, "nano", &binding)?;
	ensure!(
		capture["recipe"]["build"] == expected["build"]
			&& capture["recipe"]["toolchain"] == expected["toolchain"]
			&& fr::measurement_recipe(&capture["recipe"])? == fr::measurement_recipe(expected)?,
		"wrong recipe"
	);
	let comparison = equality(prior, &capture, policy)?;
	let file = dir.join("EQUALITY.json");
	if create {
		ensure!(!file.try_exists()?, "occupied equality");
		atomic_json(&file, &comparison)?;
	}
	ensure!(read(&file)? == comparison, "changed equality");
	let fields = json!({"schema":"nano-tool-recipe-v1","host":"nano","publication":tool["publication"],"anchor":policy["anchor"],
 "host_inputs_sha256":identity(&policy["installed_setup"]["outer_reference"]["host_inputs"])?,
 "previous_approval_sha256":prev,"previous_slot":tool["nm_sha256"],"previous_capture_key":tool["capture_key"],"previous_runtime_receipt_sha256":tool["runtime_receipt_sha256"],
 "capture_key":key,"runtime_receipt_sha256":receipt_hash,"anchor_sha256":packet["runtime_capture_sha256"],
 "build_sha256":identity(&expected["build"])?,"toolchain_sha256":identity(&expected["toolchain"])?,
 "launch_sha256":identity(&capture["capture_paths"]["launch_sha256"])?,"measured_sha256":identity(&capture["capture_paths"]["measured"])?,"equality_sha256":digest(&file)?});
	approval
		.as_object_mut()
		.unwrap()
		.extend(fields.as_object().unwrap().clone());
	Ok((capture, approval))
}

pub(crate) fn prepare(area: &Path, root: &Path, dir: &Path) -> Result<()> {
	let policy = read(&root.join(fr::POLICY))?;
	let approval = read(&root.join(PREVIOUS))?;
	let pins = read(&root.join("tools/final/host-tools.json"))?;
	let (nano, _) = runtime_capture(
		area,
		&policy,
		"nano",
		&read(&root.join("tools/final/nano-anchor-approval.json"))?,
	)?;
	let prior_area = crate::strix_anchor::tool_area(area, &pins, &approval, &nano)?;
	let (prior, _) = runtime_capture(&prior_area, &policy, "nano", &approval)?;
	let result = read(&dir.join("RESULT.json"))?;
	let path = Path::new(
		result["runtime_capture_path"]
			.as_str()
			.context("missing runtime capture")?,
	);
	let recipe = &read(&path.join("ANCHOR.json"))?["recipe"];
	ensure!(directory(area, &policy, recipe)? == dir, "wrong slot");
	let (_, value) = derive(area, root, &policy, recipe, &prior, true)?;
	atomic_json(&dir.join("APPROVAL.json"), &value)
}

pub(crate) fn verify(
	area: &Path,
	root: &Path,
	policy: &Value,
	expected: &Value,
	prior: &Value,
	standalone: bool,
) -> Result<Value> {
	let path = root.join(APPROVAL);
	if !standalone {
		crate::gate_inputs::signed_approval(root, APPROVAL)?;
	}
	let (capture, value) = derive(area, root, policy, expected, prior, false)?;
	ensure!(read(&path)? == value, "stale recipe approval");
	Ok(capture)
}
