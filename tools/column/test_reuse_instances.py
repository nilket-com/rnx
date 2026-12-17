import unittest
from reuse_instances import OLD, NEW, inventory, evaluate


class Instances(unittest.TestCase):
	def test_only_reviewed_rename_and_entries(self):
		a = '0001 T rune::experimental_core::column::run::f64_plan::run::<&mut ' + OLD + '>\n'
		b = a.replace(OLD, NEW)
		self.assertEqual(evaluate(inventory(a), inventory(b))['status'], 'PASS')
		for extra in [b, a.replace('script::map::', 'script::map_reusing::'), '0002 T rune::experimental_core::column::run::new_helper\n']:
			self.assertEqual(evaluate(inventory(a), inventory(b + extra))['status'], 'FAIL')
		self.assertTrue(evaluate(inventory(a), inventory(''))['removed'])
		extra = '0002 T rune::experimental_core::column::run::PreparedColumn::execute_reusing::<T>\n'
		self.assertEqual(evaluate(inventory(a), inventory(b + extra))['status'], 'PASS')

	def test_only_named_per_call_frames_can_be_outlined(self):
		a = inventory('0001 T rune::experimental_core::column::run::f64_plan::run::<T>')
		for frame in ['<rune::experimental_core::column::PreparedColumn>::allocate_batch::<T>',
			'<rune::experimental_core::column::run::flat::FlatBatch>::run_flat::<T>',
			'core::ptr::drop_glue::<rune::experimental_core::column::run::flat::Output>']:
			b = a + inventory('0002 T ' + frame)
			self.assertEqual(evaluate(a, b)['status'], 'PASS')
			self.assertEqual(evaluate(a, b + inventory('0003 T ' + frame))['status'], 'FAIL')
		for hot in ['f64_plan::lanes', 'f64_plan::arithmetic', 'f64_plan::publish',
			'boolean::run', 'predicate::run', 'masked::masked_fast', 'operands::execute']:
			b = a + inventory('0002 T rune::experimental_core::column::run::' + hot + '::<T>')
			self.assertEqual(evaluate(a, b)['status'], 'FAIL')


def instance_cases():
	def emit(root, count):
		role = f'rune::{root}::column::run::predicate::arithmetic::<f64>'
		return ''.join(f'{addr:04x} T {role}\n' for addr in range(1, count + 1))
	for root in ('experimental_core', 'execution'):
		yield emit('experimental_core', 2), emit(root, 2), 'PASS'
		yield emit('experimental_core', 2), emit(root, 1), 'missing-instance'
		yield emit('experimental_core', 2), emit(root, 3), 'extra-instance'
		yield emit('experimental_core', 2), '', 'empty-inventory'


class FamilyFixtures(unittest.TestCase):
	def test_multiple_addresses_retain_distinct_instances(self):
		for left, right, outcome in instance_cases():
			self.assertEqual(list(inventory(left).values()), [2])
			if not right:
				self.assertFalse(inventory(right))
			else:
				count = {'PASS': 2, 'missing-instance': 1, 'extra-instance': 3}[outcome]
				self.assertEqual(list(inventory(right).values()), [count])
				delta = evaluate(inventory(left), inventory(right))
				self.assertEqual(bool(delta['removed']), count < 2)
				self.assertEqual(bool(delta['duplicate_instances']), count > 2)


if __name__ == '__main__':
	unittest.main()
