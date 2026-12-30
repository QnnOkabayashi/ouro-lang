use std::range::Range;

use atom::{Atom, AtomId};
use index_vec::{Delta, IndexVec, RangeIter};
use shape::{ShapeId, Shapes};
use values::{PlaceId, Values};

#[derive(Debug, Default)]
pub struct Program {
    pub shapes: Shapes,
    pub fns: IndexVec<FnId, FnDef>,
    pub insts: IndexVec<InstId, Inst>,
}

impl Program {
    pub fn push_fn(&mut self, frame_shape: ShapeId, ret_shape: ShapeId, insts: &[Inst]) -> FnId {
        let insts = self.insts.extend_from_slice(insts);
        self.fns.push(FnDef {
            frame_shape,
            ret_shape,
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
    pub insts: Range<InstId>,
}

index_vec::define_index_type! {
    pub struct InstId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Inst {
    WriteAtom {
        dst: Delta<AtomId>,
        val: Atom,
    },
    Copy {
        dst: Delta<AtomId>,
        src: Delta<AtomId>,
        count: Delta<AtomId>,
    },
    Call {
        frame: Delta<AtomId>,
        callee: FnId,
        ret_dst: Delta<AtomId>,
    },
    Return {
        src: Delta<AtomId>,
    },
}

#[derive(Debug, Default)]
pub struct Evaluator {
    frames: Vec<CallFrame>,
}

#[derive(Debug)]
struct CallFrame {
    pc: RangeIter<InstId>,
    frame_base: AtomId,
    frame_count: Delta<AtomId>,
    ret_dst: AtomId,
    ret_count: Delta<AtomId>,
}

impl Evaluator {
    fn frame(program: &Program, fn_id: FnId, frame_base: AtomId, ret_dst: AtomId) -> CallFrame {
        let fn_def = program.fns[fn_id];
        CallFrame {
            pc: RangeIter(fn_def.insts),
            frame_base,
            frame_count: program.shapes.shapes[fn_def.frame_shape].atom_count,
            ret_dst,
            ret_count: program.shapes.shapes[fn_def.ret_shape].atom_count,
        }
    }

    pub fn eval(
        &mut self,
        program: &Program,
        values: &mut Values,
        entry: FnId,
        root_frame: PlaceId,
        ret_dst: PlaceId,
    ) {
        let entry_def = program.fns[entry];
        let root = values.places[root_frame].value;
        let out = values.places[ret_dst].value;
        assert_eq!(
            root.shape, entry_def.frame_shape,
            "frame place shape must match fn frame_shape",
        );
        assert_eq!(
            out.shape, entry_def.ret_shape,
            "ret_dst shape must match fn ret_shape",
        );

        self.frames.clear();
        let mut active = Self::frame(program, entry, root.start, out.start);

        loop {
            let inst_id = active
                .pc
                .next()
                .expect("function fell off end without Return");
            match program.insts[inst_id] {
                Inst::WriteAtom { dst, val } => {
                    assert!(dst < active.frame_count, "WriteAtom dst out of frame");
                    values.atoms[active.frame_base + dst] = val;
                }
                Inst::Copy { dst, src, count } => {
                    assert!(
                        src + count <= active.frame_count && dst + count <= active.frame_count,
                        "Copy range out of frame",
                    );
                    let s = active.frame_base + src;
                    let d = active.frame_base + dst;
                    if s != d && count != Delta::ZERO {
                        values.atoms.copy_within(s..s + count, d);
                    }
                }
                Inst::Call {
                    frame,
                    callee,
                    ret_dst,
                } => {
                    let callee_base = active.frame_base + frame;
                    let callee_ret = active.frame_base + ret_dst;
                    let next = Self::frame(program, callee, callee_base, callee_ret);
                    assert!(
                        frame + next.frame_count <= active.frame_count
                            && ret_dst + next.ret_count <= active.frame_count,
                        "Call range out of frame",
                    );
                    assert!(
                        ret_dst + next.ret_count <= frame || frame + next.frame_count <= ret_dst,
                        "Call ret_dst overlaps callee frame",
                    );
                    self.frames.push(active);
                    active = next;
                }
                Inst::Return { src } => {
                    assert!(
                        src + active.ret_count <= active.frame_count,
                        "Return src out of frame",
                    );
                    let s = active.frame_base + src;
                    if s != active.ret_dst && active.ret_count != Delta::ZERO {
                        values
                            .atoms
                            .copy_within(s..s + active.ret_count, active.ret_dst);
                    }
                    let Some(caller) = self.frames.pop() else {
                        break;
                    };
                    active = caller;
                }
            }
        }
    }
}
