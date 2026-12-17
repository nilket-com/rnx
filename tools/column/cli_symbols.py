"""Exact plain-map boundaries, excluding the consuming reuse sibling."""
import subprocess
import sys
from pathlib import Path

MEASURE = Path(__file__).resolve().parents[2] / 'rune/tools/xtask/measure'
sys.path.insert(0, str(MEASURE))
try:
	import callgrind as modules
finally:
	sys.path.pop(0)
if Path(modules.__file__).resolve() != MEASURE / 'callgrind.py':
	raise ImportError('unexpected measurement controller')


def role_lines(text, column=2, root=None):
	rows = [line.split(maxsplit=column) for line in text.splitlines()]
	symbols = [r[-1] for r in rows if len(r) == column+1]
	keys = iter(modules.role_names(symbols, root))
	return [' '.join([*r[:-1], next(keys)]) if len(r)==column+1 else ' '.join(r) for r in rows]



def symbols(binary):
	raw = subprocess.check_output(["nm", str(binary)], text=True).splitlines()
	demangled = subprocess.check_output(["nm", "-C", str(binary)], text=True).splitlines()
	by_address = {}
	for line in raw:
		fields = line.split()
		if len(fields) == 3:
			by_address.setdefault(fields[0], []).append(fields[2])
	answer = {}
	for role, fragments in {
		"map": ["FunctionHandler", "::call_impl", "rnx_polars::column::script::map,"],
		"worker": ["rnx_polars::column::apply_joined::<"],
	}.items():
		matches = [line.split()[0] for line in demangled if all(f in line for f in fragments)]
		assert len(matches) == 1, (role, matches)
		names = by_address[matches[0]]
		assert len(names) == 1, (role, names)
		answer[role] = names[0]
	return answer



def invocation_phase_symbols(binary, source, root=None):
	"""Identify the prepared entry and the seven executor bodies in the paired ELF."""
	body = source.split("\n\tfn invoke_args<")
	if len(body) != 2:
		raise ValueError("ambiguous invoke_args source")
	before, marker, after = body[1].partition("let result = (|| {")
	if (not marker or "(||" in before or not after.lstrip().startswith("if store.is_closed()")
			or "self.enter(code, store, function, args, None)" not in after.partition("'frames: loop")[0]):
		raise ValueError("unreviewed invoke_args body")
	owner = "<rune::experimental_core::execute::Executor>::invoke_args"
	cache = "rune::experimental_core::region::cache::"
	expected = set()
	for native, collections, recursion, methods in (
		(False, False, False, False),
		(True, False, False, False), (True, True, False, False),
		(True, False, True, False), (True, True, True, False),
		(True, False, True, True), (True, True, True, True),
	):
		flags = ", ".join(str(v).lower() for v in (native, collections, recursion, methods))
		program = "methods::MethodProgram" if methods else "recursion::RecursiveProgram"
		expected.add(f"{owner}::<{flags}, {cache}{program}>::{{closure#0}}")
	entry = "<rune::experimental_core::execute::PreparedInvocation>::invoke"
	raw = subprocess.check_output(["nm", "--defined-only", str(binary)], text=True)
	names = {}
	for line in raw.splitlines():
		fields = line.split(maxsplit=2)
		if len(fields) == 3:
			names.setdefault(fields[0], []).append(fields[2])
	demangled = subprocess.check_output(["nm", "-C", "--defined-only", str(binary)], text=True)
	rows = [fields for line in demangled.splitlines() if len(fields := line.split(maxsplit=2)) == 3]
	keys = modules.role_names([row[2] for row in rows], root)
	found = {}
	for (addr, _, name), key in zip(rows, keys, strict=True):
		if key == entry or (key.startswith(owner + "::<") and key.endswith(">::{closure#0}")):
			if key in found or len(names.get(addr, [])) != 1 or key not in expected | {entry}:
				raise ValueError("ambiguous-role")
			found[key] = name, names[addr][0]
	if set(found) != expected | {entry}:
		raise ValueError("missing-role")
	if len({raw for _, raw in found.values()}) != len(found):
		raise ValueError("ambiguous-role")
	return found.pop(entry)[1], dict(found.values())
