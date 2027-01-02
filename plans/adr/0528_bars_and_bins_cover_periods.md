# ADR 0528: Bars and bins cover periods of the calendar

Status: Proposed

Base: ADR 0527 at a96899a6.

## Problem

Sales by month and events by week are the charts over time that people draw
most after lines. ADR 0525 refuses both. Bars stand on names only, so a
month without sales leaves no gap, and a line or a rule at a date cannot
share the axis. Bins have one width in milliseconds, and months differ.

Polariton has no rule for this. Its bars stand on categories, and its
histogram refuses dates. It takes bins from the data, and draws each as wide
as it is. That rule and the look of its bars on categories are kept here. So
are the words of its intervals, and weeks are added, which it refuses.

## Decision

1. `bar(x, y).every(interval)` on one axis of moments gives each bar the
   period of the calendar that its moment lies in. The band of the bar goes
   from the start of the period to its end, so February is narrower than
   March.
2. In this band all is as in the band of a name: series beside each other,
   stacks, shares, `bar_width`, `category_gap`, `from`, error bars and
   values at the ends. Moments on y make the bars horizontal, with time
   going up.
3. `histogram(x).every(interval)` counts the moments of each period. Without
   it the period is the automatic step of ADR 0525 that is nearest to the
   width that a histogram of numbers would have, and a larger one while
   there are more than 100 bins. At most 1000 can be asked for. `bin_width`
   is for numbers, and `every` for moments.
4. An interval has the words of `tick_every`, and weeks, which start on
   Monday. `tick_every` still refuses weeks. Periods lie where the ticks of
   the same interval lie, on the clock of the zone.
5. `every` must be there for bars at moments. All bars of a figure have the
   same. Two rows of a series in one period are an error that names the
   second one, as two rows with one name are. So is a missing moment, and a
   period that is cut by the end of the calendar.
6. If each tick begins a period and its label names that, as `Apr` names a
   month, the label stands at the middle of the period, as names do, and has
   no line of the grid. Otherwise all ticks stay at their moments with their
   lines, as `2027` does over bars of months: the year begins there. A
   period whose middle is out of sight has no label. The value of a bar
   that the bounds cut is left out where the plot has no room for it at the
   middle of the bar, since for some bounds no chart is wide enough.
7. Up to 24 periods the axis tries a label for each before it takes a larger
   step. One bar alone has its one label.
8. A bar is at least one unit thick, as a bin of Polariton is, so that
   single days in many years are seen. Where periods are narrower than that,
   neighbors lie over each other.
9. Marks beside the bars lie at their own moments. A line by month meets the
   left edge of each bar.
10. A figure without `every` and without a histogram of moments gives the
    same bytes as before.

## Why not

- A period that is found from the data: of bars on Monday, Wednesday and
  Friday nobody can say whether they stand for a day or for two. The word is
  short, and a rule can be added later without a change to a script.
- A width in milliseconds, as matplotlib has it: months overlap or leave
  gaps.
- Rows in one period added up: a chart would show numbers that are not in
  the data, and for a mean the sum is wrong.
- Labels at the start of each bar: `Feb` would stand between two bars.
- Points of a line moved to the middle of a period: the same column would
  lie at two places.

## Limits

- Boxes, violins, waterfalls and heatmaps stand on names only.
- Counts are not divided by the length of a period, so a full February is a
  little lower than a full March.
- Automatic bins fail if the nearest step has no whole period at the end of
  the calendar. `every` then sets a smaller one.
- Periods count from 1970 or from year 0, so `2 weeks` and `5 months` cannot
  begin at a date of the script.
- A period that is not a multiple of an automatic step, such as `1 week` in
  a long chart, has labels of months at their own moments.

## Controls

1. Each fixture that was there gives the same bytes of SVG and PNG as the
   base, and so do the approved pictures.
2. Each moment lies in one period, and periods follow each other without a
   gap, over both changes of summer time and the day that Samoa left out.
3. Each value is in the one bin that holds it, and each bin is one period.
4. A bar is as wide as its month on both axes, and its label and its error
   bar stand at its middle. A label that names no bar stands at its moment.
5. One to 90 bars of a millisecond to 30 years, on widths from 200 to 900
   and on both axes, have labels that do not meet or leave the chart. The
   values of bars that the bounds cut stay inside the plot.
6. Each refusal names its field, on both engines.
