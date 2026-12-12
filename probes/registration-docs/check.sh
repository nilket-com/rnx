#!/bin/sh
# Run from the workspace root with a fresh output directory.
set -eu
out=$1
mkdir "$out"
out=$(cd "$out" && pwd)
cp probes/registration-docs/main.rs "$out/"
cp Cargo.lock "$out/"
cat > "$out/Cargo.toml" <<MANIFEST
[package]
name = "registration-probe"
version = "0.0.0"
edition = "2021"
[workspace]
[features]
doc = []
[dependencies]
rune = { path = "$PWD/rune/crates/rune" }
[[bin]]
name = "registration-probe"
path = "main.rs"
[profile.dev]
debug = 0
MANIFEST
cd "$out"
for feature in doc rune/doc; do
	cargo build --target-dir target --offline --features "$feature"
	bin=target/debug/registration-probe
	if [ "$feature" = doc ]; then
		"$bin" > off
		test "$(grep -Fxc '[]' off)" -eq 5
		if grep -aEq 'registration_[a-z]+_0439' "$bin"; then
			echo 'unexpected documentation in non-doc executable' >&2
			exit 1
		fi
	else
		"$bin" > on
		for kind in function concat argument macro attribute module struct enum variant; do
			grep -aFq "registration_${kind}_0439" "$bin"
		done
		diff -u - on <<'EXPECTED'
[" registration_function_0439", "", "registration_concat_0439"]
["registration_argument_0439"]
[" registration_macro_0439"]
[" registration_attribute_0439"]
[" registration_module_0439"]
EXPECTED
	fi
done
