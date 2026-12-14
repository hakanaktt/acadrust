## Changelog

### Unreleased

- **Civil plan production: the match line and view frame label groups' update and delete writers** - `set_plan_prod_label_group_drag(doc, group, &PlanProdLabelDrag)` drags one label of an existing `AECC_VIEWFRAME_LABEL_GROUP` or `AECC_MATCHLINE_LABEL_GROUP` (the application's drag of a plan-production label): the label gains the captured offset override block (id 2, set `0xCC0`, the offset triple) and the reference list takes the captured null anchor pair (soft 0, hard 0) immediately after the label's own unit — the label's own pair/triple carries in place, everything else of the record and the references verbatim; `remove_plan_prod_label_group(doc, group)` removes the whole group entity, the application's deletion of a plan-production label (a plan-production label group is ONE label — its record's stored labels are the text components). Refused by name: deleting the labelled `AECC_MATCHLINE`/`AECC_VIEWFRAME` entity itself, removing one text component from a group's record (neither a captured form), a second drag (the base reference form is a qualification, the application's form after one is not captured), a label index outside the record, a non-finite offset, and a record that does not decode and re-encode bit for bit. The typed readers `view_frame_label_group` / `match_line_label_group` read the captured dragged form too (the null anchor pair after a label's unit is unambiguous: a label's own unit never opens with the pair's hard 0). Proven against the application's 2026-12-13 six-stage drag-and-delete round on the user's plan-production stages of Plan Production-View Frames-Create.dwg (tests under `MATCHLINEEDIT_CAP_DIR`, no captured byte ships): the match line drag rebuilds the user's record bit for bit at `0x4974` (L4b→L4c, references and texts included, surviving the crate's own save and re-read); the view frame drag matches the user's record typed at `0x4970` (L4a→L4e_2 — no same-session pair exists, the application permutes the key lists' order on a cross-session save); the deletes reproduce the class counts and the surviving records' bits (L4a→L4b, L4c→L4d, L4e_2→L4e_3). Application acceptance: crate-saved stages carrying both writers' edits opened writable in Civil 3D 2027, SaveAs by the application, crate re-read of the app-saved copies — both edits survive (the removed group gone, the dragged records same-length typed-equal against the user's stages, the class counts and references intact). (2026-12-14)
- **Civil section view depth labels: the update and delete writers** - `set_section_view_depth_label(doc, label, &SectionViewDepthLabelUpdate)` edits an EXISTING section view depth label (`AECC_SECTION_VIEW_DEPTH_LABEL` / `AeccDbSectionViewDepthLabel`) in place and `remove_section_view_depth_label(doc, label)` deletes one, the two operations the application's typed API makes on these labels (they could only be created so far, the sibling #1305). The captured forms (Civil 3D 2027, 2026-12-13, one typed edit per stage on fresh scratch copies of the tutorial corpus's Sections-Data-Band.dwg — the depth-label stages of the user-click round): a drag (`LabelGroupSubEntity.LabelLocation`) restates the label's two measured points in place — the stored keys (`0x0201D010`, `0x0201D00F`, `0x0201D011`, `0x0201D00E`, in that stored order) carry their four doubles, all four together (the drag moves both ends of the measured span) — and the label's own override block carries the changed property double (id 53, set 0x64: 0.0 → 0.0423878468076803, whose semantics the record does not name — the update carries override blocks verbatim, it does not derive them); the record's references, settings, class run and texts carry, and NO anchor pair is added (this class's own captured rule — the section view groups' precedent); the label's deletion (the label's own `Erase`) removes the record and nothing else changes — a depth label is a single-label entity, nothing names it back (the section view's record and its collector style carry byte-identical). The update writer rewrites the record over a qualified one — a depth label that decodes through the reader by its fields and re-encodes bit for bit — and after the write reads the label back through the reader against the update's expected form, restoring the original record on a mismatch (all-or-nothing). Captured: the dragged record's mapped grammar equals the application's bit for bit (record length equal, the 135-bit class run equal length — the run itself is the application's per-save re-encode, churn the writer does not claim, stated, compared typed without it), the writer's own effect is exactly the one record (every other entity's in-memory body byte-identical), and the removal's after-record set equals the application's. Acceptance: a crate-made stage (drag + delete applied to a capture stage) opened in the application and SaveAs'd — both writers' effects survive the application's open-save (the dragged label's typed read equals the application's stage exactly and re-encodes bit for bit; the deleted label stays absent). Refused with named errors: a handle that is not a civil record, a record of another class, a record that is not one this crate reads or does not re-encode bit for bit, a non-finite point, and a record whose node carries a key outside the class's own four. Tests run under `DEPTHEDIT_CAP_DIR` (no capture byte ships in the tree). (2026-12-14)
- **Civil corridor feature line labels: the in-place move and delete writers** - `set_general_segment_label_position(doc, label, position)` moves an existing `AECC_GENERAL_SEGMENT_LABEL` on an `AECC_AUTO_CORRIDOR_FEATURE_LINE` along its traverse (`GeneralSegmentPosition`, the same station/ratio terms the create writer takes): the record's ratio word is set to the resolved (segment, fraction) and the anchor point to the traverse interpolation at it, every other typed value, carried run, reference, text, handle, owner and layer the record's own, in the form the record carries (the at-birth figure layout or the application's save-time normalized form); `remove_general_segment_label(doc, label)` removes one, the application's own after-record (the record vanishes with no tombstone and no back-reference repair). Both qualify the record first, all-or-nothing: state word `0x20`, a corridor feature line in the target slot, and a class body that re-encodes bit for bit from its decoded values, else a named refusal. The capture boundary, stated: the application's move save of an at-birth label also rewrites the record into its normalized form (revision 3, the 961 + 168-bit inserted run) with every typed field preserved bit for bit — that normalization is the application's own rewrite of a form it no longer stores, not the move's typed change, and the writer does not claim it. Capture-tested on the 2026-12-13 user-click corridor stages (the second label added, one moved, the other deleted; read under `USERCLICKS4_CAP_DIR`): the census proves the move changes no typed field of the moved label's record (the record-level delta equals the application's own first-resave normalization of an untouched label) and the delete leaves every surviving record byte-identical; the tests prove the own-position rewrite a bit-for-bit no-op, the moved position landing on the application's typed values, and exactly one record changing across the drawing per edit. Tests: `tests/rt_corridor_label_edit.rs`. (2026-12-13)
- **Civil surface labels: the position and delete writers** - `set_surface_slope_label_position(doc, label, anchor)` moves an existing surface slope label (`AECC_SURFACE_SLOPE_LABEL`) onto `anchor`: the record rewritten in place, same handle and length, the anchor key restated and the class run's stored surface elevation re-derived — the correction to the census: the 199-bit class run is not inert, it stores the anchor as BD full doubles `[BD x][BD y][BD z]` (the third the surface elevation at the anchor), and the crate's own planar interpolation over `TinSurface::visible_triangles` reproduces the application's stored elevation to the bit on the capture's moved record (170.04293691318900983, delta 0). The rendered graphic-image cache, which the application regenerates on open, is the one part not reproduced, as with every label writer. `set_spot_elevation_label_position` shares the grammar (the capture's spot label decodes the same run form); the captured move is the slope label's, so the spot move is read-back-proven, not capture-proven. `remove_surface_slope_label` / `remove_spot_elevation_label` remove one label: the record disappears and nothing else changes (no group record, nothing names the label back — the erased spot's marker style stands). Both writers qualify first (the record must read and re-encode bit for bit; the run must be the recorded anchor form with its stored anchor equal to the key's) and refuse, by name, everything else (a non-finite anchor, an anchor outside the surface's visible triangles, an edit on the other class's writer, a second removal). `the_captured_move_is_written_in_place` (class body bit for bit against the application's moved record, references and texts carried) and `the_captured_delete_removes_the_record` (class counts, the survivor unchanged, no object left at the handle), plus `the_edit_writers_refuse_unreadable_forms` (read under `SURFACELABELEDIT_CAP_DIR` against the 2026-12-13 user-click edit pair; no capture byte ships in the tree).

- **Civil band and section label groups: the in-place update and delete writers** - `set_band_section_label_group(doc, group, &BandSectionLabelGroupUpdate)` rewrites an existing profile view band or section view label group (`AECC_PROFILEDATABAND_LABELGROUP`, `AECC_VERTICALGEOMETRYBAND_LABELGROUP`, `AECC_HORIZONTALGEOMETRYBAND_LABELGROUP`, `AECC_SUPERELEVATIONBAND_LABELGROUP`, `AECC_SECTIONALDTABAND_LABELGROUP`, `AECC_PIPENETWORKBAND_LABELGROUP`, `AECC_SECTIONDATABAND_LABELGROUP`, `AECC_SECTION_GRADEBREAK_LABEL_GROUP`) with a label's text override and the default dimension anchor option, deriving the application's save-time text-style anchor pair (a group saved without it is opened and saved by the application with the whole group erased); `remove_band_section_label_group(doc, group)` removes one, the application's own after-record. Proven field for field and reference for reference against application-saved stages on the tutorial corpus's Profile-2B.dwg and Sections-Data-Band.dwg, and through an application open-save-reopen acceptance leg.
- **Civil profiles: the station label group's default dimension anchor edited in place** - `set_valignment_label_group`'s update now carries `anchor: Option<LabelDimensionAnchor>` (the application's `DefaultDimensionAnchorOption`/`DefaultDimensionAnchorValue` edits, which these classes persist), and its per-label edits write the application's save-time anchor pairs (a text override's pair hard-points the group's collector style's first text style, a drag's the null form) — the #1249 lesson generalized, proven against the labelcrud2 stages' full reference lists.
- **Civil corridors: the corridor feature line written with its site** - `add_corridor_feature_line(doc, corridor, name, code, container, style, edge, carry, layer)` writes the corridor feature line extraction's record (`AECC_AUTO_CORRIDOR_FEATURE_LINE`): the keyed feature-line head form with the class's two keys, the marker, the edge id it names in its site container, the 571-bit carried tail (`CorridorFeatureLineCarry::from_record`) and the record's references and texts. `add_corridor_feature_lines_in_site(doc, corridor, root, entries, layer)` writes the pair the application's corridor feature line labeling leaves behind, all-or-nothing: per entry the record and its site container (`AECC_FEATURE_STYLE` — the recorded corridor-edge topology carried, the references, owner and GUID derived; `CorridorFeatureLineSite::from_record`), then the drawing's feature-style root rewritten to the recorded children order, GUIDs and reference words with the written containers in their recorded slots (`write_feature_style_root`); the recorded form must fit the drawing's root before anything is written, and a failure removes every record already written. Each captured container's class body rebuilds **bit for bit** (`the_corridor_feature_lines_write_with_their_site_containers_and_root`, read under `CORRIDORLABELS_CAP_DIR`); a form that does not fit refuses without writing (`a_site_write_the_recorded_root_does_not_fit_refuses_without_writing`).
- **Civil corridors: the corridor feature line label written** - `add_general_segment_label` now takes an `AECC_AUTO_CORRIDOR_FEATURE_LINE` target (the corridor feature line extraction's record, the labeled kind the corridor-label capture's label hangs on): the figure-target form is the class's form (a 112-bit-tail scaffold on such a target is refused by name), the traverse is the record's site container's edge (`auto_corridor_feature_line_vertices` through `target_figure_points`), and the record rebuilds **bit for bit** — the captured 2026-12-13 label's own ratio, anchor doubles and carried scaffold through the writer reproduce its 961-bit class body exactly (`the_corridor_label_rebuilds_bit_for_bit_from_its_fields`, read under `CORRIDORLABELS_CAP_DIR`). (2026-12-13)
- **Civil corridors: the vertical geometry band label group written** - `add_vertical_geometry_band_label_group(doc, view, layer, group)` writes a profile view's vertical geometry band label group (`AECC_VERTICALGEOMETRYBAND_LABELGROUP`, `AeccImpVerticalGeometryBandLabeling` — the class registered in the writers' table, `AeccDbVerticalGeometryBandLabeling`, proxy flags `0x37d`): the section data band writer generalized over the class name, text-stream tag and view kind (the two band-group classes share the record grammar and the reference shape; the same typed `SectionDataBandGroup` fields carry both). The captured 2026-12-13 band group rebuilds **bit for bit** — the record's own group fields through the writer reproduce its class body exactly (`the_vertical_geometry_band_group_rebuilds_bit_for_bit`, read under `CORRIDORLABELS_CAP_DIR`; the corpus section-band rebuild test still passes unchanged). (2026-12-13)
- **Civil surface labels: the placed create form written** - `add_surface_slope_label(doc, surface, style, layer, label)` and `add_spot_elevation_label(doc, surface, style, marker, layer, label)` write the application's placed surface labels: the written records' class bodies equal the application's own records bit for bit (class run included), with the references and texts the capture carries; the writers refuse, by name, every form the readers do not read (a non-TIN surface, a non-collector style, a spot elevation label without its roadway marker style, a marker on a slope label, a foreign style key, a non-finite anchor, a class run outside the reader's byte form). `the_written_records_reproduce_the_captured_records` and `the_writers_refuse_unreadable_forms` (read under `SURFACELABELS_CAP_DIR`) prove both against the pair.

- **Civil surface labels: the slope label and the spot elevation label read by their fields** - the application's surface slope label (`AECC_SURFACE_SLOPE_LABEL`, `AeccDbSurfaceSlopeLabel`) and surface spot elevation label (`AECC_SURFACE_ELEVATION_LABEL`, `AeccDbSurfaceElevLabel`) read as one typed `SurfaceLabel` over the shared label grammar (anchor point key `0x0600102B`, the kind's one reference key `0x0F00B42F` slope / `0x0F00B431` spot elevation, the 199-bit class run carried verbatim); the slope and elevation the labels show are not stored — the application computes both from the surface at the anchor. `the_capture_counts_the_two_classes` and `the_captured_records_decode_by_their_fields` (read under `SURFACELABELS_CAP_DIR`, 2026-12-13 user-click pair) prove the census, the typed fields, the reference slots (surface soft+hard, style hard; the spot elevation label adds the roadway marker style hard) and the class-table entries from the pair.


- **Civil section views: the section label groups edit and delete** - `set_section_label_override(doc, group, label, position)` drags a label of an EXISTING section offset, minor offset, segment or corridor point label group in place (`Label.LabelLocation` — an operation no writer covered; the groups could only be created and, for the band families, text-edited, #1302) and `remove_section_label(doc, group, label)` / `remove_section_label_group(doc, group)` delete one label and a whole group. The captured forms (Civil 3D 2027, 2026-12-13, the userclicks4 L3 pair: a drag on the second label of Sections-Grade-Label's offset group and the deletion of its 16-label segment label group, read under `SECTIONEDIT_CAP_DIR`, no captured byte ships in the tree): a drag APPENDS the label's override block — words (0, 0), 2 bits 00, RC 8, the one property id 0x02, set C0 0C, the drag position as the label grammar's type-9 offset point (three BD) — and inserts the application's null anchor pair (soft 0, hard 0) beside the dragged label's own references, after its section slot in the pair form (the captured offset group's pair section hard, view soft becomes section hard, soft 0, hard 0, view soft — the #1302 band captures' "dragged label's pair is the captured null form", now captured for a section group); the group's deletion removes the group's record and nothing else (the empty segment group beside the deleted one keeps its bytes). Captured: the drag rewrites the captured offset group's record bit for bit — the class body 2881 → 3081 bits, the reference list 15 → 17 — and the deletion leaves the file where the application's after save is; the minor offset, segment and corridor point classes' drags are derived from the captured form (the same shared grammar, the null pair at the class's own per-label position), stated, and proven by the record form and file round trips, as is the single-label removal (no application stage of one exists — the capture deletes whole groups). All-or-nothing: every writer qualifies the record first (class, lossless decode, bit-exact re-encode, base-form references) and writes in one put. Refused with named errors: a record of another class, a record that is not one this crate reads or does not re-encode bit for bit, a label index past the stored labels, a label that already carries an override block (the application's re-edit form is not captured), a non-finite position, a reference list that is not the class's base form, and the delete of an offset group that a minor offset group names back (its trailing hard reference; the application's behavior for that deletion is not captured). (2026-12-13)
- **Civil section views: the section label groups written** - `add_section_offset_label_group`, `add_section_minor_offset_label_group`, `add_section_segment_label_group` and `add_section_corridor_point_group` write the four section label-group records the reader maps (the shared label-group grammar over the settings' one reference key, the class's own run carried, closed `B, BS 0x04BE`): an offset, minor offset or link group with or without its stored labels (the labels' key order the captures' constant order — offset `0x0202C012, 0x1A02C10F, 0x0202C10A`; minor offset `0x0202C012, 0x0202C10B, 0x1A02C10F, 0x0202C10A`; link `0x0202C10C, 0x0102C10D, 0x1A02C10F`), a corridor point group without labels (the application generates them from the corridor's feature points) or with stored labels written from the recorded form (the capture's labels vary label to label between two key orders — 29 and 25 of 54 — and the typed group carries no order; the writer writes the majority form). The references the application's records carry: soft 0, soft 0, the section soft, the label style hard, the view soft, then a (section hard, view soft) pair per stored label — a (subassembly soft, section hard, view soft) triple for a stored corridor point label — and the minor offset group's trailing hard reference to its view's offset group. Refused with named errors: a view that is not an `AECC_GRAPH_SECTION_VIEW`, a section that is neither class, a style key that is not a reference key (`0x0F..`), a non-finite double, an id list that is not the reader's own form, a class run that is not the reader's byte form, an unknown layer, a minor offset group whose offset group is not an offset group, and subassemblies that are not one `AECC_SUBASSEMBLY` per stored label. Proven against the captures (`SECTIONLABELS_CAP_DIR`, no captured byte in the tree): the written offset (5 labels), minor offset (2), link (16) and empty corridor point groups rebuild the application's records bit for bit and read back by their fields; the second capture's 54 stored corridor point labels write, survive a file round trip and read back with the typed values and the 5 + 3·54 reference slots. Tests: `cargo test --lib section_labels` (13 tests, readers included). Stacks on the section label groups reader (this round). (2026-12-13)
- **Civil section views: the section label groups read** - `AECC_SECTION_OFFSET_LABEL_GROUP` (the application's `AeccDbSectionOffsetLabeling`), `AECC_SECTION_MINOR_OFFSET_LABEL_GROUP` (`AeccDbSectionMinorOffsetLabeling`), `AECC_SECTION_SEGMENT_LABEL_GROUP` (`AeccDbSectionSegmentLabeling`) and `AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP` (`AeccDbSectionCorridorPointLabeling`, `AeccRoadway130`; the other three `AeccLand130`, all `CivilKind::Label`) register, and `section_offset_label_group()` / `section_minor_offset_label_group()` / `section_segment_label_group()` / `section_corridor_point_group()` read an existing record by its fields over the shared label-group grammar (the settings' one `0x0F` reference key — `0x0F00B44F` offset, `0x0F00B450` minor offset, `0x0F00B451` grade break, `0x0F00B452` segment, `0x0F00B599` corridor point — the words (69, 1), the doubles [0.125, 0, 1/12, 1/6], the stagger): an offset group's labels carry the labelled offset (`0x0202C012`) and the unstored byte/double keys; a minor offset group adds its extra double key (`0x0202C10B`) and a trailing handle-stream reference to the offset group of the same view; a segment group's labels carry the position fraction (`0x0202C10C`) and the link id (`0x0102C10D`); a corridor point group stores either no labels (the application generates the labels from the corridor's feature points) or one label per labelled point with the typed keys the capture shows (the Long index `0x0102C115`, three zero Longs, two zero Bytes — the two value-less keys ride the key list as `KeyValue::None` and are matched explicitly) and, per stored label, the reference triple (subassembly soft, corridor section hard, view soft). A record of another reference layout or whose stored form the crate does not read is refused with `None`. The section (an `AECC_SECTION` or `AECC_SECTION_CORRIDOR` of the view's sample line), the label collector style and the section view are the record's references, not stored fields. Capture oracle (the application's 2026-12-13 `L3` user-click pair, read under `SECTIONLABELS_CAP_DIR`, no captured byte ships in the tree): the first save adds exactly one group of each of the four classes over the view's surface section (5 offset, 2 minor offset, 16 segment labels, the corridor point group empty), and the second save adds a second complete group set over the view's corridor section with 54 stored corridor point labels. No Section Shape label and no Section Code (link) label record kind exists in either capture — those stay named gaps. Tests: `cargo test --lib section_labels` (7 tests). (2026-12-13)
- **Civil catchments: the rename written** - `set_catchment_name(doc, catchment, name)` renames an existing catchment (`AECC_CATCHMENT`) the application's rename does: the record's name text — the third text, after the class's own `AeccImp*` text and an empty slot — carries the new name, the class body's bits, the record's other texts and its references carry (the record has no field decoder, a solver body, so the body is replayed bit for bit; the record's own per-save counter bytes are carried, the crate's save-time counter churn is not claimed). Refused, by name: a handle that is not a civil record, a record of another class, a record without a main stream, a record whose texts do not read as the captured layout, and an empty name. Proven against the application's 2026-12-13 rename stage on the tutorial corpus's Grading-3 round (tests under `BANDCATCHEDIT_CAP_DIR`, no captured byte ships): the writer's renamed record reads as the application's renamed one — texts, references and length equal, the raw class body equal outside the record's three per-save counter bytes (the application re-stamps them on every save) — and a second rename over the application's renamed record reads as the application's next stage. The capture's second rename save additionally writes one further text the record did not carry (the application wrote it beside the rename; the operation that writes it is not captured and the writer does not claim it — it is carried as the record's own value). (2026-12-14)
- **Civil catchment area labels: the delete writer** - `remove_catchment_area_label(doc, label)` removes one existing catchment area label (`AECC_CATCHMENTAREA_LABEL`) the application's own Erase does (the 2026-12-13 catchment-labels capture pair: the label's record gone, the file's entity count one lower, the labelled catchment and every other record standing — a catchment does not name its labels back, so no back-reference repair exists to write). Qualified first, all-or-nothing: the record must read as this crate's typed catchment area label, decode losslessly and re-encode bit for bit; refused by name, anything not this class, a record not this crate reads or one that does not re-encode. Capture-tested under `BANDCATCHEDIT_CAP_DIR`; the class is registered in the writers' class table. (2026-12-14)

- **Civil band label groups: the label drag writes** - `set_band_section_label_group` takes a band label group's label drag (the captured position-override form: one property, id 2, set 0xCC0, an Offset value — the same property form the section offset label group's capture records) and anchors the dragged label with the application's captured null pair, soft 0, hard 0, after its own slot; the pipe network band class (`AECC_PIPENETWORKBAND_LABELGROUP`) is covered by the same six band classes the writer already edits. Proven bit for bit against the 2026-12-13 pipe network band user-click pair (the application's dragged label: record bits 2821..9548 → 2821..9748, the reference list with the null pair after the dragged label's own slot; read under `BANDCATCHEDIT_CAP_DIR`, no captured byte ships in the tree). Refused by name: an override that is neither the captured text override nor the captured drag, and a drag on the two section view classes (whose anchor form is not captured). (2026-12-13)

- **Civil band and section label groups: the in-place update and delete writers** - `set_band_section_label_group(doc, group, &BandSectionLabelGroupUpdate)` rewrites an existing profile view band or section view label group (`AECC_PROFILEDATABAND_LABELGROUP`, `AECC_VERTICALGEOMETRYBAND_LABELGROUP`, `AECC_HORIZONTALGEOMETRYBAND_LABELGROUP`, `AECC_SUPERELEVATIONBAND_LABELGROUP`, `AECC_SECTIONALDTABAND_LABELGROUP`, `AECC_PIPENETWORKBAND_LABELGROUP`, `AECC_SECTIONDATABAND_LABELGROUP`, `AECC_SECTION_GRADEBREAK_LABEL_GROUP`) with a label's text override and the default dimension anchor option, deriving the application's save-time text-style anchor pair (a group saved without it is opened and saved by the application with the whole group erased); `remove_band_section_label_group(doc, group)` removes one, the application's own after-record — and repairs the entity that names the group back (the 2026-12-13 pipe-network-band delete capture: the owner profile view's class-body reference to the group zeroed, kind kept, the record's body bits otherwise equal; a naming entity that does not re-encode bit for bit is a named refusal; where nothing names the group the removal changes no other record). Proven field for field and reference for reference against application-saved stages on the tutorial corpus's Profile-2B.dwg and Sections-Data-Band.dwg, and through an application open-save-reopen acceptance leg.
- **Civil label styles: the style delete writer** - `remove_label_style(doc, style)` removes a label style out of its collection: the collection's record rewritten without the style's entry (its key, soft ownership and name string gone, everything else carried, bit for bit the application's captured stage), the style's record and its component records gone. Refused while an entity uses the style or the style is the collection's default-style pointer's target, or any record but the root settings node refers to it (the application's `Remove` refuses the same way); the root settings node's references to the removed records are nulled as the application's save does. Capture-tested on three application-saved stages (unused parcel line, parcel curve and point label styles); the acceptance leg of the collection ensure (a crate-made empty drawing with one new label style of each of five kinds, opened in the application, read through the typed API, SaveAs, read back with the crate) is recorded with the application's save normalizations (the listing keys' re-keying to the application's id block, the area collection's default-style pointer fill).
- **The current named plot style kept (CPSNID)** - `HeaderVariables::current_plotstyle_handle` is read and written in DWG (the CPSNID handle after CEPSNTYPE 3, which the reader skipped and the writer wrote as null) and DXF (`$CEPSNTYPE` 380 and `$CEPSNID` 390, neither read nor written before), so a drawing's current named plot style survives saving; the handle is protected from reuse, and a DWG write whose handle names nothing written falls back to ByLayer. `current_plotstyle_round_trips_dxf_and_dwg`, `dangling_current_plotstyle_falls_back_to_bylayer`.
- **Civil section views: the offset elevation and depth labels written** - `add_offset_elevation_label(doc, view, collector, style, layer, &label)` and `add_section_view_depth_label(doc, view, collector, layer, &label)` write the record forms `AECC_OFFSET_ELEVATION_LABEL` (the application's `AeccDbOffsetElevLabel`) and `AECC_SECTION_VIEW_DEPTH_LABEL` (`AeccDbSectionViewDepthLabel`) store (the readers of #1278/#1281): the shared label-group grammar's header — the depth labels' 3 trailing bits `0b110` — with the one label over the class's own keys in the corpus's stored order (offset elevation first, offset/elevation; depth: offset-2, elevation-1, elevation-2, offset-1), the label's override blocks, the settings with the label set's reference key, the class's own run carried verbatim and the `B, BS 0x04BE` close. The section view (soft and hard), the view's `AECC_LABEL_COLLECTOR_STYLE` (hard) and — the offset elevation labels — the label style (hard) ride the entity's reference list, the captured corpus form (the corpus's offset elevation record names an `AECC_ROADWAYMARKER_STYLE` in its label style slot; the class carries no style slot), and the class texts `AeccImpOffsetElevLabel` / `AeccImpSectionViewDepthLabel` (four texts each). The two classes join the writers' class table (`AeccDb*Label`, the long `AeccLand130` application name, proxy flags `0x37d`, entities — the carrier drawings' own class sections give). Proven against the D013 corpus: all 12 offset elevation and all 3 depth records rebuild through the writers from their decoded typed values, equal their source records' class bodies bit for bit after a file round trip, and read back with the source labels' typed values. Refused with named errors: a view that is not an `AECC_GRAPH_SECTION_VIEW`, a collector style that is not a label collector style, a label style that is not a civil object this crate reads, a style key that is not a reference key (`0x0F..`), a non-finite setting, offset or elevation, an unknown layer, and a class run that is not in the reader's own byte form (wrong byte count or bits past `run_bits`). Stacks on the two readers (#1278, #1281). (2026-12-13)- **Civil label styles: the style delete writer** - `remove_label_style(doc, style)` removes a label style out of its collection: the collection's record rewritten without the style's entry (its key, soft ownership and name string gone, everything else carried, bit for bit the application's captured stage), the style's record and its component records gone. Refused while an entity uses the style or the style is the collection's default-style pointer's target, or any record but the root settings node refers to it (the application's `Remove` refuses the same way); the root settings node's references to the removed records are nulled as the application's save does. Capture-tested on three application-saved stages (unused parcel line, parcel curve and point label styles); the acceptance leg of the collection ensure (a crate-made empty drawing with one new label style of each of five kinds, opened in the application, read through the typed API, SaveAs, read back with the crate) is recorded with the application's save normalizations (the listing keys' re-keying to the application's id block, the area collection's default-style pointer fill).- **Civil parcels: the captured site move mapped; the move stays a named gap** - the application's parcel move between sites (2026-12-13 user-click pair) rebuilds the moved parcel's record under the new site with a different class body, erases two further parcels of the source site in its re-solve, and stamps the new site's record with the creating user's name; `the_captured_site_move_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, and neither site renumbers. The move is not written — no typed input derives the solver's deletions or the user stamp.- **Civil parcels: the captured parcel erase mapped; the erase stays a named gap** - the application's parcel erase (2026-12-13 user-click pair) removes the parcel's record from the drawing entirely (no tombstone in the saved file), edits its member list in the site's record and flips two unnamed body bits of one shared lot line; `the_captured_parcel_erase_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, the node of the sites, the site's numbering counters and every surviving parcel record stand, and the captured drawing holds no label or table of the erased parcel. The erase is not written — the lot line's two bits are not derived from any typed input.- **Civil parcels: the area label's placed create form written** - `add_parcel_area_label(doc, labeled, style, alt, segment_index, fraction, position, layer)` writes the application's "Add Labels" parcel area label (`AECC_PARCEL_SEGMENT_LABEL`, state `0x20`, the 124-bit zeroed anchor run): the written record's class body, reference slots and texts equal the application's own area-label record bit for bit (the captured 2026-12-13 user-click pair; the test reads the captured drawing under `PARCELOPS_CAP_DIR`, no captured bytes in the repository). The shipped readers already decode the form (`segment_label`, `parcel_segment_label_place`); the unnamed non-zero anchor runs, the flipped state (`0x65`) and in-place moves stay refused/not written.- **Civil label styles: the style delete writer** - `remove_label_style(doc, style)` removes a label style out of its collection: the collection's record rewritten without the style's entry (its key, soft ownership and name string gone, everything else carried, bit for bit the application's captured stage), the style's record and its component records gone. Refused while an entity uses the style or the style is the collection's default-style pointer's target, or any record but the root settings node refers to it (the application's `Remove` refuses the same way); the root settings node's references to the removed records are nulled as the application's save does. Capture-tested on three application-saved stages (unused parcel line, parcel curve and point label styles); the acceptance leg of the collection ensure (a crate-made empty drawing with one new label style of each of five kinds, opened in the application, read through the typed API, SaveAs, read back with the crate) is recorded with the application's save normalizations (the listing keys' re-keying to the application's id block, the area collection's default-style pointer fill).- **The current named plot style kept (CPSNID)** - `HeaderVariables::current_plotstyle_handle` is read and written in DWG (the CPSNID handle after CEPSNTYPE 3, which the reader skipped and the writer wrote as null) and DXF (`$CEPSNTYPE` 380 and `$CEPSNID` 390, neither read nor written before), so a drawing's current named plot style survives saving; the handle is protected from reuse, and a DWG write whose handle names nothing written falls back to ByLayer. `current_plotstyle_round_trips_dxf_and_dwg`, `dangling_current_plotstyle_falls_back_to_bylayer`.- **Civil plan production: the match line, view frame and pipe network band label groups read** - `AECC_MATCHLINE_LABEL_GROUP` (the application's `AeccDbMatchLineLabeling`), `AECC_VIEWFRAME_LABEL_GROUP` (`AeccDbViewFrameLabeling`) and `AECC_PIPENETWORKBAND_LABELGROUP` (`AeccDbPipeNetworkBandLabeling`) register as `CivilKind::Label`, and `match_line_label_group()` / `view_frame_label_group()` / `pipe_network_band_group()` read an existing record by its fields: the whole stored label-group record (`LabelGroupRecord`, the labels' key blocks carried verbatim — a match line label's `0x0D06D017` = 3, `0x0F001059` (no value form), the `0x0206D018` double, `0x0F001049` and `0x0D001058` = 1; a view frame label's `0x0D06D016` = 1 and `0x0F001049`), and the objects the class body's references name — the view frame group (`AECC_PLANPROD`, soft), the label collector style (hard), per label its view frame or its match line (a match line label names it across a null soft slot); the pipe network band group names its profile view (soft), hard 0, and per label its pipe or structure, with each label's station span read by `PipeNetworkBandGroup::station_ranges` (keys `0x02017835` start / `0x02017836` end; a structure label carries no span — a typed `None`). None of the three groups' records carries a station for the group itself. A record of another reference layout or whose reference count disagrees with its label count is refused with `None`. Corpus oracle (D013): `Plan Production-Plan Profile Sheets-Create.dwg` — 1 view frame label group (5 labels over the run's `VF - 1`…`VF - 5`) and 2 match line label groups (4 labels over the run's 4 match lines), the corpus census of the three classes names no other drawing. Capture oracle: the application's 2026-12-13 `L4` user-click pair (`VIEWFRAMELABELS_CAP_DIR` — no captured byte ships in the tree) — the save adds exactly one `AECC_VALIGNMENT_LINE_LABEL_GROUP` (377 tangent labels; the existing `label_group_record` grammar decodes it) and one `AECC_PIPENETWORKBAND_LABELGROUP` (11 labels over the network's parts, station spans contiguous along the view), and no other class count moves. Closes the label audit's "Matchline / view-frame label groups" read cell and registers the pipe network band class the audit's census had unregistered. Tests: `tests/rt_plan_prod_label_groups.rs`. (2026-12-13)- **Civil parcels: the captured site move mapped; the move stays a named gap** - the application's parcel move between sites (2026-12-13 user-click pair) rebuilds the moved parcel's record under the new site with a different class body, erases two further parcels of the source site in its re-solve, and stamps the new site's record with the creating user's name; `the_captured_site_move_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, and neither site renumbers. The move is not written — no typed input derives the solver's deletions or the user stamp.- **Civil parcels: the captured parcel erase mapped; the erase stays a named gap** - the application's parcel erase (2026-12-13 user-click pair) removes the parcel's record from the drawing entirely (no tombstone in the saved file), edits its member list in the site's record and flips two unnamed body bits of one shared lot line; `the_captured_parcel_erase_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, the node of the sites, the site's numbering counters and every surviving parcel record stand, and the captured drawing holds no label or table of the erased parcel. The erase is not written — the lot line's two bits are not derived from any typed input.- **Civil parcels: the area label's placed create form written** - `add_parcel_area_label(doc, labeled, style, alt, segment_index, fraction, position, layer)` writes the application's "Add Labels" parcel area label (`AECC_PARCEL_SEGMENT_LABEL`, state `0x20`, the 124-bit zeroed anchor run): the written record's class body, reference slots and texts equal the application's own area-label record bit for bit (the captured 2026-12-13 user-click pair; the test reads the captured drawing under `PARCELOPS_CAP_DIR`, no captured bytes in the repository). The shipped readers already decode the form (`segment_label`, `parcel_segment_label_place`); the unnamed non-zero anchor runs, the flipped state (`0x65`) and in-place moves stay refused/not written.
- **Civil pipe networks: the labels edited and deleted; the note's edits proven** - `set_network_label(doc, label, &NetworkLabelUpdate)` edits the label of an EXISTING network label record in place (`AECC_PIPE_LABEL`, `AECC_STRUCTURE_LABEL`, `AECC_PIPE_PROFILE_LABEL` or `AECC_SPANNING_PIPE_LABEL` — the four classes writable until now only as creates, #1271) and `remove_network_label(doc, label)` deletes one. The captured forms (Civil 3D 2027, 2026-12-13, one typed edit per stage on fresh scratch copies of the tutorial corpus's Pipe Networks-3B.dwg, saved by the application under a new name — stages NP1–NSP2): a text override (`Label.SetTextComponentOverride`) APPENDS the label one override block (words (0, 0), 2 bits 00, RC 8 × property count, the text property id 0x2C set C0 0C beside the id 0x2A byte) and the record's reference list gains the #1294 anchor — a soft null and a hard pointer to the collector's text style (the label's slot 3 collector owns it, the first `AECC_LABEL_TEXT_STYLE` in its stream), in the class's own place: appended at the end for the pipe and structure plan labels, after the part's hard slot for the spanning labels, and for the pipe profile labels the anchor alone, without the leading null, before the closing view slot; the profile label's own carried block (ids 0x35/0x33) carries. The deletion (the label's own `Erase`) removes the record and nothing else changes — no class of the drawing names a network label back (all four classes' erase stages). The update writer qualifies the record (decodes losslessly, re-encodes bit for bit, stores exactly one label), replaces the label's overrides, derives the anchor and writes the record back over the carried slots and texts; the record's own bits equal the application's in place, the refusals are named (a non-network record, a record that does not re-encode, a different label count, an update that is not the captured text form — a drag or flip on a network label has no capture — and an anchor that is not derivable). The free-standing note's edits are the same routes already shipped for the general segment labels (#1249): the captured note stages (NO1/NO2 on the corpus's Survey-5B.dwg) prove `set_segment_label` reproduces the note's text override — the application appends the text block INSIDE the note's own override, and the writer's raw class body equals the application's except the record's final padding bits, which the application fills with 1s — and `remove_segment_label` reproduces the note's deletion. Tests under `LABELCD2_CAP_DIR` (no capture byte ships in the tree). (2026-12-13)- **Civil label styles: the style delete writer** - `remove_label_style(doc, style)` removes a label style out of its collection: the collection's record rewritten without the style's entry (its key, soft ownership and name string gone, everything else carried, bit for bit the application's captured stage), the style's record and its component records gone. Refused while an entity uses the style or the style is the collection's default-style pointer's target, or any record but the root settings node refers to it (the application's `Remove` refuses the same way); the root settings node's references to the removed records are nulled as the application's save does. Capture-tested on three application-saved stages (unused parcel line, parcel curve and point label styles); the acceptance leg of the collection ensure (a crate-made empty drawing with one new label style of each of five kinds, opened in the application, read through the typed API, SaveAs, read back with the crate) is recorded with the application's save normalizations (the listing keys' re-keying to the application's id block, the area collection's default-style pointer fill).- **Civil parcels: the captured site move mapped; the move stays a named gap** - the application's parcel move between sites (2026-12-13 user-click pair) rebuilds the moved parcel's record under the new site with a different class body, erases two further parcels of the source site in its re-solve, and stamps the new site's record with the creating user's name; `the_captured_site_move_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, and neither site renumbers. The move is not written — no typed input derives the solver's deletions or the user stamp.- **Civil parcels: the captured parcel erase mapped; the erase stays a named gap** - the application's parcel erase (2026-12-13 user-click pair) removes the parcel's record from the drawing entirely (no tombstone in the saved file), edits its member list in the site's record and flips two unnamed body bits of one shared lot line; `the_captured_parcel_erase_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, the node of the sites, the site's numbering counters and every surviving parcel record stand, and the captured drawing holds no label or table of the erased parcel. The erase is not written — the lot line's two bits are not derived from any typed input.- **Civil label styles: the style delete writer** - `remove_label_style(doc, style)` removes a label style out of its collection: the collection's record rewritten without the style's entry (its key, soft ownership and name string gone, everything else carried, bit for bit the application's captured stage), the style's record and its component records gone. Refused while an entity uses the style or the style is the collection's default-style pointer's target, or any record but the root settings node refers to it (the application's `Remove` refuses the same way); the root settings node's references to the removed records are nulled as the application's save does. Capture-tested on three application-saved stages (unused parcel line, parcel curve and point label styles); the acceptance leg of the collection ensure (a crate-made empty drawing with one new label style of each of five kinds, opened in the application, read through the typed API, SaveAs, read back with the crate) is recorded with the application's save normalizations (the listing keys' re-keying to the application's id block, the area collection's default-style pointer fill).- **The current named plot style kept (CPSNID)** - `HeaderVariables::current_plotstyle_handle` is read and written in DWG (the CPSNID handle after CEPSNTYPE 3, which the reader skipped and the writer wrote as null) and DXF (`$CEPSNTYPE` 380 and `$CEPSNID` 390, neither read nor written before), so a drawing's current named plot style survives saving; the handle is protected from reuse, and a DWG write whose handle names nothing written falls back to ByLayer. `current_plotstyle_round_trips_dxf_and_dwg`, `dangling_current_plotstyle_falls_back_to_bylayer`.- **Civil plan production: the match line, view frame and pipe network band label groups read** - `AECC_MATCHLINE_LABEL_GROUP` (the application's `AeccDbMatchLineLabeling`), `AECC_VIEWFRAME_LABEL_GROUP` (`AeccDbViewFrameLabeling`) and `AECC_PIPENETWORKBAND_LABELGROUP` (`AeccDbPipeNetworkBandLabeling`) register as `CivilKind::Label`, and `match_line_label_group()` / `view_frame_label_group()` / `pipe_network_band_group()` read an existing record by its fields: the whole stored label-group record (`LabelGroupRecord`, the labels' key blocks carried verbatim — a match line label's `0x0D06D017` = 3, `0x0F001059` (no value form), the `0x0206D018` double, `0x0F001049` and `0x0D001058` = 1; a view frame label's `0x0D06D016` = 1 and `0x0F001049`), and the objects the class body's references name — the view frame group (`AECC_PLANPROD`, soft), the label collector style (hard), per label its view frame or its match line (a match line label names it across a null soft slot); the pipe network band group names its profile view (soft), hard 0, and per label its pipe or structure, with each label's station span read by `PipeNetworkBandGroup::station_ranges` (keys `0x02017835` start / `0x02017836` end; a structure label carries no span — a typed `None`). None of the three groups' records carries a station for the group itself. A record of another reference layout or whose reference count disagrees with its label count is refused with `None`. Corpus oracle (D013): `Plan Production-Plan Profile Sheets-Create.dwg` — 1 view frame label group (5 labels over the run's `VF - 1`…`VF - 5`) and 2 match line label groups (4 labels over the run's 4 match lines), the corpus census of the three classes names no other drawing. Capture oracle: the application's 2026-12-13 `L4` user-click pair (`VIEWFRAMELABELS_CAP_DIR` — no captured byte ships in the tree) — the save adds exactly one `AECC_VALIGNMENT_LINE_LABEL_GROUP` (377 tangent labels; the existing `label_group_record` grammar decodes it) and one `AECC_PIPENETWORKBAND_LABELGROUP` (11 labels over the network's parts, station spans contiguous along the view), and no other class count moves. Closes the label audit's "Matchline / view-frame label groups" read cell and registers the pipe network band class the audit's census had unregistered. Tests: `tests/rt_plan_prod_label_groups.rs`. (2026-12-13)- **Civil parcels: the captured site move mapped; the move stays a named gap** - the application's parcel move between sites (2026-12-13 user-click pair) rebuilds the moved parcel's record under the new site with a different class body, erases two further parcels of the source site in its re-solve, and stamps the new site's record with the creating user's name; `the_captured_site_move_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, and neither site renumbers. The move is not written — no typed input derives the solver's deletions or the user stamp.- **Civil parcels: the captured parcel erase mapped; the erase stays a named gap** - the application's parcel erase (2026-12-13 user-click pair) removes the parcel's record from the drawing entirely (no tombstone in the saved file), edits its member list in the site's record and flips two unnamed body bits of one shared lot line; `the_captured_parcel_erase_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, the node of the sites, the site's numbering counters and every surviving parcel record stand, and the captured drawing holds no label or table of the erased parcel. The erase is not written — the lot line's two bits are not derived from any typed input.
- **Civil plan production: the match line and view frame label groups written** - `add_view_frame_label_group(doc, group, layer)` and `add_match_line_label_group(doc, group, layer)` write a view frame or match line label group by rebuilding its decoded record (`ViewFrameLabelGroup` / `MatchLineLabelGroup`, PR #1297's readers): the stored label-group record carried verbatim, the references of the recorded layout (soft 0, soft 0, the view frame group soft, the collector style hard, per label its view frame soft and the group hard — a match line label names its match line across a null soft slot) and the class's `AeccImp*` first text. The form is a rebuild (the section band and note-form precedent): the settings' reference keys are session-allocated consecutive ids in the corpus records (`0x0F00B51F`–`B521`), so a from-scratch writer would invent ids the application's collector does not know. Refused with named errors: a view frame group that is not an `AECC_PLANPROD` entity, a style that does not resolve, a frame or match line count that disagrees with the label count, a frame that is not an `AECC_VIEWFRAME` entity, a match line that is not an `AECC_MATCHLINE` entity, a record whose labels carry overrides or nested labels, and a class run wider than its bytes. Proven bit for bit against the D013 corpus oracle (`Plan Production-Plan Profile Sheets-Create.dwg`, `ACADRUST_CIVIL_TUTORIALS_DIR`): all three records rebuild through the writers from their decoded values and the written, saved-and-re-read groups' class bodies, references and records equal their sources' bit for bit. The capture oracle (`VIEWFRAMELABELS_CAP_DIR`, no captured byte ships in the tree) pins the proofs' edges: the application's saved 377-label profile line group rebuilds through the existing entity writer with its class body bit for bit (its reference list carries the per-label pair with the kinds flipped — soft view, hard profile — plus one trailing soft view reference, an application variance the record body does not carry), and the saved 11-label pipe network band group writes through the band writer to the application record's structure — same labels, keys, values (the station keys within 1e-6; the slopes bit for bit), runs, lists, heads, ids, references and body length — but not to its bytes: the application's own labels vary their key order between labels and sit a few ulps off the recomputed stations, so no fixed writer form reproduces its bytes and none is claimed. Tests: `written_plan_prod_groups_read_back_bit_for_bit`, `the_capture_line_group_writes_bit_for_bit_through_the_entity_writer`, `the_capture_pipe_band_writes_to_the_application_record_through_the_band_writer`. (2026-12-13)

- **Civil plan production: the match line, view frame and pipe network band label groups read** - `AECC_MATCHLINE_LABEL_GROUP` (the application's `AeccDbMatchLineLabeling`), `AECC_VIEWFRAME_LABEL_GROUP` (`AeccDbViewFrameLabeling`) and `AECC_PIPENETWORKBAND_LABELGROUP` (`AeccDbPipeNetworkBandLabeling`) register as `CivilKind::Label`, and `match_line_label_group()` / `view_frame_label_group()` / `pipe_network_band_group()` read an existing record by its fields: the whole stored label-group record (`LabelGroupRecord`, the labels' key blocks carried verbatim — a match line label's `0x0D06D017` = 3, `0x0F001059` (no value form), the `0x0206D018` double, `0x0F001049` and `0x0D001058` = 1; a view frame label's `0x0D06D016` = 1 and `0x0F001049`), and the objects the class body's references name — the view frame group (`AECC_PLANPROD`, soft), the label collector style (hard), per label its view frame or its match line (a match line label names it across a null soft slot); the pipe network band group names its profile view (soft), hard 0, and per label its pipe or structure, with each label's station span read by `PipeNetworkBandGroup::station_ranges` (keys `0x02017835` start / `0x02017836` end; a structure label carries no span — a typed `None`). None of the three groups' records carries a station for the group itself. A record of another reference layout or whose reference count disagrees with its label count is refused with `None`. Corpus oracle (D013): `Plan Production-Plan Profile Sheets-Create.dwg` — 1 view frame label group (5 labels over the run's `VF - 1`…`VF - 5`) and 2 match line label groups (4 labels over the run's 4 match lines), the corpus census of the three classes names no other drawing. Capture oracle: the application's 2026-12-13 `L4` user-click pair (`VIEWFRAMELABELS_CAP_DIR` — no captured byte ships in the tree) — the save adds exactly one `AECC_VALIGNMENT_LINE_LABEL_GROUP` (377 tangent labels; the existing `label_group_record` grammar decodes it) and one `AECC_PIPENETWORKBAND_LABELGROUP` (11 labels over the network's parts, station spans contiguous along the view), and no other class count moves. Closes the label audit's "Matchline / view-frame label groups" read cell and registers the pipe network band class the audit's census had unregistered. Tests: `tests/rt_plan_prod_label_groups.rs`. (2026-12-13)

- **Civil catchments: the area label written** - `add_catchment_area_label(doc, catchment, style, layer, &NewCatchmentAreaLabel)` writes the application's Annotate-catchment label (`AECC_CATCHMENTAREA_LABEL`) from typed input: the create form is the application-added record's (the 2026-12-13 Grading-3 user-click capture; the test reads the captured drawing under `CATCHMENTLABELS_CAP_DIR`, no captured bytes in the repository) — the plain header (`0b010010`, `0x00FFFFFF`, zero guid), the one keyless label (the text is the label style's), the settings (the label-set key `0x0F00B590`, the words `69, 1`, the `0.0, 0.0, 1/12, 1/6` doubles, the stagger), the capture's 135-bit class run carried verbatim (the create form; the application recomputes the run's cached values on edit), the references (the catchment soft and hard, the collector style hard between them) and the texts (`AeccImpCatchmentAreaLabel`, three empty). Proven: the create form re-encodes the application record's class body bit for bit, and a label written through the writer, saved and re-read equals the application record's class body, references and texts bit for bit, reading back to its typed values. The three catchment family classes carry the class-table values the application's own save recorded (`AeccHydrology130`, proxy flags `0x37D`, entities). Refused with named errors: a catchment that is not an `AECC_CATCHMENT`, a style that is no civil record, an unknown layer, overrides (the recorded form carries none) and a class run wider than its bytes. Per-save churn the writer does not reproduce, by name: the application's save also adds 37 collector, 22 text and 3 line label styles of the pond/channel/turnout/underground-storage families, ~130 settings and class nodes, the catchment area group containers, a COGO point with its point-group records and two name-template nodes, and removes one `AECC_EXTRAPOLATE_SURFACE_OP_OBJECT` — the writer adds the label record and its references only. (2026-12-13)
- **Civil catchments: the label's style kinds covered** - the catchment area label's used style reads and the style catalog covers the catchment kinds: the capture's application-added label's collector style reads through `label_style` with its one text component (the composed property format `<[167776259(...)]>\P<[34029613(...)]>` — the catchment's name and hydrological properties — parsing into typed `LabelPart`s; no line, block, tick or arrow components), and `add_new_label_style` creates and reads back a style of each catchment kind the capture's two labels use (`CatchmentArea`, `CatchmentFlowSegment` — the kind keys `CAT_AREA`/`CAT_FLOWSEG`, the label-set chain keys `0x0F00B590`/`0x0F00B591` matching the records' settings keys). `the_used_label_style_reads_with_its_text_component` and `the_style_kind_catalog_covers_the_catchment_kinds` (tests/catchment_label_style_coverage.rs; read under `CATCHMENTLABELS_CAP_DIR`). (2026-12-13)
- **Civil catchments: the area label reads** - the catchment label family registers (`AECC_CATCHMENTAREA_LABEL` / `AeccDbCatchmentAreaLabel` and `AECC_FLOWPATH_LABEL` / `AeccDbFlowSegmentLabel`, both `CivilKind::Label`; the catchment itself `AECC_CATCHMENT` / `AeccDbCatchmentArea` as `CivilKind::Other`) and `catchment_area_label()` reads an existing catchment area label by its fields: the settings (the catchment label set's reference key `0x0F00B590`, the words `69, 1`, the anchor/weeding/stagger doubles `0.0, 0.0, 1/12, 1/6`, the stagger), the one keyless label — the label's text is its label style's, the record stores no keys and no text override — and the class's own 135-bit run carried verbatim (the #688 `guid` precedent). The labelled catchment (soft and hard in the handle stream) and the collector style (hard between them) are the record's references, not stored fields. The capture's one record (the application-added label of the 2026-12-13 Grading-3 user-click round; read under `CATCHMENTLABELS_CAP_DIR`) decodes, re-encodes bit for bit at its recorded position, and its catchment join verifies against the drawing; a record that stores another form is refused with `None` (not exactly one label, a key or id in the keyless node — the flow path label's keyed form, a node head of another form, a settings key block that is not the one reference key). The capture's census: the save adds the catchment (`AECC_CATCHMENT`, named "Catchment - (1)" in its texts), its two labels, a COGO point with its point-group records, the catchment area group containers, 62 label-style records of the pond/channel/turnout/underground-storage families and ~130 settings/class nodes, and removes one `AECC_EXTRAPOLATE_SURFACE_OP_OBJECT` — churn the reader does not read. (2026-12-13)
- **Civil parcels: the captured site move mapped; the move stays a named gap** - the application's parcel move between sites (2026-12-13 user-click pair) rebuilds the moved parcel's record under the new site with a different class body, erases two further parcels of the source site in its re-solve, and stamps the new site's record with the creating user's name; `the_captured_site_move_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, and neither site renumbers. The move is not written — no typed input derives the solver's deletions or the user stamp.
- **Civil corridors: the feature line labels read** - the records the application's corridor feature line labeling creates decode: `AECC_AUTO_CORRIDOR_FEATURE_LINE` (`AeccDbAutoCorridorFeatureLine`) registers (the writers' class table, entity, proxy flags `0x37d`) and `auto_corridor_feature_line_container`/`_edge`/`_name_code`/`_corridor`/`_style` read each extracted feature line — its own site container (`AECC_FEATURE_STYLE`, the record the capture created one of per feature line, the record its sole member), its site-topology edge, its name and corridor point code (the label's text; the keyed feature-line head form like the corridor extraction's `AECC_AUTO_FEATURE_LINE`), the corridor and the feature line style it names — and `auto_corridor_feature_line_vertices` reads the traverse the edge carries. The label itself is a general segment label (`AECC_GENERAL_SEGMENT_LABEL`) on such a record: the existing `segment_label`/`general_segment_body` readers decode it in the figure-attached form (ratio 12-segment traverse, revision 2, anchor point), and the stored anchor point equals the crate's traverse interpolation to the bit (the corridor extraction breaks curves into chords, so the linear branch is the one under test). `vertical_geometry_band_group()` reads the profile view's vertical geometry band label group the capture also gained (`AECC_VERTICALGEOMETRYBAND_LABELGROUP` — the band group family the section data bands share: seven labels with their keys, the settings words `69, 1`, band 2). Oracle: the 2026-12-13 corridor-label capture (the tutorial drawing Corridor-5a before/after the labels were added through the application's own commands; the census delta is exactly these three classes, 2 + 1 + 1 records, no other class count moves; tests read the pair under `CORRIDORLABELS_CAP_DIR`, no captured byte ships in the tree). (2026-12-13)

- **Civil parcels: the captured parcel erase mapped; the erase stays a named gap** - the application's parcel erase (2026-12-13 user-click pair) removes the parcel's record from the drawing entirely (no tombstone in the saved file), edits its member list in the site's record and flips two unnamed body bits of one shared lot line; `the_captured_parcel_erase_maps_what_the_application_changes` (read under `PARCELOPS_CAP_DIR`) proves each fact from the pair, the node of the sites, the site's numbering counters and every surviving parcel record stand, and the captured drawing holds no label or table of the erased parcel. The erase is not written — the lot line's two bits are not derived from any typed input.
- **Civil parcels: the area label's placed create form written** - `add_parcel_area_label(doc, labeled, style, alt, segment_index, fraction, position, layer)` writes the application's "Add Labels" parcel area label (`AECC_PARCEL_SEGMENT_LABEL`, state `0x20`, the 124-bit zeroed anchor run): the written record's class body, reference slots and texts equal the application's own area-label record bit for bit (the captured 2026-12-13 user-click pair; the test reads the captured drawing under `PARCELOPS_CAP_DIR`, no captured bytes in the repository). The shipped readers already decode the form (`segment_label`, `parcel_segment_label_place`); the unnamed non-zero anchor runs, the flipped state (`0x65`) and in-place moves stay refused/not written.
- **Civil general segment labels: the free-standing note form written** - `add_general_segment_note(doc, target, &note, style, alt_style, layer)` writes the note form of `AECC_GENERAL_SEGMENT_LABEL`, the free-standing (note) body the reader round mapped (`GeneralSegmentBody::Note`): the record is rebuilt from its decoded typed values — the ratio, the revision byte, the two anchor doubles, the anchor point and the carried runs (the 269/81-bit scaffolds, the body run behind the revision byte whose interior does not decompose into civil forms, the 174-bit tail; the `ClassRun` rule — never invented, never interpreted) — with the figure, itself and the two collector styles in the nine reference slots and the class text `AeccImpGeneralLabel`. The writer verifies what the reader proves: the target must be the `AECC_SVFIGURE` the record names (the corpus's 34 note records are all figure-anchored) and the ratio must resolve inside the figure's cached traverse. The anchor point is carried, not derived: the crate's bulge interpolation misses the application's on two of the corpus's arc-segment notes by one ulp, and a rebuilt record must equal its source bit for bit. Refused with named errors: a target that is not a survey figure, carried runs that are not the mapped widths (head 269, mid 81, body 99 + one of the five note run widths, tail 174), styles that are no civil records, an unknown layer, a ratio that does not resolve inside the traverse, and a ratio, anchor or anchor point of 0 or 1 (the bit writer's short BD forms are not the note reader's raw form). Proven against the D013 corpus: all 34 note records rebuild through the writer from their decoded values, and every rebuilt record's class body and text stream equal its source record's bit for bit, the saved-and-re-read file's record included. Stacks on the note-form reader PR (#1272). (2026-12-13)
- **Civil section views: the depth labels read** - `AECC_SECTION_VIEW_DEPTH_LABEL` (the application's `AeccDbSectionViewDepthLabel`, `CivilKind::Label`) registers and `section_view_depth_label()` reads an existing section view depth label by its fields: the stored label's four keys — two offset/elevation points of its section (offsets `0x0201D00E`/`0x0201D010`, elevations `0x0201D00F`/`0x0201D011`; the pairing is the records' observed structure, what the application measures between the two points is not on record beyond it) — its override block (two property values per record), the settings' one label-set reference key (`0x0F00B454`), the two words (124 and the anchor option 1), the four doubles, the stagger, and the class's own 135-bit run carried verbatim (the #688 `guid` precedent). The class's header form differs from the offset elevation labels' in its 3 trailing bits (`0b110` against `0b010`). The section view the label sits on (soft and hard in the handle stream) and its collector style are the record's references, not stored fields. The corpus's 3 records (Sections-Data-Band, all on one section view) decode, their joins verify against the drawing, and every record re-encodes bit for bit at its recorded position; a record that stores another form is refused with `None`. Closes the label audit's "Section view depth labels" read cell. (2026-12-13)
- **Civil parcels: the segment label's text override writes the label's text-style anchor — without it the application erases the label** - a defect fix against the segment label edit writer (#1249): a segment label whose text was overridden through `set_segment_label` lacked the TENTH reference slot — the hard pointer to its label text style — and the APPLICATION ERASES such a label when it opens the file (Civil 3D 2027: a crate drawing with one surviving overridden label opened and saved kept ZERO segment labels, every other entity intact; the acceptance leg's ACCEPT finding). The removal writer is exonerated: a file whose only delta to a pure rewrite is a create+remove cycle differs solely in `HANDSEED` (+1) and one derived header byte. The recorded application form (the labelcrud2 captures re-read): the base and drag records carry nine slots; the application-saved text-override record carries a tenth — a hard pointer to an `AECC_LABEL_TEXT_STYLE`, the first text style in the reference stream of the label's last hard style slot's collector style — which #1249 had stated as save churn ("a fresh anchor object's hard slot", the #1029 precedent) and not written; the acceptance leg falsifies that reading, the slot is part of the form. `set_segment_label` now appends it when the update carries the text property (id 44) and the record does not carry the anchor already — the derivation reproduces the capture exactly (C_C3's `0x3AF6`) — and a drag writes none (C_C2's form). Refused with named errors when the anchor is not derivable: the label's last hard slot is null or not a label collector style this crate reads, or the collector names no text style (the capture that would settle the choice where a collector owns several text styles is named in the message: an application save of a label whose overridden component's text style is not the collector's first). Proven in the application itself: three staged copies (create+remove only / unfixed override / fixed override) opened and saved by the application — the first keeps its label, the second's label is already erased at open, the third keeps it and the application's own re-save carries the derived anchor slot (0x299C) as its own; crate read-back of the saved copies agrees. Test: the capture proof asserts the override's reference slots equal the application's, tenth slot included — failing before the fix, passing after (under `LABELCRUD_CAP_DIR`, no capture byte ships in the tree). (2026-12-13)

- **Civil general segment labels: the free-standing note form read** - the third body form of `AECC_GENERAL_SEGMENT_LABEL` (`AeccDbGeneralLabel`) decodes: the free-standing note labels the 2026-12-12 label audit left as the survey drawings' 34-record residue (`GeneralSegmentBody::Note`, Survey-4D 17 and Survey-5B 17 — byte-identical between the drawings, one template). The body opens like the figure-attached form (head, state word 0x20, 269-bit scaffold, BD ratio, 81-bit scaffold, RC revision) but after the revision byte (0x03–0x05, against the attached forms' 0x02) carries a wider run — the 64-bit block, a 0x30/0x00 byte, the 27-bit gap and an inserted run of one of the corpus's five note widths {82, 84, 124, 168, 210} bits, constant within a width class and carried verbatim (the `ClassRun` rule) — and the mapped fields resume shifted by the run's width: the two anchor doubles (the (1/12, 1/6) pair), the anchor point, the 174-bit tail; the post-state body is 961 + w bits (the enumerated classification, no scan: a body of another size is not classified). The records keep the nine reference slots — the labeled figure in slot 2, the record itself in slot 4, the two collector styles in 7/8 — so a note label is a figure-anchored record the application renders as a static note text. Verified against the drawings: all 34 decode, every labeled handle resolves to its `AECC_SVFIGURE`, every ratio resolves inside the figure's cached traverse, and the stored anchor point equals the crate's traverse interpolation to the bit on all 18 straight-segment records — the 16 arc-segment notes bound the crate's bulge derivation to within one ulp (6 of the 8 per-drawing arc notes bit-exact under the shipped formulation; the application's expression order is not recoverable, and the reader carries the stored doubles verbatim). Census: 34 notes + the 46 figure-decoded attached records = the drawings' 80, no drift. (2026-12-13)
- **Civil section views: the offset elevation labels read** - `AECC_OFFSET_ELEVATION_LABEL` (the application's `AeccDbOffsetElevLabel`, `CivilKind::Label`) registers and `offset_elevation_label()` reads an existing offset elevation label by its fields: the offset along its section view's section (key `0x0201D009`, negative left / positive right of the centerline in the corpus's records) and the elevation at it (key `0x0201D00A`) — the stored label's two keys, one stored label per record (the shared label-group grammar; the net labels' one-label form) — its override block (one property reference per record), the settings' one label-set reference key (`0x0F00B453`), the two words (77 and the anchor option 1), the four doubles, the stagger, and the class's own 135-bit run carried verbatim (the #688 `guid` precedent). The section view the label sits on (soft and hard in the handle stream), its collector style and the label style are the record's references, not stored fields. The corpus's 12 records (Plan Production-Section Sheets-Create: two per each of six section views) decode, their joins verify against the drawing, and every record re-encodes bit for bit at its recorded position; a record that stores another form is refused with `None` (not exactly one label, a key beyond the class's own, a value key where the reference key sits, a class tag or header of another form). Closes the label audit's "Offset elevation labels" read cell. (2026-12-13)

- **Civil label styles: the in-place edit restores on a mid-write failure; the rename refusal names the id block** - two hardenings of `set_label_style` from the parcel lane's captures: a component rewrite that fails after an earlier component's rewrite succeeded now restores every already-written record (the all-or-nothing rule past the first write; until now the error propagated with the earlier rewrites standing), and a component rename's refusal names what the application's typed `General.Name` edit really stores — the named form's head takes a FRESH text id from the application's id block, session state ahead of the file: the captured rename (Civil 3D 2027, 2026-12-12, CV_NAME) took `0x80001c56` while the file-derivable next id is `0x80001bc6` (the label tree's keys and every component's id end at `0x80001bc5`; no key between them exists anywhere in the drawing's trees), so the id is not derivable from the file — the same session counter the new-style writer's keys named (#1208's gap, now measured for component text ids too). What lifts the refusal: a capture of a rename in a session freshly opened on the drawing, or the id block's live state. (2026-12-12)
- **Civil corridors: a region's targets rewritten in place** - `set_corridor_region_targets(doc, corridor, region, targets)` replaces the targets of one region (0-based across the baselines) of an out-of-date corridor: each target names a subassembly of the region's assembly, its parameter, its kind and its objects, as `add_corridor_with` takes them. The corridor is read from its definition and written again under its own handle with its own identifiers (surfaces, regions, baselines): the rewrite first writes marker identifiers in their place and reads the record's own bits where the markers land, and writing the definition with them must give the record back bit for bit before the new targets are written, so its regions, frequencies, added stations and surfaces stand; a corridor that does not come back is left as it was. `write_corridor` takes the identifier of each salt as a function for this (new corridors keep fresh ones). Refused with named errors: a record that is not a corridor or not one this crate writes again, built stations, regions locked to their alignments' geometry, a region past the corridor's, and a target whose subassembly is not one of the region's assembly or that has no objects (a surface target one surface). Not claimed: no application-saved edit of a corridor's targets is on record to compare with; the corridor stays out of date until the application rebuilds it. Test: `region_targets_are_rewritten` (DWG round trip). (#1161) (2026-12-13)
- **Civil alignments and profiles: elements rewritten in place, profiles and alignments removed** - `set_alignment_elements(doc, alignment, vertices, curves)` replaces an alignment's elements with the fixed lines and curves `add_alignment_with_curves` would lay through `vertices`, keeping its handle, name, layer, type, style, class keys, profiles, profile views and sample line groups; its companion feature style takes the new path in place (same handle, tag and name), and every station anchor (a profile's start, a station equation's, a design speed's) keeps its identifier and station and moves onto the new element there. `remove_profile(doc, profile)` writes the alignment again without the profile in its list and without its anchor, and takes away the profile, the helper records it owns and its companion; `remove_alignment(doc, alignment)` takes away an alignment with no profiles, views or sample line groups, with its companion out of its node (`remove_node_child`). Both write only an alignment this crate writes again bit for bit (`rewritable`), and a refused or failed rewrite leaves the records as they were. Refused with named errors: bad vertices or curves, a best-fit group (its regression cannot be rebuilt from vertices), an offset alignment, an alignment with superelevation curves, an alignment another alignment follows, an anchor past the new end, and a profile or alignment something else refers to (a profile view, labels, a corridor, a profile made from it). Not claimed: what samples the alignment (a surface profile's samples, a profile view's grid, a corridor's stations) is rebuilt when the application next opens the drawing; no application-saved edit of an alignment's elements is on record to compare with. Tests: `elements_are_rewritten_in_place`, `element_rewrites_that_cannot_stand_are_refused`, `profiles_and_alignments_are_removed`, `alignments_others_follow_are_not_removed` (DWG round trips). (#1155) (2026-12-12)
- **Civil profiles: the line label group's anchor value edited in place** - `set_valignment_entity_label_group_anchor(doc, group, value)` edits an EXISTING profile line or PVI label group's default dimension anchor value, the application's typed Properties edit (`ProfileLabelGroup.DefaultDimensionAnchorValue`, Civil 3D 2027, captured 2026-12-12: the tutorial Assembly-2a scratch copy's line label group 0.125 → 0.25, saved by the application itself). The capture's whole class-body delta is ONE bit — the value's own — and the app-saved baseline re-encodes exactly from its decoded fields, so the writer qualifies the record by the round pin (decode + bit-exact re-encode), re-encodes with the new value and re-puts it: the one-setting update equals the application's edited stage's class body bit for bit (proven under `PLABELS_CAP_DIR`, no capture byte ships in the tree) and the written file re-reads with the edited value. Accepts either class (the capture's pair is a line group; the PVI record shares the form and qualifies the same way — its edit is read-back-proven, not capture-proven). Refused with named errors: a handle that is not one of the two classes, a record that does not decode or does not re-encode, and a non-finite value. Not claimed: the anchor option (`DefaultDimensionAnchorOption`, no application-saved edit of it exists) and a value whose bit width moves (the re-encoded record reads back, but no application stage pins its exact form). (2026-12-12)
- **Civil parcels: where a parcel segment table sits** - `segment_table_anchor_points()` reads the two anchor points a `AECC_PARCEL_SEGMENT_TABLE` record's class stream stores as raw-form BDs — the points the application's table move (an entity transform) displaces. The map (Civil 3D 2027, the parcelstyle4 lane's move captures: one `TransformBy` displacement each on a scratch copy of the corpus's Survey-5b.dwg member table and Labels-5a.dwg area-table pair, saved by the application): the first pair sits at bit 190 of the record (the X raw BD, its Y 64 bits on at 254), the second pair at bit 1694; the move displaces both pairs by the exact move vector and touches nothing else — every other bit of the record and all reference slots stand, the unmoved sibling record reads identical, and nothing else of the drawing changes. The member form (Survey-5b's state-0x20 table) stores both pairs as full raw BDs and is read; the pair form (the Labels-* drawings' state-0x27 "area table") has its X fields at the same offsets but its Y fields in a compressed bit-double form the shared grammar does not decode (form `01` with a payload), so that form is refused — `None`, the unlock named. The member form stores further anchor pairs past the second (one per member row, at a 192-bit stride); their count is not on record, so those are not read (the unlock: an application-saved regenerate of a member table). No placement writer: the two move captures confirm the two pairs' positions, not the full point list a writer would have to displace. Tests (capture-gated, `PARCELSTYLE4_CAP_DIR`): the moved member table's anchors differ from the pristine record's by exactly the move vector on both pairs; the pair form refuses on the moved and the pristine record alike. (2026-12-13)
- **Civil parcels: the segment label's style reassignment writer** - `set_segment_label_line_style(doc, label, style)` reassigns the line label style of an EXISTING segment label record in place (`Label.LineLabelStyleId = …`), the one edit of the four label edits (drag, text override, style reassignment, delete) the sibling writers (#1249) do not cover. The captured form (Civil 3D 2027, 2026-12-13, one typed edit on a fresh scratch copy of a crate-created label 0x5422 on a Labels-Parcels copy, saved by the application): the restyle rewrites the record's reference slot the crate's reader surfaces as `alt_label_style` from one `AECC_LABEL_COLLECTOR_STYLE` handle to another and touches nothing else of the record — the class body re-encodes identically before and after (the same 1046 bits), every other reference slot, the state word and the lot-line attachment carry; the application's save churns the entity stream around the record (215 → 549 raw bytes), the #1029 save-churn precedent, stated, not written. (The reader's `label_style`/`alt_label_style` slot naming does not follow the application's line/curve naming — the application reads `LineLabelStyleId` from the reader's alt slot, and the same save shows the create writer's first collector argument landing in the application's curve slot; recorded, not changed.) The slot is located by its recorded value, never by position alone; the rewrite is all-or-nothing (the entity encodes in full before it replaces the record). Captured: the one-edit record's class body and every reference slot equal the application's restyled record's, the reader reads the new style back, and the edit survives a file round trip. Refused with named errors: a handle that is not in the drawing, a record of another class, a record that does not re-encode bit for bit or stores a different label count, a style that is not a label collector style record, and a record whose line-style slot is null (the capture that would lift that refusal is named in the message). Tests run under `PARCELSTYLE4_CAP_DIR` (no capture byte ships in the tree). (2026-12-13)
- **Civil parcels: the segment label edit and delete writers** - `set_segment_label(doc, label, &SegmentLabelUpdate)` edits the label of an EXISTING segment label record in place (`AECC_PARCEL_SEGMENT_LABEL` or `AECC_GENERAL_SEGMENT_LABEL` — the labels the application hangs off parcel segments, survey figures and feature lines, writable until now only as creates) and `remove_segment_label(doc, label)` deletes one. The captured forms (Civil 3D 2027, 2026-12-12, one typed edit per stage on fresh scratch copies of the tutorial corpus's Survey-5B.dwg, saved by the application): a drag (`Label.LabelLocation`) APPENDS the offset property to the label's own override block (id 0x02, set C0 0C, the offset as a type-9 point, the block's RC 24 → 32) with the record's reference slots unchanged; a text override (`SetTextComponentOverride`) adds the label a second override block (the text property id 0x2C beside the id 0x2A byte); the label's deletion (the label's own `Erase`) removes the record and nothing else changes — nothing names a segment label back. The update writer rewrites the shared label grammar's label over a qualified record — a segment label that decodes losslessly and re-encodes bit for bit and stores exactly one label, the form every recorded segment label stores — and carries the record's head, settings, class run, reference slots and texts verbatim. Captured: the one-edit updates equal the application's edited records — the drag's reference slots included, for they carry; the text override's save-appended fresh anchor slot is the application's churn, stated, not written (the #1029 record-level precedent) — and the written edits survive a file round trip. The removal equals the application's after-record (the file's entity set equal). Refused with named errors: a handle that is not a civil record, a record of another class, a record that is not one this crate reads or does not re-encode bit for bit, and a record that stores a different label count. Tests run under `LABELCRUD_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil alignment: the label group delete writer** - `remove_alignment_label_group(doc, group)` removes an EXISTING alignment label group (a station, minor station or geometry point group) from the drawing — the application's deletion of such a group (the group's own `Erase`), an operation no writer covered (groups could only be created, `add_alignment_label_group`, and edited in place, #1029's `set_alignment_label_group`). The capture (Civil 3D 2027, 2026-12-12, one typed `AlignmentStationLabelGroup.Erase()` on a fresh scratch copy of the tutorial corpus's Labels-Alignments.dwg, saved by the application) shows what the deletion leaves in the file: the group's record disappears — and the minor station group whose sibling reference slot names it disappears with it, a minor group being a derived record of its major that the application erases as a pair — while no other record changes and nothing needs repair, because a group names its alignment and label style and nothing names the group back except a minor's sibling slot. The writer reproduces that: the group and every derived minor qualify first — each must decode losslessly through the shared label-group grammar and re-encode bit for bit, and nothing is removed until every record qualifies (all-or-nothing) — then the minors and the group are removed. Captured: the writer's removal on the application's baseline equals the application's after-record (the file's entity set equal, every surviving label group's decoded record equal), and the same capture ladder's drag (`GetAt(0).LabelLocation`, a `0x0CC0` id-2 offset block on the label's own record) and text-override (`SetTextComponentOverride`, the id-0x2C text beside the id-0x2A byte) stages prove the update writer equal to the application's edited records field for field. Refused with named errors: a handle that is not a civil record, a record of another class, a record that is not one this crate reads, and a record (group or derived minor) that does not re-encode bit for bit. Not capturable through the typed API, named for the record: a single label inside a group cannot be deleted (group members are `LabelGroupSubEntity`, not database objects — no member-deletion member exists on the surface). Tests run under `LABELCRUD_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil profiles: the label group update and delete writers** - `set_valignment_label_group(doc, group, &ValignmentLabelGroupUpdate)` edits the labels of an EXISTING vertical-alignment label group in place — a station, minor station, geometry point, sag curve, crest curve, line or PVI group — and `remove_valignment_label_group(doc, group)` removes one, the two operations the application's typed API makes on these groups and that no writer covered (they could only be created, #724/#744). The captured forms (Civil 3D 2027, 2026-12-12, one typed edit per stage on fresh scratch copies of the tutorial corpus's Mass Haul-1.dwg, saved by the application): a text override (`LabelGroupSubEntity.SetTextComponentOverride`) writes the label's override block — words (0, 0), 2 bits 00, RC 8 × property count, the text property (id 0x2C, set C0 0C) beside the id 0x2A byte; a drag (`LabelGroupSubEntity.LabelLocation`) writes the offset block (id 0x02, a type-9 point); the group's deletion (the group's own `Erase`) removes the group's record and the minor station group whose last reference names it — a minor group is a derived record of its major, the alignment families' own captured rule (stage A1). The update writer rewrites the shared label grammar's labels (the nodes carried, the typed overrides written) over a qualified record — decoded losslessly and re-encoding bit for bit, its reference list the grammar's (soft 0, soft 0, profile soft, style hard, view soft + profile hard per label, the closing view, a minor's sibling) — and carries the record's settings, class run and references verbatim: the class run holds the group's interval, which the crate's reader does not read, so an interval/count edit is refused by name (the capture's increment 100 → 25 stage with its 68 re-laid rows is the named unlock), and the application's save adds each edited label an anchor pair after its own pair — a text edit's pair ends in a freshly allocated object — churn the writer does not claim (the #1029 record-level proof precedent). Captured: the one-edit updates equal the application's edited records bit for bit (the drag and the text override), the removal equals the application's after-record (the file's entity set and every surviving label group equal), and the count-changing re-lay refuses. Refused with named errors: a handle that is not a civil record, a record of another class, a record that is not one this crate reads or does not re-encode bit for bit, a reference list that is not the grammar's, and an update that does not match the record's label count. Tests run under `LABELCRUD_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil alignment: the label group delete writer** - `remove_alignment_label_group(doc, group)` removes an EXISTING alignment label group (a station, minor station or geometry point group) from the drawing — the application's deletion of such a group (the group's own `Erase`), an operation no writer covered (groups could only be created, `add_alignment_label_group`, and edited in place, #1029's `set_alignment_label_group`). The capture (Civil 3D 2027, 2026-12-12, one typed `AlignmentStationLabelGroup.Erase()` on a fresh scratch copy of the tutorial corpus's Labels-Alignments.dwg, saved by the application) shows what the deletion leaves in the file: the group's record disappears — and the minor station group whose sibling reference slot names it disappears with it, a minor group being a derived record of its major that the application erases as a pair — while no other record changes and nothing needs repair, because a group names its alignment and label style and nothing names the group back except a minor's sibling slot. The writer reproduces that: the group and every derived minor qualify first — each must decode losslessly through the shared label-group grammar and re-encode bit for bit, and nothing is removed until every record qualifies (all-or-nothing) — then the minors and the group are removed. Captured: the writer's removal on the application's baseline equals the application's after-record (the file's entity set equal, every surviving label group's decoded record equal), and the same capture ladder's drag (`GetAt(0).LabelLocation`, a `0x0CC0` id-2 offset block on the label's own record) and text-override (`SetTextComponentOverride`, the id-0x2C text beside the id-0x2A byte) stages prove the update writer equal to the application's edited records field for field. Refused with named errors: a handle that is not a civil record, a record of another class, a record that is not one this crate reads, and a record (group or derived minor) that does not re-encode bit for bit. Not capturable through the typed API, named for the record: a single label inside a group cannot be deleted (group members are `LabelGroupSubEntity`, not database objects — no member-deletion member exists on the surface). Tests run under `LABELCRUD_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil pipe networks: the labels written** - `add_pipe_label(doc, pipe, style, layer, &label)`, `add_structure_label(doc, structure, style, layer, &label)`, `add_spanning_pipe_label(doc, pipe, &members, style, layer, &label)` and `add_pipe_profile_label(doc, part, view, style, layer, &label)` write the record forms the four network label classes store (the forms all 52 application-saved records of the D013 corpus's carrier drawings carry — Pipe Networks-3B and -3C): the shared label grammar's header with the label's 16 residual bytes and the class's own run carried verbatim, the one label over the class's own keys (the part-item id key, the anchor fraction, a structure label's structure-relative anchor, a pipe profile label's profile-view edge flag and its carried drag), the settings with the label set's reference key and the `B, BS 0x04BE` close, with the parts the label marks, its label style and — a profile label — its profile view in the entity's reference list (a pipe or structure label names its part soft and hard; a spanning label's members ride soft; a profile label names the drawn part soft and hard and the view soft) and the class text `AeccImp*Label` (four texts, five for the profile labels). The four classes join the writers' class table (`AeccDb*Label`, `AeccNetwork130`, proxy flags `0x37d`, entities — the entries the carrier drawings' own class sections give). Proven against the application-saved records: all 52 corpus labels, written from their decoded typed fields onto a scratch drawing of the crate's own created parts, survive a file round trip, equal their source records' class bodies bit for bit, and read back with the source labels' typed values. Refused with named errors: a part, member or view that is not the class's own entity class, a style key that is not a reference key (`0x0F..`), a non-finite settings double or anchor, an anchor ratio that is not a fraction of the part, a pipe-shaped label without its part-item id, an unknown layer, and a class run that is not in the reader's own byte form (wrong byte count or bits past `run_bits` — a run the reader would read back as different bytes). (2026-12-13)
- **Civil label styles: the collection-creation ensure** - `add_new_label_style` no longer refuses a kind whose label collection the drawing lacks: the missing label roots and the collection of the kind's chain are created first, with the collection's default style, exactly as the application writes them around a first style of a kind — captured twice on Civil 3D 2027 (2026-12-12) with crate-written drawings the application itself saved: the labelempty round's stage D (unitless; the application created the parcel label root and its three collections with their three "Standard" defaults and seven default components around its parcel adds, and the alignment root with its collections around the alignment major-station add) and labelempty2's stage F (the units set to Feet; the application created the parcel structures with no adds at all, so the ensure's records stand alone against that capture). Every label root and collection of a drawing carries ONE record form (all 169 node records of the two drawings equal it bit for bit): the key, the children, the key-block runs `a828102000080808000203e20002c` / `046c8000c041e100016` around the two date keys, and a class run whose 60-bit unit window follows the drawing's `InsUnits` (`1f4fcd578e9269` unit-carrying — also the template drawings' form — `0222222222222c2` unitless); the labelempty2 GAP's "two class-run encodings" are this window, not a compression state, and the unnamed 14-bit field was its leading half. The default style is the kind's own new-style record at the default-style id `0x1e` without its name slot, its components as they are, and the collection names it in its default-style soft pointer while it stays the collection's first child (null once a style sorts before it — the hash-bucket order `add_node_child` implements, captured B and D). The unitless forms of the parcel and alignment major-station styles and components (captured in D; the earlier claim that only the point kind carries scaled constants was wrong — the D alignment record carries the unitless window too) are written when `InsUnits` is 0. All-or-nothing; a collection the drawing holds is left as it is. Known gap, named: the application has been captured materializing a whole group's collections — and, on opening, a drawing's whole label tree — where the writer creates the requested kind's chain only (the D stage's alignment root holds fifteen collections, the writer's one). Tests: every kind of `NewLabelKind` creates from a zero drawing, reads, and survives a save and reopen with the collection listing it (always on); the D stage's created styles, defaults, components and node records and the F stage's ensure-only records reproduce bit for bit against the captures, session strings masked, dates and writer handles mapped (env-gated). (2026-12-12)

- **Civil label styles: a record-ordered name lookup** - `label_styles_in_collection(doc, collection)` reads the styles a label style collection node holds, by name in the collection's own stored order, and `label_style_named(doc, collection, name)` resolves a name to its first entry there — the deterministic route to a style, replacing the record-name search a proof would otherwise run over the document's records: a drawing holds label styles of one name per label root (the tutorial drawing carries three named "Bearing over Distance" — the parcel root's line, the general and the alignment root's), each with its own component order and property ids, so a search picks one of them by process, a hash map's order reaching the output (the #1110 rule). Measured on the parcelstyle2 lane's captures (Civil 3D 2027, 2026-12-12): the label-style reader itself is already record-ordered — every collector's component order is identical across repeated parses in separate processes, the line collection's style's order stands across all six application-saved component stages and the application's own saved copy of the crate-written drawing, and it equals the application's own display order — the process-dependence the rounds observed was the search, not the reader. Tests: the collection's order and the name resolution always on; the order proofs under `LABELSTYLE_CAP_DIR`. (2026-12-12)
- **Civil profiles: the line and PVI label groups written** - `add_valignment_entity_label_group(doc, profile, style, view, layer, &EntityLabelGroup)` writes the two profile label classes the reader already decodes (`AECC_VALIGNMENT_LINE_LABEL_GROUP`, `AECC_VALIGNMENT_PVI_LABEL_GROUP`) from typed input, the keyed-label record form the corpus's application-saved records store: one label per tangent (line) or grade break (PVI — the start and end PVIs label their first and last tangent, an intermediate one names the tangents on both sides of its break, `label_entity_refs`), the settings (the per-kind label-set key `0x0F00B412`/`0x0F00B414`, the words `69, 1`, the anchor/weeding/stagger doubles — a PVI group's weeding 100.0 in every record), the class's own run carried verbatim (`EntityLabelGroup::new` is the Assembly-2a create form, its 125-bit run; a rebuilt group carries its drawing's recorded run — the corpus carries a shorter 61-bit form too) and the references `soft 0, soft 0, the profile soft, the style hard, per label the view hard and the profile soft` with the class text `AeccImpVAlignmentLineLabeling`/`AeccImpVAlignmentPVILabeling`. Proven against the application-saved records: the corpus's 19 records (10 line in 8 drawings, 9 PVI in 7 — Assembly-1b/1c, Assembly-2a/2b/2c, Mass Haul-1/2, Intersection-Edit-Vertical), which collapse to 7 distinct bodies, rebuild through the writer from their decoded typed values and equal their class bodies bit for bit (CI always-on pins; the full 19-record sweep runs under `ACADRUST_CIVIL_TUTORIALS_DIR`), and a written group re-reads with its class body equal to its source record's bit for bit. This closes the label audit's "profile line + PVI groups, create" row and with it the profile grade-break row: the corpus holds no separate profile grade-break class — the PVI groups are the grade-break records (the nearest read the audit already names), so no second class is registered. Refused with named errors: a profile that is not an `AECC_PROFILE`, a style or view that is no civil record, an unknown layer, a class run wider than its bytes, and labels with overrides or nested labels (no corpus record carries either). No edit writer: no application-saved edit of these two classes' records exists in evidence; the corpus's records carry no per-record stamps beyond the run the application recomputes on edit. (2026-12-12)
- **Civil pipe networks: the labels read** - the four pipe network label classes register (`AECC_PIPE_LABEL` / `AeccDbPipeLabel`, `AECC_STRUCTURE_LABEL` / `AeccDbStructureLabel`, `AECC_PIPE_PROFILE_LABEL` / `AeccDbPipeProfileLabel`, `AECC_SPANNING_PIPE_LABEL` / `AeccDbSpanningPipeLabel`, all `CivilKind::Label`), so their records decode through the shared label-group grammar (`label_group_record`, bit-exact re-encode) and `network_part_label()` reads each by its fields: the class (`NetworkLabelKind`), the part-item id key the pipe-shaped classes store (`0x0D00B038` — the reference application's constant `0x0800B174` in every record; the part itself is the entity's reference, not this value), the anchor as a fraction of the part's length (`0x02001026` — `0.5` the part's middle in every pipe plan and spanning pipe record, the profile labels' anchor along the profiled pipe, `0.0` in the structure records), a structure label's structure-relative anchor point (`0x09001055`, the origin), a pipe profile label's profile-view edge flag (`0x1A001063`) and its drag (the override blocks, typed), the settings' one label-set reference key (`0x0F00B43B` pipe-shaped, `0x0F00B43C` structure), the two words (71 / 77 and the anchor option 1), the four settings doubles, the stagger, and the class's own run carried verbatim (the #688 `guid` precedent). The classes' node heads and id lists differ and are pinned per class. The corpus's 52 records (Pipe Networks-3B and -3C: 22 pipe, 24 structure, 4 pipe profile, 2 spanning pipe — the audit's full census) decode, their reference joins verify against the drawing (a pipe label names the same pipe soft and hard, a structure label its structure, a profile label the profiled network part and its profile view), and every record re-encodes bit for bit at its recorded position. A record that stores another form is refused with `None`: not exactly one label, a nested label, a key block beyond the class's own keys or with another value type, a node head or id list of another form, a header long of the other form (`0x0800B174` pipe-shaped vs `0x00FFFFFF` structure), or a settings key block that is not the one reference key. (2026-12-12)

- **Civil parcels: the union, dissolve, piece removal and point pick proven** - the four parcel-edit operations that shipped without a test now carry one each (read-back against the writers' own created forms, file round trips included): `union_parcels` takes the joined parcels' parts (the joined records go, the lot lines stay, the union survives a save and reopen) and `dissolve_parcel_union` gives every part a parcel again numbered after the site's highest number, each keeping a label location; `remove_lot_line_piece` removes one piece of a crossed lot line (the surviving run rewrites the line's own record — `Ok(None)` — and re-bases its piece's station at the line's new first point, both now stated by the test); and `parcel_at` takes a parcel by a point inside it and none outside. (2026-12-12)
- **Civil label styles: the component values proven against application-saved stages, and the rewritten component's owner carried** - `set_label_style`'s component-value path (shipped with the edit-in-place writer, its values proven by read-back until now) is proven bit for bit against five one-setting edits the application's typed component API makes on the parcel line label style "Bearing over Distance"'s first text component (Civil 3D 2027, 2026-12-12, each on a fresh scratch copy of the tutorial corpus's Labels-Parcels.dwg and saved by the application: `Text.Contents.Value` re-worded, `Text.Height.Value` 0.0025 → 0.005, `Text.XOffset.Value` 0 → 0.001, `Text.Color.Value` ByLayer → ACI 30, `General.Visible.Value` true → false): for the height, offset, color and visibility edits the writer's rewritten component record equals the application's edited record exactly — the same changed bit runs with the same values, every other bit, reference and text carried — and the written file re-opens with the edited value. The contents edit is not claimed bit for bit: the application re-allocates the component's property id when it saves (its stage carries a fresh id), so the writer's composition is proven by its own read-back and file round trip; the application's acceptance of a crate-written component edit is on record (the app shows the written invisibility on exactly the edited component and flags nothing). Along the way one writer defect the stages exposed is fixed: a rewritten component's owner slot now carries the style's own handle, as the application's records do and the writer's own doc comment promised, instead of the style's owner (the label collection). Tests run under `LABELSTYLE_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil marker styles: the settings writer proven against an application-saved stage** - the marker style's read/write pair (`marker_style_settings`/`set_marker_style_settings`, which until now carried only a code-built read-back test) is proven against the application's own typed edit (Civil 3D 2027, 2026-12-12: the marker style "Basic"'s `MarkerSize` 0.1 → 0.03 on a scratch copy of the tutorial corpus's Labels-Parcels.dwg, saved by the application): the reader reads the captured value back, the writer's one-edit update of the application's baseline equals the application's edited record in the edit's changed bit runs with the same values, every other bit, reference and text carried (the stamp words and the last-modifier text are the writer's own slots — the application's typed edit carries its stored modifier, as the parcel style's stages show), and the written file re-opens with the written value. Tests run under `MARKERSTYLE_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil label styles: the from-nothing writer over all 60 kinds** - `add_new_label_style` now writes every label style kind the application's typed label-style tree offers: beside the five of the labelempty round (parcel line, curve, area, point, alignment major station), the 55 further kinds — the general line, curve, link, marker, note and shape collections, the other 13 alignment kinds (line, curve, geometry point, minor station, point of intersection, spiral, station equation, station offset, design speed, cant and superelevation critical points, tangent intersection, vertical geometry point), catchment area and flow segment, intersection location, match line left and right, the pipe plan-profile, cross-profile and cross-section kinds, the other six profile kinds, profile view station elevation and depth, the two projection kinds, sample line, the five section kinds, section view offset elevation and grade, structure, the four surface kinds, the three survey kinds and view frame — each from the application's created record for the kind (captured 2026-12-12 in one fresh application drawing that was saved, closed and reopened before 55 typed `LabelStyleCollection.Add(name)` calls, one style per kind, all successful). The writer's component paths extend to the kinds' other component records: a kind's radial line components (18 kinds carry them) and its text iterators (one plain, one over curves and spirals) are written as the kind's template carries them and refused any edit (no record of the application editing one on a new style exists), like the direction arrows; the string lists follow the kinds' recorded forms (anchor names, the collection defaults). The shared id block's scan walks all 60 kinds' collections. Proven against the capture: every written record's key block, class data and texts equal the application's created record's (the style's key is the writer's file-derivable next block key; the capture's session numbered its styles from a higher start — a session counter the file cannot carry, the round's named gap — so the style keys are compared as one constant offset, everything else bit for bit), every component record equals the application's in its id and all recorded bits, and every written style reads back through a save and reopen with the values the reader reports of the captured record. Always on (CI): every kind without its collection under the label node is refused by name, and the kinds the crate's own drawing carries defaults for (point, sample line, profile) write there; the five original kinds' capture proofs and refusals stand unchanged. (2026-12-12)
- **Civil pipe networks: the structure part size update writer** - `set_structure_part_size(doc, structure, "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)])` sets an existing gravity structure's part to a catalog size of the structure's own family, the application's same-family `SwapPartFamilyAndSize` edit (Civil 3D 2027, one typed swap captured on a scratch copy of a tutorial pipe network: a 44 x 6 x 37 inch Concrete Rectangular Headwall to the 56 x 6 x 37 inch size): the record's part-definition reference names the size's definition — ensured by the same construction `add_structure_of_size` uses, keyed by family id and size fields, and reused when present — and the record's second carrier text becomes the family's name. The captured swap rebuilt nothing else: the structure record keeps its length, its head, insertion point, axes, part data and cached place outline bit for bit, and this writer carries them (the application recomputes the cached place outline from the insertion point when it opens the drawing, the create path's own rule — the capture's own rewrite of that cache is named, not claimed). All-or-nothing: the size's definition is ensured and the expected record form written on a copy of the drawing must read back exactly as intended before anything is written on the drawing, and a failed landing restores the record's own bits; a size that is already the structure's writes nothing. Refused with named errors: a structure whose record does not read as a structure or does not re-encode, a family with no structure record, a field that is not one of the family's size fields, a value the catalog does not list, a size the catalog rejects, and a part definition that names another family (`Catalog_PartName`). Captured: the one-edit update equals the application's edited record in every carried bit — the record's rewritten-span bits excepted — and the ensured definition's catalog fields equal the application's value for value. (2026-12-12)
- **Civil label styles: the edit-in-place update writer** - `set_label_style(doc, style, |s| { ... })` writes the edit closure's settings and component values over an EXISTING label style in place — the application's typed Properties edits (`LabelStyle.Properties.*`), which no writer covered (styles could only be edited as copies). The style keeps its component set (every component of the source, in its order, values only — a component added, removed or reordered is the copy writer's `add_label_style`), its name, its texts, its stamps and its component records' heads and owners; only components whose values changed are rewritten; a zero-change edit writes nothing; a failure restores everything already written (all-or-nothing past the first record). Each kept component keeps its name, and the writer refuses a text anchor point off the record's stored byte (-4..=251) and a null handle (0) where a handle setting reads `None` (0 reads back as the defaults' value). Captured against Civil 3D 2027 (2026-12-12) with the application's own typed edit saved by the application itself — the parcel line label style "Overall Distance and Bearing"'s visibility, `Properties.Label.Visibility.Value = false` — the one-edit update equals the application's edited collector record bit for bit (the one mask bit, every other bit, reference and text carried), and the written file re-opens with the edited value; the writer's component-value path is proven by read-back (the copy writer's own component forms) and awaits its own application stage. Not claimed: adding, removing or reordering components in place, and the application's Style Editor dialog saves (its stamp behavior is not captured; the typed API leaves the stamps as the record carries them). Tests run under `LABELSTYLE_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)
- **Civil label styles: the from-nothing writer's unitless forms** - the created-style records of the point kind carry the application's unit-scaled default constants (`InsUnits` 0: the offset/gap constants of the style's class and of its three text components, and one contents code one lower) — the labelempty round's named 32-bit gap, now mapped and written: the writer selects the kind's recorded unitless forms by the drawing's own `InsUnits` and reproduces the unitless capture (the acadrust-written minimal drawing the application added its point style to) bit for bit with no edits, while every unit-carrying drawing keeps the metric forms — decided by capture, the same kind's records captured in a Feet drawing equal the metric ones bit for bit (`InsUnits` Feet set in the capture's transaction; the point and general-note styles' style and component records, key blocks, texts and read-backs all equal). The other 59 kinds' records carry no scaled constants (their unitless capture equals the metric forms). (2026-12-12)
- **Civil alignment: the tangent and curve labels written** - `add_alignment_element_label(doc, alignment, style, layer, &AlignmentElementLabelGroup)` writes the per-element alignment label classes' record form from typed input: which element kind the label labels (a tangent label on a line element, a curve label on an arc element — the element id named in the alignment's own design and checked against it), the anchor ratio in [0, 1], the overrides carried (the dragged form's offset block), and the carried parts (the 16 header bytes and the class's own 135-bit run — heap residue and cached data the application re-lays on its save, the #724 rule; a created label gets 16 zero bytes and the class's most common recorded run, Labels-2b). All 103 application-saved corpus records (71 tangent, 32 curve, including the 28 dragged) rebuild through the writer, survive a file round trip, and equal their source records' class bodies bit for bit. Refused with named errors: a ratio that is not a fraction of the element, an element the alignment does not hold or of the other kind, an unknown layer, a non-alignment parent, a style that is no civil record, and a class run wider than its bytes. (2026-12-12)
- **Civil section views: the grade label group create writer** - `add_section_grade_break_label_group(doc, view, section, style, layer, &group)` writes a section view grade label group from typed input, the record form all 265 application-saved records of the D013 tutorial corpus's five section-view drawings store (53 in each): the shared label grammar's header with the group's 16 residual bytes, an empty label list (the application generates the grade-break labels from the section — a record stores none), the settings with the label set's reference key, the class's own run and the `B, BS 0x04BE` close, with the section, the label style and the section view in the entity's reference list (`soft 0, soft 0, the section soft, the style hard, the view hard`) and the class text `AeccImpSectionGradeBreakLabeling`. Proven against the application-saved records: the 53 groups of Sections-Grade-Label, written from their decoded fields (guid and run carried), re-read field for field, survive a file round trip, and every written record's class body equals its source record's class body bit for bit; the written form re-encodes bit for bit on re-read. Refused with named errors: a view that is not an `AECC_GRAPH_SECTION_VIEW`, a section that is neither an `AECC_SECTION` nor an `AECC_SECTION_CORRIDOR`, a style key that is not a reference key (`0x0F..`), a non-finite settings double, a class run that is not in the reader's own byte form (wrong byte count or bits past `run_bits` — a run the reader would read back as different bytes), and an unknown layer. The class table entry the reference application gives the class (`AeccDbSectionGradeBreakLabeling`, `AeccLand130`, proxy flags `0x37d`, an entity) is recorded from the corpus drawing's own class section. No update writer: no application-saved edit of the class's record exists in evidence — the application edits the group's label style object and regenerates the record's labels from the section, and every corpus record carries the same settings, so no edited form is derivable. (2026-12-12)
- **Civil section views: the grade label group reader** - `section_grade_break_group()` reads an existing section view grade label group (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`, the application's `AeccDbSectionGradeBreakLabeling`, one record per section view naming where its labels show grade breaks) by its fields: the settings' label-set reference key (`0x0F00B451` in the corpus's records — a per-label-set id the reader carries as the record stores it), the two words (69 and the default dimension anchor option), the four doubles (the anchor value, the weeding and the two stagger line heights), the label stagger, the anchor (option 1, above the labelled point, at value 0 — via `dimension_anchor()`), and the class's own 61-bit run carried verbatim (the #688 `guid` precedent). The record's labels, section, label style and section view are not stored fields: all 265 records of the D013 tutorial corpus's five section-view drawings (53 in each of Sections-Grade-Label, Sections-Data-Band, Plan Production-Section Sheets-Create, Earthworks-1 and Earthworks-2) store the label list empty — the application generates the labels from the section when it lays the view out — and name the rest in the record's handle stream. Every record decodes losslessly through the shared label-group grammar and re-encodes bit for bit; a record that stores labels (a form the corpus carries none of), a settings key block that is not the one reference key, or a class tag or header of another form is refused with `None`. The class is registered in the Civil entity table (`CivilKind::Label`), so the generic label-group accessors (`label_group_record`, `label_dimension_anchor`) read it too. (2026-12-12)
- **Civil alignment: the tangent and curve labels read** - the two per-element alignment label classes register (`AECC_ALIGNMENT_TANGENT_LABEL` / `AeccDbAlignmentTangentLabel`, `AECC_ALIGNMENT_CURVE_LABEL` / `AeccDbAlignmentCurveLabel`, both `CivilKind::Label`), so their records decode through the shared label-group grammar (`label_group_record`, bit-exact re-encode) and `label_element_labels()` reads what each label names: the parent alignment's element id (key `0x0100D61E`, the application's 1-based element numbering — a tangent label names a line element, a curve label an arc element) and the label's anchor position as a fraction of that element's length (key `0x0200D61D`, the geometry point groups' begin/end flag key). The corpus's 103 records (71 tangent in 14 drawings, 32 curve in 8) decode, re-encode bit for bit, and every label's element join verifies against its alignment's own elements. (2026-12-12)
- **Civil label styles: the new-style writer** - `add_new_label_style(doc, kind, name, edit)` writes a label style of a kind WITHOUT a source style to copy: the record the application's own typed label style collections write for `LabelStyleCollection.Add(name)` — parcel line, parcel curve, parcel area (`LabelStyles.ParcelLabelStyles.*`), point (`PointLabelStyles.LabelStyles`) and alignment major station (`AlignmentLabelStyles.MajorStationLabelStyles`) — from the kind's recorded template (the application's record form: key-block runs around the two FILETIME keys written as the time of writing, the class data with the settings `edit` gives, the collection's next style id in the application's shared 0x80001400 block, and the kind's default text components, the parcel line's direction arrow included, written with the values `edit` gives). Captured against Civil 3D 2027 in three independent drawings (a tutorial copy that holds parcel label styles, the application's own new drawing, and an acadrust-written minimal drawing whose parcel label collections do not exist yet): the written records equal the application's created styles bit for bit — key block, class data, texts and every component record — in all fifteen captured records, with the A and D stages' typed differences (label property codes of the contents, unit-scaled component geometry) passed as the edits, and each written style reads back through a save and reopen with the written values. The defaults are the application's metric forms; the unitless D drawing's own point style carries unit-scaled offset constants in the style's class data (32 bits from `x_offset` to `gap`) that are typed in no setting and are the round's named gap. Refused with named errors: an empty name, a drawing without the kind's label root or collection under the label node (the first-style collection creation is stage D's own record, not written), a name the collection already holds, a changed component set (adding, removing or reordering a new style's components is not on record), an edited direction arrow, a re-anchored component, and line, block, tick or iterator components on a new style. (2026-12-12)
- **Civil parcel styles: the settings writer proven against application-saved stages** - the untested pair `parcel_style_settings`/`set_parcel_style_settings` (and with them `add_new_parcel_style`, which writes through it) now carries the proof the rest of the writers ship with: five single typed edits of the parcel style "Phase 1" captured on Civil 3D 2027 (2026-12-12), each the application's own typed API edit (`PatternFillDistance` 5 → 7.5, `ObservePatternFillDistance` false → true, `NameTemplate` re-worded, the plan `Segments` display color ByLayer → ACI 30, the plan area-fill hatch scale 1.75 → 2.0) on a fresh scratch copy of the tutorial corpus's Labels-Parcels.dwg and saved by the application itself. The reader reads every captured stage's value back; the writer's one-edit update of the application's baseline equals the application's edited record in the edit's changed bits (the same runs, the same values), every other bit, reference and text of the record, and through a file roundtrip. Measured along the way: the application's typed style edit changes only the setting's own bits — its stamp words (keys `0x1600101F`/`0x1600101E`) and its stored last-modifier text stand, so the writer's `user`/`now` values are its own recorded contract and the bit comparison names them as the writer's slots. Not mapped, named for a later capture: one corpus record (`AECC_PARCEL_STYLE` handle whose name text is empty) decodes with the whole collection's style names in its string stream and reads another style's name as its name template — a string-stream form the key-index reader does not resolve. Tests run under `PARCELSTYLE_CAP_DIR` (no capture byte ships in the tree). (2026-12-12)

- **Civil pressure networks: remove a part, split a pipe** - `remove_pressure_part(doc, part)` removes a pressure pipe, fitting or appurtenance: each part one of its ports meets gets that port open again (`BL -1`, no part reference), and the network record no longer lists it. `split_pressure_pipe(doc, pipe, at)` splits a straight or curved pressure pipe at its point nearest `at` in plan, at the elevation its grade gives there, into two pipes of its size (a curved pipe into two arcs of its circle) that keep its ends' connections, so a tee can be placed and connected at the split. The pipe itself is removed, so the two pipes are named afresh in the network. Refused with named errors: a handle that is not a pressure part (or pipe), and a split point whose nearest point is an end. (#1156) (2026-12-12)
- **Civil profile views: the view's own style reassignment update writer** - `set_profile_view_style(doc, view, style)` assigns an existing profile view another existing profile view style, the application's style-picker edit (Civil 3D 2027, one reassignment captured on a scratch drawing: a view from the "Major Grids" style to "Full Grid", stages b→c of the same capture set the bands writer #1151 verified on): the view's style reference is the edit, and the record's graph follows the style's grid — the automatic range re-pads the data extent with the style's paddings measured in its axes' major tick intervals (`padding × major interval` per side, the policy `default_range` applies for the default style, its margins 2 × 100 and 2 × 10), the title's y offset follows the style's title offset in both its slots (the head's and the graph tail's), and the vertical scale follows the new style's exaggeration where it followed the old one (the rule of #1152's writer). The record's other contents stand: its graph-key order (the application's save alternates the last two keys save by save — both orders captured on both sides of the edit — so the record keeps its own order), its band rows and intervals, its graph's bit runs and axis-title pieces (the captured styles' axis titles and tick sizes agree), and its bands' label groups (a re-styled band re-lays its group in the application; the drawing re-lays the labels when it reopens, the rule of #1151). The record qualifies whole before anything is written; a reassignment of the style the view already carries re-encodes the record unchanged. Refused with named errors: a view or style this crate does not write or read, a null style, a view on a hand-set station or elevation range, a view whose title offset does not follow its current style, a non-finite range or scale, and a reassigned range that would not read back (lo below hi, positive scale). Not mapped (refused by name): a style whose title text, text height or border gap differs (the record's title text pieces and the value beside the title offset stand — the captured pair shares all three, and the application's save re-lays nothing this crate can verify there), a style whose axis titles differ, and a style that runs its stations right to left. (2026-12-11)
- **Civil survey figures: the vertex plan-move update writer** - `move_survey_figure_vertex(doc, figure, index, x, y)` moves one vertex of an EXISTING straight 2D survey figure to a new planar position — vertex `index` in the figure's read order — the way Civil 3D 2027's plan grip drag does. Both records the edit lives in are rewritten: the class-739 curve-cache satellite carries the moved node (its `BD x`/`BD y` re-encoded in place, same-width enforced, the edge word's edit mark `0x800` set, the surviving vertices re-marked — mid `0x812` → `0x832`, the record's last `0x802` → `0x822`, second-face words 2 → 3 — and the faces re-created, the marks the point-insert edit carries) and the figure record's traverse cache is re-synced to the satellite's node values (the application's own after-edit form: every entry re-encoded in the figure's read order, the few-ulp-off display values replaced; head, context, count word and trailer carried — this edit route moves no per-figure stamp), and the graphic is recomputed from the moved nodes' bbox by the flat rule the create writer reproduces bit for bit (the captured drag stays inside the box and the graphic is bit-identical). The mapping of the figure's read order onto the satellite's stored order is read from the record itself — every traverse entry must match exactly one satellite node within the shared solved-point tolerance (the capture's traverse runs one past the satellite's chain; a create-form figure's runs level with it) — and the moved node entry is the chain entry carrying the stored vertex's own node id, its carried coordinates confirmed against the stored vertex before anything is patched. All-or-nothing past the first write: the satellite is written first and restored to its own bits if the figure record's write fails. Captured against Civil 3D 2027 with the application's own grip drag saved by the application itself: the one-edit update equals the application's edited satellite class body, figure class stream and graphic bit for bit. Refused with named errors: a figure record of another form (not the straight 2D form this crate writes), no curve-cache satellite or one the display-style slots do not point at, a curved figure (the recorded save-drop wall), a satellite of another edit state (a move on an edited satellite is not recorded), a traverse cache that does not track the satellite's vertex order, an index past the last vertex, a figure of fewer than two vertices, non-finite coordinates, and a field whose re-encoding would change its carried bit width. (#1039) (2026-12-11)

- **Civil survey figures: the point-delete bounds mapped on deletes in a row** - five further stages of the application's own non-modal `DeletePIPoint` on the same figure (each a fresh copy of the previous, saved by the application itself; 8 → 7 → 6 → 5 → 4 → 4 live points) map what a second delete really is: the one-edit update from the create form stays bit-for-bit the application's own record (stage1, and the 2026-12-08 stage), but the later forms are not the positional unlink — a deletion that self-intersects the surviving ring gets the crossing point inserted twice under the next node id with the graph re-faced (stage2: node id 8 twice at flags `0xc30`, faces [1,4,5]); a later delete collapses that back to the simple form consuming one more face id (stage3); a delete on a hole-y simple form follows the record's own ids and counters EXCEPT the outside face's loop entry, which the save re-selects (stage4: (1,1) → (1,0) — six samples admit no rule); and a no-op deletion whose save still re-orders the face list (stage5: [1,7] → [8,1]) shows that list is the container's hash order. So `delete_survey_figure_point` reads its qualification from the record (`Topology` now exposes each face's flags word, `face_flags`) and gains two named refusals backed by the captures: a deletion that would self-intersect the surviving ring (the application's own record for it is the rebuild form, which the writer must not fake positionally), and a satellite an earlier delete left with holes (the application's re-selected loop entry and re-ordered face list are bookkeeping the record does not determine — the captures name what a lift needs). (2026-12-12)
- **Civil pipe networks: the pipe part size update writer** - `set_pipe_part_size(doc, pipe, "12 inch Concrete Pipe")` sets an existing pipe's part to a catalog size (`network_pipe_sizes`) of the pipe's own family, the application's same-family `SwapPartFamilyAndSize` edit (Civil 3D 2027, one typed swap captured on a scratch copy of a tutorial pipe network: an 18 inch Concrete Pipe to the 12 inch size): the record's part-definition reference names the size's definition — ensured by the same construction `add_pipe_of_size` uses, keyed by family id and catalog row, and reused when present — the carrier's description text becomes the family's name ("Concrete Pipe" in the capture), and both end Zs are lowered by half the inner-diameter change (`(old − new) / 24` feet, exactly 0.25 feet for 18 → 12 inch) so the inverts stand and the slope and plan length do not move. All-or-nothing: the size's definition is ensured and its inner diameter read on a copy of the drawing, the expected record form written there must read back exactly as intended, and only then is anything written on the drawing; a size that is already the pipe's writes nothing. Refused with named errors: a pipe whose record does not read as a pipe or does not re-encode, a size of no such name, a part definition that names another family (`Catalog_PartName`) or keeps no readable `PipeInnerDiameter`. Not claimed: the network record's cached per-part data (10 bits of it moved in the capture, the application rewrites it on its own save) and a structure's part family or size swap — the capture's Eccentric → Concentric Cylindrical swap rebuilds the structure's whole part record in the application's own form (the record grows by 500 bits, two texts join its stream), a form this crate's structure records do not take. (2026-12-11)
- **Civil survey figures: the point-delete update writer** - `delete_survey_figure_point(doc, figure, index)` deletes one vertex of an EXISTING straight 2D survey figure the way Civil 3D 2027's non-modal `DeletePIPoint` does (the application's own recorded form; the insert route is its modal Traverse Editor and stays unwritten). The application's save keeps the figure record's class stream verbatim — the 2D traverse cache stays the pre-delete cache, the display cache the figure reads back, stale by the application's own recording — and carries the edit in the graphic-image bbox rectangle (the quantized bbox of the remaining vertices) and in the class-739 curve-cache satellite, where it does not renumber: it unlinks the deleted node (the chain keeps the surviving nodes' original ids, the deleted id stays a hole, the next-free id stays), removes the stored-vertex entry, sets the edge word's edit bit (`0x1_0031` → `0x1_0831`, the bit the elevation edit sets; set, never cleared), re-marks the surviving vertices' flags (`0x812` → `0x832`, the last vertex's `0x802` → `0x822`) and re-creates the second face under the next id with its loop entry at the last surviving half-edge (every stored vertex's second-face reference follows it), the first face's flags `0xE` → `0x6`. The writer reproduces that form (`write_deleted_curve_cache_fields`): the figure record is re-put with its own class bits, references and texts verbatim plus the fresh bbox graphic; both records qualify first — the figure as the straight 2D form (which pins the satellite to the create form's contiguous ids, so the deleted id and the face bookkeeping are determined), the satellite as the figure's tied curve cache with every bulge zero — and nothing is written on a refusal (all-or-nothing). Captured against Civil 3D 2027 with the application's own edit saved by the application itself (a staged `DeletePIPoint` on a scratch drawing): the one-edit update equals the application's edited satellite class body, figure class stream and bbox graphic bit for bit. Refused with named errors: a figure of another form (3D, described 3D, database-projection), a figure with no curve-cache satellite or one its display-style slots do not tie to, a curved figure (the arc write route stays a recorded wall), an index past the last vertex, a deletion that would leave fewer than two vertices. Not claimed: the application's save also rebuilds the figure's derived records (it re-creates the satellite's grading-linked record under a new handle and re-points the satellite's grading-linked reference slot, a churn the drawing's own elevation-edit stage shows is delete-specific) — the writer keeps the satellite's references as the record carries them. (#1039) (2026-12-11)
- **Civil profile views: the style content update writer** - `set_profile_view_style_vertical_exaggeration(doc, style, exaggeration)` sets an existing profile view style's vertical exaggeration, the application's style content edit (`GraphStyle.VerticalExaggeration`) captured against Civil 3D 2027 with the application's own typed edit saved by the application itself (the tutorial drawing's 'Major Grids' style, 10 → 5): the edit is the style record's stored exaggeration number, and every view on the style whose stored vertical scale is the style's old exaggeration — a scale the view has not set by hand — is re-saved with the new one, the way the application's save carried the edit into its view (the captured view's frame reads the new scale). The style record is patched in its own bytes (a zero-change update is the identity in memory; the application's save additionally re-orders its settings keys, its save form, not claimed), every view and the style qualify before anything is written, and the style's other settings and the views' other contents stand. Refused with named errors: a handle that is not a profile view style this crate writes, a style whose settings do not read, a view on the style this crate does not write, and a non-finite or non-positive exaggeration. (2026-12-11)
- **Civil mass haul: the balance-point update writer, stamp-less form** - `set_mass_haul_balance_points(doc, line, &[(station, adjustment)])` stores the move of one balance point in an existing line's record the way the application's Mass Haul Balancing save writes it WITHOUT the balancing stamp: the balance list `BL 1, BL count, the entry, BL 1` (a later entry would sit behind a `BL count` echo) under the create path's head flag `[00][BL 0]`, the rebalanced display curve (`balance_display_curve` over the record's own stored curve, bit-exact), the display-count closing rows of both vertex tables and the display extrema, with the stored curve, free haul, GUIDs, references and texts carried. Proven against one application capture (Civil 3D 2027, 2026-12-11: the same first balance edit repeated in a fresh session on an identical copy of the starting drawing — the application itself stored the stamp-less form): the written record equals the capture's record in all 41,590 class-body bits except the record's per-save word at bits 68..102, which the application rewrites on every save and the writer carries unchanged, as the merged site-name writer carries its per-save stamps; the comparison is equal-but-that-word, never claimed bit-exact. The record qualifies first, all-or-nothing: every field must decode to the create-path grammar, and a record that already holds a balance entry must carry exactly its own balance display. `mass_haul_balance_points(doc, line)` reads the entries back. Refused with named errors: a record carrying the balancing stamp (`[01][BL 2]` + the 135 opaque bits — no capture shows what a later save keeps of a carried stamp, so the stamped lineage of the 2026-12-08 capture stays outside the writer and its stamp is not decomposed, §3q" of docs/civil-write.md), two or more balance entries (only captured stamped), an argument that is not exactly one finite pair, a balance station outside the stored curve, texts that are not the create path's four slots, and every qualification mismatch. Not claimed: the per-save word (carried), the drawn graphic's rebalance (the record's proxy graphic is carried; the application redraws it), and a save-and-reopen proof in the application, which is the remaining gate. (2026-12-11)
- **Civil survey figures: the point-insert update writer** - `insert_survey_figure_point(doc, figure, index, x, y)` inserts a new planar vertex into an EXISTING straight 2D survey figure at stored position `index` — between the stored vertices `index - 1` and `index` — the way Civil 3D 2027's `InsertPIPoint` Traverse Editor does. The edit lives in the figure's class-739 curve-cache satellite, and the writer emits it as a typed bit splice of the record's own carried body: the node list's chain is re-pointed at the new node (the predecessor's trailing id, same-width re-encoded), the new node entry (the typed point in the writer's own BD form, the closed tag, the predecessor's old trailing verbatim) and the new stored-vertex entry (flags `0x832`, second-face word 3) are spliced in at `index`, the surviving entries are marked (mid flags `0x812` → `0x832`, the record's last `0x802` → `0x822`, second-face words 2 → 3), the edge word's edit mark `0x800` is set, the face list's next-free id is bumped and the bounded face is re-created under the carried free id with the first face's flags word `0xE` → `0x6` — every other bit, the references (the site-face slot before the kept one cleared, the recorded edit's churn apart) and the texts carried. All-or-nothing: the body is walked structurally, every patch width-checked and the whole new body built before the one record is written. Captured against Civil 3D 2027 with the application's own Traverse-Editor insert saved by the application itself: the one-edit update equals the application's edited satellite bit for bit, its cleared reference slot and kept slot included. Named residue (not re-laid): the application's insert also re-encodes the tail of the figure record's per-figure block — the only figure-record delta the capture pair shows, 37 moving bits confined to class-stream bits [373,436) — a stamp that is not a function of the typed input (the delete and elevation routes leave the record untouched; one before/after pair does not determine the re-encoding), so the writer leaves the figure record (whose traverse cache the insert leaves stale and whose bbox graphic an inside-the-box insert does not move) as the record keeps it and states the residue rather than inventing it. Refused with named errors: a figure record of another form (not the straight 2D form this crate writes), no curve-cache satellite or a satellite the display-style slots do not point at, a curved figure (the recorded save-drop wall), a satellite of another edit state (flags or second-face words off the recorded pre-edit form — an edit on an edited satellite is not recorded), index 0 (the node-list head bookkeeping the capture does not pin) or past the last vertex (appending at the terminator is not written), a figure of fewer than two vertices, non-finite coordinates, and a field whose re-encoding would change its carried bit width. (#1039) (2026-12-11)

- **Civil pipe networks: the pipe slope update writer** - `set_pipe_slope(doc, pipe, PipeSlope::Rise(0.02))` edits an existing pipe's slope in place the way the application's `SetSlopeHoldStart` does: the start end stands and the end's Z is recomputed to `start Z + rise × plan length`, bit-exact against the captured edit (Civil 3D 2027, one typed edit on a scratch copy of a tutorial pipe network), with no other word of the record written but that one `BD` — the record's head key block is the application's per-save stamp and stays as the record's own bits. The setter's argument and the application's `Slope` property differ in sign (the property reads the fall, `-0.02`, of the record the `0.02` edit wrote), so `PipeSlope::Rise`/`Fall` names the convention a caller means. A zero-change edit writes nothing; the record qualifies bit for bit on a copy of the drawing before anything is written; no structure record changed in the capture, so a connected pipe's slope edit is written to the pipe alone. Refused with named errors: a pipe whose record does not read as a pipe or does not re-encode, a non-finite slope, and a vertical pipe (no plan length for the slope to act over). (2026-12-11)

- **Civil profile views: the band rows' order, gap and interval update writer** - `set_profile_view_band_rows(doc, view, &ProfileViewBandRowsUpdate)` re-orders the rows of an existing profile view's bands table and edits the members each row carries itself — the gap between the view (or the band before) and the band, and the row's stored major and minor label intervals — the application's bands-dialog moves captured against Civil 3D 2027 with staged edits on a scratch view (four bands: the bottom band moved to the record's last row and restyled, later moved back while a band's profile reads FG and the view's grid matching re-stores the rows' minor intervals). A moved row carries everything that belongs to it — its private fields and band id, and its label group and band references — which is exactly the application's re-ordered save form: both captured re-orders equal the application's edited records in every typed row, every reference and the record's strings, and the gap/interval edit gives the application's re-stored minor interval per row. Every input qualifies before anything is written (the record reads as the bands table and re-encodes on a zero-change update), and a zero-change update rewrites all six captured stages bit for bit, straight and through a file roundtrip. Refused with named errors: a view or layout this crate does not write, a values list that is not one per row, an order that is not a permutation of the rows' numbers, and non-finite gaps or intervals. Not claimed beside the order: the label-at flags the application's grid-matched saves clear, and the view style reassignment (the application rewrites the record's graph settings from the style; the settings' derivation from a second style is not mapped — see the `set_profile_view_band` entry). (2026-12-10)
- **Civil TIN surfaces: smoothing definitions read** - kind 11 reads as `TinOperation::Smooth { a, c, nugget, options, samples, points }`: Kriging's variogram A, C and nugget as stored, the options word (method, output locations and Kriging model bits), Kriging's sample vertices and the output points, and writes back bit for bit (#1037). A rebuild refuses a surface that holds one. (2026-12-08)
- **Civil mass haul: the balance words of the Mass Haul Balancing save are mapped** - the move of one balance point lives entirely in the LINE record (the view record stays byte-identical), and the saved record differs from the create-path form (§3q) in four named classes: the balancing save's head stamp (`[2 bits 01][BL 2][135 opaque bits]` after the per-record word, GUID 1 143 bits down — app-private, no token decomposition, no structural bound), the balance entry list `[BL count][count × {BL 1, BD station, BD adjustment}]` in the free-haul section, the rebalanced display curve, and the counts/extrema that follow it; the save also stamps the record's text stream with the login name. The display curve is derivable bit-exactly from typed inputs and ships as `curve_interpolation` (the balance point's ordinate: the stored segment's natural interpolation) and `balance_display_curve` (the stored curve with the balance pair inserted at the station and every point right of it shifted by the exact f64 add of the adjustment — bit-exact on all 132 captured points), beside the §3q' derivations. The whole +112-byte record reconciles bit-exactly. No balance writer ships: the edited form's stamp is not writable from typed inputs and an emission without it would be a form no release writes; the full offset map is §3q" of docs/civil-write.md. The reader's `mass_haul_points` documents why a rebalanced record decodes as 0 points. (2026-12-08)
- **Civil sites: the name and description update writers** - `set_site_name(doc, site, name)` renames an existing site and `set_site_description(doc, site, description)` sets its description, the typed edits of the texts the site record (`AECC_PARCEL` over `AeccImpFace`) and the node of the sites keep: the record's texts are the class tag, an empty reserved text, the name, the description and a created-by name the record carries, and the node keeps one name per site at the site's list place. Captured against Civil 3D 2027 with the application's own edits saved by the application itself (a rename, a description edit and a rename of one of three sites on scratch copies of corpus drawings, plus a zero-edit save-as): the rename moved exactly the record's name slot and the node's text at the renamed site's list place, the description edit the record's description slot alone, no other record changed beyond the application's per-save churn of its settings and style objects, and no parcel name moved (the corpus's parcel names are style-number names; a template that names the site is not claimed). Both edited records qualify first — each re-encodes bit for bit — before anything is written (all-or-nothing: a node the crate cannot read leaves the site record as it was), a zero-change update re-encodes all six captured stages' records bit for bit through a file roundtrip, and the one-edit updates equal the application's edited records in every text, reference and body bit but the application's per-save stamps (a word of at most 16 body bits per record, one beside each node site entry, re-seeded every save — the writer keeps the records' own). Refused with named errors: an empty name (the application's rename refuses it while `add_site` accepts an unnamed site), a duplicate name any case (the application refuses it), a drawing without a readable node of sites, a site the node does not list, a record that is not a site or keeps fewer than its four head texts, and a record or node that does not re-encode bit for bit. (2026-12-08)
- **Civil pipe networks: the parts' value update writers** - `set_structure_values(doc, structure, &StructureValuesUpdate { insertion, rotation })` and `set_pipe_values(doc, pipe, &PipeValuesUpdate { start, end })` edit the stored values of an existing gravity part the way the application's properties grid does — a structure's insertion point (its Z is the elevation the application reads back as the rim) and rotation, a pipe's start and end (the ends its grid exposes as start/end elevations) — on the layout this crate writes and the application's save form alike (all 23 parts of a Pipe Networks-3B copy and its seven staged application edits re-encode bit for bit). An insertion move rewrites the cached plan arcs and moves the X and Y of every connected pipe's end with it, each keeping its offset from the structure; every edited record qualifies on a copy of the drawing before anything is written (the all-or-nothing rule: a move whose last pipe's record cannot be read leaves every record as it was), and the writer's one-edit rim update equals the application's own edited record in every bit but the record's `RimToSumpHeight` word and the reference the application re-allocates on its save. Refused with named errors: a part whose record does not read or re-encode, unreadable connector records beside a move, non-finite values, an end edit that would leave the two ends equal, and a move of an end a connector ties to a structure (the application moves the structure with the end by its own recompute, which two captures show is not a function of the pipe's move). Not claimed: the records' sump and `RimToSumpHeight` words, the application's cached slope/length words beside an end edit, the network record's cached per-part data, and a part's size (a part definition edit, not a value edit). Captured against Civil 3D 2027 with staged single typed edits on a scratch copy of Pipe Networks-3B (rim, pipe start Z, sump by elevation, insertion move, pipe end Z, rotation). (2026-12-08)
- **Civil TIN surfaces: five more definition kinds read** - `read_operation` reads kind 16 (wall breaklines: the lines, three stored values, one wall elevation per vertex) as `TinOperation::WallBreaklines`, kind 42 (3D faces from drawing objects, with the faces' edges as corner-index pairs) as `Faces`, kind 28 (a DEM file in a TIN surface; kind 7's data, two texts) as `TinDemFile`, and kind 37 (several vertices set to an elevation, or raised by it when the flags word's 0x20 bit is set) as `VerticesElevation`, so `tin_definitions()`, `surface_name()` and `tin_surface()` return the surfaces that hold them; each is written back bit for bit. `Polygon` (kind 35) and `Kind36` are renamed `DeleteLines` and `DeleteVertices` after the operations they are. A surface in the application's no-definitions form now reads an empty definition list instead of `None`. A rebuild refuses a surface holding any of these kinds rather than building it without them. Kind 11 (smoothing) is not read yet: 234 bits of its data are not decoded from the one sample. (#1037)
- **Civil profile views: the bands-table update writer** - `set_profile_view_band(doc, view, row, &ProfileViewBandUpdate)` edits one band row of an existing profile view's bands table in place — the row's band style (another band style of the row's kind) and the profiles it reads (profiles of the view's alignment), the application's band edit captured against Civil 3D 2027 with staged single edits on a scratch drawing (a view created with a band set, one band restyled, one band's profiles reassigned, the view renamed). The edited members are the view's references, so the record's class body — its rows' private runs, id lists and band ids, and the row order the record keeps — is untouched and a zero-change update re-encodes the application's records bit for bit (all six captured stages, straight and through a file roundtrip); the application additionally re-orders its private rows beside such an edit (rebuild, re-append, re-sort) and re-saves the rows' grid-matched intervals and not-used label flags, which is documented and not claimed. `set_profile_view_name(doc, view, name)` renames the view (its two name slots; captured, the typed edit alone). `profile_view_bands()` reads a view's bands table back (typed members, band id, style and profile references). Refused with named errors: a view or layout this crate does not write (a view whose graph draws network parts), a row out of range, a style of another band kind or no band style, a profile of another alignment or not a profile, an empty name. Not claimed: the view style reassignment (the application rewrites the graph settings from the style; only the default style's graph runs are named), band reordering (the application's route rebuilds the moved rows with its defaults), the rows' gap/flags/stagger/interval members, and the band label groups' re-lay (the application re-lays a restyled band's group; the drawing re-lays labels on reopen).
- **Civil survey figures: the vertex-elevation update writer** - `set_survey_figure_elevation(doc, figure, index, z)` sets one vertex's elevation of an EXISTING straight 2D survey figure the way Civil 3D 2027's `SetPointElevation` does. The application's own stage-captured edit keeps the figure record's class stream verbatim (the planar traverse cache stays the creation's) and carries the state in the graphic-image bbox solid (flat one-ring rectangle while all vertices share one elevation, the two-ring solid with four corner connectors and the solid's recorded axis run once they do not) and in the class-739 curve-cache satellite (the node's `BD z`, plus the edge word's elevated bit `0x1_0831` — set when the vertices hold elevations, never cleared). The writer re-puts the figure with its own class bits, references and texts verbatim plus the fresh graphic, and the satellite over its own carried form with the one node's z set; both records qualify before either is written (all-or-nothing). Captured against Civil 3D 2027 with the application's own edit saved by the application itself: the one-edit update equals the application's edited record bit for bit — satellite class body, figure class stream and the 688-byte bbox graphic alike — and a zero-change update re-encodes the captured record exactly. Named refusals: a figure record of another form (3D, described 3D, database-projection — not a record this crate writes), no curve-cache satellite or a satellite the display-style slots do not point at, a curved figure (the arc write route is the recorded save-drop wall), an index past the last vertex, a non-finite z. Not claimed: the count-changing PI edits (`InsertPIPoint` is the application's modal Traverse Editor; its non-modal `DeletePIPoint` leaves the traverse cache stale and reshuffles the satellite's references — no typed capture exists) and any x/y vertex move (no typed member; the UI grip edit is user-only). (2026-12-08)
- **Civil section sheets: the frame reader** - `section_sheet_frame()` reads an existing `AECC_SHEET` record's frame rectangle out of its graphic-image section as `SectionSheetFrame { corners }`: for a section-view production run the section's one chain — a closed five-point axis-aligned walk of the sheet rectangle, the form the tutorial corpus's 42 sheet records carry — and for a plan-production sheet the two-chain form `sheet_geometry()` already reads (the frame is the sheet rectangle). `contains(origin)` applies the membership rule the records themselves keep (no view record references its sheet): over the corpus's three sheet-bearing saves every sheet record decodes to a frame and each save's 53 section views fall into exactly one sheet, four per sheet for sheets 1..13 and one on sheet 14. Any other form (no chain, a third chain, a walk that does not close or leaves the axes) is a typed `None`; `sheet_geometry()`'s own behavior is unchanged and still refuses one chain, and the reads leave every record's raw bytes bit for bit. The per-cell 2×2 slot grid is stored in no record and is not derived. (2026-12-08)
- **Civil sample lines: the application's save form is edited** - `set_sample_line_stations` now accepts the sample lines the application itself saved (its save form: 6 tag bits, a 275-bit run — the record's word, GUID and the kind's constants, a save stamp among them — and a closing run, all carried as the record's own). Captured against Civil 3D 2027 with the application's own one-line edit (Sections-Project-Objects' SL-05, station 500 to 512.5, SampleLine.Station setter + SaveAs): the edited record differs from its source in the station word alone, so a typed station edit is that word, a width edit the two vertex offsets, and the qualification widened to the bit-for-bit re-encode accepts all 893 corpus save-form records exactly (the earlier decode census unchanged). An application-saved group is never written: a move that would reorder its references is refused by name before any line is written, the maintainer's all-or-nothing rule covered by a test whose last line's refusal leaves every record as it was. Not claimed: the save stamp (the application re-seeds it per save; an edited record re-encoded here keeps the source's) and the application's refresh of its group records on its own save.
- **Civil sample lines: `set_sample_line_stations`** - the station and swath widths of sample lines an existing group already holds are editable in place from typed inputs (`SampleLineUpdate { line, station, swath }`): a line's station is the one BD after its origin and identity and its swath lives in its side vertices' offsets (the corpus map: 893 tutorial records, all one vertex per side at the group's width with vertex deltas 0 whatever the station, two groups over one corridor differing only in the width), the group's references keep the lines in station order, and the station bound is the alignment's arc length. Each updated line and the group qualify first (a read-back that re-encodes bit for bit; a refusal leaves the drawing's bits as they were); the rewrite keeps the line's name, word, style, sections and views, vertex deltas, handle, layer and graphic data. Refused with named errors: a group or line not one this crate writes or that does not re-encode bit for bit, a line not of the group or updated twice, a station off the alignment (arc-aware) or not finite, a one-sided line's station move, non-finite or negative or both-zero swath widths, and a width edit of a line whose sides do not hold exactly one vertex each. The application's own edited form is not captured (the host was down) and is not claimed; the sections a moved line stands for keep their records.
- **Civil subassembly: the cells update writer** - `set_subassembly_cells(doc, subassembly, &SubassemblyUpdate)` edits an EXISTING subassembly's cells the way the application's properties grid does — its name, its parameter values and its point/link/shape code names — with everything else the record holds kept. The record qualifies by re-encoding bit for bit before the edit: the header and tail are carried as the record's own bits, the shape, parameter set, references and texts field by field, so the application's stock-subassembly records qualify as written (2026-12-08: every AECC_SUBASSEMBLY of the Civil Tutorials drawings, 514 records across the corpus, re-encodes exactly; the dynamic scripts' combined link/area list is a named refusal). Refusals are named: an empty name or code name, an unknown parameter or code, a value of another item type, a choice key the item's choices do not hold, a non-finite number, two updates of one parameter, a code rename that merges into a code that stays or chains through another rename's target, and a record that does not re-encode bit for bit. The stored shape is kept, not re-laid (the application re-lays at its next rebuild; the staged in-app edit capture is pending host). (2026-12-08)

- **Civil alignment: sub-row update writers for an existing alignment** - `add_alignment_design_speed_row` and `add_alignment_station_equation` add one design-speed or station-equation row to an alignment that already has them, application-written records included: the row joins its table in station order with its anchor (an equation inserted before later ones recomputes the stations back they store, as the application's own out-of-order insert does), and every curve element's head design speed is written as the speed in effect at the element's end — the application's stored form, which a zero-item rewrite of the application's records reproduces bit for bit. An alignment qualifies when the rewrite of it re-encodes exactly; the refusals are named (an equation at either end, twice at one raw station, a station off the alignment). `add_offset_alignment` takes an application-written parent on the same terms, gaining it the range-end anchors the child's offset block names. Captured against Civil 3D 2027 with staged edits on scratch alignments: a one-row update equals the application's own edited record in every bit but the row identifiers, the keys' stamp fingerprint and the last bits of the recomputed anchor geometry. (2026-12-07)
- **Civil alignment: `set_alignment_label_group`** - the labels of an existing alignment label group (a station, minor station or geometry point group) are editable in place from typed inputs — which labels the group places, each label's overrides (the visibility toggle `{C0 0C, id 0x0C, byte}`, the drag `{id 0x02, type 9}`, the text override `{id 0x2C, type 24}` beside `{id 0x2A}`, each block `words (0,0), 2 bits 00, RC 8 x property count` as the application records), the settings' words and doubles, the band range (automatic `111`, fixed `100`) and the kind's tail: the record is qualified first (a lossless decode that re-encodes bit for bit, the kind's own class run, the kind's label set key, a label group's reference list) and the rewrite keeps the record's own header words, settings keys, stagger, class texts, handle, layer, graphic data and alignment/style references (a minor group's sibling tail carried). Captured against Civil 3D 2027 with staged edits on a scratch drawing's application-generated station group: all 28 captured records decode and re-encode bit for bit, and each one-edit update (toggle, text override, increment re-lay, fixed range, drag) equals the application's own edited record in every decoded field. Refused with named errors: the qualification failures above and every out-of-form input of the create writer. `LabelOverrideValue` gains the `Text` variant (type 24) the overrides carry.

- **Civil TIN surface: the definitions update writers** - `add_tin_surface_boundary`, `add_tin_surface_breakline` and `add_tin_surface_point_file` append one definition to an existing TIN surface's record (the application's surface-editor edit, E-188): the boundary and breaklines link lines/polylines/feature lines of the drawing as their sources, the point file keeps the file's path, format object and FILETIME (its parsed points rebuild the mesh, the recorded operation staying file-backed), the record keeps its handle, name, style, identifier and the earlier definitions (identifiers included), and the stored mesh is rebuilt. The appended operations are written the way the application records them after its per-edit rebuild (flags 9 with the source linked). Captured against Civil 3D 2027 as a staged edit (create -> save -> boundary -> save -> breakline -> save -> point file -> save): the three appended operations re-encode the application's recorded form bit for bit, the identifier apart; the app-private `0x0B001081` stamp's values change on every application rebuild and are not reproducible. Refused with named errors: a surface without a definitions block, the two alternate definitions-head forms, elevation analysis ranges, more than 31 definitions, sources that are not lines/polylines/feature lines, and inputs that do not fit. (#1027)

- **Civil corridor: `set_corridor_region_stations`** - an existing corridor's region stations (the assembly-change stations between regions) are editable in place from typed inputs (region index, new start, new end): the record is read for its station-word map first, the named out-of-form cases are refused (built stations, geometry lock, a boundary overtaking a neighbour, the baseline's own ends), and the new stations are written into the record's own words, which is the application's edited form of such a record (the regions keep their identifiers, and a neighbour flush with the moved boundary is dragged with it as the application's edit does). Captured against Civil 3D 2027: the writer's patched record equals the application's edited record in every bit but the `0x0B001081` stamp's fingerprint word, whose derivation is not mapped. (#1026)

- **A public reader for compiled SHX files** - `acadrust::shx` reads compiled shape, font and big font files (`shapes 1.0`, `shapes 1.1`, `unifont 1.0`, `bigfont 1.0`) from bytes into glyphs of pen-up and pen-down strokes with arcs kept as arcs, in font units. Every limit (file size, glyph count, glyph code bytes, subshape depth, strokes and codes per glyph) is a typed `ShxError`. (#984)

- **Fix: a CTB header's announced text length is limited** - a header announcing more than 4 MiB of text is refused as soon as it is read, with the announced length and the limit in the error, before anything is inflated. A real table is about 90 KB. The 64 MiB cap on the inflated size stays. (#995)

- **Civil TIN: `UseLast` gives an earlier breakline's endpoint on a later line the later line's elevation** - when an earlier line ends on (rather than crosses) a later one, `TinCrossingElevation::UseLast` now sets the shared vertex to the later line's elevation there, as Civil 3D 2027 does. (#982)

- **Fix: the GEOMAPIMAGE class is declared the way a real drawing declares it** - the class table now says `AcDbGeoMap` / `AcGeolocationObj`, proxy flags 1, entity, instead of `AcDbGeomapImage` / `ObjectDBX Classes` with no flags. The crate still models the record as a class object, so a DWG written with such an object in it declares the class as an object, otherwise it would not read back. The map picture entity itself is still not read. (#981)

- **Proxy graphics: more typed records, limits and an any-class accessor** - the checked decoder now types the mesh, shell, xline, ray, lwpolyline (`ProxyLwPolyline`), plot style name, clip push and pop and second transform push records, refuses saved graphics past `MAX_PROXY_GRAPHICS_BYTES`, `MAX_PROXY_GRAPHICS_RECORDS` or `MAX_PROXY_TRANSFORM_DEPTH` with a typed error, and `EntityType::proxy_graphics_bytes` / `checked_proxy_graphics` reach the saved graphics of an entity whatever its class. (#983)

- **Civil: the general segment label's figure-target form** - The #881
  writer's extension branch: `add_general_segment_label` now takes a
  survey figure (`AECC_SVFIGURE`) — and a feature line on a drawing
  whose labels carry the figure form (Grading-6/7/8) — writing the
  2026-12-02 enumeration map's corrected +78 frame: no distance word
  (the DIST slot carries the label's anchor-point X, an anchor-point Y
  follows, the tail scaffold run widens to 174 bits — the form marker
  the writer selects on). The ratio's enumeration is the mapped rule:
  the labeled figure's cached traverse segments (`SvFigureCurveCache`,
  the satellite's vertex run minus one, closure segment included),
  0-based, the fraction a fraction of the segment's arc length; the
  anchor point is the point at that fraction of that segment. The
  corpus proves the branch to the bit: all 44 resolvable attached
  records (the map's four drawings plus Grading-6's pair; the two
  dangling Survey-5B labels refuse) re-encode bit-exact through the
  fully typed path — the writer's interpolation equals the stored
  anchor to the bit on every one (env-gated behind
  `ACADRUST_CIVIL_TUTORIALS_DIR`; no corpus byte ships in the tree).
  All 44 labels sit on straight segments, so the arc branch stays the
  standard bulge geometry, flagged as unverified against a stored
  anchor. Refused, named: the two dangling records (their labeled
  figure erased — no traverse to derive from), the figure form's
  inserted-run states (the 82/84/124/168/210-bit post-placement edits;
  the #518 pattern), ratio indices outside the cached traverse, and
  non-finite stations. The reader (`general_segment_body`) decodes the
  form (`GeneralSegmentBody::FigureAttached`); the DIST-form path is
  unchanged.

- **Civil: the surface profile's offset-sampled chain reads (kind 5)** -
  The #808 reader's follow-up form: the 104 refusing `AECC_PROFILE`
  records keep 10 kind-5 offset-sampled surface profiles ("EG - Surface -
  -25.000 (4)", one per Profile-N tutorial drawing) whose chains now
  decode. The kind-5 section shares the kind-7 grammar (class keys,
  138-bit stamp, `BL 5`, `5 x BD` — the fourth the offset, -25 —,
  `3 x BS`, 10 bits, `BL n`), but the record samples its surface in
  pieces: where resampling breaks the walk the next fixed-tangent record
  restarts at the same station with a new elevation (Profile-6C's record:
  137 records, 13 joints, elevation steps 6.4e-5 to 0.49 ft; twelve
  joints break the entity link words, one stays linked, so the form keys
  on the kind word, not the links). `profile::surface_chain` reads both
  kinds — the chain is every recorded coordinate in order, the landings
  included (151 points) — and stays `None` on falling stations or joints
  that move along the station axis. `add_surface_profile_with_chain`
  writes the form (equal stations are the joints; kind 7 without them)
  and a decoded record round-trips: the re-emitted section is the
  recorded record's bits field for field, save the two link words at the
  one sub-tolerance joint the application keeps linked (named in the
  capture test). The kind-7 path is bit-identical: the corpus census
  moves 343 records / 107 chains / 132 design / 104 refusals to
  343 / 117 / 132 / 94.

- **Civil: the parcel segment label's attached create form writes** -
  `add_parcel_segment_label` writes the auto-label record
  (`AECC_PARCEL_SEGMENT_LABEL`) the application's "Add Labels" command
  hangs on lot lines. The field map came out of running the general
  segment label's map against the corpus's 581 parcel segment labels:
  the family head and state word are shared, and every field from the
  ratio on sits at exactly +81 bits against the general label's offsets
  (the field spacings are identical: ratio → 254 bits → BD 0.025 → 66 →
  BD 0.05 → 66 → next field). All 546 attached records of the three
  auto-label drawings decode: the ratio is a raw BD whose fraction is
  the lot-line midpoint (0.5 to within f64 rounding — bit-exact 0.5 on
  the low indexes — and whose integer part is the 0-based lot-line
  segment index), the 0.025/0.05
  constants sit at the shifted positions, and two per-record anchor-point
  BDs follow (the general label's station slot is the label's X here).
  The three constant windows are bit-identical across all 546 records,
  and rebuilding a record from its decoded fields reproduces 129 of 129
  zero-anchor records bit-exactly — that zero-anchor form (state word
  0x64, 127-bit zeroed anchor run) is the create form written here, an
  observed application output. The 127-bit anchor run itself is unnamed
  (103 distinct values over Assembly-1b's 182 records; the application
  zeroes it on 129), the state word's low bit (0x65, 26 records) is
  unnamed, and Survey-5B's 35 placed/moved labels (states 0x20-0x2F,
  variable-length bodies, no 0.025/0.05 constants) do not fit the map
  and are not written.

- **Civil: the feature-style root records read and write** - The
  `AECC_FEATURE_STYLE` class's style/name-holding form — the drawing's
  feature-line style collection, the container-unknowns inventory's U-3
  (one record per drawing; the recorded 111 were the child-carrying
  subset, the 50 zero-child ones walked as the satellites' empty form
  there) — now decodes and writes: the record opens `BS 0x04BE, BL 30`
  (the inventory's recorded `BL 240, BL 0xA2E000C8` opener was the 40-bit
  record header read a class word too early), lists its children as
  0x80000000-flagged collection keys, and carries the container's EMPTY
  body (no table points, no elements, an empty graph) plus the fixed
  134-bit closing; the children's handles sit in the reference stream
  and their GUIDs (32 hex digits each) in the text stream.
  `feature_style_root` decodes all 161 corpus roots (44 to 3597 bytes,
  413 children, one root per drawing, every child owner-linked), the
  forms refuse each other (the site containers keep reading through the
  shipped topology unchanged, all 548), and `write_feature_style_root`
  re-encodes a root's main stream bit for bit.

- **Tests: the survey-figure fixtures are hand-built synthetics (the
  vendor-content ruling)** - The three class-stream fixtures and the
  three traverse-constant arrays PR #738 shipped — bytes and coordinates
  extracted from the app-saved svfig captures (`state1.dwg` `0x2647`,
  `captures.dwg` `0x2643`/`0x2654`) — are replaced with hand-built
  synthetic streams and made-up traverse values at the same frame
  shapes (the maintainer's vendor-content ruling, PR #852 review
  2026-12-01: extracted data cannot redistribute in the repository, the
  part-catalog precedent). The tests' assertions are unchanged — the
  writer's bit-exact reproduction of a grammar-conformant record behind
  the carried context, the BD entry grammar, the BL count word, the
  frame arithmetic, the reader roundtrips. The bit-exact comparison
  against the application's own records is preserved as env-gated
  checks behind `ACADRUST_SVFIG_CAPTURES_DIR` (the capture drawings
  themselves; skipped without the variable), which pass against the
  svfig captures: the writer reproduces the TESTFIG1 and LONG-NAME
  records bit for bit behind the carried context, and CURVED-CAPTURE-1's
  record reads as the same straight 2D form.

- **Civil: the parcel segment table writer** - `add_segment_table` writes
  the `AECC_PARCEL_SEGMENT_TABLE` pair the corpus attests: the record
  opens with the parcel segments' head, schema word and state word 0x27,
  then carries the recorded body — bit-identical across the five
  md5-distinct `Labels` drawings, one 2301-bit form for the
  style-bearing area table and one 2307-bit form for its style-less
  sibling, selected by the record's own mapped handle stream (style in
  slot 2 and the sibling in slot 3, or the sibling in slot 4). The pair
  writes mutual, the recorded lower-handle forward reference included.
  Survey-5B's one member-row table (state 0x20, a different 2425-bit
  body, one instance) and the two label families stay unwritten: their
  bodies are per-record variable (218 distinct bodies across 581
  `AECC_PARCEL_SEGMENT_LABEL` records; 40 across 80
  `AECC_GENERAL_SEGMENT_LABEL` records, with the two Grading forms'
  discriminator unmapped) — a typed writer would have to invent them.
  The honest stop there is a create-capture runbook: draw one label
  through the application, save, and diff the written body against the
  corpus's stored forms.

- **Civil: the sections' stored link chains ruled complete (the swath-edge
  links)** - A surface section record (`AECC_SECTION`) stores the full
  `(i, i + 1)` chain over its points, the links touching the points beyond
  the section's swath included — the extension points where the sampling
  ran past `LeftOffset`/`RightOffset` to the sample line's edge. The live
  gate over the nine section carriers (recorded 2026-11-29) proves the
  application's live `SectionPoints` getter omits exactly those links:
  every omitted link touches a point outside the section's swath, every
  reported link stays inside it — zero counterexamples in 52,486 links —
  with all 110,364 coordinates bit-exact. The reader keeps the stored
  form unchanged (the ruling, not a decode change) and the module docs
  carry it; a corridor section record (`AECC_SECTION_CORRIDOR`) stores no
  point or link geometry at all (`BL 0, BL 0`), matching the live
  getter's empty collection. Pinned by a corpus gate over the nine
  carriers: 2,596 full-chain surface records, 893 empty corridor records.

- **Civil: the grading criteria set's carrier is written** -
  The 2026-12-01 property sweep named the writer gap on the #812
  grading-group adopt artifact: our written file stores no
  `AECC_GRADING_CRITERIA_SET` record, so the reference application
  fabricates its standard `'Standard Set'` criteria set in memory on
  open, dates it with the NEW session's open time (a fresh reopen read
  `DateCreated` 21 s before the read), and stores that fabricated date
  when it saves — while the application-saved and application-native
  files store fixed dates. `add_grading_criteria_set` writes the
  application's recorded form: the collection wrapper and set record
  (380 and 370 main bits), whose streams are bit-identical between the
  app-saved carrier and the application-native control except the head
  name tags and the two 56-bit date/author carrier slots; the slots
  carry the time of writing (milliseconds since the Unix epoch,
  big-endian — the application reads the stored slot verbatim on
  reopen), the author strings stay empty (the application rewrites the
  carrier's date and the authors on its own saves), and the handle
  streams follow the recorded form. The named-group writer flow does
  not emit the records: they sit behind `add_grading_criteria_set`
  alone — the caller's opt-in — so existing callers' output does not
  change until the application-side reopen leg confirms. Tests pin the
  written bits (the constant body bit-exact against the recorded form,
  the slots checked as a fresh write time); the app-saved-vs-written
  comparison at the carrier offsets resolves outside the slots; the
  application-side reopen leg is pending host.
- **Civil: the general segment label writer (the attached form)** -
  `add_general_segment_label` writes `AECC_GENERAL_SEGMENT_LABEL`
  (`AeccDbGeneralLabel`) attached to a feature line from typed fields,
  closing the write side of the #841 label-reader family for the form
  the 2026-12-01 six-state capture maps: after the shared head, schema
  word and state word 0x20, the attached body carries the carried
  scaffold runs, the ratio word (0-based segment index + fraction of
  the segment's length), the revision and placement bytes (0x2, 0x05),
  two carried anchor doubles, and the distance word — the station,
  derived from the target's decoded edge geometry as the sum of the
  prior segments plus the fraction times this segment's length (the
  capture's labels verify to the digits: 0.18197... x 100.0 =
  18.197...; 0.48413... x 75.0 + 250.0 = 286.30988...). The capture's
  four attached records re-encode bit for bit through the writer (class
  body and text stream; the distance re-derived from the target's
  geometry), env-gated behind `ACADRUST_GSL_CAPTURES_DIR` — no captured
  byte ships in the tree (the vendor-content ruling): the scaffold runs
  and anchor doubles are carried inputs (the `ClassRun` rule), and the
  reader (`general_segment_body`) decodes the attached form and
  classifies the dragged-off/reversed records by their resync-proved
  inserted widths (104, 146 bits). Refused, named: the inserted forms,
  and (as of the entry above, superseded) the corpus's figure-form
  bodies and survey-figure targets, which the enumeration map has since
  mapped. The live adopt leg is pending-host this round.

- **Civil: the segment label and parcel segment table records read** -
  The corpus's three untyped label-record families —
  `AECC_PARCEL_SEGMENT_LABEL`, `AECC_GENERAL_SEGMENT_LABEL`, and
  `AECC_PARCEL_SEGMENT_TABLE` (the "PSL/PST/GSL" of the labeling round's
  no-writer list) — now decode: all three open with the parcel segments'
  head and schema word followed by a one-byte state word, and the record's
  meaning lives in the handle stream (a label stores the entity it labels
  — lot line, survey figure, or feature line — its own handle, and the
  drawing's label collector styles; the table stores its table style, the
  table it pairs with, and its member rows). `segment_label` and
  `segment_table` decode all 672 corpus records (581 + 80 + 11 across 15
  files); the classes are typed `CivilKind::Label`. The label class
  bodies after the state word are unmapped and read past (the table's
  recorded form is written by the entry above).

- **Civil: the parcel-site containers' elevation-point tables read** - The
  site containers of the parcel drawings record their elevation-point
  table entries in the unmapped "form 15"; it is the parcel-site point
  form and its frame is the recorded 22/24 frame bit for bit (the form
  word the only difference — 41/41 recorded entries across the
  Labels-Parcels, Parcel-1C/1D/2A/2B/2C sites). `topology` now walks
  those containers' tables (Labels-Parcels `Site`: 13 entries,
  Parcel-2C `Subdivision A`: 9) and refuses only at the interaction
  records that follow: those six parcel sites keep NO site graph in the
  container at all (the `BL 0x80000001` gate word never occurs in the
  record) — the graph form exists on the parcel sites written as a
  graph (Parcel-1B: 13 edges, Parcel-1E: 82, Parcel-3A: 80), which read
  unchanged. Pinned bit for bit on the recorded containers.

### 0.6.9

- **Display compiler and renderer (`render`, feature `render`)** - `compile`
  turns a `CadDocument` into a camera-independent `Scene`, resolving visual
  style, layer colour, linetype, and block inserts. Every built-in AutoCAD
  visual style has a recipe in `StandardVisualStyle`; viewport render modes
  and named `VisualStyle` objects select them. `Renderer` draws the scene
  with wgpu, natively and in WebAssembly. ACIS solids, regions, bodies, and
  surfaces are faceted from their B-rep, including trimmed curved surfaces.
  Text whose SHX or TrueType file is missing is drawn with the built-in
  single-stroke font `acadrust.shx` (`assets/fonts`).
- **GLB export (`io::export::gltf`, feature `export`)** - `export_document`
  writes the lit fills of a compiled scene (solids, regions, bodies,
  surfaces, meshes, polyface and polygon meshes) as binary glTF 2.0: one
  material per layer, colour, and opacity, metre units, Y up, box-projected
  UVs, and an `ExportReport` of every dropped or fallback entity.
  `GlbOptions::material_xdata` names materials after a string in the given
  XDATA applications (`extras.xdataMaterial`, `extras.xdataMaterialSource`).
  `export_document_by_entity` and `assemble_glb` build node trees, and
  `split` cuts a fused solid into members along planes.
- **`dwg2glb`, `render_view`, and `solidtoglb` examples** - `dwg2glb`
  converts a drawing or a folder of drawings to GLB with a JSON report per
  drawing; `render_view` is a native pan-and-zoom viewer with entity
  picking; `solidtoglb` assembles a hardware library's part drawings into
  one GLB per product variant, with optional member split rules.
- **Browser viewer (`web/`)** - A WebAssembly harness for the renderer that
  uses the same compile and draw path as the native viewer. It is not
  published.
- **Interchange scene (`io::interchange`, feature `import`)** - A neutral
  mesh scene (named nodes in a hierarchy, shared meshes with normals, UVs,
  and material groups, PBR materials, unit and up axis) read straight from
  STL, OBJ (+MTL), FBX, COLLADA, and glTF / GLB, without a `CadDocument` in
  between, and written to GLB, glTF (+`.bin`), OBJ (+MTL), binary STL,
  COLLADA, and ASCII FBX 7.4. With `export`, DWG / DXF go through the GLB
  export, one node per block insert and one per layer.
  `scene_to_document` builds a `CadDocument` from a scene.
- **`meshconv` example** - Any of the formats above to any writable one,
  with `--units`, `--up`, `--tolerance`, `--progress`, and a JSON report.
- **`export_document_parts`** - One compile, one GLB per top-level entity,
  plus the drawing's skipped and fallback entities.
- **Fix: a plot style's lineweight number picks the table entry before it** - `PlotStyleTable::resolve_lineweight` read entry N of the lineweight list for a style numbered N. The plot style editor lists "Use object lineweight" first and the table's widths after it, so style N now reads entry N - 1: style 1 gives the first width, the last width is reachable, and 0, 255 and a number past the list still keep the object's lineweight.
- **Survey figures carry their elevation range and traverse** - A survey
  figure's (`AECC_SVFIGURE`) graphic-image section draws the figure's XY
  bounding box as a closed rectangle at two elevations (two five-point
  rings and four vertical corner connectors); the ring elevations are the
  figure's own. `SurveyFigureGeometry` carries `min_elevation` /
  `max_elevation` — on the tutorials' survey drawings the live
  application's `MinElevation` / `MaxElevation` bit for bit — and the
  `vertices` of the traverse cache the class body ends with (an 8-bit
  count word, then count x (RD x, RD y, RD z) at a 66-bit stride,
  right-anchored 17 bits before the class body's end), within the shared
  solved-point tolerance of the application's `BaseCurve` (x/y a display
  cache ~250 ulps off, z exact; the arc parameters are not stored, so
  curved lengths stay the survey engine's).
- **DXF writer looks extension dictionaries up in linear time** - Each table
  record that names no extension dictionary had its owner looked up by walking
  every object of the document, so writing a DXF was quadratic in block records
  times objects (a 32 MB DWG with 16 027 block records took 11.3 s to write).
  The writer now gathers the dictionaries' owners once per write
  (`CadDocument::owned_dictionaries`); `extension_dictionary_handle` is
  unchanged.
- **Extended dimensions keep AcDbDimension base groups** - The
  ARC_DIMENSION and LARGE_RADIAL_DIMENSION reader had no arms for the
  AcDbDimension insertion point (12), horizontal direction (51) and
  flip-arrow (74/75) groups, so a DXF read dropped them — including on
  files the library itself writes.
- **IMAGE clip mode in DXF** - The DXF writer never emitted group 290,
  so an image clipped to the inside of its boundary reverted to clipping
  the outside on every save. `290` (0 = outside, 1 = inside) is now
  written after the clip boundary vertices for R2010 (AC1024) and later,
  matching the version gate on the DWG stream's clip-inverted bit.
- **MULTILEADER text attachment point** - The field (DXF group 179 on the
  entity, group 171 in the context data) holds the MTEXT attachment point,
  values 1 to 9. It was modeled as left/center/right only, so a legitimate
  value such as 5 (middle center, which AutoCAD writes) read with an
  `unknown-leader-enum` warning and round-tripped as 2.
  `TextAttachmentPointType` now covers `TopLeft` to `BottomRight`; the former
  `Left`/`Center`/`Right` variants are `TopLeft`/`TopCenter`/`TopRight`.

- **DXF-format proxy entities** - An `ACAD_PROXY_ENTITY` whose original
  data format is DXF (`70 1`) carries the entity's own DXF groups after
  the header. The reader kept only binary data and let those groups' own
  `70`/`90` overwrite the header; the writer then emitted `70 0` with
  binary `93`/`161`/`310` data, so a DXF round trip lost the data. The
  groups are now kept verbatim (`ProxyEntityData::dxf_data`) and written
  back as they are, as `ACAD_PROXY_OBJECT` already does.

- **AutoCAD 2010 view-rep standard** - `ACDBVIEWREPSTANDARD` stores five
  values before R2013 and six from R2013; the DWG reader and writer now
  use the count the drawing's version stores.

- **Section size limit as a read option** -
  `DwgReadOptions::max_section_bytes` (`with_max_section_bytes`) replaces
  the fixed 1 GiB bound on one decompressed section. Large drawings can
  exceed it: a 424 MB AC1032 file with 10,000 proxy entities has an
  `AcDb:AcDbObjects` section of about 1.25 GB and read as an empty
  document (diagnostic `objects-extract-failed`). The default stays
  1 GiB; `max_decompressed_bytes` still caps the whole read.

- **3DSOLID wire transform scale** - The scale in a wire's transform is
  one BD (uniform scale), not a 3BD. Wireframes whose wires carry a
  transform now decode in step with the stream, where reading the scale
  as three values pushed every later field out of place. `Wire::scale`
  keeps its three components, all equal when read from a DWG.

- **Civil 3D station equations, design speeds and sites** -
  `ArchEntityData::alignment_station_equations` and
  `alignment_design_speeds` read an alignment's equations (raw station,
  back, ahead, increasing) and speeds; `display_station` gives the
  station Civil 3D shows past the equations. `ArchObject::topology` reads
  the graph a site container or alignment companion keeps (edges through
  nodes with the faces on both sides); `Topology::face_polylines` gives a
  parcel's boundary.

- **Civil 3D offset and connected alignments** - Offset alignments draw
  their spirals (the parent spiral moved sideways over the part it
  follows) and their widening transitions (curve – line – curve, curve –
  reverse curve, curve – curve – reverse curve); connected alignments draw
  their three-centered arcs.

- **Civil 3D profiles** - Layout profiles read every entity Civil 3D
  writes: symmetric parabolas by length or K, circular curves by length,
  radius or through a point, asymmetric parabolas, parabolas through three
  points, between two points with K, radius or a grade, parabolas hanging
  from the tangent before, tangents leaving a curve towards a point, and
  free tangents between two curves. `ProfilePiece` gains `Circular` and
  `AsymmetricParabola`.

- **Civil 3D alignment elements** - Alignments read more of the element
  records Civil 3D 2018 and later write: the first spiral of a group kept
  as separate elements, headers with any parameter-lock byte, compound and
  placed spirals, free spirals and spiral-spiral groups between lines,
  spiral-curve groups ending at a point, spiral-line and line-spiral
  groups, spiral-spiral and spiral-line-spiral groups between two curves,
  reverse curves with spirals through one or two points, long
  spiral-curve-spiral-curve-spiral groups from their TS, fillets through a
  point, curves ending at a point or along a direction, lines to or from a
  point, and open curves by their centre. Groups between curves solve
  where they leave the first curve. `FreeSpiralLineSpiral` is now
  `FreeSpiralSpiralCurves { ratio }`; `Circle` carries `closed` and
  `clockwise`.

- **Civil 3D pipe networks** - `ArchEntityData::pipe_ends` reads a pipe's
  start and end, `structure_position` a structure's insertion point, and
  `ArchObject::network_part_fields` a part definition's number fields
  (inner diameter, wall thickness, structure diameter, ...) with their
  units, in drawings from Civil 3D 2013 and 2018 on.

- **Civil 3D alignments** - Masking regions read with any number of
  regions (the list opens with three `BL 2` before its count). Free lines
  between two fixed arcs are solved tangent to both, ending the first arc
  and starting the second where the line meets them; composite solutions
  keep their element joins, so each piece takes its own style component.

- **Civil 3D spirals and curves** - Spiral records carry their shape:
  `SpiralShape` (clothoid, Bloss, sinusoidal, biquadratic, cubic parabola,
  Japanese cubic, sine half-wave) on `SpiralIn` / `SpiralOut`, each drawn
  with its own geometry. Alignments read whole circles (by centre and
  radius, or centre and start point) and arcs from a stored point onto the
  next line.

- **Civil 3D 2013 drawings** - Style display components, assembly
  attachments and alignment elements read in drawings Civil 3D 2013 wrote:
  their component and attachment tags carry 70 where later releases carry
  80, some alignments open each element with `BS 0`, and subassemblies and
  assemblies keep one null handle fewer before the assembly and baseline
  style. Alignments solve arcs of a given radius fitted between a line and
  a fixed arc, arcs that leave a line and end at a stored point, lines
  through two stored points, and elements stored as a chain of points.
  Curves are walked with the exact chord of each step, so small radii no
  longer drift off their end point. `corridor_baselines` returns a
  corridor's feature line groups per baseline, and
  `corridor_feature_line_groups` now covers every baseline instead of the
  first.

- **Civil 3D labels** - `label_stations` keeps a label at station 0, which
  the record stores in two bits, and negative stations before it, so a
  data band labels the alignment start and stations before it. Text
  components written without the component marker read their x/y offsets
  and gap too.

- **Civil 3D styles** - `ArchObject::display_components` reads a Civil 3D
  style's display components (visibility, color, layer, linetype,
  lineweight, linetype scale) in the order the style class defines them,
  and `surface_contour_intervals` a surface style's minor and major contour
  intervals. `TinSurface::boundary` and `TinSurface::contours` draw a
  surface's outline and contours, `alignment_pieces` gives an alignment's
  lines, curves and spirals, and `profile_pieces` a profile's tangents and
  vertical curves, so each can take its own style component.
  `alignment_masked_ranges` gives the station ranges an alignment hides,
  `profile_view_axes` a profile view style's axis intervals, tick sizes and
  text heights, `marker` a marker style's point shape and size,
  `label_tick` / `label_line` a label's tick block and leader line,
  `band_height` a data band's height, `code_set` / `code_set_defaults` a code
  set's styles, and `corridor_feature_line_groups` a corridor's feature lines
  grouped by region. `LabelText` gains the text component's attachment,
  rotation, x/y offsets, gap and anchor point; station formats add the
  `9+99.99` and whole-station options. Alignment geometry points keep every
  join inside compound pieces and are named BP, EP, PI, PCC, PRC and SPI.

- **Civil 3D classes** - `classes::civil` names the `AECC_*` classes:
  `kind_of` / `ArchEntityData::civil_kind` give alignments, profiles, profile
  views, TIN surfaces, corridors, assemblies, subassemblies, parcels, sample
  line groups and labels; `object_kind_of` / `ArchObject::civil_kind` sort the
  dictionary objects into styles, label styles, display representations,
  settings and profile elements. `ArchEntityData::tin_surface` reads a TIN
  surface's stored triangulation (points, triangles, neighbors, hidden flags),
  which the drawing's proxy graphics reduce to a bounding box.
  `alignment_elements` / `alignment_polylines` read an alignment's design
  elements and solve its centerline exactly: fixed, floating and free lines
  and arcs, spirals, free and floating spiral-curve(-spiral) groups, free
  spirals, free spiral-line-spirals, spiral-spiral-curves ending at their
  stored point, and reverse spiral-curve-spiral pairs. An element this crate
  cannot decode ends the polyline instead of being guessed.
  `profile_polylines` reads a profile's station/elevation tangents and joins
  them with their vertical curves, `profile_view_frame` a profile view's
  placement, ranges and vertical scale, and `corridor_feature_lines` a
  corridor's baseline and feature lines with their stations.
  `alignment_start_station` and `alignment_geometry_points` (POB, TS, SC, PC,
  ...) give stations along the solved centerline. `profile_pvis` lists
  a design profile's PVIs and vertical curve lengths, `label_stations` the
  stations a label group places labels at, `label_anchor` a single label's
  position, and `sample_lines` the stations and swath of a sample line group.
  `ArchObject::label_text` reads a label text component (its format with
  static text, property fields and their precision/station/percent options,
  text height and offset; `parse_format` and `LabelPart::format_value`
  render it), `ArchObject::inline_strings` the formats a style stores, and
  `sample_line_name_template` a sample line group's naming template.
  `subassembly_shape` reads the points and links a subassembly last
  generated, `assembly_layout` an assembly's baseline point and which parent
  point each subassembly hangs from, and `subassembly_assembly` the assembly
  a subassembly belongs to.
  `classes::map3d` names the Map 3D display-management objects. The records
  stay in their containers and keep their native bodies on save.

- **Rotation of annotative block and text representations in DXF** - Group 50
  of a block or text object context is in degrees, but it was read and written
  as is while the rotation in memory is in radians, as DWG stores it and as
  `Insert::rotation` and the attribute representation hold it. A symbol rotated
  30 degrees came back as 30 radians. A representation that an earlier version
  wrote after editing holds radians in group 50 and now reads as degrees.
- **Custom drawing property fields** - `%<\AcVar CustomDP.<Name>>%`, the code
  AutoCAD writes for a custom drawing property, resolves to the property's
  stored text verbatim (name matched case-insensitively). It used to fall
  through to the system-variable lookup, which reformatted a value such as
  `12,5` as the point `12.000000, 5.000000, 0.000000`. An empty value shows
  `----`; a missing property stays unresolved.
- **Classes of added entities** - Saving as DWG now declares the class of
  every class-registered entity that the source file's class table lacks
  (MULTILEADER, WIPEOUT, ACAD_TABLE, IMAGE, ARC_DIMENSION, ...), as it already
  did for objects. Such an entity drawn into a file that never held one made
  AutoCAD refuse to open the drawing.
- **Attributed MINSERT arrays in DWG 2004+** - The INSERT/MINSERT reader now
  consumes the owned-object count that follows the attributes flag from R2004
  on. A MINSERT with attributes previously read its column count, row count
  and spacings one field early (for example 2 x 3 at 15/10 came back as
  1 x 2 at 1.0/~0), and saving the drawing kept the wrong array.

### 0.6.8

- **Symbol names (issue #237)** - Names are compared as AutoCAD compares
  them: each letter upper-cases to one letter, and a non-ASCII letter never
  folds into an ASCII one. `Yazı` and `YAZI`, or `Straße` and `STRASSE`, stay
  distinct table entries.
- **SPLINE from DWG to DXF (issue #234)** - A DWG to DXF save keeps the
  SPLINE closed flag and clamps periodic NURBS control points to valid
  parameters.
- **Current styles in DWG writes (issue #227)** - A DWG save keeps the
  current text and dimension styles (`$TEXTSTYLE`, `$DIMSTYLE`) by resolving
  their names to table handles.
- **Dimension names (issue #215)** - The dimension text style and linetype
  names are written and resolved from their names rather than dropped.
- **BLOCKPROPERTIESTABLE (issue #183)** - Group 93 is read as a value
  followed by three flags, not as a flag count.
- **VBA_PROJECT (issue #184)** - The section's BL is treated as its size, so
  files that previously failed the strict read load.
- **Header variables (issues #196, #211, and #222)** - The DWG reader keeps
  `ACADMAINTVER`, `DIMTXTDIRECTION`, `DIMALTMZF`/`DIMALTMZS`,
  `DIMMZF`/`DIMMZS`, `CSHADOW`, and the UCS and paper-space UCS orthographic
  origins. `UNITMODE` and `DIMUNIT` round-trip, the R13 `DIMFIT` stays apart
  from `DIMATFIT`, and the DXF reader also keeps `$PELLIPSE` and
  `$PUCSBASE`.
- **UNITMODE (issue #220)** - `header.unit_mode` is the single source for
  `$UNITMODE`, so a DXF write no longer uses a second value.
- **Dimension header names (issue #217)** - `DIMTXSTY`, `DIMLTYPE`,
  `DIMLTEX1`, and `DIMLTEX2` are kept from both the DWG and DXF headers,
  defaulting to `Standard` and `ByBlock`.
- **Code pages and CIF escapes (issues #191, #209, #213, and #216)** - A
  pre-R2007 CIF escape is decoded only when the code page cannot hold the
  character, and a stand-in code page row does not gate it. In R2007+ UTF-8
  and UTF-16 text a CIF escape is content. Characters are escaped only when
  the code page encodes them onto a different one, and Shift_JIS yen is
  written as a bare backslash.
- **MTEXT escapes (issue #212)** - `\U+XXXX` takes exactly four hex digits,
  so `20\U+00B0C` is `20`, U+00B0, then `C`.
- **Image definition reactors (issue #204)** - `IMAGEDEF` and
  `RASTERVARIABLES` write their owner dictionary and reactor handles, so
  AutoCAD's External References palette no longer lists images as
  unreferenced after a DXF round trip.
- **Unknown DWG code pages (issue #202)** - An unknown code page index still
  falls back to ANSI_1252, but the read now reports a warning naming it.
- **Same-version saves (issue #199)** - A DWG save keeps an object whose
  class is not registered instead of dropping it.
- **MTEXT columns (issue #198)** - For R2007 to R2013 the column layout is
  written as ACAD extended data instead of group 50, so the rotation no
  longer reads back as a column height. Older versions write no columns, and
  the reader restores `column_data`.
- **Legacy TABLE cells (issue #193)** - Below R2007 an empty text cell keeps
  an empty string, the text follows the value handle that is written, and
  R2000 colors use the full color record.
- **Binary DXF integers (issue #190)** - An integer that does not fit its
  group's width is an error instead of being silently truncated.
- **Clockwise HATCH arcs (issue #159)** - A clockwise arc edge is stored with
  complementary angles in DXF, so a round trip keeps its direction.
- **DWG header current names (issue #186)** - The current text style,
  linetype, and dimension style resolve to names from their handles.
- **FreeBSD aarch64** - `sysctlbyname`'s name parameter uses `c_char`, and CI
  checks both FreeBSD targets.
- **MTEXT paragraph end properties** - `MTextParagraph::end_properties` holds
  the span properties in effect where a paragraph ends: at its break (`\P`,
  `\N`, `^J`, a raw line feed, `\p;`) or at the end of the text. An empty
  paragraph has no spans, so this is the only record of the height, font and
  colour its line is set in; groups closed before the break do not apply to
  it (issue #229). Plain-text parsing records the `%%u`/`%%o` state at its
  breaks. Breaking: struct literals of `MTextParagraph` need
  `end_properties: SpanProperties::default()` or `..Default::default()`.
  Serde input without the field reads as the default (issue #231).
- **DWG allocation budget** - `DwgReadOptions::max_decompressed_bytes` caps the
  total decompressed bytes one read allocates across sections and system pages,
  so a small crafted file fails with a `DxfError` instead of exhausting memory.
  Buffers sized from file data are now reserved fallibly, turning an allocation
  failure into a `DxfError` rather than a process abort (issue #226).
- **Annotative context data** - AutoCAD does not store the R2010
  file-to-extension-dictionary bit on object-context leaves. 0.6.7 read that
  bit and rejected drawings whose first failure was an aligned-dimension,
  text, MTEXT, leader, or hatch context record (issue #177). MLeader records
  that follow the ODA layout still use the extra bit.
- **Elliptic hatch edges** - DXF groups 50 and 51 are circular angles. The
  model and DWG keep the ellipse parameter, and a DXF round trip converts
  between the two, including hatch context boundaries. The parameter stays in
  the same revolution as the angle, so 300° and 424° come back unchanged
  (issue #178).
- **Arch records in DXF** - A non-R12 save no longer refuses the whole file
  because an AEC object has no DXF body. Those objects are omitted, along
  with dictionary entries and XDATA handles that point at them. An Arch entity with cached
  proxy graphics is written as `ACAD_PROXY_ENTITY`. An entity with neither a
  DXF body nor proxy graphics is omitted. `DxfWriter::omitted_architecture_records`
  lists what was left out. An R12 save still fails, because R12 has no proxy
  entity (issue #179).

### 0.6.7

- **ACAD Arch** - Reads and preserves AEC, structural, and building-systems
  classes. A same-version DWG save writes the original class record with the
  entity's current common properties. `wall`, `door`, and `window` build an
  AC1032 drawing from parameters, on the sample ACAD layers unless another
  layer is named. `decode` reads any Arch class into strings, handles,
  placement, and proxy profiles. Supported edits update native parameters and
  cached graphics together and return `ArchEditError` when the layout cannot
  change. See the [Arch API](src/classes/arch/API.md).
- **DIMASSOC point references without objects** - A point reference that
  snaps to no object, such as the `_End` last point AutoCAD chains after a
  perpendicular snap, carries no main sub-entity. DWG and DXF read and write
  it without subent type, GS marker, and xref paths. Those drawings previously
  failed the strict read.
- **Modeler tails** - The silhouette count stays in the wireframe block,
  including zero, as in ODA DWG section 20.4.41. A missing count is not
  treated as a material tail. An R2007 solid-history region accepts a profile
  stored as a body. AcDs wireframe stubs write the silhouette count even when
  the isoline cache is absent (issue #170).
- **Associative arcs** - An edge arc carries three points and four scalars,
  except a terminal AC1024 arc, which AutoCAD writes with three (radius, start
  and end angle) and whose main stream ends exactly after the third. That
  record is decoded with three scalars and written back as it was read. Any
  other shorter record (AC1027 and later, a nested arc, bits left after the
  third scalar, or fewer than three scalars) is not accepted as a decoded arc.
- **Block Properties Tables** - Numeric rows and ordered DXF fields
  round-trip. Each column stores two parameter handles, in DXF field order.
  Unsupported value types are rejected instead of dropping the table.
- **Constraint groups** - Pre-R2013 groups serialize inline, without a root
  entry or class registry. Geometric dependency subentities keep their class
  fields. Polylines whose vertices are all unnumbered take ids from their
  constraint edges on read, and DXF writes vertex ids only for R2010 and
  later. An unknown object that has only DXF groups fails the DWG write.
- **Objects added after a DWG read** - The writer appends the default class
  for an object whose class the source never used, including dynamic-block
  representation data, so a switched visibility state survives a save.
- **Serde reference and provenance retention** - With the `serde` feature,
  `EntityCommon` includes `layer_handle`, `linetype_handle`,
  `color_book_handle`, `face_visual_style_handle`, `edge_visual_style_handle`,
  `material_flags`, `material_handle`, `shadow_flags`, `plotstyle_flags`,
  `plotstyle_handle`, and `entity_mode`. `Spline.dwg_scenario` (including an
  embedded Helix spline) and `AssociativeObject.source_version` are included.
  Field-named input without these fields still deserializes: optional values
  default to `None` and flags to zero. Supplied values are retained without
  normalization. `preserve_storage_data_from` respects edits to these fields,
  including explicit `None` and zero. Raw DWG records, graphic bytes, and
  private document storage stay outside ordinary Serde.
- **Upright complex linetype elements (issue #108)** - `LineTypeComplexData`
  gains `upright` (`U=`, element flag 0x08) beside `absolute_rotation`. It is
  read from DXF and DWG, written to DWG and DXF R2013+, and becomes relative
  rotation in older DXF.
- **Angular dimension measurements** - Constructors and transforms store an
  angular dimension's file measurement in radians. `Dimension::stored_measurement`
  returns that value. `Dimension::measurement` still returns degrees for
  angular types. The DXF writer sets bit 32 of group 70 when a dimension
  references its own block.
- **DXF angles (issues #132 and #174)** - Angle groups are written as the
  degree value that reads back to the stored radians. Elliptic hatch boundary
  angles follow the same degree-on-disk, radian-in-memory rule as circular
  edges.
- **Leaders (issue #176)** - R2000+ DWG does not store the hook flag, so a
  derived hook is what a read reports. A missing DXF group 74 means
  same-direction.
- **Entity visibility (issue #175)** - Only bit 0 of the DWG invisibility
  field hides an entity.
- **R2010 object-context dictionary** - The writer emits the bit the reader
  already consumed, so annotative context round-trips stay aligned.
- **Dimension arrow blocks** - `DIMBLK`, `DIMBLK1`, `DIMBLK2`, `DIMLDRBLK`,
  `DIMARCSYM`, and `DIMFXLON` are kept through DXF and DWG. An arrow handle
  that names no block is written as the default arrow.
- **Header extents** - A DWG save keeps `EXTMIN` and `EXTMAX` when the
  document already has them. Extents are computed only when they are still
  the empty defaults.
- **OLE frames** - The DWG reader fills the source application from the
  storage's CompObj stream. Static-metafile CONTENTS that begin with a header
  copy are read. Damaged DXF group 310 chunks are skipped instead of
  panicking.
- **INSERT** - The attribute `SEQEND` keeps its handle on DXF writes.
  `explode_from_document` refuses `MINSERT`. Callers that expand an array
  cell by cell can use the block's base-relative entities.
- **Multileader leader linetype** - A ByBlock leader linetype stays ByBlock,
  including when the linetype is missing.
- **Layouts** - The DXF layout dictionary is resolved from named membership.
  An ownerless `ACAD_LAYOUT` member is accepted and its owner is completed,
  including pre-R2000 drawings. Implicit paper space applies only to the
  active layout (issue #123). Attributes of a paper-space INSERT keep their
  owner (issue #119).
- **R11 and R12** - Shared `*D` dimension block names no longer collapse every
  dimension picture onto one block. R12 writes keep `AcadAnnotative` when
  extended data references it. `PELLIPSE` is preserved.
- **Wipeout and alignment grips** - A polygonal wipeout clip ring is closed on
  DXF write. Alignment grip orientation is read and written as group codes
  140/141/142.
- **ACIS** - Offset spline surfaces (`offsur`) read and write. SAT record
  sequence numbers are read in every version.
- **Fields and MTEXT** - Object fields can measure polylines and ellipses. A
  trailing `%%` in MTEXT is kept.
- **3D import** - STL, OBJ, COLLADA, glTF, and FBX share one mesh assembler.
  glTF and COLLADA instances use their node graphs. FBX applies local
  transforms together with parent models.
- **DWG writes** - Entity mode is looked up once per owner. Class-table and
  dictionary-index walks follow handle order, so two reads of one drawing
  write the same bytes. Layer viewport overrides use the registered extension
  dictionary. Table and multileader styles are written only for the versions
  that introduced them.

#### Breaking API changes

- `LineTypeComplexData` gains `upright`. Struct literals need `upright: false`
  or `..Default::default()`. Serde input without the field reads as `false`.
- The Serde structs above gain fields. Field-named input without them still
  deserializes. Positional formats need a separate compatibility strategy.
- `CadDocument::rename_layer`, `Table::add`, `Table::rename`, plot-style
  `from_bytes` and `to_bytes`, sheet-set `parse_xml`, `from_xml`,
  `from_bytes`, `read`, and `write`, and
  `CadDocument::dynamic_block_properties` return `DxfError` instead of
  `String`.

### 0.6.6

- **Optional DWG parallelism (issue #156)** - Adds a default-enabled `parallel`
  Cargo feature for native DWG reading and writing. Disabling default features
  omits acadrust's Rayon dependency and runs its work on the calling thread.
  Applications already using `default-features = false` must explicitly enable
  `parallel` to retain native parallelism; WebAssembly remains sequential.
  Documents how to reuse an application-owned Rayon pool to limit concurrency.
- **Constraint-group interoperability (issue #135)** - Corrects R2010 circle
  and arc layouts and native inline DWG/DXF output. Sparse node IDs no longer
  act as array counts. Unsupported groups retain bounded DWG records with
  diagnostics, and DXF export rejects undecoded groups instead of dropping them.
  Adds source-only Rust regressions and an AutoCAD validation harness.
- **DWG mesh face budget (issue #141)** - MESH faces are no longer capped at a
  fixed 250,000 faces and 1,000,000 indices. The cap scales with installed and
  available memory (never below those historical limits) and can be replaced
  with `DwgReadOptions::with_mesh_limits` or the `max_mesh_faces` and
  `max_mesh_face_indices` fields, or removed with
  `DwgReadOptions::with_unlimited_mesh`. A mesh that still exceeds the
  budget is kept up to the cap and reported.
- **DWG allocation safety (issues #149 and #151)** - Validates AC18 and AC21
  page-map, section-map, page, and section sizes before allocating or
  decompressing. Small AC18 section padding is kept and reported. Declarations
  above twice the parsed page capacity are rejected.
- **Decode failures stay errors** - An unrecognized modeler payload or a panic
  inside a record becomes a diagnostic or a parse error. Failsafe keeps a
  non-entity whose framing and common data are intact.
- **R2004 surfaces and R2007 solid history (issue #159)** - R2004 surfaces keep
  the second modeler body while the extra-body flag is set. R2007 history
  regions accept a bare SAB with no bit length. Plane-surface actions from
  that era end after the parameter body.
- **Legacy polyline vertex order (issue #160)** - R13 through R2000 polyline
  vertices follow the next-entity chain.
- **BLOCK marker XDATA (issue #154)** - Structural BLOCK markers keep their
  common entity data and XDATA through DXF and DXF–DWG–DXF conversions.
- **Unknown DWG entities (issue #145)** - DWG-only unknown entities are written
  as `ACAD_PROXY_ENTITY` records, including proxy graphics, opaque class
  payloads, and references. A payload that cannot be represented returns an
  error.
- **Empty constraint groups (issue #146)** - An R2013+ `ASSOC2DCONSTRAINTGROUP`
  with no nodes still writes the root, class table, and registry. Pre-R2013
  output keeps the short form.
- **R2007 color names (issue #152)** - Optional color and book names are read
  from the text stream, so later main-stream fields stay aligned.
- **Frame-only MTEXT (issue #142)** - R2018 frame-only MTEXT writes its
  annotative and column fields without a fill payload.
- **Paper-space block names (issue #143)** - Layout block names stay unique,
  and the active paper block follows its header handle.
- **Alignment grips (issue #144)** - Alignment grip orientations are three
  doubles at group codes 140/141/142. Older acadrust output still reads.
- **Table merged ranges** - Canonicalizing, applying, and writing merged ranges
  is bounded by the table size.
- **Silhouette wireframes** - Silhouette counts are read and written whether or
  not isolines are present.
- **Truncated DWG records** - Truncated AC1014 header trailers are accepted,
  and truncated associative dependencies are preserved.
- **Explode, mirror, and rotate** - Explode follows more AutoCAD results for
  leaders, dimensions, tables, wipeouts, MLINE caps, MLEADER breaks, hatches,
  and modeler boundaries. Mirror is split into focused operations. Entity
  tools include `ROTATE` and `ROTATE3D`.
- **AC1009 R11/R12** - Documents Release 11 and Release 12 as the shared AC1009
  DWG format and expands native fixture coverage. See
  [R11/R12 support status](src/docs/ac1009_support.md).
- **Provenance (issue #153)** - Records ACadSharp attribution and the DWG
  specification sources in [third-party notices](THIRD_PARTY_NOTICES.md).
- **Benchmarks (issue #148)** - Adds a fixture-free mixed-content AC1032 DWG
  benchmark.

### 0.6.5

- **Genuine DXF R12 output** - `DxfWriter::with_version(DxfVersion::AC1009)`
  writes a real R12 file: no handles, CLASSES or OBJECTS, R12 table records,
  and R12 entities only. LWPOLYLINE becomes a 2D POLYLINE with its bulges,
  SPLINE/ELLIPSE/HELIX become polylines, HATCH becomes an anonymous `*X` block
  with clipped pattern lines or SOLID strips, MTEXT becomes TEXT lines, and
  names are mapped to valid R12 symbols. Documents that merely carry `AC1009`
  keep being written as R13 by default.
- **Explode fidelity** - SPLINE now explodes along the evaluated NURBS curve
  (rational and non-uniform knots) instead of the control polygon; MTEXT
  explodes to one TEXT per line with formatting codes removed, aligned by its
  attachment point. INSERT restores block definitions and rotated array
  positions, and resolves inherited ByBlock transparency and linetype.
- **Audit and recovery** - Adds document audit and repair APIs and DXF/DWG
  recovery results. Preserves bounded auxiliary DWG records after decode
  failures and keeps orphaned geometry out of model space.
- **Plot styles and dynamic blocks** - Adds CTB/STB plot-style table codecs,
  dynamic-block defaults and saved instance properties, editable classes, and
  corrected dynamic-block references and visibility serialization.
- **AC1009 fidelity** - Preserves legacy header settings, table and entity
  identities, font resolution, encodings, and native mesh data, with regression
  coverage from CAD-created R12 drawings.
- **ACIS modeler data** - Preserves binary face and edge colors, adds
  `SatDocument::split_bodies`, and fixes wireframe data, spline pcurves,
  optional BODY history handles, and boolean solid-history trees.
- **Metadata and geometry** - Preserves drawing summary properties,
  block-record XDATA, spline parameterization and creation flags, dimension,
  polyline, and MTEXT data, decimal tab alignment, hatch gradients, and color
  book names. Corrects TEXT/SHAPE angle units and binary numeric/string output.
- **Viewports and document references** - Preserves viewport on/off, grid, and
  shading settings, layout owners and back-references, copied block object
  graphs, table handles, and APPID identities.
- **DWG decoding and interoperability** - Supports R2010 inline constraint
  groups, associative geometry dependencies, large sections, and large DGN
  stroke patterns. Reports malformed header errors and corrects dimension
  flag mapping, class declarations, and complex linetype mode bits.
- **Colors, performance, and testing** - Corrects reference ACI palette
  intensities, exposes the DWG EED decoder, and reduces DXF string allocations.
  Adds portable regression fixtures and explicitly ignores tests that require
  unavailable external DWG/SAT files.

### 0.6.4

- **AC1009 import parity** - Incorporates Ottosson's explicit legacy code-page
  override and AutoCAD-compatible plot defaults for synthesized layouts.
- **DXF header fidelity (issue #127)** - Writes and round-trips angle base,
  angle direction, elevation, thickness, fillet, and chamfer settings.
- **DWG linetype fidelity (issue #128)** - Plain dashed elements with native
  zero scales no longer become complex shape elements.
- **ACIS/DWG decoding (issue #129)** - Corrects generation-specific silhouette
  viewport widths and inline surface parsing. The supplied six-file corpus now
  reads strictly, retaining all reported 3DSOLID and SURFACE entities.
- **Table conversion (issue #130)** - Preserves merged cells, table row
  suppression, and table metadata through DWG/DXF conversions.
- **Legacy encodings (issue #131)** - Adds exact OEM, Mac Roman, and Johab
  decoding/encoding for legacy DXF and DWG text.
- **DWG data preservation (issue #132)** - Preserves named colors, table-record
  XDATA, nested INSERT attribute colors, and reports unsupported custom records
  instead of silently dropping them.
- **BricsCAD compatibility** - Fixes legacy binary DXF output promotion and
  DIMJOGANG degree/range handling. BricsCAD V20 still drops modern DWG
  TABLESTYLE suppression when reopening its own files.

### 0.6.3

- **DXF color interoperability** - Layers now emit the nearest ACI fallback
  alongside their exact true color.
- **DWG transparency interoperability** - Explicit transparency uses the
  standard `kByAlpha` method byte while legacy method-3 values remain readable.

### 0.6.2

- **AC1009/R12 DWG support** - Added native pre-R13 DWG read/write support,
  including fixed-layout headers, symbol tables, entity records, CRC checks,
  XDATA, and native entity codecs. Complete R12 fidelity remains in progress;
  see [AC1009 support status](src/docs/ac1009_support.md).

### 0.6.1

- **Fields and tables** - Added sheet-set, count, object-property, and table
  formula support, including numeric cell rendering and refresh-safe table
  formatting.
- **DWG/DXF fidelity** - Improved associative data, ACIS/SAB, summary info,
  table styles, legacy text, viewport metadata, spatial filters, and retained
  TrueType font flags and object references.
- **Round-trip reliability** - Preserved opaque records and extension data,
  repaired empty associative values, table-cell overrides, and legacy border
  visibility across conversions.

### 0.6.0

- **DXF color and class parsing** - Preserved unsigned `AcCmColor` values and
  accepted padded class object numbers.
- **DXF entity references** - Repaired AC1009 references, ATTRIB rotation and
  oblique-angle units, omitted DIMSTYLE defaults, and constant-time entity
  counting.
- **DXF AutoCAD compatibility** - Fixed output rejected by AutoCAD, including
  handle ownership, plot-view pointers, DATATABLE encodings, xref linetype
  localization, legacy escape handling, and raw-all geometry exclusions.
- **DXF metadata** - Preserved polyline vertex tangent angles, spline
  construction flags, hatch origin and pattern placement, current transparency,
  and standard parametric objects.
- **Import and copy behavior** - Localized nested-copy symbols, normalized
  named default layers and implicit Global materials, and exposed standard
  extension-dictionary creation.
- **DWG record fidelity** - Retained section object entities, source entity
  records, source class tables, and raw objects. Untouched records can be
  written verbatim, including records whose class table is renumbered.
- **DWG class and reference handling** - Preserved legacy class mappings,
  viewport layer overrides, duplicate layer records, ACAD_MLEADERSTYLE, and
  entity layer handles. An unresolved layer reference is now distinguishable
  from a real layer `0` reference (issue #113).
- **DWG object and visitor output** - Added `DwgReader::read_visiting`, made
  visitor commits deterministic, indexed owner-to-extension-dictionary lookup,
  and preserved object ordering by handle.
- **DWG modeler data** - Fixed external modeler blob extraction, 3DSOLID data,
  explicit spline numeric SAB roles, native constraint graphs and groups,
  standard spline constraint nodes, constrained ellipse fields, and native
  surface and region fixtures.
- **DWG header and string decoding** - Repaired lineweight and measurement
  round-trips and UTF-16 template parsing. The bit reader now decodes raw
  doubles without a heap allocation.
- **DWG AutoCAD round-trips** - Fixed hard-pointer plot-view references and
  multiple records that caused AutoCAD to reject or repair the output.
- **Spline behavior** - Clamped generated knot degrees to the control-point
  count. Splines now retain their DWG storage scenario so fit-point records
  expose when `closed` or `periodic` was not stated (issue #114).
- **MLINE behavior** - Preserved closed state and cap-suppression bits, and
  normalized MLINE flags across legacy escape handling.
- **MINSERT and colors** - Avoided oversized MINSERT reservations and color
  index overflow.
- **Block names** - De-duplicated DWG block names case-insensitively and
  numbered anonymous blocks in live block-control order.
- **Multiline attributes and MLEADER** - Repaired multiline attribute style
  handle ordering and made MLEADER explode include the full leader path,
  landing, and arrowhead.
- **Dimensions and transparency** - Fixed dimension affine transforms and
  quantized explicit transparency to match packed opacity. Unsupported current
  transparency is rejected before mutation.
- **Layer and hatch state** - Added layer descriptions and persisted the
  default hatch origin in drawing variables.
- **Materials and helixes** - Decoded procedural checker material maps and
  clarified persisted helix radius semantics.
- **Testing and tooling** - Added semantic document inventory, entity-atlas
  generation, portable AutoCAD and native-surface fixtures, raw-record
  regressions, and coverage for all repaired round-trip paths.

### 0.5.5

- **Cross-application compatibility atlas** — Added a 71-case entity atlas,
  version-aware fixtures, isolated-case validation, and generated audit matrices
  for AutoCAD and BricsCAD across AC1012 through AC1032.
- **DWG compatibility** — Improved AC1021 Reed-Solomon handling, legacy viewport
  records, class metadata, table styles, annotative context data, arc-aligned
  text, and complete database-record output.
- **ACIS and native surfaces** — Preserved solid-history edits, pcurves, NURBS
  data, SAT/SAB tokens, multi-body datastores, and lofted, revolved, swept, and
  extruded surface construction data across round trips.
- **DXF fidelity** — Corrected binary group-code widths, legacy space aliases,
  handle allocation, typed raw-record output, and audit failures in native
  surface records.
- **Stable editing and output** — Preserved opaque source data when editing
  known records and ordered written objects by handle for deterministic output.

### 0.5.4

- **DXF handle integrity (issue #64)** — Symbol-table control handles are preserved on read, so tables written by files with non-default handles no longer collide with file-sourced records on round-trip (LAYER and BLOCK_RECORD previously shared handle #1).
- **Root dictionary resolution (issue #64)** — The reader now resolves the NAMED OBJECTS DICTIONARY after reading the OBJECTS section. The writer emits the real root dictionary first, so consumers no longer audit away dictionaries, layouts, and materials as orphans.
### 0.5.3

- **DIMSTYLE text-style regression, part 2 (issue #64)** - The reader now re-points stale DIMSTYLE text-style handles at the file's same-named text style, so a ByBlock linetype handle can no longer leak into group 340.
- **MLine::close** - The CLOSED flag is set regardless of vertex count (rebuild geometry guards degenerate cases), restoring the API contract.
- **Table bounding box** - Unit test updated to the rotated-table-aware semantics: rows flow downward from the top-left insertion point.
- **DWG handle-less table entries** - Entries added without handles (e.g. Layer::new + layers.add) are assigned fresh handles on DWG save on a cloned document, so they no longer disappear from re-opened drawings and the handle map stays consistent.
### 0.5.2

- **DIMSTYLE text-style regression (issue #64)** - Fixed a 0.5.1 regression where a DXF round-trip wrote a ByBlock linetype handle as the DIMSTYLE text style (group 340): when the input file replaced the default Standard text style at a colliding handle, the surviving default DIMSTYLE kept pointing at the stale numeric handle. Stale text-style references are now re-pointed at the file's same-named text style on read.
- **Dimension fidelity** - Angular dimension quadrant measurements, radius/diameter point semantics, ordinate datum references, and dimension geometry/override consistency are preserved through round-trips.
- **ACIS enhancements** - Exact spline geometry is written, parametric pcurves decode, cone history radius semantics are defined, and solid boundary geometry is corrected.
- **Table entities** - Structural integrity is preserved and header suppression overrides are honored.
- **MText / Tolerance** - MText columns are encoded safely and preserved in DXF; geometric tolerance orientation and style identity are preserved.
- **Curves and surfaces** - Spline transformed geometry with tangents and tolerances, helix transform precision, world-space circle and arc bounds, circle thickness in bounds, and persistent center mark / centerline association metadata.
- **Hatch / Wipeout / Sketch** - Hatch boundary flags are preserved, wipeout geometry and display data survive with frames visible by default, and freehand sketch settings round-trip.
- **Layers and color books** - Layer color book identity survives DWG, DXF, and layer-state round-trips; layer rename references are preserved; the current layer state is restored on DWG save and child entity ownership is kept.
- **Transparency** - The inheritance method is preserved with a serde-friendly enum shape.
- **DWG saves** - AC1015 records are preserved, saved viewport cameras are restored, and earlier round-trip regressions are repaired.

### 0.5.1

- **Docs cleanup** - Removed the stale "IFCCAD foundation" feature bullet from the README (the feature never shipped in the published crate).

### 0.5.0

- **BricsCAD / AutoCAD 2026 compatibility** — Round-tripped DXF files now open without the recovery prompt: EED handles are decoded/encoded big-endian, `$PSTYLEMODE` is written as a boolean (290) so layer plot-style references validate, the ACAD RegApp record is emitted first, built-in materials use the minimal form, unrestorable associative-framework objects and empty map file names are dropped, dictionary-with-default records match BricsCAD's export, and `$CELWEIGHT` is sanitized to a valid lineweight.

- **DXF read/write cycle stability** — Handle-less records (R12-era files) receive handles, colliding defaults are re-handled, `DictionaryWithDefault::default_handle` follows remapped objects, MLINESTYLE angles round-trip in degrees/radians symmetrically, and NOD entry ownership matches what the writer emits. Duplicate handles and dangling references that made CAD applications discard drawings are gone.

- **DWG decoding fixes** — AC15 (R13–R2000) files whose AuxHeader sits behind the Handles section now read fully (AcDbObjects inferred from the Classes-to-Handles gap); code-page strings and MIF `\U+XXXX` escapes decode correctly, with unmappable characters written as MIF escapes.

- **AC1032 writer fixes (issue #45)** — `$ACADMAINTVER` uses group code 90, manually added layers get real non-zero handles below `$HANDSEED`, and LAYER records carry the required 390 plot-style pointer.

- **LWPOLYLINE down-save** — Plain 2D polylines are written as LWPOLYLINE for R2000+ output instead of the legacy POLYLINE/VERTEX/SEQEND form, matching what CAD applications expect (issue #63 follow-up).

- **DXF hard-owner alignment (issue #63)** — `ACAD_FIELD` is written as a hard owner (360) so applications no longer erase it; remaining NOD entries match BricsCAD's own export.

- **Community contributions** — Solid history graph management, exact ACIS spline topology, lump/shell chain traversal, block record base points, viewport shadow layer normalization, case-insensitive space records, entity extension-dictionary remapping, large mesh face stream preservation, and dimension definition point fixes.


### 0.4.1

- **MTEXT formatting** — Added a structured MTEXT format parser with richer control-code handling, including escaped semicolons, caret codes, legacy `%%u`/`%%o`/`%%nnn` text codes, line-spacing style, and relative-vs-absolute height scalars.

- **Expanded entity coverage** — Added read/write and round-trip support for `HELIX`, `ACAD_TABLE` cell content, PDF/DWF/DGN underlay references and definitions, ACAD surface entities, SPATIAL_FILTER clip boundaries, complex linetype shapes/text, and additional surface/body/history fields.

- **ACIS and 3D solid reliability** — Improved planar B-rep and NURBS spline-surface output, transformed ACIS body geometry correctly, linked R2013+ 3DSOLID/REGION/BODY geometry to AcDs SAB blobs, and fixed several AcDs record pairing/search/index layouts.

- **DWG/DXF interoperability fixes** — Tightened DWG writer conformance for AutoCAD round-trips, R2018 MLEADER/MTEXT column handling, viewport and plot settings persistence, xref block preservation, ENC color/transparency decoding, spline scenario detection, dimension angles/group codes, TEXT thickness/generation flags, and POLYLINE routing by flags.

- **Performance and security** — Removed quadratic AcDs SAB scans, made `SatDocument::record()` O(1), bounded SAB end-marker searches, and added a JSON recursion depth limit to prevent stack-overflow denial of service in glTF import.


### 0.4.0

- **Annotative styles** — `TextStyle`, `DimStyle`, and `TableStyle` now carry an `annotative` flag, persisted the standard way via `AcadAnnotative` XDATA/EED in both DXF and DWG.

- **AcDbGeoData decode** — DWG reader now decodes the `AcDbGeoData` coordinate-system definition.

- **CANNOSCALE header vars** — Read/write support for the `CANNOSCALE` and `CANNOSCALEVALUE` header variables in DXF.

- **VPORT visual style** — Render mode / visual style is persisted through both DXF and DWG; duplicate and tiled `*Active` VPORT entries are preserved instead of being collapsed.

- **Layout paper dimensions** — Paper size and plot rotation are exposed on `Layout`.

- **DWG reader robustness** — Hatch boundary-handle counts capped with `safe_count`; raster-image / wipeout clip-boundary vertices retained; 3DFACE corners 2–4 always decode Z with BD-default; invalid page offsets from gap entries no longer computed.

- **DXF reader fixes** — Improved 3D-point header parsing, null entity-handle allocation, BlockRecord initialization ordering, and configurable default encoding. Mirrored explode now produces correct arc/ellipse handedness and OCS centers.

- **DWG roundtrip** — Roundtrip workflows across supported versions with newline sanitization and improved reader alignment handling.


### 0.3.4

- **DWG roundtrip expanded** — Roundtrip workflows now cover supported DWG versions end-to-end, with additional byte-level diagnostics and compatibility fixes in the writer pipeline.

- **DXF output compatibility** — ASCII and Binary DXF roundtrip support tightened across multiple versions, including symbol name sanitization, corrected subclass marker emission, and newline-to-`\P` paragraph marker conversion in Binary DXF strings.

- **ACIS downgrade support** — ACIS SAT/SAB handling now downgrades incompatible record layouts for older consumers, improving 3DSOLID interoperability.

- **AC1021 encoding fix** — Corrected RS encoding behavior for AutoCAD 2007-class DWG files.


### 0.3.2

- **Entity explode** — `EntityType::explode()` decomposes complex entities (polylines, hatches, meshes, dimensions, etc.) into simpler primitives (lines, arcs, faces); `CadDocument::explode_entity()` allocates handles automatically

- **Centralized transform/mirror/translate** — Transformation logic extracted from 38 entity files into `translate.rs`, `transform.rs`, and `mirror.rs` modules; all Entity trait implementations delegate to these centralized functions. Direct `EntityType` dispatch methods added (`entity.translate()`, `entity.apply_transform()`, `entity.mirror_x()`, etc.) alongside the existing trait-based API.

- **DWG parser/writer fixes**

### 0.3.0

- **ACI color support** — Full 256-entry AutoCAD Color Index (ACI) to RGB lookup table, `Color::rgb()` resolves index colors, `Color::approximate_index()` finds nearest ACI match for true colors

- **Hatch edge fix** — Corrected hatch edge reading/writing issues

- **LwPolyline bulge fix** — Fixed bulge value handling in parser and writer

- **Performance optimizations** — Zero-allocation number formatting with `itoa`/`ryu`, buffered I/O, reduced memory allocations throughout DXF read/write pipeline. Parsing/writing speed are dramatically increased.

- **Table entry deduplication** — `add_or_replace` for table entries eliminates handle collisions during read

#### Breaking API change

- **`BlockRecord` entity storage** — `BlockRecord` now stores `entity_handles: Vec<Handle>` instead of owning entities directly. All entities live in flat storage inside `CadDocument` with O(1) handle-based lookup. If you accessed block entities directly, use `doc.get_entity(handle)` instead:
  ```rust
  // Before (0.2.x): iterating block entities directly
  // for entity in &block_record.entities { ... }

  // After (0.3.0): resolve handles through the document
  for &handle in &block_record.entity_handles {
      if let Some(entity) = doc.get_entity(handle) {
          // use entity
      }
  }
  ```
  The `CadDocument` public API (`add_entity()`, `entities()`, `get_entity()`, `get_entity_mut()`) is unchanged.

### 0.2.10

- **Paper space & layout support** — `add_paper_space_entity()`, `add_entity_to_layout()`, `add_layout()` API for creating viewports in multiple paper space layouts
- **Correct DXF paper space structure** — Active layout (`*Paper_Space`) entities in ENTITIES section with code 67; non-active layouts (`*Paper_Space0`, `*Paper_Space1`, …) entities inside BLOCK definitions
- **AutoCAD AUDIT compatibility** — Fixed code 67 paper space flag, MLineStyle angle conversion (radians→degrees), AcDbPlotSettings flag, viewport owner handles
- **DXF reader** — Proper handling of code 67 (paper space flag) in common entity parsing

### 0.2.9

- **ACIS 3DSOLID write support** — SAT text builder (R2000–R2007) and SAB binary (R2013+) with primitives: box, wedge, pyramid, cylinder, cone, sphere, torus
- **`SatDocument` builder API** — `add_plane_surface`, `add_cone_surface`, `add_sphere_surface`, `add_torus_surface`, `add_straight_curve`, `add_ellipse_curve`
- **208/208 DWG roundtrip integrity** — Zero field drift across 26 entity types × 8 versions

### 0.2.8

- **DWG binary read** — Full DWG reader for R13 through R2018
- **DWG binary write** — Full DWG writer for R13 through R2018
- **Handle resolution** — Automatic owner handle assignment after read

### 0.2.7

- **Optional serde support** — `Serialize`/`Deserialize` for all document types with `features = ["serde"]`
- **JSON/YAML round-trip** — Full document serialization and deserialization

### 0.2.6

- **41 entity types** — Added MultiLeader, Table, MLine, Mesh, Underlay, Ole2Frame, Wipeout, Shape, and more
- **Objects** — Dictionaries, Groups, Layouts, MLineStyle, MultiLeaderStyle, TableStyle, PlotSettings, Scale, Materials, VisualStyle, GeoData
- **CLASSES section** — Full read/write support
- **Extended data (XData)** — Full support for application-specific extended data
- **Reactors & extension dictionaries** — Read/write for all entity and object types

### 0.2.0–0.2.5

- ASCII and Binary DXF read/write
- Core entity types (Point, Line, Circle, Arc, Ellipse, Polyline, LwPolyline, Text, MText, Spline, Dimension, Hatch, Solid, Face3D, Insert, Viewport)
- Table system (Layer, LineType, TextStyle, DimStyle, BlockRecord, AppId, View, VPort, UCS)
- Encoding support (~40 code pages)
- Failsafe reading mode
- Unknown entity preservation

---
