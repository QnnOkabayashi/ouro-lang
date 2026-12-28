use atom::Atom;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Atom>(), 8);
}
