"""User-approved ELF-object accounting: exact program work, bounded system work."""
from collections import defaultdict, namedtuple
import hashlib
import os
from fractions import Fraction
from pathlib import Path
import re
import struct

DYNAMIC_OBJECTS = {"libc.so.6", "ld-linux-x86-64.so.2"}


_Map = namedtuple("_Map", "start end permissions offset device inode path")
_Load = namedtuple("_Load", "offset start file_end memory_end permissions")


def _load_geometry(data, page):
	"""Read the page intervals of the fixed host's ELF64 x86-64 shared objects."""
	header = struct.Struct("<16sHHIQQQIHHHHHH")
	program = struct.Struct("<IIQQQQQQ")
	if len(data) < header.size:
		raise ValueError("truncated mapped library ELF")
	ident, kind, machine, version, _, phoff, _, _, ehsize, phsize, phnum, *_ = header.unpack_from(data)
	if (ident[:7] != b"\x7fELF\x02\x01\x01" or (kind, machine, version) != (3, 62, 1)
		or ehsize != header.size or phsize != program.size or not 0 < phnum < 0xffff
		or phoff < ehsize or phoff + phsize * phnum > len(data)):
		raise ValueError("invalid mapped library ELF program table")

	def round_up(value):
		return (value + page - 1) // page * page

	loads = []
	for index in range(phnum):
		kind, flags, offset, vaddr, _, filesz, memsz, _ = program.unpack_from(data, phoff + index * phsize)
		if kind != 1:
			continue
		if (not 0 < filesz <= memsz or offset + filesz > len(data) or offset % page != vaddr % page
			or flags & ~7 or vaddr + memsz >= 1 << 64):
			raise ValueError("invalid mapped library PT_LOAD geometry")
		permissions = "".join(c if flags & bit else "-" for c, bit in zip("rwx", (4, 2, 1))) + "p"
		loads.append(_Load(offset // page * page, vaddr // page * page,
			round_up(vaddr + filesz), round_up(vaddr + memsz), permissions))
	if not loads or any(a.memory_end > b.start for a, b in zip(loads, loads[1:])):
		raise ValueError("overlapping or absent mapped library PT_LOAD")
	return loads


def _maps(text, page):
	rows = []
	for line in text.splitlines():
		extent, perms, offset, device, inode, *name = line.split(maxsplit=5)
		start, end = (int(n, 16) for n in extent.split("-"))
		offset = int(offset, 16)
		major, minor = (int(n, 16) for n in device.split(":"))
		if (start >= end or start % page or end % page or offset % page
			or (rows and rows[-1].end > start) or not re.fullmatch("[r-][w-][x-][ps]", perms)):
			raise ValueError("unordered or invalid native mapping")
		rows.append(_Map(start, end, perms, offset, os.makedev(major, minor), int(inode), name[0] if name else ""))
	return rows


def _library_bss_ends(path, expected_sha256, mappings, page):
	# Bind the map identity and segment geometry to the same verified ELF bytes.
	with Path(path).open("rb") as stream:
		stat = os.fstat(stream.fileno())
		data = stream.read()
	if hashlib.sha256(data).hexdigest() != expected_sha256:
		raise ValueError(f"unexpected mapped library: {path}")
	if any((row.device, row.inode) != (stat.st_dev, stat.st_ino) for row in mappings):
		raise ValueError(f"library mapping identity changed: {path}")
	loads = _load_geometry(data, page)
	bias = mappings[0].start - loads[0].start
	mapped = iter(mappings)
	bss = []
	for load in loads:
		cursor = bias + load.start
		end = bias + load.file_end
		while cursor < end:
			row = next(mapped, None)
			# A RELRO page may remove write permission from part of a PT_LOAD.
			if (row is None or row.start != cursor or row.end > end
				or row.offset != load.offset + cursor - (bias + load.start)
				or row.permissions not in (load.permissions, load.permissions.replace("w", "-"))):
				raise ValueError(f"library mapping disagrees with ELF PT_LOAD: {path}")
			cursor = row.end
		if load.memory_end > load.file_end:
			if load.permissions[1] != "w":
				raise ValueError(f"library BSS is outside a writable PT_LOAD: {path}")
			bss.append((end, bias + load.memory_end, load.permissions))
	if next(mapped, None) is not None:
		raise ValueError(f"extra file-backed library mapping: {path}")
	return bss


def native_stack_mapping_count(text, executable, libraries):
	"""Count the pre-stack mappings with a boundary at each proven ELF BSS end."""
	page = os.sysconf("SC_PAGE_SIZE")
	rows = _maps(text, page)
	stacks = [i for i, row in enumerate(rows) if row.path == "[stack]"]
	if len(stacks) != 1 or stacks[0] == 0:
		raise ValueError("invalid native stack map")
	stack_index, = stacks
	count = stack_index
	named = defaultdict(list)
	for row in rows:
		if row.path.startswith("/") and row.path != executable:
			named[row.path].append(row)
	if named.keys() != libraries.keys():
		raise ValueError("loaded library set differs from frozen outer reference")
	by_start = {row.start: row for row in rows}
	for path, digest in libraries.items():
		for start, end, permissions in _library_bss_ends(path, digest, named[path], page):
			row = by_start.get(start)
			if (row is None or row.end < end or row.permissions != permissions
				or row.offset or row.device or row.inode or row.path):
				raise ValueError(f"anonymous BSS mapping disagrees with ELF: {path}")
			if row.end > end and start < rows[stack_index].start:
				count += 1
	return count



def account(path, binary, engine=None, *, system_window=False):
	text = Path(path).read_text()
	if not re.search(r"^positions: instr line$", text, re.M) or not re.search(r"^events: Ir$", text, re.M):
		raise ValueError("unsupported profile format")
	objects, functions = {}, {}
	for line in text.splitlines():
		m = re.fullmatch(r"c?(ob|fn)=\((\d+)\) (.+)", line)
		if m:
			kind, key, name = m.groups()
			(objects if kind == "ob" else functions)[key] = name
	own = defaultdict(int)
	obj = fn = None
	call = False
	for line in text.splitlines():
		m = re.fullmatch(r"(ob|fn)=\((\d+)\)(?: .+)?", line)
		if m:
			if m[1] == "ob":
				obj = m[2]
			else:
				fn, call = m[2], False
			continue
		if line.startswith("calls="):
			call = True
			continue
		fields = line.split()
		if fn is not None and len(fields) == 3 and re.fullmatch(r"(?:0x[0-9a-fA-F]+|[+-]?\d+|\*)", fields[0]) and re.fullmatch(r"[+-]?\d+|\*", fields[1]):
			if not call:
				own[objects[obj], functions[fn]] += int(fields[2])
			call = False
	total = int(re.search(r"^summary: (\d+)$", text, re.M)[1])
	if sum(own.values()) != total:
		raise ValueError("object self costs do not reconcile with summary")
	rnx, dynamic, other = {}, {}, {}
	products = {str(Path(binary).resolve()): 0}
	if engine is not None:
		products[str(Path(engine).resolve())] = 0
		if len(products) != 2:
			raise ValueError("runner and engine coincide")
	for (obj, fn), cost in own.items():
		name = str(Path(obj).resolve()) if obj != "???" else obj
		if name in products:
			products[name] += cost
			rnx[fn] = rnx.get(fn, 0) + cost
		elif Path(obj).name in DYNAMIC_OBJECTS:
			dynamic[obj + "::" + fn] = cost
		else:
			# Never apply the proposed libc allowance to unidentified objects.
			other[obj + "::" + fn] = cost
	if not rnx and not system_window:
		raise ValueError("measured binary has no self instructions")
	return {**({"product_objects": products} if engine is not None else {}), "total_Ir": total, "rnx_Ir": sum(rnx.values()),
		"dynamic_Ir": sum(dynamic.values()), "other_Ir": sum(other.values()),
		"rnx_functions": rnx, "dynamic_functions": dynamic, "other_functions": other}


def loader_instructions(accounting, loader):
	"""Self costs for the exact loader object; an absent object has no observation."""
	costs = [cost for symbol, cost in accounting["dynamic_functions"].items() if symbol.startswith(loader + "::")]
	return sum(costs) if costs else None


def comparison(left, right):
	if set(left) != set(right):
		raise ValueError("comparison cases differ")
	rows = []
	for key in sorted(left):
		for index, (a, b) in enumerate(zip(left[key], right[key], strict=True)):
			deltas = {}
			for category in ("rnx_functions", "other_functions"):
				fa, fb = a[category], b[category]
				for name in fa.keys() | fb.keys():
					delta = fb.get(name, 0) - fa.get(name, 0)
					if delta:
						deltas[category + "::" + name] = delta
			rows.append({"case": key, "call": index + 1, "exact_partition_deltas": deltas,
				"dynamic_delta": b["dynamic_Ir"] - a["dynamic_Ir"]})
	return {"exact_partitions_match": not any(r["exact_partition_deltas"] for r in rows), "comparisons": rows}


def system_band(first_delta, last_delta, first_rows=10000000, last_rows=100000000):
	"""System-library candidate-minus-baseline slope and constant allowance."""
	if first_rows >= last_rows:
		raise ValueError("row counts must increase")
	slope = Fraction(last_delta - first_delta, last_rows - first_rows)
	constant = first_delta - slope * first_rows
	return {"slope_Ir_per_row": str(slope), "constant_Ir": str(constant),
		"passes": slope <= Fraction(1, 1000) and constant <= 4096}


def evaluate(records, policy, whole_map_evaluator):
	# Keep raw whole-map ceilings and improvement requirements. Only the old
	# flat zero-growth check changes to the exact program/unknown partition.
	raw = whole_map_evaluator(records, policy)
	failures = [f for f in raw["failures"] if f["rule"] != "existing flat zero growth"]
	index = {(r["kind"], r["rows"], r["layout"], r["role"]): r for r in records}
	bands = []
	sizes = sorted(policy["rows"])
	if sizes != [10000000, 100000000]:
		raise ValueError("system slope requires the approved 10M and 100M rows")
	paths = {(r["kind"], r["layout"]) for r in records}
	classification = {(kind, layout): scope for kind, layouts in policy["system_band_scope"].items() for layout, scope in layouts.items()}
	if set(classification) != paths or any(v not in ("changed", "unchanged") for v in classification.values()):
		raise ValueError("explicit changed/unchanged classification must cover exactly the matrix paths")
	for kind, layout in sorted(paths):
		for call in range(2):
			deltas = []
			for rows in sizes:
				a = index[kind, rows, layout, "baseline"]["costs"][call]["accounting"]
				b = index[kind, rows, layout, "candidate"]["costs"][call]["accounting"]
				for value in (a, b):
					if value["total_Ir"] != value["rnx_Ir"] + value["dynamic_Ir"] + value["other_Ir"]:
						raise ValueError("partition does not reconcile")
				deltas.append(b["dynamic_Ir"] - a["dynamic_Ir"])
				if classification[kind, layout] == "unchanged":
					growth = b["rnx_Ir"] + b["other_Ir"] - a["rnx_Ir"] - a["other_Ir"]
					if growth > 0:
						failures.append({"rule": "existing flat program zero growth", "kind": kind, "rows": rows, "call": call, "delta_Ir": growth})
			band = dict(system_band(*deltas), kind=kind, layout=layout, call=call, deltas=deltas, scope=classification[kind, layout])
			bands.append(band)
			if band["scope"] == "unchanged" and not band["passes"]:
				failures.append(dict(band, rule="system library growth"))
	return {"status": "FAIL" if failures else "PASS", "failures": failures,
		"system_bands": bands, "raw_whole_map_verdict": raw, "reviewed_exceptions_applied": []}


def phase_accounts(directory, binary, engine=None, *, log="program.stderr"):
	"""Validate the ordered parts and reconstruct the original invocation window."""
	import hashlib
	directory = Path(directory)
	files = sorted(directory.glob("map.callgrind.*"))
	if [p.name for p in files] != ["map.callgrind.1", "map.callgrind.2"]:
		raise ValueError("expected exactly two invocation dumps")
	parts = {}
	whole = {key: {} for key in ("rnx_functions", "other_functions", "dynamic_functions")}
	for label, path in zip(("setup", "execution"), files, strict=True):
		raw = path.read_bytes()
		if re.findall(rb"^desc: Trigger: (.*)$", raw, re.M) != [b"dump " + label.encode()]:
			raise ValueError("unexpected phase trigger: " + label)
		a = account(path, binary, engine)
		for group, totals in whole.items():
			for function, cost in a[group].items():
				totals[function] = totals.get(function, 0) + cost
		parts[label] = {"profile": str(path), "profile_sha256": hashlib.sha256(raw).hexdigest(),
			"accounting": a}
	for group in tuple(whole):
		whole[group.replace("_functions", "_Ir")] = sum(whole[group].values())
	whole["total_Ir"] = whole["rnx_Ir"] + whole["other_Ir"] + whole["dynamic_Ir"]
	if engine is not None:
		whole["product_objects"] = {name: sum(p["accounting"]["product_objects"][name] for p in parts.values())
			for name in a["product_objects"]}
	stderr = (directory / log).read_text()
	collected = re.findall(r"^==\d+== Collected\s*:\s*(\d+)$", stderr, re.M)
	if collected != [str(whole["total_Ir"])]:
		raise ValueError("phase dumps do not reconcile with process-wide Collected Ir")
	return whole, parts


def outer_stack_query(path, executable):
	"""Require a single query from Rust startup; return its inclusive Ir."""
	lines = Path(path).read_text().splitlines()
	if [s for s in lines if s.startswith("desc: Trigger:")] != ["desc: Trigger: --dump-before=execve"]:
		raise ValueError("missing outer exec boundary")
	names, objects = {}, {}
	for line in lines:
		m = re.fullmatch(r"c?(fn|ob)=\((\d+)\) (.+)", line)
		if m:
			(names if m[1] == "fn" else objects)[m[2]] = m[3]
	query, = (key for key, name in names.items() if name.split("@")[0] == "pthread_getattr_np")
	edges = []
	obj = fn = callee = callee_object = None
	for i, line in enumerate(lines):
		m = re.match(r"(ob|fn|cob|cfn)=\((\d+)\)", line)
		if m:
			kind, key = m.groups()
			if kind == "ob":
				obj = key
			elif kind == "fn":
				fn = key
			elif kind == "cob":
				callee_object = key
			else:
				callee = key
		elif line.startswith("calls="):
			if callee == query:
				if (line.split()[0] != "calls=1" or names[fn] != "std::rt::lang_start_internal"
					or objects[obj] != executable or Path(objects[callee_object or obj]).name != "libc.so.6"):
					raise ValueError("unexpected outer stack query caller")
				fields = lines[i + 1].split()
				if len(fields) != 3 or not fields[2].isdigit():
					raise ValueError("invalid inclusive cost")
				edges.append(int(fields[2]))
			callee_object = callee = None
	cost, = edges
	if cost <= 0:
		raise ValueError("empty outer stack query")
	return cost


def allocator_path(profile, library, library_sha256):
	"""Witness only control flow in the reviewed libc. Never inspect the heap key."""
	if library_sha256 != '9941dc28e68bc5fd788d9cd024c69e68c791d63799e7538a97b6040dd9f50fb6':
		raise ValueError('unreviewed outer allocator implementation')
	# Argument setup, syscall, full-read successor, clock-based retry.
	visits = dict.fromkeys((0xb48a5, 0xb48aa, 0xb48cd, 0xb48d2, 0xb4ad5, 0xb48f0), 0)
	lines = Path(profile).read_text().splitlines()
	names = {'ob': {}, 'fn': {}}
	for line in lines:
		m = re.fullmatch(r'c?(ob|fn)=\((\d+)\) (.+)', line)
		if m:
			names[m[1]][m[2]] = m[3]
	obj = fn = None
	pc = 0
	call = False
	for line in lines:
		m = re.fullmatch(r'(ob|fn)=\((\d+)\)(?: .+)?', line)
		if m:
			if m[1] == 'ob':
				obj = names['ob'][m[2]]
			else:
				fn = names['fn'][m[2]]
				call = False
		elif line.startswith('calls='):
			call = True
		elif (m := re.fullmatch(r'(0x[\da-fA-F]+|[+-]?\d+|\*) (?:[+-]?\d+|\*)(?: (\d+))?', line.strip())):
			position = m[1]
			if position.startswith(('+', '-')):
				pc += int(position)
			elif position != '*':
				pc = int(position, 0)
			if obj == library and fn == '__ptmalloc_init' and not call and pc in visits:
				visits[pc] += int(m[2] or 0)
			call = False
	if visits[0xb48f0]:
		raise ValueError('allocator entropy retry observed')
	if any(count != 1 for pc, count in visits.items() if pc != 0xb48f0):
		raise ValueError('missing verified allocator entropy read or full return')
	return {'library_sha256': library_sha256, 'site_visits': {hex(pc): v for pc, v in visits.items()}}
