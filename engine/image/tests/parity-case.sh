# A machine-readable line after a successful comparison. If a case compares
# commands, record both expected statuses and the matched stream digests.
parity_case() {
	if [ "$#" -eq 1 ]; then
		printf 'PARITY\t%s\n' "$1"
	else
		sum_out=$(sha256sum <"$4")
		sum_err=$(sha256sum <"$5")
		printf 'PARITY\t%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "${sum_out%% *}" "${sum_err%% *}"
	fi
}

# Both status checks are standalone commands in a set -e script.
compare_host_error() {
	test "$2" -eq 1
	test "$3" -eq 3
	test -s "$4/err"
	cmp "$4/want" "$4/got"
	cmp "$4/stock-error" "$4/err"
	parity_case "$1" "$2" "$3" "$4/got" "$4/err"
}
