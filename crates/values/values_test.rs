use atom::Atom;
use index_vec::Delta;
use shape::Shapes;
use values::{Place, Values};

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Place>(), 16);
}

#[test]
fn inlined_frame_reuses_union_slots_in_place() {
    let mut shapes = Shapes::default();
    let i32_shape = shapes.push_atom();
    let inc_frame = shapes.push_product(&[i32_shape, i32_shape]);
    let callees = shapes.push_union(&[inc_frame, inc_frame]);
    let main_frame = shapes.push_product(&[i32_shape, i32_shape, i32_shape, callees]);

    let mut values = Values::default();
    let root = values.alloc_frame(&shapes, main_frame);
    assert_eq!(values.atoms.len(), 5);
    assert!(
        values
            .place_atoms(&shapes, root)
            .iter()
            .all(|&a| a == Atom::Uninit)
    );

    let ret = values.project(&shapes, root, Delta::from_raw(0));
    let a = values.project(&shapes, root, Delta::from_raw(1));
    let b = values.project(&shapes, root, Delta::from_raw(2));
    let callee_slot = values.project(&shapes, root, Delta::from_raw(3));

    let call0 = values.project(&shapes, callee_slot, Delta::from_raw(0));
    let c0_x = values.project(&shapes, call0, Delta::from_raw(0));
    let c0_ret = values.project(&shapes, call0, Delta::from_raw(1));
    values.write_atom(&shapes, c0_x, Atom::I32(10));
    values.copy_place(&shapes, c0_ret, c0_x);
    values.copy_place(&shapes, a, c0_ret);
    values.places.truncate(call0);

    let call1 = values.project(&shapes, callee_slot, Delta::from_raw(1));
    let c1_x = values.project(&shapes, call1, Delta::from_raw(0));
    let c1_ret = values.project(&shapes, call1, Delta::from_raw(1));
    values.write_atom(&shapes, c1_x, Atom::I32(20));
    values.copy_place(&shapes, c1_ret, c1_x);
    values.copy_place(&shapes, b, c1_ret);
    values.places.truncate(call1);

    values.copy_place(&shapes, ret, b);

    assert_eq!(values.atoms.len(), 5);
    assert_eq!(values.places.next_idx(), call0);
    assert_eq!(values.read_i32(&shapes, a), Some(10));
    assert_eq!(values.read_i32(&shapes, b), Some(20));
    assert_eq!(values.read_i32(&shapes, ret), Some(20));
    assert!(values.is_concrete(&shapes, root));

    values.free_frame(root);
    assert!(values.atoms.is_empty());
    assert!(values.places.is_empty());
}

#[test]
fn parent_links_and_zero_atom_frames() {
    let mut shapes = Shapes::default();
    let atom = shapes.push_atom();
    let unit = shapes.push_product(&[]);
    let pair = shapes.push_product(&[atom, unit]);

    let mut values = Values::default();
    let root = values.alloc_frame(&shapes, pair);
    assert_eq!(values.places[root].parent(), None);
    let f0 = values.project(&shapes, root, Delta::from_raw(0));
    let f1 = values.project(&shapes, root, Delta::from_raw(1));
    assert_eq!(values.places[f0].parent(), Some((root, Delta::from_raw(0))));
    assert_eq!(values.places[f1].parent(), Some((root, Delta::from_raw(1))));
    assert_eq!(values.atoms.len(), 1);

    let unit_root = values.alloc_frame(&shapes, unit);
    assert_eq!(values.atoms.len(), 1);
    values.free_frame(unit_root);
    values.free_frame(root);
    assert!(values.atoms.is_empty());
    assert!(values.places.is_empty());
}
