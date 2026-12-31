//! Script values supplied independently at each argument position.
use super::Result;
use std::collections::BTreeMap;

pub(super) fn kinds() -> Result<BTreeMap<String, &'static str>> {
	let source = include_str!("../../../rune/crates/rune/src/execution/detail.rs");
	let types = syn::parse_file(source)?
		.items
		.into_iter()
		.find_map(|item| match item {
			syn::Item::Enum(e) if e.ident == "TypeName" => Some(e.variants),
			_ => None,
		})
		.ok_or("heap diagnostic type enumeration missing")?;
	let mut kinds = BTreeMap::new();
	for variant in types {
		let name = variant.ident.to_string();
		let expr = match name.as_str() {
			"Unit" => "()",
			"Bool" => "true",
			"I64" => "1",
			"U64" => "1u64",
			"F64" => "1.25",
			"Char" => "'x'",
			"Ordering" => "std::cmp::Ordering::Equal",
			"String" => "\"probe\"",
			"Bytes" => sample("::std::bytes::Bytes")?,
			"Vec" => "[1,2]",
			"Tuple" => "(1,2)",
			"Object" => "#{a:1}",
			"Option" => "Some(1)",
			"Result" => "Ok(1)",
			"Range" => "(1..3)",
			"RangeInclusive" => "(1..=3)",
			"VecIter" => "[1,2].iter()",
			"Function" => "probe_fn",
			"Struct" => "Probe {n:1}",
			"Type" => "i64",
			"RangeFrom" => "(1..)",
			"RangeFull" => "(..)",
			"RangeToInclusive" => "(..=2)",
			"RangeTo" => "(..2)",
			"OptionIter" => "Some(1).iter()",
			"StringSplit" => "\"a b\".split(\" \")",
			"CharSplit" => "\"a b\".split(' ')",
			"Chars" => "\"ab\".chars()",
			"Skip" => "\"ab\".chars().skip(1)",
			"Take" => "\"ab\".chars().take(1)",
			"Map" => "[1,2].iter().map(|x|x)",
			"Filter" => "[1,2].iter().filter(|x|true)",
			"FilterMap" => "[1,2].iter().filter_map(|x|Some(x))",
			"FlatMap" => "[1,2].iter().flat_map(|x|[x])",
			"Enumerate" => "[1,2].iter().enumerate()",
			"Chain" => "[1,2].iter().chain([3])",
			"Rev" => "[1,2].iter().rev()",
			"Peekable" => "[1,2].iter().peekable()",
			"Generator" => sample("::std::ops::generator::Generator")?,
			"GeneratorIter" => "{let g=||{yield 1;}; g().iter()}",
			"Future" => sample("::std::future::Future")?,
			"Stream" => sample("::std::stream::Stream")?,
			"GeneratorState" => sample("::std::ops::generator::GeneratorState")?,
			"ObjectIter" => "#{a:1}.iter()",
			"RangeIter" => "(1..3).iter()",
			"UnsignedRangeIter" => "(1u64..3u64).iter()",
			"CharRangeIter" => "('a'..'c').iter()",
			"RangeInclusiveIter" => "(1..=3).iter()",
			"UnsignedRangeInclusiveIter" => "(1u64..=3u64).iter()",
			"CharRangeInclusiveIter" => "('a'..='c').iter()",
			"RangeFromIter" => "(1..).iter()",
			"UnsignedRangeFromIter" => "(1u64..).iter()",
			"CharRangeFromIter" => "('a'..).iter()",
			"FunctionSplit" => "\"a b\".split(|c|c==' ')",
			"ObjectKeys" => "#{a:1}.keys()",
			"ObjectValues" => "#{a:1}.values()",
			"Once" => "std::iter::once(1)",
			"Empty" => "std::iter::empty()",
			"HashMap" => sample("::std::collections::hash_map::HashMap")?,
			"HashSet" => sample("::std::collections::hash_set::HashSet")?,
			"VecDeque" => sample("::std::collections::vec_deque::VecDeque")?,
			"HashMapIter" => sample("::std::collections::hash_map::Iter")?,
			"HashMapKeys" => sample("::std::collections::hash_map::Keys")?,
			"HashMapValues" => sample("::std::collections::hash_map::Values")?,
			"HashSetIter" => sample("::std::collections::hash_set::Iter")?,
			"Difference" => sample("::std::collections::hash_set::Difference")?,
			"Intersection" => sample("::std::collections::hash_set::Intersection")?,
			"Union" => sample("::std::collections::hash_set::Union")?,
			"VecDequeIter" => sample("::std::collections::vec_deque::Iter")?,
			"Array" => sample("::std::num::Array")?,
			"ArrayIter" => sample("::std::num::ArrayIter")?,
			"Snapshot" => sample("::std::mem::Snapshot")?,
			"ControlFlow" => "std::ops::ControlFlow::Continue(1)",
			_ => return Err(format!("no host-path witness for heap kind {name}").into()),
		};
		kinds.insert(name, expr);
	}
	for (name, expr) in [
		("Closure", "{let n=1;|x|x+n}"),
		("HostFunction", "std::io::print"),
		("EmptyVecIter", "[].iter()"),
		("FloatVecIter", "[1.25, 2.0].iter()"),
		("AdvancedVecIter", "{let it=[1,2,3].iter(); it.next(); it}"),
		("ExhaustedVecIter", "{let it=[1].iter(); it.next(); it}"),
		("MixedIntegerVecIter", "[2,3u64].iter()"),
		("BadSecondVecIter", "[1,true,3].iter()"),
		("OverflowVecIter", "[9223372036854775807,2,1].iter()"),
		("ScriptFuture", "{let f=async||1; f()}"),
		(
			"ParseCharError",
			"match \"\".parse::<char>(){Err(e)=>e,Ok(c)=>c}",
		),
	] {
		assert!(kinds.insert(name.into(), expr).is_none());
	}
	Ok(kinds)
}

fn sample(ty: &str) -> Result<&'static str> {
	Ok(match ty {
		// Hash::EMPTY denotes a dynamic Value, for which unit is a valid input.
		"0x0" => "()",
		// These are supplied by the formatter, benchmark harness or host.
		// Standalone scripts can only exercise their negative receiver cases.
		"::std::fmt::Format"
		| "::std::test::Bencher"
		| "interchange::Dense"
		| "::interchange::Dense" => "1",
		"::std::num::Array" => "std::num::Array::filled(2,1.0)",
		"::std::num::ArrayIter" => "std::num::Array::filled(2,1.0).iter()",
		"::std::mem::Snapshot" => "std::mem::snapshot([1]).unwrap()",
		"::std::bytes::Bytes" => "b\"probe\"",
		"::std::ops::generator::Generator" => "{let g=||{yield 1;}; g()}",
		"::std::ops::generator::GeneratorState" => {
			"std::ops::generator::GeneratorState::Yielded(1)"
		}
		"::std::future::Future" => "time::sleep(0)",
		"::std::stream::Stream" => "{let g=async||{yield 1;}; g()}",
		"::std::bool" => "false",
		"::std::char" => "'x'",
		"::std::i64" => "1",
		"::std::u64" => "1u64",
		"::std::f64" => "1.25",
		"::std::string::String" => "\"probe\"",
		"::std::vec::Vec" => "[1,2]",
		"::std::tuple::Tuple" => "(1,2)",
		"::std::object::Object" => "#{a:1}",
		"::std::result::Result" => "Ok(1)",
		"::std::option::Option" => "Some(1)",
		"::std::any::Type" => "i64",
		"::std::cmp::Ordering" => "std::cmp::Ordering::Equal",
		"::std::ops::Function" => "|x|x",
		"::std::string::Chars" => "\"ab\".chars()",
		"::std::ops::Range" => "(1..3)",
		"::std::ops::RangeFrom" => "(1..)",
		"::std::ops::RangeFull" => "(..)",
		"::std::ops::RangeInclusive" => "(1..=3)",
		"::std::ops::RangeTo" => "(..2)",
		"::std::ops::RangeToInclusive" => "(..=2)",
		"::std::object::Iter" => "#{a:1}.iter()",
		"::std::option::Iter" => "Some(1).iter()",
		"::std::slice::Iter" => "[1,2].iter()",
		"::std::iter::Map" => "[1,2].iter().map(|x|x)",
		"::std::iter::Filter" => "[1,2].iter().filter(|x|true)",
		"::std::iter::FilterMap" => "[1,2].iter().filter_map(|x|Some(x))",
		"::std::iter::FlatMap" => "[1,2].iter().flat_map(|x|[x])",
		"::std::iter::Enumerate" => "[1,2].iter().enumerate()",
		"::std::iter::Chain" => "[1,2].iter().chain([3])",
		"::std::iter::Rev" => "[1,2].iter().rev()",
		"::std::iter::Peekable" => "[1,2].iter().peekable()",
		"::std::ops::generator::Iter" => "{let g=||{yield 1;}; g().iter()}",
		"::std::iter::Skip" => "\"ab\".chars().skip(1)",
		"::std::iter::Take" => "\"ab\".chars().take(1)",
		"::std::object::Keys" => "#{a:1}.keys()",
		"::std::object::Values" => "#{a:1}.values()",
		"::std::iter::Once" => "std::iter::once(1)",
		"::std::iter::Empty" => "std::iter::empty()",
		"::std::collections::hash_map::HashMap" => "std::collections::HashMap::from_iter([(1,2)])",
		"::std::collections::hash_set::HashSet" => "std::collections::HashSet::from_iter([1])",
		"::std::collections::vec_deque::VecDeque" => "std::collections::VecDeque::from_iter([1,2])",
		"::std::collections::hash_map::Iter" => {
			"std::collections::HashMap::from_iter([(1,2)]).iter()"
		}
		"::std::collections::hash_map::Keys" => {
			"std::collections::HashMap::from_iter([(1,2)]).keys()"
		}
		"::std::collections::hash_map::Values" => {
			"std::collections::HashMap::from_iter([(1,2)]).values()"
		}
		"::std::collections::hash_set::Iter" => "std::collections::HashSet::from_iter([1]).iter()",
		"::std::collections::hash_set::Difference" => {
			"std::collections::HashSet::from_iter([1]).difference(std::collections::HashSet::new())"
		}
		"::std::collections::hash_set::Intersection" => {
			"std::collections::HashSet::from_iter([1]).intersection(std::collections::HashSet::from_iter([1]))"
		}
		"::std::collections::hash_set::Union" => {
			"std::collections::HashSet::from_iter([1]).union(std::collections::HashSet::new())"
		}
		"::std::collections::vec_deque::Iter" => {
			"std::collections::VecDeque::from_iter([1,2]).iter()"
		}
		"::std::ops::ControlFlow" => "std::ops::ControlFlow::Continue(1)",
		"::std::string::Split::<::std::ops::Function>" => "\"a b\".split(|c|c==' ')",
		"::std::string::Split::<::std::char>" => "\"a b\".split(' ')",
		"::std::string::Split::<::std::string::String>" => "\"a b\".split(\" \")",
		"::std::ops::RangeIter::<::std::i64>" => "(1..3).iter()",
		"::std::ops::RangeIter::<::std::u64>" => "(1u64..3u64).iter()",
		"::std::ops::RangeIter::<::std::char>" => "('a'..'c').iter()",
		"::std::ops::RangeInclusiveIter::<::std::i64>" => "(1..=3).iter()",
		"::std::ops::RangeInclusiveIter::<::std::u64>" => "(1u64..=3u64).iter()",
		"::std::ops::RangeInclusiveIter::<::std::char>" => "('a'..='c').iter()",
		"::std::ops::RangeFromIter::<::std::i64>" => "(1..).iter()",
		"::std::ops::RangeFromIter::<::std::u64>" => "(1u64..).iter()",
		"::std::ops::RangeFromIter::<::std::char>" => "('a'..).iter()",
		_ => return Err(format!("no host-path sample for {ty}").into()),
	})
}

pub(super) fn arguments(
	method: &str,
	owner: Option<&str>,
	signature: Option<Vec<String>>,
) -> Result<Vec<String>> {
	let mut args: Vec<&str> = match (signature, owner) {
		(Some(types), _) => types
			.iter()
			.map(|name| sample(name))
			.collect::<Result<_>>()?,
		(None, Some(ty)) => {
			let receiver = sample(ty)?;
			let mut args = vec![receiver];
			match method {
				"nth" | "nth_back" | "skip" | "take" => args.push("1"),
				"chain" => args.push("[3]"),
				"fold" => args.extend(["0", "|a,b|a+b"]),
				"reduce" => args.push("|a,b|a+b"),
				"any" | "all" | "find" | "filter" => args.push("|x|true"),
				"filter_map" => args.push("|x|Some(x)"),
				"flat_map" => args.push("|x|[x]"),
				"map" => args.push("|x|x"),
				"cmp" | "partial_cmp" | "min" | "max" | "eq" | "ne" | "lt" | "le" | "gt" | "ge" => {
					args.push(receiver)
				}
				_ => {}
			}
			args
		}
		(None, None) if method == "dbg" => vec!["1"],
		(None, None) => vec![],
	};
	if let Some(name) = owner
		&& (name.contains("Iter") || name.contains("::Split") || name.starts_with("::std::iter::"))
		&& let Some(first) = args.first_mut()
	{
		*first = sample(name)?;
	}
	if owner.is_some() && args.len() > 1 {
		let last = args.last_mut().unwrap();
		match method {
			"any" | "find" | "position" | "filter" | "rposition" => *last = "|x|true",
			"all" => *last = "|x|false",
			"reduce" | "fold" => *last = "|a,b|a+b",
			"sort_by" => *last = "|a,b|a.cmp(b)",
			"filter_map" => *last = "|x|Some(x)",
			"flat_map" => *last = "|x|[x]",
			"chain" => *last = "[3]",
			"map" | "for_each" => *last = "|x|x",
			"and_then" if owner == Some("::std::result::Result") => *last = "|x|Ok(x)",
			"and_then" => *last = "|x|Some(x)",
			"split" | "split_str" => *last = "\" \"",
			"to_digit" => *last = "10u64",
			_ => {}
		}
		match (owner, method) {
			(Some("::std::collections::hash_map::HashMap"), "insert") => args[1] = "1",
			(Some("::std::collections::hash_map::HashMap"), "extend") => args[1] = "[(1,2)]",
			(Some("::std::collections::hash_set::HashSet"), "extend") => args[1] = "[1]",
			_ => {}
		}
		let len = args.len();
		if method == "resize" {
			args[len - 2..].copy_from_slice(&["1u64", "1"]);
		}
		if method == "fold" {
			args[len - 2] = "0";
		}
	}
	Ok(args.into_iter().map(str::to_owned).collect())
}
