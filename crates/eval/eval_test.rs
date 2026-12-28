use std::range::Range;

use eval::{Shape, ShapeKind, ShapeMember, Shapes};
use layout::{ByteLayout, Bytes, EvalBuf, SymId};

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<ShapeMember>(), 12);
    assert_eq!(size_of::<Shape>(), 28);
}

#[test]
fn product_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive(ByteLayout::new(1, 1));
    let i32_shape = shapes.push_primitive(ByteLayout::new(4, 4));

    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    assert_eq!(shapes.shapes[pair].layout, ByteLayout::new(8, 4));
    let ShapeKind::Product(fields) = shapes.shapes[pair].kind else {
        panic!("expected Product shape");
    };
    let members = &shapes.members[fields];
    assert_eq!(members[0].byte_off, Bytes::Const(0));
    assert_eq!(members[0].shape, bool_shape);
    assert_eq!(members[1].byte_off, Bytes::Const(4));
    assert_eq!(members[1].shape, i32_shape);

    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);
    assert_eq!(shapes.shapes[big].layout, ByteLayout::new(5, 1));
    assert!(shapes.byte_exprs.exprs.is_empty());
}

#[test]
fn union_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive(ByteLayout::new(1, 1));
    let i32_shape = shapes.push_primitive(ByteLayout::new(4, 4));
    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);

    let callee_union = shapes.push_union(&[pair, big]);
    assert_eq!(shapes.shapes[callee_union].layout, ByteLayout::new(8, 4));
    let ShapeKind::Union(variants) = shapes.shapes[callee_union].kind else {
        panic!("expected Union shape");
    };
    let members = &shapes.members[variants];
    assert_eq!(members[0].byte_off, Bytes::Const(0));
    assert_eq!(members[1].byte_off, Bytes::Const(0));
    assert_eq!(members[0].shape, pair);
    assert_eq!(members[1].shape, big);
    assert!(shapes.byte_exprs.exprs.is_empty());
}

#[test]
fn symbolic_shapes_resolve_when_substituted() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive(ByteLayout::new(1, 1));
    let i32_shape = shapes.push_primitive(ByteLayout::new(4, 4));
    let t_sym = SymId::from_raw(0);
    let expr_start = shapes.byte_exprs.exprs.next_idx();
    let t_shape = shapes.push_symbolic(t_sym);

    let wrapper = shapes.push_product(&[bool_shape, t_shape, i32_shape]);
    let wrapper_layout = shapes.shapes[wrapper].layout;
    let ShapeKind::Product(fields) = shapes.shapes[wrapper].kind else {
        panic!("expected Product shape");
    };
    let off_flag = shapes.members[fields][0].byte_off;
    let off_x = shapes.members[fields][1].byte_off;
    let off_tag = shapes.members[fields][2].byte_off;

    let five_bytes = shapes.push_primitive(ByteLayout::new(5, 1));
    let union = shapes.push_union(&[t_shape, five_bytes]);
    let union_layout = shapes.shapes[union].layout;
    let range = Range {
        start: expr_start,
        end: shapes.byte_exprs.exprs.next_idx(),
    };

    assert_eq!(off_flag, Bytes::Const(0));
    assert!(matches!(off_x, Bytes::Expr(_)));
    assert!(matches!(off_tag, Bytes::Expr(_)));

    let mut buf = EvalBuf::default();
    buf.eval(&shapes.byte_exprs, range, |s| {
        (s == t_sym).then_some((4, 4))
    })
    .unwrap();
    assert_eq!(buf.layout(wrapper_layout), (12, 4));
    assert_eq!(buf.bytes(off_flag), 0);
    assert_eq!(buf.bytes(off_x), 4);
    assert_eq!(buf.bytes(off_tag), 8);
    assert_eq!(buf.layout(union_layout), (8, 4));
}
