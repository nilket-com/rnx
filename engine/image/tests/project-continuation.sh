#!/bin/sh
# Test generated applications. Pass the reviewed pair, a retained cohort and the file oracle.
set -eu
app=$(realpath -- "$1")
retained=$(realpath -- "$2")
legacy_file_oracle=$(realpath -- "$3")
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cc -std=c11 -O2 -Wall -Werror -Wextra "$here/support/project-exec.c" -o "$tmp/exec"
cc -std=c11 -O2 -Wall -Werror -Wextra "$here/support/project-resume.c" -o "$tmp/resume"
export XDG_CACHE_HOME="$tmp/cache"
unset RNX_FILE_ROUTE_FD
for category in Native SourceLimit; do
	dir="$tmp/$category"
	if [ "$category" = SourceLimit ]; then
		dir="$dir/$(printf %0140d 0)/$(printf %0100d 0)/$(printf %0040d 0)"
	fi
	mkdir -p "$dir"
	entry=$dir/main.rn
	cat >"$entry" <<'RN'
pub fn main(_) { println!("effect"); polars::version() }
RN
	for native in off on; do
		"$tmp/exec" "$app" "$entry" "--native=$native" 			9>"$dir/route" >"$dir/stdout" 2>"$dir/stderr" || {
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
	cd "$tmp"
	"$tmp/resume" "$retained" >retained.out 2>retained.err
	grep -Fxq sealed-resume-entry retained.out
	test ! -s retained.err
	code=0
	"$tmp/resume" "$app" >pair.out 2>pair.err || code=$?
	test "$code" = 1
	test ! -s pair.out
	grep -Fq 'paired project legacy resume is disabled' pair.err
)
# The generated pair can also be called with an explicit source map.
mkdir "$tmp/mounted"
entry=$tmp/mapped.rn
cat >"$entry" <<'RN'
mod dep;
pub fn main(args) {
	fs::append(args[0], "x")?;
	println!("effect");
	[dep::value(), args[1], env::args()[1]]
}
RN
printf '%s\n' 'pub fn value() { [325, 1.25, true] }' >"$tmp/mounted/mod.rn"
jq -n --arg entry "$entry" --arg root "$tmp/mounted" \
	'{format:1,entry:$entry,mounts:[{prefix:["dep"],root:$root}]}' >"$tmp/map.json"
for native in off on; do
	rm -f -- "$tmp/effect"
	"$legacy_file_oracle" run "--native=$native" --source-map "$tmp/map.json" \
		"$entry" "$tmp/effect" "two words" >"$tmp/legacy.out" 2>"$tmp/legacy.err"
	printf x | cmp - "$tmp/effect"
	rm -- "$tmp/effect"
	RNX_FILE_ROUTE_FD=9 "$app" run "--native=$native" --source-map "$tmp/map.json" \
		"$entry" "$tmp/effect" "two words" >"$tmp/auto.out" 2>"$tmp/auto.err" 9>"$tmp/route"
	cmp "$tmp/legacy.out" "$tmp/auto.out"
	cmp "$tmp/legacy.err" "$tmp/auto.err"
	printf x | cmp - "$tmp/effect"
	jq -es 'length == 1 and .[0].route == "execution"' "$tmp/route" >/dev/null
	rm -- "$tmp/effect"
	code=0
	RNX_FILE_ROUTE_FD=9 "$app" run "--native=$native" "$entry" "$tmp/effect" \
		>"$tmp/missing.out" 2>"$tmp/missing.err" 9>"$tmp/route" || code=$?
	test "$code" = 1
	test ! -s "$tmp/missing.out"
	test ! -e "$tmp/effect"
	grep -Fq 'File not found' "$tmp/missing.err"
	jq -es 'length == 1 and .[0].route == "execution"' "$tmp/route" >/dev/null
done
printf 'PASS installed pair exec, capture and retained resume controls\n'
