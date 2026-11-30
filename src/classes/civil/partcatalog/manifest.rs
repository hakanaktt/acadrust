//! The catalog manifest: a gravity catalog's `<name>.apc`, the pXML
//! document that maps the catalog to its chapters, part families and
//! per-family part tables.
//!
//! ```text
//! <pXML id="12345678-…" name="Test Pipe Catalog">
//!   <Desc>…</Desc>                 the id is the in-DWG part definition's
//!   <DefaultLinearUnits>inch</…>   CatID; the manifest sits at the root of
//!   <Chapter name="Round Pipes">   the catalog's folder
//!     <Part name="TestRoundConcretePipe" id="11111111-…">
//!       <Desc>Test round pipe</Desc>
//!       <Images><URL xlink:href="Round Pipes\….bmp"/></Images>
//!       <TableRef><URL xlink:href="Round Pipes\…xml"/></TableRef>
//!       <Extrinsic name="AeccPartSearchAttribList">
//!         <AeccPartSearchAttribList domain="Pipe_Domain" part_type="Pipe"
//!            part_subtype="Undefined" part_shape="SweptShape_Circular"
//!            placeholder="False" hidepart="False"/>
//! ```
//!
//! A `Part`'s `id` is the family's GUID (the in-DWG identity's `PrtID`); a
//! `TableRef`'s URL is relative to the manifest's folder (backslashes in
//! the installed catalogs).

use crate::classes::civil::pkt::xml::Element;
use crate::error::DxfError;
use std::path::{Path, PathBuf};

fn fail(m: impl Into<String>) -> DxfError {
    DxfError::Parse(format!("part catalog: {}", m.into()))
}

/// The search attributes a UI filters part families by.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SearchAttribs {
    /// `Pipe_Domain`, `Structure_Domain`.
    pub domain: String,
    /// `Pipe`, `Struct_Junction`, ...
    pub part_type: String,
    pub part_subtype: String,
    /// `SweptShape_Circular`, `BoundingShape_Cylinder`, ...
    pub part_shape: String,
    pub placeholder: bool,
    pub hidepart: bool,
}

/// One part family as the manifest lists it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FamilyRef {
    /// The family's name (the manifest `Part`'s, e.g. a hand-written
    /// test's `TestRoundConcretePipe`).
    pub name: String,
    /// The family's GUID — the in-DWG identity's `PrtID`.
    pub id: String,
    pub description: String,
    /// The part table's URL (`TableRef`), relative to the manifest's
    /// folder, as written.
    pub table: String,
    /// The chapter images' URLs, in document order.
    pub images: Vec<String>,
    pub search: Option<SearchAttribs>,
}

/// One chapter of a catalog: the UI's grouping of part families.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Chapter {
    pub name: String,
    pub description: String,
    pub parts: Vec<FamilyRef>,
}

/// A catalog manifest (the `.apc`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Catalog {
    /// The manifest's `pXML` `id` — the in-DWG part definition's `CatID`.
    pub id: String,
    pub name: String,
    pub description: String,
    /// `inch`, `mm`, ... (`DefaultLinearUnits`).
    pub default_linear_units: String,
    pub chapters: Vec<Chapter>,
    /// The manifest's path, which the `TableRef` URLs resolve against.
    pub path: PathBuf,
}

impl Catalog {
    /// Parses a manifest document; `path` is the `.apc`'s path.
    pub fn parse(text: &str, path: &Path) -> Result<Catalog, DxfError> {
        let root = crate::classes::civil::pkt::xml::parse(text).map_err(fail)?;
        if root.name != "pXML" {
            return Err(fail(format!("root element <{}>, expected <pXML>", root.name)));
        }
        let mut c = Catalog {
            id: root.get("id").unwrap_or_default().to_string(),
            name: root.get("name").unwrap_or_default().to_string(),
            path: path.to_path_buf(),
            ..Default::default()
        };
        if c.id.is_empty() || c.name.is_empty() {
            return Err(fail("pXML without its id or name"));
        }
        for e in root.elements() {
            match e.name.as_str() {
                "Desc" => c.description = e.inner_text(),
                "DefaultLinearUnits" => c.default_linear_units = e.inner_text(),
                "Chapter" => c.chapters.push(Self::chapter(e)?),
                "Images" | "Supplier" | "Extrinsics" => {}
                other => return Err(fail(format!("unknown manifest form <{other}>"))),
            }
        }
        Ok(c)
    }

    fn chapter(e: &Element) -> Result<Chapter, DxfError> {
        let mut ch = Chapter {
            name: e.get("name").unwrap_or_default().to_string(),
            description: e.first("Desc").map(|d| d.inner_text()).unwrap_or_default(),
            ..Default::default()
        };
        if ch.name.is_empty() {
            return Err(fail("chapter without a name"));
        }
        for p in e.elements().filter(|e| e.name == "Part") {
            let mut f = FamilyRef {
                name: p.get("name").unwrap_or_default().to_string(),
                id: p.get("id").unwrap_or_default().to_string(),
                description: p.first("Desc").map(|d| d.inner_text()).unwrap_or_default(),
                ..Default::default()
            };
            if f.name.is_empty() || f.id.is_empty() {
                return Err(fail(format!("part without a name or id in chapter {}", ch.name)));
            }
            if let Some(t) = p.elements().find(|e| e.name == "TableRef") {
                f.table = t.elements().find(|u| u.name == "URL").and_then(|u| u.get("xlink:href")).unwrap_or_default().to_string();
            }
            if let Some(imgs) = p.elements().find(|e| e.name == "Images") {
                f.images = imgs
                    .elements()
                    .filter(|i| i.name == "Image")
                    .filter_map(|i| i.elements().find(|u| u.name == "URL"))
                    .filter_map(|u| u.get("xlink:href"))
                    .map(String::from)
                    .collect();
            }
            if let Some(xs) = p.elements().find(|e| e.name == "Extrinsics") {
                f.search = xs
                    .elements()
                    .find(|x| x.name == "Extrinsic" && x.get("name") == Some("AeccPartSearchAttribList"))
                    .and_then(|x| x.first("AeccPartSearchAttribList"))
                    .map(|a| SearchAttribs {
                        domain: a.get("domain").unwrap_or_default().to_string(),
                        part_type: a.get("part_type").unwrap_or_default().to_string(),
                        part_subtype: a.get("part_subtype").unwrap_or_default().to_string(),
                        part_shape: a.get("part_shape").unwrap_or_default().to_string(),
                        placeholder: a.get("placeholder").is_some_and(|v| v.eq_ignore_ascii_case("true")),
                        hidepart: a.get("hidepart").is_some_and(|v| v.eq_ignore_ascii_case("true")),
                    });
            }
            ch.parts.push(f);
        }
        Ok(ch)
    }

    /// The family named `name` (a manifest's family names are unique per
    /// catalog), with the chapter it sits in.
    pub fn family(&self, name: &str) -> Option<(&Chapter, &FamilyRef)> {
        self.chapters.iter().find_map(|ch| ch.parts.iter().find(|p| p.name == name).map(|p| (ch, p)))
    }

    /// The family whose GUID is `id` (the in-DWG identity's `PrtID`).
    pub fn family_by_id(&self, id: &str) -> Option<(&Chapter, &FamilyRef)> {
        self.chapters.iter().find_map(|ch| ch.parts.iter().find(|p| p.id.eq_ignore_ascii_case(id)).map(|p| (ch, p)))
    }

    /// The part table a family's `TableRef` names, resolved against the
    /// manifest's folder. A `TableRef` that leaves the catalog folder —
    /// an absolute path, a drive letter or URL scheme, a `..` segment —
    /// is refused.
    pub fn table_path(&self, family: &FamilyRef) -> Option<PathBuf> {
        resolve_under(self.path.parent().unwrap_or(Path::new(".")), &family.table)
    }
}

/// Resolves a `TableRef`'s URL against the manifest's folder, refusing
/// anything that leaves the catalog folder — identically on every
/// platform. The URL is split on both separator styles (`\` as the
/// installed catalogs write it, `/` as pXML and Unix write it) and only
/// plain in-folder segments are pushed onto the folder, so the result
/// carries the host's own separators; empty segments (a rooted or UNC
/// form), `..` (which climbs out) and `:`-bearing segments (a `:` cannot
/// appear in a relative path — that rules out Windows drive letters and
/// URL schemes wherever the code runs) are refused. The resolution is
/// then verified to sit inside the folder by `std::path`'s own
/// component comparison, so no absolute form can slip through on any
/// host.
fn resolve_under(dir: &Path, table: &str) -> Option<PathBuf> {
    if table.is_empty() || table.starts_with(['/', '\\']) {
        return None;
    }
    let mut path = dir.to_path_buf();
    for seg in table.split(['\\', '/']) {
        match seg {
            "" | ".." => return None,
            "." => {}
            s if s.contains(':') => return None,
            s => path.push(s),
        }
    }
    path.starts_with(dir).then_some(path)
}

/// The gravity catalogs of a `Pipes Catalog` folder: every `<folder>/<name>
/// .apc` one level down, each in the folder its parts' tables live under.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CatalogSet {
    pub root: PathBuf,
    pub catalogs: Vec<Catalog>,
}

impl CatalogSet {
    /// Opens a folder of catalogs; missing folders and unreadable entries
    /// surface as errors, unknown manifest forms as parse errors.
    pub fn open(dir: &Path) -> Result<CatalogSet, DxfError> {
        let mut set = CatalogSet {
            root: dir.to_path_buf(),
            catalogs: Vec::new(),
        };
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| fail(e.to_string()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        for folder in entries {
            for apc in std::fs::read_dir(&folder)
                .map_err(|e| fail(e.to_string()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("apc")))
            {
                let text = std::fs::read_to_string(&apc).map_err(|e| fail(e.to_string()))?;
                set.catalogs.push(Catalog::parse(&text, &apc)?);
            }
        }
        Ok(set)
    }

    /// The catalog whose manifest id is `id` (the in-DWG `CatID`).
    pub fn by_id(&self, id: &str) -> Option<&Catalog> {
        self.catalogs.iter().find(|c| c.id.eq_ignore_ascii_case(id))
    }

    /// The part table of the family `part_id` names in catalog `catalog_id`
    /// — the resolution an in-DWG part definition's identity asks for
    /// (`CatID`, `PrtNm`, `PrtID`).
    pub fn family_table(&self, catalog_id: &str, part_id: &str) -> Result<Option<super::family::PartFamily>, DxfError> {
        let Some(c) = self.by_id(catalog_id) else {
            return Ok(None);
        };
        let Some((_, f)) = c.family_by_id(part_id) else {
            return Ok(None);
        };
        let Some(path) = c.table_path(f) else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&path).map_err(|e| fail(e.to_string()))?;
        super::family::PartFamily::parse(&text).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-written manifest (invented catalog, family and part names —
    /// no installed-catalog content): one chapter with one part. The
    /// element and attribute vocabulary is the format's grammar.
    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<pXML id="12345678-1234-4678-8234-567812345678" version="1.0" name="Test Pipe Catalog" xml:lang="en">
	<Desc>Hand-written test catalog</Desc>
	<DefaultLinearUnits>inch</DefaultLinearUnits>
	<Chapter name="Round Pipes">Round Pipes
		<Part name="TestRoundConcretePipe" id="11111111-2222-4333-8444-555555555555">
			<Desc>Test round pipe</Desc>
			<TableRef>
				<URL xlink:href="Round Pipes\TestRoundConcretePipe.xml"/>
			</TableRef>
			<Extrinsics>
				<Extrinsic name="AeccPartSearchAttribList">
					<AeccPartSearchAttribList domain="Pipe_Domain" part_type="Pipe" part_subtype="Undefined" part_shape="SweptShape_Circular" placeholder="False" hidepart="False"/>
				</Extrinsic>
			</Extrinsics>
		</Part>
	</Chapter>
</pXML>"#;

    #[test]
    fn a_manifest_reads_its_chapters_and_families() {
        let c = Catalog::parse(MANIFEST, Path::new("catalogs/Test Pipe Catalog/Test Pipe Catalog.apc")).unwrap();
        assert_eq!(c.id, "12345678-1234-4678-8234-567812345678");
        assert_eq!(c.name, "Test Pipe Catalog");
        assert_eq!(c.default_linear_units, "inch");
        assert_eq!(c.chapters.len(), 1);
        let (ch, f) = c.family("TestRoundConcretePipe").unwrap();
        assert_eq!(ch.name, "Round Pipes");
        assert_eq!(f.id, "11111111-2222-4333-8444-555555555555");
        assert_eq!(f.table, r"Round Pipes\TestRoundConcretePipe.xml");
        let s = f.search.clone().unwrap();
        assert_eq!((s.domain.as_str(), s.part_type.as_str(), s.part_subtype.as_str()), ("Pipe_Domain", "Pipe", "Undefined"));
        assert_eq!(s.part_shape, "SweptShape_Circular");
        assert!(!s.placeholder && !s.hidepart);
        // The TableRef resolves under the manifest's folder, in the
        // host's own separators.
        assert_eq!(
            c.table_path(f).unwrap(),
            Path::new("catalogs").join("Test Pipe Catalog").join("Round Pipes").join("TestRoundConcretePipe.xml")
        );
        // Family lookups by GUID ignore the case the snapshot prints.
        assert!(c.family_by_id("11111111-2222-4333-8444-555555555555".to_ascii_lowercase().as_str()).is_some());
        assert!(c.family("TestEggShapedPipe").is_none());
    }

    /// A `TableRef` that leaves the catalog folder — a `..` segment in
    /// either separator style, an absolute path, a drive letter (both
    /// slash styles), a UNC form or a URL scheme — resolves to nothing;
    /// an in-folder ref resolves to the same platform-native path in
    /// either style.
    #[test]
    fn table_refs_outside_the_catalog_folder_are_refused() {
        let table = |url: &str| {
            let c = Catalog::parse(
                &format!(r#"<pXML id="i" name="n"><Chapter name="c"><Part name="p" id="j"><TableRef><URL xlink:href="{url}"/></TableRef></Part></Chapter></pXML>"#),
                Path::new("catalogs/Test Pipe Catalog.apc"),
            )
            .unwrap();
            c.table_path(&c.chapters[0].parts[0])
        };
        // In-folder refs, both separator styles, one platform-native
        // result.
        let inside = PathBuf::from("catalogs").join("Chapter").join("T.xml");
        assert_eq!(table(r"Chapter\T.xml"), Some(inside.clone()));
        assert_eq!(table("Chapter/T.xml"), Some(inside));
        // The climb-outs, both styles.
        assert_eq!(table(r"sub\..\T.xml").as_deref(), None);
        assert_eq!(table("sub/../T.xml").as_deref(), None);
        assert_eq!(table(r"..\outside.xml").as_deref(), None);
        assert_eq!(table("../outside.xml").as_deref(), None);
        // The rooted forms, both styles, and the empty ref.
        assert_eq!(table("/abs/T.xml").as_deref(), None);
        assert_eq!(table(r"\abs\T.xml").as_deref(), None);
        assert_eq!(table(r"\\host\share\T.xml").as_deref(), None);
        assert_eq!(table(""), None);
        // The drive letter, both styles, and a URL scheme — refused by
        // the `:` rule on every host.
        assert_eq!(table(r"C:\Windows\T.xml").as_deref(), None);
        assert_eq!(table("C:/Windows/T.xml").as_deref(), None);
        assert_eq!(table("http://host/T.xml").as_deref(), None);
    }

    #[test]
    fn unknown_manifest_forms_fail() {
        assert!(Catalog::parse("<NotACatalog/>", Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML id="i" name="n"><Wobble/></pXML>"#, Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML name="n"></pXML>"#, Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML id="i" name="n"><Chapter><Part name="p"/></Chapter></pXML>"#, Path::new("x")).is_err());
    }
}
