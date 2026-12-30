use index_vec::Delta;
use resolve::ItemId;
use shape::{Atom, Atoms, BuiltinType, ShapeId, ShapeKind, ShapeMemberId, Shapes, Value};

#[derive(Debug, Default)]
pub struct Stack {
    pub atoms: Atoms<Self>,
}

impl Stack {
    pub fn alloc_frame(&mut self, shapes: &Shapes, shape: ShapeId) -> Value<Self> {
        let count = shapes.shapes[shape].atom_count;
        let start = self.atoms.atoms.extend_n(Atom::Uninit, count).start;
        Value::new(shape, start)
    }

    pub fn free_frame(&mut self, shapes: &Shapes, root: Value<Self>) {
        assert_eq!(
            root.start + shapes.shapes[root.shape].atom_count,
            self.atoms.atoms.next_idx(),
            "free_frame must free the top frame in LIFO order",
        );
        self.atoms.atoms.truncate(root.start);
    }

    pub fn project(
        &self,
        shapes: &Shapes,
        value: Value<Self>,
        member_off: Delta<ShapeMemberId>,
    ) -> Value<Self> {
        shapes.project(value, member_off)
    }

    pub fn write_atom(&mut self, shapes: &Shapes, value: Value<Self>, val: Atom) {
        assert_eq!(
            shapes.shapes[value.shape].kind,
            ShapeKind::Atom,
            "write_atom requires an atom shape",
        );
        self.atoms.atoms[value.start] = val;
    }

    pub fn copy(&mut self, shapes: &Shapes, dst: Value<Self>, src: Value<Self>) {
        if dst == src {
            return;
        }
        let count = shapes.shapes[src.shape].atom_count;
        assert_eq!(
            shapes.shapes[dst.shape].atom_count, count,
            "copy requires matching atom counts",
        );
        self.atoms
            .atoms
            .copy_within(src.start..src.start + count, dst.start);
    }

    pub fn value_atoms<'a>(&'a self, shapes: &Shapes, value: Value<Self>) -> &'a [Atom] {
        self.atoms.slice(shapes, value)
    }

    pub fn value_atoms_mut<'a>(
        &'a mut self,
        shapes: &Shapes,
        value: Value<Self>,
    ) -> &'a mut [Atom] {
        self.atoms.slice_mut(shapes, value)
    }

    pub fn read_atom(&self, shapes: &Shapes, value: Value<Self>) -> Option<Atom> {
        self.atoms.read_atom(shapes, value)
    }

    pub fn read_bool(&self, shapes: &Shapes, value: Value<Self>) -> Option<bool> {
        match self.read_atom(shapes, value)? {
            Atom::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn read_i32(&self, shapes: &Shapes, value: Value<Self>) -> Option<i32> {
        match self.read_atom(shapes, value)? {
            Atom::I32(n) => Some(n),
            _ => None,
        }
    }

    pub fn read_builtin_type(&self, shapes: &Shapes, value: Value<Self>) -> Option<BuiltinType> {
        match self.read_atom(shapes, value)? {
            Atom::Type(ty) => Some(ty),
            _ => None,
        }
    }

    pub fn read_item(&self, shapes: &Shapes, value: Value<Self>) -> Option<ItemId> {
        match self.read_atom(shapes, value)? {
            Atom::Item(item) => Some(item),
            _ => None,
        }
    }

    pub fn is_concrete(&self, shapes: &Shapes, value: Value<Self>) -> bool {
        self.value_atoms(shapes, value)
            .iter()
            .all(|a| a.is_concrete())
    }
}
