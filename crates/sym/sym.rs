use atom::{Atom, AtomId};
use index_vec::IndexVec;
use layout::SymId;
use shape::{ShapeId, ShapeKind, Shapes, Value};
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

    pub fn push_atom(&mut self, shapes: &Shapes, shape: ShapeId, atom: Atom) -> Frozen {
        assert_eq!(
            shapes.shapes[shape].kind,
            ShapeKind::Atom,
            "push_atom requires an atom shape",
        );
        assert_ne!(atom, Atom::Uninit, "push_atom requires an initialized atom");
        let start = self.frozen.push(atom);
        Frozen { shape, start }
    }

    pub fn push_vars(&mut self, shapes: &Shapes, shape: ShapeId) -> Frozen {
        assert!(
            !matches!(shapes.shapes[shape].kind, ShapeKind::Union(_)),
            "push_vars cannot create untagged union shape",
        );
        let count = shapes.shapes[shape].atom_count;
        let start = self.frozen.next_idx();
        for _ in 0..count.to_usize() {
            let sym = self.push_var();
            self.frozen.push(Atom::Sym(sym));
        }
        Frozen { shape, start }
    }

    pub fn read_atom(&self, shapes: &Shapes, value: Frozen) -> Option<Atom> {
        (shapes.shapes[value.shape].kind == ShapeKind::Atom).then(|| self.frozen[value.start])
    }

    pub fn thaw(&self, shapes: &Shapes, values: &mut Values, dst: Value<AtomId>, src: Frozen) {
        let src_atoms = shapes.slice_atoms(&self.frozen, src);
        let dst_atoms = values.value_atoms_mut(shapes, dst);
        assert_eq!(
            dst_atoms.len(),
            src_atoms.len(),
            "thaw requires matching atom counts",
        );
        dst_atoms.copy_from_slice(src_atoms);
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
