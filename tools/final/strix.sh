#!/bin/bash
# Launch a dedicated publication service or mirror its immutable evidence.
set -euo pipefail
umask 077

remote() {
	local command
	printf -v command '%q ' "$@"
	ssh -o BatchMode=yes -o StrictHostKeyChecking=yes strix "$command"
}

clean_path() {
	[[ $1 == /* && $1 == "$(realpath -m -- "$1")" && $1 != / ]]
}

sha_inventory() {
	(cd "$1"; find . -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum --)
}

launch() {
	local checkout=$1 area=$2 baseline=$3 candidate=$4 out=$5 prior=${6:-}
	clean_path "$checkout" && clean_path "$area" && clean_path "$out"
	[[ $baseline =~ ^[0-9a-f]{40}$ && $candidate =~ ^[0-9a-f]{40}$ ]]
	[[ $(git ls-remote --exit-code origin refs/heads/main | cut -f1) == "$baseline" ]]
	git verify-commit "$candidate"
	remote /bin/bash -s -- "$checkout" "$area" "$baseline" "$candidate" "$out" "$prior" "$action" <<'STRIX'
set -euo pipefail
checkout=$1 area=$2 baseline=$3 candidate=$4 out=$5 prior=$6 action=$7
cd "$checkout"
[[ $(git rev-parse HEAD) == "$candidate" && $(git rev-parse HEAD^^) == "$baseline" ]]
[[ -z $(git status --porcelain) ]]
git verify-commit "$candidate" "$(git rev-parse HEAD^)"
args=(--docs-successor "$prior")
writeback=()
if [[ -z $prior ]]; then
	id=rnxwriteback$(tr -d '-' </proc/sys/kernel/random/uuid)
	slice=$id.slice
	args=(--complete --writeback-slice "$slice")
	busctl --user call org.freedesktop.systemd1 /org/freedesktop/systemd1 org.freedesktop.systemd1.Manager StartTransientUnit \
		'ssa(sv)a(sa(sv))' "$slice" fail 1 Description s "Private strix final $id" 0 >/dev/null
	trap 'systemctl --user stop "$slice"' EXIT
	writeback=(--slice="$slice" --property="RuntimeDirectory=$id" --property=RuntimeDirectoryMode=0700)
fi
prefix=rnx-final
if [[ $action == rehearse ]]; then
	prefix=rnx-entry-rehearsal
	[[ ! -e $out && ! -L $out ]]
fi
status=0
env -i PATH=/usr/bin:/bin HOME="$HOME" XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" \
	systemd-run --user --wait --collect --unit="$prefix-${out##*/}-${candidate:0:8}" \
	"${writeback[@]}" --property=Type=exec --property=Delegate=yes --property=AllowedCPUs=0-7,10-31 --working-directory="$checkout" \
	--setenv="HOME=$HOME" --setenv="PATH=$HOME/opt/rnx-final/bin:/usr/bin:/bin" \
	--setenv="RNX_FINAL_RUNS_ROOT=$area" --setenv="RNX_VALGRIND_ROOT=$HOME/opt/valgrind" \
	--setenv="RNX_JUPYTER_PYTHON=$HOME/opt/rnx-final/jupyter/bin/python" \
	/bin/sh tools/final/final.sh --out "$out" "${args[@]}" || status=$?
if [[ $action != rehearse ]]; then exit "$status"; fi
[[ $status == 1 ]]
jq -e --arg c "$candidate" '.candidate==$c and .status=="FAIL" and .checks==[] and
	.error=="entry rehearsal reached stage dispatch" and .complete_final==false and
	.publication_eligible==false and .release_error==null and (.records.STORAGE|type=="string")' "$out/RESULT.json" >/dev/null
jq -e --arg c "$candidate" '.candidate==$c and .removed==true' "$out/CLEANUP.json" >/dev/null
hash=$(sha256sum <"$out/WRITEBACK-ADMISSION.json")
jq -e --arg hash "${hash%% *}" '.writeback_admission.backing_sha256==$hash and
	.writeback_admission.pre_mount_pool==30' "$out/ACCEPTANCE.json" >/dev/null
[[ -s $out/STORAGE.json && ! -e $area/run && ! -e $area/attempt.json && ! -e /tmp/$id && ! -e $out/SCHEDULE.json ]]
jq -n --arg candidate "$candidate" '{status:"PASS",candidate:$candidate,stages_started:0,publication_eligible:false}' >"$out/ENTRY-REHEARSAL.json"
printf 'PASS %s/ENTRY-REHEARSAL.json\n' "$out"
STRIX
}

mirror_directory() {
	local source=$1 scratch=$2 part=$3
	clean_path "$source"
	local target="$scratch/$part"
	remote /bin/bash -s -- "$source" <<'STRIX' >"$target.sha256"
set -euo pipefail
cd "$1"
[[ $(pwd -P) == "$1" ]]
[[ -z $(find . ! -type d ! -type f -print -quit) ]]
find . -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum --
STRIX
	mkdir -- "$target"
	rsync -a --safe-links --protect-args -e 'ssh -o BatchMode=yes -o StrictHostKeyChecking=yes' \
		"strix:$source/" "$target/"
	[[ -z $(find "$target" ! -type d ! -type f -print -quit) ]]
	sha_inventory "$target" | cmp -s - "$target.sha256"
}

publish_copy() {
	local part=$1 destination=$2
	clean_path "$destination"
	if [[ -e $destination || -L $destination ]]; then
		[[ -d $destination && $(realpath -e "$destination") == "$destination" ]]
		[[ -z $(find "$destination" ! -type d ! -type f -print -quit) ]]
		sha_inventory "$destination" | cmp -s - "$part.sha256"
	else
		mkdir -p -- "$(dirname "$destination")"
		mv -nT -- "$part" "$destination"
		[[ ! -e $part ]]
	fi
}

collect() {
	local final=$1 successor=$2 baseline=$3 candidate=$4 controller=$5
	local scratch anchor digest
	clean_path "$final" && clean_path "$successor" && clean_path "$controller"
	[[ $baseline =~ ^[0-9a-f]{40}$ && $candidate =~ ^[0-9a-f]{40}$ && -x $controller ]]
	scratch=$(mktemp -d "$(dirname "$final")/.strix-receipts.XXXXXXXX")
	# Retain the staged transfer for diagnosis on failure.
	mirror_directory "$final" "$scratch" final
	mirror_directory "$successor" "$scratch" successor
	jq -e '.status=="PASS" and .complete_final and .publication_eligible and .remote_context.host=="strix"' \
		"$scratch/final/RESULT.json" >/dev/null
	jq -e --arg baseline "$baseline" '.record.baseline==$baseline' \
		"$scratch/final/SELECTION.json" >/dev/null
	digest=$(sha256sum <"$scratch/final/RESULT.json" | cut -d' ' -f1)
	jq -e --arg candidate "$candidate" --arg final "$final" --arg digest "$digest" \
		'.status=="PASS" and .candidate==$candidate and .prior==$final and .prior_result_sha256==$digest' \
		"$scratch/successor/SUCCESSOR.json" >/dev/null
	anchor=$(jq -er .capture.path "$scratch/final/GATEINPUTS.json")
	mirror_directory "$anchor" "$scratch" anchor
	digest=$(sha256sum <"$scratch/anchor/ANCHOR.json" | cut -d' ' -f1)
	jq -e --arg digest "$digest" '.capture.sha256==$digest' "$scratch/final/GATEINPUTS.json" >/dev/null
	publish_copy "$scratch/anchor" "$anchor"
	publish_copy "$scratch/final" "$final"
	publish_copy "$scratch/successor" "$successor"
	"$controller" --out "$final" --revalidate
	"$controller" --out "$successor" --revalidate
}

action=${1:-}
shift || true
case "$action" in
	rehearse) [[ $# == 5 ]]; launch "$@" ;;
	launch) [[ $# == 5 || $# == 6 ]]; launch "$@" ;;
	collect) [[ $# == 5 ]]; collect "$@" ;;
	*)
		printf '%s\n' \
			'usage: strix.sh launch CHECKOUT RUN_ROOT BASELINE SIGNED_COMMIT OUT [PRIOR_FINAL]' \
			'       strix.sh rehearse CHECKOUT RUN_ROOT BASELINE SIGNED_COMMIT OUT' \
			'       strix.sh collect FINAL SUCCESSOR BASELINE SIGNED_RESULTS CONTROLLER' >&2
		exit 2
		;;
esac
