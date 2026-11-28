//! The catalog manifest: a gravity catalog's `<name>.apc`, the pXML
//! document that maps the catalog to its chapters, part families and
//! per-family part tables.
//!
//! ```text
//! <pXML id="16C49365-…" name="US Imperial Pipes">
//!   <Desc>…</Desc>                 the id is the in-DWG part definition's
//!   <DefaultLinearUnits>inch</…>   CatID; the manifest sits at the root of
//!   <Chapter name="Circular Pipes">  the catalog's folder
//!     <Part name="AeccCircularConcretePipe_Imperial" id="30921980-…">
//!       <Desc>Concrete Pipe</Desc>
//!       <Images><URL xlink:href="Circular Pipes\….bmp"/></Images>
//!       <TableRef><URL xlink:href="Circular Pipes\…xml"/></TableRef>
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
    /// The family's name (`AeccCircularConcretePipe_Imperial`, ...).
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
    /// manifest's folder.
    pub fn table_path(&self, family: &FamilyRef) -> Option<PathBuf> {
        (!family.table.is_empty()).then(|| {
            let dir = self.path.parent().unwrap_or(Path::new("."));
            dir.join(family.table.replace('\\', "/"))
        })
    }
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

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<pXML id="16C49365-B844-484b-92CE-9A8ACE681B57" version="1.0" name="US Imperial Pipes" xml:lang="en">
	<Desc>US Imperial Pipe Catalog</Desc>
	<DefaultLinearUnits>inch</DefaultLinearUnits>
	<Chapter name="Circular Pipes">Circular Pipes
		<Part name="AeccCircularConcretePipe_Imperial" id="30921980-2D9B-493A-88C5-6D10AEA8B835">
			<Desc>Concrete Pipe</Desc>
			<TableRef>
				<URL xlink:href="Circular Pipes\AeccCircularConcretePipe_Imperial.xml"/>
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
        let c = Catalog::parse(MANIFEST, Path::new("catalogs/US Imperial Pipes/US Imperial Pipes.apc")).unwrap();
        assert_eq!(c.id, "16C49365-B844-484b-92CE-9A8ACE681B57");
        assert_eq!(c.name, "US Imperial Pipes");
        assert_eq!(c.default_linear_units, "inch");
        assert_eq!(c.chapters.len(), 1);
        let (ch, f) = c.family("AeccCircularConcretePipe_Imperial").unwrap();
        assert_eq!(ch.name, "Circular Pipes");
        assert_eq!(f.id, "30921980-2D9B-493A-88C5-6D10AEA8B835");
        assert_eq!(f.table, r"Circular Pipes\AeccCircularConcretePipe_Imperial.xml");
        let s = f.search.clone().unwrap();
        assert_eq!((s.domain.as_str(), s.part_type.as_str(), s.part_subtype.as_str()), ("Pipe_Domain", "Pipe", "Undefined"));
        assert_eq!(s.part_shape, "SweptShape_Circular");
        assert!(!s.placeholder && !s.hidepart);
        // The TableRef resolves under the manifest's folder, separators
        // normalized.
        assert_eq!(
            c.table_path(f).unwrap(),
            Path::new("catalogs/US Imperial Pipes/Circular Pipes/AeccCircularConcretePipe_Imperial.xml")
        );
        // Family lookups by GUID ignore the case the snapshot prints.
        assert!(c.family_by_id("30921980-2d9b-493a-88c5-6d10aea8b835").is_some());
        assert!(c.family("AeccEggShapedConcretePipe_Imperial").is_none());
    }

    #[test]
    fn unknown_manifest_forms_fail() {
        assert!(Catalog::parse("<NotACatalog/>", Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML id="i" name="n"><Wobble/></pXML>"#, Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML name="n"></pXML>"#, Path::new("x")).is_err());
        assert!(Catalog::parse(r#"<pXML id="i" name="n"><Chapter><Part name="p"/></Chapter></pXML>"#, Path::new("x")).is_err());
    }
}
