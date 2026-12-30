//! Keep mixed keys in the sweep. Stock may test equality on a seven-bit
//! tag match. The engine requires the full hash to match. Bind the rule to
//! the actual expressions, so changing either fixture cannot widen it.
use super::outcome::Outcome;

pub(super) struct Lookup {
	pub body: String,
	key_type: &'static str,
	pub miss: Outcome,
}

impl Lookup {
	// Protocol dispatch converts the second operand for built-in heap
	// types. Inline and script values instead fail in equality itself.
	pub fn matches_fault(&self, message: &str) -> bool {
		match self.key_type {
			"Probe" => message == "Cannot apply `EQ` to `Probe` and `i64`",
			"f64" => message == "Cannot apply `EQ` to `f64` and `i64`",
			ty => message == format!("Expected type `{ty}` but found `std::i64`"),
		}
	}
}

pub(super) fn lookup(path: &str, slot: Option<usize>, args: &[String]) -> Option<Lookup> {
	if slot != Some(1) {
		return None;
	}
	let (owner, method) = path.rsplit_once("::")?;
	let [table, key, rest @ ..] = args else {
		return None;
	};
	let map = match (owner, table.as_str()) {
		(
			"::std::collections::hash_map::HashMap",
			"std::collections::HashMap::from_iter([(1,2)])",
		) => true,
		("::std::collections::hash_set::HashSet", "std::collections::HashSet::from_iter([1])") => {
			false
		}
		_ => return None,
	};
	if method == "extend" && rest.is_empty() {
		// Extension returns unit. Require the complete resulting table too.
		let (key_type, state) = match (map, key.as_str()) {
			(true, "#{a:1}.iter()" | "#{a:1}") => (
				"std::string::String",
				r#"t.len()==2 && t.get(1)==Some(2) && t.get("a")==Some(1)"#,
			),
			(false, "#{a:1}.keys()") => (
				"std::string::String",
				r#"t.len()==2 && t.contains(1) && t.contains("a")"#,
			),
			(
				false,
				r#""a b".split(" ")"# | r#""a b".split(' ')"# | r#""a b".split(|c|c==' ')"#,
			) => (
				"std::string::String",
				r#"t.len()==3 && t.contains(1) && t.contains("a") && t.contains("b")"#,
			),
			(false, "#{a:1}.iter()" | "#{a:1}") => (
				"std::tuple::Tuple",
				r#"t.len()==2 && t.contains(1) && t.contains(("a",1))"#,
			),
			(
				false,
				"std::collections::HashMap::from_iter([(1,2)]).iter()"
				| "std::collections::HashMap::from_iter([(1,2)])",
			) => (
				"std::tuple::Tuple",
				"t.len()==2 && t.contains(1) && t.contains((1,2))",
			),
			(false, "[1.25, 2.0].iter()") => (
				"f64",
				"t.len()==3 && t.contains(1) && t.contains(1.25) && t.contains(2.0)",
			),
			(false, "[1,2].iter().enumerate()") => (
				"std::tuple::Tuple",
				"t.len()==3 && t.contains(1) && t.contains((0u64,1)) && t.contains((1u64,2))",
			),
			_ => return None,
		};
		return Some(Lookup {
			body: format!(
				"let t={table}; let v={path}(t,{key}); match v {{ () => {state}, _ => false }}"
			),
			key_type,
			miss: Outcome::Bool(true),
		});
	}
	// 1u64 hashes like the existing 1. The normal comparison must check
	// that case and keys that cannot be hashed.
	let key_type = match key.as_str() {
		"Probe {n:1}" => "Probe",
		"1.25" => "f64",
		"\"probe\"" => "std::string::String",
		"b\"probe\"" => "std::bytes::Bytes",
		"[1,2]" => "std::vec::Vec",
		"(1,2)" => "std::tuple::Tuple",
		"Some(1)" => "std::option::Option",
		"Ok(1)" => "std::result::Result",
		_ => return None,
	};
	let (miss, state) = match (map, method, rest) {
		(true, "contains_key", []) | (false, "contains" | "remove", []) => {
			(Outcome::Bool(false), None)
		}
		(true, "get" | "remove", []) => (Outcome::Absent, None),
		(true, "insert", [value]) if value == "()" => (
			Outcome::Absent,
			Some("t.len()==2 && t.get(1)==Some(2) && t.get(k)==Some(())"),
		),
		(false, "insert", []) => (
			Outcome::Bool(true),
			Some("t.len()==2 && t.contains(1) && t.contains(k)"),
		),
		_ => return None,
	};
	let body = if let Some(state) = state {
		let value = if map { ",()" } else { "" };
		format!(
			"let t={table}; let k={key}; let v={path}(t,k{value}); if {state} {{ v }} else {{ () }}"
		)
	} else {
		format!("{path}({table},{key})")
	};
	Some(Lookup {
		body,
		key_type,
		miss,
	})
}

// The cross executable has no test harness. Run these controls even on
// a seed that gives no collisions in the real matrix.
pub(super) fn check_controls() {
	use super::outcome::Cause;

	fn fault(ty: &str, offset: usize) -> Outcome {
		Outcome::Fault {
			message: format!("Expected type `{ty}` but found `std::i64`"),
			offset: Some(offset),
			cause: Cause::Other,
		}
	}

	{
		let path = "::std::collections::hash_map::HashMap::contains_key";
		let args = [
			"std::collections::HashMap::from_iter([(1,2)])".into(),
			"b\"probe\"".into(),
		];
		let check = lookup(path, Some(1), &args).unwrap();
		let compare = |reference: Outcome, actual: Outcome| {
			reference.compare(&actual, "Bytes", 1000, Some(54), Some(&check))
		};
		let collision = || fault("std::bytes::Bytes", 54);
		assert_eq!(
			compare(collision(), Outcome::Bool(false)),
			Ok(Some("map key type"))
		);
		assert_eq!(
			compare(Outcome::Bool(false), Outcome::Bool(false)),
			Ok(None)
		);
		for wrong in [
			Outcome::Bool(true),
			Outcome::Complete,
			Outcome::Absent,
			Outcome::OtherValue,
		] {
			assert_eq!(compare(collision(), wrong), Err(()));
		}
		assert_eq!(
			compare(fault("std::bytes::Bytes", 53), Outcome::Bool(false)),
			Err(())
		);
		assert_eq!(
			compare(fault("std::string::String", 54), Outcome::Bool(false)),
			Err(())
		);
		assert_eq!(
			collision().compare(&Outcome::Bool(false), "Bytes", 1000, Some(54), None),
			Err(())
		);
		assert!(lookup(path, Some(0), &args).is_none());
		assert!(lookup("other::HashMap::contains_key", Some(1), &args).is_none());
		assert!(lookup("::std::collections::hash_map::HashMap::len", Some(1), &args).is_none());
		assert!(lookup(path, Some(1), &[args[0].clone(), "1".into()]).is_none());
		assert!(lookup(path, Some(1), &[args[0].clone(), "1u64".into()]).is_none());
		assert!(
			lookup(
				path,
				Some(1),
				&["std::collections::HashMap::new()".into(), args[1].clone()]
			)
			.is_none()
		);
	}

	for (key, name) in [("Probe {n:1}", "Probe"), ("1.25", "f64")] {
		let args = [
			"std::collections::HashMap::from_iter([(1,2)])".into(),
			key.into(),
		];
		let check = lookup(
			"::std::collections::hash_map::HashMap::remove",
			Some(1),
			&args,
		)
		.unwrap();
		let compare = |message, answer, site| {
			Outcome::Fault {
				message,
				offset: Some(site),
				cause: Cause::Other,
			}
			.compare(&answer, name, 1000, Some(54), Some(&check))
		};
		let message = format!("Cannot apply `EQ` to `{name}` and `i64`");
		assert_eq!(
			compare(message.clone(), Outcome::Absent, 54),
			Ok(Some("map key type"))
		);
		assert_eq!(compare(message.clone(), Outcome::Absent, 53), Err(()));
		assert_eq!(
			compare(
				message.replace(name, if name == "Probe" { "f64" } else { "Probe" }),
				Outcome::Absent,
				54
			),
			Err(())
		);
		assert_eq!(compare(message.clone(), Outcome::Complete, 54), Err(()));
		assert_eq!(compare(message.clone(), Outcome::Bool(false), 54), Err(()));
		assert_eq!(
			compare(message.replace("i64", "u64"), Outcome::Absent, 54),
			Err(())
		);
		assert_eq!(
			compare(message.replace("EQ", "PARTIAL_EQ"), Outcome::Absent, 54),
			Err(())
		);
		assert_eq!(
			fault(name, 54).compare(&Outcome::Absent, name, 1000, Some(54), Some(&check)),
			Err(())
		);
	}

	for (map, method, key, expected) in [
		(true, "get", "\"probe\"", Outcome::Absent),
		(true, "remove", "\"probe\"", Outcome::Absent),
		(true, "insert", "\"probe\"", Outcome::Absent),
		(true, "extend", "#{a:1}.iter()", Outcome::Bool(true)),
		(false, "remove", "\"probe\"", Outcome::Bool(false)),
		(false, "contains", "\"probe\"", Outcome::Bool(false)),
		(false, "insert", "\"probe\"", Outcome::Bool(true)),
	] {
		let (owner, receiver) = if map {
			("hash_map::HashMap", "HashMap::from_iter([(1,2)])")
		} else {
			("hash_set::HashSet", "HashSet::from_iter([1])")
		};
		let path = format!("::std::collections::{owner}::{method}");
		let mut args = vec![format!("std::collections::{receiver}"), key.to_owned()];
		if map && method == "insert" {
			args.push("()".into());
		}
		let probe = lookup(&path, Some(1), &args).unwrap();
		let reference = fault("std::string::String", 54);
		for answer in [
			Outcome::Absent,
			Outcome::Bool(true),
			Outcome::Bool(false),
			Outcome::Complete,
		] {
			let verdict = reference.compare(&answer, "String", 1000, Some(54), Some(&probe));
			assert_eq!(
				verdict,
				if answer == expected {
					Ok(Some("map key type"))
				} else {
					Err(())
				}
			);
		}
	}
}
