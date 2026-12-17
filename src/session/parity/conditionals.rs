//! ADR0256: pin the value of no-else forms, with separate effect/error controls.
use super::{classify, context};
use crate::session::{
	DEFAULT_CEILING, Session,
	domain_session::{
		DomainSession,
		transcripts::{parity_new, parity_old},
	},
};
use serde_json::{Value, json};
const CASES: &[(&str, &str)] = &[
	("if true", "let a=if true {7}; a"),
	("if false", "let a=if false {7}; a"),
	("else-if first", "let a=if true {7}else if true {8}; a"),
	("else-if second", "let a=if false {7}else if true {8}; a"),
	("else-if none", "let a=if false {7}else if false {8}; a"),
	("if-let match", "let a=if let Some(x)=Some(7){x}; a"),
	("if-let miss", "let a=if let Some(x)=None{x}; a"),
];

#[test]
fn conditional_assignment_keeps_its_operands() {
	for op in ["&&", "||"] {
		for lhs in [false, true] {
			for initial in [false, true] {
				let expected = if op == "&&" {
					lhs && initial
				} else {
					lhs || initial
				};
				for input in [
					format!("let b={initial}; b={lhs}{op}b; b"),
					format!("let b={initial}; let update=||{{b={lhs}{op}b;b}}; update()"),
					format!("let obj=#{{b:{initial}}}; obj.b={lhs}{op}obj.b; obj.b"),
				] {
					let (vm_observation, engine_observation) = pair(&input);
					let expected = json!({"outcome":"ok", "value":expected.to_string()});
					assert_eq!(vm_observation, expected, "legacy {input}");
					assert_eq!(engine_observation, expected, "execution {input}");
				}
			}
		}
	}
}

fn pair(source: &str) -> (Value, Value) {
	let mut vm_session = Session::new(context()).unwrap();
	let mut engine_session = DomainSession::for_frontend(
		context(),
		DEFAULT_CEILING,
		crate::session::remedy::FrontEnd::Terminal,
	)
	.unwrap();
	let a = parity_old(&mut vm_session, source);
	let b = parity_new(&mut engine_session, source);
	vm_session.close().unwrap();
	engine_session.close().unwrap();
	(a, b)
}
pub(super) fn report() -> Value {
	let rows: Vec<_> = CASES
		.iter()
		.map(|(construct, input)| {
			let (a, b) = pair(input);
			let (class, rule, worse) = classify(&a, &b);
			json!({
				"construct": construct,
				"input": input,
				"legacy": a,
				"domain": b,
				"class": class,
				"wording_rule": rule,
				"domain_worse": worse,
			})
		})
		.collect();
	json!(rows)
}
#[test]
fn no_else_session_controls() {
	for (_, source) in CASES {
		let (a, b) = pair(source);
		assert_eq!(a, json!({"outcome":"ok","value":null}), "legacy {source}");
		assert_eq!(a, b, "{source}");
	}
	for (source, value) in [
		("let n=0;let a=if true {n+=1;7};(a,n)", "((), 1)"),
		(
			"let n=0;let a=if let Some(x)=Some(7) {n+=1;x};(a,n)",
			"((), 1)",
		),
		("let a=if true {7}else{8};a", "7"),
		("let a=if false {7}else{8};a", "8"),
		("let a=if false {7}else if true {8}else{9};a", "8"),
		("let a=if let Some(x)=Some(7) {x}else{8};a", "7"),
		("let a=if let Some(x)=None {x}else{8};a", "8"),
	] {
		let (a, b) = pair(source);
		assert_eq!(a, json!({"outcome":"ok","value":value}));
		assert_eq!(a, b, "{source}");
	}
	for expression in [
		"if true {seen.push(1);panic!(\"noelse\");7}",
		"if let Some(x)=Some(7) {seen.push(1);panic!(\"noelse\");x}",
	] {
		let mut vm_session = Session::new(context()).unwrap();
		let mut engine_session = DomainSession::for_frontend(
			context(),
			DEFAULT_CEILING,
			crate::session::remedy::FrontEnd::Terminal,
		)
		.unwrap();
		let init = "let seen=[];";
		assert_eq!(
			parity_old(&mut vm_session, init),
			parity_new(&mut engine_session, init)
		);
		let source = format!("let a={expression};a");
		let a = parity_old(&mut vm_session, &source);
		let b = parity_new(&mut engine_session, &source);
		assert_eq!(a["outcome"], "runtime");
		assert_eq!(b["outcome"], "runtime");
		assert!(a["message"].as_str().unwrap().contains("noelse"));
		assert!(b["message"].as_str().unwrap().contains("noelse"));
		let a = parity_old(&mut vm_session, "seen");
		let b = parity_new(&mut engine_session, "seen");
		assert_eq!(a, json!({"outcome":"ok","value":"[1]"}));
		assert_eq!(a, b);
		vm_session.close().unwrap();
		engine_session.close().unwrap();
	}
}
