use shape::{Atom, Atoms, ShapeId, ShapeKind, Shapes, Value};

#[derive(Debug, Default)]
pub struct Stack {
    pub atoms: Atoms<Self>,
}

impl Stack {
    pub fn alloc_frame(&mut self, shapes: &Shapes, shape: ShapeId) -> Value<Self> {
        let count = shapes.shapes[shape].atom_count;
        let start = self.atoms.raw.extend_n(Atom::Uninit, count).start;
        Value::new(shape, start)
    }

    pub fn free_frame(&mut self, shapes: &Shapes, root: Value<Self>) {
        assert_eq!(
            root.start + shapes.shapes[root.shape].atom_count,
            self.atoms.raw.next_idx(),
            "free_frame must free the top frame in LIFO order",
        );
        self.atoms.raw.truncate(root.start);
    }

    pub fn write_atom(&mut self, shapes: &Shapes, value: Value<Self>, val: Atom) {
        assert_eq!(
            shapes.shapes[value.shape].kind,
            ShapeKind::Atom,
            "write_atom requires an atom shape",
        );
        self.atoms.raw[value.start] = val;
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
            .raw
            .copy_within(src.start..src.start + count, dst.start);
    }
}
