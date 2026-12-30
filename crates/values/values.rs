use atom::{Atom, AtomId, BuiltinType};
use index_vec::{Delta, IndexVec};
use resolve::ItemId;
use shape::{ShapeId, ShapeKind, ShapeMemberId, Shapes, Value};

#[derive(Debug, Default)]
pub struct Values {
    pub atoms: IndexVec<AtomId, Atom>,
}

impl Values {
    pub fn alloc_frame(&mut self, shapes: &Shapes, shape: ShapeId) -> Value<AtomId> {
        let count = shapes.shapes[shape].atom_count;
        let start = self.atoms.extend_n(Atom::Uninit, count).start;
        Value { shape, start }
    }

    pub fn free_frame(&mut self, shapes: &Shapes, root: Value<AtomId>) {
        assert_eq!(
            root.start + shapes.shapes[root.shape].atom_count,
            self.atoms.next_idx(),
            "free_frame must free the top frame in LIFO order",
        );
        self.atoms.truncate(root.start);
    }

    pub fn project(
        &self,
        shapes: &Shapes,
        value: Value<AtomId>,
        member_off: Delta<ShapeMemberId>,
    ) -> Value<AtomId> {
        let members = match shapes.shapes[value.shape].kind {
            ShapeKind::Product(members) | ShapeKind::Union(members) => members,
            ShapeKind::Atom => unreachable!("project requires a product or union shape"),
        };
        assert!(
            member_off < members.end - members.start,
            "member_off out of bounds for shape",
        );
        let member = shapes.members[members.start + member_off];
        Value {
            shape: member.shape,
            start: value.start + member.atom_off,
        }
    }

    pub fn write_atom(&mut self, shapes: &Shapes, value: Value<AtomId>, val: Atom) {
        assert_eq!(
            shapes.shapes[value.shape].kind,
            ShapeKind::Atom,
            "write_atom requires an atom shape",
        );
        self.atoms[value.start] = val;
    }

    pub fn copy(&mut self, shapes: &Shapes, dst: Value<AtomId>, src: Value<AtomId>) {
        if dst == src {
            return;
        }
        let count = shapes.shapes[src.shape].atom_count;
        assert_eq!(
            shapes.shapes[dst.shape].atom_count, count,
            "copy requires matching atom counts",
        );
        self.atoms
            .copy_within(src.start..src.start + count, dst.start);
    }

    pub fn value_atoms<'a>(&'a self, shapes: &Shapes, value: Value<AtomId>) -> &'a [Atom] {
        shapes.slice_atoms(&self.atoms, value)
    }

    pub fn value_atoms_mut<'a>(
        &'a mut self,
        shapes: &Shapes,
        value: Value<AtomId>,
    ) -> &'a mut [Atom] {
        shapes.slice_atoms_mut(&mut self.atoms, value)
    }

    pub fn read_atom(&self, shapes: &Shapes, value: Value<AtomId>) -> Option<Atom> {
        (shapes.shapes[value.shape].kind == ShapeKind::Atom).then(|| self.atoms[value.start])
    }

    pub fn read_bool(&self, shapes: &Shapes, value: Value<AtomId>) -> Option<bool> {
        match self.read_atom(shapes, value)? {
            Atom::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn read_i32(&self, shapes: &Shapes, value: Value<AtomId>) -> Option<i32> {
        match self.read_atom(shapes, value)? {
            Atom::I32(n) => Some(n),
            _ => None,
        }
    }

    pub fn read_builtin_type(&self, shapes: &Shapes, value: Value<AtomId>) -> Option<BuiltinType> {
        match self.read_atom(shapes, value)? {
            Atom::Type(ty) => Some(ty),
            _ => None,
        }
    }

    pub fn read_item(&self, shapes: &Shapes, value: Value<AtomId>) -> Option<ItemId> {
        match self.read_atom(shapes, value)? {
            Atom::Item(item) => Some(item),
            _ => None,
        }
    }

    pub fn is_concrete(&self, shapes: &Shapes, value: Value<AtomId>) -> bool {
        self.value_atoms(shapes, value)
            .iter()
            .all(|a| a.is_concrete())
    }
}
