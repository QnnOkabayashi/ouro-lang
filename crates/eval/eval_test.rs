use eval::{FnDef, Inst};

#[test]
fn dense_struct_sizes() {
    assert_eq!(size_of::<Inst>(), 16);
    assert_eq!(size_of::<FnDef>(), 16);
}
