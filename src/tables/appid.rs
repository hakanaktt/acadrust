//! Application ID table entry

use super::TableEntry;
use crate::types::Handle;
use std::borrow::Cow;

/// An application ID table entry (for extended data)
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AppId {
    /// Unique handle
    pub handle: Handle,
    /// Application name
    pub name: String,
    /// Externally dependent (DXF group 70 bit 16).
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_dependent: bool,
    /// The external reference was resolved (DXF group 70 bit 32).
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_resolved: bool,
    /// Referenced on the last edit (DXF group 70 bit 64).
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_reference: bool,
    /// External block record, or NULL when local or unavailable.
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_block_record_handle: Handle,
}

impl AppId {
    /// Create a new application ID
    pub fn new(name: impl Into<String>) -> Self {
        AppId {
            handle: Handle::NULL,
            name: name.into(),
            xref_dependent: false,
            xref_resolved: false,
            xref_reference: false,
            xref_block_record_handle: Handle::NULL,
        }
    }

    /// A qualified name can outlive its xref. Keep separators between
    /// nonempty components so REF|TAG cannot become the local REFTAG.
    pub(crate) fn file_name(&self) -> Cow<'_, str> {
        fn forbidden(c: char) -> bool {
            c.is_control()
                || matches!(
                    c,
                    '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | ',' | '=' | '`'
                )
        }

        let mut name = Cow::Borrowed(self.name.as_str());
        if name.contains(forbidden) {
            name.to_mut().retain(|c| !forbidden(c));
        }
        if name.starts_with('|') || name.ends_with('|') || name.contains("||") {
            name.to_mut().retain(|c| c != '|');
        }
        name
    }

    /// Create the standard "ACAD" application ID
    pub fn acad() -> Self {
        Self::new("ACAD")
    }
}

impl TableEntry for AppId {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn set_handle(&mut self, handle: Handle) {
        self.handle = handle;
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }

    fn is_standard(&self) -> bool {
        self.name == "ACAD"
    }
}
