# One signal, two plotting libraries

Run from this directory with the rnx-plot binary from this checkout on PATH.
The Python examples are in `examples/csv` of the rnx-utils repository. They
need NumPy and Matplotlib. Set `UTILS` to a checkout of it. Both programs
read the same 1,001 headerless samples and write signal.svg and signal.png.
Run in separate directories or move the first pair before running the
second.

```sh
rnx-plot run chart.rn
MPLBACKEND=Agg python3 "$UTILS/examples/csv/chart.py"
```

The Rune example passes two column names to `std::csv::numbers` so the
first sample stays in the plot. For a file with a header, pass `[]`.
Each program sets the canvas size, title, axis labels, limits, tick spacing,
color and line width. Each library handles its own layout and typography.

The `reuse` pair keeps the chart definition in a function. These counts
include the imports, input, chart and both exports. They exclude whitespace,
including spaces inside strings. The examples have no comments.

| Form | Rune | Python |
| --- | ---: | ---: |
| Single script | 415 | 420 |
| Reusable chart function and caller | 454 | 455 |

To reproduce the counts, run the following from this directory.

```sh
for file in chart.rn reuse.rn "$UTILS"/examples/csv/*.py; do
    printf '%s ' "$file"
    LC_ALL=C tr -d '[:space:]' < "$file" | wc -c
done
```
