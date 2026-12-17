"""Complete executor impl symbols must not silently disappear from the guard."""
import unittest
from unittest.mock import patch
import executor_identity

class Symbols(unittest.TestCase):
	def test_impl_angle_brackets_and_added_sliced_exclusion(self):
		name='<rune::experimental_core::execute::Executor>::invoke_args::<false>::{closure#0}'
		text=f'10 20 t {name}\n40 10 T <rune::experimental_core::execute::SlicedInvocation>::resume\n'
		with patch('executor_identity.subprocess.check_output',return_value=text):
			self.assertEqual(executor_identity.symbols('binary'),{name:[{'address':16,'size':32}]})
	def test_missing_fixed_invocation_fails(self):
		with patch('executor_identity.subprocess.check_output',return_value='10 20 t rune::experimental_core::other\n'):
			with self.assertRaises(AssertionError):executor_identity.symbols('binary')


class Observation(unittest.TestCase):
	def run_case(self, failure=None, multiplicity=1):
		import tempfile, json
		from pathlib import Path
		name='<rune::experimental_core::execute::Executor>::invoke_args::<false>'
		with tempfile.TemporaryDirectory() as tmp:
			out=Path(tmp)/'result.json'
			with patch.object(executor_identity,'digest',return_value='sha'), \
				patch.object(executor_identity,'symbols',side_effect=lambda _: {name:[{'address':16+i,'size':1} for i in range(multiplicity)]}), \
				patch.object(executor_identity,'Elf'), \
				patch.object(executor_identity.subprocess,'check_output',return_value='asm'), \
				patch.object(executor_identity,'resolve',side_effect=failure,return_value=['row']):
				status=executor_identity.run(Path('old'),Path('new'),out)
			return status,json.loads(out.read_text())
	def test_identical_resolvable_passes(self):
		status,r=self.run_case();self.assertEqual(status,0);self.assertEqual(r['status'],'PASS')
	def test_unreviewed_form_is_observation(self):
		status,r=self.run_case(executor_identity.UnreviewedForm('unreviewed','jmp *%rax'))
		self.assertEqual(status,1);self.assertNotIn('error',r)
		self.assertEqual(r['affected_symbols'],1)
		self.assertEqual(r['first_unreviewed']['instruction'],'jmp *%rax')
	def test_duplicates_are_not_partially_compared(self):
		status,r=self.run_case(multiplicity=3)
		self.assertEqual(status,1);self.assertNotIn('error',r)
		self.assertEqual(r['unsupported_classes'],{'duplicate symbol':1})
		self.assertEqual(r['resolved'],[{},{}])
	def test_other_errors_still_fatal(self):
		for error in (AssertionError('incomplete disassembly'), OSError('objdump failed'), ValueError('malformed input')):
			with self.subTest(error=str(error)):
				status,r=self.run_case(error);self.assertEqual(status,1);self.assertIn('error',r)

class GatePolicy(unittest.TestCase):
	def test_kernel_identity_keeps_hard_failure(self):
		import i64_compare_identity as kernel
		with patch.object(kernel.modules, 'revision',return_value=((),lambda p:p)), \
			patch.object(kernel.subprocess,'check_output',return_value='source'), \
			patch.object(kernel,'Elf'), patch.object(kernel,'extract',return_value={'symbol':{}}), \
			patch.object(kernel,'resolve',side_effect=kernel.UnreviewedForm('unreviewed','jmp *%rax')):
			with self.assertRaises(kernel.UnreviewedForm): kernel.evaluate(['old','new'],['a','b'])


# Inputs are independent of cli_symbols' enumeration. Fields are address, raw, demangled.
def invocation_cases():
	for root, other in [('experimental_core', 'execution'), ('execution', 'experimental_core')]:
		prefix = f'rune::{root}::'
		rows = [('0010', '_Rentry', f'<{prefix}execute::PreparedInvocation>::invoke')]
		for i, bits in enumerate(('0000', '1000', '1100', '1010', '1110', '1011', '1111'), 2):
			flags = ', '.join('true' if bit == '1' else 'false' for bit in bits)
			ty = 'methods::MethodProgram' if bits.endswith('1') else 'recursion::RecursiveProgram'
			body = f'<{prefix}execute::Executor>::invoke_args::<{flags}, {prefix}region::cache::{ty}>::{{closure#0}}'
			rows.append((f'{16*i:04x}', f'_Rexecutor{i}', body))
		yield root, rows, 'PASS'
		for i in range(len(rows)):
			yield root, rows[:i] + rows[i+1:], 'missing-role'
		yield root, rows + [('0090', '_Rmore', rows[1][2])], 'ambiguous-role'
		yield root, rows + [('0010', '_Ralias', 'unrelated')], 'ambiguous-role'
		a, raw, symbol = rows[-1]
		nested = symbol.replace(prefix + 'region', f'rune::{other}::region')
		yield root, rows[:-1] + [(a, raw, nested)], 'mixed-roots'
		yield root, rows[:-1] + [(a, raw, symbol.replace(root, other))], 'mixed-roots'
		yield other, rows, 'source-mismatch'
		# Two source spellings of one logical symbol take collision precedence.
		yield root, rows + [('0090', '_Ralso', symbol.replace(root, other))], 'role-collision'


class InvocationFixtures(unittest.TestCase):
	def test_invocation_inputs(self):
		import cli_symbols
		source = ('\n\tfn invoke_args<T>() { let result = (|| { if store.is_closed() {} '
			'self.enter(code, store, function, args, None) }')
		self.assertEqual(len(list(invocation_cases())), 30)
		for root, rows, expected in invocation_cases():
			raw = ''.join(f'{addr} T {name}\n' for addr, name, _ in rows)
			names = ''.join(f'{addr} T {name}\n' for addr, _, name in rows)
			if root in cli_symbols.modules.MODULES[0]:
				with patch.object(cli_symbols.subprocess, 'check_output', side_effect=[raw, names]):
					if expected == 'PASS':
						entry, closures = cli_symbols.invocation_phase_symbols('binary', source, root)
						self.assertEqual(entry, '_Rentry')
						self.assertEqual(closures, {d: r for _, r, d in rows[1:]})
					else:
						with self.assertRaisesRegex(ValueError, expected):
							cli_symbols.invocation_phase_symbols('binary', source, root)


if __name__=='__main__':unittest.main()
