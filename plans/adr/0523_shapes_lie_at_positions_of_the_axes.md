# ADR 0523: Shapes lie at positions of the axes

Status: Proposed

Base: ADR 0522 at 271bf9e1.

## Problem

`plot::chart` has a closed list of about 20 marks. `plot::page` draws any
shape, but at positions of the page, and a script does not know where the
plot of a chart lies on it. So a note at a point, a band behind a line or a
plot type that is not in the list needs a change of the adapter.

Twelve pictures of the kind that matplotlib shows in its gallery were
compared. Shapes at positions of the data give three of them, and four in
part. The other five need other axes and not shapes: see Limits.

## Decision

1. A figure can have four more parts: `path`, `polygon`, `text` and
   `points`. They hold vectors of positions and no names of columns. One
   part draws many shapes, since a figure has at most 32 parts.
2. A position is a number of the axis, a name with a shift in its band from
   -0.5 to 0.5, or a part of the plot from 0 to 1. Widths, sizes and the
   shift of a text are in page units.
3. Shapes are painted where they stand in the figure: under the marks after
   them, over those before them, and always over the grid and under the
   axis line, the rules and the names of points.
4. A figure can have shapes and no mark. Then the first position decides
   whether an axis has numbers or names.
5. Numbers widen an axis without bounds, after all marks and before the
   rules. A part of the plot does not. An axis with names of marks takes no
   other name from a shape.
6. A missing position ends a piece of a path or a polygon and leaves out a
   text or a point.
7. The plot clips paths, polygons and points. A text is never cut: it is
   left out if its position is outside of the plot, and it is an error if
   it would leave the chart.
8. A path can be dashed and can end in a head. A text that is shifted can
   have an arrow to its position. Heads and dashes are in page units, so
   the core draws them and not a script.
9. A color is one for the part or one for each piece, text or point.
   Neighbors of one color are one path in the output.
10. Marks without axes refuse shapes: pie, funnel, dial, radar and parallel
    columns. The heatmap, the hexbin and points with colors allow them,
    although they must be the only mark.
11. Shapes spend the budgets that the page has for cells, strings, shapes
    and text. An error names the element, such as `figure[2].x[17]`.
12. `chart.rn` has a word for each part, and `segments`, `rects`, `x_span`
    and `y_span` as lines over them, in which one place among vectors
    stands for all rows. `facets` repeats shapes in each chart.
13. A figure without shapes gives the same bytes as before.
14. The adapter registers no native function more than before.

The README of the adapter no longer asks for a copied `chart.rn` in a
notebook, and the install command of `README.md` names 8ef73cb5.

## Why not

- The items of `plot::page` with positions of the data: one object for each
  shape costs a script much for 400 arrows, and the `width` of a rectangle
  would have two meanings.
- A function that gives a script the place of the plot: it is known only
  after the labels are measured, and the script would then draw twice.
- One mark for each missing plot type: the list would stay closed.

## Limits

- No time axis, second y axis, polar axis, equal scales or heatmap over
  numbers. These are the larger gap to matplotlib and are later records.
- The legend does not name shapes. There are no holes in polygons, no
  curves and no images.
- A line on a logarithmic axis is straight on the page between two
  positions.
- A plot type in Rune runs within the work limit of a script. The
  implementation plan has the cost.

## Controls

1. Each fixture that was there gives the same bytes of SVG and PNG as the
   base.
2. Contour lines, a vector field and events in rows are three files in Rune
   without a change of the core for one of them.
3. Positions, order, ranges, clipping, heads and dashes have the numbers of
   Decisions 2 to 9.
4. Each refusal names its field, on both engines.
