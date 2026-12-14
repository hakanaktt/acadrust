# D010 curb-return-groups — round runlog

Branch: `d010/curb-return-groups` @ aee120e7, pushed to origin (schoeller/cadcodec).
Base = upstream tip d7c71f50 (verified unchanged; no rebase needed).
Bridge ban PERMANENT this session (C3D 2027 crashed 4x; host frozen, then user
reboot): **live legs pending the host-integrity verdict (post-Windows-restart)**.
/tmp wiped repeatedly (Dec 11, Dec 14 restarts); work recreated from the pushed
commit. Corpus re-copied (161 dwgs, md5-verified earlier rounds, chmod -w).

## The fix (aee120e7)

None-type wall root cause, bit level: the superelevation block's element-id
list (`BL m, m x BD`) accompanies curves > 0 only; lanes-only blocks
(curves = 0) are followed by the type directly. The reader always read the
list count, so on app records it consumed the TYPE CODE as m and burned
m x BD bits: `alignment_type()` was None on nearly every alignment of the
161-drawing corpus — 0 curb returns classifiable pre-fix.

- `typed_at` + `superelevation` (now returns `Option<i32>` curve count) in
  src/classes/civil/alignment.rs; the writer's `BL 0` empty list still decodes.
- Two `superelevation` pins updated to Some(1)/Some(0); regression test
  `reads_the_type_after_a_lanes_only_block_and_after_the_writers_empty_list`.
- Census gate: decode counts only went UP (0 -> 26 CRs; no previously-decoded
  type regressed — pre-fix corpus read only None + one Some(Centerline):
  Align-Superelevation-1.dwg 0x50f5, curves=4, m-list present, code=1, the
  record that fixed sel=1+curves>0 semantics).

## Phase 3 — the census (161 files, post-fix)

Decode census: 26 curb-return records in 6 files, every one classified.
AECC_INTERSECTION: layout decodes ok in 5 files; Profile-5F's 0x6ebb is
layout=NONE (intersection with no layout block — degenerate/empty form).

### Census table (per group)

| file | handle | chain form | rebuild verdict |
|---|---|---|---|
| Align-5 | 0xc589 NE | line5+Arc7.5+line10+Pts(2v)+line5 | refused: middle group has no typed form |
| Align-5 | 0xc595 SE | line5+Pts+line10+Arc7.5+line5 | refused: no typed form |
| Align-5 | 0xc5a1 SW | line5+Arc7.5+line10+Pts+line5 | refused: no typed form |
| Align-5 | 0xc5ad NW | line5+Pts+line10+Arc7.5+line5 | refused: no typed form |
| Int-Create-3 | 0x4f03 NE | Arc10+line+Pts+line(0.05) (6 els) | refused: last element is not a line |
| Int-Create-3 | 0x4f0f SE | line5+Pts+line10+Arc10+line5 | refused: no typed form |
| Int-Create-3 | 0x4f1b SW | line5+Arc10+line10+Pts+line5 | refused: no typed form |
| Int-Create-3 | 0x4f27 NW | Pts+line10+Arc10 (first is Pts) | refused: first element is not a line |
| Int-Edit-Corridor | 0x4dd3 NE | Arc10+line+Pts+line(0.05) | refused: last element is not a line |
| Int-Edit-Corridor | 0x4ddf SE | line+Arc10+line (classic 3) | OK (built) |
| Int-Edit-Corridor | 0x4deb SW | line+Arc10+line (classic 3) | OK (built) |
| Int-Edit-Corridor | 0x4df7 NW | Pts+line+Arc10 | refused: first element is not a line |
| Int-Edit-Horizontal | 0x4dd3 NE | Arc10+line+Pts+line(0.05) | refused: last element is not a line |
| Int-Edit-Horizontal | 0x4ddf SE | line5+Pts+line10+Arc10+line5 | refused: no typed form |
| Int-Edit-Horizontal | 0x4deb SW | line5+Arc10+line10+Pts+line5 | refused: no typed form |
| Int-Edit-Horizontal | 0x4df7 NW | Pts+line+Arc10 | refused: first element is not a line |
| Int-Edit-Vertical | 0x4dd3 NE | Arc10+line+Pts+line(0.05) | refused: last element is not a line |
| Int-Edit-Vertical | 0x4ddf SE | line5+Pts+line10+Arc10+line5 | refused: no typed form |
| Int-Edit-Vertical | 0x4deb SW | line5+Arc10+line10+Pts+line5 | refused: no typed form |
| Int-Edit-Vertical | 0x4df7 NW | Pts+line+Arc10 | refused: first element is not a line |
| Int-Edit-Vertical | 0x4fa5 NE(2) | line+Arc10+line (classic 3) | OK (built) |
| Int-Edit-Vertical | 0x4fb1 SE(2) | line5+Pts+line10+Arc10+line5 | refused: no typed form |
| Int-Edit-Vertical | 0x4fbd SW(2) | line+Arc10+line (classic 3) | OK (built) |
| Int-Edit-Vertical | 0x4fc9 NW(2) | line5+Pts+line10+Arc10+line5 | refused: no typed form |
| Profile-5F | 0x6ee1 NE(2) | line+Arc25+line (classic 3) | OK (built) |
| Profile-5F | 0x6eed SE(2) | line+Arc25+line (classic 3) | refused: the offset lines do not meet on line elements of both roads with room for the curve and the overlaps |

### Per-refusal verdicts

1. Classic 3-element groups (5 of 26): decodes + builds today (class a).
   The #617 lineage holds on app records.
2. Extended chains (21 of 26): decode COMPLETELY (elements, stations,
   connected block, roads) but the writer refuses, per group as above.
   Named wall (class b, precise): the chain carries the app's quadrant
   construction — the arc continues into a 10-unit run along the other
   road's edge direction, then a two-vertex transition (a lane shift of
   ~3.2 units over 6.7 units in Align-5), then the far overlap. The
   writer's typed inputs (two tangent overlap lines + one curve) cannot
   express these chains, and the record does not carry the construction
   parameters as typed fields (the transition width/vertex rule is only
   implied by the resolved vertices). Emission would require either a new
   explicit-chain writer mode (not "from typed inputs") or a reverse of
   the app's quadrant rule — not proven this round; refused honestly.
   Sub-note: the Int-Edit-* 0x4dd3/0x4df7 chains carry a 0.05-unit line
   and Pts ends — edited remnants; the record keeps them as-is.
3. Profile-5F 0x6eed: classic form, but the writer's app-faithful
   precondition fires: the two roads' offset lines do not meet on line
   elements of both roads with room for curve+overlaps (its roads are
   short edited stubs). App-faithful refusal (the app itself could not
   keep such a curb return attached); named per the writer's rule.
4. Class c (refuses to decode): ZERO groups.

## Follow-up finding (writer parity, documented not changed)

- The application ALWAYS writes a superelevation block head (selector 1):
  plain alignments carry a lanes-only block (curves = 0) followed by the
  type directly (Align-2's record: sel=1, curves=0, lanes 4 x 0, cross 0,
  then BL 1 = Centerline). The codec's writer emits selector 0 with an
  empty list instead, so codec-written records differ from app records in
  this region (the reader now decodes both). A writer-side convergence
  (emit the lanes-only block + direct type) is a candidate follow-up with
  its own pins; out of this round's scope, recorded here.
- Shipping context: upstream tip unchanged at d7c71f50 (no rebase needed).
  Open upstream PRs #724-#742: ours are the d010 stack; #737/#742 are
  external with no overlap; #735 (alignment tail replay) and #739
  (alignment closures) are the alignment-family siblings to cross-reference.

## Verification

- Full suite verified green once pre-regression-test: 3446 passed / 0 failed
  across 341 targets, exit 0 (re-verified on the pushed commit below).
- Wipe-recovery note: /tmp/opencode (worktree, harness, corpus, this log)
  destroyed by server restarts Dec 11 + Dec 14; all work recovered from the
  pushed commit aee120e7; corpus re-copied from the read-only source (161 dwgs).
- Final suite + clippy runs: log in /tmp/opencode/wt_g/suite_final.log and
  clippy_final.log (CARGO_TARGET_DIR=/home/sebastianschoeller/wtg_target).
