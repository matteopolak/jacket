//! Debug information nests a struct declared in another's body inside its owner, so each
//! `Box(T)` has its own `Item` and a debugger never takes one for the other
//! (`crates/jaic-llvm/src/debuginfo.rs`).
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};

const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Type_Info :: struct { type: u32; runtime_size: s64; }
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
    compile(MAIN, pointer_size)
}

/// `prepared_for` of the program `source`.
fn compile(source: &str, pointer_size: Option<u8>) -> Compiler {
    let mut fs = VirtualFs::default();

    fs.insert("/prelude.jai", PRELUDE.as_bytes());
    fs.insert("/main.jai", source.as_bytes());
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

const TAGGED: &str = "
Kind :: enum { CIRCLE; BOX; EMPTY; }
Vec :: struct { x: float; y: float; }
Shape :: union kind: Kind { .BOX ,, box: Vec; .CIRCLE ,, radius: float; }
Number :: union type: Type { s64 ,, whole: s64; float ,, real: float; }
Plain :: union { a: s64; b: float; }

main :: () #program_export {
    shape: Shape;
    number: Number;
    plain: Plain;
}
";

/// A tagged union's description says which tag value selects which member, so a debugger can
/// show only the member that holds a value.
#[test]
fn tagged_unions_say_which_tag_selects_which_member() {
    use jaic::ir::{DebugTagValue, DebugTypeKind};

    let compiler = compile(TAGGED, None);
    let types = &compiler.out.program.debug_types;
    let cases = |name: &str| {
        let ty = types.values().find(|t| t.name == name).expect("described");
        let DebugTypeKind::Struct {
            fields,
            tags,
            ..
        } = &ty.kind
        else {
            panic!("{name} is a struct");
        };

        tags.as_ref().map(|tags| {
            let cases: Vec<(String, String)> = tags
                .cases
                .iter()
                .map(|&(value, field)| {
                    let value = match value {
                        DebugTagValue::Int(v) => v.to_string(),
                        DebugTagValue::Type(key) => types[&key].name.clone(),
                    };

                    (value, fields[field as usize].name.clone())
                })
                .collect();

            (fields[tags.tag as usize].name.clone(), cases)
        })
    };
    let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(value, member)| (value.to_string(), member.to_string()))
            .collect()
    };

    assert_eq!(
        cases("Shape"),
        Some(("kind".into(), pairs(&[("1", "box"), ("0", "radius")])))
    );
    assert_eq!(
        cases("Number"),
        Some((
            "type".into(),
            pairs(&[("s64", "whole"), ("float32", "real")])
        ))
    );
    assert_eq!(cases("Plain"), None);
}

const USING: &str = "
Body :: struct { position: float; }
Player :: struct { using body: Body; other: Body; }
Named :: struct { using Body; }

main :: () #program_export {
    player: Player;
    named: Named;
}
";

/// The description marks a member whose own members are reached through it, so a tool can look
/// `player.position` up in `player.body`.
#[test]
fn members_brought_in_by_using_are_marked() {
    let compiler = compile(USING, None);
    let types = &compiler.out.program.debug_types;
    let members = |name: &str| {
        let ty = types.values().find(|t| t.name == name).expect("described");
        let jaic::ir::DebugTypeKind::Struct {
            fields, ..
        } = &ty.kind
        else {
            panic!("{name} is a struct");
        };

        fields
            .iter()
            .map(|f| (f.name.clone(), f.using))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        members("Player"),
        [("body".into(), true), ("other".into(), false)]
    );
    // An unnamed `using` member is its members, which are reached directly.
    assert_eq!(members("Named"), [("position".into(), false)]);
}
