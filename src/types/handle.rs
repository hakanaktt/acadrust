//! Handle type for CAD objects
//!
//! Handles are unique 64-bit identifiers for all CAD objects in a document.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU64;

/// A unique identifier for CAD objects
///
/// Handles are 64-bit unsigned integers that uniquely identify
/// objects within a CAD document. Handle 0 is reserved and invalid.
///
/// `Option<Handle>` takes 8 bytes, as `Handle` does.
// Equality can be derived, since each stored number stands for one value, and
// has to be for `Handle::NULL` to work as a pattern. The number, its order and
// its hash are those of `value()`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "SerdeHandle", into = "SerdeHandle"))]
pub struct Handle(
    /// The value XOR [`Handle::RESERVED`], so that zero, which `Option` uses
    /// for `None`, stands for the reserved value and not for the null handle.
    NonZeroU64,
);

/// The form `Handle` is serialized in: a newtype of the plain value.
#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename = "Handle")]
struct SerdeHandle(u64);

#[cfg(feature = "serde")]
impl From<SerdeHandle> for Handle {
    fn from(handle: SerdeHandle) -> Self {
        Handle::new(handle.0)
    }
}

#[cfg(feature = "serde")]
impl From<Handle> for SerdeHandle {
    fn from(handle: Handle) -> Self {
        SerdeHandle(handle.value())
    }
}

impl Handle {
    /// The one value a handle cannot hold.
    ///
    /// An arbitrary number, away from those in use: drawings count up from 1,
    /// a damaged reference often reads as -1 (`u64::MAX`), and programs take
    /// the top of the range, or mark its high bits, for keys of their own.
    pub(crate) const RESERVED: u64 = 0x5C9D_E1B7_A3F2_468B;

    /// The null/invalid handle (0)
    pub const NULL: Handle = match NonZeroU64::new(Self::RESERVED) {
        Some(stored) => Handle(stored),
        None => panic!("the reserved value is not zero"),
    };

    /// Create a new handle from a u64 value
    ///
    /// Every value is kept but one, `0x5C9D_E1B7_A3F2_468B`, which gives
    /// [`Handle::NULL`].
    #[inline]
    pub const fn new(value: u64) -> Self {
        match NonZeroU64::new(value ^ Self::RESERVED) {
            Some(stored) => Handle(stored),
            None => Handle::NULL,
        }
    }

    /// Get the raw u64 value
    #[inline]
    pub const fn value(&self) -> u64 {
        self.0.get() ^ Self::RESERVED
    }

    /// Check if this is a null/invalid handle
    #[inline]
    pub const fn is_null(&self) -> bool {
        self.value() == 0
    }

    /// Check if this is a valid handle
    #[inline]
    pub const fn is_valid(&self) -> bool {
        self.value() != 0
    }
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Handle").field(&self.value()).finish()
    }
}

impl Ord for Handle {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.value().cmp(&other.value())
    }
}

impl PartialOrd for Handle {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Hash for Handle {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value().hash(state);
    }
}

impl Default for Handle {
    fn default() -> Self {
        Handle::NULL
    }
}

impl From<u64> for Handle {
    fn from(value: u64) -> Self {
        Handle::new(value)
    }
}

impl From<Handle> for u64 {
    fn from(handle: Handle) -> Self {
        handle.value()
    }
}

impl fmt::Display for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#X}", self.value())
    }
}

impl fmt::LowerHex for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::LowerHex::fmt(&self.value(), f)
    }
}

impl fmt::UpperHex for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::UpperHex::fmt(&self.value(), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_handle_creation() {
        let handle = Handle::new(0x1234);
        assert_eq!(handle.value(), 0x1234);
    }

    #[test]
    fn test_null_handle() {
        let null = Handle::NULL;
        assert!(null.is_null());
        assert!(!null.is_valid());
        assert_eq!(null.value(), 0);
    }

    #[test]
    fn test_valid_handle() {
        let handle = Handle::new(42);
        assert!(!handle.is_null());
        assert!(handle.is_valid());
    }

    #[test]
    fn test_handle_display() {
        let handle = Handle::new(0xABCD);
        assert_eq!(format!("{}", handle), "0xABCD");
        assert_eq!(format!("{:x}", handle), "abcd");
        assert_eq!(format!("{:X}", handle), "ABCD");
    }

    #[test]
    fn test_handle_conversion() {
        let value: u64 = 12345;
        let handle: Handle = value.into();
        let back: u64 = handle.into();
        assert_eq!(value, back);
    }

    #[test]
    fn test_handle_ordering() {
        let h1 = Handle::new(100);
        let h2 = Handle::new(200);
        assert!(h1 < h2);
        assert!(h2 > h1);
    }

    /// Values a reader, a sort rank or a caller's own keys can hold: both ends
    /// of the range and both sides of every power of two.
    fn edge_values() -> Vec<u64> {
        let mut values = vec![0, u64::MAX - 1, u64::MAX];
        for bit in 0..u64::BITS {
            let power = 1u64 << bit;
            values.extend([power - 1, power, power + 1, !power]);
        }
        values.sort_unstable();
        values.dedup();
        values
    }

    #[test]
    fn an_optional_handle_is_as_small_as_a_handle() {
        assert_eq!(size_of::<Handle>(), 8);
        assert_eq!(size_of::<Option<Handle>>(), 8);
    }

    #[test]
    fn every_edge_value_round_trips() {
        for value in edge_values() {
            let handle = Handle::new(value);
            assert_eq!(handle.value(), value);
            assert_eq!(u64::from(Handle::from(value)), value);
            assert_eq!(handle.is_null(), value == 0);
            assert_eq!(handle.is_valid(), value != 0);
            assert_eq!(handle == Handle::NULL, value == 0);
            assert_eq!(Some(handle).map(|handle| handle.value()), Some(value));
        }
        assert_eq!(Handle::default(), Handle::new(0));
    }

    proptest::proptest! {
        #[test]
        fn any_value_round_trips(value: u64) {
            proptest::prop_assume!(value != Handle::RESERVED);
            proptest::prop_assert_eq!(Handle::new(value).value(), value);
            let optional = Some(Handle::new(value));
            proptest::prop_assert!(optional.is_some_and(|handle| handle.value() == value));
        }

        #[test]
        fn any_two_handles_compare_as_their_values(a: u64, b: u64) {
            proptest::prop_assert_eq!(Handle::new(a).cmp(&Handle::new(b)), a.cmp(&b));
            proptest::prop_assert_eq!(Handle::new(a) == Handle::new(b), a == b);
        }
    }

    /// The null handle and an absent one stay two things.
    #[test]
    fn a_null_handle_is_not_none() {
        assert_ne!(Some(Handle::NULL), None);
        assert!(Some(Handle::NULL).is_some_and(|handle| handle.is_null()));
    }

    /// The reserved value reads as the null handle, and its neighbours are
    /// handles like any other.
    #[test]
    fn the_reserved_value_reads_as_null() {
        assert_eq!(Handle::new(Handle::RESERVED), Handle::NULL);
        for value in [Handle::RESERVED - 1, Handle::RESERVED + 1, !Handle::RESERVED] {
            assert_eq!(Handle::new(value).value(), value);
        }
    }

    /// Drawing order and `in_key_order` rely on handles sorting as numbers.
    #[test]
    fn handles_sort_and_hash_as_their_values() {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

        let hasher = BuildHasherDefault::<DefaultHasher>::default();
        let values = edge_values();
        let mut handles: Vec<_> = values.iter().rev().map(|value| Handle::new(*value)).collect();
        handles.sort_unstable();
        assert!(handles.iter().map(Handle::value).eq(values.iter().copied()));
        assert!(None < Some(Handle::NULL));
        for value in values {
            assert_eq!(hasher.hash_one(Handle::new(value)), hasher.hash_one(value));
        }
    }

    #[test]
    fn debug_shows_the_value() {
        assert_eq!(format!("{:?}", Handle::new(0x1234)), "Handle(4660)");
        assert_eq!(format!("{:x?}", Some(Handle::new(0xAB))), "Some(Handle(ab))");
        assert_eq!(format!("{:?}", Handle::NULL), "Handle(0)");
    }

    /// A constant handle can stand in a pattern.
    #[test]
    fn a_handle_constant_is_a_pattern() {
        const FIRST: Handle = Handle::new(1);
        assert!(matches!(Handle::new(0), Handle::NULL));
        assert!(matches!(Some(Handle::new(1)), Some(FIRST)));
        assert!(!matches!(Handle::new(2), Handle::NULL | FIRST));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_keeps_the_plain_value() {
        use std::collections::BTreeMap;

        for value in edge_values() {
            let handle = Handle::new(value);
            let json = serde_json::to_string(&handle).unwrap();
            assert_eq!(json, value.to_string());
            assert_eq!(serde_json::from_str::<Handle>(&json).unwrap(), handle);
            let json = serde_json::to_string(&BTreeMap::from([(handle, Some(handle))])).unwrap();
            assert_eq!(json, format!("{{\"{value}\":{value}}}"));
            let map: BTreeMap<Handle, Option<Handle>> = serde_json::from_str(&json).unwrap();
            assert_eq!(map, BTreeMap::from([(handle, Some(handle))]));
        }
        assert_eq!(serde_json::to_string(&None::<Handle>).unwrap(), "null");
        assert_eq!(serde_json::from_str::<Option<Handle>>("null").unwrap(), None);
    }
}
