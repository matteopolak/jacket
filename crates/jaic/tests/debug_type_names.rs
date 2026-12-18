//! Debug information nests a struct declared in another's body inside its owner, so each
//! `Box(T)` has its own `Item` and a debugger never takes one for the other
//! (docs/maintainers/changing/targets/debug-info.md).
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};

const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Source_Code_Location :: struct { fully_pathed_filename: string; line_number: s64; character_number: s64; }";

const MAIN: &str = "
Box :: struct (T: Type) {
    Item :: struct { value: T; }
    items: [] Item;
}

main :: () #program_export {
    a: Box(int);
    b: Box(float);
    text := \"x\";
}
";

/// Compile `MAIN` with debug information and prepare its output, as writing an executable does.
fn prepared() -> Compiler {
    prepared_for(None)
}

/// As `prepared`, with data pointers of `pointer_size` bytes when given.
fn prepared_for(pointer_size: Option<u8>) -> Compiler {
    let mut fs = VirtualFs::default();

    fs.insert("/prelude.jai", PRELUDE.as_bytes());
    fs.insert("/main.jai", MAIN.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.debug_info = true;
    options.preload = Some(Path::new("/prelude.jai").to_path_buf());

    if let Some(pointer_size) = pointer_size {
        options.layout.pointer_size = pointer_size;
        options.layout.pointer_align = pointer_size;
    }

    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|e| e.render(&compiler.src.sources))
        .unwrap();
    compiler
        .prepare_compiled_output()
        .map_err(|e| e.render(&compiler.src.sources))
        .unwrap();
    compiler
}

#[test]
fn nested_structs_are_scoped_to_their_owner() {
    let compiler = prepared();
    let types = &compiler.out.program.debug_types;
    let owners: BTreeSet<&str> = types
        .values()
        .filter(|t| t.name == "Item")
        .map(|t| {
            let owner = t.scope.expect("`Item` is scoped to its `Box`");

            types[&owner].name.as_str()
        })
        .collect();
    let names: BTreeSet<&str> = types.values().map(|t| t.name.as_str()).collect();

    assert_eq!(owners, BTreeSet::from(["Box(float32)", "Box(s64)"]));
    assert!(names.contains("[] Box(s64)::Item"), "{names:?}");
    assert!(names.contains("[] Box(float32)::Item"), "{names:?}");
    assert!(
        types
            .values()
            .filter(|t| t.name.starts_with("Box("))
            .all(|t| t.scope.is_none()),
        "a top-level struct has no owner"
    );
}

#[test]
fn the_character_pointer_is_as_wide_as_the_target_pointer() {
    // `string.data` is a pointer to a real character type, which has the target's size: the host's
    // when none is given.
    for (pointer_size, width) in [(None, std::mem::size_of::<usize>() as u64), (Some(4), 4)] {
        let compiler = prepared_for(pointer_size);
        let types = &compiler.out.program.debug_types;
        let string = types
            .values()
            .find(|t| t.name == "string")
            .expect("the string type");
        let jaic::ir::DebugTypeKind::Struct {
            fields, ..
        } = &string.kind
        else {
            panic!("string is a struct");
        };
        let data = fields.iter().find(|f| f.name == "data").unwrap();
        let pointer = &types[&data.ty];

        assert!(matches!(pointer.kind, jaic::ir::DebugTypeKind::Pointer(_)));
        assert!(
            types.keys().all(|&key| key < u32::MAX - 16),
            "a stand-in key"
        );

        assert_eq!(pointer.size, width, "{pointer_size:?}");
    }
}
