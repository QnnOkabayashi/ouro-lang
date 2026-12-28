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
    let v1 = syms.push_var();
    let v2 = syms.push_var();

    let p1 = values.alloc_frame(&shapes, pair);
    let p1_a = values.project(&shapes, p1, Delta::from_raw(0));
    let p1_b = values.project(&shapes, p1, Delta::from_raw(1));
    values.write_atom(&shapes, p1_a, Atom::Bool(true));
    values.write_atom(&shapes, p1_b, Atom::Sym(v1));

    let p2 = values.alloc_frame(&shapes, pair);
    values.copy_place(&shapes, p2, p1);
    assert!(!values.is_concrete(&shapes, p1));

    let s1 = syms.freeze(&shapes, &values, p1);
    let s2 = syms.freeze(&shapes, &values, p2);
    assert!(syms.eq(&shapes, s1, s2));

    let p3 = values.alloc_frame(&shapes, pair);
    let p3_a = values.project(&shapes, p3, Delta::from_raw(0));
    let p3_b = values.project(&shapes, p3, Delta::from_raw(1));
    values.write_atom(&shapes, p3_a, Atom::Bool(true));
    values.write_atom(&shapes, p3_b, Atom::Sym(v2));
    let s3 = syms.freeze(&shapes, &values, p3);
    assert!(!syms.eq(&shapes, s1, s3));

    let ty = values.alloc_frame(&shapes, type_shape);
    values.write_atom(&shapes, ty, Atom::Type(BuiltinType::I32));
    let ty_frozen = syms.freeze(&shapes, &values, ty);
    values.write_atom(&shapes, ty, Atom::Type(BuiltinType::Bool));
    let ty_after_mutation = syms.freeze(&shapes, &values, ty);
    assert!(!syms.eq(&shapes, ty_frozen, ty_after_mutation));

    syms.clear();
    assert!(syms.syms.is_empty());
    assert!(syms.frozen.is_empty());
}
