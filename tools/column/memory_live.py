"""Limited-unit cache/anonymous control, with one synced file and owned files."""
import argparse
import mmap
import os
from pathlib import Path
import traceback

from child_result import atomic_json
from ir_resources import resources, fixed_budget, memory
from owned_build import OwnedBuild

GIB = 1024**3


def append_extent(stream, size):
	block = bytes(8*1024**2)
	for _ in range(size // len(block)):
		stream.write(block)
	stream.flush()
	os.fsync(stream.fileno())


def raw_headroom(leaf):
	high = leaf['limits']['memory.high']
	if high is None or high['limit_bytes'] != 5*GIB:
		raise ValueError('live fixture requires its own 5 GiB memory.high')
	return high['limit_bytes'] - leaf['current_bytes']


def check_clean_cache(stream, observations):
	# Leave about 256 MiB to the refusal line. A busy host can reclaim
	# most of a larger file before we observe its charge.
	size = 3*GIB//4
	with mmap.mmap(-1, size, flags=mmap.MAP_PRIVATE|mmap.MAP_ANONYMOUS) as held:
		held[::4096] = b'x'*(size//4096)
		before = resources()
		start = dict(phase='pre-file', reading=before)
		observations.append(start)
		start['raw_headroom_bytes'] = raw_headroom(before['groups'][0])
		if start['raw_headroom_bytes'] < 4*GIB:
			raise ValueError('cache fixture precondition unmet before file write')

		append_extent(stream, GIB//2)
		cache = resources()
		leaf = cache['groups'][0]
		row = dict(phase='clean-cache', file_bytes=GIB//2, reading=cache)
		observations.append(row)
		# Establish the contrast from kernel fields independently of the
		# accounting result under test. Score this same sample once.
		raw = raw_headroom(leaf)
		f = leaf['fields']
		clean = min(f['inactive_file'], f['file'] - f['shmem'])
		clean -= f['file_dirty'] + f['file_writeback'] + f['file_mapped']
		row.update(raw_headroom_bytes=raw, clean_inactive_bytes=clean)
		if not raw < 4*GIB <= raw + clean:
			raise ValueError('cache fixture precondition unmet after 512 MiB')
		if (cache['binding_cgroup'], cache['binding_limit']) != (leaf['group'], 'memory.high'):
			raise ValueError('own memory.high did not bind live control')
		row['workers'] = fixed_budget(cache)
		if row['workers'] != 1:
			raise ValueError('clean-cache accounting did not admit exactly one worker')


def run(out):
	out.mkdir(exist_ok=False)
	result = dict(status='FAIL', observations=[])
	try:
		with OwnedBuild(out, 'payload') as owner:
			owner.path.mkdir()
			result['observations'].append(dict(phase='before', reading=resources()))
			with (owner.path/'clean-file').open('xb') as stream:
				check_clean_cache(stream, result['observations'])
			held = mmap.mmap(-1, 5*GIB//2, flags=mmap.MAP_PRIVATE|mmap.MAP_ANONYMOUS)
			try:
				held[::4096] = b'x'*(5*GIB//2//4096)
				anonymous = resources()
				try: fixed_budget(anonymous)
				except memory.InsufficientMemory as error:
					result['observations'].append(dict(phase='anonymous-held', reading=anonymous, refusal=error.numbers))
					if (error.numbers['binding_cgroup'], error.numbers['binding_limit']) != (
						anonymous['groups'][0]['group'], 'memory.high'
					):
						raise ValueError('anonymous pressure did not refuse under own memory.high') from error
				else: raise ValueError('real anonymous pressure did not refuse')
			finally: held.close()
			atomic_json(out/'OBSERVATIONS.json', result['observations'])
		result.update(status='PASS', release=owner.result)
	except Exception:
		result['error'] = traceback.format_exc()
	finally:
		atomic_json(out/'RESULT.json', result)
		print(result['status'], out/'RESULT.json', flush=True)
	return result['status'] != 'PASS'


if __name__ == '__main__':
	p = argparse.ArgumentParser(description=__doc__)
	p.add_argument('--out', type=Path, required=True)
	p.add_argument('--expected-slice')
	args = p.parse_args()
	if args.expected_slice:
		group = Path(Path('/proc/self/cgroup').read_text().strip().split('0::')[-1])
		if group.parent.name != args.expected_slice:
			raise ValueError(f'fixture {group} is outside {args.expected_slice}')
	raise SystemExit(run(args.out.absolute()))
