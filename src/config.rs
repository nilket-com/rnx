//! One bounded, in-memory Rune evaluation for presentation settings.
use crate::presentation::{Colour, Mode};
use rune::{Context, Source, Sources};
use std::io::Read;
use std::path::{Path, PathBuf};
const SOURCE_CAP: usize = 64 * 1024;
const BUDGET: usize = 100_000;
pub const ROLES: [&str; 8] = [
	"keyword",
	"string",
	"number",
	"comment",
	"prompt_number",
	"error",
	"result_number",
	"prompt_frame",
];
#[derive(Default)]
pub struct Settings {
	pub mode: Option<Mode>,
	pub splash: Option<bool>,
	pub palette: [Option<Colour>; 8],
}
fn variable(name: &str) -> Result<Option<String>, String> {
	std::env::var_os(name)
		.filter(|s| !s.is_empty())
		.map(|s| {
			s.into_string()
				.map_err(|s| format!("{name} is not Unicode: {s:?}"))
		})
		.transpose()
}
fn absolute(name: &str, value: String) -> Result<PathBuf, String> {
	let path = PathBuf::from(value);
	if path.is_absolute() {
		Ok(path)
	} else {
		Err(format!(
			"{name} must be an absolute path: {}",
			path.display()
		))
	}
}
fn location() -> Result<Option<PathBuf>, String> {
	if let Some(value) = variable("RNX_CONFIG")? {
		return absolute("RNX_CONFIG", value).map(Some);
	}
	#[cfg(unix)]
	let base = {
		let xdg = variable("XDG_CONFIG_HOME")?
			.map(PathBuf::from)
			.filter(|p| p.is_absolute());
		if xdg.is_some() {
			xdg
		} else {
			variable("HOME")?
				.map(|s| absolute("HOME", s).map(|p| p.join(".config")))
				.transpose()?
		}
	};
	#[cfg(windows)]
	let base = match variable("APPDATA")? {
		Some(s) => Some(absolute("APPDATA", s)?),
		None => variable("LOCALAPPDATA")?
			.map(|s| absolute("LOCALAPPDATA", s))
			.transpose()?,
	};
	Ok(base.map(|p| p.join("rnx/config.rn")))
}
fn warning(path: &Path, reason: &str) {
	eprintln!(
		"rnx: config `{}`: {}",
		crate::format::terminal_safe(&path.to_string_lossy()),
		crate::format::terminal_safe(reason)
	);
}
// Test-support counts actual attempts at the open boundary, not just evaluation.
// The guard is created before command dispatch, so fast-path returns report zero.
#[cfg(feature = "test-support")]
static READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "test-support")]
pub struct ReadReport;
#[cfg(feature = "test-support")]
impl Drop for ReadReport {
	fn drop(&mut self) {
		report_reads();
	}
}
#[cfg(feature = "test-support")]
pub fn report_reads() {
	if let Some(path) = std::env::var_os("RNX_TEST_CONFIG_READS") {
		let _ = std::fs::write(
			path,
			READS.load(std::sync::atomic::Ordering::Relaxed).to_string(),
		);
	}
}
pub fn load() -> Settings {
	let path = match location() {
		Ok(Some(path)) => path,
		Ok(None) => return Settings::default(),
		Err(reason) => {
			warning(Path::new("discovery"), &reason);
			return Settings::default();
		}
	};
	#[cfg(feature = "test-support")]
	READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
	let file = match crate::fs::regular(&path) {
		Ok(file) => file,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
		Err(e) => {
			warning(&path, &e.to_string());
			return Settings::default();
		}
	};
	let read = || -> Result<String, String> {
		let mut bytes = Vec::new();
		file.take((SOURCE_CAP + 1) as u64)
			.read_to_end(&mut bytes)
			.map_err(|e| e.to_string())?;
		if bytes.len() > SOURCE_CAP {
			return Err("source exceeds the 64 KiB limit".into());
		}
		String::from_utf8(bytes).map_err(|e| format!("source is not UTF-8: {e}"))
	};
	let source = match read() {
		Ok(s) => s,
		Err(e) => {
			warning(&path, &e);
			return Settings::default();
		}
	};
	// Only a blank file is silent: explicit () remains a shape refusal.
	if source.trim().is_empty() {
		return Settings::default();
	}
	match evaluate(&source) {
		Ok((settings, warnings)) => {
			for message in warnings {
				warning(&path, &message);
			}
			settings
		}
		Err(message) => {
			warning(&path, &message);
			Settings::default()
		}
	}
}
pub(crate) fn evaluate(source: &str) -> Result<(Settings, Vec<String>), String> {
	execution::evaluate(source, true)
}
mod execution;

struct ConfigNode<'v, 's>(rune::execution::heap::ValueView<'v, 's>);
impl ConfigNode<'_, '_> {
	fn string<T>(&self, parse: impl FnOnce(&str) -> Option<T>) -> Option<T> {
		match self.0.kind().ok()? {
			rune::execution::heap::ViewKind::String(text) => parse(text),
			_ => None,
		}
	}
	fn boolean(&self) -> Option<bool> {
		match self.0.kind().ok()? {
			rune::execution::heap::ViewKind::Scalar(rune::execution::value::Scalar::Bool(
				value,
			)) => Some(value),
			_ => None,
		}
	}
	fn fields(&self) -> Result<Vec<(String, Self)>, ()> {
		let rune::execution::heap::ViewKind::Object { len } = self.0.kind().map_err(|_| ())? else {
			return Err(());
		};
		let mut fields = Vec::with_capacity(len);
		for index in 0..len {
			fields.push((
				self.0.field_name(index).map_err(|_| ())?.to_owned(),
				Self(self.0.child(index).map_err(|_| ())?),
			));
		}
		fields.sort_by(|a, b| a.0.cmp(&b.0));
		Ok(fields)
	}
}
fn settings(value: ConfigNode<'_, '_>) -> Result<(Settings, Vec<String>), String> {
	let entries = value
		.fields()
		.map_err(|_| "config must return an object".to_owned())?;
	let mut settings = Settings::default();
	let mut warnings = Vec::new();
	for (key, value) in entries {
		match key.as_str() {
			"color" => match value.string(Mode::parse) {
				Some(mode) => settings.mode = Some(mode),
				None => warnings.push("color must be auto, always, or never".into()),
			},
			"splash" => match value.boolean() {
				Some(value) => settings.splash = Some(value),
				None => warnings.push("splash must be a boolean".into()),
			},
			"palette" => match value.fields() {
				Ok(entries) => {
					for (role, value) in entries {
						match ROLES.iter().position(|&r| r == role.as_str()) {
							Some(index) => match value.string(Colour::parse) {
								Some(colour) => settings.palette[index] = Some(colour),
								None => warnings.push(format!(
									"palette.{role} must be #rrggbb or an ANSI colour name"
								)),
							},
							None => warnings.push(format!("unknown setting palette.{role}")),
						}
					}
				}
				Err(()) => warnings.push("palette must be an object".into()),
			},
			_ => warnings.push(format!("unknown setting {key}")),
		}
	}
	Ok((settings, warnings))
}

#[cfg(test)]
mod tests {
	fn shown(result: Result<(Settings, Vec<String>), String>) -> serde_json::Value {
		let mut shown = serde_json::Map::new();
		match result {
			Err(error) => drop(shown.insert("error".into(), error.into())),
			Ok((settings, warnings)) => {
				if settings.mode.is_some() {
					shown.insert("mode".into(), format!("{:?}", settings.mode).into());
				}
				if let Some(splash) = settings.splash {
					shown.insert("splash".into(), splash.into());
				}
				if settings.palette.iter().any(Option::is_some) {
					let palette = settings.palette.iter().map(|c| format!("{c:?}"));
					shown.insert("palette".into(), palette.collect::<Vec<_>>().into());
				}
				if !warnings.is_empty() {
					shown.insert("warnings".into(), warnings.into());
				}
			}
		}
		shown.into()
	}

	/// Settings, warnings and messages, recorded from the published program where
	/// it had them. A function that the engine gains changes its row.
	#[test]
	fn recorded_settings_files_keep_their_results() {
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(include_str!("../tests/fixtures/settings_files.json")).unwrap();
		assert_eq!(rows.len(), 1034);
		for row in rows {
			for native in [false, true] {
				let result = shown(execution::evaluate(row["source"].as_str().unwrap(), native));
				assert_eq!(result, row["expected"], "{}, native {native}", row["name"]);
			}
		}
	}

	#[test]
	fn long_sources_keep_their_lines_and_limits() {
		let splash = "#{splash:true}";
		let lets = (0..3000)
			.map(|i| format!("let a{i}={i};"))
			.collect::<String>();
		let functions = (0..1500)
			.map(|i| format!("fn f{i}(){{{i}}}\n"))
			.collect::<String>();
		let fields = (0..3000).map(|i| format!("k{i}:{i},")).collect::<String>();
		for source in [
			format!("{lets}{splash}"),
			format!("{functions}{splash}"),
			format!("let o=#{{{fields}}}; {splash}"),
			format!("//{}\n{splash}", "x".repeat(SOURCE_CAP - splash.len() - 3)),
		] {
			let (settings, warnings) = evaluate(&source).unwrap();
			assert_eq!((settings.splash, warnings), (Some(true), Vec::new()));
		}
		for (before, line) in [("\n".repeat(4000), 4001), (" ".repeat(5000), 1)] {
			assert_eq!(
				evaluate(&format!("{before}nope")).err().unwrap(),
				format!("cannot compile config at line {line}: No local variable `nope`")
			);
		}
	}

	#[test]
	fn a_refused_form_is_named_with_its_line_and_a_short_quote() {
		for (source, expected) in [
			(
				"let a=1;\n\"Red\"\n\t.trim()\n\t.parse::<u64>();",
				"cannot run config at line 2: this method call cannot be used in a config yet: `\"Red\" .trim() .parse::<u64>()`; using the default settings",
			),
			(
				"\"0123456789012345678901234567890123456789012345678901234567890123456789\".parse::<u64>()",
				"cannot run config at line 1: this method call cannot be used in a config yet: `…67890123456789012345678901234567890123456789\".parse::<u64>()`; using the default settings",
			),
			(
				"let q=1; q = 2; 1 += 2;",
				"cannot compile config at line 1: Cannot assign to expression",
			),
		] {
			assert_eq!(evaluate(source).err().unwrap(), expected, "{source}");
		}
	}
	#[test]
	fn extension_in_a_serving_context_is_absent_from_settings() {
		let mut serving = rune::Context::with_default_modules().unwrap();
		let mut module = rune::Module::with_crate("fixture").unwrap();
		module.function("answer", || 42i64).build().unwrap();
		serving.install(module).unwrap();
		let source = "pub fn main() { fixture::answer() }";
		let mut sources = rune::Sources::new();
		sources
			.insert(rune::Source::memory(source).unwrap())
			.unwrap();
		assert!(
			rune::prepare(&mut sources)
				.with_context(&serving)
				.build()
				.is_ok()
		);
		let error = super::evaluate(source).err().unwrap();
		assert!(error.contains("fixture"), "{error}");
	}

	use super::*;
	#[test]
	fn every_colour_name_and_rgb_value_is_validated_before_emission() {
		for (i, name) in [
			"black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
		]
		.iter()
		.enumerate()
		{
			assert_eq!(Colour::parse(name), Some(Colour::Ansi(30 + i as u8)));
			assert_eq!(
				Colour::parse(&format!("bright-{name}")),
				Some(Colour::Ansi(90 + i as u8))
			);
		}
		assert_eq!(Colour::parse("#Ab12fF"), Some(Colour::Rgb(171, 18, 255)));
		for invalid in [
			"#123",
			"#1234567",
			"#１２",
			"red\x1b[2J",
			"#gg0000",
			"bold red",
		] {
			assert_eq!(Colour::parse(invalid), None);
		}
	}
}
