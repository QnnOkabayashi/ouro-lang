use index_vec::Delta;
use shape::{Atom, BuiltinType, Shapes, Value};
use stack::Stack;
use sym::Syms;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Value<Syms>>(), 8);
}

#[test]
fn push_eq_and_clear() {
    let mut syms = Syms::default();
    let v1 = syms.push_var();
    let v2 = syms.push_var();
    assert!(syms.eq_sym(v1, v1));
    assert!(!syms.eq_sym(v1, v2));

    syms.clear();
    assert!(syms.syms.is_empty());
}

#[test]
fn freeze_eq_and_clear() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_atom();
    let i32_shape = shapes.push_atom();
    let type_shape = shapes.push_atom();
    let pair = shapes.push_product(&[bool_shape, i32_shape]);

    let mut stack = Stack::default();
    let mut syms = Syms::default();

    let v1 = syms.push_vars(&shapes, i32_shape);
    let p1 = stack.alloc_frame(&shapes, pair);
    let p1_a = shapes.project(p1, Delta::from_raw(0));
    let p1_b = shapes.project(p1, Delta::from_raw(1));
    stack.write_atom(&shapes, p1_a, Atom::Bool(true));
    syms.thaw(&shapes, &mut stack, p1_b, v1);
    assert_eq!(
        syms.read_atom(&shapes, v1),
        stack.atoms.read_atom(&shapes, p1_b)
    );
    let pair_sample = syms.push_vars(&shapes, pair);
    assert_eq!(syms.read_atom(&shapes, pair_sample), None);

    let p2 = stack.alloc_frame(&shapes, pair);
    stack.copy(&shapes, p2, p1);
    assert!(!stack.atoms.is_concrete(&shapes, p1));

    let s1 = syms.freeze(&shapes, &stack, p1);
    let s2 = syms.freeze(&shapes, &stack, p2);
    assert!(syms.eq(&shapes, s1, s2));

    let v2 = syms.push_vars(&shapes, i32_shape);
    let p3 = stack.alloc_frame(&shapes, pair);
    let p3_a = shapes.project(p3, Delta::from_raw(0));
    let p3_b = shapes.project(p3, Delta::from_raw(1));
    stack.write_atom(&shapes, p3_a, Atom::Bool(true));
    syms.thaw(&shapes, &mut stack, p3_b, v2);
    let s3 = syms.freeze(&shapes, &stack, p3);
    assert!(!syms.eq(&shapes, s1, s3));

    let pair_vars = syms.push_vars(&shapes, pair);
    let pair_dst = stack.alloc_frame(&shapes, pair);
    syms.thaw(&shapes, &mut stack, pair_dst, pair_vars);
    let thawed_a = stack
        .atoms
        .read_atom(&shapes, shapes.project(pair_dst, Delta::from_raw(0)));
    let thawed_b = stack
        .atoms
        .read_atom(&shapes, shapes.project(pair_dst, Delta::from_raw(1)));
    assert_ne!(thawed_a, thawed_b);
    let pair_frozen = syms.freeze(&shapes, &stack, pair_dst);
    assert!(syms.eq(&shapes, pair_vars, pair_frozen));
    let proj_a = shapes.project(pair_frozen, Delta::from_raw(0));
    let proj_b = shapes.project(pair_frozen, Delta::from_raw(1));
    assert_eq!(syms.read_atom(&shapes, proj_a), thawed_a);
    assert_eq!(syms.read_atom(&shapes, proj_b), thawed_b);
    let rebuilt = syms.atoms.push_product(&shapes, pair, [proj_a, proj_b]);
    assert!(syms.eq(&shapes, rebuilt, pair_frozen));

    let unit = shapes.push_product(&[]);
    let with_unit = shapes.push_product(&[unit, i32_shape]);
    let unit_val = syms.push_vars(&shapes, unit);
    let wrapped = syms
        .atoms
        .push_product(&shapes, with_unit, [unit_val, proj_b]);
    assert_eq!(
        syms.read_atom(&shapes, shapes.project(wrapped, Delta::from_raw(1))),
        thawed_b
    );

    let ty_frozen = syms.push_atom(&shapes, type_shape, Atom::Type(BuiltinType::I32));
    let ty = stack.alloc_frame(&shapes, type_shape);
    syms.thaw(&shapes, &mut stack, ty, ty_frozen);
    assert_eq!(
        stack.atoms.read_builtin_type(&shapes, ty),
        Some(BuiltinType::I32)
    );
    stack.write_atom(&shapes, ty, Atom::Type(BuiltinType::Bool));
    let ty_after_mutation = syms.freeze(&shapes, &stack, ty);
    assert!(!syms.eq(&shapes, ty_frozen, ty_after_mutation));

    syms.clear();
    assert!(syms.syms.is_empty());
    assert!(syms.atoms.is_empty());
}
