use check::{Check, CheckError, CheckedItem, FnSig, TopoOrder, check, topo_sort};
use eval::{Evaluator, FnId, Program};
use index_vec::Delta;
use parse::parse;
use resolve::{ItemId, resolve};
use shape::{Atom, BuiltinType, Value};
use stack::Stack;
use tokenize::tokenize;

fn eval_zero_arg(program: &Program, stack: &mut Stack, fn_id: FnId) -> Value<Stack> {
    let mut evaluator = Evaluator::default();
    let fn_def = program.fns[fn_id];
    let out = stack.alloc_frame(&program.shapes, fn_def.ret_shape);
    let root = stack.alloc_frame(&program.shapes, fn_def.frame_shape);
    evaluator.eval(program, stack, fn_id, root, out);
    stack.free_frame(&program.shapes, root);
    out
}

fn sort_source(input: &str) -> TopoOrder {
    let tokens = tokenize(input);
    let parsed = parse(&tokens.tokens);
    assert!(parsed.ok.is_ok(), "parse failed: {:?}", parsed.ok);
    let resolved = resolve(&parsed.nodes, &tokens.spans, input);
    topo_sort(&resolved)
}

fn check_source(input: &str) -> Check {
    let tokens = tokenize(input);
    let parsed = parse(&tokens.tokens);
    assert!(parsed.ok.is_ok(), "parse failed: {:?}", parsed.ok);
    let resolved = resolve(&parsed.nodes, &tokens.spans, input);
    check(&parsed.nodes, &tokens.spans, input, &resolved)
}

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<FnSig>(), 16);
    assert_eq!(size_of::<CheckError>(), 24);
}

#[test]
fn orders_dag_bottom_up() {
    let out = sort_source(
        "
        fn main() i32 { b() + c() }
        fn b() i32 { d() }
        fn c() i32 { d() }
        fn d() i32 { 1 }
        ",
    );
    assert_eq!(
        out,
        TopoOrder {
            order: vec![
                ItemId::from_raw(3),
                ItemId::from_raw(1),
                ItemId::from_raw(2),
                ItemId::from_raw(0),
            ],
            cycles: vec![],
        }
    );
}

#[test]
fn nested_fn_referencing_enclosing_struct_is_not_a_cycle() {
    let out = sort_source(
        "
        struct Outer {
            x: i32,
            fn make(v: i32) Outer { Outer(v) }
        }
        ",
    );
    assert_eq!(
        out,
        TopoOrder {
            order: vec![ItemId::from_raw(0), ItemId::from_raw(1)],
            cycles: vec![],
        }
    );
}

#[test]
fn detects_self_recursion_and_keeps_acyclic_items() {
    let out = sort_source(
        "
        fn loop_fn() i32 { loop_fn() }
        fn ok() i32 { leaf() }
        fn leaf() i32 { 1 }
        ",
    );
    assert_eq!(
        out,
        TopoOrder {
            order: vec![ItemId::from_raw(2), ItemId::from_raw(1)],
            cycles: vec![ItemId::from_raw(0)],
        }
    );
}

#[test]
fn detects_mutual_cycle_and_blocks_dependents_without_marking_them_cyclic() {
    let out = sort_source(
        "
        fn caller() i32 { a() }
        fn a() i32 { b() }
        fn b() i32 { a() }
        fn ok() i32 { 1 }
        ",
    );
    assert_eq!(out.order, vec![ItemId::from_raw(3)]);
    assert_eq!(out.cycles, vec![ItemId::from_raw(2), ItemId::from_raw(1)]);
}

#[test]
fn figure_eight_cycle_reports_each_item_once() {
    let out = sort_source(
        "
        fn a() i32 { b() + c() }
        fn b() i32 { a() }
        fn c() i32 { a() }
        ",
    );
    assert!(out.order.is_empty());
    assert_eq!(
        out.cycles,
        vec![
            ItemId::from_raw(1),
            ItemId::from_raw(0),
            ItemId::from_raw(2),
        ]
    );
}

#[test]
fn checks_and_evaluates_empty_unit_fn() {
    let checked = check_source("fn noop() {}");
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let CheckedItem::Fn(noop_sig) = checked.items[ItemId::from_raw(0)] else {
        panic!("expected checked fn");
    };
    let mut stack = Stack::default();
    let out = eval_zero_arg(&checked.program, &mut stack, noop_sig.body);
    stack.free_frame(&checked.program.shapes, out);

    let cycle = check_source("fn rec() i32 { rec() }");
    assert_eq!(cycle.errors, vec![CheckError::Cycle(ItemId::from_raw(0))]);
}

fn assert_type_mismatch(checked: &Check, expected_atoms: &[Atom], actual_atoms: &[Atom]) {
    assert_eq!(checked.errors.len(), 1, "errors: {:?}", checked.errors);
    let CheckError::TypeMismatch {
        expected, actual, ..
    } = checked.errors[0]
    else {
        panic!("expected TypeMismatch, got {:?}", checked.errors[0]);
    };
    assert_eq!(checked.error_type_atoms(expected), expected_atoms);
    assert_eq!(checked.error_type_atoms(actual), actual_atoms);
}

#[test]
fn checks_and_evaluates_zero_arg_fns() {
    let checked = check_source(
        "
        fn answer() i32 { 42 }
        fn flag() bool { true }
        fn off() bool { false }
        fn int_ty() type { i32 }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let mut stack = Stack::default();

    let CheckedItem::Fn(answer_sig) = checked.items[ItemId::from_raw(0)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, answer_sig.ret_ty);
    assert_eq!(
        stack.atoms.read_builtin_type(&checked.program.shapes, out),
        Some(BuiltinType::I32)
    );
    stack.free_frame(&checked.program.shapes, out);
    let out = eval_zero_arg(&checked.program, &mut stack, answer_sig.body);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(42));
    stack.free_frame(&checked.program.shapes, out);

    let CheckedItem::Fn(flag_sig) = checked.items[ItemId::from_raw(1)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, flag_sig.ret_ty);
    assert_eq!(
        stack.atoms.read_builtin_type(&checked.program.shapes, out),
        Some(BuiltinType::Bool)
    );
    stack.free_frame(&checked.program.shapes, out);
    let out = eval_zero_arg(&checked.program, &mut stack, flag_sig.body);
    assert_eq!(
        stack.atoms.read_bool(&checked.program.shapes, out),
        Some(true)
    );
    stack.free_frame(&checked.program.shapes, out);

    let CheckedItem::Fn(off_sig) = checked.items[ItemId::from_raw(2)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, off_sig.body);
    assert_eq!(
        stack.atoms.read_bool(&checked.program.shapes, out),
        Some(false)
    );
    stack.free_frame(&checked.program.shapes, out);

    let CheckedItem::Fn(int_ty_sig) = checked.items[ItemId::from_raw(3)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, int_ty_sig.ret_ty);
    assert_eq!(
        stack.atoms.read_builtin_type(&checked.program.shapes, out),
        Some(BuiltinType::Type)
    );
    stack.free_frame(&checked.program.shapes, out);
    let out = eval_zero_arg(&checked.program, &mut stack, int_ty_sig.body);
    assert_eq!(
        stack.atoms.read_builtin_type(&checked.program.shapes, out),
        Some(BuiltinType::I32)
    );
    stack.free_frame(&checked.program.shapes, out);
}

#[test]
fn return_type_error_cases() {
    let empty_non_unit = check_source("fn bad() i32 {}");
    assert_eq!(
        empty_non_unit.items[ItemId::from_raw(0)],
        CheckedItem::Error
    );
    assert_type_mismatch(&empty_non_unit, &[Atom::Type(BuiltinType::I32)], &[]);

    let non_type_ret = check_source("fn bad() true {}");
    assert_type_mismatch(
        &non_type_ret,
        &[Atom::Type(BuiltinType::Type)],
        &[Atom::Type(BuiltinType::Bool)],
    );

    let unresolved_ret = check_source("fn bad() nope {}");
    assert_eq!(unresolved_ret.errors.len(), 1);
    assert!(matches!(
        unresolved_ret.errors[0],
        CheckError::Unresolved(_)
    ));

    let item_in_ret = check_source("fn other() {} fn bad() other {}");
    assert_eq!(item_in_ret.errors.len(), 1);
    assert!(matches!(
        item_in_ret.errors[0],
        CheckError::ExpectedValue(_)
    ));
}

#[test]
fn body_error_cases() {
    let body_mismatch = check_source("fn bad() i32 { true }");
    assert_type_mismatch(
        &body_mismatch,
        &[Atom::Type(BuiltinType::I32)],
        &[Atom::Type(BuiltinType::Bool)],
    );

    let unit_with_value = check_source("fn bad() { 42 }");
    assert_type_mismatch(&unit_with_value, &[], &[Atom::Type(BuiltinType::I32)]);

    let unresolved = check_source("fn bad() i32 { nope }");
    assert_eq!(unresolved.errors.len(), 1);
    assert!(matches!(unresolved.errors[0], CheckError::Unresolved(_)));

    let overflow = check_source("fn bad() i32 { 2147483648 }");
    assert_eq!(overflow.errors.len(), 1);
    assert!(matches!(overflow.errors[0], CheckError::IntOverflow(_)));

    let non_type_ret_with_body = check_source("fn bad() 42 { 1 }");
    assert_type_mismatch(
        &non_type_ret_with_body,
        &[Atom::Type(BuiltinType::Type)],
        &[Atom::Type(BuiltinType::I32)],
    );

    let unresolved_ret_with_body = check_source("fn bad() nope { 1 }");
    assert_eq!(unresolved_ret_with_body.errors.len(), 1);
    assert!(matches!(
        unresolved_ret_with_body.errors[0],
        CheckError::Unresolved(_)
    ));

    let item_in_body = check_source("fn other() {} fn bad() i32 { other }");
    assert_eq!(item_in_body.errors.len(), 1);
    assert!(matches!(
        item_in_body.errors[0],
        CheckError::ExpectedValue(_)
    ));
}

#[test]
fn checks_fn_params_and_dependent_param_types() {
    let checked = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn fst(a: i32, b: bool) i32 { a }
        fn snd(a: i32, b: bool) bool { b }
        fn shadow(x: i32, x: bool) bool { x }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let CheckedItem::Fn(id_sig) = checked.items[ItemId::from_raw(0)] else {
        panic!("expected checked fn");
    };
    assert_eq!((id_sig.param_tys.end - id_sig.param_tys.start).raw(), 2);

    let mut evaluator = Evaluator::default();
    let mut stack = Stack::default();
    let id_body = checked.program.fns[id_sig.body];
    let out = stack.alloc_frame(&checked.program.shapes, id_body.ret_shape);
    let root = stack.alloc_frame(&checked.program.shapes, id_body.frame_shape);
    let p_t = checked.program.shapes.project(root, Delta::from_raw(0));
    let p_x = checked.program.shapes.project(root, Delta::from_raw(1));
    stack.write_atom(&checked.program.shapes, p_t, Atom::Type(BuiltinType::I32));
    stack.write_atom(&checked.program.shapes, p_x, Atom::I32(42));
    evaluator.eval(&checked.program, &mut stack, id_sig.body, root, out);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(42));
    stack.free_frame(&checked.program.shapes, root);
    stack.free_frame(&checked.program.shapes, out);

    let wrong_poly = check_source("fn bad(T: type, U: type, x: T) U { x }");
    assert_eq!(wrong_poly.errors.len(), 1);
    let CheckError::TypeMismatch {
        expected, actual, ..
    } = wrong_poly.errors[0]
    else {
        panic!("expected TypeMismatch");
    };
    let expected_atoms = wrong_poly.error_type_atoms(expected);
    let actual_atoms = wrong_poly.error_type_atoms(actual);
    assert!(matches!(expected_atoms, [Atom::Sym(_)]));
    assert!(matches!(actual_atoms, [Atom::Sym(_)]));
    assert_ne!(expected_atoms, actual_atoms);

    let bad_param_ty = check_source("fn bad(T: 5, x: T) i32 { x }");
    assert_eq!(bad_param_ty.items[ItemId::from_raw(0)], CheckedItem::Error);
    assert_type_mismatch(
        &bad_param_ty,
        &[Atom::Type(BuiltinType::Type)],
        &[Atom::Type(BuiltinType::I32)],
    );
}

#[test]
fn rung1_id_checks_and_evaluates() {
    let checked = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn main() i32 { id(i32, id(i32, 42)) }
        fn flag() bool { id(bool, true) }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let mut stack = Stack::default();

    let CheckedItem::Fn(main_sig) = checked.items[ItemId::from_raw(1)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, main_sig.body);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(42));
    stack.free_frame(&checked.program.shapes, out);

    let CheckedItem::Fn(flag_sig) = checked.items[ItemId::from_raw(2)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, flag_sig.body);
    assert_eq!(
        stack.atoms.read_bool(&checked.program.shapes, out),
        Some(true)
    );
    stack.free_frame(&checked.program.shapes, out);
}

#[test]
fn rung1_id_rejects_mismatched_arg() {
    let checked = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn bad() i32 { id(i32, true) }
        ",
    );
    assert_type_mismatch(
        &checked,
        &[Atom::Type(BuiltinType::I32)],
        &[Atom::Type(BuiltinType::Bool)],
    );
}

#[test]
fn rung1_polymorphic_forwarding_and_type_level_call() {
    let checked = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn wrap(U: type, y: U) U { id(U, y) }
        fn get_i32() type { i32 }
        fn use_type_fn(n: get_i32()) get_i32() { n }
        fn mid_body_type_arg() i32 { id(get_i32(), 42) }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let mut stack = Stack::default();
    let CheckedItem::Fn(sig) = checked.items[ItemId::from_raw(4)] else {
        panic!("expected checked fn");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, sig.body);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(42));
    stack.free_frame(&checked.program.shapes, out);
}

#[test]
fn rung1_unit_fn_and_call() {
    let checked = check_source(
        "
        fn noop() {}
        fn main() { noop() }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
}

#[test]
fn call_error_cases() {
    let arity = check_source("fn id(T: type, x: T) T { x } fn bad() i32 { id(i32) }");
    assert_eq!(arity.errors.len(), 1);
    assert!(matches!(
        arity.errors[0],
        CheckError::ArityMismatch {
            expected: 2,
            actual: 1,
            ..
        }
    ));

    let not_callable = check_source("fn id(T: type, x: T) T { x } fn bad() i32 { id(i32, 5()) }");
    assert_eq!(not_callable.errors.len(), 1);
    assert!(matches!(not_callable.errors[0], CheckError::NotCallable(_)));

    let call_failed_fn = check_source("fn broken() i32 { true } fn caller() i32 { broken() }");
    assert_type_mismatch(
        &call_failed_fn,
        &[Atom::Type(BuiltinType::I32)],
        &[Atom::Type(BuiltinType::Bool)],
    );

    let item_as_arg =
        check_source("fn id(T: type, x: T) T { x } fn other() {} fn bad() i32 { id(i32, other) }");
    assert_eq!(item_as_arg.errors.len(), 1);
    assert!(matches!(
        item_as_arg.errors[0],
        CheckError::ExpectedValue(_)
    ));

    let error_then_valid = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn bad(T: type, x: T) i32 { id(i32, true) }
        fn ok() i32 { id(i32, 7) }
        ",
    );
    assert_eq!(error_then_valid.errors.len(), 1);
    assert_eq!(
        error_then_valid.items[ItemId::from_raw(1)],
        CheckedItem::Error
    );
    let CheckedItem::Fn(ok_sig) = error_then_valid.items[ItemId::from_raw(2)] else {
        panic!("expected ok fn to check after earlier error");
    };
    let mut stack = Stack::default();
    let out = eval_zero_arg(&error_then_valid.program, &mut stack, ok_sig.body);
    assert_eq!(
        stack.atoms.read_i32(&error_then_valid.program.shapes, out),
        Some(7)
    );
    stack.free_frame(&error_then_valid.program.shapes, out);
}

#[test]
fn liveness_drops_dead_insts() {
    let checked = check_source(
        "
        fn id(T: type, x: T) T { x }
        fn main() i32 { id(i32, 42) }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let CheckedItem::Fn(id_sig) = checked.items[ItemId::from_raw(0)] else {
        panic!("expected id fn");
    };
    let id_body = checked.program.fns[id_sig.body];
    assert_eq!(checked.program.insts[id_body.insts].len(), 1);

    let CheckedItem::Fn(main_sig) = checked.items[ItemId::from_raw(1)] else {
        panic!("expected main fn");
    };
    let main_body = checked.program.fns[main_sig.body];
    assert_eq!(checked.program.insts[main_body.insts].len(), 2);
    let mut stack = Stack::default();
    let out = eval_zero_arg(&checked.program, &mut stack, main_sig.body);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(42));
    stack.free_frame(&checked.program.shapes, out);
}

#[test]
fn builtin_idents_respect_shadowing() {
    let checked = check_source(
        "
        fn shadow_param(i32: bool) bool { i32 }
        fn use_builtin() i32 { 7 }
        fn main() bool { shadow_param(true) }
        ",
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let mut stack = Stack::default();
    let CheckedItem::Fn(use_sig) = checked.items[ItemId::from_raw(1)] else {
        panic!("expected use_builtin");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, use_sig.body);
    assert_eq!(stack.atoms.read_i32(&checked.program.shapes, out), Some(7));
    stack.free_frame(&checked.program.shapes, out);

    let CheckedItem::Fn(main_sig) = checked.items[ItemId::from_raw(2)] else {
        panic!("expected main");
    };
    let out = eval_zero_arg(&checked.program, &mut stack, main_sig.body);
    assert_eq!(
        stack.atoms.read_bool(&checked.program.shapes, out),
        Some(true)
    );
    stack.free_frame(&checked.program.shapes, out);
}
