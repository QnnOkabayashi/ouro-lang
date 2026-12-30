use std::range::Range;

use atom::Atom;
use index_vec::{Delta, IndexVec, MaxOr, RangeIter};
use shape::{ShapeId, ShapeMemberId, Shapes};
use values::{Place, PlaceId, Values};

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
        ret_shape: ShapeId,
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
            ret_shape,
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
    pub ret_shape: ShapeId,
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

#[derive(Debug, Default)]
pub struct Evaluator {
    frame_places: IndexVec<FramePlaceId, MaxOr<PlaceId>>,
    frames: Vec<CallFrame>,
}

#[derive(Debug)]
struct CallFrame {
    pc: RangeIter<InstId>,
    frame_places_base: FramePlaceId,
    ret_dst: PlaceId,
    places_base: PlaceId,
}

impl Evaluator {
    fn frame_place(&self, base: FramePlaceId, off: Delta<FramePlaceId>) -> PlaceId {
        self.frame_places[base + off]
            .into_non_max()
            .expect("uninitialized frame place")
    }

    fn push_frame(
        &mut self,
        fn_def: FnDef,
        places: &IndexVec<PlaceId, Place>,
        frame_place: PlaceId,
        ret_dst: PlaceId,
        places_base: PlaceId,
    ) {
        debug_assert_eq!(
            places[frame_place].value.shape, fn_def.frame_shape,
            "frame place shape must match fn frame_shape",
        );
        debug_assert_eq!(
            places[ret_dst].value.shape, fn_def.ret_shape,
            "ret_dst shape must match fn ret_shape",
        );
        let frame_places_base = self
            .frame_places
            .extend_n(MaxOr::max(), fn_def.frame_place_count)
            .start;
        self.frame_places[frame_places_base] = MaxOr::new(frame_place);
        self.frames.push(CallFrame {
            pc: RangeIter(fn_def.insts),
            frame_places_base,
            ret_dst,
            places_base,
        });
    }

    pub fn eval(
        &mut self,
        program: &Program,
        values: &mut Values,
        entry: FnId,
        root_frame: PlaceId,
        ret_dst: PlaceId,
    ) {
        self.frame_places.clear();
        self.frames.clear();
        self.push_frame(
            program.fns[entry],
            &values.places,
            root_frame,
            ret_dst,
            values.places.next_idx(),
        );

        while let Some(frame) = self.frames.last_mut() {
            let inst_id = frame
                .pc
                .next()
                .expect("function fell off end without Return");
            let inst = program.insts[inst_id];
            let base = frame.frame_places_base;

            match inst {
                Inst::Project {
                    dst,
                    parent,
                    member_off,
                } => {
                    let parent_id = self.frame_place(base, parent);
                    let projected = values.project(&program.shapes, parent_id, member_off);
                    self.frame_places[base + dst] = MaxOr::new(projected);
                }
                Inst::WriteAtom { dst, val } => {
                    values.write_atom(&program.shapes, self.frame_place(base, dst), val);
                }
                Inst::Copy { dst, src } => {
                    values.copy_place(
                        &program.shapes,
                        self.frame_place(base, dst),
                        self.frame_place(base, src),
                    );
                }
                Inst::Call {
                    frame: callee_slot,
                    callee,
                    ret_dst,
                } => {
                    let callee_place = self.frame_place(base, callee_slot);
                    let ret_dst = self.frame_place(base, ret_dst);
                    debug_assert!(
                        ret_dst < callee_place,
                        "Call ret_dst must outlive callee frame",
                    );
                    self.push_frame(
                        program.fns[callee],
                        &values.places,
                        callee_place,
                        ret_dst,
                        callee_place,
                    );
                }
                Inst::Return { src } => {
                    let src_place = self.frame_place(base, src);
                    let frame = self.frames.pop().expect("active call frame");
                    values.copy_place(&program.shapes, frame.ret_dst, src_place);
                    self.frame_places.truncate(frame.frame_places_base);
                    values.places.truncate(frame.places_base);
                }
            }
        }
    }
}
