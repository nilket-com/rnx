"""Parse instruction-only callgrind profiles from the current run."""
import re
from fractions import Fraction
from pathlib import Path



# Use controller data even when reading an export which predates the map.
import hashlib
import subprocess

MAP_FILE = (Path('/tool/module-map.tsv') if Path(__file__).resolve().parent == Path('/tool')
            else Path(__file__).resolve().parents[4] / 'ci/execute_guard/module-map.tsv')
REPO = 'rune/crates/rune/src'
EXPORT = 'crates/rune/src'


def module_map(data):
    names, rows = set(), []
    if not data.endswith(b'\n'):
        raise ValueError('bad-map')
    for line, role in zip(data.decode().split('\n')[:-1], ('core', 'backend', 'primitives'), strict=True):
        key, kind, a, b = line.split('\t')
        suffix = '.rs' if role == 'primitives' else ''
        if key != role or kind != ('file' if suffix else 'dir'):
            raise ValueError('bad-map')
        for value in (a, b):
            part = value.removesuffix(suffix)
            if not value.endswith(suffix) or not re.fullmatch('[a-z][a-z_]*', part) or part in names:
                raise ValueError('bad-map')
            names.add(part)
        rows.append((a, b))
    return tuple(rows)


MAP_BYTES = MAP_FILE.read_bytes()
MAP_DIGEST = hashlib.sha256(MAP_BYTES).hexdigest()
MODULES = module_map(MAP_BYTES)
IDS = {name.removesuffix('.rs'): (row[0].removesuffix('.rs'), i)
       for row in MODULES for i, name in enumerate(row)}
QUALIFIED = re.compile(r'(?<![\w:])rune::(' + '|'.join(IDS) + r')(?=::)')


def layout(kind, prefix):
    if prefix not in (REPO, EXPORT) or kind(EXPORT if prefix == REPO else REPO) is not None:
        raise ValueError('wrong-namespace')
    sides = set()
    for i, pair in enumerate(MODULES):
        found = [(side, kind(prefix + '/' + name)) for side, name in enumerate(pair)]
        found = [(side, mode) for side, mode in found if mode is not None]
        if len(found) != 1:
            raise ValueError('ambiguous-root' if found else 'missing-root')
        side, mode = found[0]
        if mode != ('tree' if i < 2 else 'blob'):
            raise ValueError('invalid-path')
        sides.add(side)
    if len(sides) != 1:
        raise ValueError('mixed-roots')
    return tuple(row[next(iter(sides))] for row in MODULES)


def export_root(source):
    source = Path(source)

    def kind(name):
        path = source
        for part in name.split('/'):
            path = path / part
            if path.is_symlink():
                raise ValueError('invalid-path')
        return 'tree' if path.is_dir() else 'blob' if path.is_file() else None
    prefix = REPO if kind(REPO) else EXPORT
    return source / prefix / layout(kind, prefix)[0]


def revision(repo, rev):
    if not re.fullmatch('[0-9a-f]{40}', rev):
        raise ValueError('invalid revision')
    listing = subprocess.check_output(['git', '--no-replace-objects', 'ls-tree', '-rzt', rev,
                                      '--', REPO, EXPORT], cwd=repo)
    files = {}
    for row in listing.decode().split('\0')[:-1]:
        header, path = row.split('\t', 1)
        mode, kind, _ = header.split()
        if mode not in ('040000','100644','100755') or path in files:
            raise ValueError('invalid-path')
        files[path] = kind
    roots = layout(files.get, REPO)

    def resolve(key):
        path = key.removeprefix(REPO + '/')
        part, sep, rest = path.partition('/')
        if key == path or set(path.split('/')) & {'', '.', '..'}:
            raise ValueError('invalid-path')
        for i, (original, _) in enumerate(MODULES):
            if part == original and (i < 2 or not sep):
                name = REPO + '/' + roots[i] + sep + rest
                if files.get(name) != 'blob':
                    raise ValueError('missing-leaf')
                return name
        raise ValueError('invalid-path')
    return roots, resolve


def role_names(names, root=None):
    # Keep instance multiplicity with the caller. Do not silently merge two spellings.
    sides, origins, output = set(), {}, []
    for name in names:
        def translate(m):
            role, side = IDS[m[1]]
            sides.add(side)
            return 'rune::' + role
        key = QUALIFIED.sub(translate, name)
        if origins.setdefault(key, name) != name:
            raise ValueError('role-collision')
        output.append(key)
    if len(sides) > 1:
        raise ValueError('mixed-roots')
    if root is not None and (root not in MODULES[0] or sides - {MODULES[0].index(root)}):
        raise ValueError('source-mismatch')
    return output


def role_table(table):
    return dict(zip(role_names(table), table.values(), strict=True))


def by_role(profile):
    return dict(profile, functions=role_table(profile['functions']))


def workload(profile):
    rows = by_role(profile)['functions']
    def cost(fragment):
        return sum(v['self_Ir'] for k, v in rows.items() if fragment in k)
    if not cost('rnx_polars::column::apply_joined'):
        raise ValueError('zero-worker')
    if not cost('rune::experimental_core::column::run'):
        raise ValueError('zero-workload')
    if cost('rnx::column::prepare::compile'):
        raise ValueError('forbidden-cost')


def render(source, root, kind):
    if root not in MODULES[0] or kind not in ('probe', 'harness'):
        raise ValueError('invalid render')
    names = ('frontend',) if kind == 'probe' else ('execute::Executor', 'frontend', 'heap::{Limits, Store}', 'value::Scalar')
    for name in names:
        line = 'use rune::' + MODULES[0][0] + '::' + name + ';\n'
        if source.count(line) != 1:
            raise ValueError('duplicate-import' if line in source else 'wrong-import')
        source = source.replace(line, line.replace(MODULES[0][0], root))
    return source


def binding(data):
    return {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}


def parse(path, positions='instr line'):
    text = Path(path).read_text()
    names, costs, incoming = {}, {}, {}
    current = callee = None
    call_cost = False
    if positions not in ('instr line', 'line'):
        raise ValueError('unsupported callgrind position format')
    if not re.search(r'^positions: ' + re.escape(positions) + r'$', text, re.M) or not re.search(r'^events: Ir$', text, re.M):
        raise ValueError('callgrind positions or events differ from the protocol')
    for line in text.splitlines():
        match = re.match(r'(c?fn)=\((\d+)\)(?: (.*))?$', line)
        if match:
            tag, identifier, name = match.groups()
            if name:
                names[identifier] = name
            if tag == 'fn':
                current = identifier
                costs.setdefault(identifier, 0)
                call_cost = False
            else:
                callee = identifier
            continue
        if line.startswith('calls='):
            if callee is None or current is None:
                raise ValueError('call record without caller and callee')
            count = int(line[6:].split()[0])
            incoming[callee] = incoming.get(callee, 0) + count
            call_cost = True
            continue
        fields = line.split()
        if (current is not None and len(fields) >= 2
                and re.fullmatch(r'(?:0x[0-9a-fA-F]+|[+-]?\d+|\*)', fields[0])
                and re.fullmatch(r'[+-]?\d+|\*', fields[1])):
            cost = int(fields[1]) if positions == 'line' else (int(fields[2]) if len(fields) > 2 else 0)
            if call_cost:
                call_cost = False
            else:
                costs[current] += cost
    summary = re.search(r'^summary: (\d+)$', text, re.M)
    if summary is None or sum(costs.values()) != int(summary[1]):
        raise ValueError('callgrind self costs do not match the summary')
    functions = {}
    for identifier, cost in costs.items():
        name = names.get(identifier, 'ID' + identifier)
        record = functions.setdefault(name, dict(self_Ir=0, calls=0))
        record['self_Ir'] += cost
        record['calls'] += incoming.get(identifier, 0)
    return dict(total_Ir=int(summary[1]), functions=functions, self_sum_verified=True)


def project_symbols(profile, mapping):
    """Apply a supplied symbol-name mapping without losing cost or call counts."""
    functions = {}
    for name, record in profile['functions'].items():
        projected = re.sub(r'\b[A-Za-z_][A-Za-z_0-9]*\b',
                           lambda match: mapping.get(match[0], match[0]), name)
        out = functions.setdefault(projected, dict(self_Ir=0, calls=0))
        out['self_Ir'] += record['self_Ir']
        out['calls'] += record['calls']
    if sum(row['self_Ir'] for row in functions.values()) != profile['total_Ir']:
        raise ValueError('symbol projection changed the instruction total')
    return dict(profile, functions=functions)


def core_total(profile):
    return sum(row['self_Ir'] for name, row in by_role(profile)['functions'].items()
               if 'experimental_core::' in name or 'experimental_native::' in name)


def core_differences(tip, candidate):
    """Report every changed core function; missing call counts stay unknown."""
    differences = []
    left, right = role_table(tip['functions']), role_table(candidate['functions'])
    for name in sorted(left.keys() | right.keys()):
        before, after = left.get(name, {}), right.get(name, {})
        delta = after.get('self_Ir', 0) - before.get('self_Ir', 0)
        if delta and ('experimental_core::' in name or 'experimental_native::' in name):
            calls = [value for value in (before.get('calls'), after.get('calls')) if value is not None]
            differences.append(dict(function=name, tip=before.get('self_Ir', 0),
                                    candidate=after.get('self_Ir', 0), delta=delta,
                                    tip_calls=before.get('calls'), candidate_calls=after.get('calls'),
                                    calls=max(calls) if calls else None))
    return differences


def compare_cost(tip, candidate):
    """Calculate exact core and whole-process changes for two current profiles."""
    result = {}
    for name, before, after in (
        ('core', core_total(tip), core_total(candidate)),
        ('whole', tip['total_Ir'], candidate['total_Ir']),
    ):
        if type(before) is not int or type(after) is not int or before <= 0 or after < 0:
            raise ValueError(f'invalid {name} instruction counts')
        change = Fraction(after - before, before)
        result[name] = {'tip': before, 'candidate': after, 'change': str(change),
                        'percent': float(100 * change)}
    return result
