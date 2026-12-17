import unittest
from simd_shape import NAMES, PREFIX, shapes, compare


def fixture(base=4096, op='vpaddq'):
	return '\n'.join(f'{base+i*32:x} <{PREFIX}{name}>:\n {base+i*32:x}: {op} %ymm0,%ymm1,%ymm2\n {base+i*32+4:x}: jne {base+i*32:x} <{PREFIX}{name}>\n {base+i*32+6:x}: ret' for i,name in enumerate(NAMES))


class ShapeTests(unittest.TestCase):
	def test_binary_inventory_resolves_before_selecting(self):
		from unittest.mock import patch
		from simd_shape import binary_shapes, modules, COUNT_PREFIX, COUNT_NAMES, FILL_PREFIX, FILL_NAMES
		roots = modules.MODULES[0]

		def mapped(symbol):
			for a, b in modules.MODULES:
				symbol = symbol.replace(a.removesuffix('.rs'), b.removesuffix('.rs'))
			return symbol

		def read(prefix, names, symbols, target, root=None):
			inventory = ''.join(f'{4096 + i * 32:x} 10 t {sym}\n' for i, sym in enumerate(symbols))
			bodies = [f'{addr:016x} <alias>:\n {addr:x}: call 3000 <{target}>\n {addr+4:x}: ret'
				for addr in range(4096, 4096 + 32 * len(names), 32)]
			with patch('simd_shape.subprocess.check_output', side_effect=[inventory, *bodies]):
				return binary_shapes('fixture', names, prefix, root)

		for prefix, names in [(PREFIX, NAMES), (COUNT_PREFIX, COUNT_NAMES), (FILL_PREFIX, FILL_NAMES)]:
			canonical = ['<' + prefix + 'Kernel>::' + name.split('::')[1]
				if name.startswith('Kernel::') else prefix + name for name in names]
			moved = list(map(mapped, canonical))
			before = read(prefix, names, canonical, canonical[0], roots[0])
			self.assertEqual(before, read(prefix, names, moved, moved[0], roots[1]))
			self.assertEqual(before, read(prefix, names, moved, moved[0]))
			with self.assertRaisesRegex(ValueError, 'source-mismatch'):
				read(prefix, names, moved, moved[0], roots[0])
			with self.assertRaisesRegex(ValueError, 'role-collision'):
				read(prefix, names, canonical + moved, moved[0])
			with self.assertRaisesRegex(ValueError, 'mixed-roots'):
				read(prefix, names, moved, canonical[0])
			with self.assertRaisesRegex(ValueError, 'ambiguous protected symbol'):
				read(prefix, names, moved + moved, moved[0])
			with self.assertRaisesRegex(ValueError, 'missing-role'):
				read(prefix, names, moved[1:], moved[0])

	def test_fill_controls(self):
		from simd_shape import FILL_PREFIX, FILL_NAMES, BASELINE, PACKED, fill_extents, fill_check
		entries = {FILL_PREFIX + name: (i * 64, 32) for i, name in enumerate(FILL_NAMES)}
		fill_extents(entries)
		ops = ['vpand', 'vcvtdq2pd', 'vmulpd', 'vsubpd', 'vmovupd', 'vpaddd']
		body = [(op, '%ymm1,(%rax)') for op in ops]
		clean = {name: [('ret', '')] for name in BASELINE}
		one = body + [('jne', 'local:0')]
		two = [(op, '%ymm2,(%rcx)') for op in ops] + [('jne', 'local:7')]
		clean.update(avx2_one=one, avx2_pair=one + two)
		self.assertEqual(fill_check(clean)[PACKED[1]], [[0, 6], [7, 13]])
		# Neither interleaving nor unrolling one loop gives two independent loops.
		for rows in (one, body + body + [('jne', 'local:0')],
				body + two[:-1] + [('jne', 'local:0')],
				one + two[:-1] + [('jne', 'local:0')]):
			with self.assertRaises(ValueError):
				fill_check({**clean, 'avx2_pair': rows})
		# The backward branch skips to an earlier epilogue with no path back.
		rows = clean['avx2_one'] + [('ret', '')] + body[:-1] + [('je', 'local:7')]
		self.assertEqual(fill_check({**clean, 'avx2_one': rows}), fill_check(clean))
		for i, name in enumerate(FILL_NAMES):
			for extent in ((0, 0), (((i + 1) % len(entries)) * 64, 32)):
				with self.assertRaises(ValueError):
					fill_extents({**entries, FILL_PREFIX + name: extent})
			diff = {**clean, name: [(clean[name][0][0], 'changed')] + clean[name][1:]}
			self.assertFalse(compare(clean, diff, FILL_NAMES)[name]['equal'])
			for op in ['vfmadd213pd', 'vfnmsub231pd'] + (['vzeroupper'] if name in BASELINE else []):
				with self.assertRaises(ValueError):
					fill_check({**clean, name: clean[name] + [(op, '')]})
			if name in PACKED:
				for j, (op, args) in enumerate(clean[name]):
					if op in ops:
						for bad in [('nop', ''), (op, args.replace('%ymm', '%xmm'))]:
							if bad[0] in ('vpand', 'vpaddd'):
								continue
							with self.assertRaises(ValueError):
								fill_check({**clean, name: clean[name][:j] + [bad] + clean[name][j+1:]})

	def test_counts_isolate_dispatch_and_pin_leaves(self):
		from simd_shape import LEAVES, DISPATCH, COUNT_NAMES, count_check
		base = {name: [('vpcmpgtq' if name.startswith('i_') else 'vcmpltpd', ''), ('vpsubq', '')] for name in LEAVES}
		base.update({name: [('ret', '')] for name in DISPATCH})
		count_check(base)
		for name in DISPATCH:
			with self.assertRaises(ValueError):
				count_check({**base, name: [('vzeroupper', '')]})
		for name in LEAVES:
			changed = {**base, name: [base[name][0], ('vpaddq', '')]}
			self.assertFalse(compare(base, changed, COUNT_NAMES)[name]['equal'])
			with self.assertRaises(ValueError):
				count_check({**base, name: [('ret', '')]})

	def test_relocation_preserves_shape(self):
		self.assertTrue(all(r['equal'] for r in compare(shapes(fixture()), shapes(fixture(8192))).values()))

	def test_changed_vector_operation_fails(self):
		self.assertFalse(any(r['equal'] for r in compare(shapes(fixture()), shapes(fixture(op='vpsubq'))).values()))

	def test_duplicate_unrelated_symbols_ignored(self):
		unrelated = '\n8000 <other>:\n 8000: ret\n9000 <other>:\n 9000: ret'
		self.assertEqual(shapes(fixture()), shapes(fixture() + unrelated))

	def test_duplicate_protected_symbol_fails(self):
		with self.assertRaises(ValueError):
			shapes(fixture() + '\n' + fixture(8192))

	def test_missing_symbol_fails(self):
		with self.assertRaises(ValueError):
			shapes(fixture().replace(PREFIX+'fused', PREFIX+'fused_uninit'))

	def test_added_instruction_fails(self):
		changed = fixture().replace(': ret', ': nop')
		self.assertFalse(any(r['equal'] for r in compare(shapes(fixture()), shapes(changed)).values()))


if __name__ == '__main__':
	unittest.main()
