//! Cumulative Linux counters. Device numbers always refer to one physical disk.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
	fs,
	os::unix::fs::MetadataExt,
	path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct Bytes {
	pub read: u64,
	pub written: u64,
}

impl Bytes {
	pub fn add(&mut self, other: Bytes) {
		self.read += other.read;
		self.written += other.written;
	}
}

pub(super) fn device_io(stat: &str, device: &str) -> Result<Bytes> {
	for line in stat.lines() {
		let mut fields = line.split_whitespace();
		if fields.next() == Some(device) {
			let field = |name: &str| -> Result<u64> {
				Ok(fields
					.clone()
					.find_map(|f| f.strip_prefix(name))
					.context("missing device counter")?
					.parse()?)
			};
			return Ok(Bytes {
				read: field("rbytes=")?,
				written: field("wbytes=")?,
			});
		}
	}
	Ok(Bytes::default())
}

pub(super) fn process_io(path: &Path) -> Result<Bytes> {
	let stat = fs::read_to_string(path)?;
	let field = |key: &str| -> Result<u64> {
		Ok(stat
			.lines()
			.find_map(|l| l.strip_prefix(key))
			.context("missing process I/O counter")?
			.trim()
			.parse()?)
	};
	Ok(Bytes {
		read: field("read_bytes:")?,
		written: field("write_bytes:")?,
	})
}

pub(super) fn pressure(path: &Path) -> Result<[u64; 2]> {
	let stat = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
	let total = |kind: &str| -> Result<u64> {
		let line = stat
			.lines()
			.find(|l| l.starts_with(kind))
			.context("missing PSI row")?;
		Ok(line
			.split_whitespace()
			.find_map(|f| f.strip_prefix("total="))
			.context("missing PSI total")?
			.parse()?)
	};
	Ok([total("some ")?, total("full ")?])
}

pub(super) struct Drive {
	pub number: String,
	path: PathBuf,
}

impl Drive {
	pub fn for_path(path: &Path) -> Result<Self> {
		let dev = fs::metadata(path)?.dev();
		let mut disk = fs::canonicalize(format!(
			"/sys/dev/block/{}:{}",
			libc::major(dev),
			libc::minor(dev)
		))?;
		loop {
			if disk.join("partition").exists() {
				disk.pop();
				continue;
			}
			let slaves: Vec<_> =
				fs::read_dir(disk.join("slaves"))?.collect::<std::io::Result<_>>()?;
			ensure!(slaves.len() <= 1, "build filesystem spans multiple devices");
			let Some(slave) = slaves.first() else { break };
			disk = fs::canonicalize(slave.path())?;
		}
		Ok(Self {
			number: fs::read_to_string(disk.join("dev"))?.trim().to_owned(),
			path: disk,
		})
	}

	pub fn sample(&self) -> Result<Value> {
		let stat = fs::read_to_string(self.path.join("stat"))?;
		let v: Vec<u64> = stat
			.split_whitespace()
			.map(str::parse)
			.collect::<Result<_, _>>()?;
		ensure!(v.len() >= 11, "incomplete disk counters");
		let mem = fs::read_to_string("/proc/meminfo")?;
		let memory = |key: &str| -> Result<u64> {
			Ok(mem
				.lines()
				.find_map(|l| l.strip_prefix(key))
				.and_then(|v| v.split_whitespace().next())
				.context("missing memory field")?
				.parse::<u64>()?
				* 1024)
		};
		let mut operations = serde_json::Map::new();
		for (name, count, ms) in [
			("read", 0, 3),
			("write", 4, 7),
			("discard", 11, 14),
			("flush", 15, 16),
		] {
			if let Some(time) = v.get(ms) {
				operations.insert(name.into(), json!({"completed":v[count],"ms":time}));
			}
		}
		let discards = v.get(11).copied().unwrap_or(0);
		let flushes = v.get(15).copied().unwrap_or(0);
		Ok(json!({
			"operations": operations,
			"read_bytes": v[2] * 512,
			"written_bytes": v[6] * 512,
			"completed": v[0] + v[4] + discards + flushes,
			"request_ms": v[3] + v[7] + v.get(14).unwrap_or(&0) + v.get(16).unwrap_or(&0),
			"in_flight": v[8],
			"weighted_queue_ms": v[10],
			"dirty_bytes": memory("Dirty:")?,
			"writeback_bytes": memory("Writeback:")?,
			"io_psi_us": pressure(Path::new("/proc/pressure/io"))?,
		}))
	}
}

pub(super) fn component_changes(
	now: &Value,
	prior: &Value,
) -> Result<serde_json::Map<String, Value>> {
	let mut changes = serde_json::Map::new();
	for (name, current) in now["operations"]
		.as_object()
		.context("missing disk operations")?
	{
		let before = &prior["operations"][name];
		let delta = |key: &str| -> Result<Option<u64>> {
			Ok(current[key]
				.as_u64()
				.context("missing disk counter")?
				.checked_sub(
					before[key]
						.as_u64()
						.context("missing previous disk counter")?,
				))
		};
		let completed = delta("completed")?;
		let ms = delta("ms")?;
		// The underlying millisecond counters can wrap or jump by billions.
		let discontinuity = completed.is_none() || ms.is_none_or(|n| n >= 1 << 31);
		changes.insert(name.clone(),json!({"previous":before,"current":current,"discontinuity":discontinuity,"completed":completed,"ms":ms.filter(|_| !discontinuity)}));
	}
	Ok(changes)
}

pub(super) fn memory_sample(group: &Path) -> Result<Value> {
	let stat = fs::read_to_string(group.join("memory.stat"))?;
	let mut row = json!({});
	for key in [
		"anon",
		"shmem",
		"file",
		"kernel",
		"file_dirty",
		"file_writeback",
	] {
		let counter = stat
			.lines()
			.find_map(|line| line.split_once(' ').filter(|(k, _)| *k == key))
			.context("missing memory component")?
			.1
			.parse::<u64>()?;
		row[key] = json!(counter);
	}
	for key in ["memory.current", "memory.peak", "memory.swap.current"] {
		row[key] = json!(fs::read_to_string(group.join(key))?.trim().parse::<u64>()?);
	}
	row["memory.events"] =
		json!(job_budget::memory::memory_events_at(group).context("missing common memory.events")?);
	Ok(row)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn latency_refuses_a_wrapped_or_jumping_component_even_when_the_sum_is_positive() -> Result<()>
	{
		let before = json!({"operations":{"read":{"completed":50,"ms":80},"write":{"completed":30,"ms":200}}});
		let now = json!({"operations":{"read":{"completed":51,"ms":3270000000_u64},"write":{"completed":31,"ms":100}}});
		let changes = component_changes(&now, &before)?;
		assert_eq!(changes["read"]["discontinuity"], true);
		assert_eq!(changes["write"]["discontinuity"], true);
		assert!(changes["read"]["ms"].is_null());
		assert_eq!(changes["write"]["previous"]["ms"], 200);
		let same = component_changes(&before, &before)?;
		assert_eq!(same["read"]["ms"], 0);
		assert_eq!(same["read"]["discontinuity"], false);
		Ok(())
	}
}
