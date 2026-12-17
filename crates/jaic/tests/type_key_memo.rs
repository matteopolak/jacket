//! Ours: how jaic's own caches and records behave
//! Reading a type for its key copies none of its members, and a type's key is made once.
//! Ours: Jaic's own cache of type keys: reading a key copies no members and makes the key once.
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};


#[test]
fn a_type_key_is_made_once_and_reading_a_type_shares_its_members() {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .compile_sources(&[ProgramSource::String(
            "Color :: enum { red; green; blue; }\nmain :: () { }".into(),
        )])
        .expect("the program checks");

    let id = compiler
        .ty
        .types
        .enums
        .iter()
        .position(|info| info.name.as_str() == "Color")
        .expect("the enum");
    let info = compiler.ty.types.enums[id].clone();

    // Reading an enum for its name and span copies no members.
    assert!(Arc::ptr_eq(
        &info.members,
        &compiler.ty.types.enums[id].members
    ));
    assert_eq!(info.members.len(), 3);

    let ty = compiler
        .ty
        .types
        .find(&jaic::types::TypeKind::Enum(jaic::types::EnumId(id as u32)))
        .expect("the enum's type");
    let before = compiler.meta.type_keys.len();
    let first = compiler.type_key(ty);

    assert_eq!(compiler.meta.type_keys.len(), before + 1);
    assert_eq!(compiler.type_key(ty), first);
    assert_eq!(compiler.meta.type_keys.len(), before + 1);
}
