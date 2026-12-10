#!/bin/bash
# Compare the two production launchers and two engine libraries from a paired build.
set -euo pipefail
if [[ $# != 2 ]]; then
	echo "usage: $0 PAIRED_BUILD_DIR NEW_RECEIPT_DIR" >&2
	exit 2
fi
export LC_ALL=C
pair=$(realpath "$1")
out=$(realpath -m "$2")
mkdir "$out"
for image in rnx engine; do
	for role in baseline candidate; do
		name="$image-$role"
		if [[ $image == engine ]]; then name="$name.so"; fi
		file="$pair/$name"
		readelf --wide --dyn-syms "$file" |
			awk '$7 == "UND" && NF >= 8 {print $8}' |
			sort -u > "$out/$name.imports"
		test -s "$out/$name.imports"
		sha256sum "$file" >> "$out/SHA256SUMS"
	done
	suffix=""
	if [[ $image == engine ]]; then suffix=.so; fi
	diff -u "$out/$image-baseline$suffix.imports" "$out/$image-candidate$suffix.imports"
done
printf 'PASS\n' > "$out/STATUS"
