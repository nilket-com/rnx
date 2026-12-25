//! The approved nano anchor after updates of the host's C library. Each approved
//! transition is a new capture of the same anchor. It proves that only the
//! library's digests and the table that reads its allocator changed, and no count.
use crate::{
	fixed_route as fr,
	pyjson::identity,
	receipt::{atomic_json, digest},
	recipe_anchor::{directory, equality, slot},
	strix_anchor::runtime_capture,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const APPROVAL: &str = "tools/final/nano-runtime-approval.json";
const SOURCE: &str = "tools/final/nano-anchor-approval.json";
const ACCOUNTING: &str = "tools/column/ir_accounting.py";

/// The policy and the measurement recipe that belong to one library.
pub(crate) struct Inputs {
	pub policy: Value,
	pub recipe: Value,
}

fn read(path: &Path) -> Result<Value> {
	serde_json::from_slice(&std::fs::read(path)?)
		.with_context(|| format!("read {}", path.display()))
}

fn show(root: &Path, revision: &str, path: &str) -> Result<Vec<u8>> {
	let output = crate::child::git_command()
		.current_dir(root)
		.args(["show", &format!("{revision}:{path}")])
		.output()?;
	ensure!(output.status.success(), "cannot read {path} of {revision}");
	Ok(output.stdout)
}

/// Today's recipe with the library of `revision`.
fn inputs_at(root: &Path, revision: &str, recipe: &Value) -> Result<Inputs> {
	let policy: Value = serde_json::from_slice(&show(root, revision, fr::POLICY)?)?;
	fr::validate_policy_for(&policy, true)?;
	let mut recipe = recipe.clone();
	recipe["policy"]["outer_host_inputs"] =
		policy["installed_setup"]["outer_reference"]["host_inputs"].clone();
	let table = Sha256::digest(show(root, revision, ACCOUNTING)?);
	recipe["tooling"][ACCOUNTING] = json!(crate::pyjson::hex(&table));
	Ok(Inputs { policy, recipe })
}

/// The part of a recipe that a capture is compared by.
fn compared(recipe: &Value) -> Result<Value> {
	Ok(json!({
		"build": recipe["build"],
		"toolchain": recipe["toolchain"],
		"measurement": fr::measurement_recipe(recipe)?,
	}))
}

fn is_digest(value: &Value) -> bool {
	value
		.as_str()
		.is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What an update of the library changes in a recipe: the digests of the same
/// libraries, and the table of allocator offsets. Anything else is an error.
pub fn transition(before: &Value, after: &Value) -> Result<Value> {
	let (mut before, after) = (compared(before)?, compared(after)?);
	let place = "/measurement/policy/outer_host_inputs/libraries";
	let table = |recipe: &Value| recipe["measurement"]["tooling"][ACCOUNTING].clone();
	let current = after
		.pointer(place)
		.and_then(Value::as_object)
		.context("missing libraries")?;
	let libraries = before
		.pointer_mut(place)
		.and_then(Value::as_object_mut)
		.context("missing libraries")?;
	let mut changed = json!({});
	for (path, digest) in libraries.iter_mut() {
		let to = current.get(path).context("a library is missing")?;
		if digest != to {
			ensure!(is_digest(digest) && is_digest(to), "not a digest: {path}");
			changed[path] = json!([digest, to]);
			*digest = to.clone();
		}
	}
	ensure!(changed != json!({}), "no library changed");
	let accounting = [table(&before), table(&after)];
	ensure!(
		accounting.iter().all(is_digest),
		"not a digest: {ACCOUNTING}"
	);
	before["measurement"]["tooling"][ACCOUNTING] = table(&after);
	ensure!(before == after, "the recipe changed beside the library");
	Ok(json!({"libraries": changed, "accounting": accounting}))
}

/// The transitions that a signed implementation approved, oldest first.
pub(crate) struct Chain {
	entries: Vec<Value>,
	inputs: Vec<Inputs>,
}

impl Chain {
	pub(crate) fn read(root: &Path, policy: &Value, recipe: &Value) -> Result<Self> {
		let approval = read(&root.join(APPROVAL))?;
		let entries = approval
			.as_array()
			.context("runtime approval is not a list")?
			.clone();
		let revisions = entries
			.iter()
			.map(|entry| entry["before"].as_str().context("missing revision"))
			.collect::<Result<Vec<_>>>()?;
		let mut inputs = revisions
			.into_iter()
			.map(|revision| inputs_at(root, revision, recipe))
			.collect::<Result<Vec<_>>>()?;
		inputs.push(Inputs {
			policy: policy.clone(),
			recipe: recipe.clone(),
		});
		Ok(Self { entries, inputs })
	}

	/// The inputs before the first transition.
	pub(crate) fn first(&self) -> &Inputs {
		&self.inputs[0]
	}

	/// Checks each transition from `capture` on. Returns the last capture.
	pub(crate) fn verify(
		&self,
		area: &Path,
		root: &Path,
		mut capture: Value,
		standalone: bool,
	) -> Result<Value> {
		if !standalone {
			crate::approval_origin::list(root, APPROVAL)?;
		}
		for (entry, inputs) in self.entries.iter().zip(self.inputs.windows(2)) {
			let (next, value) = link(area, root, entry, &capture, inputs, false)?;
			ensure!(value == *entry, "stale runtime approval");
			capture = next;
		}
		Ok(capture)
	}
}

/// Proves that `capture` repeats `prior` in all but the library.
fn proven(prior: &Value, capture: &Value, inputs: &[Inputs]) -> Result<(Value, Value)> {
	let [before, after] = inputs else {
		anyhow::bail!("a transition has two sides");
	};
	ensure!(
		compared(&prior["recipe"])? == compared(&before.recipe)?
			&& compared(&capture["recipe"])? == compared(&after.recipe)?,
		"wrong recipe"
	);
	let changes = transition(&prior["recipe"], &capture["recipe"])?;
	let comparison = equality(prior, capture, [&before.policy, &after.policy])?;
	Ok((changes, comparison))
}

/// One transition with its files. `approval` names the revision before it and
/// the receipt and the key of its capture.
fn link(
	area: &Path,
	root: &Path,
	approval: &Value,
	prior: &Value,
	inputs: &[Inputs],
	create: bool,
) -> Result<(Value, Value)> {
	let after = inputs.last().context("missing inputs")?;
	let dir = directory(area, &after.policy, &after.recipe)?;
	ensure!(dir.canonicalize()? == dir, "redirected slot");
	let receipt = dir.join("RESULT.json");
	let packet = read(&receipt)?;
	let source = read(&root.join(SOURCE))?;
	ensure!(
		packet["previous_capture_key"].is_string()
			&& packet["previous_capture_key"] == source["previous_capture_key"]
			&& packet["before"] == approval["before"],
		"the capture is of another anchor or transition"
	);
	let binding = json!({
		"publication": source["publication"],
		"capture_key": approval["capture_key"],
		"runtime_receipt_sha256": approval["runtime_receipt_sha256"],
	});
	let area = slot(area, &after.recipe)?;
	let (capture, _) = runtime_capture(&area, &after.policy, "nano", &binding)?;
	let (changes, comparison) = proven(prior, &capture, inputs)?;
	let file = dir.join("EQUALITY.json");
	if create {
		ensure!(!file.try_exists()?, "occupied equality");
		atomic_json(&file, &comparison)?;
	}
	ensure!(read(&file)? == comparison, "changed equality");
	let mut value = binding;
	value["before"] = approval["before"].clone();
	value["previous_capture_key"] = prior["capture_key"].clone();
	value["recipe_sha256"] = json!(identity(&compared(&after.recipe)?)?);
	value["changes"] = changes;
	value["equality_sha256"] = json!(digest(&file)?);
	Ok((capture, value))
}

/// Writes the approval list with one more transition: from the library of the
/// published baseline to the capture that was just made in `dir`.
pub(crate) fn prepare(area: &Path, root: &Path, dir: &Path) -> Result<()> {
	let policy = read(&root.join(fr::POLICY))?;
	let packet = read(&dir.join("RESULT.json"))?;
	let path = packet["runtime_capture_path"]
		.as_str()
		.context("missing runtime capture")?;
	let recipe = read(&Path::new(path).join("ANCHOR.json"))?["recipe"].clone();
	ensure!(directory(area, &policy, &recipe)? == dir, "wrong slot");
	let baseline = packet["before"].as_str().context("missing baseline")?;
	let before = inputs_at(root, baseline, &recipe)?;
	let chain = Chain::read(root, &before.policy, &before.recipe)?;
	let prior = crate::strix_anchor::recipe_capture(area, root, chain.first(), false, true)?.0;
	let prior = chain.verify(area, root, prior, true)?;
	let after = Inputs { policy, recipe };
	let approval = json!({
		"before": baseline,
		"capture_key": packet["runtime_capture_key"],
		"runtime_receipt_sha256": digest(&dir.join("RESULT.json"))?,
	});
	let (_, value) = link(area, root, &approval, &prior, &[before, after], true)?;
	let mut entries = chain.entries;
	entries.push(value);
	atomic_json(&dir.join("APPROVAL.json"), &entries)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sha(digit: &str) -> String {
		digit.repeat(64)
	}

	fn recipe() -> Value {
		json!({
			"cpu": "nano", "environment": {}, "run_environment": {}, "valgrind": "pin",
			"fixtures": {}, "build": [], "toolchain": {},
			"policy": {"schema": 2, "outer_host_inputs": {
				"guest_pid": 2, "libraries": {"/lib/libc": sha("a"), "/lib/libm": sha("b")},
			}},
			"tooling": {ACCOUNTING: sha("c"), "nm": "pin"},
		})
	}

	#[test]
	fn a_transition_changes_the_library_and_nothing_else() {
		let before = recipe();
		let mut after = before.clone();
		let libraries = "/policy/outer_host_inputs/libraries";
		after.pointer_mut(libraries).unwrap()["/lib/libc"] = json!(sha("d"));
		after["tooling"][ACCOUNTING] = json!(sha("e"));
		assert_eq!(
			transition(&before, &after).unwrap(),
			json!({"libraries": {"/lib/libc": [sha("a"), sha("d")]},
				"accounting": [sha("c"), sha("e")]})
		);
		assert!(transition(&before, &before).is_err());
		let mut table = before.clone();
		table["tooling"][ACCOUNTING] = json!(sha("e"));
		assert!(transition(&before, &table).is_err());
		for (path, value) in [
			("/cpu", json!("strix")),
			("/environment", json!({"A": "1"})),
			("/run_environment", json!({"A": "1"})),
			("/valgrind", json!("other")),
			("/fixtures", json!({"loops": "other"})),
			("/build", json!(["--other"])),
			("/toolchain", json!({"rustc": "other"})),
			("/policy/schema", json!(3)),
			("/policy/outer_host_inputs/guest_pid", json!(3)),
			(libraries, json!({"/lib/libc": sha("d")})),
			(libraries, json!({"/lib/libc": "d", "/lib/libm": sha("b")})),
			(
				libraries,
				json!({"/lib/libc": sha("d"), "/lib/libm": sha("b"), "/lib/libz": sha("f")}),
			),
			("/tooling/nm", json!("other")),
			("/tooling", json!({ACCOUNTING: sha("e")})),
			("/tooling", json!({ACCOUNTING: null, "nm": "pin"})),
		] {
			let mut changed = after.clone();
			*changed.pointer_mut(path).unwrap() = value;
			assert!(transition(&before, &changed).is_err(), "{path}");
		}
	}

	fn updated() -> Value {
		let mut recipe = recipe();
		recipe["policy"]["outer_host_inputs"]["libraries"]["/lib/libc"] = json!(sha("d"));
		recipe["tooling"][ACCOUNTING] = json!(sha("e"));
		recipe
	}

	fn inputs() -> [Inputs; 2] {
		let kernels = (0..8).map(|n| format!("kernel {n}")).collect::<Vec<_>>();
		[recipe(), updated()].map(|recipe| Inputs {
			policy: json!({"schema": 1, "anchor": "anchor", "kernels": kernels,
			"modes": ["off", "on"], "sizes": [1, 5],
			"installed_setup": {"outer_reference": {
				"host_inputs": recipe["policy"]["outer_host_inputs"],
			}}}),
			recipe,
		})
	}

	fn capture(inputs: &Inputs, profile: &Path) -> Value {
		let mut records = Vec::new();
		for kind in inputs.policy["kernels"].as_array().unwrap() {
			for policy in ["off", "on"] {
				for n in [1, 5] {
					records.push(json!({"kind": kind, "policy": policy, "n": n,
						"status": "PASS", "role": "baseline", "profile": profile,
						"fixture_sha256": "f", "launch_sha256": "l",
						"stdout_sha256": "o", "stderr_sha256": "e",
						"stable_content": {"config_sha256": "c"},
						"image_boundary": {"input_threads": {"(1, 2, 0)": {"seed_returns": 1}}},
						"accounting": {"rnx_Ir": 9, "other_Ir": 1, "dynamic_Ir": 2, "total_Ir": 12,
							"rnx_functions": {"a": 5, "b": 4}, "other_functions": {"c": 1},
							"dynamic_functions": {"d": 2}}}));
				}
			}
		}
		json!({"status": "PASS", "revision": "anchor", "recipe": inputs.recipe,
			"binary_sha256": "b", "records": records,
			"measurement_policy_sha256":
				identity(&fr::measurement_policy(&inputs.policy).unwrap()).unwrap(),
			"capture_paths": {"measured": {}, "launch_sha256": {}}})
	}

	#[test]
	fn a_transition_refuses_any_case_that_differs() {
		let name = |tail: &str| {
			std::env::temp_dir().join(format!("{}{tail}", crate::receipt::invocation_id()))
		};
		let (profile, other) = (name("-a"), name("-b"));
		std::fs::write(&profile, "fn=(1) a\ncfn=(2) b\ncalls=3 0\n").unwrap();
		std::fs::write(&other, "fn=(1) a\ncfn=(2) b\ncalls=4 0\n").unwrap();
		let inputs = inputs();
		let prior = capture(&inputs[0], &profile);
		let next = capture(&inputs[1], &profile);
		let accepted = proven(&prior, &next, &inputs);
		let mut wrong = Vec::new();
		for at in 0..32 {
			for (path, value) in [
				("/accounting/rnx_functions", json!({"a": 4, "b": 5})),
				("/accounting/dynamic_functions", json!({"e": 2})),
				(
					"/accounting",
					json!({"rnx_Ir": 9, "other_Ir": 1, "dynamic_Ir": 3, "total_Ir": 13,
					"rnx_functions": {"a": 5, "b": 4}, "other_functions": {"c": 1},
					"dynamic_functions": {"d": 3}}),
				),
				("/profile", json!(other)),
				("/stdout_sha256", json!("other")),
				("/launch_sha256", json!("other")),
				("/stable_content/config_sha256", json!("other")),
				(
					"/image_boundary/input_threads/(1, 2, 0)/seed_returns",
					json!(2),
				),
				("/n", json!(7)),
			] {
				let mut changed = next.clone();
				*changed["records"][at].pointer_mut(path).unwrap() = value;
				if proven(&prior, &changed, &inputs).is_ok() {
					wrong.push((at, path));
				}
			}
		}
		let mut lost = next.clone();
		lost["records"].as_array_mut().unwrap().pop();
		let lost = proven(&prior, &lost, &inputs);
		let mut image = next.clone();
		image["binary_sha256"] = json!("other");
		let image = proven(&prior, &image, &inputs);
		let mut policy = next.clone();
		policy["measurement_policy_sha256"] = prior["measurement_policy_sha256"].clone();
		let policy = proven(&prior, &policy, &inputs);
		// The capture of the earlier library cannot stand for the new one.
		let earlier = proven(&prior, &prior, &inputs);
		std::fs::remove_file(profile).unwrap();
		std::fs::remove_file(other).unwrap();
		assert_eq!(
			accepted.unwrap().0["accounting"],
			json!([sha("c"), sha("e")])
		);
		assert_eq!(wrong, []);
		assert!(lost.is_err() && image.is_err() && policy.is_err() && earlier.is_err());
	}

	#[test]
	fn a_link_is_bound_to_its_receipt_its_key_and_its_revision() {
		let area = std::env::temp_dir().join(crate::receipt::invocation_id());
		let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let inputs = inputs();
		let dir = directory(&area, &inputs[1].policy, &inputs[1].recipe).unwrap();
		std::fs::create_dir_all(&dir).unwrap();
		let source = read(&root.join(SOURCE)).unwrap();
		atomic_json(&dir.join("HOST.json"), &json!({"host": "nano"})).unwrap();
		let receipt = dir.join("RESULT.json");
		atomic_json(
			&receipt,
			&json!({
				"status": "PASS", "publication_eligible": false, "before": "revision",
				"previous_capture_key": source["previous_capture_key"],
				"anchor_publication": source["publication"],
				"runtime_capture_path": dir.join("capture/anchor"),
				"runtime_capture_key": "key",
				"host_sha256": digest(&dir.join("HOST.json")).unwrap(),
			}),
		)
		.unwrap();
		let approval = json!({"before": "revision", "capture_key": "key",
			"runtime_receipt_sha256": digest(&receipt).unwrap()});
		let refusal = |field: &str| {
			let mut approval = approval.clone();
			approval[field] = json!("other");
			let prior = json!({"recipe": inputs[0].recipe});
			let result = link(&area, &root, &approval, &prior, &inputs, false);
			result.unwrap_err().to_string()
		};
		let found = ["before", "runtime_receipt_sha256", "capture_key"].map(refusal);
		std::fs::remove_dir_all(&area).unwrap();
		assert_eq!(
			found,
			[
				"the capture is of another anchor or transition",
				"nano runtime anchor receipt differs from approval",
				"invalid nano runtime anchor qualification",
			]
		);
	}
}
