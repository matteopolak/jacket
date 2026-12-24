//! The libraries `jacket dep` builds, which need the bindings generator.
use std::path::Path;
use std::process::Command;

use test_support::toolchain;

use super::{World, compiler, find, ok};

/// The command jaic's help names, run as it is written, then jaic again.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_synced_single_file_is_run_by_plain_jaic() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let dir = world.project.root.path().join("single");
    let file = dir.join("one.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &file,
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\nmain :: () { print(\"%\\n\", small_answer()); }\n",
    )
    .unwrap();
    let run = world.jacket_with(
        &["dep", "sync", file.to_str().unwrap()],
        &[("JACKET_BINDGEN", generator.to_str().unwrap())],
    );

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);

    let jaic = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));
    let output = Command::new(jaic)
        .arg(&file)
        .arg("-interp")
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "10\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_synced_library_is_imported_and_run() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\nmain :: () {\n    print(\"answer %\\n\", small_answer());\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("answer 10"), "{}{}", run.out, run.err);

    // Another version replaces it.
    ok(&world.jacket(&["dep", "add", "small@^1"]));
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("answer 11"), "{}{}", run.out, run.err);
}

/// A second pinned archive: a header the first one's declarations are read with, and a unit of it
/// built into the library.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_recipe_of_two_sources_builds_one_library() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];
    let root = world.project.root.path();
    let more = root.join("archives").join("more-3");

    std::fs::create_dir_all(&more).unwrap();
    std::fs::write(more.join("LICENSE"), "Copyright (c) Ann\n").unwrap();
    std::fs::write(more.join("more.h"), "int more_answer(void);\n").unwrap();
    std::fs::write(
        more.join("more.c"),
        "#include \"more.h\"\nint more_answer(void) { return 30; }\n",
    )
    .unwrap();
    let archive = root.join("archives").join("more-3.tar.gz");
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(root.join("archives"))
        .arg("more-3")
        .status()
        .unwrap();

    assert!(status.success());
    world.server.files.lock().unwrap().insert(
        "/more-3.tar.gz".to_string(),
        std::fs::read(&archive).unwrap(),
    );

    let file = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace(
            "headers = [\"small.h\"]",
            "headers = [\"small.h\", \"@more/more.h\"]\nincludes = [\"@more\"]",
        )
        .replace("[\"small_\"]", "[\"small_\", \"more_\"]")
        .replace(
            "units = [\"small.c\"]",
            "units = [\"small.c\", \"@more/more.c\"]\ninclude = [\"@more\"]",
        );
    let text = format!(
        "{text}\n[sources.more]\nversion = \"3\"\nurl = \"{}/more-{{version}}.tar.gz\"\n\
         root = \"more-{{version}}\"\nsha256 = \"{}\"\nlicense = [\"LICENSE\"]\n",
        world.server.address,
        world.hash("more-3.tar.gz"),
    );

    std::fs::write(&file, text).unwrap();
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\nmain :: () {\n    print(\"% %\\n\", small_answer(), more_answer());\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("10 30"), "{}{}", run.out, run.err);
}

/// A program holds one copy of a library that another one needs, in code that runs at compile time and in the program,
/// whichever of the two is called first, and also when it imports only the other one.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_library_and_the_one_that_needs_it_share_their_state() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.dependent();

    for (order, imports) in [
        (["small_count", "other_count"], vec!["Small", "Other"]),
        (["other_count", "small_count"], vec!["Other", "Small"]),
        (["other_count", "other_count"], vec!["Other"]),
    ] {
        let imports: String = imports
            .iter()
            .map(|module| format!("#import \"Extensions/Bindings/{module}\";\n"))
            .collect();

        world.main(&format!(
            "#import \"Basic\";\n{imports}\ncount :: () -> s32 {{\n    step: s32 = 2;\n    {}(xx *step);\n    \
             return {}(xx *step);\n}}\n\nAT_COMPILE_TIME :: #run count();\n\nmain :: () {{\n    \
             print(\"counts % %\\n\", AT_COMPILE_TIME, count());\n}}\n",
            order[0], order[1]
        ));
        ok(&world.jacket_with(&["dep", "sync"], &env));
        let run = compiler(&world, &["run", "main.jai"]);

        ok(&run);
        assert!(run.out.contains("counts 4 4"), "{}{}", run.out, run.err);
    }
}

/// The prefix of a class exports its methods, whose symbols do not start with it.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_recipe_s_exports_name_cpp_classes_and_functions() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[
            (
                "small.h",
                "class smBox {\npublic:\n    int doubled() const;\n    int value;\n};\nint smSum(int a, int b);\n",
            ),
            (
                "small.cpp",
                "#include \"small.h\"\nint hidden(int a) { return a * 2; }\n\
                 int smBox::doubled() const { return hidden(value); }\n\
                 int smSum(int a, int b) { return a + b; }\n",
            ),
        ],
        &[
            ("[build]", "cplusplus = true\n\n[build]"),
            ("[\"small_\"]", "[\"smB\", \"smS\"]"),
            ("units = [\"small.c\"]", "units = [\"small.cpp\"]"),
        ],
    );
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\n\
         answer :: () -> s32 {\n    box := smBox.{ value = 5 };\n    return smSum(smBox.doubled(*box), 3);\n}\n\n\
         AT_COMPILE_TIME :: #run answer();\n\n\
         main :: () {\n    print(\"answers % %\\n\", AT_COMPILE_TIME, answer());\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("answers 13 13"), "{}{}", run.out, run.err);
}

/// The library has a symbol for every function the module names, also those the header defines
/// inline, and the module does not name the ones no program can call.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn the_library_defines_what_a_cpp_header_defines_inline() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[
            (
                "small.h",
                "void smForget(void);\nstruct smPair {\n    int left, right;\n    smPair(int both) : left(both), right(both) {}\n\
                 \x20   ~smPair() { smForget(); }\n    int sum() const { return left + right; }\n\
                 \x20   int product() const;\n    void grow(int &by) { left += by; }\n\
                 protected:\n    int guarded() { return left; }\n};\n\
                 inline int smPair::product() const { return left * right; }\n\
                 inline bool smOk(unsigned status) { return status == 0; }\n\
                 void smRemoved(int) = delete;\nint smCount(void);\n",
            ),
            (
                "small.cpp",
                "#include \"small.h\"\nstatic int forgotten;\n\
                 void smForget(void) { forgotten++; }\nint smCount(void) { return forgotten; }\n",
            ),
        ],
        &[
            ("[build]", "cplusplus = true\n\n[build]"),
            ("[\"small_\"]", "[\"sm\"]"),
            ("units = [\"small.c\"]", "units = [\"small.cpp\"]"),
        ],
    );
    world.main(
        "#import \"Basic\";\nSmall :: #import \"Extensions/Bindings/Small\";\n\n\
         #assert !#exists(Small.smRemoved);\n#assert !#exists(Small.smPair.guarded);\n\n\
         answer :: () -> s32 {\n    using Small;\n    pair: smPair = ---;\n    smPair.Constructor(*pair, 4);\n\
         \x20   by: s32 = 1;\n    smPair.grow(*pair, *by);\n\
         \x20   result := smPair.sum(*pair) * 100 + smPair.product(*pair);\n    if smOk(0) result += 1000;\n\
         \x20   smPair.Destructor(*pair);\n    return result + smCount();\n}\n\n\
         AT_COMPILE_TIME :: #run answer();\n\n\
         main :: () {\n    print(\"answers % %\\n\", AT_COMPILE_TIME, answer());\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(
        run.out.contains("answers 1921 1921"),
        "{}{}",
        run.out,
        run.err
    );
}

/// The wrappers of `static` functions are compiled as the bindings read their header, after the forced includes of the
/// build and of the bindings, and a macro that assigns or has a comma expression is a procedure.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn static_functions_and_macros_of_a_header_that_needs_another_are_called() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[
            ("count.h", "typedef struct { long total; } SmCount;\n"),
            ("each.h", "typedef int (*SmEach)(int);\n"),
            (
                "small.h",
                "void smReset(SmCount *count);\n\
                 static inline int smSum(const int v[3]) { return v[0] + v[1] + v[2]; }\n\
                 static inline int smEach(int v[2], int (*each)(int)) { SmEach f = each; return f(v[0]) + f(v[1]); }\n\
                 #define SM_ADD(count, by) ((count)->total += (by))\n\
                 #define SM_RESTART(count) (smReset(count), (count)->total = 0, SM_ADD(count, 1))\n",
            ),
            (
                "small.c",
                "#include \"each.h\"\n#include \"small.h\"\nvoid smReset(SmCount *count) { count->total = -1; }\n",
            ),
        ],
        &[
            (
                "[build]",
                "includes = [\".\"]\nforced-includes = [\"each.h\"]\nwrapper-prefix = \"SMW_\"\nfunction-macros = true\n\
                 [[bindings.function-macro-types]]\nname = \"SM_ADD\"\nparameters = [\"*SmCount\", \"s32\"]\n\n\
                 [build]\nforced-includes = [\"count.h\"]",
            ),
            ("[\"small_\"]", "[\"sm\"]"),
        ],
    );
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\n\
         double :: (value: s32) -> s32 #c_call {\n    return value * 2;\n}\n\n\
         main :: () {\n    three := s32.[1, 2, 3];\n    two := s32.[4, 5];\n    count: SmCount;\n\
         \x20   SM_RESTART(*count);\n    SM_ADD(*count, 40);\n\
         \x20   print(\"answers % % %\\n\", smSum(*three), smEach(*two, double), count.total);\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(
        run.out.contains("answers 6 18 41"),
        "{}{}",
        run.out,
        run.err
    );
}

/// A program sets the members of a procedure table and calls through them, and the functions that are no member's are
/// the library's own.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_program_fills_a_table_of_the_functions_it_looks_up() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[
            (
                "small.h",
                "typedef void (*SmAny)(void);\nSmAny smFind(const char *name);\n\
                 #ifndef SM_VERSION_2\n#define SM_VERSION_2 1\nint smTwice(int value);\n#endif\n\
                 #ifndef SM_EXT_other\n#define SM_EXT_other 1\nint smOther(int value);\n#endif\n",
            ),
            (
                "small.c",
                "#include \"small.h\"\nstatic int twice(int value) { return value * 2; }\n\
                 SmAny smFind(const char *name) { return name[2] == 'T' ? (SmAny) twice : 0; }\n",
            ),
        ],
        &[
            (
                "[build]",
                "[[bindings.procedure-tables]]\nname = \"Core\"\nsections = [\"SM_VERSION_*\"]\n\
                 [[bindings.procedure-tables]]\nname = \"All\"\n\n[build]",
            ),
            ("[\"small_\"]", "[\"sm\"]"),
        ],
    );
    world.main(
        "#import \"Basic\";\nSmall :: #import \"Extensions/Bindings/Small\";\n\n\
         using sm: Small.Core;\n\n\
         #assert !#exists(Small.Core.smOther);\n#assert #exists(Small.All.smOther);\n\n\
         main :: () {\n    assert(!smTwice);\n    smTwice = xx smFind(\"smTwice\");\n\
         \x20   sm.SM_VERSION_2 = smTwice != null;\n\
         \x20   print(\"answers % %\\n\", smTwice(21), SM_VERSION_2);\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(
        run.out.contains("answers 42 true"),
        "{}{}",
        run.out,
        run.err
    );
}

/// The module without a group has the other declarations, and names the group's nowhere.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_group_is_left_out_of_a_module_of_its_own() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[(
            "small.h",
            "typedef struct { int value; } Small_Kind;\nint small_answer(void);\n",
        )],
        &[(
            "[build]",
            "[[bindings.groups]]\nname = \"calls\"\nwithout = \"No_Calls\"\nfunctions = true\n\n[build]",
        )],
    );

    // The library alone is named, which is what `dep sync` has to build.
    world.main(
        "#import \"Basic\";\nTypes :: #import \"Extensions/Bindings/Small/No_Calls\";\n\n\
         #assert !#exists(Types.small_answer);\n\n\
         main :: () {\n    print(\"size %\\n\", size_of(Types.Small_Kind));\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("size 4"), "{}{}", run.out, run.err);

    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\n\
         main :: () {\n    print(\"% %\\n\", size_of(Small_Kind), small_answer());\n}\n",
    );
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("4 10"), "{}{}", run.out, run.err);
}

/// What a release ships works wherever it is unpacked, without the builds it was made from.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn filled_libraries_find_the_ones_they_need_beside_them() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];
    let root = world.project.root.path();
    let (made, moved) = (root.join("made"), root.join("moved"));

    world.dependent();
    ok(&world.jacket_with(
        &["dep", "fill", "other", "--out", made.to_str().unwrap()],
        &env,
    ));
    std::fs::rename(&made, &moved).unwrap();
    std::fs::remove_dir_all(root.join("cache")).unwrap();
    let platform = std::fs::read_dir(&moved)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_dir())
        .unwrap();
    let toml = world.project.toml().replace(
        "[project]\n",
        &format!("[project]\nimport-path = ['{}']\n", platform.display()),
    );

    std::fs::write(world.project.dir.join("jacket.toml"), toml).unwrap();
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Other\";\n\n\
         count :: () -> s32 {\n    step: s32 = 2;\n    return other_count(xx *step);\n}\n\n\
         AT_COMPILE_TIME :: #run count();\n\n\
         main :: () {\n    print(\"counts % %\\n\", AT_COMPILE_TIME, count());\n}\n",
    );
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("counts 2 2"), "{}{}", run.out, run.err);
}

/// Headers that mark nothing still give a DLL its symbols: those of the named prefix, and no
/// others, on every system.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_recipe_s_exports_are_the_named_prefix_alone() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[(
            "small.c",
            "int private_count = 3;\nint private_step(void) { return private_count; }\n\
             int small_answer(void) { return 7 + private_step(); }\n",
        )],
        &[],
    );
    world.main(
        "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\nmain :: () {\n    print(\"answer %\\n\", small_answer());\n}\n",
    );
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("answer 10"), "{}{}", run.out, run.err);

    let shared = if cfg!(windows) {
        "libsmall.dll"
    } else if cfg!(target_os = "macos") {
        "libsmall.dylib"
    } else {
        "libsmall.so"
    };
    let built = find(world.project.root.path(), shared).expect(shared);
    let bytes = std::fs::read(built).unwrap();
    let exported: Vec<String> = object::Object::exports(&object::File::parse(&*bytes).unwrap())
        .unwrap()
        .iter()
        .map(|export| {
            String::from_utf8_lossy(export.name())
                .trim_start_matches('_')
                .to_string()
        })
        .collect();

    assert_eq!(exported, ["small_answer"]);

    // A prefix that names nothing is the author's mistake.
    world.source("small", &[], &[("[\"small_\"]", "[\"smal1_\"]")]);
    let run = world.jacket_with(&["dep", "sync"], &env);

    assert_ne!(run.code, 0);
    assert!(
        format!("{}{}", run.out, run.err).contains("defines no symbol"),
        "{}{}",
        run.out,
        run.err
    );
}

/// A library that its project publishes built is fetched for the target and not compiled.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_published_library_is_fetched_and_not_compiled() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];
    let root = world.project.root.path();
    let program = "#import \"Basic\";\n#import \"Extensions/Bindings/Small\";\n\nmain :: () {\n    print(\"answer %\\n\", small_answer());\n}\n";

    // The project's own build is the one jacket makes of its source.
    world.main(program);
    ok(&world.jacket_with(&["dep", "sync"], &env));
    let (static_library, shared) = if cfg!(windows) {
        ("libsmall.lib", "libsmall.dll")
    } else if cfg!(target_os = "macos") {
        ("libsmall.a", "libsmall.dylib")
    } else {
        ("libsmall.a", "libsmall.so")
    };
    let published = root.join("published");

    std::fs::create_dir_all(&published).unwrap();
    std::fs::copy(
        root.join("archives/small-1.0.0/small.h"),
        published.join("small.h"),
    )
    .unwrap();

    for library in [static_library, shared] {
        let built = find(root, library).expect(library);

        std::fs::copy(built, published.join(library)).unwrap();
    }

    let archive = root.join("archives").join("published.tar.gz");
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&published)
        .arg(".")
        .status()
        .unwrap();

    assert!(status.success());
    world.server.files.lock().unwrap().insert(
        "/small-v1.0.0-here.tar.gz".to_string(),
        std::fs::read(&archive).unwrap(),
    );

    let platform = jaic::target::Target::host().bindings_platform().unwrap();
    let hash = world.hash("published.tar.gz");
    let pinned = world.hash("small-1.0.0.tar.gz");

    // The library's source no longer compiles.
    world.source(
        "small",
        &[("small.c", "#error the library was compiled\n")],
        &[
            (
                "headers = [\"small.h\"]",
                "headers = [\"@prebuilt/small.h\"]",
            ),
            ("exports = [\"small_\"]\nunits = [\"small.c\"]\n", ""),
            (
                "[build]\n",
                &format!(
                    "[build.prebuilt]\nurl = \"{}/small-{{tag}}-{{target}}.tar.gz\"\n\
                     targets.{platform} = \"here\"\nstatic = \"{static_library}\"\n\
                     shared = \"{shared}\"\n",
                    world.server.address
                ),
            ),
        ],
    );
    let file = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let source = world.hash("small-1.0.0.tar.gz");

    assert_ne!(source, pinned);
    std::fs::write(
        &file,
        text.replace(
            &format!("\"1.0.0\" = \"{source}\""),
            &format!("\"1.0.0\" = {{ sha256 = \"{source}\", prebuilt.{platform} = \"{hash}\" }}"),
        ),
    )
    .unwrap();

    ok(&world.jacket_with(&["dep", "sync"], &env));
    let run = compiler(&world, &["run", "main.jai"]);

    ok(&run);
    assert!(run.out.contains("answer 10"), "{}{}", run.out, run.err);

    let run = world.jacket_with(
        &["dep", "sync", "--target", "x86_64-unknown-linux-musl"],
        &env,
    );

    assert_ne!(run.code, 0);
    assert!(
        format!("{}{}", run.out, run.err).contains(&format!(
            "small 1.0.0 is not published for linux-musl-x64; it is for {platform}"
        )),
        "{}{}",
        run.out,
        run.err
    );
}

/// Another target's declarations need its headers alone: nothing is compiled, and the recipe need
/// not build a library for that system.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn the_declarations_of_another_target_are_written_without_compiling() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.recipe(
        "small",
        &[("description", "systems = [\"linux\"]\ndescription")],
    );
    let out = world.project.root.path().join("filled");

    ok(&world.jacket_with(
        &[
            "dep",
            "fill",
            "small",
            "--declarations",
            "wasm32-unknown-unknown",
            "--out",
            out.to_str().unwrap(),
        ],
        &env,
    ));

    let module = out.join("wasm-wasm32/Extensions/Bindings/Small");

    assert!(module.join("declarations.jai").is_file());
    assert!(!module.join("libsmall.a").exists());
}

/// A table that only some programs look through goes to a file of its own, and the module
/// `without` names leaves it out.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_procedure_table_can_be_left_out_by_a_module() {
    let world = World::new();
    let generator = jacket_config::env::TEST_BINDGEN
        .non_empty()
        .expect("JACKET_TEST_BINDGEN");
    let env = [("JACKET_BINDGEN", generator.to_str().unwrap())];

    world.source(
        "small",
        &[(
            "small.h",
            "#ifndef SM_VERSION_1\n#define SM_VERSION_1 1\nint small_answer(void);\n#endif\nint small_always(void);\n",
        )],
        &[
            ("description", "systems = [\"linux\"]\ndescription"),
            (
                "[build]",
                "[[bindings.procedure-tables]]\nname = \"Core\"\nsections = [\"SM_VERSION_*\"]\n\n\
                 [[bindings.procedure-tables]]\nname = \"Everything\"\nwithout = \"Lean\"\n\n[build]",
            ),
        ],
    );
    let out = world.project.root.path().join("filled");

    let fill = || {
        ok(&world.jacket_with(
            &[
                "dep",
                "fill",
                "small",
                "--declarations",
                "wasm32-unknown-unknown",
                "--out",
                out.to_str().unwrap(),
            ],
            &env,
        ));
    };

    fill();

    let module = out.join("wasm-wasm32/Extensions/Bindings/Small");
    let read = |file: &str| std::fs::read_to_string(module.join(file)).unwrap();
    let declarations = read("declarations.jai");

    assert!(declarations.contains("Core :: struct"), "{declarations}");
    assert!(!declarations.contains("Everything"), "{declarations}");
    assert!(read("everything.jai").contains("Everything :: struct"));
    // A function that every library has stays foreign, so the file names the library too.
    assert!(read("everything.jai").contains(":: #library"));
    assert!(read("module.jai").contains("#load \"everything.jai\";"));

    let lean = read("Lean/module.jai");

    assert!(lean.contains("#load \"../declarations.jai\";"), "{lean}");
    assert!(!lean.contains("everything"), "{lean}");

    // The name of the module is part of what was built.
    world.recipe("small", &[("\"Lean\"", "\"Thin\"")]);
    fill();
    assert!(read("Thin/module.jai").contains("#load \"../declarations.jai\";"));
}
