use atom::{Atom, AtomId};
use index_vec::IndexVec;
use layout::SymId;
use shape::{ShapeKind, Shapes, Value};
use values::Values;

#[derive(Debug, Default)]
pub struct Syms {
    pub syms: IndexVec<SymId, Sym>,
    pub frozen: IndexVec<FrozenAtomId, Atom>,
}

impl Syms {
    pub fn push_var(&mut self) -> SymId {
        self.syms.push(Sym::Var)
    }

    pub fn write_var(&mut self, shapes: &Shapes, values: &mut Values, value: Value<AtomId>) {
        for atom in values.value_atoms_mut(shapes, value) {
            *atom = Atom::Sym(self.push_var());
        }
    }

    pub fn freeze(&mut self, shapes: &Shapes, values: &Values, value: Value<AtomId>) -> Frozen {
        assert!(
            !matches!(shapes.shapes[value.shape].kind, ShapeKind::Union(_)),
            "freeze cannot visit untagged union shape",
        );
        assert!(
            values
                .value_atoms(shapes, value)
                .iter()
                .all(|a| *a != Atom::Uninit),
            "freeze requires initialized atoms",
        );
        shapes.extend_atoms(&values.atoms, &mut self.frozen, value)
    }

    pub fn clear(&mut self) {
        self.syms.clear();
        self.frozen.clear();
    }

    pub fn eq(&self, shapes: &Shapes, a: Frozen, b: Frozen) -> bool {
        if a == b {
            return true;
        }
        match (shapes.shapes[a.shape].kind, shapes.shapes[b.shape].kind) {
            (ShapeKind::Product(_), ShapeKind::Product(_)) if a.shape != b.shape => return false,
            (ShapeKind::Product(_), ShapeKind::Product(_)) | (ShapeKind::Atom, ShapeKind::Atom) => {
            }
            _ => return false,
        }
        let a_atoms = shapes.slice_atoms(&self.frozen, a);
        let b_atoms = shapes.slice_atoms(&self.frozen, b);
        a_atoms.iter().zip(b_atoms).all(|(&x, &y)| match (x, y) {
            (Atom::Sym(s1), Atom::Sym(s2)) => self.eq_sym(s1, s2),
            _ => x == y,
        })
    }

    pub fn eq_sym(&self, a: SymId, b: SymId) -> bool {
        a == b
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sym {
    Var,
}

index_vec::define_index_type! {
    pub struct FrozenAtomId = u32;
}

pub type Frozen = Value<FrozenAtomId>;
