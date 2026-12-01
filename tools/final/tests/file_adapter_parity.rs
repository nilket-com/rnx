//! Exercise disposal through the same public stage entry a final invokes.
use std::{
	fs,
	os::unix::fs::PermissionsExt,
	path::Path,
	process::{Command, Stdio},
};

#[test]
fn an_unsuccessful_or_interrupted_parity_build_releases_its_directory() {
	let root = std::env::temp_dir().join(rnx_final::receipt::invocation_id());
	fs::create_dir(&root).unwrap();
	let stub = root.join("cargo");
	fs::write(&stub,"#!/bin/sh\nset -eu\nif test -n \"$PARITY_FIFO\"; then printf 'ready\\n' >\"$PARITY_FIFO\"; exec sleep 300; fi\nexit 29\n").unwrap();
	fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
	for signal in [false, true] {
		let out = root.join(if signal { "interrupted" } else { "failed" });
		let fifo = root.join("ready");
		let mut cmd = Command::new(env!("CARGO_BIN_EXE_rnx-final"));
		for (k, _) in std::env::vars_os() {
			if k.as_encoded_bytes().starts_with(b"RNX_FINAL_") {
				cmd.env_remove(k);
			}
		}
		if signal {
			assert!(
				Command::new("mkfifo")
					.arg(&fifo)
					.status()
					.unwrap()
					.success()
			);
			cmd.env("PARITY_FIFO", &fifo);
		} else {
			cmd.env("PARITY_FIFO", "");
		}
		let mut process = cmd
			.env(
				"PATH",
				format!("{}:{}", root.display(), std::env::var("PATH").unwrap()),
			)
			.args(["stage", "file-adapter-parity", "--out"])
			.arg(&out)
			.stdout(Stdio::null())
			.spawn()
			.unwrap();
		if signal {
			let ready = Command::new("timeout")
				.args(["60", "cat"])
				.arg(&fifo)
				.output()
				.unwrap();
			assert_eq!(
				ready.stdout,
				b"ready\n",
				"{}",
				fs::read_to_string(out.join("worker.log")).unwrap_or_default()
			);
			// SAFETY: the child is still owned by this test and has not been reaped.
			assert_eq!(unsafe { libc::kill(process.id() as i32, libc::SIGTERM) }, 0);
		}
		assert!(!process.wait().unwrap().success());
		let read = |name: &str| {
			serde_json::from_slice::<serde_json::Value>(
				&fs::read(out.join(Path::new(name))).unwrap(),
			)
			.unwrap()
		};
		assert_eq!(read("RESULT.json")["status"], "FAIL");
		assert_eq!(read("work-RELEASE.json")["removed"], true);
		assert!(!out.join("work").exists());
	}
	fs::remove_dir_all(root).unwrap();
}
