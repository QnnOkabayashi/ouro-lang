use sym::Syms;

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
