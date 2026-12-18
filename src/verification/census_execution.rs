//! Live stock/fresh execution for census entries with declared safe inputs.
use rune::execution::{
	error::{Detail, ErrorKind, ErrorOrigin, ErrorProjection, is_missing_method_wording_change},
	execute::Executor,
	frontend,
	heap::{Limits, Store},
	value::Scalar,
};
use rune::{Diagnostics, Hash, Source, Sources};
use serde_json::{Value, json};
use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	io::{BufRead, BufReader, Read, Write},
	os::{fd::AsRawFd, unix::process::CommandExt},
	path::Path,
	process::{Command, Stdio},
	time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(super) fn opaque_error(error: impl std::fmt::Debug) -> std::io::Error {
	std::io::Error::other(format!("{error:?}"))
}

fn reviewed_class(projection: ErrorProjection) -> Result<String, Box<dyn std::error::Error>> {
	match projection {
		ErrorProjection::Class(class) => Ok(format!("{class:?}")),
		other => Err(format!("unreviewed census error projection: {other:?}").into()),
	}
}

fn wall_ms() -> i64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_millis()
		.try_into()
		.unwrap()
}
fn sources(text: &str) -> Sources {
	let mut source = Sources::new();
	source
		.insert(Source::new("census.rn", text).unwrap())
		.unwrap();
	source
}
use super::clock::clock_check;

pub(super) fn child(
	input: &Path,
	engine: &str,
	clock: &str,
	fixture: &str,
) -> Result<Value, Box<dyn std::error::Error>> {
	if !matches!(fixture, "" | "orders" | "journey") {
		return Err("unreviewed census fixture".into());
	}
	let original = std::fs::read_to_string(input)?;
	let source = super::enrollment::augment_source(&original)?;
	let lifecycle = crate::lifecycle::Lifecycle::new(true)?;
	let (context, http) = super::enrollment::context(&lifecycle);
	let mut diagnostics = Diagnostics::new();
	let started = Instant::now();
	let before = wall_ms();
	let (outcome, clock_value) = match engine {
		"stock" => {
			let mut src = sources(&source);
			let mut vm = rune::prepare(&mut src)
				.with_context(&context)
				.with_diagnostics(&mut diagnostics)
				.build_vm()?;
			let arguments = if fixture == "journey" {
				Some(super::journey::stock_arguments()?)
			} else {
				None
			};
			let result = rune::runtime::budget::with(2_000_000, || match arguments {
				Some(args) => vm.call(["main"], (args,)),
				None => vm.call(["main"], ()),
			})
			.call();
			match result {
				Ok(value) => {
					let clock_value = value.as_integer::<i64>().ok();
					(
						json!({"status":"value","typed":super::enrollment::typed_stock(&value, 0)}),
						clock_value,
					)
				}
				Err(e) => {
					let class = reviewed_class(e.error_class())?;
					let args: Vec<_> = e
						.invocation_context()
						.map(|c| match c {
							rune::runtime::InvocationContext::BadArgument { arg } => arg,
						})
						.collect();
					let origin = origin_name(e.origin());
					let site = e.first_location().and_then(|at| {
						let inst = at.unit.debug_info()?.instruction_at(at.ip)?;
						let range = inst.span.range();
						Some(
							json!({"source":inst.source_id.into_index(),"start":range.start,"end":range.end}),
						)
					});
					(
						json!({"status":"error","class":class,"origin":origin,"arguments":args,"site":site,"message":e.error().to_string()}),
						None,
					)
				}
			}
		}
		"fresh" => {
			let mut src = sources(&source);
			let program =
				frontend::compile(&mut src, &context, &mut diagnostics, 1).map_err(opaque_error)?;
			let main = program
				.function(Hash::type_hash(["main"]))
				.ok_or("fresh main missing")?;
			let mut store = Store::new(Limits::default()).map_err(opaque_error)?;
			let mut executor = Executor::new().map_err(opaque_error)?;
			executor
				.set_host_runtime(Some(context.execution_runtime()?))
				.map_err(opaque_error)?;
			let arguments = if fixture == "journey" {
				Some(super::journey::execution_arguments(&mut store)?)
			} else {
				None
			};
			let borrowed = arguments.iter().collect::<Vec<_>>();
			let execution = executor.invoke(&program, &mut store, main, &borrowed, 2_000_000);
			if let Some(root) = arguments {
				store.root_release(root).map_err(opaque_error)?;
			}
			match execution {
				Ok(root) => {
					let clock_value = match store.root_scalar(&root).map_err(opaque_error)? {
						Some(Scalar::I64(v)) => Some(v),
						_ => None,
					};
					let outcome = json!({"status":"value","typed":super::enrollment::typed_execution(&mut store, &mut executor, &program, &root, 0)});
					store.root_release(root).map_err(opaque_error)?;
					(outcome, clock_value)
				}
				Err(e) => {
					let class = reviewed_class(e.error.error_class())?;
					let host = e.error.kind == ErrorKind::Host
						|| matches!(
							e.error.detail,
							Detail::HostMessage { .. }
								| Detail::HostExpectedType { .. }
								| Detail::HostExpectedNumber { .. }
						);
					let origin = if host { "host" } else { "script" };
					let arguments: Vec<usize> = if host {
						e.error
							.detail
							.numeric_argument()
							.map(|(_, arg)| usize::from(arg))
							.into_iter()
							.collect()
					} else {
						Vec::new()
					};
					let site = e
						.error
						.location
						.map(|at| json!({"source":at.source,"start":at.start,"end":at.end}));
					(
						json!({"status":"error","class":class,"origin":origin,"arguments":arguments,"site":site,"message":e.message(&program).to_string()}),
						None,
					)
				}
			}
		}
		_ => return Err("invalid census engine".into()),
	};
	let after = wall_ms();
	let elapsed = started.elapsed().as_millis();
	let clock_ok = clock_check(clock, clock_value, before, after, elapsed);
	drop(context);
	drop(http);
	lifecycle.close()?;
	Ok(json!({"outcome":outcome,"clock":clock,"clock_ok":clock_ok,"lifecycle_closed":true}))
}

const PLAN: &str = include_str!("../../tools/verify/fixtures/census/execution.tsv");
#[derive(Clone)]
struct Plan<'a> {
	id: &'a str,
	mode: &'a str,
	reason: &'a str,
	fixture: &'a str,
	clock: &'a str,
}
fn plan() -> Result<Vec<Plan<'static>>, Box<dyn std::error::Error>> {
	let mut lines = PLAN.lines();
	if lines.next() != Some("id\tmode\treason\tfixture\tclock") {
		return Err("invalid census execution table header".into());
	}
	let mut ids = BTreeSet::new();
	let mut rows = Vec::new();
	for line in lines {
		let fields: Vec<_> = line.split('\t').collect();
		let [id, mode, reason, fixture, clock]: [&str; 5] = fields
			.try_into()
			.map_err(|_| "invalid census execution row")?;
		if id.is_empty()
			|| !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
			|| !ids.insert(id)
			|| !matches!(mode, "execute" | "admission-only")
			|| !matches!(fixture, "" | "orders" | "journey")
			|| !matches!(clock, "" | "wall" | "monotonic")
			|| (mode == "execute" && !reason.is_empty())
			|| (mode == "admission-only" && reason.is_empty())
		{
			return Err("invalid census execution policy".into());
		}
		rows.push(Plan {
			id,
			mode,
			reason,
			fixture,
			clock,
		});
	}
	if rows.len() != 244 {
		return Err("wrong census execution policy count".into());
	}
	Ok(rows)
}

fn snapshot(root: &Path) -> Result<Value, Box<dyn std::error::Error>> {
	fn walk(
		root: &Path,
		dir: &Path,
		items: &mut Vec<Value>,
	) -> Result<(), Box<dyn std::error::Error>> {
		let mut children = fs::read_dir(dir)?
			.map(|e| e.map(|x| x.path()))
			.collect::<Result<Vec<_>, _>>()?;
		children.sort();
		for path in children {
			let meta = fs::symlink_metadata(&path)?;
			let relative = path
				.strip_prefix(root)?
				.to_str()
				.ok_or("non-UTF8 scratch path")?;
			use std::os::unix::fs::PermissionsExt;
			if meta.is_dir() {
				items.push(
					json!({"path":relative,"kind":"dir","mode":meta.permissions().mode() & 0o7777}),
				);
				walk(root, &path, items)?;
			} else if meta.is_file() {
				items.push(json!({"path":relative,"kind":"file","mode":meta.permissions().mode() & 0o7777,"sha256":super::census::hash_file(&path)?}));
			} else if meta.file_type().is_symlink() {
				items
					.push(json!({"path":relative,"kind":"symlink","target":fs::read_link(&path)?}));
			} else {
				return Err("unsupported census scratch entry".into());
			}
			if items.len() > 10_000 {
				return Err("census scratch entry limit exceeded".into());
			}
		}
		Ok(())
	}
	let mut items = Vec::new();
	walk(root, root, &mut items)?;
	Ok(json!(items))
}

const CASE_MOUNTS: [(&str, usize); 2] = [("/work", 64 << 20), ("/report", 4 << 20)];

fn case_mounts(command: &mut Command) {
	for (path, bytes) in CASE_MOUNTS {
		command.args(["--size", &bytes.to_string(), "--tmpfs", path]);
	}
}

// Exercise the filesystem caps independently of the observer's file-size limit.
fn check_case_mounts() -> super::Result<()> {
	for (path, bytes) in CASE_MOUNTS {
		let mut command = Command::new("/usr/bin/bwrap");
		command.args([
			"--die-with-parent",
			"--ro-bind",
			"/usr",
			"/usr",
			"--ro-bind",
			"/lib",
			"/lib",
			"--ro-bind",
			"/lib64",
			"/lib64",
		]);
		case_mounts(&mut command);
		let output = command
			.args([
				"--",
				"/usr/bin/fallocate",
				"-l",
				&(bytes + 4096).to_string(),
				&format!("{path}/control"),
			])
			.env_clear()
			.output()?;
		if output.status.success()
			|| !String::from_utf8_lossy(&output.stderr).contains("No space left on device")
		{
			return Err(format!(
				"census tmpfs cap control {path}: {}: {}",
				output.status,
				String::from_utf8_lossy(&output.stderr)
			)
			.into());
		}
	}
	Ok(())
}

fn invoke(
	binary: &Path,
	input: &Path,
	repo: &Path,
	output: &Path,
	item: &Plan<'_>,
	engine: &str,
) -> Result<Value, Box<dyn std::error::Error>> {
	let run_dir = output.join(item.id).join(engine);
	fs::create_dir_all(&run_dir)?;
	let source = fs::File::open(input)?;
	let input_fd = source.as_raw_fd();
	let mut command = Command::new("/usr/bin/timeout");
	command
		.args([
			"--signal=TERM",
			"--kill-after=2s",
			"30s",
			"/usr/bin/prlimit",
			"--cpu=25",
			"--as=2147483648",
			"--fsize=67108864",
			"--core=0",
			"--",
			"/usr/bin/bwrap",
			"--die-with-parent",
			"--unshare-net",
			"--clearenv",
			"--ro-bind",
			"/usr",
			"/usr",
			"--ro-bind",
			"/lib",
			"/lib",
			"--ro-bind",
			"/lib64",
			"/lib64",
			"--proc",
			"/proc",
			"--dev",
			"/dev",
			"--tmpfs",
			"/tmp",
			"--ro-bind-data",
		])
		.arg(input_fd.to_string())
		.arg("/input.rn")
		.arg("--ro-bind")
		.arg(binary)
		.arg("/observer");
	case_mounts(&mut command);
	command
		.args([
			"--dir",
			"/work/run",
			"--chdir",
			"/work/run",
			"--setenv",
			"HOME",
			"/work/run",
			"--setenv",
			"PATH",
			"/usr/bin:/bin",
			"--setenv",
			"LANG",
			"C.UTF-8",
			"--setenv",
			"TZ",
			"UTC",
			"--setenv",
			"TMPDIR",
			"/tmp",
			"--",
			"/usr/bin/sh",
			"-c",
			// The host opens both case directories and installs the fixture
			// before letting the shell exec the observer with its ordinary stdin.
			"echo $$; IFS= read -r ready && [ \"$ready\" = ready ] && exec \"$@\" </dev/null",
			"census",
			"/observer",
			"--child",
			"census-exec",
			"/input.rn",
			engine,
			item.clock,
			"/report/result.json",
			item.fixture,
		])
		.env_clear()
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	// SAFETY: fcntl only changes this inherited descriptor in the child.
	// bwrap consumes it to make a read-only copy of the script.
	unsafe {
		command.pre_exec(move || {
			if libc::fcntl(input_fd, libc::F_SETFD, 0) < 0 {
				return Err(std::io::Error::last_os_error());
			}
			Ok(())
		});
	}
	let mut child = command.spawn()?;
	let prepare = (|| -> super::Result<(fs::File, fs::File)> {
		let mut pid = String::new();
		let stdout = child.stdout.as_mut().ok_or("missing census stdout")?;
		BufReader::new(stdout.take(32)).read_line(&mut pid)?;
		let pid: u32 = pid.trim_end().parse()?;
		let root = Path::new("/proc").join(pid.to_string()).join("root");
		let work_fd = fs::File::open(root.join("work"))?;
		let report_fd = fs::File::open(root.join("report"))?;
		let work = Path::new("/proc/self/fd").join(work_fd.as_raw_fd().to_string());
		if item.fixture == "orders" {
			fs::create_dir(work.join("data"))?;
			fs::copy(
				repo.join("demos/data/orders.json"),
				work.join("data/orders.json"),
			)?;
		}
		if item.fixture == "journey" {
			super::journey::setup(repo, &work)?;
		}
		child
			.stdin
			.as_mut()
			.ok_or("missing census stdin")?
			.write_all(b"ready\n")?;
		Ok((work_fd, report_fd))
	})();
	drop(child.stdin.take());
	let result = child.wait_with_output()?;
	fs::write(run_dir.join("stdout"), &result.stdout)?;
	fs::write(run_dir.join("stderr"), &result.stderr)?;
	let (work_fd, report_fd) = prepare.map_err(|e| {
		format!(
			"census {} {engine} setup: {e}; {}",
			item.id,
			String::from_utf8_lossy(&result.stderr)
		)
	})?;
	// The directory handles keep both mounts alive after exit, even on
	// timeout. Preserve diagnostic paths and symlinks outside the watchdog.
	let handles = Path::new("/proc")
		.join(std::process::id().to_string())
		.join("fd");
	let work = run_dir.join("work");
	let report = run_dir.join("report");
	for (fd, dest) in [(&work_fd, &work), (&report_fd, &report)] {
		let export = Command::new("/usr/bin/cp")
			.args(["-aT", "--no-preserve=ownership", "--"])
			.arg(handles.join(fd.as_raw_fd().to_string()).join("."))
			.arg(dest)
			.output()?;
		if !export.status.success() {
			return Err(format!(
				"census evidence copy: {}",
				String::from_utf8_lossy(&export.stderr)
			)
			.into());
		}
	}
	if !result.status.success() {
		return Err(format!(
			"census execution {} {engine} failed: {}",
			item.id, result.status
		)
		.into());
	}
	if result.stdout.len() > 2_097_152 || result.stderr.len() > 2_097_152 {
		return Err("census output cap exceeded".into());
	}
	let observation: Value = serde_json::from_slice(&fs::read(report.join("result.json"))?)?;
	if observation["clock_ok"] != true || observation["lifecycle_closed"] != true {
		return Err("census clock or lifecycle check failed".into());
	}
	if item.fixture == "journey" {
		super::journey::check(&work, &result.stdout, &observation)?;
	}
	Ok(
		json!({"observation":observation,"stdout":result.stdout,"stderr":result.stderr,"files":snapshot(&work)?}),
	)
}

pub(super) fn admission_only_reason(id: &str, class: &str, reason: &str) -> bool {
	if id == "0212" {
		return class == "both-admit" && reason == "zero-arg-async-file-entry";
	}
	if class == "both-admit" {
		return matches!(reason, "no-main" | "main-requires-arguments");
	}
	reason == class
}

pub(super) fn run(
	binary: &Path,
	fixtures: &Path,
	repo: &Path,
	out: &Path,
	admissions: &BTreeMap<&str, &str>,
) -> Result<Value, Box<dyn std::error::Error>> {
	check_case_mounts()?;
	let policies = plan()?;
	let output = out.join("live-execution");
	fs::create_dir(&output)?;
	let mut executed = 0;
	let mut compile_only = Vec::new();
	let mut differences = Vec::new();
	for item in policies {
		let class = admissions
			.get(item.id)
			.ok_or("missing census admission policy")?;
		if item.mode == "admission-only" {
			if !admission_only_reason(item.id, class, item.reason) {
				return Err(
					format!("census admission-only policy mismatch for {}", item.id).into(),
				);
			}
			compile_only.push(json!({"id":item.id,"reason":item.reason}));
			continue;
		}
		if *class != "both-admit" || item.id == "0212" {
			return Err("execution requires both-admit policy".into());
		}
		let input = fixtures
			.join("census/inputs")
			.join(format!("{}.rn", item.id));
		let comparison = (|| -> Result<bool, Box<dyn std::error::Error>> {
			let mut vm_row = invoke(binary, &input, repo, &output, &item, "stock")?;
			let mut engine_row = invoke(binary, &input, repo, &output, &item, "fresh")?;
			if !item.clock.is_empty() {
				for observed in [&mut vm_row, &mut engine_row] {
					if observed["observation"]["outcome"]["status"] != "value" {
						return Err("clock case did not return a value".into());
					}
					observed["observation"]["outcome"]["typed"] =
						json!({"clock-envelope":"passed"});
				}
			}
			Ok(equivalent(&vm_row, &engine_row))
		})();
		executed += 1;
		match comparison {
			Ok(true) => {}
			Ok(false) => {
				differences.push(json!({"id":item.id,"reason":"live observations differ"}))
			}
			Err(e) => differences.push(json!({"id":item.id,"reason":e.to_string()})),
		}
	}
	let summary =
		json!({"executed":executed,"admission_only":compile_only,"differences":differences});
	let mut file = std::fs::OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(output.join("RESULT.json"))?;
	use std::io::Write;
	serde_json::to_writer_pretty(&mut file, &summary)?;
	file.write_all(b"\n")?;
	if !summary["differences"].as_array().is_some_and(Vec::is_empty) {
		return Err(headline(&differences).into());
	}
	Ok(summary)
}

/// The headline's own control, run with the census self-check before any
/// live case: one difference, an invocation failure on several lines, more
/// cases than it names, and oversized reasons, each within its bounds.
pub(super) fn headline_self_check() -> Result<(), String> {
	let check = |ok: bool, what: &str| {
		if ok {
			Ok(())
		} else {
			Err(format!("census headline self-check failed: {what}"))
		}
	};
	let one = headline(&[json!({"id": "a", "reason": "live observations differ"})]);
	check(
		one == "unreviewed census execution differences (1 cases): a: live observations differ",
		"one case",
	)?;
	let failed = headline(&[
		json!({"id": "b", "reason": "census execution b fresh failed: exit status: 124\nmore"}),
	]);
	check(
		!failed.contains('\n')
			&& failed.contains("b: census execution b fresh failed: exit status: 124 more"),
		"one line",
	)?;
	let many: Vec<Value> = (0..9)
		.map(|i| json!({"id": format!("c{i}"), "reason": "differ"}))
		.collect();
	let line = headline(&many);
	check(
		line.starts_with("unreviewed census execution differences (9 cases): c0: differ; c1: differ; c2: differ; c3: differ")
			&& line.ends_with(" (+5 more)"),
		"case bound",
	)?;
	let huge = headline(&[
		json!({"id": "d", "reason": "x".repeat(100_000)}),
		json!({"id": "e", "reason": "y"}),
	]);
	check(
		huge.len() <= HEADLINE_BYTES
			&& huge.contains("(2 cases)")
			&& huge.contains("d: xxx")
			&& huge.contains("..."),
		"byte bound",
	)?;
	let wide = headline(&[json!({"id": "f", "reason": "é".repeat(4000)})]);
	check(
		wide.len() <= HEADLINE_BYTES && wide.contains("(1 cases)"),
		"UTF-8 bound",
	)
}

/// Cases a census headline names before it counts the rest.
const HEADLINE_CASES: usize = 4;
/// The headline's UTF-8 bytes, within the final's 16 KiB error cap.
const HEADLINE_BYTES: usize = 4096;
/// One case's reason, at most.
const REASON_BYTES: usize = 512;

/// The longest prefix of `text` within `limit` UTF-8 bytes, marked when cut.
fn cut(text: &str, limit: usize) -> String {
	if text.len() <= limit {
		return text.to_owned();
	}
	let mut end = limit.saturating_sub(3);
	while !text.is_char_boundary(end) {
		end -= 1;
	}
	format!("{}...", &text[..end])
}

/// One line naming the census differences: the total, the first cases
/// with their reasons, and how many were left out, within its byte bound
/// whatever the reasons hold.
pub(super) fn headline(differences: &[Value]) -> String {
	let total = differences.len();
	let one_line = |v: &Value| {
		v.as_str()
			.unwrap_or_default()
			.split_whitespace()
			.collect::<Vec<_>>()
			.join(" ")
	};
	let mut named: Vec<String> = differences
		.iter()
		.take(HEADLINE_CASES)
		.map(|d| {
			cut(
				&format!("{}: {}", one_line(&d["id"]), one_line(&d["reason"])),
				REASON_BYTES,
			)
		})
		.collect();
	let head = format!("unreviewed census execution differences ({total} cases): ");
	loop {
		let left = total - named.len();
		let tail = if left > 0 {
			format!(" (+{left} more)")
		} else {
			String::new()
		};
		let line = format!("{head}{}{tail}", named.join("; "));
		if line.len() <= HEADLINE_BYTES || named.is_empty() {
			return line;
		}
		named.pop();
	}
}

fn origin_name(origin: ErrorOrigin) -> &'static str {
	match origin {
		ErrorOrigin::Script => "script",
		ErrorOrigin::Host => "host",
		ErrorOrigin::Unknown => "unknown",
	}
}

fn field<'a>(outcome: &'a serde_json::Map<String, Value>, name: &str) -> Option<&'a str> {
	outcome.get(name).and_then(Value::as_str)
}

/// Observable equivalence: every field must match, except that origin is compared only
/// when both engines know it, and a TypeMismatch message may differ by the reviewed D1
/// missing-method rewrite. The class itself was already required to be reviewed.
fn equivalent(vm_row: &Value, engine_row: &Value) -> bool {
	let (Some(vm_outcome), Some(engine_outcome)) = (
		vm_row["observation"]["outcome"].as_object(),
		engine_row["observation"]["outcome"].as_object(),
	) else {
		return vm_row == engine_row;
	};
	if vm_outcome.get("status") != Some(&json!("error"))
		|| engine_outcome.get("status") != Some(&json!("error"))
	{
		return vm_row == engine_row;
	}
	let mut vm_rest = vm_row.clone();
	let mut engine_rest = engine_row.clone();
	vm_rest["observation"]["outcome"] = Value::Null;
	engine_rest["observation"]["outcome"] = Value::Null;
	if vm_rest != engine_rest {
		return false;
	}
	let mut vm_fields = vm_outcome.clone();
	let mut engine_fields = engine_outcome.clone();
	for key in ["status", "class", "arguments", "site", "origin", "message"] {
		vm_fields.remove(key);
		engine_fields.remove(key);
	}
	if vm_fields != engine_fields {
		return false;
	}
	for field in ["class", "arguments", "site"] {
		if vm_outcome.get(field) != engine_outcome.get(field) {
			return false;
		}
	}
	match (field(vm_outcome, "origin"), field(engine_outcome, "origin")) {
		(Some("unknown"), Some(_)) | (Some(_), Some("unknown")) => {}
		(a, b) if a == b => {}
		_ => return false,
	}
	match (
		field(vm_outcome, "message"),
		field(engine_outcome, "message"),
	) {
		(Some(a), Some(b)) if a == b => true,
		(Some(a), Some(b)) => {
			vm_outcome.get("class") == Some(&json!("TypeMismatch"))
				&& is_missing_method_wording_change(a, b)
		}
		_ => false,
	}
}

fn sample_error(origin: &str, message: &str) -> Value {
	json!({"observation":{"outcome":{"status":"error","class":"TypeMismatch","origin":origin,
		"arguments":[],"site":{"source":0,"start":4,"end":9},"message":message},"clock_ok":true}})
}

/// Runs in every census self-check: the test target has no libtest harness.
pub(super) fn equivalence_self_check() -> Result<usize, Box<dyn std::error::Error>> {
	let generic_message = "Type `std::i64` has no matching method";
	let named_message = "Type `std::i64` has no method named `len`";
	let mut moved = sample_error("script", generic_message);
	moved["observation"]["outcome"]["site"]["start"] = json!(5);
	let mut class = sample_error("script", generic_message);
	class["observation"]["outcome"]["class"] = json!("IndexOutOfBounds");
	let mut streams = sample_error("script", generic_message);
	streams["observation"]["clock_ok"] = json!(false);
	let mut extra = sample_error("script", generic_message);
	extra["observation"]["outcome"]["extra"] = json!(1);
	let cases = [
		(
			sample_error("script", generic_message),
			sample_error("script", generic_message),
			true,
		),
		(
			sample_error("unknown", generic_message),
			sample_error("script", named_message),
			true,
		),
		(
			sample_error("host", generic_message),
			sample_error("script", generic_message),
			false,
		),
		(
			sample_error("script", generic_message),
			sample_error("script", "different"),
			false,
		),
		(sample_error("script", generic_message), moved, false),
		(sample_error("script", generic_message), class, false),
		(sample_error("script", generic_message), streams, false),
		(sample_error("script", generic_message), extra, false),
	];
	for (i, (a, b, expected)) in cases.iter().enumerate() {
		if equivalent(a, b) != *expected {
			return Err(format!("census equivalence self-check {i} failed").into());
		}
	}
	Ok(cases.len())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn equivalence_compares_every_observable_field() {
		assert_eq!(equivalence_self_check().unwrap(), 8);
	}

	#[test]
	fn execution_plan_accounts_for_every_case() {
		let rows = plan().unwrap();
		assert_eq!(rows.len(), 244);
		assert_eq!(rows.iter().filter(|row| row.mode == "execute").count(), 71);
		assert_eq!(
			rows.iter().filter(|row| row.reason == "no-main").count(),
			16
		);
		assert_eq!(
			rows.iter()
				.filter(|row| row.reason == "main-requires-arguments")
				.count(),
			4
		);
		let async_entry = rows.iter().find(|row| row.id == "0212").unwrap();
		assert_eq!(async_entry.mode, "admission-only");
		assert!(admission_only_reason(
			"0212",
			"both-admit",
			async_entry.reason
		));
		assert!(!admission_only_reason(
			"0213",
			"both-admit",
			async_entry.reason
		));
	}
	#[test]
	fn the_headline_names_cases_within_its_bounds() {
		headline_self_check().unwrap();
	}

	#[test]
	fn clock_envelopes_do_not_accept_missing_or_outside_values() {
		assert!(clock_check("wall", Some(11), 10, 12, 4));
		assert!(!clock_check("wall", Some(9), 10, 12, 4));
		assert!(!clock_check("wall", None, 10, 12, 4));
		assert!(clock_check("monotonic", Some(4), 0, 0, 5));
		assert!(!clock_check("monotonic", Some(-1), 0, 0, 5));
	}
}
