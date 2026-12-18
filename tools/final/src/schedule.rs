//! What admission observed of each stage (ADR 0288): when its readiness
//! was established, each gate it was then refused at, and when it started
//! and ended; and when the controller blocked between passes and what woke
//! it. Only a change is recorded. Times are the controller's decision
//! times, seconds since the final began; a refusal says the gate refused
//! then, not that it would have refused until the next record.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// The terminal record, as written and as revalidation reads it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
	pub schema: u64,
	pub stages: Vec<StageTrace>,
	pub controller: Vec<ControllerEvent>,
	/// Effective jobserver pool width and resource observation recorded before
	/// any stage starts (ADR 0407 Decision 1).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub pool: Option<PoolObservation>,
	/// Jobserver FIFO restorations and reconciliation/return errors recorded
	/// by the controller; omitted when no mismatch or error occurred.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub jobserver: Vec<JobserverEvent>,
	/// ADR 0409 Decision 6 schedule summary: excess reservation, root-lane
	/// occupancy and blocker-partitioned idle gaps, and last required stage.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub metrics: Option<ScheduleMetrics>,
}

/// One timed phase interval of a two-phase test stage with the jobserver
/// weight actually held during that interval (ADR 0409 Decision 6).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PhaseInterval {
	pub started: f64,
	pub ended: f64,
	pub weight: usize,
}

/// The queued-to-finished run interval of a two-phase test stage (ADR 0409 Decision 6).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RunInterval {
	pub queued: f64,
	/// Jobserver tokens held while queued (always 0 under Decision 2).
	pub queued_weight: usize,
	pub acquired: f64,
	pub started: f64,
	pub ended: f64,
	/// Jobserver tokens held during the run (exact declared width).
	pub weight: usize,
}

/// Per-stage two-phase execution record (ADR 0409 Decisions 1, 2, 3 and 6).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TwoPhaseTrace {
	pub declared_weight: usize,
	pub early_lane_release: bool,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub lane_released: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub build: Option<PhaseInterval>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bind: Option<PhaseInterval>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub run: Option<RunInterval>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub doc_test: Option<PhaseInterval>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub fallback: Option<PhaseInterval>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub fallback_reason: Option<String>,
	/// Phase that failed when a two-phase stage fails (`init`, `build`,
	/// `doc_list`, `bind`, `discover`, `run`, `doc_test`, `fallback`, `queued`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub failed_phase: Option<String>,
}

/// Idle gaps on the root `target/debug` lane partitioned by interval-bound
/// blocker, distinguishing owned reservations from observed nested borrowing
/// and queued-run token blocks (ADR 0409 Decision 6).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IdleGapBreakdown {
	pub no_ready_writer: f64,
	pub tokens_owned: f64,
	pub tokens_nested_borrow: f64,
	pub queued_run_tokens_owned: f64,
	pub queued_run_tokens_nested_borrow: f64,
	pub producer: f64,
	pub barrier: f64,
	pub handoff: f64,
}

/// Root `target/debug` writer occupancy and idle gaps (ADR 0409 Decision 6).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RootLaneSummary {
	pub span_seconds: f64,
	pub writer_occupancy_seconds: f64,
	pub idle_gap_seconds: f64,
	pub idle_gaps: IdleGapBreakdown,
	pub writers: Vec<String>,
}

/// Excess reservation summary with strictly comparable cohorts and calculations
/// separating compile-only excess from whole-phase reservation upper bounds
/// (ADR 0409 Decision 6).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExcessReservationSummary {
	/// Compile-only excess `(weight - 1) * compile_seconds` across the 13
	/// two-phase stages (`0.0` when build/bind/doc hold weight 1).
	pub two_phase_compile_excess_token_seconds: f64,
	/// Step 1 0408 FINAL-v1 compile-only excess for the exact same 13-stage cohort.
	pub baseline_0408_two_phase_compile_excess_token_seconds: f64,
	/// Whole-phase reservation upper bound `(weight - 1) * fallback_seconds`
	/// for any two-phase stages that fell back to single-Cargo execution.
	pub two_phase_fallback_whole_stage_bound_token_seconds: f64,
	pub fallback_count: usize,
	/// Whole-stage reservation upper bound `(weight - 1) * (ended - started)`
	/// across the remaining non-two-phase, non-`rune-suite`, non-`ALONE`
	/// weight>1 stages (explicitly a whole-stage bound, not compile-only excess).
	pub single_phase_whole_stage_bound_token_seconds: f64,
	/// Step 1 0408 FINAL-v1 whole-stage bound (`3 * (ended - started)`) for
	/// the five historical single-phase weight=4 stages (`root-tests`,
	/// `polars-suite`, `final-controls`, `engine-image-controls`,
	/// `controller-controls`): `2,030.2` token-s.
	pub baseline_0408_single_phase_whole_stage_bound_token_seconds: f64,
	/// Step 1 0408 FINAL-v1 compile-only excess across all 18 non-`rune-suite`
	/// weight=4 stages (reported for compile-only reference; never compared
	/// against whole-stage bounds).
	pub baseline_0408_all_non_rune_suite_compile_excess_token_seconds: f64,
}

/// Top-level ADR 0409 Decision 6 metrics recorded in `SCHEDULE.json`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScheduleMetrics {
	pub excess_reservation: ExcessReservationSummary,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub root_debug_lane: Option<RootLaneSummary>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub last_required_stage: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub last_required_cleared_at: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PoolObservation {
	pub effective_width: usize,
	pub derived_width: usize,
	pub mem_available_bytes: u64,
	pub cpu_affinity: Vec<usize>,
	/// Either an ancestor's `memory.high` / `memory.max` or `"host margin"`.
	pub binding_limit: String,
	/// Diagnostic `memory.events` `high` counter delta over the final (if readable).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub memory_events_high_delta: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct JobserverEvent {
	pub at: f64,
	/// `restored`, `surplus`, `unreconciled_drain`, or `error`.
	pub event: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub stage: Option<String>,
	pub capacity: usize,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub observed: Option<usize>,
	#[serde(default)]
	pub restored: usize,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChildTrace {
	/// `build`, `list`, `run`, `doc test` or `contract case`.
	pub kind: String,
	pub label: String,
	/// When a queued full-width test run entered the stage own-slot queue.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub queued: Option<f64>,
	/// When a queued full-width test run received its stage own slots.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub acquired: Option<f64>,
	pub started: f64,
	pub ended: f64,
	pub cpu_user_seconds: f64,
	pub cpu_system_seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StageTrace {
	pub name: String,
	/// `waiting`, `running`, `passed`, `failed` or `not started`.
	pub state: String,
	/// When its producers, lanes and alone checks were first seen to pass.
	pub ready: Option<f64>,
	pub waits: Vec<Wait>,
	/// Controller observation after the last target/debug writer returned.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub debug_lane_released: Option<f64>,
	pub started: Option<f64>,
	pub ended: Option<f64>,
	/// User CPU-seconds attributed to this stage's reaped process tree.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cpu_user_seconds: Option<f64>,
	/// System CPU-seconds attributed to this stage's reaped process tree.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cpu_system_seconds: Option<f64>,
	/// Per-child command observations recorded by `rune-suite`.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub children: Vec<ChildTrace>,
	/// Two-phase execution intervals and weights recorded for ADR 0409 stages.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub two_phase: Option<TwoPhaseTrace>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Wait {
	pub at: f64,
	/// `producers`, `lanes`, `alone`, `disk`, `tokens` or `queued`.
	pub gate: String,
	/// The stages it waited on: unpassed producers, the earlier stage
	/// sharing a lane, or the stage that cut the pass short.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub behind: Vec<String>,
	/// The numbers the gate compared: free and needed bytes, or the weight.
	#[serde(default, skip_serializing_if = "Value::is_null")]
	pub evidence: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ControllerEvent {
	pub at: f64,
	/// `blocked` (waiting for a stage to end or a signal) or `woken`.
	pub event: String,
	/// What woke it: a stage's name, `signal`, or `tokens` (a write to the
	/// jobserver while a stage waited on tokens).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub by: Option<String>,
}

pub const GATES: [&str; 6] = ["producers", "lanes", "alone", "disk", "tokens", "queued"];
pub const CHILD_KINDS: [&str; 5] = ["build", "list", "run", "doc test", "contract case"];
pub const JOBSERVER_EVENTS: [&str; 4] = ["restored", "surplus", "unreconciled_drain", "error"];
const STATES: [&str; 5] = ["waiting", "running", "passed", "failed", "not started"];

/// The record as admission writes it.
pub struct Recorder {
	schedule: Schedule,
}

impl Recorder {
	pub fn new(names: &[String]) -> Self {
		Self {
			schedule: Schedule {
				schema: 1,
				stages: names
					.iter()
					.map(|n| StageTrace {
						name: n.clone(),
						state: "waiting".into(),
						ready: None,
						waits: vec![],
						debug_lane_released: None,
						started: None,
						ended: None,
						cpu_user_seconds: None,
						cpu_system_seconds: None,
						children: vec![],
						two_phase: None,
					})
					.collect(),
				controller: vec![],
				pool: None,
				jobserver: vec![],
				metrics: None,
			},
		}
	}

	/// The stage was refused at `gate`; written only when it differs from
	/// its last refusal (by gate and the stages it waited on).
	pub fn wait(
		&mut self,
		index: usize,
		at: f64,
		gate: &str,
		behind: Vec<String>,
		evidence: Value,
	) {
		let trace = &mut self.schedule.stages[index];
		if trace.started.is_some() {
			return;
		}
		if trace.waits.last().is_some_and(|w| {
			w.gate == gate
				&& w.behind == behind
				&& w.evidence.get("reason") == evidence.get("reason")
				&& w.evidence.get("nested_borrow") == evidence.get("nested_borrow")
		}) {
			return;
		}
		trace.waits.push(Wait {
			at,
			gate: gate.into(),
			behind,
			evidence,
		});
	}

	/// Its readiness checks passed; the first time only.
	pub fn ready(&mut self, index: usize, at: f64) {
		let trace = &mut self.schedule.stages[index];
		if trace.ready.is_none() {
			trace.ready = Some(at);
		}
	}

	pub fn start(&mut self, index: usize, at: f64) {
		let trace = &mut self.schedule.stages[index];
		trace.started = Some(at);
		trace.state = "running".into();
	}

	pub fn release_debug(&mut self, index: usize, at: f64) {
		self.schedule.stages[index].debug_lane_released = Some(at);
	}

	pub fn end(&mut self, index: usize, at: f64, passed: bool) {
		let trace = &mut self.schedule.stages[index];
		trace.ended = Some(at);
		trace.state = if passed { "passed" } else { "failed" }.into();
	}

	pub fn record_cpu(&mut self, index: usize, user: Option<f64>, system: Option<f64>) {
		let trace = &mut self.schedule.stages[index];
		trace.cpu_user_seconds = user;
		trace.cpu_system_seconds = system;
	}

	pub fn record_children(&mut self, index: usize, mut children: Vec<ChildTrace>) {
		children.sort_by(|a, b| {
			a.started
				.total_cmp(&b.started)
				.then_with(|| a.ended.total_cmp(&b.ended))
				.then_with(|| a.kind.cmp(&b.kind))
				.then_with(|| a.label.cmp(&b.label))
		});
		self.schedule.stages[index].children = children;
	}

	pub fn started_at(&self, index: usize) -> Option<f64> {
		self.schedule.stages[index].started
	}

	pub fn record_two_phase(&mut self, index: usize, trace: TwoPhaseTrace) {
		self.schedule.stages[index].two_phase = Some(trace);
	}

	pub fn record_metrics(&mut self, metrics: ScheduleMetrics) {
		self.schedule.metrics = Some(metrics);
	}

	pub fn stages(&self) -> &[StageTrace] {
		&self.schedule.stages
	}

	/// The controller blocked for an event, or was woken by one; a repeat
	/// of the last event is not written.
	pub fn controller(&mut self, at: f64, event: &str, by: Option<String>) {
		if event == "blocked"
			&& self
				.schedule
				.controller
				.last()
				.is_some_and(|e| e.event == "blocked")
		{
			return;
		}
		self.schedule.controller.push(ControllerEvent {
			at,
			event: event.into(),
			by,
		});
	}

	/// Record the jobserver pool observation and effective width.
	pub fn record_pool(&mut self, pool: PoolObservation) {
		self.schedule.pool = Some(pool);
	}

	/// Record a jobserver FIFO restoration, mismatch, unreconciled drain, or error.
	pub fn jobserver(&mut self, event: JobserverEvent) {
		self.schedule.jobserver.push(event);
	}

	/// The record, a stage that never started marked so, with no end.
	pub fn finish(mut self) -> Schedule {
		for trace in &mut self.schedule.stages {
			if trace.started.is_none() {
				trace.state = "not started".into();
			}
		}
		self.schedule
	}
}

/// A schedule's own consistency, against the final's selected stages:
/// exactly those stages, known gates and states, finite nonnegative times
/// in order, and a state that agrees with its start and end.
pub fn validate(schedule: &Schedule, selected: &[String]) -> Result<()> {
	ensure!(schedule.schema == 1, "unknown schedule schema");
	let names: Vec<&String> = schedule.stages.iter().map(|s| &s.name).collect();
	ensure!(
		names == selected.iter().collect::<Vec<_>>(),
		"schedule stages differ from the selection"
	);
	let time = |t: f64| t.is_finite() && t >= 0.0;
	for s in &schedule.stages {
		ensure!(
			STATES.contains(&s.state.as_str()),
			"{}: unknown state {}",
			s.name,
			s.state
		);
		let mut last = 0.0;
		for w in &s.waits {
			ensure!(
				GATES.contains(&w.gate.as_str()),
				"{}: unknown gate {}",
				s.name,
				w.gate
			);
			ensure!(
				time(w.at) && w.at >= last,
				"{}: wait times out of order",
				s.name
			);
			last = w.at;
			let known: BTreeSet<&String> = selected.iter().collect();
			ensure!(
				w.behind.iter().all(|b| known.contains(b)),
				"{}: waits on an unknown stage",
				s.name
			);
		}
		for t in [
			s.ready,
			s.started,
			s.ended,
			s.cpu_user_seconds,
			s.cpu_system_seconds,
		]
		.into_iter()
		.flatten()
		{
			ensure!(time(t), "{}: a time is not finite and nonnegative", s.name);
		}
		let mut child_last = 0.0;
		for child in &s.children {
			ensure!(
				CHILD_KINDS.contains(&child.kind.as_str()),
				"{}: unknown child kind {}",
				s.name,
				child.kind
			);
			ensure!(
				time(child.started)
					&& time(child.ended)
					&& time(child.cpu_user_seconds)
					&& time(child.cpu_system_seconds),
				"{}: child {} has invalid time or CPU value",
				s.name,
				child.label
			);
			if let Some(q) = child.queued {
				ensure!(
					time(q) && q <= child.started,
					"{}: child {} has invalid queued time",
					s.name,
					child.label
				);
				if let Some(start) = s.started {
					ensure!(
						q >= start,
						"{}: child {} queued before stage",
						s.name,
						child.label
					);
				}
			}
			if let Some(a) = child.acquired {
				ensure!(
					time(a) && a <= child.started,
					"{}: child {} has invalid acquired time",
					s.name,
					child.label
				);
				if let Some(q) = child.queued {
					ensure!(
						q <= a,
						"{}: child {} acquired before queued",
						s.name,
						child.label
					);
				}
				if let Some(start) = s.started {
					ensure!(
						a >= start,
						"{}: child {} acquired before stage",
						s.name,
						child.label
					);
				}
			}
			ensure!(
				child.started <= child.ended,
				"{}: child {} ended before it started",
				s.name,
				child.label
			);
			ensure!(
				child.started >= child_last,
				"{}: child records out of order",
				s.name
			);
			if let Some(start) = s.started {
				ensure!(
					child.started >= start,
					"{}: child {} started before stage",
					s.name,
					child.label
				);
			}
			if let Some(end) = s.ended {
				ensure!(
					child.ended <= end,
					"{}: child {} ended after stage",
					s.name,
					child.label
				);
			}
			child_last = child.started;
		}
		if let Some(start) = s.started {
			// The writer establishes readiness before it starts a stage.
			ensure!(
				s.ready.is_some_and(|r| r <= start),
				"{}: started without being ready first",
				s.name
			);
			ensure!(
				s.waits.last().is_none_or(|w| w.at <= start),
				"{}: waited after it started",
				s.name
			);
		}
		if let Some(at) = s.debug_lane_released {
			ensure!(
				s.name == "rune-suite"
					&& time(at)
					&& s.started.is_some_and(|t| t <= at)
					&& s.ended.is_none_or(|t| at <= t),
				"invalid debug lane release"
			);
		}
		if let Some(tp) = &s.two_phase {
			ensure!(
				tp.declared_weight >= 1,
				"{}: invalid declared_weight",
				s.name
			);
			let check_interval =
				|label: &str, iv: &PhaseInterval, expected_wt: usize| -> Result<()> {
					ensure!(
						time(iv.started) && time(iv.ended) && iv.started <= iv.ended,
						"{}: invalid {label} interval",
						s.name
					);
					ensure!(
						iv.weight == expected_wt,
						"{}: {label} held weight {} != expected {}",
						s.name,
						iv.weight,
						expected_wt
					);
					if let Some(st) = s.started {
						ensure!(iv.started >= st, "{}: {label} started before stage", s.name);
					}
					if let Some(en) = s.ended {
						ensure!(iv.ended <= en, "{}: {label} ended after stage", s.name);
					}
					Ok(())
				};
			if let Some(at) = tp.lane_released {
				ensure!(
					tp.early_lane_release
						&& time(at)
						&& s.started.is_some_and(|t| t <= at)
						&& s.ended.is_none_or(|t| at <= t),
					"{}: invalid early lane release time",
					s.name
				);
			}
			if let Some(build) = &tp.build {
				check_interval("build", build, 1)?;
			}
			if let Some(bind) = &tp.bind {
				check_interval("bind", bind, 1)?;
				if let Some(build) = &tp.build {
					ensure!(
						build.ended <= bind.started,
						"{}: bind started before build ended",
						s.name
					);
				}
			}
			if let Some(run) = &tp.run {
				ensure!(
					run.queued_weight == 0,
					"{}: queued run held {} tokens (must be 0)",
					s.name,
					run.queued_weight
				);
				ensure!(
					run.weight == tp.declared_weight,
					"{}: run held weight {} != declared {}",
					s.name,
					run.weight,
					tp.declared_weight
				);
				ensure!(
					time(run.queued)
						&& time(run.acquired)
						&& time(run.started)
						&& time(run.ended)
						&& run.queued <= run.acquired
						&& run.acquired <= run.started
						&& run.started <= run.ended,
					"{}: invalid run interval ordering",
					s.name
				);
				if let Some(st) = s.started {
					ensure!(run.queued >= st, "{}: run queued before stage", s.name);
				}
				if let Some(en) = s.ended {
					ensure!(run.ended <= en, "{}: run ended after stage", s.name);
				}
				if let Some(bind) = &tp.bind {
					ensure!(
						bind.ended <= run.queued,
						"{}: run queued before bind ended",
						s.name
					);
				}
			}
			if let Some(doc) = &tp.doc_test {
				check_interval("doc_test", doc, 1)?;
				if let Some(run) = &tp.run {
					ensure!(
						run.ended <= doc.started,
						"{}: doc_test started before run ended",
						s.name
					);
				}
			}
			if let Some(fb) = &tp.fallback {
				check_interval("fallback", fb, tp.declared_weight)?;
				ensure!(
					tp.fallback_reason.as_deref().is_some_and(|r| !r.is_empty()),
					"{}: fallback missing fallback_reason",
					s.name
				);
				ensure!(
					tp.run.is_none() && tp.doc_test.is_none(),
					"{}: fallback cannot coexist with direct run or doc_test",
					s.name
				);
			}
			if let Some(ref fp) = tp.failed_phase {
				ensure!(
					matches!(
						fp.as_str(),
						"init"
							| "build"
							| "doc_list"
							| "bind"
							| "discover"
							| "run"
							| "doc_test"
							| "fallback"
							| "queued"
					),
					"{}: unknown failed_phase {fp}",
					s.name
				);
			}
		}
		match (s.started, s.ended, s.state.as_str()) {
			(None, None, "not started" | "waiting") => {}
			(Some(_), None, "running") => {}
			(Some(start), Some(end), "passed" | "failed") => {
				ensure!(start <= end, "{}: ended before it started", s.name);
			}
			_ => anyhow::bail!(
				"{}: state {} disagrees with its start and end",
				s.name,
				s.state
			),
		}
	}
	let mut last = 0.0;
	for e in &schedule.controller {
		ensure!(
			matches!(e.event.as_str(), "blocked" | "woken"),
			"unknown controller event {}",
			e.event
		);
		ensure!(time(e.at) && e.at >= last, "controller events out of order");
		ensure!(
			e.by.as_ref()
				.is_none_or(|b| b == "signal" || b == "tokens" || selected.contains(b)),
			"the controller was woken by an unknown stage"
		);
		last = e.at;
	}
	let mut js_last = 0.0;
	for e in &schedule.jobserver {
		ensure!(
			JOBSERVER_EVENTS.contains(&e.event.as_str()),
			"unknown jobserver event {}",
			e.event
		);
		ensure!(
			time(e.at) && e.at >= js_last,
			"jobserver events out of order"
		);
		ensure!(
			e.stage.as_ref().is_none_or(|s| selected.contains(s)),
			"jobserver event names an unknown stage"
		);
		ensure!(e.capacity >= 1, "jobserver event capacity must be positive");
		match e.event.as_str() {
			"restored" => {
				ensure!(
					e.restored > 0 && e.observed.is_some_and(|o| o + e.restored == e.capacity),
					"invalid restored jobserver event"
				);
			}
			"surplus" => {
				ensure!(
					e.restored == 0
						&& e.observed.is_some_and(|o| o > e.capacity)
						&& e.error.is_some(),
					"invalid surplus jobserver event"
				);
			}
			"unreconciled_drain" => {
				ensure!(
					e.restored == 0 && e.error.is_some(),
					"invalid unreconciled_drain jobserver event"
				);
			}
			"error" => {
				ensure!(e.error.is_some(), "jobserver error event missing message");
			}
			_ => unreachable!(),
		}
		js_last = e.at;
	}
	if let Some(pool) = &schedule.pool {
		ensure!(
			pool.effective_width >= 1 && pool.derived_width >= 1,
			"pool widths must be positive"
		);
		ensure!(
			!pool.binding_limit.is_empty(),
			"pool binding_limit must not be empty"
		);
	}
	if let Some(metrics) = &schedule.metrics {
		let ex = &metrics.excess_reservation;
		ensure!(
			time(ex.two_phase_compile_excess_token_seconds)
				&& time(ex.baseline_0408_two_phase_compile_excess_token_seconds)
				&& time(ex.two_phase_fallback_whole_stage_bound_token_seconds)
				&& time(ex.single_phase_whole_stage_bound_token_seconds)
				&& time(ex.baseline_0408_single_phase_whole_stage_bound_token_seconds)
				&& time(ex.baseline_0408_all_non_rune_suite_compile_excess_token_seconds),
			"invalid excess_reservation metric"
		);
		if let Some(root_lane) = &metrics.root_debug_lane {
			let g = &root_lane.idle_gaps;
			ensure!(
				time(root_lane.span_seconds)
					&& time(root_lane.writer_occupancy_seconds)
					&& time(root_lane.idle_gap_seconds)
					&& time(g.no_ready_writer)
					&& time(g.tokens_owned)
					&& time(g.tokens_nested_borrow)
					&& time(g.queued_run_tokens_owned)
					&& time(g.queued_run_tokens_nested_borrow)
					&& time(g.producer)
					&& time(g.barrier)
					&& time(g.handoff),
				"invalid root_debug_lane metric"
			);
		}
		if let Some(at) = metrics.last_required_cleared_at {
			ensure!(time(at), "invalid last_required_cleared_at");
		}
	}
	Ok(())
}
