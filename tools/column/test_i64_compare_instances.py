import unittest
from collections import Counter
from i64_compare_instances import ADAPTERS, PREFIX, PREPARE, evaluate


class Instances(unittest.TestCase):
	def test_adapters_only_once_and_not_generic(self):
		base = Counter({PREFIX + 'run::<T>': 1, PREPARE: 1})
		for name in ADAPTERS:
			self.assertEqual(evaluate(base, base + Counter({name: 1}))['status'], 'PASS')
			for extra in (Counter({name: 2}), Counter({name + '::<T>': 1})):
				self.assertEqual(evaluate(base, base + extra)['status'], 'FAIL')

	def test_duplicate_driver_added_tuple_and_other_helper_fail(self):
		base = Counter({PREFIX + 'run::<T>': 1, PREPARE: 1})
		for name in (PREFIX + 'run::<T>', PREFIX + 'run::<U>', PREFIX + 'new_helper'):
			self.assertEqual(evaluate(base, base + Counter({name: 1}))['status'], 'FAIL')

	def test_preparation_is_exactly_one_non_generic_frame(self):
		base = Counter({PREFIX + 'run::<T>': 1})
		self.assertEqual(evaluate(base, base + Counter({PREPARE: 1}))['status'], 'PASS')
		for extra in (Counter(), Counter({PREPARE: 2}), Counter({PREPARE + '::<T>': 1})):
			self.assertEqual(evaluate(base, base + extra)['status'], 'FAIL')


class Ownership(unittest.TestCase):
	def test_release_modes_and_faults(self):
		from i64_compare_instances import _owner, PREPARE_OWNER, PREPARE_SITES
		from masked_float_instances import MASKED
		for leaf, caller, sites in [(PREPARE, PREPARE_OWNER, PREPARE_SITES),
				(MASKED[0], MASKED[1], MASKED[-1])]:
			with self.subTest(leaf=leaf):
				def read(rows, refs=None, calls=None):
					return _owner(rows, leaf, caller, sites, refs if refs is not None else locations,
						calls if calls is not None else [155])
				locations = [(101+i, site) for i, site in enumerate(sites)]
				inline = {caller: [(100, 100)]}
				outline = {leaf: [(100, 100)], caller: [(300, 100)]}
				self.assertEqual(read(inline)['mode'], 'inlined')
				self.assertEqual(read(inline)['raw_count'], 0)
				self.assertEqual(read(outline)['mode'], 'outlined')
				self.assertEqual(read(outline)['raw_count'], 1)
				# A second caller, a split body, and mixed emission all fail.
				other = [(pc + 200, site) for pc, site in locations]
				with self.assertRaisesRegex(ValueError, 'source-locations'):
					read({**inline, 'other': [(300, 100)]}, locations + other, [155, 355])
				with self.assertRaisesRegex(ValueError, 'multiple-owners'):
					read({**inline, 'other': [(300, 100)]}, locations[:-1] + other[-1:])
				with self.assertRaisesRegex(ValueError, 'multiple-owners'):
					read(outline, other, [355])
				with self.assertRaisesRegex(ValueError, 'source-locations'):
					read(outline, locations + other, [155, 355])
				with self.assertRaisesRegex(ValueError, 'source-locations'):
					read(inline, locations[:-1] + [(145, (999, 2))])
				with self.assertRaisesRegex(ValueError, 'source-locations'):
					read(inline, locations[:-1])
				for calls in ([], [99], [200], [155, 355]):
					with self.assertRaisesRegex(ValueError, 'helper-outside-owner'):
						read(inline, calls=calls)
				with self.assertRaisesRegex(ValueError, 'ambiguous-role'):
					read({caller: [(100, 100), (300, 100)]})
				with self.assertRaisesRegex(ValueError, 'missing-role'):
					read({})
				if leaf == MASKED[0]:
					with self.assertRaisesRegex(ValueError, 'missing-role'):
						read({caller.replace('never_canceled', 'other'): [(100, 100)]})
					with self.assertRaisesRegex(ValueError, 'wrong-specialization'):
						read({leaf.replace('&mut ', ''): [(100, 100)], **inline})

	def test_location_roots_and_same_file_fault(self):
		from i64_compare_instances import _locations, _owner, modules
		from pathlib import Path
		from unittest.mock import Mock
		for root, wrong in (modules.MODULES[0], modules.MODULES[0][::-1]):
			for file in ('plan.rs', 'masked_float.rs'):
				with self.subTest(root=root, file=file):
					dirname = Path('/build') / modules.REPO
					path = dirname / root / 'column' / file
					other = dirname / wrong / 'column' / file
					elf = Mock()
					elf.data = str(path).encode() + b'\0' + str(other).encode()
					elf.loads = [(100, len(elf.data), 0)]
					elf.relocations = {1: 100, 2: 100}
					elf.read.side_effect = lambda addr, _: len(str(other if addr == 11 else path)).to_bytes(8, 'little')
					elf.location.side_effect = lambda slot: dict(file=str(other if slot == 3 else path),
						line=8 if slot == 2 else 21, column=3)
					sites = _locations(elf, path, other, 20, 30)
					self.assertEqual(sites, {1: (21, 3), 2: None})
					def check(pc):
						return _owner({'caller': [(100, 50)]}, 'leaf', 'caller', [(21, 3)],
							[(102, sites[1])], [110], [pc])
					self.assertEqual(check(200)['mode'], 'inlined')
					with self.assertRaisesRegex(ValueError, 'source-locations: outside-callee-span'):
						check(105)
					elf.relocations[3] = 100 + len(str(path)) + 1
					with self.assertRaisesRegex(ValueError, 'wrong-location-root'):
						_locations(elf, path, other, 20, 30)
					elf.relocations = {3: 100 + len(str(path)) + 1}
					with self.assertRaisesRegex(ValueError, 'missing-source'):
						_locations(elf, path, other, 20, 30)
					elf.relocations = {1: 100}
					elf.read.side_effect = None
					elf.read.return_value = (len(str(path)) + 1).to_bytes(8, 'little')
					with self.assertRaisesRegex(ValueError, 'missing-source'):
						_locations(elf, path, other, 20, 30)

	def test_span_comes_from_the_revision(self):
		import hashlib
		from i64_compare_instances import _span
		body = b'pub(super) fn prepare(\n) {\n\tif true {\n\t}\n}\n'
		pin = hashlib.sha256(body).hexdigest()
		self.assertEqual(_span(b'fn other() {}\n' + body, 'prepare', pin), (2, 6))
		with self.assertRaisesRegex(ValueError, 'source-body'):
			_span(body.replace(b'true', b'false'), 'prepare', pin)
		with self.assertRaisesRegex(ValueError, 'source-span'):
			_span(body + body, 'prepare', pin)


if __name__ == '__main__':
	unittest.main()
