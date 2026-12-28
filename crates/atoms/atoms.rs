use std::range::Range;

use index_vec::{Delta, IndexVec};
use resolve::ItemId;

#[derive(Debug, Default)]
pub struct Atoms {
    pub atoms: IndexVec<AtomId, Atom>,
}

impl Atoms {
    pub fn alloc(&mut self, count: Delta<AtomId>) -> Range<AtomId> {
        self.atoms
            .extend(std::iter::repeat_n(Atom::Uninit, count.to_usize()))
    }
}

index_vec::define_index_type! {
    pub struct AtomId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Atom {
    Uninit,
    Bool(bool),
    I32(u32),
    Type(BuiltinType),
    Item(ItemId),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuiltinType {
    Type,
    I32,
    Bool,
}
