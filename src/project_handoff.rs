//! Receiver for the retained private file-resume protocol.
use crate::program::{Loader, handoff::Journal};
use serde::Deserialize;
use std::{
	cell::RefCell,
	fs::File,
	io,
	os::{
		fd::{AsRawFd, FromRawFd, RawFd},
		unix::fs::MetadataExt,
	},
};

const MARKER: &str = "--rnx-resume-project-file-v1";
const SEALS: i32 = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;

#[derive(Deserialize)]
struct Invocation {
	version: u32,
	pid: u32,
	device: u64,
	inode: u64,
	argv: Vec<String>,
	budget: usize,
	route: serde_json::Value,
	unblock: bool,
	title: bool,
	sources: Journal,
}

pub(crate) struct Resume {
	pub(crate) sources: rune::Sources,
	pub(crate) loader: Loader,
	pub(crate) budget: usize,
}
thread_local! {
	static RESUME: RefCell<Option<Resume>> = const { RefCell::new(None) };
}

pub(crate) fn take_resume() -> Option<Resume> {
	RESUME.take()
}

fn interrupt_mask(how: libc::c_int) -> io::Result<bool> {
	// Both signal sets are fully initialized before they are inspected.
	unsafe {
		let mut set = std::mem::zeroed();
		let mut old = std::mem::zeroed();
		libc::sigemptyset(&mut set);
		libc::sigaddset(&mut set, libc::SIGINT);
		let error = libc::pthread_sigmask(how, &set, &mut old);
		if error != 0 {
			return Err(io::Error::from_raw_os_error(error));
		}
		Ok(libc::sigismember(&old, libc::SIGINT) == 1)
	}
}

fn duplicate(fd: RawFd) -> io::Result<File> {
	let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
	if copy < 0 {
		return Err(io::Error::last_os_error());
	}
	Ok(unsafe { File::from_raw_fd(copy) })
}

// A generated project already supplies its reviewed launcher. Ask that
// launcher about the existing resume before opening the supplied descriptor.
// Outside this scoped query the explicit-legacy callback keeps its behavior.
#[cfg(all(
	target_arch = "x86_64",
	target_env = "gnu",
	feature = "project-file-bundle"
))]
thread_local! {
	static RESUME_QUERY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(all(
	target_arch = "x86_64",
	target_env = "gnu",
	feature = "project-file-bundle"
))]
pub(crate) fn checking_resume() -> bool {
	RESUME_QUERY.get()
}

#[cfg(all(
	target_arch = "x86_64",
	target_env = "gnu",
	feature = "project-file-bundle"
))]
fn check_resume_route(launch: fn(bool) -> io::Result<()>) -> io::Result<()> {
	struct Reset(bool);
	impl Drop for Reset {
		fn drop(&mut self) {
			RESUME_QUERY.set(self.0);
		}
	}
	let _reset = Reset(RESUME_QUERY.replace(true));
	launch(true)
}

pub(crate) fn resume_requested(launch: fn(bool) -> io::Result<()>) -> crate::Result<bool> {
	let Some(arg) = std::env::args_os().nth(1) else {
		return Ok(false);
	};
	let Some(value) = arg
		.to_str()
		.and_then(|s| s.strip_prefix(MARKER))
		.and_then(|s| s.strip_prefix('='))
	else {
		return Ok(false);
	};
	#[cfg(all(
		target_arch = "x86_64",
		target_env = "gnu",
		feature = "project-file-bundle"
	))]
	check_resume_route(launch)?;
	#[cfg(not(all(
		target_arch = "x86_64",
		target_env = "gnu",
		feature = "project-file-bundle"
	)))]
	let _ = launch;
	let fd: RawFd = value.parse()?;
	if fd < 3 {
		return Err("invalid project handoff descriptor".into());
	}
	let file = duplicate(fd)?;
	let seals = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };
	if seals < 0 || seals & SEALS != SEALS {
		return Err("unsealed project handoff".into());
	}
	let invocation: Invocation = serde_json::from_reader(file)?;
	let meta = std::fs::metadata("/proc/self/exe")?;
	if invocation.version != 1
		|| invocation.pid != std::process::id()
		|| invocation.device != meta.dev()
		|| invocation.inode != meta.ino()
		|| invocation.argv != crate::env::command_line(std::env::args_os().skip(1))?
		|| invocation.route.get("route").and_then(|v| v.as_str()) != Some("legacy_refusal")
	{
		return Err("invalid project handoff identity".into());
	}
	unsafe {
		libc::close(fd);
	}
	crate::terminal::handoff_title(Some(invocation.title));
	let (sources, loader) = invocation.sources.restore()?;
	RESUME.set(Some(Resume {
		sources,
		loader,
		budget: invocation.budget,
	}));
	crate::platform::watch_for_interrupt();
	if invocation.unblock {
		interrupt_mask(libc::SIG_UNBLOCK)?;
	}
	Ok(true)
}
