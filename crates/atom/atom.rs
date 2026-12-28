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
}

impl Atom {
    pub fn is_concrete(self) -> bool {
        !matches!(self, Self::Uninit)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BuiltinType {
    Type,
    I32,
    Bool,
}
