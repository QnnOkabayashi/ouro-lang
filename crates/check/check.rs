use std::slice::Iter;

use eval::{FnId, FramePlaceId, Inst, Program};
use index_vec::{Delta, IndexVec};
use parse_types::{Node, Nodes};
use resolve::{ItemId, Ref, RefTarget, Resolve};
use shape::{ShapeId, ShapeMemberId};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TopoOrder {
    pub order: Vec<ItemId>,
    pub cycles: Vec<ItemId>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum State {
    Unvisited,
    Visiting,
    VisitingCyclic,
    Done,
    Failed,
}

struct Frame<'a> {
    item: ItemId,
    refs: Iter<'a, Ref>,
    blocked: bool,
}

struct TopoSorter<'a> {
    resolve: &'a Resolve,
    state: IndexVec<ItemId, State>,
    stack: Vec<Frame<'a>>,
    out: TopoOrder,
}

impl<'a> TopoSorter<'a> {
    fn push(&mut self, item: ItemId) {
        self.state[item] = State::Visiting;
        self.stack.push(Frame {
            item,
            refs: self.resolve.refs[self.resolve.items[item].refs].iter(),
            blocked: false,
        });
    }

    fn finish(&mut self) {
        let finished = self.stack.pop().expect("active frame");
        let item = finished.item;
        let failed = self.state[item] == State::VisitingCyclic || finished.blocked;
        if failed {
            self.state[item] = State::Failed;
            if let Some(parent) = self.stack.last_mut() {
                parent.blocked = true;
            }
        } else {
            self.state[item] = State::Done;
            self.out.order.push(item);
        }
    }

    fn mark_cycle(&mut self, target: ItemId) {
        for active in self.stack.iter().rev() {
            if self.state[active.item] == State::Visiting {
                self.state[active.item] = State::VisitingCyclic;
                self.out.cycles.push(active.item);
            }
            if active.item == target {
                break;
            }
        }
    }

    fn visit(&mut self, root: ItemId) {
        self.push(root);
        while let Some(frame) = self.stack.last_mut() {
            let Some(r) = frame.refs.next() else {
                self.finish();
                continue;
            };
            let RefTarget::Item { item: dep, .. } = r.target else {
                continue;
            };
            match self.state[dep] {
                State::Unvisited => self.push(dep),
                State::Visiting | State::VisitingCyclic => self.mark_cycle(dep),
                State::Done => {}
                State::Failed => frame.blocked = true,
            }
        }
    }
}

pub fn topo_sort(resolve: &Resolve) -> TopoOrder {
    let mut sorter = TopoSorter {
        resolve,
        state: IndexVec::from_elem(State::Unvisited, resolve.items.len()),
        stack: Vec::new(),
        out: TopoOrder::default(),
    };
    for root in resolve.items.indices() {
        if sorter.state[root] == State::Unvisited {
            sorter.visit(root);
        }
    }
    sorter.out
}

const FRAME_PLACE: Delta<FramePlaceId> = Delta::ZERO;
const RET_MEMBER: Delta<ShapeMemberId> = Delta::ZERO;

#[derive(Default)]
struct FnBuilder {
    frame_fields: IndexVec<Delta<ShapeMemberId>, ShapeId>,
    insts: Vec<Inst>,
    next_place: Delta<FramePlaceId>,
}

impl FnBuilder {
    fn reset(&mut self) {
        self.frame_fields.clear();
        self.insts.clear();
        self.next_place = FRAME_PLACE + Delta::ONE;
        self.frame_fields.push(ShapeId::from_raw(0));
    }

    fn emit_project(
        &mut self,
        parent: Delta<FramePlaceId>,
        member_off: Delta<ShapeMemberId>,
    ) -> Delta<FramePlaceId> {
        let dst = self.next_place;
        self.next_place += Delta::ONE;
        self.insts.push(Inst::Project {
            dst,
            parent,
            member_off,
        });
        dst
    }

    fn finish(
        &mut self,
        ret_shape: ShapeId,
        ret_src: Option<Delta<FramePlaceId>>,
        program: &mut Program,
    ) -> FnId {
        self.frame_fields[RET_MEMBER] = ret_shape;
        let frame_shape = program.shapes.push_product(&self.frame_fields[..]);
        let src = ret_src.unwrap_or_else(|| self.emit_project(FRAME_PLACE, RET_MEMBER));
        self.insts.push(Inst::Return { src });
        program.push_fn(frame_shape, self.next_place, &self.insts)
    }
}

#[derive(Debug, Default)]
pub struct Check {
    pub program: Program,
    pub items: IndexVec<ItemId, CheckedItem>,
    pub errors: Vec<CheckError>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CheckedItem {
    Unchecked,
    Fn(FnSig),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    pub ret_ty: FnId,
    pub body: FnId,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    Cycle(ItemId),
}

struct Checker<'a> {
    nodes: &'a Nodes,
    resolve: &'a Resolve,
    builder: FnBuilder,
    unit_shape: ShapeId,
    out: Check,
}

impl<'a> Checker<'a> {
    fn check_fn(&mut self, item: ItemId) {
        let item_data = self.resolve.items[item];
        self.builder.reset();

        let mut ret_ty_fn: Option<FnId> = None;
        for &node in &self.nodes.nodes[item_data.nodes] {
            match node {
                Node::FnBodyBegin => {
                    ret_ty_fn = Some(self.builder.finish(
                        self.unit_shape,
                        None,
                        &mut self.out.program,
                    ));
                    self.builder.reset();
                }
                Node::FnBodyEnd => {
                    let body_fn = self
                        .builder
                        .finish(self.unit_shape, None, &mut self.out.program);
                    self.out.items[item] = CheckedItem::Fn(FnSig {
                        ret_ty: ret_ty_fn.expect("ret_ty built at FnBodyBegin"),
                        body: body_fn,
                    });
                    break;
                }
                _ => {}
            }
        }
    }
}

pub fn check(nodes: &Nodes, resolve: &Resolve) -> Check {
    let mut program = Program::default();
    let unit_shape = program.shapes.push_product(&[]);
    let topo = topo_sort(resolve);

    let mut checker = Checker {
        nodes,
        resolve,
        builder: FnBuilder::default(),
        unit_shape,
        out: Check {
            program,
            items: IndexVec::from_elem(CheckedItem::Unchecked, resolve.items.len()),
            errors: topo.cycles.into_iter().map(CheckError::Cycle).collect(),
        },
    };

    for item in topo.order {
        if nodes.nodes[resolve.items[item].nodes.start] == Node::FnIdent {
            checker.check_fn(item);
        }
    }

    checker.out
}
