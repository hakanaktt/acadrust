//! ByLayer, ByBlock, and layer-0 resolution.

use std::collections::HashMap;
use std::sync::Arc;

use crate::document::CadDocument;
use crate::entities::EntityCommon;
use crate::objects::{KnownXRecordKind, XRecordValue};
use crate::tables::LineType;
use crate::types::{Color, Handle, LineWeight, Transparency};

use super::scene::Style;
use super::visual_style::ResolvedVisualStyle;

/// What the caller and the page setup of the layout decide for every entity
/// of a compile, whatever insert or viewport it is drawn through.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DisplayRules {
    /// Width of the lineweight "Default"
    /// ([`CompileOptions::default_lineweight_mm`](super::CompileOptions::default_lineweight_mm)).
    pub default_lineweight_mm: f64,
    /// Lineweights are shown, whatever `LWDISPLAY` says: set by a plot
    /// preview from what the layout plots. `None` follows `LWDISPLAY`.
    pub lineweights: Option<bool>,
    /// The plot style table the layout is drawn through.
    pub plot_styles: Option<super::plot_style::PlotStyleTable>,
}

impl Default for DisplayRules {
    fn default() -> Self {
        Self {
            default_lineweight_mm: super::DEFAULT_LINEWEIGHT_MM,
            lineweights: None,
            plot_styles: None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Frame {
    /// `true` while walking the contents of an insert.
    pub in_insert: bool,
    pub layer: String,
    pub color: Color,
    pub lineweight: LineWeight,
    pub linetype: String,
    pub transparency: Transparency,
    /// What the layers look like in the viewport being drawn, by layer
    /// handle: the viewport's layer property overrides. `None` outside a
    /// viewport and in one that overrides nothing.
    pub overrides: Option<Arc<LayerOverrides>>,
    /// Opacity factor of everything drawn in this frame: below 1 inside an
    /// external reference when the caller asked for xref fading
    /// ([`CompileOptions::xref_fade`](super::CompileOptions::xref_fade)).
    pub opacity: f32,
    /// Opacity factor of what resolves to a locked layer
    /// ([`CompileOptions::locked_layer_fade`](super::CompileOptions::locked_layer_fade)).
    pub locked_opacity: f32,
    /// The material a nested entity with material ByBlock takes: the one the
    /// insert resolves to. `None` outside an insert, and for an insert
    /// without a material of its own or of its layer.
    pub material: Option<Handle>,
    /// The named plot style a nested entity with plot style ByBlock takes:
    /// the one the insert resolves to. `None` outside an insert, and in a
    /// compile that is not drawn through a named plot style table.
    pub plot_style: Option<Arc<str>>,
    /// The rules of the compile, the same in every frame of it.
    pub rules: Arc<DisplayRules>,
}

/// The properties one viewport gives a layer instead of the layer's own
/// (`VPCOLOR`, `VPLINETYPE`, `VPLINEWEIGHT`, `VPTRANSPARENCY` of the layer
/// manager). A property left `None` is not overridden.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LayerOverride {
    pub color: Option<Color>,
    /// Name of the linetype in the drawing that holds the layer.
    pub linetype: Option<String>,
    pub lineweight: Option<LineWeight>,
    pub transparency: Option<Transparency>,
}

/// The overridden layers of one viewport, by the handle of the layer's row in
/// the host drawing (an xref's layers carry the handle of the host's
/// `<block>|<layer>` row while they are drawn, see `xref::prepare`).
pub(crate) type LayerOverrides = HashMap<Handle, LayerOverride>;

/// The layer property overrides of `viewport`, `None` when it has none.
///
/// AutoCAD keeps them on the layer: its extension dictionary holds one
/// XRECORD per property (`ADSK_XREC_LAYER_COLOR_OVR`, `..._LINETYPE_OVR`,
/// `..._LINEWT_OVR`, `..._ALPHA_OVR`), each a list of viewport handle and
/// value. A colour is an `AcCmEntityColor` word (method byte `0xC2` RGB,
/// `0xC3` ACI), a lineweight the `AcDb::LineWeight` number, a linetype the
/// handle of its row and a transparency the `AcCmTransparency` word.
pub(crate) fn viewport_overrides(doc: &CadDocument, viewport: Handle) -> Option<Arc<LayerOverrides>> {
    let mut overrides = LayerOverrides::new();
    let value_for = |layer: Handle, kind: KnownXRecordKind| {
        doc.layer_viewport_overrides(layer, kind)
            .into_iter()
            .find(|(handle, _)| *handle == viewport)
            .map(|(_, value)| value)
    };
    for layer in doc.layers.iter() {
        if layer.handle.is_null() {
            continue;
        }
        let mut entry = LayerOverride::default();
        if let Some(XRecordValue::Int32(value)) =
            value_for(layer.handle, KnownXRecordKind::LayerViewportColorOverride)
        {
            entry.color = entity_color(value as u32);
        }
        if let Some(XRecordValue::Handle(linetype)) =
            value_for(layer.handle, KnownXRecordKind::LayerViewportLinetypeOverride)
        {
            entry.linetype = doc
                .line_types
                .iter()
                .find(|row| row.handle == linetype)
                .map(|row| row.name.clone());
        }
        if let Some(XRecordValue::Int32(value)) =
            value_for(layer.handle, KnownXRecordKind::LayerViewportLineweightOverride)
        {
            entry.lineweight = i16::try_from(value)
                .ok()
                .map(LineWeight::from_value)
                .filter(|weight| !matches!(weight, LineWeight::ByLayer | LineWeight::ByBlock));
        }
        if let Some(XRecordValue::Int32(value)) =
            value_for(layer.handle, KnownXRecordKind::LayerViewportAlphaOverride)
        {
            entry.transparency = Transparency::from_layer_alpha_value(value as u32)
                .filter(Transparency::is_explicit);
        }
        if entry != LayerOverride::default() {
            overrides.insert(layer.handle, entry);
        }
    }
    (!overrides.is_empty()).then(|| Arc::new(overrides))
}

/// An `AcCmEntityColor` word as a layer colour: the high byte is the colour
/// method (`0xC2` true colour, `0xC3` ACI). A word without a method byte is a
/// plain 24-bit RGB. ByLayer, ByBlock and unknown methods override nothing.
fn entity_color(word: u32) -> Option<Color> {
    match word >> 24 {
        0xC2 | 0x00 => Some(Color::from_true_color_value((word & 0x00FF_FFFF) as i32)),
        0xC3 => match (word & 0xFF) as u8 {
            0 => None,
            index => Some(Color::Index(index)),
        },
        _ => None,
    }
}

impl Frame {
    pub(crate) fn model() -> Self {
        Self {
            in_insert: false,
            layer: "0".to_string(),
            color: Color::ByLayer,
            lineweight: LineWeight::ByLayer,
            linetype: "ByLayer".to_string(),
            transparency: Transparency::ByLayer,
            overrides: None,
            opacity: 1.0,
            locked_opacity: 1.0,
            material: None,
            plot_style: None,
            rules: Arc::default(),
        }
    }

    /// The override the viewport being drawn gives `layer`, if any.
    fn layer_override(&self, layer: Option<&crate::tables::Layer>) -> Option<&LayerOverride> {
        self.overrides.as_ref()?.get(&layer?.handle)
    }

    /// The paint a nested ByBlock or layer-0 entity inherits from this insert.
    ///
    /// What is `ByLayer` on the insert is looked up here, on the insert's own
    /// effective layer: a ByBlock child may be on another layer, and a ByBlock
    /// insert inside this one on a third.
    pub(crate) fn from_insert(
        doc: &CadDocument,
        parent: &Self,
        common: &EntityCommon,
    ) -> Self {
        let layer = effective_layer(&common.layer, parent);
        let row = doc.layers.get(&layer);
        let over = parent.layer_override(row);
        let color = match inherit_color(common.color, parent) {
            Color::ByLayer => over.and_then(|o| o.color)
                .or_else(|| row.map(|r| r.color))
                .unwrap_or(Color::WHITE),
            color => color,
        };
        let lineweight = match inherit_weight(common.line_weight, parent) {
            LineWeight::ByLayer => over.and_then(|o| o.lineweight)
                .or_else(|| row.map(|r| r.line_weight))
                .unwrap_or(LineWeight::Default),
            weight => weight,
        };
        let transparency = match inherit_transparency(common.transparency, parent) {
            Transparency::ByLayer => over.and_then(|o| o.transparency)
                .or_else(|| row.map(|r| r.transparency))
                .unwrap_or(Transparency::OPAQUE),
            transparency => transparency,
        };
        let linetype = match inherit_linetype(&common.linetype, parent) {
            "ByLayer" => over.and_then(|o| o.linetype.as_deref())
                .or_else(|| row.map(|r| r.line_type.as_str()))
                .unwrap_or("Continuous"),
            linetype => linetype,
        }
        .to_string();
        Self {
            in_insert: true,
            layer,
            color,
            lineweight,
            linetype,
            transparency,
            overrides: parent.overrides.clone(),
            opacity: parent.opacity,
            locked_opacity: parent.locked_opacity,
            material: material_handle(doc, common, parent),
            plot_style: parent
                .rules
                .plot_styles
                .as_ref()
                .is_some_and(|table| !table.color_dependent)
                .then(|| Arc::from(plot_style_name(doc, common, parent))),
            rules: Arc::clone(&parent.rules),
        }
    }

}

/// What a material gives the faces of its object, in a visual style that
/// shows materials
/// ([`ResolvedVisualStyle::materials`](super::visual_style::ResolvedVisualStyle::materials)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MaterialPaint {
    /// The diffuse colour; `None` when the material takes the colour of the
    /// object.
    pub rgb: Option<[u8; 3]>,
    /// Factor on the face opacity, from the material's opacity.
    pub opacity: f32,
}

/// The least opacity a material gives a face. AutoCAD still shows the
/// highlights and reflections of a fully transparent material (a glass
/// bulb), which a flat colour cannot: such a face is kept faintly visible
/// instead of dropped.
const MATERIAL_MIN_OPACITY: f32 = 0.1;

/// The MATERIAL object an entity is shown with: its own (a handle), its
/// layer's when the material is ByLayer, the insert's when it is ByBlock.
/// The `ByLayer` and `ByBlock` materials every drawing holds stand for
/// those two rules when an entity names them by handle.
fn material_handle(doc: &CadDocument, common: &EntityCommon, frame: &Frame) -> Option<Handle> {
    use crate::objects::ObjectType;
    let layer_material = || {
        let layer = doc.layers.get(effective_layer_ref(&common.layer, frame))?;
        (!layer.material.is_null()).then_some(layer.material)
    };
    let block_material = || {
        if frame.in_insert {
            frame.material
        } else {
            layer_material()
        }
    };
    match common.material_handle.filter(|handle| !handle.is_null()) {
        Some(handle) => match doc.objects.get(&handle) {
            Some(ObjectType::Material(material)) if material.name.eq_ignore_ascii_case("ByLayer") => {
                layer_material()
            }
            Some(ObjectType::Material(material)) if material.name.eq_ignore_ascii_case("ByBlock") => {
                block_material()
            }
            _ => Some(handle),
        },
        // The flags of the entity: 0 ByLayer, 1 ByBlock.
        None if common.material_flags == 1 => block_material(),
        None => layer_material(),
    }
}

/// The paint of the material of an entity; `None` for an entity without a
/// material object, and for a material that changes nothing (the `Global`
/// material: colour by object, opaque).
///
/// The diffuse colour of a MATERIAL is a method (0 takes the colour of the
/// object, 1 the material's own), a factor and an `AcCmEntityColor` word.
/// The factor weighs the colour against a diffuse map in a rendering and is
/// not applied here; a map itself is not drawn.
pub(crate) fn material_paint(
    doc: &CadDocument,
    common: &EntityCommon,
    frame: &Frame,
) -> Option<MaterialPaint> {
    let handle = material_handle(doc, common, frame)?;
    let Some(crate::objects::ObjectType::Material(material)) = doc.objects.get(&handle) else {
        return None;
    };
    let rgb = (material.diffuse_color.flag == 1)
        .then_some(material.diffuse_color.rgb)
        .flatten()
        .and_then(|word| entity_color(word as u32))
        .and_then(|color| match color {
            Color::Rgb { r, g, b } => Some([r, g, b]),
            Color::Index(index) => crate::types::aci_table::aci_to_rgb(index).map(|(r, g, b)| [r, g, b]),
            _ => None,
        });
    let opacity = if material.opacity_percent.is_finite() {
        (material.opacity_percent as f32).clamp(MATERIAL_MIN_OPACITY, 1.0)
    } else {
        1.0
    };
    (rgb.is_some() || opacity < 1.0).then_some(MaterialPaint { rgb, opacity })
}

/// The entries of the drawing's plot style dictionary (`ACAD_PLOTSTYLENAME`:
/// a name and the placeholder object that stands for it) and the handle of
/// its default entry.
fn plot_style_dictionary(doc: &CadDocument) -> Option<(&[(String, Handle)], Handle)> {
    use crate::objects::ObjectType;
    match doc.objects.get(&doc.header.acad_plotstylename_dict_handle)? {
        ObjectType::DictionaryWithDefault(dictionary) => {
            Some((&dictionary.entries, dictionary.default_handle))
        }
        ObjectType::Dictionary(dictionary) => Some((&dictionary.entries, Handle::NULL)),
        _ => None,
    }
}

/// The name `handle` has in the plot style dictionary of `doc`.
fn plot_style_key(doc: &CadDocument, handle: Handle) -> Option<&str> {
    let (entries, _) = plot_style_dictionary(doc)?;
    entries
        .iter()
        .find(|(_, entry)| *entry == handle)
        .map(|(name, _)| name.as_str())
}

/// The default entry of the plot style dictionary of `doc`: `Normal`, the
/// style that changes nothing, in every drawing AutoCAD writes.
fn default_plot_style(doc: &CadDocument) -> &str {
    plot_style_dictionary(doc)
        .and_then(|(_, default)| plot_style_key(doc, default))
        .unwrap_or("Normal")
}

/// The name of the plot style of `layer`, a layer of `doc`: the key of its
/// placeholder in the plot style dictionary, the name the row carries when
/// it has no handle, else the default.
pub(crate) fn layer_plot_style<'a>(doc: &'a CadDocument, layer: &'a crate::tables::Layer) -> &'a str {
    match plot_style_key(doc, layer.plotstyle_handle) {
        Some(name) => name,
        None if layer.plotstyle_handle.is_null() && !layer.plot_style.trim().is_empty() => {
            layer.plot_style.trim()
        }
        None => default_plot_style(doc),
    }
}

/// `layer`, a row of `doc`, as it is copied into another drawing: with its
/// plot style by name, since its handle means nothing there.
pub(crate) fn with_plot_style_by_name(doc: &CadDocument, layer: &crate::tables::Layer) -> crate::tables::Layer {
    let name = layer_plot_style(doc, layer).to_string();
    let mut layer = layer.clone();
    layer.plot_style = name;
    layer.plotstyle_handle = Handle::NULL;
    layer
}

/// The name of the plot style an entity is plotted with in a drawing that
/// uses named plot styles (`PSTYLEMODE` 0).
///
/// An entity names its style by the handle of a placeholder object, whose
/// key in the plot style dictionary is the name. ByLayer takes the style of
/// the layer (the insert's layer for layer-0 content of a block), ByBlock
/// the style the insert resolves to. What names no style, and ByBlock
/// outside an insert, has the default entry of the dictionary, which is
/// `Normal`: the style that changes nothing.
pub(crate) fn plot_style_name<'a>(
    doc: &'a CadDocument,
    common: &'a EntityCommon,
    frame: &'a Frame,
) -> &'a str {
    match (common.plotstyle_flags, common.plotstyle_handle) {
        // ByLayer.
        (0, _) => match doc.layers.get(effective_layer_ref(&common.layer, frame)) {
            Some(layer) => layer_plot_style(doc, layer),
            None => default_plot_style(doc),
        },
        // ByBlock: the style of the insert, which only a frame built from
        // an insert holds.
        (1, _) => frame
            .plot_style
            .as_deref()
            .unwrap_or_else(|| default_plot_style(doc)),
        // A style of its own.
        (3, Some(handle)) => {
            plot_style_key(doc, handle).unwrap_or_else(|| default_plot_style(doc))
        }
        // 2 is the default of the dictionary; so is a handle that is missing.
        _ => default_plot_style(doc),
    }
}

pub(crate) fn resolve_style(
    doc: &CadDocument,
    common: &EntityCommon,
    frame: &Frame,
    visual: &ResolvedVisualStyle,
    sheet: bool,
) -> Style {
    let layer_name = effective_layer_ref(&common.layer, frame);
    let layer = doc.layers.get(layer_name);
    // Inside a viewport a ByLayer property takes the viewport's override of
    // the layer, also for layer-0 content that inherits an insert's layer.
    let over = frame.layer_override(layer);
    let color = inherit_color(common.color, frame);
    let color = if matches!(color, Color::ByLayer) {
        over.and_then(|over| over.color)
            .or(layer.map(|layer| layer.color))
            .unwrap_or(Color::WHITE)
    } else {
        color
    };
    // A colour-dependent plot style table gives each colour of the index its
    // style; a true colour has none. A named table gives the object the
    // style it names, whatever its colour.
    let plot_style = match frame.rules.plot_styles.as_ref() {
        Some(table) if table.color_dependent => match color {
            Color::Index(index) => table.for_aci(index),
            _ => None,
        },
        Some(table) => table.named(plot_style_name(doc, common, frame)),
        None => None,
    };
    let (aci7, rgb) = match color {
        Color::Index(7) => (true, [255, 255, 255]),
        Color::Rgb { r, g, b } => (false, [r, g, b]),
        Color::Index(index) => {
            let (r, g, b) = crate::types::aci_table::aci_to_rgb(index).unwrap_or((255, 255, 255));
            (false, [r, g, b])
        }
        Color::None => (false, [0, 0, 0]),
        Color::ByBlock | Color::ByLayer => (true, [255, 255, 255]),
    };
    let (rgb, aci7) = match plot_style {
        Some(plot_style) => plot_style.plot_color(rgb, aci7),
        None => (rgb, aci7),
    };
    let transparency = inherit_transparency(common.transparency, frame);
    let transparency = if transparency.is_by_layer() {
        over.and_then(|over| over.transparency)
            .or(layer.map(|layer| layer.transparency))
            .unwrap_or(Transparency::OPAQUE)
    } else {
        transparency
    };
    let mut opacity = (1.0 - transparency.alpha() as f32 / 255.0) * frame.opacity;
    if layer.is_some_and(|layer| layer.flags.locked) {
        opacity *= frame.locked_opacity;
    }

    let weight = inherit_weight(common.line_weight, frame);
    let weight = if matches!(weight, LineWeight::ByLayer) {
        over.and_then(|over| over.lineweight)
            .or(layer.map(|layer| layer.line_weight))
            .unwrap_or(LineWeight::Default)
    } else {
        weight
    };
    let shown = frame
        .rules
        .lineweights
        .unwrap_or(doc.header.lineweight_display);
    let cosmetic = !visual.lineweights || !shown;
    let lineweight_mm = if cosmetic {
        0.0
    } else if let Some(weight) = plot_style.and_then(|plot_style| plot_style.lineweight_mm) {
        weight
    } else {
        match weight {
            LineWeight::Value(value) => value as f64 / 100.0,
            LineWeight::Default | LineWeight::ByLayer | LineWeight::ByBlock => {
                let default = frame.rules.default_lineweight_mm;
                if default.is_finite() && default >= 0.0 {
                    default
                } else {
                    super::DEFAULT_LINEWEIGHT_MM
                }
            }
        }
    };

    Style {
        layer: layer_name.to_string(),
        aci7,
        rgb,
        opacity,
        lineweight_mm,
        cosmetic,
        sheet: sheet && !cosmetic,
    }
}

/// Distinct resolved styles, each allocated once and shared by every
/// primitive that looks the same (see [`Style`]).
#[derive(Default)]
pub(crate) struct StyleCache(HashMap<StyleKey, Arc<Style>>);

/// [`Style`] with its floats compared bit for bit, so it can key a map.
#[derive(PartialEq, Eq, Hash)]
struct StyleKey {
    layer: String,
    aci7: bool,
    rgb: [u8; 3],
    opacity: u32,
    lineweight_mm: u64,
    cosmetic: bool,
    sheet: bool,
}

impl StyleCache {
    /// The shared copy of `style`.
    pub(crate) fn share(&mut self, style: Style) -> Arc<Style> {
        let key = StyleKey {
            layer: style.layer,
            aci7: style.aci7,
            rgb: style.rgb,
            opacity: style.opacity.to_bits(),
            lineweight_mm: style.lineweight_mm.to_bits(),
            cosmetic: style.cosmetic,
            sheet: style.sheet,
        };
        if let Some(shared) = self.0.get(&key) {
            return Arc::clone(shared);
        }
        let shared = Arc::new(Style {
            layer: key.layer.clone(),
            aci7: key.aci7,
            rgb: key.rgb,
            opacity: f32::from_bits(key.opacity),
            lineweight_mm: f64::from_bits(key.lineweight_mm),
            cosmetic: key.cosmetic,
            sheet: key.sheet,
        });
        self.0.insert(key, Arc::clone(&shared));
        shared
    }

    /// The shared copy of `style` changed by `edit`.
    pub(crate) fn edit(&mut self, style: &Style, edit: impl FnOnce(&mut Style)) -> Arc<Style> {
        let mut style = style.clone();
        edit(&mut style);
        self.share(style)
    }
}

/// One fitted linetype element. Length is already multiplied by `LTSCALE`,
/// the entity scale and the scale of the inserts around the entity. Positive
/// is a dash, negative a gap, zero a dot. `scale` (the height of a text or
/// shape mark) leaves the insert scale out: the mark is drawn through the
/// insert transform, which applies it.
#[derive(Debug, Clone)]
pub(crate) struct PatternMark {
    pub length: f64,
    pub text: Option<String>,
    pub shape_number: Option<u16>,
    pub style_name: std::borrow::Cow<'static, str>,
    pub scale: f64,
    pub rotation: f64,
    pub absolute: bool,
    pub upright: bool,
    pub offset_along: f64,
    pub offset_perp: f64,
}

pub(crate) fn pattern_elements(
    doc: &CadDocument,
    common: &EntityCommon,
    frame: &Frame,
    visual: &ResolvedVisualStyle,
    pattern_scale: f64,
    block_scale: f64,
) -> Vec<PatternMark> {
    if !visual.linetypes {
        return Vec::new();
    }
    let name = inherit_linetype(&common.linetype, frame);
    let linetype = if name.eq_ignore_ascii_case("bylayer") {
        let layer_name = effective_layer_ref(&common.layer, frame);
        let layer = doc.layers.get(layer_name);
        frame
            .layer_override(layer)
            .and_then(|over| over.linetype.as_deref())
            .or(layer.map(|layer| layer.line_type.as_str()))
            .unwrap_or("Continuous")
    } else {
        name
    };
    let Some(linetype) = lookup_linetype(doc, linetype) else {
        return Vec::new();
    };
    if linetype.is_continuous() || is_inherited_name(&linetype.name) {
        return Vec::new();
    }
    let scale = doc.header.linetype_scale * common.linetype_scale * pattern_scale.abs();
    // Lengths along and across the curve, which is already in world units:
    // a block's linetype is generated in block space.
    let reach = scale * block_scale.abs();
    linetype
        .elements
        .iter()
        .map(|element| {
            let mut mark = PatternMark {
                length: element.length * reach,
                text: None,
                shape_number: None,
                style_name: std::borrow::Cow::Borrowed("Standard"),
                scale,
                rotation: 0.0,
                absolute: false,
                upright: false,
                offset_along: 0.0,
                offset_perp: 0.0,
            };
            if let Some(complex) = element.complex.as_ref().filter(|complex| mark_draws(complex)) {
                mark.style_name = doc
                    .text_styles
                    .iter()
                    .find(|style| style.handle == complex.style_handle)
                    .map(|style| std::borrow::Cow::Owned(style_key(style)))
                    .unwrap_or_else(|| match complex.content {
                        // A shape cannot be stood in for: name the style that
                        // is missing, so that it is reported.
                        crate::tables::LineTypeComplexContent::Shape { .. } => {
                            std::borrow::Cow::Owned(format!(
                                "\u{0}{:X}",
                                complex.style_handle.value()
                            ))
                        }
                        _ => std::borrow::Cow::Borrowed("Standard"),
                    });
                mark.scale = complex.scale * scale;
                mark.rotation = complex.rotation;
                mark.absolute = complex.absolute_rotation;
                mark.upright = complex.upright;
                mark.offset_along = complex.offset[0] * reach;
                mark.offset_perp = complex.offset[1] * reach;
                match &complex.content {
                    crate::tables::LineTypeComplexContent::Text { text } => {
                        mark.text = Some(text.clone());
                    }
                    crate::tables::LineTypeComplexContent::Shape { shape_number } => {
                        mark.shape_number = Some(*shape_number as u16);
                    }
                }
            }
            mark
        })
        .collect()
}

/// What a mark calls its style. Shape-file styles have no name, or in a
/// drawing with xrefs all the same one, so one is called by its handle instead.
fn style_key(style: &crate::tables::TextStyle) -> String {
    if style.name.is_empty() || style.is_shape_file {
        format!("\u{0}{:X}", style.handle.value())
    } else {
        style.name.clone()
    }
}

/// The text style called `name`: a style's name, or its [`style_key`].
pub(crate) fn text_style<'a>(
    doc: &'a CadDocument,
    name: &str,
) -> Option<&'a crate::tables::TextStyle> {
    match name.strip_prefix('\u{0}') {
        Some(handle) => {
            let handle = u64::from_str_radix(handle, 16).ok()?;
            doc.text_styles.iter().find(|style| style.handle.value() == handle)
        }
        None => doc.text_styles.get(name),
    }
}

/// Whether a complex linetype element has anything to draw. Shape 0 is the
/// header record of a shape file, never a glyph, and an empty text draws
/// nothing: such an element is a plain dash, gap or dot. Some files store
/// every plain element of a simple linetype with the shape flag set, shape
/// 0, no style and scale 0 (the reader keeps the flag, so the linetype
/// writes back as it was read).
fn mark_draws(complex: &crate::tables::LineTypeComplexData) -> bool {
    match &complex.content {
        crate::tables::LineTypeComplexContent::Shape { shape_number } => *shape_number != 0,
        crate::tables::LineTypeComplexContent::Text { text } => !text.is_empty(),
    }
}

pub(crate) fn layer_is_hidden(doc: &CadDocument, layer_name: &str) -> bool {
    doc.layers
        .get(layer_name)
        .is_some_and(|layer| layer.flags.off || layer.flags.frozen)
}

/// The layer is frozen. A block reference on a frozen layer is not drawn at
/// all, while one on a layer that is only off still shows the entities of its
/// block that sit on other, visible layers.
pub(crate) fn layer_is_frozen(doc: &CadDocument, layer_name: &str) -> bool {
    doc.layers
        .get(layer_name)
        .is_some_and(|layer| layer.flags.frozen)
}

/// The layer's plot flag is off, or it is `Defpoints`, which never plots.
pub(crate) fn layer_is_not_plotted(doc: &CadDocument, layer_name: &str) -> bool {
    layer_name.eq_ignore_ascii_case("Defpoints")
        || doc.layers.get(layer_name).is_some_and(|layer| !layer.is_plottable)
}

fn effective_layer(layer: &str, frame: &Frame) -> String {
    effective_layer_ref(layer, frame).to_string()
}

fn effective_layer_ref<'a>(layer: &'a str, frame: &'a Frame) -> &'a str {
    if frame.in_insert && layer.eq_ignore_ascii_case("0") {
        frame.layer.as_str()
    } else if layer.is_empty() {
        "0"
    } else {
        layer
    }
}

fn inherit_color(color: Color, frame: &Frame) -> Color {
    if color == Color::ByBlock {
        if frame.in_insert {
            frame.color
        } else {
            Color::ByLayer
        }
    } else {
        color
    }
}

fn inherit_weight(weight: LineWeight, frame: &Frame) -> LineWeight {
    if weight == LineWeight::ByBlock {
        if frame.in_insert {
            frame.lineweight
        } else {
            LineWeight::ByLayer
        }
    } else {
        weight
    }
}

fn inherit_transparency(transparency: Transparency, frame: &Frame) -> Transparency {
    if transparency.is_by_block() {
        if frame.in_insert {
            frame.transparency
        } else {
            Transparency::ByLayer
        }
    } else {
        transparency
    }
}

fn inherit_linetype<'a>(name: &'a str, frame: &'a Frame) -> &'a str {
    if name.is_empty() || name.eq_ignore_ascii_case("bylayer") {
        "ByLayer"
    } else if name.eq_ignore_ascii_case("byblock") {
        if frame.in_insert {
            frame.linetype.as_str()
        } else {
            "ByLayer"
        }
    } else {
        name
    }
}

fn is_inherited_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("bylayer") || name.eq_ignore_ascii_case("byblock")
}

fn lookup_linetype<'a>(doc: &'a CadDocument, name: &str) -> Option<&'a LineType> {
    doc.line_types.get(name)
}
