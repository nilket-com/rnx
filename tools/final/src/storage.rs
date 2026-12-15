//! Per-stage kernel accounting for the instrumented complete final.
use crate::storage_counters::{Bytes, Drive, device_io, pressure, process_io};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
	collections::BTreeMap,
	ffi::OsString,
	fs,
	path::{Path, PathBuf},
	sync::{Arc, Mutex, mpsc},
	thread,
	time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// Pool-30 replay high-water plus both fixture allowances, with no GiB rounding.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct WritebackBudget {
	pub non_target_bytes: u64,
	pub sampled_slice_shmem_limit_bytes: u64,
	pub reservation_bytes: u64,
	pub host_reserve_bytes: u64,
	pub threshold_bytes: u64,
}

pub(crate) static WRITEBACK_BUDGET: std::sync::LazyLock<WritebackBudget> =
	std::sync::LazyLock::new(|| {
		serde_json::from_str(include_str!("../writeback-budget.json"))
			.expect("invalid checked-in writeback budget")
	});

fn check_writeback_shmem(bytes: u64) -> Result<()> {
	let limit = WRITEBACK_BUDGET.sampled_slice_shmem_limit_bytes;
	ensure!(
		bytes <= limit,
		"writeback sampled slice shmem exceeded: observed={bytes} limit={limit} bytes"
	);
	Ok(())
}

struct Stage {
	fixture: PathBuf,
	path: PathBuf,
	reaped: Bytes,
	last_fixture: Option<GroupCounters>,
	retired_fixture: GroupCounters,
}

struct Registry {
	root: PathBuf,
	device: Option<String>,
	stages: BTreeMap<String, Arc<Mutex<Stage>>>,
}

static ACTIVE: Mutex<Option<Arc<Mutex<Registry>>>> = Mutex::new(None);

/// The final moved its sole process into this leaf before delegating controllers.
pub(crate) fn service_for_controller(path: &str) -> Option<String> {
	let active = ACTIVE.lock().unwrap().clone()?;
	let state = active.lock().unwrap();
	let group = Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/'));
	(group == state.root.join("controller"))
		.then(|| {
			state
				.root
				.strip_prefix("/sys/fs/cgroup")
				.unwrap()
				.to_string_lossy()
				.into_owned()
		})
		.map(|s| format!("/{s}"))
}

pub(crate) fn memory_events() -> Option<BTreeMap<String, u64>> {
	let active = ACTIVE.lock().unwrap();
	match active.as_ref() {
		Some(r) => job_budget::memory::memory_events_at(&r.lock().unwrap().root),
		None => job_budget::memory::memory_events(),
	}
}

pub(crate) struct Membership {
	registry: Arc<Mutex<Registry>>,
	name: String,
}

impl Membership {
	pub fn lookup(env: &[(OsString, OsString)]) -> Option<Self> {
		let registry = ACTIVE.lock().unwrap().clone()?;
		let name = env
			.iter()
			.find(|(k, _)| k == "RNX_FINAL_STORAGE_STAGE")?
			.1
			.to_str()?
			.to_owned();
		Some(Self { registry, name })
	}
	pub fn process_accounting(&self) -> bool {
		self.registry.lock().unwrap().device.is_none()
	}
	pub fn attach(&self, pid: u32) -> Result<()> {
		let stage = self
			.registry
			.lock()
			.unwrap()
			.stages
			.get(&self.name)
			.context("unknown storage stage")?
			.clone();
		fs::write(
			stage.lock().unwrap().path.join("cgroup.procs"),
			pid.to_string(),
		)?;
		Ok(())
	}
	pub fn retire(&self, io: Option<[u64; 2]>) -> Result<()> {
		if self.process_accounting() {
			let [read, written] = io.context("guardian missing final process I/O totals")?;
			let stage = self
				.registry
				.lock()
				.unwrap()
				.stages
				.get(&self.name)
				.context("unknown storage stage")?
				.clone();
			stage.lock().unwrap().reaped.add(Bytes { read, written });
		}
		Ok(())
	}
}

pub(crate) fn own_io() -> Result<[u64; 2]> {
	let io = process_io(Path::new("/proc/self/io"))?;
	Ok([io.read, io.written])
}

fn timestamp_ms() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap()
		.as_millis() as u64
}

#[derive(Default)]
struct GroupCounters {
	bytes: Bytes,
	cpu: [u64; 2],
	io: [u64; 2],
}

impl GroupCounters {
	fn read(dir: &Path, device: Option<&str>) -> Result<Self> {
		let cpu = pressure(&dir.join("cpu.pressure"))?;
		let io = pressure(&dir.join("io.pressure"))?;
		let bytes = if let Some(device) = device {
			device_io(&fs::read_to_string(dir.join("io.stat"))?, device)?
		} else {
			let mut bytes = Bytes::default();
			live_bytes(dir, &mut bytes)?;
			bytes
		};
		Ok(Self { bytes, cpu, io })
	}

	fn add(&mut self, other: &Self) {
		self.bytes.add(other.bytes);
		for n in 0..2 {
			self.cpu[n] += other.cpu[n];
			self.io[n] += other.io[n];
		}
	}
}

impl Stage {
	fn sample(&mut self, device: Option<&str>) -> Result<Value> {
		let mut total = GroupCounters::read(&self.path, device)?;
		total.bytes.add(self.reaped);
		// Read the fixture as a unit. A missing counter in an existing
		// slice is an error; systemd may retire the entire slice mid-read.
		let fixture = match GroupCounters::read(&self.fixture, device) {
			Ok(sample) => Some(sample),
			Err(err)
				if err
					.downcast_ref::<std::io::Error>()
					.is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
					&& !self.fixture.try_exists()? =>
			{
				None
			}
			Err(err) => return Err(err),
		};
		let present = fixture.is_some();
		if let Some(current) = &fixture {
			total.add(current);
		} else if let Some(mut last) = self.last_fixture.take() {
			// Process I/O folds into the guardian when children are reaped.
			// Device I/O and PSI are cumulative for the life of the cgroup.
			if device.is_none() {
				last.bytes = Bytes::default();
			}
			self.retired_fixture.add(&last);
		}
		total.add(&self.retired_fixture);
		self.last_fixture = fixture;
		Ok(
			json!({"bytes":total.bytes,"cpu_psi_us":total.cpu,"io_psi_us":total.io,"includes_fixture_slice":present}),
		)
	}
}

fn sample_stages(
	state: &Mutex<Registry>,
	device: Option<&str>,
) -> Result<(BTreeMap<String, Value>, u64)> {
	let locking = Instant::now();
	let snapshot = state.lock().unwrap().stages.clone();
	let lock_us = locking.elapsed().as_micros() as u64;
	let mut rows = BTreeMap::new();
	for (name, stage) in snapshot {
		let row = stage
			.lock()
			.unwrap()
			.sample(device)
			.with_context(|| format!("sample {name}"))?;
		rows.insert(name, row);
	}
	Ok((rows, lock_us))
}

// A process can lose access to its io counters after dropping its address
// space but before becoming a zombie. Linux stat field 9 exposes PF_EXITING.
// Its waited-for I/O will be included by the parent, as for a zombie.
fn classify_io_error(error: anyhow::Error, stat: std::io::Result<Vec<u8>>) -> Result<()> {
	let bytes = match stat {
		Err(e) if matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ESRCH)) => return Ok(()),
		Err(e) => return Err(error.context(format!("read stat: {e}"))),
		Ok(bytes) => bytes,
	};
	// The command name can contain ')' and arbitrary non-UTF8 bytes.
	let fields = bytes
		.iter()
		.rposition(|&c| c == b')')
		.and_then(|i| std::str::from_utf8(&bytes[i + 1..]).ok());
	let mut words = fields.unwrap_or_default().split_ascii_whitespace();
	let state = words.next();
	let flags = words.nth(5).and_then(|s| s.parse::<u32>().ok());
	const PF_EXITING: u32 = 4;
	let denied = error
		.downcast_ref::<std::io::Error>()
		.is_some_and(|e| e.raw_os_error() == Some(libc::EACCES));
	match (state, flags) {
		(Some("Z" | "X"), Some(_)) => Ok(()),
		(Some(_), Some(bits)) if denied && bits & PF_EXITING != 0 => Ok(()),
		_ => Err(error.context(format!("stat state={state:?} flags={flags:?}"))),
	}
}

fn sample_process(path: &Path, sum: &mut Bytes) -> Result<()> {
	use std::os::fd::AsRawFd;
	// Keep both reads tied to one task even if the PID is recycled.
	let dir = match fs::File::open(path) {
		Err(e) if matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ESRCH)) => return Ok(()),
		file => file.with_context(|| format!("open {}", path.display()))?,
	};
	let pinned = Path::new("/proc/self/fd").join(dir.as_raw_fd().to_string());
	match process_io(&pinned.join("io")) {
		Ok(bytes) => sum.add(bytes),
		Err(error) => classify_io_error(error, fs::read(pinned.join("stat")))
			.with_context(|| format!("read {}/io at {} ms", path.display(), timestamp_ms()))?,
	}
	Ok(())
}

fn live_bytes(group: &Path, sum: &mut Bytes) -> Result<()> {
	let procs = group.join("cgroup.procs");
	for pid in fs::read_to_string(&procs)
		.with_context(|| format!("read {}", procs.display()))?
		.split_whitespace()
	{
		sample_process(&Path::new("/proc").join(pid), sum)
			.with_context(|| format!("group {}", group.display()))?;
	}
	for entry in fs::read_dir(group)? {
		let entry = entry?;
		if entry.file_type()?.is_dir() {
			match live_bytes(&entry.path(), sum) {
				Err(err)
					if err
						.downcast_ref::<std::io::Error>()
						.is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
				result => result?,
			}
		}
	}
	Ok(())
}

pub(super) fn fixture_slice(stage: &str) -> Option<String> {
	let active = ACTIVE.lock().unwrap().clone()?;
	let handle = active.lock().unwrap().stages.get(stage)?.clone();
	let stage = handle.lock().unwrap();
	Some(stage.fixture.file_name()?.to_str()?.to_owned())
}

pub(crate) struct Session {
	pub latest: PathBuf,
	receipt_dir: PathBuf,
	registry: Arc<Mutex<Registry>>,
	stop: mpsc::Sender<()>,
	worker: thread::JoinHandle<Result<()>>,
}

// Called after every stage has drained, including on a failed final.
fn retain_wait_logs(runtime: &Path, out: &Path) -> Result<()> {
	for entry in fs::read_dir(runtime)? {
		let entry = entry?;
		let name = entry.file_name();
		let Some(log) = name.to_str().and_then(|name| name.strip_suffix(".jsonl")) else {
			continue;
		};
		ensure!(
			log.starts_with("STORAGE-")
				&& log
					.rsplit_once('-')
					.is_some_and(|(_, pid)| pid.parse::<u32>().is_ok())
				&& entry.file_type()?.is_file(),
			"invalid storage wait log {name:?}"
		);
		let target = out.join(&name);
		let pending = target.with_extension("jsonl.pending");
		fs::copy(entry.path(), &pending)?;
		fs::rename(pending, target)?;
		fs::remove_file(entry.path())?;
	}
	Ok(())
}

impl Session {
	pub fn start(root: &Path, out: &Path, unit: &str) -> Result<Self> {
		ensure!(
			crate::guardian::own_unit()? == unit,
			"storage needs its dedicated final unit"
		);
		let group = Path::new("/sys/fs/cgroup").join(unit.trim_start_matches('/'));
		let drive = Drive::for_path(root)?;
		let common = group.parent().context("missing service parent")?.to_owned();
		let writeback = std::env::var_os("RNX_FINAL_WRITEBACK").map(PathBuf::from);
		let runtime = PathBuf::from(
			std::env::var_os("XDG_RUNTIME_DIR").context("missing runtime directory")?,
		);
		let mut stat = std::mem::MaybeUninit::<libc::statfs>::uninit();
		let path = std::ffi::CString::new(runtime.as_os_str().as_encoded_bytes())?;
		// SAFETY: path is terminated and stat is initialized on success.
		ensure!(
			unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } == 0
				&& unsafe { stat.assume_init() }.f_type == libc::TMPFS_MAGIC,
			"storage sample needs runtime tmpfs"
		);
		let latest_dir = runtime.join(format!("rnx-storage-{}", crate::receipt::invocation_id()));
		use std::os::unix::fs::DirBuilderExt;
		fs::DirBuilder::new().mode(0o700).create(&latest_dir)?;
		let latest = latest_dir.join("STORAGE-latest.json");
		let delegated = fs::read_to_string(group.join("cgroup.controllers"))?;
		let device = delegated
			.split_whitespace()
			.any(|v| v == "io")
			.then(|| drive.number.clone());
		if fs::read_to_string("/proc/sys/kernel/hostname")?.trim() == "strix" {
			ensure!(
				device.is_some(),
				"strix publication requires delegated device I/O accounting"
			);
		}
		let controller = group.join("controller");
		fs::create_dir(&controller)?;
		fs::write(controller.join("cgroup.procs"), "0")?;
		// Stages must also see the CPU set, memory and process controllers
		// inherited from the service, including its memory admission limits.
		let enable = delegated
			.split_whitespace()
			.map(|c| format!("+{c}"))
			.collect::<Vec<_>>()
			.join(" ");
		if let Err(e) = fs::write(group.join("cgroup.subtree_control"), enable) {
			fs::write(group.join("cgroup.procs"), "0")?;
			fs::remove_dir(controller)?;
			return Err(e.into());
		}
		let registry = Arc::new(Mutex::new(Registry {
			root: group,
			device: device.clone(),
			stages: BTreeMap::new(),
		}));
		let mut active = ACTIVE.lock().unwrap();
		ensure!(active.is_none(), "storage already active");
		*active = Some(registry.clone());
		let (stop, rx) = mpsc::channel();
		let state = registry.clone();
		let receipt_dir = out.to_owned();
		let out = receipt_dir.clone();
		let worker = thread::spawn(move || {
			let epoch = Instant::now();
			let elapsed = || epoch.elapsed().as_micros() as u64;
			let mut rows = Vec::new();
			let mut prev = None;
			let mut finish = false;
			loop {
				let start = Instant::now();
				let start_us = elapsed();
				let time = timestamp_ms();
				let host = drive.sample()?;
				let mut memory = crate::storage_counters::memory_sample(&common)?;
				if let Some(backing) = &writeback {
					// The backing directory is released before the last sample.
					let mount = backing.parent().context("missing host tmpfs")?;
					memory["host_tmpfs_available_bytes"] =
						json!(crate::controller::disk_free(mount)?);
				}
				let (stages, lock_us) = sample_stages(&state, device.as_deref())?;
				let mut row = json!({"unix_ms":time,"start_us":start_us,"read_end_us":elapsed(),"read_end_unix_ms":timestamp_ms(),"registry_us":lock_us,"memory":memory,"host":host,"stages":stages});
				if let Some(previous) = &prev {
					row["delta"] = delta(&row, previous)?;
					row["interval_ms"] = json!(
						(start_us - previous["start_us"].as_u64().context("missing timestamp")?)
							/ 1000
					);
				}
				row["missed_interval"] =
					json!(row["interval_ms"].as_u64().is_some_and(|ms| ms > 10_000));
				let latest = latest_dir.join("STORAGE-latest.json");
				let tmp = latest_dir.join("STORAGE-latest.pending");
				fs::write(
					&tmp,
					serde_json::to_vec(
						&json!({"unix_ms":time,"host":host,"delta":row["delta"]["host"]}),
					)?,
				)?;
				fs::rename(tmp, latest)?;
				row["published_us"] = json!(elapsed());
				row["published_unix_ms"] = json!(timestamp_ms());
				prev =
					Some(json!({"start_us":start_us,"unix_ms":time,"host":host,"stages":stages}));
				rows.push(row);
				if finish {
					break;
				}
				finish = !matches!(
					rx.recv_timeout(Duration::from_secs(5).saturating_sub(start.elapsed())),
					Err(mpsc::RecvTimeoutError::Timeout)
				);
			}
			let mut waits = BTreeMap::new();
			for entry in fs::read_dir(&out)? {
				let path = entry?.path();
				if let Some(name) = path.file_name().and_then(|n| n.to_str())
					&& name.starts_with("STORAGE-")
					&& name.ends_with(".jsonl")
				{
					waits.insert(name.to_owned(), crate::receipt::digest(&path)?);
				}
			}
			let max_interval_ms = rows.iter().filter_map(|r| r["interval_ms"].as_u64()).max();
			let source = if device.is_some() {
				"io.stat"
			} else {
				"process tree across all devices"
			};
			let peak_shmem = rows
				.iter()
				.filter_map(|r| r["memory"]["shmem"].as_u64())
				.max();
			let budget = writeback.as_ref().map(|_| {
				let mut record = json!(&*WRITEBACK_BUDGET);
				record["sampled_slice_shmem_peak_bytes"] = json!(peak_shmem);
				record["observed_peak_bytes"] = json!(
					rows.last()
						.and_then(|r| r["memory"]["memory.peak"].as_u64())
				);
				record
			});
			crate::receipt::atomic_json(
				&out.join("STORAGE.json"),
				&json!({
					"schema": 2,
					"memory_cgroup":common,
					"writeback_budget":budget,
					"device": drive.number,
					"stage_io_source": source,
					"per_device_stage_bytes": device.is_some(),
					"late_writeback_observable": device.is_some(),
					"late_writeback": if device.is_some() { "charged to the cgroup that dirtied the pages through the last sample" } else { "unavailable" },
					"max_interval_ms": max_interval_ms,
					"wait_receipts": waits,
					"samples": rows,
				}),
			)?;
			if writeback.is_some() {
				check_writeback_shmem(peak_shmem.context("missing slice shmem samples")?)?;
				let last = &rows.last().context("missing memory samples")?["memory"];
				ensure!(
					last["memory.peak"].as_u64().context("missing peak")?
						<= WRITEBACK_BUDGET.reservation_bytes,
					"common writeback memory peak exceeded reservation"
				);
				for event in ["oom", "oom_kill"] {
					ensure!(
						last["memory.events"][event].as_u64() == Some(0),
						"common parent memory.events {event}: {}",
						last["memory.events"][event]
					);
				}
			}
			Ok(())
		});
		Ok(Self {
			receipt_dir,
			latest,
			registry,
			stop,
			worker,
		})
	}
	pub fn stage(&self, name: &str) -> Result<()> {
		ensure!(
			Path::new(name).file_name().and_then(|x| x.to_str()) == Some(name),
			"invalid stage name"
		);
		let mut state = self.registry.lock().unwrap();
		let path = state.root.join(format!("stage-{name}"));
		fs::create_dir(&path)?;
		let parent = state.root.parent().context("service has no parent slice")?;
		let prefix = parent
			.file_name()
			.and_then(|n| n.to_str())
			.and_then(|n| n.strip_suffix(".slice"))
			.map(|n| format!("{n}-"))
			.unwrap_or_default();
		let id = if prefix.starts_with("rnxwriteback") {
			crate::pyjson::hex(name.as_bytes())
		} else {
			crate::receipt::invocation_id()
		};
		let fixture = parent.join(format!("{prefix}rnxfixture{id}.slice"));
		state.stages.insert(
			name.to_owned(),
			Arc::new(Mutex::new(Stage {
				fixture,
				path,
				reaped: Bytes::default(),
				last_fixture: None,
				retired_fixture: GroupCounters::default(),
			})),
		);
		Ok(())
	}
	pub fn finish(self) -> Result<()> {
		let runtime = self.latest.parent().unwrap();
		let retained = retain_wait_logs(runtime, &self.receipt_dir);
		let _ = self.stop.send(());
		let result = self
			.worker
			.join()
			.map_err(|_| anyhow::anyhow!("storage sampler panicked"))?;
		let _ = fs::remove_file(&self.latest);
		let removed = fs::remove_dir(runtime)
			.with_context(|| format!("remove storage runtime directory {}", runtime.display()));
		*ACTIVE.lock().unwrap() = None;
		let registry = self.registry.lock().unwrap();
		for stage in registry.stages.values() {
			let stage = stage.lock().unwrap();
			if stage.fixture.try_exists()? {
				let status = std::process::Command::new("systemctl")
					.args(["--user", "stop"])
					.arg(stage.fixture.file_name().unwrap())
					.status()?;
				ensure!(
					status.success() || !stage.fixture.try_exists()?,
					"cannot retire fixture slice"
				);
			}
			fs::remove_dir(&stage.path)?;
		}
		let controllers = registry.root.join("cgroup.subtree_control");
		let disable = fs::read_to_string(&controllers)?
			.split_whitespace()
			.map(|c| format!("-{c}"))
			.collect::<Vec<_>>()
			.join(" ");
		fs::write(controllers, disable)?;
		fs::write(registry.root.join("cgroup.procs"), "0")?;
		fs::remove_dir(registry.root.join("controller"))?;
		retained.and(result).and(removed)
	}
}

fn difference(now: &Value, before: &Value) -> Result<i128> {
	Ok(i128::from(now.as_u64().context("missing storage counter")?)
		- i128::from(before.as_u64().unwrap_or(0)))
}

fn delta(now: &Value, previous: &Value) -> Result<Value> {
	let host = &now["host"];
	let prior = &previous["host"];
	let n = difference(&host["completed"], &prior["completed"])?;
	let ms = difference(&host["request_ms"], &prior["request_ms"])?;
	let components = crate::storage_counters::component_changes(host, prior)?;
	let continuous = components.values().all(|c| c["discontinuity"] == false);
	let mut stages = BTreeMap::new();
	for (name, row) in now["stages"].as_object().context("missing stages")? {
		let old = &previous["stages"][name];
		let pair = |key: &str| -> Result<[i128; 2]> {
			Ok([
				difference(&row[key][0], &old[key][0])?,
				difference(&row[key][1], &old[key][1])?,
			])
		};
		stages.insert(name,json!({"read_bytes":difference(&row["bytes"]["read"],&old["bytes"]["read"])?,"written_bytes":difference(&row["bytes"]["written"],&old["bytes"]["written"])?,"cpu_psi_us":pair("cpu_psi_us")?,"io_psi_us":pair("io_psi_us")?}));
	}
	Ok(
		json!({"host":{"read_bytes":difference(&host["read_bytes"],&prior["read_bytes"])?,"written_bytes":difference(&host["written_bytes"],&prior["written_bytes"])?,"completed":n,"operations":components,"request_ms":continuous.then_some(ms),"mean_request_ms":(continuous && n>0).then(||ms as f64/n as f64),"weighted_queue_ms":difference(&host["weighted_queue_ms"],&prior["weighted_queue_ms"])?,"io_psi_us":[difference(&host["io_psi_us"][0],&prior["io_psi_us"][0])?,difference(&host["io_psi_us"][1],&prior["io_psi_us"][1])?]},"stages":stages}),
	)
}

#[cfg(test)]
mod tests {
	#[test]
	fn sampled_shmem_accepts_the_limit_and_reports_the_first_byte_over() {
		let limit = 44_u64 << 30;
		super::check_writeback_shmem(limit).unwrap();
		let error = super::check_writeback_shmem(limit + 1).unwrap_err();
		assert!(
			error
				.to_string()
				.contains("observed=47244640257 limit=47244640256")
		);
	}

	use super::*;
	use std::ffi::OsString;

	#[test]
	fn process_io_distinguishes_exiting_from_live_denials() {
		use std::io::Error;
		let denied = || anyhow::Error::from(Error::from_raw_os_error(libc::EACCES));
		let stat = |state, flags| {
			Ok(format!("42 (worker ) name) {state} 1 2 3 4 5 {flags} 0").into_bytes())
		};
		classify_io_error(denied(), stat('R', 0x40004c)).unwrap();
		classify_io_error(denied(), stat('Z', 0)).unwrap();
		classify_io_error(denied(), Err(Error::from_raw_os_error(libc::ENOENT))).unwrap();
		classify_io_error(denied(), Err(Error::from_raw_os_error(libc::ESRCH))).unwrap();
		for state in ['R', 'S'] {
			let err = classify_io_error(denied(), stat(state, 0x400048)).unwrap_err();
			assert!(format!("{err:#}").contains("os error 13"));
		}
		assert!(classify_io_error(denied(), Ok(b"42 (incomplete) R".to_vec())).is_err());
		assert!(classify_io_error(denied(), Err(Error::from_raw_os_error(libc::EACCES))).is_err());
		assert!(
			classify_io_error(Error::from_raw_os_error(libc::EIO).into(), stat('R', 4)).is_err()
		);
		sample_process(Path::new("/proc/self"), &mut Bytes::default()).unwrap();
	}

	#[test]
	fn idle_device_and_missing_counters_are_distinct() {
		assert_eq!(device_io("", "1:1").unwrap(), Bytes::default());
		assert!(device_io("1:1 rbytes=3", "1:1").is_err());
		let dir = std::env::temp_dir().join(crate::receipt::invocation_id());
		fs::create_dir(&dir).unwrap();
		let mut stage = Stage {
			path: dir.clone(),
			fixture: dir.join("absent"),
			reaped: Bytes::default(),
			last_fixture: None,
			retired_fixture: GroupCounters::default(),
		};
		assert!(stage.sample(Some("1:1")).is_err());
		for name in ["cpu.pressure", "io.pressure"] {
			fs::write(dir.join(name), "some total=0\nfull total=0\n").unwrap();
		}
		assert!(stage.sample(Some("1:1")).is_err());
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn delayed_counter_read_allows_another_stage_to_retire() -> Result<()> {
		use std::io::Write;
		let root = std::env::temp_dir().join(crate::receipt::invocation_id());
		fs::create_dir(&root)?;
		let fifo = root.join("cpu.pressure");
		ensure!(
			std::process::Command::new("mkfifo")
				.arg(&fifo)
				.status()?
				.success()
		);
		let stage = |path: PathBuf| {
			Arc::new(Mutex::new(Stage {
				fixture: path.join("absent"),
				path,
				reaped: Bytes::default(),
				last_fixture: None,
				retired_fixture: GroupCounters::default(),
			}))
		};
		let registry = Arc::new(Mutex::new(Registry {
			root: root.clone(),
			device: None,
			stages: BTreeMap::from([
				("a".into(), stage(root.clone())),
				("b".into(), stage(root.join("b"))),
			]),
		}));
		let shared = registry.clone();
		let reader = thread::spawn(move || sample_stages(&shared, None));
		let mut writer = fs::OpenOptions::new().write(true).open(fifo)?;
		let (tx, rx) = mpsc::channel();
		let retire = thread::spawn(move || {
			tx.send(
				Membership {
					registry,
					name: "b".into(),
				}
				.retire(Some([1, 2])),
			)
		});
		let concurrent = rx.recv_timeout(Duration::from_secs(2));
		writer.write_all(b"some total=0\nfull total=0\n")?;
		drop(writer);
		assert!(reader.join().unwrap().is_err());
		retire.join().unwrap().unwrap();
		concurrent??;
		fs::remove_dir_all(root)?;
		Ok(())
	}

	#[test]
	fn fixture_retired_mid_sample_keeps_last_complete_counters() -> Result<()> {
		use std::io::Write;
		let path = std::env::temp_dir().join(crate::receipt::invocation_id());
		let fixture = path.join("fixture");
		fs::create_dir_all(&fixture)?;
		let mut stage = Stage {
			path: path.clone(),
			fixture: fixture.clone(),
			reaped: Bytes::default(),
			last_fixture: None,
			retired_fixture: GroupCounters::default(),
		};
		for group in [&path, &fixture] {
			for file in ["cpu.pressure", "io.pressure"] {
				fs::write(group.join(file), "some total=3\nfull total=1\n")?;
			}
			fs::write(group.join("io.stat"), "1:1 rbytes=0 wbytes=1024\n")?;
		}
		let first = stage.sample(Some("1:1"))?;
		assert_eq!(first["bytes"]["written"], 2048);
		assert_eq!(first["includes_fixture_slice"], true);

		fs::remove_file(fixture.join("io.stat"))?;
		assert!(stage.sample(Some("1:1")).is_err());
		let fifo = fixture.join("cpu.pressure");
		fs::remove_file(&fifo)?;
		assert!(
			std::process::Command::new("mkfifo")
				.arg(&fifo)
				.status()?
				.success()
		);
		// Opening the writer waits for the sampler's read. Retire the slice
		// before letting the sampler advance to io.pressure.
		let retirement = thread::spawn(move || -> std::io::Result<()> {
			let mut writer = fs::OpenOptions::new().write(true).open(fifo)?;
			fs::remove_dir_all(fixture)?;
			writer.write_all(b"some total=9\nfull total=8\n")
		});
		let retired = stage.sample(Some("1:1"))?;
		retirement.join().unwrap()?;
		assert_eq!(retired["includes_fixture_slice"], false);
		assert_eq!(retired["cpu_psi_us"], first["cpu_psi_us"]);
		assert_eq!(retired["bytes"], first["bytes"]);
		assert_eq!(stage.sample(Some("1:1"))?, retired);
		fs::remove_dir_all(path)?;
		assert!(stage.sample(Some("1:1")).is_err());
		Ok(())
	}

	#[test]
	#[ignore = "requires its own delegated service, real block filesystem and built guardian"]
	fn attributed_fsynced_writers() -> Result<()> {
		let out = PathBuf::from(
			std::env::var_os("RNX_STORAGE_CONTROL_OUT").context("missing control directory")?,
		);
		let guardian = PathBuf::from(
			std::env::var_os("RNX_STORAGE_CONTROL_GUARDIAN").context("missing control guardian")?,
		);
		let groups = out.join("groups");
		fs::create_dir(&groups)?;
		let original_unit = crate::guardian::own_unit()?;
		let session = Session::start(&out, &out, &original_unit)?;
		assert_eq!(crate::guardian::own_unit()?, original_unit);
		assert!(memory_events().is_some());
		session.stage("writer")?;
		session.stage("idle")?;
		let slice = fixture_slice("writer").unwrap();
		let env: Vec<(OsString, OsString)> = [
			("PATH", "/usr/bin:/bin".into()),
			("RNX_FINAL_STORAGE_STAGE", "writer".into()),
			(
				"XDG_RUNTIME_DIR",
				std::env::var_os("XDG_RUNTIME_DIR").context("missing runtime dir")?,
			),
		]
		.map(|(k, v)| (k.into(), v))
		.into();
		let script = r#"set -eu
dd if=/dev/zero of=regular.data bs=1M count=4 conv=fsync status=none
systemctl --user start "$1"
systemd-run --user --scope --collect --quiet --slice="$1" /usr/bin/dd if=/dev/zero of=fixture.data bs=1M count=8 conv=fsync status=none
"#;
		let command = ["/bin/sh", "-c", script, "sh", &slice].map(str::to_owned);
		let log = fs::File::create(out.join("control.log"))?;
		let child = crate::guardian::spawn(
			&guardian,
			&groups,
			&command,
			&out,
			&env,
			log.try_clone()?,
			log,
		)?;
		let result = child.wait(Some(Duration::from_secs(60)))?;
		let runtime = session.latest.parent().unwrap().to_owned();
		let logs = [
			"STORAGE-contract-iter_adapters-fresh-STORAGE-bounded-121.jsonl",
			"STORAGE-bounded-122.jsonl",
			"STORAGE-scheduling-123.jsonl",
		];
		let payload = b"{\"awaited\":\"fixture\"}\n";
		for name in logs {
			fs::write(runtime.join(name), payload)?;
		}
		session.finish()?;
		assert_eq!(crate::guardian::own_unit()?, original_unit);
		ensure!(
			result.status == 0 && result.drain_complete,
			"fixture failed"
		);
		let receipt: Value = serde_json::from_slice(&fs::read(out.join("STORAGE.json"))?)?;
		for name in logs {
			let path = out.join(name);
			assert_eq!(
				fs::read(&path).with_context(|| format!("missing {name}"))?,
				payload
			);
			assert_eq!(
				receipt["wait_receipts"][name],
				crate::receipt::digest(&path)?
			);
		}
		assert!(!runtime.try_exists()?);
		let rows = receipt["samples"].as_array().unwrap();
		let last = &rows.last().unwrap()["stages"];
		assert_eq!(last["idle"]["bytes"]["written"], 0);
		let bytes = last["writer"]["bytes"]["written"].as_u64().unwrap();
		// 12 MiB of payload, with less than 2 MiB for metadata and the
		// supervisor. Counting either short-lived writer twice fails.
		assert!(
			(12 * 1024 * 1024..14 * 1024 * 1024).contains(&bytes),
			"{last}"
		);
		assert_eq!(last["writer"]["includes_fixture_slice"], true);
		Ok(())
	}
}
