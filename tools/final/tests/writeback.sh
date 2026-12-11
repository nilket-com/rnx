#!/bin/bash
# Run on nano inside a dedicated delegated service in a private writeback slice.
set -euo pipefail
source tools/final/clean/ownership.sh
source tools/final/clean/verify-tools.sh
source tools/final/clean/writeback.sh
if detail=$(writeback_admit "$((writeback_threshold - 1))" 2>&1); then exit 1; fi
[[ $detail == *"available=$((writeback_threshold - 1)) reservation=$writeback_cap threshold=$writeback_threshold"* ]]
writeback_admit "$writeback_threshold"
group=$(sed -n 's/^0:://p' /proc/self/cgroup)
parent=${group%/*}
slice=${parent##*/}
[[ $slice =~ ^rnxwriteback[0-9a-f]{32}\.slice$ ]]
limit=$writeback_shmem
writeback_space "$limit" "$limit" yes
if detail=$(writeback_space "$((limit-1))" "$limit" yes 2>&1); then exit 1; fi
[[ $detail == *"free=$((limit-1)) required=$limit"* ]]
if detail=$(writeback_space "$limit" "$limit" no 2>&1); then exit 1; fi
[[ $detail == *Linger=yes* ]]
[[ $(loginctl show-user "$(id -u)" -p Linger --value) == yes ]]
area=$(mktemp -d)
trap 'rmdir "$area"' EXIT
claim_run "$area" "$group"
writeback_claim "$area" "$(writeback_root)" "${slice%.slice}"
backing=$RNX_FINAL_WRITEBACK
[[ $(findmnt -n -T "$backing" -o FSTYPE) == tmpfs && $(stat -c %u:%a "$backing") == "$(id -u):700" ]]
cp /usr/bin/true "$backing/probe"
"$backing/probe"
# routing_cli executes an absolute Cargo binary after replacing /dev.
/usr/bin/bwrap --die-with-parent --unshare-net --ro-bind / / --dev /dev --proc /proc -- "$backing/probe"
# Exercise the offline build capsule that replaces /tmp and remounts its output.
PYTHONPATH=rune/tools/xtask/measure python3 -B - "$backing" <<'CAPSULE'
import shutil
import subprocess
import sys
from pathlib import Path
from build_capsule import prepare

base = Path(sys.argv[1])
for name in ("out", "source", "harness", "toolchain", "cache"):
	(base / name).mkdir()
args, env = prepare(*(base / name for name in ("out", "source", "harness", "toolchain", "cache")))
shutil.copy2(base / "probe", base / "out/target/probe")
subprocess.run(args + ["--", env["CARGO_TARGET_DIR"] + "/probe"], env=env, check=True)
CAPSULE
final_verify_tools "${1:?published baseline}" "$PWD" "${2:?pinned loader-cache seed}"
jq '.boot="previous boot"' "$area/attempt.json" >"$area/attempt.new"
mv "$area/attempt.new" "$area/attempt.json"
mv "$backing" "$backing.original"
mkdir -m 700 "$backing"
touch "$backing/foreign"
if recover_run "$area"; then exit 1; fi
[[ -f $backing/foreign && -e $area/attempt.json ]]
rm "$backing/foreign"
rmdir "$backing"
mv "$backing.original" "$backing"
recover_run "$area"
[[ ! -e $backing && ! -e $area/attempt.json ]]
# Run the fixture through both normal and environment-cleared nested paths.
cg=/sys/fs/cgroup$group
mkdir "$cg/stage-control"
echo 0 >"$cg/stage-control/cgroup.procs"
export PYTHONDONTWRITEBYTECODE=1
for mode in direct nested; do
	if [[ $mode == direct ]]; then
		export RNX_FINAL_FIXTURE_SLICE="${slice%.slice}-rnxfixture636f6e74726f6c.slice"
	else
		unset RNX_FINAL_FIXTURE_SLICE
	fi
	python3 -B -m unittest discover -s tools/column -p test_memory_resources.py -k live
done
systemctl --user stop "${slice%.slice}-rnxfixture636f6e74726f6c.slice"
echo "PASS admission, linger, tmpfs space, executable target, bootstrap verifier, orphan recovery and both fixture paths"
