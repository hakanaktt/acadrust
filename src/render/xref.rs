//! External references whose drawings the caller supplies as bytes, through
//! [`CompileOptions::xref_files`](super::CompileOptions::xref_files), or that
//! are found on disk in
//! [`CompileOptions::resource_dirs`](super::CompileOptions::resource_dirs).
//!
//! Each attachment the host leaves unresolved (an xref block record without
//! entities) and that has a supplied or a found file is read before the walk
//! into a drawing of its own. The compiler then draws an insert of that block
//! with the model space of that drawing. Nested attachments of a loaded
//! drawing are resolved the same way; a nested overlay is not shown, as in
//! AutoCAD.
//!
//! The loaded drawing is prepared to sit in the drawing that attaches it (its
//! parent) the way AutoCAD shows it: its layers and linetypes are renamed
//! `<block name>|<name>`, its layers `0` and `Defpoints` are the parent's, the
//! parent's other layers and linetypes are added beside its own so that
//! layer-0 content can inherit the insert's layer, the display variables come
//! from the host, and when the host retains xref layer settings (`VISRETAIN`),
//! the host's rows of the renamed layers override the xref's own.

use std::collections::HashMap;
use std::io::Cursor;

use crate::document::CadDocument;
use crate::entities::EntityType;
use crate::tables::{Layer, LineType};
use crate::types::Handle;

/// Longest chain of nested attachments that is loaded.
pub(crate) const MAX_DEPTH: usize = 16;

/// Most drawings loaded for one compile, every attachment counted: a drawing
/// attached twice at each of several levels would otherwise multiply.
pub(crate) const MAX_DRAWINGS: usize = 256;

/// How an xref block record of a drawing was resolved.
pub(crate) enum XrefLink {
    /// Drawn with the model space of [`XrefSet::doc`] of this id.
    Loaded(usize),
    /// Not shown; the text says why.
    Failed(String),
}

/// The drawings of the supplied xrefs. Drawing id 0 is the host; a loaded
/// drawing has the id `index + 1`.
#[derive(Default)]
pub(crate) struct XrefSet {
    docs: Vec<CadDocument>,
    /// Keyed by the id of the drawing that holds the block record and the
    /// lower-case block name.
    links: HashMap<(usize, String), XrefLink>,
}

impl XrefSet {
    /// The loaded drawing `id`, which must come from an [`XrefLink::Loaded`].
    pub(crate) fn doc(&self, id: usize) -> &CadDocument {
        &self.docs[id - 1]
    }

    /// How block `block_name` of drawing `doc_id` was resolved, `None` when no
    /// file was supplied for it.
    pub(crate) fn link(&self, doc_id: usize, block_name: &str) -> Option<&XrefLink> {
        self.links.get(&(doc_id, block_name.to_ascii_lowercase()))
    }
}

/// Where the drawing of an attachment comes from.
enum Source<'a> {
    /// One of [`CompileOptions::xref_files`](super::CompileOptions::xref_files).
    Supplied(&'a str, &'a [u8]),
    /// A file found in [`CompileOptions::resource_dirs`](super::CompileOptions::resource_dirs).
    Disk(std::path::PathBuf),
}

impl Source<'_> {
    /// The name the file is reported under.
    fn name(&self) -> String {
        match self {
            Source::Supplied(name, _) => (*name).to_string(),
            Source::Disk(path) => path
                .file_name()
                .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
                .into_owned(),
        }
    }

    fn read(&self, disk: &super::resources::Lookup<'_>) -> Result<CadDocument, String> {
        match self {
            Source::Supplied(_, bytes) => read(bytes).map_err(|error| format!("could not be read: {error}")),
            Source::Disk(path) => {
                read(&disk.read(path)?).map_err(|error| format!("could not be read: {error}"))
            }
        }
    }

    /// The folder nested attachments of this drawing are relative to.
    fn folder(&self) -> Option<std::path::PathBuf> {
        match self {
            Source::Supplied(..) => None,
            Source::Disk(path) => path.parent().map(std::path::Path::to_path_buf),
        }
    }
}

/// Read the drawing of every unresolved attachment of `host`, and of their
/// own attachments in turn: the supplied file that matches the saved path,
/// else the file `disk` finds ([`Lookup::find_from`](super::resources::Lookup::find_from):
/// for a nested attachment, first from the folder of the drawing that
/// attaches it).
pub(crate) fn load(
    host: &CadDocument,
    files: &[(String, Vec<u8>)],
    disk: &super::resources::Lookup<'_>,
) -> XrefSet {
    let mut set = XrefSet::default();
    if files.is_empty() && disk.is_empty() {
        return set;
    }
    let mut sources: Vec<Source<'_>> = files
        .iter()
        .map(|(name, bytes)| Source::Supplied(name, bytes))
        .collect();
    // Sources above each drawing, to refuse a reference cycle, and the source
    // of each drawing itself (none for the host).
    let mut chains: Vec<Vec<usize>> = vec![Vec::new()];
    // Each file is read once; every attachment prepares its own copy.
    let mut read_files: HashMap<usize, Result<CadDocument, String>> = HashMap::new();
    let mut doc_id = 0;
    while doc_id <= set.docs.len() {
        let parent = if doc_id == 0 { host } else { set.doc(doc_id) };
        let folder = chains[doc_id]
            .last()
            .and_then(|&source| sources[source].folder());
        let mut pending: Vec<(String, usize)> = Vec::new();
        let mut overlays: Vec<String> = Vec::new();
        for record in parent.block_records.iter() {
            if !super::compile::is_unresolved_xref(record) {
                continue;
            }
            if doc_id != 0 && record.flags.is_xref_overlay {
                overlays.push(record.name.to_ascii_lowercase());
            } else if let Some(file) = find_file(files, &record.xref_path) {
                pending.push((record.name.clone(), file));
            } else if let Some(path) = find_on_disk(folder.as_deref(), disk, &record.xref_path) {
                let known = sources
                    .iter()
                    .position(|source| matches!(source, Source::Disk(other) if *other == path));
                let file = known.unwrap_or_else(|| {
                    sources.push(Source::Disk(path));
                    sources.len() - 1
                });
                pending.push((record.name.clone(), file));
            }
        }
        let (parent_layers, parent_linetypes): (Vec<Layer>, Vec<LineType>) = if pending.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (
                // A row of the parent names its plot style by a handle of
                // the parent: it goes into the xref by name.
                parent
                    .layers
                    .iter()
                    .map(|layer| super::style::with_plot_style_by_name(parent, layer))
                    .collect(),
                parent.line_types.iter().cloned().collect(),
            )
        };
        for name in overlays {
            let reason = "xref overlay nested in another xref is not shown".to_string();
            set.links.insert((doc_id, name), XrefLink::Failed(reason));
        }
        let chain = chains[doc_id].clone();
        for (name, file) in pending {
            let key = (doc_id, name.to_ascii_lowercase());
            let file_name = sources[file].name();
            let refusal = if chain.contains(&file) {
                Some(format!("xref {file_name} refers back to itself"))
            } else if chain.len() >= MAX_DEPTH {
                Some(format!(
                    "xref {file_name} is nested more than {MAX_DEPTH} deep"
                ))
            } else if set.docs.len() >= MAX_DRAWINGS {
                Some(format!(
                    "xref {file_name} is past the {MAX_DRAWINGS} drawings loaded"
                ))
            } else {
                None
            };
            if let Some(reason) = refusal {
                set.links.insert(key, XrefLink::Failed(reason));
                continue;
            }
            let read_file = read_files
                .entry(file)
                .or_insert_with(|| sources[file].read(disk));
            match read_file {
                Ok(doc) => {
                    let mut doc = doc.clone();
                    prepare(&mut doc, &name, &parent_layers, &parent_linetypes, host);
                    set.docs.push(doc);
                    let mut nested = chain.clone();
                    nested.push(file);
                    chains.push(nested);
                    set.links.insert(key, XrefLink::Loaded(set.docs.len()));
                }
                Err(error) => {
                    let reason = format!("xref {file_name} {error}");
                    set.links.insert(key, XrefLink::Failed(reason));
                }
            }
        }
        doc_id += 1;
    }
    set
}

/// The file on disk for an attachment saved with `xref_path`, canonical so
/// that one file reached by two paths is one source. `folder` is where the
/// drawing that attaches it was found.
fn find_on_disk(
    folder: Option<&std::path::Path>,
    disk: &super::resources::Lookup<'_>,
    xref_path: &str,
) -> Option<std::path::PathBuf> {
    let found = disk.find_from(folder, xref_path)?;
    Some(found.canonicalize().unwrap_or(found))
}

/// The supplied file for an attachment saved with `xref_path`: the one whose
/// name is the whole path, else the one with the same file name. Both compare
/// case-insensitively, with `\` and `/` alike.
fn find_file(files: &[(String, Vec<u8>)], xref_path: &str) -> Option<usize> {
    if xref_path.is_empty() {
        return None;
    }
    let wanted_path = normalize_path(xref_path);
    let wanted_name = file_name(&wanted_path);
    files
        .iter()
        .position(|(name, _)| normalize_path(name) == wanted_path)
        .or_else(|| {
            files
                .iter()
                .position(|(name, _)| file_name(&normalize_path(name)) == wanted_name)
        })
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('\\', "/").to_ascii_lowercase()
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A DWG (it starts with its version, `AC` and a digit) or a DXF drawing.
/// Where panics unwind (not `wasm32-unknown-unknown`, which aborts), a reader
/// that panics on the bytes refuses the file instead of the compile.
fn read(bytes: &[u8]) -> Result<CadDocument, String> {
    let is_dwg = bytes.len() >= 6 && bytes.starts_with(b"AC") && bytes[2].is_ascii_digit();
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if is_dwg {
            crate::io::dwg::DwgReader::from_stream(Cursor::new(bytes))
                .read()
                .map_err(|error| error.to_string())
        } else {
            crate::io::dxf::DxfReader::from_reader(Cursor::new(bytes.to_vec()))
                .and_then(|reader| reader.read())
                .map_err(|error| error.to_string())
        }
    }));
    read.unwrap_or_else(|_| Err("the reader panicked".to_string()))
}

/// Layer names an xref shares with the drawing that attaches it.
fn is_shared_layer(name: &str) -> bool {
    name == "0" || name.eq_ignore_ascii_case("Defpoints")
}

/// Linetype names every drawing has, never prefixed.
fn is_shared_linetype(name: &str) -> bool {
    ["ByLayer", "ByBlock", "Continuous"]
        .iter()
        .any(|shared| name.eq_ignore_ascii_case(shared))
}

/// Make the drawing of attachment `block_name` look as it does inside the
/// drawing whose layers and linetypes are `parent_layers` and
/// `parent_linetypes`, under `host`.
fn prepare(
    doc: &mut CadDocument,
    block_name: &str,
    parent_layers: &[Layer],
    parent_linetypes: &[LineType],
    host: &CadDocument,
) {
    // AutoCAD displays an xref with the host's display variables.
    let from = &host.header;
    let to = &mut doc.header;
    to.fill_mode = from.fill_mode;
    to.linetype_scale = from.linetype_scale;
    to.lineweight_display = from.lineweight_display;
    to.paper_space_linetype_scaling = from.paper_space_linetype_scaling;
    to.point_display_mode = from.point_display_mode;
    to.point_display_size = from.point_display_size;
    to.quick_text_mode = from.quick_text_mode;
    to.sort_entities = from.sort_entities;
    to.spline_frame = from.spline_frame;

    // `<block name>|<name>`, the names the parent's tables give the rows.
    let linetypes = rename_rows(
        doc.line_types.iter().map(|row| row.name.clone()).collect(),
        block_name,
        is_shared_linetype,
        |old, new| doc.line_types.rename(old, new).is_ok(),
    );
    let layers = rename_rows(
        doc.layers.iter().map(|row| row.name.clone()).collect(),
        block_name,
        is_shared_layer,
        |old, new| doc.layers.rename(old, new).is_ok(),
    );
    let renamed = |names: &HashMap<String, String>, name: &mut String| {
        if let Some(new_name) = names.get(&name.to_ascii_lowercase()) {
            *name = new_name.clone();
        }
    };
    if !layers.is_empty() || !linetypes.is_empty() {
        for entity in doc.entities_mut() {
            if let EntityType::Insert(insert) = entity {
                for attribute in &mut insert.attributes {
                    renamed(&layers, &mut attribute.common.layer);
                    renamed(&linetypes, &mut attribute.common.linetype);
                }
            }
            let common = entity.common_mut();
            renamed(&layers, &mut common.layer);
            renamed(&linetypes, &mut common.linetype);
        }
        for layer in doc.layers.iter_mut() {
            renamed(&linetypes, &mut layer.line_type);
        }
    }

    let retain = host.header.retain_xref_visibility;
    for layer in doc.layers.iter_mut() {
        // Viewport freezes name the host's rows by handle; the xref's own
        // handles mean nothing there.
        let host_row = host.layers.get(&layer.name);
        layer.handle = host_row.map_or(Handle::NULL, |row| row.handle);
        let Some(row) = host_row.filter(|row| retain && row.flags.xref_dependent) else {
            continue;
        };
        layer.flags.off = row.flags.off;
        layer.flags.frozen = row.flags.frozen;
        layer.color = row.color;
        layer.line_weight = row.line_weight;
        layer.transparency = row.transparency;
        layer.is_plottable = row.is_plottable;
        // The style the host gives the row, by name: its handle is the
        // host's.
        layer.plot_style = super::style::layer_plot_style(host, row).to_string();
        layer.plotstyle_handle = Handle::NULL;
    }

    // Layer-0 content takes the insert's layer, which is a row of the parent,
    // and that layer's linetype. `0` and `Defpoints` are the parent's own.
    for layer in parent_layers {
        if is_shared_layer(&layer.name) || !doc.layers.contains(&layer.name) {
            doc.layers.add_or_replace(layer.clone());
        }
    }
    for linetype in parent_linetypes {
        if is_shared_linetype(&linetype.name) || !doc.line_types.contains(&linetype.name) {
            doc.line_types.add_or_replace(linetype.clone());
        }
    }
}

/// Rename each of `names` but the shared ones to `<block name>|<name>`, unless
/// it already holds a `|`. Returns the lower-case old names with the new.
fn rename_rows(
    names: Vec<String>,
    block_name: &str,
    shared: fn(&str) -> bool,
    mut rename: impl FnMut(&str, String) -> bool,
) -> HashMap<String, String> {
    let mut renamed = HashMap::new();
    for name in names {
        if shared(&name) || name.contains('|') {
            continue;
        }
        let new_name = format!("{block_name}|{name}");
        if rename(&name, new_name.clone()) {
            renamed.insert(name.to_ascii_lowercase(), new_name);
        }
    }
    renamed
}
