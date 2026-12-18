//! Build with rustc --edition 2024 tools/column/morsels.rs, then run from
//! the clean repository root with a new, absolute scratch directory.
//! Run the resulting wall, observe and count executables in separate processes.
use std::{fs, path::Path, process::Command};

#[cfg(not(test))]
#[path = "observe_morsels.rs"]
pub mod observe_morsels;
#[cfg(test)]
use crate::observe_morsels;

pub fn median(mut v: Vec<f64>) -> f64 {
	assert!(!v.is_empty() && v.iter().all(|x| x.is_finite() && *x > 0.));
	v.sort_by(f64::total_cmp);
	(v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.
}

pub fn radii(samples: &[(u64, u64)]) -> f64 {
	assert_eq!(samples.len(), 12);
	samples
		.iter()
		.map(|&(a, b)| {
			assert!(a > 0 && b > 0);
			(b as f64 / a as f64).ln().abs()
		})
		.fold(0., f64::max)
}

fn run(c: &mut Command) -> String {
	eprintln!("{c:?}");
	let result = c.output().unwrap();
	assert!(
		result.status.success(),
		"{c:?} {}",
		String::from_utf8_lossy(&result.stderr)
	);
	String::from_utf8(result.stdout).unwrap()
}

// Standalone wrapper provides the feature wiring without changing either workspace.
const ROOT: &str = r#"
#[cfg(all(feature="count",feature="observe"))]
compile_error!("use isolated passes");
pub use rune;
#[path="@root/adapters/polars/tests/column/morsels.rs"]pub mod morsels;
#[path="@root/tools/column/morsel_probe.rs"]pub mod morsel_probe;
#[path="@root/tools/column/narrow_probe.rs"]pub mod narrow_probe;
#[path="@root/tools/column/morsel_checks.rs"]pub mod morsel_checks;
#[path="@root/tools/column/morsels.rs"]pub mod measurement;
#[path="@root/tools/column/observe_morsels.rs"]pub mod observe_morsels;
#[cfg(feature="count")]
#[global_allocator]
static COUNTER:morsel_probe::Counter=morsel_probe::Counter;
fn main(){
 let mode=std::env::args().nth(1).unwrap();
 match mode.as_str(){
 #[cfg(feature="count")] "narrow-count"=>narrow_probe::count(),
 #[cfg(feature="observe")] "narrow-observe"=>{rune::execution::column::observe::install(Some(morsel_checks::receive));narrow_probe::observe()},
 #[cfg(not(any(feature="count",feature="observe")))] "narrow-wall"=>narrow_probe::wall(),
 "offline"=>morsel_checks::offline(std::path::Path::new("@root")),
 "validate"=>morsel_probe::validate(),
 #[cfg(feature="count")]
 "count"=>morsel_probe::count(),
 #[cfg(feature="observe")]
 "observe"=>{rune::execution::column::observe::install(Some(morsel_checks::receive));morsel_probe::observe()},
 #[cfg(not(any(feature="count",feature="observe")))]
 "wall"=>morsel_probe::wall(),
 _=>panic!("unsupported mode")
 }
}
"#;

pub fn setup(root: &Path, out: &Path) {
	assert!(out.is_absolute() && !out.starts_with(root));
	assert!(run(Command::new("git").args(["status", "--porcelain"])).is_empty());
	fs::create_dir(out).unwrap();
	let copy = out.join("observed");
	let diff = out.join("observer.diff");
	observe_morsels::stage(root, &copy, &diff);
	fs::write(
		out.join("observer.sha256"),
		run(Command::new("sha256sum").arg(diff)),
	)
	.unwrap();
	for name in ["wall", "count", "observe"] {
		let dir = out.join(name);
		fs::create_dir(&dir).unwrap();
		let tree = if name == "observe" {
			copy.as_path()
		} else {
			root
		};
		let base = tree.to_str().unwrap();
		assert!(!base.contains(['"', '\\', '\n']));
		let features = if name == "observe" {
			"observe = [\"rune/morsel-observe\"]"
		} else {
			"observe = []"
		};
		fs::write(dir.join("Cargo.toml"),format!(r#"[package]
name="morsel-probe"
version="0.0.0"
edition="2024"
[workspace]
[[bin]]
name="morsel-probe"
path="main.rs"
[features]
default=[]
count=[]
{features}
[dependencies]
rune={{path="{base}/rune/crates/rune",default-features=false,features=["execution","fmt","native-code"]}}
polars-arrow={{version="=0.55.2",default-features=false}}
serde_json="1"
[profile.release]
opt-level=3
incremental=false
"#)).unwrap();
		fs::write(dir.join("main.rs"), ROOT.replace("@root", base)).unwrap();
		let lock = root.join("adapters/polars/Cargo.lock");
		fs::copy(&lock, dir.join("Cargo.lock")).unwrap();
		let cargo = |verb: &str| {
			let mut c = Command::new("cargo");
			c.current_dir(&dir)
				.args([verb, "--offline", "--manifest-path", "Cargo.toml"])
				.env("CARGO_TARGET_DIR", out.join("target"))
				.env_remove("CARGO_ENCODED_RUSTFLAGS")
				.env("RUSTFLAGS", "-C target-cpu=x86-64");
			if name != "wall" {
				c.args(["--features", name]);
			}
			c
		};
		let metadata = run(cargo("metadata").args(["--format-version", "1"]));
		fs::write(dir.join("metadata.json"), metadata).unwrap();
		let original = fs::read_to_string(lock).unwrap();
		let packages = |s: &str| {
			s.split("[[package]]")
				.skip(1)
				.map(|p| p.split("dependencies =").next().unwrap().trim().to_owned())
				.collect::<std::collections::BTreeSet<_>>()
		};
		let after = packages(&fs::read_to_string(dir.join("Cargo.lock")).unwrap());
		let before = packages(&original);
		let delta: Vec<_> = after.difference(&before).collect();
		assert_eq!(delta, ["name = \"morsel-probe\"\nversion = \"0.0.0\""]);
		let graph = run(cargo("tree").args([
			"--locked", "-e", "features", "--prefix", "none", "-f", "{p} {f}",
		]));
		assert_eq!(graph.contains("morsel-observe"), name == "observe");
		fs::write(dir.join("features.txt"), graph).unwrap();
		let result = run(cargo("build").args([
			"--release",
			"--locked",
			"--message-format=json-render-diagnostics",
		]));
		fs::write(dir.join("build.jsonl"), result).unwrap();
		let bin = out.join("target/release/morsel-probe");
		let deps = fs::read_to_string(bin.with_extension("d")).unwrap();
		for file in [
			"tools/column/morsel_probe.rs",
			"adapters/polars/tests/column/morsels.rs",
			"rune/crates/rune/src/execution/column/run.rs",
		] {
			assert!(deps.contains(tree.join(file).to_str().unwrap()), "{file}");
		}
		fs::write(dir.join("probe.d"), deps).unwrap();
		fs::copy(bin, dir.join("probe")).unwrap();
		fs::write(
			dir.join("SHA256SUMS"),
			run(Command::new("sha256sum").current_dir(&dir).args([
				"probe",
				"Cargo.lock",
				"Cargo.toml",
				"main.rs",
				"probe.d",
				"features.txt",
				"build.jsonl",
				"metadata.json",
			])),
		)
		.unwrap();
	}
}

#[cfg(not(test))]
pub fn main() {
	let out = std::env::args_os().nth(1).expect("new scratch directory");
	setup(&std::env::current_dir().unwrap(), Path::new(&out));
}
