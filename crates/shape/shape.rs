use std::fmt;
use std::marker::PhantomData;
use std::range::Range;

use index_vec::{Delta, IndexSlice, IndexVec};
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

    pub fn product_members(
        &self,
        shape: ShapeId,
    ) -> &IndexSlice<Delta<ShapeMemberId>, ShapeMember> {
        let ShapeKind::Product(members) = self.shapes[shape].kind else {
            unreachable!("product_members requires a product shape");
        };
        &self.members[members]
    }

    pub fn project<O>(&self, value: Value<O>, member_off: Delta<ShapeMemberId>) -> Value<O> {
        let members = match self.shapes[value.shape].kind {
            ShapeKind::Product(members) | ShapeKind::Union(members) => members,
            ShapeKind::Atom => unreachable!("project requires a product or union shape"),
        };
        let member = self.members[members][member_off];
        Value::new(member.shape, value.start + member.atom_off)
    }

    pub fn range<O>(&self, value: Value<O>) -> Range<AtomId> {
        (value.start..value.start + self.shapes[value.shape].atom_count).into()
    }
}

pub struct Atoms<Owner> {
    pub raw: IndexVec<AtomId, Atom>,
    _owner: PhantomData<fn() -> Owner>,
}

impl<O> Atoms<O> {
    pub fn new() -> Self {
        Self {
            raw: IndexVec::new(),
            _owner: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn slice(&self, shapes: &Shapes, value: Value<O>) -> &[Atom] {
        self.raw[shapes.range(value)].as_slice()
    }

    pub fn slice_mut(&mut self, shapes: &Shapes, value: Value<O>) -> &mut [Atom] {
        self.raw[shapes.range(value)].as_mut_slice()
    }

    pub fn read_atom(&self, shapes: &Shapes, value: Value<O>) -> Option<Atom> {
        (shapes.shapes[value.shape].kind == ShapeKind::Atom).then(|| self.raw[value.start])
    }

    pub fn read_bool(&self, shapes: &Shapes, value: Value<O>) -> Option<bool> {
        match self.read_atom(shapes, value)? {
            Atom::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn read_i32(&self, shapes: &Shapes, value: Value<O>) -> Option<i32> {
        match self.read_atom(shapes, value)? {
            Atom::I32(n) => Some(n),
            _ => None,
        }
    }

    pub fn read_builtin_type(&self, shapes: &Shapes, value: Value<O>) -> Option<BuiltinType> {
        match self.read_atom(shapes, value)? {
            Atom::Type(ty) => Some(ty),
            _ => None,
        }
    }

    pub fn is_concrete(&self, shapes: &Shapes, value: Value<O>) -> bool {
        self.slice(shapes, value).iter().all(|a| a.is_concrete())
    }

    pub fn push_from<Src>(
        &mut self,
        shapes: &Shapes,
        src: &Atoms<Src>,
        value: Value<Src>,
    ) -> Value<O> {
        let start = self.raw.extend_from_slice(src.slice(shapes, value)).start;
        Value::new(value.shape, start)
    }

    pub fn push_product(
        &mut self,
        shapes: &Shapes,
        shape: ShapeId,
        fields: impl IntoIterator<Item = Value<O>>,
    ) -> Value<O> {
        let members = shapes.product_members(shape);
        let start = self
            .raw
            .extend_n(Atom::Uninit, shapes.shapes[shape].atom_count)
            .start;
        let mut count = 0;
        for (i, field) in fields.into_iter().enumerate() {
            let member = members[Delta::from_usize(i)];
            assert_eq!(
                field.shape, member.shape,
                "push_product field shape must match product member",
            );
            let field_atoms = shapes.shapes[field.shape].atom_count;
            self.raw.copy_within(
                field.start..field.start + field_atoms,
                start + member.atom_off,
            );
            count += 1;
        }
        assert_eq!(
            count,
            members.len(),
            "push_product field count must match product shape",
        );
        Value::new(shape, start)
    }

    pub fn copy_from<Src>(
        &mut self,
        shapes: &Shapes,
        dst_val: Value<O>,
        src: &Atoms<Src>,
        src_val: Value<Src>,
    ) {
        let src_atoms = src.slice(shapes, src_val);
        let dst_atoms = self.slice_mut(shapes, dst_val);
        assert_eq!(
            dst_atoms.len(),
            src_atoms.len(),
            "copy_from requires matching atom counts",
        );
        dst_atoms.copy_from_slice(src_atoms);
    }
}

impl<O> Default for Atoms<O> {
    fn default() -> Self {
        Self::new()
    }
}

impl<O> fmt::Debug for Atoms<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

pub struct Value<Owner> {
    pub shape: ShapeId,
    pub start: AtomId,
    _owner: PhantomData<fn() -> Owner>,
}

impl<O> Value<O> {
    pub const fn new(shape: ShapeId, start: AtomId) -> Self {
        Self {
            shape,
            start,
            _owner: PhantomData,
        }
    }
}

impl<O> Copy for Value<O> {}

impl<O> Clone for Value<O> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<O> PartialEq for Value<O> {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape && self.start == other.start
    }
}

impl<O> Eq for Value<O> {}

impl<O> fmt::Debug for Value<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Value")
            .field("shape", &self.shape)
            .field("start", &self.start)
            .finish()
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
