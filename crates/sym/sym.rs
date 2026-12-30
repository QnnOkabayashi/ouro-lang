use index_vec::{IndexVec, RangeIter};
use layout::SymId;
use shape::{Atom, Atoms, ShapeId, ShapeKind, Shapes, Value};
use stack::Stack;

#[derive(Debug, Default)]
pub struct Syms {
    pub syms: IndexVec<SymId, Sym>,
    pub frozen: Atoms<Self>,
}

impl Syms {
    pub fn push_var(&mut self) -> SymId {
        self.syms.push(Sym::Var)
    }

    pub fn push_atom(&mut self, shapes: &Shapes, shape: ShapeId, atom: Atom) -> Value<Self> {
        assert_eq!(
            shapes.shapes[shape].kind,
            ShapeKind::Atom,
            "push_atom requires an atom shape",
        );
        assert_ne!(atom, Atom::Uninit, "push_atom requires an initialized atom");
        let start = self.frozen.atoms.push(atom);
        Value::new(shape, start)
    }

    pub fn push_vars(&mut self, shapes: &Shapes, shape: ShapeId) -> Value<Self> {
        assert!(
            !matches!(shapes.shapes[shape].kind, ShapeKind::Union(_)),
            "push_vars cannot create untagged union shape",
        );
        let count = shapes.shapes[shape].atom_count.to_usize();
        let syms = self.syms.extend(std::iter::repeat_n(Sym::Var, count));
        let start = self
            .frozen
            .atoms
            .extend(RangeIter(syms).map(Atom::Sym))
            .start;
        Value::new(shape, start)
    }

    pub fn read_atom(&self, shapes: &Shapes, value: Value<Self>) -> Option<Atom> {
        self.frozen.read_atom(shapes, value)
    }

    pub fn thaw(&self, shapes: &Shapes, stack: &mut Stack, dst: Value<Stack>, src: Value<Self>) {
        self.frozen.copy_into(shapes, &mut stack.atoms, dst, src);
    }

    pub fn freeze(&mut self, shapes: &Shapes, stack: &Stack, value: Value<Stack>) -> Value<Self> {
        assert!(
            !matches!(shapes.shapes[value.shape].kind, ShapeKind::Union(_)),
            "freeze cannot visit untagged union shape",
        );
        assert!(
            stack
                .value_atoms(shapes, value)
                .iter()
                .all(|a| *a != Atom::Uninit),
            "freeze requires initialized atoms",
        );
        stack.atoms.copy_to(shapes, &mut self.frozen, value)
    }

    pub fn clear(&mut self) {
        self.syms.clear();
        self.frozen.atoms.clear();
    }

    pub fn eq(&self, shapes: &Shapes, a: Value<Self>, b: Value<Self>) -> bool {
        if a == b {
            return true;
        }
        match (shapes.shapes[a.shape].kind, shapes.shapes[b.shape].kind) {
            (ShapeKind::Product(_), ShapeKind::Product(_)) if a.shape != b.shape => return false,
            (ShapeKind::Product(_), ShapeKind::Product(_)) | (ShapeKind::Atom, ShapeKind::Atom) => {
            }
            _ => return false,
        }
        let a_atoms = self.frozen.slice(shapes, a);
        let b_atoms = self.frozen.slice(shapes, b);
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
