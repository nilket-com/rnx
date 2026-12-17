#!/bin/sh
# Exercise the public artifact after moving it, without its checkout or build tools.
set -eu
app=$(realpath -- "$1")
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
mkdir "$scratch_dir/cache" "$scratch_dir/out"
cp "$app" "$scratch_dir/application"
cat >"$scratch_dir/entry.rn" <<'RN'
mod other;
pub fn main(args) { [other::value(), args, env::args()] }
RN
printf 'pub fn value() { 42 }\n' >"$scratch_dir/other.rn"
for mode in cold warm memfd; do
	if [ "$mode" = memfd ]; then
		# nano's bwrap profile denies exec from a memfd. Exercise that
		# kernel path in the invoking profile, still with an empty PATH.
		(cd "$scratch_dir" && exec /usr/bin/env -i HOME=/tmp PATH=/nonexistent \
			XDG_CACHE_HOME=/proc/rnx-unavailable RNX_FILE_ROUTE_FD=9 \
			./application run entry.rn "two words" "" 9>out/event) \
			>"$scratch_dir/out/stdout" 2>"$scratch_dir/out/stderr" || { cat "$scratch_dir/out/stderr"; exit 1; }
	else
		bwrap --die-with-parent --unshare-all --ro-bind /usr /usr --symlink usr/lib /lib \
			--symlink usr/lib64 /lib64 --dev /dev --proc /proc --tmpfs /tmp \
			--bind "$scratch_dir" /case --chdir /case --clearenv --setenv HOME /tmp \
			--setenv PATH /nonexistent --setenv XDG_CACHE_HOME /case/cache \
			/usr/bin/sh -c 'exec 9>/case/out/event; export RNX_FILE_ROUTE_FD=9; exec ./application run entry.rn "two words" ""' \
			>"$scratch_dir/out/stdout" 2>"$scratch_dir/out/stderr" || { cat "$scratch_dir/out/stderr"; exit 1; }
	fi
	printf '[42, ["two words", ""], ["two words", ""]]\n' | cmp - "$scratch_dir/out/stdout"
	test ! -s "$scratch_dir/out/stderr"
	jq -es 'length == 1 and .[0].route == "execution"' "$scratch_dir/out/event" >/dev/null
	find "$scratch_dir/cache" -type f \( -name engine -o -name helper \) -printf '%P %i\n' | LC_ALL=C sort >"$scratch_dir/out/$mode"
done
test "$(wc -l <"$scratch_dir/out/cold")" -eq 2
cmp "$scratch_dir/out/cold" "$scratch_dir/out/warm"
cmp "$scratch_dir/out/cold" "$scratch_dir/out/memfd"
echo 'PASS relocated app, offline module and argv, cold, warm, and sealed memory'
