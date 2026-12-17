#!/bin/sh
# Both lock formats verify their artifact before reporting a manager-owned event.
set -eu
manager=$(realpath -- "$1")
scratch_dir=$(mktemp -d)
trap 'rm -rf -- "$scratch_dir"' EXIT
for format in 1 2; do
	app=$scratch_dir/v$format
	mkdir -p "$app/src"
	printf 'pub fn main(_){}\n' >"$app/src/main.rn"
	cat >"$app/override" <<'RUN'
#!/bin/sh
test -z "${RNX_FILE_ROUTE_FD+x}" || exit 91
printf 'effect %s\n' "$1"
RUN
	chmod +x "$app/override"
	printf 'format=%s\n[application]\nentry="src/main.rn"\n[executable]\npath="override"\n' "$format" >"$app/rnx.toml"
	for step in lock build; do "$manager" "$step" --manifest "$app/rnx.toml" --offline; done
	RNX_FILE_ROUTE_FD=9 "$manager" run --manifest "$app/rnx.toml" 9>"$scratch_dir/events" >"$scratch_dir/stdout"
	printf 'effect run\n' | cmp - "$scratch_dir/stdout"
	jq -es 'length == 1 and .[0].route == "manifest_ineligible" and .[0].reason == "executable_override"' "$scratch_dir/events" >/dev/null
	printf '// now stale\n' >>"$app/src/main.rn"
	if RNX_FILE_ROUTE_FD=9 "$manager" run --manifest "$app/rnx.toml" 9>"$scratch_dir/events" >"$scratch_dir/stdout" 2>"$scratch_dir/error"; then exit 1; fi
	test ! -s "$scratch_dir/events" && test ! -s "$scratch_dir/stdout"
	grep -qi 'changed' "$scratch_dir/error"
done
echo 'PASS both executable override formats emit once and stale locks fail before selection'
