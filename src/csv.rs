//! Rectangular CSV, with explicit conversion to numeric columns.
use crate::{host::HostFunction, host_input::Input};
use rune::{
	Value,
	host::{HostType as T, OutputCertificate, OutputShape as S, OwnedTreeInput},
	runtime::Object,
};
use std::borrow::Cow;

const ROWS: OutputCertificate = OutputCertificate {
	nodes: &[S::Scalar(T::String), S::Vec(0), S::Vec(1), S::Result(2, 0)],
	root: 3,
};
const COLUMNS: OutputCertificate = OutputCertificate {
	nodes: &[
		S::Scalar(T::String),
		S::Scalar(T::F64),
		S::Vec(1),
		S::Object(2),
		S::Result(3, 0),
	],
	root: 4,
};
const MAX_FIELDS: usize = 1_000_000;
const MAX_WIDTH: usize = 16_384;
const MAX_BYTES: usize = crate::fs::READ_LIMIT;
type Result<T> = std::result::Result<T, String>;

fn convert(err: impl std::fmt::Display) -> String {
	format!("cannot convert CSV values: {err}")
}

pub(crate) fn install(context: &mut rune::Context) -> crate::Result<Vec<HostFunction>> {
	let mut module = rune::Module::with_crate_item("std", ["csv"])?;
	module.host_function_with_output(
		"parse",
		|text: &str| -> Result<Value> { rune::to_value(parse(text)?).map_err(convert) },
		ROWS,
	)?;
	module.host_function_tree_inputs(
		"numbers",
		|names: Value, text: &str| numbers(Input::Legacy(&names), text),
		|names: OwnedTreeInput, text: &str| numbers(Input::owned(&names), text),
		Some(COLUMNS),
	)?;
	module.host_function_tree_input(
		"stringify",
		|rows: Value| stringify(Input::Legacy(&rows)),
		|rows: OwnedTreeInput| stringify(Input::owned(&rows)),
	)?;
	context.install(module)?;
	Ok(vec![
		HostFunction {
			path: "std::csv::parse".into(),
			doc: "parse(text) -> Result<Vec<Vec<String>>>: read every CSV record, including any header",
		},
		HostFunction {
			path: "std::csv::numbers".into(),
			doc: "numbers(names, text) -> Result<Object>: read finite f64 columns. Pass [] to read names from the first record",
		},
		HostFunction {
			path: "std::csv::stringify".into(),
			doc: "stringify(rows) -> Result<String>: write rectangular rows of strings as CSV with CRLF endings",
		},
	])
}

// A borrowed field needs an allocation only when a quoted field has doubled quotes.
fn field(input: &str) -> Result<(Cow<'_, str>, &str)> {
	let Some(content) = input.strip_prefix('"') else {
		let end = input.find([',', '\r', '\n', '"']).unwrap_or(input.len());
		if input.as_bytes().get(end) == Some(&b'"') {
			return Err("unexpected quote in an unquoted field".into());
		}
		return Ok((Cow::Borrowed(&input[..end]), &input[end..]));
	};
	let mut start = 0;
	while let Some(offset) = content[start..].find('"') {
		let end = start + offset;
		let tail = &content[end + 1..];
		if tail.starts_with('"') {
			start = end + 2;
			continue;
		}
		if !tail.is_empty() && !tail.starts_with([',', '\r', '\n']) {
			return Err("expected a comma or record ending after the closing quote".into());
		}
		let raw = &content[..end];
		let value = if start == 0 {
			Cow::Borrowed(raw)
		} else {
			Cow::Owned(raw.replace("\"\"", "\""))
		};
		return Ok((value, tail));
	}
	Err("missing closing quote".into())
}

fn records<'a>(
	text: &'a str,
	mut width: Option<usize>,
	mut visit: impl FnMut(usize, &mut Vec<Cow<'a, str>>) -> Result<()>,
) -> Result<()> {
	if text.len() > MAX_BYTES {
		return Err("CSV exceeds 8 MiB".into());
	}
	let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
	let mut row = Vec::new();
	let mut record = 0;
	let mut cells = 0;
	while !rest.is_empty() {
		record += 1;
		loop {
			cells += 1;
			if cells > MAX_FIELDS || row.len() >= MAX_WIDTH {
				return Err(format!(
					"CSV exceeds {MAX_FIELDS} fields or {MAX_WIDTH} columns at record {record}"
				));
			}
			let (value, tail) = field(rest)
				.map_err(|e| format!("CSV record {record}, field {}: {e}", row.len() + 1))?;
			row.push(value);
			if let Some(next) = tail.strip_prefix(',') {
				rest = next;
				continue;
			}
			rest = tail
				.strip_prefix("\r\n")
				.or_else(|| tail.strip_prefix(['\r', '\n']))
				.unwrap_or(tail);
			break;
		}
		let expected = *width.get_or_insert(row.len());
		if row.len() != expected {
			return Err(format!(
				"CSV record {record}: expected {expected} fields, found {}",
				row.len()
			));
		}
		visit(record, &mut row)?;
		row.clear();
	}
	Ok(())
}

fn parse(text: &str) -> Result<Vec<Vec<String>>> {
	let mut rows = Vec::new();
	records(text, None, |_, row| {
		rows.push(row.drain(..).map(Cow::into_owned).collect());
		Ok(())
	})?;
	Ok(rows)
}

fn check_names(names: &[String]) -> Result<()> {
	let mut used = std::collections::BTreeSet::new();
	for (i, name) in names.iter().enumerate() {
		if name.trim().is_empty() || !used.insert(name) {
			return Err(format!(
				"CSV field {}: expected a nonempty, unique column name",
				i + 1
			));
		}
	}
	Ok(())
}

fn numbers(input: Input<'_>, text: &str) -> Result<Value> {
	let mut names = Vec::new();
	let mut name_bytes = 0;
	input.vector("CSV names must be a vector of strings", |i, value| {
		if i >= MAX_WIDTH {
			return Err(format!("CSV exceeds {MAX_WIDTH} columns"));
		}
		let name = value
			.string()
			.map_err(|_| format!("CSV field {}: expected a column name", i + 1))?;
		name_bytes += name.len();
		if name_bytes > MAX_BYTES {
			return Err("CSV names exceed 8 MiB".into());
		}
		names.push(name);
		Ok(())
	})?;
	check_names(&names)?;
	let mut columns = vec![Vec::new(); names.len()];
	let width = (!names.is_empty()).then_some(names.len());
	records(text, width, |record, row| {
		if names.is_empty() {
			names.extend(row.drain(..).map(Cow::into_owned));
			check_names(&names)?;
			columns.resize_with(names.len(), Vec::new);
			return Ok(());
		}
		for (i, (field, column)) in row.iter().zip(&mut columns).enumerate() {
			let number = field
				.trim()
				.parse::<f64>()
				.ok()
				.filter(|n| n.is_finite())
				.ok_or_else(|| {
					format!(
						"CSV record {record}, field {}: expected a finite number",
						i + 1
					)
				})?;
			column.push(number);
		}
		Ok(())
	})?;
	if names.is_empty() {
		return Err("CSV needs a header or explicit column names".into());
	}
	let mut object = Object::with_capacity(names.len()).map_err(convert)?;
	for (name, column) in names.into_iter().zip(columns) {
		let key = rune::alloc::String::try_from(name.as_str()).map_err(convert)?;
		object
			.insert(key, rune::to_value(column).map_err(convert)?)
			.map_err(convert)?;
	}
	rune::to_value(object).map_err(convert)
}

fn stringify(rows: Input<'_>) -> Result<String> {
	let mut out = String::new();
	let mut width = None;
	rows.vector("CSV needs a vector of rows", |i, row| {
		let n = row.vector_len("CSV rows must be vectors of strings")?;
		if n == 0 || n > MAX_WIDTH || (i + 1) > MAX_FIELDS / n {
			return Err(format!(
				"CSV record {}: expected 1 to {MAX_WIDTH} fields and at most {MAX_FIELDS} total",
				i + 1
			));
		}
		if *width.get_or_insert(n) != n {
			return Err(format!("CSV record {}: inconsistent field count", i + 1));
		}
		row.vector("CSV rows must be vectors of strings", |j, cell| {
			let s = cell
				.string()
				.map_err(|_| format!("CSV record {}, field {}: expected a string", i + 1, j + 1))?;
			let quote = s.is_empty()
				|| s.contains([',', '"', '\n', '\r'])
				|| (out.is_empty() && s.starts_with('\u{feff}'));
			let size = s.len() + if quote { 2 + s.matches('"').count() } else { 0 };
			if out.len() + usize::from(j > 0) + size + 2 > MAX_BYTES {
				return Err("CSV output exceeds 8 MiB".into());
			}
			if j > 0 {
				out.push(',');
			}
			if quote {
				out.push('"');
				for part in s.split_inclusive('"') {
					out.push_str(part);
					if part.ends_with('"') {
						out.push('"');
					}
				}
				out.push('"');
			} else {
				out.push_str(&s);
			}
			Ok(())
		})?;
		out.push_str("\r\n");
		Ok(())
	})?;
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn records_preserve_unicode_empty_fields_and_quoted_line_breaks() {
		assert_eq!(
			parse("\u{feff}a,b,\r\"α,\r\nβ\",\"\"\"\",z\n1,,3\r\n").unwrap(),
			[["a", "b", ""], ["α,\r\nβ", "\"", "z"], ["1", "", "3"]]
		);
		assert_eq!(parse("\n\n").unwrap(), [[""], [""]]);
		assert_eq!(parse(",").unwrap(), [["", ""]]);
		assert_eq!(parse("\"a\"\"b\"\"c\"").unwrap(), [["a\"b\"c"]]);
	}

	#[test]
	fn malformed_fields_report_the_logical_record() {
		for suffix in ["a\"b", "\"a\"b", "\"a", "\"a\" "] {
			let error = parse(&format!("\"a\nb\",b\nc,{suffix}")).unwrap_err();
			assert!(error.starts_with("CSV record 2, field 2:"), "{error}");
		}
		assert_eq!(
			parse("a,b\n1").unwrap_err(),
			"CSV record 2: expected 2 fields, found 1"
		);
	}

	#[test]
	fn writer_protects_the_first_field_and_counts_escaped_bytes() {
		let first = "\u{feff}α";
		let rows = rune::to_value(vec![vec![first]]).unwrap();
		let written = stringify(Input::Legacy(&rows)).unwrap();
		assert_eq!(parse(&written).unwrap(), [[first]]);
		let rows = rune::to_value(vec![vec!["\"".repeat(MAX_BYTES / 2)]]).unwrap();
		assert_eq!(
			stringify(Input::Legacy(&rows)).unwrap_err(),
			"CSV output exceeds 8 MiB"
		);
	}

	#[test]
	fn limits_include_delimiters_and_empty_fields() {
		assert!(parse(&" ".repeat(MAX_BYTES + 1)).is_err());
		assert!(parse(&",".repeat(MAX_WIDTH)).is_err());
		let row = ",".repeat(999) + "\n";
		let mut total = 0;
		let error = records(&row.repeat(1001), None, |_, r| {
			total += r.len();
			Ok(())
		})
		.unwrap_err();
		assert!(error.contains("record 1001"));
		assert_eq!(total, MAX_FIELDS);
	}
}
