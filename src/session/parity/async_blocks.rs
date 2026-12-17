//! Direct-block observations and exact future-value policy pairs.
use super::classify;
use crate::session::{
	DEFAULT_CEILING, Session,
	domain_session::{DomainSession, transcripts::parity_observe},
};

fn future_pairs() -> [(serde_json::Value, serde_json::Value); 2] {
	[
		(
			serde_json::json!({"outcome":"ok","value":"<::std::future::Future>"}),
			serde_json::json!({"outcome":"refused","message":"refused: async block futures as values are not available; await the block directly as async { ... }.await (input 1, line 1, column 1)","origin":null}),
		),
		(
			serde_json::json!({"outcome":"ok","value":"<::std::future::Future>"}),
			serde_json::json!({"outcome":"refused","message":"refused: async move block futures as values are not available; await the block directly as async move { ... }.await (input 1, line 1, column 1)","origin":null}),
		),
	]
}
pub(super) fn reviewed_future_refusal(a: &serde_json::Value, b: &serde_json::Value) -> bool {
	future_pairs()
		.into_iter()
		.any(|(vm_observation, engine_observation)| {
			*a == vm_observation && *b == engine_observation
		})
}
#[test]
fn block_future_classification_accepts_only_the_exact_observed_pairs() {
	for (vm_observation, engine_observation) in future_pairs() {
		assert_eq!(
			classify(&vm_observation, &engine_observation),
			(
				"Intentional difference",
				Some("direct-block-await-required"),
				false
			)
		);
		for key in ["outcome", "value"] {
			let mut changed = vm_observation.clone();
			changed[key] = serde_json::Value::Null;
			assert!(!reviewed_future_refusal(&changed, &engine_observation));
			assert_ne!(
				classify(&changed, &engine_observation).1,
				Some("direct-block-await-required")
			);
		}
		for key in ["outcome", "message", "origin"] {
			let mut changed = engine_observation.clone();
			changed[key] = if key == "origin" {
				serde_json::json!({"input":1,"line":1,"column":1})
			} else {
				serde_json::Value::Null
			};
			assert!(!reviewed_future_refusal(&vm_observation, &changed));
			assert_ne!(
				classify(&vm_observation, &changed).1,
				Some("direct-block-await-required")
			);
		}
	}
}
pub(super) fn report() -> serde_json::Value {
	let mut rows = Vec::new();
	for (name, source) in [
		(
			"return-boundary",
			"async{let x=async{return 7;99}.await;x+1}.await",
		),
		(
			"capture-bindings",
			"let n=1;let v=[1];let w=v;let r=async{n=2;v.push(2);n}.await;(n,v,w,r)",
		),
		("future-value", "async {7}"),
		("move-future-value", "async move {7}"),
	] {
		let mut vm_session = Session::new(super::context()).unwrap();
		let mut engine_session = DomainSession::for_frontend(
			super::context(),
			DEFAULT_CEILING,
			crate::session::remedy::FrontEnd::Terminal,
		)
		.unwrap();
		let (legacy, domain) = parity_observe(&mut vm_session, &mut engine_session, source);
		let (class, rule, worse) = classify(&legacy, &domain);
		rows.push(serde_json::json!({"case":name,"input":source,"legacy":legacy,"domain":domain,"class":class,"wording_rule":rule,"domain_worse":worse}));
		vm_session.close().unwrap();
		engine_session.close().unwrap();
	}
	serde_json::json!(rows)
}
#[test]
fn block_observations() {
	let rows = report();
	if let Some(path) = std::env::var_os("RNX_ASYNC_BLOCK_REPORT") {
		std::fs::write(path, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
	}
	assert_eq!(rows.as_array().unwrap().len(), 4);
}
