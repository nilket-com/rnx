//! A `:dep` that worked is remembered (ADR 0519). A record names the cache
//! entry that a set of declarations led to, and nothing else. The entry holds
//! the identity, Cargo's lock and the program, so a later scratch project gets
//! its lock from there and passes the checks of opening a project. A record is
//! a hint: whatever is wrong with it, the request takes the ordinary way.
use super::*;
use crate::{
	cache_entry, cache_storage as storage,
	schemas::{Assembly, Declaration, Lock, Receipt},
};
use serde::{Deserialize, Serialize};

const DIRECTORY: &str = "remembered";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
	format: u32,
	key: String,
}
impl Record {
	fn decode(bytes: &[u8]) -> Result<Self, String> {
		let r: Self = serde_json::from_slice(bytes).map_err(err)?;
		if r.format != 1 || !artifact::digest_valid(&r.key) {
			return Err("unsupported record".into());
		}
		Ok(r)
	}
}
/// The declarations hold the revision of the runtime and of every adapter.
fn file(root: &Path, declarations: &Declaration) -> Result<PathBuf, String> {
	let name = hash(&wire::encode(declarations)?);
	Ok(root.join(DIRECTORY).join(format!("{name}.json")))
}

impl Project {
	/// Attaches this new scratch project to the entry that the same
	/// declarations led to before. `None` if there is no record of them. After
	/// an error the project is as it was, so the caller can lock and build it.
	pub(super) fn recall(&self) -> Result<Option<transition::Prepared>, String> {
		let outcome = self.attach_remembered();
		if outcome.is_err() {
			// A lock that stayed would seed the next resolution.
			for path in [
				self.base.join("rnx.lock"),
				self.base.join("rnx.Cargo.lock"),
				self.dot.join("receipt.json"),
			] {
				match fs::remove_file(&path) {
					Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(err(e)),
					_ => (),
				}
			}
		}
		outcome
	}
	fn attach_remembered(&self) -> Result<Option<transition::Prepared>, String> {
		let declarations = Declaration::read(&self.manifest)?;
		let root = shared::selected_root()?;
		let path = file(&root, &declarations)?;
		if !cache_entry::exists(&path)? {
			return Ok(None);
		}
		storage::private_directory(&root.join(DIRECTORY))?;
		let record = Record::decode(&cache_entry::read_managed(&path)?)?;
		let (identity, cargo) = cache_entry::published(&root, &record.key)?;
		let lock = Lock {
			format: 4,
			declarations,
			sources: Handoff::from_project(&self.manifest)?,
			inputs: Inputs {
				source: inventory::sources(&self.manifest, &mut Allowance::default())?,
				native: Some(identity.native().clone()),
			},
			git: identity.git().to_vec(),
			assembly: Assembly::Shared {
				identity: String::from_utf8(identity.bytes().to_vec()).map_err(err)?,
			},
		};
		lock.validate()?;
		// What opening a project checks, and the compiler: opening one starts
		// what was built, but a new request would build with a new compiler.
		let stage = root.join("entries").join(&record.key).join("assembly");
		storage::guard(&root, &stage, &self.base)?;
		self.git_verify_inputs(&lock, false)?;
		cache_entry::compiler(&identity, &stage)?;
		let (program, digest) = cache_entry::ready(&identity)?;
		let checked = artifact::check(&program, &digest, None, true)?;
		let bytes = wire::pretty(&lock)?;
		self.publish_pair(&bytes, Some(&cargo))?;
		checked.recheck()?;
		self.atomic(
			&self.dot.join("receipt.json"),
			&wire::pretty(&Receipt {
				format: 5,
				assembly_key: Some(record.key),
				lock_blake3: hash(&bytes),
				executable_blake3: digest,
				stamp: Some(checked.stamp()),
			})?,
		)?;
		self.prepared_session(false).map(Some)
	}
	/// Called when a request has passed its last check.
	pub(super) fn remember(&self) -> Result<(), String> {
		let (lock, _) = self.read_git_lock()?;
		let Some(identity) = lock.shared()? else {
			return Ok(());
		};
		let root = &identity.context().cache_root;
		let path = file(root, &lock.declarations)?;
		storage::directory(&root.join(DIRECTORY))?;
		let unpublished = path.with_extension(format!("{}.new", std::process::id()));
		let publish = || {
			cache_entry::write_new(
				&unpublished,
				&wire::encode(&Record {
					format: 1,
					key: identity.key().into(),
				})?,
			)?;
			fs::rename(&unpublished, &path).map_err(err)
		};
		publish().inspect_err(|_| {
			let _ = fs::remove_file(&unpublished);
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn a_record_is_one_key_of_a_known_format() {
		let key = "a".repeat(64);
		let good = wire::encode(&Record {
			format: 1,
			key: key.clone(),
		})
		.unwrap();
		assert_eq!(Record::decode(&good).unwrap().key, key);
		for bad in [
			String::new(),
			format!(r#"{{"format":1,"key":"{key}""#),
			format!(r#"{{"format":2,"key":"{key}"}}"#),
			format!(r#"{{"format":1,"key":"{key}","more":1}}"#),
			r#"{"format":1,"key":"../entries"}"#.into(),
		] {
			assert!(Record::decode(bad.as_bytes()).is_err(), "{bad}");
		}
	}
	#[test]
	fn a_record_has_the_name_of_its_declarations() {
		let declarations = |revision: &str| {
			Declaration::parse(
				format!(
					"format = 2\n[application]\nentry = \"entry.rn\"\n[runtime]\ngit = \"https://example.invalid/rnx\"\nrev = \"{revision}\"\n"
				)
				.as_bytes(),
			)
			.unwrap()
		};
		let name = |revision: &str| file(Path::new("/cache"), &declarations(revision)).unwrap();
		let (one, two) = ("1".repeat(40), "2".repeat(40));
		assert_eq!(name(&one), name(&one));
		assert_ne!(name(&one), name(&two));
		assert!(name(&one).starts_with("/cache/remembered"));
	}
}
