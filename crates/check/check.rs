use std::range::Range;
use std::slice::Iter;

use atom::{Atom, BuiltinType};
use eval::{Evaluator, FnId, FramePlaceId, Inst, Program};
use index_vec::{Delta, Idx, IndexVec, MaxOr, RangeIter};
use parse_types::{Node, NodeId, NodeSource, Nodes};
use resolve::{ItemId, Ref, RefTarget, Resolve};
use shape::{ShapeId, ShapeMemberId, Value};
use sym::{Frozen, FrozenAtomId, Syms};
use tokenize_types::ByteSpans;
use values::{PlaceId, Values};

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

fn param_member(idx: usize) -> Delta<ShapeMemberId> {
    Delta::from_raw(idx as u32)
}
fn retain_backwards<T: Copy>(slice: &mut [T], mut keep: impl FnMut(&mut T) -> bool) -> &mut [T] {
    let mut write = slice.len();
    for read in (0..slice.len()).rev() {
        let mut item = slice[read];
        if keep(&mut item) {
            write -= 1;
            slice[write] = item;
        }
    }
    &mut slice[write..]
}

#[derive(Default)]
struct Liveness {
    place_map: IndexVec<Delta<FramePlaceId>, MaxOr<Delta<FramePlaceId>>>,
    next: Delta<FramePlaceId>,
}

impl Liveness {
    fn reset(&mut self, place_count: Delta<FramePlaceId>) {
        self.place_map.clear();
        self.place_map
            .extend_n(MaxOr::max(), Delta::from_raw(place_count.raw()));
        self.place_map[FRAME_PLACE] = MaxOr::new(FRAME_PLACE);
        self.next = FRAME_PLACE + Delta::ONE;
    }

    fn mark(&mut self, fp: Delta<FramePlaceId>) -> Delta<FramePlaceId> {
        if let Some(mapped) = self.get(fp) {
            return mapped;
        }
        let mapped = self.next;
        self.next += Delta::ONE;
        self.place_map[fp] = MaxOr::new(mapped);
        mapped
    }

    fn get(&self, fp: Delta<FramePlaceId>) -> Option<Delta<FramePlaceId>> {
        self.place_map[fp].into_non_max()
    }

    fn compact<'a>(
        &mut self,
        insts: &'a mut [Inst],
        place_count: Delta<FramePlaceId>,
    ) -> &'a [Inst] {
        self.reset(place_count);

        retain_backwards(insts, |inst| match inst {
            Inst::Return { src } => {
                *src = self.mark(*src);
                true
            }
            Inst::Call { .. } => todo!("Inst::Call liveness"),
            Inst::WriteAtom { dst, .. } => {
                let Some(mapped) = self.get(*dst) else {
                    return false;
                };
                *dst = mapped;
                true
            }
            Inst::Copy { dst, src } => {
                let Some(mapped) = self.get(*dst) else {
                    return false;
                };
                *dst = mapped;
                *src = self.mark(*src);
                true
            }
            Inst::Project { dst, parent, .. } => {
                assert_eq!(
                    *parent, FRAME_PLACE,
                    "liveness does not yet support nested projections"
                );
                let Some(mapped) = self.get(*dst) else {
                    return false;
                };
                *dst = mapped;
                *parent = self.mark(*parent);
                true
            }
        })
    }
}

#[derive(Default)]
struct FnBuilder {
    frame_fields: IndexVec<Delta<ShapeMemberId>, ShapeId>,
    param_places: Vec<Delta<FramePlaceId>>,
    insts: Vec<Inst>,
    next_place: Delta<FramePlaceId>,
    liveness: Liveness,
}

impl FnBuilder {
    fn reset(&mut self, param_shapes: impl IntoIterator<Item = ShapeId>) {
        self.frame_fields.clear();
        self.param_places.clear();
        self.insts.clear();
        self.next_place = FRAME_PLACE + Delta::ONE;

        for shape in param_shapes {
            let p = self.alloc_place(shape);
            self.param_places.push(p);
        }
    }

    fn param_place(&self, idx: usize) -> Delta<FramePlaceId> {
        self.param_places[idx]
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

    fn alloc_place(&mut self, shape: ShapeId) -> Delta<FramePlaceId> {
        let member_off = self.frame_fields.push(shape);
        self.emit_project(FRAME_PLACE, member_off)
    }

    fn emit_atom(&mut self, atom_shape: ShapeId, val: Atom) -> Delta<FramePlaceId> {
        let dst = self.alloc_place(atom_shape);
        self.insts.push(Inst::WriteAtom { dst, val });
        dst
    }

    fn finish(
        &mut self,
        ret_shape: ShapeId,
        ret_src: Option<Delta<FramePlaceId>>,
        program: &mut Program,
    ) -> FnId {
        let src = ret_src.unwrap_or_else(|| self.alloc_place(ret_shape));
        self.insts.push(Inst::Return { src });
        let frame_shape = program.shapes.push_product(&self.frame_fields[..]);
        let insts = self.liveness.compact(&mut self.insts, self.next_place);
        program.push_fn(frame_shape, ret_shape, self.liveness.next, insts)
    }
}

#[derive(Debug, Default)]
pub struct Check {
    pub program: Program,
    pub items: IndexVec<ItemId, CheckedItem>,
    pub error_atoms: IndexVec<ErrorAtomId, Atom>,
    pub errors: Vec<CheckError>,
}

impl Check {
    pub fn error_type_atoms(&self, ty: ErrorType) -> &[Atom] {
        self.program.shapes.slice_atoms(&self.error_atoms, ty)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CheckedItem {
    Unchecked,
    Error,
    Fn(FnSig),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    pub param_tys: Range<FnId>,
    pub ret_ty: FnId,
    pub body: FnId,
}

index_vec::define_index_type! {
    pub struct ErrorAtomId = u32;
}

pub type ErrorType = Value<ErrorAtomId>;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    Cycle(ItemId),
    Unresolved(NodeId),
    ExpectedValue(NodeId),
    IntOverflow(NodeId),
    ArityMismatch {
        node: NodeId,
        expected: u32,
        actual: u32,
    },
    TypeMismatch {
        node: NodeId,
        expected: ErrorType,
        actual: ErrorType,
    },
    NotCallable(NodeId),
}

#[derive(Copy, Clone)]
struct ValExpr {
    frame_place: Delta<FramePlaceId>,
    val: PlaceId,
    ty: Frozen,
    node: NodeId,
}

#[derive(Copy, Clone)]
enum Expr {
    Val(ValExpr),
    Item { item: ItemId, node: NodeId },
}

#[derive(Copy, Clone)]
struct PendingCall {
    callee: ItemId,
    node: NodeId,
    arg_start: usize,
}

#[derive(Copy, Clone)]
struct Param {
    val: PlaceId,
    ty: Frozen,
}

#[derive(Default)]
struct Eval {
    values: Values,
    syms: Syms,
    evaluator: Evaluator,
}

impl Eval {
    fn eval_fn(
        &mut self,
        program: &Program,
        fn_id: FnId,
        args: impl IntoIterator<Item = PlaceId>,
    ) -> PlaceId {
        let fn_def = program.fns[fn_id];
        let out_place = self.values.alloc_frame(&program.shapes, fn_def.ret_shape);
        let frame = self.values.alloc_frame(&program.shapes, fn_def.frame_shape);
        for (i, arg) in args.into_iter().enumerate() {
            let slot = self.values.project(&program.shapes, frame, param_member(i));
            self.values.copy_place(&program.shapes, slot, arg);
        }
        self.evaluator
            .eval(program, &mut self.values, fn_id, frame, out_place);
        self.values.free_frame(frame);
        out_place
    }

    fn eval_frozen(
        &mut self,
        program: &Program,
        fn_id: FnId,
        args: impl IntoIterator<Item = PlaceId>,
    ) -> Frozen {
        let out_place = self.eval_fn(program, fn_id, args);
        let frozen = self.syms.freeze(&program.shapes, &self.values, out_place);
        self.values.free_frame(out_place);
        frozen
    }
}

struct Checker<'a> {
    nodes: &'a Nodes,
    source: NodeSource<'a>,
    resolve: &'a Resolve,
    eval: Eval,
    builder: FnBuilder,
    params: Vec<Param>,
    exprs: Vec<Expr>,
    calls: Vec<PendingCall>,
    atom_shape: ShapeId,
    unit_shape: ShapeId,
    type_ty: Frozen,
    bool_ty: Frozen,
    i32_ty: Frozen,
    unit_ty: Frozen,
    frozen_mark: FrozenAtomId,
    out: Check,
}

impl<'a> Checker<'a> {
    fn reset_builder(&mut self) {
        let places = &self.eval.values.places;
        self.builder
            .reset(self.params.iter().map(|p| places[p.val].value.shape));
    }

    fn shape_for_type(&self, ty: Frozen) -> ShapeId {
        if ty.shape == self.unit_shape {
            self.unit_shape
        } else {
            self.atom_shape
        }
    }
    fn save_error_type(&mut self, ty: Frozen) -> ErrorType {
        self.out
            .program
            .shapes
            .extend_atoms(&self.eval.syms.frozen, &mut self.out.error_atoms, ty)
    }

    fn expect_type(&mut self, node: NodeId, expected: Frozen, actual: Frozen) -> Option<()> {
        if self
            .eval
            .syms
            .eq(&self.out.program.shapes, actual, expected)
        {
            return Some(());
        }
        let expected = self.save_error_type(expected);
        let actual = self.save_error_type(actual);
        self.out.errors.push(CheckError::TypeMismatch {
            node,
            expected,
            actual,
        });
        None
    }

    fn expect_val(&mut self, expr: Expr, expected: Frozen) -> Option<ValExpr> {
        match expr {
            Expr::Val(val) => {
                self.expect_type(val.node, expected, val.ty)?;
                Some(val)
            }
            Expr::Item { node, .. } => {
                self.out.errors.push(CheckError::ExpectedValue(node));
                None
            }
        }
    }

    fn push_atom(&mut self, node: NodeId, atom: Atom, ty: Frozen) {
        let val = self
            .eval
            .values
            .alloc_frame(&self.out.program.shapes, self.atom_shape);
        self.eval
            .values
            .write_atom(&self.out.program.shapes, val, atom);
        let frame_place = self.builder.emit_atom(self.atom_shape, atom);
        self.exprs.push(Expr::Val(ValExpr {
            frame_place,
            val,
            ty,
            node,
        }));
    }

    fn check_ident(&mut self, node: NodeId, target: RefTarget) -> Option<()> {
        match target {
            RefTarget::Local { de_bruijn, .. } => {
                let idx = self.params.len().checked_sub(1 + de_bruijn as usize)?;
                let param = self.params[idx];
                self.exprs.push(Expr::Val(ValExpr {
                    frame_place: self.builder.param_place(idx),
                    val: param.val,
                    ty: param.ty,
                    node,
                }));
            }
            RefTarget::Item { item, .. } => self.exprs.push(Expr::Item { item, node }),
            RefTarget::Unresolved { .. } => {
                let (atom, ty) = match self.source.text(node) {
                    "type" => (Atom::Type(BuiltinType::Type), self.type_ty),
                    "i32" => (Atom::Type(BuiltinType::I32), self.type_ty),
                    "bool" => (Atom::Type(BuiltinType::Bool), self.type_ty),
                    "true" => (Atom::Bool(true), self.bool_ty),
                    "false" => (Atom::Bool(false), self.bool_ty),
                    _ => {
                        self.out.errors.push(CheckError::Unresolved(node));
                        return None;
                    }
                };
                self.push_atom(node, atom, ty);
            }
        }
        Some(())
    }

    fn check_call_end(&mut self) -> Option<()> {
        let call = self.calls.pop()?;
        let sig = match self.out.items[call.callee] {
            CheckedItem::Fn(sig) => sig,
            CheckedItem::Error => return None,
            CheckedItem::Unchecked => {
                self.out.errors.push(CheckError::NotCallable(call.node));
                return None;
            }
        };

        let arg_count = (self.exprs.len() - call.arg_start) as u32;
        let expected_count = (sig.param_tys.end - sig.param_tys.start).raw();
        if arg_count != expected_count {
            self.out.errors.push(CheckError::ArityMismatch {
                node: call.node,
                expected: expected_count,
                actual: arg_count,
            });
            return None;
        }

        let arg_val = |e: &Expr| match *e {
            Expr::Val(v) => v.val,
            _ => unreachable!("checked call args must be values"),
        };
        for i in 0..arg_count {
            let expr = self.exprs[call.arg_start + i as usize];
            let param_ty_fn = sig.param_tys.start + Delta::from_raw(i);
            let expected = self.eval.eval_frozen(
                &self.out.program,
                param_ty_fn,
                self.exprs[call.arg_start..call.arg_start + i as usize]
                    .iter()
                    .map(arg_val),
            );
            self.expect_val(expr, expected)?;
        }

        let call_ty = self.eval.eval_frozen(
            &self.out.program,
            sig.ret_ty,
            self.exprs[call.arg_start..].iter().map(arg_val),
        );
        let val = self.eval.eval_fn(
            &self.out.program,
            sig.body,
            self.exprs[call.arg_start..].iter().map(arg_val),
        );
        self.exprs.truncate(call.arg_start);
        let frame_place = if self.eval.values.places[val].value.shape == self.unit_shape {
            self.builder.alloc_place(self.unit_shape)
        } else {
            match self
                .eval
                .values
                .read_atom(&self.out.program.shapes, val)
                .expect("expected atom or unit shape")
            {
                Atom::Sym(sym) => self.builder.param_place(sym.index()),
                atom => self.builder.emit_atom(self.atom_shape, atom),
            }
        };
        self.exprs.push(Expr::Val(ValExpr {
            frame_place,
            val,
            ty: call_ty,
            node: call.node,
        }));
        Some(())
    }

    fn check_fn_inner(&mut self, item: ItemId) -> Option<FnSig> {
        let item_data = self.resolve.items[item];
        let mut refs = self.resolve.refs[item_data.refs].iter();

        self.params.clear();
        self.exprs.clear();
        self.calls.clear();
        self.reset_builder();

        let param_tys_start = self.out.program.fns.next_idx();
        let mut ret_ty_fn: Option<FnId> = None;
        let mut ret_ty_frozen = self.unit_ty;

        for node in RangeIter(item_data.nodes) {
            match self.nodes.nodes[node] {
                Node::Ident => {
                    let r = refs.next().expect("ident must align with resolve refs");
                    self.check_ident(node, r.target)?;
                }
                Node::IntLit => match self.source.text(node).parse() {
                    Ok(n) => self.push_atom(node, Atom::I32(n), self.i32_ty),
                    Err(_) => {
                        self.out.errors.push(CheckError::IntOverflow(node));
                        return None;
                    }
                },
                Node::FnParamIdent => {
                    let expr = self.exprs.pop()?;
                    let ty_expr = self.expect_val(expr, self.type_ty)?;
                    self.exprs.clear();
                    self.builder.finish(
                        self.atom_shape,
                        Some(ty_expr.frame_place),
                        &mut self.out.program,
                    );
                    let param_ty = self.eval.syms.freeze(
                        &self.out.program.shapes,
                        &self.eval.values,
                        ty_expr.val,
                    );

                    let p = self
                        .eval
                        .values
                        .alloc_frame(&self.out.program.shapes, self.atom_shape);
                    self.eval
                        .syms
                        .write_var(&self.out.program.shapes, &mut self.eval.values, p);
                    self.params.push(Param {
                        val: p,
                        ty: param_ty,
                    });
                    self.reset_builder();
                }
                Node::FnBodyBegin => {
                    let (ret_shape, ret_src, frozen) = match self.exprs.pop() {
                        Some(expr) => {
                            let ty_expr = self.expect_val(expr, self.type_ty)?;
                            let frozen = self.eval.syms.freeze(
                                &self.out.program.shapes,
                                &self.eval.values,
                                ty_expr.val,
                            );
                            (self.atom_shape, Some(ty_expr.frame_place), frozen)
                        }
                        None => (self.unit_shape, None, self.unit_ty),
                    };
                    self.exprs.clear();
                    ret_ty_fn = Some(self.builder.finish(
                        ret_shape,
                        ret_src,
                        &mut self.out.program,
                    ));
                    ret_ty_frozen = frozen;
                    self.reset_builder();
                }
                Node::Call => {
                    let (callee, call_node) = match self.exprs.pop()? {
                        Expr::Item { item, node } => (item, node),
                        Expr::Val(v) => {
                            self.out.errors.push(CheckError::NotCallable(v.node));
                            return None;
                        }
                    };
                    self.calls.push(PendingCall {
                        callee,
                        node: call_node,
                        arg_start: self.exprs.len(),
                    });
                }
                Node::CallEnd => self.check_call_end()?,
                Node::FnBodyEnd => {
                    let body_src = match self.exprs.pop() {
                        Some(expr) => Some(self.expect_val(expr, ret_ty_frozen)?.frame_place),
                        None => {
                            self.expect_type(node, ret_ty_frozen, self.unit_ty)?;
                            None
                        }
                    };
                    let body_shape = self.shape_for_type(ret_ty_frozen);
                    let body_fn = self
                        .builder
                        .finish(body_shape, body_src, &mut self.out.program);
                    let ret_ty = ret_ty_fn.expect("ret_ty built at FnBodyBegin");
                    return Some(FnSig {
                        param_tys: (param_tys_start..ret_ty).into(),
                        ret_ty,
                        body: body_fn,
                    });
                }
                _ => {}
            }
        }
        None
    }

    fn check_fn(&mut self, item: ItemId) {
        self.out.items[item] = match self.check_fn_inner(item) {
            Some(sig) => CheckedItem::Fn(sig),
            None => CheckedItem::Error,
        };
        self.eval.values.places.clear();
        self.eval.values.atoms.clear();
        self.eval.syms.syms.clear();
        self.eval.syms.frozen.truncate(self.frozen_mark);
    }
}

pub fn check(nodes: &Nodes, spans: &ByteSpans, source: &str, resolve: &Resolve) -> Check {
    let mut program = Program::default();
    let atom_shape = program.shapes.push_atom();
    let unit_shape = program.shapes.push_product(&[]);
    let mut syms = Syms::default();
    let type_ty = Frozen {
        shape: atom_shape,
        start: syms.frozen.push(Atom::Type(BuiltinType::Type)),
    };
    let bool_ty = Frozen {
        shape: atom_shape,
        start: syms.frozen.push(Atom::Type(BuiltinType::Bool)),
    };
    let i32_ty = Frozen {
        shape: atom_shape,
        start: syms.frozen.push(Atom::Type(BuiltinType::I32)),
    };
    let unit_ty = Frozen {
        shape: unit_shape,
        start: FrozenAtomId::from_raw(0),
    };
    let frozen_mark = syms.frozen.next_idx();
    let topo = topo_sort(resolve);

    let mut checker = Checker {
        nodes,
        source: nodes.source(spans, source),
        resolve,
        eval: Eval {
            values: Values::default(),
            syms,
            evaluator: Evaluator::default(),
        },
        builder: FnBuilder::default(),
        params: Vec::new(),
        exprs: Vec::new(),
        calls: Vec::new(),
        atom_shape,
        unit_shape,
        type_ty,
        bool_ty,
        i32_ty,
        unit_ty,
        frozen_mark,
        out: Check {
            program,
            items: IndexVec::from_elem(CheckedItem::Unchecked, resolve.items.len()),
            error_atoms: IndexVec::new(),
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
