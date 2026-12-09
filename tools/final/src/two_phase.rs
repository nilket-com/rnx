//! ADR 0409 two-phase test stage execution:
//! - Decision 1: 13 `cargo test` stages build with `--no-run` at weight 1, bind
//!   immutable executables and runtime closure via ADR 0407's `rune_suite`
//!   machinery, return their 1 build token, and queue their run holding 0 tokens.
//!   The 4 stages omitting a target selector check `--doc -- --list` before any
//!   direct test launches: empty doc inventory runs trailing `cargo test --doc`
//!   at weight 1 after the direct run returns its width (keeping the build lane);
//!   nonempty doc inventory takes the original single-Cargo command at full width
//!   as a named fallback so the logical stage executes once.
//! - Decision 2: Phase admission belongs to `controller.rs`. One stage deadline
//!   spans all phases; cancellation in any phase reaps children and cleans up
//!   bound copies.
//! - Decision 3: Early lane release after build only when the bound closure no
//!   longer depends on later writes to that lane (6 early-release stages vs 3
//!   keep-lane for compile-time `CARGO_BIN_EXE_*` and 4 keep-lane through `--doc`).
//! - Decision 6: Per-stage build/bind/run/doc/fallback intervals with held
//!   weights, excess reservation vs 0408 FINAL-v1 baseline, root `target/debug`
//!   occupancy and blocker-partitioned idle gaps, and last required stage.

use crate::build_targets;
use crate::catalogue;
use crate::child::{self, Done, Stopper, discovered, executed, value_error};
use crate::failure::Environment;
use crate::guardian;
use crate::pyjson;
use crate::receipt::{atomic_json, digest, invocation_id, sync_directory};
use crate::rune_suite::{
	self, BoundTest, PackageMetadata, ParsedTestCommand, RunnerPolicy, ToolchainRuntimeInfo,
};
use crate::schedule::{
	ExcessReservationSummary, IdleGapBreakdown, PhaseInterval, RootLaneSummary, RunInterval,
	ScheduleMetrics, StageTrace, TwoPhaseTrace,
};
use crate::scheduler::{self, ALONE, Resources};
use crate::stage;
use anyhow::{Context as _, Result, bail, ensure};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Step 1 baseline (0408 FINAL-v1) compile-only excess reservation
/// `(wt - 1) * comp_dur` across the 13 two-phase stages
/// (`1,760.8 s * 3 = 5,282.3 token-s`).
pub const BASELINE_0408_TWO_PHASE_EXCESS_TOKEN_SECONDS: f64 = 5282.3;
/// Step 1 baseline (0408 FINAL-v1) whole-stage reservation upper bound
/// `3 * (ended - started)` across the 5 remaining single-phase `weight = 4`
/// stages (`root-tests` 502.16, `polars-suite` 611.28, `final-controls` 541.86,
/// `engine-image-controls` 348.65, `controller-controls` 26.23 = `2,030.2`).
pub const BASELINE_0408_SINGLE_PHASE_WHOLE_STAGE_BOUND_TOKEN_SECONDS: f64 = 2030.2;
/// Step 1 baseline (0408 FINAL-v1) compile-only excess reservation across all
/// 18 non-`rune-suite` `weight = 4` stages (compile-only reference; never
/// compared against whole-stage bounds).
pub const BASELINE_0408_ALL_NON_RUNE_SUITE_EXCESS_TOKEN_SECONDS: f64 = 7980.8;
/// Step 1 baseline (0408 FINAL-v1) root `target/debug` writer occupancy.
pub const BASELINE_0408_ROOT_LANE_OCCUPANCY_SECONDS: f64 = 2490.1;
/// Step 1 baseline (0408 FINAL-v1) root `target/debug` span.
pub const BASELINE_0408_ROOT_LANE_SPAN_SECONDS: f64 = 2886.4;
/// Step 1 baseline (0408 FINAL-v1) root `target/debug` token-blocked idle gap.
pub const BASELINE_0408_ROOT_LANE_TOKEN_GAP_SECONDS: f64 = 394.2;

const CRATES_IO_REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// One committed, audited dependency whose build script emits a native link
/// search directory inside its own `OUT_DIR` solely for compile-time static
/// archives (ADR 0409 Decision 1 as amended in `65d39bd7`). Applies ONLY to
/// the 13 split two-phase stages; `rune-suite` and all other stages keep
/// ADR 0407's unconditional fallback rule.
///
/// Bound to exact `(name, version, source, checksum)` from `Cargo.lock` so a
/// path- or git-patched dependency with the same name and version never matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuditedStaticBuildScript {
	pub name: &'static str,
	pub version: &'static str,
	pub source: &'static str,
	pub checksum: &'static str,
	pub behavior: &'static str,
}

/// Committed, audited list of static-only native build-script dependencies
/// across the 13 two-phase stages' lockfiles, bound by exact
/// `(name, version, source, checksum)`.
pub const AUDITED_STATIC_BUILD_SCRIPTS: &[AuditedStaticBuildScript] = &[
	AuditedStaticBuildScript {
		name: "alloca",
		version: "0.4.0",
		source: CRATES_IO_REGISTRY,
		checksum: "e5a7d05ea6aea7e9e64d25b9156ba2fee3fdd659e34e41063cd2fc7cd020d7f4",
		behavior: "cc::Build compiles alloca.c into static archive libcalloca.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "blake3",
		version: "1.8.7",
		source: CRATES_IO_REGISTRY,
		checksum: "6d9e454fc11f76977dc803893aff6304ed33d6a26efae8696573bea74baa27ae",
		behavior: "cc::Build compiles SIMD C/asm sources into static archives libblake3_*.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "esaxx-rs",
		version: "0.1.10",
		source: CRATES_IO_REGISTRY,
		checksum: "d817e038c30374a4bcb22f94d0a8a0e216958d4c3dcde369b1439fec4bdda6e6",
		behavior: "cc::Build compiles bundled C++ suffix-array sources into static archive libesaxx.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "lz4-sys",
		version: "1.11.1+lz4-1.10.0",
		source: CRATES_IO_REGISTRY,
		checksum: "6bd8c0d6c6ed0cd30b3652886bb8711dc4bb01d637a68105a3d5158039b418e6",
		behavior: "cc::Build compiles bundled liblz4 C sources into static archive liblz4.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "onig_sys",
		version: "69.9.3",
		source: CRATES_IO_REGISTRY,
		checksum: "1e68317604e77e53b85896388e1a803c1d21b74c899ec9e5e1112db90735edd7",
		behavior: "cc::Build compiles bundled Oniguruma C sources into static archive libonig.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "psm",
		version: "0.1.24",
		source: CRATES_IO_REGISTRY,
		checksum: "200b9ff220857e53e184257720a14553b2f4aa02577d2ed9842d45d4b9654810",
		behavior: "cc::Build compiles stack-manipulation asm into static archive libpsm_s.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "psm",
		version: "0.1.32",
		source: CRATES_IO_REGISTRY,
		checksum: "4dcd034599e63b970727f70d79e02d62390a4a84f7c6b827c27c46d5ac3fa622",
		behavior: "cc::Build compiles stack-manipulation asm into static archive libpsm_s.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "ring",
		version: "0.17.14",
		source: CRATES_IO_REGISTRY,
		checksum: "a4689e6c2294d81e88dc6261c768b63bc4fcdb852be6d1352498b114f61383b7",
		behavior: "cc::Build compiles bundled C/asm crypto primitives into static archives libring_core_0_17_14_*.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "signal-hook",
		version: "0.4.4",
		source: CRATES_IO_REGISTRY,
		checksum: "b2a0c28ca5908dbdbcd52e6fdaa00358ab88637f8ab33e1f188dd510eb44b53d",
		behavior: "cc::Build compiles src/low_level/extract.c into static archive libextract.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "zstd-sys",
		version: "2.1.0+zstd.1.5.7",
		source: CRATES_IO_REGISTRY,
		checksum: "0ef0a8027ec3ee71300ab3bcbcd0393f434aa72b91ca6d635a39941deae8eea0",
		behavior: "cc::Build compiles bundled libzstd C sources into static archive libzstd.a in OUT_DIR",
	},
	AuditedStaticBuildScript {
		name: "zstd-sys",
		version: "2.1.1+zstd.1.5.7",
		source: CRATES_IO_REGISTRY,
		checksum: "aeec9eaf2dffbbd09201e23bd0ffcbaa33bb8e9266a10734fd7ed90a85eca078",
		behavior: "cc::Build compiles bundled libzstd C sources into static archive libzstd.a in OUT_DIR",
	},
];

fn strip_link_search_kind(raw: &str) -> &str {
	raw.strip_prefix("native=")
		.or_else(|| raw.strip_prefix("all="))
		.or_else(|| raw.strip_prefix("dependency="))
		.or_else(|| raw.strip_prefix("crate="))
		.or_else(|| raw.strip_prefix("framework="))
		.unwrap_or(raw)
}

fn is_strict_relocatable_elf(bytes: &[u8]) -> bool {
	if bytes.len() < 52 || !bytes.starts_with(b"\x7fELF") {
		return false;
	}
	let class = bytes[4];
	let data = bytes[5];
	let read_u16 = |off: usize| -> Option<u16> {
		let pair: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
		match data {
			1 => Some(u16::from_le_bytes(pair)),
			2 => Some(u16::from_be_bytes(pair)),
			_ => None,
		}
	};
	let Some(e_type) = read_u16(16) else {
		return false;
	};
	// ET_REL == 1 only; ET_EXEC (2), ET_DYN (3), ET_CORE (4), etc. are rejected.
	if e_type != 1 {
		return false;
	}
	let (min_len, phnum_off, shnum_off) = match class {
		1 => (52, 44, 48), // ELF32
		2 => (64, 56, 60), // ELF64
		_ => return false,
	};
	if bytes.len() < min_len {
		return false;
	}
	let Some(e_phnum) = read_u16(phnum_off) else {
		return false;
	};
	let Some(e_shnum) = read_u16(shnum_off) else {
		return false;
	};
	// Relocatable compile objects have zero program headers (`e_phnum == 0`)
	// and at least one section header (`e_shnum > 0`).
	e_phnum == 0 && e_shnum > 0
}

fn has_loadable_magic(bytes: &[u8]) -> bool {
	if bytes.starts_with(b"\x7fELF") {
		return true;
	}
	// Mach-O (32/64 LE/BE) and fat Mach-O.
	if bytes.len() >= 4 {
		let m = &bytes[..4];
		if matches!(
			m,
			[0xfe, 0xed, 0xfa, 0xce]
				| [0xfe, 0xed, 0xfa, 0xcf]
				| [0xce, 0xfa, 0xed, 0xfe]
				| [0xcf, 0xfa, 0xed, 0xfe]
				| [0xca, 0xfe, 0xba, 0xbe]
		) {
			return true;
		}
	}
	// PE / COFF DLL (`MZ`).
	bytes.starts_with(b"MZ")
}

fn is_clean_ar_archive(bytes: &[u8]) -> bool {
	if bytes.starts_with(b"!<thin>\n") {
		// Thin archives reference external paths that could point anywhere; fail closed.
		return false;
	}
	if !bytes.starts_with(b"!<arch>\n") {
		return false;
	}
	let mut pos = 8usize;
	while pos < bytes.len() {
		if pos + 60 > bytes.len() {
			return false;
		}
		let hdr = &bytes[pos..pos + 60];
		if &hdr[58..60] != b"`\n" {
			return false;
		}
		let Ok(size_str) = std::str::from_utf8(&hdr[48..58]) else {
			return false;
		};
		let Ok(size) = size_str.trim().parse::<usize>() else {
			return false;
		};
		let data_start = pos + 60;
		let Some(data_end) = data_start.checked_add(size) else {
			return false;
		};
		if data_end > bytes.len() {
			return false;
		}
		let member = &bytes[data_start..data_end];
		if member.starts_with(b"\x7fELF") && !is_strict_relocatable_elf(member) {
			return false;
		}
		if !member.starts_with(b"\x7fELF") && has_loadable_magic(member) {
			return false;
		}
		pos = data_end + (size % 2);
	}
	true
}

fn looks_like_linker_script(text: &str) -> bool {
	text.contains("GROUP(")
		|| text.contains("GROUP (")
		|| text.contains("INPUT(")
		|| text.contains("INPUT (")
		|| text.contains("OUTPUT_FORMAT(")
		|| text.contains("SEARCH_DIR(")
}

/// Recursively inspect every entry inside an audited build-script search
/// directory by content (never trusting filenames alone). Fails closed on any
/// loadable object (ELF `ET_DYN`/`ET_EXEC`, Mach-O, PE, under any name or in
/// any subdirectory), any ambiguous binary file, any symlink or special file,
/// any linker script, or any I/O error.
pub fn verify_static_only_dir_contents(dir: &Path) -> std::result::Result<(), String> {
	let meta = fs::symlink_metadata(dir)
		.map_err(|e| format!("cannot stat search directory {}: {e}", dir.display()))?;
	if !meta.file_type().is_dir() {
		return Err(format!(
			"search path {} is not a real directory",
			dir.display()
		));
	}
	let mut stack = vec![dir.to_path_buf()];
	while let Some(cur) = stack.pop() {
		let entries = fs::read_dir(&cur)
			.map_err(|e| format!("cannot read search directory {}: {e}", cur.display()))?;
		for entry in entries {
			let entry = entry.map_err(|e| format!("cannot read directory entry: {e}"))?;
			let path = entry.path();
			let md = fs::symlink_metadata(&path)
				.map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
			let ft = md.file_type();
			if ft.is_symlink() {
				return Err(format!(
					"ambiguous symlink inside native search directory: {}",
					path.display()
				));
			}
			if ft.is_dir() {
				stack.push(path);
				continue;
			}
			if !ft.is_file() {
				return Err(format!(
					"non-regular file inside native search directory: {}",
					path.display()
				));
			}
			let fname = entry.file_name().to_string_lossy().into_owned();
			if fname.ends_with(".so")
				|| fname.contains(".so.")
				|| fname.ends_with(".dylib")
				|| fname.ends_with(".dll")
			{
				return Err(format!(
					"shared-library filename inside native search directory: {}",
					path.display()
				));
			}
			let bytes =
				fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
			if bytes.starts_with(b"\x7fELF") {
				// Judge strictly by ELF content, not filename: reject every loadable
				// or non-relocatable ELF (`ET_DYN`, `ET_EXEC`, `ET_CORE`, `e_phnum != 0`,
				// truncated headers) under any name or subdirectory. Only strict
				// relocatable compile objects (`ET_REL`, `e_phnum == 0`, `e_shnum > 0`,
				// such as `cc`'s `*.o` and `flag_check` probe objects) are non-loadable.
				if !is_strict_relocatable_elf(&bytes) {
					return Err(format!(
						"loadable or ambiguous ELF object inside native search directory: {}",
						path.display()
					));
				}
				continue;
			}
			if has_loadable_magic(&bytes) {
				return Err(format!(
					"loadable binary inside native search directory: {}",
					path.display()
				));
			}
			if bytes.starts_with(b"!<arch>\n") || bytes.starts_with(b"!<thin>\n") {
				if !fname.ends_with(".a") || !is_clean_ar_archive(&bytes) {
					return Err(format!(
						"ambiguous archive inside native search directory: {}",
						path.display()
					));
				}
				continue;
			}
			// Otherwise only plain UTF-8 text (depfiles, headers, logs) without
			// NUL bytes or GNU ld script directives is permitted.
			if bytes.contains(&0) {
				return Err(format!(
					"ambiguous binary file inside native search directory: {}",
					path.display()
				));
			}
			let Ok(text) = std::str::from_utf8(&bytes) else {
				return Err(format!(
					"ambiguous non-UTF-8 file inside native search directory: {}",
					path.display()
				));
			};
			if looks_like_linker_script(text) {
				return Err(format!(
					"linker script inside native search directory: {}",
					path.display()
				));
			}
		}
	}
	Ok(())
}

/// Locate the workspace `Cargo.lock` enclosing `manifest_abs` (bounded by `root`).
pub fn find_lockfile(manifest_abs: &Path, root: &Path) -> Option<PathBuf> {
	let canon_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
	let mut dir = manifest_abs.parent()?;
	loop {
		let candidate = dir.join("Cargo.lock");
		if candidate.is_file() {
			return Some(candidate);
		}
		let canon_dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
		if canon_dir == canon_root {
			break;
		}
		dir = dir.parent()?;
	}
	let root_lock = canon_root.join("Cargo.lock");
	root_lock.is_file().then_some(root_lock)
}

#[derive(Clone, Debug)]
struct LockPackage {
	name: String,
	version: String,
	source: Option<String>,
	checksum: Option<String>,
}

fn load_lockfile_packages(lockfile: &Path) -> std::result::Result<Vec<LockPackage>, String> {
	let text = fs::read_to_string(lockfile)
		.map_err(|e| format!("cannot read Cargo.lock {}: {e}", lockfile.display()))?;
	let doc: toml::Value = toml::from_str(&text)
		.map_err(|e| format!("cannot parse Cargo.lock {}: {e}", lockfile.display()))?;
	let pkgs = doc
		.get("package")
		.and_then(toml::Value::as_array)
		.ok_or_else(|| {
			format!(
				"Cargo.lock {} missing [[package]] array",
				lockfile.display()
			)
		})?;
	let mut out = Vec::with_capacity(pkgs.len());
	for pkg in pkgs {
		let Some(name) = pkg.get("name").and_then(toml::Value::as_str) else {
			continue;
		};
		let Some(version) = pkg.get("version").and_then(toml::Value::as_str) else {
			continue;
		};
		out.push(LockPackage {
			name: name.to_owned(),
			version: version.to_owned(),
			source: pkg
				.get("source")
				.and_then(toml::Value::as_str)
				.map(str::to_owned),
			checksum: pkg
				.get("checksum")
				.and_then(toml::Value::as_str)
				.map(str::to_owned),
		});
	}
	Ok(out)
}

fn normalize_absolute_path(path: &Path) -> PathBuf {
	use std::path::Component;
	let mut out = PathBuf::new();
	for comp in path.components() {
		match comp {
			Component::Prefix(p) => out.push(p.as_os_str()),
			Component::RootDir => out.push(comp.as_os_str()),
			Component::CurDir => {}
			Component::ParentDir => {
				out.pop();
			}
			Component::Normal(c) => out.push(c),
		}
	}
	out
}

/// Expand `$ORIGIN` / `${ORIGIN}` in an ELF `RPATH`/`RUNPATH` entry against the
/// executable's canonical directory. Fails closed on empty components (glibc
/// treats empty RPATH/RUNPATH slots as cwd `.`), any other dynamic string token
/// (`$LIB`, `$PLATFORM`, unexpanded `$`), or any bare cwd-relative path.
fn expand_rpath_entry(raw: &str, exe_dir: &Path) -> std::result::Result<PathBuf, String> {
	if raw.is_empty() {
		return Err("empty (cwd-relative) RPATH/RUNPATH component".to_owned());
	}
	let abs_exe_dir = fs::canonicalize(exe_dir).unwrap_or_else(|_| exe_dir.to_path_buf());
	if !abs_exe_dir.is_absolute() {
		return Err(format!(
			"cannot expand RPATH/RUNPATH against non-absolute executable directory {}",
			exe_dir.display()
		));
	}
	let origin = abs_exe_dir.to_string_lossy();
	let mut expanded = raw.replace("${ORIGIN}", &origin);
	let mut out = String::with_capacity(expanded.len());
	let bytes = expanded.as_bytes();
	let mut i = 0;
	while i < bytes.len() {
		if expanded[i..].starts_with("$ORIGIN") {
			let after = i + "$ORIGIN".len();
			let boundary = after == bytes.len() || bytes[after] == b'/' || bytes[after] == b':';
			if boundary {
				out.push_str(&origin);
				i = after;
				continue;
			}
		}
		let ch = expanded[i..].chars().next().unwrap();
		out.push(ch);
		i += ch.len_utf8();
	}
	expanded = out;
	if expanded.contains('$') {
		return Err(format!(
			"unexpanded dynamic string token in RPATH/RUNPATH entry: {raw}"
		));
	}
	let p = PathBuf::from(&expanded);
	if !p.is_absolute() {
		return Err(format!(
			"cwd-relative RPATH/RUNPATH entry is not permitted: {raw}"
		));
	}
	if let Ok(real) = fs::canonicalize(&p) {
		return Ok(real);
	}
	let normalized = normalize_absolute_path(&p);
	Ok(fs::canonicalize(&normalized).unwrap_or_else(|_| child::lexical_resolve(&normalized)))
}

fn check_readelf_output(
	exe: &Path,
	dyn_out: &str,
	excluded_dirs: &[PathBuf],
) -> std::result::Result<(), String> {
	if dyn_out.trim().is_empty() {
		return Err(format!(
			"empty readelf transcript for executable {}",
			exe.display()
		));
	}
	let exe_dir = exe
		.parent()
		.ok_or_else(|| format!("executable {} has no parent directory", exe.display()))?;
	for line in dyn_out.lines() {
		if (line.contains("(RPATH)") || line.contains("(RUNPATH)"))
			&& let Some(start) = line.find('[')
			&& let Some(end) = line[start + 1..].find(']')
		{
			let rpaths = &line[start + 1..start + 1 + end];
			if rpaths.is_empty() {
				return Err(format!(
					"executable {} has empty (cwd-relative) RPATH/RUNPATH entry",
					exe.display()
				));
			}
			for entry in rpaths.split(':') {
				let p = expand_rpath_entry(entry, exe_dir).map_err(|reason| {
					format!(
						"executable {} has invalid RPATH/RUNPATH: {reason}",
						exe.display()
					)
				})?;
				if excluded_dirs.iter().any(|ex| p.starts_with(ex)) {
					return Err(format!(
						"executable {} has RPATH/RUNPATH resolving into audited build dir ({}): {entry}",
						exe.display(),
						p.display()
					));
				}
			}
		}
	}
	Ok(())
}

fn check_ldd_output(
	exe: &Path,
	code: i32,
	ldd_out: &str,
	excluded_dirs: &[PathBuf],
) -> std::result::Result<(), String> {
	if ldd_out.trim().is_empty() {
		return Err(format!(
			"empty ldd transcript for executable {}",
			exe.display()
		));
	}
	if code != 0
		&& !ldd_out.contains("statically linked")
		&& !ldd_out.contains("not a dynamic executable")
	{
		return Err(format!(
			"ldd exited {code} on {}: {}",
			exe.display(),
			ldd_out.trim()
		));
	}
	for line in ldd_out.lines() {
		if line.contains("=> not found") {
			return Err(format!(
				"bound runtime missing shared library for {}: {}",
				exe.display(),
				line.trim()
			));
		}
		if let Some((_, rhs)) = line.split_once("=>") {
			let path_str = rhs.split_whitespace().next().unwrap_or_default();
			if !path_str.is_empty() && path_str.starts_with('/') {
				let p = fs::canonicalize(path_str).unwrap_or_else(|_| PathBuf::from(path_str));
				if excluded_dirs.iter().any(|ex| p.starts_with(ex)) {
					return Err(format!(
						"bound runtime resolved {} inside audited build dir for {}",
						path_str,
						exe.display()
					));
				}
			}
		}
	}
	Ok(())
}

/// Collect every binary that can launch during a direct two-phase test run:
/// 1. the bound test executable copy (`bt.bound_exe`),
/// 2. every bound companion copy (`bt.bound_bins`, used by runtime `std::env::var("CARGO_BIN_EXE_*")`),
/// 3. every live Cargo companion path (`bt.original_bins`, baked into compile-time `env!("CARGO_BIN_EXE_*")`).
///
/// Fails closed if any bound companion lacks a live Cargo path or if any target is missing.
fn collect_loader_targets(bt: &BoundTest) -> std::result::Result<Vec<PathBuf>, String> {
	let mut targets: Vec<PathBuf> = vec![bt.bound_exe.clone()];
	for (name, (bound_path, _)) in &bt.bound_bins {
		targets.push(bound_path.clone());
		let Some((live_path, _)) = bt.original_bins.get(name) else {
			return Err(format!(
				"companion binary {name} missing live Cargo path for loader proof"
			));
		};
		targets.push(live_path.clone());
	}
	for (live_path, _) in bt.original_bins.values() {
		targets.push(live_path.clone());
	}
	for exe in &targets {
		if !exe.is_file() {
			return Err(format!(
				"loader proof target missing or not a file: {}",
				exe.display()
			));
		}
	}
	Ok(targets)
}

/// Outcome of the post-bind detached loader check: either `Ok(())`, a named
/// Cargo fallback reason, or a hard controller/deadline/cancellation error.
enum BoundLoaderResult {
	Ok,
	Fallback(String),
	Error(anyhow::Error),
}

/// Run `readelf -d -W` and `ldd` on every bound test executable, every bound
/// companion copy (`CARGO_BIN_EXE_*`), AND every live Cargo companion path
/// (for compile-time `env!("CARGO_BIN_EXE_*")` launches), using the exact
/// launch working directory (`bt.original.package_dir`) and bound runtime
/// environment (`LD_LIBRARY_PATH` pointing to `bound_deps_dir` + toolchain, NOT
/// live `profile_dir/deps`), inside the stage's guardian process group,
/// deadline, and cancellation `Stopper`.
#[allow(clippy::too_many_arguments)]
fn verify_bound_detached_runtime_guarded(
	state: &mut StageState,
	bound: &[BoundTest],
	excluded_dirs: &[PathBuf],
	build_env: &Environment,
	toolchain: &ToolchainRuntimeInfo,
	pkg_meta: &BTreeMap<PathBuf, PackageMetadata>,
	extra_env: &[(String, String)],
	stopper: &Stopper,
) -> BoundLoaderResult {
	use std::collections::BTreeSet;

	let mut checked: BTreeSet<(PathBuf, PathBuf, String)> = BTreeSet::new();
	let mut seq = 0usize;

	for bt in bound {
		let run_env = match rune_suite::test_runtime_environment(
			build_env,
			bt,
			toolchain,
			pkg_meta.get(&bt.original.manifest_path),
			extra_env,
		) {
			Ok(e) => e,
			Err(err) => return BoundLoaderResult::Error(err),
		};
		let ld_key = run_env.get("LD_LIBRARY_PATH").cloned().unwrap_or_default();
		let launch_cwd = &bt.original.package_dir;
		if !launch_cwd.is_dir() {
			return BoundLoaderResult::Fallback(format!(
				"test launch cwd does not exist for loader proof: {}",
				launch_cwd.display()
			));
		}
		let canon_cwd = fs::canonicalize(launch_cwd).unwrap_or_else(|_| launch_cwd.clone());

		let targets = match collect_loader_targets(bt) {
			Ok(t) => t,
			Err(reason) => return BoundLoaderResult::Fallback(reason),
		};

		for exe in targets {
			let canon_exe = fs::canonicalize(&exe).unwrap_or_else(|_| exe.clone());
			if !checked.insert((canon_exe, canon_cwd.clone(), ld_key.clone())) {
				continue;
			}
			seq += 1;

			// 1. `readelf -d -W <exe>` under exact launch cwd, stage deadline & stopper.
			let re_log = state.directory.join(format!("two-phase-readelf-{seq}.log"));
			let re_cmd = vec![
				"readelf".to_owned(),
				"-d".to_owned(),
				"-W".to_owned(),
				exe.to_string_lossy().into_owned(),
			];
			let re_res = (|| -> Result<(i32, String)> {
				let f = OpenOptions::new()
					.create_new(true)
					.write(true)
					.open(&re_log)?;
				let err_h = f.try_clone()?;
				let code = run_guarded_child(
					&state.guardian,
					&state.groups,
					&re_cmd,
					launch_cwd,
					&run_env,
					f,
					err_h,
					state.deadline,
					stopper,
					&mut state.cpu_user,
					&mut state.cpu_system,
				)?;
				let text = fs::read_to_string(&re_log)
					.with_context(|| format!("read readelf transcript {}", re_log.display()))?;
				let _ = fs::remove_file(&re_log);
				Ok((code, text))
			})();
			let (re_code, re_text) = match re_res {
				Ok(pair) => pair,
				Err(err) => {
					let _ = fs::remove_file(&re_log);
					return BoundLoaderResult::Error(err);
				}
			};
			if re_code != 0 {
				return BoundLoaderResult::Fallback(format!(
					"readelf exited {re_code} on executable {}",
					exe.display()
				));
			}
			if let Err(reason) = check_readelf_output(&exe, &re_text, excluded_dirs) {
				return BoundLoaderResult::Fallback(reason);
			}

			// 2. `ldd <exe>` with exact launch cwd & bound runtime `run_env` under stage deadline & stopper.
			let ldd_log = state.directory.join(format!("two-phase-ldd-{seq}.log"));
			let ldd_cmd = vec!["ldd".to_owned(), exe.to_string_lossy().into_owned()];
			let ldd_res = (|| -> Result<(i32, String)> {
				let f = OpenOptions::new()
					.create_new(true)
					.write(true)
					.open(&ldd_log)?;
				let err_h = f.try_clone()?;
				let code = run_guarded_child(
					&state.guardian,
					&state.groups,
					&ldd_cmd,
					launch_cwd,
					&run_env,
					f,
					err_h,
					state.deadline,
					stopper,
					&mut state.cpu_user,
					&mut state.cpu_system,
				)?;
				let text = fs::read_to_string(&ldd_log)
					.with_context(|| format!("read ldd transcript {}", ldd_log.display()))?;
				let _ = fs::remove_file(&ldd_log);
				Ok((code, text))
			})();
			let (ldd_code, ldd_text) = match ldd_res {
				Ok(pair) => pair,
				Err(err) => {
					let _ = fs::remove_file(&ldd_log);
					return BoundLoaderResult::Error(err);
				}
			};
			if let Err(reason) = check_ldd_output(&exe, ldd_code, &ldd_text, excluded_dirs) {
				return BoundLoaderResult::Fallback(reason);
			}
		}
	}
	BoundLoaderResult::Ok
}

/// Standalone helper used by controls to run the exact bound-executable +
/// companion-binary (bound copy AND live Cargo `env!("CARGO_BIN_EXE_*")` path)
/// loader proof (`readelf -d -W` with `$ORIGIN` expansion + fail-closed relative
/// RPATH rejection + `ldd` under exact launch cwd and bound runtime env).
pub fn verify_bound_detached_runtime(
	bound: &[BoundTest],
	excluded_dirs: &[PathBuf],
	base_env: &Environment,
	toolchain: &ToolchainRuntimeInfo,
	pkg_meta: &BTreeMap<PathBuf, PackageMetadata>,
	extra_env: &[(String, String)],
) -> std::result::Result<(), String> {
	use std::collections::BTreeSet;

	let mut checked: BTreeSet<(PathBuf, PathBuf, String)> = BTreeSet::new();
	for bt in bound {
		let run_env = rune_suite::test_runtime_environment(
			base_env,
			bt,
			toolchain,
			pkg_meta.get(&bt.original.manifest_path),
			extra_env,
		)
		.map_err(|e| format!("failed to construct bound runtime environment: {e}"))?;
		let ld_key = run_env.get("LD_LIBRARY_PATH").cloned().unwrap_or_default();
		let launch_cwd = &bt.original.package_dir;
		if !launch_cwd.is_dir() {
			return Err(format!(
				"test launch cwd does not exist for loader proof: {}",
				launch_cwd.display()
			));
		}
		let canon_cwd = fs::canonicalize(launch_cwd).unwrap_or_else(|_| launch_cwd.clone());
		let targets = collect_loader_targets(bt)?;
		for exe in targets {
			let canon_exe = fs::canonicalize(&exe).unwrap_or_else(|_| exe.clone());
			if !checked.insert((canon_exe, canon_cwd.clone(), ld_key.clone())) {
				continue;
			}
			let re = std::process::Command::new("readelf")
				.args(["-d", "-W"])
				.arg(&exe)
				.current_dir(launch_cwd)
				.env_clear()
				.envs(&run_env)
				.output()
				.map_err(|e| format!("readelf failed on {}: {e}", exe.display()))?;
			if !re.status.success() {
				return Err(format!("readelf exited nonzero on {}", exe.display()));
			}
			check_readelf_output(&exe, &String::from_utf8_lossy(&re.stdout), excluded_dirs)?;

			let ldd = std::process::Command::new("ldd")
				.arg(&exe)
				.current_dir(launch_cwd)
				.env_clear()
				.envs(&run_env)
				.output()
				.map_err(|e| format!("ldd failed on {}: {e}", exe.display()))?;
			let combined = format!(
				"{}\n{}",
				String::from_utf8_lossy(&ldd.stdout),
				String::from_utf8_lossy(&ldd.stderr)
			);
			let code = ldd.status.code().unwrap_or(1);
			check_ldd_output(&exe, code, &combined, excluded_dirs)?;
		}
	}
	Ok(())
}

/// Step 1 of ADR 0409 Decision 1's audited static-only exception for the 13
/// two-phase stages only: validate every live build-tree `linked_paths` entry
/// against exact `(name, version, source, checksum)` in `AUDITED_STATIC_BUILD_SCRIPTS`
/// and `Cargo.lock`, static-only `linked_libs`, `out_dir` containment, and
/// recursive content-based inspection. Returns the canonical audited search
/// directories so Step 2 (`verify_bound_detached_runtime_guarded`) can prove
/// the bound executables & companion binaries do not need them.
pub fn audit_static_build_scripts(
	built: &rune_suite::BuiltArtifacts,
	lockfile: Option<&Path>,
) -> std::result::Result<Vec<PathBuf>, String> {
	let Some(ref base_reason) = built.unsupported_runtime_reason else {
		return Ok(Vec::new());
	};
	if built.build_script_link_searches.is_empty() {
		return Err(base_reason.clone());
	}
	let lockfile_path = lockfile.ok_or_else(|| {
		"cannot verify audited build-script checksums: Cargo.lock not found".to_owned()
	})?;
	let lock_packages = load_lockfile_packages(lockfile_path)?;

	let mut audited_dirs = Vec::new();
	for entry in &built.build_script_link_searches {
		let Some(ref src) = entry.package_source else {
			return Err(format!(
				"unaudited build-script link search missing package source from {} {} ({}): {}",
				entry.package_name, entry.package_version, entry.package_id, entry.raw_link_path
			));
		};
		let Some(audited) = AUDITED_STATIC_BUILD_SCRIPTS.iter().find(|a| {
			a.name == entry.package_name
				&& a.version == entry.package_version
				&& a.source == src.as_str()
		}) else {
			return Err(format!(
				"unaudited build-script link search from {} {} (source {src}, id {}): {}",
				entry.package_name, entry.package_version, entry.package_id, entry.raw_link_path
			));
		};
		// Verify exact `(name, version, source, checksum)` against `Cargo.lock`.
		let lock_match = lock_packages.iter().any(|p| {
			p.name == audited.name
				&& p.version == audited.version
				&& p.source.as_deref() == Some(audited.source)
				&& p.checksum.as_deref() == Some(audited.checksum)
		});
		if !lock_match {
			return Err(format!(
				"Cargo.lock {} has no audited entry matching {} {} (source {}, checksum {})",
				lockfile_path.display(),
				audited.name,
				audited.version,
				audited.source,
				audited.checksum
			));
		}
		if entry.linked_libs.is_empty()
			|| !entry.linked_libs.iter().all(|l| l.starts_with("static="))
		{
			return Err(format!(
				"audited build script {} {} did not declare strictly static linked_libs ({:?})",
				entry.package_name, entry.package_version, entry.linked_libs
			));
		}
		let Some(ref out_dir) = entry.out_dir else {
			return Err(format!(
				"audited build script {} {} missing out_dir",
				entry.package_name, entry.package_version
			));
		};
		let canonical_out = fs::canonicalize(out_dir).map_err(|e| {
			format!(
				"cannot canonicalize out_dir {} for {} {}: {e}",
				out_dir.display(),
				entry.package_name,
				entry.package_version
			)
		})?;
		let stripped = strip_link_search_kind(&entry.raw_link_path);
		let canonical_lp = fs::canonicalize(stripped).map_err(|e| {
			format!(
				"cannot canonicalize link search path {} for {} {}: {e}",
				stripped, entry.package_name, entry.package_version
			)
		})?;
		if !canonical_lp.starts_with(&canonical_out) {
			return Err(format!(
				"link search path {} escapes build script out_dir {} for {} {}",
				canonical_lp.display(),
				canonical_out.display(),
				entry.package_name,
				entry.package_version
			));
		}
		verify_static_only_dir_contents(&canonical_lp)?;
		audited_dirs.push(canonical_lp);
	}
	Ok(audited_dirs)
}

/// Whether a two-phase stage is invoked as a direct `cargo test` leaf or via
/// `rnx-final stage suite --stage <name> --out <dir>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageFlavor {
	Direct,
	Suite,
}

/// Static ADR 0409 Decisions 1 & 3 classification for one two-phase stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoPhaseSpec {
	pub name: &'static str,
	pub flavor: StageFlavor,
	/// True for the 4 stages omitting a Cargo target selector (Decision 1).
	pub implicit_doc: bool,
	/// True only when the bound closure is independent of later writes to the
	/// build lane (Decision 3).
	pub allow_early_lane_release: bool,
}

/// Frozen ADR 0409 Decision 1 two-phase stage list (13 stages):
/// - 6 early-release stages (`inventory`, `column-host`, `column-adapter-unit`,
///   `column-adapter-integration`, `project-suite`, `package-xtask`)
/// - 3 keep-lane stages for compile-time `CARGO_BIN_EXE_*` (`async-test-support`,
///   `suite-adapter-candle`, `suite-adapter-postgres`)
/// - 4 keep-lane stages through trailing `--doc` (`file-provider-controls`,
///   `package-hegel`, `jupyter-tests`, `budget-controls`).
pub const TWO_PHASE_STAGES: [TwoPhaseSpec; 13] = [
	TwoPhaseSpec {
		name: "inventory",
		flavor: StageFlavor::Direct,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "column-host",
		flavor: StageFlavor::Direct,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "column-adapter-unit",
		flavor: StageFlavor::Direct,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "column-adapter-integration",
		flavor: StageFlavor::Direct,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "async-test-support",
		flavor: StageFlavor::Direct,
		implicit_doc: false,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "project-suite",
		flavor: StageFlavor::Suite,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "suite-adapter-candle",
		flavor: StageFlavor::Suite,
		implicit_doc: false,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "suite-adapter-postgres",
		flavor: StageFlavor::Suite,
		implicit_doc: false,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "package-xtask",
		flavor: StageFlavor::Suite,
		implicit_doc: false,
		allow_early_lane_release: true,
	},
	TwoPhaseSpec {
		name: "file-provider-controls",
		flavor: StageFlavor::Direct,
		implicit_doc: true,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "package-hegel",
		flavor: StageFlavor::Suite,
		implicit_doc: true,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "jupyter-tests",
		flavor: StageFlavor::Direct,
		implicit_doc: true,
		allow_early_lane_release: false,
	},
	TwoPhaseSpec {
		name: "budget-controls",
		flavor: StageFlavor::Direct,
		implicit_doc: true,
		allow_early_lane_release: false,
	},
];

pub fn spec_by_name(name: &str) -> Option<TwoPhaseSpec> {
	TWO_PHASE_STAGES.iter().copied().find(|s| s.name == name)
}

pub fn is_two_phase_stage(name: &str) -> bool {
	spec_by_name(name).is_some()
}

/// Match a real stage command against `TWO_PHASE_STAGES`. Synthetic test stages
/// with non-Cargo commands do not trigger the Cargo two-phase runner unless a
/// test hook explicitly opts in.
pub fn spec_for_command(name: &str, command: &[String]) -> Option<TwoPhaseSpec> {
	let spec = spec_by_name(name)?;
	match spec.flavor {
		StageFlavor::Direct => {
			let is_cargo_test = command
				.first()
				.is_some_and(|p| Path::new(p).file_name() == Some("cargo".as_ref()))
				&& scheduler::cargo_verb(command) == "test"
				&& !command.iter().any(|a| a == "--list");
			is_cargo_test.then_some(spec)
		}
		StageFlavor::Suite => {
			let is_suite = command.first().map(String::as_str) == Some(stage::PROGRAM)
				&& command.get(1).map(String::as_str) == Some("stage")
				&& command.get(2).map(String::as_str) == Some("suite");
			is_suite.then_some(spec)
		}
	}
}

/// RAII cleanup guard for a bound executable snapshot directory.
pub struct SnapshotGuard {
	dir: PathBuf,
}

impl SnapshotGuard {
	pub fn new(dir: PathBuf) -> Self {
		Self { dir }
	}

	pub fn path(&self) -> &Path {
		&self.dir
	}
}

impl Drop for SnapshotGuard {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.dir);
	}
}

/// Shared state persisted across Phase 1 (build), Phase 2 (run/fallback), and
/// Phase 3 (trailing `--doc`) of one logical stage.
pub struct StageState {
	pub index: usize,
	pub name: String,
	pub spec: TwoPhaseSpec,
	pub declared_weight: usize,
	pub original_command: Vec<String>,
	pub cargo_command: Vec<String>,
	pub parsed: ParsedTestCommand,
	pub root: PathBuf,
	pub out: PathBuf,
	pub suite_out: Option<PathBuf>,
	pub log: PathBuf,
	pub directory: PathBuf,
	pub groups: PathBuf,
	pub guardian: PathBuf,
	pub env: Environment,
	pub ctx: Value,
	pub stage_started: Instant,
	pub final_started: Instant,
	pub deadline: Instant,
	pub cpu_user: Option<f64>,
	pub cpu_system: Option<f64>,
	pub trace: TwoPhaseTrace,
	pub discovered_names: Vec<String>,
	pub test_count: Option<u64>,
}

/// Payload handed from Phase 1 back to the controller to queue Phase 2 (holding
/// 0 tokens until admitted at exact `declared_weight`).
pub struct PreparedRun {
	pub state: StageState,
	pub release_lane_early: bool,
	pub mode: RunMode,
}

pub struct DirectRun {
	pub bound: Vec<BoundTest>,
	pub discovery: Vec<Vec<String>>,
	pub snapshot: SnapshotGuard,
	pub toolchain: ToolchainRuntimeInfo,
	pub pkg_meta: BTreeMap<PathBuf, PackageMetadata>,
	pub cfg_runner: Option<Vec<String>>,
	pub extra_env: Vec<(String, String)>,
	pub needs_trailing_doc: bool,
}

pub enum RunMode {
	Direct(Box<DirectRun>),
	Fallback { reason: String },
}

/// Payload handed from Phase 2 back to the controller to queue Phase 3
/// (`cargo test --doc` at weight 1 under the kept build lane).
pub struct PreparedDoc {
	pub state: StageState,
	pub extra_env: Vec<(String, String)>,
}

/// Result of Phase 1 (build + bind + pre-run doc inventory check).
pub enum BuildOutcome {
	Ready(Box<PreparedRun>),
	Finished {
		done: Result<Done>,
		trace: Box<TwoPhaseTrace>,
	},
}

/// Result of Phase 2 (direct bound run or single-Cargo fallback).
pub enum RunOutcome {
	NeedsDoc(Box<PreparedDoc>),
	Finished {
		done: Result<Done>,
		trace: Box<TwoPhaseTrace>,
	},
}

/// Result of Phase 3 (trailing empty `--doc`).
pub struct DocOutcome {
	pub done: Result<Done>,
	pub trace: TwoPhaseTrace,
}

/// Parameters passed by `controller.rs` to launch Phase 1.
pub struct BuildParams {
	pub index: usize,
	pub name: String,
	pub spec: TwoPhaseSpec,
	pub declared_weight: usize,
	pub command: Vec<String>,
	pub root: PathBuf,
	pub out: PathBuf,
	pub env: Environment,
	pub groups: PathBuf,
	pub guardian: PathBuf,
	pub final_started: Instant,
	pub timeout: Duration,
}

fn elapsed(origin: Instant) -> f64 {
	origin.elapsed().as_secs_f64()
}

fn remaining_timeout(deadline: Instant) -> Result<Duration> {
	let now = Instant::now();
	if now >= deadline {
		return Err(child::raise(
			"TimeoutExpired",
			"two-phase stage exceeded its stage deadline",
		));
	}
	Ok(deadline.saturating_duration_since(now))
}

fn phase_env(base: &Environment, held_weight: usize) -> Environment {
	let mut env = base.clone();
	if env.contains_key("RNX_FINAL_STAGE_TOKENS") {
		env.insert("RNX_FINAL_STAGE_TOKENS".into(), held_weight.to_string());
	}
	env
}

fn suite_out_dir(command: &[String], cwd: &Path) -> Result<PathBuf> {
	let pos = command
		.iter()
		.position(|a| a == "--out")
		.context("suite command missing --out")?;
	let raw = command
		.get(pos + 1)
		.context("suite command missing --out value")?;
	Ok(child::lexical_resolve(&cwd.join(raw)))
}

fn cargo_target_kind_rank(kinds: &[String]) -> u8 {
	if kinds.iter().any(|k| {
		matches!(
			k.as_str(),
			"lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
		)
	}) {
		0
	} else if kinds.iter().any(|k| k == "bin") {
		1
	} else if kinds.iter().any(|k| k == "test") {
		2
	} else if kinds.iter().any(|k| k == "example") {
		3
	} else {
		4
	}
}

/// Match Cargo's deterministic test target execution order (`lib`, `bin`, `test`,
/// `example`, `bench`, sorted by package and target name) regardless of parallel
/// rustc artifact emission order during `--no-run`.
fn sort_bound_tests_cargo_order(tests: &mut [BoundTest]) {
	tests.sort_by(|a, b| {
		a.original
			.package_name
			.cmp(&b.original.package_name)
			.then_with(|| {
				cargo_target_kind_rank(&a.original.target_kind)
					.cmp(&cargo_target_kind_rank(&b.original.target_kind))
			})
			.then_with(|| a.original.target_name.cmp(&b.original.target_name))
	});
}

fn parse_doc_list_names(text: &str) -> Vec<String> {
	static DOC_TEST_LINE: LazyLock<Regex> =
		LazyLock::new(|| Regex::new(r"(?m)^(.+): test$").unwrap());
	DOC_TEST_LINE
		.captures_iter(text)
		.map(|c| c[1].to_owned())
		.collect()
}

#[allow(clippy::too_many_arguments)]
fn run_guarded_child(
	guardian_exe: &Path,
	groups: &Path,
	command: &[String],
	cwd: &Path,
	env: &Environment,
	stdout: File,
	stderr: File,
	deadline: Instant,
	stopper: &Stopper,
	cpu_user: &mut Option<f64>,
	cpu_system: &mut Option<f64>,
) -> Result<i32> {
	if stopper.is_stopped() {
		return Err(child::raise(
			"RuntimeError",
			"producer interrupted by signal 15",
		));
	}
	let timeout = remaining_timeout(deadline)?;
	let env_vec: Vec<(OsString, OsString)> =
		env.iter().map(|(k, v)| (k.into(), v.into())).collect();
	let wrapped;
	let argv = if let Some(route) = build_targets::lookup(env, cwd, command)? {
		wrapped = route.wrap(guardian_exe, command)?;
		wrapped.as_slice()
	} else {
		command
	};
	let guarded = guardian::spawn(guardian_exe, groups, argv, cwd, &env_vec, stdout, stderr)?;
	let proc_id = guarded.guardian().clone();
	if !stopper.enter(&proc_id) {
		let _ = guarded.stop();
	}
	let outcome = guarded.wait_until(Some(timeout), Some(&stopper.signal));
	stopper.leave(&proc_id);
	let outcome = outcome?;
	if let Some(u) = outcome.cpu_user_seconds {
		*cpu_user = Some(cpu_user.unwrap_or(0.0) + u);
	}
	if let Some(s) = outcome.cpu_system_seconds {
		*cpu_system = Some(cpu_system.unwrap_or(0.0) + s);
	}
	if stopper.is_stopped() {
		return Err(child::raise(
			"RuntimeError",
			"producer interrupted by signal 15",
		));
	}
	if let Some(stopped) = outcome.stopped {
		if stopped.contains("timed out") {
			let list = crate::failure::python_repr(&json!(argv));
			return Err(anyhow::Error::new(child::Raised {
				class: "TimeoutExpired",
				repr: format!("TimeoutExpired({list}, {})", timeout.as_secs()),
				message: format!(
					"Command '{list}' timed out after {} seconds",
					timeout.as_secs()
				),
			}));
		}
		return Err(child::raise("RuntimeError", &stopped));
	}
	Ok(outcome.status)
}

fn resolve_target_and_profile_dirs(
	root: &Path,
	env: &Environment,
	parsed: &ParsedTestCommand,
) -> Result<(PathBuf, PathBuf)> {
	let target_dir = if let Some(route) = build_targets::lookup(env, root, &parsed.build_command)? {
		route.target
	} else if let Some(ref td) = parsed.target_dir_flag {
		if td.is_absolute() {
			td.clone()
		} else {
			root.join(td)
		}
	} else if let Some(td) = env.get("CARGO_TARGET_DIR").filter(|s| !s.is_empty()) {
		PathBuf::from(td)
	} else {
		let targets = scheduler::Targets::new(root);
		targets.resolve(&parsed.manifest_path)?
	};
	let mut profile_dir = target_dir.clone();
	if let Some(ref triple) = parsed.target_triple {
		profile_dir.push(triple);
	}
	profile_dir.push(&parsed.profile);
	Ok((target_dir, profile_dir))
}

fn initialize_stage_state(params: BuildParams) -> Result<StageState> {
	let stage_started = Instant::now();
	let deadline = stage_started + params.timeout;
	let root = fs::canonicalize(&params.root)?;
	let guardian = fs::canonicalize(&params.guardian)?;
	let log = params.out.join(format!("{}.log", params.name));
	let directory = params.out.join(format!("{}-child", params.name));
	fs::create_dir_all(directory.parent().unwrap_or(Path::new("/")))?;
	fs::create_dir(&directory).map_err(|e| {
		anyhow::Error::new(e).context(format!("attempt directory exists: {}", directory.display()))
	})?;
	OpenOptions::new().create_new(true).write(true).open(&log)?;

	let (cargo_command, suite_out) = match params.spec.flavor {
		StageFlavor::Direct => (params.command.clone(), None),
		StageFlavor::Suite => {
			let out_dir = suite_out_dir(&params.command, &root)?;
			let recipes = catalogue::recipes(&params.name, &root)?;
			ensure!(
				recipes.len() == 1,
				"two-phase suite stage {} expected 1 recipe, found {}",
				params.name,
				recipes.len()
			);
			(recipes[0].clone(), Some(out_dir))
		}
	};
	let parsed = ParsedTestCommand::parse(&cargo_command)?;

	let kind = child::contract(&params.command, &root, &root)?;
	let mut clean = params.env.clone();
	clean.remove(child::CONTEXT);
	let mut ctx = json!({
		"schema": 1,
		"invocation": invocation_id(),
		"root": root.to_string_lossy(),
		"cwd": root.to_string_lossy(),
		"command": params.command,
		"candidate": child::head(&root),
		"source": child::source(&root)?,
		"environment": child::environment(&clean)?,
		"kind": kind,
	});
	if kind == "producer" {
		let result_dir = suite_out
			.as_ref()
			.context("producer two-phase stage missing result directory")?;
		let mut existing = Map::new();
		if let Ok(entries) = fs::read_dir(result_dir) {
			for entry in entries.flatten() {
				let p = entry.path();
				if p.extension().is_some_and(|e| e == "json") {
					existing.insert(
						child::lexical_resolve(&p).to_string_lossy().into_owned(),
						json!(digest(&p)?),
					);
				}
			}
		}
		ctx["result_directory"] = json!(result_dir.to_string_lossy());
		ctx["existing_results"] = Value::Object(existing);
		ctx["resume"] = json!(params.command.iter().any(|p| p == "--resume"));
	}
	if params.command[0] == stage::PROGRAM {
		ctx["executable"] =
			json!({"path": guardian.to_string_lossy(), "sha256": digest(&guardian)?});
	}
	crate::types::write_as::<crate::types::ChildContext>(&directory.join("CONTEXT.json"), &ctx)?;
	if kind == "producer" {
		clean.insert(
			child::CONTEXT.into(),
			fs::canonicalize(directory.join("CONTEXT.json"))?
				.to_string_lossy()
				.into_owned(),
		);
	}

	let trace = TwoPhaseTrace {
		declared_weight: params.declared_weight,
		early_lane_release: false,
		lane_released: None,
		build: None,
		bind: None,
		run: None,
		doc_test: None,
		fallback: None,
		fallback_reason: None,
		failed_phase: None,
	};

	Ok(StageState {
		index: params.index,
		name: params.name,
		spec: params.spec,
		declared_weight: params.declared_weight,
		original_command: params.command,
		cargo_command,
		parsed,
		root,
		out: params.out,
		suite_out,
		log,
		directory,
		groups: params.groups,
		guardian,
		env: clean,
		ctx,
		stage_started,
		final_started: params.final_started,
		deadline,
		cpu_user: None,
		cpu_system: None,
		trace,
		discovered_names: Vec::new(),
		test_count: None,
	})
}

/// Publish `<suite_out>/RESULT.json` and `<stage>-child/CHILD.json` matching
/// `stage::suite` + `producer::publish` exactly (bound to `CONTEXT.json`).
fn publish_suite_receipt(state: &StageState, passed: bool, error: Option<&str>) -> Result<()> {
	let out_dir = state
		.suite_out
		.as_ref()
		.context("suite stage missing suite_out")?;
	fs::create_dir_all(out_dir)?;
	let mut artifacts = Map::new();
	for fname in ["0-discovery.log", "0-discovery.stderr.log", "0-test.log"] {
		let p = out_dir.join(fname);
		if p.is_file() {
			File::open(&p)?.sync_all()?;
			artifacts.insert(
				fs::canonicalize(&p)?.to_string_lossy().into_owned(),
				json!(digest(&p)?),
			);
		}
	}
	let mut checks = Vec::new();
	if passed {
		checks.push(json!({
			"command": state.cargo_command,
			"discovered": state.discovered_names,
			"passed": state.test_count.unwrap_or(0),
		}));
	}
	let mut receipt = Map::new();
	receipt.insert("stage".into(), json!(state.name));
	receipt.insert("status".into(), json!(if passed { "PASS" } else { "FAIL" }));
	receipt.insert("checks".into(), json!(checks));
	receipt.insert("artifacts".into(), Value::Object(artifacts));
	if let Some(err) = error {
		receipt.insert("error".into(), json!(err));
	}
	let ctx_path = state.directory.join("CONTEXT.json");
	let ctx: Value = serde_json::from_slice(&fs::read(&ctx_path)?)?;
	let ctx_id = pyjson::identity(&ctx)?;
	receipt.insert("validation_context".into(), json!(ctx_id));

	let receipt_path = out_dir.join("RESULT.json");
	atomic_json(&receipt_path, &Value::Object(receipt))?;
	File::open(&receipt_path)?.sync_all()?;
	sync_directory(out_dir)?;

	let canon_receipt = fs::canonicalize(&receipt_path)?;
	let terminal = state.directory.join("CHILD.json");
	let mut declared = state.env.clone();
	declared.remove(child::CONTEXT);
	if json!(child::head(&state.root)) != ctx["candidate"]
		|| json!(child::source(&state.root)?) != ctx["source"]
		|| child::environment(&declared)? != ctx["environment"]
	{
		bail!(value_error("producer source/environment changed"));
	}
	atomic_json(
		&terminal,
		&json!({
			"schema": 1,
			"context": ctx_id,
			"invocation": ctx["invocation"],
			"source": ctx["source"],
			"status": if passed { "PASS" } else { "FAIL" },
			"receipt": canon_receipt.to_string_lossy(),
			"sha256": digest(&canon_receipt)?,
		}),
	)?;
	Ok(())
}

/// Outcome handed to `finalize_stage`, distinguishing a real child process exit
/// code (which MUST be preserved in `process_exit`, including non-zero Cargo
/// compile failures) from a non-exit controller/setup/cancellation error
/// (where `process_exit` stays `null`).
pub enum PhaseOutcome {
	Exit {
		code: i32,
		phase: &'static str,
	},
	Error {
		phase: &'static str,
		err: anyhow::Error,
	},
}

/// Write the terminal `<stage>-child/RESULT.json` matching `child::run` schema
/// verbatim (for both PASS and FAIL outcomes, including `FAILURE.json` retention).
pub fn finalize_stage(
	state: &StageState,
	outcome: PhaseOutcome,
	publish_suite: bool,
) -> Result<Done> {
	let mut row = Map::new();
	row.insert("schema".into(), json!(1));
	row.insert("status".into(), json!("FAIL"));
	row.insert("command".into(), json!(state.original_command));
	row.insert("process_exit".into(), Value::Null);
	row.insert("context".into(), state.ctx.clone());

	let mut returncode = 1;
	let result = (|| -> Result<()> {
		let code = match outcome {
			PhaseOutcome::Exit { code, phase } => {
				row.insert("process_exit".into(), json!(code));
				returncode = code;
				if code != 0 {
					return Err(value_error(&format!(
						"{phase} phase failed: child exit is nonzero ({code})"
					)));
				}
				code
			}
			PhaseOutcome::Error { err, .. } => return Err(err),
		};
		if state.spec.flavor == StageFlavor::Direct {
			if !state.discovered_names.is_empty() {
				row.insert("discovery".into(), json!(state.discovered_names));
			}
			let tc = match state.test_count {
				Some(n) => n,
				None => executed(&String::from_utf8_lossy(&fs::read(&state.log)?))?,
			};
			row.insert("test_count".into(), json!(tc));
		}
		if child::head(&state.root) != state.ctx["candidate"].as_str().map(str::to_owned)
			|| child::source(&state.root)? != state.ctx["source"]
		{
			return Err(value_error("source changed during child"));
		}
		if state.spec.flavor == StageFlavor::Suite {
			if publish_suite {
				publish_suite_receipt(state, true, None)?;
			}
			row.insert(
				"producer".into(),
				child::validate(&state.directory, &state.ctx, code)?,
			);
		}
		row.insert("status".into(), json!("PASS"));
		Ok(())
	})();

	if let Err(error) = &result {
		let (class_name, repr) = child::class(error);
		if state.spec.flavor == StageFlavor::Suite
			&& publish_suite
			&& !state.directory.join("CHILD.json").exists()
		{
			let _ = publish_suite_receipt(state, false, Some(&repr));
		}
		row.insert("error".into(), json!(repr));
		row.insert("error_type".into(), json!(class_name));
		returncode = if returncode == 0 { 1 } else { returncode };
	}

	// Clean up any internal temporary files inside `<stage>-child` that are NOT
	// part of the single-phase artifact schema before hashing artifacts.
	for tmp in [
		"two-phase-build.log",
		"two-phase-build.stderr.log",
		"two-phase-doc-list.log",
		"two-phase-doc-run.log",
	] {
		let _ = fs::remove_file(state.directory.join(tmp));
	}

	let mut artifacts = Map::new();
	File::open(&state.log)?.sync_all()?;
	artifacts.insert(
		fs::canonicalize(&state.log)?.to_string_lossy().into_owned(),
		json!(digest(&state.log)?),
	);
	for name in ["discovery.log", "discovery.stderr.log"] {
		let path = state.directory.join(name);
		if path.exists() {
			artifacts.insert(
				fs::canonicalize(&path)?.to_string_lossy().into_owned(),
				json!(digest(&path)?),
			);
		}
	}
	row.insert(
		"seconds".into(),
		json!(state.stage_started.elapsed().as_secs_f64()),
	);
	row.insert("cleanup_seconds".into(), json!(0));
	row.insert("cleanup".into(), json!([]));
	if row["status"] == "FAIL" {
		let dummy_run = child::Run {
			command: &state.original_command,
			cwd: &state.root,
			root: &state.root,
			env: &state.env,
			log: &state.log,
			timeout: None,
			directory: &state.directory,
			groups: &state.groups,
			guardian: &state.guardian,
			after: None,
			stop: None,
		};
		if let Err(problem) =
			child::retain_failure(&dummy_run, &state.directory, &mut row, &mut artifacts)
		{
			row.insert(
				"failure_retention_error".into(),
				json!(child::class(&problem).0),
			);
		}
	}
	row.insert("artifacts".into(), Value::Object(artifacts));
	crate::types::write_as::<crate::types::ChildResult>(
		&state.directory.join("RESULT.json"),
		&Value::Object(row.clone()),
	)?;
	let result_path = fs::canonicalize(state.directory.join("RESULT.json"))?;
	Ok(Done {
		returncode: if row["status"] == "PASS" {
			0
		} else {
			returncode.max(1)
		},
		validation: json!({
			"path": result_path.to_string_lossy(),
			"sha256": digest(&result_path)?,
		}),
		declared_output: None,
		cpu_user_seconds: state.cpu_user,
		cpu_system_seconds: state.cpu_system,
	})
}

enum BuildStep {
	Ready(bool, RunMode),
	FailedExit {
		code: i32,
		phase: &'static str,
	},
	FailedError {
		phase: &'static str,
		err: anyhow::Error,
	},
}

/// Phase 1: build `--no-run` at weight 1, verify pre-run doc inventory for the
/// 4 implicit-doc stages, bind immutable executables & runtime closure, and
/// discover test names via `--list`.
pub fn execute_build_phase(params: BuildParams, stopper: &Stopper) -> BuildOutcome {
	let declared_weight = params.declared_weight;
	let mut state = match initialize_stage_state(params) {
		Ok(s) => s,
		Err(err) => {
			return BuildOutcome::Finished {
				done: Err(err),
				trace: Box::new(TwoPhaseTrace {
					declared_weight,
					early_lane_release: false,
					lane_released: None,
					build: None,
					bind: None,
					run: None,
					doc_test: None,
					fallback: None,
					fallback_reason: None,
					failed_phase: Some("init".into()),
				}),
			};
		}
	};

	match build_and_bind_inner(&mut state, stopper) {
		BuildStep::Ready(release_lane_early, mode) => BuildOutcome::Ready(Box::new(PreparedRun {
			state,
			release_lane_early,
			mode,
		})),
		BuildStep::FailedExit { code, phase } => {
			state.trace.failed_phase = Some(phase.into());
			let trace = Box::new(state.trace.clone());
			let done = finalize_stage(&state, PhaseOutcome::Exit { code, phase }, true);
			BuildOutcome::Finished { done, trace }
		}
		BuildStep::FailedError { phase, err } => {
			state.trace.failed_phase = Some(phase.into());
			let trace = Box::new(state.trace.clone());
			let done = finalize_stage(&state, PhaseOutcome::Error { phase, err }, true);
			BuildOutcome::Finished { done, trace }
		}
	}
}

fn build_and_bind_inner(state: &mut StageState, stopper: &Stopper) -> BuildStep {
	let (extra_env, build_env, toolchain, cfg_runner) = match (|| -> Result<_> {
		let extra_env = stage::probe_environment(&state.cargo_command, &state.env)?;
		let mut build_env = phase_env(&state.env, 1);
		for (k, v) in &extra_env {
			build_env.insert(k.clone(), v.clone());
		}
		let toolchain = ToolchainRuntimeInfo::query(state.parsed.toolchain.as_deref(), &build_env)?;
		let triple = state
			.parsed
			.target_triple
			.as_deref()
			.unwrap_or(&toolchain.host);
		let policy = rune_suite::resolve_runner_policy(
			triple,
			&state.root,
			state.parsed.has_config_flag,
			&build_env,
		)?;
		Ok((extra_env, build_env, toolchain, policy))
	})() {
		Ok((extra_env, build_env, toolchain, RunnerPolicy::Direct(cfg_runner))) => {
			(extra_env, build_env, toolchain, cfg_runner)
		}
		Ok((_, _, _, RunnerPolicy::FallbackToCargo(reason))) => {
			return BuildStep::Ready(false, RunMode::Fallback { reason });
		}
		Err(err) => {
			return BuildStep::FailedError {
				phase: "build",
				err,
			};
		}
	};

	// 1. Build test executables with `--no-run --message-format=json` on 1 token.
	let build_log = state.directory.join("two-phase-build.log");
	let build_err = state.directory.join("two-phase-build.stderr.log");
	let build_started = elapsed(state.final_started);
	let (out_f, err_f) = match (|| -> Result<(File, File)> {
		let out_f = OpenOptions::new()
			.create_new(true)
			.write(true)
			.open(&build_log)?;
		let err_f = OpenOptions::new()
			.create_new(true)
			.write(true)
			.open(&build_err)?;
		Ok((out_f, err_f))
	})() {
		Ok(pair) => pair,
		Err(err) => {
			return BuildStep::FailedError {
				phase: "build",
				err,
			};
		}
	};
	let build_code = run_guarded_child(
		&state.guardian,
		&state.groups,
		&state.parsed.build_command,
		&state.root,
		&build_env,
		out_f,
		err_f,
		state.deadline,
		stopper,
		&mut state.cpu_user,
		&mut state.cpu_system,
	);
	let build_ended = elapsed(state.final_started).max(build_started);
	state.trace.build = Some(PhaseInterval {
		started: build_started,
		ended: build_ended,
		weight: 1,
	});
	let build_code = match build_code {
		Ok(code) => code,
		Err(err) => {
			let _ = rune_suite::preserve_build_diagnostics(&build_log, &build_err, &state.log);
			return BuildStep::FailedError {
				phase: "build",
				err,
			};
		}
	};
	if build_code != 0 {
		let _ = rune_suite::preserve_build_diagnostics(&build_log, &build_err, &state.log);
		if let Some(ref suite_out) = state.suite_out {
			let _ = fs::create_dir_all(suite_out);
			let _ = rune_suite::preserve_build_diagnostics(
				&build_log,
				&build_err,
				&suite_out.join("0-test.log"),
			);
		}
		return BuildStep::FailedExit {
			code: build_code,
			phase: "build",
		};
	}

	// 2. Parse Cargo JSON artifacts (shared ADR 0407 parser) and run Step 1 of
	// ADR 0409 Decision 1's audited static-only exception (exact name/version/
	// source/checksum + content inspection). Step 2 (loader proof on the bound
	// executables + companion binaries) runs immediately after binding while
	// still holding the build lane.
	let manifest_abs = state.root.join(&state.parsed.manifest_path);
	let (target_dir, profile_dir, built) = match (|| -> Result<_> {
		let (target_dir, profile_dir) =
			resolve_target_and_profile_dirs(&state.root, &build_env, &state.parsed)?;
		let json_text = fs::read_to_string(&build_log)?;
		let built = rune_suite::parse_test_artifacts(&json_text, &state.parsed, Some(&target_dir))?;
		Ok((target_dir, profile_dir, built))
	})() {
		Ok(v) => v,
		Err(err) => return BuildStep::FailedError { phase: "bind", err },
	};
	let lockfile = find_lockfile(&manifest_abs, &state.root);
	let audited_dirs = match audit_static_build_scripts(&built, lockfile.as_deref()) {
		Ok(dirs) => dirs,
		Err(reason) => return BuildStep::Ready(false, RunMode::Fallback { reason }),
	};

	// 3. Decision 1 + Codex's note: verify doc-test inventory BEFORE any direct
	// test launches so a nonempty doc inventory executes the logical stage once
	// via the original single-Cargo command at full width.
	let needs_trailing_doc = state.spec.implicit_doc && state.parsed.has_implicit_doc();
	if needs_trailing_doc {
		let mut doc_list_cmd = state.parsed.doc_command();
		doc_list_cmd.extend(["--".into(), "--list".into()]);
		let doc_list_log = state.directory.join("two-phase-doc-list.log");
		let doc_code = match (|| -> Result<i32> {
			let f = OpenOptions::new()
				.create_new(true)
				.write(true)
				.open(&doc_list_log)?;
			let err = f.try_clone()?;
			run_guarded_child(
				&state.guardian,
				&state.groups,
				&doc_list_cmd,
				&state.root,
				&build_env,
				f,
				err,
				state.deadline,
				stopper,
				&mut state.cpu_user,
				&mut state.cpu_system,
			)
		})() {
			Ok(code) => code,
			Err(err) => {
				return BuildStep::FailedError {
					phase: "doc_list",
					err,
				};
			}
		};
		if doc_code != 0 {
			if let Ok(text) = fs::read(&doc_list_log) {
				let _ = fs::write(&state.log, text);
			}
			return BuildStep::FailedExit {
				code: doc_code,
				phase: "doc_list",
			};
		}
		let doc_list_text = match fs::read_to_string(&doc_list_log) {
			Ok(t) => t,
			Err(err) => {
				return BuildStep::FailedError {
					phase: "doc_list",
					err: err.into(),
				};
			}
		};
		let doc_names = parse_doc_list_names(&doc_list_text);
		if !doc_names.is_empty() {
			return BuildStep::Ready(
				false,
				RunMode::Fallback {
					reason: format!("nonempty doc-test inventory ({} tests)", doc_names.len()),
				},
			);
		}
	}

	// 4. Bind immutable executables, binaries, and shared libraries into the
	// accounted build area (never tmpfs TMPDIR), still holding the build lane.
	let bind_started = elapsed(state.final_started).max(build_ended);
	let (bound, snapshot, pkg_meta) = match (|| -> Result<_> {
		let bound_root = rune_suite::allocate_bound_copy_root(&state.root, &build_env)?;
		let snap_dir = bound_root.join(format!("{}-{}", state.name, invocation_id()));
		let snapshot = SnapshotGuard::new(bound_root);
		let (mut bound, _copied) =
			rune_suite::bind_artifacts(&built, &snap_dir, &target_dir, &profile_dir)?;
		sort_bound_tests_cargo_order(&mut bound);
		let pkg_meta = rune_suite::load_workspace_metadata(
			&manifest_abs,
			state.parsed.toolchain.as_deref(),
			&build_env,
		)?;
		Ok((bound, snapshot, pkg_meta))
	})() {
		Ok(v) => v,
		Err(err) => return BuildStep::FailedError { phase: "bind", err },
	};

	// 4B. Step 2 of the audited static-only exception: run the loader proof
	// (`readelf -d -W` with `$ORIGIN` expansion + `ldd`) on the ACTUAL bound
	// executables AND companion `CARGO_BIN_EXE_*` binaries using the exact
	// bound runtime library environment (`bound_deps_dir`), while still holding
	// the lane and inside the stage's deadline/cancellation path.
	if !audited_dirs.is_empty() {
		match verify_bound_detached_runtime_guarded(
			state,
			&bound,
			&audited_dirs,
			&build_env,
			&toolchain,
			&pkg_meta,
			&extra_env,
			stopper,
		) {
			BoundLoaderResult::Ok => {}
			BoundLoaderResult::Fallback(reason) => {
				drop(snapshot);
				return BuildStep::Ready(false, RunMode::Fallback { reason });
			}
			BoundLoaderResult::Error(err) => {
				drop(snapshot);
				return BuildStep::FailedError { phase: "bind", err };
			}
		}
	}

	// 5. Discover tests (`--list`) from the bound executables on weight 1.
	let disc_path = match (|| -> Result<PathBuf> {
		if let Some(ref out_dir) = state.suite_out {
			fs::create_dir_all(out_dir)?;
		}
		let p = match state.spec.flavor {
			StageFlavor::Direct => state.directory.join("discovery.log"),
			StageFlavor::Suite => state
				.suite_out
				.as_ref()
				.context("missing suite_out")?
				.join("0-discovery.log"),
		};
		OpenOptions::new().create_new(true).write(true).open(&p)?;
		Ok(p)
	})() {
		Ok(p) => p,
		Err(err) => {
			return BuildStep::FailedError {
				phase: "discover",
				err,
			};
		}
	};
	let list_args = state.parsed.list_args();
	let disc_stderr = disc_path.with_extension("stderr.log");
	let mut discovery = Vec::with_capacity(bound.len());
	for bt in &bound {
		let (code, offset) = match (|| -> Result<(i32, u64)> {
			rune_suite::verify_bound_artifact(bt)?;
			let offset = fs::metadata(&disc_path)?.len();
			let mut err_handle = OpenOptions::new()
				.append(true)
				.create(true)
				.open(&disc_stderr)?;
			writeln!(
				err_handle,
				"     Running {} ({})",
				bt.original.target_name,
				bt.bound_exe.display()
			)?;
			let run_env = rune_suite::test_runtime_environment(
				&build_env,
				bt,
				&toolchain,
				pkg_meta.get(&bt.original.manifest_path),
				&extra_env,
			)?;
			let mut argv = Vec::new();
			if let Some(ref r) = cfg_runner {
				argv.extend(r.iter().cloned());
			}
			argv.push(bt.bound_exe.to_string_lossy().into_owned());
			argv.extend(list_args.iter().cloned());
			let out_handle = OpenOptions::new().append(true).open(&disc_path)?;
			let code = run_guarded_child(
				&state.guardian,
				&state.groups,
				&argv,
				&bt.original.package_dir,
				&run_env,
				out_handle,
				err_handle,
				state.deadline,
				stopper,
				&mut state.cpu_user,
				&mut state.cpu_system,
			)?;
			Ok((code, offset))
		})() {
			Ok(c) => c,
			Err(err) => {
				return BuildStep::FailedError {
					phase: "discover",
					err,
				};
			}
		};
		if code != 0 {
			return BuildStep::FailedExit {
				code,
				phase: "discover",
			};
		}
		match rune_suite::read_from_offset(&disc_path, offset)
			.and_then(|text| child::libtest_discovery(&text))
		{
			Ok(names) => discovery.push(names),
			Err(err) => {
				return BuildStep::FailedError {
					phase: "discover",
					err,
				};
			}
		}
	}
	state.discovered_names = discovery.iter().flatten().cloned().collect();
	let bind_ended = elapsed(state.final_started).max(bind_started);
	state.trace.bind = Some(PhaseInterval {
		started: bind_started,
		ended: bind_ended,
		weight: 1,
	});

	let release_lane_early = state.spec.allow_early_lane_release && !needs_trailing_doc;
	state.trace.early_lane_release = release_lane_early;

	BuildStep::Ready(
		release_lane_early,
		RunMode::Direct(Box::new(DirectRun {
			bound,
			discovery,
			snapshot,
			toolchain,
			pkg_meta,
			cfg_runner,
			extra_env,
			needs_trailing_doc,
		})),
	)
}

/// Phase 2: execute either the direct bound test run or the named single-Cargo
/// fallback at exact `declared_weight` (normally 4).
pub fn execute_run_phase(
	mut prepared: PreparedRun,
	queued_at: f64,
	acquired_at: f64,
	stopper: &Stopper,
) -> RunOutcome {
	let state = &mut prepared.state;
	match prepared.mode {
		RunMode::Direct(direct) => {
			let DirectRun {
				bound,
				discovery,
				snapshot,
				toolchain,
				pkg_meta,
				cfg_runner,
				extra_env,
				needs_trailing_doc,
			} = *direct;
			let run_started = elapsed(state.final_started).max(acquired_at);
			let run_base_env = phase_env(&state.env, state.declared_weight);
			let test_log_path = match state.spec.flavor {
				StageFlavor::Direct => state.log.clone(),
				StageFlavor::Suite => state.suite_out.as_ref().unwrap().join("0-test.log"),
			};
			let run_res = (|| -> Result<i32> {
				if state.spec.flavor == StageFlavor::Suite {
					OpenOptions::new()
						.create_new(true)
						.write(true)
						.open(&test_log_path)?;
				}
				let run_args = state.parsed.run_args();
				let mut passed = 0;
				for (bt, names) in bound.iter().zip(&discovery) {
					rune_suite::verify_bound_artifact(bt)?;
					{
						let mut f = OpenOptions::new().append(true).open(&test_log_path)?;
						writeln!(
							f,
							"     Running {} ({})",
							bt.original.target_name,
							bt.bound_exe.display()
						)?;
					}
					let offset = fs::metadata(&test_log_path)?.len();
					let run_env = rune_suite::test_runtime_environment(
						&run_base_env,
						bt,
						&toolchain,
						pkg_meta.get(&bt.original.manifest_path),
						&extra_env,
					)?;
					let mut argv = Vec::new();
					if let Some(ref r) = cfg_runner {
						argv.extend(r.iter().cloned());
					}
					argv.push(bt.bound_exe.to_string_lossy().into_owned());
					argv.extend(run_args.iter().cloned());
					let out_handle = OpenOptions::new().append(true).open(&test_log_path)?;
					let err_handle = out_handle.try_clone()?;
					let code = run_guarded_child(
						&state.guardian,
						&state.groups,
						&argv,
						&bt.original.package_dir,
						&run_env,
						out_handle,
						err_handle,
						state.deadline,
						stopper,
						&mut state.cpu_user,
						&mut state.cpu_system,
					)?;
					if code != 0 {
						return Ok(code);
					}
					passed += child::libtest_passed(
						names,
						&rune_suite::read_from_offset(&test_log_path, offset)?,
					)?;
				}
				anyhow::ensure!(passed > 0, "empty executed suite");
				state.test_count = Some(passed);
				Ok(0)
			})();
			drop(snapshot);
			let run_ended = elapsed(state.final_started).max(run_started);
			state.trace.run = Some(RunInterval {
				queued: queued_at,
				queued_weight: 0,
				acquired: acquired_at,
				started: run_started,
				ended: run_ended,
				weight: state.declared_weight,
			});
			match run_res {
				Ok(0) if needs_trailing_doc => RunOutcome::NeedsDoc(Box::new(PreparedDoc {
					state: prepared.state,
					extra_env,
				})),
				Ok(code) => {
					if code != 0 {
						prepared.state.trace.failed_phase = Some("run".into());
					}
					let trace = Box::new(prepared.state.trace.clone());
					let done = finalize_stage(
						&prepared.state,
						PhaseOutcome::Exit { code, phase: "run" },
						true,
					);
					RunOutcome::Finished { done, trace }
				}
				Err(err) => {
					prepared.state.trace.failed_phase = Some("run".into());
					let trace = Box::new(prepared.state.trace.clone());
					let done = finalize_stage(
						&prepared.state,
						PhaseOutcome::Error { phase: "run", err },
						true,
					);
					RunOutcome::Finished { done, trace }
				}
			}
		}
		RunMode::Fallback { reason } => {
			let fb_started = elapsed(state.final_started).max(acquired_at);
			let fb_env = phase_env(&state.env, state.declared_weight);
			state.trace.fallback_reason = Some(reason);
			let fb_res = match state.spec.flavor {
				StageFlavor::Direct => (|| -> Result<i32> {
					// Run discovery `--list` + original single Cargo command at full width.
					let split = state.original_command.iter().position(|p| p == "--");
					let mut discovery: Vec<String> = state.original_command
						[..split.unwrap_or(state.original_command.len())]
						.to_vec();
					let tail: Vec<String> = split
						.map(|i| state.original_command[i + 1..].to_vec())
						.unwrap_or_default();
					discovery.push("--".into());
					discovery.extend(
						tail.into_iter()
							.filter(|v| !v.starts_with("--test-threads")),
					);
					discovery.push("--list".into());
					let disc_log = state.directory.join("discovery.log");
					let f = OpenOptions::new()
						.create_new(true)
						.write(true)
						.open(&disc_log)?;
					let err = File::create_new(state.directory.join("discovery.stderr.log"))?;
					let dcode = run_guarded_child(
						&state.guardian,
						&state.groups,
						&discovery,
						&state.root,
						&fb_env,
						f,
						err,
						state.deadline,
						stopper,
						&mut state.cpu_user,
						&mut state.cpu_system,
					)?;
					if dcode != 0 {
						return Ok(dcode);
					}
					state.discovered_names = discovered(&fs::read_to_string(&disc_log)?)?;
					let out_f = OpenOptions::new().append(true).open(&state.log)?;
					let err_f = out_f.try_clone()?;
					let code = run_guarded_child(
						&state.guardian,
						&state.groups,
						&state.original_command,
						&state.root,
						&fb_env,
						out_f,
						err_f,
						state.deadline,
						stopper,
						&mut state.cpu_user,
						&mut state.cpu_system,
					)?;
					if code == 0 {
						state.test_count =
							Some(executed(&String::from_utf8_lossy(&fs::read(&state.log)?))?);
					}
					Ok(code)
				})(),
				StageFlavor::Suite => (|| -> Result<i32> {
					let mut resolved = state.original_command.clone();
					if resolved[0] == stage::PROGRAM {
						resolved[0] = state.guardian.to_string_lossy().into_owned();
					}
					let out_f = OpenOptions::new().append(true).open(&state.log)?;
					let err_f = out_f.try_clone()?;
					run_guarded_child(
						&state.guardian,
						&state.groups,
						&resolved,
						&state.root,
						&fb_env,
						out_f,
						err_f,
						state.deadline,
						stopper,
						&mut state.cpu_user,
						&mut state.cpu_system,
					)
				})(),
			};
			let fb_ended = elapsed(state.final_started).max(fb_started);
			state.trace.fallback = Some(PhaseInterval {
				started: fb_started,
				ended: fb_ended,
				weight: state.declared_weight,
			});
			// For Suite fallback, `rnx-final stage suite` already published its own
			// `RESULT.json` and `CHILD.json`, so pass `publish_suite = false`.
			let publish_suite = state.spec.flavor == StageFlavor::Direct;
			let phase_outcome = match fb_res {
				Ok(code) => {
					if code != 0 {
						prepared.state.trace.failed_phase = Some("fallback".into());
					}
					PhaseOutcome::Exit {
						code,
						phase: "fallback",
					}
				}
				Err(err) => {
					prepared.state.trace.failed_phase = Some("fallback".into());
					PhaseOutcome::Error {
						phase: "fallback",
						err,
					}
				}
			};
			let trace = Box::new(prepared.state.trace.clone());
			let done = finalize_stage(&prepared.state, phase_outcome, publish_suite);
			RunOutcome::Finished { done, trace }
		}
	}
}

/// Phase 3: trailing `cargo test --doc` at weight 1 under the kept build lane
/// for the 4 implicit-doc stages whose pre-run doc inventory was empty.
pub fn execute_doc_phase(mut prepared: PreparedDoc, stopper: &Stopper) -> DocOutcome {
	let state = &mut prepared.state;
	let doc_started = elapsed(state.final_started);
	let mut doc_env = phase_env(&state.env, 1);
	for (k, v) in &prepared.extra_env {
		doc_env.insert(k.clone(), v.clone());
	}
	let doc_cmd = state.parsed.doc_command();
	let doc_log = state.directory.join("two-phase-doc-run.log");
	let doc_res = (|| -> Result<i32> {
		let f = OpenOptions::new()
			.create_new(true)
			.write(true)
			.open(&doc_log)?;
		let err = f.try_clone()?;
		let code = run_guarded_child(
			&state.guardian,
			&state.groups,
			&doc_cmd,
			&state.root,
			&doc_env,
			f,
			err,
			state.deadline,
			stopper,
			&mut state.cpu_user,
			&mut state.cpu_system,
		)?;
		let doc_text = fs::read_to_string(&doc_log).unwrap_or_default();
		let test_log_path = match state.spec.flavor {
			StageFlavor::Direct => state.log.clone(),
			StageFlavor::Suite => state.suite_out.as_ref().unwrap().join("0-test.log"),
		};
		if !doc_text.is_empty() {
			let mut dest = OpenOptions::new().append(true).open(&test_log_path)?;
			dest.write_all(doc_text.as_bytes())?;
		}
		if code != 0 {
			return Ok(code);
		}
		// Verify empty doc-test execution matches pre-run empty inventory (fail closed).
		static DOC_NONZERO: LazyLock<Regex> =
			LazyLock::new(|| Regex::new(r"test result: ok\. (\d+) passed;").unwrap());
		let doc_executed: u64 = DOC_NONZERO
			.captures_iter(&doc_text)
			.filter_map(|c| c[1].parse::<u64>().ok())
			.sum();
		if doc_executed != 0 {
			bail!(value_error(&format!(
				"unexpected nonempty doc-test execution ({doc_executed} passed) on empty-doc fast path"
			)));
		}
		Ok(0)
	})();
	let doc_ended = elapsed(state.final_started).max(doc_started);
	state.trace.doc_test = Some(PhaseInterval {
		started: doc_started,
		ended: doc_ended,
		weight: 1,
	});
	let phase_outcome = match doc_res {
		Ok(code) => {
			if code != 0 {
				state.trace.failed_phase = Some("doc_test".into());
			}
			PhaseOutcome::Exit {
				code,
				phase: "doc_test",
			}
		}
		Err(err) => {
			state.trace.failed_phase = Some("doc_test".into());
			PhaseOutcome::Error {
				phase: "doc_test",
				err,
			}
		}
	};
	let trace = state.trace.clone();
	let done = finalize_stage(state, phase_outcome, true);
	DocOutcome { done, trace }
}

/// Finalize a queued stage that was cancelled before its run or doc phase could
/// start (dropping any bound snapshot cleanly and writing a cancelled receipt
/// with `process_exit = null` since no child ran in the cancelled phase).
pub fn cancel_queued_stage(state: &StageState, reason: &str) -> (Result<Done>, TwoPhaseTrace) {
	let mut trace = state.trace.clone();
	trace.failed_phase = Some("queued".into());
	let done = finalize_stage(
		state,
		PhaseOutcome::Error {
			phase: "queued",
			err: child::raise("RuntimeError", reason),
		},
		true,
	);
	(done, trace)
}

fn credit_wait_interval(
	gaps: &mut IdleGapBreakdown,
	wait: Option<&crate::schedule::Wait>,
	dt: f64,
) {
	if dt <= 0.0 {
		return;
	}
	let Some(w) = wait else {
		gaps.handoff += dt;
		return;
	};
	let nested_borrow = w
		.evidence
		.get("nested_borrow")
		.and_then(Value::as_bool)
		.unwrap_or(false);
	let reason = w.evidence.get("reason").and_then(Value::as_str);
	match w.gate.as_str() {
		"producers" => gaps.producer += dt,
		"alone" => gaps.barrier += dt,
		"tokens" => {
			if nested_borrow {
				gaps.tokens_nested_borrow += dt;
			} else {
				gaps.tokens_owned += dt;
			}
		}
		"queued" if matches!(reason, Some("queued_run_tokens" | "queued_doc_tokens")) => {
			if nested_borrow {
				gaps.queued_run_tokens_nested_borrow += dt;
			} else {
				gaps.queued_run_tokens_owned += dt;
			}
		}
		"queued" => {
			if nested_borrow {
				gaps.tokens_nested_borrow += dt;
			} else {
				gaps.tokens_owned += dt;
			}
		}
		_ => gaps.handoff += dt,
	}
}

/// Return the exact timestamp when `wait`'s blocking condition ended (if
/// observable from `all_stages`), so a stale wait stops accruing at its gate
/// transition rather than bleeding into later sub-intervals.
fn wait_end_time(
	w: &crate::schedule::Wait,
	by_name: &BTreeMap<&str, &StageTrace>,
	prev_name: &str,
	gap_start: f64,
) -> Option<f64> {
	let reason = w.evidence.get("reason").and_then(Value::as_str);
	match w.gate.as_str() {
		"producers" | "alone" => {
			if w.behind.is_empty() {
				return None;
			}
			let mut max_end: Option<f64> = None;
			for name in &w.behind {
				let end = by_name.get(name.as_str()).and_then(|s| s.ended)?;
				max_end = Some(max_end.map_or(end, |m| m.max(end)));
			}
			max_end
		}
		"lanes" => {
			if w.behind.is_empty() {
				return None;
			}
			let mut max_rel: Option<f64> = None;
			for name in &w.behind {
				let rel = if name == prev_name {
					gap_start
				} else {
					let st = by_name.get(name.as_str())?;
					if st.name == "rune-suite" {
						st.debug_lane_released.or(st.ended)?
					} else if let Some(tp) = &st.two_phase {
						tp.lane_released.or(st.ended)?
					} else {
						st.ended?
					}
				};
				max_rel = Some(max_rel.map_or(rel, |m| m.max(rel)));
			}
			max_rel
		}
		"queued" if reason == Some("queued_run_tokens") => {
			let q_name = w.behind.first()?;
			let st = by_name.get(q_name.as_str())?;
			st.two_phase
				.as_ref()
				.and_then(|tp| {
					tp.run
						.as_ref()
						.map(|r| r.acquired)
						.or_else(|| tp.fallback.as_ref().map(|f| f.started))
				})
				.or(st.ended)
		}
		"queued" if reason == Some("queued_doc_tokens") => {
			let q_name = w.behind.first()?;
			let st = by_name.get(q_name.as_str())?;
			st.two_phase
				.as_ref()
				.and_then(|tp| tp.doc_test.as_ref().map(|d| d.started))
				.or(st.ended)
		}
		_ => None,
	}
}

/// Credit a pre-ready wait over `[from, to]` — never credits token or
/// queued-run priority waits before the writer actually became eligible.
fn credit_pre_ready_interval(
	gaps: &mut IdleGapBreakdown,
	wait: Option<&crate::schedule::Wait>,
	from: f64,
	to: f64,
	by_name: &BTreeMap<&str, &StageTrace>,
	prev_name: &str,
	gap_start: f64,
) {
	if to <= from {
		return;
	}
	let Some(w) = wait else {
		gaps.no_ready_writer += to - from;
		return;
	};
	let end_t = wait_end_time(w, by_name, prev_name, gap_start)
		.map(|t| t.clamp(from, to))
		.unwrap_or(to);
	let active_dt = (end_t - from).max(0.0);
	let rem_dt = (to - end_t).max(0.0);
	match w.gate.as_str() {
		"producers" => gaps.producer += active_dt,
		"alone" => gaps.barrier += active_dt,
		// Another lane (e.g. jupyter) or ineligible wait before readiness ->
		// the root writer is not ready to start even if tokens were free.
		_ => gaps.no_ready_writer += active_dt,
	}
	gaps.no_ready_writer += rem_dt;
}

/// Credit an eligible (post-ready) wait over `[from, to]`, stopping accrual at
/// the wait's gate transition timestamp so stale waits never bleed into handoff.
fn credit_eligible_interval(
	gaps: &mut IdleGapBreakdown,
	wait: Option<&crate::schedule::Wait>,
	from: f64,
	to: f64,
	by_name: &BTreeMap<&str, &StageTrace>,
	prev_name: &str,
	gap_start: f64,
) {
	if to <= from {
		return;
	}
	let Some(w) = wait else {
		gaps.handoff += to - from;
		return;
	};
	let end_t = wait_end_time(w, by_name, prev_name, gap_start)
		.map(|t| t.clamp(from, to))
		.unwrap_or(to);
	let active_dt = (end_t - from).max(0.0);
	let rem_dt = (to - end_t).max(0.0);
	credit_wait_interval(gaps, Some(w), active_dt);
	gaps.handoff += rem_dt;
}

/// Partition one idle gap `[gap_start, gap_end]` between consecutive root-lane
/// writers `prev_name` and `next` strictly using timestamped wait intervals and
/// gate transition end times (never inferring a whole gap from a single wait,
/// and never crediting queued-token priority before the writer became eligible).
fn partition_root_lane_gap(
	gaps: &mut IdleGapBreakdown,
	gap_start: f64,
	gap_end: f64,
	prev_name: &str,
	next: &StageTrace,
	by_name: &BTreeMap<&str, &StageTrace>,
) {
	if gap_end <= gap_start {
		return;
	}
	// Ignore `"lanes"` waits behind `prev_name` once `prev_name` released at `gap_start`.
	let relevant_wait = |w: &crate::schedule::Wait| -> bool {
		!(w.gate == "lanes" && w.behind.iter().any(|b| b == prev_name))
	};
	let mut cursor = gap_start;

	// 1. Pre-ready sub-interval `[gap_start, min(next.ready, gap_end)]`:
	//    only producer, alone barrier, or ineligible (`no_ready_writer`, e.g.
	//    another lane like jupyter) can accrue here — never token/queue waits.
	let pre_end = match next.ready {
		Some(ready_at) if ready_at > gap_start => ready_at.min(gap_end),
		None => gap_end,
		_ => gap_start,
	};
	if pre_end > cursor {
		let pre_waits: Vec<&crate::schedule::Wait> = next
			.waits
			.iter()
			.filter(|w| {
				w.at <= pre_end
					&& relevant_wait(w)
					&& matches!(w.gate.as_str(), "producers" | "lanes" | "alone")
			})
			.collect();
		let start_pre = cursor;
		let mut active: Option<&crate::schedule::Wait> =
			pre_waits.iter().rev().find(|w| w.at <= start_pre).copied();
		for w in pre_waits
			.into_iter()
			.filter(|w| w.at > start_pre && w.at < pre_end)
		{
			credit_pre_ready_interval(gaps, active, cursor, w.at, by_name, prev_name, gap_start);
			cursor = w.at;
			active = Some(w);
		}
		credit_pre_ready_interval(gaps, active, cursor, pre_end, by_name, prev_name, gap_start);
		cursor = pre_end;
	}

	if cursor >= gap_end {
		return;
	}

	// 2. Eligible sub-interval `[cursor, gap_end]` (at and after `next.ready`):
	//    partition across all waits at/after eligibility and end each active
	//    wait at its gate transition timestamp.
	let start_post = cursor;
	let mut active: Option<&crate::schedule::Wait> = next
		.waits
		.iter()
		.rev()
		.find(|w| w.at <= start_post && relevant_wait(w))
		.filter(|w| {
			// A pre-ready ineligibility wait (`producers`/`lanes`/`alone`) ended
			// by `next.ready`; do not carry it past readiness.
			!matches!(w.gate.as_str(), "producers" | "lanes" | "alone")
		});
	for w in next
		.waits
		.iter()
		.filter(|w| w.at > start_post && w.at < gap_end && relevant_wait(w))
	{
		credit_eligible_interval(gaps, active, cursor, w.at, by_name, prev_name, gap_start);
		cursor = w.at;
		active = Some(w);
	}
	credit_eligible_interval(gaps, active, cursor, gap_end, by_name, prev_name, gap_start);
}

/// Compute ADR 0409 Decision 6 schedule summary metrics from the completed
/// stage traces, planned lanes, and declared weights, strictly separating
/// compile-only excess from whole-phase reservation bounds.
pub fn compute_schedule_metrics(
	stages: &[StageTrace],
	plan: &[Resources],
	weights: &[usize],
	root_debug_lane: Option<&str>,
) -> ScheduleMetrics {
	let mut tp_compile_excess = 0.0;
	let mut tp_fb_whole_bound = 0.0;
	let mut fb_count = 0usize;
	let mut single_phase_whole_bound = 0.0;

	for (idx, tr) in stages.iter().enumerate() {
		let wt = weights.get(idx).copied().unwrap_or(1);
		if tr.name == "rune-suite" || plan.get(idx).is_some_and(|r| r.contains(ALONE)) {
			continue;
		}
		if let Some(tp) = &tr.two_phase {
			if let Some(b) = &tp.build {
				tp_compile_excess +=
					(b.weight.saturating_sub(1) as f64) * (b.ended - b.started).max(0.0);
			}
			if let Some(bi) = &tp.bind {
				tp_compile_excess +=
					(bi.weight.saturating_sub(1) as f64) * (bi.ended - bi.started).max(0.0);
			}
			if let Some(doc) = &tp.doc_test {
				tp_compile_excess +=
					(doc.weight.saturating_sub(1) as f64) * (doc.ended - doc.started).max(0.0);
			}
			if let Some(fb) = &tp.fallback {
				tp_fb_whole_bound +=
					(fb.weight.saturating_sub(1) as f64) * (fb.ended - fb.started).max(0.0);
				fb_count += 1;
			}
		} else if wt > 1
			&& let (Some(st), Some(en)) = (tr.started, tr.ended)
		{
			// Single-phase weight>1 stage (`root-tests`, `polars-suite`, `final-controls`,
			// `engine-image-controls`, `controller-controls`): explicitly tracked as a
			// whole-stage reservation upper bound and compared against the identical
			// 0408 FINAL-v1 whole-stage bound (`2,030.2` token-s), never mixed into
			// compile-only excess.
			single_phase_whole_bound += (wt.saturating_sub(1) as f64) * (en - st).max(0.0);
		}
	}

	// Root target/debug writer occupancy and interval-bound idle gaps.
	let root_summary = root_debug_lane.and_then(|lane_key| {
		let mut writers: Vec<(f64, f64, usize)> = Vec::new();
		for (idx, tr) in stages.iter().enumerate() {
			if !plan.get(idx).is_some_and(|r| r.contains(lane_key)) {
				continue;
			}
			let Some(st) = tr.started else { continue };
			let en = if tr.name == "rune-suite" {
				tr.debug_lane_released.or(tr.ended)
			} else if let Some(tp) = &tr.two_phase {
				tp.lane_released.or(tr.ended)
			} else {
				tr.ended
			};
			let Some(en) = en else { continue };
			writers.push((st, en.max(st), idx));
		}
		if writers.is_empty() {
			return None;
		}
		writers.sort_by(|a, b| a.0.total_cmp(&b.0));
		let span_start = writers[0].0;
		let span_end = writers.iter().map(|w| w.1).fold(span_start, f64::max);
		let span = (span_end - span_start).max(0.0);
		let by_name: BTreeMap<&str, &StageTrace> =
			stages.iter().map(|s| (s.name.as_str(), s)).collect();
		let mut occ = 0.0;
		let mut gaps = IdleGapBreakdown::default();
		let mut prev: Option<(f64, String)> = None;
		let mut names = Vec::with_capacity(writers.len());
		for &(st, en, idx) in &writers {
			names.push(stages[idx].name.clone());
			occ += (en - st).max(0.0);
			if let Some((pe, ref prev_name)) = prev
				&& st > pe
			{
				partition_root_lane_gap(&mut gaps, pe, st, prev_name, &stages[idx], &by_name);
			}
			prev = match prev {
				Some((pe, pname)) if pe >= en => Some((pe, pname)),
				_ => Some((en, stages[idx].name.clone())),
			};
		}
		let idle = (span - occ).max(0.0);
		Some(RootLaneSummary {
			span_seconds: span,
			writer_occupancy_seconds: occ,
			idle_gap_seconds: idle,
			idle_gaps: gaps,
			writers: names,
		})
	});

	// Last required (non-ALONE) stage clearing the alone barrier.
	let mut last_req: Option<(String, f64)> = None;
	for (idx, tr) in stages.iter().enumerate() {
		if plan.get(idx).is_some_and(|r| r.contains(ALONE)) {
			continue;
		}
		if let Some(en) = tr.ended
			&& last_req.as_ref().is_none_or(|(_, t)| en > *t)
		{
			last_req = Some((tr.name.clone(), en));
		}
	}

	ScheduleMetrics {
		excess_reservation: ExcessReservationSummary {
			two_phase_compile_excess_token_seconds: tp_compile_excess,
			baseline_0408_two_phase_compile_excess_token_seconds:
				BASELINE_0408_TWO_PHASE_EXCESS_TOKEN_SECONDS,
			two_phase_fallback_whole_stage_bound_token_seconds: tp_fb_whole_bound,
			fallback_count: fb_count,
			single_phase_whole_stage_bound_token_seconds: single_phase_whole_bound,
			baseline_0408_single_phase_whole_stage_bound_token_seconds:
				BASELINE_0408_SINGLE_PHASE_WHOLE_STAGE_BOUND_TOKEN_SECONDS,
			baseline_0408_all_non_rune_suite_compile_excess_token_seconds:
				BASELINE_0408_ALL_NON_RUNE_SUITE_EXCESS_TOKEN_SECONDS,
		},
		root_debug_lane: root_summary,
		last_required_stage: last_req.as_ref().map(|(n, _)| n.clone()),
		last_required_cleared_at: last_req.map(|(_, t)| t),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn loader_proof_rejects_empty_transcripts_and_cwd_relative_runpaths() {
		let exe = Path::new("/tmp/rnx-unit/bin/app");
		let audited = [PathBuf::from("/tmp/rnx-unit/audited")];

		// Empty transcripts must never certify an empty dependency graph.
		assert!(
			check_readelf_output(exe, "", &audited)
				.unwrap_err()
				.contains("empty readelf transcript")
		);
		assert!(
			check_readelf_output(exe, "   \n\t ", &audited)
				.unwrap_err()
				.contains("empty readelf transcript")
		);
		assert!(
			check_ldd_output(exe, 0, "", &audited)
				.unwrap_err()
				.contains("empty ldd transcript")
		);
		assert!(
			check_ldd_output(exe, 0, "  \n ", &audited)
				.unwrap_err()
				.contains("empty ldd transcript")
		);

		// Empty RUNPATH or empty colon-separated component (glibc cwd `.`).
		for bad in [
			" 0x000000000000001d (RUNPATH) Library runpath: []\n",
			" 0x000000000000001d (RUNPATH) Library runpath: [:/usr/lib]\n",
			" 0x000000000000001d (RUNPATH) Library runpath: [/usr/lib:]\n",
			" 0x000000000000001d (RUNPATH) Library runpath: [/usr/lib::/lib]\n",
		] {
			let err = check_readelf_output(exe, bad, &audited).unwrap_err();
			assert!(
				err.contains("empty (cwd-relative)"),
				"expected empty component error for {bad:?}, got: {err}"
			);
		}

		// Bare cwd-relative RUNPATH entries fail closed (only $ORIGIN expands against exe_dir).
		for bad in [
			" 0x000000000000001d (RUNPATH) Library runpath: [.]\n",
			" 0x000000000000001d (RUNPATH) Library runpath: [relative/lib]\n",
			" 0x000000000000001d (RUNPATH) Library runpath: [../safe]\n",
		] {
			let err = check_readelf_output(exe, bad, &audited).unwrap_err();
			assert!(
				err.contains("cwd-relative RPATH/RUNPATH"),
				"expected cwd-relative error for {bad:?}, got: {err}"
			);
		}

		// Unexpanded dynamic token fails closed.
		let err = check_readelf_output(
			exe,
			" 0x000000000000001d (RUNPATH) Library runpath: [$LIB/foo]\n",
			&audited,
		)
		.unwrap_err();
		assert!(err.contains("unexpanded dynamic string token"), "{err}");

		// `$ORIGIN` into audited dir fails closed; `$ORIGIN` into safe dir passes.
		let err = check_readelf_output(
			exe,
			" 0x000000000000001d (RUNPATH) Library runpath: [$ORIGIN/../audited]\n",
			&audited,
		)
		.unwrap_err();
		assert!(err.contains("audited build dir"), "{err}");

		check_readelf_output(
			exe,
			" 0x000000000000001d (RUNPATH) Library runpath: [$ORIGIN/../safe]\n",
			&audited,
		)
		.expect("$ORIGIN outside audited dir should pass");
	}
}
