//! Collection behavior with both executors, including cleanup on failure.
use super::held_iterator_tests::eval;
use crate::Context;
use std::format;
use std::string::String;

fn run(ctx: &Context, body: &str) -> String {
	let source = format!(
		"use std::collections::{{HashMap, HashSet, VecDeque}};
	fn relay(x) {{ || x }}
	pub fn main() {{ {body} }}"
	);
	eval(&source, ctx)
}

#[test]
fn collection_values_and_identity() {
	let ctx = Context::with_default_modules().unwrap();
	for (body,expected) in [
		("let a=HashMap::new(); let b=relay(a); b()[1]=7; (a[1], b().get(1), a.contains_key(0))", "(7, Some(7), false)"),
		("let m=HashMap::from_iter([(2,[3])]); let c=m.clone(); m[2].push(4); let v=c.remove(2); (v,m,c.is_empty())", "(Some([3, 4]), {2: [3, 4]}, true)"),
		("let s=HashSet::with_capacity(3); let a=s.insert(4); let b=s.insert(4); (a,b,s.contains(4),s.clone()==s)", "(true, false, true, true)"),
		("let q=VecDeque::new(); q.push_front(7); q.push_back(4); q[1]=8; (q.pop_front(),q.back(),q)", "(Some(7), Some(8), [8])"),
		("let q=VecDeque::from_iter([2,3]); (q==[2,3],q<VecDeque::from_iter([3]),q==[2,3].iter().map(|x|x))","(true, true, true)"),
		("let a=HashSet::from_iter([1,2]); let b=HashSet::from_iter([2,1]); (a==b, a==HashSet::from_iter([2,3]))","(true, false)"),
		("let m=HashMap::from_iter([(4,3),(1,2)]); let n=HashMap::from_iter([(1,2),(4,3)]); (m==n,m.insert(4,2),m==n)","(true, Some(3), false)"),
	] {
		assert_eq!(run(&ctx,body),expected,"{body}");
	}
}

#[test]
fn collection_cursors_and_stored_adapters() {
	let ctx = Context::with_default_modules().unwrap();
	for (body,expected) in [
		("let m=HashMap::from_iter([(1,2)]); let it=relay(m.iter())(); (it.next(),it.next())","(Some((1, 2)), None)"),
		("let a=HashSet::from_iter([1,2]); let b=HashSet::from_iter([2,3]); (a.intersection(b).next(),a.difference(b).next(),a.union(b).count())","(Some(2), Some(1), 3)"),
		("let q=VecDeque::from_iter([1,2,3,4]); let it=q.iter(); (it.next_back(),it.next(),it.rev().collect::<Vec>())","(Some(4), Some(1), [3, 2])"),
		("let a=[1,2,2].iter().map(|x|(x,x+1)); let m=a.collect::<HashMap>(); (m[1],m[2])","(2, 3)"),
		("let a=HashSet::new(); let it=[1,1,2].iter().map(|x|x*2); a.extend(it); (a.contains(2),a.contains(4))","(true, true)"),
		("let d=[1,2].iter().map(|x|x*2).collect::<VecDeque>(); d.extend([9]); d","[2, 4, 9]"),
		("let q=VecDeque::from_iter([1,2]); let it=q.iter(); drop(it); q.push_front(3); q","[3, 1, 2]"),
		("let s=[7,7].iter().collect::<HashSet>(); let it=s.iter(); drop(it); s.remove(7)","true"),
	] {assert_eq!(run(&ctx,body),expected,"{body}");}
}

#[test]
fn collection_borrow_failures_release_owners() {
	let ctx = Context::with_default_modules().unwrap();
	for (body,message) in [
		("let a=HashMap::new(); let it=a.iter(); a.insert(1,2); it.next()", "read"),
		("let a=HashSet::new(); let b=HashSet::new(); let it=a.union(b); b.insert(1); it.next()", "read"),
		("let a=VecDeque::new(); let it=a.iter(); a.push_back(1); it.next()", "read"),
		("let a=HashMap::new(); a.extend([1,2].iter().map(|x|{if x==2{panic!(\"stop\")} (x,x)})); a","stop"),
		("let a=HashSet::new(); a.insert(true)","HASH"),
	] {
		let text=run(&ctx,body);
		assert!(text.starts_with("! ")&&text.contains(message),"{body} => {text}");
	}
}

#[test]
fn collection_structural_script_keys() {
	let ctx = Context::with_default_modules().unwrap();
	let src = r#"use std::collections::HashMap;
	struct Key { n }
	impl Key {
		fn hash(self,h){panic!("hash")}
		fn eq(self,b){panic!("eq")}
	}
	pub fn main(){
		let m=HashMap::new();
		m.insert(Key{n:3},9);
		(m.get(Key{n:3}),m.get(Key{n:4}))
	}"#;
	assert_eq!(eval(src, &ctx), "(Some(9), None)");
}

#[test]
fn collection_keys_values_and_type_tests() {
	let ctx = Context::with_default_modules().unwrap();
	let body="let a=HashMap::from_iter([(1,3)]);let k=[HashMap::from_iter([(1,3)])][0].keys();let v=a.values();(k is std::collections::hash_map::Keys,v is std::collections::hash_map::Values,k.next(),v.next())";
	assert_eq!(run(&ctx, body), "(true, true, Some(1), Some(3))");
	for (body, part) in [
		("let a=HashMap::from_iter([(1,2)]); a[1u64]", "EQ"),
		("let a=HashMap::new(); a[-1]", "usize"),
		("let a=HashMap::new(); a[1.5]", "number"),
		(
			"let a=VecDeque::new(); let it=a.iter();drop(it); it.next_back()",
			"write",
		),
	] {
		let text = run(&ctx, body);
		assert!(
			text.starts_with("! ") && text.contains(part),
			"{body} => {text}"
		);
	}
}

#[test]
fn collection_direct_reverse_releases_its_lease() {
	let ctx = Context::with_default_modules().unwrap();
	for between in ["", "let a=1;"] {
		let body=format!("let q=VecDeque::from_iter([1,2]);let b=q;let v=q.iter().rev().collect::<Vec>();{between}(v,b.pop_front())");
		assert_eq!(run(&ctx, &body), "([2, 1], Some(1))");
	}
}

#[test]
fn collection_hash_uses_the_key_walk() {
	let ctx = Context::with_default_modules().unwrap();
	let hash= "let h=std::ops::hash; (h([1,2])==std::ops::hash((1,2)),h(1)==h(1u64),h(-0.0)==h(0.0),h(Some([2]))==h(Some([2])))";
	assert_eq!(run(&ctx, hash), "(true, true, true, true)");
	for (expr, part) in [
		("std::ops::hash(true)", "HASH"),
		("std::ops::hash([0.0/0.0])", "NaN"),
		("let x=[1];drop(x);std::ops::hash(x)", "moved"),
		("std::ops::eq(1,1u64)", "EQ"),
		("HashSet::from_iter([1]).contains(1u64)", "EQ"),
	] {
		let text = run(&ctx, expr);
		assert!(
			text.starts_with("! ") && text.contains(part),
			"{expr}: {text}"
		);
	}
}

#[test]
fn collection_keys_with_the_same_bytes_are_compared() {
	let ctx = Context::with_default_modules().unwrap();
	let zeros = r#""\0\0\0\0\0\0\0\0""#;
	let binary = format!("b{zeros}");
	for (left, right) in [
		(r#""a""#, r#"b"a""#),
		(r#""""#, r#"b"""#),
		(r#"["", "a"]"#, r#"[b"", "a"]"#),
		(r#"["a"]"#, r#"b"a""#),
		(r#"("a",)"#, r#"[b"a"]"#),
		("0", zeros),
		("0u64", binary.as_str()),
		("0.0", zeros),
		(zeros, binary.as_str()),
	] {
		for (stored, asked) in [(left, right), (right, left)] {
			for call in [
				format!("HashSet::from_iter([{stored}]).contains({asked})"),
				format!("HashMap::from_iter([({stored}, 1)]).get({asked})"),
				format!("HashSet::from_iter([{stored}]).insert({asked})"),
			] {
				let text = run(&ctx, &call);
				assert!(
					text.starts_with("! ") && (text.contains("EQ") || text.contains("Expected")),
					"{call}: {text}"
				);
			}
		}
	}
}

#[test]
fn collection_moved_keys_values_and_operands() {
	let ctx = Context::with_default_modules().unwrap();
	for (name, insert) in [
		("HashMap", "a.insert(k,1)"),
		("HashSet", "a.insert(k)"),
		("VecDeque", "a.push_back(k)"),
	] {
		let make = format!("let a={name}::new();");
		for (op, part) in [
			("a==b", "moved"),
			("b==a", "moved"),
			("1==a", "Cannot apply"),
			("std::ops::eq(b,a)", "moved"),
		] {
			let src = format!("{make}let b={name}::new();drop(a);{op}");
			let text = run(&ctx, &src);
			assert!(
				text.starts_with("! ") && text.contains(part),
				"{src}: {text}"
			);
		}
		let src = format!("{make}let k=[1];drop(k);{insert}");
		let text = run(&ctx, &src);
		if name == "VecDeque" {
			assert_eq!(text, "()");
		} else {
			assert!(text.contains("moved"), "{src}: {text}");
		}
	}
	for (expr, part) in [
		("let m=HashMap::new();m.insert(1,k);m[1].len()", "moved"),
		("let q=VecDeque::from_iter([1]);q[k]", "Expected number"),
		("let q=VecDeque::new();q.push_front(k);q[0].len()", "moved"),
		("let s=HashSet::from_iter([1]);s.contains(k)", "moved"),
	] {
		let text = run(&ctx, &format!("let k=[2];drop(k);{expr}"));
		assert!(
			text.starts_with("! ") && text.contains(part),
			"{expr}: {text}"
		);
	}
	let check = r#"let k=[1];let s=HashSet::from_iter([k]);drop(k);format!("{:?}",s).contains("Cannot read the value")"#;
	assert_eq!(run(&ctx, check), "true");
}

#[test]
fn collection_keys_and_values_on_parameters() {
	let ctx = Context::with_default_modules().unwrap();
	let src = r#"use std::collections::HashMap;
	fn read(x){(x.keys().next(),x.values().next())}
	pub fn main(){(read(HashMap::from_iter([(1,2)])),read(#{x:3}))}"#;
	assert_eq!(
		eval(src, &ctx),
		r#"((Some(1), Some(2)), (Some("x"), Some(3)))"#
	);
}

#[test]
fn collection_missing_methods_precede_access_to_moved_values() {
	let ctx = Context::with_default_modules().unwrap();
	for (body, expected) in [
		(
			"let m=HashMap::new(); drop(m); m.push(1)",
			"no method named `push`",
		),
		("let t=(1,); drop(t); t.push(1)", "no method named `push`"),
		(
			"let i=HashMap::new().keys(); drop(i); i.len()",
			"no method named `len`",
		),
		(
			"let i=HashSet::new().union(HashSet::new()); drop(i); i.len()",
			"no method named `len`",
		),
		(
			"let i=HashSet::new().iter(); drop(i); i.len()",
			"Cannot read",
		),
		(
			"let i=HashMap::new().values(); drop(i); std::slice::Iter::rev(i).next()",
			"NEXT_BACK",
		),
	] {
		let text = run(&ctx, body);
		assert!(
			text.starts_with("! ") && text.contains(expected),
			"{body} gave {text}"
		);
	}
}

#[test]
fn collection_from_open_ranges_reports_capacity_overflow() {
	let ctx = Context::with_default_modules().unwrap();
	for container in ["HashSet", "VecDeque"] {
		for source in ["(1..)", "(1..).iter()", "(1u64..).iter()", "('a'..).iter()"] {
			let body = format!("{container}::from_iter({source})");
			assert_eq!(run(&ctx, &body), "! Capacity overflow", "{body}");
		}
	}
}

#[test]
fn collection_method_paths() {
	let ctx = Context::with_default_modules().unwrap();
	for (body,expected) in [
		("let m=HashMap::new(); HashMap::insert(m,1,2); (m[1],std::collections::hash_map::Iter::count(m.iter()))", "(2, 1)"),
		("let f=HashSet::len; f(HashSet::from_iter([2,2]))","1"),
		("let q=VecDeque::from_iter([3,4]); [q].iter().map(VecDeque::len).collect::<Vec>()","[2]"),
		("let m=HashMap::from_iter([(1,2)]); std::collections::hash_map::Keys::collect::<Vec>(m.keys())","[1]"),
		("let q=VecDeque::from_iter([3,4]); std::collections::vec_deque::Iter::sum::<i64>(q.iter())","7"),
		("let q=VecDeque::from_iter([3,4]); let f=std::collections::vec_deque::Iter::product::<i64>; f(q.iter())","12"),
		("let m=HashMap::from_iter([(1,2)]); std::collections::hash_map::Iter::collect::<HashMap>(m.iter())","{1: 2}"),
		("let a=std::collections::hash_map::Iter::map(1,|x|x); 7","7"),
		("std::collections::hash_set::Union::size_hint(1)","(0, None)"),
		("std::iter::FilterMap::size_hint(HashMap::new())","(0, None)"),
		(r#"let q=VecDeque::new(); drop(q); format!("{:?}", #{a:q}).contains("it has been moved")"#,"true"),
	] {assert_eq!(run(&ctx,body),expected,"{body}");}
	for (body, message) in [
		(
			"HashMap::insert(HashMap::new())",
			"Wrong number of arguments",
		),
		(
			"let q=VecDeque::new(); drop(q); String::from_str(q)",
			"Expected type `std::string::String`",
		),
		("let f=HashSet::len; f()", "Wrong number of arguments"),
		(
			"let it=std::collections::hash_map::Iter::map(1,|x|x);it.next()",
			"NEXT",
		),
		(
			"let it=[1].iter();drop(it);it.collect::<HashSet>()",
			"Cannot read",
		),
	] {
		let text = run(&ctx, body);
		assert!(
			text.starts_with("! ") && text.contains(message),
			"{body} => {text}"
		);
	}
}

#[test]
fn collection_debug_keeps_the_failed_child_type_and_reason() {
	let ctx = Context::with_default_modules().unwrap();
	for (value, container, name) in [
		(r#"b"abc""#, "#{a:x}", "bytes::Bytes"),
		(r#"b"abc""#, "HashSet::from_iter([x])", "bytes::Bytes"),
		("gen()", "#{a:x}", "ops::generator::Generator"),
		(
			"std::ops::generator::GeneratorState::Yielded(1)",
			"#{a:x}",
			"ops::generator::GeneratorState",
		),
		(
			"std::ops::ControlFlow::Continue(1)",
			"#{a:x}",
			"ops::ControlFlow",
		),
		("stream()", "#{a:x}", "stream::Stream"),
		("[1]", "#{a:x}", "vec::Vec"),
		("[1]", "HashSet::from_iter([x])", "vec::Vec"),
		("HashMap::new()", "#{a:x}", "collections::hash_map::HashMap"),
	] {
		let source = format!(
			r#"use std::collections::{{HashMap, HashSet}};
			fn gen() {{ yield 1; }}
			async fn stream() {{ yield 1; }}
			pub fn main() {{
				let x = {value};
				let q = {container};
				drop(x);
				let text = format!("{{:?}}", q);
				text.contains("<std::{name} object at 0x") &&
					text.contains(": Cannot read the value: it has been moved>")
			}}"#
		);
		assert_eq!(eval(&source, &ctx), "true", "{source}");
	}
	assert_eq!(
		run(
			&ctx,
			r#"let it=HashMap::new().keys();
		format!("{:?}", it).contains("<std::collections::hash_map::Keys object at 0x")"#
		),
		"true"
	);
}

#[test]
fn collection_comparison_counts_parents_when_walking_keys() {
	let ctx = Context::with_default_modules().unwrap();
	for make in ["HashMap::from_iter([(k,1)])", "HashSet::from_iter([k])"] {
		for compare in ["a == b", "std::ops::eq(a,b)", "[a] == [b].iter()"] {
			// Count the table, the key vector and its integer, plus the
			// outer sequence if comparison has to draw from an iterator.
			let last = crate::runtime::MAX_VALUE_DEPTH - 3 - usize::from(compare.starts_with('['));
			for outer in [last, last + 1] {
				let body = format!(
					"let k=[1]; let a={make}; let b={make};
					for i in 0..{outer} {{ a=[a]; b=[b]; }} {compare}"
				);
				let expected = if outer == last {
					"true"
				} else {
					"! Value is nested too deeply to walk, limit is 64"
				};
				assert_eq!(run(&ctx, &body), expected, "{body}");
			}
		}
	}
}

#[test]
fn collection_growth_and_clone_keep_the_insertion_hash() {
	let ctx = Context::with_default_modules().unwrap();
	for (kind, insert, grow, check, expected) in [
		(
			"HashMap",
			"m.insert(k,7)",
			"m.insert([i,i,i],i)",
			"(t.get([1]),t.get([1,2]),t.remove([1,2]))",
			"(None, None, None)",
		),
		(
			"HashSet",
			"m.insert(k)",
			"m.insert([i,i,i])",
			"(t.contains([1]),t.contains([1,2]),t.remove([1,2]))",
			"(false, false, false)",
		),
	] {
		let source = format!(
			"let k=[1];let m={kind}::new();{insert};let cap=m.capacity();
			k.push(2);
			let t=m;let before={check};
			for i in 0..100 {{ {grow}; }}
			let after={check};let t=m.clone();let copied={check};
			(before,after,copied,m.capacity()>cap,m.len() as i64,t.len() as i64)"
		);
		assert_eq!(
			run(&ctx, &source),
			format!("({expected}, {expected}, {expected}, true, 101, 101)"),
			"{kind}"
		);
	}
}

#[test]
fn collection_growth_and_clone_leave_moved_keys_alone() {
	let ctx = Context::with_default_modules().unwrap();
	for (kind, insert, grow, read) in [
		(
			"HashMap",
			"m.insert(k,7)",
			"m.insert([i,i,i],i)",
			"t.get([1])",
		),
		(
			"HashSet",
			"m.insert(k)",
			"m.insert([i,i,i])",
			"t.contains([1])",
		),
	] {
		let setup = format!("let k=[1];let m={kind}::new();{insert};let cap=m.capacity();drop(k);");
		let grow = format!("for i in 0..100 {{ {grow}; }}");
		let source = format!(
			"{setup}let before=m.len() as i64;{grow}let t=m.clone();
			(before,m.capacity()>cap,m.len() as i64,t.len() as i64)"
		);
		assert_eq!(run(&ctx, &source), "(1, true, 101, 101)", "{kind}");
		// The entry is still present. A lookup at the original hash must
		// compare against the moved vector, even after growth or cloning.
		for prefix in [
			String::from("let t=m;"),
			format!("{grow}let t=m;"),
			format!("{grow}let t=m.clone();"),
		] {
			let text = run(&ctx, &format!("{setup}{prefix}{read}"));
			assert!(
				text.starts_with("! ") && text.contains("moved"),
				"{kind}: {text}"
			);
		}
	}
}

#[test]
fn collection_map_equality_looks_up_the_current_left_key() {
	let ctx = Context::with_default_modules().unwrap();
	let setup = "let k=[1];let m=HashMap::from_iter([(k,7)]);";
	// The stored key has changed in m. Only the rebuilt map has the
	// current hash. Its copy of the key is a separate vector.
	let body = format!(
		"{setup}k.push(2);let c=m.clone();let n=HashMap::from_iter([([1,2],7)]);
		(m==c,m==n,n==m)"
	);
	assert_eq!(run(&ctx, &body), "(false, true, false)");
	for comparison in ["m==n", "n==m"] {
		let text = run(
			&ctx,
			&format!("{setup}drop(k);let n=HashMap::from_iter([([1],7)]);{comparison}"),
		);
		assert!(
			text.starts_with("! ") && text.contains("moved"),
			"{comparison}: {text}"
		);
	}
}
