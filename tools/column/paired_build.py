"""Build paired production CLIs from hash exports with isolated target directories."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
import traceback
from child_result import atomic_json, digest, environment
from owned_build import OwnedBuild, run_process

ROOT = Path(__file__).resolve().parents[2]


BUILD_KEYS = frozenset({'HOME', 'PATH', 'TMPDIR', 'CARGO_HOME', 'RUSTUP_HOME',
	'RUSTFLAGS', 'RUSTDOCFLAGS', 'RUSTUP_TOOLCHAIN', 'RUSTC', 'RUSTDOC',
	'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'CC', 'CXX', 'CFLAGS', 'CXXFLAGS',
	'LDFLAGS', 'AR', 'LANG', 'LC_ALL', 'TZ', 'PKG_CONFIG_PATH', 'PKG_CONFIG_LIBDIR',
	'PKG_CONFIG_SYSROOT_DIR', 'SOURCE_DATE_EPOCH'})
BUILD_PREFIXES = ('CARGO_', 'LC_')


def build_environment(environ, channel):
	# Unknown compiler overrides fail rather than entering an unkeyed build.
	for key in environ:
		if key.startswith(('RUST', 'CC_', 'CXX_', 'CFLAGS_', 'LDFLAGS_', 'PKG_CONFIG_')) and key not in BUILD_KEYS:
			raise ValueError('undeclared build variable: ' + key)
	env = {k:v for k,v in environ.items() if k in BUILD_KEYS or k.startswith(BUILD_PREFIXES)}
	rustup = shutil.which('rustup')
	if rustup is None: raise ValueError('rustup unavailable')
	compiler = subprocess.check_output([rustup, 'which', '--toolchain', channel, 'rustc'], text=True).strip()
	paths = [str(Path(rustup).absolute().parent), str(Path(compiler).parent), '/usr/local/bin', '/usr/bin', '/bin']
	env = {k:v for k,v in env.items() if not k.startswith('LC_')}
	env.update(PATH=os.pathsep.join(dict.fromkeys(paths)), LANG='C', LC_ALL='C', TZ='UTC',
		CARGO_BUILD_JOBS='4', CARGO_INCREMENTAL='0', CARGO_TERM_COLOR='never')
	# Target is owned by the caller, never inherited from another job.
	env.pop('CARGO_TARGET_DIR', None)
	return env


def fresh_target(out, index):
	# Equal-length role paths; never seed or share Cargo fingerprints/artifacts.
	path = out / f'cache-{index:02d}'
	path.mkdir(exist_ok=False)
	return path


def compiled_crates(text, required):
	compiled = set(re.findall(r'^\s*Compiling ([A-Za-z0-9_-]+) v', text, re.MULTILINE))
	missing = set(required) - compiled
	if missing:
		raise RuntimeError('missing fresh compilation: ' + ', '.join(sorted(missing)))
	return sorted(compiled)


def verify_copy(target, binary, sha256, build_receipt):
	"""Remove only an invocation-owned cache after its copied artifact is durable."""
	target, binary, build_receipt = map(Path, (target, binary, build_receipt))
	assert re.fullmatch(r'cache-[0-9]{2}', target.name), 'unexpected cache name'
	assert target.is_dir() and not target.is_symlink(), 'not an owned cache directory'
	assert binary.parent.resolve() == target.parent.resolve(), 'binary must be outside cache'
	receipt = json.loads(build_receipt.read_text())
	assert receipt['status'] == 'PASS' and receipt['sha256'] == sha256
	assert Path(receipt['binary']).resolve() == binary.resolve()
	assert digest(binary) == sha256, 'copied binary does not verify'
	with binary.open('rb') as stream:
		os.fsync(stream.fileno())
	return dict(binary=str(binary), sha256=sha256, build_receipt=str(build_receipt))


def installed_artifacts(row, target, binary, role):
	"""Extract from the public executable by a real cold file launch."""
	out = binary.parent
	probe = target / 'probe.rn'
	probe.write_text('pub fn main(args) { 42 }\n')
	cache = target / 'probe-cache'
	process = subprocess.run([str(binary), 'run', '--debug-engine', str(probe)],
		env=dict(os.environ, XDG_CACHE_HOME=str(cache), GLIBC_TUNABLES='glibc.rtld.nns=1'),
		capture_output=True, timeout=120, check=True)
	if process.stdout != b'42\n' or b'rnx: engine=execution' not in process.stderr:
		raise ValueError('installed build failed file execution probe')
	generation, = (cache / 'rnx-file-images').iterdir()
	engine_sha, helper_sha = generation.name.split('-')
	helper = out / ('file-helper-' + role)
	engine = out / ('engine-' + role + '.so')
	for name, destination, sha in [('engine', engine, engine_sha), ('helper', helper, helper_sha)]:
		shutil.copy2(generation / name, destination)
		if digest(destination) != sha:
			raise ValueError('installed member differs from generation: ' + name)
		with destination.open('rb') as stream:
			os.fsync(stream.fileno())
	row['installed_binary'] = str(binary)
	row['engine_binary'] = str(engine)
	row['measured'].update(version=2,
		installed={'path':'/run/rnx-route/installed', 'sha256':row['sha256']},
		engine={'path':'/run/rnx-route/libengine_image.so', 'sha256':engine_sha},
		runner={'path':'/run/rnx-route/rnx', 'sha256':helper_sha})
	row.update(binary=str(helper), sha256=helper_sha)
	return [binary, helper, engine]


def revision_pin(revision):
	blob = subprocess.check_output(
		['git', 'show', revision + ':rust-toolchain.toml'], cwd=ROOT, text=True)
	channel = tomllib.loads(blob)['toolchain']['channel']
	if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', channel):
		raise ValueError('expected an exact stable channel at ' + revision)
	return channel


def compiler_digests(channel):
	return {name: digest(Path(subprocess.check_output(
		['rustup', 'which', '--toolchain', channel, name], text=True).strip()))
		for name in ('rustc', 'cargo')}


def run(out, baseline, candidate, cargo, baseline_input=None, source_only=False):
	out.mkdir(parents=True, exist_ok=False)
	result = dict(status='FAIL', builds=[])
	try:
		subprocess.run([sys.executable, '-B', str(ROOT / 'ci/disk_space.py'),
			'--path', str(out)], check=True, capture_output=True, text=True)
		candidate_channel = revision_pin(candidate)
		for index, (role, revision) in enumerate((('baseline', baseline), ('candidate', candidate))):
			revision = subprocess.check_output(['git', '-c', 'color.ui=false', 'rev-parse', revision + '^{commit}'], cwd=ROOT, text=True).strip()
			channel = candidate_channel if source_only else revision_pin(revision)
			command = [str(cargo), '+' + channel, 'build', '--locked', '--release', '--bin', 'rnx']
			compiler = compiler_digests(channel)
			if index == 0 and baseline_input is not None:
				row = json.loads(baseline_input.read_text())
				if row.get('publication_commit', row['source_commit']) != revision:
					raise ValueError('verified baseline refers to a different revision')
				if digest(row['binary']) != row['sha256']:
					raise ValueError('verified runner changed')
				if row['command'][1:] != command[1:] or row.get('compiler', compiler) != compiler:
					raise ValueError('verified baseline has a different compiler recipe')
				result['builds'].append(dict(row, role=role, compiler=compiler))
				continue
			if index == 1 and result['builds'][0]['source_commit'] == revision:
				result['builds'].append(dict(result['builds'][0], role=role))
				continue
			archive = out / (role + '.tar')
			with archive.open('xb') as stream:
				subprocess.run(['sh', str(ROOT/'tools/export-source.sh'), revision], cwd=ROOT, stdout=stream, check=True)
			source = out / 'source'
			if source.exists():
				shutil.rmtree(source)  # Only this invocation's preceding export.
			source.mkdir()
			subprocess.run(['tar', '-xf', str(archive), '-C', str(source)], check=True)
			with OwnedBuild(out, f'cache-{index:02d}') as owned:
				target = fresh_target(out, index)
				env = dict(build_environment(os.environ, channel), CARGO_TARGET_DIR=str(target))
				if any(env.get(k) for k in ('RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER')):
					raise ValueError('the paired build cannot override its pinned compiler')
				log = out / (role + '.log')
				with log.open('x') as stream:
					wrapper = source / 'engine/launcher/installed/build-export.sh'
					build = ['sh', str(wrapper), *command] if wrapper.is_file() else command
					p = run_process(build, cwd=source, env=env, stdout=stream,
						stderr=subprocess.STDOUT, timeout=14400)
				assert p.returncode == 0, (role, 'build failed', p.returncode)
				compiled = compiled_crates(log.read_text(), ('rune', 'rnx'))
				binary = out / ('rnx-' + role)
				shutil.copy2(target / 'release/rnx', binary)
				row = dict(role=role, source_commit=revision, rnx=revision, rune=revision,
					binary=str(binary), sha256=digest(binary), archive_sha256=digest(archive),
					command=command, compiler=compiler, export_recipe=digest(wrapper) if wrapper.is_file() else None,
					environment=environment(env), target_directory=str(target),
					compiled_crates=compiled, log_sha256=digest(log))
				row['measured'] = {'version': 1, 'target': 'x86_64-unknown-linux-gnu',
					'runner': {'path': '/run/rnx-route/rnx', 'sha256': row['sha256']}}
				retained = [binary]
				if (source / 'engine/launcher/installed/build.sh').is_file():
					retained = installed_artifacts(row, target, binary, role)
				receipt = out / (role + '-BUILD.json')
				atomic_json(receipt, dict(status='PASS', **row))
				row['retained_copy'] = verify_copy(target, row['binary'], row['sha256'], receipt)
				owned.keep([*retained, receipt])
			row['cleanup'] = dict(receipt=str(out/(target.name+'-RELEASE.json')), sha256=digest(out/(target.name+'-RELEASE.json')))
			result['builds'].append(row)
		result['status'] = 'PASS'
	except Exception:
		result['error'] = traceback.format_exc()
	finally:
		atomic_json(out / 'RESULT.json', result)
		print(result['status'], out / 'RESULT.json', flush=True)
	return result['status'] != 'PASS'


def main():
	p = argparse.ArgumentParser(description=__doc__)
	p.add_argument('--cargo', required=True, type=Path)
	p.add_argument('--out', required=True, type=Path)
	p.add_argument('--baseline', required=True)
	p.add_argument('--candidate', required=True)
	p.add_argument('--baseline-input', type=Path)
	p.add_argument('--source-only', action='store_true')
	a = p.parse_args()
	return run(a.out.resolve(), a.baseline, a.candidate, a.cargo.absolute(), a.baseline_input, a.source_only)


if __name__ == '__main__':
	raise SystemExit(main())
