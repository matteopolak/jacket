//! What a sync needs of the machine, libclang, `CMake` and a download, and what it says when one is missing.
use super::World;
#[cfg(unix)]
use super::ok;

/// An installation that holds a library at its default version builds a program that imports it with no libclang,
/// generator or download.
#[cfg(unix)]
#[test]
fn a_shipped_library_needs_no_libclang() {
    let world = World::new();
    let root = world.project.root.path();
    let install = root.join("install");
    let platform = jaic::target::Target::host().bindings_platform().unwrap();
    let module = install
        .join("bindings")
        .join(platform)
        .join("Extensions/Bindings/Small");
    let no_llvm = root.join("no-llvm");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::create_dir_all(no_llvm.join("bin")).unwrap();
    std::os::unix::fs::symlink(test_support::repo::stdlib(), install.join("stdlib")).unwrap();
    std::fs::write(
        module.join("module.jai"),
        "// small 1.0.0, written by jacket\nsmall_answer :: () -> s32 { return 10; }\n",
    )
    .unwrap();
    ok(&world.jacket(&["dep", "add", "small"]));
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\nmain :: () { print(\"%\\n\", small_answer()); }\n",
    );
    let stdlib = install.join("stdlib");
    let without = [
        ("JAIC_STDLIB", stdlib.to_str().unwrap()),
        ("LLVM_PREFIX", no_llvm.to_str().unwrap()),
        ("LLVM_SYS_231_PREFIX", ""),
        ("JACKET_BINDGEN", "no-generator"),
    ];

    ok(&world.jacket_with(&["dep", "sync"], &without));
    let run = world.jacket_with(&["run", "main.jai"], &without);

    ok(&run);
    assert_eq!(run.out.trim(), "10");
    assert!(world.server.asked().is_empty());
}

/// The error of the generator's own loader (generator-platform-libclang.c), before anything is compiled.
#[test]
fn a_sync_with_no_libclang_says_what_the_generator_says() {
    let world = World::new();
    let root = world.project.root.path();
    let no_llvm = root.join("no-llvm");
    let dummy = root.join("not-a-generator");

    std::fs::create_dir_all(no_llvm.join("bin")).unwrap();
    std::fs::write(&dummy, "").unwrap();
    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = world.jacket_with(
        &["dep", "sync"],
        &[
            ("JACKET_BINDGEN", dummy.to_str().unwrap()),
            ("LLVM_PREFIX", no_llvm.to_str().unwrap()),
            ("LLVM_SYS_231_PREFIX", ""),
        ],
    );
    let library = if cfg!(windows) {
        "libclang.dll"
    } else if cfg!(target_os = "macos") {
        "libclang.dylib"
    } else {
        "libclang.so"
    };
    let said = format!(
        "LLVM_PREFIX names `{}`, which has no {library} with a clang beside it\nnote: point LLVM_PREFIX at an LLVM \
         or Xcode toolchain's `usr` folder that has both, or unset it",
        no_llvm.display()
    );

    assert_ne!(run.code, 0);
    assert!(run.err.contains(&said), "{}{}", run.out, run.err);
    assert_eq!(run.err.matches("which has no").count(), 1, "{}", run.err);
    // The install named is the one looked at, whatever else this machine has.
    assert!(
        !run.err.contains("also missing: there is no `clang`"),
        "{}",
        run.err
    );
    assert!(!run.err.contains("has no libclang.so\n"), "{}", run.err);
}

#[test]
fn a_source_that_cannot_be_downloaded_names_the_version_and_the_address() {
    let world = World::new();

    world
        .server
        .files
        .lock()
        .unwrap()
        .remove("/small-1.0.0.tar.gz");
    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = world.fetch();

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    let said = format!(
        "could not fetch the source of small 1.0.0 from {}/small-1.0.0.tar.gz",
        world.server.address
    );

    assert!(run.err.contains(&said), "{}", run.err);
}

/// A recipe that `CMake` builds says so beside whatever stopped the sync first.
#[cfg(unix)]
#[test]
fn a_missing_cmake_is_listed_with_the_rest() {
    let world = World::new();
    let root = world.project.root.path();
    let recipe = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&recipe).unwrap();
    let tools = root.join("tools");
    let no_llvm = root.join("no-llvm");
    let dummy = root.join("not-a-generator");

    std::fs::write(
        &recipe,
        text.replace(
            "exports = [\"small_\"]\nunits = [\"small.c\"]",
            "cmake.static = \"small-static\"\ncmake.shared = \"small\"",
        ),
    )
    .unwrap();
    std::fs::create_dir_all(&tools).unwrap();
    std::fs::create_dir_all(no_llvm.join("bin")).unwrap();
    std::fs::write(&dummy, "").unwrap();

    // The programs a fetch runs, and no `cmake`.
    for name in ["curl", "git", "tar", "gzip"] {
        let found = jaic_toolchain::Lookup::new(&jaic_toolchain::System)
            .which(name)
            .unwrap();

        std::os::unix::fs::symlink(found, tools.join(name)).unwrap();
    }

    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = world.jacket_with(
        &["dep", "sync"],
        &[
            ("JACKET_BINDGEN", dummy.to_str().unwrap()),
            ("LLVM_PREFIX", no_llvm.to_str().unwrap()),
            ("LLVM_SYS_231_PREFIX", ""),
            ("PATH", tools.to_str().unwrap()),
        ],
    );

    assert_ne!(run.code, 0);
    assert!(
        run.err.contains("also missing: there is no CMake")
            || run.err.contains("also missing: `cmake`"),
        "{}{}",
        run.out,
        run.err
    );
}
