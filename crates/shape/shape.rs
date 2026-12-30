use std::range::Range;

use index_vec::{Delta, Idx, IndexVec};
use layout::SymId;
use resolve::ItemId;

index_vec::define_index_type! {
    pub struct AtomId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Atom {
    Uninit,
    Bool(bool),
    I32(i32),
    Type(BuiltinType),
    Item(ItemId),
    Sym(SymId),
}

impl Atom {
    pub fn is_concrete(self) -> bool {
        !matches!(self, Self::Uninit | Self::Sym(_))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuiltinType {
    Type,
    I32,
    Bool,
}

#[derive(Debug, Default)]
pub struct Shapes {
    pub shapes: IndexVec<ShapeId, Shape>,
    pub members: IndexVec<ShapeMemberId, ShapeMember>,
}

impl Shapes {
    pub fn push_atom(&mut self) -> ShapeId {
        self.shapes.push(Shape {
            atom_count: Delta::ONE,
            kind: ShapeKind::Atom,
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

    pub fn slice_atoms<'a, I: Idx>(
        &self,
        atoms: &'a IndexVec<I, Atom>,
        value: Value<I>,
    ) -> &'a [Atom] {
        let end =
            I::from_usize(value.start.index() + self.shapes[value.shape].atom_count.to_usize());
        &atoms[value.start..end]
    }

    pub fn slice_atoms_mut<'a, I: Idx>(
        &self,
        atoms: &'a mut IndexVec<I, Atom>,
        value: Value<I>,
    ) -> &'a mut [Atom] {
        let end =
            I::from_usize(value.start.index() + self.shapes[value.shape].atom_count.to_usize());
        &mut atoms[value.start..end]
    }

    pub fn extend_atoms<Src: Idx, Dst: Idx>(
        &self,
        src: &IndexVec<Src, Atom>,
        dst: &mut IndexVec<Dst, Atom>,
        value: Value<Src>,
    ) -> Value<Dst> {
        let start = dst.extend_from_slice(self.slice_atoms(src, value)).start;
        Value {
            shape: value.shape,
            start,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Value<I> {
    pub shape: ShapeId,
    pub start: I,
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
    Atom,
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
