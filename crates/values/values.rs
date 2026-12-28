use atom::{Atom, AtomId};
use index_vec::{Delta, IndexVec, MaxOr};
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
        let member = shapes.members[members][member_off.to_usize()];
        self.places.push(Place {
            value: Value {
                shape: member.shape,
                start: parent_value.start + member.atom_off,
            },
            parent: MaxOr::new(parent_id),
            member_off,
        })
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
