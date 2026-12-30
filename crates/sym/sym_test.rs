use atom::{Atom, BuiltinType};
use index_vec::Delta;
use shape::Shapes;
use sym::{Frozen, Syms};
use values::Values;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Frozen>(), 8);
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

    let mut values = Values::default();
    let mut syms = Syms::default();

    let v1 = syms.push_vars(&shapes, i32_shape);
    let p1 = values.alloc_frame(&shapes, pair);
    let p1_a = values.project(&shapes, p1, Delta::from_raw(0));
    let p1_b = values.project(&shapes, p1, Delta::from_raw(1));
    values.write_atom(&shapes, p1_a, Atom::Bool(true));
    syms.thaw(&shapes, &mut values, p1_b, v1);
    assert_eq!(syms.read_atom(&shapes, v1), values.read_atom(&shapes, p1_b));
    let pair_sample = syms.push_vars(&shapes, pair);
    assert_eq!(syms.read_atom(&shapes, pair_sample), None);

    let p2 = values.alloc_frame(&shapes, pair);
    values.copy(&shapes, p2, p1);
    assert!(!values.is_concrete(&shapes, p1));

    let s1 = syms.freeze(&shapes, &values, p1);
    let s2 = syms.freeze(&shapes, &values, p2);
    assert!(syms.eq(&shapes, s1, s2));

    let v2 = syms.push_vars(&shapes, i32_shape);
    let p3 = values.alloc_frame(&shapes, pair);
    let p3_a = values.project(&shapes, p3, Delta::from_raw(0));
    let p3_b = values.project(&shapes, p3, Delta::from_raw(1));
    values.write_atom(&shapes, p3_a, Atom::Bool(true));
    syms.thaw(&shapes, &mut values, p3_b, v2);
    let s3 = syms.freeze(&shapes, &values, p3);
    assert!(!syms.eq(&shapes, s1, s3));

    let pair_vars = syms.push_vars(&shapes, pair);
    let pair_dst = values.alloc_frame(&shapes, pair);
    syms.thaw(&shapes, &mut values, pair_dst, pair_vars);
    let thawed_a = values.read_atom(
        &shapes,
        values.project(&shapes, pair_dst, Delta::from_raw(0)),
    );
    let thawed_b = values.read_atom(
        &shapes,
        values.project(&shapes, pair_dst, Delta::from_raw(1)),
    );
    assert_ne!(thawed_a, thawed_b);
    let pair_frozen = syms.freeze(&shapes, &values, pair_dst);
    assert!(syms.eq(&shapes, pair_vars, pair_frozen));

    let ty_frozen = syms.push_atom(&shapes, type_shape, Atom::Type(BuiltinType::I32));
    let ty = values.alloc_frame(&shapes, type_shape);
    syms.thaw(&shapes, &mut values, ty, ty_frozen);
    assert_eq!(
        values.read_builtin_type(&shapes, ty),
        Some(BuiltinType::I32)
    );
    values.write_atom(&shapes, ty, Atom::Type(BuiltinType::Bool));
    let ty_after_mutation = syms.freeze(&shapes, &values, ty);
    assert!(!syms.eq(&shapes, ty_frozen, ty_after_mutation));

    syms.clear();
    assert!(syms.syms.is_empty());
    assert!(syms.frozen.is_empty());
}
