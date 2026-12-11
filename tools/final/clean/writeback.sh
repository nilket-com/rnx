# Strix complete-final admission and host tmpfs Cargo backing, before bootstrap.
read -r writeback_cap writeback_threshold writeback_shmem < <(
	jq -er '[.reservation_bytes,.threshold_bytes,.sampled_slice_shmem_limit_bytes] | @tsv' \
		"$(dirname -- "${BASH_SOURCE[0]}")/../writeback-budget.json"
)

writeback_admit() {
	local available=$1 reserve=$writeback_cap threshold=$writeback_threshold
	if ((available < threshold)); then
		printf 'writeback admission refused: available=%s reservation=%s threshold=%s bytes\n' "$available" "$reserve" "$threshold" >&2
		return 1
	fi
}

writeback_space() {
	local free=$1 required=$2 linger=$3
	[[ $linger == yes ]] || { echo 'writeback admission requires Linger=yes' >&2; return 1; }
	((free >= required)) || {
		printf 'writeback tmpfs space refused: free=%s required=%s bytes\n' "$free" "$required" >&2
		return 1
	}
}

writeback_start() {
	local group parent slice service dir available current
	group=$(sed -n 's/^0:://p' /proc/self/cgroup)
	parent=${group%/*}
	slice=${parent##*/}
	service=${group##*/}
	[[ $slice == "${1:?missing launcher writeback slice}" && $slice =~ ^rnxwriteback[0-9a-f]{32}\.slice$ && $service == *.service ]] || {
		echo 'strix complete final requires its dedicated writeback slice' >&2; return 1
	}
	dir=/sys/fs/cgroup$parent
	[[ $(cat "$dir/memory.max") == max && $(cat "$dir/memory.high") == max ]]
	[[ $(awk '/^Cpus_allowed_list:/{print $2}' /proc/self/status) == 0-7,10-31 ]]
	local runtime=${XDG_RUNTIME_DIR:?}/${slice%.slice}
	[[ ${RUNTIME_DIRECTORY:?} == "$runtime" && $(stat -c %u:%a "$runtime") == "$(id -u):700" ]]
	# Serialize the capacity reservation across all complete finals of this user.
	# final.sh uses descriptors 8 and 9 for its bootstrap target.
	exec 6>>"$XDG_RUNTIME_DIR/rnx-final-writeback.lock"
	flock -nx 6 || { echo 'another final owns the writeback reservation' >&2; return 1; }
	local backing_root linger free
	backing_root=$(writeback_root)
	[[ $(findmnt -n -M "$backing_root" -o FSTYPE) == tmpfs ]]
	case ,$(findmnt -n -M "$backing_root" -o OPTIONS), in *,noexec,*) echo 'writeback tmpfs requires exec' >&2; return 1 ;; esac
	free=$(df -B1 --output=avail "$backing_root" | tail -1)
	linger=$(loginctl show-user "$(id -u)" -p Linger --value)
	writeback_space "$free" "$writeback_shmem" "$linger"
	# Record the pre-cap observation before claiming
	# build space. The controller verifies these inputs with final_jobs().
	local observation workers
	observation=$(PYTHONPATH=rune/tools/xtask/supplemental python3 -B -c 'import json,memory_resources; print(json.dumps(memory_resources.observe()))')
	available=$(jq '[.mem_available_bytes, (.groups[].limits[] | select(. != null) | .raw_headroom_bytes)] | min' <<<"$observation")
	writeback_admit "$available"
	workers=$(jq '([.mem_available_bytes,.ancestor_headroom_bytes]|min) as $limit |
		([2147483648,($limit*0.2|floor)]|max) as $reserve |
		[(.cpu_ids|length),(($limit-$reserve)/2952790016|floor)]|min' <<<"$observation")
	[[ $workers == 30 ]] || { echo "writeback pool refused: workers=$workers available=$available reservation=$writeback_cap threshold=$writeback_threshold" >&2; return 1; }
	busctl --user call org.freedesktop.systemd1 /org/freedesktop/systemd1 org.freedesktop.systemd1.Manager SetUnitProperties \
		'sba(sv)' "$slice" true 2 MemoryMax t "$writeback_cap" MemorySwapMax t 0 >/dev/null
	[[ $(cat "$dir/memory.max") == $writeback_cap && $(cat "$dir/memory.swap.max") == 0 ]]
	current=$(cat "$dir/memory.current")
	((current < (2 << 30))) || { echo "writeback slice already charged: current=$current reservation=$writeback_cap threshold=$writeback_threshold available=$available" >&2; return 1; }
	printf '%s\n' "$observation" >"$runtime/admission.json"
	writeback_claim "$area" "$backing_root" "${slice%.slice}"
	cp -- /usr/bin/true "$RNX_FINAL_WRITEBACK/exec-probe"
	"$RNX_FINAL_WRITEBACK/exec-probe"
	rm -- "$RNX_FINAL_WRITEBACK/exec-probe"
	jq -n --arg path "$RNX_FINAL_WRITEBACK" --arg linger "$linger" --argjson free "$free" --argjson shmem "$writeback_shmem" \
		'{path:$path,linger:$linger,cleanup:"owner journal release and recovery",available_bytes:$free,cooperating_final_reservation_bytes:$shmem,sampled_slice_shmem_limit_bytes:$shmem}' >"$runtime/WRITEBACK-ADMISSION.json"
}
