use eval::{Shape, ShapeKind, ShapeMember, Shapes};
use index_vec::Delta;
use layout::SymId;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<ShapeMember>(), 8);
    assert_eq!(size_of::<Shape>(), 16);
}

#[test]
fn product_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive();
    let i32_shape = shapes.push_primitive();

    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    assert_eq!(shapes.shapes[pair].atom_count, Delta::from_raw(2));
    let ShapeKind::Product(fields) = shapes.shapes[pair].kind else {
        panic!("expected Product shape");
    };
    let members = &shapes.members[fields];
    assert_eq!(members[0].atom_off, Delta::from_raw(0));
    assert_eq!(members[0].shape, bool_shape);
    assert_eq!(members[1].atom_off, Delta::from_raw(1));
    assert_eq!(members[1].shape, i32_shape);

    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);
    assert_eq!(shapes.shapes[big].atom_count, Delta::from_raw(5));
}

#[test]
fn union_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive();
    let i32_shape = shapes.push_primitive();
    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);

    let callee_union = shapes.push_union(&[pair, big]);
    assert_eq!(shapes.shapes[callee_union].atom_count, Delta::from_raw(5));
    let ShapeKind::Union(variants) = shapes.shapes[callee_union].kind else {
        panic!("expected Union shape");
    };
    let members = &shapes.members[variants];
    assert_eq!(members[0].atom_off, Delta::ZERO);
    assert_eq!(members[1].atom_off, Delta::ZERO);
    assert_eq!(members[0].shape, pair);
    assert_eq!(members[1].shape, big);
}

#[test]
fn symbolic_shapes() {
    let mut shapes = Shapes::default();
    let t_sym = SymId::from_raw(0);
    let t_shape = shapes.push_symbolic(t_sym);
    assert_eq!(shapes.shapes[t_shape].atom_count, Delta::ONE);
    assert_eq!(shapes.shapes[t_shape].kind, ShapeKind::Symbolic(t_sym));
}
