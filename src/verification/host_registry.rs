//! Compare the effective registry to the reviewed route table. This
//! control grants no execution authority and never calls a user handler.
use crate::Extensions;
use std::collections::{BTreeMap, BTreeSet};

const GROUPS: &str = include_str!("../../tests/fixtures/host_groups.tsv");
const NAMES: &str = include_str!("../../tests/fixtures/host_registry.tsv");

fn expected(profiles: &[&str]) -> BTreeMap<&'static str, &'static str> {
	let mut groups = BTreeMap::new();
	for row in GROUPS.lines().skip(1) {
		let mut fields = row.split('\t');
		let group = fields.next().unwrap();
		let size = fields.next().unwrap().parse::<usize>().unwrap();
		assert!(
			!group.is_empty() && size > 0 && groups.insert(group, size).is_none(),
			"duplicate group {row}"
		);
		for _ in 0..3 {
			assert!(
				matches!(
					fields.next(),
					Some("Plan" | "Keep" | "Wait" | "Scope" | "No")
				),
				"missing route for {group}"
			);
		}
		assert!(
			fields.next().is_some_and(|why| !why.is_empty()) && fields.next().is_none(),
			"missing rule for {group}"
		);
	}
	let mut names = BTreeSet::new();
	let mut used = BTreeMap::new();
	let mut selected = BTreeMap::new();
	for row in NAMES.lines().skip(1) {
		let mut fields = row.split('\t');
		let name = fields.next().unwrap();
		let profile = fields.next().unwrap();
		let kind = fields.next().unwrap();
		let group = fields.next().unwrap();
		assert!(
			fields.next().is_none() && groups.contains_key(group),
			"missing group for {row}"
		);
		assert!(names.insert(name), "duplicate host name {name}");
		assert!(
			!name.is_empty() && matches!(kind, "function" | "protocol"),
			"bad registration {row}"
		);
		*used.entry(group).or_insert(0usize) += 1;
		assert!(
			matches!(
				profile,
				"rnx" | "polars" | "polars-generated" | "candle" | "plot" | "postgres" | "app"
			),
			"unknown registry {row}"
		);
		if profile == "rnx" || profiles.contains(&profile) {
			selected.insert(name, kind);
		}
	}
	assert_eq!(used, groups);
	assert_eq!(
		names.len(),
		6375,
		"review the production union when it changes"
	);
	selected
}

/// Install the same builders as the CLI or server, without executing a
/// script. Require a reviewed row for every registration in either direction.
pub fn check(extensions: Extensions, profiles: &[&str], fixtures: &[&str]) {
	let lifecycle = crate::lifecycle::Lifecycle::new(true).unwrap();
	let (mut context, _, _http) = crate::serving_context(&lifecycle, true).unwrap();
	crate::env::install(&mut context, std::sync::Arc::from([])).unwrap();
	let _installed = extensions.install_with(&mut context, &lifecycle).unwrap();
	let mut wanted = expected(profiles);
	let mut extras: BTreeSet<_> = fixtures.iter().copied().collect();
	#[cfg(feature = "test-support")]
	extras.extend([
		"rnx_test::test_shutdown_task",
		"rnx_test::test_pending",
		"rnx_test::test_allocation_peak",
		"rnx_test::test_reset_allocation_peak",
		"rnx_test::test_presented",
		"rnx_test::test_broken",
		"rnx_test::test_loud",
	]);
	let report = std::env::var_os("RNX_TEST_HOST_ROUTES").is_some();
	for (kind, name, route) in context.host_registry_for_control() {
		if report {
			eprintln!("host-route\t{name}\t{route}");
		}
		if kind == "function" && extras.remove(name.as_str()) {
			continue;
		}
		let Some(recorded) = wanted.remove(name.as_str()) else {
			panic!("unlisted or duplicate host registration {name} ({kind})");
		};
		assert_eq!(kind, recorded, "registration kind changed for {name}");
	}
	assert!(extras.is_empty(), "missing test registrations {extras:?}");
	assert!(wanted.is_empty(), "missing host registrations {wanted:?}");
	lifecycle.finish(false).unwrap();
}

#[test]
fn host_registry_covers_rnx() {
	check(Extensions::none(), &[], &[]);
}

#[test]
#[should_panic(expected = "unlisted or duplicate host registration example::uncataloged")]
fn host_registry_requires_a_row_even_without_help() {
	let extensions = Extensions::none().with("example", |m| {
		m.function("uncataloged", || 42i64)
			.build()
			.map_err(|e| e.to_string())?;
		Ok(vec![])
	});
	check(extensions, &[], &[]);
}

/// Execute only the reviewed adapter fixture combinations, in a file context
/// separate from the registry comparison. Each program omits the first factory.
pub fn check_builders(extensions: Extensions) -> usize {
	use rune::execution::domain::file::{FileOutcome, FileProgram};
	let lifecycle = crate::lifecycle::Lifecycle::new(true).unwrap();
	let (mut context, _, _http) = crate::serving_context(&lifecycle, true).unwrap();
	crate::env::install(&mut context, std::sync::Arc::from([])).unwrap();
	let files = extensions.install_file(&mut context, &lifecycle).unwrap();
	let scripts = context.file_builder_controls();
	for script in &scripts {
		for native in [false, true] {
			let mut sources = rune::Sources::new();
			sources
				.insert(rune::Source::memory(script.as_str()).unwrap())
				.unwrap();
			let FileProgram::Checked(main) = files
				.compile(
					&mut sources,
					&context,
					&mut rune::Diagnostics::new(),
					1,
					&mut rune::compile::NoopSourceLoader::default(),
				)
				.unwrap()
			else {
				panic!("expected checked file for {script}")
			};
			let mut run = main.prepare(&[], Default::default(), native).unwrap();
			let outcome = run.drive(100_000, |_| true, || false).unwrap();
			run.close().unwrap();
			assert!(
				matches!(outcome, FileOutcome::Complete),
				"{script}, native={native}"
			);
		}
		eprintln!("builder control {script}");
	}
	lifecycle.finish(false).unwrap();
	scripts.len()
}
