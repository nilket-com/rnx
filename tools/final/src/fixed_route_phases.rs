//! Direct phase evidence and the independently frozen setup allowances.
use super::{at, count};
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};

pub(super) const TABLE_DIGEST: &str =
	"63b2eebead7cae916d19f17f741c3c2244e1b517e5ec00e63df7c51aa2d9aabc";

fn integer(value: &Value) -> Result<i128> {
	count(value).context("invalid phase instruction count")
}

fn partitions(value: &Value) -> Result<[i128; 4]> {
	let mut counts = [0; 4];
	for (n, key) in counts
		.iter_mut()
		.zip(["rnx_Ir", "other_Ir", "dynamic_Ir", "total_Ir"])
	{
		*n = integer(at(value, key)?)?;
	}
	ensure!(
		counts[0] + counts[1] + counts[2] == counts[3],
		"phase partitions differ from total"
	);
	Ok(counts)
}

pub(crate) fn validate_setup_context(row: &Value, policy: &Value) -> Result<()> {
	let kind = row["kind"].as_str().context("phase kernel")?;
	let size = row["n"].as_u64().context("phase size")?.to_string();
	let mode = row["policy"].as_str().context("capture mode")?;
	let installed = row.get("dispatch").is_some();
	if installed {
		ensure!(
			row["dispatch"].get("host_inputs")
				== policy["installed_setup"]["outer_reference"].get("host_inputs"),
			"installed loader or guest PID differs from the outer reference"
		);
		let reference = policy["installed_setup"].get("stack_query");
		let observed = row["dispatch"].get("stack_query");
		ensure!(
			reference.is_some() == observed.is_some(),
			"incompatible outer stack-query window"
		);
		if let (Some(reference), Some(observed)) = (reference, observed) {
			let before = observed["native_before_stack"]
				.as_u64()
				.context("missing native stack map")?;
			ensure!(
				before > 0 && reference[mode]["native_before_stack"].as_u64() == Some(before),
				"native mappings before stack differ"
			);
			net(&row["dispatch"], Some(observed), "T")?;
			net(&row["dispatch"], Some(observed), "W")?;
			ensure!(
				integer(&observed["W"])? <= integer(&observed["T"])?
					&& integer(&observed["T"])? > 0,
				"invalid excluded stack work"
			);
		}
		ensure!(
			row["dispatch"]["launch_sha256"].is_string()
				&& row["dispatch"]["launch_sha256"]
					== policy["installed_setup"]["outer_launch_sha256"][mode],
			"incomparable installed outer launch"
		);
	}
	let table = if installed {
		"installed_setup"
	} else {
		"native_setup"
	};
	let required = policy[table]["launch_sha256"][mode]
		.as_str()
		.context("missing frozen setup launch")?;
	let actual = row["launch_sha256"].as_str().unwrap_or("missing");
	ensure!(
		actual == required,
		"incomparable native setup capture for {kind} size {size}: argv paths, working directory or ordered environment differ from the setup reference (expected {required}, observed {actual})"
	);
	Ok(())
}

/// Confirm the observer saw complete returns and one timeline across phase boundaries.
pub(super) fn validate_inputs(row: &Value, meter: &Value) -> Result<()> {
	let proof = &row[if row["policy"] == "on" {
		"boundary"
	} else {
		"image_boundary"
	}];
	ensure!(
		proof.get("meter") == Some(meter)
			&& proof["status"] == "PASS"
			&& proof["exit"] == 0
			&& proof["errors"] == json!([]),
		"guest input observer did not complete"
	);
	let owner = if proof.get("engine").is_some() {
		"/run/rnx-route/libengine_image.so"
	} else {
		"/run/rnx-route/rnx"
	};
	let mut seeds = 0;
	let mut reads = 0;
	for thread in proof["input_threads"]
		.as_object()
		.context("missing measured threads")?
		.values()
	{
		let seed = integer(&thread["seed_returns"])?;
		let clock = integer(&thread["clock_returns"])?;
		ensure!(
			thread["image"] == owner
				&& integer(&thread["seed_entries"])? == seed
				&& seed <= 1
				&& integer(&thread["clock_entries"])? == clock,
			"unpaired guest input"
		);
		seeds += seed;
		reads += clock;
	}
	ensure!(
		seeds != 0 && reads != 0 && integer(&proof["clock"]["reads"])? == reads,
		"missing guest input"
	);
	let phases = proof["clock"]["phases"]
		.as_object()
		.context("missing guest clock phases")?;
	let epoch = integer(&meter["epoch_ns"])?;
	let tick = integer(&meter["tick_ns"])?;
	let mut elapsed = 0;
	for name in ["before", "setup", "execution", "after"] {
		if let Some(period) = phases.get(name) {
			let n = integer(&period["count"])?;
			ensure!(
				n > 0
					&& n <= reads - elapsed
					&& integer(&period["first"])? == epoch + elapsed * tick,
				"invalid first guest tick"
			);
			elapsed += n;
			ensure!(
				integer(&period["last"])? == epoch + (elapsed - 1) * tick,
				"invalid last guest tick"
			);
		}
	}
	ensure!(elapsed == reads, "clock timeline does not cover all reads");
	Ok(())
}

pub(super) fn validate_row(row: &Value, policy: &Value) -> Result<()> {
	if let Some(meter) = policy.get("meter") {
		validate_inputs(row, meter)?;
		ensure!(
			row["valgrind_sha256"]
				.as_str()
				.is_some_and(|s| s.len() == 64),
			"missing Valgrind log"
		);
	}
	validate_setup_context(row, policy)?;
	if row["policy"] == "off" {
		ensure!(
			row.get("phases").is_none() && row.get("boundary").is_none(),
			"native-off phase evidence"
		);
		return Ok(());
	}
	let kind = row["kind"].as_str().context("phase kernel")?;
	let n = match row["n"].as_u64() {
		Some(1) => 0,
		Some(5) => 1,
		_ => anyhow::bail!("phase size"),
	};
	let frozen = &policy["native_setup"]["kernels"][kind]["fixtures"][n];
	ensure!(
		frozen == &json!([row["fixture_sha256"], row["stdout_sha256"]]),
		"phase fixture/output differs from calibration"
	);
	let parts = at(row, "phases")?;
	ensure!(
		parts.as_object().is_some_and(|p| p.len() == 2),
		"expected two phases"
	);
	let a = partitions(&parts["setup"]["accounting"])?;
	let b = partitions(&parts["execution"]["accounting"])?;
	let whole = partitions(&row["accounting"])?;
	ensure!(
		(0..4).all(|i| a[i] + b[i] == whole[i]),
		"phase counts do not reconstruct whole"
	);
	let boundary = at(row, "boundary")?;
	let symbol = boundary["split"].as_str().context("missing phase split")?;
	ensure!(
		boundary["status"] == "PASS"
			&& boundary["armed"] == true
			&& boundary["entries"] == 1
			&& boundary["returns"] == 1
			&& boundary["exit"] == 0
			&& boundary["errors"] == json!([])
			&& boundary["thread"]
				.as_array()
				.is_some_and(|t| t.len() == 3 && t.iter().all(Value::is_u64))
			&& split_cost(symbol, &parts["execution"]["accounting"]["rnx_functions"]).is_ok(),
		"invalid invocation boundary evidence"
	);
	Ok(())
}

// Frozen and current outer totals both retain the raw cost. Deduct only
// the independently observed stack query when scoring the installed window.
fn net(raw: &Value, query: Option<&Value>, metric: &str) -> Result<i128> {
	let before = integer(&raw[metric])?;
	let excluded = query.map(|q| integer(&q[metric])).transpose()?.unwrap_or(0);
	ensure!(before >= excluded, "stack query exceeds outer window");
	Ok(before - excluded)
}

fn outer_reference(installed: &Value, mode: &str, metric: &str) -> Result<i128> {
	let reference = installed
		.get("outer_reference")
		.unwrap_or(&installed["outer"]);
	net(
		&reference[mode],
		installed.get("stack_query").map(|q| &q[mode]),
		metric,
	)
}

fn measure(row: &Value, phase: &str, metric: &str) -> Result<i128> {
	let a = &row["phases"][phase]["accounting"];
	let inner = if metric == "T" {
		integer(&a["total_Ir"])?
	} else {
		integer(&a["rnx_Ir"])? + integer(&a["other_Ir"])?
	};
	let outer = if phase == "setup"
		&& let Some(dispatch) = row.get("dispatch")
	{
		net(dispatch, dispatch.get("stack_query"), metric)?
	} else {
		0
	};
	Ok(inner + outer)
}

/// Keep the native-off whole-window gate and score the separate outer process.
pub(super) fn score_off_dispatch(
	whole: &mut Value,
	base: [&Value; 2],
	candidate: [&Value; 2],
	policy: &Value,
	limit: i128,
) -> Result<()> {
	let metric = whole["metric"].as_str().context("metric")?;
	let installed = &policy["installed_setup"];

	let mut checks = Vec::new();
	let mut passed = whole["pass_all"] == true;
	for (baseline, current) in base.into_iter().zip(candidate) {
		let before = if limit == 10 || baseline.get("dispatch").is_none() {
			outer_reference(installed, "off", metric)?
		} else {
			net(
				&baseline["dispatch"],
				baseline["dispatch"].get("stack_query"),
				metric,
			)?
		};
		let after = net(
			&current["dispatch"],
			current["dispatch"].get("stack_query"),
			metric,
		)?;
		let allowance = before * limit / 1000;
		let pass = after - before <= allowance;
		checks.push(json!({"before":before,"after":after,"allowance":allowance,"pass":pass}));
		passed &= pass;
	}
	whole["dispatch_levels"] = json!(checks);
	whole["pass_all"] = json!(passed);
	Ok(())
}

/// The setup window consists of the outer launcher excluding its stack query,
/// plus the directly observed inner setup. Only this loader object's self
/// instructions in those same windows belong to the loader budget.
fn setup_loader(row: &Value, obs: &Value, loader: &str) -> Option<i128> {
	let dispatch = &row["dispatch"];
	if obs["query_sha256"].as_str()?.len() != 64 || obs["query_sha256"] != dispatch["query_sha256"]
	{
		return None;
	}
	let outer = count(&obs["outer_Ir"])?;
	let query = count(&obs["query_Ir"])?;
	let inner = &row["phases"]["setup"]["accounting"];
	let mut functions = inner["dynamic_functions"]
		.as_object()?
		.iter()
		.filter(|(name, _)| {
			name.split_once("::")
				.is_some_and(|(object, _)| object == loader)
		});
	let mut inner_loader = count(functions.next()?.1)?;
	for (_, cost) in functions {
		inner_loader += count(cost)?;
	}
	if outer == 0
		|| query > outer
		|| query > count(&dispatch["stack_query"]["T"])? - count(&dispatch["stack_query"]["W"])?
		|| outer > count(&dispatch["T"])? - count(&dispatch["W"])?
		|| inner_loader > count(&inner["dynamic_Ir"])?
	{
		return None;
	}
	Some(outer - query + inner_loader)
}

/// Installed dispatch is measured once per image and mode. Both size rows
/// must carry that observation and their own independently bound inner launch.
fn relocation_levels(
	inputs: [[&Value; 2]; 2],
	policy: &Value,
	kind: &str,
	raw: [i128; 2],
	allowance: i128,
) -> Option<Value> {
	let rule = policy.get("relative_relocations")?;
	let loader = rule["loader"].as_str()?;
	let split_loader = rule["version"] == 2;
	let installed = &policy["installed_setup"];
	let mut counts = [[0i128; 2]; 2];
	let mut costs = [[0i128; 2]; 2];
	for (side, rows) in inputs.iter().enumerate() {
		for (index, row) in rows.iter().enumerate() {
			let dispatch = &row["dispatch"];
			let obs = dispatch.get("relative_relocations")?;
			let desc = row.get("relocation_images")?;
			crate::fixed_route_images::validate(desc, &desc["runner"]["sha256"]).ok()?;
			desc.get("installed")?;
			desc.get("engine")?;
			if obs["version"] != rule["version"]
				|| obs["loader_sha256"] != rule["sha256"]
				|| dispatch["host_inputs"]["libraries"][loader] != rule["sha256"]
				|| obs["profile_sha256"].as_str()?.len() != 64
				|| obs["profile_sha256"] != dispatch["profile_sha256"]
				|| obs["launch_sha256"] != installed["outer_launch_sha256"]["on"]
				|| obs["launch_sha256"] != dispatch["launch_sha256"]
				|| row["launch_sha256"] != installed["launch_sha256"]["on"]
				|| row["policy"] != "on"
				|| row["kind"] != kind
				|| row["n"] != [1, 5][index]
				|| obs["artifacts"] != row["relocation_images"]
				|| obs["artifacts"] != rows[0]["dispatch"]["relative_relocations"]["artifacts"]
				|| (split_loader && obs != &rows[0]["dispatch"]["relative_relocations"])
				|| obs["artifacts"]["engine"] != row["boundary"]["engine"]["artifact"]
			{
				return None;
			}
			counts[side][index] = count(&obs["count"])?;
			costs[side][index] = if split_loader {
				setup_loader(row, obs, loader)?
			} else {
				if obs["symbol"] != format!("{loader}::{}", rule["symbol"].as_str()?) {
					return None;
				}
				count(&obs["self_Ir"])?
			};
			if !split_loader && costs[side][index] > count(&dispatch["T"])? {
				return None;
			}
		}
	}
	let added = counts[1][0] - counts[0][0];
	if counts.iter().any(|pair| pair[0] != pair[1]) {
		return None;
	}
	let loader_delta = [costs[1][0] - costs[0][0], costs[1][1] - costs[0][1]];
	let residual = [raw[0] - loader_delta[0], raw[1] - loader_delta[1]];
	if split_loader {
		let limit = count(&policy["per_record_per_mille"])?;
		let loader_allowance = costs[0].map(|base| base * limit / 1000);
		let levels =
			[0, 1].map(|i| loader_delta[i] <= loader_allowance[i] && residual[i] <= allowance);
		return Some(
			json!({"version":2,"added":added,"raw":raw,"before":costs[0],"after":costs[1],
			"loader":loader_delta,"allowance":loader_allowance,"residual":residual,"level_pass":levels,"pass":levels.iter().all(|&p| p)}),
		);
	}
	let unit = count(&rule["unit_Ir"])?;
	let max = count(&rule["max_added"])?;
	let pass = (1..=max).contains(&added)
		&& loader_delta == [added * unit; 2]
		&& raw.into_iter().all(|n| n <= allowance.max(unit * max))
		&& residual.into_iter().all(|n| n <= allowance);
	Some(json!({"version":rule["version"],"added":added,"raw":raw,
		"loader":loader_delta,"residual":residual,"pass":pass}))
}

pub(super) fn score_row(
	whole: &mut Value,
	inputs: [[&Value; 2]; 2],
	policy: &Value,
	limit: i128,
) -> Result<()> {
	let metric = whole["metric"].as_str().context("metric")?;
	let kind = whole["kind"].as_str().context("kernel")?;
	let budget = &policy["native_setup"]["kernels"][kind][metric];
	let cumulative = limit == 10;
	let scope = if cumulative {
		"cumulative"
	} else {
		"per_record"
	};
	let mut passed = whole["growth_pass"] == true && (!cumulative || whole["level_pass"] == true);
	let whole_level_scored = cumulative;
	let mut phases = json!({});
	for phase in ["setup", "execution"] {
		let pair = |i: usize| -> Result<[i128; 2]> {
			Ok([
				measure(inputs[i][0], phase, metric)?,
				measure(inputs[i][1], phase, metric)?,
			])
		};
		let installed = inputs[1][0].get("dispatch").is_some();
		let migration = installed && inputs[0][0].get("dispatch").is_none();
		let reference = if installed {
			&policy["installed_setup"]["kernels"][kind][metric]
		} else {
			&budget["reference"]
		};
		let [b1, b5] = if phase == "setup" && (cumulative || migration) {
			// The 0324 per-kernel total includes its raw outer window.
			// Preserve that kernel's inner cost when replacing only the outer component.
			let outer_change = if installed {
				let setup = &policy["installed_setup"];
				outer_reference(setup, "on", metric)? - integer(&setup["outer"]["on"][metric])?
			} else {
				0
			};
			[
				integer(&reference[0])? + outer_change,
				integer(&reference[1])? + outer_change,
			]
		} else {
			pair(0)?
		};
		let [c1, c5] = pair(1)?;
		let mut checks = Vec::new();
		for (axis, before, after) in [
			("size1", b1, c1),
			("size5", b5, c5),
			("growth", b5 - b1, c5 - c1),
		] {
			if phase == "execution" && axis == "size1" {
				continue;
			}
			let allowance = if phase == "setup" {
				integer(&budget[scope][if axis == "growth" { "growth" } else { "level" }])?
			} else {
				ensure!(before > 0, "invalid execution denominator");
				before * limit / 1000
			};
			let delta = after - before;
			let pass = delta <= allowance;
			checks.push(json!({"axis":axis,"before":before,"after":after,"delta":delta,"allowance":allowance,"pass":pass}));
		}
		if !cumulative
			&& phase == "setup"
			&& metric == "T"
			&& installed
			&& !migration
			&& (policy["relative_relocations"]["version"] == 2
				|| checks[0]["pass"] == false
				|| checks[1]["pass"] == false)
			&& let Some(observation) = relocation_levels(
				inputs,
				policy,
				kind,
				[c1 - b1, c5 - b5],
				integer(&budget[scope]["level"])?,
			) {
			if let Some(levels) = observation["level_pass"].as_array() {
				for (check, pass) in checks[..2].iter_mut().zip(levels) {
					check["ordinary_pass"] = check["pass"].clone();
					check["pass"] = pass.clone();
				}
			} else if observation["pass"] == true {
				for check in &mut checks[..2] {
					check["ordinary_pass"] = check["pass"].clone();
					check["pass"] = json!(true);
				}
			}
			phases["relative_relocations"] = observation;
		}
		passed &= checks.iter().all(|check| check["pass"] == true);
		phases[phase] = json!(checks);
	}
	whole["phases"] = phases;
	whole["whole_level_scored"] = json!(whole_level_scored);
	whole["pass_all"] = json!(passed);
	Ok(())
}

pub fn split_cost(symbol: &str, table: &Value) -> Result<u64, &'static str> {
	let roots = crate::module_paths::rows()?[0];
	let side = roots
		.iter()
		.position(|r| {
			symbol.starts_with(&format!("<rune::{r}::execute::Executor>::invoke_args::<"))
		})
		.ok_or("incorrect-split")?;
	if !symbol.ends_with(">::{closure#0}")
		|| symbol.contains(&format!("rune::{}::", roots[1 - side]))
	{
		return Err("incorrect-split");
	}
	let cost = table[symbol].as_u64().ok_or("incorrect-split")?;
	if cost == 0 {
		return Err("zero-split");
	}
	Ok(cost)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(setup: i64, execution: i64) -> Value {
		let account = |n| json!({"total_Ir":n,"rnx_Ir":n,"other_Ir":0,"dynamic_Ir":0});
		json!({"phases":{"setup":{"accounting":account(setup)},"execution":{"accounting":account(execution)}}})
	}

	fn samples(policy: &Value, added: u32, unrelated: u32) -> [Value; 2] {
		let rule = &policy["relative_relocations"];
		let setup = &policy["installed_setup"];
		let loader = rule["loader"].as_str().unwrap();
		[1, 5].map(|size| {
			let mut r = row(126103, 100000 * size);
			let image = json!({"version":2,"target":"x86_64-unknown-linux-gnu",
				"installed":{"path":"/run/rnx-route/installed","sha256":format!("{added:064x}")},
				"engine":{"path":"/run/rnx-route/libengine_image.so","sha256":"e".repeat(64)},
				"runner":{"path":"/run/rnx-route/rnx","sha256":"a".repeat(64)}});
			r["kind"] = json!("shared_rows");
			r["policy"] = json!("on");
			r["n"] = json!(size);
			r["relocation_images"] = image.clone();
			r["boundary"] = json!({"engine":{"artifact":image["engine"]}});
			r["launch_sha256"] = setup["launch_sha256"]["on"].clone();
			let launch = &setup["outer_launch_sha256"]["on"];
			let profile = format!("{unrelated:064x}");
			r["dispatch"] = json!({"launch_sha256": launch, "profile_sha256":profile,
				"T":745474+12*added+unrelated, "host_inputs":{"libraries":{(loader):rule["sha256"]}},
				"relative_relocations":{"version":1,"count":31573+added,"self_Ir":431120+12*added,
					"artifacts":image,"loader_sha256":rule["sha256"],
					"symbol":format!("{loader}::_dl_relocate_object_no_relro"),"launch_sha256":launch,"profile_sha256":profile}});
			r
		})
	}
	fn check(a: &[Value; 2], b: &[Value; 2], policy: &Value, limit: i128) -> Value {
		let mut v = json!({"kind":"shared_rows","mode":"on","metric":"T","level_pass":true,"growth_pass":true});
		score_row(&mut v, [a.each_ref(), b.each_ref()], policy, limit).unwrap();
		v
	}

	#[test]
	fn loader_and_remaining_setup_have_independent_limits() {
		let policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		let loader = policy["relative_relocations"]["loader"].as_str().unwrap();
		let pair = |loader_delta: i64, other: i64| {
			let mut rows = samples(&policy, 0, 0);
			for row in &mut rows {
				let d = &mut row["dispatch"];
				let proof = &mut d["relative_relocations"];
				proof["version"] = json!(2);
				proof["count"] = json!(31573 + if loader_delta == 0 { 0 } else { 10 });
				proof["outer_Ir"] = json!(20005 + loader_delta);
				proof["query_Ir"] = json!(10);
				proof["query_sha256"] = json!("c".repeat(64));
				d["query_sha256"] = json!("c".repeat(64));
				d["stack_query"] = json!({"T":10,"W":0});
				d["T"] = json!(745474 + loader_delta + other);
				d["W"] = json!(5000);
				let a = &mut row["phases"]["setup"]["accounting"];
				a["dynamic_functions"] = json!({(format!("{loader}::resolver")):5});
				a["dynamic_Ir"] = json!(5);
				a["total_Ir"] = json!(126108);
			}
			rows
		};
		let base = pair(0, 0);
		for (load, product, expected) in [
			(100, 11, true),
			(101, 0, false),
			(0, 12, false),
			(110, -110, false),
			(-50, 12, false),
		] {
			let result = check(&base, &pair(load, product), &policy, 5);
			assert_eq!(result["pass_all"], expected, "{result}");
			let split = &result["phases"]["relative_relocations"];
			assert_eq!(split["before"], json!([20000, 20000]));
			assert_eq!(split["allowance"], json!([100, 100]));
			assert_eq!(split["residual"], json!([product, product]));
		}
		for key in ["loader_sha256", "outer_Ir", "query_sha256"] {
			let mut broken = pair(100, 0);
			broken[1]["dispatch"]["relative_relocations"]
				.as_object_mut()
				.unwrap()
				.remove(key);
			let result = check(&base, &broken, &policy, 5);
			assert_eq!(result["pass_all"], false, "{key}");
			assert!(result["phases"].get("relative_relocations").is_none());
		}
		let mut absent = pair(100, 0);
		absent[1]["phases"]["setup"]["accounting"]["dynamic_functions"] =
			json!({"/another/ld-linux-x86-64.so.2::resolver": 5});
		let result = check(&base, &absent, &policy, 5);
		assert_eq!(result["pass_all"], false);
		assert!(result["phases"].get("relative_relocations").is_none());
	}

	// The counts are the 0337 link plants measured on the published 0336 PIE.
	#[test]
	fn only_calibrated_loader_work_can_explain_an_installed_setup_level() {
		let mut policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		policy["relative_relocations"]["version"] = json!(1);
		policy["relative_relocations"]["symbol"] = json!("_dl_relocate_object_no_relro");
		policy["relative_relocations"]["unit_Ir"] = json!(12);
		policy["relative_relocations"]["max_added"] = json!(4);
		let loader = policy["relative_relocations"]["loader"].as_str().unwrap();
		let samples = |added, other| samples(&policy, added, other);
		let base = samples(0, 0);
		for (added, extra, pass) in [
			(0, 0, true),
			(1, 0, true),
			(4, 0, true),
			(5, 0, false),
			(0, 12, false),
			(1, 12, false),
		] {
			let v = check(&base, &samples(added, extra), &policy, 5);
			assert_eq!(v["pass_all"], pass, "{v}");
		}
		let one = samples(1, 0);
		let two = samples(2, 0);
		assert_eq!(check(&one, &two, &policy, 5)["pass_all"], true);
		let mut cumulative = policy.clone();
		// Anchor the planted cumulative comparison on the same raw setup level.
		cumulative["installed_setup"]
			.as_object_mut()
			.unwrap()
			.remove("stack_query");
		cumulative["installed_setup"]["outer_reference"] =
			cumulative["installed_setup"]["outer"].clone();
		cumulative["installed_setup"]["kernels"]["shared_rows"]["T"] = json!([871577, 871577]);
		cumulative["native_setup"]["kernels"]["shared_rows"]["T"]["cumulative"]["level"] =
			json!(20);
		assert_eq!(check(&base, &two, &cumulative, 10)["pass_all"], false);

		for damage in ["missing size", "wrong image", "different loader"] {
			let mut altered = one.clone();
			match damage {
				"missing size" => {
					altered[1]["dispatch"]
						.as_object_mut()
						.unwrap()
						.remove("relative_relocations");
				}
				"wrong image" => {
					altered[0]["dispatch"]["relative_relocations"] =
						two[0]["dispatch"]["relative_relocations"].clone()
				}
				_ => {
					for r in &mut altered {
						r["dispatch"]["host_inputs"]["libraries"][loader] = json!("changed");
						r["dispatch"]["relative_relocations"]["loader_sha256"] = json!("changed");
					}
				}
			}
			assert_eq!(
				check(&base, &altered, &policy, 5)["pass_all"],
				false,
				"{damage}"
			);
		}
		let mut prior_policy = policy.clone();
		prior_policy
			.as_object_mut()
			.unwrap()
			.remove("relative_relocations");
		let mut historical = base.clone();
		for r in &mut historical {
			r["dispatch"]
				.as_object_mut()
				.unwrap()
				.remove("relative_relocations");
		}
		assert_eq!(
			check(&historical, &historical, &prior_policy, 5)["pass_all"],
			true
		);
		assert_eq!(
			check(&historical, &one, &prior_policy, 5)["pass_all"],
			false
		);
	}

	#[test]
	fn frozen_inputs_require_the_seed_owner_and_a_contiguous_timeline() {
		let meter = json!({"epoch_ns":1000,"tick_ns":10});
		let proof = json!({"status":"PASS","exit":0,"errors":[],"meter":meter,
			"input_threads":{"main":{"seed_entries":1,"seed_returns":1,"clock_entries":3,"clock_returns":3,"image":"/run/rnx-route/rnx"}},
			"clock":{"reads":3,"phases":{"setup":{"count":2,"first":1000,"last":1010},
				"execution":{"count":1,"first":1020,"last":1020}}}});
		let row = json!({"policy":"on","boundary":proof});
		validate_inputs(&row, &meter).unwrap();
		for (path, value) in [
			("/boundary/input_threads/main/seed_returns", json!(0)),
			(
				"/boundary/input_threads/main/image",
				json!("/tmp/unrelated"),
			),
			("/boundary/clock/phases/execution/first", json!(1000)),
			("/boundary/clock/phases/setup/count", json!(1)),
		] {
			let mut invalid = row.clone();
			*invalid.pointer_mut(path).unwrap() = value;
			assert!(validate_inputs(&invalid, &meter).is_err(), "{path}");
		}
	}

	#[test]
	fn off_dispatch_preserves_whole_verdict_and_uses_frozen_cumulative_reference() {
		let policy = json!({"installed_setup":{"outer":{"off":{"W":1000}}}});
		let stock = json!({});
		let prior = json!({"dispatch":{"W":1005}});
		for (baseline, limit, whole, after, expected) in [
			(&stock, 5, true, 1005, true),
			(&stock, 5, true, 1006, false),
			(&prior, 5, true, 1010, true),
			(&prior, 10, true, 1011, false),
			(&prior, 5, false, 1000, false),
		] {
			let changed = json!({"dispatch":{"W":after}});
			let mut row = json!({"metric":"W","pass_all":whole});
			score_off_dispatch(&mut row, [baseline; 2], [&prior, &changed], &policy, limit)
				.unwrap();
			assert_eq!(row["pass_all"], expected);
		}
	}

	#[test]
	fn installed_launch_is_charged_to_setup_on_migration_and_later_changes() {
		let mut policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		policy["installed_setup"]
			.as_object_mut()
			.unwrap()
			.remove("stack_query");
		policy["installed_setup"]
			.as_object_mut()
			.unwrap()
			.remove("outer_reference");
		let reference = policy["installed_setup"]["kernels"]["shared_rows"]["W"][0]
			.as_i64()
			.unwrap();
		let limit = policy["native_setup"]["kernels"]["shared_rows"]["W"]["per_record"]["level"]
			.as_i64()
			.unwrap();
		let pair = |outer: i64| {
			[100_000, 500_000].map(|execution| {
				let mut v = row(reference - 100, execution);
				v["dispatch"] = json!({"W":outer,"T":outer});
				v
			})
		};
		let reference_rows = [row(1, 100_000), row(1, 500_000)];
		let base = pair(100);
		for (baseline, permille) in [(&reference_rows, 5), (&base, 5), (&reference_rows, 10)] {
			for (extra, pass) in [(limit, true), (limit + 1, false)] {
				let after = pair(100 + extra);
				let mut verdict =
					json!({"kind":"shared_rows","metric":"W","level_pass":true,"growth_pass":true});
				score_row(
					&mut verdict,
					[[&baseline[0], &baseline[1]], [&after[0], &after[1]]],
					&policy,
					permille,
				)
				.unwrap();
				assert_eq!(verdict["pass_all"], pass);
				assert_eq!(verdict["phases"]["execution"][0]["delta"], 0);
			}
		}
	}

	#[test]
	fn query_window_preserves_frozen_and_per_record_charges() {
		let policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		let installed = &policy["installed_setup"];
		let reference = installed["kernels"]["shared_rows"]["T"][0]
			.as_i64()
			.unwrap();
		let mk = |extra: i64, observer: i64| {
			let mut r = row(
				reference - installed["outer"]["on"]["T"].as_i64().unwrap() + extra,
				100_000,
			);
			let mut d = installed["outer_reference"]["on"].clone();
			d["T"] = json!(d["T"].as_i64().unwrap() + observer);
			d["host_inputs"] = installed["outer_reference"]["host_inputs"].clone();
			d["stack_query"] = installed["stack_query"]["on"].clone();
			d["stack_query"]["T"] = json!(d["stack_query"]["T"].as_i64().unwrap() + observer);
			d["launch_sha256"] = installed["outer_launch_sha256"]["on"].clone();
			r["dispatch"] = d;
			r["policy"] = json!("on");
			r["n"] = json!(1);
			r["kind"] = json!("shared_rows");
			r["launch_sha256"] = installed["launch_sha256"]["on"].clone();
			r
		};
		let baseline = mk(0, 0);
		let mut invalid = mk(0, 2010);
		validate_setup_context(&invalid, &policy).unwrap();
		invalid["dispatch"]["stack_query"]["native_before_stack"] = json!(33);
		assert!(validate_setup_context(&invalid, &policy).is_err());
		for limit in [5, 10] {
			for (extra, pass) in [(11, true), (12, false)] {
				let after = mk(extra, 2010);
				let mut b5 = baseline.clone();
				let mut a5 = after.clone();
				b5["phases"]["execution"] = row(0, 500_000)["phases"]["execution"].clone();
				a5["phases"]["execution"] = b5["phases"]["execution"].clone();
				let mut verdict =
					json!({"kind":"shared_rows","metric":"T","level_pass":true,"growth_pass":true});
				score_row(
					&mut verdict,
					[[&baseline, &b5], [&after, &a5]],
					&policy,
					limit,
				)
				.unwrap();
				assert_eq!(verdict["pass_all"], pass);
				assert_eq!(verdict["phases"]["setup"][0]["delta"], extra);
			}
		}
	}

	#[test]
	fn independently_enforces_levels_growth_and_fixed_setup_reference() {
		let policy: Value =
			serde_json::from_str(include_str!("../../column/fixed_route_policy.json")).unwrap();
		let reference = policy["native_setup"]["kernels"]["shared_rows"]["W"]["reference"][0]
			.as_i64()
			.unwrap();
		let compare = |before: [(i64, i64); 2],
		               after: [(i64, i64); 2],
		               limit: i128,
		               whole_level: bool,
		               whole_growth: bool| {
			let b = before.map(|(s, e)| row(s, e));
			let c = after.map(|(s, e)| row(s, e));
			let mut result = json!({"kind":"shared_rows","metric":"W","level_pass":whole_level,"growth_pass":whole_growth});
			score_row(
				&mut result,
				[[&b[0], &b[1]], [&c[0], &c[1]]],
				&policy,
				limit,
			)?;
			Ok::<_, anyhow::Error>(result)
		};
		let baseline = [(reference, 100_000), (reference, 500_000)];
		let raised = |s, e| [(reference + s, 100_000 + e), (reference + s, 500_000 + e)];
		// Two individually permitted 20-Ir changes exceed the absolute 37-Ir allowance.
		assert_eq!(
			compare(raised(20, 0), raised(40, 0), 5, false, true).unwrap()["pass_all"],
			true
		);
		assert_eq!(
			compare(raised(20, 0), raised(40, 0), 10, true, true).unwrap()["pass_all"],
			false
		);
		for limit in [5, 10] {
			for (delta, passed) in [(37, true), (38, false)] {
				assert_eq!(
					compare(baseline, raised(delta, 0), limit, true, true).unwrap()["pass_all"],
					passed
				);
			}
			// Zero setup growth is exact even when both levels fit.
			assert_eq!(
				compare(
					baseline,
					[(reference, 100_000), (reference + 1, 500_000)],
					limit,
					true,
					true
				)
				.unwrap()["pass_all"],
				false
			);
			let max = 500 * limit as i64;
			assert_eq!(
				compare(baseline, raised(-max, max), limit, true, true).unwrap()["pass_all"],
				true
			);
			assert_eq!(
				compare(baseline, raised(-max - 1, max + 1), limit, true, true).unwrap()["pass_all"],
				false
			);
			assert_eq!(
				compare(baseline, baseline, limit, true, false).unwrap()["pass_all"],
				false
			);
			assert!(compare([(reference, 500_000); 2], baseline, limit, true, true).is_err());
			let growth = 400 * limit as i64;
			for (extra, passed) in [(0, true), (1, false)] {
				let after = [(reference, 100_000), (reference, 500_000 + growth + extra)];
				assert_eq!(
					compare(baseline, after, limit, true, true).unwrap()["pass_all"],
					passed
				);
			}
		}
		assert_eq!(
			compare(baseline, baseline, 10, false, true).unwrap()["pass_all"],
			false
		);
	}
}
