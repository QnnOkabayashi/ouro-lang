use index_vec::IndexVec;
use layout::SymId;

#[derive(Debug, Default)]
pub struct Syms {
    pub syms: IndexVec<SymId, Sym>,
}

impl Syms {
    pub fn push_var(&mut self) -> SymId {
        self.syms.push(Sym::Var)
    }

    pub fn clear(&mut self) {
        self.syms.clear();
    }

    pub fn eq_sym(&self, a: SymId, b: SymId) -> bool {
        a == b
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sym {
    Var,
}
