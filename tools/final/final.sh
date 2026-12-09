#!/bin/sh
# Entry of rnx's final: start the clock, admit and build the controller from
# the candidate within the CPU and memory budget, then hand it a single-use record.
# Usage: tools/final/final.sh --out DIR [--complete | --required | --quality-only | --stages A,B]
set -eu

# Seconds since boot (CLOCK_BOOTTIME), before anything else.
started=$(cut -d' ' -f1 /proc/uptime) || exit 1

# Constants shared with the controller; tests/bootstrap.rs checks they agree.
FLOOR_BYTES=21474836480         # controller::DISK_FLOOR_BYTES, 20 GiB
COLD_BYTES=4294967296           # scheduler::COLD_BYTES, 4 GiB
RESERVE_BYTES=2147483648        # memory::RESERVE_BYTES, 2 GiB
JOB_MEMORY_BYTES=3221225472     # memory::JOB_MEMORY_BYTES, 3 GiB

root=$(cd "$(dirname "$0")/../.." && pwd -P)
cd "$root"
export GIT_OPTIONAL_LOCKS=0
fail() {
	echo "final.sh: $*" >&2
	exit 1
}

channel=$(sh "$root/tools/rust-toolchain.sh" "$root/rust-toolchain.toml") || fail "invalid Rust pin"

# Read-only modes can inspect a finished receipt from the caller checkout.

reader=false
development=false
need_value=false
out=
option=
for argument in "$@"; do
	if $need_value; then
		if [ "$option" = --out ]; then out=$argument; fi
		need_value=false
		continue
	fi
	option=$argument
	case "$argument" in
		--out|--bootstrap) need_value=true ;;
		--stages) development=true; need_value=true ;;
		--quality-only) development=true ;;
		--docs-successor) need_value=true ;;
		--revalidate|--abandon-diagnostics) reader=true ;;

	esac
done
if [ -z "${RNX_BOOTSTRAP_FIXTURE:-}" ]; then
	[ -z "${RNX_BOOTSTRAP_DISK_BYTES+x}" ] || fail "fixture disk bytes are refused outside the bootstrap controls"
	[ -z "${RNX_BOOTSTRAP_CGROUP_ROOT:-}${RNX_BOOTSTRAP_MEMINFO:-}${RNX_BOOTSTRAP_MEMBERSHIP:-}" ] || fail "fixture memory sources are refused outside the bootstrap controls"
fi
# These commands read terminal records and do not enter the stage scheduler.
# A caller with an installed controller can also invoke it directly.
if $reader; then
	reader_dir=$(mktemp -d "${TMPDIR:-/tmp}/rnx-final-reader.XXXXXXXX")
	trap 'rm -rf -- "$reader_dir"' EXIT
	trap 'exit 130' INT
	trap 'exit 143' TERM
	export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} CARGO_HOME="$reader_dir/cargo"
	export XDG_CACHE_HOME="$reader_dir/cache" TMPDIR="$reader_dir/tmp"
	mkdir "$TMPDIR"
	unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER CARGO_TARGET_DIR CARGO_BUILD_BUILD_DIR
	CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 cargo "+$channel" build --locked -p rnx-final --target-dir "$reader_dir/target"
	"$reader_dir/target/debug/rnx-final" "$@"
	exit $?
fi
if $development; then
	[ -z "${RNX_FINAL_RUN:-}" ] || fail "development runs need their own checkout"
	[ -n "$out" ] || fail "a development run needs --out"
	out=$(realpath -m -- "$out")
	case "$out" in
		"$root"/*)
			git check-ignore -q -- "$out" || fail "output inside the checkout must be ignored"
			;;
	esac
	root_target=$root/target/final-development
	mkdir -p -- "$root_target" "$(dirname -- "$out")"
	[ "$(realpath -e -- "$root_target")" = "$root_target" ] || fail "noncanonical development target"
	exec 9<"$root_target"
	flock -n 9 || fail "another development run owns this target"
	mkdir -- "$out" || fail "output already exists"
	if ! python3 -B ci/preflight.py --static --development > "$out/STATIC.json"; then
		printf 'FAIL %s\n' "$out/STATIC.json"
		exit 1
	fi
	controller_target=$root_target/controller
	if [ -e "$controller_target" ] || [ -L "$controller_target" ]; then
		[ "$(realpath -e -- "$controller_target")" = "$controller_target" ] || fail "noncanonical development controller target"
	fi
	unset MAKEFLAGS CARGO_MAKEFLAGS MFLAGS CARGO_TARGET_DIR CARGO_BUILD_BUILD_DIR RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER
	if ! CARGO_BUILD_BUILD_DIR="$controller_target" CARGO_BUILD_JOBS=1 \
		cargo "+$channel" build --locked --release -p rnx-final --target-dir "$controller_target" \
		>"$root_target/controller.log" 2>&1; then
		jq -n --arg log "$root_target/controller.log" '{status:"FAIL",phase:"bootstrap",log:$log,publication_eligible:false}' \
			> "$out/RESULT.json"
		printf 'FAIL %s\n' "$out/RESULT.json"
		exit 1
	fi
	RNX_FINAL_DEV_STARTED=$started "$controller_target/release/rnx-final" "$@" 9<&-
	exit $?
fi
run_member=
if ! $reader && [ -z "${RNX_BOOTSTRAP_FIXTURE:-}" ]; then
	if [ -z "${RNX_FINAL_RUN:-}" ]; then
		exec /bin/bash "$root/tools/final/clean/entry.sh" "$started" "$@"
	fi
	[ "$root" = "$RNX_FINAL_RUN/source" ] && [ /proc/self/fd/7 -ef "$RNX_FINAL_AREA" ] || fail "lost build area lease"
	[ "$out" = "$RNX_FINAL_RECEIPTS" ] || fail "receipt directory differs"
	started=$RNX_FINAL_STARTED
	run_member=$(jq -nc --arg run "$RNX_FINAL_RUN" --arg base "$RNX_FINAL_BASELINE" --slurpfile limits "$RNX_FINAL_RUN/limits" '{directory:$run,baseline:$base,limits:$limits[0]}')
	run_member=", \"clean_run\": $run_member"
	trap 'code=$?; if [ "$code" -ne 0 ]; then bash "$root/tools/final/clean/release.sh" "$RNX_FINAL_RUN" "$out" bootstrap; fi; exit "$code"' EXIT
	trap 'exit 130' INT
	trap 'exit 143' TERM
fi

# Each command's own status is checked before its output is believed: a
# pipeline or a substitution inside a test would hide a failure.
number() {
	case $2 in
		'' | *[!0-9]*) fail "$1 is not a number: '$2'" ;;
	esac
}
digest() {
	case $2 in
		[0-9a-f]*) [ ${#2} -eq 64 ] || fail "$1 is not a SHA-256: '$2'" ;;
		*) fail "$1 is not a SHA-256: '$2'" ;;
	esac
}

# Disk: the final's floor and one cold Cargo target directory.
fixture=false
target=$root/target/final-controller
probe=$target
while [ ! -e "$probe" ]; do probe=${probe%/*}; done
filesystem=$(stat -f -c '%T:%i' -- "$probe") || fail "cannot identify filesystem for $probe"
if [ "${RNX_BOOTSTRAP_DISK_BYTES+x}" ]; then
	[ -n "${RNX_BOOTSTRAP_FIXTURE:-}" ] || fail "fixture disk bytes are refused outside the bootstrap controls"
	fixture=true
	free=$RNX_BOOTSTRAP_DISK_BYTES
else
	free=$(df -B1 --output=avail -- "$probe") || fail "df failed for $probe"
	free=$(printf '%s\n' "$free" | tail -n 1 | tr -d ' ')
fi
number "free disk" "$free"
[ "$free" -ge $((FLOOR_BYTES + COLD_BYTES)) ] || fail "disk: $target (filesystem $filesystem at $probe): $free bytes free, $((FLOOR_BYTES + COLD_BYTES)) needed"

# Memory: the least of the host's available memory and every enclosing
# control group's finite high or max limit minus its usage, with no credit
# for page cache; one build job and the reserve must fit.
cgroup_root=${RNX_BOOTSTRAP_CGROUP_ROOT:-/sys/fs/cgroup}
meminfo=${RNX_BOOTSTRAP_MEMINFO:-/proc/meminfo}
if [ -n "${RNX_BOOTSTRAP_CGROUP_ROOT:-}${RNX_BOOTSTRAP_MEMINFO:-}${RNX_BOOTSTRAP_MEMBERSHIP:-}" ]; then
	# Only the bootstrap controls use fixture sources; the controller refuses
	# a handoff that says so.
	[ -n "${RNX_BOOTSTRAP_FIXTURE:-}" ] || fail "fixture memory sources are refused outside the bootstrap controls"
	fixture=true
fi
available=$(awk '/^MemAvailable:/ {print $2}' "$meminfo") || fail "cannot read $meminfo"
number "MemAvailable" "$available"
usable=$((available * 1024))
group=$(sed -n 's/^0:://p' "${RNX_BOOTSTRAP_MEMBERSHIP:-/proc/self/cgroup}") || fail "cannot read the control group membership"
[ -n "$group" ] || fail "no unified control group"
while [ -n "$group" ] && [ "$group" != "/" ]; do
	directory="$cgroup_root$group"
	current=$(cat "$directory/memory.current") || fail "cannot read $directory/memory.current"
	number "$directory/memory.current" "$current"
	for limit in memory.high memory.max; do
		value=$(cat "$directory/$limit") || fail "cannot read $directory/$limit"
		if [ "$value" != max ]; then
			number "$directory/$limit" "$value"
			headroom=$((value - current))
			[ "$headroom" -ge 0 ] || headroom=0
			[ "$headroom" -ge "$usable" ] || usable=$headroom
		fi
	done
	group=${group%/*}
done
[ "$usable" -ge $((RESERVE_BYTES + JOB_MEMORY_BYTES)) ] || fail "memory: $usable bytes usable, $((RESERVE_BYTES + JOB_MEMORY_BYTES)) needed for one build job"

cpus=$(nproc) || fail "cannot read CPU availability"
number "available CPUs" "$cpus"
jobs=$(((usable - RESERVE_BYTES) / JOB_MEMORY_BYTES))
[ "$jobs" -le "$cpus" ] || jobs=$cpus
[ "$jobs" -le 4 ] || jobs=4
[ "$jobs" -ge 1 ] || fail "no CPUs available for bootstrap"

candidate=$(git rev-parse --verify HEAD) || fail "no candidate commit"
status=$(git status --porcelain) || fail "git status failed"
[ -z "$status" ] || fail "the checkout is not clean"
lock_sha=$(sha256sum Cargo.lock) || fail "cannot hash Cargo.lock"
lock_sha=${lock_sha%% *}
digest "the lock file digest" "$lock_sha"
toolchain=$(rustc "+$channel" -vV) || fail "the pinned toolchain is missing"
toolchain_sha=$(printf '%s\n' "$toolchain" | sha256sum) || fail "cannot hash the toolchain"
toolchain_sha=${toolchain_sha%% *}
digest "the toolchain digest" "$toolchain_sha"

# The bootstrap has its own memory-bounded width and no inherited jobserver.
unset MAKEFLAGS CARGO_MAKEFLAGS MFLAGS
# Claim a new target atomically. A previous version may have used this
# pathname without claiming it. Only the agreed migration may remove it.
parent=$root/target
mkdir -p -- "$parent"
[ "$(realpath -e -- "$parent")" = "$parent" ] || fail "noncanonical bootstrap parent"
exec 8<"$parent"
flock -x 8 || fail "cannot lock bootstrap parent"
owner_id() {
	stat -c '%d:%i' -- "$root" "$1"
}
if [ ! -e "$target" ] && [ ! -L "$target" ]; then
	pending=$(mktemp -d -- "$parent/.bootstrap-owner-XXXXXXXX")

	# Cargo adds its standard signature only to directories it creates.
	printf '%s\n' 'Signature: 8a477f597d28d172789f06886806bc55' > "$pending/CACHEDIR.TAG"
	owner_id "$pending" > "$pending/OWNER"
	mv -nT -- "$pending" "$target"
	[ ! -d "$pending" ] || fail "bootstrap target appeared during claim"
fi
[ -d "$target" ] && [ ! -L "$target" ] && [ -f "$target/OWNER" ] && [ ! -L "$target/OWNER" ] || fail "unowned bootstrap target"
owner_id "$target" | cmp -s - "$target/OWNER" || fail "bootstrap owner changed"
exec 9<"$target"
flock -nx 9 || fail "bootstrap target in use"
exec 8<&-
CARGO_INCREMENTAL=0 CARGO_BUILD_BUILD_DIR="$target" CARGO_BUILD_JOBS="$jobs" cargo "+$channel" build --locked --release -p rnx-final --message-format=json-render-diagnostics --target-dir "$target" > "$target/bootstrap-build.jsonl" || fail "the controller did not build"
artifact="$target/release/rnx-final"
artifact_sha=$(sha256sum "$artifact") || fail "cannot hash the controller"
artifact_sha=${artifact_sha%% *}
digest "the controller digest" "$artifact_sha"
built=$(cut -d' ' -f1 /proc/uptime) || fail "cannot read /proc/uptime"

handoff="$target/handoff"
mkdir -p "$handoff"
record="$handoff/$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n').json"
cat > "$record.pending" <<EOF
{"schema": 1, "started": $started, "built": $built, "candidate": "$candidate", "clean": true,
 "cargo_lock_sha256": "$lock_sha", "toolchain_sha256": "$toolchain_sha", "jobs": $jobs,
 "recipe": ["cargo", "+$channel", "build", "--locked", "--release", "-p", "rnx-final", "--target-dir", "$target"],
 "artifact": "$artifact", "artifact_sha256": "$artifact_sha", "memory_usable_bytes": $usable, "disk_free_bytes": $free,
 "fixture": $fixture$run_member}
EOF
mv "$record.pending" "$record"
exec "$artifact" --bootstrap "$record" "$@"
