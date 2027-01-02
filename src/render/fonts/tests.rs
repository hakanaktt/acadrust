//! Tests of the font library, and the fonts the render tests build in
//! memory: no font file is shipped but one TrueType face of two letters.

use super::*;

/// The crate's test font: one face, family `AcadrustTest`, regular.
pub(crate) const FONT: &[u8] = include_bytes!("../../../tests/data/acadrust-test.ttf");

/// The tables of a single-face file, by tag.
fn tables_of(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let count = usize::from(be16(font, 4).unwrap());
    (0..count)
        .map(|at| {
            let record = &font[12 + at * 16..28 + at * 16];
            let offset = be32(record, 8).unwrap() as usize;
            let length = be32(record, 12).unwrap() as usize;
            let tag = [record[0], record[1], record[2], record[3]];
            (tag, font[offset..offset + length].to_vec())
        })
        .collect()
}

/// A single-face file of `tables`, laid out from `base` bytes into the file
/// it will be part of.
fn sfnt(tables: &[([u8; 4], Vec<u8>)], base: usize) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0];
    out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    let mut offset = 12 + tables.len() * 16;
    let mut body = Vec::new();
    for (tag, data) in tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&((base + offset) as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        let padded = data.len().div_ceil(4) * 4;
        body.resize(body.len() + padded - data.len(), 0);
        offset += padded;
    }
    out.extend_from_slice(&body);
    out
}

/// A `name` table of a family and a subfamily, Windows English.
fn name_table(family: &str, subfamily: &str) -> Vec<u8> {
    let strings: Vec<Vec<u8>> = [family, subfamily]
        .iter()
        .map(|text| text.encode_utf16().flat_map(u16::to_be_bytes).collect())
        .collect();
    let mut out = Vec::new();
    for value in [0u16, 2, 6 + 2 * 12] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    let mut offset = 0u16;
    for (id, text) in [(1u16, &strings[0]), (2, &strings[1])] {
        for value in [3u16, 1, 0x409, id, text.len() as u16, offset] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        offset += text.len() as u16;
    }
    out.extend(strings.concat());
    out
}

/// A `cmap` table that gives glyph 1 to `ch` and nothing else.
fn cmap_table(ch: char) -> Vec<u8> {
    let code = u16::try_from(u32::from(ch)).unwrap();
    let mut out = Vec::new();
    let header = [0u16, 1, 3, 1, 0, 12];
    let delta = 1u16.wrapping_sub(code);
    let subtable = [
        4, 32, 0, 4, 4, 1, 0, code, 0xFFFF, 0, code, 0xFFFF, delta, 1, 0, 0,
    ];
    for value in header.into_iter().chain(subtable) {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out
}

/// What a built face is.
#[derive(Clone, Copy)]
pub(crate) struct Made<'a> {
    pub family: &'a str,
    pub bold: bool,
    pub italic: bool,
    /// The PANOSE serif style: 2 for a serif face, 11 for a sans one.
    pub serif_style: u8,
    /// The only character the face has, or the test font's own two.
    pub only: Option<char>,
}

impl<'a> Made<'a> {
    pub(crate) fn family(family: &'a str) -> Self {
        Made {
            family,
            bold: false,
            italic: false,
            serif_style: 11,
            only: None,
        }
    }

    pub(crate) fn styled(family: &'a str, bold: bool, italic: bool) -> Self {
        Made {
            bold,
            italic,
            ..Self::family(family)
        }
    }

    fn tables(&self) -> Vec<([u8; 4], Vec<u8>)> {
        let mut tables = tables_of(FONT);
        for (tag, data) in &mut tables {
            match &tag[..] {
                b"name" => {
                    let subfamily = match (self.bold, self.italic) {
                        (false, false) => "Regular",
                        (true, false) => "Bold",
                        (false, true) => "Italic",
                        (true, true) => "Bold Italic",
                    };
                    *data = name_table(self.family, subfamily);
                }
                b"OS/2" => {
                    let weight: u16 = if self.bold { 700 } else { 400 };
                    data[4..6].copy_from_slice(&weight.to_be_bytes());
                    let plain = u16::from(!self.bold && !self.italic) << 6;
                    let selection = plain | u16::from(self.bold) << 5 | u16::from(self.italic);
                    data[62..64].copy_from_slice(&selection.to_be_bytes());
                    data[30..32].copy_from_slice(&[0, 0]);
                    data[32..36].copy_from_slice(&[2, self.serif_style, 5, 3]);
                }
                b"head" => {
                    let style = u16::from(self.bold) | u16::from(self.italic) << 1;
                    data[44..46].copy_from_slice(&style.to_be_bytes());
                }
                b"cmap" => {
                    if let Some(ch) = self.only {
                        *data = cmap_table(ch);
                    }
                }
                _ => {}
            }
        }
        tables
    }

    /// The face as a TrueType file.
    pub(crate) fn file(&self) -> Arc<[u8]> {
        sfnt(&self.tables(), 0).into()
    }
}

/// A collection of `faces`.
#[cfg(feature = "render")]
pub(crate) fn collection(faces: &[Made<'_>]) -> Arc<[u8]> {
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&[0, 1, 0, 0]);
    out.extend_from_slice(&(faces.len() as u32).to_be_bytes());
    let mut base = 12 + faces.len() * 4;
    let mut body = Vec::new();
    for face in faces {
        out.extend_from_slice(&(base as u32).to_be_bytes());
        let file = sfnt(&face.tables(), base);
        base += file.len();
        body.extend(file);
    }
    out.extend(body);
    out.into()
}

/// A folder of the temporary directory, emptied.
pub(crate) fn empty_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(feature = "render")]
fn library_of(files: &[(&str, Arc<[u8]>)]) -> FontLibrary {
    files
        .iter()
        .fold(FontLibrary::new(), |library, (name, bytes)| {
            library.add_file(*name, Arc::clone(bytes))
        })
}

#[test]
fn a_name_is_tried_as_it_is_then_with_each_extension() {
    assert_eq!(
        candidates(r"C:\Program Files\Fonts\ROMANS.SHX"),
        [
            "romans.shx",
            "romans.shp",
            "romans.ttf",
            "romans.ttc",
            "romans.otf",
            "romans"
        ]
    );
    assert_eq!(
        candidates("romans"),
        [
            "romans",
            "romans.shx",
            "romans.shp",
            "romans.ttf",
            "romans.ttc",
            "romans.otf"
        ]
    );
    // A dot that is not a font's extension is part of the name.
    assert_eq!(candidates("iso.old")[..2], ["iso.old", "iso.old.shx"]);
    assert!(candidates("  ").is_empty());
}

#[test]
fn a_file_is_found_whatever_its_case_its_extension_or_its_saved_path() {
    let dir = empty_dir("acadrust-fonts-case");
    std::fs::write(dir.join("Hsite.shx"), b"x").unwrap();
    std::fs::write(dir.join("ROMANS.shx"), b"x").unwrap();
    std::fs::write(dir.join("MONOTXT.SHX"), b"x").unwrap();
    let library = FontLibrary::new().add_dir(&dir);
    for (asked, file) in [
        ("hsite.shx", "Hsite.shx"),
        ("romans", "ROMANS.shx"),
        ("Romans.SHX", "ROMANS.shx"),
        ("MONOTXT", "MONOTXT.SHX"),
        ("monotxt.ttf", "MONOTXT.SHX"),
        (r"D:\acad\Fonts\romans.shx", "ROMANS.shx"),
        ("../support/romans.shx", "ROMANS.shx"),
    ] {
        let found = library.locate(asked).unwrap_or_else(|| panic!("{asked}"));
        assert_eq!(found.path, dir.join(file), "{asked}");
        assert_eq!(found.name, file.to_lowercase());
    }
    assert_eq!(library.locate("simplex.shx"), None);
    assert_eq!(library.locate(""), None);
}

#[test]
fn folders_are_searched_in_order_after_the_bytes_given() {
    let first = empty_dir("acadrust-fonts-order-a");
    let second = empty_dir("acadrust-fonts-order-b");
    std::fs::write(first.join("b.shx"), b"x").unwrap();
    std::fs::write(second.join("a.shx"), b"x").unwrap();
    std::fs::write(second.join("b.shx"), b"x").unwrap();
    std::fs::write(second.join("c.shp"), b"x").unwrap();
    let library = FontLibrary::new()
        .add_dir(&first)
        .add_dir(&second)
        .add_file("fonts/C.SHX", Arc::<[u8]>::from(&b"y"[..]));
    assert_eq!(library.locate("a").unwrap().path, second.join("a.shx"));
    assert_eq!(library.locate("b").unwrap().path, first.join("b.shx"));
    // The exact name wins over another kind of the same stem, wherever it is.
    assert_eq!(library.locate("c.shx").unwrap().path, PathBuf::new());
    assert_eq!(library.locate("c.shp").unwrap().path, second.join("c.shp"));
}

#[test]
fn a_folder_is_listed_once_and_a_file_read_once() {
    let dir = empty_dir("acadrust-fonts-once");
    std::fs::write(dir.join("one.ttf"), FONT).unwrap();
    let library = FontLibrary::new().add_dir(&dir);
    let first = library.bytes("one.ttf").unwrap();
    // Neither a new file nor the loss of the old one is seen afterwards.
    std::fs::write(dir.join("two.ttf"), FONT).unwrap();
    std::fs::remove_file(dir.join("one.ttf")).unwrap();
    assert_eq!(library.locate("two.ttf"), None);
    let again = library.bytes("one.ttf").unwrap();
    assert!(Arc::ptr_eq(&first, &again));
    assert_eq!(&first[..], FONT);
    #[cfg(feature = "render")]
    assert!(library.ttf("one.ttf", 0).is_some());
    assert_eq!(library.reads(), 1);
}

#[test]
fn a_path_that_exists_is_taken_only_when_saved_paths_are_followed() {
    let dir = empty_dir("acadrust-fonts-direct");
    let path = dir.join("Direct.shx");
    std::fs::write(&path, b"x").unwrap();
    // The path is text of the drawing: by default only folders the caller
    // listed are read, and the file name alone is looked up in them.
    for library in [FontLibrary::new(), FontLibrary::layered(None, &[], &[], false)] {
        assert_eq!(library.locate(&path.to_string_lossy()), None);
        assert_eq!(library.bytes("direct.shx"), None);
    }
    let listed = FontLibrary::layered(None, &[], std::slice::from_ref(&dir), false);
    let found = listed.locate(r"C:\Fonts\DIRECT.SHX").unwrap();
    assert_eq!((found.name.as_str(), &found.path), ("direct.shx", &path));
    let library = FontLibrary::layered(None, &[], &[], true);
    assert_eq!(library.locate("direct.shx"), None);
    let found = library.locate(&path.to_string_lossy()).unwrap();
    assert_eq!((found.name.as_str(), &found.path), ("direct.shx", &path));
    assert_eq!(&library.bytes("direct.shx").unwrap()[..], b"x");
}

#[test]
#[cfg(feature = "render")]
fn the_name_table_gives_the_family_and_the_style() {
    let library = library_of(&[("test.ttf", FONT.into())]);
    let faces = library.faces_of("test.ttf");
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].families, ["acadrusttest"]);
    assert_eq!(
        (faces[0].weight, faces[0].italic, faces[0].index),
        (400, false, 0)
    );
    assert_eq!(faces[0].key(), "test.ttf");

    let made = Made {
        serif_style: 2,
        ..Made::styled("Some Serif", true, true)
    };
    let library = library_of(&[("x.otf", made.file())]);
    let face = &library.faces_of("x.otf")[0];
    assert_eq!(face.families, ["some serif"]);
    assert!(face.is_bold() && face.italic);
    assert_eq!(face.generic, Generic::Roman);
    assert_eq!(library.faces_of("nothing.ttf").len(), 0);
    // Not a font at all.
    let library = library_of(&[("text.ttf", Arc::from(&b"not a font"[..]))]);
    assert_eq!(library.faces_of("text.ttf").len(), 0);
    assert!(library.ttf("text.ttf", 0).is_none());
}

#[test]
#[cfg(feature = "render")]
fn a_family_resolves_to_the_face_of_the_style_asked_for() {
    let library = library_of(&[
        ("one.ttf", Made::family("Arial").file()),
        ("two.ttf", Made::styled("Arial", true, false).file()),
        ("three.ttf", Made::styled("Arial", false, true).file()),
        ("four.ttf", Made::styled("Arial", true, true).file()),
        ("five.ttf", Made::family("Arial Narrow").file()),
    ]);
    let file = |family: &str, bold: bool, italic: bool| {
        library
            .family_face(family, bold, italic)
            .map(|face| face.file)
    };
    assert_eq!(file("Arial", false, false).as_deref(), Some("one.ttf"));
    assert_eq!(file("ARIAL", true, false).as_deref(), Some("two.ttf"));
    assert_eq!(file("arial", false, true).as_deref(), Some("three.ttf"));
    assert_eq!(file("Arial", true, true).as_deref(), Some("four.ttf"));
    // A legacy code page name is the base family; a family of that very name is itself.
    for legacy in [
        "Arial CE",
        "Arial Cyr",
        "Arial Greek",
        "Arial Tur",
        "Arial Baltic",
    ] {
        assert_eq!(
            file(legacy, true, false).as_deref(),
            Some("two.ttf"),
            "{legacy}"
        );
    }
    assert_eq!(
        file("Arial Narrow", false, false).as_deref(),
        Some("five.ttf")
    );
    assert_eq!(file("Arial Black", false, false), None);
    assert_eq!(
        library.families(),
        ["arial".to_string(), "arial narrow".to_string()]
    );
}

#[test]
#[cfg(feature = "render")]
fn a_style_the_family_lacks_takes_the_nearest_face() {
    let library = library_of(&[
        ("regular.ttf", Made::family("Tahoma").file()),
        ("bold.ttf", Made::styled("Tahoma", true, false).file()),
    ]);
    let file = |bold: bool, italic: bool| {
        library
            .family_face("Tahoma", bold, italic)
            .map(|face| face.file)
    };
    assert_eq!(file(false, true).as_deref(), Some("regular.ttf"));
    assert_eq!(file(true, true).as_deref(), Some("bold.ttf"));
}

#[test]
#[cfg(feature = "render")]
fn a_collection_holds_a_face_an_index() {
    let pack = collection(&[
        Made::family("Gothic"),
        Made::styled("Gothic UI", true, false),
    ]);
    let library = library_of(&[("Pack.TTC", pack)]);
    let faces = library.faces_of("pack.ttc");
    assert_eq!(faces.len(), 2);
    let face = library.family_face("gothic ui", true, false).unwrap();
    assert_eq!((face.index, face.key().as_str()), (1, "pack.ttc#1"));
    assert_eq!(
        library.family_face("Gothic", false, false).unwrap().key(),
        "pack.ttc"
    );
    assert!(library.ttf("pack.ttc", 1).is_some());
    assert!(covers(&library.coverage("pack.ttc", 1), 'A'));
}

#[test]
#[cfg(feature = "render")]
fn a_missing_family_is_replaced_by_one_with_the_same_advances_then_of_its_kind() {
    let serif = Made {
        serif_style: 2,
        ..Made::family("Some Serif")
    };
    let library = library_of(&[
        ("serif.ttf", serif.file()),
        ("sans.ttf", Made::family("Some Sans").file()),
        ("liberation.ttf", Made::family("Liberation Sans").file()),
        ("tinos.ttf", Made::family("Tinos").file()),
    ]);
    let alike = |family: &str| {
        library
            .alike_face(family, false, false)
            .map(|face| face.file)
    };
    assert_eq!(alike("Arial").as_deref(), Some("liberation.ttf"));
    assert_eq!(alike("Arial CE").as_deref(), Some("liberation.ttf"));
    assert_eq!(alike("Helvetica").as_deref(), Some("liberation.ttf"));
    assert_eq!(alike("Times New Roman").as_deref(), Some("tinos.ttf"));
    assert_eq!(alike("Liberation Sans"), None);
    assert_eq!(alike("Verdana"), None);
    // The pitch-and-family byte of a style: 34 is variable pitch, swiss.
    assert_eq!(Generic::of_pitch_and_family(34), Some(Generic::Swiss));
    assert_eq!(Generic::of_pitch_and_family(18), Some(Generic::Roman));
    assert_eq!(Generic::of_pitch_and_family(49), Some(Generic::Modern));
    assert_eq!(Generic::of_pitch_and_family(0), None);
    let kind = |generic| {
        library
            .generic_face(generic, false, false)
            .map(|face| face.file)
    };
    assert_eq!(kind(Generic::Roman).as_deref(), Some("serif.ttf"));
    assert_eq!(kind(Generic::Swiss).as_deref(), Some("sans.ttf"));
    assert_eq!(kind(Generic::Modern), None);
}

#[test]
#[cfg(feature = "render")]
fn a_character_a_face_lacks_is_found_in_another_face() {
    let cjk = Made {
        only: Some('中'),
        ..Made::family("Han")
    };
    let library = library_of(&[("latin.ttf", FONT.into()), ("han.ttf", cjk.file())]);
    assert!(covers(&library.coverage("latin.ttf", 0), 'A'));
    assert!(!covers(&library.coverage("latin.ttf", 0), '中'));
    assert!(covers(&library.coverage("han.ttf", 0), '中'));
    assert!(!covers(&library.coverage("han.ttf", 0), 'A'));
    let latin = library.faces_of("latin.ttf");
    let face = library.face_with_char('中', latin.first()).unwrap();
    assert_eq!(face.file, "han.ttf");
    // A run whose face is not known still gets a face that has it.
    assert_eq!(library.face_with_char('中', None).unwrap().file, "han.ttf");
    assert_eq!(library.face_with_char('文', latin.first()), None);
    // The face that lacks the character is never its own stand-in.
    let han = library.faces_of("han.ttf");
    assert_eq!(library.face_with_char('A', han.first()).unwrap().file, "latin.ttf");
    assert_eq!(library.face_with_char('中', han.first()), None);
}

#[test]
#[cfg(feature = "render")]
fn a_stand_in_for_a_character_is_the_nearest_face_that_has_it() {
    let han = |family: &'static str, serif_style: u8, bold: bool| Made {
        only: Some('中'),
        serif_style,
        bold,
        ..Made::family(family)
    };
    let serif = Made {
        serif_style: 2,
        ..Made::family("Times New Roman")
    };
    // In lookup order, the least alike first.
    let library = library_of(&[
        ("arial.ttf", Made::family("Arial").file()),
        ("times.ttf", serif.file()),
        ("script.ttf", han("Some Script", 0, false).file()),
        ("serif.ttf", han("Some Serif", 2, false).file()),
        ("sans-bold.ttf", han("Some Sans", 11, true).file()),
        ("sans.ttf", han("Some Sans", 11, false).file()),
        ("liberation.ttf", han("Liberation Sans", 11, false).file()),
        ("arialbd.ttf", han("Arial", 11, true).file()),
    ]);
    let stand_in = |library: &FontLibrary, file: &str| {
        let own = library.faces_of(file);
        library.face_with_char('中', own.first()).map(|face| face.file)
    };
    // The same family in another style, before everything else.
    assert_eq!(stand_in(&library, "arial.ttf").as_deref(), Some("arialbd.ttf"));
    // A serif face takes the serif one: nothing nearer has the character.
    assert_eq!(stand_in(&library, "times.ttf").as_deref(), Some("serif.ttf"));
    // Without the family: one with the same advances, then one of the same
    // kind in the same weight, then in another weight, then any.
    let without = |dropped: &[&str]| {
        let all = [
            ("arial.ttf", Made::family("Arial")),
            ("script.ttf", han("Some Script", 0, false)),
            ("serif.ttf", han("Some Serif", 2, false)),
            ("sans-bold.ttf", han("Some Sans", 11, true)),
            ("sans.ttf", han("Some Sans", 11, false)),
            ("liberation.ttf", han("Liberation Sans", 11, false)),
        ];
        let files: Vec<(&str, Arc<[u8]>)> = all
            .iter()
            .filter(|(name, _)| !dropped.contains(name))
            .map(|(name, made)| (*name, made.file()))
            .collect();
        stand_in(&library_of(&files), "arial.ttf")
    };
    assert_eq!(without(&[]).as_deref(), Some("liberation.ttf"));
    assert_eq!(without(&["liberation.ttf"]).as_deref(), Some("sans.ttf"));
    assert_eq!(without(&["liberation.ttf", "sans.ttf"]).as_deref(), Some("sans-bold.ttf"));
    let rest = ["liberation.ttf", "sans.ttf", "sans-bold.ttf"];
    assert_eq!(without(&rest).as_deref(), Some("script.ttf"));
}

#[test]
#[cfg(feature = "render")]
fn a_layer_looks_in_its_own_fonts_before_its_parents() {
    let shared = library_of(&[
        ("arial.ttf", Made::family("Arial").file()),
        ("other.ttf", Made::family("Other").file()),
    ]);
    let own: Arc<[u8]> = Made::family("Mine").file();
    let files = [("Arial.ttf".to_string(), Arc::clone(&own))];
    let layer = FontLibrary::layered(Some(&shared), &files, &[], false);
    assert!(Arc::ptr_eq(&layer.bytes("arial.ttf").unwrap(), &own));
    assert!(layer.bytes("other.ttf").is_some());
    // The parent's file of that name is hidden, with its family.
    assert_eq!(layer.family_face("Arial", false, false), None);
    assert_eq!(
        layer.family_face("Mine", false, false).unwrap().file,
        "arial.ttf"
    );
    assert_eq!(
        layer.family_face("Other", false, false).unwrap().file,
        "other.ttf"
    );
    // What a layer parsed of its parent's file is kept by the parent.
    let parsed = layer.ttf("other.ttf", 0).unwrap();
    assert!(Arc::ptr_eq(&parsed, &shared.ttf("other.ttf", 0).unwrap()));
    assert_eq!(shared.family_face("Mine", false, false), None);
}

#[test]
fn a_font_map_is_pairs_of_a_name_and_its_substitute() {
    let map =
        parse_font_map("cibt;CITYB___.TTF\r\n\n  romans.shx ; simplex.shx  \nno pair\n;x\ny;\n");
    assert_eq!(
        map,
        [
            ("cibt".to_string(), "CITYB___.TTF".to_string()),
            ("romans.shx".to_string(), "simplex.shx".to_string()),
        ]
    );
    assert_eq!(mapped(&map, "CIBT.pfb"), Some("CITYB___.TTF"));
    assert_eq!(mapped(&map, "CIBT"), Some("CITYB___.TTF"));
    assert_eq!(mapped(&map, r"C:\fonts\cibt.shx"), Some("CITYB___.TTF"));
    assert_eq!(mapped(&map, "Romans"), Some("simplex.shx"));
    assert_eq!(mapped(&map, "ROMANS.SHX"), Some("simplex.shx"));
    assert_eq!(mapped(&map, "romand.shx"), None);
    assert_eq!(mapped(&map, ""), None);
}

#[test]
fn a_windows_font_file_is_known_by_its_name() {
    assert_eq!(family_of_file("ARIAL.TTF"), Some(("arial", false, false)));
    assert_eq!(family_of_file("arialbd.ttf"), Some(("arial", true, false)));
    assert_eq!(
        family_of_file("timesbi.ttf"),
        Some(("times new roman", true, true))
    );
    assert_eq!(
        family_of_file("calibriz.ttf"),
        Some(("calibri", true, true))
    );
    assert_eq!(family_of_file("arialn.ttf"), None);
    assert_eq!(family_of_file("romans.shx"), None);
}

#[test]
fn system_font_dirs_are_folders_that_exist() {
    let dirs = system_font_dirs();
    for dir in &dirs {
        assert!(dir.is_dir(), "{}", dir.display());
    }
    let mut unique = dirs.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), dirs.len());
    // A library of them can be built and asked without reading a font whole.
    let library = FontLibrary::new().with_system_fonts();
    assert_eq!(library.locate("no-such-font-anywhere.shx"), None);
    assert_eq!(library.reads(), 0);
}

#[test]
#[cfg(feature = "render")]
fn a_library_is_shared_between_threads() {
    fn shared<T: Send + Sync + Clone>(_: &T) {}
    let library = library_of(&[("test.ttf", FONT.into())]);
    shared(&library);
    let other = library.clone();
    let parsed = std::thread::spawn(move || other.ttf("test.ttf", 0))
        .join()
        .unwrap();
    assert!(Arc::ptr_eq(
        &parsed.unwrap(),
        &library.ttf("test.ttf", 0).unwrap()
    ));
}

/// A `cmap` table with one Unicode subtable (platform 0, encoding 4) made of
/// `body`.
#[cfg(feature = "render")]
fn cmap_with(body: &[u8]) -> Vec<u8> {
    let mut table = vec![0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 12];
    table.extend_from_slice(body);
    table
}

/// A format 12 subtable whose `groups` map `start..=end` to glyphs from 1.
#[cfg(feature = "render")]
fn format_12(groups: &[(u32, u32)]) -> Vec<u8> {
    let length = 16 + 12 * groups.len() as u32;
    let mut body = vec![0, 12, 0, 0];
    body.extend(length.to_be_bytes());
    body.extend(0u32.to_be_bytes());
    body.extend((groups.len() as u32).to_be_bytes());
    for (start, end) in groups {
        body.extend(start.to_be_bytes());
        body.extend(end.to_be_bytes());
        body.extend(1u32.to_be_bytes());
    }
    body
}

#[test]
#[cfg(feature = "render")]
fn a_cmap_that_lists_billions_of_code_points_is_read_up_to_the_budget() {
    // A sound table: two groups, read whole.
    let (ranges, visits) = cmap_coverage(&cmap_with(&format_12(&[(0x41, 0x5A), (0x1F600, 0x1F64F)]))).unwrap();
    assert_eq!(ranges, [(0x41, 0x5A), (0x1F600, 0x1F64F)]);
    assert_eq!(visits, 26 + 80);
    // Sixteen groups that each claim every 32-bit number: 64 billion code
    // points by the table, the budget by the count.
    let groups: Vec<(u32, u32)> = (0..16).map(|index| (index, u32::MAX)).collect();
    let (ranges, visits) = cmap_coverage(&cmap_with(&format_12(&groups))).unwrap();
    assert_eq!(visits, MAX_CMAP_VISITS);
    assert!(ranges.iter().all(|(_, end)| *end <= 0x10_FFFF), "{ranges:?}");
    assert!(!ranges.is_empty());
    // The same as format 4: segments that all span the 16 bits.
    let segments = 2000u16;
    let mut body = vec![0, 4];
    body.extend((16 + 8 * segments).to_be_bytes());
    body.extend([0, 0]);
    body.extend((segments * 2).to_be_bytes());
    body.extend([0; 6]);
    body.extend(std::iter::repeat_n([0xFF, 0xFF], usize::from(segments)).flatten());
    body.extend([0, 0]);
    body.extend(std::iter::repeat_n([0, 0], usize::from(segments)).flatten());
    // idDelta 1: code c is glyph c + 1.
    body.extend(std::iter::repeat_n([0, 1], usize::from(segments)).flatten());
    body.extend(std::iter::repeat_n([0, 0], usize::from(segments)).flatten());
    let (ranges, visits) = cmap_coverage(&cmap_with(&body)).unwrap();
    assert_eq!(visits, MAX_CMAP_VISITS);
    assert!(!ranges.is_empty());
    // The face of the tests still covers what it did.
    let cmap = tables_of(FONT).into_iter().find(|(tag, _)| tag == b"cmap").unwrap().1;
    let (ranges, visits) = cmap_coverage(&cmap).unwrap();
    assert!(visits < 0x1_0000 && !ranges.is_empty(), "{visits} {ranges:?}");
}

#[test]
fn a_fallback_only_file_is_found_only_as_the_fallback_and_hides_no_other() {
    let only: Arc<[u8]> = Arc::from(&b"only"[..]);
    let plain: Arc<[u8]> = Arc::from(&b"plain"[..]);
    // On its own: not by its name, only by the lookup of the fallback font.
    let library = FontLibrary::new().add_fallback_file("Fonts/X.ttf", Arc::clone(&only));
    assert_eq!(library.locate("x.ttf"), None);
    assert_eq!(library.locate("x"), None);
    let found = library.locate_with("x.ttf", true).unwrap();
    assert_eq!((found.name.as_str(), found.path), ("x.ttf", PathBuf::new()));
    assert_eq!(library.bytes("x.ttf").as_deref(), Some(&b"only"[..]));
    // A folder that holds the name is not hidden, whichever came first: the
    // file on disk is what the name means, as the fallback font too.
    let dir = empty_dir("acadrust-fonts-fallback-only");
    std::fs::write(dir.join("X.ttf"), b"disk").unwrap();
    for library in [
        FontLibrary::new()
            .add_dir(&dir)
            .add_fallback_file("x.ttf", Arc::clone(&only)),
        FontLibrary::new()
            .add_fallback_file("x.ttf", Arc::clone(&only))
            .add_dir(&dir),
    ] {
        assert_eq!(library.locate("x.ttf").unwrap().path, dir.join("X.ttf"));
        assert_eq!(library.locate("x").unwrap().path, dir.join("X.ttf"));
        let fallback = library.locate_with("x.ttf", true).unwrap();
        assert_eq!(fallback.path, dir.join("X.ttf"));
        assert_eq!(library.bytes("x.ttf").as_deref(), Some(&b"disk"[..]));
    }
    // Nor is a font in memory of the same name, added before or after.
    for library in [
        FontLibrary::new()
            .add_file("x.ttf", Arc::clone(&plain))
            .add_fallback_file("x.ttf", Arc::clone(&only)),
        FontLibrary::new()
            .add_fallback_file("x.ttf", Arc::clone(&only))
            .add_file("x.ttf", Arc::clone(&plain)),
    ] {
        assert!(library.locate("x.ttf").is_some());
        assert_eq!(library.bytes("x.ttf").as_deref(), Some(&b"plain"[..]));
    }
    // Nor the file of a library under the one that holds it, nor one of
    // the compile's own files over it.
    let parent = FontLibrary::new().add_file("x.ttf", Arc::clone(&plain));
    let child = FontLibrary::layered(Some(&parent), &[], &[], false)
        .add_fallback_file("x.ttf", Arc::clone(&only));
    assert!(child.locate("x.ttf").is_some());
    assert_eq!(child.bytes("x.ttf").as_deref(), Some(&b"plain"[..]));
    let parent = FontLibrary::new().add_fallback_file("x.ttf", Arc::clone(&only));
    let files = [("x.ttf".to_string(), Arc::clone(&plain))];
    let child = FontLibrary::layered(Some(&parent), &files, &[], false);
    assert!(child.locate("x.ttf").is_some());
    assert_eq!(child.bytes("x.ttf").as_deref(), Some(&b"plain"[..]));
    let child = FontLibrary::layered(Some(&parent), &[], &[], false);
    assert_eq!(child.locate("x.ttf"), None);
    assert_eq!(child.locate_with("x.ttf", true).unwrap().name, "x.ttf");
    assert_eq!(child.bytes("x.ttf").as_deref(), Some(&b"only"[..]));
    // A font like any other added after the fallback-only file was read
    // and parsed takes its place with its own parse, in memory or in a
    // folder: what was kept under the name is dropped.
    let shapes = |above: u8| -> Arc<[u8]> {
        let records = [
            (0, "TEST".to_string(), vec![above, 2, 0, 0]),
            (65, String::new(), vec![1, 0x40, 0]),
        ];
        crate::render::shx::write_shapes10(&records).into()
    };
    let above = |library: &FontLibrary| library.shx("more.shx").unwrap().above();
    let library = FontLibrary::new().add_fallback_file("more.shx", shapes(6));
    assert_eq!(above(&library), 6.0);
    let library = library.add_file("more.shx", shapes(9));
    assert_eq!(above(&library), 9.0);
    assert_eq!(library.bytes("more.shx"), Some(shapes(9)));
    let dir = empty_dir("acadrust-fonts-fallback-only-later");
    std::fs::write(dir.join("more.shx"), shapes(9)).unwrap();
    let library = FontLibrary::new().add_fallback_file("more.shx", shapes(6));
    assert_eq!(above(&library), 6.0);
    let library = library.add_dir(&dir);
    assert_eq!(above(&library), 9.0);
    assert_eq!(library.locate("more.shx").unwrap().path, dir.join("more.shx"));
    // The faces of a TrueType file are read again as well; their family
    // names are read with the `render` feature only.
    #[cfg(feature = "render")]
    {
        let library =
            FontLibrary::new().add_fallback_file("x.ttf", Made::family("One").file());
        assert_eq!(library.faces_of("x.ttf")[0].families, ["one"]);
        let library = library.add_file("x.ttf", Made::family("Two").file());
        assert_eq!(library.faces_of("x.ttf")[0].families, ["two"]);
    }
}
