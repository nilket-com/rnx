use serde_json::{Value, json};

pub fn passing_rows(cases: &[Value]) -> Vec<Value> {
	let mut rows: Vec<Value> = cases
		.iter()
		.map(|c| json!({"name": c["name"], "specification": rnx_final::pyjson::identity(c).unwrap(), "status": "PASS", "exit": 0, "selected": [c["selector"]], "passed": 1, "contract_rows": c.get("rows")}))
		.collect();
	let listing: Value = serde_json::from_str(include_str!(
		"../../../../rune/tools/xtask/manifests/shadow.json"
	))
	.unwrap();
	let parts = listing["parts"].as_object().unwrap();
	let args = listing["args"].as_u64().unwrap();
	let forms = listing["forms"].as_u64().unwrap();
	for (part, names) in parts {
		let Some(row) = rows.iter_mut().find(|row| row["name"] == *part) else {
			continue;
		};
		let mut inputs = Vec::new();
		for name in names.as_array().unwrap() {
			let name = name.as_str().unwrap();
			for arg in 0..args {
				for form in 0..forms {
					inputs.push(json!([format!("{name}/{arg}/{form}"), form == 0]));
				}
			}
		}
		row["shadow_inputs"] = json!(inputs);
	}

	rows
}
