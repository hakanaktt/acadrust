//! Where the fonts of a drawing come from.
//!
//! A text style names a font the way the machine that saved the drawing knew
//! it: a file name whose case need not match the file's, with or without an
//! extension, sometimes with the path it had there, or a TrueType family with
//! bold and italic flags. A [`FontLibrary`] finds the file in the caller's
//! folders and bytes the way AutoCAD looks through its support paths, reads
//! each file once, and keeps what it parsed, so the compiles that share one
//! pay for a font once.
//!
//! When the font a style names is not there, the library offers what stands
//! in for it: a metric-compatible family, a family of the same generic kind,
//! or, for single characters a face lacks, another face that has them.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::shx::ShxFont;

/// The kinds of font file, in the order a name without an extension tries
/// them.
const EXTENSIONS: [&str; 5] = ["shx", "shp", "ttf", "ttc", "otf"];
/// Largest font file read.
const MAX_FONT_BYTES: u64 = 256 * 1024 * 1024;
/// Largest table of a font read for the index.
#[cfg(feature = "render")]
const MAX_TABLE_BYTES: usize = 16 * 1024 * 1024;
/// Most faces of one collection that are indexed.
const MAX_COLLECTION_FACES: usize = 256;
/// Deepest subfolder of a system font folder that is listed, and the most
/// folders in all.
const MAX_SYSTEM_DEPTH: usize = 8;
const MAX_SYSTEM_DIRS: usize = 4096;

/// What a legacy family name ends with when it names one code page of a
/// family: `Arial CE` is `Arial`.
const PAGE_SUFFIXES: [&str; 11] = [
    " ce",
    " cyr",
    " greek",
    " tur",
    " baltic",
    " (hebrew)",
    " (arabic)",
    " (thai)",
    " (vietnamese)",
    " (western)",
    " (central european)",
];

/// Families with the same advances: text set in one keeps its line breaks in
/// another of its group.
const ALIKE: [&[&str]; 6] = [
    &[
        "arial",
        "helvetica",
        "liberation sans",
        "arimo",
        "nimbus sans",
        "nimbus sans l",
    ],
    &[
        "times new roman",
        "times",
        "liberation serif",
        "tinos",
        "nimbus roman",
        "nimbus roman no9 l",
    ],
    &[
        "courier new",
        "courier",
        "liberation mono",
        "cousine",
        "nimbus mono ps",
        "nimbus mono l",
    ],
    &["calibri", "carlito"],
    &["cambria", "caladea"],
    &["symbol", "standard symbols ps", "standard symbols l"],
];

/// The generic kinds a Windows font family byte tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Generic {
    /// Proportional with serifs (`FF_ROMAN`).
    Roman,
    /// Proportional without serifs (`FF_SWISS`).
    Swiss,
    /// Fixed pitch (`FF_MODERN`).
    Modern,
    /// Script, decorative, symbols, or not known.
    Other,
}

impl Generic {
    /// The kind the pitch-and-family byte of a text style asks for, if it
    /// asks for one: the low byte of
    /// [`TextStyle::true_type_font_flags`](crate::tables::TextStyle::true_type_font_flags).
    pub(crate) fn of_pitch_and_family(flags: i32) -> Option<Self> {
        if flags & 0x03 == 1 {
            return Some(Generic::Modern);
        }
        match flags & 0xF0 {
            0x10 => Some(Generic::Roman),
            0x20 => Some(Generic::Swiss),
            0x30 => Some(Generic::Modern),
            _ => None,
        }
    }
}

/// One face of a TrueType, OpenType or collection file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FaceEntry {
    /// The file's name in the library: its file name in lower case.
    pub file: String,
    /// The file on disk; empty for bytes the caller gave.
    pub path: PathBuf,
    /// The face's index in its file, 0 unless the file is a collection.
    pub index: u32,
    /// The family names (name 1) in lower case, every language of the file.
    pub families: Vec<String>,
    /// The typographic family names (name 16) in lower case.
    pub typographic: Vec<String>,
    /// `usWeightClass`: 400 regular, 700 bold.
    pub weight: u16,
    /// Italic or oblique.
    pub italic: bool,
    /// The generic kind its classification gives.
    pub generic: Generic,
}

impl FaceEntry {
    /// The key of the face in [`Scene::fonts`](super::Scene::fonts) and
    /// [`GlyphRun::font`](super::GlyphRun::font): the file name, and
    /// `#<index>` after it for a later face of a collection.
    pub(crate) fn key(&self) -> String {
        face_key(&self.file, self.index)
    }

    pub(crate) fn is_bold(&self) -> bool {
        self.weight >= 600
    }

    /// How far the face is from the style asked for: 0 for the one asked.
    pub(crate) fn distance(&self, bold: bool, italic: bool) -> u32 {
        let wanted: u16 = if bold { 700 } else { 400 };
        u32::from(self.italic != italic) * 250 + u32::from(self.weight.abs_diff(wanted))
    }
}

/// The key of face `index` of `file`, see [`FaceEntry::key`].
pub(crate) fn face_key(file: &str, index: u32) -> String {
    if index == 0 {
        file.to_string()
    } else {
        format!("{file}#{index}")
    }
}

/// A font file the library found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FontFile {
    /// Its name in the library: the file name in lower case.
    pub name: String,
    /// The file on disk; empty for bytes the caller gave.
    pub path: PathBuf,
}

/// Where a file of the library is.
#[derive(Clone)]
enum Place {
    Memory(Arc<[u8]>),
    Disk(PathBuf),
}

enum Source {
    Memory {
        name: String,
        bytes: Arc<[u8]>,
        /// Reached only as the compile's fallback font
        /// ([`FontLibrary::add_fallback_file`]).
        fallback_only: bool,
    },
    Dir {
        path: PathBuf,
        /// File names in lower case and as they are, sorted; listed on first use.
        listing: Option<Vec<(String, String)>>,
    },
}

/// What was read and parsed of one file.
#[derive(Default)]
struct Loaded {
    bytes: Option<Option<Arc<[u8]>>>,
    shx: Option<Option<ShxFont>>,
    #[cfg(feature = "render")]
    ttf: HashMap<u32, Option<Arc<fontdue::Font>>>,
    faces: Option<Arc<[FaceEntry]>>,
    #[cfg(feature = "render")]
    coverage: HashMap<u32, Arc<[(u32, u32)]>>,
}

#[derive(Default)]
struct State {
    parent: Option<FontLibrary>,
    sources: Vec<Source>,
    /// Whether a font a drawing names by a path that exists is read from
    /// there
    /// ([`CompileOptions::follow_saved_paths`](super::CompileOptions::follow_saved_paths)).
    follow_saved_paths: bool,
    /// Files a drawing names by a path that exists, outside every source.
    strays: HashMap<String, PathBuf>,
    loaded: HashMap<String, Loaded>,
    /// Every face of this library and of its parent, in lookup order.
    faces: Option<Arc<[FaceEntry]>>,
    /// The face found for a character another face lacks, by the key of
    /// that face.
    stand_ins: HashMap<(char, String), Option<FaceEntry>>,
    reads: usize,
}

/// A store of fonts that outlives a compile: folders and bytes to look in,
/// and what was read and parsed from them.
///
/// Give one to [`CompileOptions::fonts`](super::CompileOptions::fonts) and
/// every compile that uses it reads a font file once, parses it once, and
/// hands the same bytes to [`Scene::fonts`](super::Scene::fonts). Folders are
/// listed, and files read, when a drawing first asks for them. Nothing is
/// read again afterwards: a font installed later is seen by a new library.
///
/// A clone is another handle on the same store, cheap to make and safe to
/// use from several threads.
///
/// ```
/// use acadrust::render::{CompileOptions, FontLibrary};
///
/// let fonts = FontLibrary::new().add_dir("fonts").with_system_fonts();
/// let options = CompileOptions {
///     fonts: Some(fonts.clone()),
///     ..CompileOptions::default()
/// };
/// # let _unused = options;
/// ```
#[derive(Clone, Default)]
pub struct FontLibrary {
    inner: Arc<Mutex<State>>,
}

impl std::fmt::Debug for FontLibrary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.state();
        let dirs = state
            .sources
            .iter()
            .filter(|source| matches!(source, Source::Dir { .. }))
            .count();
        f.debug_struct("FontLibrary")
            .field("dirs", &dirs)
            .field("files", &(state.sources.len() - dirs))
            .field("loaded", &state.loaded.len())
            .finish_non_exhaustive()
    }
}

impl FontLibrary {
    /// A library with nothing in it.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a folder of SHX, SHP, TrueType and OpenType files, searched after
    /// what was added before it. Its subfolders are not searched.
    pub fn add_dir(self, dir: impl Into<PathBuf>) -> Self {
        self.push(Source::Dir {
            path: dir.into(),
            listing: None,
        });
        self
    }

    /// Adds a font held in memory under its file name, such as `romans.shx`
    /// or `arial.ttf`. The library keeps `bytes` as they are: a `Vec<u8>`
    /// converts once, an `Arc<[u8]>` is shared.
    pub fn add_file(self, name: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        self.push(Source::Memory {
            name: file_name_of(&name.into()),
            bytes: bytes.into(),
            fallback_only: false,
        });
        self
    }

    /// Adds a font held in memory that is reached only as the fallback font
    /// ([`CompileOptions::fallback_font`](super::CompileOptions::fallback_font)
    /// names it by `name`). As any fallback font, it draws a text whose font
    /// is not found, whole, and a character the SHX fonts of a text style
    /// lack (as strokes when it is an SHX font, as a glyph run when it is a
    /// TrueType face); when it is a TrueType face it also draws a character
    /// no TrueType face of the library has. An SHX font draws nothing under
    /// a TrueType style. It never stands in as a family: a style that names
    /// it, asks for its family, or wants a face with the same advances or of
    /// the same generic kind does not find it, so the fonts added with
    /// [`Self::add_file`] and [`Self::add_dir`] are taken first wherever
    /// they fit.
    ///
    /// A style that names the file itself does not find it either: the name
    /// is listed in [`Scene::missing_fonts`](super::Scene::missing_fonts),
    /// and when this font is the fallback font it draws that text as the
    /// fallback of a missing font, without an entry in
    /// [`Scene::font_substitutions`](super::Scene::font_substitutions),
    /// which lists no font as replaced by itself.
    ///
    /// Give it a name no user font has. It hides no other font: where the
    /// library (or the
    /// [`CompileOptions::font_files`](super::CompileOptions::font_files) and
    /// [`font_dirs`](super::CompileOptions::font_dirs) of a compile) holds a
    /// font like any other under the same file name, whichever was added
    /// first, and even when it is added after this one was used, that font
    /// is the one the name means, for a style and as the fallback font, and
    /// this one is not used.
    pub fn add_fallback_file(self, name: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        self.push(Source::Memory {
            name: file_name_of(&name.into()),
            bytes: bytes.into(),
            fallback_only: true,
        });
        self
    }

    /// Adds the font folders of this machine, see [`system_font_dirs`].
    pub fn with_system_fonts(mut self) -> Self {
        for dir in system_font_dirs() {
            self = self.add_dir(dir);
        }
        self
    }

    /// The TrueType and OpenType families the library holds, in lower case
    /// and sorted. Lists every folder and reads the names of every such file
    /// the first time.
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .faces()
            .iter()
            .filter_map(|face| face.families.first().cloned())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    fn push(&self, source: Source) {
        let mut state = self.state();
        // What a name means may change with the new source: a font like
        // any other takes the place of a fallback-only file of its name
        // ([`State::place`]). What was read and parsed under such a name
        // is the other file's, so it is dropped: under the name of a file
        // in memory, and for a folder, whose names are not listed yet,
        // under that of every fallback-only file.
        match &source {
            Source::Memory { name, .. } => {
                state.loaded.remove(name);
            }
            Source::Dir { .. } => {
                let State {
                    sources, loaded, ..
                } = &mut *state;
                for held in sources.iter() {
                    if let Source::Memory {
                        name,
                        fallback_only: true,
                        ..
                    } = held
                    {
                        loaded.remove(name);
                    }
                }
            }
        }
        state.sources.push(source);
        state.faces = None;
        state.stand_ins.clear();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A library of `files` and `dirs`, in that order, that falls back on
    /// `parent` for what they do not hold: what a compile looks in.
    /// `follow_saved_paths` lets [`locate`](Self::locate) take a font from
    /// the path a drawing saved for it.
    pub(crate) fn layered(
        parent: Option<&FontLibrary>,
        files: &[(String, Arc<[u8]>)],
        dirs: &[PathBuf],
        follow_saved_paths: bool,
    ) -> Self {
        let mut sources: Vec<Source> = files
            .iter()
            .map(|(name, bytes)| Source::Memory {
                name: file_name_of(name),
                bytes: Arc::clone(bytes),
                fallback_only: false,
            })
            .collect();
        sources.extend(dirs.iter().map(|path| Source::Dir {
            path: path.clone(),
            listing: None,
        }));
        let state = State {
            parent: parent.cloned(),
            sources,
            follow_saved_paths,
            ..State::default()
        };
        FontLibrary {
            inner: Arc::new(Mutex::new(state)),
        }
    }

    /// How many font files this library read from disk, its parent's left
    /// out.
    #[cfg(test)]
    pub(crate) fn reads(&self) -> usize {
        self.state().reads
    }

    /// The layer that holds the file called `name` and where it is there.
    fn owner(&self, name: &str) -> Option<(FontLibrary, Place)> {
        self.owner_with(name)
            .map(|(layer, place, _fallback_only)| (layer, place))
    }

    /// [`owner`](Self::owner), and whether the file is a fallback-only one
    /// ([`add_fallback_file`](Self::add_fallback_file)). A fallback-only
    /// file hides no other: the first layer that holds the name as a font
    /// like any other owns it, and a fallback-only file of that name is
    /// the answer only when no layer does.
    fn owner_with(&self, name: &str) -> Option<(FontLibrary, Place, bool)> {
        let mut layer = self.clone();
        let mut fallback = None;
        loop {
            let (place, parent) = {
                let mut state = layer.state();
                (state.place(name), state.parent.clone())
            };
            match place {
                Some((place, false)) => return Some((layer, place, false)),
                Some((place, true)) if fallback.is_none() => {
                    fallback = Some((layer, place, true));
                }
                _ => {}
            }
            match parent {
                Some(parent) => layer = parent,
                None => return fallback,
            }
        }
    }

    /// The file a style calls `requested`.
    ///
    /// Names compare without regard to case, `\` and `/` are alike, and a
    /// drive and folders are dropped down to the file name. The name is
    /// tried as it is, then its stem with `.shx`, `.shp`, `.ttf`, `.ttc` and
    /// `.otf` in turn, then the stem alone; each of them in the bytes and
    /// folders of the library in the order they were added: the folders of
    /// a saved path are never followed, only its file name is looked for.
    ///
    /// A path that exists as it is written is taken when all of that finds
    /// nothing, and only by a library made to follow saved paths
    /// ([`layered`](Self::layered)): the path is text of the drawing.
    pub(crate) fn locate(&self, requested: &str) -> Option<FontFile> {
        self.locate_with(requested, false)
    }

    /// [`locate`](Self::locate), finding the files added with
    /// [`add_fallback_file`](Self::add_fallback_file) too when
    /// `fallback_only` is set: the lookup of the fallback font itself.
    pub(crate) fn locate_with(&self, requested: &str, fallback_only: bool) -> Option<FontFile> {
        let requested = requested.trim();
        for name in candidates(requested) {
            if let Some((_, place, only)) = self.owner_with(&name) {
                if only && !fallback_only {
                    continue;
                }
                let path = match place {
                    Place::Disk(path) => path,
                    Place::Memory(_) => PathBuf::new(),
                };
                return Some(FontFile { name, path });
            }
        }
        let name = file_name_of(requested);
        let direct = Path::new(requested);
        if !self.state().follow_saved_paths
            || name.is_empty()
            || name == requested.to_lowercase()
            || !direct.is_file()
        {
            return None;
        }
        let mut state = self.state();
        state.strays.insert(name.clone(), direct.to_path_buf());
        Some(FontFile {
            name,
            path: direct.to_path_buf(),
        })
    }

    /// The bytes of the file called `name`, read once.
    pub(crate) fn bytes(&self, name: &str) -> Option<Arc<[u8]>> {
        let (layer, place) = self.owner(name)?;
        let mut state = layer.state();
        state.bytes(name, &place)
    }

    /// The file called `name` as a compiled shape file, font or big font;
    /// shape source text is compiled first. Parsed once.
    pub(crate) fn shx(&self, name: &str) -> Option<ShxFont> {
        let (layer, place) = self.owner(name)?;
        let mut state = layer.state();
        if let Some(known) = state.loaded.get(name).and_then(|loaded| loaded.shx.clone()) {
            return known;
        }
        let parsed = state
            .bytes(name, &place)
            .filter(|bytes| !is_sfnt(bytes))
            .and_then(super::shx::font_of);
        state.loaded.entry(name.to_string()).or_default().shx = Some(parsed.clone());
        parsed
    }

    /// Face `index` of the TrueType, OpenType or collection file called
    /// `name`, parsed once.
    #[cfg(feature = "render")]
    pub(crate) fn ttf(&self, name: &str, index: u32) -> Option<Arc<fontdue::Font>> {
        let (layer, place) = self.owner(name)?;
        let mut state = layer.state();
        let known = state
            .loaded
            .get(name)
            .and_then(|loaded| loaded.ttf.get(&index));
        if let Some(known) = known {
            return known.clone();
        }
        let settings = fontdue::FontSettings {
            collection_index: index,
            ..fontdue::FontSettings::default()
        };
        let parsed = state
            .bytes(name, &place)
            .filter(|bytes| is_sfnt(bytes))
            .and_then(|bytes| fontdue::Font::from_bytes(&bytes[..], settings).ok())
            .map(Arc::new);
        let loaded = state.loaded.entry(name.to_string()).or_default();
        loaded.ttf.insert(index, parsed.clone());
        parsed
    }

    /// The faces of the file called `name`: none for a file that is not a
    /// TrueType, OpenType or collection file.
    pub(crate) fn faces_of(&self, name: &str) -> Arc<[FaceEntry]> {
        let Some((layer, place)) = self.owner(name) else {
            return Arc::from([]);
        };
        let mut state = layer.state();
        state.faces_of(name, &place)
    }

    /// Every face of the library, in the order a file name finds its file.
    /// The first call lists every folder and reads the names of every
    /// TrueType, OpenType and collection file in them.
    pub(crate) fn faces(&self) -> Arc<[FaceEntry]> {
        let parent = {
            let state = self.state();
            if let Some(faces) = &state.faces {
                return Arc::clone(faces);
            }
            state.parent.clone()
        };
        let inherited = parent.map(|parent| parent.faces());
        let mut state = self.state();
        let mut all = state.own_faces();
        let faces: Arc<[FaceEntry]> = match inherited {
            Some(inherited) if all.is_empty() => inherited,
            Some(inherited) => {
                // A file of this layer hides the parent's file of that name.
                for face in inherited.iter() {
                    if !matches!(state.place(&face.file), Some((_, false))) {
                        all.push(face.clone());
                    }
                }
                Arc::from(all)
            }
            None => Arc::from(all),
        };
        state.faces = Some(Arc::clone(&faces));
        faces
    }

    /// The face of `family` nearest to the style asked for. A family the
    /// library does not hold under its own name is looked up without a
    /// legacy code page suffix: `Arial CE` is `Arial`.
    pub(crate) fn family_face(&self, family: &str, bold: bool, italic: bool) -> Option<FaceEntry> {
        let faces = self.faces();
        family_names(family)
            .iter()
            .find_map(|name| nearest(&faces, name, bold, italic))
    }

    /// A face of a family with the same advances as `family`, if the library
    /// holds one.
    pub(crate) fn alike_face(&self, family: &str, bold: bool, italic: bool) -> Option<FaceEntry> {
        let faces = self.faces();
        let names = family_names(family);
        let group = ALIKE
            .iter()
            .find(|group| names.iter().any(|name| group.contains(&name.as_str())))?;
        group
            .iter()
            .filter(|other| !names.iter().any(|name| name == *other))
            .find_map(|other| nearest(&faces, other, bold, italic))
    }

    /// A face of the generic kind `generic`, the nearest to the style asked
    /// for; of several as near, the first in lookup order.
    pub(crate) fn generic_face(
        &self,
        generic: Generic,
        bold: bool,
        italic: bool,
    ) -> Option<FaceEntry> {
        self.faces()
            .iter()
            .filter(|face| face.generic == generic)
            .min_by_key(|face| face.distance(bold, italic))
            .cloned()
    }

    /// The ranges of code points face `index` of the file called `name` has a
    /// glyph for, sorted.
    #[cfg(feature = "render")]
    pub(crate) fn coverage(&self, name: &str, index: u32) -> Arc<[(u32, u32)]> {
        let Some((layer, place)) = self.owner(name) else {
            return Arc::from([]);
        };
        let mut state = layer.state();
        let known = state
            .loaded
            .get(name)
            .and_then(|loaded| loaded.coverage.get(&index));
        if let Some(known) = known {
            return Arc::clone(known);
        }
        let ranges: Arc<[(u32, u32)]> = state
            .reader(name, &place)
            .and_then(|mut reader| coverage_of(&mut reader, index))
            .unwrap_or_default()
            .into();
        let loaded = state.loaded.entry(name.to_string()).or_default();
        loaded.coverage.insert(index, Arc::clone(&ranges));
        ranges
    }

    /// A face that has a glyph for `ch`, for a run of the face `own`, which
    /// lacks it. The nearest face that has it is taken, in this order: a
    /// face of the same family (its bold or italic one), a face of a family
    /// with the same advances, a face of the same generic kind (serif, sans
    /// serif, fixed pitch), then any face. Of several as near, the one
    /// nearest in weight and slant, then the first in lookup order. Found
    /// once a character and face.
    #[cfg(feature = "render")]
    pub(crate) fn face_with_char(&self, ch: char, own: Option<&FaceEntry>) -> Option<FaceEntry> {
        let key = (ch, own.map(FaceEntry::key).unwrap_or_default());
        if let Some(known) = self.state().stand_ins.get(&key) {
            return known.clone();
        }
        let faces = self.faces();
        let names: Vec<&String> = own
            .map(|own| own.families.iter().chain(&own.typographic).collect())
            .unwrap_or_default();
        let alike: Vec<&str> = ALIKE
            .iter()
            .filter(|group| names.iter().any(|name| group.contains(&name.as_str())))
            .flat_map(|group| group.iter().copied())
            .collect();
        let generic = own.map_or(Generic::Other, |own| own.generic);
        let (bold, italic) = own.map_or((false, false), |own| (own.is_bold(), own.italic));
        let kinship = |face: &FaceEntry| -> u32 {
            let mut called = face.families.iter().chain(&face.typographic);
            if called.clone().any(|name| names.contains(&name)) {
                0
            } else if called.any(|name| alike.contains(&name.as_str())) {
                1
            } else if generic != Generic::Other && face.generic == generic {
                2
            } else {
                3
            }
        };
        // Nearest first; the characters of a face are read only when it is
        // the nearest left.
        let mut order: Vec<(u32, u32, usize)> = faces
            .iter()
            .enumerate()
            .filter(|(_, face)| own.is_none_or(|own| own.key() != face.key()))
            .map(|(at, face)| (kinship(face), face.distance(bold, italic), at))
            .collect();
        order.sort_unstable();
        let found = order
            .into_iter()
            .filter_map(|(_, _, at)| faces.get(at))
            .find(|face| covers(&self.coverage(&face.file, face.index), ch))
            .cloned();
        self.state().stand_ins.insert(key, found.clone());
        found
    }
}

impl State {
    /// Where the file called `name` is in this layer's own bytes and
    /// folders, and whether it is a fallback-only file
    /// ([`FontLibrary::add_fallback_file`]): the flag of the very source
    /// that is returned. The first source that holds the name as a font
    /// like any other is taken, in memory or in a folder; a fallback-only
    /// file of that name only when there is none, so it hides no other.
    fn place(&mut self, name: &str) -> Option<(Place, bool)> {
        let mut fallback = None;
        for source in &mut self.sources {
            match source {
                Source::Memory {
                    name: held,
                    bytes,
                    fallback_only,
                } => {
                    if held != name {
                        continue;
                    }
                    if !*fallback_only {
                        return Some((Place::Memory(Arc::clone(bytes)), false));
                    }
                    if fallback.is_none() {
                        fallback = Some((Place::Memory(Arc::clone(bytes)), true));
                    }
                }
                Source::Dir { path, listing } => {
                    let listing = listing.get_or_insert_with(|| list(path));
                    let at = listing.binary_search_by(|(lower, _)| lower.as_str().cmp(name));
                    if let Some((_, actual)) = at.ok().and_then(|at| listing.get(at)) {
                        return Some((Place::Disk(path.join(actual)), false));
                    }
                }
            }
        }
        let stray = self.strays.get(name).cloned();
        stray.map(|path| (Place::Disk(path), false)).or(fallback)
    }

    fn bytes(&mut self, name: &str, place: &Place) -> Option<Arc<[u8]>> {
        match place {
            Place::Memory(bytes) => Some(Arc::clone(bytes)),
            Place::Disk(path) => {
                if let Some(known) = self
                    .loaded
                    .get(name)
                    .and_then(|loaded| loaded.bytes.clone())
                {
                    return known;
                }
                self.reads += 1;
                let read = read_shared(path);
                self.loaded.entry(name.to_string()).or_default().bytes = Some(read.clone());
                read
            }
        }
    }

    /// A reader of parts of the file: the bytes when they are in memory
    /// already, the open file otherwise, so that indexing a folder does not
    /// read its fonts whole.
    fn reader(&mut self, name: &str, place: &Place) -> Option<Reader> {
        let held = match place {
            Place::Memory(bytes) => Some(Arc::clone(bytes)),
            Place::Disk(_) => self
                .loaded
                .get(name)
                .and_then(|loaded| loaded.bytes.clone())
                .flatten(),
        };
        match (held, place) {
            (Some(bytes), _) => Some(Reader::Memory(bytes)),
            (None, Place::Disk(path)) => std::fs::File::open(path).ok().map(Reader::File),
            (None, Place::Memory(_)) => None,
        }
    }

    fn faces_of(&mut self, name: &str, place: &Place) -> Arc<[FaceEntry]> {
        if let Some(known) = self
            .loaded
            .get(name)
            .and_then(|loaded| loaded.faces.clone())
        {
            return known;
        }
        let path = match place {
            Place::Disk(path) => path.clone(),
            Place::Memory(_) => PathBuf::new(),
        };
        let faces: Arc<[FaceEntry]> = self
            .reader(name, place)
            .map(|mut reader| describe(&mut reader, name, &path))
            .unwrap_or_default()
            .into();
        self.loaded.entry(name.to_string()).or_default().faces = Some(Arc::clone(&faces));
        faces
    }

    /// The faces of this layer's own files, each file name once: the file a
    /// lookup by that name finds.
    fn own_faces(&mut self) -> Vec<FaceEntry> {
        let mut names: Vec<String> = Vec::new();
        for source in &mut self.sources {
            match source {
                // A fallback-only face is in no family.
                Source::Memory {
                    fallback_only: true,
                    ..
                } => {}
                Source::Memory { name, .. } => names.push(name.clone()),
                Source::Dir { path, listing } => {
                    let listing = listing.get_or_insert_with(|| list(path));
                    names.extend(
                        listing
                            .iter()
                            .filter(|(lower, _)| is_ttf_name(lower))
                            .map(|(lower, _)| lower.clone()),
                    );
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        let mut faces = Vec::new();
        for name in names {
            if !seen.insert(name.clone()) {
                continue;
            }
            if let Some((place, _)) = self.place(&name) {
                faces.extend(self.faces_of(&name, &place).iter().cloned());
            }
        }
        faces
    }
}

/// The files of a folder: names in lower case and as they are, sorted by the
/// former. Of names that differ in case only, the first in byte order is
/// kept.
fn list(dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<(String, String)> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| (name.to_lowercase(), name))
        .collect();
    names.sort();
    names.dedup_by(|later, earlier| later.0 == earlier.0);
    names
}

/// Reads a file into shared bytes without a second copy.
fn read_shared(path: &Path) -> Option<Arc<[u8]>> {
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    if length > MAX_FONT_BYTES {
        return None;
    }
    let length = usize::try_from(length).ok()?;
    let mut shared: Arc<[u8]> = std::iter::repeat_n(0u8, length).collect();
    file.read_exact(Arc::get_mut(&mut shared)?).ok()?;
    Some(shared)
}

/// The file name of a stored path, in lower case: `\` and `/` are alike and
/// a drive and folders are dropped.
pub(crate) fn file_name_of(stored: &str) -> String {
    let name = stored.trim().rsplit(['\\', '/']).next().unwrap_or("");
    name.to_lowercase()
}

/// A file name without its extension, when the extension is a font's.
fn stem_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, extension)) if EXTENSIONS.contains(&extension) && !stem.is_empty() => stem,
        _ => name,
    }
}

/// The names a style's font may have in the library, in the order they are
/// tried.
fn candidates(requested: &str) -> Vec<String> {
    let name = file_name_of(requested);
    if name.is_empty() {
        return Vec::new();
    }
    let stem = stem_of(&name).to_string();
    let mut names = vec![name];
    names.extend(
        EXTENSIONS
            .iter()
            .map(|extension| format!("{stem}.{extension}")),
    );
    names.push(stem);
    let mut seen = std::collections::HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    names
}

/// True for the name of a TrueType, OpenType or collection file.
pub(crate) fn is_ttf_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".ttf", ".ttc", ".otf"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// True for the bytes of a TrueType, OpenType or collection file.
pub(crate) fn is_sfnt(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some(b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"ttcf" | b"typ1")
    )
}

/// A family name as the index keys it, and without its legacy code page
/// suffix when it has one.
pub(crate) fn family_names(family: &str) -> Vec<String> {
    let name = family.trim().to_lowercase();
    let base = PAGE_SUFFIXES
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .map(|base| base.trim_end().to_string())
        .filter(|base| !base.is_empty());
    let mut names = vec![name];
    names.extend(base);
    names
}

/// The face of the family called `name` nearest to the style asked for: a
/// family name first, a typographic family name when no file has it as one.
fn nearest(faces: &[FaceEntry], name: &str, bold: bool, italic: bool) -> Option<FaceEntry> {
    let named = |face: &&FaceEntry| face.families.iter().any(|family| family == name);
    let grouped = |face: &&FaceEntry| face.typographic.iter().any(|family| family == name);
    let by = |face: &&FaceEntry| face.distance(bold, italic);
    faces
        .iter()
        .filter(named)
        .min_by_key(by)
        .or_else(|| faces.iter().filter(grouped).min_by_key(by))
        .cloned()
}

/// True when `ranges`, sorted, hold the code point of `ch`.
#[cfg(feature = "render")]
pub(crate) fn covers(ranges: &[(u32, u32)], ch: char) -> bool {
    let code = u32::from(ch);
    let after = ranges.partition_point(|&(first, _)| first <= code);
    after
        .checked_sub(1)
        .and_then(|at| ranges.get(at))
        .is_some_and(|&(_, last)| code <= last)
}

/// Parts of a font file: from memory, or read from the open file.
enum Reader {
    Memory(Arc<[u8]>),
    File(std::fs::File),
}

impl Reader {
    fn read(&mut self, offset: u64, length: usize) -> Option<Vec<u8>> {
        match self {
            Reader::Memory(bytes) => {
                let start = usize::try_from(offset).ok()?;
                bytes
                    .get(start..start.checked_add(length)?)
                    .map(<[u8]>::to_vec)
            }
            Reader::File(file) => {
                file.seek(SeekFrom::Start(offset)).ok()?;
                let mut buffer = vec![0u8; length];
                file.read_exact(&mut buffer).ok()?;
                Some(buffer)
            }
        }
    }
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes([pair[0], pair[1]]))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes([four[0], four[1], four[2], four[3]]))
}

/// Where each face of a file starts: one at 0, or those a collection lists.
fn face_offsets(reader: &mut Reader) -> Vec<u64> {
    let Some(head) = reader.read(0, 12) else {
        return Vec::new();
    };
    if !is_sfnt(&head) {
        return Vec::new();
    }
    if !head.starts_with(b"ttcf") {
        return vec![0];
    }
    let count = be32(&head, 8).map_or(0, |count| count as usize);
    let count = count.min(MAX_COLLECTION_FACES);
    let Some(table) = reader.read(12, count * 4) else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|face| be32(&table, face * 4))
        .map(u64::from)
        .collect()
}

/// The table `tag` of the face that starts at `face`, at most `limit` bytes
/// of it.
fn table(reader: &mut Reader, face: u64, tag: &[u8; 4], limit: usize) -> Option<Vec<u8>> {
    let head = reader.read(face, 12)?;
    let count = usize::from(be16(&head, 4)?);
    let records = reader.read(face + 12, count * 16)?;
    let record = records
        .as_chunks::<16>()
        .0
        .iter()
        .find(|record| record.starts_with(tag))?;
    let offset = be32(record, 8)?;
    let length = (be32(record, 12)? as usize).min(limit);
    reader.read(u64::from(offset), length)
}

/// The faces of a TrueType, OpenType or collection file.
fn describe(reader: &mut Reader, file: &str, path: &Path) -> Vec<FaceEntry> {
    let offsets = face_offsets(reader);
    let mut faces = Vec::with_capacity(offsets.len());
    for (index, offset) in offsets.into_iter().enumerate() {
        // A face without names is still the face its file name finds.
        #[cfg(feature = "render")]
        let (families, typographic) = {
            let names = table(reader, offset, b"name", MAX_TABLE_BYTES).unwrap_or_default();
            family_names_of(&names)
        };
        #[cfg(not(feature = "render"))]
        let (families, typographic): (Vec<String>, Vec<String>) = Default::default();
        let os2 = table(reader, offset, b"OS/2", 96).unwrap_or_default();
        let head = table(reader, offset, b"head", 54).unwrap_or_default();
        let post = table(reader, offset, b"post", 32).unwrap_or_default();
        let selection = be16(&os2, 62);
        let mac_style = be16(&head, 44).unwrap_or(0);
        let bold = selection.map_or(mac_style & 1 != 0, |bits| bits & 0x20 != 0);
        let italic = selection.map_or(mac_style & 2 != 0, |bits| bits & 0x201 != 0);
        let weight = be16(&os2, 4).filter(|weight| (1..=1000).contains(weight));
        let weight = match weight {
            Some(weight) if bold && weight < 600 => 700,
            Some(weight) => weight,
            None if bold => 700,
            None => 400,
        };
        let name = families.first().or(typographic.first());
        faces.push(FaceEntry {
            file: file.to_string(),
            path: path.to_path_buf(),
            index: index as u32,
            generic: generic_of(&os2, &post, name.map_or("", String::as_str)),
            families,
            typographic,
            weight,
            italic,
        });
    }
    faces
}

/// The family names (name 1) and typographic family names (name 16) of a
/// `name` table, in lower case, the English ones first.
#[cfg(feature = "render")]
fn family_names_of(table: &[u8]) -> (Vec<String>, Vec<String>) {
    let Some(table) = ttf_parser::name::Table::parse(table) else {
        return (Vec::new(), Vec::new());
    };
    let mut families: Vec<(bool, String)> = Vec::new();
    let mut typographic: Vec<(bool, String)> = Vec::new();
    for name in table.names {
        let list = match name.name_id {
            ttf_parser::name_id::FAMILY => &mut families,
            ttf_parser::name_id::TYPOGRAPHIC_FAMILY => &mut typographic,
            _ => continue,
        };
        let text = if name.is_unicode() {
            let units: Vec<u16> = name
                .name
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        } else if name.platform_id == ttf_parser::PlatformId::Macintosh && name.encoding_id == 0 {
            // Mac Roman: its ASCII half is all a family name of this age uses.
            name.name
                .iter()
                .map(|&byte| {
                    if byte.is_ascii() {
                        char::from(byte)
                    } else {
                        '?'
                    }
                })
                .collect()
        } else {
            continue;
        };
        let text = text.trim().to_lowercase();
        // Windows English (United States) or a Macintosh name.
        let english = name.language_id == 0x409 || !name.is_unicode();
        if !text.is_empty() && !list.iter().any(|(_, known)| *known == text) {
            list.push((!english, text));
        }
    }
    let ordered = |mut list: Vec<(bool, String)>| -> Vec<String> {
        list.sort_by_key(|(foreign, _)| *foreign);
        list.into_iter().map(|(_, name)| name).collect()
    };
    (ordered(families), ordered(typographic))
}

/// The generic kind of a face from its `OS/2` and `post` tables: fixed pitch
/// is modern; else the PANOSE serif style, the family class, and at last
/// what the name says.
fn generic_of(os2: &[u8], post: &[u8], name: &str) -> Generic {
    let panose = os2.get(32..42).unwrap_or(&[0; 10]);
    let latin_text = panose[0] == 2;
    if be32(post, 12).is_some_and(|fixed| fixed != 0) || (latin_text && panose[3] == 9) {
        return Generic::Modern;
    }
    if latin_text {
        match panose[1] {
            2..=10 => return Generic::Roman,
            11..=15 => return Generic::Swiss,
            _ => {}
        }
    }
    match be16(os2, 30).map(|class| class >> 8) {
        Some(1..=5 | 7) => return Generic::Roman,
        Some(8) => return Generic::Swiss,
        Some(10 | 12) => return Generic::Other,
        _ => {}
    }
    if name.contains("mono") || name.contains("courier") {
        Generic::Modern
    } else if name.contains("sans") {
        Generic::Swiss
    } else if name.contains("serif") || name.contains("roman") {
        Generic::Roman
    } else {
        Generic::Other
    }
}

/// Most code points of the `cmap` subtables of one face that are looked at:
/// four times the code points Unicode has, which is more than the Unicode
/// subtables of a real font list between them. A table made to list
/// billions (a format 12 group may claim all 32 bits, many times over) is
/// read up to here.
#[cfg(feature = "render")]
const MAX_CMAP_VISITS: usize = 4 * 0x11_0000;

/// The sorted ranges of code points face `index` of a file has a glyph for.
#[cfg(feature = "render")]
fn coverage_of(reader: &mut Reader, index: u32) -> Option<Vec<(u32, u32)>> {
    let offset = *face_offsets(reader).get(index as usize)?;
    let data = table(reader, offset, b"cmap", MAX_TABLE_BYTES)?;
    cmap_coverage(&data).map(|(ranges, _)| ranges)
}

/// The ranges of code points subtable `record` of a `cmap` table lists, for
/// the formats whose lists can be long: 4 (segments), 12 and 13 (groups).
/// `None` for the other formats, which hold a few tens of thousands of code
/// points at most.
///
/// `ttf_parser` walks these lists itself (`Subtable::codepoints`) without a
/// way to stop, and keeps them private: they are read here from the bytes.
#[cfg(feature = "render")]
fn cmap_listed_ranges(cmap: &[u8], record: usize) -> Option<Vec<(u32, u32)>> {
    let offset = be32(cmap, 4 + 8 * record + 4)? as usize;
    let subtable = cmap.get(offset..)?;
    let mut ranges = Vec::new();
    match be16(subtable, 0)? {
        4 => {
            let segments = usize::from(be16(subtable, 6)? / 2);
            for segment in 0..segments {
                let (Some(end), Some(start)) = (
                    be16(subtable, 14 + 2 * segment),
                    be16(subtable, 16 + 2 * segments + 2 * segment),
                ) else {
                    break;
                };
                ranges.push((u32::from(start), u32::from(end)));
            }
        }
        12 | 13 => {
            let groups = be32(subtable, 12)? as usize;
            for group in 0..groups {
                let at = group.checked_mul(12)?.checked_add(16)?;
                let (Some(start), Some(end)) = (be32(subtable, at), be32(subtable, at + 4)) else {
                    break;
                };
                ranges.push((start, end));
            }
        }
        _ => return None,
    }
    Some(ranges)
}

/// The sorted ranges of code points the Unicode subtables of a `cmap` table
/// have a glyph for, and how many code points were looked at
/// ([`MAX_CMAP_VISITS`] at most).
#[cfg(feature = "render")]
fn cmap_coverage(data: &[u8]) -> Option<(Vec<(u32, u32)>, usize)> {
    let cmap = ttf_parser::cmap::Table::parse(data)?;
    let mut codes: Vec<u32> = Vec::new();
    let mut visits = 0usize;
    for record in 0..cmap.subtables.len() {
        let Some(subtable) = cmap.subtables.get(record) else {
            continue;
        };
        if !subtable.is_unicode() {
            continue;
        }
        let visit = |code: u32, codes: &mut Vec<u32>| {
            if subtable.glyph_index(code).is_some_and(|glyph| glyph.0 != 0) {
                codes.push(code);
            }
        };
        match cmap_listed_ranges(data, record as usize) {
            Some(ranges) => {
                'ranges: for (start, end) in ranges {
                    // Nothing above the last code point of Unicode is a
                    // character.
                    for code in start..=end.min(0x10_FFFF) {
                        if visits >= MAX_CMAP_VISITS {
                            break 'ranges;
                        }
                        visits += 1;
                        visit(code, &mut codes);
                    }
                }
            }
            // Formats 0, 2, 6 and 10: as many code points as the table has
            // bytes for, so the walk ends; past the budget it does nothing.
            None => subtable.codepoints(|code| {
                if visits < MAX_CMAP_VISITS {
                    visits += 1;
                    visit(code, &mut codes);
                }
            }),
        }
    }
    codes.sort_unstable();
    codes.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for code in codes {
        match ranges.last_mut() {
            Some((_, last)) if *last + 1 == code => *last = code,
            _ => ranges.push((code, code)),
        }
    }
    Some((ranges, visits))
}

/// The font folders of this machine that exist and hold files, each with its
/// subfolders listed after it, for [`FontLibrary::add_dir`] or
/// [`CompileOptions::font_dirs`](super::CompileOptions::font_dirs), which do
/// not look into subfolders themselves.
///
/// Windows: `%WINDIR%\Fonts` and the per-user folder
/// `%LOCALAPPDATA%\Microsoft\Windows\Fonts`. macOS: `/System/Library/Fonts`,
/// `/Library/Fonts` and `~/Library/Fonts`. Other Unix systems:
/// `/usr/share/fonts`, `/usr/local/share/fonts`, `~/.fonts` and
/// `~/.local/share/fonts`. Empty on wasm, which has no file system.
pub fn system_font_dirs() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in system_font_roots() {
        collect_dirs(&root, MAX_SYSTEM_DEPTH, &mut found);
    }
    found
}

#[cfg(target_arch = "wasm32")]
fn system_font_roots() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn system_font_roots() -> Vec<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let system = variable("WINDIR")
        .or_else(|| variable("SystemRoot"))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut roots = vec![system.join("Fonts")];
    roots.extend(
        variable("LOCALAPPDATA").map(|local| local.join("Microsoft").join("Windows").join("Fonts")),
    );
    roots
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
fn system_font_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/Library/Fonts"),
    ];
    roots.extend(
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library").join("Fonts")),
    );
    roots
}

#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "windows"),
    not(target_os = "macos")
))]
fn system_font_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".fonts"));
        roots.push(home.join(".local").join("share").join("fonts"));
    }
    roots
}

/// Adds `dir` when it holds a file, then its subfolders in name order.
fn collect_dirs(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subfolders = Vec::new();
    let mut holds_file = false;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subfolders.push(path);
        } else {
            holds_file = true;
        }
    }
    if holds_file && found.len() < MAX_SYSTEM_DIRS && !found.iter().any(|known| known == dir) {
        found.push(dir.to_path_buf());
    }
    if depth == 0 {
        return;
    }
    subfolders.sort();
    for subfolder in subfolders {
        collect_dirs(&subfolder, depth - 1, found);
    }
}

/// The family and the bold and italic style of the Windows fonts a style
/// may name by file alone, for what stands in when the file is not there.
pub(crate) fn family_of_file(file: &str) -> Option<(&'static str, bool, bool)> {
    let name = file_name_of(file);
    let stem = stem_of(&name);
    let families: [(&str, &str, &str); 6] = [
        ("arial", "arial", "bd,i,bi"),
        ("times", "times new roman", "bd,i,bi"),
        ("cour", "courier new", "bd,i,bi"),
        ("calibri", "calibri", "b,i,z"),
        ("cambria", "cambria", "b,i,z"),
        ("symbol", "symbol", ",,"),
    ];
    families.iter().find_map(|(prefix, family, suffixes)| {
        let rest = stem.strip_prefix(prefix)?;
        let mut styles = suffixes.split(',');
        let (bold, italic, both) = (styles.next()?, styles.next()?, styles.next()?);
        match rest {
            "" => Some((*family, false, false)),
            _ if rest == bold => Some((*family, true, false)),
            _ if rest == italic => Some((*family, false, true)),
            _ if rest == both => Some((*family, true, true)),
            _ => None,
        }
    })
}

/// The pairs of a font mapping file such as `acad.fmp`: one `name;substitute`
/// a line, for [`CompileOptions::font_map`](super::CompileOptions::font_map).
/// A line without a `;`, or with nothing on one side of it, is passed over.
pub fn parse_font_map(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once(';'))
        .map(|(name, substitute)| (name.trim().to_string(), substitute.trim().to_string()))
        .filter(|(name, substitute)| !name.is_empty() && !substitute.is_empty())
        .collect()
}

/// What `map` gives for the font a style calls `requested`: the substitute of
/// the first pair whose name is its file name, or the same name once both
/// are without an extension, whatever the case.
pub(crate) fn mapped<'a>(map: &'a [(String, String)], requested: &str) -> Option<&'a str> {
    fn bare(name: &str) -> &str {
        name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    }
    let name = file_name_of(requested);
    if name.is_empty() {
        return None;
    }
    map.iter()
        .find(|(from, _)| {
            let from = file_name_of(from);
            from == name || bare(&from) == bare(&name)
        })
        .map(|(_, to)| to.as_str())
}

#[cfg(test)]
pub(super) mod tests;
