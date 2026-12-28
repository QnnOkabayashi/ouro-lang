use ouro_eval::{Layout, Shape, ShapeKind, ShapeMember, Shapes};

#[test]
fn dense_struct_sizes() {
    assert_eq!(std::mem::size_of::<Layout>(), 8);
    assert_eq!(std::mem::size_of::<ShapeMember>(), 8);
    assert_eq!(std::mem::size_of::<Shape>(), 20);
}

#[test]
fn layout_append_union_and_pad() {
    let b = Layout::new(1, 1);
    let i = Layout::new(4, 4);

    let (l, off0) = Layout::ZERO.append(b);
    let (l, off1) = l.append(i);
    assert_eq!(off0, 0);
    assert_eq!(off1, 4);
    assert_eq!(l.pad(), Layout::new(8, 4));

    let five_bytes = Layout::new(5, 1);
    assert_eq!(five_bytes.union(i).pad(), Layout::new(8, 4));
}

#[test]
fn product_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive(Layout::new(1, 1));
    let i32_shape = shapes.push_primitive(Layout::new(4, 4));

    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    assert_eq!(shapes.shapes[pair].layout, Layout::new(8, 4));
    let ShapeKind::Product(fields) = shapes.shapes[pair].kind else {
        panic!("expected Product shape");
    };
    let members = &shapes.members[fields];
    assert_eq!(members[0].byte_off, 0);
    assert_eq!(members[0].shape, bool_shape);
    assert_eq!(members[1].byte_off, 4);
    assert_eq!(members[1].shape, i32_shape);

    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);
    assert_eq!(shapes.shapes[big].layout, Layout::new(5, 1));
}

#[test]
fn union_shapes() {
    let mut shapes = Shapes::default();
    let bool_shape = shapes.push_primitive(Layout::new(1, 1));
    let i32_shape = shapes.push_primitive(Layout::new(4, 4));
    let pair = shapes.push_product(&[bool_shape, i32_shape]);
    let big = shapes.push_product(&[bool_shape, bool_shape, bool_shape, bool_shape, bool_shape]);

    let callee_union = shapes.push_union(&[pair, big]);
    assert_eq!(shapes.shapes[callee_union].layout, Layout::new(8, 4));
    let ShapeKind::Union(variants) = shapes.shapes[callee_union].kind else {
        panic!("expected Union shape");
    };
    let members = &shapes.members[variants];
    assert_eq!(members[0].byte_off, 0);
    assert_eq!(members[1].byte_off, 0);
    assert_eq!(members[0].shape, pair);
    assert_eq!(members[1].shape, big);
}
