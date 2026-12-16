# Sourced by the two pre-sign export tests. Resolve the controller from
# the test checkout, outside the tree produced by the archive.
controller=${RNX_EXPORT_CONTROLLER:-}
controller_hash=${RNX_EXPORT_CONTROLLER_SHA256:-}
checked_export() {
	local repository=$1 oid=$2 dest=$3 source_dir=$4 cache=$5 temporary=$6
	if [[ -z "$controller" ]]; then
		local checkout
		checkout=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd -P)
		(cd "$checkout" && cargo "+$channel" build --locked --offline -p rnx-final --bin rnx-final \
			--target-dir "$out/controller") >"$out/controller.log" 2>&1 || return 1
		controller="$out/controller/debug/rnx-final"
		controller_hash=$(sha256sum <"$controller" | cut -d' ' -f1)
	fi
	[[ "$controller" = /* && "$controller_hash" = "$(sha256sum <"$controller" | cut -d' ' -f1)" ]] || return 1
	TMPDIR="$temporary" "$controller" export stage "$repository" "$oid" "$dest/export" \
		"$source_dir" "$cache" "$dest/source.tar" >"$dest/build.log" 2>&1 || return 1
	cmp "$cache/release/rnx" "$dest/export/installed"
}
