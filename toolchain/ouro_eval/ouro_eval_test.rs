use ouro_eval::Layout;

#[test]
fn dense_struct_sizes() {
    assert_eq!(std::mem::size_of::<Layout>(), 8);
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
