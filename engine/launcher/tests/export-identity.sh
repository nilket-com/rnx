#!/bin/bash
# ADR 0452. Prepare real committed inputs without changing the tested tree.
# prepare REPO REV NEW-DIR [MANIFEST]   (MANIFEST only for pre-change rehearsal)
# compare DIR ADAPTER | coverage DIR ADAPTER
# The adapter translates these test calls to the installed build and verifier.
# The oracle, mutations and verdicts live here, outside the controller.
set -euo pipefail
export LC_ALL=C TZ=UTC GIT_NO_REPLACE_OBJECTS=1 GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
die() { echo "$*" >&2; exit 1; }

plant() (
	name=$1
	shift
	export GIT_INDEX_FILE="$out/$name.index"
	git read-tree "$base"
	for path in "$@"; do
		file="$out/$name.blob"
		mode=100644
		if git cat-file -e "$base:$path" 2>/dev/null; then
			git show "$base:$path" >"$file"
			mode=$(git ls-tree "$base" -- "$path" | cut -d' ' -f1)
		else
			: >"$file"
		fi
		case "$name:$path" in
			plan:*|final:*|readme:*) printf '\n' >>"$file" ;;
			outer:src/main.rs|nested:"$entry_source")
				printf '\nconst _: &[u8] = include_bytes!("outside0452.bin");\n' >>"$file" ;;
			*:*/outside0452.bin|*:*/outside0452.h)
				test ! -s "$file"
				printf '/* unlisted read */\n' >"$file" ;;
			native:engine/launcher/installed/main.c)
				printf '\n#include "outside0452.h"\n' >>"$file" ;;
			wrong-role:"$entry_source")
				# This is a runner-only source. No ambiguity about ../ normalization.
				printf '\nconst _: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/main.rs"));\n' >>"$file" ;;
			escape:tools/identity/inputs.tsv|duplicate:tools/identity/inputs.tsv)
				if [[ ! -s "$file" ]]; then cp "$manifest" "$file"; fi
				if [[ $name == escape ]]; then
					sed -i 's@	src/main.rs$@	../src/main.rs@' "$file"
					grep -Fq $'\t../src/main.rs' "$file"
				else
					row=$(grep -F $'\tsrc/main.rs' "$file")
					printf '%s\n' "$row" >>"$file"
					LC_ALL=C sort -t $'\t' -k4,4 -o "$file" "$file"
				fi ;;
			*) die "unknown plant $name $path" ;;
		esac
		git update-index --add --cacheinfo "$mode,$(git hash-object -w "$file"),$path"
	done
	rev=$(git -c user.name=fixture -c user.email=test@example.invalid commit-tree \
		"$(git write-tree)" -p "$base" -m "0452 $name" --no-gpg-sign)
	git update-ref "refs/fixtures/$name" "$rev"
	git diff --no-ext-diff --no-color --no-renames --name-only "$base" "$rev" | sort >"$out/$name.paths"
	printf '%s\n' "$@" | sort | cmp - "$out/$name.paths"
	printf '%s\t%s\n' "$name" "$rev" >>"$out/revisions.tsv"
)

prepare() {
	repo=$(realpath "$1")
	base=$(git -C "$repo" rev-parse --verify "$2^{commit}")
	mkdir "$3"
	out=$(realpath "$3")
	git clone -q --shared --no-checkout "$repo" "$out/repo"
	cd "$out/repo"
	git checkout -q --detach "$base"
	manifest=tools/identity/inputs.tsv
	if [[ $# == 4 ]]; then
		test ! -e "$manifest"
		manifest=$(realpath "$4")
		touch "$out/rehearsal-only"
	fi
	grep -Fxq $'R\tsource\t100644\tsrc/main.rs' "$manifest"
	local entry_source=engine/image/src/builtin.rs
	local prior=engine/image/src/stock.rs
	if [[ ! -e "$entry_source" && ! -L "$entry_source" ]]; then
		entry_source=$prior
	else
		[[ ! -e "$prior" && ! -L "$prior" ]] || die "mixed image sources"
	fi
	[[ -f "$entry_source" && ! -L "$entry_source" ]] || die "missing image source"
	printf 'base\t%s\n' "$base" >"$out/revisions.tsv"
	plant plan plans/impl/0451_exact_length_array_iterators_sum_the_elements_a_comparison_keeps_in_source_positions_on_several_cores.md
	plant final tools/final/src/main.rs
	plant readme rune/README.md
	plant outer src/main.rs src/outside0452.bin
	plant native engine/launcher/installed/main.c engine/launcher/installed/outside0452.h
	plant nested "$entry_source" engine/image/src/outside0452.bin
	plant wrong-role "$entry_source"
	plant escape tools/identity/inputs.tsv
	plant duplicate tools/identity/inputs.tsv
	test -z "$(git status --porcelain)"
}

parent() {
	mkdir "$1"
	git init -q "$1"
	git -C "$1" -c user.name=fixture -c user.email=test@example.invalid commit \
		--no-gpg-sign -qm "$1" --allow-empty
}

pair() (
	label=$1
	dir="$out/$label"
	mkdir "$dir"
	other=$label
	if [[ $label == paths ]]; then other=base; fi
	for side in a b; do
		where="$dir/short"
		rev=$base
		if [[ $side == b ]]; then
			where="$dir/a-different-longer-enclosing-repository"
			rev=$(revision "$other")
			if [[ $other != base ]]; then test "$rev" != "$base"; fi
		fi
		parent "$where"
		row="$where/build"
		test ! -e "$row"
		"$driver" cold "$out/repo" "$rev" "$row"
		"$driver" verify "$out/repo" "$rev" "$row"
		receipt="$row/candidate-EXPORT.json"
		jq -e --arg oid "$rev" '.schema=="rnx-installed-export-v1" and .provenance.commit==$oid
			and (.ids.runner|test("^rnx-v1-sha256:[a-f0-9]{64}$"))
			and (.ids.engine|test("^engine-v1-sha256:[a-f0-9]{64}$"))
			and (.ids.helper|test("^helper-v1-sha256:[a-f0-9]{64}$"))' "$receipt" >/dev/null
		jq -S 'del(.provenance)' "$receipt" >"$dir/$side.json"
		for f in installed engine helper; do
			test -s "$row/$f" && test ! -L "$row/$f" || die "missing $f"
			test "$(stat -c %s "$row/$f")" = "$(jq -r ".artifacts.$f.length" "$receipt")"
			test "$(sha256sum <"$row/$f" | cut -d' ' -f1)" = "$(jq -r ".artifacts.$f.sha256" "$receipt")"
		done
		if [[ $side == a ]]; then left=$row; else right=$row; fi
	done
	test "$(git -C "$left/.." rev-parse HEAD)" != "$(git -C "$right/.." rev-parse HEAD)"
	cmp "$dir/a.json" "$dir/b.json"
	for f in installed engine helper; do
		[[ ! "$left/$f" -ef "$right/$f" ]]
		cmp "$left/$f" "$right/$f"
	done
	echo PASS >"$dir/verdict"
)

revision() { awk -v name="$1" '$1==name { print $2 }' "$out/revisions.tsv"; }

case "$1" in
	prepare) shift; prepare "$@"; exit ;;
	compare|coverage) ;;
	*) die "expected prepare, compare or coverage" ;;
esac
out=$(realpath "$2")
driver=$(realpath "$3")
test -x "$driver"
test ! -e "$out/rehearsal-only"
base=$(revision base)
test "$base" = "$(git -C "$out/repo" rev-parse HEAD)"
if [[ $1 == compare ]]; then
	for label in plan final readme paths; do pair "$label"; done
else
	count=0
	while read -r name stage owner path; do
		row="$out/reject-$name"
		test ! -e "$row"
		status=0
		"$driver" cold "$out/repo" "$(revision "$name")" "$row" </dev/null || status=$?
		test "$status" = 1
		# The adapter must preserve the observed diagnostic, never infer it from the case.
		jq -e --arg s "$stage" --arg owner "$owner" --arg p "$path" \
			'.status=="REFUSE" and .stage==$s and .role==$owner and .path==$p' "$row/fault.json" >/dev/null
		issued=$(find "$row" -name '*-EXPORT.json' -print)
		test -z "$issued"
		count=$((count + 1))
	done <<'CASES'
outer coverage R src/outside0452.bin
native coverage H engine/launcher/installed/outside0452.h
nested coverage E engine/image/src/outside0452.bin
wrong-role coverage E src/main.rs
escape preflight schema ../src/main.rs
duplicate preflight schema src/main.rs
CASES
	test "$count" = 6
fi
echo PASS >"$out/$1.verdict"
