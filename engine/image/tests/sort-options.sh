#!/bin/sh
# The linked product and the checked stock runner must both execute the file.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
stock=$(realpath -- "$1") linked=$2 scratch_dir=$3
legacy_file_oracle=$(realpath -- "$4")
file=$scratch_dir/options.rn
compare_file() {
    label=$1 arg=$2
    "$legacy_file_oracle" run "$file" "$arg" >"$scratch_dir/want" 2>"$scratch_dir/legacy.err"
    cmp "$scratch_dir/lines" "$scratch_dir/want"
    for mode in off on; do
        "$stock" run --native="$mode" --debug-engine "$file" "$arg" >"$scratch_dir/got" 2>"$scratch_dir/route"
        grep -Fxq "rnx: engine=execution native-requested=$mode" "$scratch_dir/route"
        sed '/^rnx: engine=execution native-requested=/d' "$scratch_dir/route" >"$scratch_dir/check.err"
        cmp "$scratch_dir/legacy.err" "$scratch_dir/check.err"
        cmp "$scratch_dir/want" "$scratch_dir/got"
        "$linked" run --native="$mode" "$file" "$arg" >"$scratch_dir/got" 2>"$scratch_dir/actual.err"
        cmp "$scratch_dir/legacy.err" "$scratch_dir/actual.err"
        cmp "$scratch_dir/want" "$scratch_dir/got"
        parity_case "options-$label-$mode" 0 0 "$scratch_dir/got" "$scratch_dir/actual.err"
    done
}
cat >"$file" <<'RUNE'
pub fn main(args) {
    println!("before");
    let initial=polars::SortMultipleOptions::new();
    let flag=args[0]=="down";
    let descending=initial.with_order_descending(flag);
    descending.with_order_descending(false).with_order_descending(true);
    initial.with_order_descending(false);
    polars::SortMultipleOptions::new();
    println!("after");
    Ok(())
}
RUNE
printf 'before\nafter\n' >"$scratch_dir/lines"
compare_file file down
# Reading a CSV selects the checked file path even on the preceding record.
cat >"$file" <<'RUNE'
struct Local {}
impl Local { fn with_order_descending(self, flag) { flag } }
pub fn main(args) {
    let frame=polars::read_csv(args[0],[("one","i64")])?;
    println!("{}",frame.width());
    let local=Local {};
    println!("{}",local.with_order_descending(true));
    Ok(())
}
RUNE
printf 'one\n1\n' >"$scratch_dir/options.csv"
printf '1\ntrue\n' >"$scratch_dir/lines"
compare_file script-method "$scratch_dir/options.csv"
# Typed methods now execute, including their argument and receiver errors.
# A factory with the wrong arity still falls back before any effect.
for form in other flag receiver arity factory-arity; do
    case $form in
        other) body='o.with_maintain_order(true);' ;;
        flag) body='o.with_order_descending(args[0]);' ;;
        receiver) body='args[0].with_order_descending(true);' ;;
        arity) body='o.with_order_descending();' ;;
        factory-arity) body='polars::SortMultipleOptions::new(1);' ;;
    esac
    printf 'pub fn main(args){println!("before");let o=polars::SortMultipleOptions::new();%sOk(())}\n' "$body" >"$file"
    for mode in off on; do
        reference_status=0
        (cd "$scratch_dir" && "$legacy_file_oracle" run --native="$mode" options.rn invalid) >"$scratch_dir/want" 2>"$scratch_dir/legacy.err" || reference_status=$?
        case $form in other) test "$reference_status" = 0;; *) test "$reference_status" = 1;; esac
        test "$(grep -Fxc before "$scratch_dir/want")" = 1
        code=0
        (cd "$scratch_dir" && "$stock" run --native="$mode" --debug-engine options.rn invalid) >"$scratch_dir/got" 2>"$scratch_dir/route" || code=$?
        test "$code" = "$reference_status"
        route="engine=execution native-requested=$mode"
        if [ "$form" = factory-arity ]; then route='engine=legacy refusal=Arity'; fi
        test "$(grep -c '^rnx: engine=' "$scratch_dir/route")" = 1
        grep -Fxq "rnx: $route" "$scratch_dir/route"
        sed '/^rnx: engine=/d' "$scratch_dir/route" >"$scratch_dir/actual.err"
        cmp "$scratch_dir/want" "$scratch_dir/got"
        cmp "$scratch_dir/legacy.err" "$scratch_dir/actual.err"
        parity_case "options-$form-$mode" "$reference_status" "$code" "$scratch_dir/got" "$scratch_dir/actual.err"
    done
done
"$stock" --no-splash --color=never repl --engine=execution >"$scratch_dir/session.out" 2>"$scratch_dir/session.err" <<'RUNE'
println!("options-start");let o=polars::SortMultipleOptions::new();o.with_order_descending(true);42
println!("continued {}",42)
:quit
RUNE
grep -Fq 'refused:' "$scratch_dir/session.err"
grep -Fq 'continued 42' "$scratch_dir/session.out"
if grep -Fq options-start "$scratch_dir/session.out"; then exit 1; fi
parity_case options-session-refusal
