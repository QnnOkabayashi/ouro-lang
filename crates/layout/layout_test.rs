use layout::{ByteExpr, ByteExprs, Bytes, Layout, SymId};

#[test]
fn dense_struct_sizes() {
    assert_eq!(std::mem::size_of::<Layout>(), 16);
    assert_eq!(std::mem::size_of::<ByteExpr>(), 12);
    assert_eq!(std::mem::size_of::<Bytes>(), 8);
}

#[test]
fn const_byte_ops_fold_without_allocating() {
    let mut exprs = ByteExprs::default();
    assert_eq!(exprs.add(Bytes::Const(1), Bytes::Const(4)), Bytes::Const(5));
    assert_eq!(exprs.max(Bytes::Const(1), Bytes::Const(4)), Bytes::Const(4));
    assert_eq!(
        exprs.max_align(Bytes::Const(1), Bytes::Const(4)),
        Bytes::Const(4)
    );
    assert_eq!(
        exprs.align_up(Bytes::Const(5), Bytes::Const(4)),
        Bytes::Const(8)
    );
    assert!(exprs.exprs.is_empty());
}

#[test]
fn symbolic_exprs_canonicalize_and_clear() {
    let mut exprs = ByteExprs::default();
    let t = exprs.size_of(SymId::from_raw(0));
    let u = exprs.size_of(SymId::from_raw(1));

    let Bytes::Expr(tu) = exprs.add(t, u) else {
        panic!("expected Expr");
    };
    let Bytes::Expr(ut) = exprs.add(u, t) else {
        panic!("expected Expr");
    };
    assert_eq!(exprs.exprs[tu], exprs.exprs[ut]);
    assert_eq!(exprs.max(t, t), t);

    exprs.clear();
    assert!(exprs.exprs.is_empty());
}

#[test]
fn layout_append_union_and_pad() {
    let mut exprs = ByteExprs::default();
    let b = Layout::new(1, 1);
    let i = Layout::new(4, 4);

    let (l, off0) = exprs.append(Layout::ZERO, b);
    let (l, off1) = exprs.append(l, i);
    assert_eq!(off0, Bytes::Const(0));
    assert_eq!(off1, Bytes::Const(4));
    assert_eq!(exprs.pad(l), Layout::new(8, 4));

    let five_bytes = Layout::new(5, 1);
    let u = exprs.union(five_bytes, i);
    assert_eq!(exprs.pad(u), Layout::new(8, 4));
    assert!(exprs.exprs.is_empty());
}
