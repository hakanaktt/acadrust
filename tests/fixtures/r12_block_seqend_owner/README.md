# AC1009 BLOCK SEQENDs with an untagged section offset

`untagged_block_seqend.dwg` is an R12 (AC1009) drawing whose SEQENDs inside
BLOCK definitions name their owner by the owner's offset in the BLOCKS
section, with no `0x40000000` section marker. Its SEQENDs in the ENTITIES
section name their owner by absolute file address, as usual.

| Section | SEQEND | Closes | Owner at | Stored owner | Form |
|---|---|---|---|---|---|
| ENTITIES | `0x76a` | POLYLINE | `0x6ed` | `0x6ed` | absolute |
| ENTITIES | `0x7d5` | INSERT + ATTRIB | `0x77a` | `0x77a` | absolute |
| BLOCKS (`FRAME`) | `0x913` | POLYLINE | `0x896` | `0x91` | BLOCKS offset, untagged |
| BLOCKS (`FRAME`) | `0x97e` | INSERT + ATTRIB | `0x923` | `0x11e` | BLOCKS offset, untagged |

The BLOCKS section starts at `0x805`. The drawing holds block `TAG` (one
ATTDEF, `ID`) and block `FRAME` (a closed 10 x 10 square POLYLINE and an
INSERT of `TAG` with `ID = B1`). Model space holds an INSERT of `FRAME`, a
closed square POLYLINE at x = 20 and an INSERT of `TAG` with `ID = M1`.

This layout comes from a real drawing written by a third-party R12 writer
(it carries a `TCW30POINT` block, which suggests TurboCAD for Windows 3.x).
All 13 SEQENDs in its BLOCKS section use the untagged form and all 17 in its
ENTITIES section are absolute. DWG TrueView 2026 opens it. That drawing is
not public, so this fixture reproduces only its SEQEND owner layout.

The file is generated from `source.dxf` by this crate's `DwgWriter`, which
stores absolute owner addresses. The generator then rewrites each
BLOCKS-section SEQEND's owner to the untagged BLOCKS offset and recomputes
that record's CRC. No other byte changes. The generator is
`write_untagged_block_seqend_fixture` in `tests/r12_block_seqend_owner.rs`,
which runs only when `ACADRUST_WRITE_BLOCK_SEQEND_FIXTURE` is set:

```
ACADRUST_WRITE_BLOCK_SEQEND_FIXTURE=1 cargo test --test r12_block_seqend_owner write_untagged
```

It writes the same bytes on every run.
