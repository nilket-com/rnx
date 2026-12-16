#!/bin/bash
# Exercise the paired builder and the development gate's verifier without
# taking any measurements. Use a caller-built, pinned controller.
set -euo pipefail
repo=$(realpath "$1")
oid=$(git -C "$repo" rev-parse --verify "$2^{commit}")
out=$(realpath -m "$3")
exe=$(realpath "$4")
sha=$5
mkdir "$out"
trap 's=$?; if (( s )); then echo FAIL > "$out/verdict"; fi' EXIT
cd "$repo"
[[ "$(sha256sum <"$exe" | cut -d' ' -f1)" == "$sha" ]]
pair() {
	local label=$1 pin=$2
	shift 2
	python3 -B tools/column/paired_build.py --out "$out/$label" --controller "$exe" \
		--controller-sha256 "$pin" --baseline "$oid" --candidate "$oid" --cargo "$(command -v cargo)" "$@"
}
refuse() {
	local label=$1
	shift
	if "$@" >"$out/$label.log" 2>&1; then echo "unexpected success $label" >&2; exit 1; fi
}
verify() {
	"$exe" export verify-build "$repo" "$oid" "$out/row.json" "$out/$1.json"
}
refuse wrong-pin pair bad 0
grep -Fq 'untrusted export controller' "$out/bad/RESULT.json"
pair alias "$sha"
test ! -e "$out/alias/cache-00"
jq '.builds[1]' "$out/alias/RESULT.json" >"$out/row.json"
verify alias
# Exercise real warm builds with the alias baseline hidden from the cache.
# Reuse the retained historical baseline for the second and third calls.
base=$(git rev-parse "$oid^^")
warm() {
	local label=$1
	shift
	python3 -B tools/column/paired_build.py --out "$out/$label" --controller "$exe" \
		--controller-sha256 "$sha" --baseline "$base" --candidate "$oid" --cargo "$(command -v cargo)" "$@"
	jq '.builds[1]' "$out/$label/RESULT.json" >"$out/row.json"
}
warm seed --development-cache "$out/cache"
jq '.builds[0]' "$out/seed/RESULT.json" >"$out/base.json"
warm warm --development-cache "$out/cache" --baseline-input "$out/base.json"
jq -e '.compiled_crates==[]' "$out/row.json"
rm -rf -- "$out/cache"
verify warm
warm shared --candidate-input "$out/warm/candidate-BUILD.json" --baseline-input "$out/base.json"
verify shared
dir=$out/warm/export-candidate
receipt=$dir/candidate-EXPORT.json
mv "$receipt" "$out/saved"
refuse absent verify missing
cp "$out/saved" "$receipt"
# Rebind the claimed digest too. No producer digest is a trust root.
bind() {
	local key=$1
	jq --arg key "$key" --arg hash "$(sha256sum <"$dir/$key" | cut -d' ' -f1)" \
		'.export[$key].sha256=$hash' "$out/row.json" >"$out/new"
	mv "$out/new" "$out/row.json"
}
sed 's/"engine-v1-sha256:./"engine-v1-sha256:X/' "$out/saved" >"$receipt"
bind candidate-EXPORT.json
refuse forged verify forgery
grep -Fq "receipt differs from reconstruction" "$out/forged.log"
cp "$out/saved" "$receipt"
bind candidate-EXPORT.json
mv "$dir/coverage.json" "$out/observations"
jq -S 'del(.evidence[.evidence|keys[]|select(contains("runtime_imports.rs"))])' "$out/observations" >"$dir/coverage.json"
! cmp -s "$out/observations" "$dir/coverage.json" || exit 1
bind coverage.json
refuse incomplete verify observations
grep -Fq "producer observations differ from reconstruction" "$out/incomplete.log"
mv "$out/observations" "$dir/coverage.json"
bind coverage.json
cp "$out/seed/rnx-baseline" "$dir/installed"
cp "$dir/installed" "$out/warm/rnx-candidate"
bind installed
hash=$(sha256sum <"$dir/installed" | cut -d' ' -f1)
jq -S --arg hash "$hash" --argjson size "$(stat -c%s "$dir/installed")" \
	'.artifacts.installed={length:$size,sha256:$hash}' "$out/saved" >"$receipt"
bind candidate-EXPORT.json
jq --arg hash "$hash" '.measured.installed.sha256=$hash' "$out/row.json" >"$out/new"
mv "$out/new" "$out/row.json"
refuse stale verify stale
grep -Fq "receipt differs from reconstruction" "$out/stale.log"
mkdir "$out/source" "$out/target"
tar xf "$dir/candidate.tar" -C "$out/source"
echo '// changed under a valid proof' >>"$out/source/src/main.rs"
refuse edited "$exe" export stage "$repo" "$oid" "$out/edited" "$out/source" "$out/target" "$dir/candidate.tar"
grep -Fq 'source differs from export' "$out/edited.log"
test ! -e "$out/edited/candidate-EXPORT.json"
echo PASS >"$out/verdict"
