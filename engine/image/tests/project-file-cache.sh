#!/bin/sh
# Supply the built-in CLI, empty generated app and paired generated app in that order.
set -eu
builtin=$(realpath -- "$1")
empty=$(realpath -- "$2")
pair=$(realpath -- "$3")
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
export XDG_CACHE_HOME="$scratch_dir/cache"
printf '%s\n' 'pub fn main(args){42}' >"$scratch_dir/main.rn"
run() {
	"$1" run "$scratch_dir/main.rn" >"$scratch_dir/out"
	printf '42\n' | cmp - "$scratch_dir/out"
}
run "$builtin"
run "$empty"
run "$pair"
root=$XDG_CACHE_HOME/rnx-file-images
members() {
	find "$root" -type f \( -name helper -o -name engine \) -printf '%i %P\n' | LC_ALL=C sort
}
members >"$scratch_dir/cold"
test "$(wc -l <"$scratch_dir/cold")" -eq 6
run "$empty"
run "$builtin"
run "$pair"
members >"$scratch_dir/warm"
cmp "$scratch_dir/cold" "$scratch_dir/warm"

# A busy old generation survives. The next due sweep removes only owned
# members. A remaining foreign file cannot turn a successful launch into a fault.
name=$(printf '%064d-%064d' 1 2)
prior_generation=$root/projects/$name
mkdir -m 700 "$prior_generation"
touch "$prior_generation/engine" "$prior_generation/stray"
touch -d '10 days ago' "$prior_generation" "$root/projects"
(
	flock -s 8
	run "$empty"
	test -f "$prior_generation/engine"
) 8<"$prior_generation"
touch -d '2 days ago' "$root/projects"
run "$empty"
test ! -e "$prior_generation/engine"
test -f "$prior_generation/stray"
members >"$scratch_dir/after"
cmp "$scratch_dir/cold" "$scratch_dir/after"
echo "PASS shared project generations reused, locked generation preserved, expired member retired"
