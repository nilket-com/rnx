//! The original shadow matrix is the product of each assigned method with
//! every argument and form index. Both native runners verify that partition.
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeSet;

pub fn is_part(name: &str) -> bool {
	name.starts_with("shadow-")
}

pub fn observations(text: &str) -> Result<Value> {
	let mut records = text
		.lines()
		.filter_map(|line| line.strip_prefix("RNX_SHADOW_PART "));
	let record = records.next().context("missing shadow census")?;
	anyhow::ensure!(records.next().is_none(), "duplicate shadow census");
	Ok(serde_json::from_str(record)?)
}

pub fn aggregate<'a>(
	declared: impl IntoIterator<Item = &'a str>,
	rows: &[Value],
) -> Result<Option<Value>> {
	let declared: Vec<_> = declared.into_iter().filter(|name| is_part(name)).collect();
	if declared.is_empty() {
		return Ok(None);
	}

	let listing: Value = serde_json::from_str(include_str!("../manifests/shadow.json"))?;
	let parts = listing["parts"].as_object().context("shadow parts")?;
	let args = listing["args"].as_u64().context("shadow argument count")?;
	let forms = listing["forms"].as_u64().context("shadow form count")?;
	anyhow::ensure!(
		declared.len() == parts.len()
			&& declared.into_iter().collect::<BTreeSet<_>>()
				== parts.keys().map(String::as_str).collect(),
		"shadow part catalogue differs"
	);

	let mut names = BTreeSet::new();
	let mut admitted = 0;
	let mut summaries = Vec::new();
	for (part, methods) in parts {
		let methods = methods.as_array().context("shadow method list")?;
		let mut expected = Vec::new();
		for name in methods {
			let name = name.as_str().context("shadow method name")?;
			anyhow::ensure!(names.insert(name), "duplicate shadow method {name}");
			for arg in 0..args {
				for form in 0..forms {
					expected.push(format!("{name}/{arg}/{form}"));
				}
			}
		}
		let row = rows
			.iter()
			.find(|row| row["name"] == *part)
			.with_context(|| format!("missing shadow part {part}"))?;
		let observed: Vec<(String, bool)> = serde_json::from_value(row["shadow_inputs"].clone())?;
		anyhow::ensure!(
			observed.iter().map(|(id, _)| id).eq(&expected),
			"shadow inputs differ for {part}"
		);
		let part_admitted = observed.iter().filter(|(_, admitted)| *admitted).count();
		if let Some(checked) = row.get("rows_checked") {
			anyhow::ensure!(
				*checked == part_admitted,
				"shadow comparisons differ for {part}"
			);
		}
		admitted += part_admitted;
		summaries.push(
			serde_json::json!({"name": part, "inputs": observed.len(), "admitted": part_admitted}),
		);
	}
	let minimum_admitted = 2 * names.len();
	anyhow::ensure!(
		admitted >= minimum_admitted,
		"shadow admitted {admitted} programs, requires {minimum_admitted}"
	);
	Ok(Some(serde_json::json!({
		"name": "shadow",
		"status": "PASS",
		"parts": summaries,
		"admitted": admitted,
		"minimum_admitted": minimum_admitted,
	})))
}
