//! `-shared` writes a shared library: a program with no `main`, whose `#program_export`
//! procedures a loader finds (an Android app is one).
use std::process::Command;

use test_support::TempDir;

#[test]
fn shared_writes_a_library_that_needs_no_main() {
    let dir = TempDir::new("shared-library");
    let source = dir.path().join("answer.jai");

    std::fs::write(
        &source,
        "#program_export \"answer_to_everything\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let built = test_support::jaic!()
        .args(["-shared", "-exe", "libanswer.so"])
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let bytes = std::fs::read(dir.path().join("libanswer.so")).unwrap();

    // A library in the host's own format, exporting the name in its symbol table.
    let magic: &[u8] = if cfg!(target_os = "macos") {
        b"\xcf\xfa\xed\xfe"
    } else if cfg!(windows) {
        b"MZ"
    } else {
        b"\x7fELF"
    };

    assert_eq!(&bytes[..magic.len()], magic);
    assert!(
        bytes
            .windows(b"answer_to_everything".len())
            .any(|w| w == b"answer_to_everything")
    );
}

#[test]
fn shared_keeps_the_exports_of_an_imported_module_nothing_names() {
    let dir = TempDir::new("shared-library-module");
    let module = dir.path().join("modules/Answers");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(
        module.join("module.jai"),
        "#scope_file\n#program_export \"answer_from_a_module\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let source = dir.path().join("app.jai");

    std::fs::write(&source, "#import \"Answers\";\n").unwrap();

    let built = test_support::jaic!()
        .args(["-shared", "-exe", "libapp.so", "-import_dir"])
        .arg(dir.path().join("modules"))
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let bytes = std::fs::read(dir.path().join("libapp.so")).unwrap();

    assert!(
        bytes
            .windows(b"answer_from_a_module".len())
            .any(|w| w == b"answer_from_a_module")
    );
}

/// The address of an exported procedure is what a loader finds, not a place in the library's own
/// code: a program may define the same name, so an ELF linker refuses any other reference.
#[cfg(unix)]
#[test]
fn a_shared_library_takes_the_address_of_its_own_export() {
    let dir = TempDir::new("shared-library-address");

    std::fs::write(
        dir.path().join("answer.jai"),
        "#program_export\nanswer :: () -> s32 #c_call #no_context { return 42; }\n\
         #program_export\naddress :: () -> *void #c_call #no_context { return cast(*void) answer; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("host.c"),
        "#include <dlfcn.h>\nint main(void) {\n\
         void *library = dlopen(\"./libanswer.so\", RTLD_NOW);\n\
         void *(*address)(void) = library ? (void *(*)(void))dlsym(library, \"address\") : 0;\n\
         return !address || address() != dlsym(library, \"answer\");\n}\n",
    )
    .unwrap();

    let run = |command: &mut Command| {
        let output = command.current_dir(dir.path()).output().unwrap();

        assert!(
            output.status.success(),
            "{command:?}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };

    run(Command::new("cc").args(["host.c", "-o", "host", "-ldl"]));

    for backend in ["direct", "llvm"] {
        run(test_support::jaic!().args([
            "-backend",
            backend,
            "-shared",
            "-exe",
            "libanswer.so",
            "answer.jai",
        ]));
        run(&mut Command::new(dir.path().join("host")));
    }
}

#[test]
fn without_shared_the_same_program_has_no_main() {
    let dir = TempDir::new("no-shared-library");
    let source = dir.path().join("answer.jai");

    std::fs::write(
        &source,
        "#program_export \"answer_to_everything\"\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();

    let built = test_support::jaic!()
        .arg(&source)
        .current_dir(dir.path())
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("no `main`"), "{stderr}");
}

/// A program and a shared library built from the same modules, which import them in different
/// orders, lay out `#Context` alike: the library reads what the program put in each member of it.
#[test]
fn a_library_reads_the_context_members_its_host_set() {
    let dir = TempDir::new("shared-library-context");
    let modules = dir.path().join("modules");

    for (name, members) in [
        ("Alpha", "#add_context zeta: u8; #add_context mid: u64;"),
        ("Beta", "#add_context beta_flag: u16;"),
        ("Gamma", "#add_context alpha_count: u32;"),
    ] {
        std::fs::create_dir_all(modules.join(name)).unwrap();
        std::fs::write(modules.join(name).join("module.jai"), members).unwrap();
    }

    std::fs::write(
        dir.path().join("lib.jai"),
        "#import \"Gamma\"; #import \"Beta\"; #import \"Alpha\";\n\
         #program_export \"read_context\"\n\
         read_context :: (host: *#Context) -> s64 #c_call {\n\
             push_context host.* {\n\
                 return cast(s64) context.zeta + 10 * cast(s64) context.mid + 1000 * cast(s64) context.beta_flag + 100000 * cast(s64) context.alpha_count;\n\
             }\n\
         }\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("host.jai"),
        "#import \"Basic\";\n\
         #import \"Alpha\"; #import \"Beta\"; #import \"Gamma\";\n\
         #if OS == .WINDOWS {\n\
             kernel :: #library,system \"kernel32\";\n\
             LoadLibraryA :: (path: *u8) -> *void #foreign kernel;\n\
             GetProcAddress :: (handle: *void, name: *u8) -> *void #foreign kernel;\n\
             open_library :: (path: *u8) -> *void { return LoadLibraryA(path); }\n\
             find_symbol :: (handle: *void, name: *u8) -> *void { return GetProcAddress(handle, name); }\n\
         } else {\n\
             libc :: #system_library \"libc\";\n\
             dlopen :: (path: *u8, mode: s32) -> *void #foreign libc;\n\
             dlsym :: (handle: *void, name: *u8) -> *void #foreign libc;\n\
             open_library :: (path: *u8) -> *void { return dlopen(path, 2); }\n\
             find_symbol :: (handle: *void, name: *u8) -> *void { return dlsym(handle, name); }\n\
         }\n\
         main :: () {\n\
             context.zeta = 3; context.mid = 5; context.beta_flag = 7; context.alpha_count = 11;\n\
             library := open_library(\"./libcontext.so\");\n\
             assert(library != null, \"cannot load the library\");\n\
             read := cast((host: *#Context) -> s64 #c_call) find_symbol(library, \"read_context\");\n\
             print(\"%\\n\", read(*context));\n\
         }\n",
    )
    .unwrap();

    let library = test_support::jaic!()
        .args(["-shared", "-exe", "libcontext.so", "-import_dir"])
        .arg(&modules)
        .arg("lib.jai")
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        library.status.success(),
        "{}",
        String::from_utf8_lossy(&library.stderr)
    );

    let host = test_support::jaic!()
        .args(["-exe", "host", "-import_dir"])
        .arg(&modules)
        .arg("host.jai")
        .current_dir(dir.path())
        .output()
        .unwrap();

    assert!(
        host.status.success(),
        "{}",
        String::from_utf8_lossy(&host.stderr)
    );

    let run = Command::new(
        dir.path()
            .join(format!("host{}", std::env::consts::EXE_SUFFIX)),
    )
    .current_dir(dir.path())
    .output()
    .unwrap();

    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    // 3 + 10 * 5 + 1000 * 7 + 100000 * 11
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "1107053");
}
