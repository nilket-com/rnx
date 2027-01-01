# ADR 0525: An axis can show moments

Status: Proposed

Base: ADR 0524 at a4b4f8b2.

## Problem

A moment in rnx is a number of milliseconds since 1970. On an axis of
`plot::chart` such a number has ticks at round numbers, such as
1,798,000,000,000, and labels that nobody can read. Dates as names have a
place each, whatever the time between them, and from about ten on they do
not fit. One moment alone gets a range of almost three years on both sides.

Eleven charts over time that people draw were compared. They go from
milliseconds to 145 years. Nine of them need only an axis.

Polariton has `tick_every("3 months")` and no automatic calendar steps:
without it an axis has 8 equal parts with a full timestamp at each. These do
not fit our charts, where labels that do not fit are an error.

## Decision

1. `x_axis().time()` and `y_axis().time()` make the numbers of an axis
   moments, in the unit of `time::`. Marks, bounds, rules, shapes, starts of
   bars and error bars give the same numbers as before, and lie where they
   would on an axis of numbers.
2. `.zone(name)` takes the names of `time::format`. It decides where ticks
   lie and what labels say. Without it the zone is UTC.
3. `.tick_every(interval)` has the words of Polariton: one amount and one of
   ms, seconds, minutes, hours, days, months and years. Months and years
   start on their first day and count from year 0, smaller steps from 1970.
   Weeks are refused, as there. `tick_step` is refused on this axis, and
   `tick_every` and `zone` on every other.
4. Steps count on the clock of the zone. This departs from Polariton, where
   a day is 24 hours from midnight of UTC and so starts at 01:00 or 02:00 in
   Paris. In UTC both are the same. A clock time that comes twice has two
   ticks, and one that never comes has none. A day without midnight starts
   at its first moment.
5. Without `tick_every` the step is the largest of this list that goes four
   times into the range, and then a larger one until the labels fit:
   1, 2 and 5 times 1, 10 and 100 ms; 1, 2, 5, 10, 15 and 30 seconds and
   minutes; 1, 2, 3, 6 and 12 hours; 1 and 2 days; 1 and 2 weeks from a
   Monday; 1, 3 and 6 months; 1, 2 and 5 times a power of ten of years. If
   the next step has less than two ticks, some ticks are left out instead.
6. Below a plot a label has two lines. The first is what differs from tick
   to tick. The second is what they share, the date or the year, at the
   first tick and where it changes. The first tick has none if a change
   follows too soon. Beside an upright axis it stands before the label in
   the same line.
7. One moment alone has a day on both sides, and an axis without values
   shows the first day of 1970. Other ranges have the room of an axis of
   numbers. A range is not widened to a tick.
8. A number that is no moment of the years -9999 to 9999 is an error that
   names its cell. So is a column of texts, with a hint at `time::parse`.
9. What counts or starts at zero is refused on an axis of moments: counts
   and bins of a histogram, areas, stacks, waterfalls and bars without
   `from`. So is the number at the end of a bar.
10. The calendar is Jiff in the version of rnx, which the adapter's lock
    file has already. The core gets a zone and reads no file. The adapter
    finds a zone by its name.
11. A figure without such an axis gives the same bytes as before.

## Why not

- Steps of 1 day, 7 days and 1 month alone: ten days in a small chart then
  have two ticks. The picture decided for 2 days and 2 weeks.
- The whole date in each label: a chart of 380 units has room for four.
- The shared part at the end of the axis, as matplotlib has it: a chart over
  New Year has two years.
- Texts as moments in columns: a text on an axis is a name today, and a date
  without an offset needs a rule for its zone.
- Arithmetic of dates in the core, with the zone from the adapter as a
  function: more code for the same library.

## Limits

- Histograms and bars that stand at moments need a width that is a period
  of the calendar, since months differ. That is a record of its own.
- There is no pattern for labels, no minor tick, no axis without nights or
  weekends, and no language but English.
- The room for the second line is kept if the step could be below a year. It
  stays empty where a narrow chart of some years then shows years only.
- A picture with the zone `local` depends on the machine, and one with a
  named zone on the zone data of the system.

## Controls

1. Each fixture that was there gives the same bytes of SVG and PNG as the
   base, and so do the approved pictures.
2. Ticks at both changes of summer time, in a zone that changes by half an
   hour, on a day without midnight, over a day that a zone left out, and at
   both ends of the calendar.
3. Ranges from 3 milliseconds to centuries on widths from 180 to 900 have at
   least two ticks, and no label meets another or leaves the chart.
4. Marks lie where they do on an axis of numbers.
5. A label is what `time::format` writes for the same moment and zone.
6. Each refusal names its field, on both engines.
