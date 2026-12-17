#!/usr/bin/env python3
"""Fail closed when protected SIMD instruction shapes change before capture."""
from cli_symbols import modules
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

NAMES = ('add_constant', 'fused', 'add_pair', 'zero_null')
PREFIX = 'rune::experimental_column_primitives::simd::'


def shape_key(symbol, prefix):
	if prefix == COUNT_PREFIX and symbol.startswith('<' + prefix + 'Kernel>::'):
		return prefix + 'Kernel::' + symbol.split('>::', 1)[1]
	return symbol


def shapes(text, names=NAMES, prefix=PREFIX, root=None):
	functions = {}
	current = None
	for line in modules.role_names(text.splitlines(), root):
		header = re.match(r'^([0-9a-f]+) <(.+)>:$', line)
		if header:
			current = shape_key(header[2], prefix)
			if not any(current == prefix + name or re.fullmatch(re.escape(prefix + name) + r'::h[0-9a-f]+', current) for name in names):
				current = None
				continue
			if current in functions:
				raise ValueError('duplicate symbol: ' + current)
			functions[current] = []
			continue
		insn = re.match(r'^\s*([0-9a-f]+):\s+([a-z][a-z0-9._]*)\s*(.*?)\s*$', line)
		if current and insn:
			functions[current].append((int(insn[1], 16), insn[2], insn[3]))
	result = {}
	for name in names:
		matches = [rows for symbol, rows in functions.items() if symbol == prefix + name or re.fullmatch(re.escape(prefix + name) + r'::h[0-9a-f]+', symbol)]
		if len(matches) != 1 or not matches[0]:
			raise ValueError('missing/ambiguous protected symbol: ' + name)
		rows = matches[0]
		addresses = {address: i for i, (address, _, _) in enumerate(rows)}
		normal = []
		for _, op, operands in rows:
			# Relocations may change; preserve branch destinations within the
			# function as instruction indices, and external symbol identities.
			if op.startswith('j') or op.startswith('call'):
				m = re.match(r'^([0-9a-f]+) <(.+)>$', operands)
				if m:
					address = int(m[1], 16)
					operands = ('local:' + str(addresses[address])) if address in addresses else re.sub(r'::h[0-9a-f]+', '', m[2])
			if '# ' in operands:
				code, annotation = operands.split('# ', 1)
				if '(%rip)' in code:
					code = re.sub(r'-?0x[0-9a-f]+\(%rip\)', 'RELOC(%rip)', code)
				operands = code.strip()
			normal.append((op, operands))
		result[name] = normal
	return result


def compare(a, b, names=NAMES):
	return {name: {'equal': a[name] == b[name], 'baseline_instructions': len(a[name]), 'candidate_instructions': len(b[name])} for name in names}


def binary_shapes(binary, names=NAMES, prefix=PREFIX, root=None):
	# Validate the entire inventory before selecting by role. Keep the real
	# spelling for objdump, which may print another alias at the same address.
	text = subprocess.check_output(['nm', '-S', '-C', str(binary)], text=True)
	rows = [parts for line in text.splitlines() if len(parts := line.split(maxsplit=3)) == 4]
	keys = modules.role_names([row[3] for row in rows], root)
	wanted = {prefix + name for name in names}
	entries, labels = {}, {}
	for (address, size, _, symbol), key in zip(rows, keys, strict=True):
		role = shape_key(key, prefix)
		if role not in wanted:
			continue
		if role in entries:
			raise ValueError('ambiguous protected symbol: ' + role)
		entries[role] = (int(address, 16), int(size, 16))
		labels[role] = symbol
	if missing := wanted - entries.keys():
		raise ValueError('missing-role: ' + min(missing))
	if prefix == FILL_PREFIX:
		fill_extents(entries)
	chunks = []
	for name in names:
		address, size = entries[prefix + name]
		if size <= 0:
			raise ValueError('empty symbol: ' + name)
		text = subprocess.check_output(['objdump', '-d', '-C', '--no-show-raw-insn',
			'--start-address=' + hex(address), '--stop-address=' + hex(address + size), str(binary)], text=True)
		lines = text.splitlines()
		start = next(i for i, line in enumerate(lines) if line.startswith(f'{address:016x} <'))
		lines[start] = f'{address:016x} <{labels[prefix + name]}>:'
		chunks.append('\n'.join(lines[start:]))
	return shapes('\n'.join(chunks), names, prefix, root)


COUNT_PREFIX = 'rune::experimental_native::boundary::count_kernel::'
LEAVES = ('i_scalar', 'i_pair', 'f_scalar', 'f_pair')
DISPATCH = ('Kernel::select', 'Kernel::count')
COUNT_NAMES = LEAVES + DISPATCH


def count_check(parsed):
	for name in DISPATCH:
		if any(op.startswith('v') for op, _ in parsed[name]):
			raise ValueError('AVX in dispatch: ' + name)
	for name in LEAVES:
		ops = {op for op, _ in parsed[name]}
		cmp = 'vpcmp' if name.startswith('i_') else 'vcmp'
		if not any(op.startswith(cmp) for op in ops) or not ops.intersection({'vpaddq', 'vpsubq'}):
			raise ValueError('missing vector comparison or accumulation: ' + name)


FILL_PREFIX = 'rune::experimental_native::boundary::fill_kernel::'
BASELINE = ('select', 'dispatch', 'portable_one', 'portable_pair')
PACKED = ('avx2_one', 'avx2_pair')
FILL_NAMES = BASELINE + PACKED


def fill_extents(entries):
	spans = []
	for name in FILL_NAMES:
		start, size = entries[FILL_PREFIX + name]
		if size <= 0 or any(lo < start + size and start < hi for lo, hi in spans):
			raise ValueError('empty or overlapping fill symbol: ' + name)
		spans.append((start, start + size))


def reaches_branch(rows, start, end):
	# A jump to a shared return at a lower address is not a loop.
	seen = set()
	work = [start]
	while work:
		i = work.pop()
		if i == end:
			return True
		if i in seen or not 0 <= i < len(rows):
			continue
		seen.add(i)
		op, arg = rows[i]
		if op.startswith('j') and arg.startswith('local:'):
			work.append(int(arg[6:]))
		if not op.startswith(('ret', 'jmp', 'ud2')):
			work.append(i + 1)
	return False


def fill_check(parsed):
	loops = {}
	for name in FILL_NAMES:
		rows = parsed[name]
		if not rows or any(re.match(r'v?fn?m(add|sub)', op) for op, _ in rows):
			raise ValueError('empty or fused: ' + name)
		if name in BASELINE:
			if any(op.startswith('v') for op, _ in rows):
				raise ValueError('AVX in baseline: ' + name)
			continue
		# Count distinct loops, never the unrolled stores of a single stream.
		required = 2 if name == 'avx2_pair' else 1
		loops[name] = []
		for end, (op, arg) in enumerate(rows):
			if not op.startswith('j') or not arg.startswith('local:'):
				continue
			start = int(arg[6:])
			if start >= end or not reaches_branch(rows, start, end):
				continue
			body = rows[start:end]
			if not any(op == 'vcvtdq2pd' or '%ymm' in args for op, args in body):
				continue
			if loops[name] and start <= loops[name][-1][1]:
				raise ValueError('overlapping packed loops in ' + name)
			for opcode in ('vpand', 'vpaddd', 'vcvtdq2pd', 'vmulpd', 'vsubpd'):
				if not any(op == opcode and (op in ('vpand', 'vpaddd') or '%ymm' in args)
						for op, args in body):
					raise ValueError('missing ' + opcode + ' in ' + name)
			if not any(op in ('vmovupd', 'vmovups') and re.match(r'%ymm\d+,.*\(', args)
					for op, args in body):
				raise ValueError('missing packed store in ' + name)
			loops[name].append([start, end])
		if len(loops[name]) != required:
			raise ValueError(f'expected {required} packed loops in {name}')
	return loops


def main():
	p = argparse.ArgumentParser(description=__doc__)
	group = p.add_mutually_exclusive_group()
	group.add_argument('--fills', action='store_true', help='compare ADR 0449 prototype and candidate')
	group.add_argument('--counts', action='store_true', help='compare ADR 0447 prototype and candidate')
	p.add_argument('--baseline', required=True, type=Path)
	p.add_argument('--candidate', required=True, type=Path)
	p.add_argument('--out', required=True, type=Path)
	a = p.parse_args()
	r = {'status': 'FAIL', 'binaries': {}}
	try:
		parsed = []
		for role in ['baseline', 'candidate']:
			binary = getattr(a, role)
			r['binaries'][role] = {'path': str(binary), 'sha256': hashlib.sha256(binary.read_bytes()).hexdigest()}
			if a.fills:
				parsed.append(binary_shapes(binary, FILL_NAMES, FILL_PREFIX))
				r.setdefault('loops', {})[role] = fill_check(parsed[-1])
			elif a.counts:
				parsed.append(binary_shapes(binary, COUNT_NAMES, COUNT_PREFIX))
				count_check(parsed[-1])
			else:
				parsed.append(binary_shapes(binary))
		r['shapes'] = dict(zip(['baseline', 'candidate'], parsed))
		r['comparison'] = compare(*parsed, names=FILL_NAMES if a.fills else COUNT_NAMES if a.counts else NAMES)
		if all(row['equal'] for row in r['comparison'].values()):
			r['status'] = 'PASS'
	except Exception as error:
		r['error'] = repr(error)
	a.out.parent.mkdir(parents=True, exist_ok=True)
	with a.out.open('x') as f:
		json.dump(r, f, indent=2)
		f.write('\n')
	print(r['status'], a.out)
	return 0 if r['status'] == 'PASS' else 1


if __name__ == '__main__':
	raise SystemExit(main())
