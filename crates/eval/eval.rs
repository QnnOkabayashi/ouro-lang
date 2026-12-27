use std::range::Range;

use index_vec::{Delta, IndexVec};
use layout::SymId;

#[derive(Debug, Default)]
pub struct Shapes {
    pub shapes: IndexVec<ShapeId, Shape>,
    pub members: IndexVec<ShapeMemberId, ShapeMember>,
}

impl Shapes {
    pub fn push_primitive(&mut self) -> ShapeId {
        self.shapes.push(Shape {
            atom_count: Delta::ONE,
            kind: ShapeKind::Primitive,
        })
    }

    pub fn push_symbolic(&mut self, sym: SymId) -> ShapeId {
        self.shapes.push(Shape {
            atom_count: Delta::ONE,
            kind: ShapeKind::Symbolic(sym),
        })
    }

    pub fn push_product(&mut self, fields: &[ShapeId]) -> ShapeId {
        let mut atom_count = Delta::ZERO;
        let members = self.members.extend(fields.iter().map(|&field| {
            let atom_off = atom_count;
            atom_count += self.shapes[field].atom_count;
            ShapeMember {
                atom_off,
                shape: field,
            }
        }));
        self.shapes.push(Shape {
            atom_count,
            kind: ShapeKind::Product(members),
        })
    }

    pub fn push_union(&mut self, variants: &[ShapeId]) -> ShapeId {
        let mut atom_count = Delta::ZERO;
        let members = self.members.extend(variants.iter().map(|&variant| {
            atom_count = atom_count.max(self.shapes[variant].atom_count);
            ShapeMember {
                atom_off: Delta::ZERO,
                shape: variant,
            }
        }));
        self.shapes.push(Shape {
            atom_count,
            kind: ShapeKind::Union(members),
        })
    }
}

index_vec::define_index_type! {
    pub struct ShapeId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub atom_count: Delta<AtomId>,
    pub kind: ShapeKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Primitive,
    Symbolic(SymId),
    Product(Range<ShapeMemberId>),
    Union(Range<ShapeMemberId>),
}

index_vec::define_index_type! {
    pub struct ShapeMemberId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ShapeMember {
    pub atom_off: Delta<AtomId>,
    pub shape: ShapeId,
}

index_vec::define_index_type! {
    pub struct AtomId = u32;
}
