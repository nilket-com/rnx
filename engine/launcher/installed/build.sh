#!/bin/sh
# Runs only for the installed built-in CLI. The image's dependency on rnx has
# default features disabled and cannot reach this build again.
set -eu
out=$1
shift
work=$(mktemp -d "$out/.stock-file-XXXXXX")
trap 'rm -rf -- "$work"' EXIT
if [ -n "${RNX_EXPORT_SOURCE-}" ]; then export RNX_EXPORT_NESTED="$work"; fi
sh engine/launcher/installed/image.sh "$work" "$1"
mv "$work/affinity.o" "$out/affinity.o"
image=$work/target/$TARGET/release/examples/libengine_image.so
helper=$work/stock-file
sh engine/launcher/installed/link.sh "$image" "$helper"
if [ -n "${RNX_EXPORT_DRIVER-}" ]; then
	# The nested target disappears on exit. Preserve the unit records,
	# generated bindings and direct native dependencies before moving outputs.
	record=$work/evidence
	mkdir "$record"
	printf '%s\n' "$work" >"$record/root"
	(
		cd "$work"
		cp process.d affinity.d stock-file.d *.argv stock-file.fd9 runtime_imports.rs imports "$record"
		sha256sum process.o start.o libinstalled_start.a stock-file "$image" >"$record/outputs"
		find target -type f \( -name '*.d' -o -name export.argv -o -path '*/run/stdout' \) \
			\( -path '*/build/rnx*/*' -o -path '*/build/rune*/*' \) \
			-exec cp --parents -t "$record" {} +
	)
	if [ -d "$out/export-v1" ]; then mv "$out/export-v1" "$work/previous"; fi
	mv "$record" "$out/export-v1"
fi
for file in "$image" "$helper"; do
	name=$(basename "$file")
	sha256sum <"$file" | cut -d' ' -f1 | tr -d '\n' >"$work/$name.sha256"
	mv "$work/$name.sha256" "$out/$name.sha256"
	mv "$file" "$out/$name"
done
