import subprocess
import json
import tempfile
from pathlib import Path
import unittest
from hygiene import blob, scan, toolchain_violations


class Hygiene(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.addCleanup(self.tmp.cleanup)
		self.root = Path(self.tmp.name)
		subprocess.run(['git', 'init', '-q', str(self.root)], check=True)

	def track(self, path, data):
		p = self.root / path
		p.parent.mkdir(parents=True, exist_ok=True)
		p.write_bytes(data)
		subprocess.run(['git', '-C', str(self.root), 'add', '--', path], check=True)

	def test_code_and_binary_are_scanned(self):
		for data in (b'chat' + b'ctl', b'/' + b'home/person/work'):
			self.track('a name\nwith-newline.bin', b'\0' + data)
			self.assertEqual(len(scan(self.root, {})), 1)

	def test_added_plan_and_unlisted_history_fail(self):
		self.track('plans/adr/9999_new.md', b'/' + b'home/person/x')
		self.track('probes/old.txt', b'chat' + b'ctl')
		self.assertEqual(len(scan(self.root, {})), 2)

	def test_exact_history_only(self):
		data = b'/' + b'home/person/x'
		self.track('plans/old.md', data)
		allow = {'plans/old.md': blob(data)}
		self.assertFalse(scan(self.root, allow))
		(self.root / 'plans/old.md').write_bytes(data + b' edited')
		self.assertTrue(scan(self.root, allow))
		self.assertFalse(scan(self.root, allow, indexed=True))

	def test_code_cannot_be_exempted(self):
		data = b'chat' + b'ctl'
		self.track('tools/a.py', data)
		self.assertTrue(scan(self.root, {'tools/a.py': blob(data)}))

	def test_clean_and_untracked(self):
		self.track('ok.txt', b'./local/tool')
		(self.root / 'untracked').write_bytes(b'chat' + b'ctl')
		self.assertFalse(scan(self.root, {}))


	def test_recorded_toolchain_and_mirror_are_not_build_selectors(self):
		version = ".".join(("1", "97", "0"))
		pin = f'[toolchain]\nchannel = "{version}"\n'.encode()
		self.track('rust-toolchain.toml', pin)
		self.track('rune/rust-toolchain.toml', pin)
		self.track('rune/tools/xtask/supplemental/manifest.json',
			json.dumps({'stable': version}).encode())
		self.track('plans/old.md', f'cargo +{version} build'.encode())
		self.assertFalse(toolchain_violations(self.root))
		self.track('tools/build.sh', f'cargo +{version} build'.encode())
		self.assertEqual([p for p, _ in toolchain_violations(self.root)], ['tools/build.sh'])
		(self.root / 'rune/rust-toolchain.toml').write_bytes(pin.replace(b'97', b'96'))
		self.assertEqual({p for p, _ in toolchain_violations(self.root)},
			{'rune/rust-toolchain.toml', 'tools/build.sh'})


class DataHygiene(unittest.TestCase):
	def check_data(self, files, entries=None, baseline=None, exemptions=None):
		from data_hygiene import check
		return check(files, {'entries':entries or {}, 'duplicate_exemptions':exemptions or {}}, baseline or {})

	def test_thresholds_and_config(self):
		self.assertFalse(self.check_data({'a.json':b'x'*16384}))
		self.assertTrue(self.check_data({'a.json':b'x'*16385}))
		self.assertFalse(self.check_data({'Cargo.lock':b'x'*20000}))
		entry={'class':'source-configuration','reason':'reviewed policy','max_bytes':20000}
		self.assertFalse(self.check_data({'policy.json':b'x'*20000},{'policy.json':entry}))

	def test_live_loader_and_dead_reference(self):
		data=b'x'*20000;expression='Path("fixtures").glob("*.json")'
		entry={'class':'live-fixture','reason':'fixture loader','max_bytes':20000,'consumer':{'path':'reader.py','expression':expression}}
		self.assertFalse(self.check_data({'a.json':data,'reader.py':expression.encode()},{'a.json':entry}))
		self.assertTrue(self.check_data({'a.json':data,'README.md':expression.encode()},{'a.json':entry}))
		entry['consumer']['expression']='NAME = "a.json"'
		self.assertTrue(self.check_data({'a.json':data,'reader.py':b'NAME = "a.json"'},{'a.json':entry}))

	def test_added_megabyte_and_growth(self):
		files={'a.json':b'x'*1048576};entry={'class':'reviewed-retention','reason':'fixture retained','max_bytes':1048576}
		self.assertTrue(self.check_data(files,{'a.json':entry}))
		self.assertFalse(self.check_data(files,{'a.json':entry},baseline={'a.json':1048576}))
		self.assertTrue(self.check_data(files,{'a.json':entry},baseline={'a.json':1024}))
		entry['allow_large']=True
		self.assertFalse(self.check_data(files,{'a.json':entry}))
		entry['max_bytes']-=1
		self.assertTrue(self.check_data(files,{'a.json':entry}))

	def test_consecutive_fixes_use_their_own_predecessor(self):
		from data_hygiene import scan as scan_data
		with tempfile.TemporaryDirectory() as tmp:
			root = Path(tmp)
			def git(*args):
				return subprocess.check_output(['git', '-C', tmp, '-c', 'user.name=Test',
					'-c', 'user.email=test@example.invalid', *args], text=True).strip()
			def commit(subject):
				git('add', '.')
				git('commit', '-q', '--no-gpg-sign', '--allow-empty', '-m', subject)
				return git('rev-parse', 'HEAD')
			git('init', '-q')
			(root / 'ci').mkdir()
			manifest = root / 'ci/data_consumers.json'
			entry = {'class':'reviewed-retention', 'reason':'fixture', 'max_bytes':1048576}
			entries = {'entries':{'a.json':entry}, 'duplicate_exemptions':{}}
			manifest.write_text(json.dumps(entries))
			(root / 'a.json').write_bytes(b'x')
			commit('baseline')
			commit('plan: adr 0209 fixture')
			commit('impl: adr 0209 fixture')
			(root / 'a.json').write_bytes(b'x' * 1048576)
			first = commit('fix: grow the planted fixture')
			self.assertEqual(scan_data(root, first), [('a.json', 'new data reaches 1 MiB')])
			(root / 'a.json').write_bytes(b'y' * 1048576)
			second = commit('fix: repair the planted bytes')
			self.assertEqual(scan_data(root, second), [])
			self.assertEqual(scan_data(root, indexed=True), [])

	def test_duplicate_exact_exemption(self):
		import hashlib
		data=b'x'*4096;files={'a.json':data,'b.json':data};sha=hashlib.sha256(data).hexdigest()
		self.assertTrue(self.check_data(files))
		exempt={sha:{'paths':['a.json','b.json'],'reason':'distinct pinned corpus cases'}}
		self.assertFalse(self.check_data(files,exemptions=exempt))
		files['c.json']=data
		self.assertTrue(self.check_data(files,exemptions=exempt))
		self.assertFalse(self.check_data({'a.rs':data,'b.rs':data}))


# Source snippets are data. Parse the declared language without executing them.
DECLARATIONS = [
	('code.py', 'async def runStock(): pass', 'stock'),
	('code.py', 'class HTTPCompatReader: pass', 'compat'),
	('code.py', 'if ready:\n    a, fresh_copy = pair', 'fresh'),
	('code.py', 'from api import Reader as LegacyReader', 'legacy'),
	('code.py', 'from api import LegacyReader\ndef f():\n    old = api.fresh()', 'PASS'),
	('code.py', 'items = [old for old in source]', 'PASS'),
	('job.sh', 'function compatibility_tmp { :; }', 'tmp'),
	('job.sh', 'old_runner() { :; }', 'old'),
	('job.sh', 'TEMP_DIR=path', 'temp'),
	('job.sh', 'export DATA=1 RNX_SHIM_MODE=2', 'shim'),
	('job.sh', "cat <<'TEXT'\nexport OLD=1\nTEXT\n# function shim", 'PASS'),
	('job.sh', "run() { local old=1; echo 'fresh=1'; }", 'PASS'),
	('tools/final/rnx-jobs', '#!/bin/sh\nexport FRESH_OUTPUT', 'fresh'),
	('api.h', '#define ENGINE_V2(x) (x)', 'v2'),
	('api.h', 'enum Mode { RUN_STOCK = 1 };', 'stock'),
	('api.h', 'typedef void (*LegacyHandler)(int);', 'legacy'),
	('api.h', 'extern int\nexperimental_run(int x);', 'experimental'),
	('api.h', '/* int old; */\n#define RUN(x) legacy_call(x)', 'PASS'),
	('Cargo.toml', '[package]\nname = "fresh-crate"', 'fresh'),
	('Cargo.toml', '[[bin]]\nname = "worker-v3"', 'v3'),
	('Cargo.toml', '[features]\n"compat-mode" = []', 'compat'),
	('Cargo.toml', '[features]\nfast = ["legacy/fast"]', 'PASS'),
]


class DeclarationFixtures(unittest.TestCase):
	def test_sources_are_distinct_and_well_formed(self):
		import ast
		import tomllib
		self.assertEqual(len({(p, s) for p, s, _ in DECLARATIONS}), 22)
		for path, source, component in DECLARATIONS:
			with self.subTest(path=path, source=source):
				if path.endswith('.py'):
					ast.parse(source)
				elif path.endswith('.toml'):
					tomllib.loads(source)
				elif path.endswith('.sh') or path.endswith('rnx-jobs'):
					subprocess.run(['bash', '-n'], input=source + '\n', text=True, check=True)
				if component != 'PASS':
					self.assertIn(component, source.lower())

	def test_non_rust_extractor(self):
		import re
		from preflight import declarations
		for path, source, component in DECLARATIONS:
			names = [name.lower() for _, _, name, _ in declarations(path, source)]
			if component == 'PASS':
				self.assertFalse(any(re.search(r'legacy|stock|fresh|old|shim', name) for name in names))
			else:
				self.assertTrue(any(component in name for name in names), (path, source, names))

	def test_shell_assignments_with_expansions(self):
		from preflight import shell_names
		source = 'tmp=$(mktemp -d) old=$(realpath -- "$1") nested=$(echo $(pwd) && echo x)\n'
		source += 'a=${var:-two words}; stock=$(mktemp -d) run\n'
		self.assertEqual([name for _, _, name, _ in shell_names(source)], ['tmp', 'old', 'nested', 'a'])
