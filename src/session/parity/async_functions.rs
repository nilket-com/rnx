//! ADR 0273 observations; the pin gates the measured classes, not presumed parity.
use super::classify;
use crate::session::{
	DEFAULT_CEILING, Session,
	domain_session::{DomainSession, transcripts::parity_observe},
};

fn context() -> rune::Context {
	let mut context = super::context();
	crate::time::install(&mut context).unwrap();
	context
}

// Step-2 ruling: a synchronous script target is refused before execution with
// a useful remove-await remedy. Only this fully observed pair is classified.
fn ordinary_await_pair() -> (serde_json::Value, serde_json::Value) {
	(
		serde_json::json!({"outcome":"runtime","message":"Missing protocol function `INTO_FUTURE` for `std::i64`","origin":{"input":1,"line":1,"column":18}}),
		serde_json::json!({"outcome":"refused","message":"refused: ordinary is not asynchronous; remove .await and call it as ordinary(...) (input 1, line 1, column 18)","origin":null}),
	)
}
pub(super) fn reviewed_ordinary_await(a: &serde_json::Value, b: &serde_json::Value) -> bool {
	let (vm_observation, engine_observation) = ordinary_await_pair();
	*a == vm_observation && *b == engine_observation
}

fn future_pairs() -> [(serde_json::Value, serde_json::Value); 2] {
	[
		(
			serde_json::json!({"outcome":"ok","value":"<::std::future::Future>"}),
			serde_json::json!({"outcome":"refused","message":"refused: f is asynchronous; await its call as f(...).await (input 1, line 1, column 17)","origin":null}),
		),
		(
			serde_json::json!({"outcome":"ok","value":"0"}),
			serde_json::json!({"outcome":"refused","message":"refused: f is asynchronous; futures as values are not available; await its call as f(...).await (input 1, line 1, column 23)","origin":null}),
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
fn future_refusal_classes_match_the_host_policy_with_exact_pair_controls() {
	for (vm_observation, engine_observation) in future_pairs() {
		assert_eq!(
			classify(&vm_observation, &engine_observation),
			(
				"Intentional difference",
				Some("direct-script-await-required"),
				false
			)
		);
		for key in ["outcome", "value"] {
			let mut changed = vm_observation.clone();
			changed[key] = serde_json::Value::Null;
			assert!(!reviewed_future_refusal(&changed, &engine_observation));
			assert_ne!(
				classify(&changed, &engine_observation).1,
				Some("direct-script-await-required")
			);
		}
		for key in ["outcome", "message", "origin"] {
			let mut changed = engine_observation.clone();
			changed[key] = if key == "origin" {
				serde_json::json!({"input":1,"line":1,"column":17})
			} else {
				serde_json::Value::Null
			};
			assert!(!reviewed_future_refusal(&vm_observation, &changed));
			assert_ne!(
				classify(&vm_observation, &changed).1,
				Some("direct-script-await-required")
			);
		}
	}
}

#[test]
fn ordinary_await_classification_is_an_exact_observed_pair() {
	let (vm_observation, engine_observation) = ordinary_await_pair();
	assert_eq!(
		classify(&vm_observation, &engine_observation),
		(
			"Intentional difference",
			Some("script-await-requires-async"),
			false
		)
	);
	for key in ["outcome", "message", "origin"] {
		let mut changed = vm_observation.clone();
		changed[key] = serde_json::Value::Null;
		assert!(!reviewed_ordinary_await(&changed, &engine_observation));
		let mut changed = engine_observation.clone();
		changed[key] = if key == "origin" {
			serde_json::json!({"input":1,"line":1,"column":18})
		} else {
			serde_json::Value::Null
		};
		assert!(!reviewed_ordinary_await(&vm_observation, &changed));
	}
}

pub(super) fn report() -> serde_json::Value {
	let mut rows = Vec::new();
	for (name, source) in [
		("direct", "async fn f(x){x+1} f(6).await"),
		(
			"nested",
			"async fn f(x){time::sleep(0).await?;Ok(x+1)} async fn g(x){f(x).await} g(6).await",
		),
		("try", "async fn f(){Err(\"stop\")?;Ok(7)} f().await"),
		("early-return", "async fn f(){return 7;9} f().await"),
		("bare", "async fn f(){7} f()"),
		("function-value", "async fn f(){7} let x=f;0"),
		("ordinary-await", "fn ordinary(){7} ordinary().await"),
		(
			"moved-direct",
			"async fn f(x){x.len()} let x=[7];drop(x);f(x).await",
		),
	] {
		let mut vm_session = Session::new(context()).unwrap();
		let mut engine_session = DomainSession::for_frontend(
			context(),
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
fn direct_await_observations() {
	let rows = report();
	if let Some(path) = std::env::var_os("RNX_ASYNC_FUNCTION_REPORT") {
		std::fs::write(path, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
	}
	assert_eq!(rows.as_array().unwrap().len(), 8);
}
