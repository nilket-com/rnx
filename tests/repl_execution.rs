//! Opt-in persistent CLI contract; no engine fallback or transcript replay.
#![cfg(unix)]
use std::{
	io::Write,
	process::{Command, Output, Stdio},
};
fn repl(engine: Option<&str>, input: &str) -> Output {
	let mut command = Command::new("timeout");
	command.args([
		"--kill-after=2s",
		"30s",
		env!("CARGO_BIN_EXE_rnx"),
		"--no-splash",
		"repl",
	]);
	if let Some(engine) = engine {
		command.arg(format!("--engine={engine}"));
	}
	let mut child = command
		.env("RNX_CONFIG", "")
		.env("RNX_HISTORY", "/dev/null")
		.env("NO_COLOR", "1")
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	child
		.stdin
		.take()
		.unwrap()
		.write_all(input.as_bytes())
		.unwrap();
	child.wait_with_output().unwrap()
}
#[test]
fn default_stays_legacy_and_execution_session_is_sticky_across_reset() {
	let input = "let n=7;let c=||n;let shared=[1];0\nshared.push(2);c()\nshared.len()\n:vars\n:help shared\n:renumber\nc()\n:reset\n7\n:quit\n";
	let vm_run = repl(Some("legacy"), input);
	for engine in [None, Some("auto"), Some("execution")] {
		let actual = repl(engine, input);
		assert!(actual.status.success(), "{:?}", actual);
		assert_eq!(actual.stdout, vm_run.stdout, "{engine:?}");
		assert_eq!(actual.stderr, vm_run.stderr, "{engine:?}");
	}
	let actual = repl(
		Some("execution"),
		"let a=[1];0\na.push(2);async {1}.await\na.len()\n:dep polars\na.len()\nselect {_ = time::sleep(0)=>7}\n:reset\nasync {1}.await\nlet future=async {1};0\nselect {_ = time::sleep(0)=>7}\n:quit\n",
	);
	let mut out = String::from_utf8(actual.stdout).unwrap();
	for number in 1..=8 {
		out = out
			.replace(&format!("[{number}] > "), "")
			.replace(&format!("[{number}] "), "");
	}
	let err = String::from_utf8(actual.stderr).unwrap();
	assert!(actual.status.success());
	assert_eq!(out, "0\n1\n2\n2\nsession reset\n1\n");
	assert!(err.contains(":dep requires a terminal"), "{err}");
	let refusals: Vec<_> = err
		.lines()
		.filter(|line| line.starts_with("refused:"))
		.collect();
	assert_eq!(
		refusals,
		[
			"refused: select is not available in an execution session; start `rnx repl` without --engine=execution (input 5, line 1, column 1)",
			"refused: async block futures as values are not available; await the block directly as async { ... }.await (input 2, line 1, column 12)",
			"refused: select is not available in an execution session; start `rnx repl` without --engine=execution (input 3, line 1, column 1)",
		]
	);
	assert!(!err.contains("select the `"), "{err}");
	assert!(!err.contains("use the legacy session engine"), "{err}");
}
#[test]
fn shared_methods_change_the_values_a_session_keeps() {
	let input = "let v=[1,2,3];let o=#{a:1};let s=String::from(\"ab\");let w=v;0\nv.insert(0,9)\n(v.pop(),w)\no.insert(\"b\",2);o.remove(\"a\")\nfn empty(x) { x.clear();x }\nempty(s);s.reserve(4);(s,o)\nlet f=Vec::remove;f(w,0)\n(empty(v),w,empty(o),o)\nv.pop()\n:quit\n";
	let vm_run = repl(Some("legacy"), input);
	let actual = repl(Some("execution"), input);
	assert!(actual.status.success(), "{actual:?}");
	assert!(actual.stderr.is_empty(), "{actual:?}");
	assert_eq!(actual.stdout, vm_run.stdout);
	assert_eq!(actual.stderr, vm_run.stderr);
}
#[test]
fn extend_changes_the_values_a_session_keeps() {
	let input = "let v=[1];let w=v;let i=[4,5].iter();0\nv.extend([2,3])\nw\nv.extend(i);(w,i.next())\nv.extend(w.iter().map(|x| x))\nw.extend([8,9].iter().rev());v\nlet f=Vec::extend;f(v,0..2);Vec::extend(w,#{a:1})\nfn add(x,y) { x.extend(y);x }\nadd(v,Some(7))\nv.extend([1,0].iter().map(|x| 6/x))\nv\nv.extend(v)\nw.len()\n:quit\n";
	let vm_run = repl(Some("legacy"), input);
	let actual = repl(Some("execution"), input);
	assert_eq!(actual.status.code(), vm_run.status.code());
	assert_eq!(actual.stdout, vm_run.stdout);
	// The session engine lists the calls in addition.
	let [errors, expected] = [&actual, &vm_run].map(|run| {
		let text = String::from_utf8_lossy(&run.stderr);
		let first = text
			.lines()
			.filter(|line| line.starts_with("runtime error"));
		first.map(str::to_owned).collect::<Vec<_>>()
	});
	assert_eq!(expected.len(), 3);
	assert_eq!(errors, expected);
}
#[test]
fn capacity_answers_for_the_values_a_session_keeps() {
	let input = "let v=[1,2,3];v.capacity()\nv.push(4);v.push(5);v.capacity()\nlet w=v.clone();w.capacity()\nlet f=Vec::capacity;(f(w),Vec::capacity(v))\nfn room(x) { x.capacity() }\n(room(\"abc\"),room([]))\nlet i=v.iter();room(v)\nv=(0..2000).iter().collect::<Vec>();room(v)\nv.clear();(v.capacity(),v)\nf(\"a\")\nv.capacity(1)\ndrop(w);room(w)\nroom(v)\n:quit\n";
	let vm_run = repl(Some("legacy"), input);
	let actual = repl(Some("execution"), input);
	assert_eq!(actual.status.code(), vm_run.status.code());
	assert_eq!(actual.stdout, vm_run.stdout);
	// The session engine lists the calls in addition.
	let [errors, expected] = [&actual, &vm_run].map(|run| {
		let text = String::from_utf8_lossy(&run.stderr);
		let first = text
			.lines()
			.filter(|line| line.starts_with("runtime error"));
		first.map(str::to_owned).collect::<Vec<_>>()
	});
	assert_eq!(expected.len(), 3);
	assert_eq!(errors, expected);
}
#[test]
fn execution_spelling_is_repl_only() {
	for (entry, expected) in [
		("eval", "--engine=execution is available only with rnx repl"),
		(
			"run",
			"the file engine option --engine= was removed. For an execution session, use `rnx repl --engine=execution`.",
		),
	] {
		let output = Command::new(env!("CARGO_BIN_EXE_rnx"))
			.args([entry, "--engine=execution", "7"])
			.env("RNX_CONFIG", "")
			.env("NO_COLOR", "1")
			.output()
			.unwrap();
		assert_eq!(output.status.code(), Some(1), "{entry}");
		assert!(output.stdout.is_empty(), "{entry}");
		let message = String::from_utf8(output.stderr).unwrap();
		assert!(message.contains(expected), "{entry}: {message}");
	}
}
#[test]
fn ctrl_c_after_output_stops_a_pure_loop_and_session_remains_usable() {
	let script = r#"
import os,re,signal,subprocess,sys
p=subprocess.Popen([sys.argv[1],'--no-splash','repl','--engine='+sys.argv[2]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=dict(os.environ,RNX_CONFIG='',RNX_HISTORY='/dev/null',NO_COLOR='1'))
try:
 p.stdin.write(b'println!("ready"); loop {}\n');p.stdin.flush()
 ready=p.stdout.readline();assert ready.endswith(b'ready\n'),ready
 p.send_signal(signal.SIGINT)
 assert p.stderr.readline()==b'interrupted\n'
 p.stdin.write(b'7\n:quit\n');p.stdin.flush()
 out,err=p.communicate(timeout=15)
 out=re.sub(rb'\[\d+\] (?:> )?',b'',out)
 assert p.returncode==0 and out==b'7\n' and err==b'',(p.returncode,out,err)
finally:
 if p.returncode is None: p.kill();p.wait()
"#;
	for engine in ["legacy", "execution"] {
		let output = Command::new("timeout")
			.args([
				"--kill-after=2s",
				"25s",
				"python3",
				"-c",
				script,
				env!("CARGO_BIN_EXE_rnx"),
				engine,
			])
			.output()
			.unwrap();
		assert!(output.status.success(), "{engine}: {output:?}");
	}
}
