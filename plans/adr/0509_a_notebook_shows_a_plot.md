# ADR 0509: A notebook shows a plot

Status: Proposed

Base: the closing commit of ADR 0508.

## Problem

A chart drawn with `plot::svg` reaches a notebook as text. The optional
HTML form from ADR 0159 has a 16 KiB limit. A PNG can exceed even the
256 KiB worker frame once it is encoded as base64. A notebook should
show a picture at the size the author chose and keep a useful label for
text clients. Both session engines need the same behavior.

## Decision

1. The opt-in plot adapter adds `plot::show(page)?`. It reads the same
   page as `plot::png` and renders once at 2x. Its native `Picture` owns
   the PNG and the page dimensions rounded up to whole units. A binding
   can keep the picture for later cells. Its plain form is `<plot 640x400>`.
   An oversized PNG leaves just that label. Page and rendering errors
   remain errors, and each engine prints one that a `?` takes out of a
   cell in its own way, as before. A session does not read module files
   in this record.

   This changes the Rune fork in `rune/crates/rune`. A session factory
   can accept one owned tree with byte leaves and return a registered
   native type or a string error. The signature check in `function/host.rs`
   and the typed registration in `module/opaque.rs` must stay in sync.
   The unary factory shares the nominal type and duplicate name checks
   of the two-argument factory. It grants no new file admission.

2. A trusted extension may register a 2x PNG presenter by native type.
   Only the worker asks for an image, only for a top-level result, and
   only on request. The execution engine borrows the native value before
   releasing the root. No plotting dependency enters the stock worker.
3. On protocol 1 the worker advertises `bounds.image_bytes = 1048576`.
   A matching kernel may add `"images":true` to `execute`. Omission and
   `false` mean text and any existing HTML only. The existing engine
   capabilities and source identity checks stay in force. A kernel that
   sees no image bound sends the old request.
4. Only the matching `settled` reply can include `image_png`, in standard
   padded base64. Requests and ordinary replies keep the 256 KiB limit.
   A 1 MiB PNG adds at most 1,398,104 bytes. This leaves room for the
   other forms and headers under both 2 MiB limits, the Jupyter wire
   encoder and the PUB transport's outgoing allowance per peer.

   That allowance is 2 MiB of what a client has not read yet. One largest
   picture fits and two do not. A client without room is disconnected.
   It connects again, but what was sent in between is lost, also the end
   of a cell. Before this record a result had about 100 KiB at most. A
   client that reads gets every picture (Control 7).
5. The kernel checks base64, decoded length, PNG signature, RGBA8 header,
   dimensions, pixel count and the IDAT/IEND structure. It checks the
   envelope without decompressing pixels. Invalid optional data is
   omitted. A malformed or unbounded control frame remains a protocol
   error. Inline SVG would require a separate policy for active content.
6. The kernel publishes `image/png` alongside `text/plain` and any allowed
   HTML. The `image/png` entry in result metadata has `width` and `height`
   equal to half the pixel dimensions, rounded up. The notebook can use
   the extra pixels for a sharper plot without doubling its display size.
7. Not in this record: SVG in a notebook, other scales, and a picture for
   any other type.

## Controls

1. A picture can be kept, shown and shown again on both engines, with the
   same PNG bytes. A picture over the limit leaves its label, and the next
   cell works.
2. A kernel that sees no image bound sends the old request, and a worker
   without the request sends no image.
3. In a valid settlement, an image that was not asked for or whose
   envelope is malformed is dropped, and the text and the allowed HTML
   stay. A settlement with another request id is still an error, and so is
   an ordinary frame over its limit.
4. The largest image, both text forms and a 64 KiB parent header fit one
   publication.
5. A missing or mismatched native type or a duplicate factory name is
   refused, and leaves the registered items and factories as they were.
6. A Jupyter client gets the picture and its size on both engines.
7. Twenty cells sent at once, each with another picture of just under
   1 MiB, all arrive at a Jupyter client on both engines.
8. A page with a mistake gives the text that the README names, on both
   engines, and the next cell works.
