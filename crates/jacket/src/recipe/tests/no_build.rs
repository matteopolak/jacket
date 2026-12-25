//! Recipes that compile nothing: a library of the system, and types alone.
use super::*;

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

#[test]
fn each_system_of_a_recipe_names_its_library() {
    let own = SYSTEM.replace("system-library = \"SmallKit\"\n", "")
        + "[bindings.macos]\nsystem-library = \"SmallKit\"\n";
    let error = Recipe::parse("small", &own, SYSTEM_HEADERS).err().unwrap();

    assert!(error.contains("on ios: `bindings.library`"), "{error}");
    let mac_only = own.replace("[\"macos\", \"ios\"]", "[\"macos\"]");

    Recipe::parse("small", &mac_only, SYSTEM_HEADERS).unwrap();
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

#[test]
fn a_recipe_that_binds_types_only_names_no_library() {
    let types = SMALL
        .replace("library = \"libsmall\"\n", "")
        .replace("[build]\nunits = [\"small.c\"]\n", "");
    let recipe = parse(&format!("default = \"1.0.0\"\n{types}")).unwrap();
    let resolved = recipe.resolve("1.0.0", System::Linux).unwrap();

    assert!(resolved.binds_types_only());
    assert!(!super::build::preamble(&resolved, "").contains("#library"));

    for text in [
        types.replace(
            "headers = [\"small.h\"]",
            "headers = [\"small.h\"]\nlibrary = \"libsmall\"",
        ),
        SMALL.replace("library = \"libsmall\"\n", ""),
    ] {
        let error = parse(&text).unwrap_err();

        assert!(error.contains("`bindings.library`"), "{error}");
    }
}

#[test]
#[ignore = "needs a compiled jaibindgen in JACKET_TEST_BINDGEN"]
fn a_recipe_that_binds_types_only_needs_no_compiler_and_takes_no_function() {
    let types = SMALL
        .replace("library = \"libsmall\"\n", "")
        .replace("[build]\nunits = [\"small.c\"]\n", "");

    for (header, works) in [
        ("typedef int (*small_answer)(void);\n", true),
        ("int small_answer(void);\n", false),
    ] {
        let dir = TempDir::new("recipe-types");
        let cache = Cache::new(dir.path().join("cache"));

        dir.write("in/small-1.0.0/small.h", header);

        let address = served_at(archive_of(&dir), 1);
        let recipe = parse(&types.replace("https://example.com", &address)).unwrap();
        let generator = jacket_config::env::TEST_BINDGEN
            .os()
            .expect("JACKET_TEST_BINDGEN");
        let tools = Tools::new(generator.into());
        let fetched = cache
            .fetch(&recipe.resolve("1.0.0", System::host()).unwrap(), None)
            .unwrap();
        let built = cache.build(
            &recipe,
            "1.0.0",
            Some(&fetched.sha256),
            &tools,
            super::host(),
            &[],
        );

        if works {
            let module = built.unwrap().dir.join("Extensions/Bindings/Small");
            let text = std::fs::read_to_string(module.join("declarations.jai")).unwrap();

            assert!(
                text.contains("small_answer :: #type () -> s32 #c_call;"),
                "{text}"
            );
        } else {
            let error = built.unwrap_err();

            assert!(error.contains("declare functions"), "{error}");
        }
    }
}
