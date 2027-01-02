//! Common-header encoding for newly constructed toolset records.

#![cfg_attr(not(feature = "aec"), allow(dead_code, reason = "the authoring encoders serve the AEC toolset features"))]

use super::DwgObjectWriter;
use crate::classes::ToolsetObject;
use crate::entities::EntityCommon;
use crate::io::dwg::dwg_reference_type::HandleRefForm;
use crate::io::dwg::dwg_stream_readers::object_reader::{
    entities::read_proxy_payload_formed, DwgObjectReader,
};
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::objects::{ProxyObjectReference, ProxyPayload};
use crate::types::{DxfVersion, Handle};

struct AecObjectBody {
    type_code: i16,
    /// The record's own header: handle, owner, reactors and extension
    /// dictionary as its bytes store them.
    header: (u64, u64, Vec<u64>, Option<u64>),
    has_ds_data: bool,
    eed: Vec<(u64, Vec<u8>)>,
    payload: ProxyPayload,
    text: ProxyPayload,
    references: Vec<ProxyObjectReference>,
    /// The form each reference's bytes used in the record the payload came
    /// from, parallel to `references` (see [`HandleRefForm`]). An edit that
    /// adds or removes references drops the forms: the crate's present
    /// choice is kept for a reference with no carried form.
    reference_forms: Vec<Option<HandleRefForm>>,
    /// The form the record's own bytes used for the owner reference.
    owner_form: Option<HandleRefForm>,
    /// The pad bits the record's own final partial byte carries after its
    /// handle stream, `(pad bits, width)`; `None` when the record ends on
    /// a byte boundary. Kept on re-encode so an unchanged record's last
    /// byte is reproduced exactly (the pads vary between the application's
    /// saved records: both 0-filled and 1-filled tails exist).
    final_pad: Option<(u8, u32)>,
}

/// A class body to write in place of a stored one: its data bits, its text
/// stream (empty before AC1021, where texts are among the data) and its
/// references.
#[cfg(feature = "_records")]
pub(crate) struct NewClassBody {
    pub(crate) payload: ProxyPayload,
    pub(crate) text: ProxyPayload,
    pub(crate) references: Vec<ProxyObjectReference>,
}

/// The pad bits the record's own final partial byte carries after its
/// handle stream. The carried handle-bits count spans the handle stream
/// plus that pad (the framing counts from the handle section's start to
/// the byte-aligned record end), so its remainder mod 8 is the pad
/// width, and the pad is the low `handle_bits % 8` bits of the record's
/// last byte. `None` when the record ends on a byte boundary (there is
/// nothing to carry).
pub(crate) fn final_pad_bits(raw: &[u8], handle_bits: i64) -> Option<(u8, u32)> {
    let width = handle_bits.rem_euclid(8) as u32;
    if width == 0 {
        return None;
    }
    let last = *raw.last()?;
    Some((last & ((1u8 << width) - 1), width))
}

/// [`final_pad_bits`] for a record of any version. Before R2010 the record
/// framing carries no handle-stream length, so the pad is what the reading
/// left of the handle stream once its last reference was read.
pub(crate) fn record_final_pad(
    raw: &[u8],
    handle_bits: i64,
    version: DxfVersion,
    left_after_references: i64,
) -> Option<(u8, u32)> {
    if version >= DxfVersion::AC1024 {
        final_pad_bits(raw, handle_bits)
    } else if (1..8).contains(&left_after_references) {
        final_pad_bits(raw, left_after_references)
    } else {
        None
    }
}

/// A class body of the version `from` in the version `to`, without knowing its
/// fields; `None` when they could be stored another way there.
///
/// References always are in a stream of their own. Since AC1021 texts are
/// too, and what is left is stored alike in all versions, but for colours,
/// which AC1018 changed.
#[cfg(feature = "_records")]
fn carried(
    from: DxfVersion,
    to: DxfVersion,
    payload: ProxyPayload,
    text: ProxyPayload,
    references: Vec<ProxyObjectReference>,
) -> Option<NewClassBody> {
    let form = |version| (version >= DxfVersion::AC1018, version >= DxfVersion::AC1021);
    let textless = form(from).1 && text.bit_count == 0;
    (form(from) == form(to) || (textless && form(to).0)).then_some(NewClassBody { payload, text, references })
}

impl DwgObjectWriter<'_> {
    fn aec_object_body(
        object: &ToolsetObject,
        version: DxfVersion,
    ) -> crate::error::Result<AecObjectBody> {
        let raw = object.raw_dwg_data.as_deref().ok_or_else(|| {
            crate::error::DxfError::NotImplemented(format!(
                "AEC object {} has no DWG class body",
                object.dxf_name
            ))
        })?;
        let objects = DwgObjectReader::new(Vec::new(), version, Default::default())?;
        let (type_code, mut reader) = objects.read_raw_record(raw, object.raw_dwg_handle_bits)?;
        let (common, owner_form) = objects.read_common_non_entity_data_formed(&mut reader, type_code);
        reader.check_error()?;
        let (payload, text, references, reference_forms) =
            read_proxy_payload_formed(&mut reader, common.common.handle);
        reader.check_error()?;
        let left_after_references = reader.handle_remaining_bits();
        let reference_forms = if reference_forms.len() == references.len() {
            reference_forms
        } else {
            Vec::new()
        };
        Ok(AecObjectBody {
            type_code,
            header: (
                common.common.handle,
                common.owner_handle,
                common.reactors.clone(),
                common.xdictionary_handle,
            ),
            has_ds_data: common.has_ds_data,
            eed: common.common.eed_raw,
            payload,
            text,
            references,
            reference_forms,
            owner_form,
            final_pad: record_final_pad(raw, object.raw_dwg_handle_bits, version, left_after_references),
        })
    }

    pub(crate) fn validate_aec_object(
        object: &ToolsetObject,
        version: DxfVersion,
    ) -> crate::error::Result<()> {
        Self::aec_object_body(object, version).map(|_| ())
    }

    pub(super) fn write_aec_object(&mut self, object: &ToolsetObject) {
        let body = Self::aec_object_body(object, self.dxf_version)
            .expect("AEC object record was validated before writing");
        let type_code = self.toolset_type_code(&object.dxf_name, &object.cpp_class_name, body.type_code);
        // A record whose header and class number are still the ones its bytes
        // store, with no XDATA of the document's own, is written as stored.
        let header = (
            object.handle.value(),
            object.owner.value(),
            object.reactors.iter().map(|reactor| reactor.value()).collect::<Vec<_>>(),
            object.xdictionary_handle.map(|handle| handle.value()),
        );
        if type_code == body.type_code
            && header == body.header
            && !self.document.eed_by_handle.contains_key(&object.handle)
            && self.raw_passthrough_compatible(object.raw_dwg_version)
        {
            if let Some(raw) = object.raw_dwg_data.as_deref() {
                self.register_raw_object(object.handle, raw, object.raw_dwg_handle_bits);
                return;
            }
        }
        let source_eed = if self.document.eed_by_handle.contains_key(&object.handle) {
            Vec::new()
        } else {
            body.eed
        };
        self.write_complete_non_entity_data(
            type_code,
            object.handle,
            object.owner,
            &object.reactors,
            &object.xdictionary_handle,
            source_eed,
            body.has_ds_data,
            body.owner_form,
        );
        self.write_registered_payload_with_forms(
            &body.payload,
            &body.references,
            &body.reference_forms,
            object.handle.value(),
        );
        let text = body.text.data();
        for bit in 0..body.text.bit_count as usize {
            self.writer
                .write_text_bit(text[bit / 8] & (0x80 >> (bit % 8)) != 0);
        }
        self.writer.set_final_pad(body.final_pad);
        self.register_object(object.handle);
    }

    /// An Arch entity record with its class body replaced; the header, the
    /// extension data and the cached graphics stay as the record stores them.
    /// The record may be stored in another version than the one written.
    #[cfg(feature = "_records")]
    pub(crate) fn replace_entity_body(
        &mut self,
        common: &EntityCommon,
        data: &crate::classes::ToolsetEntity,
        new: NewClassBody,
    ) -> crate::error::Result<(Vec<u8>, i64)> {
        let stored = data.dwg_source_version.unwrap_or(self.dxf_version);
        let body = Self::aec_record_body(data, stored)?;
        let type_code = self.toolset_type_code(&data.dxf_name, &data.cpp_class_name, body.type_code);
        if stored == self.dxf_version {
            self.pending_has_ds_data = body.has_ds_data;
            self.pending_stored_header = Some(body.stored_header);
            self.entity_preamble(type_code, common);
            self.write_new_class_body(new, body.reference_forms, common.handle, body.final_pad);
        } else {
            self.entity_preamble(type_code, common);
            self.write_new_class_body(new, Vec::new(), common.handle, None);
        }
        Ok(self.finish_aec_record())
    }

    /// An Arch object record with its class body replaced. The record may be
    /// stored in another version than the one written.
    #[cfg(feature = "_records")]
    pub(crate) fn replace_object_body(
        &mut self,
        object: &ToolsetObject,
        new: NewClassBody,
    ) -> crate::error::Result<(Vec<u8>, i64)> {
        let stored = object.raw_dwg_version.unwrap_or(self.dxf_version);
        let mut body = Self::aec_object_body(object, stored)?;
        if stored != self.dxf_version {
            body.has_ds_data = false;
            body.owner_form = None;
            body.reference_forms = Vec::new();
            body.final_pad = None;
            // Texts in extended data are stored another way before AC1021.
            if (stored >= DxfVersion::AC1021) != (self.dxf_version >= DxfVersion::AC1021) {
                body.eed = std::mem::take(&mut body.eed)
                    .into_iter()
                    .filter_map(|(app, bytes)| self.recoded_xdata(app, &bytes, stored >= DxfVersion::AC1021))
                    .collect();
            }
        }
        let type_code = self.toolset_type_code(&object.dxf_name, &object.cpp_class_name, body.type_code);
        self.write_complete_non_entity_data(
            type_code,
            object.handle,
            object.owner,
            &object.reactors,
            &object.xdictionary_handle,
            body.eed,
            body.has_ds_data,
            body.owner_form,
        );
        self.write_new_class_body(new, body.reference_forms, object.handle, body.final_pad);
        Ok(self.finish_aec_record())
    }

    /// The class body of an entity record stored in another version, as this
    /// version holds it. See [`carried`].
    #[cfg(feature = "_records")]
    pub(crate) fn carried_entity_body(&self, data: &crate::classes::ToolsetEntity) -> Option<NewClassBody> {
        let stored = data.dwg_source_version?;
        let body = Self::aec_record_body(data, stored).ok()?;
        carried(stored, self.dxf_version, body.payload, body.text, body.references)
    }

    /// As [`Self::carried_entity_body`], of an object record.
    #[cfg(feature = "_records")]
    pub(crate) fn carried_object_body(&self, object: &ToolsetObject) -> Option<NewClassBody> {
        let stored = object.raw_dwg_version?;
        let body = Self::aec_object_body(object, stored).ok()?;
        carried(stored, self.dxf_version, body.payload, body.text, body.references)
    }

    /// An extended data block of the application `app`, `wide` when its texts
    /// are UTF-16, as this version stores it.
    #[cfg(feature = "_records")]
    fn recoded_xdata(&self, app: u64, bytes: &[u8], wide: bool) -> Option<(u64, Vec<u8>)> {
        let layer = |handle: u64| {
            self.document.layers.iter().find(|layer| layer.handle.value() == handle).map(|layer| layer.name.clone())
        };
        let name = &self.document.app_ids.iter().find(|entry| entry.handle.value() == app)?.name;
        let mut record = crate::xdata::ExtendedDataRecord::new(name);
        record.values = crate::io::dwg::eed_codec::decode_values(bytes, wide, layer)?;
        self.encode_xdata_record(&record)
    }

    /// The record of a new Arch object that `owner` lists.
    #[cfg(feature = "_records")]
    pub(crate) fn new_aec_object(
        &mut self,
        type_code: i16,
        handle: Handle,
        owner: Handle,
        reactors: &[Handle],
        body: NewClassBody,
    ) -> (Vec<u8>, i64) {
        self.write_common_non_entity_data(type_code, handle, owner, reactors, &None);
        self.write_new_class_body(body, Vec::new(), handle, None);
        self.finish_aec_record()
    }

    /// An entity record that has not been stored before, with its class body.
    #[cfg(feature = "_records")]
    pub(crate) fn new_aec_entity(&mut self, type_code: i16, common: &EntityCommon, body: NewClassBody) -> (Vec<u8>, i64) {
        self.entity_preamble(type_code, common);
        self.write_new_class_body(body, Vec::new(), common.handle, None);
        self.finish_aec_record()
    }

    /// The class body in the open record. The references keep the forms the
    /// stored record used as long as their number is the same.
    #[cfg(feature = "_records")]
    fn write_new_class_body(
        &mut self,
        new: NewClassBody,
        mut forms: Vec<Option<HandleRefForm>>,
        handle: Handle,
        final_pad: Option<(u8, u32)>,
    ) {
        if forms.len() != new.references.len() {
            forms.clear();
        }
        self.write_registered_payload_with_forms(&new.payload, &new.references, &forms, handle.value());
        let text = new.text.data();
        for bit in 0..new.text.bit_count as usize {
            self.writer.write_text_bit(text[bit / 8] & (0x80 >> (bit % 8)) != 0);
        }
        self.writer.set_final_pad(final_pad);
    }

    pub(crate) fn encode_aec_entity(
        &mut self,
        type_code: i16,
        common: &EntityCommon,
        body: impl FnOnce(&mut DwgMergedWriter),
    ) -> (Vec<u8>, i64) {
        self.write_common_entity_data(
            type_code,
            common.handle,
            common.owner_handle,
            &common.layer,
            &common.color,
            &common.line_weight,
            &common.transparency,
            common.invisible,
            common.linetype_scale,
            &common.linetype,
            &common.linetype_handle,
            &common.extended_data,
            &common.reactors,
            &common.xdictionary_handle,
            common.graphic_data.as_deref(),
            common.entity_mode,
            common.material_flags,
            &common.material_handle,
            common.shadow_flags,
            common.plotstyle_flags,
            &common.plotstyle_handle,
            &common.color_book_handle,
            &common.full_visual_style_handle,
            &common.face_visual_style_handle,
            &common.edge_visual_style_handle,
        );
        body(&mut self.writer);
        self.finish_aec_record()
    }

    pub(crate) fn encode_aec_object(
        &mut self,
        type_code: i16,
        handle: Handle,
        owner: Handle,
        body: impl FnOnce(&mut DwgMergedWriter),
    ) -> (Vec<u8>, i64) {
        self.write_common_non_entity_data(type_code, handle, owner, &[owner], &None);
        body(&mut self.writer);
        self.finish_aec_record()
    }

    /// Re-encodes an Arch entity record with its class-body references edited
    /// by `mutate`, the payload and text preserved bit for bit. Returns the new
    /// raw record and its trailing handle bits, like
    /// [`Self::encode_aec_entity`].
    pub fn encode_aec_entity_with_references(
        &mut self,
        common: &EntityCommon,
        data: &crate::classes::ToolsetEntity,
        mutate: impl FnOnce(&mut Vec<ProxyObjectReference>),
    ) -> crate::error::Result<(Vec<u8>, i64)> {
        self.encode_aec_entity_with_reference_edits(common, data, |refs, _, _| mutate(refs))
    }

    /// [`Self::encode_aec_entity_with_references`] with the
    /// carried reference forms handed to the edit beside the
    /// references, and the payload beside both: a removal drops the
    /// removed slot's form with its reference, so every surviving
    /// reference keeps the form the record's own bytes used, and an
    /// edit whose class body itself changes (a naming slot's state a
    /// marker encodes) splices the payload's bits. The form-less
    /// fallback (the crate's present choice for a reference with no
    /// carried form) still applies when the two lists leave the method
    /// unequal — the same guard the plain form runs.
    pub(crate) fn encode_aec_entity_with_reference_edits(
        &mut self,
        common: &EntityCommon,
        data: &crate::classes::ToolsetEntity,
        mutate: impl FnOnce(
            &mut Vec<ProxyObjectReference>,
            &mut Vec<Option<HandleRefForm>>,
            &mut ProxyPayload,
        ),
    ) -> crate::error::Result<(Vec<u8>, i64)> {
        let mut body = Self::aec_record_body(data, self.dxf_version)?;
        mutate(&mut body.references, &mut body.reference_forms, &mut body.payload);
        // An edit that added or removed references drops the carried forms:
        // the crate's present choice is kept for a reference with no
        // carried form, and the forms stay aligned by index otherwise.
        if body.reference_forms.len() != body.references.len() {
            body.reference_forms.clear();
        }
        let type_code = self.toolset_type_code(&data.dxf_name, &data.cpp_class_name, body.type_code);
        self.pending_has_ds_data = body.has_ds_data;
        self.write_common_entity_data(
            type_code,
            common.handle,
            common.owner_handle,
            &common.layer,
            &common.color,
            &common.line_weight,
            &common.transparency,
            common.invisible,
            common.linetype_scale,
            &common.linetype,
            &common.linetype_handle,
            &common.extended_data,
            &common.reactors,
            &common.xdictionary_handle,
            common.graphic_data.as_deref(),
            common.entity_mode,
            common.material_flags,
            &common.material_handle,
            common.shadow_flags,
            common.plotstyle_flags,
            &common.plotstyle_handle,
            &common.color_book_handle,
            &common.full_visual_style_handle,
            &common.face_visual_style_handle,
            &common.edge_visual_style_handle,
        );
        // The opaque class body is independent of the common entity header.
        self.write_registered_payload_with_forms(
            &body.payload,
            &body.references,
            &body.reference_forms,
            common.handle.value(),
        );
        let text = body.text.data();
        for bit in 0..body.text.bit_count as usize {
            self.writer
                .write_text_bit(text[bit / 8] & (0x80 >> (bit % 8)) != 0);
        }
        self.writer.set_final_pad(body.final_pad);
        Ok(self.finish_aec_record())
    }

    /// A civil record: like an Arch object, with the reactors given.
    #[cfg(feature = "civil")]
    pub(crate) fn encode_civil_object(
        &mut self,
        type_code: i16,
        handle: Handle,
        owner: Handle,
        reactors: &[Handle],
        body: impl FnOnce(&mut DwgMergedWriter),
    ) -> (Vec<u8>, i64) {
        self.encode_civil_object_with(type_code, handle, owner, reactors, &None, body)
    }

    /// [`Self::encode_civil_object`] with the record's extension dictionary.
    #[cfg(feature = "civil")]
    pub(crate) fn encode_civil_object_with(
        &mut self,
        type_code: i16,
        handle: Handle,
        owner: Handle,
        reactors: &[Handle],
        xdictionary: &Option<Handle>,
        body: impl FnOnce(&mut DwgMergedWriter),
    ) -> (Vec<u8>, i64) {
        self.encode_civil_object_with_owner_form(
            type_code, handle, owner, reactors, xdictionary, None, body,
        )
    }

    /// [`Self::encode_civil_object_with`] with the owner reference written
    /// in `owner_form`, the form the record's own bytes used; `None` keeps
    /// the crate's present absolute choice. The civil rewrite re-encodes a
    /// record the application saved with a relative owner chunk, and the
    /// chunk is part of the bytes the captures prove.
    #[cfg(feature = "civil")]
    #[expect(clippy::too_many_arguments, reason = "one argument per field of the object header it writes, plus the body writer")]
    pub(crate) fn encode_civil_object_with_owner_form(
        &mut self,
        type_code: i16,
        handle: Handle,
        owner: Handle,
        reactors: &[Handle],
        xdictionary: &Option<Handle>,
        owner_form: Option<HandleRefForm>,
        body: impl FnOnce(&mut DwgMergedWriter),
    ) -> (Vec<u8>, i64) {
        self.write_common_non_entity_data_owner_formed(
            type_code,
            handle,
            owner,
            reactors,
            xdictionary,
            Vec::new(),
            owner_form,
        );
        body(&mut self.writer);
        self.finish_aec_record()
    }

    fn finish_aec_record(&mut self) -> (Vec<u8>, i64) {
        let raw = self.writer.merge();
        let handle_bits = raw.len() as i64 * 8 - self.writer.handle_start_bits();
        self.writer.reset();
        self.pending_type_code = None;
        (raw, handle_bits)
    }
}

#[cfg(test)]
mod reference_form_tests {
    use crate::document::CadDocument;
    use crate::io::dwg::dwg_stream_readers::object_reader::{
        entities::read_proxy_payload_formed, DwgObjectReader,
    };
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// The guarded application-saved capture stages, when the environment
    /// points at their folder; the tests skip when it does not (no
    /// captured bytes are committed).
    fn cap_dir() -> Option<std::path::PathBuf> {
        let dir = std::env::var_os("OWNERREF_CAP_DIR")?;
        let dir = std::path::PathBuf::from(dir);
        dir.is_dir().then_some(dir)
    }

    fn read_stage(path: &std::path::Path) -> CadDocument {
        let mut doc = DwgReader::from_file(path).unwrap().read().unwrap();
        doc.version = DxfVersion::AC1032;
        doc
    }

    /// The Arch objects' raw record bytes and handle-stream bit lengths,
    /// sorted by handle so the comparison is stable.
    fn aec_object_records(doc: &CadDocument) -> Vec<(u64, String, Vec<u8>, i64)> {
        let mut records: Vec<(u64, String, Vec<u8>, i64)> = doc
            .objects
            .iter()
            .filter_map(|(handle, value)| match value.toolset_record() {
                Some((_, a)) if a.raw_dwg_data.is_some() => Some((
                    handle.value(),
                    a.dxf_name.clone(),
                    a.raw_dwg_data.clone().unwrap(),
                    a.raw_dwg_handle_bits,
                )),
                _ => None,
            })
            .collect();
        records.sort_by_key(|entry| entry.0);
        records
    }

    fn write_back(doc: &CadDocument, stage_index: usize) -> CadDocument {
        let test = std::thread::current().name().unwrap_or("t").replace("::", "_");
        let path = std::env::temp_dir().join(format!(
            "ownerref_form_{}_{test}_{stage_index}.dwg",
            std::process::id()
        ));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = read_stage(&path);
        std::fs::remove_file(&path).unwrap();
        back
    }

    /// Names the first differing byte and a small window around it, so the
    /// failing chunk is in the test output on disk, not guessed from
    /// memory. The comparison is strict: the record's final partial byte
    /// carries its own pad through the re-encode
    /// ([`final_pad_bits`]/[`DwgMergedWriter::set_final_pad`]), so a
    /// written-back record matches its captured stage byte for byte
    /// where the crate claimed byte-for-byte parity; any differing byte
    /// is a failure, returned as a description.
    fn raw_mismatch(handle: u64, written: &[u8], written_bits: i64, captured: &[u8], captured_bits: i64) -> Option<String> {
        if written == captured && written_bits == captured_bits {
            return None;
        }
        if written_bits != captured_bits {
            return Some(format!(
                "record {handle:X}: the written handle-stream length {written_bits} differs from the captured stage's {captured_bits}"
            ));
        }
        if written.len() != captured.len() {
            return Some(format!(
                "record {handle:X}: the written record length {} differs from the captured stage's {}",
                written.len(),
                captured.len()
            ));
        }
        let differing: Vec<usize> = (0..written.len())
            .filter(|&index| written[index] != captured[index])
            .collect();
        let first = differing[0];
        let lo = first.saturating_sub(2);
        let hi = (first + 6).min(written.len());
        let hex = |slice: &[u8]| -> String { slice.iter().map(|byte| format!("{byte:02x}")).collect() };
        Some(format!(
            "record {handle:X}: the written record differs from the captured stage at byte {first} (bytes {lo}..{hi}: written {} vs captured {})",
            hex(&written[lo..hi]),
            hex(&captured[lo..hi])
        ))
    }

    /// A record written back unchanged re-encodes byte for byte: every
    /// reference keeps the form the file used. The application's saves keep
    /// a relative owner reference (code 0xC) on records the crate's writer
    /// used to re-encode in the absolute form (code 4), the same resolved
    /// owner in different bytes. Skipped unless `OWNERREF_CAP_DIR` names
    /// the guarded capture folder.
    #[test]
    fn a_written_back_record_keeps_its_reference_forms() {
        let Some(dir) = cap_dir() else { return };
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("dwg"))
            .collect();
        paths.sort();
        let mut stages = 0;
        let mut compared = 0;
        let mut mismatches = Vec::new();
        for path in paths {
            let captured = read_stage(&path);
            let records = aec_object_records(&captured);
            if records.is_empty() {
                continue;
            }
            stages += 1;
            let back = write_back(&captured, stages);
            let written = aec_object_records(&back);
            let name = path.file_name().unwrap().to_string_lossy();
            if written.len() != records.len() {
                mismatches.push(format!(
                    "{name}: the written file's Arch record count {} differs from the stage's {}",
                    written.len(),
                    records.len()
                ));
                continue;
            }
            for ((handle, _, raw, bits), (whandle, _, wraw, wbits)) in records.iter().zip(written.iter()) {
                if handle != whandle {
                    mismatches.push(format!("{name}: the written file's record set differs from the stage"));
                    continue;
                }
                compared += 1;
                if let Some(mismatch) = raw_mismatch(*handle, wraw, *wbits, raw, *bits) {
                    mismatches.push(format!("{name}: {mismatch}"));
                }
            }
        }
        assert!(stages > 0, "no stage with Arch records found under {}", dir.display());
        assert!(compared > 0, "no Arch record was compared across {stages} stages");
        assert!(
            mismatches.is_empty(),
            "{} of {compared} written-back records differ from their captured stages (first {}):\n{}",
            mismatches.len(),
            mismatches.len().min(200),
            mismatches.iter().take(200).cloned().collect::<Vec<_>>().join("\n")
        );
    }

    /// The reference forms the stages carry, per record: the owner chunk's
    /// code and payload width at the head of the handle stream, and how
    /// many of the class body's references use a relative code. Diagnostic
    /// for the lane's field map; runs only with `OWNERREF_CAP_DIR` set.
    #[test]
    #[ignore = "diagnostic: run with OWNERREF_CAP_DIR set to list the captured reference forms"]
    fn list_the_captured_reference_forms() {
        let Some(dir) = cap_dir() else { return };
        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("dwg"))
            .collect();
        paths.sort();
        for path in paths {
            let doc = read_stage(&path);
            let records = aec_object_records(&doc);
            let name = path.file_name().unwrap().to_string_lossy();
            for (handle, dxf_name, raw, handle_bits) in records {
                let objects = match DwgObjectReader::new(Vec::new(), doc.version, Default::default()) {
                    Ok(objects) => objects,
                    Err(_) => continue,
                };
                let Ok((_, mut reader)) = objects.read_raw_record(&raw, handle_bits) else {
                    continue;
                };
                let (common, owner_form) =
                    objects.read_common_non_entity_data_formed(&mut reader, 0);
                let Ok(_) = reader.check_error() else {
                    continue;
                };
                let (_, _, references, forms) =
                    read_proxy_payload_formed(&mut reader, common.common.handle);
                let relative_body = forms.iter().filter(|form| matches!(form, Some(f) if matches!(f.code, 0x6 | 0x8 | 0xA | 0xC))).count();
                let owner = match owner_form {
                    Some(form) => format!("code {} bytes {}", form.code, form.byte_count),
                    None => "uncarried".to_string(),
                };
                println!(
                    "{name} {:X} {dxf_name} own={:X} owner_val={:X} owner[{owner}] bodyrefs={} relative_bodyrefs={relative_body}",
                    handle,
                    common.common.handle,
                    common.owner_handle,
                    references.len(),
                );
            }
        }
    }
}
