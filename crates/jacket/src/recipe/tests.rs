use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;

use jaic::target::Target;
use test_support::TempDir;

use super::*;

const SMALL: &str = r#"
module = "Small"

[source]
tag = "v{version}"
url = "https://example.com/{tag}/small-{version}.tar.gz"
root = "small-{version}"

[bindings]
headers = ["small.h"]
library = "libsmall"

[build]
units = ["small.c"]
"#;

/// `SMALL` fetched from `address`, with a library that exports the names that start with `prefix`, which a Windows DLL needs.
fn exporting(prefix: &str, address: &str) -> String {
    SMALL
        .replace("https://example.com", address)
        .replace("[build]", &format!("[build]\nexports = [\"{prefix}\"]"))
}

fn parse(text: &str) -> Result<Recipe, String> {
    Recipe::parse("small", text, &[])
}

/// Git checks the recipes out with `\r\n` on Windows, and the declarations must be the same everywhere.
#[test]
fn a_recipe_with_windows_line_ends_reads_the_same() {
    let text = SMALL.replace(
        "library = \"libsmall\"",
        "library = \"libsmall\"\nhelpers = [\"small.jai\"]\npreamble = \"\"\"\nA :: 1;\nB :: 2;\n\"\"\"",
    );
    let helper = "C :: 3;\nD :: 4;\n";
    let unix = Recipe::parse("small", &text, &[("small.jai", helper)]).unwrap();
    let windows = Recipe::parse(
        "small",
        &text.replace('\n', "\r\n"),
        &[("small.jai", &helper.replace('\n', "\r\n"))],
    )
    .unwrap();

    let resolved = |recipe: Recipe| recipe.resolve("1.0", System::Linux).unwrap();
    let (unix, windows) = (resolved(unix), resolved(windows));

    assert_eq!(windows.bindings.preamble, "A :: 1;\nB :: 2;\n");
    assert_eq!(windows.helpers, unix.helpers);
}

/// A recipe that names a file it does not have is refused when it is read, for every way of naming one. Read later, the
/// error became "no release of `small` satisfies" the version.
#[test]
fn a_recipe_that_names_a_missing_file_is_refused_when_it_is_read() {
    for (table, line) in [
        ("small.c", "@recipe/gone.cpp"),
        ("[build]", "[build]\nheaders = [\"gone.h\"]"),
        ("[source]", "[source]\npatches = [\"gone.patch\"]"),
        ("[build]", "helpers = [\"gone.jai\"]\n\n[build]"),
        ("[build]", "[build]\nsources = [\"gone.c\"]"),
        (
            "[build]",
            "[build.windows]\nsources = [\"gone.c\"]\n\n[build]",
        ),
        (
            "[build]",
            "[[when]]\nversions = \"<2\"\nbuild.sources = [\"gone.c\"]\n\n[build]",
        ),
    ] {
        let error = parse(&SMALL.replace(table, line)).err().unwrap();

        assert!(error.starts_with("recipe `small`"), "{error}");
        assert!(error.contains("gone."), "{error}");
        assert!(error.contains("is not beside it"), "{error}");
    }
}

/// A header must keep the name its library includes it by, which another recipe's file can have too.
#[test]
fn a_recipe_with_a_folder_reads_its_files_there() {
    let recipes = TempDir::new("recipe-folder");
    let write = |path: &str, text: &str| {
        let path = recipes.path().join(path);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };

    write("config.h", "beside");
    write("other.c", "beside");
    write("small/config.h", "own");
    write("small/notes.txt", "not a recipe's file");

    let own = files_beside(recipes.path(), "small").unwrap();
    let mut beside = files_beside(recipes.path(), "large").unwrap();

    beside.sort();
    assert_eq!(own, [("config.h".to_string(), "own".to_string())]);
    assert_eq!(
        beside,
        ["config.h", "other.c"].map(|name| (name.to_string(), "beside".to_string()))
    );
}

/// A header beside the recipe is bound when the build writes it out too, and is refused otherwise.
#[test]
fn a_bound_header_beside_the_recipe_is_one_of_the_builds() {
    let text = SMALL.replace("[\"small.h\"]", "[\"small.h\", \"@recipe/more.h\"]");
    let error = Recipe::parse("small", &text, &[("more.h", "")])
        .err()
        .unwrap();

    assert!(
        error.contains("`@recipe/more.h` is in `bindings.headers` and not in `build.headers`"),
        "{error}"
    );

    let text = text.replace("[build]", "[build]\nheaders = [\"more.h\"]");
    let recipe = Recipe::parse("small", &text, &[("more.h", "")]).unwrap();
    let resolved = recipe.resolve("1.0", System::Linux).unwrap();

    assert_eq!(resolved.bindings.headers, ["small.h", "@recipe/more.h"]);
}

/// A linked library whose name is not a Jai identifier still gets a constant with a valid one.
#[test]
fn a_linked_library_gets_a_valid_name() {
    let text = SMALL.replace(
        "[build]",
        "[build]\nlibraries = [\"stdc++\", \"X11-xcb\", \"m\"]",
    );
    let resolved = parse(&text).unwrap().resolve("1.0", System::Linux).unwrap();
    let written = super::build::preamble(&resolved);

    for (name, library) in [("stdc__", "stdc++"), ("x11_xcb", "X11-xcb"), ("m", "m")] {
        let line = format!("link_{name} :: #library,system,link_always \"{library}\";");

        assert!(written.contains(&line), "{line}\n{written}");
    }
}

#[test]
fn the_shipped_recipes_resolve_every_tested_version_on_every_system() {
    for name in Recipe::shipped_names() {
        let recipe = Recipe::shipped(name).unwrap();
        let versions: Vec<&str> = recipe.tested().map(|(version, _)| version).collect();

        assert!(!versions.is_empty(), "{name}");
        assert!(versions.contains(&recipe.shipped_version()), "{name}");
        assert!(recipe.repository().is_some(), "{name}");

        for version in versions {
            for system in [System::Macos, System::Linux, System::Windows] {
                let resolved = recipe.resolve(version, system).unwrap();

                // The project's own releases: GitHub, or the site of a project whose repository mirrors it.
                assert!(
                    [
                        "https://github.com/",
                        "https://www.sqlite.org/",
                        "https://downloads.xiph.org/",
                        "https://www.lua.org/"
                    ]
                    .iter()
                    .any(|site| resolved.url.starts_with(site)),
                    "{}",
                    resolved.url
                );
                assert_eq!(resolved.sha256.as_ref().map(String::len), Some(64));
            }
        }
    }
}

#[test]
fn a_cmake_recipe_carries_its_c_files_and_per_system_options() {
    let recipe = Recipe::shipped("sdl3").unwrap();
    let linux = recipe.resolve("3.4.22", System::Linux).unwrap();
    let macos = recipe.resolve("3.4.22", System::Macos).unwrap();
    let cmake = linux.build.cmake.as_ref().unwrap();

    assert_eq!(
        (cmake.static_target.as_str(), cmake.shared_target.as_str()),
        ("SDL3-static", "SDL3-shared")
    );
    assert!(!cmake.options.iter().any(|o| o.starts_with("-DCMAKE_OSX_")));
    assert!(
        macos
            .build
            .cmake
            .unwrap()
            .options
            .contains(&"-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0".to_string())
    );
    let names = |files: &[(String, String)]| -> Vec<String> {
        files.iter().map(|(name, _)| name.clone()).collect()
    };

    assert_eq!(names(&linux.files), ["sdl3.macros.c", "sdl3.cmake"]);
    assert_eq!(
        names(&linux.helpers),
        ["sdl3.helpers.jai", "sdl3.linux.jai"]
    );
    assert_eq!(
        names(&macos.helpers),
        ["sdl3.helpers.jai", "sdl3.macos.jai"]
    );
}

#[test]
fn a_version_range_and_a_system_change_the_options() {
    let recipe = Recipe::shipped("raylib").unwrap();
    let old = recipe.resolve("5.5", System::Linux).unwrap();
    let new = recipe.resolve("6.0", System::Macos).unwrap();

    assert!(old.build.units.contains(&"src/utils.c".to_string()));
    assert!(!new.build.units.contains(&"src/utils.c".to_string()));
    assert_eq!(old.build.unit_flags["src/rglfw.c"], ["-D_GLFW_X11"]);
    assert_eq!(new.build.unit_flags["src/rglfw.c"], ["-x", "objective-c"]);
    assert!(new.build.frameworks.contains(&"Cocoa".to_string()));
    assert!(old.build.frameworks.is_empty());
}

#[test]
fn an_unknown_key_is_an_error_wherever_it_is() {
    for (extra, key) in [
        ("[extra]\na = 1\n", "extra"),
        ("[bindings.linux]\nomitt = []\n", "omitt"),
        ("[build.windows]\nunit = []\n", "unit"),
        (
            "[[when]]\nversions = \"<1\"\nbindings.headerz = []\n",
            "headerz",
        ),
        ("[[when]]\nversions = \"<1\"\nversion = 1\n", "version"),
        ("[[bindings.groups]]\nname = \"a\"\npath = []\n", "path"),
    ] {
        let error = parse(&format!("{SMALL}\n{extra}")).unwrap_err();

        assert!(error.starts_with("recipe `small`"), "{error}");
        assert!(error.contains(&format!("`{key}`")), "{extra}: {error}");
    }
}

#[test]
fn a_tag_and_url_are_written_from_the_version() {
    let recipe = parse(&SMALL.replace(
        "tag = \"v{version}\"",
        "tag = \"rel-{version}\"\nseparator = \"_\"",
    ))
    .unwrap();
    let resolved = recipe.resolve("8.24.0", System::Linux).unwrap();

    assert_eq!(resolved.tag, "rel-8_24_0");
    assert_eq!(
        resolved.url,
        "https://example.com/rel-8_24_0/small-8.24.0.tar.gz"
    );
    assert_eq!(resolved.root, "small-8.24.0");
    assert_eq!(resolved.sha256, None);

    let error = recipe.resolve("main", System::Linux).unwrap_err();

    assert!(error.contains("`main` is not a semver version"), "{error}");
}

#[test]
fn a_tag_can_write_the_version_twice() {
    let recipe = Recipe::shipped("metal").unwrap();

    for (tag, version) in [
        ("release/metal-cpp_macOS27.0.1_iOS27.0.1", Some("27.0.1")),
        ("release/metal-cpp_macOS27_iOS27", Some("27")),
        ("release/metal-cpp_macOS13_iOS16", Some("13")),
        ("release/metal-cpp_macOS13.3_iOS16.4", Some("13.3")),
        ("release/metal-cpp_macOS27_iOS26", None),
        ("release/metal-cpp_macOS27", None),
    ] {
        assert_eq!(recipe.version_of_tag(tag).as_deref(), version, "{tag}");
    }
}

/// `SMALL` as the declarations of a system's library, whose headers include `sys/base.h`.
const SYSTEM: &str = r#"
module = "Small"
default = "1.0.0"
systems = ["macos", "ios"]

[source]
tag = "v{version}"
url = "https://example.com/{tag}/small-{version}.tar.gz"
root = "small-{version}"

[bindings]
headers = ["small.h"]
library = "Small"
system-library = "SmallKit"
system-headers = { file = "small.system.h", names = ["sys/base.h"] }
"#;

const SYSTEM_HEADERS: &[(&str, &str)] = &[("small.system.h", "#define BASE_RESULT int\n")];

#[test]
fn a_system_library_is_shipped_for_every_system_of_its_recipe() {
    let recipe = Recipe::parse("small", SYSTEM, SYSTEM_HEADERS).unwrap();
    let platforms = |recipe: &Recipe, host: &str| -> Vec<String> {
        recipe
            .shipped_targets(Target::parse(host).unwrap())
            .unwrap()
            .iter()
            .filter_map(|target| target.bindings_platform())
            .collect()
    };

    for host in ["x86_64-unknown-linux-gnu", "aarch64-apple-macosx"] {
        assert_eq!(
            platforms(&recipe, host),
            [
                "macos-arm64",
                "macos-x64",
                "ios-arm64",
                "ios-simulator-arm64",
                "ios-simulator-x64"
            ]
        );
    }

    let compiled = parse(&format!("default = \"1.0.0\"\n{SMALL}")).unwrap();

    assert_eq!(
        platforms(&compiled, "x86_64-unknown-linux-gnu"),
        ["linux-x64"]
    );
}

#[test]
fn a_recipe_that_compiles_binds_no_system_library() {
    let text = SMALL.replace(
        "library = \"libsmall\"",
        "library = \"libsmall\"\nsystem-library = \"c\"",
    );
    let error = parse(&text).unwrap_err();

    assert!(error.contains("compiles nothing"), "{error}");
}

/// A `.tar.gz` of the folder `small-1.0.0` holding a one-function library.
fn archive(dir: &TempDir) -> Vec<u8> {
    dir.write("in/small-1.0.0/small.h", "int small_answer(void);\n");
    dir.write(
        "in/small-1.0.0/small.c",
        "int small_answer(void) { return 42; }\n",
    );

    archive_of(dir)
}

/// A `.tar.gz` of the folder `small-1.0.0` in `dir`'s `in`.
fn archive_of(dir: &TempDir) -> Vec<u8> {
    let out = dir.path().join("small.tar.gz");
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&out)
        .arg("-C")
        .arg(dir.path().join("in"))
        .arg("small-1.0.0")
        .status()
        .unwrap();

    assert!(status.success());
    std::fs::read(out).unwrap()
}

/// Serves `body` to `requests` requests, answering once all of them are connected, and returns
/// the address.
fn served_at(body: Vec<u8>, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();

    std::thread::spawn(move || {
        let streams: Vec<_> = (0..requests)
            .map(|_| listener.accept().unwrap().0)
            .collect();

        for mut stream in streams {
            let _ = stream.read(&mut [0; 4096]);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );

            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });

    format!("http://{address}")
}

/// The recipe that downloads `body` from [`served_at`].
fn served_to(body: Vec<u8>, requests: usize) -> Recipe {
    let address = served_at(body, requests);

    parse(&exporting("small_", &address)).unwrap()
}

/// Serves `body` to one request.
fn served(body: Vec<u8>) -> Recipe {
    served_to(body, 1)
}

#[test]
fn two_fetches_at_once_both_leave_a_whole_source() {
    let dir = TempDir::new("recipe-together");
    let cache = Cache::new(dir.path().join("cache"));
    let recipe = served_to(archive(&dir), 2);
    let resolved = recipe.resolve("1.0.0", System::host()).unwrap();

    let (one, other) = std::thread::scope(|scope| {
        let fetch = || cache.fetch(&resolved, None).unwrap();
        let one = scope.spawn(fetch);
        let other = scope.spawn(fetch);

        (one.join().unwrap(), other.join().unwrap())
    });

    assert_eq!(one, other);
    assert!(one.tree.join("small.c").is_file());

    // Nothing but the source is left.
    let left: Vec<_> = std::fs::read_dir(one.tree.parent().unwrap().parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();

    assert_eq!(left, ["1.0.0"]);
}

#[test]
fn a_fetched_source_is_checked_and_then_needs_no_network() {
    let dir = TempDir::new("recipe-fetch");
    let body = archive(&dir);
    let sha256 = crate::sha256::hex_of(&body);
    let cache = Cache::new(dir.path().join("cache"));
    let recipe = served(body);
    let resolved = recipe.resolve("1.0.0", System::host()).unwrap();

    let fetched = cache.fetch(&resolved, Some(&sha256)).unwrap();

    assert_eq!(fetched.sha256, sha256);
    assert!(fetched.tree.join("small.c").is_file());

    // The server is gone after one request.
    assert_eq!(cache.fetch(&resolved, Some(&sha256)).unwrap(), fetched);
    assert_eq!(cache.fetched(&resolved, Some(&sha256)).unwrap(), fetched);
}

#[test]
fn a_source_with_another_hash_is_refused_and_not_kept() {
    let dir = TempDir::new("recipe-hash");
    let cache = Cache::new(dir.path().join("cache"));
    let recipe = served(archive(&dir));
    let resolved = recipe.resolve("1.0.0", System::host()).unwrap();

    let error = cache.fetch(&resolved, Some(&"0".repeat(64))).unwrap_err();

    assert!(error.contains("not the pinned 0000"), "{error}");
    assert!(cache.fetched(&resolved, Some(&"0".repeat(64))).is_err());
}

#[test]
fn a_build_never_downloads() {
    let dir = TempDir::new("recipe-offline");
    let recipe = parse(SMALL).unwrap();
    let tools = Tools::new(dir.path().join("jaibindgen"));
    let error = Cache::new(dir.path().join("cache"))
        .build(&recipe, "1.0.0", Some("00"), &tools, super::host(), &[])
        .unwrap_err();

    assert!(error.contains("is not fetched"), "{error}");
}

#[test]
fn every_input_of_a_build_changes_its_key() {
    let resolved = parse(SMALL)
        .unwrap()
        .resolve("1.0.0", System::Linux)
        .unwrap();
    let inputs = KeyInputs {
        source: "a",
        generator: "b",
        target: "linux-x64",
        compiler: "cc 1",
        headers_compiler: "clang 1",
        needs: &[],
    };
    let key = resolved.key(&inputs);
    let changed = [
        KeyInputs {
            source: "z",
            ..inputs
        },
        KeyInputs {
            generator: "z",
            ..inputs
        },
        KeyInputs {
            target: "linux-arm64",
            ..inputs
        },
        KeyInputs {
            compiler: "cc 2",
            ..inputs
        },
        KeyInputs {
            headers_compiler: "clang 2",
            ..inputs
        },
    ];

    for other in changed {
        assert_ne!(resolved.key(&other), key);
    }

    for option in ["omit = [\"x\"]", "imports = [\"Basic\"]"] {
        let recipe = parse(&format!("{SMALL}\n[bindings.linux]\n{option}\n")).unwrap();

        assert_ne!(
            recipe.resolve("1.0.0", System::Linux).unwrap().key(&inputs),
            key,
            "{option}"
        );
    }
}

/// The whole path on a one-function library: run with `JACKET_TEST_BINDGEN` naming a compiled
/// `jaibindgen` with libclang beside it (docs/tools/recipes.md).
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_small_library_is_fetched_generated_and_compiled() {
    let dir = TempDir::new("recipe-build");
    let cache = Cache::new(dir.path().join("cache"));
    let recipe = served(archive(&dir));
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let tools = Tools::new(generator.into());

    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let build = || {
        cache
            .build(
                &recipe,
                "1.0.0",
                Some(&fetched.sha256),
                &tools,
                super::host(),
                &[],
            )
            .unwrap()
    };
    let built = build();
    let module = built.dir.join("Extensions/Bindings/Small");
    let declarations = std::fs::read_to_string(module.join("declarations.jai")).unwrap();

    assert!(!built.reused);
    assert!(
        declarations.contains("small_answer :: () -> s32 #c_call #foreign libsmall;"),
        "{declarations}"
    );
    assert!(module.join("module.jai").is_file());
    assert!(build().reused);
}

/// A unit beside the recipe is built into the library, in C++ too, and adds no declaration.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_unit_beside_the_recipe_is_compiled_and_not_bound() {
    let dir = TempDir::new("recipe-unit");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write("in/small-1.0.0/small.h", "int small_answer(void);\n");
    let address = served_at(archive_of(&dir), 1);
    let text = exporting("small_", &address).replace("\"small.c\"", "\"@recipe/answer.cpp\"");
    let unit = "extern \"C\" {\n#include \"small.h\"\n\
                int small_hidden(void) { return 42; }\n\
                int small_answer(void) { return small_hidden(); }\n}\n";
    let recipe = Recipe::parse("small", &text, &[("answer.cpp", unit)]).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let built = cache
        .build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &Tools::new(generator.into()),
            super::host(),
            &[],
        )
        .unwrap();
    let declarations =
        std::fs::read_to_string(built.dir.join("Extensions/Bindings/Small/declarations.jai"))
            .unwrap();

    assert!(declarations.contains("small_answer"), "{declarations}");
    assert!(!declarations.contains("small_hidden"), "{declarations}");
}

/// `CMake` is not told of the recipe's headers, so a recipe that names some for it is refused.
#[test]
fn a_cmake_recipe_with_headers_is_refused() {
    for line in ["headers = [\"own.h\"]", "forced-includes = [\"own.h\"]"] {
        let build = format!("[build]\n{line}\ncmake.static = \"a\"\ncmake.shared = \"b\"");
        let text = SMALL
            .replace("units = [\"small.c\"]", "")
            .replace("[build]", &build);
        let error = Recipe::parse("small", &text, &[("own.h", "")])
            .err()
            .unwrap();

        assert!(error.contains("`headers` and `forced-includes`"), "{error}");
    }
}

/// The build and the generator both read the recipe's headers before the library's, and a forced one first of all.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn headers_beside_the_recipe_configure_the_build_and_the_declarations() {
    let dir = TempDir::new("recipe-headers");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write("in/small-1.0.0/config.h", "#error the library's own\n");
    dir.write(
        "in/small-1.0.0/small.h",
        "#include <config.h>\ntypedef struct { char bytes[SIZE]; } Small;\nint small_answer(void);\n",
    );
    dir.write(
        "in/small-1.0.0/small.c",
        "#include <small.h>\nint small_answer(void) { return sizeof(Small); }\n",
    );
    let address = served_at(archive_of(&dir), 1);
    let text = exporting("own_", &address).replace(
        "[build]",
        "[build]\nheaders = [\"config.h\", \"names.h\"]\nforced-includes = [\"names.h\"]",
    );
    let recipe = Recipe::parse(
        "small",
        &text,
        &[
            ("config.h", "#define SIZE 7\n"),
            ("names.h", "#define small_answer own_answer\n"),
        ],
    )
    .unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let built = cache
        .build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &Tools::new(generator.into()),
            super::host(),
            &[],
        )
        .unwrap();
    let declarations =
        std::fs::read_to_string(built.dir.join("Extensions/Bindings/Small/declarations.jai"))
            .unwrap();

    assert!(declarations.contains("own_answer ::"), "{declarations}");
    assert!(declarations.contains("[7]"), "{declarations}");
}

/// A patch changes what is built and bound, and never the fetched source.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_patched_library_leaves_the_fetched_source_alone() {
    let dir = TempDir::new("recipe-patched");
    let cache = Cache::new(dir.path().join("cache"));
    let address = served_at(archive(&dir), 1);
    let text =
        exporting("small_", &address).replace("[source]", "[source]\npatches = [\"small.patch\"]");
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let tools = Tools::new(generator.into());
    let recipe = |patch: &str| Recipe::parse("small", &text, &[("small.patch", patch)]).unwrap();
    let source = std::fs::read_to_string(dir.path().join("in/small-1.0.0/small.h")).unwrap();
    let first = source.lines().next().unwrap();
    let patch = format!(
        "Why.\n--- a/small.h\n+++ b/small.h\n@@ -1 +1,2 @@\n+int small_added(void);\n {first}\n"
    );
    let good = recipe(&patch);
    let fetched = cache
        .fetch(&good.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let build = |recipe: &Recipe| {
        cache.build(
            recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &tools,
            super::host(),
            &[],
        )
    };
    let built = build(&good).unwrap();
    let declarations =
        std::fs::read_to_string(built.dir.join("Extensions/Bindings/Small/declarations.jai"))
            .unwrap();

    assert!(declarations.contains("small_added"), "{declarations}");
    assert_eq!(
        std::fs::read_to_string(fetched.tree.join("small.h")).unwrap(),
        source
    );

    let error = build(&recipe(&patch.replace(first, "other")))
        .err()
        .unwrap();

    assert!(
        error.contains("`small.patch` does not apply to 1.0.0: small.h: line 1"),
        "{error}"
    );
}

/// WebAssembly has no C or C++ library, so the headers of what jaic's runtime defines stand for both.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN, and the pinned clang"]
fn a_cpp_library_builds_for_web_assembly() {
    let dir = TempDir::new("recipe-wasm");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write("in/small-1.0.0/small.h", "int small_answer(void);\n");
    dir.write(
        "in/small-1.0.0/small.cpp",
        "#include <algorithm>\n#include <cstdlib>\n#include <new>\n#include <setjmp.h>\nextern \"C\" int small_answer(void) \
         { void *p = std::malloc(4); int *n = new (p) int(42); return std::max(*n, 7); }\n",
    );

    dir.write("in/small-1.0.0/more.cpp", "#include <atomic>\n");

    let address = served_at(archive_of(&dir), 1);
    let text = SMALL
        .replace("https://example.com", &address)
        .replace("small.c\"", "small.cpp\"")
        .replace("module = ", "systems = [\"wasm\"]\nmodule = ");
    let recipe = parse(&text).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let tools = Tools::new(generator.into());
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::Wasm).unwrap(), None)
        .unwrap();

    for target in super::target::targets(System::Wasm) {
        let built = cache
            .build(&recipe, "1.0.0", Some(&fetched.sha256), &tools, target, &[])
            .unwrap();

        assert!(
            built
                .dir
                .join("Extensions/Bindings/Small/libsmall.a")
                .is_file()
        );
    }

    let lacking = parse(&text.replace("[\"small.cpp\"]", "[\"small.cpp\", \"more.cpp\"]")).unwrap();
    let wasm32 = super::target::targets(System::Wasm)[0];
    let error = cache
        .build(
            &lacking,
            "1.0.0",
            Some(&fetched.sha256),
            &tools,
            wasm32,
            &[],
        )
        .err()
        .unwrap();

    assert!(
        error.contains("WebAssembly has no C or C++ library"),
        "{error}"
    );
}

/// The folders of `system-includes` come before the machine's own, which may hold another version of a header.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_recipes_system_folder_hides_the_machines_headers() {
    let dir = TempDir::new("recipe-shadowed");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write(
        "in/small-1.0.0/small.h",
        "#include <stdio.h>\nPINNED_RESULT small_answer(void);\n",
    );
    dir.write(
        "in/small-1.0.0/include/stdio.h",
        "#define PINNED_RESULT int\n",
    );
    dir.write(
        "in/small-1.0.0/small.c",
        "int small_answer(void) { return 42; }\n",
    );
    let address = served_at(archive_of(&dir), 1);
    let text = exporting("small_", &address)
        .replace("[build]", "system-includes = [\"include\"]\n\n[build]");
    let recipe = parse(&text).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();

    cache
        .build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &Tools::new(generator.into()),
            super::host(),
            &[],
        )
        .unwrap();
}

/// C++ headers are read with the C++ library's folders, which are searched before the C library's.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_cpp_header_finds_the_cpp_library() {
    let dir = TempDir::new("recipe-cpp");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write(
        "in/small-1.0.0/small.h",
        "#include <cstdint>\n#include <cmath>\nextern \"C\" std::int32_t small_answer();\n",
    );
    dir.write(
        "in/small-1.0.0/small.c",
        "int small_answer(void) { return 42; }\n",
    );
    let address = served_at(archive_of(&dir), 1);
    let text = exporting("small_", &address).replace("[build]", "cplusplus = true\n\n[build]");
    let recipe = parse(&text).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let built = cache
        .build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &Tools::new(generator.into()),
            super::host(),
            &[],
        )
        .unwrap();
    let declarations =
        std::fs::read_to_string(built.dir.join("Extensions/Bindings/Small/declarations.jai"))
            .unwrap();

    assert!(
        declarations.contains("small_answer :: () -> "),
        "{declarations}"
    );
}

/// A `.h` file is read as C++ without `cplusplus`, so its classes are bound like any other's.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn the_methods_of_a_class_are_bound_to_the_library() {
    let dir = TempDir::new("recipe-methods");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write(
        "in/small-1.0.0/small.h",
        "class Small {\npublic:\n    int answer() const;\n    int value;\n};\n",
    );
    dir.write(
        "in/small-1.0.0/small.cpp",
        "#include \"small.h\"\nint Small::answer() const { return value; }\n",
    );
    let address = served_at(archive_of(&dir), 1);
    let text = exporting("Small", &address).replace("small.c\"", "small.cpp\"");
    let recipe = parse(&text).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
        .unwrap();
    let built = cache
        .build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &Tools::new(generator.into()),
            super::host(),
            &[],
        )
        .unwrap();
    let declarations =
        std::fs::read_to_string(built.dir.join("Extensions/Bindings/Small/declarations.jai"))
            .unwrap();

    assert!(
        declarations.contains("#cpp_method #foreign libsmall \""),
        "{declarations}"
    );
}

/// A system library's declarations are written on any machine, from the recipe's own headers.
#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_system_library_needs_neither_its_sdk_nor_a_compiler() {
    let dir = TempDir::new("recipe-system");
    let cache = Cache::new(dir.path().join("cache"));

    dir.write(
        "in/small-1.0.0/small.h",
        "#include <sys/base.h>\nBASE_RESULT small_answer(void);\n",
    );
    let address = served_at(archive_of(&dir), 1);
    let text = SYSTEM.replace("https://example.com", &address);
    let recipe = Recipe::parse("small", &text, SYSTEM_HEADERS).unwrap();
    let generator = jacket_config::env::TEST_BINDGEN
        .os()
        .expect("JACKET_TEST_BINDGEN");
    let tools = Tools::new(generator.into());
    let fetched = cache
        .fetch(&recipe.resolve("1.0.0", System::Ios).unwrap(), None)
        .unwrap();
    let texts: Vec<String> = ["aarch64-apple-ios", "x86_64-apple-macosx"]
        .iter()
        .map(|target| {
            let target = Target::parse(target).unwrap();
            let built = cache
                .build(&recipe, "1.0.0", Some(&fetched.sha256), &tools, target, &[])
                .unwrap();
            let module = built.dir.join("Extensions/Bindings/Small");

            std::fs::read_to_string(module.join("declarations.jai")).unwrap()
        })
        .collect();

    assert_eq!(texts[0], texts[1]);
    assert!(
        texts[0].contains("Small :: #library,system \"SmallKit\"; @native(external)"),
        "{}",
        texts[0]
    );
    assert!(
        texts[0].contains("small_answer :: () -> s32 #c_call #foreign Small;"),
        "{}",
        texts[0]
    );
}

/// What a Windows machine without Microsoft's compiler is told.
#[test]
fn a_machine_without_the_build_tools_is_told_how_to_get_them() {
    let error = super::compile::Compilers::msvc("arm64", |_, _| None)
        .err()
        .expect("no tool was found");

    for expected in ["cl.exe", "Microsoft.VisualStudio.Workload.VCTools"] {
        assert!(error.contains(expected), "{expected}\n{error}");
    }
}

/// A licence kept in a source comment reaches the built folder: each notice once, under the files
/// that hold it, and the other comments left out.
#[test]
fn licence_comments_are_gathered_once_with_the_files_that_hold_them() {
    let tree = TempDir::new("recipe-notices");
    let write = |name: &str, text: &str| {
        let path = tree.path().join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };

    write("m/a.c", "/* Copyright (C) Sun */\n/* adds */\nint a;\n");
    write("m/b.c", "/* Copyright (C) Sun */\nint b;\n");
    write(
        "p/x.xml",
        "<protocol><copyright>\n  Copyright Ann\n</copyright></protocol>",
    );
    write("m/skipped.h", "/* Copyright Bob */");

    let gathered =
        super::notices::gather(tree.path(), &["m/*.c".into(), "p/x.xml".into()]).unwrap();

    assert_eq!(
        gathered,
        "m/a.c, m/b.c\n\n/* Copyright (C) Sun */\n\np/x.xml\n\nCopyright Ann\n"
    );
}

/// A licence written in `//` lines is a notice too, taken as one block; a comment that only
/// mentions copyright, and comment marks inside a string, are not.
#[test]
fn a_notice_in_line_comments_is_gathered_whole() {
    let tree = TempDir::new("recipe-line-notices");

    std::fs::write(
        tree.path().join("a.h"),
        concat!(
            "const char *s = \"/* Copyright (c) 1 */\";\n",
            "// to avoid copyright issues\n",
            "int a; /* recognize copyright laws */\n",
            "// Licensed under MIT:\n",
            "// Copyright (c) 2019 Ann\n",
            "//   Permission is granted.\n",
            "\n",
            "// unrelated\n",
        ),
    )
    .unwrap();

    let gathered = super::notices::gather(tree.path(), &["a.h".into()]).unwrap();

    assert_eq!(
        gathered,
        "a.h\n\n// Licensed under MIT:\n// Copyright (c) 2019 Ann\n//   Permission is granted.\n"
    );
}

/// A recipe whose releases are not all at one address, as SQLite's are not.
#[test]
fn a_version_can_pin_its_own_url_and_root() {
    let hash = "a".repeat(64);
    let text = format!(
        "{SMALL}\n[versions]\n\"1.0.0\" = \"{hash}\"\n\"2.0.0\" = {{ sha256 = \"{hash}\", \
         url = \"https://other.example.com/2000000.tar.gz\", root = \"small-{{version}}-autoconf\" }}\n"
    );
    let recipe = parse(&text).unwrap();
    let of = |version: &str| recipe.resolve(version, System::host()).unwrap();

    assert_eq!(
        of("1.0.0").url,
        "https://example.com/v1.0.0/small-1.0.0.tar.gz"
    );
    assert_eq!(of("2.0.0").url, "https://other.example.com/2000000.tar.gz");
    assert_eq!(of("2.0.0").root, "small-2.0.0-autoconf");
    assert_eq!(of("2.0.0").sha256.as_ref(), Some(&hash));
    assert_eq!(recipe.tested().count(), 2);
}

/// With no `source.url`, only the listed versions can be had.
#[test]
fn a_recipe_of_listed_urls_refuses_another_version() {
    let hash = "a".repeat(64);
    let text = SMALL.replace(
        "url = \"https://example.com/{tag}/small-{version}.tar.gz\"\n",
        "",
    );
    let text = format!(
        "{text}\n[versions]\n\"1.0.0\" = {{ sha256 = \"{hash}\", url = \"https://example.com/1\" }}\n"
    );
    let recipe = parse(&text).unwrap();
    let dir = TempDir::new("recipe-no-url");
    let other = recipe.resolve("2.0.0", System::host()).unwrap();
    let error = Cache::new(dir.path().to_path_buf())
        .fetch(&other, None)
        .unwrap_err();

    assert!(error.contains("no `url` for 2.0.0"), "{error}");
}

#[test]
fn a_mistake_in_a_version_is_an_error_naming_it() {
    let hash = "a".repeat(64);
    let versions = |entry: String| format!("{SMALL}\n[versions]\n\"1.0.0\" = {entry}\n");

    for (entry, said) in [
        ("\"abc\"".to_string(), "`sha256` is not 64"),
        (
            "{ url = \"https://example.com/x\" }".into(),
            "`sha256` is not 64",
        ),
        (format!("{{ sha256 = \"{hash}\", uri = \"x\" }}"), "`uri`"),
        ("1".into(), "neither a sha256 nor a table"),
    ] {
        let error = parse(&versions(entry)).unwrap_err();

        assert!(error.contains("version 1.0.0"), "{error}");
        assert!(error.contains(said), "{error}");
    }

    for key in ["url", "root"] {
        let line = SMALL
            .lines()
            .find(|line| line.starts_with(&format!("{key} = ")))
            .unwrap();
        let text = versions(format!("\"{hash}\"")).replace(&format!("{line}\n"), "");
        let error = parse(&text).unwrap_err();

        assert!(error.contains(&format!("has no `{key}`")), "{error}");
    }

    // A project without tags lists commits.
    let text = versions(format!("\"{hash}\"")).replace("tag = \"v{version}\"\n", "");
    let error = parse(&text).unwrap_err();

    assert!(error.contains("version 1.0.0 has no `commit`"), "{error}");
}

#[test]
fn a_commit_that_its_version_does_not_name_is_an_error() {
    let hash = "a".repeat(64);
    let commit = "67a14bf4845963b35b67f857234ab3baf62260d9";
    let with = |version: &str, commit: &str| {
        parse(&format!(
            "{SMALL}\n[versions]\n\"{version}\" = {{ commit = \"{commit}\", sha256 = \"{hash}\" }}\n"
        ))
    };
    let recipe = with("1.0.1-67a14bf4", commit).unwrap();

    assert_eq!(
        recipe.commits().collect::<Vec<_>>(),
        [("1.0.1-67a14bf4", commit)]
    );

    // `[[when]]` ranges leave pre-releases out, and this is the 1.0.1 to come.
    let text = format!(
        "{SMALL}\n[versions]\n\"1.0.1-67a14bf4\" = {{ commit = \"{commit}\", sha256 = \"{hash}\" }}\n\
         [[when]]\nversions = \">=1.0.1\"\nbindings.library = \"libnew\"\n"
    );
    let resolved = parse(&text)
        .unwrap()
        .resolve("1.0.1-67a14bf4", System::host())
        .unwrap();

    assert_eq!(resolved.bindings.library, "libnew");

    for (version, commit, said) in [
        ("1.0.1", commit, "end in `-` and the first 7 or more digits"),
        (
            "1.0.1-67a14b",
            commit,
            "end in `-` and the first 7 or more digits",
        ),
        (
            "1.0.1-67a14bf5",
            commit,
            "end in `-` and the first 7 or more digits",
        ),
        ("1.0.1-67a14bf4", "67a14bf4", "is not a full commit id"),
    ] {
        let error = with(version, commit).unwrap_err();

        assert!(error.contains(&format!("version {version}")), "{error}");
        assert!(error.contains(said), "{error}");
    }
}

#[test]
fn a_recipe_reaches_into_its_other_sources() {
    let hash = "a".repeat(64);
    let text = SMALL.replace(
        "units = [\"small.c\"]",
        "units = [\"small.c\", \"@more/more.c\"]",
    ) + &format!(
        "\n[sources.more]\nversion = \"3\"\nurl = \"https://example.com/more-{{version}}.tar.gz\"\n\
             root = \"more-{{version}}\"\nsha256 = \"{hash}\"\nlicense = [\"LICENSE\"]\n\
             [[when]]\nversions = \"<1\"\nsources.more.version = \"2\"\n"
    );
    let recipe = parse(&text).unwrap();
    let of = |version: &str| {
        let resolved = recipe.resolve(version, System::host()).unwrap();
        let more = resolved.sources[0].clone();

        (more.name, more.url, more.root)
    };

    assert_eq!(
        of("1.0.0"),
        (
            "more".into(),
            "https://example.com/more-3.tar.gz".into(),
            "more-3".into()
        )
    );
    assert_eq!(of("0.9.0").2, "more-2");
}

#[test]
fn a_mistake_in_a_source_is_an_error_naming_it() {
    let hash = "a".repeat(64);
    let keys = [
        ("version", "\"3\"".to_string()),
        ("url", "\"https://example.com/more.tar.gz\"".into()),
        ("root", "\"more\"".into()),
        ("sha256", format!("\"{hash}\"")),
        ("license", "[\"LICENSE\"]".into()),
    ];
    let source = |name: &str, without: &str, extra: &str| {
        let lines: String = keys
            .iter()
            .filter(|(key, _)| *key != without)
            .map(|(key, value)| format!("{key} = {value}\n"))
            .collect();

        parse(&format!("{SMALL}\n[sources.{name}]\n{lines}{extra}"))
    };

    source("more", "", "").unwrap();

    for (key, _) in &keys {
        let error = source("more", key, "").unwrap_err();

        assert!(error.contains("source `more`"), "{error}");
        assert!(error.contains(&format!("`{key}`")), "{error}");
    }

    for name in ["recipe", "source", "sdk", "More"] {
        let error = source(name, "", "").unwrap_err();

        assert!(error.contains("a name is"), "{name}: {error}");
    }

    let error = source("more", "", "hash = 1\n").unwrap_err();

    assert!(error.contains("`hash`"), "{error}");

    let error = source("more", "sha256", "sha256 = \"abc\"\n").unwrap_err();

    assert!(error.contains("64 hexadecimal"), "{error}");

    let misspelt = SMALL.replace("units = [\"small.c\"]", "units = [\"@mroe/more.c\"]");
    let error = parse(&misspelt).unwrap_err();

    assert!(error.contains("`@mroe/more.c` names no source"), "{error}");
}

#[test]
fn a_mistake_in_exports_is_an_error_naming_it() {
    let with = |lines: &str| parse(&format!("{SMALL}{lines}\n")).map(drop);

    with("exports = [\"small_\"]").unwrap();

    for prefix in ["small_*", "*", ""] {
        let error = with(&format!("exports = [\"{prefix}\"]")).unwrap_err();

        assert!(error.contains("name prefixes"), "{error}");
    }

    let error =
        with("exports = [\"small_\"]\n[build.cmake]\nstatic = \"a\"\nshared = \"b\"").unwrap_err();

    assert!(error.contains("`exports` is for `units`"), "{error}");
}

#[test]
fn a_mistake_in_a_dependency_is_an_error_naming_it() {
    let with = |lines: &str| parse(&format!("{SMALL}{lines}\n")).map(drop);

    with("include = [\"@base\"]\n[dependencies]\nbase = \">=1\"").unwrap();
    // Another version can need others.
    with("[dependencies]\nbase = \">=1\"\n[[when]]\nversions = \"<2\"\ndependencies.zip = \"^1\"")
        .unwrap();

    let source = format!(
        "[sources.base]\nversion = \"3\"\nurl = \"https://example.com/base.tar.gz\"\n\
         root = \"base\"\nsha256 = \"{}\"\nlicense = [\"LICENSE\"]\n",
        "a".repeat(64)
    );

    for (lines, says) in [
        ("[dependencies]\nsmall = \">=1\"", "names the recipe itself"),
        (
            "[dependencies]\nsource = \">=1\"",
            "`@source/` would name both",
        ),
        (
            &format!("{source}[dependencies]\nbase = \">=1\""),
            "`@base/` would name both",
        ),
        ("[dependencies]\nbase = 3", "`base`"),
        (
            "include = [\"@bsae\"]\n[dependencies]\nbase = \">=1\"",
            "`@bsae` names no source of `[sources]` and no recipe of `[dependencies]`",
        ),
    ] {
        let error = with(lines).unwrap_err();

        assert!(error.contains(says), "{lines}: {error}");
    }

    let cmake = SMALL.replace(
        "units = [\"small.c\"]",
        "[build.cmake]\nstatic = \"small\"\nshared = \"small\"\n[dependencies]\nbase = \">=1\"",
    );
    let error = parse(&cmake).unwrap_err();

    assert!(error.contains("`[dependencies]` is for `units`"), "{error}");
}

/// The versions a release ships fit together.
#[test]
fn the_shipped_recipes_find_the_libraries_they_need() {
    let all = Recipe::all().unwrap();

    order(all.iter().map(Recipe::name), |name| {
        let recipe = Recipe::find(name)?;
        let version = recipe.shipped_version().to_string();

        Ok((recipe, version))
    })
    .unwrap();
}

#[test]
fn a_mistake_in_a_group_is_an_error_naming_it() {
    let with = |lines: &str| parse(&SMALL.replace("[build]", &format!("{lines}\n[build]")));
    let good = "[[bindings.groups]]\nname = \"calls\"\nwithout = \"No_Calls\"\nfunctions = true\n";

    with(good).unwrap();

    for (lines, says) in [
        (good.replace("\"calls\"", "\"module\""), "`module` in"),
        (good.replace("\"calls\"", "\"../up\""), "`../up` in"),
        (good.replace("\"No_Calls\"", "\"../Up\""), "needs `without`"),
        (
            good.replace("without = \"No_Calls\"\n", ""),
            "needs `without`",
        ),
        (
            good.replace("functions = true\n", ""),
            "`calls` selects nothing",
        ),
        (
            format!("{good}{}", good.replace("\"calls\"", "\"more\"")),
            "`calls` and `more` share",
        ),
        (
            format!("exported = \"A :: 1;\"\n{good}"),
            "`exported` does not work",
        ),
    ] {
        let error = with(&lines).unwrap_err();

        assert!(error.contains(says), "{lines}: {error}");
    }
}
