# Read-only checks of the exact tools for this publication checkout.
final_tool_hash() {
	local expected=$1 path=$2 actual
	[[ -f $path ]] || { echo "missing final tool input $path" >&2; return 1; }
	actual=$(sha256sum -- "$path") || return 1
	[[ ${actual%% *} == "$expected" ]] || { echo "final tool digest differs: $path" >&2; return 1; }
}

final_verify_runtime() {
	local policy=$1 rows line expected path actual
	rows=$(jq -er '.installed_setup.outer_reference.host_inputs.libraries // {} |
		to_entries | map([.value, .key] | @tsv) | join("\n")' "$policy") || return 1
	while IFS=$'\t' read -r expected path; do
		[[ -n $expected ]] || continue
		actual=$(sha256sum -- "$path") || return 1
		if [[ ${actual%% *} != "$expected" ]]; then
			printf 'host runtime digest differs: %s (expected %s, found %s)\n' "$path" "$expected" "${actual%% *}" >&2
			return 1
		fi
	done <<<"$rows"
}

final_seed_loader_cache() {
	local expected=$1 seed=$2 fallback=$3 destination=$4
	if [[ -e $seed || -L $seed ]]; then
		final_tool_hash "$expected" "$seed" || {
			printf 'invalid loader-cache seed %s; expected SHA-256 %s\n' "$seed" "$expected" >&2
			return 1
		}
	else
		final_tool_hash "$expected" "$fallback" || {
			printf 'missing loader-cache seed %s; expected SHA-256 %s; host fallback %s could not be verified\n' \
				"$seed" "$expected" "$fallback" >&2
			return 1
		}
		seed=$fallback
	fi
	cp -- "$seed" "$destination" || return 1
	final_tool_hash "$expected" "$destination"
}

final_signers_config() {
	local config=$1 signers
	if [[ ! -f $config || ! -r $config ]]; then
		printf 'GIT_CONFIG_GLOBAL must name a readable Git config: %s\n' "$config" >&2
		return 1
	fi
	if ! signers=$(git config --file "$config" --includes --get gpg.ssh.allowedSignersFile) ||
		[[ $signers != /* || ! -f $signers || ! -r $signers ]]; then
		printf 'GIT_CONFIG_GLOBAL %s must name an existing absolute gpg.ssh.allowedSignersFile (found %s)\n' \
			"$config" "${signers:-none}" >&2
		return 1
	fi
	realpath -e -- "$config"
}

final_verify_jupyter_entry_points() {
	local python=$1 bin root entry resolved marker interpreter
	bin=$(dirname -- "$python") || return 1
	root=$(realpath -e -- "$bin/..") || return 1
	for entry in "$python" "$bin/jupyter" "$bin/jupyter-kernelspec"; do
		[[ -f $entry && -x $entry ]] || { printf 'missing Jupyter entry point: %s\n' "$entry" >&2; return 1; }
	done
	for entry in "$bin"/*; do
		[[ -L $entry || ( -f $entry && -x $entry ) ]] || continue
		if ! resolved=$(realpath -e -- "$entry") || [[ $resolved != "$root/"* || ! -f $resolved || ! -x $resolved ]]; then
			printf 'Jupyter entry point must resolve inside %s: %s\n' "$root" "$entry" >&2
			return 1
		fi
		{
			IFS= read -rn 2 marker || true
			if [[ $marker == '#!' ]]; then
				IFS=$' \t' read -r interpreter _ || true
				if [[ $interpreter != /* ]] || ! resolved=$(realpath -e -- "$interpreter") ||
					[[ $resolved != "$root/"* || ! -f $resolved || ! -x $resolved ]]; then
					printf 'Jupyter entry point %s has an invalid interpreter %s (expected an executable inside %s)\n' \
						"$entry" "${interpreter:-none}" "$root" >&2
					return 1
				fi
			fi
		} <"$entry"
	done
}

final_verify_jupyter() {
	local manifest=$1 python=$2 actual
	final_tool_hash "$(jq -er .jupyter.sha256 "$manifest")" "$python" || return 1
	final_verify_jupyter_entry_points "$python" || return 1
	actual=$("$python" -IB -c '
import importlib.metadata, json, os, sys
from pathlib import Path

bin_dir = Path(sys.executable).parent
root = bin_dir.parent.resolve()
if not Path(sys.base_prefix).resolve().is_relative_to(root) or any(
    not Path(path).resolve().is_relative_to(root) for path in sys.path
):
    sys.exit(f"Jupyter Python runtime escapes {root}")
for entry in importlib.metadata.entry_points(group="console_scripts"):
    script = bin_dir / entry.name
    if not script.is_file() or not os.access(script, os.X_OK):
        sys.exit(f"missing Jupyter entry point: {script}")
import jupyter_client, zmq, tornado
print(json.dumps({"python": sys.version.split()[0],
                  "packages": sorted((x.metadata["Name"].lower(), x.version)
                                     for x in importlib.metadata.distributions())}))
	') || return 1
	jq -e --argjson probe "$actual" '.jupyter|del(.sha256)==$probe' "$manifest" >/dev/null || {
		echo 'Jupyter client environment differs' >&2; return 1;
	}
	# The stage prepends the client bin directory to the final PATH.
	PATH="$(dirname -- "$python"):$PATH" PYTHONDONTWRITEBYTECODE=1 \
		/usr/bin/bwrap --die-with-parent --ro-bind / / --proc /proc --dev /dev -- jupyter --version >/dev/null || {
			printf 'Jupyter entry point failed under the final PATH: %s\n' "$python" >&2
			return 1
		}
}

final_verify_tools() {
	local baseline=$1 root=$2 seed=$3 manifest pin row hash file actual compiler sysroot revision
	manifest="$root/tools/final/host-tools.json"
	for row in $(jq -rc '.native|to_entries[]|[.value,.key]|join("|")' "$manifest"); do
		hash=${row%%|*}; file=${row#*|}
		if [[ $file == /usr/bin/* ]]; then
			actual=$(command -v "${file##*/}") || return 1
			[[ $actual -ef $file ]] || { echo "native tool is shadowed: $file" >&2; return 1; }
			if [[ -e /usr/local/bin/${file##*/} && ! /usr/local/bin/${file##*/} -ef $file ]]; then
				echo "measurement PATH shadows $file" >&2
				return 1
			fi
		fi
		final_tool_hash "$hash" "$file" || return 1
	done
	local -a channels
	pin=$(sh tools/rust-toolchain.sh rust-toolchain.toml) || return 1
	channels=("$pin")
	for revision in "$baseline" "$(cat tools/final/clippy-base)" "$(jq -er .anchor tools/column/fixed_route_policy.json)"; do
		pin=$(git show "$revision:rust-toolchain.toml" | sh tools/rust-toolchain.sh) || return 1
		channels+=("$pin")
	done
	pin=$(jq -er '.runner|select(startswith("+nightly-"))|ltrimstr("+")' tools/final/lint-package-no-std.json) || return 1
	channels+=("$pin")
	pin=$(sed -n 's/^pub const NIGHTLY: .* = "\(nightly-[0-9-]*\)";$/\1/p' tools/final/src/stage.rs)
	[[ $pin =~ ^nightly-[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || return 1
	channels+=("$pin")
	declare -A checked=()
	for pin in "${channels[@]}"; do
		[[ ! -v 'checked[$pin]' ]] || continue
		checked[$pin]=1
		compiler=$(RUSTUP_AUTO_INSTALL=0 rustup which --toolchain "$pin" rustc) || return 1
		sysroot=${compiler%/bin/rustc}
		jq -e --arg pin "$pin" '.rust[$pin] | type=="object" and length>0' "$manifest" >/dev/null || {
			echo "unpinned Rust toolchain: $pin" >&2; return 1;
		}
		for row in $(jq -rc --arg pin "$pin" '.rust[$pin]|to_entries[]|[.value,.key]|join("|")' "$manifest"); do
			final_tool_hash "${row%%|*}" "$sysroot/${row#*|}" || return 1
		done
	done
	[[ -n ${RNX_VALGRIND_ROOT:-} && -n ${RNX_JUPYTER_PYTHON:-} ]] || {
		echo 'set RNX_VALGRIND_ROOT and RNX_JUPYTER_PYTHON for the complete final' >&2
		return 1
	}
	for row in $(jq -rc '.valgrind|to_entries[]|[.value,.key]|join("|")' "$manifest"); do
		final_tool_hash "${row%%|*}" "$RNX_VALGRIND_ROOT/${row#*|}" || return 1
	done
	pin=$(jq -er .installed_setup.outer_reference.host_inputs.loader_cache_sha256 tools/column/fixed_route_policy.json) || return 1
	final_tool_hash "$pin" "$seed" || return 1
	final_verify_jupyter "$manifest" "$RNX_JUPYTER_PYTHON" || return 1
	/usr/bin/bwrap --unshare-pid --die-with-parent --ro-bind / / --proc /proc -- /usr/bin/true || return 1
}
