"""Build paired production CLIs from hash exports with isolated target directories."""
import argparse
import ast
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import traceback
from types import SimpleNamespace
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
	cache = Path(tempfile.mkdtemp(prefix='probe-', dir=target))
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


@contextmanager
def warm_source(cache, archive, recipe):
	"""Preserve Cargo's paths and mtimes for unchanged files in a leased export."""
	cache.mkdir(parents=True, exist_ok=True, mode=0o700)
	if cache.resolve() != cache:
		raise ValueError('noncanonical development build cache')
	lease = os.open(cache, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
	try:
		fcntl.flock(lease, fcntl.LOCK_EX)
		if cache.stat().st_uid != os.getuid() or cache.stat().st_mode & 0o077:
			raise ValueError('development build cache must be private')
		key = cache / 'RECIPE.json'
		if key.exists() and json.loads(key.read_text()) != recipe:
			raise ValueError('development cache recipe differs')
		if not key.exists():
			if any(cache.iterdir()):
				raise ValueError('development cache has no ownership recipe')
			atomic_json(key, recipe)
		source = cache / 'source'
		target = cache / 'target'
		for path in (key, source, target):
			if path.is_symlink():
				raise ValueError('development cache contains a symlink')
		with tempfile.TemporaryDirectory(prefix='export-', dir=cache) as directory:
			pending = Path(directory) / 'source'
			pending.mkdir()
			subprocess.run(['tar', '-xf', str(archive), '-C', str(pending)], check=True)
			if source.exists():
				for path in pending.rglob('*'):
					old = source / path.relative_to(pending)
					if not path.is_symlink() and path.is_file() and not old.is_symlink() and old.is_file() and digest(path) == digest(old):
						mtime = old.stat().st_mtime_ns
						os.utime(path, ns=(mtime, mtime))
				source.rename(Path(directory) / 'old')
			pending.rename(source)
			target.mkdir(exist_ok=True)
			yield source, target
	finally:
		os.close(lease)


def export_controller(revision, controller, sha):
	# Policy belongs to the caller, never to the submitted export.
	plan = 'da297a16bdb638b9509618b4c909550c253d0f28'
	git = ['/usr/bin/git', '--no-replace-objects']
	if controller is None and subprocess.run([*git, 'cat-file', '-e', plan], cwd=ROOT,
			stderr=subprocess.DEVNULL).returncode:
		return None  # Historical toolchain fixture without the plan object.
	status = subprocess.run([*git, 'merge-base', '--is-ancestor', plan, revision], cwd=ROOT).returncode
	if status == 1:
		return None
	if status or not controller or not controller.is_absolute() or digest(controller) != sha:
		raise ValueError('untrusted export controller or missing plan history')
	return controller


def bind_export(row, directory, retained):
	bindings = {}
	for name in ('candidate-EXPORT.json', 'coverage.json', 'candidate.tar', 'installed', 'engine', 'helper'):
		path = directory / name
		bindings[name] = dict(path=str(path), sha256=digest(path))
		retained.append(path)
	for name, role in [('installed','installed'), ('engine','engine'), ('helper','runner')]:
		if bindings[name]['sha256'] != row['measured'][role]['sha256']:
			raise ValueError('export differs from measured artifact: ' + name)
	if bindings['candidate.tar']['sha256'] != row['archive_sha256']:
		raise ValueError('export archive differs')
	row['export'] = bindings


def build_installed(out, role, revision, command, compiler, archive, source, target, channel, fresh, driver):
	env = dict(build_environment(os.environ, channel), CARGO_TARGET_DIR=str(target))
	if any(env.get(k) for k in ('RUSTC', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER')):
		raise ValueError('the paired build cannot override its pinned compiler')
	log = out / (role + '.log')
	with log.open('x') as stream:
		wrapper = source / 'engine/launcher/installed/build-export.sh'
		build = ['sh', str(wrapper), *command] if wrapper.is_file() else command
		if driver:
			if driver.resolve().is_relative_to(source) or driver.resolve().is_relative_to(target):
				raise ValueError('controller must be independent of the export and target')
			export = out / ('export-' + role)
			build = [str(driver), 'export', 'stage', str(ROOT), revision, str(export),
				str(source), str(target), str(archive)]
		p = run_process(build, cwd=source, env=env, stdout=stream,
			stderr=subprocess.STDOUT, timeout=14400)
		assert p.returncode == 0, (role, 'build failed', p.returncode)
	compiled = compiled_crates(log.read_text(), ('rune', 'rnx') if fresh else ())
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
	if driver:
		bind_export(row, export, retained)
	receipt = out / (role + '-BUILD.json')
	atomic_json(receipt, dict(status='PASS', **row))
	return row, retained, receipt


def run(out, baseline, candidate, cargo, baseline_input=None, source_only=False,
		candidate_input=None, development_cache=None, controller=None, controller_sha256=None):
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
			driver = export_controller(revision, controller, controller_sha256)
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
			if role == 'candidate' and candidate_input is not None:
				row = json.loads(candidate_input.read_text())
				if (row['source_commit'] != revision or row['command'][1:] != command[1:]
					or row['compiler'] != compiler or digest(row['binary']) != row['sha256']):
					raise ValueError('shared candidate build differs')
				result['builds'].append(dict(row, role=role))
				continue
			if index == 1 and result['builds'][0]['source_commit'] == revision:
				result['builds'].append(dict(result['builds'][0], role=role))
				continue
			archive = out / (role + '.tar')
			with archive.open('xb') as stream:
				subprocess.run(['sh', str(ROOT/'tools/export-source.sh'), revision], cwd=ROOT, stdout=stream, check=True)
			if role == 'candidate' and development_cache is not None:
				recipe = dict(command=command[1:], compiler=compiler, controller=controller_sha256,
					environment=environment(build_environment(os.environ, channel)))
				key = hashlib.sha256(json.dumps(recipe, sort_keys=True).encode()).hexdigest()
				with warm_source(development_cache / key, archive, recipe) as (source, target):
					row, _, _ = build_installed(out, role, revision, command, compiler, archive, source, target, channel, False, driver)
				row['development_cache'] = key
				result['builds'].append(row)
				continue
			source = out / 'source'
			if source.exists():
				shutil.rmtree(source)  # Only this invocation's preceding export.
			source.mkdir()
			subprocess.run(['tar', '-xf', str(archive), '-C', str(source)], check=True)
			with OwnedBuild(out, f'cache-{index:02d}') as owned:
				target = fresh_target(out, index)
				row, retained, receipt = build_installed(out, role, revision, command, compiler, archive, source, target, channel, True, driver)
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


def development_vector_driver(out, pair, valgrind, driver_sha256):
	"""Load the existing measurement functions without running their two-role CLI.

	The ordinary final and the approved anchor keep the exact same driver.
	Refuse a changed driver or missing boundary instead of duplicating the
	Valgrind, GDB, loader and allocator measurement rules in this entry point.
	"""
	driver = ROOT / 'tools/column/fixed_route_vectors.py'
	data = driver.read_bytes()
	if hashlib.sha256(data).hexdigest() != driver_sha256:
		raise ValueError('development vector driver differs from the gate recipe')
	tree = ast.parse(data, filename=str(driver))
	loop, = [stmt for stmt in tree.body if isinstance(stmt, ast.Try)]
	entry, = [stmt for stmt in loop.body if isinstance(stmt, ast.FunctionDef) and stmt.name == 'job']
	index, = [i for i, stmt in enumerate(loop.body)
		if isinstance(stmt, ast.Assign) and len(stmt.targets) == 1
		and isinstance(stmt.targets[0], ast.Name) and stmt.targets[0].id == 'dispatch']
	sys.path.insert(0, str(ROOT / 'rune/tools/xtask/measure'))
	definitions = [stmt for stmt in tree.body if isinstance(stmt, (ast.Import, ast.ImportFrom, ast.FunctionDef))]
	namespace = {
		'root': ROOT,
		'out': out,
		'args': SimpleNamespace(build_receipt=pair, valgrind_root=valgrind, native_phases=True),
	}
	code = ast.Module(body=[*definitions, *loop.body[:index], entry], type_ignores=[])
	exec(compile(code, str(driver), 'exec'), namespace)
	return namespace


def development_vectors(args):
	parser = argparse.ArgumentParser(description='Capture the baseline and refresh a reused candidate launcher')
	parser.add_argument('--out', type=Path, required=True)
	parser.add_argument('--build-receipt', type=Path, required=True)
	parser.add_argument('--valgrind-root', type=Path, required=True)
	parser.add_argument('--driver-sha256', required=True)
	parser.add_argument('--candidate-capture', type=Path, required=True)
	a = parser.parse_args(args)
	out = a.out.resolve()
	out.mkdir(exist_ok=False)
	result = {'status': 'FAIL', 'development_only': True}
	try:
		api = development_vector_driver(out, a.build_receipt, a.valgrind_root.resolve(), a.driver_sha256)
		dispatch = {}
		api['dispatch'] = dispatch
		for mode in ('off', 'on'):
			dispatch['baseline', mode] = api['installed_dispatch'](
				api['binaries']['baseline'], mode, out / f'dispatch-baseline-{mode}', a.valgrind_root.resolve())
		specs = [(kind, mode, size, 'baseline') for kind in api['KERNELS']
			for mode in ('off', 'on') for size in (1, 5)]
		with ThreadPoolExecutor(max_workers=api['workers']) as pool:
			rows = list(pool.map(api['job'], specs))
		result['records'] = [str(out / f'{kind}-{mode}-{size}-{role}' / 'RESULT.json')
			for kind, mode, size, role in specs]
		if not all(row['status'] == 'PASS' for row in rows):
			raise ValueError('baseline capture failed')
		prior = json.loads(a.candidate_capture.read_text())
		candidate = api['binaries']['candidate']
		old_image = prior['capture_paths']['measured']['installed']
		new_image = candidate['measured']['installed']
		if old_image != new_image:
			refresh = {}
			for mode in ('off', 'on'):
				refresh[mode] = api['installed_dispatch'](
					candidate, mode, out / f'dispatch-candidate-{mode}', a.valgrind_root.resolve())
			direct = []
			for row in prior['records']:
				kind, mode, size = row['kind'], row['policy'], row['n']
				directory = out / f'{kind}-{mode}-{size}-direct'
				directory.mkdir()
				script = directory / 'program.rn'
				script.write_text(api['fixture'](kind, size))
				env = dict(api['capture_environment'](), XDG_CACHE_HOME=str(out / 'installed-cache'))
				observed = subprocess.run([candidate['installed_binary'], 'run', '--debug-engine',
					'--native=' + mode, '--budget', '1000000000', str(script)],
					env=env, capture_output=True, timeout=120, check=True)
				stdout = directory / 'stdout'
				stderr = directory / 'stderr'
				stdout.write_bytes(observed.stdout)
				stderr.write_bytes(observed.stderr)
				if (digest(script), digest(stdout), digest(stderr)) != (
						row['fixture_sha256'], row['stdout_sha256'], row['stderr_sha256']):
					raise ValueError(f'{kind}/{mode}/{size}: fresh launcher differs from the inner capture')
				direct.append({'kind': kind, 'mode': mode, 'size': size,
					'artifacts': {str(path): digest(path) for path in (script, stdout, stderr)}})
			result.update(refresh=refresh, direct=direct)
		result['status'] = 'PASS'
	except Exception:
		result['error'] = traceback.format_exc()
	atomic_json(out / 'RESULT.json', result)
	print(result['status'], out / 'RESULT.json', flush=True)
	return result['status'] != 'PASS'


def main():
	if sys.argv[1:2] == ['development-vectors']:
		return development_vectors(sys.argv[2:])
	p = argparse.ArgumentParser(description=__doc__)
	p.add_argument('--controller', type=Path)
	p.add_argument('--controller-sha256')
	p.add_argument('--cargo', required=True, type=Path)
	p.add_argument('--out', required=True, type=Path)
	p.add_argument('--baseline', required=True)
	p.add_argument('--candidate', required=True)
	p.add_argument('--baseline-input', type=Path)
	p.add_argument('--candidate-input', type=Path)
	p.add_argument('--development-cache', type=Path)
	p.add_argument('--source-only', action='store_true')
	a = p.parse_args()
	return run(a.out.resolve(), a.baseline, a.candidate, a.cargo.absolute(), a.baseline_input,
		a.source_only, a.candidate_input, a.development_cache, a.controller, a.controller_sha256)


if __name__ == '__main__':
	raise SystemExit(main())
