"""Controls for profile rendering against a temporary verified source."""
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_recipe
import source_export


class RecipeTests(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.addCleanup(self.tmp.cleanup)
		self.root = Path(self.tmp.name)
		self.repo = self.root / 'repo'
		(self.repo / 'crates' / 'rune').mkdir(parents=True)
		source_export._git(self.repo, 'init', '-q')
		source_export._git(self.repo, 'config', 'user.name', 'Test')
		source_export._git(self.repo, 'config', 'user.email', 'test@example.invalid')
		(self.repo / 'crates' / 'rune' / 'Cargo.toml').write_text('[package]\nname="rune"\nversion="0.0.0"\n[features]\nexecution=[]\nnative-code=[]\n')
		src = self.repo / 'crates/rune/src'
		for name in ('experimental_core', 'experimental_native'):
			(src / name).mkdir(parents=True)
			(src / name / 'mod.rs').touch()
		(src / 'experimental_column_primitives.rs').touch()
		source_export._git(self.repo, 'add', 'crates/rune')
		source_export._git(self.repo, 'commit', '-qm', 'fixture')
		self.export = source_export.export(self.repo, 'HEAD', self.root / 'export')

	def _check_imports(self):
		reader = build_recipe.callgrind
		template = (build_recipe.HARNESS / 'src/main.rs').read_bytes().decode()
		here = reader.export_root(Path(__file__).resolve().parents[4]).name
		roots = reader.MODULES[0]
		def spelling(name):
			return template.replace(f'use rune::{here}::', f'use rune::{name}::')
		for side, layout in enumerate(roots):
			controller = self.root / layout
			src = controller / reader.REPO
			for pair in reader.MODULES[:2]:
				(src / pair[side]).mkdir(parents=True)
			(src / reader.MODULES[2][side]).touch()
			text = spelling(layout)
			canonical = build_recipe._canonical_harness(text, controller)
			self.assertEqual(canonical, spelling(roots[0]))
			for target in roots:
				self.assertEqual(reader.render(canonical, target, 'harness'), spelling(target))
			line = f'use rune::{layout}::frontend;\n'
			for malformed in (
				spelling(roots[1-side]),
				text.replace(line, line.replace(layout, roots[1-side])),
				text.replace(line, ''), text + line, text.replace(line, line * 2),
				text.replace(line, line.replace('frontend;', 'frontend as other;')),
				text.replace(line, line.replace('::frontend', '::\nfrontend')),
				text.replace(line, line.replace('\n', '\r\n')),
				text + f'use rune::{{{layout}::frontend}};\n',
			):
				with self.assertRaisesRegex(ValueError, 'import block'):
					build_recipe._canonical_harness(malformed, controller)
			(src / roots[1-side]).mkdir()
			with self.assertRaisesRegex(ValueError, 'ambiguous-root'):
				build_recipe._canonical_harness(text, controller)

	def test_profiles_preserve_common_recipe(self):
		self._check_imports()
		manifests = []
		for profile in ('cgu1', 'cgu16'):
			out = self.root / profile
			receipt = build_recipe.prepare(self.export['source'], self.export['commit'], profile, out)
			self.assertEqual(receipt['profile'], profile)
			manifests.append(tomllib.loads((out / 'Cargo.toml').read_text()))
			self.assertEqual((out / 'Cargo.lock').read_bytes(), (build_recipe.HARNESS / 'Cargo.lock').read_bytes())
		self.assertEqual([m['profile']['release']['codegen-units'] for m in manifests], [1, 16])
		for manifest in manifests:
			self.assertEqual(manifest['dependencies']['rune']['path'], self.export['source'] + '/crates/rune')
			self.assertEqual(manifest['package']['name'], 'p2-probe-harness')
			self.assertFalse(manifest['profile']['release']['lto'])
		out = self.root / 'aliased'
		build_recipe.prepare(self.export['source'], self.export['commit'], 'cgu1', out, source_alias='/tmp/rune-build/source')
		self.assertEqual(tomllib.loads((out / 'Cargo.toml').read_text())['dependencies']['rune']['path'], '/tmp/rune-build/source/crates/rune')

	def test_monorepo_alias_binds_whole_source(self):
		nested = self.repo / 'rune'
		nested.mkdir(parents=True)
		(self.repo / 'crates').rename(nested / 'crates')
		(self.repo / 'Cargo.toml').write_text('[workspace]\nmembers=["rune/crates/rune"]\n')
		source_export._git(self.repo, 'add', '-A')
		source_export._git(self.repo, 'commit', '-qm', 'monorepo')
		exported = source_export.export(self.repo, 'HEAD', self.root / 'mono-export')
		out = self.root / 'mono-recipe'
		build_recipe.prepare(exported['source'], exported['commit'], 'cgu1', out, source_alias='/tmp/rune-build/source')
		self.assertEqual(tomllib.loads((out / 'Cargo.toml').read_text())['dependencies']['rune']['path'], '/tmp/rune-build/source/rune/crates/rune')
		(Path(exported['source']) / 'Cargo.toml').write_text('tampered')
		with self.assertRaises(ValueError):
			build_recipe.prepare(exported['source'], exported['commit'], 'cgu1', self.root / 'bad-mono')

	def test_legacy_features_are_selected_from_source(self):
		manifest = self.repo / 'crates/rune/Cargo.toml'
		manifest.write_text('[package]\nname="rune"\nversion="0.0.0"\n[features]\nfresh-core=[]\nfresh-core-native=[]\n')
		source_export._git(self.repo, 'add', 'crates/rune/Cargo.toml')
		source_export._git(self.repo, 'commit', '-qm', 'legacy')
		exported = source_export.export(self.repo, 'HEAD', self.root / 'legacy-export')
		out = self.root / 'legacy-recipe'
		receipt = build_recipe.prepare(exported['source'], exported['commit'], 'cgu1', out)
		rendered = tomllib.loads((out / 'Cargo.toml').read_text())
		self.assertEqual(receipt['native_feature'], 'fresh-core-native')
		self.assertEqual(rendered['dependencies']['rune']['features'], ['fresh-core'])
		self.assertEqual(rendered['features']['native'], ['rune/fresh-core-native'])
		manifest = Path(exported['source']) / 'crates/rune/Cargo.toml'
		manifest.write_text('[features]\nexecution=[]\nnative-code=[]\nfresh-core=[]\nfresh-core-native=[]\n')
		with self.assertRaisesRegex(ValueError, 'exactly one'):
			build_recipe.feature_names(exported['source'])

	def test_dirty_source_and_unknown_profile_are_rejected(self):
		with self.assertRaises(ValueError):
			build_recipe.prepare(self.export['source'], self.export['commit'], 'other', self.root / 'bad')
		with self.assertRaises(ValueError):
			build_recipe.prepare(self.export['source'], self.export['commit'], 'cgu1', Path(self.export['source']) / 'bad')
		with self.assertRaises(ValueError):
			build_recipe.prepare(self.export['source'], self.export['commit'], 'cgu1', self.root / 'bad', source_alias='/source/../other')
		(Path(self.export['source']) / 'crates/rune/Cargo.toml').write_text('changed')
		with self.assertRaises(ValueError):
			build_recipe.prepare(self.export['source'], self.export['commit'], 'cgu1', self.root / 'bad')


if __name__ == '__main__':
	unittest.main()
