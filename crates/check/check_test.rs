use check::{Check, CheckError, CheckedItem, FnSig, TopoOrder, check, topo_sort};
use eval::Evaluator;
use parse::parse;
use resolve::{ItemId, resolve};
use tokenize::tokenize;
use values::Values;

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
    check(&parsed.nodes, &resolved)
}

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<FnSig>(), 8);
    assert_eq!(size_of::<CheckError>(), 4);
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
    let mut checked = check_source("fn noop() {}");
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);

    let CheckedItem::Fn(noop_sig) = checked.items[ItemId::from_raw(0)] else {
        panic!("expected checked fn");
    };
    let mut evaluator = Evaluator::default();
    let mut values = Values::default();
    let unit = checked.program.shapes.push_product(&[]);
    let out = values.alloc_frame(&checked.program.shapes, unit);
    let root = values.alloc_frame(
        &checked.program.shapes,
        checked.program.fns[noop_sig.body].frame_shape,
    );
    evaluator.eval(&checked.program, &mut values, noop_sig.body, root, out);
    values.free_frame(root);
    values.free_frame(out);

    let cycle = check_source("fn rec() i32 { rec() }");
    assert_eq!(cycle.errors, vec![CheckError::Cycle(ItemId::from_raw(0))]);
}
