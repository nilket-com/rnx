"""ADR 0233: admit I64 adapters and one outlined per-call preparation frame."""
import argparse
import hashlib
import json
import re
from cli_symbols import modules
from pathlib import Path
import subprocess
from reuse_instances import evaluate as original, inventory

PREFIX = 'rune::experimental_core::column::run::predicate::'
ADAPTERS = {PREFIX + name for name in ('i64_comparison_scalar', 'i64_comparison_avx2')}

PREPARE = 'rune::experimental_core::column::plan::prepare'


def evaluate(before, after):
	filtered = after.copy()
	admitted = {}
	for name in ADAPTERS | {PREPARE}:
		if before[name] == 0 and after[name] == 1:
			admitted[name] = 1
			del filtered[name]
	reviewed = original(before, filtered)
	return dict(status=reviewed['status'] if after[PREPARE] == 1 else 'FAIL',
		raw=original(before, after), reviewed=reviewed, admitted=admitted,
		outlined_per_call={PREPARE: after[PREPARE]})


# Contemporary release evidence is separate from the historical transition above.
PLAN = 'rune::experimental_core::column::plan::'
PREPARE_OWNER = '<rune::experimental_core::column::PreparedColumn>::prepare'
PREPARE_SITES = (
	(165, 14), (207, 22), (211, 22), (215, 22), (224, 25), (235, 42), (235, 57),
	(306, 14), (315, 13), (332, 21), (333, 21), (335, 33), (339, 9), (351, 39),
	(361, 31), (367, 17), (369, 51), (374, 16), (375, 47), (381, 10),
)


def _unique(symbols, key):
	rows = symbols.get(key, [])
	if not rows:
		raise ValueError('missing-role: ' + key)
	if len(rows) != 1 or rows[0][1] <= 0:
		raise ValueError('ambiguous-role: ' + key)
	return rows[0]


def _owner(symbols, leaf, caller, sites, locations, calls, outside=()):
	# Do not use reuse_instances' legacy cancellation rename for this proof.
	count = len(symbols.get(leaf, []))
	owner = leaf if count else caller
	for name in symbols:
		if name != leaf and (name == leaf.split('::<')[0] or name.startswith(leaf.split('::<')[0] + '::<')):
			raise ValueError('wrong-specialization')
	start, size = _unique(symbols, owner)
	def inside(pc):
		return start <= pc < start + size
	if any(inside(pc) for pc in outside):
		raise ValueError('source-locations: outside-callee-span')
	if sorted(site for _, site in locations) != list(sites) or len({pc for pc, _ in locations}) != len(sites):
		raise ValueError('source-locations')
	if any(not inside(pc) for pc, _ in locations):
		raise ValueError('multiple-owners')
	if len(calls) != 1 or not inside(calls[0]):
		raise ValueError('helper-outside-owner')
	return dict(mode='outlined' if count else 'inlined', raw_count=count, owner=owner,
		address=start, size=size, references=locations, helper_call=calls[0])


def _span(data, function, digest):
	# The pin covers the header through the top-level closing brace.
	lines = data.splitlines(keepends=True)
	header = ('pub(super) fn ' + function + '(\n').encode()
	if lines.count(header) != 1:
		raise ValueError('source-span')
	start = lines.index(header)
	stop = lines.index(b'}\n', start + 1) + 1
	if hashlib.sha256(b''.join(lines[start:stop])).hexdigest() != digest:
		raise ValueError('source-body')
	return start + 1, stop


def _locations(elf, filename, alternate, first, last):
	# Reject a second namespace even when the expected locations also exist.
	addresses = {}
	for path in (filename, alternate):
		needle = str(path).encode()
		for start, length, offset in elf.loads:
			pos = elf.data.find(needle, offset, offset + length)
			while pos >= 0:
				addresses[start + pos - offset] = needle
				pos = elf.data.find(needle, pos + 1, offset + length)
	result = {}
	wrong_root = False
	for slot, ptr in elf.relocations.items():
		if ptr not in addresses or int.from_bytes(elf.read(slot + 8, 8), 'little') != len(addresses[ptr]):
			continue
		loc = elf.location(slot)
		if loc['file'] != str(filename):
			wrong_root = True
			continue
		# Keep other functions' locations so references inside this owner fail.
		result[slot] = (loc['line'], loc['column']) if first <= loc['line'] <= last else None
	if not result:
		raise ValueError('missing-source')
	if wrong_root:
		raise ValueError('wrong-location-root')
	return result


def _references(binary, elf, locations, helpers):
	# Scan every function, including callers outside the approved family.
	instruction = re.compile(r'^\s*([0-9a-f]+):\s+(lea|call)\s+(.*)')
	rip = re.compile(r'%rip.*# ([0-9a-f]+) ')
	direct = re.compile(r'([0-9a-f]+) ')
	with subprocess.Popen(['objdump', '-d', '-w', '--no-show-raw-insn', str(binary)],
			stdout=subprocess.PIPE, text=True) as proc:
		for line in proc.stdout:
			if 'lea ' not in line and 'call ' not in line:
				continue
			m = instruction.match(line)
			if not m:
				continue
			pc = int(m[1], 16)
			ref = rip.search(m[3])
			if m[2] == 'lea':
				if ref and (slot := int(ref[1], 16)) in locations:
					role, site = locations[slot]
					yield role, pc, site
			else:
				if ref:
					target = elf.pointer(int(ref[1], 16))
				elif addr := direct.match(m[3]):
					target = int(addr[1], 16)
				else:
					continue
				if target in helpers:
					yield helpers[target], pc, 'call'
		if proc.wait():
			raise ValueError('disassembly-failed')


def release_owners(binary, digest, source, rev):
	from masked_float_instances import MASKED
	from elf_targets import Elf
	source = Path(source).resolve(strict=True)
	roots, lookup = modules.revision(source, rev)
	elf = Elf(binary)
	if hashlib.sha256(elf.data).hexdigest() != digest:
		raise ValueError('binary-digest')
	roles = {
		'R42': (PREPARE, PREPARE_OWNER, PLAN + 'fast', 'plan.rs', 'prepare',
			'fb189f7672bd6b59560332f4bc026de8496c587771a197390a4826ebb09c3cca', PREPARE_SITES),
		'R45': MASKED,
	}
	text = subprocess.check_output(['nm', '-S', '-C', '--defined-only', str(binary)], text=True)
	rows = [row for line in text.splitlines() if len(row := line.split(maxsplit=3)) == 4]
	keys = modules.role_names([row[3] for row in rows], roots[0])
	symbols = {}
	for (addr, size, kind, name), key in zip(rows, keys, strict=True):
		if kind in ('t', 'T', 'w', 'W'):
			symbols.setdefault(key, []).append((int(addr, 16), int(size, 16)))
	locations, helpers, bindings = {}, {}, {}
	for role, (leaf, caller, helper, file, function, pin, sites) in roles.items():
		core = modules.MODULES[0]
		suffix = '/column/' + file
		path = lookup(modules.REPO + '/' + core[0] + suffix)
		other = core[1 - core.index(roots[0])]
		alternate = source / (modules.REPO + '/' + other + suffix)
		data = subprocess.check_output(['git', '--no-replace-objects', 'show', rev + ':' + path], cwd=source)
		first, last = _span(data, function, pin)
		bindings[role] = dict(path=path, first=first, last=last, body_sha256=pin)
		for slot, site in _locations(elf, source / path, alternate, first, last).items():
			locations[slot] = role, site
		for key in (helper, leaf if leaf in symbols else caller):
			addr, _ = _unique(symbols, key)
			if len(elf.code(addr)) != 1:
				raise ValueError('ambiguous-role: ' + key)
		helpers[_unique(symbols, helper)[0]] = role
	for adapter in ADAPTERS:
		_unique(symbols, adapter)
	refs, calls, outside = ({k: [] for k in roles} for _ in range(3))
	for role, pc, site in _references(binary, elf, locations, helpers):
		if site == 'call':
			calls[role].append(pc)
		elif site is None:
			outside[role].append(pc)
		else:
			refs[role].append((pc, site))
	if hashlib.sha256(binary.read_bytes()).hexdigest() != digest:
		raise ValueError('binary-digest')
	return {k: dict(_owner(symbols, spec[0], spec[1], spec[-1], refs[k], calls[k], outside[k]), source=bindings[k])
		for k, spec in roles.items()}


def main():
	p = argparse.ArgumentParser(description=__doc__)
	p.add_argument('--baseline', required=True, type=Path)
	p.add_argument('--candidate', required=True, type=Path)
	p.add_argument('--out', required=True, type=Path)
	a = p.parse_args()
	rows = [inventory(subprocess.check_output(['nm', '-C', str(b)], text=True))
		for b in (a.baseline, a.candidate)]
	assert all(rows), 'empty column inventory'
	r = evaluate(*rows)
	r.update(baseline=dict(rows[0]), candidate=dict(rows[1]))
	a.out.parent.mkdir(parents=True, exist_ok=True)
	a.out.write_text(json.dumps(r, indent=2) + '\n')
	print(r['status'], a.out)
	return r['status'] != 'PASS'


if __name__ == '__main__':
	raise SystemExit(main())
