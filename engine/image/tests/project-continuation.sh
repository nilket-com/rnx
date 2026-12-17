#!/bin/sh
# Test generated applications. Pass the reviewed pair, a retained cohort and the file oracle.
set -eu
app=$(realpath -- "$1")
retained=$(realpath -- "$2")
legacy_file_oracle=$(realpath -- "$3")
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
cc -std=c11 -O2 -Wall -Werror -Wextra "$here/support/project-exec.c" -o "$scratch_dir/exec"
cc -std=c11 -O2 -Wall -Werror -Wextra "$here/support/project-resume.c" -o "$scratch_dir/resume"
export XDG_CACHE_HOME="$scratch_dir/cache"
unset RNX_FILE_ROUTE_FD
for category in Native SourceLimit; do
	dir="$scratch_dir/$category"
	if [ "$category" = SourceLimit ]; then
		dir="$dir/$(printf %0140d 0)/$(printf %0100d 0)/$(printf %0040d 0)"
	fi
	mkdir -p "$dir"
	entry=$dir/main.rn
	cat >"$entry" <<'RN'
pub fn main(_) { println!("effect"); polars::version() }
RN
	for native in off on; do
		"$scratch_dir/exec" "$app" "$entry" "--native=$native" 			9>"$dir/route" >"$dir/stdout" 2>"$dir/stderr" || {
			cat "$dir/stderr" >&2
			exit 1
		}
		test ! -s "$dir/stdout"
		grep -Fx 'execs=2 handoff-captures=0 exit=1' "$dir/stderr"
		grep -F 'compile error' "$dir/stderr" | grep -F "$entry" | grep -Fq "$category"
		jq -es --arg category "$category" '
			length == 1 and .[0].route == "compile_refusal" and .[0].category == $category
			and (if $category == "SourceLimit" then .[0].location == null else .[0].location.end > .[0].location.start end)
		' "$dir/route" >/dev/null
		"$legacy_file_oracle" run "--native=$native" "$entry" >"$dir/legacy"
		test "$(grep -Fxc effect "$dir/legacy")" = 1
		if [ "$category" = Native ] && [ "$native" = off ]; then
			code=0
			RNX_FILE_ROUTE_FD=9 "$app" run --native=off --engine=legacy "$entry" \
				>"$dir/removed.out" 2>"$dir/removed.err" 9>"$dir/removed.route" || code=$?
			test "$code" = 1
			test ! -s "$dir/removed.out"
			test ! -s "$dir/removed.route"
			grep -Fq 'the file engine option --engine= was removed' "$dir/removed.err"
		fi
	done
done
(
	cd "$scratch_dir"
	"$scratch_dir/resume" "$retained" >retained.out 2>retained.err
	grep -Fxq sealed-resume-entry retained.out
	test ! -s retained.err
	code=0
	"$scratch_dir/resume" "$app" >pair.out 2>pair.err || code=$?
	test "$code" = 1
	test ! -s pair.out
	grep -Fq 'paired project legacy resume is disabled' pair.err
)
# The generated pair can also be called with an explicit source map.
mkdir "$scratch_dir/mounted"
entry=$scratch_dir/mapped.rn
cat >"$entry" <<'RN'
mod dep;
pub fn main(args) {
	fs::append(args[0], "x")?;
	println!("effect");
	[dep::value(), args[1], env::args()[1]]
}
RN
printf '%s\n' 'pub fn value() { [325, 1.25, true] }' >"$scratch_dir/mounted/mod.rn"
jq -n --arg entry "$entry" --arg root "$scratch_dir/mounted" \
	'{format:1,entry:$entry,mounts:[{prefix:["dep"],root:$root}]}' >"$scratch_dir/map.json"
for native in off on; do
	rm -f -- "$scratch_dir/effect"
	"$legacy_file_oracle" run "--native=$native" --source-map "$scratch_dir/map.json" \
		"$entry" "$scratch_dir/effect" "two words" >"$scratch_dir/legacy.out" 2>"$scratch_dir/legacy.err"
	printf x | cmp - "$scratch_dir/effect"
	rm -- "$scratch_dir/effect"
	RNX_FILE_ROUTE_FD=9 "$app" run "--native=$native" --source-map "$scratch_dir/map.json" \
		"$entry" "$scratch_dir/effect" "two words" >"$scratch_dir/auto.out" 2>"$scratch_dir/auto.err" 9>"$scratch_dir/route"
	cmp "$scratch_dir/legacy.out" "$scratch_dir/auto.out"
	cmp "$scratch_dir/legacy.err" "$scratch_dir/auto.err"
	printf x | cmp - "$scratch_dir/effect"
	jq -es 'length == 1 and .[0].route == "execution"' "$scratch_dir/route" >/dev/null
	rm -- "$scratch_dir/effect"
	code=0
	RNX_FILE_ROUTE_FD=9 "$app" run "--native=$native" "$entry" "$scratch_dir/effect" \
		>"$scratch_dir/missing.out" 2>"$scratch_dir/missing.err" 9>"$scratch_dir/route" || code=$?
	test "$code" = 1
	test ! -s "$scratch_dir/missing.out"
	test ! -e "$scratch_dir/effect"
	grep -Fq 'File not found' "$scratch_dir/missing.err"
	jq -es 'length == 1 and .[0].route == "execution"' "$scratch_dir/route" >/dev/null
done
printf 'PASS installed pair exec, capture and retained resume controls\n'
