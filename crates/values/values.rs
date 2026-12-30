use atom::{Atom, AtomId, BuiltinType};
use index_vec::{Delta, IndexVec, MaxOr};
use resolve::ItemId;
use shape::{ShapeId, ShapeKind, ShapeMemberId, Shapes, Value};

#[derive(Debug, Default)]
pub struct Values {
    pub atoms: IndexVec<AtomId, Atom>,
    pub places: IndexVec<PlaceId, Place>,
}

impl Values {
    pub fn alloc_frame(&mut self, shapes: &Shapes, shape: ShapeId) -> PlaceId {
        let count = shapes.shapes[shape].atom_count;
        let start = self.atoms.extend_n(Atom::Uninit, count).start;
        self.places.push(Place {
            value: Value { shape, start },
            parent: MaxOr::max(),
            member_off: Delta::ZERO,
        })
    }

    pub fn free_frame(&mut self, root_id: PlaceId) {
        let root = self.places[root_id];
        debug_assert!(root.parent().is_none(), "free_frame requires a root place");
        self.atoms.truncate(root.value.start);
        self.places.truncate(root_id);
    }

    pub fn project(
        &mut self,
        shapes: &Shapes,
        parent_id: PlaceId,
        member_off: Delta<ShapeMemberId>,
    ) -> PlaceId {
        let parent_value = self.places[parent_id].value;
        let members = match shapes.shapes[parent_value.shape].kind {
            ShapeKind::Product(members) | ShapeKind::Union(members) => members,
            ShapeKind::Atom => {
                unreachable!("project requires a product or union shape")
            }
        };
        debug_assert!(
            members.start + member_off < members.end,
            "member_off out of bounds for shape",
        );
        let member = shapes.members[members.start + member_off];
        self.places.push(Place {
            value: Value {
                shape: member.shape,
                start: parent_value.start + member.atom_off,
            },
            parent: MaxOr::new(parent_id),
            member_off,
        })
    }

    pub fn write_atom(&mut self, shapes: &Shapes, place_id: PlaceId, val: Atom) {
        let value = self.places[place_id].value;
        debug_assert_eq!(
            shapes.shapes[value.shape].kind,
            ShapeKind::Atom,
            "write_atom requires an atom shape",
        );
        self.atoms[value.start] = val;
    }

    pub fn copy_place(&mut self, shapes: &Shapes, dst_id: PlaceId, src_id: PlaceId) {
        if dst_id == src_id {
            return;
        }
        let dst = self.places[dst_id].value;
        let src = self.places[src_id].value;
        let count = shapes.shapes[src.shape].atom_count;
        debug_assert_eq!(
            shapes.shapes[dst.shape].atom_count, count,
            "copy_place requires matching atom counts",
        );
        self.atoms
            .copy_within(src.start..src.start + count, dst.start);
    }

    pub fn place_atoms(&self, shapes: &Shapes, place_id: PlaceId) -> &[Atom] {
        shapes.slice_atoms(&self.atoms, self.places[place_id].value)
    }

    pub fn place_atoms_mut(&mut self, shapes: &Shapes, place_id: PlaceId) -> &mut [Atom] {
        shapes.slice_atoms_mut(&mut self.atoms, self.places[place_id].value)
    }

    pub fn read_atom(&self, shapes: &Shapes, place_id: PlaceId) -> Option<Atom> {
        let value = self.places[place_id].value;
        (shapes.shapes[value.shape].kind == ShapeKind::Atom).then(|| self.atoms[value.start])
    }

    pub fn read_bool(&self, shapes: &Shapes, place_id: PlaceId) -> Option<bool> {
        match self.read_atom(shapes, place_id)? {
            Atom::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn read_i32(&self, shapes: &Shapes, place_id: PlaceId) -> Option<i32> {
        match self.read_atom(shapes, place_id)? {
            Atom::I32(n) => Some(n),
            _ => None,
        }
    }

    pub fn read_builtin_type(&self, shapes: &Shapes, place_id: PlaceId) -> Option<BuiltinType> {
        match self.read_atom(shapes, place_id)? {
            Atom::Type(ty) => Some(ty),
            _ => None,
        }
    }

    pub fn read_item(&self, shapes: &Shapes, place_id: PlaceId) -> Option<ItemId> {
        match self.read_atom(shapes, place_id)? {
            Atom::Item(item) => Some(item),
            _ => None,
        }
    }

    pub fn is_concrete(&self, shapes: &Shapes, place_id: PlaceId) -> bool {
        self.place_atoms(shapes, place_id)
            .iter()
            .all(|a| a.is_concrete())
    }
}

index_vec::define_index_type! {
    pub struct PlaceId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub value: Value<AtomId>,
    parent: MaxOr<PlaceId>,
    member_off: Delta<ShapeMemberId>,
}

impl Place {
    pub fn parent(self) -> Option<(PlaceId, Delta<ShapeMemberId>)> {
        self.parent.into_non_max().map(|p| (p, self.member_off))
    }
}
