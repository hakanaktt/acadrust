//! Split one closed solid mesh into members along axis-aligned planes.
//!
//! Some product drawings hold parts that move separately as one fused solid:
//! the modeller united them, so faces where they touched or overlapped are
//! gone. This cuts the mesh with planes, caps every cut so each piece is
//! closed, hands each piece to a member, and rejoins the pieces of one member
//! by dropping the cap pairs between them.

use crate::types::Vector3;

/// The plane `p[axis] == at` (axis 0 = x, 1 = y, 2 = z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisPlane {
    pub axis: usize,
    pub at: f64,
}

/// One closed piece after all cuts, before it is given to a member.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub triangles: usize,
    pub volume: f64,
}

impl MeshPiece {
    /// Centre of the bounding box.
    pub fn centre(&self) -> [f64; 3] {
        [0, 1, 2].map(|k| (self.min[k] + self.max[k]) / 2.0)
    }
}

/// Topology and size of a triangle list, with corners welded on exact
/// position.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshCheck {
    pub triangles: usize,
    /// Edges used by one triangle only.
    pub open_edges: usize,
    /// Edges used by more than two triangles.
    pub nonmanifold_edges: usize,
    /// Edges used twice but walked the same way both times (flipped winding).
    pub inconsistent_edges: usize,
    /// Signed volume, positive for outward winding.
    pub volume: f64,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// Members, each a triangle list with one normal per corner.
#[derive(Debug, Clone, Default)]
pub struct SplitMembers {
    pub members: Vec<(Vec<Vector3>, Vec<Vector3>)>,
    /// Every piece and the member it went to.
    pub pieces: Vec<(MeshPiece, usize)>,
    /// Coincident opposite triangle pairs removed inside members.
    pub cancelled_pairs: usize,
    /// Open edges found off the cutting planes (the input was not closed).
    pub stray_edges: usize,
}

pub fn check_mesh(_triangles: &[Vector3]) -> MeshCheck {
    MeshCheck::default()
}

pub fn split_into_members(
    _triangles: &[Vector3],
    _normals: &[Vector3],
    _planes: &[AxisPlane],
    members: usize,
    _tolerance: f64,
    _assign: &mut dyn FnMut(&MeshPiece) -> usize,
) -> SplitMembers {
    SplitMembers {
        members: vec![(Vec::new(), Vec::new()); members],
        ..SplitMembers::default()
    }
}
