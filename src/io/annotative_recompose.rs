//! Annotative objects saved down to an older format.
//!
//! A 2008+ AutoCAD that saves an annotative object to a format older than
//! the object (with SAVEFIDELITY = 1) does not store the object. It stores an
//! INSERT of an anonymous block in its place, with the object's handle and
//! layer and the XDATA `AcadAnnotativeDecomposition` (an MTEXT's INSERT has
//! `AcadAnnotativeMTextDecomposition` instead), and the anonymous block
//! holds one plain copy of the object per annotation scale, in the order the
//! scales were added, so the first one is the default. Each copy sits on a
//! layer of its own, `<layer> @ <scale>`, whose extension dictionary keeps an
//! `ASDK_XREC_ANNO_SCALE_INFO` XRecord: `70` 1, `340` the copy's SCALE, `340`
//! the original layer, `70` the view the copy is for (-1 every view, -2 model
//! space, otherwise one viewport). The root dictionary's
//! `ACDB_RECOMPOSE_DATA` XRecord lists the INSERTs to rebuild. An object with
//! one scale only is stored in place instead: the copy itself, with the
//! object's handle, on its scale layer, and listed itself. An MTEXT in columns
//! or with a frame is stored in pieces, a copy's first column being the copy
//! (see [`mtext_pieces`](super::mtext_pieces)).
//!
//! On open AutoCAD rebuilds each listed INSERT as the annotative object
//! again. The reader does the same: the first copy, on the original layer and
//! with the INSERT's handle, carrying one annotation context per scale built
//! from that scale's copy. The INSERT's block, the copies and their pieces,
//! their layers once nothing else is on them, and those layers' viewport
//! freezes are dropped.
//! The contexts take the handles the copies free, or one kept for the object
//! before anything is rebuilt, so every shard of a sharded read gives an
//! object the handles a single read does.
//!
//! Every annotative object is decomposed in saves to R2007 and older; block
//! references also in R2010 and R2013 ones. Block references, TEXT, MTEXT,
//! dimensions, hatches, leaders and multileaders are rebuilt; other kinds
//! stay as stored.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::mtext_pieces::{self, Pieces};
use crate::document::CadDocument;
use crate::entities::{Dimension, EntityType, MText, MTextColumnData};
use crate::objects::{
    DimContext, DimSubtype, Dictionary, HatchLoopContext, HatchScaleContext, LeaderContext,
    MTextColumns, MTextContext, ObjectContextData, ObjectContextKind, ObjectType, XRecordValue,
};
use crate::types::{Handle, Vector2, Vector3};
use crate::xdata::{ExtendedDataRecord, XDataValue};

/// The XDATA of a decomposition INSERT; an MTEXT's has an application of its
/// own.
pub(crate) const DECOMPOSITION_APPS: [&str; 2] = [
    "AcadAnnotativeDecomposition",
    "AcadAnnotativeMTextDecomposition",
];
const ANNOTATIVE_APP: &str = "AcadAnnotative";
const SCALE_INFO_KEY: &str = "ASDK_XREC_ANNO_SCALE_INFO";
const RECOMPOSE_KEY: &str = "ACDB_RECOMPOSE_DATA";
/// The view of a copy shown in every view.
const ALL_VIEWS: i32 = -1;
/// The view of a copy shown in model space only.
const MODEL_VIEW: i32 = -2;

/// One copy of a decomposed object, as its layer's scale record names it.
struct Copy {
    copy_layer: Handle,
    handle: Handle,
    scale: Handle,
    layer: Handle,
    view: i32,
    pieces: Pieces,
}

/// A DXF, and a DWG before R2018, say in the `AcadAnnotative` data alone that
/// an MTEXT is annotative; R2018 says it in the entity too. A text that has
/// columns and no annotation context is left as it is: R2018 would keep its
/// columns in the context.
pub(crate) fn mark_annotative_mtexts(document: &mut CadDocument) {
    let has_context = |mtext: &MText| {
        mtext
            .common
            .xdictionary_handle
            .and_then(|handle| match document.objects.get(&handle) {
                Some(ObjectType::Dictionary(extension)) => {
                    extension.get("AcDbContextDataManager")
                }
                _ => None,
            })
            .is_some()
    };
    let says_annotative = |mtext: &MText| {
        mtext.common.extended_data.records().iter().any(|record| {
            record.application_name.eq_ignore_ascii_case(ANNOTATIVE_APP)
                && matches!(
                    record
                        .values
                        .iter()
                        .rev()
                        .find(|value| matches!(value, XDataValue::Integer16(_))),
                    Some(XDataValue::Integer16(1))
                )
        })
    };
    let marked: HashSet<Handle> = document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::MText(mtext)
                if says_annotative(mtext)
                    && (mtext.column_data.column_type == 0 || has_context(mtext)) =>
            {
                Some(mtext.common.handle)
            }
            _ => None,
        })
        .collect();
    for entity in document.entities_mut_keep_raw() {
        if let EntityType::MText(mtext) = entity {
            if marked.contains(&mtext.common.handle) {
                mtext.is_annotative = true;
            }
        }
    }
}

/// A DWG from R2018 on keeps the columns of an annotative MTEXT in its
/// annotation contexts alone: give the text those of its default context.
pub(crate) fn read_annotative_mtext_columns(document: &mut CadDocument) {
    let dictionary = |handle: Handle| match document.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => Some(dictionary),
        _ => None,
    };
    let columns_of = |mtext: &MText| {
        let scales = mtext
            .common
            .xdictionary_handle
            .and_then(dictionary)
            .and_then(|extension| extension.get("AcDbContextDataManager"))
            .and_then(dictionary)
            .and_then(|manager| manager.get("ACDB_ANNOTATIONSCALES"))
            .and_then(dictionary)?;
        let (column_type, columns) =
            scales
                .entries
                .iter()
                .find_map(|(_, leaf)| match document.objects.get(leaf) {
                    Some(ObjectType::ObjectContextData(data)) if data.is_default => {
                        match &data.kind {
                            ObjectContextKind::MText(context) => {
                                Some((context.column_type, context.columns.as_ref()?))
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                })?;
        Some(MTextColumnData {
            column_type: column_type as i16,
            column_count: columns.num_heights,
            flow_reversed: columns.flow_reversed,
            auto_height: columns.auto_height,
            width: columns.width,
            gutter: columns.gutter,
            heights: columns.heights.clone(),
        })
    };
    let found: HashMap<Handle, MTextColumnData> = document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::MText(mtext)
                if mtext.is_annotative && mtext.column_data.column_type == 0 =>
            {
                Some((mtext.common.handle, columns_of(mtext)?))
            }
            _ => None,
        })
        .collect();
    if found.is_empty() {
        return;
    }
    for entity in document.entities_mut_keep_raw() {
        if let EntityType::MText(mtext) = entity {
            if let Some(columns) = found.get(&mtext.common.handle) {
                mtext.column_data = columns.clone();
            }
        }
    }
}

/// Rebuild every annotative object the drawing lists in
/// `ACDB_RECOMPOSE_DATA`. An object whose copies are not all described by
/// their layers' scale records, or of a kind without an annotation context
/// here, is left as stored.
pub(crate) fn recompose_annotative_objects(
    document: &mut CadDocument,
    shard_copies: &[(u64, u64)],
) {
    let Some((record, listed)) = recompose_list(document) else {
        return;
    };
    let owned = document.owned_dictionaries();
    // ACDB_RECOMPOSE_DATA also lists non-annotation objects such as tables.
    // Every copy needs a scale layer. Check the shared layer table before
    // reserving handles so shards still agree even if a local entity is absent.
    if !document
        .layers
        .iter()
        .any(|layer| scale_info(document, &owned, layer.handle).is_some())
    {
        return;
    }
    // One handle per listed object, kept before anything is rebuilt: an object
    // stored in place frees none for its context, and every shard of a
    // sharded read keeps the same ones.
    let kept: Vec<Handle> = listed.iter().map(|_| document.allocate_handle()).collect();
    let mut consumed = HashSet::new();
    if !shard_copies.is_empty() {
        let listed_handles: HashSet<_> = listed.iter().copied().collect();
        for &(insert, layer) in shard_copies {
            let insert = Handle::new(insert);
            if listed_handles.contains(&insert) && document.get_entity(insert).is_none()
                && scale_info(document, &owned, Handle::new(layer)).is_some() {
                    consumed.insert(Handle::new(layer));
                }
        }
    }
    let rebuilt: HashSet<Handle> = listed
        .into_iter()
        .zip(kept)
        .filter(|&(handle, kept)| recompose(document, &owned, handle, kept, &mut consumed).is_some())
        .map(|(handle, _)| handle)
        .collect();
    if !rebuilt.is_empty() {
        unlist(document, record, &rebuilt);
    }
    // Scale metadata alone is not evidence that a layer belongs to a
    // rebuilt object. The recompose record can also list unrelated objects.
    // The general and viewport-specific layers of one representation
    // share the same scale and original layer, including views with no copy.
    if consumed.is_empty() {
        return;
    }
    let split_views: HashSet<_> = consumed
        .iter()
        .filter_map(|&layer| scale_info(document, &owned, layer))
        .filter(|&(_, _, view)| view != ALL_VIEWS)
        .map(|(scale, base, _)| (scale, base))
        .collect();
    if !split_views.is_empty() {
        for layer in document.layers.iter() {
            if let Some((scale, base, ALL_VIEWS)) = scale_info(document, &owned, layer.handle) {
                if split_views.contains(&(scale, base)) {
                    consumed.insert(layer.handle);
                }
            }
        }
    }
    drop_unused_layers(document, &consumed);
}

/// The recompose record and the handles it lists (its 330 entries).
fn recompose_list(document: &CadDocument) -> Option<(Handle, Vec<Handle>)> {
    let record = document.named_objects_dictionary()?.get(RECOMPOSE_KEY)?;
    let Some(ObjectType::XRecord(xrecord)) = document.objects.get(&record) else {
        return None;
    };
    let listed = xrecord
        .entries
        .iter()
        .filter(|entry| entry.code == 330)
        .filter_map(|entry| entry.value.as_handle())
        .collect();
    Some((record, listed))
}

/// A copy layer's scale record: the scale, the original layer and the view.
fn scale_info(
    document: &CadDocument,
    owned: &HashMap<Handle, Handle>,
    layer: Handle,
) -> Option<(Handle, Handle, i32)> {
    let dictionary = document.extension_dictionary_handle_in(layer, owned)?;
    let Some(ObjectType::Dictionary(entries)) = document.objects.get(&dictionary) else {
        return None;
    };
    let Some(ObjectType::XRecord(record)) = document.objects.get(&entries.get(SCALE_INFO_KEY)?)
    else {
        return None;
    };
    let int = |value: &XRecordValue| match value {
        XRecordValue::Int16(v) => Some(i32::from(*v)),
        _ => value.as_i32(),
    };
    match record.entries.as_slice() {
        [version, scale, original, view]
            if version.code == 70
                && int(&version.value) == Some(1)
                && scale.code == 340
                && original.code == 340
                && view.code == 70 =>
        {
            Some((
                scale.value.as_handle()?,
                original.value.as_handle()?,
                int(&view.value)?,
            ))
        }
        _ => None,
    }
}

/// Rebuild the object listed as `handle`: the INSERT it was decomposed
/// into, or the object itself when it was saved with one scale only and sits
/// on its scale layer. `kept` is a free handle for a context the copies
/// leave none for. `None`, with nothing changed, when it cannot.
fn recompose(
    document: &mut CadDocument,
    owned: &HashMap<Handle, Handle>,
    handle: Handle,
    kept: Handle,
    consumed: &mut HashSet<Handle>,
) -> Option<()> {
    let entity = document.get_entity(handle)?;
    let block = match entity {
        EntityType::Insert(insert)
            if DECOMPOSITION_APPS
                .iter()
                .any(|app| insert.common.extended_data.get_record(app).is_some()) =>
        {
            let block = document.block_records.get(&insert.block_name)?;
            if !block.name.starts_with('*') {
                return None;
            }
            Some((block.name.clone(), block.entity_handles.clone()))
        }
        _ => None,
    };
    let members = match &block {
        Some((_, members)) => members.clone(),
        None => vec![handle],
    };
    let mut pieces: HashMap<Handle, Pieces> = members
        .iter()
        .filter_map(|&copy| {
            let entity = document.get_entity(copy)?;
            Some((copy, Pieces::of(document, entity, block.is_some())))
        })
        .collect();
    let mut in_pieces = HashSet::new();
    for piece in members.iter().flat_map(|copy| pieces.get(copy)).flat_map(Pieces::handles) {
        // A piece is named once, and names none.
        let own = Pieces::of(document, document.get_entity(piece)?, block.is_some());
        if !in_pieces.insert(piece) || own.handles().next().is_some() {
            return None;
        }
    }

    let mut copies = Vec::with_capacity(members.len());
    for copy in members {
        if in_pieces.contains(&copy) {
            continue;
        }
        let entity = document.get_entity(copy)?;
        let copy_layer = document.layers.get(&entity.common().layer)?.handle;
        let (scale, layer, view) = scale_info(document, owned, copy_layer)?;
        copies.push(Copy {
            copy_layer,
            handle: copy,
            scale,
            layer,
            view,
            pieces: pieces.remove(&copy).unwrap_or_default(),
        });
    }

    // One copy per scale, in the order of the copies: the one for every view,
    // else the one for model space. Copies for a single viewport are dropped.
    let mut per_scale: Vec<&Copy> = Vec::new();
    for copy in &copies {
        if copy.view != ALL_VIEWS && copy.view != MODEL_VIEW {
            continue;
        }
        match per_scale.iter_mut().find(|chosen| chosen.scale == copy.scale) {
            // Two copies for one scale and view: one of them would be lost.
            Some(chosen) if chosen.view == copy.view => return None,
            Some(chosen) if chosen.view == MODEL_VIEW => *chosen = copy,
            Some(_) => {}
            None => per_scale.push(copy),
        }
    }
    let first = *per_scale.first()?;
    if copies.iter().any(|copy| copy.layer != first.layer) {
        return None;
    }
    let layer = document
        .layers
        .iter()
        .find(|layer| layer.handle == first.layer)?
        .name
        .clone();

    let mut contexts = Vec::with_capacity(per_scale.len());
    for copy in &per_scale {
        let entity = document.get_entity(copy.handle)?;
        if std::mem::discriminant(entity)
            != std::mem::discriminant(document.get_entity(first.handle)?)
        {
            return None;
        }
        let factor = scale_factor(document, copy.scale)?;
        let entity = mtext_pieces::whole(document, entity, &copy.pieces);
        contexts.push((copy.scale, context_kind(document, &entity, factor)?));
    }

    // The object: the first copy, where the INSERT was.
    let decomposed = document.get_entity(handle)?.common().clone();
    let mut object =
        mtext_pieces::whole(document, document.get_entity(first.handle)?, &first.pieces).into_owned();
    let factor = scale_factor(document, first.scale);
    {
        let common = object.common_mut();
        common.handle = handle;
        common.owner_handle = decomposed.owner_handle;
        common.entity_mode = decomposed.entity_mode;
        common.layer = layer;
        common.layer_handle = Some(first.layer);
        common.raw_record = None;
        common.reactors = decomposed.reactors.clone();
    }
    if let EntityType::Insert(insert) = &mut object {
        for attribute in &mut insert.attributes {
            attribute.common.owner_handle = handle;
        }
    }
    let annotative_app = document.app_ids.get(ANNOTATIVE_APP).map(|app| app.handle.value());
    let acad_app = document.app_ids.get("ACAD").map(|app| app.handle.value());
    // Only a representation inside a decomposition block contributes
    // copy-specific overrides. A dimension stored in place owns its DSTYLE
    // pairs even when they match the scale or current style defaults.
    let style = match &object {
        EntityType::Dimension(dimension) if block.is_some() => {
            document.dim_styles.get(&dimension.base().style_name)
        }
        _ => None,
    }
    .cloned();
    // A block reference is annotative through its block and a multileader
    // through its own flag; an MTEXT has a flag besides the XDATA.
    let by_xdata = !matches!(object, EntityType::Insert(_) | EntityType::MultiLeader(_));
    match &mut object {
        EntityType::MText(mtext) => mtext.is_annotative = true,
        EntityType::MultiLeader(mleader) => mleader.enable_annotation_scale = true,
        _ => {}
    }
    {
        let data = &mut object.common_mut().extended_data;
        data.raw_dwg_eed
            .retain(|(app, _)| Some(*app) != annotative_app && Some(*app) != acad_app);
        if by_xdata {
            let mut marker = ExtendedDataRecord::new(ANNOTATIVE_APP);
            for value in [
                XDataValue::String("AnnotativeData".into()),
                XDataValue::ControlString("{".into()),
                XDataValue::Integer16(1),
                XDataValue::Integer16(1),
                XDataValue::ControlString("}".into()),
            ] {
                marker.add_value(value);
            }
            data.upsert_record(marker);
        }
        if let Some(style) = &style {
            prune_dimension_overrides(data, style, factor);
        }
    }

    if let EntityType::MText(mtext) = &object {
        mtext_pieces::join_fields(document, first.handle, &first.pieces, &mtext.value);
    }

    // Its annotation contexts.
    let manager = annotation_scales(document, handle, &mut object);
    // The copies go first: the contexts take their handles, then the one kept
    // for the object. An object stored in place is its own copy.
    let mut gone = in_pieces;
    if block.is_some() {
        gone.extend(copies.iter().map(|copy| copy.handle));
    }
    document.remove_entities(gone.iter().copied());
    if let Some((block_name, _)) = &block {
        if let Some(record) = document.block_records.remove(block_name) {
            for handle in [record.handle, record.block_entity_handle, record.block_end_handle] {
                forget(document, handle);
            }
        }
    }
    let mut spare = copies
        .iter()
        .map(|copy| copy.handle)
        .chain([kept])
        .collect::<Vec<_>>()
        .into_iter();
    for (index, (scale, kind)) in contexts.into_iter().enumerate() {
        let leaf = loop {
            match spare.next() {
                Some(free)
                    if document.get_entity(free).is_none()
                        && !document.objects.contains_key(&free) =>
                {
                    break free;
                }
                Some(_) => {}
                None => break document.allocate_handle(),
            }
        };
        let context = ObjectContextData {
            handle: leaf,
            owner_handle: manager,
            reactors: vec![manager],
            xdictionary_handle: None,
            class_version: 3,
            has_file_to_extension_dictionary: true,
            uses_legacy_mleader_context_base: false,
            is_default: index == 0,
            scale,
            kind,
        };
        document.register_object_context_class(context.class_name());
        document
            .objects
            .insert(leaf, ObjectType::ObjectContextData(Box::new(context)));
        add_entry(document, manager, &format!("*A{}", index + 1), leaf);
    }

    consumed.extend(copies.iter().map(|copy| copy.copy_layer));
    document.replace_entity_arc(handle, Arc::new(object));
    if !gone.is_empty() {
        redirect_reactors(document, &gone, handle);
    }
    Some(())
}

/// The drawing units per paper unit of `scale`.
fn scale_factor(document: &CadDocument, scale: Handle) -> Option<f64> {
    match document.objects.get(&scale) {
        Some(ObjectType::Scale(scale)) if scale.paper_units != 0.0 => {
            Some(scale.drawing_units / scale.paper_units)
        }
        _ => None,
    }
}

/// The rebuilt object's `ACDB_ANNOTATIONSCALES` dictionary, empty: in the
/// first copy's extension dictionary, which the object takes over with what
/// else it holds, or in a new one.
fn annotation_scales(
    document: &mut CadDocument,
    handle: Handle,
    object: &mut EntityType,
) -> Handle {
    let taken = object.common().xdictionary_handle.filter(|extension| {
        match document.objects.get_mut(extension) {
            Some(ObjectType::Dictionary(entries)) => {
                entries.owner = handle;
                true
            }
            _ => false,
        }
    });
    let extension = match taken {
        Some(extension) => extension,
        None => {
            let extension = new_dictionary(document, handle, true);
            object.common_mut().xdictionary_handle = Some(extension);
            extension
        }
    };
    let manager = child_dictionary(document, extension, "AcDbContextDataManager");
    let scales = child_dictionary(document, manager, "ACDB_ANNOTATIONSCALES");
    let old: Vec<Handle> = match document.objects.get_mut(&scales) {
        Some(ObjectType::Dictionary(entries)) => {
            entries.hard_owner_entries.clear();
            std::mem::take(&mut entries.entries)
                .into_iter()
                .map(|(_, leaf)| leaf)
                .collect()
        }
        _ => Vec::new(),
    };
    for leaf in old {
        document.objects.remove(&leaf);
        forget(document, leaf);
    }
    scales
}

/// The dictionary under `key` in `parent`, made when there is none.
fn child_dictionary(document: &mut CadDocument, parent: Handle, key: &str) -> Handle {
    let existing = match document.objects.get(&parent) {
        Some(ObjectType::Dictionary(entries)) => entries
            .get(key)
            .filter(|child| matches!(document.objects.get(child), Some(ObjectType::Dictionary(_)))),
        _ => None,
    };
    existing.unwrap_or_else(|| {
        let child = new_dictionary(document, parent, false);
        add_entry(document, parent, key, child);
        child
    })
}

fn new_dictionary(document: &mut CadDocument, owner: Handle, hard_owner: bool) -> Handle {
    let handle = document.allocate_handle();
    let mut dictionary = Dictionary::new();
    dictionary.handle = handle;
    dictionary.owner = owner;
    dictionary.hard_owner = hard_owner;
    document
        .objects
        .insert(handle, ObjectType::Dictionary(dictionary));
    handle
}

fn add_entry(document: &mut CadDocument, dictionary: Handle, key: &str, entry: Handle) {
    if let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&dictionary) {
        entries.add_entry(key, entry);
    }
}

/// The annotation context of one copy, from its placement. `factor` is the
/// copy's scale, in drawing units per paper unit.
fn context_kind(
    document: &CadDocument,
    entity: &EntityType,
    factor: f64,
) -> Option<ObjectContextKind> {
    Some(match entity {
        EntityType::Insert(insert) => ObjectContextKind::BlkRef {
            rotation: insert.rotation,
            insertion: insert.insert_point,
            scale_factor: Vector3::new(insert.x_scale(), insert.y_scale(), insert.z_scale()),
        },
        EntityType::Text(text) => ObjectContextKind::Text {
            horizontal_mode: text.horizontal_alignment as i16,
            rotation: text.rotation,
            insertion: Vector2::new(text.insertion_point.x, text.insertion_point.y),
            alignment: text
                .alignment_point
                .map_or(Vector2::new(0.0, 0.0), |point| Vector2::new(point.x, point.y)),
        },
        EntityType::MText(mtext) => ObjectContextKind::MText(MTextContext {
            attachment: mtext.attachment_point as i32,
            x_axis_dir: mtext.x_direction(),
            insertion: mtext.insertion_point,
            rect_width: mtext.rectangle_width,
            rect_height: mtext.rectangle_height.unwrap_or(0.0),
            extents_width: mtext.extents_width,
            extents_height: mtext.extents_height,
            column_type: i32::from(mtext.column_data.column_type),
            columns: (mtext.column_data.column_type != 0).then(|| MTextColumns {
                num_heights: mtext.column_data.column_count,
                width: mtext.column_data.width,
                gutter: mtext.column_data.gutter,
                auto_height: mtext.column_data.auto_height,
                flow_reversed: mtext.column_data.flow_reversed,
                heights: mtext.column_data.heights.clone(),
            }),
        }),
        EntityType::Dimension(dimension) => {
            ObjectContextKind::Dim(dimension_context(document, dimension)?)
        }
        // A multileader copy carries its scale's context as it is.
        EntityType::MultiLeader(mleader) => ObjectContextKind::MLeader(mleader.context.clone()),
        EntityType::Leader(leader) => ObjectContextKind::Leader(LeaderContext {
            points: leader.vertices.clone(),
            x_direction: leader.horizontal_direction,
            annotation_enabled: !leader.annotation_handle.is_null(),
            insertion_offset: Vector3::ZERO,
            endpoint_projection: leader.annotation_offset,
        }),
        EntityType::Hatch(hatch) => ObjectContextKind::HatchScale(HatchScaleContext {
            // The copy's pattern lines are already at its scale; the
            // context names the scale with the pattern's own.
            pattern_lines: hatch.pattern.lines.clone(),
            pattern_scale: hatch.pattern_scale * factor,
            // What AutoCAD writes in every scale context of a hatch.
            pattern_base: Vector3::new(1.0, 0.0, 0.0),
            loops: hatch
                .paths
                .iter()
                .map(|path| HatchLoopContext {
                    loop_type: path.flags.bits() as i32,
                    supports_context: true,
                    boundary: None,
                })
                .collect(),
        }),
        _ => return None,
    })
}

/// A dimension copy's context: its own block, text place and points.
fn dimension_context(document: &CadDocument, dimension: &Dimension) -> Option<DimContext> {
    let subtype = match dimension {
        Dimension::Aligned(dim) => DimSubtype::Aligned {
            dimline_pt: dim.definition_point,
        },
        Dimension::Linear(dim) => DimSubtype::Aligned {
            dimline_pt: dim.definition_point,
        },
        Dimension::Angular2Ln(dim) => DimSubtype::Angular {
            arc_pt: dim.dimension_arc,
        },
        Dimension::Angular3Pt(dim) => DimSubtype::Angular {
            arc_pt: dim.definition_point,
        },
        Dimension::Diameter(dim) => DimSubtype::Diametric {
            first_arc_pt: dim.angle_vertex,
            def_pt: dim.definition_point,
        },
        Dimension::Radius(dim) => DimSubtype::Radial {
            first_arc_pt: dim.definition_point,
        },
        Dimension::LargeRadial(dim) => DimSubtype::RadialLarge {
            first_arc_pt: dim.chord_point,
            ovr_center: dim.override_center,
            jog_point: dim.jog_point,
        },
        Dimension::Ordinate(dim) => DimSubtype::Ordinate {
            feature_location_pt: dim.feature_location,
            leader_endpt: dim.leader_endpoint,
        },
        Dimension::Arc(_) => return None,
    };
    let base = dimension.base();
    let block = document.block_records.get(&base.block_name)?.handle;
    Some(DimContext {
        def_pt: Vector2::new(base.text_middle_point.x, base.text_middle_point.y),
        is_def_textloc: true,
        text_rotation: base.text_rotation,
        block,
        b293: false,
        dimtofl: false,
        dimosxd: false,
        dimatfit: false,
        dimtix: false,
        dimtmove: false,
        override_code: 0,
        has_arrow2: false,
        flip_arrow2: base.flip_arrow2,
        flip_arrow1: base.flip_arrow1,
        subtype,
    })
}

/// A dimension copy carries the scale and its fit settings as overrides
/// (`ACAD` `DSTYLE`): DIMSCALE at the copy's scale, and DIMTOFL, DIMSOXD,
/// DIMATFIT, DIMTIX and DIMTMOVE. The scale is the annotation context's, so
/// it goes; the fit settings go where they only repeat the style.
fn prune_dimension_overrides(
    data: &mut crate::xdata::ExtendedData,
    style: &crate::tables::DimStyle,
    factor: Option<f64>,
) {
    let Some(record) = data.get_record("ACAD") else {
        return;
    };
    let values = &record.values;
    let Some(start) = values
        .iter()
        .position(|v| matches!(v, XDataValue::String(s) if s.eq_ignore_ascii_case("DSTYLE")))
    else {
        return;
    };
    if !matches!(values.get(start + 1), Some(XDataValue::ControlString(s)) if s == "{") {
        return;
    }
    let Some(end) = values[start + 2..]
        .iter()
        .position(|v| matches!(v, XDataValue::ControlString(s) if s == "}"))
        .map(|offset| start + 2 + offset)
    else {
        return;
    };
    let pairs = &values[start + 2..end];
    if pairs.len() % 2 != 0 {
        return;
    }
    let int = |value: &XDataValue| match value {
        XDataValue::Integer16(v) => Some(i32::from(*v)),
        XDataValue::Integer32(v) => Some(*v),
        _ => None,
    };
    let repeats_style = |code: &XDataValue, value: &XDataValue| -> bool {
        match (int(code), value) {
            (
                Some(40),
                XDataValue::Real(v) | XDataValue::ScaleFactor(v) | XDataValue::Distance(v),
            ) => factor.is_some_and(|factor| (v - factor).abs() <= 1e-9 * factor.abs().max(1.0)),
            (Some(172), v) => int(v) == Some(i32::from(style.dimtofl)),
            (Some(175), v) => int(v) == Some(i32::from(style.dimsoxd)),
            (Some(289), v) => int(v) == Some(i32::from(style.dimatfit)),
            (Some(174), v) => int(v) == Some(i32::from(style.dimtix)),
            (Some(279), v) => int(v) == Some(i32::from(style.dimtmove)),
            _ => false,
        }
    };
    let kept: Vec<XDataValue> = pairs
        .chunks(2)
        .filter(|pair| !repeats_style(&pair[0], &pair[1]))
        .flatten()
        .cloned()
        .collect();
    if kept.len() == pairs.len() {
        return;
    }
    let mut values = values.clone();
    if kept.is_empty() {
        values.drain(start..=end);
    } else {
        values.splice(start + 2..end, kept);
    }
    if values.is_empty() {
        data.remove_record("ACAD");
    } else {
        let mut record = ExtendedDataRecord::new("ACAD");
        for value in values {
            record.add_value(value);
        }
        data.upsert_record(record);
    }
}

/// Objects that listed a copy as a reactor (a hatch's boundary) list the
/// rebuilt object instead.
fn redirect_reactors(document: &mut CadDocument, gone: &HashSet<Handle>, handle: Handle) {
    let listing: Vec<Handle> = document
        .entities()
        .filter(|entity| entity.common().reactors.iter().any(|r| gone.contains(r)))
        .map(|entity| entity.common().handle)
        .collect();
    for listed in listing {
        if let Some(entity) = document.get_entity_mut(listed) {
            let reactors = &mut entity.common_mut().reactors;
            let mut seen = false;
            reactors.retain(|reactor| {
                if gone.contains(reactor) || *reactor == handle {
                    !std::mem::replace(&mut seen, true)
                } else {
                    true
                }
            });
            for reactor in reactors.iter_mut() {
                if gone.contains(reactor) {
                    *reactor = handle;
                }
            }
        }
    }
}

/// Drop what the document keeps by handle for a record that was removed: no
/// writer reaches it any more, and a new record can get the handle.
fn forget(document: &mut CadDocument, handle: Handle) {
    document.object_xdata.remove(&handle);
    document.eed_by_handle.remove(&handle);
    document.xdic_by_handle.remove(&handle);
    document.reactors_by_handle.remove(&handle);
}

/// Take the rebuilt objects off the recompose record; drop the record when
/// it lists nothing else.
fn unlist(document: &mut CadDocument, record: Handle, rebuilt: &HashSet<Handle>) {
    let empty = match document.objects.get_mut(&record) {
        Some(ObjectType::XRecord(xrecord)) => {
            xrecord.entries.retain(|entry| {
                entry.code != 330 || !entry.value.as_handle().is_some_and(|h| rebuilt.contains(&h))
            });
            // A decoded DWG can store inline 330 handles with no translation
            // vector. Removing rebuilt items must not create one for the rest.
            if !xrecord.preserve_object_reference_stream || !xrecord.object_references.is_empty() {
                xrecord.synchronize_object_references();
            }
            !xrecord.entries.iter().any(|entry| entry.code == 330)
        }
        _ => false,
    };
    if empty {
        document.objects.remove(&record);
        forget(document, record);
        if let Some(root) = document.named_objects_dictionary_mut() {
            root.remove(RECOMPOSE_KEY);
        }
    }
}

/// Drop the copies' layers that nothing is on any more, with their scale
/// records and the viewport freezes that named them.
fn drop_unused_layers(document: &mut CadDocument, layers: &HashSet<Handle>) {
    let used: HashSet<String> = document
        .entities()
        .map(|entity| entity.common().layer.to_ascii_lowercase())
        .collect();
    let names: Vec<String> = document
        .layers
        .iter()
        .filter(|layer| {
            layers.contains(&layer.handle)
                && !used.contains(&layer.name.to_ascii_lowercase())
                // Removal by name must not resolve to a different record.
                && document.layers.get(&layer.name).is_some_and(|entry| entry.handle == layer.handle)
        })
        .map(|layer| layer.name.clone())
        .collect();
    let unused: HashSet<Handle> = names
        .iter()
        .filter_map(|name| document.layers.get(name))
        .map(|layer| layer.handle)
        .collect();
    if unused.is_empty() {
        return;
    }
    let owned: Vec<Handle> = document
        .objects
        .keys()
        .copied()
        .filter(|object| unused.iter().any(|layer| document.owner_chain_reaches(*object, *layer)))
        .collect();
    for object in owned {
        document.objects.remove(&object);
        forget(document, object);
    }
    for name in &names {
        if let Some(layer) = document.layers.remove(name) {
            forget(document, layer.handle);
            document.recomposed_layers.0.push(layer.handle);
        }
    }
    let viewports: Vec<Handle> = document
        .entities()
        .filter(|entity| {
            matches!(entity, EntityType::Viewport(viewport)
                if viewport.frozen_layers.iter().any(|layer| unused.contains(layer)))
        })
        .map(|entity| entity.common().handle)
        .collect();
    for viewport in viewports {
        if let Some(EntityType::Viewport(viewport)) = document.get_entity_mut(viewport) {
            viewport.frozen_layers.retain(|layer| !unused.contains(layer));
        }
    }
}

#[cfg(test)]
mod reference_stream_tests {
    use super::*;
    use crate::objects::{XRecord, XRecordEntry};

    fn remaining_record(preserved: bool, with_references: bool) -> XRecord {
        let mut doc = CadDocument::new();
        let id = doc.allocate_handle();
        let removed = doc.allocate_handle();
        let kept = doc.allocate_handle();
        let mut x = XRecord::named(RECOMPOSE_KEY);
        x.handle = id;
        x.entries = vec![
            XRecordEntry::int32(90, 1),
            XRecordEntry::handle(330, removed),
            XRecordEntry::handle(330, kept),
        ];
        if with_references {
            x.synchronize_object_references();
        }
        x.preserve_object_reference_stream = preserved;
        doc.objects.insert(id, ObjectType::XRecord(x));
        unlist(&mut doc, id, &HashSet::from([removed]));
        let Some(ObjectType::XRecord(x)) = doc.objects.remove(&id) else {
            panic!("the unrebuilt entry still needs its record");
        };
        assert_eq!(x.entries.len(), 2);
        assert_eq!(x.entries[1].value.as_handle(), Some(kept));
        x
    }

    #[test]
    fn decoded_empty_stream_stays_empty_after_partial_recomposition() {
        let x = remaining_record(true, false);
        assert!(x.object_references.is_empty());
        assert!(x.preserve_object_reference_stream);
    }

    #[test]
    fn existing_and_generated_streams_still_track_the_surviving_target() {
        for preserved in [false, true] {
            let x = remaining_record(preserved, preserved);
            assert_eq!(x.object_references.len(), 1);
            assert_eq!(Some(x.object_references[0].handle), x.entries[1].value.as_handle());
        }
    }
}
