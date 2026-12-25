//! Record 0032's gates: one driver for `run`, `eval` and the session, and
//! `.await` at each of them.
//!
//! Unix only and `test-support` only: the fixture that gives an input
//! something to await exists under that feature, and interruption is sent
//! as `SIGINT` the way a terminal sends it.
#![cfg(all(unix, feature = "test-support"))]
#[path = "support/legacy_file_oracle.rs"]
mod file_oracle;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "harness/scratch.rs"]
mod scratch;
use scratch::Scratch;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Ran {
	stdout: String,
	stderr: String,
	code: Option<i32>,
	elapsed: Duration,
	/// From the moment SIGINT was sent to the process's exit; zero when no
	/// signal was sent.
	since_signal: Duration,
}

fn rnx(args: &[&str], stdin: Option<&str>) -> Ran {
	run_command(std::path::Path::new(env!("CARGO_BIN_EXE_rnx")), args, stdin)
}

fn legacy_file(args: &[&str], stdin: Option<&str>) -> Ran {
	run_command(
		file_oracle::fixture(
			"stock",
			env!("CARGO_MANIFEST_DIR"),
			env!("CARGO_BIN_EXE_rnx"),
		),
		args,
		stdin,
	)
}

fn run_command(binary: &std::path::Path, args: &[&str], stdin: Option<&str>) -> Ran {
	let start = Instant::now();
	let mut child = Command::new(binary)
		.args(args)
		.env("RNX_HISTORY", "/dev/null")
		.stdin(if stdin.is_some() {
			Stdio::piped()
		} else {
			Stdio::null()
		})
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	if let Some(text) = stdin {
		child
			.stdin
			.take()
			.unwrap()
			.write_all(text.as_bytes())
			.unwrap();
	}
	let done = child.wait_with_output().unwrap();
	Ran {
		stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
		stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
		code: done.status.code(),
		elapsed: start.elapsed(),
		since_signal: Duration::ZERO,
	}
}

/// When a test sends `SIGINT`.
enum Signal {
	/// Once the first `rnx_test::test_pending` await is running, which it
	/// reports from inside the operation; startup has its own bound.
	WhenPending,
	/// The Rune loop signals readiness on stdout just before entering.
	WhenLoopRuns,
	/// A line equal to the marker appears on stdout (after any banner), so a
	/// session input is known to be executing; bounded by `within`. A piped
	/// REPL may print its prompt on the same line, so fixtures print an empty
	/// line first and the marker starts its own line.
	WhenLine(&'static str, Duration),
	/// Wait for the actual request and withhold a response.
	WhenRequest(TcpListener),
}

fn ready_to_read(fd: &impl AsRawFd) -> std::io::Result<()> {
	ready_within(fd, Duration::from_secs(60))
}

fn ready_within(fd: &impl AsRawFd, within: Duration) -> std::io::Result<()> {
	let mut input = libc::pollfd {
		fd: fd.as_raw_fd(),
		events: libc::POLLIN,
		revents: 0,
	};
	// SAFETY: poll borrows one initialized descriptor for the duration of the call.
	let ms = i32::try_from(within.as_millis()).unwrap_or(i32::MAX);
	match unsafe { libc::poll(&mut input, 1, ms) } {
		1 => Ok(()),
		0 => Err(std::io::Error::new(
			std::io::ErrorKind::TimedOut,
			"the fixture did not become ready to interrupt",
		)),
		_ => Err(std::io::Error::last_os_error()),
	}
}

/// [`interrupt`], signaling once the pending await is running.
fn interrupted_when_pending(args: &[&str], stdin: Option<&str>) -> Ran {
	interrupt(args, stdin, Signal::WhenPending)
}

/// Start rnx, send it `SIGINT` once `signal` shows the input is executing, and
/// collect what it did. The wait is bounded: a run that ignores the interrupt
/// is killed and reported as such rather than hanging the suite.
fn interrupt(args: &[&str], stdin: Option<&str>, signal: Signal) -> Ran {
	interrupt_file(
		std::path::Path::new(env!("CARGO_BIN_EXE_rnx")),
		args,
		stdin,
		signal,
	)
}

fn interrupt_file(
	binary: &std::path::Path,
	args: &[&str],
	stdin: Option<&str>,
	signal: Signal,
) -> Ran {
	let start = Instant::now();
	let ready = std::env::temp_dir().join(format!(
		"rnx-0032-ready-{}-{}",
		std::process::id(),
		NEXT.fetch_add(1, Ordering::Relaxed)
	));
	let _ = std::fs::remove_file(&ready);
	let mut child = Command::new(binary)
		.args(args)
		// A session saves its history between two inputs. On a busy disk that
		// write can wait for seconds, which `since_signal` would count.
		.env("RNX_HISTORY", "/dev/null")
		.env("RNX_TEST_PENDING_READY", &ready)
		.env("NO_PROXY", "127.0.0.1")
		.env("no_proxy", "127.0.0.1")
		.stdin(if stdin.is_some() {
			Stdio::piped()
		} else {
			Stdio::null()
		})
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	// Written and left open: a session reading a pipe must not see its end
	// before the interrupt lands, or it would exit for want of input.
	let mut input = child.stdin.take();
	if let (Some(text), Some(pipe)) = (stdin, input.as_mut()) {
		pipe.write_all(text.as_bytes()).unwrap();
		pipe.flush().unwrap();
	}
	let mut consumed = String::new();
	let mut pending_connection = None;
	let readiness = (|| -> std::io::Result<()> {
		match signal {
			Signal::WhenPending => {
				let deadline = Instant::now() + Duration::from_secs(60);
				while !ready.exists()
					&& Instant::now() < deadline
					&& child.try_wait().unwrap().is_none()
				{
					std::thread::sleep(Duration::from_millis(10));
				}
				if !ready.exists() {
					return Err(std::io::Error::other(
						"rnx did not reach its pending await within 60 seconds of starting",
					));
				}
				let _ = std::fs::remove_file(&ready);
			}
			Signal::WhenLoopRuns => {
				let pipe = child.stdout.as_mut().unwrap();
				ready_to_read(pipe)?;
				let mut line = [0; 6];
				pipe.read_exact(&mut line)?;
				if &line != b"ready\n" {
					return Err(std::io::Error::other("unexpected loop readiness"));
				}
				consumed.push_str("ready\n");
			}
			Signal::WhenLine(marker, within) => {
				let pipe = child.stdout.as_mut().unwrap();
				let deadline = Instant::now() + within;
				let mut line = Vec::new();
				loop {
					let left = deadline.saturating_duration_since(Instant::now());
					if left.is_zero() || ready_within(pipe, left).is_err() {
						return Err(std::io::Error::other(
							"the fixture never printed its readiness line",
						));
					}
					let mut byte = [0; 1];
					if pipe.read(&mut byte)? == 0 {
						return Err(std::io::Error::other(
							"the fixture never printed its readiness line",
						));
					}
					consumed.push(byte[0] as char);
					if byte[0] == b'\n' {
						if line == marker.as_bytes() {
							break;
						}
						line.clear();
					} else {
						line.push(byte[0]);
					}
				}
			}
			Signal::WhenRequest(listener) => {
				ready_to_read(&listener)?;
				let (stream, _) = listener.accept()?;
				stream.set_read_timeout(Some(Duration::from_secs(5)))?;
				let mut reader = BufReader::new(stream);
				let mut line = String::new();
				reader.read_line(&mut line)?;
				if line != "GET /wait HTTP/1.1\r\n" {
					return Err(std::io::Error::other("unexpected fixture request"));
				}
				pending_connection = Some(reader.into_inner());
			}
		}
		Ok(())
	})();
	if let Err(error) = readiness {
		let _ = child.kill();
		let done = child.wait_with_output().unwrap();
		panic!(
			"{error}; no SIGINT sent\nstdout: {}\nstderr: {}",
			String::from_utf8_lossy(&done.stdout),
			String::from_utf8_lossy(&done.stderr)
		);
	}
	// Started before the external kill: it can be descheduled between sending
	// the signal and returning.
	let signaled = Instant::now();
	let sent = Command::new("kill")
		.arg("-INT")
		.arg(child.id().to_string())
		.status()
		.unwrap();
	assert!(sent.success(), "could not send SIGINT");
	// Once the interrupt has had time to land, the pipe is closed: a session
	// then reads to its end and exits, and a run has already exited.
	std::thread::sleep(Duration::from_millis(300));
	drop(input.take());
	let deadline = Instant::now() + Duration::from_secs(5);
	while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
		std::thread::sleep(Duration::from_millis(10));
	}
	if child.try_wait().unwrap().is_none() {
		child.kill().unwrap();
		let done = child.wait_with_output().unwrap();
		panic!(
			"rnx did not stop within five seconds of SIGINT; killed\nstdout: {}\nstderr: {}",
			String::from_utf8_lossy(&done.stdout),
			String::from_utf8_lossy(&done.stderr)
		);
	}
	let done = child.wait_with_output().unwrap();
	drop(pending_connection);
	consumed.push_str(&String::from_utf8_lossy(&done.stdout));
	// A later pending await may have written it again.
	let _ = std::fs::remove_file(&ready);
	Ran {
		stdout: consumed,
		stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
		code: done.status.code(),
		elapsed: start.elapsed(),
		since_signal: signaled.elapsed(),
	}
}

fn script(name: &str, source: &str) -> Scratch {
	let path = Scratch::file(
		std::env::temp_dir().join(format!(
			"rnx-0032-{}-{}",
			std::process::id(),
			NEXT.fetch_add(1, Ordering::Relaxed)
		)),
		name,
	);
	std::fs::write(&*path, source).unwrap();
	path
}

// Gate 2: `.await` works at all three entry points, and a synchronous file
// still runs.

#[test]
fn a_file_may_await_in_main() {
	let path = script(
		"await.rn",
		"pub async fn main(_) { rnx_test::test_pending(20).await }",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "20\n");
}

#[test]
fn a_file_waits_on_the_execution_engine_and_keeps_argv_and_errors() {
	for (name, source, code, stdout) in [
		(
			"argv.rn",
			"pub async fn main(args) { time::sleep(1).await?; args.len() }",
			0,
			"2\n",
		),
		(
			"arity.rn",
			"pub async fn main() { time::sleep(1).await?; 7 }",
			1,
			"",
		),
		(
			"located.rn",
			"pub async fn main(_) {\n    time::sleep(1).await?;\n    println!(\"once\");\n    1 / 0\n}",
			1,
			"once\n",
		),
	] {
		let path = script(name, source);
		let path = path.to_str().unwrap();
		let vm_run = legacy_file(&["run", path, "one", "two"], None);
		let engine_run = rnx(&["run", "--debug-engine", path, "one", "two"], None);
		let (engine, diagnostics) = engine_run.stderr.split_once('\n').unwrap();
		assert!(
			engine.starts_with("rnx: engine=execution "),
			"{name}: {engine}"
		);
		assert_eq!(engine_run.code, Some(code), "{name}: {diagnostics}");
		assert_eq!(engine_run.code, vm_run.code, "{name}");
		assert_eq!(engine_run.stdout, stdout, "{name}");
		assert_eq!(engine_run.stdout, vm_run.stdout, "{name}");
		assert_eq!(diagnostics, vm_run.stderr, "{name}");
		match name {
			"arity.rn" => assert_eq!(
				diagnostics,
				"runtime error (no source position is available for this fault): Wrong number of arguments 1, expected 0\n"
			),
			"located.rn" => {
				assert!(diagnostics.contains("line 4, column 5: Division by zero"));
				assert!(diagnostics.contains("1 / 0"));
			}
			_ => assert!(diagnostics.is_empty()),
		}
	}
}

#[test]
fn named_file_awaits_evaluate_arguments_once_and_keep_the_inner_error_site() {
	for (tail, code, stdout) in [
		("return a + b;", 0, "1\n2\n3\n"),
		("return 1 / 0;", 1, "1\n2\n"),
	] {
		let source = format!(
			"fn mark(x) {{ println!(\"{{}}\", x); x }}
async fn inner(a, b) {{
    time::sleep(1).await?;
    if a < b {{ {tail} }}
    99
}}
async fn outer() {{ inner(mark(1), mark(2)).await }}
pub async fn main(_) {{ outer().await }}"
		);
		let path = script("nested.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(code), "{}", stock.stderr);
		assert_eq!(stock.stdout, stdout);
		for mode in ["on", "off"] {
			let flag = format!("--native={mode}");
			let ran = rnx(&["run", &flag, "--debug-engine", path], None);
			let (route, diagnostic) = ran.stderr.split_once('\n').unwrap();
			assert_eq!(
				route,
				format!("rnx: engine=execution native-requested={mode}")
			);
			assert_eq!(ran.code, stock.code, "{diagnostic}");
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(diagnostic, stock.stderr);
			if code == 1 {
				assert!(diagnostic.contains("line 4, column"), "{diagnostic}");
				assert!(diagnostic.contains("Division by zero"), "{diagnostic}");
			}
		}
	}
}

#[test]
fn a_held_call_owns_its_arguments_but_starts_its_body_at_await() {
	let source = r#"
fn mark(n, v) { println!("{}", n); v }
async fn read(v, n) {
    println!("body");
    time::sleep(1).await?;
    v[0] + n
}
pub async fn main(_) {
    let v = [1];
    let alias = v;
    let n = 4;
    let pending = read(mark(1, v), mark(2, n));
    v = [100];
    n = 100;
    alias[0] = 7;
    println!("between");
    (pending).await
}"#;
	for (text, code, stdout) in [
		(source.to_owned(), 0, "1\n2\nbetween\nbody\n11\n"),
		(
			source.replace("v[0] + n", "v[0] / 0"),
			1,
			"1\n2\nbetween\nbody\n",
		),
		(
			source.replace("(pending).await", "return 9;"),
			0,
			"1\n2\nbetween\n9\n",
		),
		(
			source.replace("(pending).await", "1/0"),
			1,
			"1\n2\nbetween\n",
		),
	] {
		let path = script("held.rn", &text);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(code), "{}", stock.stderr);
		assert_eq!(stock.stdout, stdout);
		for mode in ["off", "on"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			assert_eq!(ran.code, stock.code);
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(
				ran.stderr,
				format!(
					"rnx: engine=execution native-requested={mode}\n{}",
					stock.stderr
				)
			);
		}
	}
}

#[test]
fn an_immediate_async_closure_starts_only_when_awaited() {
	let held = r#"
fn mark(n) { println!("{}", n); n }
pub async fn main(_) {
	let n=4;
	let pending=(async |x,y| { println!("body"); x+y })(mark(n),mark(7));
	n=100;
	println!("between");
	pending.await
}"#;
	for (source, stdout) in [
		(
			"pub async fn main(_){let future=(async || {11})(); let out=future.await; out}"
				.to_owned(),
			"11\n",
		),
		(held.to_owned(), "4\n7\nbetween\nbody\n11\n"),
		(held.replace("pending.await", "9"), "4\n7\nbetween\n9\n"),
	] {
		let path = script("held-closure.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(0), "{}", stock.stderr);
		assert_eq!(stock.stdout, stdout);
		for mode in ["off", "on"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			assert_eq!(ran.code, stock.code, "{}", ran.stderr);
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(
				ran.stderr,
				format!(
					"rnx: engine=execution native-requested={mode}\n{}",
					stock.stderr
				)
			);
		}
	}
}

#[test]
fn async_closure_callbacks_use_the_literal_environment_and_wait_for_the_call() {
	let source = r#"
fn arg(x){ println!("arg {}", x); x }
async fn apply(cb) {
    println!("enter");
    cb(arg(1)).await + cb(arg(2)).await
}
async fn unused(_) { 5 }
pub async fn main(_) {
    let n=12;
    let pending=apply(async |x| { println!("body"); x+n });
    n=30;
    println!("between");
    let result=pending.await;
    result + unused(async || { println!("unused"); 1 }).await
}
"#;
	let path = script("async-callback.rn", source);
	let path = path.to_str().unwrap();
	let stock = legacy_file(&["run", path], None);
	assert_eq!(stock.code, Some(0), "{}", stock.stderr);
	assert_eq!(
		stock.stdout,
		"between\nenter\narg 1\nbody\narg 2\nbody\n32\n"
	);
	for mode in ["on", "off"] {
		let ran = rnx(
			&["run", "--debug-engine", &format!("--native={mode}"), path],
			None,
		);
		assert_eq!(
			(ran.code, ran.stdout.as_str()),
			(stock.code, stock.stdout.as_str()),
			"{}",
			ran.stderr
		);
		assert_eq!(
			ran.stderr,
			format!(
				"rnx: engine=execution native-requested={mode}\n{}",
				stock.stderr
			)
		);
	}
}

#[test]
fn async_closure_forms_outside_the_held_call_proof_fall_back_before_effects() {
	for (body, helpers) in [
		("let f=(async || {time::sleep(1).await?; 7})(); f.await", ""),
		("let f=(async || 7)(); f.await; f.await", ""),
		("let f=(async || 7)(); let alias=f; alias.await", ""),
		("let n=7; let f=(async || n)(); f.await", ""),
		("let c=async || 7; let f=c(); f.await", ""),
		(
			"call(async || 7).await",
			"async fn call(cb){let other=cb;other().await}",
		),
		(
			"call(async || {time::sleep(1).await?; 7}).await",
			"async fn call(cb){cb().await}",
		),
		(
			"let cb=async || 7; apply(cb).await",
			"async fn apply(cb){cb().await}",
		),
		("give(async || 7).await; 7", "async fn give(cb){cb}"),
		(
			"keep(async || 7).await",
			"async fn keep(cb){let stored=[cb];7}",
		),
		(
			"forward(async || 7).await",
			"async fn apply(cb){cb().await} async fn forward(cb){apply(cb).await}",
		),
		(
			"unawaited(async || 7).await",
			"async fn unawaited(cb){let pending=cb();pending.await}",
		),
		(
			"to_host(async || 7).await",
			"async fn to_host(cb){std::mem::drop(cb);7}",
		),
		("pass(async || 7)", "fn pass(_){7}"),
	] {
		let source = format!("pub async fn main(_){{println!(\"once\");{body}}} {helpers}");
		let path = script("closure-fallback.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(
			stock.stdout.lines().filter(|s| *s == "once").count(),
			1,
			"{body}: {}",
			stock.stderr
		);
		for mode in ["off", "on"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			let (route, diagnostics) = ran.stderr.split_once('\n').unwrap();
			assert!(
				route.starts_with("rnx: engine=legacy refusal="),
				"{body}: {route}"
			);
			assert_eq!(
				(ran.code, &ran.stdout, diagnostics),
				(stock.code, &stock.stdout, stock.stderr.as_str())
			);
		}
	}
}

#[test]
fn public_select_and_stream_entries_run_on_the_execution_engine() {
	let select = include_str!("../rune/crates/rune/tests/select.rn");
	let streams = include_str!("../rune/crates/rune/tests/streams.rn");
	for (module, entry) in [
		(
			include_str!("../rune/crates/rune/tests/closures.rn"),
			"closure_nested_async_closure",
		),
		(select, "select_branches"),
		(select, "select_with_defaults"),
		(streams, "select_streams"),
		(streams, "test_simple_stream"),
		(streams, "test_resume"),
	] {
		let source = format!("{module}\npub async fn main(_) {{ {entry}().await }}");
		let path = script("select-module.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(0), "{}", stock.stderr);
		assert!(stock.stdout.is_empty() && stock.stderr.is_empty());
		for mode in ["on", "off"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			assert_eq!(ran.code, stock.code, "{}", ran.stderr);
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(
				ran.stderr,
				format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
			);
		}
	}
}

#[test]
fn stream_select_drops_losers_and_resume_preserves_feedback() {
	let source = r#"
use std::ops::generator::GeneratorState;
async fn seq(n,v) { v[0]+=1; yield n; yield n+1; }
async fn feedback(){let input=yield 3; input}
pub async fn main(_) {
	let steps=[0];
	let a=seq(1,steps);let b=seq(5,steps);
	let winner=select { Some(x)=a.next()=>{assert_eq!(x,1);1},Some(y)=b.next()=>{assert_eq!(y,5);5} };
	assert_eq!(steps[0],1);
	if winner==1 {
		assert_eq!(b.next().await,Some(5)); assert_eq!(a.next().await,Some(2));
	} else {
		assert_eq!(a.next().await,Some(1)); assert_eq!(b.next().await,Some(6));
	}
	assert_eq!(steps[0],2);
	while let Some(x)=a.next().await {assert_eq!(x,2);}
	while let Some(y)=b.next().await {assert_eq!(y,6);}
	assert_eq!(a.next().await,None);assert_eq!(a.next().await,None);
	let fresh=seq(9,steps);
	assert_eq!(select {Some(_)=a.next()=>0,Some(x)=fresh.next()=>x},9);
	assert_eq!(select {None=a.next()=>8,default=>0},8);
	let same=select {_=fresh.next()=>fresh.next().await};
	assert_eq!(same,None);
	let g=feedback();
	if let GeneratorState::Complete(_)=g.resume(()).await {panic!("expected yield");} else {}
	if let GeneratorState::Complete(x)=g.resume(17).await {assert_eq!(x,17);} else {panic!("expected completion");}
}"#;
	let path = script("stream-select.rn", source);
	let path = path.to_str().unwrap();
	for mode in ["off", "on"] {
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(0), "{}", stock.stderr);
		let actual = rnx(
			&["run", "--debug-engine", &format!("--native={mode}"), path],
			None,
		);
		assert_eq!(actual.code, stock.code, "{}", actual.stderr);
		assert_eq!(actual.stdout, stock.stdout);
		assert_eq!(
			actual.stderr,
			format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
		);
	}
}

#[test]
fn a_stream_awaits_ready_named_calls_and_its_captured_async_closure() {
	let source = r#"
async fn plus_one(x){x+1}
async fn ready(x){plus_one(x).await}
async fn seq(n){
    let cb=async |x| n+x;
    n=70;
    yield cb(ready(1).await).await;
    yield cb(3).await;
    yield ready(10).await;
}
async fn twice(){
    let add=async |x| x+4;
    add(1).await+add(2).await
}
pub async fn main(_){
    let s=seq(10);
    assert_eq!(s.next().await,Some(12));
    assert_eq!(s.next().await,Some(13));
    assert_eq!(s.next().await,Some(11));
    assert_eq!(s.next().await,None);
    assert_eq!(twice().await,11);
}
"#;
	let path = script("stream-ready-closure.rn", source);
	let path = path.to_str().unwrap();
	let stock = legacy_file(&["run", path], None);
	assert_eq!(
		(stock.code, stock.stdout.as_str(), stock.stderr.as_str()),
		(Some(0), "", "")
	);
	for mode in ["on", "off"] {
		let actual = rnx(
			&["run", "--debug-engine", &format!("--native={mode}"), path],
			None,
		);
		assert_eq!(actual.code, stock.code, "{}", actual.stderr);
		assert_eq!(actual.stdout, stock.stdout);
		assert_eq!(
			actual.stderr,
			format!("rnx: engine=execution native-requested={mode}\nrnx: result=Unit\n")
		);
	}
}

#[test]
fn stream_local_async_closure_escapes_and_waits_fall_back_before_effects() {
	for step in [
		"let cb=async || 7;cb=async || 8; yield cb().await;",
		"let cb=async || 7;let alias=cb;yield alias().await;",
		"let cb=async || 7;yield cb;",
		"let cb=async || 7;yield 1;return cb;",
		"let cb=async || 7;let nested=||cb;yield 1;",
		"let cb=async || 7;consume(cb);yield 1;",
		"let cb=async || 7;let aggregate=[cb];yield 1;",
		"let cb=async || 7;let future=cb();yield future.await;",
		"let cb=async || {time::sleep(1).await?;7};yield cb().await;",
		"yield delayed().await;",
	] {
		let source = format!(
			"async fn leaf(){{time::sleep(1).await?;7}} async fn delayed(){{leaf().await}} fn consume(_){{}} async fn seq(){{{step}}} pub async fn main(_){{println!(\"once\");let s=seq();s.next().await;7}}"
		);
		let path = script("stream-closure-refusal.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.stdout, "once\n7\n", "{step}: {}", stock.stderr);
		for mode in ["on", "off"] {
			let actual = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			let (route, diagnostics) = actual.stderr.split_once('\n').unwrap();
			assert!(
				route.starts_with("rnx: engine=legacy refusal="),
				"{step}: {route}"
			);
			assert_eq!(
				(actual.code, &actual.stdout, diagnostics),
				(stock.code, &stock.stdout, stock.stderr.as_str())
			);
		}
	}
}

#[test]
fn unsupported_streams_fall_back_before_effects() {
	for (step, body, either_arm_fails) in [
		("time::sleep(1).await?;yield 7;", "a.next().await;", false),
		("yield 7;", "let b=a;b.next().await;", false),
		("yield 7;", "let pending=a.next();pending.await;", false),
		("yield 7;", "select{_=a.next()=>(),_=a.next()=>()};", false),
		(
			"yield 7;",
			"let b=s();select{_=a.next()=>b.next().await,_=b.next()=>a.next().await};",
			true,
		),
	] {
		let source = format!(
			"async fn s(){{{step}}} pub async fn main(_){{println!(\"once\");let a=s();{body}}}"
		);
		let path = script("unsupported-stream.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.stdout, "once\n");
		let actual = rnx(&["run", "--debug-engine", path], None);
		let (route, diagnostic) = actual.stderr.split_once('\n').unwrap();
		assert!(
			route.starts_with("rnx: engine=legacy refusal="),
			"{body}: {route}"
		);
		assert_eq!(stock.code, actual.code);
		assert_eq!(stock.stdout, actual.stdout);
		if either_arm_fails {
			// Either arm can win; its attempted borrow of the loser must fail.
			for error in [stock.stderr.as_str(), diagnostic] {
				assert!(
					error.contains("Cannot write the receiver: it is being written"),
					"{error}"
				);
			}
		} else {
			assert_eq!(stock.stderr, diagnostic);
		}
	}
}

#[test]
fn selects_share_completion_across_sites_and_only_drive_the_winner() {
	let source = r#"
async fn id(x) { return x; }
async fn constant() { 43 }
pub async fn main(_) {
    let v = [41];
    let a = id(v);
    let b = constant();
    v[0] = 42;
    let x = select { n=a => {assert_eq!(n[0],42); n[0]}, n=b => {assert_eq!(n,43); n} };
    let y = select { n=b => {assert_eq!(n,43); n}, n=a => {assert_eq!(n[0],42); n[0]} };
    assert_eq!(x+y,85);
    let z = select { _=a => 1, _=b => 2 };
    assert_eq!(z,());
    let defaults=0;
    for _ in 0..2 {
        select { _=a => panic!("already completed"), default => {defaults+=1;} };
    }
    defaults
}"#;
	for (text, expect) in [
		(source, "2\n"),
		(
			"async fn id(x){x} pub async fn main(_){let a=id(7);let b=id(9); select { 0=a => 1, n=b => n }}",
			"9\n",
		),
	] {
		let path = script("ready-select.rn", text);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, Some(0), "{}", stock.stderr);
		assert_eq!(stock.stdout, expect);
		for mode in ["on", "off"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			assert_eq!(ran.code, stock.code, "{}", ran.stderr);
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(
				ran.stderr,
				format!(
					"rnx: engine=execution native-requested={mode}\n{}",
					stock.stderr
				)
			);
		}
	}
}

#[test]
fn selects_outside_the_ready_proof_refuse_before_the_first_effect() {
	for body in [
		"let a=pause(); let b=id(7); select {x=a=>x,x=b=>x}",
		"let a=pause(); let b=id(7); select {x=a=>x,x=b=>x,default=>0}",
		"let a=id(7); select {x=a=>x,y=a=>y}",
		"let a=id(7); let b=a; select {x=b=>x}",
		"let a=id(7); select {x=a=>x}; a.await",
		"let a=id(7); select {x=a=>x}; pass(a)",
		"let a=work(7); select {x=a=>x}",
	] {
		let source = format!(
			"async fn id(x){{x}} async fn work(x){{x+1}} async fn pause(){{time::sleep(1).await?;7}} fn pass(_){{7}} pub async fn main(_){{println!(\"once\");{body}}}"
		);
		let path = script("select-refusal.rn", &source);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		assert_eq!(
			stock.stdout.lines().filter(|s| *s == "once").count(),
			1,
			"{body}: {}",
			stock.stderr
		);
		for mode in ["on", "off"] {
			let ran = rnx(
				&["run", "--debug-engine", &format!("--native={mode}"), path],
				None,
			);
			let (route, diagnostics) = ran.stderr.split_once('\n').unwrap();
			assert_eq!(route, "rnx: engine=legacy refusal=AwaitRequired", "{body}");
			assert_eq!(ran.code, stock.code);
			assert_eq!(ran.stdout, stock.stdout);
			assert_eq!(diagnostics, stock.stderr);
		}
	}
}

#[test]
fn each_loop_iteration_can_create_and_await_its_own_call() {
	let path = script(
		"each.rn",
		"async fn identity(x){x} pub async fn main(_) { let sum=0; for i in 0..4 { let f=identity(i); if i!=1 { sum += f.await; } } sum }",
	);
	let path = path.to_str().unwrap();
	let stock = legacy_file(&["run", path], None);
	assert_eq!(stock.stdout, "5\n");
	for mode in ["off", "on"] {
		let auto = rnx(
			&["run", "--debug-engine", &format!("--native={mode}"), path],
			None,
		);
		assert_eq!(auto.code, Some(0), "{}", auto.stderr);
		assert_eq!(auto.code, stock.code);
		assert_eq!(auto.stdout, stock.stdout);
		assert_eq!(
			auto.stderr,
			format!(
				"rnx: engine=execution native-requested={mode}\n{}",
				stock.stderr
			)
		);
	}
}

#[test]
fn a_repeated_drive_falls_back_before_the_first_effect() {
	for body in ["f.await; f.await", "for i in 0..2 { f.await; }"] {
		let path = script(
			"twice.rn",
			&format!(
				"async fn work() {{ 3 }} pub async fn main(_) {{ println!(\"once\"); let f=work(); {body} }}"
			),
		);
		let path = path.to_str().unwrap();
		let stock = legacy_file(&["run", path], None);
		let ran = rnx(&["run", "--debug-engine", path], None);
		assert_eq!(ran.code, Some(1));
		assert_eq!(ran.code, stock.code);
		assert_eq!(ran.stdout, "once\n");
		assert_eq!(ran.stdout, stock.stdout);
		assert_eq!(
			ran.stderr,
			format!("rnx: engine=legacy refusal=AwaitRequired\n{}", stock.stderr)
		);
	}
}

#[test]
fn an_execution_file_halts_with_its_full_budget_before_or_after_a_wait() {
	for (body, stdout) in [
		("loop {}", ""),
		(
			"time::sleep(1).await?; println!(\"waited\"); loop {}",
			"waited\n",
		),
	] {
		let path = script(
			"budget.rn",
			&format!(
				"async fn leaf() {{ {body} }} pub async fn main(_) {{ let p=leaf(); p.await }}"
			),
		);
		let path = path.to_str().unwrap();
		let vm_run = legacy_file(&["run", "--budget", "100000", path], None);
		let engine_run = rnx(&["run", "--debug-engine", "--budget", "100000", path], None);
		let (engine, diagnostics) = engine_run.stderr.split_once('\n').unwrap();
		assert!(engine.starts_with("rnx: engine=execution "), "{engine}");
		assert_eq!(engine_run.code, Some(1));
		assert_eq!(engine_run.code, vm_run.code);
		assert_eq!(engine_run.stdout, stdout);
		assert_eq!(engine_run.stdout, vm_run.stdout);
		assert_eq!(
			diagnostics,
			"halted: 100000 work units exceeded; --budget N raises it\n"
		);
		assert_eq!(diagnostics, vm_run.stderr);
	}
}

#[test]
fn other_file_async_forms_decline_before_effects() {
	for source in [
		"async fn helper() { 7 } pub async fn main(_) { println!(\"once\"); let pending = helper(); let alias = pending; alias.await }",
		"async fn helper() { 7 } fn pass(x) {x} pub async fn main(_) { println!(\"once\"); let p=helper(); pass(p).await }",
		"async fn helper() { 7 } fn make() {let p=helper(); return p;} pub async fn main(_) { println!(\"once\"); make().await }",
		"async fn helper() { 7 } pub async fn main(_) { println!(\"once\"); let p=helper(); let q=p; select {x=q => x} }",
		"async fn helper() { 7 } pub async fn main(_) { println!(\"once\"); let f = helper; f().await }",
		"async fn helper() { 7 } pub async fn main(_) { println!(\"once\"); let pending = helper(); let get = || pending; get().await }",
		"async fn helper() { 7 } fn handle() { helper() } pub async fn main(_) { println!(\"once\"); handle().await }",
		"pub async fn main(_) { println!(\"once\"); let f = async || 7; let alias=f; alias().await }",
		"async fn stream() {yield 1;} pub fn main(_) { println!(\"once\"); let _pending = stream(); 7 }",
		"async fn unused() { (async { 8 }).await } pub fn main(_) { println!(\"once\"); 7 }",
		"pub async fn main(_) { println!(\"once\"); (async { 7 }).await }",
		"pub async fn main(_) { println!(\"once\"); let _pending = time::sleep(1); 7 }",
		"pub async fn main(_) { println!(\"once\"); select { _ = time::sleep(1) => 7 } }",
	] {
		let path = script("decline.rn", source);
		let path = path.to_str().unwrap();
		let ran = rnx(&["run", "--debug-engine", path], None);
		assert!(
			ran.stderr.starts_with("rnx: engine=legacy refusal="),
			"{source}: {}",
			ran.stderr
		);
		assert_eq!(ran.code, Some(0), "{source}: {}", ran.stderr);
		assert_eq!(ran.stdout, "once\n7\n", "{source}");
		let stock = legacy_file(&["run", path], None);
		assert_eq!(stock.code, ran.code);
		assert_eq!(stock.stdout, ran.stdout);
		assert_eq!(stock.stderr, ran.stderr.split_once('\n').unwrap().1);
	}
}

#[test]
fn awaiting_a_sync_value_keeps_the_stock_failure_after_one_effect() {
	let path = script(
		"wrong-target.rn",
		"fn value() { 7 } pub async fn main(_) { println!(\"once\"); value().await }",
	);
	let path = path.to_str().unwrap();
	let stock = legacy_file(&["run", path], None);
	let auto = rnx(&["run", "--debug-engine", path], None);
	assert_eq!(auto.code, Some(1));
	assert_eq!(stock.code, auto.code);
	assert_eq!(auto.stdout, "once\n");
	assert_eq!(stock.stdout, auto.stdout);
	assert!(stock.stderr.contains("INTO_FUTURE"));
	assert_eq!(
		auto.stderr,
		format!("rnx: engine=legacy refusal=Await\n{}", stock.stderr)
	);
}

#[test]
fn an_execution_file_interrupts_a_pending_host_wait_without_retrying() {
	for (flag, engine) in [
		(None, "rnx: engine=legacy"),
		(
			Some("--native=off"),
			"rnx: engine=execution native-requested=off",
		),
		(
			Some("--native=on"),
			"rnx: engine=execution native-requested=on",
		),
	] {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/wait", listener.local_addr().unwrap());
		let path = script(
			"interrupt-wait.rn",
			&format!(
				"async fn leaf() {{ println!(\"once\"); http::get({url:?}).await?.body }} async fn outer() {{ let pending = leaf(); pending.await }} pub async fn main(_) {{ outer().await }}"
			),
		);
		let mut args = vec!["run", "--debug-engine"];
		let binary = if let Some(flag) = flag {
			args.push(flag);
			std::path::Path::new(env!("CARGO_BIN_EXE_rnx"))
		} else {
			file_oracle::fixture(
				"stock",
				env!("CARGO_MANIFEST_DIR"),
				env!("CARGO_BIN_EXE_rnx"),
			)
		};
		args.push(path.to_str().unwrap());
		let ran = interrupt_file(binary, &args, None, Signal::WhenRequest(listener));
		assert_eq!(ran.code, Some(130), "{engine}: {}", ran.stderr);
		assert_eq!(ran.stdout, "once\n", "{engine}");
		assert_eq!(ran.stderr, format!("{engine}\ninterrupted\n"), "{engine}");
	}
}

#[test]
fn an_execution_file_interrupts_a_running_loop_between_slices() {
	let path = script(
		"interrupt-loop.rn",
		"async fn leaf() { println!(\"ready\"); loop {} } async fn outer() { leaf().await } pub async fn main(_) { outer().await }",
	);
	for mode in ["on", "off"] {
		let flag = format!("--native={mode}");
		let ran = interrupt(
			&[
				"run",
				"--debug-engine",
				&flag,
				"--budget",
				"2000000000",
				path.to_str().unwrap(),
			],
			None,
			Signal::WhenLoopRuns,
		);
		assert_eq!(ran.code, Some(130), "{}", ran.stderr);
		assert_eq!(ran.stdout, "ready\n");
		assert_eq!(
			ran.stderr,
			format!("rnx: engine=execution native-requested={mode}\ninterrupted\n")
		);
	}
}

#[test]
fn a_synchronous_file_still_runs() {
	let path = script(
		"sync.rn",
		"pub fn main(_) { let n = 0; for i in 0..10 { n += i; } n }",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "45\n");
}

#[test]
fn eval_may_await() {
	let ran = rnx(&["eval", "rnx_test::test_pending(20).await + 1"], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "21\n");
}

#[test]
fn a_session_input_may_await_at_the_top_level() {
	let ran = rnx(
		&["repl"],
		Some("let waited = rnx_test::test_pending(20).await;\nwaited + 1\n"),
	);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert!(ran.stdout.contains("21\n"), "{}", ran.stdout);
	assert!(ran.stderr.is_empty(), "{}", ran.stderr);
}

// Gate 3: the budget survives a pending poll.

fn completes_under(source: &str, budget: usize) -> bool {
	let path = script("budget.rn", source);
	let ran = rnx(
		&[
			"run",
			"--budget",
			&budget.to_string(),
			path.to_str().unwrap(),
		],
		None,
	);
	match ran.code {
		Some(0) => true,
		Some(1) if ran.stderr.starts_with("halted:") => false,
		_ => panic!("unexpected outcome: {:?} {}", ran.code, ran.stderr),
	}
}

/// The smallest budget, to a step of 50, under which the script completes.
fn smallest_budget(source: &str) -> usize {
	let mut budget = 50;
	while !completes_under(source, budget) {
		budget += 50;
		assert!(budget < 200_000, "never completed");
	}
	budget
}

#[test]
fn an_await_does_not_reset_the_budget() {
	// Three scripts with the same instructions, awaiting at the start, in
	// the middle, and at the end. An await mid-slice must resume with what
	// the slice had left, so all three need the same budget.
	let head = "pub async fn main(_) { let n = 0;";
	// Each loop is several times the synchronous slice, so the property is
	// tested across what would have been many slice boundaries.
	let loop_a = "for i in 0..4000 { n += i; }";
	let loop_b = "for i in 0..4000 { n += i; }";
	let wait = "rnx_test::test_pending(1).await;";
	let tail = "n }";
	let at_start = format!("{head} {wait} {loop_a} {loop_b} {tail}");
	let in_middle = format!("{head} {loop_a} {wait} {loop_b} {tail}");
	let at_end = format!("{head} {loop_a} {loop_b} {wait} {tail}");
	let needed = smallest_budget(&at_start);
	assert!(
		needed > 30_000,
		"the scripts should dwarf a slice of 10,000: {needed}"
	);
	assert!(
		completes_under(&in_middle, needed),
		"the middle await needed more than {needed}"
	);
	assert!(
		completes_under(&at_end, needed),
		"the end await needed more than {needed}"
	);
	assert!(
		!completes_under(&in_middle, needed - 50),
		"the middle await got a fresh budget"
	);
	assert!(
		!completes_under(&at_end, needed - 50),
		"the end await got a fresh budget"
	);
}

#[test]
fn awaiting_in_a_loop_halts_for_budget_and_nothing_else() {
	let path = script(
		"await-loop.rn",
		"pub async fn main(_) { loop { rnx_test::test_pending(0).await; } }",
	);
	let ran = rnx(&["run", "--budget", "5000", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(1), "{}", ran.stderr);
	assert!(
		ran.stderr.starts_with("halted: 5000 work units exceeded"),
		"{}",
		ran.stderr
	);
	assert_eq!(ran.stdout, "");
}

// Gate 4: interruption reaches a pending future and a CPU loop.

#[test]
fn ctrl_c_ends_a_run_pending_on_a_future() {
	let path = script(
		"pending.rn",
		"pub async fn main(_) { rnx_test::test_pending(10000).await }",
	);
	let ran = interrupted_when_pending(&["run", path.to_str().unwrap()], None);
	assert_eq!(
		ran.code,
		Some(130),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.elapsed < Duration::from_secs(2), "{:?}", ran.elapsed);
	assert_eq!(ran.stdout, "");
}

#[test]
fn a_run_in_a_loop_is_bounded_by_its_budget_as_it_always_was() {
	// A file run was never interruptible mid-loop (record 0021), and record
	// 0032 does not make it so: the budget is the bound, sync or async.
	let path = script("loop.rn", "pub async fn main(_) { loop { } }");
	let ran = rnx(&["run", "--budget", "100000", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(1), "{}", ran.stderr);
	assert!(
		ran.stderr.starts_with("halted: 100000 work units exceeded"),
		"{}",
		ran.stderr
	);
}

#[test]
fn ctrl_c_ends_an_eval_pending_on_a_future() {
	let ran = interrupted_when_pending(&["eval", "rnx_test::test_pending(10000).await"], None);
	assert_eq!(ran.code, Some(130), "{}", ran.stderr);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
}

#[test]
fn ctrl_c_ends_a_session_input_pending_on_a_future_and_the_next_input_runs() {
	let ran = interrupted_when_pending(&["repl"], Some("rnx_test::test_pending(10000).await\n"));
	// The session stays up after the interrupt; it ended because its input
	// pipe was closed once the interrupt had landed. Nothing pending was
	// left: had the future outlived the input, the exit would have waited.
	assert_eq!(
		ran.code,
		Some(0),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.elapsed < Duration::from_secs(3), "{:?}", ran.elapsed);
}

#[test]
#[should_panic(expected = "did not reach its pending await")]
fn an_input_that_never_awaits_the_fixture_is_never_signaled() {
	// Readiness comes from inside the pending operation, never from time or
	// the banner: an input that never reaches it fails before any SIGINT.
	interrupted_when_pending(&["eval", "1 + 1"], None);
}

#[test]
fn after_an_interrupted_input_the_next_input_runs_to_completion() {
	// Two inputs on the pipe before the interrupt: the first is pending when
	// SIGINT arrives, and the second must then run and answer.
	let ran = interrupted_when_pending(
		&["repl"],
		Some("rnx_test::test_pending(10000).await\nrnx_test::test_pending(10).await + 1\n"),
	);
	assert_eq!(
		ran.code,
		Some(0),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.stdout.contains("11\n"), "{}", ran.stdout);
}

#[test]
fn a_nested_async_fn_that_outruns_a_slice_still_completes() {
	// The defect the review found: a nested async function of more than one
	// slice's instructions, under a budget that allows it, must return its
	// value. Slicing would have returned `()`.
	let path = script(
		"nested.rn",
		"async fn work() { let n = 0; for i in 0..2000 { n += i; } n }\npub async fn main(_) { work().await }\n",
	);
	let ran = rnx(
		&["run", "--budget", "2000000", path.to_str().unwrap()],
		None,
	);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "1999000\n");
	// And in the session, where the helper is a declaration of an earlier
	// input and the await comes later.
	let ran = rnx(
		&["repl"],
		Some("async fn work() { let n = 0; for i in 0..2000 { n += i; } n }\nwork().await\n"),
	);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert!(ran.stdout.contains("1999000\n"), "{}", ran.stdout);
}

#[test]
fn a_synchronous_session_input_in_a_loop_is_still_interrupted_within_a_slice() {
	// Record 0002's promise for an input that never awaits, kept: the
	// synchronous path and its slices are unchanged.
	let ran = interrupt(
		&["repl"],
		Some("println!(\"\"); println!(\"ready\"); loop { }\n1 + 1\n"),
		Signal::WhenLine("ready", Duration::from_secs(60)),
	);
	assert_eq!(
		ran.code,
		Some(0),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.stdout.contains("2\n"), "{}", ran.stdout);
	assert!(
		ran.since_signal < Duration::from_secs(3),
		"{:?}",
		ran.since_signal
	);
}

#[test]
fn native_heavy_session_work_is_interrupted_and_the_next_input_works() {
	let ran = interrupt(
		&["repl"],
		Some(
			"println!(\"\"); println!(\"ready\"); for _ in 0..100000 { (0..5000).iter().count(); }\n1 + 1\n",
		),
		Signal::WhenLine("ready", Duration::from_secs(60)),
	);
	assert_eq!(
		ran.code,
		Some(0),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.stdout.contains("2\n"), "{}", ran.stdout);
	assert!(
		ran.since_signal < Duration::from_secs(3),
		"{:?}",
		ran.since_signal
	);
}

// Classification: which wrapper and which path an input gets is the
// compiler's answer, not a reading of the text.

#[test]
fn a_string_that_looks_like_an_await_keeps_the_synchronous_slices() {
	// Readiness comes from this input, after compilation and cancellation arming.
	// :debug checks that adding the print did not select the async wrapper.
	let script = r#"
import os,queue,re,signal,subprocess,sys,threading,time
p=subprocess.Popen([sys.argv[1],'--no-splash','repl','--engine=legacy'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=dict(os.environ,RNX_CONFIG='',RNX_HISTORY='/dev/null',NO_COLOR='1'))
def line(stream,seconds,message):
 q=queue.Queue()
 threading.Thread(target=lambda:q.put(stream.readline()),daemon=True).start()
 try:return q.get(timeout=seconds)
 except queue.Empty:raise AssertionError(message)
try:
 p.stdin.write(b'let text = ".await"; println!("ready"); loop { }\n');p.stdin.flush()
 ready=line(p.stdout,10,'input never became ready')
 assert ready.endswith(b'ready\n'),('input never became ready',ready)
 started=time.monotonic()
 p.send_signal(signal.SIGINT)
 diagnostic=line(p.stderr,3,'input became ready but was not interrupted')
 assert diagnostic==b'interrupted\n',diagnostic
 p.stdin.write(b':debug\n1 + 1\n:quit\n');p.stdin.flush()
 out,err=p.communicate(timeout=3)
 assert p.returncode==0,(p.returncode,out,err)
 assert err==b'',err
 assert b'pub fn main(__rnx_state)' in out and b'pub async fn main' not in out,out
 assert b'let text = ".await"' in out,out
 out=re.sub(rb'\[\d+\] (?:> )?',b'',out)
 assert b'2\n' in out,out
 assert time.monotonic()-started<3,'interrupt and next input exceeded three seconds'
finally:
 if p.poll() is None:p.kill();p.wait()
"#;
	let result = Command::new("timeout")
		.args([
			"--kill-after=2s",
			"20s",
			"python3",
			"-c",
			script,
			env!("CARGO_BIN_EXE_rnx"),
		])
		.output()
		.unwrap();
	assert!(result.status.success(), "{result:?}");
}

#[test]
fn a_file_whose_string_mentions_await_is_still_synchronous() {
	let path = script(
		"stringy.rn",
		"pub fn main(_) { let text = \".await\"; text }",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert!(ran.stdout.contains(".await"), "{}", ran.stdout);
}

#[test]
fn select_is_recognized_even_though_it_never_writes_await() {
	// `select` awaits without the word; the compiler refuses it outside an
	// async function, which is how it is recognized.
	let ran = rnx(
		&[
			"eval",
			"let a = rnx_test::test_pending(5); select { r = a => r }",
		],
		None,
	);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "5\n");
}

#[test]
fn an_awaited_async_block_is_recognized() {
	let ran = rnx(&["eval", "(async { 42 }).await"], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "42\n");
}

#[test]
fn declaring_an_async_function_does_not_make_the_input_that_declares_it_async() {
	// The declaration is hoisted above the wrapper, so an input that only
	// declares an awaiting function keeps the synchronous path itself.
	let ran = interrupt(
		&["repl"],
		Some(
			"async fn helper() { rnx_test::test_pending(1).await }\nprintln!(\"\"); println!(\"ready\"); loop { }\n1 + 1\n",
		),
		Signal::WhenLine("ready", Duration::from_secs(60)),
	);
	assert_eq!(
		ran.code,
		Some(0),
		"stdout: {}\nstderr: {}",
		ran.stdout,
		ran.stderr
	);
	assert!(ran.stderr.contains("interrupted"), "{}", ran.stderr);
	assert!(ran.stdout.contains("2\n"), "{}", ran.stdout);
	assert!(
		ran.since_signal < Duration::from_secs(4),
		"{:?}",
		ran.since_signal
	);
}

#[test]
fn a_failure_on_the_last_permitted_instruction_keeps_its_diagnostic() {
	// A failure that lands exactly as the budget runs out leaves the guard
	// exhausted, as a halt does. The error is what the reader needs; the
	// budget is said beside it and never instead of it.
	let path = script("boom.rn", "pub async fn main(_) { panic!(\"boom\") }");
	let mut both = None;
	for budget in 1..=32u32 {
		let ran = rnx(
			&[
				"run",
				"--budget",
				&budget.to_string(),
				path.to_str().unwrap(),
			],
			None,
		);
		assert_eq!(ran.code, Some(1), "budget {budget}: {}", ran.stderr);
		if ran.stderr.contains("Panicked: boom")
			&& ran.stderr.contains("was exhausted at that point")
		{
			both = Some((budget, ran.stderr));
			break;
		}
	}
	let (budget, stderr) = both.expect(
		"no budget reported the panic together with the exhaustion: a failure on the last \
		 permitted instruction is being reported as a budget halt",
	);
	assert!(
		stderr.contains("Panicked: boom"),
		"budget {budget}: {stderr}"
	);
}

#[test]
fn an_entry_point_reached_through_an_alias_is_executed_as_what_it_is() {
	// `pub use ... as main` makes an async function the entry point with no
	// `async` token anywhere near `main`, and the compiled unit keeps its
	// calling convention private. Nothing reads the shape of a file, so this
	// runs; a version that read it halted here for `awaited`.
	let path = script(
		"alias.rn",
		"mod inner {\n    pub async fn work(_) { rnx_test::test_pending(5).await }\n}\npub use inner::work as main;\n",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "5\n");

	let path = script(
		"alias-production-async.rn",
		"mod inner { pub async fn work(_) { time::sleep(1).await?; 7 } }\npub use inner::work as main;",
	);
	let ran = rnx(&["run", "--debug-engine", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "7\n");
	assert!(
		ran.stderr.contains("rnx: engine=execution"),
		"{}",
		ran.stderr
	);

	let path = script(
		"alias-sync.rn",
		"mod inner {\n    pub fn work(_) { 7 }\n}\npub use inner::work as main;\n",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert_eq!(ran.stdout, "7\n");
}

#[test]
fn a_failure_inside_one_slice_does_not_claim_the_whole_budget() {
	// A synchronous input is resumed a slice at a time, and a failure that
	// lands as a slice runs out leaves that slice's guard exhausted. The
	// input's budget is two billion instructions and is nowhere near spent,
	// so nothing may say it was.
	let ran = rnx(
		&["repl"],
		Some("let n=0; for i in 0..1664 { n += i; } let z=0; panic!(\"boom\")\n"),
	);
	assert_eq!(ran.code, Some(0), "{}", ran.stderr);
	assert!(ran.stderr.contains("Panicked: boom"), "{}", ran.stderr);
	assert!(
		!ran.stderr.contains("was exhausted"),
		"a spent slice was reported as a spent budget: {}",
		ran.stderr
	);
}

// Gate 5: diagnostics keep their place after an await.

#[test]
fn a_runtime_error_after_an_await_is_still_placed() {
	let path = script(
		"placed.rn",
		"pub async fn main(_) {\n    rnx_test::test_pending(1).await;\n    let v = [];\n    v[3]\n}\n",
	);
	let ran = rnx(&["run", path.to_str().unwrap()], None);
	assert_eq!(ran.code, Some(1));
	assert!(ran.stderr.contains("runtime error"), "{}", ran.stderr);
	assert!(ran.stderr.contains("line 4"), "{}", ran.stderr);
	assert!(ran.stderr.contains("v[3]"), "{}", ran.stderr);
}

#[test]
fn a_session_error_after_an_await_names_its_input() {
	let ran = rnx(
		&["repl"],
		Some("1\nrnx_test::test_pending(1).await; let v = []; v[3]\n"),
	);
	assert_eq!(ran.code, Some(0));
	assert!(ran.stderr.contains("runtime error"), "{}", ran.stderr);
	assert!(ran.stderr.contains("input 2"), "{}", ran.stderr);
}

#[test]
#[should_panic(expected = "the fixture never printed its readiness line")]
fn a_session_that_never_signals_readiness_is_never_interrupted() {
	// The control for the readiness line: without it, the harness reports the
	// missing premise instead of sending SIGINT and judging the result.
	interrupt(
		&["repl"],
		Some("1 + 1\n"),
		Signal::WhenLine("ready", Duration::from_secs(2)),
	);
}

#[test]
fn conditional_number_call_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-number.rn",
				&format!(
					r#"pub async fn main(_){{let x=(if true{{1}}else{{2}}).max(1);if x==1{{println!("ready");}}http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn indexed_number_call_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-indexed-number.rn",
				&format!(
					r#"pub async fn main(_){{let v=[1];let x=v[0].max(1);if x==1{{println!("ready");}}http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn held_adapter_call_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-held-adapter.rn",
				&format!(
					r#"pub async fn main(_){{let n=[1].iter();let x=n.take(1).count();if x==1u64{{println!("ready");}}http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn qualified_vec_call_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-qualified-vec.rn",
				&format!(
					r#"pub async fn main(_){{let v=[];Vec::insert(v,0,7);if Vec::remove(v,0)==7{{println!("ready");}}http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn unused_byte_binding_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-unused-bytes.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"abc";println!("ready");http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn local_byte_clone_is_not_repeated_on_interrupt() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-clone.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"abc";x.clone();println!("ready");http::get({url:?}).await?.body}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_file_never_reaches_forwarded_byte_length() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-length.rn",
				&format!(
					r#"fn leaf(){{let x=b"ab";x.clone()}}pub async fn main(_){{println!("ready");http::get({url:?}).await?;leaf().len()}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_byte_alias_with_dead_self_push_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-self-push.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"a";if false{{x.push(x)}};let y=(x);println!("ready");http::get({url:?}).await?;42}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_match_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-match.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"abc";println!("ready");http::get({url:?}).await?;match x {{b"abc"=>42,_=>x}}}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_return_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-return.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"abc";println!("ready");http::get({url:?}).await?;x}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_literal_return_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-literal-return.rn",
				&format!(
					r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;b"abc"}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_index_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-index.rn",
				&format!(
					r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;let x=b"abc";x[0]}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_subscript_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-subscript.rn",
				&format!(
					r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;let x=b"abc";x[1]}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_block_key_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-block-key.rn",
				&format!(
					r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;let x=b"abc";x[{{1}}]}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_async_byte_mutation_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mutation in ["x.clear()", "x[0]=1", "x[{0}]=1"] {
		for mode in ["off", "on"] {
			for (binary, selection) in [
				(oracle, "rnx: engine=legacy".to_owned()),
				(
					cli,
					format!("rnx: engine=execution native-requested={mode}"),
				),
			] {
				let listener = TcpListener::bind("127.0.0.1:0").unwrap();
				let url = format!("http://{}/wait", listener.local_addr().unwrap());
				let path = script(
					"interrupt-byte-mutation.rn",
					&format!(
						r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;let x=b"abc";{mutation};x.len()}}"#
					),
				);
				let ran = interrupt_file(
					binary,
					&[
						"run",
						"--debug-engine",
						&format!("--native={mode}"),
						"--budget",
						"2000000000",
						path.to_str().unwrap(),
					],
					None,
					Signal::WhenRequest(listener),
				);
				assert_eq!(ran.code, Some(130), "{}", ran.stderr);
				assert_eq!(ran.stdout, "ready\n");
				assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
			}
		}
	}
}

#[test]
fn interrupted_shared_byte_local_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-shared-byte.rn",
				&format!(
					r#"pub async fn main(_){{let x=b"a";if false{{x.push(x)}};let y=x;println!("ready");http::get({url:?}).await?;42}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_grouped_local_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-grouped-local.rn",
				&format!(
					r#"pub async fn main(_){{let x=#{{a:1}};let k="a";(x)[(k)]={{println!("ready");http::get({url:?}).await?;9}};x.a}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_byte_argument_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-byte-argument.rn",
				&format!(
					r#"fn f(a){{a.len()}}pub async fn main(_){{println!("ready");http::get({url:?}).await?;f(b"a")}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_nested_byte_result_is_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/wait", listener.local_addr().unwrap());
			let path = script(
				"interrupt-nested-byte.rn",
				&format!(
					r#"pub async fn main(_){{println!("ready");http::get({url:?}).await?;(b"a",)}}"#
				),
			);
			let ran = interrupt_file(
				binary,
				&[
					"run",
					"--debug-engine",
					&format!("--native={mode}"),
					"--budget",
					"2000000000",
					path.to_str().unwrap(),
				],
				None,
				Signal::WhenRequest(listener),
			);
			assert_eq!(ran.code, Some(130), "{}", ran.stderr);
			assert_eq!(ran.stdout, "ready\n");
			assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
		}
	}
}

#[test]
fn interrupted_byte_requests_are_not_repeated() {
	let oracle = file_oracle::fixture(
		"stock",
		env!("CARGO_MANIFEST_DIR"),
		env!("CARGO_BIN_EXE_rnx"),
	);
	let cli = std::path::Path::new(env!("CARGO_BIN_EXE_rnx"));
	for mode in ["off", "on"] {
		for (binary, selection) in [
			(oracle, "rnx: engine=legacy".to_owned()),
			(
				cli,
				format!("rnx: engine=execution native-requested={mode}"),
			),
		] {
			for get in [true, false] {
				let listener = TcpListener::bind("127.0.0.1:0").unwrap();
				let url = format!("http://{}/wait", listener.local_addr().unwrap());
				let path = script(
					"interrupt-byte-request.rn",
					&if get {
						format!(
							r#"pub async fn main(_){{println!("ready");http::get_bytes({url:?}).await?.body}}"#
						)
					} else {
						format!(
							r#"pub async fn main(_){{println!("ready");http::request_bytes("GET",{url:?},#{{}}).await?.body}}"#
						)
					},
				);
				let ran = interrupt_file(
					binary,
					&[
						"run",
						"--debug-engine",
						&format!("--native={mode}"),
						"--budget",
						"2000000000",
						path.to_str().unwrap(),
					],
					None,
					Signal::WhenRequest(listener),
				);
				assert_eq!(ran.code, Some(130), "{}", ran.stderr);
				assert_eq!(ran.stdout, "ready\n");
				assert_eq!(ran.stderr, format!("{selection}\ninterrupted\n"));
			}
		}
	}
}
