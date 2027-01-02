//! New Mechanical objects in an open drawing, as complete native records.
//!
//! [`add_mechanical_objects`] writes each object with everything it refers
//! to: the project, the standard, the bill of materials, its rows and the data
//! of the parts. What the drawing already has is used; what it lacks is added,
//! with one plain metric standard `ISO`.
//!
//! The records follow stored ones value by value, in version 194, the one most
//! stored drawings have. No stored record shows where the size of a fillet
//! weld on a symbol of this version is; it is taken from later versions.

use super::PartReference;
use crate::classes::aec::arch::{ensure_layer_as, ArchPlace};
use crate::classes::aec::property_set::{add_dictionary, dictionary, ensure_named_dictionary, entry, list};
use crate::classes::aec::record::{
    add_native_entities, add_native_objects_as, quoted, set_native_records, AecField, AecRecord, AecValue, NewObject,
};
use crate::classes::record::from_text_with;
use crate::classes::Toolset;
use crate::entities::{EntityCommon, EntityType};
use crate::error::DxfError;
use crate::objects::{AcMeScope, ClassObject, ClassObjectData, ObjectType};
use crate::tables::{BlockRecord, TextStyle};
use crate::types::{DxfVersion, Handle, Vector3};
use crate::CadDocument;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

/// The geometrical characteristic of a [`MechanicalObject::ToleranceFrame`],
/// with its stored number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToleranceSymbol {
    Straightness = 1,
    Flatness = 2,
    Circularity = 3,
    Perpendicularity = 8,
    Parallelism = 9,
    Position = 10,
    Concentricity = 11,
    Runout = 13,
}

/// A new object. Points are in drawing coordinates.
///
/// A leader runs from its arrow to the annotation, which stands at the last
/// point. With less than two points there is no leader and the annotation
/// stands at the point, or at the origin of its place.
#[derive(Debug, Clone, PartialEq)]
pub enum MechanicalObject {
    /// Makes the origin of its place a part with these names and values, such
    /// as `NAME`, `DESCR`, `STANDARD`, `MATERIAL`, `QTY` and `BOM_UNITS`.
    PartReference { attributes: Vec<(String, String)> },
    /// The item number of `part`, a part reference. A part that is not in the
    /// bill of materials gets a row there with the next number.
    Balloon { part: Handle, leader: Vec<Vector3> },
    /// All rows of the bill of materials, where parts without a row get one.
    /// The origin of its place is the lower right corner.
    PartsList,
    Datum { letter: String, leader: Vec<Vector3> },
    /// `text` may hold the format codes of a multiline text.
    Note { text: String, leader: Vec<Vector3> },
    ToleranceFrame { symbol: ToleranceSymbol, tolerance: String, datums: [String; 3], leader: Vec<Vector3> },
    /// A fillet weld of the given size.
    Weld { text: String, leader: Vec<Vector3> },
    /// A section seen to the left of `path`. The origin of its place is where
    /// the label of the section view stands.
    SectionLine { path: Vec<Vector3>, letter: String },
    /// A circle around the origin of its place, with a label below.
    Detail { radius: f64, letter: String },
}

/// An object to add. `scale` is the drawing length of a length on paper: 1
/// for a drawing at 1:1, 10 for one at 1:10.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMechanicalObject {
    pub object: MechanicalObject,
    pub place: ArchPlace,
    pub scale: f64,
}

/// Adds `new` to model space or to `owner` and returns their handles: all of
/// them, or none and no change when one cannot be written. Of a section line
/// or detail it is the handle of the symbol, not of its label.
///
/// `metre` is the number of drawing units to the metre. For drawings from
/// AC1024 on.
pub fn add_mechanical_objects(
    document: &mut CadDocument,
    metre: f64,
    owner: Option<Handle>,
    new: &[NewMechanicalObject],
) -> Result<Vec<Handle>, DxfError> {
    if !metre.is_finite() || metre <= 0.0 {
        return Err(invalid("the drawing unit must have a length"));
    }
    if document.version < DxfVersion::AC1024 {
        return Err(invalid("an object of this class needs a drawing of version AC1024 or later"));
    }
    new.iter().try_for_each(check)?;
    let before = document.clone();
    let owner = owner.unwrap_or(document.header.model_space_block_handle);
    let added = Build::new(document, metre / 1000.0, owner).and_then(|build| build.add(new));
    if added.is_err() {
        *document = before;
    }
    added
}

/// The name that the class `cpp` gives for its application.
pub(in crate::classes) fn application(cpp: &str) -> String {
    const PRODUCT: &str = "Product Description: AutoCAD Mechanical|Company: Autodesk, Inc.";
    match cpp {
        "AcmDataEntry" | "AcmDataEntryPart" | "AcmDataEntryBlock" => format!("\"AcmSymBB\" \"{PRODUCT}\""),
        _ if cpp.starts_with("AcAm") => "DesignerAssemblies".into(),
        _ if cpp.contains("Std") || cpp.contains("Standard") => format!("\"Amdt_StdImp|{PRODUCT}\""),
        _ => format!("\"AcmSymBB|{PRODUCT}\""),
    }
}

fn invalid(message: &str) -> DxfError {
    DxfError::Parse(message.into())
}

fn check(new: &NewMechanicalObject) -> Result<(), DxfError> {
    use MechanicalObject::*;
    let ArchPlace { origin, x_axis, y_axis, z_axis } = new.place;
    let (points, sized) = match &new.object {
        Balloon { leader, .. }
        | Datum { leader, .. }
        | Note { leader, .. }
        | ToleranceFrame { leader, .. }
        | Weld { leader, .. } => (leader.as_slice(), true),
        SectionLine { path, .. } => (path.as_slice(), path.len() > 1 && path.windows(2).all(|p| p[0] != p[1])),
        Detail { radius, .. } => (&[][..], radius.is_finite() && *radius > 0.0),
        PartReference { .. } | PartsList => (&[][..], true),
    };
    let finite = |v: &Vector3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
    if !sized || !(new.scale.is_finite() && new.scale > 0.0) {
        return Err(invalid("an object of this class needs a size"));
    }
    if !points.iter().chain(&[origin, x_axis, y_axis, z_axis]).all(finite) {
        return Err(invalid("a point of the object is not a number"));
    }
    Ok(())
}

const TEXT_HEIGHT: f64 = 3.5;
/// A reference to nothing.
const NONE: &str = "(0 @0/4)";

/// The layers of the annotations with their colour and weight.
type Look = (&'static str, i16, i16);
const LISTS: Look = ("AM_0", 7, 50);
const DETAILS: Look = ("AM_4", 3, 25);
const SYMBOLS: Look = ("AM_5", 3, 25);
const SECTIONS: Look = ("AM_10", 7, 50);
const PARTS: Look = ("AM_12", 7, 50);
const PART_MARKS: Look = ("AM_PAREF", 4, 25);

/// The columns of the bill of materials: name, caption, kind, width.
const COLUMNS: [(&str, &str, i32, i32); 6] = [
    ("ITEM", "Item", 1, 10),
    ("QTY", "Qty", 2, 10),
    ("NAME", "Name", 28, 60),
    ("DESCR", "Description", 29, 70),
    ("STANDARD", "Standard", 29, 50),
    ("MATERIAL", "Material", 29, 25),
];
/// The ones a parts list shows.
const SHOWN: [i32; 5] = [0, 1, 3, 4, 5];

/// The standards of the symbols: their names in the standard, DXF names and
/// classes.
const BOM: [&str; 3] = ["AcmBOMStd", "ACMBOMSTANDARDISO", "AcmBOMStdISO"];
const ID: [&str; 3] = ["AcmIdStd", "ACMIDSTANDARDISO", "AcmIdStdISO"];
const DATUM: [&str; 3] = ["AcmDatumStd", "ACMDATUMSTANDARDISO", "AcmDatumStdISO"];
const FRAME: [&str; 3] = ["AcmFCFStd", "ACMFCFSTANDARDISO", "AcmFCFStdISO"];
const WELD: [&str; 3] = ["AcmWeldingStd", "ACMWELDSTANDARDISO", "AcmWeldingStdISO"];
const NOTE: [&str; 3] = ["AmdtNoteStd", "ACMNOTESTANDARDISO", "AmdtNoteStdISO"];
const SECTION: [&str; 3] = ["AmdtSectionSymStd", "ACMSECTIONSTANDARDISO", "AmdtSectionSymStdISO"];
const DETAIL: [&str; 3] = ["AmdtDetailSymStd", "ACMDETAILSTANDARDISO", "AmdtDetailSymStdISO"];

const SECTION_RULE: &str = "\"=<SECTION_LABEL_FIRST>-<SECTION_LABEL_LAST>\"";
const DETAIL_RULE: &str = "\"=<DETAIL_LABEL> (<DETAIL_ABSSCALE>)\"";

struct Build<'a> {
    document: &'a mut CadDocument,
    /// Drawing units to the millimetre.
    unit: f64,
    owner: Handle,
    /// The dictionary of everything but the project.
    root: Handle,
    handles: Vec<Handle>,
    objects: Vec<NewObject>,
    entities: Vec<(&'static str, EntityCommon, AecRecord)>,
    /// Records of the drawing with changes.
    edits: Vec<(Handle, AecRecord)>,
    standard: Option<Handle>,
    /// The data dictionary and the entry of the drawing itself.
    data: Option<(Handle, Handle)>,
    /// The bill of materials and the last item number in it.
    bom: Option<(Handle, i32)>,
}

impl<'a> Build<'a> {
    fn new(document: &'a mut CadDocument, unit: f64, owner: Handle) -> Result<Self, DxfError> {
        let root = ensure_named_dictionary(document, "AcmDictionary")?;
        let (handles, objects, entities, edits) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        Ok(Self {
            document,
            unit,
            owner,
            root,
            handles,
            objects,
            entities,
            edits,
            standard: None,
            data: None,
            bom: None,
        })
    }

    fn add(mut self, new: &[NewMechanicalObject]) -> Result<Vec<Handle>, DxfError> {
        let added = new.iter().map(|new| self.one(new)).collect::<Result<Vec<_>, _>>()?;
        add_native_objects_as(self.document, &self.handles, &self.objects)?;
        add_native_entities(self.document, self.entities)?;
        set_native_records(self.document, &self.edits)?;
        Ok(added)
    }

    // --- records -----------------------------------------------------------

    fn record(&self, cpp: &str, text: &str) -> Result<AecRecord, DxfError> {
        let numbers = [("$dwg_version", i32::from(self.document.version.version_code())), ("$project_build", BUILD)];
        from_text_with(cpp, text, 1.0, HashMap::from(numbers))
    }

    fn object(&mut self, dxf_name: &'static str, cpp: &str, owner: Handle, text: &str) -> Result<Handle, DxfError> {
        let handle = self.document.allocate_handle();
        self.object_as(handle, dxf_name, cpp, owner, text)
    }

    fn object_as(
        &mut self,
        handle: Handle,
        dxf_name: &'static str,
        cpp: &str,
        owner: Handle,
        text: &str,
    ) -> Result<Handle, DxfError> {
        let record = self.record(cpp, text)?;
        self.handles.push(handle);
        self.objects.push(NewObject { dxf_name, owner, record });
        Ok(handle)
    }

    /// `reactor` is the object that lists the entity.
    fn entity(
        &mut self,
        handle: Handle,
        class: (&'static str, &str),
        look: Look,
        reactor: Option<Handle>,
        text: &str,
    ) -> Result<Handle, DxfError> {
        let record = self.record(class.1, text)?;
        let (layer, layer_handle) = self.layer(look)?;
        let mut common = EntityCommon::new();
        common.handle = handle;
        common.owner_handle = self.owner;
        common.layer = layer;
        common.layer_handle = Some(layer_handle);
        common.reactors.extend(reactor);
        self.entities.push((class.0, common, record));
        Ok(handle)
    }

    fn layer(&mut self, (name, color, line_weight): Look) -> Result<(String, Handle), DxfError> {
        ensure_layer_as(self.document, name, Some((color, line_weight)))
    }

    /// A record of the drawing with the changes so far.
    fn read(&self, handle: Handle) -> Result<AecRecord, DxfError> {
        let object = self.handles.iter().position(|known| *known == handle).map(|at| &self.objects[at].record);
        let entity = || self.entities.iter().find(|(_, common, _)| common.handle == handle).map(|(_, _, record)| record);
        let edited = || self.edits.iter().find(|(known, _)| *known == handle).map(|(_, record)| record);
        match object.or_else(entity).or_else(edited) {
            Some(record) => Ok(record.clone()),
            None => self.document.native_record(handle),
        }
    }

    fn edit(&mut self, handle: Handle, change: impl FnOnce(&mut AecRecord) -> Option<()>) -> Result<(), DxfError> {
        let mut record = self.read(handle)?;
        change(&mut record).ok_or_else(|| invalid("a record of the drawing cannot be extended"))?;
        if let Some(at) = self.handles.iter().position(|known| *known == handle) {
            self.objects[at].record = record;
        } else {
            self.edits.retain(|(known, _)| *known != handle);
            self.edits.push((handle, record));
        }
        Ok(())
    }

    /// The dictionary `name` of the Mechanical dictionary.
    fn dictionary(&mut self, name: &str) -> Handle {
        if let Some(known) = dictionary(self.document, self.root).and_then(|root| entry(root, name)) {
            return known;
        }
        let handle = add_dictionary(self.document, self.root, false);
        list(self.document, self.root, name, handle);
        handle
    }

    // --- project -----------------------------------------------------------

    /// The definition of the drawing in its project.
    fn project(&mut self) -> Result<Handle, DxfError> {
        let root = self.document.header.named_objects_dict_handle;
        let known = |document: &CadDocument, name: &str| entry(dictionary(document, root)?, name);
        if let Some(project) = known(self.document, "AUTOCAD_ASSEMBLIES_PROJECT") {
            let to = |from: Handle, name: &str| self.read(from).ok()?.object(name)?.reference("id");
            return Ok(to(project, "definitions").and_then(|manager| to(manager, "main")).unwrap_or(Handle::NULL));
        }
        let scope = known(self.document, "ACME_SCOPE_NAME");
        let scope_handle = scope.unwrap_or_else(|| self.document.allocate_handle());
        if scope.is_none() {
            let data = AcMeScope { release: [17, 0, 0], class_version: 65, kind: 2, ..AcMeScope::default() };
            let object = ClassObject {
                handle: scope_handle,
                owner: root,
                reactors: vec![root],
                data: ClassObjectData::AcMeScope(data),
                ..ClassObject::default()
            };
            self.document.classes.ensure_default("ACMESCOPE");
            self.document.objects.insert(scope_handle, ObjectType::ClassObject(object));
            list(self.document, root, "ACME_SCOPE_NAME", scope_handle);
        }
        let name = self.document.source_path.as_deref().map(std::path::Path::new).and_then(|path| path.file_stem());
        let name = quoted(&name.map_or_else(|| "DRAWING".into(), |name| name.to_string_lossy().to_uppercase()));
        let block = self.block()?;
        let [manager, contexts, modeler, definition, graphic] = [(); 5].map(|()| self.document.allocate_handle());
        let head = format!("(0 @{}/4) 1", scope_handle.value());
        let [m, c, o, d, g] = [manager, contexts, modeler, definition, graphic].map(|handle| handle.value());
        let random = || std::collections::hash_map::RandomState::new().build_hasher().finish().to_le_bytes();
        let id: String = random().into_iter().chain(random()).map(|byte| format!(" {byte}")).collect();
        let empty = "(0 (0 0 0))";
        let members = [
            (manager, "ACAMCOMPDEFMGR", "AcAmCompDefMgr", format!("(0 @{d}/4) {empty} {empty} {empty} 0{id}")),
            (
                contexts,
                "AMCONTEXTMGR",
                "AcAmContextMgr",
                format!("(0 (1 2 0 (0 @{o}/4))) (0 @{o}/4) (0 @{o}/4) (0 @{o}/4) (0 @{o}/4) {NONE}"),
            ),
            (modeler, "ACAMCONTEXTMODELER", "AcAmContextModeler", format!("(0 @{c}/4) (0 @{d}/4)")),
            (definition, "ACAMCOMPDEF", "AcAmCompDef", format!("(1 {name}) 5 0 (0 @{g}/4) {empty} (0) {NONE}")),
            (graphic, "ACAMGRCOMPDEF", "AcAmGrCompDef", format!("@{block}/5 (0 @{d}/4) (0 @{block}/4)")),
        ];
        for (handle, dxf_name, cpp, text) in members {
            self.object_as(handle, dxf_name, cpp, Handle::NULL, &format!("{head} {text}"))?;
        }
        let Some(ObjectType::ClassObject(ClassObject { data: ClassObjectData::AcMeScope(scope), .. })) =
            self.document.objects.get_mut(&scope_handle)
        else {
            return Err(invalid("the scope of the project cannot be extended"));
        };
        scope.objects.extend([manager, contexts, modeler, definition, graphic]);
        scope.capacity = scope.capacity.max(scope.objects.len() as i32);
        let text = format!("14 0 0 {BUILD} (0 @{m}/4) {NONE} (0 @{c}/4) {NONE} {NONE} {NONE} {NONE} {NONE}");
        let project = self.object("ACAMPROJECT", "AcAmProject", root, &text)?;
        list(self.document, root, "AUTOCAD_ASSEMBLIES_PROJECT", project);
        Ok(definition)
    }

    /// The empty block that stands for the drawing in its project.
    fn block(&mut self) -> Result<u64, DxfError> {
        let free = (1..).map(|number| format!("*U{number}")).find(|name| self.document.block_records.get(name).is_none());
        let mut record = BlockRecord::new(free.unwrap_or_default());
        record.handle = self.document.allocate_handle();
        record.block_entity_handle = self.document.allocate_handle();
        record.block_end_handle = self.document.allocate_handle();
        record.flags.anonymous = true;
        let handle = record.handle;
        self.document.block_records.add(record)?;
        Ok(handle.value())
    }

    // --- standard ----------------------------------------------------------

    /// The standard that symbols of the drawing follow, else `ISO`, else the
    /// first one listed.
    fn standard(&mut self) -> Result<Handle, DxfError> {
        if let Some(standard) = self.standard {
            return Ok(standard);
        }
        let used = self.document.entities().find_map(|entity| {
            let EntityType::Extended(entity) = entity else { return None };
            let (_, data) = entity.data.toolset_record().filter(|(toolset, _)| *toolset == Toolset::Mechanical)?;
            data.native_record().ok()?.reference("standard")
        });
        let standards = self.dictionary("AcmStdDictionary");
        let listed = dictionary(self.document, standards);
        let listed = listed.and_then(|all| entry(all, "ISO").or_else(|| Some(all.entries.first()?.1)));
        let known = used.into_iter().chain(listed).find(|handle| self.document.objects.contains_key(handle));
        let standard = match known {
            Some(standard) => standard,
            None => {
                let style = self.text_style();
                let text = format!(
                    "194 {TEXT_HEIGHT} {BY_LAYER} (\"ISO\" 1) 1 (\"\" 1) {BY_LAYER} {BY_LAYER} {TEXT_HEIGHT} {style} 1 0 17 \
                     0 0 2 @0 1 @0 @0 -1 @0 -1"
                );
                let standard = self.object("ACMSTANDARDISO", "AcmStandardISO", standards, &text)?;
                list(self.document, standards, "ISO", standard);
                self.standard = Some(standard);
                for class in [BOM, ID, DATUM, FRAME, WELD, NOTE, SECTION, DETAIL] {
                    self.symbol_standard(class)?;
                }
                standard
            }
        };
        self.standard = Some(standard);
        Ok(standard)
    }

    /// The standard of one kind of symbol.
    fn symbol_standard(&mut self, [name, dxf_name, cpp]: [&'static str; 3]) -> Result<Handle, DxfError> {
        let standard = self.standard()?;
        let named = |element: &AecRecord| element.object("name").and_then(|known| known.text("text")) == Some(name);
        let record = self.read(standard)?;
        let element = record.objects("element").find(|element| named(element));
        if let Some(known) = element.and_then(|element| element.references("object").first().copied()) {
            return Ok(known);
        }
        let text = self.standard_text(name)?;
        let handle = self.object(dxf_name, cpp, standard, &text)?;
        let text = format!("({} 2) 1 @{}/3", quoted(name), handle.value());
        let new = AecValue::Object(Box::new(self.record("AcmStandardElement", &text)?));
        self.edit(standard, |standard| {
            let known = standard.fields.iter_mut().find(|field| field.value.as_object().is_some_and(named));
            match known {
                Some(field) => field.value = new,
                None => append(standard, "elements", vec![field("element", new)])?,
            }
            Some(())
        })?;
        Ok(handle)
    }

    fn standard_text(&mut self, name: &str) -> Result<String, DxfError> {
        let all = |count: usize| " 1".repeat(count);
        let head = |size: f64, flags: &str| format!("194 {size} {size} {BY_LAYER} {BY_LAYER} 17 {flags}");
        let symbol = head(TEXT_HEIGHT, "1 1 1 1 1");
        let style = self.text_style();
        let line = self.line_type("Continuous");
        Ok(match name {
            "AcmBOMStd" => format!("{symbol} {}", bom_standard(&style, &line)),
            "AcmIdStd" => format!("{symbol} 0 0 -1 0 @0"),
            "AcmDatumStd" => format!("{symbol} 1 {} 3 0 0 3 {BY_LAYER} {line} {line}", std::f64::consts::FRAC_PI_4),
            "AcmFCFStd" => {
                format!("{symbol} {} 14{} 3 1 1 1 0 0 1 0 1 1 2 {TEXT_HEIGHT} 1 33 0", self.symbol_style()?, all(14))
            }
            "AcmWeldingStd" => format!("{symbol} 1 1 {line} 0.3 0.3 1 34{} 0", all(34)),
            "AmdtNoteStd" => {
                let kinds: String = [11, 10, 2, 3, 1, 30, 21].map(|kind| format!("(1 {kind} 0 0) ")).concat();
                format!("{symbol} 8 {kinds}(0 0 0) 0 92 0 1 9")
            }
            "AmdtSectionSymStd" => {
                let (head, center) = (head(5.0, "1 1 1 0 0"), self.line_type("CENTER"));
                format!("{head} 2 1 1 0 {center} {style} {SECTION_RULE} 10 0 -1 {BY_LAYER} 0 10 5 1 -1")
            }
            _ => format!("{} 0 0 0 1 {line} {style} {DETAIL_RULE} 0 1", head(5.0, "1 1 1 0 1")),
        })
    }

    fn text_style(&self) -> String {
        let style = self.document.text_styles.get("Standard").or_else(|| self.document.text_styles.iter().next());
        format!("@{}", style.map_or(0, |style| style.handle.value()))
    }

    /// The text style of the tolerance symbols.
    fn symbol_style(&mut self) -> Result<String, DxfError> {
        const NAME: &str = "GDT";
        if self.document.text_styles.get(NAME).is_none() {
            let mut style = TextStyle::new(NAME);
            style.font_file = "gdt.shx".into();
            style.handle = self.document.allocate_handle();
            self.document.text_styles.add(style)?;
        }
        Ok(format!("@{}", self.document.text_styles.get(NAME).map_or(0, |style| style.handle.value())))
    }

    fn line_type(&self, name: &str) -> String {
        let types = &self.document.line_types;
        format!("@{}", types.get(name).or_else(|| types.get("Continuous")).map_or(0, |known| known.handle.value()))
    }

    // --- bill of materials ---------------------------------------------------

    /// The data dictionary and the entry of the drawing in it.
    fn data(&mut self) -> Result<(Handle, Handle), DxfError> {
        if let Some(data) = self.data {
            return Ok(data);
        }
        let space = self.document.header.model_space_block_handle;
        let known = dictionary(self.document, self.root).and_then(|root| entry(root, "AcmBOMDATA"));
        let data = match known {
            Some(data) => data,
            None => {
                let text = "0 1 0 123456789 194 1 (0 (0 0 0)) 0";
                let data = self.object("ACMDATADICTIONARY", "AcmDataDictionary", self.root, text)?;
                list(self.document, self.root, "AcmBOMDATA", data);
                data
            }
        };
        let stands_for_space = |entry: &Handle| {
            self.read(*entry).is_ok_and(|entry| {
                entry.class_name == "AcmDataEntryBlock" && entry.references("reference").contains(&space)
            })
        };
        let drawing = self.read(data)?.references("item").into_iter().find(stands_for_space);
        let drawing = match drawing {
            Some(drawing) => drawing,
            None => {
                let definition = self.project()?;
                let name = self.read(definition).ok().and_then(|known| Some(known.object("name")?.text("text")?.to_string()));
                let name = quoted(name.as_deref().unwrap_or("DRAWING"));
                let text = |number: i32| {
                    format!(
                        "123456789 194 {number} 0 1 0,0,0 @{}/4 0 0 0 -1 0 0 @0/4 0 0 0 194 1 (0 @{}/4) ({name} 1) 0",
                        space.value(),
                        definition.value()
                    )
                };
                self.data_entry(data, "ACMDATAENTRYBLOCK", "AcmDataEntryBlock", text)?
            }
        };
        self.data = Some((data, drawing));
        Ok((data, drawing))
    }

    /// Adds an entry to the data dictionary, described by its number.
    fn data_entry(
        &mut self,
        data: Handle,
        dxf_name: &'static str,
        cpp: &str,
        text: impl FnOnce(i32) -> String,
    ) -> Result<Handle, DxfError> {
        let number = self.read(data)?.integer("next_number").unwrap_or(1).max(1);
        let entry = self.object(dxf_name, cpp, data, &text(number))?;
        self.edit(data, |data| {
            list_in(data, entry)?;
            data.set("next_number", AecValue::Long(number + 1)).then_some(())
        })?;
        Ok(entry)
    }

    /// The bill of materials `MAIN` and the last item number in it.
    fn bom(&mut self) -> Result<(Handle, i32), DxfError> {
        if let Some(bom) = self.bom {
            return Ok(bom);
        }
        let boms = self.dictionary("AcmBOM");
        let mut known = Vec::new();
        for (_, handle) in dictionary(self.document, boms).into_iter().flat_map(|boms| &boms.entries) {
            known.push((*handle, self.read(*handle)?));
        }
        let main = |bom: &AecRecord| {
            bom.objects("name").any(|name| name.text("text").is_some_and(|name| name.eq_ignore_ascii_case("MAIN")))
        };
        let bom = match known.iter().find(|(_, bom)| main(bom)) {
            Some((bom, record)) => {
                let mut last = 0;
                for row in record.references("item") {
                    last = last.max(item_number(&self.read(row)?).unwrap_or(0));
                }
                (*bom, last)
            }
            None => {
                let (_, drawing) = self.data()?;
                let text = format!(
                    "0 1 0 194 (\"MAIN\" 1) 1 0 @{} @0/4 0 1 (\"-\" 1) 1 1 (\"1\" 1) 1 1 0",
                    drawing.value()
                );
                let bom = self.object("ACMBOM", "AcmBom", boms, &text)?;
                let listed = dictionary(self.document, boms);
                let free = (1..).map(|number| format!("*A{number}"));
                let free = free.into_iter().find(|name| listed.is_none_or(|listed| entry(listed, name).is_none()));
                list(self.document, boms, &free.unwrap_or_default(), bom);
                (bom, 0)
            }
        };
        self.bom = Some(bom);
        Ok(bom)
    }

    /// The row of the parts that `entry` describes, added when it has none.
    fn row(&mut self, entry: Handle) -> Result<Handle, DxfError> {
        let (bom, last) = self.bom()?;
        let record = self.read(entry)?;
        let rows = self.read(bom)?.references("item");
        if let Some(row) = record.references("row").into_iter().find(|row| rows.contains(row)) {
            return Ok(row);
        }
        let parts: Vec<_> = record.references("reference").into_iter().filter(|part| self.exists(*part)).collect();
        let listed: String =
            parts.iter().map(|part| format!(" (1 (1 2 0 (0 @{}/4)) 0 0)", part.value())).collect();
        let text = format!(
            "194 1000 (\"{}\" 1) 0 @{} 1 0 {}{listed} 0 0 0 0 0 0 {NONE} 0 @0/4",
            last + 1,
            entry.value(),
            parts.len()
        );
        let row = self.object("ACMBOMROW", "AcmBomRow", bom, &text)?;
        self.edit(bom, |bom| list_in(bom, row))?;
        self.edit(entry, |entry| append(entry, "rows", vec![reference("row", row)]))?;
        self.bom = Some((bom, last + 1));
        Ok(row)
    }

    fn exists(&self, entity: Handle) -> bool {
        self.document.get_entity(entity).is_some() || self.entities.iter().any(|(_, common, _)| common.handle == entity)
    }

    // --- annotations ---------------------------------------------------------

    /// The fields every annotation starts with. The leader is given as text.
    fn head(
        &mut self,
        new: &NewMechanicalObject,
        insertion: Vector3,
        standard: [&'static str; 3],
        leader: &str,
    ) -> Result<String, DxfError> {
        let symbol = self.symbol_standard(standard)?;
        let ArchPlace { x_axis, y_axis, z_axis, .. } = new.place;
        Ok(format!(
            "194 {} {} {} {} {} @{} @{} 0 {leader} -1 0 -3",
            at(insertion),
            at(x_axis),
            at(y_axis),
            at(z_axis),
            new.scale * self.unit,
            self.standard()?.value(),
            symbol.value()
        ))
    }

    fn one(&mut self, new: &NewMechanicalObject) -> Result<Handle, DxfError> {
        let ArchPlace { origin, x_axis, y_axis, .. } = new.place;
        let scale = new.scale * self.unit;
        let handle = self.document.allocate_handle();
        // Where the annotation stands and where its arrow is.
        let ends = |leader: &[Vector3]| {
            let stand = leader.last().copied().unwrap_or(origin);
            (stand, leader.first().copied().unwrap_or(stand))
        };
        match &new.object {
            MechanicalObject::PartReference { attributes } => {
                let (data, _) = self.data()?;
                let part = handle.value();
                let values: String = attributes
                    .iter()
                    .map(|(name, value)| format!(" (({} 1) ({} 1) (\"\" 1))", quoted(name), quoted(value)))
                    .collect();
                let text = |number: i32| {
                    format!(
                        "123456789 194 {number} {}{values} 1 0,0,0 @{part}/4 0 1 @{part}/4 1 1 -1 0 0 @0/4 0 0 0 194 {NONE}",
                        attributes.len()
                    )
                };
                let entry = self.data_entry(data, "ACMDATAENTRYPART", "AcmDataEntryPart", text)?;
                let (_, marks) = self.layer(PART_MARKS)?;
                let text = format!("{} @{} 1 @{}", self.head(new, origin, BOM, "0")?, entry.value(), marks.value());
                self.entity(handle, ("ACMPARTREF", "AcmPartRef"), PARTS, Some(entry), &text)
            }
            MechanicalObject::Balloon { part, leader } => {
                let part_record = self.read(*part)?;
                let entry = PartReference::of(&part_record).and_then(|part| part.data_entry);
                let row = self.row(entry.ok_or_else(|| invalid("a balloon needs a part reference"))?)?;
                let (stand, arrow) = ends(leader);
                let standard = self.symbol_standard(BOM)?;
                let radius = super::BalloonStyle::of(&self.read(standard)?).map_or(0.0, |style| style.radius());
                let lines = leader_text(leader, 31, Vector3::ZERO, radius, true, "");
                let head = self.head(new, arrow, BOM, &lines)?;
                let text = format!("{head} {} 0 0 1 @{}/4 @0 0 0 0 0,0,0 0 {NONE}", at(stand), row.value());
                self.edit(row, |row| {
                    for field in &mut row.fields {
                        let AecValue::Object(listed) = &mut field.value else { continue };
                        let path = listed.object("path").into_iter().flat_map(|path| &path.fields);
                        if path.filter_map(|step| step.value.as_object()).any(|step| step.reference("id") == Some(*part)) {
                            append(listed, "balloons", vec![reference("balloon", handle)])?;
                        }
                    }
                    append(row, "balloons_2", vec![reference("balloon_2", handle)])
                })?;
                self.entity(handle, ("ACMBALLOON", "AcmBalloon"), SYMBOLS, Some(row), &text)
            }
            MechanicalObject::PartsList => self.parts_list(handle, new),
            MechanicalObject::Datum { letter, leader } => {
                let (stand, arrow) = ends(leader);
                let lines = leader_text(leader, 24, Vector3::ZERO, 0.0, true, " 0,0,0 0,0,0");
                let head = self.head(new, arrow, ID, &lines)?;
                let text = format!("{head} ({} 4 {} \"\" \"\") (0) 0 0", at(stand), quoted(letter));
                self.entity(handle, ("ACMDATUMID", "AcmDatumId"), SYMBOLS, None, &text)
            }
            MechanicalObject::Note { text, leader } => {
                let (stand, arrow) = ends(leader);
                let half = TEXT_HEIGHT / 2.0;
                let head = self.head(new, arrow, NOTE, &leader_text(leader, 31, x_axis * half, 0.0, false, ""))?;
                let corner = stand + x_axis * (TEXT_HEIGHT * scale) + y_axis * (half * scale);
                let lines = text.split("\\P").flat_map(str::lines).count().max(1);
                let text = format!(
                    "{head} 1 ({} ((0 0 @0/4 0 1 0 256 1 @0 1 1 @0 1 1 @0 0 0 0 0 0 0 0 29) {} {} {} 0 0 {TEXT_HEIGHT} 1 5 {} 0 \
                     {} {} 1 1 0 0) 3 0 0 1 0 @0/4 {NONE} 0 0 {NONE}) 0",
                    at(stand),
                    at(corner),
                    at(new.place.z_axis),
                    at(x_axis),
                    TEXT_HEIGHT * (5 * lines - 2) as f64 / 3.0,
                    quoted(text),
                    self.text_style()
                );
                self.entity(handle, ("AMDTNOTE", "AmdtNote"), SYMBOLS, None, &text)
            }
            MechanicalObject::ToleranceFrame { symbol, tolerance, datums, leader } => {
                let (stand, arrow) = ends(leader);
                let lines = leader_text(leader, 31, x_axis * TEXT_HEIGHT, 0.0, true, " 0");
                let gap = if leader.len() < 2 { 0.0 } else { TEXT_HEIGHT * scale };
                let [first, second, third] = [0, 1, 2].map(|at| quoted(&datums[at]));
                let text = format!(
                    "{} 1 ({} 0 {} 0 \"\" \"\" {first} \"\" {second} \"\" {third} \"\" \"\" \"\" 0 \"\" \"\" \"\" \"\" {}) (0) 0",
                    self.head(new, arrow, FRAME, &lines)?,
                    at(stand + x_axis * gap),
                    *symbol as i32,
                    quoted(tolerance)
                );
                self.entity(handle, ("ACMFCFRAME", "AcmFCF"), SYMBOLS, None, &text)
            }
            MechanicalObject::Weld { text, leader } => {
                let (stand, arrow) = ends(leader);
                let head = self.head(new, arrow, WELD, &leader_text(leader, 31, Vector3::ZERO, 0.0, true, ""))?;
                let blank = " \"\"".repeat(10);
                let side = format!("(6 0 0 \"\" {}{blank} 0 0 0 1)", quoted(text));
                let text = format!("{head} 0 2 1 (1 {} 45 0 0 0 0 0 0 1 {side} 0)", at(stand));
                self.entity(handle, ("ACMWELDSYM", "AcmWelding"), SYMBOLS, None, &text)
            }
            MechanicalObject::SectionLine { path, letter } => {
                let label = self.document.allocate_handle();
                let head = self.head(new, path[0], SECTION, "0")?;
                let (names, side) = section_names(path, new.place.z_axis);
                let each = |value: &str| format!("{} {}", path.len(), format!("{value} ").repeat(path.len()));
                let points: String = path.iter().map(|point| format!("{} ", at(*point))).collect();
                let names: String = names.iter().map(|name| format!("{} ", at(*name))).collect();
                let ends: String =
                    (0..path.len()).map(|at| if at == 0 || at + 1 == path.len() { "1 " } else { "0 " }).collect();
                let count = path.len();
                let text = format!(
                    "{head} 2 {} {} {SECTION_RULE} (0 @{}/4) @0/4 @0/4 1 1 0 {count} {points}{}{}{count} {names}{}{}10 5 0 \
                     {count} {ends}",
                    at(path[0]),
                    at(side * (4.0 * TEXT_HEIGHT * scale)),
                    label.value(),
                    each("1"),
                    each(&quoted(letter)),
                    each("0,0,0"),
                    each("0")
                );
                self.entity(handle, ("AMDTSECTIONSYM", "AmdtSectionSym"), SECTIONS, None, &text)?;
                let head = self.head(new, origin, SECTION, "0")?;
                let text = format!("{head} 194 0,0,0 {} (0 @{}/4)", at(origin), handle.value());
                self.entity(label, ("AMDTSECTIONSYMLABEL", "AmdtSectionSymLabel"), SECTIONS, None, &text)?;
                Ok(handle)
            }
            MechanicalObject::Detail { radius, letter } => {
                let label = self.document.allocate_handle();
                let up = y_axis * *radius;
                let text = format!(
                    "{} {} {radius} {} 5 0.2 0.2 {DETAIL_RULE} {} 0 0 0 @{}/4 @0/4 @0/4 0 \"\" @0/4 0 2 0 0",
                    self.head(new, origin, DETAIL, "0")?,
                    at(origin),
                    at(up),
                    quoted(letter),
                    label.value()
                );
                self.entity(handle, ("AMDTDETAILSYM", "AmdtDetailSym"), DETAILS, None, &text)?;
                let below = origin - up - y_axis * (4.0 * TEXT_HEIGHT * scale);
                let head = self.head(new, below, DETAIL, "0")?;
                let text = format!("{head} 194 {} {} @{}/4 1", at(up), at(below), handle.value());
                self.entity(label, ("AMDTDETAILSYMLABEL", "AmdtDetailSymLabel"), DETAILS, None, &text)?;
                Ok(handle)
            }
        }
    }

    fn parts_list(&mut self, handle: Handle, new: &NewMechanicalObject) -> Result<Handle, DxfError> {
        let (data, _) = self.data()?;
        for entry in self.read(data)?.references("item") {
            let record = self.read(entry)?;
            let parts = record.references("reference");
            if record.class_name == "AcmDataEntryPart" && parts.iter().any(|part| self.exists(*part)) {
                self.row(entry)?;
            }
        }
        let (bom, _) = self.bom()?;
        let mut rows = Vec::new();
        for row in self.read(bom)?.references("item") {
            rows.push((item_number(&self.read(row)?).unwrap_or(i32::MAX), row));
        }
        rows.sort_by_key(|(number, _)| *number);
        let standard = self.symbol_standard(BOM)?;
        let (columns, line) = list_layout(&self.read(standard)?);
        let widths: String = columns.iter().map(|(column, width)| format!(" {column} {width}")).collect();
        let listed: String = rows.iter().map(|(_, row)| format!(" @{}", row.value())).collect();
        let text = format!(
            "{} (1 0,0,0 2 1 {} {} 0 (\"Parts List\" 1) 1 2 2 @{} \"\" 1 (\"\" 1) 0 2 {}{listed} 1 {}{widths} 0 @0 1 1 0 0 1 \
             (0) {NONE} 0 0 0 20 2 159 0 @0/4 0)",
            self.head(new, new.place.origin, BOM, "0")?,
            columns.iter().map(|(_, width)| width).sum::<f64>(),
            line * (rows.len() + 1) as f64,
            bom.value(),
            rows.len(),
            columns.len()
        );
        self.edit(bom, |bom| append(bom, "part_lists", vec![reference("part_list", handle)]))?;
        self.entity(handle, ("ACMPARTLIST", "AcmPartList"), LISTS, Some(bom), &text)
    }
}

/// The release number of a project added here.
const BUILD: i32 = 78;
/// A stored colour.
const BY_LAYER: &str = "#C0000000";

fn at(v: Vector3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}

fn field(name: &str, value: AecValue) -> AecField {
    AecField { name: name.into(), value }
}

/// A reference that lists an object without owning it.
fn reference(name: &str, handle: Handle) -> AecField {
    field(name, AecValue::Reference(handle, 4))
}

/// Adds `item`, the fields of one more repetition, after the ones that the
/// field `count` counts.
fn append(record: &mut AecRecord, count: &str, item: Vec<AecField>) -> Option<()> {
    let at = record.fields.iter().position(|field| field.name == count)?;
    let known = match &mut record.fields[at].value {
        AecValue::Long(count) => std::mem::replace(count, count.checked_add(1)?),
        AecValue::Short(count) => i32::from(std::mem::replace(count, count.checked_add(1)?)),
        _ => return None,
    };
    let end = at + 1 + usize::try_from(known).ok()? * item.len();
    (end <= record.fields.len()).then(|| drop(record.fields.splice(end..end, item)))
}

/// Lists `item` in a dictionary with more data, under the first free name.
/// The names are in the order of their letters.
fn list_in(record: &mut AecRecord, item: Handle) -> Option<()> {
    let count = record.fields.iter().position(|field| field.name == "entries")?;
    let names: Vec<_> = super::texts(record, "name");
    let name = (1..).map(|number| format!("*A{number}")).find(|name| !names.contains(name))?;
    let before = names.iter().take_while(|known| **known < name).count();
    let AecValue::Long(entries) = &mut record.fields[count].value else { return None };
    *entries = entries.checked_add(1)?;
    // Two more numbers stand between the count and the first entry.
    let place = count + 3 + 2 * before;
    let new = [field("name", AecValue::Text(name)), field("item", AecValue::Reference(item, 2))];
    (place <= record.fields.len()).then(|| drop(record.fields.splice(place..place, new)))
}

fn item_number(row: &AecRecord) -> Option<i32> {
    row.object("item")?.text("text")?.trim().parse().ok()
}

/// A leader from its arrow to the annotation, as text. `landing` and `gap`
/// are lengths on paper.
fn leader_text(points: &[Vector3], arrow: i32, landing: Vector3, gap: f64, last: bool, more: &str) -> String {
    if points.len() < 2 {
        return "0".into();
    }
    let node = |inner: String, point: &Vector3| match inner.as_str() {
        "" => format!("({} 0 0 -1)", at(*point)),
        inner => format!("({} 1 0 -1 {inner})", at(*point)),
    };
    let nodes = points.iter().fold(String::new(), node);
    format!("1 ({arrow} @0/4 #C8000000 {} {gap} {nodes} {} -1{more})", at(landing), u8::from(last))
}

/// How far the names of a section line stand from its points on paper, and
/// the direction it is seen in.
fn section_names(path: &[Vector3], normal: Vector3) -> (Vec<Vector3>, Vector3) {
    let along: Vec<_> = path.windows(2).map(|ends| (ends[1] - ends[0]).normalize()).collect();
    let left = |direction: Vector3| normal.cross(&direction);
    let last = along.len() - 1;
    let name = |at: usize| {
        if at == 0 {
            return left(along[0]) * 15.0 + along[0] * 5.0;
        }
        if at > last {
            return left(along[last]) * 15.0 - along[last] * 5.0;
        }
        let out = along[at - 1] - along[at];
        if out.length() < 1e-9 {
            return left(along[at]) * -5.0;
        }
        // Outside of the corner.
        out.normalize() * 5.0
    };
    ((0..path.len()).map(name).collect(), left(along[0]))
}

/// The columns a parts list shows, with their widths, and the height of a row.
fn list_layout(standard: &AecRecord) -> (Vec<(i32, f64)>, f64) {
    let known = || {
        let list = standard.object("part_list")?;
        let numbers = list.all("column").filter_map(|value| match value {
            AecValue::Long(number) => Some(*number),
            _ => None,
        });
        let width = |number: i32| {
            standard.objects("column").find(|column| column.integer("index") == Some(number))?.real("width")
        };
        let columns: Vec<_> = numbers.filter_map(|number| Some((number, width(number)?))).collect();
        let margins: Vec<_> = list.all("row_margin").filter_map(|value| match value {
            AecValue::Real(margin) => Some(*margin),
            _ => None,
        }).collect();
        let height = 1.25 * list.real("text_height")? + margins.get(1)? + margins.get(3)?;
        (!columns.is_empty()).then_some((columns, height))
    };
    known().unwrap_or_else(|| {
        let columns = SHOWN.map(|number| (number, f64::from(COLUMNS[number as usize].3)));
        (columns.to_vec(), 1.25 * TEXT_HEIGHT + 1.8)
    })
}

/// The values of a BOM standard after the ones every symbol standard has.
fn bom_standard(style: &str, line: &str) -> String {
    let columns: String = COLUMNS
        .iter()
        .enumerate()
        .map(|(index, (name, caption, kind, width))| {
            let counted = if *kind < 3 { ("1 1 1 1", "0 1") } else { ("1 0 1 0", "0 0") };
            format!(
                "(({} 1) ({} 1) {kind} {} {index} {} {width} (\"\" 1) 1 0 (\"\" 1) 0 1 (\"\" 1)) ",
                quoted(name),
                quoted(caption),
                counted.0,
                counted.1
            )
        })
        .collect();
    let item = |size: i32| format!("(1 0 {size} {size} (\"=<ITEM>\" 1))");
    let (large, small) = (item(30), item(20));
    let shown = SHOWN.map(|column| format!("{column} ")).concat();
    let count = COLUMNS.len();
    format!(
        "{count} {columns}{count} \
         (17 2 {TEXT_HEIGHT} {BY_LAYER} 0 {large} {large} {small} {small} (2 0 1 30 30 (\"=<ITEM>\" 1) (\"=<QTY>\" 1)) {large} \
         (0 -1 -1 (\"=<ITEM>\" 1)) ((\"\" 1) 0 30 30) 1 17 4 {BY_LAYER} 0 1 1 1 1 {line} -1) \
         4 3 3 2 2 1 1 \"\" 16 10 8 \"\" 16 1 0 \"\" 10 1 0 \"\" 8 0 0 1 10 10 10 10 \
         (2 1 -1 -1 1 {BY_LAYER} {BY_LAYER} 0.9 0.9 0.9 0.9 0.9 0.9 0.9 0.9 0.9 0.9 {TEXT_HEIGHT} 0 (\"\" 1) 2 2 {} {shown}\
         \"\" 1 1 0 @0 1 {TEXT_HEIGHT} {style} {style} {BY_LAYER} {BY_LAYER} {BY_LAYER} 0 0 0 0 20 2 1 1 1 1 1 1 1 \
         {line} -1 {line} -1 {line} -1 0) \
         (\"1\" 1) 1 (\"\" 1) 1 (\"ea\tea\tEach\n\" 1) 0 (\"-\" 1) 1 4 3 4 2 5",
        SHOWN.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::mechanical::{Balloon, BomRow, PartsList};
    use crate::{DwgReader, DwgWriter};

    #[test]
    fn every_new_object_reads_back_with_what_it_refers_to() {
        let mut document = CadDocument::new();
        document.version = DxfVersion::AC1032;
        let (x_axis, y_axis, z_axis) = (Vector3::UNIT_X, Vector3::UNIT_Y, Vector3::UNIT_Z);
        let place = ArchPlace { origin: Vector3::ZERO, x_axis, y_axis, z_axis };
        let new = |object| NewMechanicalObject { object, place, scale: 1.0 };
        let add = |document: &mut CadDocument, new: &[_]| add_mechanical_objects(document, 1000.0, None, new);
        let part = || new(MechanicalObject::PartReference { attributes: vec![("DESCR".into(), r#"A "1" \ b"#.into())] });
        let parts = add(&mut document, &[part(), part()]).unwrap();
        let leader = vec![Vector3::ZERO, Vector3::new(10.0, 20.0, 0.0), Vector3::new(30.0, 20.0, 0.0)];

        let balloon = |part| new(MechanicalObject::Balloon { part, leader: leader.clone() });
        let (before, no_part) = (document.clone(), document.header.model_space_block_handle);
        add(&mut document, &[balloon(parts[1]), balloon(no_part)]).unwrap_err();
        assert!(document == before);

        let added = add(
            &mut document,
            &[
                balloon(parts[1]),
                new(MechanicalObject::PartsList),
                new(MechanicalObject::Datum { letter: "A".into(), leader: leader.clone() }),
                new(MechanicalObject::Note { text: "One\\PTwo".into(), leader: leader.clone() }),
                new(MechanicalObject::ToleranceFrame {
                    symbol: ToleranceSymbol::Flatness,
                    tolerance: "0.05".into(),
                    datums: Default::default(),
                    leader: leader.clone(),
                }),
                new(MechanicalObject::Weld { text: "5".into(), leader: Vec::new() }),
                new(MechanicalObject::SectionLine { path: leader.clone(), letter: "B".into() }),
                new(MechanicalObject::Detail { radius: 20.0, letter: "C".into() }),
            ],
        )
        .unwrap();

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for handle in parts.iter().chain(&added) {
            assert_eq!(back.native_record(*handle).unwrap(), document.native_record(*handle).unwrap());
        }
        #[expect(clippy::iter_over_hash_type, reason = "each object is compared on its own")]
        for (handle, object) in &document.objects {
            if object.toolset_record().is_some() {
                assert_eq!(back.native_record(*handle).unwrap(), document.native_record(*handle).unwrap());
            } else if matches!(object, ObjectType::ClassObject(_)) {
                assert_eq!(back.objects.get(handle), Some(object));
            }
        }
        let record = |handle| back.native_record(handle).unwrap();
        let balloon = Balloon::of(&record(added[0])).unwrap();
        assert_eq!(balloon.position, leader[2]);
        let row = record(balloon.rows[0]);
        assert_eq!(row.references("balloon_2"), [added[0]]);
        let row = BomRow::of(&row).unwrap();
        assert_eq!(row.item, "1");
        let entry = record(row.data_entry.unwrap());
        assert_eq!((entry.references("reference"), entry.references("row")), (vec![parts[1]], balloon.rows));
        let list = PartsList::of(&record(added[1])).unwrap();
        assert_eq!((list.rows.len(), list.width, (list.height * 1e6).round()), (2, 165.0, 18_525_000.0));
    }
}
