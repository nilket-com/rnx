import struct
import unittest
import executor_identity
from i64_compare_identity import PREFIX, selected, resolve, compare, address_comment, UnreviewedForm


class Targets:
	data = b'\x11' * 32
	callee = ['original']
	def read(self, address, size):
		return self.data[:size]
	def pointer(self, address):
		return 200
	def code(self, address):
		return self.callee


def symbol(address=0x100, target=0x200, op='vmovdqa'):
	return dict(address=address, size=8,
		disassembly=f' {address:x}:\tc5 fd 6f 0d 00 00 00 00 \t{op} 0x0(%rip),%ymm1 # {target:x}\n')


class ConstantImage:
	"""ELF64 fixture with one read-only PT_LOAD and one SHF_ALLOC data section."""
	def __init__(self, constant, *, load_flags=4, section_flags=2, size=32, offset=192, segment_size=32):
		self.data = bytearray(192) + constant
		struct.pack_into('<QQ', self.data, 32, 64, 120)
		struct.pack_into('<HHHH', self.data, 54, 56, 1, 64, 1)
		struct.pack_into('<IIQQQQQQ', self.data, 64, 1, load_flags, 192, 0x128, 0, segment_size, segment_size, 1)
		struct.pack_into('<IIQQQQ', self.data, 120, 0, 1, section_flags, 0x128, offset, size)


class Identity(unittest.TestCase):
	def test_families(self):
		for name in ('comparisons::<false, 0, X, Y>', 'comparisons::<true, 0, X, Y>', 'arithmetic::<0, X, Y>'):
			self.assertTrue(selected(PREFIX + name))
		self.assertFalse(selected(PREFIX + 'i64_comparison_avx2'))

	def test_relocations_equal_data_and_op_changes_fail(self):
		elf = Targets()
		before = resolve(symbol(), elf)
		self.assertEqual(before, resolve(symbol(0x300, 0x400), elf))
		elf.data = b'\x22' * 32
		self.assertNotEqual(before, resolve(symbol(), elf))
		elf.data = b'\x11' * 32
		self.assertNotEqual(before, resolve(symbol(op='vmovdqu'), elf))
		with self.assertRaises(ValueError):
			resolve(symbol(op='vpxor'), elf)

	def test_r41_comparison_memory_sources(self):
		for op, prefix, reg, width in (('movd', '66 0f 6e 35', 6, 4),
				('por', '66 44 0f eb 25', 12, 16), ('pandn', '66 0f df 05', 0, 16)):
			elf = ConstantImage(b'\x11'*32)
			size = len(bytes.fromhex(prefix)) + 4
			def example(pc, displacement):
				raw = bytes.fromhex(prefix) + displacement.to_bytes(4, 'little', signed=True)
				asm = f'{op} {displacement:#x}(%rip),%xmm{reg} # {pc+size+displacement:x}'
				return dict(address=pc, size=size, disassembly=f' {pc:x}:\t{raw.hex(" ")} \t{asm}\n')
			s = example(0x100, 0x28-size)
			with self.assertRaisesRegex(UnreviewedForm, 'unreviewed RIP instruction'):
				executor_identity.resolve(s, elf)
			first = resolve(s, elf, comparison=True)
			self.assertEqual(first[0]['target'], dict(data='11'*width, encoding_prefix=prefix.replace(' ', '')))
			self.assertEqual(first, resolve(example(0x200, -0xd8-size), elf, comparison=True))
			elf = ConstantImage(b'\x11'*width + b'\x22')
			self.assertEqual(first, resolve(s, elf, comparison=True))
			elf = ConstantImage(b'\x11'*(width-1) + b'\x22')
			changed = resolve(s, elf, comparison=True)
			self.assertEqual(compare({'role': first}, {'role': changed})['status'], 'FAIL')
			elf = ConstantImage(b'\x11'*(width-1))
			with self.assertRaises(UnreviewedForm):
				resolve(s, elf, comparison=True)

	def test_r41_refuses_other_rip_forms(self):
		for raw, asm in (
				('66 48 0f 6e 35', 'movq 0x1f(%rip),%xmm6'),
				('66 0f 7e 35', 'movd %xmm6,0x20(%rip)'),
				('66 0f eb 35', 'por 0x20(%rip),%ymm6'),
				('66 0f ef 35', 'pxor 0x20(%rip),%xmm6')):
			raw += ' 1f 00 00 00' if 'movq' in asm else ' 20 00 00 00'
			s = dict(address=0x100, size=len(bytes.fromhex(raw)), disassembly=f' 100:\t{raw} \t{asm} # 128\n')
			with self.subTest(asm=asm), self.assertRaises(UnreviewedForm):
				resolve(s, ConstantImage(bytes(32)), comparison=True)

	def test_r41_requires_read_only_file_backed_target(self):
		# The section and the buffer remain large enough when only the load straddles.
		s = dict(address=0x100, size=8, disassembly=' 100:\t66 0f 6e 35 20 00 00 00 \tmovd 0x20(%rip),%xmm6 # 128\n')
		for fault in (dict(section_flags=3), dict(load_flags=6), dict(section_flags=0),
				dict(size=3), dict(segment_size=3), dict(offset=193)):
			with self.subTest(fault=fault), self.assertRaises(UnreviewedForm):
				resolve(s, ConstantImage(bytes(32), **fault), comparison=True)

	def test_r41_rejects_unverified_comparison_operands(self):
		line = ' 100:\t66 0f 6e 35 20 00 00 00 \tmovd 0x20(%rip),%xmm6 # 128\n'
		for old, new in (('6e', '7e'), ('35', '3d'), ('66', '67'), ('20 00', '21 00'), ('128', '129'),
				('xmm6', 'ymm6'), ('xmm6', 'xmm16'), ('xmm6', 'xmm7'), ('movd', 'por'),
				('0x20', '0x21'), ('0x20(%rip),%xmm6', '%xmm6,0x20(%rip)')):
			with self.subTest(change=(old, new)), self.assertRaises(UnreviewedForm):
				resolve(dict(address=0x100, size=8, disassembly=line.replace(old, new)), ConstantImage(bytes(32)), comparison=True)

	def test_calls_and_missing_inventory(self):
		elf = Targets()
		s = dict(address=0x100, size=6, disassembly=' 100:\tff 15 00 00 00 00 \tcall *0x0(%rip) # 106\n')
		before = resolve(s, elf)
		elf.callee = ['changed']
		self.assertNotEqual(before, resolve(s, elf))
		self.assertEqual(compare({}, {})['status'], 'FAIL')
		self.assertEqual(compare({'x': before}, {})['status'], 'FAIL')
		self.assertEqual(compare({'x': before}, {'x': before})['status'], 'PASS')

	def test_closure_names_and_address_comments(self):
		class Recording(Targets):
			def code(self, address): return ['callee', address]
		elf = Recording()
		branch = dict(address=0x100, size=5, disassembly=' 100:\te9 00 00 00 00 \tjmp 200 <outer::<inner::{closure#0}>>\n')
		row = resolve(branch, elf)[0]
		self.assertEqual(row['target']['code'], ['callee', 0x200])
		self.assertIsNone(address_comment('jmp 200 <symbol #123>'))
		self.assertEqual(address_comment('call *0x0(%rip) # 106 <name::{closure#9}>')[1], 0x106)
		rip = symbol()
		rip['disassembly'] = rip['disassembly'].rstrip() + ' <name::{closure#9}>\n'
		self.assertEqual(resolve(rip, elf), resolve(symbol(), elf))
		branch['size'] = 2
		branch['disassembly'] = ' 100:\tff e0 \tjmp *%rax\n'
		with self.assertRaisesRegex(UnreviewedForm, 'unreviewed indirect branch'):
			resolve(branch, elf)

	def test_unresolved_plt_is_unreviewed_but_incomplete_is_fatal(self):
		class External(Targets):
			def code(self, address): raise AssertionError('unresolved code target')
		s = dict(address=0x100, size=5, disassembly=' 100:\te8 00 00 00 00 \tcall 200 <_Unwind_Resume@plt>\n')
		with self.assertRaises(UnreviewedForm) as error: resolve(s, External())
		self.assertIn('_Unwind_Resume@plt', error.exception.instruction)
		s['size'] = 6
		with self.assertRaisesRegex(AssertionError, 'incomplete disassembly'): resolve(s, External())
		s['disassembly'] = 'unparseable row'
		with self.assertRaisesRegex(AssertionError, 'incomplete disassembly'): resolve(s, Targets())


if __name__ == '__main__':
	unittest.main()
