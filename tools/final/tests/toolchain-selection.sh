#!/bin/bash
# ADR 0425 Control 2. Pass the already built controller and xtask binaries
# (use "-" for the other package during its own suite).
set -euo pipefail
source_root=$(cd "$(dirname -- "$0")/../../.." && pwd -P)
final=${1:?controller binary or -}
xtask=${2:?xtask binary or -}
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
repo=$scratch/source
bin=$scratch/bin
trace=$bin/commands
mkdir -p "$repo" "$bin"
export PATH="$bin:/usr/bin:/bin" PYTHONDONTWRITEBYTECODE=1
export GIT_CONFIG_GLOBAL="$scratch/gitconfig"
touch "$scratch/allowed-signers"
git config --file "$GIT_CONFIG_GLOBAL" gpg.ssh.allowedSignersFile "$scratch/allowed-signers"
unset RUSTUP_TOOLCHAIN RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER CARGO_TARGET_DIR CARGO_BUILD_BUILD_DIR
unset RNX_FINAL_RUN RNX_FINAL_AREA RNX_VALIDATION_CONTEXT RNX_BOOTSTRAP_DISK_BYTES
copy() {
	install -D -m 644 "$source_root/$1" "$repo/$1"
}
for path in tools/final/{final.sh,lint-package-no-std.json,tests/suite-scratch.sh} tools/{rust-toolchain.sh,export-source.sh} \
	tools/column/{paired_build.py,owned_build.py,child_result.py} \
	rune/tools/xtask/supplemental/receipts.py engine/launcher/installed/{build-export.sh,export-rustc.sh}; do
	copy "$path"
done
# The paired builder can reach its selection without disk admission depending
# on the test machine's spare space. All Cargo commands below are fixtures.
mkdir -p "$repo/ci"
install -m 644 "$source_root/ci/preflight.py" "$repo/ci/live_preflight.py"
copy ci/commit_subjects.py
printf 'raise SystemExit(0)\n' >"$repo/ci/disk_space.py"
cat >"$repo/ci/preflight.py" <<'PREFLIGHT'
import json
from pathlib import Path
import sys
from live_preflight import nightly_lint

assert sys.argv[1:] in (["--static"], ["--static", "--development"])
try:
    nightly_lint(Path.cwd())
except ValueError as error:
    print(json.dumps({"status": "FAIL", "error": str(error)}))
    raise SystemExit(1)
print(json.dumps({"status": "PASS", "scope": "fixture"}))
PREFLIGHT
printf '[workspace]\n' >"$repo/Cargo.toml"
touch "$repo/Cargo.lock"
printf 'target/\n' >"$repo/.gitignore"

cat >"$bin/cargo" <<'CARGO'
#!/bin/bash
set -eu
bin=$(dirname -- "$0")
printf '%s %s %s %s\n' cargo "$1" "$2" "$PWD" >>"$bin/commands"
[[ $1 == +* ]]
case $2 in
	build)
		# Stop the export controls at the command boundary.
		case "$PWD" in */export-*/*) exit 73 ;; esac
		target=${CARGO_TARGET_DIR:-}
		previous=
		for arg; do
			if [[ $previous == --target-dir ]]; then target=$arg; fi
			previous=$arg
		done
		[[ -n $target ]]
		mkdir -p "$target/release"
		for name in rnx rnx-final; do
			printf '#!/bin/sh\nexit 0\n' >"$target/release/$name"
			chmod +x "$target/release/$name"
		done
		printf '   Compiling rune v0.0.0\n   Compiling rnx v0.0.0\n'
		;;
	test)
		# A single identical test artifact per listing request makes
		# suite-map exercise its ordinary list and ignored-list paths.
		if [[ " $* " == *" --no-run "* ]]; then
			jq -nc --arg exe "$bin/test-case" \
				'{reason:"compiler-artifact",profile:{test:true},target:{kind:["test"],name:"fixture"},executable:$exe}'
		fi
		;;
	clean) ;;
	-V) exit 73 ;;
	*) exit 91 ;;
esac
CARGO
cat >"$bin/rustc" <<'RUSTC'
#!/bin/sh
printf '%s %s %s %s\n' rustc "$1" "$2" "$PWD" >>"$(dirname -- "$0")/commands"
printf 'fixture rustc %s\n' "$1"
RUSTC
cat >"$bin/rustup" <<'RUSTUP'
#!/bin/sh
[ "$1" = which ] && [ "$2" = --toolchain ] || exit 91
printf '%s/compilers/%s/%s\n' "$(dirname -- "$0")" "$3" "$4"
RUSTUP
cat >"$bin/test-case" <<'TEST'
#!/bin/sh
case " $* " in
	*" --ignored "*) ;;
	*) printf 'pin_fixture: test\n' ;;
esac
TEST
cat >"$bin/strace" <<'TRACE'
#!/bin/sh
while [ "$1" != cargo ]; do
	[ "$1" ] || exit 91
	shift
done
exec "$@"
TRACE
chmod +x "$bin"/{cargo,rustc,rustup,test-case,strace}

# Exercise the clean entry through its fetch commands. Its fixture admits a
# disposable area without a service, tool installation or repository downloads.
for name in entry release ownership downloads verify-tools; do copy "tools/final/clean/$name.sh"; done
printf 'final_host_start() { printf "{}\n"; }\n' >"$repo/tools/final/clean/host.sh"
printf '\nfinal_verify_tools() { :; }\n' >>"$repo/tools/final/clean/verify-tools.sh"
printf "{}\n" >"$repo/tools/final/host-tools.json"
cat >>"$repo/tools/final/clean/ownership.sh" <<'OWNERSHIP'

# This fixture stops at fetch dispatch and never opens the gate's sockets.
# Keep its scratch inside the final's assigned stage directory.
check_socket_room() { :; }
published_head() { printf '%s\n' "$PIN_FIXTURE_BASE"; }
read_limits() { printf 'null\n' >"$4"; }
claim_run() {
	claim_directory "$1/run"
	jq -nc --arg identity "$(stat -c '%d:%i' "$1/run")" '{identity:$identity}' >"$1/attempt.json"
}
OWNERSHIP
# Exercise outer admission and then run the nested complete fixture with the
# outer environment still present. Only the launcher passes the slice argument.
cat >"$repo/tools/final/clean/writeback.sh" <<'WRITEBACK'
writeback_start() {
	[[ $1 == rnxwriteback00000000000000000000000000000000.slice && -z ${PIN_NESTED_ENTRY:-} ]]
	[[ ${args[*]} == --complete ]]
	local nested_status=0
	(PIN_NESTED_ENTRY=1 RNX_FINAL_WRITEBACK=/tmp/outer-targets RUNTIME_DIRECTORY=/run/outer \
		PIN_FIXTURE_AREA="$area-nested" RNX_FINAL_RUNS_ROOT="$area-nested" PIN_FIXTURE_TRACE="$out/nested.trace" \
		bash tools/final/clean/entry.sh 0 --out "$out/nested" "${args[@]}") || nested_status=$?
	[[ $nested_status == 73 && -s $out/nested.trace ]]
	jq -e '.scope=="fixture" and .status=="PASS"' "$out/nested/STATIC.json" >/dev/null
	printf 'admitted once\n' >"$out/outer-admission"
}
WRITEBACK
cat >>"$repo/tools/final/clean/downloads.sh" <<'DOWNLOADS'

download_plan() { :; }
restore_downloads() { :; }
fetch_locked() {
	[[ $1 == cargo ]] || return 73
	jq -e '.status == "PASS" and .scope == "fixture"' "$RNX_FINAL_RECEIPTS/STATIC.json" >/dev/null
	printf '%s %s\n' "$2" "$6" >>"$PIN_FIXTURE_TRACE"
}
DOWNLOADS
printf '#!/bin/sh\nif [ "$1" = release ]; then printf "{}\\n" >"$2/space.json"; fi\n' \
	>"$repo/tools/final/clean/space.sh"
chmod +x "$repo/tools/final/clean/space.sh"
cat >"$bin/sed" <<'SED'
#!/bin/sh
if [ "$*" = '-n s/^0:://p /proc/self/cgroup' ]; then
	printf '/pin-fixture.service\n'
else
	exec /usr/bin/sed "$@"
fi
SED
cat >"$bin/sha256sum" <<'SHA'
#!/bin/sh
if [ "$PWD" = "${PIN_FIXTURE_AREA:-}/run/tools" ] && [ "$*" = '--status -c' ]; then
	read -r digest file
	[ -n "$digest" ] && [ "$file" = rustup ] && [ -x "$file" ]
else
	exec /usr/bin/sha256sum "$@"
fi
SHA
chmod +x "$bin"/{sed,sha256sum}
mkdir -p "$repo/adapters/polars"
touch "$repo/adapters/polars/Cargo.toml"

# Compose fictitious versions so these are fixture inputs, not live selectors.
versions=()
for minor in 201 202 203 204; do
	version=$(printf '1.%d.0' "$minor")
	versions+=("$version")
	mkdir -p "$bin/compilers/$version"
	for program in cargo rustc; do
		printf '%s %s\n' "$program" "$version" >"$bin/compilers/$version/$program"
	done
done
pin() {
	printf '[toolchain]\nchannel = "%s"\n' "$1" >"$repo/rust-toolchain.toml"
	cp "$repo/rust-toolchain.toml" "$repo/rune/rust-toolchain.toml"
}
cd "$repo"
git init -q
git config user.name fixture
git config user.email fixture@example.invalid
git config commit.gpgsign false
git config core.hooksPath /dev/null
anchor_pin=$(printf '1.%d.0' 200)
pin "$anchor_pin"
git add .
git commit -qm anchor
anchor=$(git rev-parse HEAD)
pin "${versions[0]}"
git commit -qam base
original_base=$(git rev-parse HEAD)
pin "${versions[1]}"
git commit -qam changed-base
changed_base=$(git rev-parse HEAD)
pin "${versions[2]}"
git commit -qam candidate

check_clean_scripts() {
	local dir=$1 base=$2 base_pin=$3 candidate_pin=$4
	local area=$scratch/fetch-area fetch_root=$dir/fetch-source run status=0
	# The entry checks the plan/implementation lineage before exporting the
	# candidate. Give each independent baseline a matching fixture record.
	local plan candidate
	plan=$(git commit-tree "$base^{tree}" -p "$base" -m 'plan: adr 0425 pin fixture')
	git worktree add --quiet --detach "$fetch_root" HEAD
	printf '%s\n' "$anchor" >"$fetch_root/tools/final/clippy-base"
	jq -nc --arg anchor "$anchor" --arg hash "$(sha256sum </etc/ld.so.cache | cut -d' ' -f1)" \
		'{anchor:$anchor,installed_setup:{outer_reference:{host_inputs:{loader_cache_sha256:$hash}}}}' \
		>"$fetch_root/tools/column/fixed_route_policy.json"
	git -C "$fetch_root" add tools
	candidate=$(git -C "$fetch_root" commit-tree "$(git -C "$fetch_root" write-tree)" -p "$plan" -m 'impl: adr 0425 pin fixture')
	git -C "$fetch_root" checkout --quiet --detach "$candidate"
	: >"$trace"
	local outer=()
	if [[ $dir == "$scratch/original" ]]; then
		outer=(--complete --writeback-slice rnxwriteback00000000000000000000000000000000.slice)
	fi
	(cd "$fetch_root"; env -i PATH="$PATH" HOME="$HOME" GIT_CONFIG_GLOBAL="$GIT_CONFIG_GLOBAL" \
		PIN_FIXTURE_BASE="$base" PIN_FIXTURE_TRACE="$trace" PIN_FIXTURE_AREA="$area" \
		RNX_FINAL_RUNS_ROOT="$area" bash tools/final/clean/entry.sh 0 --out "$dir/fetch" "${outer[@]}") || status=$?
	[[ $status == 73 ]]
	if ((${#outer[@]})); then [[ -s $dir/fetch/outer-admission ]]; fi
	run=$area/run
	diff -u <(printf '+%s %s\n' "$candidate_pin" Cargo.toml "$base_pin" \
		"$run/scratch/fetch-sources/$base/Cargo.toml" "$anchor_pin" "$run/scratch/fetch-sources/$anchor/Cargo.toml") \
		<(awk '($2 == "Cargo.toml" || $2 ~ /\/fetch-sources\/[^/]+\/Cargo.toml$/) && !seen[$0]++' "$trace")

	if [[ $dir == "$scratch/original" ]]; then
		local bad_area=$dir/nightly-area
		(cd "$fetch_root"
		 jq --arg pin "+$base_pin" '.runner = $pin' tools/final/lint-package-no-std.json >route.json
		 mv route.json tools/final/lint-package-no-std.json
		 git add tools/final/lint-package-no-std.json
		 git -c commit.gpgsign=false commit -q --amend --no-edit
		)
		: >"$trace"
		status=0
		(cd "$fetch_root"; env -i PATH="$PATH" HOME="$HOME" GIT_CONFIG_GLOBAL="$GIT_CONFIG_GLOBAL" \
			PIN_FIXTURE_BASE="$base" PIN_FIXTURE_TRACE="$trace" PIN_FIXTURE_AREA="$bad_area" \
			RNX_FINAL_RUNS_ROOT="$bad_area" bash tools/final/clean/entry.sh 0 --out "$dir/nightly-complete") || status=$?
		[[ $status == 1 && ! -s $trace ]]
		jq -e '.status == "FAIL" and (.error | contains("writer and runner use different toolchains"))' \
			"$dir/nightly-complete/STATIC.json" >/dev/null
	fi

	: >"$trace"
	local release_area=$dir/release-area release_run=$dir/release-area/run
	(
		source tools/final/clean/ownership.sh
		claim_directory "$release_area"
		claim_run "$release_area" /pin-fixture.service
		exec 7<"$release_area"
		flock -nx 7
		mkdir -p "$release_run/source/target/cache" "$dir/release"
		cp rust-toolchain.toml "$release_run/source/"
		printf 'Signature: 8a477f597d28d172789f06886806bc55\n' >"$release_run/source/target/cache/CACHEDIR.TAG"
		RNX_FINAL_AREA="$release_area" RNX_FINAL_BASELINE="$base" RNX_FINAL_CANDIDATE="$candidate" \
			RNX_FINAL_STARTED=0 bash "$repo/tools/final/clean/release.sh" "$release_run" "$dir/release" terminal
	)
	diff -u <(printf 'cargo +%s clean %s/source\n' "$candidate_pin" "$release_run") "$trace"
	jq -e '.removed and .targets_cleaned == 1' "$dir/release/CLEANUP.json" >/dev/null
}

check_commands() {
	local label=$1 verb=$2 base=$3 candidate=$4 base_count=$5 candidate_count=$6
	awk -v verb="$verb" -v candidate="$repo" -v base_pin="+$base" -v cand_pin="+$candidate" \
		-v base_count="$base_count" -v cand_count="$candidate_count" '
		$1 == "cargo" && $3 == verb {
			if ($4 == candidate) {
				if ($2 != cand_pin) bad = 1
				after++
			} else {
				if ($2 != base_pin) bad = 1
				before++
			}
		}
		END {exit (bad || before != base_count || after != cand_count)}
		' "$trace" || { cat "$trace" >&2; echo "$label chose the wrong toolchain" >&2; return 1; }
}

run_final() {
	local label=$1 base=$2 base_pin=$3 candidate_pin=$4
	local dir=$scratch/$label
	mkdir "$dir"
	: >"$trace"
	# suite-map invokes each suite once per role, including its test-list path.
	"$final" suite-map --base "$base" --candidate "$repo" --scratch "$dir" --out "$dir/map.json"
	jq -e '.status == "PASS"' "$dir/map.json" >/dev/null
	check_commands suite-map test "$base_pin" "$candidate_pin" 7 7
	: >"$trace"
	"$final" suite-compare --base "$base" --candidate "$repo" --scratch "$dir" \
		--workspaces file-provider --out "$dir/compare.json" >/dev/null
	jq -e --arg b "+$base_pin" --arg c "+$candidate_pin" \
		'.status == "PASS" and .workspaces[0].before.command[1] == $b and .workspaces[0].after.command[1] == $c' \
		"$dir/compare.json" >/dev/null
	check_commands suite-compare test "$base_pin" "$candidate_pin" 1 1

	for mode in ordinary source-only; do
		local -a args=()
		local paired_base=$base_pin
		if [[ $mode == source-only ]]; then args+=(--source-only); paired_base=$candidate_pin; fi
		: >"$trace"
		if ! env -i PATH="$PATH" HOME="$HOME" PYTHONDONTWRITEBYTECODE=1 \
			python3 -B tools/column/paired_build.py --cargo "$bin/cargo" --out "$dir/$mode" \
			--baseline "$base" --candidate HEAD "${args[@]}"; then
			jq -r .error "$dir/$mode/RESULT.json" >&2
			return 1
		fi
		jq -e --arg b "+$paired_base" --arg c "+$candidate_pin" --arg base "$base" \
			--arg cand "$(git rev-parse HEAD)" \
			'.status == "PASS" and [.builds[].source_commit] == [$base,$cand] and [.builds[].command[1]] == [$b,$c]' \
			"$dir/$mode/RESULT.json" >/dev/null
		diff -u <(printf '+%s\n' "$paired_base" "$candidate_pin") <(awk '$1 == "cargo" {print $2}' "$trace")
		for program in cargo rustc; do
			diff -u <(sha256sum "$bin/compilers/$paired_base/$program" \
				"$bin/compilers/$candidate_pin/$program" | cut -d' ' -f1) \
				<(jq -r --arg program "$program" '.builds[].compiler[$program]' "$dir/$mode/RESULT.json")
		done
	done

	: >"$trace"
	RNX_BOOTSTRAP_FIXTURE=1 RNX_BOOTSTRAP_DISK_BYTES=34359738368 \
		RNX_BOOTSTRAP_MEMINFO="$scratch/meminfo" RNX_BOOTSTRAP_MEMBERSHIP="$scratch/membership" \
		sh tools/final/final.sh --out "$dir/bootstrap"
	local handoff=(target/final-controller/handoff/*.json)
	jq -e --arg pin "+$candidate_pin" \
		'.recipe[1] == $pin' "${handoff[-1]}" >/dev/null
	check_commands bootstrap build "$base_pin" "$candidate_pin" 0 1
	grep -Fxq "rustc +$candidate_pin -vV $repo" "$trace"
	# The next bootstrap receives a fresh handoff rather than choosing an old one.
	mv target/final-controller/handoff "$dir/handoff"

	: >"$trace"
	bash tools/final/tests/suite-scratch.sh "$dir/suite-scratch"
	check_commands suite-scratch test "$base_pin" "$candidate_pin" 0 1

	for script in export-repro export-cargo-home-repro; do
		: >"$trace"
		local status=0
		CARGO_HOME="$scratch/cargo-home" bash "$source_root/engine/launcher/tests/$script.sh" \
			"$repo" "$base" "$dir/$script" "$base" || status=$?
		[[ $status == 73 ]]
		diff -u <(printf '+%s\n' "$base_pin") <(awk '$1 == "cargo" {print $2}' "$trace")
	done
	check_clean_scripts "$dir" "$base" "$base_pin" "$candidate_pin"
}

run_xtask() {
	local label=$1 candidate_pin=$2
	"$xtask" verify --repo "$repo/rune" --out "$scratch/xtask-$label" \
		--suite awfy --check-manifests --workers 1 --jobs 1 --test-threads 1
	jq -e --arg pin "$candidate_pin" '.toolchain == $pin and .check_manifests' \
		"$scratch/xtask-$label/CONFIG.json" >/dev/null
	jq -e '.status == "PASS"' "$scratch/xtask-$label/RESULT.json" >/dev/null
}

check_development_static() {
	local route=tools/final/lint-package-no-std.json mode out status
	jq --arg pin "+${versions[0]}" '.runner = $pin' "$route" >route.json
	mv route.json "$route"
	for mode in quality explicit; do
		local -a scope=(--quality-only)
		if [[ $mode == explicit ]]; then scope=(--stages lint-package-no-std); fi
		out=$scratch/nightly-$mode
		status=0
		: >"$trace"
		sh tools/final/final.sh "${scope[@]}" --out "$out" || status=$?
		[[ $status == 1 && ! -s $trace ]]
		jq -e '.status == "FAIL" and (.error | contains("writer and runner use different toolchains"))' \
			"$out/STATIC.json" >/dev/null
	done
	git restore "$route"
}

printf 'MemAvailable: 104857600 kB\n' >"$scratch/meminfo"
printf '0::/\n' >"$scratch/membership"
mkdir -p "$scratch/cargo-home/registry/src"
if [[ $xtask != - ]]; then
	# Manifest checks open inputs but never run them.
	while IFS= read -r path; do
		mkdir -p "$(dirname "rune/$path")"
		touch "rune/$path"
	done < <(jq -r '[.cases[].inputs[]] | unique[]' "$source_root/rune/tools/xtask/manifests/awfy-live.json")
	git add rune
	git commit -qm xtask-fixtures
fi
for label in original changed-base changed-candidate; do
	base=$original_base
	base_pin=${versions[0]}
	candidate_pin=${versions[2]}
	case $label in
		changed-base) base=$changed_base; base_pin=${versions[1]} ;;
		changed-candidate) candidate_pin=${versions[3]}; pin "$candidate_pin"; git commit -qam changed-candidate ;;
	esac
	if [[ $final != - && $label == original ]]; then check_development_static; fi
	if [[ $final != - ]]; then run_final "$label" "$base" "$base_pin" "$candidate_pin"; fi
	if [[ $xtask != - ]]; then run_xtask "$label" "$candidate_pin"; fi
done
