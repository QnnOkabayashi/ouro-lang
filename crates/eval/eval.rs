use std::range::Range;

use atom::Atom;
use index_vec::{Delta, IndexVec};
use shape::{ShapeId, ShapeMemberId, Shapes};

#[derive(Debug, Default)]
pub struct Program {
    pub shapes: Shapes,
    pub fns: IndexVec<FnId, FnDef>,
    pub insts: IndexVec<InstId, Inst>,
}

impl Program {
    pub fn push_fn(
        &mut self,
        frame_shape: ShapeId,
        frame_place_count: Delta<FramePlaceId>,
        insts: &[Inst],
    ) -> FnId {
        debug_assert!(
            frame_place_count >= Delta::ONE,
            "fn must have at least 1 frame place for its frame",
        );
        let insts = self.insts.extend_from_slice(insts);
        self.fns.push(FnDef {
            frame_shape,
            frame_place_count,
            insts,
        })
    }
}

index_vec::define_index_type! {
    pub struct FnId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FnDef {
    pub frame_shape: ShapeId,
    pub frame_place_count: Delta<FramePlaceId>,
    pub insts: Range<InstId>,
}

index_vec::define_index_type! {
    pub struct InstId = u32;
}

index_vec::define_index_type! {
    pub struct FramePlaceId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Inst {
    Project {
        dst: Delta<FramePlaceId>,
        parent: Delta<FramePlaceId>,
        member_off: Delta<ShapeMemberId>,
    },
    WriteAtom {
        dst: Delta<FramePlaceId>,
        val: Atom,
    },
    Copy {
        dst: Delta<FramePlaceId>,
        src: Delta<FramePlaceId>,
    },
    Call {
        frame: Delta<FramePlaceId>,
        callee: FnId,
        ret_dst: Delta<FramePlaceId>,
    },
    Return {
        src: Delta<FramePlaceId>,
    },
}
