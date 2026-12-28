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

    let callee_slot = values.project(&shapes, root, Delta::from_raw(3));

    let call0 = values.project(&shapes, callee_slot, Delta::from_raw(0));
    let c0_x = values.project(&shapes, call0, Delta::from_raw(0));
    let c0_ret = values.project(&shapes, call0, Delta::from_raw(1));
    let c0_x_atom = values.places[c0_x].value.start;
    let c0_ret_atom = values.places[c0_ret].value.start;
    values.places.truncate(call0);

    let call1 = values.project(&shapes, callee_slot, Delta::from_raw(1));
    let c1_x = values.project(&shapes, call1, Delta::from_raw(0));
    let c1_ret = values.project(&shapes, call1, Delta::from_raw(1));
    assert_eq!(values.places[c1_x].value.start, c0_x_atom);
    assert_eq!(values.places[c1_ret].value.start, c0_ret_atom);
    values.places.truncate(call1);

    assert_eq!(values.atoms.len(), 5);
    assert_eq!(values.places.next_idx(), call0);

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
