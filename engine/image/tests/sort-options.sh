#!/bin/sh
# The linked product and the checked stock runner must both execute the file.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
. "$here/parity-case.sh"
stock=$(realpath -- "$1") linked=$2 tmp=$3
legacy_file_oracle=$(realpath -- "$4")
file=$tmp/options.rn
compare_file() {
    label=$1 arg=$2
    "$legacy_file_oracle" run "$file" "$arg" >"$tmp/want" 2>"$tmp/legacy.err"
    cmp "$tmp/lines" "$tmp/want"
    for mode in off on; do
        "$stock" run --native="$mode" --debug-engine "$file" "$arg" >"$tmp/got" 2>"$tmp/route"
        grep -Fxq "rnx: engine=execution native-requested=$mode" "$tmp/route"
        sed '/^rnx: engine=execution native-requested=/d' "$tmp/route" >"$tmp/check.err"
        cmp "$tmp/legacy.err" "$tmp/check.err"
        cmp "$tmp/want" "$tmp/got"
        "$linked" run --native="$mode" "$file" "$arg" >"$tmp/got" 2>"$tmp/actual.err"
        cmp "$tmp/legacy.err" "$tmp/actual.err"
        cmp "$tmp/want" "$tmp/got"
        parity_case "options-$label-$mode" 0 0 "$tmp/got" "$tmp/actual.err"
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
printf 'before\nafter\n' >"$tmp/lines"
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
printf 'one\n1\n' >"$tmp/options.csv"
printf '1\ntrue\n' >"$tmp/lines"
compare_file script-method "$tmp/options.csv"
# Run the same input through normal fallback and directly through stock. A
# pre-call effect on a runnable fallback is emitted exactly once.
for form in other flag receiver arity factory-arity; do
    case $form in
        other) body='o.with_maintain_order(true);' ;;
        flag) body='o.with_order_descending(args[0]);' ;;
        receiver) body='args[0].with_order_descending(true);' ;;
        arity) body='o.with_order_descending();' ;;
        factory-arity) body='polars::SortMultipleOptions::new(1);' ;;
    esac
    printf 'pub fn main(args){println!("before");let o=polars::SortMultipleOptions::new();%sOk(())}\n' "$body" >"$file"
    old=0
    (cd "$tmp" && "$legacy_file_oracle" run options.rn invalid) >"$tmp/want" 2>"$tmp/legacy.err" || old=$?
    case $form in other) test "$old" = 0 && grep -Fxq before "$tmp/want";; *) test "$old" = 1;; esac
    for mode in off on; do
        code=0
        (cd "$tmp" && "$stock" run --native="$mode" --debug-engine options.rn invalid) >"$tmp/got" 2>"$tmp/route" || code=$?
        test "$code" = "$old"
        grep -q '^rnx: engine=legacy refusal=' "$tmp/route"
        sed '/^rnx: engine=legacy /d' "$tmp/route" >"$tmp/actual.err"
        cmp "$tmp/want" "$tmp/got"
        cmp "$tmp/legacy.err" "$tmp/actual.err"
        parity_case "options-$form-$mode" "$old" "$code" "$tmp/got" "$tmp/actual.err"
    done
done
"$stock" --no-splash --color=never repl --engine=execution >"$tmp/session.out" 2>"$tmp/session.err" <<'RUNE'
println!("options-start");let o=polars::SortMultipleOptions::new();o.with_order_descending(true);42
println!("continued {}",42)
:quit
RUNE
grep -Fq 'refused:' "$tmp/session.err"
grep -Fq 'continued 42' "$tmp/session.out"
if grep -Fq options-start "$tmp/session.out"; then exit 1; fi
parity_case options-session-refusal
