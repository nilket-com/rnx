# Host admission runs inside the service that will build the final.
final_host_identity() {
	local host model microcode unit cpus ended_cpu edac=absent frequency=
	read -r host </proc/sys/kernel/hostname
	case "$host" in
		nano|strix) ;;
		*) echo "unknown publication host $host" >&2; return 1 ;;
	esac
	model=$(awk -F ': *' '/^model name/{print $2; exit}' /proc/cpuinfo)
	microcode=$(awk -F ': *' '/^microcode/{print $2; exit}' /proc/cpuinfo)
	unit=$(sed -n 's/^0:://p' /proc/self/cgroup)
	if [[ $unit == /*.service/controller && ${1:-} == "${unit%/controller}" ]]; then
		unit=${unit%/controller}
	fi
	[[ $unit == /*.service ]]
	cpus=$(awk '/^Cpus_allowed_list:/{print $2}' /proc/self/status)
	if [[ $host == strix ]]; then
		ended_cpu=$(cat "/sys/fs/cgroup$unit/cpuset.cpus.effective")
		[[ $cpus == 0-7,10-31 && $ended_cpu == "$cpus" ]] || {
			echo "strix service must enforce CPU set 0-7,10-31" >&2
			return 1
		}
		read -r frequency </sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq
		[[ $frequency =~ ^[1-9][0-9]*$ && $frequency -le 5700000 ]] || {
			echo "strix service is missing the qualified frequency cap" >&2
			return 1
		}
	fi
	for controller in /sys/devices/system/edac/mc/mc[0-9]*; do
		if [[ -d $controller ]]; then edac=present; break; fi
	done
	jq -n --arg host "$host" --arg model "$model" --arg microcode "$microcode" \
		--arg unit "$unit" --arg cpus "$cpus" --arg cap "$frequency" --arg edac "$edac" \
		'{host:$host,cpu_model:$model,microcode:$microcode,unit:$unit,cpus:$cpus,
		  frequency_cap_khz:($cap|if length==0 then null else tonumber end),edac:$edac}'
}

final_host_start() {
	local identity boot entry
	identity=$(final_host_identity) || return 1
	boot=$(tr -d '-' </proc/sys/kernel/random/boot_id)
	entry=null
	if [[ $(jq -r .host <<<"$identity") == strix ]]; then
		entry=$(/usr/bin/journalctl --dmesg --boot="$boot" --lines=1 --output=json --no-pager) || return 1
		entry=$(jq -esc --arg boot "$boot" '
			select(length==1)|.[0]|select(._BOOT_ID==$boot and ._TRANSPORT=="kernel")|.__CURSOR|strings
		' <<<"$entry") || { echo 'strix service cannot read the current boot kernel journal' >&2; return 1; }
	fi
	jq --arg boot "$boot" --argjson start "$entry" '. + {boot:$boot,kernel_cursor:$start}' <<<"$identity"
}

final_host_finish() {
	local start=$1 identity boot cursor events=null
	identity=$(final_host_identity "$(jq -er .unit "$start")") || return 1
	boot=$(tr -d '-' </proc/sys/kernel/random/boot_id)
	jq -e --arg boot "$boot" --argjson identity "$identity" '
		.boot==$boot and (del(.boot,.kernel_cursor,.tools_sha256)==$identity)
	' "$start" >/dev/null || { echo 'final host profile changed' >&2; return 1; }
	cursor=$(jq -r .kernel_cursor "$start")
	if [[ $cursor != null ]]; then
		events=$(/usr/bin/journalctl --dmesg --boot="$boot" --cursor="$cursor" --output=json --no-pager | \
			final_host_events "$cursor") || return 1
	fi
	jq --argjson events "$events" '. + {kernel_events:$events,status:"PASS"}' "$start" |
		jq 'if .kernel_events==null or (.kernel_events.errors|length)==0 then . else .status="FAIL" end'
}

final_host_events() {
	jq -esc --arg cursor "$1" '
		select(length>0 and .[0].__CURSOR==$cursor) |
		{scanned:(length-1),
		 errors:[.[1:][]|select((.MESSAGE|strings) |
		   test("machine[ -]check|hardware error|cpu[^:]*fault|mce:.*error|edac.*error";"i")) |
		   {cursor:.__CURSOR, message:.MESSAGE}]}
	'
}
