#!/bin/sh
# Run against a verified engine bundle. All writes stay under a fresh directory.
set -eu
tool=$(realpath "$1")
root=$(realpath "$2")
bundle=$(realpath "$3")
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
mkdir "$scratch_dir/bin"
cc=$(command -v cc)
cat >"$scratch_dir/bin/cc" <<'SH'
#!/bin/sh
if [ "$1" = --version ]; then
	echo 'rebuild control'
	exec "$REAL_CC" --version
fi
case "$LINK_CONTROL" in
	fail) exit 88 ;;
	interrupt) echo ready >"$READY"; exec sleep 120 ;;
	*) exit 1 ;;
esac
SH
chmod +x "$scratch_dir/bin/cc"
out="$scratch_dir/builtin"
build() { "$tool" image builtin "$root" "$bundle" "$out" --offline; }
state() {
	stat -c '%i %s' "$out" "$out/rnx" "$out/libengine_image.so" "$out/image-package.json"
	sha256sum "$out/rnx" "$out/libengine_image.so" "$out/image-package.json"
}
build
state >"$scratch_dir/before"
build
state >"$scratch_dir/after"
cmp "$scratch_dir/before" "$scratch_dir/after"
export REAL_CC="$cc" PATH="$scratch_dir/bin:$PATH" LINK_CONTROL=fail
if build >"$scratch_dir/stdout" 2>"$scratch_dir/err"; then exit 1; fi
grep -q 'exit status: 88' "$scratch_dir/err"
state >"$scratch_dir/after"
cmp "$scratch_dir/before" "$scratch_dir/after"
export LINK_CONTROL=interrupt READY="$scratch_dir/ready"
mkfifo "$READY"
"$tool" image builtin "$root" "$bundle" "$out" --offline >"$scratch_dir/stdout" 2>"$scratch_dir/err" &
pid=$!
if ! timeout 30 grep -Fxq ready "$READY"; then kill -TERM "$pid" || :; wait "$pid" || :; exit 1; fi
kill -TERM "$pid"
status=0
wait "$pid" || status=$?
test "$status" = 143
state >"$scratch_dir/after"
cmp "$scratch_dir/before" "$scratch_dir/after"
printf '%s\n' 'pub fn main(_) { 42 }' >"$scratch_dir/check.rn"
test "$("$out/rnx" run "$scratch_dir/check.rn")" = 42
test -z "$(find "$scratch_dir" -maxdepth 1 -name '.rnx-image-build-*' -print)"
# A damaged copy must never acquire a new launcher or replace a good one.
cp -R "$bundle" "$scratch_dir/stale"
printf x >>"$scratch_dir/stale/libengine_image.so"
if "$tool" image builtin "$root" "$scratch_dir/stale" "$out" >"$scratch_dir/stdout" 2>"$scratch_dir/err"; then exit 1; fi
grep -Fq 'stale receipt or altered package' "$scratch_dir/err"
state >"$scratch_dir/after"
cmp "$scratch_dir/before" "$scratch_dir/after"
