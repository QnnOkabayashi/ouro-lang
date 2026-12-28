use atoms::{Atom, Atoms};
use index_vec::Delta;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Atom>(), 8);
}

#[test]
fn atoms_alloc() {
    let mut atoms = Atoms::default();
    let range = atoms.alloc(Delta::from_raw(4));
    assert_eq!(&atoms.atoms[range], &[Atom::Uninit; 4]);
}
