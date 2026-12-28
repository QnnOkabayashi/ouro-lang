use std::num::NonZero;
use std::range::Range;

use ouro_index_vec::IndexVec;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: u32,
    pub align: NonZero<u32>,
}

impl Layout {
    pub const ZERO: Self = Self::new(0, 1);

    pub const fn new(size: u32, align: u32) -> Self {
        assert!(align.is_power_of_two());
        Self {
            size,
            align: NonZero::new(align).expect("power of two is non-zero"),
        }
    }

    pub fn append(self, field: Self) -> (Self, u32) {
        let offset = self.size.next_multiple_of(field.align.get());
        (
            Self {
                size: offset + field.size,
                align: self.align.max(field.align),
            },
            offset,
        )
    }

    pub fn union(self, variant: Self) -> Self {
        Self {
            size: self.size.max(variant.size),
            align: self.align.max(variant.align),
        }
    }

    pub fn pad(self) -> Self {
        Self {
            size: self.size.next_multiple_of(self.align.get()),
            align: self.align,
        }
    }
}

#[derive(Debug, Default)]
pub struct Shapes {
    pub shapes: IndexVec<ShapeId, Shape>,
    pub members: IndexVec<ShapeMemberId, ShapeMember>,
}

impl Shapes {
    pub fn push_primitive(&mut self, layout: Layout) -> ShapeId {
        self.shapes.push(Shape {
            layout,
            kind: ShapeKind::Primitive,
        })
    }

    pub fn push_product(&mut self, fields: &[ShapeId]) -> ShapeId {
        let mut layout = Layout::ZERO;
        let members = self.members.extend(fields.iter().map(|&field| {
            let (next_layout, byte_off) = layout.append(self.shapes[field].layout);
            layout = next_layout;
            ShapeMember {
                byte_off,
                shape: field,
            }
        }));
        self.shapes.push(Shape {
            layout: layout.pad(),
            kind: ShapeKind::Product(members),
        })
    }

    pub fn push_union(&mut self, variants: &[ShapeId]) -> ShapeId {
        let mut layout = Layout::ZERO;
        let members = self.members.extend(variants.iter().map(|&variant| {
            layout = layout.union(self.shapes[variant].layout);
            ShapeMember {
                byte_off: 0,
                shape: variant,
            }
        }));
        self.shapes.push(Shape {
            layout: layout.pad(),
            kind: ShapeKind::Union(members),
        })
    }
}

ouro_index_vec::define_index_type! {
    pub struct ShapeId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layout: Layout,
    pub kind: ShapeKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Primitive,
    Product(Range<ShapeMemberId>),
    Union(Range<ShapeMemberId>),
}

ouro_index_vec::define_index_type! {
    pub struct ShapeMemberId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ShapeMember {
    pub byte_off: u32,
    pub shape: ShapeId,
}
