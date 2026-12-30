use index_vec::Delta;
use shape::{Atom, Shapes};
use stack::Stack;

#[test]
fn inlined_frame_reuses_union_slots_in_place() {
    let mut shapes = Shapes::default();
    let i32_shape = shapes.push_atom();
    let inc_frame = shapes.push_product(&[i32_shape, i32_shape]);
    let callees = shapes.push_union(&[inc_frame, inc_frame]);
    let main_frame = shapes.push_product(&[i32_shape, i32_shape, i32_shape, callees]);

    let mut stack = Stack::default();
    let root = stack.alloc_frame(&shapes, main_frame);
    assert_eq!(stack.atoms.len(), 5);
    assert!(
        stack
            .value_atoms(&shapes, root)
            .iter()
            .all(|&a| a == Atom::Uninit)
    );

    let ret = stack.project(&shapes, root, Delta::from_raw(0));
    let a = stack.project(&shapes, root, Delta::from_raw(1));
    let b = stack.project(&shapes, root, Delta::from_raw(2));
    let callee_slot = stack.project(&shapes, root, Delta::from_raw(3));

    let call0 = stack.project(&shapes, callee_slot, Delta::from_raw(0));
    let c0_x = stack.project(&shapes, call0, Delta::from_raw(0));
    let c0_ret = stack.project(&shapes, call0, Delta::from_raw(1));
    stack.write_atom(&shapes, c0_x, Atom::I32(10));
    stack.copy(&shapes, c0_ret, c0_x);
    stack.copy(&shapes, a, c0_ret);

    let call1 = stack.project(&shapes, callee_slot, Delta::from_raw(1));
    assert_eq!(call1.start, call0.start);
    let c1_x = stack.project(&shapes, call1, Delta::from_raw(0));
    let c1_ret = stack.project(&shapes, call1, Delta::from_raw(1));
    stack.write_atom(&shapes, c1_x, Atom::I32(20));
    stack.copy(&shapes, c1_ret, c1_x);
    stack.copy(&shapes, b, c1_ret);

    stack.copy(&shapes, ret, b);

    assert_eq!(stack.atoms.len(), 5);
    assert_eq!(stack.read_i32(&shapes, a), Some(10));
    assert_eq!(stack.read_i32(&shapes, b), Some(20));
    assert_eq!(stack.read_i32(&shapes, ret), Some(20));
    assert!(stack.is_concrete(&shapes, root));

    stack.free_frame(&shapes, root);
    assert!(stack.atoms.is_empty());
}

#[test]
fn zero_atom_frames() {
    let mut shapes = Shapes::default();
    let atom = shapes.push_atom();
    let unit = shapes.push_product(&[]);
    let pair = shapes.push_product(&[atom, unit]);

    let mut stack = Stack::default();
    let root = stack.alloc_frame(&shapes, pair);
    let f0 = stack.project(&shapes, root, Delta::from_raw(0));
    let f1 = stack.project(&shapes, root, Delta::from_raw(1));
    assert_eq!(f0.shape, atom);
    assert_eq!(f1.shape, unit);
    assert_eq!(stack.atoms.len(), 1);

    let unit_root = stack.alloc_frame(&shapes, unit);
    assert_eq!(stack.atoms.len(), 1);
    stack.free_frame(&shapes, unit_root);
    stack.free_frame(&shapes, root);
    assert!(stack.atoms.is_empty());
}
