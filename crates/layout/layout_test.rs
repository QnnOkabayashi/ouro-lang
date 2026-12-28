use std::range::Range;

use layout::{ByteExpr, ByteExprs, ByteLayout, Bytes, EvalBuf, SymId};

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<ByteLayout>(), 16);
    assert_eq!(size_of::<ByteExpr>(), 12);
    assert_eq!(size_of::<Bytes>(), 8);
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
    let b = ByteLayout::new(1, 1);
    let i = ByteLayout::new(4, 4);

    let (l, off0) = exprs.append(ByteLayout::ZERO, b);
    let (l, off1) = exprs.append(l, i);
    assert_eq!(off0, Bytes::Const(0));
    assert_eq!(off1, Bytes::Const(4));
    assert_eq!(exprs.pad(l), ByteLayout::new(8, 4));

    let five_bytes = ByteLayout::new(5, 1);
    let u = exprs.union(five_bytes, i);
    assert_eq!(exprs.pad(u), ByteLayout::new(8, 4));
    assert!(exprs.exprs.is_empty());
}

#[test]
fn symbolic_layouts_resolve_when_substituted() {
    let mut exprs = ByteExprs::default();
    let b = ByteLayout::new(1, 1);
    let i = ByteLayout::new(4, 4);

    let unrelated_sym = SymId::from_raw(99);
    let unrelated = exprs.sym_layout(unrelated_sym);
    let _ = exprs.append(b, unrelated);

    let t_sym = SymId::from_raw(0);
    let u_sym = SymId::from_raw(1);

    let start = exprs.exprs.next_idx();
    let t = exprs.sym_layout(t_sym);
    let (l, off_flag) = exprs.append(ByteLayout::ZERO, b);
    let (l, off_x) = exprs.append(l, t);
    let (l, off_tag) = exprs.append(l, i);
    let wrapper = exprs.pad(l);
    let five_bytes = ByteLayout::new(5, 1);
    let union = exprs.union(t, five_bytes);
    let union = exprs.pad(union);
    let wrapper_range = Range {
        start,
        end: exprs.exprs.next_idx(),
    };

    assert_eq!(off_flag, Bytes::Const(0));
    assert!(matches!(off_x, Bytes::Expr(_)));
    assert!(matches!(off_tag, Bytes::Expr(_)));

    let mut buf = EvalBuf::default();
    buf.eval(&exprs, wrapper_range, |s| {
        assert_ne!(s, unrelated_sym);
        (s == t_sym).then_some((4, 4))
    })
    .unwrap();
    assert_eq!(buf.layout(wrapper), (12, 4));
    assert_eq!(buf.bytes(off_flag), 0);
    assert_eq!(buf.bytes(off_x), 4);
    assert_eq!(buf.bytes(off_tag), 8);
    assert_eq!(buf.layout(union), (8, 4));

    buf.eval(&exprs, wrapper_range, |s| (s == t_sym).then_some((1, 1)))
        .unwrap();
    assert_eq!(buf.layout(wrapper), (8, 4));
    assert_eq!(buf.bytes(off_flag), 0);
    assert_eq!(buf.bytes(off_x), 1);
    assert_eq!(buf.bytes(off_tag), 4);
    assert_eq!(buf.layout(union), (5, 1));

    assert_eq!(buf.eval(&exprs, wrapper_range, |_| None), Err(t_sym));

    let pair_start = exprs.exprs.next_idx();
    let t2 = exprs.sym_layout(t_sym);
    let u2 = exprs.sym_layout(u_sym);
    let (pair, _) = exprs.append(ByteLayout::ZERO, t2);
    let (pair, _) = exprs.append(pair, u2);
    let pair = exprs.pad(pair);
    let pair_range = Range {
        start: pair_start,
        end: exprs.exprs.next_idx(),
    };

    buf.eval(&exprs, pair_range, |s| match s {
        s if s == t_sym => Some((1, 1)),
        s if s == u_sym => Some((4, 4)),
        _ => None,
    })
    .unwrap();
    assert_eq!(buf.layout(pair), (8, 4));
}
