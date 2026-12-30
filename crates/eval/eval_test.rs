use atom::{Atom, BuiltinType};
use eval::{Evaluator, FnDef, Inst, Program};
use index_vec::Delta;
use values::Values;

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Inst>(), 16);
    assert_eq!(size_of::<FnDef>(), 16);
}

#[test]
fn call_id_and_reuse_union_callee_slots() {
    let mut program = Program::default();
    let atom = program.shapes.push_atom();
    let pair = program.shapes.push_product(&[atom, atom]);
    let id_frame = program.shapes.push_product(&[atom, atom]);
    let callees = program.shapes.push_union(&[id_frame, id_frame]);
    let main_frame = program.shapes.push_product(&[pair, callees]);

    let id_fn = program.push_fn(
        id_frame,
        atom,
        &[Inst::Return {
            src: Delta::from_raw(1),
        }],
    );

    let ret_a = Delta::from_raw(0);
    let ret_b = Delta::from_raw(1);
    let call_frame = Delta::from_raw(2);
    let p_t = Delta::from_raw(2);
    let p_x = Delta::from_raw(3);
    let main_fn = program.push_fn(
        main_frame,
        pair,
        &[
            Inst::WriteAtom {
                dst: p_t,
                val: Atom::Type(BuiltinType::I32),
            },
            Inst::WriteAtom {
                dst: p_x,
                val: Atom::I32(10),
            },
            Inst::Call {
                frame: call_frame,
                callee: id_fn,
                ret_dst: ret_a,
            },
            Inst::WriteAtom {
                dst: p_t,
                val: Atom::Type(BuiltinType::I32),
            },
            Inst::WriteAtom {
                dst: p_x,
                val: Atom::I32(42),
            },
            Inst::Call {
                frame: call_frame,
                callee: id_fn,
                ret_dst: ret_b,
            },
            Inst::Return {
                src: Delta::from_raw(0),
            },
        ],
    );

    let mut values = Values::default();
    let out = values.alloc_frame(&program.shapes, pair);
    let root = values.alloc_frame(&program.shapes, main_frame);
    let places_before = values.places.next_idx();

    let mut evaluator = Evaluator::default();
    evaluator.eval(&program, &mut values, main_fn, root, out);

    assert_eq!(values.atoms.len(), 6);
    assert_eq!(values.places.next_idx(), places_before);
    let out_a = values.project(&program.shapes, out, Delta::from_raw(0));
    let out_b = values.project(&program.shapes, out, Delta::from_raw(1));
    assert_eq!(values.read_i32(&program.shapes, out_a), Some(10));
    assert_eq!(values.read_i32(&program.shapes, out_b), Some(42));

    values.free_frame(root);
    values.free_frame(out);
    assert!(values.atoms.is_empty());
    assert!(values.places.is_empty());
}

#[test]
fn nested_calls_unit_fn_and_evaluator_reuse() {
    let mut program = Program::default();
    let atom = program.shapes.push_atom();
    let unit = program.shapes.push_product(&[]);
    let inner_frame = program.shapes.push_product(&[atom]);
    let mid_callees = program.shapes.push_union(&[inner_frame]);
    let mid_frame = program.shapes.push_product(&[atom, atom, mid_callees]);
    let unit_frame = program.shapes.push_product(&[unit]);

    let inner_fn = program.push_fn(
        inner_frame,
        atom,
        &[Inst::Return {
            src: Delta::from_raw(0),
        }],
    );

    let mid_fn = program.push_fn(
        mid_frame,
        atom,
        &[
            Inst::Copy {
                dst: Delta::from_raw(2),
                src: Delta::from_raw(1),
                count: Delta::ONE,
            },
            Inst::Call {
                frame: Delta::from_raw(2),
                callee: inner_fn,
                ret_dst: Delta::from_raw(0),
            },
            Inst::Return {
                src: Delta::from_raw(0),
            },
        ],
    );

    let unit_fn = program.push_fn(
        unit_frame,
        unit,
        &[Inst::Return {
            src: Delta::from_raw(0),
        }],
    );

    let mut values = Values::default();
    let mut evaluator = Evaluator::default();

    for n in [7, 99] {
        let out = values.alloc_frame(&program.shapes, atom);
        let root = values.alloc_frame(&program.shapes, mid_frame);
        let root_arg = values.project(&program.shapes, root, Delta::from_raw(1));
        values.write_atom(&program.shapes, root_arg, Atom::I32(n));

        evaluator.eval(&program, &mut values, mid_fn, root, out);
        assert_eq!(values.read_i32(&program.shapes, out), Some(n));

        values.free_frame(root);
        values.free_frame(out);
    }

    let unit_out = values.alloc_frame(&program.shapes, unit);
    let unit_root = values.alloc_frame(&program.shapes, unit_frame);
    evaluator.eval(&program, &mut values, unit_fn, unit_root, unit_out);
    values.free_frame(unit_root);
    values.free_frame(unit_out);
    assert!(values.atoms.is_empty());
    assert!(values.places.is_empty());
}
