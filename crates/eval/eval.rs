use std::range::Range;

use index_vec::IndexVec;
use layout::SymId;

#[derive(Debug, Default)]
pub struct Shapes {
    pub shapes: IndexVec<ShapeId, Shape>,
    pub members: IndexVec<ShapeMemberId, ShapeMember>,
}

impl Shapes {
    pub fn push_primitive(&mut self) -> ShapeId {
        self.shapes.push(Shape {
            kind: ShapeKind::Primitive,
        })
    }

    pub fn push_symbolic(&mut self, sym: SymId) -> ShapeId {
        self.shapes.push(Shape {
            kind: ShapeKind::Symbolic(sym),
        })
    }

    pub fn push_product(&mut self, fields: &[ShapeId]) -> ShapeId {
        let members = self
            .members
            .extend(fields.iter().map(|&shape| ShapeMember { shape }));
        self.shapes.push(Shape {
            kind: ShapeKind::Product(members),
        })
    }

    pub fn push_union(&mut self, variants: &[ShapeId]) -> ShapeId {
        let members = self
            .members
            .extend(variants.iter().map(|&shape| ShapeMember { shape }));
        self.shapes.push(Shape {
            kind: ShapeKind::Union(members),
        })
    }
}

index_vec::define_index_type! {
    pub struct ShapeId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Shape {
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
    pub shape: ShapeId,
}
