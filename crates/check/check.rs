use std::range::Range;

use eval::{Evaluator, FnId, Inst, Program};
use index_vec::{Delta, IndexVec, MaxOr, RangeIter};
use layout::SymId;
use parse_types::{Node, NodeId, NodeSource, Nodes};
use resolve::{IdentId, Idents, ItemId, ItemIter, RefId, RefTarget, Resolve};
use shape::{Atom, AtomId, Atoms, BuiltinType, ShapeId, ShapeMemberId, Shapes, Value};
use stack::Stack;
use sym::Syms;
use tokenize_types::ByteSpans;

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
    refs: ItemIter<'a, RefId>,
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
            refs: self.resolve.item_refs(item),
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
            let Some(ref_id) = frame.refs.next() else {
                self.finish();
                continue;
            };
            let RefTarget::Item { item: dep, .. } = self.resolve.refs[ref_id].target else {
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
        state: IndexVec::from_elem(State::Unvisited, resolve.item_node_ranges.len()),
        stack: Vec::new(),
        out: TopoOrder::default(),
    };
    for root in resolve.item_node_ranges.indices() {
        if sorter.state[root] == State::Unvisited {
            sorter.visit(root);
        }
    }
    sorter.out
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
    live: IndexVec<Delta<AtomId>, bool>,
}

impl Liveness {
    fn compact<'a>(
        &mut self,
        insts: &'a mut [Inst],
        atom_count: Delta<AtomId>,
        ret_count: Delta<AtomId>,
    ) -> &'a [Inst] {
        self.live.clear();
        self.live.resize(atom_count, false);

        retain_backwards(insts, |inst| match *inst {
            Inst::Return { src } => {
                for off in RangeIter((src..src + ret_count).into()) {
                    self.live[off] = true;
                }
                true
            }
            Inst::Call { .. } => todo!("Inst::Call liveness"),
            Inst::WriteAtom { dst, .. } => {
                let live = self.live[dst];
                self.live[dst] = false;
                live
            }
            Inst::Copy { dst, src, count } => {
                if dst == src {
                    return false;
                }
                let live = RangeIter((dst..dst + count).into()).any(|off| self.live[off]);
                if live {
                    for off in RangeIter((dst..dst + count).into()) {
                        self.live[off] = false;
                    }
                    for off in RangeIter((src..src + count).into()) {
                        self.live[off] = true;
                    }
                }
                live
            }
        })
    }
}

#[derive(Default)]
struct FnBuilder {
    frame_fields: IndexVec<Delta<ShapeMemberId>, ShapeId>,
    param_offs: Vec<Delta<AtomId>>,
    insts: Vec<Inst>,
    next_atom: Delta<AtomId>,
    liveness: Liveness,
}

impl FnBuilder {
    fn reset(&mut self, shapes: &Shapes, param_shapes: impl IntoIterator<Item = ShapeId>) {
        self.frame_fields.clear();
        self.param_offs.clear();
        self.insts.clear();
        self.next_atom = Delta::ZERO;

        for shape in param_shapes {
            let off = self.alloc_slot(shapes, shape);
            self.param_offs.push(off);
        }
    }

    fn alloc_slot(&mut self, shapes: &Shapes, shape: ShapeId) -> Delta<AtomId> {
        let off = self.next_atom;
        self.frame_fields.push(shape);
        self.next_atom += shapes.shapes[shape].atom_count;
        off
    }

    fn emit_atom(&mut self, shapes: &Shapes, atom_shape: ShapeId, val: Atom) -> Delta<AtomId> {
        let dst = self.alloc_slot(shapes, atom_shape);
        self.insts.push(Inst::WriteAtom { dst, val });
        dst
    }

    fn finish(
        &mut self,
        ret_shape: ShapeId,
        ret_src: Option<Delta<AtomId>>,
        program: &mut Program,
    ) -> FnId {
        let ret_count = program.shapes.shapes[ret_shape].atom_count;
        let src = ret_src.unwrap_or_else(|| {
            assert_eq!(
                ret_count,
                Delta::ZERO,
                "missing return value for non-unit fn"
            );
            self.alloc_slot(&program.shapes, ret_shape)
        });
        self.insts.push(Inst::Return { src });
        let frame_shape = program.shapes.push_product(self.frame_fields.as_slice());
        let insts = self
            .liveness
            .compact(&mut self.insts, self.next_atom, ret_count);
        program.push_fn(frame_shape, ret_shape, insts)
    }
}

#[derive(Debug, Default)]
pub struct Check {
    pub program: Program,
    pub items: IndexVec<ItemId, CheckedItem>,
    pub error_atoms: Atoms<Self>,
    pub errors: Vec<CheckError>,
}

impl Check {
    pub fn error_type_atoms(&self, ty: Value<Check>) -> &[Atom] {
        self.error_atoms.slice(&self.program.shapes, ty)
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
        expected: Value<Check>,
        actual: Value<Check>,
    },
    NotCallable(NodeId),
}

#[derive(Copy, Clone)]
struct ValExpr {
    frame_off: Delta<AtomId>,
    val: Value<Syms>,
    ty: Value<Syms>,
    node: NodeId,
}

#[derive(Copy, Clone)]
enum Expr {
    Val(ValExpr),
    Item { item: ItemId, node: NodeId },
}

impl Expr {
    fn unwrap_val(self) -> ValExpr {
        match self {
            Expr::Val(v) => v,
            Expr::Item { .. } => unreachable!("checked call args must be values"),
        }
    }
}

#[derive(Copy, Clone)]
struct PendingCall {
    callee: ItemId,
    node: NodeId,
    arg_start: usize,
}

#[derive(Copy, Clone)]
struct Param {
    val: Value<Syms>,
    ty: Value<Syms>,
}

#[derive(Default)]
struct Eval {
    stack: Stack,
    syms: Syms,
    evaluator: Evaluator,
}

impl Eval {
    fn eval(
        &mut self,
        program: &Program,
        fn_id: FnId,
        args: impl IntoIterator<Item = Value<Syms>>,
    ) -> Value<Syms> {
        let fn_def = program.fns[fn_id];
        let out = self.stack.alloc_frame(&program.shapes, fn_def.ret_shape);
        let frame = self.stack.alloc_frame(&program.shapes, fn_def.frame_shape);
        let mut member = Delta::ZERO;
        for arg in args {
            let slot = program.shapes.project(frame, member);
            self.syms.thaw(&program.shapes, &mut self.stack, slot, arg);
            member += Delta::ONE;
        }
        self.evaluator
            .eval(program, &mut self.stack, fn_id, frame, out);
        self.stack.free_frame(&program.shapes, frame);
        let val = self.syms.freeze(&program.shapes, &self.stack, out);
        self.stack.free_frame(&program.shapes, out);
        val
    }
}

struct BuiltinIdents {
    ty: MaxOr<IdentId>,
    i32: MaxOr<IdentId>,
    bool: MaxOr<IdentId>,
    true_: MaxOr<IdentId>,
    false_: MaxOr<IdentId>,
}

impl BuiltinIdents {
    fn new(idents: &Idents, spans: &ByteSpans, source: &str) -> Self {
        let find = |name| {
            idents
                .find(name, spans, source)
                .map_or(MaxOr::max(), MaxOr::new)
        };
        Self {
            ty: find("type"),
            i32: find("i32"),
            bool: find("bool"),
            true_: find("true"),
            false_: find("false"),
        }
    }
}

struct Checker<'a> {
    nodes: &'a Nodes,
    source: NodeSource<'a>,
    resolve: &'a Resolve,
    builtins: BuiltinIdents,
    eval: Eval,
    builder: FnBuilder,
    params: Vec<Param>,
    sym_offs: IndexVec<SymId, Delta<AtomId>>,
    exprs: Vec<Expr>,
    calls: Vec<PendingCall>,
    atom_shape: ShapeId,
    unit_shape: ShapeId,
    type_ty: Value<Syms>,
    bool_ty: Value<Syms>,
    i32_ty: Value<Syms>,
    unit_ty: Value<Syms>,
    atoms_mark: AtomId,
    out: Check,
}

impl<'a> Checker<'a> {
    fn reset_builder(&mut self) {
        self.builder.reset(
            &self.out.program.shapes,
            self.params.iter().map(|p| p.val.shape),
        );
    }

    fn push_param(&mut self, ty: Value<Syms>) {
        let shape = self.shape_for_type(ty);
        let val = self.eval.syms.push_vars(&self.out.program.shapes, shape);
        self.params.push(Param { val, ty });
        self.reset_builder();
        let param_off = *self
            .builder
            .param_offs
            .last()
            .expect("param_offs populated by reset_builder");
        let count = self.out.program.shapes.shapes[shape].atom_count;
        for off in RangeIter((param_off..param_off + count).into()) {
            self.sym_offs.push(off);
        }
        assert_eq!(self.sym_offs.len(), self.eval.syms.syms.len());
    }

    fn emit_val(&mut self, val: Value<Syms>) -> Delta<AtomId> {
        let atoms = self.eval.syms.atoms.slice(&self.out.program.shapes, val);
        if let [Atom::Sym(sym)] = *atoms {
            return self.sym_offs[sym];
        }
        let dst = self.builder.alloc_slot(&self.out.program.shapes, val.shape);
        let mut off = dst;
        for &atom in atoms {
            match atom {
                Atom::Sym(sym) => {
                    self.builder.insts.push(Inst::Copy {
                        dst: off,
                        src: self.sym_offs[sym],
                        count: Delta::ONE,
                    });
                }
                atom => {
                    self.builder.insts.push(Inst::WriteAtom {
                        dst: off,
                        val: atom,
                    });
                }
            }
            off += Delta::ONE;
        }
        dst
    }

    fn shape_for_type(&self, ty: Value<Syms>) -> ShapeId {
        if ty.shape == self.unit_shape {
            self.unit_shape
        } else {
            self.atom_shape
        }
    }

    fn save_error_type(&mut self, ty: Value<Syms>) -> Value<Check> {
        self.out
            .error_atoms
            .push_from(&self.out.program.shapes, &self.eval.syms.atoms, ty)
    }

    fn expect_type(
        &mut self,
        node: NodeId,
        expected: Value<Syms>,
        actual: Value<Syms>,
    ) -> Option<()> {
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

    fn expect_val(&mut self, expr: Expr, expected: Value<Syms>) -> Option<ValExpr> {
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

    fn emit_val_atom(&mut self, node: NodeId, atom: Atom, val: Value<Syms>, ty: Value<Syms>) {
        let frame_off = self
            .builder
            .emit_atom(&self.out.program.shapes, self.atom_shape, atom);
        self.exprs.push(Expr::Val(ValExpr {
            frame_off,
            val,
            ty,
            node,
        }));
    }

    fn push_atom(&mut self, node: NodeId, atom: Atom, ty: Value<Syms>) {
        let val = self
            .eval
            .syms
            .push_atom(&self.out.program.shapes, self.atom_shape, atom);
        self.emit_val_atom(node, atom, val, ty);
    }

    fn check_ident(&mut self, node: NodeId, target: RefTarget) -> Option<()> {
        match target {
            RefTarget::Local { slot, .. } => {
                let idx = slot as usize;
                let param = self.params[idx];
                self.exprs.push(Expr::Val(ValExpr {
                    frame_off: self.builder.param_offs[idx],
                    val: param.val,
                    ty: param.ty,
                    node,
                }));
            }
            RefTarget::Item { item, .. } => match self.out.items[item] {
                CheckedItem::Error => return None,
                _ => self.exprs.push(Expr::Item { item, node }),
            },
            RefTarget::Unresolved { ident, .. } => {
                let id = MaxOr::new(ident);
                if id == self.builtins.ty {
                    self.emit_val_atom(
                        node,
                        Atom::Type(BuiltinType::Type),
                        self.type_ty,
                        self.type_ty,
                    );
                } else if id == self.builtins.i32 {
                    self.emit_val_atom(
                        node,
                        Atom::Type(BuiltinType::I32),
                        self.i32_ty,
                        self.type_ty,
                    );
                } else if id == self.builtins.bool {
                    self.emit_val_atom(
                        node,
                        Atom::Type(BuiltinType::Bool),
                        self.bool_ty,
                        self.type_ty,
                    );
                } else if id == self.builtins.true_ {
                    self.push_atom(node, Atom::Bool(true), self.bool_ty);
                } else if id == self.builtins.false_ {
                    self.push_atom(node, Atom::Bool(false), self.bool_ty);
                } else {
                    self.out.errors.push(CheckError::Unresolved(node));
                    return None;
                }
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

        let arg_count = Delta::from_usize(self.exprs.len() - call.arg_start);
        let expected_count = sig.param_tys.end - sig.param_tys.start;
        if arg_count != expected_count {
            self.out.errors.push(CheckError::ArityMismatch {
                node: call.node,
                expected: expected_count.raw(),
                actual: arg_count.raw(),
            });
            return None;
        }

        for (i, param_ty_fn) in RangeIter(sig.param_tys).enumerate() {
            let expr = self.exprs[call.arg_start + i];
            let expected = self.eval.eval(
                &self.out.program,
                param_ty_fn,
                self.exprs[call.arg_start..call.arg_start + i]
                    .iter()
                    .map(|e| e.unwrap_val().val),
            );
            self.expect_val(expr, expected)?;
        }

        let call_ty = self.eval.eval(
            &self.out.program,
            sig.ret_ty,
            self.exprs[call.arg_start..]
                .iter()
                .map(|e| e.unwrap_val().val),
        );
        let val = self.eval.eval(
            &self.out.program,
            sig.body,
            self.exprs[call.arg_start..]
                .iter()
                .map(|e| e.unwrap_val().val),
        );
        self.exprs.truncate(call.arg_start);
        let frame_off = self.emit_val(val);
        self.exprs.push(Expr::Val(ValExpr {
            frame_off,
            val,
            ty: call_ty,
            node: call.node,
        }));
        Some(())
    }

    fn check_expr_node(&mut self, node: NodeId, refs: &mut ItemIter<'_, RefId>) -> Option<()> {
        match self.nodes.nodes[node] {
            Node::Ident => {
                let ref_id = refs.next().expect("ident must align with resolve refs");
                self.check_ident(node, self.resolve.refs[ref_id].target)?;
            }
            Node::IntLit => match self.source.text(node).parse() {
                Ok(n) => self.push_atom(node, Atom::I32(n), self.i32_ty),
                Err(_) => {
                    self.out.errors.push(CheckError::IntOverflow(node));
                    return None;
                }
            },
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
            _ => {}
        }
        Some(())
    }

    fn clear_item_scratch(&mut self) {
        assert!(
            self.eval.stack.atoms.is_empty(),
            "eval stack must be empty after checking item",
        );
        self.params.clear();
        self.sym_offs.clear();
        self.exprs.clear();
        self.calls.clear();
        self.reset_builder();
        self.eval.syms.syms.clear();
        self.eval.syms.atoms.raw.truncate(self.atoms_mark);
    }

    fn check_fn(&mut self, item: ItemId) -> Option<FnSig> {
        let mut refs = self.resolve.item_refs(item);
        let param_tys_start = self.out.program.fns.next_idx();
        let mut ret_ty_fn: Option<FnId> = None;
        let mut ret_ty_val = self.unit_ty;

        for node in self.resolve.item_nodes(item) {
            match self.nodes.nodes[node] {
                Node::FnParamIdent => {
                    let expr = self.exprs.pop()?;
                    let ty_expr = self.expect_val(expr, self.type_ty)?;
                    self.exprs.clear();
                    self.builder.finish(
                        self.atom_shape,
                        Some(ty_expr.frame_off),
                        &mut self.out.program,
                    );
                    self.push_param(ty_expr.val);
                }
                Node::FnBodyBegin => {
                    let (ret_shape, ret_src, val) = match self.exprs.pop() {
                        Some(expr) => {
                            let ty_expr = self.expect_val(expr, self.type_ty)?;
                            (self.atom_shape, Some(ty_expr.frame_off), ty_expr.val)
                        }
                        None => (self.unit_shape, None, self.unit_ty),
                    };
                    self.exprs.clear();
                    ret_ty_fn = Some(self.builder.finish(
                        ret_shape,
                        ret_src,
                        &mut self.out.program,
                    ));
                    ret_ty_val = val;
                    self.reset_builder();
                }
                Node::FnBodyEnd => {
                    let body_src = match self.exprs.pop() {
                        Some(expr) => Some(self.expect_val(expr, ret_ty_val)?.frame_off),
                        None => {
                            self.expect_type(node, ret_ty_val, self.unit_ty)?;
                            None
                        }
                    };
                    let body_shape = self.shape_for_type(ret_ty_val);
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
                _ => self.check_expr_node(node, &mut refs)?,
            }
        }
        None
    }
}

pub fn check(nodes: &Nodes, spans: &ByteSpans, source: &str, resolve: &Resolve) -> Check {
    let mut program = Program::default();
    let atom_shape = program.shapes.push_atom();
    let unit_shape = program.shapes.push_product(&[]);
    let mut syms = Syms::default();
    let type_ty = syms.push_atom(&program.shapes, atom_shape, Atom::Type(BuiltinType::Type));
    let bool_ty = syms.push_atom(&program.shapes, atom_shape, Atom::Type(BuiltinType::Bool));
    let i32_ty = syms.push_atom(&program.shapes, atom_shape, Atom::Type(BuiltinType::I32));
    let unit_ty = Value::new(unit_shape, syms.atoms.raw.next_idx());
    let atoms_mark = syms.atoms.raw.next_idx();
    let topo = topo_sort(resolve);

    let mut checker = Checker {
        nodes,
        source: nodes.source(spans, source),
        resolve,
        builtins: BuiltinIdents::new(&resolve.idents, spans, source),
        eval: Eval {
            stack: Stack::default(),
            syms,
            evaluator: Evaluator::default(),
        },
        builder: FnBuilder::default(),
        params: Vec::new(),
        sym_offs: IndexVec::new(),
        exprs: Vec::new(),
        calls: Vec::new(),
        atom_shape,
        unit_shape,
        type_ty,
        bool_ty,
        i32_ty,
        unit_ty,
        atoms_mark,
        out: Check {
            program,
            items: IndexVec::from_elem(CheckedItem::Unchecked, resolve.item_node_ranges.len()),
            error_atoms: Atoms::new(),
            errors: topo.cycles.into_iter().map(CheckError::Cycle).collect(),
        },
    };

    for item in topo.order {
        if nodes.nodes[resolve.item_node_ranges[item].start] == Node::FnIdent {
            checker.out.items[item] = match checker.check_fn(item) {
                Some(sig) => CheckedItem::Fn(sig),
                None => CheckedItem::Error,
            };
            checker.clear_item_scratch();
        }
    }

    checker.out
}
