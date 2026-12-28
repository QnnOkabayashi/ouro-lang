use std::range::Range;

use index_vec::IndexVec;
use layout::{ByteExprs, ByteLayout, Bytes, SymId};

#[derive(Debug, Default)]
pub struct Shapes {
    pub shapes: IndexVec<ShapeId, Shape>,
    pub members: IndexVec<ShapeMemberId, ShapeMember>,
    pub byte_exprs: ByteExprs,
}

impl Shapes {
    pub fn push_primitive(&mut self, layout: ByteLayout) -> ShapeId {
        self.shapes.push(Shape {
            layout,
            kind: ShapeKind::Primitive,
        })
    }

    pub fn push_symbolic(&mut self, sym: SymId) -> ShapeId {
        self.shapes.push(Shape {
            layout: self.byte_exprs.sym_layout(sym),
            kind: ShapeKind::Symbolic(sym),
        })
    }

    pub fn push_product(&mut self, fields: &[ShapeId]) -> ShapeId {
        let mut layout = ByteLayout::ZERO;
        let members = self.members.extend(fields.iter().map(|&field| {
            let (next_layout, byte_off) = self.byte_exprs.append(layout, self.shapes[field].layout);
            layout = next_layout;
            ShapeMember {
                byte_off,
                shape: field,
            }
        }));
        self.shapes.push(Shape {
            layout: self.byte_exprs.pad(layout),
            kind: ShapeKind::Product(members),
        })
    }

    pub fn push_union(&mut self, variants: &[ShapeId]) -> ShapeId {
        let mut layout = ByteLayout::ZERO;
        let members = self.members.extend(variants.iter().map(|&variant| {
            layout = self.byte_exprs.union(layout, self.shapes[variant].layout);
            ShapeMember {
                byte_off: Bytes::Const(0),
                shape: variant,
            }
        }));
        self.shapes.push(Shape {
            layout: self.byte_exprs.pad(layout),
            kind: ShapeKind::Union(members),
        })
    }
}

index_vec::define_index_type! {
    pub struct ShapeId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layout: ByteLayout,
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
    pub byte_off: Bytes,
    pub shape: ShapeId,
}
