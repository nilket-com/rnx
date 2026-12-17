#!/usr/bin/env python3
"""Run checker controls and adopted-history validation before expensive jobs."""
import argparse
import ast
import io
import tempfile
import tomllib
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from commit_subjects import evaluate, git, HistoryError


def require(condition, message):
	if not condition:
		raise ValueError(message)


def digest(value):
	return hashlib.sha256(value).hexdigest()


def census(root):
	def checked_path(parent, name):
		path = Path(name)
		require(path.parts and not path.is_absolute() and ".." not in path.parts, f"unsafe census path: {name}")
		return parent / path
	fixtures = root / "tools/verify/fixtures"
	manifest = json.loads((fixtures / "census_manifest.json").read_bytes())
	rows = manifest["rows"]
	require(manifest["schema"] == 1 and manifest["count"] == len(rows) == 244, "invalid census manifest shape")
	policy = manifest["registration_policy"]
	for name, expected in policy["whole_files_sha256"].items():
		require(digest(checked_path(root, name).read_bytes()) == expected, f"census source hash differs: {name}")
	function = policy["install_core"]
	text = checked_path(root, function["path"]).read_bytes()
	start, end = function["start"].encode(), function["end"].encode()
	require(text.count(start) == 1, "ambiguous census install_core boundary")
	a = text.index(start)
	b = text.index(end, a)
	require(digest(text[a:b]) == function["sha256"], "census install_core hash differs")
	for row in rows:
		name = row["input"]
		data = checked_path(fixtures, name).read_bytes()
		require(len(data) == row["source_bytes"] and digest(data) == row["input_sha256"],
			f"census fixture hash or size differs: {name}")


def python_list(root):
	def names(text):
		listed = set()
		for line in text.splitlines():
			if not line.strip() or line.startswith("#"):
				continue
			fields = line.split("\t", 2)
			require(len(fields) >= 2 and fields[1] in {"port", "delete", "jupyter"}, f"invalid Python list row: {line}")
			path = fields[0]
			is_test = Path(path).name.startswith("test_") and path.endswith(".py")
			require(is_test == (len(fields) == 3 and bool(fields[2])), f"invalid Python test route: {path}")
			require(path not in listed, f"duplicate Python list row: {path}")
			listed.add(path)
		return listed
	path = "tools/python-files.txt"
	listed = names((root / path).read_text())
	tracked = set(filter(None, git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.py").split("\0")))
	require(listed == tracked, f"Python list and checkout differ: {sorted(listed ^ tracked)}")
	prior = names(git(root, "show", f"HEAD^:{path}"))
	require(listed <= prior, f"the Python list may only shrink: {sorted(listed - prior)}")


def nightly_lint(root):
	routes = json.loads((root / "tools/final/lint-package-no-std.json").read_bytes())
	writer, runner = routes["writer"], routes["runner"]
	require(isinstance(writer, str) and re.fullmatch(r"\+nightly-\d{4}-\d{2}-\d{2}", writer),
		"lint-package-no-std Cargo writer requires a dated nightly")
	require(writer == runner,
		"lint-package-no-std Cargo writer and runner use different toolchains")


def worktree_checks(root, development):
	subprocess.run([sys.executable, "-B", str(root / "ci/hygiene.py"), "--repo", str(root)],
		cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=True)
	evaluate(root, development=development)


def static_phase(root, development):
	sys.path.insert(0, str(root / "tools/column"))
	from child_result import source
	started = time.monotonic()
	result = {"status": "FAIL", "phase": "static", "publication_eligible": False}
	try:
		result["candidate"] = git(root, "rev-parse", "HEAD").strip()
		result["source"] = source(root)
		census(root)
		python_list(root)
		nightly_lint(root)
		worktree_checks(root, development)
		require(result["candidate"] == git(root, "rev-parse", "HEAD").strip()
			and result["source"] == source(root), "source changed during static checks")
		result["status"] = "PASS"
	except subprocess.CalledProcessError as error:
		result["error"] = error.stdout or str(error)
	except (HistoryError, KeyError, OSError, ValueError) as error:
		result["error"] = str(error)
	result["seconds"] = time.monotonic() - started
	print(json.dumps(result, indent=2))
	return result["status"] != "PASS"


class PythonNames(ast.NodeVisitor):
	def __init__(self):
		self.scopes = ['file']
		self.rows = []

	def emit(self, node, name, kind):
		self.rows.append(('::'.join(self.scopes), 'python.' + kind, name, node.lineno))

	def scope(self, node):
		self.emit(node, node.name, 'class' if isinstance(node, ast.ClassDef) else 'function')
		self.scopes.append(node.name)
		self.generic_visit(node)
		self.scopes.pop()

	visit_ClassDef = visit_FunctionDef = visit_AsyncFunctionDef = scope

	def visit_Name(self, node):
		if len(self.scopes) == 1 and isinstance(node.ctx, ast.Store):
			self.emit(node, node.id, 'module')

	def visit_alias(self, node):
		if node.asname:
			self.emit(node, node.asname, 'alias')

	def pattern(self, node):
		name = getattr(node, 'name', None) or getattr(node, 'rest', None)
		if name and len(self.scopes) == 1:
			self.emit(node, name, 'module')
		self.generic_visit(node)

	visit_MatchAs = visit_MatchStar = visit_MatchMapping = visit_ExceptHandler = pattern

	def skip(self, node):
		pass

	visit_ListComp = visit_DictComp = visit_GeneratorExp = visit_SetComp = visit_Lambda = skip


def shell_names(text):
	# Preserve shell operators while masking quoted material and expansions.
	here = []
	owner = 'file'
	depth = 0
	quote = None
	closing = []
	for n, line in enumerate(text.replace('\\\n', '').splitlines(), 1):
		if here:
			if line.lstrip('\t') == here[0]:
				here.pop(0)
			continue
		code = ''
		i = 0
		while i < len(line):
			c = line[i]
			if c == '\\' and quote != "'":
				i += 2
				code += '_'
				continue
			if quote:
				if c == quote:
					quote = None
			elif line.startswith(('$(', '${'), i):
				# The expansion belongs to one shell word even with spaces,
				# pipelines, nested commands or parameter defaults inside.
				closing.append(')' if line[i+1] == '(' else '}')
				i += 1
				code += '_'
			elif closing and c == closing[-1]:
				closing.pop()
			elif closing and c == '(':
				closing.append(')')
			elif c in "'\"`":
				quote = c
				code += '_'
			elif closing:
				pass
			elif c == '#' and (not code or code[-1] in ' \t;&|('):
				break
			elif c == '<' and (m := re.match(r"""(?<!<)<<-?\s*['"]?([A-Za-z_]\w*)['"]?""", line[i:])) and (not i or line[i-1] != '<'):
				here.append(m[1])
				i += len(m[0])
				continue
			else:
				code += c
			i += 1
		for part in re.split(r'[;&|]|(?<!\S)([{}])(?=\s|$)', code):
			if not part:
				continue
			if part == '{':
				depth += 1
				continue
			if part == '}':
				depth = max(depth-1, 0)
				if not depth:
					owner = 'file'
				continue
			m = re.fullmatch(r'\s*(?:function\s+([\w.-]+)(?:\s*\(\s*\))?|([\w.-]+)\s*\(\s*\))\s*', part)
			if m:
				owner = 'file::' + (m[1] or m[2])
				yield 'file', 'shell.function', m[1] or m[2], n
				continue
			words = re.sub(r'^\s*(?:then|else|do|if|while)\s+', '', part).split()
			if not words:
				continue
			if words[0] == 'export' or (words[0] in {'typeset','declare'} and any(re.match('-[a-zA-Z]*x', w) for w in words[1:])):
				for word in words[1:]:
					if m := re.fullmatch(r'([A-Za-z_]\w*)(?:\+?=.*)?', word):
						yield owner, 'shell.export', m[1], n
			elif owner == 'file' and all(re.match(r'[A-Za-z_]\w*\+?=', w) for w in words):
				for word in words:
					yield owner, 'shell.module', re.match(r'\w+', word)[0], n
	require(not quote and not here and not closing, 'unterminated shell quote or here document')


def header_names(text):
	text = re.sub(r"""/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'""",
		lambda m: re.sub(r'[^\n]', ' ', m[0]), text.replace('\\\n', ''), flags=re.S)
	for m in re.finditer(r'^[ \t]*#[ \t]*define\s+(\w+)', text, re.M):
		yield 'file', 'header.macro', m[1], text.count('\n', 0, m.start())+1
	text = re.sub(r'^[ \t]*#.*$', '', text, flags=re.M)
	decl = ''
	level = 0
	for token in re.findall(r'\w+|[^\w]', text):
		if token == '{':
			if not level:
				tag = re.search(r'\b(struct|enum|union)\s*(\w*)\s*$', decl)
				if tag and tag[2]:
					yield 'file', 'header.type', tag[2], text.count('\n', 0, tag.start())+1
				elif not tag:
					fn = re.search(r'(\w+)\s*\(', decl)
					require(fn, f'unsupported C definition: {decl}')
					yield 'file', 'header.function', fn[1], 1
				body = ''
			level += 1
		elif token == '}':
			level -= 1
			require(level >= 0, 'extra C brace')
			if not level:
				if tag and tag[1] == 'enum':
					for item in body.split(','):
						if m := re.match(r'\s*(\w+)', item):
							yield 'file::' + tag[2] if tag[2] else 'file', 'header.enum', m[1], 1
				if not tag or 'typedef' not in decl:
					decl = ''
		elif level:
			body += token
		elif token == ';':
			stmt, decl = decl.strip(), ''
			if not stmt or stmt.startswith('_Static_assert'):
				continue
			field = re.search(r'\(\s*\*\s*(\w+)\s*\)', stmt)
			fn = re.search(r'(\w+)\s*\(', stmt)
			if field or fn:
				yield 'file', 'header.typedef' if stmt.startswith('typedef ') else 'header.function', (field or fn)[1], 1
			else:
				for item in stmt.split(','):
					name = re.search(r'(\w+)\s*(?:\[.*\])?$', item.split('=')[0].strip())
					require(name, f'unsupported C declarator: {item}')
					yield 'file', 'header.typedef' if stmt.startswith('typedef ') else 'header.object', name[1], 1
		else:
			decl += token
	require(not level and not decl.strip(), f'incomplete C declaration: {decl}')


def declarations(path, text):
	if path.endswith('.py'):
		scan = PythonNames()
		scan.visit(ast.parse(text, filename=path))
		yield from scan.rows
	elif path.endswith('.sh') or re.match(r'^#!.*\b(?:ba|da|k|z)?sh\b', text):
		yield from shell_names(text)
	elif path.endswith('.h'):
		yield from header_names(text)
	elif Path(path).name == 'Cargo.toml':
		doc = tomllib.loads(text)
		for table in ('package', 'lib', 'bin', 'test', 'bench', 'example'):
			rows = doc.get(table, [])
			for row in rows if isinstance(rows, list) else [rows]:
				if 'name' in row:
					yield 'file::' + table, 'cargo.name', row['name'], 1
		for feature in doc.get('features', {}):
			yield 'file::features', 'cargo.feature', feature, 1


NAMING_PLAN = '1d7ed76c3af89767aadbc94adf39c45ca010a00d'
NAMING_BASE = '4971151f2ba4a6538c33a86e5adb9726331e0690'
BASELINE = 'ci/execute_guard/naming.baseline.tsv'
EXCEPTIONS = 'ci/execute_guard/naming.exceptions.tsv'


def naming_stream(root, generate=False):
	def run(*args, data=None, extra=None):
		return subprocess.run(['git', '--no-replace-objects', '-c', 'diff.renames=true',
			'-c', 'diff.renameLimit=0', *args], cwd=root, check=True, input=data,
			env=dict(os.environ, LC_ALL='C', GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL='/dev/null', **(extra or {})),
			stdout=subprocess.PIPE).stdout

	def tree(rev):
		return run('rev-parse', '--verify', rev+'^{tree}').decode().strip()

	def inventory(key):
		files = {}
		for row in run('ls-tree','-rz',key).decode().split('\0')[:-1]:
			meta, path = row.split('\t', 1)
			mode, kind, oid = meta.split()
			require(mode in ('100644','100755') and kind=='blob' and path not in files and
				not re.search(r'[\x00-\x1f]',path), f'unsafe naming entry {path}')
			files[path] = oid
		return files

	def read(oids):
		stream = io.BytesIO(run('cat-file','--batch',data=''.join(x+'\n' for x in oids).encode()))
		for oid in oids:
			key, kind, size = stream.readline().decode().split()
			require(key == oid and kind=='blob', 'bad naming object')
			body = stream.read(int(size))
			require(len(body)==int(size) and stream.read(1)==b'\n', 'short blob')
			yield body
		require(not stream.read(), 'excess blobs')

	def frame(*args):
		for value in args:
			require('\0' not in value, 'invalid naming field')
			yield value.encode() + b'\0'

	chain = run('rev-list','--first-parent','--reverse',NAMING_BASE+'..HEAD').decode().splitlines()
	require(chain and chain[0] == NAMING_PLAN and run('rev-parse',NAMING_PLAN+'^').decode().strip()==NAMING_BASE,
		'wrong naming predecessor')
	require(not run('ls-files','-u'), 'unmerged naming entries')
	print('naming ' + run('--version').decode().strip(), file=sys.stderr)
	trees = [(rev,tree(rev)) for rev in [NAMING_BASE,*chain]]
	if run('status','--porcelain','-uno') or generate:
		with tempfile.TemporaryDirectory() as folder:
			env = {'GIT_INDEX_FILE':str(Path(folder)/'index')}
			run('read-tree',run('write-tree').decode().strip(),extra=env)
			run('add','-u','--','.',extra=env)
			trees.append(('worktree',run('write-tree',extra=env).decode().strip()))
	previous = {}
	last = None
	for rev, key in trees:
		files = inventory(key)
		removed = sorted(p for p in previous if previous[p]!=files.get(p))
		paths = sorted(p for p in files if files[p]!=previous.get(p))
		diff = b'' if not last else run('diff-tree','-r','--no-commit-id','--name-status','-z',
			'--no-ext-diff','--no-textconv','--diff-algorithm=myers','-M50%','-l0',last,key)
		print('naming input', key, 'diff-sha256', hashlib.sha256(diff).hexdigest(), file=sys.stderr)
		yield from frame('tree',rev,diff.decode().replace('\0','\x1f'),''.join(p+'\n' for p in removed),str(len(paths)))
		for path, data in zip(paths, read([files[p] for p in paths]), strict=True):
			source = data.decode() if path.endswith(('.rs','.py','.h','.sh')) or Path(path).name=='Cargo.toml' or data.startswith(b'#!') else ''
			yield from frame(path,source if path.endswith('.rs') else '')
			try:
				for owner,kind,name,line in declarations(path,source):
					yield from frame('decl',owner,kind,name,str(line))
			except (ValueError,SyntaxError) as error:
				raise ValueError(f'{path}: {error}') from error
			yield from frame('done')
		if rev in (NAMING_BASE,NAMING_PLAN):
			yield from frame('plan','','')
		else:
			mode = 'generate' if rev=='worktree' and generate else 'check'
			baseline, entries = read([files[BASELINE],files[EXCEPTIONS]])
			yield from frame(mode,baseline.decode(),entries.decode())
		previous,last = files,key
	yield from frame('end')


def main():
	parser = argparse.ArgumentParser(description=__doc__)
	parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
	parser.add_argument("--check-naming", action="store_true", help="run the naming reader alone")
	parser.add_argument("--write-naming", action="store_true", help="write only surviving debt after validating all entries")
	parser.add_argument("--static", action="store_true", help="run source checks before any compilation")
	parser.add_argument("--development", action="store_true", help="check an unsigned implementation or worktree")
	args = parser.parse_args()
	root = Path(git(args.repo, "rev-parse", "--show-toplevel").strip())
	if args.write_naming or args.check_naming:
		require(not args.static and not os.environ.get("RNX_FINAL_GUARD_ROUTE"), "development only")
		result = subprocess.run(["cargo", "run", "--locked", "--offline", "--quiet",
			"--manifest-path", str(root / "ci/execute_guard/Cargo.toml"), "--", "--naming"],
			input=b"".join(naming_stream(root, args.write_naming)), cwd=root, check=True, stdout=subprocess.PIPE)
		if args.write_naming:
			(root / BASELINE).write_bytes(result.stdout)
		return 0
	if args.static:
		return static_phase(root, args.development)
	guard = ["cargo", "run", "--locked", "--quiet"]
	if route := os.environ.pop("RNX_FINAL_GUARD_ROUTE", None):
		guard = [os.environ.pop("RNX_FINAL_GUARD_CONTROLLER"), "build-cargo", route, *guard]
	else:
		guard.extend(["--target-dir", str(root / "target/execute-guard")])
	subprocess.run([*guard, "--manifest-path", str(root / "ci/execute_guard/Cargo.toml"), "--", str(root), "--preflight"], cwd=root,
		input=b"".join(naming_stream(root)), check=True)

	subprocess.run([sys.executable, "-B", str(root / "ci/hygiene.py"), "--repo", str(root)], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_hygiene.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"),
		"-p", "test_commit_subjects.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_archive_data.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_history_ids.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_disk_space.py"], cwd=root, check=True)
	subprocess.run([sys.executable, "-B", "-m", "unittest", "discover", "-s", str(root / "ci"), "-p", "test_disk_launchers.py"], cwd=root, check=True)

	subjects = [sys.executable, "-B", str(root / "ci/commit_subjects.py"), "--repo", str(root)]
	if args.development or os.environ.get("RNX_FINAL_DEVELOPMENT") == "1":
		subjects.append("--development")
	subprocess.run(subjects, cwd=root, check=True)
	return 0


if __name__ == "__main__":
	sys.exit(main())
