//! The code generation library (`jaic-backend`) writes the same object a direct `jaic-llvm` call
//! does, and the loader refuses what is not that library.
use std::path::PathBuf;

use jaic_native::backend;
use test_support::{TempDir, backend as support, toolchain};

/// The release driver's allocator, which the library does not share: memory that one side allocates
/// and the other frees aborts here, as it would there.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// `libjaic_backend` of this build, built here when the test run did not (`cargo test` builds a
/// cdylib crate's tests, not its library).
fn library() -> PathBuf {
    toolchain::workspace_file("jaic-backend", &[], backend::library_name())
}

#[test]
fn the_library_emits_what_a_direct_call_emits() {
    let loaded = backend::load_from(&library()).unwrap_or_else(|e| panic!("{e}"));
    let variant = support::VARIANTS[1];
    let mut compiler = variant
        .compile(r#"#program_export "answer" answer :: () -> s64 #c_call { return 6 * 7; }"#);
    let options = variant.emit_options(None);
    let dir = TempDir::new("lazy-backend");
    let direct = dir.join("direct.o");
    let through_library = dir.join("library.o");

    jaic_llvm::emit_object(&mut compiler.out.program, &options, &direct).unwrap();
    loaded
        .emit_object(&mut compiler.out.program, &options, &through_library)
        .unwrap();
    assert_eq!(
        std::fs::read(&direct).unwrap(),
        std::fs::read(&through_library).unwrap()
    );
    let objects = loaded
        .emit_objects(&mut compiler.out.program, &options, &dir.join("many.o"))
        .unwrap();

    assert_eq!(objects, [dir.join("many.o")]);
}

#[test]
fn the_library_leaves_the_drivers_program_to_the_driver() {
    let loaded = backend::load_from(&library()).unwrap_or_else(|e| panic!("{e}"));
    let variant = support::VARIANTS[1];
    // A `#target_features` caller of an inline lookup is given a copy of it, added to the program:
    // it names features that change the lookup and that no default build has.
    let source = r#"
        byte_lookup :: (dest: *u8, table: *u8, indices: *u8, width: s64) #intrinsic;
        lookup :: inline (table: *u8, indices: *u8, dest: *u8) #no_context {
            byte_lookup(dest, table, indices, 16);
        }
        look :: (bytes: *u8) #c_call #target_features "ssse3,avx2,sve" {
            lookup(bytes, bytes + 16, bytes + 32);
        }
        #program_export "answer" answer :: () -> s64 #c_call {
            bytes: [48] u8;
            look(bytes.data);
            return xx bytes[32];
        }
    "#;
    let dir = TempDir::new("lazy-backend-copies");
    let options = variant.emit_options(None);
    let mut compiler = variant.compile(source);
    let before = compiler.out.program.funcs.len();

    loaded
        .emit_object(&mut compiler.out.program, &options, &dir.join("one.o"))
        .unwrap();
    assert!(
        compiler.out.program.funcs.len() > before,
        "no copy was made"
    );
    // Dropping the program frees what the pass added to it.
    drop(compiler);
    let mut compiler = variant.compile(source);

    loaded
        .emit_objects(&mut compiler.out.program, &options, &dir.join("many.o"))
        .unwrap();
}

#[test]
fn a_failure_in_the_library_comes_back_as_text() {
    let loaded = backend::load_from(&library()).unwrap_or_else(|e| panic!("{e}"));
    let variant = support::VARIANTS[0];
    let mut compiler =
        variant.compile(r#"#program_export "one" one :: () -> s64 #c_call { return 1; }"#);
    let dir = TempDir::new("lazy-backend-failure");
    // A directory cannot be written as an object file.
    let message = loaded
        .emit_object(
            &mut compiler.out.program,
            &variant.emit_options(None),
            dir.path(),
        )
        .unwrap_err();

    assert!(!message.is_empty());
}

#[test]
fn a_file_that_is_not_the_library_is_refused() {
    let dir = TempDir::new("lazy-backend-refused");
    let missing = dir.join("nothing");
    let message = backend::load_from(&missing).err().expect("no such file");

    assert!(message.contains("could not open"), "{message}");
    // A real library without the backend's entry points.
    let system = if cfg!(target_os = "macos") {
        "/usr/lib/libSystem.B.dylib"
    } else if cfg!(target_os = "linux") {
        "libm.so.6"
    } else {
        return;
    };
    let message = backend::load_from(std::path::Path::new(system))
        .err()
        .expect("not a backend");

    assert!(
        message.contains("is not a jaic code generation library"),
        "{message}"
    );
}
