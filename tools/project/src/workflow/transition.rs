//! Private describe/prepare protocol. No public CLI spelling and no Rune execution.
use super::*;
use crate::{catalog, dep_wire as protocol};
use std::io::Read;
pub(super) const CARRIER: &str = "RNX_INTERNAL_SESSION_V1";
fn text(p: &Path) -> Result<String, String> {
	p.to_str()
		.map(str::to_owned)
		.ok_or("non-Unicode transition path".into())
}
fn recipe(m: &Manifest) -> Result<String, String> {
	Ok(hash(&wire::encode(&(
		&m.runtime,
		&m.executable,
		&m.native,
	))?))
}
fn roster(m: &Manifest) -> String {
	m.native.keys().cloned().collect::<Vec<_>>().join("\n")
}
pub(super) fn association(
	p: &Project,
	lock: &Lock,
	checked: &artifact::Checked,
	digest: &str,
) -> Result<String, String> {
	association_values(
		p,
		recipe(&lock.declarations)?,
		roster(&lock.declarations),
		checked,
		digest,
	)
}
pub(super) fn git_association(
	p: &Project,
	lock: &crate::schemas::Lock,
	checked: &artifact::Checked,
	digest: &str,
) -> Result<String, String> {
	association_values(
		p,
		git_recipe(&lock.declarations)?,
		lock.declarations
			.native
			.keys()
			.cloned()
			.collect::<Vec<_>>()
			.join("\n"),
		checked,
		digest,
	)
}
fn git_recipe(m: &crate::schemas::Declaration) -> Result<String, String> {
	Ok(hash(&wire::encode(&(
		&m.runtime,
		&m.executable,
		&m.native,
	))?))
}
fn association_values(
	p: &Project,
	recipe: String,
	roster: String,
	checked: &artifact::Checked,
	digest: &str,
) -> Result<String, String> {
	let fields = protocol::Fields::from([
		(1, text(&p.manifest)?),
		(
			2,
			text(
				&std::env::current_exe()
					.map_err(err)?
					.canonicalize()
					.map_err(err)?,
			)?,
		),
		(3, recipe),
		(4, roster),
		(5, digest.into()),
		(6, text(checked.path())?),
	]);
	let encoded = protocol::hex(&protocol::encode(7, &fields)?);
	protocol::capsule(&encoded)?;
	Ok(encoded)
}
impl Project {
	// Describe must not create a command lock, .rnx, map or receipt refresh.
	fn inspect(path: &Path) -> Result<Self, String> {
		let manifest = path.canonicalize().map_err(err)?;
		let base = manifest
			.parent()
			.ok_or("manifest has no parent")?
			.to_owned();
		let dot = base.join(".rnx");
		Ok(Self {
			manifest,
			base,
			dot: dot.clone(),
			stage: dot.join("assembly"),
			_guard: None,
		})
	}
}
fn validate_association(
	p: &Project,
	capsule: &str,
	executable: &str,
	installed: &str,
) -> Result<(), String> {
	let a = protocol::capsule(capsule)?;
	let (current, locked, roster, checked, digest) = if p.new_lock()? {
		let (lock, bytes) = p.read_git_lock()?;
		let current = crate::schemas::Declaration::read(&p.manifest)?;
		let (checked, digest) = p.git_checked_artifact(&lock, &bytes, false, false)?;
		(
			git_recipe(&current)?,
			git_recipe(&lock.declarations)?,
			current
				.native
				.keys()
				.cloned()
				.collect::<Vec<_>>()
				.join("\n"),
			checked,
			digest,
		)
	} else {
		let (lock, bytes) = p.read_lock()?;
		let current = Manifest::read(&p.manifest)?;
		let (checked, digest) = p.checked_artifact(&lock, &bytes, false, false)?;
		(
			recipe(&current)?,
			recipe(&lock.declarations)?,
			roster(&current),
			checked,
			digest,
		)
	};
	if a[&1] != text(&p.manifest)? || a[&3] != current || a[&3] != locked {
		return Err("session association declarations changed; reopen the project session".into());
	}
	if a[&4] != installed || a[&4] != roster {
		return Err(
			"session association extension roster mismatch; reopen the project session".into(),
		);
	}

	if a[&5] != digest
		|| a[&6] != text(checked.path())?
		|| Path::new(executable).canonicalize().map_err(err)?
			!= checked.path().canonicalize().map_err(err)?
	{
		return Err("session association executable mismatch; reopen the project session".into());
	}
	Ok(())
}
struct Description {
	manifest: PathBuf,
	original: Vec<u8>,
	candidate: catalog::Candidate,
	entries: Vec<catalog::Entry>,
	scratch: bool,
	offline: bool,
	/// Record 0070: the session asked for quiet preparation (field 7).
	quiet: bool,
	engine: Option<protocol::EngineChoice>,
	runtime: Option<crate::runtime_install::Selection>,
	git: Option<crate::entry::Coordinates>,
}
impl Description {
	fn fields(&self) -> Result<protocol::Fields, String> {
		let mut notice = format!(
			"{}: {}\nAdding: {}\nAlready declared: {}\n{}\n",
			if self.scratch {
				"New scratch project"
			} else {
				"Project"
			},
			self.manifest.display(),
			if self.candidate.added.is_empty() {
				"(none)".into()
			} else {
				self.candidate.added.join(", ")
			},
			if self.candidate.existing.is_empty() {
				"(none)".into()
			} else {
				self.candidate.existing.join(", ")
			},
			if self.offline {
				"Offline: Cargo may not fetch sources."
			} else {
				"Online: Cargo may fetch sources."
			}
		);
		if let Some(runtime) = &self.runtime {
			notice.push_str(&runtime.notice);
			notice.push('\n');
		}
		if let Some(git) = self.git {
			notice.push_str(&git.notice()?);
			notice.push('\n');
		}
		if self.candidate.added.iter().any(|n| n == "polars") {
			notice.push_str("A first Polars build took about 100 seconds with registry sources cached; its retained shared entry is about 1.5 GB. A reusable entry avoids compilation.\n");
		}
		notice.push_str("This prepares a new executable and restarts the session on success.\nExisting bindings and declarations will be lost. Saved history remains available with up-arrow; nothing is replayed.");
		let mut fields = protocol::Fields::from([
			(1, hash(&self.candidate.bytes)),
			(2, notice),
			(3, text(&self.manifest)?),
			(4, if self.scratch { "scratch" } else { "project" }.into()),
			(5, self.candidate.added.join("\n")),
			(6, self.candidate.existing.join("\n")),
			(7, if self.offline { "offline" } else { "online" }.into()),
		]);
		if let Some(engine) = self.engine {
			fields.insert(8, engine.name().into());
		}
		Ok(fields)
	}
}
fn state_root() -> Result<PathBuf, String> {
	let path = if let Some(p) = std::env::var_os("XDG_STATE_HOME") {
		PathBuf::from(p)
	} else {
		PathBuf::from(std::env::var_os("HOME").ok_or("HOME is missing")?).join(".local/state")
	};
	if !path.is_absolute() {
		return Err("state root must be absolute".into());
	}
	// Resolve the user's existing prefix without creating anything in describe.
	let mut cursor = path.clone();
	let mut rest = Vec::new();
	while !cursor.try_exists().map_err(err)? {
		rest.push(
			cursor
				.file_name()
				.ok_or("state root has no parent")?
				.to_owned(),
		);
		cursor.pop();
	}
	let mut canonical = cursor.canonicalize().map_err(err)?;
	if !canonical.is_dir() {
		return Err("state root is not a directory".into());
	}
	for part in rest.into_iter().rev() {
		canonical.push(part)
	}
	Ok(canonical)
}
fn scratch_path() -> Result<PathBuf, String> {
	let base = state_root()?.join("rnx/sessions");
	for p in [base.parent().unwrap(), base.as_path()] {
		match fs::symlink_metadata(p) {
			Ok(_) => scratch_directory(p, false)?,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
			Err(e) => return Err(err(e)),
		}
	}
	let nonce = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map_err(err)?
		.as_nanos();
	Ok(base
		.join(format!("session-{}-{nonce}", std::process::id()))
		.join("rnx.toml"))
}
/// Record 0070: field 7 names the preparation mode. Absent means the
/// prompted, verbose behaviour an older session drives; only the explicit
/// value `quiet` grants quiet preparation; anything else is a protocol error.
fn mode(request: &protocol::Fields) -> Result<bool, String> {
	match request.get(&7).map(String::as_str) {
		None | Some("verbose") => Ok(false),
		Some("quiet") => Ok(true),
		Some(_) => Err("invalid preparation mode".into()),
	}
}
fn describe(request: &protocol::Fields, proposed: Option<&Path>) -> Result<Description, String> {
	let mut expected = vec![1, 2, 3, 4, 5];
	if request.contains_key(&6) {
		expected.push(6);
	}
	if request.contains_key(&7) {
		expected.push(7);
	}
	if request.contains_key(&8) {
		expected.push(8);
	}
	protocol::exact(request, &expected)?;
	let engine = request
		.get(&8)
		.map(|s| protocol::EngineChoice::parse(s))
		.transpose()?;
	let quiet = mode(request)?;
	super::startup::flags(request.get(&6).map(String::as_str).unwrap_or(""))?;
	let entries = catalog::select(&request[&1].lines().map(str::to_owned).collect::<Vec<_>>())?;
	let offline = match request[&5].as_str() {
		"offline" => true,
		"online" => false,
		_ => return Err("invalid offline mode".into()),
	};
	let scratch = request[&2].is_empty();
	let mut selection = None;
	let mut git = None;
	let (manifest, original) = if scratch {
		if !request[&4].is_empty() {
			return Err("custom executable needs a project association; open it through rnx project session".into());
		}
		let runtime = if crate::entry::builtin() && std::env::var_os("RNX_DEP_RUNTIME").is_none() {
			let coordinate =
				crate::entry::coordinates().ok_or("missing built-in CLI coordinates")?;
			coordinate.notice()?;
			git = Some(coordinate);
			None
		} else {
			let runtime = crate::runtime_install::Selection::discover()?;
			let path = runtime.source.clone();
			selection = Some(runtime);
			Some(path)
		};

		let selected = scratch_path()?;
		let manifest = match proposed {
			Some(p)
				if p.parent().and_then(Path::parent)
					== selected.parent().and_then(Path::parent) =>
			{
				p.to_owned()
			}
			Some(_) => return Err("scratch state root changed; request a new description".into()),
			None => selected,
		};
		let parent = manifest.parent().unwrap();
		if runtime
			.as_ref()
			.is_some_and(|r| parent.starts_with(r) || r.starts_with(parent))
		{
			return Err("scratch and native root must not contain one another".into());
		}
		if fs::symlink_metadata(parent).is_ok() {
			return Err(
				"proposed scratch directory is already occupied; request a new description".into(),
			);
		}
		let raw = if let Some(git) = git {
			format!(
				"format = 2\n[application]\nentry = \"entry.rn\"\n[runtime]\ngit = {}\nrev = {}\n",
				toml::Value::String(git.url.into()),
				toml::Value::String(git.revision.into())
			)
		} else {
			format!(
				"format = 1\n[application]\nentry = \"entry.rn\"\n[runtime]\npath = {}\n",
				toml::Value::String(text(runtime.as_ref().unwrap())?)
			)
		};
		(manifest, raw.into_bytes())
	} else {
		let a = protocol::capsule(&request[&2])?;
		if a[&2]
			!= text(
				&std::env::current_exe()
					.map_err(err)?
					.canonicalize()
					.map_err(err)?,
			)? {
			return Err("session association tool mismatch".into());
		}
		let p = Project::inspect(Path::new(&a[&1]))?;
		validate_association(&p, &request[&2], &request[&3], &request[&4])?;
		let raw = input::read(&p.manifest, input::MANIFEST_LIMIT)?;
		(p.manifest, raw)
	};
	let candidate = catalog::author(original.clone(), manifest.parent().unwrap(), &entries)?;
	Ok(Description {
		manifest,
		original,
		candidate,
		entries,
		scratch,
		offline,
		quiet,
		engine,
		runtime: selection,
		git,
	})
}
// Describe may accept repairable permissions, but must never change them.
// Repair is scoped to scratch preparation, not shared cache/runtime storage.
fn scratch_directory(path: &Path, repair: bool) -> Result<(), String> {
	#[cfg(unix)]
	{
		use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
		let directory = OpenOptions::new()
			.read(true)
			.custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_NONBLOCK)
			.open(path)
			.map_err(|e| format!("scratch directory {}: {e}", path.display()))?;
		let metadata = directory.metadata().map_err(err)?;
		if metadata.uid() != unsafe { libc::geteuid() } {
			return Err(format!(
				"scratch directory is not owned by the current user: {}",
				path.display()
			));
		}
		if repair && metadata.mode() & 0o077 != 0 {
			directory
				.set_permissions(fs::Permissions::from_mode(metadata.mode() & !0o077))
				.map_err(|e| {
					format!(
						"cannot make scratch directory private: {}: {e}; run chmod go-rwx {}",
						path.display(),
						crate::entry::quote(path).unwrap_or_else(|_| "<directory>".into())
					)
				})?;
			eprintln!("made scratch directory private: {}", path.display());
		}
		Ok(())
	}
	#[cfg(not(unix))]
	{
		let _ = repair;
		crate::cache_storage::private_directory(path)
	}
}
fn private_dir(path: &Path) -> Result<(), String> {
	match fs::symlink_metadata(path) {
		Ok(_) => scratch_directory(path, true),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			if let Some(parent) = path.parent() {
				private_dir(parent)?;
			}
			let mut b = fs::DirBuilder::new();
			#[cfg(unix)]
			{
				use std::os::unix::fs::DirBuilderExt;
				b.mode(0o700);
			}
			b.create(path).map_err(err)
		}
		Err(e) => Err(err(e)),
	}
}
fn create_scratch(d: &Description) -> Result<(), String> {
	let parent = d.manifest.parent().unwrap();
	// Existing ancestors above the selected user root need not be private.
	let root = state_root()?;
	if !root.exists() {
		let mut directories = fs::DirBuilder::new();
		directories.recursive(true);
		#[cfg(unix)]
		{
			use std::os::unix::fs::DirBuilderExt;
			directories.mode(0o700);
		}
		directories.create(&root).map_err(err)?;
	}
	private_dir(&root.join("rnx"))?;
	private_dir(&root.join("rnx/sessions"))?;
	let mut b = fs::DirBuilder::new();
	#[cfg(unix)]
	{
		use std::os::unix::fs::DirBuilderExt;
		b.mode(0o700);
	}
	b.create(parent)
		.map_err(|e| format!("scratch allocation refused: {e}"))?;
	for (path, bytes) in [
		(d.manifest.clone(), d.original.as_slice()),
		(
			parent.join("entry.rn"),
			b"pub fn main(_) { () }\n".as_slice(),
		),
	] {
		let mut options = OpenOptions::new();
		options.create_new(true).write(true);
		#[cfg(unix)]
		{
			use std::os::unix::fs::OpenOptionsExt;
			options
				.mode(0o600)
				.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
		}
		let mut f = options.open(path).map_err(err)?;
		f.write_all(bytes).map_err(err)?;
		f.sync_all().map_err(err)?;
	}
	File::open(parent).and_then(|f| f.sync_all()).map_err(err)
}
#[cfg(unix)]
pub(super) fn serve(args: Vec<OsString>) -> Result<(), String> {
	use std::os::fd::{AsRawFd, FromRawFd};
	use std::os::unix::net::UnixStream;
	let capability = args.len() == 1 && args[0] == "management-version";
	if !args.is_empty() && !capability {
		return Err("private transition takes no arguments".into());
	}
	let fd = std::env::var("RNX_INTERNAL_DEP_FD")
		.map_err(err)?
		.parse::<i32>()
		.map_err(err)?;
	if fd < 3 {
		return Err("invalid transition descriptor".into());
	}
	if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
		return Err("invalid transition descriptor".into());
	}
	let mut socket = unsafe { UnixStream::from_raw_fd(fd) };
	if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
		return Err(err(std::io::Error::last_os_error()));
	}
	socket
		.set_read_timeout(Some(std::time::Duration::from_secs(1800)))
		.map_err(err)?;
	socket
		.set_write_timeout(Some(std::time::Duration::from_secs(5)))
		.map_err(err)?;
	if capability {
		socket
			.set_read_timeout(Some(std::time::Duration::from_secs(5)))
			.map_err(err)?;
		let (kind, fields) = protocol::read(&mut socket)?;
		if kind != 6 {
			return Err("expected management capability request".into());
		}
		protocol::exact(&fields, &[])?;
		// Still version 1: an older session requires exactly this answer.
		// Record 0070's mode field is optional in the request, so a newer
		// session learns of an older tool from that tool's refusal instead.
		return protocol::write(&mut socket, 6, &protocol::Fields::from([(1, "1".into())]));
	}
	commands::install_signals()?;
	commands::preparation_deadline();
	let outcome = (|| {
		let (kind, request) = protocol::read(&mut socket)?;
		if kind != 1 {
			return Err("expected describe request".into());
		}
		let description = describe(&request, None)?;
		let fields = description.fields()?;
		protocol::write(&mut socket, 2, &fields)?;
		let (kind, answer) = protocol::read(&mut socket)?;
		if kind == 3 {
			protocol::exact(&answer, &[])?;
			return Ok(());
		}
		if kind != 4 {
			return Err("expected consent or decline".into());
		}
		protocol::exact(
			&answer,
			if let Some(engine) = description.engine {
				engine.check(answer.get(&2).ok_or("missing consent engine")?)?;
				&[1, 2]
			} else {
				&[1]
			},
		)?;
		if answer[&1] != fields[&1] {
			return Err("consent description mismatch".into());
		}
		// Confirmation is one message; extra bytes are never another command.
		let mut tail = [0];
		if socket.read(&mut tail).map_err(err)? != 0 {
			return Err("trailing consent data".into());
		}
		environment()?;
		let fresh = describe(&request, Some(&description.manifest))?;
		if fresh.original != description.original || fresh.fields()? != fields {
			return Err("description changed; request consent again".into());
		}
		if fresh.candidate.added.is_empty() {
			return Ok(());
		}
		if let Some(runtime) = &fresh.runtime {
			runtime.validate()?;
		}
		// Record 0070: in quiet mode everything on both standard streams —
		// the scratch repair notice, the tool's own notices, the phases and
		// Cargo — drains into the tail from here and into the log once the
		// project is open; the terminal gets nothing unless preparation
		// fails.
		let mut capture = if fresh.quiet {
			Some(super::quiet::Capture::begin()?)
		} else {
			None
		};
		let created = if fresh.scratch {
			create_scratch(&fresh)
		} else {
			Ok(())
		};
		let opened = created.and_then(|()| Project::open(&fresh.manifest));
		let p = match opened {
			Ok(p) => p,
			Err(e) => {
				return match capture.take() {
					Some(c) => c.finish(Err(e), "prepare", ""),
					None => Err(e),
				};
			}
		};
		if let Some(c) = capture.as_mut() {
			let header = if fresh.scratch {
				format!(
					"reopen this scratch session with: {} session --manifest {}{}",
					crate::entry::project_prefix().unwrap_or_else(|_| "rnx project".into()),
					super::add::shell_word(&p.manifest)
						.unwrap_or_else(|_| p.manifest.display().to_string()),
					fresh
						.engine
						.map(|e| format!(" {}", e.argument()))
						.unwrap_or_default()
				)
			} else {
				format!("project {}", p.manifest.display())
			};
			c.attach_log(&p.dot, &header);
		}
		// Every early exit from here restores the streams through `finish`.
		let early: Result<(), String> = (|| {
			if input::read(&p.manifest, input::MANIFEST_LIMIT)? != fresh.original {
				return Err("manifest changed before authoring; request consent again".into());
			}
			if !fresh.scratch {
				validate_association(&p, &request[&2], &request[&3], &request[&4])?;
			}
			Ok(())
		})();
		if let Err(e) = early {
			return match capture.take() {
				Some(c) => c.finish(Err(e), "prepare", ""),
				None => Err(e),
			};
		}
		let mut phase = "author";
		let announce = |name: &str, _: &mut Option<super::quiet::Capture>| {
			eprintln!("dependency phase: {name}");
		};
		let prepare: Result<(), String> = (|| {
			announce("author", &mut capture);
			#[cfg(feature = "test-support")]
			protocol::trace("tool-author");
			fault("dep-author")?;
			p.add(&fresh.entries)?;
			// ADR 0519: only a new scratch project with a runtime from Git. A
			// project of the user locks and builds every time.
			let memory = fresh.scratch && fresh.git.is_some();
			let recalled = if memory {
				p.recall().unwrap_or_else(|e| {
					eprintln!("not remembered: {e}");
					None
				})
			} else {
				None
			};
			commands::check()?;
			let resolved = recalled.is_none();
			let (checked, digest, bytes, replacement) = if let Some(prepared) = recalled {
				phase = "remembered";
				announce("remembered", &mut capture);
				prepared
			} else {
				phase = "resolve";
				announce("resolve", &mut capture);
				#[cfg(feature = "test-support")]
				protocol::trace("tool-resolve");
				fault("dep-resolve")?;
				p.lock(fresh.offline)?;
				phase = "build/attach";
				announce("build/attach", &mut capture);
				#[cfg(feature = "test-support")]
				protocol::trace("tool-build");
				fault("dep-build")?;
				p.build(fresh.offline)?;
				p.prepared_session(true)?
			};
			checked.recheck()?;
			phase = "startup check";
			announce("startup check", &mut capture);
			#[cfg(feature = "test-support")]
			protocol::trace("tool-probe");
			super::startup::check(
				&checked,
				request.get(&6).map(String::as_str).unwrap_or(""),
				fresh.engine,
			)?;
			commands::check()?;
			let (again, again_digest, again_bytes, again_association) =
				p.prepared_session(resolved)?;
			if bytes != again_bytes
				|| digest != again_digest
				|| replacement != again_association
				|| again.path() != checked.path()
			{
				return Err("lock or artifact changed during startup check".into());
			}
			checked.recheck()?;

			let stamp = protocol::stamp(checked.path())?;
			checked.recheck()?;
			if memory
				&& resolved
				&& let Err(e) = p.remember()
			{
				eprintln!("not remembered: {e}");
			}
			let mut ready =
				protocol::Fields::from([(1, text(checked.path())?), (2, replacement), (3, stamp)]);
			if let Some(engine) = fresh.engine {
				ready.insert(8, engine.name().into());
			}
			if fresh.scratch {
				ready.insert(
					4,
					format!(
						"{} session --manifest {}{}",
						crate::entry::project_prefix()?,
						super::add::shell_word(&p.manifest)?,
						fresh
							.engine
							.map(|e| format!(" {}", e.argument()))
							.unwrap_or_default()
					),
				);
			}
			#[cfg(feature = "test-support")]
			protocol::trace("tool-ready");
			protocol::write(&mut socket, 5, &ready)?;
			Ok(())
		})();
		let recovery = |e: &str| {
			format!(
				"project files may have been published; retry with:\n{}{}",
				crate::entry::recovery_for_engine(&p.manifest, fresh.engine).unwrap_or_else(|e| e),
				fresh.git.map(|c| c.acquisition_help(e)).unwrap_or_default()
			)
		};
		match capture.take() {
			// Quiet: the error itself, the tail and the log; the recovery
			// commands are standard text and go to the log.
			Some(c) => {
				let hint = prepare
					.as_ref()
					.err()
					.map(|e| recovery(e))
					.unwrap_or_default();
				c.finish(prepare, phase, &hint)
			}
			None => prepare.map_err(|e| format!("{phase}: {e}; {}", recovery(&e))),
		}
	})();
	if let Err(e) = outcome {
		protocol::write(&mut socket, 8, &protocol::Fields::from([(1, e)]))?;
	}
	Ok(())
}
#[cfg(not(unix))]
pub(super) fn serve(_: Vec<OsString>) -> Result<(), String> {
	Err("dependency transitions require Unix supervision".into())
}

/// The program with its digest, the lock and the association of the session.
pub(super) type Prepared = (artifact::Checked, String, Vec<u8>, String);
impl Project {
	/// `full` reads the Git sources again, which opening a project does not.
	pub(super) fn prepared_session(&self, full: bool) -> Result<Prepared, String> {
		if self.new_lock()? {
			let (lock, bytes) = self.read_git_lock()?;
			self.git_verify_inputs(&lock, full)?;
			let (checked, digest) = self.git_checked_artifact(&lock, &bytes, false, true)?;
			let association = git_association(self, &lock, &checked, &digest)?;
			Ok((checked, digest, bytes, association))
		} else {
			let (lock, bytes) = self.read_lock()?;
			self.verify_inputs(&lock)?;
			let (checked, digest) = self.checked_artifact(&lock, &bytes, false, true)?;
			let association = association(self, &lock, &checked, &digest)?;
			Ok((checked, digest, bytes, association))
		}
	}
}

#[cfg(all(test, unix))]
mod scratch_directory_tests {
	use super::*;
	use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

	#[test]
	fn legacy_history_parent_is_repaired_only_during_preparation() {
		let root =
			std::env::temp_dir().join(format!("rnx-scratch-permissions-{}", std::process::id()));
		fs::create_dir(&root).unwrap();
		let parent = root.join("rnx");
		fs::create_dir(&parent).unwrap();
		fs::set_permissions(&parent, fs::Permissions::from_mode(0o775)).unwrap();
		fs::write(parent.join("history"), "40 + 2\n").unwrap();
		let before = fs::metadata(&parent).unwrap();
		scratch_directory(&parent, false).unwrap();
		assert_eq!(fs::metadata(&parent).unwrap().mode(), before.mode());
		assert!(!parent.join("sessions").exists());
		private_dir(&parent).unwrap();
		private_dir(&parent.join("sessions")).unwrap();
		let after = fs::metadata(&parent).unwrap();
		assert_eq!(after.mode() & 0o777, 0o700);
		assert_eq!(after.ino(), before.ino());
		assert_eq!(
			fs::read_to_string(parent.join("history")).unwrap(),
			"40 + 2\n"
		);
		let link = root.join("link");
		symlink(&parent, &link).unwrap();
		for repair in [false, true] {
			assert!(scratch_directory(&link, repair).is_err());
			assert!(scratch_directory(&parent.join("history"), repair).is_err());
		}
		fs::remove_dir_all(root).unwrap();
	}
}

#[cfg(test)]
mod mode_tests {
	use super::*;
	#[test]
	fn unknown_engine_is_rejected_before_manifest_or_dependency_work() {
		let request = protocol::Fields::from([
			(1, "not-a-dependency".into()),
			(2, "not-an-association".into()),
			(3, "/not-an-executable".into()),
			(4, String::new()),
			(5, "online".into()),
			(8, "future-engine".into()),
		]);
		assert!(matches!(describe(&request, None), Err(e) if e == "invalid session engine"));
	}

	/// Record 0070: only the explicit value grants quiet preparation; an
	/// absent field is the prompted, verbose behaviour; anything else refuses.
	#[test]
	fn a_missing_mode_is_verbose_and_never_quiet_consent() {
		let base = protocol::Fields::from([
			(1, "polars".into()),
			(2, String::new()),
			(3, "/x".into()),
			(4, String::new()),
			(5, "online".into()),
		]);
		assert!(!mode(&base).unwrap());
		let mut verbose = base.clone();
		verbose.insert(7, "verbose".into());
		assert!(!mode(&verbose).unwrap());
		let mut quiet = base.clone();
		quiet.insert(7, "quiet".into());
		assert!(mode(&quiet).unwrap());
		for value in ["", "Quiet", "yes", "quiet\n", "silent"] {
			let mut bad = base.clone();
			bad.insert(7, value.into());
			assert!(mode(&bad).is_err(), "{value:?}");
		}
	}
}
